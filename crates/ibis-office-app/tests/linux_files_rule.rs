// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114 G02 on Linux: the associations are written through `linux_associations::Dirs::of_user()` (the person's folders, or the folders `use_test_dirs` names in a scenario), and only from
//! `settings_associations.rs`: no other source takes the person's `~/.config` or `~/.local/share` for the files of the associations. Reads the source, as `registry_branch_rule.rs` does.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "forks" && name != ".git" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_persons_folders_are_taken_only_by_the_settings_page_code() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut found = Vec::new();
    for path in files {
        let name = path.to_string_lossy().replace('\\', "/");
        if name.ends_with("tests/linux_files_rule.rs") || name.ends_with("ibis-office-shell/src/linux_associations.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            if !line.trim_start().starts_with("//") && (line.contains("Dirs::of_user()") || line.contains("la::System")) {
                found.push(format!("{name}:{}", n + 1));
            }
        }
    }
    assert!(!found.is_empty() && found.iter().all(|f| f.contains("ibis-office-shell/src/settings_associations.rs")), "the person's folders and the real system are taken outside settings_associations.rs: {found:#?}");
}
