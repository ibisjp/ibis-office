// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0443: a formula in a row that Remove Duplicates moves up keeps its references to another sheet, and what names no sheet moves with the row; the formulas elsewhere keep their text. Design:
//! tasks/doc/test-design/K0443.md. The answers are Excel's (`test/fixtures/k0443/excel.tsv`, made by `excel.ps1` there from the book `k0443.xlsx`). 45 forms of reference, in rows that go
//! up by none, one, two and three.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

/// The sheet the measurements write as `P`.
const PRICE: &str = "単価"; // i18n-ok (test data: a sheet's name that is not ASCII)
/// The columns of the data: the key, a number, and the forms.
const COLUMNS: u32 = 47;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0443").join(name)
}

/// (sheet, row, column) from 1: the formula (as shown when it is none) and the text.
type Cells = BTreeMap<(String, u32, u32), (String, String)>;

fn excel(case: &str, when: &str) -> Cells {
    let text = std::fs::read_to_string(fixture("excel.tsv")).unwrap();
    let mut out = Cells::new();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = l.split('\t').collect();
        assert_eq!(f.len(), 7, "{l}");
        if (f[0], f[1]) == (case, when) {
            let formula = f[5].replace("P!", &format!("{PRICE}!")).replace("'P:", &format!("'{PRICE}:"));
            out.insert((f[2].into(), f[3].parse().unwrap(), f[4].parse().unwrap()), (formula, f[6].into()));
        }
    }
    assert_eq!(out.len(), 10 * COLUMNS as usize + 26, "{case} {when}");
    out
}

struct T {
    s: Service,
    dir: PathBuf,
    d: Value,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(fixture("k0443.xlsx"), dir.join("in.xlsx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut t = Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, d: Value::Null };
        t.open("in.xlsx");
        assert_eq!(differences(&t.cells(), &excel("header", "before")), [""; 0], "setup: the book as Excel has it");
        t
    }

    fn open(&mut self, name: &str) {
        self.d = self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].clone();
        self.call("xlsx_calculate_workbook", json!({}));
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = self.d.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    /// (`=@OFFSET(…)` is what the formula bar shows; the measurement read `Range.Formula`, which has no `@`.)
    fn block(&mut self, out: &mut Cells, sheet: &str, range: &str, first: u32) {
        let mut read = |kind: &str| self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": range, "kind": kind }))["rows"].clone();
        let (formulas, texts) = (read("formula"), read("text"));
        let word = |v: &Value| match v {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            v => v.to_string().trim_end_matches(".0").to_string(),
        };
        for (r, (f, t)) in formulas.as_array().unwrap().iter().zip(texts.as_array().unwrap()).enumerate() {
            for (c, (f, t)) in f.as_array().unwrap().iter().zip(t.as_array().unwrap()).enumerate() {
                out.insert((sheet.into(), first + r as u32, c as u32 + 1), (word(f).replace("=@", "="), word(t)));
            }
        }
    }

    /// The cells that were measured, as they are now.
    fn cells(&mut self) -> Cells {
        let mut out = Cells::new();
        self.block(&mut out, "T", "A1:AU10", 1);
        self.block(&mut out, "T", "A41:A53", 41);
        self.block(&mut out, "Z", "A1:A13", 1);
        out
    }

    fn remove(&mut self, range: &str, header: bool) {
        let r = self.call("xlsx_remove_duplicates", json!({ "sheet": "T", "range": range, "columns": ["A"], "has_header": header }));
        assert_eq!(r["removed"], json!(3), "{r}");
    }
}

/// Each cell whose text, or whose formula where Excel has one (or has nothing), is not Excel's.
fn differences(now: &Cells, want: &Cells) -> Vec<String> {
    want.iter()
        .filter_map(|(at, (formula, text))| {
            let (f, t) = now.get(at).unwrap_or_else(|| panic!("{at:?} was not read"));
            let compared = formula.starts_with('=') || formula.is_empty();
            ((compared && f != formula) || t != text).then(|| format!("{}!R{}C{}: {f} ({t}), Excel {formula} ({text})", at.0, at.1, at.2))
        })
        .collect()
}

#[track_caller]
fn same(now: &Cells, want: &Cells, what: &str) {
    let wrong = differences(now, want);
    assert!(wrong.is_empty(), "{what}: {} cells differ\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn k0443_t01_every_form_of_reference_in_the_rows_that_move_up() {
    let mut t = T::new("k0443-t01");
    t.remove("A1:AU10", true);
    same(&t.cells(), &excel("header", "after"), "with a heading row");
}

#[test]
fn k0443_t02_a_range_without_a_heading_row() {
    let mut t = T::new("k0443-t02");
    t.remove("A2:AU10", false);
    same(&t.cells(), &excel("noheader", "after"), "without a heading row");
}

/// Columns A to L only: the formulas right of them stay in their rows, as they were written.
#[test]
fn k0443_t03_a_part_of_the_columns() {
    let mut t = T::new("k0443-t03");
    t.remove("A1:L10", true);
    same(&t.cells(), &excel("part", "after"), "columns A to L");
}

/// The same sheet outside the range, another sheet and a name keep their text, and give what is in the place now. (So before the fix too: this must not change with it.)
#[test]
fn k0443_t04_formulas_outside_the_range_keep_their_text() {
    let mut t = T::new("k0443-t04");
    t.remove("A1:AU10", true);
    let outside = |c: Cells| c.into_iter().filter(|((sheet, row, _), _)| sheet == "Z" || *row > 10).collect::<Cells>();
    let want = outside(excel("header", "after"));
    assert_eq!(want.len(), 26);
    same(&t.cells(), &want, "outside the range");
    let names = t.call("xlsx_list_names", json!({}));
    let refers = |n: &str| names["names"].as_array().unwrap().iter().find(|v| v["name"] == n).unwrap()["refers_to"].as_str().unwrap().to_string();
    assert_eq!((refers("OneCell"), refers("InRange")), (format!("={PRICE}!$B$5"), "=T!$B$7".to_string()));
}

#[test]
fn k0443_t05_undone_every_cell_is_as_it_was() {
    let mut t = T::new("k0443-t05");
    let before = t.cells();
    t.remove("A1:AU10", true);
    let after = t.cells();
    assert_ne!(before, after);
    t.call("app_undo_document", json!({}));
    assert_eq!(t.cells(), before, "undone");
    t.call("app_redo_document", json!({}));
    assert_eq!(t.cells(), after, "done again");
}

#[test]
fn k0443_t06_saved_and_opened_again() {
    let mut t = T::new("k0443-t06");
    t.remove("A1:AU10", true);
    let to = t.dir.join("out.xlsx").to_string_lossy().into_owned();
    t.call("app_save_document", json!({ "path": to }));
    t.call("app_close_document", json!({ "discard": true }));
    t.open("out.xlsx");
    same(&t.cells(), &excel("header", "reopened"), "opened again");
}

/// A relative reference that goes over the top of the sheet is `#REF!`; one with a sheet's name does not move, so it stays (measured: row 7 goes to row 5).
#[test]
fn k0443_t07_at_the_top_of_the_sheet() {
    let mut t = T::new("k0443-t07");
    t.call("xlsx_add_sheet", json!({ "name": "E" }));
    t.call("xlsx_set_cells", json!({ "sheet": "E", "range": "A1:A9", "values": [["key"], ["a"], ["b"], ["a"], ["c"], ["b"], ["d"], ["a"], ["e"]] }));
    t.call("xlsx_set_cells", json!({ "sheet": "E", "range": "B7:E7", "values": [["=CB1", "=CB2", format!("={PRICE}!CB1"), "=E!CB1"]] }));
    t.call("xlsx_remove_duplicates", json!({ "sheet": "E", "range": "A1:E9", "columns": ["A"], "has_header": true }));
    let row = t.call("xlsx_get_cells", json!({ "sheet": "E", "range": "A5:E5", "kind": "formula" }))["rows"][0].clone();
    assert_eq!(row, json!(["d", "=#REF!", "=#REF!", format!("={PRICE}!CB1"), "=E!CB1"]));
}
