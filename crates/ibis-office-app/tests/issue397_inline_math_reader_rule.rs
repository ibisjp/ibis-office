// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #397 (test T19): where inline math (`$...$`) closes is decided in one place, `inline_math_end` in `ibis-formats/src/markdown.rs`. The three ways in (opening a
//! `.md`, pasting Markdown, the Markdown view) all read through `parse_inlines`, and the CommonMark guard asks the same function. Nothing else looks for a `$` to cut a formula out
//! of a text. Looked for in the source with a plain search, as `arrow_rule.rs` does.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn issue397_one_inline_math_reader_rule() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root.join("ibis-formats").join("src").join("markdown"), &mut files);
    rust_files(&root.join("ibis-office-shell").join("src"), &mut files);
    files.push(root.join("ibis-formats").join("src").join("markdown.rs"));
    let mut definitions = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        for forbidden in ["find('$')", "find(\"$\")", "split('$')", "splitn(2, '$')", "split_once('$')", "rfind('$')"] {
            // The tests of this rule's neighbours may name them in a comment; the sources may not use them.
            let used = text.lines().filter(|l| !l.trim_start().starts_with("//")).any(|l| l.contains(forbidden));
            assert!(!used, "{}: looks for a `$` of its own (`{forbidden}`): where inline math closes is `inline_math_end`'s", f.display());
        }
        definitions += text.matches("fn inline_math_end(").count();
    }
    assert_eq!(definitions, 1, "one function decides where inline math closes");
    let reader = std::fs::read_to_string(root.join("ibis-formats").join("src").join("markdown.rs")).unwrap();
    assert!(reader.contains("inline_math_end(after)"), "the reader (`parse_inlines`) asks it");
    let guard = std::fs::read_to_string(root.join("ibis-formats").join("src").join("markdown").join("guard.rs")).unwrap();
    assert!(guard.contains("inline_math_end("), "the CommonMark guard asks it too");
}
