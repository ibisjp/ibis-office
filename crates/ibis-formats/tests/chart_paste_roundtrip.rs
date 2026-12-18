// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Regression & all-path matrix tests for #367/#249 chart font & `plot_area` (`manualLayout`)
//! preservation across:
//! 1. Paste to another workbook (same theme & different theme)
//! 2. Duplicate in same file (XLSX / PPTX / DOCX, existing & newly inserted charts)
//! 3. Duplicate sheet (`CopySheet` in XLSX) & paste slide (`paste_slide` in PPTX)
//! 4. Paste from XLSX to DOCX and PPTX (with data, blank/empty charts including empty pie,
//!    same theme & different theme font/colors, plus title edit after paste)
//! 5. Insert new chart (XLSX / PPTX / DOCX, including empty pie chart)
//! 6. Change chart type (`convert_group` in XLSX / PPTX / DOCX)
//!
//! Covers all 4 conditions:
//! - Single decision source (`default_chart_fonts`) without loosening `save/pptx_chart.rs` `refuse`
//! - Distinction between theme-inherited (`ChartFontSource::Default`, no `<a:latin>`/`<a:ea>` written,
//!   follows destination theme and subsequent theme changes) vs direct font (`ChartFontSource::Direct`,
//!   written verbatim and stays fixed across destination themes and theme changes)
//! - All 5 chart text elements: title, axis title, legend, data labels, and axis tick labels
//! - All 5 `plot_area` modes: None, Inner+Edge, Inner+Factor, Outer+Edge, Outer+Factor

use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::{
    Block, Chart, ChartFontSource, ChartText, ChartTitle, ChartType, Command, DataLabels, EmuRect,
    EmuSize, FlowCommand, FlowPos, FlowRunKind, LayoutMode, LayoutTarget, ManualPlotLayout,
    Presentation, SheetCommand, Shape, ShapeKind,
    chart::default_chart_fonts,
};
use ibis_formats::{NewChartKind, SaveOptions};
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

fn patch_zip_xml(raw: &[u8], part: &str, mut f: impl FnMut(&str) -> String) -> Vec<u8> {
    let archive = Archive::new(Arc::from(raw.to_vec())).expect("open zip");
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let mut data = archive.read(entry).expect("read entry");
        if entry.name == part {
            let xml = String::from_utf8(data).expect("utf8 xml");
            data = f(&xml).into_bytes();
        }
        writer.add(&entry.name, EntryMeta::default(), &data).expect("add zip entry");
    }
    writer.finish().expect("finish zip")
}

fn read_zip_xml_matching(raw: &[u8], prefix: &str) -> Vec<(String, String)> {
    let archive = Archive::new(Arc::from(raw.to_vec())).expect("open zip");
    archive
        .entries()
        .iter()
        .filter(|e| e.name.starts_with(prefix) && e.name.ends_with(".xml"))
        .map(|e| {
            let xml = String::from_utf8(archive.read(e).expect("read")).expect("utf8");
            (e.name.clone(), xml)
        })
        .collect()
}

fn replace_plot_area_layout(xml: &str, layout_xml: &str) -> String {
    let start = xml.find("<c:plotArea>").expect("<c:plotArea> not found") + "<c:plotArea>".len();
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

fn first_para_id(flow: &ibis_doc_model::FlowDocument) -> u32 {
    flow.body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .expect("at least one paragraph")
}

fn first_chart_shape(pres: &Presentation) -> &Shape {
    for slide in &pres.slides {
        for shape in &slide.shapes {
            if matches!(shape.kind, ShapeKind::Chart(_)) {
                return shape;
            }
        }
    }
    if let Some(flow) = &pres.flow {
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(s) = &run.kind
                        && matches!(s.kind, ShapeKind::Chart(_))
                    {
                        return s;
                    }
                }
            }
        }
    }
    panic!("no chart found");
}

fn last_chart_shape(pres: &Presentation) -> &Shape {
    all_chart_shapes(pres).pop().expect("at least one chart")
}

fn all_chart_shapes(pres: &Presentation) -> Vec<&Shape> {
    let mut out = Vec::new();
    for slide in &pres.slides {
        for shape in &slide.shapes {
            if matches!(shape.kind, ShapeKind::Chart(_)) {
                out.push(shape);
            }
        }
    }
    if let Some(flow) = &pres.flow {
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(s) = &run.kind
                        && matches!(s.kind, ShapeKind::Chart(_))
                    {
                        out.push(s);
                    }
                }
            }
        }
    }
    out
}

fn all_charts(pres: &Presentation) -> Vec<&Chart> {
    all_chart_shapes(pres).into_iter().map(chart_ref).collect()
}

fn chart_ref(shape: &Shape) -> &Chart {
    match &shape.kind {
        ShapeKind::Chart(c) => c,
        _ => panic!("not a chart"),
    }
}

fn chart_fonts(chart: &Chart) -> (Option<&str>, Option<&str>) {
    let t = chart
        .axes
        .first()
        .map(|a| &a.text)
        .or_else(|| chart.legend.as_ref().map(|l| &l.text))
        .or_else(|| chart.title.as_ref().map(|t| &t.style))
        .expect("chart has at least one text element");
    (t.font.as_deref(), t.east_asian_font.as_deref())
}

/// Assert all 5 chart text elements (title, axis titles, legend, data labels, axis tick labels)
/// have the expected `(font, east_asian_font, font_source, east_asian_font_source)`.
fn assert_all_five_text_elements(
    chart: &Chart,
    want_latin: Option<&str>,
    want_ea: Option<&str>,
    want_src_l: ChartFontSource,
    want_src_ea: ChartFontSource,
    ctx: &str,
) {
    let check = |label: &str, t: &ChartText| {
        assert_eq!(t.font.as_deref(), want_latin, "{ctx} [{label}] latin font");
        assert_eq!(t.east_asian_font.as_deref(), want_ea, "{ctx} [{label}] east_asian_font");
        assert_eq!(t.font_source, want_src_l, "{ctx} [{label}] font_source");
        assert_eq!(t.east_asian_font_source, want_src_ea, "{ctx} [{label}] east_asian_font_source");
    };
    let title = chart.title.as_ref().unwrap_or_else(|| panic!("{ctx}: missing title"));
    check("title", &title.style);
    let legend = chart.legend.as_ref().unwrap_or_else(|| panic!("{ctx}: missing legend"));
    check("legend", &legend.text);
    assert!(!chart.axes.is_empty(), "{ctx}: missing axes");
    for (i, ax) in chart.axes.iter().enumerate() {
        check(&format!("axis[{i}].text"), &ax.text);
        if let Some(at) = &ax.title {
            check(&format!("axis[{i}].title"), &at.style);
        }
    }
    assert!(chart.axes.iter().any(|a| a.title.is_some()), "{ctx}: expected at least one axis title");
    let labels = chart
        .groups
        .iter()
        .flat_map(|g| &g.series)
        .find_map(|s| s.labels.as_ref())
        .unwrap_or_else(|| panic!("{ctx}: missing data labels"));
    check("data_labels", &labels.style);
}

/// The 5 plot_area configurations: None, Inner×Edge, Inner×Factor, Outer×Edge, Outer×Factor.
const PLOT_LAYOUT_MATRIX: &[(&str, &str, Option<ManualPlotLayout>)] = &[
    ("none", "<c:layout/>", None),
    (
        "inner-edge",
        r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.2"/><c:y val="0.15"/><c:w val="0.6"/><c:h val="0.65"/></c:manualLayout></c:layout>"#,
        Some(ManualPlotLayout {
            target: LayoutTarget::Inner,
            x_mode: LayoutMode::Edge,
            y_mode: LayoutMode::Edge,
            w_mode: LayoutMode::Factor,
            h_mode: LayoutMode::Factor,
            x: Some(20_000),
            y: Some(15_000),
            w: Some(60_000),
            h: Some(65_000),
        }),
    ),
    (
        "inner-factor",
        r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="factor"/><c:yMode val="factor"/><c:wMode val="factor"/><c:hMode val="factor"/><c:x val="0.1"/><c:y val="0.08"/><c:w val="0.55"/><c:h val="0.55"/></c:manualLayout></c:layout>"#,
        Some(ManualPlotLayout {
            target: LayoutTarget::Inner,
            x_mode: LayoutMode::Factor,
            y_mode: LayoutMode::Factor,
            w_mode: LayoutMode::Factor,
            h_mode: LayoutMode::Factor,
            x: Some(10_000),
            y: Some(8_000),
            w: Some(55_000),
            h: Some(55_000),
        }),
    ),
    (
        "outer-edge",
        r#"<c:layout><c:manualLayout><c:layoutTarget val="outer"/><c:xMode val="edge"/><c:yMode val="edge"/><c:wMode val="edge"/><c:hMode val="edge"/><c:x val="0.12"/><c:y val="0.14"/><c:w val="0.82"/><c:h val="0.8"/></c:manualLayout></c:layout>"#,
        Some(ManualPlotLayout {
            target: LayoutTarget::Outer,
            x_mode: LayoutMode::Edge,
            y_mode: LayoutMode::Edge,
            w_mode: LayoutMode::Edge,
            h_mode: LayoutMode::Edge,
            x: Some(12_000),
            y: Some(14_000),
            w: Some(82_000),
            h: Some(80_000),
        }),
    ),
    (
        "outer-factor",
        r#"<c:layout><c:manualLayout><c:layoutTarget val="outer"/><c:xMode val="factor"/><c:yMode val="factor"/><c:x val="0.05"/><c:y val="0.06"/><c:w val="0.7"/><c:h val="0.65"/></c:manualLayout></c:layout>"#,
        Some(ManualPlotLayout {
            target: LayoutTarget::Outer,
            x_mode: LayoutMode::Factor,
            y_mode: LayoutMode::Factor,
            w_mode: LayoutMode::Factor,
            h_mode: LayoutMode::Factor,
            x: Some(5_000),
            y: Some(6_000),
            w: Some(70_000),
            h: Some(65_000),
        }),
    ),
];

/// Build a source workbook from `xlsx-sales.xlsx` (theme: Aptos Narrow / 游ゴシック) with a newly inserted
/// column chart that has ALL 5 text elements (title, axis title, legend, data labels, axis tick labels),
/// either theme-inherited (`direct_fonts = None`) or explicitly direct (`direct_fonts = Some(("Georgia", "Meiryo"))`),
/// patched with `layout_xml`. Returns `(bytes, chart_part_name)`.
fn build_source_xlsx_with_all_five(layout_xml: &str, direct_fonts: Option<(&str, &str)>) -> (Vec<u8>, String) {
    let root = repo_root();
    let book = ibis_formats::open(std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).unwrap()).unwrap();
    let slide = book.presentation.slides[0].id;
    let mut edited = book.presentation.clone();
    let id = edited.new_shape_id();
    let frame = EmuRect::new(0, 0, 4_572_000, 2_743_200);
    let refs = ibis_formats::scatter_refs_for_range(
        &edited,
        "月次売上",
        ibis_doc_model::CellRange { first_row: 2, first_column: 1, last_row: 7, last_column: 2 },
        true,
    )
    .unwrap_or_default();
    let mut shape = book
        .source
        .new_sheet_chart(&edited, slide, id, frame, NewChartKind::ClusteredColumn, refs)
        .unwrap();
    if let ShapeKind::Chart(chart) = &mut shape.kind {
        let base_1400 = chart.default_text_style(1400, edited.theme_fonts.as_ref());
        let base_1000 = chart.default_text_style(1000, edited.theme_fonts.as_ref());
        let apply_direct = |mut st: ibis_doc_model::ChartText| {
            if let Some((l, ea)) = direct_fonts {
                st.font = Some(l.to_string());
                st.east_asian_font = Some(ea.to_string());
                st.font_source = ChartFontSource::Direct;
                st.east_asian_font_source = ChartFontSource::Direct;
            }
            st
        };
        chart.title = Some(ChartTitle { text: "売上推移".to_string(), style: apply_direct(base_1400), at: None });
        chart.legend = Some(ibis_doc_model::Legend {
            source_position: Some(ibis_doc_model::LegendPosition::Bottom),
            side: ibis_doc_model::Side::Bottom,
            overlay: Some(false),
            layout: None,
            text: apply_direct(base_1000.clone()),
            hidden: Vec::new(),
        });
        for ax in &mut chart.axes {
            ax.text = apply_direct(base_1000.clone());
        }
        if let Some(ax) = chart.axes.first_mut() {
            ax.title = Some(ChartTitle { text: "分類軸".to_string(), style: apply_direct(base_1000.clone()), at: None });
        }
        for ser in chart.groups.iter_mut().flat_map(|g| g.series.iter_mut()) {
            ser.labels = Some(DataLabels { show_value: true, style: apply_direct(base_1000.clone()), ..Default::default() });
        }
        chart.apply_default_series_colors(&edited.theme_colors, None);
    }
    let idx = edited.slides[0].shapes.len();
    edited
        .apply(Command::InsertShape { slide, shapes: vec![(idx, shape)] })
        .unwrap();
    let bytes = book.source.save(&edited, SaveOptions::default()).unwrap();
    let mut chart_parts: Vec<String> = read_zip_xml_matching(&bytes, "xl/charts/chart")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    chart_parts.sort();
    let chart_part = chart_parts.last().cloned().expect("inserted chart part");
    let patched = patch_zip_xml(&bytes, &chart_part, |xml| replace_plot_area_layout(xml, layout_xml));
    (patched, chart_part)
}

/// Paste `src_shape` + `foreign` into a destination package (XLSX, PPTX, or DOCX),
/// applying `retheme` and `retheme_fonts` to both the pasted shape and `foreign.chart` just as
/// `shape_clipboard.rs` does, then save, reopen, and return `(saved_bytes, reopened_presentation, pasted_chart)`.
fn paste_foreign_and_reopen(
    dest_bytes: Vec<u8>,
    src_shape: &Shape,
    foreign: ibis_formats::ForeignChart,
    edit_title_after_paste: Option<&str>,
) -> (Vec<u8>, Presentation, Chart) {
    let dest = ibis_formats::open(dest_bytes).expect("open dest");
    let mut edited = dest.presentation.clone();
    let mut pasted = src_shape.clone();
    let mut foreign = foreign;
    let colors = edited.theme_colors.clone();
    let theme_fonts = edited.theme_fonts.clone();
    if !colors.is_empty() {
        pasted.retheme(&colors);
        foreign.chart.retheme(&colors);
    }
    if let ShapeKind::Chart(c) = &mut pasted.kind {
        c.retheme_fonts(theme_fonts.as_ref());
    }
    foreign.chart.retheme_fonts(theme_fonts.as_ref());
    if let Some(new_title) = edit_title_after_paste
        && let ShapeKind::Chart(c) = &mut pasted.kind
        && let Some(t) = c.title.as_mut()
    {
        t.text = new_title.to_string();
    }
    let before_count = all_charts(&edited).len();
    if let Some(flow) = edited.flow.as_deref() {
        let id = ibis_doc_model::ShapeId(flow.new_shape_id());
        let para = first_para_id(flow);
        pasted.id = id;
        pasted.floating = None;
        dest.source.note_foreign_chart(id, foreign);
        edited
            .apply(Command::Flow(FlowCommand::InsertChart {
                at: FlowPos { para, offset: 0 },
                shape: Box::new(pasted),
            }))
            .expect("insert foreign chart in docx");
    } else {
        let slide = edited.slides[0].id;
        let id = edited.new_shape_id();
        pasted.id = id;
        dest.source.note_foreign_chart(id, foreign);
        let idx = edited.slides[0].shapes.len();
        edited
            .apply(Command::InsertShape { slide, shapes: vec![(idx, pasted)] })
            .expect("insert foreign chart in slide/sheet");
    }
    let saved = dest
        .source
        .save(&edited, SaveOptions::default())
        .expect("save destination with foreign chart");
    let reopened = ibis_formats::open(saved.clone()).expect("reopen saved destination");
    let charts = all_charts(&reopened.presentation);
    assert_eq!(charts.len(), before_count + 1, "chart count after paste+save+reopen");
    let chart = charts.last().copied().unwrap().clone();
    (saved, reopened.presentation, chart)
}

/// Paths 1 & 4 + Conditions 2 & 3:
/// Paste XLSX chart (ALL 5 text elements: title, axis title, legend, data labels, axis tick labels)
/// into another XLSX, PPTX, and DOCX across ALL 5 `plot_area` modes × BOTH theme-inherited AND direct fonts
/// × BOTH same-theme AND different-theme destinations (including dark `tx1` + subsequent theme change!).
#[test]
fn paste_foreign_chart_preserves_theme_vs_direct_fonts_and_manual_layout_all_five_elements() {
    let root = repo_root();
    let same_theme_xlsx = std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).unwrap();
    let diff_theme_xlsx = std::fs::read(root.join("test/editing/dup-row-control.xlsx")).unwrap();
    let diff_theme_pptx = std::fs::read(root.join("test/editing/k0066-emoji.pptx")).unwrap();
    let diff_theme_docx = std::fs::read(root.join("test/editing/autospace-letters.docx")).unwrap();
    // Dark theme PPTX with a different `tx1` colour (`FFFFFF`) AND a different minor font (`Georgia`).
    let dark_tx1_pptx = patch_zip_xml(&diff_theme_pptx, "ppt/theme/theme1.xml", |xml| {
        xml.replace(r#"<a:sysClr val="windowText" lastClr="000000"/>"#, r#"<a:srgbClr val="FFFFFF"/>"#)
            .replace(r#"<a:minorFont><a:latin typeface="游ゴシック""#, r#"<a:minorFont><a:latin typeface="Georgia""#)
    });

    for &(layout_name, layout_xml, expected_layout) in PLOT_LAYOUT_MATRIX {
        for (font_mode, direct_fonts) in [("theme", None), ("direct", Some(("Georgia", "Meiryo")))] {
            let (src_bytes, src_chart_part) = build_source_xlsx_with_all_five(layout_xml, direct_fonts);

            // Condition 2 check on saved source XML: theme-inherited chart must NOT write `<a:latin>` or `<a:ea>`!
            let src_xml = read_zip_xml_matching(&src_bytes, &src_chart_part)
                .into_iter()
                .next()
                .expect("src chart xml")
                .1;
            if direct_fonts.is_none() {
                assert!(!src_xml.contains("<a:latin"), "{layout_name}/theme: saved XML must NOT write <a:latin>: {src_xml}");
                assert!(!src_xml.contains("<a:ea"), "{layout_name}/theme: saved XML must NOT write <a:ea>: {src_xml}");
            } else {
                assert!(src_xml.contains(r#"typeface="Georgia""#), "{layout_name}/direct: saved XML must keep Georgia");
                assert!(src_xml.contains(r#"typeface="Meiryo""#), "{layout_name}/direct: saved XML must keep Meiryo");
            }

            let src = ibis_formats::open(src_bytes).expect("open source workbook");
            let src_shape = last_chart_shape(&src.presentation).clone();
            let src_chart = chart_ref(&src_shape);
            assert_eq!(src_chart.plot_area, expected_layout, "{layout_name}/{font_mode}: source plot_area");
            match direct_fonts {
                None => assert_all_five_text_elements(
                    src_chart,
                    Some("Aptos Narrow"),
                    Some("游ゴシック"),
                    ChartFontSource::Default,
                    ChartFontSource::Default,
                    &format!("{layout_name}/theme/src"),
                ),
                Some((l, ea)) => assert_all_five_text_elements(
                    src_chart,
                    Some(l),
                    Some(ea),
                    ChartFontSource::Direct,
                    ChartFontSource::Direct,
                    &format!("{layout_name}/direct/src"),
                ),
            }

            let foreign = src
                .source
                .foreign_chart(&src.presentation, src_shape.id)
                .expect("foreign_chart");
            assert_eq!(foreign.chart, *src_chart, "{layout_name}/{font_mode}: foreign_chart matches source");

            let destinations: &[(&str, &[u8], &str, Option<&str>)] = &[
                ("same-theme-xlsx", &same_theme_xlsx, "xl/charts/chart", None),
                ("diff-theme-xlsx", &diff_theme_xlsx, "xl/charts/chart", None),
                ("diff-theme-pptx", &diff_theme_pptx, "ppt/charts/chart", None),
                ("diff-theme-pptx-edited-title", &diff_theme_pptx, "ppt/charts/chart", Some("編集後タイトル")),
                ("dark-tx1-diff-font-pptx", &dark_tx1_pptx, "ppt/charts/chart", None),
                ("diff-theme-docx", &diff_theme_docx, "word/charts/chart", None),
                ("diff-theme-docx-edited-title", &diff_theme_docx, "word/charts/chart", Some("文書タイトル")),
            ];

            for &(dest_name, dest_bytes, chart_prefix, edited_title) in destinations {
                let (saved_bytes, reopened_pres, reopened) = paste_foreign_and_reopen(
                    dest_bytes.to_vec(),
                    &src_shape,
                    foreign.clone(),
                    edited_title,
                );
                assert_eq!(
                    reopened.plot_area, expected_layout,
                    "{layout_name}/{font_mode} -> {dest_name}: plot_area must survive paste+save+reopen"
                );
                if let Some(title) = edited_title {
                    assert_eq!(
                        reopened.title.as_ref().map(|t| t.text.as_str()),
                        Some(title),
                        "{layout_name}/{font_mode} -> {dest_name}: edited title must persist"
                    );
                }

                // Check saved XML & all 5 text elements
                let mut dest_chart_xmls = read_zip_xml_matching(&saved_bytes, chart_prefix);
                dest_chart_xmls.sort_by(|a, b| a.0.cmp(&b.0));
                let pasted_xml = &dest_chart_xmls.last().expect("pasted chart xml").1;
                match direct_fonts {
                    None => {
                        // Condition 2: NO hardcoded font written to saved file!
                        assert!(
                            !pasted_xml.contains("<a:latin") && !pasted_xml.contains("<a:ea"),
                            "{layout_name}/theme -> {dest_name}: pasted XML must not write <a:latin>/<a:ea>"
                        );
                        let (exp_l, exp_ea) = default_chart_fonts(reopened_pres.theme_fonts.as_ref(), reopened.lang_is_ja);
                        assert_all_five_text_elements(
                            &reopened,
                            exp_l.as_deref(),
                            exp_ea.as_deref(),
                            ChartFontSource::Default,
                            ChartFontSource::Default,
                            &format!("{layout_name}/theme -> {dest_name}"),
                        );
                    }
                    Some((l, ea)) => {
                        assert!(pasted_xml.contains(&format!(r#"typeface="{l}""#)), "{layout_name}/direct -> {dest_name}: keeps {l}");
                        assert!(pasted_xml.contains(&format!(r#"typeface="{ea}""#)), "{layout_name}/direct -> {dest_name}: keeps {ea}");
                        assert_all_five_text_elements(
                            &reopened,
                            Some(l),
                            Some(ea),
                            ChartFontSource::Direct,
                            ChartFontSource::Direct,
                            &format!("{layout_name}/direct -> {dest_name}"),
                        );
                    }
                }

                // Condition 2 (Theme change after paste): change destination PPTX theme font to Cambria / MS Mincho
                // and verify theme-inherited chart follows the new theme while direct-font chart stays Georgia / Meiryo!
                if dest_name == "diff-theme-pptx" {
                    let rethemed_bytes = patch_zip_xml(&saved_bytes, "ppt/theme/theme1.xml", |xml| {
                        xml.replace(
                            r#"<a:minorFont><a:latin typeface="游ゴシック""#,
                            r#"<a:minorFont><a:latin typeface="Cambria""#,
                        )
                        .replace(
                            r#"<a:font script="Jpan" typeface="游ゴシック"/>"#,
                            r#"<a:font script="Jpan" typeface="MS Mincho"/>"#,
                        )
                    });
                    let after_theme = ibis_formats::open(rethemed_bytes).expect("reopen after theme change");
                    let c_after = last_chart_shape(&after_theme.presentation);
                    match direct_fonts {
                        None => assert_all_five_text_elements(
                            chart_ref(c_after),
                            Some("Cambria"),
                            Some("MS Mincho"),
                            ChartFontSource::Default,
                            ChartFontSource::Default,
                            &format!("{layout_name}/theme -> theme-change"),
                        ),
                        Some((l, ea)) => assert_all_five_text_elements(
                            chart_ref(c_after),
                            Some(l),
                            Some(ea),
                            ChartFontSource::Direct,
                            ChartFontSource::Direct,
                            &format!("{layout_name}/direct -> theme-change"),
                        ),
                    }
                }
            }
        }
    }
}

/// Path 2: Duplicate chart in the same file (XLSX, PPTX, DOCX) across all 5 `plot_area` modes.
#[test]
fn duplicate_chart_in_same_file_preserves_font_and_manual_layout() {
    let root = repo_root();
    let (xlsx_bytes, xlsx_part) = build_source_xlsx_with_all_five("<c:layout/>", None);
    let cases = [
        ("xlsx", xlsx_bytes, xlsx_part),
        (
            "pptx",
            std::fs::read(root.join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).unwrap(),
            "ppt/charts/chart1.xml".to_string(),
        ),
        (
            "docx",
            std::fs::read(root.join("test/editing/docx-chart.docx")).unwrap(),
            "word/charts/chart1.xml".to_string(),
        ),
    ];

    for (tag, base_bytes, chart_part) in cases {
        for &(layout_name, layout_xml, expected_layout) in PLOT_LAYOUT_MATRIX {
            let bytes = patch_zip_xml(&base_bytes, &chart_part, |xml| replace_plot_area_layout(xml, layout_xml));
            let opened = ibis_formats::open(bytes).expect("open");
            let before_count = all_charts(&opened.presentation).len();
            let orig = last_chart_shape(&opened.presentation).clone();
            let orig_chart = chart_ref(&orig);
            assert_eq!(orig_chart.plot_area, expected_layout, "{tag}/{layout_name}: parsed plot_area");
            let orig_fonts = chart_fonts(orig_chart);

            let mut edited = opened.presentation.clone();
            if let Some(flow) = edited.flow.as_deref() {
                let copy_id = ibis_doc_model::ShapeId(flow.new_shape_id());
                let para = first_para_id(flow);
                let mut dup = orig.clone();
                dup.id = copy_id;
                dup.floating = None;
                opened.source.note_chart_copy(orig.id, copy_id);
                edited
                    .apply(Command::Flow(FlowCommand::InsertChart {
                        at: FlowPos { para, offset: 0 },
                        shape: Box::new(dup),
                    }))
                    .unwrap();
            } else {
                let slide = edited.slides[0].id;
                let copy_id = edited.new_shape_id();
                let mut dup = orig.clone();
                dup.id = copy_id;
                opened.source.note_chart_copy(orig.id, copy_id);
                let idx = edited.slides[0].shapes.len();
                edited
                    .apply(Command::InsertShape { slide, shapes: vec![(idx, dup)] })
                    .unwrap();
            }
            let saved = opened.source.save(&edited, SaveOptions::default()).expect("save duplicate");
            let reopened = ibis_formats::open(saved).expect("reopen duplicate");
            let charts = all_charts(&reopened.presentation);
            assert_eq!(charts.len(), before_count + 1, "{tag}/{layout_name}: chart count after duplicate");
            let dup_chart = charts.last().copied().unwrap();
            assert_eq!(dup_chart.plot_area, expected_layout, "{tag}/{layout_name}: duplicate plot_area");
            assert_eq!(chart_fonts(dup_chart), orig_fonts, "{tag}/{layout_name}: duplicate fonts");
        }
    }
}

/// Path 3: Duplicate sheet in XLSX (`CopySheet` + copying chart onto duplicated sheet) & paste slide in PPTX.
#[test]
fn duplicate_sheet_and_paste_slide_preserve_font_and_manual_layout() {
    let root = repo_root();
    // (a) XLSX CopySheet with manual-layout chart + chart copy on duplicated sheet
    for &(layout_name, layout_xml, expected_layout) in PLOT_LAYOUT_MATRIX {
        let (src_bytes, _) = build_source_xlsx_with_all_five(layout_xml, None);
        let opened = ibis_formats::open(src_bytes).expect("open xlsx");
        let before_count = all_charts(&opened.presentation).len();
        let orig = last_chart_shape(&opened.presentation).clone();
        let orig_fonts = chart_fonts(chart_ref(&orig));
        let mut edited = opened.presentation.clone();
        let src_slide = edited.slides[0].id;
        let new_slide = edited.new_slide_id();
        let new_sheet_shape = edited.new_shape_id();
        edited
            .apply(Command::Sheet(SheetCommand::CopySheet {
                sheet: src_slide,
                name: "コピー".into(),
                new_slide,
                shape: new_sheet_shape,
            }))
            .expect("CopySheet");
        let copy_id = edited.new_shape_id();
        let mut dup = orig.clone();
        dup.id = copy_id;
        opened.source.note_chart_copy(orig.id, copy_id);
        let idx = edited.slide(new_slide).unwrap().shapes.len();
        edited
            .apply(Command::InsertShape { slide: new_slide, shapes: vec![(idx, dup)] })
            .expect("insert chart copy on duplicated sheet");

        let saved = opened.source.save(&edited, SaveOptions::default()).expect("save copied sheet");
        let reopened = ibis_formats::open(saved).expect("reopen copied sheet");
        let charts = all_charts(&reopened.presentation);
        assert_eq!(charts.len(), before_count + 1, "xlsx CopySheet/{layout_name}: chart count");
        let copied_chart = charts.last().copied().unwrap();
        assert_eq!(copied_chart.plot_area, expected_layout, "xlsx CopySheet/{layout_name}: plot_area");
        assert_eq!(chart_fonts(copied_chart), orig_fonts, "xlsx CopySheet/{layout_name}: fonts");
    }

    // (b) PPTX paste_slide (keep_source=false follows dest theme; keep_source=true keeps source theme)
    let pptx_base = std::fs::read(root.join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).unwrap();
    let dest_pptx = std::fs::read(root.join("test/editing/k0066-emoji.pptx")).unwrap();
    for &(layout_name, layout_xml, expected_layout) in PLOT_LAYOUT_MATRIX {
        let src_bytes = patch_zip_xml(&pptx_base, "ppt/charts/chart1.xml", |xml| replace_plot_area_layout(xml, layout_xml));
        let src = ibis_formats::open(src_bytes.clone()).unwrap();
        let orig_chart = chart_ref(first_chart_shape(&src.presentation));
        let orig_fonts = chart_fonts(orig_chart);
        let slide_part = src.source.slide_parts(&src.presentation)[0].clone().unwrap();

        let dest = ibis_formats::open(dest_pptx.clone()).unwrap();
        let mut edited = dest.presentation.clone();
        let new_slide_id = edited.new_slide_id();
        let layout_id = edited.layouts[0].id;
        let foreign_slide = ibis_formats::ForeignSlide {
            data: Arc::from(src_bytes),
            part: slide_part,
            keep_source: true,
        };
        let snapshot = edited.clone();
        let (slide, media, layouts) = dest
            .source
            .paste_slide(&snapshot, snapshot.slides.len(), new_slide_id, layout_id, foreign_slide, || edited.new_shape_id())
            .expect("paste_slide");
        edited.media.extend(media);
        edited.layouts.extend(layouts);
        edited.slides.push(slide);
        let saved = dest.source.save(&edited, SaveOptions::default()).expect("save paste_slide");
        let reopened = ibis_formats::open(saved).expect("reopen paste_slide");
        let pasted_chart = all_charts(&reopened.presentation).last().copied().expect("pasted chart");
        assert_eq!(pasted_chart.plot_area, expected_layout, "pptx paste_slide/{layout_name}: plot_area");
        assert_eq!(chart_fonts(pasted_chart), orig_fonts, "pptx paste_slide/{layout_name}: fonts");
    }
}

/// Path 5: Newly inserted charts (including blank/empty column & empty pie charts from K0236)
/// use the single decision source (`default_chart_fonts`), match `foreign_chart` with 0 diff,
/// write NO hardcoded `<a:latin>`/`<a:ea>`, and paste cleanly into XLSX/PPTX/DOCX.
#[test]
fn newly_inserted_and_empty_charts_match_foreign_chart_and_paste_cleanly() {
    let root = repo_root();
    let dest_pptx = std::fs::read(root.join("test/editing/k0066-emoji.pptx")).unwrap();
    let dest_docx = std::fs::read(root.join("test/editing/autospace-letters.docx")).unwrap();
    let dest_xlsx = std::fs::read(root.join("test/editing/dup-row-control.xlsx")).unwrap();

    // (a) XLSX: newly inserted Scatter (data), empty ClusteredColumn, and empty Pie (0 axes, 0 legend)
    for (label, kind, empty) in [
        ("xlsx-scatter-with-data", NewChartKind::Scatter, false),
        ("xlsx-empty-column", NewChartKind::ClusteredColumn, true),
        ("xlsx-empty-pie", NewChartKind::Pie, true),
    ] {
        let book = ibis_formats::open(std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).unwrap()).unwrap();
        let slide = book.presentation.slides[0].id;
        let mut edited = book.presentation.clone();
        let id = edited.new_shape_id();
        let frame = EmuRect::new(0, 0, 4_572_000, 2_743_200);
        let refs = if empty {
            Vec::new()
        } else {
            ibis_formats::scatter_refs_for_range(
                &edited,
                "売上",
                ibis_doc_model::CellRange { first_row: 2, first_column: 1, last_row: 7, last_column: 2 },
                true,
            )
            .unwrap_or_default()
        };
        let mut shape = book.source.new_sheet_chart(&edited, slide, id, frame, kind, refs).unwrap();
        if let ShapeKind::Chart(chart) = &mut shape.kind {
            let style = chart.default_text_style(1400, edited.theme_fonts.as_ref());
            chart.title = Some(ChartTitle { text: "グラフ タイトル".to_string(), style, at: None });
            chart.apply_default_series_colors(&edited.theme_colors, None);
        }
        let idx = edited.slides[0].shapes.len();
        edited.apply(Command::InsertShape { slide, shapes: vec![(idx, shape.clone())] }).unwrap();

        let foreign = book.source.foreign_chart(&edited, id).expect("foreign_chart");
        assert_eq!(foreign.chart, *chart_ref(&shape), "{label}: foreign.chart must equal in-memory chart");

        for (dest_name, dest_bytes, prefix) in [
            ("xlsx", &dest_xlsx, "xl/charts/chart"),
            ("pptx", &dest_pptx, "ppt/charts/chart"),
            ("docx", &dest_docx, "word/charts/chart"),
        ] {
            let (saved, reopened_pres, reopened) =
                paste_foreign_and_reopen(dest_bytes.clone(), &shape, foreign.clone(), None);
            let (exp_l, exp_ea) = default_chart_fonts(reopened_pres.theme_fonts.as_ref(), reopened.lang_is_ja);
            assert_eq!(
                chart_fonts(&reopened),
                (exp_l.as_deref(), exp_ea.as_deref()),
                "{label} -> {dest_name}: follows destination theme font"
            );
            assert_eq!(reopened.plot_area, None, "{label} -> {dest_name}: plot_area stays None");
            let pasted_xml = read_zip_xml_matching(&saved, prefix).pop().unwrap().1;
            assert!(
                !pasted_xml.contains("<a:latin") && !pasted_xml.contains("<a:ea"),
                "{label} -> {dest_name}: no hardcoded font in saved XML"
            );
        }
    }

    // (b) PPTX new_chart + added title & DOCX new_doc_chart + added title (no hardcoded font written)
    {
        let ppt = ibis_formats::open(std::fs::read(root.join("test/editing/k0066-emoji.pptx")).unwrap()).unwrap();
        let mut edited = ppt.presentation.clone();
        let slide = edited.slides[0].id;
        let id = edited.new_shape_id();
        let mut shape = ppt.source.new_chart(&edited, slide, id, EmuRect::new(0, 0, 5_000_000, 3_000_000)).unwrap();
        if let ShapeKind::Chart(c) = &mut shape.kind {
            let style = c.default_text_style(1400, edited.theme_fonts.as_ref());
            c.title = Some(ChartTitle { text: "新規スライドグラフ".into(), style, at: None });
        }
        let (want_l, want_ea) = {
            let (l, e) = chart_fonts(chart_ref(&shape));
            (l.map(str::to_string), e.map(str::to_string))
        };
        let idx = edited.slides[0].shapes.len();
        edited.apply(Command::InsertShape { slide, shapes: vec![(idx, shape)] }).unwrap();
        let saved = ppt.source.save(&edited, SaveOptions::default()).expect("save new pptx chart");
        let xml = read_zip_xml_matching(&saved, "ppt/charts/chart").pop().unwrap().1;
        assert!(!xml.contains("<a:latin") && !xml.contains("<a:ea"), "new pptx chart writes no hardcoded font");
        let reopened = ibis_formats::open(saved).unwrap();
        let c = all_charts(&reopened.presentation).last().copied().unwrap();
        assert_eq!(c.title.as_ref().map(|t| t.text.as_str()), Some("新規スライドグラフ"));
        assert_eq!(
            c.title.as_ref().map(|t| (t.style.font.as_deref(), t.style.east_asian_font.as_deref(), t.style.font_source)),
            Some((want_l.as_deref(), want_ea.as_deref(), ChartFontSource::Default))
        );
    }
    {
        let docx = ibis_formats::open(std::fs::read(root.join("test/editing/autospace-letters.docx")).unwrap()).unwrap();
        let mut edited = docx.presentation.clone();
        let flow = edited.flow.as_ref().unwrap();
        let id = ibis_doc_model::ShapeId(flow.new_shape_id());
        let para = first_para_id(flow);
        let mut shape = docx
            .source
            .new_doc_chart(&edited, FlowPos { para, offset: 0 }, id, EmuSize::new(5_000_000, 3_000_000), NewChartKind::ClusteredColumn)
            .unwrap();
        if let ShapeKind::Chart(c) = &mut shape.kind {
            let style = c.default_text_style(1400, edited.theme_fonts.as_ref());
            c.title = Some(ChartTitle { text: "新規文書グラフ".into(), style, at: None });
        }
        let (want_l, want_ea) = {
            let (l, e) = chart_fonts(chart_ref(&shape));
            (l.map(str::to_string), e.map(str::to_string))
        };
        edited
            .apply(Command::Flow(FlowCommand::InsertChart {
                at: FlowPos { para, offset: 0 },
                shape: Box::new(shape),
            }))
            .unwrap();
        let saved = docx.source.save(&edited, SaveOptions::default()).expect("save new docx chart");
        let xml = read_zip_xml_matching(&saved, "word/charts/chart").pop().unwrap().1;
        assert!(!xml.contains("<a:latin") && !xml.contains("<a:ea"), "new docx chart writes no hardcoded font");
        let reopened = ibis_formats::open(saved).unwrap();
        let c = all_charts(&reopened.presentation).last().copied().unwrap();
        assert_eq!(c.title.as_ref().map(|t| t.text.as_str()), Some("新規文書グラフ"));
        assert_eq!(
            c.title.as_ref().map(|t| (t.style.font.as_deref(), t.style.east_asian_font.as_deref(), t.style.font_source)),
            Some((want_l.as_deref(), want_ea.as_deref(), ChartFontSource::Default))
        );
    }
}

/// Path 6: Change chart type (Bar -> Line) in XLSX, PPTX, and DOCX across all 5 `plot_area` modes.
#[test]
fn change_chart_type_preserves_font_and_manual_layout() {
    let root = repo_root();
    let (xlsx_bytes, xlsx_part) = build_source_xlsx_with_all_five("<c:layout/>", None);
    let cases = [
        ("xlsx", xlsx_bytes, xlsx_part),
        (
            "pptx",
            std::fs::read(root.join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).unwrap(),
            "ppt/charts/chart1.xml".to_string(),
        ),
        (
            "docx",
            std::fs::read(root.join("test/editing/docx-chart.docx")).unwrap(),
            "word/charts/chart1.xml".to_string(),
        ),
    ];

    for (tag, base_bytes, chart_part) in cases {
        for &(layout_name, layout_xml, expected_layout) in PLOT_LAYOUT_MATRIX {
            let bytes = patch_zip_xml(&base_bytes, &chart_part, |xml| replace_plot_area_layout(xml, layout_xml));
            let opened = ibis_formats::open(bytes).expect("open");
            let orig = last_chart_shape(&opened.presentation).clone();
            let orig_chart = chart_ref(&orig);
            let orig_fonts = chart_fonts(orig_chart);
            assert_eq!(orig_chart.plot_area, expected_layout, "{tag}/{layout_name}: initial plot_area");

            let mut edited = opened.presentation.clone();
            let mut retyped = orig_chart.clone();
            retyped.groups[0].kind = ChartType::Line;
            if let Some(flow) = edited.flow.as_deref() {
                let pos = flow
                    .body
                    .iter()
                    .find_map(|b| match b {
                        Block::Paragraph(p) => p.runs.iter().enumerate().find_map(|(ri, r)| match &r.kind {
                            FlowRunKind::Shape(s) if s.id == orig.id => Some(FlowPos { para: p.id, offset: ri }),
                            _ => None,
                        }),
                        _ => None,
                    })
                    .expect("chart pos in docx");
                edited
                    .apply(Command::Flow(FlowCommand::SetChart { at: pos, chart: Box::new(retyped) }))
                    .unwrap();
            } else {
                let slide = edited.slides[0].id;
                edited
                    .apply(Command::SetShapeKind {
                        slide,
                        shape: orig.id,
                        kind: Box::new(ShapeKind::Chart(Box::new(retyped))),
                    })
                    .unwrap();
            }

            let saved = opened.source.save(&edited, SaveOptions::default()).expect("save retyped chart");
            let reopened = ibis_formats::open(saved).expect("reopen retyped chart");
            let after = last_chart_shape(&reopened.presentation);
            let after_chart = chart_ref(after);
            assert_eq!(after_chart.groups[0].kind, ChartType::Line, "{tag}/{layout_name}: kind changed to Line");
            assert_eq!(after_chart.plot_area, expected_layout, "{tag}/{layout_name}: plot_area preserved after retype");
            assert_eq!(chart_fonts(after_chart), orig_fonts, "{tag}/{layout_name}: fonts preserved after retype");
        }
    }
}

/// Guard: `save/pptx_chart.rs` must still refuse unsupported chart modifications (refuse was NOT loosened).
#[test]
fn pptx_chart_refuse_guard_stays_strict() {
    let root = repo_root();
    let ppt = ibis_formats::open(std::fs::read(root.join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).unwrap()).unwrap();
    let orig = first_chart_shape(&ppt.presentation).clone();
    let mut modified = chart_ref(&orig).clone();
    if let Some(t) = modified.title.as_mut() {
        t.style.font = Some("NonexistentTestFont".to_string());
        t.style.font_source = ChartFontSource::Direct;
    } else {
        modified.plot_area = Some(ManualPlotLayout {
            target: LayoutTarget::Outer,
            x_mode: LayoutMode::Edge,
            y_mode: LayoutMode::Edge,
            w_mode: LayoutMode::Factor,
            h_mode: LayoutMode::Factor,
            x: Some(10_000),
            y: Some(10_000),
            w: Some(50_000),
            h: Some(50_000),
        });
    }
    let mut edited = ppt.presentation.clone();
    let slide = edited.slides[0].id;
    edited
        .apply(Command::SetShapeKind {
            slide,
            shape: orig.id,
            kind: Box::new(ShapeKind::Chart(Box::new(modified))),
        })
        .unwrap();
    let err = ppt.source.save(&edited, SaveOptions::default()).expect_err("must still refuse unsupported PPTX chart edit");
    assert!(err.to_string().contains("まだ保存できません"), "unexpected error: {err}");
}

/// Review regression: `Command::SetTheme` updates theme-inherited chart fonts inside DOCX flow documents
/// and leaves untouched existing XLSX charts' XML free of spurious `<a:latin>`/`<a:ea>` overrides.
#[test]
fn set_theme_updates_docx_flow_charts_and_keeps_existing_xlsx_chart_xml_clean() {
    let root = repo_root();

    // 1. DOCX flow chart: theme-inherited chart follows SetTheme in memory, saves cleanly, and reopens with new theme font.
    let docx_bytes = std::fs::read(root.join("test/editing/autospace-letters.docx")).unwrap();
    let docx = ibis_formats::open(docx_bytes).unwrap();
    let mut edited = docx.presentation.clone();
    let flow = edited.flow.as_ref().unwrap();
    let id = ibis_doc_model::ShapeId(flow.new_shape_id());
    let para = first_para_id(flow);
    let mut shape = docx
        .source
        .new_doc_chart(&edited, FlowPos { para, offset: 0 }, id, EmuSize::new(5_000_000, 3_000_000), NewChartKind::ClusteredColumn)
        .unwrap();
    if let ShapeKind::Chart(c) = &mut shape.kind {
        let style = c.default_text_style(1400, edited.effective_theme_fonts());
        c.title = Some(ChartTitle { text: "文書テーマ追従".into(), style, at: None });
    }
    edited
        .apply(Command::Flow(FlowCommand::InsertChart {
            at: FlowPos { para, offset: 0 },
            shape: Box::new(shape),
        }))
        .unwrap();
    let with_chart = docx.source.save(&edited, SaveOptions::default()).unwrap();
    let opened = ibis_formats::open(with_chart).unwrap();
    let mut themed = opened.presentation.clone();
    let new_fonts = ibis_doc_model::text::ThemeFonts {
        major: ibis_doc_model::text::FontSet { latin: Some("Trebuchet MS".into()), east_asian: Some("BIZ UDPGothic".into()), complex: None },
        minor: ibis_doc_model::text::FontSet { latin: Some("Trebuchet MS".into()), east_asian: Some("BIZ UDPGothic".into()), complex: None },
    };
    themed
        .apply(Command::SetTheme { colors: themed.theme_colors.clone(), fonts: Some(new_fonts) })
        .unwrap();
    let mem_chart = chart_ref(last_chart_shape(&themed));
    assert_eq!(mem_chart.axes[0].text.font.as_deref(), Some("Trebuchet MS"), "DOCX chart axis font updated in memory");
    assert_eq!(mem_chart.title.as_ref().unwrap().style.font.as_deref(), Some("Trebuchet MS"), "DOCX chart title font updated in memory");
    let saved_docx = opened.source.save(&themed, SaveOptions::default()).expect("save rethemed docx");
    let chart_xml = read_zip_xml_matching(&saved_docx, "word/charts/chart").pop().unwrap().1;
    assert!(!chart_xml.contains("<a:latin") && !chart_xml.contains("<a:ea"), "DOCX chart XML stays theme-inherited after SetTheme");
    let reopened = ibis_formats::open(saved_docx).unwrap();
    let after = chart_ref(last_chart_shape(&reopened.presentation));
    assert_eq!(after.axes[0].text.font.as_deref(), Some("Trebuchet MS"), "DOCX chart follows new theme after reopen");
    assert_eq!(after.title.as_ref().unwrap().style.font.as_deref(), Some("Trebuchet MS"));

    // 2. Existing XLSX chart: changing theme fonts only must NOT rewrite untouched chart XML with hardcoded `<a:latin>`.
    let xlsx_bytes = std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).unwrap();
    let orig_xml = read_zip_xml_matching(&xlsx_bytes, "xl/charts/chart")[0].1.clone();
    let xlsx = ibis_formats::open(xlsx_bytes).unwrap();
    let mut edited_wb = xlsx.presentation.clone();
    let wb_colors = edited_wb.workbook.as_ref().map(|w| w.theme_colors.clone()).unwrap_or_default();
    let new_wb_fonts = ibis_doc_model::text::ThemeFonts {
        major: ibis_doc_model::text::FontSet { latin: Some("Trebuchet MS".into()), east_asian: Some("BIZ UDPGothic".into()), complex: None },
        minor: ibis_doc_model::text::FontSet { latin: Some("Trebuchet MS".into()), east_asian: Some("BIZ UDPGothic".into()), complex: None },
    };
    edited_wb
        .apply(Command::SetTheme { colors: wb_colors, fonts: Some(new_wb_fonts) })
        .unwrap();
    let saved_xlsx = xlsx.source.save(&edited_wb, SaveOptions::default()).expect("save rethemed xlsx");
    let after_xml = read_zip_xml_matching(&saved_xlsx, "xl/charts/chart")[0].1.clone();
    assert_eq!(after_xml, orig_xml, "untouched existing XLSX chart XML must not be rewritten by SetTheme alone");
    let reopened_xlsx = ibis_formats::open(saved_xlsx).unwrap();
    let after_wb_chart = chart_ref(first_chart_shape(&reopened_xlsx.presentation));
    assert_eq!(after_wb_chart.axes[0].text.font.as_deref(), Some("Trebuchet MS"));
}
