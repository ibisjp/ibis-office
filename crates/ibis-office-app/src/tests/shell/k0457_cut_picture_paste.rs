// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0457 on the screen (design: `tasks/doc/test-design/K0457.md`, W01...): a picture cut to a shape, copied, duplicated and pasted, with its slide too, in its file, another one and another format, is cut to
//! the same shape when the file is saved and opened again. The files: `scripts/gen_drawing_fixtures.py`.

use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, Geometry, Presentation, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0457_w01_cut_pictures_copied_and_duplicated_on_a_slide", w01_slide as fn()),
        ("shell::k0457_w02_a_slide_duplicated_keeps_its_cut_pictures", w02_slide_duplicated),
        ("shell::k0457_w03_cut_pictures_copied_and_duplicated_in_a_sheet", w03_sheet),
        ("shell::k0457_w04_a_cut_picture_copied_in_a_document", w04_document),
        ("shell::k0457_w05_a_cut_picture_pasted_in_another_file_of_each_format", w05_formats),
        ("shell::k0460_w06_a_cut_picture_given_round_corners_has_one_shape", w06_round_corners),
    ]
}

fn file(kind: &str) -> String {
    format!("test/fixtures/k0457/pictures.{kind}")
}

/// What a picture is cut to; a drawn shape is told by where its first point is, of a width of 1000.
fn told(geometry: &Option<Geometry>, corner: u32) -> String {
    match geometry {
        Some(Geometry::Formula(f)) => format!("{} {}", f.preset.as_deref().unwrap_or("drawn"), f.outline(1000.0, 800.0)[0].subpaths[0].points[0].0.round()),
        Some(Geometry::RoundRect { radius }) => format!("round {radius}"),
        Some(Geometry::Ellipse) => "ellipse".into(),
        Some(Geometry::Rect) | None if corner > 0 => format!("round {corner}"),
        Some(Geometry::Rect) | None => "rect".into(),
    }
}

/// What each picture is cut to, in the order of the letters.
fn cuts(p: &Presentation) -> Vec<String> {
    let mut out: Vec<String> = p.slides.iter().flat_map(|s| &s.shapes).filter_map(|s| if let ShapeKind::Picture(q) = &s.kind { Some(told(&q.geometry, q.corner)) } else { None }).collect();
    for block in p.flow.iter().flat_map(|f| &f.body) {
        let Block::Paragraph(q) = block else { continue };
        out.extend(q.runs.iter().filter_map(|r| match &r.kind {
            FlowRunKind::Picture { look, .. } => Some(told(&look.geometry, 0)),
            FlowRunKind::Shape(s) => if let ShapeKind::Picture(q) = &s.kind { Some(told(&q.geometry, q.corner)) } else { None },
            _ => None,
        }));
    }
    out.sort();
    out
}

fn saved(s: &mut Scenario, name: &str) -> Vec<String> {
    s.save_as(name);
    cuts(&s.reopen())
}

fn sum(parts: &[&[String]]) -> Vec<String> {
    let mut all = parts.concat();
    all.sort();
    all
}

/// The pictures of the slide or the sheet of these indices selected (a sheet is itself the first of its shapes).
fn select(s: &mut Scenario, which: std::ops::Range<usize>) {
    s.update(move |e, _, cx| {
        let ids = e.slide().shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Picture(_))).map(|x| x.id).skip(which.start).take(which.len()).collect();
        e.set_selection(ids);
        cx.notify();
    });
    s.settle();
}

fn open(kind: &str) -> (Scenario, Vec<String>) {
    let mut s = Scenario::open(&file(kind));
    let was = s.with(|e, _| cuts(e.presentation()));
    assert_eq!(was.len(), 8, "setup");
    (s, was)
}

/// Copied or cut (`key`) over another content of the clipboard, so what is pasted is never what was copied before.
fn take(s: &mut Scenario, key: &str) {
    s.with_app(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("copied before".into())));
    crate::shell::native_shape_clipboard::clear_simulated();
    s.key(key);
}

/// W06 (K0460, not of the design): a picture cut to a drawn shape, then given a style with round corners, or the corners, or its whole frame. It was saved with two shapes, and Office opened no
/// such file (the drawn one is read first here, so a file with both does not say "round").
fn w06_round_corners() {
    for (item, wanted) in [
        ("pptx.video.style.rounded", "round 20000"),
        ("pptx.video.style.rounded-frame", "round 20000"),
        ("pptx.video.style.rounded-reflection", "round 20000"),
        ("pptx.video.style.rounded-shadow", "round 20000"),
        ("pptx.crop.shape.round-small", "round 10000"),
        ("pptx.crop.shape.rect", "rect"),
    ] {
        let (mut s, was) = open("pptx");
        select(&mut s, 0..8);
        s.menu(item);
        assert_eq!(saved(&mut s, "round.pptx"), vec![wanted.to_string(); 8], "{item}");
        // Cut to another shape: the corners go.
        s.update(|e, _, cx| e.crop_selected_pictures_to_geometry(Some(Geometry::Ellipse), cx));
        s.settle();
        assert_eq!(saved(&mut s, "ellipse.pptx"), vec!["ellipse".to_string(); 8], "{item}, then an ellipse");
        s.menu("edit.undo");
        s.menu("edit.undo");
        assert_eq!(saved(&mut s, "undone.pptx"), was, "{item}, undone");
    }
}

fn w01_slide() {
    let (mut s, was) = open("pptx");
    select(&mut s, 1..2);
    take(&mut s, "cmd-c");
    s.key("cmd-v");
    let one = sum(&[&was, &["ellipse".to_string()]]);
    assert_eq!(saved(&mut s, "pasted.pptx"), one, "the ellipse, copied and pasted");
    select(&mut s, 0..8);
    s.key("cmd-d");
    assert_eq!(saved(&mut s, "duplicated.pptx"), sum(&[&one, &was]), "the eight, duplicated");
    s.menu("edit.undo");
    assert_eq!(saved(&mut s, "undone.pptx"), one);
    s.menu("edit.redo");
    assert_eq!(saved(&mut s, "redone.pptx"), sum(&[&one, &was]));
}

fn w02_slide_duplicated() {
    let (mut s, was) = open("pptx");
    s.menu("pptx.duplicate-slide");
    s.settle();
    assert_eq!(saved(&mut s, "slide.pptx"), sum(&[&was, &was]));
}

fn w03_sheet() {
    let (mut s, was) = open("xlsx");
    select(&mut s, 0..8);
    take(&mut s, "cmd-c");
    s.key("cmd-v");
    let all = sum(&[&was, &was]);
    assert_eq!(saved(&mut s, "pasted.xlsx"), all, "the eight, copied and pasted");
    select(&mut s, 1..2);
    s.key("cmd-d");
    assert_eq!(saved(&mut s, "duplicated.xlsx"), sum(&[&all, &["ellipse".to_string()]]), "the ellipse, duplicated");
}

/// Picture `index` of the document selected (each is in a paragraph of its own).
fn select_in_document(s: &mut Scenario, index: usize) {
    s.update(move |e, _, cx| {
        let para = e.presentation().flow.as_deref().unwrap().body.iter().filter_map(|b| match b {
            Block::Paragraph(p) if matches!(p.runs.first().map(|r| &r.kind), Some(FlowRunKind::Picture { .. } | FlowRunKind::Shape(_))) => Some(p.id),
            _ => None,
        }).nth(index).expect("a picture");
        e.set_caret(FlowPos::new(para, 0), false, cx);
        e.set_caret(FlowPos::new(para, 1), true, cx);
    });
    s.settle();
}

fn w04_document() {
    let (mut s, was) = open("docx");
    let mut all = was.clone();
    // The ellipse, the rounded one, the hexagon, a drawn one.
    for index in [1, 2, 3, 4] {
        select_in_document(&mut s, index);
        take(&mut s, "cmd-c");
        s.key("cmd-down");
        s.key("cmd-v");
        all.push(["", "ellipse", "round 40000", "", ""][index].to_string());
        if all.last().is_some_and(String::is_empty) {
            *all.last_mut().unwrap() = was.iter().find(|c| c.starts_with(if index == 3 { "hexagon" } else { "drawn 300" })).unwrap().clone();
        }
    }
    all.sort();
    assert_eq!(saved(&mut s, "pasted.docx"), all);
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
            // The rounded one, which the two models say in two ways, and the drawn one.
            for (index, start) in [(2, "round 40000"), (4, "drawn 300")] {
                let mut s = Scenario::open(&file(from));
                if from == "docx" {
                    select_in_document(&mut s, index);
                } else {
                    select(&mut s, index..index + 1);
                }
                take(&mut s, "cmd-c");
                new_window(&mut s, kind);
                s.key("cmd-v");
                s.settle();
                let got = saved(&mut s, &format!("{from}-{index}-to.{to}"));
                if got != [start] {
                    wrong.push(format!("{from} to {to}, {start}: {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
