// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The files of a folder as the tools `app_list_folder_files` and `app_get_folder_file` give them (GitHub issue #283, design `tasks/doc/design/283-okf-folder.md`; K0194: one implementation for the MCP
//! server and the AI Assistant, which asks the person before a folder outside the document's).
//!
//! The tools read text only, never leave the folder they are given (no `..`, no drive, no link that points out of it) and never change anything. `type:<kind>` in the listing and the Wiki links
//! of a read are OKF's (`ibis_formats::okf`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// A refusal: its code and the words for the client.
pub type Refused = (&'static str, String);

/// The files listed at most (a folder with more is listed in part, and a Wiki link by a bare name is then not trusted).
pub const FILES_MAX: usize = 5000;
/// How deep the folders are looked into.
pub const DEPTH_MAX: usize = 12;
/// The files in a page of the listing.
pub const PAGE: usize = 50;
/// How much of a Markdown file is read to find its `type`.
pub const HEAD_BYTES: usize = 64 * 1024;
/// A file larger than this is not read.
pub const READ_BYTES_MAX: u64 = 4 * 1024 * 1024;
/// The characters in a page of a read unless the client asks for fewer.
pub const READ_CHARS: usize = 16_000;

/// What a path of the folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A file, and its size in bytes.
    File(u64),
    Folder,
    Missing,
}

/// Where the files of a folder are read from (K0212: one implementation of the listing and the reading for every source): the disk ([`DiskFolder`]: the desktop's AI Assistant and the MCP server)
/// or a host's storage taken into memory ([`MemoryFolder`]: the browser's AI Assistant, whose host gives the list and the contents of the files).
pub trait FolderSource {
    /// The files (paths from the folder's root, with `/`), sorted, hidden names left out; `false` when the listing was cut (too deep or too many).
    fn scan(&self) -> (Vec<String>, bool);
    /// What `relative` (a path [`inside`] the folder, not hidden) is; a refusal when it leads out of the folder or the folder cannot be read.
    fn entry(&self, relative: &str) -> Result<Entry, Refused>;
    /// The contents of the file `relative` (one [`FolderSource::entry`] said is a file).
    fn bytes(&self, relative: &str) -> Result<Vec<u8>, Refused>;
    /// The first [`HEAD_BYTES`] of the file `relative` (where its OKF `type` is), if it can be read.
    fn head(&self, relative: &str) -> Option<Vec<u8>>;
}

/// A folder on the disk.
pub struct DiskFolder<'a>(pub &'a Path);

impl FolderSource for DiskFolder<'_> {
    fn scan(&self) -> (Vec<String>, bool) {
        let root = self.0;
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

    fn entry(&self, relative: &str) -> Result<Entry, Refused> {
        let Ok(real) = self.0.join(relative).canonicalize() else { return Ok(Entry::Missing) };
        let real_root = self.0.canonicalize().map_err(|_| ("folder_unavailable", "the folder cannot be read".to_string()))?;
        // A link out of the folder is not read.
        if !real.starts_with(&real_root) {
            return Err(("not_allowed_path", "the path leads out of the open folder".to_string()));
        }
        Ok(match std::fs::metadata(&real) {
            Ok(meta) if meta.is_file() => Entry::File(meta.len()),
            Ok(_) => Entry::Folder,
            Err(_) => Entry::Missing,
        })
    }

    fn bytes(&self, relative: &str) -> Result<Vec<u8>, Refused> {
        std::fs::read(self.real(relative)).map_err(|_| ("no_such_file", format!("{relative} could not be read")))
    }

    fn head(&self, relative: &str) -> Option<Vec<u8>> {
        use std::io::Read as _;
        let mut head = Vec::new();
        let file = std::fs::File::open(self.0.join(relative)).ok()?;
        file.take(HEAD_BYTES as u64).read_to_end(&mut head).ok()?;
        Some(head)
    }
}

impl DiskFolder<'_> {
    fn real(&self, relative: &str) -> PathBuf {
        let full = self.0.join(relative);
        full.canonicalize().unwrap_or(full)
    }
}

/// A folder whose list and contents were taken from somewhere else (the host's storage in the browser, K0212): the files and their sizes; the contents of those that were fetched.
#[derive(Clone, Debug, Default)]
pub struct MemoryFolder {
    files: BTreeMap<String, (u64, Option<Vec<u8>>)>,
    complete: bool,
}

impl MemoryFolder {
    /// The files (paths from the folder's root with `/`, and their sizes) and whether the list is all of the folder. Hidden names are left out and at most [`FILES_MAX`] are kept, as on the disk.
    pub fn new(files: impl IntoIterator<Item = (String, u64)>, complete: bool) -> Self {
        let mut kept = BTreeMap::new();
        let mut complete = complete;
        for (path, size) in files {
            if inside(&path).is_err() || path.split('/').any(|part| part.starts_with('.')) {
                continue;
            }
            if kept.len() >= FILES_MAX {
                complete = false;
                break;
            }
            kept.insert(path, (size, None));
        }
        Self { files: kept, complete }
    }

    /// The contents of a file of the list, fetched.
    pub fn put(&mut self, relative: &str, bytes: Vec<u8>) {
        if let Some(file) = self.files.get_mut(relative) {
            file.1 = Some(bytes);
        }
    }
}

impl FolderSource for MemoryFolder {
    fn scan(&self) -> (Vec<String>, bool) {
        (self.files.keys().cloned().collect(), self.complete)
    }

    fn entry(&self, relative: &str) -> Result<Entry, Refused> {
        if let Some((size, _)) = self.files.get(relative) {
            return Ok(Entry::File(*size));
        }
        let folder = format!("{relative}/");
        Ok(if self.files.range(folder.clone()..).next().is_some_and(|(p, _)| p.starts_with(&folder)) { Entry::Folder } else { Entry::Missing })
    }

    fn bytes(&self, relative: &str) -> Result<Vec<u8>, Refused> {
        self.files.get(relative).and_then(|(_, b)| b.clone()).ok_or_else(|| ("no_such_file", format!("{relative} could not be read")))
    }

    fn head(&self, relative: &str) -> Option<Vec<u8>> {
        self.files.get(relative)?.1.as_ref().map(|b| b[..b.len().min(HEAD_BYTES)].to_vec())
    }
}

/// The files under `root` (paths from it, with `/`), sorted; hidden names are left out. `false` when the listing was cut.
pub fn scan(root: &Path) -> (Vec<String>, bool) {
    DiskFolder(root).scan()
}

/// The `type` of each knowledge item among `files`.
pub fn kinds(source: &dyn FolderSource, files: &[String]) -> BTreeMap<String, String> {
    let mut types = BTreeMap::new();
    for path in files.iter().filter(|p| ibis_formats::document_types::name_has_ext(p, ibis_formats::document_types::EXT_MD)) {
        let Some(head) = source.head(path) else { continue };
        let text = String::from_utf8_lossy(&head);
        if let Ok(Some(metadata)) = ibis_formats::okf::concept(path, &text) {
            if let Some(kind) = metadata.get("type").and_then(Value::as_str) {
                types.insert(path.clone(), kind.to_string());
            }
        }
    }
    types
}

/// Whether the listing for `query` reads the heads of the Markdown files (a `type:<kind>` query): a source that fetches contents fetches those first (K0212).
pub fn reads_heads(query: &str) -> bool {
    query.trim().to_lowercase().starts_with("type:")
}

/// A path inside the folder, as written with `/` from its root: no `..`, no drive, no absolute path, no backslash, no empty part.
pub fn inside(path: &str) -> Result<String, Refused> {
    let refuse = || ("not_allowed_path", "the path is outside the open folder".to_string());
    let path = path.strip_prefix('/').unwrap_or(path);
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.contains('\0') || path.starts_with('/') {
        return Err(refuse());
    }
    // `%2e` is a dot written as a URL would (a part made of them is `..` to whoever decodes it).
    let dots = |part: &str| part.to_ascii_lowercase().replace("%2e", ".");
    if path.split('/').any(|part| part.is_empty() || matches!(dots(part).as_str(), ".." | ".")) {
        return Err(refuse());
    }
    Ok(path.to_string())
}

/// The listing of `root`: the files whose path contains `query` (or, for `type:<kind>`, whose OKF knowledge item has that type), `PAGE` from `offset`. `{"files": [...], "next": <offset or null>}`.
pub fn list(root: &Path, query: &str, offset: usize) -> Result<Value, Refused> {
    list_in(&DiskFolder(root), query, offset)
}

/// [`list`] of any source.
pub fn list_in(source: &dyn FolderSource, query: &str, offset: usize) -> Result<Value, Refused> {
    let (files, _) = source.scan();
    let types = if reads_heads(query) { kinds(source, &files) } else { BTreeMap::new() };
    let matching: Vec<&String> = files.iter().filter(|p| ibis_formats::okf::query_matches(&types, p, query.trim())).collect();
    let page: Vec<&&String> = matching.iter().skip(offset).take(PAGE).collect();
    let next = (offset + PAGE < matching.len()).then_some(offset + PAGE);
    Ok(json!({"files": page, "next": next}))
}

/// The path from the folder's root that `path` (with `from`: an OKF URI reference or a Wiki link, see [`read`]) names; refused when it leaves the folder or names a hidden file.
pub fn resolve(source: &dyn FolderSource, path: &str, from: Option<&str>) -> Result<String, Refused> {
    let relative = match from {
        Some(from) => {
            let from = inside(from)?;
            let (files, complete) = source.scan();
            let resolved = ibis_formats::okf::reference_path(&files, complete, &from, path).map_err(|message| {
                let code = if message.contains("ambiguous") { "ambiguous_link" } else if message.contains("not found") { "no_such_file" } else { "not_allowed_path" };
                (code, message)
            })?;
            inside(&resolved)?
        }
        None => inside(path)?,
    };
    // A hidden name is not read.
    if relative.split('/').any(|part| part.starts_with('.')) {
        return Err(("not_allowed_path", "hidden files are not read".to_string()));
    }
    Ok(relative)
}

/// What [`read`] would do with the file `relative` before its contents: `Ok` when it is a file small enough to read (a source that fetches contents fetches it then), the refusal otherwise.
pub fn readable(source: &dyn FolderSource, relative: &str) -> Result<(), Refused> {
    match source.entry(relative)? {
        Entry::Missing => Err(("no_such_file", format!("{relative} was not found"))),
        Entry::Folder => Err(("invalid_argument", format!("{relative} is not a file"))),
        Entry::File(size) if size > READ_BYTES_MAX => Err(too_large(relative)),
        Entry::File(_) => Ok(()),
    }
}

fn too_large(relative: &str) -> Refused {
    ("invalid_argument", format!("{relative} is too large to read"))
}

/// The file `path` of `root`. With `from` (a file of the folder), `path` is an OKF URI reference (relative to `from`, or `/…` from the folder's root) or a Wiki link (`[[name]]`).
pub fn read(root: &Path, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
    read_in(&DiskFolder(root), path, from, offset, limit)
}

/// [`read`] of any source.
pub fn read_in(source: &dyn FolderSource, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
    let relative = resolve(source, path, from)?;
    readable(source, &relative)?;
    let bytes = source.bytes(&relative)?;
    // The size the list gave may be wrong: what was read is what counts.
    if bytes.len() as u64 > READ_BYTES_MAX {
        return Err(too_large(&relative));
    }
    if bytes.contains(&0) {
        return Err(("invalid_argument", format!("{relative} is not a text file")));
    }
    let text = String::from_utf8_lossy(&bytes);
    let total = text.chars().count();
    let shown: String = text.chars().skip(offset).take(limit.clamp(1, READ_CHARS)).collect();
    let end = offset + shown.chars().count();
    Ok(json!({"path": relative, "from": from, "text": shown, "offset": offset, "next": (end < total).then_some(end), "characters": total}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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

    #[test]
    fn k0194_folder_list_filters_by_type_and_leaves_hidden_and_index_out() {
        let dir = fixture("list");
        let all = list(&dir, "", 0).unwrap();
        let names: Vec<&str> = all["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert!(names.contains(&"metrics/revenue.md") && names.contains(&"doc.xlsx"));
        assert!(!names.iter().any(|n| n.starts_with('.')), "hidden files are not listed: {names:?}");
        let metrics = list(&dir, "TYPE:metric", 0).unwrap();
        let names: Vec<&str> = metrics["files"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(names, ["metrics/churn.md", "metrics/revenue.md"], "index.md and the hidden file are not knowledge items");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn k0194_folder_paths_cannot_leave_the_folder() {
        for bad in ["../x", "a/../b", "/etc/passwd/..", "C:/x", "a\\b", "a//b", "", "./a", "%2e%2e/x", "a/%2E%2e/b", "https://x"] {
            assert!(inside(bad).is_err(), "{bad}");
        }
        assert_eq!(inside("/metrics/a.md").unwrap(), "metrics/a.md");
        assert_eq!(inside("metrics/a.md").unwrap(), "metrics/a.md");
    }

    /// The fixture's files as a host gives them (the list with sizes, then the contents of every file), as the browser's Assistant takes them (K0212).
    fn in_memory(dir: &Path) -> MemoryFolder {
        let (files, complete) = DiskFolder(dir).scan();
        let sized: Vec<(String, u64)> = files.iter().map(|f| (f.clone(), std::fs::metadata(dir.join(f)).unwrap().len())).collect();
        let mut memory = MemoryFolder::new(sized.into_iter().chain([(".secret.md".to_string(), 3)]), complete);
        for f in &files {
            memory.put(f, std::fs::read(dir.join(f)).unwrap());
        }
        memory
    }

    /// K0212 K-U1: the same folder from the disk and from memory gives the same answers, word for word (one implementation).
    #[test]
    fn k0212_disk_and_memory_answer_the_same() {
        let dir = fixture("k0212");
        let memory = in_memory(&dir);
        let disk = DiskFolder(&dir);
        let both = |f: &dyn Fn(&dyn FolderSource) -> Result<Value, Refused>| (f(&disk), f(&memory));
        let cases: Vec<(&str, Box<dyn Fn(&dyn FolderSource) -> Result<Value, Refused>>)> = vec![
            ("list all", Box::new(|s| list_in(s, "", 0))),
            ("list type", Box::new(|s| list_in(s, "TYPE:metric", 0))),
            ("list from 50", Box::new(|s| list_in(s, "", 50))),
            ("read plan", Box::new(|s| read_in(s, "notes/plan.md", None, 0, READ_CHARS))),
            ("ambiguous", Box::new(|s| read_in(s, "[[churn]]", Some("metrics/revenue.md"), 0, READ_CHARS))),
            ("wiki path", Box::new(|s| read_in(s, "[[notes/plan]]", Some("metrics/revenue.md"), 0, READ_CHARS))),
            ("escape", Box::new(|s| read_in(s, "../x", None, 0, READ_CHARS))),
            ("encoded escape", Box::new(|s| read_in(s, "%2e%2e/x", None, 0, READ_CHARS))),
            ("hidden", Box::new(|s| read_in(s, ".secret.md", None, 0, READ_CHARS))),
            ("binary", Box::new(|s| read_in(s, "doc.xlsx", None, 0, READ_CHARS))),
            ("folder", Box::new(|s| read_in(s, "notes", None, 0, READ_CHARS))),
            ("missing", Box::new(|s| read_in(s, "notes/none.md", None, 0, READ_CHARS))),
            ("page", Box::new(|s| read_in(s, "metrics/revenue.md", None, 5, 7))),
        ];
        for (name, case) in &cases {
            let (d, m) = both(case.as_ref());
            assert_eq!(d, m, "{name}");
        }
        assert_eq!(list_in(&memory, "TYPE:metric", 0).unwrap()["files"], json!(["metrics/churn.md", "metrics/revenue.md"]));
        assert_eq!(read_in(&memory, "[[churn]]", Some("metrics/revenue.md"), 0, 10).unwrap_err().0, "ambiguous_link");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// K0212 K-B6: a file the list says is larger than 4 MiB is refused before its contents are asked for; one whose list lied is refused once read.
    #[test]
    fn k0212_large_files_are_refused_by_size_and_by_contents() {
        let mut memory = MemoryFolder::new([("big.md".to_string(), READ_BYTES_MAX + 1), ("liar.md".to_string(), 1024)], true);
        assert_eq!(readable(&memory, "big.md").unwrap_err().0, "invalid_argument");
        memory.put("liar.md", vec![b'a'; READ_BYTES_MAX as usize + 1]);
        let refused = read_in(&memory, "liar.md", None, 0, 10).unwrap_err();
        assert!(refused.0 == "invalid_argument" && refused.1.contains("too large"), "{refused:?}");
    }

    /// K0212 K-U5: a list cut at [`FILES_MAX`] is not complete, and a Wiki link by a bare name is then refused as on the disk.
    #[test]
    fn k0212_a_cut_list_is_not_trusted_for_bare_names() {
        let files = (0..FILES_MAX + 10).map(|i| (format!("f/{i:05}.md"), 10u64)).chain([("a/plan.md".to_string(), 10)]);
        let memory = MemoryFolder::new(files, true);
        let (listed, complete) = memory.scan();
        assert!(!complete && listed.len() == FILES_MAX);
        let refused = read_in(&memory, "[[00001]]", Some("f/00000.md"), 0, 10).unwrap_err();
        assert_ne!(refused.0, "no_such_file", "{refused:?}");
    }

    #[test]
    fn k0194_folder_wiki_links_follow_and_ambiguity_is_refused() {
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
