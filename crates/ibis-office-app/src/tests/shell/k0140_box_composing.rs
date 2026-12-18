// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What is composed in a text box that fits its text and does not wrap it (one put by a click) stays on one line, and the box is as large with it as with the same text entered; the text that is
//! taken back (Esc) leaves the box as it was. (A box laid out as wide as the text entered so far wrapped the composing text at every character, 0.8.13.) Word 16.0.20625 (2026-12-17): five kana in an
//! empty box, one line, the box from 23.95 x 25.7 pt to 67.45 x 25.7, vertical from 32.9 x 16.75 to 32.9 x 60.25; taken back, its size as before.
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_composing_in_a_fitting_box_docx_new", docx_new),
        ("shell::k0140_composing_in_a_fitting_box_docx_existing", docx_existing),
        ("shell::k0140_composing_in_a_fitting_box_docx_from_a_file", docx_file),
        ("shell::k0140_composing_in_a_fitting_box_docx_vertical", docx_vertical),
        ("shell::k0140_composing_in_a_fitting_box_docx_wider_than_the_column", docx_long),
        ("shell::k0140_composing_in_a_fitting_box_pptx", pptx_box),
        ("shell::k0140_composing_in_a_fitting_box_xlsx", xlsx_box),
    ]
}

const KANA: &str = "\u{3042}\u{3044}\u{3046}\u{3048}\u{304a}"; // i18n-ok: Japanese IME composition fixture (five characters).

/// The middles in the window of the `n` characters from `from` where they are painted.
fn places(s: &mut Scenario, from: usize, n: usize) -> Vec<(f32, f32)> {
    let marks = s.with(|e, _| e.caret_marks()).expect("a text being edited");
    (from..from + n)
        .map(|i| {
            let quads = marks.with_selection(i..i + 1).polygons(false).expect("painted").1;
            let q = quads.first().unwrap_or_else(|| panic!("character {i} is not painted"));
            (q.iter().map(|p| p.0).sum::<f32>() / 4.0, q.iter().map(|p| p.1).sum::<f32>() / 4.0)
        })
        .collect()
}

/// How many lines (`vertical`: columns) the characters at `at` are on.
fn lines(at: &[(f32, f32)], vertical: bool) -> usize {
    let across = |p: &(f32, f32)| if vertical { p.0 } else { p.1 };
    1 + at.windows(2).filter(|w| (across(&w[0]) - across(&w[1])).abs() > 4.0).count()
}

/// The width and height (points) of the document's text box being edited, as the page has it.
fn docx_size(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let at = e.doc_state().and_then(|d| d.box_edit.as_ref()).expect("a text box being edited").at;
        let (_, (_, _, w, h), _) = e.floating_text_box_frame_of(at).expect("the text box on a page");
        (w, h)
    })
}

fn same(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1
}

/// `KANA` composed at character `from`, taken back, composed again and entered: on one line each time; the box's size with it composed and entered (the same), and the size before.
fn compose_and_enter(s: &mut Scenario, from: usize, vertical: bool, what: &str) -> ((f32, f32), (f32, f32)) {
    let before = docx_size(s);
    s.ime_compose(KANA);
    s.settle();
    let composed = places(s, from, 5);
    assert_eq!(lines(&composed, vertical), 1, "{what}: the composing text is on one line: {composed:?}");
    let with = docx_size(s);
    s.ime_compose("");
    s.settle();
    assert!(same(docx_size(s), before), "{what}: taken back, the box is as it was: {before:?}, {:?}", docx_size(s));
    s.ime_compose(KANA);
    s.settle();
    s.ime_commit(KANA);
    s.settle();
    let entered = places(s, from, 5);
    assert_eq!(lines(&entered, vertical), 1, "{what}: the entered text is on one line: {entered:?}");
    assert!(same(docx_size(s), with), "{what}: the box is as large with the text composed as entered: {with:?}, {:?}", docx_size(s));
    let apart = composed.iter().zip(&entered).map(|(a, b)| (a.0 - b.0).abs().max((a.1 - b.1).abs())).fold(0.0, f32::max);
    assert!(apart < 1.0, "{what}: the composing text is where it is entered: {composed:?}, {entered:?}");
    (before, with)
}

fn new_docx_box() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text box just made is edited");
    s
}

fn wider_on_one_line(before: (f32, f32), with: (f32, f32), what: &str) {
    assert!(with.0 > before.0 + 30.0 && (with.1 - before.1).abs() < 0.1, "{what}: wider by the five kana and as high: {before:?}, {with:?}");
}

fn docx_new() {
    let mut s = new_docx_box();
    let (before, with) = compose_and_enter(&mut s, 0, false, "new");
    wider_on_one_line(before, with, "new");
    let (before, with) = compose_and_enter(&mut s, 5, false, "new, after the first five");
    wider_on_one_line(before, with, "new, after the first five");
}

fn docx_existing() {
    let mut s = new_docx_box();
    s.ime_compose(KANA);
    s.settle();
    s.ime_commit(KANA);
    s.settle();
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_none())), "left the text box");
    let rect = crate::scenario_list::scenario_fix::docx_box_win_rect(&mut s);
    s.double_click((rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0));
    s.settle();
    s.update(|e, _, cx| e.shape_move_caret(5, false, cx));
    let (before, with) = compose_and_enter(&mut s, 5, false, "existing");
    wider_on_one_line(before, with, "existing");
}

/// The text box in the `n`th paragraph of the file with a level and a vertical one, entered by a double click, the caret after its five kana.
fn file_box(n: usize) -> Scenario {
    let mut s = Scenario::open("test/editing/k0140-fitting-boxes.docx");
    s.settle();
    let (para, _) = s.paragraph(n);
    let at = ibis_doc_model::FlowPos::new(para, 0);
    let (x, y) = s.with(|e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(at).expect("the box of the file");
        let (origin, k) = e.page_origin(page).expect("the page shown");
        (f32::from(origin.x) + (x + w / 2.0) * k, f32::from(origin.y) + (y + h / 2.0) * k)
    });
    s.double_click((x, y));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "entered the text box");
    s.update(|e, _, cx| e.shape_move_caret(5, false, cx));
    s
}

fn docx_file() {
    let mut s = file_box(0);
    let (before, with) = compose_and_enter(&mut s, 5, false, "from a file");
    wider_on_one_line(before, with, "from a file");
}

fn docx_vertical() {
    let mut s = file_box(1);
    let (before, with) = compose_and_enter(&mut s, 5, true, "vertical");
    assert!((with.0 - before.0).abs() < 0.1, "the column is as wide: {before:?}, {with:?}");
}

/// More than the column is wide: the box is the column's width, the text goes on to further lines and the box is higher, composed as entered.
fn docx_long() {
    let mut s = new_docx_box();
    let text = KANA.repeat(16);
    let before = docx_size(&mut s);
    s.ime_compose(&text);
    s.settle();
    let composed = lines(&places(&mut s, 0, 80), false);
    let with = docx_size(&mut s);
    assert!(composed >= 2 && with.1 > before.1 + 10.0, "{composed} lines, {before:?}, {with:?}");
    s.ime_commit(&text);
    s.settle();
    assert_eq!(lines(&places(&mut s, 0, 80), false), composed, "as many lines entered as composed");
    assert!(same(docx_size(&mut s), with), "as large entered as composed: {with:?}, {:?}", docx_size(&mut s));
}

/// The box of a slide and of a sheet put by a click: the composing text and the entered text on one line, at the same place.
fn shape_box(s: &mut Scenario, what: &str) {
    for from in [0, 5] {
        s.ime_compose(KANA);
        s.settle();
        let composed = places(s, from, 5);
        assert_eq!(lines(&composed, false), 1, "{what}: the composing text is on one line: {composed:?}");
        let width = |s: &mut Scenario| s.with(|e, _| e.text_editing().and_then(|t| e.slide().shape(t.shape)).map(|sh| sh.frame.width)).expect("the box");
        let before = width(s);
        s.ime_compose("");
        s.settle();
        assert_eq!(width(s), before, "{what}: taken back, the box is as it was");
        s.ime_compose(KANA);
        s.settle();
        s.ime_commit(KANA);
        s.settle();
        let entered = places(s, from, 5);
        assert_eq!(lines(&entered, false), 1, "{what}: the entered text is on one line: {entered:?}");
        assert!(width(s) > before, "{what}: the box is wider with the text entered");
        assert!((composed[0].0 - entered[0].0).abs() < 1.0 && (composed[0].1 - entered[0].1).abs() < 1.0, "{what}: {composed:?}, {entered:?}");
    }
}

fn pptx_box() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.menu("pptx.new-slide");
    s.settle();
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    shape_box(&mut s, "a slide's box");
}

fn xlsx_box() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    shape_box(&mut s, "a sheet's box");
}
