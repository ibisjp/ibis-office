// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0259 T01, T07, T08:
//! - T01: Zoomed screen row pitch & cumulative row offsets across 5 row heights x 4+ zooms
//!        match Windows Excel 365 M1 visible captures (26/26 exact pixels).
//! - T07: Save->reload roundtrip preserves declared `defaultRowHeight="20.1" customHeight="1"`,
//!        `zoomScale="95"`, and untouched `twoCellAnchor` shapes.
//! - T08: Edge cases (row 0, hidden rows, editAs="oneCell"/"absolute", absoluteAnchor,
//!        mixed custom `<row ht="20.1">` + defaultRowHeight, 50%/200% zoom, empty sheet).
use std::path::Path;

use ibis_doc_model::sheet::screen_zoomed_step;
use ibis_doc_model::{
    CellEdit, CellInput, CellValue, Command, Document, EMU_PER_INCH, EMU_PER_POINT, EmuRect, ShapeKind, Sheet, SheetCommand, Slide,
};
use ibis_formats::{Kind, SaveOptions, open, read};

const SCREEN_PIXEL_EMU: f64 = EMU_PER_INCH as f64 / 96.0; // 9525.0 EMU

fn ensure_office_digit() {
    ibis_formats::font_digit::set_office_digit(|font, ppem| match (font, ppem) {
        ("游ゴシック" | "Yu Gothic", 16) => Some((Some(9), 2048.0, 1139.0)), // i18n-ok (Excel typeface name)
        _ => None,
    });
}

fn fixture_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0259-red-rect-margin.xlsx")
}

fn sheet_of(slide: &Slide) -> (&ibis_doc_model::Shape, &Sheet) {
    slide
        .shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::Sheet(sh) => Some((s, sh.as_ref())),
            _ => None,
        })
        .expect("sheet shape")
}

fn shape_by_name<'a>(slide: &'a Slide, name: &str) -> &'a ibis_doc_model::Shape {
    let id = slide
        .shape_names
        .iter()
        .find(|(_, n)| n.as_str() == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("shape named {name:?} not found; names={:?}", slide.shape_names));
    slide.shape(id).expect("shape by id")
}

fn make_single_sheet_xlsx(sheet_xml: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let mut pkg = ibis_ooxml::Package::open(blank).unwrap();
    pkg.set_bytes(
        "xl/styles.xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="1"><font><sz val="12"/><name val="游ゴシック"/><scheme val="minor"/></font></fonts>
  <fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
  <borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>
  <cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>"#
            .as_bytes()
            .to_vec(),
    );
    pkg.set_bytes("xl/worksheets/sheet1.xml", sheet_xml.as_bytes().to_vec());
    pkg.save(SaveOptions::default()).unwrap()
}

/// T01: 5 row heights (15.0 / 19.5 / 20.0 / 20.1 / 20.25 pt) x 4 zooms (95% / 100% / 125% / 150%)
/// plus 50% / 200% for 20.1 pt and individual `<row ht="20.1" customHeight="1">`.
/// Verified against M1 visible Windows Excel 365 captures (26/26 exact pixel match).
#[test]
fn k0259_zoomed_row_pitch_matches_excel_screen_rule() {
    ensure_office_digit();

    // (declared_pt, [(zoom_pct, expected_excel_screen_px)]) from M1 visible Excel 365 captures:
    let matrix: &[(f64, &[(u16, f64)])] = &[
        (15.00, &[(95, 19.0), (100, 20.0), (125, 25.0), (150, 30.0)]),
        (19.50, &[(95, 25.0), (100, 26.0), (125, 33.0), (150, 39.0)]),
        (20.00, &[(95, 25.0), (100, 26.0), (125, 33.0), (150, 39.0)]),
        (20.10, &[(50, 13.0), (95, 25.0), (100, 26.0), (125, 33.0), (150, 39.0), (200, 52.0)]),
        (20.25, &[(95, 26.0), (100, 27.0), (125, 34.0), (150, 41.0)]),
    ];

    for &(declared, zooms) in matrix {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetFormatPr defaultColWidth="11.5546875" defaultRowHeight="{declared}" customHeight="1"/>
  <sheetData><row r="52"><c r="A52" t="inlineStr"><is><t>End</t></is></c></row></sheetData>
</worksheet>"#
        );
        let pres = read(&make_single_sheet_xlsx(&xml)).unwrap();
        let (_, sheet) = sheet_of(&pres.slides[0]);

        for &(zoom_pct, expected_px) in zooms {
            let z = f64::from(zoom_pct) / 100.0;
            let step_emu = sheet.zoomed_default_row(z);
            let actual_px = step_emu as f64 * z / SCREEN_PIXEL_EMU;
            assert!(
                (actual_px - expected_px).abs() < 0.002,
                "T01 h={declared} zoom={zoom_pct}%: expected {expected_px} px, got {actual_px:.4} px (step={step_emu} EMU)"
            );
            let ys = sheet.zoomed_row_offsets(z);
            for row in 0..=50usize {
                let got_px = ys[row] as f64 * z / SCREEN_PIXEL_EMU;
                let want_px = row as f64 * expected_px;
                assert!(
                    (got_px - want_px).abs() < 0.02,
                    "T01 h={declared} zoom={zoom_pct}% row={row}: expected {want_px:.2} px, got {got_px:.4} px"
                );
            }
        }
    }

    // Column width quantization at 95%: 104 px @ 100% -> 99 px @ 95% (992,605 EMU; matches Excel a:xfrm to 1 EMU).
    let bytes = std::fs::read(fixture_path()).expect("read k0259-red-rect-margin.xlsx");
    let pres = read(&bytes).unwrap();
    let slide = &pres.slides[0];
    let (sheet_shape, sheet) = sheet_of(slide);
    let col_95_px = sheet.zoomed_default_column(0.95) as f64 * 0.95 / SCREEN_PIXEL_EMU;
    assert!((col_95_px - 99.0).abs() < 0.002, "T01 col @ 95% expected 99 px, got {col_95_px:.4}");

    // Verify Red8 and Red11 zoomed_shape_frame at 95% match Excel 95% a:xfrm to < 0.005 pt.
    let red8 = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, "Red8"), 0.95);
    let red11 = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, "Red11"), 0.95);
    assert!((red8.y - 2_076_011).abs() <= 20, "T01 Red8 @ 95% y={} vs Excel 2,076,011 EMU", red8.y);
    assert!((red8.x - 14_773_929).abs() <= 50, "T01 Red8 @ 95% x={} vs Excel 14,773,929 EMU", red8.x);
    assert!((red11.y - 2_975_741).abs() <= 20, "T01 Red11 @ 95% y={} vs Excel 2,975,741 EMU", red11.y);
    assert!((red11.x - 14_770_497).abs() <= 50, "T01 Red11 @ 95% x={} vs Excel 14,770,497 EMU", red11.x);
}

/// T07: Saving (unmodified and after an unrelated cell edit) preserves `defaultRowHeight="20.1" customHeight="1"`,
/// `zoomScale="95"`, red stroke color, roundRect `adj`, and shape anchors/frames on reload.
#[test]
fn k0259_save_roundtrip_preserves_20_1_and_zoom_95() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0259-red-rect-margin.xlsx");

    for edit_cell in [false, true] {
        let opened = open(bytes.clone()).unwrap();
        let slide0 = &opened.presentation.slides[0];
        let (sheet_shape0, sheet0) = sheet_of(slide0);
        let before_frames: Vec<(String, EmuRect, EmuRect)> = ["Red4", "Red8", "Red11", "Red21"]
            .into_iter()
            .map(|n| {
                let sh = shape_by_name(slide0, n);
                (n.to_string(), sh.frame, sheet0.zoomed_shape_frame(sheet_shape0.frame, slide0, sh, 0.95))
            })
            .collect();

        let slide_id = slide0.id;
        let mut doc = Document::new(opened.presentation);
        if edit_cell {
            doc.execute(vec![Command::Sheet(SheetCommand::SetCells {
                sheet: slide_id,
                edits: vec![CellEdit {
                    row: 1,
                    column: 0,
                    input: CellInput::Value(CellValue::Text("UntouchedCheck".into())),
                }],
            })])
            .unwrap();
        }
        let saved = opened.source.save(doc.presentation(), SaveOptions::default()).expect("save");

        let pkg = ibis_ooxml::Package::open(saved.clone()).unwrap();
        let sheet_xml = String::from_utf8(pkg.read("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let doc_xml = roxmltree::Document::parse(&sheet_xml).unwrap();
        let fmt = doc_xml
            .descendants()
            .find(|n| n.tag_name().name() == "sheetFormatPr")
            .expect("T07: sheetFormatPr preserved");
        let saved_ht: f64 = fmt.attribute("defaultRowHeight").expect("defaultRowHeight").parse().unwrap();
        assert!(
            (saved_ht - 20.1).abs() < 1e-6 && fmt.attribute("customHeight") == Some("1"),
            "T07(edit={edit_cell}): expected defaultRowHeight=20.1 customHeight=1, got {saved_ht} / {:?}",
            fmt.attribute("customHeight")
        );
        let sv = doc_xml
            .descendants()
            .find(|n| n.tag_name().name() == "sheetView")
            .expect("T07: sheetView preserved");
        assert_eq!(sv.attribute("zoomScale"), Some("95"), "T07(edit={edit_cell}): zoomScale=95 preserved");

        let draw_xml = String::from_utf8(pkg.read("xl/drawings/drawing1.xml").unwrap()).unwrap();
        assert!(draw_xml.contains(r#"val="FF0000""#), "T07: red stroke preserved");
        assert!(draw_xml.contains("val 16667"), "T07: roundRect adj preserved");

        let reloaded = read(&saved).unwrap();
        let r_slide = &reloaded.slides[0];
        let (r_sheet_shape, r_sheet) = sheet_of(r_slide);
        assert_eq!(r_sheet.zoom, Some(95), "T07: reloaded sheet.zoom == Some(95)");
        for (name, f100, f95) in &before_frames {
            let sh = shape_by_name(r_slide, name);
            assert_eq!(sh.frame, *f100, "T07(edit={edit_cell}) {name} 100% frame drift on reload");
            let r95 = r_sheet.zoomed_shape_frame(r_sheet_shape.frame, r_slide, sh, 0.95);
            assert_eq!(r95, *f95, "T07(edit={edit_cell}) {name} 95% zoomed frame drift on reload");
        }
    }
}

/// T08: Edge cases — row 0 anchor, hidden rows spanned by twoCellAnchor, editAs="oneCell"/"absolute",
/// absoluteAnchor, mixed custom `<row ht="20.1">` + defaultRowHeight, 50%/200% zoom, and empty sheet.
#[test]
fn k0259_edge_cases_hidden_rows_edit_as_and_extreme_zooms() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0259-red-rect-margin.xlsx");
    let pres = read(&bytes).unwrap();
    let slide = &pres.slides[1];
    let (sheet_shape, sheet) = sheet_of(slide);

    for zoom_pct in [50u16, 95, 100, 125, 150, 200] {
        let z = f64::from(zoom_pct) / 100.0;
        let step_row = screen_zoomed_step(247_650, z);
        let ys = sheet.zoomed_row_offsets(z);

        // (d) Mixed custom <row ht="20.1" customHeight="1"> (rows 0, 1, 9) and default rows match identically.
        assert_eq!(ys[1] - ys[0], step_row, "T08 z={zoom_pct}% row 0 custom ht=20.1");
        assert_eq!(ys[2] - ys[1], step_row, "T08 z={zoom_pct}% row 1 custom ht=20.1");
        assert_eq!(ys[3] - ys[2], step_row, "T08 z={zoom_pct}% row 2 defaultRowHeight=20.1");
        // (b) Hidden rows 5 & 6 (1-based r=6, r=7) must stay 0 height at every zoom.
        assert_eq!(ys[6] - ys[5], 0, "T08 z={zoom_pct}% hidden row 5 must stay 0");
        assert_eq!(ys[7] - ys[6], 0, "T08 z={zoom_pct}% hidden row 6 must stay 0");

        // (a) Row0Box starts at row 0 + 30_000 EMU and ends at row 1 + 20_000 EMU.
        let r0 = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, "Row0Box"), z);
        assert_eq!(r0.y, 30_000, "T08 z={zoom_pct}% Row0Box y");
        assert_eq!(r0.bottom(), step_row + 20_000, "T08 z={zoom_pct}% Row0Box bottom");

        // (b) HiddenSpanBox spans row 4..row 8 with 2 hidden rows (5,6) inside -> only 2 visible rows between!
        let hb = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, "HiddenSpanBox"), z);
        assert_eq!(hb.y, 4 * step_row + 50_000, "T08 z={zoom_pct}% HiddenSpanBox y");
        assert_eq!(hb.height, 2 * step_row, "T08 z={zoom_pct}% HiddenSpanBox height excludes 2 hidden rows");

        // (c) twoCellAnchor editAs="oneCell" and editAs="absolute" both follow the zoomed grid,
        // while absoluteAnchor ("AbsAnchor") stays completely fixed.
        for name in ["OneCellEditAs", "AbsoluteEditAs"] {
            let f = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, name), z);
            // 10 rows above minus 2 hidden rows = 8 visible rows
            assert_eq!(f.y, 8 * step_row, "T08 z={zoom_pct}% {name} y");
            assert_eq!(f.height, step_row, "T08 z={zoom_pct}% {name} height");
        }
        let abs = sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape_by_name(slide, "AbsAnchor"), z);
        assert_eq!(abs, EmuRect::new(1_270_000, 3_175_000, 1_524_000, 508_000), "T08 z={zoom_pct}% AbsAnchor fixed");
    }

    // (e) Empty sheet and degenerate zoom values never panic.
    let empty = Sheet::default();
    assert_eq!(empty.zoomed_row_offsets(0.5).len(), 1);
    assert_eq!(empty.zoomed_row_offsets(2.0).len(), 1);
    assert_eq!(empty.zoomed_row_offsets(0.0).len(), 1);
    assert_eq!(screen_zoomed_step(0, 0.95), 0);
    assert_eq!(screen_zoomed_step(EMU_PER_POINT * 20, f64::NAN), EMU_PER_POINT * 20);
}
