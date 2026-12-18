// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0213 (design `tasks/doc/test-design/K0213-web-ai-add-document.md`): Web AI Assistant
//! `app_add_document` and `app_save_document` backed by the host storage contract (`host.rs`).
//!
//! Creates new documents inside the same browser page as tabs in the shared tab bar (`K0214`),
//! following D10..D23: pre-flight validation (limit 8, readOnly, folderId, capabilities) ->
//! candidate numbering & existence check (`checkSaveTarget` or paged `listFolder`) ->
//! blank file placement via `saveFileAs({ kind: 'new' })` (1 retry on `exists`, never overwriting) ->
//! `lockFile` (with `deleteFile` rollback on failure) -> `open_new_tab` + `documentAdded` event.
//! Host secrets (`folderId`, folder name, `fileId`, `version`, `updatedBy`, host error `message`)
//! are never returned to the AI.

use std::collections::HashSet;

use gpui_kit::{App, AsyncApp};
use ibis_doc_service::folder::Refused;
use ibis_formats::Kind;
use serde_json::{Value, json};

use crate::file_actions::{new_file_name, new_opened, numbered_name};
use crate::host::{self, HostBridge, HostEvent, HostFailure, HostReason, ListRequest, Purpose, SaveAsRequest, SaveKind, SaveTrigger};
use crate::host_editor::{HostBinding, with_editor};
use crate::open_documents::OpenDocuments;

/// D15: maximum simultaneously open documents (tabs) in one Web host page.
pub const MAX_WEB_HOST_DOCUMENTS: usize = 8;

/// Maximum `listFolder` pages scanned when `checkSaveTarget` is not implemented (K-B32).
const LIST_PAGES_MAX: usize = 200;
const LIST_PAGE_LIMIT: u32 = 200;
/// Upper bound on candidate numbering attempts (`文書 2.docx` .. `文書 1001.docx`).
const NAME_CANDIDATES_MAX: u32 = 1_000;

/// Whether this module handles the AI tool call `name` asynchronously (host-connected or Web build).
pub(crate) fn handles(_cx: &App, name: &str) -> bool {
    matches!(name, "app_add_document" | "app_save_document") && (host::is_connected() || cfg!(target_family = "wasm"))
}

/// D19: map any `HostFailure` to an AI tool error `(code, fixed_message)`.
/// The host's own `failure.message` is NEVER included in the returned string (D19 / D23 / K-B21).
pub fn refused_of(failure: &HostFailure) -> Refused {
    match failure.reason {
        HostReason::NoPermission => ("not_allowed_path", "the host did not allow writing to this folder".to_string()),
        HostReason::Exists => ("not_allowed_path", "a file with that name already exists in the folder".to_string()),
        HostReason::TooLarge => ("out_of_range", "the file exceeds the host size limit".to_string()),
        HostReason::Locked => ("app_busy", "the file is locked by another editor".to_string()),
        HostReason::ReadOnly => ("unsupported_operation", "the document or folder is read-only".to_string()),
        HostReason::Conflict | HostReason::NotFound | HostReason::Unauthorized | HostReason::Network | HostReason::Other => {
            ("folder_unavailable", "the host storage is currently unavailable".to_string())
        }
    }
}

/// Document kinds that `app_add_document` can create as new tabs.
const ADDABLE_KINDS: [Kind; 4] = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram];

fn addable_kinds_label() -> String {
    let exts: Vec<&str> = ADDABLE_KINDS.iter().map(|k| k.own_extension()).collect();
    match exts.split_last() {
        Some((last, head)) if !head.is_empty() => format!("{}, or {last}", head.join(", ")),
        Some((last, _)) => (*last).to_string(),
        None => String::new(),
    }
}

/// Parse the `kind` argument of `app_add_document` using the single canonical extension list (`K0189`).
fn parse_kind(args: &Value) -> Result<Kind, Refused> {
    match args.get("kind").and_then(Value::as_str) {
        Some(raw) => match Kind::from_own_extension(raw) {
            Some(kind) if ADDABLE_KINDS.contains(&kind) && raw == kind.own_extension() => Ok(kind),
            _ => Err(("invalid_argument", format!("unsupported kind `{raw}` (expected {})", addable_kinds_label()))),
        },
        None => Err(("invalid_argument", format!("`kind` is required ({})", addable_kinds_label()))),
    }
}

/// Build the D23 JSON result for `app_add_document` (identical key shape to desktop K0196; no host metadata).
pub fn add_result_json(document_id: &str, kind: Kind, name: &str) -> Value {
    json!({
        "document_id": document_id,
        "kind": kind.own_extension(),
        "name": name,
        "path": Value::Null,
        "dirty": false,
    })
}

/// Build the D11 JSON result for `app_save_document` (no host fileId, version, folderId, or path).
pub fn save_result_json(document_id: &str) -> Value {
    json!({
        "document_id": document_id,
        "saved": true,
        "dirty": false,
    })
}

/// Show a host failure's user-facing `message` ONLY in the AI panel (never sent to the AI, D19).
fn note_host_message_for_user(cx: &mut AsyncApp, failure: &HostFailure) {
    let Some(msg) = failure.message.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(str::to_string) else {
        return;
    };
    cx.update(|app| {
        with_editor(app, |editor, _, cx| {
            editor.ai_chat.host_notice = Some(msg);
            cx.notify();
        });
    });
}

/// Choose the first candidate `(number, filename)` starting at `n = 2` that does not collide with
/// `open_names` or existing files in `folder_id` (D20 / K-B18 / K-B32).
async fn pick_candidate_name(
    bridge: &dyn HostBridge,
    caps: host::HostCapabilities,
    folder_id: &str,
    base_name: &str,
    open_names: &HashSet<String>,
) -> Result<(u32, String), Result<Refused, HostFailure>> {
    if caps.check_save_target {
        for offset in 0..NAME_CANDIDATES_MAX {
            let n = 2 + offset;
            let candidate = numbered_name(base_name, n);
            if open_names.contains(&candidate) {
                continue;
            }
            match bridge.check_save_target(folder_id.to_string(), candidate.clone(), Purpose::SaveAs).await {
                Ok(target) => {
                    if !target.can_write {
                        return Err(Ok(("not_allowed_path", "the folder is not writable".to_string())));
                    }
                    if target.existing.is_none() {
                        return Ok((n, candidate));
                    }
                }
                Err(failure) => return Err(Err(failure)),
            }
        }
        return Err(Ok(("out_of_range", "no available file name in the folder".to_string())));
    }

    let mut existing_names = HashSet::new();
    if caps.list_folder {
        let mut cursor = None;
        for _ in 0..LIST_PAGES_MAX {
            let request = ListRequest {
                folder_id: Some(folder_id.to_string()),
                purpose: Purpose::SaveAs,
                include_folders: false,
                include_files: true,
                extensions: Vec::new(),
                cursor: cursor.take(),
                limit: LIST_PAGE_LIMIT,
            };
            let listing = bridge.list_folder(request).await.map_err(Err)?;
            if let Some((folder, _)) = &listing.folder
                && !folder.can_write
            {
                return Err(Ok(("not_allowed_path", "the folder is not writable".to_string())));
            }
            for f in listing.files {
                existing_names.insert(f.name);
            }
            match listing.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }

    for offset in 0..NAME_CANDIDATES_MAX {
        let n = 2 + offset;
        let candidate = numbered_name(base_name, n);
        if !open_names.contains(&candidate) && !existing_names.contains(&candidate) {
            return Ok((n, candidate));
        }
    }
    Err(Ok(("out_of_range", "no available file name in the folder".to_string())))
}

/// Place a blank file via `saveFileAs({ kind: 'new' })` with at most 1 retry on `HostReason::Exists` (D17 / D20 / K-B20).
async fn place_blank_with_retry(
    bridge: &dyn HostBridge,
    folder_id: &str,
    base_name: &str,
    start_n: u32,
    first_name: String,
    open_names: &HashSet<String>,
    bytes: Vec<u8>,
) -> Result<host::SavedAs, HostFailure> {
    let first = bridge
        .save_file_as(SaveAsRequest {
            kind: SaveKind::New,
            folder_id: folder_id.to_string(),
            name: first_name,
            bytes: bytes.clone(),
            overwrite_file_id: None,
        })
        .await;
    match first {
        Ok(saved) => Ok(saved),
        Err(failure) if failure.reason == HostReason::Exists => {
            // D20: retry ONCE with the next available number; never pass overwriteFileId.
            let mut next_n = start_n + 1;
            let mut retry_name = numbered_name(base_name, next_n);
            while open_names.contains(&retry_name) && next_n < start_n + NAME_CANDIDATES_MAX {
                next_n += 1;
                retry_name = numbered_name(base_name, next_n);
            }
            bridge
                .save_file_as(SaveAsRequest {
                    kind: SaveKind::New,
                    folder_id: folder_id.to_string(),
                    name: retry_name,
                    bytes,
                    overwrite_file_id: None,
                })
                .await
        }
        Err(failure) => Err(failure),
    }
}

/// Generate a valid minimal blank file byte stream for `kind` (D17).
fn blank_bytes(kind: Kind) -> Result<Vec<u8>, Refused> {
    let result = if kind == Kind::Diagram {
        ibis_formats::blank_file(kind)
    } else {
        ibis_formats::blank_file_for_locale(kind, crate::i18n::language().code())
    };
    result.map_err(|e| ("internal", e.to_string()))
}

/// Dispatch an asynchronous Web host AI document tool (`app_add_document` or `app_save_document`).
pub(crate) async fn call(cx: &mut AsyncApp, window_id: &str, name: &str, args: &Value) -> Result<Value, String> {
    let res = match name {
        "app_add_document" => call_add_document(cx, args).await,
        "app_save_document" => call_save_document(cx, window_id, args).await,
        _ => Err(("unsupported_operation", format!("unsupported host tool {name}"))),
    };
    res.map_err(|(code, msg)| format!("{code}: {msg}"))
}

async fn call_add_document(cx: &mut AsyncApp, args: &Value) -> Result<Value, Refused> {
    let kind = parse_kind(args)?;

    // D12(1): standalone Web without a connected host cannot place a file.
    if !host::is_connected() {
        return Err(("unsupported_operation", "creating a new document requires a connected host".to_string()));
    }

    // Gather editor state before calling any host RPC (D12 / D15).
    struct Preflight {
        tab_count: usize,
        read_only: bool,
        folder_id: Option<String>,
        open_names: HashSet<String>,
    }
    let preflight = cx.update(|app| {
        with_editor(app, |editor, _, _| {
            let active_folder = editor.host.binding.as_ref().and_then(|b| b.folder_id.clone());
            let primary_tab = editor.primary_host_document_id.and_then(|id| editor.tab_by_document_id(id));
            let folder_id = active_folder.or_else(|| primary_tab.and_then(|t| t.host.binding.as_ref().and_then(|b| b.folder_id.clone())));
            let primary_ro = primary_tab.is_some_and(|t| t.host.read_only.is_some() || t.read_only);
            let read_only = crate::embed::is_view_only() || editor.is_read_only() || primary_ro;
            let open_names = editor
                .tabs()
                .iter()
                .filter_map(|t| t.file_name.as_ref().map(|n| n.to_string()))
                .collect();
            Preflight { tab_count: editor.tab_count(), read_only, folder_id, open_names }
        })
    });
    let Some(pre) = preflight else {
        return Err(("folder_unavailable", "no editor window is open".to_string()));
    };

    // D15: hard cap of 8 open documents per Web page (0 host RPCs on rejection).
    if pre.tab_count >= MAX_WEB_HOST_DOCUMENTS {
        return Err(("out_of_range", format!("at most {MAX_WEB_HOST_DOCUMENTS} documents can be open in one page")));
    }

    // D12(4): read-only document / view-only page cannot create new documents.
    if pre.read_only {
        return Err(("unsupported_operation", "cannot create a new document while read-only".to_string()));
    }

    // D12(2): primary document must have a folderId.
    let Some(folder_id) = pre.folder_id else {
        return Err(("folder_unavailable", "no folder is associated with the open document".to_string()));
    };

    // D12(3): host must provide saveFileAs, saveFile, lockFile, and releaseFile.
    let caps = host::capabilities();
    let Some(bridge) = host::bridge_with(|c| c.save_file_as && c.save_file && c.lock_file && c.release_file) else {
        return Err(("unsupported_operation", "the host does not support creating and locking additional documents".to_string()));
    };

    // D20: pick candidate name starting at number 2.
    let base_name = new_file_name(kind);
    let (chosen_n, candidate_name) = match pick_candidate_name(bridge.as_ref(), caps, &folder_id, &base_name, &pre.open_names).await {
        Ok(pair) => pair,
        Err(Ok(refused)) => return Err(refused),
        Err(Err(failure)) => {
            note_host_message_for_user(cx, &failure);
            return Err(refused_of(&failure));
        }
    };

    // D17: place a valid minimal blank file via `saveFileAs({ kind: 'new' })` (1 retry on `exists`).
    let bytes = blank_bytes(kind)?;
    let saved = match place_blank_with_retry(bridge.as_ref(), &folder_id, &base_name, chosen_n, candidate_name, &pre.open_names, bytes).await {
        Ok(saved) => saved,
        Err(failure) => {
            note_host_message_for_user(cx, &failure);
            return Err(refused_of(&failure));
        }
    };

    // D18: acquire edit lock on the newly placed file; roll back with `deleteFile` if locking fails (D21(a)).
    let initial_version = match bridge.lock_file(saved.file_id.clone()).await {
        Ok(version) => version,
        Err(lock_failure) => {
            if caps.delete_file {
                let _ = bridge.delete_file(saved.file_id.clone(), saved.version.clone()).await;
            }
            note_host_message_for_user(cx, &lock_failure);
            return Err(refused_of(&lock_failure));
        }
    };

    // R01 / R02 / D10 / D23: open the new blank document in a new tab of the same window, bind its host state,
    // emit `documentAdded` (never `documentChanged`), and return the desktop-identical JSON shape.
    // Roll back the lock + blank file if creating the in-memory document fails, the window closed, or the cap was reached concurrently.
    let file_id = saved.file_id;
    let file_name = saved.file_name;
    let opened = match new_opened(kind) {
        Ok(opened) => opened,
        Err(e) => {
            let _ = bridge.release_file(file_id.clone()).await;
            if caps.delete_file {
                let _ = bridge.delete_file(file_id, initial_version).await;
            }
            return Err(("internal", e));
        }
    };
    let added = cx.update(|app| {
        with_editor(app, |editor, window, cx| {
            if editor.tab_count() >= MAX_WEB_HOST_DOCUMENTS {
                return Err(("out_of_range", format!("at most {MAX_WEB_HOST_DOCUMENTS} documents can be open in one page")));
            }
            let doc_id = editor.open_new_tab(opened, file_name.clone().into(), window, cx);
            editor.host.binding = Some(HostBinding::secondary(file_id.clone(), Some(folder_id.clone()), initial_version.clone()));
            editor.host.read_only = None;
            editor.host.last_dirty = false;
            editor.host.saving = false;
            editor.host.last_auto_save_ms = crate::clock::unix_millis();
            editor.start_host_auto_save_timer(window, cx);
            editor.sync_open_documents_now(window, cx);
            host::emit(HostEvent::DocumentAdded {
                file_id: file_id.clone(),
                name: file_name.clone(),
                kind: kind.own_extension(),
            });
            cx.notify();
            Ok(crate::tab_document::format_document_id(doc_id))
        })
    });
    match added {
        Some(Ok(doc_id_str)) => Ok(add_result_json(&doc_id_str, kind, &file_name)),
        Some(Err(refused)) => {
            let _ = bridge.release_file(file_id.clone()).await;
            if caps.delete_file {
                let _ = bridge.delete_file(file_id, initial_version).await;
            }
            Err(refused)
        }
        None => {
            let _ = bridge.release_file(file_id.clone()).await;
            if caps.delete_file {
                let _ = bridge.delete_file(file_id, initial_version).await;
            }
            Err(("folder_unavailable", "the editor window was closed".to_string()))
        }
    }
}

async fn call_save_document(cx: &mut AsyncApp, window_id: &str, args: &Value) -> Result<Value, Refused> {
    if !host::is_connected() {
        return Err(("unsupported_operation", "saving to host storage requires a connected host".to_string()));
    }
    let Some(bridge) = host::bridge_with(|c| c.save_file) else {
        return Err(("unsupported_operation", "the host does not support saving files".to_string()));
    };
    let target_id_str = args
        .get("document_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(window_id)
        .to_string();
    let requested_path = args.get("path").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);

    // Prepare bytes and binding info for the target tab.
    let prepared = cx.update(|app| {
        let found = OpenDocuments::read(app)
            .into_iter()
            .find(|d| crate::tab_document::format_document_id(d.document_id) == target_id_str)?;
        let editor = found.editor.upgrade()?;
        let doc_id = found.document_id;
        found
            .window
            .update(app, |_, window, cx| {
                editor.update(cx, |editor, cx| {
                    editor.with_tab_active(doc_id, |editor| {
                        let current_name = editor.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
                        // D11: never silently overwrite a different file/path.
                        if let Some(ref p) = requested_path
                            && p != &current_name
                        {
                            return Err(("unsupported_operation", "saving under a different path or name is not supported here".to_string()));
                        }
                        if !editor.can_host_overwrite() {
                            return Err(("unsupported_operation", "this document cannot be saved to the host".to_string()));
                        }
                        if editor.host.saving {
                            return Err(("app_busy", "this document is already being saved".to_string()));
                        }
                        let Some(binding) = editor.host.binding.as_ref() else {
                            return Err(("unsupported_operation", "this document is not bound to a host file".to_string()));
                        };
                        let file_id = binding.file_id.clone();
                        let base_version = binding.version.clone();
                        let bytes = editor.host_bytes(window, cx).map_err(|e| ("internal", e))?;
                        if editor.is_dirty() && !editor.host.last_dirty {
                            editor.host.last_dirty = true;
                            host::emit(HostEvent::dirty_for(file_id.clone(), true));
                        }
                        editor.host.saving = true;
                        Ok((doc_id, file_id, base_version, current_name, bytes))
                    })
                })
            })
            .ok()
            .flatten()
    });

    let (doc_id, file_id, base_version, name_saved, bytes) = match prepared {
        Some(Ok(tuple)) => tuple,
        Some(Err(refused)) => return Err(refused),
        None => return Err(("no_such_document", format!("no open tab has document_id {target_id_str}"))),
    };

    let save_res = bridge.save_file(file_id.clone(), bytes, base_version, SaveTrigger::User).await;
    match save_res {
        Ok(new_version) => {
            cx.update(|app| {
                with_editor(app, |editor, window, cx| {
                    editor.apply_host_save_ok(doc_id, file_id, new_version, SaveTrigger::User, Some(name_saved.as_str()), window, cx);
                });
            });
            Ok(save_result_json(&target_id_str))
        }
        Err(failure) => {
            cx.update(|app| {
                with_editor(app, |editor, _, cx| {
                    editor.with_tab_active(doc_id, |editor| {
                        editor.host.saving = false;
                    });
                    cx.notify();
                });
            });
            note_host_message_for_user(cx, &failure);
            Err(refused_of(&failure))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn poll_ready<F: std::future::Future>(fut: F) -> F::Output {
        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            // SAFETY: no-op vtable with null pointer, never dereferenced.
            unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
        }
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("MemoryHost future must resolve immediately"),
        }
    }

    /// K-U22 (R07, R08): all 10 HostReason variants + canWrite:false + timeout map to exact D19
    /// error codes with zero host message leakage; numbering skips existing `文書 2..4` -> `文書 5.docx`;
    /// `exists` retries once with next number and never sets `overwriteFileId`; 2nd `exists` fails with `not_allowed_path`.
    #[test]
    fn k0213_ku22_error_mapping_numbering_and_exists_retry() {
        let cases = [
            (HostReason::NoPermission, "not_allowed_path"),
            (HostReason::Exists, "not_allowed_path"),
            (HostReason::TooLarge, "out_of_range"),
            (HostReason::Locked, "app_busy"),
            (HostReason::ReadOnly, "unsupported_operation"),
            (HostReason::Conflict, "folder_unavailable"),
            (HostReason::NotFound, "folder_unavailable"),
            (HostReason::Unauthorized, "folder_unavailable"),
            (HostReason::Network, "folder_unavailable"),
            (HostReason::Other, "folder_unavailable"),
        ];
        for (reason, expected_code) in cases {
            let failure = HostFailure::new(reason, "SECRET-HOST-MSG PERSON-9c1e ROOTNAME-7f3a F-root");
            let (code, msg) = refused_of(&failure);
            assert_eq!(code, expected_code, "{reason:?}");
            assert!(
                !msg.contains("SECRET") && !msg.contains("PERSON") && !msg.contains("ROOTNAME") && !msg.contains("F-root"),
                "{reason:?}: leaked host message in `{msg}`"
            );
        }

        // Numbering with checkSaveTarget: existing 文書 2..4 -> 文書 5.docx.
        let mem = host::MemoryHost::new();
        let root = mem.add_folder(None, "ROOTNAME-7f3a", true);
        let ro_dir = mem.add_folder(None, "READONLY", false);
        for n in 2..=4 {
            mem.add_file(Some(&root), &format!("文書 {n}.docx"), b"x");
        }
        let open = HashSet::new();
        let (n, chosen) = poll_ready(pick_candidate_name(&mem, host::HostCapabilities::all(), &root, "文書 1.docx", &open)).expect("picks 文書 5.docx");
        assert_eq!((n, chosen.as_str()), (5, "文書 5.docx"));

        // canWrite: false -> not_allowed_path.
        let denied = poll_ready(pick_candidate_name(&mem, host::HostCapabilities::all(), &ro_dir, "文書 1.docx", &open)).expect_err("read-only folder refused");
        assert_eq!(denied.expect("mapped Refused").0, "not_allowed_path");

        // Fallback without checkSaveTarget: listFolder scans pages and picks 文書 5.docx.
        let mut caps_no_check = host::HostCapabilities::all();
        caps_no_check.check_save_target = false;
        let (n2, chosen2) = poll_ready(pick_candidate_name(&mem, caps_no_check, &root, "文書 1.docx", &open)).expect("listFolder fallback picks 文書 5.docx");
        assert_eq!((n2, chosen2.as_str()), (5, "文書 5.docx"));

        // exists retry once: fail first saveFileAs with Exists -> retries with 文書 6.docx and succeeds, overwriteFileId is always None.
        mem.fail_next("saveFileAs", HostFailure::new(HostReason::Exists, "race"));
        let saved = poll_ready(place_blank_with_retry(&mem, &root, "文書 1.docx", 5, "文書 5.docx".to_string(), &open, b"PK".to_vec())).expect("1 retry succeeds");
        assert_eq!(saved.file_name, "文書 6.docx");
        let reqs = mem.save_as_requests();
        assert_eq!(reqs.len(), 2);
        assert!(reqs.iter().all(|(kind, _, _, over)| *kind == SaveKind::New && over.is_none()), "overwriteFileId is always None");

        // 2 consecutive exists -> fails with Exists -> D19 maps to not_allowed_path.
        mem.add_file(Some(&root), "文書 7.docx", b"existing7");
        mem.add_file(Some(&root), "文書 8.docx", b"existing8");
        let err = poll_ready(place_blank_with_retry(&mem, &root, "文書 1.docx", 7, "文書 7.docx".to_string(), &open, b"PK".to_vec())).expect_err("2nd exists aborts");
        assert_eq!(refused_of(&err).0, "not_allowed_path");
    }

    /// K-U24 (R11, R02): `add_result_json` and `save_result_json` match desktop schema and never contain host secrets.
    #[test]
    fn k0213_ku24_ai_result_json_shape_and_privacy() {
        for (kind, ext) in [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx"), (Kind::Diagram, "vsdx")] {
            let v = add_result_json("w2", kind, &format!("文書 2.{ext}"));
            let obj = v.as_object().expect("JSON object");
            let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
            keys.sort();
            assert_eq!(keys, vec!["dirty", "document_id", "kind", "name", "path"]);
            assert_eq!(obj["document_id"], "w2");
            assert_eq!(obj["kind"], ext);
            assert_eq!(obj["path"], Value::Null);
            assert_eq!(obj["dirty"], false);
            let serialized = v.to_string();
            for forbidden in ["F-root", "file-", "v1", "ROOTNAME", "PERSON"] {
                assert!(!serialized.contains(forbidden), "forbidden `{forbidden}` in {serialized}");
            }
        }
        let saved = save_result_json("w2");
        let obj = saved.as_object().expect("JSON object");
        let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, vec!["dirty", "document_id", "saved"]);
        assert_eq!(obj["saved"], true);
        assert_eq!(obj["dirty"], false);
    }

    /// K-U23 (R09): `HostBinding::is_never_saved_new_file` and `MemoryHost` multi-file save/lock/release/delete contract.
    #[test]
    fn k0213_ku23_binding_and_memory_host_multi_doc_lifecycle() {
        let mut binding = HostBinding::secondary("f-sec".into(), Some("F-root".into()), "v1".into());
        assert_eq!(binding.is_never_saved_new_file(), Some(("f-sec", "v1")));
        // Once saved (version advances), deleteFile MUST NEVER be called (D21).
        binding.version = "v2".into();
        assert_eq!(binding.is_never_saved_new_file(), None);
        // Primary binding never triggers deleteFile.
        let primary = HostBinding::primary(Some("F-root".into()), "v1".into());
        assert_eq!(primary.is_never_saved_new_file(), None);

        // MemoryHost: save secondary by file_id without clobbering primary; deleteFile enforces ifVersion.
        let mem = host::MemoryHost::new();
        let root = mem.add_folder(None, "Root", true);
        let f1 = mem.add_file(Some(&root), "orig.xlsx", b"orig");
        mem.set_current(Some(&f1));
        let added = poll_ready(mem.save_file_as(SaveAsRequest {
            kind: SaveKind::New,
            folder_id: root.clone(),
            name: "文書 2.docx".into(),
            bytes: b"blank".to_vec(),
            overwrite_file_id: None,
        }))
        .unwrap();
        let lock_v = poll_ready(mem.lock_file(added.file_id.clone())).unwrap();
        assert!(mem.is_locked(&added.file_id));
        // Save secondary file (not primary).
        let v2 = poll_ready(mem.save_file(Some(added.file_id.clone()), b"edited".to_vec(), lock_v.clone(), SaveTrigger::Auto)).unwrap();
        assert!(!v2.is_empty() && v2 != lock_v, "secondary save must advance version");
        assert_eq!(mem.bytes_of(&f1).as_deref(), Some(&b"orig"[..]), "primary file untouched");
        assert_eq!(mem.bytes_of(&added.file_id).as_deref(), Some(&b"edited"[..]), "secondary file updated");
        // deleteFile with stale initial version MUST fail with Conflict (D21).
        let del_err = poll_ready(mem.delete_file(added.file_id.clone(), lock_v)).expect_err("stale ifVersion rejected");
        assert_eq!(del_err.reason, HostReason::Conflict);
        assert!(mem.bytes_of(&added.file_id).is_some(), "saved file still exists");
        // releaseFile releases lock.
        poll_ready(mem.release_file(added.file_id.clone())).unwrap();
        assert!(!mem.is_locked(&added.file_id));
    }

    #[test]
    fn parse_kind_uses_canonical_extensions() {
        assert_eq!(parse_kind(&json!({ "kind": "docx" })), Ok(Kind::Document));
        assert_eq!(parse_kind(&json!({ "kind": "xlsx" })), Ok(Kind::Workbook));
        assert_eq!(parse_kind(&json!({ "kind": "pptx" })), Ok(Kind::Presentation));
        assert_eq!(parse_kind(&json!({ "kind": "vsdx" })), Ok(Kind::Diagram));
        let pdf_err = parse_kind(&json!({ "kind": "pdf" })).expect_err("pdf not addable");
        assert_eq!(pdf_err.0, "invalid_argument");
        assert!(pdf_err.1.contains("docx, xlsx, pptx, or vsdx"), "{}", pdf_err.1);
        let upper_err = parse_kind(&json!({ "kind": "DOCX" })).expect_err("exact lowercase preserved");
        assert_eq!(upper_err.0, "invalid_argument");
        let missing_err = parse_kind(&json!({})).expect_err("missing kind");
        assert_eq!(missing_err.0, "invalid_argument");
        assert!(missing_err.1.contains("docx, xlsx, pptx, or vsdx"), "{}", missing_err.1);
    }
}
