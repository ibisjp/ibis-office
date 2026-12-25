// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400: a document whose paragraph styles have no `w:default` has the one named Normal as its default paragraph style, as Word takes
//! its built-in style by the name (the bench's documents of AIHW's METEOR: Word's PDFs have their paragraphs of no style in that Normal's Segoe UI
//! 11 pt). A style that says it is the default stays it, and a document with no style named Normal keeps none (#400 case A: the Normal of the Word).
//! Windows Word 365's PDFs of six documents (Windows, 2026-12-21; no `w:docDefaults`, the style in Georgia 18 pt): the name, not the id, in any case, also
//! with `w:default="0"` (p1 id and name Normal, p2 id CustomId and name Normal, p4 name normal, p5 and p6 `w:default="0"`: Georgia 18 pt;
//! p3 id Normal and name CustomName: not).

use ibis_ooxml::{Package, SaveOptions};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn default_paragraph(styles: &str) -> Option<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-wave4-header/h1-inline.docx");
    let mut package = Package::open(std::fs::read(path).unwrap()).unwrap();
    package.set_bytes("word/styles.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}">{styles}</w:styles>"#).into_bytes());
    let opened = ibis_formats::open(package.save(SaveOptions::default()).unwrap()).unwrap();
    opened.presentation.flow.as_deref().unwrap().styles.default_paragraph.clone()
}

fn style(id: &str, name: &str, default: bool) -> String {
    format!(
        r#"<w:style w:type="paragraph"{} w:styleId="{id}"><w:name w:val="{name}"/><w:rPr><w:rFonts w:ascii="Segoe UI"/><w:sz w:val="22"/></w:rPr></w:style>"#,
        if default { r#" w:default="1""# } else { "" }
    )
}

#[test]
fn t1_the_style_named_normal_is_the_default_without_w_default() {
    assert_eq!(default_paragraph(&(style("Normal", "Normal", false) + &style("Heading1", "heading 1", false))).as_deref(), Some("Normal"));
}

#[test]
fn t2_by_the_name_not_the_id() {
    assert_eq!(default_paragraph(&(style("Heading1", "heading 1", false) + &style("a", "Normal", false))).as_deref(), Some("a"));
}

#[test]
fn t3_a_style_that_says_it_is_the_default_stays_it() {
    assert_eq!(default_paragraph(&(style("Normal", "Normal", false) + &style("Body", "Body", true))).as_deref(), Some("Body"));
}

#[test]
fn t4_no_style_named_normal_keeps_none() {
    assert_eq!(default_paragraph(&(style("Body", "Body", false) + &style("Heading1", "heading 1", false))), None);
}

#[test]
fn t5_the_name_in_any_case() {
    assert_eq!(default_paragraph(&(style("Body", "Body", false) + &style("Lower", "normal", false))).as_deref(), Some("Lower"));
}

/// p5 and p6: a style named Normal with `w:default="0"` is still the default one, by its name.
#[test]
fn t6_named_normal_with_w_default_0_is_the_default() {
    let zero = |id: &str| style(id, "Normal", false).replace(r#"w:type="paragraph""#, r#"w:type="paragraph" w:default="0""#);
    assert_eq!(default_paragraph(&zero("Normal")).as_deref(), Some("Normal"));
    assert_eq!(default_paragraph(&zero("CustomId")).as_deref(), Some("CustomId"));
}

#[test]
fn t7_the_id_normal_with_another_name_is_not_it() {
    assert_eq!(default_paragraph(&style("Normal", "CustomName", false)), None);
}
