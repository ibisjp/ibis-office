// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where Undo and Redo leave the caret in a document (K0376; found on Android: "abc" undone and redone left "ab|c", and the "xyz" typed next went into the word). The places wanted are Word's
//! (16.0.20625 through COM, 2026-12-24, the numbers A1... of `history_selection.rs`'s measurement); for Redo of a paragraph mark, Word's with the keys pressed by hand (12 / X34).
use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::history_caret_h1_typing_goes_on_after_the_word_redo_brought_back", typing_goes_on),
        ("docx::history_caret_h2_a_paragraph_mark_and_a_deletion", mark_and_deletion),
        ("docx::history_caret_h3_what_was_selected_is_selected_again", selection_comes_back),
        ("docx::history_caret_h4_the_text_of_a_header_undone_from_the_body", header_from_the_body),
    ]
}

fn paragraphs(s: &mut Scenario) -> Vec<(u32, String)> {
    s.document().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.id, p.text())) } else { None }).collect()
}

fn texts(s: &mut Scenario) -> Vec<String> {
    paragraphs(s).into_iter().map(|p| p.1).collect()
}

fn caret(s: &mut Scenario) -> FlowPos {
    s.with(|e, _| e.doc_state().and_then(|d| d.caret)).expect("a caret")
}

fn empty() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s.settle();
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s
}

fn typing_goes_on() {
    let mut s = empty();
    s.type_text("abc");
    while texts(&mut s)[0] != "" {
        let before = texts(&mut s);
        s.key("cmd-z");
        assert_ne!(texts(&mut s), before, "Undo takes something back");
    }
    assert_eq!(caret(&mut s).offset, 0);
    while texts(&mut s)[0] != "abc" {
        let before = texts(&mut s);
        s.key("cmd-shift-z");
        assert_ne!(texts(&mut s), before, "Redo brings something back");
        let now = texts(&mut s)[0].chars().count();
        assert_eq!(caret(&mut s).offset, now, "the caret is after what Redo brought back");
    }
    s.type_text("xyz");
    assert_eq!(texts(&mut s)[0], "abcxyz");
}

fn mark_and_deletion() {
    let mut s = empty();
    s.type_text("abcd");
    let id = paragraphs(&mut s)[0].0;
    // A paragraph mark in the middle, undone and redone: the caret is at the start of the second paragraph.
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 2), false, cx));
    s.key("enter");
    let split = caret(&mut s);
    assert_eq!(texts(&mut s), ["ab", "cd"], "setup");
    s.key("cmd-z");
    assert_eq!((texts(&mut s), caret(&mut s)), (vec!["abcd".to_string()], FlowPos::new(id, 2)));
    s.key("cmd-shift-z");
    assert_eq!((texts(&mut s), caret(&mut s)), (vec!["ab".to_string(), "cd".to_string()], split));
    s.type_text("X");
    assert_eq!(texts(&mut s), ["ab", "Xcd"], "what is typed after Redo goes into the second paragraph, as in Word");
    s.key("cmd-z");
    // A deletion undone from elsewhere: after the text that came back.
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 1), false, cx));
    s.key("backspace");
    s.update(|e, _, cx| e.set_caret(split, false, cx));
    s.key("cmd-z");
    assert_eq!((texts(&mut s), caret(&mut s)), (vec!["ab".to_string(), "cd".to_string()], FlowPos::new(id, 1)));
}

/// B3, B4, C3, D1, G1, G2: Undo selects what was selected before the edit, wherever the caret has gone since; Redo puts the caret after the edit.
fn selection_comes_back() {
    let selected = |s: &mut Scenario| s.with(|e, _| e.text_selection()).expect("a caret");
    for (what, after, offset) in [("delete", "ad", 1), ("cmd-x", "ad", 1), ("X", "aXd", 2), ("cmd-b", "abcd", 3)] {
        for backwards in [false, true] {
            let mut s = empty();
            s.type_text("abcd");
            let id = paragraphs(&mut s)[0].0;
            let (from, to) = if backwards { (3, 1) } else { (1, 3) };
            let (from, to) = (FlowPos::new(id, from), FlowPos::new(id, to));
            s.update(|e, _, cx| {
                e.set_caret(from, false, cx);
                e.set_caret(to, true, cx);
            });
            s.settle();
            if what == "X" { s.type_text("X") } else { s.key(what) }
            assert_eq!(texts(&mut s), [after], "setup, {what}");
            s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
            s.settle();
            s.key("cmd-z");
            assert_eq!((texts(&mut s), selected(&mut s)), (vec!["abcd".to_string()], (from, to)), "{what}, backwards {backwards}: undone");
            s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
            s.settle();
            s.key("cmd-shift-z");
            let want = if what == "cmd-b" { (from, to) } else { (FlowPos::new(id, offset), FlowPos::new(id, offset)) };
            assert_eq!((texts(&mut s), selected(&mut s)), (vec![after.to_string()], want), "{what}, backwards {backwards}: redone");
        }
    }
}

/// H1: an edit of the header undone from the body: the caret stays in the body.
fn header_from_the_body() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let (body, _) = s.paragraph(0);
    let header = s.document().header.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None });
    let header = header.expect("setup: the file has a header");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(header, 0), false, cx));
    s.settle();
    s.type_text("X");
    let at = FlowPos::new(body, 1);
    s.update(|e, _, cx| e.set_caret(at, false, cx));
    s.settle();
    s.key("cmd-z");
    assert!(!s.document().header.iter().any(|b| matches!(b, Block::Paragraph(p) if p.text().starts_with('X'))), "undone");
    assert_eq!(caret(&mut s), at);
}
