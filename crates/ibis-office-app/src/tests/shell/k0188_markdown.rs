// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0188 (`tasks/doc/test-design/K0188-markdown.md`), the parts that need the window: a click on a link to a heading goes to it (A5), and what is not drawn is not laid out (B6).
use crate::shell::scenario::{Scenario, forget_drawn_texts};
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use ibis_doc_model::{Block, FlowPos, Link};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0188_a5_a_link_to_a_heading_goes_to_it", a5 as fn()), ("docx::k0188_b6_style_and_comments_are_not_laid_out", b6), ("docx::k0188_hidden_text_keeps_its_line_unless_the_mark_is_hidden_too", hidden_mark)]
}

/// Every paragraph of the body and of the tables, in order.
fn paragraphs(blocks: &[Block], out: &mut Vec<ibis_doc_model::FlowParagraph>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.push(p.clone()),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| paragraphs(&c.blocks, out)),
        }
    }
}

fn a5() {
    forget_drawn_texts();
    let mut s = Scenario::open("test/editing/k0188/anchors.md");
    let mut all = Vec::new();
    paragraphs(&s.document().body, &mut all);
    // (the paragraph the link is in, where in it, the name it goes to)
    let mut links = Vec::new();
    for p in &all {
        let mut at = 0;
        for run in &p.runs {
            if let Some(Link::Anchor(name)) = &run.link {
                links.push((p.id, at, name.clone()));
                break;
            }
            at += run.len();
        }
    }
    assert!(links.len() >= 15, "the table of contents has its links: {}", links.len());
    let mut went = 0;
    let mut stayed = Vec::new();
    for (para, at, name) in links {
        let target = all.iter().find(|p| p.bookmarks.iter().any(|b| *b == name)).map(|p| p.id);
        let first = s.document().body.first().map(|b| match b { Block::Paragraph(p) => p.id, Block::Table(_) => 0 }).unwrap_or(0);
        s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
        let moved = s.update(|e, _, cx| e.follow_link(FlowPos::new(para, at), cx));
        let caret = s.with(|e, _| e.text_selection().map(|(_, c)| c.para));
        match target {
            Some(id) => {
                assert!(moved, "{name}: the link is followed");
                assert_eq!(caret, Some(id), "{name}: the caret is at the start of the heading");
                went += 1;
            }
            None => {
                assert!(!moved, "{name}: there is no heading, nothing happens");
                assert_eq!(caret, Some(first), "{name}: the caret stays");
                stayed.push(name);
            }
        }
    }
    // The 18 links of the table of contents are all pressed. 17 have a heading or an anchor (`<a name>`, `<a id>`, A3), and `no-such-heading` has none.
    assert_eq!(went, 17, "{went} links went to their headings, these stayed: {stayed:?}");
    assert_eq!(stayed, ["no-such-heading"]);
    assert!(stayed.iter().any(|n| n == "no-such-heading"), "{stayed:?}");
}

fn b6() {
    use crate::docx::flow_layout::{Item, pages};
    let mut s = Scenario::open("test/editing/k0188/style-comment.md");
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));
    let texts: String = laid.pages.iter().flat_map(|p| p.items.iter()).filter_map(|item| if let Item::Text { text, .. } = item { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n");
    for n in 1..=12 {
        assert!(texts.contains(&format!("SHOWN-{n}")), "SHOWN-{n} is laid out: {texts}");
    }
    for hidden in ["HIDDEN-COMMENT", "hidden-style", "second-block", "inside-comment", "one-line", ".inline"] {
        assert!(!texts.contains(hidden), "{hidden} is laid out: {texts}");
    }
}

/// The distance between the baselines of the first and the second text of the first page of a .docx.
fn gap(file: &str) -> f32 {
    use crate::docx::flow_layout::pages;
    let mut s = Scenario::open(&format!("test/editing/k0188/{file}"));
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));
    let y_of = |word: &str| laid.pages[0].items.iter().find_map(|item| if let crate::docx::flow_layout::Item::Text { y, text, .. } = item && text.contains(word) { Some(*y) } else { None }).unwrap_or_else(|| panic!("{file}: no text {word}"));
    y_of("SECOND") - y_of("FIRST")
}

/// Word: a paragraph of hidden text only keeps an empty line when its mark is not hidden, and takes no room when the mark is hidden too (`w:pPr/w:rPr/w:vanish`).
/// A Markdown comment is the second kind, and an ordinary .docx with hidden text is the first (the line stays).
fn hidden_mark() {
    let none = gap("hidden-none.docx");
    let text_only = gap("hidden-text-only.docx");
    let both = gap("hidden-text-and-mark.docx");
    assert!((both - none).abs() < 0.01, "the paragraph whose text and mark are hidden takes no room: {both} against {none}");
    assert!(text_only > none + 5.0, "the paragraph whose text only is hidden keeps its line: {text_only} against {none}");
}
