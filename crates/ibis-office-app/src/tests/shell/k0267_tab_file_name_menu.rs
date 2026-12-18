// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0267: unified tab right-click file-name menu (`copy-name`, `copy-path`/`get-path`, `rename`, optional `compare.law-command`)
//! above a separator and the existing tab operations, removal of the isolated desktop `▾` (`title-file-menu`),
//! inactive-tab targeting, unsaved-tab disabled states, host/law conditions, external-close safety, and K0264 shared Toast.
//! Design: `tasks/doc/test-design/K0267-tab-file-name-menu.md` (T01, T02, T06–T11, T13, T16).
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::*;
use ibis_formats::Kind;

use crate::shell::chrome::TOAST_PROBE_ID;
use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{Scenario, button_probe as buttons, repo_root, scenario_dir};
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0267_t01_desktop_no_isolated_title_file_menu_caret", t01_desktop_no_isolated_caret),
        ("shell::k0267_t02_tab_context_menu_order_file_items_above_tab_items", t02_tab_context_menu_order),
        ("shell::k0267_t06_inactive_tab_copy_name_and_path_without_switching", t06_inactive_tab_copy_name_and_path),
        ("shell::k0267_t07_inactive_tab_rename_targets_right_clicked_tab_only", t07_inactive_tab_rename),
        ("shell::k0267_t08_unsaved_tab_copy_name_enabled_path_and_rename_disabled", t08_unsaved_tab_states),
        ("shell::k0267_t09_host_mode_tab_context_menu_capabilities_and_readonly", t09_host_mode_capabilities),
        ("shell::k0267_t10_law_source_tab_shows_compare_command_only_on_law_tab", t10_law_source_tab_compare),
        ("shell::k0267_t11_external_tab_close_while_file_menu_open_is_safe", t11_external_tab_close_safe),
        ("shell::k0267_t13_tab_copy_shows_toast_and_keeps_doc_clean", t13_tab_copy_toast_and_clean),
        ("shell::k0267_t16_tab_file_menu_narrow_dark_and_english_ui", t16_narrow_dark_and_english_ui),
    ]
}

/// Restores global language, theme/host, and tab mode even on panic.
struct EnvGuard {
    prev_lang: Language,
    uninstall_host: bool,
}

impl EnvGuard {
    fn new(uninstall_host: bool) -> Self {
        Self { prev_lang: i18n::language(), uninstall_host }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        if self.uninstall_host {
            host::uninstall();
        }
        i18n::show(self.prev_lang);
        set_multiple_files_mode(MultipleFilesMode::Tab);
    }
}

fn fresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn center_of(s: &mut Scenario, id: &str) -> (f32, f32) {
    fresh(s);
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing probe `{id}` (all: {:?})", buttons::all()));
    (f32::from(b.center().x), f32::from(b.center().y))
}

fn right_click_tab(s: &mut Scenario, index: usize) {
    let pt = center_of(s, &format!("doc-tab-{index}"));
    s.right_click(pt);
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "tab {index} right-click must open PopupMenu");
}

fn read_clipboard(s: &mut Scenario) -> String {
    s.with(|_, cx| cx.read_from_clipboard().and_then(|i| i.text())).unwrap_or_default()
}

fn set_clipboard(s: &mut Scenario, value: &str) {
    let value = value.to_string();
    s.update(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(value)));
}

/// Prepare a clean scenario folder with `alpha.docx` and `beta.xlsx` copied from `test/editing/`.
fn prepare_two_saved_files(test_name: &str) -> (PathBuf, PathBuf) {
    let dir = scenario_dir(test_name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scenario dir");
    let alpha = dir.join("alpha.docx");
    let beta = dir.join("beta.xlsx");
    std::fs::copy(repo_root().join("test/editing/docx-report.docx"), &alpha).expect("copy alpha.docx");
    std::fs::copy(repo_root().join("test/editing/xlsx-sales.xlsx"), &beta).expect("copy beta.xlsx");
    (alpha, beta)
}

/// Open `alpha` in tab 0 and `beta` in tab 1, then activate tab 0 so `beta` is inactive.
fn open_alpha_active_beta_inactive(test_name: &str) -> (Scenario, PathBuf, PathBuf) {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let (alpha, beta) = prepare_two_saved_files(test_name);
    let mut s = Scenario::open(&alpha.to_string_lossy());
    s.size(1200., 800.);
    // Keep alpha at its exact path inside scenario_dir.
    let alpha_actual = s.with(|e, _| e.path.clone()).expect("alpha path");
    let beta_clone = beta.clone();
    s.update(move |e, w, cx| {
        e.open_path_in_new_tab(beta_clone, None, w, cx);
    });
    for _ in 0..8 {
        s.settle();
        if s.with(|e, _| e.tab_count() == 2 && e.tab(1).is_some_and(|t| !t.loading && t.path.is_some())) {
            break;
        }
        s.wait(50);
    }
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "two tabs open");
    assert!(s.with(|e, _| e.tab(1).unwrap().path.is_some()), "beta.xlsx loaded");
    // Activate tab 0 (alpha.docx) so tab 1 (beta.xlsx) is inactive.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_tab), 0, "alpha.docx is active");
    (s, alpha_actual, beta)
}

/// T01 (R1): Desktop tab mode never draws the isolated `▾` (`title-file-menu`) across all 5 saved formats + 3 unsaved formats.
fn t01_desktop_no_isolated_caret() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    for path in [
        "test/editing/docx-report.docx",
        "test/editing/xlsx-sales.xlsx",
        "test/editing/pptx-plan.pptx",
        "test/editing/pdf-redaction/jp-horizontal.pdf",
        "test/editing/k0230/visio-authored-picture.vsdx",
    ] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        fresh(&mut s);
        assert!(
            buttons::bounds("title-file-menu").is_none(),
            "{path}: desktop must not draw isolated title-file-menu caret"
        );
    }

    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        fresh(&mut s);
        assert!(
            buttons::bounds("title-file-menu").is_none(),
            "{kind:?} unsaved: desktop must not draw isolated title-file-menu caret"
        );
    }
}

/// T02 (R2): Tab right-click menu places file-name items strictly above a separator and the existing tab items.
fn t02_tab_context_menu_order() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();

    right_click_tab(&mut s, 0);

    let ordered_ids = [
        "menu-item-shell.file-name-menu.copy-name",
        "menu-item-shell.file-name-menu.copy-path",
        "menu-item-shell.file-name-menu.rename",
        "menu-item-tab.move-left",
        "menu-item-tab.move-right",
        "menu-item-window.move-tab-to-new-window",
        "menu-item-tab.close",
        "menu-item-tab.close-others",
    ];
    let rects: Vec<(&str, Bounds<Pixels>)> = ordered_ids
        .iter()
        .map(|&id| (id, buttons::bounds(id).unwrap_or_else(|| panic!("missing menu item `{id}` (probes: {:?})", buttons::all()))))
        .collect();

    for pair in rects.windows(2) {
        let (a_id, a) = pair[0];
        let (b_id, b) = pair[1];
        assert!(
            f32::from(a.top()) < f32::from(b.top()),
            "menu order violated: `{a_id}` ({:.1}) must be above `{b_id}` ({:.1})",
            f32::from(a.top()),
            f32::from(b.top())
        );
    }

    // Gap between `rename` (last file-name item) and `tab.move-left` (first tab item) must exceed normal item step due to separator.
    let copy_step = f32::from(rects[1].1.top()) - f32::from(rects[0].1.top());
    let sep_step = f32::from(rects[3].1.top()) - f32::from(rects[2].1.top());
    assert!(
        sep_step > copy_step + 2.0,
        "expected horizontal separator between rename and tab.move-left (copy_step={copy_step:.1}, sep_step={sep_step:.1})"
    );

    // Escape closes the shared PopupMenu cleanly.
    s.key("escape");
    s.settle();
    assert!(!s.with(|e, _| e.shape_edit.popup.is_some()));
}

/// T06 (R5): Right-clicking an INACTIVE tab copies that tab's file name & path without changing the active tab.
fn t06_inactive_tab_copy_name_and_path() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    let (mut s, _alpha, beta) = open_alpha_active_beta_inactive("k0267_t06");
    let alpha_doc_id = s.with(|e, _| e.active_document_id());

    // Copy file name of inactive tab 1 (beta.xlsx).
    set_clipboard(&mut s, "K0267-sentinel");
    right_click_tab(&mut s, 1);
    buttons::click(&mut s, "menu-item-shell.file-name-menu.copy-name");
    s.settle();
    assert_eq!(read_clipboard(&mut s), "beta.xlsx", "must copy inactive tab's file name, not active alpha.docx");
    assert_eq!(s.with(|e, _| e.active_document_id()), alpha_doc_id, "copy-name must NOT switch active tab");
    assert_eq!(s.with(|e, _| e.active_tab), 0);

    // Copy file path of inactive tab 1 (beta.xlsx).
    set_clipboard(&mut s, "K0267-sentinel");
    right_click_tab(&mut s, 1);
    buttons::click(&mut s, "menu-item-shell.file-name-menu.copy-path");
    s.settle();
    let expected_path = crate::shell::plain_path::plain(&beta).to_string_lossy().into_owned();
    assert_eq!(read_clipboard(&mut s), expected_path, "must copy inactive tab's full path");
    assert_eq!(s.with(|e, _| e.active_document_id()), alpha_doc_id, "copy-path must NOT switch active tab");
    assert_eq!(s.with(|e, _| e.active_tab), 0);
}

/// T07 (R5): Right-clicking an INACTIVE tab -> Rename opens the dialog with tab B's stem, renames only tab B, and leaves tab A untouched.
fn t07_inactive_tab_rename() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    let (mut s, alpha, beta) = open_alpha_active_beta_inactive("k0267_t07");
    let renamed_beta = beta.with_file_name("beta-renamed.xlsx");
    let _ = std::fs::remove_file(&renamed_beta);

    right_click_tab(&mut s, 1);
    buttons::click(&mut s, "menu-item-shell.file-name-menu.rename");
    s.settle();

    let (stem, ext) = s.with(|e, cx| {
        let state = e.rename_file.as_ref().expect("rename dialog must open for inactive tab B");
        (state.input.read(cx).value().to_string(), state.extension.clone())
    });
    assert_eq!(stem, "beta", "rename dialog must target inactive beta.xlsx, not active alpha.docx");
    assert_eq!(ext, ".xlsx");

    s.update(|e, w, cx| {
        let input = e.rename_file.as_ref().unwrap().input.clone();
        input.update(cx, |i, cx| i.set_value("beta-renamed".to_string(), w, cx));
    });
    s.settle();
    buttons::click(&mut s, "rename-file-apply");
    s.settle();

    assert!(s.with(|e, _| e.rename_file.is_none()), "rename dialog closed");
    assert!(!beta.exists() && renamed_beta.is_file(), "beta.xlsx renamed to beta-renamed.xlsx on disk");
    assert!(alpha.is_file(), "alpha.docx must remain untouched on disk");
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().display_label().to_string()), "alpha.docx", "tab 0 unchanged");
    assert_eq!(s.with(|e, _| e.tab(1).unwrap().display_label().to_string()), "beta-renamed.xlsx", "tab 1 updated");
}

/// T08 (R6): Unsaved tab (active & inactive) enables copy-name (copies tab label) and disables copy-path & rename.
fn t08_unsaved_tab_states() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    // Part 1: Single unsaved tab for each of DOCX, XLSX, PPTX.
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        let expected_label = s.with(|e, _| e.tab(0).unwrap().display_label().to_string());
        assert!(!expected_label.is_empty());

        set_clipboard(&mut s, "K0267-before");
        right_click_tab(&mut s, 0);
        let disabled = buttons::disabled_ids();
        assert!(!disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"), "{kind:?}: copy-name enabled");
        assert!(disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-path"), "{kind:?}: copy-path disabled");
        assert!(disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "{kind:?}: rename disabled");

        buttons::click(&mut s, "menu-item-shell.file-name-menu.copy-name");
        s.settle();
        assert_eq!(read_clipboard(&mut s), expected_label, "{kind:?}: copy-name copies unsaved tab display name");

        // Disabled copy-path and rename do nothing.
        set_clipboard(&mut s, "K0267-unchanged");
        right_click_tab(&mut s, 0);
        buttons::click(&mut s, "menu-item-shell.file-name-menu.copy-path");
        s.settle();
        assert_eq!(read_clipboard(&mut s), "K0267-unchanged");
        if s.with(|e, _| e.shape_edit.popup.is_some()) {
            s.key("escape");
            s.settle();
        }
        right_click_tab(&mut s, 0);
        buttons::click(&mut s, "menu-item-shell.file-name-menu.rename");
        s.settle();
        assert!(s.with(|e, _| e.rename_file.is_none()), "{kind:?}: disabled rename must not open dialog");
        if s.with(|e, _| e.shape_edit.popup.is_some()) {
            s.key("escape");
            s.settle();
        }
    }

    // Part 2: Saved active tab 0 + unsaved INACTIVE tab 1 -> copy-name copies tab 1's label without switching active tab.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();
    let tab0_id = s.with(|e, _| e.active_document_id());
    let tab1_label = s.with(|e, _| e.tab(1).unwrap().display_label().to_string());

    set_clipboard(&mut s, "K0267-before");
    right_click_tab(&mut s, 1);
    let disabled = buttons::disabled_ids();
    assert!(!disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"));
    assert!(disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-path"));
    assert!(disabled.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"));
    buttons::click(&mut s, "menu-item-shell.file-name-menu.copy-name");
    s.settle();
    assert_eq!(read_clipboard(&mut s), tab1_label);
    assert_eq!(s.with(|e, _| e.active_document_id()), tab0_id, "must remain on active tab 0");
}

/// T09 (R7): Host mode switches `copy-path` -> `get-path` and respects per-tab `bound`, `read_only`, and host capabilities (including inactive tabs).
fn t09_host_mode_capabilities() {
    let _guard = EnvGuard::new(true);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Docs", true);
    let bytes = ibis_formats::blank_file(Kind::Document).expect("blank docx");
    let file_a = host.add_file(Some(&folder), "writable.docx", &bytes);
    let file_b = host.add_file(Some(&folder), "locked.docx", &bytes);
    let ver_a = host.version_of(&file_a).expect("ver_a");
    let ver_b = host.version_of(&file_b).expect("ver_b");

    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    host.set_current(Some(&file_a));

    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    // Tab 0: host-bound writable.
    let bytes_a = bytes.clone();
    let folder_a = folder.clone();
    s.update(move |e, w, cx| {
        e.host_load("writable.docx".into(), bytes_a, ver_a, Some(folder_a), false, None, true, w, cx)
            .expect("load writable");
    });
    // Tab 1: host-bound read-only.
    host.set_current(Some(&file_b));
    let bytes_b = bytes.clone();
    let folder_b = folder.clone();
    s.update(move |e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.host_load("locked.docx".into(), bytes_b, ver_b, Some(folder_b), true, None, true, w, cx)
            .expect("load readonly");
    });
    // Tab 2: unbound unsaved tab.
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        // Keep Tab 0 active while inspecting Tab 0, inactive Tab 1, inactive Tab 2.
        e.select_tab(0, w, cx);
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 3);

    // Tab 0 (bound, writable): get-path enabled, rename enabled, copy-path absent.
    right_click_tab(&mut s, 0);
    assert!(buttons::bounds("menu-item-shell.file-name-menu.get-path").is_some());
    assert!(buttons::bounds("menu-item-shell.file-name-menu.copy-path").is_none());
    let dis0 = buttons::disabled_ids();
    assert!(!dis0.iter().any(|id| id == "menu-item-shell.file-name-menu.get-path"), "tab 0 get-path enabled");
    assert!(!dis0.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "tab 0 rename enabled");
    s.key("escape");
    s.settle();

    // Inactive Tab 1 (bound, read_only): get-path enabled, rename disabled.
    right_click_tab(&mut s, 1);
    let dis1 = buttons::disabled_ids();
    assert!(!dis1.iter().any(|id| id == "menu-item-shell.file-name-menu.get-path"), "inactive tab 1 get-path enabled");
    assert!(dis1.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "inactive read-only tab 1 rename disabled");
    s.key("escape");
    s.settle();

    // Inactive Tab 2 (unbound): get-path disabled, rename disabled, copy-name enabled.
    right_click_tab(&mut s, 2);
    let dis2 = buttons::disabled_ids();
    assert!(!dis2.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"), "unbound tab 2 copy-name enabled");
    assert!(dis2.iter().any(|id| id == "menu-item-shell.file-name-menu.get-path"), "unbound tab 2 get-path disabled");
    assert!(dis2.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "unbound tab 2 rename disabled");
    s.key("escape");
    s.settle();

    // Restricted capabilities: get_file_location=false, rename_file=true -> tab 0 get-path disabled, rename enabled.
    let mut caps = HostCapabilities::all();
    caps.get_file_location = false;
    host::install(Rc::new(host), caps, HostOptions::default());
    right_click_tab(&mut s, 0);
    let dis_cap = buttons::disabled_ids();
    assert!(dis_cap.iter().any(|id| id == "menu-item-shell.file-name-menu.get-path"), "missing cap disables get-path");
    assert!(!dis_cap.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "rename stays enabled");
    s.key("escape");
    s.settle();
}

/// T10 (R7): `compare.law-command` appears in the upper file-name section ONLY on law-source tabs (both active and inactive).
fn t10_law_source_tab_compare() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    // Tab 1: DOCX marked as a statute file (`.lawtext`).
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.file_name = Some("statute.lawtext".into());
        // Switch back to normal Tab 0 so law Tab 1 is inactive.
        e.select_tab(0, w, cx);
    });
    s.settle();

    // Active normal Tab 0: no law compare item.
    right_click_tab(&mut s, 0);
    assert!(buttons::bounds("menu-item-compare.law-command").is_none(), "normal active tab must not show compare.law-command");
    s.key("escape");
    s.settle();

    // Inactive law Tab 1: shows compare.law-command between rename and tab.move-left.
    right_click_tab(&mut s, 1);
    let rename_b = buttons::bounds("menu-item-shell.file-name-menu.rename").expect("rename");
    let law_b = buttons::bounds("menu-item-compare.law-command").expect("inactive law tab must show compare.law-command");
    let move_left_b = buttons::bounds("menu-item-tab.move-left").expect("tab.move-left");
    assert!(
        f32::from(rename_b.top()) < f32::from(law_b.top()) && f32::from(law_b.top()) < f32::from(move_left_b.top()),
        "compare.law-command must sit at the end of the upper file-name section"
    );
    s.key("escape");
    s.settle();

    // Activate law Tab 1: active law tab shows it, inactive normal Tab 0 does not.
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    right_click_tab(&mut s, 1);
    assert!(buttons::bounds("menu-item-compare.law-command").is_some(), "active law tab must show compare.law-command");
    s.key("escape");
    s.settle();

    right_click_tab(&mut s, 0);
    assert!(buttons::bounds("menu-item-compare.law-command").is_none(), "inactive normal tab must not show compare.law-command");
    s.key("escape");
    s.settle();
}

/// T11 (R8): Externally closing the right-clicked tab while the file-name menu is open never panics or acts on another tab.
fn t11_external_tab_close_safe() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for action in ["copy-name", "copy-path", "rename"] {
        let (mut s, alpha, _beta) = open_alpha_active_beta_inactive(&format!("k0267_t11_{action}"));
        let alpha_id = s.with(|e, _| e.tab(0).unwrap().document_id);

        right_click_tab(&mut s, 1);
        // Remove tab 1 directly via `take_tab` so the popup menu stays open with a stale `document_id`.
        s.update(|e, _, cx| {
            let removed = e.take_tab(1);
            assert!(removed.is_some());
            cx.notify();
        });
        s.settle();
        assert_eq!(s.with(|e, _| e.tab_count()), 1);
        assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), alpha_id);

        set_clipboard(&mut s, "K0267-sentinel");
        if s.with(|e, _| e.shape_edit.popup.is_some())
            && buttons::bounds(&format!("menu-item-shell.file-name-menu.{action}")).is_some()
        {
            buttons::click(&mut s, &format!("menu-item-shell.file-name-menu.{action}"));
            s.settle();
        }
        assert_eq!(
            read_clipboard(&mut s),
            "K0267-sentinel",
            "{action}: stale closed-tab menu item must not copy remaining tab alpha.docx"
        );
        assert!(s.with(|e, _| e.rename_file.is_none()), "{action}: stale closed-tab menu item must not open rename dialog");
        assert!(alpha.is_file(), "{action}: remaining alpha.docx untouched");
    }
}

/// T13 (R10): Tab copy-name and copy-path trigger the K0264 shared Toast and leave document dirty=false, Undo, and `e.status` untouched.
fn t13_tab_copy_toast_and_clean() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    i18n::show(Language::Japanese);

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, _, cx| {
        e.status = Some("Keep status".into());
        cx.notify();
    });
    s.settle();
    assert!(!s.with(|e, _| e.is_dirty()));
    assert!(!s.with(|e, _| e.document.can_undo()));

    for item in ["copy-name", "copy-path"] {
        right_click_tab(&mut s, 0);
        buttons::click(&mut s, &format!("menu-item-shell.file-name-menu.{item}"));
        s.settle();

        assert_eq!(
            s.with(|e, _| e.active_toast().map(|t| t.to_string())),
            Some("コピーしました。".to_string()),
            "{item}: must show K0264 shared Toast"
        );
        fresh(&mut s);
        assert!(buttons::bounds(TOAST_PROBE_ID).is_some(), "{item}: toast probe drawn");
        assert!(!s.with(|e, _| e.is_dirty()), "{item}: must keep document clean");
        assert!(!s.with(|e, _| e.document.can_undo()), "{item}: must not touch Undo stack");
        assert_eq!(
            s.with(|e, _| e.status.as_deref().map(str::to_string)),
            Some("Keep status".to_string()),
            "{item}: must preserve existing self.status"
        );
        s.wait(3000);
        assert!(s.with(|e, _| e.active_toast().is_none()), "{item}: toast auto-dismisses");
    }
}

/// T16 (R1, R2): 720 px narrow tab-bar boundary + 500 px narrow title-tap mode + Dark theme + English UI
/// keeps file-name menu inside window bounds and dismisses on outside click.
fn t16_narrow_dark_and_english_ui() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(0, w, cx);
    });
    i18n::show(Language::English);
    s.with_app(|app| crate::shell::palette::follow(WindowAppearance::Dark, None, app));
    // `>= 720px` boundary: tab bar right-click menu fits inside 720x700 in dark + English UI.
    s.size(720., 700.);
    s.update(|_, _, cx| cx.notify());
    s.settle();

    assert_eq!(i18n::text("shell.file-name-menu.copy-name").as_ref(), "Copy File Name");
    assert_eq!(i18n::text("shell.file-name-menu.copy-path").as_ref(), "Copy File Path");
    assert_eq!(i18n::text("shell.file-name-menu.rename").as_ref(), "Rename File…");

    right_click_tab(&mut s, 0);
    assert!(buttons::bounds("title-file-menu").is_none());

    for id in [
        "menu-item-shell.file-name-menu.copy-name",
        "menu-item-shell.file-name-menu.copy-path",
        "menu-item-shell.file-name-menu.rename",
    ] {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing `{id}` in 720px dark English popup"));
        assert!(f32::from(b.size.width) > 0.0 && f32::from(b.size.height) > 0.0, "{id}: positive size");
        assert!(f32::from(b.left()) >= 0.0 && f32::from(b.right()) <= 720.5, "{id}: horizontal fit ({b:?})");
        assert!(f32::from(b.top()) >= 0.0 && f32::from(b.bottom()) <= 700.5, "{id}: vertical fit ({b:?})");
    }

    // Outside click dismisses the popup menu.
    s.click((680.0, 660.0));
    s.settle();
    assert!(!s.with(|e, _| e.shape_edit.popup.is_some()), "outside click must close popup menu");

    // `< 720px` (500x700): narrow title-file-name tap opens unified PopupMenu with English file-name items inside 500x700.
    s.size(500., 700.);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let title_btn = center_of(&mut s, "title-file-name");
    s.click(title_btn);
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "500px title-file-name click opens PopupMenu");
    for id in [
        "menu-item-shell.file-name-menu.copy-name",
        "menu-item-shell.file-name-menu.copy-path",
        "menu-item-shell.file-name-menu.rename",
    ] {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing `{id}` in 500px dark English popup"));
        assert!(f32::from(b.left()) >= 0.0 && f32::from(b.right()) <= 500.5, "{id}: 500px horizontal fit ({b:?})");
        assert!(f32::from(b.top()) >= 0.0 && f32::from(b.bottom()) <= 700.5, "{id}: 500px vertical fit ({b:?})");
    }
    s.click((480.0, 660.0));
    s.settle();
    assert!(!s.with(|e, _| e.shape_edit.popup.is_some()), "500px outside click must close popup menu");

    s.with_app(|app| crate::shell::palette::follow(WindowAppearance::Light, None, app));
}
