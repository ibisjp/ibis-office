// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0128 C2 (`tasks/doc/test-design/k0128-close-file-single-window.md`):
//! 1. Single-window mode (`is_single_window()`) is defined in one place (`mobile_os.rs`), and `is_mobile_os() || cfg!(target_family = "wasm")` (in either order) is never hand-written elsewhere in `ibis-office-shell/src/`.
//! 2. Both `BaseEditor::close_file` and `BaseEditor::back_to_start` call `is_single_window()`, and `close_file` does not call `is_mobile_os()` directly.
//! 3. In `close_file`, `crate::host::is_connected()` is checked before the single-window `back_to_start_on(true, ...)` branch (K0037 priority).
//! 4. In `close_file`, the `!self.has_document` branch guards `window.remove_window()` with `is_single_window()` instead of an ad-hoc `#[cfg(target_family = "wasm")]`.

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
fn close_file_and_back_to_start_share_single_window_rule() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let shell_src = crates.join("ibis-office-shell/src");
    let mut files = Vec::new();
    rust_files(&shell_src, &mut files);

    // 1. Exactly one `pub fn is_single_window(` definition (in mobile_os.rs), and no duplicated `is_mobile_os() || cfg!(target_family = "wasm")`.
    let mut defs = Vec::new();
    let mut raw_exprs = Vec::new();
    for path in &files {
        let rel = path.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(path).unwrap();
        if text.contains("pub fn is_single_window(") || text.contains("fn is_single_window(") {
            defs.push(rel.clone());
        }
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("||") && code.contains("is_mobile_os()") && code.contains("target_family = \"wasm\"") && rel != "ibis-office-shell/src/mobile_os.rs" {
                raw_exprs.push(format!("{rel}: {}", line.trim()));
            }
        }
    }
    assert_eq!(defs, vec!["ibis-office-shell/src/mobile_os.rs".to_string()], "is_single_window() must be defined in one place (mobile_os.rs)");
    assert!(raw_exprs.is_empty(), "is_mobile_os() || cfg!(target_family = \"wasm\") must not be hand-written outside mobile_os.rs: {raw_exprs:?}");

    // 2. Both `close_file` and `back_to_start` call `is_single_window()`, and `close_file` has no direct `is_mobile_os()`.
    let editor = std::fs::read_to_string(crates.join("ibis-office-shell/src/editor.rs")).unwrap();
    let close_body = fn_body(&editor, "pub fn close_file(&mut self,");
    let back_body = fn_body(&editor, "pub fn back_to_start(&mut self,");
    assert!(close_body.contains("is_single_window()"), "close_file must call is_single_window()");
    assert!(back_body.contains("is_single_window()"), "back_to_start must call is_single_window()");
    assert!(!close_body.contains("is_mobile_os()"), "close_file must not call is_mobile_os() directly");

    // 3. `crate::host::is_connected()` comes before the single-window `back_to_start_on(true, ...)` branch.
    let host_at = close_body.find("crate::host::is_connected()").expect("close_file must check crate::host::is_connected()");
    let back_at = close_body.find("self.back_to_start_on(true").expect("close_file must delegate single-window close to back_to_start_on(true, ...)");
    assert!(host_at < back_at, "host::is_connected() must take precedence over single-window back_to_start_on(true, ...) in close_file");

    // 4. `!self.has_document` branch uses `is_single_window()` rather than `#[cfg(target_family = "wasm")]`.
    let no_doc_body = fn_body(close_body, "if !self.has_document");
    assert!(no_doc_body.contains("is_single_window()"), "close_file's !self.has_document branch must guard window.remove_window() with is_single_window()");
    assert!(!no_doc_body.contains("target_family = \"wasm\""), "close_file's !self.has_document branch should not use an ad-hoc wasm cfg");
}
