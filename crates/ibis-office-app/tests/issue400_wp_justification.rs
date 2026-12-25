// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192): `<w:wpJustification/>` (ECMA-376 Part 4 §2.15.3.65, `[MS-OE376]`).
//!
//! In compatibility mode < 15 with `<w:wpJustification/>`:
//! - Inter-word space-only compression (`half_space_14` under `compressPunctuation`) is disabled across all alignments
//!   (e.g. a centered 66-char Courier New 12pt line in 468pt wraps instead of shrinking spaces to 6.29pt).
//! - Fully justified (`jc="both"`) lines pull an overflowing word when it fits within `room + col_width * 281 / 7200`
//!   (without hanging trailing ASCII punctuation) and compress all character advances uniformly to fit `room`.
//! - In compatibility mode >= 15, `<w:wpJustification/>` is ignored.

#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write_docx(path: &Path, body_xml: &str, compat_mode: u32, wp_justification: bool, compress_punct: bool) {
    let mut zip = Writer::new();
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body_xml}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#
    );
    let styles_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults></w:styles>"#;
    let wp_tag = if wp_justification { "<w:wpJustification/>" } else { "" };
    let cp_tag = if compress_punct { r#"<w:characterSpacingControl w:val="compressPunctuation"/>"# } else { "" };
    let settings_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{cp_tag}<w:compat>{wp_tag}<w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{compat_mode}"/></w:compat></w:settings>"#
    );
    for (name, data) in [
        ("[Content_Types].xml", ct),
        ("_rels/.rels", root_rels),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/document.xml", &doc_xml),
        ("word/styles.xml", styles_xml),
        ("word/settings.xml", &settings_xml),
    ] {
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

fn page_lines(pdf: &[u8], page_idx: usize) -> Vec<Line> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("open pdf");
    let chars = interpret::interpret_page_scene(&mut container, page_idx).expect("interpret page").text_index.chars;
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

fn page_count(pdf: &[u8]) -> usize {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("open pdf");
    ibis_pdf::scene::collect_pages(&mut container).expect("collect pages").len()
}

/// T1 + T5: Centered 66-char Courier New 12pt line in 468pt (capacity 65 chars).
/// With `wpJustification` + `compressPunctuation` (compat=14), spaces are NOT compressed -> wraps to 2 lines.
/// Without `wpJustification` (guard), `half_space_14` compresses spaces -> fits on 1 line.
#[test]
fn t1_wp_justification_disables_half_space_14_on_centered_line() {
    let dir = root().join("target/issue400-wp-justification/t1");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let body = r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">CHAPTER 34.  AUTHORIZATION AGREEMENT FOR NONPARENT ADULT CAREGIVER</w:t></w:r></w:p>"#;

    let wp_docx = dir.join("wp-center.docx");
    write_docx(&wp_docx, body, 14, true, true);
    let wp_lines = page_lines(&export_pdf(&wp_docx, &dir), 0);
    assert_eq!(wp_lines.len(), 2, "wpJustification must wrap 66-char centered Courier New line to 2 lines");

    let no_wp_docx = dir.join("nowp-center.docx");
    write_docx(&no_wp_docx, body, 14, false, true);
    let no_wp_lines = page_lines(&export_pdf(&no_wp_docx, &dir), 0);
    assert_eq!(no_wp_lines.len(), 1, "without wpJustification, compat=14 compressPunctuation compresses spaces onto 1 line");
}

/// T2 + T3: Justified Courier New 12pt line in 468pt (65 chars natural, `wpJustification` effective room = 468 * (1 + 281/7200) = 486.265pt -> up to 67 chars).
/// - 67 chars (`+2 chars`, 482.48pt <= 486.265pt): fits on 1 line with uniform character compression (~6.98pt/char, < 7.15pt).
/// - 58 chars in 396pt (`firstLine=1440`, `+3 chars`, 417.67pt > 396 + 18.265 = 414.265pt, ending with `.`): wraps to 2 lines (no hanging period).
#[test]
fn t2_t3_wp_justification_uniform_compression_and_boundary() {
    let dir = root().join("target/issue400-wp-justification/t23");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Para 1: 66 chars in 468pt (475.28pt, +1 char <= 18.265pt) -> 1 line, uniform ~7.09pt advance
    // Para 2: 58 chars in 396pt (firstLine=1440 = 72pt, +3 chars = 21.67pt > 18.265pt, ending with '.') -> 2 lines
    let body = concat!(
        r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">The commissioners court of a county may appoint an agent to make a</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:ind w:firstLine="1440"/><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">(2)  "Parent" has the meaning assigned by Section 101.024.</w:t></w:r></w:p>"#,
    );

    let docx = dir.join("wp-both.docx");
    write_docx(&docx, body, 14, true, true);
    let lines = page_lines(&export_pdf(&docx, &dir), 0);
    assert_eq!(lines.len(), 3, "para 1 must compress onto 1 line and para 2 must wrap to 2 lines (got {})", lines.len());

    // Verify uniform character compression on para 1 (adjacent letters in "commissioners" < 7.15pt, ~7.09pt)
    let p1 = &lines[0];
    let step = p1.chars[4].rect_pt.x0 - p1.chars[3].rect_pt.x0;
    assert!(step < 7.15 && step > 6.95, "wpJustification must compress non-space character advance uniformly (~7.09pt), got {step:.3}pt");
}

/// T4: In compatibility mode >= 15, `<w:wpJustification/>` is ignored; also verify bench `0e847e911d` = 15 pages if present.
#[test]
fn t4_compat15_ignores_wp_justification_and_bench_0e847e911d() {
    let dir = root().join("target/issue400-wp-justification/t4");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // In compat=15, 66-char line ending in 1-letter word "a" (last_word = " a" = 14.4pt, 0.35 * 14.4 = 5.04pt < 7.28pt overflow) wraps!
    let body = r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">The commissioners court of a county may appoint an agent to make a</w:t></w:r></w:p>"#;
    let docx = dir.join("c15-wp.docx");
    write_docx(&docx, body, 15, true, true);
    let lines = page_lines(&export_pdf(&docx, &dir), 0);
    assert_eq!(lines.len(), 2, "compat=15 must ignore wpJustification and wrap 'a' to line 2");

    let bench = root().join("test/neurotic_docx_bench/full/corpus/word/clean/docx/0e847e911d_05fd9d10497dff54ee9d8b126cb1ca49718369f80c5226c2.docx");
    if bench.is_file() {
        let pdf = export_pdf(&bench, &dir);
        assert_eq!(page_count(&pdf), 15, "0e847e911d must match Word's 15 pages");
    }
}
