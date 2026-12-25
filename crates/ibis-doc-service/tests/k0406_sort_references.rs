// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0406: what a sort does to the formulas that point into the sorted range, as `xlsx_sort_range` says it (measured on Excel for Windows): the ones elsewhere (in the sheet, in another
//! sheet, a name) keep their text, the ones in the rows move with the rows.
use ibis_doc_service::{Limits, Service, catalog};
use serde_json::{Value, json};

struct T {
    s: Service,
    x: String,
}

impl T {
    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = json!(self.x);
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {} {}", e.code, e.message))
    }

    fn cells(&mut self, sheet: &str, range: &str, kind: &str) -> Value {
        self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": range, "kind": kind }))["rows"].clone()
    }
}

#[test]
fn k0406_formulas_outside_a_sorted_range_keep_their_text() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets/shown.xlsx").canonicalize().unwrap();
    let mut s = Service::new(&[file.parent().unwrap().to_path_buf()], false, Limits::default());
    let x = s.call("app_open_document", &json!({ "path": file.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let mut t = T { s, x };
    t.call("xlsx_add_sheet", json!({ "name": "S" }));
    t.call("xlsx_set_cells", json!({ "sheet": "S", "range": "A1:C4", "values": [["n", "v", "f"], ["c", 3, "=B2*2"], ["a", 1, "=B3*2"], ["b", 2, "=$B$4*2"]] }));
    t.call("xlsx_set_cells", json!({ "sheet": "S", "range": "F1:F3", "values": [["=B2"], ["=$B$2"], ["=SUM(B2:B3)"]] }));
    t.call("xlsx_set_cells", json!({ "sheet": "Two", "range": "F1:F3", "values": [["=S!B2"], ["=S!$B$2"], ["=SUM(S!B2:B3)"]] }));
    t.call("xlsx_add_name", json!({ "name": "one", "refers_to": "=S!$B$2" }));
    t.call("xlsx_add_name", json!({ "name": "two", "refers_to": "=S!$B$2:$B$3" }));
    assert_eq!(t.cells("S", "F1:F3", "value"), json!([[3.0], [3.0], [4.0]]), "before the sort");

    t.call("xlsx_sort_range", json!({ "sheet": "S", "range": "A1:C4", "keys": [{ "column": "A" }], "has_header": true }));

    assert_eq!(t.cells("S", "A2:B4", "value"), json!([["a", 1.0], ["b", 2.0], ["c", 3.0]]));
    assert_eq!(t.cells("S", "F1:F3", "formula"), json!([["=B2"], ["=$B$2"], ["=SUM(B2:B3)"]]), "the same sheet, outside the range");
    assert_eq!(t.cells("S", "F1:F3", "value"), json!([[1.0], [1.0], [3.0]]), "they give what is in the place now");
    assert_eq!(t.cells("Two", "F1:F3", "formula"), json!([["=S!B2"], ["=S!$B$2"], ["=SUM(S!B2:B3)"]]), "another sheet");
    let names = t.call("xlsx_list_names", json!({}));
    let refers = |n: &str| names["names"].as_array().unwrap().iter().find(|v| v["name"] == n).unwrap()["refers_to"].clone();
    assert_eq!((refers("one"), refers("two")), (json!("=S!$B$2"), json!("=S!$B$2:$B$3")), "names");
    assert_eq!(t.cells("S", "C2:C4", "formula"), json!([["=B2*2"], ["=$B$4*2"], ["=B4*2"]]), "in the rows: the relative references go with the row, the absolute ones stay");
}

#[test]
fn k0406_the_tool_does_not_say_that_the_formulas_follow() {
    let tool = catalog().into_iter().find(|t| t.name == "xlsx_sort_range").expect("the tool");
    assert!(!tool.description.contains("follow") && tool.description.contains("keeps its text"), "{}", tool.description);
}
