// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0144 M8 (R12): the definitions of Word's built-in styles are the data `crates/ibis-formats/data/builtin_styles.xml` (measured with Word, with its source beside it), read when needed: no value of a
//! style (size, colour, typeface, spacing) is written in the source of the code that adds them to a document, and none of the entries (the list, the keys, the MCP tools, the outline, the Markdown shortcuts)
//! builds a style of Word's names by itself.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The text before the unit tests of a file.
fn non_test(text: &str) -> &str {
    text.split("#[cfg(test)]").next().unwrap_or(text)
}

#[test]
fn k0144_m8_the_code_that_adds_a_built_in_style_writes_no_value_of_it() {
    let code = source("crates/ibis-formats/src/builtin_styles.rs");
    let code = non_test(&code);
    // (b) both Japanese and English measured data files are embedded in the program, and the old unmeasured Rust override file is gone.
    assert!(code.contains("include_str!(\"../data/builtin_styles.xml\")"), "the Japanese definitions are read from the data file");
    assert!(code.contains("include_str!(\"../data/builtin_styles_en.xml\")"), "the English definitions are read from the data file");
    assert!(!root().join("crates/ibis-formats/src/builtin_styles_english.rs").exists(), "builtin_styles_english.rs must stay deleted now that English Word styles are measured");
    // (a) no number of a style, colour or typeface in the code
    for (pattern, what) in [("0x", "a hexadecimal colour"), ("635", "a twip or point in EMU"), ("12_700", "a point in EMU"), ("12700", "a point in EMU"), ("Calibri", "a typeface"), ("Cambria", "a typeface"), ("Rgb(", "a colour"), ("size: Some(", "a size")] {
        for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
            assert!(!line.contains(pattern), "builtin_styles.rs writes {what} ({pattern}): {line}");
        }
    }
}

#[test]
fn k0144_m8_no_entry_builds_a_style_of_words_names_by_itself() {
    for rel in [
        "crates/ibis-office-docx/src/editing.rs",
        "crates/ibis-office-docx/src/outline_ops.rs",
        "crates/ibis-office-docx/src/toolbar.rs",
        "crates/ibis-office-docx/src/style_new.rs",
        "crates/ibis-doc-service/src/tools_docx.rs",
        "crates/ibis-formats/src/builtin_styles.rs",
        // K0144 Q5: the styles of a header, a table of contents, an index and a table of authorities are the data's too.
        "crates/ibis-office-docx/src/index_fields.rs",
        "crates/ibis-office-docx/src/toa_fields.rs",
        "crates/ibis-office-docx/src/bibliography.rs",
    ] {
        let text = source(rel);
        let code = non_test(&text);
        for (n, line) in code.lines().enumerate() {
            let code_line = line.trim_start();
            if code_line.starts_with("//") {
                continue;
            }
            // `style_new.rs` makes a style the user names (`name: name.clone()`): the one `FlowStyle {` there is that.
            let user_made = rel.ends_with("style_new.rs") && line.contains("name: name.clone()");
            assert!(user_made || !line.contains("FlowStyle {") || line.contains("FlowStyle::default()"), "{rel}:{}: a style is built here, not read from the data: {line}", n + 1);
        }
    }
}

#[test]
fn k0144_m6_the_data_has_its_source_beside_it_and_every_style_is_read() {
    let source_text = source("crates/ibis-formats/data/BUILTIN-STYLES-SOURCE.txt");
    for needed in ["SHA-256", "Microsoft 365", "2026-12-01"] {
        assert!(source_text.contains(needed), "BUILTIN-STYLES-SOURCE.txt lacks {needed}");
    }
    let data = source("crates/ibis-formats/data/builtin_styles.xml");
    let in_data = data.matches("<w:style ").count();
    assert!(in_data >= 60, "{in_data}");
    // (c) a name that is not Word's gives nothing; (d) every style of both data files is read (the same count)
    assert!(ibis_formats::builtin_styles::find("Foo").is_none());
    assert_eq!(ibis_formats::builtin_styles::all().len(), in_data, "every w:style of the Japanese data is read");
    let source_en = source("crates/ibis-formats/data/BUILTIN-STYLES-EN-SOURCE.txt");
    for needed in ["SHA-256", "Microsoft 365", "1033", "2026-12-12"] {
        assert!(source_en.contains(needed), "BUILTIN-STYLES-EN-SOURCE.txt lacks {needed}");
    }
    let data_en = source("crates/ibis-formats/data/builtin_styles_en.xml");
    let in_data_en = data_en.matches("<w:style ").count();
    assert!(in_data_en >= 60, "{in_data_en}");
    assert_eq!(ibis_formats::builtin_styles::all_en().len(), in_data_en, "every w:style of the English data is read");
}

/// K0144 Q5: the doc-model's own commands write no definition of Word's header, caption, table of figures or table of contents styles (they are the data's: `ibis_formats::builtin_styles`).
#[test]
fn k0144_q5_doc_model_builds_no_style_of_words_names() {
    let text = source("crates/ibis-doc-model/src/flow_command.rs");
    let code = non_test(&text);
    for needed_out in ["name: \"caption\".into()", "name: \"table of figures\".into()", "name: \"header\"", "name: name.to_string(), based_on: normal"] {
        assert!(!code.contains(needed_out), "flow_command.rs builds a style of Word's names by itself: {needed_out}");
    }
}
