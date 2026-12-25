// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (the bench's b50d7a1bf1): how much of the page's last line of double spacing Word needs above the foot and above the footnotes: the line's text
//! (its baseline and descent), not what the double spacing adds below it. Word for Mac kept the notes' top 1.7 pt inside the last line's box on b50d7a1bf1's page 2,
//! where ibisOffice moved the note's third line on to the next page.
//!
//! The documents are `test/fixtures/issue400-footnote-fit/` (written by its `make.py`): n01-n07 step the last line over the foot, f01-f14 over the top of a
//! three-line note. Word's pages are `test/fixtures/office-truth/2026-12-21-issue400-footnote-fit-mac.tsv` (Word for Mac, 2026-12-21; Windows Word 365 puts
//! the same lines on the first page in all 21). Times New Roman is on Windows and macOS only.
#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Word's first page of each document: (name, body lines, note lines).
fn word() -> Vec<(String, usize, usize)> {
    let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-21-issue400-footnote-fit-mac.tsv")).expect("Word's measures");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("doc\t") && !l.is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let body: usize = f.get(2)?.parse().ok()?;
            let notes = f.get(5).filter(|s| !s.is_empty()).map_or(0, |s| s.split(',').count());
            Some((f[0].to_string(), body, notes))
        })
        .collect()
}

/// The first page's body lines and note lines in ibisOffice's PDF of `name`: the characters are put in lines by their baseline; a line of characters
/// under 0.9 of the page's tallest is a note's (10 pt against the text's 12 pt). The notes' marks (superscripts of 6.5 pt, off their line's baseline)
/// are left out.
fn first_page(dir: &Path, name: &str) -> (usize, usize) {
    let pdf = std::fs::read(dir.join(format!("{name}.pdf"))).expect("a PDF was written");
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, 0).expect("the page").text_index.chars;
    let height = |c: &CharBox| c.rect_pt.y1 - c.rect_pt.y0;
    let tallest = chars.iter().map(height).fold(0.0f32, f32::max);
    let mut lines: Vec<(f32, f32)> = Vec::new();
    for c in chars.iter().filter(|c| !c.ch.is_whitespace() && height(c) >= 0.7 * tallest) {
        match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 1.0) {
            Some(l) => l.1 = l.1.max(height(c)),
            None => lines.push((c.rect_pt.y1, height(c))),
        }
    }
    let notes = lines.iter().filter(|l| l.1 < 0.9 * tallest).count();
    (lines.len() - notes, notes)
}

/// T1: every document's first page has Word's lines of text and of the note (21 documents; Word for Mac's PDFs).
#[test]
fn the_first_page_holds_words_lines_above_the_foot_and_the_notes() {
    let want = word();
    assert_eq!(want.len(), 21, "Word's 21 measured documents");
    let dir = root().join("target").join("issue400-footnote-fit");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    for (name, _, _) in &want {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(root().join("test/fixtures/issue400-footnote-fit").join(format!("{name}.docx")))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
    }
    let wrong: Vec<String> = want
        .iter()
        .filter_map(|(name, body, notes)| {
            let got = first_page(&dir, name);
            (got != (*body, *notes)).then(|| format!("{name}: ibisOffice {} lines of text and {} of the note, Word {body} and {notes}", got.0, got.1))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} unlike Word:\n{}", wrong.len(), want.len(), wrong.join("\n"));
}

/// CRC-32 (IEEE) for minimal stored-ZIP probe generation.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Minimal stored ZIP writer (no external dependency) for synthetic compat=15 DOCX probes.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in entries {
        let name_b = name.as_bytes();
        let offset = out.len() as u32;
        let crc = crc32(data);
        let len = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_b);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Build the same double-spaced probe document as `test/fixtures/issue400-footnote-fit/make.py`, in compatibility mode 15.
fn write_compat15_probe(dst: &Path, before_pt: u32, with_note: bool) {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const TEXT: &str = "The working group met again to compare the two drafts of the plan and to agree on a shorter list of the questions still open. Each question now names the person who answers it, the data that answer needs, and the week by which it is due. ";
    const RPR: &str = "<w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:cs=\"Times New Roman\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr>";
    const NOTE: &str = "Line one of the note is long enough to fill the width of the text block on its own, so that the note takes three lines in all. Line two goes on with more of the same words to fill the second line of the note completely too. Line three ends it.";
    let para = |text: &str, before: u32, note: bool| -> String {
        let fref = if note { "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteReference w:id=\"1\"/></w:r>" } else { "" };
        format!(
            "<w:p><w:pPr><w:widowControl w:val=\"0\"/><w:spacing w:before=\"{}\" w:after=\"0\" w:line=\"480\" w:lineRule=\"auto\"/>{RPR}</w:pPr><w:r>{RPR}<w:t xml:space=\"preserve\">{text}</w:t></w:r>{fref}</w:p>",
            before * 20
        )
    };
    let mut body = para(&format!("Alpha begins the text. {TEXT}"), before_pt, with_note);
    for _ in 0..19 {
        body.push_str(&para(TEXT, 0, false));
    }
    body.push_str(&para("Omega closes the text.", 0, false));
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
    );
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:cs=\"Times New Roman\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\"><w:name w:val=\"Default Paragraph Font\"/><w:semiHidden/></w:style><w:style w:type=\"paragraph\" w:styleId=\"FootnoteText\"><w:name w:val=\"footnote text\"/><w:basedOn w:val=\"Normal\"/><w:rPr><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr></w:style><w:style w:type=\"character\" w:styleId=\"FootnoteReference\"><w:name w:val=\"footnote reference\"/><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr></w:style></w:styles>"
    );
    let footnotes = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:footnotes xmlns:w=\"{W}\"><w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote><w:footnote w:id=\"1\"><w:p><w:pPr><w:pStyle w:val=\"FootnoteText\"/></w:pPr><w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space=\"preserve\"> {NOTE}</w:t></w:r></w:p></w:footnote></w:footnotes>"
    );
    let settings = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:settings xmlns:w=\"{W}\"><w:defaultTabStop w:val=\"720\"/><w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    );
    const CT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/><Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/></Types>";
    const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    const DOC_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/></Relationships>";
    let bytes = stored_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/footnotes.xml", footnotes.as_bytes()),
    ]);
    std::fs::write(dst, bytes).expect("write compat=15 probe");
}

/// T2 (#400 `260b98f6e8` compat >= 15 footnote rule): Windows Word 365 (2026-12-22) strips multiple line spacing below text at a page foot with no
/// footnotes in both compat 14 and 15 (`n06` = 23 lines, `n07` = 22 lines), but above footnotes compat 15 counts the full multiple-spaced line box
/// (`f01/f03/f04` drop from 22 to 21 body lines; `before=20pt` keeps 21 lines, `before=24pt` moves line 21 to page 2).
#[test]
fn compat15_counts_multiple_line_spacing_above_footnotes_not_at_page_foot() {
    let dir = root().join("target").join("issue400-footnote-fit-c15");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let cases: &[(&str, u32, bool, usize, usize)] = &[
        ("f01-c15", 0, true, 21, 3),
        ("f03-c15", 4, true, 21, 3),
        ("f04-c15", 6, true, 21, 3),
        ("f21-c15-before-20pt", 20, true, 21, 3),
        ("f21-c15-before-24pt", 24, true, 20, 3),
        ("n06-c15", 26, false, 23, 0),
        ("n07-c15", 28, false, 22, 0),
    ];
    let mut wrong = Vec::new();
    for &(name, before_pt, with_note, want_body, want_notes) in cases {
        let docx = dir.join(format!("{name}.docx"));
        write_compat15_probe(&docx, before_pt, with_note);
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(&docx)
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
        let got = first_page(&dir, name);
        if got != (want_body, want_notes) {
            wrong.push(format!("{name}: ibisOffice {} body / {} note lines, Word 365 {want_body} / {want_notes}", got.0, got.1));
        }
    }
    assert!(wrong.is_empty(), "compat=15 footnote boundary mismatch:\n{}", wrong.join("\n"));
}
