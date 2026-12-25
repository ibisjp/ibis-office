// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0455 on the screen (design: tasks/doc/test-design/K0455.md; W01... are its numbers): the alignment buttons' keys on a text box of a file, saved and opened again. The files:
//! `scripts/gen-k0455-fixtures.py`.
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, Presentation, TextAlign};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0455_w01_a_selected_box_is_aligned_by_each_key_and_saved", w01_selected as fn()),
        ("docx::k0455_w02_the_paragraph_typed_in_is_aligned_and_saved", w02_caret),
        ("docx::k0455_w03_undone_the_file_is_as_it_was_and_done_again_it_is_saved", w03_undo),
    ]
}

/// Ctrl+L, E, R, J (Word's).
const KEYS: [(&str, TextAlign); 4] = [("cmd-l", TextAlign::Left), ("cmd-e", TextAlign::Center), ("cmd-r", TextAlign::Right), ("cmd-j", TextAlign::Justify)];

/// Where the first shape of the body is, and the alignment of each of its lines.
fn first_box(p: &Presentation) -> (FlowPos, Vec<TextAlign>) {
    for block in &p.flow.as_deref().expect("a document").body {
        let Block::Paragraph(q) = block else { continue };
        let mut offset = 0;
        for run in &q.runs {
            if let FlowRunKind::Shape(s) = &run.kind
                && let Some(body) = s.text_body()
            {
                return (FlowPos::new(q.id, offset), body.paragraphs.iter().map(|p| p.align.unwrap_or(body.style.align)).collect());
            }
            offset += run.len();
        }
    }
    panic!("a text box")
}

fn open() -> (Scenario, FlowPos, Vec<TextAlign>) {
    let mut s = Scenario::open("test/fixtures/k0455/floating.docx");
    let (at, aligns) = s.with(|e, _| first_box(e.presentation()));
    (s, at, aligns)
}

fn saved(s: &mut Scenario, name: &str) -> Vec<TextAlign> {
    let path = s.save_as(name);
    first_box(&ibis_formats::read(&std::fs::read(path).unwrap()).unwrap()).1
}

/// Each of the `lines` of the box where the command puts it: the last three are of paragraphs that run right to left, whose left is the right edge (K0458, as in Word).
fn given(align: TextAlign, lines: usize) -> Vec<TextAlign> {
    (0..lines).map(|n| align.of_paragraph(n + 3 >= lines)).collect()
}

/// W01: the box selected (not its text).
fn w01_selected() {
    for (key, align) in KEYS {
        let (mut s, at, before) = open();
        s.update(move |e, _, cx| {
            e.select_shape(at, &[]);
            cx.notify();
        });
        s.settle();
        s.key(key);
        s.settle();
        assert_eq!(s.with(|e, _| first_box(e.presentation()).1), given(align, before.len()), "{key}: on the screen");
        assert_eq!(saved(&mut s, "selected.docx"), given(align, before.len()), "{key}: in the file");
    }
}

/// W02: the caret in the first paragraph: that one alone.
fn w02_caret() {
    for (key, align) in KEYS {
        let (mut s, at, mut expected) = open();
        s.update(move |e, window, cx| assert!(e.start_box_edit_at(at, None, window, cx), "the box is typed in"));
        s.settle();
        s.key("cmd-home");
        s.key("shift-end");
        s.key(key);
        s.settle();
        expected[0] = align;
        assert_eq!(s.with(|e, _| first_box(e.presentation()).1), expected, "{key}: on the screen");
        assert_eq!(saved(&mut s, "typed.docx"), expected, "{key}: in the file");
    }
}

/// W03: undone and done again, each saved.
fn w03_undo() {
    let (mut s, at, before) = open();
    s.update(move |e, _, cx| {
        e.select_shape(at, &[]);
        cx.notify();
    });
    s.key("cmd-r");
    s.settle();
    s.menu("edit.undo");
    assert_eq!(saved(&mut s, "undone.docx"), before);
    s.menu("edit.redo");
    assert_eq!(saved(&mut s, "redone.docx"), given(TextAlign::Right, before.len()));
}
