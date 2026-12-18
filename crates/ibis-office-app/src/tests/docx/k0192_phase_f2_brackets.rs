// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase F2: PDF comment `[ ]` brackets + 2-segment dashed connectors (F2-D1)
//! and `compatibilityMode <= 14` floating-table chunk bottom limit (F2-D2).
//! Independent test design: `tasks/doc/test-design/K0192-phase-f2-comment-brackets-and-d9b54.md` (R01-R09, D1-D4, T01-T17).
//!
//! Every fixture is a synthetic in-memory OOXML document with invented English text (zero corpus/personal data).
//! Set `IBIS_K0192_PHASE_F2_WORD_PDFS=<dir>` (root holding `out_c/`, `out_t/`, `out_t3/`, `out_t4/` Word 365 COM PDFs)
//! to execute T17 automatic comparison against the 17 Word 365 COM truth PDFs.

use std::sync::Arc;

use crate::export::{Format, Options, export};
use ibis_office_docx::flow_layout::{self, Item, MarkupDisplayMode, MarkupView};
use ibis_office_pdf::ibis_pdf::scene::PathCmd;
use ibis_office_pdf::ibis_pdf::{CosObj, DisplayCmd, ObjectId, PdfContainer, PdfRect};
use ibis_office_render::shape_view::hsla;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Clone, Debug)]
struct PdfStroke {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    color: [u8; 4],
}

#[derive(Clone, Debug)]
struct PdfBox {
    rect: PdfRect,
    fill: Option<[u8; 4]>,
    stroke: Option<[u8; 4]>,
}

struct PdfPage {
    panes: Vec<PdfRect>,
    boxes: Vec<PdfBox>,
    highlights: Vec<(PdfRect, [u8; 4])>,
    strokes: Vec<PdfStroke>,
    hlines: Vec<PdfRect>,
    dash_operator_count: usize,
}

fn is_grey_pane(rgba: Option<[u8; 4]>) -> bool {
    rgba.is_some_and(|c| c[3] > 0 && (240..=244).contains(&c[0]) && (240..=244).contains(&c[1]) && (240..=244).contains(&c[2]))
}

fn color_near(actual: [u8; 4], rgb: u32, tol: u8) -> bool {
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    actual[0].abs_diff(r) <= tol && actual[1].abs_diff(g) <= tol && actual[2].abs_diff(b) <= tol
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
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
    let text = String::from_utf8_lossy(&raw);
    // Non-empty PDF dash operator `[a b]0 d` or `[a b] 0 d` (krilla omits spaces around brackets; solid `[] 0 d` does not count).
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b']') {
                let inner = &bytes[i + 1..i + 1 + rel_end];
                let after = &bytes[i + 2 + rel_end..];
                let trimmed_inner = inner.iter().any(|b| b.is_ascii_digit());
                // Match `<optional space><phase digits/dot><space>d<delimiter>`
                let after_ws = after.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(after.len());
                let rest = &after[after_ws..];
                let num_end = rest.iter().position(|b| !(b.is_ascii_digit() || *b == b'.')).unwrap_or(rest.len());
                if trimmed_inner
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
        }
        i += 1;
    }
    count
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPage> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for (page_index, page_info) in page_list.iter().enumerate() {
        let dash_operator_count = count_dash_operators_in_page(&mut container, page_info.object_id);
        let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut panes = Vec::new();
        let mut boxes = Vec::new();
        let mut highlights = Vec::new();
        let mut strokes = Vec::new();
        let mut hlines = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                    if is_grey_pane(*fill_rgba) && r.height() > 100.0 && r.width() > 30.0 {
                        panes.push(r);
                    } else if let Some(c) = *fill_rgba {
                        if r.width() >= 2.0 && r.height() >= 3.0 && r.height() <= 40.0 && c[3] > 0 && !(c[0] > 252 && c[1] > 252 && c[2] > 252) {
                            highlights.push((r, c));
                        } else if r.width() > 50.0 && r.height() < 3.0 {
                            hlines.push(r);
                        }
                    }
                }
                DisplayCmd::DrawPath { bounds, commands, fill_rgba, stroke_rgba, stroke_width, .. } => {
                    let r = PdfRect { x0: bounds.x0.min(bounds.x1), y0: bounds.y0.min(bounds.y1), x1: bounds.x0.max(bounds.x1), y1: bounds.y0.max(bounds.y1) };
                    if is_grey_pane(*fill_rgba) && r.height() > 100.0 && r.width() > 30.0 {
                        panes.push(r);
                    } else {
                        if r.width() >= 50.0 && r.height() >= 8.0 && (fill_rgba.is_some() || stroke_rgba.is_some()) {
                            boxes.push(PdfBox { rect: r, fill: *fill_rgba, stroke: *stroke_rgba });
                        }
                        if let Some(c) = *fill_rgba
                            && r.width() >= 2.0
                            && r.height() >= 3.0
                            && r.height() <= 40.0
                            && stroke_rgba.is_none()
                            && !(c[0] > 252 && c[1] > 252 && c[2] > 252)
                        {
                            highlights.push((r, c));
                        }
                        if r.width() > 50.0 && r.height() < 3.0 && fill_rgba.is_some() {
                            hlines.push(r);
                        }
                        if let Some(sc) = *stroke_rgba
                            && fill_rgba.is_none()
                        {
                            // Extract MoveTo -> LineTo segments.
                            let mut cur: Option<(f32, f32)> = None;
                            for c in commands {
                                match *c {
                                    PathCmd::MoveTo(x, y) => cur = Some((x, y)),
                                    PathCmd::LineTo(x, y) => {
                                        if let Some((cx, cy)) = cur {
                                            strokes.push(PdfStroke { x0: cx, y0: cy, x1: x, y1: y, width: *stroke_width, color: sc });
                                        }
                                        cur = Some((x, y));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        pages.push(PdfPage { panes, boxes, highlights, strokes, hlines, dash_operator_count });
    }
    pages
}

fn pane_balloons(page: &PdfPage) -> Vec<PdfBox> {
    let Some(pane) = page.panes.first() else { return Vec::new() };
    let mut out: Vec<PdfBox> = Vec::new();
    for b in &page.boxes {
        if b.rect.x0 >= pane.x0 - 1.0 && b.rect.x1 <= pane.x1 + 2.0 && b.rect.width() >= 80.0 && b.rect.height() >= 8.0 {
            if let Some(prev) = out.iter_mut().find(|p| near(p.rect.y0, b.rect.y0, 0.8) && near(p.rect.y1, b.rect.y1, 0.8)) {
                if prev.fill.is_none() {
                    prev.fill = b.fill;
                }
                if prev.stroke.is_none() {
                    prev.stroke = b.stroke;
                }
            } else {
                out.push(b.clone());
            }
        }
    }
    out.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0));
    out
}

fn export_pdf_bytes_mode(docx_bytes: &[u8], tag: &str, print_markup: bool) -> (Vec<u8>, Vec<PdfPage>) {
    let presentation = ibis_formats::read(docx_bytes).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_pf2_{tag}_{}", if print_markup { "mk" } else { "clean" }));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: tag.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{tag}.docx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup,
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
        handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("export synthetic docx to PDF");
    let pdf = std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read exported PDF");
    let pages = read_pdf(&pdf);
    (pdf, pages)
}

fn layout_with_mode(docx_bytes: &[u8], mode: MarkupDisplayMode, mut view: MarkupView, print: bool, print_markup: bool) -> Arc<flow_layout::Pagination> {
    let presentation = ibis_formats::read(docx_bytes).expect("read synthetic docx");
    let flow = presentation.flow.as_ref().expect("flow document");
    view.mode = mode;
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let res = cx.update(|app| {
        let mut r = crate::render::shape_view::Resources::new(&presentation, app);
        r.markup_view = view;
        r.print = print;
        r.print_markup = print_markup;
        r.preload.wait_all();
        r
    });
    flow_layout::pages(flow, &res)
}

fn first_page_table_bottom_layout(pag: &flow_layout::Pagination) -> f32 {
    pag.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Cell { y, h, .. } => Some(*y + *h),
            Item::Rect { y, h, w, .. } if *w > 50.0 && *h < 3.0 => Some(*y + *h),
            _ => None,
        })
        .fold(0.0f32, f32::max)
}

fn page_table_bottom_pdf(page: &PdfPage) -> f32 {
    page.hlines.iter().map(|r| r.y1).fold(0.0f32, f32::max)
}

fn assert_all_items_finite(pag: &flow_layout::Pagination, label: &str) {
    for (pi, page) in pag.pages.iter().enumerate() {
        for it in &page.items {
            match it {
                Item::Stroke { x, y, x2, y2, w, .. } | Item::DashedStroke { x, y, x2, y2, w, .. } => {
                    assert!(
                        x.is_finite() && y.is_finite() && x2.is_finite() && y2.is_finite() && w.is_finite() && *w > 0.0,
                        "{label} p{pi}: invalid stroke ({x},{y})->({x2},{y2}) w={w}"
                    );
                }
                Item::Rect { x, y, w, h, .. } | Item::RoundBox { x, y, w, h, .. } => {
                    assert!(
                        x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite(),
                        "{label} p{pi}: non-finite box ({x},{y},{w},{h})"
                    );
                }
                _ => {}
            }
        }
    }
}

// =========================================================================
// Synthetic OOXML builders (100% fictional English text)
// =========================================================================

#[derive(Default)]
struct DocxParts {
    body: String,
    styles: Option<String>,
    settings: Option<String>,
    comments: Option<String>,
    comments_ext: Option<String>,
    footer1: Option<String>,
}

const BASIC_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#;

const D9_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:eastAsia="Calibri" w:hAnsi="Calibri" w:cs="Times New Roman"/></w:rPr></w:rPrDefault>
    <w:pPrDefault/>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:pPr><w:spacing w:after="200" w:line="276" w:lineRule="auto"/></w:pPr>
    <w:rPr><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>
  </w:style>
  <w:style w:type="table" w:default="1" w:styleId="TableNormal">
    <w:name w:val="Normal Table"/>
    <w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr>
  </w:style>
  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CustomBody">
    <w:name w:val="CustomBody"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>
    <w:rPr><w:rFonts w:ascii="Times New Roman" w:eastAsia="Times New Roman" w:hAnsi="Times New Roman"/><w:b/><w:sz w:val="24"/><w:szCs w:val="20"/></w:rPr>
  </w:style>
</w:styles>"#;

const BORDERS: &str = r#"<w:tblBorders>
  <w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>
  <w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>
  <w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>
  <w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>
  <w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/>
  <w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/>
</w:tblBorders>"#;

const ARIAL10_RPR: &str = r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="20"/><w:szCs w:val="20"/>"#;
const ARIAL11_RPR: &str = r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:b w:val="0"/><w:sz w:val="22"/><w:szCs w:val="22"/>"#;
const ARIAL_BOLD_RPR: &str = r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:b/>"#;

fn letter_sect_pr() -> &'static str {
    r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#
}

fn a4_land_sect_pr(bottom_tw: i32, with_footer: bool) -> String {
    let ftr = if with_footer { r#"<w:footerReference w:type="default" r:id="rIdFtr1"/>"# } else { "" };
    format!(
        r#"<w:sectPr>{ftr}<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="709" w:right="1440" w:bottom="{bottom_tw}" w:left="1440" w:header="709" w:footer="709" w:gutter="0"/><w:cols w:space="708"/><w:docGrid w:linePitch="360"/></w:sectPr>"#
    )
}

fn settings_with_compat(mode: Option<u32>) -> String {
    match mode {
        Some(m) => format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  <w:compat>
    <w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{m}"/>
    <w:compatSetting w:name="overrideTableStyleFontSizeAndJustification" w:uri="http://schemas.microsoft.com/office/word" w:val="1"/>
  </w:compat>
</w:settings>"#
        ),
        None => format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"/>"#),
    }
}

fn make_comments(entries: &[(u32, &str, &str, &str, &str)]) -> String {
    let mut parts = String::new();
    for &(id, author, initials, para_id, text) in entries {
        parts.push_str(&format!(
            r#"<w:comment w:id="{id}" w:author="{author}" w:date="2026-12-14T00:00:00Z" w:initials="{initials}"><w:p w14:paraId="{para_id}"><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#
        ));
    }
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W_NS}" xmlns:w14="{W14_NS}">{parts}</w:comments>"#)
}

fn make_comments_ext(entries: &[(&str, Option<&str>, u8)]) -> String {
    let mut parts = String::new();
    for &(para_id, parent, done) in entries {
        let pattr = parent.map_or(String::new(), |p| format!(r#" w15:paraIdParent="{p}""#));
        parts.push_str(&format!(r#"<w15:commentEx w15:paraId="{para_id}"{pattr} w15:done="{done}"/>"#));
    }
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:commentsEx xmlns:w15="{W15_NS}">{parts}</w15:commentsEx>"#)
}

fn build_docx(parts: &DocxParts) -> Vec<u8> {
    let mut overrides = vec![
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
        r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
        r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
    ];
    let mut rels = vec![
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
    ];
    if parts.comments.is_some() {
        overrides.push(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#);
        rels.push(r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>"#);
    }
    if parts.comments_ext.is_some() {
        overrides.push(r#"<Override PartName="/word/commentsExtended.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml"/>"#);
        rels.push(r#"<Relationship Id="rId4" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#);
    }
    if parts.footer1.is_some() {
        overrides.push(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
        rels.push(r#"<Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#);
    }
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{}</Types>"#,
        overrides.join("")
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
        rels.join("")
    );
    let styles = parts.styles.as_deref().unwrap_or(BASIC_STYLES);
    let settings = parts.settings.clone().unwrap_or_else(|| settings_with_compat(Some(15)));
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:w14="{W14_NS}"><w:body>{}</w:body></w:document>"#,
        parts.body
    );
    let mut writer = ZipWriter::new();
    let mut add = |name: &str, data: &str| writer.add(name, EntryMeta::default(), data.as_bytes()).expect("zip add");
    add("[Content_Types].xml", &ct);
    add("_rels/.rels", root_rels);
    add("word/_rels/document.xml.rels", &doc_rels);
    add("word/styles.xml", styles);
    add("word/settings.xml", &settings);
    add("word/document.xml", &document);
    if let Some(c) = &parts.comments {
        add("word/comments.xml", c);
    }
    if let Some(ce) = &parts.comments_ext {
        add("word/commentsExtended.xml", ce);
    }
    if let Some(f) = &parts.footer1 {
        add("word/footer1.xml", f);
    }
    writer.finish().expect("finish zip")
}

fn two_line_footer_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{W_NS}"><w:p><w:pPr><w:jc w:val="right"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Footer Line One</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:p></w:ftr>"#
    )
}

fn tall_footer_xml(lines: usize) -> String {
    let ps: String = (1..=lines)
        .map(|i| format!(r#"<w:p><w:pPr><w:jc w:val="right"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>TallFooter {i}</w:t></w:r></w:p>"#))
        .collect();
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{W_NS}">{ps}</w:ftr>"#)
}

fn cell_p(text: Option<&str>, ppr_inner: &str, run_rpr: &str) -> String {
    match text {
        None => format!("<w:p><w:pPr>{ppr_inner}</w:pPr></w:p>"),
        Some(t) => {
            let rpr = if run_rpr.is_empty() { String::new() } else { format!("<w:rPr>{run_rpr}</w:rPr>") };
            format!("<w:p><w:pPr>{ppr_inner}</w:pPr><w:r>{rpr}<w:t>{t}</w:t></w:r></w:p>")
        }
    }
}

fn fixture_pf2_c01() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Alpha prefix </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>TargetWord</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> omega suffix.</w:t></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "10000001", "Single active note.")])),
        ..Default::default()
    })
}

fn fixture_pf2_c02() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Line one </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>ActiveSpan</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Line two </w:t></w:r><w:commentRangeStart w:id="1"/><w:r><w:t>ResolvedSpan</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[
            (0, "Alice Reviewer", "AR", "20000001", "Open comment."),
            (1, "Alice Reviewer", "AR", "20000002", "Resolved comment."),
        ])),
        comments_ext: Some(make_comments_ext(&[("20000001", None, 0), ("20000002", None, 1)])),
        ..Default::default()
    })
}

fn fixture_pf2_c03() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Start </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>FirstHit</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> middle gap </w:t></w:r><w:commentRangeStart w:id="1"/><w:r><w:t>SecondHit</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:r><w:t xml:space="preserve"> end.</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Below line </w:t></w:r><w:commentRangeStart w:id="2"/><w:r><w:t>ThirdHit</w:t></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[
            (0, "Alice Reviewer", "AR", "30000001", "First note pushing second down with enough text to wrap onto two lines easily in the pane."),
            (1, "Bob Reviewer", "BR", "30000002", "Second note on same line pushed below."),
            (2, "Carol Reviewer", "CR", "30000003", "Third note on line two."),
        ])),
        ..Default::default()
    })
}

fn fixture_pf2_c04() -> Vec<u8> {
    let long_words: String = (1..30).map(|i| format!("word{i:02}")).collect::<Vec<_>>().join(" ");
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Intro </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>{long_words}</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Para A start </w:t></w:r><w:commentRangeStart w:id="1"/><w:r><w:t>cross para one</w:t></w:r></w:p><w:p><w:r><w:t>cross para two</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/><w:t xml:space="preserve"> after.</w:t></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[
            (0, "Alice Reviewer", "AR", "40000001", "Wrapped multiline range."),
            (1, "Bob Reviewer", "BR", "40000002", "Multi-paragraph range."),
        ])),
        ..Default::default()
    })
}

fn fixture_pf2_c05() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="7200" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="3600"/><w:gridCol w:w="3600"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3600" w:type="dxa"/></w:tcPr><w:p><w:r><w:t xml:space="preserve">CellA </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>LeftCellHit</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="3600" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>CellB plain</w:t></w:r></w:p></w:tc></w:tr></w:tbl>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "50000001", "Table cell comment.")])),
        ..Default::default()
    })
}

fn fixture_pf2_c06() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Thread </w:t></w:r><w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/><w:r><w:t>SharedPhrase</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:r><w:t xml:space="preserve"> tail.</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Point anchor here</w:t></w:r><w:commentRangeStart w:id="2"/><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r><w:r><w:t xml:space="preserve"> after point.</w:t></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[
            (0, "Alice Reviewer", "AR", "60000001", "Parent thread note."),
            (1, "Bob Reviewer", "BR", "60000002", "Reply note."),
            (2, "Carol Reviewer", "CR", "60000003", "Point comment."),
        ])),
        comments_ext: Some(make_comments_ext(&[
            ("60000001", None, 0),
            ("60000002", Some("60000001"), 0),
            ("60000003", None, 0),
        ])),
        ..Default::default()
    })
}

fn fixture_pf2_c07() -> Vec<u8> {
    build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Before </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve">OuterLeft </w:t></w:r><w:commentRangeStart w:id="1"/><w:r><w:t>InnerShared</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:r><w:t xml:space="preserve"> OuterRight</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> After.</w:t></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[
            (0, "Alice Reviewer", "AR", "70000001", "Outer range comment."),
            (1, "Bob Reviewer", "BR", "70000002", "Inner nested comment."),
        ])),
        ..Default::default()
    })
}

fn fixture_tall_float_sweep(tblp_y_pt: f32, bottom_tw: i32, footer: Option<String>, compat: Option<u32>, row1_lines: usize) -> Vec<u8> {
    let row0 = r#"<w:tr><w:trPr><w:trHeight w:val="6000" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="14283" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Spacer300pt</w:t></w:r></w:p></w:tc></w:tr>"#;
    let row1_ps: String = (1..=row1_lines)
        .map(|i| cell_p(Some(&format!("SplitLine {i:02}")), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR))
        .collect();
    let row1 = format!(r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="14283" w:type="dxa"/></w:tcPr>{row1_ps}</w:tc></w:tr>"#);
    let tblp_y_tw = (tblp_y_pt * 20.0).round() as i32;
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpY="{tblp_y_tw}"/><w:tblW w:w="14283" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="14283"/></w:tblGrid>{row0}{row1}</w:tbl><w:p><w:r><w:t>After</w:t></w:r></w:p>{}"#,
        a4_land_sect_pr(bottom_tw, footer.is_some())
    );
    build_docx(&DocxParts {
        body,
        styles: Some(D9_STYLES.into()),
        settings: Some(settings_with_compat(compat)),
        footer1: footer,
        ..Default::default()
    })
}

fn fixture_s05_or_s06(compat: u32) -> Vec<u8> {
    let row0 = r#"<w:tr><w:trPr><w:trHeight w:val="8000" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="14283" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>TopSpacer400pt</w:t></w:r></w:p></w:tc></w:tr>"#;
    let row_a = format!(
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="14283" w:type="dxa"/></w:tcPr>{}{}</w:tc></w:tr>"#,
        cell_p(Some("Final visible line"), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="240"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
        cell_p(None, &format!(r#"<w:spacing w:after="0"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ""),
    );
    let tblp_y_tw = ((526.5f32 - 400.0 - 38.42) * 20.0).round() as i32;
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpY="{tblp_y_tw}"/><w:tblW w:w="14283" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="14283"/></w:tblGrid>{row0}{row_a}</w:tbl><w:p><w:r><w:t>After</w:t></w:r></w:p>{}"#,
        a4_land_sect_pr(1440, true)
    );
    build_docx(&DocxParts {
        body,
        styles: Some(D9_STYLES.into()),
        settings: Some(settings_with_compat(Some(compat))),
        footer1: Some(two_line_footer_xml()),
        ..Default::default()
    })
}

fn fixture_pf2_t05(compat: Option<u32>) -> Vec<u8> {
    let make_tbl = |rows: &str| {
        format!(
            r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpY="1651"/><w:tblW w:w="14283" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="7141"/><w:gridCol w:w="7142"/></w:tblGrid>{rows}</w:tbl>"#
        )
    };
    let span2 = |content: &str, extra: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="14283" w:type="dxa"/><w:gridSpan w:val="2"/>{extra}</w:tcPr>{content}</w:tc>"#);
    let half = |w: u32, content: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/><w:hideMark/></w:tcPr>{content}</w:tc>"#);
    let lorem_200 = "Fictional summary text describing synthetic table row layout measurements across multiple wrapped lines in an A4 landscape table cell. ".repeat(2);
    let lorem_450 = "Fictional detailed paragraph testing exact line accumulation and paragraph spacing inside the final merged row of a floating table. ".repeat(4);
    let lorem_260 = "Fictional concluding paragraph with twelve points space after followed by a trailing empty paragraph in Arial ten point. ".repeat(2);
    let left_5: String = (0..5).map(|i| cell_p(Some(&format!("Left item {i}")), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR)).collect();
    let right_4: String = (0..4).map(|i| cell_p(Some(&format!("Right item {i}")), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR)).collect();
    let left_9: String = (0..9).map(|i| cell_p(Some(&format!("Metric A{i}")), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR)).collect();
    let right_8: String = (0..8).map(|i| cell_p(Some(&format!("Metric B{i}")), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR)).collect();
    let rows = format!(
        "<w:tr>{}</w:tr><w:tr>{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}</w:tr><w:tr>{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}</w:tr><w:tr>{}</w:tr>",
        span2(&cell_p(Some("Section One Header Title"), r#"<w:spacing w:before="60" w:after="60"/><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/></w:rPr>"#, ARIAL_BOLD_RPR), "<w:hideMark/>"),
        span2(&cell_p(Some(&lorem_200), &format!(r#"<w:spacing w:after="0"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR), "<w:hideMark/>"),
        half(7141, &left_5),
        half(7142, &right_4),
        span2(&cell_p(Some("Section Two Header"), &format!(r#"<w:spacing w:before="60" w:after="60"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL_BOLD_RPR), "<w:hideMark/>"),
        span2(&cell_p(Some(&lorem_200), &format!(r#"<w:spacing w:after="0"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR), "<w:hideMark/>"),
        half(7141, &left_9),
        half(7142, &right_8),
        span2(&cell_p(Some("Section Three Header"), &format!(r#"<w:spacing w:before="60" w:after="60"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL_BOLD_RPR), "<w:hideMark/>"),
        span2(
            &format!(
                "{}{}{}{}",
                cell_p(Some(&lorem_260), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="120"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
                cell_p(Some(&lorem_450), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="120"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
                cell_p(Some(&lorem_260), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="240"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
                cell_p(None, &format!(r#"<w:spacing w:after="0"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ""),
            ),
            ""
        ),
    );
    let tbl2 = make_tbl(&format!(
        "<w:tr>{}</w:tr>",
        span2(&cell_p(Some("Second Page Floating Table"), &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ARIAL10_RPR), "")
    ));
    let body = format!(
        r#"{}<w:p><w:r><w:br w:type="page"/></w:r></w:p>{}{}"#,
        make_tbl(&rows),
        tbl2,
        a4_land_sect_pr(1440, false)
    );
    build_docx(&DocxParts {
        body,
        styles: Some(D9_STYLES.into()),
        settings: Some(settings_with_compat(compat)),
        ..Default::default()
    })
}

fn fixture_pf2_t01() -> Vec<u8> {
    let one_row = |content: &str| {
        format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9000" w:type="dxa"/></w:tcPr>{content}</w:tc></w:tr></w:tbl>"#
        )
    };
    let sep = r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Sep</w:t></w:r></w:p>"#;
    let row_a = one_row(&format!(
        "{}{}",
        cell_p(Some("RowA visible line"), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="240"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
        cell_p(None, &format!(r#"<w:spacing w:after="0"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ""),
    ));
    let row_b = one_row(&format!(
        "{}{}",
        cell_p(Some("RowB visible line"), &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="240"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#), ARIAL11_RPR),
        cell_p(None, &format!(r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:rPr>{ARIAL10_RPR}</w:rPr>"#), ""),
    ));
    let row_c = one_row(&cell_p(
        Some("RowC visible line"),
        &format!(r#"<w:pStyle w:val="CustomBody"/><w:spacing w:after="240"/><w:rPr>{ARIAL11_RPR}</w:rPr>"#),
        ARIAL11_RPR,
    ));
    build_docx(&DocxParts {
        body: format!("{row_a}{sep}{row_b}{sep}{row_c}{}", a4_land_sect_pr(1440, false)),
        styles: Some(D9_STYLES.into()),
        settings: Some(settings_with_compat(Some(14))),
        ..Default::default()
    })
}

/// Filter strokes representing vertical bracket stems (`|dx| < 0.05`, `|dy| >= 4.0`, `x < pane_x0`).
fn vertical_brackets<'a>(page: &'a PdfPage, pane_x0: f32) -> Vec<&'a PdfStroke> {
    page.strokes
        .iter()
        .filter(|s| s.x0.max(s.x1) < pane_x0 && (s.x0 - s.x1).abs() < 0.05 && (s.y1 - s.y0).abs() >= 4.0)
        .collect()
}

/// Filter horizontal connector segments ending near `x_elbow = pane_x0 - 3.36` (`|dy| < 0.2`, `dx > 5.0`).
fn horiz_connectors<'a>(page: &'a PdfPage, pane_x0: f32) -> Vec<&'a PdfStroke> {
    page.strokes
        .iter()
        .filter(|s| {
            let max_x = s.x0.max(s.x1);
            let min_x = s.x0.min(s.x1);
            (s.y0 - s.y1).abs() < 0.2 && max_x <= pane_x0 && max_x >= pane_x0 - 6.0 && (max_x - min_x) > 5.0
        })
        .collect()
}

/// Filter diagonal elbow connector segments connecting `x_elbow` (`~pane_x0 - 3.36`) to `balloon_x0`.
fn elbow_connectors<'a>(page: &'a PdfPage, pane_x0: f32, balloon_x0: f32) -> Vec<&'a PdfStroke> {
    page.strokes
        .iter()
        .filter(|s| {
            let min_x = s.x0.min(s.x1);
            let max_x = s.x0.max(s.x1);
            near(min_x, pane_x0 - 3.36, 1.5) && near(max_x, balloon_x0, 1.5)
        })
        .collect()
}

// =========================================================================
// Part 1: F2-D1 Comment [ ] brackets + 2-segment dashed connectors (T01-T08)
// =========================================================================

#[test]
fn k0192_pf2_t01_single_comment_brackets_and_connector() {
    let docx = fixture_pf2_c01();
    let (_, pages) = export_pdf_bytes_mode(&docx, "t01_c01", true);
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let pane = page.panes.first().expect("T01 markup pane present");
    let balloons = pane_balloons(page);
    assert_eq!(balloons.len(), 1, "T01 single balloon");
    let b = &balloons[0];

    // [ ] brackets: 2 vertical stems (start `[` and end `]`) in author 0 solid #D13438, width 0.10..0.22 pt.
    let vbars = vertical_brackets(page, pane.x0);
    assert_eq!(vbars.len(), 2, "T01 must have 2 vertical bracket stems ([ and ]): {vbars:?}");
    for s in &vbars {
        assert!(color_near(s.color, 0xD13438, 3), "T01 bracket color must be #D13438: {:?}", s.color);
        assert!((0.10..=0.22).contains(&s.width), "T01 bracket stroke width must be 0.10..0.22 pt, got {}", s.width);
    }
    let body_hl = page.highlights.iter().find(|(r, _)| r.x1 < pane.x0).expect("T01 body highlight").0;
    let mut xs: Vec<f32> = vbars.iter().map(|s| s.x0).collect();
    xs.sort_by(f32::total_cmp);
    assert!(near(xs[0], body_hl.x0, 1.2), "T01 `[` bracket near highlight start: {} vs {}", xs[0], body_hl.x0);
    assert!(near(xs[1], body_hl.x1, 1.2), "T01 `]` bracket near highlight end: {} vs {}", xs[1], body_hl.x1);

    // 2-segment dashed connector: horizontal + diagonal to balloon left edge (`balloon_top + 4.55 ± 1.0 pt`).
    let hconns = horiz_connectors(page, pane.x0);
    let econns = elbow_connectors(page, pane.x0, b.rect.x0);
    assert_eq!(hconns.len(), 1, "T01 must have 1 horizontal connector segment: {hconns:?}");
    assert_eq!(econns.len(), 1, "T01 must have 1 diagonal elbow connector segment: {econns:?}");
    assert!(color_near(hconns[0].color, 0xD13438, 3), "T01 horiz connector #D13438");
    assert!(color_near(econns[0].color, 0xD13438, 3), "T01 elbow connector #D13438");
    assert!((0.10..=0.22).contains(&hconns[0].width), "T01 horiz connector width 0.10..0.22: {}", hconns[0].width);
    let attach_y = if econns[0].x1 > econns[0].x0 { econns[0].y1 } else { econns[0].y0 };
    assert!(
        near(attach_y, b.rect.y0 + 4.55, 1.0),
        "T01 elbow must attach at balloon_top + 4.55±1.0 pt: attach_y={attach_y:.2}, balloon_top={:.2}",
        b.rect.y0
    );
    assert!(page.dash_operator_count >= 2, "T01 PDF must emit native StrokeDash operators for both connector segments: got {}", page.dash_operator_count);
}

#[test]
fn k0192_pf2_t02_resolved_comment_connector_tinted_brackets_solid() {
    let docx = fixture_pf2_c02();
    let (_, pages) = export_pdf_bytes_mode(&docx, "t02_c02", true);
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let pane = page.panes.first().expect("T02 markup pane");
    let balloons = pane_balloons(page);
    assert_eq!(balloons.len(), 2, "T02 2 balloons (active + resolved)");

    // Both active and resolved comments keep UN-TINTED #D13438 for all 4 `[ ]` bracket stems!
    let vbars = vertical_brackets(page, pane.x0);
    assert_eq!(vbars.len(), 4, "T02 must have 4 vertical bracket stems (2 active + 2 resolved): {vbars:?}");
    for s in &vbars {
        assert!(
            color_near(s.color, 0xD13438, 3),
            "T02 Word 365 COM pf2_c02 rule: resolved brackets must stay un-tinted #D13438, got {:?}",
            s.color
        );
    }

    // Connectors: active = #D13438, resolved = tinted #F3CBCC (±4/255).
    let mut hconns = horiz_connectors(page, pane.x0);
    hconns.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut econns = elbow_connectors(page, pane.x0, balloons[0].rect.x0);
    econns.sort_by(|a, b| a.y0.min(a.y1).total_cmp(&b.y0.min(b.y1)));
    assert_eq!(hconns.len(), 2, "T02 2 horizontal connectors");
    assert_eq!(econns.len(), 2, "T02 2 elbow connectors");
    assert!(color_near(hconns[0].color, 0xD13438, 3), "T02 active horiz connector #D13438: {:?}", hconns[0].color);
    assert!(color_near(econns[0].color, 0xD13438, 3), "T02 active elbow connector #D13438: {:?}", econns[0].color);
    assert!(color_near(hconns[1].color, 0xF3CBCC, 4), "T02 resolved horiz connector #F3CBCC: {:?}", hconns[1].color);
    assert!(color_near(econns[1].color, 0xF3CBCC, 4), "T02 resolved elbow connector #F3CBCC: {:?}", econns[1].color);
}

#[test]
fn k0192_pf2_t03_pushed_balloons_elbow_connector_and_multi_author() {
    let docx = fixture_pf2_c03();
    let (_, pages) = export_pdf_bytes_mode(&docx, "t03_c03", true);
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let pane = page.panes.first().expect("T03 markup pane");
    let balloons = pane_balloons(page);
    assert_eq!(balloons.len(), 3, "T03 3 balloons");
    let expected = [0xD13438u32, 0x0078D4, 0x5C2E91];

    let vbars = vertical_brackets(page, pane.x0);
    assert_eq!(vbars.len(), 6, "T03 3 comments -> 6 bracket stems");
    for &rgb in &expected {
        let cnt = vbars.iter().filter(|s| color_near(s.color, rgb, 3)).count();
        assert_eq!(cnt, 2, "T03 author color #{rgb:06X} must have 2 bracket stems, got {cnt}");
    }

    let econns = elbow_connectors(page, pane.x0, balloons[0].rect.x0);
    assert_eq!(econns.len(), 3, "T03 3 elbow connectors");
    for (idx, (b, &rgb)) in balloons.iter().zip(&expected).enumerate() {
        let conn = econns.iter().find(|s| color_near(s.color, rgb, 3)).unwrap_or_else(|| panic!("T03 elbow for author #{rgb:06X}"));
        let attach_y = if conn.x1 > conn.x0 { conn.y1 } else { conn.y0 };
        let elbow_y = if conn.x1 > conn.x0 { conn.y0 } else { conn.y1 };
        assert!(
            near(attach_y, b.rect.y0 + 4.55, 1.0),
            "T03 balloon {idx} elbow attach_y={attach_y:.2} must meet balloon_top+4.55={:.2}",
            b.rect.y0 + 4.55
        );
        if idx >= 1 {
            // Pushed balloons 2 & 3 slope downward from anchor bottom to pushed balloon top + 4.55.
            assert!(attach_y > elbow_y + 1.0, "T03 pushed balloon {idx} connector must slope down: elbow_y={elbow_y:.2}, attach_y={attach_y:.2}");
        }
    }
}

#[test]
fn k0192_pf2_t04_multiline_and_multipara_brackets_endpoints_only() {
    let docx = fixture_pf2_c04();
    let (_, pages) = export_pdf_bytes_mode(&docx, "t04_c04", true);
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let pane = page.panes.first().expect("T04 markup pane");
    let balloons = pane_balloons(page);
    assert_eq!(balloons.len(), 2, "T04 2 balloons");

    // Comment 0 (#D13438): wraps across >=3 lines -> >=3 highlight rects, but ONLY 2 bracket stems (`[` on line 1, `]` on last line) and 1 connector pair.
    let c0_hls: Vec<_> = page.highlights.iter().filter(|(r, c)| r.x1 < pane.x0 && color_near(*c, 0xF8DCDD, 3)).collect();
    assert!(c0_hls.len() >= 3, "T04 wrapped comment 0 must highlight >=3 lines, got {}", c0_hls.len());
    let c0_vbars: Vec<_> = vertical_brackets(page, pane.x0).into_iter().filter(|s| color_near(s.color, 0xD13438, 3)).collect();
    assert_eq!(c0_vbars.len(), 2, "T04 wrapped comment 0 must have ONLY 2 bracket stems (endpoints only), got {}", c0_vbars.len());
    let c0_ys: (f32, f32) = (c0_vbars[0].y0.min(c0_vbars[1].y0), c0_vbars[0].y0.max(c0_vbars[1].y0));
    assert!(c0_ys.1 - c0_ys.0 > 12.0, "T04 `[` and `]` must be on first and last wrapped lines: {c0_ys:?}");

    // Comment 1 (#0078D4): spans 2 paragraphs -> 2 highlight rects, ONLY 2 bracket stems (first para `[` + second para `]`).
    let c1_hls: Vec<_> = page.highlights.iter().filter(|(r, c)| r.x1 < pane.x0 && color_near(*c, 0xD5EDFF, 3)).collect();
    assert_eq!(c1_hls.len(), 2, "T04 2-para comment 1 must highlight 2 lines, got {}", c1_hls.len());
    let c1_vbars: Vec<_> = vertical_brackets(page, pane.x0).into_iter().filter(|s| color_near(s.color, 0x0078D4, 3)).collect();
    assert_eq!(c1_vbars.len(), 2, "T04 2-para comment 1 must have ONLY 2 bracket stems, got {}", c1_vbars.len());
    assert!((c1_vbars[0].y0 - c1_vbars[1].y0).abs() > 6.0, "T04 2-para brackets must sit on separate paragraphs");

    assert_eq!(horiz_connectors(page, pane.x0).len(), 2, "T04 exactly 1 horizontal connector per comment");
    assert_eq!(elbow_connectors(page, pane.x0, balloons[0].rect.x0).len(), 2, "T04 exactly 1 elbow connector per comment");
}

#[test]
fn k0192_pf2_t05_table_cell_comment_brackets_and_connector() {
    let docx = fixture_pf2_c05();
    let (_, pages) = export_pdf_bytes_mode(&docx, "t05_c05", true);
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let pane = page.panes.first().expect("T05 markup pane");
    let balloons = pane_balloons(page);
    assert_eq!(balloons.len(), 1);

    let vbars = vertical_brackets(page, pane.x0);
    assert_eq!(vbars.len(), 2, "T05 table cell comment must have 2 bracket stems");
    let hconns = horiz_connectors(page, pane.x0);
    let econns = elbow_connectors(page, pane.x0, balloons[0].rect.x0);
    assert_eq!(hconns.len(), 1, "T05 horizontal connector from cell across right column to elbow");
    assert_eq!(econns.len(), 1, "T05 diagonal elbow connector to balloon");
    // Horizontal connector must span across the right column (> 200 pt in PDF space).
    let span = (hconns[0].x1 - hconns[0].x0).abs();
    assert!(span > 200.0, "T05 cell connector must cross right cell to elbow: span={span:.2}");
}

#[test]
fn k0192_pf2_t06_thread_point_anchor_and_overlapping_comments() {
    // Part A: pf2_c06 (parent + reply thread + point anchor)
    let c06 = fixture_pf2_c06();
    let (_, p6) = export_pdf_bytes_mode(&c06, "t06_c06", true);
    assert_eq!(p6.len(), 1);
    let page6 = &p6[0];
    let pane6 = page6.panes.first().expect("T06 c06 pane");
    let b6 = pane_balloons(page6);
    assert_eq!(b6.len(), 3, "T06 c06 3 balloons (parent + reply + point)");

    // Parent (#D13438), reply (#0078D4), point anchor (#5C2E91) each have 2 bracket stems & 1 connector pair.
    let v6 = vertical_brackets(page6, pane6.x0);
    let h6 = horiz_connectors(page6, pane6.x0);
    let e6 = elbow_connectors(page6, pane6.x0, b6[0].rect.x0);
    assert_eq!(v6.len(), 6, "T06 c06 6 bracket stems");
    assert_eq!(h6.len(), 3, "T06 c06 3 horiz connectors");
    assert_eq!(e6.len(), 3, "T06 c06 3 elbow connectors");
    // Point anchor (#5C2E91): 0 body highlight rects of #EADFF4, `[` and `]` spaced ~0.36 pt apart.
    let pt_hl = page6.highlights.iter().filter(|(r, c)| r.x1 < pane6.x0 && color_near(*c, 0xEADFF4, 3)).count();
    assert_eq!(pt_hl, 0, "T06 point anchor must have 0 body highlight rects");
    let pt_bars: Vec<_> = v6.iter().filter(|s| color_near(s.color, 0x5C2E91, 3)).collect();
    assert_eq!(pt_bars.len(), 2, "T06 point anchor must still draw 1 pair of `[ ]` brackets");
    let gap = (pt_bars[0].x0 - pt_bars[1].x0).abs();
    assert!((0.20..=0.65).contains(&gap), "T06 point anchor `[ ]` spacing must be ~0.36 pt in PDF space, got {gap:.3}");

    // Part B: pf2_c07 (nested/overlapping comments)
    let c07 = fixture_pf2_c07();
    let (_, p7) = export_pdf_bytes_mode(&c07, "t06_c07", true);
    assert_eq!(p7.len(), 1);
    let page7 = &p7[0];
    let pane7 = page7.panes.first().expect("T06 c07 pane");
    let b7 = pane_balloons(page7);
    assert_eq!(b7.len(), 2, "T06 c07 2 balloons");
    let v7 = vertical_brackets(page7, pane7.x0);
    assert_eq!(v7.len(), 4, "T06 c07 4 bracket stems (outer + inner)");
    let outer_xs: Vec<f32> = v7.iter().filter(|s| color_near(s.color, 0xD13438, 3)).map(|s| s.x0).collect();
    let inner_xs: Vec<f32> = v7.iter().filter(|s| color_near(s.color, 0x0078D4, 3)).map(|s| s.x0).collect();
    assert_eq!(outer_xs.len(), 2);
    assert_eq!(inner_xs.len(), 2);
    assert!(outer_xs[0].min(outer_xs[1]) < inner_xs[0].min(inner_xs[1]), "T06 outer `[` left of inner `[`");
    assert!(outer_xs[0].max(outer_xs[1]) > inner_xs[0].max(inner_xs[1]), "T06 outer `]` right of inner `]`");
    assert_eq!(horiz_connectors(page7, pane7.x0).len(), 2);
    assert_eq!(elbow_connectors(page7, pane7.x0, b7[0].rect.x0).len(), 2);
}

#[test]
fn k0192_pf2_t07_screen_none_original_and_reviewer_filter_guard() {
    let docx = fixture_pf2_c01();

    // 1. Screen mode (`print = false`): 0 `[ ]` brackets, 0 DashedStroke connectors, existing amber + CommentBubble preserved.
    let screen = layout_with_mode(&docx, MarkupDisplayMode::All, MarkupView::default(), false, true);
    let red = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xD13438)));
    assert_eq!(screen.pages[0].items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count(), 0, "T07 screen has 0 DashedStroke");
    assert_eq!(screen.pages[0].items.iter().filter(|it| matches!(it, Item::Stroke { color, .. } if *color == red)).count(), 0, "T07 screen has 0 print brackets");
    assert!(screen.pages[0].items.iter().any(|it| matches!(it, Item::CommentBubble { .. })), "T07 screen preserves CommentBubble");

    // 2. Simple mode (`print = true`): draws `[ ]` brackets + dashed connector (matches Word `-simple`).
    let simple = layout_with_mode(&docx, MarkupDisplayMode::Simple, MarkupView::default(), true, true);
    assert!(simple.pages[0].items.iter().any(|it| matches!(it, Item::DashedStroke { .. })), "T07 Simple mode draws dashed connectors");
    assert!(simple.pages[0].items.iter().any(|it| matches!(it, Item::Stroke { color, .. } if *color == red)), "T07 Simple mode draws `[ ]` brackets");

    // 3. None, Original, print_markup=false (#436 boundary), and hidden reviewer: 0 brackets & 0 connectors.
    for (label, mode, print_markup, hide_alice) in [
        ("None", MarkupDisplayMode::None, true, false),
        ("Original", MarkupDisplayMode::Original, true, false),
        ("print_markup=false", MarkupDisplayMode::All, false, false),
        ("hidden reviewer", MarkupDisplayMode::All, true, true),
    ] {
        let mut view = MarkupView::default();
        if hide_alice {
            let mut only = std::collections::BTreeSet::new();
            only.insert("Other Reviewer".to_string());
            view.shown_reviewers = Some(Arc::new(only));
        }
        let pag = layout_with_mode(&docx, mode, view, true, print_markup);
        let dashed = pag.pages[0].items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count();
        let red_strokes = pag.pages[0].items.iter().filter(|it| matches!(it, Item::Stroke { color, .. } if *color == red)).count();
        assert_eq!(dashed, 0, "T07 {label}: must have 0 DashedStroke connectors");
        assert_eq!(red_strokes, 0, "T07 {label}: must have 0 `[ ]` brackets");
    }
}

#[test]
fn k0192_pf2_t08_edge_cases_orphan_right_edge_cross_page_vertical() {
    // 1. Orphan comment (no range/ref in body) -> 0 brackets, 0 connectors, no pane.
    let orphan = build_docx(&DocxParts {
        body: format!("<w:p><w:r><w:t>Plain text only.</w:t></w:r></w:p>{}", letter_sect_pr()),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "80000001", "Orphan.")])),
        ..Default::default()
    });
    let p_orphan = layout_with_mode(&orphan, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_orphan.pages[0].items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count(), 0);
    assert!(flow_layout::markup_fit(&p_orphan.pages[0]).is_none());

    // 2. Right-edge comment (very long text reaching right margin): no reverse-direction horizontal connector (`x2 >= x`).
    let wide = "W".repeat(75);
    let right_edge = build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:r><w:t>{wide}</w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>END</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "80000002", "Edge.")])),
        ..Default::default()
    });
    let p_edge = layout_with_mode(&right_edge, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_all_items_finite(&p_edge, "T08 right_edge");
    for it in &p_edge.pages[0].items {
        if let Item::DashedStroke { x, x2, .. } = it {
            assert!(*x2 >= *x - 0.01, "T08 right-edge connector must never point backwards: {x} -> {x2}");
        }
    }

    // 3. Cross-page comment: `[` on page 1, `]` + connectors + balloon on page 2.
    let cross = build_docx(&DocxParts {
        body: format!(
            r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Page one start</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/><w:t>Page two end</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>{}"#,
            letter_sect_pr()
        ),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "80000003", "Cross page.")])),
        ..Default::default()
    });
    let p_cross = layout_with_mode(&cross, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_cross.pages.len(), 2, "T08 cross-page must be 2 pages");
    assert_all_items_finite(&p_cross, "T08 cross_page");
    let red = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xD13438)));
    let p1_brackets = p_cross.pages[0].items.iter().filter(|it| matches!(it, Item::Stroke { color, .. } if *color == red)).count();
    let p2_brackets = p_cross.pages[1].items.iter().filter(|it| matches!(it, Item::Stroke { color, .. } if *color == red)).count();
    let p1_conns = p_cross.pages[0].items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count();
    let p2_conns = p_cross.pages[1].items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count();
    assert_eq!(p1_brackets, 3, "T08 cross-page p1 must have `[` (3 strokes), got {p1_brackets}");
    assert_eq!(p2_brackets, 3, "T08 cross-page p2 must have `]` (3 strokes), got {p2_brackets}");
    assert_eq!(p1_conns, 0, "T08 cross-page p1 must have 0 connectors");
    assert_eq!(p2_conns, 2, "T08 cross-page p2 must have 2 connector segments");

    // 4. 25 dense comments (truncated balloons) + empty-body comment + vertical paragraph comment: zero panics / zero NaN.
    let mut dense_body = String::new();
    let mut dense_comments = Vec::new();
    for i in 0..25u32 {
        dense_body.push_str(&format!(
            r#"<w:p><w:commentRangeStart w:id="{i}"/><w:r><w:t>Dense line {i}</w:t></w:r><w:commentRangeEnd w:id="{i}"/><w:r><w:commentReference w:id="{i}"/></w:r></w:p>"#
        ));
        dense_comments.push((i, "Alice Reviewer", "AR", format!("8100{i:04}"), "Long dense comment body wrapping onto several lines inside the pane to force truncation cleanly."));
    }
    let dense_refs: Vec<(u32, &str, &str, &str, &str)> = dense_comments.iter().map(|(i, a, ini, pid, t)| (*i, *a, *ini, pid.as_str(), *t)).collect();
    let dense = build_docx(&DocxParts {
        body: format!("{dense_body}{}", letter_sect_pr()),
        comments: Some(make_comments(&dense_refs)),
        ..Default::default()
    });
    let p_dense = layout_with_mode(&dense, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_all_items_finite(&p_dense, "T08 dense_25");
    let total_conns: usize = p_dense.pages.iter().map(|pg| pg.items.iter().filter(|it| matches!(it, Item::DashedStroke { .. })).count()).sum();
    assert!(total_conns >= 25, "T08 dense 25 comments must emit connectors: got {total_conns}");

    let empty_body = build_docx(&DocxParts {
        body: format!(r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>{}"#, letter_sect_pr()),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "82000001", "")])),
        ..Default::default()
    });
    let p_empty = layout_with_mode(&empty_body, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_all_items_finite(&p_empty, "T08 empty_body");

    let vert = build_docx(&DocxParts {
        body: r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>VerticalText</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:textDirection w:val="tbRl"/></w:sectPr>"#.into(),
        comments: Some(make_comments(&[(0, "Alice Reviewer", "AR", "83000001", "Vertical.")])),
        ..Default::default()
    });
    let p_vert = layout_with_mode(&vert, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_all_items_finite(&p_vert, "T08 vertical");
}

// =========================================================================
// Part 2: F2-D2 compatMode <= 14 floating-table chunk bottom limit (T10-T15)
// =========================================================================

#[test]
fn k0192_pf2_t10_compat14_vs_15_float_table_526pt_split() {
    let s05 = fixture_s05_or_s06(14);
    let pag14 = layout_with_mode(&s05, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(pag14.pages.len(), 1, "T10 s05 (compatMode=14, bottom ~526.8 pt) must stay 1 page");
    let bot14 = first_page_table_bottom_layout(&pag14);
    assert!(near(bot14, 526.8, 2.5), "T10 s05 bottom must be ~526.8 pt, got {bot14:.2}");

    let s06 = fixture_s05_or_s06(15);
    let pag15 = layout_with_mode(&s06, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(pag15.pages.len(), 2, "T10 s06 (compatMode=15) must split across 2 pages");
    let bot15 = first_page_table_bottom_layout(&pag15);
    assert!(bot15 <= 523.5 && bot15 >= 500.0, "T10 s06 p1 bottom must respect text.bottom (~513.6 pt), got {bot15:.2}");
}

#[test]
fn k0192_pf2_t11_compat14_chunk_height_formula_four_sweeps() {
    // u01: y=35.45, bot=72, no footer -> limit = 523.32 -> p1 bottom ~520 pt
    let u01 = fixture_tall_float_sweep(35.45, 1440, None, Some(14), 20);
    let p_u01 = layout_with_mode(&u01, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_u01.pages.len(), 2, "T11 u01 2 pages");
    let b_u01 = first_page_table_bottom_layout(&p_u01);
    assert!(b_u01 > 508.0 && b_u01 <= 524.0, "T11 u01 p1 bottom ~520 pt (limit 523.3), got {b_u01:.2}");

    // s01: y=82.55, bot=72, no footer -> limit = 570.42 -> p1 bottom ~567 pt
    let s01 = fixture_tall_float_sweep(82.55, 1440, None, Some(14), 20);
    let p_s01 = layout_with_mode(&s01, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_s01.pages.len(), 2, "T11 s01 2 pages");
    let b_s01 = first_page_table_bottom_layout(&p_s01);
    assert!(b_s01 > 555.0 && b_s01 <= 571.0, "T11 s01 p1 bottom ~567 pt (limit 570.4), got {b_s01:.2}");

    // u03: y=82.55, bot=144 (2880 twips), no footer -> H_text = 415.87 -> limit = 498.42 -> p1 bottom ~487 pt
    let u03 = fixture_tall_float_sweep(82.55, 2880, None, Some(14), 20);
    let p_u03 = layout_with_mode(&u03, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_u03.pages.len(), 2, "T11 u03 2 pages");
    let b_u03 = first_page_table_bottom_layout(&p_u03);
    assert!(b_u03 > 475.0 && b_u03 <= 499.0, "T11 u03 p1 bottom ~487 pt (limit 498.4), got {b_u03:.2}");

    // u04: y=82.55, bot=72, 6-line tall footer (text.bottom ~481.7) -> limit ~528.8 -> p1 bottom ~521 pt
    let u04 = fixture_tall_float_sweep(82.55, 1440, Some(tall_footer_xml(6)), Some(14), 20);
    let p_u04 = layout_with_mode(&u04, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_u04.pages.len(), 2, "T11 u04 2 pages");
    let b_u04 = first_page_table_bottom_layout(&p_u04);
    assert!(b_u04 > 508.0 && b_u04 <= 532.0, "T11 u04 p1 bottom ~521 pt (limit ~528.8), got {b_u04:.2}");
}

#[test]
fn k0192_pf2_t12_compat14_page_clamp_continuation_and_edges() {
    // 1. u02: y=120.0, bot=72 -> chunk_top + H_text = 607.87 > page_h (595.32) -> clamped to page_h!
    let u02 = fixture_tall_float_sweep(120.0, 1440, None, Some(14), 20);
    let p_u02 = layout_with_mode(&u02, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_u02.pages.len(), 2, "T12 u02 must split to 2 pages");
    let b_u02 = first_page_table_bottom_layout(&p_u02);
    assert!(b_u02 <= 595.5, "T12 u02 p1 must be clamped at page_h (595.32 pt), got {b_u02:.2}");
    assert!(b_u02 > 580.0, "T12 u02 p1 should fill close to page_h before splitting, got {b_u02:.2}");

    // 2. Extreme footer where text.bottom <= text.top -> zero panic / zero infinite loop.
    let extreme = fixture_tall_float_sweep(82.55, 1440, Some(tall_footer_xml(48)), Some(14), 10);
    let p_ext = layout_with_mode(&extreme, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert!(!p_ext.pages.is_empty() && p_ext.pages.len() <= 20, "T12 extreme footer must terminate cleanly: {} pages", p_ext.pages.len());

    // 3. Floating text frame (`w:framePr`, whole_frame == true) is NOT split by the floating-table formula.
    let frame_ps: String = (0..18).map(|i| format!(r#"<w:p><w:pPr><w:framePr w:w="5000" w:hRule="auto" w:hAnchor="page" w:vAnchor="page" w:x="1440" w:y="2000" w:wrap="around"/></w:pPr><w:r><w:t>Frame line {i}</w:t></w:r></w:p>"#)).collect();
    let frame_doc = build_docx(&DocxParts {
        body: format!("{frame_ps}<w:p><w:r><w:t>Body</w:t></w:r></w:p>{}", a4_land_sect_pr(1440, false)),
        settings: Some(settings_with_compat(Some(14))),
        ..Default::default()
    });
    let p_frame = layout_with_mode(&frame_doc, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_frame.pages.len(), 1, "T12 w:framePr must stay unsplit on 1 page");
}

#[test]
fn k0192_pf2_t13_d9_structure_eight_row_float_two_pages() {
    let d14 = fixture_pf2_t05(Some(14));
    let p14 = layout_with_mode(&d14, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p14.pages.len(), 2, "T13 pf2_t05 (compatMode=14) must fit 8 rows on p1 and stay 2 pages");

    let d_omit = fixture_pf2_t05(None);
    let p_omit = layout_with_mode(&d_omit, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(p_omit.pages.len(), 2, "T13 pf2_t05 (compatMode omitted) must also stay 2 pages");
}

#[test]
fn k0192_pf2_t14_non_regression_cell_height_and_existing_suites() {
    // pf2_t01: verify trailing empty para in Row A adds ~13.34 pt over Row C (no ad-hoc line-height shrinkage).
    let t01 = fixture_pf2_t01();
    let pag = layout_with_mode(&t01, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert_eq!(pag.pages.len(), 1);
    let mut cell_heights: Vec<f32> = pag.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Item::Cell { h, .. } = it { Some(*h) } else { None })
        .collect();
    assert!(cell_heights.len() >= 3, "T14 pf2_t01 must have >=3 table cells: {cell_heights:?}");
    let row_a_h = cell_heights.remove(0);
    let _row_b_h = cell_heights.remove(0);
    let row_c_h = cell_heights.remove(0);
    let diff = row_a_h - row_c_h;
    assert!(
        (11.8..=15.0).contains(&diff),
        "T14 trailing empty para height (RowA - RowC) must match Word 365 COM ~13.34 pt without shrinkage: RowA={row_a_h:.2}, RowC={row_c_h:.2}, diff={diff:.2}"
    );
}

#[test]
fn k0192_pf2_t15_float_bottom_recomputed_on_continuation() {
    // 3-page tall floating table in compatMode=14: p1 uses chunk_top + H_text (~570.4 pt),
    // p2 continuation resets chunk_top == text.top so limit returns to text.bottom (~523.3 pt)!
    let tall3 = fixture_tall_float_sweep(82.55, 1440, None, Some(14), 60);
    let pag = layout_with_mode(&tall3, MarkupDisplayMode::All, MarkupView::default(), true, true);
    assert!(pag.pages.len() >= 3, "T15 60-line floating table must span >=3 pages, got {}", pag.pages.len());
    let p1_bot = first_page_table_bottom_layout(&pag);
    let p2_bot = pag.pages[1]
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Cell { y, h, .. } => Some(*y + *h),
            Item::Rect { y, h, w, .. } if *w > 50.0 && *h < 3.0 => Some(*y + *h),
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(p1_bot > 550.0 && p1_bot <= 571.0, "T15 p1 uses chunk_top + H_text (~567 pt): got {p1_bot:.2}");
    assert!(p2_bot <= 524.0 && p2_bot > 490.0, "T15 p2 continuation must recompute float_bottom back to text.bottom (~523.3 pt): got {p2_bot:.2}");
}

// =========================================================================
// T17: Automatic comparison against Windows Word 365 COM truth PDFs
// =========================================================================

#[test]
fn k0192_pf2_t17_word_com_self_verify_17_probes() {
    let Ok(root) = std::env::var("IBIS_K0192_PHASE_F2_WORD_PDFS") else {
        return;
    };
    let root = std::path::PathBuf::from(root);

    // 7 comment probes (out_c/)
    let comment_cases: [(&str, &str, Vec<u8>); 7] = [
        ("pf2_c01", "out_c/pf2_c01_single_comment.pdf", fixture_pf2_c01()),
        ("pf2_c02", "out_c/pf2_c02_resolved_comment.pdf", fixture_pf2_c02()),
        ("pf2_c03", "out_c/pf2_c03_two_authors_same_line_pushed.pdf", fixture_pf2_c03()),
        ("pf2_c04", "out_c/pf2_c04_multiline_and_multipara.pdf", fixture_pf2_c04()),
        ("pf2_c05", "out_c/pf2_c05_table_cell_comment.pdf", fixture_pf2_c05()),
        ("pf2_c06", "out_c/pf2_c06_thread_and_point_anchor.pdf", fixture_pf2_c06()),
        ("pf2_c07", "out_c/pf2_c07_overlapping_comments.pdf", fixture_pf2_c07()),
    ];
    for (name, rel, docx) in comment_cases {
        let truth_bytes = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("T17 read {rel}: {e}"));
        let truth = read_pdf(&truth_bytes);
        let (_, ours) = export_pdf_bytes_mode(&docx, &format!("t17_{name}"), true);
        assert_eq!(ours.len(), truth.len(), "T17 {name}: page count mismatch");
        let tp = truth[0].panes.first().expect("truth pane");
        let op = ours[0].panes.first().expect("ours pane");
        let tb = pane_balloons(&truth[0]);
        let ob = pane_balloons(&ours[0]);
        assert_eq!(ob.len(), tb.len(), "T17 {name}: balloon count mismatch");
        assert_eq!(vertical_brackets(&ours[0], op.x0).len(), vertical_brackets(&truth[0], tp.x0).len(), "T17 {name}: bracket count mismatch");
        assert_eq!(horiz_connectors(&ours[0], op.x0).len(), horiz_connectors(&truth[0], tp.x0).len(), "T17 {name}: horiz connector count mismatch");
        assert_eq!(
            elbow_connectors(&ours[0], op.x0, ob[0].rect.x0).len(),
            elbow_connectors(&truth[0], tp.x0, tb[0].rect.x0).len(),
            "T17 {name}: elbow connector count mismatch"
        );
        // Check all bracket and connector colors match Word 365 COM within ±4/255.
        let mut tv: Vec<_> = vertical_brackets(&truth[0], tp.x0).into_iter().map(|s| (s.y0, s.x0, s.color)).collect();
        let mut ov: Vec<_> = vertical_brackets(&ours[0], op.x0).into_iter().map(|s| (s.y0, s.x0, s.color)).collect();
        tv.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        ov.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for (i, (t, o)) in tv.iter().zip(&ov).enumerate() {
            let rgb = ((t.2[0] as u32) << 16) | ((t.2[1] as u32) << 8) | (t.2[2] as u32);
            assert!(color_near(o.2, rgb, 4), "T17 {name} bracket[{i}] color mismatch: ours={:?} truth={:?}", o.2, t.2);
        }
        assert!(ours[0].dash_operator_count >= ob.len() * 2, "T17 {name}: native PDF dash operators missing");
    }

    // 10 floating-table probes (out_t3/ 6 + out_t4/ 4) + pf2_t05 (out_t/)
    let table_cases: [(&str, &str, Vec<u8>); 11] = [
        ("pf2_s01", "out_t3/pf2_s01_tall_c14_noftr.pdf", fixture_tall_float_sweep(82.55, 1440, None, Some(14), 20)),
        ("pf2_s02", "out_t3/pf2_s02_tall_c14_withftr.pdf", fixture_tall_float_sweep(82.55, 1440, Some(two_line_footer_xml()), Some(14), 20)),
        ("pf2_s03", "out_t3/pf2_s03_tall_c15_noftr.pdf", fixture_tall_float_sweep(82.55, 1440, None, Some(15), 20)),
        ("pf2_s04", "out_t3/pf2_s04_tall_c15_withftr.pdf", fixture_tall_float_sweep(82.55, 1440, Some(two_line_footer_xml()), Some(15), 20)),
        ("pf2_s05", "out_t3/pf2_s05_rowA_526_5_c14_withftr.pdf", fixture_s05_or_s06(14)),
        ("pf2_s06", "out_t3/pf2_s06_rowA_526_5_c15_withftr.pdf", fixture_s05_or_s06(15)),
        ("pf2_u01", "out_t4/pf2_u01_c14_y35_bot72.pdf", fixture_tall_float_sweep(35.45, 1440, None, Some(14), 20)),
        ("pf2_u02", "out_t4/pf2_u02_c14_y120_bot72.pdf", fixture_tall_float_sweep(120.0, 1440, None, Some(14), 20)),
        ("pf2_u03", "out_t4/pf2_u03_c14_y82_bot144.pdf", fixture_tall_float_sweep(82.55, 2880, None, Some(14), 20)),
        ("pf2_u04", "out_t4/pf2_u04_c14_y82_tallftr.pdf", fixture_tall_float_sweep(82.55, 1440, Some(tall_footer_xml(6)), Some(14), 20)),
        ("pf2_t05", "out_t/pf2_t05_d9_structure_compat14.pdf", fixture_pf2_t05(Some(14))),
    ];
    for (name, rel, docx) in table_cases {
        let truth_bytes = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("T17 read {rel}: {e}"));
        let truth = read_pdf(&truth_bytes);
        let (_, ours) = export_pdf_bytes_mode(&docx, &format!("t17_{name}"), true);
        assert_eq!(ours.len(), truth.len(), "T17 {name}: page count mismatch (ours={} truth={})", ours.len(), truth.len());
        let ob = page_table_bottom_pdf(&ours[0]);
        let tb = page_table_bottom_pdf(&truth[0]);
        assert!(
            near(ob, tb, 15.0),
            "T17 {name}: p1 table bottom mismatch: ours={ob:.2}, truth={tb:.2}"
        );
    }
}
