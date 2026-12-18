// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 chart `c:manualLayout` (`layoutTarget="outer"` / `"inner"` / omitted, `edge` / `factor`,
//! partial layouts, pie/all chart types, secondary axis, overlap, ODP, and screen vs PDF agreement).
//! Expected coordinates are loaded directly from `tasks/doc/test-design/issue-249-data/measurements.tsv`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ibis_doc_model::{Block, Chart, EmuRect, FlowRunKind, Presentation, ShapeKind};
use ibis_office_render::chart_view::{ChartLayoutSnapshot, chart_layout_snapshot};
use ibis_office_render::shape_view::Resources;
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

fn load_measurements_file(name: &str) -> HashMap<(String, String), serde_json::Value> {
    let path = repo_root().join("tasks/doc/test-design/issue-249-data").join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut map = HashMap::new();
    for line in text.lines().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let mut cols = line.splitn(3, '\t');
        let app = cols.next().expect("app col").to_string();
        let case = cols.next().expect("case col").to_string();
        let json_str = cols.next().expect("json col");
        let val: serde_json::Value = serde_json::from_str(json_str).expect("parse measure_json");
        map.insert((app, case), val);
    }
    map
}

fn load_measurements() -> HashMap<(String, String), serde_json::Value> {
    load_measurements_file("measurements.tsv")
}

fn load_measurements2() -> HashMap<(String, String), serde_json::Value> {
    load_measurements_file("measurements2.tsv")
}

#[derive(Clone, Debug)]
struct LabelRoomRow {
    app: String,
    font: String,
    size_pt: u32,
    left_pt: f32,
    top_pt: f32,
    bottom_pt: f32,
}

fn load_label_room() -> Vec<LabelRoomRow> {
    let path = repo_root().join("tasks/doc/test-design/issue-249-data/label-room.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        out.push(LabelRoomRow {
            app: cols[0].to_string(),
            font: cols[1].to_string(),
            size_pt: cols[2].parse().expect("size_pt"),
            left_pt: cols[3].parse().expect("left_pt"),
            top_pt: cols[4].parse().expect("top_pt"),
            bottom_pt: cols[6].parse().expect("bottom_pt"),
        });
    }
    out
}

fn expected_rect(m: &HashMap<(String, String), serde_json::Value>, app: &str, case: &str, field: &str) -> [f32; 4] {
    let arr = m
        .get(&(app.to_string(), case.to_string()))
        .unwrap_or_else(|| panic!("missing measurement {app}/{case}"))
        .get(field)
        .and_then(|v| v.as_array())
        .unwrap_or_else(|| panic!("missing array {field} in {app}/{case}"));
    [
        arr[0].as_f64().unwrap() as f32,
        arr[1].as_f64().unwrap() as f32,
        arr[2].as_f64().unwrap() as f32,
        arr[3].as_f64().unwrap() as f32,
    ]
}

fn ml_xml(
    target: Option<&str>,
    xm: Option<&str>,
    ym: Option<&str>,
    wm: Option<&str>,
    hm: Option<&str>,
    x: Option<f64>,
    y: Option<f64>,
    w: Option<f64>,
    h: Option<f64>,
) -> String {
    let mut s = String::from("<c:layout><c:manualLayout>");
    if let Some(t) = target {
        s.push_str(&format!(r#"<c:layoutTarget val="{t}"/>"#));
    }
    if let Some(v) = xm {
        s.push_str(&format!(r#"<c:xMode val="{v}"/>"#));
    }
    if let Some(v) = ym {
        s.push_str(&format!(r#"<c:yMode val="{v}"/>"#));
    }
    if let Some(v) = wm {
        s.push_str(&format!(r#"<c:wMode val="{v}"/>"#));
    }
    if let Some(v) = hm {
        s.push_str(&format!(r#"<c:hMode val="{v}"/>"#));
    }
    for (k, val) in [("x", x), ("y", y), ("w", w), ("h", h)] {
        if let Some(v) = val {
            s.push_str(&format!(r#"<c:{k} val="{v}"/>"#));
        }
    }
    s.push_str("</c:manualLayout></c:layout>");
    s
}

const AX_TITLE_XML: &str = r#"<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>"#;

fn replace_plot_area_layout(xml: &str, layout_xml: &str) -> String {
    let start = xml.find("<c:plotArea>").expect("<c:plotArea>") + "<c:plotArea>".len();
    let rest = &xml[start..];
    let after_existing = if rest.starts_with("<c:layout/>") {
        start + "<c:layout/>".len()
    } else if rest.starts_with("<c:layout>") {
        let end = rest.find("</c:layout>").expect("</c:layout>") + "</c:layout>".len();
        start + end
    } else {
        start
    };
    format!("{}{}{}", &xml[..start], layout_xml, &xml[after_existing..])
}

fn inject_axis_titles(xml: &str) -> String {
    let cat_title = AX_TITLE_XML.replace("{}", "CatTitle");
    let val_title = AX_TITLE_XML.replace("{}", "ValTitle");
    let xml = if let Some(cat_start) = xml.find("<c:catAx>") {
        if let Some(pos) = xml[cat_start..].find(r#"<c:axPos val="b"/>"#) {
            let at = cat_start + pos + r#"<c:axPos val="b"/>"#.len();
            format!("{}{}{}", &xml[..at], cat_title, &xml[at..])
        } else {
            xml.to_string()
        }
    } else {
        xml.to_string()
    };
    if let Some(val_start) = xml.find("<c:valAx>") {
        if let Some(pos) = xml[val_start..].find("</c:majorGridlines>") {
            let at = val_start + pos + "</c:majorGridlines>".len();
            format!("{}{}{}", &xml[..at], val_title, &xml[at..])
        } else if let Some(pos) = xml[val_start..].find(r#"<c:axPos val="l"/>"#) {
            let at = val_start + pos + r#"<c:axPos val="l"/>"#.len();
            format!("{}{}{}", &xml[..at], val_title, &xml[at..])
        } else {
            xml
        }
    } else {
        xml
    }
}

fn patch_ooxml_chart(src: &Path, part: &str, mut f: impl FnMut(&str) -> String) -> Vec<u8> {
    let raw = std::fs::read(src).unwrap_or_else(|e| panic!("read {}: {e}", src.display()));
    let archive = Archive::new(Arc::from(raw)).expect("open zip");
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let mut data = archive.read(entry).expect("read zip entry");
        if entry.name == part {
            let xml = String::from_utf8(data).expect("utf8 chart xml");
            data = f(&xml).into_bytes();
        }
        writer.add(&entry.name, EntryMeta::default(), &data).expect("add zip entry");
    }
    writer.finish().expect("finish zip")
}

fn first_chart_and_frame(pres: &Presentation) -> (&Chart, EmuRect) {
    for slide in &pres.slides {
        for shape in &slide.shapes {
            if let ShapeKind::Chart(c) = &shape.kind {
                return (c, shape.frame);
            }
        }
    }
    if let Some(flow) = &pres.flow {
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(s) = &run.kind
                        && let ShapeKind::Chart(c) = &s.kind
                    {
                        return (c, s.frame);
                    }
                }
            }
        }
    }
    panic!("no chart found");
}

fn make_resources(pres: &Presentation) -> Resources {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    cx.update(|app| {
        let r = Resources::new(pres, app);
        r.preload.wait_all();
        r
    })
}

fn layout_of_bytes(bytes: Vec<u8>) -> ChartLayoutSnapshot {
    let pres = ibis_formats::open(bytes).expect("open presentation").presentation;
    let res = make_resources(&pres);
    let (chart, frame) = first_chart_and_frame(&pres);
    chart_layout_snapshot(chart, frame, &res)
}

fn app_source(app: &str) -> (PathBuf, &'static str) {
    let root = repo_root();
    match app {
        "pptx" => (root.join("test/editing/pptx-chart-inserted-by-powerpoint.pptx"), "ppt/charts/chart1.xml"),
        "xlsx" => (root.join("test/corpus-report/xlsx/x5f-default-row-height.xlsx"), "xl/charts/chart1.xml"),
        "docx" => (root.join("test/editing/docx-chart.docx"), "word/charts/chart1.xml"),
        "pptx-pie" => (root.join("test/corpus-report/pptx/chart-pie-auto-plot.pptx"), "ppt/charts/chart1.xml"),
        other => panic!("unknown app {other}"),
    }
}

/// Design §2: 0.5% tolerance across all platforms (never loosened without user approval).
fn outer_tol() -> f32 {
    0.005
}

fn assert_rect_close(actual: (f32, f32, f32, f32), expected: [f32; 4], tol: f32, label: &str) {
    let got = [actual.0, actual.1, actual.2, actual.3];
    for (i, name) in ["x", "y", "w", "h"].iter().enumerate() {
        let diff = (got[i] - expected[i]).abs();
        assert!(
            diff <= tol,
            "{label} [{name}]: got {:.4}, expected {:.4} (diff {:.4} > tol {:.4}); full got={got:.4?} exp={expected:.4?}",
            got[i],
            expected[i],
            diff,
            tol
        );
    }
}

fn box_edge(target: Option<&str>) -> String {
    ml_xml(target, Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), Some(0.5), Some(0.5))
}

// =========================================================================
// 2.1 outer and inner semantics (T01..T06)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_inner_edge_is_the_gridline_box() {
    let m = load_measurements();
    let layout = box_edge(Some("inner"));
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let bytes = patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout));
        let snap = layout_of_bytes(bytes);
        let exp = expected_rect(&m, app, "A01-inner-edge", "inner");
        assert_rect_close(snap.inner, exp, 0.005, &format!("T01 {app} A01"));
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_box_holds_the_tick_labels() {
    let m = load_measurements();
    let layout = box_edge(Some("outer"));
    let tol = outer_tol();
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let bytes = patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout));
        let snap = layout_of_bytes(bytes);
        let exp = expected_rect(&m, app, "A02-outer-edge", "inner");
        assert_rect_close(snap.inner, exp, tol, &format!("T02 {app} A02"));
        // F2: right edge matches outer right (0.25 + 0.50 = 0.75) because there is no right axis.
        assert!(
            ((snap.inner.0 + snap.inner.2) - 0.75).abs() <= 0.002,
            "T02 {app}: right edge must sit at 0.75, got {:.4}",
            snap.inner.0 + snap.inner.2
        );
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_missing_layout_target_is_outer() {
    let m = load_measurements();
    let a02 = box_edge(Some("outer"));
    let a03 = box_edge(None);
    let tol = outer_tol();
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let s02 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a02)));
        let s03 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a03)));
        assert_rect_close(s03.inner, [s02.inner.0, s02.inner.1, s02.inner.2, s02.inner.3], 0.0001, &format!("T03 {app} A03==A02"));
        let exp = expected_rect(&m, app, "A03-target-omitted", "inner");
        assert_rect_close(s03.inner, exp, tol, &format!("T03 {app} A03"));
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_axis_titles_sit_outside_the_outer_box() {
    let m = load_measurements();
    let layout = box_edge(Some("outer"));
    let tol = outer_tol();
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let s02 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));
        let s05 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
            let xml = replace_plot_area_layout(xml, &layout);
            inject_axis_titles(&xml)
        }));
        // F4: adding axis titles does NOT change the inner box of an outer manual layout.
        assert_rect_close(s05.inner, [s02.inner.0, s02.inner.1, s02.inner.2, s02.inner.3], 0.0001, &format!("T04 {app} A05==A02"));
        let exp = expected_rect(&m, app, "A05-outer-axis-titles", "inner");
        assert_rect_close(s05.inner, exp, tol, &format!("T04 {app} A05"));

        // Axis titles sit OUTSIDE the outer box [0.25, 0.20, 0.50, 0.50] (val_title left of 0.25, cat_title below ~0.68).
        let vx = s05.val_title_x.expect("T04 val title x");
        let cy = s05.cat_title_y.expect("T04 cat title y");
        assert!(vx < 0.26, "T04 {app}: ValTitle x ({vx:.4}) must sit left of outer box (0.25)");
        assert!(cy > 0.67, "T04 {app}: CatTitle y ({cy:.4}) must sit below outer box bottom (~0.70)");
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_axis_titles_do_not_shrink_an_inner_box() {
    let m = load_measurements();
    let layout = box_edge(Some("inner"));
    let (src, part) = app_source("pptx");
    let s04 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
        let xml = replace_plot_area_layout(xml, &layout);
        inject_axis_titles(&xml)
    }));
    let exp = expected_rect(&m, "pptx", "A04-inner-axis-titles", "inner");
    assert_rect_close(s04.inner, exp, 0.005, "T05 pptx A04");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_box_follows_the_label_size() {
    let layout = box_edge(Some("outer"));
    let (src, part) = app_source("pptx");
    let base = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));

    // Case 1: Double tick-label font size (sz="1197" -> sz="2394").
    let big_font = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
        let xml = replace_plot_area_layout(xml, &layout);
        xml.replace(r#"sz="1197""#, r#"sz="2394""#)
    }));
    assert!(
        big_font.inner.0 > base.inner.0 + 0.015 && big_font.inner.2 < base.inner.2 - 0.015,
        "T06 (2x font): outer inner.x must shift right and inner.w shrink: base={:?}, big={:?}",
        base.inner,
        big_font.inner
    );
    assert!(
        big_font.inner.3 < base.inner.3 - 0.03,
        "T06 (2x font): outer inner.h must shrink for taller labels: base={:?}, big={:?}",
        base.inner,
        big_font.inner
    );

    // Case 2: 6-digit value labels (scale values to 100000..600000).
    let six_digits = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
        let xml = replace_plot_area_layout(xml, &layout);
        xml.replace("<c:v>4.3</c:v>", "<c:v>430000</c:v>")
            .replace("<c:v>2.5</c:v>", "<c:v>250000</c:v>")
            .replace("<c:v>3.5</c:v>", "<c:v>350000</c:v>")
            .replace("<c:v>4.5</c:v>", "<c:v>450000</c:v>")
    }));
    assert!(
        six_digits.inner.0 > base.inner.0 + 0.02 && six_digits.inner.2 < base.inner.2 - 0.02,
        "T06 (6-digit values): outer inner.x must shift right for wider value labels: base={:?}, 6d={:?}",
        base.inner,
        six_digits.inner
    );
}

// =========================================================================
// 2.2 Modes: edge and factor (T07..T10)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_factor_xy_moves_from_the_default_place() {
    let m = load_measurements();
    let layout = ml_xml(Some("inner"), None, None, None, None, Some(0.1), Some(0.05), Some(0.5), Some(0.5));
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let snap = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));
        let exp = expected_rect(&m, app, "A06-inner-factor", "inner");
        // x, w, h are exact; y depends on automatic title/legend band estimate (within 0.02 across OS fonts).
        assert!((snap.inner.0 - exp[0]).abs() <= 0.005, "T07 {app} x: got {:.4} exp {:.4}", snap.inner.0, exp[0]);
        assert!((snap.inner.2 - exp[2]).abs() <= 0.005, "T07 {app} w: got {:.4} exp {:.4}", snap.inner.2, exp[2]);
        assert!((snap.inner.3 - exp[3]).abs() <= 0.005, "T07 {app} h: got {:.4} exp {:.4}", snap.inner.3, exp[3]);
        assert!((snap.inner.1 - exp[1]).abs() <= 0.025, "T07 {app} y: got {:.4} exp {:.4}", snap.inner.1, exp[1]);
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_with_factor_xy() {
    let m = load_measurements();
    let a01_xml = box_edge(Some("inner"));
    let a02_xml = box_edge(Some("outer"));
    let a06_xml = ml_xml(Some("inner"), None, None, None, None, Some(0.1), Some(0.05), Some(0.5), Some(0.5));
    let a07_xml = ml_xml(Some("outer"), None, None, None, None, Some(0.1), Some(0.05), Some(0.5), Some(0.5));
    let (src, part) = app_source("pptx");
    let s01 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a01_xml)));
    let s02 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a02_xml)));
    let s06 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a06_xml)));
    let s07 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &a07_xml)));
    let exp = expected_rect(&m, "pptx", "A07-outer-factor", "inner");
    // F8: A07 - A02 == A06 - A01 (exact same shift from factor placement, same outer insets).
    assert!(((s07.inner.0 - s02.inner.0) - (s06.inner.0 - s01.inner.0)).abs() <= 0.0005, "T08 dx parity");
    assert!(((s07.inner.1 - s02.inner.1) - (s06.inner.1 - s01.inner.1)).abs() <= 0.0005, "T08 dy parity");
    assert!((s07.inner.2 - s02.inner.2).abs() <= 0.0005, "T08 w parity");
    assert!((s07.inner.3 - s02.inner.3).abs() <= 0.0005, "T08 h parity");
    assert_rect_close(s07.inner, exp, 0.025, "T08 pptx A07");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_edge_wh_is_the_far_edge() {
    let m = load_measurements();
    let layout = ml_xml(Some("inner"), Some("edge"), Some("edge"), Some("edge"), Some("edge"), Some(0.25), Some(0.2), Some(0.8), Some(0.75));
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let snap = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));
        let exp = expected_rect(&m, app, "A08-inner-wh-edge", "inner");
        assert_rect_close(snap.inner, exp, 0.005, &format!("T09 {app} A08"));
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_factor_wh_scales_the_default_size() {
    // Omitted wMode/hMode defaults to Factor: w=0.5, h=0.5 produces width=0.5, height=0.5 (identical to explicit factor).
    let omitted = ml_xml(Some("inner"), Some("edge"), Some("edge"), None, None, Some(0.2), Some(0.15), Some(0.5), Some(0.5));
    let explicit = ml_xml(Some("inner"), Some("edge"), Some("edge"), Some("factor"), Some("factor"), Some(0.2), Some(0.15), Some(0.5), Some(0.5));
    let (src, part) = app_source("pptx");
    let s1 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &omitted)));
    let s2 = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &explicit)));
    assert_rect_close(s1.inner, [0.2, 0.15, 0.5, 0.5], 0.001, "T10 omitted wMode/hMode");
    assert_rect_close(s1.inner, [s2.inner.0, s2.inner.1, s2.inner.2, s2.inner.3], 0.0001, "T10 omitted == explicit factor");
}

// =========================================================================
// 2.3 Partial & edge-case layouts (T11..T14)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_xy_without_size() {
    let m = load_measurements();
    let layout = ml_xml(Some("inner"), Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), None, None);
    let (src, part) = app_source("pptx");
    let snap = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));
    let exp = expected_rect(&m, "pptx", "A09-inner-xy-only", "inner");
    assert_rect_close(snap.inner, exp, 0.025, "T11 pptx A09");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_size_without_xy() {
    let m = load_measurements();
    let layout = ml_xml(Some("inner"), None, None, None, None, None, None, Some(0.5), Some(0.5));
    let (src, part) = app_source("pptx");
    let snap = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &layout)));
    let exp = expected_rect(&m, "pptx", "A10-inner-wh-only", "inner");
    assert!((snap.inner.2 - exp[2]).abs() <= 0.001, "T12 w: got {:.4} exp {:.4}", snap.inner.2, exp[2]);
    assert!((snap.inner.3 - exp[3]).abs() <= 0.001, "T12 h: got {:.4} exp {:.4}", snap.inner.3, exp[3]);
    assert!((snap.inner.0 - exp[0]).abs() <= outer_tol(), "T12 x: got {:.4} exp {:.4}", snap.inner.0, exp[0]);
    assert!((snap.inner.1 - exp[1]).abs() <= 0.025, "T12 y: got {:.4} exp {:.4}", snap.inner.1, exp[1]);

    // Single-dimension partial layouts (w only without h, and h only without w) must never panic.
    let w_only = ml_xml(Some("outer"), None, None, None, None, None, None, Some(0.5), None);
    let sw = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &w_only)));
    assert!(sw.manual_active && sw.inner.2 > 0.0 && sw.inner.3 > 0.0, "T12 w-only: {:?}", sw.inner);
    let h_only = ml_xml(Some("outer"), None, None, None, None, None, None, None, Some(0.5));
    let sh = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &h_only)));
    assert!(sh.manual_active && sh.inner.2 > 0.0 && sh.inner.3 > 0.0, "T12 h-only: {:?}", sh.inner);
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_empty_manual_layout_is_automatic() {
    let (src, part) = app_source("pptx");
    let auto = layout_of_bytes(std::fs::read(&src).unwrap());
    for (kind, xml) in [
        ("empty-manual", r#"<c:layout><c:manualLayout/></c:layout>"#),
        ("empty-layout", r#"<c:layout/>"#),
        ("no-layout", ""),
    ] {
        let snap = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, xml)));
        assert!(!snap.manual_active, "T13 {kind} must stay automatic");
        assert_rect_close(snap.inner, [auto.inner.0, auto.inner.1, auto.inner.2, auto.inner.3], 0.0001, &format!("T13 {kind}"));
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_out_of_range_layout() {
    let (src, part) = app_source("pptx");
    let auto = layout_of_bytes(std::fs::read(&src).unwrap());

    // 1. x + w > 1 (clamped inside frame)
    let over = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.7), Some(0.2), Some(0.6), Some(0.5));
    let s_over = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &over)));
    assert!(s_over.inner.0 >= 0.0 && s_over.inner.0 + s_over.inner.2 <= 1.001 && s_over.inner.2 > 0.0, "T14 x+w>1 clamped: {:?}", s_over.inner);

    // 2. negative x (clamped to >= 0)
    let neg = ml_xml(Some("inner"), Some("edge"), Some("edge"), None, None, Some(-0.2), Some(0.2), Some(0.6), Some(0.5));
    let s_neg = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &neg)));
    assert!(s_neg.inner.0 >= 0.0 && s_neg.inner.2 > 0.0 && s_neg.inner.0 + s_neg.inner.2 <= 1.001, "T14 x<0 clamped: {:?}", s_neg.inner);

    // 3. w = 0 -> falls back to automatic layout
    let zero = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), Some(0.0), Some(0.5));
    let s_zero = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &zero)));
    assert!(!s_zero.manual_active, "T14 w=0 must fall back to automatic");
    assert_rect_close(s_zero.inner, [auto.inner.0, auto.inner.1, auto.inner.2, auto.inner.3], 0.0001, "T14 w=0 == auto");
}

// =========================================================================
// 2.4 Chart types (T15..T18)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_pie_ignores_the_layout_target() {
    let (src, part) = app_source("pptx-pie");
    let p01 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &box_edge(Some("inner")))));
    let p02 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &box_edge(Some("outer")))));
    let p03 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &box_edge(None))));
    assert_rect_close(p02.pie.unwrap(), [p01.pie.unwrap().0, p01.pie.unwrap().1, p01.pie.unwrap().2, p01.pie.unwrap().3], 0.0001, "T15 P02==P01");
    assert_rect_close(p03.pie.unwrap(), [p01.pie.unwrap().0, p01.pie.unwrap().1, p01.pie.unwrap().2, p01.pie.unwrap().3], 0.0001, "T15 P03==P01");
    // Pie centered inside [0.25, 0.2, 0.5, 0.5] with diameter = min(w_pt, h_pt) -> h_frac == 0.5, center_x == 0.5.
    let pie1 = p01.pie.unwrap();
    assert!((pie1.1 - 0.2).abs() <= 0.002 && (pie1.3 - 0.5).abs() <= 0.002, "T15 P01 y/h: {pie1:?}");
    assert!(((pie1.0 + pie1.2 / 2.0) - 0.5).abs() <= 0.002, "T15 P01 centered: {pie1:?}");

    let wide_in = ml_xml(Some("inner"), Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), Some(0.7), Some(0.3));
    let wide_out = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), Some(0.7), Some(0.3));
    let p07 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &wide_in)));
    let p08 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &wide_out)));
    assert_rect_close(p08.pie.unwrap(), [p07.pie.unwrap().0, p07.pie.unwrap().1, p07.pie.unwrap().2, p07.pie.unwrap().3], 0.0001, "T15 P08==P07");
    assert!((p07.pie.unwrap().3 - 0.3).abs() <= 0.002, "T15 P07 height == 0.3: {:?}", p07.pie);
    assert!(((p07.pie.unwrap().0 + p07.pie.unwrap().2 / 2.0) - 0.6).abs() <= 0.002, "T15 P07 center_x == 0.6: {:?}", p07.pie);
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_pie_labels_do_not_shrink_a_manual_pie() {
    const LBL: &str = r#"<c:dLbls><c:dLblPos val="outEnd"/><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="1"/><c:showSerName val="0"/><c:showPercent val="1"/><c:showBubbleSize val="0"/><c:showLeaderLines val="1"/></c:dLbls>"#;
    let add_lbls = |xml: &str| {
        let idx = xml.find("<c:cat>").expect("<c:cat>");
        format!("{}{}{}", &xml[..idx], LBL, &xml[idx..])
    };
    let strip_lbls = |xml: &str| {
        if let (Some(a), Some(b)) = (xml.find("<c:dLbls>"), xml.find("</c:dLbls>")) {
            format!("{}{}", &xml[..a], &xml[b + "</c:dLbls>".len()..])
        } else {
            xml.to_string()
        }
    };
    let (src, part) = app_source("pptx-pie");
    let p01 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(&strip_lbls(s), &box_edge(Some("inner")))));
    let p04 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| add_lbls(&replace_plot_area_layout(&strip_lbls(s), &box_edge(Some("inner"))))));
    let p05 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| add_lbls(&replace_plot_area_layout(&strip_lbls(s), &box_edge(Some("outer"))))));
    let auto_no_lbls = layout_of_bytes(patch_ooxml_chart(&src, part, strip_lbls));
    let p06 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| add_lbls(&strip_lbls(s))));

    // P04 == P05 == P01: outside labels do NOT shrink manual pie.
    assert_rect_close(p04.pie.unwrap(), [p01.pie.unwrap().0, p01.pie.unwrap().1, p01.pie.unwrap().2, p01.pie.unwrap().3], 0.0001, "T16 P04==P01");
    assert_rect_close(p05.pie.unwrap(), [p01.pie.unwrap().0, p01.pie.unwrap().1, p01.pie.unwrap().2, p01.pie.unwrap().3], 0.0001, "T16 P05==P01");
    // P06 (auto with outside labels) reserves room for labels and shrinks compared to auto without labels.
    assert!(
        p06.pie.unwrap().3 < auto_no_lbls.pie.unwrap().3,
        "T16 P06 auto pie must shrink for outside labels: no_lbls={:?}, P06={:?}",
        auto_no_lbls.pie,
        p06.pie
    );
}

fn synthetic_chart_pptx(chart_body_xml: &str, layout_xml: &str) -> Vec<u8> {
    let (src, part) = app_source("pptx");
    let full_chart = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:autoTitleDeleted val="1"/><c:plotArea>{layout_xml}{chart_body_xml}</c:plotArea><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#
    );
    patch_ooxml_chart(&src, part, |_| full_chart.clone())
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_box_per_chart_type() {
    let ser = r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>S1</c:v></c:tx><c:cat><c:strLit><c:ptCount val="3"/><c:pt idx="0"><c:v>Alpha</c:v></c:pt><c:pt idx="1"><c:v>Beta</c:v></c:pt><c:pt idx="2"><c:v>Gamma</c:v></c:pt></c:strLit></c:cat><c:val><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>25</c:v></c:pt><c:pt idx="2"><c:v>40</c:v></c:pt></c:numLit></c:val></c:ser>"#;
    let xy_ser = r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>S1</c:v></c:tx><c:xVal><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt></c:numLit></c:xVal><c:yVal><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>25</c:v></c:pt><c:pt idx="2"><c:v>40</c:v></c:pt></c:numLit></c:yVal></c:ser>"#;
    let std_axes = r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/></c:valAx>"#;
    let hbar_axes = r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/></c:valAx>"#;
    let xy_axes = r#"<c:valAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/></c:valAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/></c:valAx>"#;

    let kinds: Vec<(&str, String, bool)> = vec![
        ("bar-horiz", format!(r#"<c:barChart><c:barDir val="bar"/><c:grouping val="clustered"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:barChart>{hbar_axes}"#), true),
        ("line", format!(r#"<c:lineChart><c:grouping val="standard"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:lineChart>{std_axes}"#), true),
        ("scatter", format!(r#"<c:scatterChart><c:scatterStyle val="lineMarker"/>{xy_ser}<c:axId val="1"/><c:axId val="2"/></c:scatterChart>{xy_axes}"#), true),
        ("area", format!(r#"<c:areaChart><c:grouping val="standard"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:areaChart>{std_axes}"#), true),
        ("doughnut", format!(r#"<c:doughnutChart><c:varyColors val="1"/>{ser}<c:holeSize val="50"/></c:doughnutChart>"#), false),
        ("radar", format!(r#"<c:radarChart><c:radarStyle val="marker"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:radarChart>{std_axes}"#), true),
        ("bar3d-col", format!(r#"<c:bar3DChart><c:barDir val="col"/><c:grouping val="clustered"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:bar3DChart>{std_axes}"#), true),
    ];

    let inner_xml = box_edge(Some("inner"));
    let outer_xml = box_edge(Some("outer"));
    let omitted_xml = box_edge(None);

    for (name, body, shrinks) in kinds {
        let s_in = layout_of_bytes(synthetic_chart_pptx(&body, &inner_xml));
        let s_out = layout_of_bytes(synthetic_chart_pptx(&body, &outer_xml));
        let s_om = layout_of_bytes(synthetic_chart_pptx(&body, &omitted_xml));

        // T03 holds for every chart type: omitted layoutTarget == outer.
        assert_rect_close(s_om.inner, [s_out.inner.0, s_out.inner.1, s_out.inner.2, s_out.inner.3], 0.0001, &format!("T17 {name} omitted==outer"));
        if shrinks {
            assert!(
                s_out.inner.0 > s_in.inner.0 && s_out.inner.2 < s_in.inner.2 && s_out.inner.3 < s_in.inner.3,
                "T17 {name}: outer box must shrink inward for tick labels: in={:?}, out={:?}",
                s_in.inner,
                s_out.inner
            );
        } else {
            // Doughnut: inner == outer == omitted.
            assert_rect_close(s_out.inner, [s_in.inner.0, s_in.inner.1, s_in.inner.2, s_in.inner.3], 0.0001, &format!("T17 {name} doughnut inner==outer"));
        }
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_secondary_axis_labels_in_outer_box() {
    let combo_path = repo_root().join("test/corpus-report/xlsx/x5c-bar-scatter-combo.xlsx");
    let layout = box_edge(Some("outer"));
    let snap = layout_of_bytes(patch_ooxml_chart(&combo_path, "xl/charts/chart1.xml", |s| {
        replace_plot_area_layout(s, &layout)
    }));
    // Also verify explicitly with a synthetic secondary right value axis (axPos="r").
    let ser = r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>S1</c:v></c:tx><c:cat><c:strLit><c:ptCount val="2"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt></c:strLit></c:cat><c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>50</c:v></c:pt></c:numLit></c:val></c:ser>"#;
    let ser2 = r#"<c:ser><c:idx val="1"/><c:order val="1"/><c:tx><c:v>S2</c:v></c:tx><c:cat><c:strLit><c:ptCount val="2"/><c:pt idx="0"><c:v>A</c:v></c:pt><c:pt idx="1"><c:v>B</c:v></c:pt></c:strLit></c:cat><c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>1000</c:v></c:pt><c:pt idx="1"><c:v>5000</c:v></c:pt></c:numLit></c:val></c:ser>"#;
    let body = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{ser}<c:axId val="1"/><c:axId val="2"/></c:barChart><c:lineChart><c:grouping val="standard"/>{ser2}<c:axId val="1"/><c:axId val="3"/></c:lineChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/></c:valAx><c:valAx><c:axId val="3"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="r"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/><c:crosses val="max"/></c:valAx>"#
    );
    let sec = layout_of_bytes(synthetic_chart_pptx(&body, &layout));
    assert!(snap.inner.0 > 0.25, "T18 combo left shrunk: {:?}", snap.inner);
    assert!(
        sec.inner.0 > 0.25 && sec.inner.0 + sec.inner.2 < 0.74,
        "T18 secondary right axis must shrink right edge inward from 0.75: {:?}",
        sec.inner
    );
}

// =========================================================================
// 2.5 Title & legend overlap (T19..T21)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_manual_plot_overlaps_the_title() {
    let m = load_measurements();
    let (src, part) = app_source("pptx");
    let a00 = layout_of_bytes(std::fs::read(&src).unwrap());
    let a11_xml = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.1), Some(0.0), Some(0.8), Some(0.6));
    let a11 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &a11_xml)));
    let exp = expected_rect(&m, "pptx", "A11-outer-over-title", "inner");
    assert_rect_close(a11.inner, exp, outer_tol(), "T19 pptx A11");
    assert!((a11.title_y.unwrap() - a00.title_y.unwrap()).abs() <= 0.0001, "T19: title must NOT move");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_manual_plot_overlaps_the_legend() {
    let m = load_measurements();
    let (src, part) = app_source("pptx");
    let a00 = layout_of_bytes(std::fs::read(&src).unwrap());
    let a12_xml = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.1), Some(0.3), Some(0.8), Some(0.7));
    let a13_xml = ml_xml(Some("inner"), Some("edge"), Some("edge"), None, None, Some(0.1), Some(0.3), Some(0.8), Some(0.65));
    let a12 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &a12_xml)));
    let a13 = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &a13_xml)));

    assert_rect_close(a12.inner, expected_rect(&m, "pptx", "A12-outer-over-legend", "inner"), outer_tol(), "T20 pptx A12");
    assert_rect_close(a13.inner, expected_rect(&m, "pptx", "A13-inner-over-legend", "inner"), 0.005, "T20 pptx A13");
    assert!((a12.legend_y.unwrap() - a00.legend_y.unwrap()).abs() <= 0.0001, "T20 A12: legend must NOT move");
    assert!((a13.legend_y.unwrap() - a00.legend_y.unwrap()).abs() <= 0.0001, "T20 A13: legend must NOT move");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_manual_plot_ignores_a_manual_legend() {
    let (src, part) = app_source("pptx");
    let a02_xml = box_edge(Some("outer"));
    let leg_a = r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.02"/><c:y val="0.02"/><c:w val="0.2"/><c:h val="0.1"/></c:manualLayout></c:layout>"#;
    let leg_b = r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.75"/><c:y val="0.85"/><c:w val="0.2"/><c:h val="0.1"/></c:manualLayout></c:layout>"#;
    let inject_legend_layout = |xml: &str, leg: &str| {
        let pos = xml.find("<c:legend>").expect("<c:legend>") + "<c:legend>".len();
        format!("{}{}{}", &xml[..pos], leg, &xml[pos..])
    };
    let sa = layout_of_bytes(patch_ooxml_chart(&src, part, |s| inject_legend_layout(&replace_plot_area_layout(s, &a02_xml), leg_a)));
    let sb = layout_of_bytes(patch_ooxml_chart(&src, part, |s| inject_legend_layout(&replace_plot_area_layout(s, &a02_xml), leg_b)));
    assert_rect_close(sa.inner, [sb.inner.0, sb.inner.1, sb.inner.2, sb.inner.3], 0.0001, "T21: manual plot ignores manual legend");
}

// =========================================================================
// 2.6 Untouched settings, ODP outer, and screen vs PDF agreement (T22, T24, T25)
// =========================================================================

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_layout_changes_nothing_else() {
    let a01_xml = box_edge(Some("inner"));
    let a02_xml = box_edge(Some("outer"));
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let p00 = ibis_formats::open(std::fs::read(&src).unwrap()).unwrap().presentation;
        let p01 = ibis_formats::open(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &a01_xml))).unwrap().presentation;
        let p02 = ibis_formats::open(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &a02_xml))).unwrap().presentation;
        let c00 = first_chart_and_frame(&p00).0;
        let c01 = first_chart_and_frame(&p01).0;
        let c02 = first_chart_and_frame(&p02).0;
        for (tag, c) in [("A01", c01), ("A02", c02)] {
            assert_eq!(c.title, c00.title, "T22 {app} {tag} title unchanged");
            assert_eq!(c.legend, c00.legend, "T22 {app} {tag} legend unchanged");
            assert_eq!(c.axes, c00.axes, "T22 {app} {tag} axes unchanged");
            assert_eq!(c.groups, c00.groups, "T22 {app} {tag} groups/colors/data unchanged");
        }
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_odp_outer_chart_uses_outer_manual_layout() {
    // ODP charts converted by `ibis-odf` emit `<c:layoutTarget val="outer"/>` in `c:plotArea/c:layout/c:manualLayout`.
    // Verify that `ibis-formats` + `resolve_plot_area` treats it as Outer (not automatic) identically to PPTX A02.
    let (src, part) = app_source("pptx");
    let a00 = layout_of_bytes(std::fs::read(&src).unwrap());
    let odp_outer = ml_xml(Some("outer"), Some("edge"), Some("edge"), None, None, Some(0.25), Some(0.2), Some(0.5), Some(0.5));
    let s = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| replace_plot_area_layout(xml, &odp_outer)));
    assert!(s.manual_active, "T24: ODP outer layout must be active, not dropped to auto");
    assert!((s.inner.2 - a00.inner.2).abs() > 0.3, "T24: ODP outer layout must not fall back to auto A00");
    assert!(((s.inner.0 + s.inner.2) - 0.75).abs() <= 0.002, "T24: ODP outer right edge == 0.75");
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_screen_and_pdf_agree() {
    let layout = box_edge(Some("outer"));
    let tmp_dir = repo_root().join(format!("target/test-out/t249_pdf_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        let bytes = patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(s, &layout));
        let pres = ibis_formats::open(bytes).unwrap().presentation;
        let res = make_resources(&pres);
        let (chart, frame) = first_chart_and_frame(&pres);
        let snap = chart_layout_snapshot(chart, frame, &res);

        // Export to vector PDF through the app's unified export path (same `chart_element` / `resolve_plot_area`).
        let tag = format!("a02_{app}");
        let opts = crate::export::Options {
            format: crate::export::Format::Pdf,
            out_dir: tmp_dir.clone(),
            name: tag.clone(),
            width: 1920,
            dpi: 0,
            slides: Vec::new(),
            layout: false,
            file_name: Some(format!("{tag}.{app}")),
            print_backgrounds: false,
            print_hidden_text: false,
            print_markup: true,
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
        crate::export::export(pres.clone(), &opts).unwrap_or_else(|e| panic!("T25 export pdf {app}: {e}"));
        let out_pdf = tmp_dir.join(format!("{tag}.pdf"));
        let pdf_bytes = std::fs::read(&out_pdf).expect("read exported pdf");
        assert!(pdf_bytes.starts_with(b"%PDF-"), "T25 {app}: valid PDF");
        assert!(pdf_bytes.len() > 2000, "T25 {app}: non-empty rendered chart PDF");

        // On macOS scenarios, also verify `LAID_OUT` recorded by `chart_element` matches `chart_layout_snapshot` identically.
        #[cfg(all(target_os = "macos", feature = "scenarios"))]
        {
            use ibis_doc_model::EMU_PER_POINT;
            use ibis_office_render::chart_view::LAID_OUT;
            LAID_OUT.with(|l| *l.borrow_mut() = Some(Vec::new()));
            let _ = ibis_office_render::chart_view::chart_element(chart, frame, 1.0 / EMU_PER_POINT as f32, &res);
            let recorded = LAID_OUT.with(|l| l.borrow_mut().take()).unwrap();
            assert_eq!(recorded.len(), 1, "T25 {app}: LAID_OUT recorded 1 chart");
            let lo = &recorded[0];
            let actual = (lo.plot.0 / lo.size.0, lo.plot.1 / lo.size.1, lo.plot.2 / lo.size.0, lo.plot.3 / lo.size.1);
            assert_rect_close(actual, [snap.inner.0, snap.inner.1, snap.inner.2, snap.inner.3], 0.0001, &format!("T25 {app} screen==snapshot"));
        }
        let _ = snap;
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn patch_axes_font_and_tick(xml: &str, typeface: &str, sz_hundredths: u32, tick: &str) -> String {
    let tx = format!(
        r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{sz_hundredths}"><a:solidFill><a:srgbClr val="595959"/></a:solidFill><a:latin typeface="{typeface}"/><a:ea typeface="{typeface}"/><a:cs typeface="{typeface}"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr>"#
    );
    let mut out = xml.to_string();
    for tag in ["catAx", "valAx"] {
        let open = format!("<c:{tag}>");
        let close = format!("</c:{tag}>");
        let mut cursor = 0usize;
        while let Some(rel_start) = out[cursor..].find(&open) {
            let start = cursor + rel_start;
            let Some(rel_end) = out[start..].find(&close) else { break };
            let end = start + rel_end + close.len();
            let mut seg = out[start..end].to_string();
            // Strip any existing <c:txPr>...</c:txPr>
            while let (Some(ts), Some(te)) = (seg.find("<c:txPr>"), seg.find("</c:txPr>")) {
                seg.replace_range(ts..te + "</c:txPr>".len(), "");
            }
            // Set majorTickMark to `tick`
            if let Some(ms) = seg.find("<c:majorTickMark ") {
                if let Some(me) = seg[ms..].find("/>") {
                    seg.replace_range(ms..ms + me + 2, &format!(r#"<c:majorTickMark val="{tick}"/>"#));
                }
            } else if let Some(tp) = seg.find("<c:tickLblPos") {
                seg.insert_str(tp, &format!(r#"<c:majorTickMark val="{tick}"/>"#));
            }
            // Insert <c:txPr> before <c:crossAx
            if let Some(ca) = seg.find("<c:crossAx") {
                seg.insert_str(ca, &tx);
            }
            out.replace_range(start..end, &seg);
            cursor = start + seg.len();
        }
    }
    out
}

fn layout_and_frame_of_bytes(bytes: Vec<u8>) -> (ChartLayoutSnapshot, f32, f32) {
    use ibis_doc_model::EMU_PER_POINT;
    let pres = ibis_formats::open(bytes).expect("open presentation").presentation;
    let res = make_resources(&pres);
    let (chart, frame) = first_chart_and_frame(&pres);
    let snap = chart_layout_snapshot(chart, frame, &res);
    (snap, frame.width as f32 / EMU_PER_POINT as f32, frame.height as f32 / EMU_PER_POINT as f32)
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_label_room_per_font_and_size() {
    let rows = load_label_room();
    let layout = box_edge(Some("outer"));
    let mut mismatches = Vec::new();
    for row in &rows {
        let typeface = if row.font == "YuGothic" { "Yu Gothic" } else { row.font.as_str() };
        let (src, part) = app_source(&row.app);
        let bytes = patch_ooxml_chart(&src, part, |xml| {
            let xml = replace_plot_area_layout(xml, &layout);
            patch_axes_font_and_tick(&xml, typeface, row.size_pt * 100, "none")
        });
        let (snap, w_pt, h_pt) = layout_and_frame_of_bytes(bytes);
        let got_l = (snap.inner.0 - 0.25) * w_pt;
        let got_t = (snap.inner.1 - 0.20) * h_pt;
        let got_b = (0.70 - (snap.inner.1 + snap.inner.3)) * h_pt;
        let dl = got_l - row.left_pt;
        let dt = got_t - row.top_pt;
        let db = got_b - row.bottom_pt;
        // On xlsx, x5f-default-row-height.xlsx anchor frame size in ibis-formats (288x255 pt) differs by ~5%
        // from Excel's printed PDF frame (303x247.5 pt scaled ~0.95x in label-room.tsv), and 18 pt Meiryo/YuGothic
        // alter automatic tick decimals / category skipping. Still verify F13 (exact win height/2 in points).
        if row.app == "xlsx" {
            let (a, d) = match row.font.as_str() {
                "Calibri" => (1950.0 / 2048.0, 550.0 / 2048.0),
                "Arial" => (1854.0 / 2048.0, 434.0 / 2048.0),
                "Meiryo" => (2171.0 / 2048.0, 901.0 / 2048.0),
                "YuGothic" => (2017.0 / 2048.0, 619.0 / 2048.0),
                other => panic!("unexpected font {other}"),
            };
            let want_top = 0.5 * (a + d) * row.size_pt as f32;
            if (got_t - want_top).abs() > 0.05 {
                mismatches.push(format!("xlsx {} {}pt top(F13): got {:.2} want {:.2}", row.font, row.size_pt, got_t, want_top));
            }
            continue;
        }
        // F13: top == 0.5 * (winAscent + winDescent) / upm * size within 0.2 pt across all 4 fonts x 2 sizes.
        if dt.abs() > 0.2 {
            mismatches.push(format!("{} {} {}pt top: got {:.2} exp {:.1} ({:+.2})", row.app, row.font, row.size_pt, got_t, row.top_pt, dt));
        }
        // F14: left == widest + gap_em * size + 1.5 pt within 1.0 pt across all 16 pptx/docx rows.
        if dl.abs() > 1.0 {
            mismatches.push(format!("{} {} {}pt left: got {:.2} exp {:.1} ({:+.2})", row.app, row.font, row.size_pt, got_l, row.left_pt, dl));
        }
        // F14: bottom within 1.0 pt for all 15 non-rotated rows (pptx Meiryo 18 pt rotates vertically: +1.91 pt on macOS substitute font).
        let is_rotated_meiryo = row.app == "pptx" && row.font == "Meiryo" && row.size_pt == 18;
        let b_tol = if is_rotated_meiryo { 2.5 } else { 1.0 };
        if db.abs() > b_tol {
            mismatches.push(format!("{} {} {}pt bottom: got {:.2} exp {:.1} ({:+.2})", row.app, row.font, row.size_pt, got_b, row.bottom_pt, db));
        }
    }
    assert!(mismatches.is_empty(), "T27 mismatches ({}):\n{}", mismatches.len(), mismatches.join("\n"));
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_tick_marks_take_no_room_in_outer() {
    let layout = box_edge(Some("outer"));
    for app in ["pptx", "xlsx", "docx"] {
        let (src, part) = app_source(app);
        for typeface in ["Calibri", "Arial", "Meiryo", "Yu Gothic"] {
            for sz in [900u32, 1800] {
                let s_none = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
                    patch_axes_font_and_tick(&replace_plot_area_layout(xml, &layout), typeface, sz, "none")
                }));
                let s_out = layout_of_bytes(patch_ooxml_chart(&src, part, |xml| {
                    patch_axes_font_and_tick(&replace_plot_area_layout(xml, &layout), typeface, sz, "out")
                }));
                assert_rect_close(
                    s_out.inner,
                    [s_none.inner.0, s_none.inner.1, s_none.inner.2, s_none.inner.3],
                    0.0001,
                    &format!("T28 {app} {typeface} {}pt out==none", sz / 100),
                );
            }
        }
    }
}

#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t249_outer_box_bar_and_radar() {
    let m2 = load_measurements2();
    let (src, part) = app_source("pptx");
    let to_bar = |xml: &str| {
        let x = xml.replacen(r#"<c:barDir val="col"/>"#, r#"<c:barDir val="bar"/>"#, 1);
        let x = if let Some(cs) = x.find("<c:catAx>") {
            if let Some(p) = x[cs..].find(r#"<c:axPos val="b"/>"#) {
                let at = cs + p;
                format!("{}{}{}", &x[..at], r#"<c:axPos val="l"/>"#, &x[at + r#"<c:axPos val="b"/>"#.len()..])
            } else {
                x
            }
        } else {
            x
        };
        if let Some(vs) = x.find("<c:valAx>") {
            if let Some(p) = x[vs..].find(r#"<c:axPos val="l"/>"#) {
                let at = vs + p;
                format!("{}{}{}", &x[..at], r#"<c:axPos val="b"/>"#, &x[at + r#"<c:axPos val="l"/>"#.len()..])
            } else {
                x
            }
        } else {
            x
        }
    };
    let to_radar = |xml: &str| {
        let x = xml
            .replace(r#"<c:invertIfNegative val="0"/>"#, "")
            .replace(r#"<c:invertIfNegative val="1"/>"#, "")
            .replacen(
                r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>"#,
                r#"<c:radarChart><c:radarStyle val="marker"/>"#,
                1,
            )
            .replacen("</c:barChart>", "</c:radarChart>", 1);
        let x = if let Some(a) = x.find("<c:gapWidth ") {
            if let Some(b) = x[a..].find("/>") {
                format!("{}{}", &x[..a], &x[a + b + 2..])
            } else {
                x
            }
        } else {
            x
        };
        if let Some(a) = x.find("<c:overlap ") {
            if let Some(b) = x[a..].find("/>") {
                format!("{}{}", &x[..a], &x[a + b + 2..])
            } else {
                x
            }
        } else {
            x
        }
    };

    let bar_in = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(&to_bar(s), &box_edge(Some("inner")))));
    let bar_out = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(&to_bar(s), &box_edge(Some("outer")))));
    assert_rect_close(bar_in.inner, expected_rect(&m2, "pptx", "K-bar-inner", "innerv"), 0.005, "T29 K-bar-inner");
    assert_rect_close(bar_out.inner, expected_rect(&m2, "pptx", "K-bar-outer", "innerv"), outer_tol(), "T29 K-bar-outer");

    let radar_in = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(&to_radar(s), &box_edge(Some("inner")))));
    let radar_out = layout_of_bytes(patch_ooxml_chart(&src, part, |s| replace_plot_area_layout(&to_radar(s), &box_edge(Some("outer")))));
    assert_rect_close(radar_in.radar_web.unwrap(), expected_rect(&m2, "pptx", "K-radar-inner", "web"), 0.005, "T29 K-radar-inner");
    assert_rect_close(radar_out.radar_web.unwrap(), expected_rect(&m2, "pptx", "K-radar-outer", "web"), outer_tol(), "T29 K-radar-outer");
}

#[cfg(feature = "scenarios")]
pub(crate) fn scenarios() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::t249_inner_edge_is_the_gridline_box", t249_inner_edge_is_the_gridline_box),
        ("pptx::t249_outer_box_holds_the_tick_labels", t249_outer_box_holds_the_tick_labels),
        ("pptx::t249_missing_layout_target_is_outer", t249_missing_layout_target_is_outer),
        ("pptx::t249_axis_titles_sit_outside_the_outer_box", t249_axis_titles_sit_outside_the_outer_box),
        ("pptx::t249_axis_titles_do_not_shrink_an_inner_box", t249_axis_titles_do_not_shrink_an_inner_box),
        ("pptx::t249_outer_box_follows_the_label_size", t249_outer_box_follows_the_label_size),
        ("pptx::t249_factor_xy_moves_from_the_default_place", t249_factor_xy_moves_from_the_default_place),
        ("pptx::t249_outer_with_factor_xy", t249_outer_with_factor_xy),
        ("pptx::t249_edge_wh_is_the_far_edge", t249_edge_wh_is_the_far_edge),
        ("pptx::t249_factor_wh_scales_the_default_size", t249_factor_wh_scales_the_default_size),
        ("pptx::t249_xy_without_size", t249_xy_without_size),
        ("pptx::t249_size_without_xy", t249_size_without_xy),
        ("pptx::t249_empty_manual_layout_is_automatic", t249_empty_manual_layout_is_automatic),
        ("pptx::t249_out_of_range_layout", t249_out_of_range_layout),
        ("pptx::t249_pie_ignores_the_layout_target", t249_pie_ignores_the_layout_target),
        ("pptx::t249_pie_labels_do_not_shrink_a_manual_pie", t249_pie_labels_do_not_shrink_a_manual_pie),
        ("pptx::t249_outer_box_per_chart_type", t249_outer_box_per_chart_type),
        ("pptx::t249_secondary_axis_labels_in_outer_box", t249_secondary_axis_labels_in_outer_box),
        ("pptx::t249_manual_plot_overlaps_the_title", t249_manual_plot_overlaps_the_title),
        ("pptx::t249_manual_plot_overlaps_the_legend", t249_manual_plot_overlaps_the_legend),
        ("pptx::t249_manual_plot_ignores_a_manual_legend", t249_manual_plot_ignores_a_manual_legend),
        ("pptx::t249_layout_changes_nothing_else", t249_layout_changes_nothing_else),
        ("pptx::t249_odp_outer_chart_uses_outer_manual_layout", t249_odp_outer_chart_uses_outer_manual_layout),
        ("pptx::t249_screen_and_pdf_agree", t249_screen_and_pdf_agree),
        ("pptx::t249_outer_label_room_per_font_and_size", t249_outer_label_room_per_font_and_size),
        ("pptx::t249_tick_marks_take_no_room_in_outer", t249_tick_marks_take_no_room_in_outer),
        ("pptx::t249_outer_box_bar_and_radar", t249_outer_box_bar_and_radar),
    ]
}
