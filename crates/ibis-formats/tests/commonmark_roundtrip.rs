// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The CommonMark 0.31.2 examples (#286), opened as a document, saved to a .docx, read again and written back to Markdown: both
//! the original and the written-back text must render to the same HTML (pulldown-cmark, a CommonMark renderer, draws both; whitespace outside `<pre>` is one space).
//! The examples are the specification's own (CC BY-SA 4.0), so they are not kept in the repository: `scripts/test-data/fetch-commonmark-spec.sh`
//! downloads `spec.json` to `target/commonmark/`, and this test (run with `--ignored`) reads it. It writes the failing examples to
//! `target/commonmark/failures.tsv`.

fn render(markdown: &str) -> String {
    ibis_formats::markdown::normalised_html(markdown)
}

fn round_trip(markdown: &str) -> Result<String, String> {
    let docx = ibis_formats::markdown::import_markdown_to_docx_bytes(markdown.as_bytes()).map_err(|e| e.to_string())?;
    let opened = ibis_formats::open(docx).map_err(|e| e.to_string())?;
    ibis_formats::markdown::export_presentation_to_markdown(&opened.presentation).map_err(|e| e.to_string())
}

#[test]
#[ignore = "needs target/commonmark/spec.json: run scripts/test-data/fetch-commonmark-spec.sh"]
fn commonmark_0_31_2_examples_survive_open_save_and_write_back() {
    let path = std::env::var_os("IBIS_COMMONMARK_SPEC").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/commonmark/spec.json"));
    let spec: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap();
    let examples = spec.as_array().expect("an array of examples");
    assert_eq!(examples.len(), 652, "CommonMark 0.31.2 has 652 examples");
    let mut failures = Vec::new();
    let mut held_as_source = 0usize;
    let mut by_section: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for example in examples {
        let number = example["example"].as_u64().unwrap();
        let markdown = example["markdown"].as_str().unwrap();
        let section = example["section"].as_str().unwrap().to_owned();
        let result = std::panic::catch_unwind(|| round_trip(markdown));
        let ok = match &result {
            Ok(Ok(written)) => render(written) == render(markdown),
            _ => false,
        };
        // How many of the examples the document keeps as structure (no block of it is held as Markdown source).
        if let Ok(opened) = ibis_formats::markdown::open_markdown(markdown.as_bytes().to_vec()) {
            let flow = opened.presentation.flow.as_ref().unwrap();
            if flow.body.iter().any(|block| matches!(block, ibis_doc_model::Block::Paragraph(p) if p.style.as_deref().and_then(|id| flow.styles.styles.get(id)).is_some_and(|style| style.name == "Markdown Source"))) {
                held_as_source += 1;
            }
        }
        let entry = by_section.entry(section.clone()).or_default();
        entry.0 += 1;
        if ok {
            entry.1 += 1;
        } else {
            let detail = match result {
                Ok(Ok(written)) => format!("{written:?}"),
                Ok(Err(e)) => format!("error: {e}"),
                Err(_) => "panic".to_owned(),
            };
            failures.push(format!("{number}\t{section}\t{markdown:?}\t{detail}"));
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/commonmark");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("failures.tsv"), failures.join("\n")).unwrap();
    for (section, (total, passed)) in &by_section {
        eprintln!("{passed:>3} / {total:>3}  {section}");
    }
    eprintln!("{held_as_source} of the examples keep a block as Markdown source (a block the document model cannot carry exactly)");
    eprintln!("CommonMark 0.31.2 round trip: {} / {} examples", examples.len() - failures.len(), examples.len());
    assert!(failures.is_empty(), "{} of {} examples do not survive (see target/commonmark/failures.tsv)", failures.len(), examples.len());
}
