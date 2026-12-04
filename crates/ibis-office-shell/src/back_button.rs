// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Back of Android (K0133 item 12): one press does one thing, the topmost of
//!
//! 1. the soft keyboard is up: it is closed (nothing else moves);
//! 2. a menu, a dropdown list or a submenu is open: it is closed (a submenu: the child only, the parent stays for the next press);
//! 3. a dialog (a confirmation, a message, a settings dialog) is open: it is closed as its cancel (an OK-only message as its OK: the user's answer to Q-2);
//! 4. a file is open: back to the start window, as the ＜ of the title row does (with edits not saved it asks first);
//! 5. the start window: the app goes to the back (`moveTaskToBack`: the home screen or the app before, the process stays).
//!
//! [`BaseEditor::handle_back`] decides it from the window's state alone (the OS's layer passes the key `androidback`, `gpui-android` `ImeBridgeEvent::Back`), so the scenarios call it as the key does.

use gpui_kit::*;

use crate::dialog::InteractionLayer;
use crate::editor::BaseEditor;

/// What a Back did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackOutcome {
    /// Something was closed (or asked): the press is used up.
    Consumed,
    /// The file was closed and the start window is shown.
    ReturnedToStart,
    /// Nothing is open on the start window: the app is to go to the back.
    LeaveApp,
}

impl BaseEditor {
    /// One press of Back (see the module's docs).
    pub fn handle_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> BackOutcome {
        // 1. The soft keyboard.
        if self.soft_keyboard.visible() && self.soft_keyboard.covered() > 0.0 {
            self.hide_soft_keyboard(window, cx);
            return BackOutcome::Consumed;
        }
        // 2. Menus and lists.
        if let Some(menu) = self.open_menu.as_ref() {
            let popup = menu.popup_entity().clone();
            if popup.update(cx, |menu, cx| menu.close_submenu(cx)) {
                // The child only: the parent stays for the next press.
                cx.notify();
            } else {
                self.close_menu(cx);
            }
            return BackOutcome::Consumed;
        }
        if self.dismiss_toolbar_dropdown(window, cx) {
            return BackOutcome::Consumed;
        }
        if self.font_size_menu_open || self.zoom_menu_open {
            self.font_size_menu_open = false;
            self.set_zoom_menu_open(false, window, cx);
            cx.notify();
            return BackOutcome::Consumed;
        }
        if self.popup_takes_escape(cx) {
            // Any other popup (a colour palette, a pane's list) closes with Escape, sent after this update (the key goes through the window's own dispatch).
            window.defer(cx, |window, cx| {
                window.dispatch_keystroke(Keystroke::parse("escape").expect("a key"), cx);
            });
            return BackOutcome::Consumed;
        }
        // 3. Dialogs.
        if self.back_closes_dialog(window, cx) {
            return BackOutcome::Consumed;
        }
        // 4. The file.
        if self.has_document {
            self.back_to_start(window, cx);
            return if self.has_document { BackOutcome::Consumed } else { BackOutcome::ReturnedToStart };
        }
        // 5. The start window.
        BackOutcome::LeaveApp
    }

    /// Closes the topmost dialog as its cancel; whether there was one.
    fn back_closes_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.interaction_layer() {
            InteractionLayer::External => self.close_office_path_confirm_dialog(cx),
            InteractionLayer::Save => self.close_save_confirm_dialog(cx),
            InteractionLayer::FileChanged => {
                self.dismiss_external_update_if_open(cx);
            }
            InteractionLayer::CommentDelete => {
                self.comment_delete = None;
                cx.notify();
            }
            InteractionLayer::Alert => self.dismiss_alert(cx),
            InteractionLayer::Ask => self.answer_ask(false, cx),
            InteractionLayer::About => self.dismiss_about(cx),
            InteractionLayer::Message => self.dismiss_panel_message(cx),
            InteractionLayer::Settings | InteractionLayer::SheetRange | InteractionLayer::Document => {
                if !self.dialog_is_modal() {
                    return false;
                }
                if !self.dialog.esc_blocked {
                    self.close_dialog(window, cx);
                }
            }
        }
        true
    }
}
