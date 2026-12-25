// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The quick access toolbar (クイック アクセス ツール バー): commands the user puts
//! in the title row beside undo and redo (ツール > 設定… > クイック アクセス ツール
//! バー). A command is a menu item by its id; the row shows the ones the open
//! document's menus have.
use crate::settings;

const KEY: &str = "app.quick-access-toolbar";

/// The commands chosen, in order.
pub fn commands() -> Vec<String> {
    listed(&settings::get(KEY).unwrap_or_default())
}

fn listed(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|id| crate::menu_id_migration::current(id).into_owned()).collect()
}

/// The commands in the settings changed by `f`, from those another window may have chosen meanwhile. Whether `f` says that it changed anything.
fn change(f: impl Fn(&mut Vec<String>) -> bool + Send + Sync + 'static) -> bool {
    let would = f(&mut commands());
    if would {
        settings::update(KEY, move |value| {
            let mut ids = listed(value.as_deref().unwrap_or_default());
            f(&mut ids);
            Some(ids.join(","))
        });
    }
    would
}

/// The commands chosen replaced (kept).
pub fn set(ids: &[String]) {
    settings::set(KEY, &ids.join(","));
}

/// The commands changed from `old`, those when the dialog opened, to `new`.
pub fn set_from(old: &[String], new: &[String]) {
    settings::update_list(KEY, ',', old, new);
}

/// A command put in the row, or taken out.
pub fn toggle(id: &str) {
    if !remove(id) {
        add(id);
    }
}

/// The command at place `from` moved to place `to` (the others keep their order). Whether anything moved.
pub fn move_to(from: usize, to: usize) -> bool {
    let ids = commands();
    if from == to || from >= ids.len() || to >= ids.len() {
        return false;
    }
    let id = ids[from].clone();
    change(move |ids| {
        let Some(at) = ids.iter().position(|i| *i == id) else { return false };
        let id = ids.remove(at);
        ids.insert(to.min(ids.len()), id);
        true
    })
}

/// A command added at the end of the row (nothing when it is in it already). Whether it was added.
pub fn add(id: &str) -> bool {
    let id = id.to_string();
    change(move |ids| {
        let new = !ids.contains(&id);
        if new {
            ids.push(id.clone());
        }
        new
    })
}

/// A command taken out of the row. Whether it was in it.
pub fn remove(id: &str) -> bool {
    let id = id.to_string();
    change(move |ids| {
        let before = ids.len();
        ids.retain(|i| *i != id);
        ids.len() != before
    })
}

/// Reset QAT commands to empty.
pub fn reset() {
    set(&[]);
}
