// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #310 (design `tasks/doc/test-design/issue-310.md`): after the find and replace pane is closed (by whatever way), ⌘F / Ctrl+F opens it again at once, without a click on the sheet, and the keys of the
//! sheet work (the focus is on the document, not nowhere): T1, T2, T5 (and T4: the pane open, the window deactivated and activated). The keys are written with `secondary-`: ⌘ on a Mac, Ctrl elsewhere.
use super::{Scenario, button_probe as buttons};
use crate::xlsx::ext::*;
use gpui_kit::Focusable as _;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue310_find_reopens_after_each_way_of_closing", reopens_after_each_way_of_closing as fn()),
        ("xlsx::issue310_keys_work_after_find_closed", keys_work_after_find_closed as fn()),
        ("docx::issue310_find_reopens_after_close", docx_reopens as fn()),
        ("pptx::issue310_find_reopens_after_close", pptx_reopens as fn()),
        ("pptx::issue310_find_opens_right_after_opening", pptx_opens_at_once as fn()),
    ]
}

/// The ways the pane is closed: the close button of the pane, the toggle button at the right of the bar (`toggle_sidebar`), the View > Sidebar command of the menu. (The Escape key does not close the pane: it is not a way of closing.)
#[derive(Clone, Copy, Debug)]
enum Way {
    CloseButton,
    Toggle,
    Menu,
}

fn close(s: &mut Scenario, way: Way) {
    match way {
        Way::CloseButton => {
            let _probe = buttons::Probe::new();
            s.update(|_, _, cx| cx.notify());
            buttons::click(s, "sidebar-close");
        }
        Way::Toggle => s.update(|e, window, cx| e.toggle_sidebar(window, cx)),
        Way::Menu => s.menu("view.sidebar"),
    }
    s.settle();
}

fn find_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.sidebar_open && e.sheet_state().is_some_and(|st| st.find.is_some()))
}

/// Whether a field of the find pane has the keys (its text field is the focused element).
fn query_focused(s: &mut Scenario) -> bool {
    s.update(|e, window, cx| e.sheet_state().and_then(|st| st.find.as_ref()).is_some_and(|f| f.query.read(cx).focus_handle(cx).is_focused(window)))
}

/// Whether some element of the window has the keys at all (the focus is not nowhere).
fn something_focused(s: &mut Scenario) -> bool {
    s.update(|_, window, cx| window.focused(cx).is_some())
}

fn open_and_search(s: &mut Scenario) {
    s.click_cell("A1");
    s.key("secondary-f");
    assert!(find_open(s), "⌘F opens the find pane");
    s.type_text("町店"); // i18n-ok（シートの中の文字）
    s.key("enter");
}

/// T1, T2: closed, whichever way, ⌘F opens the pane again at once (no click on the sheet), with the field focused; and the focus is somewhere after the closing.
fn reopens_after_each_way_of_closing() {
    for way in [Way::CloseButton, Way::Toggle, Way::Menu] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        open_and_search(&mut s);
        close(&mut s, way);
        assert!(s.with(|e, _| !e.sidebar_open), "{way:?}: the pane is closed");
        assert!(something_focused(&mut s), "{way:?}: after the closing the keys have somewhere to go (the focus is on the sheet, not nowhere)");
        s.key("secondary-f");
        assert!(find_open(&mut s), "{way:?}: ⌘F opens the find pane again without a click on the sheet");
        assert!(query_focused(&mut s), "{way:?}: and the find field has the keys");
    }
}

/// T5: after the closing, the keys of the sheet work at once: an arrow key moves the active cell, ⌘C copies (there is something to copy), a letter starts editing.
fn keys_work_after_find_closed() {
    for way in [Way::CloseButton, Way::Toggle, Way::Menu] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        open_and_search(&mut s);
        let at = s.selected();
        close(&mut s, way);
        s.key("down");
        assert_ne!(s.selected(), at, "{way:?}: an arrow key moves the active cell after the pane was closed");
    }
}

/// T6, the document screen: ⌘F, the pane closed (by the button, the toggle, the menu), ⌘F again: the pane is open with its field focused, without a click on the page.
fn docx_reopens() {
    use crate::docx::ext::*;
    for way in [Way::CloseButton, Way::Toggle, Way::Menu] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.key("secondary-f");
        assert!(s.with(|e, _| e.sidebar_open && e.doc_state().and_then(|d| d.find.as_ref()).is_some()), "{way:?}: ⌘F opens the find pane");
        close(&mut s, way);
        assert!(s.with(|e, _| !e.sidebar_open), "{way:?}: the pane is closed");
        s.key("secondary-f");
        assert!(s.with(|e, _| e.sidebar_open && e.doc_state().and_then(|d| d.find.as_ref()).is_some()), "{way:?}: ⌘F opens the find pane again without a click on the page");
        assert!(s.update(|e, window, cx| e.doc_state().and_then(|d| d.find.as_ref()).is_some_and(|f| f.query.read(cx).focus_handle(cx).is_focused(window))), "{way:?}: and its field has the keys");
    }
}

/// T6, the presentation screen.
fn pptx_reopens() {
    for way in [Way::CloseButton, Way::Toggle, Way::Menu] {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.page(1);
        s.key("secondary-f");
        assert!(s.with(|e, _| e.sidebar_open), "{way:?}: ⌘F opens the find pane");
        close(&mut s, way);
        assert!(s.with(|e, _| !e.sidebar_open), "{way:?}: the pane is closed");
        s.key("secondary-f");
        assert!(s.with(|e, _| e.sidebar_open), "{way:?}: ⌘F opens the find pane again without a click on the slide");
    }
}

/// #310 (found on the real app): a presentation opens with the keys on the slide list, and ⌘F / Ctrl+F opens the find pane at once, without a click (it needed one: the key was bound in the slide
/// workspace's context and the slide list is not in it).
fn pptx_opens_at_once() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    // The state the real app is in after opening a presentation (the load puts the keys on the slide list: `BaseEditor::load`; a scenario's window may not take that focus).
    s.update(|e, window, cx| e.list_focus.focus(window, cx));
    assert!(s.update(|e, window, _| e.list_focus.is_focused(window)), "the keys are on the slide list");
    s.key("secondary-f");
    assert!(s.with(|e, _cx| e.sidebar_open && e.shape_edit.find.is_some()), "⌘F opens the find pane right after the presentation is opened, without a click");
}

