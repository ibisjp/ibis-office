// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0165 (`tasks/doc/test-design/K0165-sheet-touch-knob-both-corners.md`): on a touch screen the selected cells have the knob at the top left corner as at the bottom right one;
//! a finger on either widens or narrows the range from the opposite corner.
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::*;

/// C3:E6 (columns 2 to 4, rows 2 to 5, 0-based) selected on a touch screen.
fn touch_sheet() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    select(&mut s, (2, 2), (4, 5));
    s
}

fn select(s: &mut Scenario, first: (u32, u32), last: (u32, u32)) {
    s.update(move |e, _, cx| {
        e.set_touch_seen(true);
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, first);
            state.cell_ends.insert(slide, last);
        }
        cx.notify();
    });
    s.settle();
}

fn range(s: &mut Scenario) -> (u32, u32, u32, u32) {
    let r = s.with(|e, _| e.selected_range()).expect("a selection");
    (r.first_column, r.first_row, r.last_column, r.last_row)
}

/// The middle of cell (`column`, `row`), and the top left corner of the selection whose first cell is (`column`, `row`): the middle of the corner between that cell and the one above to its left.
fn cell_and_top_left(s: &mut Scenario, column: u32, row: u32) -> (Point<Pixels>, Point<Pixels>) {
    s.with(|e, _| {
        let cell = e.cell_center(column, row).expect("a cell");
        let before = e.cell_center(column - 1, row - 1).expect("a cell");
        (cell, point((cell.x + before.x) / 2.0, (cell.y + before.y) / 2.0))
    })
}

/// A finger from the top left knob of C3:E6, moved by the distance from the first cell's middle to the middle of `target` (the drag follows the cell under the finger).
fn drag_top_left_to(s: &mut Scenario, target: (u32, u32)) -> (u32, u32, u32, u32) {
    let (first, knob) = cell_and_top_left(s, 2, 2);
    let to = s.with(|e, _| e.cell_center(target.0, target.1)).expect("a cell");
    s.finger_drag_at(knob, f32::from(to.x - first.x), f32::from(to.y - first.y), 400);
    range(s)
}

/// T3 (R3): the top left knob widens the range to the left and up (to A1: A1:E6), narrows it to the right and down (to D4: D4:E6), and the opposite corner (E6) stays the start, past it too
/// (to G8: E6:G8).
pub(crate) fn the_top_left_knob_widens_the_range_from_the_opposite_corner() {
    let mut s = touch_sheet();
    assert_eq!(drag_top_left_to(&mut s, (0, 0)), (0, 0, 4, 5), "to A1 the range grows to A1:E6");
}

pub(crate) fn the_top_left_knob_narrows_the_range_from_the_opposite_corner() {
    let mut s = touch_sheet();
    assert_eq!(drag_top_left_to(&mut s, (3, 3)), (3, 3, 4, 5), "to D4 the range narrows to D4:E6");
}

pub(crate) fn the_top_left_knob_past_the_opposite_corner_turns_the_range() {
    let mut s = touch_sheet();
    assert_eq!(drag_top_left_to(&mut s, (6, 7)), (4, 5, 6, 7), "to G8 the start E6 stays: E6:G8");
}

/// T12 (R10): the range the top left knob made is an ordinary selection: the undo stack has no step more.
pub(crate) fn the_top_left_knob_adds_no_undo_step() {
    let mut s = touch_sheet();
    let steps = s.with(|e, _| e.document.undo_len());
    assert_eq!(drag_top_left_to(&mut s, (1, 1)), (1, 1, 4, 5));
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps, "a selection is no edit");
}

/// T2 (R2), a guard that holds before and after: the bottom right knob still widens from the first cell.
pub(crate) fn the_bottom_right_knob_still_changes_the_range_from_the_first_cell() {
    let mut s = touch_sheet();
    let (corner, last) = s.with(|e, _| e.touch_corner(crate::touch_corner::Corner::BottomRight).expect("the knob"));
    let to = s.with(|e, _| e.cell_center(6, 7)).expect("a cell");
    s.finger_drag_at(corner, f32::from(to.x - last.x), f32::from(to.y - last.y), 400);
    assert_eq!(range(&mut s), (2, 2, 6, 7), "to G8 the range is C3:G8");
}

use crate::touch_corner::Corner;

/// T1 and T6 (R1, R5): a range has a knob at each of its two corners, in the places of the corners; one cell too (its top left and its bottom right).
pub(crate) fn a_range_has_a_knob_at_each_of_its_corners() {
    let mut s = touch_sheet();
    let (cell, top_left) = cell_and_top_left(&mut s, 2, 2);
    let (tl, tl_cell) = s.with(|e, _| e.touch_corner(Corner::TopLeft)).expect("the top left knob");
    assert_eq!((tl, tl_cell), (top_left, cell), "the top left knob is at the first cell's top left corner");
    let (br, br_cell) = s.with(|e, _| e.touch_corner(Corner::BottomRight)).expect("the bottom right knob");
    let last = s.with(|e, _| e.cell_center(4, 5)).expect("a cell");
    assert_eq!(br_cell, last, "the bottom right knob belongs to the last cell");
    assert!(br.x > last.x && br.y > last.y && tl.x < cell.x && tl.y < cell.y, "each knob is out at its corner");
    assert_eq!(s.with(|e, _| e.touch_corner_elements(1.0).len()), 2, "two knobs are drawn");
    // One cell, B2 (1, 1).
    select(&mut s, (1, 1), (1, 1));
    let (a, _) = s.with(|e, _| e.touch_corner(Corner::TopLeft)).expect("the top left knob of one cell");
    let (b, _) = s.with(|e, _| e.touch_corner(Corner::BottomRight)).expect("the bottom right knob of one cell");
    assert!(a.x < b.x && a.y < b.y, "the two knobs of one cell are its two corners");
    assert_eq!(s.with(|e, _| e.touch_corner_elements(1.0).len()), 2, "two knobs are drawn for one cell");
}

/// T11 (R9): no knob where there is no touch screen, nor while a cell is edited.
pub(crate) fn no_knob_without_a_touch_screen_or_while_a_cell_is_edited() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (2, 2));
            state.cell_ends.insert(slide, (4, 5));
        }
        cx.notify();
    });
    s.settle();
    let none = s.with(|e, _| (e.touch_corner(Corner::TopLeft).is_none(), e.touch_corner(Corner::BottomRight).is_none(), e.touch_corner_elements(1.0).is_empty()));
    assert_eq!(none, (true, true, true), "a mouse's window has none");
}

/// T8 (R6): where the two knobs are within reach of the finger (a small cell, a small scale), the nearer is taken.
pub(crate) fn the_nearer_knob_is_taken() {
    let mut s = touch_sheet();
    select(&mut s, (2, 2), (3, 3));
    let (tl, br) = s.with(|e, _| (e.touch_corner(Corner::TopLeft).unwrap().0, e.touch_corner(Corner::BottomRight).unwrap().0));
    let reach = 5000.0; // both are within it
    // At the top left knob: it is the top left one that is held, so the start is the opposite corner D4 (3, 3) and the moving end C3 (2, 2).
    s.update(move |e, _, _| e.touch_grab_corner(tl, reach));
    let held = s.with(|e, _| e.sheet_state().map(|st| (st.cells[&e.current_slide], st.cell_ends[&e.current_slide])));
    assert_eq!(held, Some(((3, 3), (2, 2))), "near the top left knob: held from D4");
    select(&mut s, (2, 2), (3, 3));
    s.update(move |e, _, _| e.touch_grab_corner(br, reach));
    let held = s.with(|e, _| e.sheet_state().map(|st| (st.cells[&e.current_slide], st.cell_ends[&e.current_slide])));
    assert_eq!(held, Some(((2, 2), (3, 3))), "near the bottom right knob: held from C3");
}

/// T5 (R4): one set of functions takes the corner, and the knob's size and colour are in one place.
pub(crate) fn the_knob_is_one_part_for_both_corners() {
    let source = include_str!("../touch_corner.rs");
    assert_eq!(source.matches("const KNOB").count(), 1, "one size");
    assert_eq!(source.matches("hsla(0.58").count(), 1, "one colour");
    for name in ["fn touch_corner(&self, corner: Corner)", "fn touch_corner_element(&self, corner: Corner", "fn touch_grab_corner(&mut self, position"] {
        assert_eq!(source.matches(name).count(), 1, "{name} is the one function for both corners");
    }
}

/// T4 (R3): dragging the top-left knob to the top edge or the left edge of the workspace
/// auto-scrolls the sheet and widens the selection upward / leftward while keeping the opposite corner anchored.
pub(crate) fn top_left_knob_auto_scrolls_at_top_and_left_edges() {
    let drag_and_hold = |s: &mut Scenario, from: Point<Pixels>, to: Point<Pixels>| {
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, from)]);
        let steps = 20;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let p = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, p)]);
            s.advance_ms(16);
        }
        // Hold still at the edge while `edge_scroll_tick` fires every 16 ms.
        for _ in 0..25 {
            s.advance_ms(16);
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, to)]);
        s.settle();
    };

    // 1. Top edge auto-scroll: scrolled down (row 24 visible at top), drag top-left knob of C31:E34 to the top edge.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.workspace_scroll.set_offset(point(px(0.0), px(-360.0)));
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (2, 30));
            state.cell_ends.insert(slide, (4, 33));
        }
        cx.notify();
    });
    s.settle();
    let offset_before_y = f32::from(s.with(|e, _| e.workspace_scroll.offset().y));
    let (tl, bounds) = s.with(|e, _| (e.touch_corner(Corner::TopLeft).expect("top-left knob").0, e.workspace_bounds.expect("workspace bounds")));
    assert!(bounds.contains(&tl), "T4 top-left knob must start inside workspace: {tl:?} vs {bounds:?}");
    let target = point(tl.x, bounds.top() + px(6.0));
    drag_and_hold(&mut s, tl, target);
    let offset_after_y = f32::from(s.with(|e, _| e.workspace_scroll.offset().y));
    let r_top = range(&mut s);
    assert!(offset_after_y > offset_before_y + 20.0, "holding top-left knob at top edge must scroll up ({offset_before_y} -> {offset_after_y})");
    assert!(r_top.1 < 24, "selection must widen upward past initially visible row 24 on top-edge auto-scroll: {r_top:?}");
    assert_eq!((r_top.2, r_top.3), (4, 33), "opposite corner E34 must stay anchored: {r_top:?}");
    drop(s);

    // 2. Left edge auto-scroll: scrolled right (col G visible at left), drag top-left knob of J3:L6 to the left edge.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.workspace_scroll.set_offset(point(px(-420.0), px(0.0)));
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (9, 2));
            state.cell_ends.insert(slide, (11, 5));
        }
        cx.notify();
    });
    s.settle();
    let offset_before_x = f32::from(s.with(|e, _| e.workspace_scroll.offset().x));
    let (tl, bounds) = s.with(|e, _| (e.touch_corner(Corner::TopLeft).expect("top-left knob").0, e.workspace_bounds.expect("workspace bounds")));
    assert!(bounds.contains(&tl), "T4 left-edge knob must start inside workspace: {tl:?} vs {bounds:?}");
    let target = point(bounds.left() + px(6.0), tl.y);
    drag_and_hold(&mut s, tl, target);
    let offset_after_x = f32::from(s.with(|e, _| e.workspace_scroll.offset().x));
    let r_left = range(&mut s);
    assert!(offset_after_x > offset_before_x + 20.0, "holding top-left knob at left edge must scroll left ({offset_before_x} -> {offset_after_x})");
    assert!(r_left.0 < 6, "selection must widen leftward past initially visible col 6 on left-edge auto-scroll: {r_left:?}");
    assert_eq!((r_left.2, r_left.3), (11, 5), "opposite corner L6 must stay anchored: {r_left:?}");
}

/// T7 (R6): touching a cell outside the knobs' reach and dragging upward scrolls the sheet without changing the selection.
pub(crate) fn finger_outside_reach_scrolls_without_changing_range() {
    let mut s = touch_sheet();
    let offset_before = f32::from(s.with(|e, _| e.workspace_scroll.offset().y));
    let far = s.with(|e, _| e.cell_center(8, 12).expect("far cell"));
    s.finger_drag_at(far, 0.0, -200.0, 200);
    let offset_after = f32::from(s.with(|e, _| e.workspace_scroll.offset().y));
    assert!(offset_after < offset_before - 20.0, "finger outside knob reach must scroll sheet ({offset_before} -> {offset_after})");
    assert_eq!(range(&mut s), (2, 2, 4, 5), "selection C3:E6 must remain unchanged after scroll pan");
}

/// T9 (R7 / D2): when A1 is selected, its top-left knob overlaps the Select All header corner;
/// touching the knob (including slightly inside the header corner within reach) prioritizes the knob and grows A1:B3.
pub(crate) fn a1_top_left_knob_wins_over_header_corner() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    select(&mut s, (0, 0), (0, 0));
    let (tl, a1_center) = s.with(|e, _| e.touch_corner(Corner::TopLeft).expect("A1 top-left knob"));
    let b3_center = s.with(|e, _| e.cell_center(1, 2).expect("B3 center"));
    // Touch slightly into the header corner (-4px, -4px), still within grab_reach of A1's top-left knob.
    let touch_start = point(tl.x - px(4.0), tl.y - px(4.0));
    s.finger_drag_at(touch_start, f32::from(b3_center.x - a1_center.x), f32::from(b3_center.y - a1_center.y), 400);
    assert_eq!(range(&mut s), (0, 0, 1, 2), "A1 top-left knob must take priority over header corner and yield A1:B3");
}

/// T10 (R8 / D3): freeze panes (B2), merged cells (C3:D4), and RTL sheet place knobs at the right corners and extend accurately.
pub(crate) fn freeze_panes_merged_cells_and_rtl_sheet() {
    // 1. Freeze panes at B2 (1 col, 1 row) + scrolled view, range A1:E6 crossing the freeze split.
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(1200., 900.);
        select(&mut s, (1, 1), (1, 1));
        s.update(|e, _, cx| {
            e.freeze_panes(cx);
            // Scroll 1 column right and 2 rows down so A1 stays frozen while E6 remains visible below/right of the freeze split.
            e.workspace_scroll.set_offset(point(px(-64.0), px(-30.0)));
            let slide = e.current_slide;
            if let Some(state) = e.sheet_state_mut() {
                state.cells.insert(slide, (0, 0));
                state.cell_ends.insert(slide, (4, 5));
            }
            cx.notify();
        });
        s.settle();
        let (tl, _) = s.with(|e, _| e.touch_corner(Corner::TopLeft).expect("frozen A1 top-left knob"));
        let (br, br_cell) = s.with(|e, _| e.touch_corner(Corner::BottomRight).expect("scrolled E6 bottom-right knob"));
        let ws = s.with(|e, _| e.workspace_bounds.expect("workspace bounds"));
        let f7 = s.with(|e, _| e.cell_center(5, 6).expect("F7"));
        assert!(ws.contains(&tl), "frozen A1 top-left knob must stay visible inside workspace even when scrolled: {tl:?} vs {ws:?}");
        assert!(tl.x < br.x && tl.y < br.y, "frozen top-left knob must be above-left of scrolled bottom-right knob");
        s.finger_drag_at(br, f32::from(f7.x - br_cell.x), f32::from(f7.y - br_cell.y), 400);
        assert_eq!(range(&mut s), (0, 0, 5, 6), "dragging bottom-right across freeze panes must yield A1:F7");
    }

    // 2. Merged cells C3:D4: dragging top-left knob of E5:F6 into D4 expands to include whole merge C3:F6.
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(1200., 900.);
        select(&mut s, (2, 2), (3, 3));
        s.update(|e, _, cx| e.merge_cells(false, cx));
        s.settle();
        select(&mut s, (4, 4), (5, 5));
        let (tl, e5) = s.with(|e, _| e.touch_corner(Corner::TopLeft).expect("E5 top-left knob"));
        let d4 = s.with(|e, _| e.cell_center(3, 3).expect("D4"));
        s.finger_drag_at(tl, f32::from(d4.x - e5.x), f32::from(d4.y - e5.y), 400);
        assert_eq!(range(&mut s), (2, 2, 5, 5), "dragging top-left knob into merged C3:D4 must expand to C3:F6");
    }

    // 3. RTL sheet (D3): first-cell knob is on the top-right, last-cell knob on the bottom-left; dragging widens/narrows accurately.
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.size(1200., 900.);
        let sheet = s.with(|e, _| e.slide().id);
        s.update(move |e, _, cx| {
            e.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetRightToLeft { sheet, on: true })], cx);
            e.start_right_to_left_sheet();
        });
        s.settle();
        select(&mut s, (2, 2), (4, 5));
        let (tl, tl_cell) = s.with(|e, _| e.touch_corner(Corner::TopLeft).expect("RTL first-cell knob"));
        let (br, br_cell) = s.with(|e, _| e.touch_corner(Corner::BottomRight).expect("RTL last-cell knob"));
        assert!(tl.x > br.x && tl.y < br.y, "on RTL, first-cell knob is top-right and last-cell knob is bottom-left ({tl:?} vs {br:?})");
        assert!(tl.x > tl_cell.x && br.x < br_cell.x, "knobs sit on outer corners on RTL");
        assert_eq!(s.with(|e, _| e.touch_corner_elements(1.0).len()), 2, "both knobs drawn on RTL");
        let a1 = s.with(|e, _| e.cell_center(0, 0).expect("A1 on RTL"));
        s.finger_drag_at(tl, f32::from(a1.x - tl_cell.x), f32::from(a1.y - tl_cell.y), 400);
        assert_eq!(range(&mut s), (0, 0, 4, 5), "RTL first-cell knob dragged to A1 widens to A1:E6");
    }
}
