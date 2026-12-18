// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 4 unit tests (D5 / D8 / T39 / T41):
//! - T39 (D8): Shared WCAG 2.1 AA contrast fixing (`fix_contrast_rgb`, `fix_contrast_theme_ref`,
//!   `fix_contrast_flow_theme`, `fix_contrast_sheet_theme`) preserves theme color linkage and meets
//!   4.5:1 (normal text) / 3.0:1 (large text & non-text borders); XLSX cell border & PPTX table
//!   text/border low-contrast detection.
//! - T41 (D5): Markdown -> DOCX tables do NOT emit `<w:cantSplit/>` by default (tall rows split
//!   across pages cleanly matching Word), while `<w:tblHeader/>` stays on row 0.

use ibis_doc_model::flow::FlowThemeColor;
use ibis_doc_model::sheet::{Border, BorderLine, CellKind, CellStyle, CellValue, SheetCell, ThemeColor as SheetThemeColor};
use ibis_doc_model::theme_color::{ThemeRef, ThemeSlot};
use ibis_doc_model::{
    Block, CellBorders, Color, EmuRect, Fill, Presentation, Rgb, Shape, ShapeId, ShapeKind, Slide,
    SlideId, Stroke, Table, TableCell, TableRow, TableStyleOptions, TextBody, TextStyle,
};
use ibis_formats::accessibility::{
    AccessibilityRuleId, REQUIRED_NON_TEXT_CONTRAST, check_pptx_accessibility,
    check_xlsx_accessibility, contrast_ratio, fix_contrast_flow_theme, fix_contrast_rgb,
    fix_contrast_sheet_theme, fix_contrast_theme_ref,
};
use ibis_ooxml::Package;

fn standard_office_theme() -> Vec<(String, Rgb)> {
    vec![
        ("dk1".into(), Rgb(0x000000)),
        ("lt1".into(), Rgb(0xFFFFFF)),
        ("dk2".into(), Rgb(0x44546A)),
        ("lt2".into(), Rgb(0xE7E6E6)),
        ("accent1".into(), Rgb(0x4472C4)),
        ("accent2".into(), Rgb(0xED7D31)),
        ("accent3".into(), Rgb(0xA5A5A5)),
        ("accent4".into(), Rgb(0xFFC000)),
        ("accent5".into(), Rgb(0x5B9BD5)),
        ("accent6".into(), Rgb(0x70AD47)),
    ]
}

#[test]
fn issue417_t39_contrast_fix_helpers_and_theme_preservation() {
    let theme = standard_office_theme();

    // 1. fix_contrast_rgb across light, dark, and colored backgrounds
    let cases = [
        (Rgb(0xAAAAAA), Rgb::WHITE, 4.5),
        (Rgb(0x777777), Rgb::WHITE, 4.5),
        (Rgb(0x555555), Rgb(0x111111), 4.5),
        (Rgb(0x336699), Rgb(0x1E3A5F), 4.5),
        (Rgb(0xCCCCCC), Rgb::WHITE, REQUIRED_NON_TEXT_CONTRAST),
        (Rgb(0xFFEEAA), Rgb(0xFFF8E0), REQUIRED_NON_TEXT_CONTRAST),
    ];
    for (fg, bg, req) in cases {
        assert!(contrast_ratio(fg, bg) < req, "precondition low contrast for {fg:?} on {bg:?}");
        let fixed = fix_contrast_rgb(fg, bg, req);
        assert!(
            contrast_ratio(fixed, bg) >= req,
            "T39: fixed {fixed:?} on {bg:?} must meet {req}:1 (got {:.2}:1)",
            contrast_ratio(fixed, bg)
        );
    }
    // Already compliant color stays unchanged
    assert_eq!(fix_contrast_rgb(Rgb(0x112233), Rgb::WHITE, 4.5), Rgb(0x112233));

    // 2. DrawingML ThemeRef preserves its theme slot
    let light_accent = ThemeRef::with_brightness(ThemeSlot::Accent4, 0.4).unwrap();
    let (rgb_tr, fixed_tr) =
        fix_contrast_theme_ref(light_accent, Rgb::WHITE, 4.5, &theme).expect("fixed theme ref");
    assert_eq!(fixed_tr.name, ThemeSlot::Accent4, "T39: must preserve Accent4 ThemeSlot");
    assert!(
        contrast_ratio(rgb_tr, Rgb::WHITE) >= 4.5,
        "T39: fixed ThemeRef contrast {:.2}:1 >= 4.5:1",
        contrast_ratio(rgb_tr, Rgb::WHITE)
    );

    // 3. WordprocessingML FlowThemeColor preserves its theme slot name
    let light_flow = FlowThemeColor::new("accent4", Some("60"), None::<String>);
    let (rgb_ftc, fixed_ftc) =
        fix_contrast_flow_theme(&light_flow, Rgb::WHITE, 4.5, &theme).expect("fixed flow theme");
    assert_eq!(fixed_ftc.name, "accent4", "T39: must preserve accent4 FlowThemeColor");
    assert!(
        contrast_ratio(rgb_ftc, Rgb::WHITE) >= 4.5,
        "T39: fixed FlowThemeColor contrast {:.2}:1 >= 4.5:1",
        contrast_ratio(rgb_ftc, Rgb::WHITE)
    );

    // 4. SpreadsheetML SheetThemeColor preserves its theme index
    let light_sheet = SheetThemeColor { index: 7, tint: 400_000 }; // accent4 lightened +40%
    let (rgb_stc, fixed_stc) =
        fix_contrast_sheet_theme(light_sheet, Rgb::WHITE, 4.5, &theme).expect("fixed sheet theme");
    assert_eq!(fixed_stc.index, 7, "T39: must preserve SheetThemeColor index");
    assert!(
        contrast_ratio(rgb_stc, Rgb::WHITE) >= 4.5,
        "T39: fixed SheetThemeColor contrast {:.2}:1 >= 4.5:1",
        contrast_ratio(rgb_stc, Rgb::WHITE)
    );

    // 5. XLSX explicit low-contrast cell border triggers InsufficientNonTextContrast
    let blank_xlsx = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    let mut opened_x = ibis_formats::save::open(blank_xlsx).unwrap();
    {
        let slide = opened_x.presentation.slides.first_mut().unwrap();
        let shape = slide.shapes.iter_mut().find(|s| matches!(s.kind, ShapeKind::Sheet(_))).unwrap();
        if let ShapeKind::Sheet(sheet_arc) = &mut shape.kind {
            let sheet = std::sync::Arc::make_mut(sheet_arc);
            let mut st = CellStyle::default();
            st.bottom = Some(Border { line: BorderLine::Thin, color: Rgb(0xE0E0E0) });
            sheet.styles.push(st);
            let idx = (sheet.styles.len() - 1) as u32;
            sheet.cells = vec![SheetCell {
                row: 0,
                column: 0,
                value: CellValue::Text("Header".into()),
                text: "Header".into(),
                kind: CellKind::Text,
                formula: None,
                style: idx,
                phonetic: None,
                runs: None,
            }]
            .into();
        }
    }
    let xlsx_report = check_xlsx_accessibility(&opened_x.presentation);
    assert!(
        xlsx_report
            .issues
            .iter()
            .any(|i| i.rule == AccessibilityRuleId::InsufficientNonTextContrast),
        "T39: XLSX low-contrast explicit cell border must be detected"
    );

    // 6. PPTX table low-contrast cell text & cell borders trigger InsufficientContrast + InsufficientNonTextContrast
    let mut pres = Presentation::new();
    let mut low_style = TextStyle::default();
    low_style.color = Rgb(0xCCCCCC);
    let mut borders = CellBorders::default();
    borders.bottom = Some(Stroke::solid(Color::opaque(Rgb(0xDDDDDD)), 12_700));
    let tbl = Table {
        columns: vec![1_270_000],
        rows: vec![TableRow {
            height: 381_000,
            cells: vec![TableCell {
                text: TextBody::plain("Muted Cell", low_style),
                fill: Fill::None,
                borders,
                column_span: 1,
                row_span: 1,
                merged: false,
            }],
            source: None,
        }],
        column_sources: Vec::new(),
        style_options: TableStyleOptions { first_row: true, ..Default::default() },
        style_id: None,
        right_to_left: false,
    };
    let mut slide = Slide::new(SlideId(1));
    slide.shapes.push(Shape::new(
        ShapeId(1),
        EmuRect::new(0, 0, 1_270_000, 381_000),
        ShapeKind::Table(Box::new(tbl)),
    ));
    pres.slides.push(slide);
    let pptx_report = check_pptx_accessibility(&pres);
    assert!(
        pptx_report
            .issues
            .iter()
            .any(|i| i.rule == AccessibilityRuleId::InsufficientContrast),
        "T39: PPTX table cell low-contrast text must be detected"
    );
    assert!(
        pptx_report
            .issues
            .iter()
            .any(|i| i.rule == AccessibilityRuleId::InsufficientNonTextContrast),
        "T39: PPTX table cell low-contrast border must be detected"
    );
}

/// T41 (A2 / D5): Markdown -> DOCX tables keep `cant_split == false` (no `<w:cantSplit/>` written)
/// so rows taller than a page split naturally like Word, while row 0 still has `<w:tblHeader/>`.
#[test]
fn issue417_t41_markdown_cant_split_default_and_tall_row() {
    let tall_body: String = (1..=80)
        .map(|i| format!("Tall row detail line {i:02}"))
        .collect::<Vec<_>>()
        .join("<br>");
    let md = format!(
        "---\ntitle: T41 Table Row Split Test\nlang: en-US\n---\n\n\
         # Section\n\n\
         | Column A | Column B |\n\
         | --- | --- |\n\
         | Normal | Short value |\n\
         | Oversize | {tall_body} |\n"
    );
    let docx_bytes = ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes())
        .expect("markdown -> docx");

    // Raw XML: tblHeader present, cantSplit NOT auto-added (D5)
    let pkg = Package::open(docx_bytes.clone()).expect("open docx zip");
    let xml = String::from_utf8(pkg.read("word/document.xml").expect("document.xml").to_vec())
        .expect("utf8");
    assert!(xml.contains("w:tblHeader"), "T41: header row must still carry w:tblHeader");
    assert!(
        !xml.contains("w:cantSplit"),
        "T41 (D5): Markdown -> DOCX must NOT auto-insert w:cantSplit on table rows"
    );

    // Opened model: every table row has cant_split == false, row 0 has header == true, tall text intact
    let opened = ibis_formats::save::open(docx_bytes).expect("reopen docx");
    let flow = opened.presentation.flow.as_deref().expect("flow");
    let tbl = flow
        .body
        .iter()
        .find_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        })
        .expect("table present");
    assert!(tbl.rows[0].header, "row 0 is header");
    assert!(
        tbl.rows.iter().all(|r| !r.cant_split),
        "T41 (D5): all Markdown table rows have cant_split == false"
    );
    let full_text: String = tbl.rows[2]
        .cells
        .iter()
        .flat_map(|c| &c.blocks)
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        full_text.contains("Tall row detail line 01") && full_text.contains("Tall row detail line 80"),
        "T41: tall row text preserved completely"
    );
}
