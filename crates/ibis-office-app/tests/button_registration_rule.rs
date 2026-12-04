// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 B2-08-10 (`tasks/doc/test-design/mobile-touch-batch2.md`): every button of the program is made by `chrome::action_button` / `styled_action_button`, which registers it with
//! `scenario::button_probe` (so the sweep of B2-08-01 sees it and a finger's press shows on it). A button made by hand with `Button::new(` is not seen by the sweep: a new one must go through
//! the factory, or say why not with a `// no-press-feedback: <reason>` comment on its line or the line before. The ones that are there already are listed per file in `ALLOWED` and the list
//! only shrinks (a file with fewer than listed says to lower the number; one with more fails).
//!
//! A plain search of the source, as `body_picture_rule.rs` does; the code under `tests/` and after a `#[cfg(test)]` is left out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

/// (file under `crates/`, the buttons made by hand there now). Only shrinks.
const ALLOWED: &[(&str, usize)] = &[
    ("ibis-office-docx/src/immersive_reader.rs", 4),
    ("ibis-office-pptx/src/title_buttons.rs", 1),
    ("ibis-office-shell/src/autorecover.rs", 1),
    ("ibis-office-shell/src/chrome.rs", 7),
    ("ibis-office-shell/src/chrome/number_stepper.rs", 1),
    ("ibis-office-shell/src/keyboard_toolbar.rs", 2),
    ("ibis-office-shell/src/linux_desktop.rs", 1),
    ("ibis-office-shell/src/menu_bar.rs", 1),
    ("ibis-office-shell/src/rename_file.rs", 2),
    ("ibis-office-xlsx/src/consolidate.rs", 1),
    ("ibis-office-xlsx/src/custom_format.rs", 2),
    ("ibis-office-xlsx/src/scenario_manager.rs", 2),
    ("ibis-office-xlsx/src/sheet_ui.rs", 3),
    ("ibis-office-xlsx/src/window_hide.rs", 1),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// Whether `line` makes a button by hand.
fn makes_button(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let bytes = code.as_bytes();
    code.match_indices("Button::new(").any(|(at, _)| at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_'))
}

#[test]
fn a_button_is_made_by_the_factory_that_registers_it() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let lines = production(&text);
        for (n, (_, line)) in lines.iter().enumerate() {
            if makes_button(line) {
                let said = line.contains("no-press-feedback:") || (n > 0 && lines[n - 1].1.contains("no-press-feedback:"));
                if !said {
                    let rel = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
                    *counts.entry(rel).or_default() += 1;
                }
            }
        }
    }
    let mut failures = Vec::new();
    for (file, n) in &counts {
        let allowed = ALLOWED.iter().find(|r| r.0 == file).map_or(0, |r| r.1);
        if *n > allowed {
            failures.push(format!("{file}: {n} buttons made by hand, allowed {allowed}: use `chrome::action_button` (it registers the button with `button_probe`), or `// no-press-feedback: <reason>`"));
        } else if *n < allowed {
            failures.push(format!("{file}: {n} is below the allowed {allowed}: lower the number in ALLOWED (the list only shrinks)"));
        }
    }
    for (file, allowed) in ALLOWED {
        if !counts.contains_key(*file) {
            failures.push(format!("{file}: no button made by hand left, allowed {allowed}: remove the row from ALLOWED"));
        }
    }
    assert!(failures.is_empty(), "B2-08-10:\n{}", failures.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(makes_button("    let b = Button::new(\"x\");"));
    assert!(makes_button("Button::new(id)"));
    assert!(!makes_button("    // Button::new(id)"));
    assert!(!makes_button("    let b = ActionButton::new(id);"));
    assert!(!makes_button("    let b = action_button(id);"));
}
