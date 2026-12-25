// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #400 G: a `w:sym`'s character is in the typeface its `w:font` names, every slot of it, not the run's (Word for Mac's line of a Wingdings 16 pt `w:sym` in a Times New
//! Roman run is Wingdings' 17.75 pt). A minimal synthetic package built in memory.

use ibis_doc_model::{Block, FlowRunKind};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn docx_with_body(body_inner: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let doc_xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body>{body_inner}</w:body></w:document>"#);
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

/// (text, latin, hAnsi, eastAsia, cs) of each text run of the first paragraph.
fn runs(body: &str) -> Vec<(String, [Option<String>; 4])> {
    let opened = ibis_formats::open(docx_with_body(body)).expect("the docx opens");
    let flow = opened.presentation.flow.as_deref().expect("a document");
    let Some(Block::Paragraph(p)) = flow.body.first() else { panic!("a paragraph") };
    p.runs
        .iter()
        .filter_map(|r| match &r.kind {
            FlowRunKind::Text(t) => Some((t.clone(), [r.style.font.clone(), r.style.h_ansi_font.clone(), r.style.east_asian_font.clone(), r.style.cs_font.clone()])),
            _ => None,
        })
        .collect()
}

#[test]
fn a_sym_is_in_its_own_typeface() {
    let tnr = r#"<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:eastAsia="Times New Roman" w:cs="Times New Roman"/>"#;
    let got = runs(&format!(r#"<w:p><w:r><w:rPr>{tnr}</w:rPr><w:t xml:space="preserve">A </w:t><w:sym w:font="Wingdings" w:char="F04A"/><w:t>B</w:t></w:r></w:p>"#));
    let face = |n: &str| [Some(n.to_string()), Some(n.to_string()), Some(n.to_string()), Some(n.to_string())];
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!((got[0].0.as_str(), &got[0].1), ("A ", &face("Times New Roman")));
    assert_eq!(&got[1].1, &face("Wingdings"), "the sym's run: {got:?}");
    assert_eq!((got[2].0.as_str(), &got[2].1), ("B", &face("Times New Roman")));
    // Webdings, which has no table of stand-ins here (its code is the character, 'a'), as well.
    let webdings = runs(&format!(r#"<w:p><w:r><w:rPr>{tnr}</w:rPr><w:t>A</w:t><w:sym w:font="Webdings" w:char="F061"/></w:r></w:p>"#));
    assert_eq!(webdings.get(1), Some(&("a".to_string(), face("Webdings"))), "{webdings:?}");
    // A sym of a typeface the run already is in stays in the run's text.
    let same = runs(r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings" w:eastAsia="Wingdings" w:cs="Wingdings"/></w:rPr><w:t>J</w:t><w:sym w:font="Wingdings" w:char="F04A"/></w:r></w:p>"#);
    assert_eq!(same.len(), 1, "{same:?}");
}
