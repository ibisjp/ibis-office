// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A scenario makes the files it opens (`target/scenario-input`, `target/scenario-fixtures`) with `scenario::write_input`, which leaves a file that is the same already alone. Written anew each time, a file another
//! program was still reading could not be (os error 32: `xlsx::k0187_t27_filter_by_color`, the morning run of 2026-12-17). A plain search: no `fs::write` or `fs::copy` in a function that names one of the two
//! folders, but on a line with `input-ok: <reason>`.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn begins_function(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("fn ") || line.starts_with("pub") && line.split(" fn ").next().is_some_and(|before| before != line && !before.contains('='))
}

/// The lines (from 1) of `text` that write an input by themselves.
fn written_by_hand(text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let mut starts: Vec<usize> = (0..lines.len()).filter(|&i| begins_function(lines[i])).collect();
    starts.push(lines.len());
    let mut found = Vec::new();
    for pair in starts.windows(2) {
        let body = &lines[pair[0]..pair[1]];
        if body.iter().any(|l| l.contains("target/scenario-input") || l.contains("target/scenario-fixtures")) {
            found.extend(body.iter().enumerate().filter(|(_, l)| (l.contains("fs::write(") || l.contains("fs::copy(")) && !l.contains("input-ok: ")).map(|(i, _)| pair[0] + i + 1));
        }
    }
    found
}

#[test]
fn the_search_finds_one() {
    let text = "fn a() {\n    let p = \"target/scenario-input/a.csv\";\n    std::fs::write(p, b\"\").unwrap();\n}\npub(super) fn b() {\n    std::fs::write(\"x\", b\"\").unwrap();\n}\n";
    assert_eq!(written_by_hand(text), [3]);
    assert!(written_by_hand(&text.replace("unwrap();", "unwrap(); // input-ok: a test")).is_empty());
}

#[test]
fn scenarios_write_their_inputs_through_write_input() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for name in ["app", "docx", "xlsx", "pptx", "pdf", "shell", "vsdx"] {
        rust_files(&crates.join(format!("ibis-office-{name}/src/tests")), &mut files);
    }
    assert!(files.len() > 100, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        found.extend(written_by_hand(&text).iter().map(|line| format!("{}:{line}", file.display())));
    }
    assert!(found.is_empty(), "scenario::write_input を使う:\n{}", found.join("\n"));
}
