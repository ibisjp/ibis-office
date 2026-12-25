// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0305 A12: a file the user chose the place of is written by `save::write_replacing` (or what calls it): on a phone that place is not a path, and a file written with `std::fs::write` stays in the
//! app's own folder while the app says it was exported. So the screens' code writes files directly only in the places named here, none of which is a file of the user's.

use std::path::{Path, PathBuf};

/// A file of the screens' crates, how many direct writes it has, and what they are.
const ALLOWED: &[(&str, usize, &str)] = &[
    ("ibis-office-docx/src/merge_panel.rs", 1, "the temporary file the program that makes the PDF reads"),
    ("ibis-office-pptx/src/clips.rs", 2, "a sound or a film for the player, in the temporary folder"),
    ("ibis-office-pptx/src/zoom_cards.rs", 1, "the temporary file the program that draws the slide reads"),
    ("ibis-office-shell/src/file_actions.rs", 4, "the temporary files the program that makes the PDF, the page and the pictures reads"),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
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

/// The direct writes of the code before the file's tests.
fn direct_writes(text: &str) -> usize {
    let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or_default().split("#[cfg(all(test").next().unwrap_or_default();
    code.lines().map(str::trim_start).filter(|line| !line.starts_with("//") && (line.contains("fs::write(") || line.contains("File::create("))).count()
}

#[test]
fn the_screens_write_the_users_files_through_one_function() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for name in ["docx", "xlsx", "pptx", "pdf", "vsdx"] {
        rust_files(&crates.join(format!("ibis-office-{name}/src")), &mut files);
    }
    files.push(crates.join("ibis-office-shell/src/file_actions.rs"));
    assert!(files.len() > 100, "found only {} files", files.len());
    let mut wrong = Vec::new();
    for file in &files {
        let name = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        let allowed = ALLOWED.iter().find(|(path, ..)| *path == name).map_or(0, |(_, n, _)| *n);
        let found = direct_writes(&std::fs::read_to_string(file).unwrap());
        if found != allowed {
            wrong.push(format!("{name}: {found} direct writes, {allowed} known"));
        }
    }
    assert!(wrong.is_empty(), "write what the user exports or saves with `save::write_replacing` (a phone's file is not a path):\n{}", wrong.join("\n"));
}
