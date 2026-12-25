// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475, the test design (`tasks/doc/test-design/K0475.md`), on the screen: rules after a row is put in, the list of names, the jump and the name box, as Excel shows them (`scripts/gen_k0475_design_fixture.py`).
use super::SheetSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::CellValue;

const FILE: &str = "test/fixtures/k0475/names.xlsx";

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0475_t11_rules_are_seen_from_each_cell", rules as fn()),
        ("xlsx::k0475_t12_rules_after_a_row_is_put_in", rules_after_a_row),
        ("xlsx::k0475_t13_the_list_shows_names_from_the_selected_cell", list),
        ("xlsx::k0475_ok_alone_changes_no_name", ok_alone),
    ]
}

/// Not met yet: the jump and the name box are K0483 (0.8.15).
pub(super) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0475_t14_a_jump_goes_from_the_selected_cell", jump as fn()),
        ("xlsx::k0475_t15_the_name_box_shows_no_name_without_dollars", name_box),
    ]
}

/// The red cells of A..D from the first row to `last`, and which of the five cells of A from `from` keep `Both>2300`.
fn seen(s: &mut Scenario, last: u32, from: u32) -> (Vec<String>, [bool; 5]) {
    s.with(move |e, _| {
        let sheet = e.current_sheet().unwrap().1;
        let (drawn, _) = crate::conditional::apply(sheet).expect("some cells are red");
        let red = |r: u32, c: u32| drawn.cell(r, c).is_some_and(|x| drawn.styles[x.style as usize].fill == Some(ibis_doc_model::Rgb(0xFFC7CE)));
        let rule = sheet.validations.iter().find(|v| v.kind == "custom").unwrap().clone();
        let keeps = [0, 1, 2, 3, 4].map(|i| {
            let value = sheet.cell(from + i, 0).unwrap().value.clone();
            e.keeps_validation_in_book(&rule, &value, from + i, 0)
        });
        ((0..last).map(|r| (0..4).map(|c| if red(r, c) { '1' } else { '0' }).collect()).collect(), keeps)
    })
}

/// T11: `Both>500` on A1:D6 and `Both>2300` on A20:A24.
fn rules() {
    let mut s = Scenario::open(FILE);
    let (red, keeps) = seen(&mut s, 6, 19);
    assert_eq!(red, ["0000", "0000", "1111", "1111", "1111", "1111"]);
    assert_eq!(keeps, [false, true, true, true, true]);
}

/// T12: the same cells after a row is put in above row 2, and again after the undo.
fn rules_after_a_row() {
    let mut s = Scenario::open(FILE);
    s.click_cell("A2");
    s.menu("xlsx.insert-row-above");
    let (red, keeps) = seen(&mut s, 7, 20);
    assert_eq!(red, ["0000", "0000", "0000", "1111", "1111", "1111", "1111"]);
    assert_eq!(keeps, [false, true, true, true, true]);
    assert_eq!((s.value("C6"), s.value("F9")), (CellValue::Number(704.0), CellValue::Number(1007.0)));
    s.key("cmd-z");
    let (red, keeps) = seen(&mut s, 6, 19);
    assert_eq!(red, ["0000", "0000", "1111", "1111", "1111", "1111"], "undone");
    assert_eq!(keeps, [false, true, true, true, true], "undone");
}

/// T13: 名前の管理 shows `=Sheet1!B3` with A1 selected and `=Sheet1!D7` with C5 selected.
fn list() {
    let mut s = Scenario::open(FILE);
    s.update(|e, w, cx| e.open_names(w, cx));
    for (cell, both, fixed) in [("A1", "=Sheet1!B3", "=Sheet1!$B$3"), ("C5", "=Sheet1!D7", "=Sheet1!$B$3")] {
        s.click_cell(cell);
        let shown = s.with(|e, cx| {
            let rows = e.names_shown(cx);
            ["Both", "Fixed"].map(|n| rows.iter().find(|r| r.name == n).unwrap().summary.clone())
        });
        assert_eq!(shown, [both, fixed], "{cell} selected");
    }
}

/// Each name opened in the dialog with C5 selected and confirmed as it is: the workbook keeps what it kept.
fn ok_alone() {
    let mut s = Scenario::open(FILE);
    let kept = |s: &mut Scenario| s.with(|e, _| e.presentation().workbook.as_ref().unwrap().names.iter().map(|n| (n.name.clone(), n.sheet, n.formula.clone())).collect::<Vec<_>>());
    let mut before = kept(&mut s);
    s.click_cell("C5");
    s.update(|e, w, cx| e.open_names(w, cx));
    for (name, sheet, _) in before.clone() {
        s.update(move |e, w, cx| e.names_open_dialog(Some((name.to_lowercase(), sheet)), w, cx));
        s.update(|e, w, cx| e.names_confirm_dialog(w, cx));
    }
    let mut after = kept(&mut s);
    before.sort();
    after.sort();
    assert_eq!(after, before);
}

/// T14: ジャンプ to `Both` goes to B3 from A1, to D7 from C5 and to F11 from E9; to `Fixed`, always B3.
fn jump() {
    let mut s = Scenario::open(FILE);
    for (from, name, to) in [("A1", "Both", (1, 2)), ("C5", "Both", (3, 6)), ("E9", "Both", (5, 10)), ("C5", "Fixed", (1, 2))] {
        s.click_cell(from);
        s.update(|e, w, cx| e.open_goto(w, cx));
        s.update(move |e, w, cx| e.double_click_goto_item(name, w, cx));
        assert_eq!(s.with(|e, _| e.current_cell()), Some(to), "{name} from {from}: (column, row)");
    }
}

/// T15: B3 is both `Both` (seen from A1) and `Fixed`: the name box shows the one with every `$` (in Excel J20 did, and B3 of a name without a `$` was B3).
fn name_box() {
    let mut s = Scenario::open(FILE);
    for (cell, want) in [("D7", "D7"), ("C5", "C5"), ("B3", "Fixed")] {
        s.click_cell("C5");
        s.click_cell(cell);
        let shown = s.with(|e, cx| e.wb().jump.name_box.read(cx).value().to_string());
        assert_eq!(shown, want, "{cell} selected");
    }
}
