// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #418 R8 (`tasks/doc/test-design/issue-418-rendered-once.md`):
//! 1. `tell_page_loaded(` is called only from `BaseEditor::load`, guarded by `!self.placeholder` (or `if self.placeholder { ... } else { self.tell_page_loaded(...) }`).
//! 2. `begin_loading` and `force_close_file` both go through a non-document placeholder load path (`load_placeholder` or `self.placeholder = true` around `self.load(...)`), and `BaseEditor::load` cancels prior `rows_drain` / advances `LOAD_SERIAL` even on placeholder loads.
//! 3. `notify_load(` across the workspace is called only from `ibis-office-shell/src/editor.rs` (`tell_page_loaded`).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name != "target" && name != "tests" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn fn_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source.find(signature).unwrap_or_else(|| panic!("missing `{signature}`"));
    let rest = &source[start..];
    let open = rest.find('{').unwrap();
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    for (i, &b) in bytes[open..].iter().enumerate() {
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return &rest[..open + i + 1];
            }
        }
    }
    panic!("unclosed block for `{signature}`");
}

#[test]
fn placeholder_and_close_never_notify_page_loaded() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let editor = std::fs::read_to_string(crates.join("ibis-office-shell/src/editor.rs")).unwrap();

    // 1. `tell_page_loaded(` is called once, inside `BaseEditor::load`, guarded by `self.placeholder`.
    let calls: Vec<_> = editor.match_indices("self.tell_page_loaded(").collect();
    assert_eq!(calls.len(), 1, "tell_page_loaded must be called from exactly one place (BaseEditor::load), found {}", calls.len());
    let load_body = fn_body(&editor, "pub fn load(&mut self,");
    assert!(load_body.contains("self.tell_page_loaded("), "tell_page_loaded must be called inside BaseEditor::load");
    assert!(
        load_body.contains("if self.placeholder") || load_body.contains("if !self.placeholder"),
        "BaseEditor::load must guard tell_page_loaded with self.placeholder"
    );
    // Cancel pending drain / advance LOAD_SERIAL on placeholder loads too.
    let cancels_in_load = (load_body.contains("cancel_load_notices(")
        && {
            let cancel_body = fn_body(&editor, "fn cancel_load_notices(&mut self");
            cancel_body.contains("self.rows_drain = None") && cancel_body.contains("LOAD_SERIAL")
        })
        || (load_body.contains("self.rows_drain = None") && load_body.contains("LOAD_SERIAL"));
    assert!(cancels_in_load, "BaseEditor::load must cancel previous rows_drain and advance LOAD_SERIAL even when self.placeholder is true");

    // 2. Both `begin_loading` and `force_close_file` use placeholder loading (not a raw `self.load(...)` without placeholder).
    for sig in ["pub fn begin_loading(&mut self,", "pub fn force_close_file(&mut self,"] {
        let body = fn_body(&editor, sig);
        let uses_helper = body.contains("self.load_placeholder(");
        let uses_flag = body.contains("self.placeholder = true") && body.contains("self.load(");
        assert!(uses_helper || uses_flag, "{sig} must load via placeholder guard (load_placeholder or self.placeholder = true)");
    }
    if editor.contains("fn load_placeholder(") {
        let helper = fn_body(&editor, "fn load_placeholder(");
        assert!(helper.contains("self.placeholder = true") && helper.contains("self.load(") && helper.contains("self.placeholder = false"), "load_placeholder must wrap self.load with self.placeholder = true/false");
    }

    // 3. `notify_load(` across the workspace is called only inside `ibis-office-shell/src/editor.rs` (`tell_page_loaded`).
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut callers = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "ibis-office-shell/src/embed.rs" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if text.contains("notify_load(") {
            callers.push(rel);
        }
    }
    assert_eq!(callers, vec!["ibis-office-shell/src/editor.rs".to_string()], "notify_load( must only be called from editor.rs");
    let tell_body = fn_body(&editor, "fn tell_page_loaded(&mut self,");
    assert_eq!(
        editor.matches("notify_load(").count(),
        tell_body.matches("notify_load(").count(),
        "every notify_load( call in editor.rs must live inside tell_page_loaded"
    );
}
