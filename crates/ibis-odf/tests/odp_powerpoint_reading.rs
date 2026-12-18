// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! An `.odp` is read as PowerPoint reads it: the `.pptx` made from a small ODP has what PowerPoint writes when it saves that ODP as
//! `.pptx` (topptx, measured over the corpus of PowerPoint's ODP files; the numbers are in the comments of the code each test covers).
use ibis_ooxml::zip::{EntryMeta, STORED, Writer, crc32};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0""#;

/// An `.odp` of one slide with `styles` (automatic styles) and `body` (the page's objects), and `chart` as `Object 1/content.xml`.
fn odp(styles: &str, body: &str, chart: Option<&str>) -> Vec<u8> {
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:presentation><draw:page draw:name="page1">{body}</draw:page></office:presentation></office:body></office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    if let Some(chart) = chart {
        zip.add("Object 1/content.xml", EntryMeta::new(), chart.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

/// The part `name` of the `.pptx` made from `data`.
fn part(data: &[u8], name: &str) -> String {
    let pptx = ibis_odf::odp_to_pptx(data).expect("the ODP is read");
    let archive = ibis_formats::zip::Archive::new(&pptx).unwrap();
    String::from_utf8(archive.read(name).unwrap().unwrap_or_else(|| panic!("{name} is made"))).unwrap()
}

/// The chart part made from a chart object with `styles` (its automatic styles), `plot` (inside `chart:plot-area`) and `rows` (the body
/// rows of its own table of a category column and one series column).
fn chart_part(styles: &str, plot: &str, rows: &str) -> String {
    let chart = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:bar" svg:width="400pt" svg:height="300pt"><chart:plot-area>{plot}</chart:plot-area><table:table table:name="local-table"><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>S</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-rows>{rows}</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>"#
    );
    let body = r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="3in"><draw:object xlink:href="./Object 1"/></draw:frame>"#;
    part(&odp("", body, Some(&chart)), "ppt/charts/chart1.xml")
}

fn row(category: &str, value: Option<f64>) -> String {
    let cell = value.map_or("<table:table-cell/>".to_string(), |v| format!(r#"<table:table-cell office:value-type="float" office:value="{v}"/>"#));
    format!(r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{category}</text:p></table:table-cell>{cell}</table:table-row>"#)
}

const SERIES: &str = r#"<chart:series chart:class="chart:bar" chart:label-cell-address="local-table.$B$1" chart:values-cell-range-address="local-table.$B$2:.$B$3"/>"#;

/// The `c:catAx` or `c:valAx` element of a chart part.
fn axis<'a>(xml: &'a str, tag: &str) -> &'a str {
    let a = xml.find(&format!("<c:{tag}>")).unwrap_or_else(|| panic!("{tag} in {xml}"));
    let b = xml[a..].find(&format!("</c:{tag}>")).unwrap() + a;
    &xml[a..b]
}

/// T01: an axis whose style says `chart:visible="false"` is deleted (`c:delete val="1"`); a visible one is not.
#[test]
fn an_axis_that_is_not_visible_is_deleted() {
    let styles = r#"<style:style style:family="chart" style:name="X"><style:chart-properties chart:visible="false"/></style:style><style:style style:family="chart" style:name="Y"><style:chart-properties chart:visible="true"/></style:style>"#;
    let plot = format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="X"/><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="Y"/>{SERIES}"#);
    let xml = chart_part(styles, &plot, &(row("A", Some(1.0)) + &row("B", Some(2.0))));
    assert!(axis(&xml, "catAx").contains(r#"<c:delete val="1"/>"#), "{xml}");
    assert!(axis(&xml, "valAx").contains(r#"<c:delete val="0"/>"#), "{xml}");
}

/// T02: an empty cell among a series' values is the value 0 (a point of its own), not a gap.
#[test]
fn an_empty_value_cell_is_zero() {
    let plot = format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{SERIES}"#);
    let xml = chart_part("", &plot, &(row("A", None) + &row("B", Some(2.0))));
    let val = &xml[xml.find("<c:val>").unwrap()..];
    assert!(val.contains(r#"<c:ptCount val="2"/><c:pt idx="0"><c:v>0</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt>"#), "{val}");
}

/// T03: `chart:axis-position="end"` is `c:crosses val="max"`, a number is `c:crossesAt`, `start` stays `autoZero`.
#[test]
fn an_axis_crosses_where_its_position_says() {
    for (position, expected) in [("end", r#"<c:crosses val="max"/>"#), ("5", r#"<c:crossesAt val="5"/>"#), ("start", r#"<c:crosses val="autoZero"/>"#)] {
        let styles = format!(r#"<style:style style:family="chart" style:name="Y"><style:chart-properties chart:axis-position="{position}"/></style:style>"#);
        let plot = format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="Y"/>{SERIES}"#);
        let xml = chart_part(&styles, &plot, &(row("A", Some(1.0)) + &row("B", Some(2.0))));
        assert!(axis(&xml, "valAx").contains(expected), "{position}: {xml}");
        assert!(axis(&xml, "catAx").contains(r#"<c:crosses val="autoZero"/>"#), "{position}: {xml}");
    }
}

/// T04: an axis's number format whose style maps its positive section (`style:map value()>=0`) keeps that section: the code has both.
#[test]
fn an_axis_number_format_keeps_its_mapped_section() {
    let styles = r#"<number:number-style style:name="NP"><number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/><number:text> pts</number:text></number:number-style><number:number-style style:name="N"><number:text>-</number:text><number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/><number:text> pts</number:text><style:map style:condition="value()&gt;=0" style:apply-style-name="NP"/></number:number-style><style:style style:family="chart" style:name="Y" style:data-style-name="N"><style:chart-properties chart:link-data-style-to-source="false"/></style:style>"#;
    let plot = format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="Y"/>{SERIES}"#);
    let xml = chart_part(styles, &plot, &(row("A", Some(1.0)) + &row("B", Some(2.0))));
    assert!(axis(&xml, "valAx").contains(r##"formatCode="#,##0&quot; pts&quot;;-#,##0&quot; pts&quot;""##), "{xml}");
}

/// T05: a table cell whose style writes top to bottom (`style:writing-mode="tb-rl"`) is a vertical cell; another cell is not.
#[test]
fn a_table_cell_written_top_to_bottom_is_vertical() {
    let styles = r#"<style:style style:family="table-cell" style:name="V"><style:paragraph-properties style:writing-mode="tb-rl"/></style:style><style:style style:family="table-cell" style:name="H"><style:paragraph-properties style:writing-mode="lr-tb"/></style:style>"#;
    let body = r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="1in"><table:table><table:table-column/><table:table-column/><table:table-row><table:table-cell table:style-name="V"><text:p>A</text:p></table:table-cell><table:table-cell table:style-name="H"><text:p>B</text:p></table:table-cell></table:table-row></table:table></draw:frame>"#;
    let xml = part(&odp(styles, body, None), "ppt/slides/slide1.xml");
    let cells: Vec<&str> = xml.match_indices("<a:tcPr").map(|(i, _)| &xml[i..i + xml[i..].find('>').unwrap()]).collect();
    assert_eq!(cells.len(), 2, "{xml}");
    assert!(cells[0].contains(r#"vert="eaVert""#), "{xml}");
    assert!(!cells[1].contains("vert="), "{xml}");
}

/// T06: a paragraph style's tab stops are the paragraph's `a:tabLst`, each with its position (from the paragraph's left margin) and alignment.
#[test]
fn a_paragraphs_tab_stops_are_its_tab_list() {
    let styles = r#"<style:style style:family="paragraph" style:name="P"><style:paragraph-properties><style:tab-stops><style:tab-stop style:position="0.5in"/><style:tab-stop style:position="2in" style:type="right"/><style:tab-stop style:position="3in" style:type="center"/></style:tab-stops></style:paragraph-properties></style:style>"#;
    let body = r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="1in"><draw:text-box><text:p text:style-name="P">A<text:tab/>B</text:p></draw:text-box></draw:frame>"#;
    let xml = part(&odp(styles, body, None), "ppt/slides/slide1.xml");
    assert!(xml.contains(r#"<a:tabLst><a:tab pos="457200" algn="l"/><a:tab pos="1828800" algn="r"/><a:tab pos="2743200" algn="ctr"/></a:tabLst>"#), "{xml}");
    // A position is measured from the paragraph's left margin, `a:tab pos` from the box: a margin of 0.25in adds 228600 EMU.
    let styles = styles.replace("<style:paragraph-properties>", r#"<style:paragraph-properties fo:margin-left="0.25in">"#);
    let xml = part(&odp(&styles, body, None), "ppt/slides/slide1.xml");
    assert!(xml.contains(r#"marL="228600""#), "{xml}");
    assert!(xml.contains(r#"<a:tabLst><a:tab pos="685800" algn="l"/><a:tab pos="2057400" algn="r"/><a:tab pos="2971800" algn="ctr"/></a:tabLst>"#), "{xml}");
}

/// T07: a custom shape mirrored one way only is turned the other way (`rot` is 360 degrees minus the angle); one mirrored both ways or not
/// at all keeps the angle.
#[test]
fn a_shape_mirrored_one_way_turns_the_other_way() {
    // rotate(-0.5235987756) turns 30 degrees clockwise, rot 1800000.
    let shape = |mirrors: &str| {
        format!(
            r#"<draw:custom-shape svg:width="2in" svg:height="1in" draw:transform="translate(-1in -0.5in) rotate(-0.5235987756) translate(3in 2in)"><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"{mirrors}/></draw:custom-shape>"#
        )
    };
    let rot = |mirrors: &str| -> String {
        let xml = part(&odp("", &shape(mirrors), None), "ppt/slides/slide1.xml");
        let shape = xml.find("<p:sp>").unwrap_or_else(|| panic!("{xml}"));
        let at = xml[shape..].find("<a:xfrm").unwrap() + shape;
        xml[at..at + xml[at..].find('>').unwrap()].to_string()
    };
    assert!(rot("").contains(r#"rot="1800000""#), "{}", rot(""));
    assert!(rot(r#" draw:mirror-horizontal="true""#).contains(r#"rot="19800000" flipH="1""#), "{}", rot(r#" draw:mirror-horizontal="true""#));
    assert!(rot(r#" draw:mirror-vertical="true""#).contains(r#"rot="19800000" flipV="1""#), "{}", rot(r#" draw:mirror-vertical="true""#));
    let both = rot(r#" draw:mirror-horizontal="true" draw:mirror-vertical="true""#);
    assert!(both.contains(r#"rot="1800000" flipH="1" flipV="1""#), "{both}");
}

/// T08: a shape mirrored one way and turned is written back as PowerPoint writes it, so that it reads back with the same turn and mirror
/// (the writer's angle is the reader's negative for such a shape), to within 0.001 degree (the angle is written rounded).
#[test]
fn a_shape_mirrored_one_way_reads_back_with_its_turn() {
    for mirrors in [r#" draw:mirror-horizontal="true""#, r#" draw:mirror-vertical="true""#, r#" draw:mirror-horizontal="true" draw:mirror-vertical="true""#, ""] {
        let shape = format!(
            r#"<draw:custom-shape svg:width="2in" svg:height="1in" draw:transform="translate(-1in -0.5in) rotate(-0.5235987756) translate(3in 2in)"><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"{mirrors}/></draw:custom-shape>"#
        );
        let first = ibis_odf::read(&odp("", &shape, None)).expect("read");
        let back = ibis_odf::read(&ibis_odf::write_odp(&first).expect("written")).expect("read back");
        let key = |p: &ibis_doc_model::Presentation| p.slides[0].shapes.iter().map(|s| (s.rotation, s.flip_h, s.flip_v)).collect::<Vec<_>>();
        let (a, b) = (key(&first), key(&back));
        assert_eq!(a.len(), 1, "{mirrors}: {a:?}");
        assert_eq!(b.len(), 1, "{mirrors}: {b:?}");
        assert!((a[0].0 - b[0].0).abs() <= 60 && a[0].1 == b[0].1 && a[0].2 == b[0].2, "{mirrors}: {a:?} -> {b:?}");
    }
}

/// T09: an ODP is read for the UI language: its theme's Latin typefaces are 游ゴシック for Japanese (the reading of the Japanese PowerPoint),
/// and a new presentation's for another language (Calibri for Polish and English), through every way in (`to_ooxml_for_locale`,
/// `read_for_locale`, `open_for_locale`). Without a language it is Japanese, as a new file is.
#[test]
fn an_odp_is_read_for_the_ui_language() {
    let data = odp("", r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="1in"><draw:text-box><text:p>A</text:p></draw:text-box></draw:frame>"#, None);
    let minor = |pptx: &[u8]| {
        let archive = ibis_formats::zip::Archive::new(pptx).unwrap();
        let theme = String::from_utf8(archive.read("ppt/theme/theme1.xml").unwrap().unwrap()).unwrap();
        let minor = &theme[theme.find("<a:minorFont>").unwrap()..];
        minor[minor.find(r#"<a:latin typeface=""#).unwrap() + r#"<a:latin typeface=""#.len()..].split('"').next().unwrap().to_string()
    };
    assert_eq!(minor(&ibis_odf::to_ooxml_for_locale(&data, "ja").unwrap().unwrap()), "游ゴシック");
    assert_eq!(minor(&ibis_odf::to_ooxml(&data).unwrap().unwrap()), "游ゴシック");
    for locale in ["pl", "en-US"] {
        assert_eq!(minor(&ibis_odf::to_ooxml_for_locale(&data, locale).unwrap().unwrap()), "Calibri", "{locale}");
    }
    let latin = |p: &ibis_doc_model::Presentation| p.theme_fonts.as_ref().and_then(|f| f.minor.latin.clone());
    assert_eq!(latin(&ibis_odf::read_for_locale(&data, "ja").unwrap()).as_deref(), Some("游ゴシック"));
    assert_eq!(latin(&ibis_odf::read_for_locale(&data, "pl").unwrap()).as_deref(), Some("Calibri"));
    assert!(ibis_odf::open_for_locale(data.clone(), "pl").is_ok());
}

/// T10: `chart:axis-label-position` outside-start is `c:tickLblPos low`, outside-end is `high`, near-axis stays `nextTo`.
#[test]
fn an_axis_label_position_is_the_tick_label_position() {
    let styles = r#"<style:style style:family="chart" style:name="X"><style:chart-properties chart:axis-label-position="outside-start"/></style:style><style:style style:family="chart" style:name="Y"><style:chart-properties chart:axis-label-position="outside-end"/></style:style><style:style style:family="chart" style:name="N"><style:chart-properties chart:axis-label-position="near-axis"/></style:style>"#;
    let rows = row("A", Some(1.0)) + &row("B", Some(2.0));
    let xml = chart_part(styles, &format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="X"/><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="Y"/>{SERIES}"#), &rows);
    assert!(axis(&xml, "catAx").contains(r#"<c:tickLblPos val="low"/>"#), "{xml}");
    assert!(axis(&xml, "valAx").contains(r#"<c:tickLblPos val="high"/>"#), "{xml}");
    let xml = chart_part(styles, &format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="N"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{SERIES}"#), &rows);
    assert!(axis(&xml, "catAx").contains(r#"<c:tickLblPos val="nextTo"/>"#), "{xml}");
}

/// T11: a linear regression curve of a series is its `c:trendline` (type linear, the curve's line, equation and R² as the curve says),
/// before the series' values as CT_Ser orders it; a series without one has none.
#[test]
fn a_regression_curve_is_a_trendline() {
    let styles = r##"<style:style style:family="chart" style:name="T"><style:chart-properties chart:regression-type="linear"/><style:graphic-properties draw:stroke="dash" svg:stroke-width="0.03125in" svg:stroke-color="#385723" svg:stroke-linecap="round"/></style:style>"##;
    let series = r#"<chart:series chart:class="chart:bar" chart:label-cell-address="local-table.$B$1" chart:values-cell-range-address="local-table.$B$2:.$B$3"><chart:regression-curve chart:style-name="T"><chart:equation chart:display-equation="false" chart:display-r-square="true"/></chart:regression-curve></chart:series>"#;
    let rows = row("A", Some(1.0)) + &row("B", Some(2.0));
    let xml = chart_part(styles, &format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{series}"#), &rows);
    let trend = r#"<c:trendline><c:spPr><a:ln w="28575" cap="rnd"><a:solidFill><a:srgbClr val="385723"/></a:solidFill></a:ln></c:spPr><c:trendlineType val="linear"/><c:dispRSqr val="1"/><c:dispEq val="0"/></c:trendline>"#;
    let at = xml.find(trend).unwrap_or_else(|| panic!("{xml}"));
    assert!(at < xml.find("<c:val>").unwrap(), "{xml}");
    let xml = chart_part("", &format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{SERIES}"#), &rows);
    assert!(!xml.contains("<c:trendline>"), "{xml}");
}

/// T12: on the first page the tables are drawn above every other object (after them in the shape tree), as PowerPoint reads an ODP; on
/// another page the objects keep the ODP's order.
#[test]
fn the_tables_of_the_first_page_are_drawn_last() {
    let page = |n: u8| {
        format!(
            r#"<draw:frame draw:name="Table{n}" svg:x="1in" svg:y="1in" svg:width="4in" svg:height="2in"><table:table><table:table-column/><table:table-row><table:table-cell><text:p>T</text:p></table:table-cell></table:table-row></table:table></draw:frame><draw:custom-shape draw:name="Rect{n}" svg:x="2in" svg:y="1.5in" svg:width="2in" svg:height="1in"><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"/></draw:custom-shape>"#
        )
    };
    let body = format!(r#"{}</draw:page><draw:page draw:name="page2">{}"#, page(1), page(2));
    let data = odp("", &body, None);
    let first = part(&data, "ppt/slides/slide1.xml");
    let second = part(&data, "ppt/slides/slide2.xml");
    assert!(first.find("<p:sp>").unwrap() < first.find("<p:graphicFrame>").unwrap(), "{first}");
    assert!(second.find("<p:graphicFrame>").unwrap() < second.find("<p:sp>").unwrap(), "{second}");
}

/// T13: a table row of `0.01in` (PowerPoint's writing of a row of height 0) is `a:tr h="0"`; another height is kept.
#[test]
fn a_row_of_a_hundredth_inch_is_a_row_of_height_zero() {
    let styles = r#"<style:style style:family="table-row" style:name="R0"><style:table-row-properties style:row-height="0.01in"/></style:style><style:style style:family="table-row" style:name="R1"><style:table-row-properties style:row-height="0.04in"/></style:style>"#;
    let body = r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="2in"><table:table><table:table-column/><table:table-row table:style-name="R0"><table:table-cell><text:p>A</text:p></table:table-cell></table:table-row><table:table-row table:style-name="R1"><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table></draw:frame>"#;
    let slide = part(&odp(styles, body, None), "ppt/slides/slide1.xml");
    assert!(slide.contains(r#"<a:tr h="0">"#), "{slide}");
    assert!(slide.contains(r#"<a:tr h="36576">"#), "{slide}");
}

/// T14: a custom shape drawn from a path none of whose paths ends closed (`Z` before `N`) is not filled, though its style fills it; a
/// path that ends closed is filled.
#[test]
fn a_shape_of_open_paths_is_not_filled() {
    let styles = r##"<style:style style:family="graphic" style:name="G"><style:graphic-properties draw:fill="solid" draw:fill-color="#383838" draw:stroke="none"/></style:style>"##;
    let shape = |path: &str| {
        format!(
            r#"<draw:custom-shape draw:style-name="G" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="non-primitive" draw:enhanced-path="{path}"><draw:equation draw:name="f0" draw:formula="width"/></draw:enhanced-geometry></draw:custom-shape>"#
        )
    };
    let open = part(&odp(styles, &shape("M 0 0 L 21600 0 21600 21600 Z M 100 100 L ?f0 200 300 300 N"), None), "ppt/slides/slide1.xml");
    assert!(open.contains("</a:custGeom><a:noFill/>"), "{open}");
    let closed = part(&odp(styles, &shape("M 0 0 L ?f0 0 21600 21600 Z N"), None), "ppt/slides/slide1.xml");
    assert!(closed.contains(r#"</a:custGeom><a:solidFill><a:srgbClr val="383838"/>"#), "{closed}");
}

/// A 1 x 1 PNG.
const PNG: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// T15: the fill of a picture's frame is the picture's fill (behind its transparent parts), and `style:mirror="horizontal"` turns the
/// picture over left to right (`flipH`).
#[test]
fn a_picture_frame_keeps_its_fill_and_mirror() {
    let styles = r##"<style:style style:family="graphic" style:name="P"><style:graphic-properties draw:fill="solid" draw:fill-color="#ffffff" draw:stroke="none" style:mirror="horizontal"/></style:style>"##;
    let body = r#"<draw:frame draw:style-name="P" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:presentation><draw:page draw:name="page1">{body}</draw:page></office:presentation></office:body></office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("Pictures/a.png", EntryMeta::new(), &PNG).unwrap();
    let slide = part(&zip.finish().unwrap(), "ppt/slides/slide1.xml");
    let pic = &slide[slide.find("<p:pic>").unwrap_or_else(|| panic!("{slide}"))..];
    assert!(pic.contains(r#"</a:prstGeom><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>"#), "{pic}");
    assert!(pic.contains(r#"<a:xfrm flipH="1">"#), "{pic}");
}

/// T16: the page layout's `style:first-page-number` is the presentation's `firstSlideNum`.
#[test]
fn the_first_page_number_is_the_first_slide_number() {
    let styles = r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3"><office:automatic-styles><style:page-layout style:name="PL"><style:page-layout-properties fo:page-width="10in" fo:page-height="7.5in" style:first-page-number="0"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PL"/></office:master-styles></office:document-styles>"#;
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:body><office:presentation><draw:page draw:name="page1" draw:master-page-name="M"/></office:presentation></office:body></office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("styles.xml", EntryMeta::new(), styles.as_bytes()).unwrap();
    let presentation = part(&zip.finish().unwrap(), "ppt/presentation.xml");
    assert!(presentation.contains(r#" firstSlideNum="0""#), "{presentation}");
}

/// T17: an ODP written back (`odp_write`) keeps the first slide number and a picture turned over.
#[test]
fn the_first_number_and_a_mirrored_picture_are_written_back() {
    let styles = r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3"><office:automatic-styles><style:page-layout style:name="PL"><style:page-layout-properties fo:page-width="10in" fo:page-height="7.5in" style:first-page-number="0"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PL"/></office:master-styles></office:document-styles>"#;
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles><style:style style:family="graphic" style:name="P"><style:graphic-properties draw:fill="none" style:mirror="horizontal"/></style:style></office:automatic-styles><office:body><office:presentation><draw:page draw:name="page1" draw:master-page-name="M"><draw:frame draw:style-name="P" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/a.png"/></draw:frame></draw:page></office:presentation></office:body></office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("styles.xml", EntryMeta::new(), styles.as_bytes()).unwrap();
    zip.add("Pictures/a.png", EntryMeta::new(), &PNG).unwrap();
    let first = ibis_odf::read(&zip.finish().unwrap()).expect("read");
    let flipped = |p: &ibis_doc_model::Presentation| p.slides[0].shapes.iter().filter(|s| matches!(s.kind, ibis_doc_model::ShapeKind::Picture(_))).map(|s| s.flip_h).collect::<Vec<_>>();
    assert_eq!((first.first_slide_number, flipped(&first)), (0, vec![true]));
    let back = ibis_odf::read(&ibis_odf::write_odp(&first).expect("written")).expect("read back");
    assert_eq!((back.first_slide_number, flipped(&back)), (0, vec![true]));
}

/// T18: a shape on a layer that is not displayed (`draw:display="none"`) is hidden; one on a displayed layer is not.
#[test]
fn a_shape_on_a_layer_not_displayed_is_hidden() {
    let styles = r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" office:version="1.3"><office:master-styles><draw:layer-set><draw:layer draw:name="layout"/><draw:layer draw:name="Invisible" draw:display="none"/></draw:layer-set></office:master-styles></office:document-styles>"#;
    let shape = |name: &str, layer: &str| {
        format!(r#"<draw:frame draw:name="{name}" draw:layer="{layer}" svg:x="1in" svg:y="1in" svg:width="2in" svg:height="1in"><draw:text-box><text:p>{name}</text:p></draw:text-box></draw:frame>"#)
    };
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:body><office:presentation><draw:page draw:name="page1">{}{}</draw:page></office:presentation></office:body></office:document-content>"#,
        shape("Shown", "layout"),
        shape("Gone", "Invisible")
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("styles.xml", EntryMeta::new(), styles.as_bytes()).unwrap();
    let slide = part(&zip.finish().unwrap(), "ppt/slides/slide1.xml");
    assert!(slide.contains(r#"name="Gone" hidden="1""#), "{slide}");
    assert!(slide.contains(r#"name="Shown"/>"#) || slide.contains(r#"name="Shown">"#), "{slide}");
}

/// T19: a picture's colour mode, contrast and luminance are the effects of its `a:blip`: `mono` is `a:biLevel`, `greyscale` `a:grayscl`,
/// and a contrast or luminance of X% `a:lum` of X x 1,000; a picture without them has none.
#[test]
fn a_pictures_colour_mode_and_contrast_are_blip_effects() {
    let styles = r#"<style:style style:family="graphic" style:name="M"><style:graphic-properties draw:color-mode="mono" draw:contrast="40%" draw:image-opacity="50%"/></style:style><style:style style:family="graphic" style:name="G"><style:graphic-properties draw:color-mode="greyscale" draw:luminance="-6%"/></style:style><style:style style:family="graphic" style:name="S"><style:graphic-properties draw:color-mode="standard" draw:contrast="0%"/></style:style>"#;
    let frame = |style: &str| format!(r#"<draw:frame draw:style-name="{style}" svg:x="1in" svg:y="1in" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#);
    let content = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:presentation><draw:page draw:name="page1">{}{}{}</draw:page></office:presentation></office:body></office:document-content>"#,
        frame("M"),
        frame("G"),
        frame("S")
    );
    let mut zip = Writer::new();
    let mime = b"application/vnd.oasis.opendocument.presentation";
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add("Pictures/a.png", EntryMeta::new(), &PNG).unwrap();
    let slide = part(&zip.finish().unwrap(), "ppt/slides/slide1.xml");
    let blips: Vec<&str> = slide.split("<a:blip ").skip(1).map(|b| &b[..b.find("</p:blipFill>").unwrap()]).collect();
    assert_eq!(blips.len(), 3, "{slide}");
    assert!(blips[0].contains(r#"<a:alphaModFix amt="50000"/><a:biLevel thresh="50000"/><a:lum contrast="40000"/></a:blip>"#), "{}", blips[0]);
    assert!(blips[1].contains(r#"><a:grayscl/><a:lum bright="-6000"/></a:blip>"#), "{}", blips[1]);
    assert!(blips[2].starts_with(r#"r:embed="rId"#) && blips[2].contains("\"/>") && !blips[2].contains("</a:blip>"), "{}", blips[2]);
}

/// The chart part made from a line chart object with `styles`, `plot` and two series columns (B and C) of `rows`.
fn line_chart_part(styles: &str, plot: &str, rows: &str) -> String {
    let chart = format!(
        r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:line" svg:width="400pt" svg:height="300pt"><chart:plot-area>{plot}</chart:plot-area><table:table table:name="local-table"><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>S</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>T</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-rows>{rows}</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>"#
    );
    let body = r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="3in"><draw:object xlink:href="./Object 1"/></draw:frame>"#;
    part(&odp("", body, Some(&chart)), "ppt/charts/chart1.xml")
}

fn row2(category: &str, a: f64, b: f64) -> String {
    format!(r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{category}</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="{a}"/><table:table-cell office:value-type="float" office:value="{b}"/></table:table-row>"#)
}

/// T20: a series' named symbol is its `c:marker` of that symbol and size (a square of 0.06944in is size 5), and an automatic symbol is no
/// `c:marker` (the chart's automatic marker).
#[test]
fn a_series_symbol_is_its_marker() {
    let styles = r#"<style:style style:family="chart" style:name="Q"><style:chart-properties chart:symbol-type="named-symbol" chart:symbol-name="square" chart:symbol-width="0.06944in" chart:symbol-height="0.06944in"/></style:style><style:style style:family="chart" style:name="A"><style:chart-properties chart:symbol-type="automatic"/></style:style>"#;
    let series = r#"<chart:series chart:class="chart:line" chart:style-name="Q" chart:label-cell-address="local-table.$B$1" chart:values-cell-range-address="local-table.$B$2:.$B$3"/><chart:series chart:class="chart:line" chart:style-name="A" chart:label-cell-address="local-table.$C$1" chart:values-cell-range-address="local-table.$C$2:.$C$3"/>"#;
    let rows = row2("A", 1.0, 3.0) + &row2("B", 2.0, 4.0);
    let xml = line_chart_part(styles, &format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{series}"#), &rows);
    let sers: Vec<&str> = xml.split("<c:ser>").skip(1).map(|s| &s[..s.find("</c:ser>").unwrap()]).collect();
    assert_eq!(sers.len(), 2, "{xml}");
    assert!(sers[0].contains(r#"<c:marker><c:symbol val="square"/><c:size val="5"/>"#), "{}", sers[0]);
    assert!(!sers[1].contains("<c:marker>"), "{}", sers[1]);
}

/// T21: an upright y axis at `chart:axis-position="end"` is at the right (`c:axPos r`, crossing at the maximum), and a secondary y axis
/// at `start` is at the left, crossing automatically.
#[test]
fn a_y_axis_is_on_the_side_its_position_says() {
    let styles = r#"<style:style style:family="chart" style:name="E"><style:chart-properties chart:axis-position="end"/></style:style><style:style style:family="chart" style:name="S"><style:chart-properties chart:axis-position="start"/></style:style>"#;
    let series = r#"<chart:series chart:class="chart:line" chart:attached-axis="primary-y" chart:label-cell-address="local-table.$B$1" chart:values-cell-range-address="local-table.$B$2:.$B$3"/><chart:series chart:class="chart:line" chart:attached-axis="secondary-y" chart:label-cell-address="local-table.$C$1" chart:values-cell-range-address="local-table.$C$2:.$C$3"/>"#;
    let rows = row2("A", 1.0, 300.0) + &row2("B", 2.0, 400.0);
    let plot = format!(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="E"/><chart:axis chart:dimension="y" chart:name="secondary-y" chart:style-name="S"/>{series}"#);
    let xml = line_chart_part(styles, &plot, &rows);
    let vals: Vec<&str> = xml.split("<c:valAx>").skip(1).map(|s| &s[..s.find("</c:valAx>").unwrap()]).collect();
    assert_eq!(vals.len(), 2, "{xml}");
    assert!(vals[0].contains(r#"<c:axPos val="r"/>"#) && vals[0].contains(r#"<c:crosses val="max"/>"#), "{}", vals[0]);
    assert!(vals[1].contains(r#"<c:axPos val="l"/>"#) && vals[1].contains(r#"<c:crosses val="autoZero"/>"#), "{}", vals[1]);
}

/// ODP-41 (1): a table cell with no `fo:border` is drawn by PowerPoint with a black line of 1 pt on each edge that nothing states, with a table template or
/// without one, filled or not; an edge the cell states keeps its own line. PowerPoint's PDFs and topptx of five such ODPs (`tasks/scratch/odptbl/mk.py`, the public
/// `test/editing/pptx-plan.odp` with a 3 x 3 table: no style, a filled cell style, a template with a body fill, `fo:border-bottom` 0.06pt #c00000 only, and the
/// template with transparent cells): every unstated edge was a black stroke of 1 pt, and topptx wrote those cells with an empty `a:tcPr`.
#[test]
fn a_table_cell_without_borders_has_powerpoints_thin_black_lines() {
    let edges_of = |styles: &str, table_attrs: &str, cell_style: &str| {
        let cell = |t: &str| format!(r#"<table:table-cell{cell_style}><text:p>{t}</text:p></table:table-cell>"#);
        let rows: String = (0..2).map(|r| format!("<table:table-row>{}{}</table:table-row>", cell(&format!("r{r}a")), cell(&format!("r{r}b")))).collect();
        let body = format!(
            r#"<draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="1in"><table:table{table_attrs}><table:table-column/><table:table-column/>{rows}</table:table></draw:frame>"#
        );
        let pptx = ibis_odf::odp_to_pptx(&odp(styles, &body, None)).expect("the ODP is read");
        let p = ibis_formats::read(&pptx).expect("the PPTX is read");
        let table = p.slides[0]
            .shapes
            .iter()
            .find_map(|s| match &s.kind {
                ibis_doc_model::ShapeKind::Table(t) => Some(t.clone()),
                _ => None,
            })
            .expect("a table");
        table.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.borders.clone()).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let black = |e: &Option<ibis_doc_model::Stroke>| e.as_ref().is_some_and(|s| s.color.rgb.0 == 0x000000 && s.width == 12_700);
    let fill = r##"<style:style style:family="table-cell" style:name="F"><style:table-cell-properties fo:background-color="#dde8f5"/></style:style>"##;
    for (case, styles, attrs, style) in [("no style", "", "", ""), ("filled", fill, "", r#" table:style-name="F""#), ("a template", "", r#" table:template-name="tmpl1" table:use-first-row-styles="true""#, "")] {
        for b in edges_of(styles, attrs, style) {
            for e in [&b.left, &b.right, &b.top, &b.bottom] {
                assert!(black(e), "{case}: every edge is PowerPoint's black 1 pt line, got {e:?}");
            }
        }
    }
    let bottom = r#"<style:style style:family="table-cell" style:name="B"><style:table-cell-properties fo:border-bottom="0.06pt solid #c00000"/></style:style>"#;
    for (i, b) in edges_of(bottom, "", r#" table:style-name="B""#).into_iter().enumerate() {
        assert!(black(&b.left) && black(&b.right), "the unstated edges are black: {b:?}");
        // The second row's top is the first row's bottom (PowerPoint draws the upper cell's `a:lnB` there, `table_style_edges.rs`).
        if i < 2 {
            assert!(black(&b.top), "the unstated top is black: {b:?}");
        } else {
            assert_eq!(b.top.as_ref().map(|s| s.color.rgb.0), Some(0xC00000), "the edge under the first row is its bottom");
        }
        assert_eq!(b.bottom.as_ref().map(|s| s.color.rgb.0), Some(0xC00000), "the stated bottom keeps its own colour");
    }
}
