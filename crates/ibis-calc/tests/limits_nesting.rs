// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A damaged formula that nests without end or runs on without end (issues #350, #351): it does not parse, and nothing overflows the stack
//! (Excel: 64 levels of nesting, 8,192 characters). Run on the small stack of the web version.
use ibis_calc::formula::{MAX_FORMULA_LENGTH, MAX_FORMULA_NESTING, parse};

fn small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(1024 * 1024).spawn(f).unwrap().join().unwrap();
}

#[test]
fn a_formula_nested_100000_deep_does_not_parse() {
    small_stack(|| {
        for text in ["(".repeat(100_000) + "1" + &")".repeat(100_000), "-".repeat(100_000) + "1", "SUM(".repeat(100_000) + "1" + &")".repeat(100_000), "{".repeat(100_000), "A1".to_string() + &"#".repeat(5000), "1".to_string() + &"%".repeat(5000), "A1".to_string() + &" A1".repeat(2000), "A1".to_string() + &":A1".repeat(2000), "LAMBDA(x,x)(1)".to_string() + &"(1)".repeat(2000)] {
            assert!(parse(&text).is_err());
        }
    });
}

#[test]
fn a_formula_of_100000_terms_does_not_parse() {
    small_stack(|| {
        let text = "1".to_string() + &"+1".repeat(100_000);
        assert!(parse(&text).is_err());
    });
}

#[test]
fn excels_own_limits_still_parse() {
    small_stack(|| {
        let ok = "(".repeat(MAX_FORMULA_NESTING - 1) + "1" + &")".repeat(MAX_FORMULA_NESTING - 1);
        assert!(parse(&ok).is_ok());
        let long = "1".to_string() + &"+1".repeat((MAX_FORMULA_LENGTH - 1) / 2);
        assert!(long.len() <= MAX_FORMULA_LENGTH);
        let e = parse(&long);
        assert!(e.is_ok());
        drop(e);
    });
}

struct Few(Vec<String>);

impl ibis_calc::eval::Book for Few {
    fn sheet_count(&self) -> usize {
        1
    }
    fn sheet_name(&self, _sheet: usize) -> &str {
        "Sheet1"
    }
    fn value(&self, _sheet: usize, _row: u32, _column: u32) -> ibis_calc::CellValue {
        ibis_calc::CellValue::Empty
    }
    fn formula(&self, _sheet: usize, row: u32, column: u32) -> Option<&str> {
        if column == 0 { self.0.get(row as usize).map(|s| s.as_str()) } else { None }
    }
    fn for_each_cell(&self, _s: usize, _a: (u32, u32, u32, u32), _f: &mut dyn FnMut(u32, u32, &ibis_calc::CellValue)) {}
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (self.0.len() as u32, 1)
    }
    fn defined_name(&self, _name: &str, _sheet: Option<usize>) -> Option<String> {
        None
    }
    fn dynamic(&self, _sheet: usize, _row: u32, _column: u32) -> bool {
        false
    }
}

#[test]
fn a_formula_of_the_longest_length_and_a_circular_reference_are_calculated_on_a_small_stack() {
    small_stack(|| {
        let long = "1".to_string() + &"+1".repeat((MAX_FORMULA_LENGTH - 1) / 2);
        let book = Few(vec![long, "A3".into(), "A2".into(), "(".repeat(100_000)]);
        let cells: Vec<(usize, u32, u32)> = (0..4).map(|r| (0usize, r, 0u32)).collect();
        let results = ibis_calc::recalc::recalculate(&book, &cells, &cells);
        assert_eq!(results.len(), 4);
        let first = results.iter().find(|r| r.cell == (0, 0, 0)).unwrap();
        assert_eq!(first.value, ibis_calc::CellValue::Number(((MAX_FORMULA_LENGTH - 1) / 2 + 1) as f64));
    });
}

fn calc_one(formula: &str) -> ibis_calc::CellValue {
    let book = Few(vec![formula.to_string()]);
    let cells = vec![(0usize, 0u32, 0u32)];
    ibis_calc::recalc::recalculate(&book, &cells, &cells).into_iter().next().unwrap().value
}

#[test]
fn xml_nested_5000_deep_is_an_error() {
    small_stack(|| {
        let deep = calc_one("FILTERXML(REPT(\"<a>\",5000)&REPT(\"</a>\",5000),\"//a\")");
        assert!(matches!(deep, ibis_calc::CellValue::Error(_)), "{deep:?}");
        let ok = calc_one("FILTERXML(REPT(\"<a>\",200)&\"x\"&REPT(\"</a>\",200),\"//a\")");
        assert!(!matches!(ok, ibis_calc::CellValue::Error(_)), "{ok:?}");
    });
}

#[test]
fn an_array_of_17_billion_cells_is_an_error_not_an_allocation() {
    small_stack(|| {
        for f in ["MAKEARRAY(1048576,16384,LAMBDA(r,c,1))", "EXPAND(1,1048576,16384)", "RANDARRAY(1048576,16384)", "SEQUENCE(1048576,16384)", "SUM(ROW(A1:A1048576)+COLUMN(A1:XFD1))", "TAKE(SEQUENCE(1,16384),{1;2},SEQUENCE(1048576))", "VSTACK(SEQUENCE(1048576),SEQUENCE(1,16384))"] {
            let v = calc_one(f);
            assert!(matches!(v, ibis_calc::CellValue::Error(_)), "{f}: {v:?}");
        }
    });
}

/// #494: a damaged regular expression (parentheses or lookaheads 5,000 deep, a pattern whose backtracking explodes) is #VALUE! on the small
/// stack of the web version (PCRE2's nesting and match limits), and a group that calls itself without moving is no match: not an overflow and not
/// a calculation without end.
#[test]
fn a_regular_expression_nested_deep_or_backtracking_without_end_is_an_error() {
    small_stack(|| {
        for formula in [
            "REGEXTEST(\"a\",REPT(\"(\",5000)&\"a\"&REPT(\")\",5000))",
            "REGEXTEST(\"a\",REPT(\"(?=\",5000)&\"a\"&REPT(\")\",5000))",
            "REGEXTEST(\"b\",\"(?R)?a\")",
            // No literal that must be in the text (PCRE2 looks for one first and fails at once): the search runs to the match limit.
            "REGEXTEST(REPT(\"a\",40)&\"b\",\"^(?>x)?(a|aa)*$\")",
            "XMATCH(\"^(?R)?a\",{\"b\"},3)",
        ] {
            let got = calc_one(formula);
            // A recursion that does not move is no match (Excel: FALSE, and XMATCH #N/A; measured), not an error.
            if formula.starts_with("REGEXTEST(\"b\"") {
                assert_eq!(got, ibis_calc::CellValue::Bool(false), "{formula}");
            } else if formula.starts_with("XMATCH") {
                assert_eq!(got, ibis_calc::CellValue::Error(ibis_calc::CellError::NA), "{formula}");
            } else {
                assert_eq!(got, ibis_calc::CellValue::Error(ibis_calc::CellError::Value), "{formula}");
            }
        }
        let ok = calc_one("REGEXTEST(\"a\",REPT(\"(\",200)&\"a\"&REPT(\")\",200))");
        assert_eq!(ok, ibis_calc::CellValue::Bool(true));
    });
}
