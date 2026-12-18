// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! T12 of tasks/doc/test-design/web-save-format-by-name.md: what is written under a name is chosen in one place (`ibis_formats::save_format::choose`) and made in one place
//! (`ibis_doc_service::save_bytes`), for every way of saving. Three checks of the source, as `save_entry_rule.rs` does:
//! 1. each entry (the window's save and copy, the browser's and the host's save, the MCP server's save, the command line's --export) asks `save_bytes` and makes no bytes itself;
//! 2. no call that makes the bytes of a file is outside `save_bytes.rs`, unless it says why (`// save-bytes-ok: <reason>` on its line or in the 14 lines before it);
//! 3. the choice and the making are built for the browser too (no `cfg(not(target_family = "wasm"))` on them), and no format has a hook of its own (`bytes_for_path`).

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

/// The one place the bytes are made, and the one place the format is chosen.
const MAKER: &str = "ibis-doc-service/src/save_bytes.rs";
const CHOICE: &str = "ibis-formats/src/save_format.rs";
/// A call of the maker.
const MAKER_CALLS: &[&str] = &["save_bytes::plan(", "save_bytes::bytes(", "save_bytes::package(", "save_bytes::command_line_text("];

/// The calls that make the bytes of a file of a format.
const BYTE_CALLS: &[&str] = &[
    "source.save(",
    ".save_template(",
    ".save_slideshow(",
    ".save_presentation(",
    "marp::write::write(",
    "export_docx_to_odt(",
    "write_odp(",
    "write_ods_with_source(",
    "sheet_to_csv(",
    "sheet_to_tsv(",
    "formats::write_xls(",
    "write_xls_report(",
    "export_presentation_to_markdown(",
    "export_docx_format(",
    "export_presentation_to_law_xml(",
    "export_presentation_to_lawtext(",
    "diagram::to_vsdx(",
];

/// The entries: (file, the function's line), and whether it is the command line's export (where only its text branches are the entry).
const ENTRIES: &[(&str, &str)] = &[
    ("ibis-office-shell/src/host_editor.rs", "pub fn host_bytes_named("),
    ("ibis-office-shell/src/save.rs", "fn prepare_save("),
    ("ibis-office-shell/src/file_actions.rs", "fn copy_job("),
    ("ibis-doc-service/src/tools_app.rs", "fn save_document("),
    ("ibis-office-app/src/lib.rs", "fn run_export("),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn is_byte_call(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//") && !code.starts_with("///") && !code.starts_with("//!") && BYTE_CALLS.iter().any(|c| code.contains(c)) && !code.contains("fn ")
}

/// The lines of the body of the function that starts at the line containing `head` (to its closing brace).
fn body<'a>(lines: &'a [(usize, &'a str)], head: &str) -> Option<Vec<&'a str>> {
    let start = lines.iter().position(|(_, l)| l.contains(head) && !l.trim_start().starts_with("//"))?;
    let mut depth = 0i64;
    let mut opened = false;
    let mut out = Vec::new();
    for (_, line) in &lines[start..] {
        out.push(*line);
        for c in line.chars() {
            match c {
                '{' => {
                    depth += 1;
                    opened = true;
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        if opened && depth <= 0 {
            return Some(out);
        }
    }
    None
}

/// The text branches of the command line's export (md, markdown, lawxml, lawtext, and the .pptx of `export::pptx`).
fn export_text_branch<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let Some(start) = lines.iter().position(|l| {
        l.contains("is_markdown(format)") && l.contains("\"lawxml\"") && l.contains("\"lawtext\"")
    }) else {
        return Vec::new();
    };
    let mut depth = 0i64;
    let mut out = Vec::new();
    for line in &lines[start..] {
        out.push(*line);
        depth += line.matches('{').count() as i64 - line.matches('}').count() as i64;
        if depth <= 0 && out.len() > 1 {
            break;
        }
    }
    out
}

fn check_entry(lines: &[&str], label: &str, problems: &mut Vec<String>) {
    if !lines.iter().any(|l| MAKER_CALLS.iter().any(|c| l.contains(c))) {
        problems.push(format!("{label}: asks no `save_bytes`"));
    }
    for line in lines {
        if is_byte_call(line) {
            problems.push(format!("{label}: makes the bytes itself: {}", line.trim()));
        }
    }
}

#[test]
fn t12_1_every_entry_asks_save_bytes_and_makes_no_bytes_itself() {
    let crates = crates_dir();
    let mut problems = Vec::new();
    for (file, head) in ENTRIES {
        let text = std::fs::read_to_string(crates.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let lines = production(&text);
        let Some(body) = body(&lines, head) else {
            problems.push(format!("{file}: `{head}` is not there (renamed? the rule names the entries)"));
            continue;
        };
        let label = format!("{file} {head}");
        if file.ends_with("ibis-office-app/src/lib.rs") {
            let branch = export_text_branch(&body);
            assert!(!branch.is_empty(), "the text branch of run_export is not found");
            check_entry(&branch, &format!("{label} (md, lawxml, lawtext)"), &mut problems);
        } else {
            check_entry(&body, &label, &mut problems);
        }
    }
    // The command line's .pptx (`export::pptx`).
    let text = std::fs::read_to_string(crates.join("ibis-office-app/src/export.rs")).unwrap();
    let lines = production(&text);
    match body(&lines, "pub(crate) fn pptx(") {
        Some(b) => check_entry(&b, "ibis-office-app/src/export.rs pptx", &mut problems),
        None => problems.push("export.rs: `fn pptx(` is not there".into()),
    }
    assert!(problems.is_empty(), "an entry chooses or makes its bytes by itself:\n{}", problems.join("\n"));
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

#[test]
fn t12_2_no_bytes_of_a_file_are_made_outside_save_bytes() {
    let crates = crates_dir();
    let dirs = ["ibis-office-shell/src", "ibis-office-app/src", "ibis-doc-service/src", "ibis-office-docx/src", "ibis-office-xlsx/src", "ibis-office-pptx/src", "ibis-office-vsdx/src", "ibis-office-pdf/src"];
    let mut files = Vec::new();
    for dir in dirs {
        rust_files(&crates.join(dir), &mut files);
    }
    assert!(files.len() > 50, "found only {} files", files.len());
    let (mut found, mut calls) = (Vec::new(), 0);
    for file in files {
        if file.to_string_lossy().replace('\\', "/").ends_with(MAKER) {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        let lines = production(&text);
        for (n, (number, line)) in lines.iter().enumerate() {
            if is_byte_call(line) {
                calls += 1;
                let from = n.saturating_sub(14);
                if !lines[from..=n].iter().any(|(_, l)| l.contains("save-bytes-ok:")) {
                    found.push(format!("{}:{}: {}", file.display(), number, line.trim()));
                }
            }
        }
    }
    assert!(calls >= 5, "the search found only {calls} calls: it is looking at the wrong thing");
    assert!(found.is_empty(), "{} calls make the bytes of a file outside `{MAKER}` without `// save-bytes-ok: <reason>`:\n{}", found.len(), found.join("\n"));
}

/// Whether the `fn` line at `index` has `cfg(not(target_family = "wasm"))` among the attribute lines right above it.
fn wasm_excluded(lines: &[(usize, &str)], index: usize) -> bool {
    lines[..index].iter().rev().map(|(_, l)| l.trim_start()).take_while(|l| l.starts_with("#[") || l.starts_with("///")).any(|l| l.contains("cfg(not(target_family = \"wasm\"))"))
}

#[test]
fn t12_3_the_choice_and_the_making_are_built_for_the_browser_and_no_format_has_its_own_hook() {
    let crates = crates_dir();
    let mut problems = Vec::new();
    for (file, heads) in [(CHOICE, &["pub fn choose(", "pub fn writable_extensions("][..]), (MAKER, &["pub fn plan(", "pub fn bytes(", "pub fn package("][..])] {
        let text = std::fs::read_to_string(crates.join(file)).unwrap();
        let lines = production(&text);
        for head in heads {
            match lines.iter().position(|(_, l)| l.contains(head)) {
                Some(i) if wasm_excluded(&lines, i) => problems.push(format!("{file}: `{head}` is not built for the browser")),
                Some(_) => {}
                None => problems.push(format!("{file}: `{head}` is not there")),
            }
        }
    }
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    for file in files {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        for (number, line) in production(&text) {
            if line.contains("bytes_for_path(") && !line.trim_start().starts_with("//") {
                problems.push(format!("{}:{number}: a format's own hook of the bytes: {}", file.display(), line.trim()));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(is_byte_call("    let bytes = source.save(&model, opts)?;"));
    assert!(is_byte_call("        made(ibis_odf::write_odp(model).map_err(failed)?, !request.copy)"));
    assert!(!is_byte_call("    // let bytes = source.save(&model, opts)?;"));
    assert!(!is_byte_call("    pub fn save_template(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {"));
    let lines = production("#[cfg(not(target_family = \"wasm\"))]\nfn bytes_for_path(a: u8) {\n}\n");
    assert!(wasm_excluded(&lines, 1));
    let lines = production("/// The choice.\npub fn choose(a: u8) {\n}\n");
    assert!(!wasm_excluded(&lines, 1));
    let lines = production("fn host_bytes_named(x: u8) {\n    let bytes = source.save(&m, o)?;\n}\nfn other() {}\n");
    let b = body(&lines, "fn host_bytes_named(").unwrap();
    assert_eq!(b.len(), 3);
    let mut problems = Vec::new();
    check_entry(&b, "x", &mut problems);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(ENTRIES.len() >= 5);
}
