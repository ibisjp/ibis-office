// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0456 on the screen (design: `tasks/doc/test-design/K0456.md`, W01...): a drawn shape copied, duplicated and pasted, with its slide too, in its file, another one and another format, is the same shape
//! when the file is saved and opened again. The files: `scripts/gen_drawing_fixtures.py`.

use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, Geometry, Presentation, Shape, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0456_w01_a_drawn_shape_copied_and_duplicated_on_a_slide", w01_slide as fn()),
        ("shell::k0456_w02_a_slide_duplicated_keeps_its_drawn_shapes", w02_slide_duplicated),
        ("shell::k0456_w03_a_drawn_shape_copied_and_duplicated_in_a_sheet", w03_sheet),
        ("shell::k0456_w04_a_drawn_shape_copied_in_a_document", w04_document),
        ("shell::k0456_w05_a_drawn_shape_pasted_in_another_file_of_each_format", w05_formats),
        ("shell::k0456_w06_the_first_letters_in_a_shape_with_no_text_are_saved", w06_first_text),
        ("shell::k0456_w07_a_shape_in_the_line_is_cut_and_the_letters_beside_it_copied", w07_in_the_line),
    ]
}

fn file(kind: &str) -> String {
    format!("test/fixtures/k0456/shapes.{kind}")
}

fn shapes(p: &Presentation) -> Vec<Shape> {
    let flow = p.flow.iter().flat_map(|f| &f.body).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None });
    let inline = flow.flat_map(|p| &p.runs).filter_map(|r| if let FlowRunKind::Shape(s) = &r.kind { Some(&**s) } else { None });
    p.slides.iter().flat_map(|s| &s.shapes).chain(inline).cloned().collect()
}

/// Where the first point of each drawn shape (not a preset) is, of a width of 1000.
fn tops(p: &Presentation) -> Vec<i64> {
    let mut out: Vec<i64> = shapes(p)
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::Auto(a) => match &a.geometry {
                Geometry::Formula(f) if f.preset.is_none() => Some(f.outline(1000.0, 800.0)[0].subpaths[0].points[0].0.round() as i64),
                _ => None,
            },
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out
}

/// The six drawn shapes of the file.
const FILE: [i64; 6] = [200, 300, 300, 400, 500, 600];

fn with(more: &[i64]) -> Vec<i64> {
    let mut all = [&FILE[..], more].concat();
    all.sort_unstable();
    all
}

fn saved(s: &mut Scenario, name: &str) -> Vec<i64> {
    s.save_as(name);
    tops(&s.reopen())
}

/// The first `count` drawn shapes of the slide or the sheet selected (a sheet is itself the first of its shapes: selected, it is its cells that are copied).
fn select(s: &mut Scenario, count: usize) {
    s.update(move |e, _, cx| {
        let ids = e.slide().shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Auto(_))).take(count).map(|x| x.id).collect();
        e.set_selection(ids);
        cx.notify();
    });
    s.settle();
}

/// Copied or cut (`key`) over another content of the clipboard, so what is pasted is never what was copied before.
fn take(s: &mut Scenario, key: &str) {
    s.with_app(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("copied before".into())));
    crate::shell::native_shape_clipboard::clear_simulated();
    s.key(key);
}

/// W07 (not of the design): a drawn shape and a text box in the line, selected as a character: cut, it is on the clipboard (it was gone); selected with letters beside it, the letters are pasted as
/// they were before a shape alone was copied.
fn w07_in_the_line() {
    for file in ["test/fixtures/k0456/shapes.docx", "test/fixtures/k0455/boxes.docx"] {
        // Those of the text. (What `slides` has of a document is a picture of its page: the same shapes again.)
        let in_text = |p: &Presentation| {
            let mut p = p.clone();
            p.slides.clear();
            shapes(&p)
        };
        let count = |p: &Presentation| in_text(p).len();
        let letters = |p: &Presentation| {
            let body = &p.flow.as_deref().unwrap().body;
            let runs = body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).flat_map(|p| &p.runs);
            runs.filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("|").matches("ab").count()
        };
        let mut s = Scenario::open(file);
        let (all, texts) = s.with(|e, _| (count(e.presentation()), in_text(e.presentation()).iter().map(|x| x.text_body().map(|b| b.text())).collect::<Vec<_>>()));
        select_in_document(&mut s);
        take(&mut s, "cmd-x");
        assert_eq!(s.with(|e, _| count(e.presentation())), all - 1, "{file}: cut");
        s.key("cmd-down");
        s.key("cmd-v");
        s.save_as("cut.docx");
        let read = s.reopen();
        let sorted = |mut v: Vec<Option<String>>| {
            v.sort();
            v
        };
        assert_eq!(sorted(in_text(&read).iter().map(|x| x.text_body().map(|b| b.text())).collect()), sorted(texts), "{file}: cut, pasted and saved");
        drop(s);
        // With letters.
        let mut s = Scenario::open(file);
        s.update(|e, _, cx| {
            let at = e.presentation().flow.as_deref().unwrap().body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(FlowPos::new(p.id, 0)) } else { None }).unwrap();
            e.set_caret(at, false, cx);
        });
        s.settle();
        s.type_text("ab");
        s.update(|e, _, cx| {
            let para = e.doc_state().unwrap().caret.unwrap().para;
            e.set_caret(FlowPos::new(para, 0), false, cx);
            e.set_caret(FlowPos::new(para, 3), true, cx);
        });
        s.settle();
        assert_eq!(s.with(|e, _| letters(e.presentation())), 1, "{file}: setup");
        take(&mut s, "cmd-c");
        s.key("cmd-down");
        s.key("cmd-v");
        assert_eq!(s.with(|e, _| (letters(e.presentation()), count(e.presentation()) >= all)), (2, true), "{file}: letters and a shape, copied");
    }
}

/// W06 (not of the design): a shape with no place for text in its file is typed in and saved, on a slide and in a sheet. On a slide the save was refused.
fn w06_first_text() {
    // (A sheet is a shape of its own, before those drawn on it.)
    let first = |shapes: &[Shape]| shapes.iter().find(|s| matches!(s.kind, ShapeKind::Auto(_))).expect("a shape").clone();
    for kind in ["pptx", "xlsx"] {
        let mut s = Scenario::open(&file(kind));
        let id = s.with(|e, _| first(&e.slide().shapes).id);
        let on_a_sheet = kind == "xlsx";
        s.update(move |e, window, cx| if on_a_sheet { e.begin_edit(id, false, window, cx) } else { e.begin_text_edit(id, false, false, window, cx) });
        s.settle();
        s.type_text("typed");
        s.key("escape");
        s.settle();
        s.save_as(&format!("typed.{kind}"));
        let read = s.reopen();
        assert_eq!(first(&read.slides[0].shapes).text_body().map(|b| b.text()).as_deref(), Some("typed"), "{kind}");
    }
}

fn w01_slide() {
    let mut s = Scenario::open(&file("pptx"));
    // One, and all six.
    select(&mut s, 1);
    take(&mut s, "cmd-c");
    s.key("cmd-v");
    assert_eq!(saved(&mut s, "pasted.pptx"), with(&[300]), "one, copied and pasted");
    select(&mut s, 6);
    s.key("cmd-d");
    let all = [with(&[300]), FILE.to_vec()].concat();
    let sorted = |mut v: Vec<i64>| {
        v.sort_unstable();
        v
    };
    assert_eq!(saved(&mut s, "duplicated.pptx"), sorted(all.clone()), "six, duplicated");
    s.menu("edit.undo");
    assert_eq!(saved(&mut s, "undone.pptx"), with(&[300]));
    s.menu("edit.redo");
    assert_eq!(saved(&mut s, "redone.pptx"), sorted(all));
}

fn w02_slide_duplicated() {
    let mut s = Scenario::open(&file("pptx"));
    s.menu("pptx.duplicate-slide");
    s.settle();
    assert_eq!(saved(&mut s, "slide.pptx"), with(&FILE));
    // The copy of the copy, from the file as it is opened again.
    s.reload_saved();
    s.menu("pptx.duplicate-slide");
    s.settle();
    assert_eq!(saved(&mut s, "slide2.pptx"), with(&[FILE, FILE].concat()));
}

fn w03_sheet() {
    let mut s = Scenario::open(&file("xlsx"));
    select(&mut s, 6);
    take(&mut s, "cmd-c");
    s.key("cmd-v");
    assert_eq!(saved(&mut s, "pasted.xlsx"), with(&FILE), "six, copied and pasted");
    select(&mut s, 1);
    s.key("cmd-d");
    assert_eq!(saved(&mut s, "duplicated.xlsx"), with(&[&FILE[..], &[300]].concat()), "one, duplicated");
}

/// The first shape of the document selected (it is in the line: as a character).
fn select_in_document(s: &mut Scenario) {
    s.update(|e, _, cx| {
        let at = e.presentation().flow.as_deref().unwrap().body.iter().find_map(|b| match b {
            Block::Paragraph(p) if matches!(p.runs.first().map(|r| &r.kind), Some(FlowRunKind::Shape(_))) => Some(FlowPos::new(p.id, 0)),
            _ => None,
        });
        e.set_caret(at.expect("a shape"), false, cx);
        e.set_caret(FlowPos::new(at.unwrap().para, 1), true, cx);
    });
    s.settle();
}

fn w04_document() {
    let mut s = Scenario::open(&file("docx"));
    select_in_document(&mut s);
    take(&mut s, "cmd-c");
    s.key("cmd-down");
    s.key("cmd-v");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| tops(e.presentation())), with(&[300, 300]), "on the screen");
    assert_eq!(saved(&mut s, "pasted.docx"), with(&[300, 300]));
}

/// A new window with an empty file of `kind`, on the screen.
fn new_window(s: &mut Scenario, kind: Kind) {
    let before = s.with_app(|cx| cx.windows());
    s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.new_file(kind, w, cx)));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    s.settle();
    assert!(s.use_window_showing(move |e| e.path.is_none() && e.kind() == kind), "the new window");
    s.size(1200., 800.);
}

fn w05_formats() {
    let kinds = [("pptx", Kind::Presentation), ("xlsx", Kind::Workbook), ("docx", Kind::Document)];
    let mut wrong = Vec::new();
    for (from, _) in kinds {
        for (to, kind) in kinds {
            let mut s = Scenario::open(&file(from));
            if from == "docx" {
                select_in_document(&mut s);
            } else {
                select(&mut s, 1);
            }
            take(&mut s, "cmd-c");
            new_window(&mut s, kind);
            s.key("cmd-v");
            s.settle();
            let got = saved(&mut s, &format!("{from}-to.{to}"));
            if got != [300] {
                wrong.push(format!("{from} to {to}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
