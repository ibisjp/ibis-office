// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0210: the Dock icon's right-click menu lists the open windows, above the items the system adds (the options, Quit...). The window last in front is the bottom item, the one
//! that has not been in front for the longest time the top one (the order of `OpenDocuments::mru`, reversed).
//!
//! macOS asks the app for the Dock menu each time the icon is right-clicked (`applicationDockMenu:`); the fork of GPUI calls the hook of [`install`] then, and the hook makes the items
//! from the windows there are at that moment (`refresh`), so the list is never out of date. An item is an action that carries the document's id ([`ActivateDockWindow`]); choosing it
//! brings that window and the app to the front, as the user's own act (`front::by_user`: it also ends the `--background` mode).
//! The items are made by [`items`] on every OS (the scenarios read them there); only the Mac installs the hook.
use gpui_kit::*;

use crate::open_documents::OpenDocuments;
use crate::window_switcher::document_label;

/// A window's item of the Dock menu, chosen: bring that document's window to the front. `document` is the editor's entity id (`EntityId::as_u64`).
#[derive(Clone, PartialEq, Action)]
#[action(namespace = ibis_office, no_json)]
pub struct ActivateDockWindow {
    pub document: u64,
}

/// The windows the menu lists: their text and the document's id, from the one that has been behind longest (top) to the one last in front (bottom).
pub fn entries(cx: &App) -> Vec<(SharedString, u64)> {
    let open = cx.windows();
    let mut docs = OpenDocuments::mru(cx);
    // A closed window can be in the table for a while: its editor lives until whatever still holds it (a task that is not done, a scenario's handle) lets go. The Dock must not list it.
    docs.retain(|doc| open.contains(&doc.window));
    docs.reverse();
    docs.into_iter().map(|doc| (document_label(&doc), doc.id.as_u64())).collect()
}

/// The items of the Dock menu now: one for each window (and nothing else: the options, Quit and the rest are the system's).
pub fn items(cx: &App) -> Vec<MenuItem> {
    entries(cx).into_iter().map(|(title, document)| MenuItem::action(title, ActivateDockWindow { document })).collect()
}

/// Hand the system the items of this moment.
pub fn refresh(cx: &mut App) {
    let items = items(cx);
    cx.set_dock_menu(items);
}

/// A window's item was chosen: its window and the app come to the front.
pub fn activate(document: u64, cx: &mut App) {
    let Some(doc) = OpenDocuments::read(cx).into_iter().find(|d| d.id.as_u64() == document) else { return };
    OpenDocuments::activate(cx, doc.id);
    crate::front::by_user(cx, Some(doc.window));
}

/// The Mac: the menu is made each time the system is about to show it, and a chosen item runs [`activate`].
pub fn install(cx: &mut App) {
    cx.on_will_open_dock_menu(refresh);
    cx.on_action(|action: &ActivateDockWindow, cx| activate(action.document, cx));
}
