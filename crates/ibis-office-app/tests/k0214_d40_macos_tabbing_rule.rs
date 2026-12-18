// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0214 D40 rule test: macOS native window tabbing must stay disabled in `forks/gpui-pre-macos`
//! so custom desktop tabs never collide with AppKit native tabs or native Window-menu tab items.

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn read_fork_file(rel: &str) -> String {
    let path = repo_root().join("forks/gpui-pre-macos").join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

#[test]
fn k0214_d40_platform_disables_automatic_window_tabbing_at_startup() {
    let src = read_fork_file("src/platform.rs");
    assert!(
        src.contains("Modified by ibis inc."),
        "forks/gpui-pre-macos/src/platform.rs must carry an Apache-2.0 modification notice"
    );
    let calls = src.matches("disable_automatic_window_tabbing(").count();
    assert!(
        calls >= 2,
        "MacPlatform::new and did_finish_launching must both call disable_automatic_window_tabbing (found {calls})"
    );
}

#[test]
fn k0214_d40_window_disallows_native_tabbing_and_never_re_enables_it() {
    let src = read_fork_file("src/window.rs");
    assert!(
        src.contains("Modified by ibis inc. for ibisOffice (2026-12-13, K0214 D40)"),
        "forks/gpui-pre-macos/src/window.rs must record the K0214 D40 Apache-2.0 modification notice"
    );
    let prod = src
        .split("#[cfg(test)]")
        .next()
        .expect("production code before #[cfg(test)]");
    assert!(
        prod.contains("setAllowsAutomaticWindowTabbing(false"),
        "window.rs must set NSWindow.allowsAutomaticWindowTabbing = false"
    );
    assert!(
        prod.contains("setTabbingMode(NSWindowTabbingMode::Disallowed)"),
        "window.rs must set NSWindow.tabbingMode = NSWindowTabbingMode::Disallowed"
    );
    assert!(
        !prod.contains("setAllowsAutomaticWindowTabbing: YES")
            && !prod.contains("setAllowsAutomaticWindowTabbing(true"),
        "production code must never re-enable NSWindow.allowsAutomaticWindowTabbing"
    );
    assert!(
        !prod.contains("addTabbedWindow:"),
        "production code must never attach windows as macOS native tabs via addTabbedWindow:"
    );
}
