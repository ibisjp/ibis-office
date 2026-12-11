// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! T8 of tasks/doc/test-design/web-save-format-by-name.md: `app_save_document` writes what the name says, as every save does (`save_bytes`), takes only the
//! extensions the document is written as (D6), and a refused name writes nothing.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn editing(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)
}

fn sandbox() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/save_format_by_name");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

#[derive(Clone, Copy, Debug)]
enum Expect {
    Zip(&'static str, &'static str),
    Odf(&'static str),
    Xls,
    Csv,
    Tsv,
    Text,
    Marp,
    Refused,
}
use Expect::*;

fn check(expect: Expect, bytes: &[u8]) -> Result<(), String> {
    let zip = bytes.starts_with(b"PK\x03\x04");
    let text = || String::from_utf8(bytes.to_vec()).map_err(|_| "not UTF-8".to_string());
    match expect {
        Zip(part, main) => {
            let package = ibis_formats::ibis_ooxml::Package::open(bytes.to_vec()).map_err(|e| e.to_string())?;
            let ct = package.content_type(part).map_err(|e| e.to_string())?.unwrap_or_default();
            if ct.ends_with(main) { Ok(()) } else { Err(format!("{part}: {ct}")) }
        }
        Odf(mime) => {
            let at = bytes.windows(8).position(|w| w == b"mimetype").ok_or("no mimetype")?;
            let rest = String::from_utf8_lossy(&bytes[at + 8..(at + 70).min(bytes.len())]).into_owned();
            if zip && rest.contains(mime) { Ok(()) } else { Err(rest) }
        }
        Xls => if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { Ok(()) } else { Err("not CFB".into()) },
        Csv => if text()?.starts_with('\u{feff}') { Ok(()) } else { Err("no BOM".into()) },
        Tsv => if !zip && text()?.contains('\t') { Ok(()) } else { Err("not TSV".into()) },
        Text => if !zip { text().map(|_| ()) } else { Err("a zip".into()) },
        Marp => if text()?.starts_with("---") { Ok(()) } else { Err("not Marp".into()) },
        Refused => Err("written".into()),
    }
}

#[test]
fn t8_app_save_document_writes_what_the_name_says() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox();
    for name in ["xlsx-table.xlsx", "autospace-letters.docx", "docx-macro.docm", "save-as-sample.md", "active-tab-excel-style.xlsx", "xlsx-macro.xlsm", "issue385-bullets.pptx", "pptx-macro.pptm"] {
        std::fs::copy(editing(name), dir.join(name)).unwrap();
    }
    std::fs::copy(editing("issue404/basic.md"), dir.join("basic.md")).unwrap();
    std::fs::copy(editing("issue404/plain.md"), dir.join("plain.md")).unwrap();
    let doc_main = "wordprocessingml.document.main+xml";
    let deck_main = "presentationml.presentation.main+xml";
    let cases: Vec<(&str, &str, &str, Expect)> = vec![
        ("C01", "plain.md", "c01.md", Text),
        ("C02", "save-as-sample.md", "c02.markdown", Text),
        ("C03", "autospace-letters.docx", "c03.docx", Zip("word/document.xml", doc_main)),
        ("C04", "docx-macro.docm", "c04.docm", Zip("word/document.xml", "ms-word.document.macroEnabled.main+xml")),
        ("C05", "autospace-letters.docx", "c05.dotx", Zip("word/document.xml", "wordprocessingml.template.main+xml")),
        ("C06", "docx-macro.docm", "c06.dotm", Zip("word/document.xml", "ms-word.template.macroEnabled.main+xml")),
        ("C07", "autospace-letters.docx", "c07.odt", Odf("opendocument.text")),
        ("C08", "autospace-letters.docx", "c08.md", Text),
        ("C10", "autospace-letters.docx", "c10.doc", Refused),
        ("C11", "autospace-letters.docx", "c11.pptx", Refused),
        ("C11", "autospace-letters.docx", "c11.xlsx", Refused),
        ("C11", "autospace-letters.docx", "c11.txt", Refused),
        ("C20", "active-tab-excel-style.xlsx", "c20.xlsx", Zip("xl/workbook.xml", "spreadsheetml.sheet.main+xml")),
        ("C21", "xlsx-macro.xlsm", "c21.xlsm", Zip("xl/workbook.xml", "ms-excel.sheet.macroEnabled.main+xml")),
        ("C22", "active-tab-excel-style.xlsx", "c22.xltx", Zip("xl/workbook.xml", "spreadsheetml.template.main+xml")),
        ("C23", "active-tab-excel-style.xlsx", "c23.xls", Xls),
        ("C24", "active-tab-excel-style.xlsx", "c24.ods", Odf("opendocument.spreadsheet")),
        ("C25", "xlsx-table.xlsx", "c25.csv", Csv),
        ("C26", "xlsx-table.xlsx", "c26.tsv", Tsv),
        ("C26", "xlsx-table.xlsx", "c26.txt", Tsv),
        ("C29", "active-tab-excel-style.xlsx", "c29.xlt", Refused),
        ("C30", "active-tab-excel-style.xlsx", "c30.md", Refused),
        ("C30", "active-tab-excel-style.xlsx", "c30.docx", Refused),
        ("C40", "issue385-bullets.pptx", "c40.pptx", Zip("ppt/presentation.xml", deck_main)),
        ("C41", "pptx-macro.pptm", "c41.pptm", Zip("ppt/presentation.xml", "ms-powerpoint.presentation.macroEnabled.main+xml")),
        ("C42", "issue385-bullets.pptx", "c42.ppsx", Zip("ppt/presentation.xml", "presentationml.slideshow.main+xml")),
        ("C43", "issue385-bullets.pptx", "c43.potx", Zip("ppt/presentation.xml", "presentationml.template.main+xml")),
        ("C44", "issue385-bullets.pptx", "c44.odp", Odf("opendocument.presentation")),
        ("C46", "basic.md", "c46.md", Marp),
        ("C47", "basic.md", "c47.pptx", Zip("ppt/presentation.xml", deck_main)),
        ("C48", "issue385-bullets.pptx", "c48.md", Refused),
        ("C49", "issue385-bullets.pptx", "c49.ppt", Refused),
    ];
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let mut failures = Vec::new();
    for (case, file, name, expect) in &cases {
        let id = s.call("app_open_document", &json!({ "path": dir.join(file).to_string_lossy() })).unwrap_or_else(|e| panic!("{file}: {}", e.code))["document_id"].as_str().unwrap().to_string();
        let target = dir.join(name);
        let result = s.call("app_save_document", &json!({ "document_id": id, "path": target.to_string_lossy() }));
        let outcome = match (expect, result) {
            (Refused, Err(e)) if target.exists() => Err(format!("refused ({}) but written", e.code)),
            (Refused, Err(e)) if e.code == "unsupported_format" || e.code == "not_allowed_path" || e.code == "invalid_argument" => Ok(()),
            (Refused, Err(e)) => Err(format!("refused with {}", e.code)),
            (Refused, Ok(_)) => Err("written, not refused".into()),
            (_, Err(e)) => Err(format!("{}: {}", e.code, e.message)),
            (_, Ok(_)) => check(*expect, &std::fs::read(&target).unwrap_or_default()),
        };
        if let Err(why) = outcome {
            failures.push(format!("{case} {file} -> {name}: {why}"));
        }
        let _ = s.call("app_close_document", &json!({ "document_id": id }));
    }
    println!("T8 (E5): {}/{}", cases.len() - failures.len(), cases.len());
    assert!(failures.is_empty(), "{} of {} failed:\n{}", failures.len(), cases.len(), failures.join("\n"));
}
