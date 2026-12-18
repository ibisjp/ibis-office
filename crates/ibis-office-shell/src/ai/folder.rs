// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The AI Assistant's door to the folder tools `app_list_folder_files` and `app_get_folder_file` (GitHub issue #283, design `tasks/doc/design/283-okf-folder.md`; K0194). The tools are the catalog's (the MCP
//! server has them too, and `ibis_doc_service::folder` does the listing and the reading: one implementation); this decides which folder: the folder of the file the window has open (it is set when a
//! send starts).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, Global};
use serde_json::Value;

use crate::folder_access::{self, FolderPort, Refused};

struct Root(RefCell<Option<PathBuf>>);

impl Global for Root {}

/// The open folder for the tools: the folder of the window's file (none for a document not saved yet).
pub(crate) fn set_root(cx: &mut App, file: Option<PathBuf>) {
    let dir = file.and_then(|f| f.parent().map(Path::to_path_buf)).filter(|d| !d.as_os_str().is_empty());
    match cx.try_global::<Root>() {
        Some(root) => *root.0.borrow_mut() = dir,
        None => cx.set_global(Root(RefCell::new(dir))),
    }
}

fn root(cx: &App) -> Option<PathBuf> {
    cx.try_global::<Root>().and_then(|r| r.0.borrow().clone())
}

/// The folders the person answered about while the app runs (K0194: kept in memory only: after the app ends they are asked about again; nothing is written to the settings).
#[derive(Default)]
struct Decisions {
    allowed: Vec<PathBuf>,
    denied: Vec<PathBuf>,
}

struct Answers(RefCell<Decisions>);

impl Global for Answers {}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The folder of a file the call names by its full path, when it is not the window's own folder (a call that does not name one, or names a file of the window's folder, has none).
fn outside_folder(cx: &App, name: &str, args: &Value) -> Option<PathBuf> {
    if !matches!(name, "app_get_folder_file" | "app_open_document" | "app_get_pdf_text" | "app_get_pdf_ua_report") {
        return None;
    }
    let path = Path::new(args.get("path").and_then(Value::as_str)?);
    if !path.is_absolute() {
        return None;
    }
    let dir = real(path.parent()?);
    (root(cx).map(|r| real(&r)) != Some(dir.clone())).then_some(dir)
}

/// The folder a call needs the person's answer about and has none for.
pub(crate) fn undecided(cx: &App, name: &str, args: &Value) -> Option<PathBuf> {
    let dir = outside_folder(cx, name, args)?;
    let known = cx.try_global::<Answers>().is_some_and(|a| {
        let a = a.0.borrow();
        a.allowed.contains(&dir) || a.denied.contains(&dir)
    });
    (!known).then_some(dir)
}

/// The answers (made when the first is given).
fn answers(cx: &mut App) -> &Answers {
    if cx.try_global::<Answers>().is_none() {
        cx.set_global(Answers(RefCell::new(Decisions::default())));
    }
    cx.global::<Answers>()
}

/// The person's answer about a folder.
pub(crate) fn decide(cx: &mut App, folder: &Path, allow: bool) {
    let folder = real(folder);
    let mut d = answers(cx).0.borrow_mut();
    d.allowed.retain(|f| *f != folder);
    d.denied.retain(|f| *f != folder);
    if allow { d.allowed.push(folder) } else { d.denied.push(folder) }
}

/// A call that names a file outside the window's folder runs only in a folder the person allowed.
pub(crate) fn authorize(cx: &App, name: &str, args: &Value) -> Result<(), String> {
    let Some(dir) = outside_folder(cx, name, args) else { return Ok(()) };
    let allowed = cx.try_global::<Answers>().is_some_and(|a| a.0.borrow().allowed.contains(&dir));
    if allowed { Ok(()) } else { Err(format!("access_denied: the person did not allow reading files of the folder {}", dir.display())) }
}

/// The folders a file may be opened from: the window's own and the ones the person allowed.
pub(crate) fn allowed_dirs(cx: &App) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = root(cx).into_iter().collect();
    if let Some(a) = cx.try_global::<Answers>() {
        dirs.extend(a.0.borrow().allowed.iter().cloned());
    }
    dirs
}

/// Register the port (the Assistant, once).
pub(crate) fn install(cx: &mut App) {
    folder_access::register(cx, Rc::new(Port));
}

/// Run one of the folder tools (`None` if the name is not theirs).
pub(crate) fn call(cx: &mut App, name: &str, args: &Value) -> Option<Result<Value, String>> {
    let count = |key: &str, default: usize| args.get(key).and_then(Value::as_u64).map(|n| n as usize).unwrap_or(default);
    let result = match name {
        "app_list_folder_files" => folder_access::list(cx, args.get("query").and_then(Value::as_str).unwrap_or(""), count("offset", 0)),
        "app_get_folder_file" => {
            let Some(path) = args.get("path").and_then(Value::as_str) else { return Some(Err("invalid_argument: `path` is needed".to_string())) };
            // A full path: the file's own folder is the root (the window's folder needs no answer; another one the person's).
            if Path::new(path).is_absolute() {
                if let Err(e) = authorize(cx, name, args) {
                    return Some(Err(e));
                }
                let p = Path::new(path);
                let (Some(dir), Some(file)) = (p.parent(), p.file_name().and_then(|f| f.to_str())) else { return Some(Err("invalid_argument: not a file".to_string())) };
                let r = ibis_doc_service::folder::read(dir, file, None, count("offset", 0), count("limit", ibis_doc_service::folder::READ_CHARS));
                return Some(r.map_err(|(code, message)| format!("{code}: {message}")));
            }
            folder_access::read(cx, path, args.get("from").and_then(Value::as_str), count("offset", 0), count("limit", ibis_doc_service::folder::READ_CHARS))
        }
        _ => return None,
    };
    Some(result.map_err(|(code, message)| format!("{code}: {message}")))
}

struct Port;

impl FolderPort for Port {
    fn list(&self, cx: &mut App, query: &str, offset: usize) -> Result<Value, Refused> {
        let root = root(cx).ok_or(("folder_unavailable", "the document is not in a folder (save it first)".to_string()))?;
        ibis_doc_service::folder::list(&root, query, offset)
    }

    fn read(&self, cx: &mut App, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
        let root = root(cx).ok_or(("folder_unavailable", "the document is not in a folder (save it first)".to_string()))?;
        ibis_doc_service::folder::read(&root, path, from, offset, limit)
    }
}
