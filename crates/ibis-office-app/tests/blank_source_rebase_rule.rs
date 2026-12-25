// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Rule test (K0188 A7/C5 data-loss prevention): any non-OOXML loader that builds an `Opened`/`Source` onto a blank OOXML package (`blank_file`, `blank_file_for`, `blank_markdown_file`, `new_presentation`)
//! must open the blank package through `ibis_formats::open_blank_for_import` (not raw `open`), so opening the document in a window (`Source::rebased` / `Source::baseline_to_finish`) never overwrites
//! its empty baseline with the parsed model and turns an unmodified Save As into an empty OOXML file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn non_test(text: &str) -> &str {
    text.split("#[cfg(test)]").next().unwrap_or(text)
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "tests" | "target") {
                continue;
            }
            collect_rs(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "tests.rs" || name.ends_with("_tests.rs") {
                continue;
            }
            out.push(path);
        }
    }
}

/// Files allowed to pair a blank-package generator with raw `open(` (true new empty documents, immediate `save()` to OOXML bytes that are never returned directly with a blank baseline, or internal caches).
const ALLOWED_RAW_BLANK_OPEN: &[&str] = &[
    // Definitions themselves
    "crates/ibis-formats/src/blank.rs",
    "crates/ibis-formats/src/new_file.rs",
    "crates/ibis-formats/src/save/mod.rs",
    // True new blank documents (presentation == blank baseline)
    "crates/ibis-office-shell/src/file_actions.rs",
    "crates/ibis-doc-service/src/tools_app.rs",
    "crates/ibis-office-com/src/automation.rs", // `Workbooks.Add` of COM: an empty book, nothing is read into it
    // Immediate save() into real OOXML bytes (the blank Source is never returned as an Opened document)
    "crates/ibis-formats/src/hwpx.rs",
    "crates/ibis-formats/src/sbom_review.rs",
    "crates/ibis-formats/src/marp/mod.rs",
    "crates/ibis-formats/src/shape_clipboard.rs",
    "crates/ibis-jtd/src/lib.rs",
    "crates/ibis-doc-service/src/save_bytes.rs",
    "crates/ibis-doc-service/src/tools_docx_layout.rs",
    "crates/ibis-office-xlsx/src/chart_insert.rs",
    "crates/ibis-office-xlsx/src/clipboard_native.rs",
    // Cached presentation template for inserting charts
    "crates/ibis-office-shell/src/chart_insert.rs",
];

/// Every non-OOXML loader that builds a model onto a blank package must go through `open_blank_for_import`.
const REQUIRED_BLANK_IMPORT_LOADERS: &[&str] = &[
    "crates/ibis-formats/src/markdown.rs",
    "crates/ibis-formats/src/dpc.rs",
    "crates/ibis-formats/src/uke.rs",
    "crates/ibis-formats/src/oasys.rs",
    "crates/ibis-office-shell/src/read_file.rs",
    "crates/ibis-office-shell/src/xml_preview.rs",
    "crates/ibis-office-shell/src/fixed_layout.rs",
];

#[test]
fn non_ooxml_blank_package_loaders_must_use_open_blank_for_import() {
    let base = root();
    let mut files = Vec::new();
    collect_rs(&base.join("crates"), &mut files);
    let mut violations = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&base).unwrap().to_string_lossy().replace('\\', "/");
        if ALLOWED_RAW_BLANK_OPEN.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let code = non_test(&text);
        let non_comment: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let calls_blank = [
            "blank_file(",
            "blank_file_for(",
            "blank_file_for_locale(",
            "blank_markdown_file(",
            "blank_markdown_file_for_locale(",
            "blank_markdown_file_for_locale_and_os(",
            "new_presentation(",
            "new_presentation_for(",
            "new_presentation_for_locale(",
        ]
            .iter()
            .any(|p| non_comment.contains(p));
        if !calls_blank {
            continue;
        }
        let calls_raw_open = ["save::open(", "crate::open(", "ibis_formats::open(", "and_then(ibis_formats::open)"]
            .iter()
            .any(|p| non_comment.contains(p));
        if calls_raw_open {
            violations.push(rel);
        }
    }
    assert!(
        violations.is_empty(),
        "Blank-package loader uses raw `open(...)` instead of `open_blank_for_import(...)` (window `rebased()` would erase imported contents on Save As): {violations:?}"
    );
}

#[test]
fn known_non_ooxml_loaders_call_open_blank_for_import() {
    let base = root();
    for rel in REQUIRED_BLANK_IMPORT_LOADERS {
        let text = std::fs::read_to_string(base.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let code = non_test(&text);
        assert!(
            code.contains("open_blank_for_import("),
            "{rel} must open its blank package via `open_blank_for_import(...)`"
        );
    }
}

#[test]
fn open_blank_for_import_protects_baseline_across_rebase_and_finish() {
    let mut opened = ibis_formats::open_blank_for_import(ibis_formats::blank_markdown_file().unwrap()).unwrap();
    assert!(opened.source.preserves_blank_baseline(), "open_blank_for_import must set blank-baseline protection");
    assert!(opened.source.baseline_to_finish().is_none(), "baseline_to_finish must not mutate an imported blank baseline");
    let flow = opened.presentation.flow.as_mut().unwrap();
    Arc::make_mut(flow).body = vec![ibis_doc_model::Block::Paragraph(ibis_doc_model::FlowParagraph {
        id: 1,
        runs: vec![ibis_doc_model::FlowRun::new(
            ibis_doc_model::FlowRunKind::Text("Imported body".into()),
            ibis_doc_model::FlowRunStyle::default(),
        )],
        ..Default::default()
    })];
    let rebased = Arc::new(opened.source).rebased(&opened.presentation);
    let docx = rebased.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let again = ibis_formats::open(docx).unwrap();
    let text: String = again.presentation.flow.as_ref().unwrap().body.iter().filter_map(|b| match b {
        ibis_doc_model::Block::Paragraph(p) => Some(p.text()),
        _ => None,
    }).collect();
    assert!(text.contains("Imported body"), "rebased blank-import source lost its body on save: {text:?}");
}
