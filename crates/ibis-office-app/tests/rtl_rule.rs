// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T88: right to left is turned over in one place, `ibis_office_base::text_direction`. A screen (sheet, slide, page) does not write, on a line
//! that asks about the direction (`right_to_left`, `.rtl`, `bidi`), a left and right of its own: `width - x`, or `Left` swapped for `Right`. Files named
//! text_direction.rs and `tests/` are left out; reading and writing the attribute (its name) is not mirroring.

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
        } else if path.extension().is_some_and(|e| e == "rs") && name != "text_direction.rs" {
            out.push(path);
        }
    }
}

/// Whether `line` (not a comment) asks about the direction and mirrors a position or a side in the same line.
fn mirrors_by_itself(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let asks = code.contains("right_to_left") || code.contains(".rtl") || code.contains("bidi") || code.contains("is_rtl");
    let mirrors = code.contains("width -") || code.contains("Left => Side::Right") || code.contains("Left => Align::Right") || code.contains("Left => TextAlign::Right") || code.contains("Right => Left") && code.contains("Left => Right");
    asks && mirrors
}

#[test]
fn rtl_mirroring_lives_in_one_place() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            if mirrors_by_itself(line) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "右から左の反転を画面ごとに書いている（ibis_office_base::text_direction を使う）:\n{}", found.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(mirrors_by_itself("let x = if sheet.right_to_left { width - x } else { x };"));
    assert!(mirrors_by_itself("if p.rtl { Left => Side::Right }"));
    assert!(!mirrors_by_itself("let x = width - x;"));
    assert!(!mirrors_by_itself("    // right_to_left: width - x"));
    assert!(!mirrors_by_itself("sheet.right_to_left = attr == \"1\";"));
}
