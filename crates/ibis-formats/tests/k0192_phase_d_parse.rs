// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase D parser, model, and roundtrip tests (T03, T04, T08, T11-T16, T20, T22).
//! All fixtures are original minimal synthetic OOXML packages constructed in memory.

use ibis_doc_model::{Block, FlowParagraph, FlowRunKind, PageSetup, list_labels};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";

fn build_docx(body: &str, styles: Option<&str>, numbering: Option<&str>, settings: Option<&str>) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body>{body}</w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    if let Some(s) = styles {
        pkg.set_bytes("word/styles.xml", s.as_bytes().to_vec());
    }
    if let Some(n) = numbering {
        let has_num_rel = pkg
            .relationships("word/document.xml")
            .unwrap_or_default()
            .iter()
            .any(|r| r.kind.ends_with("/numbering"));
        if !has_num_rel {
            let _ = pkg.add_relationship("word/document.xml", REL_NUMBERING, "numbering.xml", false);
        }
        let _ = pkg.set_override(
            "word/numbering.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml",
        );
        pkg.set_bytes("word/numbering.xml", n.as_bytes().to_vec());
    }
    if let Some(set) = settings {
        pkg.set_bytes("word/settings.xml", set.as_bytes().to_vec());
    }
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn run_text(p: &FlowParagraph) -> String {
    p.runs
        .iter()
        .filter_map(|r| match &r.kind {
            FlowRunKind::Text(s) => Some(s.as_str()),
            _ => None,
        })
        .collect()
}

fn para_texts(doc: &ibis_doc_model::FlowDocument) -> Vec<String> {
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(run_text(p)),
            Block::Table(_) => None,
        })
        .collect()
}

fn label_list(doc: &ibis_doc_model::FlowDocument) -> Vec<(String, String)> {
    let labels = list_labels(doc);
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some((labels.get(&p.id).cloned().unwrap_or_default(), run_text(p))),
            Block::Table(_) => None,
        })
        .collect()
}

#[test]
fn k0192_pd_t03_docx_omitted_pgsz_pgmar_defaults_to_letter() {
    let docx = build_docx(r#"<w:p><w:r><w:t>Omitted page setup</w:t></w:r></w:p><w:sectPr/>"#, None, None, None);
    let flow = ibis_formats::read(&docx).expect("read").flow.expect("flow");
    assert!((flow.page.size.width as f64 / 12_700.0 - 612.0).abs() < 0.5, "width must be US Letter 612 pt");
    assert!((flow.page.size.height as f64 / 12_700.0 - 792.0).abs() < 0.5, "height must be US Letter 792 pt");
    assert!((flow.page.left as f64 / 12_700.0 - 72.0).abs() < 0.5);
    assert!((flow.page.top as f64 / 12_700.0 - 72.0).abs() < 0.5);
}

#[test]
fn k0192_pd_t04_docx_partial_omitted_pgsz_or_pgmar() {
    // (a) explicit A4 pgSz + omitted pgMar -> A4 + 72 pt margins
    let a = build_docx(
        r#"<w:p><w:r><w:t>A4</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#,
        None,
        None,
        None,
    );
    let flow_a = ibis_formats::read(&a).expect("read a").flow.expect("flow a");
    assert_eq!(flow_a.page.size.width, 11_906 * 635);
    assert_eq!(flow_a.page.size.height, 16_838 * 635);
    assert_eq!(flow_a.page.left, 1_440 * 635);

    // (b) omitted pgSz + explicit pgMar 720 dxa -> US Letter + 36 pt margins, and 2nd section omitted -> US Letter
    let b = build_docx(
        r#"<w:p><w:pPr><w:sectPr><w:pgMar w:top="720" w:right="720" w:bottom="720" w:left="720"/></w:sectPr></w:pPr><w:r><w:t>S1</w:t></w:r></w:p><w:p><w:r><w:t>S2</w:t></w:r></w:p><w:sectPr/>"#,
        None,
        None,
        None,
    );
    let flow_b = ibis_formats::read(&b).expect("read b").flow.expect("flow b");
    let Block::Paragraph(p0) = &flow_b.body[0] else { panic!("expected paragraph") };
    let sec1 = p0.section.as_ref().expect("sec1");
    assert_eq!(sec1.page.size.width, 12_240 * 635);
    assert_eq!(sec1.page.left, 720 * 635);
    assert_eq!(flow_b.page.size.width, 12_240 * 635);
    assert_eq!(flow_b.page.left, 1_440 * 635);
}

#[test]
fn k0192_pd_t08_nested_para_inside_wt_text_recovery_parse() {
    let body = r#"<w:p><w:r><w:t>Outer lead<w:p><w:r><w:t>Nested one</w:t></w:r></w:p><w:p><w:r><w:t>Nested two</w:t></w:r></w:p><w:p><w:r><w:t>Nested three</w:t></w:r></w:p></w:t></w:r></w:p><w:sectPr/>"#;
    let docx = build_docx(body, None, None, None);
    let flow = ibis_formats::read(&docx).expect("read").flow.expect("flow");
    let texts = para_texts(&flow);
    assert_eq!(texts, vec!["Outer lead", "Nested one", "Nested two", "Nested three"]);
}

#[test]
fn k0192_pd_t11_t12_t13_t14_numbering_overrides_restart_and_islgl() {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1."/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
    <w:lvl w:ilvl="1">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlRestart w:val="0"/><w:isLgl/><w:lvlText w:val="%1.%2."/>
      <w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1."/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="%1.%2."/></w:lvl>
    <w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="lowerRoman"/><w:lvlRestart w:val="1"/><w:isLgl/><w:lvlText w:val="%1.%2.%3."/></w:lvl>
    <w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:isLgl w:val="0"/><w:lvlText w:val="%1.%4."/></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2">
    <w:abstractNumId w:val="0"/>
    <w:lvlOverride w:ilvl="0">
      <w:lvl w:ilvl="0">
        <w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="(%1)"/>
        <w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr>
      </w:lvl>
    </w:lvlOverride>
  </w:num>
  <w:num w:numId="3">
    <w:abstractNumId w:val="0"/>
    <w:lvlOverride w:ilvl="0">
      <w:startOverride w:val="5"/>
      <w:lvl w:ilvl="0">
        <w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="(%1)"/>
        <w:pPr><w:ind w:left="1800" w:hanging="360"/></w:pPr>
      </w:lvl>
    </w:lvlOverride>
  </w:num>
  <w:num w:numId="4"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>A</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>B</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>C</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>D</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>E</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>F</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>G</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>H</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>I</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L0a</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L1a</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L2a</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L1b</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L2b</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L0b</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="2"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L2c</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="3"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>L3off</w:t></w:r></w:p>
      <w:sectPr/>"#;
    let docx = build_docx(body, None, Some(&numbering), None);
    let flow = ibis_formats::read(&docx).expect("read").flow.expect("flow");
    let got: Vec<String> = label_list(&flow).into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        got,
        vec![
            "I.", "1.1.", "1.2.", "II.", "2.3.", "(C)", "(D)", "(E)", "(F)",
            "I.", "I.A.", "1.1.1.", "I.B.", "1.2.2.", "II.", "2.1.1.", "II.1."
        ]
    );
    // T11 & T12: overridden indents applied to paragraphs F/G (left=1440) and H/I (left=1800)
    let left_of = |idx: usize| -> i64 {
        let Block::Paragraph(p) = &flow.body[idx] else { panic!("para") };
        p.left
    };
    assert_eq!(left_of(5), 1_440 * 635);
    assert_eq!(left_of(7), 1_800 * 635);
}

#[test]
fn k0192_pd_t15_num_style_link_and_pstyle_guard_parse() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:style w:type="numbering" w:styleId="MyListStyle">
    <w:name w:val="MyListStyle"/>
    <w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="LinkedHeading">
    <w:name w:val="LinkedHeading"/>
  </w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:styleLink w:val="MyListStyle"/>
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1)"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:numStyleLink w:val="MyListStyle"/>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="2">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="LinkedHeading"/><w:lvlText w:val="%1."/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
  <w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>First</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Second</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="LinkedHeading"/></w:pPr><w:r><w:t>PlainHeading</w:t></w:r></w:p>
      <w:sectPr/>"#;
    let docx = build_docx(body, Some(&styles), Some(&numbering), None);
    let flow = ibis_formats::read(&docx).expect("read").flow.expect("flow");
    assert_eq!(
        label_list(&flow),
        vec![
            ("1)".into(), "First".into()),
            ("2)".into(), "Second".into()),
            ("".into(), "PlainHeading".into()),
        ]
    );
}

#[test]
fn k0192_pd_t16_new_doc_default_a4_unchanged() {
    let a4 = PageSetup::default();
    assert!((a4.size.width as f64 / 12_700.0 - 595.3).abs() < 0.1, "UI default must remain A4 width");
    assert!((a4.size.height as f64 / 12_700.0 - 841.9).abs() < 0.1, "UI default must remain A4 height");
    assert!((a4.left as f64 / 12_700.0 - 85.05).abs() < 0.1, "UI default margins must remain 30 mm");
}

#[test]
fn k0192_pd_t20_edge_numstylelink_cycle_bad_restart_and_deep_nest() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:style w:type="numbering" w:styleId="CycleStyle">
    <w:name w:val="CycleStyle"/>
    <w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>
  </w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="1"><w:numStyleLink w:val="CycleStyle"/></w:abstractNum>
  <w:abstractNum w:abstractNumId="2"><w:numStyleLink w:val="MissingStyle"/></w:abstractNum>
  <w:abstractNum w:abstractNumId="3">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlRestart w:val="99"/><w:lvlText w:val="%1."/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlRestart w:val="-5"/><w:lvlText w:val="%1.%2."/></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num>
  <w:num w:numId="3"><w:abstractNumId w:val="3"/><w:lvlOverride w:ilvl="0"/></w:num>
</w:numbering>"#
    );
    // 10-level nested <w:p> inside <w:t>
    let mut nested = String::from("<w:p><w:r><w:t>Leaf10</w:t></w:r></w:p>");
    for i in (0..10).rev() {
        nested = format!("<w:p><w:r><w:t>Depth{i}{nested}</w:t></w:r></w:p>");
    }
    let body = format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Cyc</w:t></w:r></w:p>
           <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Miss</w:t></w:r></w:p>
           <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>BadRestart</w:t></w:r></w:p>
           {nested}<w:sectPr/>"#
    );
    let docx = build_docx(&body, Some(&styles), Some(&numbering), None);
    let flow = ibis_formats::read(&docx).expect("read edge docx").flow.expect("flow");
    let _ = list_labels(&flow);
    let texts = para_texts(&flow);
    assert!(texts.iter().any(|t| t == "Leaf10"), "deeply nested w:t/w:p text must be recovered: {texts:?}");
    assert!(texts.iter().any(|t| t == "Depth0"));
}

#[test]
fn k0192_pd_t22_roundtrip_parse_preserves_phase_d_fields() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:style w:type="numbering" w:styleId="MyListStyle">
    <w:name w:val="MyListStyle"/>
    <w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>
  </w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1."/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlRestart w:val="0"/><w:isLgl/><w:lvlText w:val="%1.%2."/></w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1"><w:numStyleLink w:val="MyListStyle"/></w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2">
    <w:abstractNumId w:val="0"/>
    <w:lvlOverride w:ilvl="0">
      <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="(%1)"/></w:lvl>
    </w:lvlOverride>
  </w:num>
  <w:num w:numId="3"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Sub</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Ovr</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>Lnk</w:t></w:r></w:p>
      <w:sectPr/>"#;
    let orig = build_docx(body, Some(&styles), Some(&numbering), None);
    let opened = ibis_formats::open(orig.as_slice()).expect("open");
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save");
    let reopened = ibis_formats::read(&saved).expect("reopen").flow.expect("flow");
    let before = ibis_formats::read(&orig).expect("orig").flow.expect("flow");
    assert_eq!(label_list(&reopened), label_list(&before));
    assert_eq!(reopened.page.size, before.page.size);
    let _: FlowParagraph = FlowParagraph::default();
}
