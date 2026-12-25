// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #477 T10 (tasks/doc/test-design/issue-477.md): a rule that keeps a fixed yen out of the number formats the app makes. Every place that
//! offers or writes a currency format (the toolbar's ¥ button and 123 ▼, the format pane, the pivot's value fields, the table formula of the
//! documents, DOLLAR, ...) takes the sign from the region. A new list with `"¥"#,##0` in it fails here, whichever screen it is on.

use std::path::{Path, PathBuf};

/// Where a yen in a number format is right, and why.
const ALLOWED: &[(&str, &str)] = &[
    // Typing `¥1,234` in the legacy reading (no region chosen) gives the yen the user typed.
    ("crates/ibis-calc/src/input.rs", "the sign the user typed"),
    // The built-in formats of the ja-JP region (one region's table among others: T06 checks every region's).
    ("crates/ibis-calc/src/numfmt/mod.rs", "ja-JP's built-in formats"),
];

/// The crates of the screens, of the tools and of the functions: where formats are offered or made.
const ROOTS: &[&str] = &[
    "crates/ibis-office-xlsx/src",
    "crates/ibis-office-docx/src",
    "crates/ibis-office-pptx/src",
    "crates/ibis-office-shell/src",
    "crates/ibis-doc-service/src",
    "crates/ibis-calc/src",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// A line that makes a number format or a currency text with the yen: a string with `¥` (or `\u{a5}`) and `#,##0`, or a `format!` that starts with it.
fn makes_yen_format(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    let yen = code.contains('¥') || code.contains("\\u{a5}");
    yen && code.contains('"') && (code.contains("#,##0") || code.contains("format!(\"¥")) && !code.contains("assert")
}

#[test]
fn issue477_t10_no_fixed_yen_format_outside_the_regions_tables() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ROOTS {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(files.len() > 200, "the crates were found ({})", files.len());
    let mut hits = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if ALLOWED.iter().any(|(f, _)| *f == rel) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        // A module of tests at the end of a file (`#[cfg(test)]`) holds expected texts, not formats the app offers.
        let body = text.split("#[cfg(test)]").next().unwrap();
        for (i, line) in body.lines().enumerate() {
            if makes_yen_format(line) {
                hits.push(format!("{rel}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "a fixed yen in a number format (take the region's sign, or add the file to ALLOWED with the reason):\n{}", hits.join("\n"));
}

/// The rule finds what it is for (so that it does not pass by finding nothing).
#[test]
fn issue477_t10_rule_sees_a_fixed_yen() {
    assert!(makes_yen_format(r##"    ("_xlsx.currency", "\"¥\"#,##0;\"¥\"\\-#,##0"),"##));
    assert!(makes_yen_format(r#"        Value::Text(if r < 0.0 { format!("¥-{s}") } else { format!("¥{s}") })"#));
    assert!(!makes_yen_format(r#"    currency_item("xlsx.currency.jpy", "¥", 0, &style.number_format),"#));
    assert!(!makes_yen_format(r##"    // "¥"#,##0 in a comment"##));
}
