// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #310: Escape in the find field is what the screen's real Office does (measured on Windows with Word, PowerPoint and Excel, `tasks/doc/test-design/issue-310.md`):
//! the document screen (Word) first empties the field and then gives the keys back to the document, the panel staying open; the presentation screen (PowerPoint) gives the keys back to the slide at
//! once, the field keeping its text; the spreadsheet screen (Excel, whose find is a window) closes the panel. The behaviour is `FormatEditor::FIND_ESCAPE`, one place for the three screens.
use super::Scenario;
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::Focusable;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue310_escape_in_the_find_field_empties_it_then_goes_to_the_document", docx),
        ("xlsx::issue310_escape_in_the_find_field_closes_the_panel", xlsx),
        ("pptx::issue310_escape_in_the_find_field_goes_to_the_slide", pptx),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// (the sidebar is open, the text of the field, whether the field has the keys).
fn state(s: &mut Scenario, query: impl Fn(&crate::shell::editor::BaseEditor) -> Option<gpui_kit::Entity<gpui_kit::component::input::InputState>>) -> (bool, String, bool) {
    s.update(|e, window, cx| match query(e) {
        Some(q) => (e.sidebar_open, q.read(cx).value().to_string(), q.read(cx).focus_handle(cx).is_focused(window)),
        None => (e.sidebar_open, String::new(), false),
    })
}

fn docx() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.key("secondary-f");
    s.type_text("abc");
    let find = |e: &crate::shell::editor::BaseEditor| e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.clone());
    assert_eq!(state(&mut s, find), (true, "abc".to_string(), true), "the field has the keys and the text");
    s.key("escape");
    assert_eq!(state(&mut s, find), (true, String::new(), true), "the first Escape empties the field (Word)");
    s.key("escape");
    assert_eq!(state(&mut s, find), (true, String::new(), false), "the second gives the keys back to the document, the panel stays open");
}

fn xlsx() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.click_cell("A1");
    s.key("secondary-f");
    s.type_text("abc");
    let find = |e: &crate::shell::editor::BaseEditor| e.sheet_state().and_then(|st| st.find.as_ref()).map(|f| f.query.clone());
    assert_eq!(state(&mut s, find), (true, "abc".to_string(), true));
    s.key("escape");
    let (open, _, focused) = state(&mut s, find);
    assert!(!open && !focused, "Escape closes the find panel (Excel's find window)");
    // The keys are the sheet's again: an arrow key moves the cell.
    s.key("down");
    assert_eq!(s.selected(), "A2");
    // Ctrl+F opens it again.
    s.key("secondary-f");
    assert!(state(&mut s, find).0);
}

fn pptx() {
    let mut s = Scenario::open("test/editing/pptx-comments-legacy.pptx");
    s.size(1200., 800.);
    s.key("secondary-f");
    s.type_text("abc");
    let find = |e: &crate::shell::editor::BaseEditor| e.shape_edit.find.as_ref().map(|f| f.query.clone());
    assert_eq!(state(&mut s, find), (true, "abc".to_string(), true));
    s.key("escape");
    assert_eq!(state(&mut s, find), (true, "abc".to_string(), false), "the keys go back to the slide at once, the field keeps its text, the panel stays (PowerPoint)");
}
