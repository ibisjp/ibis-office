// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0173 T24 & T29 (`tasks/doc/test-design/K0173-foreign-format-name-save.md`, D9):
//! - T24: `app_open_document` keeps the original file name (with extension) in `app_list_documents` and `app_get_document_info`.
//! - T29: `app_save_document` without `path`:
//!   - Writable foreign formats (`.odt`, `.xls`) overwrite the original file in its own format.
//!   - Unwritable imported formats (`.hwpx`, `.ppt`) never touch the original file (SHA-256 unchanged), write `<stem>.<own_ext>` in the same folder, and return that new path.
//!   - Read-only formats (`.pdf`) refuse with `read_only`.

use std::path::PathBuf;

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = repo_root().join("target/k0173-mcp-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256_file(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn minimal_hwpx() -> Vec<u8> {
    let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="s" href="section0.xml"/></manifest><spine><itemref idref="s"/></spine></package>"#;
    let section = r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>Hello HWPX</hp:t></hp:run></hp:p></hs:sec>"#;
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [
        ("mimetype", b"application/hwp+zip".as_slice()),
        ("Contents/content.hpf", package.as_bytes()),
        ("Contents/section0.xml", section.as_bytes()),
    ] {
        writer.add(name, Default::default(), bytes).unwrap();
    }
    writer.finish().unwrap()
}

fn minimal_odt() -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    ibis_odf::export_docx_to_odt(&opened.presentation).unwrap()
}

fn minimal_xls() -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    ibis_formats::write_xls(&opened.presentation).unwrap()
}

fn minimal_pdf() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/docx-smartart-word-align.pdf")).unwrap()
}

fn call(service: &mut Service, tool: &str, args: Value) -> Value {
    service.call(tool, &args).unwrap_or_else(|e| panic!("{tool}({args}) failed: {e:?}"))
}

#[test]
fn t24_and_t29_mcp_open_keeps_name_and_default_save_follows_open_policy() {
    let dir = scratch_dir("t24-t29");
    let odt_path = dir.join("memo.odt");
    let xls_path = dir.join("ledger.xls");
    let hwpx_path = dir.join("hancom-sample.hwpx");
    let ppt_path = dir.join("legacy.ppt");
    let pdf_path = dir.join("manual.pdf");

    std::fs::write(&odt_path, minimal_odt()).unwrap();
    std::fs::write(&xls_path, minimal_xls()).unwrap();
    std::fs::write(&hwpx_path, minimal_hwpx()).unwrap();
    std::fs::copy(repo_root().join("test/editing/legacy-compat.ppt"), &ppt_path).unwrap();
    std::fs::write(&pdf_path, minimal_pdf()).unwrap();

    let hwpx_sha_before = sha256_file(&hwpx_path);
    let ppt_sha_before = sha256_file(&ppt_path);

    let mut service = Service::new(&[dir.clone()], false, Limits::default());

    // T24: opening keeps original names in `app_open_document`, `app_get_document_info`, `app_list_documents`.
    let odt_id = call(&mut service, "app_open_document", json!({ "path": odt_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let xls_id = call(&mut service, "app_open_document", json!({ "path": xls_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let hwpx_id = call(&mut service, "app_open_document", json!({ "path": hwpx_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let ppt_id = call(&mut service, "app_open_document", json!({ "path": ppt_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    // PDF is read-only (handled by `app_get_pdf_text`, refused by `app_open_document`).
    let pdf_err = service.call("app_open_document", &json!({ "path": pdf_path.to_string_lossy() })).unwrap_err();
    assert_eq!(pdf_err.code, "unsupported_format", "PDF open must be refused as unsupported_format: {pdf_err:?}");

    let list = call(&mut service, "app_list_documents", json!({}));
    let list_str = list.to_string();
    for expected in ["memo.odt", "ledger.xls", "hancom-sample.hwpx", "legacy.ppt"] {
        assert!(list_str.contains(expected), "T24 app_list_documents missing {expected}: {list_str}");
    }
    for (id, expected) in [(&odt_id, "memo.odt"), (&xls_id, "ledger.xls"), (&hwpx_id, "hancom-sample.hwpx"), (&ppt_id, "legacy.ppt")] {
        let info = call(&mut service, "app_get_document_info", json!({ "document_id": id }));
        assert!(info.to_string().contains(expected), "T24 app_get_document_info missing {expected}: {info}");
    }

    // T29 Overwrite (.odt): edit + save without path overwrites memo.odt as ODF.
    call(&mut service, "docx_insert_text", json!({ "document_id": odt_id, "at": { "paragraph": 0, "offset": 0 }, "text": "K0173-ODT-EDITED" }));
    let saved_odt = call(&mut service, "app_save_document", json!({ "document_id": odt_id }));
    assert_eq!(saved_odt["saved"], true);
    assert!(saved_odt["path"].as_str().unwrap().ends_with("memo.odt"), "saved path: {saved_odt}");
    assert!(ibis_odf::is_odt(&std::fs::read(&odt_path).unwrap()), "memo.odt remains ODF after default save");
    let reopened_odt = call(&mut service, "app_open_document", json!({ "path": odt_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let odt_text = call(&mut service, "docx_get_text", json!({ "document_id": reopened_odt }));
    assert!(odt_text.to_string().contains("K0173-ODT-EDITED"), "edited text persisted in memo.odt: {odt_text}");

    // T29 Overwrite (.xls): edit + save without path overwrites ledger.xls as BIFF8 (CFB).
    call(&mut service, "xlsx_set_cells", json!({ "document_id": xls_id, "sheet": "Sheet1", "range": "A1:A1", "values": [["K0173-XLS"]] }));
    let saved_xls = call(&mut service, "app_save_document", json!({ "document_id": xls_id }));
    assert_eq!(saved_xls["saved"], true);
    assert!(saved_xls["path"].as_str().unwrap().ends_with("ledger.xls"), "saved path: {saved_xls}");
    let xls_bytes = std::fs::read(&xls_path).unwrap();
    assert!(xls_bytes.starts_with(b"\xD0\xCF\x11\xE0"), "ledger.xls remains CFB/BIFF8");
    let reopened_xls = call(&mut service, "app_open_document", json!({ "path": xls_path.to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let xls_cells = call(&mut service, "xlsx_get_cells", json!({ "document_id": reopened_xls, "sheet": "Sheet1", "range": "A1:A1" }));
    assert!(xls_cells.to_string().contains("K0173-XLS"), "edited cell persisted in ledger.xls: {xls_cells}");

    // T29 AskSaveAs (.hwpx): save without path writes `hancom-sample.docx` and leaves `.hwpx` byte-identical.
    call(&mut service, "docx_insert_text", json!({ "document_id": hwpx_id, "at": { "paragraph": 0, "offset": 0 }, "text": "K0173-HWPX " }));
    let saved_hwpx = call(&mut service, "app_save_document", json!({ "document_id": hwpx_id }));
    assert_eq!(saved_hwpx["saved"], true);
    assert!(saved_hwpx["path"].as_str().unwrap().ends_with("hancom-sample.docx"), "saved path: {saved_hwpx}");
    assert_eq!(sha256_file(&hwpx_path), hwpx_sha_before, "original .hwpx must be byte-identical");
    let new_docx = dir.join("hancom-sample.docx");
    assert!(new_docx.exists() && std::fs::read(&new_docx).unwrap().starts_with(b"PK"), "new .docx written beside .hwpx");

    // T29 AskSaveAs (.ppt): save without path writes `legacy.pptx` and leaves `.ppt` byte-identical.
    let saved_ppt = call(&mut service, "app_save_document", json!({ "document_id": ppt_id }));
    assert_eq!(saved_ppt["saved"], true);
    assert!(saved_ppt["path"].as_str().unwrap().ends_with("legacy.pptx"), "saved path: {saved_ppt}");
    assert_eq!(sha256_file(&ppt_path), ppt_sha_before, "original .ppt must be byte-identical");
    let new_pptx = dir.join("legacy.pptx");
    assert!(new_pptx.exists() && std::fs::read(&new_pptx).unwrap().starts_with(b"PK"), "new .pptx written beside .ppt");
}
