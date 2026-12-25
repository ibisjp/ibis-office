// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0408 on the screen (design: tasks/doc/test-design/K0408.md): a member of a group and the whole group deleted while the changes are recorded, as Word does it.

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{FlowPos, FlowRunKind, RevisionKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0408_v01_a_member_selected_alone_goes_at_once", v01_member),
        ("docx::k0408_v02_the_selected_group_is_recorded", v02_group),
        ("docx::k0408_v03_a_selection_of_text_over_the_group_records_it", v03_text_over),
        ("docx::k0408_v04_a_shape_or_a_picture_in_no_group_is_recorded", v04_alone),
        ("docx::k0408_v05_a_member_gone_while_recording_leaves_the_file_it_leaves_otherwise", v05_same_file),
        ("docx::k0408_v06_a_selection_of_text_that_ends_in_the_group_leaves_it", v06_text_to_a_part),
        ("docx::k0408_v07_a_group_deleted_twice_undone_and_hidden", v07_again),
        ("docx::k0411_an_inserted_picture_has_a_line_under_it", inserted_picture),
        ("docx::k0408_v09_what_is_deleted_is_shown_as_word_shows_it", v09_shown_and_hidden),
    ]
}

const KEYS: [&str; 3] = ["delete", "backspace", "cmd-x"];
const MEMBERS: [&str; 3] = ["Alpha beta", "Gamma", ""];

fn open(file: &str) -> Scenario {
    let mut s = Scenario::open(&format!("test/fixtures/k0408/{file}.docx"));
    s.size(1200., 900.);
    s.menu("docx.track.record");
    assert!(s.document().track_changes, "recording");
    s
}

/// The members (in `alone` the shapes and the pictures, the one in the line of text too): the place, the text, whether it is marked deleted.
fn members(s: &mut Scenario) -> Vec<(FlowPos, String, bool)> {
    let doc = s.document();
    let mut found = Vec::new();
    for block in &doc.body {
        let ibis_doc_model::Block::Paragraph(p) = block else { continue };
        let mut offset = 0;
        for run in &p.runs {
            let text = match &run.kind {
                FlowRunKind::Shape(shape) => Some(shape.text_body().map(|t| t.text()).unwrap_or_default()),
                FlowRunKind::Picture { .. } => Some(String::new()),
                _ => None,
            };
            if let Some(text) = text {
                let deleted = matches!(run.revision.as_ref().map(|r| &r.kind), Some(RevisionKind::Delete));
                found.push((FlowPos::new(p.id, offset), text, deleted));
            }
            offset += run.len();
        }
    }
    found
}

fn texts(s: &mut Scenario) -> Vec<String> {
    members(s).into_iter().map(|m| m.1).collect()
}

/// The window's point at the middle of the member at `at`.
fn middle(s: &mut Scenario, at: FlowPos) -> (f32, f32) {
    let (page, (x, y, w, h), _) = s.with(|e, _| e.floating_text_box_frame_of(at)).expect("the member is on the page");
    let (o, k) = s.with(|e, _| e.page_origin(page)).expect("the page");
    (f32::from(o.x) + (x + w / 2.0) * k, f32::from(o.y) + (y + h / 2.0) * k)
}

/// Member `i` clicked: the group is selected; `alone`: clicked again, that member alone.
fn select(s: &mut Scenario, i: usize, alone: bool) {
    let at = members(s)[i].0;
    let p = middle(s, at);
    s.click(p);
    assert_eq!(s.with(|e, _| e.selected_flow_shapes().len()), 3, "the first click selects the group");
    if alone {
        s.click(p);
        assert_eq!(s.with(|e, _| e.selected_flow_shapes()), vec![at], "the second click selects the member");
    }
}

/// The body of the file saved.
fn document_xml(s: &mut Scenario) -> String {
    let path = s.save_as("k0408.docx");
    String::from_utf8(ibis_ooxml::Package::open(std::fs::read(path).unwrap()).unwrap().read("word/document.xml").unwrap()).unwrap()
}

/// Saved, opened again and every change accepted or rejected.
fn settle_changes(s: &mut Scenario, accept: bool) {
    s.save_as("k0408.docx");
    s.reload_saved();
    let id = if accept { "docx.track.accept-all" } else { "docx.track.reject-all" };
    if s.menu_state(id).is_some_and(|m| m.0) {
        s.menu(id);
    }
}

/// V01: a member selected alone, deleted by each key: it goes, nothing is recorded, an undo brings it back; what is left stays whatever is done with the changes.
fn v01_member() {
    for file in ["floating", "nested"] {
        for i in 0..3 {
            for key in KEYS {
                let what = format!("{file} {:?} {key}", MEMBERS[i]);
                let left: Vec<&str> = (0..3).filter(|&n| n != i).map(|n| MEMBERS[n]).collect();
                let mut s = open(file);
                assert_eq!(texts(&mut s), MEMBERS, "{what}");
                select(&mut s, i, true);
                s.key(key);
                assert_eq!(texts(&mut s), left, "{what}: gone at once");
                assert!(members(&mut s).iter().all(|m| !m.2), "{what}: nothing recorded");
                s.key("cmd-z");
                assert_eq!(texts(&mut s), MEMBERS, "{what}: undone");
                s.key("cmd-shift-z");
                assert_eq!(texts(&mut s), left, "{what}: done again");
                settle_changes(&mut s, i % 2 == 0);
                assert_eq!(texts(&mut s), left, "{what}: saved and read again");
            }
        }
    }
}

/// V02: the whole group selected and deleted: it is there, marked; accepted it goes, rejected it stays.
fn v02_group() {
    for file in ["floating", "nested"] {
        for key in KEYS {
            for accept in [true, false] {
                let what = format!("{file} {key} accept {accept}");
                let mut s = open(file);
                select(&mut s, 0, false);
                s.key(key);
                let now = members(&mut s);
                assert!(now.len() == 3 && now.iter().all(|m| m.2), "{what}: the group is marked deleted: {now:?}");
                settle_changes(&mut s, accept);
                assert_eq!(texts(&mut s), if accept { Vec::new() } else { MEMBERS.to_vec() }, "{what}");
                assert!(members(&mut s).iter().all(|m| !m.2), "{what}: no change is left");
            }
        }
    }
}

/// V03: the whole first line selected with the keys and deleted: the letters and the whole group are recorded.
fn v03_text_over() {
    for file in ["floating", "inline", "nested"] {
        for accept in [true, false] {
            let what = format!("{file} accept {accept}");
            let mut s = open(file);
            let (id, text) = s.paragraph(0);
            // The whole paragraph (the group in the text is wider than the page's text, on a line of its own).
            let end = members(&mut s)[2].0.offset + 1 + " after".len();
            s.update(|e, _, cx| {
                e.set_caret(FlowPos::new(id, 0), false, cx);
                e.set_caret(FlowPos::new(id, end), true, cx);
            });
            s.key("delete");
            let now = members(&mut s);
            assert!(now.len() == 3 && now.iter().all(|m| m.2), "{what}: the group is marked deleted: {now:?}");
            settle_changes(&mut s, accept);
            assert_eq!(texts(&mut s), if accept { Vec::new() } else { MEMBERS.to_vec() }, "{what}");
            if !accept {
                assert_eq!(s.paragraph(0).1, text, "{what}: the letters are back");
            }
        }
    }
}

/// V04: a floating shape, a floating picture and a picture in the line, in no group, each deleted by each key: it is there, marked; accepted that one goes, rejected it stays.
fn v04_alone() {
    let mut n = 0;
    for i in 0..4 {
        for key in KEYS {
            for accept in [true, false] {
                n += 1;
                let mut s = open("alone");
                let before = members(&mut s);
                assert_eq!(before.len(), 4, "two shapes, a floating picture and one in the line: {before:?}");
                let at = before[i].0;
                let what = format!("{i} {:?} {key} accept {accept}", before[i].1);
                s.update(|e, _, cx| {
                    e.set_caret(at, false, cx);
                    if i < 3 {
                        e.select_shape(at, &[]);
                    } else {
                        // The one in the line of text, the last, is selected as a character is.
                        e.set_caret(FlowPos::new(at.para, at.offset + 1), true, cx);
                    }
                });
                s.key(key);
                if key == KEYS[0] && accept {
                    s.screenshot(&format!("k0408-deleted-{i}"));
                }
                let marked: Vec<bool> = members(&mut s).iter().map(|m| m.2).collect();
                assert_eq!(marked, (0..4).map(|k| k == i).collect::<Vec<_>>(), "{what}: that one is marked deleted, and nothing else");
                settle_changes(&mut s, accept);
                let left: Vec<String> = before.iter().enumerate().filter(|(k, _)| !accept || *k != i).map(|(_, m)| m.1.clone()).collect();
                assert_eq!(texts(&mut s), left, "{what}");
            }
        }
    }
    assert_eq!(n, 24);
}

/// V05 (R5): a member deleted while the changes are recorded leaves the body it leaves when they are not: no mark, and the group as large as what is left.
fn v05_same_file() {
    for file in ["floating", "nested"] {
        for i in 0..3 {
            let [recorded, not] = [true, false].map(|record| {
                let mut s = open(file);
                if !record {
                    s.menu("docx.track.record");
                }
                assert_eq!(s.document().track_changes, record);
                select(&mut s, i, true);
                s.key("delete");
                document_xml(&mut s)
            });
            assert!(!not.contains("<w:del "), "{file} {i}");
            assert_eq!(recorded, not, "{file} {i}");
        }
    }
}

/// V06: a selection of text that ends between the places of the members (which nobody sees): the letters are recorded, and the group is left, in the file too.
fn v06_text_to_a_part() {
    for file in ["floating", "inline", "nested"] {
        for i in 1..3 {
            let what = format!("{file} to {i}");
            let mut s = open(file);
            let (from, to) = (FlowPos::new(members(&mut s)[i].0.para, 0), members(&mut s)[i].0);
            let text = s.paragraph(0).1;
            s.update(|e, _, cx| {
                e.set_caret(from, false, cx);
                e.set_caret(to, true, cx);
            });
            s.key("delete");
            assert!(members(&mut s).iter().all(|m| !m.2), "{what}: no member is marked");
            let xml = document_xml(&mut s);
            let deleted: Vec<&str> = xml.split("<w:del ").skip(1).map(|t| t.split("</w:del>").next().unwrap()).collect();
            assert!(deleted.len() == 1 && deleted[0].contains("Before ") && !deleted[0].contains("wsp"), "{what}: {deleted:?}");
            settle_changes(&mut s, true);
            assert_eq!(texts(&mut s), MEMBERS, "{what}: accepted");
            assert_eq!(s.paragraph(0).1, text.replacen("Before ", "", 1), "{what}");
        }
    }
}

/// V07: a group marked deleted: selected and deleted again it stays marked, by who did it first; an undo and a redo take the mark away and put it back; without the markup it is not drawn.
fn v07_again() {
    for file in ["floating", "nested"] {
        let mut s = open(file);
        select(&mut s, 0, false);
        s.key("delete");
        let marked = s.document();
        assert!(members(&mut s).iter().all(|m| m.2), "{file}");
        select(&mut s, 0, false);
        s.key("delete");
        assert_eq!(s.document().body, marked.body, "{file}: deleted again");
        s.key("cmd-z");
        assert!(members(&mut s).iter().all(|m| !m.2) && members(&mut s).len() == 3, "{file}: undone, in one step");
        s.key("cmd-shift-z");
        assert_eq!(s.document().body, marked.body, "{file}: done again");
        let drawn = |s: &mut Scenario| s.with(|e, _| crate::flow_layout::pages(e.flow().unwrap(), &e.resources).pages.iter().flat_map(|p| &p.items).filter(|i| matches!(i, crate::flow_layout::Item::Shape { .. })).count());
        let all = drawn(&mut s);
        s.menu("docx.track.display.none");
        assert_eq!((all - drawn(&mut s), s.document().body == marked.body), (3, true), "{file}: not drawn without the markup");
    }
}

/// V09 (K0411): a shape, a picture and a group marked deleted, as Windows Word shows them: with all the markup as they were, a bar beside the line they are in, and one line through the
/// middle of a picture in the line of text; with simple markup gone, the bar there; with none gone, no bar; in the original as they were, no bar.
fn v09_shown_and_hidden() {
    use crate::flow_layout::Item;
    for (file, i) in [("alone", 0), ("alone", 1), ("alone", 2), ("alone", 3), ("floating", 0), ("inline", 0), ("nested", 0)] {
        let mut s = open(file);
        let (group, all) = (file != "alone", members(&mut s));
        let (from, to) = if group { (all[0].0, FlowPos::new(all[2].0.para, all[2].0.offset + 1)) } else { (all[i].0, FlowPos::new(all[i].0.para, all[i].0.offset + 1)) };
        // The shapes and pictures drawn, the bars (top, bottom), the lines over a picture (x, middle, width), the lines of text (paragraph, top, bottom)
        // and the thin lines in the reviewer's colour (x, y, width).
        type Drawn = (usize, Vec<(f32, f32)>, Vec<(f32, f32, f32)>, Vec<(u32, f32, f32)>, Vec<(f32, f32, f32)>);
        let mark = crate::render::shape_view::hsla(ibis_doc_model::Color::opaque(crate::flow_layout::REVISION_AUTHOR_PALETTE[0]));
        let drawn = |s: &mut Scenario| -> Drawn {
            s.with(|e, _| {
                let pages = crate::flow_layout::pages(e.flow().unwrap(), &e.resources);
                let mut out: Drawn = Default::default();
                for item in pages.pages.iter().flat_map(|p| &p.items) {
                    match item {
                        Item::Shape { .. } | Item::Picture { .. } => out.0 += 1,
                        Item::Rect { y, w, h, .. } if *w == crate::flow_layout::REVISION_BAR_WIDTH => out.1.push((*y, y + h)),
                        Item::Rect { x, y, w, h, color } if *h < 3.0 && *w > 10.0 && *color == mark => out.4.push((*x, *y, *w)),
                        Item::OverLine { x, y, w, h, .. } => out.2.push((*x, y + h / 2.0, *w)),
                        Item::Line { para, y, h, .. } => out.3.push((*para, *y, y + h)),
                        _ => {}
                    }
                }
                out
            })
        };
        let before = drawn(&mut s);
        assert_eq!((before.0, before.1.len(), before.2.len()), (all.len(), 0, 0), "{file} {i}: nothing changed yet");
        let picture = s.with(|e, _| crate::flow_layout::pages(e.flow().unwrap(), &e.resources).pages.iter().flat_map(|p| &p.items).find_map(|it| if let Item::Picture { x, y, w, h, .. } = it { Some((*x, y + h / 2.0, *w)) } else { None }));
        s.update(|e, _, cx| {
            e.set_caret(from, false, cx);
            e.set_caret(to, true, cx);
        });
        s.key("delete");
        let gone = members(&mut s).iter().filter(|m| m.2).count();
        assert_eq!(gone, if group { 3 } else { 1 }, "{file} {i}: marked");
        for (mode, hidden, bar) in [("all", false, true), ("simple", true, true), ("none", true, false), ("original", false, false)] {
            let what = format!("{file} {i} {mode}");
            s.menu(&format!("docx.track.display.{mode}"));
            s.screenshot(&format!("k0411-{file}-{i}-{mode}"));
            let now = drawn(&mut s);
            assert_eq!(now.0, before.0 - if hidden { gone } else { 0 }, "{what}: what is drawn");
            assert_eq!(now.1.len(), usize::from(bar), "{what}: the bars {:?}", now.1);
            if bar {
                let beside: Vec<_> = now.3.iter().filter(|l| now.1[0].0 < l.2 - 0.01 && now.1[0].1 > l.1 + 0.01).collect();
                assert!(beside.len() == 1 && beside[0].0 == from.para, "{what}: the bar {:?} beside the line it is in, {:?}", now.1, now.3);
            }
            if file == "alone" && i == 3 && mode == "all" {
                let (line, picture) = (now.2[0], picture.expect("the picture in the line"));
                assert!(now.2.len() == 1 && (line.0 - picture.0).abs() < 0.01 && (line.1 - picture.1).abs() < 0.01 && (line.2 - picture.2).abs() < 0.01, "{what}: {:?} through the middle of {picture:?}", now.2);
                assert!(now.4.is_empty(), "{what}: no other line: {:?}", now.4);
            } else {
                assert!(now.2.is_empty(), "{what}: no line over it");
                assert_eq!(now.4.len(), usize::from(file == "inline" && mode == "all"), "{what}: the strike of the text behind a group in the line: {:?}", now.4);
            }
        }
    }
}

/// K0411: a picture in the line of text that is an insertion, after inserted letters: a bar beside its line, the letters' own line on under it, none through it. (Word 16.0.20625, this title with
/// the letters and the picture inserted, in 游ゴシック Light, ＭＳ 明朝, ＭＳ ゴシック, 游明朝, 游ゴシック and メイリオ: one line under both, where the typeface has its underline, whatever the foot of the line of text is.)
fn inserted_picture() {
    use crate::flow_layout::Item;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 2));
    let png = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/editing/picture-120x60.png")).unwrap();
    s.update(|e, _, cx| {
        e.doc_insert_picture(png, ibis_doc_model::MediaFormat::Png, cx);
        // Marked here as Word's files have it (`w:ins`): the editor does not record the insertion of a picture itself yet.
        let revision = ibis_doc_model::Revision { kind: ibis_doc_model::RevisionKind::Insert, author: "A".into(), date: "2026-12-24T00:00:00Z".into(), also: None };
        let letters = ibis_doc_model::FlowCommand::InsertText { at: FlowPos::new(id, 2), text: "国国".into(), format: None };
        assert!(e.run_flow(vec![letters, ibis_doc_model::FlowCommand::MarkRevision { from: FlowPos::new(id, 2), to: FlowPos::new(id, 5), revision: Some(revision) }], cx));
    });
    s.screenshot("k0411-inserted");
    let mark = crate::render::shape_view::hsla(ibis_doc_model::Color::opaque(crate::flow_layout::REVISION_AUTHOR_PALETTE[0]));
    s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().unwrap(), &e.resources);
        let items = &pages.pages[0].items;
        let (x, foot, w) = items.iter().find_map(|i| if let Item::Picture { x, y, w, h, .. } = i { Some((*x, y + h, *w)) } else { None }).expect("the picture");
        // The lines under what is inserted: the letters' and the picture's, in one or in more pieces.
        let mut under: Vec<(f32, f32, f32, f32)> = items.iter().filter_map(|i| if let Item::Rect { x, y, w, h, color } = i { (*color == mark && *h < 3.0 && *w > 3.0).then_some((*x, x + w, *y, *h)) } else { None }).collect();
        under.sort_by(|a, b| a.0.total_cmp(&b.0));
        let &(from, mut to, top, thick) = under.first().expect("a line under what is inserted");
        assert!(top >= foot, "under the picture, whose foot is {foot}: {under:?}");
        for &(a, b, y, h) in &under[1..] {
            assert!((y - top).abs() < 0.01 && (h - thick).abs() < 0.01 && a <= to + 0.1, "the picture's line is the letters': {under:?}");
            to = to.max(b);
        }
        // Where the first inserted letter is laid out, in the line the picture is in.
        let first = items.iter().find_map(|i| if let Item::Line { x, y, h, stops, .. } = i { (*y <= foot && foot <= y + h).then(|| stops.iter().find(|(at, _)| *at == 2).map(|(_, left)| x + left)).flatten() } else { None }).expect("the first letter");
        assert!((from - first).abs() < 0.1 && (to - (x + w)).abs() < 0.1, "from the first letter at {first} to the end of the picture at {x}, {w} wide: {under:?}");
        assert!(!items.iter().any(|i| matches!(i, Item::OverLine { .. })), "none through it");
        assert_eq!(items.iter().filter(|i| matches!(i, Item::Rect { w, .. } if *w == crate::flow_layout::REVISION_BAR_WIDTH)).count(), 1, "the bar");
    });
}
