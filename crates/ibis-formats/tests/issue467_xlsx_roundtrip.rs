// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #467 (`tasks/doc/test-design/issue-467.md`), T12:
//! Saving a workbook under a non-US region (`de-DE`, `pl-PL`) MUST keep the saved
//! OOXML parts (`<v>`, `<f>`, `<numFmt formatCode>`) strictly in ECMA-376 invariant
//! dot-decimal / comma-grouping form, while reopening the exact same bytes displays
//! numbers using whichever region is active at open time.

use ibis_calc::input::DateOrder;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{
    CellEdit, CellInput, CellRange, CellValue, Command, Document, Presentation, SheetCommand,
    StyleChange,
};
use ibis_formats::{Kind, SaveOptions};
use ibis_ooxml::Package;

fn polish_region() -> Region {
    Region::from_settings("pl-PL", ',', '\u{00A0}', "3;0", ';', DateOrder::Dmy, '.', "zł")
}

fn first_sheet_cell(p: &Presentation, row: u32, col: u32) -> ibis_doc_model::SheetCell {
    sheet_of_slide(&p.slides[0])
        .expect("first slide is a worksheet")
        .cell(row, col)
        .cloned()
        .unwrap_or_else(|| panic!("cell ({row},{col}) missing"))
}

#[test]
fn issue467_t12_saved_xlsx_xml_unchanged_across_regions() {
    for (label, save_region, expected_a1, expected_a3) in [
        ("de-DE", Region::named("de-DE").unwrap(), "1.234,50", "1.236,75"),
        ("pl-PL", polish_region(), "1\u{00A0}234,50", "1\u{00A0}236,75"),
    ] {
        let saved = with_region(save_region.clone(), || {
            let blank = ibis_formats::blank_file(Kind::Workbook).expect("blank workbook");
            let opened = ibis_formats::open(blank).expect("open blank workbook");
            let mut doc = Document::new(opened.presentation.clone());
            let sheet = doc.presentation().slides[0].id;
            let edits = vec![
                CellEdit { row: 0, column: 0, input: CellInput::Value(CellValue::Number(1234.5)) },
                CellEdit { row: 1, column: 0, input: CellInput::Value(CellValue::Number(2.25)) },
                CellEdit { row: 2, column: 0, input: CellInput::Formula("SUM(A1:A2)".into()) },
                CellEdit { row: 0, column: 1, input: CellInput::Value(CellValue::Number(1234.5)) },
            ];
            doc.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).unwrap();
            let range_a = CellRange { first_row: 0, first_column: 0, last_row: 2, last_column: 0 };
            let range_b = CellRange { first_row: 0, first_column: 1, last_row: 0, last_column: 1 };
            doc.execute(vec![
                Command::Sheet(SheetCommand::SetFormat {
                    sheet,
                    ranges: vec![range_a],
                    change: StyleChange::NumberFormat("#,##0.00".into()),
                }),
                Command::Sheet(SheetCommand::SetFormat {
                    sheet,
                    ranges: vec![range_b],
                    change: StyleChange::NumberFormat("#,##0.00\" EUR\"".into()),
                }),
            ])
            .unwrap();

            assert_eq!(first_sheet_cell(doc.presentation(), 0, 0).text, expected_a1, "{label}: A1 before save");
            assert_eq!(first_sheet_cell(doc.presentation(), 2, 0).text, expected_a3, "{label}: A3 SUM before save");
            assert_eq!(first_sheet_cell(doc.presentation(), 0, 1).text, format!("{expected_a1} EUR"), "{label}: B1 custom format before save");

            opened.source.save(doc.presentation(), SaveOptions::default()).expect("save xlsx")
        });

        // Inspect raw XML inside the saved ZIP: <v>, <f>, and formatCode MUST remain ECMA-376 invariant.
        let pkg = Package::open(saved.clone()).expect("open saved zip");
        let sheet_xml = pkg.xml("xl/worksheets/sheet1.xml").expect("sheet1.xml");
        let root = sheet_xml.root_element().expect("sheet1 root");
        let cell_node = |addr: &str| {
            sheet_xml
                .descendants(root)
                .into_iter()
                .find(|&n| sheet_xml.local_name(n) == "c" && sheet_xml.attr(n, "r") == Some(addr))
                .unwrap_or_else(|| panic!("{label}: cell {addr} missing in sheet1.xml"))
        };

        let a1 = cell_node("A1");
        let a1_v = sheet_xml.text(sheet_xml.child(a1, "v").expect("A1 <v>"));
        assert_eq!(a1_v, "1234.5", "{label}: A1 <v> must keep dot decimal");
        assert!(!a1_v.contains(','), "{label}: A1 <v> must not contain comma");

        let a2 = cell_node("A2");
        let a2_v = sheet_xml.text(sheet_xml.child(a2, "v").expect("A2 <v>"));
        assert_eq!(a2_v, "2.25", "{label}: A2 <v> must keep dot decimal");

        let a3 = cell_node("A3");
        let a3_f = sheet_xml.text(sheet_xml.child(a3, "f").expect("A3 <f>"));
        let a3_v = sheet_xml.text(sheet_xml.child(a3, "v").expect("A3 <v>"));
        assert_eq!(a3_f, "SUM(A1:A2)", "{label}: A3 <f> formula must remain invariant");
        assert_eq!(a3_v, "1236.75", "{label}: A3 cached <v> must keep dot decimal");

        let styles_raw = String::from_utf8(pkg.read("xl/styles.xml").expect("styles.xml")).unwrap();
        assert!(
            styles_raw.contains("numFmtId=\"4\""),
            "{label}: styles.xml must keep ECMA-376 builtin numFmtId=\"4\" for #,##0.00, got:\n{styles_raw}"
        );
        assert!(
            styles_raw.contains("formatCode=\"#,##0.00&quot; EUR&quot;\""),
            "{label}: styles.xml must keep ECMA-376 custom formatCode unchanged, got:\n{styles_raw}"
        );

        // Reopen the exact same bytes under different regions: display adapts without modifying the file.
        with_region(Region::named("en-US").unwrap(), || {
            let p = ibis_formats::read(&saved).expect("reopen en-US");
            assert_eq!(first_sheet_cell(&p, 0, 0).text, "1,234.50", "{label} -> en-US A1");
            assert_eq!(first_sheet_cell(&p, 2, 0).text, "1,236.75", "{label} -> en-US A3");
            assert_eq!(first_sheet_cell(&p, 0, 1).text, "1,234.50 EUR", "{label} -> en-US B1");
        });
        with_region(Region::named("de-DE").unwrap(), || {
            let p = ibis_formats::read(&saved).expect("reopen de-DE");
            assert_eq!(first_sheet_cell(&p, 0, 0).text, "1.234,50", "{label} -> de-DE A1");
            assert_eq!(first_sheet_cell(&p, 2, 0).text, "1.236,75", "{label} -> de-DE A3");
            assert_eq!(first_sheet_cell(&p, 0, 1).text, "1.234,50 EUR", "{label} -> de-DE B1");
        });
        with_region(polish_region(), || {
            let p = ibis_formats::read(&saved).expect("reopen pl-PL");
            assert_eq!(first_sheet_cell(&p, 0, 0).text, "1\u{00A0}234,50", "{label} -> pl-PL A1");
            assert_eq!(first_sheet_cell(&p, 2, 0).text, "1\u{00A0}236,75", "{label} -> pl-PL A3");
            assert_eq!(first_sheet_cell(&p, 0, 1).text, "1\u{00A0}234,50 EUR", "{label} -> pl-PL B1");
        });
    }
}
