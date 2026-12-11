// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0113 R2 (test design S3): the size of what a finger presses comes from ONE table (`ibis_office_base::touch_mode::default_target`, `min_target`, `touch_reach`).
//! A line of the shell or the formats that is about a reach, a grab, a hit or a target and writes the number 22, 40, 44 or 48 itself is refused. A line that must (a number that is not a finger's size
//! at all) says `// touch-size-ok: <why>`. A plain-text search over the source, like `clock_rule.rs`.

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

/// Whether `line` writes the number as a literal (22, 22.0, 22., 40 ...) and is about a finger's reach.
fn offends(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    if line.contains("touch-size-ok:") {
        return false;
    }
    let lower = code.to_ascii_lowercase();
    if !["reach", "grab", "hit_", "target", "slop"].iter().any(|w| lower.contains(w)) {
        return false;
    }
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'.')) {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let number = &code[start..i];
            let fractional = bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_none_or(|c| !c.is_ascii_alphabetic());
            if ["22", "40", "44", "48"].contains(&number) && (fractional || matches!(bytes.get(i), Some(b')' | b',' | b';' | b' ') | None)) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

#[test]
fn s3_no_reach_or_target_is_written_as_a_number() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        rust_files(&crates.join(krate).join("src"), &mut files);
    }
    let mut found = Vec::new();
    for file in &files {
        if file.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        for (n, line) in text.lines().enumerate() {
            if offends(line) {
                found.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "a finger's reach or target is written as a number (take it from touch_mode::min_target / touch_reach, or mark the line `// touch-size-ok: <why>`):\n{}", found.join("\n"));
}

#[test]
fn s3_the_scanner_sees_what_it_should() {
    assert!(offends("const SHAPE_REACH: f32 = 22.;"));
    assert!(offends("let grab = 44.0;"));
    assert!(!offends("let grab = touch_mode::touch_reach();"));
    assert!(!offends("let reach = 222.0;"));
    assert!(!offends("let width = 40.0;"));
    assert!(!offends("let target = 40.0; // touch-size-ok: a margin"));
}
