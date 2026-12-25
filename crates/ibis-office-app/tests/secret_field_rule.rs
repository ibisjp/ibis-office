// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0401: a field that hides its text (a password, a key) is a secret to the input method too. The field says so by itself once it is masked (gpui-base); the scenario
//! `k0401_every_password_and_key_field_says_its_text_is_a_secret` opens each one. This holds the list of the places that make one: a new one is added to both.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        if path.is_dir() {
            if name != "tests" && name != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_place_that_makes_a_field_with_a_secret_is_known() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = std::collections::BTreeMap::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let count = text.lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| l.matches(".masked(").count() + l.matches(".set_masked(").count() + l.matches(".mask_toggle(").count()).sum::<usize>();
        if count > 0 {
            let name = file.strip_prefix(crates).unwrap().components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            found.insert(name, count);
        }
    }
    let known = [("ibis-office-shell/src/ai/settings_page.rs", 2), ("ibis-office-shell/src/password_window.rs", 1), ("ibis-office-xlsx/src/protection.rs", 3)];
    assert_eq!(found, known.map(|(name, count)| (name.to_string(), count)).into(), "add a new one here and to src/tests/shell/k0401_secret_fields.rs");
}
