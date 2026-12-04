// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The AI Assistant's `folder_list` and `folder_read` (GitHub issue #283, design `tasks/doc/design/283-okf-folder.md`).
//!
//! The open folder is the folder of the file the window has open (it is set when a send starts). The tools read text only, never leave that folder (no `..`, no absolute
//! path, no drive, no link that points out of it) and never change anything. `type:<kind>` in `folder_list` and the Wiki links of `folder_read` are OKF's
//! (`ibis_formats::okf`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, Global};
use serde_json::{Value, json};

use crate::folder_access::{self, FolderPort, Refused};

use super::tools::ToolDef;

/// The files listed at most (a folder with more is listed in part, and a Wiki link by a bare name is then not trusted).
const FILES_MAX: usize = 5000;
/// How deep the folders are looked into.
const DEPTH_MAX: usize = 12;
/// The files in a page of `folder_list`.
const PAGE: usize = 50;
/// How much of a Markdown file is read to find its `type`.
const HEAD_BYTES: usize = 64 * 1024;
/// A file larger than this is not read.
const READ_BYTES_MAX: u64 = 4 * 1024 * 1024;
/// The characters in a page of `folder_read` unless the AI asks for fewer.
const READ_CHARS: usize = 16_000;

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

/// Register the port (the Assistant, once).
pub(crate) fn install(cx: &mut App) {
    folder_access::register(cx, Rc::new(Port));
}

/// The tools the AI is told about (they only read).
pub(crate) fn definitions() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "folder_list".into(),
            description: "List the files of the folder the document is in (50 at a time). `query` is a part of the path, or `type:<kind>` for the OKF knowledge items (Markdown with a frontmatter `type`) of that kind. `next` in the answer is the offset of the next page.".into(),
            parameters: json!({"type": "object", "properties": {"query": {"type": "string"}, "offset": {"type": "integer", "minimum": 0}}}),
            edits: false,
        },
        ToolDef {
            name: "folder_read".into(),
            description: "Read a text file of that folder. With `from` (a file of the folder), `path` may be a link relative to it, `/path` from the folder's root, or a Wiki link such as `[[name]]`.".into(),
            parameters: json!({"type": "object", "properties": {"path": {"type": "string"}, "from": {"type": "string"}, "offset": {"type": "integer", "minimum": 0}, "limit": {"type": "integer", "minimum": 1}}, "required": ["path"]}),
            edits: false,
        },
    ]
}

/// Run one of the folder tools (`None` if the name is not theirs).
pub(crate) fn call(cx: &mut App, name: &str, args: &Value) -> Option<Result<Value, String>> {
    let count = |key: &str, default: usize| args.get(key).and_then(Value::as_u64).map(|n| n as usize).unwrap_or(default);
    let result = match name {
        "folder_list" => folder_access::list(cx, args.get("query").and_then(Value::as_str).unwrap_or(""), count("offset", 0)),
        "folder_read" => {
            let Some(path) = args.get("path").and_then(Value::as_str) else { return Some(Err("invalid_argument: `path` is needed".to_string())) };
            folder_access::read(cx, path, args.get("from").and_then(Value::as_str), count("offset", 0), count("limit", READ_CHARS))
        }
        _ => return None,
    };
    Some(result.map_err(|(code, message)| format!("{code}: {message}")))
}

/// The files under `root` (paths from it, with `/`), sorted; hidden names are left out. `false` when the listing was cut.
fn scan(root: &Path) -> (Vec<String>, bool) {
    let mut files = Vec::new();
    let mut complete = true;
    let mut stack = vec![(root.to_path_buf(), String::new(), 0usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            // A link is not followed (it may lead out of the folder).
            if kind.is_symlink() {
                continue;
            }
            let path = format!("{prefix}{name}");
            if kind.is_dir() {
                if depth < DEPTH_MAX {
                    stack.push((entry.path(), format!("{path}/"), depth + 1));
                } else {
                    complete = false;
                }
            } else if files.len() < FILES_MAX {
                files.push(path);
            } else {
                complete = false;
            }
        }
    }
    files.sort();
    (files, complete)
}

/// The `type` of each knowledge item among `files`.
fn kinds(root: &Path, files: &[String]) -> BTreeMap<String, String> {
    use std::io::Read as _;
    let mut types = BTreeMap::new();
    for path in files.iter().filter(|p| p.ends_with(".md")) {
        let mut head = Vec::new();
        let Ok(file) = std::fs::File::open(root.join(path)) else { continue };
        if file.take(HEAD_BYTES as u64).read_to_end(&mut head).is_err() {
            continue;
        }
        let text = String::from_utf8_lossy(&head);
        if let Ok(Some(metadata)) = ibis_formats::okf::concept(path, &text) {
            if let Some(kind) = metadata.get("type").and_then(Value::as_str) {
                types.insert(path.clone(), kind.to_string());
            }
        }
    }
    types
}

/// A path inside the folder, as written with `/` from its root: no `..`, no drive, no absolute path, no backslash, no empty part.
fn inside(path: &str) -> Result<String, Refused> {
    let refuse = || ("not_allowed_path", "the path is outside the open folder".to_string());
    let path = path.strip_prefix('/').unwrap_or(path);
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.contains('\0') || path.starts_with('/') {
        return Err(refuse());
    }
    if path.split('/').any(|part| part.is_empty() || part == ".." || part == ".") {
        return Err(refuse());
    }
    Ok(path.to_string())
}

struct Port;

impl FolderPort for Port {
    fn list(&self, cx: &mut App, query: &str, offset: usize) -> Result<Value, Refused> {
        let root = root(cx).ok_or(("folder_unavailable", "the document is not in a folder (save it first)".to_string()))?;
        let (files, _) = scan(&root);
        let types = if query.trim().to_lowercase().starts_with("type:") { kinds(&root, &files) } else { BTreeMap::new() };
        let matching: Vec<&String> = files.iter().filter(|p| ibis_formats::okf::query_matches(&types, p, query.trim())).collect();
        let page: Vec<&&String> = matching.iter().skip(offset).take(PAGE).collect();
        let next = (offset + PAGE < matching.len()).then_some(offset + PAGE);
        Ok(json!({"files": page, "next": next}))
    }

    fn read(&self, cx: &mut App, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
        let root = root(cx).ok_or(("folder_unavailable", "the document is not in a folder (save it first)".to_string()))?;
        let relative = match from {
            Some(from) => {
                let from = inside(from)?;
                let (files, complete) = scan(&root);
                let resolved = ibis_formats::okf::reference_path(&files, complete, &from, path).map_err(|message| {
                    let code = if message.contains("ambiguous") { "ambiguous_link" } else if message.contains("not found") { "no_such_file" } else { "not_allowed_path" };
                    (code, message)
                })?;
                inside(&resolved)?
            }
            None => inside(path)?,
        };
        let full = root.join(&relative);
        // A hidden name or a link out of the folder is not read.
        if relative.split('/').any(|part| part.starts_with('.')) {
            return Err(("not_allowed_path", "hidden files are not read".to_string()));
        }
        let real = full.canonicalize().map_err(|_| ("no_such_file", format!("{relative} was not found")))?;
        let real_root = root.canonicalize().map_err(|_| ("folder_unavailable", "the folder cannot be read".to_string()))?;
        if !real.starts_with(&real_root) {
            return Err(("not_allowed_path", "the path leads out of the open folder".to_string()));
        }
        let meta = std::fs::metadata(&real).map_err(|_| ("no_such_file", format!("{relative} was not found")))?;
        if !meta.is_file() {
            return Err(("invalid_argument", format!("{relative} is not a file")));
        }
        if meta.len() > READ_BYTES_MAX {
            return Err(("invalid_argument", format!("{relative} is too large to read")));
        }
        let bytes = std::fs::read(&real).map_err(|_| ("no_such_file", format!("{relative} could not be read")))?;
        if bytes.contains(&0) {
            return Err(("invalid_argument", format!("{relative} is not a text file")));
        }
        let text = String::from_utf8_lossy(&bytes);
        let total = text.chars().count();
        let shown: String = text.chars().skip(offset).take(limit.clamp(1, READ_CHARS)).collect();
        let end = offset + shown.chars().count();
        Ok(json!({"path": relative, "from": from, "text": shown, "offset": offset, "next": (end < total).then_some(end), "characters": total}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ibis-folder-283-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("metrics")).unwrap();
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        std::fs::write(dir.join("metrics/revenue.md"), "---\ntype: Metric\n---\nRevenue. See [[churn]] and [[notes/plan]].\n").unwrap();
        std::fs::write(dir.join("metrics/churn.md"), "---\ntype: Metric\n---\nChurn.\n").unwrap();
        std::fs::write(dir.join("notes/plan.md"), "---\ntype: Plan\n---\nThe plan.\n").unwrap();
        std::fs::write(dir.join("notes/churn.md"), "---\ntype: Note\n---\nAnother churn.\n").unwrap();
        std::fs::write(dir.join("index.md"), "---\ntype: Metric\n---\nIndex.\n").unwrap();
        std::fs::write(dir.join("doc.xlsx"), b"PK\0\0").unwrap();
        std::fs::write(dir.join(".secret.md"), "---\ntype: Metric\n---\n").unwrap();
        dir
    }

    // The folder tools are tried through `Port` with the root given straight (the global needs an `App`).
    fn list(dir: &Path, query: &str, offset: usize) -> Value {
        let (files, _) = scan(dir);
        let types = if query.to_lowercase().starts_with("type:") { kinds(dir, &files) } else { BTreeMap::new() };
        let matching: Vec<&String> = files.iter().filter(|p| ibis_formats::okf::query_matches(&types, p, query)).collect();
        json!({"files": matching.iter().skip(offset).take(PAGE).collect::<Vec<_>>()})
    }

    #[test]
    fn ai283_list_filters_by_type_and_leaves_hidden_and_index_out() {
        let dir = fixture("list");
        let all = list(&dir, "", 0);
        let names: Vec<&str> = all["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert!(names.contains(&"metrics/revenue.md") && names.contains(&"doc.xlsx"));
        assert!(!names.iter().any(|n| n.starts_with('.')), "hidden files are not listed: {names:?}");
        let metrics = list(&dir, "TYPE:metric", 0);
        let names: Vec<&str> = metrics["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(names, ["metrics/churn.md", "metrics/revenue.md"], "index.md and the hidden file are not knowledge items");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ai283_paths_cannot_leave_the_folder() {
        for bad in ["../x", "a/../b", "/etc/passwd/..", "C:/x", "a\\b", "a//b", "", "./a"] {
            assert!(inside(bad).is_err(), "{bad}");
        }
        assert_eq!(inside("/metrics/a.md").unwrap(), "metrics/a.md");
        assert_eq!(inside("metrics/a.md").unwrap(), "metrics/a.md");
    }

    #[test]
    fn ai283_wiki_links_follow_and_ambiguity_is_refused() {
        let dir = fixture("wiki");
        let (files, complete) = scan(&dir);
        assert!(complete);
        let resolve = |from: &str, link: &str| ibis_formats::okf::reference_path(&files, complete, from, link);
        assert_eq!(resolve("metrics/revenue.md", "[[notes/plan]]").unwrap(), "notes/plan.md");
        assert_eq!(resolve("metrics/revenue.md", "[[plan]]").unwrap(), "notes/plan.md");
        assert!(resolve("metrics/revenue.md", "[[churn]]").is_err(), "two files named churn: the root-relative path is asked for");
        assert_eq!(resolve("metrics/revenue.md", "[[metrics/churn]]").unwrap(), "metrics/churn.md");
        assert_eq!(resolve("metrics/revenue.md", "churn.md").unwrap(), "metrics/churn.md");
        assert!(resolve("metrics/revenue.md", "../../x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
