// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350 T01, T03 (U1): the undo history has one limit, a number of bytes defined once, and every step goes onto the undo and the redo lists through the two
//! functions that hold it (no way around the budget). Read from the sources.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !matches!(path.file_name().and_then(|n| n.to_str()), Some("target" | "tests" | ".git")) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// T01: one constant of the history's size in the program's crates; no constant, setting or option of a number of undo steps.
#[test]
fn issue350_undo_limit_is_one_constant() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut defined = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_start();
            let Some(rest) = line.strip_prefix("pub const ").or_else(|| line.strip_prefix("const ")).or_else(|| line.strip_prefix("pub(crate) const ")) else { continue };
            let name = rest.split(':').next().unwrap_or("").trim().to_ascii_uppercase();
            let numeric = rest.split(':').nth(1).is_some_and(|t| ["usize", "u64", "u32", "i64", "i32", "f64", "f32"].contains(&t.split('=').next().unwrap_or("").trim()));
            if (name.contains("UNDO") || name.contains("REDO") || name.contains("HISTORY")) && numeric {
                defined.push(format!("{}:{}: {line}", file.display(), n + 1));
            }
        }
        assert!(!text.contains("--max-undo") && !text.contains("max_undo"), "T01: no option of the undo history's size: {}", file.display());
    }
    assert_eq!(defined.len(), 1, "T01: one constant of the undo history: {defined:#?}");
    assert!(defined[0].contains("UNDO_HISTORY_BYTES"), "{defined:?}");
}

/// T03: in `command.rs` the undo and redo lists are pushed onto only in `push_undo` and `push_redo` (which hold the budget).
#[test]
fn issue350_every_push_goes_through_the_budget() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/command.rs")).unwrap();
    let mut function = String::new();
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("fn ").or_else(|| trimmed.strip_prefix("pub fn ")) {
            function = rest.split('(').next().unwrap_or("").to_string();
        }
        for push in ["self.undo.push", "self.redo.push", "self.undo.insert", "self.redo.insert", "self.undo.extend", "self.redo.extend", "self.undo.append", "self.redo.append"] {
            if line.contains(push) && !matches!(function.as_str(), "push_undo" | "push_redo") {
                found.push(format!("{}: {} in {function}", n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "T03: a push past the budget: {found:#?}");
    // The budget a test sets is in this crate's tests only.
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = lines.iter().position(|l| l.starts_with("pub(crate) static TEST_HISTORY_BUDGET")).expect("the test budget");
    assert!(lines[at - 1] == "ibis_tls::thread_local! {" && lines[at - 2] == "#[cfg(test)]", "T03: the test budget is in cfg(test) only");
    for (n, line) in lines.iter().enumerate() {
        if line.contains("TEST_HISTORY_BUDGET") && n != at && !line.starts_with("//") {
            assert!(lines[n.saturating_sub(3)..n].contains(&"#[cfg(test)]"), "T03: the test budget is read under cfg(test) only: line {}", n + 1);
        }
    }
}

/// T02 (U1): one undo history: no field outside `command.rs` keeps lists of commands or copies of whole documents (a second history would not be held to the budget). The fields
/// that look like one and are not are listed with why.
#[test]
fn issue350_no_second_undo_history() {
    const ALLOWED: &[(&str, &str)] = &[
        // The sheets of a workbook being read from an .xls file, not copies of a document.
        ("ibis-formats/src/xls.rs", "sheets: Vec<Sheet>"),
    ];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let kinds = ["Command", "Presentation", "Document", "FlowDocument", "Sheet", "Diagram", "DiagramSnapshot"];
    let mut found = Vec::new();
    for file in &files {
        let shown = file.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        if shown.ends_with("ibis-doc-model/src/command.rs") || shown.contains("/src/tests/") {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap_or_default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("//") || line.starts_with("let ") || line.contains("fn ") {
                continue;
            }
            let Some((name, ty)) = line.split_once(':') else { continue };
            let name = name.trim().trim_start_matches("pub(crate) ").trim_start_matches("pub ");
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name.is_empty() {
                continue;
            }
            let ty: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
            let ty = ty.trim_end_matches(',');
            for kind in kinds {
                let nested = [format!("Vec<Vec<{kind}>>"), format!("VecDeque<Vec<{kind}>>"), format!("Vec<Vec<crate::{kind}>>"), format!("Vec<Vec<ibis_doc_model::{kind}>>")];
                let copies = [format!("Vec<{kind}>"), format!("VecDeque<{kind}>"), format!("Vec<ibis_doc_model::{kind}>"), format!("Vec<crate::{kind}>")];
                let is_list_of_commands = kind == "Command" && nested.iter().any(|n| ty.contains(n.as_str()));
                let is_copies = kind != "Command" && copies.iter().any(|c| ty == c.as_str() || ty == format!("std::collections::{c}"));
                if (is_list_of_commands || is_copies) && !ALLOWED.iter().any(|(f, l)| shown.ends_with(f) && line.contains(l)) {
                    found.push(format!("{shown}: {line}"));
                }
            }
        }
    }
    assert!(found.is_empty(), "T02: a second undo history (or add it to ALLOWED with why): {found:#?}");
}

/// The byte arrays of the model (pictures, fonts, files) are written by `Debug` through `DebugBytes`, so the history counts them by their length (#350: a picture of 20 MB is
/// 20 MB of history, not hundreds). A byte array field is in a struct whose `Debug` is written by hand with `DebugBytes`, or is listed here with why it is never in a command.
#[test]
fn issue350_byte_arrays_are_counted_by_their_length() {
    const NOT_IN_COMMANDS: &[(&str, &str)] = &[
        // The presentation's own PDF: a command never holds a whole presentation.
        ("model.rs", "pub pdf_bytes: Option<std::sync::Arc<[u8]>>"),
        // A table of the program, not of a document.
        ("variant_clusters.rs", "bytes: Vec<u8>"),
    ];
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut bad = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let mut current_struct = String::new();
        for line in &lines {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("pub struct ").or_else(|| t.strip_prefix("struct ")).or_else(|| t.strip_prefix("pub(crate) struct ")) {
                current_struct = rest.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("").to_string();
            }
            // A `static` is no field of a struct: no command holds it (variant_clusters.rs: the reader of the installed dictionary, a function's bytes).
            let item = t.trim_start_matches("pub ").trim_start_matches("pub(crate) ");
            let bytes_field = !t.starts_with("//") && !t.contains("fn ") && !t.starts_with("let ") && !item.starts_with("static ") && t.contains(':') && ["Arc<[u8]>", "Vec<u8>", "Box<[u8]>"].iter().any(|b| t.split_once(':').is_some_and(|(_, ty)| ty.contains(b)));
            if !bytes_field {
                continue;
            }
            let name = file.file_name().unwrap().to_string_lossy();
            if NOT_IN_COMMANDS.iter().any(|(f, l)| name == *f && t.contains(l)) {
                continue;
            }
            let field = t.split(':').next().unwrap().trim().trim_start_matches("pub ").to_string();
            let by_hand = text.contains(&format!("impl std::fmt::Debug for {current_struct} "));
            let through = text.contains(&format!("DebugBytes(&self.{field})"));
            if !(by_hand && through) {
                bad.push(format!("{name}: {current_struct}.{field}"));
            }
        }
    }
    assert!(bad.is_empty(), "byte arrays not written through DebugBytes: {bad:#?}");
}
