// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A value axis with `c:numFmt sourceLinked="1"` shows the number format of the cells its series plots (#208 b), decided in one place
//! (`ibis_doc_model::chart_refresh::link_axis_formats`) for loading and for cell edits; saving keeps `sourceLinked` and `formatCode`.
use ibis_doc_model::{AxisKind, Chart, CellEdit, CellInput, CellValue, Command, Document, Presentation, ShapeKind, SheetCommand};
use ibis_ooxml::{Package, SaveOptions};

fn chart(p: &Presentation) -> &Chart {
    p.slides.iter().flat_map(|s| &s.shapes).find_map(|s| match &s.kind { ShapeKind::Chart(c) => Some(c), _ => None }).unwrap()
}

/// xlsx-sales with the value cells (style 12, `#,##0`) set to `0.0`; the chart (sourceLinked, cache `#,##0`) is as the file has it.
fn sales_with_cells_in_one_decimal() -> Vec<u8> {
    sales_with_cells_in_one_decimal_linked(true)
}

/// The same, with the value axis's `sourceLinked` as given (`false`: the axis keeps its own `formatCode`).
fn sales_with_cells_in_one_decimal_linked(linked: bool) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let mut package = Package::open(std::fs::read(root.join("xlsx-sales.xlsx")).unwrap()).unwrap();
    let styles = String::from_utf8(package.read("xl/styles.xml").unwrap()).unwrap();
    let styles = styles.replacen("<numFmts count=\"3\">", "<numFmts count=\"4\"><numFmt numFmtId=\"190\" formatCode=\"0.0\"/>", 1);
    let start = styles.find("<cellXfs").unwrap();
    // The 13th `<xf ` after `<cellXfs` is style 12.
    let xf12 = styles[start..].match_indices("<xf ").nth(12).unwrap().0 + start;
    let end = xf12 + styles[xf12..].find('>').unwrap();
    let tag = styles[xf12..end].replacen("numFmtId=\"3\"", "numFmtId=\"190\"", 1);
    let styles = format!("{}{}{}", &styles[..xf12], tag, &styles[end..]);
    package.set_bytes("xl/styles.xml", styles.into_bytes());
    if !linked {
        let chart = String::from_utf8(package.read("xl/charts/chart1.xml").unwrap()).unwrap();
        let unlinked = chart.replacen("<c:numFmt formatCode=\"#,##0\" sourceLinked=\"1\"/>", "<c:numFmt formatCode=\"#,##0\" sourceLinked=\"0\"/>", 1);
        assert_ne!(chart, unlinked);
        package.set_bytes("xl/charts/chart1.xml", unlinked.into_bytes());
    }
    package.save(SaveOptions::default()).unwrap()
}

#[test]
fn the_value_axis_takes_the_format_of_the_cells_it_plots() {
    let data = sales_with_cells_in_one_decimal();
    let opened = ibis_formats::open(data).unwrap();
    let c = chart(&opened.presentation);
    let value = c.axes.iter().find(|a| a.kind == AxisKind::Value).unwrap();
    assert!(value.source_linked);
    assert_eq!(value.format, "0.0");
}

#[test]
fn a_linked_axis_whose_cells_and_file_agree_keeps_that_format() {
    let opened = ibis_formats::open(std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-sales.xlsx")).unwrap()).unwrap();
    let c = chart(&opened.presentation);
    let value = c.axes.iter().find(|a| a.kind == AxisKind::Value).unwrap();
    // Cells and file agree here (`#,##0`), so the linked axis shows it either way.
    assert!(value.source_linked);
    assert_eq!(value.format, "#,##0");
}

#[test]
fn a_cell_edit_and_saving_keep_source_linked_and_formatcode_in_the_file() {
    let data = sales_with_cells_in_one_decimal();
    let opened = ibis_formats::open(data.clone()).unwrap();
    let part = "xl/charts/chart1.xml";
    let original = Package::open(data.clone()).unwrap().read(part).unwrap();
    let mut doc = Document::new(opened.presentation.clone());
    let slide = doc.presentation().slides.iter().find(|s| s.shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Chart(_)))).unwrap().id;
    doc.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits: vec![CellEdit { row: 40, column: 20, input: CellInput::Value(CellValue::Number(42.0)) }] })]).unwrap();
    assert_eq!(chart(doc.presentation()).axes.iter().find(|a| a.kind == AxisKind::Value).unwrap().format, "0.0");
    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();
    let xml = String::from_utf8(Package::open(saved.clone()).unwrap().read(part).unwrap()).unwrap();
    assert_eq!(xml.as_bytes(), original.as_slice());
    assert!(xml.contains("<c:numFmt formatCode=\"#,##0\" sourceLinked=\"1\"/>"));
    let again = ibis_formats::read(&saved).unwrap();
    let value = chart(&again).axes.iter().find(|a| a.kind == AxisKind::Value).unwrap().clone();
    assert!(value.source_linked);
    assert_eq!(value.format, "0.0");
}

#[test]
fn an_axis_that_is_not_linked_keeps_its_formatcode_whatever_the_cells_show() {
    let opened = ibis_formats::open(sales_with_cells_in_one_decimal_linked(false)).unwrap();
    let value = chart(&opened.presentation).axes.iter().find(|a| a.kind == AxisKind::Value).unwrap().clone();
    assert!(!value.source_linked);
    assert_eq!(value.format, "#,##0");
    // A cell edit does not link it either.
    let mut doc = Document::new(opened.presentation.clone());
    let slide = doc.presentation().slides.iter().find(|s| s.shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Chart(_)))).unwrap().id;
    doc.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits: vec![CellEdit { row: 40, column: 20, input: CellInput::Value(CellValue::Number(42.0)) }] })]).unwrap();
    assert_eq!(chart(doc.presentation()).axes.iter().find(|a| a.kind == AxisKind::Value).unwrap().format, "#,##0");
}
