// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #382 (design: `tasks/doc/test-design/issue-382.md`): the Mac trackpad is a mouse. T2 (the table of when a touch-subtype mouse event is a finger's) and T9 (the rule on the Mac layer's source).

/// T2: the decision as a table. The touch subtype (3) is a finger's only while a direct finger is down; any other subtype never is.
#[cfg(target_os = "macos")]
#[test]
fn issue382_t2_only_a_touch_subtype_with_a_finger_down_is_a_finger() {
    use gpui_macos::touch_mouse_event_is_a_finger as finger;
    for subtype in [0i16, 1, 2, 3, 4] {
        for finger_down in [false, true] {
            let want = subtype == 3 && finger_down;
            assert_eq!(finger(subtype, finger_down), want, "subtype {subtype}, finger down {finger_down}");
        }
    }
    assert!(!finger(3, false), "the trackpad's tap-to-click (the touch subtype, no finger on the page) is the mouse's");
}

/// T9: the Mac layer decides "a finger" in one place: `subtype == NS_EVENT_SUBTYPE_TOUCH` is written in `touch_mouse_event_is_a_finger` only (with the finger-down condition on the same line), and the
/// event handler asks that function; no other code in the layer starts a touch session from the subtype alone.
#[test]
fn issue382_t9_the_subtype_alone_never_makes_a_finger() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // A checkout with `core.autocrlf` (Windows) has the file with CRLF: the line ends are made the same before the text of several lines is looked for.
    let source = std::fs::read_to_string(root.join("forks/gpui-pre-macos/src/window.rs")).expect("the Mac layer").replace("\r\n", "\n");
    let uses: Vec<&str> = source.lines().filter(|l| l.contains("NS_EVENT_SUBTYPE_TOUCH") && !l.trim_start().starts_with("//") && !l.contains("const NS_EVENT_SUBTYPE_TOUCH")).collect();
    assert_eq!(uses.len(), 1, "the subtype constant is used in one place: {uses:?}");
    assert!(uses[0].contains("finger_down"), "and there with the finger-down condition: {uses:?}");
    assert!(!source.contains("is_touch_mouse_event("), "the old subtype-only test is gone");
    assert!(source.contains("touch_mouse_event_is_a_finger(\n        mouse_event_subtype(native_event),"), "the handler asks the one function");
}
