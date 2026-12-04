// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0134 (docs/rule/uiDesignRule.md 3): a dialog opened from a dialog is a child through the one mechanism in `shell/dialog.rs` (`open_child_dialog`, `close_child_dialog`); no screen writes
//! `dialog.parent` itself.
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target" || n == "tests") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn dialog_parent_is_written_only_in_the_shared_mechanism() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let mut found = Vec::new();
    for file in files {
        let name = file.strip_prefix(crates).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        if name.ends_with("ibis-office-shell/src/dialog.rs") || name.ends_with("ibis-office-shell/src/chrome.rs") {
            continue; // the mechanism, and the drawing of a parent that takes it out and puts it back
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("dialog.parent =") || code.contains("dialog.parent.take()") {
                found.push(format!("{name}:{}", n + 1));
            }
        }
    }
    assert!(found.is_empty(), "write `dialog.parent` only through BaseEditor::open_child_dialog / close_child_dialog: {found:?}");
}
