// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0160 real-window scenarios (tasks/doc/test-design/K0160-youtube-mcp-6items.md):
//! - T02 (+ T03 screen): inserting Pie / Pie3D / Doughnut / PieOfPie / BarOfPie via sheet UI writes
//!   `<c:varyColors val="1"/>` with NO series `<c:spPr><a:solidFill>`.
//! - T07: 3-page docx with dynamic header/footer `PAGE` & `NUMPAGES` evaluates to 1, 2, 3 (`1 / 3`..`3 / 3`).
//! - T11 & T12: `lines_per_page` grid layout fits exactly N lines on page 1 and puts line N+1 on page 2
//!   across A4 portrait/landscape, B5 portrait, Letter portrait, and vertical (`tbRl`) writing.
//! - T19: 0-slide `.pptx` (empty `<p:sldIdLst/>` and omitted `<p:sldIdLst>`) opens without panic,
//!   handles zoom & F5 safely, and adds/edits/saves/reopens a 1st slide.

use ibis_doc_model::flow::{CellDirection, DocGridType, FlowRunKind};
use ibis_doc_model::flow_command::{FlowCommand, FlowPos};
use ibis_doc_model::{Command, EmuSize, ShapeKind};
use ibis_formats::ibis_ooxml::Package;
use ibis_formats::{Kind, NewChartKind};

use crate::docx::ext::*;
use crate::docx::flow_layout::{Item, pages as doc_pages};
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0160_t02_xlsx_ui_pie_doughnut_no_series_solid_fill", t02_xlsx_ui_pie_doughnut_no_series_solid_fill),
        ("shell::k0160_t07_docx_dynamic_header_footer_page_numbers", t07_docx_dynamic_header_footer_page_numbers),
        ("shell::k0160_t11_t12_docx_lines_per_page_exact_fit", t11_t12_docx_lines_per_page_exact_fit),
        ("shell::k0160_t19_zero_slide_pptx_gui_open_add_save", t19_zero_slide_pptx_gui_open_add_save),
    ]
}

fn read_zip_text(path: &std::path::Path, part: &str) -> String {
    let bytes = std::fs::read(path).unwrap();
    let pkg = Package::open(bytes).unwrap();
    String::from_utf8(pkg.read(part).unwrap().to_vec()).unwrap()
}

fn make_zero_slide_pptx(omit_sld_id_lst: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Presentation).unwrap();
    let mut pkg = Package::open(blank).unwrap();
    let pres_xml = pkg.xml_mut("ppt/presentation.xml").unwrap();
    let root = pres_xml.root_element().unwrap();
    if let Some(list) = pres_xml.child(root, "sldIdLst") {
        if omit_sld_id_lst {
            pres_xml.detach(list);
        } else {
            let children: Vec<_> = pres_xml.children_named(list, "sldId").collect();
            for c in children {
                pres_xml.detach(c);
            }
        }
    }
    let rels_xml = pkg.xml_mut("ppt/_rels/presentation.xml.rels").unwrap();
    let rroot = rels_xml.root_element().unwrap();
    let slide_rels: Vec<_> = rels_xml
        .elements(rroot)
        .filter(|&e| rels_xml.attr(e, "Type").is_some_and(|t| t.ends_with("/slide")))
        .collect();
    for r in slide_rels {
        rels_xml.detach(r);
    }
    pkg.remove("ppt/slides/slide1.xml");
    pkg.remove("ppt/slides/_rels/slide1.xml.rels");
    let ct_xml = pkg.xml_mut("[Content_Types].xml").unwrap();
    let ct_root = ct_xml.root_element().unwrap();
    let overrides: Vec<_> = ct_xml
        .elements(ct_root)
        .filter(|&e| ct_xml.attr(e, "PartName").is_some_and(|p| p.contains("/slides/slide")))
        .collect();
    for o in overrides {
        ct_xml.detach(o);
    }
    pkg.save(Default::default()).unwrap()
}

/// T02 (+ T03 UI): Insert Pie / Pie3D / Doughnut / PieOfPie / BarOfPie from the sheet UI, save, and verify
/// `<c:varyColors val="1"/>` is kept with NO series `<a:solidFill>`. Also verify ClusteredColumn keeps series fills.
fn t02_xlsx_ui_pie_doughnut_no_series_solid_fill() {
    let kinds = [
        ("pie", NewChartKind::Pie),
        ("pie3d", NewChartKind::Pie3D),
        ("doughnut", NewChartKind::Doughnut),
        ("pie_of_pie", NewChartKind::PieOfPie),
        ("bar_of_pie", NewChartKind::BarOfPie),
    ];
    for (label, kind) in kinds {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(move |e, w, cx| {
            e.insert_sheet_chart(kind, w, cx);
        });
        s.settle();
        let out = s.save_as(&format!("k0160_t02_{label}.xlsx"));
        let xml = read_zip_text(&out, "xl/charts/chart2.xml");
        assert!(xml.contains("<c:varyColors val=\"1\""), "{label}: varyColors=1 expected in {xml}");
        let ser_start = xml.find("<c:ser>").expect("c:ser present");
        let ser_end = xml[ser_start..].find("</c:ser>").expect("c:ser closed") + ser_start;
        let ser_xml = &xml[ser_start..ser_end];
        assert!(!ser_xml.contains("<a:solidFill"), "{label}: <c:ser> must NOT contain series solidFill: {ser_xml}");
    }

    // T03 screen: ClusteredColumn keeps series accent fills.
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();
    let out = s.save_as("k0160_t03_column.xlsx");
    let opened = ibis_formats::open(std::fs::read(&out).unwrap()).unwrap();
    let chart = opened.presentation.slides[0]
        .shapes
        .iter()
        .rev()
        .find_map(|sh| if let ShapeKind::Chart(c) = &sh.kind { Some(c) } else { None })
        .expect("inserted column chart");
    assert!(
        chart.groups.iter().flat_map(|g| &g.series).any(|ser| !matches!(ser.fill, ibis_doc_model::Fill::None)),
        "column chart series must keep theme accent fills"
    );
}

/// T07: 3-page document with dynamic header ("HDR-P" + PAGE) and footer ("Page " + PAGE + " / " + NUMPAGES).
fn t07_docx_dynamic_header_footer_page_numbers() {
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();

    // Build 3 pages via page breaks and set dynamic header & footer fields.
    s.update(|e, _, cx| {
        let flow = e.flow().unwrap().clone();
        let p0 = match &flow.body[0] {
            ibis_doc_model::flow::Block::Paragraph(p) => p.id,
            _ => unreachable!(),
        };
        let hdr = flow.new_id();
        let ftr = hdr + 1;
        let cmds = vec![
            FlowCommand::InsertText { at: FlowPos::new(p0, 0), text: "Body 1".into(), format: None },
            FlowCommand::InsertField { at: FlowPos::new(p0, 6), kind: FlowRunKind::PageBreak },
            FlowCommand::InsertText { at: FlowPos::new(p0, 7), text: "Body 2".into(), format: None },
            FlowCommand::InsertField { at: FlowPos::new(p0, 13), kind: FlowRunKind::PageBreak },
            FlowCommand::InsertText { at: FlowPos::new(p0, 14), text: "Body 3".into(), format: None },
            FlowCommand::AddHeader { footer: false },
            FlowCommand::InsertText { at: FlowPos::new(hdr, 0), text: "HDR-P".into(), format: None },
            FlowCommand::InsertPageNumber { at: FlowPos::new(hdr, 5) },
            FlowCommand::AddHeader { footer: true },
            FlowCommand::InsertText { at: FlowPos::new(ftr, 0), text: "Page ".into(), format: None },
            FlowCommand::InsertPageNumber { at: FlowPos::new(ftr, 5) },
            FlowCommand::InsertText { at: FlowPos::new(ftr, 6), text: " / ".into(), format: None },
            FlowCommand::InsertField {
                at: FlowPos::new(ftr, 9),
                kind: FlowRunKind::Field { instruction: "NUMPAGES".into(), shown: "1".into() },
            },
        ];
        e.run_flow(cmds, cx);
    });
    s.settle();

    // Save and reload to also verify .docx persistence.
    let saved = s.save_as("k0160_t07_3pages.docx");
    drop(s);
    let mut s2 = Scenario::open(saved.to_str().unwrap());
    s2.size(1200., 900.);
    s2.settle();

    let page_texts: Vec<String> = s2.with(|e, _| {
        let layout = doc_pages(e.flow().unwrap(), &e.resources);
        layout
            .pages
            .iter()
            .map(|p| {
                p.items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Text { text, .. } => Some(text.as_ref()),
                        _ => None,
                    })
                    .collect::<String>()
            })
            .collect()
    });
    assert_eq!(page_texts.len(), 3, "must lay out 3 pages: {page_texts:?}");
    for (i, text) in page_texts.iter().enumerate() {
        let n = i + 1;
        assert!(text.contains(&format!("HDR-P{n}")), "page {n} missing HDR-P{n}: {text:?}");
        assert!(text.contains(&format!("Page {n} / 3")), "page {n} missing Page {n} / 3: {text:?}");
    }
}

/// T11 & T12: `PageSetup::line_pitch_for_lines(N)` puts exactly N single-line paragraphs on page 1
/// and sends paragraph N+1 to page 2 across A4 portrait/landscape, B5, Letter, and vertical writing.
fn t11_t12_docx_lines_per_page_exact_fit() {
    const MM: i64 = 36_000;
    const PT: i64 = 12_700;
    let a4_p = EmuSize::new(210 * MM, 297 * MM);
    let a4_l = EmuSize::new(297 * MM, 210 * MM);
    let b5_p = EmuSize::new(182 * MM, 257 * MM);
    let letter_p = EmuSize::new(612 * PT, 792 * PT);

    let cases: [(&str, EmuSize, i64, CellDirection, u32); 9] = [
        ("A4_port_20", a4_p, 20 * MM, CellDirection::LrTb, 20),
        ("A4_port_30", a4_p, 20 * MM, CellDirection::LrTb, 30),
        ("A4_port_40", a4_p, 20 * MM, CellDirection::LrTb, 40),
        ("A4_land_15", a4_l, 20 * MM, CellDirection::LrTb, 15),
        ("A4_land_20", a4_l, 20 * MM, CellDirection::LrTb, 20),
        ("A4_land_25", a4_l, 20 * MM, CellDirection::LrTb, 25),
        ("B5_port_36", b5_p, 15 * MM, CellDirection::LrTb, 36),
        ("Letter_port_20", letter_p, 72 * PT, CellDirection::LrTb, 20),
        ("A4_land_vert_20", a4_l, 20 * MM, CellDirection::TbRl, 20),
    ];

    for (label, size, margin, direction, lines) in cases {
        let mut s = Scenario::start_view();
        s.size(1200., 900.);
        s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
        s.settle();

        s.update(move |e, _, cx| {
            let flow = e.flow().unwrap().clone();
            let mut page = flow.page;
            page.size = size;
            page.top = margin;
            page.bottom = margin;
            page.left = margin;
            page.right = margin;
            page.direction = direction;
            page.doc_grid_type = DocGridType::Lines;
            page.line_pitch = Some(page.line_pitch_for_lines(lines).expect("valid line pitch"));

            let p0 = match &flow.body[0] {
                ibis_doc_model::flow::Block::Paragraph(p) => p.id,
                _ => unreachable!(),
            };
            let body: String = (1..=lines).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
            e.run_flow(
                vec![
                    FlowCommand::SetPage { page },
                    FlowCommand::InsertText { at: FlowPos::new(p0, 0), text: body, format: None },
                ],
                cx,
            );
        });
        s.settle();

        let count_n = s.with(|e, _| doc_pages(e.flow().unwrap(), &e.resources).pages.len());
        assert_eq!(count_n, 1, "{label}: {lines} lines must fit on 1 page, got {count_n}");

        // Add (N+1)-th line -> must move to page 2.
        s.update(|e, _, cx| {
            let flow = e.flow().unwrap().clone();
            let (last_id, last_len) = match flow.body.last().unwrap() {
                ibis_doc_model::flow::Block::Paragraph(p) => (p.id, p.len()),
                _ => unreachable!(),
            };
            e.run_flow(
                vec![FlowCommand::InsertText {
                    at: FlowPos::new(last_id, last_len),
                    text: "\nOverflow line".into(),
                    format: None,
                }],
                cx,
            );
        });
        s.settle();

        let count_n1 = s.with(|e, _| doc_pages(e.flow().unwrap(), &e.resources).pages.len());
        assert_eq!(count_n1, 2, "{label}: {} lines must spill onto page 2, got {count_n1}", lines + 1);
    }
}

/// T19: 0-slide `.pptx` opens in the presentation screen without panic, handles zoom and F5 safely,
/// and supports "New Slide" -> text edit -> save -> reopen.
fn t19_zero_slide_pptx_gui_open_add_save() {
    let tmp_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-files/k0160_t19");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    for (label, omit) in [("empty_lst", false), ("no_lst", true)] {
        let path = tmp_dir.join(format!("zero_{label}.pptx"));
        std::fs::write(&path, make_zero_slide_pptx(omit)).unwrap();

        let mut s = Scenario::open(path.to_str().unwrap());
        s.size(1200., 800.);
        s.settle();
        assert_eq!(s.with(|e, _| e.presentation().slides.len()), 0, "{label}: opened with 0 slides");
        assert!(!s.with(|e, _| e.presentation().layouts.is_empty()), "{label}: layouts loaded");

        // Zoom & F5 slideshow start must be safe no-ops without panic.
        s.update(|e, w, cx| e.set_zoom(Some(0.75), w, cx));
        s.settle();
        s.key("f5");
        s.settle();

        // Add 1st slide via GUI command -> current_slide switches to it.
        s.update(|e, w, cx| e.add_slide(w, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1, "{label}: 1st slide added");
        let slide_id = s.with(|e, _| e.presentation().slides[0].id);
        assert_eq!(s.with(|e, _| e.current_slide), slide_id, "{label}: current_slide switched to new slide");

        // Edit a shape on the new slide, save, and reopen.
        s.update(|e, _, cx| {
            let slide = e.presentation().slides[0].clone();
            let shape = ibis_doc_model::Shape::text_box(
                e.document.ids().new_shape_id(),
                ibis_doc_model::EmuRect::new(914_400, 914_400, 4_572_000, 914_400),
                format!("Added from 0-slide {label}"),
            );
            let idx = slide.shapes.len();
            e.run(vec![Command::InsertShape { slide: slide.id, shapes: vec![(idx, shape)] }], cx);
        });
        s.settle();

        let saved = s.save_as(&format!("k0160_t19_{label}_saved.pptx"));
        drop(s);
        let mut s2 = Scenario::open(saved.to_str().unwrap());
        s2.size(1200., 800.);
        s2.settle();
        assert_eq!(s2.with(|e, _| e.presentation().slides.len()), 1);
        let texts: Vec<String> = s2.with(|e, _| {
            e.presentation().slides[0]
                .shapes
                .iter()
                .filter_map(|sh| sh.text_body().map(|b| b.text()))
                .collect()
        });
        assert!(texts.iter().any(|t| t.contains(&format!("Added from 0-slide {label}"))), "{label}: text lost: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
