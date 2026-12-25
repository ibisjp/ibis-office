// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475: a reference without a `$` in a defined name is as far from the cell that uses the name as it is, in the file, from A1; what the cell depends on is found the same way.
use std::collections::BTreeMap;

use ibis_calc::eval::Book;
use ibis_calc::formula::{MAX_COLUMN, MAX_ROW, name_at, name_shown_at, name_typed_at, parse, with_fixed_references};
use ibis_calc::recalc::{CellId, DependencyIndex, evaluate, recalculate};
use ibis_calc::value::CellValue;

const SHEETS: [&str; 2] = ["Sheet1", "Data"];

/// Every cell of A1:F12 is 10000 × the sheet + 100 × the column + the row, as in `test/fixtures/k0422/names.xlsx`; `cells` over them.
#[derive(Default)]
struct Names {
    names: Vec<(&'static str, Option<usize>, &'static str)>,
    cells: BTreeMap<CellId, CellValue>,
    formulas: BTreeMap<CellId, &'static str>,
}

impl Book for Names {
    fn sheet_count(&self) -> usize {
        SHEETS.len()
    }
    fn sheet_name(&self, sheet: usize) -> &str {
        SHEETS[sheet]
    }
    fn value(&self, sheet: usize, row: u32, column: u32) -> CellValue {
        let given = (row < 12 && column < 6).then(|| CellValue::Number(f64::from((sheet as u32 + 1) * 10000 + (column + 1) * 100 + row + 1)));
        self.cells.get(&(sheet, row, column)).cloned().or(given).unwrap_or(CellValue::Empty)
    }
    fn formula(&self, sheet: usize, row: u32, column: u32) -> Option<&str> {
        self.formulas.get(&(sheet, row, column)).copied()
    }
    fn for_each_cell(&self, sheet: usize, (r0, c0, r1, c1): (u32, u32, u32, u32), f: &mut dyn FnMut(u32, u32, &CellValue)) {
        for r in r0..=r1.min(11) {
            for c in c0..=c1.min(5) {
                f(r, c, &self.value(sheet, r, c));
            }
        }
    }
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (12, 6)
    }
    fn defined_name(&self, name: &str, sheet: Option<usize>) -> Option<String> {
        let of = |s: Option<usize>| self.names.iter().find(|n| n.0.eq_ignore_ascii_case(name) && n.1 == s).map(|n| n.2.to_string());
        sheet.and_then(|s| of(Some(s))).or_else(|| of(None))
    }
}

fn number(book: &Names, at: CellId, formula: &str) -> f64 {
    match evaluate(book, at, formula).0 {
        CellValue::Number(n) => n,
        other => panic!("{formula} in {at:?}: {other:?}"),
    }
}

/// The values of A1, C5 and A5 are Excel's (K0422 D1; its 216549 in A2 has the workbook's formula in C5, 10407 where this book has 10305).
#[test]
fn k0475_a_name_is_seen_from_the_cell() {
    let book = Names {
        names: vec![
            ("Cell", None, "Sheet1!B3"),
            ("RowOnly", None, "Sheet1!$B3"),
            ("ColumnOnly", None, "Sheet1!B$3"),
            ("Fixed", None, "Sheet1!$B$3"),
            ("Area", Some(0), "Sheet1!B3:D9"),
            ("Columns", None, "Sheet1!B:B"),
            ("Rows", None, "Sheet1!3:3"),
            ("Bare", None, "B3"),
            ("Mixed", None, "SUM(Sheet1!B3,-Sheet1!$A$1)+Sheet1!B3%*0"),
            ("Outer", None, "Cell+1"),
            ("Add", None, "LAMBDA(x,x+Sheet1!B3)"),
        ],
        ..Default::default()
    };
    let (a1, c5) = ((0, 0, 0), (0, 4, 2));
    for (formula, at_a1, at_c5) in [
        ("Cell", 10203.0, 10407.0),
        ("RowOnly", 10203.0, 10207.0),
        ("ColumnOnly", 10203.0, 10403.0),
        ("Fixed", 10203.0, 10203.0),
        ("SUM(Columns)", 12.0 * 10200.0 + 78.0, 12.0 * 10400.0 + 78.0),
        ("SUM(Rows)", 6.0 * 10003.0 + 2100.0, 6.0 * 10007.0 + 2100.0),
        ("Bare", 10203.0, 10407.0),
        ("Mixed", 102.0, 306.0),
        ("Outer", 10204.0, 10408.0),
        ("Add(1)", 10204.0, 10408.0),
        ("LET(y,Cell,y+Cell)", 20406.0, 20814.0),
        ("ROW(Cell)*100+COLUMN(Cell)", 302.0, 704.0),
    ] {
        assert_eq!(number(&book, a1, formula), at_a1, "{formula} in A1");
        assert_eq!(number(&book, c5, formula), at_c5, "{formula} in C5");
    }
    assert_eq!((number(&book, (0, 1, 0), "SUM(Area)"), number(&book, (0, 4, 0), "SUM(Area)")), (216447.0, 185571.0), "in A2 and A5: B4:D10 and B7:D13");
    // A name with no sheet in it is of the sheet of the cell, and the name of the sheet comes first.
    assert_eq!(number(&book, (1, 4, 2), "Bare"), 20407.0);
}

/// Over an edge a reference goes on from the other one: the cell above and the cell to the left, as a file has them.
#[test]
fn k0475_a_name_goes_round_the_sheet() {
    let area = |formula: &str, at| match name_at(formula, at).expect("a formula") {
        ibis_calc::formula::Expr::Ref(r) => ibis_calc::formula::write_reference(&r),
        other => panic!("{other:?}"),
    };
    assert_eq!(area("Sheet1!A1048576", (4, 2)), "Sheet1!C4", "the cell above");
    assert_eq!(area("Sheet1!XFD1", (4, 2)), "Sheet1!B5", "the cell to the left");
    assert_eq!(area("Sheet1!A1048576", (0, 2)), "Sheet1!C1048576", "above the first row");
    assert_eq!(area("$XFD1:A$2", (0, 1)), "B1:$XFD$2", "each corner by itself, the smaller first");
    assert_eq!(area("$A:XFD", (7, 3)), "$A:C", "whole columns have no rows to move");
    assert_eq!(area("$1:1", (3, 3)), "$1:4");
    assert_eq!(area("B3", (MAX_ROW, MAX_COLUMN)), "A2");
}

/// A changed cell makes the cells be calculated again that see it through a name, and no others; a cell that sees another formula's cell is calculated after it.
#[test]
fn k0475_what_a_cell_depends_on_is_seen_from_the_cell() {
    let mut book = Names { names: vec![("Above", None, "Sheet1!A1048576"), ("Twice", None, "LAMBDA(x,x*2+0*Sheet1!A1048576)")], ..Default::default() };
    // H1 = 1, H2:H40 = Above+1, written from the last to the first; G5 = Twice(1).
    book.cells.insert((0, 0, 7), CellValue::Number(1.0));
    for r in 1..40 {
        book.formulas.insert((0, r, 7), "Above+1");
    }
    book.formulas.insert((0, 4, 6), "Twice(1)");
    let all: Vec<CellId> = book.formulas.keys().rev().copied().collect();
    let index = DependencyIndex::build(&book, &all);
    assert_eq!(index.deps[&(0, 4, 7)].areas, [(0, 0, 3, 7, 3, 7)], "H5 reads H4");
    assert_eq!(index.deps[&(0, 4, 6)].areas, [(0, 0, 3, 6, 3, 6)], "a name called as a function too");
    let got: BTreeMap<CellId, CellValue> = recalculate(&book, &[(0, 0, 7)], &all).into_iter().map(|r| (r.cell, r.value)).collect();
    let want: BTreeMap<CellId, CellValue> = (1..40).map(|r| ((0, r, 7), CellValue::Number(f64::from(r) + 1.0))).collect();
    assert_eq!(got, want);
    assert!(recalculate(&book, &[(0, 0, 0)], &all).is_empty(), "A1 is no one's");
}

/// A chain of operators is as deep as the formula is long: a small stack is enough.
#[test]
fn k0475_a_long_name_does_not_use_up_the_stack() {
    let long = vec!["A1"; 2700].join("+");
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            assert!(parse(&long).is_ok());
            let seen = name_at(&long, (1, 1)).expect("a formula");
            let operands = seen.binary_operands().expect("a chain");
            assert_eq!(operands.len(), 2700);
            assert!(operands.iter().all(|e| matches!(e, ibis_calc::formula::Expr::Ref(r) if (r.start.row, r.start.column) == (1, 1))));
            // Its drop walks the depth with the stack, which is another matter.
            std::mem::forget(seen);
        })
        .expect("a thread")
        .join()
        .expect("no overflow");
}

/// A name typed while a cell is selected is kept as seen from A1, and shown again as it was typed.
#[test]
fn k0475_a_name_is_typed_and_shown_from_the_selected_cell() {
    for (typed, at, kept) in [
        ("Sheet1!B3", (4, 2), "Sheet1!XFD1048575"),
        ("Sheet1!D7", (4, 2), "Sheet1!B3"),
        ("Sheet1!$B$3+Sheet1!$B3", (4, 2), "Sheet1!$B$3+Sheet1!$B1048575"),
        ("SUM(Sheet1!C5:E9)*Rate", (4, 2), "SUM(Sheet1!A1:C5)*Rate"),
        ("Sheet1!B3", (0, 0), "Sheet1!B3"),
        ("0.1", (4, 2), "0.1"),
    ] {
        assert_eq!(name_typed_at(typed, at), kept, "{typed} in {at:?}");
        assert_eq!(name_shown_at(kept, at), typed, "{kept} in {at:?}");
    }
    assert_eq!(with_fixed_references("LAMBDA(x,x+Data!B3)+SUM(B:$C)+$1:2+Rate"), "LAMBDA(x,x+Data!$B$3)+SUM($B:$C)+$1:$2+Rate");
}

/// Rows and columns put in and taken out: a range with a `$` at one end alone moves that end, and is lost with it.
#[test]
fn k0475_one_fixed_end_of_a_name_moves_alone() {
    use ibis_calc::formula::{Axis, adjust_name_references_in};
    for (formula, axis, at, count, want) in [
        ("Sheet1!$B3:D9", Axis::Columns, 0, 1, "Sheet1!$C3:D9"),
        ("Sheet1!$B3:D9", Axis::Columns, 0, 3, "Sheet1!D3:$E9"),
        ("Sheet1!$B3:D9", Axis::Columns, 1, -1, "Sheet1!#REF!"),
        ("Sheet1!$B3:D9", Axis::Rows, 0, 1, "Sheet1!$B3:D9"),
        ("Sheet1!$B$3:$D$9", Axis::Rows, 4, -1, "Sheet1!$B$3:$D$8"),
        ("Sheet1!A1048576", Axis::Rows, 1, 1, "Sheet1!A1048576"),
        ("Sheet2!$B$3", Axis::Rows, 0, 1, "Sheet2!$B$3"),
    ] {
        assert_eq!(adjust_name_references_in(formula, &[], "Sheet1", "Sheet1", axis, at, count), want, "{formula} {axis:?} {at} {count}");
    }
}

/// R1C1 references of a name are distances from the cell, kept as seen from A1; what is not a reference stays.
#[test]
fn k0475_a_name_given_in_r1c1_is_kept_from_a1() {
    use ibis_calc::formula::name_from_r1c1;
    for (given, want) in [
        ("Sheet1!R[1]C[1]", Some("Sheet1!B2")),
        ("Sheet1!R3C2", Some("Sheet1!$B$3")),
        ("SUM(R[-1]C:RC[-1],R2C1:R[1]C2)*Rate", Some("SUM(A1048576:XFD1,$A$2:$B2)*Rate")),
        ("COUNTIF('R1C1 a'!rc3,\"R1C1\")+ROW()", Some("COUNTIF('R1C1 a'!$C1,\"R1C1\")+ROW()")),
        ("0.1", Some("0.1")),
        ("SUM(R5:R6)", None),
        ("C[1]", None),
    ] {
        assert_eq!(name_from_r1c1(given).as_deref(), want, "{given}");
    }
}
