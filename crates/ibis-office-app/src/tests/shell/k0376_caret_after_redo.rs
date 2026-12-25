// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0376: after an undo and a redo the caret stays before the text that came back, and what is typed next lands in the wrong place (test design:
//! `tasks/doc/test-design/K0375-K0377-android.md`; C01... are its numbers). The expected places are Word's, measured (`tasks/doc/requests/K0376-word-caret-after-redo.md`).
use crate::docx::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use ibis_doc_model::FlowPos;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0376_c01_a_redo_leaves_the_caret_where_the_edit_left_it", c01_redo as fn()),
        ("docx::k0376_c02_typing_after_a_redo_goes_on_from_the_edit", c02_typing),
        ("docx::k0376_c03_an_undo_puts_the_selection_back", c03_undo),
        ("docx::k0376_c04_the_menu_does_what_the_keys_do", c04_menu),
        ("docx::k0376_c05_the_caret_moved_away_comes_back_to_the_edit", c05_moved),
    ]
}

/// One edit: its name, the selection before it (paragraph and offset, twice), the keys (`"text:..."` is typed), and Word's text and caret after it.
type Case = (&'static str, (usize, usize), (usize, usize), &'static [&'static str], &'static str, (usize, usize));

/// Word's (the text is "12345678" and "tail"; `|` is a paragraph's end).
const CASES: [Case; 11] = [
    ("type", (0, 2), (0, 2), &["text:abc"], "12abc345678|tail", (0, 5)),
    ("enter", (0, 2), (0, 2), &["enter"], "12|345678|tail", (1, 0)),
    ("backspace", (0, 4), (0, 4), &["backspace", "backspace"], "125678|tail", (0, 2)),
    ("delete", (0, 2), (0, 2), &["delete", "delete"], "125678|tail", (0, 2)),
    ("delete a selection", (0, 2), (0, 5), &["delete"], "12678|tail", (0, 2)),
    ("type over a selection", (0, 2), (0, 5), &["text:X"], "12X678|tail", (0, 3)),
    ("cut", (0, 2), (0, 5), &["cmd-x"], "12678|tail", (0, 2)),
    ("paste", (0, 2), (0, 2), &["paste:67"], "1267345678|tail", (0, 4)),
    ("join with backspace", (1, 0), (1, 0), &["backspace"], "12345678tail", (0, 8)),
    ("join with delete", (0, 8), (0, 8), &["delete"], "12345678tail", (0, 8)),
    ("type, enter, type", (0, 2), (0, 2), &["text:a", "enter", "text:b"], "12a|b345678|tail", (1, 1)),
];

fn paragraphs(s: &mut Scenario) -> String {
    let n = s.document().body.len();
    (0..n).map(|i| s.paragraph(i).1).collect::<Vec<_>>().join("|")
}

/// The selection as (paragraph, offset) pairs, the earlier end first.
fn selection(s: &mut Scenario) -> ((usize, usize), (usize, usize)) {
    let (a, b) = s.selection().expect("a caret in the text");
    let n = s.document().body.len();
    let ids: Vec<u32> = (0..n).map(|i| s.paragraph(i).0).collect();
    let place = |p: FlowPos| (ids.iter().position(|id| FlowPos::new(*id, p.offset) == p).expect("a paragraph of the body"), p.offset);
    let (a, b) = (place(a), place(b));
    (a.min(b), a.max(b))
}

fn select(s: &mut Scenario, from: (usize, usize), to: (usize, usize)) {
    let id = s.paragraph(from.0).0;
    s.click_text(FlowPos::new(id, from.1));
    for _ in from.1..to.1 {
        s.key("shift-right");
    }
    assert_eq!(selection(s), (from, to), "setup: the selection");
}

fn new_text() -> Scenario {
    // (The document that File > New makes; `Scenario::new_document`'s has no paragraph to press.)
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();
    let id = s.paragraph(0).0;
    s.click_text(FlowPos::new(id, 0));
    s.type_text("12345678");
    s.key("enter");
    s.type_text("tail");
    s.settle();
    assert_eq!(paragraphs(&mut s), "12345678|tail", "setup");
    s
}

fn run(s: &mut Scenario, keys: &[&str]) {
    for k in keys {
        if let Some(text) = k.strip_prefix("text:") {
            s.type_text(text);
        } else if let Some(text) = k.strip_prefix("paste:") {
            let text = text.to_string();
            s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text)));
            s.key("cmd-v");
        } else {
            s.key(k);
        }
    }
    s.settle();
}

/// The edit made, then taken back whole (as many undos as this app's steps are, which is not this request's matter): the number of undos.
fn edit_and_undo(s: &mut Scenario, case: &Case, undo: &dyn Fn(&mut Scenario)) -> usize {
    select(s, case.1, case.2);
    run(s, case.3);
    assert_eq!((paragraphs(s), selection(s)), (case.4.to_string(), (case.5, case.5)), "{}: setup, the edit itself", case.0);
    for n in 1..=8 {
        undo(s);
        if paragraphs(s) == "12345678|tail" {
            return n;
        }
    }
    panic!("{}: not taken back: {}", case.0, paragraphs(s));
}

fn each(f: impl Fn(&mut Scenario, &Case) -> Result<(), String>) {
    let bad: Vec<String> = CASES.iter().filter_map(|c| f(&mut new_text(), c).err().map(|e| format!("{}: {e}", c.0))).collect();
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), CASES.len(), bad.join("\n"));
}

fn keys_undo(s: &mut Scenario) {
    s.key("cmd-z");
}

fn same<T: PartialEq + std::fmt::Debug>(got: T, want: T) -> Result<(), String> {
    if got == want { Ok(()) } else { Err(format!("{got:?}, Word: {want:?}")) }
}

/// C01: redone, the text is the edit's and the caret is where the edit left it.
fn c01_redo() {
    each(|s, c| {
        for _ in 0..edit_and_undo(s, c, &keys_undo) {
            s.key("cmd-shift-z");
        }
        same((paragraphs(s), selection(s)), (c.4.to_string(), (c.5, c.5)))
    });
}

/// C02: a letter typed after the redo stands right after the edit.
fn c02_typing() {
    each(|s, c| {
        for _ in 0..edit_and_undo(s, c, &keys_undo) {
            s.key("cmd-shift-z");
        }
        s.type_text("Z");
        let mut want: Vec<String> = c.4.split('|').map(str::to_string).collect();
        want[c.5.0].insert(c.5.1, 'Z');
        same(paragraphs(s), want.join("|"))
    });
}

/// C03: taken back, the selection is the one before the edit (a selected range is selected again).
fn c03_undo() {
    each(|s, c| {
        edit_and_undo(s, c, &keys_undo);
        same(selection(s), (c.1, c.2))
    });
}

/// C04: the menu's Undo and Redo leave the caret where the keys do.
fn c04_menu() {
    each(|s, c| {
        for _ in 0..edit_and_undo(s, c, &|s| s.menu("edit.undo")) {
            s.menu("edit.redo");
        }
        same((paragraphs(s), selection(s)), (c.4.to_string(), (c.5, c.5)))
    });
}

/// C05: the caret moved to the second paragraph after the edit: undo and redo bring it back to the edit.
fn c05_moved() {
    let mut s = new_text();
    select(&mut s, (0, 2), (0, 2));
    s.type_text("ab");
    select(&mut s, (1, 0), (1, 0));
    // (As many undos as this app's steps are: `edit_and_undo`.)
    let undos = (1..=2).find(|_| {
        s.key("cmd-z");
        paragraphs(&mut s) == "12345678|tail"
    });
    assert_eq!((paragraphs(&mut s), selection(&mut s)), ("12345678|tail".to_string(), ((0, 2), (0, 2))), "undone");
    for _ in 0..undos.expect("undone") {
        s.key("cmd-shift-z");
    }
    assert_eq!((paragraphs(&mut s), selection(&mut s)), ("12ab345678|tail".to_string(), ((0, 4), (0, 4))), "redone");
}
