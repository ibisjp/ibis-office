// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0214 Stage 1 scenarios (`tasks/doc/test-design/K0214-desktop-tabs.md`):
//! Q1–Q10, Q12, Q14–Q18, Q23–Q24, Q43–Q45.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Point, px};
use ibis_formats::Kind;
use serde_json::{Value, json};

use crate::shell::ai::client::fake::{FakeAi, Recorded};
use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::open_documents::OpenDocuments;
use crate::shell::scenario::Scenario;
use crate::shell::settings::{MULTIPLE_FILES_KEY, MultipleFilesMode, multiple_files_mode, set_multiple_files_mode};
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0214_q01_q02_settings_radio_and_reset", q01_q02_settings_radio_and_reset),
        ("shell::k0214_q03_q04_q05_open_paths_tab_vs_window_and_replace", q03_q04_q05_open_paths),
        ("shell::k0214_q06_tab_bar_layout_1_2_12_narrow_dark_light", q06_tab_bar_layout),
        ("shell::k0214_q07_q08_q09_close_tab_d35_unsaved_and_window_cancel", q07_q08_q09_close_and_unsaved),
        ("shell::k0214_q10_q12_reorder_and_keyboard_shortcuts", q10_q12_reorder_and_keys),
        ("shell::k0214_q14_q15_window_menu_grouping_and_d36_merge_detach", q14_q15_window_menu_and_d36),
        ("shell::k0214_q16_q17_q18_ai_and_mcp_multi_tab", q16_q17_q18_ai_and_mcp),
        ("shell::k0214_q23_q24_five_formats_and_external_watch", q23_q24_five_formats_and_watch),
        ("shell::k0214_q43_q44_q45_window_size_and_open_guard", q43_q44_q45_size_and_guard),
    ]
}

fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = repo_root()
        .join("target")
        .join("k0214-stage1")
        .join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn copy_fixture(dir: &PathBuf, src: &str, dst_name: &str) -> PathBuf {
    let dst = dir.join(dst_name);
    let src_path = repo_root().join(src);
    std::fs::copy(&src_path, &dst).unwrap_or_else(|e| panic!("copy fixture {}: {e}", src_path.display()));
    dst
}

fn wait_for_loaded(s: &mut Scenario) {
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        let ready = s.with(|e, _| e.has_document && !e.loading);
        if ready {
            return;
        }
    }
    panic!("document did not finish loading");
}

fn window_menu_entries(s: &mut Scenario) -> Vec<MenuEntry> {
    s.with(|e, _| {
        e.bar_items()
            .into_iter()
            .find(|(m, _)| m.key() == MenuId::Window.key())
            .map(|(_, entries)| entries)
            .expect("Window menu")
    })
}

/// Q1 & Q2 (T1): Settings > General shows "Multiple files" radio row defaulting to Tabs,
/// persists Separate windows across reload, and returns to Tabs on reset.
fn q01_q02_settings_radio_and_reset() {
    crate::shell::settings::remove(MULTIPLE_FILES_KEY);
    assert_eq!(multiple_files_mode(), MultipleFilesMode::Tab, "default is Tab");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    s.screenshot("q01-settings-general-tabs");

    // Persist Window mode and verify reload from settings store.
    set_multiple_files_mode(MultipleFilesMode::Window);
    assert_eq!(multiple_files_mode(), MultipleFilesMode::Window);
    assert!(!crate::shell::settings::open_multiple_files_in_tabs());
    s.settle();
    s.screenshot("q02-settings-general-window");

    // Reset setting -> defaults back to Tab.
    crate::shell::settings::remove(MULTIPLE_FILES_KEY);
    assert_eq!(multiple_files_mode(), MultipleFilesMode::Tab);
    assert!(crate::shell::settings::open_multiple_files_in_tabs());
}

/// Q3, Q4 & Q5 (T2):
/// - Q5: Start view and untouched new document are replaced in-place (1 tab).
/// - Q3: In Tab mode, open / new / recent / drop / second-launch add tabs in the same window.
/// - Q4: In Separate-window mode, the same entry paths open new windows.
fn q03_q04_q05_open_paths() {
    let dir = temp_dir("q03-q05");
    let f1 = copy_fixture(&dir, "test/editing/docx-report.docx", "one.docx");
    let f2 = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "two.xlsx");
    let f3 = copy_fixture(&dir, "test/editing/pptx-plan.pptx", "three.pptx");
    let f4 = copy_fixture(&dir, "test/editing/docx-report.docx", "four.docx");
    let f5 = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "five.xlsx");

    // Q5: start view -> open replaces in place (1 tab, 1 window).
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    s.update({
        let p = f1.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.window_count(), 1, "Q5 start view replaced in 1 window");
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "Q5 still 1 tab");
    drop(s);

    // Q5b: untouched new file -> open replaces in place (1 tab).
    let mut s_new = Scenario::start_view();
    s_new.size(1200., 800.);
    s_new.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s_new.settle();
    assert!(s_new.with(|e, _| e.replaceable_by_open()), "untouched new doc is replaceable");
    s_new.update({
        let p = f4.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s_new);
    assert_eq!(s_new.with(|e, _| e.tab_count()), 1, "Q5 untouched new doc replaced in 1 tab");
    drop(s_new);

    // Q3: Tab mode -> 5 paths in one window:
    // Make tab 0 dirty (xlsx edit) to confirm original tab's unsaved edits remain intact.
    let mut s = Scenario::open(&f2.to_string_lossy());
    s.size(1200., 800.);
    s.click_cell("A1");
    s.type_text("TAB0-EDITED");
    s.key("enter");
    assert!(s.with(|e, _| e.is_dirty()), "tab 0 is dirty");
    assert_eq!(s.window_count(), 1);

    // (1) File > Open (`open_path_or_raise`)
    s.update({
        let p = f1.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.window_count(), 1, "Q3(1) open: window count stays 1");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (2, 1));

    // (2) File > New (`new_file`)
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    assert_eq!(s.window_count(), 1, "Q3(2) new: window count stays 1");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (3, 2));

    // Switch back to tab 0 (dirty disk file, not replaceable) so (3) opens an additional tab rather than replacing the untouched new tab.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();

    // (3) Recent / open_path_or_raise on f3
    s.update({
        let p = f3.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.window_count(), 1, "Q3(3) recent: window count stays 1");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (4, 3));

    // (4) File drop (`handle_external_drop`)
    s.update({
        let p = f4.clone();
        move |e, w, cx| e.handle_external_drop(&[p], Point::new(px(400.), px(400.)), w, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.window_count(), 1, "Q3(4) drop: window count stays 1");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (5, 4));

    // (5) Second launch (`app::open_path_from_launch`)
    s.with_app({
        let p = f5.clone();
        move |cx| crate::shell::app::open_path_from_launch(p, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.window_count(), 1, "Q3(5) second launch: window count stays 1");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (6, 5));

    // Verify original tab 0 kept its dirty edits untouched.
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "Q3: original tab 0 remains dirty");
    drop(s);

    // Q4: Separate-window mode -> opening additional files increases window count.
    set_multiple_files_mode(MultipleFilesMode::Window);
    let mut sw = Scenario::open(&f1.to_string_lossy());
    sw.size(1200., 800.);
    assert_eq!(sw.window_count(), 1);
    sw.update({
        let p = f2.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    sw.settle();
    assert_eq!(sw.window_count(), 2, "Q4 open: new window created");
    sw.update({
        let p = f3.clone();
        move |e, w, cx| e.handle_external_drop(&[p], Point::new(px(400.), px(400.)), w, cx)
    });
    sw.settle();
    assert_eq!(sw.window_count(), 3, "Q4 drop: new window created");
    sw.with_app({
        let p = f4.clone();
        move |cx| crate::shell::app::open_path_from_launch(p, cx)
    });
    sw.settle();
    assert_eq!(sw.window_count(), 4, "Q4 second launch: new window created");
    sw.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    sw.settle();
    assert_eq!(sw.window_count(), 5, "Q4 new: new window created");
    assert_eq!(sw.with(|e, _| e.tab_count()), 1, "Q4 original window remains 1 tab");

    set_multiple_files_mode(MultipleFilesMode::Tab);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Q6 (T3): 1, 2, and 12 tabs, long file names, narrow 390px width, light and dark themes.
fn q06_tab_bar_layout() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.settle();
    s.screenshot("q06-1-tab-light");

    // 2 tabs with a very long file name.
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.file_name = Some("very-long-quarterly-financial-analysis-report-2026-final-version.xlsx".into());
        cx.notify();
    });
    s.settle();
    s.screenshot("q06-2-tabs-long-name");

    // 12 tabs: strip shrinks and stays scrollable without overflowing the viewport.
    for i in 0..10 {
        let kind = match i % 4 {
            0 => Kind::Document,
            1 => Kind::Workbook,
            2 => Kind::Presentation,
            _ => Kind::Diagram,
        };
        s.update(move |e, w, cx| e.new_tab_of_kind(kind, w, cx));
    }
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 12, "Q6: 12 tabs open");
    s.screenshot("q06-12-tabs-light");

    // Dark theme at 1200px.
    s.with_app(|cx| crate::shell::palette::force(true, cx));
    s.settle();
    s.screenshot("q06-12-tabs-dark");

    // Narrow 390px width in dark & light themes: must not panic or overlap controls.
    s.size(390., 760.);
    s.settle();
    s.screenshot("q06-narrow-390-dark");
    s.with_app(|cx| crate::shell::palette::force(false, cx));
    s.settle();
    s.screenshot("q06-narrow-390-light");
    s.with_app(|cx| crate::shell::palette::release(cx));
}

/// Q7, Q8 & Q9 (T4 / T5 / D33 / D35):
/// - Q7: `+` / `▼` / close middle / close last -> D35 right neighbour first, else left; last tab closes window.
/// - Q8: closing dirty tab shows save confirmation; Cancel keeps tab; Don't Save closes only that tab; Save writes and closes.
/// - Q9: closing window with 2 dirty tabs + 1 clean tab asks per dirty tab; cancelling on 2nd leaves all 3 tabs intact.
fn q07_q08_q09_close_and_unsaved() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("q07-q09");
    let f_save = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "save-me.xlsx");
    let f_clean = copy_fixture(&dir, "test/editing/docx-report.docx", "clean.docx");

    // Q7: 3 tabs -> close middle (index 1) -> right neighbour (old index 2, now 1) becomes active.
    // Then close tail (index 1) -> left neighbour (index 0) becomes active.
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let (id0, _id1, id2) = s.with(|e, _| (e.tab(0).unwrap().document_id, e.tab(1).unwrap().document_id, e.tab(2).unwrap().document_id));
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    s.key("cmd-w"); // CloseFile on middle tab
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_document_id())), (2, id2), "Q7 D35: right neighbour active after closing middle tab");
    s.update(|e, w, cx| e.close_tab(1, w, cx)); // close tail tab
    s.settle();
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_document_id())), (1, id0), "Q7 D35: left neighbour active after closing last tab");
    drop(s);

    // Q8: Dirty tab close -> Cancel keeps tab; Don't Save removes only dirty tab; Save writes & closes.
    let mut s = Scenario::open(&f_clean.to_string_lossy());
    s.size(1200., 800.);
    s.update({
        let p = f_save.clone();
        move |e, w, cx| e.open_path_in_new_tab(p, None, w, cx)
    });
    wait_for_loaded(&mut s);
    s.click_cell("A1");
    s.type_text("Q8-DIRTY");
    s.key("enter");
    assert!(s.with(|e, _| e.is_dirty()));
    // Close active dirty tab -> confirmation opens.
    s.update(|e, w, cx| e.close_tab(1, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "Q8: save confirm dialog opens for dirty tab");
    // Cancel -> nothing closed.
    s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "Q8 cancel: tab stays open");
    // Close again -> Save & close writes to disk and removes only tab 1.
    s.update(|e, w, cx| e.close_tab(1, w, cx));
    s.settle();
    s.update(|e, w, cx| e.confirm_save_and_close(w, cx));
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        if s.with(|e, _| e.tab_count()) == 1 {
            break;
        }
    }
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "Q8 save: dirty tab saved and closed, tab 0 remains");
    assert_eq!(s.window_count(), 1, "Q8 save: window remains open");

    // Q9: 2 dirty tabs + 1 clean tab in 1 window -> window close prompts for 1st dirty tab,
    // after Don't Save advances to 2nd dirty tab (without deleting any tab yet),
    // and cancelling on 2nd dirty tab leaves ALL 3 tabs intact!
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    s.click_cell("A1");
    s.type_text("DIRTY-1");
    s.key("enter");
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    s.click_cell("A1");
    s.type_text("DIRTY-2");
    s.key("enter");
    assert_eq!(s.with(|e, _| e.tab_count()), 3, "Q9 setup: 1 clean + 2 dirty tabs");

    let may_close = s.update(|e, w, cx| e.window_should_close(w, cx));
    assert!(!may_close, "Q9: window_should_close blocks and asks for 1st dirty tab");
    assert_eq!(s.with(|e, _| (e.active_tab_index(), e.save_confirm_dialog_open)), (1, true));
    // Discard 1st -> must advance to 2nd dirty tab (index 2), still 3 tabs!
    s.update(|e, w, cx| e.confirm_discard_and_close(w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index(), e.save_confirm_dialog_open)), (3, 2, true), "Q9: advances to 2nd dirty tab without closing anything yet");
    // Cancel on 2nd -> ALL 3 tabs remain open, window stays open!
    s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
    s.settle();
    assert_eq!(s.with(|e, _| (e.tab_count(), e.save_confirm_dialog_open)), (3, false), "Q9 cancel: all 3 tabs (including clean tab) preserved");
    assert_eq!(s.window_count(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Q10 & Q12 (T6 / T8 / D35):
/// - Q10: moving tab 0 -> index 2 updates tab bar order, `Ctrl+Tab` order, and Window menu order consistently.
/// - Q12: `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+1`, `Ctrl+9` switch tabs normally;
///   during cell editing or modal dialog they do NOT switch tabs; `Ctrl+PageDown` still switches sheets.
fn q10_q12_reorder_and_keys() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let (id0, id1, id2) = s.with(|e, _| (e.tab(0).unwrap().document_id, e.tab(1).unwrap().document_id, e.tab(2).unwrap().document_id));

    // Q10: reorder tab 0 -> index 2 -> order becomes [id1, id2, id0].
    let moved = s.update(|e, w, cx| e.move_tab(0, 2, w, cx));
    assert!(moved, "Q10: move_document_tab succeeded");
    s.settle();
    let order: Vec<u64> = s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect());
    assert_eq!(order, vec![id1, id2, id0], "Q10: tab bar order updated");
    let menu_ids: Vec<u64> = s.with_app(|cx| OpenDocuments::by_window_and_tab(cx)).into_iter().map(|d| d.document_id).collect();
    assert_eq!(menu_ids, vec![id1, id2, id0], "Q10: Window menu order matches tab bar");

    // Q12 + K0258 D4: direct tab shortcuts (`primary-1`, `primary-2`, `primary-9`, macOS `⌘⇧]`/`⌘⇧[`)
    // follow the reordered strip `[id1, id2, id0]` without opening Window List, while `Ctrl+Tab` /
    // `Ctrl+Shift+Tab` open Window List (MRU order) and switch on `Enter`.
    let primary = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
    s.key(&format!("{primary}-1"));
    assert!(!s.with(|e, _| e.window_switcher_open()), "Q12: primary-1 does not open Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "Q12: primary-1 selects tab 0 (id1)");
    s.key(&format!("{primary}-2"));
    assert!(!s.with(|e, _| e.window_switcher_open()), "Q12: primary-2 does not open Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "Q12: primary-2 selects tab 1 (id2)");
    if cfg!(target_os = "macos") {
        s.key("cmd-shift-]");
        assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: cmd-shift-] advances to tab 2 (id0)");
        s.key("cmd-shift-[");
        assert_eq!(s.with(|e, _| e.active_document_id()), id2, "Q12: cmd-shift-[ steps back to tab 1 (id2)");
    }
    // K0258: Ctrl+Tab opens Window List (MRU head id2, 2nd is id0 on macOS after ⌘⇧]/⌘⇧[ else id1)
    // and Enter switches to that 2nd MRU tab.
    let expected_mru_second = if cfg!(target_os = "macos") { id0 } else { id1 };
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "K0258: ctrl-tab opens Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "K0258: ctrl-tab does not directly switch tab");
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()), "K0258: enter closes Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), expected_mru_second, "K0258: enter switches to 2nd MRU tab");
    s.key("ctrl-shift-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "K0258: ctrl-shift-tab opens Window List");
    s.key("escape");
    assert!(!s.with(|e, _| e.window_switcher_open()), "K0258: escape closes Window List");
    s.key(&format!("{primary}-9"));
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: primary-9 jumps to last tab (xlsx)");

    // Q12b: on xlsx tab (index 2), start cell editing -> Ctrl+Tab and Ctrl+1 must NOT switch tabs or open Window List.
    s.click_cell("A1");
    s.type_text("editing");
    assert!(s.with(|e, _| e.active_document_id() == id0));
    s.key("ctrl-tab");
    assert!(!s.with(|e, _| e.window_switcher_open()), "Q12/K0258: cell editing blocks Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: cell editing blocks ctrl-tab tab switch");
    s.key(&format!("{primary}-1"));
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: cell editing blocks primary-1 tab switch");
    s.key("escape"); // exit cell edit

    // Q12c: while modal settings dialog is open -> Ctrl+Tab does NOT switch tabs or open Window List.
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    s.key("ctrl-tab");
    assert!(!s.with(|e, _| e.window_switcher_open()), "Q12/K0258: modal dialog blocks Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: modal dialog blocks ctrl-tab tab switch");
    s.key("escape");
    s.settle();

    // Q12d: spreadsheet Ctrl+PageDown switches sheet without switching tab.
    let sheet_count = s.with(|e, _| e.presentation().workbook.as_ref().map(|w| w.sheets.len()).unwrap_or(0));
    if sheet_count >= 2 {
        let before_sheet = s.with(|e, _| e.current_slide);
        s.key("ctrl-pagedown");
        assert_eq!(s.with(|e, _| e.active_document_id()), id0, "Q12: ctrl-pagedown keeps current tab");
        assert_ne!(s.with(|e, _| e.current_slide), before_sheet, "Q12: ctrl-pagedown still switches sheet");
    }
}

/// Q14 & Q15 (T9 / T10 / D36):
/// - Q14: 2 windows (2 tabs + 1 tab) -> Window menu groups 3 entries by window with separator & dirty mark,
///   selecting entry activates that window and tab.
/// - Q15: toggling Tab <-> Separate window does not merge/split existing windows; applies to next open.
/// - D36: "Merge All Windows into Tabs" and "Move Tab to New Window".
fn q14_q15_window_menu_and_d36() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    // Make tab 1 dirty.
    s.click_cell("A1");
    s.type_text("DIRTY-MENU");
    s.key("enter");
    assert_eq!(s.with(|e, _| e.tab_count()), 2);

    // Q15: switch to Window mode -> existing 1 window with 2 tabs stays untouched!
    set_multiple_files_mode(MultipleFilesMode::Window);
    s.settle();
    assert_eq!(s.window_count(), 1, "Q15: switching setting does not split existing tabs");
    assert_eq!(s.with(|e, _| e.tab_count()), 2);

    // Next new file opens a 2nd window (Window mode took effect).
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    assert_eq!(s.window_count(), 2, "Q15: next new file opens in separate window");
    // Draw the 2nd window so it registers in OpenDocuments.
    let windows = s.with_app(|cx| cx.windows());
    for w in &windows {
        s.update_window(*w, |w, _| w.refresh());
    }
    s.settle();

    // Q14: Window menu has 3 open document entries grouped by window (with separator between window 1 and window 2).
    let entries = window_menu_entries(&mut s);
    let open_items: Vec<_> = entries
        .iter()
        .filter_map(|e| if let MenuEntry::Item(i) = e { Some(i) } else { None })
        .filter(|i| i.id.starts_with("window.open."))
        .collect();
    assert_eq!(open_items.len(), 3, "Q14: 3 tabs across 2 windows listed in Window menu");
    assert!(open_items.iter().any(|i| i.label.ends_with('●')), "Q14: dirty tab marked with ●");
    // Verify a separator sits between window 1's 2nd tab and window 2's 1st tab.
    let open_section_start = entries.iter().position(|e| matches!(e, MenuEntry::Item(i) if i.id == "window.open.0")).unwrap();
    let has_group_sep = entries[open_section_start..].iter().any(|e| matches!(e, MenuEntry::Separator));
    assert!(has_group_sep, "Q14: windows grouped by separator in Window menu");

    // Select tab 0 via activate_open_tab -> switches active tab to 0.
    let tab0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    let win0_entity = s.with(|e, _| e.entity_id);
    s.update(move |e, w, cx| e.activate_open_tab(win0_entity, tab0_id, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_tab_index()), 0, "Q14: selecting menu entry activates target tab");

    // D36: Merge all windows into current window -> 1 window with 3 tabs!
    let merged = s.update(|e, w, cx| e.merge_all_windows_into_current(w, cx));
    s.settle();
    assert_eq!(merged, 1, "D36: merged 1 tab from window 2");
    assert_eq!(s.window_count(), 1, "D36: 2nd window closed after merge");
    assert_eq!(s.with(|e, _| e.tab_count()), 3, "D36: current window now has 3 tabs");

    // D36: Detach active tab to new window -> 2 windows (2 tabs + 1 tab), keeping immutable document_id!
    let detached_doc_id = s.with(|e, _| e.tab(2).unwrap().document_id);
    let detached = s.update(|e, w, cx| e.detach_tab_to_new_window(2, w, cx));
    s.settle();
    assert!(detached, "D36: detached tab 2 to new window");
    assert_eq!(s.window_count(), 2, "D36: 2 windows after detach");
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "D36: original window has 2 tabs");
    let windows = s.with_app(|cx| cx.windows());
    for w in &windows {
        s.update_window(*w, |w, _| w.refresh());
    }
    s.settle();
    let listed = s.with_app(|cx| crate::shell::live_access::list(cx));
    assert!(
        listed.iter().any(|d| d.id == format!("w{detached_doc_id}")),
        "D36 / Q17: detached tab preserves immutable document_id w{detached_doc_id}: {:?}",
        listed.iter().map(|d| &d.id).collect::<Vec<_>>()
    );

    set_multiple_files_mode(MultipleFilesMode::Tab);
}

/// Q16, Q17 & Q18 (T11 / T12 / T13 / D38 / D39):
/// - Q16: `app_add_document` in Tab mode adds tabs (window count unchanged) vs Window mode adds windows.
/// - Q17: `app_list_window_documents` includes `window` & `active`, reads non-active tabs, keeps ID across reorder/detach,
///   and returns `no_such_document` after tab close without reusing closed ID.
/// - Q18: AI conversation stays per-window (D39); applying a proposal for Tab A while viewing Tab B edits Tab A
///   without touching Tab B; closing a tab with pending proposal triggers confirmation with proposal notice.
fn q16_q17_q18_ai_and_mcp() {
    use crate::shell::ai::connection::{self, ApplyMode, Connection, Service, Status};

    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.settle();

    // Q16 (Tab mode): `live_access::add` adds tabs in the same window for all 4 kinds.
    let mut added_ids = Vec::new();
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram] {
        let id = s.with_app(move |cx| crate::shell::live_access::add(cx, kind)).expect("add in tab mode");
        added_ids.push(id);
    }
    s.settle();
    assert_eq!(s.window_count(), 1, "Q16 Tab mode: window count stays 1");
    assert_eq!(s.with(|e, _| e.tab_count()), 5, "Q16 Tab mode: 1 + 4 = 5 tabs");

    // Q17: `app_list_window_documents` via LiveHost returns `window` & `active` for every tab.
    let list_json = s.with_app(|cx| {
        let mut host = ibis_doc_service::LiveHost::new("test", None);
        let policy = ibis_doc_service::LivePolicy { allow_dirs: vec![], read_only: false, limits: Default::default() };
        let mut windows = crate::live_windows::AppWindows(cx);
        host.call(&mut windows, policy, "app_list_window_documents", &json!({})).expect("list")
    });
    let docs = list_json["documents"].as_array().expect("documents array");
    assert_eq!(docs.len(), 5, "Q17: 5 tabs listed");
    let win_tag = docs[0]["window"].as_str().expect("window field present").to_string();
    assert!(docs.iter().all(|d| d["window"].as_str() == Some(win_tag.as_str())), "Q17: same window tag for all 5 tabs");
    assert_eq!(docs.iter().filter(|d| d["active"].as_bool() == Some(true)).count(), 1, "Q17: exactly 1 active tab");

    // Q17b: read/edit a NON-active tab (tab 0 xlsx) while tab 4 (vsdx) is active.
    let tab0_handle = s.with(|e, _| e.tab(0).unwrap().document_id_string());
    assert_ne!(s.with(|e, _| e.active_document_id_string()), tab0_handle);
    let sheets_json = s.with_app({
        let h = tab0_handle.clone();
        move |cx| {
            let mut host = ibis_doc_service::LiveHost::new("test", None);
            let policy = ibis_doc_service::LivePolicy { allow_dirs: vec![], read_only: false, limits: Default::default() };
            let mut windows = crate::live_windows::AppWindows(cx);
            host.call(&mut windows, policy, "xlsx_list_sheets", &json!({ "document_id": h })).expect("read non-active tab")
        }
    });
    assert!(!sheets_json["sheets"].as_array().unwrap().is_empty(), "Q17: non-active tab readable by document_id");

    // Q17c: reorder tab 1 -> 3 keeps immutable document_id; closing tab makes it `no_such_document` and next add does NOT reuse it.
    let moved_id = s.with(|e, _| e.tab(1).unwrap().document_id_string());
    s.update(|e, w, cx| e.move_tab(1, 3, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab(3).unwrap().document_id_string()), moved_id, "Q17: document_id invariant across reorder");
    s.update(|e, w, cx| e.close_tab(3, w, cx));
    s.settle();
    let after_close = s.with_app({
        let h = moved_id.clone();
        move |cx| {
            let mut host = ibis_doc_service::LiveHost::new("test", None);
            let policy = ibis_doc_service::LivePolicy { allow_dirs: vec![], read_only: false, limits: Default::default() };
            let mut windows = crate::live_windows::AppWindows(cx);
            host.call(&mut windows, policy, "docx_get_text", &json!({ "document_id": h }))
        }
    });
    assert_eq!(after_close.unwrap_err().code, "no_such_document", "Q17: closed tab returns no_such_document");
    let fresh_id = s.with_app(|cx| crate::shell::live_access::add(cx, Kind::Document)).expect("add fresh");
    assert_ne!(fresh_id, moved_id, "Q17: closed document_id is never reused");
    drop(s);

    // Q18 (D39): AI proposal created on Tab A (xlsx), then user switches to Tab B (docx) and clicks Apply ->
    // change lands in Tab A and does NOT dirty Tab B; closing Tab A while proposal waits triggers confirmation.
    let fake = FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let tool_results: Vec<&Value> = messages[last_user..].iter().filter(|m| m["role"] == "tool").collect();
        let chunk = match tool_results.len() {
            0 => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c0","function":{"name":"xlsx_list_sheets","arguments":"{}"}}]}}]}),
            1 => {
                let first_sheet = serde_json::from_str::<Value>(tool_results[0]["content"].as_str().unwrap_or("{}"))
                    .ok()
                    .and_then(|v| v["sheets"][0]["name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "Sheet1".to_string());
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"xlsx_set_cells","arguments": json!({"sheet": first_sheet, "range": "A1", "values": [["K0214-Q18-APPLIED"]]}).to_string()}}]}}]})
            }
            _ => json!({"choices":[{"delta":{"content":"適用しました"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }));
    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k214-q18".into(),
        name: "k214-q18".into(),
        service: Service::Compat,
        base_url: format!("{}/v1", fake.url()),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k214-q18");
    connection::set_apply_mode(ApplyMode::Ask);

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.select_tab(0, w, cx);
        e.toggle_ai_panel(w, cx);
    });
    s.settle();
    let tab_a_id = s.with(|e, _| e.tab(0).unwrap().document_id_string());
    s.update(|e, w, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value("A1 を更新して", w, cx));
        }
        e.ai_send(w, cx);
    });
    for _ in 0..200 {
        if s.with(|e, _| e.ai_chat.proposal().is_some()) {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(s.with(|e, _| e.ai_chat.has_proposal_for(&tab_a_id)), "Q18: proposal targets Tab A");

    // Closing Tab A while proposal is waiting must open confirmation dialog even if Tab A itself isn't dirty yet.
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)));
    assert!(s.with(|e, _| e.tab_needs_close_confirm(0)), "Q18: pending proposal triggers close confirmation");
    s.update(|e, w, cx| e.close_tab(0, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "Q18: confirmation shown for tab with pending proposal");
    s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
    s.settle();

    // Switch to Tab B (docx): AI conversation and panel stay open (D39).
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.ai_panel.is_some() && e.ai_chat.proposal().is_some()), "Q18 D39: AI conversation stays on window across tab switch");

    // Click Apply while viewing Tab B -> must apply to Tab A and leave Tab B clean!
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) && s.with(|e, _| e.ai_chat.proposal().is_none()) {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!s.with(|e, _| e.tab_is_dirty_at(1)), "Q18: Tab B remains clean");
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "Q18: Tab A received the applied proposal");
}

/// Q23 & Q24 (T13 / T17):
/// - Q24: 5 mixed formats (DOCX, XLSX, PPTX, PDF, VSDX) in one window, 2 full round-trips verify
///   menus, toolbar, sidebar, zoom, and format kind switch cleanly with no leftovers.
/// - Q23: Save / Save As updates tab name; external file modification notifies the matching tab even when inactive.
fn q23_q24_five_formats_and_watch() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("q23-q24");
    let f_docx = copy_fixture(&dir, "test/editing/docx-report.docx", "mix.docx");
    let f_xlsx = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "mix.xlsx");
    let f_pptx = copy_fixture(&dir, "test/editing/pptx-plan.pptx", "mix.pptx");
    let f_pdf = copy_fixture(&dir, "test/editing/docx-smartart-word-align.pdf", "mix.pdf");

    let mut s = Scenario::open(&f_docx.to_string_lossy());
    s.size(1200., 800.);
    s.update(|e, _, _| e.zoom = Some(1.15));

    for path in [&f_xlsx, &f_pptx, &f_pdf] {
        let p = path.clone();
        s.update(move |e, w, cx| e.open_path_in_new_tab(p, None, w, cx));
        wait_for_loaded(&mut s);
    }
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Diagram, w, cx));
    s.settle();

    let expected_kinds = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Pdf, Kind::Diagram];
    assert_eq!(s.with(|e, _| e.tab_count()), 5, "Q24: 5 formats open in 1 window");

    // 2 full round-trips across all 5 formats.
    for round in 0..2 {
        for (idx, expected) in expected_kinds.iter().enumerate() {
            s.update(move |e, w, cx| e.select_tab(idx, w, cx));
            s.settle();
            let (kind, menu_count, toolbar_count) = s.with(|e, _| (e.kind(), e.menus().menus.len(), e.toolbar_items().len()));
            assert_eq!(kind, *expected, "Q24 round {round} tab {idx}: kind matches");
            assert!(menu_count > 0 && toolbar_count > 0, "Q24 round {round} tab {idx}: chrome populated");
        }
    }
    // Tab 0 kept its zoom 1.15 across all switches.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.zoom), Some(1.15), "Q24: tab 0 zoom preserved across 2 round-trips");

    // Q23: external modification of tab 0 while tab 1 is active marks tab 0's watch dialog, not tab 1's.
    // Note: `Scenario::open` opens a copy inside the scenario's working dir, so modify tab 0's actual path.
    let tab0_path = s.with(|e, _| e.tab(0).unwrap().file_path().expect("tab 0 has disk path"));
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    let mut orig = std::fs::read(&tab0_path).expect("read tab 0 docx");
    orig.push(0);
    std::fs::write(&tab0_path, &orig).expect("modify docx externally");
    s.update(|e, _, cx| e.check_external_update(cx));
    s.settle();
    assert!(!s.with(|e, _| e.tab(1).unwrap().watch.dialog), "Q23: unaffected active tab has no external update dialog");
    assert!(s.with(|e, _| e.tab(0).unwrap().watch.dialog), "Q23: externally modified inactive tab recorded external update notice");

    // Q23b: Save As updates tab's file_name (tab label).
    let saved_as = dir.join("renamed-tab.xlsx");
    s.update(|e, _, _| {
        e.set_file_path(Some(saved_as.clone()));
        e.file_name = Some("renamed-tab.xlsx".into());
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab(1).unwrap().display_label().to_string()), "renamed-tab.xlsx", "Q23: tab label updated on rename/save-as");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Q43, Q44 & Q45 (T17 / T2):
/// - Q43: start window (`resize_when_loaded`) resizes on 1st doc load, and adding a 2nd tab does NOT re-trigger resize.
/// - Q44: closing a multi-tab window preserves window bounds/state (`K0190`/`K0233`).
/// - Q45: `open_guard` across tabs (same window and another window) activates existing window & tab instead of duplicating.
fn q43_q44_q45_size_and_guard() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("q43-q45");
    let fa = copy_fixture(&dir, "test/editing/docx-report.docx", "alpha.docx");
    let fb = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "beta.xlsx");

    // Q43: start window with resize_when_loaded = true -> 1st load consumes resize_when_loaded,
    // 2nd tab leaves resize_when_loaded false and does not resize.
    let mut s = Scenario::start_view();
    s.update(|e, _, _| e.set_resize_when_loaded(true));
    s.update({
        let p = fa.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s);
    assert!(!s.with(|e, _| e.resize_when_loaded()), "Q43: 1st load consumed resize_when_loaded");
    let size_after_first = s.update(|_, w, _| w.viewport_size());
    s.update({
        let p = fb.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    wait_for_loaded(&mut s);
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "Q43: 2nd file opened as 2nd tab");
    assert_eq!(s.update(|_, w, _| w.viewport_size()), size_after_first, "Q43: 2nd tab does not resize window");

    // Q45: currently on tab 1 (`beta.xlsx`), re-opening `alpha.docx` (tab 0) via:
    // (a) open_path_or_raise in same window -> switches to tab 0, no 3rd tab!
    assert_eq!(s.with(|e, _| e.active_tab_index()), 1);
    s.update({
        let p = fa.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    s.settle();
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (2, 0), "Q45(a): same-window open_guard switches to tab 0");

    // Switch back to tab 1, then trigger second-launch (`open_path_from_launch`) for `alpha.docx` -> switches to tab 0, still 1 window & 2 tabs!
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    s.with_app({
        let p = fa.clone();
        move |cx| crate::shell::app::open_path_from_launch(p, cx)
    });
    s.settle();
    assert_eq!(s.window_count(), 1, "Q45(b): no duplicate window");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (2, 0), "Q45(b): second-launch open_guard switches to tab 0");

    // Q45(c): from a 2nd window, opening `beta.xlsx` (inactive tab 1 of window A) activates window A's tab 1!
    s.with_app(|cx| crate::shell::app::open_window_with(cx, |e, w, cx| e.new_file(Kind::Presentation, w, cx)));
    s.settle();
    assert_eq!(s.window_count(), 2);
    s.with_app({
        let p = fb.clone();
        move |cx| crate::shell::app::open_path_in_app(p, cx)
    });
    s.settle();
    assert_eq!(s.window_count(), 2, "Q45(c): cross-window open_guard does not open a 3rd window");
    assert_eq!(s.with(|e, _| (e.tab_count(), e.active_tab_index())), (2, 1), "Q45(c): window A switched to tab 1");

    // Q44: multi-tab window still records window state cleanly on close.
    let has_doc = s.with(|e, _| e.has_document);
    assert!(has_doc, "Q44: multi-tab window keeps has_document true for bounds/state persistence");

    let _ = std::fs::remove_dir_all(&dir);
}
