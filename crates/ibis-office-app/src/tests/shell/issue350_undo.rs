// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350, the undo history held to its budget (design: `tasks/doc/test-design/issue-350-undo.md`), in the windows of the three screens.
//! T05: with the history over its budget (steps of 1 MB to more than the budget), every way in undoes and redoes the same steps of the one history: the keys (⌘Z / ⇧⌘Z, which are
//! Ctrl+Z / Ctrl+Shift+Z off the Mac), the menu commands `edit.undo` and `edit.redo` (which the quick access toolbar, the title bar's buttons and the keyboard's row run), and the
//! MCP link's `app_undo_document` / `app_redo_document` (the `LiveHost` that `--mcp --running-app` and `--call` feed); none goes past the steps kept.
//! T07: the steps of an AI answer that are over the budget: the steps before the answer go, the answer is merged from its mark (`live_access::merge_undo_since`) into one step,
//! and one Undo takes all of it back without taking a step from before the answer.
use std::sync::Arc;

use crate::shell::scenario::Scenario;
use ibis_doc_model::command::UNDO_HISTORY_BYTES;
use ibis_doc_model::{Command, EmbeddedFont};
use ibis_doc_service::{Limits, LiveHost, LivePolicy};
use ibis_formats::Kind;
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue350_t05_every_way_in_undoes_the_same_kept_steps", every_way_in),
        ("shell::issue350_t07_an_ai_answer_over_the_budget_is_one_step", ai_answer_over_budget),
    ]
}

const MB: usize = 1 << 20;
const PPTX: &str = "test/editing/88-review-order.pptx";

/// Step `n` of the document: its embedded fonts become one font `F{n}` of 1 MB (the step keeps the font before: a step of about 1 MB, in any format).
fn font_step(s: &mut Scenario, n: usize) {
    s.update(|e, _, cx| {
        let font = EmbeddedFont { typeface: format!("F{n}"), bold: false, italic: false, data: Arc::from(vec![n as u8; MB]) };
        e.document.execute(vec![Command::SetEmbeddedFonts { fonts: vec![font] }]).unwrap();
        cx.notify();
    });
}

fn font(s: &mut Scenario) -> String {
    s.with(|e, _| e.document.presentation().fonts.first().map(|f| f.typeface.clone()).unwrap_or_default())
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn every_way_in() {
    let policy = || LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    // Files (the link reaches a window of a saved file only).
    for (kind, file) in [(Kind::Document, "test/editing/autospace-letters.docx"), (Kind::Workbook, "test/editing/xlsx-sales.xlsx"), (Kind::Presentation, PPTX)] {
        let mut s = Scenario::open(file);
        s.settle();
        let n = UNDO_HISTORY_BYTES / MB + 20;
        for i in 1..=n {
            font_step(&mut s, i);
        }
        let kept = s.with(|e, _| e.document.undo_steps());
        assert!(kept < n, "{kind:?}: old steps went ({kept} of {n} kept)");
        assert!(s.with(|e, _| e.document.history_bytes()) <= UNDO_HISTORY_BYTES, "{kind:?}: within the budget");
        let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
        let mut host = LiveHost::new("test", None);
        // Each way in, one undo and one redo: the same newest step, by the same step number.
        let ways: [(&str, &str, &str); 3] = [("keys", "cmd-z", "cmd-shift-z"), ("menu", "edit.undo", "edit.redo"), ("mcp", "app_undo_document", "app_redo_document")];
        for (way, undo, redo) in ways {
            let before = (undo_len(&mut s), font(&mut s));
            let run = |s: &mut Scenario, host: &mut LiveHost, what: &str| match way {
                "keys" => s.key(what),
                "menu" => s.menu(what),
                _ => {
                    s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy(), what, &json!({ "document_id": id, "count": 1 }))).expect("the call through the link");
                }
            };
            run(&mut s, &mut host, undo);
            s.settle();
            assert_eq!(undo_len(&mut s), before.0 - 1, "{kind:?} {way}: one step back");
            assert_eq!(font(&mut s), format!("F{}", n - 1), "{kind:?} {way}: the newest step is taken back");
            run(&mut s, &mut host, redo);
            s.settle();
            assert_eq!((undo_len(&mut s), font(&mut s)), before, "{kind:?} {way}: and done again");
        }
        // Undo as far as it goes by each way: the same steps, and no way goes past them.
        for (way, undo, _) in ways {
            let start = (undo_len(&mut s), font(&mut s));
            let mut k = 0;
            while s.with(|e, _| e.document.can_undo()) {
                match way {
                    "keys" => s.key(undo),
                    "menu" => s.menu(undo),
                    _ => {
                        s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy(), undo, &json!({ "document_id": id, "count": 1 }))).expect("undo");
                    }
                }
                s.settle();
                k += 1;
                assert!(k <= kept, "{kind:?} {way}: no more undos than the steps kept");
            }
            assert_eq!(k, kept, "{kind:?} {way}: every kept step undoes");
            assert_eq!(font(&mut s), format!("F{}", n - kept), "{kind:?} {way}: back to the oldest step kept, not past it");
            // The step past the kept ones is not there through MCP either.
            let more = s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy(), "app_undo_document", &json!({ "document_id": id, "count": 1000 }))).expect("undo");
            assert_eq!(more["undone"], json!(0), "{kind:?} {way}: count 1000 goes no further");
            while s.with(|e, _| e.document.can_redo()) {
                s.menu("edit.redo");
                s.settle();
            }
            assert_eq!((undo_len(&mut s), font(&mut s)), start, "{kind:?} {way}: redone to the newest step");
        }
    }
}

fn ai_answer_over_budget() {
    let mut s = Scenario::new_document(Kind::Presentation);
    s.settle();
    for i in 1..=5 {
        font_step(&mut s, i);
    }
    let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    let mark = s.with_app(|cx| ibis_office_shell::live_access::undo_len(cx, &id)).expect("the mark");
    // The answer: more than the budget of steps.
    let n = UNDO_HISTORY_BYTES / MB + 10;
    for i in 100..100 + n {
        font_step(&mut s, i);
    }
    s.with_app(|cx| ibis_office_shell::live_access::merge_undo_since(cx, &id, mark));
    s.settle();
    assert_eq!(s.with(|e, _| e.document.undo_steps()), 1, "T07: the answer's kept steps are one step, alone (the steps before the answer went)");
    s.menu("edit.undo");
    s.settle();
    let back = font(&mut s);
    assert!(back.starts_with("F1") && back.len() == 4, "T07: one Undo takes back the answer's kept steps ({back})");
    assert!(!s.with(|e, _| e.document.can_undo()), "T07: no step from before the answer is in it, and none is left to undo (they went)");
}
