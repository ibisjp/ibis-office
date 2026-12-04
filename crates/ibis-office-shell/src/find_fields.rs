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
}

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
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::text(find_what)));
        let replacement = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::text(replace_with)));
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

    /// The find field holds `text`.
    pub fn set_text(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.query.update(cx, |q, cx| q.set_value(text.to_string(), window, cx));
    }
}
