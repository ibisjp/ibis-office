// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0332 (design: tasks/doc/test-design/K0332.md, T04-T05): a formula rewritten and rewritten back reads as the same tree: every formula of the workbooks under `test/` (those not in git too, where this
//! tree has them), and every pair of the shapes of a reference on the two sides of `:`, a comma, a space and an operator.
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use ibis_calc::eval::Book;
use ibis_calc::formula::parser::{Expr, parse};
use ibis_calc::formula::{Axis, adjust_references, from_file, rename_sheet, rewrite_references, shift, to_file};

/// What is wrong with `formula` rewritten, by the rewriting.
fn wrong(formula: &str) -> Vec<(&'static str, String)> {
    let Ok(tree) = parse(formula) else { return Vec::new() };
    let mut out = Vec::new();
    let mut check = |what: &'static str, rewritten: String, back: String| {
        if parse(&back).as_ref() != Ok(&tree) {
            out.push((what, if rewritten == back { rewritten } else { format!("{rewritten} -> {back}") }));
        }
    };
    let same = rewrite_references(formula, |r| Some(r.clone()));
    check("written again", same.clone(), same);
    let filed = to_file(formula);
    check("the file's form", filed.clone(), from_file(&filed));
    let mut sheets = HashSet::new();
    rewrite_references(formula, |r| {
        sheets.extend(r.sheet.iter().filter(|s| s.book.is_none()).flat_map(|s| std::iter::once(s.first.clone()).chain(s.last.clone())));
        Some(r.clone())
    });
    let there = shift(formula, 1, 1);
    if !there.contains("#REF!") {
        check("copied and back", there.clone(), shift(&there, -1, -1));
    }
    for sheet in sheets.into_iter().chain(["Its own sheet".to_string()]) {
        let renamed = rename_sheet(formula, &sheet, "K0332 new name");
        check("sheet renamed and back", renamed.clone(), rename_sheet(&renamed, "K0332 new name", &sheet));
        for (what, axis) in [("rows inserted and deleted", Axis::Rows), ("columns inserted and deleted", Axis::Columns)] {
            let inserted = adjust_references(formula, "Its own sheet", &sheet, axis, 0, 1);
            // What reaches the last row or column is cut there: it does not come back.
            if !["#REF!", "1048576", "XFD"].iter().any(|end| inserted.contains(end)) {
                check(what, inserted.clone(), adjust_references(&inserted, "Its own sheet", &sheet, axis, 0, -1));
            }
        }
    }
    out
}

fn report(all: BTreeMap<String, Vec<(&'static str, String)>>, of: usize) {
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    all.values().flatten().for_each(|(what, _)| *kinds.entry(what).or_default() += 1);
    let lines: Vec<String> = all.iter().take(60).map(|(f, w)| format!("{f}\n{}", w.iter().map(|(what, r)| format!("    {what}: {r}")).collect::<Vec<_>>().join("\n"))).collect();
    assert!(all.is_empty(), "{} of {of} formulas do not come back ({kinds:?}):\n{}", all.len(), lines.join("\n"));
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["xlsx", "xlsm", "xls", "xlsb", "ods"].contains(&e.to_ascii_lowercase().as_str())) {
            out.push(path);
        }
    }
}

/// T04.
#[test]
fn k0332_t04_every_formula_of_the_workbooks_here_comes_back() {
    let mut found = Vec::new();
    for dir in ["benchmark", "editing", "fixtures", "corpus-report", "github-issue", "private"] {
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test").join(dir), &mut found);
    }
    let (mut formulas, mut opened, mut cells) = (HashSet::new(), 0, 0);
    for path in &found {
        let Ok(book) = std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| ibis_formats::open(d).map_err(|e| e.to_string())) else { continue };
        let view = ibis_doc_model::BookView::new(&book.presentation);
        opened += 1;
        for (sheet, row, column) in view.formula_cells() {
            cells += 1;
            formulas.extend(view.formula(sheet, row, column).map(str::to_string));
        }
        formulas.extend(book.presentation.workbook.iter().flat_map(|w| &w.names).map(|n| n.formula.clone()));
    }
    let unread = formulas.iter().filter(|f| parse(f).is_err()).count();
    eprintln!("{} files, {opened} workbooks opened, {cells} cells with a formula, {} formulas, {unread} not read", found.len(), formulas.len());
    assert!(formulas.len() > 1000, "the workbooks of this tree have formulas");
    let of = formulas.len();
    report(formulas.into_iter().map(|f| (wrong(&f), f)).filter(|(w, _)| !w.is_empty()).map(|(w, f)| (f, w)).collect(), of);
}

/// T05: 23 shapes, each on both sides of five joints. (Not `$B$2:$B2` beside `B2`: `B2:$B$2` copied has its corners the other way round, as in Excel.)
#[test]
fn k0332_t05_every_pair_of_references_comes_back() {
    let shapes = [
        "B2", "$E$9", "B2:C4", "B:C", "2:3", "Data!B2", "Data!$E$9", "Data!B2:C4", "Data!B:C", "Data!2:3", "$E$9:$E9", "Data!E$9:E9", "'My Data'!B2", "'S1'!B2", "売上!B2", "Data:Other!B2", "'Data:My Data'!B2:C4",
        "[1]Data!B2", "'C:\\a b\\[k.xlsx]Data'!B2", "OFFSET(Data!B2,1,1)", "(Data!B2)", "Rate", "Data!Rate",
    ];
    let (mut all, mut of) = (BTreeMap::new(), 0);
    for a in shapes {
        for b in shapes {
            for joint in [":", ",", " ", "+", "&\"Data!B2:Data!C3\"&"] {
                let formula = format!("SUM({a}{joint}{b})");
                of += 1;
                match parse(&formula) {
                    Ok(Expr::Call { .. }) => {
                        let w = wrong(&formula);
                        if !w.is_empty() {
                            all.insert(formula, w);
                        }
                    }
                    other => {
                        all.insert(formula, vec![("not read", format!("{other:?}"))]);
                    }
                }
            }
        }
    }
    report(all, of);
}

/// T06: what reaches the last row or column, as Excel 16.0.20625 has it after a row or a column is inserted or deleted (measured on this PC, 2026-12-24): the whole sheet stays the whole sheet, and an area
/// that ends at the last row still ends there.
#[test]
fn k0332_t06_a_reference_to_the_last_row_still_ends_there() {
    let (row, column) = (Axis::Rows, Axis::Columns);
    // (formula, axis, before or from, how many, Excel's; the second is the same area in other words)
    let cases = [
        ("$1:$1048576", row, 0, 1, ["$1:$1048576", "$1:$1048576"]),
        ("$1:$1048576", row, 2, 1, ["$1:$1048576", "$1:$1048576"]),
        ("$1:$1048576", row, 0, -1, ["$1:$1048576", "$1:$1048576"]),
        ("$1:$1048576", column, 0, 1, ["$1:$1048576", "$1:$1048576"]),
        ("$1:$1048576", column, 0, -1, ["$1:$1048576", "$1:$1048576"]),
        ("1:1048576", row, 0, 1, ["1:1048576", "1:1048576"]),
        ("1:1048576", row, 0, -1, ["1:1048576", "1:1048576"]),
        ("$A:$XFD", row, 0, 1, ["$1:$1048576", "$A:$XFD"]),
        ("$A:$XFD", column, 0, 1, ["$1:$1048576", "$A:$XFD"]),
        ("$A:$XFD", column, 0, -1, ["$1:$1048576", "$A:$XFD"]),
        ("$A$1:$B$1048576", row, 0, 1, ["$A:$B", "$A$1:$B$1048576"]),
        ("$A$1:$B$1048576", row, 0, -1, ["$A:$B", "$A$1:$B$1048576"]),
        ("$A$1:$B$1048576", column, 0, 1, ["$B:$C", "$B$1:$C$1048576"]),
        ("A5:A1048576", row, 0, 1, ["A6:A1048576", "A6:A1048576"]),
        ("A5:A1048576", row, 0, -1, ["A4:A1048576", "A4:A1048576"]),
        ("$A$1:$XFD$1", row, 0, 1, ["$2:$2", "$A$2:$XFD$2"]),
        ("$A$1:$XFD$1", column, 0, 1, ["$1:$1", "$A$1:$XFD$1"]),
        ("$A$1:$XFD$1", column, 0, -1, ["$1:$1", "$A$1:$XFD$1"]),
        ("$1:$1", row, 0, 1, ["$2:$2", "$2:$2"]),
    ];
    let mut bad = Vec::new();
    for (area, axis, at, count, excel) in cases {
        let now = adjust_references(&format!("ROWS(Data!{area})"), "Calc", "Data", axis, at, count);
        if !excel.iter().any(|e| now == format!("ROWS(Data!{e})")) {
            bad.push(format!("{area}, {count} {} at {at}: {now}, Excel's {}", if axis == Axis::Rows { "rows" } else { "columns" }, excel[0]));
        }
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), cases.len(), bad.join("\n"));
}
