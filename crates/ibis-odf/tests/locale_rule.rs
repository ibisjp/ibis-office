// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The product reads an ODP for the UI language: the functions of `ibis_odf` without a language (`read`, `open`, `open_progressive*`,
//! `to_ooxml`, `odp_to_pptx`) read it for Japanese, and the app's code calls the `*_for_locale` ones (`read_for_locale`,
//! `open_for_locale`, `open_progressive_with_locale`, `to_ooxml_for_locale`, `odp_to_pptx_for_locale`) with the language it opens the file
//! in. The calls that stay without a language are listed here with the reason; a new one fails this test.

use std::path::{Path, PathBuf};

/// The calls without a language that are kept: (file, call, how many, why).
const KEPT: &[(&str, &str, usize, &str)] = &[
    // The 文書の比較 and 文書の統合 of the document view read the other file's text (its `flow`): an ODP's theme is not used.
    ("crates/ibis-office-docx/src/editing.rs", "ibis_odf::read(", 3, "a document's text (flow) and an INCLUDETEXT field's file: no theme"),
    ("crates/ibis-office-docx/src/merge_panel/workflow.rs", "ibis_odf::read(", 1, "the mail merge's workbook: no theme"),
    ("crates/ibis-office-docx/src/template.rs", "ibis_odf::read(", 1, "a template's styles (flow): no theme"),
    // The scenario harness reads a saved file again as the tests open it: the tests run in Japanese.
    ("crates/ibis-office-shell/src/scenario.rs", "ibis_odf::read(", 1, "the scenario harness, run in Japanese"),
];

const CALLS: &[&str] = &[
    "ibis_odf::read(",
    "ibis_odf::open(",
    "ibis_odf::open_progressive(",
    "ibis_odf::open_progressive_with(",
    "ibis_odf::to_ooxml(",
    "ibis_odf::odp_to_pptx(",
    "ibis_odf::odp::to_pptx(",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            // Tests, examples and benches are not the product.
            if !matches!(name, "tests" | "examples" | "benches" | "target") {
                rust_files(&p, out);
            }
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

/// The product code of a file: without its test module (`#[cfg(test)]` followed by `mod`, at the end of the file) and comments.
fn product_code(text: &str) -> String {
    let mut code = text;
    if let Some(at) = text.match_indices("#[cfg(test)]").map(|(i, _)| i).find(|&i| text[i..].trim_start_matches("#[cfg(test)]").trim_start().starts_with("mod ")) {
        code = &text[..at];
    }
    code.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_product_reads_an_odp_for_the_ui_language() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for e in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        // ibis-odf itself defines them (and its language-less functions call the `*_for_locale` ones with "ja").
        if e.file_name() != "ibis-odf" {
            rust_files(&e.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 100, "the crates are found ({})", files.len());
    let mut wrong = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let code = product_code(&std::fs::read_to_string(&path).unwrap_or_default());
        for call in CALLS {
            let n = code.matches(call).count();
            let kept = KEPT.iter().find(|(f, c, _, _)| *f == rel && c == call).map_or(0, |k| k.2);
            if n != kept {
                wrong.push(format!("{rel}: {n} of `{call}` (kept: {kept})"));
            }
        }
    }
    assert!(wrong.is_empty(), "call the `*_for_locale` function with the UI language, or list the call in KEPT with the reason:\n{}", wrong.join("\n"));
}
