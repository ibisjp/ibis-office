// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #380 (design: `tasks/doc/test-design/issue-380-ruby-dialog.md`): a ruby's raise is kept in the file's half points, its own font is read and
//! written, and a new ruby is written as Word writes one (T55, T57, T68).

use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowParagraph, FlowPos, FlowRunKind, RubyAlign};

fn path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test").join(name)
}

fn with_paragraph(runs: &str) -> Vec<u8> {
    let mut package = ibis_ooxml::Package::open(std::fs::read(path("editing/docx-report.docx")).unwrap()).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let at = xml.rfind("<w:sectPr").unwrap();
    package.set_bytes("word/document.xml", format!("{}<w:p>{runs}</w:p>{}", &xml[..at], &xml[at..]).into_bytes());
    package.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

fn last(flow: &ibis_doc_model::FlowDocument) -> FlowParagraph {
    flow.body.iter().rev().find_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None }).unwrap()
}

fn document_xml(data: &[u8]) -> String {
    let package = ibis_ooxml::Package::open(data.to_vec()).unwrap();
    String::from_utf8(package.read("word/document.xml").unwrap()).unwrap()
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}

const RUBY_19: &str = r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="center"/><w:hps w:val="10"/><w:hpsRaise w:val="19"/><w:hpsBaseText w:val="21"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:rPr><w:rFonts w:ascii="ＭＳ ゴシック" w:eastAsia="ＭＳ ゴシック" w:hAnsi="ＭＳ ゴシック"/><w:sz w:val="10"/></w:rPr><w:t>かんじ</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr><w:sz w:val="21"/></w:rPr><w:t>漢字</w:t></w:r></w:rubyBase></w:ruby></w:r>"#;

/// T57: an odd `w:hpsRaise` (19 half points) is read as 9.5 pt, drawn 9 pt up (Word's whole points), and saved back as 19; the ruby's font is read from `w:rt`.
#[test]
fn issue380_t57_odd_raise_and_font_kept() {
    if !fixtures_present() { return; }
    let data = with_paragraph(RUBY_19);
    let opened = ibis_formats::open(data.clone()).unwrap();
    let p = last(opened.presentation.flow.as_deref().unwrap());
    let FlowRunKind::Ruby { raise, size, font, align, .. } = &p.runs[0].kind else { panic!("{:?}", p.runs) };
    assert_eq!((*raise, *size, *align), (950, 500, RubyAlign::Center));
    assert_eq!(font.clone(), Some(ibis_doc_model::RubyFonts::chosen("ＭＳ ゴシック", true)));
    assert_eq!(ibis_doc_model::ruby_drawn_raise(*raise), 900);
    let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    assert_eq!(saved, data, "saved unchanged");
    assert!(document_xml(&saved).contains(r#"<w:hpsRaise w:val="19"/>"#));
}

/// T68: Word's new ruby over bases of 10.5, 12, 20 and 36 pt (`w:hps` 10, 12, 20, 36; `w:hpsRaise` 18, 22, 38, 70; `distributeSpace`).
#[test]
fn issue380_t68_new_ruby_defaults_are_words() {
    for (base, hps, hps_raise) in [(1050, 10, 18), (1200, 12, 22), (2000, 20, 38), (3600, 36, 70)] {
        assert_eq!(ibis_doc_model::new_ruby_defaults(base), (hps * 50, hps_raise * 50, RubyAlign::DistributeSpace), "{base}");
    }
}

/// T55: a new ruby with a font of its own is written in `w:rubyPr`'s order, with `w:hps` and the `w:rt` run's `w:sz` equal, `w:hpsBaseText` the base's
/// size, `w:lid`, and the font in the `w:rt` run's `w:rFonts`; read again it is the same ruby.
#[test]
fn issue380_t55_new_ruby_xml() {
    if !fixtures_present() { return; }
    let data = with_paragraph(r#"<w:r><w:rPr><w:sz w:val="21"/></w:rPr><w:t>前漢字後</w:t></w:r>"#);
    let opened = ibis_formats::open(data).unwrap();
    let p = last(opened.presentation.flow.as_deref().unwrap());
    let mut doc = Document::new(opened.presentation.clone());
    let (size, raise, align) = ibis_doc_model::new_ruby_defaults(1050);
    let kind = FlowRunKind::Ruby { base: "漢字".into(), text: "かんじ".into(), size, raise: raise + 50, align, font: Some(ibis_doc_model::RubyFonts::chosen("ＭＳ ゴシック", true)) };
    doc.execute(vec![Command::Flow(FlowCommand::Delete { from: FlowPos::new(p.id, 1), to: FlowPos::new(p.id, 3) }), Command::Flow(FlowCommand::InsertField { at: FlowPos::new(p.id, 1), kind: kind.clone() })]).unwrap();
    let saved = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    let xml = document_xml(&saved);
    let pr = &xml[xml.find("<w:rubyPr>").expect("rubyPr")..xml.find("</w:rubyPr>").unwrap()];
    let order: Vec<&str> = ["rubyAlign", "hps", "hpsRaise", "hpsBaseText", "lid"].into_iter().filter(|n| pr.contains(&format!("<w:{n} "))).collect();
    assert_eq!(order.len(), 5, "{pr}");
    let mut at = 0;
    for n in &order {
        let i = pr.find(&format!("<w:{n} ")).unwrap();
        assert!(i >= at, "{n} out of order: {pr}");
        at = i;
    }
    for want in [r#"<w:rubyAlign w:val="distributeSpace"/>"#, r#"<w:hps w:val="10"/>"#, r#"<w:hpsRaise w:val="19"/>"#, r#"<w:hpsBaseText w:val="21"/>"#, r#"<w:lid w:val="ja-JP"/>"#] {
        assert!(pr.contains(want), "{want} in {pr}");
    }
    let rt = &xml[xml.find("<w:rt>").expect("rt")..xml.find("</w:rt>").unwrap()];
    assert!(rt.contains(r#"<w:sz w:val="10"/>"#), "{rt}");
    assert!(rt.contains(r#"w:eastAsia="ＭＳ ゴシック""#) && rt.contains(r#"w:ascii="ＭＳ ゴシック""#), "{rt}");
    assert!(rt.find("<w:rFonts").unwrap() < rt.find("<w:sz ").unwrap(), "rFonts before sz: {rt}");
    let reread = ibis_formats::read(&saved).unwrap();
    let p = last(reread.flow.as_deref().unwrap());
    assert!(p.runs.iter().any(|r| r.kind == kind), "{:?}", p.runs);
}

/// The ruby's Latin typeface (Arial, no Japanese code page) is written as `w:ascii` and `w:hAnsi` only, as Word writes it, and read back the same.
#[test]
fn issue380_t55_a_latin_ruby_font_leaves_east_asia() {
    if !fixtures_present() { return; }
    let data = with_paragraph(r#"<w:r><w:rPr><w:sz w:val="21"/></w:rPr><w:t>前漢字後</w:t></w:r>"#);
    let opened = ibis_formats::open(data).unwrap();
    let p = last(opened.presentation.flow.as_deref().unwrap());
    let mut doc = Document::new(opened.presentation.clone());
    let (size, raise, align) = ibis_doc_model::new_ruby_defaults(1050);
    let kind = FlowRunKind::Ruby { base: "漢字".into(), text: "kanji".into(), size, raise, align, font: Some(ibis_doc_model::RubyFonts::chosen("Arial", false)) };
    doc.execute(vec![Command::Flow(FlowCommand::Delete { from: FlowPos::new(p.id, 1), to: FlowPos::new(p.id, 3) }), Command::Flow(FlowCommand::InsertField { at: FlowPos::new(p.id, 1), kind: kind.clone() })]).unwrap();
    let saved = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    let xml = document_xml(&saved);
    let rt = &xml[xml.find("<w:rt>").expect("rt")..xml.find("</w:rt>").unwrap()];
    assert!(rt.contains(r#"w:ascii="Arial""#) && rt.contains(r#"w:hAnsi="Arial""#) && !rt.contains(r#"w:eastAsia="Arial""#), "{rt}");
    let reread = ibis_formats::read(&saved).unwrap();
    let p = last(reread.flow.as_deref().unwrap());
    assert!(p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Ruby { font: Some(f), .. } if f.latin.as_deref() == Some("Arial") && f.east_asian.as_deref() != Some("Arial"))), "{:?}", p.runs);
}
