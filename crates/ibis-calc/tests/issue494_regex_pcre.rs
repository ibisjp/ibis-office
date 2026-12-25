// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #494 (tasks/doc/test-design/issue-494.md): the regular expressions of REGEXTEST, REGEXEXTRACT, REGEXREPLACE and of XLOOKUP / XMATCH
//! (match_mode 3) are read as Excel's engine (PCRE2) reads them: the backtracking verbs of the issue ((*SKIP)(*F)) and their kin, \K, atomic groups,
//! possessive quantifiers, recursion and conditionals. The answers are Excel's (test/fixtures/issue494/golden.windows.tsv, from regex.xlsx by
//! scripts/corpus/office_truth_win.ps1; the formulas are cases.tsv, made by scripts/corpus/issue494_fixtures.py).
use ibis_calc::eval::Book;
use ibis_calc::recalc::evaluate;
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

fn table(name: &str) -> Vec<(String, String)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue494").join(name);
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .skip(1)
        .map(|l| {
            let (a, b) = l.split_once('\t').unwrap();
            (a.to_string(), b.to_string())
        })
        .collect()
}

/// A value as Excel's cell shows it in the PDF: a text as it is, TRUE / FALSE, a whole number without decimals, an error by its name.
fn shown(v: &CellValue) -> String {
    match v {
        CellValue::Text(t) => t.clone(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Number(n) if n.fract() == 0.0 => format!("{}", *n as i64),
        CellValue::Number(n) => n.to_string(),
        CellValue::Error(e) => e.to_string(),
        other => format!("{other:?}"),
    }
}

/// The cases of one group of ids (by their first letter) against Excel's answers.
fn against_excel(prefixes: &[char]) -> Vec<String> {
    against_excel_where(|id| prefixes.contains(&id.chars().next().unwrap()))
}

/// The cases whose id `which` takes, against Excel's answers.
fn against_excel_where(which: impl Fn(&str) -> bool) -> Vec<String> {
    let excel: std::collections::HashMap<String, String> = table("golden.windows.tsv").into_iter().collect();
    let cases = table("cases.tsv");
    let mut wrong = Vec::new();
    let mut count = 0;
    for (id, formula) in cases.iter().filter(|(id, _)| which(id)) {
        let want = excel.get(id).unwrap_or_else(|| panic!("{id}: no answer of Excel"));
        let (got, unsupported) = evaluate(&Empty, (0, 0, 1), formula.trim_start_matches('='));
        count += 1;
        let got = shown(&got);
        if &got != want || unsupported {
            wrong.push(format!("{id} {formula}: {got:?}{}, Excel {want:?}", if unsupported { " (unsupported)" } else { "" }));
        }
    }
    assert!(count > 0, "no case");
    wrong
}

/// T01 (R1): the issue's formula.
#[test]
fn issue494_t01_the_issues_formula() {
    let wrong = against_excel(&['i']);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (R1, R2): the backtracking verbs in REGEXREPLACE ((*SKIP)(*F), (*FAIL), (?!), (*PRUNE), (*COMMIT), (*ACCEPT), (*THEN)), with occurrence and
/// case_sensitivity, and an unknown verb (#VALUE!).
#[test]
fn issue494_t02_backtracking_verbs_in_regexreplace() {
    let wrong = against_excel(&['v']);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T03 (R3): the same pattern in REGEXTEST, REGEXEXTRACT (one and all), XLOOKUP and XMATCH with match_mode 3: every function that takes a regular
/// expression reads it the same way; XLOOKUP and XMATCH tell the case apart as Excel does (x03, x04).
#[test]
fn issue494_t03_every_regex_function_reads_the_verbs() {
    let wrong = against_excel(&['t', 'e', 'x']);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04 (R4, a guard): what else PCRE2 has and the engine of today reads already: \K, atomic groups, possessive quantifiers, conditionals, named and
/// numbered groups in the replacement. A new engine must keep them.
#[test]
fn issue494_t04_other_pcre_syntax() {
    let wrong = against_excel_where(|id| id.starts_with('p') && id != "p05");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04b (R4): recursion ((?R)), which the engine of today does not read (#VALUE!).
#[test]
fn issue494_t04b_recursion() {
    let wrong = against_excel_where(|id| id == "p05");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T05 (R3, a rule): the regular expressions of the functions are made in one place, so that a pattern is read the same way by all of them: one
/// builder of a regular expression (`RegexBuilder::new`, `Regex::new`, a PCRE compile) in the functions of the crate.
#[test]
fn issue494_t05_one_place_makes_the_regular_expressions() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/functions");
    let mut places = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        let body = text.split("#[cfg(test)]").next().unwrap();
        for (i, line) in body.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            // A pattern of the formula (a variable), not one of the crate's own fixed patterns (`Regex::new(r"...")` in a `LazyLock`).
            let user_pattern = ["RegexBuilder::new(", "Regex::new(", "Regex::with_options(", ".build("]
                .iter()
                .filter_map(|p| code.find(p).map(|i| &code[i + p.len()..]))
                .any(|arg| !arg.trim_start().starts_with("r\"") && !arg.trim_start().starts_with('"') && !arg.trim_start().starts_with(')'));
            if user_pattern || code.contains("pcre2::") {
                places.push(format!("{}:{}", e.file_name().to_string_lossy(), i + 1));
            }
        }
    }
    assert!(places.len() == 1, "the regular expressions are made in {} places: {places:?}", places.len());
}

/// The cases of the review (test/fixtures/issue494/review.windows.tsv) whose id `which` takes, against Excel's answers.
fn review_where(which: impl Fn(&str) -> bool) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue494/review.windows.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for line in text.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        let (id, formula, want) = (f[0], f[1], f[2]);
        if !which(id) {
            continue;
        }
        count += 1;
        let (got, unsupported) = evaluate(&Empty, (0, 0, 1), formula.trim_start_matches('='));
        let got = shown(&got);
        if got != want || unsupported {
            wrong.push(format!("{id} {formula}: {got:?}, Excel {want:?}"));
        }
    }
    assert!(count > 0, "no case");
    wrong
}

/// Where only the number of PCRE2's match limit decides (Excel stops earlier than PCRE2's default of 10,000,000 backtracking points as
/// this engine counts them: about 1,000,000; to use that measured number needs the user's decision, `docs/rule/measuredConstantsRule.md`).
const AT_THE_LIMIT: &[&str] = &["n17", "n18", "n20", "n22", "n23", "n25", "n28", "n29", "p19", "w17", "w18", "d20"];

/// T06 (R4, the review): line breaks before the end (`$` before CR, LF and CR LF, not U+0085), the dot not over CR, POSIX classes keep their
/// case, a recursion that does not move is no match, 250 nested parentheses and not 251, and a pattern that backtracks without end is
/// #VALUE! whatever it uses (one engine, one meaning).
#[test]
fn issue494_t06_review_cases() {
    let wrong = review_where(|id| !AT_THE_LIMIT.contains(&id));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T06b: the cases near Excel's match limit.
#[test]
#[ignore = "#494: Excel's match limit is about a tenth of PCRE2's default as this engine counts (waiting for the user's decision)"]
fn issue494_t06b_at_excels_match_limit() {
    let wrong = review_where(|id| AT_THE_LIMIT.contains(&id));
    assert!(wrong.is_empty(), "{wrong:#?}");
}
