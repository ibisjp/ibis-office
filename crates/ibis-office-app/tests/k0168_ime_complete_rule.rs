// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0168 rule tests (design: `tasks/doc/test-design/K0168-ime-complete-on-focus-move.md`, T1 & T2):
//! - T1 (R3): Each OS fork exposes one `complete_ime_composition` entry on `PlatformWindow` using its
//!   official IME API (Windows `CPS_COMPLETE` with `CPS_CANCEL` removed, macOS `NSTextInputContext`,
//!   Linux X11 `ResetIc` / Wayland `text_input_v3` reset), and application crates never call OS IME
//!   APIs directly or reference the obsolete `discard_marked_text`.
//! - T2 (R2): No IME completion path synthesizes an Enter key event (`KeyDown` + `"enter"` / `VK_RETURN`).

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn read_text(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn walk_rs_production(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            walk_rs_production(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Strip single-line `//` comments for code-level checks (keeps string literals intact).
fn strip_line_comment(line: &str) -> &str {
    // Only strip `//` outside string literals so URLs or doc strings do not mislead.
    let mut in_str = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Extract the body of a Rust function starting at a line containing `signature`.
fn extract_fn_body(source: &str, signature: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines.iter().position(|l| l.contains(signature))?;
    let mut depth = 0i32;
    let mut started = false;
    let mut body = String::new();
    for line in &lines[start..] {
        let code = strip_line_comment(line);
        body.push_str(line);
        body.push('\n');
        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
        if code.contains('{') {
            started = true;
        }
        if started && depth <= 0 {
            return Some(body);
        }
    }
    None
}

/// Detect forbidden direct OS IME calls or obsolete `discard_marked_text` calls in app crates.
fn find_forbidden_app_ime_calls(source: &str) -> Vec<(usize, String)> {
    const FORBIDDEN: [&str; 4] = [
        "ImmNotifyIME",
        "discardMarkedText",
        "discard_marked_text",
        "CPS_CANCEL",
    ];
    source
        .lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let code = strip_line_comment(line);
            FORBIDDEN
                .iter()
                .find(|needle| code.contains(*needle))
                .map(|needle| (idx + 1, format!("{needle}: {}", line.trim())))
        })
        .collect()
}

/// Detect synthetic Enter key creation/dispatch inside an IME completion function body (T2).
fn find_synthetic_enter_in_body(body: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let lowered = body.to_ascii_lowercase();
    let has_key_synthesis = lowered.contains("keydown")
        || lowered.contains("keystroke::parse")
        || lowered.contains("dispatch_keystroke")
        || lowered.contains("sendinput")
        || lowered.contains("postmessage")
        || lowered.contains("vk_return");
    if !has_key_synthesis {
        return hits;
    }
    for line in body.lines() {
        let code = strip_line_comment(line).to_ascii_lowercase();
        if code.contains("\"enter\"")
            || code.contains("vk_return")
            || code.contains("keystroke::parse(\"enter\")")
            || (code.contains("keydown") && code.contains("enter"))
        {
            hits.push(line.trim().to_string());
        }
    }
    hits
}

#[test]
fn k0168_rule_self_tests() {
    // T1 negative/positive self-tests.
    let bad_app = "fn f() {\n    ImmNotifyIME(ctx, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);\n    window.discard_marked_text();\n}\n";
    assert_eq!(find_forbidden_app_ime_calls(bad_app).len(), 2, "must detect direct OS IME and old discard calls");
    let comment_only = "// Previously called discard_marked_text / ImmNotifyIME\nwindow.complete_ime_composition();\n";
    assert!(find_forbidden_app_ime_calls(comment_only).is_empty(), "comments and new API must pass");

    // T2 negative/positive self-tests.
    let bad_enter = "fn complete_ime_composition() {\n    let ev = PlatformInput::KeyDown(KeyDownEvent { key: \"enter\" });\n}\n";
    assert!(!find_synthetic_enter_in_body(bad_enter).is_empty(), "must detect synthetic KeyDown enter");
    let bad_vk = "fn complete_ime_composition() {\n    SendInput(VK_RETURN);\n}\n";
    assert!(!find_synthetic_enter_in_body(bad_vk).is_empty(), "must detect VK_RETURN");
    let good_fn = "fn complete_ime_composition() {\n    ImmNotifyIME(*ctx, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);\n}\n";
    assert!(find_synthetic_enter_in_body(good_fn).is_empty(), "official ImmNotifyIME must pass");
}

#[test]
fn k0168_t1_one_os_api_hook_per_fork_and_no_direct_calls_in_crates() {
    // 1. gpui-pre defines `complete_ime_composition` and removed `discard_marked_text`.
    let platform_rs = read_text("forks/gpui-pre/src/platform.rs");
    assert_eq!(
        platform_rs.matches("fn complete_ime_composition(&self) -> Option<String>").count(),
        1,
        "gpui-pre/src/platform.rs must define PlatformWindow::complete_ime_composition once"
    );
    assert!(
        !platform_rs.lines().any(|l| strip_line_comment(l).contains("fn discard_marked_text")),
        "gpui-pre/src/platform.rs must not keep fn discard_marked_text"
    );

    // 2. Windows fork: one `fn complete_ime_composition` on WindowsWindow, using `CPS_COMPLETE`, and no `CPS_CANCEL` / `discard_ime_composition`.
    let win_window = read_text("forks/gpui-pre-windows/src/window.rs");
    let win_events = read_text("forks/gpui-pre-windows/src/events.rs");
    assert_eq!(
        win_window.matches("fn complete_ime_composition(&self) -> Option<String>").count(),
        1,
        "gpui-pre-windows/src/window.rs must implement PlatformWindow::complete_ime_composition once"
    );
    let win_body = extract_fn_body(&win_events, "pub(crate) fn complete_ime_composition(")
        .expect("gpui-pre-windows/src/events.rs must define complete_ime_composition");
    assert!(
        win_body.contains("ImmNotifyIME") && win_body.contains("NI_COMPOSITIONSTR") && win_body.contains("CPS_COMPLETE"),
        "Windows complete_ime_composition must call ImmNotifyIME(..., NI_COMPOSITIONSTR, CPS_COMPLETE, 0)"
    );
    assert!(
        !win_events.lines().any(|l| strip_line_comment(l).contains("CPS_CANCEL")),
        "Windows events.rs must not use CPS_CANCEL on focus movement"
    );
    assert!(
        !win_events.lines().any(|l| strip_line_comment(l).contains("discard_ime_composition")),
        "Windows events.rs must not keep discard_ime_composition"
    );

    // 3. macOS fork: one `fn complete_ime_composition` using `NSTextInputContext::discardMarkedText`.
    let mac_window = read_text("forks/gpui-pre-macos/src/window.rs");
    assert_eq!(
        mac_window.matches("fn complete_ime_composition(&self) -> Option<String>").count(),
        1,
        "gpui-pre-macos/src/window.rs must implement PlatformWindow::complete_ime_composition once"
    );
    let mac_body = extract_fn_body(&mac_window, "fn complete_ime_composition(&self) -> Option<String>")
        .expect("macOS complete_ime_composition body");
    assert!(
        mac_body.contains("NSTextInputContext") && mac_body.contains("discardMarkedText"),
        "macOS complete_ime_composition must invoke NSTextInputContext discardMarkedText"
    );
    assert!(
        !mac_window.lines().any(|l| strip_line_comment(l).contains("fn discard_marked_text")),
        "gpui-pre-macos/src/window.rs must not keep fn discard_marked_text"
    );

    // 4. Linux fork: one `fn complete_ime_composition` in X11 and one in Wayland.
    let x11_window = read_text("forks/gpui-pre-linux/src/linux/x11/window.rs");
    let x11_client = read_text("forks/gpui-pre-linux/src/linux/x11/client.rs");
    let wl_window = read_text("forks/gpui-pre-linux/src/linux/wayland/window.rs");
    let wl_client = read_text("forks/gpui-pre-linux/src/linux/wayland/client.rs");
    assert_eq!(
        x11_window.matches("fn complete_ime_composition(&self) -> Option<String>").count(),
        1,
        "X11Window must implement complete_ime_composition once"
    );
    assert!(
        x11_client.contains("pub fn complete_ime_composition(&self)") && x11_client.contains("Request::ResetIc"),
        "X11 client must expose complete_ime_composition via XIM ResetIc"
    );
    assert!(
        !x11_client.lines().any(|l| strip_line_comment(l).contains("handle_ime_unmark()")),
        "X11 client must not call handle_ime_unmark() on button press before MouseDown reaches the app (K0168)"
    );
    assert_eq!(
        wl_window.matches("fn complete_ime_composition(&self) -> Option<String>").count(),
        1,
        "WaylandWindow must implement complete_ime_composition once"
    );
    let wl_body = extract_fn_body(&wl_client, "pub fn complete_ime_composition(&self) -> Option<String>")
        .expect("Wayland client complete_ime_composition body");
    assert!(
        wl_body.contains("text_input.disable()") && wl_body.contains("text_input.enable()"),
        "Wayland complete_ime_composition must reset zwp_text_input_v3"
    );

    // 5. Application crates (`crates/`) must never call OS IME APIs directly or use obsolete `discard_marked_text`.
    let crates_dir = repo_root().join("crates");
    let mut files = Vec::new();
    walk_rs_production(&crates_dir, &mut files);
    let mut violations = Vec::new();
    let mut app_complete_callers = Vec::new();
    for path in files {
        let src = fs::read_to_string(&path).unwrap_or_default();
        for (line_no, msg) in find_forbidden_app_ime_calls(&src) {
            violations.push(format!("{}:{}: {msg}", path.display(), line_no));
        }
        if src.lines().any(|l| strip_line_comment(l).contains(".complete_ime_composition()")) {
            let rel = path
                .strip_prefix(repo_root())
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            app_complete_callers.push(rel);
        }
    }
    assert!(
        violations.is_empty(),
        "forbidden OS IME call or obsolete discard_marked_text in crates/:\n{}",
        violations.join("\n")
    );
    app_complete_callers.sort();
    assert_eq!(
        app_complete_callers,
        vec![
            "crates/ibis-office-shell/src/input.rs",
            "crates/ibis-office-shell/src/keyboard_toolbar.rs",
        ],
        "only the shell's unified IME commit/end hooks may call window.complete_ime_composition()"
    );
}

#[test]
fn k0168_t2_no_synthetic_enter_key_in_ime_completion_paths() {
    let targets = [
        ("crates/ibis-office-shell/src/keyboard_toolbar.rs", "pub fn commit_composition("),
        ("crates/ibis-office-shell/src/input.rs", "pub fn end_ime_session("),
        ("forks/gpui-base/src/input/base/state.rs", "pub fn enter_composition("),
        ("forks/gpui-pre-windows/src/events.rs", "pub(crate) fn complete_ime_composition("),
        ("forks/gpui-pre-macos/src/window.rs", "fn complete_ime_composition(&self) -> Option<String>"),
        ("forks/gpui-pre-linux/src/linux/x11/client.rs", "pub fn complete_ime_composition(&self)"),
        ("forks/gpui-pre-linux/src/linux/wayland/client.rs", "pub fn complete_ime_composition(&self) -> Option<String>"),
    ];
    for (file, sig) in targets {
        let src = read_text(file);
        let body = extract_fn_body(&src, sig)
            .unwrap_or_else(|| panic!("could not extract `{sig}` from {file}"));
        let hits = find_synthetic_enter_in_body(&body);
        assert!(
            hits.is_empty(),
            "T2 violation: synthetic Enter key found in {file} ({sig}): {hits:?}"
        );
    }
}
