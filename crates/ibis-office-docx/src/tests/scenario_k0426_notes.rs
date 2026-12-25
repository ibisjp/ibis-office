// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0426: a paragraph with a note's number is kept by the number it shows, not by its page and the count of pages. So whatever changes the numbers (a note put in or taken out before it, a
//! paragraph that goes on to another page where they start again at each page or section) has to lay it out again: the pages after each edit are those of a layout with nothing kept.
use std::collections::BTreeMap;
use std::sync::Arc;

use ibis_doc_model::flow_command::{self, FlowPos};
use ibis_doc_model::{Block, FlowDocument, FlowRunKind, NoteRestart};

use super::flow_layout::{self, Item, Pagination};
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0426_footnotes_after_an_edit_are_numbered_as_in_a_fresh_layout", footnotes),
        ("docx::k0426_endnotes_after_an_edit_are_numbered_as_in_a_fresh_layout", endnotes),
    ]
}

const PARAGRAPHS: usize = 60;

/// Sixty paragraphs with a note in each, in two sections; `more` letters make the text longer: with some number of them one more digit takes the note's number to the next line.
fn document(endnotes: bool, restart: NoteRestart, more: usize) -> FlowDocument {
    let file = super::issue228_tests::make_sections(&format!("k0426-{endnotes}-{restart:?}"), &[None; PARAGRAPHS], PARAGRAPHS / 2, "continuous", false);
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join(file)).expect("the file");
    let mut doc = Arc::unwrap_or_clone(ibis_formats::read(&bytes).expect("read").flow.expect("a document"));
    for block in doc.body.iter_mut() {
        let Block::Paragraph(p) = block else { continue };
        p.runs[0].kind = FlowRunKind::Text(format!("{}{}", "The words of a line. ".repeat(4), "i".repeat(more)));
        if let Some(section) = p.section.as_mut() {
            let page = &mut Arc::make_mut(section).page;
            (page.footnotes.restart, page.endnotes.restart) = (restart, restart);
        }
    }
    (doc.page.footnotes.restart, doc.page.endnotes.restart) = (restart, restart);
    if endnotes {
        let command = flow_command::convert_notes(&doc, true).expect("footnotes to turn into endnotes");
        flow_command::apply_to(&mut doc, command).expect("endnotes");
    }
    doc
}

fn printed(pages: &Pagination) -> Vec<String> {
    pages.pages.iter().map(|p| format!("{p:?}")).collect()
}

/// How many lines each paragraph has.
fn lines(pages: &Pagination) -> BTreeMap<u32, usize> {
    let mut at: BTreeMap<u32, std::collections::BTreeSet<(usize, i32)>> = BTreeMap::new();
    for (n, page) in pages.pages.iter().enumerate() {
        for item in &page.items {
            if let Item::Line { para, y, h, .. } = item {
                at.entry(*para).or_default().insert((n, (y + h).round() as i32));
            }
        }
    }
    at.into_iter().map(|(para, lines)| (para, lines.len())).collect()
}

fn check(endnotes: bool) {
    let mut s = Scenario::start_view();
    for restart in [NoteRestart::Continuous, NoteRestart::EachSection, NoteRestart::EachPage] {
        // (Endnotes do not start again at a page.)
        if endnotes && restart == NoteRestart::EachPage {
            continue;
        }
        let (mut wrapped, mut pages) = (0, 0);
        for more in 0..40 {
        let what = format!("endnotes {endnotes}, {restart:?}, {more} letters more");
        let start = document(endnotes, restart, more);
        let paragraph = |doc: &FlowDocument, i: usize| match &doc.body[i] {
            Block::Paragraph(p) => p.clone(),
            Block::Table(_) => panic!("a paragraph"),
        };
        let with_note = |doc: &FlowDocument, i: usize| {
            let mut doc = doc.clone();
            let (commands, _) = flow_command::insert_note(&doc, FlowPos::new(paragraph(&doc, i).id, 3), endnotes).expect("a note");
            commands.into_iter().for_each(|c| {
                flow_command::apply_to(&mut doc, c).expect("the note is put in");
            });
            doc
        };
        let without_note = |doc: &FlowDocument, i: usize| {
            let mut doc = doc.clone();
            let Block::Paragraph(p) = &mut doc.body[i] else { panic!("a paragraph") };
            p.runs.retain(|r| !matches!(r.kind, FlowRunKind::NoteRef { .. }));
            doc
        };
        let moved_down = |doc: &FlowDocument| {
            let mut doc = doc.clone();
            for _ in 0..7 {
                let mut p = paragraph(&doc, 1);
                p.id = doc.new_id();
                p.runs.retain(|r| matches!(r.kind, FlowRunKind::Text(_)));
                doc.body.insert(1, Block::Paragraph(p));
            }
            doc
        };
        let one_more = with_note(&start, 2);
        let edits = [("as opened", start.clone()), ("one more note", one_more.clone()), ("the first note taken out", without_note(&one_more, 0)), ("as opened again", start.clone()), ("seven paragraphs more", moved_down(&start)), ("a note more after them", with_note(&moved_down(&start), 3))];
        flow_layout::clear_layout_caches();
        let mut before: Option<Arc<Pagination>> = None;
        let docs: Vec<(&str, Arc<FlowDocument>)> = edits.into_iter().map(|(name, d)| (name, Arc::new(d))).collect();
        // First one after the other, each with what is kept of those before it...
        let kept: Vec<Arc<Pagination>> = docs.iter().map(|(_, d)| s.with(|e, _| flow_layout::pages(d, &e.resources))).collect();
        // ... then each with nothing kept.
        for ((name, doc), kept) in docs.iter().zip(&kept) {
            flow_layout::clear_layout_caches();
            let fresh = s.with(|e, _| flow_layout::pages(doc, &e.resources));
            let first = printed(kept).iter().zip(&printed(&fresh)).position(|(a, b)| a != b);
            assert!(first.is_none() && kept.pages.len() == fresh.pages.len(), "{what}, {name}: page {first:?} is not as in a fresh layout");
            if let Some(before) = &before {
                assert!(printed(before) != printed(&fresh), "{what}, {name}: the edit changes the pages");
                let (was, now) = (lines(before), lines(&fresh));
                wrapped += was.iter().filter(|(para, n)| now.get(para).is_some_and(|m| m != *n)).count();
            }
            before = Some(fresh);
        }
        pages = pages.max(kept[0].pages.len());
        }
        println!("k0426 endnotes {endnotes}, {restart:?}: {pages} pages, {wrapped} paragraphs with another number of lines");
        assert!(wrapped > 0, "endnotes {endnotes}, {restart:?}: a number of one more digit takes a line more somewhere");
    }
}

fn footnotes() {
    check(false);
}

fn endnotes() {
    check(true);
}
