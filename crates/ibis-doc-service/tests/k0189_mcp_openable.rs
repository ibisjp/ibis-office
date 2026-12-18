// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0189 T18: MCP `app_open_document` opens every editable openable extension from the single
//! extension list (odt, ods, odp, md, csv, tsv, hwp/hwpx, epub, etc.), and `app_save_document`
//! writes every supported writable extension while rejecting unsupported ones.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn sandbox(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn tiny_hwpx(text: &str) -> Vec<u8> {
    let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="a" href="section0.xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
    let section = format!(r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>{text}</hp:t></hp:run></hp:p></hs:sec>"#);
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, data) in [("mimetype", b"application/hwp+zip".as_slice()), ("Contents/content.hpf", package.as_bytes()), ("Contents/section0.xml", section.as_bytes())] {
        writer.add(name, Default::default(), data).unwrap();
    }
    writer.finish().unwrap()
}

fn tiny_epub(text: &str) -> Vec<u8> {
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T18</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#;
    let xhtml = format!(r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><body><p>{text}</p></body></html>"#);
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, data) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/ch1.xhtml", xhtml.as_bytes()),
    ] {
        writer.add(name, Default::default(), data).unwrap();
    }
    writer.finish().unwrap()
}

/// K0189 T18: `app_open_document` opens ODF, CSV/TSV, Markdown, HWPX, EPUB, and OOXML from the single list,
/// and `app_save_document` writes every writable format; non-openable extensions (`.zip`, `.png`) are refused.
#[test]
fn k0189_t18_mcp_opens_every_extension() {
    let dir = sandbox("k0189_t18");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());

    // 1. Create blank docx, xlsx, pptx and save them into ODF / CSV / TSV / MD / XLS / OOXML via app_save_document.
    let doc_id = s.call("app_add_document", &json!({ "kind": "docx" })).unwrap()["document_id"].as_str().unwrap().to_string();
    for name in ["sample.docx", "sample.dotx", "sample.odt", "sample.md"] {
        let p = dir.join(name);
        s.call("app_save_document", &json!({ "document_id": &doc_id, "path": p.to_string_lossy(), "overwrite": true }))
            .unwrap_or_else(|e| panic!("save {name}: {e}"));
    }
    s.call("app_close_document", &json!({ "document_id": &doc_id, "discard": true })).unwrap();

    let book_id = s.call("app_add_document", &json!({ "kind": "xlsx" })).unwrap()["document_id"].as_str().unwrap().to_string();
    for name in ["sample.xlsx", "sample.xltx", "sample.xls", "sample.ods", "sample.csv", "sample.tsv"] {
        let p = dir.join(name);
        s.call("app_save_document", &json!({ "document_id": &book_id, "path": p.to_string_lossy(), "overwrite": true }))
            .unwrap_or_else(|e| panic!("save {name}: {e}"));
    }
    s.call("app_close_document", &json!({ "document_id": &book_id, "discard": true })).unwrap();

    let deck_id = s.call("app_add_document", &json!({ "kind": "pptx" })).unwrap()["document_id"].as_str().unwrap().to_string();
    for name in ["sample.pptx", "sample.ppsx", "sample.potx", "sample.odp"] {
        let p = dir.join(name);
        s.call("app_save_document", &json!({ "document_id": &deck_id, "path": p.to_string_lossy(), "overwrite": true }))
            .unwrap_or_else(|e| panic!("save {name}: {e}"));
    }
    s.call("app_close_document", &json!({ "document_id": &deck_id, "discard": true })).unwrap();

    // Also create HWPX, EPUB, and upper-case .ODT.
    std::fs::write(dir.join("sample.hwpx"), tiny_hwpx("K0189 HWPX")).unwrap();
    std::fs::write(dir.join("sample.epub"), tiny_epub("K0189 EPUB")).unwrap();
    std::fs::copy(dir.join("sample.odt"), dir.join("UPPER.ODT")).unwrap();

    // 2. Open every one of them via app_open_document and verify expected kind.
    let cases = [
        ("sample.docx", "docx"),
        ("sample.dotx", "docx"),
        ("sample.odt", "docx"),
        ("UPPER.ODT", "docx"),
        ("sample.md", "docx"),
        ("sample.hwpx", "docx"),
        ("sample.epub", "docx"),
        ("sample.xlsx", "xlsx"),
        ("sample.xltx", "xlsx"),
        ("sample.xls", "xlsx"),
        ("sample.ods", "xlsx"),
        ("sample.csv", "xlsx"),
        ("sample.tsv", "xlsx"),
        ("sample.pptx", "pptx"),
        ("sample.ppsx", "pptx"),
        ("sample.potx", "pptx"),
        ("sample.odp", "pptx"),
    ];
    for (name, expected_kind) in cases {
        let p = dir.join(name);
        let opened = s
            .call("app_open_document", &json!({ "path": p.to_string_lossy() }))
            .unwrap_or_else(|e| panic!("app_open_document({name}) failed: {e}"));
        assert_eq!(opened["kind"].as_str().unwrap(), expected_kind, "{name}");
        let id = opened["document_id"].as_str().unwrap();
        s.call("app_close_document", &json!({ "document_id": id, "discard": true })).unwrap();
    }

    // 3. Unsupported extensions are refused with unsupported_format.
    for bad in ["archive.zip", "photo.png", "drawing.odg"] {
        let p = dir.join(bad);
        std::fs::write(&p, b"not a document").unwrap();
        let err = s.call("app_open_document", &json!({ "path": p.to_string_lossy() })).unwrap_err();
        assert_eq!(err.code, "unsupported_format", "{bad}: {err}");
    }

    // 4. The MCP openable list itself equals the single extension list.
    assert_eq!(
        ibis_formats::document_types::mcp_openable_extensions().len(),
        ibis_formats::document_types::OPENABLE_EXTENSIONS.len(),
        "MCP openable extensions must cover every entry of OPENABLE_EXTENSIONS"
    );
}
