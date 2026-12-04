// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The paths a tool may touch (design 5): under an allowed folder only, by the real path (links followed, `..` gone), with an extension of the
//! documents (or of what an export writes). Nothing is allowed by default.

use std::path::{Path, PathBuf};

use crate::error::ToolError;

/// The extensions of the documents that are opened and saved.
pub const DOCUMENT_EXTENSIONS: &[&str] = &["docx", "docm", "dotx", "xlsx", "xlsm", "pptx", "pptm"];

fn extension_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// `path` as a real path inside one of `allow` (`must_exist`: the file is there; else its folder is, and the file name is added to that folder's real path).
pub fn resolve(allow: &[PathBuf], path: &str, extensions: &[&str], must_exist: bool) -> Result<PathBuf, ToolError> {
    if allow.is_empty() {
        return Err(ToolError::new("not_allowed_path", "no folder is allowed: start the server with --allow-dir"));
    }
    if path.is_empty() || path.contains('\0') {
        return Err(ToolError::invalid("path is empty"));
    }
    let given = Path::new(path);
    // A link that leads nowhere is not "a file name that is not there yet": a write to it would make the file where the link points (GitHub issue #334).
    if !given.exists() && std::fs::symlink_metadata(given).is_ok() {
        return Err(ToolError::new("not_allowed_path", format!("{path} is a link that leads nowhere")));
    }
    let real = if must_exist || given.exists() {
        given.canonicalize().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { ToolError::new("file_not_found", path.to_string()) } else { ToolError::new("not_allowed_path", format!("{path}: {e}")) })?
    } else {
        let name = given.file_name().ok_or_else(|| ToolError::invalid("path has no file name"))?;
        let parent = given.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let parent = parent.canonicalize().map_err(|_| ToolError::new("not_allowed_path", format!("the folder of {path} does not exist")))?;
        parent.join(name)
    };
    if !allow.iter().any(|dir| real.starts_with(dir)) {
        return Err(ToolError::new("not_allowed_path", format!("{path} is not under an allowed folder")));
    }
    let extension = extension_of(&real);
    if !extensions.iter().any(|e| *e == extension) {
        return Err(ToolError::new("unsupported_format", format!("the extension .{extension} is not one of: {}", extensions.join(", "))));
    }
    Ok(real)
}

/// Where a document is: its real path and the folder it is shown relative to.
pub struct Located {
    pub real: PathBuf,
    /// The allowed folder (or the `folder` argument) the path is under.
    pub base: PathBuf,
}

impl Located {
    /// The path from `base`, with `/` (what a result's `revision.path` says).
    pub fn relative(&self) -> String {
        self.real.strip_prefix(&self.base).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")).unwrap_or_default()
    }
}

/// `path` with `.` and `..` taken out by the text alone.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The real path of the part of `path` that exists, and the rest after it as it was written.
fn canonical_so_far(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path.to_path_buf();
    loop {
        if let Ok(real) = at.canonicalize() {
            return rest.iter().rev().fold(real, |p, name: &std::ffi::OsString| p.join(name));
        }
        match (at.file_name().map(|n| n.to_os_string()), at.parent().map(Path::to_path_buf)) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// The path of a document a tool is asked for (design 159, 3.1): an absolute path, or one from `folder` (an allowed folder, or one under it; with none, the only allowed folder).
/// `must_exist` is false for a file that is only in a Git commit.
pub fn locate(allow: &[PathBuf], folder: Option<&str>, path: &str, extensions: &[&str], must_exist: bool) -> Result<Located, ToolError> {
    if allow.is_empty() {
        return Err(ToolError::new("not_allowed_path", "no folder is allowed: start the server with --allow-dir"));
    }
    if path.is_empty() || path.contains('\0') {
        return Err(ToolError::invalid("path is empty"));
    }
    let folder = match folder {
        None => None,
        Some(f) if f.is_empty() || f.contains('\0') => return Err(ToolError::invalid("folder is empty")),
        Some(f) => {
            let real = Path::new(f).canonicalize().map_err(|e| ToolError::new("not_allowed_path", format!("{f}: {e}")))?;
            if !allow.iter().any(|dir| real.starts_with(dir)) {
                return Err(ToolError::new("not_allowed_path", format!("{f} is not an allowed folder")));
            }
            Some(real)
        }
    };
    let given = Path::new(path);
    let joined = if given.is_absolute() {
        given.to_path_buf()
    } else {
        let base = match (&folder, allow) {
            (Some(f), _) => f.clone(),
            (None, [only]) => only.clone(),
            _ => return Err(ToolError::new("ambiguous_folder", "several folders are allowed: say which with folder, or give an absolute path")),
        };
        base.join(given)
    };
    let real = if must_exist {
        // Whether it is there is not said of a path outside the allowed folders.
        if !allow.iter().any(|dir| canonical_so_far(&normalized(&joined)).starts_with(dir)) {
            return Err(ToolError::new("not_allowed_path", format!("{path} is not under an allowed folder")));
        }
        resolve(allow, &joined.to_string_lossy(), extensions, true)?
    } else {
        let joined = normalized(&joined);
        if !joined.exists() && std::fs::symlink_metadata(&joined).is_ok() {
            return Err(ToolError::new("not_allowed_path", format!("{path} is a link that leads nowhere")));
        }
        let real = canonical_so_far(&joined);
        if !allow.iter().any(|dir| real.starts_with(dir)) {
            return Err(ToolError::new("not_allowed_path", format!("{path} is not under an allowed folder")));
        }
        let extension = extension_of(&real);
        if !extensions.iter().any(|e| *e == extension) {
            return Err(ToolError::new("unsupported_format", format!("the extension .{extension} is not one of: {}", extensions.join(", "))));
        }
        real
    };
    if let Some(f) = &folder
        && !real.starts_with(f)
    {
        return Err(ToolError::new("not_allowed_path", format!("{path} is not under the folder {}", f.display())));
    }
    let base = folder.or_else(|| allow.iter().filter(|dir| real.starts_with(dir)).max_by_key(|dir| dir.components().count()).cloned()).unwrap_or_else(|| real.parent().map(Path::to_path_buf).unwrap_or_default());
    Ok(Located { real, base })
}

/// A path as a client is shown it. On Windows `canonicalize` gives the extended-length form (`\\?\C:\dir\file.docx`, a network share `\\?\UNC\host\share`),
/// which a client cannot use as it is: without that prefix (`C:\dir\file.docx`, `\\host\share`). What is not in that form is as it is.
pub fn shown(path: &Path) -> String {
    strip_extended_prefix(&path.to_string_lossy())
}

fn strip_extended_prefix(text: &str) -> String {
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.to_string()
    }
}

/// The folders the server was given, as real paths.
pub fn canonical_dirs(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter().filter_map(|d| d.canonicalize().ok()).collect()
}

/// The sum of the uncompressed sizes the zip's central directory says (what opening the file would expand to), or `None` for what is not a zip. A zip whose directory cannot be
/// read to the end counts as the largest size there is (the safe side: it is not opened as if it were small). ZIP64 (the end record's 0xFFFF and 0xFFFFFFFF, the ZIP64 end record
/// and the extra field of id 1 for a size) and a zip with data in front of it (the recorded offsets are from the start of the zip, not of the file) are read too; every sum of
/// offsets is checked (a 32-bit target would overflow and panic) (GitHub issue #336).
pub fn expanded_size(data: &[u8]) -> Option<u64> {
    let u16_at = |at: usize| data.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]) as u64);
    let u32_at = |at: usize| data.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64);
    let u64_at = |at: usize| data.get(at..at.checked_add(8)?).map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]));
    const SAFE: Option<u64> = Some(u64::MAX);
    let search_from = data.len().checked_sub(22)?;
    let end = (search_from.saturating_sub(65535)..=search_from).rev().find(|&i| data.get(i..i + 4) == Some(&[0x50, 0x4b, 0x05, 0x06][..]))?;
    let (mut count, mut size, mut offset) = (u16_at(end + 10), u32_at(end + 12), u32_at(end + 16));
    // Where the directory ends: the end record, or the ZIP64 end record before it.
    let mut directory_end = end;
    let zip64 = count == Some(0xFFFF) || size == Some(0xFFFF_FFFF) || offset == Some(0xFFFF_FFFF);
    if zip64 {
        // The locator (20 bytes) just before the end record tells where the ZIP64 end record is (also from the start of the zip: the prefix is found below).
        let Some(locator) = end.checked_sub(20).filter(|l| data.get(*l..*l + 4) == Some(&[0x50, 0x4b, 0x06, 0x07][..])) else { return SAFE };
        let Some(recorded) = u64_at(locator + 8).and_then(|o| usize::try_from(o).ok()) else { return SAFE };
        // The record is where the locator says, or (a prefix) the one right before the locator.
        let found = [Some(recorded), locator.checked_sub(56)].into_iter().flatten().find(|at| data.get(*at..at.saturating_add(4)) == Some(&[0x50, 0x4b, 0x06, 0x06][..]));
        let Some(record) = found else { return SAFE };
        count = u64_at(record + 32);
        size = u64_at(record + 40);
        offset = u64_at(record + 48);
        directory_end = record;
    }
    let (Some(count), Some(size), Some(offset)) = (count, size, offset) else { return SAFE };
    // The directory is where it says, or (data in front of the zip) the directory's size before where it ends.
    let central = |at: usize| data.get(at..at.saturating_add(4)) == Some(&[0x50, 0x4b, 0x01, 0x02][..]);
    let recorded = usize::try_from(offset).ok().filter(|at| central(*at));
    let Some(mut at) = recorded.or_else(|| usize::try_from(size).ok().and_then(|s| directory_end.checked_sub(s)).filter(|at| central(*at))) else { return if count == 0 { Some(0) } else { SAFE } };
    let mut total = 0u64;
    for _ in 0..count {
        if !central(at) {
            return SAFE;
        }
        let (Some(name), Some(extra), Some(comment), Some(mut expanded)) = (u16_at(at + 28), u16_at(at + 30), u16_at(at + 32), u32_at(at + 24)) else { return SAFE };
        let (compressed_max, offset_max) = (u32_at(at + 20) == Some(0xFFFF_FFFF), u32_at(at + 42) == Some(0xFFFF_FFFF));
        if expanded == 0xFFFF_FFFF {
            // The real size is in the extra field of id 1 (its first number; the next ones are the compressed size and the offset, when theirs are the maximum too).
            let Some(mut field) = at.checked_add(46).and_then(|n| n.checked_add(name as usize)) else { return SAFE };
            let Some(stop) = field.checked_add(extra as usize) else { return SAFE };
            let mut real = None;
            while field + 4 <= stop {
                let (Some(id), Some(length)) = (u16_at(field), u16_at(field + 2)) else { break };
                if id == 1 {
                    real = u64_at(field + 4);
                    break;
                }
                let Some(next) = field.checked_add(4).and_then(|n| n.checked_add(length as usize)) else { break };
                field = next;
            }
            let _ = (compressed_max, offset_max);
            let Some(size) = real else { return SAFE };
            expanded = size;
        }
        total = total.saturating_add(expanded);
        let Some(next) = at.checked_add(46).and_then(|n| n.checked_add(name as usize)).and_then(|n| n.checked_add(extra as usize)).and_then(|n| n.checked_add(comment as usize)) else { return SAFE };
        at = next;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::expanded_size;
    use super::strip_extended_prefix as strip;

    /// A central directory entry of a file `name` of the uncompressed size `size` (0xFFFFFFFF with a ZIP64 extra field of `real`, when given).
    fn entry(name: &str, size: u32, real: Option<u64>) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend([0x50, 0x4b, 0x01, 0x02]);
        e.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // versions, flags, method, time, date
        e.extend(0u32.to_le_bytes()); // crc
        e.extend(10u32.to_le_bytes()); // compressed
        e.extend(size.to_le_bytes()); // uncompressed
        e.extend((name.len() as u16).to_le_bytes());
        let extra: Vec<u8> = real.map(|r| [1u16.to_le_bytes().to_vec(), 8u16.to_le_bytes().to_vec(), r.to_le_bytes().to_vec()].concat()).unwrap_or_default();
        e.extend((extra.len() as u16).to_le_bytes());
        e.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // comment length, disk, internal and external attributes
        e.extend(0u32.to_le_bytes()); // offset of the local header
        e.extend(name.as_bytes());
        e.extend(extra);
        e
    }

    /// A zip of `body` (stands for the files), the central directory of `entries` and an end record that tells `count` entries of `size` bytes at `offset`.
    fn zip(body: &[u8], entries: &[Vec<u8>], count: u16, size: u32, offset: u32) -> Vec<u8> {
        let mut z = body.to_vec();
        for e in entries {
            z.extend(e);
        }
        z.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
        z.extend(count.to_le_bytes());
        z.extend(count.to_le_bytes());
        z.extend(size.to_le_bytes());
        z.extend(offset.to_le_bytes());
        z.extend([0, 0]);
        z
    }

    #[test]
    fn the_expanded_size_of_a_plain_zip_a_prefixed_one_and_zip64() {
        let body = vec![7u8; 100];
        let entries = [entry("a.xml", 1000, None), entry("b.xml", 234, None)];
        let size: usize = entries.iter().map(Vec::len).sum();
        let plain = zip(&body, &entries, 2, size as u32, 100);
        assert_eq!(expanded_size(&plain), Some(1234));
        // Data in front of the zip: the recorded offset (100) is from the start of the zip, not of the file.
        let mut prefixed = vec![9u8; 300];
        prefixed.extend(&plain);
        assert_eq!(expanded_size(&prefixed), Some(1234), "a prefix does not hide the size");
        // ZIP64: the counts and offsets are the maximum, the real ones are in the ZIP64 end record, a size in the extra field.
        let entries = [entry("big.xml", 0xFFFF_FFFF, Some(5_000_000_000)), entry("c.xml", 100, None)];
        let size: usize = entries.iter().map(Vec::len).sum();
        let mut z = body.clone();
        for e in &entries {
            z.extend(e);
        }
        let record_at = z.len();
        z.extend([0x50, 0x4b, 0x06, 0x06]);
        z.extend(44u64.to_le_bytes());
        z.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend(2u64.to_le_bytes());
        z.extend(2u64.to_le_bytes());
        z.extend((size as u64).to_le_bytes());
        z.extend(100u64.to_le_bytes());
        z.extend([0x50, 0x4b, 0x06, 0x07, 0, 0, 0, 0]);
        z.extend((record_at as u64).to_le_bytes());
        z.extend(1u32.to_le_bytes());
        z.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        z.extend(0xFFFF_FFFFu32.to_le_bytes());
        z.extend(0xFFFF_FFFFu32.to_le_bytes());
        z.extend([0, 0]);
        assert_eq!(expanded_size(&z), Some(5_000_000_100), "ZIP64's real sizes count");
    }

    #[test]
    fn a_zip_whose_directory_cannot_be_read_counts_as_the_largest_and_a_non_zip_as_none() {
        let entries = [entry("a.xml", 10, None)];
        // The end record says 3 entries, the directory has one.
        let broken = zip(&[0u8; 20], &entries, 3, entries[0].len() as u32, 20);
        assert_eq!(expanded_size(&broken), Some(u64::MAX));
        // The recorded offset and the size point nowhere.
        let lost = zip(&[0u8; 20], &entries, 1, 5, 9999);
        assert_eq!(expanded_size(&lost), Some(u64::MAX));
        assert_eq!(expanded_size(b"not a zip at all, only text of some length that is long enough"), None);
    }

    #[test]
    fn the_extended_length_prefix_of_windows_is_not_shown() {
        assert_eq!(strip(r"\\?\C:\Users\me\a.docx"), r"C:\Users\me\a.docx");
        assert_eq!(strip(r"\\?\UNC\host\share\a.docx"), r"\\host\share\a.docx");
        assert_eq!(strip(r"C:\Users\me\a.docx"), r"C:\Users\me\a.docx");
        assert_eq!(strip("/Users/me/a.docx"), "/Users/me/a.docx");
    }
}
