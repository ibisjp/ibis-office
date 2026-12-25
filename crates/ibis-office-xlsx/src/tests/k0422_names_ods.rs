// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0422 on the screen (design: `tasks/doc/test-design/K0422.md`, W01): a workbook saved as an .ods, opened again and changed calculates its names from each cell as Excel does. The file:
//! `scripts/gen_k0422_fixtures.py`; the numbers: Excel's (D1), after the change worked out from the cells.
use super::SheetSteps as _;
use crate::shell::scenario::Scenario;
use ibis_doc_model::CellValue;

/// They wait for K0475 (a name's `B3` was B3 in every cell).
pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0422_w01_the_names_of_an_ods_are_seen_from_each_cell", w01), ("xlsx::k0422_the_names_of_a_workbook_are_seen_from_each_cell", of_a_workbook)]
}

/// W01 without an .ods.
fn of_a_workbook() {
    let mut s = Scenario::open("test/fixtures/k0422/names.xlsx");
    calculates_as_excel(&mut s);
}

fn w01() {
    let mut s = Scenario::open("test/fixtures/k0422/names.xlsx");
    s.save_as("names.ods");
    s.reload_saved();
    calculates_as_excel(&mut s);
}

fn calculates_as_excel(s: &mut Scenario) {
    // Book_cell1 (B3 from A1) in A1 and C5, SUM(Own_range1) (B3:D9 from A1) in A2 and A5. A cell typed in makes them be calculated again: B3 is 10203 before; D7 (C5's) stays.
    s.click_cell("B3");
    s.enter("20000", "enter");
    let expected = [("A1", 20000.0), ("C5", 10407.0), ("A2", 216549.0), ("A5", 185571.0)];
    for (cell, number) in expected {
        assert_eq!(s.value(cell), CellValue::Number(number), "{cell}: {:?}", s.formula(cell));
    }
}
