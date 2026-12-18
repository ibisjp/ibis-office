// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Inserting, sizing, and aspect-locked resizing of picture shapes in `.vsdx` diagrams (K0230 RV2, RV4, RV5, RV9, RV10, RV11).
//!
//! All entry points (ファイルから…, Web `web::pick_file`, and future drag-and-drop) funnel through
//! [`insert_picture_bytes`] so format validation, PNG conversion, 96 dpi sizing, and limit enforcement
//! stay in one place.

use gpui_kit::{Context, Pixels, Point, Window};
use ibis_doc_model::EmuRect;
use ibis_doc_model::diagram::{DiagramPicture, DiagramShape, DiagramShapeId, MIN_SHAPE};
use ibis_office_shell::editor::BaseEditor;
use ibis_office_shell::i18n::text;
use ibis_office_shell::shape_items::{fit_within_aspect, place_dropped_floating, prepare_vsdx_bitmap};

use crate::editor::{Corner, commit, diagram_of, end_label_edit, page_origin_px, scale_of, select, visible_page_rect_pt};

/// EMU per point (`914_400 / 72 = 12_700`).
const EMU_PER_PT: f64 = ibis_doc_model::EMU_PER_INCH as f64 / 72.0;
/// EMU per pixel at 96 dpi (`914_400 / 96 = 9_525`, matches PPTX/DOCX/XLSX).
const EMU_PER_PX_AT_96_DPI: i64 = 9_525;

/// Placement mode for inserting a picture into a `.vsdx` diagram (K0230 RV3/RV4/RV9).
#[derive(Clone, Copy, Debug)]
enum PicturePlacement {
    /// Menu / picker / test default: fit within page and center on page or at `Some((cx, cy))`.
    PageCenter(Option<(f64, f64)>),
    /// Drag-and-drop: center at `drop_pt`, cascade by `step * PASTE_OFFSET`, fit & clamp inside `visible_pt`
    /// using the shared `place_dropped_floating` formula (K0230 §2 / RV3).
    Dropped {
        drop_pt: (f64, f64),
        visible_pt: (f64, f64, f64, f64),
        step: usize,
    },
}

fn pt_to_emu(pt: f64) -> i64 {
    (pt * EMU_PER_PT).round() as i64
}

fn emu_to_pt(emu: i64) -> f64 {
    emu as f64 / EMU_PER_PT
}

/// Compute the initial `(width_pt, height_pt)` of a picture at 96 dpi, shrunk proportionally to fit
/// inside `page` without expanding the page via the shared `fit_within_aspect` formula (K0230 RV4).
pub fn fit_picture_size(pixels: (u32, u32), page: (f64, f64)) -> (f64, f64) {
    let raw_w = i64::from(pixels.0.max(1)).saturating_mul(EMU_PER_PX_AT_96_DPI);
    let raw_h = i64::from(pixels.1.max(1)).saturating_mul(EMU_PER_PX_AT_96_DPI);
    let (fw, fh) = fit_within_aspect(raw_w, raw_h, pt_to_emu(page.0).max(1), pt_to_emu(page.1).max(1));
    (emu_to_pt(fw).max(MIN_SHAPE), emu_to_pt(fh).max(MIN_SHAPE))
}

/// Compute the top-left `(x, y)` for a picture of `(w, h)` inside `page`, centered on `at_center_pt`
/// (clamped inside the page) or centered on the page when `at_center_pt` is `None`.
pub fn place_picture_origin(page: (f64, f64), (w, h): (f64, f64), at_center_pt: Option<(f64, f64)>) -> (f64, f64) {
    let max_x = (page.0 - w).max(0.0);
    let max_y = (page.1 - h).max(0.0);
    match at_center_pt {
        Some((cx, cy)) => ((cx - w / 2.0).clamp(0.0, max_x), (cy - h / 2.0).clamp(0.0, max_y)),
        None => (max_x / 2.0, max_y / 2.0),
    }
}

/// Resize a picture shape from one of its four corners while keeping its aspect ratio (K0230 RV5:
/// matches DOCX `BoxDrag::resize(..., keep_aspect = is_picture)` and PPTX/XLSX `SetAspectLocked(true)`).
/// Returns `(left, top, width, height)` with the opposite corner anchored.
pub fn resize_keeping_aspect(o: &DiagramShape, corner: Corner, dx: f64, dy: f64) -> (f64, f64, f64, f64) {
    let (west, north) = (
        matches!(corner, Corner::NorthWest | Corner::SouthWest),
        matches!(corner, Corner::NorthWest | Corner::NorthEast),
    );
    let raw_w = if west { o.width - dx } else { o.width + dx };
    let raw_h = if north { o.height - dy } else { o.height + dy };
    let aspect = (o.width / o.height.max(1e-6)).max(1e-6);
    let sx = raw_w / o.width.max(1e-6);
    let sy = raw_h / o.height.max(1e-6);
    // Follow the axis moved further from 1.0, keeping both sides >= MIN_SHAPE and preserving aspect.
    let min_scale = (MIN_SHAPE / o.width.max(1e-6)).max(MIN_SHAPE / o.height.max(1e-6));
    let scale = if (sx - 1.0).abs() >= (sy - 1.0).abs() { sx } else { sy }.max(min_scale);
    let w = (o.width * scale).max(MIN_SHAPE);
    let h = (w / aspect).max(MIN_SHAPE);
    let w = (h * aspect).max(MIN_SHAPE);
    let left = if west { (o.right() - w).max(0.0) } else { o.x };
    let top = if north { (o.bottom() - h).max(0.0) } else { o.y };
    (left, top, w, h)
}

/// Core single insertion path shared by ファイルから…, Web `pick_file`, and drag-and-drop (K0230 RV9).
fn insert_prepared_picture(
    editor: &mut BaseEditor,
    picture: DiagramPicture,
    converted: bool,
    placement: PicturePlacement,
    cx: &mut Context<BaseEditor>,
) -> Option<DiagramShapeId> {
    let mut diagram = (*diagram_of(editor)).clone();
    let item_count = diagram.shapes.len() + diagram.connectors.len();
    if item_count >= ibis_vsdx::write::MAX_DRAWING_ITEMS
        || picture.bytes.len() > ibis_vsdx::write::MAX_PART
        || diagram.total_picture_bytes().saturating_add(picture.bytes.len()) > ibis_vsdx::write::MAX_PAGE_ENCODED
    {
        editor.status = Some(text("vsdx.picture.limit-exceeded"));
        cx.notify();
        return None;
    }

    let (x, y, w, h) = match placement {
        PicturePlacement::PageCenter(at_center_pt) => {
            let (w, h) = fit_picture_size(picture.pixels, diagram.page);
            let (x, y) = place_picture_origin(diagram.page, (w, h), at_center_pt);
            (x, y, w, h)
        }
        PicturePlacement::Dropped { drop_pt, visible_pt, step } => {
            let (nat_w, nat_h) = fit_picture_size(picture.pixels, diagram.page);
            let vis = EmuRect::new(
                pt_to_emu(visible_pt.0),
                pt_to_emu(visible_pt.1),
                pt_to_emu(visible_pt.2).max(1),
                pt_to_emu(visible_pt.3).max(1),
            );
            let frame = place_dropped_floating(
                pt_to_emu(nat_w).max(1),
                pt_to_emu(nat_h).max(1),
                (pt_to_emu(drop_pt.0), pt_to_emu(drop_pt.1)),
                vis,
                step,
            );
            let w = emu_to_pt(frame.width).max(MIN_SHAPE);
            let h = emu_to_pt(frame.height).max(MIN_SHAPE);
            let max_x = (diagram.page.0 - w).max(0.0);
            let max_y = (diagram.page.1 - h).max(0.0);
            (emu_to_pt(frame.x).clamp(0.0, max_x), emu_to_pt(frame.y).clamp(0.0, max_y), w, h)
        }
    };

    let Ok(id) = diagram.place_picture(x, y, w, h, picture) else {
        editor.status = Some(text("vsdx.picture.limit-exceeded"));
        cx.notify();
        return None;
    };
    commit(editor, diagram, cx);
    select(editor, Some(id), cx);
    if converted {
        editor.status = Some(text("vsdx.picture.converted-to-png"));
        cx.notify();
    }
    Some(id)
}

/// Single entry point for inserting an image into the open `.vsdx` diagram from `(name, bytes, at_center_pt)`
/// (K0230 RV2, RV4, RV9, RV10).
///
/// Refuses invalid/corrupted/0-byte/oversized images without modifying the diagram (`dirty` remains unchanged)
/// and reports the reason via `editor.status`.
pub fn insert_picture_bytes(
    editor: &mut BaseEditor,
    name: &str,
    bytes: Vec<u8>,
    at_center_pt: Option<(f64, f64)>,
    cx: &mut Context<BaseEditor>,
) -> Option<DiagramShapeId> {
    if editor.is_read_only() || editor.presentation().diagram.is_none() {
        return None;
    }
    let Some((picture, converted)) = prepare_vsdx_bitmap(name, bytes) else {
        editor.status = Some(text("vsdx.picture.insert-failed"));
        cx.notify();
        return None;
    };
    end_label_edit(editor, true, cx);
    insert_prepared_picture(editor, picture, converted, PicturePlacement::PageCenter(at_center_pt), cx)
}

/// Maximum number of dropped pictures processed in one drop batch (matches `ibis-office-shell`).
const MAX_DROP_BATCH: usize = 64;

/// Insert dropped picture bytes `(name, data)` onto the drawing at `position` (window pixels),
/// centered on the drop point, cascaded by `PASTE_OFFSET` for multiple pictures, shrunk and clamped
/// inside the visible portion of the page via the shared `place_dropped_floating` formula (K0230 RV3/RV9/T13c).
pub(crate) fn drop_diagram_pictures(
    editor: &mut BaseEditor,
    items: Vec<(String, Vec<u8>)>,
    position: Point<Pixels>,
    cx: &mut Context<BaseEditor>,
) -> bool {
    if editor.is_read_only() || editor.presentation().diagram.is_none() || items.is_empty() {
        return false;
    }
    // Validate before ending an active label edit so invalid drops leave state and `dirty` untouched (K0230 T8/T13c).
    let mut prepared = Vec::with_capacity(items.len().min(MAX_DROP_BATCH));
    let mut had_invalid = false;
    for (name, bytes) in items.into_iter().take(MAX_DROP_BATCH) {
        match prepare_vsdx_bitmap(&name, bytes) {
            Some(ready) => prepared.push(ready),
            None => had_invalid = true,
        }
    }
    if prepared.is_empty() {
        if had_invalid {
            editor.status = Some(text("vsdx.picture.insert-failed"));
            cx.notify();
        }
        return false;
    }

    end_label_edit(editor, true, cx);
    let page = diagram_of(editor).page;
    let scale = scale_of(editor);
    let (origin_x, origin_y) = page_origin_px(editor).unwrap_or((0.0, 0.0));
    let drop_pt = (
        f64::from((f32::from(position.x) - origin_x) / scale),
        f64::from((f32::from(position.y) - origin_y) / scale),
    );
    let visible_pt = visible_page_rect_pt(editor, page);

    let mut inserted = 0usize;
    let mut any_converted = false;
    for (picture, converted) in prepared {
        let placement = PicturePlacement::Dropped { drop_pt, visible_pt, step: inserted };
        if insert_prepared_picture(editor, picture, converted, placement, cx).is_some() {
            inserted += 1;
            any_converted |= converted;
        }
    }
    if inserted > 0 && any_converted {
        editor.status = Some(text("vsdx.picture.converted-to-png"));
        cx.notify();
    }
    inserted > 0
}

/// 挿入 > 画像 > ファイルから… on the drawing screen (K0230 RV2, RV11; uses the one `BaseEditor::pick_image_paths` chooser).
pub fn pick_diagram_picture(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    end_label_edit(editor, true, cx);
    #[cfg(not(target_family = "wasm"))]
    {
        let picked = editor.pick_image_paths(false, Some(text("_shell.insert")), cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let Ok(data) = std::fs::read(&path) else { return };
            let name = path.to_string_lossy().into_owned();
            this.update(cx, |this, cx| {
                insert_picture_bytes(this, &name, data, None, cx);
            })
            .ok();
        })
        .detach();
    }
    #[cfg(target_family = "wasm")]
    cx.spawn_in(window, async move |this, cx| {
        let Ok(Some((name, data))) = ibis_office_shell::web::pick_file().await else { return };
        this.update(cx, |this, cx| {
            insert_picture_bytes(this, &name, data, None, cx);
        })
        .ok();
    })
    .detach();
}
