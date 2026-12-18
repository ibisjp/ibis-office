// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! リアルタイム更新 (K0223): the one part every panel with the check box takes. A panel that has 適用 (the format pane, the
//! sort pane, the borders and shading pane, the machine readability pane, the ▼ filter panel) gives its settings key (one key
//! per screen, `{範囲}.{領域}.live-update`, kept in the settings file) and the part owns the rest: the check box row with its words,
//! reading and writing the key (ON when none is set or the value is not `0`), and the action bar: none while it is ON (every change
//! is applied as it is made), 適用 alone while it is OFF (the panel is closed by the × at its top right).
use super::control_row::ControlRow;
use super::*;

/// The words of the check box in every language (`_shell.live-update`): a panel does not word its own.
const LABEL: &str = "_shell.live-update";

/// The リアルタイム更新 of one panel, kept under `key` in the settings file.
#[derive(Clone, Copy)]
pub struct LiveUpdate {
    key: &'static str,
}

impl LiveUpdate {
    pub const fn new(key: &'static str) -> Self {
        Self { key }
    }

    /// ON unless the settings hold `0` (no value yet, an unreadable one: ON).
    pub fn is_on(&self) -> bool {
        crate::settings::get(self.key).is_none_or(|v| v.trim() != "0")
    }

    /// Remembers the choice in the settings file.
    pub fn set(&self, on: bool) {
        crate::settings::set(self.key, if on { "1" } else { "0" });
    }

    /// The check box row, the last item of the panel. `on` is what it shows now; `toggle` gets the new value (after it is kept).
    #[track_caller]
    pub fn row(&self, id: impl Into<ElementId>, on: bool, toggle: impl Fn(bool, &mut Window, &mut App) + 'static) -> ControlRow {
        self.row_wrapped(id, on, toggle, |check| check.into_any_element())
    }

    /// [`Self::row`], with the check box passed through `wrap` (a screen's scenarios note where it is painted).
    #[track_caller]
    pub fn row_wrapped(&self, id: impl Into<ElementId>, on: bool, toggle: impl Fn(bool, &mut Window, &mut App) + 'static, wrap: impl FnOnce(super::keyboard::KeyboardPart) -> AnyElement) -> ControlRow {
        let this = *self;
        checkbox_row("", [wrap(checkbox_button(id, crate::i18n::text(LABEL), on, false, move |_, w, cx| {
            this.set(!on);
            toggle(!on, w, cx);
        }))])
    }

    /// The action bar of the panel: none while ON, 適用 alone (`apply`) while OFF.
    pub fn footer(on: bool, apply: ActionDefinition) -> Option<ActionBar> {
        (!on).then(|| action_bar().action(apply))
    }

    /// K0221 R9 / K0223 typed panel footer: none while ON, primary 適用 (`{prefix}-apply`) alone while OFF.
    pub fn apply_footer(
        on: bool,
        prefix: &str,
        disabled: bool,
        on_apply: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Option<ActionBar> {
        ActionBar::panel_live_update(prefix, on, on_apply).map(|bar| bar.primary_disabled(disabled))
    }
}
