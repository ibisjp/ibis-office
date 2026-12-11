// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0162 addendum static rules (`tasks/doc/test-design/K0162-android-back-and-ok-keyboard.md`, A1-A4):
//! - A1: `guard_panel_actions` excludes `"::AndroidBack"` and no screen captures or intercepts `AndroidBack`.
//! - A2: `gpui-android` checks `query_accepts_text_input` after `window.dispatch_frame()`, `FormatInput` overrides `accepts_text_input`, and `gesture.rs` guards confirmation layers and open dialogs through one shared helper.
//! - A3: All modal/modeless dialog close paths across all 5 crates go through `BaseEditor::close_dialog(window, cx)` (zero direct `dialog.active = false`, `dialog = Default::default()`, or dialog-bypassing `sidebar_open = false` / field-clear closes).
//! - A4: Unit test of the A3 scanner itself.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests" || n == "target") {
                continue;
            }
            walk_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_none_or(|n| n != "tests.rs") {
            out.push(path);
        }
    }
}

/// Strip line comments, block comments, string/char literals, and `#[cfg(test)]` sections, keeping 1-based line numbers.
fn strip_non_code(src: &str) -> Vec<(usize, String)> {
    let src = src.split("#[cfg(test)]").next().unwrap_or(src);
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut block_depth = 0usize;
    let mut in_str = false;
    let mut raw_hashes: Option<usize> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                block_depth += 1;
                out.push_str("  ");
                i += 2;
            } else if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_depth -= 1;
                out.push_str("  ");
                i += 2;
            } else {
                out.push(if b == b'\n' { '\n' } else { ' ' });
                i += 1;
            }
            continue;
        }
        if let Some(hashes) = raw_hashes {
            if b == b'"' {
                let mut k = 0;
                while k < hashes && i + 1 + k < bytes.len() && bytes[i + 1 + k] == b'#' {
                    k += 1;
                }
                if k == hashes {
                    raw_hashes = None;
                    for _ in 0..=hashes {
                        out.push(' ');
                    }
                    i += 1 + hashes;
                    continue;
                }
            }
            out.push(if b == b'\n' { '\n' } else { ' ' });
            i += 1;
            continue;
        }
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(' ');
                out.push(if bytes[i + 1] == b'\n' { '\n' } else { ' ' });
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
                out.push(' ');
                i += 1;
                continue;
            }
            out.push(if b == b'\n' { '\n' } else { ' ' });
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_depth = 1;
            out.push_str("  ");
            i += 2;
            continue;
        }
        // Raw string literal: r"...", r#"..."#, br#"..."#
        if b == b'r' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_') {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] == b'#' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                raw_hashes = Some(j - (i + 1));
                for _ in i..=j {
                    out.push(' ');
                }
                i = j + 1;
                continue;
            }
        }
        if b == b'"' {
            in_str = true;
            out.push(' ');
            i += 1;
            continue;
        }
        out.push(b as char);
        i += 1;
    }

    out.lines().enumerate().map(|(idx, line)| (idx + 1, line.to_string())).collect()
}

fn compact_ws(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Scan a single source file for direct dialog state mutation bypasses (`dialog.active = false`, `dialog = Default::default()`, `dialog = DialogState::default()`).
fn scan_direct_dialog_state_bypasses(file: &str, src: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (line_no, code) in strip_non_code(src) {
        let c = compact_ws(&code);
        if c.contains("dialog.active=false")
            || c.contains("dialog=Default::default()")
            || c.contains("dialog=DialogState::default()")
            || c.contains("dialog=super::dialog::DialogState::default()")
            || c.contains("dialog=crate::dialog::DialogState::default()")
        {
            hits.push(format!("{file}:{line_no}: {}", code.trim()));
        }
    }
    hits
}

/// Scan a single dialog source file for direct `sidebar_open = false` bypasses.
fn scan_dialog_sidebar_false_bypasses(file: &str, src: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (line_no, code) in strip_non_code(src) {
        let c = compact_ws(&code);
        if c.contains("sidebar_open=false") {
            hits.push(format!("{file}:{line_no}: {}", code.trim()));
        }
    }
    hits
}

/// Extract dialog state field tails cleared in `discard_*_dialog` functions (e.g. `helper.page_setup`, `paragraph_edit`, `panels.pivot_options`).
fn extract_discard_fields(src: &str, fn_marker: &str) -> BTreeSet<String> {
    let mut fields = BTreeSet::new();
    let Some(start) = src.find(fn_marker) else { return fields };
    let Some(open_rel) = src[start..].find('{') else { return fields };
    let mut depth = 0usize;
    let mut end = start + open_rel;
    for (off, ch) in src[start + open_rel..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = start + open_rel + off;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &src[start + open_rel..end];
    for line in body.lines() {
        let code = line.split("//").next().unwrap_or("");
        if !code.contains("=>") {
            continue;
        }
        let rhs = code.split_once("=>").map(|(_, r)| r).unwrap_or("");
        for part in rhs.split(';') {
            let c = compact_ws(part);
            let target = if let Some(lhs) = c.strip_suffix("=None") {
                lhs
            } else if let Some(lhs) = c.strip_suffix("=false") {
                lhs
            } else {
                continue;
            };
            // Take the trailing `.ident(.ident)*` expression
            let expr = target.rsplit(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')).next().unwrap_or("");
            let segs: Vec<&str> = expr.split('.').filter(|s| !s.is_empty()).collect();
            if segs.len() < 2 {
                continue;
            }
            let tail = if matches!(segs[0], "state" | "self" | "s" | "p" | "merge") {
                segs[1..].join(".")
            } else {
                segs.join(".")
            };
            if matches!(tail.as_str(), "visible" | "dialog" | "editor" | "mode" | "customize" | "ai_edit" | "toolbar_search_open" | "find" | "panels.sheet_in") {
                continue;
            }
            fields.insert(tail);
        }
    }
    fields
}

/// Scan a file for dialog close/apply/cancel functions that clear one of `dialog_fields` without calling `close_dialog(`.
fn scan_dialog_field_close_bypasses(file: &str, src: &str, dialog_fields: &BTreeSet<String>) -> Vec<String> {
    let lines = strip_non_code(src);
    let mut fn_starts: Vec<(usize, String)> = Vec::new();
    for (idx, (_, code)) in lines.iter().enumerate() {
        let trimmed = code.trim_start();
        if let Some(rest) = trimmed.strip_prefix("fn ")
            .or_else(|| trimmed.strip_prefix("pub fn "))
            .or_else(|| trimmed.strip_prefix("pub(crate) fn "))
            .or_else(|| trimmed.strip_prefix("pub(super) fn "))
        {
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                fn_starts.push((idx, name));
            }
        }
    }
    fn_starts.push((lines.len(), String::new()));

    // Non-close lifecycle functions that legitimately clear other panels when opening/switching/resetting.
    let ignore_prefixes = [
        "discard_", "panel_opening", "open_", "show_", "new_", "load_", "reset_", "clear_for_",
        "close_doc_panels", "close_settings", "close_others", "sync_", "force_close_file", "enter_", "insert_shape_tile",
        "menus_of_sheet", "math_panel_context_menu_entries", "find_panel_context_menu_entries",
        "hide_workbook_window", "clear_conditional_selection", "clear_sparklines_action",
        "ungroup_selected_sparklines", "group_selected_sparklines", "panel_closed", "cancel_cell_jump",
    ];

    let mut hits = Vec::new();
    for w in fn_starts.windows(2) {
        let (s_idx, fn_name) = &w[0];
        let e_idx = w[1].0;
        if ignore_prefixes.iter().any(|p| fn_name.starts_with(p)) {
            continue;
        }
        for rel in *s_idx..e_idx {
            let (line_no, code) = &lines[rel];
            let c = compact_ws(code);
            for field in dialog_fields {
                let pat_none = format!(".{field}=None");
                let pat_false = format!(".{field}=false");
                if c.contains(&pat_none) || c.contains(&pat_false) {
                    let lo = rel.saturating_sub(2);
                    let hi = (rel + 6).min(e_idx);
                    let nearby: String = lines[lo..hi].iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n");
                    if !nearby.contains("close_dialog(") && !nearby.contains("close_child_dialog(") {
                        hits.push(format!("{file}:{line_no} [{fn_name}] clears `.{field}` without `close_dialog`: {}", code.trim()));
                    }
                }
            }
        }
    }
    hits
}

/// Non-dialog files that legitimately write `sidebar_open = false` (right panes, sidebar toggles, document reset, immersive reader).
/// Every entry is a non-dialog host/pane with its explicit reason; NO modal/modeless dialog file may be listed here.
const NON_DIALOG_SIDEBAR_FALSE: &[(&str, &str)] = &[
    ("ibis-office-shell/src/dialog.rs", "the single dialog close exit (`BaseEditor::close_dialog`)"),
    ("ibis-office-shell/src/chrome.rs", "right pane close button (`if !this.dialog_is_modal()`)"),
    ("ibis-office-shell/src/editor.rs", "document reset when loading foreign/new files"),
    ("ibis-office-shell/src/ai/panel.rs", "AI assistant right pane toggle"),
    ("ibis-office-shell/src/find.rs", "find right pane `FindEscape::Close`"),
    ("ibis-office-docx/src/borders_shading.rs", "borders & shading right pane (`sidebars.rs` Pane)"),
    ("ibis-office-docx/src/immersive_reader.rs", "collapses right sidebar when entering immersive reader"),
    ("ibis-office-docx/src/thesaurus.rs", "thesaurus right pane (`sidebars.rs` Pane)"),
    ("ibis-office-xlsx/src/accessibility_panel.rs", "accessibility right pane (`sidebars.rs` Pane)"),
    ("ibis-office-xlsx/src/lib.rs", "sidebar fallback when no pane remains open"),
    ("ibis-office-xlsx/src/machine_readability_panel.rs", "machine readability right pane (`sidebars.rs` Pane)"),
    ("ibis-office-xlsx/src/pivot_pane.rs", "pivot table fields right pane auto-sync"),
    ("ibis-office-xlsx/src/selection_pane.rs", "selection right pane (`sidebars.rs` Pane)"),
    ("ibis-office-pptx/src/accessibility_panel.rs", "accessibility right pane (`sidebars.rs` Pane)"),
];

/// A1 (R11): `guard_panel_actions` excludes `"::AndroidBack"`, and no element intercepts `AndroidBack`.
#[test]
fn k0162_a1_guard_panel_actions_excludes_android_back() {
    let dialog_rs = read("crates/ibis-office-shell/src/dialog.rs");
    let guard_start = dialog_rs.find("fn guard_panel_actions").expect("guard_panel_actions exists");
    let guard_body = &dialog_rs[guard_start..(guard_start + 3500).min(dialog_rs.len())];
    assert!(
        guard_body.contains("\"::AndroidBack\""),
        "A1: `guard_panel_actions` must exclude `\"::AndroidBack\"` so modal/confirmation dialogs do not swallow Android Back"
    );

    // No crate may intercept AndroidBack in capture_action_type or element on_action (only back_button::init global receiver).
    let crates_dir = root().join("crates");
    let mut bad = Vec::new();
    for krate in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-vsdx"] {
        let mut files = Vec::new();
        walk_rs(&crates_dir.join(krate).join("src"), &mut files);
        for file in files {
            let rel = file.strip_prefix(&crates_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "ibis-office-shell/src/back_button.rs" || rel == "ibis-office-shell/src/actions.rs" || rel == "ibis-office-shell/src/dialog.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&file).unwrap_or_default();
            for (ln, code) in strip_non_code(&src) {
                if code.contains("AndroidBack") {
                    bad.push(format!("{rel}:{ln}: {}", code.trim()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "A1: unexpected AndroidBack handler/interception outside back_button.rs: {bad:#?}");
}

/// A2 (R8, R9): Android runs `keyboard_check` after `dispatch_frame()`, `FormatInput` overrides `accepts_text_input`,
/// and `gesture.rs` guards confirmation layers and open dialogs through one shared helper.
#[test]
fn k0162_a2_android_keyboard_check_order_and_input_guard() {
    // (1) gpui-android/src/platform.rs: in `fn run`, `query_accepts_text_input` appears AFTER `window.dispatch_frame()`.
    let android_platform = read("crates/gpui-android/src/platform.rs");
    let run_start = android_platform.find("fn run(&self").expect("AndroidPlatform::run");
    let run_body = &android_platform[run_start..];
    let frame_pos = run_body.find("window.dispatch_frame()").expect("window.dispatch_frame() in run()");
    let check_pos = run_body.find("query_accepts_text_input()").expect("query_accepts_text_input() in run()");
    assert!(
        check_pos > frame_pos,
        "A2(1): `gpui-android/src/platform.rs` must check `query_accepts_text_input()` AFTER `window.dispatch_frame()` (frame_pos={frame_pos}, check_pos={check_pos})"
    );

    // (2) ibis-office-shell/src/input.rs: FormatInput implements `fn accepts_text_input`, and `accepts_text_now` guards `is_confirmation()`.
    let input_rs = read("crates/ibis-office-shell/src/input.rs");
    let impl_start = input_rs.find("impl InputHandler for FormatInput").expect("impl InputHandler for FormatInput");
    let impl_end = input_rs[impl_start..].find("\n}\n").map(|o| impl_start + o).unwrap_or(input_rs.len());
    let impl_body = &input_rs[impl_start..impl_end];
    assert!(
        impl_body.contains("fn accepts_text_input("),
        "A2(2): `impl InputHandler for FormatInput` must override `fn accepts_text_input`"
    );
    let accepts_start = input_rs.find("pub fn accepts_text_now(").expect("BaseEditor::accepts_text_now");
    let accepts_body = &input_rs[accepts_start..(accepts_start + 350).min(input_rs.len())];
    assert!(
        accepts_body.contains("is_confirmation()"),
        "A2(2): `BaseEditor::accepts_text_now` must return false while `interaction_layer().is_confirmation()`"
    );

    // (3) ibis-office-shell/src/gesture.rs: TouchPhase::Started uses one shared overlay guard helper covering modal, confirmation, and dialog bounds.
    let gesture_rs = read("crates/ibis-office-shell/src/gesture.rs");
    assert!(
        gesture_rs.contains("is_confirmation()"),
        "A2(3): `gesture.rs` must guard confirmation overlays (`interaction_layer().is_confirmation()`)"
    );
    let started_start = gesture_rs.find("TouchPhase::Started =>").expect("TouchPhase::Started");
    let ended_start = gesture_rs[started_start..].find("TouchPhase::Ended =>").map(|o| started_start + o).unwrap_or(gesture_rs.len());
    let started_body = &gesture_rs[started_start..ended_start];
    assert!(
        !started_body.contains("!self.dialog_is_modal()"),
        "A2(3): `TouchPhase::Started` must use one shared helper covering modal + confirmation + open dialog bounds instead of bare `!self.dialog_is_modal()`"
    );
}

/// A3 (R10): Zero dialog-close bypasses across all 5 crates.
#[test]
fn k0162_a3_dialog_close_unified_through_close_dialog() {
    let crates_dir = root().join("crates");
    let all_crates = ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-vsdx"];

    // (1) No `dialog.active = false` or `dialog = Default::default()` outside `dialog.rs` (and `chrome.rs` render_sidebar per-frame reset).
    let mut state_bypasses = Vec::new();
    // (2) No `sidebar_open = false` in any dialog file (only explicit non-dialog right panes / document reset).
    let mut sidebar_bypasses = Vec::new();

    for krate in all_crates {
        let mut files = Vec::new();
        walk_rs(&crates_dir.join(krate).join("src"), &mut files);
        for file in files {
            let rel = file.strip_prefix(&crates_dir).unwrap().to_string_lossy().replace('\\', "/");
            let src = std::fs::read_to_string(&file).unwrap_or_default();

            if rel != "ibis-office-shell/src/dialog.rs" && rel != "ibis-office-shell/src/chrome.rs" {
                state_bypasses.extend(scan_direct_dialog_state_bypasses(&rel, &src));
            }
            if !NON_DIALOG_SIDEBAR_FALSE.iter().any(|(allowed, _)| *allowed == rel) {
                sidebar_bypasses.extend(scan_dialog_sidebar_false_bypasses(&rel, &src));
            }
        }
    }

    // (3) No dialog close/apply/cancel handler clears a dialog state field without calling `close_dialog`.
    let mut fields_by_crate: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let shell_fields = extract_discard_fields(&read("crates/ibis-office-shell/src/dialog.rs"), "fn discard_current_dialog");
    let docx_fields = extract_discard_fields(&read("crates/ibis-office-docx/src/dialog_hooks.rs"), "fn discard_docx_dialog");
    let xlsx_fields = extract_discard_fields(&read("crates/ibis-office-xlsx/src/dialog_hooks.rs"), "fn discard_xlsx_dialog");
    let pptx_fields = extract_discard_fields(&read("crates/ibis-office-pptx/src/dialog_hooks.rs"), "fn discard_pptx_dialog");
    let mut shell_all = shell_fields;
    for f in &pptx_fields {
        if f.starts_with("shape_edit.") {
            shell_all.insert(f.clone());
        }
    }
    fields_by_crate.insert("ibis-office-shell", shell_all);
    fields_by_crate.insert("ibis-office-docx", docx_fields);
    fields_by_crate.insert("ibis-office-xlsx", xlsx_fields);
    fields_by_crate.insert("ibis-office-pptx", pptx_fields);

    let mut field_bypasses = Vec::new();
    for (krate, fields) in &fields_by_crate {
        let mut files = Vec::new();
        walk_rs(&crates_dir.join(krate).join("src"), &mut files);
        for file in files {
            let rel = file.strip_prefix(&crates_dir).unwrap().to_string_lossy().replace('\\', "/");
            if rel.ends_with("/dialog.rs") || rel.ends_with("/dialog_hooks.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&file).unwrap_or_default();
            field_bypasses.extend(scan_dialog_field_close_bypasses(&rel, &src, fields));
        }
    }

    assert!(
        state_bypasses.is_empty(),
        "A3(1): direct `dialog.active = false` / `dialog = Default::default()` outside dialog.rs ({}):\n{}",
        state_bypasses.len(),
        state_bypasses.join("\n")
    );
    assert!(
        sidebar_bypasses.is_empty(),
        "A3(2): direct `sidebar_open = false` in dialog files ({}):\n{}",
        sidebar_bypasses.len(),
        sidebar_bypasses.join("\n")
    );
    assert!(
        field_bypasses.is_empty(),
        "A3(3): dialog close/apply/cancel clears dialog state field without calling `close_dialog` ({}):\n{}",
        field_bypasses.len(),
        field_bypasses.join("\n")
    );
}

/// A4 (R10): Unit test for the A3 scanner — catches all bypass patterns and does not false-positive on comments, literals, or `close_dialog`.
#[test]
fn k0162_a4_dialog_close_scanner_catches_bypasses() {
    let bad_state = r#"
        fn close_it(&mut self) {
            self.dialog.active = false;
            this.dialog = Default::default();
            self.dialog = DialogState::default();
        }
    "#;
    assert_eq!(scan_direct_dialog_state_bypasses("fake.rs", bad_state).len(), 3);

    let bad_sidebar = r#"
        fn ok_click(&mut self) {
            this.sidebar_open = false;
        }
    "#;
    assert_eq!(scan_dialog_sidebar_false_bypasses("fake.rs", bad_sidebar).len(), 1);

    let mut fields = BTreeSet::new();
    fields.insert("helper.page_setup".to_string());
    let bad_field = r#"
        fn apply_page_setup_panel(&mut self, cx: &mut Context<Self>) {
            if let Some(s) = self.doc_state_mut() {
                s.helper.page_setup = None;
            }
            cx.notify();
        }
    "#;
    assert_eq!(scan_dialog_field_close_bypasses("fake.rs", bad_field, &fields).len(), 1);

    let good_code = r#"
        // self.dialog.active = false;
        /* this.dialog = Default::default(); this.sidebar_open = false; */
        fn apply_page_setup_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let _msg = "self.dialog.active = false; this.sidebar_open = false; s.helper.page_setup = None;";
            self.close_dialog(window, cx);
        }
        #[cfg(test)]
        mod tests {
            fn t() {
                self.dialog.active = false;
                this.sidebar_open = false;
                s.helper.page_setup = None;
            }
        }
    "#;
    assert!(scan_direct_dialog_state_bypasses("good.rs", good_code).is_empty());
    assert!(scan_dialog_sidebar_false_bypasses("good.rs", good_code).is_empty());
    assert!(scan_dialog_field_close_bypasses("good.rs", good_code, &fields).is_empty());
}
