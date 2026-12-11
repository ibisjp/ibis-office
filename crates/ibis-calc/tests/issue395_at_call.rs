// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #395: a function named with `@` in parentheses, called (`=(@SUM)(1,2)`), against what Microsoft Excel for Windows did with each
//! formula (test/fixtures/office-truth/issue395-excel.tsv, made by scripts/corpus/excel_at_call_395_win.ps1: A1:A3 = 1, 2, 3, each formula
//! set with Range.Formula2 into column C from C4). Tests T1-T4 and the formula text of T5-T6 of
//! tasks/doc/test-design/issue-395-at-function-call.md.
use ibis_calc::eval::Book;
use ibis_calc::formula::{from_file, normalize_case, parse, to_file, to_file_with_names};
use ibis_calc::recalc::evaluate;
use ibis_calc::CellValue;

struct Sheet;

impl Book for Sheet {
    fn sheet_count(&self) -> usize {
        1
    }
    fn sheet_name(&self, _: usize) -> &str {
        "Sheet1"
    }
    fn value(&self, _: usize, row: u32, column: u32) -> CellValue {
        if column == 0 && row < 3 { CellValue::Number(row as f64 + 1.0) } else { CellValue::Empty }
    }
    fn formula(&self, _: usize, _: u32, _: u32) -> Option<&str> {
        None
    }
    fn for_each_cell(&self, _: usize, (r0, c0, r1, c1): (u32, u32, u32, u32), f: &mut dyn FnMut(u32, u32, &CellValue)) {
        for r in r0..=r1.min(99) {
            for c in c0..=c1.min(9) {
                let v = self.value(0, r, c);
                if !v.is_empty() {
                    f(r, c, &v);
                }
            }
        }
    }
    fn extent(&self, _: usize) -> (u32, u32) {
        (3, 1)
    }
    fn defined_name(&self, _: &str, _: Option<usize>) -> Option<String> {
        None
    }
    fn dynamic(&self, _: usize, _: u32, _: u32) -> bool {
        true
    }
}

/// A row of the table: the cell, the input, whether Excel took it, its Formula2, its Text, and the `<f>` of the file it saved.
struct Row {
    row: u32,
    input: String,
    taken: bool,
    formula2: String,
    text: String,
    file: String,
}

fn rows() -> Vec<Row> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/issue395-excel.tsv");
    let text = std::fs::read_to_string(&path).unwrap();
    text.lines()
        .filter(|l| l.starts_with('C') && !l.starts_with("cell"))
        .map(|l| {
            let f: Vec<&str> = l.trim_end_matches('\r').split('\t').collect();
            let field = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            Row { row: f[0][1..].parse().unwrap(), input: field(1), taken: f[2] == "ok", formula2: field(3), text: field(4), file: field(6) }
        })
        .collect()
}

/// Excel's Text of a value (a narrow column: the numbers here are integers, but NOW's).
fn shown(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => ibis_calc::number_to_xml(*n),
        CellValue::Error(e) => e.as_str().to_string(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Text(t) => t.clone(),
        CellValue::Empty => String::new(),
    }
}

fn value_at(row: u32, formula: &str) -> CellValue {
    evaluate(&Sheet, (0, row - 1, 2), formula).0
}

#[test]
fn issue395_at_function_in_parens_is_called() {
    assert!(matches!(parse("(@SUM)(1,2)"), Ok(ibis_calc::formula::Expr::Invoke { .. })));
    assert_eq!(value_at(4, "(@SUM)(1,2)"), CellValue::Number(3.0));
}

#[test]
fn issue395_called_function_values_match_excel() {
    let rows = rows();
    assert!(rows.iter().filter(|r| r.taken).count() >= 17, "the table has the rows of the design");
    let mut wrong = Vec::new();
    for r in rows.iter().filter(|r| r.taken) {
        let v = value_at(r.row, &r.input[1..]);
        // NOW: a number, the time it was calculated.
        let ok = if r.input.contains("NOW)()") { matches!(v, CellValue::Number(_)) } else { shown(&v) == r.text };
        if !ok {
            wrong.push(format!("{}: Excel {} ibisOffice {}", r.input, r.text, shown(&v)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A function called with a number of arguments it does not take: #CALC!, but IF with its condition alone #VALUE!; LET and LAMBDA are
/// no function values (#NAME?). What Excel gave for 40 calls (test/fixtures/office-truth/issue395-arity-excel.tsv, made with
/// `scripts/corpus/excel_at_call_395_win.ps1 -Probe`).
#[test]
fn issue395_called_function_arity_matches_excel() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/issue395-arity-excel.tsv");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for l in text.lines().filter(|l| l.starts_with('=')) {
        let f: Vec<&str> = l.trim_end_matches('\r').split('\t').collect();
        assert_eq!(f[1], "ok", "{l}");
        count += 1;
        let v = value_at(4, &f[0][1..]);
        let ok = if f[0].contains("TODAY") { matches!(v, CellValue::Number(_)) } else { shown(&v) == f[3] };
        if !ok {
            wrong.push(format!("{}: Excel {} ibisOffice {}", f[0], f[3], shown(&v)));
        }
    }
    assert_eq!(count, 40);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue395_unmarked_function_in_parens_is_rejected() {
    let refused: Vec<Row> = rows().into_iter().filter(|r| !r.taken).collect();
    assert!(refused.iter().any(|r| r.input == "=(SUM)(1,2)") && refused.iter().any(|r| r.input == "=@(SUM)(1,2)"));
    for r in &refused {
        // `=IF(TRUE)` is refused for its number of arguments, which ibisOffice does not check when a formula is typed (it is #VALUE!).
        if r.input == "=IF(TRUE)" {
            continue;
        }
        assert!(parse(&r.input[1..]).is_err(), "{} is refused by Excel", r.input);
    }
}

#[test]
fn issue395_formula_text_matches_excel() {
    for r in rows().iter().filter(|r| r.taken) {
        assert_eq!(format!("={}", normalize_case(&r.input[1..], &["Sheet1"])), r.formula2, "typed {}", r.input);
    }
}

/// The text of T5 and T6: the file's `<f>` read is Excel's Formula2, and the formula written is the `<f>` Excel wrote.
#[test]
fn issue395_file_formula_text_matches_excel() {
    for r in rows().iter().filter(|r| r.taken && !r.file.is_empty()) {
        assert_eq!(format!("={}", from_file(&r.file)), r.formula2, "read {}", r.file);
        // A workbook with no name called SUM (the cells' formulas are saved knowing the names).
        assert_eq!(to_file_with_names(&r.formula2[1..], Some(&|_| false)), r.file, "written {}", r.formula2);
        // `=SUM` and `=@SUM`: the file has `_xleta.SUM`, but a name may be called SUM (Excel lets it, measured): without the workbook's
        // names (a conditional format's formula) or with such a name, the word is written as it is.
        if r.input == "=SUM" || r.input == "=@SUM" {
            let plain = r.file.replace("_xleta.", "");
            assert_eq!(to_file(&r.formula2[1..]), plain, "written {}", r.formula2);
            assert_eq!(to_file_with_names(&r.formula2[1..], Some(&|n| n.eq_ignore_ascii_case("sum"))), plain, "written {}", r.formula2);
        } else {
            assert_eq!(to_file(&r.formula2[1..]), r.file, "written {}", r.formula2);
        }
    }
}

/// 数式の検証 (the step evaluator): the call shows in its parentheses and comes out as Excel's value; the function itself is not
/// shown as a value of its own (it has none: #CALC!), the arguments are worked out first, then the call.
#[test]
fn issue395_step_evaluation_calls_the_function() {
    use ibis_calc::eval::step::EvaluateSession;
    for (formula, shown_first, result) in [
        ("=(@SUM)(1,2)", "=(@SUM)(1, 2)", CellValue::Number(3.0)),
        ("=(@SUM)(1+1,2)", "=(@SUM)(1 + 1, 2)", CellValue::Number(4.0)),
        ("=LAMBDA(x,x+1)(2)", "=LAMBDA(x, x + 1)(2)", CellValue::Number(3.0)),
    ] {
        let mut session = EvaluateSession::with_formula(&Sheet, 0, 3, 2, formula).unwrap();
        assert_eq!(session.info(&Sheet).formula_text, shown_first, "{formula}");
        let mut steps = 0;
        while session.step(&Sheet) && steps < 10 {
            steps += 1;
        }
        let info = session.info(&Sheet);
        assert!(info.is_finished, "{formula}");
        assert_eq!(info.result_value, Some(result), "{formula}");
    }
}
