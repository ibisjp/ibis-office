// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 限られたグリッド表示 (#273): with the setting `xlsx.grid.limited` on, the sheet shows a grid of a size of its own (the design `tasks/doc/design/273-limited-grid.md`), not Excel's
//! whole grid: the size the sheet's hidden name `_ibis_grid` says (`ibis_doc_model::grid_size`), or the settings' for a sheet with no name, and never less than its data needs. The
//! grid does not grow by itself when the selection nears its edge; the + after the last column and below the last row, and a paste that is larger, make it larger. Off (the
//! default), nothing here is used.

use gpui_kit::{Bounds, Pixels, Point, px};
use ibis_doc_model::grid_size::named_grid;
use ibis_doc_model::{Presentation, Sheet, SlideId};

/// The columns and rows of the limited grid of the sheet on `slide` (counts): what the name `_ibis_grid` of the sheet says, or the settings' size for a sheet with no name
/// (`default`), and never less than the cells, the merged cells and the sheet's drawn things need (a file that has data outside its name keeps it: the grid grows to show it,
/// within Excel's own limits). A limited grid is not made smaller than 1 x 1.
pub(crate) fn size(presentation: &Presentation, slide: SlideId, sheet: &Sheet, default: (u32, u32)) -> (u32, u32) {
    let named = presentation.workbook.as_deref().and_then(|wb| wb.sheets.iter().position(|s| s.slide == Some(slide)).and_then(|index| named_grid(wb, index)));
    let (mut columns, mut rows) = named.unwrap_or(default);
    for cell in sheet.cells.iter() {
        columns = columns.max(cell.column + 1);
        rows = rows.max(cell.row + 1);
    }
    for m in &sheet.merges {
        columns = columns.max(m.last_column + 1);
        rows = rows.max(m.last_row + 1);
    }
    (columns.clamp(1, 16_384), rows.clamp(1, 1_048_576))
}

/// The model to save with the size of every worksheet's grid in its name `_ibis_grid` (the setting on: T50, T54): the name a sheet has or, for a sheet with none, the settings' size, and
/// the larger one when the cells of the sheet go beyond it. A model that has the names already is not copied.
pub(crate) fn with_names(presentation: std::borrow::Cow<'_, Presentation>, default: (u32, u32)) -> std::borrow::Cow<'_, Presentation> {
    let Some(workbook) = presentation.workbook.as_deref() else { return presentation };
    let mut wanted: Vec<(usize, (u32, u32))> = Vec::new();
    for (index, entry) in workbook.sheets.iter().enumerate() {
        let Some(slide) = entry.slide else { continue };
        let Some(sheet) = presentation.slide(slide).and_then(ibis_doc_model::sheet_calc::sheet_of_slide) else { continue };
        let size = size(&presentation, slide, sheet, default);
        if named_grid(workbook, index) != Some(size) {
            wanted.push((index, size));
        }
    }
    if wanted.is_empty() {
        return presentation;
    }
    let mut copy = presentation.into_owned();
    if let Some(workbook) = copy.workbook.as_mut() {
        let workbook = std::sync::Arc::make_mut(workbook);
        for (index, (columns, rows)) in wanted {
            ibis_doc_model::grid_size::set_named_grid(workbook, index, columns, rows);
        }
    }
    std::borrow::Cow::Owned(copy)
}

/// The size in pixels of the grid to show for `sheet` at `scale` (pixels per EMU), if this window limits it (`Resources::grid_limit`).
pub(crate) fn limit_px(sheet: &Sheet, scale: f32, limit: Option<(u32, u32)>) -> Option<(f32, f32)> {
    let (columns, rows) = limit?;
    let zoom = super::sheet_view::screen_zoom_for_scale(scale);
    Some((
        sheet.zoomed_column_offset(columns as usize, zoom) as f32 * scale,
        sheet.zoomed_row_offset(rows as usize, zoom) as f32 * scale,
    ))
}

/// Single source of truth for the clipped limited-grid rectangle in window pixels (`K0172`: R1, R6, R9, R16).
/// Snaps the grid edges on the exact same device-pixel grid as `sheet_view::on_pixels_bounds` so the last
/// column/row grid line stays visible while zero pixels leak past the grid at any zoom or DPI.
/// In a right-to-left sheet, the limited grid sits at the right end of `canvas_width` (`[canvas_width - lw, canvas_width]`)
/// flush with the row headers on the right.
pub(crate) fn grid_clip_bounds(
    origin: Point<Pixels>,
    limit: Option<(f32, f32)>,
    canvas_width: f32,
    right_to_left: bool,
    scale_factor: f32,
) -> Option<Bounds<Pixels>> {
    let (lw, lh) = limit?;
    let sf = scale_factor.max(1.0);
    let snap = |v: f32| (v * sf).round() / sf;
    let (left, right) = if right_to_left {
        let right_edge = f32::from(origin.x) + canvas_width.max(lw);
        let left_edge = (right_edge - lw).max(f32::from(origin.x));
        (px(snap(left_edge)), px(snap(right_edge)))
    } else {
        (origin.x, px(snap(f32::from(origin.x) + lw)))
    };
    let bottom = px(snap(f32::from(origin.y) + lh));
    Some(Bounds::new(
        gpui_kit::point(left, origin.y),
        gpui_kit::size((right - left).max(px(0.0)), (bottom - origin.y).max(px(0.0))),
    ))
}

/// Painted workspace-local pixel spans of the column/row header strips and frozen-pane divider lines
/// when limited grid is on (`K0172`: R2, R3, R4, R8, R16).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BandSpans {
    /// Column header strip & horizontal frozen divider span `[x0, x1]` (workspace-local px).
    pub(crate) col: (f32, f32),
    /// Row header strip & vertical frozen divider span `[y0, y1]` (workspace-local px).
    pub(crate) row: (f32, f32),
}

/// Inputs for [`band_spans`], shared by `sheet_ui::render_sheet_headers` and
/// `workspace_hooks::render_frozen_panes`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BandSpansInput {
    pub(crate) win_size: (f32, f32),
    pub(crate) head_size: (f32, f32),
    pub(crate) grid_end: (f32, f32),
    pub(crate) scroll_shift: (f32, f32),
    pub(crate) pane_shift: (f32, f32),
    pub(crate) frozen_left_rtl: f32,
    pub(crate) split: (f32, f32),
    pub(crate) frozen_counts: (u32, u32),
    pub(crate) grid_caps: (usize, usize),
    pub(crate) right_to_left: bool,
    pub(crate) mirror_span_x: (f32, f32),
}

/// Compute `BandSpans` from the limited grid's last column/row edge, scroll offset, frozen split, and RTL flag.
/// Shared by `sheet_ui::render_sheet_headers` and `workspace_hooks::render_frozen_panes` so headers and
/// frozen divider lines always end at the exact same grid edge.
pub(crate) fn band_spans(input: BandSpansInput) -> BandSpans {
    let (win_w, win_h) = input.win_size;
    let (head_w, head_h) = input.head_size;
    let (grid_end_x, grid_end_y) = input.grid_end;
    let (split_x, split_y) = input.split;
    let (frozen_cols, frozen_rows) = input.frozen_counts;
    let (col_cap, row_cap) = input.grid_caps;
    let (mirror_end_x, mirror_start_x) = input.mirror_span_x;

    let col = if input.right_to_left {
        let max_x = (win_w - head_w).max(0.0);
        let start = if frozen_cols as usize >= col_cap {
            (input.frozen_left_rtl + mirror_end_x).max(split_x)
        } else {
            (input.scroll_shift.0 + mirror_end_x).min(split_x)
        }
        .clamp(0.0, max_x);
        let end = if frozen_cols > 0 {
            max_x
        } else {
            (input.scroll_shift.0 + mirror_start_x).clamp(start, max_x)
        };
        (start, end)
    } else {
        let end = if frozen_cols as usize >= col_cap {
            (input.pane_shift.0 + grid_end_x).min(split_x)
        } else {
            (input.scroll_shift.0 + grid_end_x).max(split_x)
        };
        (0.0, end.clamp(head_w.min(win_w), win_w.max(0.0)))
    };

    let row_end = if frozen_rows as usize >= row_cap {
        (input.pane_shift.1 + grid_end_y).min(split_y)
    } else {
        (input.scroll_shift.1 + grid_end_y).max(split_y)
    };
    let row = (0.0, row_end.clamp(head_h.min(win_h), win_h.max(0.0)));

    BandSpans { col, row }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::point;

    #[test]
    fn grid_clip_bounds_snaps_far_edge_on_device_pixels() {
        let origin = point(px(40.0), px(24.0));
        // 1.5x DPI (Windows 150%), odd fractional width from 33% zoom.
        let b = grid_clip_bounds(origin, Some((100.33, 50.67)), 100.33, false, 1.5).unwrap();
        let right_dev = (f32::from(b.origin.x + b.size.width) * 1.5).round();
        let bottom_dev = (f32::from(b.origin.y + b.size.height) * 1.5).round();
        assert!((f32::from(b.origin.x + b.size.width) * 1.5 - right_dev).abs() < 1e-4);
        assert!((f32::from(b.origin.y + b.size.height) * 1.5 - bottom_dev).abs() < 1e-4);
        assert!(grid_clip_bounds(origin, None, 100.33, false, 1.5).is_none());

        // RTL narrow grid (320 px wide) inside 860 px canvas sits at [540, 860] flush with right row headers.
        let rtl = grid_clip_bounds(point(px(0.0), px(24.0)), Some((320.0, 200.0)), 860.0, true, 1.0).unwrap();
        assert_eq!(f32::from(rtl.origin.x), 540.0);
        assert_eq!(f32::from(rtl.origin.x + rtl.size.width), 860.0);
        assert_eq!(f32::from(rtl.origin.y + rtl.size.height), 224.0);
    }

    #[test]
    fn band_spans_ltr_frozen_and_past_grid_freeze() {
        // 8x10 grid, 3 rows frozen (split_y = 24 + 60 = 84), total grid 500x200 in 900x640 window.
        let s = band_spans(BandSpansInput {
            win_size: (900.0, 640.0),
            head_size: (40.0, 24.0),
            grid_end: (540.0, 224.0),
            scroll_shift: (0.0, 0.0),
            pane_shift: (0.0, 0.0),
            frozen_left_rtl: 0.0,
            split: (40.0, 84.0),
            frozen_counts: (0, 3),
            grid_caps: (8, 10),
            right_to_left: false,
            mirror_span_x: (0.0, 0.0),
        });
        assert_eq!(s.col, (0.0, 540.0));
        assert_eq!(s.row, (0.0, 224.0));

        // T33: freeze past grid (frozen_rows = 20 > row_cap = 10), split_y = 424 > 224 -> clamped to 224.
        let past = band_spans(BandSpansInput {
            win_size: (900.0, 640.0),
            head_size: (40.0, 24.0),
            grid_end: (540.0, 224.0),
            scroll_shift: (0.0, 0.0),
            pane_shift: (0.0, 0.0),
            frozen_left_rtl: 0.0,
            split: (40.0, 424.0),
            frozen_counts: (0, 20),
            grid_caps: (8, 10),
            right_to_left: false,
            mirror_span_x: (0.0, 0.0),
        });
        assert_eq!(past.row, (0.0, 224.0));
    }

    #[test]
    fn band_spans_rtl_stops_at_last_column_left() {
        // RTL: row headers on right (head_w = 40 -> 860..900), 5 cols of 64 px at canvas left -> 0..320.
        let s = band_spans(BandSpansInput {
            win_size: (900.0, 640.0),
            head_size: (40.0, 24.0),
            grid_end: (320.0, 224.0),
            scroll_shift: (0.0, 0.0),
            pane_shift: (0.0, 0.0),
            frozen_left_rtl: 0.0,
            split: (860.0, 24.0),
            frozen_counts: (0, 0),
            grid_caps: (5, 10),
            right_to_left: true,
            mirror_span_x: (0.0, 320.0),
        });
        assert_eq!(s.col, (0.0, 320.0));
        assert_eq!(s.row, (0.0, 224.0));
    }
}
