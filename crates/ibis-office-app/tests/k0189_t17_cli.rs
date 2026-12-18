// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0189 T17: CLI `ibisOffice --export pdf` succeeds for every representative openable format
//! (OOXML, ODF, Markdown, CSV/TSV, HWPX, EPUB, upper-case `.ODT`) and refuses unsupported files
//! (`.zip`, `.png`, `.odg`, no extension, 0 bytes) with a non-zero exit code and clear error text.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T17</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#;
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

#[test]
fn k0189_t17_cli_opens_every_extension() {
    let dir = root().join("target/k0189-t17-cli");
    let _ = std::fs::remove_dir_all(&dir);
    let inputs = dir.join("in");
    let outputs = dir.join("out");
    std::fs::create_dir_all(&inputs).unwrap();
    std::fs::create_dir_all(&outputs).unwrap();

    // Generate valid minimal samples for each openable category from blank documents + converters.
    let doc_bytes = ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap();
    let doc_model = ibis_formats::open(doc_bytes.clone()).unwrap().presentation;
    let odt_bytes = ibis_odf::export_docx_to_odt(&doc_model).unwrap();

    let book_bytes = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    let book_model = ibis_formats::open(book_bytes.clone()).unwrap().presentation;
    let ods_bytes = ibis_odf::write_ods(&book_model).unwrap();
    let (xls_bytes, _) = ibis_formats::write_xls_report(&book_model).unwrap();

    let deck_bytes = ibis_formats::blank_file(ibis_formats::Kind::Presentation).unwrap();
    let deck_model = ibis_formats::open(deck_bytes.clone()).unwrap().presentation;
    let odp_bytes = ibis_odf::write_odp(&deck_model).unwrap();

    let supported: Vec<(&str, Vec<u8>)> = vec![
        ("sample.docx", doc_bytes.clone()),
        ("sample.odt", odt_bytes.clone()),
        ("UPPER.ODT", odt_bytes),
        ("sample.md", b"# K0189 T17\n\nHello Markdown.\n".to_vec()),
        ("sample.hwpx", tiny_hwpx("K0189 T17 HWPX")),
        ("sample.epub", tiny_epub("K0189 T17 EPUB")),
        ("sample.xlsx", book_bytes),
        ("sample.ods", ods_bytes),
        ("sample.xls", xls_bytes),
        ("sample.csv", b"col1,col2\n1,2\n".to_vec()),
        ("sample.tsv", b"col1\tcol2\n1\t2\n".to_vec()),
        ("sample.pptx", deck_bytes),
        ("sample.odp", odp_bytes),
    ];

    let bin = env!("CARGO_BIN_EXE_ibisOffice");
    for (name, data) in &supported {
        let in_path = inputs.join(name);
        std::fs::write(&in_path, data).unwrap();
        let out_dir = outputs.join(name.replace('.', "_"));
        std::fs::create_dir_all(&out_dir).unwrap();
        let output = Command::new(bin)
            .args(["--export", "pdf", "--out-dir"])
            .arg(&out_dir)
            .arg(&in_path)
            .output()
            .expect("run ibisOffice --export pdf");
        assert!(
            output.status.success(),
            "CLI --export pdf failed for {name}: exit={:?}, stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        let pdf_exists = std::fs::read_dir(&out_dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")));
        assert!(pdf_exists, "CLI --export pdf wrote no PDF for {name}");
    }

    // Unsupported files must fail with a non-zero exit code and a clear error message.
    let unsupported: Vec<(&str, Vec<u8>)> = vec![
        ("archive.zip", b"not a real office archive".to_vec()),
        ("image.png", b"\x89PNG\r\n\x1a\nnot a document".to_vec()),
        ("drawing.odg", b"not supported odg".to_vec()),
        ("no_extension", b"plain bytes without extension".to_vec()),
        ("empty_file", Vec::new()),
    ];
    for (name, data) in &unsupported {
        let in_path = inputs.join(name);
        std::fs::write(&in_path, data).unwrap();
        let out_dir = outputs.join(format!("bad_{}", name.replace('.', "_")));
        std::fs::create_dir_all(&out_dir).unwrap();
        let output = Command::new(bin)
            .args(["--export", "pdf", "--out-dir"])
            .arg(&out_dir)
            .arg(&in_path)
            .output()
            .expect("run ibisOffice --export pdf for unsupported");
        assert!(
            !output.status.success(),
            "CLI --export pdf unexpectedly succeeded for unsupported file {name}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.trim().is_empty(),
            "CLI --export pdf produced empty stderr for unsupported file {name}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
