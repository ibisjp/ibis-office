// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0115 (W02): the startup check of the セットアップ dialog (`font_setup_dialog::start`) does not wait before it reads the list of
//! fonts, and the app and the tests take the same path. A wait of 5 s in the app and of 200 ms in the tests (told apart by `cfg!`)
//! let the tests pass while the app waited; this reads the source, as `clock_rule.rs` does, so that the two cannot come apart again.
//! The retries of the dialog (30 s when a window has something else open, 50 ms until the window has drawn) are not that wait.

use std::path::PathBuf;

fn source() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/font_setup_dialog.rs");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The code of `start_with_options` (the body that `start` delegates to without waiting), comments left out.
fn start_body(src: &str) -> String {
    let start_from = src.find("pub fn start(").expect("pub fn start");
    let start_rest = &src[start_from..];
    let start_end = start_rest.find("\n}\n").expect("the end of start") + 3;
    let wrapper = &start_rest[..start_end];
    assert!(wrapper.contains("start_with_options("), "start must delegate immediately to start_with_options:\n{wrapper}");
    assert!(!wrapper.contains("timer(") && !wrapper.contains("from_secs") && !wrapper.contains("from_millis"), "start wrapper must not wait:\n{wrapper}");

    let from = src.find("pub fn start_with_options(").expect("pub fn start_with_options");
    let rest = &src[from..];
    let end = rest.find("\n}\n").expect("the end of start_with_options") + 3;
    rest[..end].lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

#[test]
fn start_reads_the_list_with_no_wait_before_it() {
    let body = start_body(&source());
    // Where the list is read is the first thing the task does: no timer before it.
    let task = &body[body.find("cx.spawn").expect("the task")..];
    let before_read = &task[..task.find("load_entries").expect("the list is read")];
    assert!(!before_read.contains("timer("), "a timer before the list is read:\n{before_read}");
    assert!(!before_read.contains("from_secs") && !before_read.contains("from_millis"), "a wait before the list is read:\n{before_read}");
}

#[test]
fn the_app_and_the_tests_take_the_same_path() {
    let body = start_body(&source());
    // The one test-only branch of `start` is the guard that keeps the tests off the internet unless a local list is named.
    for (n, line) in body.lines().enumerate() {
        if line.contains("cfg!(") {
            panic!("start line {}: a branch on cfg! (the app and the tests must take the same path): {line}", n + 1);
        }
    }
    let waits: Vec<&str> = body.lines().filter(|l| l.contains("from_secs(") || l.contains("from_millis(")).collect();
    for w in &waits {
        assert!(w.contains("from_secs(30)") || w.contains("from_millis(50)"), "a wait other than the retries: {w}");
    }
}
