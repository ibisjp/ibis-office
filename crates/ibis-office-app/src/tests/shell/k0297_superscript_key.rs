// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0297: in the document screen Ctrl+Shift+= (Ctrl+Shift on the key whose Shift is `+`) is 上付き, as in Word; the zoom stays on Ctrl+wheel and the numeric keypad's `+`
//! (`tasks/doc/test-design/K0297.md`). Windows names Ctrl+Shift+= "ctrl-+" on the English and the Japanese keyboard (the keyboard layer takes the Shift off), so the scenarios
//! send that name. Word's binding, read with `Application.FindKey` on a Japanese keyboard layout: Ctrl+Shift+VK_OEM_PLUS = Superscript, Ctrl+Shift+VK_OEM_MINUS (JIS `=`)
//! = Subscript.

use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0297_t02_docx_ctrl_shift_equals_by_name_is_superscript", t02_shift_equals_by_name),
        ("shell::k0297_t03_docx_ctrl_equals_is_subscript_not_zoom", t03_equals_is_subscript),
        ("shell::k0297_t04_docx_numpad_plus_zooms_and_leaves_the_text", t04_numpad_plus_zooms),
        ("shell::k0297_t01_docx_ctrl_plus_from_windows_is_superscript_not_zoom", t01_ctrl_plus_is_superscript),
    ]
}

struct NumpadUp;
impl Drop for NumpadUp {
    fn drop(&mut self) {
        crate::shell::text_keys::set_numpad_plus_down_for_test(false);
    }
}

/// A new document with "Ab" typed and selected, at 100%.
fn typed() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.type_text("Ab");
    s.key("cmd-a");
    s.settle();
    s
}

fn superscript(s: &mut Scenario) -> bool {
    s.menu_state("docx.text.superscript").is_some_and(|(_, on)| on)
}

fn subscript(s: &mut Scenario) -> bool {
    s.menu_state("docx.text.subscript").is_some_and(|(_, on)| on)
}

/// T01 (the bug): Ctrl+Shift+= as Windows delivers it ("ctrl-+", no keypad key down) makes the selection 上付き and leaves the zoom.
fn t01_ctrl_plus_is_superscript() {
    let mut s = typed();
    let zoom = s.with(|e, _| e.current_zoom());
    s.key("cmd-+");
    assert!((s.with(|e, _| e.current_zoom()) - zoom).abs() < 0.001, "T01: Ctrl+Shift+= (\"ctrl-+\") must not zoom ({zoom} -> {})", s.with(|e, _| e.current_zoom()));
    assert!(superscript(&mut s), "T01: Ctrl+Shift+= (\"ctrl-+\") makes the selection 上付き");
    s.key("cmd-+");
    assert!(!superscript(&mut s), "T01: a second Ctrl+Shift+= takes 上付き off");
}

/// T02 (guard): the same key named with its Shift ("ctrl-shift-=", as macOS's ⇧⌘= is named) is 上付き and no zoom.
fn t02_shift_equals_by_name() {
    let mut s = typed();
    let zoom = s.with(|e, _| e.current_zoom());
    s.key("cmd-shift-=");
    assert!((s.with(|e, _| e.current_zoom()) - zoom).abs() < 0.001, "T02: no zoom");
    assert!(superscript(&mut s), "T02: \"cmd-shift-=\" is 上付き");
}

/// T03 (guard): Ctrl+= is 下付き (Word's Subscript) and no zoom.
fn t03_equals_is_subscript() {
    let mut s = typed();
    let zoom = s.with(|e, _| e.current_zoom());
    s.key("cmd-=");
    assert!((s.with(|e, _| e.current_zoom()) - zoom).abs() < 0.001, "T03: Ctrl+= must not zoom");
    assert!(subscript(&mut s), "T03: Ctrl+= is 下付き");
}

/// T04 (guard): Ctrl with the keypad's `+` (also "ctrl-+" on Windows) zooms in and does not touch the text.
fn t04_numpad_plus_zooms() {
    let _up = NumpadUp;
    let mut s = typed();
    let zoom = s.with(|e, _| e.current_zoom());
    crate::shell::text_keys::set_numpad_plus_down_for_test(true);
    s.key("cmd-+");
    crate::shell::text_keys::set_numpad_plus_down_for_test(false);
    assert!(s.with(|e, _| e.current_zoom()) > zoom + 0.01, "T04: Ctrl+keypad + zooms in");
    assert!(!superscript(&mut s), "T04: the keypad's + is not 上付き");
}
