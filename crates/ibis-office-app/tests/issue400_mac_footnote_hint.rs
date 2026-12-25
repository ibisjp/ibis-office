// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (Mac wave next):
//! 1. Footnote separator clearance (`compat <= 14` vs `compat >= 15`): on a page with footnotes,
//!    `compat <= 14` excludes multiple-spacing slack (`page_foot`, matching `b50d7a1bf1` / `issue400-footnote-fit`),
//!    whereas `compat >= 15` requires the full line box `y + piece.height` above the footnote separator
//!    (`260b98f6e8`, `689072d58f`, `636ef078e7`, `756fb54224`). On a page without footnotes, both modes use `page_foot`.
//! 2. `w:hint="eastAsia"` on non-CJK text (`5704f225b0`): on non-Japanese Word (`app.language=en`),
//!    a Latin-only typeface in the East Asian slot (such as `Arial Black` via `[MS-OI29500] 2.1.88`
//!    `eastAsia="Times New Roman"`) is kept for non-CJK characters it supports (e.g. Cyrillic) instead of
//!    substituting `ＭＳ 明朝`, while Japanese Word (`app.language=ja`) and CJK characters still substitute.

#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write_docx(path: &Path, document_xml: &str, styles_xml: &str, settings_xml: &str, footnotes_xml: Option<&str>) {
    let mut zip = Writer::new();

    let fn_ct = if footnotes_xml.is_some() {
        r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#
    } else {
        ""
    };
    let fn_rel = if footnotes_xml.is_some() {
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#
    } else {
        ""
    };

    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>{fn_ct}</Types>"#
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>{fn_rel}</Relationships>"#
    );

    let mut parts: Vec<(&str, &str)> = vec![
        ("[Content_Types].xml", &ct),
        ("_rels/.rels", root_rels),
        ("word/_rels/document.xml.rels", &doc_rels),
        ("word/document.xml", document_xml),
        ("word/styles.xml", styles_xml),
        ("word/settings.xml", settings_xml),
    ];
    if let Some(fn_xml) = footnotes_xml {
        parts.push(("word/footnotes.xml", fn_xml));
    }
    for (name, data) in parts {
        zip.add(name, EntryMeta::default(), data.as_bytes()).unwrap();
    }
    std::fs::write(path, zip.finish().unwrap()).expect("write docx");
}

fn export_pdf(docx: &Path, out_dir: &Path, lang: &str) -> Vec<u8> {
    let settings = out_dir.join(format!("settings-{lang}"));
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(settings.join("settings.txt"), format!("app.language={lang}\n")).unwrap();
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

fn first_page_line_counts(pdf: &[u8]) -> (usize, usize, usize) {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("open pdf");
    let page_count = ibis_pdf::scene::collect_pages(&mut container).unwrap().len();
    let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, 0).expect("page 0").text_index.chars;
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
    (page_count, lines.len() - notes, notes)
}

fn footnote_fixture_xml(compat: u32, with_note: bool) -> (String, String, String, Option<String>) {
    let rpr = r#"<w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>"#;
    let text = "The working group met again to compare the two drafts of the plan and to agree on a shorter list of the questions still open. Each question now names the person who answers it, the data that answer needs, and the week by which it is due. ";
    let ref_xml = if with_note {
        r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteReference w:id="1"/></w:r>"#
    } else {
        ""
    };
    let mut body = format!(
        r#"<w:p><w:pPr><w:widowControl w:val="0"/><w:spacing w:before="80" w:after="0" w:line="480" w:lineRule="auto"/></w:pPr><w:r>{rpr}<w:t xml:space="preserve">Alpha begins. {text}</w:t></w:r>{ref_xml}</w:p>"#
    );
    for _ in 0..10 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:widowControl w:val="0"/><w:spacing w:before="0" w:after="0" w:line="480" w:lineRule="auto"/></w:pPr><w:r>{rpr}<w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
        ));
    }
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/></w:style><w:style w:type="paragraph" w:styleId="FootnoteText"><w:name w:val="footnote text"/><w:basedOn w:val="Normal"/><w:rPr><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:style><w:style w:type="character" w:styleId="FootnoteReference"><w:name w:val="footnote reference"/><w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style></w:styles>"#.to_string();
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:defaultTabStop w:val="720"/><w:footnotePr><w:footnote w:id="-1"/><w:footnote w:id="0"/></w:footnotePr><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{compat}"/></w:compat></w:settings>"#
    );
    let footnotes = with_note.then(|| {
        let note = "Line one of the note is long enough to fill the width of the text block on its own, so that the note takes three lines in all. Line two goes on with more of the same words to fill the second line of the note completely too. Line three ends it.";
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote><w:footnote w:id="1"><w:p><w:pPr><w:pStyle w:val="FootnoteText"/></w:pPr><w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> {note}</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        )
    });
    (doc, styles, settings, footnotes)
}

#[test]
fn t01_t02_t03_footnote_compat15_requires_full_line_box_while_compat14_uses_page_foot() {
    let dir = root().join("target").join("issue400-mac-footnote-hint-fn");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // T01 + T02: with footnote and double-spaced body (before=14pt, matching f08-note-before-14pt):
    // compat=14 keeps the line whose page_foot fits above the note; compat=15 requires y + piece.height.
    let (d14, s14, st14, fn14) = footnote_fixture_xml(14, true);
    let p14 = dir.join("fn-c14.docx");
    write_docx(&p14, &d14, &s14, &st14, fn14.as_deref());
    let (_, body14, notes14) = first_page_line_counts(&export_pdf(&p14, &dir, "en"));

    let (d15, s15, st15, fn15) = footnote_fixture_xml(15, true);
    let p15 = dir.join("fn-c15.docx");
    write_docx(&p15, &d15, &s15, &st15, fn15.as_deref());
    let (_, body15, notes15) = first_page_line_counts(&export_pdf(&p15, &dir, "en"));

    assert_eq!(notes14, 3, "T01: compat=14 keeps all 3 footnote lines whole on page 1");
    assert_eq!(notes15, 3, "T02: compat=15 keeps all 3 footnote lines whole on page 1");
    assert!(
        body15 < body14,
        "T02: compat=15 must require full line box (y + piece.height) above footnote separator, fitting fewer lines than compat=14 (body14={body14}, body15={body15})"
    );

    // T03: without footnotes, compat=14 and compat=15 both use page_foot (no early push).
    let (dn14, sn14, stn14, _) = footnote_fixture_xml(14, false);
    let pn14 = dir.join("nofn-c14.docx");
    write_docx(&pn14, &dn14, &sn14, &stn14, None);
    let (_, body_nf14, _) = first_page_line_counts(&export_pdf(&pn14, &dir, "en"));

    let (dn15, sn15, stn15, _) = footnote_fixture_xml(15, false);
    let pn15 = dir.join("nofn-c15.docx");
    write_docx(&pn15, &dn15, &sn15, &stn15, None);
    let (_, body_nf15, _) = first_page_line_counts(&export_pdf(&pn15, &dir, "en"));

    assert_eq!(body_nf14, body_nf15, "T03: without footnotes, compat=14 and compat=15 must fit the same body lines on page 1");
}

#[test]
fn t04_t05_t06_east_asia_hint_cyrillic_uses_latin_face_in_english_word_and_preserves_ja_and_cjk() {
    let dir = root().join("target").join("issue400-mac-footnote-hint-cyr");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let cyr_para = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Arial Black" w:hAnsi="Arial Black" w:cs="Arial" w:hint="eastAsia"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr><w:t>Программа штата Северная Каролина для детей и семей информирует вас о назначении.</w:t></w:r></w:p>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{cyr_para}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:eastAsia="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#;
    let settings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;

    let cyr_docx = dir.join("cyr-hint.docx");
    write_docx(&cyr_docx, &doc, styles, settings, None);

    // T04: English Word keeps Arial Black (does not substitute MS Mincho / Hiragino Mincho).
    let pdf_en = export_pdf(&cyr_docx, &dir.join("en"), "en");
    let raw_en = String::from_utf8_lossy(&pdf_en);
    assert!(raw_en.contains("Arial-Black") || raw_en.contains("ArialBlack"), "T04: English Word must draw Cyrillic in Arial Black");
    assert!(!raw_en.contains("HiraMinProN") && !raw_en.contains("MS-Mincho"), "T04: English Word must not substitute MS Mincho/Hiragino Mincho for Cyrillic");

    // T05: Japanese Word preserves MS Mincho substitution.
    let pdf_ja = export_pdf(&cyr_docx, &dir.join("ja"), "ja");
    let raw_ja = String::from_utf8_lossy(&pdf_ja);
    assert!(
        raw_ja.contains("HiraMinProN") || raw_ja.contains("MS-Mincho") || raw_ja.contains("MSMincho"),
        "T05: Japanese Word must keep MS Mincho substitution for w:hint=\"eastAsia\" Cyrillic"
    );

    // T06: CJK characters still substitute to East Asian fallback even in English Word.
    let cjk_para = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Arial Black" w:hAnsi="Arial Black" w:cs="Arial" w:hint="eastAsia"/><w:sz w:val="22"/></w:rPr><w:t>漢字あいう</w:t></w:r></w:p>"#;
    let cjk_doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{cjk_para}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let cjk_docx = dir.join("cjk-hint.docx");
    write_docx(&cjk_docx, &cjk_doc, styles, settings, None);
    let pdf_cjk = export_pdf(&cjk_docx, &dir.join("cjk"), "en");
    let raw_cjk = String::from_utf8_lossy(&pdf_cjk);
    assert!(
        raw_cjk.contains("HiraMinProN") || raw_cjk.contains("MS-Mincho") || raw_cjk.contains("MSMincho"),
        "T06: CJK kana/kanji must still substitute to East Asian font even in English Word"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn t07_bench_5704f225b0_fits_on_one_page_in_english_word() {
    let docx = root().join("test/neurotic_docx_bench/full/corpus/word/clean/docx/5704f225b0_00157a505b6a16b2c4db6f13937480a06ccacbae07df171f.docx");
    if !docx.exists() {
        eprintln!("skipped: bench 5704f225b0 is not present");
        return;
    }
    let dir = root().join("target").join("issue400-mac-footnote-hint-bench");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = export_pdf(&docx, &dir, "en");
    let mut container = PdfContainer::from_bytes(pdf.clone()).expect("open pdf");
    let pages = ibis_pdf::scene::collect_pages(&mut container).unwrap().len();
    assert_eq!(pages, 1, "T07: bench 5704f225b0 must fit on 1 page (Mac Word Oracle = 1p)");
    let raw = String::from_utf8_lossy(&pdf);
    assert!(!raw.contains("HiraMinProN"), "T07: bench 5704f225b0 must not embed Hiragino Mincho for Cyrillic");
}

#[cfg(target_os = "macos")]
#[test]
fn t08_mac_ms_mincho_missing_chinese_ideograph_uses_jhenghei_line_height() {
    let dir = root().join("target").join("issue400-mac-footnote-hint-jh");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Two paragraphs with Calibri 12pt + no pPrDefault (English Mac Word gives line=278/240, after=8pt;
    // eastAsia="Calibri" substitutes to MS Mincho):
    // 1) Pure JIS kanji present in MS Mincho -> 18.00 pt line pitch (15.6 * 278/240)
    // 2) Simplified Chinese ideographs missing from MS Mincho -> Microsoft JhengHei fallback -> 24.00 pt line pitch (20.75 * 278/240)
    let p_jis = r#"<w:p><w:r><w:t>工程管理完全版</w:t></w:r><w:r><w:br/><w:t>工程管理完全版</w:t></w:r></w:p>"#;
    let p_sc = r#"<w:p><w:r><w:t>书课电讲义创</w:t></w:r><w:r><w:br/><w:t>书课电讲义创</w:t></w:r></w:p>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{p_jis}{p_sc}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#;
    let settings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;

    let docx = dir.join("ms-mincho-jhenghei.docx");
    write_docx(&docx, &doc, styles, settings, None);
    let pdf = export_pdf(&docx, &dir, "en");
    let mut container = PdfContainer::from_bytes(pdf).expect("open pdf");
    let chars = interpret::interpret_page_scene(&mut container, 0).expect("page 0").text_index.chars;
    let mut ys: Vec<f32> = Vec::new();
    for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
        if !ys.iter().any(|y| (*y - c.rect_pt.y1).abs() < 2.0) {
            ys.push(c.rect_pt.y1);
        }
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(ys.len(), 4, "T08: expected 4 lines, got {ys:?}");
    let dy_jis = ys[1] - ys[0];
    let dy_sc = ys[3] - ys[2];
    assert!((dy_jis - 18.0).abs() <= 0.6, "T08: JIS kanji in MS Mincho must keep ~18.0pt pitch, got {dy_jis:.2}");
    assert!((dy_sc - 24.0).abs() <= 0.6, "T08: MS Mincho-missing Simplified Chinese ideographs must use Microsoft JhengHei ~24.0pt pitch, got {dy_sc:.2}");

    // Bench 60c8b69ce1 (when present): 3 pages (matches Mac Word Oracle = 3p; was 2p before).
    let bench = root().join("test/neurotic_docx_bench/full/corpus/word/clean/docx/60c8b69ce1_00165d1538bc12d2d72b350a8a9c5a2c44f5c79e904d3498.docx");
    if bench.exists() {
        let bpdf = export_pdf(&bench, &dir.join("bench"), "en");
        let mut bc = PdfContainer::from_bytes(bpdf).expect("open bench pdf");
        let bpages = ibis_pdf::scene::collect_pages(&mut bc).unwrap().len();
        assert_eq!(bpages, 3, "T08: bench 60c8b69ce1 must be 3 pages (Mac Word Oracle = 3p)");
    }
}
