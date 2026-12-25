// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The keys of the menu bar (menu bar redesign, stage 8; `tasks/doc/menu-redesign/implementation-spec.md` section 5): on Windows and
//! Linux only (`access_key::supported()` is the one place that says so; on macOS and in the browser nothing here runs).
//!
//! * Alt+letter opens the menu that has the letter (`MenuId::access_letter`), also one folded into the ▾ (the ▾ opens, with the
//!   folded menus in it); Alt+D opens the Draw button's menu; Alt+J goes round the coloured menus, one more at each press.
//! * F10 puts the focus on the bar: ← and → move along the bar in the order it is drawn (the static menus, the coloured menus, the ▾,
//!   then Help at the right end), ↓ or Enter opens the one the focus is on, Esc gives the focus back. The access letters are underlined
//!   while Alt is held and while the bar has the focus.
use gpui_kit::*;

use crate::access_key;
use crate::editor::BaseEditor;
use crate::menu_bar::{BarMenu, DRAW_IX, OVERFLOW_IX};
use crate::chrome::MenuId;

/// What the keys know about the bar.
#[derive(Default)]
pub struct BarKeys {
    /// Alt is held (the letters are underlined).
    pub alt_held: bool,
    /// A key was pressed while Alt was held: letting go of Alt is then not "Alt alone" (which puts the focus on the bar).
    pub(crate) alt_combo: bool,
    /// The Alt held came with Ctrl (AltGr on Windows, or Ctrl+Alt): the bar has nothing to do with it until it is let go (#455).
    pub(crate) alt_with_ctrl: bool,
    /// The window is currently inactive (switched away to another window): modifier sync events delivered before the
    /// window finishes reactivating (`WM_ACTIVATE(WA_ACTIVE)` on Windows) must not start an active "Alt alone" press (#466).
    pub(crate) window_inactive: bool,
    /// The current Alt hold was already down across window activation (Windows Alt+Tab return): suppress underline and
    /// menu-bar focus toggle until Alt is released once (#466).
    pub(crate) alt_from_activation: bool,
    /// The bar has the focus (F10): the index (into the bar's menus; `OVERFLOW_IX` for the ▾) the focus is on.
    pub focus: Option<usize>,
    /// The menu open now was opened from the bar's focus (↓, Enter or Space on a menu in bar mode): Esc closes the menu and the focus goes back to that menu's name (the bar mode
    /// goes on, as Windows' menus do: Notepad and Word); the next Esc leaves the bar mode. A menu opened by Alt+letter or the mouse is not (`None`): Esc closes it.
    pub(crate) reopen_focus: Option<usize>,
    /// The coloured menu Alt+J opened last (an index into the bar's menus), so that the next press goes to the next one.
    pub(crate) last_context: Option<usize>,
}

/// Pure transition outcome for `BarKeys::on_modifiers_changed` (shared by `BaseEditor` and unit tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AltTransition {
    NoChange,
    Redraw,
    ToggleBarFocus,
}

impl BarKeys {
    /// Updates bar key state when the OS window gains or loses active status (#466).
    /// Idempotent when called from both `cx.observe_window_activation` and frame activation sync.
    /// Returns `true` when visible bar state (underline or focus) changed.
    pub(crate) fn on_window_activation(&mut self, active: bool) -> bool {
        if self.window_inactive == !active && !(active && self.alt_held) {
            return false;
        }
        if !active {
            let had_visible = self.alt_held || self.focus.is_some() || self.reopen_focus.is_some();
            self.window_inactive = true;
            self.alt_held = false;
            self.alt_combo = false;
            self.alt_with_ctrl = false;
            self.alt_from_activation = false;
            self.focus = None;
            self.reopen_focus = None;
            had_visible
        } else {
            self.window_inactive = false;
            if self.alt_held {
                self.alt_from_activation = true;
                self.alt_held = false;
                self.alt_combo = false;
                self.alt_with_ctrl = false;
                return true;
            }
            false
        }
    }

    /// Processes a modifier change (`ModifiersChanged`). `can_activate_bar` corresponds to `BaseEditor::bar_keys_active()`.
    pub(crate) fn on_modifiers_changed(&mut self, modifiers: Modifiers, can_activate_bar: bool) -> AltTransition {
        let alt = modifiers.alt;
        // While inactive (including `WM_ACTIVATE(WA_ACTIVE)`'s synchronous modifier sync in `gpui-pre-windows/src/events.rs`
        // before async `active_status_change(true)` runs), record whether Alt is already held so releasing Alt after
        // Alt+Tab return neither flashes underlines nor activates menu bar mode (#466).
        if self.window_inactive {
            self.alt_from_activation = alt;
            self.alt_held = false;
            self.alt_combo = false;
            self.alt_with_ctrl = false;
            return AltTransition::NoChange;
        }
        if self.alt_from_activation {
            if !alt {
                self.alt_from_activation = false;
                self.alt_held = false;
                self.alt_combo = false;
                self.alt_with_ctrl = false;
                return AltTransition::Redraw;
            }
            return AltTransition::NoChange;
        }
        if alt && modifiers.control && !self.alt_with_ctrl {
            self.alt_with_ctrl = true;
            if self.alt_held == alt {
                return AltTransition::Redraw;
            }
        }
        if self.alt_held == alt {
            return AltTransition::NoChange;
        }
        self.alt_held = alt;
        if alt {
            self.alt_combo = false;
            AltTransition::Redraw
        } else if !std::mem::take(&mut self.alt_with_ctrl) && !self.alt_combo && can_activate_bar {
            AltTransition::ToggleBarFocus
        } else {
            AltTransition::Redraw
        }
    }
}

impl BaseEditor {
    /// Window gained or lost active status (`cx.observe_window_activation` and frame activation sync, #466).
    pub(crate) fn bar_window_activation_changed(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !access_key::supported() {
            return;
        }
        let changed = self.bar_keys.on_window_activation(active);
        // Close any open menu bar dropdown when switching to another window and restore editor focus for return (Word/Windows behavior, #466 T10).
        let closed_menu = if !active && self.open_menu.is_some() {
            self.close_menu(cx);
            self.focus_handle.focus(window, cx);
            true
        } else {
            false
        };
        if changed || closed_menu {
            cx.notify();
        }
    }

    /// A menu was dismissed (closed by itself): when Esc did it (`PopupMenu::dismissed_by_cancel`, which the menu says as it closes) and the menu was the one the bar's focus opened, the focus goes
    /// back to the menu's name; a click away, an item or another menu's opening do not.
    pub(crate) fn menu_dismissed_from_bar(&mut self, by_cancel: bool, cx: &mut Context<Self>) {
        let Some(at) = self.bar_keys.reopen_focus.take() else { return };
        if by_cancel {
            self.bar_keys.focus = Some(at);
            cx.notify();
        }
    }

    /// Alt went down or up (the modifiers changed): the access letters are underlined while it is down; let go with no key pressed in between
    /// ("Alt alone"), it puts the focus on the bar, or takes it away (Windows: "ALT toggles in and out of menu bar mode").
    /// AltGr is Ctrl+Alt on Windows, and one of the two is let go before the other: an Alt that was held with Ctrl at any time is not "Alt alone".
    pub(crate) fn bar_alt_changed(&mut self, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if !access_key::supported() {
            return;
        }
        match self.bar_keys.on_modifiers_changed(modifiers, self.bar_keys_active()) {
            AltTransition::NoChange => return,
            AltTransition::Redraw => {}
            AltTransition::ToggleBarFocus => {
                if self.bar_keys.focus.is_some() {
                    self.bar_keys.focus = None;
                } else if let Some(first) = self.bar_navigation(window).first().copied() {
                    // K0168 R6: Alt moving focus to the menu bar completes any active IME composition first.
                    self.commit_composition(window, cx);
                    crate::text_field_registry::commit_focused_composition(window, cx);
                    self.close_menu(cx);
                    self.bar_keys.focus = Some(first);
                }
            }
        }
        cx.notify();
    }

    /// The parts of the bar in the order they are drawn, as indices into the bar's menus (`OVERFLOW_IX` for the ▾): the visible
    /// static menus except Help, the visible coloured menus, the ▾ (when something is folded), then Help (when it shows).
    pub(crate) fn bar_navigation(&self, window: &Window) -> Vec<usize> {
        let items = self.bar_items();
        let layout = self.bar_layout(&items, window);
        let is_help = |ix: usize| matches!(items[ix].0, BarMenu::Static(MenuId::Help));
        let mut order: Vec<usize> = layout.visible.iter().copied().filter(|ix| !is_help(*ix)).collect();
        if !layout.hidden.is_empty() {
            order.push(OVERFLOW_IX);
        }
        order.extend(layout.visible.iter().copied().filter(|ix| is_help(*ix)));
        order
    }

    /// The keys of the bar are free to act: this OS has them, no dialog or message has the keys.
    fn bar_keys_active(&self) -> bool {
        // The start window has a bar too (`bar_items`): its keys work with no file open.
        access_key::supported() && !self.interaction_layer().is_confirmation() && !self.dialog_is_modal()
    }

    /// Open the menu at index `ix` of the bar's menus (a folded one through the ▾).
    fn open_bar_menu(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.bar_items();
        let layout = self.bar_layout(&items, window);
        self.bar_keys.focus = None;
        // (A menu that the focus opens says so after this call, in `bar_key_down`.)
        self.bar_keys.reopen_focus = None;
        let target = if layout.hidden.contains(&ix) { OVERFLOW_IX } else { ix };
        self.open_menu_at(target, window, cx);
        // (Set by the callers that come from the focus: see `bar_key_down`.)
    }

    /// A key press, for the bar. True when the bar took it.
    pub(crate) fn bar_key_down(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = &key.modifiers;
        // A key pressed with Alt held makes it a combination: letting go of Alt is not "Alt alone".
        if m.alt {
            self.bar_keys.alt_combo = true;
        }
        if !self.bar_keys_active() {
            return false;
        }
        let plain = !m.alt && !m.control && !m.platform && !m.shift;
        // A menu is open (Alt+letter, F10 and ↓, or a press): ← and → go along the bar to the previous and the next menu, unless the menu itself takes the
        // arrow (a submenu is selected).
        if plain && matches!(key.key.as_str(), "left" | "right") && self.bar_keys.focus.is_none() {
            let takes = self.open_menu.as_ref().is_some_and(|open| open.popup_entity().read(cx).arrow_goes_to_menu_bar());
            if takes {
                let order = self.bar_navigation(window);
                let current = self.open_menu.as_ref().map(|open| open.index());
                if let Some(position) = current.and_then(|c| order.iter().position(|ix| *ix == c)) {
                    let next = if key.key == "right" { (position + 1) % order.len() } else { (position + order.len() - 1) % order.len() };
                    self.close_menu(cx);
                    self.open_bar_menu(order[next], window, cx);
                    return true;
                }
            }
        }
        // The bar has the focus: the arrows, Enter, Esc and the letters are its; any other key gives the focus back and goes on.
        if let Some(at) = self.bar_keys.focus {
            let order = self.bar_navigation(window);
            let position = order.iter().position(|ix| *ix == at).unwrap_or(0);
            if plain {
                match key.key.as_str() {
                    "right" | "left" if !order.is_empty() => {
                        let next = if key.key == "right" { (position + 1) % order.len() } else { (position + order.len() - 1) % order.len() };
                        self.bar_keys.focus = Some(order[next]);
                        cx.notify();
                        return true;
                    }
                    "down" | "enter" | "space" => {
                        self.open_bar_menu(at, window, cx);
                        self.bar_keys.reopen_focus = Some(at);
                        return true;
                    }
                    "escape" | "f10" => {
                        self.bar_keys.focus = None;
                        cx.notify();
                        return true;
                    }
                    _ => {}
                }
            }
            // A letter (Alt let go before it, as Windows' menu bar mode takes it: Alt, then F opens File in Notepad and Word) opens the menu that has it, as
            // Alt+letter does; Esc then gives the focus back to that menu's name. A letter no menu has does nothing (Windows beeps) and is not typed.
            if !m.alt && !m.control && !m.platform {
                if let Some(letter) = single_letter(key) {
                    if self.open_menu_by_letter(letter, window, cx) {
                        self.bar_keys.reopen_focus = self.open_menu.as_ref().map(|open| open.index());
                    }
                    return true;
                }
            }
            self.bar_keys.focus = None;
            cx.notify();
        }
        if key.key == "f10" && !m.alt && !m.control && !m.platform {
            let order = self.bar_navigation(window);
            if let Some(first) = order.first().copied() {
                self.close_menu(cx);
                self.bar_keys.focus = Some(first);
                cx.notify();
                return true;
            }
            return false;
        }
        // Alt+letter.
        if m.alt && !m.control && !m.platform && !m.shift {
            let Some(letter) = single_letter(key) else { return false };
            return self.open_menu_by_letter(letter, window, cx);
        }
        false
    }

    /// Open the menu that has the access letter `letter` (Alt+letter, or the letter in the bar mode): D the Draw button's menu, J the next coloured menu (one more at
    /// each press), else the static menu with the letter (also one folded into the ▾). False when none has it.
    fn open_menu_by_letter(&mut self, letter: char, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if letter == 'd' {
            self.close_menu(cx);
            self.open_menu_at(DRAW_IX, window, cx);
            return true;
        }
        let items = self.bar_items();
        if letter == 'j' {
            // The coloured menus, one after another; with none, nothing happens.
            let contexts: Vec<usize> = items.iter().enumerate().filter(|(_, (m, _))| matches!(m, BarMenu::Context(_))).map(|(ix, _)| ix).collect();
            if contexts.is_empty() {
                return false;
            }
            let next = match self.bar_keys.last_context.and_then(|last| contexts.iter().position(|ix| *ix == last)) {
                Some(at) => contexts[(at + 1) % contexts.len()],
                None => contexts[0],
            };
            self.bar_keys.last_context = Some(next);
            self.close_menu(cx);
            self.open_bar_menu(next, window, cx);
            return true;
        }
        if let Some(ix) = items.iter().position(|(m, _)| matches!(m, BarMenu::Static(id) if id.access_letter() == Some(letter))) {
            self.close_menu(cx);
            self.open_bar_menu(ix, window, cx);
            return true;
        }
        false
    }
}

/// The key's one character, lower case (`f` for F and Shift+F), when it is a single character.
fn single_letter(key: &Keystroke) -> Option<char> {
    let mut chars = key.key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    Some(c.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alt() -> Modifiers {
        Modifiers { alt: true, ..Default::default() }
    }

    fn alt_gr() -> Modifiers {
        Modifiers { alt: true, control: true, ..Default::default() }
    }

    /// #466 T14: Windows Alt+Tab return (`WM_ACTIVATE(WA_INACTIVE)` -> sync `ModifiersChanged(alt=true)`
    /// -> async `active_status_change(true)` -> `ModifiersChanged(alt=false)`) never underlines or enters bar mode.
    #[core::prelude::v1::test]
    fn issue466_t14_alt_tab_return_suppresses_bar_focus_and_underline() {
        let mut keys = BarKeys::default();
        keys.on_window_activation(false);
        assert!(keys.window_inactive);

        // Synchronous `ModifiersChanged(alt=true)` dispatched by `gpui-pre-windows` on `WM_ACTIVATE(WA_ACTIVE)`.
        assert_eq!(keys.on_modifiers_changed(alt(), true), AltTransition::NoChange);
        assert!(!keys.alt_held, "no underline on Alt+Tab return");
        assert!(keys.alt_from_activation);

        // Asynchronous `active_status_change(true)` arrives while Alt is still down.
        assert!(!keys.on_window_activation(true));
        assert!(!keys.window_inactive);
        assert!(keys.alt_from_activation);
        assert!(!keys.alt_held);

        // User releases Alt: suppression clears without toggling menu bar focus.
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::Redraw);
        assert!(!keys.alt_from_activation);
        assert!(!keys.alt_held);
        assert_eq!(keys.focus, None);
    }

    /// #466 T14: Suppression is one-shot — a normal Alt press+release immediately after Alt+Tab return enters bar mode.
    #[core::prelude::v1::test]
    fn issue466_t14_normal_alt_alone_works_after_alt_tab_return() {
        let mut keys = BarKeys::default();
        keys.on_window_activation(false);
        keys.on_modifiers_changed(alt(), true);
        keys.on_window_activation(true);
        assert_ne!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::ToggleBarFocus);

        // Fresh Alt tap on the now-active window works normally.
        assert_eq!(keys.on_modifiers_changed(alt(), true), AltTransition::Redraw);
        assert!(keys.alt_held);
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::ToggleBarFocus);
        assert!(!keys.alt_held);
    }

    /// #466 T14: Deactivating while Alt is held or while menu bar has focus clears both cleanly; mouse return does not toggle bar.
    #[core::prelude::v1::test]
    fn issue466_t14_deactivate_clears_alt_held_and_bar_focus() {
        let mut keys = BarKeys::default();
        assert_eq!(keys.on_modifiers_changed(alt(), true), AltTransition::Redraw);
        assert!(keys.alt_held);
        assert!(keys.on_window_activation(false));
        assert!(!keys.alt_held);

        // Mouse click return (`ModifiersChanged(alt=false)` -> activate(true)).
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::NoChange);
        assert!(!keys.on_window_activation(true));
        assert!(!keys.alt_held && !keys.alt_from_activation);

        // Bar focus active when deactivating -> cleared.
        keys.focus = Some(0);
        keys.reopen_focus = Some(0);
        assert!(keys.on_window_activation(false));
        assert_eq!(keys.focus, None);
        assert_eq!(keys.reopen_focus, None);

        // Idempotency: a duplicate deactivate(false) after sync Alt=true must not erase alt_from_activation.
        keys.on_modifiers_changed(alt(), true);
        assert!(keys.alt_from_activation);
        assert!(!keys.on_window_activation(false));
        assert!(keys.alt_from_activation);
        keys.on_window_activation(true);
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::Redraw);
        assert!(!keys.alt_from_activation);
    }

    /// #466 T14: Alt+key combo and AltGr (Ctrl+Alt, #455) behavior stays intact; repeated roundtrips & fast Alt release stay clean.
    #[core::prelude::v1::test]
    fn issue466_t14_combo_altgr_and_repeated_roundtrips() {
        let mut keys = BarKeys::default();
        // Alt+key combo does not toggle bar mode.
        assert_eq!(keys.on_modifiers_changed(alt(), true), AltTransition::Redraw);
        keys.alt_combo = true;
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::Redraw);

        // AltGr (Ctrl+Alt) does not toggle bar mode even when Ctrl is released before Alt.
        assert_eq!(keys.on_modifiers_changed(alt_gr(), true), AltTransition::Redraw);
        assert_eq!(keys.on_modifiers_changed(alt(), true), AltTransition::NoChange);
        assert_eq!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::Redraw);

        // Fast release: Alt released before async `active_status_change(true)` arrives.
        keys.on_window_activation(false);
        keys.on_modifiers_changed(alt(), true);
        keys.on_modifiers_changed(Modifiers::default(), true);
        keys.on_window_activation(true);
        assert!(!keys.alt_from_activation && !keys.alt_held);

        // Repeated Alt+Tab roundtrips.
        for _ in 0..3 {
            keys.on_modifiers_changed(alt(), true);
            keys.on_window_activation(false);
            keys.on_modifiers_changed(alt(), true);
            keys.on_window_activation(true);
            assert_ne!(keys.on_modifiers_changed(Modifiers::default(), true), AltTransition::ToggleBarFocus);
            assert!(!keys.alt_held && !keys.alt_from_activation);
        }
    }
}
