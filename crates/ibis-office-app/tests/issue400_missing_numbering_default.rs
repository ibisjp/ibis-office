// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192): When a `.docx` omits `word/numbering.xml` entirely, Word still
//! renders paragraphs carrying `<w:numPr><w:numId w:val="N"/></w:numPr>` (`N > 0`) as a default
//! decimal list (`1.`, `2.`, … at the left margin with a tab to the default 0.5 in tab stop,
//! matching `41f0a98a46_numbered_list_demo_id_paraid_overflow`).

#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write_docx(path: &Path, numbering_xml: Option<&str>) {
    let mut zip = Writer::new();
    let num_ct = if numbering_xml.is_some() {
        r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#
    } else {
        ""
    };
    let num_rel = if numbering_xml.is_some() {
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#
    } else {
        ""
    };
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>{num_ct}</Types>"#
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>{num_rel}</Relationships>"#
    );
    let styles_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="200" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults></w:styles>"#;
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Numbered List Demo</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>First item</w:t></w:r></w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Second item</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#;
    let mut parts: Vec<(&str, &str)> = vec![
        ("[Content_Types].xml", &ct),
        ("_rels/.rels", root_rels),
        ("word/_rels/document.xml.rels", &doc_rels),
        ("word/styles.xml", styles_xml),
        ("word/document.xml", doc_xml),
    ];
    if let Some(num) = numbering_xml {
        parts.push(("word/numbering.xml", num));
    }
    for (name, data) in parts {
        zip.add(name, EntryMeta::default(), data.as_bytes()).unwrap();
    }
    std::fs::write(path, zip.finish().unwrap()).expect("write docx");
}

fn export_pdf(docx: &Path, out_dir: &Path) -> Vec<u8> {
    let settings = out_dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(settings.join("settings.txt"), "app.language=en\n").unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(out_dir)
        .arg(docx)
        .output()
        .expect("run ibisOffice");
    assert!(done.status.success(), "{}: {}", docx.display(), String::from_utf8_lossy(&done.stderr));
    let pdf = out_dir.join(format!("{}.pdf", docx.file_stem().unwrap().to_string_lossy()));
    std::fs::read(&pdf).expect("read exported pdf")
}

struct Line {
    y: f32,
    chars: Vec<CharBox>,
}

impl Line {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

fn page_lines(pdf: &[u8]) -> Vec<Line> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("open pdf");
    let chars = interpret::interpret_page_scene(&mut container, 0).expect("interpret page").text_index.chars;
    let mut lines: Vec<Line> = Vec::new();
    for c in chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
        match lines.iter_mut().find(|l| (l.y - c.rect_pt.y1).abs() < 1.0) {
            Some(l) => l.chars.push(c),
            None => lines.push(Line { y: c.rect_pt.y1, chars: vec![c] }),
        }
    }
    for l in &mut lines {
        l.chars.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
    }
    lines.sort_by(|a, b| a.y.total_cmp(&b.y));
    lines
}

#[test]
fn t1_missing_numbering_xml_synthesizes_default_decimal_list() {
    let dir = root().join("target/issue400-missing-numbering/t1");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let docx = dir.join("no-numbering.docx");
    write_docx(&docx, None);
    let lines = page_lines(&export_pdf(&docx, &dir));
    assert_eq!(lines.len(), 3);
    assert!(lines[1].text().starts_with("1.First"), "expected '1.' prefix on line 1, got {}", lines[1].text());
    assert!(lines[2].text().starts_with("2.Second"), "expected '2.' prefix on line 2, got {}", lines[2].text());
    let f_x = lines[1].chars.iter().find(|c| c.ch == 'F').expect("F").rect_pt.x0;
    assert!((f_x - 108.0).abs() < 1.0, "expected 'First' at 108.0pt (72 + 36 default tab), got {f_x:.2}pt");
}

#[test]
fn t2_present_empty_numbering_xml_does_not_synthesize_undefined_num_id() {
    let dir = root().join("target/issue400-missing-numbering/t2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let empty_num = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;
    let docx = dir.join("empty-numbering.docx");
    write_docx(&docx, Some(empty_num));
    let lines = page_lines(&export_pdf(&docx, &dir));
    assert_eq!(lines.len(), 3);
    assert!(lines[1].text().starts_with("First"), "undefined numId with numbering.xml present must stay unnumbered, got {}", lines[1].text());
}
