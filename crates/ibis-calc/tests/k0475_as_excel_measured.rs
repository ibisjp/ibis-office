// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475, the test design (`tasks/doc/test-design/K0475.md`): names without a `$` past the edges of the sheet, in functions that make references, and in the order of the calculation, as Excel does them (`scripts/corpus/k0475_excel_relative_names_win.ps1`).
use std::collections::BTreeMap;

use ibis_calc::eval::Book;
use ibis_calc::formula::{Expr, name_at, write_reference};
use ibis_calc::recalc::{CellId, evaluate, recalculate};
use ibis_calc::value::CellValue;

const SHEETS: [&str; 2] = ["Sheet1", "Sheet2"];
const LAST: (u32, u32) = (1_048_575, 16_383);

/// A1:L30 of each sheet: the row * 100 + the column, + 100000 in Sheet2; `cells` over them.
#[derive(Default)]
struct Measured {
    names: Vec<(&'static str, Option<usize>, &'static str)>,
    cells: BTreeMap<CellId, CellValue>,
    formulas: BTreeMap<CellId, &'static str>,
}

impl Book for Measured {
    fn sheet_count(&self) -> usize {
        SHEETS.len()
    }
    fn sheet_name(&self, sheet: usize) -> &str {
        SHEETS[sheet]
    }
    fn value(&self, sheet: usize, row: u32, column: u32) -> CellValue {
        let given = (row < 30 && column < 12).then(|| CellValue::Number(f64::from(sheet as u32 * 100_000 + (row + 1) * 100 + column + 1)));
        self.cells.get(&(sheet, row, column)).cloned().or(given).unwrap_or(CellValue::Empty)
    }
    fn formula(&self, sheet: usize, row: u32, column: u32) -> Option<&str> {
        self.formulas.get(&(sheet, row, column)).copied()
    }
    fn for_each_cell(&self, sheet: usize, (r0, c0, r1, c1): (u32, u32, u32, u32), f: &mut dyn FnMut(u32, u32, &CellValue)) {
        for r in r0..=r1.min(29) {
            for c in c0..=c1.min(11) {
                f(r, c, &self.value(sheet, r, c));
            }
        }
    }
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (30, 12)
    }
    fn defined_name(&self, name: &str, sheet: Option<usize>) -> Option<String> {
        let of = |s: Option<usize>| self.names.iter().find(|n| n.0.eq_ignore_ascii_case(name) && n.1 == s).map(|n| n.2.to_string());
        sheet.and_then(|s| of(Some(s))).or_else(|| of(None))
    }
}

fn names() -> Vec<(&'static str, Option<usize>, &'static str)> {
    vec![
        ("Both", None, "Sheet1!B3"),
        ("Outer", None, "Both+1000000"),
        ("Area", None, "Sheet1!B3:B4"),
        ("Block", None, "Sheet1!B3:D9"),
        ("Local", Some(0), "Sheet1!B3"),
        ("Local", Some(1), "Sheet2!C3"),
    ]
}

/// T01: each end goes round by itself, then the smaller row and column come first.
#[test]
fn k0475_t01_the_ends_go_round_one_by_one() {
    // XFB1, XFC1, XFD1, A1048575, A1048570, XFC1048575.
    let at = [(0, 16_381), (0, 16_382), (0, 16_383), (1_048_574, 0), (1_048_569, 0), (1_048_574, 16_382)];
    for (name, want) in [
        ("B3:D9", ["A3:XFC9", "B3:XFD9", "A3:C9", "B1:D7", "B2:D1048572", "B1:XFD7"]),
        ("$B3:D9", ["A3:B9", "B3:B9", "B3:C9", "B1:D7", "B2:D1048572", "B1:B7"]),
        ("B$3:D9", ["A3:XFC9", "B3:XFD9", "A3:C9", "B3:D7", "B2:D3", "B3:XFD7"]),
        ("B:D", ["A:XFC", "B:XFD", "A:C", "B:D", "B:D", "B:XFD"]),
        ("3:9", ["3:9", "3:9", "3:9", "1:7", "2:1048572", "1:7"]),
        ("B3", ["XFC3", "XFD3", "A3", "B1", "B1048572", "XFD1"]),
    ] {
        let got = at.map(|at| match name_at(name, at).expect("a formula") {
            Expr::Ref(r) => write_reference(&r).replace('$', ""),
            other => panic!("{name}: {other:?}"),
        });
        assert_eq!(got, want, "{name}");
    }
}

/// T02: what a formula gets from an area that went round.
#[test]
fn k0475_t02_an_area_that_went_round_is_calculated() {
    let book = Measured { names: names(), ..Default::default() };
    // In XFC1 (B3:XFD9), in A1048575 (B1:D7), in A1048570 (B2:D1048572).
    for (at, sum, rows, columns) in [((0, 16_382), 46_739.0, 7.0, 16_383.0), ((1_048_574, 0), 8_463.0, 7.0, 3.0), ((1_048_569, 0), 139_461.0, 1_048_571.0, 3.0)] {
        let got = ["SUM(Block)", "ROWS(Block)", "COLUMNS(Block)"].map(|f| evaluate(&book, (0, at.0, at.1), f).0);
        // (Excel's sheet had L30 as its last value, as here.)
        assert_eq!(got, [sum, rows, columns].map(CellValue::Number), "in {at:?}");
    }
    assert_eq!(evaluate(&book, (0, LAST.0, LAST.1), "Both").0, CellValue::Number(201.0), "the last cell sees A2");
}

/// T03: F8 of each sheet: names in names, names of a sheet, functions that give references.
#[test]
fn k0475_t03_every_way_to_a_name_is_seen_from_the_cell() {
    let book = Measured { names: names(), ..Default::default() };
    for (formula, one, two) in [
        ("Both", 1007.0, 1007.0),
        ("Outer", 1_001_007.0, 1_001_007.0),
        ("SUM(Area)", 2114.0, 2114.0),
        ("Local", 1007.0, 101_008.0),
        ("Sheet1!Local", 1007.0, 1007.0),
        ("Sheet2!Local", 101_008.0, 101_008.0),
        ("OFFSET(Both,0,0)", 1007.0, 1007.0),
    ] {
        let got = [0, 1].map(|sheet| evaluate(&book, (sheet, 7, 5), formula).0);
        assert_eq!(got, [one, two].map(CellValue::Number), "{formula} in F8");
    }
}

/// T04: INDIRECT alone takes the name as seen from A1.
#[test]
fn k0475_t04_indirect_sees_a_name_from_a1() {
    let book = Measured { names: names(), ..Default::default() };
    for sheet in [0, 1] {
        assert_eq!(evaluate(&book, (sheet, 7, 5), "INDIRECT(\"Both\")").0, CellValue::Number(302.0), "in F8 of {}", SHEETS[sheet]);
    }
}

/// T05: F8 = Both, F9 = Outer, H8 = SUM(Area), F12 = F8 + 1. The cell each sees, and no other, makes it be calculated again.
#[test]
fn k0475_t05_only_the_cell_seen_calculates_again() {
    let mut book = Measured { names: names(), ..Default::default() };
    for (at, formula) in [((0, 7, 5), "Both"), ((0, 8, 5), "Outer"), ((0, 7, 7), "SUM(Area)"), ((0, 11, 5), "F8+1")] {
        book.formulas.insert(at, formula);
    }
    let all: Vec<CellId> = book.formulas.keys().copied().collect();
    let mut again = |changed: CellId| -> Vec<CellId> {
        book.cells.insert(changed, CellValue::Number(7.0));
        let mut cells: Vec<CellId> = recalculate(&book, &[changed], &all).into_iter().map(|r| r.cell).collect();
        cells.sort_unstable();
        cells
    };
    assert_eq!(again((0, 9, 6)), [(0, 7, 5), (0, 11, 5)], "G10: F8, and F12 after it");
    assert_eq!(again((0, 10, 6)), [(0, 8, 5)], "G11: F9, through a name of a name");
    assert_eq!(again((0, 10, 8)), [(0, 7, 7)], "I11: the second row of H8's area");
    assert_eq!(again((0, 2, 1)), [], "B3, as the file writes it, is no one's");
}
