// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #477 T08 (tasks/doc/test-design/issue-477.md): DOLLAR writes its text in the currency format of the region (Excel: of the computer), not
//! always the yen. The answers are Excel's (test/fixtures/issue477/dollar.windows.tsv, the PDF of test/fixtures/issue477/dollar.xlsx by
//! scripts/corpus/office_truth_win.ps1 under the region of the first column).
use ibis_calc::eval::Book;
use ibis_calc::recalc::evaluate;
use ibis_calc::region::{Region, with_region};
use ibis_calc::CellValue;

struct Empty;

impl Book for Empty {
    fn sheet_count(&self) -> usize {
        1
    }
    fn sheet_name(&self, _: usize) -> &str {
        "Sheet1"
    }
    fn value(&self, _: usize, _: u32, _: u32) -> CellValue {
        CellValue::Empty
    }
    fn formula(&self, _: usize, _: u32, _: u32) -> Option<&str> {
        None
    }
    fn for_each_cell(&self, _: usize, _: (u32, u32, u32, u32), _: &mut dyn FnMut(u32, u32, &CellValue)) {}
    fn extent(&self, _: usize) -> (u32, u32) {
        (0, 0)
    }
    fn defined_name(&self, _: &str, _: Option<usize>) -> Option<String> {
        None
    }
    fn dynamic(&self, _: usize, _: u32, _: u32) -> bool {
        true
    }
}

/// T08 (R5): every formula of the table, in its region, gives Excel's text.
#[test]
fn issue477_t08_dollar_in_the_regions_currency() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue477/dollar.windows.tsv");
    let table = std::fs::read_to_string(path).unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for line in table.lines().filter(|l| !l.starts_with('#') && !l.starts_with("region\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let (region, formula, excel) = (f[0], f[1], f[2]);
        let got = with_region(Region::named(region).unwrap(), || evaluate(&Empty, (0, 0, 0), formula.trim_start_matches('=')).0);
        count += 1;
        if got != CellValue::Text(excel.to_string()) {
            wrong.push(format!("{region} {formula}: {got:?}, Excel {excel:?}"));
        }
    }
    assert!(count >= 6, "the table has the formulas ({count})");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
