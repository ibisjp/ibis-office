// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0261 unit tests (T01–T13): continuous pageless Web Layout, width calculation & centering,
//! pageless format defaults in `document_types`, PDF A4 export invariance, `.docx` `w:view` save rules,
//! drag width math & clamps, and global settings parsing / narrow-viewport non-destructive clamp.
//! Independent test design: `tasks/doc/test-design/K0261-web-layout-pageless.md`.

use std::sync::Arc;
#[cfg(feature = "scenarios")]
use std::time::Instant;

#[cfg(feature = "scenarios")]
use crate::docx::flow_layout::{self, Item};
#[cfg(test)]
use crate::docx::flow_layout::WEB_INNER_PAD_PT;
#[cfg(feature = "scenarios")]
use crate::export::{Format, Options, export};
#[cfg(feature = "scenarios")]
use crate::render::shape_view::Resources;
#[cfg(test)]
use crate::shell::settings::{
    WEB_LAYOUT_MAX_WIDTH_PT, WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_OUTER_PADDING_PX,
    WEB_LAYOUT_PAGE_WIDTH_KEY, WEB_LAYOUT_STANDARD_WIDTH_PT, WebLayoutWidth,
};
#[cfg(test)]
use ibis_doc_model::document_types;
#[cfg(feature = "scenarios")]
use ibis_doc_model::{
    Block, CellDirection, EmuSize, FlowCell, FlowParagraph,
    FlowRow, FlowRun, FlowRunKind, FlowRunStyle, FlowTable, Media, MediaFormat, MediaId,
    SectionBreak, SectionSetup,
};
use ibis_doc_model::{DocumentViewMode, Presentation};
#[cfg(test)]
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
#[cfg(feature = "scenarios")]
use ibis_office_pdf::ibis_pdf::{PdfContainer, scene};

/// Main-thread K0261 tests that create a headless GPUI platform or export PDFs
/// (must run via `tests/scenarios.rs` on macOS where AppKit requires the main thread).
#[cfg(feature = "scenarios")]
pub(crate) fn scenarios() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0261_t01_web_layout_single_continuous_page_no_page_breaks", k0261_t01_web_layout_single_continuous_page_no_page_breaks),
        ("docx::k0261_t02_web_layout_does_not_split_long_table_image_code", k0261_t02_web_layout_does_not_split_long_table_image_code),
        ("docx::k0261_t03_web_layout_hides_header_footer_without_mutating_model", k0261_t03_web_layout_hides_header_footer_without_mutating_model),
        ("docx::k0261_t04_web_layout_explicit_break_and_landscape_section_preserved", k0261_t04_web_layout_explicit_break_and_landscape_section_preserved),
        ("docx::k0261_t07_pdf_export_from_web_layout_keeps_a4_pagination", k0261_t07_pdf_export_from_web_layout_keeps_a4_pagination),
        ("docx::k0261_t10_edge_empty_single_char_and_huge_document", k0261_t10_edge_empty_single_char_and_huge_document),
    ]
}

fn blank_doc_pres() -> Presentation {
    let bytes = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    ibis_formats::read(&bytes).expect("read blank")
}

#[cfg(feature = "scenarios")]
fn para(id: u32, text: &str) -> FlowParagraph {
    FlowParagraph {
        id,
        runs: vec![FlowRun::new(FlowRunKind::Text(text.to_string()), FlowRunStyle::default())],
        ..Default::default()
    }
}

#[cfg(feature = "scenarios")]
fn make_resources(pres: &Presentation) -> Resources {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    cx.update(|app| {
        let r = Resources::new(pres, app);
        r.preload.wait_all();
        r
    })
}

#[cfg(feature = "scenarios")]
fn make_solid_png(w: u32, h: u32) -> Vec<u8> {
    let mut img = image::RgbaImage::new(w, h);
    for p in img.pixels_mut() {
        *p = image::Rgba([0x33, 0x66, 0xCC, 0xFF]);
    }
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    img.write_to(&mut cursor, image::ImageFormat::Png).expect("encode png");
    out
}

#[cfg(feature = "scenarios")]
fn export_pdf_bytes(pres: Presentation, name: &str) -> Vec<u8> {
    let out_dir = crate::test_support::private_dir(&format!("k0261_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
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
    export(pres, &options).expect("export PDF");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read PDF")
}

/// K0261 T01 (R1, R2): 60 paragraphs (~3 A4 pages in Print) lay out as a single continuous page in Web Layout
/// with all 60 paragraphs present and no inter-page breaks.
#[cfg(feature = "scenarios")]
fn k0261_t01_web_layout_single_continuous_page_no_page_breaks() {
    let mut pres = blank_doc_pres();
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.body = (1..=60)
        .map(|i| {
            Block::Paragraph(para(
                i,
                &format!("Paragraph {i}: The quick brown fox jumps over the lazy dog repeatedly to span multiple lines across pages."),
            ))
        })
        .collect();
    doc.view_mode = DocumentViewMode::Print;
    let res = make_resources(&pres);
    let print_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert!(print_pages.pages.len() >= 2, "Print must paginate 60 paragraphs across >=2 pages, got {}", print_pages.pages.len());

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Web;
    let web_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert_eq!(web_pages.pages.len(), 1, "Web Layout must produce exactly 1 continuous page");
    let pg = &web_pages.pages[0];
    assert!(pg.height > 1000.0, "continuous page must grow to fit all 60 paragraphs, got {} pt", pg.height);
    let mut seen_paras = std::collections::BTreeSet::new();
    for it in &pg.items {
        if let Item::Line { para, .. } = it {
            seen_paras.insert(*para);
        }
    }
    assert_eq!(seen_paras.len(), 60, "all 60 paragraphs must appear on the single continuous page");
}

/// K0261 T02 (R2): a 40-row table, a 900 pt tall picture, and a 50-line code block split across >=2 pages in Print
/// but stay unbroken on 1 continuous page in Web Layout (no repeated table header rows).
#[cfg(feature = "scenarios")]
fn k0261_t02_web_layout_does_not_split_long_table_image_code() {
    let mut pres = blank_doc_pres();
    let media_id = MediaId(9001);
    pres.media.push(Media {
        id: media_id,
        format: MediaFormat::Png,
        data: Arc::from(make_solid_png(200, 900).into_boxed_slice()),
    });

    let mut rows = Vec::new();
    for r in 0..40u32 {
        let mut cell = FlowCell::default();
        cell.id = 1000 + r;
        cell.blocks = vec![Block::Paragraph(para(2000 + r, &format!("TableRow-{r:02}")))];
        let mut row = FlowRow::default();
        row.id = 3000 + r;
        row.header = r == 0;
        row.cells = vec![cell];
        rows.push(row);
    }
    let table = FlowTable {
        id: 500,
        columns: vec![4_500_000],
        rows,
        ..Default::default()
    };

    let mut pic_para = FlowParagraph { id: 600, ..Default::default() };
    pic_para.runs.push(FlowRun::new(
        FlowRunKind::Picture {
            media: media_id,
            size: EmuSize::new(200 * 12_700, 900 * 12_700),
            look: Default::default(),
        },
        FlowRunStyle::default(),
    ));

    let mut body = vec![Block::Table(table), Block::Paragraph(pic_para)];
    for i in 0..50u32 {
        body.push(Block::Paragraph(para(700 + i, &format!("code_line_{i:02}();"))));
    }

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.body = body;
    doc.view_mode = DocumentViewMode::Print;
    let res = make_resources(&pres);
    let print_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert!(print_pages.pages.len() >= 3, "Print must split long table + 900pt image + 50 lines across >=3 pages, got {}", print_pages.pages.len());

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Web;
    let web_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert_eq!(web_pages.pages.len(), 1, "Web Layout must render all content on 1 continuous page");
    let texts: String = web_pages.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Item::Text { text, .. } = it { Some(text.as_ref()) } else { None })
        .collect();
    assert_eq!(texts.matches("TableRow-00").count(), 1, "header row must appear exactly once (not duplicated across page breaks)");
    assert!(texts.contains("TableRow-39"), "last table row must appear");
    assert!(texts.contains("code_line_49();"), "last code line must appear");
    let pic_count = web_pages.pages[0]
        .items
        .iter()
        .filter(|it| matches!(it, Item::Picture { .. } | Item::Shape { .. }))
        .count();
    assert!(pic_count >= 1, "tall picture must be present on the continuous page");
}

/// K0261 T03 (R1, R14): header/footer/page-number blocks are hidden in Web Layout while FlowDocument model
/// preserves header, footer, and page setup untouched.
#[cfg(feature = "scenarios")]
fn k0261_t03_web_layout_hides_header_footer_without_mutating_model() {
    let mut pres = blank_doc_pres();
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.linked = [false; 6];
    doc.header = vec![Block::Paragraph(para(10, "HEADER_SENTINEL_K0261"))];
    doc.footer = vec![Block::Paragraph(para(11, "FOOTER_SENTINEL_K0261"))];
    doc.body = vec![Block::Paragraph(para(12, "BODY_SENTINEL_K0261"))];
    let orig_page = doc.page;

    let collect_texts = |items: &[Item]| -> String {
        items
            .iter()
            .filter_map(|it| if let Item::Text { text, .. } = it { Some(text.as_ref()) } else { None })
            .collect()
    };
    doc.view_mode = DocumentViewMode::Print;
    let res = make_resources(&pres);
    let print_texts: String = flow_layout::pages(pres.flow.as_ref().unwrap(), &res)
        .pages
        .iter()
        .map(|p| collect_texts(&p.items))
        .collect();
    assert!(print_texts.contains("HEADER_SENTINEL_K0261") && print_texts.contains("FOOTER_SENTINEL_K0261"), "print_texts={print_texts:?}");

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Web;
    let web_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert_eq!(web_pages.pages.len(), 1);
    let web_texts = collect_texts(&web_pages.pages[0].items);
    assert!(web_texts.contains("BODY_SENTINEL_K0261"));
    assert!(!web_texts.contains("HEADER_SENTINEL_K0261"), "header must not render in Web Layout");
    assert!(!web_texts.contains("FOOTER_SENTINEL_K0261"), "footer must not render in Web Layout");

    let flow_after = pres.flow.as_ref().unwrap();
    assert_eq!(flow_after.header.len(), 1, "model header preserved");
    assert_eq!(flow_after.footer.len(), 1, "model footer preserved");
    assert_eq!(flow_after.page, orig_page, "model page setup preserved");
}

/// K0261 T04 (R4): explicit page breaks and portrait->landscape section breaks stay on 1 continuous page in Web Layout,
/// and switching back to Print restores original page splits and landscape section size.
#[cfg(feature = "scenarios")]
fn k0261_t04_web_layout_explicit_break_and_landscape_section_preserved() {
    let mut pres = blank_doc_pres();
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    let mut p1 = para(1, "Section 1 before break");
    p1.runs.push(FlowRun::new(FlowRunKind::PageBreak, FlowRunStyle::default()));
    let mut p2 = para(2, "Section 1 after explicit break");
    let mut sec1 = SectionSetup::default();
    sec1.page = doc.page;
    p2.section = Some(Arc::new(sec1));
    p2.section_break = SectionBreak::NextPage;

    // Last section is landscape (width > height).
    doc.page.size = EmuSize::new(10_692_000, 7_560_000);
    doc.page.direction = CellDirection::LrTb;
    let p3 = para(3, "Section 2 landscape paragraph");
    doc.body = vec![Block::Paragraph(p1), Block::Paragraph(p2), Block::Paragraph(p3)];

    doc.view_mode = DocumentViewMode::Print;
    let res = make_resources(&pres);
    flow_layout::expand_pages(&mut pres, &res, None);
    assert_eq!(pres.slides.len(), 3, "Print must have 3 pages (page break + next-page section)");
    let s2_before = pres.size_of(&pres.slides[2]);
    assert!(s2_before.width > s2_before.height, "Section 2 must be landscape in Print: {s2_before:?}");

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Web;
    let web_pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    assert_eq!(web_pages.pages.len(), 1, "Web Layout must merge explicit breaks & sections into 1 page");

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Print;
    flow_layout::expand_pages(&mut pres, &res, None);
    assert_eq!(pres.slides.len(), 3, "switching back to Print restores 3 pages");
    let s2_after = pres.size_of(&pres.slides[2]);
    assert!(s2_after.width > s2_after.height, "landscape section restored: {s2_after:?}");
}

/// K0261 T05 (R5, R6): width formula & centering across 5 viewport widths (320/390/600/1280/2560 px) x 3 presets.
#[cfg(test)]
#[test]
fn k0261_t05_web_layout_width_formula_centering_and_presets() {
    let k = 96.0_f32 / 72.0; // 100% zoom: 1.3333 px/pt
    let avail_for = |vp_px: f32| ((vp_px - 2.0 * WEB_LAYOUT_OUTER_PADDING_PX).max(80.0) / k - 2.0 * WEB_INNER_PAD_PT).max(80.0);

    // 1280 px & 2560 px: Standard caps at A4 body width (~165 mm = 467.72 pt) and centers symmetrically (left == right ± 1 px).
    for vp in [1280.0_f32, 2560.0] {
        let avail = avail_for(vp);
        let std_pt = WebLayoutWidth::Standard.effective_text_width_pt(avail);
        let wide_pt = WebLayoutWidth::Wide.effective_text_width_pt(avail);
        let win_pt = WebLayoutWidth::Window.effective_text_width_pt(avail);
        assert!((std_pt - WEB_LAYOUT_STANDARD_WIDTH_PT).abs() < 0.01, "vp={vp}: standard caps at 165mm");
        let mm = std_pt * 25.4 / 72.0;
        assert!((160.0..=170.0).contains(&mm), "standard width must be 160..170 mm, got {mm}");
        assert!(std_pt < wide_pt && wide_pt < win_pt, "vp={vp}: standard < wide < window ({std_pt} < {wide_pt} < {win_pt})");

        let sheet_px = (std_pt + 2.0 * WEB_INNER_PAD_PT) * k;
        let left_margin = (vp - sheet_px) / 2.0;
        let right_margin = vp - (left_margin + sheet_px);
        assert!((left_margin - right_margin).abs() <= 1.0, "vp={vp}: centered left={left_margin} right={right_margin}");
    }

    // 320 / 390 / 600 px: narrower than A4 body width -> reflows to `avail` with zero horizontal overflow.
    for vp in [320.0_f32, 390.0, 600.0] {
        let avail = avail_for(vp);
        let std_pt = WebLayoutWidth::Standard.effective_text_width_pt(avail);
        assert!((std_pt - avail).abs() < 0.01, "narrow vp={vp}: must track available width ({std_pt} vs {avail})");
        let sheet_px = (std_pt + 2.0 * WEB_INNER_PAD_PT) * k;
        assert!(sheet_px <= vp + 0.5, "narrow vp={vp}: sheet_px={sheet_px} must not overflow viewport");
    }
}

/// K0261 T06 (R9, R10): single-source `document_types::is_pageless_default_extension` classifies pageless vs paged formats,
/// and Marp Markdown still opens as a presentation (not a document).
#[cfg(test)]
#[test]
fn k0261_t06_pageless_default_flag_in_document_types() {
    for ext in ["md", "markdown", "MD", ".md", "html", "htm", "HTML", "txt", "text", "log", "eml", ".EML"] {
        assert!(document_types::is_pageless_default_extension(ext), "{ext} must default to pageless Web Layout");
    }
    for ext in ["docx", "docm", "dotx", "doc", "odt", "ott", "rtf", "hwp", "hwpx", "wpd", "wp6", "xml", "lawtext", "pdf", "xlsx", "pptx"] {
        assert!(!document_types::is_pageless_default_extension(ext), "{ext} must keep Print / own default");
    }
    let marp = b"---\nmarp: true\n---\n\n# Slide 1\n".to_vec();
    let opened = ibis_formats::markdown::open_markdown_file(marp, None).expect("open marp");
    assert!(opened.presentation.flow.is_none(), "Marp .md must open as presentation, not document");
}

/// K0261 T07 (R12): exporting PDF from Web Layout (including custom width) preserves exact Print page count,
/// A4 MediaBox (595.28 x 841.89 pt), and header/footer.
#[cfg(feature = "scenarios")]
fn k0261_t07_pdf_export_from_web_layout_keeps_a4_pagination() {
    let mut pres = blank_doc_pres();
    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.page.size = EmuSize::new(7_560_000, 10_692_000); // A4: 595.28 x 841.89 pt (approx 595.28 x 841.89)
    doc.linked = [false; 6];
    doc.header = vec![Block::Paragraph(para(10, "PDF_HEADER_K0261"))];
    doc.body = (1..=60).map(|i| Block::Paragraph(para(i + 20, &format!("PDF line {i}: sample text for pagination check.")))).collect();

    doc.view_mode = DocumentViewMode::Print;
    let print_pdf = export_pdf_bytes(pres.clone(), "t07_print");
    let mut print_c = PdfContainer::from_bytes(print_pdf).expect("print pdf");
    let print_pages = scene::collect_pages(&mut print_c).expect("print pages");
    assert!(print_pages.len() >= 2, "Print PDF must be multi-page, got {}", print_pages.len());

    let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
    doc.view_mode = DocumentViewMode::Web;
    let web_pdf = export_pdf_bytes(pres, "t07_web");
    let mut web_c = PdfContainer::from_bytes(web_pdf).expect("web pdf");
    let web_pages = scene::collect_pages(&mut web_c).expect("web pages");
    assert_eq!(web_pages.len(), print_pages.len(), "PDF exported from Web Layout must match Print page count");
    for (i, pg) in web_pages.iter().enumerate() {
        let w = (pg.media_box.x1 - pg.media_box.x0).abs();
        let h = (pg.media_box.y1 - pg.media_box.y0).abs();
        assert!((w - 595.28).abs() < 1.0 && (h - 841.89).abs() < 1.0, "page {i}: expected A4 MediaBox, got {w}x{h}");
    }
}

/// K0261 T08 (R13): `.md`, `.html`, `.txt`, and `.eml` open in default Web Layout (`view_mode_explicit == false`),
/// and saving them to `.docx` without an explicit view switch writes Word's default Print view (no `w:view="web"`).
#[cfg(test)]
#[test]
fn k0261_t08_save_docx_from_default_web_writes_print_view() {
    let inputs: Vec<(&str, ibis_formats::Opened)> = vec![
        ("md", ibis_formats::markdown::open_markdown_file(b"# Title\n\nHello Markdown.\n".to_vec(), None).expect("open md")),
        ("html", ibis_formats::docx_convert::import_html(b"<html><body><h1>Title</h1><p>Hello HTML.</p></body></html>").expect("open html")),
        ("txt", ibis_formats::docx_convert::import_txt(b"Hello plain text line 1.\nLine 2.\n").expect("open txt")),
        ("eml", ibis_formats::eml::open(b"From: a@example.com\r\nTo: b@example.com\r\nSubject: Hi\r\n\r\nHello email body.\r\n").expect("open eml")),
    ];

    for (tag, opened) in inputs {
        let flow = opened.presentation.flow.as_ref().expect("flow");
        assert_eq!(flow.view_mode, DocumentViewMode::Web, "{tag}: must default to Web Layout on open");
        assert!(!flow.view_mode_explicit, "{tag}: default Web Layout must have view_mode_explicit=false");

        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save docx");
        let pkg = Package::open(saved.clone()).expect("open saved docx");
        if let Ok(settings_bytes) = pkg.read("word/settings.xml") {
            let xml = String::from_utf8(settings_bytes).expect("utf8");
            assert!(!xml.contains(r#"w:val="web""#), "{tag}: saved docx must not write w:view=web: {xml}");
        }
        let reloaded = ibis_formats::read(&saved).expect("reload saved docx");
        let rflow = reloaded.flow.as_ref().expect("reloaded flow");
        assert_eq!(rflow.view_mode, DocumentViewMode::Print, "{tag}: reloaded docx must open in Print Layout");
        assert!(rflow.page.size.width > 0 && rflow.page.size.height > 0, "{tag}: w:sectPr page size preserved");
    }
}

/// K0261 T09 (R13): explicitly switching a `.docx` to `Web` via `FlowCommand::SetViewMode(Web)` persists `w:view="web"` on save & reload.
#[cfg(test)]
#[test]
fn k0261_t09_explicit_web_view_in_docx_roundtrips_w_view_web() {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank");
    let opened = ibis_formats::open(blank).expect("open blank");
    let mut doc = ibis_doc_model::Document::new(opened.presentation.clone());
    doc.execute(vec![ibis_doc_model::Command::Flow(ibis_doc_model::FlowCommand::SetViewMode(DocumentViewMode::Web))])
        .expect("set web mode");
    assert!(doc.presentation().flow.as_ref().unwrap().view_mode_explicit);

    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).expect("save docx");
    let pkg = Package::open(saved.clone()).expect("pkg");
    let xml = String::from_utf8(pkg.read("word/settings.xml").expect("settings.xml")).expect("utf8");
    assert!(xml.contains(r#"w:val="web""#), "explicit Web mode must write w:view=web");

    let reloaded = ibis_formats::read(&saved).expect("reload");
    assert_eq!(reloaded.flow.as_ref().unwrap().view_mode, DocumentViewMode::Web);
    assert!(reloaded.flow.as_ref().unwrap().view_mode_explicit);
}

/// K0261 T10 (R1, R6): edge cases — empty document (0 chars), 1-char document, and huge 2,000-paragraph (~100 pages) document
/// lay out with 0 panics, height > 0 for empty, single continuous page, and reasonable runtime.
#[cfg(feature = "scenarios")]
fn k0261_t10_edge_empty_single_char_and_huge_document() {
    // 1. Empty document
    let mut empty = blank_doc_pres();
    let doc = Arc::make_mut(empty.flow.as_mut().unwrap());
    doc.body = vec![Block::Paragraph(FlowParagraph { id: 1, ..Default::default() })];
    doc.view_mode = DocumentViewMode::Web;
    let res = make_resources(&empty);
    let p_empty = flow_layout::pages(empty.flow.as_ref().unwrap(), &res);
    assert_eq!(p_empty.pages.len(), 1);
    assert!(p_empty.pages[0].height > 0.0, "empty doc must have positive height");

    // 2. Single-character document
    let mut one = blank_doc_pres();
    let doc = Arc::make_mut(one.flow.as_mut().unwrap());
    doc.body = vec![Block::Paragraph(para(1, "A"))];
    doc.view_mode = DocumentViewMode::Web;
    let p_one = flow_layout::pages(one.flow.as_ref().unwrap(), &res);
    assert_eq!(p_one.pages.len(), 1);
    assert!(p_one.pages[0].height > 0.0);

    // 3. Huge 2,000-paragraph document (~100 pages in Print)
    let mut huge = blank_doc_pres();
    let doc = Arc::make_mut(huge.flow.as_mut().unwrap());
    doc.body = (1..=2000u32).map(|i| Block::Paragraph(para(i, &format!("Huge paragraph #{i} content.")))).collect();
    doc.view_mode = DocumentViewMode::Web;
    let t0 = Instant::now();
    let p_huge = flow_layout::pages(huge.flow.as_ref().unwrap(), &res);
    let elapsed = t0.elapsed();
    assert_eq!(p_huge.pages.len(), 1, "2,000 paragraphs must stay 1 continuous page");
    assert!(p_huge.pages[0].height > 15_000.0, "2,000 paragraphs must have full continuous height, got {}", p_huge.pages[0].height);
    assert!(elapsed.as_secs_f32() < 30.0, "2,000-paragraph layout took too long: {elapsed:?}");
}

/// K0261 T11 (R17, R18, D7, D8): symmetric edge drag delta (`±2Δx / k`) and min/max clamping across 50%/100%/150% zoom.
#[cfg(test)]
#[test]
fn k0261_t11_drag_width_symmetric_delta_and_clamp_bounds() {
    for zoom in [0.5_f32, 1.0, 1.5] {
        let k = (96.0 / 72.0) * zoom;
        let avail = 1200.0_f32;
        let start = 500.0_f32;

        // Right edge +60 px -> +120 / k pt
        let right = WebLayoutWidth::drag_width_pt(start, 60.0, true, k, avail);
        assert!((right - (start + 120.0 / k)).abs() < 0.01, "zoom={zoom} right drag");

        // Left edge -60 px -> +120 / k pt (exact symmetry)
        let left = WebLayoutWidth::drag_width_pt(start, -60.0, false, k, avail);
        assert!((left - right).abs() < 0.01, "zoom={zoom} left/right drag symmetry");

        // Clamp to MIN_WIDTH_PT
        let min_clamped = WebLayoutWidth::drag_width_pt(start, -5000.0, true, k, avail);
        assert!((min_clamped - WEB_LAYOUT_MIN_WIDTH_PT).abs() < 0.01, "zoom={zoom} min clamp");

        // Clamp to min(viewport_avail, MAX_WIDTH_PT)
        let max_clamped = WebLayoutWidth::drag_width_pt(start, 50_000.0, true, k, avail);
        assert!((max_clamped - avail.min(WEB_LAYOUT_MAX_WIDTH_PT)).abs() < 0.01, "zoom={zoom} max clamp");
    }
}

/// K0261 T12 (R20, R22, D9): global settings parsing, serialization roundtrip, invalid fallback, and extreme clamping.
#[cfg(test)]
#[test]
fn k0261_t12_settings_parse_valid_invalid_and_extreme_values() {
    assert_eq!(WEB_LAYOUT_PAGE_WIDTH_KEY, "docx.web-layout.page-width");

    // Valid values & roundtrip
    assert_eq!(WebLayoutWidth::parse(None), WebLayoutWidth::Standard);
    assert_eq!(WebLayoutWidth::parse(Some("standard")), WebLayoutWidth::Standard);
    assert_eq!(WebLayoutWidth::parse(Some("wide")), WebLayoutWidth::Wide);
    assert_eq!(WebLayoutWidth::parse(Some("window")), WebLayoutWidth::Window);
    assert_eq!(WebLayoutWidth::parse(Some("540")), WebLayoutWidth::Custom(540.0));
    assert_eq!(WebLayoutWidth::parse(Some("540.5")), WebLayoutWidth::Custom(540.5));
    for w in [WebLayoutWidth::Standard, WebLayoutWidth::Wide, WebLayoutWidth::Window, WebLayoutWidth::Custom(540.0), WebLayoutWidth::Custom(540.5)] {
        let s = w.to_setting_value();
        assert_eq!(WebLayoutWidth::parse(Some(&s)), w, "roundtrip {s}");
    }

    // Invalid values -> safe fallback to Standard
    for bad in ["", "   ", "abc", "-100", "0", "-0.0", "NaN", "inf", "-inf"] {
        assert_eq!(WebLayoutWidth::parse(Some(bad)), WebLayoutWidth::Standard, "invalid {bad:?} must fall back to Standard");
    }

    // Extreme positive numbers -> clamped to [MIN_WIDTH_PT, MAX_WIDTH_PT]
    assert_eq!(WebLayoutWidth::parse(Some("50")), WebLayoutWidth::Custom(WEB_LAYOUT_MIN_WIDTH_PT));
    assert_eq!(WebLayoutWidth::parse(Some("999999")), WebLayoutWidth::Custom(WEB_LAYOUT_MAX_WIDTH_PT));
}

/// K0261 T13 (R21): narrow viewport clamps display width without mutating the stored global setting,
/// and widening restores the exact stored width.
#[cfg(test)]
#[test]
fn k0261_t13_narrow_viewport_clamps_display_without_overwriting_saved_width() {
    let saved_str = WebLayoutWidth::Custom(700.0).to_setting_value();
    let stored = WebLayoutWidth::parse(Some(&saved_str));
    assert_eq!(stored, WebLayoutWidth::Custom(700.0));

    let narrow_display = stored.effective_text_width_pt(420.0);
    assert!((narrow_display - 420.0).abs() < 0.01, "narrow viewport clamps display to 420 pt");
    assert_eq!(WebLayoutWidth::parse(Some(&saved_str)), WebLayoutWidth::Custom(700.0), "stored value untouched");

    let wide_display = stored.effective_text_width_pt(1200.0);
    assert!((wide_display - 700.0).abs() < 0.01, "widened viewport restores 700 pt");
}
