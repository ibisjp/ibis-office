// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 — Strict OOXML PDF export, G5 paragraph automatic spacing (document/page/column top, same-list
//! suppression, `doNotUseHTMLParagraphAutoSpacing`, explicit `"0"` style override), and G6 hidden paragraphs
//! (no residual shading/borders when hidden, `w:specVanish`, `w:webHidden`, show-hidden restore).
//! Expected distances were measured with Windows Microsoft 365 Word 16.0.20625 (`scripts/corpus/office_truth_win.ps1`).

use super::docx_issue400_paragraph_borders::{export_bytes, find, word};
use crate::docx::flow_layout::{Item, pages as layout_pages};
use crate::export::{Format, Options, export};
use ibis_office_pdf::ibis_pdf::{DisplayCmd, PdfContainer};
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new();
    for (name, bytes) in entries {
        w.add(name, EntryMeta::new(), bytes).expect("add zip entry");
    }
    w.finish().expect("finish zip")
}

fn build_docx(body: &str, settings_inner: &str) -> Vec<u8> {
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
  <Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
</Relationships>"#;
    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="20"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="280" w:lineRule="exact"/></w:pPr></w:pPrDefault></w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="AutoStyle"><w:name w:val="AutoStyle"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr></w:style>
</w:styles>"#;
    const NUM: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="*"/></w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="2">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num>
</w:numbering>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720"/></w:sectPr></w:body></w:document>"#
    );
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{settings_inner}</w:settings>"#
    );
    make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/styles.xml", STYLES.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/numbering.xml", NUM.as_bytes()),
    ])
}

fn export_pdf_bytes(data: &[u8], name: &str, print_hidden_text: bool) -> Vec<u8> {
    let presentation = ibis_formats::read(data).expect("a document");
    let out_dir = crate::test_support::private_dir(&format!("issue400_s56_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: false,
        print_hidden_text,
        print_markup: false,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("export pdf");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported pdf")
}

fn count_non_white_pdf_drawings(pdf: &[u8]) -> usize {
    let is_non_white = |c: [u8; 4]| c[3] > 0 && !(c[0] == 255 && c[1] == 255 && c[2] == 255);
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("a PDF");
    let mut count = 0usize;
    ibis_office_pdf::ibis_pdf::interpret::visit_export_scenes(&mut container, |scene| {
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { fill_rgba: Some(c), .. } if is_non_white(*c) => count += 1,
                DisplayCmd::DrawPath { fill_rgba, stroke_rgba, .. } if fill_rgba.is_some_and(is_non_white) || stroke_rgba.is_some_and(is_non_white) => count += 1,
                _ => {}
            }
        }
        Ok(())
    })
    .expect("visit pdf");
    count
}

fn near(actual: f32, expected: f32, tol: f32) -> bool {
    (actual - expected).abs() <= tol
}

#[test]
fn issue400_strict_ooxml_exports_pdf_with_body_header_and_math() {
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdHdr" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/header" Target="header1.xml"/>
</Relationships>"#;
    const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main"><w:p><w:r><w:t>STRICT_HDR</w:t></w:r></w:p></w:hdr>"#;
    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships">
  <w:body>
    <w:p><w:r><w:t>STRICT_BODY_LINE</w:t></w:r></w:p>
    <w:sectPr><w:headerReference w:type="default" r:id="rIdHdr"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
  </w:body>
</w:document>"#;

    let bytes = make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", DOC.as_bytes()),
        ("word/header1.xml", HEADER.as_bytes()),
    ]);
    let pages = export_bytes(&bytes, "strict_ooxml");
    assert_eq!(pages.len(), 1);
    let _ = word("strict body", &pages[0], "STRICT_BODY_LINE");
    let _ = word("strict header", &pages[0], "STRICT_HDR");
}

#[test]
fn issue400_g5_autospacing_page_column_top_and_list_suppression_match_word() {
    let p_auto = |t: &str| format!(r#"<w:p><w:pPr><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let p_list = |num: u32, lvl: u32, t: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{num}"/></w:numPr><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let p_brk = r#"<w:p><w:pPr><w:pageBreakBefore/><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>P2_PAGE2</w:t></w:r></w:p>"#;
    let body = format!(
        "{}{}{}{}{}{}{}{}",
        p_auto("P0_TOP"),
        p_list(1, 0, "L1A"),
        p_list(1, 0, "L1B"),
        p_list(1, 1, "L1C"),
        p_list(2, 0, "L2A"),
        p_list(2, 0, "L2B"),
        p_auto("P1_AFTER"),
        p_brk,
    );
    let bytes = build_docx(&body, "");
    let pages = export_bytes(&bytes, "g5_list_auto");
    assert_eq!(pages.len(), 2, "expected 2 pages");

    let y = |p: usize, label: &str| word(label, &pages[p], label).y0;
    let y_top = y(0, "P0_TOP");
    let y_p2 = y(1, "P2_PAGE2");
    // Document top and page 2 top both suppress auto_before (start right under 36 pt top margin, matching each other).
    assert!(near(y_top, y_p2, 0.5), "doc top {y_top:.2} vs page 2 top {y_p2:.2}");
    assert!(y_top < 42.0, "doc top must not include +14 pt auto_before (got y0={y_top:.2})");

    // Word 365 (16.0.20625) measured deltas:
    // P0_TOP -> L1A: 28 pt (14 line + 14 auto)
    // L1A -> L1B (same numId 1): 14 pt (0 auto)
    // L1B -> L1C (same numId 1, diff ilvl): 14 pt (0 auto)
    // L1C -> L2A (diff numId 1 -> 2): 28 pt (14 line + 14 auto)
    // L2A -> L2B (same numId 2): 14 pt (0 auto)
    // L2B -> P1_AFTER (list -> normal): 28 pt (14 line + 14 auto)
    let checks = [
        ("P0_TOP->L1A", y(0, "L1A") - y_top, 28.0),
        ("L1A->L1B", y(0, "L1B") - y(0, "L1A"), 14.0),
        ("L1B->L1C", y(0, "L1C") - y(0, "L1B"), 14.0),
        ("L1C->L2A", y(0, "L2A") - y(0, "L1C"), 28.0),
        ("L2A->L2B", y(0, "L2B") - y(0, "L2A"), 14.0),
        ("L2B->P1_AFTER", y(0, "P1_AFTER") - y(0, "L2B"), 28.0),
    ];
    for (name, actual, expected) in checks {
        assert!(near(actual, expected, 1.0), "{name}: actual {actual:.2} pt vs Word {expected:.2} pt");
    }
}

#[test]
fn issue400_g5_autospacing_column_top_suppresses_auto_before() {
    let body = r#"<w:p><w:pPr><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>COL1_TOP</w:t></w:r></w:p>
<w:p><w:r><w:br w:type="column"/></w:r></w:p>
<w:p><w:pPr><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>COL2_TOP</w:t></w:r></w:p>
<w:sectPr><w:cols w:num="2" w:space="720"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720"/></w:sectPr>"#;
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#);
    let bytes = make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
    ]);
    let pages = export_bytes(&bytes, "g5_col_top");
    let c1 = word("COL1_TOP", &pages[0], "COL1_TOP");
    let c2 = word("COL2_TOP", &pages[0], "COL2_TOP");
    assert!(c2.x0 > c1.x0 + 100.0, "COL2_TOP should be in column 2 (x1={:.1}, x2={:.1})", c1.x0, c2.x0);
    assert!(near(c1.y0, c2.y0, 0.75), "column 2 top must suppress auto_before (c1.y0={:.2}, c2.y0={:.2})", c1.y0, c2.y0);
}

#[test]
fn issue400_g5_do_not_use_html_autospacing_and_style_override_match_word() {
    // Part A: doNotUseHTMLParagraphAutoSpacing disables 14 pt HTML auto spacing -> falls back to 0 pt (14 pt line pitch).
    let p_auto = |t: &str| format!(r#"<w:p><w:pPr><w:spacing w:beforeAutospacing="1" w:afterAutospacing="1" w:line="280" w:lineRule="exact"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let bytes_a = build_docx(&format!("{}{}{}", p_auto("P1"), p_auto("P2"), p_auto("P3")), "<w:compat><w:doNotUseHTMLParagraphAutoSpacing/></w:compat>");
    let pages_a = export_bytes(&bytes_a, "g5_no_html_auto");
    let y1 = word("P1", &pages_a[0], "P1").y0;
    let y2 = word("P2", &pages_a[0], "P2").y0;
    let y3 = word("P3", &pages_a[0], "P3").y0;
    assert!(near(y2 - y1, 14.0, 1.0), "doNotUseHTML P2-P1={:.2} vs Word 14.0", y2 - y1);
    assert!(near(y3 - y2, 14.0, 1.0), "doNotUseHTML P3-P2={:.2} vs Word 14.0", y3 - y2);

    // Part B: Style AutoStyle (before=100, beforeAutospacing=1, after=100, afterAutospacing=1) overridden by explicit "0".
    let body_b = concat!(
        r#"<w:p><w:r><w:t>P0</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="AutoStyle"/></w:pPr><w:r><w:t>P1_AUTO</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="AutoStyle"/><w:spacing w:beforeAutospacing="0" w:afterAutospacing="0"/></w:pPr><w:r><w:t>P2_OFF_NOATTR</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="AutoStyle"/><w:spacing w:beforeAutospacing="0" w:before="120" w:afterAutospacing="0" w:after="0"/></w:pPr><w:r><w:t>P3_OFF_120</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="AutoStyle"/><w:spacing w:beforeAutospacing="0" w:before="0" w:afterAutospacing="0" w:after="0"/></w:pPr><w:r><w:t>P4_OFF_0</w:t></w:r></w:p>"#,
    );
    let bytes_b = build_docx(body_b, "");
    let pages_b = export_bytes(&bytes_b, "g5_style_override");
    let yb = |label: &str| word(label, &pages_b[0], label).y0;
    // Word 365 measured: P0->P1=28, P1->P2=28 (max 14,5), P2->P3=20 (max 5,6), P3->P4=14 (max 0,0)
    assert!(near(yb("P1_AUTO") - yb("P0"), 28.0, 1.0), "P0->P1");
    assert!(near(yb("P2_OFF_NOATTR") - yb("P1_AUTO"), 28.0, 1.0), "P1->P2");
    assert!(near(yb("P3_OFF_120") - yb("P2_OFF_NOATTR"), 20.0, 1.0), "P2->P3={:.2} vs Word 20.0", yb("P3_OFF_120") - yb("P2_OFF_NOATTR"));
    assert!(near(yb("P4_OFF_0") - yb("P3_OFF_120"), 14.0, 1.0), "P3->P4={:.2} vs Word 14.0", yb("P4_OFF_0") - yb("P3_OFF_120"));
}

#[test]
fn issue400_g6_hidden_paragraph_drops_shading_borders_and_restores_when_shown() {
    let body = concat!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>A0</w:t></w:r></w:p>"#,
        // Hidden paragraph with green shading, top/bottom borders, and list numId=2 (must not draw box or consume number 2).
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr><w:pBdr><w:top w:val="single" w:sz="12" w:space="4" w:color="00AA00"/><w:bottom w:val="single" w:sz="12" w:space="4" w:color="00AA00"/></w:pBdr><w:shd w:val="clear" w:fill="CCFFCC"/><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:rPr><w:vanish/></w:rPr><w:t>HID1</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>A2</w:t></w:r></w:p>"#,
        // Empty specVanish paragraph with shading -> zero height and zero box drawings.
        r#"<w:p><w:pPr><w:shd w:val="clear" w:fill="FFCCCC"/><w:rPr><w:specVanish/></w:rPr></w:pPr></w:p>"#,
        // webHidden run -> visible in print layout / PDF.
        r#"<w:p><w:r><w:rPr><w:webHidden/></w:rPr><w:t>WEB5</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>A6</w:t></w:r></w:p>"#,
    );
    let bytes = build_docx(body, "");

    // 1. Default print PDF: HID1 hidden, ZERO shading/border drawings, A2 is numbered "2." (not "3."), WEB5 visible.
    let pdf_hidden = export_pdf_bytes(&bytes, "g6_hidden_off", false);
    assert_eq!(count_non_white_pdf_drawings(&pdf_hidden), 0, "hidden paragraph shading/borders must emit 0 non-white PDF drawings");
    let pages_off = super::docx_issue400_paragraph_borders::read_pdf(&pdf_hidden);
    assert!(find(&pages_off[0], "HID1").is_none(), "HID1 must not appear when hidden text is off");
    let y_a0 = word("A0", &pages_off[0], "A0").y0;
    let y_a2 = word("A2", &pages_off[0], "A2").y0;
    let y_web5 = word("WEB5", &pages_off[0], "WEB5").y0;
    let y_a6 = word("A6", &pages_off[0], "A6").y0;
    assert!(near(y_a2 - y_a0, 14.0, 1.0), "HID1 must take 0 height (A2-A0={:.2})", y_a2 - y_a0);
    assert!(near(y_web5 - y_a2, 14.0, 1.0), "specVanish empty para must take 0 height (WEB5-A2={:.2})", y_web5 - y_a2);
    assert!(near(y_a6 - y_web5, 14.0, 1.0), "WEB5 must be visible (A6-WEB5={:.2})", y_a6 - y_web5);
    assert!(find(&pages_off[0], "2.").is_some() && find(&pages_off[0], "3.").is_none(), "hidden list paragraph must not consume list number 2");

    // 2. Print with print_hidden_text = true: HID1 text and shading/borders are restored.
    let pdf_shown = export_pdf_bytes(&bytes, "g6_hidden_on", true);
    assert!(count_non_white_pdf_drawings(&pdf_shown) >= 3, "print_hidden_text=true must restore HID1 shading + top/bottom borders");
    let pages_on = super::docx_issue400_paragraph_borders::read_pdf(&pdf_shown);
    assert!(find(&pages_on[0], "HID1").is_some(), "HID1 must appear when print_hidden_text=true");

    // 3. Screen layout with show_hidden_text = true (formatting marks ON): HID1 text & box items are emitted.
    let pres = ibis_formats::read(&bytes).expect("read g6");
    let flow = pres.flow.as_ref().unwrap();
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let res = cx.update(|app| {
        let mut r = crate::render::shape_view::Resources::new(&pres, app);
        r.markup_view.show_hidden_text = true;
        r.preload.wait_all();
        r
    });
    let laid = layout_pages(flow, &res);
    let has_hid1 = laid.pages[0].items.iter().any(|it| matches!(it, Item::Text { text, .. } if text.contains("HID1")));
    let has_rect = laid.pages[0].items.iter().any(|it| matches!(it, Item::Rect { .. }));
    assert!(has_hid1 && has_rect, "show_hidden_text=true must restore HID1 text and box items");
}
