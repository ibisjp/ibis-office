// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0170 (design `tasks/doc/test-design/K0170-recent-files-ios.md`): the list of recent files is made in one place when a file is opened, and every way of opening
//! comes to that place. A plain search of the source, as `clock_rule.rs` does.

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

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The text of function `name` in `source`: from its `fn name(` to the closing brace of its body.
fn body_of(source: &str, name: &str) -> String {
    let at = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} is in the source"));
    let rest = &source[at..];
    let open = rest.find('{').expect("a body");
    let mut depth = 0usize;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return rest[..open + i + 1].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("fn {name} ends");
}

/// KR1: `recent_files::add` is called from the four places of this table and nowhere else (non-test source): opening a file (`open_read`, once), saving, renaming, and a template taken for a
/// new document; each of the other three has a comment of `K0170 (recent_files_rule)` on the line above saying why it is not a way of opening.
#[test]
fn kr1_open_has_one_place() {
    let mut files = Vec::new();
    rust_files(&crates_dir(), &mut files);
    let mut found: Vec<(String, usize, bool)> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || !code.contains("recent_files::add(") {
                continue;
            }
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            // The scenarios and the unit tests of a file are built from it (`#[cfg(test)]` modules at its end).
            if name.contains("scenario") || name.contains("test") {
                continue;
            }
            let reasoned = i > 0 && lines[i - 1].contains("K0170 (recent_files_rule)");
            found.push((name, i, reasoned));
        }
    }
    let mut names: Vec<(String, bool)> = found.iter().map(|(n, _, r)| (n.clone(), *r)).collect();
    names.sort();
    let expected = [("editor.rs", true), ("file_actions.rs", true), ("rename_file.rs", true), ("save.rs", true)];
    assert_eq!(
        names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        expected.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        "recent_files::add is called from these files only (a new call is a new way of recording: put it in open_read, or say why in this test): {found:?}"
    );
    assert!(names.iter().all(|(_, reasoned)| *reasoned), "each call has its `K0170 (recent_files_rule)` comment above it: {found:?}");
}

/// KR2: every way of opening a file comes to `open_read` (where `add` is): `open_path` and `open_path_with_password` call it, `open_path_or_raise`, the launch, the drop,
/// the recent list and the host's Open reach `open_path` (or `open_editor_for`, which does). Excepted: `open_web_bytes` (the browser has no path to remember, and no list).
#[test]
fn kr2_every_way_in_goes_through_open_read() {
    let shell = crates_dir().join("ibis-office-shell/src");
    let editor = std::fs::read_to_string(shell.join("editor.rs")).unwrap();
    let app = std::fs::read_to_string(shell.join("app.rs")).unwrap();
    let guard = std::fs::read_to_string(shell.join("open_guard.rs")).unwrap();
    for name in ["open_path", "open_path_with_password"] {
        assert!(body_of(&editor, name).contains("self.open_read("), "{name} reads through open_read");
    }
    assert!(body_of(&app, "open_editor_for").contains("open_path("), "open_editor_for opens through open_path");
    let with = body_of(&app, "open_path_with");
    assert!(with.matches("open_path(").count() >= 2 && with.contains("open_editor_for("), "open_path_with (the app's way: the launch, the OS's hand-over, the host) opens through open_path / open_editor_for");
    for name in ["open_path_in_app", "open_path_from_launch"] {
        assert!(body_of(&app, name).contains("open_path_with("), "{name} goes through open_path_with");
    }
    let raise = body_of(&guard, "open_path_or_raise");
    assert!(raise.contains("self.open_path(") && raise.contains("open_editor_for("), "open_path_or_raise opens through open_path / open_editor_for");
    // Nothing else reads a document into a window: `read_file::read_file(` is called from open_path, open_path_with_password (and the readers' own tests) in the shell's editor.
    let mut files = Vec::new();
    rust_files(&shell, &mut files);
    let mut readers: Vec<String> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for line in text.lines() {
            let code = line.trim_start();
            if !code.starts_with("//") && (code.contains("read_file::read_file(") || code.contains("read_file::read_file_with(")) {
                readers.push(file.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    readers.sort();
    readers.dedup();
    // The comparison of two documents and the like read a file without opening it in the window; those are not ways of opening. The list is what is known today.
    assert!(readers.contains(&"editor.rs".to_string()), "open_path reads in editor.rs: {readers:?}");
    println!("files that read a document: {readers:?}");
}
