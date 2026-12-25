// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0417: an area whose two corners are the same cell keeps the `$` of each: `SUM($A$1:$A1)`, the first cell of a running total, was `SUM($A$1:$A$1)` (`SUM($A$1)` in 0.8.13) as soon as it was typed, and
//! every cell it was filled to had a wrong total.
use ibis_calc::formula::{Axis, adjust_references, normalize_case, rename_sheet, shift, transpose};

#[test]
fn k0417_what_is_typed_stays_and_is_filled_down() {
    for (typed, entered, down) in [
        ("SUM($A$1:$A1)", "SUM($A$1:$A1)", "SUM($A$1:$A3)"),
        ("sum($a$1:a1)", "SUM($A$1:A1)", "SUM($A$1:A3)"),
        ("SUM(Data!$A$1:$A1)", "SUM(Data!$A$1:$A1)", "SUM(Data!$A$1:$A3)"),
        ("SUM(Data:Other!$A$1:$A1)", "SUM(Data:Other!$A$1:$A1)", "SUM(Data:Other!$A$1:$A3)"),
        ("SUM($A$1:A$1)", "SUM($A$1:A$1)", "SUM($A$1:A$1)"),
        ("SUM(A1:A1)", "SUM(A1:A1)", "SUM(A3:A3)"),
        ("SUM($A1:$A$1)", "SUM($A1:$A$1)", "SUM($A$1:$A3)"),
        ("COUNTIF(B$2:B2,B2)", "COUNTIF(B$2:B2,B2)", "COUNTIF(B$2:B4,B4)"),
        ("$A$1+A1", "$A$1+A1", "$A$1+A3"),
        ("SUM($1:1)", "SUM($1:1)", "SUM($1:3)"),
        ("SUM($A:A)", "SUM($A:A)", "SUM($A:A)"),
    ] {
        let now = normalize_case(typed, &["Data", "Other"]);
        assert_eq!(now, entered, "typed: {typed}");
        assert_eq!(shift(&now, 2, 0), down, "filled two down: {typed}");
        assert_eq!(normalize_case(&now, &["Data", "Other"]), now, "entered again: {typed}");
    }
}

/// The four ways of `$` at each corner, on one cell, whole columns and whole rows, with a sheet and without.
#[test]
fn k0417_every_pair_of_dollars_stays() {
    for sheet in ["", "Data!", "'My Data'!", "Data:Other!"] {
        for corners in [["B2", "$B2", "B$2", "$B$2"].as_slice(), &["B", "$B"], &["2", "$2"]] {
            for a in corners {
                for b in corners {
                    let f = format!("SUM({sheet}{a}:{b})");
                    assert_eq!(normalize_case(&f, &["Data", "My Data", "Other"]), f);
                    assert_eq!(shift(&f, 0, 0), f);
                    assert_eq!(adjust_references(&f, "S", "Data", Axis::Rows, 20, 1), f);
                }
            }
        }
    }
}

#[test]
fn k0417_rows_columns_and_copies_keep_each_dollar() {
    let f = "SUM(Data!$B$3:$B3)";
    assert_eq!(adjust_references(f, "S", "Data", Axis::Rows, 0, 1), "SUM(Data!$B$4:$B4)", "a row above");
    assert_eq!(adjust_references(f, "S", "Data", Axis::Rows, 9, 1), f, "a row far below");
    assert_eq!(adjust_references(f, "S", "Data", Axis::Rows, 0, -1), "SUM(Data!$B$2:$B2)", "a row above taken out");
    assert_eq!(adjust_references(f, "S", "Data", Axis::Columns, 0, 1), "SUM(Data!$C$3:$C3)", "a column before");
    assert_eq!(adjust_references("SUM(Data!$B$3:$B5)", "S", "Data", Axis::Rows, 3, -2), f, "all but its first row taken out");
    assert_eq!(rename_sheet(f, "Data", "New"), "SUM(New!$B$3:$B3)");
    assert_eq!(shift("SUM($B$3:$B5)", -2, 0), "SUM($B$3:$B3)", "copied up to one cell");
    assert_eq!(shift("SUM($B$3:D$3)", 0, -2), "SUM($B$3:B$3)", "copied across to one cell");
    assert_eq!(transpose("SUM($B$3:$B3)", (2, 2), (2, 1), |_, _, _| false), "SUM($B$3:$B3)");
}

/// `H4` as its row and column, 0-based (one letter).
fn place(cell: &str) -> (i64, i64) {
    (cell[1..].parse::<i64>().expect("a row") - 1, i64::from(cell.as_bytes()[0] - b'A'))
}

/// What Excel writes (measured, `test/fixtures/k0417/excel.tsv`; the design is `tasks/doc/test-design/K0417.md`) for each way of `$` at the two corners of one cell, whole columns and rows, and corners
/// typed the other way round: typed, copied, rows and columns put in and taken out, sorted and on another sheet.
#[test]
fn k0417_the_formulas_are_the_ones_excel_writes() {
    let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0417/excel.tsv")).expect("the table");
    let (mut wrong, mut of, mut base) = (Vec::new(), std::collections::BTreeMap::new(), (2, 7));
    for line in table.lines().skip(1) {
        let mut parts = line.split('\t');
        let mut next = || parts.next().expect("a column").trim_start_matches('=');
        let (typed, step, cell, excel) = (next(), next(), next(), next());
        let at = |row: i64, column: i64| shift(&normalize_case(typed, &["S"]), row - base.0, column - base.1);
        let rows = |f: &str, at: u32, count: i64| adjust_references(f, "S", "S", Axis::Rows, at, count);
        let ours = match step {
            "typed" => {
                base = place(cell);
                normalize_case(typed, &["S"])
            }
            "down" | "up" | "right" => at(place(cell).0, place(cell).1),
            "col ins B" => adjust_references(&at(place(cell).0, 7), "S", "S", Axis::Columns, 1, 1),
            "col del T" => adjust_references(&at(place(cell).0, 7), "S", "S", Axis::Columns, 19, -1),
            "row del 2" => rows(&at(place(cell).0 + 1, 7), 1, -1),
            "row del of the cell" => rows(&rows(&at(place(cell).0 + 2, 7), 1, -1), 1, -1),
            // Typed in row 1, and turned over: row 5 is the first. The four whose first row alone has no `$` differ from Excel's in where the `$` is, the area is the same (the design leaves them out).
            "sorted" => {
                let to: i64 = cell.parse().expect("a row");
                let first = shift(&typed.replace('3', "1"), 5 - to, 0);
                let ours = ibis_calc::formula::shift_sorted(&first, to - (6 - to));
                let (start, end) = typed[4..typed.len() - 1].split_once(':').expect("a range");
                if !start.trim_start_matches('$').contains('$') && end.trim_start_matches('$').contains('$') { continue } else { ours }
            }
            "sheet" => {
                let typed = normalize_case(&typed.replace("SUM(", "SUM(S!").replace('3', "4"), &["S"]);
                shift(&typed, if cell == "1" { 0 } else { 2 }, 0)
            }
            "reopened 51" | "reopened 56" => at(place(cell).0, 7),
            _ => match step.strip_prefix("row ins ") {
                Some(n) => {
                    let n: i64 = n.parse().expect("a row");
                    let now = place(cell).0;
                    rows(&at(if now >= n - 1 { now - 1 } else { now }, 7), n as u32 - 1, 1)
                }
                None => continue,
            },
        };
        *of.entry(step).or_insert(0) += 1;
        if ours != excel {
            wrong.push(format!("{typed} {step} {cell}: {ours}, Excel {excel}"));
        }
    }
    println!("{of:?}");
    assert!(wrong.is_empty(), "{} wrong of {of:?}:\n{}", wrong.len(), wrong.join("\n"));
}
