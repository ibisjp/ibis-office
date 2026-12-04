// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: every XML part of an OpenDocument package is read through one check of how deep its elements nest: `check_nesting` (the parts that must be there: content, styles) or
//! `parse_lenient` (styles, meta, settings, an embedded chart: a damaged one is no more than missing). A `Document::parse` anywhere else in the readers is a part whose nesting nobody looked at.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_xml_part_is_checked_for_nesting() {
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut unchecked = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let lines: Vec<&str> = text.lines().collect();
        // The tests of a file (the part after `#[cfg(test)]`) read XML of their own.
        let end = lines.iter().position(|l| l.trim() == "#[cfg(test)]").unwrap_or(lines.len());
        for (n, line) in lines[..end].iter().enumerate() {
            let reads = line.contains("Document::parse(") || line.contains("Document::parse_with_options(");
            if !reads || line.trim_start().starts_with("//") {
                continue;
            }
            // `parse_lenient` itself is the one place in lib.rs; a part that must be there has `check_nesting` just before.
            let checked = (name == "lib.rs" && lines[..n].iter().rev().take(8).any(|l| l.contains("fn parse_lenient")))
                || lines[n.saturating_sub(8)..n].iter().any(|l| l.contains("check_nesting(") || l.contains("parse_lenient("));
            if !checked {
                unchecked.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(unchecked.is_empty(), "an XML part is read with no check of its nesting:\n{}", unchecked.join("\n"));
}
