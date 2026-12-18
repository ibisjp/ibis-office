// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The documents that are open in the app's windows (menu bar redesign, stage 4;
//! `tasks/doc/menu-redesign/implementation-spec.md` section 3): which window shows which document, in the order they
//! were opened and in the order they were last used (MRU). The Window menu's list at the bottom, the next and
//! previous window and the quick switcher (`window_switcher.rs`) read it.
//!
//! One app-wide [`Global`] keyed by the editor's entity id (the windows share one thread: nothing about a window is
//! kept in a `thread_local!`, see `tests/window_state_rule.rs`). A window registers itself when it draws a document
//! and a closed window (its editor dropped) is swept out when the table is read. The order is a counter, not a
//! time (`clock` is for time; only the order matters here).
use gpui_kit::{AnyWindowHandle, App, BorrowAppContext as _, EntityId, Global, SharedString, WeakEntity};
use ibis_formats::Kind;

use crate::editor::BaseEditor;

/// A document tab in a window.
#[derive(Clone)]
pub struct OpenDocument {
    pub window: AnyWindowHandle,
    pub id: EntityId,
    /// Immutable per-document id (`w<n>`, K0214 D38); equals `id.as_u64()` for the initial tab.
    pub document_id: u64,
    /// Position of this tab inside its window's tab bar (0-based; K0214 T6/T9).
    pub tab_index: usize,
    /// Whether this tab is currently active in its window (K0214 D38).
    pub active_in_window: bool,
    pub editor: WeakEntity<BaseEditor>,
    /// The name the Window menu shows (the file's name, with `:2` for a second window on it).
    pub name: SharedString,
    pub kind: Kind,
    /// The document has changes that are not saved.
    pub dirty: bool,
    pub(crate) opened_seq: u64,
    pub(crate) activated_seq: u64,
}

/// Snapshot of one document tab reported by a [`BaseEditor`] window.
#[derive(Clone)]
pub(crate) struct TabEntry {
    pub document_id: u64,
    pub tab_index: usize,
    pub active_in_window: bool,
    pub name: SharedString,
    pub kind: Kind,
    pub dirty: bool,
}

/// Stable identifier string for a window (`win<entity_id>`, K0214 D38).
pub fn window_id_string(id: EntityId) -> String {
    format!("win{}", id.as_u64())
}

/// The open documents (the app's `Global`).
#[derive(Default)]
pub struct OpenDocuments {
    next_seq: u64,
    docs: Vec<OpenDocument>,
}

impl Global for OpenDocuments {}

impl OpenDocuments {
    fn ensure(cx: &mut App) {
        if cx.try_global::<OpenDocuments>().is_none() {
            cx.set_global(OpenDocuments::default());
        }
    }

    /// The table, with the windows that are closed left out.
    pub(crate) fn read(cx: &App) -> Vec<OpenDocument> {
        cx.try_global::<OpenDocuments>().map(|d| d.docs.iter().filter(|doc| doc.editor.upgrade().is_some()).cloned().collect()).unwrap_or_default()
    }

    /// Synchronize all document tabs belonging to one window (`id`).
    /// Preserves `opened_seq` for existing `document_id` entries across tab reorders and cross-window moves.
    pub(crate) fn sync_window(
        cx: &mut App,
        window: AnyWindowHandle,
        id: EntityId,
        editor: WeakEntity<BaseEditor>,
        tabs: &[TabEntry],
        window_activated: bool,
    ) {
        Self::ensure(cx);
        let changed = cx.update_global::<OpenDocuments, _>(|docs, _| {
            let before_len = docs.docs.len();
            docs.docs.retain(|d| {
                if d.id == id {
                    tabs.iter().any(|t| t.document_id == d.document_id)
                } else {
                    d.editor.upgrade().is_some()
                }
            });
            let mut changed = docs.docs.len() != before_len;
            for entry in tabs {
                if let Some(pos) = docs.docs.iter().position(|d| d.document_id == entry.document_id) {
                    let was_active = docs.docs[pos].active_in_window;
                    let doc = &mut docs.docs[pos];
                    if doc.window != window
                        || doc.id != id
                        || doc.tab_index != entry.tab_index
                        || doc.active_in_window != entry.active_in_window
                        || doc.name != entry.name
                        || doc.kind != entry.kind
                        || doc.dirty != entry.dirty
                    {
                        changed = true;
                    }
                    doc.window = window;
                    doc.id = id;
                    doc.tab_index = entry.tab_index;
                    doc.active_in_window = entry.active_in_window;
                    doc.editor = editor.clone();
                    doc.name = entry.name.clone();
                    doc.kind = entry.kind;
                    doc.dirty = entry.dirty;
                    if (window_activated && entry.active_in_window) || (!was_active && entry.active_in_window) {
                        docs.next_seq += 1;
                        let seq = docs.next_seq;
                        docs.docs[pos].activated_seq = seq;
                        changed = true;
                    }
                } else {
                    docs.next_seq += 1;
                    let seq = docs.next_seq;
                    docs.docs.push(OpenDocument {
                        window,
                        id,
                        document_id: entry.document_id,
                        tab_index: entry.tab_index,
                        active_in_window: entry.active_in_window,
                        editor: editor.clone(),
                        name: entry.name.clone(),
                        kind: entry.kind,
                        dirty: entry.dirty,
                        opened_seq: seq,
                        activated_seq: seq,
                    });
                    changed = true;
                }
            }
            changed
        });
        if changed {
            Self::redraw_all(cx);
        }
    }

    /// Record a single document window (convenience wrapper over [`Self::sync_window`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync(cx: &mut App, window: AnyWindowHandle, id: EntityId, document_id: u64, editor: WeakEntity<BaseEditor>, name: SharedString, kind: Kind, dirty: bool, activated: bool) {
        let entry = TabEntry { document_id, tab_index: 0, active_in_window: true, name, kind, dirty };
        Self::sync_window(cx, window, id, editor, &[entry], activated);
    }

    /// Redraw every document window (after the table changed).
    fn redraw_all(cx: &mut App) {
        let mut seen = Vec::new();
        let editors: Vec<WeakEntity<BaseEditor>> = Self::read(cx)
            .into_iter()
            .filter(|d| {
                if seen.contains(&d.id) {
                    false
                } else {
                    seen.push(d.id);
                    true
                }
            })
            .map(|d| d.editor)
            .collect();
        cx.defer(move |cx| {
            for editor in editors {
                editor.update(cx, |_, cx| cx.notify()).ok();
            }
        });
    }

    /// The window is not a document window any more (it shows the start screen, or is closed).
    pub(crate) fn unregister(cx: &mut App, id: EntityId) {
        if cx.try_global::<OpenDocuments>().is_some() {
            let removed = cx.update_global::<OpenDocuments, _>(|docs, _| {
                let before = docs.docs.len();
                docs.docs.retain(|d| d.id != id);
                docs.docs.len() != before
            });
            if removed {
                Self::redraw_all(cx);
            }
        }
    }

    /// The window `id` (its active tab) is the most recently used now.
    pub fn activate(cx: &mut App, id: EntityId) {
        Self::ensure(cx);
        cx.update_global::<OpenDocuments, _>(|docs, _| {
            docs.next_seq += 1;
            let seq = docs.next_seq;
            let pos = docs.docs.iter().position(|d| d.id == id && d.active_in_window)
                .or_else(|| docs.docs.iter().position(|d| d.id == id));
            if let Some(pos) = pos {
                docs.docs[pos].activated_seq = seq;
            }
        });
        Self::redraw_all(cx);
    }

    /// The specific tab `document_id` is the most recently used now.
    pub fn activate_document(cx: &mut App, document_id: u64) {
        Self::ensure(cx);
        cx.update_global::<OpenDocuments, _>(|docs, _| {
            docs.next_seq += 1;
            let seq = docs.next_seq;
            if let Some(doc) = docs.docs.iter_mut().find(|d| d.document_id == document_id) {
                doc.activated_seq = seq;
            }
        });
        Self::redraw_all(cx);
    }

    /// Most recently used first (the first is the active document in front).
    pub fn mru(cx: &App) -> Vec<OpenDocument> {
        let mut docs = Self::read(cx);
        docs.sort_by_key(|d| std::cmp::Reverse(d.activated_seq));
        docs
    }

    /// In the order the documents were opened.
    pub fn by_open_order(cx: &App) -> Vec<OpenDocument> {
        let mut docs = Self::read(cx);
        docs.sort_by_key(|d| d.opened_seq);
        docs
    }

    /// Sort a slice of open documents by window (in the order each window first opened a document),
    /// and within each window by `tab_index` (single source of truth for K0214 T6/T9/Q14).
    pub(crate) fn sort_by_window_and_tab(docs: &mut [OpenDocument]) {
        let mut window_first: std::collections::HashMap<EntityId, u64> = std::collections::HashMap::new();
        for d in docs.iter() {
            window_first.entry(d.id).and_modify(|s| *s = (*s).min(d.opened_seq)).or_insert(d.opened_seq);
        }
        docs.sort_by_key(|d| (window_first.get(&d.id).copied().unwrap_or(d.opened_seq), d.tab_index, d.opened_seq));
    }

    /// Grouped by window (in the order each window first opened a document), and within each window by `tab_index` (K0214 T6/T9).
    pub fn by_window_and_tab(cx: &App) -> Vec<OpenDocument> {
        let mut docs = Self::read(cx);
        Self::sort_by_window_and_tab(&mut docs);
        docs
    }

    /// The document after (or before) `id` in the order of opening, wrapping round at the ends.
    pub fn neighbour(cx: &App, id: EntityId, forward: bool) -> Option<OpenDocument> {
        let docs = Self::by_open_order(cx);
        let at = docs.iter().position(|d| d.id == id && d.active_in_window)
            .or_else(|| docs.iter().position(|d| d.id == id))?;
        if docs.len() < 2 {
            return None;
        }
        let next = if forward { (at + 1) % docs.len() } else { (at + docs.len() - 1) % docs.len() };
        docs.into_iter().nth(next)
    }
}
