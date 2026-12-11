// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The application asks the system for the reading of Japanese text in one place (GitHub issue #380, T28): `ibis_calc::text_order::japanese_reading`,
//! over macOS's `CFStringTokenizer` and Windows's `IFELanguage`. The ルビ dialog's readings (`ibis-office-docx/src/ruby_reading.rs`) and the sort's both come
//! through it; a second declaration of either service would be a second way to read that could answer differently.

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn issue380_t28_one_place_asks_the_system_for_readings() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    let using = |needle: &str| -> Vec<String> {
        files
            .iter()
            .filter(|f| !f.ends_with("reading_rule.rs") && std::fs::read_to_string(f).is_ok_and(|t| t.contains(needle)))
            .map(|f| f.strip_prefix(&crates).unwrap_or(f).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"))
            .collect()
    };
    assert_eq!(using("fn CFStringTokenizerCreate("), ["ibis-calc/src/text_order.rs"]);
    assert_eq!(using("Ime::IFELanguage"), ["ibis-calc/src/text_order.rs"]);
    let ruby = std::fs::read_to_string(crates.join("ibis-office-docx/src/ruby_reading.rs")).expect("the ruby's readings");
    assert!(ruby.contains("ibis_calc::text_order::japanese_reading("), "the ルビ dialog reads through the one function");
}
