// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! T9 of tasks/doc/test-design/web-save-format-by-name.md: `ibisOffice --export md | pptx | lawxml | lawtext` writes what every save writes under that name (E6 = E2:
//! `ibis_doc_service::save_bytes`, the one maker): the text the same bytes, a package its main part's content type.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `--export word --out-dir <dir> <file>`: the file written (the only one in the folder).
fn export(case: &str, word: &str, file: &str) -> (PathBuf, Vec<u8>) {
    let dir = root().join("target/save-format-cli").join(format!("{case}-{word}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", word, "--out-dir"]).arg(&dir).arg(root().join(file)).output().expect("the app runs");
    assert!(done.status.success(), "{case} {word}: {}", String::from_utf8_lossy(&done.stderr));
    let written = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).next().unwrap_or_else(|| panic!("{case} {word}: nothing written"));
    let bytes = std::fs::read(&written).unwrap();
    (written, bytes)
}

/// The model of `file` as the window opens it, and the bytes a save under `name` writes (E2's maker).
fn saved_as(file: &str, name: &str, law: bool) -> Vec<u8> {
    let path = root().join(file);
    let raw = std::fs::read(&path).unwrap();
    let markdown = ibis_formats::lawtext::path_input_to_markdown(&path, &raw).unwrap();
    let is_md = markdown.is_some() || file.ends_with(".md");
    // The model and the source the window holds (a package is written from its source).
    let opened = if is_md { ibis_formats::markdown::open_markdown_file(markdown.map(String::into_bytes).unwrap_or(raw), path.parent()).unwrap() } else { ibis_formats::open(raw).unwrap() };
    let model = opened.presentation;
    let mut facts = ibis_formats::save_format::SaveFacts::of(&model, path.file_name().and_then(|n| n.to_str()));
    facts.law |= law;
    let request = ibis_doc_service::save_bytes::SaveRequest { model: &model, source: Some(&opened.source), name, facts, sheet: 0, copy: false };
    ibis_doc_service::save_bytes::bytes(&request).unwrap().bytes
}

#[test]
fn t9_the_command_line_writes_what_a_save_writes() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let law = "crates/ibis-formats/tests/lawtext/administrative-procedure-act.lawtext";
    let cases = [
        ("C01", "md", "test/editing/issue404/plain.md"),
        ("C08", "md", "test/editing/autospace-letters.docx"),
        ("C45", "md", "test/editing/issue404/basic.md"),
        ("C47", "pptx", "test/editing/issue404/basic.md"),
        ("C40", "pptx", "test/editing/issue385-bullets.pptx"),
        ("C09", "lawxml", law),
        ("C09", "lawtext", law),
    ];
    let mut failures = Vec::new();
    let mut same = 0;
    for (case, word, file) in cases {
        let (written, bytes) = export(case, word, file);
        let name = written.file_name().unwrap().to_string_lossy().into_owned();
        let ext = name.rsplit('.').next().unwrap().to_string();
        let want_ext = match word {
            "lawxml" => "xml",
            other => other,
        };
        if ext != want_ext {
            failures.push(format!("{case} {word}: written as {name}"));
            continue;
        }
        let saved = saved_as(file, &name, matches!(word, "lawxml" | "lawtext"));
        let ok = if word == "pptx" {
            let main = |b: &[u8]| ibis_formats::ibis_ooxml::Package::open(b.to_vec()).ok().and_then(|p| p.content_type("ppt/presentation.xml").ok().flatten());
            let slides = |b: &[u8]| ibis_odf::read(b).map(|m| m.slides.len()).unwrap_or(0);
            main(&bytes).is_some_and(|ct| ct.ends_with("presentationml.presentation.main+xml")) && main(&bytes) == main(&saved) && slides(&bytes) == slides(&saved)
        } else {
            !bytes.starts_with(b"PK") && bytes == saved
        };
        if ok {
            same += 1;
        } else {
            failures.push(format!("{case} {word}: not what a save under {name} writes ({} bytes, {} saved)", bytes.len(), saved.len()));
        }
    }
    println!("T9 (E6): {same}/{}", cases.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
