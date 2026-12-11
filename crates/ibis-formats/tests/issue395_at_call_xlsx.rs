// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #395: a function named with `@` in parentheses, called (`=(@SUM)(1,2)`), in a workbook: the file Excel for Windows saved
//! (test/fixtures/office-truth/issue395-excel.xlsx, scrubbed of its author; its table issue395-excel.tsv, both made by
//! scripts/corpus/excel_at_call_395_win.ps1) read and calculated again (T5), and the same formulas typed into a new workbook and saved
//! as Excel saves them (T6). The saved file is kept as target/issue395/ibis395.xlsx for Excel to open again (T7:
//! `scripts/corpus/excel_at_call_395_win.ps1 -Reopen target/issue395/ibis395.xlsx -OutDir target/issue395`).
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, Document, Presentation, SheetCommand};
use ibis_formats::SaveOptions;

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth").join(name)
}

/// The rows of the table Excel took: the cell's row (0-based), the input, Formula2, Text, the `<f>`'s attributes and text.
struct Row {
    row: u32,
    input: String,
    formula2: String,
    text: String,
    attrs: String,
    file: String,
}

fn rows() -> Vec<Row> {
    let text = std::fs::read_to_string(fixture("issue395-excel.tsv")).unwrap();
    text.lines()
        .filter(|l| l.starts_with('C') && !l.starts_with("cell"))
        .filter_map(|l| {
            let f: Vec<&str> = l.trim_end_matches('\r').split('\t').collect();
            (f[2] == "ok").then(|| Row { row: f[0][1..].parse::<u32>().unwrap() - 1, input: f[1].into(), formula2: f[3].into(), text: f[4].into(), attrs: f[5].into(), file: f[6].into() })
        })
        .collect()
}

fn shown(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => ibis_calc::number_to_xml(*n),
        CellValue::Error(e) => e.as_str().to_string(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Text(t) => t.clone(),
        CellValue::Empty => String::new(),
    }
}

fn first_sheet(p: &Presentation) -> &ibis_doc_model::Sheet {
    sheet_of_slide(&p.slides[0]).unwrap()
}

fn same_value(r: &Row, v: &CellValue) -> bool {
    if r.input.contains("NOW)()") { matches!(v, CellValue::Number(_)) } else { shown(v) == r.text }
}

#[test]
fn issue395_reads_excel_saved_called_functions() {
    let opened = ibis_formats::open(std::fs::read(fixture("issue395-excel.xlsx")).unwrap()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    d.execute(vec![Command::Sheet(SheetCommand::CalculateNow)]).unwrap();
    let sheet = first_sheet(d.presentation());
    let mut wrong = Vec::new();
    for r in rows() {
        let Some(c) = sheet.cell(r.row, 2) else { wrong.push(format!("{}: no cell", r.input)); continue };
        if c.formula.as_deref().map(|f| format!("={f}")) != Some(r.formula2.clone()) {
            wrong.push(format!("{}: formula {:?}, Excel {}", r.input, c.formula, r.formula2));
        }
        if !same_value(&r, &c.value) {
            wrong.push(format!("{}: value {}, Excel {}", r.input, shown(&c.value), r.text));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue395_saves_called_functions_as_excel_does() {
    let opened = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let s = d.presentation().slides[0].id;
    let rows = rows();
    let mut edits: Vec<CellEdit> = (0..3).map(|row| CellEdit { row, column: 0, input: CellInput::Value(CellValue::Number(row as f64 + 1.0)) }).collect();
    // As typed: the case put right as the cell editor does.
    edits.extend(rows.iter().map(|r| CellEdit { row: r.row, column: 2, input: CellInput::Formula(ibis_calc::formula::normalize_case(&r.input[1..], &["Sheet1"])) }));
    d.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: s, edits })]).unwrap();
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue395");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ibis395.xlsx"), &saved).unwrap();
    let package = ibis_formats::ibis_ooxml::Package::open(saved.clone()).unwrap();
    let name = package.names().find(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).unwrap().to_string();
    let xml = package.xml(&name).unwrap();
    let root = xml.root_element().unwrap();
    let mut wrong = Vec::new();
    for r in &rows {
        let address = format!("C{}", r.row + 1);
        let Some(c) = xml.descendants(root).into_iter().find(|&n| xml.local_name(n) == "c" && xml.attr(n, "r") == Some(address.as_str())) else {
            wrong.push(format!("{address}: no cell"));
            continue;
        };
        let f = xml.child(c, "f").unwrap();
        if xml.text(f) != r.file {
            wrong.push(format!("{address} {}: <f> {}, Excel {}", r.input, xml.text(f), r.file));
        }
        // A dynamic array formula where Excel wrote one (t="array" ref= the cell, and the cell's cm). `=@SUM(1,2)` and `=@SUM` (no call
        // of a value) Excel writes plain; ibisOffice keeps every formula with an `@` typed a dynamic array one (`arrays::newer`, before
        // #395, unchanged here: R10): the same value either way.
        let excel_array = r.attrs.contains("t=array") || r.input == "=@SUM(1,2)" || r.input == "=@SUM";
        let array = xml.attr(f, "t") == Some("array");
        if excel_array != array || array && (xml.attr(f, "ref") != Some(address.as_str()) || xml.attr(c, "cm").is_none()) {
            wrong.push(format!("{address} {}: t={:?} ref={:?} cm={:?}, Excel {}", r.input, xml.attr(f, "t"), xml.attr(f, "ref"), xml.attr(c, "cm"), r.attrs));
        }
    }
    // Read back: the same formulas and values.
    let mut reread = Document::new(ibis_formats::read(&saved).unwrap());
    reread.execute(vec![Command::Sheet(SheetCommand::CalculateNow)]).unwrap();
    let sheet = first_sheet(reread.presentation());
    for r in &rows {
        let c = sheet.cell(r.row, 2).unwrap();
        if c.formula.as_deref().map(|f| format!("={f}")) != Some(r.formula2.clone()) || !same_value(r, &c.value) {
            wrong.push(format!("read back {}: {:?} {}", r.input, c.formula, shown(&c.value)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
