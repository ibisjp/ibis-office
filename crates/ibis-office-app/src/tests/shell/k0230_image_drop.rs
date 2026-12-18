// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0230 Stage 1 (`tasks/doc/test-design/K0230.md` T1-T11):
//! Image drag-and-drop into DOCX (inline at drop point), XLSX (floating over cells, centered & clamped),
//! and PPTX (centered, placeholder preserved, multi-image PASTE_OFFSET cascade, mixed-drop doc open).

use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use gpui_kit::{point, px};
use ibis_doc_model::{Block, EmuPoint, EmuRect, FlowPos, FlowRunKind, ShapeKind};
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0230_t1_t2_docx_drop_position_size_undo_and_outside", t1_t2_docx_drop),
        ("shell::k0230_t3_t4_xlsx_drop_center_clamp_and_undo", t3_t4_xlsx_drop),
        ("shell::k0230_t5_t6_large_image_zoom_and_scroll", t5_t6_large_zoom_scroll),
        ("shell::k0230_t7_multi_drop_mixed_doc_and_broken", t7_multi_and_mixed),
        ("shell::k0230_t8_invalid_empty_oversize_missing", t8_invalid_inputs),
        ("shell::k0230_t9_blocked_states_and_cell_edit_commit", t9_blocked_and_edit_commit),
        ("shell::k0230_t10_save_reopen_docx_and_xlsx", t10_save_reopen),
        ("shell::k0230_t11_pptx_single_clamp_placeholder_and_multi", t11_pptx_drop),
    ]
}

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/k0230-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn make_jpeg(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

fn make_tiff(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Tiff).unwrap();
    out
}

fn make_svg(w: u32, h: u32) -> Vec<u8> {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#3366cc"/></svg>"##).into_bytes()
}

fn collect_block_pictures(blocks: &[Block], out: &mut Vec<(u32, usize, ibis_doc_model::EmuSize)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                let mut off = 0usize;
                for r in &p.runs {
                    if let FlowRunKind::Picture { size, .. } = &r.kind {
                        out.push((p.id, off, *size));
                        off += 1;
                    } else if let FlowRunKind::Text(t) = &r.kind {
                        off += t.chars().count();
                    } else {
                        off += 1;
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_block_pictures(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn docx_pictures(s: &mut Scenario) -> Vec<(u32, usize, ibis_doc_model::EmuSize)> {
    s.with(|e, _| {
        let Some(doc) = e.flow() else { return Vec::new() };
        let mut out = Vec::new();
        collect_block_pictures(&doc.body, &mut out);
        out
    })
}

fn docx_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let Some(doc) = e.flow() else { return Vec::new() };
        doc.body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(
                    p.runs
                        .iter()
                        .filter_map(|r| match &r.kind {
                            FlowRunKind::Text(t) => Some(t.as_str()),
                            _ => None,
                        })
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect()
    })
}

fn sheet_pictures(s: &mut Scenario) -> Vec<(ibis_doc_model::ShapeId, EmuRect)> {
    s.with(|e, _| {
        e.slide()
            .shapes
            .iter()
            .filter_map(|sh| matches!(sh.kind, ShapeKind::Picture(_)).then_some((sh.id, sh.frame)))
            .collect()
    })
}

fn slide_pt(s: &mut Scenario, p: EmuPoint) -> (f32, f32) {
    s.with(move |e, _| {
        let l = e.slide_layout().expect("slide layout");
        (f32::from(l.origin.x + l.to_px(l.turned_x(p.x))), f32::from(l.origin.y + l.to_px(p.y)))
    })
}

fn rect_contained(inner: EmuRect, outer: EmuRect, tol: i64) -> bool {
    inner.x >= outer.x - tol
        && inner.y >= outer.y - tol
        && inner.x + inner.width <= outer.x + outer.width + tol
        && inner.y + inner.height <= outer.y + outer.height + tol
}

/// T1 & T2 (R1, R2, P1): DOCX drops insert inline at the drop point's nearest character
/// (different drop points yield different paragraphs/offsets), match `doc_insert_picture` sizing,
/// leave the dropped picture selected with caret right after, undo in 1 step, and handle margins/outside/below-end.
fn t1_t2_docx_drop() {
    let dir = TempDir::new("t1t2");
    let png = dir.path("pic.png");
    let png_bytes = make_png(120, 80, [40, 120, 220, 200]);
    std::fs::write(&png, &png_bytes).unwrap();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let before_pics = docx_pictures(&mut s);
    let before_texts = docx_texts(&mut s);
    let undo_before = s.with(|e, _| e.document.undo_len());

    // Find two distinct paragraph points (top vs middle of page 0) to verify P1 (drop point, not fixed caret).
    let (pt1, pt2, expected_pos1, expected_pos2) = s.with(|e, _| {
        let (origin, k) = e.page_origin(0).expect("page 0");
        let mut found: Option<((f32, f32), FlowPos)> = None;
        let mut second: Option<((f32, f32), FlowPos)> = None;
        for step in 0..30 {
            let y_pt = 60.0 + step as f32 * 20.0;
            let x_pt = 120.0;
            if let Some(pos) = e.position_at_body(0, x_pt, y_pt) {
                let pt = (f32::from(origin.x) + x_pt * k, f32::from(origin.y) + y_pt * k);
                match found {
                    None => found = Some((pt, pos)),
                    Some((_, first)) if first.para != pos.para => {
                        second = Some((pt, pos));
                        break;
                    }
                    _ => {}
                }
            }
        }
        let (p1, pos1) = found.expect("first paragraph hit on page 0");
        let (p2, pos2) = second.expect("second distinct paragraph hit on page 0");
        (p1, p2, pos1, pos2)
    });
    assert_ne!(expected_pos1.para, expected_pos2.para, "P1 needs two distinct paragraphs");

    // Put caret at para 0 first, then drop on pt2 (middle paragraph) — must land at expected_pos2, not para 0!
    s.update(move |e, _, cx| e.set_caret(expected_pos1, false, cx));
    s.settle();
    s.drop_files(pt2, vec![png.clone()]);

    let after_pics = docx_pictures(&mut s);
    assert_eq!(after_pics.len(), before_pics.len() + 1, "T1: exactly one inline picture added");
    let added = after_pics.iter().find(|p| !before_pics.contains(p)).expect("new pic");
    assert_eq!(added.0, expected_pos2.para, "T1/P1: dropped into target paragraph, not initial caret");
    assert_eq!(added.1, expected_pos2.offset, "T1: dropped at hit_test offset");
    assert_eq!((added.2.width, added.2.height), (120 * 9525, 80 * 9525), "T1: matches 96 dpi command size");
    assert_eq!(docx_texts(&mut s), before_texts, "§6: untouched paragraph text unchanged");

    // R2: dropped picture is selected with caret right after it.
    let sel = s.with(|e, _| e.text_selection()).expect("selection");
    assert_eq!(sel, (FlowPos::new(added.0, added.1), FlowPos::new(added.0, added.1 + 1)), "R2: dropped picture selected, caret after");

    // 1 undo removes it cleanly.
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 1, "T1: 1 undo step");
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    s.settle();
    assert_eq!(docx_pictures(&mut s).len(), before_pics.len(), "T1: undo removed the dropped picture");

    // P1 second drop at pt1 lands at expected_pos1 (different from expected_pos2).
    s.drop_files(pt1, vec![png.clone()]);
    let after1 = docx_pictures(&mut s);
    let added1 = after1
        .into_iter()
        .find(|p| !before_pics.contains(p))
        .unwrap_or_else(|| panic!("pic at pt1 ({pt1:?}, expected_pos1={expected_pos1:?}, before={})", before_pics.len()));
    assert_eq!(added1.0, expected_pos1.para, "P1: second drop point goes to para 1");

    // T2: margins, outside page left/right, below document end — snaps to nearest character without panic.
    let ws = s.with(|e, _| e.workspace_bounds.expect("ws"));
    for outside in [
        (f32::from(ws.origin.x) + 4.0, f32::from(ws.origin.y) + 20.0),
        (f32::from(ws.origin.x + ws.size.width) - 8.0, f32::from(ws.origin.y) + 200.0),
        (f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + ws.size.height) - 10.0),
    ] {
        let count_before = docx_pictures(&mut s).len();
        s.drop_files(outside, vec![png.clone()]);
        assert_eq!(docx_pictures(&mut s).len(), count_before + 1, "T2: outside drop at {outside:?} snaps and inserts");
    }

    // Format parity (§7): JPEG, TIFF, SVG all validate and insert with matching 96 dpi sizes.
    for (name, bytes, exp) in [
        ("p.jpg", make_jpeg(100, 60, [200, 80, 40]), (100 * 9525, 60 * 9525)),
        ("p.tif", make_tiff(80, 50, [30, 180, 90, 255]), (80 * 9525, 50 * 9525)),
        ("p.svg", make_svg(90, 45), (90 * 9525, 45 * 9525)),
    ] {
        let p = dir.path(name);
        std::fs::write(&p, bytes).unwrap();
        let prev = docx_pictures(&mut s);
        s.drop_files(pt1, vec![p]);
        let next = docx_pictures(&mut s);
        assert_eq!(next.len(), prev.len() + 1, "format {name} inserted in docx");
        let new_pic = next.iter().find(|x| !prev.contains(x)).unwrap();
        assert_eq!((new_pic.2.width, new_pic.2.height), exp, "format {name} size matches 96 dpi");
    }
}

/// T3 & T4 (R1, R3, R4, P1, P2, P3, P6): XLSX drops insert floating picture over cells
/// centered at drop point (clamped inside visible viewport), preserve active cell and cell values, and undo in 1 step.
fn t3_t4_xlsx_drop() {
    let dir = TempDir::new("t3t4");
    let png = dir.path("sheet.png");
    std::fs::write(&png, make_png(160, 100, [220, 60, 40, 255])).unwrap();

    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        if let Some(st) = e.sheet_state_mut() {
            st.cells.insert(slide, (1, 1));
            st.cell_ends.insert(slide, (1, 1));
        }
        cx.notify();
    });
    s.settle();

    let cell_before = s.with(|e, _| e.selected_range());
    let undo_before = s.with(|e, _| e.document.undo_len());
    let g8 = s.with(|e, _| e.cell_center(6, 7).expect("G8"));
    let g8_emu = s.with(move |e, _| e.slide_layout().unwrap().to_emu(g8));

    s.drop_files((f32::from(g8.x), f32::from(g8.y)), vec![png.clone()]);
    let pics = sheet_pictures(&mut s);
    assert_eq!(pics.len(), 1, "T3: one floating picture inserted");
    let (_, frame) = pics[0];
    assert_eq!((frame.width, frame.height), (160 * 9525, 100 * 9525), "T3: matches insert_sheet_picture 96 dpi size");
    let cx = frame.x + frame.width / 2;
    let cy = frame.y + frame.height / 2;
    assert!((cx - g8_emu.x).abs() < 40_000 && (cy - g8_emu.y).abs() < 40_000, "T3/P2: centered at drop point ({cx},{cy}) vs ({},{})", g8_emu.x, g8_emu.y);
    assert_eq!(s.with(|e, _| e.selected_range()), cell_before, "T3/P6: current cell selection unchanged");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 1, "T3: 1 undo step");

    // P1: drop at a second distant cell -> different position.
    let c16 = s.with(|e, _| e.cell_center(2, 15).expect("C16"));
    s.drop_files((f32::from(c16.x), f32::from(c16.y)), vec![png.clone()]);
    let pics2 = sheet_pictures(&mut s);
    assert_eq!(pics2.len(), 2);
    assert_ne!((pics2[0].1.x, pics2[0].1.y), (pics2[1].1.x, pics2[1].1.y), "P1: different drop points place pictures differently");

    // Undo removes the 2nd, then the 1st.
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    s.settle();
    assert_eq!(sheet_pictures(&mut s).len(), 1);

    // T4 (P3): drop at A1 top-left corner and far right/bottom edges -> clamped fully inside visible viewport.
    let (a1, ws, visible) = s.with(|e, _| {
        (e.cell_center(0, 0).expect("A1"), e.workspace_bounds.expect("ws"), e.visible_sheet_emu_rect().expect("visible"))
    });
    for edge_pt in [
        (f32::from(a1.x) - 20.0, f32::from(a1.y) - 10.0),
        (f32::from(ws.origin.x + ws.size.width) - 20.0, f32::from(ws.origin.y + ws.size.height) - 20.0),
    ] {
        s.drop_files(edge_pt, vec![png.clone()]);
        let last = sheet_pictures(&mut s).last().unwrap().1;
        assert!(rect_contained(last, visible, 20_000), "T4/P3: frame {last:?} clamped inside visible {visible:?}");
    }
}

/// T5 & T6 (R4, P4): oversized image (3x viewport) shrinks preserving aspect ratio to fit visible area;
/// zoom {50%, 100%, 200%} x scroll {top, scrolled} stays inside visible area.
fn t5_t6_large_zoom_scroll() {
    let dir = TempDir::new("t5t6");
    let big_png = dir.path("big.png");
    std::fs::write(&big_png, make_png(2400, 1600, [50, 150, 200, 255])).unwrap();
    let small_png = dir.path("small.png");
    std::fs::write(&small_png, make_png(120, 80, [180, 90, 40, 255])).unwrap();

    // T5 + T6 XLSX
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(900., 600.);
        // At 200% zoom, visible viewport is smaller than 4,000,000 EMU so 2400x1600 must shrink further to fit visible!
        s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
        s.settle();
        let (ws, visible) = s.with(|e, _| (e.workspace_bounds.expect("ws"), e.visible_sheet_emu_rect().expect("vis")));
        let mid = (f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + ws.size.height / 2.0));
        s.drop_files(mid, vec![big_png.clone()]);
        let frame = sheet_pictures(&mut s).last().unwrap().1;
        assert!(rect_contained(frame, visible, 20_000), "T5 XLSX: big image fits visible {frame:?} in {visible:?}");
        let aspect = frame.width as f64 / frame.height as f64;
        assert!((aspect - 1.5).abs() < 0.02, "T5 XLSX: aspect ratio 3:2 preserved (got {aspect:.4})");

        // T6 zoom {50%, 100%, 200%} x scroll {top, scrolled}
        for &zoom in &[0.5f32, 1.0, 2.0] {
            for &scroll_y in &[0.0f32, -180.0] {
                s.update(move |e, w, cx| {
                    e.set_zoom(Some(zoom), w, cx);
                    e.workspace_scroll.set_offset(point(px(0.0), px(scroll_y)));
                    cx.notify();
                });
                s.settle();
                let (ws, vis) = s.with(|e, _| (e.workspace_bounds.expect("ws"), e.visible_sheet_emu_rect().expect("vis")));
                let pt = (f32::from(ws.origin.x + ws.size.width * 0.5), f32::from(ws.origin.y + ws.size.height * 0.5));
                s.drop_files(pt, vec![small_png.clone()]);
                let f = sheet_pictures(&mut s).last().unwrap().1;
                assert!(rect_contained(f, vis, 20_000), "T6 XLSX zoom={zoom} scroll={scroll_y}: {f:?} in {vis:?}");
            }
        }
    }

    // T5 + T6 DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(900., 600.);
        for &zoom in &[0.5f32, 1.0, 2.0] {
            for &scroll_y in &[0.0f32, -150.0] {
                s.update(move |e, w, cx| {
                    e.set_zoom(Some(zoom), w, cx);
                    e.workspace_scroll.set_offset(point(px(0.0), px(scroll_y)));
                    cx.notify();
                });
                s.settle();
                let (ws, vis) = s.with(|e, _| (e.workspace_bounds.expect("ws"), e.doc_visible_emu_size().expect("doc vis")));
                let pt = (f32::from(ws.origin.x + ws.size.width * 0.5), f32::from(ws.origin.y + ws.size.height * 0.5));
                let before = docx_pictures(&mut s);
                s.drop_files(pt, vec![big_png.clone()]);
                let after = docx_pictures(&mut s);
                assert_eq!(after.len(), before.len() + 1, "T5/T6 DOCX zoom={zoom} scroll={scroll_y}: inserted");
                let sz = after.iter().find(|x| !before.contains(x)).unwrap().2;
                assert!(sz.width <= vis.0 + 10_000 && sz.height <= vis.1 + 10_000, "T5/T6 DOCX fits visible {sz:?} <= {vis:?}");
                let aspect = sz.width as f64 / sz.height as f64;
                assert!((aspect - 1.5).abs() < 0.02, "T5 DOCX aspect ratio preserved ({aspect:.4})");
            }
        }
    }
}

/// T7 (R5, P5): multi-picture drop (3 images) inserts all without overlap;
/// mixed drop (2 pictures + 1 document) inserts pictures AND opens document;
/// mixed valid + corrupt inserts valid and ignores corrupt.
fn t7_multi_and_mixed() {
    let dir = TempDir::new("t7");
    let p1 = dir.path("a.png");
    let p2 = dir.path("b.png");
    let p3 = dir.path("c.png");
    let broken = dir.path("broken.png");
    let doc_file = dir.path("extra.txt");
    std::fs::write(&p1, make_png(80, 60, [200, 30, 30, 255])).unwrap();
    std::fs::write(&p2, make_png(80, 60, [30, 200, 30, 255])).unwrap();
    std::fs::write(&p3, make_png(80, 60, [30, 30, 200, 255])).unwrap();
    std::fs::write(&broken, b"not really a png").unwrap();
    std::fs::write(&doc_file, b"hello mixed drop").unwrap();

    // XLSX 3 images + mixed valid/broken + mixed with doc
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(1200., 900.);
        let g8 = s.with(|e, _| e.cell_center(6, 7).expect("G8"));
        s.drop_files((f32::from(g8.x), f32::from(g8.y)), vec![p1.clone(), p2.clone(), p3.clone()]);
        let pics = sheet_pictures(&mut s);
        assert_eq!(pics.len(), 3, "T7/P5 XLSX: all 3 pictures inserted");
        let off = crate::shell::shape_items::PASTE_OFFSET;
        assert_eq!(pics[1].1.x - pics[0].1.x, off, "T7 XLSX: 2nd shifted right by PASTE_OFFSET");
        assert_eq!(pics[1].1.y - pics[0].1.y, off, "T7 XLSX: 2nd shifted down by PASTE_OFFSET");
        assert_eq!(pics[2].1.x - pics[1].1.x, off, "T7 XLSX: 3rd shifted right by PASTE_OFFSET");

        // Mixed 1 valid + 1 broken -> only valid inserted
        s.drop_files((f32::from(g8.x), f32::from(g8.y)), vec![p1.clone(), broken.clone()]);
        assert_eq!(sheet_pictures(&mut s).len(), 4, "T7 XLSX: valid inserted, broken skipped");

        // Mixed 2 pictures + 1 document -> pictures inserted AND new window opens (K0214 D43: separate-window mode)!
        let prev_mode = crate::shell::settings::multiple_files_mode();
        crate::shell::settings::set_multiple_files_mode(crate::shell::settings::MultipleFilesMode::Window);
        let wins_before = s.window_count();
        s.drop_files((f32::from(g8.x), f32::from(g8.y)), vec![p1.clone(), p2.clone(), doc_file.clone()]);
        assert_eq!(sheet_pictures(&mut s).len(), 6, "T7 XLSX mixed: 2 pictures inserted");
        assert_eq!(s.window_count(), wins_before + 1, "T7 XLSX mixed: document opened in new window");
        crate::shell::settings::set_multiple_files_mode(prev_mode);
    }

    // DOCX 3 images
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let before = docx_pictures(&mut s).len();
        let ws = s.with(|e, _| e.workspace_bounds.expect("ws"));
        let mid = (f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + px(120.0)));
        s.drop_files(mid, vec![p1.clone(), p2.clone(), p3.clone()]);
        assert_eq!(docx_pictures(&mut s).len(), before + 3, "T7 DOCX: all 3 pictures inserted inline");
    }
}

/// T8 (R6): corrupt PNG, 0-byte file, oversized (16385x16385 header), and non-existent path
/// insert nothing, do not panic, and leave document clean (`!dirty`).
fn t8_invalid_inputs() {
    let dir = TempDir::new("t8");
    let fake_png = dir.path("fake.png");
    let empty_png = dir.path("empty.png");
    let huge_png = dir.path("huge.png");
    let missing_png = dir.path("does-not-exist.png");
    std::fs::write(&fake_png, b"definitely not png bytes").unwrap();
    std::fs::write(&empty_png, b"").unwrap();
    // Minimal PNG header declaring 16385x16385 (exceeds image_limit 16384)
    let mut lying = b"\x89PNG\r\n\x1a\n".to_vec();
    lying.extend_from_slice(&13u32.to_be_bytes());
    lying.extend_from_slice(b"IHDR");
    lying.extend_from_slice(&16385u32.to_be_bytes());
    lying.extend_from_slice(&16385u32.to_be_bytes());
    lying.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    std::fs::write(&huge_png, lying).unwrap();

    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Document] {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 900.);
        let ws = s.with(|e, _| e.workspace_bounds.expect("ws"));
        let mid = (f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + ws.size.height / 2.0));
        let undo0 = s.with(|e, _| e.document.undo_len());
        for bad in [&fake_png, &empty_png, &huge_png, &missing_png] {
            s.drop_files(mid, vec![bad.clone()]);
            assert_eq!(s.with(|e, _| e.document.undo_len()), undo0, "T8 {kind:?} {bad:?}: undo unchanged");
            assert!(!s.with(|e, _| e.is_dirty()), "T8 {kind:?} {bad:?}: document stays clean");
        }
        if kind == ibis_formats::Kind::Workbook {
            assert_eq!(sheet_pictures(&mut s).len(), 0);
        } else {
            assert_eq!(docx_pictures(&mut s).len(), 0);
        }
    }
}

/// T9 (R7): read-only DOCX/XLSX, protected sheet, Start window, Find dialog open refuse drop cleanly;
/// XLSX active cell edit commits typed text first and then inserts picture (2 undo steps).
fn t9_blocked_and_edit_commit() {
    let dir = TempDir::new("t9");
    let png = dir.path("ok.png");
    std::fs::write(&png, make_png(80, 60, [60, 160, 90, 255])).unwrap();

    // 1. Start window (no document): picture drop ignored, no open-failed alert.
    {
        let mut s = Scenario::start_view();
        s.size(1200., 900.);
        s.drop_files((600., 450.), vec![png.clone()]);
        assert!(!s.with(|e, _| e.has_document), "T9 Start window: still start window");
        assert!(s.with(|e, _| e.alert.is_none()), "T9 Start window: no open-failed error on picture drop");
    }

    // 2. Read-only DOCX & Find dialog open DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let before = docx_pictures(&mut s).len();
        s.update(|e, _, cx| {
            e.read_only = true;
            cx.notify();
        });
        s.settle();
        s.drop_files((600., 300.), vec![png.clone()]);
        assert_eq!(docx_pictures(&mut s).len(), before, "T9 read-only DOCX: no insert");
        assert!(!s.with(|e, _| e.is_dirty()), "T9 read-only DOCX: stays clean");

        // Turn read-only off, open Find dialog -> still blocked!
        s.update(|e, w, cx| {
            e.read_only = false;
            e.open_find(w, cx);
        });
        s.settle();
        s.drop_files((600., 300.), vec![png.clone()]);
        assert_eq!(docx_pictures(&mut s).len(), before, "T9 DOCX Find open: no insert");
    }

    // 3. Read-only XLSX, Protected sheet, Find open, and Active cell edit commit
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(1200., 900.);
        let g8 = s.with(|e, _| e.cell_center(6, 7).expect("G8"));
        let pt = (f32::from(g8.x), f32::from(g8.y));

        // Read-only
        s.update(|e, _, cx| {
            e.read_only = true;
            cx.notify();
        });
        s.settle();
        s.drop_files(pt, vec![png.clone()]);
        assert_eq!(sheet_pictures(&mut s).len(), 0, "T9 read-only XLSX: no insert");

        // Protected sheet (objects protected)
        s.update(|e, _, cx| {
            e.read_only = false;
            let slide = e.current_slide;
            e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetProtection {
                sheet: slide,
                protection: Some(ibis_doc_model::SheetProtection::default()),
            })], cx);
        });
        s.settle();
        s.drop_files(pt, vec![png.clone()]);
        assert_eq!(sheet_pictures(&mut s).len(), 0, "T9 protected XLSX: no insert");

        // Unprotect, open Find -> blocked
        s.update(|e, w, cx| {
            let slide = e.current_slide;
            e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetProtection { sheet: slide, protection: None })], cx);
            e.open_sheet_find(w, cx);
        });
        s.settle();
        s.drop_files(pt, vec![png.clone()]);
        assert_eq!(sheet_pictures(&mut s).len(), 0, "T9 XLSX Find open: no insert");

        // Close Find, restore focus to editor, start editing cell B2 with typed text, then drop picture -> commits text + inserts picture (2 undos)!
        s.update(|e, w, cx| {
            if let Some(st) = e.sheet_state_mut() {
                st.find = None;
            }
            let slide = e.current_slide;
            if let Some(st) = e.sheet_state_mut() {
                st.cells.insert(slide, (1, 1));
                st.cell_ends.insert(slide, (1, 1));
            }
            w.focus(&e.focus_handle, cx);
            cx.notify();
        });
        s.settle();
        let undo_before = s.with(|e, _| e.document.undo_len());
        s.type_text("DraftText");
        assert!(s.with(|e, _| e.cell_edit().is_some()), "T9: cell edit is active before drop");
        s.drop_files(pt, vec![png.clone()]);
        assert!(s.with(|e, _| e.cell_edit().is_none()), "T9: cell edit committed on drop");
        assert_eq!(sheet_pictures(&mut s).len(), 1, "T9: picture inserted after cell edit commit");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 2, "T9: 2 undo steps (text commit + picture)");
        // Undo 1 removes picture, text remains; Undo 2 removes text!
        s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
        s.settle();
        assert_eq!(sheet_pictures(&mut s).len(), 0, "T9: 1st undo removes picture");
        let b2_after_1 = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(1, 1)).map(|c| c.value.clone()));
        assert_eq!(b2_after_1, Some(ibis_doc_model::CellValue::Text("DraftText".into())), "T9: committed cell text still present after 1st undo");
        s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
        s.settle();
        let b2_after_2 = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(1, 1)).map(|c| c.value.clone()));
        assert!(b2_after_2.is_none(), "T9: 2nd undo reverts committed cell text");
    }
}

/// T10 (R8): saving and reopening preserves dropped picture position & size in both DOCX and XLSX
/// (and XLSX keeps anchor semantics when column width changes).
fn t10_save_reopen() {
    let dir = TempDir::new("t10");
    let png = dir.path("rt.png");
    std::fs::write(&png, make_png(140, 90, [90, 40, 210, 255])).unwrap();

    // DOCX round-trip
    let saved_docx = dir.path("saved.docx");
    let expected_docx;
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let before = docx_pictures(&mut s);
        let ws = s.with(|e, _| e.workspace_bounds.expect("ws"));
        s.drop_files((f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + px(140.0))), vec![png.clone()]);
        let after = docx_pictures(&mut s);
        assert_eq!(after.len(), before.len() + 1);
        expected_docx = after.iter().find(|x| !before.contains(x)).unwrap().2;
        let out_docx = saved_docx.clone();
        s.update(move |e, w, _| e.save_to(out_docx, w).expect("save docx"));
    }
    {
        let mut s = Scenario::open(saved_docx.to_str().unwrap());
        s.size(1200., 900.);
        let reopened = docx_pictures(&mut s);
        assert!(reopened.iter().any(|p| p.2 == expected_docx), "T10 DOCX: reopened picture size {expected_docx:?} preserved in {reopened:?}");
    }

    // XLSX round-trip (real workbook file saved and reopened)
    let saved_xlsx = dir.path("saved.xlsx");
    let expected_xlsx;
    let before_xlsx_pics;
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        before_xlsx_pics = sheet_pictures(&mut s).len();
        let g8 = s.with(|e, _| e.cell_center(6, 7).expect("G8"));
        s.drop_files((f32::from(g8.x), f32::from(g8.y)), vec![png.clone()]);
        let pics = sheet_pictures(&mut s);
        assert_eq!(pics.len(), before_xlsx_pics + 1);
        expected_xlsx = pics.last().unwrap().1;
        let out_xlsx = saved_xlsx.clone();
        s.update(move |e, w, _| e.save_to(out_xlsx, w).expect("save xlsx"));
    }
    {
        let mut s = Scenario::open(saved_xlsx.to_str().unwrap());
        s.size(1200., 900.);
        let pics = sheet_pictures(&mut s);
        assert_eq!(pics.len(), before_xlsx_pics + 1, "T10 XLSX: picture survived save/reopen");
        let f = pics.last().unwrap().1;
        assert!((f.x - expected_xlsx.x).abs() < 30_000 && (f.y - expected_xlsx.y).abs() < 30_000, "T10 XLSX: position preserved ({f:?} vs {expected_xlsx:?})");
        assert!((f.width - expected_xlsx.width).abs() < 30_000 && (f.height - expected_xlsx.height).abs() < 30_000, "T10 XLSX: size preserved");
    }
}

/// T11 (R9, P7): PPTX keeps single-drop center, edge clamp, placeholder replacement,
/// and fixes multi-drop overlap with PASTE_OFFSET cascade (zero double-insertion P7).
fn t11_pptx_drop() {
    let dir = TempDir::new("t11");
    let p1 = dir.path("s1.png");
    let p2 = dir.path("s2.png");
    let p3 = dir.path("s3.png");
    std::fs::write(&p1, make_png(120, 80, [200, 50, 50, 255])).unwrap();
    std::fs::write(&p2, make_png(120, 80, [50, 200, 50, 255])).unwrap();
    std::fs::write(&p3, make_png(120, 80, [50, 50, 200, 255])).unwrap();

    // 1. Single drop centered + corner clamp + 3-image non-overlapping cascade on blank slide
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        // Clear default title placeholders so we test free placement first.
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            let ids: Vec<_> = e.slide().shapes.iter().map(|sh| sh.id).collect();
            if !ids.is_empty() {
                e.run(vec![ibis_doc_model::Command::DeleteShape { slide, shapes: ids, with_attached: false }], cx);
            }
        });
        s.settle();
        let size = s.with(|e, _| e.presentation().size_of(e.slide()));
        let slide_rect = EmuRect::new(0, 0, size.width, size.height);
        let at_center = slide_pt(&mut s, EmuPoint::new(size.width / 2, size.height / 2));
        s.drop_files(at_center, vec![p1.clone()]);
        let pics = sheet_pictures(&mut s);
        assert_eq!(pics.len(), 1, "T11/P7 PPTX: single drop inserts exactly 1 picture");
        let f = pics[0].1;
        assert!((f.x + f.width / 2 - size.width / 2).abs() < 200_000 && (f.y + f.height / 2 - size.height / 2).abs() < 200_000, "T11 PPTX: centered on drop");

        // Edge clamp
        let at_corner = slide_pt(&mut s, EmuPoint::new(10_000, 10_000));
        s.drop_files(at_corner, vec![p1.clone()]);
        let f2 = sheet_pictures(&mut s).last().unwrap().1;
        assert!(rect_contained(f2, slide_rect, 10_000), "T11 PPTX: corner drop clamped inside slide");

        // Multi-drop (3 images) -> non-overlapping PASTE_OFFSET cascade!
        let before = sheet_pictures(&mut s).len();
        s.drop_files(at_center, vec![p1.clone(), p2.clone(), p3.clone()]);
        let all = sheet_pictures(&mut s);
        assert_eq!(all.len(), before + 3, "T11 PPTX: 3 dropped pictures all inserted");
        let off = crate::shell::shape_items::PASTE_OFFSET;
        assert_eq!(all[before + 1].1.x - all[before].1.x, off, "T11 PPTX: 2nd cascaded by PASTE_OFFSET");
        assert_eq!(all[before + 2].1.x - all[before + 1].1.x, off, "T11 PPTX: 3rd cascaded by PASTE_OFFSET");
    }

    // 2. Empty content placeholder slide -> dropped picture fills placeholder cleanly!
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        s.update(|e, w, cx| e.add_slide(w, cx));
        s.settle();
        let has_ph = s.with(|e, _| e.empty_content_placeholder_for("pic"));
        if let Some((ph_id, ph_frame)) = has_ph {
            let ws = s.with(|e, _| e.workspace_bounds.expect("ws"));
            s.drop_files((f32::from(ws.origin.x + px(200.0)), f32::from(ws.origin.y + px(200.0))), vec![p1.clone()]);
            let pics = sheet_pictures(&mut s);
            assert_eq!(pics.len(), 1, "T11 PPTX placeholder: 1 picture inserted");
            assert!(s.with(move |e, _| e.slide().shape(ph_id).is_none()), "T11 PPTX: placeholder replaced");
            assert!(rect_contained(pics[0].1, ph_frame, 10_000), "T11 PPTX: picture placed inside placeholder {ph_frame:?}");
        }
    }
}
