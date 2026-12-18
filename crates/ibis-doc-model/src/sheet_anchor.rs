// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Worksheet drawing anchors (`xdr:twoCellAnchor`, `xdr:oneCellAnchor`, `xdr:absoluteAnchor`):
//! single source of truth for resolving, creating, shifting, and collapsing worksheet objects
//! across load, row/column hide/collapse/filter/resize edits, hit-testing, rendering, PDF export,
//! and `.xlsx` save (#439 D1–D3).

use crate::geometry::{Emu, EmuRect};
use crate::model::{ObjectPlacement, Shape, ShapeId, ShapeKind, Slide};
use crate::sheet::Sheet;
use ibis_calc::formula::Axis;

/// A corner anchored to a worksheet cell: zero-based column/row plus EMU offsets inside that cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellAnchorPoint {
    pub col: u32,
    pub col_off: Emu,
    pub row: u32,
    pub row_off: Emu,
}

impl CellAnchorPoint {
    pub const fn new(col: u32, col_off: Emu, row: u32, row_off: Emu) -> Self {
        Self { col, col_off, row, row_off }
    }
}

/// Worksheet drawing anchor stored non-destructively alongside a shape ([`Slide::shape_anchors`]).
///
/// Preserves the cell coordinates even while rows/columns are hidden, collapsed, or filtered to
/// zero height/width so expanding or unhiding restores the exact original frame and saving while
/// collapsed preserves the `<xdr:from>`/`<xdr:to>` coordinates (#439 D1).
///
/// For shapes rotated nearer a quarter turn (45°–135°, 225°–315°), the anchor represents the
/// quarter-turned anchor box (`anchor_box`), matching OOXML `xdr:twoCellAnchor` and Excel 365.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetAnchor {
    TwoCell { from: CellAnchorPoint, to: CellAnchorPoint },
    OneCell { from: CellAnchorPoint, width: Emu, height: Emu },
    Absolute { rect: EmuRect },
}

impl SheetAnchor {
    /// The top-left cell corner for cell-anchored variants.
    pub const fn from_point(self) -> Option<CellAnchorPoint> {
        match self {
            Self::TwoCell { from, .. } | Self::OneCell { from, .. } => Some(from),
            Self::Absolute { .. } => None,
        }
    }
}

/// Whether a shape turned `rotation` (60 000ths of a degree, clockwise) is anchored by its box
/// turned a quarter (45°..135°, 225°..315°; #365 T24e).
pub fn quarter_turned(rotation: i64) -> bool {
    let d = rotation.rem_euclid(21_600_000);
    (2_700_000..8_100_000).contains(&d) || (13_500_000..18_900_000).contains(&d)
}

/// The anchor's box of a shape of `frame` turned `rotation`, and (the same swap again) the
/// shape's frame of an anchor's box.
pub fn anchor_box(frame: EmuRect, rotation: i64) -> EmuRect {
    if !quarter_turned(rotation) {
        return frame;
    }
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    EmuRect::new(cx - frame.height / 2, cy - frame.width / 2, frame.height, frame.width)
}

/// Effective [`ObjectPlacement`] of `shape` on `slide`.
pub fn effective_placement(slide: &Slide, shape: &Shape) -> ObjectPlacement {
    slide.shape_placements.get(&shape.id).copied().unwrap_or_default()
}

/// Resolve one cell-anchored point against the sheet's current column/row sizes.
///
/// Offsets are clamped to the current cell's visible extent (`0` when the row/column is hidden),
/// matching Excel 365 and `reader.rs` (K0231).
pub fn resolve_point(sheet: &Sheet, p: CellAnchorPoint) -> (Emu, Emu) {
    let xs = sheet.column_offsets();
    let ys = sheet.row_offsets();
    let x = resolve_axis(&xs, &sheet.columns, sheet.default_column, p.col, p.col_off);
    let y = resolve_axis(&ys, &sheet.rows, sheet.default_row, p.row, p.row_off);
    (x, y)
}

fn resolve_axis(offsets: &[Emu], sizes: &[Emu], default_size: Emu, index: u32, off: Emu) -> Emu {
    let i = index as usize;
    let (start, cell_size) = if i < sizes.len() {
        (offsets[i], sizes[i])
    } else {
        let last = offsets.last().copied().unwrap_or(0);
        let extra = (i - sizes.len()) as i64;
        (last.saturating_add(extra.saturating_mul(default_size.max(0))), default_size.max(0))
    };
    let clamped = off.clamp(0, cell_size.max(0));
    start.saturating_add(clamped)
}

/// Resolve the raw anchor box (before quarter-turn swap) from `anchor` on `sheet`.
pub fn resolve_anchor_rect(sheet: &Sheet, anchor: SheetAnchor) -> EmuRect {
    match anchor {
        SheetAnchor::TwoCell { from, to } => {
            let (x0, y0) = resolve_point(sheet, from);
            let (x1, y1) = resolve_point(sheet, to);
            EmuRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
        }
        SheetAnchor::OneCell { from, width, height } => {
            let (x0, y0) = resolve_point(sheet, from);
            EmuRect::new(x0, y0, width.max(0), height.max(0))
        }
        SheetAnchor::Absolute { rect } => rect,
    }
}

/// Resolve a shape's current frame on `sheet` according to its `placement` mode and preserved
/// `anchor` (#439 D1, Excel 365 COM truth):
/// - `Free`: position and size are completely unchanged.
/// - `MoveOnly`: top-left follows `from`, size stays constant.
/// - `MoveAndSize`: both `from` and `to` follow cell visibility/size (collapses to 0 when all
///   spanned rows or columns are hidden, and restores 100% when shown again).
pub fn resolve_shape_frame(
    sheet: &Sheet,
    anchor: SheetAnchor,
    placement: ObjectPlacement,
    current_frame: EmuRect,
    rotation: i32,
) -> EmuRect {
    match placement {
        ObjectPlacement::Free => current_frame,
        ObjectPlacement::MoveOnly => {
            let cur_box = anchor_box(current_frame, rotation as i64);
            let raw = match anchor {
                SheetAnchor::OneCell { from, width, height } => {
                    let (x, y) = resolve_point(sheet, from);
                    EmuRect::new(x, y, width.max(0), height.max(0))
                }
                SheetAnchor::TwoCell { from, .. } => {
                    let (x, y) = resolve_point(sheet, from);
                    EmuRect::new(x, y, cur_box.width.max(0), cur_box.height.max(0))
                }
                SheetAnchor::Absolute { rect } => EmuRect::new(rect.x, rect.y, cur_box.width.max(0), cur_box.height.max(0)),
            };
            anchor_box(raw, rotation as i64)
        }
        ObjectPlacement::MoveAndSize => {
            let raw = resolve_anchor_rect(sheet, anchor);
            anchor_box(raw, rotation as i64)
        }
    }
}

/// Compute a [`SheetAnchor`] from `frame` on `sheet` for `placement`.
pub fn anchor_from_frame(sheet: &Sheet, frame: EmuRect, rotation: i32, placement: ObjectPlacement) -> SheetAnchor {
    let boxed = anchor_box(frame, rotation as i64);
    match placement {
        ObjectPlacement::MoveAndSize => {
            let ((c0, co0), (r0, ro0)) = sheet.locate_emu(boxed.x, boxed.y);
            let ((c1, co1), (r1, ro1)) = sheet.locate_emu(boxed.x + boxed.width, boxed.y + boxed.height);
            SheetAnchor::TwoCell {
                from: CellAnchorPoint::new(c0, co0, r0, ro0),
                to: CellAnchorPoint::new(c1, co1, r1, ro1),
            }
        }
        ObjectPlacement::MoveOnly => {
            let ((c0, co0), (r0, ro0)) = sheet.locate_emu(boxed.x, boxed.y);
            SheetAnchor::OneCell {
                from: CellAnchorPoint::new(c0, co0, r0, ro0),
                width: boxed.width.max(0),
                height: boxed.height.max(0),
            }
        }
        ObjectPlacement::Free => SheetAnchor::Absolute { rect: boxed },
    }
}

/// Compute a two-cell anchor `(from, to)` for a shape, preferring its preserved non-destructive
/// [`SheetAnchor`] when available (so saving while collapsed preserves `<xdr:from>`/`<xdr:to>`).
pub fn two_cell_corners_for_save(sheet: &Sheet, anchor: Option<SheetAnchor>, frame: EmuRect, rotation: i32) -> (CellAnchorPoint, CellAnchorPoint) {
    match anchor {
        Some(SheetAnchor::TwoCell { from, to }) => (from, to),
        Some(SheetAnchor::OneCell { from, width, height }) => {
            let (x0, y0) = resolve_point(sheet, from);
            let ((c1, co1), (r1, ro1)) = sheet.locate_emu(x0 + width.max(0), y0 + height.max(0));
            (from, CellAnchorPoint::new(c1, co1, r1, ro1))
        }
        Some(SheetAnchor::Absolute { rect }) => {
            let ((c0, co0), (r0, ro0)) = sheet.locate_emu(rect.x, rect.y);
            let ((c1, co1), (r1, ro1)) = sheet.locate_emu(rect.x + rect.width, rect.y + rect.height);
            (CellAnchorPoint::new(c0, co0, r0, ro0), CellAnchorPoint::new(c1, co1, r1, ro1))
        }
        None => {
            let boxed = anchor_box(frame, rotation as i64);
            let ((c0, co0), (r0, ro0)) = sheet.locate_emu(boxed.x, boxed.y);
            let ((c1, co1), (r1, ro1)) = sheet.locate_emu(boxed.x + boxed.width, boxed.y + boxed.height);
            (CellAnchorPoint::new(c0, co0, r0, ro0), CellAnchorPoint::new(c1, co1, r1, ro1))
        }
    }
}

/// Compute two-cell anchor corners when saving after row/column sizes or visibility changed (#439 T17):
/// - `MoveAndSize`: preserves non-destructive `<from>`/`<to>` (so collapsed rows stay recoverable).
/// - `MoveOnly`: keeps `<from>` anchored and updates `<to>` to the current visible cell covering the preserved extent.
/// - `Free`: updates both `<from>` and `<to>` to the current visible cells covering the preserved position and extent.
pub fn two_cell_corners_for_grid_resync(
    sheet: &Sheet,
    anchor: Option<SheetAnchor>,
    placement: ObjectPlacement,
    frame: EmuRect,
    rotation: i32,
) -> (CellAnchorPoint, CellAnchorPoint) {
    match placement {
        ObjectPlacement::MoveAndSize => two_cell_corners_for_save(sheet, anchor, frame, rotation),
        ObjectPlacement::MoveOnly | ObjectPlacement::Free => {
            let boxed = anchor_box(frame, rotation as i64);
            let ((c0, co0), (r0, ro0)) = sheet.locate_emu(boxed.x, boxed.y);
            let ((c1, co1), (r1, ro1)) = sheet.locate_emu(boxed.x + boxed.width, boxed.y + boxed.height);
            let vis_from = CellAnchorPoint::new(c0, co0, r0, ro0);
            let vis_to = CellAnchorPoint::new(c1, co1, r1, ro1);
            if placement == ObjectPlacement::MoveOnly {
                (anchor.and_then(SheetAnchor::from_point).unwrap_or(vis_from), vis_to)
            } else {
                (vis_from, vis_to)
            }
        }
    }
}

/// Shift a [`SheetAnchor`] when rows or columns are inserted (`delta > 0`) or deleted (`delta < 0`).
pub fn shift_anchor(anchor: SheetAnchor, placement: ObjectPlacement, axis: Axis, at: u32, delta: i64) -> SheetAnchor {
    if placement == ObjectPlacement::Free || delta == 0 {
        return anchor;
    }
    let max_idx: u32 = match axis {
        Axis::Rows => 1_048_575,
        Axis::Columns => 16_383,
    };
    let shift_one = |idx: u32, off: Emu| -> (u32, Emu) {
        if delta > 0 {
            if idx >= at {
                ((idx as i64 + delta).min(max_idx as i64) as u32, off)
            } else {
                (idx, off)
            }
        } else {
            let del = (-delta) as u32;
            if idx < at {
                (idx, off)
            } else if idx >= at.saturating_add(del) {
                (idx - del, off)
            } else {
                (at.min(max_idx), 0)
            }
        }
    };
    let shift_point = |mut pt: CellAnchorPoint| -> CellAnchorPoint {
        match axis {
            Axis::Rows => {
                let (r, ro) = shift_one(pt.row, pt.row_off);
                pt.row = r;
                pt.row_off = ro;
            }
            Axis::Columns => {
                let (c, co) = shift_one(pt.col, pt.col_off);
                pt.col = c;
                pt.col_off = co;
            }
        }
        pt
    };
    match anchor {
        SheetAnchor::TwoCell { from, to } => match placement {
            ObjectPlacement::MoveAndSize => SheetAnchor::TwoCell { from: shift_point(from), to: shift_point(to) },
            ObjectPlacement::MoveOnly => SheetAnchor::TwoCell { from: shift_point(from), to },
            ObjectPlacement::Free => anchor,
        },
        SheetAnchor::OneCell { from, width, height } => SheetAnchor::OneCell { from: shift_point(from), width, height },
        SheetAnchor::Absolute { .. } => anchor,
    }
}

/// Whether `shape` is a picture placed *in* a cell (`Sheet::cell_images`) rather than a floating object.
pub fn is_in_cell_picture(sheet: &Sheet, shape: &Shape) -> bool {
    if sheet.cell_images.is_empty() || !matches!(shape.kind, ShapeKind::Picture(_)) {
        return false;
    }
    let xs = sheet.column_offsets();
    let ys = sheet.row_offsets();
    let cx = shape.frame.x + shape.frame.width / 2;
    let cy = shape.frame.y + shape.frame.height / 2;
    sheet.cell_images.iter().any(|img| {
        let (col, row) = (img.column as usize, img.row as usize);
        col + 1 < xs.len()
            && row + 1 < ys.len()
            && (xs[col]..=xs[col + 1]).contains(&cx)
            && (ys[row]..=ys[row + 1]).contains(&cy)
    })
}

/// Ensure every floating shape on a worksheet slide has an entry in [`Slide::shape_anchors`].
/// Called before mutating row/column sizes or visibility so even programmatically inserted shapes
/// have their pre-edit cell anchor captured non-destructively.
pub fn ensure_sheet_anchors(slide: &mut Slide) {
    let Some(sheet) = slide.shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Sheet(sh) => Some(sh.clone()),
        _ => None,
    }) else {
        return;
    };
    let mut additions: Vec<(ShapeId, SheetAnchor)> = Vec::new();
    for shape in &slide.shapes {
        if matches!(shape.kind, ShapeKind::Sheet(_))
            || slide.shape_anchors.contains_key(&shape.id)
            || slide.is_attached(shape.id)
            || is_in_cell_picture(&sheet, shape)
        {
            continue;
        }
        let placement = effective_placement(slide, shape);
        additions.push((shape.id, anchor_from_frame(&sheet, shape.frame, shape.rotation, placement)));
    }
    for (id, anchor) in additions {
        slide.shape_anchors.insert(id, anchor);
    }
}

/// Update the frame of every anchored shape on a worksheet slide from its preserved
/// [`Slide::shape_anchors`] without mutating the anchor itself (#439 D1).
pub fn sync_anchored_shapes(slide: &mut Slide) {
    let Some(sheet) = slide.shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Sheet(sh) => Some(sh.clone()),
        _ => None,
    }) else {
        return;
    };
    let mut attached_moves: Vec<(ShapeId, EmuRect, EmuRect)> = Vec::new();
    for shape in &mut slide.shapes {
        if matches!(shape.kind, ShapeKind::Sheet(_)) || slide.attached.values().any(|ids| ids.contains(&shape.id)) {
            continue;
        }
        let Some(&anchor) = slide.shape_anchors.get(&shape.id) else {
            continue;
        };
        let placement = slide.shape_placements.get(&shape.id).copied().unwrap_or_default();
        let old_frame = shape.frame;
        let new_frame = resolve_shape_frame(&sheet, anchor, placement, old_frame, shape.rotation);
        if new_frame != old_frame {
            shape.frame = new_frame;
            if let Some(children) = slide.attached.get(&shape.id) {
                for &child in children {
                    attached_moves.push((child, old_frame, new_frame));
                }
            }
        }
    }
    for (child_id, from, to) in attached_moves {
        if let Some(child) = slide.shapes.iter_mut().find(|s| s.id == child_id) {
            if from.width > 0 && from.height > 0 && to.width > 0 && to.height > 0 {
                let scale = |v: i64, origin: i64, span: i64, new_origin: i64, new_span: i64| -> i64 {
                    new_origin + ((v - origin) as i128 * new_span as i128 / span as i128) as i64
                };
                let x0 = scale(child.frame.x, from.x, from.width, to.x, to.width);
                let y0 = scale(child.frame.y, from.y, from.height, to.y, to.height);
                let x1 = scale(child.frame.right(), from.x, from.width, to.x, to.width);
                let y1 = scale(child.frame.bottom(), from.y, from.height, to.y, to.height);
                child.frame = EmuRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0));
            }
        }
    }
}

/// Whether all rows or columns spanned by a `TwoCell` anchor are hidden (zero size).
fn span_collapsed(sizes: &[Emu], default_size: Emu, from_idx: u32, to_idx: u32, to_off: Emu) -> bool {
    let last = if to_off == 0 && to_idx > from_idx { to_idx - 1 } else { to_idx };
    if from_idx > last {
        return false;
    }
    for idx in from_idx..=last {
        let size = sizes.get(idx as usize).copied().unwrap_or(default_size);
        if size > 0 {
            return false;
        }
    }
    true
}

fn is_shape_collapsed_direct(slide: &Slide, sheet: &Sheet, shape: &Shape) -> bool {
    if matches!(shape.kind, ShapeKind::Line(_)) {
        if shape.frame.width <= 0 && shape.frame.height <= 0 {
            return true;
        }
        if effective_placement(slide, shape) == ObjectPlacement::MoveAndSize
            && let Some(SheetAnchor::TwoCell { from, to }) = slide.shape_anchors.get(&shape.id)
        {
            return span_collapsed(&sheet.rows, sheet.default_row, from.row, to.row, to.row_off)
                || span_collapsed(&sheet.columns, sheet.default_column, from.col, to.col, to.col_off);
        }
        return false;
    }
    shape.frame.width <= 0 || shape.frame.height <= 0
}

/// Whether `shape` on a worksheet slide is collapsed to zero effective width or height by hidden
/// rows/columns/outline/filter (#439 D3).
///
/// Always returns `false` on non-worksheet slides (PPTX) and for the `Sheet` grid itself.
pub fn is_shape_collapsed(slide: &Slide, shape: &Shape) -> bool {
    if matches!(shape.kind, ShapeKind::Sheet(_)) {
        return false;
    }
    let Some(sheet) = slide.shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Sheet(sh) => Some(sh.as_ref()),
        _ => None,
    }) else {
        return false;
    };
    if slide.is_attached(shape.id)
        && let Some((owner_id, _)) = slide.attached.iter().find(|(_, ids)| ids.contains(&shape.id))
        && let Some(owner) = slide.shape(*owner_id)
    {
        return is_shape_collapsed_direct(slide, sheet, owner);
    }
    is_shape_collapsed_direct(slide, sheet, shape)
}
