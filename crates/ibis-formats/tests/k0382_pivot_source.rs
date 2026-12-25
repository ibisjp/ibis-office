// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0382: the cells a pivot table takes its data from, and where the table is, follow the sheets' changes as in Excel (measured there:
//! each line of the table below), in the document and in the file.
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::SheetCommand;
use ibis_doc_model::sheet_command::Axis::{Columns, Rows};
use ibis_doc_model::{CellRange, Command, Document, Presentation, SlideId, cell_name};
use ibis_ooxml::{Package, SaveOptions};

/// "Data" with item, n in A1:B5, its pivot table on "Piv" at B4:C8, and "Other" (made by Excel).
const BOOK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0382-pivot/pivot.xlsx");

fn slide(p: &Presentation, name: &str) -> SlideId {
    p.slides.iter().find(|s| s.name.as_deref() == Some(name)).unwrap().id
}

/// The pivot table's source and place in the document.
fn now(p: &Presentation) -> String {
    let text = |r: CellRange| format!("{}:{}", cell_name(r.first_column, r.first_row), cell_name(r.last_column, r.last_row));
    let hidden = p.workbook.iter().flat_map(|w| &w.sheets).filter_map(|s| s.hidden.as_deref());
    let pivot = p.slides.iter().filter_map(|s| sheet_of_slide(s).map(|s| &**s)).chain(hidden).flat_map(|s| &s.pivots).next().unwrap().clone();
    format!("{} {} at {}", pivot.source.sheet.unwrap(), text(pivot.source.range.unwrap()), text(pivot.location))
}

/// The cache's and the table's definitions.
fn parts(data: &[u8]) -> (String, String) {
    let package = Package::open(data.to_vec()).unwrap();
    let read = |start: &str| {
        let part = package.names().find(|n| n.starts_with(start) && n.ends_with(".xml")).unwrap().to_string();
        String::from_utf8(package.read(&part).unwrap()).unwrap()
    };
    (read("xl/pivotCache/pivotCacheDefinition"), read("xl/pivotTables/pivotTable"))
}

#[test]
fn a_pivot_tables_source_and_place_follow_as_in_excel() {
    let data = std::fs::read(BOOK).unwrap();
    let cells = |r: (u32, u32), c: (u32, u32)| CellRange { first_row: r.0, first_column: c.0, last_row: r.1, last_column: c.1 };
    let insert = |sheet, axis, at, count| SheetCommand::Insert { sheet, axis, at, count };
    let delete = |sheet, axis, at, count| SheetCommand::Delete { sheet, axis, at, count };
    type Edit<'a> = &'a dyn Fn(SlideId, SlideId) -> SheetCommand;
    let table: [(&str, Edit, &str); 14] = [
        ("renamed", &|d, _| SheetCommand::RenameSheet { sheet: d, name: "it's new".into() }, "it's new A1:B5 at B4:C8"),
        ("rows put in above", &|d, _| insert(d, Rows, 0, 2), "Data A3:B7 at B4:C8"),
        ("a row put in between", &|d, _| insert(d, Rows, 2, 1), "Data A1:B6 at B4:C8"),
        ("a row taken out", &|d, _| delete(d, Rows, 2, 1), "Data A1:B4 at B4:C8"),
        ("the headings taken out", &|d, _| delete(d, Rows, 0, 1), "Data A1:B4 at B4:C8"),
        ("all rows taken out", &|d, _| delete(d, Rows, 0, 9), "Data A1:B5 at B4:C8"),
        ("a column put in on the left", &|d, _| insert(d, Columns, 0, 1), "Data B1:C5 at B4:C8"),
        ("a column put in between", &|d, _| insert(d, Columns, 1, 1), "Data A1:C5 at B4:C8"),
        ("a column taken out", &|d, _| delete(d, Columns, 0, 1), "Data A1:A5 at B4:C8"),
        ("the cells moved", &|d, _| SheetCommand::MoveCells { sheet: d, from: cells((0, 4), (0, 1)), row: 9, column: 5 }, "Data F10:G14 at B4:C8"),
        ("some cells moved", &|d, _| SheetCommand::MoveCells { sheet: d, from: cells((0, 4), (0, 0)), row: 9, column: 5 }, "Data A1:B5 at B4:C8"),
        ("rows put in above the table", &|_, p| insert(p, Rows, 0, 2), "Data A1:B5 at B6:C10"),
        ("a column put in on the table's left", &|_, p| insert(p, Columns, 0, 1), "Data A1:B5 at C4:D8"),
        ("the table moved", &|_, p| SheetCommand::MoveCells { sheet: p, from: cells((3, 7), (1, 2)), row: 0, column: 4 }, "Data A1:B5 at E1:F5"),
    ];
    let mut wrong = Vec::new();
    for hidden in [false, true] {
        for (name, edit, expected) in &table {
            let opened = ibis_formats::open(data.clone()).unwrap();
            let mut d = Document::new(opened.presentation.clone());
            let (from, on) = (slide(d.presentation(), "Data"), slide(d.presentation(), "Piv"));
            let command = edit(from, on);
            if hidden {
                // The pivot table's sheet hidden: it follows there too.
                if expected.contains("at B4:C8") {
                    let index = d.presentation().workbook.as_ref().unwrap().sheets.iter().position(|s| s.name == "Piv").unwrap();
                    let shape = d.ids().new_shape_id();
                    d.execute(vec![Command::Sheet(SheetCommand::HideSheet { sheet: on, index, hidden: true, shape })]).unwrap();
                } else {
                    continue;
                }
            }
            let line = format!("{name}{}", if hidden { ", its sheet hidden" } else { "" });
            let start = now(d.presentation());
            d.execute(vec![Command::Sheet(command)]).unwrap_or_else(|e| panic!("{line}: {e:?}"));
            let mut check = |step: &str, d: &Document, expected: &str| {
                if now(d.presentation()) != expected {
                    wrong.push(format!("{line}, {step}: {} instead of {expected}", now(d.presentation())));
                }
                match opened.source.save(d.presentation(), SaveOptions::default()) {
                    Ok(saved) => {
                        let again = now(&ibis_formats::read(&saved).unwrap());
                        if again != expected {
                            wrong.push(format!("{line}, {step}: saved {again} instead of {expected}"));
                        }
                        // Nothing else of the cache changes (its records, its fields).
                        let without = |xml: &str| {
                            let (a, b) = (xml.find("<worksheetSource").unwrap(), xml.find("</cacheSource>").unwrap());
                            format!("{}{}", &xml[..a], &xml[b..])
                        };
                        if !line.starts_with("the table moved") && without(&parts(&data).0) != without(&parts(&saved).0) {
                            wrong.push(format!("{line}, {step}: the cache changed"));
                        }
                    }
                    Err(e) => wrong.push(format!("{line}, {step}: refused: {e}")),
                }
            };
            check("done", &d, expected);
            d.undo();
            check("undone", &d, &start);
            d.redo();
            check("done again", &d, expected);
            if let Some(out) = std::env::var_os("K0382_OUT").map(std::path::PathBuf::from).filter(|_| !hidden) {
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(out.join(format!("{name}.xlsx")), opened.source.save(d.presentation(), SaveOptions::default()).unwrap()).unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Its sheet's rows all taken out: the table goes with them, and the file opens.
#[test]
fn a_pivot_table_goes_with_all_its_rows() {
    let opened = ibis_formats::open(std::fs::read(BOOK).unwrap()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let sheet = slide(d.presentation(), "Piv");
    d.execute(vec![Command::Sheet(SheetCommand::Delete { sheet, axis: Rows, at: 0, count: 20 })]).unwrap();
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
    let again = ibis_formats::read(&saved).unwrap();
    assert!(again.slides.iter().filter_map(sheet_of_slide).all(|s| s.pivots.is_empty()));
    assert!(!Package::open(saved).unwrap().names().any(|n| n.starts_with("xl/pivotTables/pivotTable")));
}

#[test]
fn a_pivot_charts_table_is_named_with_its_sheet() {
    use ibis_doc_model::pivot::renamed_pivot_source;
    for (was, now) in [
        ("[Book1.xlsx]Data!PT", Some("[Book1.xlsx]it's new!PT")),
        ("Data!PT", Some("it's new!PT")),
        ("'[Book 1.xlsx]Data'!PT", Some("'[Book 1.xlsx]it''s new'!PT")),
        ("[Book1.xlsx]Data2!PT", None),
        ("PT", None),
    ] {
        assert_eq!(renamed_pivot_source(was, "Data", "it's new").as_deref(), now);
    }
}
