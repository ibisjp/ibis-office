// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 ODT（ODF-T1〜T4）精度・Word 365 互換テスト（T15〜T23）。
//! 設計書：`tasks/doc/test-design/issue-249-ods-odt-accuracy.md` §5.2。

#[path = "common/keep.rs"]
mod keep;

use ibis_doc_model::flow::{Block, FlowDocument, FlowParagraph, FlowRunKind, RevisionKind, TabLeader, list_labels};
use ibis_doc_model::{FloatingAnchor, Rgb};
use ibis_ooxml::zip::{Archive, EntryMeta, STORED, Writer, crc32};

const ODT_MIME: &str = "application/vnd.oasis.opendocument.text";

// 1x1 red PNG (minimal valid PNG for synthetic floating image tests).
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn build_odt(auto_styles: &str, body: &str, styles_xml: Option<&str>, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink"
  xmlns:dc="http://purl.org/dc/elements/1.1/"
  xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
  xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"
  xmlns:ibis="urn:ibis:office">
  <office:automatic-styles>{auto_styles}</office:automatic-styles>
  <office:body><office:text>{body}</office:text></office:body>
</office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = ODT_MIME.as_bytes();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    if let Some(s) = styles_xml {
        zip.add("styles.xml", EntryMeta::new(), s.as_bytes()).unwrap();
    }
    for &(name, bytes) in extra {
        zip.add(name, EntryMeta::new(), bytes).unwrap();
    }
    zip.finish().unwrap()
}

fn zip_part(bytes: &[u8], name: &str) -> String {
    let archive = Archive::new(bytes.to_vec().into()).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("missing zip entry {name}"));
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

fn open_flow(odt: &[u8]) -> std::sync::Arc<FlowDocument> {
    let opened = ibis_odf::open(odt.to_vec()).expect("open ODT");
    let flow = opened.presentation.flow.expect("ODT must open as FlowDocument");
    keep::keep("odt", odt, || ibis_odf::export_odt_with_media(&flow, &opened.presentation.media).unwrap());
    flow
}

fn para_text(p: &FlowParagraph) -> String {
    p.runs
        .iter()
        .filter_map(|r| match &r.kind {
            FlowRunKind::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

fn floating_anchors(doc: &FlowDocument) -> Vec<FloatingAnchor> {
    let mut out = Vec::new();
    for b in &doc.body {
        if let Block::Paragraph(p) = b {
            for r in &p.runs {
                if let FlowRunKind::Shape(s) = &r.kind
                    && let Some(f) = &s.floating
                {
                    out.push(f.clone());
                }
            }
        }
    }
    out
}

// =========================================================================
// T15 (R10, ODF-T1): 浮動 wrap="left|right|biggest|parallel|none|run-through" + fo:margin-*
// =========================================================================
#[test]
fn t15_floating_wrap_modes_and_margins() {
    let auto_styles = r#"
      <style:style style:name="FR_RIGHT" style:family="graphic">
        <style:graphic-properties style:wrap="right" style:horizontal-pos="left" style:horizontal-rel="paragraph"
          style:vertical-pos="top" style:vertical-rel="paragraph"
          fo:margin-top="0.2in" fo:margin-bottom="0.25in" fo:margin-left="0.1in" fo:margin-right="0.5in"/>
      </style:style>
      <style:style style:name="FR_LEFT" style:family="graphic">
        <style:graphic-properties style:wrap="left" style:horizontal-pos="right" style:horizontal-rel="paragraph"
          style:vertical-pos="top" style:vertical-rel="paragraph"
          fo:margin-left="0.5in" fo:margin-right="0in"/>
      </style:style>
      <style:style style:name="FR_BIGGEST" style:family="graphic">
        <style:graphic-properties style:wrap="biggest" style:horizontal-pos="center" style:horizontal-rel="paragraph"
          style:vertical-pos="top" style:vertical-rel="paragraph"
          fo:margin="0.25in"/>
      </style:style>
      <style:style style:name="FR_NONE" style:family="graphic">
        <style:graphic-properties style:wrap="none" fo:margin-top="0.3in" fo:margin-bottom="0.15in"/>
      </style:style>
      <style:style style:name="FR_BG" style:family="graphic">
        <style:graphic-properties style:wrap="run-through" style:run-through="background"/>
      </style:style>
    "#;
    let body = r#"
      <text:p>
        <draw:frame draw:style-name="FR_RIGHT" draw:name="ImgRight" text:anchor-type="paragraph" svg:width="1.5in" svg:height="1in">
          <draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/>
        </draw:frame>
        Alpha body text wrapping to the right of the floating picture.
      </text:p>
      <text:p>
        <draw:frame draw:style-name="FR_LEFT" draw:name="ImgLeft" text:anchor-type="paragraph" svg:width="1.5in" svg:height="1in">
          <draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/>
        </draw:frame>
        Beta body text wrapping to the left of the floating picture.
      </text:p>
      <text:p>
        <draw:frame draw:style-name="FR_BIGGEST" draw:name="ImgBiggest" text:anchor-type="paragraph" svg:width="1.5in" svg:height="1in">
          <draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/>
        </draw:frame>
        Gamma body text wrapping on the largest side.
      </text:p>
      <text:p>
        <draw:frame draw:style-name="FR_NONE" draw:name="ImgNone" text:anchor-type="paragraph" svg:width="1.5in" svg:height="1in">
          <draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/>
        </draw:frame>
        Delta top-and-bottom wrap paragraph.
      </text:p>
      <text:p>
        <draw:frame draw:style-name="FR_BG" draw:name="ImgBg" text:anchor-type="paragraph" svg:width="1.5in" svg:height="1in">
          <draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/>
        </draw:frame>
        Epsilon behind-text picture paragraph.
      </text:p>
      <text:p>
        <draw:frame draw:style-name="FR_LEFT" draw:name="BoxLeft" text:anchor-type="paragraph" svg:width="1.5in" svg:height="0.8in">
          <draw:text-box><text:p>Floating box</text:p></draw:text-box>
        </draw:frame>
        Zeta text wrapping around a floating text box.
      </text:p>
    "#;

    let odt = build_odt(auto_styles, body, None, &[("Pictures/pixel.png", TINY_PNG)]);
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("import_odt_to_docx_bytes");
    let doc_xml = zip_part(&docx, "word/document.xml");

    assert!(doc_xml.contains(r#"<wp:wrapSquare wrapText="right"/>"#), "expected wrapText=right in:\n{doc_xml}");
    assert!(doc_xml.contains(r#"<wp:wrapSquare wrapText="left"/>"#), "expected wrapText=left in:\n{doc_xml}");
    assert!(doc_xml.contains(r#"<wp:wrapSquare wrapText="largest"/>"#), "expected wrapText=largest in:\n{doc_xml}");
    assert!(doc_xml.contains("<wp:wrapTopAndBottom/>"), "expected wrapTopAndBottom");
    assert!(doc_xml.contains("<wp:wrapNone/>"), "expected wrapNone");
    assert!(doc_xml.contains(r#"distR="457200""#), "expected 0.5in=457200 EMU distR");
    assert!(doc_xml.contains(r#"distL="457200""#), "expected 0.5in=457200 EMU distL");

    let flow = open_flow(&odt);
    let anchors = floating_anchors(&flow);
    assert_eq!(anchors.len(), 6, "expected 6 floating anchors (5 images + 1 text box)");

    // 0: wrap="right", margins 0.2/0.25/0.1/0.5 in
    assert_eq!(anchors[0].wrap, "square");
    assert_eq!(anchors[0].wrap_text.as_deref(), Some("right"));
    assert_eq!(anchors[0].dist_t, 182_880); // 0.2in
    assert_eq!(anchors[0].dist_b, 228_600); // 0.25in
    assert_eq!(anchors[0].dist_l, 91_440); // 0.1in
    assert_eq!(anchors[0].dist_r, 457_200); // 0.5in
    assert!(!anchors[0].behind_doc);

    // 1: wrap="left", explicit 0in right margin must stay 0 (not fallback 114300)
    assert_eq!(anchors[1].wrap, "square");
    assert_eq!(anchors[1].wrap_text.as_deref(), Some("left"));
    assert_eq!(anchors[1].dist_l, 457_200);
    assert_eq!(anchors[1].dist_r, 0);
    assert!(!anchors[1].behind_doc);

    // 2: wrap="biggest", shorthand fo:margin="0.25in"
    assert_eq!(anchors[2].wrap, "square");
    assert_eq!(anchors[2].wrap_text.as_deref(), Some("largest"));
    assert_eq!(anchors[2].dist_t, 228_600);
    assert_eq!(anchors[2].dist_b, 228_600);
    assert_eq!(anchors[2].dist_l, 228_600);
    assert_eq!(anchors[2].dist_r, 228_600);

    // 3: wrap="none" -> topAndBottom
    assert_eq!(anchors[3].wrap, "topAndBottom");
    assert_eq!(anchors[3].dist_t, 274_320); // 0.3in
    assert_eq!(anchors[3].dist_b, 137_160); // 0.15in

    // 4: wrap="run-through" + background -> none + behind_doc=true
    assert_eq!(anchors[4].wrap, "none");
    assert!(anchors[4].behind_doc);

    // 5: floating text box with wrap="left" and margin-left="0.5in"
    assert_eq!(anchors[5].wrap, "square");
    assert_eq!(anchors[5].wrap_text.as_deref(), Some("left"));
    assert_eq!(anchors[5].dist_l, 457_200);
    assert_eq!(anchors[5].dist_r, 0);

    // The line break and the indent after a floating frame at a paragraph's start are not a space (ODF 1.3 §6.1.2: a frame anchored to the paragraph is not a character
    // of the text; Word 365 opens this file with each paragraph starting at its first word, #249 T15 on Windows 2026-12-16).
    let texts: Vec<String> = flow.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(para_text(p)) } else { None }).collect();
    let starts: Vec<&str> = ["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta"].to_vec();
    assert_eq!(texts.len(), starts.len(), "{texts:?}");
    for (text, start) in texts.iter().zip(starts) {
        assert!(text.starts_with(start), "the paragraph starts with a space or another text: {text:?}");
    }
}

// =========================================================================
// T16 (R10, ODF-T1): ODT 書出→読込の回り込み・余白完全往復
// =========================================================================
#[test]
fn t16_floating_wrap_roundtrip() {
    let auto_styles = r#"
      <style:style style:name="G1" style:family="graphic">
        <style:graphic-properties style:wrap="left" fo:margin-top="0.1in" fo:margin-bottom="0.2in" fo:margin-left="0.5in" fo:margin-right="0.15in"/>
      </style:style>
      <style:style style:name="G2" style:family="graphic">
        <style:graphic-properties style:wrap="right" fo:margin-top="0.05in" fo:margin-bottom="0.05in" fo:margin-left="0.15in" fo:margin-right="0.4in"/>
      </style:style>
      <style:style style:name="G3" style:family="graphic">
        <style:graphic-properties style:wrap="biggest" fo:margin-top="0.1in" fo:margin-bottom="0.1in" fo:margin-left="0.2in" fo:margin-right="0.2in"/>
      </style:style>
      <style:style style:name="G4" style:family="graphic">
        <style:graphic-properties style:wrap="parallel" fo:margin-top="0in" fo:margin-bottom="0in" fo:margin-left="0.125in" fo:margin-right="0.125in"/>
      </style:style>
      <style:style style:name="G5" style:family="graphic">
        <style:graphic-properties style:wrap="none" fo:margin-top="0.25in" fo:margin-bottom="0.25in" fo:margin-left="0in" fo:margin-right="0in"/>
      </style:style>
      <style:style style:name="G6" style:family="graphic">
        <style:graphic-properties style:wrap="run-through" style:run-through="background" fo:margin="0in"/>
      </style:style>
      <style:style style:name="G7" style:family="graphic">
        <style:graphic-properties style:wrap="run-through" style:run-through="foreground" fo:margin="0in"/>
      </style:style>
    "#;
    let body = r#"
      <text:p><draw:frame draw:style-name="G1" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P1</text:p>
      <text:p><draw:frame draw:style-name="G2" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P2</text:p>
      <text:p><draw:frame draw:style-name="G3" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P3</text:p>
      <text:p><draw:frame draw:style-name="G4" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P4</text:p>
      <text:p><draw:frame draw:style-name="G5" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P5</text:p>
      <text:p><draw:frame draw:style-name="G6" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P6</text:p>
      <text:p><draw:frame draw:style-name="G7" text:anchor-type="paragraph" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/pixel.png" xlink:type="simple"/></draw:frame>P7</text:p>
    "#;

    let orig_odt = build_odt(auto_styles, body, None, &[("Pictures/pixel.png", TINY_PNG)]);
    let opened = ibis_odf::open(orig_odt).expect("open initial ODT");
    let before = floating_anchors(opened.presentation.flow.as_ref().unwrap());
    assert_eq!(before.len(), 7);

    // Export through odt_write and inspect emitted ODF wrap attributes.
    let exported = ibis_odf::export_odt_with_media(
        opened.presentation.flow.as_ref().unwrap(),
        &opened.presentation.media,
    )
    .expect("export_odt_with_media");
    let exp_content = zip_part(&exported, "content.xml");
    assert!(exp_content.contains(r#"style:wrap="left""#), "exported ODT must contain style:wrap=\"left\"");
    assert!(exp_content.contains(r#"style:wrap="right""#), "exported ODT must contain style:wrap=\"right\"");
    assert!(exp_content.contains(r#"style:wrap="biggest""#), "exported ODT must contain style:wrap=\"biggest\"");
    assert!(exp_content.contains(r#"style:wrap="parallel""#), "exported ODT must contain style:wrap=\"parallel\"");
    assert!(exp_content.contains(r#"style:wrap="none""#), "exported ODT must contain style:wrap=\"none\"");
    assert!(exp_content.contains(r#"style:wrap="run-through""#), "exported ODT must contain style:wrap=\"run-through\"");

    // Re-import exported ODT and verify every wrap / wrap_text / dist / behind_doc matches.
    let reopened = open_flow(&exported);
    let after = floating_anchors(&reopened);
    assert_eq!(after.len(), 7);
    for (i, (a, b)) in before.iter().zip(after.iter()).enumerate() {
        assert_eq!(b.wrap, a.wrap, "anchor {i}: wrap mismatch");
        assert_eq!(b.wrap_text, a.wrap_text, "anchor {i}: wrap_text mismatch");
        assert_eq!(b.behind_doc, a.behind_doc, "anchor {i}: behind_doc mismatch");
        assert!((b.dist_t - a.dist_t).abs() <= 635, "anchor {i}: dist_t {} vs {}", b.dist_t, a.dist_t);
        assert!((b.dist_b - a.dist_b).abs() <= 635, "anchor {i}: dist_b {} vs {}", b.dist_b, a.dist_b);
        assert!((b.dist_l - a.dist_l).abs() <= 635, "anchor {i}: dist_l {} vs {}", b.dist_l, a.dist_l);
        assert!((b.dist_r - a.dist_r).abs() <= 635, "anchor {i}: dist_r {} vs {}", b.dist_r, a.dist_r);
    }
}

// =========================================================================
// T17 (R11, ODF-T2): 表の比率列幅 style:rel-column-width
// =========================================================================
#[test]
fn t17_table_relative_column_widths() {
    let styles_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
  <office:automatic-styles>
    <style:page-layout style:name="PL1">
      <style:page-layout-properties fo:page-width="8.5in" fo:page-height="11in"
        fo:margin-top="1in" fo:margin-bottom="1in" fo:margin-left="1in" fo:margin-right="1in"/>
    </style:page-layout>
  </office:automatic-styles>
  <office:master-styles>
    <style:master-page style:name="Standard" style:page-layout-name="PL1"/>
  </office:master-styles>
</office:document-styles>"#;

    let auto_styles = r#"
      <style:style style:name="Tbl6in" style:family="table">
        <style:table-properties style:width="6in" table:align="left"/>
      </style:style>
      <style:style style:name="TblAuto" style:family="table">
        <style:table-properties table:align="left"/>
      </style:style>
      <style:style style:name="TblPct" style:family="table">
        <style:table-properties style:rel-width="80%" table:align="left"/>
      </style:style>
      <style:style style:name="Col1" style:family="table-column">
        <style:table-column-properties style:rel-column-width="1*"/>
      </style:style>
      <style:style style:name="Col3" style:family="table-column">
        <style:table-column-properties style:rel-column-width="3*"/>
      </style:style>
      <style:style style:name="Col2" style:family="table-column">
        <style:table-column-properties style:rel-column-width="2*"/>
      </style:style>
      <style:style style:name="ColFixed1in" style:family="table-column">
        <style:table-column-properties style:column-width="1in"/>
      </style:style>
    "#;

    let body = r#"
      <table:table table:name="Explicit6in" table:style-name="Tbl6in">
        <table:table-column table:style-name="Col1"/>
        <table:table-column table:style-name="Col3"/>
        <table:table-column table:style-name="Col2"/>
        <table:table-row>
          <table:table-cell><text:p>A</text:p></table:table-cell>
          <table:table-cell><text:p>Middle wide column fits on one line</text:p></table:table-cell>
          <table:table-cell><text:p>C</text:p></table:table-cell>
        </table:table-row>
      </table:table>
      <text:p>Spacer</text:p>
      <table:table table:name="OmittedWidth" table:style-name="TblAuto">
        <table:table-column table:style-name="Col1"/>
        <table:table-column table:style-name="Col3"/>
        <table:table-column table:style-name="Col2"/>
        <table:table-row>
          <table:table-cell><text:p>A2</text:p></table:table-cell>
          <table:table-cell><text:p>B2</text:p></table:table-cell>
          <table:table-cell><text:p>C2</text:p></table:table-cell>
        </table:table-row>
      </table:table>
      <text:p>Spacer</text:p>
      <table:table table:name="MixedFixedRel" table:style-name="Tbl6in">
        <table:table-column table:style-name="ColFixed1in"/>
        <table:table-column table:style-name="Col1"/>
        <table:table-column table:style-name="Col2"/>
        <table:table-row>
          <table:table-cell><text:p>Fixed</text:p></table:table-cell>
          <table:table-cell><text:p>Rel1</text:p></table:table-cell>
          <table:table-cell><text:p>Rel2</text:p></table:table-cell>
        </table:table-row>
      </table:table>
      <text:p>Spacer</text:p>
      <table:table table:name="PercentWidth" table:style-name="TblPct">
        <table:table-column table:style-name="Col1"/>
        <table:table-column table:style-name="Col3"/>
        <table:table-row>
          <table:table-cell><text:p>P1</text:p></table:table-cell>
          <table:table-cell><text:p>P2</text:p></table:table-cell>
        </table:table-row>
      </table:table>
    "#;

    let odt = build_odt(auto_styles, body, Some(styles_xml), &[]);
    let flow = open_flow(&odt);
    let tables: Vec<_> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 4);

    // Table 0: 6in (8640 twips) -> 1:3:2 = 1440, 4320, 2880 twips (x635 EMU)
    assert_eq!(tables[0].columns, vec![1440 * 635, 4320 * 635, 2880 * 635]);

    // Table 1: omitted style:width -> page body width 6.5in = 9360 twips -> 1:3:2 = 1560, 4680, 3120 twips
    assert_eq!(tables[1].columns, vec![1560 * 635, 4680 * 635, 3120 * 635]);

    // Table 2: mixed fixed 1in (1440) + remaining 5in (7200) split 1:2 = 2400, 4800 twips
    assert_eq!(tables[2].columns, vec![1440 * 635, 2400 * 635, 4800 * 635]);

    // Table 3: rel-width="80%" of 9360 twips = 7488 twips -> 1:3 = 1872, 5616 twips
    assert_eq!(tables[3].columns, vec![1872 * 635, 5616 * 635]);
}

// =========================================================================
// T18 (R11, ODF-T2): style:may-break-between-rows="false" -> 全行 w:cantSplit
// =========================================================================
#[test]
fn t18_table_may_break_between_rows_false() {
    let auto_styles = r#"
      <style:style style:name="TblNoBreak" style:family="table">
        <style:table-properties style:width="6in" style:may-break-between-rows="false"/>
      </style:style>
      <style:style style:name="TblBreakOk" style:family="table">
        <style:table-properties style:width="6in" style:may-break-between-rows="true"/>
      </style:style>
      <style:style style:name="RowKeep" style:family="table-row">
        <style:table-row-properties fo:keep-together="always"/>
      </style:style>
      <style:style style:name="C" style:family="table-column">
        <style:table-column-properties style:column-width="3in"/>
      </style:style>
    "#;
    let body = r#"
      <table:table table:name="NoSplit" table:style-name="TblNoBreak">
        <table:table-column table:style-name="C" table:number-columns-repeated="2"/>
        <table:table-row><table:table-cell><text:p>R1A</text:p></table:table-cell><table:table-cell><text:p>R1B</text:p></table:table-cell></table:table-row>
        <table:table-row table:style-name="RowKeep"><table:table-cell><text:p>R2A</text:p></table:table-cell><table:table-cell><text:p>R2B</text:p></table:table-cell></table:table-row>
        <table:table-row><table:table-cell><text:p>R3A</text:p></table:table-cell><table:table-cell><text:p>R3B</text:p></table:table-cell></table:table-row>
      </table:table>
      <text:p>Between</text:p>
      <table:table table:name="NormalSplit" table:style-name="TblBreakOk">
        <table:table-column table:style-name="C" table:number-columns-repeated="2"/>
        <table:table-row><table:table-cell><text:p>N1</text:p></table:table-cell><table:table-cell><text:p>N2</text:p></table:table-cell></table:table-row>
        <table:table-row table:style-name="RowKeep"><table:table-cell><text:p>N3</text:p></table:table-cell><table:table-cell><text:p>N4</text:p></table:table-cell></table:table-row>
        <table:table-row><table:table-cell><text:p>N5</text:p></table:table-cell><table:table-cell><text:p>N6</text:p></table:table-cell></table:table-row>
      </table:table>
    "#;

    let odt = build_odt(auto_styles, body, None, &[]);
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("import");
    let doc_xml = zip_part(&docx, "word/document.xml");
    // Ensure no duplicate <w:cantSplit/><w:cantSplit/> when both table and row request it.
    assert!(!doc_xml.contains("<w:cantSplit/><w:cantSplit/>"), "must not emit duplicate cantSplit");

    let flow = open_flow(&odt);
    let tables: Vec<_> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 2);
    assert_eq!(
        tables[0].rows.iter().map(|r| r.cant_split).collect::<Vec<_>>(),
        vec![true, true, true],
        "may-break-between-rows=\"false\" must set cantSplit on every row"
    );
    assert_eq!(
        tables[1].rows.iter().map(|r| r.cant_split).collect::<Vec<_>>(),
        vec![false, true, false],
        "control table keeps row-only keep-together semantics"
    );
}

// =========================================================================
// T19 (R12, ODF-T3): リスト 3 欠陥（start-value・入れ子別スタイル・番号ラベル書式）
// =========================================================================
#[test]
fn t19_list_start_value_nested_switch_and_label_format() {
    let auto_styles = r##"
      <text:list-style style:name="NumList">
        <text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix=".">
          <style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
            <style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="0.5in"/>
          </style:list-level-properties>
          <style:text-properties fo:font-weight="bold" fo:color="#C00000"/>
        </text:list-level-style-number>
      </text:list-style>
      <text:list-style style:name="BulList">
        <text:list-level-style-bullet text:level="2" text:bullet-char="◦">
          <style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
            <style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="1in"/>
          </style:list-level-properties>
        </text:list-level-style-bullet>
      </text:list-style>
      <text:list-style style:name="BulListSingleLevel">
        <text:list-level-style-bullet text:level="1" text:bullet-char="▪">
          <style:list-level-properties text:list-level-position-and-space-mode="label-alignment">
            <style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="1in"/>
          </style:list-level-properties>
        </text:list-level-style-bullet>
      </text:list-style>
      <style:style style:name="NumCharStyle" style:family="text">
        <style:text-properties fo:font-style="italic" fo:color="#008000"/>
      </style:style>
      <text:list-style style:name="NumListNamedChar">
        <text:list-level-style-number text:level="1" text:style-name="NumCharStyle" style:num-format="A" style:num-suffix="."/>
      </text:list-style>
    "##;
    let body = r#"
      <text:list text:style-name="NumList">
        <text:list-item>
          <text:p>First item</text:p>
          <text:list text:style-name="BulList">
            <text:list-item><text:p>Nested hollow bullet</text:p></text:list-item>
          </text:list>
          <text:list text:style-name="BulListSingleLevel">
            <text:list-item><text:p>Nested single-level bullet</text:p></text:list-item>
          </text:list>
        </text:list-item>
        <text:list-item text:start-value="5"><text:p>Restarted at five</text:p></text:list-item>
        <text:list-item><text:p>Followed by six</text:p></text:list-item>
      </text:list>
      <text:list text:style-name="NumListNamedChar">
        <text:list-item><text:p>Styled via text:style-name</text:p></text:list-item>
      </text:list>
    "#;

    let odt = build_odt(auto_styles, body, None, &[]);
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("import");
    let num_xml = zip_part(&docx, "word/numbering.xml");
    assert!(num_xml.contains(r#"<w:b/><w:color w:val="C00000"/>"#), "numbered level rPr missing bold+red:\n{num_xml}");
    assert!(num_xml.contains(r#"<w:startOverride w:val="5"/>"#), "startOverride=5 missing:\n{num_xml}");

    let flow = open_flow(&odt);
    let labels = list_labels(&flow);
    let paras: Vec<&FlowParagraph> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(paras.len(), 6);
    let actual: Vec<&str> = paras.iter().map(|p| labels.get(&p.id).map(String::as_str).unwrap_or("")).collect();
    assert_eq!(actual, vec!["1.", "◦", "▪", "5.", "6.", "A."]);

    // Verify bold red run formatting on the numbered level (item 0 and item 3).
    let list_ref = paras[0].list.expect("first item in list");
    let lvl = flow.styles.numbering.level(list_ref.num_id, list_ref.level).expect("level 0");
    assert_eq!(lvl.run.bold, Some(true), "numbered level must be bold");
    assert_eq!(lvl.run.color, Some(Rgb(0xC00000)), "numbered level must be #C00000");

    // Verify named text:style-name formatting on NumListNamedChar (italic + #008000).
    let named_ref = paras[5].list.expect("named char list");
    let named_lvl = flow.styles.numbering.level(named_ref.num_id, named_ref.level).expect("named level 0");
    assert_eq!(named_lvl.run.italic, Some(true), "named list level must inherit italic");
    assert_eq!(named_lvl.run.color, Some(Rgb(0x008000)), "named list level must inherit #008000");

    // Also verify numbered level bold+red survives ODT export -> re-import round-trip.
    let exported = ibis_odf::export_odt_with_media(&flow, &[]).expect("export_odt_with_media");
    let roundtrip = open_flow(&exported);
    let rt_paras: Vec<&FlowParagraph> = roundtrip
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    let rt_ref = rt_paras[0].list.expect("roundtrip list");
    let rt_lvl = roundtrip.styles.numbering.level(rt_ref.num_id, rt_ref.level).expect("roundtrip level 0");
    assert_eq!(rt_lvl.run.bold, Some(true));
    assert_eq!(rt_lvl.run.color, Some(Rgb(0xC00000)));
}

// =========================================================================
// T20 (R12, ODF-T3): リスト境界系（continue-numbering, list-header, start-value="1", 3 階層混在）
// =========================================================================
#[test]
fn t20_list_boundaries_continue_header_3level() {
    let auto_styles = r#"
      <text:list-style style:name="LNum">
        <text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/>
      </text:list-style>
      <text:list-style style:name="LBul">
        <text:list-level-style-bullet text:level="2" text:bullet-char="◦"/>
      </text:list-style>
      <text:list-style style:name="LAlpha">
        <text:list-level-style-number text:level="3" style:num-format="a" style:num-suffix=")"/>
      </text:list-style>
    "#;
    let body = r#"
      <text:list text:style-name="LNum">
        <text:list-header><text:p>List title without number</text:p></text:list-header>
        <text:list-item>
          <text:p>Item one</text:p>
          <text:list text:style-name="LBul">
            <text:list-item>
              <text:p>Level two bullet</text:p>
              <text:list text:style-name="LAlpha">
                <text:list-item><text:p>Level three alpha a</text:p></text:list-item>
                <text:list-item><text:p>Level three alpha b</text:p></text:list-item>
              </text:list>
            </text:list-item>
          </text:list>
        </text:list-item>
        <text:list-item><text:p>Item two</text:p></text:list-item>
      </text:list>
      <text:p>Separator paragraph</text:p>
      <text:list text:style-name="LNum" text:continue-numbering="true">
        <text:list-item><text:p>Continued three</text:p></text:list-item>
        <text:list-item text:start-value="1"><text:p>Explicit reset to one</text:p></text:list-item>
        <text:list-item><text:p>After reset two</text:p></text:list-item>
      </text:list>
      <text:list text:style-name="LNum" text:continue-numbering="false">
        <text:list-item><text:p>Fresh list one</text:p></text:list-item>
      </text:list>
    "#;

    let odt = build_odt(auto_styles, body, None, &[]);
    let flow = open_flow(&odt);
    let labels = list_labels(&flow);
    let actual: Vec<(String, String)> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some((
                labels.get(&p.id).cloned().unwrap_or_default(),
                para_text(p),
            )),
            _ => None,
        })
        .collect();

    assert_eq!(
        actual,
        vec![
            ("".into(), "List title without number".into()),
            ("1.".into(), "Item one".into()),
            ("◦".into(), "Level two bullet".into()),
            ("a)".into(), "Level three alpha a".into()),
            ("b)".into(), "Level three alpha b".into()),
            ("2.".into(), "Item two".into()),
            ("".into(), "Separator paragraph".into()),
            ("3.".into(), "Continued three".into()),
            ("1.".into(), "Explicit reset to one".into()),
            ("2.".into(), "After reset two".into()),
            ("1.".into(), "Fresh list one".into()),
        ]
    );
}

// =========================================================================
// T21 (R13, ODF-T4): 変更履歴（<text:deletion> 内の <text:h>・複数 <text:p>・書式保持）
// =========================================================================
#[test]
fn t21_tracked_deletion_heading_multi_paragraphs_and_formatting() {
    let auto_styles = r##"
      <style:style style:name="TBold" style:family="text">
        <style:text-properties fo:font-weight="bold" fo:color="#0000FF"/>
      </style:style>
    "##;
    let body = r#"
      <text:tracked-changes>
        <text:changed-region text:id="d_block">
          <text:deletion>
            <office:change-info>
              <dc:creator>Reviewer</dc:creator>
              <dc:date>2026-12-01T10:00:00Z</dc:date>
            </office:change-info>
            <text:h text:outline-level="2">DeletedHeading</text:h>
            <text:p>Deleted <text:span text:style-name="TBold">ParaOne</text:span></text:p>
            <text:p>DeletedParaTwo</text:p>
          </text:deletion>
        </text:changed-region>
        <text:changed-region text:id="d_inline">
          <text:deletion>
            <office:change-info>
              <dc:creator>Editor</dc:creator>
              <dc:date>2026-12-02T11:30:00Z</dc:date>
            </office:change-info>
            <text:p>removed <text:span text:style-name="TBold">boldword</text:span></text:p>
          </text:deletion>
        </text:changed-region>
        <text:changed-region text:id="d_cycle">
          <text:deletion>
            <office:change-info><dc:creator>Guard</dc:creator><dc:date>2026-12-03T00:00:00Z</dc:date></office:change-info>
            <text:p>Safe<text:change text:change-id="d_cycle"/></text:p>
          </text:deletion>
        </text:changed-region>
      </text:tracked-changes>
      <text:p>Before</text:p>
      <text:p><text:change text:change-id="d_block"/></text:p>
      <text:p>Inline <text:change text:change-id="d_inline"/> tail</text:p>
      <text:change text:change-id="d_block"/>
      <text:p>Intro <text:change text:change-id="d_block"/> Outro</text:p>
      <text:p><text:change text:change-id="d_cycle"/></text:p>
    "#;

    let odt = build_odt(auto_styles, body, None, &[]);
    let flow = open_flow(&odt);
    let paras: Vec<&FlowParagraph> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();

    // Expected paragraphs:
    // 0: Before
    // 1..=3: DeletedHeading, Deleted ParaOne, DeletedParaTwo (from <text:p><text:change/></text:p>)
    // 4: Inline removed boldword tail (inline deletion preserving bold span)
    // 5..=7: DeletedHeading, Deleted ParaOne, DeletedParaTwo (from block-level <text:change/>)
    // 8..=12: Intro (deleted mark), DeletedHeading, Deleted ParaOne, DeletedParaTwo, Outro (normal)
    // 13: Safe (cyclic reference guarded without panic/overflow)
    let texts: Vec<String> = paras.iter().map(|p| para_text(p)).collect();
    assert_eq!(
        texts,
        vec![
            "Before",
            "DeletedHeading",
            "Deleted ParaOne",
            "DeletedParaTwo",
            // The space before "tail" collapses with the one before the deletion (ODF 1.3 §6.1.2: the deletion's text is in its region, not in the
            // paragraph): Word 365 shows "Inline tail" with one space (#249 T24, Windows 2026-12-16), which is this paragraph with the deletion accepted.
            "Inline removed boldwordtail",
            "DeletedHeading",
            "Deleted ParaOne",
            "DeletedParaTwo",
            "Intro ",
            "DeletedHeading",
            "Deleted ParaOne",
            "DeletedParaTwo",
            "Outro",
            "Safe",
        ]
    );
    let accepted: String = paras[4].runs.iter().filter(|r| r.revision.is_none()).filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None }).collect();
    assert_eq!(accepted, "Inline tail", "one space where the deletion was");
    assert_eq!(paras[8].mark_revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Delete));
    assert!(paras[12].mark_revision.is_none());

    // Verify deleted heading keeps Heading2 / outline level and Delete revision on runs + mark.
    for &idx in &[1usize, 5usize] {
        let p = paras[idx];
        assert_eq!(p.style.as_deref(), Some("Heading2"), "deleted heading must keep Heading2");
        assert_eq!(p.mark_revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Delete));
        assert_eq!(p.mark_revision.as_ref().map(|r| r.author.as_str()), Some("Reviewer"));
        assert!(p.runs.iter().all(|r| r.revision.as_ref().map(|v| &v.kind) == Some(&RevisionKind::Delete)));
    }

    // Verify Deleted ParaOne keeps bold+blue span formatting and Delete revision.
    for &idx in &[2usize, 6usize] {
        let p = paras[idx];
        assert_eq!(p.mark_revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Delete));
        let bold_run = p
            .runs
            .iter()
            .find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "ParaOne"))
            .expect("ParaOne span run");
        assert!(bold_run.style.bold, "deleted bold span must remain bold");
        assert_eq!(bold_run.style.color, Rgb(0x0000FF));
        assert_eq!(bold_run.revision.as_ref().map(|v| &v.kind), Some(&RevisionKind::Delete));
    }

    // Verify DeletedParaTwo is a separate deleted paragraph.
    for &idx in &[3usize, 7usize] {
        assert_eq!(paras[idx].mark_revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Delete));
        assert!(paras[idx].runs.iter().all(|r| r.revision.as_ref().map(|v| &v.kind) == Some(&RevisionKind::Delete)));
    }

    // Verify inline deletion preserves bold run formatting inside the single paragraph.
    let inline_bold = paras[4]
        .runs
        .iter()
        .find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "boldword"))
        .expect("inline deleted boldword run");
    assert!(inline_bold.style.bold);
    assert_eq!(inline_bold.revision.as_ref().map(|v| &v.kind), Some(&RevisionKind::Delete));
    assert_eq!(inline_bold.revision.as_ref().map(|v| v.author.as_str()), Some("Editor"));
}

/// T21c (#249, Windows 2026-12-16): a paragraph whose mark is deleted is written as ODF has it, the break between it and the next paragraph inside a `text:deletion`,
/// not in an attribute of ibisOffice's own that Word does not read (the 5 paragraphs of T21's document came out as 14 in Word, 9 of them empty). Read back, the
/// paragraphs, their styles, their text and which marks are deleted are as before.
#[test]
fn t21c_a_deleted_paragraph_mark_is_an_odf_deletion_of_the_break() {
    let body = r#"
      <text:tracked-changes>
        <text:changed-region text:id="d_block">
          <text:deletion>
            <office:change-info><dc:creator>Reviewer</dc:creator><dc:date>2026-12-01T10:00:00Z</dc:date></office:change-info>
            <text:h text:outline-level="2">DeletedHeading</text:h>
            <text:p>DeletedParaOne</text:p>
          </text:deletion>
        </text:changed-region>
      </text:tracked-changes>
      <text:p>Before</text:p>
      <text:p>Intro <text:change text:change-id="d_block"/> Outro</text:p>
      <text:h text:outline-level="1">Kept heading</text:h>
      <text:p>After</text:p>
    "#;
    let odt = build_odt("", body, None, &[]);
    let opened = ibis_odf::open(odt.to_vec()).expect("open ODT");
    let flow = opened.presentation.flow.as_ref().expect("flow");
    let shape = |doc: &FlowDocument| -> Vec<(String, Option<String>, Option<(RevisionKind, String)>)> {
        doc.body
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
            // No style and the default style (Normal) are one: the writer names the default paragraph style (`Standard`) as ODF does.
            .map(|p| (para_text(p), p.style.clone().filter(|s| s != "Normal"), p.mark_revision.as_ref().map(|r| (r.kind.clone(), r.author.clone()))))
            .collect()
    };
    let before = shape(flow);
    let deleted_marks = before.iter().filter(|(_, _, m)| m.as_ref().is_some_and(|(k, _)| *k == RevisionKind::Delete)).count();
    assert_eq!(deleted_marks, 3, "Intro, DeletedHeading and DeletedParaOne have their marks deleted: {before:?}");

    let exported = ibis_odf::export_odt_with_media(flow, &opened.presentation.media).expect("export_odt_with_media");
    let content = zip_part(&exported, "content.xml");
    assert!(!content.contains("ibis:mark-deleted"), "a deleted mark in ibisOffice's own attribute:\n{content}");
    // One paragraph of the text for the paragraphs joined by the 3 deleted breaks (Intro .. Outro), the others as they were: 4 in all, as Word reads it.
    let body_xml = &content[content.find("<office:text").unwrap()..];
    let tracked_end = body_xml.find("</text:tracked-changes>").map_or(0, |at| at + "</text:tracked-changes>".len());
    let paragraphs = body_xml[tracked_end..].matches("<text:p ").count() + body_xml[tracked_end..].matches("<text:h ").count();
    assert_eq!(paragraphs, 4, "{content}");
    // Each deleted break: a deletion of two empty paragraphs, in the styles of the paragraphs on either side of it.
    let breaks = content.matches("</office:change-info><text:p text:style-name=").count() + content.matches("</office:change-info><text:h text:style-name=").count();
    assert_eq!(breaks, 3, "{content}");

    let reopened = open_flow(&exported);
    assert_eq!(shape(&reopened), before);
}

/// The start tag of the paragraph of the text (`text:p` or `text:h`) the body of `content` has `text` in, past the tracked changes.
fn tag_with(content: &str, text: &str) -> String {
    let body = &content[content.find("</text:tracked-changes>").or_else(|| content.find("<office:text")).unwrap()..];
    let at = body.find(text).unwrap_or_else(|| panic!("{text} is not in the body:\n{content}"));
    let start = body[..at].rfind("<text:p ").into_iter().chain(body[..at].rfind("<text:h ")).max().unwrap_or_else(|| panic!("no paragraph before {text}"));
    body[start..start + body[start..].find('>').unwrap() + 1].to_string()
}

/// T21d (#249 T24 on Windows 2026-12-16): the paragraph that stays after removed ones keeps its own kind and style. Word joins a paragraph whose mark is
/// deleted to the next one, which keeps its mark; written in the removed heading's `text:h` and style, Word showed "Inline tail" and "Intro Outro" as headings.
/// A removed heading (and a removed heading and paragraph) before a paragraph of a style of its own, before a plain one, before a heading, in a table's cell, and
/// in a list (which stays as it was: paragraphs of a list are not joined).
#[test]
fn t21d_the_paragraph_that_stays_keeps_its_kind_and_style() {
    let auto_styles = r#"
      <style:style style:name="PKept" style:family="paragraph"><style:paragraph-properties fo:margin-left="0.5in"/></style:style>
      <style:style style:name="L1" style:family="list"/>
    "#;
    let body = r#"
      <text:tracked-changes>
        <text:changed-region text:id="d_h">
          <text:deletion>
            <office:change-info><dc:creator>Reviewer</dc:creator><dc:date>2026-12-01T10:00:00Z</dc:date></office:change-info>
            <text:h text:outline-level="2">RemovedHeading</text:h>
          </text:deletion>
        </text:changed-region>
        <text:changed-region text:id="d_h2">
          <text:deletion>
            <office:change-info><dc:creator>Reviewer</dc:creator><dc:date>2026-12-01T10:00:00Z</dc:date></office:change-info>
            <text:h text:outline-level="2">RemovedTwo</text:h>
            <text:p>RemovedPara</text:p>
          </text:deletion>
        </text:changed-region>
      </text:tracked-changes>
      <text:p>Before</text:p>
      <text:p><text:change text:change-id="d_h"/></text:p>
      <text:p text:style-name="PKept">BodyTail</text:p>
      <text:change text:change-id="d_h2"/>
      <text:p>OutroTail</text:p>
      <text:p><text:change text:change-id="d_h"/></text:p>
      <text:h text:outline-level="1">TopTail</text:h>
      <table:table table:name="T1"><table:table-column/><table:table-row><table:table-cell>
        <text:p><text:change text:change-id="d_h"/></text:p>
        <text:p>CellTail</text:p>
      </table:table-cell></table:table-row></table:table>
      <text:list text:style-name="L1"><text:list-item><text:p><text:change text:change-id="d_h"/></text:p></text:list-item><text:list-item><text:p>ItemTail</text:p></text:list-item></text:list>
    "#;
    let odt = build_odt(auto_styles, body, None, &[]);
    let opened = ibis_odf::open(odt.to_vec()).expect("open ODT");
    let flow = opened.presentation.flow.as_ref().expect("flow");
    let exported = ibis_odf::export_odt_with_media(flow, &opened.presentation.media).expect("export_odt_with_media");
    let content = zip_part(&exported, "content.xml");
    let style_of = |tag: &str| tag.split("text:style-name=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
    // What the paragraphs that stay were written as when nothing was removed before them: Before (the default), and in the same document a paragraph of PKept.
    let plain = style_of(&tag_with(&content, "Before"));
    let mut wrong = Vec::new();
    for (text, heading) in [("BodyTail", None), ("OutroTail", None), ("TopTail", Some("1")), ("CellTail", None), ("ItemTail", None)] {
        let tag = tag_with(&content, text);
        let want_kind = if heading.is_some() { "<text:h " } else { "<text:p " };
        if !tag.starts_with(want_kind) || heading.is_some_and(|n| !tag.contains(&format!(r#"text:outline-level="{n}""#))) {
            wrong.push(format!("{text}: {tag}"));
        }
        // The style of the paragraph that stays, not of the removed heading.
        if heading.is_none() && text != "BodyTail" && text != "CellTail" && text != "ItemTail" && style_of(&tag) != plain {
            wrong.push(format!("{text}: style {} where the paragraph's own is {plain}: {tag}", style_of(&tag)));
        }
    }
    assert!(wrong.is_empty(), "{}\n{content}", wrong.join("\n"));

    // Read back: the paragraphs that stay have their own style and kind; the removed ones theirs, their marks deleted.
    let reopened = open_flow(&exported);
    let paras: Vec<&FlowParagraph> = reopened.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect();
    let find = |t: &str| paras.iter().find(|p| para_text(p).contains(t)).copied().unwrap_or_else(|| panic!("{t} is not read back"));
    for t in ["BodyTail", "OutroTail"] {
        assert!(!find(t).style.as_deref().is_some_and(|s| s.starts_with("Heading")), "{t}: {:?}", find(t).style);
        assert!(find(t).mark_revision.is_none(), "{t}");
    }
    assert_eq!(find("TopTail").style.as_deref(), Some("Heading1"));
    assert_eq!(find("RemovedHeading").style.as_deref(), Some("Heading2"));
    let body_kept = find("BodyTail");
    let first_kept = flow.body.iter().find_map(|b| if let Block::Paragraph(p) = b { para_text(p).contains("BodyTail").then_some(p) } else { None }).unwrap();
    // No style and the default style (Normal) are one (the writer names the default `Standard`, as in T21c).
    let normal = |s: &Option<String>| s.clone().filter(|s| s != "Normal");
    assert_eq!(normal(&body_kept.style), normal(&first_kept.style), "BodyTail keeps the style PKept gave it");
    assert_eq!(body_kept.left, first_kept.left, "BodyTail keeps its indent");
}

// =========================================================================
// T22 (R13, ODF-T4): LibreOffice コメント loext:resolved / loext:parent-name + ibis:done/parent 非退行
// =========================================================================
#[test]
fn t22_libreoffice_comments_resolved_and_parent_name() {
    let body = r#"
      <text:p>
        Sentence with comments.
        <office:annotation office:name="c1" loext:resolved="true">
          <dc:creator>Alice</dc:creator>
          <dc:date>2026-12-01T09:00:00Z</dc:date>
          <text:p>Resolved LibreOffice comment</text:p>
        </office:annotation>
        <office:annotation office:name="c2" loext:parent-name="c1" loext:resolved="false">
          <dc:creator>Bob</dc:creator>
          <dc:date>2026-12-01T10:00:00Z</dc:date>
          <text:p>Reply via loext:parent-name</text:p>
        </office:annotation>
        <office:annotation office:name="c3" ibis:done="true">
          <dc:creator>Carol</dc:creator>
          <dc:date>2026-12-01T11:00:00Z</dc:date>
          <text:p>Resolved ibis comment</text:p>
        </office:annotation>
        <office:annotation office:name="c4" ibis:parent="c3">
          <dc:creator>Dave</dc:creator>
          <dc:date>2026-12-01T12:00:00Z</dc:date>
          <text:p>Reply via ibis:parent</text:p>
        </office:annotation>
      </text:p>
    "#;

    let odt = build_odt("", body, None, &[]);
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("import");
    let ext_xml = zip_part(&docx, "word/commentsExtended.xml");
    assert!(ext_xml.contains(r#"w15:done="1""#), "commentsExtended must contain w15:done=\"1\":\n{ext_xml}");
    assert!(ext_xml.contains("w15:paraIdParent="), "commentsExtended must contain w15:paraIdParent:\n{ext_xml}");

    let flow = open_flow(&odt);
    assert_eq!(flow.comments.len(), 4);

    assert_eq!(flow.comments[0].author, "Alice");
    assert!(flow.comments[0].done, "loext:resolved=\"true\" must set done=true");
    assert_eq!(flow.comments[0].parent, None);

    assert_eq!(flow.comments[1].author, "Bob");
    assert!(!flow.comments[1].done, "loext:resolved=\"false\" must set done=false");
    assert_eq!(flow.comments[1].parent, Some(flow.comments[0].id), "loext:parent-name must link to parent comment id");

    assert_eq!(flow.comments[2].author, "Carol");
    assert!(flow.comments[2].done, "ibis:done=\"true\" non-regression");
    assert_eq!(flow.comments[2].parent, None);

    assert_eq!(flow.comments[3].author, "Dave");
    assert!(!flow.comments[3].done);
    assert_eq!(flow.comments[3].parent, Some(flow.comments[2].id), "ibis:parent non-regression");
}

// =========================================================================
// T23 (R15): 既存 ODT 非退行（見出し継承・段落罫線/網掛け/小数点タブ/リーダー・HF/ローマ数字頁番号/脚注/文末脚注）
// =========================================================================
#[test]
fn t23_odt_non_regression_headings_tabs_borders_hf_notes() {
    let styles_xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
  <office:styles>
    <style:style style:name="Standard" style:family="paragraph">
      <style:text-properties fo:font-size="11pt" style:font-name="Liberation Serif"/>
    </style:style>
    <style:style style:name="Heading" style:family="paragraph" style:parent-style-name="Standard">
      <style:text-properties fo:font-weight="bold" fo:color="#1F4E79"/>
    </style:style>
    <style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:parent-style-name="Heading">
      <style:text-properties fo:font-size="18pt"/>
    </style:style>
  </office:styles>
  <office:automatic-styles>
    <style:page-layout style:name="PL1">
      <style:page-layout-properties fo:page-width="8.5in" fo:page-height="11in"
        fo:margin-top="1in" fo:margin-bottom="1in" fo:margin-left="1in" fo:margin-right="1in"
        style:num-format="I"/>
    </style:page-layout>
  </office:automatic-styles>
  <office:master-styles>
    <style:master-page style:name="Standard" style:page-layout-name="PL1">
      <style:header><text:p>Running Header</text:p></style:header>
      <style:footer><text:p>Page <text:page-number>V</text:page-number></text:p></style:footer>
    </style:master-page>
  </office:master-styles>
</office:document-styles>"##;

    let auto_styles = r##"
      <style:style style:name="PBorderTab" style:family="paragraph" style:parent-style-name="Standard">
        <style:paragraph-properties fo:border-bottom="1pt solid #336699" fo:background-color="#F2F2F2">
          <style:tab-stops>
            <style:tab-stop style:position="4in" style:type="char" style:char="." style:leader-style="dotted" style:leader-text="."/>
          </style:tab-stops>
        </style:paragraph-properties>
      </style:style>
    "##;
    let body = r#"
      <text:h text:style-name="Heading_20_1" text:outline-level="1">Inherited Heading</text:h>
      <text:p text:style-name="PBorderTab">Price<text:tab/>123.45</text:p>
      <text:p>
        Body with notes
        <text:note text:id="ftn1" text:note-class="footnote">
          <text:note-citation>1</text:note-citation>
          <text:note-body><text:p>Footnote text</text:p></text:note-body>
        </text:note>
        and endnote
        <text:note text:id="edn1" text:note-class="endnote">
          <text:note-citation>i</text:note-citation>
          <text:note-body><text:p>Endnote text</text:p></text:note-body>
        </text:note>.
      </text:p>
    "#;

    let odt = build_odt(auto_styles, body, Some(styles_xml), &[]);
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("import");
    let doc_xml = zip_part(&docx, "word/document.xml");
    assert!(doc_xml.contains(r#"w:fmt="upperRoman""#), "Roman page number format must remain intact");

    let flow = open_flow(&odt);
    let paras: Vec<&FlowParagraph> = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(paras.len(), 3);

    // Heading inheritance: bold + #1F4E79 inherited from Heading, 18pt from Heading 1.
    assert!(paras[0].runs[0].style.bold, "Heading 1 inherits bold from Heading");
    assert_eq!(paras[0].runs[0].style.color, Rgb(0x1F4E79));
    assert_eq!(paras[0].runs[0].style.size, 1800);

    // Paragraph border, shading, decimal tab stop with dot leader.
    assert!(paras[1].direct.borders[2].is_some(), "bottom paragraph border");
    assert_eq!(paras[1].direct.shading, Some(Some(Rgb(0xF2F2F2))));
    assert!(
        paras[1].direct.tabs.iter().any(|t| t.stop.as_ref().is_some_and(|s| s.leader == TabLeader::Dot)),
        "dot leader tab stop must be preserved"
    );

    // Header, footer, footnote, endnote.
    assert!(!flow.header.is_empty(), "header must be preserved");
    assert!(!flow.footer.is_empty(), "footer must be preserved");
    assert_eq!(flow.footnotes.len(), 1, "footnote must be preserved");
    assert_eq!(flow.endnotes.len(), 1, "endnote must be preserved");

    // Written to ODT again, one `text:p` in each `text:note-body`, as the file had: not the empty paragraph after it that the note has when read as Word reads an .odt
    // (Word 365's run of #249 T24, 2026-12-16). Read again, the note is as it was.
    let written = ibis_odf::export_odt(&flow).expect("written to ODT");
    let content = zip_part(&written, "content.xml");
    for body in content.split("<text:note-body>").skip(1).map(|rest| rest.split("</text:note-body>").next().unwrap_or("")) {
        assert_eq!(body.matches("<text:p").count(), 1, "one paragraph in the note's body: {body}");
    }
    let again = open_flow(&written);
    for (what, before, after) in [("footnote", &flow.footnotes, &again.footnotes), ("endnote", &flow.endnotes, &again.endnotes)] {
        assert_eq!(after[0].blocks.len(), before[0].blocks.len(), "{what}: as many paragraphs read again");
    }
}

// =========================================================================
// T21b (#249 review): 削除履歴の 1 万段鎖・40 段 DAG（2^40）で再帰溢れ・指数爆発しない
// =========================================================================
#[test]
fn t21b_tracked_deletion_chain_and_dag_no_recursion_blowup() {
    use std::fmt::Write as _;

    // 1. 10,000-step chain (inline + block): d0 -> d1 -> ... -> d9999
    //    Tested through all 3 entry points: inline (<text:p>), block (<table:table-cell> / <text:p> block-del), and body_blocks (<office:text>).
    let mut chain_regions = String::with_capacity(2_000_000);
    for i in 0..10_000usize {
        if i + 1 < 10_000 {
            let _ = write!(
                chain_regions,
                r#"<text:changed-region text:id="ic{i}"><text:deletion><office:change-info><dc:creator>A</dc:creator></office:change-info><text:p>IC{i}<text:change text:change-id="ic{}"/></text:p></text:deletion></text:changed-region>"#,
                i + 1
            );
            let _ = write!(
                chain_regions,
                r#"<text:changed-region text:id="bc{i}"><text:deletion><office:change-info><dc:creator>A</dc:creator></office:change-info><text:h text:outline-level="2">BH{i}</text:h><text:change text:change-id="bc{}"/></text:deletion></text:changed-region>"#,
                i + 1
            );
        } else {
            let _ = write!(
                chain_regions,
                r#"<text:changed-region text:id="ic{i}"><text:deletion><office:change-info><dc:creator>A</dc:creator></office:change-info><text:p>IC_LEAF</text:p></text:deletion></text:changed-region>"#
            );
            let _ = write!(
                chain_regions,
                r#"<text:changed-region text:id="bc{i}"><text:deletion><office:change-info><dc:creator>A</dc:creator></office:change-info><text:h text:outline-level="2">BH_LEAF</text:h></text:deletion></text:changed-region>"#
            );
        }
    }
    let chain_body = format!(
        r#"<text:tracked-changes>{chain_regions}</text:tracked-changes>
        <text:p>InlineEntry <text:change text:change-id="ic0"/> end</text:p>
        <text:p><text:change text:change-id="bc0"/></text:p>
        <table:table><table:table-column/><table:table-row><table:table-cell>
          <text:change text:change-id="bc0"/>
          <text:p>CellInline <text:change text:change-id="ic0"/></text:p>
        </table:table-cell></table:table-row></table:table>
        <text:change text:change-id="bc0"/>"#
    );
    let chain_odt = build_odt("", &chain_body, None, &[]);
    let chain_docx = ibis_odf::import_odt_to_docx_bytes(&chain_odt).expect("10,000-step chain must not overflow stack");
    let chain_xml = zip_part(&chain_docx, "word/document.xml");
    assert!(chain_xml.len() < 32_768, "10,000-step chain must stay O(1) depth, got {} bytes", chain_xml.len());
    assert!(chain_xml.contains("IC0") && !chain_xml.contains("IC1"), "nested inline chain change must be ignored");
    assert!(chain_xml.contains("BH0") && !chain_xml.contains("BH1"), "nested block chain change must be ignored");

    // 2. 40-level 2^40 DAG (inline + block): g0 -> 2x g1 -> 4x g2 -> ... -> 2^40 x g40
    //    Tested through all 3 entry points: inline, block (cell + paragraph split), and body_blocks.
    let mut dag_regions = String::new();
    for i in 0..40usize {
        let next = i + 1;
        let _ = write!(
            dag_regions,
            r#"<text:changed-region text:id="idag{i}"><text:deletion><office:change-info><dc:creator>D</dc:creator></office:change-info><text:p>ID{i}<text:change text:change-id="idag{next}"/><text:change text:change-id="idag{next}"/></text:p></text:deletion></text:changed-region>"#
        );
        let _ = write!(
            dag_regions,
            r#"<text:changed-region text:id="bdag{i}"><text:deletion><office:change-info><dc:creator>D</dc:creator></office:change-info><text:h text:outline-level="2">BD{i}</text:h><text:change text:change-id="bdag{next}"/><text:change text:change-id="bdag{next}"/></text:deletion></text:changed-region>"#
        );
    }
    dag_regions.push_str(
        r#"<text:changed-region text:id="idag40"><text:deletion><office:change-info><dc:creator>D</dc:creator></office:change-info><text:p>ID_LEAF</text:p></text:deletion></text:changed-region>
           <text:changed-region text:id="bdag40"><text:deletion><office:change-info><dc:creator>D</dc:creator></office:change-info><text:h text:outline-level="2">BD_LEAF</text:h></text:deletion></text:changed-region>"#,
    );
    let dag_body = format!(
        r#"<text:tracked-changes>{dag_regions}</text:tracked-changes>
        <text:p>DagInline <text:change text:change-id="idag0"/> end</text:p>
        <text:p><text:change text:change-id="bdag0"/></text:p>
        <table:table><table:table-column/><table:table-row><table:table-cell>
          <text:change text:change-id="bdag0"/>
          <text:p>DagCellInline <text:change text:change-id="idag0"/></text:p>
        </table:table-cell></table:table-row></table:table>
        <text:change text:change-id="bdag0"/>"#
    );
    let dag_odt = build_odt("", &dag_body, None, &[]);
    let dag_docx = ibis_odf::import_odt_to_docx_bytes(&dag_odt).expect("40-level 2^40 DAG must not blow up");
    let dag_xml = zip_part(&dag_docx, "word/document.xml");
    assert!(dag_xml.len() < 32_768, "40-level DAG must stay small, got {} bytes", dag_xml.len());
    assert!(dag_xml.contains("ID0") && !dag_xml.contains("ID1") && !dag_xml.contains("ID_LEAF"));
    assert!(dag_xml.contains("BD0") && !dag_xml.contains("BD1") && !dag_xml.contains("BD_LEAF"));
    // Verify valid OOXML open without nested <w:del> or panic.
    let flow = open_flow(&dag_odt);
    assert!(!flow.body.is_empty());
}

// =========================================================================
// T29 (#249 ODF-T5): 書式変更履歴（文字・段落・表・セクション頁・文書頁）の双方向往復＋odt_unkept 空確認
// =========================================================================
#[test]
fn t29_format_changes_para_table_section_doc_roundtrip() {
    use ibis_doc_model::flow::{FlowAlign, PageRevision, ParaRevision, Revision, RowHeight, SectionSetup, TableRevision};
    use ibis_doc_model::{EmuSize, LineNumberRestart, LineNumbers, PageSetup, PageVAlign, ParaFormat, RunFormat};

    // Start from a synthetic ODT with 2 sections, a paragraph, and a 2x2 table.
    let styles_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
  <office:automatic-styles>
    <style:page-layout style:name="PL1">
      <style:page-layout-properties fo:page-width="8.5in" fo:page-height="11in"
        fo:margin-top="1in" fo:margin-bottom="1in" fo:margin-left="1in" fo:margin-right="1in"/>
    </style:page-layout>
  </office:automatic-styles>
  <office:master-styles>
    <style:master-page style:name="Standard" style:page-layout-name="PL1"/>
  </office:master-styles>
</office:document-styles>"#;
    let auto_styles = r#"
      <style:style style:name="T1" style:family="table"><style:table-properties style:width="6in" table:align="left"/></style:style>
      <style:style style:name="C1" style:family="table-column"><style:table-column-properties style:column-width="3in"/></style:style>
    "#;
    let body = r#"
      <text:p>Section one paragraph</text:p>
      <table:table table:name="Tbl1" table:style-name="T1">
        <table:table-column table:style-name="C1" table:number-columns-repeated="2"/>
        <table:table-row><table:table-cell><text:p>A1</text:p></table:table-cell><table:table-cell><text:p><draw:custom-shape draw:name="CellShape" svg:width="1cm" svg:height="1cm"><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>B1</text:p></table:table-cell></table:table-row>
        <table:table-row><table:table-cell><text:p>A2</text:p></table:table-cell><table:table-cell><text:p>B2</text:p></table:table-cell></table:table-row>
      </table:table>
      <text:p>Section two paragraph</text:p>
    "#;
    let base_odt = build_odt(auto_styles, body, Some(styles_xml), &[]);
    let mut doc = (*open_flow(&base_odt)).clone();

    // 1. Add run format revision (w:rPrChange), paragraph format revision (w:pPrChange), and section 0 page_revision (w:sectPrChange).
    let mut sec0_before_page = PageSetup::ooxml_default();
    sec0_before_page.size = EmuSize::new(11 * 914_400, 8_500 * 914_400 / 1000); // landscape 11 x 8.5 in
    sec0_before_page.left = 720 * 635; // 0.5 in
    sec0_before_page.right = 720 * 635;
    sec0_before_page.gutter = 180 * 635;
    sec0_before_page.columns.count = 2;
    sec0_before_page.columns.space = 360 * 635;

    if let Block::Paragraph(p0) = &mut doc.body[0] {
        p0.runs[0].revision = Some(Revision {
            kind: RevisionKind::Format(RunFormat { bold: Some(true), color: Some(Rgb(0xAA0000)), ..RunFormat::default() }),
            author: "RunEditor".into(),
            date: "2026-12-10T08:00:00Z".into(), also: None,
        });
        p0.format_revision = Some(ParaRevision {
            style: Some("Heading1".into()),
            direct: ParaFormat {
                align: Some(FlowAlign::Center),
                left: Some(720 * 635),
                before: Some(240 * 635),
                shading: Some(Some(Rgb(0xFFEECC))),
                ..ParaFormat::default()
            },
            author: "ParaEditor".into(),
            date: "2026-12-11T09:00:00Z".into(),
        });
        p0.section = Some(std::sync::Arc::new(SectionSetup {
            page: doc.page,
            restart_numbering: false,
            page_number_format: None,
            page_chapter: None,
            title_page: false,
            parts: Default::default(),
            page_revision: Some(PageRevision {
                before: sec0_before_page,
                author: "SecEditor".into(),
                date: "2026-12-12T10:00:00Z".into(),
            }),
        }));
    } else {
        panic!("expected paragraph 0");
    }

    // 2. Add table format revision (w:tblPrChange + w:tblGridChange + w:trPrChange + w:tcPrChange).
    if let Block::Table(t) = &mut doc.body[1] {
        let mut before_tbl = t.format_snapshot();
        before_tbl.align = FlowAlign::Center;
        before_tbl.columns = vec![2 * 1440 * 635, 4 * 1440 * 635]; // 2in, 4in (changed from 3in, 3in)
        before_tbl.rows[0].cant_split = true;
        before_tbl.rows[0].height = RowHeight::Exact(720 * 635);
        before_tbl.rows[0].cells[0].shading = Some(Rgb(0xDDEEFF));
        t.rows[1].cant_split = true; // `(Some(npr), None)` trPrChange case: before row 1 had no trPr
        t.format_revision = Some(TableRevision {
            before: Box::new(before_tbl),
            author: "TblEditor".into(),
            date: "2026-12-13T11:00:00Z".into(),
        });
    } else {
        panic!("expected table 1");
    }

    // 3. Add document-level page revision (last section w:sectPrChange).
    let mut doc_before_page = PageSetup::ooxml_default();
    doc_before_page.size = EmuSize::new(11_906 * 635, 16_838 * 635); // A4
    doc_before_page.top = 1080 * 635;
    doc_before_page.bottom = 1080 * 635;
    doc_before_page.header = 540 * 635;
    doc_before_page.footer = 540 * 635;
    doc_before_page.gutter = 360 * 635;
    doc_before_page.v_align = PageVAlign::Center;
    doc_before_page.first_page = 3;
    doc_before_page.line_numbers = Some(LineNumbers {
        count_by: 5,
        start: 1,
        distance: 360 * 635,
        restart: LineNumberRestart::NewPage,
    });
    doc.page_revision = Some(PageRevision {
        before: doc_before_page,
        author: "DocPageEditor".into(),
        date: "2026-12-14T12:00:00Z".into(),
    });

    // odt_unkept must now report ZERO unkept features for format-changes!
    assert!(
        ibis_odf::odt_unkept(&doc).is_empty(),
        "ODF-T5: odt_unkept must be empty for format-changes, got {:?}",
        ibis_odf::odt_unkept(&doc)
    );

    // Export to ODT, verify XML well-formedness, and round-trip back to FlowDocument.
    let exported = ibis_odf::export_odt_with_media(&doc, &[]).expect("export_odt_with_media");
    let exp_content = zip_part(&exported, "content.xml");
    roxmltree::Document::parse(&exp_content).expect("well-formed exported content.xml");
    assert!(exp_content.contains("<ibis:before-para"), "expected <ibis:before-para>");
    assert!(exp_content.contains("<ibis:before-table>"), "expected <ibis:before-table>");
    assert!(exp_content.contains("<ibis:before-page"), "expected <ibis:before-page>");

    let rt = open_flow(&exported);

    // Verify paragraph 0: run format revision, paragraph format revision, AND section 0 page revision all survived!
    let Block::Paragraph(rt_p0) = &rt.body[0] else { panic!("rt para 0") };
    assert_eq!(rt_p0.runs[0].revision.as_ref().map(|r| r.author.as_str()), Some("RunEditor"));
    let p_rev = rt_p0.format_revision.as_ref().expect("FlowParagraph.format_revision must round-trip");
    assert_eq!(p_rev.author, "ParaEditor");
    assert_eq!(p_rev.date, "2026-12-11T09:00:00Z");
    assert_eq!(p_rev.style.as_deref(), Some("Heading1"));
    assert_eq!(p_rev.direct.align, Some(FlowAlign::Center));
    assert_eq!(p_rev.direct.left, Some(720 * 635));
    assert_eq!(p_rev.direct.before, Some(240 * 635));
    assert_eq!(p_rev.direct.shading, Some(Some(Rgb(0xFFEECC))));

    let s0_rev = rt_p0
        .section
        .as_ref()
        .and_then(|s| s.page_revision.as_ref())
        .expect("SectionSetup.page_revision must round-trip");
    assert_eq!(s0_rev.author, "SecEditor");
    assert_eq!(s0_rev.date, "2026-12-12T10:00:00Z");
    assert!((s0_rev.before.size.width - sec0_before_page.size.width).abs() <= 635);
    assert!((s0_rev.before.size.height - sec0_before_page.size.height).abs() <= 635);
    assert!((s0_rev.before.left - 720 * 635).abs() <= 635);
    assert!((s0_rev.before.gutter - 180 * 635).abs() <= 635);
    assert_eq!(s0_rev.before.columns.count, 2);

    // Verify table 1: TableRevision (tblPrChange + tblGridChange + trPrChange + tcPrChange) survived!
    let Block::Table(rt_t) = &rt.body[1] else { panic!("rt table 1") };
    let t_rev = rt_t.format_revision.as_ref().expect("FlowTable.format_revision must round-trip");
    assert_eq!(t_rev.author, "TblEditor");
    assert_eq!(t_rev.date, "2026-12-13T11:00:00Z");
    assert_eq!(t_rev.before.align, FlowAlign::Center);
    assert_eq!(t_rev.before.columns, vec![2 * 1440 * 635, 4 * 1440 * 635]);
    assert!(t_rev.before.rows[0].cant_split);
    assert_eq!(t_rev.before.rows[0].height, RowHeight::Exact(720 * 635));
    assert_eq!(t_rev.before.rows[0].cells[0].shading, Some(Rgb(0xDDEEFF)));
    assert!(rt_t.rows[1].cant_split);
    assert!(!t_rev.before.rows[1].cant_split);

    // Verify document-level page_revision (last section w:sectPrChange) survived!
    let d_rev = rt.page_revision.as_ref().expect("FlowDocument.page_revision must round-trip");
    assert_eq!(d_rev.author, "DocPageEditor");
    assert_eq!(d_rev.date, "2026-12-14T12:00:00Z");
    assert!((d_rev.before.size.width - 11_906 * 635).abs() <= 635);
    assert!((d_rev.before.top - 1080 * 635).abs() <= 635);
    assert!((d_rev.before.header - 540 * 635).abs() <= 635);
    assert!((d_rev.before.footer - 540 * 635).abs() <= 635);
    assert!((d_rev.before.gutter - 360 * 635).abs() <= 635);
    assert_eq!(d_rev.before.v_align, PageVAlign::Center);
    assert_eq!(d_rev.before.first_page, 3);
    assert!(d_rev.before.line_numbers.is_some());

    // Boundary: self-referencing ibis:table-format-change on <ibis:before-table> must not recurse infinitely.
    let cyclic_body = r#"
      <text:tracked-changes>
        <text:changed-region text:id="tloop">
          <text:format-change>
            <office:change-info><dc:creator>Loop</dc:creator></office:change-info>
            <ibis:before-table>
              <table:table table:name="B" ibis:table-format-change="tloop">
                <table:table-column/><table:table-row><table:table-cell><text:p>X</text:p></table:table-cell></table:table-row>
              </table:table>
            </ibis:before-table>
          </text:format-change>
        </text:changed-region>
      </text:tracked-changes>
      <table:table table:name="A" ibis:table-format-change="tloop">
        <table:table-column/><table:table-row><table:table-cell><text:p>Y</text:p></table:table-cell></table:table-row>
      </table:table>
    "#;
    let cyclic_odt = build_odt("", cyclic_body, None, &[]);
    let cyclic_rt = open_flow(&cyclic_odt);
    assert!(!cyclic_rt.body.is_empty());
}

// =========================================================================
// T25 (#249): the empty paragraphs of a note. Only the empty paragraph the reader of an .odt adds to every note is left out when an .odt is written;
// an empty paragraph of a note of a .docx (or one typed) is written, as are the empty paragraphs of the body, a table and a header.
// =========================================================================

/// The paragraphs (their text) of each place of an .odt: the body (outside tables and notes), the tables' cells, the headers, and each footnote and
/// endnote (one list per note, in order).
#[derive(Debug, Default, PartialEq)]
struct OdtParagraphs {
    body: Vec<String>,
    table: Vec<String>,
    header: Vec<String>,
    footnotes: Vec<Vec<String>>,
    endnotes: Vec<Vec<String>>,
}

fn odt_paragraphs(odt: &[u8]) -> OdtParagraphs {
    const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
    const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
    const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
    let is = |n: roxmltree::Node, ns: &str, name: &str| n.is_element() && n.tag_name().namespace() == Some(ns) && n.tag_name().name() == name;
    let paragraph = |n: roxmltree::Node| is(n, TEXT, "p") || is(n, TEXT, "h");
    // A paragraph's own text, not the text of a note in it.
    fn own_text(n: roxmltree::Node) -> String {
        let mut s = String::new();
        for c in n.children() {
            if c.is_text() {
                s.push_str(c.text().unwrap_or(""));
            } else if c.is_element() && c.tag_name().name() == "s" {
                s.push(' ');
            } else if c.is_element() && c.tag_name().name() != "note" {
                s.push_str(&own_text(c));
            }
        }
        s
    }
    let mut out = OdtParagraphs::default();
    let content = zip_part(odt, "content.xml");
    let doc = roxmltree::Document::parse(&content).unwrap();
    for p in doc.descendants().filter(|&n| paragraph(n)) {
        let note = p.ancestors().find(|&a| is(a, TEXT, "note"));
        if let Some(note) = note {
            // Each note's body, once: from its first paragraph.
            let body = note.children().find(|&c| is(c, TEXT, "note-body")).unwrap();
            if body.children().find(|&c| paragraph(c)) == Some(p) {
                let texts = body.children().filter(|&c| paragraph(c)).map(own_text).collect();
                let endnote = note.attributes().any(|a| a.name() == "note-class" && a.value() == "endnote");
                (if endnote { &mut out.endnotes } else { &mut out.footnotes }).push(texts);
            }
        } else if p.ancestors().any(|a| is(a, TABLE, "table-cell")) {
            out.table.push(own_text(p));
        } else {
            out.body.push(own_text(p));
        }
    }
    // (An .odt made by hand may have no styles.xml.)
    let archive = Archive::new(odt.to_vec().into()).unwrap();
    if archive.entries().iter().any(|e| e.name == "styles.xml") {
        let styles = zip_part(odt, "styles.xml");
        let doc = roxmltree::Document::parse(&styles).unwrap();
        for header in doc.descendants().filter(|&n| is(n, STYLE, "header")) {
            out.header.extend(header.children().filter(|&c| paragraph(c)).map(own_text));
        }
    }
    out
}

/// A .docx with empty paragraphs in the body, a table's cells, the header, two footnotes (the first with an empty one between, the second ending
/// with one) and an endnote that ends with one; and the paragraphs a reader should find in it.
fn docx_with_empty_paragraphs() -> (Vec<u8>, OdtParagraphs) {
    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let p = |t: &str| if t.is_empty() { "<w:p/>".to_string() } else { format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>") };
    let cell = |paragraphs: &[&str]| format!(r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>{}</w:tc>"#, paragraphs.iter().map(|t| p(t)).collect::<String>());
    let reference = |kind: &str, id: u32| format!(r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{kind}Reference w:id="{id}"/></w:r>"#);
    let body = [
        p("Body 1"),
        p(""),
        p("Body 2"),
        format!(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>"#, cell(&["Cell A", ""]), cell(&[""])),
        p(""),
        format!("<w:p><w:r><w:t>Notes</w:t></w:r>{}{}{}</w:p>", reference("footnote", 1), reference("footnote", 2), reference("endnote", 1)),
        p(""),
        p("Body last"),
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdH"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#.to_string(),
    ]
    .concat();
    let note = |kind: &str, id: u32, paragraphs: &[&str]| {
        let first = format!(r#"<w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{kind}Ref/></w:r><w:r><w:t>{}</w:t></w:r></w:p>"#, paragraphs[0]);
        format!(r#"<w:{kind} w:id="{id}">{first}{}</w:{kind}>"#, paragraphs[1..].iter().map(|t| p(t)).collect::<String>())
    };
    let separators = |kind: &str| format!(r#"<w:{kind} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{kind}><w:{kind} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{kind}>"#);
    let xml = |root: &str, inner: &str| format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root} {W}>{inner}</w:{root}>"#);
    let parts: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/><Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/_rels/document.xml.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="rIdE" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", xml("document", &format!("<w:body>{body}</w:body>"))),
        ("word/header1.xml", xml("hdr", &[p("Header 1"), p(""), p("Header 2")].concat())),
        ("word/footnotes.xml", xml("footnotes", &format!("{}{}{}", separators("footnote"), note("footnote", 1, &["Foot 1", "", "Foot 3"]), note("footnote", 2, &["Foot A", ""])))),
        ("word/endnotes.xml", xml("endnotes", &format!("{}{}", separators("endnote"), note("endnote", 1, &["End 1", ""])))),
    ];
    let mut zip = Writer::new();
    for (name, data) in &parts {
        zip.add(name, EntryMeta::new(), data.as_bytes()).unwrap();
    }
    let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let expected = OdtParagraphs {
        body: strings(&["Body 1", "", "Body 2", "", "Notes", "", "Body last"]),
        table: strings(&["Cell A", "", ""]),
        header: strings(&["Header 1", "", "Header 2"]),
        footnotes: vec![strings(&["Foot 1", "", "Foot 3"]), strings(&["Foot A", ""])],
        endnotes: vec![strings(&["End 1", ""])],
    };
    (zip.finish().unwrap(), expected)
}

/// The text of a note's paragraph without its mark (the number the writer puts in the citation, a space after it).
fn without_marks(mut p: OdtParagraphs) -> OdtParagraphs {
    for note in p.footnotes.iter_mut().chain(p.endnotes.iter_mut()) {
        for t in note.iter_mut() {
            *t = t.trim().to_string();
        }
    }
    p
}

/// T25a: a .docx written as an .odt keeps every empty paragraph: of the body, a table, the header, between a footnote's paragraphs, and at the end of a
/// footnote and of an endnote (9d3466cf25 left out the last one of every note, which only a note read from an .odt has from the reader).
#[test]
fn t25a_a_docx_written_as_odt_keeps_every_empty_paragraph_of_its_notes() {
    let (docx, expected) = docx_with_empty_paragraphs();
    let opened = ibis_formats::open(docx).expect("open the .docx");
    let flow = opened.presentation.flow.as_ref().unwrap();
    assert_eq!(flow.odt_reader_note_paragraphs, [Vec::<u32>::new(), Vec::new()], "a .docx's notes have no paragraph of the .odt reader");
    let odt = ibis_odf::export_docx_to_odt(&opened.presentation).expect("written as .odt");
    assert_eq!(without_marks(odt_paragraphs(&odt)), expected);
    // Read again and written again, as many as the .docx had.
    let again = ibis_odf::open(odt.clone()).expect("the .odt read again");
    let odt_again = ibis_odf::export_docx_to_odt(&again.presentation).expect("written again");
    assert_eq!(without_marks(odt_paragraphs(&odt_again)), expected, "opened and saved again");
}

/// T25b: an .odt whose notes end with a paragraph of text, and with an empty one of the file's own: read (each note gets the reader's empty paragraph after
/// them) and written again, each note has the paragraphs of the file, as many each time it is opened and saved (#249 t23, Word 365's run of T24).
#[test]
fn t25b_an_odt_read_and_written_again_has_the_paragraphs_of_its_notes() {
    let body = r#"
      <text:p>Text<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>Foot only</text:p></text:note-body></text:note>
      and<text:note text:id="ftn2" text:note-class="footnote"><text:note-citation>2</text:note-citation><text:note-body><text:p>Foot then empty</text:p><text:p/></text:note-body></text:note>
      end<text:note text:id="edn1" text:note-class="endnote"><text:note-citation>i</text:note-citation><text:note-body><text:p>End then empty</text:p><text:p/></text:note-body></text:note></text:p>
    "#;
    let odt = build_odt("", body, None, &[]);
    let read = ibis_odf::open(odt.clone()).expect("open the .odt");
    let flow = read.presentation.flow.as_ref().unwrap();
    assert_eq!(flow.footnotes.iter().map(|n| n.blocks.len()).collect::<Vec<_>>(), [2, 3], "read: one more, empty paragraph in each footnote, as Word reads it");
    assert_eq!(flow.endnotes.iter().map(|n| n.blocks.len()).collect::<Vec<_>>(), [3], "and in the endnote");
    // Every way an .odt is opened marks those paragraphs as the reader's (the window's progressive opening, the convert panel's `import_odt`).
    let marked = [vec![1, 2], vec![1]];
    assert_eq!(flow.odt_reader_note_paragraphs, marked, "ibis_odf::open");
    let (progressive, _) = ibis_odf::open_progressive_with_locale(odt.clone(), 100_000, None, "en").expect("opened progressively");
    assert_eq!(progressive.presentation.flow.as_ref().unwrap().odt_reader_note_paragraphs, marked, "open_progressive_with_locale");
    let imported = ibis_odf::import_odt(&odt).expect("imported");
    assert_eq!(imported.presentation.flow.as_ref().unwrap().odt_reader_note_paragraphs, marked, "import_odt");
    let notes = |odt: &[u8]| {
        let p = without_marks(odt_paragraphs(odt));
        (p.footnotes, p.endnotes)
    };
    let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let expected = (vec![strings(&["Foot only"]), strings(&["Foot then empty", ""])], vec![strings(&["End then empty", ""])]);
    assert_eq!(notes(&odt), expected, "the file as made");
    let mut current = odt;
    for round in 1..=3 {
        let opened = ibis_odf::open(current).expect("read");
        current = ibis_odf::export_docx_to_odt(&opened.presentation).expect("written");
        assert_eq!(notes(&current), expected, "round {round}");
    }
}

/// Where LibreOffice is on this computer: `IBIS_SOFFICE`, the macOS app, the Windows install, or `soffice` on the path.
fn soffice() -> Option<std::path::PathBuf> {
    let candidates = [
        std::env::var_os("IBIS_SOFFICE").map(std::path::PathBuf::from),
        Some("/Applications/LibreOffice.app/Contents/MacOS/soffice".into()),
        Some(r"C:\Program Files\LibreOffice\program\soffice.exe".into()),
    ];
    candidates.into_iter().flatten().find(|p| p.is_file()).or_else(|| {
        std::process::Command::new("soffice").arg("--version").output().ok().filter(|o| o.status.success()).map(|_| "soffice".into())
    })
}

/// T25c: LibreOffice reads the .odt ibisOffice wrote from the .docx with as many paragraphs in each place as it reads from the .docx itself (no window:
/// `--headless --convert-to odt`, with a profile of its own in the test's folder). Skipped, saying so, where LibreOffice is not installed.
#[test]
fn t25c_libreoffice_reads_the_odt_with_the_paragraphs_of_the_docx() {
    let Some(soffice) = soffice() else {
        println!("skipped: LibreOffice is not installed (IBIS_SOFFICE names it)");
        return;
    };
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("issue249-t25c");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("from-docx")).unwrap();
    std::fs::create_dir_all(dir.join("from-odt")).unwrap();
    let (docx, expected) = docx_with_empty_paragraphs();
    let opened = ibis_formats::open(docx.clone()).unwrap();
    let odt = ibis_odf::export_docx_to_odt(&opened.presentation).unwrap();
    std::fs::write(dir.join("notes.docx"), &docx).unwrap();
    std::fs::write(dir.join("notes.odt"), &odt).unwrap();
    let profile = format!("-env:UserInstallation=file:///{}", dir.join("profile").to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let convert = |input: &str, out: &str| {
        let status = std::process::Command::new(&soffice)
            .args([profile.as_str(), "--headless", "--norestore", "--convert-to", "odt", "--outdir"])
            .arg(dir.join(out))
            .arg(dir.join(input))
            .output()
            .expect("LibreOffice runs");
        assert!(status.status.success(), "LibreOffice converts {input}: {}", String::from_utf8_lossy(&status.stderr));
        std::fs::read(dir.join(out).join("notes.odt")).expect("LibreOffice wrote the .odt")
    };
    let of_docx = without_marks(odt_paragraphs(&convert("notes.docx", "from-docx")));
    let of_odt = without_marks(odt_paragraphs(&convert("notes.odt", "from-odt")));
    let count = |p: &OdtParagraphs| (p.body.len(), p.table.len(), p.header.len(), p.footnotes.iter().map(Vec::len).collect::<Vec<_>>(), p.endnotes.iter().map(Vec::len).collect::<Vec<_>>());
    assert_eq!(count(&of_docx), count(&expected), "LibreOffice reads the .docx as made");
    assert_eq!(count(&of_odt), count(&of_docx), "LibreOffice reads ibisOffice's .odt with the paragraphs it reads from the .docx");
}
