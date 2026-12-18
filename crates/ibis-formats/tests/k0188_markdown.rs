// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0188 (`tasks/doc/test-design/K0188-markdown.md`): how a Markdown document is shown. Inputs are the invented files in `test/editing/k0188/`.
//! Each test carries the number of the design (A1, B1, C1...). The HTML tags (D, E3-E6) wait for the user's decisions (U4-U9, U11).

use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowParagraph, Link};
use ibis_formats::markdown::{export_presentation_to_markdown, open_markdown};

fn input(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0188").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn opened(name: &str) -> ibis_formats::Opened {
    open_markdown(input(name)).unwrap()
}

fn flow(opened: &ibis_formats::Opened) -> &FlowDocument {
    opened.presentation.flow.as_ref().unwrap()
}

fn paragraphs<'a>(blocks: &'a [Block], out: &mut Vec<&'a FlowParagraph>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.push(p),
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        paragraphs(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn all_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    let mut out = Vec::new();
    paragraphs(&doc.body, &mut out);
    out
}

/// What is drawn: the text of the runs of the paragraphs that are not hidden (`w:vanish`).
fn shown_text(doc: &FlowDocument) -> String {
    let mut text = String::new();
    for p in all_paragraphs(doc) {
        for run in &p.runs {
            if run.format.hidden == Some(true) || run.style.hidden {
                continue;
            }
            match &run.kind {
                ibis_doc_model::FlowRunKind::Text(t) => text.push_str(t),
                ibis_doc_model::FlowRunKind::LineBreak => text.push('\n'),
                _ => {}
            }
        }
        text.push('\n');
    }
    text
}

fn saved(opened: &ibis_formats::Opened) -> String {
    export_presentation_to_markdown(&opened.presentation).unwrap()
}

// ---- R4: left aligned ----

#[test]
fn k0188_c1_a_markdown_document_is_not_justified() {
    let o = opened("justify.md");
    let mut justified = Vec::new();
    for p in all_paragraphs(flow(&o)) {
        if p.align == FlowAlign::Justify && p.direct.align != Some(FlowAlign::Justify) {
            justified.push(p.text());
        }
    }
    assert!(justified.is_empty(), "justified by the template, not by the user: {justified:?}");
}

#[test]
fn k0188_c3_the_new_document_template_stays_justified() {
    let opened = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    assert!(all_paragraphs(doc).iter().all(|p| p.align == FlowAlign::Justify), "a new document's paragraph is justified, as it was");
}

#[test]
fn k0188_c4_saving_writes_no_justify_unless_the_user_asked() {
    let o = opened("justify.md");
    let written = saved(&o);
    let wanted = String::from_utf8(input("justify.md")).unwrap().matches("align=justify").count();
    assert_eq!(written.matches("align=justify").count(), wanted, "{written}");
    assert!(!written.contains("jc"), "{written}");
}

#[test]
fn k0188_c7_one_template_for_every_way_to_open_markdown() {
    let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/markdown.rs")).unwrap();
    let code = source.split("#[cfg(test)]").next().unwrap();
    assert!(!code.contains("blank_file(") && code.contains("blank_markdown_file"), "markdown.rs makes its own document from the new-document template");
}

// ---- R1: links to headings ----

fn heading_ids(doc: &FlowDocument) -> Vec<(String, Vec<String>)> {
    all_paragraphs(doc)
        .iter()
        .filter(|p| !p.bookmarks.is_empty())
        .map(|p| (p.text(), p.bookmarks.clone()))
        .collect()
}

#[test]
fn k0188_a1_heading_ids_follow_github() {
    let o = opened("anchors.md");
    let ids = heading_ids(flow(&o));
    let id_of = |text: &str| ids.iter().find(|(t, _)| t.contains(text)).map(|(_, b)| b.clone()).unwrap_or_else(|| panic!("no heading {text:?} in {ids:?}"));
    for (heading, id) in [
        ("1. P1 概要", "1-p1-概要"),
        ("Q&A とは", "qa-とは"),
        ("Hello, World!", "hello-world"),
        ("a - b", "a---b"),
        ("記号 (かっこ) と「かぎ」", "記号-かっこ-とかぎ"),
        ("Über Cafe", "über-cafe"),
        ("1.2.3 番号", "123-番号"),
        ("閉じた見出し", "閉じた見出し"),
        ("Setext の見出し", "setext-の見出し"),
    ] {
        assert!(id_of(heading).iter().any(|b| b == id), "{heading:?} -> {id:?}, got {:?}", id_of(heading));
    }
}

#[test]
fn k0188_a2_the_same_heading_gets_a_number() {
    let o = opened("anchors.md");
    let ids: Vec<String> = heading_ids(flow(&o)).into_iter().filter(|(t, _)| t.contains("同じ見出し")).flat_map(|(_, b)| b).collect();
    assert_eq!(ids, ["同じ見出し", "同じ見出し-1", "同じ見出し-2"]);
}

#[test]
fn k0188_a4_a_link_to_a_heading_names_its_id() {
    let o = opened("anchors.md");
    let links: Vec<String> = all_paragraphs(flow(&o)).iter().flat_map(|p| p.runs.iter()).filter_map(|r| if let Some(Link::Anchor(n)) = &r.link { Some(n.clone()) } else { None }).collect();
    assert!(links.iter().any(|n| n == "1-p1-概要"), "{links:?}");
    let ids: Vec<String> = heading_ids(flow(&o)).into_iter().flat_map(|(_, b)| b).collect();
    assert!(!ids.is_empty());
}

#[test]
fn k0188_a6_saving_does_not_write_the_ids_of_headings() {
    let o = opened("anchors.md");
    let written = saved(&o);
    let source = String::from_utf8(input("anchors.md")).unwrap();
    assert_eq!(written.matches("{#").count(), source.matches("{#").count(), "only the explicit ids are written\n{written}");
}

// ---- R2, R3: style and comments are not drawn ----

#[test]
fn k0188_b1_style_and_comments_are_not_drawn() {
    let o = opened("style-comment.md");
    let text = shown_text(flow(&o));
    for hidden in ["HIDDEN-COMMENT-1", "HIDDEN-COMMENT-2", "HIDDEN-COMMENT-3", "HIDDEN-COMMENT-4", "HIDDEN-COMMENT-5", "HIDDEN-COMMENT-6", "hidden-style", "second-block", "inside-comment", "one-line", "inline }"] {
        assert!(!text.contains(hidden), "{hidden:?} is drawn:\n{text}");
    }
    for n in 1..=12 {
        assert!(text.contains(&format!("SHOWN-{n}")), "SHOWN-{n} is not drawn:\n{text}");
    }
}

#[test]
fn k0188_b3_code_shows_its_tags() {
    let o = opened("style-comment.md");
    let text = shown_text(flow(&o));
    for shown in ["CODE-COMMENT", "CODE-SPAN", "INDENTED-CODE", "in-fence"] {
        assert!(text.contains(shown), "{shown:?} is not drawn:\n{text}");
    }
}

#[test]
fn k0188_b5_saving_keeps_style_and_comments_as_written() {
    let o = opened("style-comment.md");
    let written = saved(&o);
    let source = String::from_utf8(input("style-comment.md")).unwrap();
    for kept in ["HIDDEN-COMMENT-1", "HIDDEN-COMMENT-2", "HIDDEN-COMMENT-3", "HIDDEN-COMMENT-4", "HIDDEN-COMMENT-5", "HIDDEN-COMMENT-6", ".hidden-style", ".one-line", ".inline"] {
        assert!(written.contains(kept), "{kept:?} is lost:\n{written}");
    }
    // The blocks that are HTML are written back as they were (the table's header and the page break are written the writer's way, as they always were).
    for block in ["<style>\n.hidden-style { color: red; }\n\np.second-block { margin: 0; }\n</style>", "<!--\n複数行のコメント HIDDEN-COMMENT-2\n\n空行をはさんでも、コメントの中。\n<style>.inside-comment { color: green }</style>\n-->"] {
        assert!(written.contains(block), "{block:?} is not written back as it was:\n{written}");
    }
    let _ = source;
}

#[test]
fn k0188_b4_the_page_break_comment_still_breaks_the_page() {
    let o = opened("style-comment.md");
    let breaks = all_paragraphs(flow(&o)).iter().filter(|p| p.direct.page_break_before == Some(true) || p.runs.iter().any(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::PageBreak))).count();
    assert!(breaks >= 1, "pagebreak lost");
}

// ---- U8: to .docx and back ----

#[test]
fn k0188_u8_a_docx_keeps_style_and_comments_as_hidden_text_and_a_round_trip_keeps_them() {
    let o = opened("style-comment.md");
    let docx = o.source.save(&o.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let again = ibis_formats::open(docx).unwrap();
    let doc = again.presentation.flow.as_ref().unwrap();
    // Hidden text (`w:vanish`) of the .docx: not drawn, kept.
    let mut hidden = String::new();
    for p in all_paragraphs(doc) {
        for run in &p.runs {
            if run.style.hidden {
                if let ibis_doc_model::FlowRunKind::Text(t) = &run.kind {
                    hidden.push_str(t);
                    hidden.push('\n');
                }
            }
        }
    }
    for kept in ["HIDDEN-COMMENT-1", "HIDDEN-COMMENT-2", "HIDDEN-COMMENT-3", "HIDDEN-COMMENT-4", "HIDDEN-COMMENT-5", "HIDDEN-COMMENT-6", ".hidden-style", ".one-line", ".inline"] {
        assert!(hidden.contains(kept), "{kept:?} is not hidden text of the .docx:\n{hidden}");
    }
    let shown = shown_text(doc);
    assert!(!shown.contains("HIDDEN-COMMENT") && !shown.contains("hidden-style"), "{shown}");
    // .md -> .docx -> .md keeps them.
    let written = export_presentation_to_markdown(&again.presentation).unwrap();
    for kept in ["HIDDEN-COMMENT-1", "HIDDEN-COMMENT-3", "HIDDEN-COMMENT-6", ".hidden-style", ".one-line"] {
        assert!(written.contains(kept), "{kept:?} is lost on the way back to .md:\n{written}");
    }
}

// ---- A3: <a name> and <a id> ----

#[test]
fn k0188_a3_anchor_tags_give_their_paragraph_a_bookmark_and_are_not_drawn() {
    let o = opened("anchors.md");
    let ids: Vec<(String, Vec<String>)> = all_paragraphs(flow(&o)).iter().map(|p| (p.text(), p.bookmarks.clone())).collect();
    let paragraph_of = |name: &str| ids.iter().find(|(_, b)| b.iter().any(|x| x == name)).unwrap_or_else(|| panic!("no paragraph with the bookmark {name:?}: {ids:?}"));
    assert!(paragraph_of("legacy-name").0.contains("name で付けたアンカーの段落"), "{:?}", paragraph_of("legacy-name"));
    assert!(paragraph_of("legacy-id").0.contains("id で付けたアンカーの段落"), "{:?}", paragraph_of("legacy-id"));
    let shown = shown_text(flow(&o));
    assert!(!shown.contains("<a name") && !shown.contains("<a id"), "an anchor tag is drawn:\n{shown}");
}

#[test]
fn k0188_a3_saving_writes_the_anchor_tags_as_they_were_and_no_bookmark_attribute() {
    let o = opened("anchors.md");
    let written = saved(&o);
    let source = String::from_utf8(input("anchors.md")).unwrap();
    for tag in source.lines().flat_map(|l| l.match_indices("<a name=").chain(l.match_indices("<a id=")).map(|(at, _)| l[at..].split('>').next().unwrap().to_string()).collect::<Vec<_>>()) {
        assert!(written.contains(&tag), "{tag:?} is not written back:\n{written}");
    }
    assert!(!written.contains("{#legacy"), "{written}");
}

// ---- A7 / C5: unmodified Save As .docx after window rebase ----

#[test]
fn k0188_a7_anchors_rebased_save_as_docx_keeps_body_bookmarks_and_links() {
    let o = opened("anchors.md");
    assert!(o.source.preserves_blank_baseline(), "Markdown source must keep its blank baseline across rebase");
    let rebased = std::sync::Arc::new(o.source).rebased(&o.presentation);
    let docx = rebased.save(&o.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let again = ibis_formats::open(docx).unwrap();
    let doc = again.presentation.flow.as_ref().unwrap();
    let bookmarks: Vec<String> = all_paragraphs(doc).iter().flat_map(|p| p.bookmarks.iter().cloned()).collect();
    let links: Vec<String> = all_paragraphs(doc)
        .iter()
        .flat_map(|p| p.runs.iter())
        .filter_map(|r| match &r.link {
            Some(Link::Anchor(a)) => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert!(all_paragraphs(doc).len() > 20, "saved docx must keep the Markdown body, got {} paragraphs", all_paragraphs(doc).len());
    for wanted in ["1-p1-概要", "hello-world", "同じ見出し", "同じ見出し-1", "同じ見出し-2", "legacy-name", "legacy-id", "my-anchor"] {
        assert!(bookmarks.iter().any(|b| b == wanted), "bookmark {wanted:?} missing after rebased save: {bookmarks:?}");
        assert!(links.iter().any(|l| l == wanted), "anchor link {wanted:?} missing after rebased save: {links:?}");
    }
}

#[test]
fn k0188_c5_justify_rebased_save_as_docx_keeps_body_and_left_normal() {
    let o = opened("justify.md");
    let rebased = std::sync::Arc::new(o.source).rebased(&o.presentation);
    let docx = rebased.save(&o.presentation, ibis_formats::SaveOptions::default()).unwrap();
    // styles.xml's Normal style must not carry `jc both` (Word opens it left aligned).
    let pkg = ibis_formats::ibis_ooxml::Package::open(docx.clone()).unwrap();
    let styles_xml = String::from_utf8(pkg.read("word/styles.xml").unwrap().to_vec()).unwrap();
    let normal_start = styles_xml.find(r#"w:name w:val="Normal""#).expect("Normal style in styles.xml");
    let normal_end = normal_start + styles_xml[normal_start..].find("</w:style>").expect("end of Normal style");
    assert!(!styles_xml[normal_start..normal_end].contains(r#"w:val="both""#), "Normal style must not have jc both: {}", &styles_xml[normal_start..normal_end]);
    let again = ibis_formats::open(docx).unwrap();
    let doc = again.presentation.flow.as_ref().unwrap();
    let paras = all_paragraphs(doc);
    assert!(paras.iter().any(|p| p.text().contains("これは長い段落です")), "saved docx lost justify.md body");
    for p in &paras {
        if p.text().contains("意図して両端揃えにした段落です") {
            assert_eq!(p.align, FlowAlign::Justify, "explicit {{align=justify}} must stay justified");
        } else if p.text().contains("これは長い段落です") || p.text().contains("箇条書きの長い項目です") || p.text().contains("引用の長い段落です") {
            assert_ne!(p.align, FlowAlign::Justify, "ordinary paragraph must stay left-aligned: {:?}", p.text());
        }
    }
}
