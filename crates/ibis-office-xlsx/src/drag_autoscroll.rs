// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Scrolling the sheet while a drag holds the pointer at or past the edge of the cells (GitHub issue #186), as Excel does:
//! selecting cells, selecting whole columns or rows along the headers, dragging the fill handle and moving a selection
//! by its border. The view scrolls on a timer for as long as the button is held there, even if the pointer does not move,
//! and the farther past the edge the pointer is the more cells it passes at each beat. Where the pointer is inside the
//! cells on an axis, that axis is not scrolled.

use std::time::Duration;

use gpui_kit::*;
use ibis_doc_model::{CellRange, sheet_command::Axis};

use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// The time between two beats of the scrolling.
const BEAT: Duration = Duration::from_millis(50);
/// How far past the edge (in pixels) the pointer goes for each further cell per beat.
const PIXELS_PER_STEP: f32 = 24.0;
/// The most cells a beat passes.
const MAX_STEP: i32 = 40;

/// What a drag has done along the columns and the rows, against frozen panes (#441).
#[derive(Clone, Copy, Default)]
pub(crate) struct DragLines {
    /// It went past the far edge and scrolled on: it scrolls back over the frozen lines, and its pointer going over the lines that scroll does not
    /// bring them back to their beginning.
    pub(crate) scrolled_on: (bool, bool),
    /// Its pointer has been over the frozen lines: coming from them onto the lines that scroll brings those back to their beginning (a drag that
    /// starts over the lines that scroll, as a knob's, keeps the view).
    pub(crate) over_frozen: (bool, bool),
}

/// The pointer held past the edge of the cells during a drag.
pub(crate) struct DragScroll {
    /// Where the pointer was last (window pixels).
    pub(crate) pointer: Point<Pixels>,
    /// Option was held (a move copies).
    pub(crate) alt: bool,
    /// The timer; dropping it stops the scrolling.
    pub(crate) _task: Task<()>,
}

/// How many cells a beat passes for a pointer `past` pixels beyond the edge (`past` is 0 on the edge): 1 on the edge,
/// one more for each `PIXELS_PER_STEP`. Negative `past` (inside the cells) is no step.
pub(crate) fn step_for(past: f32) -> i32 {
    if past < 0.0 { 0 } else { (1 + (past / PIXELS_PER_STEP) as i32).min(MAX_STEP) }
}

/// The scrolling of one axis: -/+ steps for a pointer at `at` between the cells' `low` and `high` edges.
/// `low_scrolls` is false when the cells before `low` are frozen (they do not scroll).
fn axis_step(at: f32, low: f32, high: f32, low_scrolls: bool) -> i32 {
    if at >= high {
        step_for(at - high)
    } else if low_scrolls && at <= low {
        -step_for(low - at)
    } else {
        0
    }
}

#[ibis_office_macros::editor_ext(DragAutoscroll)]
impl BaseEditor {
    /// The part of the window the cells are shown in (left, top, right, bottom), past the headers, and the left and top
    /// edges' ends of the frozen panes; `None` away from a sheet in the normal view.
    pub(crate) fn drag_viewport(&self) -> Option<(f32, f32, f32, f32)> {
        if self.page_layout_shown() {
            return None;
        }
        let ws = self.workspace_bounds?;
        let (_, sheet) = self.current_sheet()?;
        let content = self.workspace_content()?;
        let (split_x, split_y) = self.frozen_split(content).unwrap_or((None, None));
        let (head_w, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
        let head_h = if sheet.headings { crate::shell::sheet_metrics::column_header_height(sheet) } else { 0.0 };
        // (The frozen columns are at the right of a sheet that runs right to left: the cells scroll left of where they begin.)
        let (left, right) = if sheet.right_to_left {
            (f32::from(ws.origin.x) + head_w, f32::from(ws.origin.x) + split_x.unwrap_or(f32::from(ws.size.width) - room_right - super::sheet_ui::SCROLLBAR_ROOM))
        } else {
            (f32::from(ws.origin.x) + split_x.unwrap_or(head_w), f32::from(ws.origin.x + ws.size.width) - room_right - super::sheet_ui::SCROLLBAR_ROOM)
        };
        Some((
            left,
            f32::from(ws.origin.y) + split_y.unwrap_or(head_h),
            right,
            f32::from(ws.origin.y + ws.size.height) - super::sheet_ui::SCROLLBAR_ROOM,
        ))
    }

    /// The frozen columns and rows (counts) of the current sheet; (0, 0) without frozen panes.
    fn frozen_lines(&self) -> (u32, u32) {
        self.current_sheet().and_then(|(_, s)| s.frozen).unwrap_or((0, 0))
    }

    /// Whether the cells before the frozen panes scroll back, on each axis, for the drag going on (#441, Excel 16.0.20625): always for a drag
    /// that began among the cells that scroll; for one that began in the frozen part, once it has scrolled on past the far edge
    /// (`DragLines::scrolled_on`), until the lines that scroll are back at their beginning: from there on the drag is over the frozen cells and takes
    /// the one under its pointer. A drag that stays in the frozen part never scrolls.
    fn drag_low_scrolls(&self) -> (bool, bool) {
        let frozen = self.frozen_lines();
        let frozen = if frozen == (0, 0) { self.split_panes().map(|p| p.at).unwrap_or((0, 0)) } else { frozen };
        let (column, row) = self.current_cell().unwrap_or((0, 0));
        let on = self.sheet_state().map_or((false, false), |s| s.drag_lines.scrolled_on);
        let gone = self.scrolled_from_the_beginning();
        (column >= frozen.0 || (on.0 && gone.0), row >= frozen.1 || (on.1 && gone.1))
    }

    /// Whether the columns and the rows that scroll are away from their beginning (more than a rounding of the offset). A right to left sheet begins
    /// with its page's right end at the window's, where its frozen columns stay, and goes on with the page moving right.
    fn scrolled_from_the_beginning(&self) -> (bool, bool) {
        let offset = self.workspace_scroll.offset();
        let rtl = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        let columns = match self.workspace_content() {
            Some(content) if rtl => f32::from(offset.x - self.frozen_columns_left(content) - self.pane_shift().x),
            _ => -f32::from(offset.x),
        };
        (columns > 0.5, -f32::from(offset.y) > 0.5)
    }

    /// Whether `pointer` is over the frozen columns and over the frozen rows: inside the window, before the lines that scroll.
    fn over_frozen_lines(&self, pointer: Point<Pixels>) -> (bool, bool) {
        let (Some((left, top, _, _)), Some(w)) = (self.drag_viewport(), self.workspace_bounds) else { return (false, false) };
        let (x, y) = (f32::from(pointer.x), f32::from(pointer.y));
        let inside = |v: f32, lo: Pixels, size: Pixels| v >= f32::from(lo) && v <= f32::from(lo + size);
        (x < left && inside(x, w.origin.x, w.size.width), y < top && inside(y, w.origin.y, w.size.height))
    }

    /// A drag of cells or lines begins at `pointer` (pressed): what it has done starts afresh, and a press over the frozen lines counts as having
    /// been over them (#441).
    pub(crate) fn drag_pressed_at(&mut self, pointer: Point<Pixels>) {
        let over = self.over_frozen_lines(pointer);
        if let Some(state) = self.sheet_state_mut() {
            state.drag_lines = DragLines { over_frozen: over, ..Default::default() };
        }
    }

    /// A drag that began in the frozen rows (columns) of a scrolled sheet and has not scrolled on itself: when its pointer comes from them over
    /// the rows (columns) that scroll, they go back to their beginning at once, and the drag then takes the cell under the pointer (#441, Excel
    /// 16.0.20625: three rows frozen, row 100 at the top, pressed in C2 and brought down to the eighth row of the window: row 4 at the top and
    /// C2:C8 selected). Along the other axis nothing moves.
    fn drag_back_to_the_beginning(&mut self, pointer: Point<Pixels>) {
        let frozen = self.frozen_lines();
        if frozen == (0, 0) || self.page_layout_shown() {
            return;
        }
        let Some((left, top, right, bottom)) = self.drag_viewport() else { return };
        let Some((column, row)) = self.current_cell() else { return };
        let header = self.sheet_state().and_then(|s| s.header_select);
        let gone = self.scrolled_from_the_beginning();
        let (x, y) = (f32::from(pointer.x), f32::from(pointer.y));
        let over = self.over_frozen_lines(pointer);
        let Some(lines) = self.sheet_state_mut().map(|s| {
            s.drag_lines.over_frozen.0 |= over.0;
            s.drag_lines.over_frozen.1 |= over.1;
            s.drag_lines
        }) else {
            return;
        };
        let (on, came) = (lines.scrolled_on, lines.over_frozen);
        let columns = header != Some(Axis::Rows) && frozen.0 > 0 && column < frozen.0 && came.0 && !on.0 && gone.0 && x > left && x < right;
        let rows = header != Some(Axis::Columns) && frozen.1 > 0 && row < frozen.1 && came.1 && !on.1 && gone.1 && y > top && y < bottom;
        if columns || rows {
            let range = CellRange { first_column: frozen.0, last_column: frozen.0, first_row: frozen.1, last_row: frozen.1 };
            self.scroll_given_range_into_view_axes(range, false, columns, rows);
        }
    }

    /// The cells to pass at each beat on each axis (columns, rows; negative: left, up) for the pointer at `pointer`.
    pub(crate) fn drag_scroll_steps(&self, pointer: Point<Pixels>) -> (i32, i32) {
        let Some((left, top, right, bottom)) = self.drag_viewport() else { return (0, 0) };
        let (low_x, low_y) = self.drag_low_scrolls();
        // A right to left sheet's later columns are at the left: past the left edge goes on, past the right one goes back (the x taken negated).
        let rtl = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        (
            if rtl { axis_step(-f32::from(pointer.x), -right, -left, low_x) } else { axis_step(f32::from(pointer.x), left, right, low_x) },
            axis_step(f32::from(pointer.y), top, bottom, low_y),
        )
    }

    /// The pointer clamped inside the cells (a pixel in from each edge): the drag selects the cell at the edge while the
    /// scrolling goes on.
    pub(crate) fn drag_clamped(&self, pointer: Point<Pixels>) -> Point<Pixels> {
        let Some((left, top, right, bottom)) = self.drag_viewport() else { return pointer };
        let (low_x, low_y) = self.drag_low_scrolls();
        let rtl = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        let x = f32::from(pointer.x);
        // The side the cells before a frozen part are on (the left, the right in a right to left sheet) is clamped only when they scroll.
        let x = if rtl { (if low_x { x.min(right - 1.0) } else { x }).max(left + 1.0) } else { (if low_x { x.max(left + 1.0) } else { x }).min(right - 1.0) };
        let y = f32::from(pointer.y).min(bottom - 1.0);
        point(px(x), px(if low_y { y.max(top + 1.0) } else { y }))
    }

    fn drag_unit_px(&self) -> (f32, f32) {
        let scale = self.workspace_content().map_or(1.0, |c| c.scale);
        self.current_sheet().map_or((64.0, 20.0), |(_, s)| (s.default_column as f32 * scale, s.default_row as f32 * scale))
    }

    /// Which drag, if any, the scrolling serves: cells (or the fill handle) being selected, a selection being moved,
    /// or columns or rows being selected along a header.
    fn drag_active(&self) -> bool {
        self.sheet_state().is_some_and(|s| s.cell_drag || s.cell_move.is_some() || s.header_select.is_some()) || self.shape_drag_active()
    }

    /// A shape, chart or picture being carried or resized (the press began on it: `shape_edit` holds nothing for the sheet's).
    pub(crate) fn shape_drag_active(&self) -> bool {
        matches!(&self.drag, Some(crate::shell::editor::Drag::Shape(d)) if d.moved())
    }

    /// The pointer moved outside the window during a drag (the button is held, so the window keeps getting the moves, but
    /// no element is under the pointer and the window's own move listener does not run): the drag takes the move as one
    /// inside the window, so the view goes on scrolling past any edge, right and left as well as below and above.
    pub(crate) fn drag_moved_outside_window(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if event.pressed_button != Some(MouseButton::Left) || !self.drag_active() {
            return false;
        }
        let (size, at) = (window.viewport_size(), event.position);
        if at.x >= px(0.) && at.y >= px(0.) && at.x < size.width && at.y < size.height {
            return false;
        }
        self.xlsx_pointer_move(event, window, cx)
    }

    /// The pointer moved during a drag: where it is past the edge of the cells, the scrolling is started (or kept, with the
    /// new place) and the drag goes only as far as the edge; returns that. In the cells it stops the scrolling.
    pub(crate) fn drag_pointer_moved(&mut self, pointer: Point<Pixels>, alt: bool, cx: &mut Context<Self>) -> bool {
        // (Selecting cells or lines; moving a selection and the fill handle were not measured.)
        if self.sheet_state().is_some_and(|s| s.cell_drag || s.header_select.is_some()) {
            self.drag_back_to_the_beginning(pointer);
        }
        let steps = self.drag_scroll_steps(pointer);
        let header_axis = self.sheet_state().and_then(|s| s.header_select);
        let steps = match header_axis {
            Some(Axis::Columns) => (steps.0, 0),
            Some(Axis::Rows) => (0, steps.1),
            None => steps,
        };
        if steps == (0, 0) || !self.drag_active() {
            if let Some(state) = self.sheet_state_mut() {
                state.drag_scroll = None;
            }
            return false;
        }
        let keep = self.sheet_state_mut().and_then(|s| s.drag_scroll.as_mut()).map(|d| {
            d.pointer = pointer;
            d.alt = alt;
        });
        if keep.is_none() {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(BEAT).await;
                    let more = this.update(cx, |this, cx| this.drag_autoscroll_beat(cx)).unwrap_or(false);
                    if !more {
                        break;
                    }
                }
            });
            if let Some(state) = self.sheet_state_mut() {
                state.drag_scroll = Some(DragScroll { pointer, alt, _task: task });
            }
        }
        true
    }

    /// One beat: scroll and carry the drag to the cells that come into view. Returns false when the scrolling is over: the button came up, or the lines
    /// that scroll are back at their beginning with the pointer over the frozen ones (the drag then goes to what is under the pointer).
    pub(crate) fn drag_autoscroll_beat(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((pointer, alt)) = self.sheet_state().and_then(|s| s.drag_scroll.as_ref()).map(|d| (d.pointer, d.alt)) else { return false };
        if !self.drag_active() {
            if let Some(state) = self.sheet_state_mut() {
                state.drag_scroll = None;
            }
            return false;
        }
        let (dx, dy) = self.drag_scroll_steps(pointer);
        // Past the far edge: the drag has scrolled on (it scrolls back over the frozen lines from now on).
        if let Some(state) = self.sheet_state_mut() {
            state.drag_lines.scrolled_on.0 |= dx > 0;
            state.drag_lines.scrolled_on.1 |= dy > 0;
        }
        let header = self.sheet_state().and_then(|s| s.header_select);
        let over = match header {
            Some(Axis::Columns) => dx == 0,
            Some(Axis::Rows) => dy == 0,
            None => (dx, dy) == (0, 0),
        };
        if let Some(axis) = header {
            if over {
                self.select_lines_to(axis, pointer, cx);
            } else {
                self.header_autoscroll(axis, if axis == Axis::Columns { dx } else { dy }, cx);
            }
        } else if self.shape_drag_active() {
            // A shape held past the edge: the sheet scrolls under the pointer, and the shape (which the drag measures from the place pressed,
            // moved with the content: `ShapeDrag::following`) stays under it.
            let (unit_w, unit_h) = self.drag_unit_px();
            let offset = self.workspace_scroll.offset();
            self.workspace_scroll.set_offset(point(offset.x - px(dx as f32 * unit_w), offset.y - px(dy as f32 * unit_h)));
            self.clamp_workspace_scroll();
        } else {
            let clamped = self.drag_clamped(pointer);
            if self.sheet_state().is_some_and(|s| s.cell_move.is_some() || s.fill_source.is_some()) {
                // A selection being moved, or the fill handle: the target is found from the pointer, put past the edge by the step.
                let (unit_w, unit_h) = self.drag_unit_px();
                let beyond = point(clamped.x + px(dx as f32 * unit_w), clamped.y + px(dy as f32 * unit_h));
                if self.sheet_state().is_some_and(|s| s.cell_move.is_some()) {
                    self.update_cell_move(beyond, alt, cx);
                    if let Some(target) = self.sheet_state().and_then(|s| s.cell_move.map(|m| m.target)) {
                        self.scroll_given_range_into_view(target, false);
                    }
                } else {
                    self.extend_cells_to(beyond);
                    self.scroll_selection_end_into_view();
                }
            } else {
                // Cells being selected: the cell at the edge (or under the pointer on an axis it is inside), and the far end
                // of the selection `step` cells on past it where the pointer is past the edge.
                self.extend_cells_to(clamped);
                self.step_selection_end(dx, dy);
                self.scroll_selection_end_into_view();
                self.drag_reached_the_frozen_lines(dx, dy);
            }
        }
        if over && let Some(state) = self.sheet_state_mut() {
            state.drag_scroll = None;
        }
        cx.notify();
        !over
    }

    /// Going back (`dx`, `dy` negative), the selection's far end came into the frozen lines: those are always in view, so the lines that scroll go
    /// back to their beginning (#441: else the first of them stays hidden, as row 4 did with row 5 at the top).
    fn drag_reached_the_frozen_lines(&mut self, dx: i32, dy: i32) {
        let frozen = self.frozen_lines();
        let slide = self.current_slide;
        let Some(end) = self.sheet_state().and_then(|s| s.cell_ends.get(&slide).copied()).or_else(|| self.current_cell()) else { return };
        let (columns, rows) = (dx < 0 && end.0 < frozen.0, dy < 0 && end.1 < frozen.1);
        if columns || rows {
            let range = CellRange { first_column: frozen.0, last_column: frozen.0, first_row: frozen.1, last_row: frozen.1 };
            self.scroll_given_range_into_view_axes(range, false, columns, rows);
        }
    }

    /// The selection's far corner goes `dx` columns and `dy` rows on (a drag of cells held past the edge).
    fn step_selection_end(&mut self, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) || self.sheet_state().is_some_and(|s| s.deselect_drag.is_some()) {
            return;
        }
        let Some((anchor, slide)) = self.current_cell().map(|c| (c, self.current_slide)) else { return };
        let end = self.sheet_state().and_then(|s| s.cell_ends.get(&slide).copied()).unwrap_or(anchor);
        if self.current_sheet().is_none() {
            return;
        }
        // To Excel's last column and row, not only the cells the sheet holds (the view grows its grid as the drag goes on).
        let (columns, rows) = (super::sheet_ui::MAX_SHEET_COLUMNS as i64, super::sheet_ui::MAX_SHEET_ROWS as i64);
        let to = ((end.0 as i64 + dx as i64).clamp(0, columns - 1) as u32, (end.1 as i64 + dy as i64).clamp(0, rows - 1) as u32);
        let was_kept = self.selected_ranges().len() > 1;
        if to == anchor {
            self.wb_mut().cell_ends.remove(&slide);
        } else {
            self.wb_mut().cell_ends.insert(slide, to);
        }
        self.extra_ranges_follow(was_kept);
    }

    /// A beat of a drag along the headers of `axis`: the selection's far line goes `step` on.
    fn header_autoscroll(&mut self, axis: Axis, step: i32, cx: &mut Context<Self>) {
        if step == 0 {
            return;
        }
        let Some((column, row)) = self.current_cell() else { return };
        let (anchor, limit) = match axis {
            Axis::Columns => (column, super::sheet_ui::MAX_SHEET_COLUMNS),
            Axis::Rows => (row, super::sheet_ui::MAX_SHEET_ROWS),
        };
        // From the line at the edge the pointer is past (the last one shown, or the first of those that scroll), `step` lines on.
        let geometry = self.sheet_state().map(|s| s.header_geometry.borrow().clone()).unwrap_or_default();
        let Some((left, top, right, bottom)) = self.drag_viewport() else { return };
        let (spans, low, high) = match axis {
            Axis::Columns => (&geometry.columns, left, right),
            Axis::Rows => (&geometry.rows, top, bottom),
        };
        // A right to left sheet's columns come the other way: the last one shown is the one at the left edge.
        let turned = axis == Axis::Columns && geometry.flipped;
        // Only the lines that scroll: the last frozen one can end a fraction past the edge (#441: going back up, it was taken for the first that scrolls).
        let frozen = self.current_sheet().and_then(|(_, s)| s.frozen).map_or(0, |(c, r)| if axis == Axis::Columns { c } else { r });
        let mut spans = spans.iter().filter(|s| s.0 >= frozen);
        let edge = match (step > 0, turned) {
            (true, false) => spans.rev().find(|s| s.1 < high),
            (false, false) => spans.find(|s| s.2 > low),
            (true, true) => spans.rev().find(|s| s.2 > low),
            (false, true) => spans.find(|s| s.1 < high),
        };
        let Some(&(base, _, _)) = edge else { return };
        let to = (base as i64 + step as i64).clamp(0, limit.saturating_sub(1) as i64) as u32;
        let was_kept = self.selected_ranges().len() > 1;
        self.select_lines(axis, anchor, to, cx);
        self.extra_ranges_follow(was_kept);
        // The line comes into view; the other axis stays locked where it is (K0266). A frozen line is always in view: back over the frozen
        // lines the first that scrolls comes into view, so the view is at its beginning (#441).
        let shown = to.max(frozen);
        let (range, scroll_x, scroll_y) = match axis {
            Axis::Columns => (CellRange { first_column: shown, last_column: shown, first_row: 0, last_row: 0 }, true, false),
            Axis::Rows => (CellRange { first_row: shown, last_row: shown, first_column: 0, last_column: 0 }, false, true),
        };
        self.scroll_given_range_into_view_axes(range, false, scroll_x, scroll_y);
    }
}
