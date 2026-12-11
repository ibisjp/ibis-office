// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17 (`tasks/doc/test-design/mobile-touch-batch3.md`, B3-17-19 to 23, 28, 30; `mobile-touch-batch3-item17-survey.md`): where a value is stored goes through a binding
//! (`shell/chrome/binding.rs`), not through the part. The sources are read with a plain search, as `binding_rule.rs` does. Each rule has a list of what exists now, with the reason; the list is updated only
//! downwards (a use that is not in the list fails, and a count that is lower than the list says fails too), so the migration shows as numbers going to zero.
//!
//! * R19 (B3-17-19) the settings window's sources do not make the old parts (the ones that take a value and a function apart);
//! * R20/R30 (B3-17-20, 30) the OK / Cancel dialogs are listed, each is on a `DialogDraft` or is listed as applying at once;
//! * R21 (B3-17-21) a sidebar pane's value changes go through a binding, not through a direct edit of the document;
//! * R22 (B3-17-22) the shared parts do not say where a value is stored (the settings, the document, a draft);
//! * B3-17-28 what is not a value (an operation) is not a binding: its list, with the reason;
//! * R23 (B3-17-23) every list is true: an entry that no longer matches fails.

use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(crates().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name != "target" && name != "tests" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `(file, needle, count)` that is in the source now: compared with the list in both directions.
fn compare(rule: &str, found: &[(String, String, usize)], listed: &[(&str, &str, usize, &str)]) {
    let mut worse = Vec::new();
    let mut better = Vec::new();
    for (file, needle, count) in found {
        let allowed = listed.iter().find(|(f, n, _, _)| f == file && n == needle).map_or(0, |(_, _, c, _)| *c);
        if *count > allowed {
            worse.push(format!("{file}: `{needle}` {count} (the list says {allowed})"));
        }
    }
    for (file, needle, count, reason) in listed {
        let now = found.iter().find(|(f, n, _)| f == file && n == needle).map_or(0, |(_, _, c)| *c);
        if now < *count {
            better.push(format!("{file}: `{needle}` is {now} now, the list says {count} ({reason}): lower the list"));
        }
    }
    assert!(worse.is_empty(), "{rule}: a use that is not in the list (a new field goes through a binding, K0148 item 17): {worse:#?}");
    assert!(better.is_empty(), "{rule}: the list is true (B3-17-23); it only goes down: {better:#?}");
}

const R19_NEEDLES: &[&str] = &["text_field(", "transient_text_field(", "Dropdown::new(", "checkbox_button(", "number_field(", "radio_button(", "dropdown_row(", "slider("];
const R19_FILES: &[&str] = &["ibis-office-shell/src/settings_dialog.rs", "ibis-office-shell/src/ai/settings_page.rs", "ibis-office-shell/src/settings_associations.rs", "ibis-office-shell/src/momentum_settings.rs"];
/// What the settings window makes with the old parts now (K0148 item 17 moves each to a `Binding<_, Saved>`).
const R19_LIST: &[(&str, &str, usize, &str)] = &[
    ("ibis-office-shell/src/settings_dialog.rs", "Dropdown::new(", 2, "the two font choices (FontDropdown: the formula bar's font and the CSV font) keep their own font menus; they move with the font list"),
    ("ibis-office-shell/src/settings_dialog.rs", "dropdown_row(", 2, "the same two font rows"),
    ("ibis-office-shell/src/ai/settings_page.rs", "text_field(", 4, "not yet on a binding (the key: `SealedSettingKey`)"),
    ("ibis-office-shell/src/ai/settings_page.rs", "transient_text_field(", 4, "the connection edit dialog is an OK / Cancel dialog: it moves with the dialogs (B3-17-05..08)"),
    ("ibis-office-shell/src/ai/settings_page.rs", "Dropdown::new(", 4, "the connection edit dialog (OK / Cancel): moves with the dialogs"),
    ("ibis-office-shell/src/ai/settings_page.rs", "dropdown_row(", 4, "the connection edit dialog (OK / Cancel): moves with the dialogs"),
];

/// B3-17-19: the settings window's sources (a new `settings*.rs` is one too: it is listed, or the test says so).
#[test]
fn r19_the_settings_window_does_not_make_old_parts() {
    let mut found = Vec::new();
    for file in R19_FILES {
        let text = read(file);
        for needle in R19_NEEDLES {
            let count = text.matches(needle).count();
            if count > 0 {
                found.push((file.to_string(), needle.to_string(), count));
            }
        }
    }
    compare("R19", &found, R19_LIST);
    // A new file of the settings window.
    let mut files = Vec::new();
    rust_files(&crates().join("ibis-office-shell/src"), &mut files);
    for path in files {
        let rel = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if (name.starts_with("settings") && name != "settings.rs") || rel.ends_with("/settings_page.rs") {
            assert!(R19_FILES.contains(&rel.as_str()), "{rel} is a file of the settings window: add it to R19_FILES of this test (B3-17-19)");
        }
    }
}

/// The shared parts: what they may not say. The binding itself, and `synced_field.rs` (the document's value of a pane, which is the binding's older form), are where it is said.
const R22_FILES_EXEMPT: &[&str] = &["binding.rs", "synced_field.rs"];
const R22_NEEDLES: &[&str] = &["settings::set(", ".document.", ".execute(", "draft"];
const R22_LIST: &[(&str, &str, usize, &str)] = &[
    ("ibis-office-shell/src/chrome.rs", ".execute(", 1, "not yet moved to a binding"),
    ("ibis-office-shell/src/chrome/live_update.rs", "settings::set(", 1, "ALLOWANCE ADDED (K0223): `LiveUpdate` is the one part that owns the リアルタイム更新 check box and its key (one key per panel, read ON unless `0`); a panel gives only the key (K0223 T10 forbids a panel to read or write it). It is not a field of a pane but the part's own flag; moving it to a `Binding<bool, Saved>` needs the key as a `SettingKey` in the five panels and a context in `set`, and is left to the item 17 migration"),
    ("ibis-office-shell/src/chrome.rs", "draft", 2, "words of a comment about the text field's draft (an input in progress), not the dialog's"),
];

/// B3-17-22.
#[test]
fn r22_the_shared_parts_do_not_say_where_a_value_is_stored() {
    let mut found = Vec::new();
    let mut files = Vec::new();
    rust_files(&crates().join("ibis-office-shell/src/chrome"), &mut files);
    files.push(crates().join("ibis-office-shell/src/chrome.rs"));
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if R22_FILES_EXEMPT.contains(&name.as_str()) {
            continue;
        }
        let rel = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).unwrap();
        for needle in R22_NEEDLES {
            let count = text.matches(needle).count();
            if count > 0 {
                found.push((rel.clone(), needle.to_string(), count));
            }
        }
    }
    compare("R22", &found, R22_LIST);
}

/// Sidebar panes (files named `*_panel.rs` and `*_pane.rs`) that change the document by themselves.
const R21_LIST: &[(&str, &str, usize, &str)] = &[];

/// B3-17-21.
#[test]
fn r21_a_sidebar_pane_does_not_edit_the_document_by_itself() {
    let mut found = Vec::new();
    for root in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        let mut files = Vec::new();
        rust_files(&crates().join(root).join("src"), &mut files);
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !(name.ends_with("_panel.rs") || name.ends_with("_pane.rs")) {
                continue;
            }
            let rel = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
            let text = std::fs::read_to_string(&path).unwrap();
            for needle in [".run(vec![", ".execute(", "document.apply(", "run_flow("] {
                let count = text.matches(needle).count();
                if count > 0 {
                    found.push((rel.clone(), needle.to_string(), count));
                }
            }
        }
    }
    compare("R21", &found, R21_LIST);
}

/// The OK / Cancel dialogs as they are found (a file that makes a button `*-ok` and a button `*-cancel`; the number is the `*-ok` buttons): each is on a `DialogDraft` when the migration is done,
/// or stays here as a dialog that applies at once (the reason says).
const R30_LIST: &[(&str, &str, usize, &str)] = &[
    ("ibis-office-shell/src/dialog.rs", "-ok", 3, "not yet on a `DialogDraft`"),
    ("ibis-office-shell/src/toolbar_customize.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-shell/src/comments.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-shell/src/editor.rs", "-ok", 2, "not yet on a `DialogDraft`"),
    ("ibis-office-shell/src/autocorrect.rs", "-ok", 2, "not yet on a `DialogDraft`"),
    ("ibis-office-shell/src/dicom_dialog.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-docx/src/help_panels.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/cells_dialog.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/sort_edit.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/pivot_options.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/range_field.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/window_hide.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/cell_styles.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/solver_panel.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/subtotal_dialog.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/pivot.rs", "-ok", 4, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/names_panel.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/sheet_transfer.rs", "-ok", 1, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/filter.rs", "-ok", 2, "not yet on a `DialogDraft`"),
    ("ibis-office-xlsx/src/formula_audit.rs", "-ok", 1, "not yet on a `DialogDraft`"),
];

/// B3-17-20, B3-17-30: the OK / Cancel dialogs are known (found by a search, so a new one cannot be missed), and each is migrated or listed.
#[test]
fn r30_the_ok_cancel_dialogs_are_listed() {
    let ok_id = |text: &str| -> usize {
        let mut n = 0;
        for line in text.lines() {
            // `new("something-ok"`: the id of an OK button (`ActionDefinition::new`).
            if let Some(at) = line.find("new(\"") {
                let rest = &line[at + 5..];
                if let Some(end) = rest.find('"') {
                    if rest[..end].ends_with("-ok") && rest[..end].chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                        n += 1;
                    }
                }
            }
        }
        n
    };
    let has_cancel = |text: &str| text.lines().any(|line| line.find("new(\"").is_some_and(|at| line[at + 5..].find('"').is_some_and(|end| line[at + 5..at + 5 + end].ends_with("-cancel"))));
    let mut found = Vec::new();
    for root in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-pdf"] {
        let mut files = Vec::new();
        rust_files(&crates().join(root).join("src"), &mut files);
        for path in files {
            let rel = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if has_cancel(&text) && ok_id(&text) > 0 {
                found.push((rel, "-ok".to_string(), ok_id(&text)));
            }
        }
    }
    compare("R30", &found, R30_LIST);
}

/// B3-17-28: what is not a value but an operation is not a binding (the settings window has these rows; each is here with its reason, and the list only goes down).
const NOT_A_VALUE: &[(&str, &str, &str)] = &[
    ("ibis-office-shell/src/settings_associations.rs", "the OS's default apps", "the state is the OS's (the registry, Launch Services), not a value of the settings file"),
    ("ibis-office-shell/src/update.rs", "the update check", "an operation (check now, restart), and the setting of its own that is a plain `SettingKey`"),
    ("ibis-office-shell/src/cmyk_profile.rs", "the CMYK profile", "a file chosen"),
    ("ibis-office-shell/src/font_list.rs", "the font list", "a list the user fills with files"),
];

/// B3-17-28 / B3-17-23: the list is true (each file named is there).
#[test]
fn not_a_value_list_is_true() {
    for (file, _what, _why) in NOT_A_VALUE {
        assert!(crates().join(file).exists(), "{file} is in the list of what is not a value but does not exist (B3-17-23)");
    }
}
