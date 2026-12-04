// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #345 T17: a plain formula's `@` (Excel 365 shows it) at the entrances of the window: the cell being edited (the formula bar), 数式の表示, and copy and paste.
//! `test/editing/xlsx-legacy-at.xlsx`: B2 `A1:A3`, C2 the file's `_xlfn.SINGLE(A1:A3)`, G2 `LEN(A1:A3)`, F2 `SUM(A1:A3)`.
use crate::ext::*;
use super::SheetSteps;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue345_t17_the_cell_being_edited_shows_the_at", edit_text),
        ("xlsx::issue345_t17_show_formulas_shows_the_at", show_formulas),
        ("xlsx::issue345_t17_copy_and_paste_keep_the_at_and_move_the_range", copy_paste),
        ("xlsx::issue345_t17_find_in_formulas_sees_the_at", find_formulas),
        ("xlsx::issue345_t21_an_ods_excel_wrote_shows_the_at", ods_file),
    ]
}

fn formula(s: &mut crate::shell::scenario::Scenario, cell: &str) -> Option<String> {
    let (column, row) = super::parse(cell);
    s.with(move |e, _| ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).and_then(|sh| sh.cell(row, column)).and_then(|c| c.formula.clone()))
}

fn edit_text() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-legacy-at.xlsx");
    for (cell, want) in [("B2", "=@A1:A3"), ("C2", "=@A1:A3"), ("G2", "=LEN(@A1:A3)"), ("F2", "=SUM(A1:A3)")] {
        s.click_cell(cell);
        s.key("f2");
        assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some(want), "{cell}");
        s.key("escape");
    }
}

fn show_formulas() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-legacy-at.xlsx");
    s.update(|e, _, cx| e.toggle_show_formulas(cx));
    for (cell, want) in [("B2", "=@A1:A3"), ("G2", "=LEN(@A1:A3)"), ("F2", "=SUM(A1:A3)")] {
        let (column, row) = super::parse(cell);
        let shown = s.with(move |e, _| ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).and_then(|sh| sh.cell(row, column).and_then(|c| sh.shown_formula(c))));
        assert_eq!(shown.as_deref(), Some(want), "{cell}");
    }
}

fn copy_paste() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-legacy-at.xlsx");
    s.click_cell("B2");
    s.key("cmd-c");
    s.click_cell("J3");
    s.key("cmd-v");
    assert_eq!(formula(&mut s, "J3").as_deref(), Some("@I2:I4"), "the range moves with the cell, the @ stays once");
}

fn find_formulas() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-legacy-at.xlsx");
    // Looked for in the formulas (検索 > 検索対象: 数式), the `@` Excel shows is in them.
    let found = s.update(|e, _, cx| e.find_all_cells("@A1:A3", crate::find::FindOptions { formulas: true, ..Default::default() }, cx).len());
    assert_eq!(found, 4, "B2, C2, G2 (LEN(@A1:A3)) and B3 (@A1:A3*2)");
    let none = s.update(|e, _, cx| e.find_all_cells("SUM(@A1", crate::find::FindOptions { formulas: true, ..Default::default() }, cx).len());
    assert_eq!(none, 0, "no @ where Excel shows none (SUM takes the range)");
    // Looked for in the values it is not found.
    let in_values = s.update(|e, _, cx| e.find_all_cells("@A1:A3", crate::find::FindOptions { formulas: false, ..Default::default() }, cx).len());
    assert_eq!(in_values, 0);
}

/// An .ods Excel 365 wrote (`COM.MICROSOFT.SINGLE(` is its `@`; B2 `A1:A3`, C2 `A1:A3*2`, D2 `SUM(A1:A3)`, E2 `LEN(A1:A3)`, F2 `OFFSET(A1,0,0,3,1)`, G2 `A1+1`).
fn ods_file() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-legacy-at.ods");
    for (cell, want) in [("B2", "@A1:A3"), ("C2", "@A1:A3*2"), ("D2", "SUM(A1:A3)"), ("E2", "LEN(@A1:A3)"), ("F2", "@OFFSET(A1,0,0,3,1)"), ("G2", "A1+1")] {
        assert_eq!(formula(&mut s, cell).as_deref(), Some(want), "{cell}");
    }
    s.click_cell("B2");
    s.key("f2");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("=@A1:A3"));
    s.key("escape");
    assert_eq!(s.value("B2"), ibis_doc_model::CellValue::Number(20.0), "row 2 meets A2");
}
