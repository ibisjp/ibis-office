// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The new chart kinds (`cx:chartSpace`, "chartEx": waterfall, histogram,
//! Pareto, …) read as [`Chart`].
//!
//! A kind that Excel can also draw with the old chart parts is turned into
//! the equivalent `c:chartSpace` (a waterfall is a stacked column chart whose
//! first series is invisible) and read by the ordinary chart reader, so the
//! axes, the legend, the title and the labels are drawn by the one code. The
//! package keeps the original part; this only builds the model to draw.

use ibis_doc_model::Chart;
use roxmltree::Node;

use crate::theme::Colors;
use crate::xml::{attr, child, children, elements};

pub(crate) const CX_NS: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";

/// Whether `space` is a `cx:chartSpace`.
pub(crate) fn is_chart_ex(space: Node) -> bool {
    space.tag_name().namespace() == Some(CX_NS)
}

/// Remove `<cx:geoCache>...</cx:geoCache>` (or `<geoCache>...</geoCache>`) payloads before XML parsing.
/// Bing's proprietary binary cache can exceed 9 MB; we never parse or reuse it (K0242 S10), while the
/// ZIP `Package` retains the untouched original part for lossless roundtrip saving.
pub(crate) fn strip_geo_cache(xml: &str) -> std::borrow::Cow<'_, str> {
    if !xml.contains("geoCache") {
        return std::borrow::Cow::Borrowed(xml);
    }
    // limit-ok: pre-allocation capped at 64 KiB; large geoCache payloads are skipped rather than copied.
    let mut out = String::with_capacity(xml.len().min(64 * 1024));
    let mut rest = xml;
    while let Some(pos) = rest.find("geoCache") {
        let Some(open) = rest[..pos].rfind('<') else {
            out.push_str(&rest[..pos + 8]);
            rest = &rest[pos + 8..];
            continue;
        };
        let prefix = &rest[open + 1..pos];
        let valid_tag = prefix.is_empty()
            || (prefix.ends_with(':') && prefix[..prefix.len() - 1].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        let after = rest[pos + 8..].chars().next();
        let valid_delim = matches!(after, Some('>' | '/' | ' ' | '\t' | '\r' | '\n'));
        if !valid_tag || !valid_delim {
            out.push_str(&rest[..pos + 8]);
            rest = &rest[pos + 8..];
            continue;
        }
        out.push_str(&rest[..open]);
        let tag_body = &rest[open..];
        let Some(gt) = tag_body.find('>') else {
            // Malformed unclosed tag: keep remainder safely.
            out.push_str(tag_body);
            rest = "";
            break;
        };
        if tag_body[..gt].ends_with('/') {
            rest = &tag_body[gt + 1..];
            continue;
        }
        let close_tag = format!("</{prefix}geoCache>");
        if let Some(close_pos) = tag_body[gt + 1..].find(&close_tag) {
            rest = &tag_body[gt + 1 + close_pos + close_tag.len()..];
        } else {
            out.push_str(tag_body);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// One data dimension (`cx:strDim` / `cx:numDim`): its points in order.
struct Dim {
    kind: String,
    format: Option<String>,
    points: Vec<Option<String>>,
    /// Every level of a hierarchy (`cx:lvl`, the finest first), by point index.
    levels: Vec<Vec<Option<String>>>,
}

fn dims(data: Node) -> Vec<Dim> {
    elements(data)
        .filter(|n| matches!(n.tag_name().name(), "strDim" | "numDim"))
        .map(|d| {
            let kind = attr(d, "type").unwrap_or("").to_string();
            let read_level = |lvl: Node| {
                let count = attr(lvl, "ptCount").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(crate::chart::MAX_CACHE_POINTS);
                let mut points = vec![None; count];
                for pt in children(lvl, "pt") {
                    let idx = attr(pt, "idx").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                    if idx >= crate::chart::MAX_CACHE_POINTS {
                        continue;
                    }
                    if idx >= points.len() {
                        points.resize(idx + 1, None);
                    }
                    points[idx] = pt.text().map(str::to_string);
                }
                points
            };
            let levels: Vec<Vec<Option<String>>> = children(d, "lvl").map(read_level).collect();
            let lvl = child(d, "lvl");
            Dim { kind, format: lvl.and_then(|l| attr(l, "formatCode")).map(str::to_string), points: levels.first().cloned().unwrap_or_default(), levels }
        })
        .collect()
}

/// The `a:solidFill` of a `cx:spPr` of `node` (a series or a data point), as the source writes it.
fn own_fill(node: Node) -> Option<String> {
    let solid = child(node, "spPr").and_then(|s| child(s, "solidFill"))?;
    Some(solid.document().input_text()[solid.range()].to_string())
}

/// The colour of that fill.
fn own_color(node: Node, colors: &Colors) -> Option<ibis_doc_model::Color> {
    let solid = child(node, "spPr").and_then(|s| child(s, "solidFill"))?;
    colors.in_parent(solid, None)
}

/// The owner of each point of a waterfall (0 an increase, 1 a decrease, 2 a total): a point of the totals (`subtotals`) is a total,
/// the others increase or decrease by the sign of their value.
pub(crate) fn waterfall_roles(values: &[Option<f64>], subtotals: &[usize]) -> Vec<Option<usize>> {
    values.iter().enumerate().map(|(i, v)| v.map(|v| if subtotals.contains(&i) { 2 } else if v >= 0.0 { 0 } else { 1 })).collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The children of `node`, as the source writes them.
fn inner(node: Node) -> String {
    let text = node.document().input_text();
    elements(node).map(|n| &text[n.range()]).collect()
}

fn is_japanese(texts: &[&str]) -> bool {
    texts.iter().any(|t| t.chars().any(|c| c as u32 >= 0x3040))
}

/// Read `space` (`cx:chartSpace`) as a chart; `None` for a kind not drawn yet.
pub(crate) fn read(space: Node, colors: &Colors, legacy_border: bool) -> Option<Chart> {
    read_ex(space, colors, legacy_border)
}

fn read_ex(space: Node, colors: &Colors, legacy_border: bool) -> Option<Chart> {
    let chart = child(space, "chart")?;
    let plot = child(chart, "plotArea")?;
    let region = child(plot, "plotAreaRegion")?;
    let series = child(region, "series")?;
    let data_id = child(series, "dataId").and_then(|d| attr(d, "val")).unwrap_or("0");
    let data = child(space, "chartData")
        .and_then(|d| children(d, "data").find(|n| attr(*n, "id") == Some(data_id)).or_else(|| child(d, "data")))?;
    let dims = dims(data);
    // A Pareto chart is columns with a `paretoLine` series beside them.
    let layout = if children(region, "series").any(|s| attr(s, "layoutId") == Some("paretoLine")) { "pareto" } else { attr(series, "layoutId")? };
    let stagger = matches!(layout, "clusteredColumn" | "pareto");
    let mut ex = None;
    let xml = match layout {
        "boxWhisker" => {
            let (xml, boxes, flags) = box_whisker(chart, plot, series, &dims)?;
            ex = Some(ibis_doc_model::ChartEx::Box { boxes, fill: ibis_doc_model::Fill::Solid(own_color(series, colors).unwrap_or_else(|| colors.named("accent1"))), mean_marker: flags.0, mean_line: flags.1, outliers: flags.2 });
            xml
        }
        "treemap" | "sunburst" => {
            let overlapping = child(series, "layoutPr").and_then(|l| child(l, "parentLabelLayout")).and_then(|p| attr(p, "val")) == Some("overlapping");
            let tree = tree_nodes(&dims, colors, layout == "sunburst" || overlapping);
            let labels = child(series, "dataLabels");
            let shows = |what: &str, default: bool| labels.and_then(|l| child(l, "visibility")).and_then(|v| attr(v, what)).map_or(default, |v| v == "1" || v == "true");
            ex = Some(if layout == "treemap" {
                ibis_doc_model::ChartEx::Treemap { nodes: tree, overlapping, values: shows("value", true), labels_at_end: labels.and_then(|l| attr(l, "pos")) == Some("inEnd") }
            } else {
                ibis_doc_model::ChartEx::Sunburst(tree)
            });
            tree_dummy(chart)
        }
        "regionMap" => {
            let map = region_map(series, &dims, colors);
            ex = Some(ibis_doc_model::ChartEx::RegionMap(Box::new(map)));
            tree_dummy(chart)
        }
        _ => String::new(),
    };
    if ex.is_some() {
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let mut chart = crate::chart::read_in(doc.root_element(), colors, legacy_border)?;
        chart.ex = ex;
        chart.ex_format = Some(read_format(plot, region, series, layout, &dims, colors));
        apply_outer_appearance(&mut chart,space,colors);
        return Some(chart);
    }
    let mut links = Vec::new();
    let xml = match layout {
        "waterfall" => {
            let (xml, found) = waterfall(space, chart, plot, series, &dims)?;
            links = found;
            xml
        }
        "clusteredColumn" => histogram(chart, plot, series, &dims)?,
        "pareto" => pareto(chart, plot, series, &dims)?,
        "funnel" => funnel(chart, plot, series, &dims)?,
        _ => return None,
    };
    let doc = roxmltree::Document::parse(&xml).ok()?;
    let mut chart = crate::chart::read_in(doc.root_element(), colors, legacy_border)?;
    if stagger {
        for axis in chart.axes.iter_mut().filter(|a| a.kind == ibis_doc_model::AxisKind::Category) {
            axis.stagger_labels = true;
        }
    }
    // Read as an old kind of chart, but a new one's (drawn with its padding).
    chart.ex = Some(ibis_doc_model::ChartEx::Synthesized { links });
    chart.ex_format = Some(read_format(plot, region, series, layout, &dims, colors));
    apply_outer_appearance(&mut chart,space,colors);
    Some(chart)
}

/// ChartEx's outer shape properties survive conversion to the legacy drawing model.
/// MS-ODRAWXML 2.24.3.11 CT_ChartSpace assigns cx:spPr to the entire chart.
fn apply_outer_appearance(chart:&mut Chart,space:Node,colors:&Colors){
    let (fill,stroke)=crate::chart::shape_props(child(space,"spPr"),colors);
    if let Some(fill)=fill{chart.background=fill;}
    if let Some(stroke)=stroke{chart.border=stroke;}
}

/// What of the chart's format can be changed: the first series' data labels, the value axis' range, the series' fills.
fn read_format(plot: Node, _region: Node, series: Node, layout: &str, dims: &[Dim], colors: &Colors) -> ibis_doc_model::ExFormat {
    use ibis_doc_model::{ExFormat, ExLabels, LabelPosition, Number};
    let labels = child(series, "dataLabels").map(|l| {
        let shows = |what: &str, default: bool| child(l, "visibility").and_then(|v| attr(v, what)).map_or(default, |v| v == "1" || v == "true");
        ExLabels {
            value: shows("value", true),
            category: shows("categoryName", false),
            series_name: shows("seriesName", false),
            position: match attr(l, "pos") {
                Some("outEnd") => Some(LabelPosition::OutsideEnd),
                Some("inEnd") => Some(LabelPosition::InsideEnd),
                Some("ctr") => Some(LabelPosition::Center),
                Some("inBase") => Some(LabelPosition::InsideBase),
                _ => None,
            },
        }
    });
    let scaling = children(plot, "axis").find_map(|a| child(a, "valScaling"));
    let number = |name: &str| scaling.and_then(|s| attr(s, name)).and_then(|v| v.parse::<f64>().ok()).map(Number);
    let fills: Vec<Option<ibis_doc_model::Rgb>> = if layout == "waterfall" {
        // The increase, decrease and total: the fill of the first point of each (its `cx:dataPt`).
        let val = dims.iter().find(|d| d.kind == "val");
        let numbers: Vec<Option<f64>> = val.map_or(Vec::new(), |v| v.points.iter().map(|p| p.as_ref().and_then(|t| t.trim().parse().ok())).collect());
        let subtotals: Vec<usize> = child(series, "layoutPr").and_then(|l| child(l, "subtotals")).map(|s| children(s, "idx").filter_map(|i| attr(i, "val").and_then(|v| v.parse().ok())).collect()).unwrap_or_default();
        let roles = waterfall_roles(&numbers, &subtotals);
        (0..3)
            .map(|role| {
                children(series, "dataPt")
                    .find(|d| attr(*d, "idx").and_then(|i| i.parse::<usize>().ok()).is_some_and(|i| roles.get(i).copied().flatten() == Some(role)))
                    .and_then(|d| own_color(d, colors))
                    .map(|c| c.rgb)
            })
            .collect()
    } else {
        vec![own_color(series, colors).map(|c| c.rgb)]
    };
    ExFormat { labels, axis_min: number("min"), axis_max: number("max"), axis_major: number("majorUnit"), fills }
}

/// The `c:title` of a `cx:title`.
fn title_xml(chart: Node) -> String {
    let Some(title) = child(chart, "title") else { return "<c:autoTitleDeleted val=\"1\"/>".into() };
    // Excel's own look of a title: 14 pt, not bold, grey.
    let run_pr = "<a:rPr sz=\"1400\" b=\"0\"><a:solidFill><a:srgbClr val=\"595959\"/></a:solidFill></a:rPr>";
    let text = child(title, "tx").and_then(|tx| {
        child(tx, "txData").and_then(|d| child(d, "v")).and_then(|v| v.text().map(escape)).map(|t| format!("<c:tx><c:rich><a:bodyPr/><a:p><a:r>{run_pr}<a:t>{t}</a:t></a:r></a:p></c:rich></c:tx>")).or_else(|| {
            child(tx, "rich").map(|r| {
                let text = inner(r);
                format!("<c:tx><c:rich>{text}</c:rich></c:tx>")
            })
        })
    });
    let tx_pr = child(title, "txPr").map(|t| format!("<c:txPr>{}</c:txPr>", inner(t))).unwrap_or_default();
    match text {
        Some(text) => format!("<c:title>{text}{tx_pr}<c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>"),
        // A title Excel was asked for but not given a text shows its placeholder (the series' name is not used).
        None => {
            let placeholder = if crate::english_names() { "Chart Title" } else { "グラフ タイトル" };
            format!("<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r>{run_pr}<a:t>{placeholder}</a:t></a:r></a:p></c:rich></c:tx>{tx_pr}<c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>")
        }
    }
}

fn legend_xml(chart: Node, hidden: &[usize]) -> String {
    let Some(legend) = child(chart, "legend") else { return String::new() };
    let pos = match attr(legend, "pos").unwrap_or("r") {
        p @ ("t" | "b" | "l" | "r") => p,
        _ => "r",
    };
    let entries: String = hidden.iter().map(|i| format!("<c:legendEntry><c:idx val=\"{i}\"/><c:delete val=\"1\"/></c:legendEntry>")).collect();
    let tx_pr = child(legend, "txPr").map(|t| format!("<c:txPr>{}</c:txPr>", inner(t))).unwrap_or_default();
    format!("<c:legend><c:legendPos val=\"{pos}\"/>{entries}<c:overlay val=\"0\"/>{tx_pr}</c:legend>")
}

/// The `c:catAx` and `c:valAx` for the axes of a `cx:plotArea`.
fn axes_xml(plot: Node, value_format: &str) -> String {
    let (mut cat, mut val) = (None, None);
    for axis in children(plot, "axis") {
        if child(axis, "catScaling").is_some() {
            cat = cat.or(Some(axis));
        } else if child(axis, "valScaling").is_some() {
            // The first (a Pareto chart's second is its share axis).
            val = val.or(Some(axis));
        }
    }
    let line = "<c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr>";
    let no_line = "<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>";
    let hidden = |axis: Option<Node>| axis.is_some_and(|a| attr(a, "hidden").is_some_and(|v| v == "1" || v == "true"));
    let title = |axis: Option<Node>| {
        axis.and_then(|a| child(a, "title"))
            .and_then(|t| child(t, "tx"))
            .and_then(|tx| child(tx, "txData").and_then(|d| child(d, "v")).and_then(|v| v.text().map(escape)))
            .map(|t| format!("<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{t}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>"))
            .unwrap_or_default()
    };
    let tx_pr = |axis: Option<Node>| axis.and_then(|a| child(a, "txPr")).map(|t| format!("<c:txPr>{}</c:txPr>", inner(t))).unwrap_or_default();
    // The category axis's labels are at the plot's low edge, not by the value axis's zero (Excel for Windows, Microsoft 365, 2026-12-16: box and whisker
    // charts whose values cross zero and are all below it, a waterfall of only decreases, `tasks/doc/test-design/odp-render-a-b-d-data/x-chartex-make.py`;
    // the chartex axis has no crossing to state). The value axis's labels stay next to it.
    let labels = |axis: Option<Node>, place: &'static str| if axis.is_some_and(|a| child(a, "tickLabels").is_some()) { place } else { "none" };
    let mut scaling = String::new();
    let mut major_unit = String::new();
    if let Some(vs) = val.and_then(|a| child(a, "valScaling")) {
        if let Some(max) = attr(vs, "max").filter(|v| v.parse::<f64>().is_ok()) {
            scaling.push_str(&format!("<c:max val=\"{max}\"/>"));
        }
        if let Some(min) = attr(vs, "min").filter(|v| v.parse::<f64>().is_ok()) {
            scaling.push_str(&format!("<c:min val=\"{min}\"/>"));
        }
        if let Some(unit) = attr(vs, "majorUnit").filter(|v| v.parse::<f64>().is_ok()) {
            major_unit = format!("<c:majorUnit val=\"{unit}\"/>");
        }
    }
    let format = val
        .and_then(|a| child(a, "numFmt"))
        .and_then(|f| attr(f, "formatCode"))
        .map(escape)
        .unwrap_or_else(|| escape(value_format));
    let gridlines = if val.is_some_and(|a| child(a, "majorGridlines").is_some()) {
        "<c:majorGridlines><c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>"
    } else {
        ""
    };
    format!(
        "<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"{cd}\"/><c:axPos val=\"b\"/>{ct}<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"{cl}\"/>{line}{ctx}<c:crossAx val=\"2\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>\
         <c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/>{scaling}</c:scaling><c:delete val=\"{vd}\"/><c:axPos val=\"l\"/>{gridlines}{vt}<c:numFmt formatCode=\"{format}\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"{vl}\"/>{no_line}{vtx}<c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"between\"/>{major_unit}</c:valAx>",
        cd = hidden(cat) as u8,
        cl = labels(cat, "low"),
        ct = title(cat),
        ctx = tx_pr(cat),
        vd = hidden(val) as u8,
        vl = labels(val, "nextTo"),
        vt = title(val),
        vtx = tx_pr(val),
    )
}

fn number_cache(values: &[Option<f64>], format: &str) -> String {
    let pts: String = values.iter().enumerate().filter_map(|(i, v)| v.map(|v| format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>"))).collect();
    format!("<c:numCache><c:formatCode>{}</c:formatCode><c:ptCount val=\"{}\"/>{pts}</c:numCache>", escape(format), values.len())
}

fn category_cache(categories: &[String]) -> String {
    let pts: String = categories.iter().enumerate().map(|(i, c)| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escape(c))).collect();
    format!("<c:cat><c:strRef><c:f></c:f><c:strCache><c:ptCount val=\"{}\"/>{pts}</c:strCache></c:strRef></c:cat>", categories.len())
}

/// A series of the stacked column chart: name, fill, its values.
fn ser_xml(idx: usize, name: &str, fill: &str, values: &[Option<f64>], format: &str, categories: &[String], labels: &str) -> String {
    format!(
        "<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/><c:tx><c:v>{}</c:v></c:tx><c:spPr>{fill}</c:spPr><c:invertIfNegative val=\"0\"/>{labels}{}<c:val><c:numRef><c:f></c:f>{}</c:numRef></c:val></c:ser>",
        escape(name),
        category_cache(categories),
        number_cache(values, format),
    )
}

type Links = Vec<(usize, ibis_doc_model::Number, usize, ibis_doc_model::Number)>;

fn waterfall(space: Node, chart: Node, plot: Node, series: Node, dims: &[Dim]) -> Option<(String, Links)> {
    let cat = dims.iter().find(|d| d.kind == "cat");
    let val = dims.iter().find(|d| d.kind == "val")?;
    let n = val.points.len().max(cat.map_or(0, |c| c.points.len()));
    if n == 0 {
        return Some((empty_ex_xml(chart), Vec::new()));
    }
    let categories: Vec<String> = (0..n).map(|i| cat.and_then(|c| c.points.get(i).cloned().flatten()).unwrap_or_default()).collect();
    let numbers: Vec<Option<f64>> = (0..n).map(|i| val.points.get(i).cloned().flatten().and_then(|v| v.trim().parse().ok())).collect();
    let format = val.format.as_deref().unwrap_or("General");
    let subtotals: Vec<usize> = child(series, "layoutPr")
        .and_then(|l| child(l, "subtotals"))
        .map(|s| children(s, "idx").filter_map(|i| attr(i, "val").and_then(|v| v.parse().ok())).collect())
        .unwrap_or_default();

    // Each bar from where the running total stood to where it ends; a bar
    // across zero is a positive and a negative part.
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut base = vec![None; n];
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut up = vec![None; n];
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut down = vec![None; n];
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut total = vec![None; n];
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut up_neg = vec![None; n];
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut down_neg = vec![None; n];
    let mut running = 0.0f64;
    // Where the running total stands after each point (the connector lines).
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut levels: Vec<Option<f64>> = vec![None; n];
    // The series holding the visible bar of each point (0 up, 1 down, 2 total).
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut owner = vec![None; n];
    for i in 0..n {
        let Some(v) = numbers[i] else { continue };
        if subtotals.contains(&i) {
            total[i] = Some(v);
            owner[i] = Some(2);
            running = v;
            levels[i] = Some(running);
            continue;
        }
        owner[i] = Some(if v >= 0.0 { 0 } else { 1 });
        let (start, end) = (running, running + v);
        running = end;
        levels[i] = Some(running);
        let (lo, hi) = (start.min(end), start.max(end));
        let (pos, neg) = if v >= 0.0 { (&mut up, &mut up_neg) } else { (&mut down, &mut down_neg) };
        if lo >= 0.0 {
            base[i] = Some(lo);
            pos[i] = Some(hi - lo);
        } else if hi <= 0.0 {
            base[i] = Some(hi);
            pos[i] = Some(lo - hi);
        } else {
            pos[i] = Some(hi);
            neg[i] = Some(lo);
        }
    }

    let japanese = is_japanese(&categories.iter().map(String::as_str).collect::<Vec<_>>());
    let (up_name, down_name, total_name) = if japanese { ("増加", "減少", "合計") } else { ("Increase", "Decrease", "Total") };
    let scheme = |name: &str| format!("<a:solidFill><a:schemeClr val=\"{name}\"/></a:solidFill>");
    let none = "<a:noFill/>".to_string();
    let _ = space;
    // The values written on the bars: each point's own value.
    let label_node = child(series, "dataLabels");
    let label_format = label_node.and_then(|l| child(l, "numFmt")).and_then(|f| attr(f, "formatCode")).unwrap_or(format);
    let label_for = |kind: usize| -> String {
        let Some(node) = label_node else { return String::new() };
        let shows_value = child(node, "visibility").is_none_or(|v| attr(v, "value").is_none_or(|x| x == "1" || x == "true"));
        if !shows_value {
            return String::new();
        }
        // The end of a decrease is its bottom: its labels stand under it.
        let pos = match attr(node, "pos") {
            Some("inEnd") => "inEnd",
            Some("ctr") => "ctr",
            Some("inBase") => "inBase",
            _ if kind == 1 => "b",
            _ => "outEnd",
        };
        let points: String = (0..n)
            .filter(|i| owner[*i] == Some(kind))
            .map(|i| {
                let text = ibis_doc_model::format_number(numbers[i].unwrap_or(0.0), label_format);
                format!("<c:dLbl><c:idx val=\"{i}\"/><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:dLblPos val=\"{pos}\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbl>", escape(&text))
            })
            .collect();
        let tx_pr = child(node, "txPr").map(|t| format!("<c:txPr>{}</c:txPr>", inner(t))).unwrap_or_default();
        format!("<c:dLbls>{points}{tx_pr}<c:dLblPos val=\"{pos}\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbls>")
    };
    let gap = children(plot, "axis")
        .find_map(|a| child(a, "catScaling"))
        .and_then(|s| attr(s, "gapWidth"))
        .and_then(|g| g.parse::<f64>().ok())
        .map(|g| (g * 100.0).round() as i64)
        .unwrap_or(50);

    let mut sers = String::new();
    sers.push_str(&ser_xml(0, "", &none, &base, format, &categories, ""));
    // The fill of an increase, a decrease and a total: that of the first data point of its kind that has one, else the theme's.
    let role_fill = |role: usize, theme: &str| -> String {
        children(series, "dataPt")
            .filter(|d| attr(*d, "idx").and_then(|i| i.parse::<usize>().ok()).is_some_and(|i| owner.get(i).copied().flatten() == Some(role)))
            .find_map(own_fill)
            .unwrap_or_else(|| scheme(theme))
    };
    let (up_fill, down_fill, total_fill) = (role_fill(0, "accent1"), role_fill(1, "accent2"), role_fill(2, "accent3"));
    sers.push_str(&ser_xml(1, up_name, &up_fill, &up, format, &categories, &label_for(0)));
    sers.push_str(&ser_xml(2, down_name, &down_fill, &down, format, &categories, &label_for(1)));
    sers.push_str(&ser_xml(3, total_name, &total_fill, &total, format, &categories, &label_for(2)));
    sers.push_str(&ser_xml(4, up_name, &up_fill, &up_neg, format, &categories, ""));
    sers.push_str(&ser_xml(5, down_name, &down_fill, &down_neg, format, &categories, ""));

    // Connector lines: from the end of each bar to where the next one starts (a total starts at zero), drawn from the
    // right edge of the one column to the left edge of the other.
    let connectors = child(series, "layoutPr").and_then(|l| child(l, "visibility")).and_then(|v| attr(v, "connectorLines")).is_none_or(|v| v == "1" || v == "true");
    let hidden = vec![0, 4, 5];
    let mut links: Links = Vec::new();
    if connectors {
        let points: Vec<usize> = (0..n).filter(|i| levels[*i].is_some()).collect();
        for pair in points.windows(2) {
            let (Some(from), Some(end)) = (levels[pair[0]], levels[pair[1]]) else { continue };
            let to = if owner[pair[1]] == Some(2) { 0.0 } else { from };
            let _ = end;
            links.push((pair[0], ibis_doc_model::Number(from), pair[1], ibis_doc_model::Number(to)));
        }
    }
    let line_chart = String::new();
    let title = title_xml(chart);
    let legend = legend_xml(chart, &hidden);
    let axes = axes_xml(plot, format);
    Some((format!(
        "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <c:chart>{title}<c:plotArea><c:layout/><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"stacked\"/><c:varyColors val=\"0\"/>{sers}<c:gapWidth val=\"{gap}\"/><c:overlap val=\"100\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>{line_chart}{axes}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/></c:chart>\
         <c:spPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>\
         <c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"595959\"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr></c:chartSpace>"
    ), links))
}

fn space_xml(title: &str, plot_body: &str, legend: &str) -> String {
    format!(
        "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <c:chart>{title}<c:plotArea><c:layout/>{plot_body}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/></c:chart>\
         <c:spPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>\
         <c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"595959\"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr></c:chartSpace>"
    )
}

/// The series' name (`cx:tx/cx:txData/cx:v`).
fn series_name(series: Node) -> Option<String> {
    child(series, "tx").and_then(|t| child(t, "txData")).and_then(|d| child(d, "v")).and_then(|v| v.text()).map(str::to_string)
}

/// The gap between columns (`cx:catScaling gapWidth`, a fraction) in percent.
fn gap_percent(plot: Node, default: f64) -> i64 {
    children(plot, "axis")
        .find_map(|a| child(a, "catScaling"))
        .and_then(|s| attr(s, "gapWidth"))
        .and_then(|g| g.parse::<f64>().ok())
        .map_or(default, |g| g * 100.0)
        .round() as i64
}

/// A series' data labels: each point's value text (`cx:dataLabels`), or none.
fn value_labels(series: Node, texts: &[String]) -> String {
    let Some(node) = child(series, "dataLabels") else { return String::new() };
    if !child(node, "visibility").is_none_or(|v| attr(v, "value").is_none_or(|x| x == "1" || x == "true")) {
        return String::new();
    }
    let pos = match attr(node, "pos") {
        Some("inEnd") => "inEnd",
        Some("ctr") => "ctr",
        Some("inBase") => "inBase",
        _ => "outEnd",
    };
    let points: String = texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!("<c:dLbl><c:idx val=\"{i}\"/><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:dLblPos val=\"{pos}\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbl>", escape(t))
        })
        .collect();
    let tx_pr = child(node, "txPr").map(|t| format!("<c:txPr>{}</c:txPr>", inner(t))).unwrap_or_default();
    format!("<c:dLbls>{points}{tx_pr}<c:dLblPos val=\"{pos}\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbls>")
}

fn general(v: f64) -> String {
    ibis_doc_model::format_number(v, "General")
}

/// 頻度 (histogram): the values counted in bins (`cx:binning`: a size, a
/// count, or Scott's rule), drawn as columns with no gap between them.
fn histogram(chart: Node, plot: Node, series: Node, dims: &[Dim]) -> Option<String> {
    let val = dims.iter().find(|d| d.kind == "val")?;
    let mut values: Vec<f64> = val.points.iter().filter_map(|p| p.as_deref().and_then(|v| v.trim().parse().ok())).collect();
    if values.is_empty() {
        return Some(empty_ex_xml(chart));
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let binning = child(series, "layoutPr").and_then(|l| child(l, "binning"));
    let closed_left = binning.and_then(|b| attr(b, "intervalClosed")) == Some("l");
    // (The size and the count are a `val` attribute, as Excel opens them without a repair: the schema the validator
    // knows has them as the element's text; the text is read as well.)
    let number = |name: &str| binning.and_then(|b| child(b, name)).and_then(|n| attr(n, "val").map(str::to_string).or_else(|| n.text().map(|t| t.trim().to_string()))).and_then(|v| v.parse::<f64>().ok());
    let bound = |name: &str| binning.and_then(|b| attr(b, name)).and_then(|v| v.parse::<f64>().ok());
    let (underflow, overflow) = (bound("underflow"), bound("overflow"));
    let n = values.len() as f64;
    let (min, max) = (underflow.unwrap_or(values[0]), overflow.unwrap_or(values[values.len() - 1]));
    let width = if let Some(size) = number("binSize").filter(|s| *s > 0.0) {
        size
    } else if let Some(count) = number("binCount").filter(|c| *c >= 1.0) {
        (max - min) / count
    } else {
        // Scott's normal reference rule: 3.49 σ n^(−1/3).
        let mean = values.iter().sum::<f64>() / n;
        let sigma = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
        let w = 3.49 * sigma / n.cbrt();
        // Excel shows the width rounded (30.1 as 30): to a whole number from
        // 1 up, else to 2 significant digits.
        if w >= 1.0 {
            w.round()
        } else if w > 0.0 {
            let magnitude = 10f64.powf(1.0 - w.log10().floor());
            (w * magnitude).round() / magnitude
        } else {
            1.0
        }
    };
    let width = if width > 0.0 { width } else { 1.0 };
    let bins = (((max - min) / width).ceil().max(1.0) as usize).min(1000);
    let edge = |i: usize| min + width * i as f64;
    // limit-ok: one for each point of the chart, at most `MAX_CACHE_POINTS`
    let mut counts = vec![0u32; bins];
    let (mut low, mut high) = (0u32, 0u32);
    for v in &values {
        if underflow.is_some_and(|u| *v <= u) {
            low += 1;
        } else if overflow.is_some_and(|o| *v > o) {
            high += 1;
        } else {
            // Right-closed: (edge(i), edge(i+1)], the first also holding its
            // lower edge; left-closed: [edge(i), edge(i+1)), the last also
            // holding its upper edge.
            let mut i = if closed_left { ((*v - min) / width).floor() } else { ((*v - min) / width).ceil() - 1.0 };
            i = i.clamp(0.0, (bins - 1) as f64);
            counts[i as usize] += 1;
        }
    }
    let mut labels = Vec::new();
    let mut data = Vec::new();
    if underflow.is_some() {
        labels.push(format!("\u{2264} {}", general(min)));
        data.push(low);
    }
    for i in 0..bins {
        let (a, b) = (general(edge(i)), general(edge(i + 1)));
        // The first bin holds its lower edge, unless a bin of lower values stands before it.
        let first_closed = underflow.is_none() && i == 0;
        labels.push(if closed_left {
            if i + 1 == bins && overflow.is_none() { format!("[{a}, {b}]") } else { format!("[{a}, {b})") }
        } else if first_closed {
            format!("[{a}, {b}]")
        } else {
            format!("({a}, {b}]")
        });
        data.push(counts[i]);
    }
    if overflow.is_some() {
        labels.push(format!("> {}", general(max)));
        data.push(high);
    }
    let numbers: Vec<Option<f64>> = data.iter().map(|c| Some(*c as f64)).collect();
    let texts: Vec<String> = data.iter().map(|c| c.to_string()).collect();
    let name = series_name(series).unwrap_or_else(|| if is_japanese(&labels.iter().map(String::as_str).collect::<Vec<_>>()) { "頻度".into() } else { "Frequency".into() });
    let gap = gap_percent(plot, 0.0);
    let ser = ser_xml(0, &name, &column_fill(series, gap), &numbers, "General", &labels, &value_labels(series, &texts));
    let body = format!("<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{ser}<c:gapWidth val=\"{gap}\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>{}", axes_xml(plot, "General"));
    Some(space_xml(&title_xml(chart), &body, &legend_xml(chart, &[])))
}

/// The fill of columns: the first accent; with no gap between them (a histogram, a Pareto chart) Excel draws a white
/// line round each.
fn column_fill(series: Node, gap: i64) -> String {
    let fill = own_fill(series).unwrap_or_else(|| "<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill>".to_string());
    if gap == 0 { format!("{fill}<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill></a:ln>") } else { fill.to_string() }
}

/// パレート図: the categories' totals (or counts) from the largest down as
/// columns, and the running share of the whole as a line on a second axis
/// (0 to 100 %).
fn pareto(chart: Node, plot: Node, series: Node, dims: &[Dim]) -> Option<String> {
    let cat = dims.iter().find(|d| d.kind == "cat");
    let val = dims.iter().find(|d| d.kind == "val");
    let n = cat.map_or(0, |c| c.points.len()).max(val.map_or(0, |v| v.points.len()));
    if n == 0 {
        return Some(empty_ex_xml(chart));
    }
    let cat = cat?;
    let mut totals: Vec<(String, f64)> = Vec::new();
    for i in 0..n {
        let name = cat.points.get(i).cloned().flatten().unwrap_or_default();
        let amount = match val {
            Some(v) => v.points.get(i).cloned().flatten().and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(0.0),
            None => 1.0,
        };
        match totals.iter_mut().find(|(k, _)| *k == name) {
            Some((_, t)) => *t += amount,
            None => totals.push((name, amount)),
        }
    }
    totals.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let sum: f64 = totals.iter().map(|t| t.1).sum();
    let labels: Vec<String> = totals.iter().map(|t| t.0.clone()).collect();
    let numbers: Vec<Option<f64>> = totals.iter().map(|t| Some(t.1)).collect();
    let mut running = 0.0;
    let shares: Vec<Option<f64>> = totals.iter().map(|t| { running += t.1; Some(if sum > 0.0 { running / sum } else { 0.0 }) }).collect();
    let format = val.and_then(|v| v.format.as_deref()).unwrap_or("General");
    let texts: Vec<String> = totals.iter().map(|t| ibis_doc_model::format_number(t.1, format)).collect();
    let name = series_name(series).unwrap_or_default();
    let gap = gap_percent(plot, 0.5);
    let bars = ser_xml(0, &name, &column_fill(series, gap), &numbers, format, &labels, &value_labels(series, &texts));
    let line = format!(
        "<c:ser><c:idx val=\"1\"/><c:order val=\"1\"/><c:tx><c:v></c:v></c:tx><c:spPr><a:ln w=\"28575\" cap=\"rnd\"><a:solidFill><a:schemeClr val=\"accent2\"/></a:solidFill><a:round/></a:ln></c:spPr><c:marker><c:symbol val=\"none\"/></c:marker>{}<c:val><c:numRef><c:f></c:f>{}</c:numRef></c:val><c:smooth val=\"0\"/></c:ser>",
        category_cache(&labels),
        number_cache(&shares, "0%"),
    );
    // The share axis on the right: 0 to 100 %, its category axis not shown.
    let second = "<c:valAx><c:axId val=\"4\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"1\"/><c:min val=\"0\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"r\"/><c:numFmt formatCode=\"0%\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:crossAx val=\"3\"/><c:crosses val=\"max\"/><c:crossBetween val=\"between\"/></c:valAx>\
        <c:catAx><c:axId val=\"3\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"1\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"4\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>";
    let body = format!(
        "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{bars}<c:gapWidth val=\"{gap}\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
         <c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>{line}<c:marker val=\"1\"/><c:axId val=\"3\"/><c:axId val=\"4\"/></c:lineChart>{}{second}",
        axes_xml(plot, format)
    );
    Some(space_xml(&title_xml(chart), &body, &legend_xml(chart, &[1])))
}

/// じょうごグラフ: horizontal bars, each centred, the first category on top.
fn funnel(chart: Node, plot: Node, series: Node, dims: &[Dim]) -> Option<String> {
    let cat = dims.iter().find(|d| d.kind == "cat");
    let val = dims.iter().find(|d| d.kind == "val")?;
    let n = val.points.len().max(cat.map_or(0, |c| c.points.len()));
    if n == 0 {
        return Some(empty_ex_xml(chart));
    }
    let labels: Vec<String> = (0..n).map(|i| cat.and_then(|c| c.points.get(i).cloned().flatten()).unwrap_or_default()).collect();
    let numbers: Vec<Option<f64>> = (0..n).map(|i| val.points.get(i).cloned().flatten().and_then(|v| v.trim().parse().ok())).collect();
    let max = numbers.iter().flatten().cloned().fold(0.0f64, f64::max);
    let spacer: Vec<Option<f64>> = numbers.iter().map(|v| v.map(|v| (max - v) / 2.0)).collect();
    let format = val.format.as_deref().unwrap_or("General");
    let texts: Vec<String> = numbers.iter().map(|v| ibis_doc_model::format_number(v.unwrap_or(0.0), format)).collect();
    let fill = own_fill(series).unwrap_or_else(|| "<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill>".to_string());
    let sers = format!(
        "{}{}",
        ser_xml(0, "", "<a:noFill/>", &spacer, format, &labels, ""),
        ser_xml(1, &series_name(series).unwrap_or_default(), &fill, &numbers, format, &labels, &value_labels_centered(series, &texts)),
    );
    let gap = gap_percent(plot, 0.06).max(0);
    let axes = format!("<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"maxMin\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:crossAx val=\"2\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>\
        <c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"{max}\"/><c:min val=\"0\"/></c:scaling><c:delete val=\"1\"/><c:axPos val=\"b\"/><c:numFmt formatCode=\"General\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"between\"/></c:valAx>");
    let body = format!("<c:barChart><c:barDir val=\"bar\"/><c:grouping val=\"stacked\"/><c:varyColors val=\"0\"/>{sers}<c:gapWidth val=\"{gap}\"/><c:overlap val=\"100\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>{axes}");
    Some(space_xml(&title_xml(chart), &body, &legend_xml(chart, &[0])))
}

/// `value_labels` at the middle of each bar (a funnel's labels sit in it, in white).
fn value_labels_centered(series: Node, texts: &[String]) -> String {
    let labels = value_labels(series, texts).replace("outEnd", "ctr");
    // #499: `labels` is XML this program wrote (`value_labels`), not a part as read.
    if labels.contains("<c:txPr>") || labels.is_empty() {
        return labels;
    }
    let white = "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>";
    labels.replacen("<c:dLblPos val=\"ctr\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/>", &format!("{white}<c:dLblPos val=\"ctr\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/>"), 1)
}

/// The values of `values` at fraction `p` as QUARTILE.EXC / QUARTILE.INC
/// would (sorted ascending).
fn quartile(sorted: &[f64], p: f64, exclusive: bool) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let position = if exclusive { p * (n as f64 + 1.0) } else { p * (n as f64 - 1.0) + 1.0 };
    let position = position.clamp(1.0, n as f64);
    let (lo, frac) = (position.floor() as usize, position.fract());
    let a = sorted[lo - 1];
    let b = sorted[(lo).min(n - 1)];
    a + (b - a) * frac
}

/// 箱ひげ図: one box for each category (`cx:strDim`) of the values, with
/// its quartiles, whiskers at the furthest value within 1.5 box heights,
/// the mean, and what lies beyond the whiskers. The chart is read as clustered
/// columns, invisible, that give the axes and the scale; the boxes are drawn
/// over them (`ChartEx::Box`).
fn box_whisker(chart: Node, plot: Node, series: Node, dims: &[Dim]) -> Option<(String, Vec<ibis_doc_model::BoxStats>, (bool, bool, bool))> {
    use ibis_doc_model::{BoxStats, Number};
    let cat = dims.iter().find(|d| d.kind == "cat");
    let val = dims.iter().find(|d| d.kind == "val")?;
    let mut groups: Vec<(String, Vec<f64>)> = Vec::new();
    for (i, p) in val.points.iter().enumerate() {
        let Some(v) = p.as_deref().and_then(|t| t.trim().parse::<f64>().ok()) else { continue };
        let name = cat.and_then(|c| c.points.get(i).cloned().flatten()).unwrap_or_default();
        match groups.iter_mut().find(|(k, _)| *k == name) {
            Some((_, list)) => list.push(v),
            None => groups.push((name, vec![v])),
        }
    }
    let layout = child(series, "layoutPr");
    let exclusive = layout.and_then(|l| child(l, "statistics")).and_then(|s| attr(s, "quartileMethod")) != Some("inclusive");
    let flag = |name: &str, default: bool| layout.and_then(|l| child(l, "visibility")).and_then(|v| attr(v, name)).map_or(default, |v| v == "1" || v == "true");
    let (mean_marker, mean_line, outliers) = (flag("meanMarker", true), flag("meanLine", false), flag("outliers", true));
    if groups.is_empty() {
        return Some((empty_ex_xml(chart), Vec::new(), (mean_marker, mean_line, outliers)));
    }
    let mut boxes = Vec::new();
    for (name, mut list) in groups {
        list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let (q1, median, q3) = (quartile(&list, 0.25, exclusive), quartile(&list, 0.5, exclusive), quartile(&list, 0.75, exclusive));
        let spread = 1.5 * (q3 - q1);
        let within: Vec<f64> = list.iter().copied().filter(|v| *v >= q1 - spread && *v <= q3 + spread).collect();
        let (low, high) = (within.first().copied().unwrap_or(q1), within.last().copied().unwrap_or(q3));
        let out: Vec<Number> = list.iter().copied().filter(|v| *v < q1 - spread || *v > q3 + spread).map(Number).collect();
        let mean = list.iter().sum::<f64>() / list.len() as f64;
        boxes.push(BoxStats { name, q1: Number(q1), median: Number(median), q3: Number(q3), whisker_low: Number(low), whisker_high: Number(high), mean: Number(mean), outliers: out });
    }
    let labels: Vec<String> = boxes.iter().map(|b| b.name.clone()).collect();
    let tops: Vec<Option<f64>> = boxes.iter().map(|b| Some(b.outliers.iter().map(|o| o.0).fold(b.whisker_high.0, f64::max))).collect();
    let bottoms: Vec<Option<f64>> = boxes.iter().map(|b| Some(b.outliers.iter().map(|o| o.0).fold(b.whisker_low.0, f64::min).min(0.0))).collect();
    let format = val.format.as_deref().unwrap_or("General");
    let none = "<a:noFill/>";
    let sers = format!("{}{}", ser_xml(0, "", none, &tops, format, &labels, ""), ser_xml(1, "", none, &bottoms, format, &labels, ""));
    let gap = gap_percent(plot, 1.0);
    let body = format!("<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{sers}<c:gapWidth val=\"{gap}\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>{}", axes_xml(plot, format));
    let xml = space_xml(&title_xml(chart), &body, &legend_xml(chart, &[0, 1]));
    Some((xml, boxes, (mean_marker, mean_line, outliers)))
}

/// The paths (outermost level first) and sizes of a hierarchy's leaves.
fn tree_nodes(dims: &[Dim], colors: &Colors, flat: bool) -> Vec<ibis_doc_model::TreeNode> {
    use ibis_doc_model::{Number, TreeNode};
    let Some(cat) = dims.iter().find(|d| d.kind == "cat") else { return Vec::new() };
    let size = dims.iter().find(|d| d.kind == "size" || d.kind == "val");
    let count = cat.levels.iter().map(Vec::len).max().unwrap_or(0).max(size.map_or(0, |s| s.points.len()));
    // A name at a level holds until the next one: parents are written at their first child.
    let name_at = |level: usize, i: usize| -> String {
        let l = &cat.levels[level];
        (0..=i.min(l.len().saturating_sub(1))).rev().find_map(|j| l.get(j).cloned().flatten()).unwrap_or_default()
    };
    let depth = cat.levels.len();
    let mut roots: Vec<TreeNode> = Vec::new();
    for i in 0..count {
        let value = size.and_then(|s| s.points.get(i).cloned().flatten()).and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(0.0);
        if value <= 0.0 {
            continue;
        }
        let path: Vec<String> = (0..depth).rev().map(|level| name_at(level, i)).collect();
        let mut nodes = &mut roots;
        for (d, name) in path.iter().enumerate() {
            let at = match nodes.iter().position(|n| n.name == *name && d + 1 < depth) {
                Some(at) => at,
                None => {
                    nodes.push(TreeNode { name: name.clone(), value: Number(0.0), color: colors.named("accent1"), children: Vec::new() });
                    nodes.len() - 1
                }
            };
            nodes[at].value = Number(nodes[at].value.0 + value);
            nodes = &mut nodes[at].children;
        }
    }
    // Colours: each top-level node its accent; its descendants lighter by depth and place.
    let accents: Vec<_> = (0..6).map(|k| colors.named(&format!("accent{}", k + 1))).collect();
    fn lighten(c: ibis_doc_model::Color, t: f32) -> ibis_doc_model::Color {
        let mix = |v: u32| (v as f32 + (255.0 - v as f32) * t).round().clamp(0.0, 255.0) as u32;
        let rgb = c.rgb.0;
        ibis_doc_model::Color { rgb: ibis_doc_model::Rgb((mix((rgb >> 16) & 0xff) << 16) | (mix((rgb >> 8) & 0xff) << 8) | mix(rgb & 0xff)), ..c }
    }
    // limit-ok: walks the XML tree of a part that `Package::read` checked (`MAX_ELEMENT_NESTING`)
    fn paint(nodes: &mut [TreeNode], base: ibis_doc_model::Color, level: usize, flat: bool) {
        let n = nodes.len().max(1);
        for (j, node) in nodes.iter_mut().enumerate() {
            // Treemap: siblings alternate a little; a sunburst's rings go lighter outwards.
            let t = if flat { 0.0 } else { 0.07 * (j % 4) as f32 + 0.1 * (level as f32 - 1.0).max(0.0) };
            node.color = lighten(base, t.min(0.7) + 0.0 * n as f32);
            let child_base = base;
            paint(&mut node.children, child_base, level + 1, flat);
        }
    }
    for (k, root) in roots.iter_mut().enumerate() {
        let base = accents[k % 6];
        root.color = base;
        paint(&mut root.children, base, 1, flat);
    }
    roots
}

/// A blank chart with zero series and hidden axes: holds title and legend for an empty chartEx or hierarchy chart (K0236).
fn empty_ex_xml(chart: Node) -> String {
    let body = "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/><c:gapWidth val=\"0\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"1\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"1\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>";
    space_xml(&title_xml(chart), body, &legend_xml(chart, &[]))
}

/// A chart of zero series: the title and legend of a treemap or sunburst are read from it (its groups and axes are not drawn).
fn tree_dummy(chart: Node) -> String {
    empty_ex_xml(chart)
}

fn lighten_color(c: ibis_doc_model::Color, t: f32) -> ibis_doc_model::Color {
    let mix = |v: u32| (v as f32 + (255.0 - v as f32) * t).round().clamp(0.0, 255.0) as u32;
    let rgb = c.rgb.0;
    ibis_doc_model::Color {
        rgb: ibis_doc_model::Rgb((mix((rgb >> 16) & 0xff) << 16) | (mix((rgb >> 8) & 0xff) << 8) | mix(rgb & 0xff)),
        ..c
    }
}

fn parse_color_stop(node: Option<Node>, default: ibis_doc_model::MapColorStopKind) -> ibis_doc_model::MapColorStopKind {
    use ibis_doc_model::{MapColorStopKind, Number};
    let Some(node) = node else { return default };
    if child(node, "extremeValue").is_some() {
        return MapColorStopKind::ExtremeValue;
    }
    if let Some(v) = child(node, "number").and_then(|n| attr(n, "val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()) {
        return MapColorStopKind::Number(Number(v));
    }
    if let Some(v) = child(node, "percent").and_then(|n| attr(n, "val")).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()) {
        return MapColorStopKind::Percent(Number(v));
    }
    default
}

/// Build the unified `RegionMapChart` model from a `cx:series layoutId="regionMap"` node (K0242).
fn region_map(series: Node, dims: &[Dim], colors: &Colors) -> ibis_doc_model::RegionMapChart {
    use ibis_doc_model::geo::{GeoDataset, GeoScope};
    use ibis_doc_model::{
        Color, MapColorScale, MapColorStopKind, MapLabelLayout, MapProjection, MapViewedRegion, Number, RegionMapChart, RegionMapEntry, Rgb,
    };

    let layout_pr = child(series, "layoutPr");
    let geo = layout_pr.and_then(|l| child(l, "geography"));
    let projection = match geo.and_then(|g| attr(g, "projectionType")) {
        Some("mercator") => MapProjection::Mercator,
        Some("miller") => MapProjection::Miller,
        Some("albers") => MapProjection::Albers,
        Some("robinson") => MapProjection::Robinson,
        _ => MapProjection::Automatic,
    };
    let viewed_region = match geo.and_then(|g| attr(g, "viewedRegionType")) {
        Some("dataOnly") => MapViewedRegion::DataOnly,
        Some("countryRegion") => MapViewedRegion::CountryRegion,
        Some("world") => MapViewedRegion::World,
        _ => MapViewedRegion::Automatic,
    };
    let label_layout = match layout_pr.and_then(|l| child(l, "regionLabelLayout")).and_then(|r| attr(r, "val")) {
        Some("bestFitOnly") => MapLabelLayout::BestFitOnly,
        Some("showAll") => MapLabelLayout::ShowAll,
        _ => MapLabelLayout::None,
    };
    let labels = child(series, "dataLabels");
    let shows = |what: &str, default: bool| {
        labels.and_then(|l| child(l, "visibility")).and_then(|v| attr(v, what)).map_or(default, |v| v == "1" || v == "true")
    };
    let show_category_label = shows("categoryName", true);
    let show_value_label = shows("value", false);

    let series_name = child(series, "tx")
        .and_then(|tx| child(tx, "txData").and_then(|d| child(d, "v")).and_then(|v| v.text()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_default();

    let (_, stroke) = crate::chart::shape_props(child(series, "spPr"), colors);
    let (border_color, border_width_emu) = match stroke.flatten() {
        Some(s) => (Some(s.color), s.width.max(3_175)),
        None => (Some(Color::opaque(Rgb(0xFFFFFF))), 6_350),
    };
    let no_data_color = Color::opaque(Rgb(0xD9D9D9));

    let cat_dim = dims.iter().find(|d| d.kind == "cat");
    let val_dim = dims.iter().find(|d| d.kind == "colorVal").or_else(|| dims.iter().find(|d| d.kind == "val"));
    let str_dim = dims.iter().find(|d| d.kind == "colorStr");

    let cat_points: &[Option<String>] = cat_dim.map_or(&[], |d| d.points.as_slice());
    let val_points: &[Option<String>] = val_dim.map_or(&[], |d| d.points.as_slice());
    let str_points: &[Option<String>] = str_dim.map_or(&[], |d| d.points.as_slice());
    let raw_point_count = cat_points.iter().filter(|p| p.as_deref().is_some_and(|s| !s.trim().is_empty())).count();

    let names: Vec<&str> = cat_points.iter().map(|p| p.as_deref().unwrap_or("")).collect();
    let prefer_scope = match viewed_region {
        MapViewedRegion::World => Some(GeoScope::World),
        _ => None,
    };
    let (scope, resolved) = GeoDataset::bundled()
        .map(|ds| ds.resolve_batch(&names, prefer_scope))
        // limit-ok: names.len() is bounded by crate::chart::MAX_CACHE_POINTS.
        .unwrap_or_else(|| (GeoScope::World, vec![None; names.len()]));

    let parsed_vals: Vec<Option<f64>> = (0..names.len())
        .map(|i| {
            val_points
                .get(i)
                .and_then(|v| v.as_deref())
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
        })
        .collect();
    let has_numeric = parsed_vals.iter().any(Option::is_some);
    let has_categorical = !has_numeric && str_points.iter().any(|s| s.as_deref().is_some_and(|t| !t.trim().is_empty()));

    let mut entries: Vec<RegionMapEntry> = Vec::new();
    let scale = if has_categorical {
        let accents: Vec<Color> = (0..6).map(|k| colors.named(&format!("accent{}", k + 1))).collect();
        let mut categories: Vec<(String, Color)> = Vec::new();
        for (i, &reg_opt) in resolved.iter().enumerate() {
            let Some(region_index) = reg_opt else { continue };
            let Some(cat_label) = str_points.get(i).and_then(|s| s.as_deref()).map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let color = match categories.iter().find(|(c, _)| c == cat_label) {
                Some((_, c)) => *c,
                None => {
                    let idx = categories.len();
                    let base = accents[idx % accents.len()];
                    let c = if idx < accents.len() { base } else { lighten_color(base, ((idx / accents.len()) as f32 * 0.25).min(0.6)) };
                    categories.push((cat_label.to_string(), c));
                    c
                }
            };
            let raw_name = names.get(i).copied().unwrap_or("").trim().to_string();
            let label_text = if show_category_label && show_value_label {
                format!("{raw_name}: {cat_label}")
            } else if show_value_label {
                cat_label.to_string()
            } else {
                raw_name.clone()
            };
            entries.push(RegionMapEntry {
                raw_name,
                region_index,
                value: None,
                category: Some(cat_label.to_string()),
                color,
                label_text,
            });
        }
        MapColorScale::Categorical { categories }
    } else {
        let vc = child(series, "valueColors");
        let default_max = colors.named("accent1");
        let default_min = lighten_color(default_max, 0.72);
        let min_color = vc.and_then(|v| child(v, "minColor")).and_then(|n| colors.in_parent(n, None)).unwrap_or(default_min);
        let max_color = vc.and_then(|v| child(v, "maxColor")).and_then(|n| colors.in_parent(n, None)).unwrap_or(default_max);
        let vcp = child(series, "valueColorPositions");
        let count_attr = vcp.and_then(|v| attr(v, "count")).and_then(|s| s.parse::<usize>().ok());
        let mid_color = vc.and_then(|v| child(v, "midColor")).and_then(|n| colors.in_parent(n, None)).or_else(|| {
            (count_attr == Some(3)).then(|| MapColorScale::lerp_color(min_color, max_color, 0.5))
        });

        let min_stop = parse_color_stop(vcp.and_then(|v| child(v, "min")), MapColorStopKind::ExtremeValue);
        let max_stop = parse_color_stop(vcp.and_then(|v| child(v, "max")), MapColorStopKind::ExtremeValue);
        let mid_stop = mid_color.map(|_| {
            parse_color_stop(vcp.and_then(|v| child(v, "mid")), MapColorStopKind::Percent(Number(50.0)))
        });

        let mut data_min = f64::INFINITY;
        let mut data_max = f64::NEG_INFINITY;
        for (i, v_opt) in parsed_vals.iter().enumerate() {
            if resolved.get(i).copied().flatten().is_some()
                && let Some(v) = v_opt
            {
                data_min = data_min.min(*v);
                data_max = data_max.max(*v);
            }
        }
        if !data_min.is_finite() || !data_max.is_finite() {
            data_min = 0.0;
            data_max = 0.0;
        }
        let span = data_max - data_min;
        let resolve_stop = |stop: MapColorStopKind, extreme: f64| -> f64 {
            match stop {
                MapColorStopKind::ExtremeValue => extreme,
                MapColorStopKind::Number(n) => n.0,
                MapColorStopKind::Percent(p) => data_min + span * (p.0 / 100.0),
            }
        };
        let lo = resolve_stop(min_stop, data_min);
        let hi = resolve_stop(max_stop, data_max);
        let mid = mid_stop.map(|ms| resolve_stop(ms, (lo + hi) * 0.5));
        let format_code = val_dim.and_then(|d| d.format.clone()).unwrap_or_else(|| "General".to_string());

        for (i, &reg_opt) in resolved.iter().enumerate() {
            let Some(region_index) = reg_opt else { continue };
            let Some(v) = parsed_vals.get(i).copied().flatten() else { continue };
            let color = if let (Some(mc), Some(mv)) = (mid_color, mid) {
                if hi <= lo {
                    mc
                } else if v <= mv {
                    let denom = mv - lo;
                    let t = if denom > 0.0 { ((v - lo) / denom) as f32 } else { 1.0 };
                    MapColorScale::lerp_color(min_color, mc, t)
                } else {
                    let denom = hi - mv;
                    let t = if denom > 0.0 { ((v - mv) / denom) as f32 } else { 1.0 };
                    MapColorScale::lerp_color(mc, max_color, t)
                }
            } else if hi <= lo {
                max_color
            } else {
                let t = ((v - lo) / (hi - lo)) as f32;
                MapColorScale::lerp_color(min_color, max_color, t)
            };
            let raw_name = names.get(i).copied().unwrap_or("").trim().to_string();
            let formatted = ibis_doc_model::format_number(v, &format_code);
            let label_text = match (show_category_label, show_value_label) {
                (true, true) => format!("{raw_name}\n{formatted}"),
                (false, true) => formatted,
                _ => raw_name.clone(),
            };
            entries.push(RegionMapEntry {
                raw_name,
                region_index,
                value: Some(Number(v)),
                category: None,
                color,
                label_text,
            });
        }
        MapColorScale::Continuous {
            min_color,
            mid_color,
            max_color,
            min_stop,
            mid_stop,
            max_stop,
            min_val: Number(lo),
            max_val: Number(hi),
            format_code,
        }
    };

    RegionMapChart {
        scope,
        series_name,
        projection,
        viewed_region,
        label_layout,
        show_category_label,
        show_value_label,
        border_color,
        border_width_emu,
        no_data_color,
        scale,
        entries,
        raw_point_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_doc_model::{ChartType, Grouping};

    /// Two sources are the same by what they hold, not by how the XML is written (a part written again has other spaces); other cells are another source.
    #[test]
    fn sources_are_compared_by_their_settings_and_references() {
        let source = |space: &str, cells: &str| {
            let raw = format!(r#"<cx:chartSpace xmlns:cx="{CX_NS}"><cx:chartData><cx:data id="0"><cx:numDim type="val"><cx:f>_xlchart.v1.1</cx:f></cx:numDim></cx:data></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="boxWhisker"><cx:layoutPr><cx:visibility meanLine="0"{space}/></cx:layoutPr></cx:series></cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>"#);
            let names = std::collections::HashMap::from([("_xlchart.v1.1".to_string(), cells.to_string())]);
            ibis_doc_model::ExSourceRef(std::sync::Arc::new(ExSourceImpl::new(raw, std::sync::Arc::new(names), Default::default())), true)
        };
        assert!(source("", "Sheet1!$A$1:$A$3") == source(" ", "Sheet1!$A$1:$A$3"));
        assert!(source("", "Sheet1!$A$1:$A$3") != source("", "Sheet1!$A$1:$A$4"));
    }

    const WATERFALL: &str = r#"<cx:chartSpace xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:data id="0"><cx:strDim type="cat"><cx:lvl ptCount="5"><cx:pt idx="0">Start</cx:pt><cx:pt idx="1">Up</cx:pt><cx:pt idx="2">Down</cx:pt><cx:pt idx="3">Across</cx:pt><cx:pt idx="4">End</cx:pt></cx:lvl></cx:strDim><cx:numDim type="val"><cx:lvl ptCount="5" formatCode="General"><cx:pt idx="0">100</cx:pt><cx:pt idx="1">40</cx:pt><cx:pt idx="2">-30</cx:pt><cx:pt idx="3">-130</cx:pt><cx:pt idx="4">-20</cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="waterfall"><cx:dataId val="0"/><cx:layoutPr><cx:subtotals><cx:idx val="0"/><cx:idx val="4"/></cx:subtotals></cx:layoutPr></cx:series></cx:plotAreaRegion><cx:axis id="0"><cx:catScaling gapWidth="0.5"/></cx:axis><cx:axis id="1"><cx:valScaling/></cx:axis></cx:plotArea></cx:chart></cx:chartSpace>"#;

    fn values(chart: &Chart, name: &str, which: usize) -> Vec<Option<f64>> {
        chart.groups[0].series.iter().filter(|s| s.name == name).nth(which).unwrap().values.iter().map(|v| v.map(|n| n.0)).collect()
    }

    #[test]
    fn waterfall_is_a_stacked_column_chart_with_a_hidden_base() {
        let doc = roxmltree::Document::parse(WATERFALL).unwrap();
        let theme = crate::theme::Theme::default();
        let colors = Colors::new(&theme, None, &[]);
        let chart = crate::chart::read_in(doc.root_element(), &colors, false).unwrap();
        let group = &chart.groups[0];
        assert_eq!(group.grouping, Grouping::Stacked);
        assert!(matches!(group.kind, ChartType::Bar { horizontal: false, gap_width: 50, overlap: 100 }));
        // Start (total 100), +40 from 100, −30 from 140, −130 from 110 (across
        // zero: to −20), then a total of −20.
        assert_eq!(values(&chart, "", 0), vec![None, Some(100.0), Some(110.0), None, None]);
        assert_eq!(values(&chart, "Increase", 0), vec![None, Some(40.0), None, None, None]);
        assert_eq!(values(&chart, "Decrease", 0), vec![None, None, Some(30.0), Some(110.0), None]);
        assert_eq!(values(&chart, "Decrease", 1), vec![None, None, None, Some(-20.0), None]);
        assert_eq!(values(&chart, "Total", 0), vec![Some(100.0), None, None, None, Some(-20.0)]);
        assert_eq!(chart.legend.as_ref().map(|l| l.hidden.clone()), None);
    }

    fn read_series_values(xml: &str) -> Chart {
        let doc = roxmltree::Document::parse(xml).unwrap();
        let theme = crate::theme::Theme::default();
        let colors = Colors::new(&theme, None, &[]);
        crate::chart::read_in(doc.root_element(), &colors, false).unwrap()
    }

    fn numeric_space(layout: &str, values: &[&str], binning: &str) -> String {
        let pts: String = values.iter().enumerate().map(|(i, v)| format!("<cx:pt idx=\"{i}\">{v}</cx:pt>")).collect();
        format!("<cx:chartSpace xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:cx=\"http://schemas.microsoft.com/office/drawing/2014/chartex\"><cx:chartData><cx:data id=\"0\"><cx:numDim type=\"val\"><cx:lvl ptCount=\"{}\" formatCode=\"General\">{pts}</cx:lvl></cx:numDim></cx:data></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId=\"{layout}\"><cx:dataId val=\"0\"/><cx:layoutPr>{binning}</cx:layoutPr></cx:series></cx:plotAreaRegion><cx:axis id=\"0\"><cx:catScaling gapWidth=\"0\"/></cx:axis><cx:axis id=\"1\"><cx:valScaling/></cx:axis></cx:plotArea></cx:chart></cx:chartSpace>", values.len())
    }

    #[test]
    fn histogram_counts_values_in_bins_closed_on_the_right() {
        // 1 2 2 3 3 3 4 4 5 7 in bins of 3 from 1: [1,4] (1 2 2 3 3 3 4 4 = 8), (4,7] (5 7 = 2).
        let xml = numeric_space("clusteredColumn", &["1", "2", "2", "3", "3", "3", "4", "4", "5", "7"], "<cx:binning intervalClosed=\"r\"><cx:binSize val=\"3\"/></cx:binning>");
        let chart = read_series_values(&xml);
        let series = &chart.groups[0].series[0];
        assert_eq!(series.categories, vec!["[1, 4]".to_string(), "(4, 7]".to_string()]);
        assert_eq!(series.values.iter().map(|v| v.map(|n| n.0)).collect::<Vec<_>>(), vec![Some(8.0), Some(2.0)]);
        assert!(matches!(chart.groups[0].kind, ChartType::Bar { gap_width: 0, .. }));
        // Closed on the left: [1,4) holds 1 2 2 3 3 3 (6), [4,7] 4 4 5 7 (4).
        let xml = numeric_space("clusteredColumn", &["1", "2", "2", "3", "3", "3", "4", "4", "5", "7"], "<cx:binning intervalClosed=\"l\"><cx:binSize val=\"3\"/></cx:binning>");
        let chart = read_series_values(&xml);
        assert_eq!(chart.groups[0].series[0].values.iter().map(|v| v.map(|n| n.0)).collect::<Vec<_>>(), vec![Some(6.0), Some(4.0)]);
        // A count of bins: 4 bins from 0 to 8.
        let xml = numeric_space("clusteredColumn", &["0", "1", "3", "5", "8"], "<cx:binning><cx:binCount val=\"4\"/></cx:binning>");
        let chart = read_series_values(&xml);
        assert_eq!(chart.groups[0].series[0].categories.len(), 4);
    }

    #[test]
    fn pareto_sorts_the_categories_and_adds_the_running_share() {
        let xml = r#"<cx:chartSpace xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex"><cx:chartData><cx:data id="0"><cx:strDim type="cat"><cx:lvl ptCount="3"><cx:pt idx="0">A</cx:pt><cx:pt idx="1">B</cx:pt><cx:pt idx="2">C</cx:pt></cx:lvl></cx:strDim><cx:numDim type="val"><cx:lvl ptCount="3" formatCode="General"><cx:pt idx="0">10</cx:pt><cx:pt idx="1">60</cx:pt><cx:pt idx="2">30</cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="pareto"><cx:dataId val="0"/></cx:series></cx:plotAreaRegion><cx:axis id="0"><cx:catScaling/></cx:axis><cx:axis id="1"><cx:valScaling/></cx:axis></cx:plotArea></cx:chart></cx:chartSpace>"#;
        let chart = read_series_values(xml);
        assert_eq!(chart.groups[0].series[0].categories, vec!["B".to_string(), "C".to_string(), "A".to_string()]);
        let share: Vec<f64> = chart.groups[1].series[0].values.iter().map(|v| v.unwrap().0).collect();
        assert_eq!(share, vec![0.6, 0.9, 1.0]);
        assert_eq!(chart.groups[1].kind, ChartType::Line);
    }
}

/// The cells a range holds, row by row: each cell's text, number and number format.
pub(crate) type CellGrid = Vec<Vec<(String, Option<f64>, String)>>;

/// The sheet and cells a reference names: the text of a `cx:f`, or the defined name it is (Excel writes the data of
/// a chartEx as hidden names, `_xlchart.v1.0`).
fn target_of(text: &str, names: &std::collections::HashMap<String, String>) -> Option<(String, ibis_doc_model::CellRange)> {
    let target = names.get(text).map(String::as_str).unwrap_or(text);
    let first = target.split(',').next()?;
    let (sheet, _) = first.rsplit_once('!')?;
    let sheet = ibis_calc::formula::unquote_sheet(sheet);
    Some((sheet, crate::xlsx::parse_range(first)?))
}

/// `xml` (a `cx:chartSpace`) with the data its dimensions name filled in from the cells: a `cx:lvl` for each
/// column of the range (the finest, the rightmost, first). When `replace_cached` is true (used by `chart_refresh`
/// after cell edits, K0242 T08), existing cached `cx:lvl` elements inside a resolved dimension are replaced;
/// on initial load (`replace_cached = false`), dimensions that already carry cached `cx:lvl` are kept untouched.
pub(crate) fn fill_refs(
    xml: &str,
    names: &std::collections::HashMap<String, String>,
    cells: &dyn Fn(&str, ibis_doc_model::CellRange) -> Option<CellGrid>,
    replace_cached: bool,
) -> String {
    let stripped = strip_geo_cache(xml);
    let Ok(doc) = roxmltree::Document::parse(&stripped) else { return stripped.into_owned() };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for dim in doc.descendants().filter(|n| n.is_element() && n.tag_name().namespace() == Some(CX_NS) && matches!(n.tag_name().name(), "strDim" | "numDim")) {
        if !replace_cached && child(dim, "lvl").is_some() {
            continue;
        }
        let Some(f) = child(dim, "f") else { continue };
        let Some((sheet, range)) = target_of(f.text().unwrap_or("").trim(), names) else { continue };
        let Some(grid) = cells(&sheet, range) else { continue };
        let columns = grid.first().map_or(0, Vec::len);
        let numeric = dim.tag_name().name() == "numDim";
        let tag = match dim.lookup_prefix(CX_NS) {
            Some(p) if !p.is_empty() => format!("{p}:"),
            _ => String::new(),
        };
        let mut out = String::new();
        for c in (0..columns).rev() {
            let format = grid.iter().find_map(|r| r.get(c).map(|x| x.2.clone())).filter(|_| numeric);
            out += &format!("<{tag}lvl ptCount=\"{}\"{}>", grid.len(), format.map(|f| format!(" formatCode=\"{}\"", escape(&f))).unwrap_or_default());
            for (i, row) in grid.iter().enumerate() {
                let Some((text, number, _)) = row.get(c) else { continue };
                let value = if numeric { number.map(ibis_calc::number_to_xml) } else if text.is_empty() { None } else { Some(text.clone()) };
                if let Some(v) = value {
                    out += &format!("<{tag}pt idx=\"{i}\">{}</{tag}pt>", escape(&v));
                }
            }
            out += &format!("</{tag}lvl>");
        }
        for existing_lvl in children(dim, "lvl") {
            let r = existing_lvl.range();
            edits.push((r.start, r.end, String::new()));
        }
        edits.push((f.range().end, f.range().end, out));
    }
    let mut text = stripped.into_owned();
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (start, end, s) in edits {
        text.replace_range(start..end, &s);
    }
    text
}

/// What a chartEx chart of a worksheet is made from: its part's XML, the names its data goes by, the theme.
#[derive(Debug)]
pub(crate) struct ExSourceImpl {
    raw: String,
    names: std::sync::Arc<std::collections::HashMap<String, String>>,
    theme: std::sync::Arc<crate::theme::Theme>,
}

impl ExSourceImpl {
    pub(crate) fn new(raw: String, names: std::sync::Arc<std::collections::HashMap<String, String>>, theme: std::sync::Arc<crate::theme::Theme>) -> Self {
        Self { raw: strip_geo_cache(&raw).into_owned(), names, theme }
    }

    /// The chart made from `cells`, as a worksheet's chartEx chart is read.
    pub(crate) fn chart(&self, cells: &dyn Fn(&str, ibis_doc_model::CellRange) -> Option<CellGrid>) -> Option<Chart> {
        let xml = fill_refs(&self.raw, &self.names, cells, true);
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let colors = Colors::new(&self.theme, None, &[]);
        let mut chart = crate::chart::read(doc.root_element(), &colors)?;
        chart.excel_layout = true;
        if child(doc.root_element(), "spPr").is_none() && chart.border.is_none() {
            chart.border = Some(ibis_doc_model::Stroke::solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0x868686)), 9_525));
        }
        Some(chart)
    }
}

impl ibis_doc_model::ChartExSource for ExSourceImpl {
    fn rebuild(&self, cells: &dyn Fn(&str, ibis_doc_model::CellRange) -> Option<CellGrid>) -> Option<Chart> {
        self.chart(cells)
    }

    fn options(&self) -> ibis_doc_model::ChartExOptions {
        use ibis_doc_model::{BinBy, ChartExOptions, Number};
        let mut o = ChartExOptions { closed_right: true, ..ChartExOptions::default() };
        let Ok(doc) = roxmltree::Document::parse(&self.raw) else { return o };
        if let Some(cat_scaling) = doc.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(CX_NS) && n.tag_name().name() == "catScaling") {
            if let Some(gw) = attr(cat_scaling, "gapWidth").and_then(|v| v.parse::<f64>().ok()) {
                o.gap_width = Some((gw * 100.0).round() as u32);
            }
        }
        let Some(series) = doc.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(CX_NS) && n.tag_name().name() == "series") else { return o };
        if let Some(layout) = child(series, "layoutPr") {
            if let Some(sub) = child(layout, "subtotals") {
                o.subtotals = children(sub, "idx").filter_map(|i| attr(i, "val").and_then(|v| v.parse().ok())).collect();
            }
            if let Some(bins) = child(layout, "binning") {
                o.closed_right = attr(bins, "intervalClosed") != Some("l");
                o.underflow = attr(bins, "underflow").and_then(|v| v.parse().ok()).map(Number);
                o.overflow = attr(bins, "overflow").and_then(|v| v.parse().ok()).map(Number);
                let value = |name: &str| child(bins, name).and_then(|n| attr(n, "val").map(str::to_string).or_else(|| n.text().map(|t| t.trim().to_string())));
                if let Some(w) = value("binSize").and_then(|v| v.parse::<f64>().ok()) {
                    o.bin_by = BinBy::Width(Number(w));
                } else if let Some(c) = value("binCount").and_then(|v| v.parse::<u32>().ok()) {
                    o.bin_by = BinBy::Count(c);
                }
            }
            if is_box_whisker(&self.raw) {
                let flag = |name: &str, default: bool| child(layout, "visibility").and_then(|v| attr(v, name)).map_or(default, |v| v == "1" || v == "true");
                o.box_mean_marker = flag("meanMarker", true);
                o.box_mean_line = flag("meanLine", false);
                o.box_outliers = flag("outliers", true);
                o.box_inclusive = child(layout, "statistics").and_then(|s| attr(s, "quartileMethod")) == Some("inclusive");
            }
            if is_treemap(&self.raw) {
                o.treemap_overlapping = child(layout, "parentLabelLayout").and_then(|p| attr(p, "val")) == Some("overlapping");
            }
        }
        o
    }

    /// (Those a hidden name stands for, `_xlchart.v1.3`, as the name says.)
    fn references(&self) -> Vec<String> {
        let Ok(doc) = roxmltree::Document::parse(&self.raw) else { return Vec::new() };
        let written = doc.descendants().filter(|n| n.is_element() && n.tag_name().namespace() == Some(CX_NS) && n.tag_name().name() == "f").filter_map(|n| n.text());
        written.map(str::trim).map(|f| self.names.get(f).cloned().unwrap_or_else(|| f.to_string())).collect()
    }

    fn with_options(&self, o: &ibis_doc_model::ChartExOptions) -> Option<ibis_doc_model::ExSourceRef> {
        use ibis_doc_model::BinBy;
        let mut doc = ibis_ooxml::XmlDocument::parse(self.raw.as_bytes()).ok()?;
        let root = doc.root_element()?;
        let tag = match doc.lookup_prefix(root, CX_NS) {
            Some(p) if !p.is_empty() => format!("{p}:"),
            _ => String::new(),
        };
        let series = doc.descendants(root).into_iter().find(|&n| doc.local_name(n) == "series")?;
        let layout = match doc.child(series, "layoutPr") {
            Some(l) => l,
            None => {
                let at = doc.elements(series).position(|c| matches!(doc.local_name(c), "axisId" | "extLst")).unwrap_or_else(|| doc.children(series).len());
                // (An index among the children, not only the elements: put it before the first of them.)
                let index = doc.children(series).iter().position(|&c| doc.is_element(c) && matches!(doc.local_name(c), "axisId" | "extLst")).unwrap_or(doc.children(series).len());
                let _ = at;
                doc.insert_element(series, index, &format!("{tag}layoutPr"))
            }
        };
        // Totals (a waterfall): written when the chart already has them or some are set.
        if let Some(old) = doc.child(layout, "subtotals") {
            doc.detach(old);
        }
        if !o.subtotals.is_empty() || self.options().subtotals != o.subtotals || doc.descendants(layout).iter().all(|&n| doc.local_name(n) != "binning") && is_waterfall(&self.raw) {
            let sub = doc.insert_element(layout, 0, &format!("{tag}subtotals"));
            let mut sorted = o.subtotals.clone();
            sorted.sort_unstable();
            sorted.dedup();
            for i in sorted {
                let idx = doc.append_element(sub, &format!("{tag}idx"));
                doc.set_attr(idx, "val", &i.to_string());
            }
        }
        // Bins (a histogram).
        if let Some(bins) = doc.child(layout, "binning") {
            doc.detach(bins);
        }
        let wants_bins = o.bin_by != BinBy::Auto || o.underflow.is_some() || o.overflow.is_some() || !o.closed_right || self.raw.contains("binning");
        if wants_bins {
            let end = doc.children(layout).len();
            let bins = doc.insert_element(layout, end, &format!("{tag}binning"));
            doc.set_attr(bins, "intervalClosed", if o.closed_right { "r" } else { "l" });
            if let Some(u) = o.underflow {
                doc.set_attr(bins, "underflow", &ibis_calc::number_to_xml(u.0));
            }
            if let Some(v) = o.overflow {
                doc.set_attr(bins, "overflow", &ibis_calc::number_to_xml(v.0));
            }
            match o.bin_by {
                BinBy::Auto => {}
                BinBy::Width(w) => {
                    let n = doc.append_element(bins, &format!("{tag}binSize"));
                    doc.set_attr(n, "val", &ibis_calc::number_to_xml(w.0));
                }
                BinBy::Count(c) => {
                    let n = doc.append_element(bins, &format!("{tag}binCount"));
                    doc.set_attr(n, "val", &c.to_string());
                }
            }
        }
        // Box & Whisker settings.
        if is_box_whisker(&self.raw) {
            if let Some(vis) = doc.child(layout, "visibility") {
                doc.detach(vis);
            }
            if let Some(stat) = doc.child(layout, "statistics") {
                doc.detach(stat);
            }
            let vis = doc.append_element(layout, &format!("{tag}visibility"));
            doc.set_attr(vis, "meanMarker", if o.box_mean_marker { "1" } else { "0" });
            doc.set_attr(vis, "meanLine", if o.box_mean_line { "1" } else { "0" });
            doc.set_attr(vis, "nonoutliers", "0");
            doc.set_attr(vis, "outliers", if o.box_outliers { "1" } else { "0" });

            let stat = doc.append_element(layout, &format!("{tag}statistics"));
            doc.set_attr(stat, "quartileMethod", if o.box_inclusive { "inclusive" } else { "exclusive" });
        }
        // Treemap settings.
        if is_treemap(&self.raw) {
            if let Some(parent) = doc.child(layout, "parentLabelLayout") {
                doc.detach(parent);
            }
            let parent = doc.append_element(layout, &format!("{tag}parentLabelLayout"));
            doc.set_attr(parent, "val", if o.treemap_overlapping { "overlapping" } else { "banner" });
        }
        // Gap width setting (<cx:catScaling gapWidth="..."/>).
        if let Some(gap) = o.gap_width {
            let cat_scaling = doc.descendants(root).into_iter().find(|&n| doc.local_name(n) == "catScaling");
            if let Some(cat_scaling) = cat_scaling {
                let frac = gap as f64 / 100.0;
                doc.set_attr(cat_scaling, "gapWidth", &ibis_calc::number_to_xml(frac));
            } else if let Some(axis) = doc.descendants(root).into_iter().find(|&n| doc.local_name(n) == "axis") {
                let frac = gap as f64 / 100.0;
                let cs = doc.insert_element(axis, 0, &format!("{tag}catScaling"));
                doc.set_attr(cs, "gapWidth", &ibis_calc::number_to_xml(frac));
            }
        }
        let raw = String::from_utf8(doc.to_bytes()).ok()?;
        Some(ibis_doc_model::ExSourceRef(std::sync::Arc::new(ExSourceImpl { raw, names: self.names.clone(), theme: self.theme.clone() }), true))
    }

    fn xml(&self) -> String {
        self.raw.clone()
    }

    fn rewrite_references(&self, f: &dyn Fn(&str) -> String) -> Option<ibis_doc_model::ExSourceRef> {
        let mut doc = ibis_ooxml::XmlDocument::parse(self.raw.as_bytes()).ok()?;
        let root = doc.root_element()?;
        let mut raw_changed = false;
        for node in doc.descendants(root) {
            if doc.local_name(node) == "f" {
                let text = doc.text(node);
                if !text.is_empty() {
                    let next = f(&text);
                    if next != text {
                        doc.set_text(node, &next);
                        raw_changed = true;
                    }
                }
            }
        }
        let mut names_changed = false;
        let mut new_names = (*self.names).clone();
        for val in new_names.values_mut() {
            let next = f(val);
            if next != *val {
                *val = next;
                names_changed = true;
            }
        }
        if !raw_changed && !names_changed {
            return None;
        }
        let raw = if raw_changed {
            String::from_utf8(doc.to_bytes()).ok()?
        } else {
            self.raw.clone()
        };
        let names = if names_changed {
            std::sync::Arc::new(new_names)
        } else {
            self.names.clone()
        };
        Some(ibis_doc_model::ExSourceRef(std::sync::Arc::new(ExSourceImpl { raw, names, theme: self.theme.clone() }), true))
    }
}

fn is_waterfall(raw: &str) -> bool {
    raw.contains("layoutId=\"waterfall\"")
}

fn is_box_whisker(raw: &str) -> bool {
    raw.contains("layoutId=\"boxWhisker\"")
}

fn is_treemap(raw: &str) -> bool {
    raw.contains("layoutId=\"treemap\"")
}
