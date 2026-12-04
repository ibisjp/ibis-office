// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0149 T12 (a rule): the text of a CSV or TSV is typed in one place, `ibis_calc::input::CsvTyping`, which the setting `xlsx.csv.excel-compat` decides. A function that reads a CSV or TSV as a table
//! does not guess a type by itself (`parse_imported` on a field, or `parse::<f64>` of one): the files below take their cells' types from a `CsvTyping`. The few other places that guess a type are
//! listed with the reason: what a user types into a cell, a pasted table, the text import wizard (the user picks the types there), the replacement results.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name != "target" && name != "tests" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The files that read a CSV or TSV as a table and must type its fields by a `CsvTyping` (they never call `parse_imported` or parse a field as a number themselves).
const CSV_TABLE_READERS: &[&str] = &[
    "ibis-formats/src/xlsx.rs",                    // csv_chunk: opening a text file
    "ibis-formats/src/save/mod.rs",                // the rest of a big file
    "ibis-formats/src/csv.rs",                     // workbook_build
    "ibis-doc-model/src/query/csv_stream_source.rs", // a CSV of a dataset or the SQL panel, streamed
    "ibis-office-xlsx/src/sql_query_data.rs",      // a CSV of the SQL panel in the browser
    "ibis-office-xlsx/src/sql_query.rs",
    "ibis-doc-service/src/tools_xlsx_sql.rs",      // a CSV of the MCP's SQL tool
];

#[test]
fn a_csv_table_reader_does_not_guess_types_by_itself() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for rel in CSV_TABLE_READERS {
        let text = std::fs::read_to_string(crates.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        // Only the code, not the tests at the end of the file.
        let code = text.split("#[cfg(test)]").next().unwrap();
        for needle in ["parse_imported(", "field.trim().parse::<f64>()", ".trim().parse::<f64>().ok().filter(|n| n.is_finite())"] {
            // `csv.rs` writes a program's own data typed as Excel (`CsvTyping::EXCEL`), which it passes explicitly; it never calls the guess itself.
            assert!(!code.contains(needle), "{rel} guesses a type by itself ({needle}): take it from a `CsvTyping` (K0149)");
        }
        assert!(text.contains("CsvTyping") || *rel == "ibis-office-xlsx/src/sql_query.rs", "{rel} does not use a CsvTyping");
    }
}

/// Where `parse_imported` is called at all, and why that is not a CSV or TSV read as a table.
const GUESSES_WITH_A_REASON: &[(&str, &str)] = &[
    ("ibis-calc/src/input.rs", "the definition, and `CsvTyping::parse` which decides"),
    ("ibis-office-xlsx/src/clipboard_html.rs", "a table pasted from the clipboard"),
    ("ibis-office-xlsx/src/text_columns.rs", "テキストを列に分割: the user picks the way"),
    ("ibis-office-xlsx/src/import_text.rs", "the text import wizard: the user picks each column's type"),
    ("ibis-office-xlsx/src/clipboard.rs", "text pasted from the clipboard"),
    ("ibis-office-xlsx/src/find.rs", "the result of a replacement"),
    ("ibis-calc/src/bin/region_read.rs", "a measuring tool of the calculation (reads regions, not a file opened)"),
];

#[test]
fn the_places_that_guess_a_type_are_listed() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut found = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let code = text.split("#[cfg(test)]").next().unwrap();
        if code.contains("parse_imported(") {
            found.push(rel);
        }
    }
    found.sort();
    let mut listed: Vec<String> = GUESSES_WITH_A_REASON.iter().map(|(f, _)| f.to_string()).collect();
    listed.sort();
    assert_eq!(found, listed, "a place that guesses the type of a field is listed with its reason (or takes it from a `CsvTyping`)");
}
