// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #326 (reopened point 6): 原稿用紙 inter-line gap strips must mask
//! underlying character dividers in PDF export, Word-created file open, edit-save roundtrip,
//! arbitrary grid sizes, and multi-page documents (T04, T07, T08, T09).
//! Independent test design: `tasks/doc/test-design/issue-326-genko-line-gap.md`.

use std::sync::Arc;

use crate::export::{Format, Options, export};
use ibis_doc_model::{Block, CellDirection, EmuSize, FlowParagraph, FlowRun, FlowRunKind, FlowRunStyle, GenkoPaper, GenkoStyle, Rgb};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{DisplayCmd, PdfContainer, PdfRect, interpret};

#[derive(Clone, Debug)]
struct PdfRectItem {
    rect: PdfRect,
    fill: Option<[u8; 4]>,
    stroke: Option<[u8; 4]>,
    stroke_width: f32,
}

fn export_pdf_bytes(pres: ibis_doc_model::Presentation, name: &str, print_backgrounds: bool) -> Vec<u8> {
    let out_dir = crate::test_support::private_dir(&format!("issue326_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds,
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
    export(pres, &options).expect("export PDF");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF")
}

/// Extract per-page filled/stroked rectangle paths (deduping separate fill + stroke passes at the same bounds).
fn pdf_page_rects(pdf: &[u8]) -> Vec<Vec<PdfRectItem>> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for page_index in 0..page_list.len() {
        let scene = interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut rects: Vec<PdfRectItem> = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, stroke_width, .. } => {
                    let r = PdfRect {
                        x0: bounds.x0.min(bounds.x1),
                        y0: bounds.y0.min(bounds.y1),
                        x1: bounds.x0.max(bounds.x1),
                        y1: bounds.y0.max(bounds.y1),
                    };
                    if r.width() < 1.0 || r.height() < 1.0 {
                        continue;
                    }
                    if let Some(prev) = rects.iter_mut().rev().take(4).find(|p| {
                        (p.rect.x0 - r.x0).abs() <= 0.5
                            && (p.rect.y0 - r.y0).abs() <= 0.5
                            && (p.rect.x1 - r.x1).abs() <= 0.5
                            && (p.rect.y1 - r.y1).abs() <= 0.5
                    }) {
                        if prev.fill.is_none() {
                            prev.fill = *fill_rgba;
                        }
                        if prev.stroke.is_none() {
                            prev.stroke = *stroke_rgba;
                            prev.stroke_width = *stroke_width;
                        }
                    } else {
                        rects.push(PdfRectItem { rect: r, fill: *fill_rgba, stroke: *stroke_rgba, stroke_width: *stroke_width });
                    }
                }
                _ => {}
            }
        }
        pages.push(rects);
    }
    pages
}

fn color_near(actual: [u8; 4], rgb: u32) -> bool {
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    actual[3] > 250 && actual[0].abs_diff(r) <= 2 && actual[1].abs_diff(g) <= 2 && actual[2].abs_diff(b) <= 2
}

fn assert_genko_pdf_page(rects: &[PdfRectItem], n: usize, m: usize, stroke_rgb: u32, fill_rgb: u32, label: &str) {
    let genko: Vec<&PdfRectItem> = rects.iter().filter(|r| r.stroke.is_some_and(|c| color_near(c, stroke_rgb))).collect();
    let expected = n + (m + 1) + 1;
    assert_eq!(genko.len(), expected, "{label}: expected {expected} genko rects, got {}", genko.len());
    let mut opaque_gaps = 0usize;
    let mut transparent = 0usize;
    for (i, r) in genko.iter().enumerate() {
        if i < n {
            assert!(r.fill.is_none(), "{label}: char strip {i} must be transparent, got {:?}", r.fill);
            transparent += 1;
        } else if i < n + m + 1 {
            assert!(
                r.fill.is_some_and(|c| color_near(c, fill_rgb)),
                "{label}: gap strip {i} must be opaque #{fill_rgb:06X}, got {:?}",
                r.fill
            );
            opaque_gaps += 1;
        } else {
            assert!(r.fill.is_none(), "{label}: outer frame must be transparent, got {:?}", r.fill);
            assert!(r.stroke_width >= 0.85, "{label}: outer frame must be ~1pt, got {}", r.stroke_width);
            transparent += 1;
        }
    }
    assert_eq!(opaque_gaps, m + 1, "{label}: opaque gap strip count");
    assert_eq!(transparent, n + 1, "{label}: transparent rect count");
}

fn make_genko_presentation(chars: u32, lines: u32, vertical: bool, color: Rgb, two_pages: bool) -> ibis_doc_model::Presentation {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank");
    let mut pres = ibis_formats::read(&blank).expect("read blank");
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.page.size = if vertical { EmuSize::new(10_692_000, 7_560_000) } else { EmuSize::new(7_560_000, 10_692_000) };
    doc.page.direction = if vertical { CellDirection::TbRl } else { CellDirection::LrTb };
    doc.genko = Some(GenkoPaper { style: GenkoStyle::Grid, chars, lines, color, paper: "A4".into() });
    if two_pages {
        let mut p1 = FlowParagraph { id: 1, ..Default::default() };
        p1.runs.push(FlowRun::new(FlowRunKind::Text("一ページ目".into()), FlowRunStyle::default()));
        p1.runs.push(FlowRun::new(FlowRunKind::PageBreak, FlowRunStyle::default()));
        let mut p2 = FlowParagraph { id: 2, ..Default::default() };
        p2.runs.push(FlowRun::new(FlowRunKind::Text("二ページ目".into()), FlowRunStyle::default()));
        doc.body = vec![Block::Paragraph(p1), Block::Paragraph(p2)];
    }
    pres
}

/// #326 T04: newly created horizontal 20x20 & vertical 20x20 マス目付き原稿用紙 export PDF with
/// 21 opaque white gap strips drawn on top of 20 transparent character strips + 1 transparent outer frame.
#[test]
fn issue326_t13_pdf_genko_gap_matches_word() {
    for (tag, vertical) in [("horiz_20x20", false), ("vert_20x20", true)] {
        let pres = make_genko_presentation(20, 20, vertical, GenkoPaper::DEFAULT_COLOR, false);
        let pdf = export_pdf_bytes(pres, &format!("t04_{tag}"), false);
        let pages = pdf_page_rects(&pdf);
        assert_eq!(pages.len(), 1);
        assert_genko_pdf_page(&pages[0], 20, 20, GenkoPaper::DEFAULT_COLOR.0, 0xFFFFFF, tag);
    }
}

/// #326 T07: opening real Word 365 genko `.docx` samples and exporting PDF preserves 21 opaque gap strips
/// and the document's grid colour (green `#009300` / red `#FF0000`).
#[test]
fn issue326_word_genko_open_pdf_gap_clean() {
    let Some(k0063) = ibis_doc_model::test_fixture::folder("k0063") else { return };
    let Some(editing) = ibis_doc_model::test_fixture::folder("editing") else { return };
    let cases = [
        (k0063.join("genkou-grid-a4-20x20.docx"), "word_vert_green", 0x009300_u32),
        (k0063.join("genkou-grid-a4-20x20-portrait-horizontal.docx"), "word_horiz_green", 0x009300),
        (k0063.join("genkou-grid-a4-20x20-red.docx"), "word_vert_red", 0xFF0000),
        (editing.join("genko-word-default.docx"), "word_default", 0x009300),
    ];
    for (path, tag, color) in cases {
        if !path.exists() {
            continue;
        }
        let data = std::fs::read(&path).expect("read word fixture");
        let pres = ibis_formats::read(&data).expect("parse word fixture");
        let pdf = export_pdf_bytes(pres, &format!("t07_{tag}"), false);
        let pages = pdf_page_rects(&pdf);
        assert!(!pages.is_empty());
        assert_genko_pdf_page(&pages[0], 20, 20, color, 0xFFFFFF, tag);
    }
}

/// #326 T08: opening Word's `genkou-grid-a4-20x20.docx`, changing color (green->blue) and direction
/// (vertical->horizontal), saving `.docx`, and reopening + exporting PDF keeps all 21 gap strips opaque white.
#[test]
fn issue326_word_genko_edit_save_roundtrip_gap_clean() {
    let Some(k0063) = ibis_doc_model::test_fixture::folder("k0063") else { return };
    let path = k0063.join("genkou-grid-a4-20x20.docx");
    if !path.exists() {
        return;
    }
    let data = std::fs::read(&path).expect("read word fixture");
    let opened = ibis_formats::open(data).expect("open word fixture");
    let mut pres = opened.presentation.clone();
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    let blue = Rgb(0x0066CC);
    doc.genko.as_mut().expect("genko").color = blue;
    doc.page.direction = CellDirection::LrTb;
    doc.page.size = EmuSize::new(doc.page.size.height, doc.page.size.width);

    let saved = opened.source.save(&pres, SaveOptions::default()).expect("save edited genko");
    let pkg = Package::open(saved.clone()).expect("open saved pkg");
    let hdr = String::from_utf8(pkg.read("word/header1.xml").expect("header1.xml")).expect("utf8");
    assert_eq!(hdr.matches(r#"<a:srgbClr val="FFFFFF"/>"#).count(), 21, "saved XML must have 21 opaque white gap strips");
    assert_eq!(hdr.matches(r#"<a:srgbClr val="FFFFFF"><a:alpha val="0"/></a:srgbClr>"#).count(), 21, "saved XML must have 21 transparent strips (20 char + 1 frame)");
    assert!(hdr.contains("0066CC"), "saved XML must carry new blue border color");

    let reloaded = ibis_formats::read(&saved).expect("reopen edited genko");
    let pdf = export_pdf_bytes(reloaded, "t08_edit_roundtrip", false);
    let pages = pdf_page_rects(&pdf);
    assert_genko_pdf_page(&pages[0], 20, 20, blue.0, 0xFFFFFF, "t08_edit_roundtrip");
}

/// #326 T09: arbitrary grid sizes (20x10, 20x25, 24x24) and multi-page (page 2+) all draw `m + 1` opaque gap strips.
#[test]
fn issue326_genko_other_grid_sizes_and_multipage() {
    let cases = [
        ("20x10_horiz", 20, 10, false, Rgb(0x009300), false),
        ("20x25_horiz", 20, 25, false, Rgb(0x333333), false),
        ("24x24_vert", 24, 24, true, Rgb(0xCC0000), false),
        ("20x20_2pages", 20, 20, false, Rgb(0x009300), true),
    ];
    for (tag, chars, lines, vertical, color, two_pages) in cases {
        let pres = make_genko_presentation(chars, lines, vertical, color, two_pages);
        let pdf = export_pdf_bytes(pres, &format!("t09_{tag}"), false);
        let pages = pdf_page_rects(&pdf);
        let want_pages = if two_pages { 2 } else { 1 };
        assert_eq!(pages.len(), want_pages, "{tag}: expected {want_pages} page(s)");
        for (pi, pg) in pages.iter().enumerate() {
            assert_genko_pdf_page(pg, chars as usize, lines as usize, color.0, 0xFFFFFF, &format!("{tag} p{}", pi + 1));
        }
    }
}
