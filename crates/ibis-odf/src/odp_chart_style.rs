// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The formatting of an embedded chart of an `.odp` (ODF 1.3 chapter 11: the chart's automatic styles) written into the `c:chartSpace` made
//! by the `.ods` chart writer, as PowerPoint writes it when it saves the `.odp` as `.pptx` (measured with topptx on 007: the title's
//! `a:defRPr sz` is the title paragraph style's font size in hundredths of a point (0.25861in = 1862), the axis text 0.13889in = 1000, the
//! data labels 0.16625in = 1197, a grid line's `a:ln w` is `svg:stroke-width` in EMU (0.01042in = 9528) with its `svg:stroke-color`, the
//! axis line, the tick marks, the legend's text, the chart area's and the plot area's fill and outline come from their styles).

use std::collections::HashMap;
use std::fmt::Write;

use roxmltree::Node;

const CHART: &str = "urn:oasis:names:tc:opendocument:xmlns:chart:1.0";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const DR3D: &str = "urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0";
const SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";

type Props = HashMap<String, String>;

/// The properties of every automatic style by name (the attributes of its property elements by local name).
fn styles_of(root: Node) -> HashMap<String, Props> {
    let mut styles: HashMap<String, Props> = HashMap::new();
    for holder in root.children().filter(|c| c.is_element() && c.tag_name().name() == "automatic-styles") {
        for st in holder.children().filter(|c| c.is_element() && c.tag_name().name() == "style") {
            let Some(name) = st.attribute((STYLE, "name")) else { continue };
            let entry = styles.entry(name.to_string()).or_default();
            if let Some(d) = st.attribute((STYLE, "data-style-name")) {
                entry.insert("data-style-name".to_string(), d.to_string());
            }
            for props in st.children().filter(|c| c.is_element()) {
                for a in props.attributes() {
                    entry.insert(a.name().to_string(), a.value().to_string());
                }
            }
        }
    }
    styles
}

/// The number format code of the data style `name` of the document's automatic styles (`number:number-style`, `percentage-style`...), `None` for General.
fn data_code(root: Node, name: &str) -> Option<String> {
    crate::ods::chart::data_style_codes(root).remove(name).filter(|code| code != "General")
}

/// A length in points ("0.13889in", "10pt", "0.5cm").
fn points(v: &str) -> Option<f64> {
    let v = v.trim();
    let (n, k) = if let Some(n) = v.strip_suffix("in") {
        (n, 72.0)
    } else if let Some(n) = v.strip_suffix("pt") {
        (n, 1.0)
    } else if let Some(n) = v.strip_suffix("cm") {
        (n, 72.0 / 2.54)
    } else if let Some(n) = v.strip_suffix("mm") {
        (n, 72.0 / 25.4)
    } else {
        return None;
    };
    Some(n.trim().parse::<f64>().ok()? * k)
}

fn rgb(v: &str) -> Option<String> {
    let v = v.trim().strip_prefix('#')?;
    (v.len() == 6).then(|| v.to_ascii_uppercase())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `a:defRPr` (or `a:rPr`) of the text properties of a style.
fn text_props(m: &Props, tag: &str, lang: bool) -> String {
    let mut attrs = String::new();
    if lang {
        attrs.push_str(r#" lang="ja-JP""#);
    }
    if let Some(sz) = m.get("font-size").and_then(|v| points(v)) {
        let _ = write!(attrs, r#" sz="{}""#, (sz * 100.0).round() as i64);
    }
    let _ = write!(attrs, r#" b="{}""#, u8::from(m.get("font-weight").is_some_and(|w| w == "bold")));
    let _ = write!(attrs, r#" i="{}""#, u8::from(m.get("font-style").is_some_and(|w| w == "italic")));
    let mut inner = String::new();
    if let Some(c) = m.get("color").and_then(|c| rgb(c)) {
        let _ = write!(inner, r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
    }
    if let Some(f) = m.get("font-family") {
        let _ = write!(inner, r#"<a:latin typeface="{}"/>"#, esc(f.trim_matches('\'')));
    }
    if let Some(f) = m.get("font-family-asian") {
        let _ = write!(inner, r#"<a:ea typeface="{}"/>"#, esc(f.trim_matches('\'')));
    }
    format!("<a:{tag}{attrs}>{inner}</a:{tag}>")
}

/// `c:txPr` of the text properties of a style.
fn tx_pr(m: &Props) -> String {
    format!(
        r#"<c:txPr><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang="ja-JP"/></a:p></c:txPr>"#,
        text_props(m, "defRPr", false)
    )
}

/// `a:ln` of the graphic properties of a style.
fn line(m: &Props) -> String {
    match m.get("stroke").map(String::as_str) {
        Some("solid") => {
            let w = m.get("stroke-width").and_then(|v| points(v)).map(|p| format!(r#" w="{}""#, (p * 12_700.0).round() as i64)).unwrap_or_default();
            match m.get("stroke-color").and_then(|c| rgb(c)) {
                Some(c) => format!(r#"<a:ln{w}><a:solidFill><a:srgbClr val="{c}"/></a:solidFill></a:ln>"#),
                None => format!("<a:ln{w}/>"),
            }
        }
        Some("none") => "<a:ln><a:noFill/></a:ln>".to_string(),
        _ => String::new(),
    }
}

/// The line of a regression curve's style: its width, colour and round cap. A dashed stroke is drawn whole: the corpus's only dash (`a8`,
/// PowerPoint's own for its curves) is written back by PowerPoint as `a:custDash` with dashes and no gaps; other dashes are not measured.
fn trend_line(m: &Props) -> String {
    if m.get("stroke").map(String::as_str) == Some("none") {
        return "<a:ln><a:noFill/></a:ln>".to_string();
    }
    let w = m.get("stroke-width").and_then(|v| points(v)).map(|p| format!(r#" w="{}""#, (p * 12_700.0).round() as i64)).unwrap_or_default();
    let cap = if m.get("stroke-linecap").map(String::as_str) == Some("round") { r#" cap="rnd""# } else { "" };
    let fill = m.get("stroke-color").and_then(|c| rgb(c)).map(|c| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#)).unwrap_or_default();
    format!("<a:ln{w}{cap}>{fill}</a:ln>")
}

/// `c:spPr` of the graphic properties of a style: its fill and its outline.
fn sp_pr(m: &Props) -> String {
    let fill = match m.get("fill").map(String::as_str) {
        Some("none") => "<a:noFill/>".to_string(),
        Some("solid") => m.get("fill-color").and_then(|c| rgb(c)).map(|c| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#)).unwrap_or_default(),
        _ => String::new(),
    };
    format!("<c:spPr>{fill}{}</c:spPr>", line(m))
}

fn tick(m: &Props, which: &str) -> &'static str {
    let on = |k: &str| m.get(k).is_some_and(|v| v == "true");
    match (on(&format!("tick-marks-{which}-inner")), on(&format!("tick-marks-{which}-outer"))) {
        (true, true) => "cross",
        (true, false) => "in",
        (false, true) => "out",
        _ => "none",
    }
}

/// The part of `xml` from the first `open` to the matching `close` (the first one after it), as byte positions.
fn span(xml: &str, from: usize, open: &str, close: &str) -> Option<(usize, usize)> {
    let a = xml[from..].find(open)? + from;
    let b = xml[a..].find(close)? + a + close.len();
    Some((a, b))
}

/// The plot area's box as PowerPoint reads it from an `.odp` whose plot area's style says `chart:auto-position` (ODF 1.3 19.15): the
/// `chart:plot-area` `svg:width` and `svg:height` are the whole plot area with its axis labels (`c:layoutTarget` outer, not the inside of
/// the axes `read` assumed), and its `svg:x` and `svg:y` are kept only when the position is not automatic (`false`); an automatic one is put
/// at the chart's top left (x = y = 0). Measured with topptx on the 99 charts of the corpus that have a box: the 25 whose
/// `chart:auto-position` is false keep svg:x/svg:y, the 74 whose is true have x = y = 0, all 99 have w = svg:width / chart width,
/// h = svg:height / chart height and no `c:layoutTarget`; in PowerPoint's PDF of an `.odp` whose plot area is automatic, changing svg:x or
/// svg:y leaves the page as it was, changing svg:width or svg:height moves the plot. A plot area without the attribute is left as it was.
pub(crate) fn powerpoint_plot_layout(layout: ibis_formats::xls_chart::PlotLayout, content: &str) -> ibis_formats::xls_chart::PlotLayout {
    let auto = (|| {
        let doc = crate::parse_lenient(content, true)?;
        let root = doc.root_element();
        let chart_el = root.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(CHART) && n.tag_name().name() == "chart")?;
        let plot = chart_el.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "plot-area")?;
        let name = plot.attribute((CHART, "style-name"))?;
        styles_of(root).get(name)?.get("auto-position").map(|v| v != "false")
    })();
    match auto {
        None => layout,
        Some(false) => ibis_formats::xls_chart::PlotLayout { inner: false, ..layout },
        Some(true) => ibis_formats::xls_chart::PlotLayout { inner: false, x: 0.0, y: 0.0, ..layout },
    }
}

/// `xml` (a chart part made by the `.ods` chart writer) with the formatting of the chart whose `content.xml` is `content`.
pub(crate) fn style_chart(xml: String, content: &str, reversed: bool) -> String {
    let Some(doc) = crate::parse_lenient(content, true) else { return xml };
    let root = doc.root_element();
    let styles = styles_of(root);
    let empty = Props::new();
    let style = |n: Node| -> &Props { n.attribute((CHART, "style-name")).and_then(|s| styles.get(s)).unwrap_or(&empty) };
    let Some(chart_el) = root.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(CHART) && n.tag_name().name() == "chart") else { return xml };
    let Some(plot) = chart_el.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "plot-area") else { return xml };
    let mut xml = xml;

    // The title: the title paragraph's style, else the title's own.
    if let Some(title) = chart_el.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "title") {
        let p_style = title.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(TEXT) && n.tag_name().name() == "p").and_then(|p| p.attribute((TEXT, "style-name")));
        let m = p_style.and_then(|s| styles.get(s)).unwrap_or_else(|| style(title));
        if let Some((a, b)) = span(&xml, 0, "<c:title>", "</c:title>") {
            let part = &xml[a..b];
            if part.contains("<a:p><a:r><a:t>") && !part.contains("<a:defRPr") {
                let algn = if m.get("text-align").is_none_or(|t| t == "center") { r#" algn="ctr""# } else { "" };
                let new = part
                    .replacen("<a:bodyPr/>", r#"<a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"/>"#, 1)
                    .replacen("<a:p><a:r><a:t>", &format!("<a:p><a:pPr{algn}>{}</a:pPr><a:r>{}<a:t>", text_props(m, "defRPr", false), text_props(m, "rPr", true)), 1)
                    .replacen(r#"<c:overlay val="0"/>"#, r#"<c:overlay val="0"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>"#, 1);
                xml.replace_range(a..b, &new);
            }
        }
    }

    // The axes: x then y of the primary pair, then the secondary pair.
    let axes: Vec<Node> = plot.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "axis").collect();
    let axis_of = |dimension: &str, nth: usize| axes.iter().filter(|a| a.attribute((CHART, "dimension")) == Some(dimension)).nth(nth).copied();
    let mut seen = [0usize; 2];
    let mut at = 0usize;
    loop {
        let next_cat = xml[at..].find("<c:catAx>").map(|i| i + at);
        let next_val = xml[at..].find("<c:valAx>").map(|i| i + at);
        let (start, is_cat) = match (next_cat, next_val) {
            (Some(c), Some(v)) if c < v => (c, true),
            (Some(c), None) => (c, true),
            (_, Some(v)) => (v, false),
            _ => break,
        };
        let close = if is_cat { "</c:catAx>" } else { "</c:valAx>" };
        let Some((a, b)) = span(&xml, start, if is_cat { "<c:catAx>" } else { "<c:valAx>" }, close) else { break };
        // A chart with no category axis (a scatter) has its x axis a value axis.
        let dimension = if is_cat || (!xml.contains("<c:catAx>") && seen[1] == 0 && !xml[..a].contains("<c:valAx>")) { "x" } else { "y" };
        let idx = usize::from(dimension == "y");
        let odf = axis_of(dimension, seen[idx]);
        seen[idx] += 1;
        let mut new = xml[a..b].to_string();
        if let Some(odf) = odf {
            let m = style(odf);
            // An axis whose style says `chart:visible="false"` (ODF 1.3 20.29) is a deleted axis: no line, no tick marks, no labels
            // (measured with topptx on the 13 decks of the corpus that have one: all 47 such x and y axes are `c:delete val="1"` and
            // every other axis is not).
            if m.get("visible").map(String::as_str) == Some("false") {
                new = new.replacen(r#"<c:delete val="0"/>"#, r#"<c:delete val="1"/>"#, 1);
            }
            // Where the axis crosses the other one (`chart:axis-position`, ODF 1.3 20.21): `end` is at the other axis's maximum, a number
            // at that value (measured with topptx: the y axes of 054, 098, 099 and 137 with `end` are `c:crosses val="max"`, 054's y axis
            // at 5 is `c:crossesAt val="5"`, 037's x axis at 0 `c:crossesAt val="0"`; `start` stays automatic).
            // A y axis drawn upright is on the side its position says: `start` is `c:axPos l` crossing automatically, `end` `r` (topptx: the
            // 12 primary and 1 secondary y axes at `start` are `l`, the 1 primary at `end` is `r`; a secondary axis is otherwise written at
            // the right, crossing at the maximum).
            if dimension == "y" && (new.contains(r#"<c:axPos val="l"/>"#) || new.contains(r#"<c:axPos val="r"/>"#)) {
                match m.get("axis-position").map(String::as_str) {
                    Some("start") => {
                        new = new.replacen(r#"<c:axPos val="r"/>"#, r#"<c:axPos val="l"/>"#, 1).replacen(r#"<c:crosses val="max"/>"#, r#"<c:crosses val="autoZero"/>"#, 1);
                    }
                    Some("end") => new = new.replacen(r#"<c:axPos val="l"/>"#, r#"<c:axPos val="r"/>"#, 1),
                    _ => {}
                }
            }
            match m.get("axis-position").map(String::as_str) {
                Some("end") => new = new.replacen(r#"<c:crosses val="autoZero"/>"#, r#"<c:crosses val="max"/>"#, 1),
                Some(v) if v.parse::<f64>().is_ok_and(f64::is_finite) => new = new.replacen(r#"<c:crosses val="autoZero"/>"#, &format!(r#"<c:crossesAt val="{v}"/>"#), 1),
                _ => {}
            }
            // Where the axis's labels are (`chart:axis-label-position`, ODF 1.3 20.20): `outside-start` beside the other axis's minimum is
            // `c:tickLblPos low`, `outside-end` beside its maximum `high` (measured with topptx over the corpus: the 17 axes at outside-start
            // are all `low`, the 8 at outside-end all `high`, the 297 near-axis ones `nextTo`).
            match m.get("axis-label-position").map(String::as_str) {
                Some("outside-start") => new = new.replacen(r#"<c:tickLblPos val="nextTo"/>"#, r#"<c:tickLblPos val="low"/>"#, 1),
                Some("outside-end") => new = new.replacen(r#"<c:tickLblPos val="nextTo"/>"#, r#"<c:tickLblPos val="high"/>"#, 1),
                _ => {}
            }
            if !new.contains("<c:majorTickMark") {
                new = new.replacen("<c:tickLblPos", &format!(r#"<c:majorTickMark val="{}"/><c:minorTickMark val="{}"/><c:tickLblPos"#, tick(m, "major"), tick(m, "minor")), 1);
            }
            if !new.contains("<c:txPr>") {
                new = new.replacen("<c:crossAx", &format!("{}{}<c:crossAx", sp_pr(m), tx_pr(m)), 1);
            }
            // Grid lines: the style of the grid the axis names.
            for (class, tag) in [("major", "majorGridlines"), ("minor", "minorGridlines")] {
                let grid = odf.children().find(|g| g.is_element() && g.tag_name().namespace() == Some(CHART) && g.tag_name().name() == "grid" && g.attribute((CHART, "class")) == Some(class));
                if let Some(g) = grid {
                    new = new.replacen(&format!("<c:{tag}/>"), &format!("<c:{tag}><c:spPr>{}</c:spPr></c:{tag}>", line(style(g))), 1);
                }
            }
        }
        xml.replace_range(a..b, &new);
        at = a + new.len();
    }

    // The legend.
    if let Some(legend) = chart_el.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "legend") {
        if let Some((a, b)) = span(&xml, 0, "<c:legend>", "</c:legend>") {
            if !xml[a..b].contains("<c:txPr>") {
                let m = style(legend);
                let new = xml[a..b].replacen("</c:legend>", &format!("{}{}</c:legend>", sp_pr(m), tx_pr(m)), 1);
                xml.replace_range(a..b, &new);
            }
        }
        // A legend placed by hand (`style:legend-expansion="custom"` with svg:x, svg:y, svg:width and svg:height, ODF 1.3 11.3) is
        // `c:layout/c:manualLayout` with the box as fractions of the chart: PowerPoint writes exactly these (measured with topptx on the
        // playground's earnings-presentation saved as ODP: 43.74pt / 496.15pt = 0.0882 for x, likewise y, w and h).
        let size = |n: Node, name: &str| n.attribute((SVG, name)).and_then(points);
        let chart_size = (size(chart_el, "width"), size(chart_el, "height"));
        let legend_box = (size(legend, "x"), size(legend, "y"), size(legend, "width"), size(legend, "height"));
        if let ((Some(cw), Some(ch)), (Some(x), Some(y), Some(w), Some(h))) = (chart_size, legend_box) {
            if cw > 0.0 && ch > 0.0 && w > 0.0 && h > 0.0 {
                if let Some((a, b)) = span(&xml, 0, "<c:legend>", "</c:legend>") {
                    if !xml[a..b].contains("<c:layout>") {
                        let layout = format!(
                            r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="{}"/><c:y val="{}"/><c:w val="{}"/><c:h val="{}"/></c:manualLayout></c:layout>"#,
                            x / cw,
                            y / ch,
                            w / cw,
                            h / ch
                        );
                        // CT_Legend: legendPos, legendEntry*, layout, overlay, spPr, txPr.
                        let at = ["<c:overlay", "<c:spPr", "<c:txPr", "</c:legend>"].iter().filter_map(|t| xml[a..b].find(t)).min().map_or(b, |i| a + i);
                        xml.insert_str(at, &layout);
                    }
                }
            }
        }
    }

    // The data labels of each series (the series the writer kept, in order).
    let mut series: Vec<Node> = plot.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "series").collect();
    if reversed {
        series.reverse();
    }
    let mut at = 0usize;
    let mut kept = series.iter();
    while let Some((a, b)) = span(&xml, at, "<c:ser>", "</c:ser>") {
        let Some(s) = kept.next() else { break };
        let sm = style(*s);
        let number = sm.get("data-label-number").map(String::as_str).unwrap_or("none");
        let mut new = xml[a..b].to_string();
        // The outline of a filled series (bars, areas): PowerPoint writes `a:ln` from the series' stroke, `<a:ln><a:noFill/></a:ln>` for
        // `draw:stroke="none"` (measured with topptx on 007: 0.01042in solid #4f7ae9 is `a:ln w="9528"` with that colour).
        if let (Some(i), Some(j)) = (new.find("<c:spPr>"), new.find("</c:spPr>")) {
            if i < j && !new[i..j].contains("<a:ln") {
                let ln = line(sm);
                new.insert_str(j, &ln);
            }
        }
        // The marker of a line or scatter series: `chart:symbol-type="named-symbol"` with a `chart:symbol-name` DrawingML has too is
        // `<c:marker><c:symbol val="NAME"/><c:size val="N"/></c:marker>` with no fill of its own, N the symbol's width in points (0.06944in
        // = 5; measured with topptx over the corpus: 25 of 25 circles and 1 of 1 square, whatever the series' fill and stroke). A series of
        // `chart:symbol-type="automatic"` has no `c:marker`, the chart's automatic marker (15 of 15).
        match (sm.get("symbol-type").map(String::as_str), sm.get("symbol-name").map(String::as_str)) {
            (Some("named-symbol"), Some(name @ ("circle" | "square" | "diamond" | "star" | "x" | "plus" | "arrow-up"))) => {
                // The triangle as this app and LibreOffice write it (Excel 365 writes a triangle as `automatic`, and reads this one as its automatic marker; GitHub issue #249).
                let name = if name == "arrow-up" { "triangle" } else { name };
                if let (Some(i), Some(j)) = (new.find("<c:marker>"), new.find("</c:marker>")) {
                    if let Some(w) = sm.get("symbol-width").and_then(|v| points(v)) {
                        let marker = format!(r#"<c:marker><c:symbol val="{name}"/><c:size val="{}"/>"#, w.round().clamp(2.0, 72.0) as i64);
                        new.replace_range(i..j, &marker);
                    }
                }
            }
            (Some("none"), _) => {
                if let (Some(i), Some(j)) = (new.find("<c:marker>"), new.find("</c:marker>")) {
                    new.replace_range(i..j, r#"<c:marker><c:symbol val="none"/>"#);
                }
            }
            (Some("automatic"), _) => {
                if let (Some(i), Some(j)) = (new.find("<c:marker>"), new.find("</c:marker>")) {
                    new.replace_range(i..j + "</c:marker>".len(), "");
                }
            }
            _ => {}
        }
        if number != "none" && !new.contains("<c:dLbls>") {
            let label = s.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "data-label");
            let lm = label.map(|l| style(l)).unwrap_or(&empty);
            let val = u8::from(number == "value" || number == "value-and-percentage");
            let pct = u8::from(number == "percentage" || number == "value-and-percentage");
            let points = point_labels(*s, chart_el, &styles);
            // `chart:data-label-text="true"` shows the category name; a solid fill of the label's style is the box behind it; the label
            // at `chart:label-position="outside"` of a pie is outside its slice (`c:dLblPos outEnd`).
            let cat = u8::from(sm.get("data-label-text").is_some_and(|v| v == "true"));
            let boxed = if lm.get("fill").is_some_and(|f| f == "solid") && lm.get("fill-color").and_then(|c| rgb(c)).is_some() {
                format!(r#"<c:spPr>{}<a:ln><a:noFill/></a:ln></c:spPr>"#, sp_pr(lm).trim_start_matches("<c:spPr>").split("<a:ln").next().unwrap_or_default())
            } else {
                "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>".to_string()
            };
            // The labels' number format (`style:data-style-name` of the series' style, when it is not linked to the source: `chart:link-data-style-to-source` false): `c:numFmt`. In a label
            // that shows a percentage it is the percentage's (`0.0%`), the value keeps the source's format (Excel's reading of the one `c:numFmt`; GitHub issue #249).
            let num_fmt = sm
                .get("data-style-name")
                .filter(|_| sm.get("link-data-style-to-source").map(String::as_str) == Some("false"))
                .and_then(|name| data_code(root, name))
                .map(|code| format!(r#"<c:numFmt formatCode="{}" sourceLinked="0"/>"#, code.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")))
                .unwrap_or_default();
            let position = if sm.get("label-position").is_some_and(|v| v == "outside") && xml.contains("<c:pieChart>") { r#"<c:dLblPos val="outEnd"/>"# } else { "" };
            let d = format!(
                r#"<c:dLbls>{points}{num_fmt}{boxed}{}{position}<c:showLegendKey val="0"/><c:showVal val="{val}"/><c:showCatName val="{cat}"/><c:showSerName val="0"/><c:showPercent val="{pct}"/><c:showBubbleSize val="0"/></c:dLbls>"#,
                tx_pr(lm)
            );
            for marker in ["<c:cat>", "<c:xVal>", "<c:val>"] {
                if new.contains(marker) {
                    new = new.replacen(marker, &format!("{d}{marker}"), 1);
                    break;
                }
            }
        }
        // A regression curve of the series (`chart:regression-curve`, ODF 1.3 11.13) is its `c:trendline` (measured with topptx: the 14
        // linear curves of the corpus are 14 `c:trendline` of type linear, their line the curve's style). The types ODF and DrawingML share by
        // name are kept; the polynomial and the moving average need their degree and period, not measured, and are left out.
        if !new.contains("<c:trendline>") {
            let mut trends = String::new();
            for curve in s.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "regression-curve") {
                let cm = style(curve);
                let kind = match cm.get("regression-type").map(String::as_str) {
                    Some("linear") => "linear",
                    Some("logarithmic") => "log",
                    Some("exponential") => "exp",
                    Some("power") => "power",
                    _ => continue,
                };
                let equation = curve.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "equation");
                let shown = |a: &str| u8::from(equation.and_then(|e| e.attribute((CHART, a))) == Some("true"));
                let _ = write!(
                    trends,
                    r#"<c:trendline><c:spPr>{}</c:spPr><c:trendlineType val="{kind}"/><c:dispRSqr val="{}"/><c:dispEq val="{}"/></c:trendline>"#,
                    trend_line(cm),
                    shown("display-r-square"),
                    shown("display-equation")
                );
            }
            // CT_Ser: … dLbls, trendline*, errBars*, cat/xVal, val/yVal ….
            if let Some(i) = ["<c:errBars>", "<c:cat>", "<c:xVal>", "<c:val>", "<c:yVal>"].iter().filter_map(|t| new.find(t)).min() {
                new.insert_str(i, &trends);
            }
        }
        xml.replace_range(a..b, &new);
        at = a + new.len();
    }

    // The plot area (its wall) and the chart area.
    let wall = plot.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "wall");
    let is_3d = style(plot).get("three-dimensional").is_some_and(|v| v == "true") && xml.contains("<c:barChart>");
    let is_3d_pie = style(plot).get("three-dimensional").is_some_and(|v| v == "true") && xml.contains("<c:pieChart>");
    // A 3-D chart's walls are `c:sideWall` and `c:backWall` (below); its plot area keeps the plot area's own style.
    let wall_style = wall.map(|w| style(w)).filter(|m| !m.is_empty() && !is_3d && !is_3d_pie).unwrap_or_else(|| style(plot));
    if !wall_style.is_empty() && xml.contains("</c:plotArea>") {
        let tail = xml.rfind("</c:plotArea>").unwrap_or(0);
        let before = &xml[..tail];
        if !before.ends_with("</c:spPr>") {
            xml.insert_str(tail, &sp_pr(wall_style));
        }
    }
    let area = style(chart_el);
    if !area.is_empty() && !xml.contains("</c:chart><c:spPr>") {
        xml = xml.replacen("</c:chart>", &format!("</c:chart>{}", sp_pr(area)), 1);
    }
    if is_3d {
        xml = three_d(xml, plot, &styles);
    } else if is_3d_pie {
        xml = three_d_pie(xml, plot, &styles);
    }
    let _ = OFFICE;
    xml
}

/// The labels a series moved by hand: for each `chart:data-point` whose `chart:data-label` has `svg:x` and `svg:y` (a position in points from
/// the chart's top left corner) and the style `chart:auto-position="false"`, a `c:dLbl` whose `c:manualLayout` is `xMode`/`yMode` edge with
/// `x = svg:x / chart width` and `y = svg:y / chart height` (measured with topptx on 153's line chart: 388.1277pt wide and 160.7646pt high,
/// the label at (39.90pt, 55.84pt) is x 0.1028, y 0.3473, and the three other points agree to 4 digits). The point's own style gives what it shows.
fn point_labels(series: Node, chart_el: Node, styles: &HashMap<String, Props>) -> String {
    let len = |n: Node, a: &str| n.attribute((SVG, a)).and_then(points);
    let (Some(w), Some(h)) = (len(chart_el, "width"), len(chart_el, "height")) else { return String::new() };
    let mut out = String::new();
    let mut idx = 0usize;
    for dp in series.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "data-point") {
        let count = dp.attribute((CHART, "repeated")).and_then(|r| r.parse::<usize>().ok()).unwrap_or(1);
        let label = dp.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "data-label");
        if let (Some(l), true) = (label, count == 1) {
            let manual = l.attribute((CHART, "style-name")).and_then(|n| styles.get(n)).is_some_and(|m| m.get("auto-position").is_some_and(|v| v == "false"));
            if let (true, Some(x), Some(y)) = (manual, len(l, "x"), len(l, "y")) {
                let m = dp.attribute((CHART, "style-name")).and_then(|n| styles.get(n));
                let number = m.and_then(|m| m.get("data-label-number")).map(String::as_str).unwrap_or("none");
                let val = u8::from(number == "value" || number == "value-and-percentage");
                let pct = u8::from(number == "percentage" || number == "value-and-percentage");
                let _ = write!(
                    out,
                    r#"<c:dLbl><c:idx val="{idx}"/><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="{}"/><c:y val="{}"/></c:manualLayout></c:layout><c:showLegendKey val="0"/><c:showVal val="{val}"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="{pct}"/><c:showBubbleSize val="0"/></c:dLbl>"#,
                    x / w,
                    y / h
                );
            }
        }
        idx += count;
    }
    out
}

/// `a:ln` of a chart floor: PowerPoint writes `cap="flat"` and, for a solid stroke, `a:prstDash` and `a:round` (measured with topptx: a
/// floor with the 0.01042in #8f8f8f stroke is `a:ln w="9528" cap="flat"` + solidFill 8F8F8F + prstDash solid + round; no stroke is
/// `<a:ln cap="flat"><a:noFill/></a:ln>`).
fn floor_line(m: &Props) -> String {
    match m.get("stroke").map(String::as_str) {
        Some("solid") => {
            let w = m.get("stroke-width").and_then(|v| points(v)).map(|p| format!(r#" w="{}""#, (p * 12_700.0).round() as i64)).unwrap_or_default();
            match m.get("stroke-color").and_then(|c| rgb(c)) {
                Some(c) => format!(r#"<a:ln{w} cap="flat"><a:solidFill><a:srgbClr val="{c}"/></a:solidFill><a:prstDash val="solid"/><a:round/></a:ln>"#),
                None => format!(r#"<a:ln{w} cap="flat"/>"#),
            }
        }
        Some("none") => r#"<a:ln cap="flat"><a:noFill/></a:ln>"#.to_string(),
        _ => String::new(),
    }
}

fn mul3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut c = [[0.0; 3]; 3];
    for (i, row) in c.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    c
}

/// `c:rotX` and `c:rotY` (whole degrees) PowerPoint writes for the scene `dr3d:transform` of a chart (`matrix (m00 m01 m02 m10 .. m22 tx ty tz)`).
///
/// Measured with topptx on 38 charts whose transform was a rotation about x by `a` and about y by `b` (a from -100 to 60 degrees, b from -200
/// to 300): PowerPoint does not read `dr3d:vpn`, `dr3d:vrp`, `dr3d:vup`, `dr3d:distance` or `dr3d:focal-length` (13 variants of them gave
/// the same angles), only the matrix. The identity matrix is rotX 10, rotY 25, so the scene is `T * B` with `B = Ry(25 deg) * Rx(-10 deg)`
/// (`Rx`, `Ry` the right-handed rotations, rows as written in the attribute); then `rotX = -atan2(-s12, hypot(s02, s22))` and
/// `rotY = atan2(s02, s22)` of `s = T * B`, rotY taken modulo 360, and both truncated toward zero (the values 14.99995 and 19.99986 of a
/// real chart's matrix are written 14 and 19; -8.17 is -8, 54.86 is 54). All 38 agree.
fn view_angles(transform: &str) -> (i32, i32) {
    let (rot_x, rot_y) = view_raw(transform);
    // 1e-9: floating point noise only (the identity must stay 10 and 25).
    let trunc = |v: f64| (v + 1e-9f64.copysign(v)).trunc() as i32;
    (trunc(rot_x), trunc(rot_y))
}

/// The angles of `view_angles` before they are cut to whole degrees (rotX, rotY in degrees, rotY modulo 360).
fn view_raw(transform: &str) -> (f64, f64) {
    let n: Vec<f64> = transform
        .trim()
        .trim_start_matches("matrix")
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .split_whitespace()
        .filter_map(|t| t.trim_end_matches("cm").parse::<f64>().ok())
        .collect();
    let t = if n.len() >= 9 { [[n[0], n[1], n[2]], [n[3], n[4], n[5]], [n[6], n[7], n[8]]] } else { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
    let (sx, cx) = (-10f64).to_radians().sin_cos();
    let (sy, cy) = 25f64.to_radians().sin_cos();
    let b = mul3([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]], [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]]);
    let s = mul3(t, b);
    let rot_x = -(-s[1][2]).atan2(s[0][2].hypot(s[2][2])).to_degrees();
    let rot_y = s[0][2].atan2(s[2][2]).to_degrees().rem_euclid(360.0);
    (rot_x, rot_y)
}

/// A chart with `chart:three-dimensional="true"` (bars) as PowerPoint writes it: `c:bar3DChart` with `c:view3D`, `c:floor`, `c:sideWall`,
/// `c:backWall`, `c:shape` (measured with topptx on 125 and 153 and on 40 variants of 125's chart):
/// - `chart:right-angled-axes` is `c:rAngAx` (absent: 1, as 153 has none and gets 1); with it false `c:perspective` is 46 for
///   `dr3d:projection="perspective"` whatever `dr3d:distance` and `dr3d:focal-length` (9 pairs) and 0 for `parallel`; with it true no
///   `c:perspective` is written;
/// - `chart:deep` (series in depth) with no stacking is `c:grouping` standard, otherwise (false) clustered; stacked ones keep their grouping;
///   the series axis `c:serAx` (deleted) exists unless the grouping is clustered, where the third `c:axId` is 0;
/// - the wall style is `c:sideWall` and `c:backWall` (`c:thickness` 0), the floor style is `c:floor`;
/// - the chart-level `c:shape` is `box`; a series' `chart:solid-type` cylinder, cone or pyramid is its `c:shape` (cuboid writes none);
/// - `c:overlap` does not exist in a 3-D bar chart.
/// A 3-D bar chart of an `.ods` (the same chart part as an `.odp`'s, written by `chart_xml`): only the 3-D view, walls, floor and the bar group
/// become `c:view3D`, `c:bar3DChart` and so on. Excel reads `dr3d:transform` as PowerPoint does (measured with `toxlsx` on a clustered
/// 3-D column chart: the matrix gives rotX 0.906 and rotY 18.997 before the base of 10 and 25 degrees, and Excel wrote rotX 10, rotY 43,
/// rAngAx 1, shape box, clustered, the same as `view_angles` and `three_d`).
#[allow(dead_code)] // The 3-D chart's conversion is written and measured but no writer calls it yet.
pub(crate) fn three_d_chart(xml: String, content: &str) -> String {
    let Some(doc) = crate::parse_lenient(content, true) else { return xml };
    let root = doc.root_element();
    let styles = styles_of(root);
    let Some(chart_el) = root.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(CHART) && n.tag_name().name() == "chart") else { return xml };
    let Some(plot) = chart_el.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "plot-area") else { return xml };
    let is_3d = plot.attribute((CHART, "style-name")).and_then(|s| styles.get(s)).and_then(|m| m.get("three-dimensional")).is_some_and(|v| v == "true") && xml.contains("<c:barChart>");
    // (A 3-D pie of an `.ods` is not measured with Excel: only the `.odp` path writes `pie3DChart`.)
    if is_3d { three_d(xml, plot, &styles) } else { xml }
}

/// A 3-D pie (`chart:class="chart:circle"` with `chart:three-dimensional="true"`) as PowerPoint writes it (`topptx` of 076, whose matrix is
/// `Rx(70) * Ry(-25)` and whose view PowerPoint wrote as rotX 29, rotY 360, rAngAx 0): `c:pie3DChart` (no `c:firstSliceAng`) with the same
/// `c:view3D`, `c:floor`, `c:sideWall`, `c:backWall` as the bars. PowerPoint's rotY is 360 (the pie is turned by its slices, not the view) and its
/// rotX is 90 + the floor of the bars' (unrounded) rotX of the same matrix: `-60.00005` of this matrix (`Rx(60)` after the base of 10 and 25
/// degrees, with the digits the attribute keeps) gives 90 - 61 = 29 where 90 - 60 would be 30; the same floor as the 36.63 -> 36, -17.21 -> -18,
/// -8.17 -> -9 of 12 matrices `Ry(ry) * Rx(rx)` (rx -45 to 60, ry -50 to 90) measured with `topptx` (25th hand-over).
fn three_d_pie(mut xml: String, plot: Node, styles: &HashMap<String, Props>) -> String {
    let empty = Props::new();
    let style = |n: Node| -> &Props { n.attribute((CHART, "style-name")).and_then(|s| styles.get(s)).unwrap_or(&empty) };
    let child = |name: &str| plot.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == name);
    let (raw_x, _) = view_raw(plot.attribute((DR3D, "transform")).unwrap_or(""));
    let rot_x = 90 + raw_x.floor() as i32;
    let right_angled = style(plot).get("right-angled-axes").is_none_or(|v| v == "true");
    let mut view = format!(r#"<c:view3D><c:rotX val="{rot_x}"/><c:rotY val="360"/><c:rAngAx val="{}"/></c:view3D>"#, u8::from(right_angled));
    let wall = child("wall").map(|w| style(w)).unwrap_or(&empty);
    let floor = child("floor").map(|f| style(f)).unwrap_or(&empty);
    let wall_pr = sp_pr(wall);
    let fill = match floor.get("fill").map(String::as_str) {
        Some("none") => "<a:noFill/>".to_string(),
        Some("solid") => floor.get("fill-color").and_then(|c| rgb(c)).map(|c| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#)).unwrap_or_default(),
        _ => String::new(),
    };
    let _ = write!(
        view,
        r#"<c:floor><c:thickness val="0"/><c:spPr>{fill}{}</c:spPr></c:floor><c:sideWall><c:thickness val="0"/>{wall_pr}</c:sideWall><c:backWall><c:thickness val="0"/>{wall_pr}</c:backWall>"#,
        floor_line(floor)
    );
    if let Some(i) = xml.find("<c:plotArea>") {
        xml.insert_str(i, &view);
    }
    xml = xml.replacen("<c:pieChart>", "<c:pie3DChart>", 1).replacen("</c:pieChart>", "</c:pie3DChart>", 1);
    if let (Some(a), Some(b)) = (xml.find("<c:pie3DChart>"), xml.find("</c:pie3DChart>")) {
        if let Some(i) = xml[a..b].find("<c:firstSliceAng ") {
            let i = a + i;
            if let Some(j) = xml[i..].find("/>") {
                xml.replace_range(i..i + j + 2, "");
            }
        }
    }
    xml
}

fn three_d(mut xml: String, plot: Node, styles: &HashMap<String, Props>) -> String {
    let empty = Props::new();
    let style = |n: Node| -> &Props { n.attribute((CHART, "style-name")).and_then(|s| styles.get(s)).unwrap_or(&empty) };
    let ps = style(plot);
    let child = |name: &str| plot.children().find(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == name);
    let (rot_x, rot_y) = view_angles(plot.attribute((DR3D, "transform")).unwrap_or(""));
    let right_angled = ps.get("right-angled-axes").is_none_or(|v| v == "true");
    let mut view = format!(r#"<c:view3D><c:rotX val="{rot_x}"/><c:rotY val="{rot_y}"/><c:rAngAx val="{}"/>"#, u8::from(right_angled));
    if !right_angled {
        let persp = if plot.attribute((DR3D, "projection")) == Some("parallel") { 0 } else { 46 };
        let _ = write!(view, r#"<c:perspective val="{persp}"/>"#);
    }
    view.push_str("</c:view3D>");
    let wall = child("wall").map(|w| style(w)).unwrap_or(&empty);
    let floor = child("floor").map(|f| style(f)).unwrap_or(&empty);
    let wall_pr = sp_pr(wall);
    let fill = match floor.get("fill").map(String::as_str) {
        Some("none") => "<a:noFill/>".to_string(),
        Some("solid") => floor.get("fill-color").and_then(|c| rgb(c)).map(|c| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#)).unwrap_or_default(),
        _ => String::new(),
    };
    let _ = write!(
        view,
        r#"<c:floor><c:thickness val="0"/><c:spPr>{fill}{}</c:spPr></c:floor><c:sideWall><c:thickness val="0"/>{wall_pr}</c:sideWall><c:backWall><c:thickness val="0"/>{wall_pr}</c:backWall>"#,
        floor_line(floor)
    );
    if let Some(i) = xml.find("<c:plotArea>") {
        xml.insert_str(i, &view);
    }
    // The chart group: series in depth is the standard grouping, otherwise clustered.
    let deep = ps.get("deep").is_some_and(|v| v == "true");
    let plain = xml.contains(r#"<c:grouping val="standard"/>"#) || xml.contains(r#"<c:grouping val="clustered"/>"#);
    if plain {
        let grouping = if deep { "standard" } else { "clustered" };
        xml = xml.replacen(r#"<c:grouping val="standard"/>"#, &format!(r#"<c:grouping val="{grouping}"/>"#), 1).replacen(r#"<c:grouping val="clustered"/>"#, &format!(r#"<c:grouping val="{grouping}"/>"#), 1);
    }
    let clustered = plain && !deep;
    xml = xml.replacen("<c:barChart>", "<c:bar3DChart>", 1).replacen("</c:barChart>", "</c:bar3DChart>", 1);
    let (Some(a), Some(b)) = (xml.find("<c:bar3DChart>"), xml.find("</c:bar3DChart>")) else { return xml };
    let mut group = xml[a..b].to_string();
    if let Some(i) = group.find("<c:overlap ") {
        if let Some(j) = group[i..].find("/>") {
            group.replace_range(i..i + j + 2, "");
        }
    }
    // A series' shape goes at the end of the series.
    let series: Vec<Node> = plot.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(CHART) && c.tag_name().name() == "series").collect();
    let mut at = 0usize;
    let mut kept = series.iter();
    while let Some((x, y)) = span(&group, at, "<c:ser>", "</c:ser>") {
        let Some(s) = kept.next() else { break };
        let mut new = group[x..y].to_string();
        if let Some(shape @ ("cylinder" | "cone" | "pyramid")) = style(*s).get("solid-type").map(String::as_str) {
            let end = new.rfind("<c:extLst>").unwrap_or(new.len() - "</c:ser>".len());
            new.insert_str(end, &format!(r#"<c:shape val="{shape}"/>"#));
        }
        group.replace_range(x..y, &new);
        at = x + new.len();
    }
    let ids: Vec<u64> = group.match_indices("<c:axId val=\"").filter_map(|(i, _)| group[i + 13..].split('"').next()?.parse().ok()).collect();
    let third = if clustered { 0 } else { ids.iter().copied().max().unwrap_or(0) + 1 };
    if let Some(i) = group.find("<c:axId ") {
        group.insert_str(i, r#"<c:shape val="box"/>"#);
    }
    let _ = write!(group, r#"<c:axId val="{third}"/>"#);
    xml.replace_range(a..b, &group);
    if !clustered {
        let val_id = ids.get(1).copied().unwrap_or(0);
        let ser_ax = format!(
            r#"<c:serAx><c:axId val="{third}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="1"/><c:axPos val="b"/><c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="{val_id}"/><c:crosses val="autoZero"/></c:serAx>"#
        );
        let end = ["</c:valAx>", "</c:catAx>"].iter().filter_map(|t| xml.rfind(t).map(|i| i + t.len())).max();
        if let Some(i) = end {
            xml.insert_str(i, &ser_ax);
        }
    }
    xml
}

#[cfg(test)]
mod tests_3d {
    use super::view_angles;

    fn rot(rx: f64, ry: f64) -> String {
        let (sx, cx) = rx.to_radians().sin_cos();
        let (sy, cy) = ry.to_radians().sin_cos();
        let m = [cy, sy * sx, sy * cx, 0.0, cx, -sx, -sy, cy * sx, cy * cx];
        format!("matrix ({} 0cm 0cm 0cm)", m.iter().map(|v| format!("{v:.12}")).collect::<Vec<_>>().join(" "))
    }

    /// Measured with topptx (the angles PowerPoint wrote for each `dr3d:transform`).
    #[test]
    fn angles_match_powerpoint() {
        let real = "matrix (0.99564446382742067 -2.9808720977666348E-2 -8.833765790127851E-2 3.6833428844505495E-2 0.99619477459360894 7.8989047291030706E-2 8.5646950730101257E-2 -8.1898786474914415E-2 0.99295376962100956 0cm 0cm 0cm)";
        assert_eq!(view_angles(real), (14, 19));
        assert_eq!(view_angles("matrix (1 0 0 0 1 0 0 0 1 0cm 0cm 0cm)"), (10, 25));
        for (rx, ry, want) in [
            (10.0, 0.0, (0, 24)),
            (0.0, 25.0, (10, 50)),
            (20.0, 30.0, (-8, 54)),
            (-20.0, 0.0, (27, 28)),
            (30.0, 0.0, (-17, 25)),
            (5.0, 0.0, (5, 24)),
            (10.0, 10.0, (0, 34)),
            (0.0, -40.0, (10, 345)),
            (0.0, -200.0, (10, 185)),
            (0.0, 300.0, (10, 325)),
            (-70.0, 0.0, (63, 71)),
            (60.0, 0.0, (-43, 34)),
            (-100.0, 0.0, (58, 128)),
        ] {
            assert_eq!(view_angles(&rot(rx, ry)), want, "rx {rx} ry {ry}");
        }
    }

    /// 076's 3-D pie: PowerPoint wrote rotX 29 for this matrix (`Rx(70) * Ry(-25)`, bars' unrounded rotX -60.00005 -> 90 + floor = 29).
    #[test]
    fn pie_rot_x_is_90_plus_floor() {
        let m = "matrix (0.90630677104982404 0 -0.42262044052464098 -0.39713343902554066 0.342019300324991 -0.85165006300296331 0.14454434737127708 0.9396929276126339 0.30997440771426255 0cm 0cm 0cm)";
        let (x, _) = super::view_raw(m);
        assert_eq!(90 + x.floor() as i32, 29);
    }
}

#[cfg(test)]
mod tests_legend {
    /// A legend placed by hand (svg:x, svg:y, svg:width, svg:height) is a manual layout with the box as fractions of the chart, before
    /// c:overlay as CT_Legend orders it; a legend without a box keeps its automatic place.
    #[test]
    fn a_legend_placed_by_hand_keeps_its_box() {
        let content = |legend_box: &str| {
            format!(
                r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"><office:body><office:chart><chart:chart chart:class="chart:bar" svg:width="400pt" svg:height="200pt"><chart:legend style:legend-expansion="custom"{legend_box}/><chart:plot-area/></chart:chart></office:chart></office:body></office:document-content>"#
            )
        };
        let xml = r#"<c:chart><c:legend><c:legendPos val="r"/><c:overlay val="0"/></c:legend></c:chart>"#.to_string();
        let out = super::style_chart(xml.clone(), &content(r#" svg:x="40pt" svg:y="10pt" svg:width="200pt" svg:height="20pt""#), false);
        assert!(
            out.contains(r#"<c:legendPos val="r"/><c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.1"/><c:y val="0.05"/><c:w val="0.5"/><c:h val="0.1"/></c:manualLayout></c:layout><c:overlay val="0"/>"#),
            "{out}"
        );
        let out = super::style_chart(xml, &content(""), false);
        assert!(!out.contains("<c:layout>"), "{out}");
    }

    /// The plot area's box is the outer box; its place is kept only when `chart:auto-position` is false, an automatic one goes to the top
    /// left with its size; without the attribute the box is left as it was.
    #[test]
    fn the_plot_area_box_keeps_its_place_only_when_not_automatic() {
        use ibis_formats::xls_chart::PlotLayout;
        let content = |props: &str| {
            format!(
                r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"><office:automatic-styles><style:style style:family="chart" style:name="Plt0"><style:chart-properties{props}/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:bar" svg:width="400pt" svg:height="200pt"><chart:plot-area chart:style-name="Plt0" svg:x="40pt" svg:y="20pt" svg:width="300pt" svg:height="150pt"/></chart:chart></office:chart></office:body></office:document-content>"#
            )
        };
        let read = PlotLayout { inner: true, x: 0.1, y: 0.1, width: 0.75, height: 0.75 };
        assert_eq!(super::powerpoint_plot_layout(read, &content(r#" chart:auto-position="false""#)), PlotLayout { inner: false, ..read });
        assert_eq!(super::powerpoint_plot_layout(read, &content(r#" chart:auto-position="true""#)), PlotLayout { inner: false, x: 0.0, y: 0.0, ..read });
        assert_eq!(super::powerpoint_plot_layout(read, &content("")), read);
    }
}
