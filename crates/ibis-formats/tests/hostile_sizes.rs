// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #339: a hostile XLSX or DOCX (a row number, a height, a width, a margin or a font size of an absurd size) must be read without an overflow and without a huge
//! allocation: the rows and columns are those of Excel (1,048,576 by 16,384), a row is at most 409.5 pt high, a column 255 characters wide, a margin 49 inches, and a font size
//! at most 1638 pt. (The tests do not use a size that costs gigabytes before the fix: a few million rows show it as well.)

use ibis_doc_model::ShapeKind;
use ibis_formats::Kind;

/// The blank workbook with its first sheet's XML replaced by `sheet`.
fn workbook_with(sheet: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let mut package = ibis_ooxml::Package::open(blank).unwrap();
    let name = package.names().find(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).unwrap().to_string();
    package.set_bytes(&name, sheet.as_bytes().to_vec());
    package.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

fn sheet_of(data: &[u8]) -> std::sync::Arc<ibis_doc_model::Sheet> {
    let opened = ibis_formats::open(data.to_vec()).expect("the file is read");
    let slide = &opened.presentation.slides[0];
    let ShapeKind::Sheet(sheet) = &slide.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Sheet(_))).expect("a sheet").kind else { unreachable!() };
    sheet.clone()
}

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#;

#[test]
fn a_row_past_the_last_row_of_excel_makes_no_rows() {
    // 3,000,000 rows: more than Excel has, and little enough to run before the fix (it made a vector of that many rows).
    let sheet = format!(r#"{HEAD}<sheetData><row r="3000000"><c r="A3000000"><v>1</v></c></row><row r="1"><c r="A1"><v>2</v></c></row></sheetData></worksheet>"#);
    let sheet = sheet_of(&workbook_with(&sheet));
    assert!(sheet.rows.len() <= 1_048_576, "{} rows", sheet.rows.len());
}

#[test]
fn a_column_name_that_is_not_a_cell_and_one_that_overflows_are_left_out() {
    let sheet = format!(r#"{HEAD}<sheetData><row r="5"><c r="ZZZZZZZZZZ5"><v>1</v></c><c r="XFE5"><v>2</v></c><c r="B5"><v>3</v></c></row></sheetData></worksheet>"#);
    let sheet = sheet_of(&workbook_with(&sheet));
    assert!(sheet.columns.len() <= 16_384, "{} columns", sheet.columns.len());
}

#[test]
fn a_height_a_width_and_a_margin_of_1e300_are_limited() {
    let sheet = format!(
        r#"{HEAD}<sheetFormatPr defaultColWidth="1e300" defaultRowHeight="1e300"/><cols><col min="1" max="99999999999" width="1e300"/><col min="3" max="2" width="1e300"/></cols><sheetData><row r="1" ht="1e300" customHeight="1"><c r="A1"><v>1</v></c></row></sheetData><pageMargins left="1e300" right="1e300" top="1e300" bottom="1e300" header="1e300" footer="1e300"/></worksheet>"#
    );
    let sheet = sheet_of(&workbook_with(&sheet));
    let points = |emu: i64| emu as f64 / 12_700.0;
    assert!(sheet.rows.iter().all(|h| points(*h) <= 409.6), "a row is at most 409.5 pt high");
    // 255 characters of a digit (a few points each) and the padding: far under a thousand points.
    assert!(sheet.columns.iter().all(|w| points(*w) <= 255.0 * 12.0), "a column is at most 255 characters wide");
    let offsets_end = sheet.row_offsets().last().copied().unwrap_or(0);
    assert!(offsets_end >= 0, "the sum of the heights did not overflow");
}

#[test]
fn a_font_size_past_the_largest_is_limited() {
    let blank = ibis_formats::blank_file(Kind::Document).unwrap();
    let mut package = ibis_ooxml::Package::open(blank).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let at = xml.find("<w:body>").unwrap() + "<w:body>".len();
    let run = r#"<w:p><w:r><w:rPr><w:sz w:val="4294967295"/><w:szCs w:val="4294967295"/></w:rPr><w:t>big</w:t></w:r></w:p>"#;
    package.set_bytes("word/document.xml", format!("{}{run}{}", &xml[..at], &xml[at..]).into_bytes());
    let opened = ibis_formats::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).expect("the file is read");
    let flow = opened.presentation.flow.as_ref().expect("a document");
    let mut largest = 0u32;
    for block in &flow.body {
        if let ibis_doc_model::Block::Paragraph(p) = block {
            for run in &p.runs {
                largest = largest.max(run.style.size);
            }
        }
    }
    // The size is in hundredths of a point: 1638 pt is 163,800.
    assert!(largest <= 163_800, "the size is {largest} hundredths of a point");
}

/// K0192 H6-4: the size a legacy check box has of its own is held to the largest font size, as a run's is.
#[test]
fn a_check_box_past_the_largest_size_is_limited() {
    let blank = ibis_formats::blank_file(Kind::Document).unwrap();
    let mut package = ibis_ooxml::Package::open(blank).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let at = xml.find("<w:body>").unwrap() + "<w:body>".len();
    let field = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="c"/><w:enabled/><w:checkBox><w:size w:val="4294967295"/><w:default w:val="0"/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    package.set_bytes("word/document.xml", format!("{}{field}{}", &xml[..at], &xml[at..]).into_bytes());
    let opened = ibis_formats::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).expect("the file is read");
    let flow = opened.presentation.flow.as_ref().expect("a document");
    let sizes: Vec<Option<u32>> = flow
        .body
        .iter()
        .filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p) } else { None })
        .flat_map(|p| &p.runs)
        .filter_map(|r| match &r.kind {
            ibis_doc_model::FlowRunKind::FormField(f) => match &f.kind {
                ibis_doc_model::FormFieldKind::CheckBox { size, .. } => Some(*size),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [Some(3276)], "1638 pt in half points");
}

/// A table's grid is made as long as its cells' spans say: a span and the columns skipped at a row's ends are held to a number of columns (a `w:gridSpan` of 4,294,967,295 asked for 34 GB).
#[test]
fn a_span_and_skipped_columns_past_any_table_are_limited() {
    let blank = ibis_formats::blank_file(Kind::Document).unwrap();
    let mut package = ibis_ooxml::Package::open(blank).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let at = xml.find("<w:body>").unwrap() + "<w:body>".len();
    let cell = |pr: &str| format!("<w:tc><w:tcPr>{pr}</w:tcPr><w:p/></w:tc>");
    let table = format!(
        r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr>{}</w:tr><w:tr><w:trPr><w:gridBefore w:val="4294967295"/><w:gridAfter w:val="4294967295"/></w:trPr>{}</w:tr></w:tbl>"#,
        cell(r#"<w:gridSpan w:val="4294967295"/>"#),
        cell("")
    );
    package.set_bytes("word/document.xml", format!("{}{table}{}", &xml[..at], &xml[at..]).into_bytes());
    let opened = ibis_formats::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).expect("the file is read");
    let flow = opened.presentation.flow.as_ref().expect("a document");
    let most = ibis_doc_model::MAX_TABLE_COLUMNS;
    let table = flow.body.iter().find_map(|b| if let ibis_doc_model::Block::Table(t) = b { Some(t) } else { None }).expect("the table");
    assert!(table.columns.len() <= most as usize + 1, "{} columns", table.columns.len());
    assert!(table.rows.iter().all(|r| r.grid_before <= most && r.grid_after <= most && r.cells.iter().all(|c| c.span <= most)));
}
