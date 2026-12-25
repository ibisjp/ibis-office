// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #460 T09 (design: `tasks/doc/test-design/issue-460.md`): a program opens a file set to "Always open read-only" without a
//! question, as Excel's and Word's object models do (measured 2026-12-19: `Workbooks.Open` and `Documents.Open` give `ReadOnly = True`
//! without asking; `IgnoreReadOnlyRecommended` gives an editable book). So `app_open_document` says so in its result
//! (`read_only_recommended`, `read_only`), `app_save_document` does not write the file itself (code `read_only`, as a read-only file),
//! a copy under another name is written and keeps the setting, and `ignore_read_only_recommended: true` opens it to be saved in place.
//! The names of the new result fields and argument are the design's proposal (docs/rule/commandNamingRule.md: the commander decides).
//! Ignored until #460 is implemented (written without a build).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn sandbox(name: &str) -> Option<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue460");
    if !src.exists() {
        return None; // the company's own test files are not in the public repository (GitHub issue #348)
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["ro.xlsx", "ro.docx", "ro.pptx", "plain.xlsx", "plain.docx", "plain.pptx"] {
        std::fs::copy(src.join(f), dir.join(f)).unwrap();
    }
    Some(dir.canonicalize().unwrap())
}

fn setting_in(path: &Path) -> bool {
    let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).unwrap()).unwrap();
    let read = |n: &str| package.read(n).ok().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    match path.extension().and_then(|e| e.to_str()).unwrap_or_default() {
        "xlsx" => read("xl/workbook.xml").contains("readOnlyRecommended=\"1\""),
        "docx" => read("word/settings.xml").contains("w:recommended=\"1\""),
        _ => read("ppt/presProps.xml").contains("{1BD7E111-0CB8-44D6-8891-C1BB2F81B7CC}"),
    }
}

#[test]
fn issue460_t09_a_program_opens_read_only_without_a_question() {
    let Some(dir) = sandbox("issue460_t09") else { return };
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    for name in ["ro.xlsx", "ro.docx", "ro.pptx"] {
        let path = dir.join(name);
        let before = std::fs::read(&path).unwrap();
        let opened = s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(opened["read_only_recommended"], json!(true), "{name}: the result says the file asks to be opened read-only: {opened}");
        assert_eq!(opened["read_only"], json!(true), "{name}: opened read-only, as Excel's and Word's Open do: {opened}");
        let id = opened["document_id"].as_str().unwrap().to_string();
        // Saved in place: refused, as a read-only file is (the file is not written).
        let err = s.call("app_save_document", &json!({ "document_id": &id })).expect_err("not saved in place");
        assert_eq!(err.code, "read_only", "{name}: {err}");
        let err = s.call("app_save_document", &json!({ "document_id": &id, "path": path.to_string_lossy(), "overwrite": true })).expect_err("not over its own path either");
        assert_eq!(err.code, "read_only", "{name}: {err}");
        assert_eq!(std::fs::read(&path).unwrap(), before, "{name}: the file is as it was");
        // A copy under another name is written and keeps the setting (Excel's SaveAs keeps it).
        let copy = dir.join(format!("copy-{name}"));
        s.call("app_save_document", &json!({ "document_id": &id, "path": copy.to_string_lossy() })).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(setting_in(&copy), "{name}: the copy keeps the setting");
        s.call("app_close_document", &json!({ "document_id": &id, "discard": true })).unwrap();
        // ignore_read_only_recommended: opened to be saved in place (Excel's IgnoreReadOnlyRecommended), and the setting stays.
        let opened = s.call("app_open_document", &json!({ "path": path.to_string_lossy(), "ignore_read_only_recommended": true })).unwrap();
        assert_eq!(opened["read_only"], json!(false), "{name}: {opened}");
        let id = opened["document_id"].as_str().unwrap().to_string();
        s.call("app_save_document", &json!({ "document_id": &id, "overwrite": true })).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(setting_in(&path), "{name}: saved in place, the setting stays");
        s.call("app_close_document", &json!({ "document_id": &id, "discard": true })).unwrap();
    }
    // A file without the setting: nothing changes.
    for name in ["plain.xlsx", "plain.docx", "plain.pptx"] {
        let path = dir.join(name);
        let opened = s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap();
        assert_ne!(opened["read_only_recommended"], json!(true), "{name}: {opened}");
        assert_ne!(opened["read_only"], json!(true), "{name}: {opened}");
    }
}
