// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0146 (the tests keep away from the user's own settings and AI keys; test design `tasks/doc/test-design/K0127-ai-key-one-entrance.md`):
//!  - Z5: test code does not use the operating system's vault under the app's own service name (`OsStore::new()`); a test that must says `OsStore::with_service(..)` (`ibisOffice-test-<pid>`),
//!    or marks the line `// real-vault-ok: <why>` (nothing there reaches the vault).
//!  - Z6: a key a test saves is a made-up one: a literal that starts with `sk-` has `sk-test` in it (not a look-alike of a real key such as `sk-ant-...`).
//!  - E5: only Windows reads the old vault: in the app's `src`, `OsStore` stands under a `#[cfg(windows)]`.
//!
//! A plain-text search over the source, like `clock_rule.rs`.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "forks" && name != ".git" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The lines of `text` that are test code: all of a file under `tests/`, and the body of an inline `#[cfg(test)]` (or `#[cfg(all(test, ..))]`) module or function (up to its closing brace at the
/// first column). A `#[cfg(test)]` on a line that ends in `;` (`mod x;`) opens nothing.
fn test_lines(path: &Path, text: &str) -> Vec<(usize, String)> {
    if path.components().any(|c| c.as_os_str() == "tests") {
        return text.lines().enumerate().map(|(i, l)| (i + 1, l.to_string())).collect();
    }
    let mut out = Vec::new();
    let (mut pending, mut on) = (false, false);
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if on {
            out.push((i + 1, line.to_string()));
            if line == "}" {
                on = false;
            }
        } else if t.starts_with("#[cfg(test)]") || t.starts_with("#[cfg(all(test") {
            pending = true;
        } else if pending && !t.starts_with("#[") {
            pending = false;
            if t.ends_with('{') {
                on = true;
                out.push((i + 1, line.to_string()));
            }
        }
    }
    out
}

/// Z5: the lines that make the app's own vault (`OsStore::new()`, `OsStore::default()`, the bare name used as a value) without the marker.
fn real_vault_uses(lines: &[(usize, String)]) -> Vec<usize> {
    lines
        .iter()
        .filter(|(_, l)| {
            let code = l.split("//").next().unwrap_or("");
            (code.contains("OsStore::new(") || code.contains("OsStore::default(") || code.contains("OsStore.") || code.contains("OsStore;") || code.contains("= OsStore;"))
                && !l.contains("real-vault-ok:")
        })
        .map(|(n, _)| *n)
        .collect()
}

/// Z6: the literals saved with `save_key(id, "...")` that look like a real key but are not marked as a test's.
fn unmarked_keys(text: &str) -> Vec<String> {
    let mut bad = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("save_key(") {
            rest = &rest[at + "save_key(".len()..];
            let Some((_, after)) = rest.split_once(',') else { break };
            let after = after.trim_start();
            if let Some(lit) = after.strip_prefix('"')
                && let Some((lit, _)) = lit.split_once('"')
                && lit.starts_with("sk-")
                && !lit.contains("sk-test")
            {
                bad.push(lit.to_string());
            }
        }
    }
    bad
}

#[test]
fn z5_no_test_uses_the_vault_under_the_apps_own_service() {
    let mut files = Vec::new();
    rust_files(&crates(), &mut files);
    let mut found = Vec::new();
    for file in files.iter().filter(|f| !f.ends_with("user_data_rule.rs")) {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        if !text.contains("OsStore") {
            continue;
        }
        for n in real_vault_uses(&test_lines(file, &text)) {
            found.push(format!("{}:{n}", file.display()));
        }
    }
    assert!(found.is_empty(), "a test uses the vault under the real service name (use OsStore::with_service, or mark the line `// real-vault-ok: <why>`): {found:?}");
}

#[test]
fn z5_the_scanner_sees_what_it_should() {
    let lines = |t: &str| t.lines().enumerate().map(|(i, l)| (i + 1, l.to_string())).collect::<Vec<_>>();
    assert_eq!(real_vault_uses(&lines("let s = OsStore::new();\nlet t = OsStore::with_service(\"x\");\nlet u = OsStore::new(); // real-vault-ok: no call")), vec![1]);
    assert_eq!(real_vault_uses(&lines("OsStore.get(a)")), vec![1]);
    assert!(real_vault_uses(&lines("// OsStore::new() in a comment")).is_empty());
}

#[test]
fn z6_the_keys_a_test_saves_are_made_up() {
    let mut files = Vec::new();
    rust_files(&crates(), &mut files);
    let mut found = Vec::new();
    for file in files.iter().filter(|f| !f.ends_with("user_data_rule.rs")) {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        if !text.contains("save_key(") {
            continue;
        }
        let test_text: String = test_lines(file, &text).into_iter().map(|(_, l)| l + "\n").collect();
        for key in unmarked_keys(&test_text) {
            found.push(format!("{}: {key}", file.display()));
        }
    }
    assert!(found.is_empty(), "a key a test saves must contain `sk-test`: {found:?}");
    assert_eq!(unmarked_keys("save_key(&id, \"sk-new\"); save_key(&id, \"sk-test-1\"); save_key(&id, \"AIza-x\"); save_key(&id, key);"), vec!["sk-new".to_string()]);
}

#[test]
fn e5_only_windows_reads_the_old_vault() {
    let mut files = Vec::new();
    rust_files(&crates().join("ibis-office-app/src"), &mut files);
    let mut found = Vec::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let mut gate = String::new();
        for (i, line) in text.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("#[cfg(") {
                gate = t.to_string();
            }
            if t.contains("OsStore") && !t.starts_with("//") && !gate.contains("windows") {
                found.push(format!("{}:{}", file.display(), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "OsStore is named outside a `#[cfg(windows)]`: {found:?}");
}
