// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475 on the screen: names without a `$` in the cells, in a conditional format and in data validations are seen from each cell (`scripts/gen_k0475_fixture.py`).
use super::SheetSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::CellValue;

const FILE: &str = "test/fixtures/k0475/rules.xlsx";

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0475_names_in_cells_follow_what_is_typed", cells as fn()),
        ("xlsx::k0475_names_in_a_conditional_format", conditional),
        ("xlsx::k0475_names_in_validations", validations),
        ("xlsx::k0475_a_name_is_defined_from_the_selected_cell", dialog),
    ]
}

/// C6, C7 and C8 (one shared formula) are the cell above + 1, D8 the cell to the left + the cell above.
fn cells() {
    let mut s = Scenario::open(FILE);
    s.click_cell("C5");
    s.enter("100", "enter");
    let shown = |s: &mut Scenario| ["C6", "C7", "C8", "D8"].map(|c| s.value(c));
    assert_eq!(shown(&mut s), [101.0, 102.0, 103.0, 103.0].map(CellValue::Number));
    s.click_cell("D7");
    s.enter("7", "enter");
    assert_eq!(s.value("D8"), CellValue::Number(110.0), "the cell above D8 alone");
    s.click_cell("E7");
    s.enter("21", "enter");
    assert_eq!(s.value("E8"), CellValue::Number(42.0), "an array formula");
    s.key("cmd-z");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(shown(&mut s), [1.0, 2.0, 3.0, 3.0].map(CellValue::Number), "undone: C5 is empty");
}

/// `Via>10`, Via being a name of the name of the cell to the left: red where that one is over 10.
fn conditional() {
    let mut s = Scenario::open(FILE);
    let red = s.with(|e, _| {
        let sheet = e.current_sheet().unwrap().1;
        let (drawn, _) = crate::conditional::apply(sheet).expect("some cells are red");
        let red = |r: u32, c: u32| drawn.cell(r, c).is_some_and(|x| drawn.styles[x.style as usize].fill == Some(ibis_doc_model::Rgb(0xFFC7CE)));
        [1, 2, 3].map(|r| [1, 2].map(|c| red(r, c)))
    });
    assert_eq!(red, [[true, false], [false, true], [false, false]], "B2:C4");
}

/// The list of E2 and of E3 is F to H of its own row; D2:D4 take a number below the cell to the left (20, 3 and 40).
fn validations() {
    let mut s = Scenario::open(FILE);
    s.with(|e, _| {
        let sheet = e.current_sheet().unwrap().1;
        let of = |kind: &str| sheet.validations.iter().find(|v| v.kind == kind).unwrap().clone();
        let (list, whole) = (of("list"), of("whole"));
        assert_eq!(e.validation_list_items_at(&list, 1, 4), ["f2", "g2", "h2"], "E2");
        assert_eq!(e.validation_list_items_at(&list, 2, 4), ["f3", "g3", "h3"], "E3");
        for (row, limit) in [(1, 20.0), (2, 3.0), (3, 40.0)] {
            assert!(e.keeps_validation_in_book(&whole, &CellValue::Number(limit - 1.0), row, 3), "row {row}: below {limit}");
            assert!(!e.keeps_validation_in_book(&whole, &CellValue::Number(limit), row, 3), "row {row}: not below {limit}");
        }
    });
}

/// The formula the workbook keeps for a name.
fn kept(s: &mut Scenario, name: &'static str) -> String {
    s.with(move |e, _| e.presentation().workbook.as_ref().unwrap().names.iter().find(|n| n.name == name).unwrap().formula.clone())
}

fn shown(s: &mut Scenario) -> String {
    s.with(|e, cx| e.sheet_state().unwrap().names.as_ref().unwrap().dialog.as_ref().unwrap().formula.read(cx).value().to_string())
}

fn set(s: &mut Scenario, name: &'static str, formula: &'static str) {
    s.update(move |e, w, cx| {
        let d = e.sheet_state().unwrap().names.as_ref().unwrap().dialog.as_ref().unwrap();
        let (n, f) = (d.name.clone(), d.formula.clone());
        n.update(cx, |i, cx| i.set_value(name, w, cx));
        f.update(cx, |i, cx| i.set_value(formula, w, cx));
        e.names_confirm_dialog(w, cx);
    });
}

/// 名前の管理: what is typed with a sheet and without a `$` is seen from the selected cell, and is shown so; OK alone changes nothing; a changed name is calculated again.
fn dialog() {
    let mut s = Scenario::open(FILE);
    s.click_cell("C5");
    s.enter("=Up", "enter");
    s.click_cell("C5");
    s.update(|e, w, cx| e.open_names(w, cx));
    s.update(|e, w, cx| e.names_open_dialog(None, w, cx));
    set(&mut s, "Up", "=Sheet1!B3");
    assert_eq!(kept(&mut s, "Up"), "Sheet1!XFD1048575", "one to the left and two up, from A1");
    assert_eq!(s.value("C5"), CellValue::Number(30.0), "B3, as it was typed in C5");
    let edit = |s: &mut Scenario, name: &str| {
        let key = (name.to_lowercase(), None);
        s.update(move |e, w, cx| e.names_open_dialog(Some(key), w, cx));
    };
    edit(&mut s, "Up");
    assert_eq!(shown(&mut s), "=Sheet1!B3");
    set(&mut s, "Up", "=Sheet1!B$2");
    assert_eq!((kept(&mut s, "Up"), s.value("C5")), ("Sheet1!XFD$2".to_string(), CellValue::Number(1.0)), "another formula: calculated again");
    // From each cell the dialog shows the same name another way, and OK alone keeps it.
    for (cell, above, choices) in [("A1", "=Sheet1!A1048576", "=Sheet1!$F1:$H1"), ("D4", "=Sheet1!D3", "=Sheet1!$F4:$H4")] {
        s.click_cell(cell);
        for (name, want, file) in [("Above", above, "Sheet1!A1048576"), ("Choices", choices, "Sheet1!$F1:$H1")] {
            edit(&mut s, name);
            assert_eq!(shown(&mut s), want, "{name} from {cell}");
            s.update(|e, w, cx| e.names_confirm_dialog(w, cx));
            assert_eq!(kept(&mut s, name), file, "{name} from {cell}, OK alone");
        }
    }
    // Without a sheet, and with every `$`: the same cells, whatever is selected.
    s.click_cell("D4");
    s.update(|e, w, cx| e.names_open_dialog(None, w, cx));
    set(&mut s, "Typed", "=A2+Sheet1!$B$3");
    assert_eq!(kept(&mut s, "Typed"), "Sheet1!$A$2+Sheet1!$B$3");
}
