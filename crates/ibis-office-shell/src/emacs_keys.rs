// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Mac's Emacs-style text keys (K0208): ⌃A ⌃E ⌃F ⌃B ⌃N ⌃P are Home, End and the arrows, ⌃K deletes from the caret to the end of the line. One part for every place text is typed
//! into (a shape's text, a document's body, a cell and the formula bar, the fields of dialogs and panels): the key is turned into the plain keys it stands for (Cocoa's
//! `NSStandardKeyBindingResponding`: `moveToBeginningOfLine:` is the Home key's...) before any place sees it, so a place needs no code of its own and the result is the plain key's by construction.
//! ⌃K is ⇧End and Delete: the text from the caret to the end of the line is selected and deleted (at the end of the line nothing is selected and Delete takes the break); the selection is
//! never an undo step of its own, so a ⌃K is one step.

use gpui_kit::*;

use crate::editor::BaseEditor;

/// The plain keys a ⌃ key stands for, in the order they are pressed; `None` when the key is not one of the Emacs keys. Only ⌃ with the key itself: not with ⌘, ⌥ or ⇧ (⌃⇧ keys are the
/// outline's in a document), not on another OS than a Mac (Ctrl+A is Select All there), and not while an input method composes (`composing`: it has marked text): the Japanese input method
/// of a Mac uses ⌃K, ⌃J and ⌃L for katakana, hiragana and full-width letters, and ⌃F ⌃B ⌃N ⌃P for the clauses and candidates, so those keys are its own then.
pub fn plain_keys(keystroke: &Keystroke, mac: bool, composing: bool) -> Option<&'static [&'static str]> {
    let m = &keystroke.modifiers;
    if composing || !mac || !m.control || m.platform || m.alt || m.shift || m.function {
        return None;
    }
    Some(match keystroke.key.as_str() {
        "a" => &["home"],
        "e" => &["end"],
        "f" => &["right"],
        "b" => &["left"],
        "n" => &["down"],
        "p" => &["up"],
        "k" => &["shift-end", "delete"],
        _ => return None,
    })
}

/// Whether an input method of the focused field has unsettled text, asked only for an Emacs key (the question reaches the editor through the field's handler, so it is asked before the editor
/// is borrowed by the keystroke interceptor).
pub fn composing_now(keystroke: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    plain_keys(keystroke, crate::app::is_mac(), false).is_some() && window.marked_text_range(cx).is_some_and(|r| !r.is_empty())
}

impl BaseEditor {
    /// A place where text is typed has the focus: a text field (the `Input` of the shared field part), or what the format says (a document's body, a cell being edited), or a shape's text.
    fn emacs_keys_here(&self, window: &Window, cx: &App) -> bool {
        self.text_editing().is_some()
            || window.context_stack().iter().any(|c| c.contains("Input"))
            || crate::with_format!(self, text_keys_here(self, window, cx))
    }

    /// The key (from the window's keystroke interceptor) is an Emacs key where text is typed: it is taken, and the plain keys it stands for are pressed in its place (after this key's own
    /// dispatch is over: a key is never dispatched inside another). `composing`: an input method has unsettled text (`composing_now`). `true` when it was taken.
    pub fn emacs_key(&mut self, keystroke: &Keystroke, composing: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(keys) = plain_keys(keystroke, crate::app::is_mac(), composing) else {
            return false;
        };
        if !self.emacs_keys_here(window, cx) {
            return false;
        }
        window.defer(cx, move |window, cx| {
            for key in keys {
                if let Ok(k) = Keystroke::parse(key) {
                    window.dispatch_keystroke(k, cx);
                }
            }
        });
        cx.stop_propagation();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::plain_keys;
    use gpui_kit::Keystroke;

    #[test]
    fn emacs_keys_do_not_intercept_cmd_a_or_non_mac_ctrl_a() {
        let ctrl_a = Keystroke::parse("ctrl-a").unwrap();
        let cmd_a = Keystroke::parse("cmd-a").unwrap();
        let ctrl_e = Keystroke::parse("ctrl-e").unwrap();
        let ctrl_k = Keystroke::parse("ctrl-k").unwrap();

        assert_eq!(plain_keys(&ctrl_a, true, false), Some(&["home"][..]));
        assert_eq!(plain_keys(&cmd_a, true, false), None);
        assert_eq!(plain_keys(&ctrl_e, true, false), Some(&["end"][..]));
        assert_eq!(plain_keys(&ctrl_k, true, false), Some(&["shift-end", "delete"][..]));

        // Non-macOS (Windows / Linux desktop & browsers): never intercept Ctrl+A/E/K.
        assert_eq!(plain_keys(&ctrl_a, false, false), None);
        assert_eq!(plain_keys(&cmd_a, false, false), None);
        assert_eq!(plain_keys(&ctrl_e, false, false), None);
        assert_eq!(plain_keys(&ctrl_k, false, false), None);

        // IME composing: never intercept Ctrl+A/E/K.
        assert_eq!(plain_keys(&ctrl_a, true, true), None);
        assert_eq!(plain_keys(&ctrl_e, true, true), None);
        assert_eq!(plain_keys(&ctrl_k, true, true), None);
    }
}
