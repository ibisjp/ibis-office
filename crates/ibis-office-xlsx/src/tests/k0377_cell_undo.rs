// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0377: Undo and Redo while a cell is being typed into work in the entry (`cell_edit_history.rs`): the cell stays open, and the sheet's own steps stay as they are.
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::sheet::CellValue;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0377_undo_while_typing_takes_back_what_was_typed", typed_is_taken_back),
        ("xlsx::k0377_undo_while_typing_leaves_the_sheets_steps", the_sheet_is_left),
        ("xlsx::k0377_undo_while_typing_goes_by_excels_steps", step_by_step),
        ("xlsx::k0377_undo_while_composing_takes_the_composition_back", a_composition_goes_whole),
    ]
}

/// The text being typed; `None`: no cell is open.
fn typed(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.cell_edit().map(|c| c.text.clone()))
}

fn steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn typed_is_taken_back() {
    // A new workbook: its own history is empty, and the menu's 元に戻す is on for the entry.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("B2");
    s.type_text("abc");
    assert_eq!(s.menu_state("edit.undo").map(|m| m.0), Some(true), "元に戻す can be chosen while typing");
    s.key("cmd-z");
    assert_eq!(typed(&mut s).as_deref(), Some(""), "what was typed is taken back, and the cell stays open");
    assert_eq!(s.menu_state("edit.undo").map(|m| m.0), Some(false), "no step is left");
    s.key("cmd-z");
    assert_eq!(typed(&mut s).as_deref(), Some(""), "nothing more to take back: the cell stays open");
    s.key("cmd-shift-z");
    assert_eq!(typed(&mut s).as_deref(), Some("abc"), "Redo puts it back");
    s.type_text("d");
    s.key("enter");
    assert_eq!(s.value("B2"), CellValue::Text("abcd".into()), "the caret was after the text put back");
    s.key("cmd-z");
    assert_eq!(s.value("B2"), CellValue::Empty, "finished, the entry is one step of the sheet");
}

fn the_sheet_is_left() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("A1");
    s.type_text("first");
    s.key("enter");
    let before = steps(&mut s);
    s.click_cell("C3");
    s.type_text("xyz");
    for _ in 0..3 {
        s.key("cmd-z");
    }
    assert_eq!(s.value("A1"), CellValue::Text("first".into()), "the entry before stays");
    assert_eq!(steps(&mut s), before);
    // Esc leaves the entry: Undo is the sheet's again.
    s.key("escape");
    assert_eq!(typed(&mut s), None);
    s.key("cmd-z");
    assert_eq!(s.value("A1"), CellValue::Empty);
}

/// The measured cases (tasks/doc/requests/K0377-excel-undo-while-typing.md), on a cell typed into at once (empty before) and on one opened with F2 (zz). B2, entered before, stays.
fn step_by_step() {
    // What is done, and the texts that Undo goes back over; then nothing more happens. (`before` is the cell's text before.)
    type Do = fn(&mut Scenario);
    let paste: Do = |s| {
        s.type_text("abc");
        s.with_app(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("PQ".into())));
        s.key("cmd-v");
        s.type_text("d");
    };
    let backspace: Do = |s| {
        s.type_text("abcdef");
        for _ in 0..3 {
            s.key("backspace");
        }
    };
    let cases: [(&str, Do, &[&str]); 5] = [
        ("1: letters", |s| s.type_text("abc"), &["abc"]),
        ("3: letters and Backspace", backspace, &["abc"]),
        ("4: letters and a composition", |s| { s.type_text("ab"); s.ime("にほ", "日本"); }, &["ab日本"]),
        ("a composition, then letters", |s| { s.ime("にほ", "日本"); s.type_text("ab"); }, &["日本ab"]),
        ("5: a paste between letters", paste, &["abcPQd", "abcPQ", "abc"]),
    ];
    for (what, act, texts) in cases {
        for before in ["", "zz"] {
            let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
            s.click_cell("B2");
            s.enter("first", "enter");
            s.click_cell("D4");
            if !before.is_empty() {
                s.enter(before, "enter");
                s.click_cell("D4");
                s.key("f2");
            }
            let kept = steps(&mut s);
            act(&mut s);
            let mut states: Vec<String> = texts.iter().map(|t| format!("{before}{t}")).collect();
            states.push(before.to_string());
            assert_eq!(typed(&mut s).as_ref(), Some(&states[0]), "setup, {what}, {before:?}");
            for text in &states[1..] {
                s.key("cmd-z");
                assert_eq!(typed(&mut s).as_ref(), Some(text), "{what}, {before:?}: undone");
            }
            s.key("cmd-z");
            assert_eq!(typed(&mut s).as_deref(), Some(before), "{what}: nothing more, and the cell is open");
            for text in states.iter().rev().skip(1) {
                s.key("cmd-shift-z");
                assert_eq!(typed(&mut s).as_ref(), Some(text), "{what}, {before:?}: redone");
            }
            s.key("cmd-shift-z");
            assert_eq!(typed(&mut s).as_ref(), Some(&states[0]), "{what}: nothing more to redo");
            assert_eq!((steps(&mut s), s.value("B2")), (kept, CellValue::Text("first".into())), "{what}: the sheet is left");
        }
    }
    // 2: moving the caret ends the step (opened with F2: the arrow moves the caret), also when it comes back to the same place.
    for (keys, end, middle) in [(&["left"][..], "zzabxc", "zzabc"), (&["left", "right"][..], "zzabcx", "zzabc")] {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.click_cell("D4");
        s.enter("zz", "enter");
        s.click_cell("D4");
        s.key("f2");
        s.type_text("abc");
        for key in keys {
            s.key(key);
        }
        s.type_text("x");
        for text in [end, middle, "zz"] {
            assert_eq!(typed(&mut s).as_deref(), Some(text), "{keys:?}");
            s.key("cmd-z");
        }
        assert_eq!(typed(&mut s).as_deref(), Some("zz"), "{keys:?}");
        // A new letter after an Undo: what was taken back is gone.
        s.type_text("!");
        s.key("cmd-shift-z");
        assert_eq!(typed(&mut s).as_deref(), Some("zz!"), "{keys:?}");
    }
    // 2, typed at once: the arrow finishes the cell, and Undo takes back only what is typed into the next one.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("D4");
    s.type_text("abc");
    s.key("left");
    s.type_text("x");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!((typed(&mut s).as_deref(), s.value("D4")), (Some(""), CellValue::Text("abc".into())));
}

/// Undo in the middle of a composition (an Android keyboard keeps composing the last word; Excel's way is not measured): what is typed on end goes with it, and nothing is left composing.
fn a_composition_goes_whole() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("B2");
    s.type_text("a");
    s.ime_compose("ab");
    s.ime_compose("abc");
    s.menu("edit.undo");
    assert_eq!(typed(&mut s).as_deref(), Some(""));
    assert!(s.with(|e, _| e.cell_edit().is_some_and(|c| c.marked.is_none())));
}
