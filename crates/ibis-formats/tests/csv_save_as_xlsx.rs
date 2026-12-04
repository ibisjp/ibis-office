// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A CSV opened and saved as a workbook (名前を付けて保存 .xlsx, the copy) keeps its cells (ibisWorks report on the browser 0.8.10.1: the saved xlsx was empty).

use ibis_formats::{SaveOptions, open, open_progressive};

const CSV: &str = "name,qty\nalpha,11\nbeta,22\ngamma,33\n";

fn sheet_text(xlsx: Vec<u8>) -> String {
    let reopened = open(xlsx).expect("the saved file opens");
    format!("{:?}", reopened.presentation.slides.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>())
}

#[test]
fn a_csv_saved_as_xlsx_has_its_cells() {
    let opened = open(CSV.as_bytes().to_vec()).expect("open");
    // As the window does as it opens a file (`set_loaded_source`): the source is rebased onto the model it shows.
    let source = std::sync::Arc::new(opened.source).rebased(&opened.presentation);
    let saved = source.save(&opened.presentation, SaveOptions::default()).expect("save");
    let text = sheet_text(saved);
    assert!(text.contains("alpha") && text.contains("gamma"), "{text}");
}

#[test]
fn a_progressively_opened_csv_saved_as_xlsx_has_its_cells() {
    let (opened, _rx) = open_progressive(CSV.as_bytes().to_vec(), 100_000).expect("open");
    let source = std::sync::Arc::new(opened.source).rebased(&opened.presentation);
    let saved = source.save(&opened.presentation, SaveOptions::default()).expect("save");
    let text = sheet_text(saved);
    assert!(text.contains("alpha") && text.contains("gamma"), "{text}");
}
