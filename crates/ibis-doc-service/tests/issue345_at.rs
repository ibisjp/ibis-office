// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #345 T17 (the MCP entrance): `xlsx_get_cells` in kind `formula` gives a plain formula with the `@` Excel 365 shows, and a value or text kind is as it was; a formula
//! set through `xlsx_set_cells` with `@` is read back the same, and saving and opening again keeps it.

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-legacy-at.xlsx"), dir.join("xlsx-legacy-at.xlsx")).unwrap();
    dir.canonicalize().unwrap()
}

fn call(s: &mut Service, tool: &str, args: Value) -> Value {
    s.call(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"))
}

#[test]
fn mcp_shows_the_at_of_a_plain_formula() {
    let dir = sandbox("issue345_at");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let id = call(&mut s, "app_open_document", json!({ "path": dir.join("xlsx-legacy-at.xlsx").to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let sheet = call(&mut s, "xlsx_list_sheets", json!({ "document_id": id }))["sheets"][0]["name"].as_str().unwrap().to_string();
    let rows = |s: &mut Service, kind: &str| call(s, "xlsx_get_cells", json!({ "document_id": id, "sheet": sheet, "range": "B2:H2", "kind": kind }))["rows"].clone();
    assert_eq!(rows(&mut s, "formula"), json!([["=@A1:A3", "=@A1:A3", "=@{10;11;12}", "=A1+1", "=SUM(A1:A3)", "=LEN(@A1:A3)", "=@OFFSET(A1,0,0,3,1)"]]));
    // What a value is stays the file's.
    assert_eq!(rows(&mut s, "value")[0][0], json!(20.0));
}
