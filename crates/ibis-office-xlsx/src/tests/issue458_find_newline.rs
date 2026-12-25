// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #458 (design `tasks/doc/test-design/issue-458.md`): in the spreadsheet screen's find and replace pane, Ctrl+J puts a line break (LF, U+000A) in the find
//! field and the replace field, as Excel for Windows does, so cells with a line break in them (Alt+Enter) can be found and replaced. T01–T17, T22–T38 and the pairwise
//! rows P01–P20 of the design. They failed before the change (Ctrl+J put nothing in the fields).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::{Scenario, button_probe as probe};
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, SheetCommand, SlideId};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue458_t01_ctrl_j_puts_a_break_in_the_middle", t01),
        ("xlsx::issue458_t02_ctrl_j_alone_is_a_break_only", t02),
        ("xlsx::issue458_t03_a_break_at_the_start", t03),
        ("xlsx::issue458_t04_a_break_at_the_end", t04),
        ("xlsx::issue458_t05_two_breaks_in_a_row", t05),
        ("xlsx::issue458_t06_a_break_taken_back_leaves_the_field_empty", t06),
        ("xlsx::issue458_t07_backspace_takes_the_break_away", t07),
        ("xlsx::issue458_t08_ctrl_j_in_the_replace_field", t08),
        ("xlsx::issue458_t09_replacing_breaks_with_nothing_joins_the_lines", t09),
        ("xlsx::issue458_t10_replacing_with_a_break_only", t10),
        ("xlsx::issue458_t11_entire_cell_with_a_break", t11),
        ("xlsx::issue458_t12_a_break_in_a_formulas_value", t12),
        ("xlsx::issue458_t13_a_break_in_a_note", t13),
        ("xlsx::issue458_t14_a_break_in_another_sheet", t14),
        ("xlsx::issue458_t15_ctrl_j_after_ctrl_f", t15),
        ("xlsx::issue458_t16_ctrl_j_after_ctrl_h_in_both_fields", t16),
        ("xlsx::issue458_t17_ctrl_j_after_the_menu", t17),
        ("xlsx::issue458_t22_next_finds_the_cell_with_the_break", t22),
        ("xlsx::issue458_t23_previous_finds_the_cell_with_the_break", t23),
        ("xlsx::issue458_t24_find_all_lists_the_cells_with_breaks", t24),
        ("xlsx::issue458_t25_replace_one_cell", t25),
        ("xlsx::issue458_t26_replace_all", t26),
        ("xlsx::issue458_t27_a_break_put_by_replace_is_saved", t27),
        ("xlsx::issue458_t28_the_field_keeps_its_height", t28),
        ("xlsx::issue458_t29_the_break_is_shown_as_a_mark", t29),
        ("xlsx::issue458_t30_undo_takes_back_replace_all_at_once", t30),
        ("xlsx::issue458_t31_redo_puts_it_again", t31),
        ("xlsx::issue458_t32_undo_in_the_field_takes_the_break_back", t32),
        ("xlsx::issue458_t33_what_was_not_touched_stays", t33),
        ("xlsx::issue458_t34_ctrl_j_does_not_search", t34),
        ("xlsx::issue458_t35_enter_searches_and_puts_no_break", t35),
        ("xlsx::issue458_t36_not_found", t36),
        ("xlsx::issue458_t37_cells_without_breaks_are_not_hit", t37),
        ("xlsx::issue458_t38_the_break_is_lf", t38),
        ("xlsx::issue458_t39_a_pasted_crlf_stays_and_finds_no_lf_cell", t39),
        ("xlsx::issue458_t40_a_pasted_lf_finds_the_cell", t40),
        ("xlsx::issue458_t41_ctrl_j_while_composing_is_the_imes", t41),
        ("xlsx::issue458_p01_p20_pairwise", pairwise),
    ]
}

/// The cells put in column J of the first sheet (the fixture has no line break of its own: `test/editing/xlsx-sales.xlsx`).
const FIXTURE: [(&str, &str); 8] = [
    ("J2", "甲\n乙"),   // i18n-ok (test text)
    ("J3", "甲乙"),     // i18n-ok (test text): the same letters, no break
    ("J4", "甲\n\n乙"), // i18n-ok (test text): two breaks
    ("J5", "\n乙"),     // i18n-ok (test text): a break at the start
    ("J6", "甲\n"),     // i18n-ok (test text): a break at the end
    ("J7", "甲\n乙丙"), // i18n-ok (test text): longer than the middle one
    ("J8", "\n"),       // a break only
    ("J9", "春、夏"),   // i18n-ok (test text): no break
];

/// (row, column), from 0, of a reference such as `J2`.
fn at(reference: &str) -> (u32, u32) {
    let split = reference.find(|c: char| c.is_ascii_digit()).unwrap();
    let column = ibis_calc::formula::parser::column_index(&reference[..split]).unwrap();
    (reference[split..].parse::<u32>().unwrap() - 1, column)
}

/// Put cells on a sheet (the current one when `sheet` is `None`), as one step.
fn put(s: &mut Scenario, sheet: Option<SlideId>, cells: Vec<(&str, CellInput)>) {
    let edits: Vec<CellEdit> = cells.into_iter().map(|(r, input)| {
        let (row, column) = at(r);
        CellEdit { row, column, input }
    }).collect();
    s.update(move |e, _, cx| {
        let sheet = sheet.unwrap_or(e.current_slide);
        e.document.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).expect("the cells are put");
        cx.notify();
    });
    s.settle();
}

fn put_fixture(s: &mut Scenario) {
    put(s, None, FIXTURE.iter().map(|(r, t)| (*r, CellInput::Value(CellValue::Text(t.to_string())))).collect());
}

/// The text of a cell ("" for an empty one).
fn text(s: &mut Scenario, reference: &str) -> String {
    match s.value(reference) {
        CellValue::Text(t) => t,
        CellValue::Empty => String::new(),
        other => format!("{other:?}"),
    }
}

/// The workbook with the fixture, the active cell A1.
fn sheet() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    put_fixture(&mut s);
    assert_eq!(text(&mut s, "J2"), "甲\n乙", "the fixture's cell holds a line break"); // i18n-ok (test text)
    s.click_cell("A1");
    s
}

fn panel<R>(s: &mut Scenario, f: impl FnOnce(&crate::find::FindPanel, &gpui_kit::App) -> R) -> R {
    s.with(move |e, cx| f(e.sheet_state().and_then(|st| st.find.as_ref()).expect("the find pane is open"), cx))
}

fn query(s: &mut Scenario) -> String {
    panel(s, |p, cx| p.query.read(cx).value().to_string())
}

fn replacement(s: &mut Scenario) -> String {
    panel(s, |p, cx| p.replacement.read(cx).value().to_string())
}

fn results(s: &mut Scenario) -> Vec<String> {
    panel(s, |p, _| p.results.iter().map(|m| m.reference.clone()).collect())
}

fn open_find(s: &mut Scenario) {
    s.key("secondary-f");
    s.settle();
}

fn open_replace(s: &mut Scenario) {
    s.key(crate::shell::find::replace_key());
    s.settle();
}

/// Type `text` into the focused field, each `\n` as Ctrl+J (the key the issue asks for).
fn type_breaks(s: &mut Scenario, text: &str) {
    for (i, part) in text.split('\n').enumerate() {
        if i > 0 {
            s.key("ctrl-j");
        }
        if !part.is_empty() {
            s.type_text(part);
        }
    }
    s.settle();
}

/// The keys to the find field (`replace` false) or the replace field, its text emptied.
fn focus_field(s: &mut Scenario, replace: bool) {
    s.update(move |e, w, cx| {
        let p = e.sheet_state().and_then(|st| st.find.as_ref()).expect("the find pane is open");
        let field = if replace { p.replacement.clone() } else { p.query.clone() };
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    s.key("backspace");
    s.settle();
}

fn field_focused(s: &mut Scenario, replace: bool) -> bool {
    s.update(move |e, w, cx| {
        use gpui_kit::Focusable as _;
        let p = e.sheet_state().and_then(|st| st.find.as_ref()).expect("the find pane is open");
        let field = if replace { &p.replacement } else { &p.query };
        field.read(cx).focus_handle(cx).is_focused(w)
    })
}

/// Press a control of the pane (a button, a check box) where it is drawn.
fn press(s: &mut Scenario, id: &str) {
    let _probe = probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let key = probe::all().into_iter().find(|k| k.contains(id)).unwrap_or_else(|| panic!("no control {id}: {:?}", probe::all()));
    probe::click(s, &key);
    s.settle();
}

fn status(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.status.as_ref().map(|t| t.to_string()))
}

fn not_found(q: &str) -> String {
    crate::shell::i18n::format("_xlsx.cannot-find-query", &[("query", &q)]).to_string()
}

/// The field holds `want` after typing it with Ctrl+J for each break (opened by Ctrl+F).
fn field_holds(want: &str) {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, want);
    assert_eq!(query(&mut s), want, "Ctrl+J puts a line break in the find field");
}

/// T01: 甲, Ctrl+J, 乙.
fn t01() {
    field_holds("甲\n乙"); // i18n-ok (test text)
}

/// T02: Ctrl+J alone.
fn t02() {
    field_holds("\n");
}

/// T03: Ctrl+J, 乙.
fn t03() {
    field_holds("\n乙"); // i18n-ok (test text)
}

/// T04: 甲, Ctrl+J.
fn t04() {
    field_holds("甲\n"); // i18n-ok (test text)
}

/// T05: 甲, Ctrl+J, Ctrl+J, 乙.
fn t05() {
    field_holds("甲\n\n乙"); // i18n-ok (test text)
}

/// T06: a break only, taken back by Backspace: the field is empty, and Enter finds nothing and moves nothing.
fn t06() {
    let mut s = sheet();
    open_find(&mut s);
    s.key("ctrl-j");
    assert_eq!(query(&mut s), "\n", "Ctrl+J in the empty field");
    s.key("backspace");
    assert_eq!(query(&mut s), "", "Backspace takes the break away");
    s.key("enter");
    assert_eq!(s.selected(), "A1", "an empty field finds nothing");
    assert!(results(&mut s).is_empty());
}

/// T07: 甲, Ctrl+J, Backspace, 乙: the break is gone, and Enter finds the cell without a break.
fn t07() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n"); // i18n-ok (test text)
    s.key("backspace");
    s.type_text("乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "J3", "甲乙 without the break is the cell without one"); // i18n-ok (test text)
}

/// T08: Ctrl+J in the replace field.
fn t08() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "、"); // i18n-ok (test text)
    focus_field(&mut s, true);
    type_breaks(&mut s, "〒\n〒"); // i18n-ok (test text)
    assert_eq!(replacement(&mut s), "〒\n〒", "Ctrl+J puts a line break in the replace field"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "、", "the find field is left as it was"); // i18n-ok (test text)
}

/// T09: every break replaced by nothing: the lines of each cell are joined; a cell of a break only is emptied.
fn t09() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "\n");
    assert_eq!(query(&mut s), "\n");
    press(&mut s, "xreplace-all");
    for (cell, want) in [("J2", "甲乙"), ("J3", "甲乙"), ("J4", "甲乙"), ("J5", "乙"), ("J6", "甲"), ("J7", "甲乙丙"), ("J8", ""), ("J9", "春、夏")] { // i18n-ok (test text)
        assert_eq!(text(&mut s, cell), want, "{cell}");
    }
}

/// T10: 、 replaced by a break only.
fn t10() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "、"); // i18n-ok (test text)
    focus_field(&mut s, true);
    s.key("ctrl-j");
    assert_eq!(replacement(&mut s), "\n");
    press(&mut s, "xreplace-all");
    assert_eq!(text(&mut s, "J9"), "春\n夏", "the break is put in the cell"); // i18n-ok (test text)
}

/// T11: セル内容が完全に同一: 甲<LF>乙 is J2 only (not J7, which holds more); a break only is J8 only.
fn t11() {
    let mut s = sheet();
    open_find(&mut s);
    press(&mut s, "find-entire-cell");
    focus_field(&mut s, false);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    press(&mut s, "xfind-all");
    assert_eq!(results(&mut s), ["J2"]);
    focus_field(&mut s, false);
    s.key("ctrl-j");
    press(&mut s, "xfind-all");
    assert_eq!(results(&mut s), ["J8"]);
}

/// T12: a formula whose value holds a break (="丙"&CHAR(10)&"丁") is found by its value; with 数式も検索 on, the formula's text (which has no break) is searched instead.
fn t12() {
    let mut s = sheet();
    put(&mut s, None, vec![("J10", CellInput::Formula("\"丙\"&CHAR(10)&\"丁\"".into()))]); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J10"), "丙\n丁", "the formula's value holds a break"); // i18n-ok (test text)
    open_find(&mut s);
    type_breaks(&mut s, "丙\n丁"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "丙\n丁"); // i18n-ok (test text)
    press(&mut s, "xfind-all");
    assert_eq!(results(&mut s), ["J10"], "the value is searched");
    press(&mut s, "find-formulas");
    press(&mut s, "xfind-all");
    assert!(results(&mut s).is_empty(), "the formula's text has CHAR(10), not a break");
}

/// T13: a note with a break, with メモ・コメントも検索 on (and not with it off).
fn t13() {
    let mut s = sheet();
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        let (row, column) = at("L2");
        let comment = ibis_doc_model::SheetComment { row, column, author: "t".into(), text: "注\n記".into(), runs: Vec::new(), rect: None }; // i18n-ok (test text)
        e.document.execute(vec![Command::Sheet(SheetCommand::SetComment { sheet, row, column, comment: Some(comment) })]).expect("the note is put");
        cx.notify();
    });
    s.settle();
    open_find(&mut s);
    type_breaks(&mut s, "注\n記"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "注\n記"); // i18n-ok (test text)
    press(&mut s, "xfind-all");
    assert!(results(&mut s).is_empty(), "notes are not searched with the option off");
    press(&mut s, "find-comments");
    press(&mut s, "xfind-all");
    assert_eq!(results(&mut s), ["L2"]);
}

/// T14: ブック全体: a cell with a break on the second sheet is found too.
fn t14() {
    let mut s = sheet();
    let second = s.with(|e, _| e.presentation().workbook.as_ref().and_then(|w| w.sheets.get(1)).and_then(|x| x.slide)).expect("the workbook has a second sheet");
    put(&mut s, Some(second), vec![("B2", CellInput::Value(CellValue::Text("甲\n乙".into())))]); // i18n-ok (test text)
    open_find(&mut s);
    press(&mut s, "find-workbook");
    focus_field(&mut s, false);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    press(&mut s, "xfind-all");
    let found = results(&mut s);
    assert_eq!(found.len(), 3, "J2, J7 and the second sheet's B2: {found:?}");
    assert!(found.iter().any(|r| r.ends_with("!B2")), "{found:?}");
}

/// T15: opened by Ctrl+F, Ctrl+J and Enter.
fn t15() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "J2");
}

/// T16: opened by Ctrl+H (⇧⌘H): Ctrl+J in the find field, then in the replace field.
fn t16() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    focus_field(&mut s, true);
    type_breaks(&mut s, "丙\n丁"); // i18n-ok (test text)
    assert_eq!(replacement(&mut s), "丙\n丁"); // i18n-ok (test text)
}

/// T17: opened from the menu (検索と置換).
fn t17() {
    let mut s = sheet();
    s.menu("edit.find-replace");
    s.settle();
    assert!(field_focused(&mut s, false), "the menu puts the keys in the find field");
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
}

/// T22: Next (Enter, the button): J2, then J7 (甲<LF>乙丙 holds it too), then J2 again; J3 (甲乙) is never hit.
fn t22() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "J2");
    press(&mut s, "xfind-next");
    assert_eq!(s.selected(), "J7");
    s.key("enter");
    assert_eq!(s.selected(), "J2", "round again");
}

/// T23: Previous (Shift+Enter, the button) from A1: J7, then J2.
fn t23() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    s.key("shift-enter");
    assert_eq!(s.selected(), "J7");
    press(&mut s, "xfind-prev");
    assert_eq!(s.selected(), "J2");
}

/// T24: Find All with a break only: every cell holding one, and the count in the status.
fn t24() {
    let mut s = sheet();
    open_find(&mut s);
    s.key("ctrl-j");
    assert_eq!(query(&mut s), "\n");
    press(&mut s, "xfind-all");
    assert_eq!(results(&mut s), ["J2", "J4", "J5", "J6", "J7", "J8"]);
    let count = crate::shell::i18n::plural("_xlsx.find-matches-count", Some(6), &[]).to_string();
    assert_eq!(status(&mut s), Some(count));
    assert_eq!(s.selected(), "J2", "the first is selected");
}

/// T25: Replace on the cell found: J2 only, and the next match (J7) is selected.
fn t25() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "J2");
    focus_field(&mut s, true);
    s.type_text("丙"); // i18n-ok (test text)
    press(&mut s, "xreplace-one");
    assert_eq!(text(&mut s, "J2"), "丙"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J7"), "甲\n乙丙", "the other match is not replaced yet"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J3"), "甲乙"); // i18n-ok (test text)
    assert_eq!(s.selected(), "J7", "the next match is selected");
}

/// T26: Replace All: J2 and J7, the count in the status; J3 and J4 left alone.
fn t26() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    focus_field(&mut s, true);
    s.type_text("丙"); // i18n-ok (test text)
    press(&mut s, "xreplace-all");
    assert_eq!(text(&mut s, "J2"), "丙"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J7"), "丙丙"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J3"), "甲乙"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J4"), "甲\n\n乙"); // i18n-ok (test text)
    let count = crate::shell::i18n::plural("_xlsx.replaced-n-occurrence-s", Some(2), &[]).to_string();
    assert_eq!(status(&mut s), Some(count));
}

/// T27: a break put by Replace All is in the saved file.
fn t27() {
    let mut s = sheet();
    open_replace(&mut s);
    type_breaks(&mut s, "、"); // i18n-ok (test text)
    focus_field(&mut s, true);
    s.key("ctrl-j");
    press(&mut s, "xreplace-all");
    assert_eq!(text(&mut s, "J9"), "春\n夏"); // i18n-ok (test text)
    s.save_as("issue458.xlsx");
    let saved = s.reopen();
    let sheet = saved.slides.iter().find_map(ibis_doc_model::sheet_calc::sheet_of_slide).expect("a sheet");
    let (row, column) = at("J9");
    assert_eq!(sheet.cell(row, column).map(|c| c.text.clone()).as_deref(), Some("春\n夏"), "opened again, the cell holds the break"); // i18n-ok (test text)
}

/// The find field's height and the replace field's top.
fn field_geometry(s: &mut Scenario) -> (f32, f32) {
    panel(s, |p, cx| (f32::from(p.query.read(cx).input_bounds().size.height), f32::from(p.replacement.read(cx).input_bounds().origin.y)))
}

/// T28: breaks in the find field leave it one line high, and the replace field below it where it was.
fn t28() {
    let mut s = sheet();
    open_replace(&mut s);
    s.type_text("子"); // i18n-ok (test text)
    s.settle();
    let before = field_geometry(&mut s);
    assert!(before.0 > 0., "the field was drawn");
    focus_field(&mut s, false);
    type_breaks(&mut s, "子\n丑\n寅"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "子\n丑\n寅"); // i18n-ok (test text)
    s.settle();
    assert_eq!(field_geometry(&mut s), before, "(height of the find field, top of the replace field)");
}

/// T29: the break is shown, as a mark between the letters on the field's one line (the field does not look as if it held 子丑).
fn t29() {
    let mut s = sheet();
    open_find(&mut s);
    crate::shell::scenario::forget_drawn_texts();
    type_breaks(&mut s, "子\n丑"); // i18n-ok (test text)
    s.settle();
    assert_eq!(query(&mut s), "子\n丑"); // i18n-ok (test text)
    let drawn = crate::shell::scenario::drawn_texts();
    let marked = drawn.iter().any(|line| {
        let c: Vec<char> = line.chars().collect();
        c.windows(3).any(|w| w[0] == '子' && w[2] == '丑' && !w[1].is_whitespace()) // i18n-ok (test text)
    });
    assert!(marked, "a line 子<mark>丑 is drawn: {drawn:?}"); // i18n-ok (test text)
}

/// The fixture as it is now.
fn fixture_now(s: &mut Scenario) -> Vec<String> {
    FIXTURE.iter().map(|(r, _)| text(s, r)).collect()
}

fn fixture_put() -> Vec<String> {
    FIXTURE.iter().map(|(_, t)| t.to_string()).collect()
}

/// Every break replaced by 、 (Replace All), the keys back on the sheet.
fn replace_breaks_with_commas(s: &mut Scenario) {
    open_replace(s);
    s.key("ctrl-j");
    assert_eq!(query(s), "\n");
    focus_field(s, true);
    s.type_text("、"); // i18n-ok (test text)
    press(s, "xreplace-all");
    assert_eq!(text(s, "J4"), "甲、、乙"); // i18n-ok (test text)
    s.click_cell("A1");
}

/// T30: one Undo on the sheet takes the whole Replace All back.
fn t30() {
    let mut s = sheet();
    replace_breaks_with_commas(&mut s);
    s.key("secondary-z");
    assert_eq!(fixture_now(&mut s), fixture_put());
}

/// T31: Redo puts it again.
fn t31() {
    let mut s = sheet();
    replace_breaks_with_commas(&mut s);
    let replaced = fixture_now(&mut s);
    s.key("secondary-z");
    assert_eq!(fixture_now(&mut s), fixture_put());
    s.key("secondary-y");
    assert_eq!(fixture_now(&mut s), replaced);
}

/// T32: Undo in the field takes the break back (the field's own undo, not the sheet's).
fn t32() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n"); // i18n-ok (test text)
    let cells = fixture_now(&mut s);
    s.key("secondary-z");
    let q = query(&mut s);
    assert!(!q.contains('\n') && "甲".starts_with(q.as_str()), "the break is taken back: {q:?}"); // i18n-ok (test text)
    assert_eq!(fixture_now(&mut s), cells, "the sheet is not undone");
}

/// Every cell of the current sheet outside column J: (reference, text, formula).
fn cells_outside_j(s: &mut Scenario) -> Vec<(u32, u32, String, Option<String>)> {
    s.with(|e, _| {
        let slide = e.presentation().slide(e.current_slide).expect("the sheet");
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(slide).expect("a sheet");
        sheet.cells.iter().filter(|c| c.column != 9).map(|c| (c.row, c.column, c.text.clone(), c.formula.as_ref().map(|f| f.to_string()))).collect()
    })
}

/// T33: what was not touched stays: the options, the mode, both fields, the other cells.
fn t33() {
    let mut s = sheet();
    let others = cells_outside_j(&mut s);
    open_replace(&mut s);
    let options = |s: &mut Scenario| panel(s, |p, _| (p.match_case, p.whole_word, p.formulas, p.entire_cell, p.search_workbook, p.by_columns, p.comments, p.replace_mode));
    let before = options(&mut s);
    s.key("ctrl-j");
    focus_field(&mut s, true);
    s.type_text("、"); // i18n-ok (test text)
    press(&mut s, "xreplace-all");
    assert_eq!(options(&mut s), before, "the options and the mode");
    assert_eq!(query(&mut s), "\n", "the find field keeps its break");
    assert_eq!(replacement(&mut s), "、"); // i18n-ok (test text)
    assert_eq!(cells_outside_j(&mut s), others, "the cells outside column J");
}

/// T34: Ctrl+J only edits the field: no search, the selection and the status as they were, the keys still in the field.
fn t34() {
    let mut s = sheet();
    s.click_cell("C3");
    open_find(&mut s);
    s.type_text("甲"); // i18n-ok (test text)
    let (selected, said) = (s.selected(), status(&mut s));
    s.key("ctrl-j");
    assert_eq!(query(&mut s), "甲\n"); // i18n-ok (test text)
    assert_eq!(s.selected(), selected);
    assert_eq!(status(&mut s), said);
    assert!(field_focused(&mut s, false), "the keys stay in the field");
}

/// T35: Enter after a break is Next: it puts no break of its own.
fn t35() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "甲\n乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(query(&mut s), "甲\n乙", "Enter is not a break"); // i18n-ok (test text)
    assert_eq!(s.selected(), "J2");
    assert!(field_focused(&mut s, false));
}

/// T36: 乙<LF>甲 is in no cell: not found, the selection stays.
fn t36() {
    let mut s = sheet();
    open_find(&mut s);
    type_breaks(&mut s, "乙\n甲"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "乙\n甲"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "A1");
    assert_eq!(status(&mut s), Some(not_found("乙\n甲"))); // i18n-ok (test text)
}

/// T37: cells without a break are neither found nor changed by a search for a break.
fn t37() {
    let mut s = sheet();
    open_replace(&mut s);
    s.key("ctrl-j");
    press(&mut s, "xfind-all");
    let found = results(&mut s);
    assert!(!found.is_empty() && !found.iter().any(|r| r == "J3" || r == "J9"), "{found:?}");
    focus_field(&mut s, true);
    s.type_text("・"); // i18n-ok (test text)
    press(&mut s, "xreplace-all");
    assert_eq!(text(&mut s, "J3"), "甲乙"); // i18n-ok (test text)
    assert_eq!(text(&mut s, "J9"), "春、夏"); // i18n-ok (test text)
}

/// T38: the character Ctrl+J puts is LF (U+000A), Excel's CHAR(10), and nothing else (no CR).
fn t38() {
    let mut s = sheet();
    open_find(&mut s);
    s.key("ctrl-j");
    assert_eq!(query(&mut s).as_bytes(), [0x0A]);
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Next,
    All,
    Replace,
    ReplaceAll,
}

/// P01–P20: the pairwise rows (design: the position of the break × the operation × セル内容が完全に同一 × a break in the replacement). (query, operation, entire cell, replacement).
const PAIRS: [(&str, Op, bool, &str); 20] = [
    ("\n", Op::Next, false, ""),
    ("\n", Op::All, true, ""),
    ("\n", Op::Replace, false, "〒"), // i18n-ok (test text)
    ("\n", Op::ReplaceAll, true, "〒\n"), // i18n-ok (test text)
    ("甲\n乙", Op::Next, true, ""), // i18n-ok (test text)
    ("甲\n乙", Op::All, false, ""), // i18n-ok (test text)
    ("甲\n乙", Op::Replace, true, "〒\n"), // i18n-ok (test text)
    ("甲\n乙", Op::ReplaceAll, false, "〒"), // i18n-ok (test text)
    ("\n乙", Op::Next, false, ""), // i18n-ok (test text)
    ("\n乙", Op::All, true, ""), // i18n-ok (test text)
    ("\n乙", Op::Replace, true, "〒"), // i18n-ok (test text)
    ("\n乙", Op::ReplaceAll, false, "〒\n"), // i18n-ok (test text)
    ("甲\n", Op::Next, true, ""), // i18n-ok (test text)
    ("甲\n", Op::All, false, ""), // i18n-ok (test text)
    ("甲\n", Op::Replace, false, "〒\n"), // i18n-ok (test text)
    ("甲\n", Op::ReplaceAll, true, "〒"), // i18n-ok (test text)
    ("甲\n\n乙", Op::Next, false, ""), // i18n-ok (test text)
    ("甲\n\n乙", Op::All, true, ""), // i18n-ok (test text)
    ("甲\n\n乙", Op::Replace, false, "〒\n"), // i18n-ok (test text)
    ("甲\n\n乙", Op::ReplaceAll, true, "〒"), // i18n-ok (test text)
];

/// P01–P20: each row on the fresh fixture, its result against Excel's rule (a cell matches when it holds the text, or is it with セル内容が完全に同一; Replace puts the replacement
/// for every occurrence in the cell, or for the whole cell).
fn pairwise() {
    let mut s = sheet();
    open_replace(&mut s);
    let mut wrong = Vec::new();
    for (i, (q, op, entire, r)) in PAIRS.iter().copied().enumerate() {
        let label = format!("P{:02} {q:?} {op:?} entire={entire} replacement={r:?}", i + 1);
        put_fixture(&mut s);
        s.click_cell("A1");
        if panel(&mut s, |p, _| p.entire_cell) != entire {
            press(&mut s, "find-entire-cell");
        }
        focus_field(&mut s, true);
        type_breaks(&mut s, r);
        focus_field(&mut s, false);
        type_breaks(&mut s, q);
        if (query(&mut s).as_str(), replacement(&mut s).as_str()) != (q, r) {
            wrong.push(format!("{label}: the fields hold {:?} / {:?}", query(&mut s), replacement(&mut s)));
            continue;
        }
        let hits: Vec<&str> = FIXTURE.iter().filter(|(_, t)| if entire { *t == q } else { t.contains(q) }).map(|(c, _)| *c).collect();
        let replaced = |t: &str| if entire { r.to_string() } else { t.replace(q, r) };
        match op {
            Op::Next => {
                s.key("enter");
                let want = hits.first().copied().unwrap_or("A1");
                if s.selected() != want {
                    wrong.push(format!("{label}: selected {}, want {want}", s.selected()));
                }
            }
            Op::All => {
                press(&mut s, "xfind-all");
                if results(&mut s) != hits {
                    wrong.push(format!("{label}: found {:?}, want {hits:?}", results(&mut s)));
                }
            }
            Op::Replace | Op::ReplaceAll => {
                if matches!(op, Op::Replace) {
                    s.key("enter");
                    press(&mut s, "xreplace-one");
                } else {
                    press(&mut s, "xreplace-all");
                }
                let changed: Vec<&str> = if matches!(op, Op::Replace) { hits.iter().take(1).copied().collect() } else { hits.clone() };
                for (cell, t) in FIXTURE {
                    let want = if changed.contains(&cell) { replaced(t) } else { t.to_string() };
                    let now = text(&mut s, cell);
                    if now != want {
                        wrong.push(format!("{label}: {cell} is {now:?}, want {want:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Paste `text` into the find field (opened by Ctrl+F) with the clipboard.
fn paste_into_find(s: &mut Scenario, text: &str) {
    open_find(s);
    let text = text.to_string();
    s.update(move |_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text)));
    s.key("secondary-v");
    s.settle();
}

/// T39 (Excel 365's M4, 12-19): 甲 CR LF 乙 pasted goes into the field whole and keeps its CR LF, so it finds no cell (their breaks are LF).
fn t39() {
    let mut s = sheet();
    paste_into_find(&mut s, "甲\r\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\r\n乙", "all of it, CR LF kept"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "A1");
    assert_eq!(status(&mut s), Some(not_found("甲\r\n乙"))); // i18n-ok (test text)
}

/// T40: 甲 LF 乙 pasted is a line break: it finds J2.
fn t40() {
    let mut s = sheet();
    paste_into_find(&mut s, "甲\n乙"); // i18n-ok (test text)
    assert_eq!(query(&mut s), "甲\n乙"); // i18n-ok (test text)
    s.key("enter");
    assert_eq!(s.selected(), "J2");
}

/// T41 (#458 T21 on macOS, 12-19): Ctrl+J while the field composes with an IME (こう marked) puts no break and leaves what is composing as it
/// is: the key is the IME's (Kotoeri makes it hiragana), as MS-IME takes it on Windows before the app. The line break's handler is asked
/// directly: on Windows and Linux the editor commits what is composing on any Ctrl key first (K0140), so a key here would not compose;
/// on macOS ⌃ is not a command key and the composition reaches the handler, which leaves the key to the IME.
fn t41() {
    use gpui_kit::EntityInputHandler as _;
    let mut s = sheet();
    open_find(&mut s);
    let marked = |s: &mut Scenario| s.update(|e, w, cx| {
        let field = e.sheet_state().and_then(|st| st.find.as_ref()).unwrap().query.clone();
        field.update(cx, |f, cx| f.marked_text_range(w, cx))
    });
    s.update(|e, w, cx| {
        let field = e.sheet_state().and_then(|st| st.find.as_ref()).expect("the find pane is open").query.clone();
        field.update(cx, |f, cx| f.replace_and_mark_text_in_range(None, "こう", Some(2..2), w, cx)); // i18n-ok (test text)
    });
    s.settle();
    assert_eq!(marked(&mut s), Some(0..2), "composing");
    let put = s.update(|e, w, cx| e.sheet_state().and_then(|st| st.find.as_ref()).unwrap().put_line_break(w, cx));
    s.settle();
    assert!(!put, "Ctrl+J is left to the IME while composing");
    assert_eq!(query(&mut s), "こう", "no break while composing"); // i18n-ok (test text)
    assert_eq!(marked(&mut s), Some(0..2), "still composing");
    // Composed, Ctrl+J puts the break.
    s.update(|e, w, cx| {
        let field = e.sheet_state().and_then(|st| st.find.as_ref()).unwrap().query.clone();
        field.update(cx, |f, cx| f.unmark_text(w, cx));
    });
    s.key("ctrl-j");
    assert_eq!(query(&mut s), "こう\n"); // i18n-ok (test text)
}
