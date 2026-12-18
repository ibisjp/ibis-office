// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase F: `d9b54326f3` `compatMode<=14` floating table recovery + comment PDF rendering precision.
//! Independent test design: `tasks/doc/test-design/K0192-phase-f-comments-and-d9b54.md` (R01-R12, D1-D4, T01-T20).
//!
//! Every fixture is a synthetic in-memory OOXML document with invented English text (zero corpus/personal data).
//! Set `IBIS_K0192_PHASE_F_WORD_PDFS=<dir>` (with Word 365 COM PDFs `pf01.pdf`..`pf12c.pdf`) to run the T20 COM comparison;
//! set `IBIS_K0192_PHASE_F_DUMP_DIR=<dir>` inside T20 to emit all 12 synthetic `.docx` probes for COM truth generation.

use std::sync::Arc;

use crate::export::{Format, Options, export};
use ibis_office_docx::flow_layout::{self, Item, MarkupDisplayMode, MarkupView};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};
use ibis_office_render::shape_view::hsla;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Word 365 COM `pf10` exact 10-author `(outline, fill)` palette.
const PF10_PALETTE: [(u32, u32); 10] = [
    (0xD13438, 0xF8DCDD),
    (0x0078D4, 0xD5EDFF),
    (0x5C2E91, 0xEADFF4),
    (0x498205, 0xECFDD7),
    (0xCC3595, 0xF7DDED),
    (0x7160E8, 0xDEDAFA),
    (0x038387, 0xD6FDFE),
    (0x6D5700, 0xFFF7D5),
    (0xCF0F1F, 0xFCD8DB),
    (0x4E6AED, 0xD9DFFB),
];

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
    hlines: Vec<(PdfRect, [u8; 4])>,
    chars: Vec<CharBox>,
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

fn hsla_to_rgb24(c: gpui_kit::Hsla) -> [u8; 4] {
    let rgba: gpui_kit::Rgba = c.into();
    [
        (rgba.r * 255.0).round().clamp(0.0, 255.0) as u8,
        (rgba.g * 255.0).round().clamp(0.0, 255.0) as u8,
        (rgba.b * 255.0).round().clamp(0.0, 255.0) as u8,
        (rgba.a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPage> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for page_index in 0..page_list.len() {
        let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut panes = Vec::new();
        let mut boxes = Vec::new();
        let mut highlights = Vec::new();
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
                        } else if r.width() >= 2.0 && r.height() <= 2.5 {
                            hlines.push((r, c));
                        }
                    }
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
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
                        if let Some(c) = stroke_rgba.or(*fill_rgba)
                            && r.width() >= 2.0
                            && r.height() <= 2.5
                        {
                            hlines.push((r, c));
                        }
                    }
                }
                _ => {}
            }
        }
        pages.push(PdfPage {
            panes,
            boxes,
            highlights,
            hlines,
            chars: scene.text_index.chars,
        });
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

fn text_in(page: &PdfPage, r: &PdfRect) -> String {
    let mut cs: Vec<&CharBox> = page
        .chars
        .iter()
        .filter(|c| {
            let cx = (c.rect_pt.x0 + c.rect_pt.x1) * 0.5;
            let cy = (c.rect_pt.y0 + c.rect_pt.y1) * 0.5;
            cx >= r.x0 - 1.0 && cx <= r.x1 + 1.0 && cy >= r.y0 - 1.0 && cy <= r.y1 + 1.0
        })
        .collect();
    cs.sort_by(|a, b| {
        if (a.rect_pt.y0 - b.rect_pt.y0).abs() > 3.0 {
            a.rect_pt.y0.total_cmp(&b.rect_pt.y0)
        } else {
            a.rect_pt.x0.total_cmp(&b.rect_pt.x0)
        }
    });
    cs.into_iter().map(|c| c.ch).collect()
}

fn export_pdf_bytes(docx_bytes: &[u8], name: &str, print_markup: bool) -> Vec<PdfPage> {
    let presentation = ibis_formats::read(docx_bytes).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_pf_{name}_{}", if print_markup { "mk" } else { "clean" }));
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
    export(presentation, &options).expect("export PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF"))
}

fn layout_with_view(docx_bytes: &[u8], markup_view: MarkupView, print: bool, print_markup: bool) -> Arc<flow_layout::Pagination> {
    let presentation = ibis_formats::read(docx_bytes).expect("read synthetic docx");
    let flow = presentation.flow.as_ref().expect("flow document");
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let res = cx.update(|app| {
        let mut r = crate::render::shape_view::Resources::new(&presentation, app);
        r.markup_view = markup_view;
        r.print = print;
        r.print_markup = print_markup;
        r.preload.wait_all();
        r
    });
    flow_layout::pages(flow, &res)
}

/// Left X of the print markup pane in unscaled layout coordinates (`None` when the page has no markup pane).
fn layout_pane_left(page: &flow_layout::Page) -> Option<f32> {
    flow_layout::markup_fit(page)?;
    page.items.iter().find_map(|it| match it {
        Item::Rect { x, w, h, .. } if *w > 100.0 && *h >= page.height - 1.0 => Some(*x),
        _ => None,
    })
}

#[derive(Default)]
struct DocxParts {
    body: String,
    settings: Option<String>,
    comments: Option<String>,
    comments_ext: Option<String>,
    footer1: Option<String>,
}

fn build_docx(parts: &DocxParts) -> Vec<u8> {
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
    );
    if parts.comments.is_some() {
        ct.push_str(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#);
    }
    if parts.comments_ext.is_some() {
        ct.push_str(r#"<Override PartName="/word/commentsExtended.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml"/>"#);
    }
    if parts.footer1.is_some() {
        ct.push_str(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
    }
    ct.push_str("</Types>");

    let root_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="{R_NS}/officeDocument" Target="word/document.xml"/>
</Relationships>"#
    );

    let mut doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdStyles" Type="{R_NS}/styles" Target="styles.xml"/>
  <Relationship Id="rIdSettings" Type="{R_NS}/settings" Target="settings.xml"/>"#
    );
    if parts.comments.is_some() {
        doc_rels.push_str(&format!(r#"<Relationship Id="rIdComments" Type="{R_NS}/comments" Target="comments.xml"/>"#));
    }
    if parts.comments_ext.is_some() {
        doc_rels.push_str(r#"<Relationship Id="rIdCommentsExt" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#);
    }
    if parts.footer1.is_some() {
        doc_rels.push_str(&format!(r#"<Relationship Id="rIdFooter1" Type="{R_NS}/footer" Target="footer1.xml"/>"#));
    }
    doc_rels.push_str("</Relationships>");

    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Yu Gothic" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );

    let settings = parts.settings.clone().unwrap_or_else(|| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  <w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat>
</w:settings>"#
        )
    });

    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:w14="{W14_NS}">
  <w:body>{}</w:body>
</w:document>"#,
        parts.body
    );

    let mut writer = ZipWriter::new();
    let mut add = |name: &str, data: &str| {
        writer.add(name, EntryMeta::default(), data.as_bytes()).expect("add zip entry");
    };
    add("[Content_Types].xml", &ct);
    add("_rels/.rels", &root_rels);
    add("word/_rels/document.xml.rels", &doc_rels);
    add("word/styles.xml", &styles);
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

fn settings_with_compat(mode: Option<u32>) -> String {
    match mode {
        Some(m) => format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  <w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{m}"/></w:compat>
</w:settings>"#
        ),
        None => format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}"/>"#
        ),
    }
}

fn letter_sect_pr() -> &'static str {
    r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#
}

fn a4_sect_pr() -> &'static str {
    r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#
}

fn float_table_xml(tblp_y: i32, rows: usize, row_h_twips: i32, last_row_extra_empty: bool, tag: &str) -> String {
    let mut xml = format!(
        r#"<w:tbl>
  <w:tblPr>
    <w:tblW w:w="15400" w:type="dxa"/>
    <w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpX="0" w:tblpY="{tblp_y}"/>
    <w:tblBorders>
      <w:top w:val="single" w:sz="6" w:color="000000"/>
      <w:left w:val="single" w:sz="6" w:color="000000"/>
      <w:bottom w:val="single" w:sz="6" w:color="000000"/>
      <w:right w:val="single" w:sz="6" w:color="000000"/>
      <w:insideH w:val="single" w:sz="4" w:color="000000"/>
      <w:insideV w:val="single" w:sz="4" w:color="000000"/>
    </w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="7700"/><w:gridCol w:w="7700"/></w:tblGrid>"#
    );
    for i in 0..rows {
        let is_last = i + 1 == rows;
        let cell_body = if is_last && last_row_extra_empty {
            format!(
                r#"<w:p><w:pPr><w:spacing w:after="240" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>{tag} Row {i}</w:t></w:r></w:p>
                <w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:p>"#
            )
        } else {
            format!(r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>{tag} Row {i}</w:t></w:r></w:p>"#)
        };
        xml.push_str(&format!(
            r#"<w:tr>
    <w:trPr><w:trHeight w:val="{row_h_twips}" w:hRule="atLeast"/></w:trPr>
    <w:tc><w:tcPr><w:tcW w:w="7700" w:type="dxa"/></w:tcPr>{cell_body}</w:tc>
    <w:tc><w:tcPr><w:tcW w:w="7700" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Val {i}</w:t></w:r></w:p></w:tc>
  </w:tr>"#
        ));
    }
    xml.push_str("</w:tbl>");
    xml
}

/// Synthetic `pf12b`/`pf12c` fixture: A4 landscape (`595.3 pt` tall), `bottom=1440` (nominal bottom `523.3 pt`),
/// 2-paragraph tall footer pushing `text.bottom` up to ~`509 pt`, floating table ending at ~`514.5 pt` (between footer top and nominal bottom),
/// followed by a page break and a second floating table.
fn fixture_pf12(compat: Option<u32>, extra_height_twips: i32) -> Vec<u8> {
    // Table top at tblpY=1651 (82.55 pt). 7 regular rows of 1080 twips (54 pt) = 378 pt (y=460.55 pt) +
    // last row with text (13.7 pt) + after=12 pt + trailing empty para (13.7 pt) + cell padding ≈ 514.5 pt (< 523.3 pt nominal, > ~509 pt footer top).
    let tbl1 = float_table_xml(1651, 8, 1080 + extra_height_twips, true, "Alpha");
    let tbl2 = float_table_xml(1651, 3, 600, false, "Beta");
    let footer1 = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="{W_NS}">
  <w:p><w:pPr><w:jc w:val="right"/><w:spacing w:after="240" w:line="360" w:lineRule="auto"/></w:pPr><w:r><w:t>Footer Line One</w:t></w:r></w:p>
  <w:p><w:pPr><w:spacing w:after="240" w:line="360" w:lineRule="auto"/></w:pPr><w:r><w:t>Footer Line Two</w:t></w:r></w:p>
  <w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:p>
</w:ftr>"#
    );
    let body = format!(
        r#"{tbl1}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
{tbl2}
<w:p><w:r><w:t>Done.</w:t></w:r></w:p>
<w:sectPr>
  <w:footerReference w:type="default" r:id="rIdFooter1"/>
  <w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/>
  <w:pgMar w:top="709" w:right="709" w:bottom="1440" w:left="709" w:header="709" w:footer="709" w:gutter="0"/>
</w:sectPr>"#
    );
    build_docx(&DocxParts {
        body,
        settings: Some(settings_with_compat(compat)),
        footer1: Some(footer1),
        ..Default::default()
    })
}

/// Synthetic `pf01`: floating table 1 -> empty page-break paragraph -> floating table 2 (no blank page stranded).
fn fixture_pf01() -> Vec<u8> {
    let tbl1 = float_table_xml(1440, 3, 500, false, "First");
    let tbl2 = float_table_xml(1440, 3, 500, false, "Second");
    let body = format!(
        r#"{tbl1}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
<w:p/>
{tbl2}
<w:p><w:r><w:t>Tail</w:t></w:r></w:p>
<w:sectPr>
  <w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/>
  <w:pgMar w:top="709" w:right="709" w:bottom="1440" w:left="709" w:header="709" w:footer="709" w:gutter="0"/>
</w:sectPr>"#
    );
    build_docx(&DocxParts { body, ..Default::default() })
}

/// Synthetic `pf02`: 25 real body lines followed by a tall full-width floating table (`vertAnchor="page" tblpY="1441"`),
/// matching `29379c07bf` so both Word 365 COM and ibisOffice put the table on page 2 with 0 overlap on page 1.
fn fixture_pf02() -> Vec<u8> {
    let mut body = String::new();
    for i in 1..=25 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>Body line number {i} with visible text content.</w:t></w:r></w:p>"#));
    }
    let mut rows = String::new();
    for r in 1..=12 {
        rows.push_str(&format!(
            r#"<w:tr><w:trPr><w:trHeight w:val="480" w:hRule="atLeast"/></w:trPr><w:tc><w:p><w:r><w:t>Full width floating table row {r}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    body.push_str(&format!(
        r#"<w:tbl>
  <w:tblPr>
    <w:tblW w:w="9360" w:type="dxa"/>
    <w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpX="0" w:tblpY="1441"/>
    <w:tblBorders>
      <w:top w:val="single" w:sz="6" w:color="000000"/>
      <w:bottom w:val="single" w:sz="6" w:color="000000"/>
      <w:left w:val="single" w:sz="6" w:color="000000"/>
      <w:right w:val="single" w:sz="6" w:color="000000"/>
    </w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
  {rows}
</w:tbl>
<w:p><w:r><w:t>After table.</w:t></w:r></w:p>
{}"#,
        letter_sect_pr()
    ));
    build_docx(&DocxParts { body, ..Default::default() })
}

fn comment_xml(id: u32, author: &str, initials: &str, para_id: &str, paragraphs: &[&str]) -> String {
    let mut body = String::new();
    for (idx, text) in paragraphs.iter().enumerate() {
        let pid_attr = if idx + 1 == paragraphs.len() { format!(r#" w14:paraId="{para_id}""#) } else { String::new() };
        body.push_str(&format!(r#"<w:p{pid_attr}><w:r><w:t>{text}</w:t></w:r></w:p>"#));
    }
    format!(r#"<w:comment w:id="{id}" w:author="{author}" w:initials="{initials}" w:date="2026-12-13T00:00:00Z">{body}</w:comment>"#)
}

fn comments_part(inner: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W_NS}" xmlns:w14="{W14_NS}">{inner}</w:comments>"#)
}

fn comments_ext_part(entries: &[(&str, Option<&str>, bool)]) -> String {
    let mut inner = String::new();
    for &(pid, parent, done) in entries {
        let parent_attr = parent.map(|p| format!(r#" w15:paraIdParent="{p}""#)).unwrap_or_default();
        let done_val = if done { "1" } else { "0" };
        inner.push_str(&format!(r#"<w15:commentEx w15:paraId="{pid}"{parent_attr} w15:done="{done_val}"/>"#));
    }
    format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:commentsEx xmlns:w15="{W15_NS}">{inner}</w15:commentsEx>"#)
}

/// `pf03`: single comment from one author (`AR`).
fn fixture_pf03(a4: bool) -> Vec<u8> {
    let sect = if a4 { a4_sect_pr() } else { letter_sect_pr() };
    let body = format!(
        r#"<w:p><w:r><w:t>Before </w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>Target Phrase</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t> after.</w:t></w:r></w:p>{sect}"#
    );
    let comments = comments_part(&comment_xml(0, "Alice Reviewer", "AR", "10000001", &["First note."]));
    build_docx(&DocxParts { body, comments: Some(comments), ..Default::default() })
}

/// `pf04`: 3 comments from 2 authors (`Alice`, `Bob`, `Alice`).
fn fixture_pf04() -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Paragraph one</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Paragraph two</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="2"/><w:r><w:t>Paragraph three</w:t></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}{}",
        comment_xml(0, "Alice", "AL", "20000001", &["Comment one."]),
        comment_xml(1, "Bob", "BO", "20000002", &["Comment two."]),
        comment_xml(2, "Alice", "AL", "20000003", &["Comment three."]),
    );
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), ..Default::default() })
}

/// `pf05`: same author with one active (`done="0"`) and one resolved (`done="1"`) comment.
fn fixture_pf05() -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Active range words</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Resolved range words</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}",
        comment_xml(0, "Alice", "AR", "30000001", &["Open comment text."]),
        comment_xml(1, "Alice", "AR", "30000002", &["Resolved comment text."]),
    );
    let ce = comments_ext_part(&[("30000001", None, false), ("30000002", None, true)]);
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), comments_ext: Some(ce), ..Default::default() })
}

/// `pf06`: threaded parent + 2 replies (`paraIdParent`, author alternation) + 2-paragraph comment from author 2 (`C3`).
fn fixture_pf06() -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/><w:commentRangeStart w:id="2"/><w:r><w:t>Threaded anchor text</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>
<w:p><w:r><w:t>Spacer line one.</w:t></w:r></w:p>
<w:p><w:r><w:t>Spacer line two.</w:t></w:r></w:p>
<w:p><w:r><w:t>Spacer line three.</w:t></w:r></w:p>
<w:p><w:commentRangeStart w:id="3"/><w:r><w:t>Second anchor text</w:t></w:r><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}{}{}",
        comment_xml(0, "Author One", "A1", "40000001", &["Parent note."]),
        comment_xml(1, "Author Two", "B2", "40000002", &["First reply."]),
        comment_xml(2, "Author One", "A1", "40000003", &["Second reply."]),
        comment_xml(3, "Author Three", "C3", "40000004", &["Line one.", "Line two."]),
    );
    let ce = comments_ext_part(&[
        ("40000001", None, false),
        ("40000002", Some("40000001"), false),
        ("40000003", Some("40000001"), false),
        ("40000004", None, false),
    ]);
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), comments_ext: Some(ce), ..Default::default() })
}

/// `pf07`: line 1 has Bob's `w:ins`/`w:del`, line 2 has Alice's comment -> Bob is index 0 (red), Alice is index 1 (blue).
fn fixture_pf07() -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:r><w:t>Start </w:t></w:r><w:ins w:id="1" w:author="Bob" w:date="2026-12-13T00:00:00Z"><w:r><w:t>inserted</w:t></w:r></w:ins><w:del w:id="2" w:author="Bob" w:date="2026-12-13T00:00:00Z"><w:r><w:delText>removed</w:delText></w:r></w:del></w:p>
<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Commented line</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = comment_xml(0, "Alice", "AL", "50000001", &["Alice note."]);
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), ..Default::default() })
}

/// `pf08`: empty initials `[1]` with a moderately long sentence that fits on 1 line in Word 365 (`YuGothic-Light`), plus an orphan comment `id="1"`.
fn fixture_pf08() -> Vec<u8> {
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Anchored word</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}",
        comment_xml(0, "Empty Initials", "", "60000001", &["Single line note here."]),
        comment_xml(1, "Orphan Author", "OR", "60000002", &["Orphan comment should not print."]),
    );
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), ..Default::default() })
}

/// `pf09`: table cell comment + multi-paragraph comment + end-of-paragraph comment + comment reference inside `w:del`.
fn fixture_pf09() -> Vec<u8> {
    let body = format!(
        r#"<w:tbl>
  <w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr>
  <w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
  <w:tr>
    <w:tc><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Cell text</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p></w:tc>
    <w:tc><w:p><w:r><w:t>Other cell</w:t></w:r></w:p></w:tc>
  </w:tr>
</w:tbl>
<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Multi para start</w:t></w:r></w:p>
<w:p><w:r><w:t>Multi para end</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>
<w:p><w:r><w:t>End of para</w:t></w:r><w:commentRangeStart w:id="2"/><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>
<w:p><w:r><w:t>Before del </w:t></w:r><w:commentRangeStart w:id="3"/><w:del w:id="10" w:author="Editor" w:date="2026-12-13T00:00:00Z"><w:r><w:delText>deleted words</w:delText></w:r></w:del><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}{}{}{}",
        comment_xml(0, "A", "A", "70000001", &["In cell."]),
        comment_xml(1, "A", "A", "70000002", &["Multi para."]),
        comment_xml(2, "A", "A", "70000003", &["Para end."]),
        comment_xml(3, "A", "A", "70000004", &["On del."]),
        comment_xml(99, "Orphan", "OR", "70000099", &["Orphan."]),
    );
    build_docx(&DocxParts { body, comments: Some(comments_part(&c)), ..Default::default() })
}

/// `pf10`: `n` distinct authors, one comment each on separate paragraphs.
fn fixture_pf10(count: usize) -> Vec<u8> {
    let mut body = String::new();
    let mut comments = String::new();
    for i in 0..count {
        body.push_str(&format!(
            r#"<w:p><w:commentRangeStart w:id="{i}"/><w:r><w:t>Author line {i} text</w:t></w:r><w:commentRangeEnd w:id="{i}"/><w:r><w:commentReference w:id="{i}"/></w:r></w:p>"#
        ));
        comments.push_str(&comment_xml(i as u32, &format!("Author{i:02}"), &format!("A{i}"), &format!("8000{i:04}"), &[&format!("Note {i}.")]));
    }
    body.push_str(letter_sect_pr());
    build_docx(&DocxParts { body, comments: Some(comments_part(&comments)), ..Default::default() })
}

/// `pf11`: no comments, only `w:rPrChange` and `w:pPrChange` (D2: must NOT open markup pane).
fn fixture_pf11() -> Vec<u8> {
    let body = format!(
        r#"<w:p>
  <w:pPr>
    <w:jc w:val="center"/>
    <w:pPrChange w:id="1" w:author="Bob" w:date="2026-12-13T00:00:00Z"><w:pPr><w:jc w:val="left"/></w:pPr></w:pPrChange>
  </w:pPr>
  <w:r>
    <w:rPr><w:b/><w:rPrChange w:id="2" w:author="Bob" w:date="2026-12-13T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>
    <w:t>Formatted change without comments.</w:t>
  </w:r>
</w:p>{}"#,
        letter_sect_pr()
    );
    build_docx(&DocxParts { body, ..Default::default() })
}

fn first_page_table_bottom(pag: &flow_layout::Pagination) -> f32 {
    pag.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Cell { y, h, .. } => Some(*y + *h),
            Item::Stroke { y, y2, .. } => Some(y.max(*y2)),
            _ => None,
        })
        .fold(0.0f32, f32::max)
}

#[test]
fn k0192_pf_t01_compat14_float_table_uses_nominal_bottom() {
    let docx = fixture_pf12(Some(14), 0);
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    assert_eq!(pag.pages.len(), 2, "T01 pf12b (compatMode=14) must fit in 2 pages without empty border stub");
    let bottom = first_page_table_bottom(&pag);
    assert!(bottom > 509.0 && bottom <= 523.5, "T01 p1 floating table bottom should lie between footer top and nominal bottom (523.3 pt): got {bottom:.2}");
    let p2_text: String = pag.pages[1]
        .items
        .iter()
        .filter_map(|it| if let Item::Text { text, .. } = it { Some(text.as_str()) } else { None })
        .collect();
    assert!(p2_text.contains("Beta Row 0"), "T01 page 2 must hold table 2 directly: got {p2_text:?}");
}

#[test]
fn k0192_pf_t02_compat15_float_table_respects_footer_bottom() {
    let docx = fixture_pf12(Some(15), 0);
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    assert_eq!(pag.pages.len(), 3, "T02 pf12c (compatMode=15) must split at footer-shrunk text.bottom into 3 pages");
    let bottom = first_page_table_bottom(&pag);
    assert!(bottom <= 510.0, "T02 p1 table bottom should respect footer-shrunk bottom: got {bottom:.2}");
}

#[test]
fn k0192_pf_t03_compat_omitted_float_table_nominal_bottom() {
    let docx = fixture_pf12(None, 0);
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    assert_eq!(pag.pages.len(), 2, "T03 omitted compatMode (legacy <=14) must use nominal bottom and finish in 2 pages");
}

#[test]
fn k0192_pf_t04_float_overlap_guard_and_no_blank_page() {
    // pf02: 25 real body lines + full-width floating table -> 2 pages, 0 overlap on page 1.
    let pf02 = fixture_pf02();
    let pag2 = layout_with_view(&pf02, MarkupView::default(), true, true);
    assert_eq!(pag2.pages.len(), 2, "T04 pf02 must keep 2 pages");
    let p1_cells = pag2.pages[0].items.iter().filter(|it| matches!(it, Item::Cell { .. })).count();
    let p2_cells = pag2.pages[1].items.iter().filter(|it| matches!(it, Item::Cell { .. })).count();
    assert_eq!(p1_cells, 0, "T04 pf02 page 1 must have 0 floating-table cells overlapping body text");
    assert!(p2_cells >= 1, "T04 pf02 page 2 must hold the floating table");

    // pf01: floating table 1 -> empty page-break paragraph -> empty paragraph -> floating table 2 -> 2 pages (no blank page).
    let pf01 = fixture_pf01();
    let pag1 = layout_with_view(&pf01, MarkupView::default(), true, true);
    assert_eq!(pag1.pages.len(), 2, "T04 pf01 must stay 2 pages without stranding an empty-paragraph page");
}

#[test]
fn k0192_pf_t05_compat14_float_table_splits_beyond_margin() {
    // K0192 Phase F2 D4: in compatMode=14, each chunk is bounded by `(chunk_top + (text.bottom - text.top)).min(page_h)`.
    // Increase row height so the 8-row floating table exceeds `(82.55 + H_text)` (~556 pt) and splits across pages
    // without overflowing `page_h` (595.3 pt).
    let docx = fixture_pf12(Some(14), 480);
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    assert!(pag.pages.len() >= 3, "T05 compatMode=14 table exceeding chunk height limit must split to next page");
    let bottom = first_page_table_bottom(&pag);
    assert!(bottom <= 595.5, "T05 p1 table must not overflow past page_h (595.3 pt): got {bottom:.2}");
    assert!(bottom <= 565.0, "T05 p1 table must split at or before compat14 chunk limit (~556 pt): got {bottom:.2}");
}

#[test]
fn k0192_pf_t06_print_comment_highlight_author_color_no_dash() {
    let docx = fixture_pf03(false);
    let pages = export_pdf_bytes(&docx, "t06_pf03", true);
    assert_eq!(pages.len(), 1);
    let pane = pages[0].panes.first().expect("T06 markup pane present");
    let body_highlights: Vec<_> = pages[0].highlights.iter().filter(|(r, _)| r.x1 < pane.x0).collect();
    assert!(
        body_highlights.iter().any(|(_, c)| color_near(*c, 0xF8DCDD, 2)),
        "T06 print body comment highlight must be author 0 fill #F8DCDD: {body_highlights:?}"
    );
    assert!(
        !body_highlights.iter().any(|(_, c)| color_near(*c, 0xFFF2AC, 4)),
        "T06 print must NOT draw screen amber highlight #FFF2AC: {body_highlights:?}"
    );
    let dashed_amber = pages[0]
        .hlines
        .iter()
        .filter(|(r, c)| r.x1 < pane.x0 && color_near(*c, 0xD9822B, 5))
        .count();
    assert_eq!(dashed_amber, 0, "T06 print must draw 0 dashed comment underlines");
    // Also verify layout items directly have 0 underline rects/strokes in body under print=true.
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    let pane_l = layout_pane_left(&pag.pages[0]).expect("T06 layout pane");
    let icon_color = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xd9822b)));
    let body_dash = pag.pages[0].items.iter().filter(|it| match it {
        Item::Rect { x, color, .. } | Item::Stroke { x, color, .. } => *x < pane_l && *color == icon_color,
        _ => false,
    }).count();
    assert_eq!(body_dash, 0, "T06 layout print items must have 0 amber comment dash segments");
}

#[test]
fn k0192_pf_t07_screen_comment_highlight_unchanged() {
    let docx = fixture_pf03(false);
    let pag = layout_with_view(&docx, MarkupView::default(), false, true);
    assert_eq!(pag.pages.len(), 1);
    assert!(layout_pane_left(&pag.pages[0]).is_none(), "T07 screen layout has no print markup pane");
    let amber = hsla(ibis_doc_model::Color { rgb: ibis_doc_model::Rgb(0xfff2ac), alpha: ibis_doc_model::Alpha::from_u8(180), theme: None });
    let has_amber = pag.pages[0].items.iter().any(|it| matches!(it, Item::Rect { color, .. } if *color == amber));
    let has_bubble = pag.pages[0].items.iter().any(|it| matches!(it, Item::CommentBubble { .. }));
    let icon_color = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xd9822b)));
    let has_dash = pag.pages[0].items.iter().any(|it| match it {
        Item::Rect { color, .. } | Item::Stroke { color, .. } => *color == icon_color,
        _ => false,
    });
    assert!(has_amber, "T07 screen must preserve amber comment highlight");
    assert!(has_bubble, "T07 screen must preserve right-margin CommentBubble icon");
    assert!(has_dash, "T07 screen must preserve dashed underline");
}

#[test]
fn k0192_pf_t08_resolved_comment_25pct_tint_in_pdf() {
    let docx = fixture_pf05();
    let pages = export_pdf_bytes(&docx, "t08_pf05", true);
    assert_eq!(pages.len(), 1);
    let pane = pages[0].panes.first().expect("T08 markup pane");
    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 2, "T08 must have 2 balloons (active + resolved): {balloons:?}");
    let active = &balloons[0];
    let resolved = &balloons[1];
    assert!(active.fill.is_some_and(|c| color_near(c, 0xF8DCDD, 2)), "T08 active balloon fill #F8DCDD: {:?}", active.fill);
    assert!(active.stroke.is_some_and(|c| color_near(c, 0xD13438, 2)), "T08 active balloon outline #D13438: {:?}", active.stroke);
    assert!(resolved.fill.is_some_and(|c| color_near(c, 0xFDF7F7, 3)), "T08 resolved balloon fill #FDF7F7: {:?}", resolved.fill);
    assert!(resolved.stroke.is_some_and(|c| color_near(c, 0xF3CBCC, 3)), "T08 resolved balloon outline #F3CBCC: {:?}", resolved.stroke);

    // Check text colours in layout items directly (and PDF glyphs).
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    let pane_l = layout_pane_left(&pag.pages[0]).expect("pane");
    let pane_texts: Vec<_> = pag.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Item::Text { x, y, text, color, .. } = it && *x >= pane_l { Some((*y, text.as_str(), hsla_to_rgb24(*color))) } else { None })
        .collect();
    assert!(
        pane_texts.iter().any(|(_, t, c)| t.contains("Open") && color_near(*c, 0x000000, 2)),
        "T08 active comment text must be black #000000: {pane_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|(_, t, c)| t.contains("Resolved") && color_near(*c, 0xBFBFBF, 3)),
        "T08 resolved comment text must be #BFBFBF: {pane_texts:?}"
    );
    // Body highlights: active #F8DCDD and resolved #FDF7F7.
    let body_highlights: Vec<_> = pages[0].highlights.iter().filter(|(r, _)| r.x1 < pane.x0).collect();
    assert!(body_highlights.iter().any(|(_, c)| color_near(*c, 0xF8DCDD, 2)), "T08 active body highlight #F8DCDD");
    assert!(body_highlights.iter().any(|(_, c)| color_near(*c, 0xFDF7F7, 3)), "T08 resolved body highlight #FDF7F7");
}

#[test]
fn k0192_pf_t09_ten_author_balloon_and_highlight_palette() {
    let docx = fixture_pf10(10);
    let pages = export_pdf_bytes(&docx, "t09_pf10", true);
    assert_eq!(pages.len(), 1);
    let pane = pages[0].panes.first().expect("T09 pane");
    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 10, "T09 must render 10 author balloons");
    let mut body_hl: Vec<(f32, [u8; 4])> = pages[0].highlights.iter().filter(|(r, _)| r.x1 < pane.x0).map(|(r, c)| (r.y0, *c)).collect();
    body_hl.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(body_hl.len() >= 10, "T09 must render 10 body highlights: {}", body_hl.len());
    for (i, &(exp_out, exp_fill)) in PF10_PALETTE.iter().enumerate() {
        assert!(balloons[i].stroke.is_some_and(|c| color_near(c, exp_out, 2)), "T09 author {i} outline mismatch: {:?} vs #{exp_out:06X}", balloons[i].stroke);
        assert!(balloons[i].fill.is_some_and(|c| color_near(c, exp_fill, 2)), "T09 author {i} fill mismatch: {:?} vs #{exp_fill:06X}", balloons[i].fill);
        assert!(body_hl.iter().any(|(_, c)| color_near(*c, exp_fill, 2)), "T09 author {i} body highlight #{exp_fill:06X} missing");
    }
}

#[test]
fn k0192_pf_t10_shared_author_palette_with_tracked_changes() {
    let docx = fixture_pf07();
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    let pane_l = layout_pane_left(&pag.pages[0]).expect("T10 pane");
    // Bob (tracked change) must be red #D13438 (author 0); Alice (comment) must be blue #0078D4 / #D5EDFF (author 1).
    let has_bob_red = pag.pages[0].items.iter().any(|it| match it {
        Item::Text { x, text, color, .. } if *x < pane_l && text.contains("inserted") => color_near(hsla_to_rgb24(*color), 0xD13438, 2),
        _ => false,
    });
    assert!(has_bob_red, "T10 Bob's tracked insertion must be author 0 red #D13438");

    let pages = export_pdf_bytes(&docx, "t10_pf07", true);
    let pane = pages[0].panes.first().expect("T10 PDF pane");
    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 1);
    assert!(balloons[0].stroke.is_some_and(|c| color_near(c, 0x0078D4, 2)), "T10 Alice balloon outline must be author 1 blue #0078D4: {:?}", balloons[0].stroke);
    assert!(balloons[0].fill.is_some_and(|c| color_near(c, 0xD5EDFF, 2)), "T10 Alice balloon fill must be author 1 #D5EDFF: {:?}", balloons[0].fill);
    let body_hl: Vec<_> = pages[0].highlights.iter().filter(|(r, _)| r.x1 < pane.x0).collect();
    assert!(body_hl.iter().any(|(_, c)| color_near(*c, 0xD5EDFF, 2)), "T10 Alice body highlight must be #D5EDFF: {body_hl:?}");
}

#[test]
fn k0192_pf_t11_ja_balloon_label_light_weight_single_line() {
    let prev = crate::shell::i18n::language();
    crate::shell::i18n::show(crate::shell::i18n::Language::Japanese);
    let docx = fixture_pf08();
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    let pane_l = layout_pane_left(&pag.pages[0]).expect("T11 pane");
    let heading_weights: Vec<_> = pag.pages[0]
        .items
        .iter()
        .filter_map(|it| {
            if let Item::Text { x, text, font, .. } = it && *x >= pane_l && text.contains("コメントの追加") {
                Some(font.weight)
            } else {
                None
            }
        })
        .collect();
    assert!(!heading_weights.is_empty(), "T11 Japanese balloon heading must exist");
    for w in &heading_weights {
        assert!(*w <= gpui_kit::FontWeight::NORMAL, "T11 Japanese heading must be non-bold: got {w:?}");
    }
    let pages = export_pdf_bytes(&docx, "t11_pf08", true);
    crate::shell::i18n::show(prev);

    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 1, "T11 pf08 must render 1 balloon (orphan excluded)");
    let h = balloons[0].rect.height();
    assert!(near(h, 13.2, 1.0), "T11 pf08 balloon height must fit on 1 line (13.2 +- 1.0 pt): got {h:.2}");
}

#[test]
fn k0192_pf_t12_threaded_replies_and_multipara_balloon() {
    let docx = fixture_pf06();
    let pages = export_pdf_bytes(&docx, "t12_pf06", true);
    assert_eq!(pages.len(), 1);
    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 4, "T12 pf06 must render 4 balloons: {balloons:?}");
    let texts: Vec<String> = balloons.iter().map(|b| text_in(&pages[0], &b.rect)).collect();
    assert!(texts[0].contains("[A11]"), "T12 balloon 0 mark [A11]: {}", texts[0]);
    assert!(texts[1].contains("[B22R1]"), "T12 balloon 1 mark [B22R1]: {}", texts[1]);
    assert!(texts[2].contains("[A13R1]"), "T12 balloon 2 mark [A13R1]: {}", texts[2]);
    assert!(texts[3].contains("[C34]"), "T12 balloon 3 mark [C34]: {}", texts[3]);
    assert!(balloons[0].stroke.is_some_and(|c| color_near(c, 0xD13438, 2)), "T12 A1 red");
    assert!(balloons[1].stroke.is_some_and(|c| color_near(c, 0x0078D4, 2)), "T12 B2 blue");
    assert!(balloons[2].stroke.is_some_and(|c| color_near(c, 0xD13438, 2)), "T12 A1 reply red");
    assert!(balloons[3].stroke.is_some_and(|c| color_near(c, 0x5C2E91, 2)), "T12 C3 purple #5C2E91: {:?}", balloons[3].stroke);
    assert!(balloons[3].fill.is_some_and(|c| color_near(c, 0xEADFF4, 2)), "T12 C3 fill #EADFF4: {:?}", balloons[3].fill);
    let h3 = balloons[3].rect.height();
    assert!(near(h3, 21.6, 1.5), "T12 2-paragraph comment height ~21.6 pt: got {h3:.2}");
    for pair in balloons.windows(2) {
        assert!(pair[1].rect.y0 >= pair[0].rect.y1 - 0.1, "T12 balloons must not overlap");
    }
}

#[test]
fn k0192_pf_t13_comment_anchors_table_multiparagraph_and_orphan() {
    let docx = fixture_pf09();
    let pages = export_pdf_bytes(&docx, "t13_pf09", true);
    assert_eq!(pages.len(), 1);
    let balloons = pane_balloons(&pages[0]);
    assert_eq!(balloons.len(), 4, "T13 must render 4 anchored comments and exclude orphan id=99: {balloons:?}");
    let all_text: String = balloons.iter().map(|b| text_in(&pages[0], &b.rect)).collect();
    assert!(!all_text.contains("Orphan"), "T13 orphan comment must not be printed");
    assert!(all_text.contains("In cell") && all_text.contains("Multi para") && all_text.contains("Para end") && all_text.contains("On del"));
    for pair in balloons.windows(2) {
        assert!(pair[1].rect.y0 >= pair[0].rect.y1 - 0.1, "T13 balloons ordered top to bottom without overlap");
    }
}

#[test]
fn k0192_pf_t14_resolved_thread_and_overlapping_ranges() {
    // Parent done=1 + child done=0, parent done=0 + child done=1, plus overlapping ranges on the same run.
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeStart w:id="1"/><w:r><w:t>Thread one overlap</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="2"/><w:commentRangeStart w:id="3"/><w:r><w:t>Thread two overlap</w:t></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        "{}{}{}{}",
        comment_xml(0, "Alice", "A", "90000001", &["Resolved parent."]),
        comment_xml(1, "Bob", "B", "90000002", &["Active reply."]),
        comment_xml(2, "Alice", "A", "90000003", &["Active parent."]),
        comment_xml(3, "Bob", "B", "90000004", &["Resolved reply."]),
    );
    let ce = comments_ext_part(&[
        ("90000001", None, true),
        ("90000002", Some("90000001"), false),
        ("90000003", None, false),
        ("90000004", Some("90000003"), true),
    ]);
    let docx = build_docx(&DocxParts { body, comments: Some(comments_part(&c)), comments_ext: Some(ce), ..Default::default() });
    let pag = layout_with_view(&docx, MarkupView::default(), true, true);
    let pane_l = layout_pane_left(&pag.pages[0]).expect("T14 pane");
    // Only 1 highlight Rect per overlapping text run (no stacked double-painting).
    let body_rects: Vec<_> = pag.pages[0]
        .items
        .iter()
        .filter(|it| matches!(it, Item::Rect { x, w, .. } if *x < pane_l && *w > 10.0))
        .collect();
    assert_eq!(body_rects.len(), 2, "T14 overlapping comments must emit exactly 1 highlight Rect per paragraph run, not stacked duplicates: {body_rects:?}");
    let pages = export_pdf_bytes(&docx, "t14_resolved_overlap", true);
    assert_eq!(pane_balloons(&pages[0]).len(), 4);
}

#[test]
fn k0192_pf_t15_markup_pane_geometry_matches_windows_word() {
    let letter_pages = export_pdf_bytes(&fixture_pf03(false), "t15_letter", true);
    let lp = letter_pages[0].panes.first().expect("T15 letter pane");
    assert!(near(lp.x0, 416.7, 0.5) && near(lp.y0, 95.3, 0.5) && near(lp.width(), 195.3, 0.5) && near(lp.height(), 601.1, 0.5), "T15 Letter pane mismatch: {lp:?}");

    let a4_pages = export_pdf_bytes(&fixture_pf03(true), "t15_a4", true);
    let ap = a4_pages[0].panes.first().expect("T15 A4 pane");
    assert!(near(ap.x0, 401.0, 0.5) && near(ap.y0, 103.5, 0.5) && near(ap.width(), 194.1, 0.5) && near(ap.height(), 635.0, 0.5), "T15 A4 pane mismatch: {ap:?}");
}

#[test]
fn k0192_pf_t16_untouched_modes_no_fmt_pane_and_regressions() {
    let pf03 = fixture_pf03(false);
    // (a) print_markup=false -> 0 highlights, 0 panes, unscaled (verify both layout items and exported PDF).
    let pag_no_mk = layout_with_view(&pf03, MarkupView::default(), true, false);
    assert!(layout_pane_left(&pag_no_mk.pages[0]).is_none(), "T16 print_markup=false layout must have no pane");
    assert_eq!(pag_no_mk.pages[0].items.iter().filter(|it| matches!(it, Item::Rect { .. })).count(), 0, "T16 print_markup=false layout must emit 0 highlight rects");
    let no_mk = export_pdf_bytes(&pf03, "t16_no_mk", false);
    assert!(no_mk[0].panes.is_empty(), "T16 print_markup=false must have no pane");
    assert!(
        !no_mk[0].highlights.iter().any(|(_, c)| color_near(*c, 0xF8DCDD, 6) || color_near(*c, 0xFFF2AC, 6)),
        "T16 print_markup=false PDF must have 0 comment highlights: {:?}",
        no_mk[0].highlights
    );

    // MarkupDisplayMode::None and Original -> 0 highlights, 0 panes (#436 boundary preserved).
    for mode in [MarkupDisplayMode::None, MarkupDisplayMode::Original] {
        let view = MarkupView { mode, ..Default::default() };
        let pag = layout_with_view(&pf03, view, true, true);
        assert!(layout_pane_left(&pag.pages[0]).is_none(), "T16 {mode:?} must have no pane");
        let rects = pag.pages[0].items.iter().filter(|it| matches!(it, Item::Rect { .. })).count();
        assert_eq!(rects, 0, "T16 {mode:?} must emit 0 comment highlights");
    }

    // (b) pf11 (rPrChange / pPrChange only, no comments) -> no pane, unscaled (D2).
    let pf11 = fixture_pf11();
    let pages11 = export_pdf_bytes(&pf11, "t16_pf11", true);
    assert!(pages11[0].panes.is_empty(), "T16 pf11 (format changes only) must NOT open markup pane (D2)");
}

#[test]
fn k0192_pf_t17_edge_many_authors_empty_and_cyclic_parents() {
    // 16 authors -> wraps cleanly across 14-colour palette.
    let docx16 = fixture_pf10(16);
    let pages16 = export_pdf_bytes(&docx16, "t17_16authors", true);
    let b16 = pane_balloons(&pages16[0]);
    assert_eq!(b16.len(), 16, "T17 16 authors must all render");
    assert!(b16[14].stroke.is_some_and(|c| color_near(c, PF10_PALETTE[0].0, 2)), "T17 author 14 wraps to index 0");
    assert!(b16[15].stroke.is_some_and(|c| color_near(c, PF10_PALETTE[1].0, 2)), "T17 author 15 wraps to index 1");

    // Empty comment text, empty author/initials, missing parent, self-parent, and 2-node cyclic parent.
    let body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Empty note</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="1"/><w:r><w:t>Self parent</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="2"/><w:r><w:t>Cycle A</w:t></w:r><w:commentRangeEnd w:id="2"/><w:r><w:commentReference w:id="2"/></w:r></w:p>
<w:p><w:commentRangeStart w:id="3"/><w:r><w:t>Cycle B</w:t></w:r><w:commentRangeEnd w:id="3"/><w:r><w:commentReference w:id="3"/></w:r></w:p>
{}"#,
        letter_sect_pr()
    );
    let c = format!(
        r#"<w:comment w:id="0" w:author="" w:initials="" w:date="2026-12-13T00:00:00Z"/>{}{}{}"#,
        comment_xml(1, "Self", "SF", "A0000001", &["Self parent note."]),
        comment_xml(2, "CycA", "CA", "A0000002", &["Cycle A note."]),
        comment_xml(3, "CycB", "CB", "A0000003", &["Cycle B note."]),
    );
    let ce = comments_ext_part(&[
        ("A0000001", Some("A0000001"), false),
        ("A0000002", Some("A0000003"), false),
        ("A0000003", Some("A0000002"), false),
        ("MISSING1", Some("MISSING2"), false),
    ]);
    let docx_edge = build_docx(&DocxParts { body, comments: Some(comments_part(&c)), comments_ext: Some(ce), ..Default::default() });
    let pages_edge = export_pdf_bytes(&docx_edge, "t17_edges", true);
    assert_eq!(pages_edge.len(), 1);
    let be = pane_balloons(&pages_edge[0]);
    assert_eq!(be.len(), 4, "T17 all 4 malformed-metadata comments must render safely without panic/loop");
    for b in &be {
        assert!(b.rect.x0.is_finite() && b.rect.y0.is_finite() && b.rect.height() >= 8.0, "T17 finite box geometry: {b:?}");
    }
}

#[test]
fn k0192_pf_t18_edge_25_balloons_truncation_and_empty_body() {
    // 25 multi-line comments on 1 page -> all fit within text_area[3], no overlap, truncation `...` emitted.
    let mut body = String::new();
    let mut comments = String::new();
    for i in 0..25 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:spacing w:after="40" w:line="240" w:lineRule="auto"/></w:pPr><w:commentRangeStart w:id="{i}"/><w:r><w:t>Line {i}</w:t></w:r><w:commentRangeEnd w:id="{i}"/><w:r><w:commentReference w:id="{i}"/></w:r></w:p>"#
        ));
        comments.push_str(&comment_xml(
            i as u32,
            "Reviewer",
            "RV",
            &format!("B000{i:04}"),
            &["First comment paragraph with enough words to wrap across multiple lines inside the balloon.", "Second paragraph."],
        ));
    }
    body.push_str(letter_sect_pr());
    let docx25 = build_docx(&DocxParts { body, comments: Some(comments_part(&comments)), ..Default::default() });
    let pag25 = layout_with_view(&docx25, MarkupView::default(), true, true);
    assert_eq!(pag25.pages.len(), 1, "T18 25 short lines must remain 1 page");
    let pane_l = layout_pane_left(&pag25.pages[0]).expect("T18 pane");
    let boxes: Vec<(f32, f32)> = pag25.pages[0]
        .items
        .iter()
        .filter_map(|it| if let Item::RoundBox { x, y, w, h, .. } = it && *x >= pane_l && *w > 50.0 { Some((*y, *y + *h)) } else { None })
        .collect();
    assert_eq!(boxes.len(), 25, "T18 all 25 balloons placed");
    let has_more = pag25.pages[0].items.iter().any(|it| matches!(it, Item::Text { x, text, .. } if *x >= pane_l && text.as_ref() == "..."));
    assert!(has_more, "T18 truncated balloons must show '...' mark");
    for pair in boxes.windows(2) {
        assert!(pair[1].0 >= pair[0].1 - 0.1, "T18 25 balloons must not overlap: {pair:?}");
    }

    // Empty body (0 characters) + 1 comment -> safe layout & PDF export without panic.
    let empty_body = format!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>{}"#,
        letter_sect_pr()
    );
    let empty_docx = build_docx(&DocxParts {
        body: empty_body,
        comments: Some(comments_part(&comment_xml(0, "Alice", "AL", "C0000001", &["Comment on empty body."]))),
        ..Default::default()
    });
    let empty_pages = export_pdf_bytes(&empty_docx, "t18_empty_body", true);
    assert_eq!(empty_pages.len(), 1);
    assert_eq!(pane_balloons(&empty_pages[0]).len(), 1, "T18 empty-body comment renders safely");
}

#[test]
fn k0192_pf_t19_roundtrip_compat14_done_and_threads() {
    let roundtrip = |docx: &[u8]| -> Vec<u8> {
        let opened = ibis_formats::open(docx).expect("open docx");
        opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save docx")
    };

    // pf12b: compatMode=14 preserved -> still 2 pages.
    let rt12 = roundtrip(&fixture_pf12(Some(14), 0));
    let pres12 = ibis_formats::read(&rt12).expect("reopen pf12b");
    assert_eq!(pres12.flow.as_ref().unwrap().compat_mode, Some(14), "T19 compatMode=14 preserved");
    assert_eq!(layout_with_view(&rt12, MarkupView::default(), true, true).pages.len(), 2, "T19 pf12b stays 2 pages after roundtrip");

    // pf04: 2 authors preserved.
    let rt04 = roundtrip(&fixture_pf04());
    let p04 = export_pdf_bytes(&rt04, "t19_rt04", true);
    let b04 = pane_balloons(&p04[0]);
    assert_eq!(b04.len(), 3);
    assert!(b04[0].stroke.is_some_and(|c| color_near(c, 0xD13438, 2)) && b04[1].stroke.is_some_and(|c| color_near(c, 0x0078D4, 2)));

    // pf05: w15:done="1" preserved -> resolved tint survives roundtrip.
    let rt05 = roundtrip(&fixture_pf05());
    let p05 = export_pdf_bytes(&rt05, "t19_rt05", true);
    let b05 = pane_balloons(&p05[0]);
    assert_eq!(b05.len(), 2);
    assert!(b05[1].fill.is_some_and(|c| color_near(c, 0xFDF7F7, 3)), "T19 resolved fill survives roundtrip: {:?}", b05[1].fill);
    assert!(b05[1].stroke.is_some_and(|c| color_near(c, 0xF3CBCC, 3)), "T19 resolved outline survives roundtrip: {:?}", b05[1].stroke);

    // pf06: paraIdParent threads preserved.
    let rt06 = roundtrip(&fixture_pf06());
    let p06 = export_pdf_bytes(&rt06, "t19_rt06", true);
    let b06 = pane_balloons(&p06[0]);
    assert_eq!(b06.len(), 4);
    assert!(text_in(&p06[0], &b06[1].rect).contains("[B22R1]"), "T19 reply mark survives roundtrip");
    assert!(b06[3].stroke.is_some_and(|c| color_near(c, 0x5C2E91, 2)), "T19 3rd author purple survives roundtrip");
}

#[test]
fn k0192_pf_t20_word365_com_probe_self_verification() {
    let probes: Vec<(&str, Vec<u8>)> = vec![
        ("pf01", fixture_pf01()),
        ("pf02", fixture_pf02()),
        ("pf03", fixture_pf03(false)),
        ("pf04", fixture_pf04()),
        ("pf05", fixture_pf05()),
        ("pf06", fixture_pf06()),
        ("pf07", fixture_pf07()),
        ("pf08", fixture_pf08()),
        ("pf09", fixture_pf09()),
        ("pf10", fixture_pf10(10)),
        ("pf12b", fixture_pf12(Some(14), 0)),
        ("pf12c", fixture_pf12(Some(15), 0)),
    ];

    if let Ok(dump) = std::env::var("IBIS_K0192_PHASE_F_DUMP_DIR") {
        let dir = std::path::PathBuf::from(dump);
        std::fs::create_dir_all(&dir).expect("create dump dir");
        for (name, bytes) in &probes {
            std::fs::write(dir.join(format!("{name}.docx")), bytes).expect("write probe docx");
        }
    }

    let Ok(word_dir) = std::env::var("IBIS_K0192_PHASE_F_WORD_PDFS") else {
        return;
    };
    let word_dir = std::path::PathBuf::from(word_dir);
    let prev = crate::shell::i18n::language();
    crate::shell::i18n::show(crate::shell::i18n::Language::Japanese);
    for (name, bytes) in &probes {
        let word_pdf = std::fs::read(word_dir.join(format!("{name}.pdf"))).unwrap_or_else(|e| panic!("missing Word PDF for {name}: {e}"));
        let wp = read_pdf(&word_pdf);
        let ip = export_pdf_bytes(bytes, &format!("t20_{name}"), true);
        assert_eq!(ip.len(), wp.len(), "T20 {name}: page count ibis={} vs Word={}", ip.len(), wp.len());
        assert_eq!(ip[0].panes.is_empty(), wp[0].panes.is_empty(), "T20 {name}: markup pane presence mismatch");
        if let (Some(ipane), Some(wpane)) = (ip[0].panes.first(), wp[0].panes.first()) {
            assert!(
                near(ipane.x0, wpane.x0, 1.0) && near(ipane.y0, wpane.y0, 1.0) && near(ipane.width(), wpane.width(), 1.0),
                "T20 {name}: pane geometry ibis={ipane:?} vs Word={wpane:?}"
            );
        }
        let ib = pane_balloons(&ip[0]);
        let wb = pane_balloons(&wp[0]);
        assert_eq!(ib.len(), wb.len(), "T20 {name}: balloon count ibis={} vs Word={}", ib.len(), wb.len());
        for (idx, (a, b)) in ib.iter().zip(wb.iter()).enumerate() {
            if let (Some(af), Some(bf)) = (a.fill, b.fill) {
                assert!(
                    af[0].abs_diff(bf[0]) <= 3 && af[1].abs_diff(bf[1]) <= 3 && af[2].abs_diff(bf[2]) <= 3,
                    "T20 {name} balloon {idx} fill ibis={af:?} vs Word={bf:?}"
                );
            }
            if let (Some(as_), Some(bs)) = (a.stroke, b.stroke) {
                assert!(
                    as_[0].abs_diff(bs[0]) <= 3 && as_[1].abs_diff(bs[1]) <= 3 && as_[2].abs_diff(bs[2]) <= 3,
                    "T20 {name} balloon {idx} outline ibis={as_:?} vs Word={bs:?}"
                );
            }
        }
    }
    crate::shell::i18n::show(prev);
}
