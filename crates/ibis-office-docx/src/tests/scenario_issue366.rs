// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #366 on the document screen (the test design `tasks/doc/test-design/issue-366-shape-click.md`): a click on a shape with no letters selects it, a click on its
//! letters edits them, beside them selects, a double click edits, a text box is edited by one click anywhere in it. The one decision is `shell::shape_click`; the sheet's and the
//! slide's tests are `ibis-office-app/src/tests/shell/issue366_shape_click.rs`.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::flow_layout::Item;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{FlowPos, ShapeId};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue366_t1_a_click_on_an_empty_shape_selects_it_and_delete_removes_it", t1_empty_shape_selected as fn()),
        ("docx::issue366_t4_a_double_click_edits_an_empty_shape", t4_double_click),
        ("docx::issue366_t5_t6_on_the_letters_edits_beside_them_selects", t5_t6_letters),
        ("docx::issue366_t8_a_text_box_is_edited_by_one_click_anywhere_inside", t8_text_box),
        ("docx::issue366_t14_shift_click_only_selects", t14_shift),
        ("docx::issue366_t27_a_text_box_stays_a_text_box_when_saved", t27_saved),
    ]
}

const SAMPLE: &str = "test/editing/genko-sample.docx";

fn editing(s: &mut Scenario) -> bool {
    s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some()))
}

fn selected(s: &mut Scenario) -> bool {
    s.with(|e, _| e.shape_is_selected() && e.doc_state().is_some_and(|d| d.box_edit.is_none()))
}

/// The id of the newest shape of the body.
fn newest(s: &mut Scenario) -> u64 {
    super::issue327_tests::shape_ats(s).into_iter().map(|(i, _)| i).max().expect("a shape")
}

/// The window point at (`fx`, `fy`) of the frame of shape `shape` (0 its left or top, 1 its right or bottom).
fn in_frame(s: &mut Scenario, shape: u64, fx: f32, fy: f32) -> (f32, f32) {
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, h } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x + *w * fx, *y + *h * fy));
                }
            }
        }
        None
    });
    let (page, x, y) = found.unwrap_or_else(|| panic!("shape {shape} is not drawn"));
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
}

/// The window point of the middle of character `index` of the shape's first paragraph, where it was painted.
fn letter(s: &mut Scenario, shape: u64, index: usize) -> (f32, f32) {
    s.settle();
    s.with(|e, _| {
        let drawn = e.resources.drawn_texts.get(ShapeId(shape)).expect("the shape's letters were painted");
        let paragraphs = drawn.paragraphs.borrow();
        let q = paragraphs[0].borrow();
        let c = q.chars[index];
        let line = q.lines[c.line];
        q.to_window(c.x + c.advance / 2.0, line.top + line.height / 2.0)
    })
}

/// A click in the page's text, away from the shapes: nothing selected.
fn click_away(s: &mut Scenario) {
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
}

/// A rectangle of the menu (empty), nothing selected after it.
fn with_rect(s: &mut Scenario) -> u64 {
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
    s.menu("shape.rect");
    s.click_text(FlowPos::new(id, 3));
    let shape = newest(s);
    s.key("escape");
    click_away(s);
    shape
}

/// A rectangle with `text` typed into it (by a double click, as a hand does), nothing selected after it.
fn with_lettered_rect(s: &mut Scenario, text: &str) -> u64 {
    let shape = with_rect(s);
    let middle = in_frame(s, shape, 0.5, 0.5);
    s.double_click(middle);
    assert!(editing(s), "a double click edits the empty rectangle");
    s.type_text(text);
    s.key("escape");
    click_away(s);
    shape
}

/// T1 (R2, R6, the document): a click on an empty rectangle selects it (no edit) and Delete removes it.
fn t1_empty_shape_selected() {
    for key in ["delete", "backspace"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        let shape = with_rect(&mut s);
        let middle = in_frame(&mut s, shape, 0.5, 0.5);
        s.click(middle);
        assert!(selected(&mut s), "{key}: one click on the empty rectangle selects it and does not edit it");
        s.key(key);
        assert!(!super::issue327_tests::shape_ats(&mut s).iter().any(|(i, _)| *i == shape), "{key}: the shape is gone");
    }
}

/// T4 (R5): a double click on an empty shape edits it.
fn t4_double_click() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let shape = with_rect(&mut s);
    let middle = in_frame(&mut s, shape, 0.5, 0.5);
    s.double_click(middle);
    assert!(editing(&mut s), "a double click edits the empty shape");
    s.key("escape");
    assert!(selected(&mut s), "Esc leaves it selected");
}

/// T5 and T6 (R3, R4): with "abc" in the rectangle, a click on "b" edits; a click in the shape's corner, off the letters, selects.
fn t5_t6_letters() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let shape = with_lettered_rect(&mut s, "abc");
    let b = letter(&mut s, shape, 1);
    s.click(b);
    assert!(editing(&mut s), "one click on the letters edits them");
    s.key("escape");
    click_away(&mut s);
    let corner = in_frame(&mut s, shape, 0.1, 0.15);
    s.click(corner);
    assert!(selected(&mut s), "one click beside the letters selects the shape");
}

/// T8 (R1, the document's text box): a text box is edited by one click on its letters and in its corner off them.
fn t8_text_box() {
    for (what, fx, fy) in [("the middle", 0.5, 0.5), ("the inner corner", 0.92, 0.85)] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 0));
        s.menu("insert.text-box");
        s.click_text(FlowPos::new(id, 0));
        let shape = newest(&mut s);
        s.type_text("abc");
        s.key("escape");
        click_away(&mut s);
        let at = in_frame(&mut s, shape, fx, fy);
        s.click(at);
        assert!(editing(&mut s), "{what}: one click in a text box edits it");
    }
}

/// T14 (R13): a Shift click on the letters of a shape selects it and does not edit.
fn t14_shift() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let shape = with_lettered_rect(&mut s, "abc");
    let b = letter(&mut s, shape, 1);
    s.shift_click(b);
    assert!(!editing(&mut s), "a Shift click does not edit");
}

/// T27 (R1): a text box saved and opened again is still edited by one click in its corner (`wps:cNvSpPr txBox="1"` is written and read).
fn t27_saved() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.menu("insert.text-box");
    // (Dragged out, a box with room around its text for the click in its corner; a click puts Word's narrow box that fits its text, K0142.)
    s.place_armed_by_drag_here();
    s.type_text("abc");
    s.key("escape");
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("issue366-saved.docx");
    s.update(|e, w, _| e.save_to(path.clone(), w)).expect("saved");
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200.0, 900.0);
    click_away(&mut s);
    let shape = newest(&mut s);
    let corner = in_frame(&mut s, shape, 0.92, 0.85);
    s.click(corner);
    assert!(editing(&mut s), "the text box read again is edited by one click in its corner");
}
