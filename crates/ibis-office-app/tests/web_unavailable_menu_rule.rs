// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ibisWorks F-002: a command that has no browser version is shown disabled in the browser (`chrome::NOT_IN_THE_BROWSER`), not left to say 「ブラウザー版ではまだ使えません」 when it is pressed.
//! A function that says it (the text key `_shell.exporting-is-not-yet-available-in-the-browser-ve`) must have its menu items in the list: a new one that is not fails here.

use std::path::{Path, PathBuf};

/// The function of an export that has no browser version, and the menu ids that call it.
const FUNCTIONS: &[(&str, &[&str])] = &[
    ("export_png", &["file.export.png", "pptx.export-all-slides-png"]),
    ("export_odp", &["file.export.odp"]),
    ("export_current_slide_png", &["pptx.export-slide-png"]),
    ("export_gif", &["file.export.gif"]),
    ("export_ppsx", &["pptx.export-ppsx"]),
    ("export_potx", &["pptx.export-potx"]),
    ("export_thmx", &["pptx.export-thmx"]),
    ("export_xltx", &["xlsx.export-xltx"]),
    ("export_without_macros", &["xlsx.export-without-macros"]),
    ("export_csv", &["xlsx.export-csv"]),
    ("export_csv_sjis", &["xlsx.export-csv-sjis"]),
    ("export_tsv", &["xlsx.export-tsv"]),
    ("export_xls", &["xlsx.export-xls"]),
    ("export_ods", &["xlsx.export-ods"]),
];
/// Listed without a function of its own (a menu item with no handler: it never did anything).
/// Menu items with no handler in the browser at all (the item is not wired there). `xlsx.show-verifiable-credentials`: the
/// 検証可能な証明書 pane needs the OS's key store and the network (K0072, its browser version a later stage).
const NO_HANDLER: &[&str] = &["file.export.svg", "xlsx.show-verifiable-credentials"];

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

#[test]
fn every_command_without_a_browser_version_is_listed_as_disabled() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    // The functions whose wasm branch says it is not available.
    let mut found = Vec::new();
    for path in &files {
        let Ok(source) = std::fs::read_to_string(path) else { continue };
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("exporting-is-not-yet-available-in-the-browser-ve") && !line.trim_start().starts_with("//") {
                let name = (0..=i).rev().find_map(|j| lines[j].trim_start().split("fn ").nth(1).filter(|_| lines[j].contains("fn ")).map(|rest| rest.split('(').next().unwrap_or("").to_string()));
                found.push(name.unwrap_or_default());
            }
        }
    }
    found.sort();
    let mut known: Vec<String> = FUNCTIONS.iter().map(|(f, _)| f.to_string()).collect();
    known.sort();
    assert_eq!(found, known, "a function that is not available in the browser has its menu items in `chrome::NOT_IN_THE_BROWSER` (and in FUNCTIONS of this test)");
    let mut listed: Vec<&str> = ibis_office_shell::chrome::NOT_IN_THE_BROWSER.to_vec();
    listed.sort();
    let mut expected: Vec<&str> = FUNCTIONS.iter().flat_map(|(_, ids)| ids.iter().copied()).chain(NO_HANDLER.iter().copied()).collect();
    expected.sort();
    expected.dedup();
    assert_eq!(listed, expected, "the list is the menu items of those functions");
    // The ids are menu items that exist.
    for id in &listed {
        let quoted = format!("\"{id}\"");
        assert!(files.iter().any(|p| std::fs::read_to_string(p).is_ok_and(|s| s.contains(&quoted))), "{id} is a menu id");
    }
    assert!(ibis_office_shell::chrome::is_listed_not_in_the_browser("file.export.png"));
    assert!(!ibis_office_shell::chrome::not_in_the_browser("file.export.png") || cfg!(target_family = "wasm"), "on the desktop nothing is disabled by it");
    assert!(!ibis_office_shell::chrome::is_listed_not_in_the_browser("file.export.pdf"), "what the browser writes is not in the list");
}
