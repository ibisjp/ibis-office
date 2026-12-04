// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T50-T65 (tasks/doc/test-design/K0129-rtl-drawing.md): a sheet that runs right to left, on the screen. The pointer goes in a window's x, so what is checked is where a
//! click lands on the screen, not a function of the columns.

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
use ibis_doc_model::{Command, ShapeKind, SheetCommand};

fn right_to_left_sheet() -> Scenario {
    let mut s = super::new_sheet();
    let sheet = s.with(|e, _| e.slide().id);
    s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet, on: true })], cx));
    s.update(|e, _, _| e.start_right_to_left_sheet());
    s
}

fn center(s: &mut Scenario, column: u32, row: u32) -> (f32, f32) {
    let p = s.with(move |e, _| e.cell_center(column, row)).expect("the cell on screen");
    (f32::from(p.x), f32::from(p.y))
}

fn down(position: gpui_kit::Point<gpui_kit::Pixels>) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() })
}
fn hold(position: gpui_kit::Point<gpui_kit::Pixels>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), ..Default::default() })
}
fn up(position: gpui_kit::Point<gpui_kit::Pixels>) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() })
}
fn at(s: &mut Scenario, event: impl FnOnce(gpui_kit::Point<gpui_kit::Pixels>) -> PlatformInput, (x, y): (f32, f32)) {
    s.dispatch(vec![event(point(px(x), px(y)))]);
}

/// The shape drawn over C3:F8 with the pointer (from C3, at the right, to F8, at the left).
fn draw_a_shape(s: &mut Scenario) -> ibis_doc_model::ShapeId {
    s.menu("shape.rect");
    let (from, to) = (center(s, 2, 2), center(s, 5, 7));
    assert!(from.0 > to.0, "C is at the right of F: {from:?} {to:?}");
    at(s, down, from);
    at(s, hold, to);
    at(s, up, to);
    s.with(|e, _| e.slide().shapes.iter().rev().find(|sh| matches!(sh.kind, ShapeKind::Auto(_))).map(|sh| sh.id)).expect("the shape")
}

/// Where a frame is on the screen (left, right), from the layout the pointer is turned by.
fn shown(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> (f32, f32) {
    s.with(move |e, _| {
        let frame = e.display_frame(e.slide().shape(id).unwrap());
        let layout = e.slide_layout().unwrap();
        (f32::from(layout.origin.x) + frame.x as f32 * layout.scale, f32::from(layout.origin.x) + frame.right() as f32 * layout.scale)
    })
}

/// T50, T54: column A is at the right, B left of it; a click on a cell selects that cell.
pub(crate) fn a_click_lands_on_the_cell_shown_there() {
    let mut s = right_to_left_sheet();
    let (a, b, c) = (center(&mut s, 0, 3), center(&mut s, 1, 3), center(&mut s, 2, 3));
    assert!(a.0 > b.0 && b.0 > c.0, "A is at the right of B, B of C: {a:?} {b:?} {c:?}");
    for (column, p) in [(0u32, a), (1, b), (2, c)] {
        s.click(p);
        assert_eq!(s.with(|e, _| e.current_cell()), Some((column, 3)), "the click at {p:?}");
    }
}

/// T51: the row numbers are right of the cells, the column letters run from the right.
pub(crate) fn the_row_headers_are_at_the_right() {
    let mut s = right_to_left_sheet();
    let a = center(&mut s, 0, 3);
    let (numbers, columns, rows) = s.with(|e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        (g.row_numbers, g.columns.clone(), g.rows.clone())
    });
    assert!(numbers.0 > a.0 && numbers.1 > numbers.0, "the row numbers {numbers:?} are right of A at {a:?}");
    let first = columns.iter().find(|c| c.0 == 0).expect("A's header");
    let second = columns.iter().find(|c| c.0 == 1).expect("B's header");
    assert!(first.1 > second.1 && first.2 <= numbers.0 + 1.0, "A's header {first:?} is at the right of B's {second:?} and left of the row numbers");
    // A press on a row number selects that row.
    let row = rows.iter().find(|r| r.0 == 3).copied().expect("row 4's header");
    s.click(((numbers.0 + numbers.1) / 2.0, (row.1 + row.2) / 2.0));
    assert_eq!(s.with(|e, _| e.selected_lines(ibis_doc_model::sheet_command::Axis::Rows)), Some((3, 3)));
}

/// T54: the line a column is sized by is its left edge; dragging it left widens the column.
pub(crate) fn a_columns_width_is_dragged_by_its_left_edge() {
    let mut s = right_to_left_sheet();
    let before = s.size_pt("A");
    let (left, y) = s.with(|e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        let a = g.columns.iter().find(|c| c.0 == 0).copied().expect("A's header");
        (a.1, g.origin.1 + 10.0)
    });
    at(&mut s, down, (left, y));
    at(&mut s, hold, (left - 40.0, y));
    at(&mut s, up, (left - 40.0, y));
    let after = s.size_pt("A");
    assert!(after > before + 20.0, "A was {before} pt and is {after} pt after the drag to the left");
}

/// T57: the left arrow goes to the column with the larger number.
pub(crate) fn the_arrow_keys_follow_the_screen() {
    let mut s = right_to_left_sheet();
    let p = center(&mut s, 1, 3);
    s.click(p);
    s.key("left");
    assert_eq!(s.with(|e, _| e.current_cell()), Some((2, 3)));
    s.key("right");
    s.key("right");
    assert_eq!(s.with(|e, _| e.current_cell()), Some((0, 3)));
}

/// T59: a shape drawn from C3 to F8 is where it was dragged (the page's own x, from C to F), is shown there, is found by a click where it is shown and goes the way the pointer goes.
pub(crate) fn a_shape_is_shown_and_dragged_where_the_pointer_is() {
    let mut s = right_to_left_sheet();
    let shape = draw_a_shape(&mut s);
    let frame = s.with(move |e, _| e.slide().shape(shape).unwrap().frame);
    let (c3, f8) = s.with(|e, _| {
        let sheet = e.current_sheet().unwrap().1;
        (sheet.cell_bounds_emu(2, 2), sheet.cell_bounds_emu(5, 7))
    });
    assert!(frame.x >= c3.x && frame.x < c3.right() && frame.right() > f8.x && frame.right() <= f8.right(), "the frame {frame:?} is from C to F in the page's own x (A, B, C... increasing): {c3:?} {f8:?}");
    let (from, to) = (center(&mut s, 2, 2), center(&mut s, 5, 7));
    let (left, right) = shown(&mut s, shape);
    assert!(left <= to.0 + 1.0 && right >= from.0 - 1.0, "it is shown from {left} to {right}, dragged from {} to {}", from.0, to.0);
    // A click inside it selects it.
    let middle = ((left + right) / 2.0, (from.1 + to.1) / 2.0);
    s.click((500.0, 600.0));
    s.click(middle);
    assert_eq!(s.with(|e, _| e.selected_ids()), vec![shape]);
    // Dragged 60 px to the left it is shown 60 px further left, and its own x grew.
    s.click((500.0, 600.0));
    assert!(s.with(|e, _| e.selected_ids().is_empty()), "nothing is selected before the drag");
    s.drag(middle, (middle.0 - 60.0, middle.1));
    let moved = s.with(move |e, _| e.slide().shape(shape).unwrap().frame);
    assert!(moved.x > frame.x, "dragged to the left (towards the larger columns), in the page's own x it is at a larger x: {frame:?} {moved:?}");
    let (left_after, _) = shown(&mut s, shape);
    assert!((left - left_after - 60.0).abs() < 2.0, "it is shown {} px further left", left - left_after);
}

/// T59: the handle at the shown left of a shape is the one that moves its shown left edge.
pub(crate) fn a_resize_handle_moves_the_edge_it_is_on() {
    let mut s = right_to_left_sheet();
    let shape = draw_a_shape(&mut s);
    s.update(move |e, _, _| e.set_selection(vec![shape]));
    let (left, right) = shown(&mut s, shape);
    let y = s.with(move |e, _| {
        let frame = e.display_frame(e.slide().shape(shape).unwrap());
        let layout = e.slide_layout().unwrap();
        f32::from(layout.origin.y) + (frame.y + frame.height / 2) as f32 * layout.scale
    });
    at(&mut s, down, (left, y));
    at(&mut s, hold, (left - 50.0, y));
    at(&mut s, up, (left - 50.0, y));
    let (left_after, right_after) = shown(&mut s, shape);
    assert!((left - left_after - 50.0).abs() < 2.0 && (right - right_after).abs() < 1.0, "the left edge went 50 px left, the right one stayed: {left}..{right} -> {left_after}..{right_after}");
}

/// The control of the one above: a left to right sheet's shape goes with the pointer the other way (it is dragged 60 px to the right).
pub(crate) fn control_a_shape_of_a_left_to_right_sheet_is_dragged_with_the_pointer() {
    let mut s = super::new_sheet();
    s.menu("shape.rect");
    let (from, to) = (center(&mut s, 2, 2), center(&mut s, 5, 7));
    at(&mut s, down, from);
    at(&mut s, hold, to);
    at(&mut s, up, to);
    let shape = s.with(|e, _| e.slide().shapes.iter().rev().find(|sh| matches!(sh.kind, ShapeKind::Auto(_))).map(|sh| sh.id)).expect("the shape");
    let (left, right) = shown(&mut s, shape);
    let middle = ((left + right) / 2.0, (from.1 + to.1) / 2.0);
    s.click(middle);
    assert_eq!(s.with(|e, _| e.selected_ids()), vec![shape]);
    let before = s.with(move |e, _| e.slide().shape(shape).unwrap().frame);
    s.click((500.0, 600.0));
    s.drag(middle, (middle.0 + 60.0, middle.1));
    let after = s.with(move |e, _| e.slide().shape(shape).unwrap().frame);
    assert!(after.x > before.x, "dragged to the right it is further right: {before:?} {after:?}");
}

/// T56: the drag along the cells goes on to the columns at the left (later ones) when the pointer is past the left edge, and back when it is past the right one; a left to right sheet is the other way.
pub(crate) fn a_drag_past_the_left_edge_goes_on_to_later_columns() {
    let steps = |s: &mut Scenario, x_of: fn((f32, f32, f32, f32)) -> f32| {
        let view = s.with(|e, _| e.drag_viewport()).expect("the cells' part of the window");
        let at = point(px(x_of(view)), px(view.1 + 40.0));
        s.with(move |e, _| e.drag_scroll_steps(at)).0
    };
    {
        let mut rtl = right_to_left_sheet();
        assert!(steps(&mut rtl, |v| v.0 - 30.0) > 0, "past the left edge of a right to left sheet goes to later columns");
        assert!(steps(&mut rtl, |v| v.2 + 30.0) < 0, "past the right edge goes back");
    }
    let mut ltr = super::new_sheet();
    assert!(steps(&mut ltr, |v| v.2 + 30.0) > 0, "past the right edge of a left to right sheet goes to later columns");
}

/// T56: a column scrolled into view is shown, whichever end the sheet was scrolled to.
pub(crate) fn a_column_is_scrolled_into_view_in_a_right_to_left_sheet() {
    let mut s = right_to_left_sheet();
    s.update(|e, _, _| {
        let y = e.workspace_scroll.offset().y;
        e.workspace_scroll.set_offset(point(px(0.0), y));
        e.scroll_columns_horizontally_into_view(0, 0);
    });
    let (a, ws) = (center(&mut s, 0, 3), s.with(|e, _| e.workspace_bounds).expect("the workspace"));
    assert!(a.0 > f32::from(ws.origin.x) && a.0 < f32::from(ws.origin.x + ws.size.width), "A at {a:?} is in the window {ws:?}");
}

/// T63: turning it on is one step of Undo and Redo, and the sheet is shown the way it is set after each.
pub(crate) fn the_direction_belongs_to_the_sheet_and_is_one_step_of_undo() {
    let mut s = super::new_sheet();
    let a1 = |s: &mut Scenario| center(s, 0, 3).0;
    let ltr_a = a1(&mut s);
    let sheet = s.with(|e, _| e.slide().id);
    s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet, on: true })], cx));
    s.update(|e, _, _| e.start_right_to_left_sheet());
    let rtl_a = a1(&mut s);
    assert!(rtl_a > ltr_a + 100.0, "A moves from {ltr_a} to the right edge, {rtl_a}");
    // (The platform's own keys: macOS has Cmd+Z and Cmd+Shift+Z for Undo and Redo.)
    let (undo, redo) = if cfg!(target_os = "macos") { ("cmd-z", "cmd-shift-z") } else { ("ctrl-z", "ctrl-y") };
    s.key(undo);
    assert_eq!(s.with(|e, _| e.current_sheet().map(|(_, sh)| sh.right_to_left)), Some(false), "Undo turns it off");
    let (a, b) = (center(&mut s, 0, 3).0, center(&mut s, 1, 3).0);
    assert!(a < b, "and A is left of B again: {a} {b}");
    s.key(redo);
    assert_eq!(s.with(|e, _| e.current_sheet().map(|(_, sh)| sh.right_to_left)), Some(true), "Redo turns it on");
}

/// T65: at other zoom levels the sheet is still turned: A is right of B and C, a click on each selects it, and the row numbers are right of A.
pub(crate) fn a_right_to_left_sheet_stays_turned_at_other_zoom_levels() {
    for zoom in [0.5f32, 1.0, 2.0] {
        let mut s = right_to_left_sheet();
        // (The sheet has been drawn at its right end before the zoom, as it is on a screen.)
        s.draw_once();
        s.draw_once();
        s.update(move |e, window, cx| e.set_zoom(Some(zoom), window, cx));
        // (Zooming about the middle of the window moves the rows too: back to the top.)
        s.update(|e, _, _| {
            let x = e.workspace_scroll.offset().x;
            e.workspace_scroll.set_offset(point(x, px(0.0)));
        });
        let (a, b, c) = (center(&mut s, 0, 3), center(&mut s, 1, 3), center(&mut s, 2, 3));
        assert!(a.0 > b.0 && b.0 > c.0, "{zoom}: A is at the right of B, B of C: {a:?} {b:?} {c:?}");
        for (column, p) in [(0u32, a), (1, b), (2, c)] {
            s.click(p);
            assert_eq!(s.with(|e, _| e.current_cell()), Some((column, 3)), "{zoom}: the click at {p:?}");
        }
        let numbers = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().row_numbers);
        assert!(numbers.0 > a.0, "{zoom}: the row numbers {numbers:?} are right of A at {a:?}");
    }
}

/// T58: the frozen columns of a sheet that runs right to left stay at the right (beside the row numbers) when the sheet is scrolled to the columns far from them; the cells
/// scroll left of them, and a click lands on the column shown where it is.
pub(crate) fn the_frozen_columns_of_a_right_to_left_sheet_stay_at_the_right() {
    let mut s = right_to_left_sheet();
    let sheet = s.with(|e, _| e.slide().id);
    s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::Freeze { sheet, frozen: Some((2, 0)) })], cx));
    s.draw_once();
    s.draw_once();
    let columns = |s: &mut Scenario| s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().columns.clone());
    let header = |list: &[(u32, f32, f32)], column: u32| list.iter().find(|c| c.0 == column).map(|c| (c.1, c.2));
    let (ws, split, numbers) = s.with(|e, _| {
        let content = e.workspace_content().unwrap();
        (e.workspace_bounds.unwrap(), e.frozen_split(content).unwrap().0.expect("the frozen columns"), e.sheet_state().unwrap().header_geometry.borrow().row_numbers)
    });
    let (window_left, window_right) = (f32::from(ws.origin.x), f32::from(ws.origin.x + ws.size.width));
    let before = columns(&mut s);
    let (a, b) = (header(&before, 0).expect("A's header"), header(&before, 1).expect("B's header"));
    assert!(a.1 > b.1 && b.0 >= f32::from(ws.origin.x) + split - 1.0, "A {a:?} is at the right of B {b:?}, and B is in the frozen columns from {split}");
    assert!(numbers.0 >= a.1 - 1.0 && a.1 <= window_right, "the row numbers {numbers:?} are right of A {a:?}");
    // Scrolled to a column far from A: A and B have not moved, and the frozen part is where it was.
    s.update(|e, _, _| e.scroll_given_range_into_view(ibis_doc_model::CellRange { first_row: 3, last_row: 3, first_column: 30, last_column: 30 }, true));
    s.draw_once();
    s.draw_once();
    let after = columns(&mut s);
    let (a2, b2) = (header(&after, 0).expect("A's header after the scroll"), header(&after, 1).expect("B's header after the scroll"));
    assert!((a2.0 - a.0).abs() < 1.0 && (a2.1 - a.1).abs() < 1.0 && (b2.0 - b.0).abs() < 1.0, "A {a2:?} and B {b2:?} stay where they were, {a:?} {b:?}");
    let far = header(&after, 30).expect("column 31's header is shown");
    assert!(far.1 <= f32::from(ws.origin.x) + split + 1.0 && far.0 >= window_left, "column 31 {far:?} scrolled in left of the frozen columns (from {split})");
    let y = center(&mut s, 0, 3).1;
    for (column, (left, right)) in [(0u32, a2), (1, b2), (30, far)] {
        s.click(((left + right) / 2.0, y));
        assert_eq!(s.with(|e, _| e.current_cell()), Some((column, 3)), "a click on column {column}'s header's x {:?}", (left, right));
    }
}

/// T58: a split sheet that runs right to left has its first pane (columns A, B) at the right, the wheel over it takes it into the later columns by itself (its page moves right,
/// the columns of the other pane do not), and a click on each pane lands on the column shown.
pub(crate) fn the_split_panes_of_a_right_to_left_sheet_are_the_first_one_at_the_right() {
    let mut s = right_to_left_sheet();
    // (Split at C1, as the menu does: the panes' own scrolling is kept for it.)
    let c1 = center(&mut s, 2, 0);
    s.click(c1);
    s.update(|e, _, cx| e.toggle_split(cx));
    s.draw_once();
    s.draw_once();
    let columns = |s: &mut Scenario| s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().columns.clone());
    let header = |list: &[(u32, f32, f32)], column: u32| list.iter().find(|c| c.0 == column).map(|c| (c.1, c.2));
    let (ws, split) = s.with(|e, _| {
        let content = e.workspace_content().unwrap();
        (e.workspace_bounds.unwrap(), e.frozen_split(content).unwrap().0.expect("the split"))
    });
    let boundary = f32::from(ws.origin.x) + split;
    let before = columns(&mut s);
    let (a, b, c) = (header(&before, 0).unwrap(), header(&before, 1).unwrap(), header(&before, 2).unwrap());
    assert!(a.0 > b.0 && b.0 >= boundary - 1.0 && c.1 <= boundary + 1.0, "A {a:?} and B {b:?} are right of the split at {boundary}, C {c:?} is left of it");
    // The wheel over the first pane (the page moved sideways, as the wheel of the pane on the left would go the other way).
    let y = center(&mut s, 0, 3).1;
    // (The pane's own wheel handler: the wheel over it is routed to this by the window, as in a left to right sheet.)
    s.update(|e, _, cx| {
        let event = gpui_kit::ScrollWheelEvent { delta: gpui_kit::ScrollDelta::Pixels(point(px(60.0), px(0.0))), ..Default::default() };
        e.scroll_split_pane(&event, true, false, cx);
    });
    s.draw_once();
    s.draw_once();
    let after = columns(&mut s);
    let shift = s.with(|e, _| e.split_panes().map(|p| p.shift));
    let (a2, c2) = (header(&after, 0), header(&after, 2));
    assert!(shift.is_some_and(|p| f32::from(p.x) < 0.0), "the first pane is scrolled: {shift:?}");
    assert!(a2.is_none_or(|a2| a2.0 > a.0 + 20.0), "the first pane's page moved right: A {a:?} then {a2:?}");
    // (A split draws every column's header in each pane, cut at its edge: C is also in the first pane's strip, moved by its scroll, and the other pane's is where it was.)
    assert!(after.iter().any(|h| h.0 == 2 && (h.1 - c.0).abs() < 1.0 && (h.2 - c.1).abs() < 1.0), "the other pane's C stays at {c:?}, among {c2:?}");
    // A click in each pane.
    s.click(((b.0 + b.1) / 2.0 + if a2.is_some() { 0.0 } else { 0.0 }, y));
    assert!(s.with(|e, _| e.current_cell()).is_some_and(|(column, _)| column >= 1), "a click in the first pane selects a column of it");
    s.click(((c.0 + c.1) / 2.0, y));
    assert_eq!(s.with(|e, _| e.current_cell()), Some((2, 3)), "a click on C in the other pane");
}

/// T60: the outline's strip of grouped rows is outside the row numbers at the right of a sheet that runs right to left (the window's edge), its buttons are there, and a press on a
/// button does what it says.
pub(crate) fn the_outline_strip_of_a_right_to_left_sheet_is_at_the_right_edge() {
    use ibis_doc_model::sheet_command::Axis;
    let mut s = right_to_left_sheet();
    // (The rows have cells, as the left to right outline scenarios' have.)
    for row in 1..=8 {
        s.click_cell(&format!("A{row}"));
        s.enter(&row.to_string(), "enter");
    }
    let sheet = s.with(|e, _| e.slide().id);
    s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::Group { sheet, axis: Axis::Rows, first: 2, last: 4 })], cx));
    // (The window is as far from the right end as it was: a few frames put the sheet where the wider row headers leave it.)
    for _ in 0..4 {
        s.draw_once();
    }
    let (numbers, buttons, ws) = s.with(|e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        (g.row_numbers, g.outline_buttons.clone(), e.workspace_bounds.unwrap())
    });
    let a = center(&mut s, 0, 3);
    assert!(numbers.0 > a.0 && numbers.1 > numbers.0, "the row numbers {numbers:?} are right of A at {a:?}");
    assert!(!buttons.is_empty(), "the outline has buttons");
    let right = f32::from(ws.origin.x + ws.size.width);
    for b in &buttons {
        assert!(b.rect.0 >= numbers.1 - 1.0 && b.rect.0 + b.rect.2 <= right + 1.0, "the button {:?} is between the row numbers' right edge {} and the window's {right}", b.rect, numbers.1);
    }
    let toggle = buttons.iter().find(|b| matches!(b.action, crate::outline_gutter::OutlineAction::Toggle { .. })).expect("the group's - button");
    let rect = toggle.rect;
    // (The part of the button that is not over the vertical scroll bar at the window's right edge.)
    let press = (rect.0 + 4.0, rect.1 + rect.3 / 2.0);
    s.click(press);
    assert!((3..=5).all(|row| s.size_pt(&row.to_string()) == 0.0), "the press on the - button hid rows 3 to 5");
}

/// T58: the pane at the left of a split sheet that runs right to left scrolls on its own, back to the columns of the first pane too (the page has room for them at its right
/// end), by the wheel and by its thumb: column A's header is shown at the split's left edge then; at first it is not left of the split.
pub(crate) fn the_left_pane_of_a_right_to_left_split_scrolls_back_to_the_first_columns() {
    let mut s = right_to_left_sheet();
    let c1 = center(&mut s, 2, 0);
    s.click(c1);
    s.update(|e, _, cx| e.toggle_split(cx));
    s.draw_once();
    s.draw_once();
    let (ws, split) = s.with(|e, _| {
        let content = e.workspace_content().unwrap();
        (e.workspace_bounds.unwrap(), e.frozen_split(content).unwrap().0.expect("the split"))
    });
    let boundary = f32::from(ws.origin.x) + split;
    let a_left_of_split = |s: &mut Scenario| s.with(move |e, _| e.sheet_state().unwrap().header_geometry.borrow().columns.iter().any(|c| c.0 == 0 && c.2 <= boundary + 1.5 && c.2 > f32::from(ws.origin.x) + 5.0));
    assert!(!a_left_of_split(&mut s), "at first column A is not in the pane at the left");
    // The wheel (the page goes back to the first columns).
    s.update(|e, _, cx| {
        let offset = e.workspace_scroll.offset();
        e.workspace_scroll.set_offset(point(offset.x - px(2000.0), offset.y));
        cx.notify();
    });
    s.draw_once();
    s.draw_once();
    s.draw_once();
    assert!(a_left_of_split(&mut s), "scrolled back, column A is shown at the left of the split");
    // The thumb: pressed at the bar's left end it goes to the far columns, at the right end back to the first ones.
    s.update(|e, _, cx| e.on_split_scrollbar_down(crate::shell::split_axis::SplitAxis::ScrollHRight, point(ws.origin.x + px(24.0), ws.origin.y + ws.size.height - px(6.0)), cx));
    s.draw_once();
    s.draw_once();
    s.draw_once();
    assert!(!a_left_of_split(&mut s), "the thumb at the far end: column A is out of the pane at the left");
    s.update(|e, _, cx| e.on_split_scrollbar_down(crate::shell::split_axis::SplitAxis::ScrollHRight, point(ws.origin.x + px(split), ws.origin.y + ws.size.height - px(6.0)), cx));
    s.draw_once();
    s.draw_once();
    s.draw_once();
    assert!(a_left_of_split(&mut s), "the thumb back at the first columns: column A is shown at the left of the split");
}

/// T56: the vertical scrollbar of a sheet that runs right to left is at the left edge of the window (as Excel's is), not at the right where the row numbers are. A press on the
/// track at the left edge scrolls; one at the right edge does not (it is the row numbers); the sheet of the other direction has it at the right.
pub(crate) fn the_vertical_scrollbar_of_a_right_to_left_sheet_is_at_the_left() {
    let scrolled_by = |s: &mut Scenario, x_of: fn(f32, f32) -> f32| -> f32 {
        s.draw_once();
        s.draw_once();
        let ws = s.with(|e, _| e.workspace_bounds.unwrap());
        let x = x_of(f32::from(ws.origin.x), f32::from(ws.origin.x + ws.size.width));
        let y = f32::from(ws.origin.y + ws.size.height) - 40.0;
        s.hover((x, y));
        s.draw_once();
        s.click((x, y));
        s.draw_once();
        s.with(|e, _| f32::from(e.workspace_scroll.offset().y))
    };
    let (left_edge, right_edge): (fn(f32, f32) -> f32, fn(f32, f32) -> f32) = (|left, _| left + 3.0, |_, right| right - 3.0);
    let at_left = { let mut s = right_to_left_sheet(); scrolled_by(&mut s, left_edge) };
    assert!(at_left < -1.0, "a press on the track at the left edge scrolled the sheet down: {at_left}");
    let at_right = { let mut s = right_to_left_sheet(); scrolled_by(&mut s, right_edge) };
    assert!(at_right > -1.0, "a press at the right edge (the row numbers) does not scroll: {at_right}");
    // The other direction: the bar at the right.
    let at_right = { let mut s = super::new_sheet(); scrolled_by(&mut s, right_edge) };
    assert!(at_right < -1.0, "in a left to right sheet the track is at the right edge: {at_right}");
    let at_left = { let mut s = super::new_sheet(); scrolled_by(&mut s, left_edge) };
    assert!(at_left > -1.0, "and not at the left edge: {at_left}");
}

/// T60: the filter button is at the left end of its cell and the list validation's arrow is outside the cell's left side in a sheet that runs right to left (Excel 365, measured
/// 2026-12-02: `deco_rtl_*.png`); a left to right sheet has them at the right. Each is found by a press: only the place where the control is draws what it opens.
pub(crate) fn the_filter_button_and_the_validation_arrow_of_a_right_to_left_sheet_are_at_the_left() {
    use ibis_doc_model::{AutoFilter, CellRange};
    for rtl in [true, false] {
        let mut s = if rtl { right_to_left_sheet() } else { super::new_sheet() };
        s.size(1200., 800.);
        let sheet = s.with(|e, _| e.slide().id);
        let filter = AutoFilter { range: CellRange { first_row: 0, first_column: 0, last_row: 3, last_column: 2 }, columns: Vec::new() };
        s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::SetAutoFilter { sheet, filter: Some(filter) })], cx));
        s.draw_once();
        s.draw_once();
        let cell = s.with(|e, _| e.validation_cell_bounds(1, 0)).expect("B1 is on screen");
        let (left, right, bottom) = (f32::from(cell.origin.x), f32::from(cell.origin.x + cell.size.width), f32::from(cell.origin.y + cell.size.height));
        // The button: 12 to 18 px, 2 px inside the end of the cell, 2 px above the bottom.
        let press = |s: &mut Scenario, x: f32, y: f32| {
            s.hover((x, y));
            s.draw_once();
            s.click((x, y));
            s.draw_once();
            let opened = s.with(|e, _| e.wb().filter_panel.is_some());
            // The panel is put away by its own close (Escape does not close it: it goes by a press outside it or its cancel button). Left open it would cover the next press: it is 280 wide and
            // is put where the ▼ was pressed, kept inside the window, so a press at the other end of the cell lands in it or on its edge, by half a pixel.
            s.update(|e, _, cx| e.close_filter_panel(cx));
            s.key("escape");
            opened
        };
        let (near_end, far_end) = if rtl { (left + 9.0, right - 9.0) } else { (right - 9.0, left + 9.0) };
        assert!(press(&mut s, near_end, bottom - 8.0), "rtl {rtl}: the filter button is at the cell's {}", if rtl { "left" } else { "right" });
        assert!(!press(&mut s, far_end, bottom - 8.0), "rtl {rtl}: nothing at the cell's other end (the cell is {left}..{right}, its bottom {bottom}: the button is 12 to 18 px wide, 2 px in from its end)");
        // The arrow of a list: outside the end of the selected cell.
        s.click_cell("C3");
        s.update(|e, _, cx| e.set_list_validation("a,b,c", "", cx));
        s.draw_once();
        s.draw_once();
        let cell = s.with(|e, _| e.validation_cell_bounds(2, 2)).expect("C3 is on screen");
        let (left, right, bottom) = (f32::from(cell.origin.x), f32::from(cell.origin.x + cell.size.width), f32::from(cell.origin.y + cell.size.height));
        let arrow = |s: &mut Scenario, x: f32| {
            s.hover((x, bottom - 6.0));
            s.draw_once();
            s.click((x, bottom - 6.0));
            s.draw_once();
            let opened = s.with(|e, _| e.wb().validation_choices.is_some());
            s.key("escape");
            opened
        };
        let (outside_end, outside_start) = if rtl { (left - 8.0, right + 8.0) } else { (right + 8.0, left - 8.0) };
        assert!(arrow(&mut s, outside_end), "rtl {rtl}: the arrow is outside the cell's {}", if rtl { "left" } else { "right" });
        assert!(!arrow(&mut s, outside_start), "rtl {rtl}: not outside the other side");
    }
}
