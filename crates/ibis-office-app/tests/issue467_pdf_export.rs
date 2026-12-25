// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #467 (`tasks/doc/test-design/issue-467.md`), T14:
//! Exporting a workbook to PDF (`ibisOffice --export pdf`) under a regional setting
//! (`de-DE`, `fr-FR`) must emit both cell numbers (`#,##0.00`) and chart value-axis
//! tick labels using that region's decimal and thousands separators.

use std::path::PathBuf;
use std::process::Command;

use ibis_doc_model::{
    CellEdit, CellInput, CellRange, CellValue, Command as DocCommand, Document, EmuRect,
    SheetCommand, StyleChange,
};
use ibis_formats::{Kind, NewChartKind, SaveOptions, SeriesRefs};
use ibis_office_pdf::ibis_pdf::{
    PdfContainer, interpret::interpret_page_scene, scene::collect_pages,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-issue467-pdf")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_workbook_with_cell_and_chart() -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).expect("blank xlsx");
    let opened = ibis_formats::open(blank).expect("open blank xlsx");
    let mut doc = Document::new(opened.presentation.clone());
    let sheet = doc.presentation().slides[0].id;
    let sheet_name = doc.presentation().slides[0]
        .name
        .clone()
        .unwrap_or_else(|| "Sheet1".into());

    // A1: 1234.5 formatted #,##0.00 -> de-DE "1.234,50"
    // B1..B2: 1.5, 2.25 plotted on a column chart -> de-DE Y-axis ticks include "0,5" / "1,5" / "2,5"
    let edits = vec![
        CellEdit { row: 0, column: 0, input: CellInput::Value(CellValue::Number(1234.5)) },
        CellEdit { row: 0, column: 1, input: CellInput::Value(CellValue::Number(1.5)) },
        CellEdit { row: 1, column: 1, input: CellInput::Value(CellValue::Number(2.25)) },
    ];
    doc.execute(vec![DocCommand::Sheet(SheetCommand::SetCells { sheet, edits })])
        .expect("set cells");
    doc.execute(vec![DocCommand::Sheet(SheetCommand::SetFormat {
        sheet,
        ranges: vec![CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 }],
        change: StyleChange::NumberFormat("#,##0.00".into()),
    })])
    .expect("set A1 format");

    let values_ref = ibis_formats::format_ref(
        &ibis_formats::quote_sheet(&sheet_name),
        CellRange { first_row: 0, first_column: 1, last_row: 1, last_column: 1 },
    );
    let chart_id = doc.ids().new_shape_id();
    let frame = EmuRect::new(2_000_000, 1_000_000, 4_500_000, 3_000_000);
    let chart_shape = opened
        .source
        .new_sheet_chart(
            doc.presentation(),
            sheet,
            chart_id,
            frame,
            NewChartKind::ClusteredColumn,
            vec![SeriesRefs {
                name: None,
                categories: None,
                values: Some(values_ref),
                sizes: None,
            }],
        )
        .expect("create sheet chart");
    let insert_at = doc.presentation().slides[0].shapes.len();
    doc.execute(vec![DocCommand::InsertShape {
        slide: sheet,
        shapes: vec![(insert_at, chart_shape)],
    }])
    .expect("insert chart shape");

    opened
        .source
        .save(doc.presentation(), SaveOptions::default())
        .expect("save xlsx")
}

fn export_pdf_in_region(xlsx_bytes: &[u8], region: &str, tag: &str) -> String {
    let dir = temp_dir(tag);
    let settings_dir = dir.join("settings");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&settings_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::write(settings_dir.join("settings.txt"), format!("app.region.name={region}\n"))
        .expect("write settings.txt");
    let xlsx_path = dir.join("sample.xlsx");
    std::fs::write(&xlsx_path, xlsx_bytes).expect("write sample.xlsx");

    let exe = env!("CARGO_BIN_EXE_ibisOffice");
    let output = Command::new(exe)
        .env("IBIS_SETTINGS_DIR", &settings_dir)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&out_dir)
        .arg(&xlsx_path)
        .output()
        .expect("run ibisOffice --export pdf");
    assert!(
        output.status.success(),
        "ibisOffice --export pdf failed ({region}): stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let pdf_path = out_dir.join("sample.pdf");
    let pdf_bytes = std::fs::read(&pdf_path).expect("read exported pdf");
    let mut container = PdfContainer::from_bytes(pdf_bytes).expect("parse pdf");
    let page_count = collect_pages(&mut container).expect("collect pdf pages").len();
    assert!(page_count >= 1, "exported PDF must have at least 1 page");
    let mut all_text = String::new();
    for page_idx in 0..page_count {
        let scene = interpret_page_scene(&mut container, page_idx).expect("interpret page");
        for ch in &scene.text_index.chars {
            all_text.push(ch.ch);
        }
        all_text.push('\n');
    }
    let _ = std::fs::remove_dir_all(&dir);
    all_text
}

#[test]
fn issue467_t14_pdf_export_uses_regional_separators() {
    let xlsx = build_workbook_with_cell_and_chart();

    // de-DE: decimal ',', thousands '.'
    let de_text = export_pdf_in_region(&xlsx, "de-DE", "de-de");
    assert!(
        de_text.contains("1.234,50"),
        "T14 (de-DE): expected cell text '1.234,50' in PDF text, got: {de_text:?}"
    );
    assert!(
        !de_text.contains("1,234.50"),
        "T14 (de-DE): US-formatted '1,234.50' leaked into PDF text: {de_text:?}"
    );
    assert!(
        de_text.contains("0,5") || de_text.contains("1,5") || de_text.contains("2,5"),
        "T14 (de-DE): expected comma-decimal chart axis tick in PDF text, got: {de_text:?}"
    );

    // en-US: decimal '.', thousands ',' (control check on the exact same saved workbook)
    let us_text = export_pdf_in_region(&xlsx, "en-US", "en-us");
    assert!(
        us_text.contains("1,234.50"),
        "T14 (en-US): expected cell text '1,234.50' in PDF text, got: {us_text:?}"
    );
    assert!(
        us_text.contains("0.5") || us_text.contains("1.5") || us_text.contains("2.5"),
        "T14 (en-US): expected dot-decimal chart axis tick in PDF text, got: {us_text:?}"
    );
}
