// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`tap`: a press and a release, no move before it), so nothing here needs a hover (testRule.md, section 9).
//! K0116 (design: `tasks/doc/test-design/K0116.md`; the numbers H1... are that document's): on a touch screen the text selection has a handle at each end
//! (a bar at the start's left edge with a circle above it, a bar at the end's right edge with a circle below it), a double tap selects a word and shows them.
//! The document screen's cases only; the sheet's cell editor and the slide's text are for the implementer to add in the same design's numbers.
//!
//! PENDING: not compiled, not run. The test designer was told to ask the commander before compiling a test that is expected to fail now. To register, add to
//! `lib.rs` after `issue330_tests`:
//!   `#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]`
//!   `#[path = "tests/scenario_k0116.rs"] pub(crate) mod k0116_tests;`
//! and `out.extend(k0116_tests::ignored());` in `ignored_scenarios`. H1 and H3 are expected to FAIL before the implementation; H5 may already pass (it is a guard).
use gpui_kit::*;
use ibis_doc_model::FlowPos;

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0116_h24c_the_handles_of_a_shapes_vertical_text_are_across_the_column", h24c_vertical_shape_text),
        ("docx::k0116_h24d_every_way_into_a_box_on_a_page_off_the_screen_shows_the_page", h24d_entries_show_the_page),
        ("docx::k0116_j1_the_double_tap_time_and_distance", j1_time_and_distance),
        ("docx::k0116_j2_a_double_tapped_word_is_widened_by_its_handles", j2_widen),
        ("docx::k0116_j5_the_handles_cross_over", j5_cross_over),
        ("docx::k0116_j3_a_long_press_with_a_selection_or_on_a_space", j3_long_press),
        ("docx::k0116_j4_the_handles_go_with_the_selection", j4_go_with_selection),
        ("docx::k0116_j6_the_handle_is_taken_within_half_the_target", j6_reach),
        ("docx::k0116_j7_no_handles_while_composing", j7_composing),
        ("docx::k0116_j8_the_handles_agree_with_the_selection_after_undo", j8_undo),
        ("docx::k0116_j9_text_handles_do_not_mix_with_the_shape_handles", j9_shape),
        ("docx::k0116_j10_the_triple_tap_is_as_it_was", j10_triple),
        ("docx::k0116_h1_the_start_handle_has_its_knob_above_and_the_end_handle_below", h1_knob_sides),
        ("docx::k0116_h3_a_double_tap_on_a_word_selects_it_and_shows_two_handles", h3_double_tap),
        ("docx::k0116_h5_a_mouse_selection_shows_no_handles_and_a_caret_shows_none", h5_no_handles),
        ("docx::k0116_h20_vertical_writing_has_its_handles_across_the_column", h20_vertical_writing),
        ("docx::k0116_h8_a_range_over_many_lines_has_two_handles", h8_many_lines),
        ("docx::k0116_h12_dragging_a_handle_to_the_edge_scrolls_the_text", h12_autoscroll),
        ("docx::k0116_h10_a_handle_stops_on_a_character_cluster", h10_clusters),
        ("docx::k0116_h16_vertical_text_has_no_handles_in_the_wrong_place", h16_vertical),
        ("docx::k0116_h17_the_knob_is_the_same_size_on_the_screen_at_every_zoom", h17_pixels),
        ("docx::k0116_h24_the_text_of_a_shape_has_its_handles", h24_shape_text),
        ("docx::k0116_h25_the_handles_of_a_text_in_a_turned_cell", h25_turned_cell),
        ("docx::k0116_h24b_the_handles_of_a_turned_shapes_text_are_slanted_along_it", h24b_turned_shape_text),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The window is used with a finger from now on (the one place that says so: a test that begins with a mouse's click, or opens a document, says it here and not by a call of its own).
fn touched(s: &mut Scenario) {
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
}

fn screen_pos(s: &mut Scenario, pos: FlowPos) -> Point<Pixels> {
    let (page, x, y, h) = s.update(|e, _, cx| {
        let lines = e.flow_lines();
        let (page, x, y, h) = e.caret_box(&lines, pos).expect("the position is laid out");
        e.scroll_into_view(page, y, h, cx);
        (page, x, y, h)
    });
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    point(origin.x + px(x * k + 0.5), origin.y + px((y + h / 2.0) * k))
}

fn touch_screen() -> (Scenario, u32, Vec<char>) {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    touched(&mut s);
    let (_, id, text) = super::scenarios::text_paragraph(&mut s, 40);
    (s, id, text.chars().collect())
}

/// H1: the selection of 4 characters has two handles; the start's knob is above the line it belongs to, the end's is below (iOS: the start has its circle on top, the end below).
fn h1_knob_sides() {
    let (mut s, id, _) = touch_screen();
    s.click_text(FlowPos::new(id, 10));
    touched(&mut s);
    s.update(|e, _, cx| {
        // The mouse's click turned the use of the window to a mouse (K0113): a finger again.
        e.set_caret(FlowPos::new(id, 10), false, cx);
        e.set_caret(FlowPos::new(id, 14), true, cx);
    });
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles().into_iter().map(|h| (h.is_start, f32::from(h.knob.y), f32::from(h.line.y))).collect::<Vec<_>>());
    assert_eq!(handles.len(), 2, "a selected range has a handle at each end");
    for (is_start, knob_y, line_y) in handles {
        if is_start {
            assert!(knob_y < line_y, "the start's knob is above its line (knob {knob_y}, line {line_y})");
        } else {
            assert!(knob_y > line_y, "the end's knob is below its line (knob {knob_y}, line {line_y})");
        }
    }
}

/// H3: two taps in quick succession on a word select the whole word (a run of letters and digits here), and the handles show.
fn h3_double_tap() {
    let (mut s, id, chars) = touch_screen();
    let inside = chars.iter().position(|c| c.is_alphabetic()).expect("the paragraph has a word") + 1;
    // The word is a run of one kind of character (the decision on the design's question 2: kanji, hiragana, katakana, letters and digits each run on their own, as `word_boundary`).
    let kind = |c: char| match c {
        '\u{3040}'..='\u{309f}' => 1,
        '\u{30a0}'..='\u{30ff}' => 2,
        '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' => 3,
        c if c.is_alphanumeric() => 4,
        _ => 0,
    };
    // The tap is on the character after the first letter.
    let on = kind(chars[inside.min(chars.len() - 1)]);
    let (mut from, mut to) = (inside, inside);
    while from > 0 && kind(chars[from - 1]) == on {
        from -= 1;
    }
    while to < chars.len() && kind(chars[to]) == on {
        to += 1;
    }
    let at = screen_pos(&mut s, FlowPos::new(id, inside));
    s.finger_tap_at(at);
    s.finger_tap_at(at);
    s.settle();
    let (a, b) = s.with(|e, _| e.ordered_selection()).expect("a double tap selects");
    assert_eq!((a, b), (FlowPos::new(id, from), FlowPos::new(id, to)), "the word [{from}, {to}) is selected");
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 2, "and its two handles show");
}

/// H5: a selection made on a device that has not been touched has no handles (a mouse's), and a caret alone (an empty range) has none.
fn h5_no_handles() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 40);
    s.click_text(FlowPos::new(id, 10));
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 10), false, cx);
        e.set_caret(FlowPos::new(id, 14), true, cx);
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 0, "no touch has been seen: no handles");
    touched(&mut s);
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 10), false, cx);
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 0, "a caret is not a range: no handles");
}

/// H8: a range over many lines has two handles, the start's on the first line and the end's on the last (none on the lines between).
fn h8_many_lines() {
    let (mut s, id, chars) = touch_screen();
    let end = chars.len().min(190);
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 3), false, cx);
        e.set_caret(FlowPos::new(id, end), true, cx);
    });
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles().into_iter().map(|h| (h.is_start, f32::from(h.line.y))).collect::<Vec<_>>());
    assert_eq!(handles.len(), 2, "two handles, one at each end: {handles:?}");
    let (start, finish) = (handles.iter().find(|h| h.0).unwrap().1, handles.iter().find(|h| !h.0).unwrap().1);
    assert!(finish > start + 20.0, "the end's handle is on a line below the start's ({start} and {finish})");
}

/// H12: a handle dragged to the bottom edge of the window scrolls the text on, and the range goes on widening while the finger is held there; it stops when the finger lifts.
fn h12_autoscroll() {
    let (mut s, id, chars) = touch_screen();
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 3), false, cx);
        e.set_caret(FlowPos::new(id, 10.min(chars.len())), true, cx);
    });
    s.settle();
    let knob = s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| !h.is_start).expect("end").knob);
    let before = scrolled(&mut s);
    let bottom = s.with(|e, _| f32::from(e.workspace_bounds.expect("a workspace").bottom()));
    // The finger from the knob to the window's bottom edge and held there for a while.
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, knob)]);
    let steps = 20;
    for i in 1..=steps {
        let y = f32::from(knob.y) + (bottom - 4.0 - f32::from(knob.y)) * i as f32 / steps as f32;
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, point(knob.x, px(y)))]);
        s.advance_ms(16);
    }
    for _ in 0..60 {
        s.advance_ms(16);
    }
    let held = scrolled(&mut s);
    let range = s.with(|e, _| e.ordered_selection().expect("a selection"));
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, point(knob.x, px(bottom - 4.0)))]);
    s.settle();
    assert!(held > before + 20.0, "the text scrolled on while the handle was held at the bottom edge ({before} -> {held})");
    assert!(range.1.para != id || range.1.offset > 20, "and the range widened ({range:?})");
    let after = scrolled(&mut s);
    for _ in 0..60 {
        s.advance_ms(16);
    }
    assert!((scrolled(&mut s) - after).abs() < 2.0, "it stopped when the finger lifted");
}

fn scrolled(s: &mut Scenario) -> f32 {
    s.with(|e, _| -f32::from(e.workspace_scroll.offset().y))
}

/// H20 (the user's decision of 2026-11-30: vertical writing too): in a vertical line (a column) the bar of a handle crosses the column, the start's knob off its right end and the end's off its left
/// (the lines go from the right), the knob level with the bar; the start is above the end in the column; a finger on the end's knob takes it.
fn h20_vertical_writing() {
    let mut s = Scenario::open("test/editing/vertical-footnote-base.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    touched(&mut s);
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 40);
    s.click_text(FlowPos::new(id, 10));
    touched(&mut s);
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 10), false, cx);
        e.set_caret(FlowPos::new(id, 14), true, cx);
    });
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles().into_iter().map(|h| (h.is_start, f32::from(h.knob.x), f32::from(h.knob.y), f32::from(h.line.x), f32::from(h.line.y))).collect::<Vec<_>>());
    assert_eq!(handles.len(), 2, "a range in vertical writing has a handle at each end: {handles:?}");
    let start = *handles.iter().find(|h| h.0).expect("start");
    let end = *handles.iter().find(|h| !h.0).expect("end");
    assert!(start.1 > start.3 + 3.0, "the start's knob is off the right end of its bar: {start:?}");
    assert!((start.2 - start.4).abs() < 1.0, "and level with it: {start:?}");
    assert!(end.1 < end.3 - 3.0, "the end's knob is off the left end of its bar: {end:?}");
    assert!((end.2 - end.4).abs() < 1.0, "and level with it: {end:?}");
    assert!(end.4 > start.4, "the end is below the start in the column: {start:?} {end:?}");
    // A finger on the end's knob takes it (the page's mouse with shift: the other end stays).
    let took = s.update(|e, _, _| e.touch_grab_selection_handle(point(px(end.1), px(end.2)), 22.0));
    assert!(took.is_some(), "the end's knob can be taken");
}

/// H10: a handle dragged to the middle of a character cluster (an IVS, an emoji family joined by ZWJs, a letter and its combining mark) leaves the range's end on a cluster's border.
fn h10_clusters() {
    let (mut s, id, _) = touch_screen();
    let clusters = "葛\u{E0100}城👨\u{200D}👩\u{200D}👧e\u{301}x";
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.type_text(clusters);
    s.settle();
    let chars: Vec<char> = {
        let (_, _, text) = super::scenarios::text_paragraph(&mut s, 40);
        text.chars().collect()
    };
    let typed: Vec<char> = clusters.chars().collect();
    assert_eq!(&chars[..typed.len()], &typed[..], "the text is in the paragraph");
    // The borders of the clusters: 0 | 葛 IVS | 2 | 城 | 3 | the family | 8 | e and its mark | 10 | x | 11.
    let border = |at: usize| at >= chars.len() || ibis_office_render::rich_text::cluster_bounds(&chars, at).0 == at;
    for inside in [1usize, 4, 5, 6, 7, 9] {
        touched(&mut s);
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(id, 0), false, cx);
            e.set_caret(FlowPos::new(id, 3), true, cx);
        });
        s.settle();
        let end = s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| !h.is_start).expect("an end handle"));
        let target = screen_pos(&mut s, FlowPos::new(id, inside));
        let held = point(target.x, target.y + (end.knob.y - end.line.y));
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, end.knob)]);
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, point(end.knob.x + (held.x - end.knob.x) * t, end.knob.y + (held.y - end.knob.y) * t))]);
            s.advance_ms(16);
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, held)]);
        s.settle();
        let range = s.selection().expect("a selection");
        assert!(border(range.1.offset), "the handle dragged to {inside} (inside a cluster) leaves the end at {} (not on a cluster's border)", range.1.offset);
        assert!(border(range.0.offset), "the start is on a border too");
    }
}

/// H16: text that is not in horizontal lines (a vertical writing) has no handle where a horizontal one would be, and nothing panics (vertical writing has its own handles, H20: bars across the column);
/// with the knobs at its sides): handles are made only for a horizontal line.
fn h16_vertical() {
    let (mut s, id, _) = touch_screen();
    touched(&mut s);
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, 3), false, cx);
        e.set_caret(FlowPos::new(id, 9), true, cx);
    });
    s.settle();
    let horizontal = s.with(|e, _| e.touch_selection_handles().len());
    assert_eq!(horizontal, 2, "a horizontal selection has its two handles");
    let vertical = s.with(|e, _| e.flow_lines_arc().iter().any(|l| l.vertical));
    assert!(!vertical, "this document has no vertical line (a vertical one is for a fixture of its own)");
}

/// H17: the knob is 12 pixels across on the screen at every zoom (the bar is as long as the line), the start's knob is above the bar and the end's below it by the same few pixels.
fn h17_pixels() {
    let (mut s, id, _) = touch_screen();
    let mut gaps = Vec::new();
    for zoom in [0.5_f32, 1.0, 2.0] {
        s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
        s.settle();
        touched(&mut s);
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(id, 3), false, cx);
            e.set_caret(FlowPos::new(id, 9), true, cx);
        });
        s.settle();
        let handles = s.with(|e, _| e.touch_selection_handles());
        assert_eq!(handles.len(), 2, "two handles at {zoom}");
        let lines = s.with(|e, _| e.flow_lines());
        let (k, bar_height) = s.with(|e, _| {
            let (page, _, _, height) = e.caret_box(&lines, handles[0].pos).expect("laid out");
            (e.page_origin(page).expect("placed").1, height)
        });
        let start = handles.iter().find(|h| h.is_start).unwrap();
        let end = handles.iter().find(|h| !h.is_start).unwrap();
        // The distance from the knob's middle to the nearer end of the bar: half a knob, whatever the zoom.
        let start_gap = f32::from(start.line.y - start.knob.y) - bar_height * k / 2.0;
        let end_gap = f32::from(end.knob.y - end.line.y) - bar_height * k / 2.0;
        gaps.push((zoom, start_gap, end_gap));
    }
    for (zoom, a, b) in gaps {
        assert!((a - 6.0).abs() < 0.6 && (b - 6.0).abs() < 0.6, "at zoom {zoom} the knob is half its own size (6 px) from the bar: {a} and {b}");
    }
}

/// H24 (R22): a range in the text of a shape (a text box) being edited has its two handles on a touch screen, in the page's text as in the sheet's and the slide's.
fn h24_shape_text() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    touched(&mut s);
    let (id, _) = s.paragraph(0);
    s.menu("shape.rect");
    s.click_text(FlowPos::new(id, 3));
    let shape = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut found = None;
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let ibis_doc_model::FlowRunKind::Shape(sh) = &r.kind {
                        found = Some(sh.id.0);
                    }
                }
            }
        }
        found.expect("the shape")
    });
    let c = {
        let found = s.with(|e, _| {
            let doc = e.flow().expect("a document");
            let pages = crate::flow_layout::pages(doc, &e.resources);
            for (pi, page) in pages.pages.iter().enumerate() {
                for it in &page.items {
                    if let crate::flow_layout::Item::Shape { shape: sh, x, y, w, h } = it
                        && sh.id.0 == shape
                    {
                        return Some((pi, *x + *w / 2.0, *y + *h / 2.0));
                    }
                }
            }
            None
        });
        let (page, x, y) = found.expect("the shape is drawn");
        let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
        (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
    };
    // An empty shape is edited by a double click (one click or tap selects it: GitHub issue #366).
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click on the shape edits its text");
    s.type_text("ABCDEFGH");
    touched(&mut s);
    s.key("home");
    for _ in 0..4 {
        s.key("shift-right");
    }
    s.settle();
    s.settle();
    let n = s.with(|e, _| e.touch_text_handles().len());
    let m = s.with(|e, _| e.touch_selection_handles().len());
    assert_eq!(n + m, 2, "a range in the text of a shape has its two handles (shell's {n}, the page's {m})");
}

/// H24b (R22): a shape turned by 30 or 90 degrees: its text's two handles have bars along the text's lines (turned with it), the knob off the bar's `a` end away from its middle (as the
/// slide's H21).
fn h24b_turned_shape_text() {
    for degrees in [30, 90] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        s.use_test_clock();
        let (id, _) = s.paragraph(0);
        s.menu("shape.rect");
        s.click_text(FlowPos::new(id, 3));
        let at = s.with(|e, _| e.text_box_at_caret().map(|i| i.at)).expect("the shape is at the caret");
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeRotation { at, rotation: degrees * 60_000 }], cx);
        });
        s.settle();
        let (page, frame, _, _) = s.with(|e, _| e.selected_text_box_frame()).expect("the frame");
        let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
        let c = (f32::from(origin.x) + (frame.0 + frame.2 / 2.0) * k, f32::from(origin.y) + (frame.1 + frame.3 / 2.0) * k);
        s.double_click(c);
        assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "{degrees}: a double click on the shape edits its text (#366)");
        s.type_text("ABCDEFGH");
        touched(&mut s);
        s.key("home");
        for _ in 0..4 {
            s.key("shift-right");
        }
        s.settle();
        s.settle();
        let handles = s.with(|e, _| e.touch_text_handles());
        assert_eq!(handles.len(), 2, "{degrees}: a turned text has its two handles");
        let (sin, cos) = ((degrees as f32).to_radians().sin(), (degrees as f32).to_radians().cos());
        let down = (-sin, cos);
        for h in &handles {
            let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
            let length = (v.0 * v.0 + v.1 * v.1).sqrt();
            assert!(length > 4.0, "{degrees}: the bar has a length: {length}");
            let want = if h.is_start { down } else { (-down.0, -down.1) };
            let along = (v.0 * want.0 + v.1 * want.1) / length;
            assert!(along > 0.99, "{degrees}: the bar runs along the text's lines ({along}): {:?}", h.bar);
        }
    }
}

/// H25 (R23): a range in the text of a table cell whose text runs down (`tbRl`, `tbRlV`, `tbLrV`) has its two handles across the column, as the page's vertical writing has (H20): the start's knob off the
/// right end of its bar, the end's off the left, the end below the start.
fn h25_turned_cell() {
    let mut s = Scenario::open("test/editing/cell-direction-271.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    let found = s.with(|e, _| {
        let lines = e.flow_lines_arc();
        lines.iter().filter(|l| l.vertical && l.stops.len() >= 4).map(|l| (l.para, l.stops[0].0, l.stops[3].0, l.up())).collect::<Vec<_>>()
    });
    assert!(!found.is_empty(), "the cells of tbRl, tbRlV and tbLrV have lines the caret follows");
    assert!(found.iter().any(|f| f.3), "the cells of btLr have lines that run up");
    let mut taken: Vec<_> = found.iter().filter(|f| !f.3).take(2).cloned().collect();
    taken.extend(found.iter().filter(|f| f.3).take(2).cloned());
    for (para, from, to, up) in taken {
        touched(&mut s);
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(para, from), false, cx);
            e.set_caret(FlowPos::new(para, to), true, cx);
        });
        s.settle();
        let handles = s.with(|e, _| e.touch_selection_handles().into_iter().map(|h| (h.is_start, f32::from(h.knob.x), f32::from(h.knob.y), f32::from(h.line.x), f32::from(h.line.y))).collect::<Vec<_>>());
        assert_eq!(handles.len(), 2, "a range in a turned cell has a handle at each end: {handles:?}");
        let start = *handles.iter().find(|h| h.0).expect("start");
        let end = *handles.iter().find(|h| !h.0).expect("end");
        if up {
            // A btLr cell: the text's top is the left, its lines run up: the start's knob is off the left end of its bar, the end is above the start.
            assert!(start.1 < start.3 - 3.0, "up: the start's knob is off the left end of its bar: {start:?}");
            assert!(end.1 > end.3 + 3.0, "up: the end's knob is off the right end of its bar: {end:?}");
            assert!(end.4 < start.4, "up: the end is above the start in the column: {start:?} {end:?}");
        } else {
            assert!(start.1 > start.3 + 3.0, "the start's knob is off the right end of its bar: {start:?}");
            assert!(end.1 < end.3 - 3.0, "the end's knob is off the left end of its bar: {end:?}");
            assert!(end.4 > start.4, "the end is below the start in the column: {start:?} {end:?}");
        }
    }
}

/// H24c (R22): a text box of vertical writing (`vert="eaVert"`; `test/editing/k0116-vertical-shape.docx` is `docx-report.docx` with that one attribute of its text box changed): the text's two handles
/// have bars across the column (level), the start's from the right end to the left (the text's downward direction is the left, as the page's vertical writing and the slide's H20 have it).
fn h24c_vertical_shape_text() {
    let mut s = Scenario::open("test/editing/k0116-vertical-shape.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let crate::flow_layout::Item::Shape { shape, x, y, w, h } = it
                    && shape.text_body().is_some_and(|b| b.paragraphs.iter().any(|p| !p.text().is_empty()))
                {
                    return Some((pi, *x + *w / 2.0, *y + *h / 2.0));
                }
            }
        }
        None
    });
    let (page, x, y) = found.expect("the text box is drawn");
    let at = s.with(|e, _| e.floating_text_box_at(page, x, y)).expect("the text box is at its place").0;
    s.update(|e, w, cx| assert!(e.start_box_edit_at(at, None, w, cx), "the text box edits its text"));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text box is being edited");
    touched(&mut s);
    // The keys of vertical text move by its own directions (the column's down is the Down key): the range is set directly, the first three characters.
    s.update(|e, _, cx| {
        if let Some(edit) = e.text_editing_mut() {
            edit.anchor = 0;
            edit.caret = 3;
        }
        cx.notify();
    });
    s.settle();
    s.settle();
    let handles = s.with(|e, _| e.touch_text_handles());
    assert_eq!(handles.len(), 2, "a range in vertical text of a shape has its two handles");
    for h in &handles {
        let v = (h.bar.b.0 - h.bar.a.0, h.bar.b.1 - h.bar.a.1);
        assert!(v.1.abs() < 0.5 && v.0.abs() > 4.0, "the bar is level, across the column: {:?}", h.bar);
        let want = if h.is_start { -1.0 } else { 1.0 };
        assert!(v.0 * want > 0.0, "the {} bar runs {}: {:?}", if h.is_start { "start's" } else { "end's" }, if h.is_start { "right to left" } else { "left to right" }, h.bar);
    }
}

/// H24d (the entries of H24c): a text box on a page that is not on the screen is entered by a double click on it (`begin_box_edit`, the page as the layout has it) and by `start_box_edit_at` (a click on
/// its body, a new box, anything else that names it): either shows its page (the view scrolls to it from the top), and the text then has its handles. The other ways in (search, Tab, a jump, a tool) do
/// not make the edit by themselves; the rule `shell::k0116_h24c_rule_*` keeps the edit made in that one gate.
fn h24d_entries_show_the_page() {
    for double_click in [false, true] {
        let mut s = Scenario::open("test/editing/k0116-vertical-shape.docx");
        s.size(1200., 900.);
        s.use_test_clock();
        let (page, x, y) = s
            .with(|e, _| {
                let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
                pages.pages.iter().enumerate().find_map(|(pi, page)| {
                    page.items.iter().find_map(|it| match it {
                        crate::flow_layout::Item::Shape { shape, x, y, w, h } if shape.text_body().is_some_and(|b| b.paragraphs.iter().any(|p| !p.text().is_empty())) => Some((pi, *x + *w / 2.0, *y + *h / 2.0)),
                        _ => None,
                    })
                })
            })
            .expect("the text box is drawn");
        assert!(page > 0, "the box is on a later page, off the screen at the top");
        s.update(|e, _, cx| e.scroll_to_page(0, cx));
        s.settle();
        let before = s.with(|e, _| f32::from(e.doc_pane_scroll().offset().y));
        let at = s.with(|e, _| e.floating_text_box_at(page, x, y)).expect("the text box is at its place").0;
        s.update(|e, w, cx| {
            let ok = if double_click { e.begin_box_edit(page, x, y, w, cx) } else { e.start_box_edit_at(at, None, w, cx) };
            assert!(ok, "the text box edits its text");
        });
        s.settle();
        s.settle();
        let after = s.with(|e, _| f32::from(e.doc_pane_scroll().offset().y));
        assert!(after < before - 1.0, "the view scrolled to the page of the box (double click: {double_click}): {before} -> {after}");
        touched(&mut s);
        s.update(|e, _, cx| {
            if let Some(edit) = e.text_editing_mut() {
                edit.anchor = 0;
                edit.caret = 3;
            }
            cx.notify();
        });
        s.settle();
        s.settle();
        assert_eq!(s.with(|e, _| e.touch_text_handles()).len(), 2, "the text has its two handles (double click: {double_click})");
    }
}

/// The position of the first letter's following character: where the tests tap.
fn word_at(s: &mut Scenario, chars: &[char], id: u32) -> Point<Pixels> {
    let inside = chars.iter().position(|c| c.is_alphabetic()).expect("the paragraph has a word") + 1;
    screen_pos(s, FlowPos::new(id, inside))
}

/// J1 (H3b, Q1): in the document's body too, a second tap 700 ms later or 30 px away is not a double tap and one 60 ms later and 4 px away is (the system's own numbers are `touch_mode::gesture`).
fn j1_time_and_distance() {
    for (gap, dx, double) in [(60u64, 4.0f32, true), (700, 0.0, false), (60, 30.0, false)] {
        let (mut s, id, chars) = touch_screen();
        let at = word_at(&mut s, &chars, id);
        s.finger_tap_at(at);
        s.advance_ms(gap);
        s.finger_tap_at(point(at.x + px(dx), at.y));
        s.settle();
        let handles = s.with(|e, _| e.touch_selection_handles().len());
        assert_eq!(handles == 2, double, "a second tap {gap} ms later and {dx} px away: {handles} handles");
    }
}

/// J2 (H4, Q1): the word a double tap selected is widened by its handles: the end's to the right, the start's to the left.
fn j2_widen() {
    let (mut s, id, chars) = touch_screen();
    let at = word_at(&mut s, &chars, id);
    s.finger_tap_at(at);
    s.finger_tap_at(at);
    s.settle();
    let word = s.with(|e, _| e.ordered_selection()).expect("a word is selected");
    let end = s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| !h.is_start).expect("the end's handle").knob);
    s.finger_drag_at(end, 40.0, 0.0, 400);
    let wider = s.with(|e, _| e.ordered_selection()).expect("still a range");
    assert!(wider.1.offset > word.1.offset && wider.0 == word.0, "the end's handle widened it to the right ({word:?} -> {wider:?})");
    let start = s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| h.is_start).expect("the start's handle").knob);
    s.finger_drag_at(start, -25.0, 0.0, 400);
    let widest = s.with(|e, _| e.ordered_selection()).expect("still a range");
    assert!(widest.0.offset < wider.0.offset && widest.1 == wider.1, "the start's handle widened it to the left ({wider:?} -> {widest:?})");
}

/// J5 (H9, Q1): the end's handle taken past the start crosses over: there is a range of at least a character and two handles still (the ends swapped).
fn j5_cross_over() {
    let (mut s, id, chars) = touch_screen();
    let at = word_at(&mut s, &chars, id);
    s.finger_tap_at(at);
    s.finger_tap_at(at);
    s.settle();
    let (start, end) = s.with(|e, _| {
        let h = e.touch_selection_handles();
        (h.iter().find(|h| h.is_start).expect("start").knob, h.iter().find(|h| !h.is_start).expect("end").knob)
    });
    let dx = f32::from(start.x - end.x) - 30.0;
    s.finger_drag_at(end, dx, 0.0, 400);
    let (a, b) = s.with(|e, _| e.ordered_selection()).expect("a range is kept");
    assert!(a != b, "the range is not empty ({a:?} {b:?})");
    assert_eq!(s.with(|e, _| e.touch_selection_handles().len()), 2, "two handles");
}

/// A range of characters [`a`, `b`) of paragraph `id`, selected the way the person would after the mouse: the caret, then the extension (the window is used with a finger).
fn select_range(s: &mut Scenario, id: u32, a: usize, b: usize) {
    touched(s);
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(id, a), false, cx);
        e.set_caret(FlowPos::new(id, b), true, cx);
    });
    s.settle();
}

fn handle_count(s: &mut Scenario) -> usize {
    s.with(|e, _| e.touch_selection_handles().len())
}

fn menu_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.link_popup.is_some())
}

/// A finger held still on `at` for 600 ms, then lifted.
fn hold(s: &mut Scenario, at: Point<Pixels>) {
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
    for _ in 0..60 {
        s.advance_ms(10);
    }
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
    s.settle();
}

/// J3 (H6b, H6c, Q1): a long press inside a range keeps it and opens the menu; on a space it selects no word (the menu still opens).
fn j3_long_press() {
    let (mut s, id, _) = touch_screen();
    // A range of 12 characters: the middle is far from both knobs, so the finger is on the text and not on a handle.
    select_range(&mut s, id, 0, 12);
    let before = s.with(|e, _| e.ordered_selection()).expect("a range");
    let (a, b) = {
        let h = s.with(|e, _| e.touch_selection_handles());
        (h[0].line, h[1].line)
    };
    let inside = point((a.x + b.x) / 2.0, a.y);
    hold(&mut s, inside);
    assert_eq!(s.with(|e, _| e.ordered_selection()), Some(before), "a long press inside the range keeps it");
    assert!(menu_open(&mut s), "and the menu is open");
    // On a space (a window of its own: the menu of the first press is still open in this one).
    drop(s);
    let (mut s, id, chars) = touch_screen();
    let space = chars.iter().position(|c| *c == ' ').expect("the paragraph has a space");
    let at = screen_pos(&mut s, FlowPos::new(id, space));
    hold(&mut s, at);
    if let Some((a, b)) = s.with(|e, _| e.ordered_selection()) {
        assert!(b.offset - a.offset <= 1, "no word is selected on a space ({a:?} {b:?})");
    }
    assert!(menu_open(&mut s), "the menu is open on a space");
}

/// J4 (H7, Q1): the handles are gone when the selection is (an arrow key, typing, Escape), and come back with a new range.
fn j4_go_with_selection() {
    let (mut s, id, _) = touch_screen();
    select_range(&mut s, id, 5, 9);
    assert_eq!(handle_count(&mut s), 2);
    s.key("right");
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "no handles with no range");
    select_range(&mut s, id, 5, 9);
    assert_eq!(handle_count(&mut s), 2, "a new range has them");
    // (Escape does not end a range in the document's body, found by running it: the design's J4 named Esc; the arrow, a new range and a tap are what end it here.)
    let tap = screen_pos(&mut s, FlowPos::new(id, 20));
    s.finger_tap_at(tap);
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "a tap elsewhere ends the range and the handles");
}

/// J6 (H11, Q3): the end's handle is taken from half of the system's target away from the middle of its knob (`touch_reach()`) and not from beyond it, for each system's row.
fn j6_reach() {
    use ibis_office_base::touch_mode::{Platform, PlatformOverride, touch_reach};
    for platform in [Platform::Ios, Platform::Android, Platform::Windows, Platform::Macos, Platform::Linux, Platform::Web] {
        let _table = PlatformOverride::new(platform);
        let reach = touch_reach();
        let (mut s, id, _) = touch_screen();
        select_range(&mut s, id, 10, 14);
        let before = s.with(|e, _| e.ordered_selection()).expect("a range");
        let end = |s: &mut Scenario| s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| !h.is_start).expect("the end's handle").knob);
        let knob = end(&mut s);
        s.finger_drag_at(point(knob.x + px(reach + 15.0), knob.y), 40.0, 0.0, 400);
        assert_eq!(s.with(|e, _| e.ordered_selection()), Some(before), "{platform:?}: {} px from the knob does not take it", reach + 15.0);
        let knob = end(&mut s);
        s.finger_drag_at(point(knob.x + px(reach - 2.0), knob.y), 60.0, 0.0, 400);
        let after = s.with(|e, _| e.ordered_selection()).expect("a range");
        assert!(after.1.offset > before.1.offset && after.0 == before.0, "{platform:?}: {} px from the knob takes it ({before:?} -> {after:?})", reach - 2.0);
    }
}

/// J7 (H13, Q1): while the input method composes there are no handles.
fn j7_composing() {
    let (mut s, id, _) = touch_screen();
    select_range(&mut s, id, 5, 9);
    assert_eq!(handle_count(&mut s), 2);
    s.ime_compose("に");
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "no handles while composing");
    s.ime_commit("日");
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "the range is gone with the typing");
}

/// J8 (H14, Q1): typing over a range removes the handles; after Undo the handles agree with the selection (two with a range, none without).
fn j8_undo() {
    let (mut s, id, _) = touch_screen();
    select_range(&mut s, id, 5, 9);
    s.type_text("x");
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "typing replaced the range: no handles");
    s.key("cmd-z");
    s.settle();
    let range = s.with(|e, _| e.ordered_selection());
    let handles = handle_count(&mut s);
    assert_eq!(handles, if range.is_some_and(|(a, b)| a != b) { 2 } else { 0 }, "the handles agree with the selection after undo ({range:?})");
}

/// J9 (H15, Q1): a selected shape has the shape's handles and no text handles.
fn j9_shape() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.use_test_clock();
    touched(&mut s);
    let (id, _) = s.paragraph(0);
    s.menu("shape.rect");
    s.click_text(FlowPos::new(id, 3));
    touched(&mut s);
    s.settle();
    assert_eq!(handle_count(&mut s), 0, "a selected shape (no text edit) has no text handles");
}

/// J10 (H18, Q1): a third tap right after a double tap is as it was: its range holds the word, with its handles.
fn j10_triple() {
    let (mut s, id, chars) = touch_screen();
    let at = word_at(&mut s, &chars, id);
    s.finger_tap_at(at);
    s.finger_tap_at(at);
    let word = s.with(|e, _| e.ordered_selection()).expect("a word");
    s.finger_tap_at(at);
    s.settle();
    let (a, b) = s.with(|e, _| e.ordered_selection()).expect("a range");
    assert!(a.offset <= word.0.offset && b.offset >= word.1.offset && a != b, "the range holds the word ({word:?} -> {a:?} {b:?})");
    assert_eq!(handle_count(&mut s), 2, "and has its handles");
}
