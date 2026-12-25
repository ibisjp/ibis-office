// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Workbook-folder file I/O sandbox, `Scripting.FileSystemObject`, and D2 `ADODB` sandbox
//! (GitHub issue #252: T20, T22, T25, R11, R14, D2).
//!
//! Security policy (fail-closed, VBA runtime error 70 = Permission denied):
//! 1. Only a saved workbook with an absolute path has a permitted directory.
//! 2. Only ordinary files directly inside that workbook's folder are permitted.
//! 3. Parent traversal (`..`), sibling/subdirectory escapes, other drives, NUL bytes, Windows
//!    Alternate Data Streams (`file.txt:stream`), symlinks / NTFS junctions (`REPARSE_POINT`),
//!    and overwriting/deleting the currently open workbook itself are all rejected with Error 70.
//! 4. `ADODB.Connection` / `ADODB.Recordset` (D2): local data sources must satisfy the exact same
//!    workbook-folder sandbox; any external/network/server connection notifies the host via
//!    `HOST_OP_REQUEST_EXTERNAL_ADODB` (InfoBar confirmation gate) and is denied by default with
//!    zero network traffic.

use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use ibis_vba::{HostError, ObjectHandle, SequentialInput, Value};

use crate::protocol::SandboxConfig;

const FSO_ROOT: u64 = (1 << 58) | (1 << 49);
const FSO_STREAM_BASE: u64 = FSO_ROOT | (1 << 32);
const FSO_FILE_BASE: u64 = FSO_ROOT | (1 << 33);
const FSO_FOLDER_BASE: u64 = FSO_ROOT | (1 << 34);
const ADODB_CONN_BASE: u64 = (1 << 58) | (1 << 52);
const ADODB_RS_BASE: u64 = ADODB_CONN_BASE | (1 << 32);

const MAX_OBJECTS: usize = 4096;
const MAX_STREAM_BYTES: usize = 8 * 1024 * 1024;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Resolve a VBA file path strictly within the saved workbook's own immediate folder.
///
/// If `for_write` is true, also blocks targeting the currently open workbook file itself.
pub(crate) fn resolve_sandbox_file(
    config: &SandboxConfig,
    input: &str,
    for_write: bool,
) -> Result<PathBuf, HostError> {
    let deny = |msg: &str| HostError::new(70, format!("Permission denied: {msg}"));

    let Some(wb_raw) = config.workbook_path.as_deref().filter(|s| !s.trim().is_empty()) else {
        return Err(deny("unsaved workbook has no permitted folder"));
    };
    let wb_path = Path::new(wb_raw);
    if !wb_path.is_absolute() {
        return Err(deny("workbook path must be absolute"));
    }
    let Some(wb_dir_raw) = wb_path.parent() else {
        return Err(deny("workbook has no parent folder"));
    };
    reject_symlink_or_reparse(wb_dir_raw)?;
    let wb_dir = fs::canonicalize(wb_dir_raw).map_err(|_| deny("workbook folder unavailable"))?;
    let wb_canon = fs::canonicalize(wb_path).ok();

    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(deny("invalid file path"));
    }
    // Block Windows Alternate Data Streams (`file.txt:stream` or `:stream`).
    if has_alternate_data_stream(trimmed) {
        return Err(deny("alternate data streams are not allowed"));
    }
    // Block UNC / device paths (`\\server\share`, `\\?\`, `\\.\`).
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(deny("network or device paths are not allowed"));
    }

    let raw_path = Path::new(trimmed);
    // Reject any `..` component unconditionally (even if lexically normalized back into folder).
    for comp in raw_path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(deny("parent directory traversal is not allowed"));
        }
    }

    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        wb_dir.join(raw_path)
    };

    // Parent must resolve to the exact workbook folder (no subdirectories or escapes).
    let Some(parent) = candidate.parent() else {
        return Err(deny("invalid parent folder"));
    };
    let Some(file_name) = candidate.file_name() else {
        return Err(deny("path must name a file"));
    };
    let name_str = file_name.to_string_lossy();
    if name_str.is_empty() || name_str == "." || name_str == ".." || name_str.contains(':') {
        return Err(deny("invalid file name"));
    }

    reject_symlink_or_reparse(parent)?;
    let canon_parent = fs::canonicalize(parent).map_err(|_| deny("target folder outside workbook folder"))?;
    if !same_canonical_dir(&canon_parent, &wb_dir) {
        return Err(deny("path outside workbook folder"));
    }

    let final_path = wb_dir.join(file_name);

    // If the target already exists, reject symlinks, junctions, directories, and self-overwrite.
    if let Ok(meta) = fs::symlink_metadata(&final_path) {
        if meta.file_type().is_symlink() || is_reparse_point(&meta) {
            return Err(deny("symlinks and junctions are not allowed"));
        }
        if meta.is_dir() {
            return Err(deny("target is a directory"));
        }
        if for_write {
            if let Some(ref wb_c) = wb_canon
                && let Ok(target_c) = fs::canonicalize(&final_path)
                    && same_canonical_dir(&target_c, wb_c) {
                        return Err(deny("cannot overwrite the currently open workbook"));
                    }
            if let Some(wb_name) = wb_path.file_name()
                && eq_filename(file_name, wb_name) {
                    return Err(deny("cannot overwrite the currently open workbook"));
                }
        }
    } else if for_write {
        // Even if the workbook isn't yet materialized at that exact canonical path, compare names.
        if let Some(wb_name) = wb_path.file_name()
            && eq_filename(file_name, wb_name) {
                return Err(deny("cannot overwrite the currently open workbook"));
            }
    }

    if for_write && config.read_only {
        return Err(deny("workbook is read-only"));
    }

    Ok(final_path)
}

/// Resolve the saved workbook's own folder for `GetFolder` / `FolderExists`.
pub(crate) fn resolve_sandbox_folder(config: &SandboxConfig, input: &str) -> Result<PathBuf, HostError> {
    let deny = |msg: &str| HostError::new(70, format!("Permission denied: {msg}"));
    let Some(wb_raw) = config.workbook_path.as_deref().filter(|s| !s.trim().is_empty()) else {
        return Err(deny("unsaved workbook has no permitted folder"));
    };
    let wb_path = Path::new(wb_raw);
    let Some(wb_dir_raw) = wb_path.parent() else {
        return Err(deny("workbook has no parent folder"));
    };
    reject_symlink_or_reparse(wb_dir_raw)?;
    let wb_dir = fs::canonicalize(wb_dir_raw).map_err(|_| deny("workbook folder unavailable"))?;

    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || has_alternate_data_stream(trimmed) {
        return Err(deny("invalid folder path"));
    }
    let raw = Path::new(trimmed);
    for comp in raw.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(deny("parent directory traversal is not allowed"));
        }
    }
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else if trimmed == "." {
        wb_dir.clone()
    } else {
        wb_dir.join(raw)
    };
    reject_symlink_or_reparse(&candidate)?;
    let canon = fs::canonicalize(&candidate).map_err(|_| deny("folder outside workbook folder"))?;
    if !same_canonical_dir(&canon, &wb_dir) {
        return Err(deny("folder outside workbook folder"));
    }
    Ok(wb_dir)
}

fn has_alternate_data_stream(path: &str) -> bool {
    let bytes = path.as_bytes();
    // Allow a single Windows drive-letter colon at index 1 (e.g. `C:\...`), reject any other `:`.
    let start = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        2
    } else {
        0
    };
    path[start..].contains(':')
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn reject_symlink_or_reparse(path: &Path) -> Result<(), HostError> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && (meta.file_type().is_symlink() || is_reparse_point(&meta)) {
            return Err(HostError::new(
                70,
                "Permission denied: symlinks and junctions are not allowed",
            ));
        }
    Ok(())
}

fn same_canonical_dir(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn eq_filename(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

// --- Direct VBA file I/O helpers (`Host` trait methods) ---

pub(crate) fn open_sequential_input(
    config: &SandboxConfig,
    path: &str,
) -> Result<SequentialInput, HostError> {
    let resolved = resolve_sandbox_file(config, path, false)?;
    let file = File::open(&resolved).map_err(|_| HostError::new(53, "File not found"))?;
    let len = file
        .metadata()
        .map_err(|_| HostError::new(53, "File metadata unavailable"))?
        .len();
    if len > MAX_STREAM_BYTES as u64 {
        return Err(HostError::new(7, "File exceeds VBA sequential read limit"));
    }
    Ok(SequentialInput {
        reader: Box::new(BufReader::new(file)),
        length: len as u32,
    })
}

pub(crate) fn create_file_output(
    config: &SandboxConfig,
    path: &str,
    readable: bool,
) -> Result<File, HostError> {
    let resolved = resolve_sandbox_file(config, path, true)?;
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .read(readable)
        .open(&resolved)
        .map_err(|e| HostError::new(75, format!("Path/File access error: {e}")))
}

pub(crate) fn append_file_output(config: &SandboxConfig, path: &str) -> Result<File, HostError> {
    let resolved = resolve_sandbox_file(config, path, true)?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&resolved)
        .map_err(|e| HostError::new(75, format!("Path/File access error: {e}")))
}

pub(crate) fn copy_file(
    config: &SandboxConfig,
    source: &str,
    destination: &str,
    limit: u32,
) -> Result<u32, HostError> {
    let src = resolve_sandbox_file(config, source, false)?;
    let dst = resolve_sandbox_file(config, destination, true)?;
    copy_resolved_files(&src, &dst, limit)
}

fn copy_resolved_files(src: &Path, dst: &Path, limit: u32) -> Result<u32, HostError> {
    if same_canonical_dir(src, dst) {
        return Err(HostError::new(70, "Permission denied: source and destination are the same file"));
    }
    let meta = fs::metadata(src).map_err(|_| HostError::new(53, "File not found"))?;
    let cap = (limit as u64).min(MAX_STREAM_BYTES as u64);
    if meta.len() > cap {
        return Err(HostError::new(7, "File exceeds VBA copy limit"));
    }
    let bytes = fs::read(src).map_err(|_| HostError::new(53, "File not found"))?;
    fs::write(dst, &bytes).map_err(|e| HostError::new(75, format!("File copy failed: {e}")))?;
    Ok(bytes.len() as u32)
}

pub(crate) fn file_modified_time(config: &SandboxConfig, path: &str) -> Result<SystemTime, HostError> {
    let resolved = resolve_sandbox_file(config, path, false)?;
    fs::metadata(&resolved)
        .and_then(|m| m.modified())
        .map_err(|_| HostError::new(53, "File not found"))
}

pub(crate) fn file_attributes(config: &SandboxConfig, path: &str) -> Result<i16, HostError> {
    let resolved = resolve_sandbox_file(config, path, false)?;
    let meta = fs::metadata(&resolved).map_err(|_| HostError::new(53, "File not found"))?;
    let mut flags = 0i16;
    if meta.permissions().readonly() {
        flags |= 1; // vbReadOnly
    }
    if meta.is_dir() {
        flags |= 16; // vbDirectory
    }
    Ok(flags)
}

pub(crate) fn matching_files(config: &SandboxConfig, pattern: &str) -> Result<Vec<String>, HostError> {
    let wb_dir = resolve_sandbox_folder(config, ".")?;
    let trimmed = pattern.trim();
    if trimmed.contains("..") || has_alternate_data_stream(trimmed) {
        return Err(HostError::new(70, "Permission denied"));
    }
    let pat_path = Path::new(trimmed);
    let glob = if let Some(parent) = pat_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = resolve_sandbox_folder(config, &parent.to_string_lossy())?;
        pat_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "*".to_owned())
    } else {
        trimmed.to_owned()
    };
    let mut names = Vec::new();
    let entries = fs::read_dir(&wb_dir).map_err(|_| HostError::new(76, "Path not found"))?;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata()
            && meta.is_file() && !meta.file_type().is_symlink() && !is_reparse_point(&meta) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if wildcard_match(&glob.to_ascii_lowercase(), &name.to_ascii_lowercase()) {
                    names.push(name);
                }
            }
    }
    names.sort();
    Ok(names)
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

// --- Sandboxed `Scripting.FileSystemObject` + D2 `ADODB` Objects ---

enum TextStreamState {
    Read { lines: Vec<String>, pos: usize, all: String, closed: bool },
    Write { file: Option<File>, bytes_written: usize },
}

struct AdodbConnection {
    connection_string: String,
    state: i32, // 0 = adStateClosed, 1 = adStateOpen
}

struct AdodbRecordset {
    state: i32,
}

#[derive(Default)]
pub(crate) struct SandboxObjects {
    streams: Vec<TextStreamState>,
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    adodb_conns: Vec<AdodbConnection>,
    adodb_rs: Vec<AdodbRecordset>,
    pub(crate) external_adodb_blocked: Option<String>,
}

impl SandboxObjects {
    pub(crate) fn create_fso(&self) -> Value {
        Value::Object(ObjectHandle(FSO_ROOT))
    }

    pub(crate) fn create_adodb_connection(&mut self) -> Result<Value, HostError> {
        if self.adodb_conns.len() >= MAX_OBJECTS {
            return Err(HostError::new(28, "ADODB Connection limit exceeded"));
        }
        let h = ObjectHandle(ADODB_CONN_BASE + self.adodb_conns.len() as u64);
        self.adodb_conns.push(AdodbConnection {
            connection_string: String::new(),
            state: 0,
        });
        Ok(Value::Object(h))
    }

    pub(crate) fn create_adodb_recordset(&mut self) -> Result<Value, HostError> {
        if self.adodb_rs.len() >= MAX_OBJECTS {
            return Err(HostError::new(28, "ADODB Recordset limit exceeded"));
        }
        let h = ObjectHandle(ADODB_RS_BASE + self.adodb_rs.len() as u64);
        self.adodb_rs.push(AdodbRecordset { state: 0 });
        Ok(Value::Object(h))
    }

    pub(crate) fn object_type(&self, handle: ObjectHandle) -> Option<&'static str> {
        if handle.0 == FSO_ROOT {
            return Some("FileSystemObject");
        }
        if self.stream_index(handle).is_some() {
            return Some("TextStream");
        }
        if self.file_index(handle).is_some() {
            return Some("File");
        }
        if self.folder_index(handle).is_some() {
            return Some("Folder");
        }
        if self.adodb_conn_index(handle).is_some() {
            return Some("Connection");
        }
        if self.adodb_rs_index(handle).is_some() {
            return Some("Recordset");
        }
        None
    }

    fn stream_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(FSO_STREAM_BASE)?).ok()?;
        (i < self.streams.len()).then_some(i)
    }

    fn file_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(FSO_FILE_BASE)?).ok()?;
        (i < self.files.len()).then_some(i)
    }

    fn folder_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(FSO_FOLDER_BASE)?).ok()?;
        (i < self.folders.len()).then_some(i)
    }

    fn adodb_conn_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(ADODB_CONN_BASE)?).ok()?;
        (i < self.adodb_conns.len()).then_some(i)
    }

    fn adodb_rs_index(&self, h: ObjectHandle) -> Option<usize> {
        let i = usize::try_from(h.0.checked_sub(ADODB_RS_BASE)?).ok()?;
        (i < self.adodb_rs.len()).then_some(i)
    }

    pub(crate) fn member(
        &mut self,
        config: &SandboxConfig,
        host_vtable: &ibis_vba_abi::IbisVbaHostVtable,
        handle: ObjectHandle,
        name: &str,
        arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        if handle.0 == FSO_ROOT {
            return self.fso_member(config, name, arguments);
        }
        if let Some(idx) = self.stream_index(handle) {
            return self.stream_member(idx, name, arguments);
        }
        if let Some(idx) = self.file_index(handle) {
            return self.file_member(idx, name, arguments);
        }
        if let Some(idx) = self.folder_index(handle) {
            return self.folder_member(idx, name);
        }
        if let Some(idx) = self.adodb_conn_index(handle) {
            return self.adodb_conn_member(config, host_vtable, idx, name, arguments);
        }
        if let Some(idx) = self.adodb_rs_index(handle) {
            return self.adodb_rs_member(config, host_vtable, idx, name, arguments);
        }
        Ok(None)
    }

    pub(crate) fn set_member(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        value: Value,
    ) -> Result<bool, HostError> {
        if let Some(idx) = self.adodb_conn_index(handle)
            && name == "connectionstring" {
                self.adodb_conns[idx].connection_string = value.text();
                return Ok(true);
            }
        Ok(false)
    }

    fn fso_member(
        &mut self,
        config: &SandboxConfig,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "fileexists" => {
                let p = arg_str(args, 0, "FileExists")?;
                let exists = resolve_sandbox_file(config, &p, false)
                    .map(|resolved| resolved.is_file())
                    .unwrap_or(false);
                Ok(Some(Value::Boolean(exists)))
            }
            "folderexists" => {
                let p = arg_str(args, 0, "FolderExists")?;
                let exists = resolve_sandbox_folder(config, &p)
                    .map(|resolved| resolved.is_dir())
                    .unwrap_or(false);
                Ok(Some(Value::Boolean(exists)))
            }
            "getfile" => {
                let p = arg_str(args, 0, "GetFile")?;
                let resolved = resolve_sandbox_file(config, &p, false)?;
                if !resolved.is_file() {
                    return Err(HostError::new(53, "File not found"));
                }
                if self.files.len() >= MAX_OBJECTS {
                    return Err(HostError::new(28, "FSO File object limit exceeded"));
                }
                let h = ObjectHandle(FSO_FILE_BASE + self.files.len() as u64);
                self.files.push(resolved);
                Ok(Some(Value::Object(h)))
            }
            "getfolder" => {
                let p = arg_str(args, 0, "GetFolder")?;
                let resolved = resolve_sandbox_folder(config, &p)?;
                if self.folders.len() >= MAX_OBJECTS {
                    return Err(HostError::new(28, "FSO Folder object limit exceeded"));
                }
                let h = ObjectHandle(FSO_FOLDER_BASE + self.folders.len() as u64);
                self.folders.push(resolved);
                Ok(Some(Value::Object(h)))
            }
            "createtextfile" => {
                let p = arg_str(args, 0, "CreateTextFile")?;
                let overwrite = args.get(1).is_none_or(value_truthy);
                let resolved = resolve_sandbox_file(config, &p, true)?;
                if !overwrite && resolved.exists() {
                    return Err(HostError::new(58, "File already exists"));
                }
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&resolved)
                    .map_err(|e| HostError::new(70, format!("Permission denied: {e}")))?;
                if self.streams.len() >= MAX_OBJECTS {
                    return Err(HostError::new(28, "FSO TextStream limit exceeded"));
                }
                let h = ObjectHandle(FSO_STREAM_BASE + self.streams.len() as u64);
                self.streams.push(TextStreamState::Write {
                    file: Some(file),
                    bytes_written: 0,
                });
                Ok(Some(Value::Object(h)))
            }
            "opentextfile" => {
                let p = arg_str(args, 0, "OpenTextFile")?;
                let io_mode = args.get(1).and_then(value_i32).unwrap_or(1);
                let create = args.get(2).is_some_and(value_truthy);
                if self.streams.len() >= MAX_OBJECTS {
                    return Err(HostError::new(28, "FSO TextStream limit exceeded"));
                }
                let h = ObjectHandle(FSO_STREAM_BASE + self.streams.len() as u64);
                match io_mode {
                    1 => {
                        let resolved = resolve_sandbox_file(config, &p, false)?;
                        if !resolved.is_file() {
                            return Err(HostError::new(53, "File not found"));
                        }
                        let meta = fs::metadata(&resolved).map_err(|_| HostError::new(53, "File not found"))?;
                        if meta.len() > MAX_STREAM_BYTES as u64 {
                            return Err(HostError::new(7, "TextStream exceeds size limit"));
                        }
                        let text = fs::read_to_string(&resolved)
                            .map_err(|_| HostError::new(62, "Failed to read UTF-8 text file"))?;
                        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
                        self.streams.push(TextStreamState::Read {
                            lines,
                            pos: 0,
                            all: text,
                            closed: false,
                        });
                    }
                    2 | 8 => {
                        let resolved = resolve_sandbox_file(config, &p, true)?;
                        if !create && !resolved.exists() {
                            return Err(HostError::new(53, "File not found"));
                        }
                        let mut opts = OpenOptions::new();
                        opts.write(true).create(create);
                        if io_mode == 2 {
                            opts.truncate(true);
                        } else {
                            opts.append(true);
                        }
                        let file = opts
                            .open(&resolved)
                            .map_err(|e| HostError::new(70, format!("Permission denied: {e}")))?;
                        self.streams.push(TextStreamState::Write {
                            file: Some(file),
                            bytes_written: 0,
                        });
                    }
                    _ => return Err(HostError::new(5, "Invalid OpenTextFile IOMode")),
                }
                Ok(Some(Value::Object(h)))
            }
            "copyfile" => {
                let src = arg_str(args, 0, "CopyFile")?;
                let dst = arg_str(args, 1, "CopyFile")?;
                let overwrite = args.get(2).is_none_or(value_truthy);
                let src_p = resolve_sandbox_file(config, &src, false)?;
                let dst_p = resolve_sandbox_file(config, &dst, true)?;
                if !overwrite && dst_p.exists() {
                    return Err(HostError::new(58, "File already exists"));
                }
                let _ = copy_resolved_files(&src_p, &dst_p, MAX_STREAM_BYTES as u32)?;
                Ok(Some(Value::Empty))
            }
            "deletefile" => {
                let p = arg_str(args, 0, "DeleteFile")?;
                let resolved = resolve_sandbox_file(config, &p, true)?;
                fs::remove_file(&resolved).map_err(|_| HostError::new(53, "File not found"))?;
                Ok(Some(Value::Empty))
            }
            "buildpath" => {
                let base = arg_str(args, 0, "BuildPath")?;
                let child = arg_str(args, 1, "BuildPath")?;
                let joined = Path::new(&base).join(&child);
                Ok(Some(Value::Text(joined.to_string_lossy().into_owned())))
            }
            "getfilename" => {
                let p = arg_str(args, 0, "GetFileName")?;
                let name = Path::new(&p)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(Some(Value::Text(name)))
            }
            "getbasename" => {
                let p = arg_str(args, 0, "GetBaseName")?;
                let name = Path::new(&p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(Some(Value::Text(name)))
            }
            "getextensionname" => {
                let p = arg_str(args, 0, "GetExtensionName")?;
                let ext = Path::new(&p)
                    .extension()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(Some(Value::Text(ext)))
            }
            "getparentfoldername" => {
                let p = arg_str(args, 0, "GetParentFolderName")?;
                let parent = Path::new(&p)
                    .parent()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(Some(Value::Text(parent)))
            }
            _ => Err(HostError::new(
                438,
                format!("FileSystemObject does not support member '{name}'"),
            )),
        }
    }

    fn stream_member(
        &mut self,
        idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match (&mut self.streams[idx], name) {
            (TextStreamState::Read { lines, pos, closed, .. }, "readline") => {
                if *closed || *pos >= lines.len() {
                    return Err(HostError::new(62, "Input past end of file"));
                }
                let line = lines[*pos].clone();
                *pos += 1;
                Ok(Some(Value::Text(line)))
            }
            (TextStreamState::Read { lines, pos, all, closed }, "readall") => {
                if *closed {
                    return Err(HostError::new(54, "Bad file mode"));
                }
                *pos = lines.len();
                Ok(Some(Value::Text(all.clone())))
            }
            (TextStreamState::Read { lines, pos, closed, .. }, "atendofstream") => {
                Ok(Some(Value::Boolean(*closed || *pos >= lines.len())))
            }
            (TextStreamState::Read { closed, .. }, "close") => {
                *closed = true;
                Ok(Some(Value::Empty))
            }
            (TextStreamState::Write { file, bytes_written }, "write") => {
                let text = arg_str(args, 0, "Write")?;
                let Some(f) = file.as_mut() else {
                    return Err(HostError::new(54, "Stream is closed"));
                };
                if *bytes_written + text.len() > MAX_STREAM_BYTES {
                    return Err(HostError::new(7, "TextStream write limit exceeded"));
                }
                f.write_all(text.as_bytes())
                    .map_err(|e| HostError::new(75, format!("Write failed: {e}")))?;
                *bytes_written += text.len();
                Ok(Some(Value::Empty))
            }
            (TextStreamState::Write { file, bytes_written }, "writeline") => {
                let text = args.first().map(|v| v.text()).unwrap_or_default();
                let Some(f) = file.as_mut() else {
                    return Err(HostError::new(54, "Stream is closed"));
                };
                let chunk = format!("{text}\r\n");
                if *bytes_written + chunk.len() > MAX_STREAM_BYTES {
                    return Err(HostError::new(7, "TextStream write limit exceeded"));
                }
                f.write_all(chunk.as_bytes())
                    .map_err(|e| HostError::new(75, format!("WriteLine failed: {e}")))?;
                *bytes_written += chunk.len();
                Ok(Some(Value::Empty))
            }
            (TextStreamState::Write { file, .. }, "close") => {
                if let Some(mut f) = file.take() {
                    let _ = f.flush();
                }
                Ok(Some(Value::Empty))
            }
            _ => Err(HostError::new(
                438,
                format!("TextStream does not support member '{name}' in current mode"),
            )),
        }
    }

    fn file_member(
        &self,
        idx: usize,
        name: &str,
        _args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        let p = &self.files[idx];
        match name {
            "name" => Ok(Some(Value::Text(
                p.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ))),
            "path" => Ok(Some(Value::Text(p.to_string_lossy().into_owned()))),
            "size" => {
                let len = fs::metadata(p).map_err(|_| HostError::new(53, "File not found"))?.len();
                Ok(Some(Value::Long(len as i32)))
            }
            _ => Err(HostError::new(438, format!("File does not support '{name}'"))),
        }
    }

    fn folder_member(&self, idx: usize, name: &str) -> Result<Option<Value>, HostError> {
        let p = &self.folders[idx];
        match name {
            "name" => Ok(Some(Value::Text(
                p.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ))),
            "path" => Ok(Some(Value::Text(p.to_string_lossy().into_owned()))),
            _ => Err(HostError::new(438, format!("Folder does not support '{name}'"))),
        }
    }

    fn adodb_conn_member(
        &mut self,
        config: &SandboxConfig,
        host_vtable: &ibis_vba_abi::IbisVbaHostVtable,
        idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "connectionstring" => Ok(Some(Value::Text(self.adodb_conns[idx].connection_string.clone()))),
            "state" => Ok(Some(Value::Long(self.adodb_conns[idx].state))),
            "open" => {
                let conn_str = args
                    .first()
                    .map(|v| v.text())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| self.adodb_conns[idx].connection_string.clone());
                self.validate_adodb_connection(config, host_vtable, &conn_str)?;
                self.adodb_conns[idx].connection_string = conn_str;
                self.adodb_conns[idx].state = 1;
                Ok(Some(Value::Empty))
            }
            "close" => {
                self.adodb_conns[idx].state = 0;
                Ok(Some(Value::Empty))
            }
            _ => Err(HostError::new(
                438,
                format!("ADODB.Connection does not support '{name}'"),
            )),
        }
    }

    fn adodb_rs_member(
        &mut self,
        config: &SandboxConfig,
        host_vtable: &ibis_vba_abi::IbisVbaHostVtable,
        idx: usize,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        match name {
            "state" => Ok(Some(Value::Long(self.adodb_rs[idx].state))),
            "open" => {
                // If an active connection string is passed as 2nd argument, validate via D2 sandbox.
                if let Some(conn) = args.get(1) {
                    let s = conn.text();
                    if !s.is_empty() {
                        self.validate_adodb_connection(config, host_vtable, &s)?;
                    }
                } else if !config.allow_external_adodb {
                    return Err(HostError::new(
                        70,
                        "Permission denied: ADODB.Recordset requires a sandboxed workbook-folder connection",
                    ));
                }
                self.adodb_rs[idx].state = 1;
                Ok(Some(Value::Empty))
            }
            "close" => {
                self.adodb_rs[idx].state = 0;
                Ok(Some(Value::Empty))
            }
            _ => Err(HostError::new(
                438,
                format!("ADODB.Recordset does not support '{name}'"),
            )),
        }
    }

    /// D2 ADODB sandbox: local `Data Source=<file>` must be inside the workbook's own folder;
    /// any external/network/server connection notifies the host (InfoBar gate) and defaults to deny.
    fn validate_adodb_connection(
        &mut self,
        config: &SandboxConfig,
        host_vtable: &ibis_vba_abi::IbisVbaHostVtable,
        conn_str: &str,
    ) -> Result<(), HostError> {
        let lower = conn_str.to_ascii_lowercase();
        let is_external = lower.contains("http://")
            || lower.contains("https://")
            || lower.contains("server=")
            || lower.contains("host=")
            || lower.contains("sqloledb")
            || lower.contains("msdasql")
            || lower.contains("driver=")
            || lower.contains(r"\\");

        if is_external {
            if !config.allow_external_adodb {
                self.external_adodb_blocked = Some(conn_str.to_owned());
                let _ = host_vtable.invoke(
                    ibis_vba_abi::HOST_OP_REQUEST_EXTERNAL_ADODB,
                    conn_str.as_bytes(),
                );
                return Err(HostError::new(
                    70,
                    "Permission denied: external ADODB connection requires user approval via InfoBar",
                ));
            }
            return Ok(());
        }

        // Extract `Data Source=...` and enforce the exact workbook-folder sandbox.
        if let Some(ds) = extract_data_source(conn_str) {
            let _ = resolve_sandbox_file(config, &ds, false)?;
            return Ok(());
        }

        Err(HostError::new(
            70,
            "Permission denied: ADODB connection must target a file inside the workbook folder",
        ))
    }
}

fn extract_data_source(conn_str: &str) -> Option<String> {
    for part in conn_str.split(';') {
        if let Some((k, v)) = part.split_once('=')
            && (k.trim().eq_ignore_ascii_case("data source")
                || k.trim().eq_ignore_ascii_case("dbq"))
            {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    return Some(v.to_owned());
                }
            }
    }
    None
}

fn arg_str(args: &[Value], idx: usize, member: &str) -> Result<String, HostError> {
    match args.get(idx) {
        Some(Value::Missing) | None => Err(HostError::new(449, format!("{member} argument is required"))),
        Some(v) => Ok(v.text()),
    }
}

fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Boolean(b) => *b,
        Value::Long(n) => *n != 0,
        Value::Integer(n) => *n != 0,
        Value::Double(f) => *f != 0.0,
        Value::Missing => true,
        _ => false,
    }
}

fn value_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Long(n) => Some(*n),
        Value::Integer(n) => Some(i32::from(*n)),
        Value::Byte(n) => Some(i32::from(*n)),
        Value::Double(f) => Some(*f as i32),
        _ => None,
    }
}
