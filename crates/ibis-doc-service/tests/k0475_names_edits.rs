// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475, the test design (`tasks/doc/test-design/K0475.md`): what rows and columns put in and taken out do to names without a `$`, arrays, and .xls, as Excel does them.
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

struct T {
    s: Service,
    x: String,
    dir: PathBuf,
}

impl T {
    /// `file` of `test/fixtures/k0475`, copied for `test`.
    fn new(test: &str, file: &str) -> Self {
        let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::copy(root.join("test/fixtures/k0475").join(file), dir.join(file)).unwrap();
        let mut t = Self { s: Service::new(&[dir.clone()], false, Limits::default()), x: String::new(), dir };
        t.open(file);
        t
    }

    fn open(&mut self, file: &str) {
        self.x.clear();
        let path = self.dir.join(file).to_string_lossy().to_string();
        self.x = self.call("app_open_document", json!({ "path": path }))["document_id"].as_str().unwrap().to_string();
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        if !self.x.is_empty() {
            args["document_id"] = json!(self.x);
        }
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {} {}", e.code, e.message))
    }

    /// The cell's value: a number, or a text (an error too).
    fn value(&mut self, cell: &str) -> Value {
        self.call("xlsx_get_cells", json!({ "sheet": "Sheet1", "range": cell }))["rows"][0][0].clone()
    }

    fn refers_to(&mut self, name: &str) -> String {
        let names = self.call("xlsx_list_names", json!({}));
        names["names"].as_array().unwrap().iter().find(|n| n["name"] == name).unwrap()["refers_to"].as_str().unwrap().to_string()
    }

    fn calculate(&mut self) {
        self.call("xlsx_calculate_workbook", json!({}));
    }
}

/// The number of a cell; `None` for `#REF!`, which the tool gives as `{"error":"Ref"}`.
fn number(v: &Value) -> Option<f64> {
    let n = v.as_f64();
    assert!(n.is_some() || *v == json!({ "error": "Ref" }), "{v}");
    n
}

/// A name used in C5, one edit, and Excel's name and value after it. (`None`: `#REF!`.)
fn edited(test: &str, cases: &[(&str, &str, Value, &str, Option<&str>, Option<f64>)]) {
    let mut wrong = Vec::new();
    for (i, (name, tool, at, cell, refers, value)) in cases.iter().enumerate() {
        let mut t = T::new(&format!("k0475-{test}-{i}"), "names.xlsx");
        t.call("xlsx_set_cells", json!({ "sheet": "Sheet1", "range": "C5", "values": format!("={name}") }));
        t.call(tool, json!({ "sheet": "Sheet1", "at": at, "count": 1 }));
        t.calculate();
        let got = (t.refers_to(name), number(&t.value(cell)));
        let same = match refers {
            Some(r) => got.0 == *r,
            None => got.0.contains("#REF!"),
        };
        if !same || got.1 != *value {
            wrong.push(format!("{name}, {tool} at {at}: {got:?}, Excel {refers:?} {value:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T06: a part without a `$` does not change, and the cell that uses the name keeps its distance; a part with one follows the edit.
#[test]
fn k0475_t06_rows_and_columns_put_in() {
    let (rows, columns) = ("xlsx_insert_rows", "xlsx_insert_columns");
    edited(
        "in",
        &[
            ("Both", rows, json!(2), "C6", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", rows, json!(2), "C6", Some("=Sheet1!$B3"), Some(702.0)),
            ("RowFixed", rows, json!(2), "C6", Some("=Sheet1!B$4"), Some(304.0)),
            ("Fixed", rows, json!(2), "C6", Some("=Sheet1!$B$4"), Some(302.0)),
            ("Both", columns, json!("B"), "D5", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", columns, json!("B"), "D5", Some("=Sheet1!$C3"), Some(702.0)),
            ("RowFixed", columns, json!("B"), "D5", Some("=Sheet1!B$3"), Some(304.0)),
            ("Fixed", columns, json!("B"), "D5", Some("=Sheet1!$C$3"), Some(302.0)),
            // Between the cell and what it sees: the distance stays, so it is another cell.
            ("Both", rows, json!(6), "C5", Some("=Sheet1!B3"), Some(604.0)),
            ("ColumnFixed", rows, json!(6), "C5", Some("=Sheet1!$B3"), Some(602.0)),
            ("RowFixed", rows, json!(6), "C5", Some("=Sheet1!B$3"), Some(304.0)),
            ("Fixed", rows, json!(6), "C5", Some("=Sheet1!$B$3"), Some(302.0)),
        ],
    );
}

/// T07: only a part with a `$` can be taken away with its row or column.
#[test]
fn k0475_t07_rows_and_columns_taken_out() {
    let (rows, columns) = ("xlsx_delete_rows", "xlsx_delete_columns");
    edited(
        "out",
        &[
            ("Both", rows, json!(2), "C4", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", rows, json!(2), "C4", Some("=Sheet1!$B3"), Some(702.0)),
            ("RowFixed", rows, json!(2), "C4", Some("=Sheet1!B$2"), Some(304.0)),
            ("Fixed", rows, json!(2), "C4", Some("=Sheet1!$B$2"), Some(302.0)),
            // The row and the column the names are written with.
            ("Both", rows, json!(3), "C4", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", rows, json!(3), "C4", Some("=Sheet1!$B3"), Some(702.0)),
            ("RowFixed", rows, json!(3), "C4", None, None),
            ("Fixed", rows, json!(3), "C4", None, None),
            ("Both", columns, json!("B"), "B5", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", columns, json!("B"), "B5", None, None),
            ("RowFixed", columns, json!("B"), "B5", Some("=Sheet1!B$3"), Some(304.0)),
            ("Fixed", columns, json!("B"), "B5", None, None),
            ("Both", columns, json!("A"), "B5", Some("=Sheet1!B3"), Some(704.0)),
            ("ColumnFixed", columns, json!("A"), "B5", Some("=Sheet1!$A3"), Some(702.0)),
            ("RowFixed", columns, json!("A"), "B5", Some("=Sheet1!B$3"), Some(304.0)),
            ("Fixed", columns, json!("A"), "B5", Some("=Sheet1!$A$3"), Some(302.0)),
        ],
    );
}

/// T19: an area with a `$` at one end: that end alone follows the edit, and is `#REF!` when its own row or column is taken out (no other cell of the area takes its place); with a `$` at both ends the area shrinks. (`None`: `#REF!`.)
#[test]
fn k0475_t19_an_area_with_a_dollar_at_one_end() {
    let columns: [(&str, Value); 7] = [("in", json!("A")), ("in", json!("C")), ("in", json!("E")), ("out", json!("A")), ("out", json!("B")), ("out", json!("C")), ("out", json!("D"))];
    let rows: [(&str, Value); 7] = [("in", json!(2)), ("in", json!(5)), ("in", json!(10)), ("out", json!(2)), ("out", json!(3)), ("out", json!(5)), ("out", json!(9))];
    let across = [
        ("FirstColumnFixed", [Some("$C3:D9"), Some("$B3:D9"), Some("$B3:D9"), Some("$A3:D9"), None, Some("$B3:D9"), Some("$B3:D9")]),
        ("LastColumnFixed", [Some("B3:$E9"), Some("B3:$E9"), Some("B3:$D9"), Some("B3:$C9"), Some("B3:$C9"), Some("B3:$C9"), None]),
        ("BothColumnsFixed", [Some("$C3:$E9"), Some("$B3:$E9"), Some("$B3:$D9"), Some("$A3:$C9"), Some("$B3:$C9"), Some("$B3:$C9"), Some("$B3:$C9")]),
        ("FirstRowFixed", [Some("B$3:D9"); 7]),
        ("LastRowFixed", [Some("B3:D$9"); 7]),
        ("BothRowsFixed", [Some("B$3:D$9"); 7]),
    ];
    let down = [
        ("FirstRowFixed", [Some("B$4:D9"), Some("B$3:D9"), Some("B$3:D9"), Some("B$2:D9"), None, Some("B$3:D9"), Some("B$3:D9")]),
        ("LastRowFixed", [Some("B3:D$10"), Some("B3:D$10"), Some("B3:D$9"), Some("B3:D$8"), Some("B3:D$8"), Some("B3:D$8"), None]),
        ("BothRowsFixed", [Some("B$4:D$10"), Some("B$3:D$10"), Some("B$3:D$9"), Some("B$2:D$8"), Some("B$3:D$8"), Some("B$3:D$8"), Some("B$3:D$8")]),
        ("FirstColumnFixed", [Some("$B3:D9"); 7]),
        ("LastColumnFixed", [Some("B3:$D9"); 7]),
        ("BothColumnsFixed", [Some("$B3:$D9"); 7]),
    ];
    let mut wrong = Vec::new();
    for (what, edits, names) in [("columns", columns, across), ("rows", rows, down)] {
        for (i, (way, at)) in edits.iter().enumerate() {
            let mut t = T::new(&format!("k0475-area-{what}-{i}"), "names.xlsx");
            let tool = format!("xlsx_{}_{what}", if *way == "in" { "insert" } else { "delete" });
            t.call(&tool, json!({ "sheet": "Sheet1", "at": at, "count": 1 }));
            for (name, wants) in &names {
                let got = t.refers_to(name);
                let same = match wants[i] {
                    Some(want) => got == format!("=Sheet1!{want}"),
                    None => got.contains("#REF!"),
                };
                if !same {
                    wrong.push(format!("{name}, {tool} at {at}: {got}, Excel {:?}", wants[i]));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T08: undo and redo of a row put in bring back the names and the values.
#[test]
fn k0475_t08_undo_of_a_row_put_in() {
    let mut t = T::new("k0475-undo", "names.xlsx");
    let state = |t: &mut T, cell: &str| {
        t.calculate();
        (["Both", "ColumnFixed", "RowFixed", "Fixed"].map(|n| t.refers_to(n)), t.value(cell).as_f64())
    };
    let before = state(&mut t, "C5");
    assert_eq!(before.1, Some(704.0));
    t.call("xlsx_insert_rows", json!({ "sheet": "Sheet1", "at": 2, "count": 1 }));
    t.call("app_undo_document", json!({}));
    assert_eq!((["Both", "ColumnFixed", "RowFixed", "Fixed"].map(|n| t.refers_to(n)), t.value("C5").as_f64()), before, "undone");
    t.call("app_redo_document", json!({}));
    let after = state(&mut t, "C6");
    assert_eq!(after, (["=Sheet1!B3", "=Sheet1!$B3", "=Sheet1!B$4", "=Sheet1!$B$4"].map(String::from), Some(704.0)));
}

/// T09, the first half: an array formula of several cells sees the name from its first cell, in all of them.
#[test]
#[ignore = "K0491 (K0475 T09): calculated again, an array formula of several cells which gives one value keeps it in its first cell only"]
fn k0475_t09_an_array_formula_sees_a_name_from_its_first_cell() {
    let mut t = T::new("k0475-array", "names.xlsx");
    t.calculate();
    assert_eq!(["O5", "P5", "O6", "P6"].map(|c| t.value(c)), ["$P$7"; 4].map(Value::from), "{{...}} of O5:P6");
}

/// T09, the second half: a shared formula sees the name from each cell.
#[test]
fn k0475_t09_a_shared_formula_sees_a_name_from_each_cell() {
    let mut t = T::new("k0475-shared", "names.xlsx");
    t.calculate();
    assert_eq!(["Q5", "Q6", "Q7", "Q8"].map(|c| t.value(c)), ["$R$7", "$R$8", "$R$9", "$R$10"].map(Value::from), "shared by Q5:Q8");
}

/// T10: a .xls made by Excel has the cell above as A65536 (its last row) and the cell to the left as IV1; here, and in the .xlsx it becomes, the sheet is larger.
#[test]
#[ignore = "K0492 (K0475 T10): the names of a .xls keep the edge of the small sheet"]
fn k0475_t10_the_cell_above_of_an_xls() {
    let mut t = T::new("k0475-xls", "names.xls");
    for file in ["names.xls", "names.xlsx"] {
        if file == "names.xlsx" {
            let path = t.dir.join(file).to_string_lossy().to_string();
            t.call("app_save_document", json!({ "path": path }));
            t.open(file);
        }
        t.calculate();
        assert_eq!((t.refers_to("ABOVE"), t.refers_to("BEFORE")), ("=Sheet1!A1048576".to_string(), "=Sheet1!XFD1".to_string()), "{file}");
        // D4 = ABOVE, D5 = BEFORE; the addresses of ABOVE in D1 and of BEFORE in A6.
        assert_eq!([t.value("D4").as_f64(), t.value("D5").as_f64()], [Some(304.0), Some(503.0)], "{file}");
        assert_eq!([t.value("D1"), t.value("A6")], ["$D$1048576", "$XFD$6"].map(Value::from), "{file}");
    }
}
