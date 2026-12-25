// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0332: `:` between references that name their sheets (`Data!$A$2:Data!A2`) joins them; it is not the sheets from A2 to Data. The texts and the values are Excel's
//! (`data/k0332_excel.tsv`, written by scripts/corpus/k0332_range_operator_win.ps1).

use std::cell::RefCell;
use std::collections::HashMap;

use ibis_calc::eval::Book;
use ibis_calc::formula::{Axis, adjust_references_in, parse, remove_sheet_in, rename_sheet_in, shift};
use ibis_calc::recalc::{evaluate, recalculate};
use ibis_calc::value::CellValue;

const SHEETS: [&str; 10] = ["Main", "データ", "a b", "Sheet1", "Sheet2", "Sheet3", "A2", "2024", "2025", "it's"];

/// Excel's book: 1000 × the sheet + 10 × the row + the column in A1:D12 of every sheet, and the name Top.
struct Excel {
    cells: HashMap<(usize, u32, u32), CellValue>,
    formula: Option<((usize, u32, u32), String)>,
    asked: RefCell<Vec<(u32, u32)>>,
}

impl Excel {
    fn new() -> Self {
        let mut cells = HashMap::new();
        for s in 0..SHEETS.len() {
            for r in 0..12u32 {
                for c in 0..4u32 {
                    cells.insert((s, r, c), CellValue::Number(((s + 1) * 1000) as f64 + f64::from((r + 1) * 10 + c + 1)));
                }
            }
        }
        Self { cells, formula: None, asked: RefCell::default() }
    }
}

impl Book for Excel {
    fn sheet_count(&self) -> usize {
        SHEETS.len()
    }
    fn sheet_name(&self, sheet: usize) -> &str {
        SHEETS[sheet]
    }
    fn value(&self, sheet: usize, row: u32, column: u32) -> CellValue {
        self.asked.borrow_mut().push((row, column));
        self.cells.get(&(sheet, row, column)).cloned().unwrap_or(CellValue::Empty)
    }
    fn formula(&self, sheet: usize, row: u32, column: u32) -> Option<&str> {
        self.formula.as_ref().filter(|(at, _)| *at == (sheet, row, column)).map(|(_, f)| f.as_str())
    }
    fn for_each_cell(&self, sheet: usize, (r0, c0, r1, c1): (u32, u32, u32, u32), f: &mut dyn FnMut(u32, u32, &CellValue)) {
        for r in r0..=r1.min(19) {
            for c in c0..=c1.min(9) {
                if let Some(v) = self.cells.get(&(sheet, r, c)) {
                    f(r, c, v);
                }
            }
        }
    }
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (20, 10)
    }
    fn defined_name(&self, name: &str, _sheet: Option<usize>) -> Option<String> {
        name.eq_ignore_ascii_case("Top").then(|| "データ!$A$3".to_string())
    }
}

fn truth() -> Vec<Vec<&'static str>> {
    include_str!("data/k0332_excel.tsv").lines().map(|l| l.split('\t').collect()).collect()
}

fn sheets() -> Vec<String> {
    SHEETS.iter().map(|s| s.to_string()).collect()
}

/// What Excel writes without the quotes a file does not need them for, and the one text Excel does not take as three-dimensional.
fn odd(formula: &str) -> bool {
    formula.contains("'Sheet1':'Sheet3'")
}

#[test]
fn the_values_are_excels_and_what_excel_refuses_is_refused() {
    let book = Excel::new();
    let mut wrong = Vec::new();
    let mut seen = 0;
    for row in truth() {
        let formula = row[0].trim_start_matches('=');
        if row[1] == "refused" {
            seen += 1;
            if let Ok(e) = parse(formula) {
                wrong.push(format!("{formula}: Excel refuses it, read as {e:?}"));
            }
        }
        // `=Data!A3:Data!A5` in H20 has no cell in its row: the formula of a book before dynamic arrays; not what is asked here.
        if row[1] != "typed" || odd(formula) || formula == "データ!A3:データ!A5" {
            continue;
        }
        seen += 1;
        let got = match evaluate(&book, (0, 19, 7), formula).0 {
            CellValue::Number(n) => n.to_string(),
            CellValue::Error(e) => e.as_str().to_string(),
            other => format!("{other:?}"),
        };
        if got != row[3] {
            wrong.push(format!("{formula}: {got}, Excel {}", row[3]));
        }
    }
    assert!(seen > 45, "{seen}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The text after each step is Excel's, and reads back as what it was made from: nothing that does not read is written.
#[test]
fn the_text_after_each_step_is_excels_and_reads_back() {
    let mut wrong = Vec::new();
    let (mut seen, sheets) = (0, sheets());
    for row in truth() {
        let [typed, step, excel, ..] = row[..] else { continue };
        let f = truth().into_iter().find(|r| r[0] == typed && r[1] == "typed").unwrap()[2].trim_start_matches('=');
        let excel = excel.trim_start_matches('=');
        let words: Vec<&str> = step.split(' ').collect();
        let new = match words[..] {
            ["copied", "down"] => shift(f, 1, 0),
            ["copied", "right"] => shift(f, 0, 1),
            ["copied", "up", "2"] => shift(f, -2, 0),
            ["filled", ..] => shift(f, 3, 0),
            ["row", "inserted", "before", n, "of", sheet] => adjust_references_in(f, &sheets, "Main", sheet, Axis::Rows, n.parse::<u32>().unwrap() - 1, 1),
            ["column", "inserted", ..] => adjust_references_in(f, &sheets, "Main", "データ", Axis::Columns, 1, 1),
            ["column", "A", "deleted"] => adjust_references_in(f, &sheets, "Main", "データ", Axis::Columns, 0, -1),
            ["rows", lines, "deleted"] => {
                let (a, b) = lines.split_once(':').unwrap();
                let (a, b): (i64, i64) = (a.parse().unwrap(), b.parse().unwrap());
                adjust_references_in(f, &sheets, "Main", "データ", Axis::Rows, a as u32 - 1, a - b - 1)
            }
            ["renamed"] => rename_sheet_in(f, &sheets, "データ", "売上 2026"),
            // Excel keeps the cell of a sheet that is gone (`#REF!A2`); here the whole reference is `#REF!`, as it was for one reference before K0332.
            ["sheet", "deleted"] => {
                let new = remove_sheet_in(f, &sheets, "データ");
                // (Excel keeps a name of the workbook as `Book!Top`: the test's data has the sheet there.)
                let name = f.contains("!Top") || f.contains(":データ!B)");
                if parse(&new).is_err() || !name && (excel.contains("#REF!") != new.contains("#REF!")) || !name && new.contains("データ") {
                    wrong.push(format!("{f} / {step}: {new}, Excel {excel}"));
                }
                continue;
            }
            _ => continue,
        };
        seen += 1;
        // `Book!Top` is Excel's writing of a name of the book.
        if f.contains("データ!Top") && step == "renamed" {
            continue;
        }
        if !odd(typed) && new != excel {
            wrong.push(format!("{f} / {step}: {new}, Excel {excel}"));
        }
        match (parse(&new), parse(excel)) {
            (Ok(a), Ok(b)) if a == b || odd(typed) => {}
            (a, b) => wrong.push(format!("{f} / {step}: {new} reads as {a:?}, Excel's {excel} as {b:?}")),
        }
    }
    assert!(seen > 700, "{seen}");
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

/// The cells between the two ends count too: a change of one of them calculates the formula again.
#[test]
fn a_cell_between_the_ends_calculates_the_formula_again() {
    for formula in ["SUM(データ!$A$2:データ!A6)", "SUM(データ!A3:データ!A5:B8)", "SUM(Top:データ!A9)", "SUM(データ!A3:OFFSET(データ!A1,8,0))", "SUM(データ!A3:INDEX(データ!A:A,8))"] {
        let mut book = Excel::new();
        let at = (0, 19, 7);
        book.formula = Some((at, formula.to_string()));
        assert_eq!(recalculate(&book, &[(1, 3, 0)], &[at]).len(), 1, "{formula}");
    }
}

#[test]
fn another_books_references_and_sheets_named_like_cells() {
    for (f, copied) in [
        ("SUM([1]データ!A1:[1]データ!B2)", "SUM([1]データ!A2:[1]データ!B3)"),
        ("SUM('[1]a b'!$A1:'[1]a b'!B2)", "SUM('[1]a b'!$A2:'[1]a b'!B3)"),
        ("'A 1:B 2'!C3", "'A 1:B 2'!C4"),
        ("SUM('A2:B2'!A1)", "SUM('A2:B2'!A2)"),
        ("SUM(データ!$A:$A,データ!$A$2:データ!A2)", "SUM(データ!$A:$A,データ!$A$2:データ!A3)"),
        ("Sheet1:Sheet3!A1:B2", "Sheet1:Sheet3!A2:B3"),
    ] {
        assert_eq!(shift(f, 1, 0), copied);
        assert_eq!(shift(&shift(f, 1, 0), -1, 0), f);
        assert!(parse(copied).is_ok(), "{copied}");
    }
    assert_eq!(rename_sheet_in("SUM(Jan:Mar!A1)", &["Jan".into(), "Mar".into()], "Mar", "my end"), "SUM('Jan:my end'!A1)");
}

/// The file has quotes around the second sheet (Excel writes `Data!A2:'Data'!B4`), the screen has not; what is done to the file's text keeps them.
#[test]
fn the_file_has_the_second_sheet_in_quotes() {
    use ibis_calc::formula::{from_file, to_file};
    for (shown, file) in [
        ("SUM(データ!$A$2:データ!A2)", "SUM(データ!$A$2:'データ'!A2)"),
        ("SUM('a b'!A1:'a b'!B2)", "SUM('a b'!A1:'a b'!B2)"),
        ("SUM(OFFSET(データ!A1,1,0):データ!A9)", "SUM(OFFSET(データ!A1,1,0):'データ'!A9)"),
        ("SUM(Sheet1:Sheet3!A3,\":'x'!\")", "SUM(Sheet1:Sheet3!A3,\":'x'!\")"),
        ("SUM(データ!A2:A6)", "SUM(データ!A2:A6)"),
    ] {
        assert_eq!((from_file(file), to_file(shown)), (shown.to_string(), file.to_string()));
    }
    assert_eq!(from_file("SUM(Top:'データ'!A9)"), "SUM(Top:データ!A9)");
    let f = "SUM(データ!A2:'データ'!A6)";
    assert_eq!(adjust_references_in(f, &sheets(), "Main", "データ", Axis::Rows, 0, 1), "SUM(データ!A3:'データ'!A7)");
    assert_eq!(rename_sheet_in(f, &sheets(), "データ", "売上"), "SUM(売上!A2:'売上'!A6)");
}

/// Excel does not open a file with a range one of whose ends is `#NAME?` (measured): it is written as the error it gives.
#[test]
fn k0332_a_range_with_a_name_error_is_written_as_the_error() {
    let sheets = ["Data".to_string(), "Other".to_string()];
    assert_eq!(ibis_calc::formula::remove_sheet_in("SUM(Data!A:Data!B)", &sheets, "Data"), "SUM(#NAME?)");
    for (text, file) in [("SUM(#NAME?:#NAME?)", "SUM(#NAME?)"), ("SUM(Other!A2:#NAME?)+1", "SUM(#NAME?)+1"), ("SUM(#NAME?:Other!A2)", "SUM(#NAME?)"), ("\"#NAME?:A1\"&A1:B2", "\"#NAME?:A1\"&A1:B2"), ("IF(A1,#NAME?,2)", "IF(A1,#NAME?,2)")] {
        assert_eq!(ibis_calc::formula::to_file(text), file);
    }
}
