// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A chart (`ibis_doc_model::Chart`) as the `content.xml` of an ODF chart object (`Object N/` of a text document, a presentation or a spreadsheet): `chart:chart` with its class, title, legend, axes, the
//! series with the cell ranges of the local table that holds their numbers, and that table. Written the way LibreOffice writes a chart whose data is in the chart itself (`local-table`).

use std::fmt::Write as _;

use ibis_doc_model::chart::{Chart, ChartType, Grouping};
use ibis_formats::docx_convert::xml_escape;

/// The mimetype of a chart object (the manifest's `Object N/` entry).
pub(crate) const CHART_MIME: &str = "application/vnd.oasis.opendocument.chart";

/// The name of a column of the local table: A, B, … Z, AA, AB, ….
fn column(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s
}

fn class_of(kind: ChartType) -> &'static str {
    match kind {
        ChartType::Bar { .. } => "chart:bar",
        ChartType::Line => "chart:line",
        ChartType::Area => "chart:area",
        ChartType::Radar { .. } => "chart:radar",
        ChartType::Pie { .. } | ChartType::OfPie { .. } => "chart:circle",
        ChartType::Doughnut { .. } => "chart:ring",
        ChartType::Scatter { .. } => "chart:scatter",
        _ => "chart:bar",
    }
}

/// The `content.xml` of the object of `chart`, `width` and `height` in mm.
pub(crate) fn chart_content(chart: &Chart, namespaces: &str, width: &str, height: &str) -> String {
    let series: Vec<&ibis_doc_model::chart::Series> = chart.groups.iter().flat_map(|g| &g.series).collect();
    let first = chart.groups.first();
    let class = first.map_or("chart:bar", |g| class_of(g.kind));
    let rows = series.iter().map(|s| s.values.len().max(s.categories.len())).max().unwrap_or(0);
    let mut out = String::new();
    let _ = write!(out, r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {namespaces} xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" office:version="1.3"><office:automatic-styles/><office:body><office:chart><chart:chart svg:width="{width}" svg:height="{height}" chart:class="{class}">"#);
    if let Some(t) = &chart.title {
        let _ = write!(out, "<chart:title><text:p>{}</text:p></chart:title>", xml_escape(&t.text));
    }
    if chart.legend.is_some() {
        out.push_str(r#"<chart:legend chart:legend-position="end"/>"#);
    }
    let grouping = first.map(|g| g.grouping);
    let horizontal = first.is_some_and(|g| matches!(g.kind, ChartType::Bar { horizontal: true, .. }));
    // The look of the plot and of the value axis are chart styles (ODF 1.3 chapter 11): stacking, bar direction, and the gap and overlap of the bars.
    let mut plot = String::new();
    if matches!(grouping, Some(Grouping::Stacked | Grouping::PercentStacked)) {
        plot.push_str(r#" chart:stacked="true""#);
    }
    if grouping == Some(Grouping::PercentStacked) {
        plot.push_str(r#" chart:percentage="true""#);
    }
    if horizontal {
        plot.push_str(r#" chart:vertical="true""#);
    }
    let mut value_axis = String::new();
    if let Some(ChartType::Bar { gap_width, overlap, .. }) = first.map(|g| &g.kind) {
        let _ = write!(value_axis, r#" chart:gap-width="{gap_width}" chart:overlap="{overlap}""#);
    }
    let styles = format!(r#"<style:style style:name="plot" style:family="chart"><style:chart-properties{plot}/></style:style><style:style style:name="yaxis" style:family="chart"><style:chart-properties{value_axis}/></style:style>"#);
    out = out.replacen("<office:automatic-styles/>", &format!("<office:automatic-styles>{styles}</office:automatic-styles>"), 1);
    let _ = write!(out, r#"<chart:plot-area chart:style-name="plot" chart:data-source-has-labels="both">"#);
    out.push_str(r#"<chart:axis chart:dimension="x" chart:name="primary-x"/>"#);
    out.push_str(r#"<chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="yaxis"/>"#);
    for (i, s) in series.iter().enumerate() {
        let col = column(i + 1);
        let _ = write!(
            out,
            r#"<chart:series chart:values-cell-range-address="local-table.{col}2:{col}{}" chart:label-cell-address="local-table.{col}1" chart:class="{class}"/>"#,
            rows + 1
        );
        let _ = s;
    }
    if rows > 0 {
        let _ = write!(out, r#"<chart:categories table:cell-range-address="local-table.A2:A{}"/>"#, rows + 1);
    }
    out.push_str("</chart:plot-area>");
    out.push_str(r#"<table:table table:name="local-table"><table:table-header-columns><table:table-column/></table:table-header-columns><table:table-columns>"#);
    let _ = write!(out, r#"<table:table-column table:number-columns-repeated="{}"/></table:table-columns><table:table-header-rows><table:table-row><table:table-cell><text:p/></table:table-cell>"#, series.len().max(1));
    for s in &series {
        let _ = write!(out, r#"<table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell>"#, xml_escape(&s.name));
    }
    out.push_str("</table:table-row></table:table-header-rows><table:table-rows>");
    for r in 0..rows {
        let cat = series.iter().find_map(|s| s.categories.get(r)).cloned().unwrap_or_default();
        let _ = write!(out, r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell>"#, xml_escape(&cat));
        for s in &series {
            match s.values.get(r).copied().flatten() {
                Some(v) => {
                    let _ = write!(out, r#"<table:table-cell office:value-type="float" office:value="{}"><text:p>{}</text:p></table:table-cell>"#, v.0, v.0);
                }
                None => out.push_str("<table:table-cell/>"),
            }
        }
        out.push_str("</table:table-row>");
    }
    out.push_str("</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>");
    out
}
