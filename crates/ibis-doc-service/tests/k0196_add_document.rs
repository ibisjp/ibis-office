// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0196 (design `tasks/doc/test-design/K0196.md`; the numbers are that document's): `app_add_document` makes a new document of a kind, as the service (the MCP server) runs it: the AI Assistant
//! and the MCP server share the tool (K0194).
//! - N0: the tool is in the catalog, with `kind` one of docx, xlsx, pptx, vsdx;
//! - N1: each of docx, xlsx, pptx is made (no path, the kind's info), written in, saved and opened again with what was written; vsdx is made and saved as a drawing;
//! - N2: another kind is refused, and nothing is left open.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service, catalog};
use serde_json::{Value, json};

const ADD: &str = "app_add_document";
const WORD: &str = "K0196-UNIQUE-WORD-c41e";

fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn call(s: &mut Service, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn add(s: &mut Service, kind: &str) -> String {
    let made = call(s, ADD, json!({ "kind": kind }));
    made["document_id"].as_str().unwrap_or_else(|| panic!("{kind}: a document_id: {made}")).to_string()
}

fn save_and_open(s: &mut Service, dir: &Path, id: &str, name: &str) -> String {
    let path = dir.join(name);
    call(s, "app_save_document", json!({ "document_id": id, "path": path.to_string_lossy() }));
    let opened = call(s, "app_open_document", json!({ "path": path.to_string_lossy() }));
    opened["document_id"].as_str().unwrap().to_string()
}

/// N0 (R1, R5): `app_add_document` is in the catalog; its `kind` is required and is exactly docx, xlsx, pptx, vsdx.
#[test]
fn k0196_n0_the_tool_is_in_the_catalog() {
    let tool = catalog().iter().find(|t| t.name == ADD).expect("app_add_document is in the catalog");
    let schema = (tool.schema)();
    assert!(schema["required"].as_array().is_some_and(|r| r.iter().any(|k| k == "kind")), "{schema}");
    let mut kinds: Vec<String> = schema["properties"]["kind"]["enum"].as_array().expect("kind is a choice").iter().filter_map(|k| k.as_str().map(str::to_string)).collect();
    kinds.sort();
    assert_eq!(kinds, ["docx", "pptx", "vsdx", "xlsx"]);
}

/// N1 (R1, R4): docx, xlsx, pptx are made: the info says the kind, no changes to save yet and no file; the word is written (a paragraph, a cell, a slide's shape text), saved, and the file opened
/// again has it. vsdx is made, its info says vsdx, and the saved file is a drawing (a zip with `visio/document.xml`).
#[test]
fn k0196_n1_each_kind_is_made_written_and_saved() {
    let dir = sandbox("k0196_n1");
    // The test makes four documents, then makes, saves and opens again three more: more than the default eight open at once.
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits { max_documents: 16, ..Limits::default() });
    for kind in ["docx", "xlsx", "pptx", "vsdx"] {
        let id = add(&mut s, kind);
        let info = call(&mut s, "app_get_document_info", json!({ "document_id": id }));
        assert_eq!(info["kind"], kind, "{info}");
        assert!(info["path"].as_str().is_none_or(str::is_empty), "{kind}: no file yet: {info}");
    }
    // docx: a paragraph.
    let id = add(&mut s, "docx");
    call(&mut s, "docx_insert_paragraph", json!({ "document_id": id, "paragraph": 0, "position": "before", "text": WORD }));
    let again = save_and_open(&mut s, &dir, &id, "new.docx");
    assert!(call(&mut s, "docx_get_text", json!({ "document_id": again })).to_string().contains(WORD), "the saved docx keeps the word");
    // xlsx: A1 of the first sheet.
    let id = add(&mut s, "xlsx");
    let sheets = call(&mut s, "xlsx_list_sheets", json!({ "document_id": id }));
    let sheet = sheets["sheets"][0]["name"].as_str().expect("a sheet").to_string();
    call(&mut s, "xlsx_set_cells", json!({ "document_id": id, "sheet": sheet, "range": "A1", "values": WORD }));
    let again = save_and_open(&mut s, &dir, &id, "new.xlsx");
    assert!(call(&mut s, "xlsx_get_cells", json!({ "document_id": again, "sheet": sheet, "range": "A1" })).to_string().contains(WORD), "the saved xlsx keeps the word");
    // pptx: a slide (made if there is none) and a shape with the word.
    let id = add(&mut s, "pptx");
    if call(&mut s, "pptx_list_slides", json!({ "document_id": id }))["slides"].as_array().is_none_or(Vec::is_empty) {
        call(&mut s, "pptx_add_slide", json!({ "document_id": id }));
    }
    call(&mut s, "pptx_insert_shape", json!({ "document_id": id, "slide": 1, "kind": "rect", "frame": { "x": 40, "y": 40, "width": 200, "height": 60 }, "text": WORD }));
    let again = save_and_open(&mut s, &dir, &id, "new.pptx");
    assert!(call(&mut s, "pptx_get_slide", json!({ "document_id": again, "slide": 1 })).to_string().contains(WORD), "the saved pptx keeps the word");
    // vsdx: saved as a drawing.
    let id = add(&mut s, "vsdx");
    let path = dir.join("new.vsdx");
    call(&mut s, "app_save_document", json!({ "document_id": id, "path": path.to_string_lossy() }));
    let bytes = std::fs::read(&path).expect("the drawing is written");
    assert!(bytes.starts_with(b"PK") && bytes.windows(18).any(|w| w == b"visio/document.xml"), "a vsdx package");
}

/// N3 (R5): the tool makes a document, so a read-only server does not list it and does not run it (it is not a read).
#[test]
fn k0196_n3_a_read_only_server_has_not_the_tool() {
    let mut s = Service::new(&[], true, Limits::default());
    assert!(!s.tools().iter().any(|t| t.name == ADD), "not listed when read-only");
    assert!(catalog().iter().any(|t| t.name == ADD), "setup: it is in the catalog");
    assert!(s.call(ADD, &json!({ "kind": "docx" })).is_err(), "not run when read-only");
    let writing = Service::new(&[], false, Limits::default());
    assert!(writing.tools().iter().any(|t| t.name == ADD), "listed when the server may write");
}

/// N2 (R5): a kind that is not one of the four (pdf, doc, nothing) is an error, and no document is left open by it. It means something only where the tool is: N0's premise is checked first, and the
/// refusal is the tool's (about `kind`), not "no such tool".
#[test]
fn k0196_n2_another_kind_is_refused() {
    assert!(catalog().iter().any(|t| t.name == ADD), "setup: the tool is in the catalog (N0)");
    let dir = sandbox("k0196_n2");
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let count = |s: &mut Service| call(s, "app_list_documents", json!({})).to_string().matches("document_id").count();
    let before = count(&mut s);
    for args in [json!({ "kind": "pdf" }), json!({ "kind": "doc" }), json!({})] {
        let error = s.call(ADD, &args).expect_err(&format!("{args} is refused"));
        assert!(!error.message.contains("no tool"), "{args}: refused by the tool, not for lack of it: {}", error.message);
        assert!(error.message.contains("kind"), "{args}: the refusal names `kind`: {}", error.message);
    }
    assert_eq!(count(&mut s), before, "nothing was left open");
}
