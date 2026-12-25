// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The automatic plot's top and bottom of a chart in a document and in a workbook against Word's and Excel's PDFs
//! (`tasks/doc/test-design/chart-host-bands.md`). PowerPoint, Word and Excel place the plot by the same bands (chart-axis-major-units.md 3a, 3b:
//! the category labels' s/3 + (lblOffset/100)·win/4 + row + 6.4, a legend's line + 12, the top's 5 + max(6, half the top label's line)), and
//! a theme font of the chart (+mn-lt) comes from the host file's theme. The files in `test/corpus-report/docx/chart-host-bands/` and
//! `test/corpus-report/xlsx/chart-host-bands/` are the PowerPoint trials of `make_cat.py`/`make_legend.py` with their chart put into
//! `test/editing/docx-chart.docx` (frame 360 x 216 pt) and `test/editing/xlsx-compatibility-v1.xlsx` (403.08 x 216.48 pt) by `make_hosts.py`
//! of `chart-axis-major-units-data`; the numbers are the plot's top from the frame's top and its bottom to the frame's bottom where Word and
//! Excel for Windows (Microsoft 365, 2026-12-18) drew it in their PDFs.

use std::path::Path;

use ibis_doc_model::{Block, Chart, EmuRect, FlowRunKind, Presentation, ShapeKind};
use ibis_office_render::chart_view::chart_layout_snapshot;
use ibis_office_render::shape_view::Resources;

/// The PDFs' numbers have two decimals, and the hosts' frame lines are drawn 0.24 pt apart (chart-host-bands.md, 2).
const TOLERANCE_PT: f32 = 0.3;

fn first_chart(pres: &Presentation) -> (&Chart, EmuRect) {
    for shape in pres.slides.iter().flat_map(|s| &s.shapes) {
        if let ShapeKind::Chart(c) = &shape.kind {
            return (c, shape.frame);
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
    panic!("no chart");
}

/// The plot's top from the frame's top and its bottom to the frame's bottom, in points.
fn plot_top_and_bottom(app: &str, name: &str) -> (f32, f32) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/corpus-report").join(app).join("chart-host-bands").join(format!("{name}.{app}"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let pres = ibis_formats::open(bytes).expect("open").presentation;
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let res = cx.update(|app| {
        let r = Resources::new(&pres, app);
        r.preload.wait_all();
        r
    });
    let (chart, frame) = first_chart(&pres);
    let (_, y, _, h) = chart_layout_snapshot(chart, frame, &res).inner;
    let frame_h = frame.height as f32 / 12_700.0;
    (y * frame_h, (1.0 - y - h) * frame_h)
}

fn check(app: &str, cases: &[(&str, f32, f32)]) {
    let mut wrong = Vec::new();
    for &(name, top, bottom) in cases {
        let (t, b) = plot_top_and_bottom(app, name);
        if (t - top).abs() > TOLERANCE_PT || (b - bottom).abs() > TOLERANCE_PT {
            wrong.push(format!("{app} {name}: top {t:.2} bottom {b:.2}, Office {top:.2} {bottom:.2}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// H1: the category labels' band (one row) in a document and in a workbook is PowerPoint's: the size, the face's line, lblOffset (0, 500),
/// a tick mark outside.
#[test]
#[ignore = "chart-host-bands: main に PowerPoint の帯（分類の字 s/3＋lblOffset·win/4＋行＋6.4、上 5＋max(6, 行/2)）が無く、文書・表計算は今の帯（字の大きさだけ）のまま。上 12.10（Office 11.00）、下は c-cal-lat-sz800 で 19.00（Office 21.34）。PowerPoint の帯が main に入ってから"]
fn h1_the_category_band_of_a_document_s_chart_is_powerpoint_s() {
    check("docx", &[
        ("c-cal-lat-sz800", 11.00, 21.34),
        ("c-cal-lat-sz1200", 11.00, 28.77),
        ("c-cal-lat-sz2000", 11.00, 43.61),
        ("c-msg-ja-sz1200", 11.00, 28.98),
        ("c-mei-lat-sz1200", 11.00, 32.98),
        ("c-yug-ja-sz2000", 11.00, 53.09),
        ("o-0-sz1200", 11.00, 25.10),
        ("o-500-sz1200", 11.00, 43.42),
        ("k-out-sz1200", 11.00, 28.77),
        ("c-cal-lat-sz3200", 11.00, 65.88),
        ("c-yug-lat-sz3200", 11.00, 68.69),
    ]);
}

#[test]
#[ignore = "chart-host-bands: main に PowerPoint の帯（分類の字 s/3＋lblOffset·win/4＋行＋6.4、上 5＋max(6, 行/2)）が無く、文書・表計算は今の帯（字の大きさだけ）のまま。上 12.10（Office 11.00）、下は c-cal-lat-sz800 で 19.00（Office 21.34）。PowerPoint の帯が main に入ってから"]
fn h1_the_category_band_of_a_workbook_s_chart_is_powerpoint_s() {
    check("xlsx", &[
        ("c-cal-lat-sz800", 11.00, 21.34),
        ("c-cal-lat-sz1200", 11.00, 28.77),
        ("c-cal-lat-sz2000", 11.00, 43.61),
        ("c-msg-ja-sz1200", 11.00, 28.98),
        ("c-mei-lat-sz1200", 11.00, 32.98),
        ("c-yug-ja-sz2000", 11.00, 53.09),
        ("o-0-sz1200", 11.00, 25.10),
        ("o-500-sz1200", 11.00, 43.42),
        ("k-out-sz1200", 11.00, 28.77),
        ("c-cal-lat-sz3200", 11.00, 65.88),
        ("c-yug-lat-sz3200", 11.00, 68.69),
    ]);
}

/// H2: a legend of one row below or above: its line and 12, and the top's band for one above. The category labels are in the theme's font,
/// so a workbook's numbers (Aptos Narrow) are 0.44 pt below a document's (游明朝).
#[test]
#[ignore = "chart-host-bands: main に PowerPoint の凡例の帯（凡例の行＋12）と上の帯が無く、今の帯のまま（g-t-cal-lat-sz3200 の上 92.10、Office 61.67）。PowerPoint の帯が main に入ってから"]
fn h2_a_legend_s_band_of_a_document_s_chart_is_powerpoint_s() {
    check("docx", &[
        ("g-b-cal-lat-sz800", 11.00, 56.13),
        ("g-b-cal-lat-sz2000", 11.00, 70.64),
        ("g-b-msg-lat-sz1200", 11.00, 58.35),
        ("g-b-yug-ja-sz1200", 11.00, 61.76),
        ("g-t-cal-lat-sz1200", 37.50, 34.47),
        ("g-t-cal-lat-sz3200", 61.67, 34.47),
        ("g-t-yug-ja-sz2000", 48.48, 34.47),
    ]);
}

#[test]
#[ignore = "chart-host-bands: main に PowerPoint の凡例の帯（凡例の行＋12）と上の帯が無く、今の帯のまま（g-t-cal-lat-sz3200 の上 92.10、Office 61.67）。PowerPoint の帯が main に入ってから"]
fn h2_a_legend_s_band_of_a_workbook_s_chart_is_powerpoint_s() {
    check("xlsx", &[
        ("g-b-cal-lat-sz800", 11.00, 55.69),
        ("g-b-cal-lat-sz2000", 11.00, 70.19),
        ("g-b-msg-lat-sz1200", 11.00, 57.91),
        ("g-b-yug-ja-sz1200", 11.00, 61.31),
        ("g-t-cal-lat-sz1200", 37.50, 34.02),
        ("g-t-cal-lat-sz3200", 61.67, 34.02),
        ("g-t-yug-ja-sz2000", 48.48, 34.02),
    ]);
}

/// H3: the chart's theme font (+mn-lt, +mn-ea) is the host file's: 游明朝 in the document, Aptos Narrow in the workbook (g-none: the category
/// labels as the generator wrote them); with the faces written out the three hosts agree (f-*: Latin + East Asian).
#[test]
#[ignore = "chart-host-bands: グラフのテーマの書体をホストのテーマから解くことと、上・下の帯（g-none の下 24.96、Office 34.47）が main に無い"]
fn h3_a_chart_s_theme_font_is_the_host_s() {
    check("docx", &[
        ("g-none", 11.00, 34.47),
        ("f-calyug", 11.00, 34.13),
        ("f-calmin", 11.00, 34.12),
        ("f-minmin", 11.00, 34.47),
        ("f-mingoth", 11.00, 34.59),
    ]);
    check("xlsx", &[
        ("g-none", 11.00, 34.02),
        ("f-calyug", 11.00, 34.13),
        ("f-calmin", 11.00, 34.12),
        ("f-minmin", 11.00, 34.47),
        ("f-mingoth", 11.00, 34.59),
    ]);
}

/// H5: 32 pt category labels in a narrow frame: Word and Excel break or turn the East Asian ones and Meiryo, and keep the Latin ones on one row
/// (in H1). The rule of when they break is not known yet (chart-host-bands.md, 4).
#[test]
#[ignore = "chart-host-bands: 分類の字を折り返す・回す規則が未確定"]
fn h5_large_category_labels_in_a_narrow_frame() {
    check("docx", &[
        ("c-msg-ja-sz3200", 11.00, 121.83),
        ("c-mei-ja-sz3200", 11.00, 95.86),
        ("c-yug-ja-sz3200", 11.00, 88.00),
        ("c-mei-lat-sz3200", 11.00, 125.11),
    ]);
    check("xlsx", &[
        ("c-msg-ja-sz3200", 11.00, 122.07),
        ("c-mei-ja-sz3200", 11.00, 95.86),
        ("c-yug-ja-sz3200", 11.00, 124.75),
        ("c-mei-lat-sz3200", 11.00, 77.11),
    ]);
}

/// H1 (part): Calibri's "Cat 1".."Cat 4" at 32 pt stand level under the four categories of the frame in a document and in a workbook, as Word
/// and Excel draw them (their plot's bottom 65.88 pt above the frame's). Labels turned upright would take a band at
/// least as tall as "Cat 1" is wide in that face at 32 pt (Calibri's advances: C 0.533, a 0.479, t 0.335, space 0.226, 1 0.507 em, about 67 pt),
/// so a bottom under that width says they stand level. This holds on main's bands (H1's own numbers wait for PowerPoint's band).
#[test]
fn h1_latin_32_pt_category_labels_stand_level() {
    let mut wrong = Vec::new();
    for app in ["docx", "xlsx"] {
        let (_, bottom) = plot_top_and_bottom(app, "c-cal-lat-sz3200");
        if bottom >= 67.0 {
            wrong.push(format!("{app} c-cal-lat-sz3200: bottom {bottom:.2} pt, the labels are turned"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
