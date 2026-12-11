// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350, the undo history over MCP (design: `tasks/doc/test-design/issue-350-undo.md`): edits of about 1 MB each to three times the history's budget. T06: undo with a
//! count stops where the history was let go; T22: the states of the results follow the steps that went (an undo comes back to the state the call of that step said); T29: an
//! `expected_revision` of a state that went is refused; T37: the result says when old steps went (`undo_steps_dropped`); U6: the document is unsaved at the oldest step kept.

use std::path::{Path, PathBuf};

use ibis_doc_model::command::UNDO_HISTORY_BYTES;
use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

#[test]
fn issue350_mcp_states_follow_eviction() {
    let dir = sandbox("issue350_undo", &["xlsx-sales.xlsx"]);
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let mut call = |tool: &str, args: Value| s.call(tool, &args);
    let x = call("app_open_document", json!({ "path": dir.join("xlsx-sales.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let sheet = call("xlsx_list_sheets", json!({ "document_id": x })).unwrap()["sheets"][0]["name"].as_str().unwrap().to_string();
    let first_state = call("xlsx_list_sheets", json!({ "document_id": x })).unwrap()["state"].as_str().unwrap().to_string();
    // 100 cells of 10 KB: a step of about 1 MB (the cells before, put back by the undo, are the cells of the edit before).
    let n = 3 * UNDO_HISTORY_BYTES / (1 << 20);
    let mut states = vec![first_state.clone()];
    let mut dropped = 0;
    for i in 0..n {
        let text = format!("{i}:{}", "c".repeat(10_000));
        let values: Vec<Vec<String>> = (0..100).map(|_| vec![text.clone()]).collect();
        let result = call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "AA1:AA100", "values": values })).unwrap();
        states.push(result["state"].as_str().unwrap().to_string());
        dropped += result.get("undo_steps_dropped").and_then(Value::as_u64).unwrap_or(0);
    }
    assert!(dropped > 0, "T37: the results said that old steps went");
    // T29: the first state went: an edit that expects it is refused; the state now is taken.
    let refused = call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "AB1", "values": "x", "expected_revision": first_state }));
    assert_eq!(refused.unwrap_err().code, "revision_mismatch", "T29: a state that went is not the document's");
    // T06, T22: undo as far as it goes, one step at a time: each comes back to the state the call of that step said.
    let mut k = 0;
    loop {
        let result = call("app_undo_document", json!({ "document_id": x, "count": 1 })).unwrap();
        if result.get("undone").and_then(Value::as_u64) == Some(0) {
            break;
        }
        k += 1;
        assert_eq!(result["state"].as_str().unwrap(), states[states.len() - 1 - k], "T22: undo {k} is at the state of step {}", states.len() - 1 - k);
        if result["can_undo"] == json!(false) {
            break;
        }
    }
    assert!(k > 0 && k < n / 2, "T06: only the steps kept undo ({k} of {n}); the count stops there");
    let last = call("app_undo_document", json!({ "document_id": x, "count": 1000 })).unwrap();
    assert_eq!((last["undone"].clone(), last["can_undo"].clone()), (json!(0), json!(false)), "T06: a count of 1000 does not go past the steps kept");
    assert_eq!(last["dirty"], json!(true), "U6: the opened state went: the document is unsaved");
}
