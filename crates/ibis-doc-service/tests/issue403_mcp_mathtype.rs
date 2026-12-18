// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #403 (T16 MCP `docx_get_text`): MathType OLE equations return the same
//! mathematical text via MCP `docx_get_text` as native OMML equations (`thesis-euler-pandoc.docx`).

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use serde_json::json;

#[test]
fn issue403_mcp_docx_get_text_matches_omml() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402");
    if !dir.join("thesis-euler.docx").exists() || !dir.join("thesis-euler-pandoc.docx").exists() {
        eprintln!("skipped: test/github-issue/402/ fixtures not present");
        return;
    }
    let root = dir.canonicalize().unwrap();
    let mut service = Service::new(&[root.clone()], true, Limits::default());

    let mt_id = service
        .call("app_open_document", &json!({ "path": root.join("thesis-euler.docx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let pd_id = service
        .call("app_open_document", &json!({ "path": root.join("thesis-euler-pandoc.docx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();

    let mt_text = service
        .call("docx_get_text", &json!({ "document_id": mt_id }))
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string();
    let pd_text = service
        .call("docx_get_text", &json!({ "document_id": pd_id }))
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string();

    for token in ["π", "θ", "cos", "sin"] {
        assert!(mt_text.contains(token), "MathType docx_get_text missing `{token}`:\n{mt_text}");
        assert!(pd_text.contains(token), "OMML docx_get_text missing `{token}`:\n{pd_text}");
    }
}
