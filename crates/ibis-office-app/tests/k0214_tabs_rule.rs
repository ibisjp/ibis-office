// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0214 structural rules (Q1 / D30 / Q22 / Q41 / Q46):
//! - The document tab bar renderer and tab switcher live in a single shared module
//!   `crates/ibis-office-shell/src/chrome/tab_bar.rs` used by both desktop and Web.
//! - Tab reordering / move entry points route through the single shared move function.
//! - The "Multiple files" setting uses `radio_group_row` (`settings_radios_row`) and is hidden on Web (D30).

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn walk_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | "tests" | "forks") {
                continue;
            }
            walk_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// K0214 Q22 (T16): `render_document_tab_bar` and `switch_document_tab` are defined in exactly one
/// place (`crates/ibis-office-shell/src/chrome/tab_bar.rs`) and called from the shared title row
/// without a separate Web/desktop fork.
#[test]
fn k0214_q22_shared_tab_bar_has_single_definition() {
    let root = repo_root();
    let mut rs_files = Vec::new();
    walk_rs_files(&root.join("crates"), &mut rs_files);

    let mut render_defs = Vec::new();
    let mut switch_defs = Vec::new();
    let mut render_calls = Vec::new();

    for file in &rs_files {
        let Ok(content) = std::fs::read_to_string(file) else { continue };
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        for (line_no, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("fn render_document_tab_bar(") {
                render_defs.push(format!("{rel}:{}", line_no + 1));
            }
            if trimmed.contains("fn switch_document_tab(") {
                switch_defs.push(format!("{rel}:{}", line_no + 1));
            }
            if trimmed.contains("render_document_tab_bar(") && !trimmed.contains("fn render_document_tab_bar(") {
                render_calls.push(format!("{rel}:{}", line_no + 1));
            }
        }
    }

    assert_eq!(render_defs.len(), 1, "expected 1 render_document_tab_bar def, got {render_defs:?}");
    assert!(
        render_defs[0].starts_with("crates/ibis-office-shell/src/chrome/tab_bar.rs:"),
        "render_document_tab_bar must live in chrome/tab_bar.rs: {render_defs:?}"
    );
    assert_eq!(switch_defs.len(), 1, "expected 1 switch_document_tab def, got {switch_defs:?}");
    assert!(
        switch_defs[0].starts_with("crates/ibis-office-shell/src/chrome/tab_bar.rs:"),
        "switch_document_tab must live in chrome/tab_bar.rs: {switch_defs:?}"
    );
    assert_eq!(render_calls.len(), 1, "expected 1 shared call site in chrome.rs, got {render_calls:?}");
    assert!(
        render_calls[0].starts_with("crates/ibis-office-shell/src/chrome.rs:"),
        "render_document_tab_bar must be called from chrome.rs: {render_calls:?}"
    );
}

/// K0214 Q41 (T23 / T28): every tab move/transfer/detach/merge entry point (same-window drag,
/// cross-window drag, outside detach, right-click menu left/right/new-window/other-window, and
/// D36 Window menu merge/detach) routes through the single shared transfer core in `chrome/tab_bar.rs`.
#[test]
fn k0214_q41_tab_move_goes_through_single_core() {
    let root = repo_root();
    let tab_bar = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/tab_bar.rs"))
        .expect("read tab_bar.rs");
    let editor = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/editor.rs"))
        .expect("read editor.rs");

    // 1. Single core functions live in chrome/tab_bar.rs.
    for core_fn in [
        "pub(crate) fn move_document_tab(",
        "pub(crate) fn detach_document_tab(",
        "pub(crate) fn transfer_tab_to_window(",
        "pub(crate) fn merge_all_windows_into_tab_bar(",
    ] {
        assert!(tab_bar.contains(core_fn), "missing shared core function `{core_fn}` in tab_bar.rs");
    }

    // 2. Drag lifecycle and BaseEditor wrappers delegate to the single core without duplicating transfer logic.
    assert!(editor.contains("crate::chrome::tab_bar::update_tab_drag("), "pointer move must delegate to tab_bar::update_tab_drag");
    assert!(editor.contains("crate::chrome::tab_bar::finish_tab_drag("), "pointer up must delegate to tab_bar::finish_tab_drag");
    assert!(editor.contains("crate::chrome::tab_bar::detach_document_tab("), "detach_tab_to_new_window must delegate to tab_bar::detach_document_tab");
    assert!(editor.contains("crate::chrome::tab_bar::merge_all_windows_into_tab_bar("), "merge_all_windows_into_current must delegate to tab_bar::merge_all_windows_into_tab_bar");
    assert!(editor.contains("crate::chrome::tab_bar::transfer_tab_to_window("), "transfer_tab_to_other_window must delegate to tab_bar::transfer_tab_to_window");

    // 3. Context menu entries (left, right, new window, other window) call the same single core.
    assert!(
        tab_bar.matches("move_document_tab(this,").count() >= 2,
        "tab context menu left/right must call shared move_document_tab"
    );
    assert!(
        tab_bar.contains("detach_document_tab(this, tab_idx, None, window, cx)"),
        "tab context menu detach must call shared detach_document_tab"
    );
    assert!(
        tab_bar.contains("transfer_tab_to_window(\n                            this,\n                            tab_idx,"),
        "tab context menu move-to-window must call shared transfer_tab_to_window"
    );

    // 4. Q39 Web guard: detach_document_tab returns false on wasm32 without opening popups or windows.
    let detach_body_start = tab_bar.find("pub(crate) fn detach_document_tab(").unwrap();
    let detach_snippet = &tab_bar[detach_body_start..(detach_body_start + 500).min(tab_bar.len())];
    assert!(
        detach_snippet.contains(r#"#[cfg(target_family = "wasm")]"#),
        "Q39: detach_document_tab must guard wasm32 to revert safely without popups"
    );

    // 5. Q42 autorecover single timer per window: `window_autorecover_timer_started` lives on BaseEditor, not TabDocument.
    let tab_doc = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/tab_document.rs"))
        .expect("read tab_document.rs");
    assert!(
        !tab_doc.contains("autorecover_timer_started"),
        "Q42: autorecover timer flag must live per window on BaseEditor, not per TabDocument"
    );
    assert!(
        editor.contains("window_autorecover_timer_started"),
        "Q42: BaseEditor must track a single window_autorecover_timer_started flag"
    );
}

/// K0214 Q1 / D30: settings > general "Multiple files" row uses `settings_radios_row` (`radio_group_row`)
/// and is guarded with `#[cfg(not(target_family = "wasm"))]` so Web never renders it.
#[test]
fn k0214_q1_settings_radio_row_is_desktop_only_and_uses_row_component() {
    let root = repo_root();
    let settings_dialog = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/settings_dialog.rs"))
        .expect("read settings_dialog.rs");
    let binding = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/binding.rs"))
        .expect("read binding.rs");

    let pos = settings_dialog
        .find("settings.multiple-files")
        .expect("settings.multiple-files row in settings_dialog.rs");
    let before = &settings_dialog[pos.saturating_sub(300)..pos];
    assert!(
        before.contains("settings_radios_row("),
        "Multiple files setting must use settings_radios_row"
    );
    assert!(
        before.contains(r#"#[cfg(not(target_family = "wasm"))]"#),
        "Multiple files setting must be hidden on Web (D30)"
    );
    assert!(
        binding.contains("crate::chrome::radio_group_row(label, radios)"),
        "settings_radios_row must delegate to radio_group_row"
    );
}

/// K0214 Q1 / Q2: `MultipleFilesMode` defaults to `Tab`, parses `"window"` / `"tab"` / malformed values safely,
/// and restores default when removed.
#[test]
fn k0214_q1_q2_multiple_files_setting_roundtrip() {
    use ibis_office_shell::settings::{MULTIPLE_FILES_KEY, MultipleFilesMode};

    assert_eq!(MultipleFilesMode::parse(None), MultipleFilesMode::Tab);
    assert_eq!(MultipleFilesMode::parse(Some("tab")), MultipleFilesMode::Tab);
    assert_eq!(MultipleFilesMode::parse(Some("window")), MultipleFilesMode::Window);
    assert_eq!(MultipleFilesMode::parse(Some("invalid")), MultipleFilesMode::Tab);

    ibis_office_base::settings::use_memory_only();
    ibis_office_shell::settings::remove(MULTIPLE_FILES_KEY);
    assert_eq!(ibis_office_shell::settings::multiple_files_mode(), MultipleFilesMode::Tab);
    ibis_office_shell::settings::set_multiple_files_mode(MultipleFilesMode::Window);
    assert_eq!(ibis_office_shell::settings::multiple_files_mode(), MultipleFilesMode::Window);
    ibis_office_shell::settings::remove(MULTIPLE_FILES_KEY);
    assert_eq!(ibis_office_shell::settings::multiple_files_mode(), MultipleFilesMode::Tab);
}

/// K0256 T11 (R01, R09): tab bar `+ ▼` menu and tab right-click menu must use the shared
/// `PopupMenu` (`BaseEditor::open_popup_entries`) and must not reintroduce hand-written
/// `v_flex()`/`deferred(anchored()...)` menus or `tab_new_menu_open`/`tab_context_menu` fields.
#[test]
fn k0256_t11_tab_bar_uses_shared_popup_menu_no_handwritten_popups() {
    let tab_bar = std::fs::read_to_string(repo_root().join("crates/ibis-office-shell/src/chrome/tab_bar.rs")).expect("read tab_bar.rs");
    let editor = std::fs::read_to_string(repo_root().join("crates/ibis-office-shell/src/editor.rs")).expect("read editor.rs");

    for forbidden in ["doc-tab-new-popup", "doc-tab-context-popup", "tab_new_menu_open", "tab_context_menu:"] {
        assert!(!tab_bar.contains(forbidden), "tab_bar.rs must not contain hand-written menu `{forbidden}`");
        assert!(!editor.contains(forbidden), "editor.rs must not contain hand-written menu `{forbidden}`");
    }
    assert!(!editor.contains("tab_context_menu"), "editor.rs must not hold tab_context_menu state");
    assert!(tab_bar.contains("open_new_tab_kind_menu("), "tab_bar.rs must route +▼ through open_new_tab_kind_menu");
    assert!(tab_bar.contains("open_tab_context_menu("), "tab_bar.rs must route tab right-click through open_tab_context_menu");
    assert!(tab_bar.matches("editor.open_popup_entries(").count() >= 2, "both tab bar menus must delegate to BaseEditor::open_popup_entries");

    // Only render_tab_drag_preview may use deferred/anchored in tab_bar.rs.
    assert_eq!(tab_bar.matches("deferred(").count(), 1, "only render_tab_drag_preview may use deferred() in tab_bar.rs");
    assert_eq!(tab_bar.matches("anchored()").count(), 1, "only render_tab_drag_preview may use anchored() in tab_bar.rs");
}

/// K0257 T16 (R01, R06, R11): XLSX sheet tabs and title-bar document tabs share a single
/// `TabStripDrag<Id>` state machine (`tab_strip_drag.rs`), with no legacy `1/2` swap logic or
/// duplicate source-slot `opacity(0.55)` ghost rendering remaining in production code.
#[test]
fn k0257_t16_unified_tab_strip_drag_and_no_duplicate_ghost() {
    let root = repo_root();
    let shared = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/tab_strip_drag.rs"))
        .expect("read tab_strip_drag.rs");
    let sheet_drag = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/src/sheet_tab_drag.rs"))
        .expect("read sheet_tab_drag.rs");
    let tab_bar = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/tab_bar.rs"))
        .expect("read tab_bar.rs");

    for token in [
        "pub struct TabStripDrag<",
        "pub const TAB_SWAP_RATIO: f32 = 1.0 / 3.0;",
        "pub const TAB_SLIDE_ANIMATION_MS: u64 = 160;",
        "pub fn within_vertical_detach_band(",
    ] {
        assert!(shared.contains(token), "tab_strip_drag.rs missing `{token}`");
    }

    fn prod_only(s: &str) -> &str {
        s.split("#[cfg(test)]").next().unwrap_or(s)
    }
    let sheet_prod = prod_only(&sheet_drag);
    let bar_prod = prod_only(&tab_bar);

    assert!(sheet_prod.contains("TabStripDrag<SlideId>"), "sheet_tab_drag.rs must delegate to TabStripDrag<SlideId>");
    assert!(!sheet_prod.contains("/ 2."), "sheet_tab_drag.rs must not keep legacy `/ 2.` midpoint logic");

    assert!(bar_prod.contains("TabStripDrag<u64>"), "tab_bar.rs must delegate to TabStripDrag<u64>");
    assert!(bar_prod.contains("within_vertical_detach_band("), "tab_bar.rs must use shared 0.5*H vertical clamp helper");
    assert!(bar_prod.contains("paint_tab_bottom_flares("), "tab_bar.rs must draw bottom concave R flares");
    for forbidden in ["target_index_for_x", "SAME_STRIP_PAD_Y", "opacity(0.55)", "is_dragged", "/ 2."] {
        assert!(
            !bar_prod.contains(forbidden),
            "tab_bar.rs must not contain legacy drag/ghost token `{forbidden}`"
        );
    }
}

/// K0267 T03 (R01, R03): tab right-click (`tab_bar.rs`) and mobile title tap (`rename_file.rs::file_name_menu_button`)
/// share the single `file_name_menu_entries` helper in `rename_file.rs`, with no duplicated file-name menu literals
/// in `tab_bar.rs` and no isolated desktop `title-file-menu` caret in `chrome.rs`.
#[test]
fn k0267_t03_tab_context_and_mobile_share_file_name_menu_helper() {
    let root = repo_root();
    let tab_bar = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/tab_bar.rs")).expect("read tab_bar.rs");
    let rename = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/rename_file.rs")).expect("read rename_file.rs");
    let chrome = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome.rs")).expect("read chrome.rs");

    fn prod_only(s: &str) -> &str {
        s.split("#[cfg(test)]").next().unwrap_or(s)
    }
    let bar_prod = prod_only(&tab_bar);
    let rename_prod = prod_only(&rename);
    let chrome_prod = prod_only(&chrome);

    assert!(
        bar_prod.contains("file_name_menu_entries_for_tab("),
        "tab_bar.rs must build file-name items via BaseEditor::file_name_menu_entries_for_tab"
    );
    for forbidden in [
        "shell.file-name-menu.copy-name",
        "shell.file-name-menu.copy-path",
        "shell.file-name-menu.get-path",
        "shell.file-name-menu.rename",
        "compare.law-command",
    ] {
        assert!(!bar_prod.contains(forbidden), "tab_bar.rs must not duplicate `{forbidden}`");
    }

    // rename_file.rs defines the single shared builder and exposes it to both >=720px tab right-click and <720px narrow title menu.
    assert!(rename_prod.contains("fn file_name_menu_entries("), "rename_file.rs must define file_name_menu_entries");
    assert!(
        bar_prod.matches("file_name_menu_entries_for_tab(").count() >= 2,
        "tab_bar.rs must call file_name_menu_entries_for_tab from both open_tab_context_menu and open_narrow_title_tab_menu"
    );

    assert!(!chrome_prod.contains("title-file-menu"), "chrome.rs must not render desktop title-file-menu");
    assert!(!chrome_prod.contains("fn file_name_menu("), "chrome.rs must not keep desktop file_name_menu helper");
}

/// K0269 T12 (R12): title-bar tab-bar vs narrow title-name mode switches strictly on `NARROW_LAYOUT_WIDTH`
/// (`narrow_layout::is_narrow`), does not hide tablet tab bar or `+ ▼` behind `is_mobile_os()`, and builds
/// the `< 720px` menu exclusively through `BaseEditor::open_popup_entries` (no handwritten popups).
#[test]
fn k0269_t12_narrow_width_single_criterion_and_shared_popup_menu() {
    let root = repo_root();
    let chrome = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome.rs")).expect("read chrome.rs");
    let tab_bar = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/tab_bar.rs")).expect("read tab_bar.rs");
    let settings = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/settings.rs")).expect("read settings.rs");

    fn prod_only(s: &str) -> &str {
        s.split("#[cfg(test)]").next().unwrap_or(s)
    }
    let chrome_prod = prod_only(&chrome);
    let bar_prod = prod_only(&tab_bar);
    let settings_prod = prod_only(&settings);

    // 1. render_title_row uses narrow_layout::is_narrow (720 px) instead of is_mobile_os() to choose tab bar vs file-name button.
    let title_row_start = chrome_prod.find("pub(crate) fn render_title_row(").expect("render_title_row");
    let title_row_end = chrome_prod[title_row_start..]
        .find("pub(crate) fn title_buttons_hidden(")
        .map(|off| title_row_start + off)
        .unwrap_or(chrome_prod.len());
    let title_row_slice = &chrome_prod[title_row_start..title_row_end];
    assert!(
        title_row_slice.contains("let narrow_title = crate::narrow_layout::is_narrow(window);"),
        "render_title_row must switch on narrow_layout::is_narrow(window) (720 px)"
    );
    let narrow_start = title_row_slice.find("let narrow_title =").expect("narrow_title binding");
    let narrow_branch = &title_row_slice[narrow_start..];
    assert!(
        !narrow_branch.contains("is_mobile_os()"),
        "render_title_row center branch must not switch tab bar vs file-name tap by is_mobile_os()"
    );

    // 2. tab_bar.rs must not hide `+ ▼` behind `!is_mobile_os()` or `SINGLE_TAB_TOUCH_NEW_CONTROLS_MIN_WIDTH`,
    //    and all 3 tab-bar menus (+▼, tab context, <720px narrow title menu) must route through open_popup_entries.
    assert!(!bar_prod.contains("SINGLE_TAB_TOUCH_NEW_CONTROLS_MIN_WIDTH"), "remove 760px touch suppression for tablets");
    assert!(!bar_prod.contains("!crate::mobile_os::is_mobile_os()"), "tablets (>=720px) must keep +▼ controls");
    assert!(bar_prod.contains("open_narrow_title_tab_menu("), "tab_bar.rs must define open_narrow_title_tab_menu");
    assert!(
        bar_prod.matches("editor.open_popup_entries(").count() >= 3,
        "all 3 tab menus (+▼, right-click, <720px title tap) must delegate to BaseEditor::open_popup_entries"
    );

    // 3. settings::open_multiple_files_in_tabs enables mobile tabs without breaking desktop window mode.
    assert!(
        settings_prod.contains("if crate::mobile_os::is_mobile_os()"),
        "open_multiple_files_in_tabs must enable multi-tab on mobile OS"
    );
}
