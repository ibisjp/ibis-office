// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The find and replace fields every screen's find panel has (the document, spreadsheet and presentation screens): the two input fields, the replace switch, and what they do with keys: the text
//! typed is searched for at once (`Change`), Enter is Next and Shift+Enter Previous (the field keeps the keys), a panel that is already open takes the keys again and selects its text.
//! What is searched and how (options, matches, replacing) is the screen's, and comes in through `FindHooks`; Escape in the field is `FormatEditor::FIND_ESCAPE` (`BaseEditor::escape_in_find`).
//! One place, so a change to the fields (a key, a focus rule, the Escape) is made once (the rule of one shared part for the three screens, `docs/rule/implimentationRule.md`).
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::editor::BaseEditor;

/// What the screen does with the keys of the fields.
#[derive(Clone, Copy)]
pub struct FindHooks {
    /// The text of the find field changed to this (the screen finds it); `same`: it is the text last searched for (the field also says "changed" when it takes the keys back after a match was shown).
    pub changed: fn(&mut BaseEditor, &str, bool, &mut Window, &mut Context<BaseEditor>),
    /// Enter (`false`) or Shift+Enter (`true`) in the find field: the next or the previous match.
    pub step: fn(&mut BaseEditor, bool, &mut Window, &mut Context<BaseEditor>),
    /// The fields hold line breaks, each shown as `LINE_BREAK_MARK` on the field's one line, and `put_line_break` puts one (the spreadsheet screen: a cell's text has
    /// them, Excel for Windows types one with Ctrl+J, #458). The document and presentation screens search within a paragraph, so a break would find nothing there.
    pub line_breaks: bool,
}

/// How a line break shows in a find field that holds them (`FindHooks::line_breaks`): the field stays one line high. ↵ is in the system's Japanese
/// fonts (Meiryo, Hiragino) and the fallback fonts of Linux.
pub const LINE_BREAK_MARK: char = '\u{21B5}';

/// The find and replace fields of a find panel.
pub struct FindFields {
    pub query: Entity<InputState>,
    pub replacement: Entity<InputState>,
    /// The panel shows the replace row too.
    pub replace_mode: bool,
    /// The match-case and whole-word switches, the two options the three screens' find panels all have (what else they search by is the screen's own).
    pub match_case: bool,
    pub whole_word: bool,
    _subscription: Subscription,
}

impl FindFields {
    /// The fields with the placeholders of the screen (`find_what`, `replace_with`: ids of the texts) and what it does with their keys.
    pub fn new(find_what: &'static str, replace_with: &'static str, hooks: FindHooks, window: &mut Window, cx: &mut Context<BaseEditor>) -> Self {
        let field = |placeholder: &'static str, window: &mut Window, cx: &mut Context<InputState>| {
            let state = InputState::new(window, cx).placeholder(crate::i18n::text(placeholder));
            if hooks.line_breaks { state.line_break_mark(LINE_BREAK_MARK) } else { state }
        };
        let query = cx.new(|cx| field(find_what, window, cx));
        let replacement = cx.new(|cx| field(replace_with, window, cx));
        let subscription = cx.subscribe_in(&query, window, move |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let text = input.read(cx).value().to_string();
                let same = text == this.last_find_query;
                this.last_find_query = text.clone();
                (hooks.changed)(this, &text, same, window, cx);
            }
            // Enter is the Next button, Shift+Enter the Previous one; the field keeps the keys for the next Enter (showing a match may have moved them).
            InputEvent::PressEnter { shift, .. } => {
                (hooks.step)(this, *shift, window, cx);
                input.update(cx, |q, cx| q.focus(window, cx));
            }
            _ => {}
        });
        Self { query, replacement, replace_mode: false, match_case: false, whole_word: false, _subscription: subscription }
    }

    /// The keys go to the find field and its text is selected (the panel was opened, or opened again).
    pub fn take_keys(&self, window: &mut Window, cx: &mut App) {
        self.query.update(cx, |q, cx| {
            q.focus(window, cx);
            q.select_all(window, cx);
        });
    }

    /// A line break where the caret is, in the field that has the keys (Ctrl+J, `FindHooks::line_breaks`). Nothing is searched for.
    ///
    /// False (nothing put) when no field has the keys or the focused one is composing with an IME: the key is the IME's then (Kotoeri's ⌃J
    /// makes the composition hiragana; #458 T21 on macOS), and the caller lets it go on (`propagate`).
    pub fn put_line_break(&self, window: &mut Window, cx: &mut App) -> bool {
        for field in [&self.query, &self.replacement] {
            if field.read(cx).focus_handle(cx).is_focused(window) {
                let composing = field.update(cx, |f, cx| gpui_kit::EntityInputHandler::marked_text_range(f, window, cx).is_some_and(|r| !r.is_empty()));
                if composing {
                    return false;
                }
                field.update(cx, |f, cx| f.insert("\n", window, cx));
                return true;
            }
        }
        false
    }

    /// The find field holds `text`.
    pub fn set_text(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.query.update(cx, |q, cx| q.set_value(text.to_string(), window, cx));
    }
}
