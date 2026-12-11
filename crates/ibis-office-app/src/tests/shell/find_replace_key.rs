// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 置換's key (Ctrl+H on Windows and Linux, ⇧⌘H on a Mac: `shell::find::replace_key`) opens the screen's find panel on its replace row, as Word, Excel
//! and PowerPoint open their replace; Ctrl+F (⌘F) is the find, the replace row closed. The same key and action (`shell::find::OpenReplace`) on the three
//! screens, from the document and from the panel's field.
use super::Scenario;
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::find_the_replace_key_opens_the_replace_row", docx),
        ("xlsx::find_the_replace_key_opens_the_replace_row", xlsx),
        ("pptx::find_the_replace_key_opens_the_replace_row", pptx),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// (the sidebar is open, the panel shows its replace row); `None` when the screen has no find panel.
fn mode(s: &mut Scenario, replace_mode: fn(&crate::shell::editor::BaseEditor) -> Option<bool>) -> (bool, Option<bool>) {
    s.update(|e, _, _| (e.sidebar_open, replace_mode(e)))
}

/// The replace key from the document, the find key from the panel's field, the replace key from the field again.
fn keys(s: &mut Scenario, replace_mode: fn(&crate::shell::editor::BaseEditor) -> Option<bool>) {
    let replace = crate::shell::find::replace_key();
    s.key(replace);
    assert_eq!(mode(s, replace_mode), (true, Some(true)), "{replace} opens the find panel on its replace row");
    s.key("secondary-f");
    assert_eq!(mode(s, replace_mode), (true, Some(false)), "Ctrl+F (⌘F) is the find: the replace row closes");
    s.key(replace);
    assert_eq!(mode(s, replace_mode), (true, Some(true)), "{replace} with the keys in the panel's field: the replace row again");
}

fn docx() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    keys(&mut s, |e| e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.replace_mode));
}

fn xlsx() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.click_cell("A1");
    keys(&mut s, |e| e.sheet_state().and_then(|st| st.find.as_ref()).map(|f| f.replace_mode));
}

fn pptx() {
    let mut s = Scenario::open("test/editing/pptx-comments-legacy.pptx");
    s.size(1200., 800.);
    keys(&mut s, |e| e.shape_edit.find.as_ref().map(|f| f.replace_mode));
}
