// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #347 T19d (the MCP entrance): `app_open_document` of a protected file says `needs_password` in words, not a broken file; given the password it opens; a wrong one is refused.

use ibis_doc_service::{Limits, Service};
use serde_json::json;
use std::path::Path;

#[test]
fn mcp_open_of_a_protected_file_asks_for_the_password() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/issue347");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["docx-encrypted.docx"] {
        std::fs::copy(root.join(name), dir.join(name)).unwrap();
    }
    let dir = dir.canonicalize().unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let path = |name: &str| dir.join(name).to_string_lossy().to_string();
    let error = s.call("app_open_document", &json!({ "path": path("docx-encrypted.docx") })).unwrap_err();
    assert_eq!(error.code.to_string(), "needs_password");
    let wrong = s.call("app_open_document", &json!({ "path": path("docx-encrypted.docx"), "password": "ibis124" }));
    assert_eq!(wrong.unwrap_err().code.to_string(), "wrong_password");
    let ok = s.call("app_open_document", &json!({ "path": path("docx-encrypted.docx"), "password": "ibis123" })).expect("opens with the password");
    assert!(ok["document_id"].is_string());
}
