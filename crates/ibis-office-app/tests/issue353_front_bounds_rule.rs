// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #353 N5 (a source rule): the bounds of the window in front are read in ONE place (`bounds_from_front_window` of `ibis-office-shell/src/app.rs`), and every way to a new window goes through
//! `open_window_at`, which puts the opening off (`cx.defer`) when that window is lent out. No entry reads the front window's bounds or passes bounds of its own.
use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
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

#[test]
fn the_front_windows_bounds_are_read_in_one_place_and_the_opening_waits_for_a_lent_out_window() {
    let app = std::fs::read_to_string(crates().join("ibis-office-shell/src/app.rs")).unwrap();
    assert_eq!(app.matches("bounds_from_front_window(cx)").count(), 1, "one caller of bounds_from_front_window: open_window_at");
    let at = app.split("fn open_window_at(").nth(1).expect("open_window_at");
    assert!(at.contains("FrontBounds::Busy if !deferred") && at.contains("cx.defer(move |cx| open_window_at("), "a lent-out front window puts the opening off, once");
    assert!(app.contains("fn open_window_sized(") && app.contains("open_window_at(width, remember, cascade, false, cx, setup)"), "open_window_sized is the way in to open_window_at");
    // Nothing outside app.rs asks a window for its bounds to place a new one, or opens a window of the editor itself.
    let mut files = Vec::new();
    for root in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-pdf", "ibis-office-app"] {
        rust_files(&crates().join(root).join("src"), &mut files);
    }
    let mut loose = Vec::new();
    for path in files {
        let name = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
        if name == "ibis-office-shell/src/app.rs" || name.contains("/tests/") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if line.contains("bounds_from_front_window") || line.contains("open_window_at(") || line.contains("open_window_sized(") {
                loose.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(loose.is_empty(), "a way to a new window that does not go through the entries of app.rs:\n{}", loose.join("\n"));
}
