// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase C (C1) — Strict OOXML `ST_UniversalMeasure` (ECMA-376 Part 1 §22.9.2.15),
//! logical `start`/`end` attributes, and edge/invalid measure fallback tests.
//! Independent test design: `tasks/doc/test-design/K0192-page-count-and-pictures-phase-c.md` (T01, T02, T18).

use ibis_doc_model::{Block, BreakClear, EMU_PER_POINT, FlowRunKind, LineHeight};
use ibis_formats::parse_universal_measure_emu;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

const EMU_PER_TWIP: i64 = 635;

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new();
    for (name, bytes) in entries {
        w.add(name, EntryMeta::new(), bytes).expect("add zip entry");
    }
    w.finish().expect("finish zip")
}

fn strict_docx(document_xml: &str, styles_xml: &str, numbering_xml: Option<&str>) -> Vec<u8> {
    let ct_num = if numbering_xml.is_some() {
        r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#
    } else {
        ""
    };
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  {ct_num}
</Types>"#
    );
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let rel_num = if numbering_xml.is_some() {
        r#"<Relationship Id="rId2" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/numbering" Target="numbering.xml"/>"#
    } else {
        ""
    };
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/styles" Target="styles.xml"/>
  {rel_num}
</Relationships>"#
    );
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", ct.into_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes().to_vec()),
        ("word/_rels/document.xml.rels", doc_rels.into_bytes()),
        ("word/document.xml", document_xml.as_bytes().to_vec()),
        ("word/styles.xml", styles_xml.as_bytes().to_vec()),
    ];
    if let Some(num) = numbering_xml {
        entries.push(("word/numbering.xml", num.as_bytes().to_vec()));
    }
    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(k, v)| (*k, v.as_slice())).collect();
    make_zip(&refs)
}

/// T01 (R01): all 6 `ST_UniversalMeasure` units (`pt`, `in`, `cm`, `mm`, `pc`, `pi`) plus
/// decimals, signed negative values, case-insensitivity, and unitless twips.
#[test]
fn k0192_pc_t01_universal_measure_all_units_parse() {
    let to_twips = |raw: &str| -> i64 {
        let emu = parse_universal_measure_emu(raw).unwrap_or_else(|| panic!("expected Some for {raw:?}"));
        (emu as f64 / EMU_PER_TWIP as f64).round() as i64
    };
    assert_eq!(to_twips("792pt"), 15_840, "792pt == 15840 twips");
    assert_eq!(to_twips("612PT"), 12_240, "case-insensitive PT");
    assert_eq!(to_twips("1in"), 1_440, "1in == 1440 twips");
    assert_eq!(to_twips("0.25in"), 360, "0.25in == 360 twips");
    assert!((to_twips("2.54cm") - 1_440).abs() <= 1, "2.54cm == 1440 twips (±1)");
    assert!((to_twips("25.4mm") - 1_440).abs() <= 1, "25.4mm == 1440 twips (±1)");
    assert_eq!(to_twips("6pc"), 1_440, "6pc == 1440 twips");
    assert_eq!(to_twips("6pi"), 1_440, "6pi == 1440 twips");
    assert_eq!(to_twips("-18pt"), -360, "-18pt == -360 twips");
    assert_eq!(to_twips("12.5pt"), 250, "12.5pt == 250 twips");
    assert_eq!(to_twips("1440"), 1_440, "unitless twips");
    assert_eq!(to_twips(" -360 "), -360, "signed unitless twips with whitespace");
}

/// T02 (R01, R02): Strict OOXML `styles.xml`, `numbering.xml`, and `document.xml` dimensions
/// (`pgSz`, `pgMar`, `spacing/@before/@after/@line`, `ind/@start/@end/@hanging`, `tab/@pos`,
/// `tblW`, `tcW`, `gridCol`, `tblInd`, `trHeight`, `tblCellMar`/`tcMar` `start`/`end`, `br/@clear`)
/// all load into `FlowDocument` with exact EMU values.
#[test]
fn k0192_pc_t02_strict_styles_numbering_table_measures_load() {
    let w = "http://purl.oclc.org/ooxml/wordprocessingml/main";
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{w}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:before="6pt" w:after="12pt" w:line="14pt" w:lineRule="exact"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{w}">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/>
      <w:pPr><w:ind w:start="36pt" w:hanging="18pt"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{w}">
  <w:body>
    <w:p>
      <w:pPr>
        <w:ind w:start="36pt" w:end="18pt" w:hanging="12pt"/>
        <w:tabs><w:tab w:val="left" w:pos="144pt"/></w:tabs>
      </w:pPr>
      <w:r><w:t>Alpha strict</w:t><w:br w:type="textWrapping" w:clear="all"/></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
      <w:r><w:t>List item strict</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblW w:w="540pt" w:type="dxa"/>
        <w:tblInd w:w="10pt" w:type="dxa"/>
        <w:tblCellMar>
          <w:top w:w="4pt" w:type="dxa"/><w:end w:w="8pt" w:type="dxa"/>
          <w:bottom w:w="6pt" w:type="dxa"/><w:start w:w="12pt" w:type="dxa"/>
        </w:tblCellMar>
      </w:tblPr>
      <w:tblGrid><w:gridCol w:w="180pt"/><w:gridCol w:w="360pt"/></w:tblGrid>
      <w:tr>
        <w:trPr><w:trHeight w:val="28pt" w:hRule="atLeast"/></w:trPr>
        <w:tc><w:tcPr><w:tcW w:w="180pt" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Cell A</w:t></w:r></w:p></w:tc>
        <w:tc><w:tcPr><w:tcW w:w="360pt" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Cell B</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:sectPr>
      <w:pgSz w:w="792pt" w:h="612pt" w:orient="landscape"/>
      <w:pgMar w:top="72pt" w:right="54pt" w:bottom="72pt" w:left="54pt" w:header="36pt" w:footer="36pt" w:gutter="0pt"/>
      <w:cols w:space="24pt"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );
    let bytes = strict_docx(&document, &styles, Some(&numbering));
    let pres = ibis_formats::read(&bytes).expect("read strict docx");
    let doc = pres.flow.expect("flow document");

    assert_eq!(doc.page.size.width, 792 * EMU_PER_POINT);
    assert_eq!(doc.page.size.height, 612 * EMU_PER_POINT);
    assert_eq!(doc.page.top, 72 * EMU_PER_POINT);
    assert_eq!(doc.page.bottom, 72 * EMU_PER_POINT);
    assert_eq!(doc.page.left, 54 * EMU_PER_POINT);
    assert_eq!(doc.page.right, 54 * EMU_PER_POINT);
    assert_eq!(doc.page.header, 36 * EMU_PER_POINT);
    assert_eq!(doc.page.footer, 36 * EMU_PER_POINT);
    assert_eq!(doc.page.columns.space, 24 * EMU_PER_POINT);

    let Block::Paragraph(p0) = &doc.body[0] else { panic!("expected body[0] paragraph") };
    assert_eq!(p0.space_before, 6 * EMU_PER_POINT);
    assert_eq!(p0.space_after, 12 * EMU_PER_POINT);
    assert_eq!(p0.line, LineHeight::Exact(14 * EMU_PER_POINT));
    assert_eq!(p0.left, 36 * EMU_PER_POINT);
    assert_eq!(p0.right, 18 * EMU_PER_POINT);
    assert_eq!(p0.first_line, -12 * EMU_PER_POINT);
    assert_eq!(p0.tabs.len(), 1);
    assert_eq!(p0.tabs[0].position, 144 * EMU_PER_POINT);
    assert!(p0.runs.iter().any(|r| r.kind == FlowRunKind::ClearBreak(BreakClear::All)));

    let Block::Paragraph(p1) = &doc.body[1] else { panic!("expected body[1] paragraph") };
    assert_eq!(p1.left, 36 * EMU_PER_POINT, "numbering level ind/@start=36pt");
    assert_eq!(p1.first_line, -18 * EMU_PER_POINT, "numbering level ind/@hanging=18pt");

    let Block::Table(tbl) = &doc.body[2] else { panic!("expected body[2] table") };
    assert_eq!(tbl.columns, vec![180 * EMU_PER_POINT, 360 * EMU_PER_POINT]);
    // Without settings.xml (compat mode 12), Word subtracts the first cell's leading margin (12pt) from tblInd (10pt) => -2pt.
    assert_eq!(tbl.indent, (10 - 12) * EMU_PER_POINT);
    assert_eq!(tbl.rows[0].height, ibis_doc_model::RowHeight::AtLeast(28 * EMU_PER_POINT));
    assert_eq!(tbl.rows[0].cells[0].margins, [4 * EMU_PER_POINT, 8 * EMU_PER_POINT, 6 * EMU_PER_POINT, 12 * EMU_PER_POINT]);
}

/// T18 (R11): negative unit measures, tiny decimals, and malformed/extreme strings
/// (`"abc"`, `""`, `"NaNpt"`, `"infpt"`, `"999999999pt"`) safely fall back without panic or overflow.
#[test]
fn k0192_pc_t18_edge_strict_invalid_and_extreme_measures() {
    assert_eq!(parse_universal_measure_emu(""), None);
    assert_eq!(parse_universal_measure_emu("   "), None);
    assert_eq!(parse_universal_measure_emu("abc"), None);
    assert_eq!(parse_universal_measure_emu("12px"), None);
    assert_eq!(parse_universal_measure_emu("NaNpt"), None);
    assert_eq!(parse_universal_measure_emu("infpt"), None);
    assert_eq!(parse_universal_measure_emu("-infpt"), None);
    assert_eq!(parse_universal_measure_emu("999999999pt"), None);
    assert_eq!(parse_universal_measure_emu("-999999999pt"), None);
    assert_eq!(parse_universal_measure_emu("0.01pt"), Some(127));
    assert_eq!(parse_universal_measure_emu("-18pt"), Some(-18 * EMU_PER_POINT));
    assert_eq!(parse_universal_measure_emu("-72pt"), Some(-72 * EMU_PER_POINT));

    let w = "http://purl.oclc.org/ooxml/wordprocessingml/main";
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{w}">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{w}">
  <w:body>
    <w:p>
      <w:pPr>
        <w:ind w:start="NaNpt" w:end="abc" w:hanging="-18pt"/>
        <w:spacing w:before="infpt" w:after="999999999pt" w:line="0.01pt" w:lineRule="exact"/>
      </w:pPr>
      <w:r><w:t>Edge fallback paragraph</w:t></w:r>
    </w:p>
    <w:sectPr>
      <w:pgSz w:w="999999999pt" w:h="abc"/>
      <w:pgMar w:top="-72pt" w:right="" w:bottom="-72pt" w:left="0.01pt"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );
    let bytes = strict_docx(&document, &styles, None);
    let pres = ibis_formats::read(&bytes).expect("read malformed strict docx without panic");
    let doc = pres.flow.expect("flow document");
    let def = ibis_doc_model::PageSetup::ooxml_default();

    // Invalid pgSz falls back safely to default page size.
    assert_eq!(doc.page.size, def.size);
    // Negative fixed top/bottom margin `-72pt` becomes 72pt; tiny decimal `0.01pt` becomes 127 EMU.
    assert_eq!(doc.page.top, 72 * EMU_PER_POINT);
    assert_eq!(doc.page.bottom, 72 * EMU_PER_POINT);
    assert_eq!(doc.page.left, 127);
    assert_eq!(doc.page.right, def.right);

    let Block::Paragraph(p0) = &doc.body[0] else { panic!("expected paragraph") };
    assert_eq!(p0.left, 0);
    assert_eq!(p0.right, 0);
    assert_eq!(p0.first_line, 18 * EMU_PER_POINT, "hanging=-18pt negates cleanly");
    assert_eq!(p0.space_before, 0);
    assert_eq!(p0.space_after, 0);
    assert_eq!(p0.line, LineHeight::Exact(127));
}
