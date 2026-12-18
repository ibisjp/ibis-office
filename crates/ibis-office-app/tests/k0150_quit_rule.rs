// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0150 T10 (a rule): no path ends a Mac's app when its last window closes. The app ends in a few places (`cx.quit()`), each listed with its reason; the one that ends the app with its last window
//! (`quit_if_last_window_closed`) is guarded by `last_window_closed_ends_the_app()`, which is false on a Mac.

use std::path::{Path, PathBuf};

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

/// The files that end the app, and why.
const QUITS: &[(&str, &str)] = &[
    ("ibis-office-shell/src/app.rs", "ibisOffice > 終了 (quit_asking_to_save) and the last window closing (quit_if_last_window_closed, guarded: not on a Mac)"),
    ("ibis-office-shell/src/update.rs", "the restart for an update"),
    ("ibis-office-shell/src/timing.rs", "--quit-after-first-frame (the timing runs)"),
    ("ibis-office-app/src/lib.rs", "--quit-after-first-frame of a start with no file"),
];

#[test]
fn nothing_ends_a_macs_app_with_its_last_window() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut found = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if text.contains("cx.quit()") {
            found.push(rel);
        }
    }
    found.sort();
    let mut listed: Vec<String> = QUITS.iter().map(|(f, _)| f.to_string()).collect();
    listed.sort();
    assert_eq!(found, listed, "a place that ends the app is listed with its reason (K0150)");
    let app = std::fs::read_to_string(crates.join("ibis-office-shell/src/app.rs")).unwrap().replace("\r\n", "\n");
    let after = app.split("pub fn quit_if_last_window_closed").nth(1).expect("quit_if_last_window_closed");
    let body = after.split("\n}\n").next().unwrap_or(after);
    assert!(body.contains("last_window_closed_ends_the_app()"), "the last window closing ends the app only where `last_window_closed_ends_the_app()` says so");
    assert!(app.contains("!cfg!(target_os = \"macos\")"), "and it is false on a Mac");
}
