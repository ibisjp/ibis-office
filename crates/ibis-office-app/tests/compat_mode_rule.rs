// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase H8 D3 (T20): the compatibility mode a document is laid out in is decided in one place, `FlowDocument::compat_mode()` in
//! `ibis-doc-model/src/flow.rs`. No other source reads the field `compat_mode` (an `Option<u32>`) and decides for itself what a document that names no
//! mode is: before this, some places took such a document as mode 15 (`is_none_or(|m| m >= 15)`) and others as below 15 (`is_some_and(|m| m >= 15)`).
//! The readers that set the field (a struct literal, `compat_mode,`) and the save of the ODF settings (which keeps the file's own value) are named
//! below; `tests/` directories are left out.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "tests" && name != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The places that may read the field itself: the one function, and the ODF save, which writes the file's own mode back as it is (R11).
const ALLOWED: &[(&str, &str)] = &[
    ("ibis-doc-model/src/flow.rs", "self.compat_mode.unwrap_or(NEW_DOCUMENT_COMPAT_MODE)"),
    ("ibis-odf/src/odt_write.rs", "doc.compatibility_mode.or(doc.compat_mode)"),
];

/// The reads of the field in `line` (not a comment): `.compat_mode` not followed by `(`, the call of the function.
fn reads_the_field(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let mut rest = code;
    while let Some(at) = rest.find(".compat_mode") {
        let after = &rest[at + ".compat_mode".len()..];
        let next = after.chars().next();
        if !next.is_some_and(|c| c == '(' || c == '_' || c.is_ascii_alphanumeric()) {
            return true;
        }
        rest = after;
    }
    false
}

#[test]
fn compat_mode_is_read_in_one_place() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    let mut allowed_seen = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let shown = file.strip_prefix(crates).unwrap_or(&file).to_string_lossy().replace('\\', "/");
        // A source's own `#[cfg(test)] mod tests` at its end is a test, as `tests/` is.
        let body = text.split("#[cfg(test)]\nmod tests").next().unwrap_or(&text);
        for (i, line) in body.lines().enumerate() {
            if !reads_the_field(line) {
                continue;
            }
            if ALLOWED.iter().any(|(f, l)| shown == *f && line.contains(l)) {
                allowed_seen += 1;
                continue;
            }
            found.push(format!("{shown}:{}: {}", i + 1, line.trim()));
        }
    }
    assert!(found.is_empty(), "read the mode through FlowDocument::compat_mode(), not the field:\n{}", found.join("\n"));
    assert_eq!(allowed_seen, ALLOWED.len(), "the allowed reads moved: update ALLOWED");
}

#[test]
fn the_rule_sees_the_ways_the_field_was_read() {
    assert!(reads_the_field("if self.doc.compat_mode.is_some_and(|m| m >= 15) {"));
    assert!(reads_the_field("let below_15 = self.doc.compat_mode.is_none_or(|m| m < 15);"));
    assert!(reads_the_field("float_insets(None, self.doc.compat_mode);"));
    assert!(reads_the_field("compat_mode: self.doc.compat_mode,"));
    assert!(!reads_the_field("if self.doc.compat_mode() >= 15 {"));
    assert!(!reads_the_field("let x = doc.compat_mode_version_name();"));
    assert!(!reads_the_field("// self.doc.compat_mode.is_some_and"));
}
