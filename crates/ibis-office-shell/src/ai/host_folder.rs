// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0212 (design `tasks/doc/test-design/K0212-K0213-web-ai-files.md`): the AI Assistant's folder tools `app_list_folder_files` and `app_get_folder_file` on a document the host gave (the browser's
//! ibisWorks). The host is only the way to the files: its `listFolder` gives the folder's list (each sub folder asked for in turn, as the file window does) and its `readFile` the contents of a
//! file, only read (`openFile` would replace the open document). The listing, the reading, the links and the checks of the paths are `ibis_doc_service::folder`'s, the desktop's own
//! (a [`MemoryFolder`] of what the host gave): the same tools, arguments and results. Nothing is kept after the call (no copy of the folder in the browser's storage), and the AI is told
//! only the paths from the document's folder and the text: no id, no folder's name, no person (R8).

use std::cell::RefCell;

use gpui_kit::{App, AsyncApp, Global};
use ibis_doc_service::folder::{self, MemoryFolder, Refused};
use serde_json::Value;

use crate::host::{self, HostBridge, HostFailure, HostReason, ListRequest, Purpose};

/// The `listFolder` calls one tool makes at most (D3): a folder of many sub folders is listed in part beyond them (`complete` false, as a folder cut by its depth or its size).
pub const LIST_CALLS_MAX: usize = 200;
/// The items asked for in a page of `listFolder` (the file window's).
const PAGE_LIMIT: u32 = 200;
/// The Markdown files whose contents a `type:` listing asks for at most (their heads hold the OKF type).
const HEADS_MAX: usize = 200;

/// Where the folder tools of a send read: the disk (the desktop's file) or the host (its document, and the folder the host said it is in: `None` when it said none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderPlace {
    Disk,
    Host(Option<String>),
}

struct Place(RefCell<FolderPlace>);

impl Global for Place {}

/// The place of a send (set when it starts, as `folder::set_root`): the host's when the host keeps the window's document; in the browser always the host's (it has no disk).
pub(crate) fn set_place(cx: &mut App, host_bound: bool, folder_id: Option<String>) {
    let place = if host_bound || cfg!(target_family = "wasm") { FolderPlace::Host(folder_id.filter(|_| host_bound)) } else { FolderPlace::Disk };
    match cx.try_global::<Place>() {
        Some(p) => *p.0.borrow_mut() = place,
        None => cx.set_global(Place(RefCell::new(place))),
    }
}

fn place(cx: &App) -> FolderPlace {
    cx.try_global::<Place>().map(|p| p.0.borrow().clone()).unwrap_or(if cfg!(target_family = "wasm") { FolderPlace::Host(None) } else { FolderPlace::Disk })
}

/// Whether the call is a folder tool this module answers (the window's document is the host's).
pub(crate) fn handles(cx: &App, name: &str) -> bool {
    matches!(name, "app_list_folder_files" | "app_get_folder_file" | "pptx_add_slides_from_folder") && matches!(place(cx), FolderPlace::Host(_))
}

/// The refusal a host's failure is told to the AI as (K-U3): its reason only, never the host's message (it may hold a person's or a company's name: D5).
pub fn refused_of(failure: &HostFailure) -> Refused {
    match failure.reason {
        HostReason::NoPermission => ("not_allowed_path", "the host did not allow reading it".to_string()),
        HostReason::NotFound => ("no_such_file", "the host did not find it".to_string()),
        HostReason::TooLarge => ("invalid_argument", "the file is too large to read".to_string()),
        HostReason::Locked | HostReason::Conflict | HostReason::ReadOnly | HostReason::Exists | HostReason::Unauthorized | HostReason::Network | HostReason::Other => unavailable(),
    }
}

fn unavailable() -> Refused {
    ("folder_unavailable", "the folder of the document cannot be read here".to_string())
}

/// A path that names a place outside the folder by itself (a full path, a drive, an address): the browser has none, and nothing is asked (R7; the desktop asks the person, K0194).
fn absolute(path: &str) -> bool {
    path.starts_with('/') || path.starts_with('\\') || path.as_bytes().get(1) == Some(&b':') || path.contains("://")
}

/// The files of the host's folder `root`: each file's path from it, its size and its id; `false` when the list was cut (too deep, too many, too many calls, a sub folder the host refused).
async fn gather(bridge: &dyn HostBridge, root: &str) -> Result<(Vec<(String, u64, String)>, bool), Refused> {
    let mut files = Vec::new();
    let mut complete = true;
    let mut calls = 0;
    let mut queue = std::collections::VecDeque::from([(root.to_string(), String::new(), 0usize)]);
    'folders: while let Some((id, prefix, depth)) = queue.pop_front() {
        let mut cursor = None;
        loop {
            if calls >= LIST_CALLS_MAX {
                complete = false;
                break 'folders;
            }
            calls += 1;
            let request = ListRequest { folder_id: Some(id.clone()), purpose: Purpose::Ai, include_folders: true, include_files: true, extensions: Vec::new(), cursor: cursor.take(), limit: PAGE_LIMIT };
            let listing = match bridge.list_folder(request).await {
                Ok(listing) => listing,
                Err(failure) if prefix.is_empty() => return Err(refused_of(&failure)),
                Err(_) => {
                    complete = false;
                    continue 'folders;
                }
            };
            for sub in listing.folders.iter().filter(|f| !f.name.starts_with('.') && !f.name.contains('/')) {
                if depth < folder::DEPTH_MAX {
                    queue.push_back((sub.id.clone(), format!("{prefix}{}/", sub.name), depth + 1));
                } else {
                    complete = false;
                }
            }
            for file in listing.files.iter().filter(|f| !f.name.starts_with('.') && !f.name.contains('/')) {
                if files.len() >= folder::FILES_MAX {
                    complete = false;
                    break 'folders;
                }
                files.push((format!("{prefix}{}", file.name), file.size, file.id.clone()));
            }
            // What the host finds only slowly is not waited for: the list is in part.
            if listing.deferred_cursor.is_some() {
                complete = false;
            }
            match listing.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
    }
    Ok((files, complete))
}

/// The contents of a file, asked of the host (at most what the tools read).
async fn fetch(bridge: &dyn HostBridge, id: &str) -> Result<Vec<u8>, Refused> {
    bridge.read_file(id.to_string(), folder::READ_BYTES_MAX).await.map_err(|f| refused_of(&f))
}

/// Run a folder tool on the host's folder (the window's document is the host's: [`handles`]). The error is the words for the AI, as the desktop's.
pub(crate) async fn call(cx: &mut AsyncApp, name: &str, args: &Value) -> Result<Value, String> {
    let place = cx.update(|app| place(app));
    run(place, name, args).await.map_err(|(code, message)| format!("{code}: {message}"))
}

async fn run(place: FolderPlace, name: &str, args: &Value) -> Result<Value, Refused> {
    let count = |key: &str, default: usize| args.get(key).and_then(Value::as_u64).map(|n| n as usize).unwrap_or(default);
    let subfolder = match args.get("folder").and_then(Value::as_str).filter(|f| !f.is_empty() && *f != ".") {
        Some(sub) => {
            if absolute(sub) {
                return Err(("not_allowed_path", "the path is outside the open folder".to_string()));
            }
            Some(folder::inside(sub)?)
        }
        None => None,
    };
    let vault_options = if name == "pptx_add_slides_from_folder" {
        let opts = ibis_doc_service::vault::parse_options(args)?;
        if args.get("output_path").and_then(Value::as_str).is_some() {
            return Err(("unsupported_operation", "output_path cannot be written to local disk in the browser host; omit output_path".to_string()));
        }
        Some(opts)
    } else {
        None
    };
    let path = match name {
        "app_get_folder_file" => {
            let Some(path) = args.get("path").and_then(Value::as_str) else { return Err(("invalid_argument", "`path` is needed".to_string())) };
            if args.get("from").and_then(Value::as_str).is_none() {
                // A path that leaves the folder is refused before the host is asked anything.
                if absolute(path) {
                    return Err(("not_allowed_path", "the path is outside the open folder".to_string()));
                }
                folder::inside(path)?;
            }
            Some(path.to_string())
        }
        _ => None,
    };
    let FolderPlace::Host(Some(root)) = place else { return Err(unavailable()) };
    let Some(bridge) = host::bridge_with(|c| c.list_folder && c.read_file) else { return Err(unavailable()) };
    let (files, mut complete) = gather(bridge.as_ref(), &root).await?;
    if let Some(opts) = vault_options {
        let scoped: Vec<(String, u64, String)> = match subfolder.as_deref() {
            Some(sub) => {
                let prefix = format!("{sub}/");
                files
                    .into_iter()
                    .filter_map(|(p, size, id)| p.strip_prefix(&prefix).map(|rel| (rel.to_string(), size, id)))
                    .collect()
            }
            None => files,
        };
        let id_of = |relative: &str| scoped.iter().find(|(p, _, _)| p == relative).map(|(_, _, id)| id.clone());
        let eligible_count = scoped.iter().filter(|(p, _, _)| ibis_doc_service::vault::is_eligible_markdown_candidate(p)).count();
        if eligible_count > HEADS_MAX {
            complete = false;
        }
        let mut source = MemoryFolder::new(scoped.iter().map(|(p, size, _)| (p.clone(), *size)), complete);
        let (listed, _) = folder::FolderSource::scan(&source);
        for relative in listed.iter().filter(|p| ibis_doc_service::vault::is_eligible_markdown_candidate(p)).take(HEADS_MAX) {
            if folder::readable(&source, relative).is_err() {
                continue;
            }
            if let Some(id) = id_of(relative) {
                if let Ok(bytes) = fetch(bridge.as_ref(), &id).await {
                    source.put(relative, bytes);
                }
            }
        }
        let result = ibis_doc_service::vault::generate_deck(&source, &opts)?;
        return Ok(ibis_doc_service::vault::result_metadata_json(&result, None, None));
    }
    let id_of = |relative: &str| files.iter().find(|(p, _, _)| p == relative).map(|(_, _, id)| id.clone());
    let mut source = MemoryFolder::new(files.iter().map(|(p, size, _)| (p.clone(), *size)), complete);
    match path {
        None => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            if folder::reads_heads(query) {
                let (listed, _) = folder::FolderSource::scan(&source);
                for relative in listed.iter().filter(|p| ibis_formats::document_types::name_has_ext(p, ibis_formats::document_types::EXT_MD)).take(HEADS_MAX) {
                    if folder::readable(&source, relative).is_err() {
                        continue;
                    }
                    if let Some(id) = id_of(relative) {
                        if let Ok(bytes) = fetch(bridge.as_ref(), &id).await {
                            source.put(relative, bytes);
                        }
                    }
                }
            }
            folder::list_in(&source, query, count("offset", 0))
        }
        Some(path) => {
            let from = args.get("from").and_then(Value::as_str);
            let relative = folder::resolve(&source, &path, from)?;
            folder::readable(&source, &relative)?;
            let id = id_of(&relative).ok_or_else(|| ("no_such_file", format!("{relative} was not found")))?;
            let bytes = fetch(bridge.as_ref(), &id).await?;
            source.put(&relative, bytes);
            folder::read_in(&source, &path, from, count("offset", 0), count("limit", folder::READ_CHARS))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K-U3: every reason of a host's failure is told as a code of the tools, without the host's words.
    #[test]
    fn k0212_host_failures_are_told_by_their_reason_only() {
        let reasons = [
            (HostReason::NoPermission, "not_allowed_path"),
            (HostReason::NotFound, "no_such_file"),
            (HostReason::TooLarge, "invalid_argument"),
            (HostReason::Unauthorized, "folder_unavailable"),
            (HostReason::Network, "folder_unavailable"),
            (HostReason::Other, "folder_unavailable"),
            (HostReason::Locked, "folder_unavailable"),
            (HostReason::Conflict, "folder_unavailable"),
            (HostReason::ReadOnly, "folder_unavailable"),
            (HostReason::Exists, "folder_unavailable"),
        ];
        for (reason, code) in reasons {
            let (got, words) = refused_of(&HostFailure::new(reason, "PERSON-9c1e of ROOTNAME-7f3a"));
            assert_eq!(got, code, "{reason:?}");
            assert!(!words.contains("PERSON") && !words.contains("ROOTNAME"), "{reason:?}: {words}");
        }
    }

    #[test]
    fn k0212_full_paths_drives_and_addresses_are_outside() {
        for path in ["/etc/passwd", "C:/x", "c:\\x", "\\\\server\\x", "https://x/y"] {
            assert!(absolute(path), "{path}");
        }
        for path in ["notes/plan.md", "[[plan]]", "../x", "%2e%2e/x"] {
            assert!(!absolute(path), "{path}");
        }
    }

    #[test]
    fn issue404_vault_t25_host_folder_runs_pptx_add_slides_from_folder() {
        use std::rc::Rc;
        use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(
                |p| RawWaker::new(p, &VTABLE),
                |_| {},
                |_| {},
                |_| {},
            );
            // SAFETY: no-op vtable with null pointer, never dereferenced.
            unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
        }
        fn poll_ready<F: std::future::Future>(fut: F) -> F::Output {
            let waker = noop_waker();
            let mut cx = Context::from_waker(&waker);
            let mut fut = std::pin::pin!(fut);
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(out) => out,
                Poll::Pending => panic!("MemoryHost future must resolve immediately"),
            }
        }

        let mem = host::MemoryHost::new();
        let root = mem.add_folder(None, "VAULT-HOST", true);
        let concepts = mem.add_folder(Some(&root), "concepts", true);
        mem.add_file(Some(&root), "index.md", b"---\ntitle: Host Deck\n---\n");
        mem.add_file(Some(&concepts), "a.md", b"---\ntype: concept\ntitle: Host Alpha\n---\n# Host Alpha\n- Item A\n");
        mem.add_file(Some(&concepts), "b.md", b"---\ntype: concept\ntitle: Host Beta\n---\n# Host Beta\n- Item B\n");
        mem.add_file(Some(&root), "secrets.md", b"# Secret\nHOST_SECRET_SHOULD_NOT_BE_READ\n");
        mem.add_file(Some(&root), ".env", b"KEY=1\n");

        host::install(Rc::new(mem.clone()), host::HostCapabilities::all(), host::HostOptions::default());
        let res = poll_ready(run(
            FolderPlace::Host(Some(root)),
            "pptx_add_slides_from_folder",
            &serde_json::json!({ "query": "type:concept", "theme": "gaia" }),
        ));
        host::uninstall();

        let val = res.expect("host_folder pptx_add_slides_from_folder");
        assert_eq!(val["kind"], "pptx");
        assert_eq!(val["slide_count"], 4);
        assert_eq!(val["notes_included"], 2);
        assert_eq!(val["theme"], "gaia");
        assert_eq!(val["sources"], serde_json::json!(["concepts/a.md", "concepts/b.md"]));
        assert_eq!(val["excluded"]["sensitive"], 1);
    }
}
