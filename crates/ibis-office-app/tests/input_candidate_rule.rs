// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140 T22 (`tasks/doc/test-design/K0140-ime-commit-on-focus.md`): every format that takes text input says where its input is (`bounds_for_range`), and does not answer with nothing.
//! The trait's default answer is `None`, and the platform turns `None` into an empty rectangle at a corner of the screen: the input method's candidates then open there (a Mac showed them at the
//! top left when "a" was typed into a text box just made). A format that has `wants_text_input` and no `bounds_for_range` of its own is that default.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" && entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The body of the first `fn bounds_for_range` of `source` (up to the next function of the same indent), if there is one.
fn bounds_body(source: &str) -> Option<String> {
    let start = source.find("fn bounds_for_range(")?;
    let rest = &source[start..];
    let end = rest[1..].find("\n    fn ").map_or(rest.len(), |i| i + 1);
    Some(rest[..end].to_string())
}

/// Why `source` (a file of a format's driver) is wrong, if it is: it takes text input and has no usable `bounds_for_range`.
fn violation(source: &str) -> Option<&'static str> {
    if !source.contains("fn wants_text_input(") {
        return None;
    }
    let Some(body) = bounds_body(source) else { return Some("takes text input and has no bounds_for_range") };
    let code: String = body.lines().skip(1).map(str::trim).filter(|l| !l.starts_with("//") && !l.is_empty()).collect::<Vec<_>>().join(" ");
    if code == "None }" || code == "{ None }" || code.starts_with("None") {
        return Some("bounds_for_range answers None");
    }
    None
}

#[test]
fn every_format_that_takes_text_says_where_its_input_is() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut bad = Vec::new();
    let mut seen = 0;
    for path in files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        // The trait and its adapters (the shell's `format.rs`) hold the default; the drivers are the crates of the formats.
        if !rel.starts_with("ibis-office-") || rel.starts_with("ibis-office-shell/") || rel.starts_with("ibis-office-app/") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else { continue };
        if source.contains("fn wants_text_input(") {
            seen += 1;
        }
        if let Some(why) = violation(&source) {
            bad.push(format!("{rel}: {why}"));
        }
    }
    assert!(seen >= 4, "the drivers of the formats were found ({seen})");
    assert!(bad.is_empty(), "K0140: the input method would be given no place for its candidates:\n{}", bad.join("\n"));
}

#[test]
fn the_rule_catches_a_format_with_no_place_or_none() {
    let missing = "impl X {\n    fn wants_text_input(a: i32) -> bool { true }\n    fn other() {}\n}";
    assert!(violation(missing).is_some());
    let none = "    fn wants_text_input() -> bool { true }\n    fn bounds_for_range(a: i32) -> Option<B> {\n        None\n    }\n    fn other() {}";
    assert!(violation(none).is_some());
    let fine = "    fn wants_text_input() -> bool { true }\n    fn bounds_for_range(a: i32) -> Option<B> {\n        editor.caret_bounds()\n    }\n    fn other() {}";
    assert!(violation(fine).is_none());
    assert!(violation("fn nothing() {}").is_none());
}
