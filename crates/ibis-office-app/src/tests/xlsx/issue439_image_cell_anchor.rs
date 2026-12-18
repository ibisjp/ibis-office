// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #439 (`tasks/doc/test-design/issue-439-xlsx-image-cell-anchor.md`):
//! Worksheet image/object placement `MoveAndSize` (`twoCellAnchor`) follows row/column hide,
//! outline collapse/expand, autofilter, and row/column resize non-destructively (D1–D3, T01–T16).

use std::path::{Path, PathBuf};

use crate::export::{Format, Options, export};
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use ibis_doc_model::{AutoFilter, CellRange, ColumnFilter, Command, EmuRect, ObjectPlacement, ShapeId, SheetCommand};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue439_t01_move_and_size_hides_and_restores_on_row_hide", t01_row_hide),
        ("xlsx::issue439_t02_move_and_size_hides_and_restores_on_col_hide", t02_col_hide),
        ("xlsx::issue439_t03_move_and_size_hides_and_restores_on_row_outline", t03_row_outline),
        ("xlsx::issue439_t04_move_and_size_hides_and_restores_on_col_outline", t04_col_outline),
        ("xlsx::issue439_t05_move_and_size_shrinks_on_partial_hide", t05_partial_hide),
        ("xlsx::issue439_t06_move_and_size_and_move_only_shift_on_upstream_hide", t06_upstream_hide),
        ("xlsx::issue439_t07_move_only_and_free_do_not_collapse_on_hide", t07_move_only_and_free),
        ("xlsx::issue439_t08_autofilter_hides_and_restores_move_and_size", t08_autofilter),
        ("xlsx::issue439_t09_pdf_export_omits_hidden_move_and_size_image", t09_pdf_export),
        ("xlsx::issue439_t10_open_precollapsed_xlsx_hides_then_expands_image", t10_precollapsed_open),
        ("xlsx::issue439_t11_save_while_collapsed_preserves_cell_anchor", t11_save_while_collapsed),
        ("xlsx::issue439_t12_hidden_image_not_clickable_and_undo_redo_syncs", t12_hit_test_and_undo_redo),
        ("xlsx::issue439_t13_ui_property_panel_and_existing_shapes_non_regression", t13_panel_and_shapes),
        ("xlsx::issue439_t14_edge_single_cell_first_row_col_and_nested_outline", t14_edge_single_first_nested),
        ("xlsx::issue439_t15_edge_row_col_resize_and_zero_size", t15_edge_resize_and_zero),
        ("xlsx::issue439_t16_edge_zoom_and_rtl_sheet", t16_edge_zoom_and_rtl),
    ]
}

const RED: [u8; 3] = [220, 30, 30];
const GREEN: [u8; 3] = [25, 175, 45];
const BLUE: [u8; 3] = [30, 75, 225];

fn solid_png(rgb: [u8; 3], w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png");
    out
}

fn count_color(img: &image::RgbaImage, target: [u8; 3]) -> usize {
    img.pixels()
        .filter(|p| {
            p[0].abs_diff(target[0]) <= 18
                && p[1].abs_diff(target[1]) <= 18
                && p[2].abs_diff(target[2]) <= 18
        })
        .count()
}

struct FixtureOptions {
    precollapsed_rows_4_6: bool,
    row_outline_4_6: bool,
    col_outline_b_c: bool,
    autofilter: bool,
    rtl: bool,
    extra_one_cell_pic: bool,
    extra_autoshape: bool,
    nested_outline: bool,
    edge_single_and_a1: bool,
}

impl Default for FixtureOptions {
    fn default() -> Self {
        Self {
            precollapsed_rows_4_6: false,
            row_outline_4_6: false,
            col_outline_b_c: false,
            autofilter: false,
            rtl: false,
            extra_one_cell_pic: false,
            extra_autoshape: false,
            nested_outline: false,
            edge_single_and_a1: false,
        }
    }
}

/// Build a synthetic `.xlsx` matching the Excel 365 COM test layout from
/// `tasks/doc/test-design/issue-439-xlsx-image-cell-anchor.md` §2:
/// - Red `Pic_MoveAndSize` on `B4:C6` (`twoCellAnchor`, `editAs="twoCell"`)
/// - Green `Pic_MoveOnly` on `E4:F6` (`twoCellAnchor editAs="oneCell"`)
/// - Blue `Pic_Free` on `H4:I6` (`twoCellAnchor editAs="absolute"`)
fn write_synthetic_xlsx(tag: &str, opts: &FixtureOptions) -> PathBuf {
    let dir = crate::test_support::private_dir(&format!("issue439_{tag}"));
    std::fs::create_dir_all(&dir).expect("private dir");
    let path = dir.join(format!("{tag}.xlsx"));

    let mut cols_xml = String::from("<cols>");
    if opts.col_outline_b_c {
        cols_xml.push_str(r#"<col min="2" max="3" width="10" customWidth="1" outlineLevel="1"/>"#);
    } else {
        cols_xml.push_str(r#"<col min="1" max="12" width="10" customWidth="1"/>"#);
    }
    cols_xml.push_str("</cols>");

    let mut rows_xml = String::new();
    for r in 1..=12u32 {
        let mut attrs = format!(r#" r="{r}" ht="18.75" customHeight="1""#);
        if opts.row_outline_4_6 && (4..=6).contains(&r) {
            attrs.push_str(r#" outlineLevel="1""#);
        }
        if opts.nested_outline {
            if (4..=8).contains(&r) {
                let lvl = if (5..=6).contains(&r) { 2 } else { 1 };
                attrs.push_str(&format!(r#" outlineLevel="{lvl}""#));
            }
        }
        if opts.precollapsed_rows_4_6 && (4..=6).contains(&r) {
            attrs.push_str(r#" hidden="1""#);
        }
        if opts.precollapsed_rows_4_6 && r == 7 {
            attrs.push_str(r#" collapsed="1""#);
        }
        let cell = if opts.autofilter {
            match r {
                1 => r#"<c r="A1" t="inlineStr"><is><t>Tag</t></is></c>"#.to_string(),
                2..=3 => format!(r#"<c r="A{r}" t="inlineStr"><is><t>Keep</t></is></c>"#),
                4..=6 => format!(r#"<c r="A{r}" t="inlineStr"><is><t>HideMe</t></is></c>"#),
                _ => format!(r#"<c r="A{r}" t="inlineStr"><is><t>Keep</t></is></c>"#),
            }
        } else {
            format!(r#"<c r="A{r}" t="inlineStr"><is><t>R{r}</t></is></c>"#)
        };
        rows_xml.push_str(&format!("<row{attrs}>{cell}</row>"));
    }

    let rtl_attr = if opts.rtl { r#" rightToLeft="1""# } else { "" };
    let af_xml = if opts.autofilter { r#"<autoFilter ref="A1:A10"/>"# } else { "" };

    let sheet_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheetViews><sheetView workbookViewId="0"{rtl_attr}/></sheetViews>
  <sheetFormatPr defaultRowHeight="18.75"/>
  {cols_xml}
  <sheetData>{rows_xml}</sheetData>
  {af_xml}
  <drawing r:id="rId1"/>
</worksheet>"#
    );

    let pic_anchor = |edit_as: &str, id: u32, name: &str, rid: &str, fc: u32, fco: i64, fr: u32, fro: i64, tc: u32, tco: i64, tr: u32, tro: i64| {
        let attr = if edit_as.is_empty() { String::new() } else { format!(r#" editAs="{edit_as}""#) };
        format!(
            r#"<xdr:twoCellAnchor{attr}>
  <xdr:from><xdr:col>{fc}</xdr:col><xdr:colOff>{fco}</xdr:colOff><xdr:row>{fr}</xdr:row><xdr:rowOff>{fro}</xdr:rowOff></xdr:from>
  <xdr:to><xdr:col>{tc}</xdr:col><xdr:colOff>{tco}</xdr:colOff><xdr:row>{tr}</xdr:row><xdr:rowOff>{tro}</xdr:rowOff></xdr:to>
  <xdr:pic>
    <xdr:nvPicPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvPicPr/></xdr:nvPicPr>
    <xdr:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>
    <xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="664210"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>
  </xdr:pic>
  <xdr:clientData/>
</xdr:twoCellAnchor>"#
        )
    };

    let mut anchors = String::new();
    // Red MoveAndSize on B4:C6 (0-based col 1..2, row 3..5) matching §2 COM measurement offsets.
    anchors.push_str(&pic_anchor("", 2, "Pic_MoveAndSize", "rId1", 1, 50_800, 3, 25_400, 2, 635_000, 5, 212_725));
    // Green MoveOnly on E4:F6 (0-based col 4..5, row 3..5)
    anchors.push_str(&pic_anchor("oneCell", 3, "Pic_MoveOnly", "rId2", 4, 50_800, 3, 25_400, 5, 635_000, 5, 212_725));
    // Blue Free on H4:I6 (0-based col 7..8, row 3..5)
    anchors.push_str(&pic_anchor("absolute", 4, "Pic_Free", "rId3", 7, 50_800, 3, 25_400, 8, 635_000, 5, 212_725));

    if opts.extra_one_cell_pic {
        anchors.push_str(
            r#"<xdr:oneCellAnchor>
  <xdr:from><xdr:col>1</xdr:col><xdr:colOff>12700</xdr:colOff><xdr:row>8</xdr:row><xdr:rowOff>12700</xdr:rowOff></xdr:from>
  <xdr:ext cx="952500" cy="476250"/>
  <xdr:pic>
    <xdr:nvPicPr><xdr:cNvPr id="5" name="Pic_OneCellTag"/><xdr:cNvPicPr/></xdr:nvPicPr>
    <xdr:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>
    <xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>
  </xdr:pic>
  <xdr:clientData/>
</xdr:oneCellAnchor>"#,
        );
    }
    if opts.extra_autoshape {
        anchors.push_str(
            r#"<xdr:twoCellAnchor editAs="twoCell">
  <xdr:from><xdr:col>1</xdr:col><xdr:colOff>12700</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>12700</xdr:rowOff></xdr:from>
  <xdr:to><xdr:col>2</xdr:col><xdr:colOff>300000</xdr:colOff><xdr:row>5</xdr:row><xdr:rowOff>150000</xdr:rowOff></xdr:to>
  <xdr:sp>
    <xdr:nvSpPr><xdr:cNvPr id="6" name="Box_MoveAndSize"/><xdr:cNvSpPr/></xdr:nvSpPr>
    <xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="500000" cy="500000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF9900"/></a:solidFill></xdr:spPr>
  </xdr:sp>
  <xdr:clientData/>
</xdr:twoCellAnchor>"#,
        );
    }
    if opts.edge_single_and_a1 {
        // Single-cell picture inside B4:B4 (row 3..3) and A1:A1 (col 0..0, row 0..0), plus nested-outline picture on B5:C6 (row 4..5).
        anchors.push_str(&pic_anchor("twoCell", 7, "Pic_SingleB4", "rId1", 1, 10_000, 3, 10_000, 1, 400_000, 3, 200_000));
        anchors.push_str(&pic_anchor("twoCell", 8, "Pic_FirstA1", "rId2", 0, 10_000, 0, 10_000, 0, 400_000, 0, 200_000));
        anchors.push_str(&pic_anchor("twoCell", 9, "Pic_NestedL2", "rId3", 1, 10_000, 4, 10_000, 2, 400_000, 5, 200_000));
    }

    let drawing_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
{anchors}
</xdr:wsDr>"#
    );

    let red_bytes = solid_png(RED, 160, 84);
    let green_bytes = solid_png(GREEN, 160, 84);
    let blue_bytes = solid_png(BLUE, 160, 84);

    let blank = ibis_formats::csv::blank_workbook().expect("blank workbook");
    let mut pkg = ibis_ooxml::Package::open(blank).expect("open blank package");
    let mut add = |name: &str, data: &[u8]| {
        pkg.set_bytes(name, data.to_vec());
    };

    add(
        "[Content_Types].xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>
</Types>"#,
    );
    add(
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
    );
    add(
        "xl/workbook.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
    );
    add(
        "xl/_rels/workbook.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
    );
    add(
        "xl/styles.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>
  <fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
  <borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>
</styleSheet>"#,
    );
    add("xl/worksheets/sheet1.xml", sheet_xml.as_bytes());
    add(
        "xl/worksheets/_rels/sheet1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>
</Relationships>"#,
    );
    add("xl/drawings/drawing1.xml", drawing_xml.as_bytes());
    add(
        "xl/drawings/_rels/drawing1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image2.png"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image3.png"/>
</Relationships>"#,
    );
    add("xl/media/image1.png", &red_bytes);
    add("xl/media/image2.png", &green_bytes);
    add("xl/media/image3.png", &blue_bytes);
    let bytes = pkg.save(ibis_ooxml::SaveOptions::default()).expect("save synthetic xlsx");
    std::fs::write(&path, bytes).expect("write synthetic xlsx");
    path
}

fn shape_by_name(s: &mut Scenario, name: &str) -> (ShapeId, EmuRect) {
    s.with(|e, _| {
        let slide = e.slide();
        let sh = slide
            .shapes
            .iter()
            .find(|sh| slide.shape_names.get(&sh.id).map(String::as_str) == Some(name))
            .unwrap_or_else(|| panic!("shape {name:?} not found; names={:?}", slide.shape_names));
        (sh.id, sh.frame)
    })
}

fn is_shown(s: &mut Scenario, id: ShapeId) -> bool {
    s.with(|e, _| e.slide().shown_shapes().any(|sh| sh.id == id))
}

fn run_sheet_cmd(s: &mut Scenario, cmd: SheetCommand) {
    s.update(|e, _, cx| {
        e.run_sheet(vec![Command::Sheet(cmd)], cx);
    });
    s.settle();
}

/// T01: MoveAndSize picture hides (height == 0, not painted) when rows 4–6 are hidden, and restores 100% when unhidden.
fn t01_row_hide() {
    let path = write_synthetic_xlsx("t01_row_hide", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert!(orig.width > 0 && orig.height > 0, "initial frame: {orig:?}");
    let shot_before = image::open(s.screenshot("t01_before")).expect("shot").to_rgba8();
    assert!(count_color(&shot_before, RED) > 500, "red picture visible before hide");

    let slide_id = s.with(|e, _| e.current_slide);
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: true });
    let (_, hidden_frame) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(hidden_frame.height, 0, "T01: height collapses to 0 when rows 4..=6 hidden: {hidden_frame:?}");
    assert!(!is_shown(&mut s, mas_id), "T01: collapsed shape omitted from shown_shapes");
    let shot_hidden = image::open(s.screenshot("t01_hidden")).expect("shot").to_rgba8();
    assert_eq!(count_color(&shot_hidden, RED), 0, "T01: 0 red pixels drawn while hidden");
    assert!(count_color(&shot_hidden, GREEN) > 500, "T01: MoveOnly green still visible");
    assert!(count_color(&shot_hidden, BLUE) > 500, "T01: Free blue still visible");

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: false });
    let (_, restored) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(restored, orig, "T01: exact frame restored after unhide");
    assert!(is_shown(&mut s, mas_id), "T01: restored shape shown again");
    let shot_after = image::open(s.screenshot("t01_after")).expect("shot").to_rgba8();
    assert!(count_color(&shot_after, RED) > 500, "T01: red picture drawn again after unhide");
}

/// T02: MoveAndSize picture hides (width == 0, not painted) when cols B–C are hidden, and restores 100% when unhidden.
fn t02_col_hide() {
    let path = write_synthetic_xlsx("t02_col_hide", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let slide_id = s.with(|e, _| e.current_slide);

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, hidden: true });
    let (_, hidden_frame) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(hidden_frame.width, 0, "T02: width collapses to 0 when cols B..=C hidden: {hidden_frame:?}");
    assert!(!is_shown(&mut s, mas_id), "T02: collapsed shape omitted from shown_shapes");
    let shot_hidden = image::open(s.screenshot("t02_hidden")).expect("shot").to_rgba8();
    assert_eq!(count_color(&shot_hidden, RED), 0, "T02: 0 red pixels drawn while cols hidden");

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, hidden: false });
    let (_, restored) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(restored, orig, "T02: exact frame restored after col unhide");
    let shot_after = image::open(s.screenshot("t02_after")).expect("shot").to_rgba8();
    assert!(count_color(&shot_after, RED) > 500, "T02: red picture drawn again after col unhide");
}

/// T03: Row outline CollapseGroup (`-`) and ShowOutlineLevel(1/2) hide and restore MoveAndSize picture.
fn t03_row_outline() {
    let path = write_synthetic_xlsx("t03_row_outline", &FixtureOptions { row_outline_4_6: true, ..Default::default() });
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let slide_id = s.with(|e, _| e.current_slide);

    // Collapse via `-` button (`CollapseGroup`).
    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, collapse: true });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0, "T03: CollapseGroup hides picture");
    assert!(!is_shown(&mut s, mas_id));
    let shot1 = image::open(s.screenshot("t03_collapse_group")).expect("shot").to_rgba8();
    assert_eq!(count_color(&shot1, RED), 0, "T03: 0 red pixels on CollapseGroup");

    // Expand via `+` button.
    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, collapse: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T03: expand restores exact frame");

    // Collapse via level button `1` (`ShowOutlineLevel(1)`), then restore via `ShowOutlineLevel(2)`.
    run_sheet_cmd(&mut s, SheetCommand::ShowOutlineLevel { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, level: 1 });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0, "T03: ShowOutlineLevel(1) hides picture");
    assert!(!is_shown(&mut s, mas_id));
    run_sheet_cmd(&mut s, SheetCommand::ShowOutlineLevel { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, level: 2 });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T03: ShowOutlineLevel(2) restores exact frame");
}

/// T04: Column outline collapse/expand hides and restores MoveAndSize picture.
fn t04_col_outline() {
    let path = write_synthetic_xlsx("t04_col_outline", &FixtureOptions { col_outline_b_c: true, ..Default::default() });
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let slide_id = s.with(|e, _| e.current_slide);

    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, collapse: true });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.width, 0, "T04: col outline collapse hides picture");
    assert!(!is_shown(&mut s, mas_id));
    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, collapse: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T04: col outline expand restores exact frame");
}

/// T05: Partial row (row 5) and partial column (col B) hide shrinks MoveAndSize and restores on unhide.
fn t05_partial_hide() {
    let path = write_synthetic_xlsx("t05_partial", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let (row5_h, col_b_w) = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (sh.rows[4], sh.columns[1])
    });
    let slide_id = s.with(|e, _| e.current_slide);

    // Hide only row 5 (0-based 4).
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 4, last: 4, hidden: true });
    let (_, partial_r) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(partial_r.y, orig.y, "T05: top unchanged on middle row hide");
    assert_eq!(partial_r.height, orig.height - row5_h, "T05: height shrinks by hidden row 5");
    assert!(is_shown(&mut s, mas_id), "T05: partially hidden picture stays shown");
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 4, last: 4, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T05: restored after row 5 unhide");

    // Hide only col B (0-based 1).
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 1, hidden: true });
    let (_, partial_c) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert!(partial_c.width > 0 && partial_c.width < orig.width, "T05: width shrinks when col B hidden: {partial_c:?} vs {orig:?}, col_b={col_b_w}");
    assert!(is_shown(&mut s, mas_id));
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 1, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T05: restored after col B unhide");
}

/// T06: Upstream row (row 2) and column (col A) hide shifts MoveAndSize and MoveOnly with unchanged size.
fn t06_upstream_hide() {
    let path = write_synthetic_xlsx("t06_upstream", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (_, mas0) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let (_, mo0) = shape_by_name(&mut s, "Pic_MoveOnly");
    let (row2_h, col_a_w) = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (sh.rows[1], sh.columns[0])
    });
    let slide_id = s.with(|e, _| e.current_slide);

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 1, last: 1, hidden: true });
    let (_, mas_r) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let (_, mo_r) = shape_by_name(&mut s, "Pic_MoveOnly");
    assert_eq!(mas_r, EmuRect::new(mas0.x, mas0.y - row2_h, mas0.width, mas0.height), "T06: MoveAndSize shifts up by row 2");
    assert_eq!(mo_r, EmuRect::new(mo0.x, mo0.y - row2_h, mo0.width, mo0.height), "T06: MoveOnly shifts up by row 2");
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 1, last: 1, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, mas0);
    assert_eq!(shape_by_name(&mut s, "Pic_MoveOnly").1, mo0);

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 0, last: 0, hidden: true });
    let (_, mas_c) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let (_, mo_c) = shape_by_name(&mut s, "Pic_MoveOnly");
    assert_eq!(mas_c, EmuRect::new(mas0.x - col_a_w, mas0.y, mas0.width, mas0.height), "T06: MoveAndSize shifts left by col A");
    assert_eq!(mo_c, EmuRect::new(mo0.x - col_a_w, mo0.y, mo0.width, mo0.height), "T06: MoveOnly shifts left by col A");
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 0, last: 0, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, mas0);
    assert_eq!(shape_by_name(&mut s, "Pic_MoveOnly").1, mo0);
}

/// T07: MoveOnly keeps size on hide and stays shown; Free keeps position and size completely unchanged.
fn t07_move_only_and_free() {
    let path = write_synthetic_xlsx("t07_modes", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mo_id, mo0) = shape_by_name(&mut s, "Pic_MoveOnly");
    let (fr_id, fr0) = shape_by_name(&mut s, "Pic_Free");
    let slide_id = s.with(|e, _| e.current_slide);

    for (axis, first, last) in [
        (ibis_calc::formula::Axis::Rows, 3, 5),
        (ibis_calc::formula::Axis::Columns, 1, 2),
        (ibis_calc::formula::Axis::Rows, 1, 1),
        (ibis_calc::formula::Axis::Columns, 0, 0),
    ] {
        run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis, first, last, hidden: true });
        let (_, mo1) = shape_by_name(&mut s, "Pic_MoveOnly");
        let (_, fr1) = shape_by_name(&mut s, "Pic_Free");
        assert_eq!((mo1.width, mo1.height), (mo0.width, mo0.height), "T07: MoveOnly size unchanged");
        assert!(is_shown(&mut s, mo_id), "T07: MoveOnly remains shown");
        assert_eq!(fr1, fr0, "T07: Free position and size completely unchanged");
        assert!(is_shown(&mut s, fr_id), "T07: Free remains shown");
        run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis, first, last, hidden: false });
    }
    assert_eq!(shape_by_name(&mut s, "Pic_MoveOnly").1, mo0, "T07: MoveOnly restored");
    assert_eq!(shape_by_name(&mut s, "Pic_Free").1, fr0, "T07: Free still unchanged");
}

/// T08: AutoFilter excluding rows 4–6 hides MoveAndSize picture and restores on filter clear.
fn t08_autofilter() {
    let path = write_synthetic_xlsx("t08_autofilter", &FixtureOptions { autofilter: true, ..Default::default() });
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let slide_id = s.with(|e, _| e.current_slide);
    let range = CellRange { first_row: 0, last_row: 9, first_column: 0, last_column: 0 };

    run_sheet_cmd(
        &mut s,
        SheetCommand::SetAutoFilter {
            sheet: slide_id,
            filter: Some(AutoFilter { range, columns: vec![(0, ColumnFilter::Values(vec!["Keep".into()]))] }),
        },
    );
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0, "T08: AutoFilter hides MoveAndSize picture");
    assert!(!is_shown(&mut s, mas_id));

    run_sheet_cmd(&mut s, SheetCommand::SetAutoFilter { sheet: slide_id, filter: Some(AutoFilter { range, columns: Vec::new() }) });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T08: clearing AutoFilter restores exact frame");
    assert!(is_shown(&mut s, mas_id));
}

fn find_pdftoppm() -> PathBuf {
    let name = if cfg!(windows) { "pdftoppm.exe" } else { "pdftoppm" };
    if let Some(path) = std::env::var_os("PATH")
        && let Some(p) = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
    {
        return p;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let packages = Path::new(&local).join("Microsoft/WinGet/Packages");
        if let Ok(entries) = std::fs::read_dir(packages) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().to_ascii_lowercase().contains("poppler")
                    && let Ok(subs) = std::fs::read_dir(e.path())
                {
                    for v in subs.flatten() {
                        let cand = v.path().join("Library/bin/pdftoppm.exe");
                        if cand.is_file() {
                            return cand;
                        }
                    }
                }
            }
        }
    }
    PathBuf::from(name)
}

fn export_pdf_and_count_colors(presentation: ibis_doc_model::Presentation, tag: &str) -> (usize, usize, usize) {
    let out_dir = crate::test_support::private_dir(&format!("issue439_pdf_{tag}"));
    std::fs::create_dir_all(&out_dir).expect("pdf dir");
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "sheet".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("sheet.xlsx".into()),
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
        pdfa: None,
        handout_marks: Default::default(),
        markup_view: Default::default(),
    };
    export(presentation, &options).expect("export pdf");
    let pdf = out_dir.join("sheet.pdf");
    let prefix = out_dir.join("page");
    let status = std::process::Command::new(find_pdftoppm())
        .args(["-png", "-r", "96"])
        .arg(&pdf)
        .arg(&prefix)
        .status()
        .expect("pdftoppm");
    assert!(status.success(), "pdftoppm failed");
    let png = std::fs::read_dir(&out_dir)
        .expect("read_dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("png"))
        .expect("rendered png");
    let img = image::open(png).expect("open png").to_rgba8();
    (count_color(&img, RED), count_color(&img, GREEN), count_color(&img, BLUE))
}

/// T09: PDF export omits collapsed MoveAndSize picture (keeps MoveOnly/Free) and restores it after expand.
fn t09_pdf_export() {
    let path = write_synthetic_xlsx("t09_pdf", &FixtureOptions { row_outline_4_6: true, ..Default::default() });
    let mut s = Scenario::open(&path.to_string_lossy());
    let slide_id = s.with(|e, _| e.current_slide);

    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, collapse: true });
    let collapsed_pres = s.with(|e, _| e.presentation().clone());
    let (red_c, green_c, blue_c) = export_pdf_and_count_colors(collapsed_pres, "collapsed");
    assert_eq!(red_c, 0, "T09: collapsed PDF must have 0 red pixels for MoveAndSize");
    assert!(green_c > 200, "T09: collapsed PDF still draws MoveOnly green ({green_c})");
    assert!(blue_c > 200, "T09: collapsed PDF still draws Free blue ({blue_c})");

    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, collapse: false });
    let expanded_pres = s.with(|e, _| e.presentation().clone());
    let (red_e, green_e, blue_e) = export_pdf_and_count_colors(expanded_pres, "expanded");
    assert!(red_e > 200, "T09: expanded PDF restores MoveAndSize red ({red_e})");
    assert!(green_e > 200 && blue_e > 200, "T09: expanded PDF keeps green ({green_e}) and blue ({blue_e})");
}

/// T10: Opening an `.xlsx` whose rows 4–6 are already collapsed hides MoveAndSize initially and expands to full size.
fn t10_precollapsed_open() {
    let path = write_synthetic_xlsx(
        "t10_precollapsed",
        &FixtureOptions { row_outline_4_6: true, precollapsed_rows_4_6: true, ..Default::default() },
    );
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, initial) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert_eq!(initial.height, 0, "T10: pre-collapsed file opens with height == 0: {initial:?}");
    assert!(!is_shown(&mut s, mas_id), "T10: pre-collapsed MoveAndSize is not shown on open");
    let shot_open = image::open(s.screenshot("t10_open")).expect("shot").to_rgba8();
    assert_eq!(count_color(&shot_open, RED), 0, "T10: 0 red pixels on pre-collapsed open");

    let slide_id = s.with(|e, _| e.current_slide);
    run_sheet_cmd(&mut s, SheetCommand::ShowOutlineLevel { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, level: 2 });
    let (_, expanded) = shape_by_name(&mut s, "Pic_MoveAndSize");
    assert!(expanded.width > 500_000 && expanded.height > 400_000, "T10: expanding restores full dimensions: {expanded:?}");
    assert!(is_shown(&mut s, mas_id));
    let shot_exp = image::open(s.screenshot("t10_expanded")).expect("shot").to_rgba8();
    assert!(count_color(&shot_exp, RED) > 500, "T10: red picture rendered after expand");
}

/// T11: Saving `.xlsx` while collapsed preserves `<xdr:from>`/`<xdr:to>` non-destructively (D1) and round-trips cleanly.
/// Also verifies `oneCellAnchor -> MoveAndSize` promotion produces schema-valid `<xdr:twoCellAnchor editAs="twoCell">`.
fn t11_save_while_collapsed() {
    let path = write_synthetic_xlsx(
        "t11_save",
        &FixtureOptions { row_outline_4_6: true, extra_one_cell_pic: true, ..Default::default() },
    );
    let mut s = Scenario::open(&path.to_string_lossy());
    let (_, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let (one_cell_id, one_orig) = shape_by_name(&mut s, "Pic_OneCellTag");
    let slide_id = s.with(|e, _| e.current_slide);

    // Promote `Pic_OneCellTag` (`oneCellAnchor`) to `MoveAndSize` as well (verifies schema-valid conversion).
    s.update(|e, _, cx| {
        e.run_sheet(vec![Command::SetShapePlacement { slide: slide_id, shape: one_cell_id, placement: ObjectPlacement::MoveAndSize }], cx);
    });
    s.settle();

    // Collapse rows 4..=6 and save while collapsed.
    run_sheet_cmd(&mut s, SheetCommand::CollapseGroup { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, collapse: true });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0);
    s.save_as("t11_collapsed_saved.xlsx");
    let saved_path = s.dir().join("t11_collapsed_saved.xlsx");

    // Inspect raw `xl/drawings/drawing1.xml` inside saved package.
    let saved_bytes = std::fs::read(&saved_path).expect("read saved xlsx");
    let pkg = ibis_ooxml::Package::open(saved_bytes).expect("open saved pkg");
    let xml = String::from_utf8(pkg.read("xl/drawings/drawing1.xml").expect("drawing1")).expect("utf8");
    let doc = roxmltree::Document::parse(&xml).expect("parse drawing1");
    let mut found_mas = false;
    let mut found_promoted = false;
    for node in doc.descendants().filter(|n| n.is_element()) {
        if node.tag_name().name() == "oneCellAnchor" {
            assert!(node.attribute("editAs").is_none(), "T11: oneCellAnchor must never carry editAs: {xml}");
        }
        if node.tag_name().name() == "twoCellAnchor" {
            let name = node
                .descendants()
                .find(|n| n.is_element() && n.tag_name().name() == "cNvPr")
                .and_then(|n| n.attribute("name"));
            if name == Some("Pic_MoveAndSize") {
                found_mas = true;
                let corner = |tag: &str| {
                    let c = node.children().find(|n| n.is_element() && n.tag_name().name() == tag).unwrap();
                    let g = |k: &str| c.children().find(|n| n.is_element() && n.tag_name().name() == k).and_then(|n| n.text()).unwrap().parse::<i64>().unwrap();
                    (g("col"), g("colOff"), g("row"), g("rowOff"))
                };
                assert_eq!(corner("from"), (1, 50_800, 3, 25_400), "T11: <from> preserved non-destructively while collapsed");
                assert_eq!(corner("to"), (2, 635_000, 5, 212_725), "T11: <to> preserved non-destructively while collapsed");
            } else if name == Some("Pic_OneCellTag") {
                found_promoted = true;
                assert_eq!(node.attribute("editAs"), Some("twoCell"), "T11: promoted oneCellAnchor written as twoCellAnchor editAs=twoCell");
            }
        }
    }
    assert!(found_mas, "T11: Pic_MoveAndSize twoCellAnchor present in saved XML");
    assert!(found_promoted, "T11: Pic_OneCellTag promoted to twoCellAnchor in saved XML");

    // Reopen saved file: MoveAndSize stays collapsed while MoveOnly & Free stay full-size, and expanding restores MoveAndSize!
    let reopen_path = crate::test_support::private_dir("issue439_t11_reopen").join("t11_collapsed_saved.xlsx");
    std::fs::create_dir_all(reopen_path.parent().unwrap()).expect("reopen dir");
    std::fs::copy(&saved_path, &reopen_path).expect("copy saved xlsx");
    let (_, mo_orig) = shape_by_name(&mut s, "Pic_MoveOnly");
    let (_, free_orig) = shape_by_name(&mut s, "Pic_Free");
    drop(s);
    let mut s2 = Scenario::open(&reopen_path.to_string_lossy());
    assert_eq!(shape_by_name(&mut s2, "Pic_MoveAndSize").1.height, 0, "T11: reopened saved file stays collapsed");
    assert_eq!(shape_by_name(&mut s2, "Pic_MoveOnly").1.height, mo_orig.height, "T11: reopened MoveOnly keeps full height");
    assert_eq!(shape_by_name(&mut s2, "Pic_Free").1, free_orig, "T11: reopened Free keeps full position & size");
    let slide2 = s2.with(|e, _| e.current_slide);
    run_sheet_cmd(&mut s2, SheetCommand::ShowOutlineLevel { sheet: slide2, axis: ibis_calc::formula::Axis::Rows, level: 2 });
    assert_eq!(shape_by_name(&mut s2, "Pic_MoveAndSize").1, orig, "T11: reopening & expanding restores exact frame");
    assert_eq!(shape_by_name(&mut s2, "Pic_OneCellTag").1.width, one_orig.width, "T11: promoted picture size preserved");
}

/// T12: Hidden MoveAndSize image is excluded from hit-test & selection, and Undo/Redo syncs rows & image together.
fn t12_hit_test_and_undo_redo() {
    let path = write_synthetic_xlsx("t12_hit_undo", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");

    // Select picture first so we also verify hiding drops its selection (D3: no lingering handles).
    s.update(|e, _, cx| {
        e.select_sheet_shape(mas_id);
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.selected_ids()), vec![mas_id]);

    let slide_id = s.with(|e, _| e.current_slide);
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: true });
    assert!(s.with(|e, _| e.selected_ids().is_empty()), "T12: hiding drops collapsed shape selection");

    // Hit-test at original picture center must NOT return the collapsed picture.
    let center = crate::shell::interaction::P::new(orig.x as f64 + orig.width as f64 / 2.0, orig.y as f64 + orig.height as f64 / 2.0);
    let hit = s.with(|e, _| crate::shell::interaction::hit_test(e.slide(), center, 0.0));
    assert_ne!(hit, Some(mas_id), "T12: collapsed picture excluded from hit_test");

    // Actual mouse click at the collapsed picture's old screen position must select the underlying cell, not the picture.
    let click_pt = s.with(|e, _| {
        let layout = e.slide_layout().expect("layout");
        gpui_kit::point(layout.origin.x + layout.to_px(orig.x + orig.width / 2), layout.origin.y + layout.to_px(orig.y + 10_000))
    });
    s.click((f32::from(click_pt.x), f32::from(click_pt.y)));
    assert!(s.with(|e, _| e.selected_ids().is_empty()), "T12: clicking old picture location does not select hidden picture");

    // Undo restores both rows and picture frame; Redo hides both again.
    s.key("cmd-z");
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T12: Undo restores picture frame");
    assert!(is_shown(&mut s, mas_id));
    s.key("cmd-shift-z");
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0, "T12: Redo hides picture again");
    assert!(!is_shown(&mut s, mas_id));
}

/// T13: UI property panel 3-mode switching, AutoShape MoveAndSize consistency (D2), and MoveOnly->MoveAndSize mid-edit.
fn t13_panel_and_shapes() {
    let path = write_synthetic_xlsx("t13_panel", &FixtureOptions { extra_autoshape: true, ..Default::default() });
    let mut s = Scenario::open(&path.to_string_lossy());
    let (box_id, box_orig) = shape_by_name(&mut s, "Box_MoveAndSize");
    let (mo_id, mo_orig) = shape_by_name(&mut s, "Pic_MoveOnly");
    let slide_id = s.with(|e, _| e.current_slide);

    // Switch Pic_MoveOnly -> MoveAndSize via UI frame panel, then hide rows 4..=6.
    s.update(|e, window, cx| {
        e.select_sheet_shape(mo_id);
        e.open_sheet_frame_panel(window, cx);
        if let Some(p) = e.wb_mut().panels.frame.as_mut() {
            p.placement = ObjectPlacement::MoveAndSize;
        }
        e.apply_sheet_frame_panel(window, cx);
    });
    s.settle();

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: true });
    assert_eq!(shape_by_name(&mut s, "Box_MoveAndSize").1.height, 0, "T13: AutoShape MoveAndSize collapses consistently (D2)");
    assert!(!is_shown(&mut s, box_id));
    assert_eq!(shape_by_name(&mut s, "Pic_MoveOnly").1.height, 0, "T13: switched-to-MoveAndSize picture collapses");
    assert!(!is_shown(&mut s, mo_id));

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Box_MoveAndSize").1, box_orig, "T13: AutoShape restored");
    assert_eq!(shape_by_name(&mut s, "Pic_MoveOnly").1, mo_orig, "T13: switched picture restored");
}

/// T14: Edge cases — single cell B4:B4, first row/col A1:A1, and nested level-2 outline collapse/expand.
fn t14_edge_single_first_nested() {
    let path = write_synthetic_xlsx(
        "t14_edge",
        &FixtureOptions { nested_outline: true, edge_single_and_a1: true, ..Default::default() },
    );
    let mut s = Scenario::open(&path.to_string_lossy());
    let (single_id, single0) = shape_by_name(&mut s, "Pic_SingleB4");
    let (a1_id, a1_0) = shape_by_name(&mut s, "Pic_FirstA1");
    let (nested_id, nested0) = shape_by_name(&mut s, "Pic_NestedL2");
    let slide_id = s.with(|e, _| e.current_slide);

    // 1. Single-cell B4:B4 hidden by hiding row 4 (0-based 3).
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 3, hidden: true });
    assert_eq!(shape_by_name(&mut s, "Pic_SingleB4").1.height, 0, "T14: single-cell B4:B4 collapses");
    assert!(!is_shown(&mut s, single_id));
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 3, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_SingleB4").1, single0);

    // 2. First row (row 1) and first col (col A) on A1:A1.
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 0, last: 0, hidden: true });
    assert_eq!(shape_by_name(&mut s, "Pic_FirstA1").1.height, 0, "T14: A1:A1 collapses on row 1 hide");
    assert!(!is_shown(&mut s, a1_id));
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 0, last: 0, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_FirstA1").1, a1_0);

    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 0, last: 0, hidden: true });
    assert_eq!(shape_by_name(&mut s, "Pic_FirstA1").1.width, 0, "T14: A1:A1 collapses on col A hide");
    assert!(!is_shown(&mut s, a1_id));
    run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Columns, first: 0, last: 0, hidden: false });
    assert_eq!(shape_by_name(&mut s, "Pic_FirstA1").1, a1_0);

    // 3. Nested level-2 outline: ShowOutlineLevel(2) hides rows 5..=6 (level 2) -> Pic_NestedL2 collapses, then ShowOutlineLevel(3) restores it.
    run_sheet_cmd(&mut s, SheetCommand::ShowOutlineLevel { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, level: 2 });
    assert_eq!(shape_by_name(&mut s, "Pic_NestedL2").1.height, 0, "T14: level-2 collapse hides nested picture");
    assert!(!is_shown(&mut s, nested_id));
    run_sheet_cmd(&mut s, SheetCommand::ShowOutlineLevel { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, level: 3 });
    assert_eq!(shape_by_name(&mut s, "Pic_NestedL2").1, nested0, "T14: level-3 expand restores nested picture");
}

/// T15: Row height / column width resize (2x, 0.5x, 0) tracks MoveAndSize and restores via Undo.
fn t15_edge_resize_and_zero() {
    let path = write_synthetic_xlsx("t15_resize", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (mas_id, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let row5_h = s.with(|e, _| e.current_sheet().unwrap().1.rows[4]);
    let slide_id = s.with(|e, _| e.current_slide);

    // Double row 5 height.
    run_sheet_cmd(&mut s, SheetCommand::SetSize { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 4, last: 4, size: row5_h * 2 });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, orig.height + row5_h, "T15: 2x row 5 grows height");
    // Halve row 5 height.
    run_sheet_cmd(&mut s, SheetCommand::SetSize { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 4, last: 4, size: row5_h / 2 });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, orig.height - (row5_h - row5_h / 2), "T15: 0.5x row 5 shrinks height");
    // Undo twice -> original height.
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T15: Undo restores original height");

    // Set rows 4..=6 height to 0 directly (`SetSize(..., 0)`).
    run_sheet_cmd(&mut s, SheetCommand::SetSize { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, size: 0 });
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1.height, 0, "T15: SetSize 0 collapses picture");
    assert!(!is_shown(&mut s, mas_id));
    s.key("cmd-z");
    assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig, "T15: Undo after SetSize 0 restores picture");
}

/// T16: Zoom 50% / 150% and RTL sheet hide/restore without crash or residual pixels.
fn t16_edge_zoom_and_rtl() {
    // 1. Zoom 50% and 150%.
    let path = write_synthetic_xlsx("t16_zoom", &FixtureOptions::default());
    let mut s = Scenario::open(&path.to_string_lossy());
    let (_, orig) = shape_by_name(&mut s, "Pic_MoveAndSize");
    let slide_id = s.with(|e, _| e.current_slide);

    for zoom in [0.5f32, 1.5f32] {
        s.update(move |e, _, cx| {
            e.zoom = Some(zoom);
            cx.notify();
        });
        s.settle();
        run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: true });
        let shot = image::open(s.screenshot(&format!("t16_zoom_{}", (zoom * 100.0) as u32))).expect("shot").to_rgba8();
        assert_eq!(count_color(&shot, RED), 0, "T16: 0 red pixels at zoom {zoom}");
        run_sheet_cmd(&mut s, SheetCommand::SetHidden { sheet: slide_id, axis: ibis_calc::formula::Axis::Rows, first: 3, last: 5, hidden: false });
        assert_eq!(shape_by_name(&mut s, "Pic_MoveAndSize").1, orig);
    }

    drop(s);

    // 2. RTL sheet.
    let rtl_path = write_synthetic_xlsx("t16_rtl", &FixtureOptions { rtl: true, ..Default::default() });
    let mut s_rtl = Scenario::open(&rtl_path.to_string_lossy());
    let (rtl_id, rtl_orig) = shape_by_name(&mut s_rtl, "Pic_MoveAndSize");
    let rtl_slide = s_rtl.with(|e, _| e.current_slide);

    run_sheet_cmd(&mut s_rtl, SheetCommand::SetHidden { sheet: rtl_slide, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, hidden: true });
    assert_eq!(shape_by_name(&mut s_rtl, "Pic_MoveAndSize").1.width, 0, "T16: RTL col hide collapses picture");
    assert!(!is_shown(&mut s_rtl, rtl_id));
    let shot_rtl = image::open(s_rtl.screenshot("t16_rtl_hidden")).expect("shot").to_rgba8();
    assert_eq!(count_color(&shot_rtl, RED), 0, "T16: 0 red pixels on RTL hidden");
    run_sheet_cmd(&mut s_rtl, SheetCommand::SetHidden { sheet: rtl_slide, axis: ibis_calc::formula::Axis::Columns, first: 1, last: 2, hidden: false });
    assert_eq!(shape_by_name(&mut s_rtl, "Pic_MoveAndSize").1, rtl_orig, "T16: RTL unhide restores exact frame");
}
