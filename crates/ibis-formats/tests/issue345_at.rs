// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #345 (design: `tasks/doc/test-design/issue-345.md`; the numbers T01... are that document's): a formula the file keeps as a plain one (no dynamic array mark on its cell)
//! is shown as Excel 365 shows it, with the implicit intersection operator `@` where a range is wanted as one value; `_xlfn.SINGLE(...)` is `@`; saving writes it back as the file had it.
//! The file is made from the blank workbook with a sheet of the formulas Excel wrote (the cells of the reporter's `ATMARK.xlsx`).

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::CellValue;

const SHEET: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
<row r="1"><c r="A1"><v>10</v></c></row>
<row r="2"><c r="A2"><v>20</v></c><c r="B2"><f>A1:A3</f><v>20</v></c><c r="C2"><f>_xlfn.SINGLE(A1:A3)</f><v>20</v></c><c r="D2"><f>{10;11;12}</f><v>10</v></c><c r="E2"><f>A1+1</f><v>11</v></c><c r="F2"><f>SUM(A1:A3)</f><v>60</v></c><c r="G2"><f>LEN(A1:A3)</f><v>2</v></c><c r="H2"><f>OFFSET(A1,0,0,3,1)</f><v>10</v></c></row>
<row r="3"><c r="A3"><v>30</v></c><c r="B3"><f>A1:A3*2</f><v>60</v></c></row>
</sheetData></worksheet>"#;

fn workbook() -> Vec<u8> {
    let mut package = ibis_ooxml::Package::open(ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    package.set_bytes("xl/worksheets/sheet1.xml", SHEET.as_bytes().to_vec());
    package.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

fn formula_of(opened: &ibis_formats::Opened, cell: &str) -> Option<String> {
    let column = u32::from(cell.as_bytes()[0] - b'A');
    let row = cell[1..].parse::<u32>().unwrap() - 1;
    let sheet = opened.presentation.slides.iter().find_map(|s| sheet_of_slide(s)).expect("a sheet");
    sheet.cell(row, column).and_then(|c| c.formula.clone())
}

/// T01, T02, T03, T05: what shows `@`.
#[test]
fn t01_t05_a_plain_formula_shows_the_at_excel_shows() {
    let opened = ibis_formats::open(workbook()).unwrap();
    let shown = |cell| formula_of(&opened, cell);
    assert_eq!(shown("B2").as_deref(), Some("@A1:A3"), "a range in a plain cell is intersected");
    assert_eq!(shown("C2").as_deref(), Some("@A1:A3"), "the file's SINGLE is the @");
    assert_eq!(shown("D2").as_deref(), Some("@{10;11;12}"), "an array constant is its first element");
    assert_eq!(shown("E2").as_deref(), Some("A1+1"), "no @ on one cell");
    assert_eq!(shown("F2").as_deref(), Some("SUM(A1:A3)"), "no @ where SUM takes the range");
    assert_eq!(shown("G2").as_deref(), Some("LEN(@A1:A3)"));
    assert_eq!(shown("H2").as_deref(), Some("@OFFSET(A1,0,0,3,1)"));
    assert_eq!(shown("B3").as_deref(), Some("@A1:A3*2"));
    let sheet = opened.presentation.slides.iter().find_map(|s| sheet_of_slide(s)).unwrap();
    assert_eq!(sheet.cell(1, 1).map(|c| c.value.clone()), Some(CellValue::Number(20.0)), "the value of the file stays");
}

/// T14: nothing changed in the cells: they are saved as the file had them (`A1:A3` stays, no SINGLE added), and a cell changed beside them leaves them.
#[test]
fn t14_plain_formulas_are_saved_as_they_were() {
    let data = workbook();
    let opened = ibis_formats::open(data.clone()).unwrap();
    let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let sheet = String::from_utf8(ibis_ooxml::Package::open(saved).unwrap().read("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(sheet.contains("<f>A1:A3</f>") && sheet.contains("<f>A1:A3*2</f>") && sheet.contains("<f>{10;11;12}</f>"), "{sheet}");
    assert!(!sheet.contains('@'), "no @ in the file");
    assert_eq!(sheet.matches("_xlfn.SINGLE(A1:A3)").count(), 1, "the one the file had");
}

/// T16 (made for the Excel check, `scripts/corpus/atmark_formula2_win.ps1`-style: Excel opens the files and reads `Formula2` and the value): the file of the sheet above saved unchanged, and
/// saved after C3 was given `=@A1:A3`, `D3` `=LEN(@A1:A3)` and `E3` `=SUM(@A1:A3)` (an `@` Excel would not have put there).
#[test]
fn t16_files_for_excel_to_open() {
    use ibis_doc_model::{CellEdit, CellInput, Command, Document, SheetCommand};
    let opened = ibis_formats::open(workbook()).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue345");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("unchanged.xlsx"), opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let slide = d.presentation().slides.iter().find(|s| sheet_of_slide(s).is_some()).unwrap().id;
    let edits = [(2, 2, "@A1:A3"), (2, 3, "LEN(@A1:A3)"), (2, 4, "SUM(@A1:A3)")].into_iter().map(|(row, column, f)| CellEdit { row, column, input: CellInput::Formula(f.to_string()) }).collect();
    d.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits })]).unwrap();
    let saved = opened.source.save(d.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    std::fs::write(dir.join("edited.xlsx"), &saved).unwrap();
    let sheet = String::from_utf8(ibis_ooxml::Package::open(saved).unwrap().read("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(sheet.contains("<f>LEN(A1:A3)</f>"), "{sheet}");
    assert!(sheet.contains("_xlfn.SINGLE(A1:A3)"), "an @ Excel would not put is written as SINGLE: {sheet}");
}

/// T21: the workbooks Excel 365 saved as .xls, .xlsb and .ods (`target/issue345/x.*`, made by COM with the author removed: B2 `=A1:A3`, C2 `=A1:A3*2`, D2 `=SUM(A1:A3)`, E2 `=LEN(A1:A3)`,
/// F2 `=OFFSET(A1,0,0,3,1)`, G2 `=A1+1`) show what Excel shows of them. Left out when the files are not there (they are made on a PC with Excel).
#[test]
fn t21_other_formats_show_the_same() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue345");
    for name in ["x.xls", "x.xlsb", "x.ods"] {
        let Ok(data) = std::fs::read(dir.join(name)) else { continue };
        let opened = if name.ends_with(".ods") { ibis_odf::open(data) } else { ibis_formats::open(data) }.unwrap_or_else(|e| panic!("{name}: {e}"));
        let shown: Vec<Option<String>> = ["B2", "C2", "D2", "E2", "F2", "G2"].iter().map(|c| formula_of(&opened, c)).collect();
        assert_eq!(shown, ["@A1:A3", "@A1:A3*2", "SUM(A1:A3)", "LEN(@A1:A3)", "@OFFSET(A1,0,0,3,1)", "A1+1"].map(|s| Some(s.to_string())), "{name}");
    }
}
