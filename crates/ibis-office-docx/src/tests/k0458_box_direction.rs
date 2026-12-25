// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0458 on the screen (design: tasks/doc/test-design/K0458.md; W04... are its numbers): in a right to left paragraph of a text box the align left command means the start (the right edge) and align right the
//! end (the left edge), as Word's button, key and command were measured to, and as in the body of the document. The same command is given to the same paragraph in the body, and the two are compared.
//! The file: `rtl.docx` of `scripts/gen-k0455-fixtures.py`, six paragraphs in the body and the same six in a floating box: left to right, then right to left, each with no alignment, centred and right.
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowAlign, FlowPos, FlowRunKind, Presentation, TextAlign};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0458_w04_each_way_to_align_does_in_a_box_what_it_does_in_the_body", w04_each_way as fn()),
        ("docx::k0458_w05_the_pressed_button_and_the_checked_line_are_the_bodys", w05_shown),
        ("docx::k0458_w06_paragraphs_of_both_directions_are_aligned_each_by_its_own", w06_both),
        ("docx::k0458_w07_undone_and_done_again", w07_undo),
        ("docx::k0458_w08_with_a_caret_alone_its_paragraph_is_shown_and_aligned", w08_caret),
        ("docx::k0458_r01_every_line_of_a_paragraph_is_aligned", r01_lines),
        ("docx::k0458_r02_in_a_box_the_list_of_the_paragraph_it_is_in_is_not_shown", r02_list_outside),
    ]
}

const PARAGRAPHS: usize = 6;
/// The line of the menus, the button of its own, the key, and the alignment of the body (`w:jc`).
const COMMANDS: [(&str, Option<&str>, &str, FlowAlign); 4] = [
    ("align.left", Some("align-left"), "cmd-l", FlowAlign::Left),
    ("align.center", Some("align-center"), "cmd-e", FlowAlign::Center),
    ("align.right", Some("align-right"), "cmd-r", FlowAlign::Right),
    ("align.justify", None, "cmd-j", FlowAlign::Justify),
];

fn rtl(paragraph: usize) -> bool {
    paragraph >= 3
}

/// The edge at which Word draws a paragraph of this `w:jc` (measured in Word: in a right to left one, `left` and none are at the right edge and `right` at the left one).
fn edge(jc: FlowAlign, rtl: bool) -> TextAlign {
    match jc {
        FlowAlign::Left if rtl => TextAlign::Right,
        FlowAlign::Right if rtl => TextAlign::Left,
        FlowAlign::Left => TextAlign::Left,
        FlowAlign::Center => TextAlign::Center,
        FlowAlign::Right => TextAlign::Right,
        FlowAlign::Justify => TextAlign::Justify,
        FlowAlign::Distribute => TextAlign::Distributed,
    }
}

struct Read {
    at: FlowPos,
    /// The start of each paragraph of the body.
    body_at: Vec<FlowPos>,
    body: Vec<FlowAlign>,
    /// The edge each paragraph of the box is seen at.
    seen: Vec<TextAlign>,
    /// Where each paragraph of the box starts and ends (characters of its text).
    spans: Vec<(usize, usize)>,
}

fn look(p: &Presentation) -> Read {
    let mut out = Read { at: FlowPos::new(0, 0), body_at: Vec::new(), body: Vec::new(), seen: Vec::new(), spans: Vec::new() };
    for block in &p.flow.as_deref().expect("a document").body {
        let Block::Paragraph(q) = block else { continue };
        assert_eq!(q.bidi, rtl(out.body.len()), "a paragraph of the body");
        out.body_at.push(FlowPos::new(q.id, 0));
        out.body.push(q.align);
        let mut offset = 0;
        for run in &q.runs {
            if let FlowRunKind::Shape(s) = &run.kind
                && let Some(text) = s.text_body()
            {
                out.at = FlowPos::new(q.id, offset);
                let mut start = 0;
                for (n, p) in text.paragraphs.iter().enumerate() {
                    assert_eq!(p.right_to_left, rtl(n), "a paragraph of the box: {}", p.text());
                    out.seen.push(p.align.unwrap_or(text.style.align));
                    let len = p.text().chars().count();
                    out.spans.push((start, start + len));
                    start += len + 1;
                }
            }
            offset += run.len();
        }
    }
    assert_eq!((out.body.len(), out.seen.len()), (PARAGRAPHS, PARAGRAPHS));
    out
}

fn open() -> (Scenario, Read) {
    let mut s = Scenario::open("test/fixtures/k0455/rtl.docx");
    let read = s.with(|e, _| look(e.presentation()));
    let edges: Vec<_> = read.body.iter().enumerate().map(|(n, &jc)| edge(jc, rtl(n))).collect();
    assert_eq!(read.seen, edges, "the box is read at the body's edges");
    (s, read)
}

fn now(s: &mut Scenario) -> Read {
    s.with(|e, _| look(e.presentation()))
}

fn saved(s: &mut Scenario, name: &str) -> Read {
    let path = s.save_as(name);
    look(&ibis_formats::read(&std::fs::read(path).unwrap()).unwrap())
}

/// Type in the box, from `from` to `to` (the same: a caret alone).
fn in_box(s: &mut Scenario, at: FlowPos, from: usize, to: usize) {
    s.update(move |e, window, cx| {
        assert!(e.start_box_edit_at(at, None, window, cx), "the box is typed in");
        let edit = &mut e.doc_state_mut().unwrap().box_edit.as_mut().unwrap().edit;
        (edit.anchor, edit.caret) = (from, to);
        cx.notify();
    });
    s.settle();
}

/// The caret in a paragraph of the body.
fn in_body(s: &mut Scenario, at: FlowPos) {
    s.update(move |e, window, cx| {
        // (As a click outside of the box does.)
        e.commit_box_edit(window, cx);
        e.set_caret(at, false, cx)
    });
    s.settle();
}

/// What the commands show: whether each button is pressed, each line of its menu checked, each line of the menu bar checked.
fn shown(s: &mut Scenario) -> Vec<(&'static str, Option<bool>, bool, bool)> {
    let menu = s.tool_button("align").expect("the button of the alignments").menu.expect("its menu");
    COMMANDS
        .iter()
        .map(|&(line, button, _, _)| {
            let pressed = button.map(|b| s.toolbar_state(b).unwrap_or_else(|| panic!("no button {b}")).on);
            let listed = crate::shell::scenario::find_item(&menu, line).unwrap_or_else(|| panic!("no line {line}")).checked;
            (line, pressed, listed, s.menu_state(line).unwrap_or_else(|| panic!("no menu {line}")).1)
        })
        .collect()
}

/// What `shown` gives for a paragraph of this `w:jc`.
fn pressed(jc: FlowAlign) -> Vec<(&'static str, Option<bool>, bool, bool)> {
    COMMANDS.iter().map(|&(line, button, _, a)| (line, button.map(|_| a == jc), a == jc, a == jc)).collect()
}

#[derive(Clone, Copy, Debug)]
enum Way {
    Key,
    Button,
    Listed,
    MenuBar,
}

fn give(s: &mut Scenario, way: Way, command: usize) -> bool {
    let (line, button, key, _) = COMMANDS[command];
    match way {
        Way::Key => s.key(key),
        Way::Button => match button {
            Some(b) => s.toolbar(b),
            None => return false,
        },
        Way::Listed => s.toolbar_menu("align", line),
        Way::MenuBar => s.menu(line),
    }
    s.settle();
    true
}

/// W04: 6 paragraphs, 4 commands, 4 ways (justify has no button of its own: 90 cases): given to the paragraph of the box and to the same one of the body, on the screen, and what is pressed after; the rest stay.
fn w04_each_way() {
    let (mut s, first) = open();
    let mut cases = 0;
    let mut wrong = Vec::new();
    for paragraph in 0..PARAGRAPHS {
        for command in 0..COMMANDS.len() {
            for way in [Way::Key, Way::Button, Way::Listed, Way::MenuBar] {
                let what = format!("paragraph {paragraph}, {}, {way:?}", COMMANDS[command].0);
                let (from, to) = first.spans[paragraph];
                in_box(&mut s, first.at, from, to);
                if !give(&mut s, way, command) {
                    continue;
                }
                cases += 1;
                let jc = COMMANDS[command].3;
                let mut seen = first.seen.clone();
                seen[paragraph] = edge(jc, rtl(paragraph));
                let read = now(&mut s);
                if read.seen != seen || read.body != first.body {
                    wrong.push(format!("{what}: the box is at {:?}, the body {:?}", read.seen, read.body));
                }
                let state = shown(&mut s);
                if state != pressed(jc) {
                    wrong.push(format!("{what}: shown in the box {state:?}"));
                }
                // Back as it was, for the next one. (A command that changed nothing made no step.)
                if read.seen != first.seen {
                    s.menu("edit.undo");
                }
                in_body(&mut s, first.body_at[paragraph]);
                assert!(give(&mut s, way, command));
                let read = now(&mut s);
                assert_eq!(read.body[paragraph], jc, "{what}: the body");
                assert_eq!(shown(&mut s), pressed(jc), "{what}: shown in the body");
                if read.body != first.body {
                    s.menu("edit.undo");
                }
                let read = now(&mut s);
                assert_eq!((read.seen, read.body), (first.seen.clone(), first.body.clone()), "{what}: undone");
            }
        }
    }
    assert_eq!(cases, 90);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    drop(s);
    // Saved: the box and the body are given the same command, one of each paragraph.
    for command in 0..COMMANDS.len() {
        let (mut s, first) = open();
        for paragraph in 0..PARAGRAPHS {
            let (from, to) = first.spans[paragraph];
            in_box(&mut s, first.at, from, to);
            s.key(COMMANDS[command].2);
            in_body(&mut s, first.body_at[paragraph]);
            s.key(COMMANDS[command].2);
        }
        let read = saved(&mut s, "ways.docx");
        let jc = COMMANDS[command].3;
        assert_eq!(read.body, [jc; PARAGRAPHS]);
        assert_eq!(read.seen, (0..PARAGRAPHS).map(|n| edge(jc, rtl(n))).collect::<Vec<_>>(), "{}: in the file", COMMANDS[command].0);
    }
}

/// W05: only looked at: what is pressed and checked in the box's paragraph is what is in the body's (none or `left`: align left; Word shows it pressed in a right to left paragraph too).
fn w05_shown() {
    let (mut s, first) = open();
    for paragraph in 0..PARAGRAPHS {
        in_body(&mut s, first.body_at[paragraph]);
        assert_eq!(shown(&mut s), pressed(first.body[paragraph]), "paragraph {paragraph} of the body");
        let (from, to) = first.spans[paragraph];
        in_box(&mut s, first.at, from, to);
        assert_eq!(shown(&mut s), pressed(first.body[paragraph]), "paragraph {paragraph} of the box");
    }
    let read = now(&mut s);
    assert_eq!((read.seen, read.body), (first.seen, first.body));
}

/// W06: both directions at once, two paragraphs of the text and the whole box: each to the side its own direction gives.
fn w06_both() {
    for (line, _, key, jc) in COMMANDS {
        for whole in [false, true] {
            let (mut s, first) = open();
            let at = first.at;
            let mut seen = first.seen.clone();
            if whole {
                s.update(move |e, _, cx| {
                    e.select_shape(at, &[]);
                    cx.notify();
                });
                s.settle();
            } else {
                in_box(&mut s, at, first.spans[2].0, first.spans[3].1);
            }
            for n in if whole { 0..PARAGRAPHS } else { 2..4 } {
                seen[n] = edge(jc, rtl(n));
            }
            s.key(key);
            s.settle();
            assert_eq!(now(&mut s).seen, seen, "{line}, the whole box: {whole}");
            let read = saved(&mut s, "both.docx");
            assert_eq!((read.seen, read.body), (seen, first.body), "{line}, the whole box: {whole}: in the file");
        }
    }
}

/// (Of the review.) A right to left paragraph of two lines (a line break), the caret in either: both are at the side its direction gives.
fn r01_lines() {
    for (line, _, key, jc) in COMMANDS {
        for caret in [3, 4] {
            let (mut s, first) = open();
            in_box(&mut s, first.at, first.spans[caret].0, first.spans[caret].0);
            s.update(|e, _, cx| assert!(e.mutate_active_shape_text(|body, _| body.paragraphs[4].line_break = true, cx)));
            s.settle();
            s.key(key);
            s.settle();
            assert_eq!(now(&mut s).seen[3..5], [edge(jc, true); 2], "{line}, the caret in line {}", caret - 3);
        }
    }
}

/// (Of the review.) The paragraph the box is in is in a list: with the caret in a paragraph of the box that is in none, no list button is pressed.
fn r02_list_outside() {
    let (mut s, first) = open();
    in_body(&mut s, first.at);
    s.toolbar("bullets");
    s.settle();
    assert!(s.toolbar_state("bullets").expect("the button").on, "setup: the paragraph of the body is in a list");
    let at = now(&mut s).at;
    in_box(&mut s, at, 1, 1);
    for button in ["bullets", "numbered"] {
        assert!(!s.toolbar_state(button).expect("the button").on, "{button}");
    }
}

/// W07: one step back is as it was, and forward again; each saved.
fn w07_undo() {
    let (mut s, first) = open();
    let (from, to) = first.spans[3];
    in_box(&mut s, first.at, from, to);
    s.key("cmd-r");
    s.settle();
    s.menu("edit.undo");
    assert_eq!(saved(&mut s, "undone.docx").seen, first.seen);
    s.menu("edit.redo");
    let mut seen = first.seen.clone();
    seen[3] = TextAlign::Left;
    assert_eq!(saved(&mut s, "redone.docx").seen, seen);
}

/// W08: a caret with nothing selected, as in the body: the buttons show its paragraph, and the command is for it alone.
fn w08_caret() {
    for paragraph in 0..PARAGRAPHS {
        let (mut s, first) = open();
        let caret = first.spans[paragraph].0 + 1;
        in_box(&mut s, first.at, caret, caret);
        assert_eq!(shown(&mut s), pressed(first.body[paragraph]), "paragraph {paragraph}");
        s.key("cmd-j");
        s.settle();
        let mut seen = first.seen.clone();
        seen[paragraph] = TextAlign::Justify;
        assert_eq!(now(&mut s).seen, seen, "paragraph {paragraph}");
    }
}
