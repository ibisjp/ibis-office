// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #159 (the link to the running app, `live_link.rs`): an edit made through the link is the window's own: the window shows it and its Undo takes it back. The Mac check could not press
//! the window's Edit > Undo from outside, so this is the scenario's: the same `LiveHost` the link's thread feeds, over the app's real windows (`AppWindows`), then the key ⌘Z in the window.
use crate::docx::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use ibis_doc_service::{Limits, LiveHost, LivePolicy};
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::live_link_an_edit_through_the_link_is_taken_back_by_the_windows_undo", edit_then_window_undo)]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn edit_then_window_undo() {
    let mut s = Scenario::open("test/editing/autospace-letters.docx");
    let first = s.paragraph(0).1;
    let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    let mut host = LiveHost::new("test", None);
    let policy = || LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    let args = json!({ "document_id": id, "at": { "paragraph": 0, "offset": 0 }, "text": "MCP " });
    s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy(), "docx_insert_text", &args)).expect("the insert through the link");
    s.settle();
    assert_eq!(s.paragraph(0).1, format!("MCP {first}"), "the window shows what the link inserted");
    s.key("cmd-z");
    s.settle();
    assert_eq!(s.paragraph(0).1, first, "the window's own Undo takes it back");
    // And the link sees the window's undone state: a read gives the first text again.
    let read = json!({ "document_id": id, "format": "plain" });
    let text = s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy(), "docx_get_text", &read)).expect("a read through the link");
    assert!(text["text"].as_str().unwrap().starts_with(first.as_str()), "the link reads the window's document as the window has it");
}
