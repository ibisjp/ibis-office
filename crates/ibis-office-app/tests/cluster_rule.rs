// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 (design: `tasks/doc/test-design/K0121.md`, A07): what makes a character cluster (a base with its variation selectors, joiners, skin tones, combining marks, a flag) is decided
//! in one place, `ibis-office-render/src/rich_text.rs` (`cluster_bounds`, `next_cluster_boundary`, `prev_cluster_boundary`, `snap_*_to_cluster`). The editors, the layout and the drawing call
//! those; they do not keep a list of selectors of their own. This looks for the old stepping functions and for the selector ranges written out in the source with a plain search. A line that
//! has a reason to name them says so with `// cluster-ok: <reason>` (a line-break class of the characters, test data, the reading of a file's own bytes).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "tests" && name != "target" && name != "examples" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Whether `line` writes out its own idea of a cluster: the old selector-only steps, a call of the selector test (the part's own is inside `rich_text.rs`), or a selector range.
fn own_cluster_rule(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") || line.contains("cluster-ok:") {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    code.contains("next_selector_boundary")
        || code.contains("prev_selector_boundary")
        || code.contains("is_variation_selector(")
        || lower.contains("0xfe00")
        || lower.contains("0xfe0f")
        || lower.contains("0xe0100")
        || lower.contains("0xe01ef")
        || lower.contains("0x200d")
        || lower.contains("0x1f3fb")
        || lower.contains("0x1f1e6")
        || lower.contains("0x20e3")
}

/// The same for the joiner, keycap, skin tone and regional indicator written as Rust unicode escapes, in the production code of a file (tests write their samples with them).
fn own_cluster_escape(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") || line.contains("cluster-ok:") {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    lower.contains("u{200d}") || lower.contains("u{20e3}") || lower.contains("u{1f3fb}") || lower.contains("u{1f1e6}")
}

#[test]
fn no_cluster_rule_of_its_own_outside_the_one_part() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let part = Path::new("ibis-office-render").join("src").join("rich_text.rs");
    let mut found = Vec::new();
    for file in files {
        if file.ends_with(&part) || file.to_string_lossy().contains("cluster_rule.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut in_tests = false;
        for (i, line) in text.lines().enumerate() {
            in_tests |= line.contains("#[cfg(test)]");
            if own_cluster_rule(line) || (!in_tests && own_cluster_escape(line)) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "字の区切りの規則を自分で持っている（rich_text.rs の cluster_bounds 系を使う。理由があれば `// cluster-ok: <理由>`）:\n{}", found.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(own_cluster_rule("    while o < n && is_variation_selector(chars[o]) {"));
    assert!(own_cluster_rule("let to = next_selector_boundary(&chars, i);"));
    assert!(own_cluster_rule("matches!(c as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)"));
    assert!(!own_cluster_rule("    // 0xFE00 is the first selector"));
    assert!(!own_cluster_rule("matches!(c as u32, 0xfe00..=0xfe0f) // cluster-ok: the line-break class"));
    assert!(!own_cluster_rule("let to = next_cluster_boundary(&chars, i);"));
    assert!(own_cluster_rule("if c as u32 == 0x200D {"));
    assert!(own_cluster_escape("if c == '\\u{200D}' {"));
    assert!(!own_cluster_escape("if c == '\\u{200D}' { // cluster-ok: a reason"));
}
