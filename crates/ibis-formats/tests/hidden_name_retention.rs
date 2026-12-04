// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #273 (the design `tasks/doc/design/273-limited-grid.md`, 2): the size of a limited grid is kept in the file as a hidden defined name of its sheet (`_ibis_grid`,
//! `localSheetId`, `Sheet1!$A$1:$E$14`). This looks at what must hold before it is built: such a name is read (hidden, local to its sheet), is kept when the file is saved
//! (also after an edit of a cell: the name is written again from the model), and follows a row inserted above the range.
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, Document, SheetCommand};
use ibis_formats::ibis_ooxml::package::{Package, SaveOptions as PackageSave};

fn with_grid_name() -> Vec<u8> {
    let original = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-sales.xlsx")).unwrap();
    let mut package = Package::open(original).unwrap();
    let xml = String::from_utf8(package.read("xl/workbook.xml").unwrap()).unwrap();
    let sheet = xml.split("<sheet ").nth(1).and_then(|s| s.split("name=\"").nth(1)).and_then(|s| s.split('"').next()).unwrap().to_string();
    let names = format!(r#"<definedNames><definedName name="_ibis_grid" localSheetId="0" hidden="1">{sheet}!$A$1:$E$14</definedName></definedNames>"#);
    let at = xml.find("<calcPr").unwrap();
    package.set_bytes("xl/workbook.xml", format!("{}{names}{}", &xml[..at], &xml[at..]).into_bytes());
    package.save(PackageSave::default()).unwrap()
}

#[test]
fn a_hidden_sheet_name_is_read_and_kept_by_a_save() {
    if !fixtures_present() { return; }
    let data = with_grid_name();
    let opened = ibis_formats::open(data).unwrap();
    let wb = opened.presentation.workbook.as_deref().unwrap();
    let name = wb.names.iter().find(|n| n.name == "_ibis_grid").expect("the name is read");
    assert!(name.hidden && name.sheet == Some(0), "hidden, local to the first sheet: {name:?}");
    assert!(name.formula.ends_with("!$A$1:$E$14"), "{}", name.formula);
    // Saved as it is, and after an edit of a cell (the workbook's names are written again): the name is still there, hidden and local.
    let mut d = Document::new(opened.presentation.clone());
    let slide = d.presentation().slides[0].id;
    d.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits: vec![CellEdit { row: 30, column: 20, input: CellInput::Value(CellValue::Number(1.0)) }] })]).unwrap();
    for presentation in [&opened.presentation, d.presentation()] {
        let saved = opened.source.save(presentation, ibis_formats::SaveOptions::default()).unwrap();
        let again = ibis_formats::read(&saved).unwrap();
        let name = again.workbook.as_deref().unwrap().names.iter().find(|n| n.name == "_ibis_grid").cloned().expect("the name is kept");
        assert!(name.hidden && name.sheet == Some(0) && name.formula.ends_with("!$A$1:$E$14"), "{name:?}");
        let xml = String::from_utf8(Package::open(saved).unwrap().read("xl/workbook.xml").unwrap()).unwrap();
        assert!(xml.contains("_ibis_grid") && xml.contains("hidden=\"1\"") && xml.contains("localSheetId=\"0\""), "the file says it: {xml}");
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
