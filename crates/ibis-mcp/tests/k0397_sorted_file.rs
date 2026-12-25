// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0397 through the service: a plain range, rows with merged cells and a table with headings are sorted and saved, and the file has them in the new order.
//! The file (`target/mcp-tests/k0397/sorted.xlsx`) is the one opened in Excel with `scripts/corpus/excel_open_check_win.ps1`.
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn k0397_what_is_sorted_is_saved_by_the_service() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/mcp-tests/k0397");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ibisOffice-mcp")).arg("--allow-dir").arg(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut id = 0u64;
    let mut call = |name: &str, arguments: Value| -> Value {
        id += 1;
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })).unwrap();
        let mut line = String::new();
        assert!(stdout.read_line(&mut line).unwrap() > 0, "{name}: the service answered");
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert!(answer["result"].is_object() && answer["result"]["isError"] != true, "{name}: {answer}");
        answer["result"]["structuredContent"].clone()
    };
    let (path, saved) = (dir.join("book.xlsx"), dir.join("sorted.xlsx"));
    std::fs::copy(root.join("test/fixtures/k0400-hidden/hidden.xlsx"), &path).unwrap();
    let doc = call("app_open_document", json!({ "path": path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let ascending = json!([{ "column": "B", "order": "ascending" }]);
    for sheet in ["Simple", "Merged", "Table"] {
        call("xlsx_add_sheet", json!({ "document_id": doc, "name": sheet }));
    }
    let rows = json!([["Name", "Count", "Twice"], ["pear", 30, "=B2*2"], ["apple", 10, "=B3*2"], ["fig", 20, "=B4*2"]]);
    for sheet in ["Simple", "Table"] {
        call("xlsx_set_cells", json!({ "document_id": doc, "sheet": sheet, "range": "A1:C4", "values": rows }));
    }
    call("xlsx_set_table", json!({ "document_id": doc, "sheet": "Table", "range": "A1:C4", "name": "Fruit" }));
    // Each row's first two cells are one: only those are sorted (as in Excel, a range with another size of cells is refused).
    call("xlsx_set_cells", json!({ "document_id": doc, "sheet": "Merged", "range": "A1:C3", "values": [[30, "", "=A1*2"], [10, "", "=A2*2"], [20, "", "=A3*2"]] }));
    for row in 1..=3 {
        call("xlsx_merge_cells", json!({ "document_id": doc, "sheet": "Merged", "range": format!("A{row}:B{row}") }));
    }
    for sheet in ["Simple", "Table"] {
        call("xlsx_sort_range", json!({ "document_id": doc, "sheet": sheet, "range": "A1:C4", "keys": ascending, "has_header": true }));
    }
    call("xlsx_sort_range", json!({ "document_id": doc, "sheet": "Merged", "range": "A1:B3", "keys": [{ "column": "A", "order": "ascending" }] }));
    call("app_save_document", json!({ "document_id": doc, "path": saved.to_string_lossy() }));
    call("app_close_document", json!({ "document_id": doc, "discard": true }));
    // What the file has, read again.
    let doc = call("app_open_document", json!({ "path": saved.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    for (sheet, range, twice) in [("Simple", "C2:C4", "C2"), ("Table", "C2:C4", "C2"), ("Merged", "C1:C3", "C1")] {
        let values = call("xlsx_get_cells", json!({ "document_id": doc, "sheet": sheet, "range": range })).to_string();
        let at: Vec<Option<usize>> = ["20", "40", "60"].iter().map(|v| values.find(v)).collect();
        assert!(at[0].is_some() && at[0] < at[1] && at[1] < at[2], "{sheet}: {values}");
        let formula = call("xlsx_get_cells", json!({ "document_id": doc, "sheet": sheet, "range": twice, "kind": "formula" })).to_string();
        assert!(formula.contains(if sheet == "Merged" { "A1*2" } else { "B2*2" }), "{sheet}: {formula}");
    }
    drop(stdin);
    let _ = child.wait();
}
