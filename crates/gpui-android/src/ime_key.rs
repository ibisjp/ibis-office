// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a key event the soft keyboard's input connection (`sendKeyEvent`) is given types (K0148: the number pad of a field of numbers sends its digits as key events, not as `commitText`, and they
//! were dropped). No dependency: the scenarios on a computer include this file (`tests/shell/ime_key.rs`), as the crate is Android's only.

/// The keys the app takes before the keyboard app does (`View.onKeyPreIme`, K0354), as the app's keystroke: Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y. Gboard undoes and redoes by itself what it typed: the key
/// never came to the app, and the letters it typed last were put in once more. While text is being composed (`composing`) they are the keyboard app's: what it composes is its own.
pub fn chord_before_ime(key_code: i32, ctrl: bool, shift: bool, alt: bool, meta: bool, composing: bool) -> Option<&'static str> {
    if !ctrl || alt || meta || composing {
        return None;
    }
    // KEYCODE_Y is 53, KEYCODE_Z is 54.
    match (key_code, shift) {
        (54, false) => Some("ctrl-z"),
        (54, true) => Some("ctrl-shift-z"),
        (53, false) => Some("ctrl-y"),
        _ => None,
    }
}

/// The text of the key `key_code` (Android's `KeyEvent.KEYCODE_*`) whose character with the meta state is `unicode` (`KeyEvent.getUnicodeChar`, 0 for none): the digits (also those of the number pad,
/// whatever the NumLock), the number pad's signs, and any other key that has a character as it is; `None` for a key that has none (the arrows, shift…) or a dead accent.
pub fn text_for_key(key_code: i32, unicode: i32) -> Option<String> {
    // KEYCODE_0..9 are 7..=16, KEYCODE_NUMPAD_0..9 are 144..=153.
    let fixed = match key_code {
        7..=16 => Some((b'0' + (key_code - 7) as u8) as char),
        144..=153 => Some((b'0' + (key_code - 144) as u8) as char),
        154 => Some('/'),
        155 => Some('*'),
        156 => Some('-'),
        157 => Some('+'),
        158 => Some('.'),
        159 => Some(','),
        161 => Some('='),
        162 => Some('('),
        163 => Some(')'),
        _ => None,
    };
    if let Some(c) = fixed {
        return Some(c.to_string());
    }
    // A dead accent has the high bit set; a control character is not text.
    if unicode < 0x20 || unicode == 0x7f {
        return None;
    }
    char::from_u32(unicode as u32).map(|c| c.to_string())
}
