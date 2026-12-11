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
