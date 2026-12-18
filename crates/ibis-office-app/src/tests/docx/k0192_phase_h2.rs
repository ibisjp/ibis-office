// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 2 end-to-end tests:
//! - H3-1: `BalloonMode` (`CommentsOnly` / `CommentsAndFormatting` / `Inline`) + right-margin formatting balloons (`rPrChange`/`pPrChange`/`tblPrChange`/`sectPrChange`) [T01-T08]
//! - H3-2: `hidden` (`rev_hidden` / `vanish`) suppression across all non-comment `FlowRunKind` variants [T09-T12]
//! - H2-1: `<w:hideMark/>` model, DOCX/ODT roundtrip, and trailing empty cell paragraph 0.0 pt height [T13-T16]
//! - H2-2: Dangling `<w:vMerge w:val="restart"/>` (`spans_down == 1`) row splitting & bottom border [T17-T19]
//! - H2-3: `trHeight atLeast` single-line non-split + inline table obstacle avoidance after floating table [T20-T22]
//! - H2-4: Fixed-layout `tblW="auto"` 22-inch (`31,680 twips`) width clamp [T23-T25]
//! - Non-regression of accurate H3/H2 probes (`h3_03`, `h3_05`..`h3_08`, `h2_06`..`h2_10`) [T26-T28]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h2-tracking-and-tables.md`.
//! All fixtures are minimal synthetic OOXML with invented text (zero corpus/personal data).

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::export::{Format, Options, export};
use ibis_doc_model::{Block, EMU_PER_POINT};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_docx::flow_layout::{BalloonMode, MarkupDisplayMode, MarkupView};
use ibis_office_pdf::ibis_pdf::{CharBox, CosObj, DisplayCmd, ObjectId, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";

#[derive(Clone, Debug)]
struct PdfBox {
    rect: PdfRect,
    fill: Option<[u8; 4]>,
    stroke: Option<[u8; 4]>,
}

struct PdfPageInfo {
    chars: Vec<CharBox>,
    images: Vec<PdfRect>,
    panes: Vec<PdfRect>,
    balloons: Vec<PdfBox>,
    hlines: Vec<PdfRect>,
    vlines: Vec<PdfRect>,
    dash_operator_count: usize,
}

impl PdfPageInfo {
    fn text_lines(&self) -> Vec<(f32, f32, f32, String)> {
        let mut lines: Vec<(f32, f32, f32, Vec<&CharBox>)> = Vec::new();
        for c in &self.chars {
            if c.ch.is_whitespace() {
                continue;
            }
            if let Some(line) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 3.5) {
                line.0 = line.0.min(c.rect_pt.y0);
                line.1 = line.1.max(c.rect_pt.y1);
                line.2 = line.2.min(c.rect_pt.x0);
                line.3.push(c);
            } else {
                lines.push((c.rect_pt.y0, c.rect_pt.y1, c.rect_pt.x0, vec![c]));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        lines
            .into_iter()
            .map(|(y0, y1, x0, mut cs)| {
                cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
                let s: String = cs.into_iter().map(|c| c.ch).collect();
                (y0, y1, x0, s)
            })
            .collect()
    }

    fn distinct_hlines_y(&self, min_width: f32) -> Vec<f32> {
        let mut ys: Vec<f32> = self
            .hlines
            .iter()
            .filter(|r| (r.x1 - r.x0) >= min_width)
            .map(|r| (r.y0 + r.y1) * 0.5)
            .collect();
        ys.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::new();
        for y in ys {
            if out.last().is_none_or(|&prev| (y - prev).abs() > 0.35) {
                out.push(y);
            }
        }
        out
    }

    fn distinct_vlines_x(&self, min_height: f32) -> Vec<f32> {
        let mut xs: Vec<f32> = self
            .vlines
            .iter()
            .filter(|r| (r.y1 - r.y0) >= min_height)
            .map(|r| (r.x0 + r.x1) * 0.5)
            .collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::new();
        for x in xs {
            if out.last().is_none_or(|&prev| (x - prev).abs() > 0.35) {
                out.push(x);
            }
        }
        out
    }

    fn body_chars(&self) -> Vec<&CharBox> {
        self.chars.iter().filter(|c| !c.ch.is_whitespace() && c.rect_pt.x0 < 425.0).collect()
    }

    fn pane_chars(&self) -> Vec<&CharBox> {
        self.chars.iter().filter(|c| !c.ch.is_whitespace() && c.rect_pt.x0 >= 425.0).collect()
    }
}

fn is_grey_pane(rgba: Option<[u8; 4]>) -> bool {
    rgba.is_some_and(|c| c[3] > 0 && (240..=244).contains(&c[0]) && (240..=244).contains(&c[1]) && (240..=244).contains(&c[2]))
}

fn count_dash_operators_in_page(container: &mut PdfContainer, page_obj_id: ObjectId) -> usize {
    let Ok(page_obj) = container.resolve(page_obj_id) else { return 0 };
    let Some(page_dict) = page_obj.as_dict().cloned() else { return 0 };
    let mut raw = Vec::new();
    if let Some(contents) = page_dict.get(b"Contents") {
        let mut refs = Vec::new();
        match contents {
            CosObj::Ref(id) => refs.push(*id),
            CosObj::Array(arr) => {
                for obj in arr {
                    if let CosObj::Ref(id) = obj {
                        refs.push(*id);
                    }
                }
            }
            _ => {}
        }
        for id in refs {
            if let Ok(CosObj::Stream { dict, data }) = container.resolve(id)
                && let Ok(bytes) = container.decode_stream(&dict, &data)
            {
                raw.extend_from_slice(&bytes);
                raw.push(b'\n');
            }
        }
    }
    let bytes = raw.as_slice();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b']')
        {
            let inner = &bytes[i + 1..i + 1 + rel_end];
            let after = &bytes[i + 2 + rel_end..];
            let has_digit = inner.iter().any(|b| b.is_ascii_digit());
            let ws = after.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(after.len());
            let rest = &after[ws..];
            let num_end = rest.iter().position(|b| !(b.is_ascii_digit() || *b == b'.')).unwrap_or(rest.len());
            if has_digit
                && num_end > 0
                && rest.get(num_end).is_some_and(|b| b.is_ascii_whitespace())
                && rest.get(num_end + 1) == Some(&b'd')
                && rest.get(num_end + 2).is_none_or(|b| b.is_ascii_whitespace() || *b == b'/')
            {
                count += 1;
            }
            i += rel_end + 2;
            continue;
        }
        i += 1;
    }
    count
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPageInfo> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for (page_index, page_info) in page_list.iter().enumerate() {
        let dash_operator_count = count_dash_operators_in_page(&mut container, page_info.object_id);
        let scene = interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut images = Vec::new();
        let mut panes = Vec::new();
        let mut raw_boxes: Vec<PdfBox> = Vec::new();
        let mut hlines = Vec::new();
        let mut vlines = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawImage { bounds, .. } | DisplayCmd::DrawPicture { bounds, .. } => {
                    images.push(*bounds);
                }
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                    let w = r.x1 - r.x0;
                    let h = r.y1 - r.y0;
                    if is_grey_pane(*fill_rgba) && h > 100.0 && w > 30.0 {
                        panes.push(r);
                    } else if fill_rgba.is_some() {
                        if w >= 4.0 && h <= 2.5 {
                            hlines.push(r);
                        } else if h >= 4.0 && w <= 2.5 {
                            vlines.push(r);
                        }
                    }
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
                    let r = PdfRect { x0: bounds.x0.min(bounds.x1), y0: bounds.y0.min(bounds.y1), x1: bounds.x0.max(bounds.x1), y1: bounds.y0.max(bounds.y1) };
                    let w = r.x1 - r.x0;
                    let h = r.y1 - r.y0;
                    if is_grey_pane(*fill_rgba) && h > 100.0 && w > 30.0 {
                        panes.push(r);
                    } else if r.x0 >= 425.0 && w >= 50.0 && h >= 8.0 && (fill_rgba.is_some() || stroke_rgba.is_some()) {
                        raw_boxes.push(PdfBox { rect: r, fill: *fill_rgba, stroke: *stroke_rgba });
                    } else if fill_rgba.is_some() || stroke_rgba.is_some() {
                        if w >= 4.0 && h <= 2.5 {
                            hlines.push(r);
                        } else if h >= 4.0 && w <= 2.5 {
                            vlines.push(r);
                        }
                    }
                }
                _ => {}
            }
        }
        // Merge separate fill + stroke passes of the same rounded balloon box.
        let mut balloons: Vec<PdfBox> = Vec::new();
        for b in raw_boxes {
            if let Some(prev) = balloons.iter_mut().find(|p| (p.rect.y0 - b.rect.y0).abs() <= 0.8 && (p.rect.y1 - b.rect.y1).abs() <= 0.8) {
                if prev.fill.is_none() {
                    prev.fill = b.fill;
                }
                if prev.stroke.is_none() {
                    prev.stroke = b.stroke;
                }
            } else {
                balloons.push(b);
            }
        }
        pages.push(PdfPageInfo { chars: scene.text_index.chars, images, panes, balloons, hlines, vlines, dash_operator_count });
    }
    pages
}

fn export_pdf_with(docx: &[u8], name: &str, view: MarkupView, print_hidden_text: bool) -> Vec<PdfPageInfo> {
    let presentation = ibis_formats::read(docx).expect("read docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_h2_{name}"));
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
        print_hidden_text,
        print_markup: true,
        markup_view: view,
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
    export(presentation, &options).expect("export PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF"))
}

fn solid_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([60, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("encode png");
    out.into_inner()
}

fn single_spaced_styles(font: &str, sz_half_pt: u32) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/><w:sz w:val="{sz_half_pt}"/><w:szCs w:val="{sz_half_pt}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    )
}

fn letter_sect_pr(extra: &str) -> String {
    format!(
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>{extra}</w:sectPr>"#
    )
}

fn build_docx(
    body: &str,
    sect_pr: &str,
    styles_override: Option<&str>,
    comments_xml: Option<&str>,
    header_xml: Option<&str>,
    with_image: bool,
) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let img_rid = if with_image {
        pkg.set_bytes("word/media/image1.png", solid_png());
        Some(pkg.add_relationship("word/document.xml", REL_IMAGE, "media/image1.png", false).expect("add image rel"))
    } else {
        None
    };
    if let Some(cxml) = comments_xml {
        pkg.set_bytes("word/comments.xml", cxml.as_bytes().to_vec());
        pkg.set_override("/word/comments.xml", CT_COMMENTS).expect("override comments");
        pkg.add_relationship("word/document.xml", REL_COMMENTS, "comments.xml", false).expect("add comments rel");
    }
    let hdr_rid = if let Some(hxml) = header_xml {
        pkg.set_bytes("word/header1.xml", hxml.as_bytes().to_vec());
        pkg.set_override("/word/header1.xml", CT_HEADER).expect("override header");
        Some(pkg.add_relationship("word/document.xml", REL_HEADER, "header1.xml", false).expect("add header rel"))
    } else {
        None
    };
    let mut doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"><w:body>{body}{sect_pr}</w:body></w:document>"#
    );
    if let Some(ref id) = img_rid {
        doc_xml = doc_xml.replace("rIdImg1", id);
    }
    if let Some(ref id) = hdr_rid {
        doc_xml = doc_xml.replace("rIdHdr1", id);
    }
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    if let Some(styles) = styles_override {
        pkg.set_bytes("word/styles.xml", styles.as_bytes().to_vec());
    }
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn h3_01_docx() -> Vec<u8> {
    let body = r#"
        <w:p>
          <w:r>
            <w:rPr>
              <w:b/>
              <w:color w:val="0070C0"/>
              <w:rPrChange w:id="1" w:author="ReviewerA" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange>
            </w:rPr>
            <w:t>Formatted run line.</w:t>
          </w:r>
        </w:p>
        <w:p>
          <w:pPr>
            <w:jc w:val="center"/>
            <w:spacing w:before="240"/>
            <w:pPrChange w:id="2" w:author="ReviewerA" w:date="2026-01-01T00:00:00Z"><w:pPr/></w:pPrChange>
          </w:pPr>
          <w:r><w:t>Centered paragraph line.</w:t></w:r>
        </w:p>
    "#;
    build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false)
}

fn h3_02_docx() -> Vec<u8> {
    let body = r#"
        <w:p>
          <w:commentRangeStart w:id="0"/>
          <w:r><w:t>Commented text.</w:t></w:r>
          <w:commentRangeEnd w:id="0"/>
          <w:r><w:commentReference w:id="0"/></w:r>
        </w:p>
        <w:p>
          <w:r>
            <w:rPr>
              <w:i/>
              <w:rPrChange w:id="1" w:author="ReviewerA" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange>
            </w:rPr>
            <w:t>Italic formatted line.</w:t>
          </w:r>
        </w:p>
    "#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W_NS}"><w:comment w:id="0" w:author="ReviewerA" w:initials="RA" w:date="2026-01-01T00:00:00Z"><w:p><w:r><w:t>Check wording.</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), Some(&comments), None, false)
}

// ---------- H3-1: T01..T08 ----------

#[test]
fn t01_h3_01_all_comments_and_formatting() {
    let docx = h3_01_docx();
    let view = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::CommentsAndFormatting, ..Default::default() };
    let pages = export_pdf_with(&docx, "t01_h3_01_all", view, false);
    assert_eq!(pages.len(), 1);
    let p = &pages[0];
    assert_eq!(p.panes.len(), 1, "right markup pane must appear");
    assert_eq!(p.balloons.len(), 2, "must draw 2 formatting balloons (rPrChange + pPrChange)");
    assert!(p.dash_operator_count >= 2, "dashed connectors must be emitted");
    let body_x0 = p.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    let body_y0 = p.body_chars().iter().map(|c| c.rect_pt.y0).fold(f32::INFINITY, f32::min);
    assert!((body_x0 - 54.64).abs() <= 1.0, "body x0 should shrink to ~54.6 pt, got {body_x0}");
    assert!((body_y0 - 151.7).abs() <= 3.0, "body y0 should shift to ~151.7 pt, got {body_y0}");
    assert!(!p.pane_chars().is_empty(), "balloon text must be drawn in right pane");
}

#[test]
fn t02_h3_01_simple_comments_and_formatting() {
    let docx = h3_01_docx();
    let view = MarkupView { mode: MarkupDisplayMode::Simple, balloon_mode: BalloonMode::CommentsAndFormatting, ..Default::default() };
    let pages = export_pdf_with(&docx, "t02_h3_01_simple", view, false);
    assert_eq!(pages.len(), 1);
    let p = &pages[0];
    assert_eq!(p.panes.len(), 1, "Simple + CommentsAndFormatting must enable markup pane");
    assert_eq!(p.balloons.len(), 2, "must draw 2 formatting balloons in Simple mode");
    let body_x0 = p.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!((body_x0 - 54.64).abs() <= 1.0, "body x0 should shrink to ~54.6 pt, got {body_x0}");
}

#[test]
fn t03_h3_02_comment_and_rpr_change_stack() {
    let docx = h3_02_docx();
    let view_both = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::CommentsAndFormatting, ..Default::default() };
    let pages_both = export_pdf_with(&docx, "t03_h3_02_both", view_both, false);
    let view_comments = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::CommentsOnly, ..Default::default() };
    let pages_comments = export_pdf_with(&docx, "t03_h3_02_comments", view_comments, false);

    let p = &pages_both[0];
    assert_eq!(p.panes.len(), 1);
    assert_eq!(p.balloons.len(), 2, "must draw both comment and formatting balloons");
    let mut boxes = p.balloons.clone();
    boxes.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0));
    assert!(
        boxes[0].rect.y1 <= boxes[1].rect.y0 + 0.01,
        "balloons must not overlap: box0={:?} box1={:?}",
        boxes[0].rect,
        boxes[1].rect
    );
    let x0_both = p.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    let x0_comments = pages_comments[0].body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!((x0_both - x0_comments).abs() <= 0.5, "shrink scale must match comment-only pane: {x0_both} vs {x0_comments}");
}

#[test]
fn t04_tbl_pr_change_and_sect_pr_change() {
    let body = r#"
        <w:tbl>
          <w:tblPr>
            <w:jc w:val="center"/>
            <w:tblPrChange w:id="1" w:author="ReviewerT" w:date="2026-01-01T00:00:00Z"><w:tblPr/></w:tblPrChange>
          </w:tblPr>
          <w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>
          <w:tr><w:tc><w:p><w:r><w:t>Cell A</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        <w:p><w:r><w:t>After table.</w:t></w:r></w:p>
    "#;
    let sect = letter_sect_pr(
        r#"<w:sectPrChange w:id="2" w:author="ReviewerS" w:date="2026-01-01T00:00:00Z"><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1080" w:right="1080" w:bottom="1080" w:left="1080" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:sectPrChange>"#,
    );
    let docx = build_docx(body, &sect, Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let view = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::CommentsAndFormatting, ..Default::default() };
    let pages = export_pdf_with(&docx, "t04_tbl_sect", view, false);
    let p = &pages[0];
    assert_eq!(p.panes.len(), 1);
    assert_eq!(p.balloons.len(), 2, "must emit balloons for tblPrChange and sectPrChange");
    let pane_text: String = p.pane_chars().iter().map(|c| c.ch).collect();
    assert!(!pane_text.trim().is_empty(), "balloon labels must be non-empty");
}

#[test]
fn t05_none_and_original_suppress_balloons() {
    for (tag, docx) in [("h3_01", h3_01_docx()), ("h3_02", h3_02_docx())] {
        for (mname, mode) in [("none", MarkupDisplayMode::None), ("orig", MarkupDisplayMode::Original)] {
            let view = MarkupView { mode, balloon_mode: BalloonMode::CommentsAndFormatting, ..Default::default() };
            let pages = export_pdf_with(&docx, &format!("t05_{tag}_{mname}"), view, false);
            let p = &pages[0];
            assert!(p.panes.is_empty(), "{tag}/{mname}: must have no markup pane");
            assert!(p.balloons.is_empty(), "{tag}/{mname}: must have 0 balloons");
            let x0 = p.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
            assert!((x0 - 72.0).abs() <= 0.5, "{tag}/{mname}: must stay at 100% scale (x0 ~ 72.0), got {x0}");
        }
    }
}

#[test]
fn t06_comments_only_mode() {
    let view = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::CommentsOnly, ..Default::default() };
    let p1 = &export_pdf_with(&h3_01_docx(), "t06_h3_01", view.clone(), false)[0];
    assert!(p1.panes.is_empty(), "CommentsOnly without comments must not shrink page");
    assert!(p1.balloons.is_empty(), "CommentsOnly without comments must emit 0 balloons");
    let x0 = p1.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!((x0 - 72.0).abs() <= 0.5, "h3_01 in CommentsOnly must keep x0 ~ 72.0, got {x0}");

    let p2 = &export_pdf_with(&h3_02_docx(), "t06_h3_02", view, false)[0];
    assert_eq!(p2.panes.len(), 1, "CommentsOnly with comment must show pane");
    assert_eq!(p2.balloons.len(), 1, "CommentsOnly with comment + rPrChange must emit only the 1 comment balloon");
}

#[test]
fn t07_inline_mode_suppresses_all_balloons() {
    let view = MarkupView { mode: MarkupDisplayMode::All, balloon_mode: BalloonMode::Inline, ..Default::default() };
    let p = &export_pdf_with(&h3_02_docx(), "t07_inline", view, false)[0];
    assert!(p.panes.is_empty(), "Inline mode must not show markup pane");
    assert!(p.balloons.is_empty(), "Inline mode must emit 0 balloons");
    let x0 = p.body_chars().iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!((x0 - 72.0).abs() <= 0.5, "Inline mode must stay at 100% scale (x0 ~ 72.0), got {x0}");
}

#[test]
fn t08_adjacent_rpr_change_merging_and_hidden_reviewer() {
    let body = r#"
        <w:p>
          <w:r>
            <w:rPr><w:b/><w:rPrChange w:id="1" w:author="ShownRev" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>
            <w:t>One </w:t>
          </w:r>
          <w:r>
            <w:rPr><w:b/><w:i/><w:rPrChange w:id="2" w:author="ShownRev" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>
            <w:t>Two </w:t>
          </w:r>
          <w:r>
            <w:rPr><w:b/><w:u w:val="single"/><w:rPrChange w:id="3" w:author="ShownRev" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>
            <w:t>Three</w:t>
          </w:r>
        </w:p>
        <w:p>
          <w:r>
            <w:rPr><w:b/><w:rPrChange w:id="4" w:author="HiddenRev" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>
            <w:t>Hidden reviewer change</w:t>
          </w:r>
        </w:p>
    "#;
    let docx = build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let mut shown = BTreeSet::new();
    shown.insert("ShownRev".to_string());
    let view = MarkupView {
        mode: MarkupDisplayMode::All,
        balloon_mode: BalloonMode::CommentsAndFormatting,
        shown_reviewers: Some(Arc::new(shown)),
        ..Default::default()
    };
    let p = &export_pdf_with(&docx, "t08_merge_hidden", view, false)[0];
    assert_eq!(p.balloons.len(), 1, "3 adjacent ShownRev runs must merge into 1 balloon and HiddenRev must be excluded");
}

// ---------- H3-2: T09..T12 ----------

#[test]
fn t09_h3_04_deleted_page_break_four_modes() {
    let body = r#"
        <w:p><w:r><w:t>Before deleted break.</w:t></w:r><w:del w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:br w:type="page"/></w:r></w:del><w:r><w:t>After deleted break.</w:t></w:r></w:p>
    "#;
    let docx = build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    for (mname, mode, expected) in [
        ("all", MarkupDisplayMode::All, 2),
        ("simple", MarkupDisplayMode::Simple, 1),
        ("none", MarkupDisplayMode::None, 1),
        ("orig", MarkupDisplayMode::Original, 2),
    ] {
        let view = MarkupView { mode, ..Default::default() };
        let pages = export_pdf_with(&docx, &format!("t09_{mname}"), view, false);
        assert_eq!(pages.len(), expected, "h3_04 {mname} expected {expected} page(s), got {}", pages.len());
    }
}

#[test]
fn t10_inserted_page_break_four_modes() {
    let body = r#"
        <w:p><w:r><w:t>Before inserted break.</w:t></w:r><w:ins w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:br w:type="page"/></w:r></w:ins><w:r><w:t>After inserted break.</w:t></w:r></w:p>
    "#;
    let docx = build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    for (mname, mode, expected) in [
        ("all", MarkupDisplayMode::All, 2),
        ("simple", MarkupDisplayMode::Simple, 2),
        ("none", MarkupDisplayMode::None, 2),
        ("orig", MarkupDisplayMode::Original, 1),
    ] {
        let view = MarkupView { mode, ..Default::default() };
        let pages = export_pdf_with(&docx, &format!("t10_{mname}"), view, false);
        assert_eq!(pages.len(), expected, "inserted break {mname} expected {expected} page(s), got {}", pages.len());
    }
}

#[test]
fn t11_deleted_non_text_runs_suppressed_in_none() {
    // 100 pt inline picture = 100 * 12700 = 1_270_000 EMU
    let inline_pic = r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="1270000" cy="1270000"/><wp:docPr id="1" name="Pic1"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Pic1"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#;
    let body = format!(
        r#"
        <w:p>
          <w:r><w:t>Start</w:t></w:r>
          <w:del w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z">
            <w:r><w:tab/></w:r>
            <w:r>{inline_pic}</w:r>
            <w:r><w:br/></w:r>
            <w:r><w:br w:type="column"/></w:r>
          </w:del>
          <w:r><w:t>End</w:t></w:r>
        </w:p>
        <w:p><w:r><w:t>NextPara</w:t></w:r></w:p>
        "#
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, true);
    let all_pages = export_pdf_with(&docx, "t11_all", MarkupView { mode: MarkupDisplayMode::All, ..Default::default() }, false);
    assert!(!all_pages[0].images.is_empty(), "All mode must draw deleted inline picture");

    let none_pages = export_pdf_with(&docx, "t11_none", MarkupView { mode: MarkupDisplayMode::None, ..Default::default() }, false);
    assert_eq!(none_pages.len(), 1, "None mode must suppress deleted column break");
    assert!(none_pages[0].images.is_empty(), "None mode must suppress deleted inline picture");
    let lines = none_pages[0].text_lines();
    assert_eq!(lines.len(), 2, "None mode must collapse first paragraph onto 1 line (plus NextPara): {lines:?}");
    assert_eq!(lines[0].3, "StartEnd");
    let pitch = lines[1].0 - lines[0].0;
    assert!((pitch - 13.5).abs() <= 2.5, "first paragraph height in None mode must shrink to ~14 pt, got {pitch}");
    // Verify no tab gap between trailing 't' of Start and 'E' of End.
    let chars = none_pages[0].body_chars();
    let t_end = chars.iter().filter(|c| c.ch == 't').map(|c| c.rect_pt.x1).last().unwrap();
    let e_start = chars.iter().find(|c| c.ch == 'E').unwrap().rect_pt.x0;
    assert!((e_start - t_end).abs() <= 3.0, "deleted tab must not advance X: t_end={t_end}, e_start={e_start}");
}

#[test]
fn t12_vanish_breaks_and_deleted_comment_range() {
    // (a) vanish PageBreak & Tab
    let body_a = r#"
        <w:p>
          <w:r><w:t>Alpha</w:t></w:r>
          <w:r><w:rPr><w:vanish/></w:rPr><w:tab/></w:r>
          <w:r><w:rPr><w:vanish/></w:rPr><w:br w:type="page"/></w:r>
          <w:r><w:t>Beta</w:t></w:r>
        </w:p>
    "#;
    let docx_a = build_docx(body_a, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages_hidden = export_pdf_with(&docx_a, "t12a_hide", MarkupView::default(), false);
    assert_eq!(pages_hidden.len(), 1, "vanish PageBreak must be suppressed when print_hidden_text=false");
    let pages_shown = export_pdf_with(&docx_a, "t12a_show", MarkupView::default(), true);
    assert_eq!(pages_shown.len(), 2, "vanish PageBreak must take effect when print_hidden_text=true");

    // (b) deleted run containing commentRangeStart/End in None mode
    let body_b = r#"
        <w:p>
          <w:r><w:t>Keep </w:t></w:r>
          <w:del w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z">
            <w:commentRangeStart w:id="0"/>
            <w:r><w:delText>Gone</w:delText></w:r>
            <w:r><w:br w:type="page"/></w:r>
            <w:commentRangeEnd w:id="0"/>
          </w:del>
          <w:r><w:commentReference w:id="0"/></w:r>
          <w:r><w:t>Tail</w:t></w:r>
        </w:p>
    "#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W_NS}"><w:comment w:id="0" w:author="RevA" w:initials="RA" w:date="2026-01-01T00:00:00Z"><w:p><w:r><w:t>Note.</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let docx_b = build_docx(body_b, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), Some(&comments), None, false);
    let pages_none = export_pdf_with(&docx_b, "t12b_none", MarkupView { mode: MarkupDisplayMode::None, ..Default::default() }, false);
    assert_eq!(pages_none.len(), 1, "None mode must suppress deleted break without panicking on comment range");
    let pages_simple = export_pdf_with(&docx_b, "t12b_simple", MarkupView { mode: MarkupDisplayMode::Simple, ..Default::default() }, false);
    assert_eq!(pages_simple.len(), 1, "Simple mode must suppress deleted break and keep comment balloon");
    assert_eq!(pages_simple[0].balloons.len(), 1, "comment balloon must still anchor safely in Simple mode");
}

// ---------- H2-1: T13..T16 ----------

fn tbl_borders_half_pt() -> &'static str {
    r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>"#
}

fn zero_cell_mar() -> &'static str {
    r#"<w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar>"#
}

#[test]
fn t13_h2_01_hidemark_empty_row() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p><w:r><w:t>Text</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:p/></w:tc>
            <w:tc><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
            <w:tc><w:p/></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t13_h2_01", MarkupView::default(), false);
    let ys = pages[0].distinct_hlines_y(100.0);
    assert_eq!(ys.len(), 5, "4-row table must have 5 horizontal border lines, got {ys:?}");
    let row_h: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    assert!((row_h[0] - 13.9).abs() <= 0.6, "row 0 (text+hideMark): {row_h:?}");
    assert!((row_h[1] - 1.2).abs() <= 0.3, "row 1 (all empty+hideMark): {row_h:?}");
    assert!((row_h[2] - 13.9).abs() <= 0.6, "row 2 (empty no hideMark): {row_h:?}");
    assert!((row_h[3] - 13.9).abs() <= 0.6, "row 3 (mixed hideMark): {row_h:?}");
}

#[test]
fn t14_h2_02_hidemark_with_margins() {
    let mar = r#"<w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="60" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar>"#;
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p><w:r><w:t>Top</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="200"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t14_h2_02", MarkupView::default(), false);
    let ys = pages[0].distinct_hlines_y(100.0);
    assert_eq!(ys.len(), 4, "3-row table must have 4 horizontal border lines, got {ys:?}");
    let row_h: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    assert!((row_h[1] - 7.2).abs() <= 0.4, "row 1 (trHeight=15 + 3+3 mar): {row_h:?}");
    assert!((row_h[2] - 16.6).abs() <= 0.4, "row 2 (trHeight=200 + 3+3 mar): {row_h:?}");
}

#[test]
fn t15_hidemark_false_and_multi_para_cell() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark w:val="0"/></w:tcPr><w:p/></w:tc>
            <w:tc><w:tcPr><w:hideMark w:val="false"/></w:tcPr><w:p/></w:tc>
          </w:tr>
          <w:tr><w:trPr><w:trHeight w:val="15"/></w:trPr>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p><w:r><w:t>Line1</w:t></w:r></w:p><w:p/></w:tc>
            <w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pres = ibis_formats::read(&docx).expect("read docx");
    let doc = pres.flow.as_ref().expect("flow doc");
    let Block::Table(tbl) = &doc.body[0] else { panic!("expected table") };
    assert!(!tbl.rows[0].cells[0].hide_mark, "w:val=\"0\" must parse as false");
    assert!(!tbl.rows[0].cells[1].hide_mark, "w:val=\"false\" must parse as false");
    assert!(tbl.rows[1].cells[0].hide_mark, "bare <w:hideMark/> must parse as true");

    let pages = export_pdf_with(&docx, "t15_hidemark_edge", MarkupView::default(), false);
    let ys = pages[0].distinct_hlines_y(100.0);
    assert_eq!(ys.len(), 3, "2-row table must have 3 hlines, got {ys:?}");
    let row_h: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    assert!((row_h[0] - 13.9).abs() <= 0.6, "row 0 (val=0/false) must keep full empty-line height: {row_h:?}");
    assert!((row_h[1] - 13.9).abs() <= 0.6, "row 1 (text + trailing empty para with hideMark) must be 1 line tall: {row_h:?}");
}

#[test]
fn t16_hidemark_save_reload_roundtrip() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>
          <w:tr><w:tc><w:tcPr><w:hideMark/></w:tcPr><w:p/></w:tc></w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let opened = ibis_formats::open(docx.as_slice()).expect("open docx");
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save docx");
    let pkg = Package::open(saved.clone()).expect("open saved pkg");
    let xml = String::from_utf8(pkg.read("word/document.xml").expect("doc xml")).expect("utf8");
    assert!(xml.contains("hideMark"), "saved document.xml must retain <w:hideMark/>");
    let reloaded = ibis_formats::read(&saved).expect("reload saved docx");
    let Block::Table(tbl) = &reloaded.flow.as_ref().expect("flow").body[0] else { panic!("expected table") };
    assert!(tbl.rows[0].cells[0].hide_mark, "reloaded model must preserve hide_mark == true");

    // Also verify diff-save when toggling hide_mark on an edited document.
    let mut edited = opened.presentation.clone();
    if let Some(flow) = &mut edited.flow
        && let Block::Table(t) = &mut Arc::make_mut(flow).body[0]
    {
        t.rows[0].cells[0].hide_mark = false;
    }
    let saved_off = opened.source.save(&edited, SaveOptions::default()).expect("save toggled off");
    let reloaded_off = ibis_formats::read(&saved_off).expect("reload toggled off");
    let Block::Table(tbl_off) = &reloaded_off.flow.as_ref().expect("flow").body[0] else { panic!("expected table") };
    assert!(!tbl_off.rows[0].cells[0].hide_mark, "diff-save must clear <w:hideMark/> when set to false");
}

// ---------- H2-2: T17..T19 ----------

fn nested_72_rows_xml() -> String {
    let mut rows = String::new();
    for i in 0..72 {
        rows.push_str(&format!(
            r#"<w:tr><w:tc><w:p><w:r><w:t>Row{i:02}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    format!(
        r#"<w:tbl><w:tblPr>{borders}{mar}</w:tblPr><w:tblGrid><w:gridCol w:w="8000"/></w:tblGrid>{rows}</w:tbl>"#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    )
}

#[test]
fn t17_h2_03_dangling_vmerge_split() {
    let nested = nested_72_rows_xml();
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid>
          <w:tr>
            <w:tc>
              <w:tcPr><w:vMerge w:val="restart"/></w:tcPr>
              {nested}
              <w:p/>
            </w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t17_h2_03", MarkupView::default(), false);
    assert_eq!(pages.len(), 2, "72-row nested table inside dangling vMerge outer row must split cleanly across 2 pages");
    let p1_lines = pages[0].text_lines();
    let p2_lines = pages[1].text_lines();
    assert!(p1_lines.len() >= 45, "page 1 must place >= 45 rows (not leave blank page), got {}", p1_lines.len());
    let p1_max_y = p1_lines.iter().map(|l| l.1).fold(0.0f32, f32::max);
    let p2_max_y = p2_lines.iter().map(|l| l.1).fold(0.0f32, f32::max);
    assert!(p1_max_y <= 725.0, "page 1 must stay above bottom margin, got {p1_max_y}");
    assert!(p2_max_y <= 725.0, "page 2 must not overflow past bottom margin, got {p2_max_y}");
    let all_text: String = p1_lines.iter().chain(&p2_lines).map(|l| l.3.as_str()).collect();
    for i in 0..72 {
        assert!(all_text.contains(&format!("Row{i:02}")), "Row{i:02} missing across split pages");
    }
}

#[test]
fn t18_real_two_row_vmerge_stays_unsplit() {
    let mut paras = String::new();
    for i in 0..6 {
        paras.push_str(&format!(r#"<w:p><w:r><w:t>MergedLine{i}</w:t></w:r></w:p>"#));
    }
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="8000" w:type="dxa"/><w:tblLayout w:type="fixed"/>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/><w:vMerge w:val="restart"/></w:tcPr>{paras}</w:tc>
            <w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>R0C1</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/><w:vMerge/></w:tcPr><w:p/></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>R1C1</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t18_real_vmerge", MarkupView::default(), false);
    assert_eq!(pages.len(), 1);
    let lines = pages[0].text_lines();
    let all: String = lines.iter().map(|l| l.3.as_str()).collect();
    assert!(all.contains("MergedLine0") && all.contains("MergedLine5") && all.contains("R0C1") && all.contains("R1C1"));
    // Merged column 0 (`x ~ 72..272 pt`) must only have top and bottom borders (no horizontal cut between row 0 and row 1).
    let mut col0_ys: Vec<f32> = pages[0]
        .hlines
        .iter()
        .filter(|r| r.x0 <= 80.0 && r.x1 >= 260.0)
        .map(|r| (r.y0 + r.y1) * 0.5)
        .collect();
    col0_ys.sort_by(|a, b| a.total_cmp(b));
    let mut distinct_col0: Vec<f32> = Vec::new();
    for y in col0_ys {
        if distinct_col0.last().is_none_or(|&prev| (y - prev).abs() > 0.35) {
            distinct_col0.push(y);
        }
    }
    assert_eq!(distinct_col0.len(), 2, "merged col 0 must have top + bottom borders only (no horizontal cut across merged rows), got {distinct_col0:?}");
}

#[test]
fn t19_mixed_vmerge_dangling_final_row() {
    let nested = nested_72_rows_xml();
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid>
          <w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>HeaderMerged</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>
          <w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>{nested}<w:p/></w:tc></w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t19_mixed_vmerge", MarkupView::default(), false);
    assert_eq!(pages.len(), 2, "final row with dangling vMerge must split cleanly across 2 pages");
    assert!(pages[0].text_lines().len() >= 40, "page 1 must carry merged header + >=40 nested rows");
    let p2_all: String = pages[1].text_lines().iter().map(|l| l.3.as_str()).collect();
    assert!(p2_all.contains("Row71"), "last nested row must appear on page 2");
}

// ---------- H2-3: T20..T22 ----------

#[test]
fn t20_h2_05_float_tbl_then_inline_tbl() {
    let mut float_rows = String::new();
    for i in 0..9 {
        float_rows.push_str(&format!(
            r#"<w:tr><w:trPr><w:trHeight w:val="1800" w:hRule="atLeast"/></w:trPr><w:tc><w:p><w:r><w:t>FloatRow{i}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let mut inline_rows = String::new();
    for i in 0..3 {
        inline_rows.push_str(&format!(
            r#"<w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr><w:tc><w:p><w:r><w:t>InlineRow{i}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>
            <w:tblW w:w="9360" w:type="dxa"/>
            <w:tblLayout w:type="fixed"/>
            <w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="margin" w:horzAnchor="margin" w:tblpX="0" w:tblpY="900"/>
            {borders}{mar}
          </w:tblPr>
          <w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
          {float_rows}
        </w:tbl>
        <w:tbl>
          <w:tblPr><w:tblW w:w="9360" w:type="dxa"/><w:tblLayout w:type="fixed"/>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
          {inline_rows}
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let mut pkg = Package::open(build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false)).expect("open");
    pkg.set_bytes(
        "word/settings.xml",
        format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#).into_bytes(),
    );
    let docx = pkg.save(SaveOptions::default()).expect("save");
    let pages = export_pdf_with(&docx, "t20_h2_05", MarkupView::default(), false);
    assert_eq!(pages.len(), 2, "h2_05 must lay out on 2 pages");
    let p1_text: String = pages[0].text_lines().iter().map(|l| l.3.as_str()).collect();
    assert!(p1_text.contains("FloatRow5"), "FloatRow5 must be on page 1");
    assert!(!p1_text.contains("FloatRow6"), "FloatRow6 (atLeast 90pt) must NOT split onto page 1: {p1_text}");

    let p2_lines = pages[1].text_lines();
    let float8_y = p2_lines.iter().find(|l| l.3.contains("FloatRow8")).expect("FloatRow8 on p2").1;
    let inline0_y = p2_lines.iter().find(|l| l.3.contains("InlineRow0")).expect("InlineRow0 on p2").0;
    assert!(
        inline0_y >= 340.0 && inline0_y > float8_y + 40.0,
        "InlineRow0 must sit below FloatRow6..8 (>= 340 pt) with zero overlap: float8_y={float8_y}, inline0_y={inline0_y}"
    );
}

#[test]
fn t21_narrow_float_tbl_and_narrow_inline_tbl_side_by_side() {
    // 180 pt = 3600 twips floating table on left, 200 pt = 4000 twips inline table right after in 468 pt body.
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>
            <w:tblW w:w="3600" w:type="dxa"/>
            <w:tblLayout w:type="fixed"/>
            <w:tblpPr w:leftFromText="0" w:rightFromText="180" w:vertAnchor="margin" w:horzAnchor="margin" w:tblpX="0" w:tblpY="0"/>
            {borders}{mar}
          </w:tblPr>
          <w:tblGrid><w:gridCol w:w="3600"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="1800" w:hRule="atLeast"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="3600" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>LeftFloat</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        <w:tbl>
          <w:tblPr><w:tblW w:w="4000" w:type="dxa"/><w:tblLayout w:type="fixed"/>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>
          <w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>SideInline</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t21_side_by_side", MarkupView::default(), false);
    assert_eq!(pages.len(), 1);
    let chars = pages[0].body_chars();
    let left_x1 = chars.iter().filter(|c| "LeftFloat".contains(c.ch) && c.rect_pt.x0 < 200.0).map(|c| c.rect_pt.x1).fold(0.0f32, f32::max);
    let side_chars: Vec<_> = chars.iter().filter(|c| c.rect_pt.x0 >= 240.0).collect();
    assert!(!side_chars.is_empty(), "SideInline must sit beside LeftFloat in the open right slot");
    let side_y0 = side_chars.iter().map(|c| c.rect_pt.y0).fold(f32::INFINITY, f32::min);
    let side_x0 = side_chars.iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!(side_y0 < 100.0, "SideInline must NOT be pushed down below the 90pt float, got y0={side_y0}");
    assert!(side_x0 > left_x1 + 50.0, "SideInline must sit to the right of the 180pt float: left_x1={left_x1}, side_x0={side_x0}");
}

#[test]
fn t22_huge_trheight_atleast_no_infinite_loop() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="6000"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="15000" w:hRule="atLeast"/></w:trPr><w:tc><w:p><w:r><w:t>TallRow</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t22_huge_atleast", MarkupView::default(), false);
    assert_eq!(pages.len(), 2, "750pt atLeast row on 648pt page must split cleanly into 2 pages without looping");
}

// ---------- H2-4: T23..T25 ----------

#[test]
fn t23_h2_11a_fixed_over_22in_clamped() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>
            <w:tblW w:w="0" w:type="auto"/>
            <w:tblLayout w:type="fixed"/>
            {borders}{mar}
          </w:tblPr>
          <w:tblGrid>
            <w:gridCol w:w="3937"/><w:gridCol w:w="6380"/><w:gridCol w:w="6380"/><w:gridCol w:w="6380"/>
            <w:gridCol w:w="6380"/><w:gridCol w:w="2050"/><w:gridCol w:w="26"/>
          </w:tblGrid>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="3937" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H2</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H3</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H4</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H5</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>H6</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="3937" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D2</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D3</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D4</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D5</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="6380" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D6</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pres = ibis_formats::read(&docx).expect("read h2_11a");
    let Block::Table(tbl) = &pres.flow.as_ref().expect("flow").body[0] else { panic!("expected table") };
    let sum_twips: i64 = tbl.columns.iter().map(|&c| c / 635).sum();
    assert!(sum_twips <= 31_680, "total width must be <= 31,680 twips, got {sum_twips}");
    let last_twips = *tbl.columns.last().unwrap() / 635;
    assert_eq!(last_twips, 26, "last column must clamp to 26 twips, got {last_twips}");

    let pages = export_pdf_with(&docx, "t23_h2_11a", MarkupView::default(), false);
    let ys = pages[0].distinct_hlines_y(100.0);
    assert!(ys.len() >= 3, "must have at least 3 horizontal table lines, got {ys:?}");
    let row0_h = ys[1] - ys[0];
    assert!((row0_h - 27.3).abs() <= 1.2, "H6 wrapped to 2 lines must make row 0 height ~27.3 pt, got {row0_h}");
}

#[test]
fn t24_h2_11b_fixed_under_22in_unchanged() {
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>
            <w:tblW w:w="0" w:type="auto"/>
            <w:tblLayout w:type="fixed"/>
            {borders}{mar}
          </w:tblPr>
          <w:tblGrid>
            <w:gridCol w:w="1500"/><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/><w:gridCol w:w="500"/>
          </w:tblGrid>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A2</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A3</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B2</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B3</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages = export_pdf_with(&docx, "t24_h2_11b", MarkupView::default(), false);
    let xs = pages[0].distinct_vlines_x(8.0);
    assert_eq!(xs.len(), 5, "4-col table must have 5 vertical border lines, got {xs:?}");
    let col_w: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    for (i, &w) in col_w.iter().enumerate() {
        assert!((w - 75.0).abs() <= 0.6, "col {i} expected 75.0 pt, got {w}");
    }
    let ys = pages[0].distinct_hlines_y(50.0);
    let row0_h = ys[1] - ys[0];
    assert!((row0_h - 13.9).abs() <= 0.6, "h2_11b row 0 height expected ~13.9 pt, got {row0_h}");
}

#[test]
fn t25_fixed_over_22in_edge_cases() {
    // (a) Missing tblGrid, tcW sum = 45,000 twips
    let body_a = r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblLayout w:type="fixed"/></w:tblPr>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="15000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="15000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="15000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C2</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
    "#;
    let docx_a = build_docx(body_a, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pres_a = ibis_formats::read(&docx_a).expect("read case a");
    let Block::Table(ta) = &pres_a.flow.as_ref().unwrap().body[0] else { panic!("table") };
    let sum_a: i64 = ta.columns.iter().map(|&c| c / 635).sum();
    assert!(sum_a <= 31_680, "case a sum must be <= 31,680 twips, got {sum_a}");
    assert!(ta.columns.iter().all(|&c| c >= 26 * 635), "all cols must be >= 26 twips: {:?}", ta.columns);

    // (b) tblInd = 5000 + tcW sum = 30,000 = 35,000 > 31,680
    let body_b = r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblInd w:w="5000" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>
          <w:tblGrid><w:gridCol w:w="10000"/><w:gridCol w:w="10000"/><w:gridCol w:w="10000"/></w:tblGrid>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="10000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>I0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="10000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>I1</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="10000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>I2</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
    "#;
    let docx_b = build_docx(body_b, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pres_b = ibis_formats::read(&docx_b).expect("read case b");
    let Block::Table(tb) = &pres_b.flow.as_ref().unwrap().body[0] else { panic!("table") };
    let total_b = tb.indent.max(0) / 635 + tb.columns.iter().map(|&c| c / 635).sum::<i64>();
    assert!(total_b <= 31_680, "indent + sum(cols) must be <= 31,680 twips, got {total_b}");
    assert!(tb.columns.iter().all(|&c| c >= 26 * 635));

    // (c) 0-row table must not panic
    let body_c = r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblLayout w:type="fixed"/></w:tblPr>
          <w:tblGrid><w:gridCol w:w="20000"/><w:gridCol w:w="20000"/></w:tblGrid>
        </w:tbl>
        <w:p><w:r><w:t>AfterEmptyTbl</w:t></w:r></w:p>
    "#;
    let docx_c = build_docx(body_c, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pages_c = export_pdf_with(&docx_c, "t25_zero_rows", MarkupView::default(), false);
    assert_eq!(pages_c.len(), 1);
}

// ---------- Non-regression: T26..T28 ----------

#[test]
fn t26_h3_03_and_h3_07_non_regression() {
    // h3_03: deleted paragraph mark
    let body_03 = r#"
        <w:p><w:pPr><w:rPr><w:del w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>First</w:t></w:r></w:p>
        <w:p><w:r><w:t>Second</w:t></w:r></w:p>
        <w:p><w:r><w:t>Third</w:t></w:r></w:p>
    "#;
    let docx_03 = build_docx(body_03, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let p_all = export_pdf_with(&docx_03, "t26_h3_03_all", MarkupView { mode: MarkupDisplayMode::All, ..Default::default() }, false);
    assert_eq!(p_all[0].text_lines().len(), 3, "h3_03 All must keep 3 lines");
    let p_none = export_pdf_with(&docx_03, "t26_h3_03_none", MarkupView { mode: MarkupDisplayMode::None, ..Default::default() }, false);
    assert_eq!(p_none[0].text_lines().len(), 2, "h3_03 None must join deleted paragraph mark into 2 lines");

    // h3_07: tblGridChange keeps current tcW [100, 120] pt
    let body_07 = format!(
        r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblLayout w:type="fixed"/>{borders}{mar}</w:tblPr>
          <w:tblGrid>
            <w:gridCol w:w="2000"/><w:gridCol w:w="1500"/>
            <w:tblGridChange w:id="1"><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/></w:tblGrid></w:tblGridChange>
          </w:tblGrid>
          <w:tr>
            <w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>G0</w:t></w:r></w:p></w:tc>
            <w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>G1</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx_07 = build_docx(&body_07, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let p07 = &export_pdf_with(&docx_07, "t26_h3_07", MarkupView::default(), false)[0];
    let xs: Vec<f32> = p07.distinct_vlines_x(8.0).into_iter().filter(|&x| x >= 60.0).collect();
    assert_eq!(xs.len(), 3, "h3_07 must have 3 table vlines (excluding left-margin revision bar), got {xs:?}");
    assert!(((xs[1] - xs[0]) - 100.0).abs() <= 0.5, "col 0 expected 100 pt: {xs:?}");
    assert!(((xs[2] - xs[1]) - 120.0).abs() <= 0.5, "col 1 expected 120 pt: {xs:?}");
}

#[test]
fn t27_h3_05_h3_06_h3_08_non_regression() {
    // h3_05 & h3_06: trPr del/ins + moveFrom/moveTo
    let body_56 = r#"
        <w:p>
          <w:moveFrom w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:t>MovedOld</w:t></w:r></w:moveFrom>
          <w:moveTo w:id="2" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:t>MovedNew</w:t></w:r></w:moveTo>
        </w:p>
        <w:tbl>
          <w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>
          <w:tr><w:trPr><w:del w:id="3" w:author="RevA" w:date="2026-01-01T00:00:00Z"/></w:trPr><w:tc><w:p><w:r><w:t>DelRow</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:trPr><w:ins w:id="4" w:author="RevB" w:date="2026-01-01T00:00:00Z"/></w:trPr><w:tc><w:p><w:r><w:t>InsRow</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
    "#;
    let docx_56 = build_docx(body_56, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let p56 = &export_pdf_with(&docx_56, "t27_h3_05_06", MarkupView::default(), false)[0];
    let lines = p56.text_lines();
    assert_eq!(lines.len(), 3, "moveFrom/moveTo + DelRow + InsRow must render cleanly");

    // h3_08: tall header with deleted paragraphs pushes body down
    let hdr = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}">
          <w:p><w:r><w:t>HdrLine1</w:t></w:r></w:p>
          <w:p><w:del w:id="1" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>HdrDel1</w:delText></w:r></w:del></w:p>
          <w:p><w:del w:id="2" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>HdrDel2</w:delText></w:r></w:del></w:p>
          <w:p><w:del w:id="3" w:author="RevA" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>HdrDel3</w:delText></w:r></w:del></w:p>
          <w:p><w:r><w:t>HdrLine5</w:t></w:r></w:p>
        </w:hdr>"#
    );
    let body_08 = r#"<w:p><w:r><w:t>BodyStart</w:t></w:r></w:p>"#;
    let sect_08 = letter_sect_pr(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>"#);
    let docx_08 = build_docx(body_08, &sect_08, Some(&single_spaced_styles("Calibri", 22)), None, Some(&hdr), false);
    let p08 = &export_pdf_with(&docx_08, "t27_h3_08", MarkupView::default(), false)[0];
    let body_line = p08.text_lines().into_iter().find(|l| l.3.contains("BodyStart")).expect("BodyStart");
    assert!(body_line.0 >= 98.0, "5-line header with deleted paras must push body down past 72pt margin: got {}", body_line.0);
}

#[test]
fn t28_h2_06_to_h2_10_non_regression() {
    // Combined regression check for 3-row vMerge height distribution (h2_06), exact/atLeast trHeight (h2_08),
    // and nested tblCellSpacing (h2_10).
    let body = format!(
        r#"
        <w:tbl>
          <w:tblPr>{borders}{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>
          <w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>One</w:t></w:r></w:p><w:p><w:r><w:t>Two</w:t></w:r></w:p><w:p><w:r><w:t>Three</w:t></w:r></w:p><w:p><w:r><w:t>Four</w:t></w:r></w:p><w:p><w:r><w:t>Five</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>R0</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>R1</w:t></w:r></w:p></w:tc></w:tr>
          <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>R2</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        <w:p/>
        <w:tbl>
          <w:tblPr>{borders}<w:tblCellSpacing w:w="40" w:type="dxa"/>{mar}</w:tblPr>
          <w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>
          <w:tr><w:trPr><w:trHeight w:val="400" w:hRule="exact"/></w:trPr><w:tc><w:p><w:r><w:t>ExactSpaced</w:t></w:r></w:p></w:tc></w:tr>
        </w:tbl>
        "#,
        borders = tbl_borders_half_pt(),
        mar = zero_cell_mar(),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
    let pres = ibis_formats::read(&docx).expect("read t28");
    let Block::Table(t2) = &pres.flow.as_ref().unwrap().body[2] else { panic!("second table") };
    assert_eq!(t2.cell_spacing, Some(40 * EMU_PER_POINT / 20));
    let pages = export_pdf_with(&docx, "t28_regress", MarkupView::default(), false);
    assert_eq!(pages.len(), 1);
    let text: String = pages[0].text_lines().into_iter().map(|l| l.3).collect();
    assert!(text.contains("Five") && text.contains("R2") && text.contains("ExactSpaced"));
}

// ---------- Phase H2 single-doc regression fixes: T29..T30 ----------

#[test]
fn t29_split_row_trheight_atleast_enforced_on_continuation() {
    // Word 365 COM probes `p1a` (plain) and `p1b` (`hideMark` + 36pt empty mark):
    // When a splittable row with `trHeight val="720"` (36.0 pt, atLeast) and 0.5 pt borders
    // splits across pages leaving 1-2 short lines (< 36.5 pt) on page 2, Word 365 enforces
    // the 36.5 pt minimum height on the page 2 continuation chunk as well.
    let filler: String = (1..=44)
        .map(|i| format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Filler {i:02}</w:t></w:r></w:p>"#))
        .collect();
    for (tag, hide_mark, tail_lines) in [("p1a_plain", false, 5), ("p1b_hidemark", true, 6)] {
        let cell_ps: String = (1..=tail_lines)
            .map(|i| format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>SplitLine {i:02}</w:t></w:r></w:p>"#))
            .collect();
        let right_cell = if hide_mark {
            r#"<w:tc><w:tcPr><w:tcW w:w="2500" w:type="dxa"/><w:hideMark/></w:tcPr><w:p><w:pPr><w:rPr><w:sz w:val="72"/></w:rPr></w:pPr></w:p></w:tc>"#
        } else {
            r#"<w:tc><w:tcPr><w:tcW w:w="2500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc>"#
        };
        let body = format!(
            r#"
            {filler}
            <w:tbl>
              <w:tblPr><w:tblW w:w="7000" w:type="dxa"/>{borders}{mar}</w:tblPr>
              <w:tblGrid><w:gridCol w:w="4500"/><w:gridCol w:w="2500"/></w:tblGrid>
              <w:tr>
                <w:trPr><w:trHeight w:val="720" w:hRule="atLeast"/></w:trPr>
                <w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr>{cell_ps}</w:tc>
                {right_cell}
              </w:tr>
              <w:tr>
                <w:trPr><w:trHeight w:val="360" w:hRule="atLeast"/></w:trPr>
                <w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>AfterSplit</w:t></w:r></w:p></w:tc>
                <w:tc><w:tcPr><w:tcW w:w="2500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Tail</w:t></w:r></w:p></w:tc>
              </w:tr>
            </w:tbl>
            "#,
            borders = tbl_borders_half_pt(),
            mar = zero_cell_mar(),
        );
        let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 22)), None, None, false);
        let pages = export_pdf_with(&docx, &format!("t29_{tag}"), MarkupView::default(), false);
        assert_eq!(pages.len(), 2, "{tag}: expected 2 pages, got {}", pages.len());
        let ys = pages[1].distinct_hlines_y(100.0);
        assert!(ys.len() >= 3, "{tag}: expected >= 3 hlines on page 2, got {ys:?}");
        let cont_h = ys[1] - ys[0];
        // Word 365 COM measured 36.50 pt on both `p1a` and `p1b`.
        assert!((cont_h - 36.5).abs() <= 0.6, "{tag}: page-2 continuation row must enforce trHeight atLeast (~36.5 pt), got {cont_h:.2} pt (ys={ys:?})");
    }
}

#[test]
fn t30_styled_external_leading_matches_bold_italic_face() {
    // Word 365 COM probe `p2_bold_ext_leading`:
    // `Arial Narrow` has distinct `usWinAscent` and `external_leading` across its 4 faces
    // (Reg 2319+31, Bold 2341+9, Italic 2304+46, BI 2350+0 = 2350/2048 = 11.4746 pt at 10 pt).
    // Mixing Bold's `usWinAscent` with Regular's `external_leading` inflated every Bold line by
    // +0.107 pt (and Bold Italic by +0.151 pt), spilling tight 1-page tables onto a blank page 2.
    let make_para = |label: &str, bold: bool, italic: bool| {
        let mut rpr = r#"<w:rFonts w:ascii="Arial Narrow" w:hAnsi="Arial Narrow" w:cs="Arial Narrow"/>"#.to_string();
        if bold {
            rpr.push_str("<w:b/>");
        }
        if italic {
            rpr.push_str("<w:i/>");
        }
        rpr.push_str(r#"<w:sz w:val="20"/><w:szCs w:val="20"/>"#);
        let mut runs = String::new();
        for i in 1..=8 {
            if i > 1 {
                runs.push_str("<w:br/>");
            }
            runs.push_str(&format!("<w:t>{label}_{i:02} Sample</w:t>"));
        }
        format!(
            r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:rPr>{rpr}</w:rPr>{runs}</w:r></w:p>"#
        )
    };
    let body = format!(
        "{}{}{}{}",
        make_para("REG", false, false),
        make_para("BLD", true, false),
        make_para("ITL", false, true),
        make_para("BIT", true, true),
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Arial Narrow", 20)), None, None, false);
    let pages = export_pdf_with(&docx, "t30_styled_ext_leading", MarkupView::default(), false);
    assert_eq!(pages.len(), 1);
    let lines = pages[0].text_lines();
    let avg_pitch = |prefix: &str| -> f32 {
        let ys: Vec<f32> = lines.iter().filter(|l| l.3.starts_with(prefix)).map(|l| l.0).collect();
        assert_eq!(ys.len(), 8, "expected 8 lines for {prefix}, got {}", ys.len());
        (ys[7] - ys[0]) / 7.0
    };
    let p_reg = avg_pitch("REG_");
    let p_bld = avg_pitch("BLD_");
    let p_itl = avg_pitch("ITL_");
    let p_bit = avg_pitch("BIT_");
    assert!(
        (p_bld - p_reg).abs() <= 0.12 && (p_itl - p_reg).abs() <= 0.12 && (p_bit - p_reg).abs() <= 0.12,
        "Arial Narrow line pitch must match across styles (no Regular ext-leading bleed): reg={p_reg:.3}, bld={p_bld:.3}, itl={p_itl:.3}, bi={p_bit:.3}"
    );
    #[cfg(windows)]
    {
        // On Windows where Arial Narrow is installed, Word 365 COM measured 11.47 pt for all 4 faces.
        for (tag, p) in [("reg", p_reg), ("bld", p_bld), ("itl", p_itl), ("bi", p_bit)] {
            assert!((p - 11.475).abs() <= 0.15, "Windows Word 365 Arial Narrow 10pt {tag} pitch expected ~11.475 pt, got {p:.3} pt");
        }
    }
}
