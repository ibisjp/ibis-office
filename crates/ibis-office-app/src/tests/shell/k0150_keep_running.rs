// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0150 (design `tasks/doc/test-design/macos-keep-running-after-last-window.md`): on a Mac the app stays when its last window is closed (the menu bar and the Dock's icon remain; the Dock's icon brings
//! the start window back; ⌘Q ends it); on Windows and Linux it ends with its last window as it always did. T1, T2, T3, T4, T5, T8 and the rule T10 (the real machine's T6, T7 are by hand).
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0150_t1_a_document_window_closed_last", t1_document_window),
        ("shell::k0150_t2_the_start_window_closed_last", t2_start_window),
        ("shell::k0150_t3_the_dock_icon_brings_a_window_back", t3_reopen),
        ("shell::k0150_t4_the_menu_bar_works_with_no_window", t4_menu_bar_without_a_window),
        ("shell::k0150_t5_command_q_ends_it_with_or_without_a_window", t5_quit),
        ("shell::k0150_t8_other_systems_end_with_the_last_window", t8_other_systems),
    ]
}

/// Whether this build is a Mac's.
fn on_a_mac() -> bool {
    cfg!(target_os = "macos")
}

/// T1: a document window closed with nothing to save: on a Mac the app is not asked to end; elsewhere it is.
fn t1_document_window() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.quit_with_last_window();
    assert!(!s.quit_requested());
    s.key("cmd-w");
    assert_eq!(s.window_count(), 0, "the window is closed");
    assert_eq!(s.quit_requested(), !on_a_mac(), "the app ends with its last window except on a Mac");
}

/// T2: the start window alone, closed.
fn t2_start_window() {
    let mut s = Scenario::start_view();
    s.quit_with_last_window();
    s.key("cmd-w");
    assert_eq!(s.window_count(), 0);
    assert_eq!(s.quit_requested(), !on_a_mac());
}

/// T3: the Dock's icon pressed (the app's `reopen`): with no window a start window is made; with one it is not made again (it comes forward).
fn t3_reopen() {
    let mut s = Scenario::start_view();
    s.quit_with_last_window();
    s.key("cmd-w");
    assert_eq!(s.window_count(), 0);
    s.with_app(|cx| crate::shell::app::reopen(cx));
    s.wait(200);
    assert_eq!(s.window_count(), 1, "no window: the start window comes");
    s.with_app(|cx| crate::shell::app::reopen(cx));
    s.wait(200);
    assert_eq!(s.window_count(), 1, "a window is there: no new window");
}

/// T4 (a Mac): with no window the menu bar's commands that need none are available (new document, workbook, presentation, drawing; open; the start window), and one that needs a document is
/// not (save, print).
#[cfg(target_os = "macos")]
fn t4_menu_bar_without_a_window() {
    use crate::shell::actions::{Open, OpenStartWindow, Save, SaveAs, StartNewDocument, StartNewDrawing, StartNewPresentation, StartNewWorkbook};
    let mut s = Scenario::start_view();
    s.quit_with_last_window();
    s.key("cmd-w");
    assert_eq!(s.window_count(), 0);
    let (new_ones, document_ones) = s.with_app(|cx| {
        let new_ones = [
            cx.is_action_available(&StartNewDocument),
            cx.is_action_available(&StartNewWorkbook),
            cx.is_action_available(&StartNewPresentation),
            cx.is_action_available(&StartNewDrawing),
            cx.is_action_available(&Open),
            cx.is_action_available(&OpenStartWindow),
        ];
        let document_ones = [cx.is_action_available(&Save), cx.is_action_available(&SaveAs), cx.is_action_available(&crate::shell::actions::Print)];
        (new_ones, document_ones)
    });
    assert_eq!(new_ones, [true; 6], "new document, workbook, presentation, drawing, open, start window");
    assert_eq!(document_ones, [false; 3], "save, save as and print need a document");
    // A new document from the menu bar makes its window.
    s.with_app(|cx| cx.dispatch_action(&StartNewDocument));
    s.wait(300);
    assert_eq!(s.window_count(), 1, "File > New document made a window");
}

#[cfg(not(target_os = "macos"))]
fn t4_menu_bar_without_a_window() {
    // The menu bar with no window is a Mac's: elsewhere the app is gone with its last window (T8).
}

/// T5: ibisOffice > 終了 (⌘Q) ends the app with a window open and with none; with a window that has unsaved work it asks first.
fn t5_quit() {
    // With a window.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.quit_with_last_window();
    s.with_app(crate::shell::app::quit_asking_to_save);
    s.settle();
    assert!(s.quit_requested(), "⌘Q with a clean window ends the app");
    drop(s);
    // With none: the Dock's 終了, or ⌘Q in the menu bar of a Mac's app that has no window.
    let mut s = Scenario::start_view();
    s.quit_with_last_window();
    s.key("cmd-w");
    assert_eq!(s.window_count(), 0);
    s.quit_with_last_window(); // (the flag cleared: a Windows or Linux build ended with the window)
    s.with_app(crate::shell::app::quit_asking_to_save);
    s.wait(100);
    assert!(s.quit_requested(), "⌘Q with no window ends the app");
}

/// T8: on Windows and Linux the app ends with its last window (and `last_window_closed_ends_the_app` says so).
fn t8_other_systems() {
    assert_eq!(crate::shell::app::last_window_closed_ends_the_app(), !on_a_mac());
    if on_a_mac() {
        return;
    }
    let mut s = Scenario::start_view();
    s.quit_with_last_window();
    s.key("cmd-w");
    assert!(s.quit_requested(), "the last window closed ends the app");
}
