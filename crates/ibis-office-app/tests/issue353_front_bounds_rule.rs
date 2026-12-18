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
    assert_eq!(app.matches("bounds_from_front_window(cx, document_size(cx))").count(), 1, "one caller of bounds_from_front_window: open_window_at");
    let at = app.split("fn open_window_at(").nth(1).expect("open_window_at");
    assert!(at.contains("FrontBounds::Busy if !deferred") && at.contains("cx.defer(move |cx| open_window_at("), "a lent-out front window puts the opening off, once");
    assert!(app.contains("fn open_window_sized(") && app.contains("open_window_at(remember, cascade, false, cx, setup)"), "open_window_sized is the way in to open_window_at");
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

fn non_test_code(source: &str) -> String {
    let main_part = source.split("#[cfg(all(test,").next().unwrap_or(source).split("#[cfg(test)]").next().unwrap_or(source);
    main_part.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// K0191 T32 (R9): the size of a new window is decided in ONE place. The settings' size is read in one function (`document_bounds`, which is the only reader of `app.window-bounds`' value and the only place of the
/// first-run default); no entry passes a width or bounds; the cascade takes the new window's size as an argument and never uses the front window's size for it; the start window's bounds come from one function.
#[test]
fn the_size_of_a_new_window_is_decided_in_one_place() {
    let raw = std::fs::read_to_string(crates().join("ibis-office-shell/src/app.rs")).unwrap();
    let app = non_test_code(&raw);
    assert_eq!(app.matches("remembered_bounds(cx)").count(), 1, "the settings' bounds are read in one place: document_bounds");
    assert_eq!(app.matches("1280.").count(), 1, "the first-run width is one constant");
    assert_eq!(app.matches("start_window_bounds(cx)").count(), 1, "the start window's bounds come from one function, called from open_window_at");
    assert!(!app.contains("open_window_sized(1280"), "no entry passes a width");
    let cascade = std::fs::read_to_string(crates().join("ibis-office-shell/src/window_cascade.rs")).unwrap();
    assert!(cascade.contains("pub(crate) fn cascaded(base: Rect, size: (f32, f32),"), "the cascade is given the new window's size");
    let body = cascade.split("pub(crate) fn cascaded(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(!body.contains("base.2") && !body.contains("base.3"), "the front window's size is not used for the new one");
    assert!(app.contains("let own = if remember { document_bounds(cx) } else { start_window_bounds(cx) };"), "open_window_at takes the size from the two functions");
    // The start window's width is a sum of the start view's own layout widths, not a number.
    let view = std::fs::read_to_string(crates().join("ibis-office-shell/src/start_view.rs")).unwrap();
    assert!(view.contains("pub const START_WINDOW_WIDTH: f32 = COLUMN_WIDTH + REQUEST_WIDTH + COLUMN_PADDING;"), "K0190 T6: the boundary width is made of the layout's constants");
}
