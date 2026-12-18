// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #456 (tasks/doc/test-design/issue-456.md, the user's decision of 2026-12-16): every table of the app is the shared table, whose headings and cells are one
//! line, cut with an ellipsis and a tooltip of the whole text. Read from the source:
//! - every table is made with `DataTable::virtualized`, `reorder_list` or `reorder_list_dnd`, and is in `issue456_tables.tsv` (a new one fails until it is listed);
//! - no other way to make a table: no `DataTable::new`, no frame of a table (`table_surface`) or rendering of the rows (`virtual_table::render`) outside the
//!   shared part, no hand-made table builders (`table_row`, `table_fill`, `table_list`, `chrome::table`) again.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if !["tests", "target", "examples", "bin"].iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// The built-in text of every crate's `src` (what is under `tests` and the items marked `#[cfg(test)]` left out), by the path from `crates/`.
fn production() -> Vec<(String, String)> {
    let crates = crates_dir();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let lines: Vec<&str> = production_source::production(&text).into_iter().map(|(_, l)| l).collect();
            (p.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/"), lines.join("\n"))
        })
        .collect()
}

/// The first argument of each call of `name(` in `text` (a string, a constant or a variable), as written.
fn first_arguments<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.match_indices(name)
        .filter_map(|(at, _)| {
            let rest = text[at + name.len()..].trim_start();
            let end = rest.find([',', ')']).unwrap_or(rest.len());
            Some(rest[..end].trim()).filter(|a| !a.is_empty())
        })
        .collect()
}

#[test]
fn issue456_every_table_is_the_shared_table_and_listed() {
    let listed: BTreeSet<(String, String)> = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/issue456_tables.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut cells = l.split('\t');
            (cells.next().unwrap().to_string(), cells.next().expect("the table's id").to_string())
        })
        .collect();
    let mut found = BTreeSet::new();
    let mut wrong = Vec::new();
    for (file, text) in production() {
        for call in ["DataTable::virtualized(", "DataTable::reorder_list(", "DataTable::reorder_list_dnd("] {
            for id in first_arguments(&text, call) {
                found.insert((file.clone(), id.to_string()));
            }
        }
        let shared = file == "ibis-office-shell/src/chrome/data_table.rs" || file == "ibis-office-shell/src/chrome/virtual_table.rs";
        if !shared {
            for made_by_hand in ["DataTable::new(", "table_surface(", "virtual_table::render("] {
                if text.contains(made_by_hand) {
                    wrong.push(format!("{file}: `{made_by_hand}` makes a table outside the shared one"));
                }
            }
        }
        // The chrome's parts are where the old builders were.
        for builder in ["fn table_row(", "fn table_row_with_actions(", "fn table_fill(", "fn table_list(", "pub fn table("] {
            if file.starts_with("ibis-office-shell/src/chrome") && text.contains(builder) {
                wrong.push(format!("{file}: `{builder}` is a hand-made table: use DataTable::virtualized"));
            }
        }
    }
    for site in found.difference(&listed) {
        wrong.push(format!("{} {}: a table not in issue456_tables.tsv", site.0, site.1));
    }
    for site in listed.difference(&found) {
        wrong.push(format!("{} {}: listed in issue456_tables.tsv but not made there", site.0, site.1));
    }
    assert!(found.len() >= 30, "the tables found: {found:?}");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
