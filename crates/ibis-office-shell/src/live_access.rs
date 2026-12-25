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
    /// `w` and the immutable document number (K0214 D38).
    pub id: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub kind: Kind,
    /// Unsaved changes.
    pub dirty: bool,
    /// Whether the document can be saved from (a new document that was never saved has none yet).
    pub has_source: bool,
    /// Window identifier shared by tabs in the same window (K0214 D38).
    pub window: String,
    /// Whether this tab is active in its window (K0214 D38).
    pub active: bool,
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
    crate::tab_document::format_document_id(window.document_id)
}

fn find(cx: &App, id: &str) -> Option<OpenDocument> {
    OpenDocuments::read(cx).into_iter().find(|d| id_of(d) == id)
}

/// The documents of the windows (one entry per open tab, K0214 T12/D38).
pub fn list(cx: &App) -> Vec<WindowDocument> {
    OpenDocuments::by_window_and_tab(cx)
        .into_iter()
        .filter_map(|d| {
            let editor = d.editor.upgrade()?;
            let editor = editor.read(cx);
            let tab = editor.tab_by_document_id(d.document_id)?;
            Some(WindowDocument {
                id: id_of(&d),
                name: d.name.to_string(),
                path: tab.file_path(),
                kind: d.kind,
                dirty: tab.document.is_dirty(),
                has_source: tab.source.is_some(),
                window: crate::open_documents::window_id_string(d.id),
                active: d.active_in_window,
            })
        })
        .collect()
}

/// Take the document of the tab `id` out of its editor. The tab keeps an empty document until [`give_back`].
pub fn take(cx: &mut App, id: &str) -> Result<TakenDocument, Refused> {
    let window = find(cx, id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = window.editor.upgrade().ok_or(("no_such_document", format!("the window of {id} is closed")))?;
    let doc_id = window.document_id;
    let name = window.name.to_string();
    let kind = window.kind;
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                let is_active = editor.active_document_id() == doc_id;
                editor
                    .with_tab_active(doc_id, |editor| {
                        if is_active && editor.show_running() {
                            return Err(("app_busy", "a slide show is running in that window".to_string()));
                        }
                        let Some(source) = editor.source.as_deref().cloned() else {
                            return Err(("unsupported_operation", "this document was never saved: save it in its window first".to_string()));
                        };
                        // What is being typed in the window is part of the document.
                        if is_active {
                            editor.commit_edit(window, cx);
                        }
                        // The sheets whose rows opening left for later are fitted first (#418).
                        editor.confirm_rows(None);
                        let path = editor.file_path();
                        let document = std::mem::take(&mut editor.document);
                        Ok(TakenDocument { document, source, path, name, kind })
                    })
                    .unwrap_or_else(|| Err(("no_such_document", format!("no window has the document {id}"))))
            })
        })
        .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?
}

/// A new, empty document of `kind` (K0196 / K0214 T11: in tab mode adds a tab to the front document window; in window mode opens a new window).
pub fn add(cx: &mut App, kind: Kind) -> Result<String, Refused> {
    #[cfg(target_family = "wasm")]
    {
        let _ = (cx, kind);
        Err(("unsupported_operation", "a new document cannot be opened in another window here".to_string()))
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let mut opened = Some(crate::file_actions::new_opened(kind).map_err(|e| ("internal", e))?);
        let mut name = Some(crate::file_actions::next_new_file_name(kind));
        if crate::settings::open_multiple_files_in_tabs()
            && let Some(front) = OpenDocuments::mru(cx).into_iter().next()
            && let Some(editor) = front.editor.upgrade()
        {
            let added = front.window.update(cx, |_, window, cx| {
                editor.update(cx, |editor, cx| {
                    let (Some(opened), Some(name)) = (opened.take(), name.take()) else {
                        return Err(("internal", "new document payload already consumed".to_string()));
                    };
                    let doc_id = editor.open_new_tab(opened, name, window, cx);
                    editor.sync_open_documents_now(window, cx);
                    Ok(doc_id)
                })
            });
            if let Ok(Ok(doc_id)) = added {
                return Ok(crate::tab_document::format_document_id(doc_id));
            }
        }
        let opened = opened.take().ok_or_else(|| ("internal", "new document payload unavailable".to_string()))?;
        let name = name.take().ok_or_else(|| ("internal", "new document name unavailable".to_string()))?;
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
            let (doc_id, label, dirty) = { let e = editor.read(cx); (e.active_document_id(), e.window_menu_label(), e.is_dirty()) };
            OpenDocuments::sync(cx, window, id, doc_id, editor.downgrade(), label, kind, dirty, false);
            return Ok(crate::tab_document::format_document_id(doc_id));
        }
        Err(("internal", "the new window was not found".to_string()))
    }
}

/// The file of the PDF the tab `id` shows (K0194: a PDF tab has no document a tool can take; the AI reads its text).
pub fn pdf_bytes(cx: &App, id: &str) -> Result<Vec<u8>, Refused> {
    let found = find(cx, id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = found.editor.upgrade().ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = editor.read(cx);
    let tab = editor.tab_by_document_id(found.document_id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    tab.document.presentation().pdf_bytes.as_deref().map(<[u8]>::to_vec).ok_or(("unsupported_operation", format!("{id} is not a PDF")))
}

/// How many undo steps the tab's document has (a mark for [`merge_undo_since`]).
pub fn undo_len(cx: &App, id: &str) -> Option<usize> {
    let found = find(cx, id)?;
    let editor = found.editor.upgrade()?;
    Some(editor.read(cx).tab_by_document_id(found.document_id)?.document.undo_len())
}

/// Make the undo steps since `from` one step of the tab's document (what an AI answer changed is taken back by one Undo, #229).
pub fn merge_undo_since(cx: &mut App, id: &str, from: usize) {
    let Some(found) = find(cx, id) else { return };
    let Some(editor) = found.editor.upgrade() else { return };
    let doc_id = found.document_id;
    editor.update(cx, |editor, _| {
        if let Some(tab) = editor.tab_by_document_id_mut(doc_id) {
            tab.document.merge_undo_since(from);
        }
    });
}

/// Put the document back into its tab `id`. `changed`: a tool changed it, and the tab's state follows as after an Undo.
pub fn give_back(cx: &mut App, id: &str, document: Document, changed: bool) {
    let Some(window) = find(cx, id) else { return };
    let Some(editor) = window.editor.upgrade() else { return };
    let doc_id = window.document_id;
    let mut document = Some(document);
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                let Some(document) = document.take() else { return };
                editor.with_tab_active(doc_id, |editor| {
                    editor.document = document;
                    if changed {
                        with_format!(editor, history_applied_early(editor, window, cx));
                        with_format!(editor, view_from_model(editor));
                        editor.fix_selection();
                        with_format!(editor, history_applied(editor, cx));
                        editor.sync_peers(cx);
                    }
                });
                if changed {
                    editor.sync_open_documents_now(window, cx);
                    cx.notify();
                }
            })
        })
        .ok();
    // The window or tab went away between the take and now: the document goes with it.
}

/// A copy of a window's document written by the link (`app_save_document`, K0200 D10): the window shows the box of a save with its own progress meanwhile, and its document
/// takes no edit (D7), as its own save; the call writes on another thread (the window is drawn) from a copy of the document, which the window keeps.
pub struct WindowSave {
    pub document: TakenDocument,
    /// The window's progress: the call's work runs with it (`Progress::run`).
    pub progress: ibis_formats::progress::Progress,
}

/// Begin the link's save of the tab `id`'s document to the file named `target_name`: the box over the window, its document locked, and a copy of it for the call.
pub fn begin_save(cx: &mut App, id: &str, target_name: &str) -> Result<WindowSave, Refused> {
    let window = find(cx, id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
    let editor = window.editor.upgrade().ok_or(("no_such_document", format!("the window of {id} is closed")))?;
    let doc_id = window.document_id;
    let name = window.name.to_string();
    let kind = window.kind;
    let label: SharedString = crate::i18n::format("file.saving-progress", &[("name", &target_name)]).into();
    window
        .window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                let is_active = editor.active_document_id() == doc_id;
                editor
                    .with_tab_active(doc_id, |editor| {
                        if editor.saving.is_some() {
                            return Err(("app_busy", "the window is saving its document".to_string()));
                        }
                        if is_active && editor.show_running() {
                            return Err(("app_busy", "a slide show is running in that window".to_string()));
                        }
                        #[cfg(not(target_family = "wasm"))]
                        if editor.is_reading_again() {
                            return Err(("app_busy", "the window is reading its file again, which another program changed: save it after that".to_string()));
                        }
                        let Some(source) = editor.source.as_deref().cloned() else {
                            return Err(("unsupported_operation", "this document was never saved: save it in its window first".to_string()));
                        };
                        if is_active {
                            editor.commit_edit(window, cx);
                        }
                        editor.confirm_rows(None);
                        let path = editor.file_path();
                        let document = editor.document.clone();
                        editor.begin_busy(label, window, cx);
                        Ok(WindowSave { document: TakenDocument { document, source, path, name, kind }, progress: editor.progress.clone() })
                    })
                    .unwrap_or_else(|| Err(("no_such_document", format!("no window has the document {id}"))))
            })
        })
        .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?
}

/// The link's save of the tab `id` is over: the box goes.
pub fn end_save(cx: &mut App, id: &str) {
    let Some(window) = find(cx, id) else { return };
    let Some(editor) = window.editor.upgrade() else { return };
    let doc_id = window.document_id;
    window
        .window
        .update(cx, |_, _, cx| {
            editor.update(cx, |editor, cx| {
                editor.with_tab_active(doc_id, |editor| editor.end_busy(cx));
            })
        })
        .ok();
}
