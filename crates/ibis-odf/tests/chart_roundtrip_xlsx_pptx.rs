// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Path 7 (#367/#249): Open ODS and ODP charts (with automatic & manual `plot_area` layouts and
//! explicit fonts), save as `.xlsx` / `.pptx`, reopen, and paste into a different-theme file,
//! verifying both `plot_area` and chart fonts survive intact.

use std::path::Path;

use ibis_doc_model::{ChartFontSource, Command, LayoutMode, LayoutTarget, Shape, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

fn chart_object_xml(
    plot_attrs: &str,
    auto_position: Option<&str>,
    font_family: Option<&str>,
    ea_font: Option<&str>,
) -> String {
    let auto_attr = auto_position
        .map(|v| format!(r#" chart:auto-position="{v}""#))
        .unwrap_or_default();
    let mut font_attrs = String::new();
    if let Some(f) = font_family {
        font_attrs.push_str(&format!(r#" fo:font-family="{f}""#));
    }
    if let Some(f) = ea_font {
        font_attrs.push_str(&format!(r#" style:font-family-asian="{f}""#));
    }
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  office:version="1.3">
  <office:automatic-styles>
    <style:style style:name="chPlot" style:family="chart">
      <style:chart-properties{auto_attr}/>
    </style:style>
    <style:style style:name="chText" style:family="chart">
      <style:text-properties{font_attrs} fo:font-size="10pt" fo:color="#333333"/>
    </style:style>
  </office:automatic-styles>
  <office:body><office:chart>
    <chart:chart svg:width="10cm" svg:height="8cm" chart:class="chart:bar">
      <chart:title chart:style-name="chText"><text:p>ODF グラフ</text:p></chart:title>
      <chart:legend chart:legend-position="bottom" chart:style-name="chText"/>
      <chart:plot-area chart:style-name="chPlot" {plot_attrs}>
        <chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="chText">
          <chart:categories table:cell-range-address="local-table.A2:A4"/>
        </chart:axis>
        <chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="chText"/>
        <chart:series chart:values-cell-range-address="local-table.B2:B4" chart:label-cell-address="local-table.B1" chart:class="chart:bar"/>
      </chart:plot-area>
      <table:table table:name="local-table">
        <table:table-header-rows>
          <table:table-row>
            <table:table-cell/>
            <table:table-cell office:value-type="string"><text:p>売上</text:p></table:table-cell>
          </table:table-row>
        </table:table-header-rows>
        <table:table-rows>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Q1</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="10"><text:p>10</text:p></table:table-cell>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Q2</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="25"><text:p>25</text:p></table:table-cell>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Q3</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="18"><text:p>18</text:p></table:table-cell>
          </table:table-row>
        </table:table-rows>
      </table:table>
    </chart:chart>
  </office:chart></office:body>
</office:document-content>"##
    )
}

fn make_ods_with_chart(plot_attrs: &str, font_family: Option<&str>, ea_font: Option<&str>) -> Vec<u8> {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  office:version="1.3">
  <office:body><office:spreadsheet>
    <table:table table:name="Sheet1">
      <table:table-row>
        <table:table-cell office:value-type="string"><text:p>A</text:p></table:table-cell>
        <table:table-cell office:value-type="float" office:value="10"><text:p>10</text:p></table:table-cell>
        <table:table-cell>
          <draw:frame svg:x="1cm" svg:y="1cm" svg:width="10cm" svg:height="8cm">
            <draw:object xlink:href="Object 1/" xlink:type="simple"/>
          </draw:frame>
        </table:table-cell>
      </table:table-row>
    </table:table>
  </office:spreadsheet></office:body>
</office:document-content>"#;
    let mut w = Writer::new();
    w.add("mimetype", EntryMeta::default(), b"application/vnd.oasis.opendocument.spreadsheet").unwrap();
    w.add("content.xml", EntryMeta::default(), content.as_bytes()).unwrap();
    w.add("Object 1/content.xml", EntryMeta::default(), chart_object_xml(plot_attrs, None, font_family, ea_font).as_bytes()).unwrap();
    w.finish().unwrap()
}

fn make_odp_with_chart(
    plot_attrs: &str,
    auto_position: Option<&str>,
    font_family: Option<&str>,
    ea_font: Option<&str>,
) -> Vec<u8> {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink"
  office:version="1.3">
  <office:body><office:presentation>
    <draw:page draw:name="page1">
      <draw:frame svg:x="2cm" svg:y="2cm" svg:width="10cm" svg:height="8cm">
        <draw:object xlink:href="./Object 1" xlink:type="simple"/>
      </draw:frame>
    </draw:page>
  </office:presentation></office:body>
</office:document-content>"#;
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  office:version="1.3">
  <office:automatic-styles>
    <style:page-layout style:name="PM1">
      <style:page-layout-properties fo:page-width="25.4cm" fo:page-height="19.05cm"/>
    </style:page-layout>
  </office:automatic-styles>
  <office:master-styles>
    <style:master-page style:name="Default" style:page-layout-name="PM1"/>
  </office:master-styles>
</office:document-styles>"#;
    let mut w = Writer::new();
    w.add("mimetype", EntryMeta::default(), b"application/vnd.oasis.opendocument.presentation").unwrap();
    w.add("content.xml", EntryMeta::default(), content.as_bytes()).unwrap();
    w.add("styles.xml", EntryMeta::default(), styles.as_bytes()).unwrap();
    w.add("Object 1/content.xml", EntryMeta::default(), chart_object_xml(plot_attrs, auto_position, font_family, ea_font).as_bytes()).unwrap();
    w.finish().unwrap()
}

fn first_chart(pres: &ibis_doc_model::Presentation) -> &Shape {
    pres.slides
        .iter()
        .flat_map(|s| &s.shapes)
        .find(|s| matches!(s.kind, ShapeKind::Chart(_)))
        .expect("chart shape")
}

#[test]
fn ods_to_xlsx_preserves_plot_layout_and_fonts_and_pastes_to_other_theme() {
    let dest_pptx = std::fs::read(repo_root().join("test/editing/k0066-emoji.pptx")).unwrap();
    for (name, plot_attrs, want_manual) in [
        ("ods-auto-plot", "", false),
        ("ods-manual-inner-edge", r#"svg:x="2cm" svg:y="1.6cm" svg:width="6cm" svg:height="4.8cm""#, true),
    ] {
        let ods = make_ods_with_chart(plot_attrs, Some("Georgia"), Some("Meiryo"));
        let xlsx_bytes = ibis_odf::to_ooxml(&ods).expect("ods to xlsx").expect("ods");
        let opened = ibis_formats::open(xlsx_bytes).expect("open converted xlsx");
        let shape = first_chart(&opened.presentation).clone();
        let ShapeKind::Chart(chart) = &shape.kind else { unreachable!() };
        if want_manual {
            let ml = chart.plot_area.expect("{name}: manual plot_area");
            assert_eq!(ml.target, LayoutTarget::Inner, "{name}: target");
            assert_eq!((ml.x_mode, ml.y_mode), (LayoutMode::Edge, LayoutMode::Edge), "{name}: modes");
            assert_eq!((ml.x, ml.y, ml.w, ml.h), (Some(20_000), Some(20_000), Some(60_000), Some(60_000)), "{name}: rect");
        } else {
            assert_eq!(chart.plot_area, None, "{name}: automatic plot_area");
        }
        assert_eq!(chart.axes[0].text.font.as_deref(), Some("Georgia"), "{name}: axis latin font");
        assert_eq!(chart.axes[0].text.east_asian_font.as_deref(), Some("Meiryo"), "{name}: axis ea font");

        // Save as .xlsx and reopen
        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save xlsx");
        let reopened = ibis_formats::open(saved).expect("reopen xlsx");
        let ShapeKind::Chart(re_chart) = &first_chart(&reopened.presentation).kind else { unreachable!() };
        assert_eq!(re_chart.plot_area, chart.plot_area, "{name}: plot_area after xlsx save+reopen");
        assert_eq!(re_chart.axes[0].text.font, chart.axes[0].text.font, "{name}: font after xlsx save+reopen");
        assert_eq!(re_chart.axes[0].text.east_asian_font, chart.axes[0].text.east_asian_font, "{name}: ea font after xlsx save+reopen");

        // Also paste into a different-theme PPTX and verify save+reopen preserves both font and plot_area
        let foreign = reopened.source.foreign_chart(&reopened.presentation, first_chart(&reopened.presentation).id).expect("foreign_chart");
        let dest = ibis_formats::open(dest_pptx.clone()).unwrap();
        let mut edited = dest.presentation.clone();
        let mut pasted = first_chart(&reopened.presentation).clone();
        let mut foreign = foreign;
        if !edited.theme_colors.is_empty() {
            pasted.retheme(&edited.theme_colors);
            foreign.chart.retheme(&edited.theme_colors);
        }
        if let ShapeKind::Chart(c) = &mut pasted.kind {
            c.retheme_fonts(edited.theme_fonts.as_ref());
        }
        foreign.chart.retheme_fonts(edited.theme_fonts.as_ref());
        let slide = edited.slides[0].id;
        let id = edited.new_shape_id();
        pasted.id = id;
        dest.source.note_foreign_chart(id, foreign);
        let idx = edited.slides[0].shapes.len();
        edited.apply(Command::InsertShape { slide, shapes: vec![(idx, pasted)] }).unwrap();
        let saved_ppt = dest.source.save(&edited, SaveOptions::default()).expect("save pptx with ods chart");
        let reopened_ppt = ibis_formats::open(saved_ppt).unwrap();
        let ShapeKind::Chart(ppt_chart) = &first_chart(&reopened_ppt.presentation).kind else { unreachable!() };
        assert_eq!(ppt_chart.plot_area, chart.plot_area, "{name}: plot_area preserved in pptx");
        assert_eq!(ppt_chart.axes[0].text.font.as_deref(), Some("Georgia"), "{name}: font preserved in pptx");
        assert_eq!(ppt_chart.axes[0].text.east_asian_font.as_deref(), Some("Meiryo"), "{name}: ea font preserved in pptx");
        assert_eq!(ppt_chart.axes[0].text.font_source, ChartFontSource::Direct, "{name}: direct font source preserved");
    }

    // Theme-inherited ODF chart (no fo:font-family): no <a:latin>/<a:ea> written, follows destination theme on paste
    let ods_theme = make_ods_with_chart("", None, None);
    let xlsx_bytes = ibis_odf::to_ooxml(&ods_theme).expect("ods theme to xlsx").expect("ods");
    let opened = ibis_formats::open(xlsx_bytes).expect("open theme xlsx");
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save theme xlsx");
    let arch = Archive::new(std::sync::Arc::from(saved.as_slice())).unwrap();
    let entry = arch.entries().iter().find(|e| e.name == "xl/charts/chart1.xml").unwrap();
    let chart_xml = String::from_utf8(arch.read(entry).unwrap()).unwrap();
    assert!(!chart_xml.contains("<a:latin"), "theme-inherited ODS chart must not write <a:latin>: {chart_xml}");
    assert!(!chart_xml.contains("<a:ea"), "theme-inherited ODS chart must not write <a:ea>: {chart_xml}");

    let reopened = ibis_formats::open(saved).unwrap();
    let foreign = reopened.source.foreign_chart(&reopened.presentation, first_chart(&reopened.presentation).id).unwrap();
    let dest = ibis_formats::open(dest_pptx).unwrap();
    let mut edited = dest.presentation.clone();
    let mut pasted = first_chart(&reopened.presentation).clone();
    let mut foreign = foreign;
    if !edited.theme_colors.is_empty() {
        pasted.retheme(&edited.theme_colors);
        foreign.chart.retheme(&edited.theme_colors);
    }
    if let ShapeKind::Chart(c) = &mut pasted.kind {
        c.retheme_fonts(edited.theme_fonts.as_ref());
    }
    foreign.chart.retheme_fonts(edited.theme_fonts.as_ref());
    let slide = edited.slides[0].id;
    let id = edited.new_shape_id();
    pasted.id = id;
    dest.source.note_foreign_chart(id, foreign);
    let idx = edited.slides[0].shapes.len();
    edited.apply(Command::InsertShape { slide, shapes: vec![(idx, pasted)] }).unwrap();
    let saved_ppt = dest.source.save(&edited, SaveOptions::default()).expect("save pptx with theme-inherited ods chart");
    let reopened_ppt = ibis_formats::open(saved_ppt).unwrap();
    let ShapeKind::Chart(ppt_chart) = &first_chart(&reopened_ppt.presentation).kind else { unreachable!() };
    assert_eq!(ppt_chart.axes[0].text.font_source, ChartFontSource::Default, "theme-inherited font source stays Default");
    assert_eq!(
        ppt_chart.axes[0].text.font,
        reopened_ppt.presentation.theme_fonts.as_ref().and_then(|f| f.minor.latin.clone()),
        "theme-inherited ODS chart follows destination PPTX theme font"
    );
}

#[test]
fn odp_to_pptx_preserves_outer_and_auto_plot_layout_and_fonts() {
    for (name, plot_attrs, auto_pos, expected_target, expected_xy) in [
        ("odp-no-box", "", None, None, None),
        (
            "odp-outer-manual",
            r#"svg:x="1.5cm" svg:y="1.2cm" svg:width="7cm" svg:height="5.6cm""#,
            Some("false"),
            Some(LayoutTarget::Outer),
            Some((15_000, 15_000)),
        ),
        (
            "odp-outer-auto-pos",
            r#"svg:x="1.5cm" svg:y="1.2cm" svg:width="7cm" svg:height="5.6cm""#,
            Some("true"),
            Some(LayoutTarget::Outer),
            Some((0, 0)),
        ),
    ] {
        let odp = make_odp_with_chart(plot_attrs, auto_pos, Some("Verdana"), Some("Yu Gothic"));
        let pptx_bytes = ibis_odf::odp::to_pptx(&odp).expect("odp to pptx");
        let opened = ibis_formats::open(pptx_bytes).expect("open converted pptx");
        let shape = first_chart(&opened.presentation).clone();
        let ShapeKind::Chart(chart) = &shape.kind else { unreachable!() };
        match expected_target {
            None => assert_eq!(chart.plot_area, None, "{name}: automatic plot_area"),
            Some(target) => {
                let ml = chart.plot_area.expect("{name}: manual plot_area");
                assert_eq!(ml.target, target, "{name}: target");
                assert_eq!((ml.x_mode, ml.y_mode), (LayoutMode::Edge, LayoutMode::Edge), "{name}: modes");
                let (ex, ey) = expected_xy.unwrap();
                assert_eq!((ml.x, ml.y, ml.w, ml.h), (Some(ex), Some(ey), Some(70_000), Some(70_000)), "{name}: rect");
            }
        }
        assert_eq!(chart.axes[0].text.font.as_deref(), Some("Verdana"), "{name}: axis latin font");
        assert_eq!(chart.axes[0].text.east_asian_font.as_deref(), Some("Yu Gothic"), "{name}: axis ea font");

        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save pptx");
        let reopened = ibis_formats::open(saved).expect("reopen pptx");
        let ShapeKind::Chart(re_chart) = &first_chart(&reopened.presentation).kind else { unreachable!() };
        assert_eq!(re_chart.plot_area, chart.plot_area, "{name}: plot_area after pptx save+reopen");
        assert_eq!(re_chart.axes[0].text.font, chart.axes[0].text.font, "{name}: font after pptx save+reopen");
        assert_eq!(re_chart.axes[0].text.east_asian_font, chart.axes[0].text.east_asian_font, "{name}: ea font after pptx save+reopen");
    }
}
