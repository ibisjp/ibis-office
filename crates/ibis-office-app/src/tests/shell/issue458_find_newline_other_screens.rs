// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #458 (design `tasks/doc/test-design/issue-458.md`), T18 and T19: the find fields are one shared part of the three screens (`shell/find_fields.rs`), and the
//! break Ctrl+J puts is the spreadsheet screen's (Excel's Ctrl+J). On the document and presentation screens Ctrl+J in the find field puts no hidden break (their find matches
//! within a paragraph, so a break there would only make the search find nothing) and does not reach the document (there Ctrl+J is 両端揃え): the field and the document are
//! as they were. These hold before the change and guard it.
use super::Scenario;
use crate::docx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue458_t18_ctrl_j_in_the_find_field_puts_no_break", docx),
        ("pptx::issue458_t19_ctrl_j_in_the_find_field_puts_no_break", pptx),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// 甲, Ctrl+J, 乙 in the find field opened by Ctrl+F (⌘F): the field holds 甲乙, the document is not changed, the keys stay in the field.
fn check(s: &mut Scenario, query: fn(&crate::shell::editor::BaseEditor, &gpui_kit::App) -> Option<String>, focused: fn(&crate::shell::editor::BaseEditor, &gpui_kit::Window, &gpui_kit::App) -> bool) {
    let dirty = s.with(|e, _| e.is_dirty());
    s.key("secondary-f");
    s.settle();
    s.type_text("甲"); // i18n-ok (test text)
    s.key("ctrl-j");
    s.type_text("乙"); // i18n-ok (test text)
    s.settle();
    assert_eq!(s.with(move |e, cx| query(e, cx)).as_deref(), Some("甲乙"), "no break is put in the find field"); // i18n-ok (test text)
    assert_eq!(s.with(|e, _| e.is_dirty()), dirty, "Ctrl+J does not reach the document");
    assert!(s.update(move |e, w, cx| focused(e, w, cx)), "the keys stay in the find field");
}

fn docx() {
    use gpui_kit::Focusable as _;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    check(
        &mut s,
        |e, cx| e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.read(cx).value().to_string()),
        |e, w, cx| e.doc_state().and_then(|d| d.find.as_ref()).is_some_and(|f| f.query.read(cx).focus_handle(cx).is_focused(w)),
    );
}

fn pptx() {
    use gpui_kit::Focusable as _;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    s.page(1);
    check(
        &mut s,
        |e, cx| e.shape_edit.find.as_ref().map(|f| f.query.read(cx).value().to_string()),
        |e, w, cx| e.shape_edit.find.as_ref().is_some_and(|f| f.query.read(cx).focus_handle(cx).is_focused(w)),
    );
}
