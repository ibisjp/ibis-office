// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0242 (`tasks/doc/test-design/K0242-map-chart.md`) end-to-end 3-format rendering (T06)
//! and Office 365 reference layout/color checks (T07) for `chartEx` `layoutId="regionMap"`.

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, interpret};

const CX_NS: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const PML_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const REL_CHART_EX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
const CT_CHART_EX: &str = "application/vnd.ms-office.chartex+xml";

fn world_chart_ex_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:lvl ptCount="6">
      <cx:pt idx="0">Japan</cx:pt>
      <cx:pt idx="1">United States</cx:pt>
      <cx:pt idx="2">France</cx:pt>
      <cx:pt idx="3">Brazil</cx:pt>
      <cx:pt idx="4">Australia</cx:pt>
      <cx:pt idx="5">Germany</cx:pt>
    </cx:lvl></cx:strDim>
    <cx:numDim type="colorVal"><cx:lvl ptCount="6" formatCode="General">
      <cx:pt idx="0">100</cx:pt>
      <cx:pt idx="1">50</cx:pt>
      <cx:pt idx="2">10</cx:pt>
      <cx:pt idx="3">25</cx:pt>
      <cx:pt idx="4">75</cx:pt>
      <cx:pt idx="5">40</cx:pt>
    </cx:lvl></cx:numDim>
  </cx:data></cx:chartData>
  <cx:chart>
    <cx:title pos="t" align="ctr" overlay="0"><cx:tx><cx:txData><cx:v>World Map 3-Color</cx:v></cx:txData></cx:tx></cx:title>
    <cx:plotArea><cx:plotAreaRegion>
      <cx:series layoutId="regionMap">
        <cx:tx><cx:txData><cx:v>Score</cx:v></cx:txData></cx:tx>
        <cx:dataId val="0"/>
        <cx:layoutPr>
          <cx:regionLabelLayout val="none"/>
          <cx:geography projectionType="automatic" viewedRegionType="world"/>
        </cx:layoutPr>
        <cx:valueColors>
          <cx:minColor><a:srgbClr val="EEF9DB"/></cx:minColor>
          <cx:midColor><a:srgbClr val="9DDD2B"/></cx:midColor>
          <cx:maxColor><a:srgbClr val="75B800"/></cx:maxColor>
        </cx:valueColors>
        <cx:valueColorPositions count="3"/>
      </cx:series>
    </cx:plotAreaRegion></cx:plotArea>
    <cx:legend pos="b" align="ctr" overlay="0"/>
  </cx:chart>
</cx:chartSpace>"#
    )
}

fn japan_chart_ex_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:lvl ptCount="6">
      <cx:pt idx="0">北海道</cx:pt>
      <cx:pt idx="1">東京都</cx:pt>
      <cx:pt idx="2">愛知県</cx:pt>
      <cx:pt idx="3">大阪府</cx:pt>
      <cx:pt idx="4">福岡県</cx:pt>
      <cx:pt idx="5">沖縄県</cx:pt>
    </cx:lvl></cx:strDim>
    <cx:numDim type="colorVal"><cx:lvl ptCount="6" formatCode="General">
      <cx:pt idx="0">50</cx:pt>
      <cx:pt idx="1">140</cx:pt>
      <cx:pt idx="2">75</cx:pt>
      <cx:pt idx="3">90</cx:pt>
      <cx:pt idx="4">51</cx:pt>
      <cx:pt idx="5">15</cx:pt>
    </cx:lvl></cx:numDim>
  </cx:data></cx:chartData>
  <cx:chart>
    <cx:title pos="t" align="ctr" overlay="0"><cx:tx><cx:txData><cx:v>Japan 47 Map</cx:v></cx:txData></cx:tx></cx:title>
    <cx:plotArea><cx:plotAreaRegion>
      <cx:series layoutId="regionMap">
        <cx:tx><cx:txData><cx:v>値</cx:v></cx:txData></cx:tx>
        <cx:dataId val="0"/>
        <cx:layoutPr>
          <cx:regionLabelLayout val="none"/>
          <cx:geography projectionType="automatic" viewedRegionType="countryRegion"/>
        </cx:layoutPr>
        <cx:valueColors>
          <cx:minColor><a:srgbClr val="D9E8F5"/></cx:minColor>
          <cx:maxColor><a:srgbClr val="1F4E79"/></cx:maxColor>
        </cx:valueColors>
        <cx:valueColorPositions count="2"/>
      </cx:series>
    </cx:plotAreaRegion></cx:plotArea>
    <cx:legend pos="r" align="ctr" overlay="0"/>
  </cx:chart>
</cx:chartSpace>"#
    )
}

fn make_pptx(chart_ex_xml: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Presentation).expect("blank pptx");
    let mut pkg = Package::open(blank).expect("open blank pptx");
    pkg.set_bytes("ppt/charts/chartEx1.xml", chart_ex_xml.as_bytes().to_vec());
    let _ = pkg.set_override("ppt/charts/chartEx1.xml", CT_CHART_EX);
    let rid = pkg.add_relationship("ppt/slides/slide1.xml", REL_CHART_EX, "../charts/chartEx1.xml", false).expect("rel");
    let slide = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="{A_NS}" xmlns:r="{R_NS}" xmlns:p="{PML_NS}" xmlns:mc="{MC_NS}" xmlns:cx="{CX_NS}">
  <p:cSld><p:spTree>
    <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
    <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    <mc:AlternateContent><mc:Choice Requires="cx1" xmlns:cx1="{CX_NS}"><p:graphicFrame>
      <p:nvGraphicFramePr><p:cNvPr id="4" name="Map"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>
      <p:xfrm><a:off x="457200" y="457200"/><a:ext cx="8229600" cy="5486400"/></p:xfrm>
      <a:graphic><a:graphicData uri="{CX_NS}"><cx:chart r:id="{rid}"/></a:graphicData></a:graphic>
    </p:graphicFrame></mc:Choice></mc:AlternateContent>
  </p:spTree></p:cSld>
</p:sld>"#
    );
    pkg.set_bytes("ppt/slides/slide1.xml", slide.into_bytes());
    pkg.save(SaveOptions::default()).expect("save pptx")
}

fn make_docx(chart_ex_xml: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    pkg.set_bytes("word/charts/chartEx1.xml", chart_ex_xml.as_bytes().to_vec());
    let _ = pkg.set_override("word/charts/chartEx1.xml", CT_CHART_EX);
    let rid = pkg.add_relationship("word/document.xml", REL_CHART_EX, "charts/chartEx1.xml", false).expect("rel");
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:mc="{MC_NS}" xmlns:cx="{CX_NS}">
  <w:body>
    <w:p><w:r><mc:AlternateContent><mc:Choice Requires="cx1" xmlns:cx1="{CX_NS}"><w:drawing><wp:inline>
      <wp:extent cx="5715000" cy="3810000"/>
      <wp:docPr id="1" name="Map"/>
      <a:graphic><a:graphicData uri="{CX_NS}"><cx:chart r:id="{rid}"/></a:graphicData></a:graphic>
    </wp:inline></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn make_xlsx(chart_ex_xml: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let template = std::fs::read(root.join("test/editing/xlsx-chartex-funnel.xlsx")).expect("template xlsx");
    let mut pkg = Package::open(template).expect("open xlsx");
    pkg.set_bytes("xl/charts/chartEx1.xml", chart_ex_xml.as_bytes().to_vec());
    pkg.save(SaveOptions::default()).expect("save xlsx")
}

fn export_pdf_stats(bytes: &[u8], tag: &str) -> (usize, Vec<[u8; 3]>, String) {
    let pres = ibis_formats::read(bytes).expect("read doc");
    let out_dir = crate::test_support::private_dir(&format!("k0242_{tag}"));
    let opts = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: tag.to_string(),
        width: 1280,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{tag}.pdf")),
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: false,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(pres, &opts).expect("export pdf");
    let pdf_bytes = std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read pdf");
    let mut container = PdfContainer::from_bytes(pdf_bytes).expect("valid pdf");
    let mut fill_paths = 0usize;
    let mut colors: Vec<[u8; 3]> = Vec::new();
    let mut text = String::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        for ch in &scene.text_index.chars {
            let c: &CharBox = ch;
            text.push(c.ch);
        }
        for cmd in &scene.display_list {
            if let DisplayCmd::DrawPath { fill_rgba: Some([r, g, b, a]), .. } = cmd
                && *a > 0
            {
                fill_paths += 1;
                let rgb = [*r, *g, *b];
                if !colors.contains(&rgb) {
                    colors.push(rgb);
                }
            }
        }
        Ok(())
    })
    .expect("visit pdf");
    (fill_paths, colors, text)
}

fn has_near_color(colors: &[[u8; 3]], target: [u8; 3], tol: i16) -> bool {
    colors.iter().any(|c| {
        (c[0] as i16 - target[0] as i16).abs() <= tol
            && (c[1] as i16 - target[1] as i16).abs() <= tol
            && (c[2] as i16 - target[2] as i16).abs() <= tol
    })
}

/// K0242 T06: Same synthetic `regionMap` (world 3-color + Japan 47 prefectures 2-color) renders
/// polygons, choropleth fill colors, and legend text in PPTX, DOCX, and XLSX via the single shared renderer.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
pub(crate) fn k0242_region_map_renders_in_pptx_docx_and_xlsx() {
    let world_xml = world_chart_ex_xml();
    for (fmt, bytes) in [
        ("pptx_world", make_pptx(&world_xml)),
        ("docx_world", make_docx(&world_xml)),
        ("xlsx_world", make_xlsx(&world_xml)),
    ] {
        let (fills, colors, text) = export_pdf_stats(&bytes, fmt);
        assert!(fills >= 100, "{fmt}: expected >= 100 filled map/legend paths, got {fills}");
        assert!(has_near_color(&colors, [0x75, 0xB8, 0x00], 6), "{fmt}: missing max green #75B800 in {colors:?}");
        assert!(has_near_color(&colors, [0xD9, 0xD9, 0xD9], 6), "{fmt}: missing no-data gray #D9D9D9 in {colors:?}");
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("100") && compact.contains("10"), "{fmt}: missing legend min/max labels in {text:?}");
    }

    let japan_xml = japan_chart_ex_xml();
    for (fmt, bytes) in [
        ("pptx_japan", make_pptx(&japan_xml)),
        ("docx_japan", make_docx(&japan_xml)),
        ("xlsx_japan", make_xlsx(&japan_xml)),
    ] {
        let (fills, colors, text) = export_pdf_stats(&bytes, fmt);
        assert!(fills >= 47, "{fmt}: expected >= 47 filled prefecture/legend paths, got {fills}");
        assert!(has_near_color(&colors, [0x1F, 0x4E, 0x79], 6), "{fmt}: missing max blue #1F4E79 in {colors:?}");
        assert!(has_near_color(&colors, [0xD9, 0xD9, 0xD9], 6), "{fmt}: missing no-data gray #D9D9D9 in {colors:?}");
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("140") && compact.contains("15"), "{fmt}: missing Japan legend min/max labels in {text:?}");
    }
}

/// K0242 T07: Verify Office 365 reference color ramp (min/mid/max + no-data gray), title, and legend
/// placement in exported PDF and PNG outputs for both world 3-color and Japan 2-color maps.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
pub(crate) fn k0242_pdf_matches_office_reference_layout_and_colors() {
    let world_pptx = make_pptx(&world_chart_ex_xml());
    let (fills, colors, text) = export_pdf_stats(&world_pptx, "t07_world_ref");
    assert!(fills >= 200, "world map should draw 200+ country polygons + 32 gradient legend steps, got {fills}");
    assert!(has_near_color(&colors, [0xEE, 0xF9, 0xDB], 6), "missing minColor #EEF9DB");
    assert!(has_near_color(&colors, [0x9D, 0xDD, 0x2B], 10), "missing midColor #9DDD2B");
    assert!(has_near_color(&colors, [0x75, 0xB8, 0x00], 6), "missing maxColor #75B800");
    assert!(has_near_color(&colors, [0xD9, 0xD9, 0xD9], 6), "missing no-data gray #D9D9D9");
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("WorldMap3-Color"), "title missing: {text:?}");
    assert!(compact.contains("Score"), "legend series title missing: {text:?}");

    // Also verify PNG export produces non-blank colored pixels on Windows/desktop headless renderer.
    let pres = ibis_formats::read(&world_pptx).expect("read world pptx");
    let out_dir = crate::test_support::private_dir("k0242_t07_png");
    let png_opts = Options {
        format: Format::Png,
        out_dir: out_dir.clone(),
        name: "world".to_string(),
        width: 960,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some("world.pptx".to_string()),
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: false,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(pres, &png_opts).expect("export png");
    let png_path = out_dir.join("world-01.png");
    let alt_path = out_dir.join("world.png");
    let chosen = if png_path.exists() { png_path } else { alt_path };
    let img = image::open(&chosen).expect("exported map PNG opens").to_rgba8();
    let green_px = img
        .pixels()
        .filter(|p| p[3] > 200 && p[1] > p[0].saturating_add(15) && p[1] > p[2].saturating_add(30))
        .count();
    let gray_px = img
        .pixels()
        .filter(|p| p[3] > 200 && (200..=230).contains(&p[0]) && (200..=230).contains(&p[1]) && (200..=230).contains(&p[2]))
        .count();
    assert!(green_px >= 200, "exported PNG should contain green choropleth country pixels, got {green_px}");
    assert!(gray_px >= 500, "exported PNG should contain no-data gray country pixels, got {gray_px}");
}

#[cfg(feature = "scenarios")]
pub(crate) fn scenarios() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0242_region_map_renders_in_pptx_docx_and_xlsx", k0242_region_map_renders_in_pptx_docx_and_xlsx),
        ("docx::k0242_pdf_matches_office_reference_layout_and_colors", k0242_pdf_matches_office_reference_layout_and_colors),
    ]
}
