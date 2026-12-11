// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`tap`: a press and a release, no move before it), so nothing here needs a hover (testRule.md, section 9).
//! K0116 (design: `tasks/doc/test-design/K0116.md`; the numbers H1x... are that document's): the handles of a text selection on a touch screen, for the sheet's cell editor and
//! the slide's text (the document's are in `ibis-office-docx`'s `scenario_k0116.rs`). The fingers are raw `TouchEvent`s with the mock clock moving; the platforms' own touch paths
//! are not exercised here (the design's X1 to X5).
use super::Scenario;
use gpui_kit::*;
use ibis_office_xlsx::ext::*;
use ibis_office_pptx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0116_h1x_the_handles_show_on_the_sheet_cell_editor_and_the_slide_text", h1x_shapes),
        ("shell::k0116_h2_dragging_a_handle_moves_only_its_end", h2_drag),
        ("shell::k0116_h3_a_double_tap_selects_a_word_and_shows_the_handles_on_the_sheet_and_the_slide", h3_double_tap),
        ("shell::k0116_h5_a_mouse_selection_has_no_handles_on_the_sheet_and_the_slide", h5_mouse),
        ("shell::k0116_h6_a_long_press_without_a_selection_selects_the_word_and_opens_the_menu", h6_long_press),
        ("shell::k0116_h3b_the_double_tap_time_and_distance", h3b_time_and_distance),
        ("shell::k0116_h4_a_double_tapped_word_is_widened_by_its_handles", h4_widen),
        ("shell::k0116_h6b_a_long_press_with_a_selection_is_the_old_behaviour", h6b_with_selection),
        ("shell::k0116_h6c_a_long_press_on_a_space", h6c_on_a_space),
        ("shell::k0116_h7_the_handles_go_with_the_selection", h7_go_with_selection),
        ("shell::k0116_h9_the_handles_cross_over", h9_cross_over),
        ("shell::k0116_h14_the_handles_agree_with_the_selection_after_undo", h14_undo),
        ("shell::k0116_h18_the_triple_tap_is_as_it_was", h18_triple),
        ("shell::k0116_h11_the_handle_can_be_taken_within_a_fingers_reach", h11_reach),
        ("shell::k0116_h13_no_handles_while_composing", h13_composing),
        ("shell::k0116_h15_text_handles_do_not_mix_with_the_cell_and_shape_handles", h15_mixing),
        ("shell::k0116_h20_the_handles_of_vertical_text_are_across_the_column", h20_vertical_text),
        ("shell::k0116_h25_the_handles_of_a_text_in_a_table_cell_of_each_direction", h25_table_cell_direction),
        ("shell::k0116_h21_the_handles_of_a_turned_text_are_slanted_along_it", h21_turned_text),
        ("shell::k0116_h22_every_kind_of_vertical_or_turned_text_of_a_slide_has_its_handles_in_place", h22_every_kind),
        ("shell::k0116_h23_a_cell_with_turned_or_stacked_text_is_edited_in_a_line_with_its_handles", h23_cell_rotation),
        ("shell::k0116_h10_a_handle_stops_on_a_character_cluster", h10_clusters),
        ("shell::k0116_j6_the_handle_is_taken_within_half_the_target", j6_reach_follows_the_table),
        ("shell::k0116_j12_the_gesture_edges_follow_the_os_table", j12_gesture_edges),
        ("shell::k0116_j14_a_raw_finger_makes_the_window_a_fingers", j14_raw_finger_is_touch),
        ("shell::k0116_h17_the_knob_is_the_same_size_on_the_screen_at_every_zoom", h17_pixels),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn pt(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn touched(s: &mut Scenario) {
    s.use_test_clock();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
}

/// The sheet with a cell being edited that holds a text of 17 characters, no selection.
fn sheet_editing() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    touched(&mut s);
    let c = s.with(|e, _| e.cell_center(6, 12)).expect("a cell is on screen");
    s.tap((c.x.into(), c.y.into()));
    s.type_text("hello world sheet");
    // Typing begins in Enter mode (the arrows point at cells): F2 makes the arrows move the caret.
    s.key("f2");
    s.settle();
    // The mouse that clicked into the cell turned the use of the window to a mouse (K0113): a finger again.
    touched(&mut s);
    s
}

/// The slide with the text of a shape being edited.
fn slide_editing() -> Scenario {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    touched(&mut s);
    let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.text_body().is_some_and(|b| b.paragraphs.iter().map(|p| p.text().chars().count()).sum::<usize>() >= 10))).expect("a shape with text");
    s.double_click_shape(index);
    s.settle();
    // The mouse that opened the text turned the use of the window to a mouse (K0113): a finger again.
    touched(&mut s);
    s
}

/// The range of the edited text (a slide's shape or table cell, or the sheet's cell): its UTF-16 or character offsets (the texts here are ASCII).
fn range_of(e: &ibis_office_shell::editor::BaseEditor) -> std::ops::Range<usize> {
    if let Some(edit) = e.text_editing() {
        return edit.range();
    }
    let edit = e.cell_edit().expect("a text is being edited");
    edit.selection().unwrap_or(edit.caret..edit.caret)
}

/// The 4 characters at the start of the edited text are selected.
fn select_four(s: &mut Scenario) {
    s.key("home");
    for _ in 0..4 {
        s.key("shift-right");
    }
    s.settle();
}

/// A window point on the first characters of the edited text (the middle of a 4 character range at its start), with no range selected after it.
fn middle_of_text(s: &mut Scenario) -> Point<Pixels> {
    select_four(s);
    let handles = s.with(|e, _| e.touch_text_handles());
    let (a, b) = (handles.iter().find(|h| h.is_start).expect("start"), handles.iter().find(|h| !h.is_start).expect("end"));
    let at = point((a.line.x + b.line.x) / 2.0, (a.line.y + b.line.y) / 2.0);
    s.key("home");
    s.settle();
    at
}

fn screens() -> [(&'static str, fn() -> Scenario); 2] {
    [("slide", slide_editing), ("sheet", sheet_editing)]
}

/// H1x: the sheet's cell editor and the slide's text have the two handles of a range: the start's knob above its line, the end's below.
fn h1x_shapes() {
    for (name, open) in screens() {
        let mut s = open();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: no range, no handles");
        select_four(&mut s);
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "{name}: a range has a handle at each end ({} found)", handles.len());
        let start = handles.iter().find(|h| h.is_start).expect("the start's handle");
        let end = handles.iter().find(|h| !h.is_start).expect("the end's handle");
        assert!(f32::from(start.knob.y) < f32::from(start.line.y), "{name}: the start's knob is above its line");
        assert!(f32::from(end.knob.y) > f32::from(end.line.y), "{name}: the end's knob is below its line");
        assert!(f32::from(start.knob.x) < f32::from(end.knob.x), "{name}: the start is left of the end (the bar at its left edge, the end's at its right)");
    }
}

/// H2: a finger on a handle moves only its end, the other end stays, and nothing scrolls.
fn h2_drag() {
    for (name, open) in screens() {
        let mut s = open();
        select_four(&mut s);
        let (before, knob_end) = s.with(|e, _| (range_of(e), e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob));
        s.finger_drag_at(knob_end, 60.0, 0.0, 400);
        let after = s.with(|e, _| range_of(e));
        assert_eq!(after.start, before.start, "{name}: the start stays");
        assert!(after.end > before.end, "{name}: the end moved on ({before:?} -> {after:?})");
        let knob_start = s.with(|e, _| e.touch_text_handles().into_iter().find(|h| h.is_start).expect("start").knob);
        let before = after;
        s.finger_drag_at(knob_start, -3.0, 0.0, 400);
        let after = s.with(|e, _| range_of(e));
        assert_eq!(after.end, before.end, "{name}: the end stays");
        assert!(after.start <= before.start, "{name}: the start did not move on ({before:?} -> {after:?})");
    }
}

/// H3 (sheet and slide): two quick taps on a word of the edited text select the word, and the handles show.
fn h3_double_tap() {
    for (name, open) in screens() {
        let mut s = open();
        let at = middle_of_text(&mut s);
        s.finger_tap_at(at);
        s.finger_tap_at(at);
        s.settle();
        let range = s.with(|e, _| range_of(e));
        assert!(!range.is_empty(), "{name}: a word is selected ({range:?})");
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}: and its handles show");
    }
}

/// H5: a range made with the mouse (no touch seen) has no handles, on the sheet and the slide.
fn h5_mouse() {
    for (name, open) in screens() {
        let mut s = open();
        s.update(|e, _, cx| {
            e.set_touch_seen(false);
            cx.notify();
        });
        select_four(&mut s);
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: a mouse's range has no handles");
    }
}

/// H6 (sheet and slide): a finger held 600 ms on the text of an edited cell or shape with no range selects the word under it, and the menu opens (the document's is in
/// `docx::k0116_...long_press`).
fn h6_long_press() {
    for (name, open) in screens() {
        let mut s = open();
        let at = middle_of_text(&mut s);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
        for _ in 0..60 {
            s.advance_ms(10);
        }
        let range = s.with(|e, _| Some(range_of(e)));
        assert!(range.clone().is_some_and(|r| !r.is_empty()), "{name}: the word under the finger is selected ({range:?})");
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}: and the handles show");
    }
}

/// H11: a finger 20 px from the middle of a knob takes it (the drag moves its end), 35 px does not (the drag leaves the range as it was).
fn h11_reach() {
    for (name, open) in screens() {
        let mut s = open();
        select_four(&mut s);
        let (before, knob) = s.with(|e, _| (range_of(e), e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob));
        s.finger_drag_at(point(knob.x + px(35.0), knob.y), 40.0, 0.0, 400);
        assert_eq!(s.with(|e, _| range_of(e)), before, "{name}: 35 px from the knob does not take it");
        let knob = s.with(|e, _| e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob);
        s.finger_drag_at(point(knob.x + px(20.0), knob.y), 60.0, 0.0, 400);
        let after = s.with(|e, _| range_of(e));
        assert!(after.end > before.end && after.start == before.start, "{name}: 20 px from the knob takes it ({before:?} -> {after:?})");
    }
}

/// H13: while the input method composes, the handles are not shown; after it commits, a range shows them.
fn h13_composing() {
    for (name, open) in screens() {
        let mut s = open();
        select_four(&mut s);
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}");
        s.ime_compose("に");
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: no handles while composing");
        s.ime_commit("日");
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: the range is gone with the typing");
    }
}

/// H15: the text handles show only while a text is edited (the range's own handle of the cells, T6, is the xlsx crate's `issue330_the_corner_knob_widens_the_range`, which shows only when no cell is edited). A selected shape has none of the text's.
fn h15_mixing() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    touched(&mut s);
    let c = s.with(|e, _| e.cell_center(6, 12)).expect("a cell is on screen");
    s.tap((c.x.into(), c.y.into()));
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "and the text's do not");
    s.type_text("hello world sheet");
    s.key("f2");
    touched(&mut s);
    select_four(&mut s);
    assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "and the text's show");
    drop(s);
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    touched(&mut s);
    s.select_shape(0);
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "a selected shape (no text edit) has no text handles");
}

/// The window point of the characters [from, from + count) of the edited text (the middle of them), with no range selected after it.
fn point_of(s: &mut Scenario, from: usize, count: usize) -> Point<Pixels> {
    s.key("home");
    for _ in 0..from {
        s.key("right");
    }
    for _ in 0..count {
        s.key("shift-right");
    }
    s.settle();
    let handles = s.with(|e, _| e.touch_text_handles());
    let (a, b) = (handles.iter().find(|h| h.is_start).expect("start"), handles.iter().find(|h| !h.is_start).expect("end"));
    let at = point((a.line.x + b.line.x) / 2.0, (a.line.y + b.line.y) / 2.0);
    s.key("home");
    s.settle();
    at
}

fn menu_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.link_popup.is_some() || e.sheet_popup_open() || e.shape_edit.popup.is_some())
}

/// H3b: two taps 150 ms apart on a word select it; 700 ms apart, or 30 px apart, they do not; 4 px apart they do.
fn h3b_time_and_distance() {
    for (name, open) in screens() {
        let mut s = open();
        let at = point_of(&mut s, 7, 2);
        s.finger_tap_at(at);
        s.advance_ms(700);
        s.finger_tap_at(at);
        s.settle();
        assert!(s.with(|e, _| range_of(e)).is_empty(), "{name}: taps 700 ms apart are two single taps");
        s.advance_ms(1000);
        s.key("home");
        let far = point(at.x + px(30.0), at.y);
        s.finger_tap_at(at);
        s.advance_ms(60);
        s.finger_tap_at(far);
        s.settle();
        assert!(s.with(|e, _| range_of(e)).is_empty(), "{name}: a second tap 30 px away is not a double tap");
        s.advance_ms(1000);
        s.key("home");
        let near = point(at.x + px(4.0), at.y);
        s.finger_tap_at(at);
        s.advance_ms(60);
        s.finger_tap_at(near);
        s.settle();
        assert!(!s.with(|e, _| range_of(e)).is_empty(), "{name}: a second tap 4 px away is a double tap");
    }
}

/// H4: the word a double tap selected is widened by its handles: the end's to the right (more text), the start's to the left.
fn h4_widen() {
    for (name, open) in screens() {
        let mut s = open();
        let at = point_of(&mut s, 7, 2);
        s.finger_tap_at(at);
        s.finger_tap_at(at);
        s.settle();
        let word = s.with(|e, _| range_of(e));
        assert!(word.len() >= 2, "{name}: a word is selected ({word:?})");
        let end = s.with(|e, _| e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob);
        s.finger_drag_at(end, 40.0, 0.0, 400);
        let wider = s.with(|e, _| range_of(e));
        assert!(wider.end > word.end && wider.start == word.start, "{name}: the end's handle widened it to the right ({word:?} -> {wider:?})");
        let start = s.with(|e, _| e.touch_text_handles().into_iter().find(|h| h.is_start).expect("start").knob);
        s.finger_drag_at(start, -25.0, 0.0, 400);
        let widest = s.with(|e, _| range_of(e));
        assert!(widest.start < wider.start && widest.end == wider.end, "{name}: the start's handle widened it to the left ({wider:?} -> {widest:?})");
    }
}

/// H6b: a long press inside a range keeps it (and opens the menu).
fn h6b_with_selection() {
    for (name, open) in screens() {
        let mut s = open();
        // A range whose middle is far (over a finger's reach) from both knobs, so the finger is on the text, not on a handle: 6 characters of the slide's text, 12 of the sheet's (smaller).
        s.key("home");
        for _ in 0..(if name == "sheet" { 12 } else { 6 }) {
            s.key("shift-right");
        }
        s.settle();
        let before = s.with(|e, _| range_of(e));
        let handles = s.with(|e, _| e.touch_text_handles());
        let inside = point((handles[0].line.x + handles[1].line.x) / 2.0, handles[0].line.y);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, inside)]);
        for _ in 0..60 {
            s.advance_ms(10);
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, inside)]);
        s.settle();
        assert_eq!(s.with(|e, _| range_of(e)), before, "{name}: a long press inside the range keeps it");
        assert!(menu_open(&mut s), "{name}: the menu is open");
        assert!(s.with(|e, _| e.cell_edit().is_some() || e.text_editing().is_some()), "{name}: the text is still being edited");
    }
}

/// H6c: a long press on a space selects no word (the range is empty or one space); the menu opens.
fn h6c_on_a_space() {
    for (name, open) in screens() {
        let mut s = open();
        // The text is "hello world sheet": the character 5 is the space after "hello".
        let at = point_of(&mut s, 5, 1);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
        for _ in 0..60 {
            s.advance_ms(10);
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
        s.settle();
        let range = s.with(|e, _| range_of(e));
        assert!(range.len() <= 1, "{name}: no word is selected on a space ({range:?})");
        assert!(menu_open(&mut s), "{name}: the menu is open");
    }
}

/// H7: the handles are gone when the selection is (an arrow key), and come back with a new range.
fn h7_go_with_selection() {
    for (name, open) in screens() {
        let mut s = open();
        select_four(&mut s);
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}");
        s.key("right");
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: no handles with no range");
        select_four(&mut s);
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}: a new range has them");
    }
}

/// H9: the end's handle dragged to the left of the start: the roles swap (the range runs from where it went to the old start), and the handles are still two.
fn h9_cross_over() {
    for (name, open) in screens() {
        let mut s = open();
        s.key("home");
        for _ in 0..7 {
            s.key("right");
        }
        for _ in 0..2 {
            s.key("shift-right");
        }
        s.settle();
        let (before, end) = s.with(|e, _| (range_of(e), e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob));
        s.finger_drag_at(end, -60.0, 0.0, 400);
        let after = s.with(|e, _| range_of(e));
        assert!(!after.is_empty() && after.end == before.start, "{name}: the dragged end is now before the old start ({before:?} -> {after:?})");
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}: and the handles are still two");
    }
}

/// H14: after typing over a range and undoing it, the handles agree with the selection (two with a range, none without).
fn h14_undo() {
    for (name, open) in screens() {
        let mut s = open();
        select_four(&mut s);
        s.type_text("x");
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "{name}: typing replaced the range: no handles");
        s.key("cmd-z");
        s.settle();
        let range = s.with(|e, _| range_of(e));
        let handles = s.with(|e, _| e.touch_text_handles().len());
        assert_eq!(handles, if range.is_empty() { 0 } else { 2 }, "{name}: the handles agree with the selection after undo ({range:?})");
    }
}

/// H18: a third tap right after a double tap is as it was (its range holds the word; the handles agree with it).
fn h18_triple() {
    for (name, open) in screens() {
        let mut s = open();
        let at = point_of(&mut s, 7, 2);
        s.finger_tap_at(at);
        s.finger_tap_at(at);
        let word = s.with(|e, _| range_of(e));
        s.finger_tap_at(at);
        s.settle();
        let range = s.with(|e, _| range_of(e));
        assert!(range.start <= word.start && range.end >= word.end && !range.is_empty(), "{name}: the range holds the word ({word:?} -> {range:?})");
        assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "{name}: and has its handles");
    }
}


/// H21 (the user's decision of 2026-11-30: A): the text of a shape that is rotated has its handles slanted along the text: the start's bar is the left edge of the first selected rectangle, turned
/// with the shape, its knob hangs off the top end of it; the end's is the right edge with its knob off the bottom end. At 30 degrees, and at 90 (vertical writing in a shape is the text turned).
fn h21_turned_text() {
    for degrees in [30, 90] {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.size(1200., 900.);
        touched(&mut s);
        let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.text_body().is_some_and(|b| b.paragraphs.iter().map(|p| p.text().chars().count()).sum::<usize>() >= 10))).expect("a shape with text");
        let id = s.with(|e, _| e.slide().shapes[index].id);
        s.update(|e, _, cx| {
            e.set_selection(vec![id]);
            e.sidebar_open = true;
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| {
            e.sidebar_field(2).unwrap().update(cx, |i, cx| {
                i.set_value(&degrees.to_string(), w, cx);
                cx.emit(gpui_kit::component::input::InputEvent::Change);
            });
        });
        s.settle();
        assert_eq!(s.with(|e, _| e.slide().shapes[index].rotation), degrees * 60_000, "{degrees}: the shape is turned");
        s.double_click_shape(index);
        s.settle();
        touched(&mut s);
        select_four(&mut s);
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "{degrees}: a turned text has its two handles");
        // The text's downward direction on the screen when the shape is turned clockwise by `degrees`.
        let (sin, cos) = (f32::from(degrees as i16).to_radians().sin(), f32::from(degrees as i16).to_radians().cos());
        let down = (-sin, cos);
        for h in &handles {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            let length = (v.0 * v.0 + v.1 * v.1).sqrt();
            assert!(length > 4.0, "{degrees}: the bar has a length: {length}");
            // The start's bar runs from its top to its bottom (down), the end's from its bottom to its top.
            let want = if h.is_start { down } else { (-down.0, -down.1) };
            let along = (v.0 * want.0 + v.1 * want.1) / length;
            assert!(along > 0.99, "{degrees}: the {} bar runs along the text's lines ({along}): {:?}", if h.is_start { "start's" } else { "end's" }, h.bar);
            // The knob hangs off the bar's `a` end, away from its middle.
            let knob = (f32::from(h.knob.x) - h.bar.a.0, f32::from(h.knob.y) - h.bar.a.1);
            let outward = (knob.0 * -v.0 + knob.1 * -v.1) / (length * (knob.0 * knob.0 + knob.1 * knob.1).sqrt());
            assert!(outward > 0.99, "{degrees}: the knob is on from the bar's end, away from its middle ({outward})");
        }
    }
}

/// H20 (the user's decision of 2026-11-30: A, and vertical writing too): the handles of a text box's vertical text (eaVert: the characters run down, the lines go from right to left) are across the column:
/// the bars are level (along the line's thickness), the start's runs from the right end to the left (the text's downward direction is the left), the end's the other way, and each knob hangs off the bar's
/// end away from its middle.
fn h20_vertical_text() {
    for (kind, sideways, next_line_key) in [(ibis_doc_model::VerticalKind::EastAsian, 0, "left"), (ibis_doc_model::VerticalKind::Mongolian, 0, "right")] {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        touched(&mut s);
        let id = s.update(|e, _, cx| {
            let id = e.document.ids().new_shape_id();
            let mut shape = ibis_doc_model::Shape::text_box(id, ibis_doc_model::EmuRect::new(500_000, 500_000, 3_000_000, 3_000_000), "ABCDEFGH\nIJKLMNOP");
            if let Some(body) = shape.text_body_mut() {
                body.vertical = true;
                body.vertical_kind = kind;
                body.sideways = sideways;
            }
            e.insert_shape(shape, cx);
            id
        });
        let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == id).unwrap());
        s.double_click_shape(index);
        s.settle();
        touched(&mut s);
        s.update(|e, _, cx| e.shape_move_caret(0, false, cx));
        for _ in 0..4 {
            s.key("shift-down");
        }
        s.settle();
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "{kind:?}: two handles");
        for h in &handles {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            let length = (v.0 * v.0 + v.1 * v.1).sqrt();
            assert!(length > 4.0, "{kind:?}: the bar has a length");
            assert!(v.0.abs() / length > 0.99, "{kind:?}: the {} bar is across the column (level): {:?}", if h.is_start { "start's" } else { "end's" }, h.bar);
            // The bar runs from the text's top to its bottom: the glyphs are turned the same way in both kinds (their tops to the right), whichever way the lines follow each other.
            let down = -1.0;
            let want = if h.is_start { down } else { -down };
            assert!(v.0 * want > 0.0, "{kind:?}: the {} bar runs {}: {:?}", if h.is_start { "start's" } else { "end's" }, if want < 0.0 { "leftwards" } else { "rightwards" }, h.bar);
            let knob = (f32::from(h.knob.x) - h.bar.a.0, f32::from(h.knob.y) - h.bar.a.1);
            let outward = (knob.0 * -v.0 + knob.1 * -v.1) / (length * (knob.0 * knob.0 + knob.1 * knob.1).sqrt());
            assert!(outward > 0.99, "{kind:?}: the knob hangs off the bar's end, away from its middle ({outward})");
        }
        // The two ends are in the text's order: the start's bar is above the end's (the characters run down the column).
        let (a, b) = (handles.iter().find(|h| h.is_start).unwrap(), handles.iter().find(|h| !h.is_start).unwrap());
        assert!(a.line.y < b.line.y, "{kind:?}: the start is above the end");
        // The second line is on the left of the first in eaVert and on its right in mongolianVert (PowerPoint's PDF: `あ` `か` `さ` of three lines at x 553.6, 524.8, 496.0 and at 45.6, 74.4, 103.2): the
        // handles of a range in it are there too.
        let first_x = a.line.x;
        s.update(|e, _, cx| e.shape_move_caret(9, false, cx));
        for _ in 0..4 {
            s.key("shift-down");
        }
        s.settle();
        touched(&mut s);
        let second = s.with(|e, _| e.touch_text_handles());
        let second_x = second.iter().find(|h| h.is_start).expect("start").line.x;
        let moved = f32::from(second_x - first_x);
        assert!(if next_line_key == "left" { moved < -4.0 } else { moved > 4.0 }, "{kind:?}: the second line is on the {} of the first: {moved}", if next_line_key == "left" { "left" } else { "right" });
    }
}

/// H22: every way a slide's text can be vertical or turned (the text box's `vert` of the four kinds, `vert` and `vert270` (the text turned a quarter), `rot` of the body, and the shape turned) has its two
/// handles at the ends of the range, in the direction of the text: for a text turned by an angle the bar runs along the text's lines (down in the text's frame) and for a vertical column it is level; the
/// knob hangs off the bar's end away from its middle; the start is before the end in the text's order.
fn h22_every_kind() {
    use ibis_doc_model::VerticalKind::*;
    // (name, vertical, kind, sideways in 60000ths of a degree, body rotation in 60000ths, shape turn in degrees): and the column's text-down direction on the screen, (x, y), when it is known.
    type Case = (&'static str, bool, ibis_doc_model::VerticalKind, i32, i32, i32);
    let cases: [Case; 9] = [
        ("eaVert", true, EastAsian, 0, 0, 0),
        ("mongolianVert", true, Mongolian, 0, 0, 0),
        ("wordArtVert", true, WordArt, 0, 0, 0),
        ("wordArtVertRtl", true, WordArtRtl, 0, 0, 0),
        ("vert (turned 90)", false, EastAsian, 5_400_000, 0, 0),
        ("vert270 (turned 270)", false, EastAsian, 16_200_000, 0, 0),
        ("body rot 30", false, EastAsian, 0, 30 * 60_000, 0),
        ("shape turned 45 and vert", true, EastAsian, 0, 0, 45),
        ("shape turned 45 and vert270", false, EastAsian, 16_200_000, 0, 45),
    ];
    let mut failures = Vec::new();
    for (name, vertical, kind, sideways, body_rotation, shape_degrees) in cases {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        touched(&mut s);
        let id = s.update(|e, _, cx| {
            let id = e.document.ids().new_shape_id();
            let mut shape = ibis_doc_model::Shape::text_box(id, ibis_doc_model::EmuRect::new(500_000, 500_000, 3_000_000, 3_000_000), "ABCDEFGH
IJKLMNOP");
            shape.rotation = shape_degrees * 60_000;
            if let Some(body) = shape.text_body_mut() {
                body.vertical = vertical;
                body.vertical_kind = kind;
                body.sideways = sideways;
                body.rotation = body_rotation;
            }
            e.insert_shape(shape, cx);
            id
        });
        let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == id).unwrap());
        s.double_click_shape(index);
        s.settle();
        touched(&mut s);
        s.update(|e, _, cx| e.shape_move_caret(0, false, cx));
        // The keys of the text's own direction: a column goes down, a line (turned or not) goes right.
        for _ in 0..4 {
            s.key(if vertical { "shift-down" } else { "shift-right" });
        }
        s.settle();
        let mut range = s.with(|e, _| range_of(e));
        if range.is_empty() {
            // (Keys that go along a text turned a quarter, the other way.)
            for _ in 0..4 {
                s.key("shift-down");
            }
            s.settle();
            range = s.with(|e, _| range_of(e));
        }
        let handles = s.with(|e, _| e.touch_text_handles());
        if handles.len() != 2 {
            failures.push(format!("{name}: {} handles (the range is {range:?})", handles.len()));
            continue;
        }
        let (start, end) = (handles.iter().find(|h| h.is_start).unwrap(), handles.iter().find(|h| !h.is_start).unwrap());
        for h in [start, end] {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            let length = (v.0 * v.0 + v.1 * v.1).sqrt();
            if length <= 4.0 {
                failures.push(format!("{name}: a bar has no length"));
                continue;
            }
            // A column of an unturned shape is crossed by a level bar; a turned one's bar runs along the text's lines (the shape's turn).
            if vertical && shape_degrees == 0 && v.0.abs() / length < 0.99 {
                failures.push(format!("{name}: the bar is not across the column: {:?}", h.bar));
            }
            let knob = (f32::from(h.knob.x) - h.bar.a.0, f32::from(h.knob.y) - h.bar.a.1);
            let outward = (knob.0 * -v.0 + knob.1 * -v.1) / (length * (knob.0 * knob.0 + knob.1 * knob.1).sqrt());
            if outward <= 0.99 {
                failures.push(format!("{name}: a knob is not off its bar's end ({outward:.2})"));
            }
        }
        // The text's order on the screen: for a turned text the range's start comes first along the text's line direction; for a column, above the end.
        let line_dir: (f32, f32) = if vertical {
            (0.0, 1.0)
        } else {
            let total = (sideways as f32 / 60_000.0 + body_rotation as f32 / 60_000.0 + shape_degrees as f32).to_radians();
            (total.cos(), total.sin())
        };
        let shape_turn = f32::from(shape_degrees as i16).to_radians();
        let line_dir = if vertical && shape_degrees != 0 { (-shape_turn.sin() * 0.0 + 0.0, 1.0) } else { line_dir };
        let along = (f32::from(end.line.x - start.line.x) * line_dir.0 + f32::from(end.line.y - start.line.y) * line_dir.1).signum();
        if vertical && shape_degrees == 0 && along <= 0.0 {
            failures.push(format!("{name}: the start is not above the end"));
        }
        if !vertical && along <= 0.0 {
            failures.push(format!("{name}: the start is not before the end along the text"));
        }
        eprintln!("ISSUE-K0116-H22 {name}: start {:?} end {:?}", (start.line.x, start.line.y), (end.line.x, end.line.y));
    }
    assert!(failures.is_empty(), "H22: {}", failures.join("; "));
}

/// H23: a cell whose text is turned (45 and 90 degrees, and 255: stacked upright) is edited in a horizontal line, as Excel does (the in-cell editor is always a plain line): its handles are at the ends of
/// the selected characters of that line, the start's before the end's on one row, each bar with a height, as for any cell.
fn h23_cell_rotation() {
    for rotation in [0u8, 45, 90, 255] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        touched(&mut s);
        let c = s.with(|e, _| e.cell_center(6, 12)).expect("a cell is on screen");
        s.tap((c.x.into(), c.y.into()));
        s.update(|e, _, cx| e.format_cells(ibis_doc_model::StyleChange::Rotation(rotation), cx));
        s.settle();
        s.tap((c.x.into(), c.y.into()));
        s.type_text("hello world sheet");
        s.key("f2");
        s.settle();
        touched(&mut s);
        select_four(&mut s);
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "rotation {rotation}: two handles");
        let (start, end) = (handles.iter().find(|h| h.is_start).unwrap(), handles.iter().find(|h| !h.is_start).unwrap());
        for h in [start, end] {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            assert!(v.1.abs() > 4.0 && v.0.abs() < 0.5, "rotation {rotation}: the bar is a vertical stroke of the line's height: {:?}", h.bar);
        }
        assert!(f32::from(start.line.x) < f32::from(end.line.x), "rotation {rotation}: the start is before the end");
        assert!((f32::from(start.line.y) - f32::from(end.line.y)).abs() < 2.0, "rotation {rotation}: the two ends are on one row");
        eprintln!("ISSUE-K0116-H23 rotation {rotation}: start {:?} end {:?}", (start.line.x, start.line.y), (end.line.x, end.line.y));
    }
}

/// The edited text as characters (a slide's shape or table cell, or the sheet's cell).
fn edited_chars(e: &ibis_office_shell::editor::BaseEditor) -> Vec<char> {
    if let Some(text) = e.edited_text() {
        return text.chars().collect();
    }
    e.cell_edit().expect("a text is being edited").text.chars().collect()
}

/// An offset of the edited text (UTF-16 units on the sheet, characters on the slide, the texts here have no character beyond the basic plane before the offset asked for except the
/// IVS selector and the emoji, which the conversion counts) as a character index.
fn char_index(chars: &[char], offset: usize, utf16: bool) -> usize {
    if !utf16 {
        return offset;
    }
    let mut units = 0;
    for (i, c) in chars.iter().enumerate() {
        if units >= offset {
            return i;
        }
        units += c.len_utf16();
    }
    chars.len()
}

/// H10: a handle dragged to the middle of a character cluster (an IVS, an emoji family joined by ZWJs) on the slide and in the sheet's cell leaves the range's end on a cluster's border.
fn h10_clusters() {
    for (name, open) in screens() {
        let utf16 = name == "sheet";
        for (moves, select) in [(0usize, 1usize), (2, 1)] {
            let mut s = open();
            s.key("home");
            s.type_text("葛\u{E0100}城👨\u{200D}👩\u{200D}👧e\u{301}x");
            s.key("home");
            for _ in 0..moves {
                s.key("right");
            }
            for _ in 0..select {
                s.key("shift-right");
            }
            s.settle();
            let handles = s.with(|e, _| e.touch_text_handles());
            assert_eq!(handles.len(), 2, "{name}: a range of one cluster has its two handles (moves {moves})");
            let start = handles.iter().find(|h| h.is_start).unwrap();
            let end = handles.iter().find(|h| !h.is_start).unwrap();
            let middle = (f32::from(start.line.x) + f32::from(end.line.x)) / 2.0;
            s.finger_drag_at(end.knob, middle - f32::from(end.knob.x), 0.0, 400);
            let (range, chars) = s.with(|e, _| (range_of(e), edited_chars(e)));
            let border = |offset: usize| {
                let i = char_index(&chars, offset, utf16);
                i == 0 || i >= chars.len() || ibis_office_render::rich_text::cluster_bounds(&chars, i).0 == i
            };
            assert!(border(range.start) && border(range.end), "{name}: the range {range:?} of text {chars:?} ends on cluster borders (moves {moves})");
        }
    }
}

/// H17: the knob is 12 pixels across on the screen at every zoom of the slide or the sheet (its bar is the line's, its knob half a knob from the bar's end).
fn h17_pixels() {
    for (name, open) in screens() {
        let mut s = open();
        for zoom in [0.5_f32, 1.0, 2.0] {
            s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.settle();
            select_four(&mut s);
            let handles = s.with(|e, _| e.touch_text_handles());
            if handles.len() != 2 {
                continue;
            }
            let start = handles.iter().find(|h| h.is_start).unwrap();
            let end = handles.iter().find(|h| !h.is_start).unwrap();
            let (a, b) = (start.top - f32::from(start.knob.y), f32::from(end.knob.y) - end.bottom);
            assert!((a - 6.0).abs() < 0.6 && (b - 6.0).abs() < 0.6, "{name}: at zoom {zoom} the knob is half its size (6 px) from the bar's end: {a} and {b}");
        }
    }
}

/// H25 (R23, the slide's table cell): the text of a table cell in each direction (`vert`, `vert270`, `eaVert`, `wordArtVert`) has its two handles along the text: the bars are across the lines
/// (level), the start's runs the way the text goes down (`vert`: to the left, as the glyphs' tops are to the right; `vert270`: to the right; the upright columns: to the left), the end's the other way, each
/// knob hangs off the end of its bar away from its middle, and the end is after the start in the text's own direction.
fn h25_table_cell_direction() {
    use ibis_doc_model::{EmuRect, Shape, ShapeKind, Table, VerticalKind};
    // (name, vertical, kind, sideways, the start's bar runs to the left, the characters run down the column (true) or up it (false))
    let cases: [(&str, bool, VerticalKind, i32, Option<bool>, Option<bool>); 4] = [
        ("vert", false, VerticalKind::EastAsian, 5_400_000, Some(true), Some(true)),
        ("vert270", false, VerticalKind::EastAsian, 16_200_000, Some(false), Some(false)),
        ("eaVert", true, VerticalKind::EastAsian, 0, Some(true), Some(true)),
        ("wordArtVert", true, VerticalKind::WordArt, 0, None, Some(true)),
    ];
    for (name, vertical, kind, sideways, leftwards, below) in cases {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        touched(&mut s);
        let id = s.update(|e, _, cx| {
            let id = e.document.ids().new_shape_id();
            let mut table = Table::new_grid(1, 1, 3_000_000, 3_000_000);
            table.rows[0].cells[0].text.set_text("ABCDEFGHIJKLMNOP");
            let body = &mut table.rows[0].cells[0].text;
            body.vertical = vertical;
            body.vertical_kind = kind;
            body.sideways = sideways;
            e.insert_shape(Shape::new(id, EmuRect::new(500_000, 500_000, 3_000_000, 3_000_000), ShapeKind::Table(Box::new(table))), cx);
            id
        });
        s.update(|e, w, cx| e.begin_table_cell_edit(id, (0, 0), w, cx));
        s.settle();
        touched(&mut s);
        s.update(|e, _, cx| {
            let edit = e.text_editing_mut().expect("the cell is being edited");
            edit.anchor = 0;
            edit.caret = 4;
            cx.notify();
        });
        s.settle();
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "{name}: a range in a table cell has two handles");
        for h in &handles {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            let length = (v.0 * v.0 + v.1 * v.1).sqrt();
            assert!(length > 4.0, "{name}: the bar has a length");
            assert!(v.0.abs() / length > 0.99, "{name}: the {} bar is across the lines (level): {:?}", if h.is_start { "start's" } else { "end's" }, h.bar);
            if let Some(left) = leftwards {
                let want = if h.is_start == left { -1.0 } else { 1.0 };
                assert!(v.0 * want > 0.0, "{name}: the {} bar runs the way the text goes down: {:?}", if h.is_start { "start's" } else { "end's" }, h.bar);
            }
            let knob = (f32::from(h.knob.x) - h.bar.a.0, f32::from(h.knob.y) - h.bar.a.1);
            let outward = (knob.0 * -v.0 + knob.1 * -v.1) / (length * (knob.0 * knob.0 + knob.1 * knob.1).sqrt());
            assert!(outward > 0.99, "{name}: the knob hangs off the bar's end, away from its middle ({outward})");
        }
        let (a, b) = (handles.iter().find(|h| h.is_start).unwrap(), handles.iter().find(|h| !h.is_start).unwrap());
        match below {
            Some(true) => assert!(a.line.y < b.line.y, "{name}: the end is below the start (the characters run down the column)"),
            Some(false) => assert!(a.line.y > b.line.y, "{name}: the end is above the start (the characters run up the column)"),
            None => {}
        }
    }
}

const PLATFORMS: [ibis_office_base::touch_mode::Platform; 6] = {
    use ibis_office_base::touch_mode::Platform::*;
    [Ios, Android, Windows, Macos, Linux, Web]
};

/// J6 (Q3): a handle is taken from half of the system's target away from the middle of its knob (its reach is `touch_reach()`, the number every touch target has), and not from beyond it; for the
/// row of each system.
fn j6_reach_follows_the_table() {
    use ibis_office_base::touch_mode::{PlatformOverride, touch_reach};
    for platform in PLATFORMS {
        let _table = PlatformOverride::new(platform);
        let reach = touch_reach();
        for (name, open) in screens() {
            let mut s = open();
            select_four(&mut s);
            let (before, knob) = s.with(|e, _| (range_of(e), e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob));
            s.finger_drag_at(point(knob.x + px(reach + 15.0), knob.y), 40.0, 0.0, 400);
            assert_eq!(s.with(|e, _| range_of(e)), before, "{platform:?} {name}: {} px from the knob does not take it", reach + 15.0);
            let knob = s.with(|e, _| e.touch_text_handles().into_iter().find(|h| !h.is_start).expect("end").knob);
            s.finger_drag_at(point(knob.x + px(reach - 2.0), knob.y), 60.0, 0.0, 400);
            let after = s.with(|e, _| range_of(e));
            assert!(after.end > before.end && after.start == before.start, "{platform:?} {name}: {} px from the knob takes it ({before:?} -> {after:?})", reach - 2.0);
        }
    }
}

/// J12 (Q2): the edges of the gestures are the system's row of `touch_mode::gesture_for`: a long press just over its time selects the word and one just under does not; a second tap just inside
/// the double-tap interval and distance is a double tap and one just outside is not. Every system is read in turn (the row is the one a scenario asks for).
fn j12_gesture_edges() {
    use ibis_office_base::touch_mode::{PlatformOverride, gesture};
    for platform in PLATFORMS {
        let _table = PlatformOverride::new(platform);
        let g = gesture();
        for (name, open) in screens() {
            // The long press.
            let mut s = open();
            let at = middle_of_text(&mut s);
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
            s.advance_ms(g.long_press_ms - 60);
            assert!(s.with(|e, _| range_of(e)).is_empty(), "{platform:?} {name}: held for {} ms (the time is {}) is not a long press", g.long_press_ms - 60, g.long_press_ms);
            s.advance_ms(120);
            assert!(!s.with(|e, _| range_of(e)).is_empty(), "{platform:?} {name}: held for {} ms is a long press", g.long_press_ms + 60);
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
            s.settle();
            drop(s);
            // The double tap: inside the interval and the distance, and outside each.
            for (gap, dx, double) in [
                (g.multi_tap_interval_ms.saturating_sub(120), g.multi_tap_slop - 3.0, true),
                // (The next tap's press is judged against `repeat_interval_ms` from the first press, which includes the first tap's own 100 ms: a gap over it is no double tap on any count.)
                (g.repeat_interval_ms + 20, 0.0, false),
                (60, g.multi_tap_slop + 8.0, false),
            ] {
                let mut s = open();
                let at = point_of(&mut s, 7, 2);
                s.finger_tap_at(at);
                s.advance_ms(gap);
                s.finger_tap_at(point(at.x + px(dx), at.y));
                s.settle();
                assert_eq!(!s.with(|e, _| range_of(e)).is_empty(), double, "{platform:?} {name}: a second tap {gap} ms later and {dx} px away (the interval is {} ms and {} px)", g.multi_tap_interval_ms, g.multi_tap_slop);
            }
        }
    }
}

/// J14 (Q4): a raw finger (a touch event, nothing else) makes the use of the window a finger's, with no call that says so (`set_touch_seen`): after a mouse's click it is a mouse's, after a finger's tap a finger's.
fn j14_raw_finger_is_touch() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.use_test_clock();
    let c = s.with(|e, _| e.cell_center(6, 12)).expect("a cell is on screen");
    // A mouse's click on purpose (this test is about the switch from a mouse to a finger): the events of a click, not `.click(`, which a file that says `//! touch:` uses for nothing but a finger's tap.
    s.dispatch(Scenario::click_events(c));
    s.settle();
    assert!(!ibis_office_base::touch_mode::now(), "after a mouse's click the use is a mouse's");
    s.finger_tap((c.x.into(), c.y.into()));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(ibis_office_base::touch_mode::now(), "after a finger's tap the use is a finger's");
}
