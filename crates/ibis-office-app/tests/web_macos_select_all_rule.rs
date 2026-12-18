// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Regression guard for Web macOS text input keybindings (design: `tasks/doc/test-design/web-macos-select-all.md`, T03):
//! `gpui-base` `Input` and `TextView` keybindings must choose macOS vs non-macOS shortcuts at runtime via `crate::is_macos()`
//! (matching `ibis-office-shell::web::is_mac()`), never hard-coding `#[cfg(target_os = "macos")]` around `cmd-a` / `ctrl-a`.

use std::path::Path;

fn read_root(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let start = src.find(signature).unwrap_or_else(|| panic!("missing `{signature}`"));
    let rest = &src[start..];
    let mut depth = 0usize;
    let mut opened = false;
    for (i, ch) in rest.char_indices() {
        match ch {
            '{' => {
                depth += 1;
                opened = true;
            }
            '}' => {
                depth -= 1;
                if opened && depth == 0 {
                    return &rest[..=i];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed `{signature}`");
}

#[test]
fn web_macos_select_all_rule() {
    for (path, label) in [
        ("forks/gpui-base/src/input/base/state.rs", "Input"),
        ("forks/gpui-base/src/text/state.rs", "TextView"),
    ] {
        let src = read_root(path);
        let init = fn_body(&src, "pub(crate) fn init(cx: &mut App)");
        assert!(init.contains("crate::is_macos()"), "{label} ({path}): init must pass runtime `crate::is_macos()`");
        assert!(!init.contains("target_os = \"macos\""), "{label} ({path}): init must not branch on compile-time `target_os = \"macos\"`");

        let bindings = fn_body(&src, "pub fn keybindings(is_mac: bool)");
        assert!(
            !bindings.contains("target_os = \"macos\""),
            "{label} ({path}): keybindings() must not branch on compile-time `target_os = \"macos\"` (breaks wasm32 on macOS browsers)"
        );
        assert!(
            bindings.contains("\"cmd-a\"") && bindings.contains("\"ctrl-a\""),
            "{label} ({path}): keybindings() must define both cmd-a and ctrl-a branches"
        );
    }

    // Both runtime macOS predicates (gpui-base and ibis-office-shell::web) must inspect navigator.platform and navigator.userAgent for "Mac".
    let base_lib = read_root("forks/gpui-base/src/lib.rs");
    let base_is_mac = fn_body(&base_lib, "pub fn is_macos() -> bool");
    assert!(
        base_is_mac.contains("target_family = \"wasm\"")
            && base_is_mac.contains("\"platform\"")
            && base_is_mac.contains("\"userAgent\"")
            && base_is_mac.contains("\"Mac\""),
        "gpui-base::is_macos() must check navigator.platform and navigator.userAgent for \"Mac\" on wasm32"
    );

    let shell_web = read_root("crates/ibis-office-shell/src/web.rs");
    let shell_is_mac = fn_body(&shell_web, "pub fn is_mac() -> bool");
    assert!(
        shell_is_mac.contains("\"platform\"") && shell_is_mac.contains("\"userAgent\"") && shell_is_mac.contains("\"Mac\""),
        "ibis-office-shell::web::is_mac() must match gpui-base::is_macos()"
    );
}

fn has_binding(bindings: &[gpui_kit::KeyBinding], stroke: &str, action_name: &str) -> bool {
    let expected = gpui_kit::Keystroke::parse(stroke).unwrap();
    bindings.iter().any(|b| {
        b.action().name() == action_name
            && b.keystrokes().len() == 1
            && b.keystrokes()[0].inner().key == expected.key
            && b.keystrokes()[0].inner().modifiers == expected.modifiers
    })
}

/// T01: `Input` context keybindings match runtime `is_mac = true` / `false`.
#[test]
fn web_macos_input_keybindings_match_runtime_platform() {
    use gpui_base::input::{
        Copy, Cut, Enter, MoveEnd, MoveHome, MoveToEnd, MoveToNextWord, MoveToPreviousWord, MoveToStart, Paste, Redo, SelectAll, SelectToEndOfLine, SelectToNextWordEnd, SelectToPreviousWordStart, SelectToStartOfLine, Undo,
    };
    use gpui_kit::Action as _;

    let mac = gpui_base::input::keybindings(true);
    for (stroke, action) in [
        ("cmd-a", SelectAll.name()),
        ("cmd-c", Copy.name()),
        ("cmd-x", Cut.name()),
        ("cmd-v", Paste.name()),
        ("cmd-z", Undo.name()),
        ("cmd-shift-z", Redo.name()),
        ("cmd-left", MoveHome.name()),
        ("cmd-right", MoveEnd.name()),
        ("shift-cmd-left", SelectToStartOfLine.name()),
        ("shift-cmd-right", SelectToEndOfLine.name()),
        ("alt-left", MoveToPreviousWord.name()),
        ("alt-right", MoveToNextWord.name()),
        ("alt-shift-left", SelectToPreviousWordStart.name()),
        ("alt-shift-right", SelectToNextWordEnd.name()),
        ("cmd-up", MoveToStart.name()),
        ("cmd-down", MoveToEnd.name()),
        ("ctrl-a", MoveHome.name()),
        ("ctrl-e", MoveEnd.name()),
        ("cmd-enter", Enter { secondary: true, shift: false }.name()),
    ] {
        assert!(has_binding(&mac, stroke, action), "T01 is_mac=true must bind {stroke} -> {action}");
    }
    assert!(!has_binding(&mac, "ctrl-a", SelectAll.name()), "T01 is_mac=true must not bind ctrl-a -> SelectAll");

    let non_mac = gpui_base::input::keybindings(false);
    for (stroke, action) in [
        ("ctrl-a", SelectAll.name()),
        ("ctrl-c", Copy.name()),
        ("ctrl-x", Cut.name()),
        ("ctrl-v", Paste.name()),
        ("ctrl-z", Undo.name()),
        ("ctrl-y", Redo.name()),
        ("ctrl-left", MoveToPreviousWord.name()),
        ("ctrl-right", MoveToNextWord.name()),
        ("ctrl-enter", Enter { secondary: true, shift: false }.name()),
    ] {
        assert!(has_binding(&non_mac, stroke, action), "T01 is_mac=false must bind {stroke} -> {action}");
    }
    assert!(!has_binding(&non_mac, "ctrl-a", MoveHome.name()), "T01 is_mac=false must not bind ctrl-a -> MoveHome");
    assert!(!has_binding(&non_mac, "cmd-a", SelectAll.name()), "T01 is_mac=false must not bind cmd-a -> SelectAll");
}

/// T02: `TextView` context keybindings match runtime `is_mac = true` / `false`.
#[test]
fn web_macos_text_view_keybindings_match_runtime_platform() {
    use gpui_base::input::{Copy, SelectAll};
    use gpui_kit::Action as _;

    let mac = gpui_base::text::keybindings(true);
    assert!(has_binding(&mac, "cmd-a", SelectAll.name()), "T02 is_mac=true cmd-a -> SelectAll");
    assert!(has_binding(&mac, "cmd-c", Copy.name()), "T02 is_mac=true cmd-c -> Copy");
    assert!(!has_binding(&mac, "ctrl-a", SelectAll.name()), "T02 is_mac=true must not bind ctrl-a -> SelectAll");
    assert!(!has_binding(&mac, "ctrl-c", Copy.name()), "T02 is_mac=true must not bind ctrl-c -> Copy");

    let non_mac = gpui_base::text::keybindings(false);
    assert!(has_binding(&non_mac, "ctrl-a", SelectAll.name()), "T02 is_mac=false ctrl-a -> SelectAll");
    assert!(has_binding(&non_mac, "ctrl-c", Copy.name()), "T02 is_mac=false ctrl-c -> Copy");
    assert!(!has_binding(&non_mac, "cmd-a", SelectAll.name()), "T02 is_mac=false must not bind cmd-a -> SelectAll");
    assert!(!has_binding(&non_mac, "cmd-c", Copy.name()), "T02 is_mac=false must not bind cmd-c -> Copy");
}
