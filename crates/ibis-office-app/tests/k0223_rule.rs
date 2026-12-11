// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0223 (tasks/doc/test-design/k0223-live-update.md) T10 and T11, looked for in the source: リアルタイム更新 is ONE shared part
//! (`ibis-office-shell`'s `chrome/live_update.rs`). A screen does not make its own check box for it, does not read or write its key in the settings
//! itself, and does not decide itself that the action bar is gone while it is on.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The code of the screens (the format crates) without their tests.
fn screens() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for krate in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        walk(&root().join("crates").join(krate).join("src"), &mut files);
    }
    files.into_iter().map(|p| {
        let all = std::fs::read_to_string(&p).unwrap_or_default();
        let code = all.split("#[cfg(test)]").next().unwrap_or_default().to_string();
        (p, code)
    }).collect()
}

fn about_live(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.contains("live_update") || l.contains("live-update") || l.contains("realtime") || l.contains("real_time")
}

/// T10: no screen makes the check box (`checkbox_button`) of it, and none reads or writes its key in the settings (`settings::get` / `settings::set`).
#[test]
fn t10_a_screen_does_not_make_its_own_live_update_box_or_settings() {
    let mut found = Vec::new();
    for (path, code) in screens() {
        for (n, line) in code.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if about_live(line) && (line.contains("checkbox_button(") || line.contains("settings::get(") || line.contains("settings::set(")) {
                found.push(format!("{}:{}", path.display(), n + 1));
            }
        }
    }
    assert!(found.is_empty(), "the shared part (shell chrome::LiveUpdate) does it: {found:?}");
}

/// T11: no screen writes `(!live).then(` itself (the action bar gone while it is on): `LiveUpdate::footer` does.
#[test]
fn t11_a_screen_does_not_decide_the_action_bar_of_live_update() {
    let mut found = Vec::new();
    for (path, code) in screens() {
        for (n, line) in code.lines().enumerate() {
            let t = line.replace(' ', "");
            let l = t.to_ascii_lowercase();
            if l.contains("(!live)") && l.contains(".then(") || l.contains("(!realtime)") && l.contains(".then(") {
                found.push(format!("{}:{}", path.display(), n + 1));
            }
        }
    }
    assert!(found.is_empty(), "LiveUpdate::footer does it: {found:?}");
}

/// T12 (the part): ON gives no bar, OFF gives the one with 適用 alone.
#[test]
fn t12_the_part_is_in_one_file_with_footer_and_row() {
    let source = std::fs::read_to_string(root().join("crates/ibis-office-shell/src/chrome/live_update.rs")).unwrap();
    assert!(source.contains("(!on).then("), "no bar while on");
    assert!(source.contains("pub fn row("), "the row");
}
