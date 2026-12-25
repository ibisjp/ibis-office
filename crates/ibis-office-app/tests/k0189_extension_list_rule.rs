// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0189 structural rules (`tasks/doc/test-design/K0189-one-extension-list.md`, D4-A):
//! - T30 (R7): no hardcoded extension lists or extension comparisons outside the single home
//!   (`crates/ibis-formats/src/document_types.rs`), with no exception/ALLOWED table. A list of names that are no extensions (the names of the
//!   screens, a protocol's kinds) says so on its line or on the line above: `// ext-list-ok: <why it is no list of extensions>`; a mark without
//!   the why is none. A list written over several lines is one list.
//! - T31 (R7): self-test of the scanner (catches real hardcoding, ignores non-extension words such as
//!   `KeyBinding::new("tab", ...)`, XML `"tab"`, comments, and tests).
//! - T32 (R7): every `prompt_for_paths` / `pickFile` call passes either empty extensions ("any file")
//!   or a helper from the single extension list — never a hardcoded `vec!["xlsx".into(), ...]` or `.docx,.xlsx`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The single home of the extension table.
const EXTENSION_LIST_HOME: &str = "crates/ibis-doc-model/src/document_types.rs";

/// All tracked extensions: every openable extension plus the auxiliary converted/template ones from §2.
fn tracked_extensions() -> BTreeSet<&'static str> {
    let mut set: BTreeSet<&'static str> = ibis_formats::Kind::OPENABLE_EXTENSIONS.iter().copied().collect();
    for extra in ["rtf", "txt", "xlt", "crtx"] {
        set.insert(extra);
    }
    set
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let wlen = word.len();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(word) {
        let abs = start + pos;
        let left_ok = abs == 0 || !is_ident_char(bytes[abs - 1]);
        let right = abs + wlen;
        let right_ok = right >= bytes.len() || !is_ident_char(bytes[right]);
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn has_extension_context(code: &str) -> bool {
    // Explicit extension-context identifiers/calls from design §2.
    if code.contains("ends_with(")
        || code.contains("with_extension(")
        || code.contains("strip_suffix(")
        || code.contains("save_formats")
        || code.contains("Kind::")
        || code.contains("eq_ignore_ascii_case(")
    {
        return true;
    }
    // Word-bounded `extension`, `extensions`, `accept`, and variable/param `ext` (excluding local fn call `ext(`).
    if contains_word(code, "extension") || contains_word(code, "extensions") || contains_word(code, "accept") {
        return true;
    }
    if contains_word(code, "ext") && !code.contains("ext(") {
        return true;
    }
    false
}

/// Extract quoted string literals (double or single quotes) from a single line of code, stopping before `//`.
fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            // Skip Rust lifetimes like `'static` or `'a` (single quote not followed by a closing quote on the same token).
            if b == b'\'' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic() {
                // Only treat single quote as a JS/TS string if it has a matching closing `'`.
                if !line[i + 1..].contains('\'') {
                    i += 1;
                    continue;
                }
            }
            in_quote = Some(b);
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn quoted_literals(code: &str, allow_single_quote: bool) -> Vec<&str> {
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || (allow_single_quote && b == b'\'') {
            let quote = b;
            let start = i + 1;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    out.push(&code[start..i]);
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn ext_hits_in_literal(lit: &str, tracked: &BTreeSet<&str>) -> Vec<String> {
    let trimmed = lit.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let low = trimmed.to_ascii_lowercase();
    let bare = low.strip_prefix('.').unwrap_or(&low);
    if tracked.contains(bare) {
        return vec![bare.to_string()];
    }
    // Comma-separated accept lists like `.odt,.ods` or `csv,tsv`.
    if low.contains(',') {
        let parts: Vec<String> = low
            .split(',')
            .map(|p| p.trim().trim_start_matches('.').to_string())
            .filter(|p| tracked.contains(p.as_str()))
            .collect();
        if parts.len() >= 2 {
            return parts;
        }
    }
    Vec::new()
}

fn is_generated_file(text: &str) -> bool {
    text.lines().take(5).any(|l| {
        let low = l.to_ascii_lowercase();
        low.contains("do not edit by hand") || low.contains("generated by ibis-document-types")
    })
}

/// Whether line `idx`, or the one above it, says why it is no list of extensions (`ext-list-ok: <why>`, in a comment).
fn says_why(lines: &[&str], idx: usize) -> bool {
    let reason = |line: &str| {
        let code = strip_line_comment(line).len();
        line[code..].split_once("ext-list-ok:").is_some_and(|(_, why)| why.chars().filter(|c| c.is_alphanumeric()).count() >= 3)
    };
    reason(lines[idx]) || (idx > 0 && reason(lines[idx - 1]))
}

/// Whether `code` is a line of a list written over several lines: string literals, with nothing but the list's punctuation (and `.into()` and the like) around them.
fn is_list_line(code: &str, allow_single_quote: bool) -> bool {
    let mut rest = code.to_string();
    let lits = quoted_literals(code, allow_single_quote);
    for lit in &lits {
        for quote in ['"', '\''] {
            rest = rest.replacen(&format!("{quote}{lit}{quote}"), "", 1);
        }
    }
    for call in [".into()", ".to_string()", ".to_owned()"] {
        rest = rest.replace(call, "");
    }
    !lits.is_empty() && rest.chars().all(|c| c.is_whitespace() || ",|&[];".contains(c))
}

/// Scan a single source file's contents and return `(line_number, line_text)` findings.
fn scan_source(rel: &str, text: &str, tracked: &BTreeSet<&str>) -> Vec<(usize, String)> {
    if is_generated_file(text) {
        return Vec::new();
    }
    let is_rust = rel.ends_with(".rs");
    let allow_single_quote = rel.ends_with(".ts") || rel.ends_with(".js");
    let mut findings = Vec::new();
    let mut in_cfg_test = false;
    let mut test_brace_depth: isize = 0;
    let mut in_block_comment = false;
    let lines: Vec<&str> = text.lines().collect();
    // The lines of a list read so far: the first and the last of them, and the extensions in them.
    let mut list: Option<(usize, usize, BTreeSet<String>)> = None;
    let close = |list: &mut Option<(usize, usize, BTreeSet<String>)>, findings: &mut Vec<(usize, String)>| {
        let Some((first, last, exts)) = list.take() else { return };
        // (One line alone is judged as a line, below; the mark may be at the line that opens the list.)
        if last > first && exts.len() >= 2 && !says_why(&lines, first) && !(first > 0 && says_why(&lines, first - 1)) {
            findings.push((first + 1, format!("{} ... {}", lines[first].trim(), lines[last].trim())));
        }
    };

    for (idx, line) in lines.iter().copied().enumerate() {
        let trimmed = line.trim();
        if in_block_comment {
            if trimmed.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if trimmed.starts_with("/*") {
            if !trimmed.contains("*/") {
                in_block_comment = true;
            }
            continue;
        }
        if trimmed.starts_with("//") || trimmed.starts_with('*') {
            continue;
        }
        if is_rust {
            if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test") {
                in_cfg_test = true;
                test_brace_depth = 0;
                continue;
            }
            if in_cfg_test {
                for ch in line.chars() {
                    if ch == '{' {
                        test_brace_depth += 1;
                    } else if ch == '}' {
                        test_brace_depth -= 1;
                    }
                }
                if test_brace_depth <= 0 && line.contains('}') {
                    in_cfg_test = false;
                }
                continue;
            }
        }
        let code = strip_line_comment(line);
        let lits = quoted_literals(code, allow_single_quote);
        if is_list_line(code, allow_single_quote) {
            let (_, last, exts) = list.get_or_insert_with(|| (idx, idx, BTreeSet::new()));
            *last = idx;
            exts.extend(lits.iter().flat_map(|lit| ext_hits_in_literal(lit, tracked)));
        } else if !code.trim().is_empty() {
            close(&mut list, &mut findings);
        }
        if lits.is_empty() {
            continue;
        }
        let mut distinct_exts = BTreeSet::new();
        let mut any_multi_list = false;
        for lit in lits {
            let hits = ext_hits_in_literal(lit, tracked);
            if hits.len() >= 2 {
                any_multi_list = true;
            }
            for h in hits {
                distinct_exts.insert(h);
            }
        }
        if distinct_exts.is_empty() {
            continue;
        }
        // KeyBinding::new("tab", ...) is a keyboard key, not a TSV extension.
        if code.contains("KeyBinding::new") && distinct_exts.len() == 1 && distinct_exts.contains("tab") {
            continue;
        }
        let multi = any_multi_list || distinct_exts.len() >= 2;
        if (multi || has_extension_context(code)) && !says_why(&lines, idx) {
            findings.push((idx + 1, trimmed.to_string()));
        }
    }
    close(&mut list, &mut findings);
    findings
}

fn scan_pickers(rel: &str, text: &str, tracked: &BTreeSet<&str>) -> Vec<(usize, String)> {
    if is_generated_file(text) {
        return Vec::new();
    }
    let allow_single_quote = rel.ends_with(".ts") || rel.ends_with(".js");
    let lines: Vec<&str> = text.lines().collect();
    let mut findings = Vec::new();
    let mut in_cfg_test = false;
    let mut brace_depth: isize = 0;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if rel.ends_with(".rs") {
            if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test") {
                in_cfg_test = true;
                brace_depth = 0;
                continue;
            }
            if in_cfg_test {
                for ch in line.chars() {
                    if ch == '{' {
                        brace_depth += 1;
                    } else if ch == '}' {
                        brace_depth -= 1;
                    }
                }
                if brace_depth <= 0 && line.contains('}') {
                    in_cfg_test = false;
                }
                continue;
            }
        }
        if trimmed.starts_with("//") {
            continue;
        }
        let code = strip_line_comment(line);
        let is_picker = code.contains("prompt_for_paths") || code.contains("pickFile(") || code.contains("pick_files(") || code.contains("pickFiles(");
        if !is_picker {
            continue;
        }
        // Inspect the call and up to 4 following lines for hardcoded extension literals.
        let window_end = (idx + 5).min(lines.len());
        let snippet = lines[idx..window_end].iter().map(|l| strip_line_comment(l)).collect::<Vec<_>>().join(" ");
        let has_lit = quoted_literals(&snippet, allow_single_quote)
            .into_iter()
            .any(|lit| !ext_hits_in_literal(lit, tracked).is_empty());
        if has_lit {
            findings.push((idx + 1, trimmed.to_string()));
        }
    }
    findings
}

fn walk_production_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    fn visit(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    matches!(n, "tests" | "examples" | "benches" | "i18n" | "node_modules" | "pkg" | "dist" | "target")
                }) {
                    continue;
                }
                visit(root, &p, out);
            } else {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name == "tests.rs" || name.ends_with("_tests.rs") || name.ends_with(".test.ts") || name.ends_with(".test.mjs") || name.ends_with(".d.ts") {
                    continue;
                }
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if rel.ends_with(".rs") || rel.ends_with(".ts") {
                    out.push((rel, p));
                }
            }
        }
    }
    for top in ["crates", "www", "apps"] {
        let dir = root.join(top);
        if dir.is_dir() {
            visit(root, &dir, &mut out);
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// T31 (R7 self-test): verifies the scanner catches hardcoded extension patterns and ignores non-extension words.
#[test]
fn k0189_t31_the_rule_finds_what_it_should() {
    let tracked = tracked_extensions();
    let must_catch_rs = [
        r#"let exts = ["odt", "ods"];"#,
        r#"if e.eq_ignore_ascii_case("md") {}"#,
        r#"if path.ends_with(".docx") {}"#,
        r#"matches!(e, "doc" | "dot")"#,
        r#"let x = p.with_extension("xlsx");"#,
        // A list over several lines, a mark without its reason, and a mark that is too far above.
        "const A: [&str; 2] = [\n    \"odt\",\n    // and\n    \"ods\",\n];",
        "const A: [&str; 2] = [\n    \"odt\",\n\n    \"ods\",\n];",
        "let v = vec![\n    \"odt\".into(),\n    \"ods\".into(),\n];",
        "matches!(e,\n    \"doc\"\n    | \"dot\"\n)",
        "// ext-list-ok:\nconst A: [&str; 2] = [\"odt\", \"ods\"];",
        "const A: [&str; 2] = [\"odt\", \"ods\"]; // ext-list-ok: -",
        "// ext-list-ok: names of screens\n\nconst A: [&str; 2] = [\"odt\", \"ods\"];",
        "let _ = \"ext-list-ok: names of screens\";\nconst A: [&str; 2] = [\"odt\", \"ods\"];",
    ];
    for sample in must_catch_rs {
        let hits = scan_source("crates/sample/src/a.rs", sample, &tracked);
        assert!(!hits.is_empty(), "T31: scanner missed Rust hardcoding: {sample}");
    }
    let ts_hits = scan_source("www/sample.ts", "input.accept = '.odt,.ods';", &tracked);
    assert!(!ts_hits.is_empty(), "T31: scanner missed TS accept hardcoding");
    let ts_union = scan_source("www/sample.ts", "export type K =\n  | 'odt'\n  | 'ods';\n", &tracked);
    assert_eq!(ts_union.iter().map(|h| h.0).collect::<Vec<_>>(), [2], "T31: a TS union over several lines, once");

    let must_ignore_rs = [
        r#"KeyBinding::new("tab", NextCell, None),"#,
        r#""tab" => text.push('\t'),"#,
        r#"// "docx" and "xlsx" in a comment"#,
        "#[cfg(test)]\nmod tests {\n    fn t() { let _ = [\"odt\", \"ods\"]; }\n}",
        r#""dot above" | "dot" => Some("dot"),"#,
        "// ext-list-ok: names of screens\nconst A: [&str; 2] = [\"doc\", \"pdf\"];",
        "const A: [&str; 2] = [\"doc\", \"pdf\"]; // ext-list-ok: 画面の名前",
        "// ext-list-ok: names of screens\nconst A: [&str; 2] = [\n    \"doc\",\n    \"pdf\",\n];",
        "f(\n    \"doc\",\n    x,\n    \"pdf\",\n);",
    ];
    for sample in must_ignore_rs {
        let hits = scan_source("crates/sample/src/a.rs", sample, &tracked);
        assert!(hits.is_empty(), "T31: scanner false-positive on {sample:?}: {hits:?}");
    }

    let picker_hit = scan_pickers(
        "crates/sample/src/a.rs",
        "cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters: vec![PathFilter { label: \"X\".into(), extensions: vec![\"xlsx\".into(), \"csv\".into()] }] });",
        &tracked,
    );
    assert!(!picker_hit.is_empty(), "T31/T32: picker scanner missed hardcoded vec!");
    let picker_ok = scan_pickers(
        "crates/sample/src/a.rs",
        "cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters: crate::open_filters::open_document_filters() });",
        &tracked,
    );
    assert!(picker_ok.is_empty(), "T31/T32: picker scanner false-positive: {picker_ok:?}");
}

/// T30 (R7): no hardcoded extension lists or extension comparisons outside `crates/ibis-formats/src/document_types.rs`.
#[test]
fn k0189_t30_no_extension_list_outside_the_list() {
    let root = repo_root();
    let tracked = tracked_extensions();
    let mut violations = Vec::new();
    for (rel, path) in walk_production_files(&root) {
        if rel == EXTENSION_LIST_HOME {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (line, snippet) in scan_source(&rel, &text, &tracked) {
            violations.push(format!("{rel}:{line}: {snippet}"));
        }
    }
    assert!(
        violations.is_empty(),
        "K0189 T30: {} hardcoded extension site(s) outside {EXTENSION_LIST_HOME}:\n{}",
        violations.len(),
        violations.join("\n")
    );
}

/// T32 (R7): every `prompt_for_paths` / `pickFile` / `pick_files` call takes its extensions from the list (or empty).
#[test]
fn k0189_t32_pickers_take_the_list() {
    let root = repo_root();
    let tracked = tracked_extensions();
    let mut violations = Vec::new();
    for (rel, path) in walk_production_files(&root) {
        if rel == EXTENSION_LIST_HOME {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (line, snippet) in scan_pickers(&rel, &text, &tracked) {
            violations.push(format!("{rel}:{line}: {snippet}"));
        }
    }
    assert!(
        violations.is_empty(),
        "K0189 T32: {} picker call(s) hardcode extensions:\n{}",
        violations.len(),
        violations.join("\n")
    );
}
