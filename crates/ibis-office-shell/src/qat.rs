// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The quick access toolbar (クイック アクセス ツール バー): commands the user puts
//! in the title row beside undo and redo (ツール > 設定… > クイック アクセス ツール
//! バー). A command is a menu item by its id; the row shows the ones the open
//! document's menus have.
use std::cell::RefCell;

use crate::settings;

const KEY: &str = "app.quick-access-toolbar";

thread_local! {
    static CACHE: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// The commands chosen, in order.
pub fn commands() -> Vec<String> {
    CACHE.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| settings::get(KEY).unwrap_or_default().split(',').map(str::trim).filter(|s| !s.is_empty()).map(|id| crate::menu_id_migration::current(id).into_owned()).collect())
            .clone()
    })
}

/// The commands chosen replaced (kept).
pub fn set(ids: &[String]) {
    settings::set(KEY, &ids.join(","));
    CACHE.with(|c| *c.borrow_mut() = Some(ids.to_vec()));
}

/// A command put in the row, or taken out.
pub fn toggle(id: &str) {
    let mut ids = commands();
    match ids.iter().position(|i| i == id) {
        Some(at) => {
            ids.remove(at);
        }
        None => ids.push(id.to_string()),
    }
    set(&ids);
}

/// The command at place `from` moved to place `to` (the others keep their order). Whether anything moved.
pub fn move_to(from: usize, to: usize) -> bool {
    let mut ids = commands();
    if from == to || from >= ids.len() || to >= ids.len() {
        return false;
    }
    let id = ids.remove(from);
    ids.insert(to, id);
    set(&ids);
    true
}

/// A command added at the end of the row (nothing when it is in it already). Whether it was added.
pub fn add(id: &str) -> bool {
    let mut ids = commands();
    if ids.iter().any(|i| i == id) {
        return false;
    }
    ids.push(id.to_string());
    set(&ids);
    true
}

/// A command taken out of the row. Whether it was in it.
pub fn remove(id: &str) -> bool {
    let mut ids = commands();
    let Some(at) = ids.iter().position(|i| i == id) else { return false };
    ids.remove(at);
    set(&ids);
    true
}

/// Reset QAT commands to empty.
pub fn reset() {
    set(&[]);
}

/// Forget what is cached (the settings changed under it).
#[allow(dead_code)]
pub fn reload() {
    CACHE.with(|c| *c.borrow_mut() = None);
}
