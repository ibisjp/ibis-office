// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #366 (the test design `tasks/doc/test-design/issue-366-shape-click.md`, the user's rule in issues F238): a click on a shape with no letters selects it (white
//! handles: Delete removes it); a click on the letters of a shape edits them there; a click beside them selects; a double click edits; a text box (and a slide's placeholder)
//! is edited by one click anywhere in it. One decision (`shell::shape_click`) for the three screens. The sheet's and the slide's are here; the document's are in
//! `ibis-office-docx/src/tests/scenario_issue366.rs`.
use super::Scenario;
use crate::shell::shape_click::{ClickAnswer, ClickKind, InGroup, Letters, ShapeClick, decide_shape_click};
use crate::shell::shape_items::new_shape;
use ibis_doc_model::{Command, EmuRect, ShapeKind, TextBody};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue366_t1_the_reporters_steps_delete_the_shape", t1_reporters_steps as fn()),
        ("shell::issue366_t2_every_empty_shape_is_selected_by_one_click", t2_every_empty_shape),
        ("shell::issue366_t3_shapes_with_no_letters_are_selected", t3_no_letters),
        ("shell::issue366_t4_a_double_click_edits_an_empty_shape", t4_double_click),
        ("shell::issue366_t5_one_click_on_the_letters_edits_at_the_point", t5_on_the_letters),
        ("shell::issue366_t6_one_click_beside_the_letters_selects", t6_beside_the_letters),
        ("shell::issue366_t7_two_lines_short_line_and_line_gap", t7_two_lines),
        ("shell::issue366_t8_a_text_box_is_edited_by_one_click_anywhere_inside", t8_text_box),
        ("shell::issue366_t9_the_ways_between_white_and_light_blue", t9_white_and_blue),
        ("shell::issue366_t10_a_click_in_a_group", t10_group),
        ("shell::issue366_t11_turned_and_flipped_shapes_are_judged_where_drawn", t11_turned),
        ("shell::issue366_t12_vertical_text", t12_vertical),
        ("shell::issue366_t13_placeholders", t13_placeholders),
        ("shell::issue366_t14_shift_and_ctrl_clicks_only_select", t14_additive),
        ("shell::issue366_t15_a_drag_from_the_letters_moves_the_shape", t15_drag_moves),
        ("shell::issue366_t16_a_drag_in_edited_text_selects_letters", t16_drag_selects_letters),
        ("shell::issue366_t17_taps_follow_the_same_rule", t17_taps),
        ("shell::issue366_t18_kinds_without_text_keep_their_clicks", t18_no_text_kinds),
        ("shell::issue366_t19_keys_on_white_and_light_blue", t19_keys),
        ("shell::issue366_t20_the_three_screens_answer_alike", t20_three_screens),
        ("shell::issue366_t21_one_function_decides_what_a_click_on_a_shape_does", t21_one_function),
        ("shell::issue366_t22_the_decision_table", t22_decision_table),
        ("shell::issue366_t24_the_cursor_tells_what_a_click_does", t24_cursor),
        ("shell::issue366_t25_entering_the_edit_is_not_an_edit", t25_not_an_edit),
        ("shell::issue366_t26_zoom_keeps_the_answer", t26_zoom),
        ("shell::issue366_t27_saved_and_reopened_shapes", t27_saved),
    ]
}

const KINDS: [(&str, ibis_formats::Kind); 2] = [("sheet", ibis_formats::Kind::Workbook), ("slide", ibis_formats::Kind::Presentation)];

/// What a shape holds.
#[derive(Clone, Copy)]
enum Holds<'a> {
    /// A shape as Office inserts it (an empty body, centred in the middle) with `text` in it.
    Shape(&'a str),
    /// A shape with no text body at all.
    NoBody,
    /// A text box with `text` (top left, as one is drawn).
    TextBox(&'a str),
}

/// A new file of `kind` with one shape of preset `preset` holding `holds` at a known place (189 x 63 pt), nothing selected, at 100 %.
fn with_shape(kind: ibis_formats::Kind, preset: &str, holds: Holds) -> (Scenario, usize) {
    let mut s = Scenario::start_view();
    let index = s.update(|e, w, cx| {
        e.new_file(kind, w, cx);
        e.zoom = Some(1.);
        let mut shape = new_shape(e.document.ids().new_shape_id(), preset, EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
        match holds {
            Holds::Shape(text) => {
                if let ShapeKind::Auto(a) = &mut shape.kind
                    && let Some(b) = a.text.as_mut()
                {
                    b.set_text(text);
                }
            }
            Holds::NoBody => {
                if let ShapeKind::Auto(a) = &mut shape.kind {
                    a.text = None;
                }
            }
            Holds::TextBox(text) => {
                let mut body = TextBody::default();
                body.set_text(text);
                shape.kind = ShapeKind::TextBox(body);
            }
        }
        let at = e.slide().shapes.len();
        e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
        e.set_selection(Vec::new());
        at
    });
    s.settle();
    (s, index)
}

fn editing(s: &mut Scenario) -> bool {
    s.with(|e, _| e.text_editing().is_some())
}

fn selected(s: &mut Scenario) -> usize {
    s.with(|e, _| e.selected_ids().len())
}

fn text_of(s: &mut Scenario, me: usize) -> String {
    s.with(|e, _| e.slide().shapes[me].text_body().map(|b| b.text()).unwrap_or_default())
}

/// The window's point at (`fx`, `fy`) of the shape's frame (0 its left or top, 1 its right or bottom), before any turn.
fn in_frame(s: &mut Scenario, me: usize, fx: f32, fy: f32) -> (f32, f32) {
    s.with(|e, _| {
        let f = e.slide().shapes[me].frame;
        let l = e.slide_layout().expect("laid out");
        let x = f.x + (f.width as f32 * fx) as i64;
        let y = f.y + (f.height as f32 * fy) as i64;
        (f32::from(l.origin.x + l.to_px(x)), f32::from(l.origin.y + l.to_px(y)))
    })
}

/// A point of the slide (EMU) in the window.
fn point_at(s: &mut Scenario, x: i64, y: i64) -> (f32, f32) {
    s.with(|e, _| {
        let l = e.slide_layout().expect("laid out");
        (f32::from(l.origin.x + l.to_px(x)), f32::from(l.origin.y + l.to_px(y)))
    })
}

/// The window's point of the middle of character `index` of paragraph `paragraph` of the shape, where it was painted (the shape not edited).
fn letter(s: &mut Scenario, me: usize, paragraph: usize, index: usize) -> (f32, f32) {
    s.settle();
    s.with(|e, _| {
        let id = e.slide().shapes[me].id;
        let drawn = e.resources.drawn_texts.get(id).expect("the shape's letters were painted");
        let paragraphs = drawn.paragraphs.borrow();
        let q = paragraphs[paragraph].borrow();
        let c = q.chars[index];
        let line = q.lines[c.line];
        q.to_window(c.x + c.advance / 2.0, line.top + line.height / 2.0)
    })
}

/// The box (left, right, top, bottom; the text's coordinates, the window's for an unturned shape) of line `line` of paragraph `paragraph`'s letters.
fn line_box(s: &mut Scenario, me: usize, paragraph: usize, line: usize) -> (f32, f32, f32, f32) {
    s.settle();
    s.with(|e, _| {
        let id = e.slide().shapes[me].id;
        let drawn = e.resources.drawn_texts.get(id).expect("the shape's letters were painted");
        let paragraphs = drawn.paragraphs.borrow();
        let q = paragraphs[paragraph].borrow();
        let l = q.lines[line];
        let chars = &q.chars[l.start..l.end];
        let left = chars.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
        let right = chars.iter().map(|c| c.x + c.advance).fold(f32::NEG_INFINITY, f32::max);
        (left, right, l.top, l.top + l.height)
    })
}

/// T1 (R2, R6): the reporter's steps. A new presentation, a rectangle, a click outside it, a click on its middle: it is selected (white), not edited, and Delete (Windows) or the
/// Mac's delete (Backspace) removes it.
fn t1_reporters_steps() {
    for key in ["delete", "backspace"] {
        for (name, kind) in KINDS {
            let (mut s, me) = with_shape(kind, "rect", Holds::Shape(""));
            let before = s.with(|e, _| e.slide().shapes.len());
            let outside = point_at(&mut s, 200_000, 3_500_000);
            s.click(outside);
            let middle = in_frame(&mut s, me, 0.5, 0.5);
            s.click(middle);
            assert!(!editing(&mut s), "{name} {key}: one click on the empty rectangle does not edit it");
            assert_eq!(selected(&mut s), 1, "{name} {key}: it is selected");
            s.key(key);
            assert_eq!(s.with(|e, _| e.slide().shapes.len()), before - 1, "{name} {key}: the key removed the shape");
        }
    }
}

/// The closed presets of ECMA-376 (the list read from the data).
fn closed_presets() -> Vec<String> {
    ibis_formats::preset_names().into_iter().filter(|n| ibis_formats::preset_geometry(n).is_some_and(|g| !crate::shell::shape_items::is_connector_geometry(&g))).collect()
}

/// T2 (R2; the whole list, for the morning's time): every closed preset with no letters is selected by one click on its middle, not edited, and takes no typing. All failures at once.
fn t2_every_empty_shape() {
    let presets = closed_presets();
    assert!(presets.len() >= 170, "{} closed presets", presets.len());
    let mut failures = Vec::new();
    for (name, kind) in KINDS {
        for preset in &presets {
            let (mut s, me) = with_shape(kind, preset, Holds::Shape(""));
            let middle = in_frame(&mut s, me, 0.5, 0.5);
            s.click(middle);
            if editing(&mut s) || selected(&mut s) != 1 {
                failures.push(format!("{name} {preset}: one click edited it or did not select it"));
                continue;
            }
            s.type_text("z");
            if !text_of(&mut s, me).is_empty() {
                failures.push(format!("{name} {preset}: the letter went in"));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

/// T3 (R2, D2): a shape with no text body, an empty one, line breaks only, white space only: one click selects.
fn t3_no_letters() {
    for (name, kind) in KINDS {
        for (what, holds) in [("no body", Holds::NoBody), ("empty", Holds::Shape("")), ("line breaks", Holds::Shape("\n\n")), ("spaces", Holds::Shape("   \u{3000}"))] {
            let (mut s, me) = with_shape(kind, "rect", holds);
            let middle = in_frame(&mut s, me, 0.5, 0.5);
            s.click(middle);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} {what}: one click selects the shape and does not edit it");
        }
    }
}

/// T4 (R5): a double click on an empty shape edits it (the letters typed go in); Esc goes back to white.
fn t4_double_click() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape(""));
        let middle = in_frame(&mut s, me, 0.5, 0.5);
        s.double_click(middle);
        assert!(editing(&mut s), "{name}: a double click edits the empty shape");
        s.type_text("ab");
        assert_eq!(text_of(&mut s, me), "ab", "{name}: the letters went in");
        s.key("escape");
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: Esc leaves it selected");
    }
}

/// T5 (R3): one click on "b" of "abc" edits the text with the caret beside "b" (the letter typed goes before or after it).
fn t5_on_the_letters() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let b = letter(&mut s, me, 0, 1);
        s.click(b);
        assert!(editing(&mut s), "{name}: one click on the letters edits them");
        s.type_text("x");
        let t = text_of(&mut s, me);
        assert!(t == "abxc" || t == "axbc", "{name}: the caret was where it was clicked: {t}");
    }
}

/// The points of the shape beside its letters (the shape's own text, one line, centred in the middle): left and right of the line, above and below it, the frame's inner corners.
fn beside_points(s: &mut Scenario, me: usize) -> Vec<(&'static str, (f32, f32))> {
    let (l, r, t, b) = line_box(s, me, 0, 0);
    let (fl, ft) = in_frame(s, me, 0.0, 0.0);
    let (fr, fb) = in_frame(s, me, 1.0, 1.0);
    let (mx, my) = ((l + r) / 2.0, (t + b) / 2.0);
    vec![
        ("left of the line", ((fl + l) / 2.0, my)),
        ("right of the line", ((fr + r) / 2.0, my)),
        ("above the line", (mx, (ft + t) / 2.0)),
        ("below the line", (mx, (fb + b) / 2.0)),
        ("the top left corner inside", (fl + 8.0, ft + 8.0)),
    ]
}

/// T6 (R4, D1): with "abc" in the shape, a click inside it but off the letters (the margins, above and below the line, beside it) selects it (white).
fn t6_beside_the_letters() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        for (what, at) in beside_points(&mut s, me) {
            let outside = point_at(&mut s, 200_000, 3_500_000);
            s.click(outside);
            s.click(at);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} {what} at {at:?}: one click beside the letters selects the shape");
        }
    }
}

/// T7 (R3, R4, D1 案 A): two lines, "abcdef" and "a": right of the short line (under the long one) selects; between the lines over both edits; under the last line selects.
fn t7_two_lines() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abcdef\na"));
        let (l0, r0, _, b0) = line_box(&mut s, me, 0, 0);
        let (l1, r1, t1, b1) = line_box(&mut s, me, 1, 0);
        let slop = crate::shell::shape_click::LETTER_SLOP_PX;
        let cases = [
            ("right of the short line", ((r1 + r0) / 2.0 + slop, (t1 + b1) / 2.0), false),
            ("between the lines", ((l0.max(l1) + r0.min(r1)) / 2.0, (b0 + t1) / 2.0), true),
            ("under the last line", ((l1 + r1) / 2.0, b1 + slop + 2.0), false),
        ];
        for (what, at, edits) in cases {
            let outside = point_at(&mut s, 200_000, 3_500_000);
            s.click(outside);
            s.click(at);
            assert_eq!(editing(&mut s), edits, "{name} {what} at {at:?}");
            s.key("escape");
        }
    }
}

/// T8 (R1): a text box (empty, one line, two lines) is edited by one click on its letters, beside them and at its inner corner.
fn t8_text_box() {
    for (name, kind) in KINDS {
        for text in ["", "abc", "abc\nde"] {
            for (what, fx, fy) in [("the middle", 0.5, 0.5), ("the inner corner", 0.97, 0.9), ("the top left", 0.05, 0.12)] {
                let (mut s, me) = with_shape(kind, "rect", Holds::TextBox(text));
                let at = in_frame(&mut s, me, fx, fy);
                s.click(at);
                assert!(editing(&mut s), "{name} {text:?} {what}: one click in a text box edits it");
            }
        }
    }
}

/// T9 (R7): light blue to white by Esc and by a click on the frame's border; white to light blue by Enter.
fn t9_white_and_blue() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let b = letter(&mut s, me, 0, 1);
        s.click(b);
        assert!(editing(&mut s), "{name}: edited");
        s.key("escape");
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: Esc: white");
        s.key("enter");
        assert!(editing(&mut s), "{name}: Enter: light blue");
        let border = in_frame(&mut s, me, 0.5, 0.0);
        s.click(border);
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: a click on the border: white");
    }
}

/// T10 (R9, D5 案 A): a group of a rectangle with "abc" and an ellipse: one click on the letters selects the whole group (no edit); the next one on them selects the rectangle alone;
/// the third edits it.
fn t10_group() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let b = letter(&mut s, me, 0, 1);
        s.update(|e, _, cx| {
            let other = new_shape(e.document.ids().new_shape_id(), "ellipse", EmuRect::new(4_000_000, 1_000_000, 1_000_000, 800_000), &crate::shell::format::theme_ten(e));
            let at = e.slide().shapes.len();
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, other)] }], cx);
            let ids: Vec<_> = e.slide().shapes.iter().map(|sh| sh.id).collect();
            e.set_selection(ids);
            e.group_selected(cx);
            e.set_selection(Vec::new());
        });
        s.settle();
        let outside = point_at(&mut s, 200_000, 3_500_000);
        s.click(outside);
        s.click(b);
        assert!(!editing(&mut s) && selected(&mut s) >= 2, "{name}: the first click selects the group: {}", selected(&mut s));
        s.click(b);
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: the second selects the rectangle alone");
        s.click(b);
        assert!(editing(&mut s), "{name}: the third edits its letters");
    }
}

/// T11 (R10): a shape turned 30° and one flipped, with "abc": a click on the drawn "b" edits, a click inside it off the drawn letters selects.
fn t11_turned() {
    for (name, kind) in KINDS {
        for (variant, rotation, flip_h) in [("turned", 1_800_000, false), ("flipped", 0, true)] {
            let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
            s.update(|e, _, cx| {
                let slide = e.current_slide;
                let id = e.slide().shapes[me].id;
                e.run(vec![Command::SetTransform { slide, shape: id, rotation, flip_h, flip_v: false }], cx);
                e.set_selection(Vec::new());
            });
            let b = letter(&mut s, me, 0, 1);
            s.click(b);
            assert!(editing(&mut s), "{name} {variant}: a click on the drawn letter edits");
            s.key("escape");
            let outside = point_at(&mut s, 200_000, 3_500_000);
            s.click(outside);
            // Off the letters along the drawn line: the middle of the frame moved a quarter of the width along the text's own x.
            let off = s.with(|e, _| {
                let id = e.slide().shapes[me].id;
                let drawn = e.resources.drawn_texts.get(id).expect("painted");
                let paragraphs = drawn.paragraphs.borrow();
                let q = paragraphs[0].borrow();
                let l = q.lines[0];
                let right = q.chars.iter().map(|c| c.x + c.advance).fold(f32::NEG_INFINITY, f32::max);
                q.to_window(right + 40.0, l.top + l.height / 2.0)
            });
            s.click(off);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} {variant}: a click inside off the drawn letters selects");
        }
    }
}

/// T12 (R11): vertical text (East Asian, two lines): a click on a drawn letter edits, a click in the shape off the columns selects.
fn t12_vertical() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("あい\nう"));
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            let id = e.slide().shapes[me].id;
            let mut body = e.slide().shapes[me].text_body().cloned().expect("a body");
            body.vertical = true;
            body.vertical_kind = ibis_doc_model::VerticalKind::EastAsian;
            e.run(vec![Command::SetTextBody { slide, shape: id, body }], cx);
            e.set_selection(Vec::new());
        });
        let a = letter(&mut s, me, 0, 0);
        s.click(a);
        assert!(editing(&mut s), "{name}: a click on a vertical letter edits");
        s.key("escape");
        let outside = point_at(&mut s, 200_000, 3_500_000);
        s.click(outside);
        let corner = in_frame(&mut s, me, 0.04, 0.1);
        s.click(corner);
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: a click off the columns selects");
    }
}

/// T13 (R12, D3 案 A): the empty title and subtitle of a new presentation's first slide (their prompts shown) are edited by one click, as a text box.
fn t13_placeholders() {
    let mut s = Scenario::start_view();
    // The whole slide at 100 % is in the window (1 280 px wide at 96 px/in, #431): in the default window the point below was outside it.
    s.size(1700., 1100.);
    s.update(|e, w, cx| {
        e.new_file(ibis_formats::Kind::Presentation, w, cx);
        e.zoom = Some(1.);
    });
    s.settle();
    let placeholders: Vec<usize> = s.with(|e, _| e.slide().shapes.iter().enumerate().filter(|(_, sh)| e.slide().placeholders.contains_key(&sh.id)).map(|(i, _)| i).collect());
    assert!(!placeholders.is_empty(), "the new slide has placeholders");
    for me in placeholders {
        let outside = point_at(&mut s, 50_000, 50_000);
        s.click(outside);
        let at = in_frame(&mut s, me, 0.9, 0.85);
        assert!(s.with(|e, _| e.workspace_bounds.is_some_and(|b| b.contains(&gpui_kit::point(gpui_kit::px(at.0), gpui_kit::px(at.1))))), "placeholder {me}: the point {at:?} is on screen");
        s.click(at);
        assert!(editing(&mut s), "placeholder {me}: one click in it edits it");
        s.key("escape");
    }
}

/// T14 (R13): Shift and Ctrl (⌘) clicks add a shape to the selection or take it out, and never edit, on the letters, in a text box or on an empty shape.
fn t14_additive() {
    for (name, kind) in KINDS {
        for modifier in ["shift", "platform"] {
            let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
            let b = letter(&mut s, me, 0, 1);
            let mut m = gpui_kit::Modifiers::default();
            if modifier == "shift" {
                m.shift = true;
            } else {
                m.platform = true;
            }
            s.dispatch_click_with(b, m);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} {modifier}: the click on the letters adds the shape and does not edit");
            s.dispatch_click_with(b, m);
            assert!(!editing(&mut s) && selected(&mut s) == 0, "{name} {modifier}: a second one takes it out");
        }
    }
}

/// T15 (R14, D9): a press on the letters of a shape not selected and a drag moves the shape: no edit, no letters selected, one undo puts it back.
fn t15_drag_moves() {
    for (name, kind) in KINDS {
        for holds in [Holds::Shape("abc"), Holds::TextBox("abc")] {
            let (mut s, me) = with_shape(kind, "rect", holds);
            let before = s.with(|e, _| e.slide().shapes[me].frame);
            let b = letter(&mut s, me, 0, 1);
            s.drag(b, (b.0 + 30.0, b.1 + 20.0));
            assert!(!editing(&mut s), "{name}: the drag did not edit");
            let after = s.with(|e, _| e.slide().shapes[me].frame);
            assert!(after.x != before.x && after.y != before.y, "{name}: the shape moved");
            s.key("cmd-z");
            assert_eq!(s.with(|e, _| e.slide().shapes[me].frame), before, "{name}: one undo put it back");
        }
    }
}

/// T16 (R14): in a shape whose text is edited, a drag over the letters selects them and the shape stays.
fn t16_drag_selects_letters() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abcdef"));
        let a = letter(&mut s, me, 0, 0);
        let e = letter(&mut s, me, 0, 4);
        let before = s.with(|e, _| e.slide().shapes[me].frame);
        s.click(a);
        assert!(editing(&mut s), "{name}: edited");
        s.drag(a, e);
        assert!(editing(&mut s), "{name}: still edited");
        assert_eq!(s.with(|e, _| e.slide().shapes[me].frame), before, "{name}: the shape stayed");
        let range = s.with(|e, _| e.text_editing().map(|t| t.anchor.abs_diff(t.caret)));
        assert!(range.is_some_and(|r| r >= 3), "{name}: letters are selected: {range:?}");
    }
}

/// T17 (R15): a tap is a click: on an empty shape it selects, on the letters it edits, beside them it selects.
fn t17_taps() {
    for (name, kind) in KINDS {
        {
            let (mut s, me) = with_shape(kind, "rect", Holds::Shape(""));
            let middle = in_frame(&mut s, me, 0.5, 0.5);
            s.tap(middle);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: a tap on an empty shape selects it");
        }
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let beside = beside_points(&mut s, me)[0].1;
        s.tap(beside);
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: a tap beside the letters selects");
        let outside = point_at(&mut s, 200_000, 3_500_000);
        s.tap(outside);
        let b = letter(&mut s, me, 0, 1);
        s.tap(b);
        assert!(editing(&mut s), "{name}: a tap on the letters edits");
    }
}

/// T18 (R16): a line is selected by a click and not edited by a double click.
fn t18_no_text_kinds() {
    for (name, kind) in KINDS {
        let (mut s, _) = with_shape(kind, "rect", Holds::Shape(""));
        let line = s.update(|e, _, cx| {
            let stroke = ibis_doc_model::Stroke::solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0x2f528f)), 38_100);
            let shape = ibis_doc_model::Shape::new(e.document.ids().new_shape_id(), EmuRect::new(1_000_000, 2_500_000, 2_400_000, 800_000), ShapeKind::Line(stroke));
            let at = e.slide().shapes.len();
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
            e.set_selection(Vec::new());
            at
        });
        s.settle();
        let on = in_frame(&mut s, line, 0.5, 0.5);
        s.click(on);
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: a click selects the line");
        s.double_click(on);
        assert!(!editing(&mut s), "{name}: a double click does not edit a line");
    }
}

/// T19 (R6, R17): white: the arrow key moves the shape, typing goes nowhere, Delete removes it; light blue: Delete takes a letter and the shape stays.
fn t19_keys() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let beside = beside_points(&mut s, me)[0].1;
        s.click(beside);
        assert!(!editing(&mut s), "{name}: white");
        let before = s.with(|e, _| e.slide().shapes[me].frame);
        s.key("right");
        assert!(s.with(|e, _| e.slide().shapes[me].frame.x) > before.x, "{name}: the arrow moved the white shape");
        s.type_text("z");
        assert_eq!(text_of(&mut s, me), "abc", "{name}: typing went nowhere");
        let b = letter(&mut s, me, 0, 1);
        s.click(b);
        assert!(editing(&mut s), "{name}: light blue");
        s.key("delete");
        let n = s.with(|e, _| e.slide().shapes.len());
        assert_eq!(text_of(&mut s, me).chars().count(), 2, "{name}: Delete took a letter");
        s.key("escape");
        s.key("delete");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), n - 1, "{name}: Delete removed the white shape");
    }
}

/// T21 (R8): the views of the three screens do not decide on their own that a click edits a shape's text: in their press and release functions, every start of an edit is in the
/// arm of `ClickAnswer::EditText` of the one decision, and no `click_count` test starts one.
fn t21_one_function() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // (file, the functions of the press and the release, the calls that start an edit)
    let places: [(&str, &[&str], &[&str]); 4] = [
        ("ibis-office-pptx/src/slide_view.rs", &["fn on_slide_down(", "fn on_drag_end("], &["begin_text_edit("]),
        ("ibis-office-shell/src/editor.rs", &["fn on_shape_down(", "fn on_pointer_up("], &["begin_edit("]),
        ("ibis-office-docx/src/doc_ui.rs", &["fn on_page_down_one(", ".on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| {"], &["start_box_edit_at(", "begin_box_edit_or_handle(", "begin_box_edit("]),
        ("ibis-office-docx/src/text_box_panel.rs", &["pub fn begin_shape_drag(", "pub fn end_shape_drag("], &["start_box_edit_at(", "begin_box_edit("]),
    ];
    let mut wrong = Vec::new();
    for (file, functions, starts) in places {
        let text = std::fs::read_to_string(root.join(file)).expect("the source");
        for f in functions {
            let at = text.find(f).unwrap_or_else(|| panic!("{file}: {f} not found"));
            // The body: to the next function of the impl (a line starting `    fn ` or `    pub`), or 120 lines.
            let body: Vec<&str> = text[at..].lines().take(260).collect();
            let end = body.iter().skip(1).position(|l| l.starts_with("    fn ") || l.starts_with("    pub fn ") || l.starts_with("    pub(crate) fn ")).map_or(body.len(), |i| i + 1);
            let body = &body[..end];
            for (i, line) in body.iter().enumerate() {
                // A new text box placed by the text box tool (`is_new`: `(id, true`) is not a click on a shape.
                if starts.iter().any(|s| line.contains(s)) && !line.trim_start().starts_with("//") && !line.contains("(id, true") {
                    let window = body[i.saturating_sub(4)..=i].join("\n");
                    if !window.contains("ClickAnswer::EditText") {
                        wrong.push(format!("{file} {f}: an edit starts outside the answer EditText: {}", line.trim()));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T22 (R1 to R16): the decision for every kind × letters × border × modifier × clicks × group.
fn t22_decision_table() {
    let kinds = [ClickKind::TextBox, ClickKind::Placeholder, ClickKind::Shape, ClickKind::NoText];
    let letters = [Letters::None, Letters::Beside, Letters::On];
    let groups = [InGroup::No, InGroup::GroupNotSelected, InGroup::GroupSelected];
    let mut n = 0;
    for kind in kinds {
        for l in letters {
            for on_border in [false, true] {
                for additive in [false, true] {
                    for clicks in [1, 2] {
                        for group in groups {
                            let got = decide_shape_click(ShapeClick { kind, letters: l, on_border, additive, clicks, group });
                            let want = if additive {
                                ClickAnswer::ToggleSelection
                            } else if group == InGroup::GroupNotSelected {
                                ClickAnswer::SelectGroup
                            } else if group == InGroup::GroupSelected {
                                ClickAnswer::SelectMember
                            } else if on_border || kind == ClickKind::NoText {
                                ClickAnswer::Select
                            } else if matches!(kind, ClickKind::TextBox | ClickKind::Placeholder) || clicks == 2 || l == Letters::On {
                                ClickAnswer::EditText
                            } else {
                                ClickAnswer::Select
                            };
                            assert_eq!(got, want, "{kind:?} {l:?} border={on_border} additive={additive} clicks={clicks} {group:?}");
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(n, 4 * 3 * 2 * 2 * 2 * 3);
}

/// T25 (R18): entering the edit by a click and leaving it by Esc add no undo step; a letter typed is one.
fn t25_not_an_edit() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
        let steps = s.with(|e, _| e.document.undo_len());
        let b = letter(&mut s, me, 0, 1);
        s.click(b);
        assert!(editing(&mut s), "{name}");
        s.key("escape");
        assert_eq!(s.with(|e, _| e.document.undo_len()), steps, "{name}: no step for entering and leaving");
        s.key("enter");
        s.type_text("x");
        s.key("escape");
        s.key("cmd-z");
        assert_eq!(text_of(&mut s, me), "abc", "{name}: one undo takes the letter typed away");
    }
}

/// T26 (R3, R4): at 50 %, 100 % and 200 % a click on the letters edits and one beside them selects.
fn t26_zoom() {
    for (name, kind) in KINDS {
        for zoom in [0.5, 1.0, 2.0] {
            let (mut s, me) = with_shape(kind, "rect", Holds::Shape("abc"));
            s.update(|e, _, cx| {
                e.zoom = Some(zoom);
                cx.notify();
            });
            s.settle();
            let b = letter(&mut s, me, 0, 1);
            s.click(b);
            assert!(editing(&mut s), "{name} {zoom}: on the letters");
            s.key("escape");
            let outside = point_at(&mut s, 200_000, 3_500_000);
            s.click(outside);
            let beside = beside_points(&mut s, me)[1].1;
            s.click(beside);
            assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} {zoom}: beside the letters");
        }
    }
}

/// T27 (R1 to R5): saved and opened again, the shapes answer alike: an empty shape is selected, the letters of one are edited, a text box is edited beside its letters.
fn t27_saved() {
    for (name, kind, ext) in [("sheet", ibis_formats::Kind::Workbook, "xlsx"), ("slide", ibis_formats::Kind::Presentation, "pptx")] {
        let (mut s, _) = with_shape(kind, "rect", Holds::Shape(""));
        s.update(|e, _, cx| {
            let theme = crate::shell::format::theme_ten(e);
            let mut lettered = new_shape(e.document.ids().new_shape_id(), "rect", EmuRect::new(1_000_000, 2_200_000, 2_400_000, 800_000), &theme);
            if let ShapeKind::Auto(a) = &mut lettered.kind
                && let Some(b) = a.text.as_mut()
            {
                b.set_text("abc");
            }
            let mut body = TextBody::default();
            body.set_text("abc");
            let text_box = ibis_doc_model::Shape::new(e.document.ids().new_shape_id(), EmuRect::new(1_000_000, 3_400_000, 2_400_000, 800_000), ShapeKind::TextBox(body));
            let at = e.slide().shapes.len();
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, lettered), (at + 1, text_box)] }], cx);
        });
        let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("issue366-saved.{ext}"));
        s.update(|e, w, _| e.save_to(path.clone(), w)).expect("saved");
        drop(s);
        let mut s = Scenario::open(path.to_str().unwrap());
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.zoom = Some(1.);
            e.set_selection(Vec::new());
            cx.notify();
        });
        s.settle();
        let shapes = s.with(|e, _| e.slide().shapes.len());
        let (empty, lettered, text_box) = (shapes - 3, shapes - 2, shapes - 1);
        let middle = in_frame(&mut s, empty, 0.5, 0.5);
        s.click(middle);
        assert!(!editing(&mut s), "{name}: the empty shape is selected");
        let b = letter(&mut s, lettered, 0, 1);
        s.click(b);
        assert!(editing(&mut s), "{name}: the letters are edited");
        s.key("escape");
        let corner = in_frame(&mut s, text_box, 0.95, 0.85);
        s.click(corner);
        assert!(editing(&mut s), "{name}: the text box is edited beside its letters");
    }
}

/// The window point of the middle of character `index` of paragraph 0 of shape `id`, on any of the three screens.
fn letter_of_id(s: &mut Scenario, id: u64, index: usize) -> (f32, f32) {
    s.settle();
    s.with(|e, _| {
        let drawn = e.resources.drawn_texts.get(ibis_doc_model::ShapeId(id)).expect("the shape's letters were painted");
        let paragraphs = drawn.paragraphs.borrow();
        let q = paragraphs[0].borrow();
        let c = q.chars[index];
        let line = q.lines[c.line];
        q.to_window(c.x + c.advance / 2.0, line.top + line.height / 2.0)
    })
}

/// Inserts a shape by dragging `menu` on `kind` and returns its frame and new id.
fn drag_new(s: &mut Scenario, kind: ibis_formats::Kind, menu: &str, a: (f32, f32), b: (f32, f32)) -> (u64, (f32, f32, f32, f32)) {
    let before: Vec<u64> = super::k0142_gestures::placed(s).into_iter().map(|p| p.id).collect();
    let frame = super::k0142_gestures::drag_in(s, kind, menu, a, b);
    let id = super::k0142_gestures::placed(s).into_iter().map(|p| p.id).find(|id| !before.contains(id)).expect("a new shape was placed");
    (id, frame)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScreenState {
    None,
    White,
    LightBlue,
}

fn screen_state(s: &mut Scenario) -> ScreenState {
    if super::k0142_gestures::editing_text(s) {
        ScreenState::LightBlue
    } else if super::k0142_gestures::white(s) {
        ScreenState::White
    } else {
        ScreenState::None
    }
}

/// T20 (R8): representative steps of T2, T5, T6, T8, T14 and T15 run on the document, the sheet and the slide give the exact same answer table (None / White / LightBlue).
fn t20_three_screens() {
    use super::k0142_gestures::{SCREENS, deselect, frame_of, placed, screen};
    let expected: Vec<(&str, ScreenState)> = vec![
        ("deselected", ScreenState::None),
        ("T2 empty shape 1-click", ScreenState::White),
        ("T5 lettered shape 1-click on letters", ScreenState::LightBlue),
        ("T6 lettered shape 1-click beside letters", ScreenState::White),
        ("T14 shift-click on letters", ScreenState::White),
        ("T15 drag from letters", ScreenState::White),
        ("T8 text box 1-click beside letters", ScreenState::LightBlue),
    ];
    let mut tables: Vec<(&str, Vec<(&str, ScreenState)>)> = Vec::new();
    for (name, kind) in SCREENS {
        let mut s = screen(kind);
        let (rect_id, _) = drag_new(&mut s, kind, "shape.rect", (0.0, 0.0), (200.0, 100.0));
        deselect(&mut s);
        let mut answers = Vec::new();
        answers.push(("deselected", screen_state(&mut s)));

        // T2: 1-click on an empty shape -> White.
        let (x, y, w, h) = frame_of(&mut s, kind, rect_id);
        s.click((x + w / 2.0, y + h / 2.0));
        s.settle();
        answers.push(("T2 empty shape 1-click", screen_state(&mut s)));

        // Put "abc" in the rectangle by double-clicking it.
        let (x, y, w, h) = frame_of(&mut s, kind, rect_id);
        s.double_click((x + w / 2.0, y + h / 2.0));
        s.settle();
        s.type_text("abc");
        deselect(&mut s);

        // T5: 1-click on letter 'b' -> LightBlue.
        let b = letter_of_id(&mut s, rect_id, 1);
        s.click(b);
        s.settle();
        answers.push(("T5 lettered shape 1-click on letters", screen_state(&mut s)));

        // T6: 1-click inside the shape beside the letters -> White.
        deselect(&mut s);
        let (x, y, w, h) = frame_of(&mut s, kind, rect_id);
        s.click((x + w - 12.0, y + h - 12.0));
        s.settle();
        answers.push(("T6 lettered shape 1-click beside letters", screen_state(&mut s)));

        // T14: Shift+click on the letters -> White (no edit).
        deselect(&mut s);
        let b = letter_of_id(&mut s, rect_id, 1);
        s.shift_click(b);
        s.settle();
        answers.push(("T14 shift-click on letters", screen_state(&mut s)));

        // T15: drag from the letters of an unselected shape -> moves the shape, White (no edit).
        deselect(&mut s);
        let b = letter_of_id(&mut s, rect_id, 1);
        let before = placed(&mut s).into_iter().find(|p| p.id == rect_id).expect("rect before drag");
        s.drag(b, (b.0 + 24.0, b.1 + 16.0));
        s.settle();
        let after = placed(&mut s).into_iter().find(|p| p.id == rect_id).expect("rect after drag");
        assert!(after.x != before.x || after.y != before.y, "{name}: T15 drag from letters moved the shape ({before:?} -> {after:?})");
        answers.push(("T15 drag from letters", screen_state(&mut s)));

        // T8: text box 1-click beside its letters -> LightBlue.
        deselect(&mut s);
        let (tb_id, _) = drag_new(&mut s, kind, "insert.text-box", (0.0, 140.0), (200.0, 240.0));
        s.type_text("abc");
        deselect(&mut s);
        let (tx, ty, tw, th) = frame_of(&mut s, kind, tb_id);
        s.click((tx + tw - 12.0, ty + th - 12.0));
        s.settle();
        answers.push(("T8 text box 1-click beside letters", screen_state(&mut s)));

        assert_eq!(answers, expected, "{name}: answers do not match the expected table");
        tables.push((name, answers));
    }
    for (name, answers) in &tables[1..] {
        assert_eq!(answers, &tables[0].1, "{name} disagrees with {}", tables[0].0);
    }
}

/// T24 (R17, D10): on all three screens, a white empty shape shows the move cursor inside; a white lettered shape shows the I beam over its letters (where one click edits)
/// and the move cursor beside them and on the frame; a white text box shows the I beam inside (over and beside letters) and the move cursor on the frame.
/// The cursor uses the same `decide_shape_click` function as a click (`shape_click::body_edits_predicate`).
fn t24_cursor() {
    use super::k0142_gestures::{SCREENS, cursor_at, screen, white};
    use crate::shell::cursor_place::CursorPlace;

    // Rule check: `body_edits_predicate` calls `decide_shape_click`, and the three screens pass it to `selected_shape_region`.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let shape_click_src = std::fs::read_to_string(root.join("ibis-office-shell/src/shape_click.rs")).expect("shape_click.rs");
    let pred_at = shape_click_src.find("pub fn body_edits_predicate(").expect("body_edits_predicate");
    assert!(shape_click_src[pred_at..].contains("decide_shape_click("), "body_edits_predicate must delegate to decide_shape_click");
    for file in ["ibis-office-pptx/src/slide_view.rs", "ibis-office-shell/src/workspace.rs", "ibis-office-docx/src/text_box_panel.rs"] {
        let src = std::fs::read_to_string(root.join(file)).expect(file);
        assert!(src.contains("body_edits_predicate("), "{file} must pass body_edits_predicate to selected_shape_region");
    }

    let move_cur = CursorPlace::Move.cursor();
    let text_cur = CursorPlace::Text.cursor();
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        let mut s = screen(kind);
        // 1. White empty rectangle: move cursor in the middle and on the frame.
        let (rect_id, (x, y, w, h)) = drag_new(&mut s, kind, "shape.rect", (0.0, 0.0), (200.0, 100.0));
        assert!(white(&mut s), "{name}: empty rect is white after drag");
        for (where_, at, want) in [
            ("empty rect middle", (x + w / 2.0, y + h / 2.0), move_cur),
            ("empty rect frame", (x, y + h / 4.0), move_cur),
        ] {
            let got = cursor_at(&mut s, at);
            if got != want {
                wrong.push(format!("{name} {where_}: {got:?}, want {want:?}"));
            }
        }

        // 2. White lettered rectangle: I beam on its letters, move cursor beside them and on the frame.
        s.double_click((x + w / 2.0, y + h / 2.0));
        s.settle();
        s.type_text("abc");
        s.key("escape");
        s.settle();
        assert!(white(&mut s), "{name}: lettered rect is white after Esc");
        let b = letter_of_id(&mut s, rect_id, 1);
        for (where_, at, want) in [
            ("lettered rect on letters", b, text_cur),
            ("lettered rect beside letters", (x + w - 12.0, y + h - 12.0), move_cur),
            ("lettered rect frame", (x, y + h / 4.0), move_cur),
        ] {
            let got = cursor_at(&mut s, at);
            if got != want {
                wrong.push(format!("{name} {where_}: {got:?}, want {want:?}"));
            }
        }

        // 3. White text box: I beam over and beside its letters, move cursor on the frame.
        let (tb_id, (tx, ty, tw, th)) = drag_new(&mut s, kind, "insert.text-box", (0.0, 140.0), (200.0, 240.0));
        s.type_text("abc");
        s.key("escape");
        s.settle();
        assert!(white(&mut s), "{name}: text box is white after Esc");
        let tb_b = letter_of_id(&mut s, tb_id, 1);
        for (where_, at, want) in [
            ("text box on letters", tb_b, text_cur),
            ("text box beside letters", (tx + tw - 12.0, ty + th - 12.0), text_cur),
            ("text box frame", (tx, ty + th / 4.0), move_cur),
        ] {
            let got = cursor_at(&mut s, at);
            if got != want {
                wrong.push(format!("{name} {where_}: {got:?}, want {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "T24 cursor mismatches:\n{}", wrong.join("\n"));
}

