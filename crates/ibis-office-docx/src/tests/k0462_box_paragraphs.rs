// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0462 on the screen (design: tasks/doc/test-design/K0462.md; T01... are its numbers): line spacing, the space before and after, indents, bullets and numbers in a text box change the paragraph of the
//! caret, the paragraphs selected, or with the box itself selected all of them, as Word was measured to; the alignment is K0458's. The body of the document stays.
//! The file: `rtl.docx` of `scripts/gen-k0455-fixtures.py`, six paragraphs in the body and six in a floating box.
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, LineSpacing, ParaChange, Presentation};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0462_t01_with_a_caret_alone_its_paragraph_is_changed", t01_caret as fn()),
        ("docx::k0462_t02_the_paragraphs_selected_or_the_whole_box_are_changed", t02_selected),
        ("docx::k0462_t07_what_is_changed_is_in_the_file", t07_saved),
    ]
}

/// Red until K0474 (T03 to T06: what they press takes the paragraph of the body).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0462_t03_the_list_shown_is_the_carets_paragraphs", t03_shown as fn()),
        ("docx::k0462_t04_the_paragraph_dialog_is_the_boxs", t04_dialog),
        ("docx::k0462_t05_the_libraries_of_bullets_and_numbers_are_the_boxs", t05_libraries),
        ("docx::k0462_t06_the_keys_do_what_the_buttons_do", t06_keys),
        // K0473's design; the fix is K0479.
        ("docx::k0473_w01_paragraphs_numbered_one_after_another_count_on", w01_one_after_another),
    ]
}

const PARAGRAPHS: usize = 6;
const PT: i64 = 12_700;

/// What the commands change of a paragraph of the box.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    line: Option<LineSpacing>,
    /// Hundredths of a point.
    before: u32,
    after: u32,
    left: i64,
    first: i64,
    /// The bullet, or the number as it is shown, and whether it is a number.
    mark: Option<(String, bool)>,
}

struct Read {
    at: FlowPos,
    /// Where each paragraph of the box starts and ends (characters of its text).
    spans: Vec<(usize, usize)>,
    looks: Vec<Look>,
    /// The same settings of each paragraph of the body, to be left as they are.
    body: Vec<String>,
}

fn look(p: &Presentation) -> Read {
    let mut out = Read { at: FlowPos::new(0, 0), spans: Vec::new(), looks: Vec::new(), body: Vec::new() };
    for block in &p.flow.as_deref().expect("a document").body {
        let Block::Paragraph(q) = block else { continue };
        out.body.push(format!("{:?} {:?} {:?} {:?} {:?} {:?}", q.line, q.space_before, q.space_after, q.left, q.first_line, q.list));
        let mut offset = 0;
        for run in &q.runs {
            if let FlowRunKind::Shape(s) = &run.kind
                && let Some(text) = s.text_body()
            {
                out.at = FlowPos::new(q.id, offset);
                let mut start = 0;
                for p in &text.paragraphs {
                    let len = p.text().chars().count();
                    out.spans.push((start, start + len));
                    start += len + 1;
                    out.looks.push(Look {
                        line: p.line_spacing,
                        before: p.space_before,
                        after: p.space_after,
                        left: p.margin_left,
                        first: p.indent,
                        mark: p.bullet.as_ref().map(|b| (b.text.clone(), b.auto.is_some())),
                    });
                }
            }
            offset += run.len();
        }
    }
    assert_eq!((out.body.len(), out.looks.len()), (PARAGRAPHS, PARAGRAPHS));
    out
}

fn now(s: &mut Scenario) -> Read {
    s.with(|e, _| look(e.presentation()))
}

fn saved(s: &mut Scenario, name: &str) -> Read {
    let path = s.save_as(name);
    look(&ibis_formats::read(&std::fs::read(path).unwrap()).unwrap())
}

/// Type in the box, from `from` to `to` (the same: a caret alone).
fn in_box(s: &mut Scenario, at: FlowPos, (from, to): (usize, usize)) {
    s.update(move |e, window, cx| {
        assert!(e.start_box_edit_at(at, None, window, cx), "the box is typed in");
        let edit = &mut e.doc_state_mut().unwrap().box_edit.as_mut().unwrap().edit;
        (edit.anchor, edit.caret) = (from, to);
        cx.notify();
    });
    s.settle();
}

/// The box itself selected, not its text.
fn whole_box(s: &mut Scenario, at: FlowPos) {
    s.update(move |e, _, cx| {
        e.select_shape(at, &[]);
        cx.notify();
    });
    s.settle();
}

#[derive(Clone, Copy, Debug)]
enum Way {
    /// A button of the toolbar, or a line of a button's menu.
    Button(&'static str),
    Listed(&'static str, &'static str),
    /// A line of the menu bar.
    MenuBar(&'static str),
    Key(&'static str),
}

fn give(s: &mut Scenario, way: Way) {
    match way {
        Way::Button(id) => s.toolbar(id),
        Way::Listed(button, line) => s.toolbar_menu(button, line),
        Way::MenuBar(line) => s.menu(line),
        Way::Key(key) => s.key(key),
    }
    s.settle();
}

type Done = dyn Fn(&Look, &Look, usize) -> bool;

struct Command {
    name: &'static str,
    ways: &'static [Way],
    /// What is first done to all the box, so that the command has something to take away.
    first: Option<fn(&mut BaseEditor, &mut gpui_kit::Context<BaseEditor>)>,
    /// Whether the `n`th (from 0) of the paragraphs it is for is `now` as it is to be.
    done: fn(was: &Look, now: &Look, n: usize) -> bool,
}

/// Nothing but the mark and the indents that go with it are changed by a list command.
fn listed(was: &Look, now: &Look, mark: Option<(String, bool)>) -> bool {
    (now.line, now.before, now.after) == (was.line, was.before, was.after) && now.mark == mark
}

const COMMANDS: [Command; 8] = [
    Command {
        name: "line spacing 2",
        ways: &[Way::Listed("line-spacing", "docx.spacing.2"), Way::MenuBar("docx.spacing.2")],
        first: None,
        done: |was, now, _| *now == Look { line: Some(LineSpacing::Percent(200_000)), ..was.clone() },
    },
    Command {
        name: "space before",
        ways: &[Way::Listed("line-spacing", "docx.spacing.before-add"), Way::MenuBar("docx.spacing.before-add")],
        first: None,
        done: |was, now, _| *now == Look { before: 1_200, ..was.clone() },
    },
    Command {
        name: "no space after",
        ways: &[Way::Listed("line-spacing", "docx.spacing.after-remove"), Way::MenuBar("docx.spacing.after-remove")],
        first: Some(|e, cx| e.apply_para_change(ParaChange::SpaceAfter(9 * PT), cx)),
        done: |was, now, _| was.after == 900 && *now == Look { after: 0, ..was.clone() },
    },
    Command {
        // (By how much is not looked at: the design says why.)
        name: "indent more",
        ways: &[Way::Button("indent-more"), Way::MenuBar("indent-more")],
        first: None,
        done: |was, now, _| now.left > was.left && *now == Look { left: now.left, ..was.clone() },
    },
    Command {
        name: "indent less",
        ways: &[Way::Button("indent-less"), Way::MenuBar("indent-less")],
        first: Some(|e, cx| e.step_indent(true, cx)),
        done: |was, now, _| now.left < was.left && *now == Look { left: now.left, ..was.clone() },
    },
    Command {
        name: "bullets",
        ways: &[Way::Button("bullets"), Way::MenuBar("docx.bullet.toggle")],
        first: None,
        done: |was, now, _| listed(was, now, Some(("•".to_string(), false))),
    },
    Command {
        name: "numbers",
        ways: &[Way::Button("numbered"), Way::MenuBar("docx.list.toggle")],
        first: None,
        done: |was, now, n| listed(was, now, Some((format!("{}.", n + 1), true))),
    },
    Command {
        name: "bullets, taken off",
        ways: &[Way::Button("bullets"), Way::MenuBar("docx.bullet.toggle")],
        first: Some(|e, cx| e.toggle_list(true, cx)),
        done: |was, now, _| was.mark.is_some() && listed(was, now, None),
    },
];

/// The file open, with what `command` needs done to the whole box.
fn open(command: Option<&Command>) -> (Scenario, Read) {
    let mut s = Scenario::open("test/fixtures/k0455/rtl.docx");
    let read = now(&mut s);
    assert!(read.looks.iter().all(|l| *l == Look { line: None, before: 0, after: 0, left: 0, first: 0, mark: None }), "the paragraphs of the box have nothing set: {:?}", read.looks);
    let Some(first) = command.and_then(|c| c.first) else { return (s, read) };
    whole_box(&mut s, read.at);
    s.update(|e, _, cx| first(e, cx));
    s.settle();
    let set = now(&mut s);
    assert_eq!(set.body, read.body);
    assert!(set.looks.iter().zip(&read.looks).all(|(a, b)| a != b), "the whole box is set first: {:?}", set.looks);
    (s, set)
}

/// What is wrong of `read`, where `done` is to be so of `paragraphs` and the rest as in `first`.
fn wrong(first: &Read, read: &Read, paragraphs: &[usize], done: &Done) -> Option<String> {
    let right = (0..PARAGRAPHS).all(|i| match paragraphs.iter().position(|&p| p == i) {
        Some(n) => done(&first.looks[i], &read.looks[i], n),
        None => read.looks[i] == first.looks[i],
    });
    (!right || read.body != first.body).then(|| format!("for {paragraphs:?}: {:?}{}", read.looks, if read.body == first.body { "" } else { "; and the body is changed" }))
}

/// `way` given where the selection is, looked at, and taken back by one step.
fn try_way(s: &mut Scenario, first: &Read, way: Way, paragraphs: &[usize], done: &Done) -> Option<String> {
    give(s, way);
    let read = now(s);
    let out = wrong(first, &read, paragraphs, done);
    if read.looks != first.looks || read.body != first.body {
        s.menu("edit.undo");
    }
    let back = now(s);
    assert_eq!((&back.looks, &back.body), (&first.looks, &first.body), "{way:?}: one step back");
    out
}

/// T01: a caret at the start, in the middle and at the end of the first, a middle and the last paragraph.
fn t01_caret() {
    let mut bad = Vec::new();
    for command in &COMMANDS {
        for &way in command.ways {
            let (mut s, first) = open(Some(command));
            for paragraph in [0, 2, 5] {
                let (from, to) = first.spans[paragraph];
                for caret in [from, from + 1, to] {
                    in_box(&mut s, first.at, (caret, caret));
                    if let Some(w) = try_way(&mut s, &first, way, &[paragraph], &command.done) {
                        bad.push(format!("{}, {way:?}, caret at {caret}, {w}", command.name));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// T02: one paragraph with its mark, parts of two paragraphs, selected backwards too, and the box itself.
fn t02_selected() {
    let mut bad = Vec::new();
    for command in &COMMANDS {
        for &way in command.ways {
            let (mut s, first) = open(Some(command));
            let at = first.spans.clone();
            whole_box(&mut s, first.at);
            let all: Vec<usize> = (0..PARAGRAPHS).collect();
            if let Some(w) = try_way(&mut s, &first, way, &all, &command.done) {
                bad.push(format!("{}, {way:?}, the box, {w}", command.name));
            }
            for (selected, paragraphs) in [((at[1].0, at[2].0), &[1][..]), ((at[1].0 + 1, at[2].0 + 1), &[1, 2]), ((at[4].1, at[2].0), &[2, 3, 4])] {
                in_box(&mut s, first.at, selected);
                if let Some(w) = try_way(&mut s, &first, way, paragraphs, &command.done) {
                    bad.push(format!("{}, {way:?}, selected {selected:?}, {w}", command.name));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// T03: the third paragraph bulleted, the fifth numbered: the buttons and the lines of the menu bar show the list of the paragraph the caret is in, and none in the others.
fn t03_shown() {
    let (mut s, first) = open(None);
    for (paragraph, button) in [(2, "bullets"), (4, "numbered")] {
        in_box(&mut s, first.at, first.spans[paragraph]);
        s.toolbar(button);
        s.settle();
    }
    assert_eq!(now(&mut s).looks.iter().map(|l| l.mark.as_ref().map(|m| m.1)).collect::<Vec<_>>(), [None, None, Some(false), None, Some(true), None]);
    for paragraph in 0..PARAGRAPHS {
        let caret = first.spans[paragraph].0 + 1;
        in_box(&mut s, first.at, (caret, caret));
        let shown = [
            s.toolbar_state("bullets").expect("the button").on,
            s.menu_state("docx.bullet.toggle").expect("the line").1,
            s.toolbar_state("numbered").expect("the button").on,
            s.menu_state("docx.list.toggle").expect("the line").1,
        ];
        assert_eq!(shown, [paragraph == 2, paragraph == 2, paragraph == 4, paragraph == 4], "paragraph {paragraph}");
    }
}

/// Type `value` in a field of the paragraph dialog (0 before, 1 after, 2 left, 3 right, 4 first line, 5 line spacing).
fn type_in(s: &mut Scenario, field: usize, value: &str) {
    s.update(move |e, window, cx| {
        let field = e.doc_state().unwrap().paragraph_edit.as_ref().expect("the dialog").fields[field].clone();
        field.update(cx, |i, cx| i.focus(window, cx));
    });
    s.key("cmd-a");
    s.type_text(value);
}

/// T04: the values typed in the dialog, with a caret and with the box selected; opened again, it shows them, and in a paragraph beside it none.
fn t04_dialog() {
    let done = |was: &Look, now: &Look, _: usize| {
        *now == Look { line: Some(LineSpacing::Percent(150_000)), before: 900, after: 600, left: 21 * PT, first: 10 * PT, mark: was.mark.clone() }
    };
    let shown = |s: &mut Scenario| {
        s.menu("docx.paragraph.details");
        s.settle();
        let values = s.with(|e, cx| e.doc_state().unwrap().paragraph_edit.as_ref().expect("the dialog").fields.iter().map(|f| f.read(cx).value().to_string()).collect::<Vec<_>>());
        s.update(|e, window, cx| e.close_dialog(window, cx));
        s.settle();
        values
    };
    for whole in [false, true] {
        let (mut s, first) = open(None);
        let caret = first.spans[2].0 + 1;
        if whole {
            whole_box(&mut s, first.at);
        } else {
            in_box(&mut s, first.at, (caret, caret));
        }
        s.menu("docx.paragraph.details");
        s.settle();
        for (field, value) in [(0, "9"), (1, "6"), (2, "21"), (4, "10"), (5, "1.5")] {
            type_in(&mut s, field, value);
        }
        s.key("cmd-enter");
        s.settle();
        let paragraphs: Vec<usize> = if whole { (0..PARAGRAPHS).collect() } else { vec![2] };
        assert_eq!(wrong(&first, &now(&mut s), &paragraphs, &done), None, "the whole box: {whole}");
        in_box(&mut s, first.at, (caret, caret));
        assert_eq!(shown(&mut s), ["9", "6", "21", "0", "10", "1.5"], "the paragraph's values, the whole box: {whole}");
        if !whole {
            let caret = first.spans[3].0 + 1;
            in_box(&mut s, first.at, (caret, caret));
            assert_eq!(shown(&mut s)[..5], ["0", "0", "0", "0", "0"], "the next paragraph's values");
        }
    }
}

/// T05: a bullet and a number of the libraries, from the button's menu and the menu bar.
fn t05_libraries() {
    let mut bad = Vec::new();
    for (ways, mark) in [
        ([Way::Listed("bullets", "docx.bullet.square"), Way::MenuBar("docx.bullet.square")], "■"),
        ([Way::Listed("numbered", "docx.list.format-upper-roman"), Way::MenuBar("docx.list.format-upper-roman")], "I."),
    ] {
        for way in ways {
            let (mut s, first) = open(None);
            let done = move |was: &Look, now: &Look, n: usize| listed(was, now, Some((if mark == "■" { mark.to_string() } else { ["I.", "II.", "III.", "IV.", "V.", "VI."][n].to_string() }, mark != "■")));
            whole_box(&mut s, first.at);
            if let Some(w) = try_way(&mut s, &first, way, &[0, 1, 2, 3, 4, 5], &done) {
                bad.push(format!("{way:?}, the box, {w}"));
            }
            let caret = first.spans[2].0 + 1;
            in_box(&mut s, first.at, (caret, caret));
            if let Some(w) = try_way(&mut s, &first, way, &[2], &done) {
                bad.push(format!("{way:?}, a caret, {w}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// T06: the keys the body of the document has for these: Ctrl+2, Ctrl+5 and Ctrl+Shift+L.
fn t06_keys() {
    let mut bad = Vec::new();
    let line = |percent: u32| move |was: &Look, now: &Look, _: usize| *now == Look { line: Some(LineSpacing::Percent(percent)), ..was.clone() };
    let keys: [(&'static str, Box<Done>); 3] =
        [("cmd-2", Box::new(line(200_000))), ("cmd-5", Box::new(line(150_000))), ("cmd-shift-l", Box::new(|was: &Look, now: &Look, _: usize| listed(was, now, Some(("•".to_string(), false)))))];
    for (key, done) in &keys {
        let (mut s, first) = open(None);
        let caret = first.spans[2].0 + 1;
        in_box(&mut s, first.at, (caret, caret));
        if let Some(w) = try_way(&mut s, &first, Way::Key(*key), &[2], done) {
            bad.push(format!("{key}, {w}"));
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// T07: each command for the paragraph of the caret, saved and opened again; taken back, the file is as it was, and done again it is changed. (Of a list only that there is a mark: the reader gives the text of
/// the file's own level.)
fn t07_saved() {
    let mut bad = Vec::new();
    for command in &COMMANDS {
        let (mut s, first) = open(Some(command));
        let caret = first.spans[2].0 + 1;
        in_box(&mut s, first.at, (caret, caret));
        give(&mut s, command.ways[0]);
        let changed = now(&mut s);
        let numbers = |r: &Read| r.looks.iter().map(|l| (l.line, l.before, l.after, l.left, l.first, l.mark.is_some())).collect::<Vec<_>>();
        for (step, wanted) in [("", &changed), ("edit.undo", &first), ("edit.redo", &changed)] {
            if !step.is_empty() {
                s.menu(step);
                s.settle();
            }
            let read = saved(&mut s, "paragraphs.docx");
            if numbers(&read) != numbers(wanted) || read.body != first.body {
                bad.push(format!("{} {step}: in the file {:?}, on the screen {:?}", command.name, numbers(&read), numbers(wanted)));
            }
        }
        if let Some(w) = wrong(&first, &changed, &[2], &command.done) {
            bad.push(format!("{}: on the screen, {w}", command.name));
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// W01 of K0473 (tasks/doc/test-design/K0473.md): the button of the numbers given to one paragraph after another, the caret alone in each: each goes on from the one beside it, whichever is first; past a
/// paragraph with none after two that have, a list begins again. After each step, and in the file.
fn w01_one_after_another() {
    let cases: [(&[usize], &[[&str; 4]]); 3] = [
        (&[0, 1, 2, 3], &[["1.", "", "", ""], ["1.", "2.", "", ""], ["1.", "2.", "3.", ""], ["1.", "2.", "3.", "4."]]),
        (&[3, 2, 1, 0], &[["", "", "", "1."], ["", "", "1.", "2."], ["", "1.", "2.", "3."], ["1.", "2.", "3.", "4."]]),
        (&[0, 1, 3], &[["1.", "", "", ""], ["1.", "2.", "", ""], ["1.", "2.", "", "1."]]),
    ];
    let marks = |r: &Read| r.looks[..4].iter().map(|l| l.mark.as_ref().map_or(String::new(), |m| m.0.clone())).collect::<Vec<_>>();
    let mut bad = Vec::new();
    for (order, wanted) in cases {
        let (mut s, first) = open(None);
        for (step, (&paragraph, wanted)) in order.iter().zip(wanted).enumerate() {
            let caret = first.spans[paragraph].0 + 1;
            in_box(&mut s, first.at, (caret, caret));
            give(&mut s, Way::Button("numbered"));
            let read = now(&mut s);
            if marks(&read) != wanted || read.body != first.body {
                bad.push(format!("in the order {order:?}, step {step}: {:?}, not {wanted:?}", marks(&read)));
            }
        }
        let (shown, file) = (now(&mut s), saved(&mut s, "one-after-another.docx"));
        if marks(&shown) != marks(&file) {
            bad.push(format!("in the order {order:?}: in the file {:?}, on the screen {:?}", marks(&file), marks(&shown)));
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}
