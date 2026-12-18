// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #189 (the reporter's box of `n7-xlsx.xlsx`: its left line +0.60 pt and its right one +0.42 pt from Excel's): a printed sheet's drawings are where Excel for Windows prints
//! them. Excel puts the cells 4 printer pixels inside the margin but not the drawings: a box's frame is on the top (left) edge of its cells' printed lines, not their middle. And a
//! chart anchored by two cells is printed over those cells, as a box or a picture is (it kept its own size). Five workbooks made by Excel (Normal fonts ＭＳ 明朝 10.5, Calibri 11,
//! 游ゴシック 11 and Arial 10, margins of 0.25 to 1.2 inch, at 100 %, 75 % and 63 %) and Excel 365's PDFs of them: `test/fixtures/office-truth/189-drawings-printed`.

use crate::export::{Format, Options, export};

const DIR: &str = "test/fixtures/office-truth/189-drawings-printed";
/// How far a box's line may be from Excel's (points): two printer pixels (0.24 pt) and a bit (Excel's lines are on its 600 dpi pixels; at 63 % its box is up to 0.23 pt off).
const BOX_TOLERANCE: f32 = 0.25;
/// A chart's frame (ibisOffice draws the border inside it, half the 0.75 pt line in, so the frame is the border moved out by `CHART_BORDER_IN`; Excel's border is on the frame).
const CHART_TOLERANCE: f32 = 0.35;
const CHART_BORDER_IN: f32 = 0.375;

/// The stroked rectangles of page 1 of `file`'s PDF, as ibisOffice prints it.
fn printed_rectangles(file: &str) -> Vec<[f32; 4]> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join(DIR).join(file)).expect("the workbook");
    let presentation = ibis_formats::read(&data).expect("a workbook");
    let out_dir = crate::test_support::private_dir("issue189_drawings");
    std::fs::create_dir_all(&out_dir).unwrap();
    let name = file.trim_end_matches(".xlsx").to_string();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.clone(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(file.into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let pdf = std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF written");
    // A4 portrait (the workbooks' paper).
    crate::export_print::export_print_tests::stroked_rectangles(&pdf, 841.92)
}

#[test]
fn issue189_drawings_print_where_excel_prints_them() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let table = std::fs::read_to_string(root.join(DIR).join("excel.tsv")).expect("Excel's table");
    let mut far = Vec::new();
    let mut checked = 0;
    for file in (0..5).map(|i| format!("drawings-{i}.xlsx")) {
        let ours = printed_rectangles(&file);
        for row in table.lines().filter(|l| l.starts_with(&file)) {
            let f: Vec<&str> = row.split('\t').collect();
            let (object, tolerance, out) = match f[1] {
                "box" => ("box", BOX_TOLERANCE, 0.0),
                // `twoCellAnchor editAs="absolute"`: over its cells too (it stayed at the rows it was read at, 0.7 pt low and 1.3 pt tall, where ibisOffice measures the rows again).
                "free box" => ("free box", BOX_TOLERANCE, 0.0),
                "chart" => ("chart", CHART_TOLERANCE, CHART_BORDER_IN),
                _ => continue,
            };
            let excel: Vec<f32> = f[2..6].iter().map(|v| v.parse().unwrap()).collect();
            // The rectangle of ours nearest Excel's: the box is the first stroked one, the chart's border the one of its size.
            let Some(r) = ours.iter().min_by(|a, b| {
                let d = |r: &[f32; 4]| (r[0] - excel[0]).abs() + (r[1] - excel[1]).abs() + (r[0] + r[2] - excel[2]).abs() + (r[1] + r[3] - excel[3]).abs();
                d(a).total_cmp(&d(b))
            }) else {
                far.push(format!("{file} {object}: no stroked rectangle"));
                continue;
            };
            let edges = [r[0] - out, r[1] - out, r[0] + r[2] + out, r[1] + r[3] + out];
            checked += 1;
            for (k, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
                if (edges[k] - excel[k]).abs() > tolerance {
                    far.push(format!("{file} {object} {side}: Excel {:.2}, ibisOffice {:.2} ({:+.2} pt; {})", excel[k], edges[k], edges[k] - excel[k], f[6]));
                }
            }
        }
    }
    assert_eq!(checked, 15, "two boxes and a chart in each of the five workbooks");
    assert!(far.is_empty(), "drawings printed away from Excel's:\n{}", far.join("\n"));
}
