// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Path 8 (#367/#249): MCP chart insertion (`xlsx_insert_chart`, `pptx_insert_chart`, `docx_insert_chart`)
//! with title & legend writes NO hardcoded `<a:latin>`/`<a:ea>`, keeps `ChartFontSource::Default`,
//! and survives save, reopen, and cross-theme paste (following the destination theme like Office).

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, Chart, ChartFontSource, Command, FlowRunKind, Shape, ShapeKind, chart::default_chart_fonts};
use ibis_doc_service::{Limits, Service};
use ibis_formats::SaveOptions;
use serde_json::json;

fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn last_chart_shape(pres: &ibis_doc_model::Presentation) -> &Shape {
    let mut last = None;
    for slide in &pres.slides {
        for shape in &slide.shapes {
            if matches!(shape.kind, ShapeKind::Chart(_)) {
                last = Some(shape);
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
                        last = Some(s);
                    }
                }
            }
        }
    }
    last.expect("no chart found")
}

fn chart_ref(shape: &Shape) -> &Chart {
    match &shape.kind {
        ShapeKind::Chart(c) => c,
        _ => panic!("not a chart"),
    }
}

#[test]
fn mcp_insert_chart_xlsx_pptx_docx_preserves_theme_fonts_and_cross_theme_paste() {
    let dir = sandbox("chart_mcp_roundtrip", &["xlsx-sales.xlsx", "k0066-emoji.pptx", "autospace-letters.docx"]);
    let mut service = Service::new(&[dir.clone()], false, Limits::default());

    // 1. XLSX MCP insert_chart with title + legend -> save -> reopen -> cross-theme paste into PPTX
    let xlsx_id = service
        .call("app_open_document", &json!({ "path": dir.join("xlsx-sales.xlsx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let sheet = service
        .call("xlsx_list_sheets", &json!({ "document_id": xlsx_id }))
        .unwrap()["sheets"][0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    service
        .call(
            "xlsx_insert_chart",
            &json!({
                "document_id": xlsx_id,
                "sheet": sheet,
                "kind": "column",
                "data_range": "B2:C7",
                "title": "MCP 売上グラフ",
                "legend": "bottom"
            }),
        )
        .expect("xlsx_insert_chart");
    let saved_xlsx = dir.join("mcp_out.xlsx");
    service
        .call("app_save_document", &json!({ "document_id": xlsx_id, "path": saved_xlsx.to_string_lossy(), "overwrite": true }))
        .expect("save mcp xlsx");
    let opened_xlsx = ibis_formats::open(std::fs::read(&saved_xlsx).unwrap()).unwrap();
    let shape = last_chart_shape(&opened_xlsx.presentation).clone();
    let chart = chart_ref(&shape);
    assert_eq!(chart.title.as_ref().map(|t| t.text.as_str()), Some("MCP 売上グラフ"));
    let (want_l, want_ea) = default_chart_fonts(opened_xlsx.presentation.theme_fonts.as_ref(), chart.lang_is_ja);
    assert_eq!(chart.axes[0].text.font, want_l);
    assert_eq!(chart.axes[0].text.east_asian_font, want_ea);
    assert_eq!(chart.title.as_ref().unwrap().style.font, want_l);
    assert_eq!(chart.title.as_ref().unwrap().style.east_asian_font, want_ea);
    assert_eq!(chart.title.as_ref().unwrap().style.font_source, ChartFontSource::Default);
    assert_eq!(chart.legend.as_ref().unwrap().text.font, want_l);
    assert_eq!(chart.legend.as_ref().unwrap().text.east_asian_font, want_ea);
    assert_eq!(chart.legend.as_ref().unwrap().text.font_source, ChartFontSource::Default);

    // Cross-theme paste of the MCP-created XLSX chart into k0066-emoji.pptx (different theme)
    let foreign = opened_xlsx.source.foreign_chart(&opened_xlsx.presentation, shape.id).expect("foreign_chart");
    assert_eq!(foreign.chart, *chart);
    let dest = ibis_formats::open(std::fs::read(dir.join("k0066-emoji.pptx")).unwrap()).unwrap();
    let mut edited = dest.presentation.clone();
    let mut pasted = shape.clone();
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
    let saved_ppt = dest.source.save(&edited, SaveOptions::default()).expect("save pptx with mcp chart");
    let reopened_ppt = ibis_formats::open(saved_ppt).unwrap();
    let ppt_chart = chart_ref(last_chart_shape(&reopened_ppt.presentation));
    let (dest_l, dest_ea) = default_chart_fonts(reopened_ppt.presentation.theme_fonts.as_ref(), ppt_chart.lang_is_ja);
    assert_eq!(ppt_chart.axes[0].text.font, dest_l);
    assert_eq!(ppt_chart.axes[0].text.east_asian_font, dest_ea);
    assert_eq!(ppt_chart.title.as_ref().unwrap().style.font, dest_l);
    assert_eq!(ppt_chart.title.as_ref().unwrap().style.east_asian_font, dest_ea);
    assert_eq!(ppt_chart.title.as_ref().unwrap().style.font_source, ChartFontSource::Default);

    // 2. PPTX MCP insert_chart with title + legend
    let pptx_id = service
        .call("app_open_document", &json!({ "path": dir.join("k0066-emoji.pptx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    service
        .call(
            "pptx_insert_chart",
            &json!({
                "document_id": pptx_id,
                "slide": 1,
                "kind": "column",
                "title": "MCP スライドグラフ",
                "legend": "right"
            }),
        )
        .expect("pptx_insert_chart");
    let saved_pptx = dir.join("mcp_out.pptx");
    service
        .call("app_save_document", &json!({ "document_id": pptx_id, "path": saved_pptx.to_string_lossy(), "overwrite": true }))
        .expect("save mcp pptx");
    let reopened_pptx = ibis_formats::open(std::fs::read(&saved_pptx).unwrap()).unwrap();
    let c_ppt = chart_ref(last_chart_shape(&reopened_pptx.presentation));
    assert_eq!(c_ppt.title.as_ref().map(|t| t.text.as_str()), Some("MCP スライドグラフ"));
    assert_eq!(c_ppt.title.as_ref().unwrap().style.font, c_ppt.axes[0].text.font);
    assert_eq!(c_ppt.title.as_ref().unwrap().style.east_asian_font, c_ppt.axes[0].text.east_asian_font);
    assert_eq!(c_ppt.title.as_ref().unwrap().style.font_source, ChartFontSource::Default);

    // 3. DOCX MCP insert_chart with title + legend
    let docx_id = service
        .call("app_open_document", &json!({ "path": dir.join("autospace-letters.docx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    service
        .call(
            "docx_insert_chart",
            &json!({
                "document_id": docx_id,
                "at": { "paragraph": 1, "offset": 0 },
                "kind": "column",
                "title": "MCP 文書グラフ",
                "legend": "bottom"
            }),
        )
        .expect("docx_insert_chart");
    let saved_docx = dir.join("mcp_out.docx");
    service
        .call("app_save_document", &json!({ "document_id": docx_id, "path": saved_docx.to_string_lossy(), "overwrite": true }))
        .expect("save mcp docx");
    let reopened_docx = ibis_formats::open(std::fs::read(&saved_docx).unwrap()).unwrap();
    let c_doc = chart_ref(last_chart_shape(&reopened_docx.presentation));
    assert_eq!(c_doc.title.as_ref().map(|t| t.text.as_str()), Some("MCP 文書グラフ"));
    assert_eq!(c_doc.title.as_ref().unwrap().style.font, c_doc.axes[0].text.font);
    assert_eq!(c_doc.title.as_ref().unwrap().style.east_asian_font, c_doc.axes[0].text.east_asian_font);
    assert_eq!(c_doc.title.as_ref().unwrap().style.font_source, ChartFontSource::Default);
}
