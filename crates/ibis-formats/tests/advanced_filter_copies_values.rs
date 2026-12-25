// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! フィルターオプション「指定した範囲」 puts the values of the list there, not its formulas, as Excel does (measured with Excel 16: scripts/corpus/advanced_filter_copy_win.ps1, the same list).

use ibis_doc_model::sheet::{CellRange, CellValue};
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{CellEdit, CellInput, Command, Document, SheetCommand};

#[test]
fn the_rows_copied_elsewhere_are_values() {
    let mut d = Document::new(ibis_formats::read(&ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap());
    let sheet = d.presentation().slides[0].id;
    let text = |row, column, t: &str| CellEdit { row, column, input: CellInput::Value(CellValue::Text(t.into())) };
    let number = |row, column, n: f64| CellEdit { row, column, input: CellInput::Value(CellValue::Number(n)) };
    let formula = |row, column, f: String| CellEdit { row, column, input: CellInput::Formula(f) };
    let mut edits = vec![number(0, 5, 100.0), text(0, 0, "n"), text(0, 1, "double"), formula(0, 2, "\"pl\"&\"us\"".into()), text(0, 3, "above"), text(0, 7, "n"), text(1, 7, ">3")];
    for row in 1..6u32 {
        let r = row + 1;
        edits.extend([number(row, 0, f64::from(r)), formula(row, 1, format!("A{r}*2")), formula(row, 2, format!("A{r}+$F$1")), formula(row, 3, format!("SUM(A$2:A{r})"))]);
    }
    d.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).unwrap();
    let range = |first_row, first_column, last_row, last_column| CellRange { first_row, first_column, last_row, last_column };
    for (at, unique) in [(0, false), (9, true)] {
        d.execute(vec![Command::Sheet(SheetCommand::AdvancedFilter { sheet, list_range: range(0, 0, 5, 3), criteria_range: range(0, 7, 1, 7), copy_to: Some(range(at, 9, at, 9)), unique })]).unwrap();
        let cells = sheet_of_slide(&d.presentation().slides[0]).unwrap();
        let rows: Vec<Vec<&str>> = (at..at + 4).map(|r| (9..13).map(|c| cells.cell(r, c).map_or("", |x| x.text.as_str())).collect()).collect();
        assert_eq!(rows, [["n", "double", "plus", "above"], ["4", "8", "104", "9"], ["5", "10", "105", "14"], ["6", "12", "106", "20"]]);
        assert!((at..at + 4).all(|r| (9..13).all(|c| cells.cell(r, c).unwrap().formula.is_none())), "no formula is copied");
    }
}
