// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0475 through the MCP tools: a name defined without a `$` is the same cells wherever it is used (no cell is selected here to see it from), and one a file has goes with the cell.
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

struct T {
    s: Service,
    x: String,
}

impl T {
    /// `test/fixtures/k0475/rules.xlsx` (Above: the cell above; C6 = Above+1, C7 and C8 too), copied for `test`.
    fn new(test: &str) -> Self {
        let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::copy(root.join("test/fixtures/k0475/rules.xlsx"), dir.join("a.xlsx")).unwrap();
        let mut t = Self { s: Service::new(&[dir.clone()], false, Limits::default()), x: String::new() };
        t.x = t.call("app_open_document", json!({ "path": dir.join("a.xlsx").to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
        t
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        if !self.x.is_empty() {
            args["document_id"] = json!(self.x);
        }
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {} {}", e.code, e.message))
    }

    fn values(&mut self, range: &str) -> Value {
        self.call("xlsx_get_cells", json!({ "sheet": "Sheet1", "range": range }))["rows"].clone()
    }

    fn refers_to(&mut self, name: &str) -> String {
        let names = self.call("xlsx_list_names", json!({}));
        names["names"].as_array().unwrap().iter().find(|n| n["name"] == name).unwrap()["refers_to"].as_str().unwrap().to_string()
    }
}

#[test]
fn k0475_a_name_added_without_dollars_is_the_same_cells() {
    let mut t = T::new("k0475-add");
    t.call("xlsx_add_name", json!({ "name": "One", "refers_to": "=Sheet1!B3" }));
    t.call("xlsx_add_name", json!({ "name": "Sum", "refers_to": "=SUM(Sheet1!A2:C$2)" }));
    assert_eq!((t.refers_to("One"), t.refers_to("Sum")), ("=Sheet1!$B$3".to_string(), "=SUM(Sheet1!$A$2:$C$2)".to_string()));
    t.call("xlsx_set_cells", json!({ "sheet": "Sheet1", "range": "A10:B11", "values": [["=One", "=Sum"], ["=One", "=Sum"]] }));
    // B3, and A2 + B2 + C2.
    let numbers: Vec<Vec<f64>> = t.values("A10:B11").as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()).collect();
    assert_eq!(numbers, [[30.0, 32.0], [30.0, 32.0]]);
    assert_eq!(t.refers_to("Above"), "=Sheet1!A1048576", "the file's own stays");
}

/// The cell above stays the cell above when a row is put in or taken out anywhere. (`A1048576` was pushed off the sheet and became `#REF!`.)
#[test]
fn k0475_rows_put_in_and_taken_out_keep_the_cell_above() {
    for (tool, args, moved) in [
        ("xlsx_insert_rows", json!({ "sheet": "Sheet1", "at": 2, "count": 1 }), "C7:C9"),
        ("xlsx_delete_rows", json!({ "sheet": "Sheet1", "at": 2, "count": 1 }), "C5:C7"),
    ] {
        let mut t = T::new(&format!("k0475-{tool}"));
        t.call("xlsx_calculate_workbook", json!({}));
        let before = t.values("C6:C8");
        t.call(tool, args);
        assert_eq!(t.refers_to("Above"), "=Sheet1!A1048576", "{tool}");
        t.call("xlsx_calculate_workbook", json!({}));
        assert_eq!(t.values(moved), before, "{tool}");
    }
}
