// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0191 T50 L3 (R7, design: `tasks/doc/test-design/k0191-linux-x11-bounds.md`):
//! `crates/ibis-office-shell/src/app.rs` reads client (inner) bounds via `inner_window_bounds()` at all four
//! window-bounds sites (`bounds_from_front_window`, `resize_to_document_size`, `observe_window_bounds`,
//! `on_window_should_close`), calls `window.window_bounds()` only in the single `outer - inner` delta helper
//! (`outer_target_for_window`), and never hardcodes Linux CSD shadow constants (20/40) or OS-specific padding.
use std::path::Path;

fn app_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/app.rs");
    std::fs::read_to_string(&path).expect("read ibis-office-shell/src/app.rs")
}

fn non_test_code(source: &str) -> String {
    let main_part = source.split("#[cfg(all(test,").next().unwrap_or(source).split("#[cfg(test)]").next().unwrap_or(source);
    main_part
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn fn_body<'a>(code: &'a str, signature: &str) -> &'a str {
    let after = code.split(signature).nth(1).unwrap_or_else(|| panic!("missing {signature}"));
    after.split("\n#[cfg(").next().unwrap_or(after)
}

#[test]
fn k0191_app_reads_inner_window_bounds_without_hardcoded_csd_padding() {
    let source = app_source();
    let code = non_test_code(&source);

    // 1. All four bounds-reading sites use `window.inner_window_bounds()`.
    let front = fn_body(&code, "fn bounds_from_front_window(");
    assert!(front.contains("window.inner_window_bounds()"), "bounds_from_front_window must read inner_window_bounds()");
    assert!(!front.contains("window.window_bounds()"), "bounds_from_front_window must not read window.window_bounds()");

    let resize = fn_body(&code, "pub(crate) fn resize_to_document_size(");
    assert!(resize.contains("window.inner_window_bounds()"), "resize_to_document_size must read inner_window_bounds()");
    assert!(!resize.contains("window.window_bounds()"), "resize_to_document_size must go through outer_target_for_window");
    assert!(resize.contains("outer_target_for_window("), "resize_to_document_size must convert inner target via outer_target_for_window");

    let open = code.split("fn open_window_at(").nth(1).expect("open_window_at");
    let open = open.split("pub fn open_path_in_app(").next().unwrap_or(open);
    assert!(open.matches("window.inner_window_bounds()").count() >= 2, "open_window_at (initial, observe_window_bounds) must read inner_window_bounds()");
    assert!(fn_body(&code, "fn keep_place_of_closing_window(").contains("window.inner_window_bounds()"), "the closing window's place must be read from inner_window_bounds()");
    assert!(!open.contains("window.window_bounds()"), "open_window_at must not read window.window_bounds()");

    // 2. `window.window_bounds()` is called ONLY in the single `outer - inner` delta helper.
    assert_eq!(code.matches("window.window_bounds()").count(), 1, "window.window_bounds() must appear only once in app.rs (inside outer_target_for_window)");
    let helper = fn_body(&code, "fn outer_target_for_window(");
    assert!(helper.contains("window.window_bounds()") && helper.contains("window.inner_window_bounds()"), "outer_target_for_window must compute the live outer - inner delta");

    // 3. No hardcoded Linux CSD shadow constants (20/40) or Linux-only bounds cfg branches.
    assert!(!code.contains("target_os = \"linux\""), "app.rs must not hardcode Linux-specific bounds branches");
    for forbidden in ["20.0", "40.0", "px(20", "px(40"] {
        assert!(!code.contains(forbidden), "app.rs must not hardcode CSD shadow size {forbidden}");
    }
}

/// GitHub issue #424: every way an editor's window closes keeps its size, place and display. `Window::remove_window` does not call `on_window_should_close` (the × the program draws did only the first, and 0.8.11
/// never wrote the size), so the shell removes a window in one place, `close_editor_window`; the one other call closes a start window, which has nothing to keep.
#[test]
fn issue424_every_close_of_an_editor_window_keeps_its_place() {
    let code = non_test_code(&app_source());
    assert_eq!(code.matches(".remove_window()").count(), 1, "app.rs removes a window only in close_editor_window");
    let close = fn_body(&code, "pub(crate) fn close_editor_window(");
    assert!(close.contains("keep_place_of_closing_window(") && close.contains("window.remove_window()"), "close_editor_window keeps the place, then removes the window");
    let open = code.split("fn open_window_at(").nth(1).expect("open_window_at");
    assert!(open.contains("keep_place_of_closing_window("), "the system's close (on_window_should_close) keeps the place too");
    assert!(open.contains("display_id,"), "a window is opened on the display its bounds are counted on");
    let shell = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    for (file, allowed) in [("chrome.rs", 0), ("editor.rs", 1)] {
        let text = std::fs::read_to_string(shell.join(file)).unwrap();
        let calls = text.lines().filter(|l| !l.trim_start().starts_with("//") && l.contains(".remove_window()")).count();
        assert_eq!(calls, allowed, "{file}: a window with a document is closed by crate::app::close_editor_window");
    }
}

/// K0233 T13: `app.window-state` (`WINDOW_STATE_KEY`) has ONE reader (`remembered_window_state`) and ONE writer (`write_window_state`),
/// both in `ibis-office-shell/src/app.rs`, and no entry passes a `WindowState` of its own.
#[test]
fn k0233_state_has_one_reader_and_one_writer() {
    let code = non_test_code(&app_source());
    assert_eq!(code.matches("settings::get(WINDOW_STATE_KEY)").count(), 1, "WINDOW_STATE_KEY is read in one function: remembered_window_state");
    assert_eq!(code.matches("settings::set(WINDOW_STATE_KEY,").count(), 1, "WINDOW_STATE_KEY is written in one function: write_window_state");
    assert!(!code.contains("\"app.window-state\"".repeat(2).as_str()));
    assert_eq!(code.matches("\"app.window-state\"").count(), 1, "the key literal exists only in WINDOW_STATE_KEY");
    let reader = fn_body(&code, "pub(crate) fn remembered_window_state(");
    assert!(reader.contains("settings::get(WINDOW_STATE_KEY)"), "remembered_window_state is the sole reader");
    let writer = fn_body(&code, "fn write_window_state(");
    assert!(writer.contains("settings::set(WINDOW_STATE_KEY,"), "write_window_state is the sole writer");
    // No public open_* entry accepts a WindowState argument.
    for sig in [
        "pub fn open_editor(",
        "pub fn open_start_window_with(",
        "pub fn open_window_with(",
        "pub fn open_file_window_with(",
        "pub fn open_path_in_app(",
        "pub fn open_path_from_launch(",
        "pub fn open_editor_for(",
    ] {
        let line = code.lines().find(|l| l.contains(sig)).unwrap_or_else(|| panic!("missing {sig}"));
        assert!(!line.contains("WindowState"), "{sig} must not accept WindowState");
    }
}
