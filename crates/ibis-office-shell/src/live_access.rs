// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The documents of the windows, for the link that `ibisOffice --mcp --running-app` and `--call` use (GitHub issue #159; design `tasks/doc/design/159-gui-socket.md`, 4).
//!
//! A call of the link is made on the UI thread, in one update of the app: [`take`] takes the document out of the window's editor (the text being typed is committed first,
//! as an Undo does), the tool runs on it, and [`give_back`] puts it back and, when the call changed it, does what an Undo does to the window after the document changed
//! (`BaseEditor::undo`). Nothing is drawn in between: the whole call is one update. The one call made otherwise is a copy of a window's document written by `app_save_document`
//! ([`begin_save`], K0200 D10): written on another thread from a copy, the window showing the box of a save meanwhile.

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
                // The sheets whose rows opening left for later are fitted first (#418).
                editor.confirm_rows(None);
                let path = editor.file_path();
                let document = std::mem::take(&mut editor.document);
                Ok(TakenDocument { document, source, path, name, kind })
            })
        })
        .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?
}

/// A new, empty document of `kind` in a window of its own (K0196: the AI's `app_add_document`): as ファイル > 新規 makes it (a new file: no path, nothing to save, the next name of its kind), the window where the last one
/// was (not a step from the front one, which may be lent out in this very call). The window is in the table at once, so the id it is given can be used in the next call. The Web version has one editor per page: not here.
pub fn add(cx: &mut App, kind: Kind) -> Result<String, Refused> {
    #[cfg(target_family = "wasm")]
    {
        let _ = (cx, kind);
        Err(("unsupported_operation", "a new document cannot be opened in another window here".to_string()))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let opened = crate::file_actions::new_opened(kind).map_err(|e| ("internal", e))?;
        let name = crate::file_actions::next_new_file_name(kind);
        let made = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen = made.clone();
        crate::app::open_file_window_with(cx, move |editor, window, cx| {
            seen.set(Some(cx.entity_id()));
            editor.show_new(opened, name, window, cx);
        });
        let id = made.get().ok_or(("internal", "the window did not open".to_string()))?;
        // Put the window in the table now: it is entered when it is first drawn, which is after this call.
        for window in cx.windows() {
            let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
            let Some(editor) = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::editor::BaseEditor>().ok()).ok().flatten() else { continue };
            if editor.entity_id() != id {
                continue;
            }
            let (label, dirty) = { let e = editor.read(cx); (e.window_menu_label(), e.is_dirty()) };
            OpenDocuments::sync(cx, window, id, editor.downgrade(), label, kind, dirty, false);
            return Ok(format!("w{}", id.as_u64()));
        }
        Err(("internal", "the new window was not found".to_string()))
    }
}

/// The file of the PDF the window `id` shows (K0194: a PDF window has no document a tool can take; the AI reads its text).
pub fn pdf_bytes(cx: &App, id: &str) -> Result<Vec<u8>, Refused> {
    let editor = find(cx, id).and_then(|w| w.editor.upgrade()).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = editor.read(cx);
    editor.presentation().pdf_bytes.as_deref().map(<[u8]>::to_vec).ok_or(("unsupported_operation", format!("{id} is not a PDF")))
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

/// A copy of a window's document written by the link (`app_save_document`, K0200 D10): the window shows the box of a save with its own progress meanwhile, and its document
/// takes no edit (D7), as its own save; the call writes on another thread (the window is drawn) from a copy of the document, which the window keeps.
pub struct WindowSave {
    pub document: TakenDocument,
    /// The window's progress: the call's work runs with it (`Progress::run`).
    pub progress: ibis_formats::progress::Progress,
}

/// Begin the link's save of the window `id`'s document to the file named `target_name`: the box over the window, its document locked, and a copy of it for the call.
pub fn begin_save(cx: &mut App, id: &str, target_name: &str) -> Result<WindowSave, Refused> {
    let window = find(cx, id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = window.editor.upgrade().ok_or(("no_such_document", format!("the window of {id} is closed")))?;
    let name = window.name.to_string();
    let kind = window.kind;
    let label: SharedString = crate::i18n::format("file.saving-progress", &[("name", &target_name)]).into();
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                if editor.saving.is_some() {
                    return Err(("app_busy", "the window is saving its document".to_string()));
                }
                if editor.show_running() {
                    return Err(("app_busy", "a slide show is running in that window".to_string()));
                }
                let Some(source) = editor.source.as_deref().cloned() else {
                    return Err(("unsupported_operation", "this document was never saved: save it in its window first".to_string()));
                };
                editor.commit_edit(window, cx);
                editor.confirm_rows(None);
                let path = editor.file_path();
                let document = editor.document.clone();
                editor.begin_busy(label, window, cx);
                Ok(WindowSave { document: TakenDocument { document, source, path, name, kind }, progress: editor.progress.clone() })
            })
        })
        .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?
}

/// The link's save of the window `id` is over: the box goes.
pub fn end_save(cx: &mut App, id: &str) {
    let Some(window) = find(cx, id) else { return };
    let Some(editor) = window.editor.upgrade() else { return };
    window.window.update(cx, |_, _, cx| editor.update(cx, |editor, cx| editor.end_busy(cx))).ok();
}
