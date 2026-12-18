// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0258 scenario tests (T01..T11): `Ctrl+Tab` / `Ctrl+Shift+Tab` prioritizes the Window List
//! (`window_switcher`) over direct file-tab stepping on desktop, while preserving direct tab
//! shortcuts (`Ctrl+1..9` / `⌘1..9` / `⌘⇧]` / `⌘⇧[`), spreadsheet sheet stepping, K0169 Tab
//! behavior, and suppression during active editing / modals / slideshows / IME / open menus.

use std::path::PathBuf;

use ibis_doc_model::{Block, Command, ControlInfo, FlowCommand, FlowPos, FlowRunKind};
use ibis_formats::Kind;
use ibis_office_xlsx::scenarios::SheetSteps;

use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::open_documents::OpenDocuments;
use crate::shell::scenario::Scenario;
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0258_t01_t02_multi_tab_mru_open_and_confirm", t01_t02_multi_tab_mru_open_and_confirm),
        ("shell::k0258_t03_multi_window_multi_tab_cross_switch", t03_multi_window_multi_tab_cross_switch),
        ("shell::k0258_t04_single_window_single_tab", t04_single_window_single_tab),
        ("shell::k0258_t05_wrap_navigation_and_dismiss", t05_wrap_navigation_and_dismiss),
        ("shell::k0258_t06_t07_direct_tab_and_sheet_shortcuts_intact", t06_t07_direct_tab_and_sheet_shortcuts_intact),
        ("shell::k0258_t08_k0169_single_and_multiline_coexistence", t08_k0169_single_and_multiline_coexistence),
        ("shell::k0258_t09_suppression_boundaries", t09_suppression_boundaries),
        ("shell::k0258_t10_open_menu_no_interference", t10_open_menu_no_interference),
        ("shell::k0258_t11_five_formats_menu_and_shortcut_parity", t11_five_formats_menu_and_shortcut_parity),
    ]
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = repo_root()
        .join("target")
        .join("k0258-tests")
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
        if s.with(|e, _| e.has_document && !e.loading) {
            return;
        }
    }
    panic!("document did not finish loading");
}

fn mru_doc_ids(s: &mut Scenario) -> Vec<u64> {
    s.with_app(|cx| OpenDocuments::mru(cx)).into_iter().map(|d| d.document_id).collect()
}

fn switcher_doc_ids(s: &mut Scenario) -> Option<Vec<u64>> {
    s.with(|e, _| e.window_switcher.as_ref().map(|w| w.row_doc_ids.clone()))
}

fn open_three_tabs() -> (Scenario, u64, u64, u64) {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let (id0, id1, id2) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });
    // Ensure deterministic MRU order [id2, id1, id0] with id2 active.
    s.update(move |e, w, cx| {
        e.select_tab(0, w, cx);
        e.select_tab(1, w, cx);
        e.select_tab(2, w, cx);
    });
    s.settle();
    assert_eq!(mru_doc_ids(&mut s), vec![id2, id1, id0], "setup MRU order");
    (s, id0, id1, id2)
}

/// T01 (R01) & T02 (R01, R04):
/// - T01: 1 window with 3 tabs (MRU `[id2, id1, id0]`), `Ctrl+Tab` opens Window List without
///   directly stepping tabs, lists `[id2, id1, id0]`, and selects the 2nd row (`id1`).
/// - T02: `Enter` confirms `id1` and updates MRU head; `Ctrl+Shift+Tab` + `Enter` selects and
///   activates the oldest MRU row (`id0`).
fn t01_t02_multi_tab_mru_open_and_confirm() {
    let (mut s, id0, id1, id2) = open_three_tabs();

    // T01: Ctrl+Tab opens window switcher instead of directly switching tab.
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T01: Ctrl+Tab must open Window List on multi-tab window");
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "T01: active tab stays id2 while switcher is open");
    assert_eq!(switcher_doc_ids(&mut s), Some(vec![id2, id1, id0]), "T01: rows match MRU order [id2, id1, id0]");

    // T02(a): Enter confirms 2nd row (id1) and updates MRU head to id1.
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T02(a): Enter closes switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T02(a): Enter switched to 2nd MRU tab (id1)");
    assert_eq!(mru_doc_ids(&mut s), vec![id1, id2, id0], "T02(a): MRU updated to [id1, id2, id0]");

    // T02(b): Ctrl+Shift+Tab selects last (oldest) row (id0), Enter confirms id0.
    s.key("ctrl-shift-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T02(b): Ctrl+Shift+Tab opens Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T02(b): active tab stays id1 until Enter");
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T02(b): Enter closes switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T02(b): Ctrl+Shift+Tab + Enter switched to oldest MRU tab (id0)");
    assert_eq!(mru_doc_ids(&mut s)[0], id0, "T02(b): MRU head updated to id0");
}

/// T03 (R02, R07): 2 windows x 2 tabs (4 open documents). From window A (`a1` active), `Ctrl+Tab`
/// lists all 4 tabs and stepping to window B's inactive tab `b0` + `Enter` activates window B and
/// switches its tab & format chrome to `b0`.
fn t03_multi_window_multi_tab_cross_switch() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    let win_a_entity = s.with(|e, _| e.entity_id);
    let a0 = s.with(|e, _| e.tab(0).unwrap().document_id);
    let a1 = s.with(|e, _| e.tab(1).unwrap().document_id);

    // Open window B (Presentation `b0`), draw it so OpenDocuments registers it, then add a 2nd tab (`b1`, Diagram).
    set_multiple_files_mode(MultipleFilesMode::Window);
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    for w in s.with_app(|cx| cx.windows()) {
        s.update_window(w, |w, _| w.refresh());
    }
    s.settle();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let (win_b_handle, win_b_editor) = s.with_app(|cx| {
        OpenDocuments::mru(cx)
            .into_iter()
            .find(|d| d.id != win_a_entity)
            .map(|d| (d.window, d.editor))
            .expect("window B registered in OpenDocuments")
    });
    let (b0, b1) = s.with_app(|cx| {
        win_b_handle
            .update(cx, |_, w, cx| {
                win_b_editor
                    .update(cx, |e, cx| {
                        let b0 = e.tab(0).unwrap().document_id;
                        e.new_tab_of_kind(Kind::Diagram, w, cx);
                        let b1 = e.tab(1).unwrap().document_id;
                        (b0, b1)
                    })
                    .expect("update window B editor")
            })
            .expect("add tab to window B")
    });
    for w in s.with_app(|cx| cx.windows()) {
        s.update_window(w, |w, _| w.refresh());
    }
    s.settle();

    // Activate window A's tab a1 so window A is focused and active; set deterministic MRU [a1, a0, b1, b0].
    s.with_app(|cx| {
        for doc_id in [b0, b1, a0, a1] {
            OpenDocuments::activate_document(cx, doc_id);
        }
    });
    s.update(|e, w, cx| {
        e.select_tab(1, w, cx);
        w.activate_window();
    });
    s.settle();

    // Open switcher from window A: all 4 tabs must appear, with b0 at the last row (index 3).
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T03: Ctrl+Tab opens Window List across 2 windows");
    let rows = switcher_doc_ids(&mut s).expect("switcher open");
    assert_eq!(rows.len(), 4, "T03: all 4 tabs across both windows listed ({rows:?})");
    assert!(rows.contains(&a0) && rows.contains(&a1) && rows.contains(&b0) && rows.contains(&b1));

    // Step with Down until the row for b0 (currently at index 1 after open) and press Enter.
    let target_idx = rows.iter().position(|&id| id == b0).expect("b0 in rows");
    let steps = (target_idx + rows.len() - 1) % rows.len();
    for _ in 0..steps {
        s.key("down");
    }
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T03: Enter closed switcher");
    assert_eq!(mru_doc_ids(&mut s)[0], b0, "T03: b0 became MRU head");
    let (win_b_active, win_b_kind) = s.with_app(|cx| {
        win_b_editor
            .read_with(cx, |e, _| (e.active_document_id(), e.kind()))
            .expect("read window B editor")
    });
    assert_eq!(win_b_active, b0, "T03: window B switched active tab to b0");
    assert_eq!(win_b_kind, Kind::Presentation, "T03: window B chrome updated to Presentation");
}

/// T04 (R03): 1 window with 1 tab -> `Ctrl+Tab` opens switcher, `Enter` and `Esc` both close safely
/// while keeping the single tab intact.
fn t04_single_window_single_tab() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let id0 = s.with(|e, _| e.active_document_id());

    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T04: single tab opens Window List");
    assert_eq!(switcher_doc_ids(&mut s), Some(vec![id0]));
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T04: Enter closes safely");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0);

    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T04: opens again");
    s.key("escape");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T04: Esc closes safely");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0);
}

/// T05 (R04): While Window List is open on a 3-tab window:
/// (a) `Ctrl+Tab` / `Tab` / `↓` step forward and wrap past the end without reopening;
///     `Ctrl+Shift+Tab` / `Shift+Tab` / `↑` step backward and wrap past the start.
/// (b) `Esc` and outside mouse click close the switcher without changing active tab or MRU,
///     and restore editor focus.
fn t05_wrap_navigation_and_dismiss() {
    let (mut s, id0, id1, _id2) = open_three_tabs();
    // MRU is [id2, id1, id0].

    // (a1) Ctrl+Tab opens on index 1 (id1); Ctrl+Tab -> index 2 (id0); Ctrl+Tab -> wraps to index 0 (id2);
    // Tab -> index 1 (id1); Down -> index 2 (id0); Enter -> activates id0.
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()));
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T05: repeated Ctrl+Tab stays open");
    s.key("ctrl-tab");
    s.key("tab");
    s.key("down");
    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()));
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T05(a): forward wrap via Ctrl+Tab/Tab/Down landed on id0");

    // Reset MRU to [id2, id1, id0].
    s.update(|e, w, cx| {
        e.select_tab(0, w, cx);
        e.select_tab(1, w, cx);
        e.select_tab(2, w, cx);
    });
    s.settle();

    // (a2) Ctrl+Tab opens on index 1 (id1); Ctrl+Shift+Tab -> index 0 (id2); Shift+Tab -> wraps to index 2 (id0);
    // Up -> index 1 (id1); Enter -> activates id1.
    s.key("ctrl-tab");
    s.key("ctrl-shift-tab");
    s.key("shift-tab");
    s.key("up");
    s.key("enter");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T05(a): backward wrap via Ctrl+Shift+Tab/Shift+Tab/Up landed on id1");

    // (b1) Esc dismisses without changing tab or MRU and restores editor focus.
    let before_mru = mru_doc_ids(&mut s);
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()));
    s.key("escape");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T05(b): Esc closes switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T05(b): Esc keeps active tab");
    assert_eq!(mru_doc_ids(&mut s), before_mru, "T05(b): Esc keeps MRU");
    assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "T05(b): Esc restores editor focus");

    // (b2) Outside click dismisses without changing tab or MRU and restores editor focus.
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()));
    s.click((30.0, 700.0));
    s.settle();
    assert!(!s.with(|e, _| e.window_switcher_open()), "T05(b): outside click closes switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T05(b): outside click keeps active tab");
    assert_eq!(mru_doc_ids(&mut s), before_mru, "T05(b): outside click keeps MRU");
    assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "T05(b): outside click restores editor focus");
}

/// T06 (R05) & T07 (R05):
/// - T06: Direct tab shortcuts (`Ctrl+1..9` / Mac `⌘1..9` and `⌘⇧]` / `⌘⇧[`) still switch directly
///   following reordered tab order `[id1, id2, id0]` without opening Window List.
/// - T07: On a multi-sheet XLSX tab inside a 3-tab window, `Ctrl+PageDown` / `Ctrl+PageUp` still
///   switches sheets without opening Window List or switching file tabs.
fn t06_t07_direct_tab_and_sheet_shortcuts_intact() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let (id0, id1, id2) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });

    // Reorder 0 -> 2 so strip becomes [id1, id2, id0].
    assert!(s.update(|e, w, cx| e.move_tab(0, 2, w, cx)));
    s.settle();

    let primary = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
    s.key(&format!("{primary}-1"));
    assert!(!s.with(|e, _| e.window_switcher_open()), "T06: primary-1 must not open switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T06: primary-1 -> tab 0 (id1)");

    s.key(&format!("{primary}-2"));
    assert!(!s.with(|e, _| e.window_switcher_open()), "T06: primary-2 must not open switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "T06: primary-2 -> tab 1 (id2)");

    s.key(&format!("{primary}-9"));
    assert!(!s.with(|e, _| e.window_switcher_open()), "T06: primary-9 must not open switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T06: primary-9 -> last tab (id0)");

    if cfg!(target_os = "macos") {
        s.key("cmd-shift-]");
        assert!(!s.with(|e, _| e.window_switcher_open()), "T06: cmd-shift-] must not open switcher");
        assert_eq!(s.with(|e, _| e.active_document_id()), id1, "T06: cmd-shift-] wraps from last to id1");
        s.key("cmd-shift-[");
        assert!(!s.with(|e, _| e.window_switcher_open()), "T06: cmd-shift-[ must not open switcher");
        assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T06: cmd-shift-[ steps back to id0");
    }

    // T07: on XLSX tab (id0), ensure >= 2 sheets and verify Ctrl+PageDown / Ctrl+PageUp switch sheets only.
    assert_eq!(s.with(|e, _| e.active_document_id()), id0);
    let sheets = s.with(|e, _| e.presentation().workbook.as_ref().map(|w| w.sheets.len()).unwrap_or(0));
    assert!(sheets >= 2, "T07 setup: xlsx-sales.xlsx has >= 2 sheets");
    let before_sheet = s.with(|e, _| e.current_slide);
    s.key("ctrl-pagedown");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T07: Ctrl+PageDown must not open switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T07: Ctrl+PageDown keeps file tab");
    assert_ne!(s.with(|e, _| e.current_slide), before_sheet, "T07: Ctrl+PageDown switched sheet");

    s.key("ctrl-pageup");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T07: Ctrl+PageUp must not open switcher");
    assert_eq!(s.with(|e, _| e.active_document_id()), id0, "T07: Ctrl+PageUp keeps file tab");
    assert_eq!(s.with(|e, _| e.current_slide), before_sheet, "T07: Ctrl+PageUp returned to original sheet");
}

/// T08 (R05, R06): K0169 coexistence on a multi-tab window:
/// - Single-line form field focused -> `Ctrl+Tab` opens Window List and does NOT insert `\t`.
/// - Multi-line form field focused (`MULTI_LINE_TAB_CONTEXT`) -> `Ctrl+Tab` inserts `\t`
///   (`InsertLiteralTab`) and does NOT open Window List or switch tabs.
fn t08_k0169_single_and_multiline_coexistence() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    // Add a 2nd tab and return to the DOCX tab so this is explicitly a multi-tab window.
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();
    let doc_id = s.with(|e, _| e.active_document_id());

    s.update(|e, _, cx| {
        let p_id = e
            .presentation()
            .flow
            .as_ref()
            .unwrap()
            .body
            .iter()
            .find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            })
            .unwrap();
        let cmds = vec![
            Command::Flow(FlowCommand::InsertField {
                at: FlowPos::new(p_id, 0),
                kind: FlowRunKind::PlainText { text: "単一行".into(), placeholder: false },
            }),
            Command::Flow(FlowCommand::SetControlInfo {
                at: FlowPos::new(p_id, 0),
                info: Some(Box::new(ControlInfo {
                    title: "氏名".into(),
                    tag: "ibis.form.single".into(),
                    multi_line: false,
                    ..Default::default()
                })),
            }),
            Command::Flow(FlowCommand::InsertField {
                at: FlowPos::new(p_id, 3),
                kind: FlowRunKind::PlainText { text: "複数行".into(), placeholder: false },
            }),
            Command::Flow(FlowCommand::SetControlInfo {
                at: FlowPos::new(p_id, 3),
                info: Some(Box::new(ControlInfo {
                    title: "備考".into(),
                    tag: "ibis.form.multi".into(),
                    multi_line: true,
                    ..Default::default()
                })),
            }),
        ];
        e.document.execute(cmds).unwrap();
        cx.notify();
    });
    s.menu("docx.show-form-fill");
    s.settle();
    s.settle();

    let inputs = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
    let textareas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
    let single = inputs
        .iter()
        .find(|f| s.update(|_, _, cx| f.read(cx).value().as_ref() == "単一行"))
        .expect("single-line input")
        .clone();
    let multi = textareas[0].clone();

    // Single-line field: Ctrl+Tab opens Window List, no '\t' inserted.
    s.update(|_, w, cx| {
        single.update(cx, |i, cx| {
            i.set_value("ab".to_string(), w, cx);
            i.focus(w, cx);
        });
    });
    s.settle();
    s.key("ctrl-tab");
    s.settle();
    assert_eq!(s.update(|_, _, cx| single.read(cx).value().to_string()), "ab", "T08: single-line gets no '\\t'");
    assert!(s.with(|e, _| e.window_switcher_open()), "T08: single-line Ctrl+Tab opens Window List on multi-tab window");
    assert_eq!(s.with(|e, _| e.active_document_id()), doc_id, "T08: tab did not directly switch");
    s.key("escape");
    s.settle();

    // Multi-line field: Ctrl+Tab inserts '\t' and does NOT open Window List or switch tabs.
    s.update(|_, w, cx| {
        multi.update(cx, |i, cx| {
            i.set_value("cd".to_string(), w, cx);
            i.focus(w, cx);
        });
    });
    s.settle();
    s.key("ctrl-tab");
    s.settle();
    let multi_val = s.update(|_, _, cx| multi.read(cx).value().to_string());
    assert!(multi_val.contains('\t'), "T08: multi-line Ctrl+Tab inserts '\\t' (got {multi_val:?})");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T08: multi-line Ctrl+Tab must not open Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), doc_id, "T08: multi-line Ctrl+Tab must not switch tab");
}

/// T09 (R06): Suppression boundaries on a 3-tab window for BOTH `Ctrl+Tab` and `Ctrl+Shift+Tab`:
/// (a) XLSX cell editing, (b) modal settings dialog, (c) PPTX slideshow running, (d) IME composing.
fn t09_suppression_boundaries() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let (id_xlsx, id_docx, id_pptx) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });

    // (a) XLSX cell editing blocks both Ctrl+Tab and Ctrl+Shift+Tab.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    s.click_cell("A1");
    s.type_text("editing");
    for key in ["ctrl-tab", "ctrl-shift-tab"] {
        s.key(key);
        assert!(!s.with(|e, _| e.window_switcher_open()), "T09(a): cell editing blocks switcher on {key}");
        assert_eq!(s.with(|e, _| e.active_document_id()), id_xlsx, "T09(a): cell editing keeps tab on {key}");
    }
    s.key("escape");
    s.settle();

    // (b) Modal settings dialog blocks both Ctrl+Tab and Ctrl+Shift+Tab.
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_modal()), "T09(b) setup: settings dialog is modal");
    for key in ["ctrl-tab", "ctrl-shift-tab"] {
        s.key(key);
        assert!(!s.with(|e, _| e.window_switcher_open()), "T09(b): modal dialog blocks switcher on {key}");
        assert_eq!(s.with(|e, _| e.active_document_id()), id_xlsx, "T09(b): modal dialog keeps tab on {key}");
        assert!(s.with(|e, _| e.dialog_is_modal()), "T09(b): modal dialog stays open on {key}");
    }
    s.key("escape");
    s.settle();

    // (c) PPTX slideshow running blocks both Ctrl+Tab and Ctrl+Shift+Tab.
    s.update(|e, w, cx| e.select_tab(2, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_document_id()), id_pptx);
    s.update(|e, w, cx| {
        crate::shell::format::with_format!(e, show_start(e, w, cx));
    });
    s.settle();
    assert!(s.with(|e, _| e.show_running()), "T09(c) setup: slideshow running");
    for key in ["ctrl-tab", "ctrl-shift-tab"] {
        s.key(key);
        assert!(!s.with(|e, _| e.window_switcher_open()), "T09(c): slideshow blocks switcher on {key}");
        assert_eq!(s.with(|e, _| e.active_document_id()), id_pptx, "T09(c): slideshow keeps tab on {key}");
        assert!(s.with(|e, _| e.show_running()), "T09(c): slideshow keeps running on {key}");
    }
    s.key("escape");
    s.settle();

    // (d) IME composing in DOCX blocks both Ctrl+Tab and Ctrl+Shift+Tab without losing composition.
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_document_id()), id_docx);
    s.update(|e, w, cx| {
        crate::shell::format::with_format!(e, replace_and_mark_text_in_range(e, None, "かな", Some(0..0), w, cx));
    });
    s.settle();
    assert!(
        s.update(|e, w, cx| crate::shell::format::with_format!(e, marked_text_range(e, w, cx)).is_some_and(|r| !r.is_empty())),
        "T09(d) setup: IME composition is active"
    );
    for key in ["ctrl-tab", "ctrl-shift-tab"] {
        s.key(key);
        assert!(!s.with(|e, _| e.window_switcher_open()), "T09(d): IME composing blocks switcher on {key}");
        assert_eq!(s.with(|e, _| e.active_document_id()), id_docx, "T09(d): IME composing keeps tab on {key}");
        assert!(
            s.update(|e, w, cx| crate::shell::format::with_format!(e, marked_text_range(e, w, cx)).is_some_and(|r| !r.is_empty())),
            "T09(d): IME composition stays active on {key}"
        );
    }
}

/// T10 (R06): With a menu-bar menu open on a 2-tab window, `Ctrl+Tab` does not overlap the open
/// menu with Window List, and `Esc` cleanly closes the menu.
fn t10_open_menu_no_interference() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    let active = s.with(|e, _| e.active_document_id());

    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "T10 setup: menu bar menu open");

    s.key("ctrl-tab");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T10: Ctrl+Tab does not overlap open menu");
    assert!(s.with(|e, _| e.open_menu.is_some()), "T10: open menu stays intact");
    assert_eq!(s.with(|e, _| e.active_document_id()), active, "T10: active tab unchanged");

    s.key("escape");
    assert!(s.with(|e, _| e.open_menu.is_none()), "T10: Esc closes menu cleanly");
    assert!(!s.with(|e, _| e.window_switcher_open()), "T10: switcher remains closed");
}

/// T11 (R07): 5 mixed formats (DOCX, XLSX, PPTX, VSDX, PDF) in 1 window, with one dirty tab (`●`):
/// both the Window menu's `window.list` command and `Ctrl+Tab` open the identical switcher, reflect
/// format icons and dirty `●` marker, and update MRU & format chrome on switch.
fn t11_five_formats_menu_and_shortcut_parity() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("t11-five-formats");
    let f_docx = copy_fixture(&dir, "test/editing/docx-report.docx", "mix.docx");
    let f_xlsx = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "mix.xlsx");
    let f_pptx = copy_fixture(&dir, "test/editing/pptx-plan.pptx", "mix.pptx");
    let f_pdf = copy_fixture(&dir, "test/editing/docx-smartart-word-align.pdf", "mix.pdf");

    let mut s = Scenario::open(&f_docx.to_string_lossy());
    s.size(1200., 800.);
    for path in [&f_xlsx, &f_pptx, &f_pdf] {
        let p = path.clone();
        s.update(move |e, w, cx| e.open_path_in_new_tab(p, None, w, cx));
        wait_for_loaded(&mut s);
    }
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Diagram, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 5, "T11 setup: 5 format tabs open");

    // Make XLSX tab (index 1) dirty so `●` appears in OpenDocuments / Window menu / switcher.
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    s.click_cell("A1");
    s.type_text("K0258-DIRTY");
    s.key("enter");
    s.settle();
    // Return to Diagram tab (index 4) so XLSX is 2nd in MRU.
    s.update(|e, w, cx| e.select_tab(4, w, cx));
    s.settle();

    let mru_docs = s.with_app(|cx| OpenDocuments::mru(cx));
    assert_eq!(mru_docs.len(), 5, "T11: all 5 open tabs registered in MRU");
    let kinds: Vec<Kind> = mru_docs.iter().map(|d| d.kind).collect();
    for expected in [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Pdf, Kind::Diagram] {
        assert!(kinds.contains(&expected), "T11: kind {expected:?} present in MRU ({kinds:?})");
    }
    assert!(mru_docs.iter().any(|d| d.kind == Kind::Workbook && d.dirty), "T11: dirty flag set on XLSX tab");

    // Verify Window menu's open list shows `●` on the dirty tab and exposes `window.list`.
    let win_entries = s.with(|e, _| {
        e.bar_items()
            .into_iter()
            .find(|(m, _)| m.key() == MenuId::Window.key())
            .map(|(_, entries)| entries)
            .expect("Window menu")
    });
    assert!(
        win_entries.iter().any(|en| matches!(en, MenuEntry::Item(i) if i.id.starts_with("window.open.") && i.label.ends_with('●'))),
        "T11: dirty tab shows ● in Window menu"
    );
    assert!(
        win_entries.iter().any(|en| matches!(en, MenuEntry::Item(i) if i.id == "window.list")),
        "T11: Window menu exposes window.list"
    );

    // Path 1: invoke Window menu "window.list" -> capture row_doc_ids, then Esc.
    s.menu("window.list");
    s.settle();
    assert!(s.with(|e, _| e.window_switcher_open()), "T11: Window menu opens switcher");
    let rows_via_menu = switcher_doc_ids(&mut s).expect("rows via menu");
    assert_eq!(rows_via_menu.len(), 5);
    s.key("escape");
    assert!(!s.with(|e, _| e.window_switcher_open()));

    // Path 2: invoke via Ctrl+Tab -> exact same row_doc_ids, then Enter switches to 2nd MRU (dirty XLSX).
    let expected_second_id = rows_via_menu[1];
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "T11: Ctrl+Tab opens switcher");
    let rows_via_key = switcher_doc_ids(&mut s).expect("rows via Ctrl+Tab");
    assert_eq!(rows_via_key, rows_via_menu, "T11: Ctrl+Tab and Window menu produce identical switcher list");

    s.key("enter");
    assert!(!s.with(|e, _| e.window_switcher_open()));
    assert_eq!(s.with(|e, _| e.active_document_id()), expected_second_id, "T11: switched to 2nd MRU tab");
    assert_eq!(s.with(|e, _| e.kind()), Kind::Workbook, "T11: format chrome updated to Workbook");
    assert_eq!(mru_doc_ids(&mut s)[0], expected_second_id, "T11: MRU head updated");
    assert_eq!(mru_doc_ids(&mut s)[1], rows_via_menu[0], "T11: previous tab moved to 2nd MRU slot");

    let _ = std::fs::remove_dir_all(&dir);
}
