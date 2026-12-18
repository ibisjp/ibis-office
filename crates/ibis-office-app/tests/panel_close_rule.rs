// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 2026-12-10 (the user): a panel without a × is not made, and every panel's × is one part. `chrome::panel_close_button` (`chrome/panel.rs`) is the only ×: it has no flag that leaves it out
//! (two parameters: the editor and what it does), one id (`panel-close`), one size. The hosts that show a panel (the right pane, a dialog, the left and bottom panes) call it; this test lists
//! them all, so a new host, or a panel drawn by a host that does not, fails here until it is listed and has the ×.
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "tests" && name != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn sources() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    files
        .into_iter()
        .map(|f| (f.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&f).unwrap_or_default()))
        .filter(|(name, _)| !name.contains("/src/tests/") && !name.ends_with("_tests.rs") && !name.contains("/forks/"))
        .collect()
}

/// Every host of a panel: the file that draws it and why. A pane or dialog of any screen is drawn by one of these.
const HOSTS: &[(&str, &str)] = &[
    ("ibis-office-shell/src/chrome.rs", "the right pane (every format's sidebar panel, the AIアシスタント)"),
    ("ibis-office-shell/src/dialog.rs", "every dialog (modal and modeless), the settings dialog"),
    ("ibis-office-docx/src/lib.rs", "the navigation pane (left; 見出し・ページ・結果)"),
    ("ibis-office-pptx/src/thumbnails.rs", "the slide list (left; thumbnails, outline, the master view's list)"),
    ("ibis-office-pptx/src/notes.rs", "the notes pane (bottom)"),
];

#[test]
fn the_close_button_is_one_part_with_no_way_to_leave_it_out() {
    let all = sources();
    let panel = &all.iter().find(|(n, _)| n == "ibis-office-shell/src/chrome/panel.rs").expect("chrome/panel.rs").1;
    let signature = panel.lines().find(|l| l.contains("pub fn panel_close_button(")).expect("panel_close_button is defined");
    // The parameters: the editor and the handler; no flag (bool, Option<bool>, visibility, hide) that could leave the × out.
    assert!(signature.contains("editor: &WeakEntity<BaseEditor>, place: PanelPlace, close: Option<Handler>") && !signature.contains("bool"), "panel_close_button takes only the editor, the place (an enum of where it is drawn) and the handler: {signature}");
    // No other × of a panel: the old ids and a hand-made close box in a host.
    for (name, text) in &all {
        for old in ["sidebar-close", "settings-dialog-close", "docx-nav-close", "notes-pane-close"] {
            assert!(!text.contains(&format!("\"{old}\"")), "{name}: the id {old} is the old per-host × (use chrome::panel_close_button, the id panel-close)");
        }
    }
}

#[test]
fn every_host_of_a_panel_draws_the_close_button() {
    let all = sources();
    for (host, what) in HOSTS {
        let text = &all.iter().find(|(n, _)| n == host).unwrap_or_else(|| panic!("{host} ({what}) is gone: update the list")).1;
        assert!(text.contains("panel_close_button("), "{host} ({what}) draws a panel without the ×");
    }
    // The callers of the part are exactly the hosts.
    let mut callers: Vec<&str> = all.iter().filter(|(n, t)| t.contains("panel_close_button(") && !n.ends_with("chrome/panel.rs")).map(|(n, _)| n.as_str()).collect();
    callers.sort();
    let mut want: Vec<&str> = HOSTS.iter().map(|(h, _)| *h).collect();
    want.sort();
    assert_eq!(callers, want, "a new caller of panel_close_button is a new host: list it in HOSTS (and say what it draws)");
}

/// A panel's title is drawn only by a host in the list (`panel_title(` is what writes it), so a panel cannot be shown by a new frame that has no ×.
#[test]
fn a_panel_title_is_drawn_only_by_a_listed_host() {
    let all = sources();
    for (name, text) in &all {
        if name.ends_with("chrome/panel.rs") {
            continue;
        }
        if text.lines().any(|l| l.trim_start().starts_with("//") == false && l.contains("panel_title(") && !l.contains("fn panel_title")) {
            assert!(HOSTS.iter().any(|(h, _)| h == name), "{name} draws a panel title but is not a listed host of a panel (it needs the ×: chrome::panel_close_button)");
        }
    }
}

/// Every left and bottom pane of the tables is drawn by a listed host (the right ones are all drawn by the right pane, the dialogs by the dialog frame).
#[test]
fn every_left_and_bottom_pane_of_the_tables_has_its_host() {
    let all = sources();
    let hosts = [("sidebar.navigation", "ibis-office-docx/src/lib.rs"), ("sidebar.thumbnails", "ibis-office-pptx/src/thumbnails.rs"), ("sidebar.notes", "ibis-office-pptx/src/notes.rs")];
    let mut found = Vec::new();
    for (name, text) in &all {
        if !name.ends_with("/src/sidebars.rs") || name.contains("ibis-office-shell") {
            continue;
        }
        for line in text.lines().filter(|l| l.contains("sidebar_def!(")) {
            let id = line.split('"').nth(1).unwrap_or("");
            let slot_not_right = line.contains(", Left,") || line.contains(", Bottom,");
            if slot_not_right {
                found.push(id.to_string());
                let host = hosts.iter().find(|(i, _)| *i == id).unwrap_or_else(|| panic!("the pane {id} is on the left or the bottom and has no host in this test: add it with its file"));
                assert!(HOSTS.iter().any(|(h, _)| *h == host.1), "{id}: the host {} is not listed", host.1);
            }
        }
    }
    found.sort();
    assert_eq!(found, vec!["sidebar.navigation", "sidebar.notes", "sidebar.thumbnails"]);
}

/// Strip comments, string literals, and `#[cfg(test)]` sections from Rust source while preserving 1-based line numbers.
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
        if b == b'r' && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')) {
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

/// K0229 P03: PDF and Visio screens have no sidebar table, so K0229 covers the three document screens (DOCX, XLSX, PPTX).
#[test]
fn k0229_p03_pdf_and_vsdx_have_no_sidebar_table() {
    let all = sources();
    let pdf = &all.iter().find(|(n, _)| n == "ibis-office-pdf/src/editor.rs").expect("pdf/src/editor.rs").1;
    let vsdx = &all.iter().find(|(n, _)| n == "ibis-office-vsdx/src/editor.rs").expect("vsdx/src/editor.rs").1;
    assert!(pdf.contains("sidebars: empty_menus()") || pdf.contains("sidebars: &[]"), "P03: PDF screen gained a sidebar table — add it to K0229 P02/P04/P14");
    assert!(vsdx.contains("sidebars: &[]") || vsdx.contains("sidebars: empty_menus()"), "P03: Visio screen gained a sidebar table — add it to K0229 P02/P04/P14");
    assert!(!all.iter().any(|(n, _)| n == "ibis-office-pdf/src/sidebars.rs" || n == "ibis-office-vsdx/src/sidebars.rs"), "P03: unexpected sidebars.rs in pdf/vsdx");
}

/// K0229 P11: every call to `finish_dialog_close` / `finish_child_or_dialog_close` across all crates is a dialog exit,
/// never a panel's Apply/OK/Cancel action. The exact set of call files is locked here.
#[test]
fn k0229_p11_finish_dialog_close_callers_are_dialog_exits_only() {
    let all = sources();
    let mut hits: Vec<String> = Vec::new();
    for (name, text) in &all {
        if !name.starts_with("ibis-office-") {
            continue;
        }
        for (ln, code) in strip_non_code(text) {
            let trimmed = code.trim();
            if trimmed.starts_with("pub fn finish_dialog_close") || trimmed.starts_with("pub fn finish_child_or_dialog_close") {
                continue;
            }
            if code.contains("finish_dialog_close(") || code.contains("finish_child_or_dialog_close(") {
                hits.push(format!("{name}:{ln}: {trimmed}"));
            }
        }
    }
    let allowed_files: &[&str] = &[
        "ibis-office-docx/src/dialog_hooks.rs",
        "ibis-office-shell/src/cmyk_profile.rs",
        "ibis-office-shell/src/color_picker_dialog.rs",
        "ibis-office-shell/src/dialog.rs",
        "ibis-office-shell/src/font_setup_dialog.rs",
        "ibis-office-xlsx/src/chart_series.rs",
        "ibis-office-xlsx/src/dialog_hooks.rs",
        "ibis-office-xlsx/src/names_panel.rs",
        "ibis-office-xlsx/src/pivot_fields.rs",
    ];
    let mut actual_files: Vec<String> = hits.iter().map(|h| h.split(':').next().unwrap().to_string()).collect();
    actual_files.sort();
    actual_files.dedup();
    let want: Vec<String> = allowed_files.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(
        actual_files, want,
        "P11: finish_dialog_close / finish_child_or_dialog_close callers changed — ensure no panel Apply/OK/Cancel calls it with false:\n{}",
        hits.join("\n")
    );
    // None of the callers passes literal `false` directly.
    for h in &hits {
        let c = compact_ws(h);
        assert!(
            !c.contains("finish_dialog_close(false,") && !c.contains("finish_child_or_dialog_close(false,"),
            "P11: direct literal `false` passed to finish_dialog_close: {h}"
        );
    }
}

/// K0229 P12: every `sidebar_open = false` write in production code is locked to the exact approved set:
/// the shared top-right × (`chrome.rs::close_right_pane`), the single dialog terminal (`dialog.rs::finish_dialog_close`),
/// document reset, immersive reader entry, dialog-end fallback, pivot auto-hide on deselect, and menu/toolbar toggles.
#[test]
fn k0229_p12_sidebar_open_false_writes_are_locked() {
    let all = sources();
    let mut found: Vec<(String, usize, String)> = Vec::new();
    for (name, text) in &all {
        if !name.starts_with("ibis-office-") {
            continue;
        }
        for (ln, code) in strip_non_code(text) {
            if compact_ws(&code).contains("sidebar_open=false") {
                found.push((name.clone(), ln, code.trim().to_string()));
            }
        }
    }
    let expected: &[(&str, usize, &str)] = &[
        ("ibis-office-docx/src/immersive_reader.rs", 1, "collapses right sidebar on entering immersive reader"),
        ("ibis-office-pptx/src/master_view.rs", 1, "restores closed right-pane state on master page switch when pane was closed (K0251)"),
        ("ibis-office-shell/src/chrome.rs", 2, "shared top-right × button (`close_right_pane`: empty-stack branches, K0251)"),
        ("ibis-office-shell/src/editor.rs", 1, "document reset when loading foreign/new files"),
        ("ibis-office-xlsx/src/pivot_pane.rs", 1, "pivot fields auto-hide when leaving pivot range (2026-12-11 user decision 3)"),
        ("ibis-office-xlsx/src/selection_pane.rs", 1, "selection pane menu/toolbar toggle (`toggle_xlsx_selection_pane`)"),
    ];
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (file, _, _) in &found {
        *counts.entry(file.clone()).or_default() += 1;
    }
    let mut want: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for &(file, count, _) in expected {
        want.insert(file.to_string(), count);
    }
    assert_eq!(
        counts, want,
        "P12: `sidebar_open = false` sites changed — panels must close only via `close_right_pane` (top-right ×):\n{found:#?}"
    );
}

/// K0229 P13: shared right-pane panel host (`chrome/panel.rs`) structurally strips any cancel action from panel footers,
/// and no resident `Pane` panel function creates a `dialog_cancel_definition` or `ActionButtonKind::Cancel` or `_shell.cancel`
/// outside an explicit `.modal_named(...)` child dialog branch.
#[test]
fn k0229_p13_panel_host_strips_cancel_and_pane_functions_have_no_cancel() {
    let all = sources();
    let panel_rs = &all.iter().find(|(n, _)| n == "ibis-office-shell/src/chrome/panel.rs").expect("chrome/panel.rs").1;
    assert!(
        panel_rs.contains("without_panel_cancels"),
        "P13: chrome/panel.rs must structurally strip cancel buttons in right-pane panel footers"
    );
    // Extract every Pane function named in the three sidebars.rs files.
    let mut pane_fns: Vec<String> = Vec::new();
    for (name, text) in &all {
        if !name.ends_with("/src/sidebars.rs") || name.contains("ibis-office-shell") {
            continue;
        }
        for line in text.lines().filter(|l| l.contains("sidebar_def!(") && l.contains(", Pane,")) {
            let Some(after) = line.split("panels: &[").nth(1) else { continue };
            let Some(inside) = after.split(']').next() else { continue };
            for part in inside.split('"').skip(1).step_by(2) {
                if !part.is_empty() {
                    pane_fns.push(part.to_string());
                }
            }
        }
    }
    assert!(pane_fns.len() >= 40, "P13: expected >= 40 Pane panel functions, got {}", pane_fns.len());
    // Panels that return a `.modal_named(...)` / `.modeless_named(...)` dialog in the same function:
    // - `tab_row_child_panel`, `tab_child_panel`: child modal dialogs of tabs
    // - `pivot_panel`: `create`/`change_source`/`move_pivot` are wrapped in `.modal_named("pivot_panel")`; fields pane has no cancel
    // - `watch_window_panel`: modeless dialog + modal `watch_editor`
    let modal_branch_fns = ["tab_row_child_panel", "tab_child_panel", "pivot_panel", "watch_window_panel"];
    let mut violations = Vec::new();
    for fn_name in &pane_fns {
        if modal_branch_fns.contains(&fn_name.as_str()) {
            continue;
        }
        let needle = format!("fn {fn_name}(");
        for (file, text) in &all {
            let Some(start) = text.find(&needle) else { continue };
            let Some(brace_rel) = text[start..].find('{') else { continue };
            let mut depth = 0usize;
            let mut end = start + brace_rel;
            for (off, ch) in text[start + brace_rel..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = start + brace_rel + off + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let body = &text[start..end];
            if body.contains("dialog_cancel_definition") || body.contains("_shell.cancel") || body.contains("ActionButtonKind::Cancel") {
                violations.push(format!("{file}::{fn_name}"));
            }
        }
    }
    assert!(violations.is_empty(), "P13: Pane panel functions contain cancel actions: {violations:?}");
}

/// K0229 P14: the sidebar tables cover every format's sidebars and the K0229 scenario test enumerates directly from `sidebars::of(kind)`.
#[test]
fn k0229_p14_sidebars_table_rows_match_enumeration() {
    let all = sources();
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (name, text) in &all {
        if !name.ends_with("/src/sidebars.rs") || name.contains("ibis-office-shell") {
            continue;
        }
        let n = text.lines().filter(|l| l.contains("sidebar_def!(")).count();
        counts.insert(name.as_str(), n);
    }
    assert_eq!(counts.len(), 3, "P14: expected 3 format sidebar tables (docx, xlsx, pptx): {counts:?}");
    for (name, n) in &counts {
        assert!(*n >= 15, "P14: {name} has unexpectedly few sidebar_def! rows: {n}");
    }
    let scenario_src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/shell/k0229_panel_close.rs"),
    )
    .expect("P14: k0229_panel_close.rs exists");
    assert!(
        scenario_src.contains("sidebars::of(kind)"),
        "P14: K0229 scenarios must enumerate panels directly from `sidebars::of(kind)` so any new row is automatically covered"
    );
}

/// K0222 T02 (design `tasks/doc/test-design/K0222-panel-close-button.md`):
/// Guard against bypassing `chrome::panel_close_button` by drawing a hand-rolled close `×` (`icon("close", ...)` or a button
/// labelled `"✕"` / `"×"`) inside any host or panel file.
///
/// Design D1 (non-panel chrome explicitly outside K0222):
/// - `ibis-office-vsdx/src/editor.rs` (`vsdx-palette`): permanent stencil tool palette with no close toggle (if it ever becomes
///   collapsible, add it to `HOSTS` and `PanelPlace`).
/// - `ibis-office-pdf/src/editor.rs` (`pdf-find-close`): floating canvas find bar, not a sidebar/dialog panel frame.
/// - `ibis-office-docx/src/immersive_reader.rs` (`imm-close-btn`): full-screen immersive reader exit button.
#[test]
fn k0222_t02_no_hand_rolled_panel_close_x() {
    let all = sources();

    // 1. Direct `icon("close", ...)` element rendering is strictly locked to the one shared `panel_close_button` and the
    //    pill-shaped mode-exit button (`close_mode_button` in chrome.rs).
    let mut direct_close_icons: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    // 2. Hand-rolled `×` / `✕` button labels or clickable children are strictly locked to non-panel row-delete / clear-filter
    //    / no-fill indicators listed below.
    let mut glyph_buttons: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();

    for (name, text) in &all {
        if !name.starts_with("ibis-office-") {
            continue;
        }
        let prod = text.split("#[cfg(test)]").next().unwrap_or(text);
        for line in prod.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("icon(\"close\",") {
                *direct_close_icons.entry(name.clone()).or_default() += 1;
            }
            if trimmed.contains(".label(\"✕\")")
                || trimmed.contains(".label(\"×\")")
                || trimmed.contains(".label(text(\"×\"))")
                || trimmed.contains(".label(text(\"✕\"))")
                || trimmed.contains(".child(\"✕\")")
                || trimmed.contains(".child(\"×\")")
            {
                *glyph_buttons.entry(name.clone()).or_default() += 1;
            }
        }
    }

    let expected_direct_icons: std::collections::BTreeMap<String, usize> = [
        ("ibis-office-shell/src/chrome.rs", 1),       // `close_mode_button` (red pill button for exiting full-screen/master/web modes)
        ("ibis-office-shell/src/chrome/panel.rs", 1), // THE one `panel_close_button`
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(
        direct_close_icons, expected_direct_icons,
        "K0222 T02: unexpected direct `icon(\"close\", ...)` — panels must use `chrome::panel_close_button`"
    );

    let expected_glyph_buttons: std::collections::BTreeMap<String, usize> = [
        ("ibis-office-docx/src/help_panels.rs", 1),       // custom document property row delete button
        ("ibis-office-pptx/src/properties_panel.rs", 1),  // custom presentation property row delete button
        ("ibis-office-shell/src/chrome.rs", 1),           // color palette "no fill" swatch indicator
        ("ibis-office-shell/src/replace_fonts.rs", 2),    // font substitution & embedded-font row remove buttons
        ("ibis-office-xlsx/src/properties_panel.rs", 1),  // custom workbook property row delete button
        ("ibis-office-xlsx/src/query_editor.rs", 2),      // query step & parameter row delete buttons
        ("ibis-office-xlsx/src/slicer_view.rs", 1),       // slicer clear-filter indicator
        ("ibis-office-xlsx/src/timeline_view.rs", 1),     // timeline clear-filter indicator
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(
        glyph_buttons, expected_glyph_buttons,
        "K0222 T02: unexpected hand-rolled `×`/`✕` button — panels must use `chrome::panel_close_button`"
    );
}
