// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The keys while a shape's text is edited (the caret, the selection, deleting, Enter, the format shortcuts), on every
//! screen that has shapes, and the keys the menus name as their shortcuts (`run_menu_shortcut`: every shortcut the menus
//! show works, not only the ones bound one by one). Characters come through the text input (`text_edit.rs`), not here.

use gpui_kit::*;

use crate::editor::BaseEditor;
use crate::format::with_format;

/// ⌘B, ⌘I or ⌘U while a shape's text is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterToggle {
    Bold,
    Italic,
    Underline,
}

/// A shortcut as the menus write it (`⌥⇧⌘↑`): its modifiers (bits: ⌘ 1, ⌃ 2, ⌥ 4, ⇧ 8) and key.
pub fn parse_shortcut(label: &str) -> Option<(u8, String)> {
    let mut bits = 0u8;
    let mut key = String::new();
    for c in label.chars() {
        match c {
            '⌘' => bits |= 1,
            '⌃' => bits |= 2,
            '⌥' => bits |= 4,
            '⇧' => bits |= 8,
            c => key.extend(c.to_uppercase()),
        }
    }
    (!key.is_empty()).then_some((bits, key))
}

/// A shortcut's modifier bits as they are compared on this OS (`mac`): off macOS the menus' ⌘ and ⌃ both stand for Ctrl (the shortcut is shown as `Ctrl+F`,
/// `i18n::localize_keys`), and so does the Super key (`platform`) pressed, as the text keys take it (`command`): they all are one bit, ⌘'s. On macOS the bits are as they are.
pub fn canonical_shortcut_bits(bits: u8, mac: bool) -> u8 {
    const COMMAND_OR_CONTROL: u8 = 1 | 2;
    if mac || bits & COMMAND_OR_CONTROL == 0 { bits } else { (bits & !COMMAND_OR_CONTROL) | 1 }
}

/// A shortcut as the menus write it (`parse_shortcut`) in the form compared with a key pressed on this OS (`shortcut_of`, both through [`canonical_shortcut_bits`]).
fn comparable(shortcut: (u8, String)) -> (u8, String) {
    (canonical_shortcut_bits(shortcut.0, cfg!(target_os = "macos")), shortcut.1)
}

/// The key pressed in the same form as [`parse_shortcut`].
pub fn shortcut_of(k: &Keystroke) -> Option<(u8, String)> {
    let m = &k.modifiers;
    let bits = u8::from(m.platform) | u8::from(m.control) << 1 | u8::from(m.alt) << 2 | u8::from(m.shift) << 3;
    let key = match k.key.as_str() {
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "enter" => "↩".to_string(),
        "backspace" => "⌫".to_string(),
        "delete" => "⌦".to_string(),
        other if !other.is_empty() => other.to_uppercase(),
        _ => return None,
    };
    Some((bits, key))
}

/// The arrow `key` pressed in text written as given (`vertical` and its kind, or turned a quarter: `sideways`, `vert` 5 400 000 and
/// `vert270` 16 200 000) as the arrow of the unturned layout that moves the caret the same way: in that layout "right" is the next
/// character and "down" the next line. Characters run down in `vert`, `eaVert` and the other vertical kinds (lines go right to left
/// in `vert`, `eaVert` and `wordArtVertRtl`, left to right in the others) and up in `vert270` (lines go left to right). Other keys
/// and horizontal text are unchanged.
pub fn text_arrow_key(vertical: bool, kind: ibis_doc_model::VerticalKind, sideways: i32, key: &str) -> &str {
    use ibis_doc_model::VerticalKind;
    if !matches!(key, "left" | "right" | "up" | "down") {
        return key;
    }
    // (characters run down, lines go from right to left)
    let (down, lines_leftward) = if vertical {
        (true, matches!(kind, VerticalKind::EastAsian | VerticalKind::WordArtRtl))
    } else if sideways == 5_400_000 {
        (true, true)
    } else if sideways == 16_200_000 {
        (false, false)
    } else {
        return key;
    };
    match key {
        "up" => if down { "left" } else { "right" },
        "down" => if down { "right" } else { "left" },
        "left" => if lines_leftward { "down" } else { "up" },
        _ => if lines_leftward { "up" } else { "down" },
    }
}

impl BaseEditor {
    /// Keys while a text is edited: the caret, selection, deleting,
    /// Enter, and the format shortcuts. Characters come through the text
    /// input (`text_edit.rs`), not here.
    pub fn on_text_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The file is being written (K0200 D7): no key changes the document until it is (the box takes the clicks).
        if self.saving.is_some() {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        // The format's own keys come first (a presentation's path being drawn, its outline's line being edited).
        if with_format!(self, text_key_early(self, event, window, cx)) {
            return;
        }
        if self.text_editing().is_none() {
            return;
        }
        let k = &event.keystroke;
        let command = k.modifiers.platform || (k.modifiers.control && !cfg!(target_os = "macos"));
        // In vertical text the arrows follow the writing: ← → change the line, ↑ ↓ the character (#210). The text is laid out as
        // horizontal text turned, so the key is turned into the one that moves that way in the unturned text.
        let key = match self.edited_body() {
            Some(body) => text_arrow_key(body.vertical, body.vertical_kind, body.sideways, k.key.as_str()),
            None => k.key.as_str(),
        };
        // PowerPoint for Windows (measured, #210): Alt+arrows do nothing; Ctrl+← → move by words and Ctrl+↑ ↓ by paragraphs (the keys of the
        // characters and of the lines, in the unturned text the arrows were turned into), selecting with Shift.
        if !cfg!(target_os = "macos") && matches!(key, "left" | "right" | "up" | "down") && (k.modifiers.alt || command) {
            cx.stop_propagation();
            if !k.modifiers.alt {
                let (chars, caret) = match (self.edited_text(), self.text_editing()) {
                    (Some(text), Some(edit)) => (text.chars().collect::<Vec<char>>(), edit.caret),
                    _ => return,
                };
                // In a paragraph that runs right to left Ctrl+Left goes on to the next word of the text and Ctrl+Right back (measured on PowerPoint 365, K0129 T71).
                let rtl = matches!(key, "left" | "right") && self.caret_marks().is_some_and(|m| m.paragraph_rtl(caret));
                let forward = matches!(key, "right" | "down") != rtl;
                let to = if matches!(key, "left" | "right") { crate::text_edit::word_start(&chars, caret, forward) } else { crate::text_edit::paragraph_boundary(&chars, caret, forward) };
                self.shape_move_caret(to, k.modifiers.shift, cx);
            }
            return;
        }
        // PowerPoint for Windows: in a table's cell Ctrl+Home and Ctrl+End do not move the caret (#210).
        if !cfg!(target_os = "macos") && matches!(key, "home" | "end") && k.modifiers.control && self.text_editing().is_some_and(|e| e.cell.is_some()) {
            cx.stop_propagation();
            return;
        }
        match key {
            "left" | "right" | "up" | "down" | "home" | "end" => {
                cx.stop_propagation();
                if matches!(key, "up" | "down") && !command {
                    self.move_caret_vertically(key, k.modifiers.shift, cx);
                } else if k.modifiers.alt && matches!(key, "left" | "right") {
                    // ⌥← ⌥→: by words.
                    let rtl = self.text_editing().is_some_and(|e| self.caret_marks().is_some_and(|m| m.paragraph_rtl(e.caret)));
                    if let Some(to) = self.word_target((key == "right") != rtl) {
                        self.shape_move_caret(to, k.modifiers.shift, cx);
                    }
                } else {
                    // ⌘← ⌘→ go to the line's start and end (⌘↑ ⌘↓ to the text's), as in any Mac text.
                    let (key, whole) = match (key, command) {
                        ("left", true) => ("home", false),
                        ("right", true) => ("end", false),
                        (key, command) => (key, command),
                    };
                    // At the edge of a box of linked text boxes, the caret goes on in the next (or the previous) box.
                    if matches!(key, "left" | "right") && !whole && !k.modifiers.shift && self.move_caret_across_boxes(key, cx) {
                        return;
                    }
                    if let Some(to) = self.caret_target(key, whole, k.modifiers.shift) {
                        self.shape_move_caret(to, k.modifiers.shift, cx);
                    }
                }
            }
            // The Mac's own ⌃D (forward delete) and ⌃H (backspace). The Emacs movement keys and ⌃K are the shared part's (`emacs_keys.rs`: they come here as the plain keys).
            "d" | "h" if crate::app::is_mac() && k.modifiers.control && !k.modifiers.platform && !k.modifiers.alt => {
                cx.stop_propagation();
                self.delete_text(key == "d", cx);
            }
            "backspace" | "delete" => {
                cx.stop_propagation();
                if k.modifiers.alt || command {
                    // ⌥⌫: a word; ⌘⌫: to the start of the line.
                    self.delete_to(key == "delete", command, cx);
                } else {
                    self.delete_text(key == "delete", cx);
                }
            }
            "enter" if k.modifiers.shift => {
                cx.stop_propagation();
                self.insert_line_break(cx);
            }
            "enter" => {
                cx.stop_propagation();
                self.shape_type_text("\n", cx);
            }
            "escape" => {
                cx.stop_propagation();
                self.end_text_edit(window, cx);
            }
            "c" | "x" if command && !k.modifiers.alt => {
                cx.stop_propagation();
                self.copy_edited_text(key == "x", cx);
            }
            "v" if command && !k.modifiers.alt => {
                cx.stop_propagation();
                self.paste_edited_text(cx);
            }
            "a" if command => {
                cx.stop_propagation();
                let len = self.edited_text().map_or(0, |t| t.chars().count());
                self.shape_move_caret(0, false, cx);
                self.shape_move_caret(len, true, cx);
                // In linked text boxes the text of all the boxes is selected.
                self.select_all_in_chain();
            }
            "b" | "i" | "u" if command => {
                cx.stop_propagation();
                let toggle = match key {
                    "b" => CharacterToggle::Bold,
                    "i" => CharacterToggle::Italic,
                    _ => CharacterToggle::Underline,
                };
                // A format whose text boxes hold its own runs (a document's) changes them by its own means.
                if !with_format!(self, toggle_text_characters(self, toggle, cx)) {
                    use ibis_doc_model::CharacterFormat;
                    match toggle {
                        CharacterToggle::Bold => self.toggle_characters(window, cx, |b, r| b.with_run(r).bold, |on| CharacterFormat { bold: Some(on), ..Default::default() }),
                        CharacterToggle::Italic => self.toggle_characters(window, cx, |b, r| b.with_run(r).italic, |on| CharacterFormat { italic: Some(on), ..Default::default() }),
                        CharacterToggle::Underline => self.toggle_characters(window, cx, |_, r| r.underline, |on| CharacterFormat { underline: Some(on), ..Default::default() }),
                    }
                }
            }
            _ => {
                // A key the menus name as their shortcut does what the menu item does.
                if self.run_menu_shortcut(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }
        }
    }

    /// The menu item whose shortcut is the key pressed (one with ⌘, ⌃ or ⌥, or a function key), run if it is
    /// enabled: every shortcut the menus show works, not only the ones bound one by one. `true` if one ran.
    pub fn run_menu_shortcut(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &k.modifiers;
        let function = k.key.len() >= 2 && k.key.starts_with('f') && k.key[1..].chars().all(|c| c.is_ascii_digit());
        if !(m.platform || m.control || m.alt || function) {
            return false;
        }
        let Some(want) = shortcut_of(k).map(comparable) else { return false };
        // The AIアシスタント's key (#229): its row is in the Window menu's サイドバー, which this scan of the classic menus does not reach.
        if self.has_document && parse_shortcut(crate::ai::panel::shortcut()).map(comparable).as_ref() == Some(&want) {
            self.toggle_ai_panel(window, cx);
            return true;
        }
        let menus = self.menus();
        let mut found = None;
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find(entries: &[crate::chrome::MenuEntry], want: &(u8, String), found: &mut Option<crate::chrome::Handler>) {
            use crate::chrome::MenuEntry;
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if found.is_none() && item.enabled() && item.shortcut.and_then(parse_shortcut).map(comparable).as_ref() == Some(want) => *found = item.handler.clone(),
                    MenuEntry::Submenu(sub) => find(&sub.items, want, found),
                    _ => {}
                }
            }
        }
        for (_, entries) in &menus.menus {
            find(entries, &want, &mut found);
        }
        match found {
            Some(handler) => {
                handler(self, window, cx);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    // (Not `use super::*`: gpui_kit's glob brings its own `test` attribute, which loops over the harness's.)
    use super::{canonical_shortcut_bits, parse_shortcut, shortcut_of};
    use gpui_kit::Keystroke;

    fn pressed(text: &str) -> (u8, String) {
        shortcut_of(&Keystroke::parse(text).unwrap()).unwrap()
    }

    fn matches(label: &str, keystroke: &str, mac: bool) -> bool {
        let (shown_bits, shown_key) = parse_shortcut(label).unwrap();
        let (bits, key) = pressed(keystroke);
        canonical_shortcut_bits(shown_bits, mac) == canonical_shortcut_bits(bits, mac) && shown_key == key
    }

    /// Off macOS a menu's ⌘F is Ctrl+F (the menu shows `Ctrl+F`); the key a person presses is Ctrl+F, not the Super key (found in the PDF viewer on Linux: the find bar
    /// opened for Super+F only).
    #[test]
    fn k0068_off_macos_a_menus_command_shortcut_is_ctrl() {
        assert!(matches("⌘F", "ctrl-f", false), "Ctrl+F is the menu's ⌘F");
        assert!(matches("⌘⇧Z", "ctrl-shift-z", false));
        assert!(matches("⌃Tab", "ctrl-tab", false), "the menu's ⌃Tab stays Ctrl+Tab");
        assert!(matches("⌘F", "super-f", false) || matches("⌘F", "cmd-f", false), "the Super key still stands for the command, as in the text keys");
        assert!(!matches("⌘F", "ctrl-shift-f", false), "Shift is a modifier of its own");
        assert!(!matches("⌘F", "alt-f", false));
        assert!(!matches("⌘F", "ctrl-g", false));
    }

    /// On macOS ⌘ is the command key and Ctrl is not it.
    #[test]
    fn k0068_on_macos_a_menus_command_shortcut_is_command() {
        assert!(matches("⌘F", "cmd-f", true));
        assert!(!matches("⌘F", "ctrl-f", true), "⌃F is not ⌘F on a Mac");
        assert!(matches("⌃Tab", "ctrl-tab", true));
    }
}

#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {
    static NUMPAD_PLUS_DOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the scenarios: the numeric keypad's `+` held down, as Windows would say it is (the keystrokes the scenarios send have no key state).
#[cfg(feature = "scenarios")]
pub fn set_numpad_plus_down_for_test(down: bool) {
    NUMPAD_PLUS_DOWN.with(|d| d.set(down));
}

/// Whether the `+` of the numeric keypad is held down (#470, found on Windows). Windows names both Ctrl+Shift+= and Ctrl with the keypad's `+`
/// "ctrl-+" (the keyboard layer takes the Shift off a shifted symbol key), and the presentation screen binds "ctrl-+" to 上付き while text is edited
/// (PowerPoint's Ctrl+Shift+=): the keypad's `+` is the zoom's on every screen, so its press is told apart by the key's own state.
pub fn numpad_plus_down() -> bool {
    #[cfg(feature = "scenarios")]
    if NUMPAD_PLUS_DOWN.with(std::cell::Cell::get) {
        return true;
    }
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_ADD};
        // The high bit: the key is down (for the message being handled, as the keyboard state of this thread has it).
        return unsafe { GetKeyState(i32::from(VK_ADD.0)) } < 0;
    }
    #[allow(unreachable_code)]
    false
}
