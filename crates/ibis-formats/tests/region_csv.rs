// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0039 stage 3 (design `tasks/doc/design/K0039-region-measure.md`): a CSV file opened under a region. The fields are read by the region (a decimal comma, a date with the day first), and the
//! list separator of the region decides the delimiter where the file does not (`1,5;2,5`: as many commas as semicolons).

use ibis_calc::CellValue;
use ibis_calc::input::{Typed, parse_imported};
use ibis_calc::region::{Region, with_region};
use ibis_formats::csv::{detect_delimiter, parse_with_delimiter};

fn region(name: &str) -> Region {
    Region::named(name).unwrap()
}

fn number(field: &str) -> Option<f64> {
    match parse_imported(field, false) {
        Typed::Value(CellValue::Number(n), _) => Some(n),
        _ => None,
    }
}

#[test]
fn the_list_separator_of_the_region_breaks_a_tie_of_delimiters() {
    // 1 comma and 1 semicolon in a line: a decimal comma with a semicolon list (`1,5;2`), or the other way (`1;5,2`).
    let line = "1,5;2\n3,5;4\n";
    assert_eq!(with_region(region("de-DE"), || detect_delimiter(line)), ';');
    assert_eq!(with_region(region("en-US"), || detect_delimiter(line)), ',');
    assert_eq!(detect_delimiter(line), ',', "the legacy reading: the comma");
    // A clear majority decides whatever the region says.
    assert_eq!(with_region(region("en-US"), || detect_delimiter("a;b;c\n1;2;3\n")), ';');
    assert_eq!(with_region(region("de-DE"), || detect_delimiter("a,b,c\n1,2,3\n")), ',');
    assert_eq!(with_region(region("de-DE"), || detect_delimiter("a\tb\n1\t2\n")), '\t');
}

#[test]
fn the_fields_are_read_by_the_region() {
    let german = "Menge;Preis;Datum\n1.234,5;2,50;3.4.2026\n";
    let fields = |region_name: &str, text: &str| -> Vec<Vec<String>> { with_region(region(region_name), || parse_with_delimiter(text, detect_delimiter(text))) };
    let rows = fields("de-DE", german);
    assert_eq!(rows[1], ["1.234,5", "2,50", "3.4.2026"]);
    let read = |name: &str, field: &str| with_region(region(name), || number(field));
    assert_eq!(read("de-DE", "1.234,5"), Some(1234.5));
    assert_eq!(read("de-DE", "2,50"), Some(2.5));
    assert_eq!(read("en-US", "1.234,5"), None, "the same field is text by the American settings");
    assert_eq!(read("en-US", "1,234.5"), Some(1234.5));
    // A date: the day first by the German settings, the month first by the American.
    let date = |name: &str, field: &str| with_region(region(name), || number(field));
    assert_eq!(date("de-DE", "3.4.2026"), Some(ibis_calc::eval::convert::serial_from_date(2026, 4, 3, false) as f64));
    assert_eq!(date("en-US", "3/4/2026"), Some(ibis_calc::eval::convert::serial_from_date(2026, 3, 4, false) as f64));
    assert_eq!(date("en-GB", "3/4/2026"), Some(ibis_calc::eval::convert::serial_from_date(2026, 4, 3, false) as f64));
    assert_eq!(date("ja-JP", "3/4/2026"), None, "text where the year comes first");
}

#[test]
fn a_csv_opened_under_a_region_holds_its_numbers() {
    let text = "a;b\n1,5;2,5\n3.4.2026;x\n";
    let opened = with_region(region("de-DE"), || ibis_formats::open(text.as_bytes().to_vec())).unwrap();
    let sheet = opened.presentation.slides[0]
        .shapes
        .iter()
        .find_map(|shape| match &shape.kind {
            ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet.clone()),
            _ => None,
        })
        .expect("a sheet");
    assert_eq!(sheet.cell(1, 0).unwrap().value, CellValue::Number(1.5));
    assert_eq!(sheet.cell(1, 1).unwrap().value, CellValue::Number(2.5));
    assert_eq!(sheet.cell(2, 0).unwrap().value, CellValue::Number(ibis_calc::eval::convert::serial_from_date(2026, 4, 3, false) as f64));
    // The legacy reading reads the same file as text where the region's numbers are.
    let legacy = ibis_formats::open(text.as_bytes().to_vec()).unwrap();
    let sheet = legacy.presentation.slides[0].shapes.iter().find_map(|shape| match &shape.kind {
        ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet.clone()),
        _ => None,
    });
    assert!(matches!(sheet.unwrap().cell(1, 0).unwrap().value, CellValue::Text(_)));
}
