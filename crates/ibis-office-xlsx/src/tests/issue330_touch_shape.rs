// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #330 (one finger scrolls the page): in a worksheet, a finger on the shape (chart, picture, drawing) that is selected moves it, and a finger on a shape that is
//! not selected does not (it is the cells' scroll and selection).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::*;

fn touch(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

fn drag(s: &mut Scenario, from: Point<Pixels>, dx: f32, dy: f32) {
    s.dispatch(vec![touch(TouchPhase::Started, from)]);
    for i in 1..=25 {
        let t = i as f32 / 25.0;
        s.dispatch(vec![touch(TouchPhase::Moved, point(from.x + px(dx * t), from.y + px(dy * t)))]);
        s.advance_ms(16);
    }
    s.advance_ms(250);
    s.dispatch(vec![touch(TouchPhase::Ended, point(from.x + px(dx), from.y + px(dy)))]);
    for _ in 0..40 {
        s.advance_ms(16);
    }
    s.settle();
}

pub(crate) fn one_finger_moves_the_selected_shape_only() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.insert_sheet_shape("rect", cx);
    });
    s.settle();
    let id = s.with(|e, _| e.selected_sheet_shape()).expect("the inserted shape is selected");
    let middle = |s: &mut Scenario| {
        s.with(move |e, _| {
            let layout = e.slide_layout().expect("the sheet is laid out");
            let f = e.slide().shape(id).expect("the shape").frame;
            (point(layout.origin.x + layout.to_px(f.x + f.width / 2), layout.origin.y + layout.to_px(f.y + f.height / 2)), f)
        })
    };
    let (at, frame) = middle(&mut s);
    drag(&mut s, at, 80.0, 50.0);
    let (_, moved) = middle(&mut s);
    assert_ne!(moved, frame, "one finger on the selected shape moves it");
    // Not selected (a cell is clicked): the finger does not move it.
    s.click_cell("A1");
    assert!(s.with(move |e, _| e.selected_sheet_shape()).is_none(), "the shape is not selected");
    let (at, before) = middle(&mut s);
    drag(&mut s, at, 80.0, 50.0);
    let (_, after) = middle(&mut s);
    assert_eq!(after, before, "a finger on a shape that is not selected does not move it");
}

/// The same at another zoom and with the top row frozen: the shape is where it is drawn (the frame in EMU, from the sheet's origin, at the zoom's scale), the finger on it moves it,
/// and a finger beside it (outside the reach) does not.
pub(crate) fn the_shape_is_found_at_another_zoom_and_with_a_frozen_row() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, window, cx| {
        e.set_touch_seen(true);
        e.freeze_top_row(cx);
        e.set_zoom(Some(1.5), window, cx);
        // (A zoom keeps the view's middle: the sheet is put back at its corner, where the shape is.)
        e.workspace_scroll.set_offset(point(px(0.0), px(0.0)));
        e.insert_sheet_shape("rect", cx);
    });
    s.settle();
    let id = s.with(|e, _| e.selected_sheet_shape()).expect("the inserted shape is selected");
    let middle = |s: &mut Scenario| {
        s.with(move |e, _| {
            let layout = e.slide_layout().expect("the sheet is laid out");
            let f = e.slide().shape(id).expect("the shape").frame;
            (point(layout.origin.x + layout.to_px(f.x + f.width / 2), layout.origin.y + layout.to_px(f.y + f.height / 2)), f)
        })
    };
    let (at, frame) = middle(&mut s);
    // Far from the shape (more than the reach beyond its frame): not it.
    let far = s.with(move |e, _| {
        let layout = e.slide_layout().expect("laid out");
        let f = e.slide().shape(id).expect("the shape").frame;
        point(layout.origin.x + layout.to_px(f.x + f.width) + px(60.0), at.y)
    });
    drag(&mut s, far, 60.0, 40.0);
    let (_, unmoved) = middle(&mut s);
    assert_eq!(unmoved, frame, "a finger beside the shape does not move it");
    let (at, frame) = middle(&mut s);
    drag(&mut s, at, 70.0, 40.0);
    let (_, moved) = middle(&mut s);
    assert_ne!(moved, frame, "a finger on the shape moves it at this zoom and with a frozen row");
}

/// The knob at the corner of the selected cells: a finger on it widens the range from its first cell (the sheet does not scroll); a finger elsewhere on the cells does not.
pub(crate) fn the_corner_knob_widens_the_range() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (1, 1));
            state.cell_ends.insert(slide, (2, 2));
        }
        cx.notify();
    });
    s.settle();
    let range = |s: &mut Scenario| s.with(|e, _| e.selected_range()).expect("a selection");
    let before = range(&mut s);
    assert_eq!((before.first_column, before.first_row, before.last_column, before.last_row), (1, 1, 2, 2));
    let (corner, last, far) = s.with(|e, _| {
        let (corner, last) = e.touch_corner().expect("the knob is there on a touch screen");
        let far = e.cell_center(5, 5).expect("a cell");
        (corner, last, far)
    });
    let _ = last;
    // Dragged two cells right and down from the knob: the range grows, its first cell stays.
    let (dx, dy) = (f32::from(far.x - last.x) * 0.6, f32::from(far.y - last.y) * 0.6);
    drag(&mut s, corner, dx, dy);
    let after = range(&mut s);
    assert_eq!((after.first_column, after.first_row), (1, 1), "the first cell stays");
    assert!(after.last_column > before.last_column && after.last_row > before.last_row, "the range grew ({before:?} -> {after:?})");
}
