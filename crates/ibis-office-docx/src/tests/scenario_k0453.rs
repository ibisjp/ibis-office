// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0453: an index (INDEX) is made again when Word makes it again, and only then: a file that asks for it as it is opened, and 更新. The files and Word's answers are in `test/fixtures/k0453` (`make.py`,
//! `word.ps1`, `word.tsv`). Design: tasks/doc/test-design/K0453.md.

use ibis_doc_model::flow_command::{self, FlowPos};
use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRunKind};

use crate::ext::*;
use crate::scenarios::DocSteps;
use crate::shell::scenario::{Scenario, repo_root};

const FILES: [&str; 10] = ["plain", "settings", "dirty", "both", "locked", "places", "none-ja", "none-en", "none-kind", "by-hand"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0453_t01_opened_the_index_is_as_word_has_it", t01_opened_the_index_is_as_word_has_it),
        ("docx::k0453_t02_an_edit_and_a_save_leave_the_index", t02_an_edit_and_a_save_leave_the_index),
        ("docx::k0453_t03_updated_the_index_has_words_entries", t03_updated_the_index_has_words_entries),
        ("docx::k0453_t04_a_correction_by_hand_goes_only_with_an_update", t04_a_correction_by_hand_goes_only_with_an_update),
        ("docx::k0453_t05_an_entry_marked_waits_for_the_update", t05_an_entry_marked_waits_for_the_update),
        ("docx::k0453_t06_no_entries_is_said_as_word_says_it", t06_no_entries_is_said_as_word_says_it),
    ]
}

fn open(file: &str) -> Scenario {
    Scenario::open(&format!("test/fixtures/k0453/files/{file}.docx"))
}

/// What Word had for `file` after `what`: its paragraphs with text (`^`: a section break of the columns).
fn word(file: &str, what: &str) -> Vec<String> {
    let tsv = std::fs::read_to_string(repo_root().join("test/fixtures/k0453/word.tsv")).unwrap();
    let line = tsv.lines().map(|l| l.split('\t').collect::<Vec<_>>()).find(|f| f[0] == file && f.get(1) == Some(&what)).unwrap_or_else(|| panic!("{file}, {what}"));
    line[2].replace('^', "").split('|').filter(|t| !t.is_empty()).map(str::to_string).collect()
}

/// The paragraphs of the index's field that have text.
fn paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    let body: Vec<&FlowParagraph> = doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect();
    let start = body.iter().position(|p| p.field_start.as_deref().is_some_and(|i| i.starts_with("INDEX"))).expect("the index");
    let end = start + body[start..].iter().position(|p| p.field_end).expect("its end");
    body[start..=end].iter().copied().filter(|p| !text(p).is_empty()).collect()
}

fn text(p: &FlowParagraph) -> String {
    let shown = |k: &FlowRunKind| match k {
        FlowRunKind::Text(t) => t.clone(),
        FlowRunKind::Field { shown, .. } | FlowRunKind::PageRef { shown, .. } => shown.clone(),
        _ => String::new(),
    };
    p.runs.iter().map(|r| shown(&r.kind)).collect()
}

fn index(doc: &FlowDocument) -> Vec<String> {
    paragraphs(doc).into_iter().map(text).collect()
}

/// The index of the file as it was saved, read with nothing made again.
fn saved(s: &mut Scenario, name: &str) -> Vec<String> {
    s.save_as(name);
    index(s.reopen().flow.as_deref().expect("a document"))
}

/// The caret in the last paragraph ("end"), outside of the index.
fn click_the_end(s: &mut Scenario) {
    let last = flow_command::all_paragraphs(&s.document()).iter().rev().find(|p| p.text() == "end").map(|p| p.id).unwrap();
    s.click_text(FlowPos::new(last, 1));
}

/// 挿入 > 索引 of a document that has one: it is made again.
fn update(s: &mut Scenario) {
    click_the_end(s);
    s.menu("docx.index");
}

fn check(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} differ\n{}", wrong.len(), wrong.join("\n"));
}

fn t01_opened_the_index_is_as_word_has_it() {
    let mut wrong = Vec::new();
    for file in FILES {
        let mut s = open(file);
        let (now, want) = (index(&s.document()), word(file, "opened"));
        if now != want {
            wrong.push(format!("{file}: {now:?}, Word {want:?}"));
        }
        assert!(!s.with(|e, _| e.document.can_undo()), "{file}: no undo step");
    }
    check(wrong);
}

fn t02_an_edit_and_a_save_leave_the_index() {
    let mut wrong = Vec::new();
    for file in FILES {
        let mut s = open(file);
        click_the_end(&mut s);
        s.type_text("Q");
        let want = word(file, "saved");
        for (what, now) in [("typed", index(&s.document())), ("saved", saved(&mut s, &format!("k0453-t02-{file}.docx")))] {
            if now != want {
                wrong.push(format!("{file}, {what}: {now:?}, Word {want:?}"));
            }
        }
    }
    check(wrong);
}

fn t03_updated_the_index_has_words_entries() {
    let mut wrong = Vec::new();
    for file in FILES.into_iter().filter(|f| !f.starts_with("none")) {
        let mut s = open(file);
        update(&mut s);
        let (now, want) = (index(&s.document()), word(file, "updated"));
        if now != want {
            wrong.push(format!("{file}: {now:?}, Word {want:?}"));
        }
    }
    check(wrong);
}

/// As in Word (`word.tsv`, corrected).
fn t04_a_correction_by_hand_goes_only_with_an_update() {
    let mut s = open("plain");
    update(&mut s);
    let made = index(&s.document());
    let at = paragraphs(&s.document()).last().map(|p| FlowPos::new(p.id, 0)).unwrap();
    s.update(|e, _, cx| e.set_caret(at, false, cx));
    s.type_text("BY HAND ");
    let corrected = index(&s.document());
    let mut want = made.clone();
    want.last_mut().unwrap().insert_str(0, "BY HAND ");
    assert_eq!(corrected, want, "typed");
    assert_eq!(saved(&mut s, "k0453-t04.docx"), corrected, "saved");
    let path = s.dir().join("k0453-t04.docx");
    // (One window at a time.)
    drop(s);
    let mut again = Scenario::open(path.to_str().unwrap());
    assert_eq!(index(&again.document()), corrected, "opened again");
    click_the_end(&mut again);
    again.type_text("Q");
    assert_eq!(index(&again.document()), corrected, "a letter typed elsewhere");
    // (The caret is still out of the index, in "eQnd".)
    again.menu("docx.index");
    assert_eq!(index(&again.document()), made, "updated");
    again.key("cmd-z");
    assert_eq!(index(&again.document()), corrected, "undone");
}

fn t05_an_entry_marked_waits_for_the_update() {
    let mut s = open("plain");
    let first = flow_command::all_paragraphs(&s.document())[0].id;
    s.click_text(FlowPos::new(first, 0));
    for _ in 0..3 {
        s.key("shift-right");
    }
    s.menu("docx.index.mark");
    assert_eq!(index(&s.document()), word("marked", "an entry marked"));
    update(&mut s);
    assert!(index(&s.document()).contains(&"one, 1".to_string()), "{:?}", index(&s.document()));
}

/// The words are Word's in Japanese, in bold and the style of the entries; the language is that of the window, not of the document (an English document has them in Japanese too).
fn t06_no_entries_is_said_as_word_says_it() {
    for file in FILES.into_iter().filter(|f| f.starts_with("none")) {
        let mut s = open(file);
        update(&mut s);
        let doc = s.document();
        assert_eq!(index(&doc), word(file, "updated"), "{file}");
        let p = paragraphs(&doc)[0];
        let name = p.style.as_ref().and_then(|id| doc.styles.styles.get(id)).map(|s| s.name.to_ascii_lowercase());
        assert_eq!(name.as_deref(), Some("index 1"), "{file}");
        assert!(p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::Text(_))).all(|r| r.style.bold), "{file}: bold");
    }
}
