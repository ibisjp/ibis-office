// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Back of Android (K0133 item 12): one press does one thing, the topmost of
//!
//! 1. the soft keyboard is up: it is closed (nothing else moves);
//! 2. a menu, a dropdown list or a submenu is open: it is closed (a submenu: the child only, the parent stays for the next press);
//! 3. a dialog (a confirmation, a message, a settings dialog) is open: it is closed as its cancel (an OK-only message as its OK: the user's answer to Q-2);
//! 4. a slide show is on: it is ended, as Escape ends it, and the presentation stays (K0305 A21);
//! 5. a file is open: back to the start window, as the ＜ of the title row does (with edits not saved it asks first);
//! 6. the start window: the app goes to the back (`moveTaskToBack`: the home screen or the app before, the process stays).
//!
//! [`BaseEditor::handle_back`] decides it from the window's state alone (the OS's layer passes the key `androidback`, `gpui-android` `ImeBridgeEvent::Back`), so the scenarios call it as the key does.

use gpui_kit::*;

use crate::dialog::InteractionLayer;
use crate::editor::BaseEditor;
use crate::format::with_format;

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

/// What the scenarios read of the Back key's journey (the key reached the receiver; what it did): in the scenarios' build only.
#[cfg(feature = "scenarios")]
pub mod observe {
    use super::BackOutcome;
    use std::sync::Mutex;

    static LOG: Mutex<Vec<BackOutcome>> = Mutex::new(Vec::new());

    pub(super) fn record(outcome: BackOutcome) {
        LOG.lock().unwrap_or_else(|e| e.into_inner()).push(outcome);
    }

    /// Forgets what was recorded (a scenario starts from nothing).
    pub fn clear() {
        LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Every outcome the receiver of `AndroidBack` has seen, in order.
    pub fn outcomes() -> Vec<BackOutcome> {
        LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// How many presses came to the receiver.
    pub fn presses() -> usize {
        outcomes().len()
    }

    /// How many of them were the app's leaving (`moveTaskToBack` on Android).
    pub fn leaves() -> usize {
        outcomes().iter().filter(|o| **o == BackOutcome::LeaveApp).count()
    }
}

/// The one receiver of the `AndroidBack` action: the app's, not an element's. An element's `on_action` is reached only when the key's focus path runs through it, and after a file is
/// closed the focus can be on something the start view does not draw (the slide list's, which a presentation takes when it opens): the key then reached nothing and Back did nothing.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &crate::actions::AndroidBack, cx| {
        let Some(handle) = cx.active_window().or_else(|| cx.windows().into_iter().next()) else { return };
        // (The key is being dispatched in the window: its update is not available now, and is after.)
        cx.defer(move |cx| {
            let Some(root) = handle.downcast::<gpui_kit::component::Root>() else { return };
            let _ = root.update(cx, |root, window, cx| {
                if let Ok(editor) = root.view().clone().downcast::<BaseEditor>() {
                    editor.update(cx, |editor, cx| editor.android_back(window, cx));
                }
            });
        });
    });
}

impl BaseEditor {
    /// The receiver of the `AndroidBack` action (the one place the key reaches the app): one press, and the app's leaving when it is that.
    pub fn android_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outcome = self.handle_back(window, cx);
        #[cfg(feature = "scenarios")]
        observe::record(outcome);
        if outcome == BackOutcome::LeaveApp {
            #[cfg(target_os = "android")]
            gpui_android::move_task_to_back();
        }
    }

    /// One press of Back (see the module's docs).
    pub fn handle_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> BackOutcome {
        // (As the OS has it now: a frame that is not drawn yet, or a screen with no text, leaves an older state behind, K0305 A21.)
        self.sync_soft_keyboard();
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
        if self.popup_takes_escape(window, cx) {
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
        // 4. What the format shows over the file.
        if self.has_document && with_format!(self, back(self, window, cx)) {
            return BackOutcome::Consumed;
        }
        // 5. The file.
        if self.has_document {
            self.back_to_start(window, cx);
            return if self.has_document { BackOutcome::Consumed } else { BackOutcome::ReturnedToStart };
        }
        // 6. The start window.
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
            InteractionLayer::TabTransfer => {
                #[cfg(not(target_family = "wasm"))]
                self.cancel_pending_tab_transfer(cx);
            }
            InteractionLayer::Alert => self.dismiss_alert(cx),
            InteractionLayer::Ask => self.answer_question(false, cx),
            InteractionLayer::About => self.dismiss_about_or_child(cx),
            InteractionLayer::Message => self.dismiss_panel_message(cx),
            InteractionLayer::Settings | InteractionLayer::SheetRange | InteractionLayer::Document => {
                if !self.dialog.active && !with_format!(self, range_pick_active(self)) {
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
