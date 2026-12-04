// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #330 (one finger scrolls the page): in a document, a finger on the floating shape that is selected moves it (it is the page's mouse), and a finger anywhere else
//! scrolls the page; a shape that is not selected is scrolled over and not moved.
use gpui_kit::*;
use ibis_doc_model::FlowPos;

use crate::shell::scenario::Scenario;
use crate::ext::*;
use super::scenarios::DocSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue330_one_finger_moves_the_selected_shape_and_scrolls_over_the_rest", moves_selected_and_scrolls_rest),
        ("docx::issue330_the_knobs_of_a_selection_widen_it_by_one_finger", the_knobs_widen_the_selection),
        ("docx::k0116_the_handles_are_a_bar_with_a_knob_above_the_start_and_below_the_end", k0116_handle_shape),
        ("docx::k0116_a_double_tap_selects_a_word_and_shows_the_handles", k0116_double_tap),
        ("docx::k0116_a_long_press_with_no_selection_selects_the_word_and_opens_the_menu", k0116_long_press),
    ]
}

fn touch(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

/// One finger from `from` by (`dx`, `dy`) in 400 ms; it lifts after holding still, so that nothing coasts.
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

fn scrolled(s: &mut Scenario) -> f32 {
    s.with(|e, _| -f32::from(e.workspace_scroll.offset().y))
}

/// The middle of the selected shape, in window pixels.
fn shape_middle(s: &mut Scenario) -> (Point<Pixels>, (f32, f32, f32, f32)) {
    s.with(|e, _| {
        let (page, frame, _, _) = e.selected_text_box_frame().expect("a selected shape");
        let (origin, k) = e.page_origin_pane(page, false).expect("the page is laid out");
        (point(origin.x + px((frame.0 + frame.2 / 2.0) * k), origin.y + px((frame.1 + frame.3 / 2.0) * k)), frame)
    })
}

fn moves_selected_and_scrolls_rest() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 10);
    s.click_text(FlowPos::new(id, 3));
    s.menu("shape.rightArrow");
    s.click_text(FlowPos::new(id, 3));
    assert!(s.with(|e, _| e.shape_is_selected()), "the shape is selected");
    let (middle, frame) = shape_middle(&mut s);
    let before = scrolled(&mut s);
    // On the selected shape: it moves, the page does not scroll.
    drag(&mut s, middle, 60.0, 30.0);
    let (_, moved) = shape_middle(&mut s);
    assert_ne!(moved, frame, "one finger on the selected shape moves it");
    assert_eq!(scrolled(&mut s), before, "and the page does not scroll");
    // Not selected any more (the caret placed in the text): a finger on the same place scrolls, the shape stays where it is.
    s.click_text(FlowPos::new(id, 0));
    assert!(s.with(|e, _| !e.shape_is_selected()), "nothing is selected");
    let top = scrolled(&mut s);
    drag(&mut s, point(px(f32::from(middle.x) + 400.0), px(500.0)), 0.0, -200.0);
    assert!(scrolled(&mut s) > top + 100.0, "a finger away from the shape scrolls the page ({} -> {})", top, scrolled(&mut s));
}

/// The knobs at the two ends of a selected range: a finger on one widens (or narrows) the range from the other end, the page does not scroll; a finger elsewhere scrolls.
fn the_knobs_widen_the_selection() {
    // The scenario works the window with a mouse's events, which turn the use of the window to mouse: the setting fixes it to touch (K0113).
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let (_, id, text) = super::scenarios::text_paragraph(&mut s, 40);
    // Two characters selected (the shift keys widen from the caret: left twice from offset 10).
    s.click_text(FlowPos::new(id, 10));
    s.update(|e, _, cx| { e.set_caret(FlowPos::new(id, 10), false, cx); e.set_caret(FlowPos::new(id, 14), true, cx); });
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles().len());
    assert_eq!(handles, 2, "a selected range has a knob at each end");
    let (knob_end, before) = s.with(|e, _| {
        let h = e.touch_selection_handles();
        (h.iter().find(|h| !h.is_start).map(|h| h.knob).expect("the end's knob"), e.ordered_selection().expect("a selection"))
    });
    let top = scrolled(&mut s);
    // The end's knob dragged to the right (about 60 px): the end moves on, the start stays, nothing scrolls.
    drag(&mut s, knob_end, 60.0, 0.0);
    let after = s.with(|e, _| e.ordered_selection().expect("a selection"));
    assert_eq!(after.0, before.0, "the start stays");
    assert!(after.1.offset > before.1.offset, "the end moved on ({:?} -> {:?}, paragraph of {} characters)", before.1, after.1, text.chars().count());
    assert_eq!(scrolled(&mut s), top, "and the page did not scroll");
    // The start's knob dragged to the left: the start moves back, the end stays.
    let (knob_start, before) = s.with(|e, _| {
        let h = e.touch_selection_handles();
        (h.iter().find(|h| h.is_start).map(|h| h.knob).expect("the start's knob"), e.ordered_selection().expect("a selection"))
    });
    drag(&mut s, knob_start, -40.0, 0.0);
    let after = s.with(|e, _| e.ordered_selection().expect("a selection"));
    assert_eq!(after.1, before.1, "the end stays");
    assert!(after.0.offset < before.0.offset, "the start moved back ({:?} -> {:?})", before.0, after.0);
}

/// The middle of the line of `pos`, in window pixels.
fn text_point(s: &mut Scenario, pos: FlowPos) -> Point<Pixels> {
    s.with(|e, _| {
        let lines = e.flow_lines_arc();
        let (page, x, top, height) = e.caret_box(&lines, pos).expect("the position is laid out");
        let (origin, k) = e.page_origin_pane(page, false).expect("the page is laid out");
        point(origin.x + px(x * k + 0.5), origin.y + px((top + height / 2.0) * k))
    })
}

fn tap(s: &mut Scenario, at: Point<Pixels>) {
    s.dispatch(vec![touch(TouchPhase::Started, at)]);
    s.advance_ms(40);
    s.dispatch(vec![touch(TouchPhase::Ended, at)]);
    s.advance_ms(60);
}

fn touch_document() -> (Scenario, u32, String) {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let (_, id, text) = super::scenarios::text_paragraph(&mut s, 40);
    (s, id, text)
}

/// K0116 (B03 of `issue-330-web-one-finger-scroll.md`): the handles are as an iOS text area has them: a bar along the line at each end of the range, the start's knob above its bar and the
/// end's below its bar; the finger's reach of a knob is 44 points across.
fn k0116_handle_shape() {
    let (mut s, id, _) = touch_document();
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 10), false, cx);
        e.set_caret(FlowPos::new(id, 14), true, cx);
    });
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles());
    assert_eq!(handles.len(), 2);
    let (start, end) = (handles.iter().find(|h| h.is_start).unwrap(), handles.iter().find(|h| !h.is_start).unwrap());
    assert!(f32::from(start.knob.y) < f32::from(start.line.y), "the start's knob is above its line");
    assert!(f32::from(end.knob.y) > f32::from(end.line.y), "the end's knob is below its line");
    assert!((f32::from(start.knob.x) - f32::from(start.line.x)).abs() < 1.0 && (f32::from(end.knob.x) - f32::from(end.line.x)).abs() < 1.0, "a knob is on its bar's line");
    // The reach is 44 across: a finger 20 px beside the end's knob takes it, 30 px beside does not.
    let near = point(end.knob.x + px(20.0), end.knob.y);
    let far = point(end.knob.x + px(30.0), end.knob.y);
    assert!(s.update(|e, _, _| e.touch_grab_selection_handle(near, 22.0)).is_some(), "20 px from the knob takes it");
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 10), false, cx);
        e.set_caret(FlowPos::new(id, 14), true, cx);
    });
    assert!(s.update(|e, _, _| e.touch_grab_selection_handle(far, 22.0)).is_none(), "30 px from the knob does not");
}

/// K0116 (B03): a double tap selects the word under the finger and its handles appear.
fn k0116_double_tap() {
    let (mut s, id, _) = touch_document();
    let at = text_point(&mut s, FlowPos::new(id, 12));
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 0, "no handles with nothing selected");
    tap(&mut s, at);
    tap(&mut s, at);
    s.settle();
    let (a, b) = s.with(|e, _| e.ordered_selection()).expect("a word is selected");
    assert!(a != b && a.offset <= 12 && 12 <= b.offset, "the word at the finger is selected ({a:?} {b:?})");
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 2, "its handles are shown");
}

/// K0116 (B03; board d-330-longpress A): a long press with nothing selected selects the word under the finger and opens the menu, as a right click does.
fn k0116_long_press() {
    let (mut s, id, _) = touch_document();
    let at = text_point(&mut s, FlowPos::new(id, 12));
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.dispatch(vec![touch(TouchPhase::Started, at)]);
    for _ in 0..60 {
        s.advance_ms(10);
    }
    let (a, b) = s.with(|e, _| e.ordered_selection()).expect("a word is selected");
    assert!(a != b && a.offset <= 12 && 12 <= b.offset, "the word under the finger is selected ({a:?} {b:?})");
    assert!(s.with(|e, _| e.link_popup.is_some()), "the menu is open");
    s.dispatch(vec![touch(TouchPhase::Ended, at)]);
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 2, "and the handles are shown");
}
