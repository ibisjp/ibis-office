// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0126 T1 (design: `tasks/doc/test-design/K0126.md`): the app makes its temporary files in its own temporary folder (`ibis_doc_model::app_temp::app_temp_dir`, `new_work_dir`), not in the
//! system's shared one (`std::env::temp_dir()`, where another user of the machine can plant a folder of the same name: GitHub issue #335). This looks for a call of
//! `std::env::temp_dir()` in the code that is not a test; a line that has a reason (the folder a child process starts in, the legacy folder a clean-up reads) says so with `// temp-ok: <reason>`.
//! Left out: the files in `tests/` and what is below a `#[cfg(test)]`, `app_temp.rs` (which names the system's folder as the fallback), and the programs that are not the app's windows
//! (the updater, the MCP server, the quick look and the appimage crates).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let apart = ["ibis-office-updater", "ibis-appimage", "ibis-mcp", "ibis-quicklook", "examples", "tests", "target"];
            if !apart.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "app_temp.rs" {
            out.push(path);
        }
    }
}

/// Whether `line` calls the system's temporary folder without saying why.
fn uses_system_temp(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//") && !line.contains("temp-ok:") && code.contains("env::temp_dir()")
}

#[test]
fn no_system_temp_dir_outside_tests() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files {
        if file.to_string_lossy().contains("temp_rule.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            if line.contains("#[cfg(test)]") || line.contains("#[test]") || (line.contains("#[cfg(") && line.contains("test")) {
                break;
            }
            if uses_system_temp(line) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "システムの共有の一時フォルダーを使っている（`app_temp::app_temp_dir` / `new_work_dir` を使う。理由があれば `// temp-ok: <理由>`）:\n{}", found.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(uses_system_temp("let pdf = std::env::temp_dir().join(\"a.pdf\");"));
    assert!(!uses_system_temp("let pdf = app_temp_dir().join(\"a.pdf\");"));
    assert!(!uses_system_temp("    // std::env::temp_dir() is the system's"));
    assert!(!uses_system_temp("app.current_dir(std::env::temp_dir()) // temp-ok: where the child starts"));
}
