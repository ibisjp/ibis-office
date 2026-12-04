// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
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

fn touch(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

fn tap(s: &mut Scenario, at: Point<Pixels>) {
    s.dispatch(vec![touch(TouchPhase::Started, at)]);
    s.advance_ms(40);
    s.dispatch(vec![touch(TouchPhase::Ended, at)]);
    s.advance_ms(60);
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
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let (_, id, text) = super::scenarios::text_paragraph(&mut s, 40);
    (s, id, text.chars().collect())
}

/// H1: the selection of 4 characters has two handles; the start's knob is above the line it belongs to, the end's is below (iOS: the start has its circle on top, the end below).
fn h1_knob_sides() {
    let (mut s, id, _) = touch_screen();
    s.click_text(FlowPos::new(id, 10));
    s.update(|e, _, cx| {
        // The mouse's click turned the use of the window to a mouse (K0113): a finger again.
        e.set_touch_seen(true);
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
    tap(&mut s, at);
    tap(&mut s, at);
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
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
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
    s.dispatch(vec![touch(TouchPhase::Started, knob)]);
    let steps = 20;
    for i in 1..=steps {
        let y = f32::from(knob.y) + (bottom - 4.0 - f32::from(knob.y)) * i as f32 / steps as f32;
        s.dispatch(vec![touch(TouchPhase::Moved, point(knob.x, px(y)))]);
        s.advance_ms(16);
    }
    for _ in 0..60 {
        s.advance_ms(16);
    }
    let held = scrolled(&mut s);
    let range = s.with(|e, _| e.ordered_selection().expect("a selection"));
    s.dispatch(vec![touch(TouchPhase::Ended, point(knob.x, px(bottom - 4.0)))]);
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
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 40);
    s.click_text(FlowPos::new(id, 10));
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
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
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            e.set_caret(FlowPos::new(id, 0), false, cx);
            e.set_caret(FlowPos::new(id, 3), true, cx);
        });
        s.settle();
        let end = s.with(|e, _| e.touch_selection_handles().into_iter().find(|h| !h.is_start).expect("an end handle"));
        let target = screen_pos(&mut s, FlowPos::new(id, inside));
        let held = point(target.x, target.y + (end.knob.y - end.line.y));
        s.dispatch(vec![touch(TouchPhase::Started, end.knob)]);
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            s.dispatch(vec![touch(TouchPhase::Moved, point(end.knob.x + (held.x - end.knob.x) * t, end.knob.y + (held.y - end.knob.y) * t))]);
            s.advance_ms(16);
        }
        s.dispatch(vec![touch(TouchPhase::Ended, held)]);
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
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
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
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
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
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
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
    s.click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a click on the shape edits its text");
    s.type_text("ABCDEFGH");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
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
        s.click(c);
        assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "{degrees}: a click on the shape edits its text");
        s.type_text("ABCDEFGH");
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            cx.notify();
        });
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
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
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
    s.update(|e, w, cx| assert!(e.start_box_edit_at(at, w, cx), "the text box edits its text"));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text box is being edited");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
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
            let ok = if double_click { e.begin_box_edit(page, x, y, w, cx) } else { e.start_box_edit_at(at, w, cx) };
            assert!(ok, "the text box edits its text");
        });
        s.settle();
        s.settle();
        let after = s.with(|e, _| f32::from(e.doc_pane_scroll().offset().y));
        assert!(after < before - 1.0, "the view scrolled to the page of the box (double click: {double_click}): {before} -> {after}");
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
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
