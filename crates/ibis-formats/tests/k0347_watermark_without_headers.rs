// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0347: a watermark put into a document whose sections have no header (or not every kind of one) is saved, in headers made for it as Word makes them: every page's,
//! the first page's and the even pages' of the first section, which the later sections take over.

use ibis_doc_model::{Command, Document, FlowCommand, GenkoPaper, GenkoStyle, Watermark};
use ibis_formats::SaveOptions;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A document of `body`, with a header of every page's called rId9 when `header`.
fn docx(body: &str, header: bool) -> Vec<u8> {
    let mut p = ibis_ooxml::Package::open(ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    p.set_bytes("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}</w:body></w:document>"#).into_bytes());
    if header {
        p.set_bytes("word/header7.xml", format!(r#"<w:hdr {W}><w:p><w:r><w:t>Own</w:t></w:r></w:p></w:hdr>"#).into_bytes());
        p.set_override("word/header7.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
        let id = p.add_relationship("word/document.xml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header", "header7.xml", false).unwrap();
        let xml = String::from_utf8(p.read("word/document.xml").unwrap()).unwrap().replace("HEADER", &id);
        p.set_bytes("word/document.xml", xml.into_bytes());
    }
    p.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

/// The marks in each header a section names: (the section's place, the kind, how many `mark` the header has).
fn marks(data: &[u8], mark: &str) -> Vec<(usize, String, usize)> {
    let p = ibis_ooxml::Package::open(data.to_vec()).unwrap();
    let rels = p.relationships("word/document.xml").unwrap();
    let xml = String::from_utf8(p.read("word/document.xml").unwrap()).unwrap();
    let mut out = Vec::new();
    for (i, sect) in xml.split("<w:sectPr").skip(1).enumerate() {
        let sect = &sect[..sect.find("</w:sectPr>").unwrap_or(0)];
        for reference in sect.split("<w:headerReference").skip(1) {
            let value = |name: &str| reference.split_once(&format!("{name}=\"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.to_string()).unwrap();
            let part = rels.iter().find(|r| r.id == value("r:id")).and_then(|r| r.target_part("word/document.xml")).unwrap();
            let header = String::from_utf8(p.read(&part).unwrap()).unwrap();
            out.push((i, value("w:type"), header.matches(mark).count()));
        }
    }
    out.sort();
    out
}

fn watermark() -> Watermark {
    Watermark { text: "社外秘".into(), font: "Yu Mincho".into(), color: ibis_doc_model::Rgb(0xC0C0C0), semitransparent: true, rotation: 315, size: None }
}

fn all(section: usize) -> Vec<(usize, String, usize)> {
    ["default", "even", "first"].map(|k| (section, k.to_string(), 1)).to_vec()
}

const PAGE: &str = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1985" w:right="1701" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/>"#;

#[test]
fn k0347_a_watermark_makes_the_headers_a_document_has_none_of() {
    let one = "<w:p><w:r><w:t>One</w:t></w:r></w:p>";
    let ends = |refs: &str, title: &str| format!("<w:p><w:pPr><w:sectPr>{refs}{PAGE}{title}</w:sectPr></w:pPr><w:r><w:t>Two</w:t></w:r></w:p>");
    let last = |refs: &str, title: &str| format!("<w:sectPr>{refs}{PAGE}{title}</w:sectPr>");
    let own = r#"<w:headerReference w:type="default" r:id="HEADER"/>"#;
    let cases: Vec<(&str, Vec<u8>, Vec<(usize, String, usize)>)> = vec![
        ("plain", docx(&format!("{one}{}", last("", "")), false), all(0)),
        ("no-sectpr", docx(one, false), all(0)),
        ("first", docx(&format!("{one}{}", last("", "<w:titlePg/>")), false), all(0)),
        ("first-page-without-one", docx(&format!("{one}{}", last(own, "<w:titlePg/>")), true), all(0)),
        ("sections", docx(&format!("{one}{}{one}{}", ends("", ""), last("", "<w:titlePg/>")), false), all(0)),
        ("second-has-its-own", docx(&format!("{one}{}{one}{}", ends("", ""), last(own, "")), true), [all(0), vec![(1, "default".into(), 1)]].concat()),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/docx-edit/k0347");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, data, wanted) in cases {
        let opened = ibis_formats::open(data.clone()).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        document.execute(vec![Command::Flow(FlowCommand::SetWatermark { watermark: Some(watermark()), sections: Vec::new() })]).unwrap();
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
        std::fs::write(dir.join(format!("{name}.docx")), &saved).unwrap();
        assert_eq!(marks(&saved, "PowerPlusWaterMarkObject"), wanted, "{name}");
        // Opened again: the watermark is there, the text and the header it had stay, and it goes when it is taken out.
        let again = ibis_formats::open(saved).unwrap();
        let (flow, was) = (again.presentation.flow.as_deref().unwrap(), opened.presentation.flow.as_deref().unwrap());
        assert_eq!(flow.watermark.as_ref().map(|w| w.text.as_str()), Some("社外秘"), "{name}");
        assert!(flow.section_watermarks.is_empty(), "{name}: on every page");
        assert_eq!((flow.body.len(), flow.title_page, flow.even_and_odd), (was.body.len(), was.title_page, was.even_and_odd), "{name}");
        assert_eq!(format!("{:?}", flow.header).contains("Own"), format!("{:?}", was.header).contains("Own"), "{name}");
        let mut document = Document::new(again.presentation.clone());
        document.execute(vec![Command::Flow(FlowCommand::SetWatermark { watermark: None, sections: Vec::new() })]).unwrap();
        let without = again.source.save(document.presentation(), SaveOptions::default()).unwrap();
        assert!(marks(&without, "PowerPlusWaterMarkObject").iter().all(|(_, _, n)| *n == 0), "{name}: taken out");
        // Undone, the file is the one opened.
        assert_eq!(opened.source.save(&opened.presentation, SaveOptions::default()).unwrap(), data, "{name}");
    }
}

/// The 原稿用紙, drawn in the headers too.
#[test]
fn k0347_genko_paper_makes_the_headers_a_document_has_none_of() {
    let opened = ibis_formats::open(docx("<w:p><w:r><w:t>One</w:t></w:r></w:p>", false)).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let paper = GenkoPaper { style: GenkoStyle::Grid, chars: 20, lines: 20, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
    document.execute(vec![Command::Flow(FlowCommand::SetGenko { genko: Some(paper) })]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    assert_eq!(marks(&saved, "name=\"Genko:"), all(0));
    assert!(ibis_formats::read(&saved).unwrap().flow.unwrap().genko.is_some());
}
