// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The workbook's part of a window's view (`shell/view_state.rs`), taken before the file is read again and put
//! back after: the shown sheet, every sheet's selected cell and range, and every visited sheet's scroll kept by
//! visible row and column index (not raw pixels, K0234) so hidden / filtered / collapsed rows and columns, row
//! additions/deletions, filter changes, zoom and frozen panes all restore the same top visible row and left
//! visible column. A sheet is found by its name; if it is gone, the one at the same position (or the last).

use gpui_kit::*;
use ibis_doc_model::{Sheet, SlideId};

use crate::ext::*;
use crate::sheet_ui::{MAX_SHEET_COLUMNS, MAX_SHEET_ROWS, SCROLLBAR_ROOM};
use crate::shell::editor::BaseEditor;
use crate::view_position::{axis_line, defaults, offset_at};

/// What a worksheet's scrolling pane shows at its top-left edge: the first visible row and column
/// (skipping hidden / filtered / collapsed ones, starting at the frozen split when panes are frozen)
/// and how many pixels of that row / column are scrolled above / left of the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetScrollPosition {
    pub top_row: u32,
    pub top_offset_px: f32,
    pub left_column: u32,
    pub left_offset_px: f32,
}

/// One axis of a sheet's scroll, saved as the first visible index and the in-cell EMU offset (zoom-independent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeptAxisScroll {
    pub index: u32,
    pub offset_emu: i64,
    /// Whether `index` was inside the sheet's data extent when saved (used to clamp on truncation, R3b).
    pub within_data: bool,
}

/// The scroll kept for one worksheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SheetScroll {
    pub name: Option<String>,
    pub row: KeptAxisScroll,
    pub column: KeptAxisScroll,
    /// Kept raw pixel scroll for split panes (whose panes scroll independently) and right-to-left X axis.
    pub raw_scroll: Point<Pixels>,
}

/// The view of one worksheet's selection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SheetCursor {
    pub name: Option<String>,
    pub cell: (u32, u32),
    pub end: Option<(u32, u32)>,
    pub cell_within_data: (bool, bool),
    pub end_within_data: Option<(bool, bool)>,
}

/// What a workbook's window keeps over an external reload.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeptView {
    pub sheet_name: Option<String>,
    pub sheet_index: usize,
    pub sheet_count: usize,
    pub cursors: Vec<SheetCursor>,
    pub scrolls: Vec<SheetScroll>,
}

/// The first visible row and column of the currently shown worksheet, skipping hidden / filtered / collapsed
/// rows and columns and respecting frozen panes and zoom. Returns `None` if no worksheet is open.
pub fn first_visible_scroll_position(editor: &BaseEditor) -> Option<SheetScrollPosition> {
    let (shape, sheet) = editor.current_sheet()?;
    let scale = sheet_scale(editor, editor.zoom.unwrap_or_else(|| crate::sheet_zoom(sheet)));
    let offset = editor.workspace_scroll.offset();
    Some(sheet_scroll_position(sheet, (shape.frame.x, shape.frame.y), offset, scale))
}

fn sheet_scale(editor: &BaseEditor, zoom: f32) -> f32 {
    zoom * editor.px_per_inch_at_100() / ibis_doc_model::EMU_PER_INCH as f32
}

/// The number of data columns and rows in `sheet` (1 past the last cell or merge; 0 when empty).
fn data_extent(sheet: &Sheet) -> (u32, u32) {
    let mut cols = 0u32;
    let mut rows = 0u32;
    for cell in sheet.cells.iter() {
        cols = cols.max(cell.column + 1);
        rows = rows.max(cell.row + 1);
    }
    for merge in &sheet.merges {
        cols = cols.max(merge.last_column + 1);
        rows = rows.max(merge.last_row + 1);
    }
    (cols, rows)
}

/// Compute the visible top-left row/column and sub-cell pixel offsets for a sheet at `offset` and `scale`.
pub(crate) fn sheet_scroll_position(sheet: &Sheet, frame: (i64, i64), offset: Point<Pixels>, scale: f32) -> SheetScrollPosition {
    let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
    let (default_col, default_row) = defaults(sheet);
    let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
    let (top_row, top_offset_emu) =
        first_visible_axis(&ys, &sheet.rows, default_row, frame.1, frozen_rows, f32::from(offset.y), scale, MAX_SHEET_ROWS - 1);
    let (left_column, left_offset_emu) =
        first_visible_axis(&xs, &sheet.columns, default_col, frame.0, frozen_cols, f32::from(offset.x), scale, MAX_SHEET_COLUMNS - 1);
    SheetScrollPosition {
        top_row,
        top_offset_px: (top_offset_emu as f64 * scale as f64) as f32,
        left_column,
        left_offset_px: (left_offset_emu as f64 * scale as f64) as f32,
    }
}

fn kept_scroll_for_sheet(sheet: &Sheet, frame: (i64, i64), offset: Point<Pixels>, scale: f32, name: Option<String>) -> SheetScroll {
    let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
    let (default_col, default_row) = defaults(sheet);
    let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
    let (data_cols, data_rows) = data_extent(sheet);
    let (top_row, top_offset_emu) =
        first_visible_axis(&ys, &sheet.rows, default_row, frame.1, frozen_rows, f32::from(offset.y), scale, MAX_SHEET_ROWS - 1);
    let (left_col, left_offset_emu) =
        first_visible_axis(&xs, &sheet.columns, default_col, frame.0, frozen_cols, f32::from(offset.x), scale, MAX_SHEET_COLUMNS - 1);
    SheetScroll {
        name,
        row: KeptAxisScroll { index: top_row, offset_emu: top_offset_emu, within_data: top_row < data_rows },
        column: KeptAxisScroll { index: left_col, offset_emu: left_offset_emu, within_data: left_col < data_cols },
        raw_scroll: offset,
    }
}

/// First visible index and in-cell EMU offset at `scroll_px` (<= 0) for one axis.
/// Skips hidden / filtered / collapsed entries (size == 0) and starts at `frozen`.
pub(crate) fn first_visible_axis(
    offsets: &[i64],
    sizes: &[i64],
    default: i64,
    frame: i64,
    frozen: u32,
    scroll_px: f32,
    scale: f32,
    max_index: u32,
) -> (u32, i64) {
    let scale_f64 = (scale as f64).max(1e-9);
    let line = axis_line(frozen, offsets, default, frame);
    let abs_px = (-scroll_px).max(0.0);
    let scroll_emu = (abs_px as f64 / scale_f64).round() as i64;
    let view_emu = line + scroll_emu;
    // Absorb f32 scroll rounding (max(0.01 px, 0.5 ULP of scroll_px)) right before the next visible boundary
    // so round-tripping an exact row top never slips back into the bottom of the previous row, even at row 1,048,576.
    let f32_half_ulp = ((abs_px.next_up() - abs_px) as f64) * 0.5;
    let snap_emu = (0.01_f64.max(f32_half_ulp + 1e-4) / scale_f64).ceil() as i64;
    let last = offsets.last().copied().unwrap_or(0);
    let stored = sizes.len() as u32;

    let first_visible_from = |start: u32| -> u32 {
        let mut i = start.min(max_index);
        while (i as usize) < sizes.len() && sizes[i as usize] <= 0 && i < max_index {
            i += 1;
        }
        i
    };

    if view_emu < last {
        let k = offsets.partition_point(|&o| o <= view_emu);
        let raw_idx = k.saturating_sub(1) as u32;
        let idx = if raw_idx < frozen { first_visible_from(frozen) } else { first_visible_from(raw_idx) };
        let start = offset_at(offsets, default, idx);
        let height = if (idx as usize) < sizes.len() { sizes[idx as usize] } else { default.max(1) };
        let offset_emu = (view_emu - start).max(0);
        if height > snap_emu.saturating_mul(2) && height - offset_emu <= snap_emu && idx < max_index {
            return (first_visible_from(idx + 1), 0);
        }
        return (idx.min(max_index), offset_emu.min((height - 1).max(0)));
    }

    let def = default.max(1);
    let delta = (view_emu - last).max(0);
    let extra = delta / def;
    let mut rem = delta % def;
    let mut idx = ((stored as i64 + extra).min(max_index as i64) as u32).max(frozen);
    if (idx as usize) < sizes.len() && sizes[idx as usize] <= 0 {
        idx = first_visible_from(idx);
        rem = 0;
    } else if idx < max_index && def > snap_emu.saturating_mul(2) && def - rem <= snap_emu {
        idx = first_visible_from(idx + 1);
        rem = 0;
    }
    (idx, rem)
}

/// Compute the restored scroll distance (EMU, >= 0) for one axis from `kept`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn restore_axis_scroll_emu(
    offsets: &[i64],
    sizes: &[i64],
    default: i64,
    frame: i64,
    frozen: u32,
    data_count: u32,
    viewport_emu: Option<i64>,
    max_index: u32,
    kept: KeptAxisScroll,
) -> i64 {
    let line = axis_line(frozen, offsets, default, frame);
    let is_visible = |i: u32| -> bool {
        if (i as usize) < sizes.len() {
            sizes[i as usize] > 0
        } else {
            true
        }
    };
    let last_visible_in = |start: u32, end_excl: u32| -> Option<u32> {
        if start >= end_excl {
            return None;
        }
        (start..end_excl).rev().find(|&i| is_visible(i))
    };
    let first_visible_in = |start: u32, end_excl: u32| -> Option<u32> {
        if start >= end_excl {
            return None;
        }
        (start..end_excl).find(|&i| is_visible(i))
    };
    let scroll_showing_last = |last_vis: u32| -> i64 {
        let end_emu = offset_at(offsets, default, last_vis + 1);
        match viewport_emu {
            Some(vp) if vp > 0 => (end_emu - vp - line).max(0),
            _ => (offset_at(offsets, default, last_vis) - line).max(0),
        }
    };

    let target = kept.index.max(frozen).min(max_index);

    if kept.within_data {
        if data_count == 0 {
            return 0;
        }
        if target >= data_count {
            return last_visible_in(frozen, data_count).map_or(0, scroll_showing_last);
        }
        if is_visible(target) {
            let h = if (target as usize) < sizes.len() { sizes[target as usize] } else { default.max(1) };
            let off = kept.offset_emu.clamp(0, (h - 1).max(0));
            return (offset_at(offsets, default, target) + off - line).max(0);
        }
        // R3a: target is now hidden -> next visible data row/column below/right; if none, show the last visible one.
        if let Some(next_vis) = first_visible_in(target + 1, data_count) {
            return (offset_at(offsets, default, next_vis) - line).max(0);
        }
        return last_visible_in(frozen, target).map_or(0, scroll_showing_last);
    }

    // Scrolled into the blank grid beyond data (e.g. row 1,048,576 or margin below a small sheet): keep the index.
    if is_visible(target) {
        let h = if (target as usize) < sizes.len() { sizes[target as usize] } else { default.max(1) };
        let off = kept.offset_emu.clamp(0, (h - 1).max(0));
        return (offset_at(offsets, default, target) + off - line).max(0);
    }
    let mut next = target.saturating_add(1).min(max_index);
    while (next as usize) < sizes.len() && sizes[next as usize] <= 0 && next < max_index {
        next += 1;
    }
    (offset_at(offsets, default, next) - line).max(0)
}

fn restored_sheet_scroll(
    sheet: &Sheet,
    frame: (i64, i64),
    scale: f32,
    viewport_px: Option<Size<Pixels>>,
    kept: &SheetScroll,
) -> Point<Pixels> {
    if sheet.split.is_some() {
        return kept.raw_scroll;
    }
    let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
    let (default_col, default_row) = defaults(sheet);
    let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
    let (data_cols, data_rows) = data_extent(sheet);
    let scale_f64 = (scale as f64).max(1e-9);

    let (vp_x_emu, vp_y_emu) = match viewport_px {
        Some(ws) => {
            let (head_w, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
            let head_h = if sheet.headings { crate::shell::sheet_metrics::column_header_height(sheet) } else { 0.0 };
            let frozen_w = if frozen_cols > 0 { (frame.0 + offset_at(&xs, default_col, frozen_cols)) as f64 * scale_f64 } else { 0.0 };
            let frozen_h = if frozen_rows > 0 { (frame.1 + offset_at(&ys, default_row, frozen_rows)) as f64 * scale_f64 } else { 0.0 };
            let avail_w = (f32::from(ws.width) as f64 - (head_w + room_right) as f64 - frozen_w - SCROLLBAR_ROOM as f64).max(1.0);
            let avail_h = (f32::from(ws.height) as f64 - head_h as f64 - frozen_h - SCROLLBAR_ROOM as f64).max(1.0);
            (Some((avail_w / scale_f64).round() as i64), Some((avail_h / scale_f64).round() as i64))
        }
        None => (None, None),
    };

    let scroll_y_emu =
        restore_axis_scroll_emu(&ys, &sheet.rows, default_row, frame.1, frozen_rows, data_rows, vp_y_emu, MAX_SHEET_ROWS - 1, kept.row);
    let y = px(-((scroll_y_emu as f64 * scale_f64) as f32));
    let x = if sheet.right_to_left {
        kept.raw_scroll.x
    } else {
        let scroll_x_emu = restore_axis_scroll_emu(
            &xs,
            &sheet.columns,
            default_col,
            frame.0,
            frozen_cols,
            data_cols,
            vp_x_emu,
            MAX_SHEET_COLUMNS - 1,
            kept.column,
        );
        px(-((scroll_x_emu as f64 * scale_f64) as f32))
    };
    point(x, y)
}

fn clamp_cell(
    (col, row): (u32, u32),
    (within_cols, within_rows): (bool, bool),
    (data_cols, data_rows): (u32, u32),
    same_sheet: bool,
    grid_caps: Option<(u32, u32)>,
) -> (u32, u32) {
    let mut c = col.min(MAX_SHEET_COLUMNS - 1);
    let mut r = row.min(MAX_SHEET_ROWS - 1);
    if same_sheet {
        if within_cols && data_cols > 0 {
            c = c.min(data_cols - 1);
        }
        if within_rows && data_rows > 0 {
            r = r.min(data_rows - 1);
        }
    }
    if let Some((cap_c, cap_r)) = grid_caps {
        c = c.min(cap_c.saturating_sub(1));
        r = r.min(cap_r.saturating_sub(1));
    }
    (c, r)
}

#[ibis_office_macros::editor_ext(ViewState)]
impl BaseEditor {
    /// The shown sheet, every sheet's cursor, and every visited sheet's scroll by visible row/column.
    pub(crate) fn keep_sheet_view(&self) -> KeptView {
        let presentation = self.presentation();
        let sheet_index = presentation.slide_index(self.current_slide).unwrap_or(0);
        let sheet_count = presentation.slides.len();
        let state = self.sheet_state();
        let cursors = presentation
            .slides
            .iter()
            .filter_map(|slide| {
                let state = state?;
                let cell = state.cells.get(&slide.id).copied()?;
                let end = state.cell_ends.get(&slide.id).copied();
                let (data_cols, data_rows) = crate::shell::editor::sheet_of(slide).map_or((0, 0), |(_, s)| data_extent(s));
                Some(SheetCursor {
                    name: slide.name.clone(),
                    cell,
                    end,
                    cell_within_data: (cell.0 < data_cols, cell.1 < data_rows),
                    end_within_data: end.map(|e| (e.0 < data_cols, e.1 < data_rows)),
                })
            })
            .collect();
        let scrolls = presentation
            .slides
            .iter()
            .filter_map(|slide| {
                let (shape, sheet) = crate::shell::editor::sheet_of(slide)?;
                if *sheet.unread {
                    return None;
                }
                let (offset, zoom) = if slide.id == self.current_slide {
                    (self.workspace_scroll.offset(), self.zoom.unwrap_or_else(|| crate::sheet_zoom(sheet)))
                } else {
                    let offset = state?.sheet_scrolls.get(&slide.id).copied()?;
                    (offset, crate::sheet_zoom(sheet))
                };
                let scale = sheet_scale(self, zoom);
                Some(kept_scroll_for_sheet(sheet, (shape.frame.x, shape.frame.y), offset, scale, slide.name.clone()))
            })
            .collect();
        KeptView { sheet_name: self.slide().name.clone(), sheet_index, sheet_count, cursors, scrolls }
    }

    /// Put `view` back on the workbook that was read: sheets, cursors, zoom, and visible row/column scrolls.
    pub(crate) fn put_sheet_view_back(
        &mut self,
        view: &KeptView,
        zoom: Option<f32>,
        fallback_scroll: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let KeptView { sheet_name, sheet_index, sheet_count, cursors, scrolls } = view;
        let slides: Vec<(SlideId, Option<String>)> = self.presentation().slides.iter().map(|s| (s.id, s.name.clone())).collect();
        if slides.is_empty() {
            return;
        }
        let by_name = sheet_name.as_ref().and_then(|n| slides.iter().position(|(_, name)| name.as_ref() == Some(n)));
        let target = by_name.unwrap_or((*sheet_index).min(slides.len() - 1));
        let target_id = slides[target].0;
        let target_same_sheet = by_name.is_some() || (*sheet_count == 1 && slides.len() == 1);

        // Confirm rows (and read any staged sheets, #418) for every sheet whose view we restore BEFORE we write
        // back its scroll and selection, so `sheets_read` / `restore_views_of` cannot overwrite them later.
        let mut to_confirm: Vec<SlideId> = vec![target_id];
        for (id, name) in &slides {
            let matched = cursors.iter().any(|c| c.name.is_some() && c.name == *name)
                || scrolls.iter().any(|s| s.name.is_some() && s.name == *name);
            if matched && !to_confirm.contains(id) {
                to_confirm.push(*id);
            }
        }
        for id in &to_confirm {
            self.confirm_rows(Some(*id));
        }

        // Switch to the target sheet first (`page_changed` writes the previous slide's scroll and sets the
        // target's file zoom), then overwrite with our restored zoom, scrolls and cursors.
        self.select_slide(target_id, window, cx);
        self.zoom = zoom;

        // Drop any pending file `topLeftCell` scroll from `restore_sheet_views` so the next frame does not
        // clobber the restored position (K0234).
        if let Some(state) = self.sheet_state_mut() {
            state.pending_view_scroll = None;
            for id in &to_confirm {
                state.scroll_from_file.remove(id);
            }
        }

        // Restore cursors (clamped to sheet bounds / truncated data extent on the same sheet; hidden rows keep selection).
        let shown_cursor = cursors
            .iter()
            .find(|c| c.name.is_some() && c.name == *sheet_name)
            .or_else(|| cursors.iter().find(|c| c.name.is_none() && sheet_name.is_none()));
        for (id, name) in &slides {
            let Some(cursor) = cursors.iter().find(|c| c.name.is_some() && c.name == *name) else { continue };
            self.put_cursor(*id, cursor, true);
        }
        if by_name.is_none()
            && let Some(cursor) = shown_cursor
        {
            self.put_cursor(target_id, cursor, target_same_sheet);
        }

        // Restore other visited sheets' scrolls into `sheet_scrolls` (in each sheet's own zoom).
        let viewport = self.workspace_bounds.map(|b| b.size);
        let mut other_scrolls: Vec<(SlideId, Point<Pixels>)> = Vec::new();
        for (id, name) in &slides {
            if *id == target_id {
                continue;
            }
            let Some(kept) = scrolls.iter().find(|s| s.name.is_some() && s.name == *name) else { continue };
            let Some((shape, sheet)) = self.presentation().slide(*id).and_then(crate::shell::editor::sheet_of) else { continue };
            let scale = sheet_scale(self, crate::sheet_zoom(sheet));
            other_scrolls.push((*id, restored_sheet_scroll(sheet, (shape.frame.x, shape.frame.y), scale, viewport, kept)));
        }
        if let Some(state) = self.sheet_state_mut() {
            for (id, offset) in other_scrolls {
                state.sheet_scrolls.insert(id, offset);
            }
        }

        // Restore the shown sheet's scroll in the restored window zoom.
        let shown_scroll = scrolls
            .iter()
            .find(|s| s.name.is_some() && s.name == *sheet_name)
            .or_else(|| scrolls.iter().find(|s| s.name.is_none() && sheet_name.is_none()));
        let target_offset = match (shown_scroll, self.current_sheet()) {
            (Some(kept), Some((shape, sheet))) => {
                let scale = sheet_scale(self, self.zoom.unwrap_or_else(|| crate::sheet_zoom(sheet)));
                restored_sheet_scroll(sheet, (shape.frame.x, shape.frame.y), scale, viewport, kept)
            }
            _ => fallback_scroll,
        };
        if self.workspace_bounds.is_some() {
            self.workspace_scroll.set_offset(target_offset);
            self.clamp_workspace_scroll();
            let final_offset = self.workspace_scroll.offset();
            if self.current_sheet().is_some_and(|(_, s)| s.right_to_left)
                && let Some(state) = self.sheet_state_mut()
            {
                // Keep `start_right_to_left_sheet` from resetting the restored horizontal scroll on the next frame.
                state.sheet_scrolls.insert(target_id, final_offset);
            }
        } else if let Some(state) = self.sheet_state_mut() {
            state.pending_view_scroll = Some(target_offset);
            self.workspace_scroll.set_offset(target_offset);
        }
    }

    fn put_cursor(&mut self, slide: SlideId, cursor: &SheetCursor, same_sheet: bool) {
        let (data_cols, data_rows) = self
            .presentation()
            .slide(slide)
            .and_then(crate::shell::editor::sheet_of)
            .map_or((0, 0), |(_, s)| data_extent(s));
        let grid_caps = if crate::shell::settings_dialog::limited_grid() {
            self.presentation().slide(slide).and_then(crate::shell::editor::sheet_of).map(|(_, sheet)| {
                crate::limited_grid::size(self.presentation(), slide, sheet, crate::shell::settings_dialog::grid_default())
            })
        } else {
            None
        };
        let cell = clamp_cell(cursor.cell, cursor.cell_within_data, (data_cols, data_rows), same_sheet, grid_caps);
        let end = cursor
            .end
            .zip(cursor.end_within_data)
            .map(|(end, within)| clamp_cell(end, within, (data_cols, data_rows), same_sheet, grid_caps))
            .filter(|&end| end != cell);
        let Some(state) = self.sheet_state_mut() else { return };
        state.cells.insert(slide, cell);
        match end {
            Some(end) => state.cell_ends.insert(slide, end),
            None => state.cell_ends.remove(&slide),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{KeptAxisScroll, MAX_SHEET_ROWS, first_visible_axis, restore_axis_scroll_emu};

    const ROW_H: i64 = 20 * ibis_doc_model::EMU_PER_POINT; // 254_000 EMU (20 pt)
    const SCALE_100: f32 = 96.0 / ibis_doc_model::EMU_PER_INCH as f32;

    fn make_offsets(sizes: &[i64]) -> Vec<i64> {
        let mut out = Vec::with_capacity(sizes.len() + 1);
        let mut acc = 0i64;
        out.push(0);
        for &s in sizes {
            acc += s;
            out.push(acc);
        }
        out
    }

    #[test]
    fn empty_sheet_scrolls_to_zero() {
        let sizes: Vec<i64> = Vec::new();
        let offsets = make_offsets(&sizes);
        assert_eq!(first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, 0.0, SCALE_100, MAX_SHEET_ROWS - 1), (0, 0));
        let kept = KeptAxisScroll { index: 50, offset_emu: 1000, within_data: true };
        assert_eq!(restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 0, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept), 0);
    }

    #[test]
    fn all_hidden_filter_does_not_panic_and_restores_zero() {
        let sizes = vec![0i64; 300];
        let offsets = make_offsets(&sizes);
        let (idx, off) = first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, 0.0, SCALE_100, MAX_SHEET_ROWS - 1);
        assert_eq!((idx, off), (300, 0));
        let kept = KeptAxisScroll { index: 120, offset_emu: 50_000, within_data: true };
        assert_eq!(restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 300, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept), 0);
    }

    #[test]
    fn single_visible_row_in_filtered_sheet() {
        let mut sizes = vec![0i64; 300];
        sizes[150] = ROW_H;
        let offsets = make_offsets(&sizes);
        // At scroll 0, the first visible row is row 150.
        assert_eq!(first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, 0.0, SCALE_100, MAX_SHEET_ROWS - 1), (150, 0));
        // If previously at row 200 (now hidden, nothing visible below), clamp back to row 150 (scroll 0).
        let kept = KeptAxisScroll { index: 200, offset_emu: 0, within_data: true };
        assert_eq!(restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 300, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept), 0);
        // If previously at row 100 (now hidden), jump down to row 150 (still offset 0 since rows 0..150 are hidden).
        let kept = KeptAxisScroll { index: 100, offset_emu: 0, within_data: true };
        assert_eq!(restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 300, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept), 0);
    }

    #[test]
    fn skips_hidden_rows_and_round_trips_exact_row_and_offset() {
        // First 300 rows hidden, then every 3rd row visible up to 1000 rows.
        let mut sizes = vec![0i64; 1000];
        for r in (300..1000).step_by(3) {
            sizes[r] = ROW_H;
        }
        let offsets = make_offsets(&sizes);
        for zoom in [0.5f32, 1.0, 1.5] {
            let scale = zoom * SCALE_100;
            // Scroll to row 600 + half a row.
            let target_emu = offsets[600] + ROW_H / 2;
            let scroll_px = -((target_emu as f64 * scale as f64) as f32);
            let (idx, off) = first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, scroll_px, scale, MAX_SHEET_ROWS - 1);
            assert_eq!(idx, 600, "zoom={zoom}");
            assert!((off - ROW_H / 2).abs() <= (1.0 / scale as f64).ceil() as i64, "zoom={zoom}, off={off}");

            let kept = KeptAxisScroll { index: idx, offset_emu: off, within_data: true };
            let restored_emu = restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 1000, Some(ROW_H * 25), MAX_SHEET_ROWS - 1, kept);
            let restored_px = -((restored_emu as f64 * scale as f64) as f32);
            let (idx2, off2) = first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, restored_px, scale, MAX_SHEET_ROWS - 1);
            assert_eq!(idx2, 600, "zoom={zoom}");
            assert!((off2 - off).abs() <= (1.0 / scale as f64).ceil() as i64, "zoom={zoom}");
        }
    }

    #[test]
    fn hidden_target_moves_to_next_visible_below_and_truncated_clamps_to_last_visible() {
        let mut sizes = vec![0i64; 200];
        for r in (0..200).step_by(3) {
            sizes[r] = ROW_H; // 0, 3, 6, ..., 198 visible
        }
        let offsets = make_offsets(&sizes);
        // Row 91 is hidden -> next visible is 93 with offset 0.
        let kept = KeptAxisScroll { index: 91, offset_emu: 50_000, within_data: true };
        let emu = restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 200, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept);
        assert_eq!(emu, offsets[93]);

        // Truncated: kept row 500, data_count = 200 (last visible = 198, total visible = 67 rows, viewport = 20 rows).
        let kept = KeptAxisScroll { index: 500, offset_emu: 0, within_data: true };
        let emu = restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 200, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept);
        assert_eq!(emu, offsets[199] - ROW_H * 20);
        // Last visible row 198 is inside [emu, emu + viewport) and viewport is full of data rows.
        assert!(offsets[198] >= emu && offsets[199] <= emu + ROW_H * 20);
    }

    #[test]
    fn huge_row_near_excel_limit_at_150_percent_does_not_overflow() {
        let sizes = vec![ROW_H; 10];
        let offsets = make_offsets(&sizes);
        let scale = 1.5 * SCALE_100;
        let row = MAX_SHEET_ROWS - 5; // 1,048,571
        let kept = KeptAxisScroll { index: row, offset_emu: 0, within_data: false };
        let emu = restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 0, 10, Some(ROW_H * 20), MAX_SHEET_ROWS - 1, kept);
        assert_eq!(emu, row as i64 * ROW_H);
        let scroll_px = -((emu as f64 * scale as f64) as f32);
        let (idx, _) = first_visible_axis(&offsets, &sizes, ROW_H, 0, 0, scroll_px, scale, MAX_SHEET_ROWS - 1);
        // At ~41.9M px f32 has a 4 px ulp (< 1 row of 40 px), so the row index stays exact.
        assert_eq!(idx, row);
    }

    #[test]
    fn frozen_panes_keep_top_row_at_or_after_frozen_split() {
        let mut sizes = vec![0i64; 100];
        sizes[0] = ROW_H; // frozen header row
        for r in (10..100).step_by(2) {
            sizes[r] = ROW_H;
        }
        let offsets = make_offsets(&sizes);
        // At scroll 0 with 1 frozen row, first visible scrolling row is row 10.
        assert_eq!(first_visible_axis(&offsets, &sizes, ROW_H, 0, 1, 0.0, SCALE_100, MAX_SHEET_ROWS - 1), (10, 0));
        // Restoring row 20 produces scroll offset relative to frozen split (offsets[1]).
        let kept = KeptAxisScroll { index: 20, offset_emu: 0, within_data: true };
        let emu = restore_axis_scroll_emu(&offsets, &sizes, ROW_H, 0, 1, 100, Some(ROW_H * 10), MAX_SHEET_ROWS - 1, kept);
        assert_eq!(emu, offsets[20] - offsets[1]);
    }
}
