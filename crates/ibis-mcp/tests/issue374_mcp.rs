// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #374 T10 (design: `tasks/doc/test-design/issue-374.md`), the entry I3: the service as a client starts it (a child process over standard input and output) is given
//! a docx, xlsx and pptx broken as V01, V09 and V13: `app_open_document`, and when it opens `app_save_document` (a new name) and `app_export_document` (PDF). Each is a result or a
//! tool error (`isError`), and the process stays: it answers `app_get_version` after them all. A docx, xlsx and pptx with one broken part (V15) open, and are saved and exported.

#[path = "../../ibis-ooxml/tests/zip_cases/mod.rs"]
mod zip_cases;

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn issue374_t10_mcp_open_save_export_of_a_broken_zip() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests/i374");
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
        assert!(stdout.read_line(&mut line).unwrap() > 0, "{name}: the service answered (it did not end)");
        serde_json::from_str(&line).unwrap()
    };
    let mut opened = 0;
    let mut cases = 0;
    for (ext, kind) in [("docx", ibis_formats::Kind::Document), ("xlsx", ibis_formats::Kind::Workbook), ("pptx", ibis_formats::Kind::Presentation)] {
        let good = ibis_formats::blank_file(kind).unwrap();
        for (i, (case, z)) in zip_cases::broken(&good).into_iter().filter(|(n, _)| ["V01", "V09", "V13"].iter().any(|w| n.starts_with(w))).enumerate() {
            cases += 1;
            let path = dir.join(format!("{ext}-{i}.{ext}"));
            std::fs::write(&path, &z).unwrap();
            let open = call("app_open_document", json!({ "path": path.to_string_lossy() }));
            let result = &open["result"];
            assert!(result.is_object(), "{ext} {case}: a result (not a protocol error): {open}");
            if result["isError"] == true {
                continue;
            }
            opened += 1;
            let doc = result["structuredContent"]["document_id"].as_str().unwrap_or_else(|| panic!("{ext} {case}: {open}")).to_string();
            let saved = call("app_save_document", json!({ "document_id": doc, "path": dir.join(format!("{ext}-{i}-saved.{ext}")).to_string_lossy() }));
            assert!(saved["result"].is_object(), "{ext} {case}: save: {saved}");
            let exported = call("app_export_document", json!({ "document_id": doc, "format": "pdf", "path": dir.join(format!("{ext}-{i}.pdf")).to_string_lossy() }));
            assert!(exported["result"].is_object(), "{ext} {case}: export: {exported}");
            call("app_close_document", json!({ "document_id": doc, "discard": true }));
        }
    }
    // A file that opens with one broken part (the CRC of a `docProps/` part changed, V15): open, save as a new name and export, each a result.
    for file in ["editing/docx-report.docx", "editing/xlsx-cell-images-excel.xlsx", "editing/pptx-plan.pptx"] {
        let mut z = std::fs::read(ibis_doc_model::test_fixture::require(file)).unwrap();
        let end = z.windows(4).rposition(|w| w == [0x50, 0x4b, 0x05, 0x06]).unwrap();
        let mut p = u32::from_le_bytes(z[end + 16..end + 20].try_into().unwrap()) as usize;
        loop {
            let len = |o: usize| u16::from_le_bytes(z[p + o..p + o + 2].try_into().unwrap()) as usize;
            if z[p + 46..p + 46 + len(28)].starts_with(b"docProps/") {
                z[p + 16..p + 20].copy_from_slice(&0xdead_beefu32.to_le_bytes());
                break;
            }
            p += 46 + len(28) + len(30) + len(32);
        }
        let ext = file.rsplit('.').next().unwrap();
        let path = dir.join(format!("broken-part.{ext}"));
        std::fs::write(&path, &z).unwrap();
        let open = call("app_open_document", json!({ "path": path.to_string_lossy() }));
        assert!(open["result"]["isError"] != true, "{file}: a file with one broken part opens: {open}");
        opened += 1;
        let doc = open["result"]["structuredContent"]["document_id"].as_str().unwrap().to_string();
        let saved = call("app_save_document", json!({ "document_id": doc, "path": dir.join(format!("broken-part-saved.{ext}")).to_string_lossy() }));
        assert!(saved["result"].is_object(), "{file}: save: {saved}");
        let exported = call("app_export_document", json!({ "document_id": doc, "format": "pdf", "path": dir.join(format!("broken-part-{ext}.pdf")).to_string_lossy() }));
        assert!(exported["result"].is_object(), "{file}: export: {exported}");
        eprintln!("{file}: save {} export {}", saved["result"]["isError"], exported["result"]["isError"]);
    }
    let version = call("app_get_version", json!({}));
    assert!(version["result"]["isError"] != true && version["result"].is_object(), "the service still answers: {version}");
    drop(stdin);
    let _ = child.wait();
    eprintln!("{cases} cases, {opened} opened");
}
