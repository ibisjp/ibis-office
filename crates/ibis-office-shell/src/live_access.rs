// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The documents of the windows, for the link that `ibisOffice --mcp --running-app` and `--call` use (GitHub issue #159; design `tasks/doc/design/159-gui-socket.md`, 4).
//!
//! A call of the link is made on the UI thread, in one update of the app: [`take`] takes the document out of the window's editor (the text being typed is committed first,
//! as an Undo does), the tool runs on it, and [`give_back`] puts it back and, when the call changed it, does what an Undo does to the window after the document changed
//! (`BaseEditor::undo`). Nothing is drawn in between: the whole call is one update.

use std::path::PathBuf;

use gpui_kit::*;
use ibis_doc_model::Document;
use ibis_formats::{Kind, Source};

use crate::format::with_format;
use crate::open_documents::{OpenDocument, OpenDocuments};

/// A window's document, as the list tells.
pub struct WindowDocument {
    /// `w` and the number of the window's editor.
    pub id: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub kind: Kind,
    /// Unsaved changes.
    pub dirty: bool,
    /// Whether the document can be saved from (a new document that was never saved has none yet).
    pub has_source: bool,
}

/// A window's document, taken out of its window for one call.
pub struct TakenDocument {
    pub document: Document,
    pub source: Source,
    pub path: Option<PathBuf>,
    pub name: String,
    pub kind: Kind,
}

/// Why a window's document cannot be used: a code (`no_such_document`, `app_busy`, `unsupported_operation`) and a message.
pub type Refused = (&'static str, String);

fn id_of(window: &OpenDocument) -> String {
    format!("w{}", window.id.as_u64())
}

fn find(cx: &App, id: &str) -> Option<OpenDocument> {
    OpenDocuments::read(cx).into_iter().find(|d| id_of(d) == id)
}

/// The documents of the windows.
pub fn list(cx: &App) -> Vec<WindowDocument> {
    OpenDocuments::read(cx)
        .into_iter()
        .filter_map(|d| {
            let editor = d.editor.upgrade()?;
            let editor = editor.read(cx);
            Some(WindowDocument { id: id_of(&d), name: d.name.to_string(), path: editor.file_path(), kind: d.kind, dirty: editor.document.is_dirty(), has_source: editor.source.is_some() })
        })
        .collect()
}

/// Take the document of the window `id` out of its editor. The editor keeps an empty document until [`give_back`].
pub fn take(cx: &mut App, id: &str) -> Result<TakenDocument, Refused> {
    let window = find(cx, id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = window.editor.upgrade().ok_or(("no_such_document", format!("the window of {id} is closed")))?;
    let name = window.name.to_string();
    let kind = window.kind;
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                if editor.show_running() {
                    return Err(("app_busy", "a slide show is running in that window".to_string()));
                }
                let Some(source) = editor.source.as_deref().cloned() else {
                    return Err(("unsupported_operation", "this document was never saved: save it in its window first".to_string()));
                };
                // What is being typed in the window is part of the document.
                editor.commit_edit(window, cx);
                let path = editor.file_path();
                let document = std::mem::take(&mut editor.document);
                Ok(TakenDocument { document, source, path, name, kind })
            })
        })
        .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?
}

/// How many undo steps the window's document has (a mark for [`merge_undo_since`]).
pub fn undo_len(cx: &App, id: &str) -> Option<usize> {
    let editor = find(cx, id)?.editor.upgrade()?;
    Some(editor.read(cx).document.undo_len())
}

/// Make the undo steps since `from` one step of the window's document (what an AI answer changed is taken back by one Undo, #229).
pub fn merge_undo_since(cx: &mut App, id: &str, from: usize) {
    let Some(editor) = find(cx, id).and_then(|w| w.editor.upgrade()) else { return };
    editor.update(cx, |editor, _| editor.document.merge_undo_since(from));
}

/// Put the document back. `changed`: a tool changed it, and the window shows it as after an Undo.
pub fn give_back(cx: &mut App, id: &str, document: Document, changed: bool) {
    let Some(window) = find(cx, id) else { return };
    let Some(editor) = window.editor.upgrade() else { return };
    let mut document = Some(document);
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                let Some(document) = document.take() else { return };
                editor.document = document;
                if changed {
                    with_format!(editor, history_applied_early(editor, window, cx));
                    with_format!(editor, view_from_model(editor));
                    editor.fix_selection();
                    with_format!(editor, history_applied(editor, cx));
                    editor.sync_peers(cx);
                    cx.notify();
                }
            })
        })
        .ok();
    // The window went away between the take and now: the document goes with it.
}
