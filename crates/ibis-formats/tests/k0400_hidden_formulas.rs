// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0400: the values of the formulas on a hidden sheet, and of the charts on it, are saved as they are after a shown sheet's cells change: read directly, through a
//! name, a table and another hidden sheet (a program that reads the file, or Excel, which does not calculate a file it did not have to, saw the old ones).
use ibis_doc_model::sheet_command::{Axis, CellEdit, CellInput, SheetCommand};
use ibis_doc_model::{CellValue, Command, Document};
use ibis_ooxml::{Package, SaveOptions};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0400-hidden/");

/// The value written in the file for a cell, and the values the chart keeps.
fn kept(data: &[u8]) -> Vec<String> {
    let package = Package::open(data.to_vec()).unwrap();
    let xml = |part: &str| String::from_utf8(package.read(part).unwrap()).unwrap();
    let cell = |part: &str, r: &str| {
        let xml = xml(part);
        let c = &xml[xml.find(&format!("<c r=\"{r}\"")).unwrap_or_else(|| panic!("{r} of {part}"))..];
        let c = &c[..c.find("</c>").unwrap()];
        c.split("<v>").nth(1).and_then(|v| v.split('<').next()).unwrap_or("no value").to_string()
    };
    let chart = xml("xl/charts/chart1.xml");
    let values = &chart[chart.find("<c:numCache>").unwrap()..];
    let points: Vec<&str> = values.split("<c:v>").skip(1).filter_map(|v| v.split('<').next()).collect();
    let (one, two, three) = ("xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml", "xl/worksheets/sheet3.xml");
    vec![cell(one, "C1"), cell(one, "D1"), cell(two, "B1"), cell(two, "B2"), cell(two, "B3"), cell(three, "B1"), points.join(" ")]
}

#[test]
fn a_hidden_sheets_values_are_saved() {
    let sums = |n: u32| -> Vec<String> { vec![n.to_string(), (n * 2).to_string(), n.to_string(), n.to_string(), n.to_string(), (n * 2).to_string(), format!("{n} {n} {n}")] };
    let mut wrong = Vec::new();
    for file in ["hidden.xlsx", "very-hidden.xlsx"] {
        let data = std::fs::read(format!("{DIR}{file}")).unwrap();
        assert_eq!(kept(&data), sums(100), "the file as it is");
        type Edit = fn(ibis_doc_model::SlideId) -> SheetCommand;
        let edits: [(&str, Edit, u32); 4] = [
            ("a value typed", |sheet| SheetCommand::SetCells { sheet, edits: vec![CellEdit { row: 2, column: 1, input: CellInput::Value(CellValue::Number(99.0)) }] }, 179),
            ("a cell cleared", |sheet| SheetCommand::SetCells { sheet, edits: vec![CellEdit { row: 2, column: 1, input: CellInput::Clear }] }, 80),
            ("a row taken out", |sheet| SheetCommand::Delete { sheet, axis: Axis::Rows, at: 2, count: 1 }, 80),
            ("a row put in", |sheet| SheetCommand::Insert { sheet, axis: Axis::Rows, at: 2, count: 1 }, 100),
        ];
        for (name, edit, expected) in edits {
            let opened = ibis_formats::open(data.clone()).unwrap();
            let mut d = Document::new(opened.presentation.clone());
            let sheet = d.presentation().slides[0].id;
            d.execute(vec![Command::Sheet(edit(sheet))]).unwrap();
            let mut check = |step: &str, d: &Document, n: u32| match opened.source.save(d.presentation(), SaveOptions::default()) {
                Ok(saved) if kept(&saved) != sums(n) => wrong.push(format!("{file}, {name}, {step}: {:?} instead of {:?}", kept(&saved), sums(n))),
                Ok(saved) => {
                    if let Some(out) = std::env::var_os("K0400_OUT").map(std::path::PathBuf::from) {
                        std::fs::create_dir_all(&out).unwrap();
                        std::fs::write(out.join(format!("{name}-{step}-{file}")), saved).unwrap();
                    }
                }
                Err(e) => wrong.push(format!("{file}, {name}, {step}: refused: {e}")),
            };
            check("done", &d, expected);
            d.undo();
            check("undone", &d, 100);
            d.redo();
            check("done again", &d, expected);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
