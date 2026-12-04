// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140 D8 (design: `tasks/doc/test-design/K0140-panel-input-double-commit.md`): the rectangle a text on a shape, a text box, a slide or a sheet gives the input method (`bounds_for_range`) is that of the character the
//! input method asks about, as the document's body gives it, so the candidate window opens under the clause being converted and not always at the end of the text (the box gave the caret at the end whatever was asked,
//! the candidates came over the text that was typed). One function, `composing_bounds`, for the three formats.
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::format::with_format;
use crate::shell::scenario::Scenario;
use gpui_kit::{Bounds, Pixels};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_d8_candidate_rect_follows_the_asked_character_docx_text_box", docx_box),
        ("shell::k0140_d8_candidate_rect_follows_the_asked_character_pptx_text_box", pptx_box),
        ("shell::k0140_d8_candidate_rect_follows_the_asked_character_xlsx_text_box", xlsx_box),
        ("shell::k0140_d8_one_function_for_the_three_formats", one_function),
        ("shell::k0140_d8_the_input_method_entrances_of_a_shape_text_are_the_same_in_the_three_formats", entrances),
    ]
}

const A: &str = "\u{3042}\u{3044}\u{3046}\u{3048}\u{304a}"; // i18n-ok: Japanese IME composition fixture (five characters).

/// Five characters are composed; the rectangle asked for the first is left of the one asked for the last, on the same line, each a line tall, and the one for a middle clause is between them.
fn check(s: &mut Scenario, what: &str) {
    let n = A.encode_utf16().count();
    s.update(|e, w, cx| with_format!(e, replace_and_mark_text_in_range(e, None, A, Some(n..n), w, cx)));
    s.settle();
    let at = |s: &mut Scenario, i: usize| -> Bounds<Pixels> { s.update(|e, w, cx| with_format!(e, bounds_for_range(e, i..i + 1, Default::default(), w, cx))).unwrap_or_else(|| panic!("{what}: no rectangle for {i}")) };
    let (first, mid, last) = (at(s, 0), at(s, 2), at(s, n - 1));
    let x = |b: Bounds<Pixels>| f32::from(b.origin.x);
    let y = |b: Bounds<Pixels>| f32::from(b.origin.y);
    assert!(x(first) < x(mid) && x(mid) < x(last), "{what}: the rectangle follows the asked character: {first:?} {mid:?} {last:?}");
    assert!((y(first) - y(last)).abs() < 1.0 && f32::from(first.size.height) > 4.0, "{what}: the same line, a line tall: {first:?} {last:?}");
    // The text composed is as wide as its characters: the first and the last are apart by about four of them.
    assert!(x(last) - x(first) > 4.0 * 4.0, "{what}: {first:?} {last:?}");
}

fn docx_box() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text box just made is edited");
    check(&mut s, "a text box of a document");
}

fn pptx_box() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.menu("pptx.new-slide");
    s.settle();
    s.menu("insert.text-box");
    s.settle();
    let at = s.with(|e, _| {
        let l = e.slide_layout().unwrap();
        (f32::from(l.origin.x) + 150.0, f32::from(l.origin.y) + 150.0)
    });
    s.drag(at, (at.0 + 220.0, at.1 + 90.0));
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    check(&mut s, "a text box of a slide");
}

fn xlsx_box() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    check(&mut s, "a text box of a sheet");
}

/// D8 (a source rule): the three formats give the rectangle through `composing_bounds`; none keeps a caret of its own for it (a text being edited, not a cell).
fn one_function() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (name, file) in [("docx", "ibis-office-docx/src/input.rs"), ("pptx", "ibis-office-pptx/src/lib.rs"), ("xlsx", "ibis-office-xlsx/src/lib.rs")] {
        let source = std::fs::read_to_string(root.join(file)).unwrap();
        let body = source.split("fn bounds_for_range(").nth(1).and_then(|rest| rest.split("\n    fn ").next()).or_else(|| source.split("fn doc_bounds_for_range(").nth(1)).unwrap_or_default();
        assert!(body.contains("composing_bounds(range)"), "{name}: the rectangle of a text being edited is `composing_bounds`");
        assert!(!body.contains("editor.caret_bounds()") && !body.lines().take(6).any(|l| l.contains("self.caret_bounds()")), "{name}: no caret of its own");
    }
}

/// D8 (a source rule): the input method's entrances to the text of a shape or a text box (its text, its selection, what is composed, the clauses, the end of the composition, a replacement, a composition started and where the
/// candidates open) are the shell's `input_*` functions and `composing_bounds` in the document, the slide and the sheet alike: no screen has a way of its own for a text on a shape (what differed was only the body a
/// shape without one is given: `text_edit::composing_body_as` and `edited_text` do it for the three).
fn entrances() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let wanted = ["input_text_for_range(", "input_selected_range(", "input_marked_range(", "input_set_clauses(", "input_unmark(", "input_replace(", "input_mark(", "composing_bounds("];
    for (name, file) in [("docx", "ibis-office-docx/src/input.rs"), ("pptx", "ibis-office-pptx/src/lib.rs"), ("xlsx", "ibis-office-xlsx/src/lib.rs")] {
        let source = std::fs::read_to_string(root.join(file)).unwrap();
        for entrance in wanted {
            assert!(source.contains(entrance), "{name}: the text of a shape goes through `{entrance}`");
        }
    }
    // The place of the composing text is asked again after the next frame, by every screen's composition (`ime_replace_and_mark`): not only by the body of a document.
    let input = std::fs::read_to_string(root.join("ibis-office-shell/src/input.rs")).unwrap();
    let body = input.split("fn ime_replace_and_mark(").nth(1).and_then(|rest| rest.split("\n    }\n").next()).unwrap_or_default();
    assert!(body.contains("window.invalidate_character_coordinates()"), "every composition asks the platform for the candidates' place again after the frame");
    // The place of a text on a shape before it is painted is ONE layout for the three screens: `text_geometry` (the slide's and the sheet's frame from the layout, the document's from its page: `box_edit_window_frame`); no
    // screen has a place of its own for it (the document had the top-left corner of the box).
    let docx_input = std::fs::read_to_string(root.join("ibis-office-docx/src/input.rs")).unwrap();
    assert!(!docx_input.contains("box_edit_bounds") && docx_input.contains("docx_box_window_frame"), "the document gives the frame of its box; the layout is the shell's");
    let shell_text = std::fs::read_to_string(root.join("ibis-office-shell/src/text_edit.rs")).unwrap();
    assert_eq!(shell_text.matches("fn text_geometry(").count(), 1, "one layout of a shape's text");
    assert!(shell_text.contains("self.text_geometry(&body, frame, scale, index, 0..0)") && shell_text.contains("self.text_geometry(body, frame, scale, edit.caret, edit.range())"), "the composing place and the caret's place are that layout");
    let shell = std::fs::read_to_string(root.join("ibis-office-shell/src/text_edit.rs")).unwrap();
    assert!(shell.contains("centred_body") && shell.contains("or_else(|| self.text_editing().filter(|e| e.cell.is_none()).map(|_| String::new()))"), "a shape without a body is edited as an empty text, in the shell's one place");
}
