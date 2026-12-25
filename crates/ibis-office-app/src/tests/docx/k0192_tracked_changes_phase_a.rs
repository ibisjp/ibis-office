// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Tracked Changes Phase A (independent test design: `tasks/doc/test-design/K0192-tracked-changes-phase-a.md`).
//! Requirements R01-R12, design decisions D1-D3, tests T01-T23.
//!
//! Every fixture is a synthetic in-memory OOXML document with invented English text (zero third-party/corpus data).
//! When `IBIS_K0192_TC_WORD_PDFS` points to a directory of Word 365 COM PDFs (`tc01_insert_delete_single.pdf`, ...),
//! T23 verifies those Word 365 PDFs directly against the same geometric and colour expectations.

use std::sync::Arc;

use crate::export::{Format, Options, export};
use ibis_office_docx::flow_layout::{self, Item, MarkupDisplayMode, MarkupView};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};
use ibis_office_render::shape_view::hsla;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

#[derive(Clone, Debug)]
struct VBar {
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    rgba: [u8; 4],
}

impl VBar {
    fn w(&self) -> f32 {
        self.x1 - self.x0
    }
}

#[derive(Clone, Debug)]
struct HLine {
    y0: f32,
    y1: f32,
    rgba: [u8; 4],
}

struct PdfPage {
    vbars: Vec<VBar>,
    hlines: Vec<HLine>,
    panes: Vec<PdfRect>,
    glyph_fills: Vec<(PdfRect, [u8; 4])>,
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

fn read_pdf(pdf: &[u8]) -> Vec<PdfPage> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_count = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages").len();
    let mut pages = Vec::with_capacity(page_count);
    for page_index in 0..page_count {
        let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut vbars = Vec::new();
        let mut hlines = Vec::new();
        let mut panes = Vec::new();
        let mut glyph_fills = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                    if is_grey_pane(*fill_rgba) && r.height() > 100.0 && r.width() > 30.0 {
                        panes.push(r);
                    } else if let Some(c) = *fill_rgba {
                        if r.height() >= 5.0 && r.width() <= 3.0 {
                            vbars.push(VBar { x0: r.x0, x1: r.x1, y0: r.y0, y1: r.y1, rgba: c });
                        } else if r.width() >= 5.0 && r.height() <= 2.0 {
                            hlines.push(HLine { y0: r.y0, y1: r.y1, rgba: c });
                        }
                    }
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
                    let r = PdfRect { x0: bounds.x0.min(bounds.x1), y0: bounds.y0.min(bounds.y1), x1: bounds.x0.max(bounds.x1), y1: bounds.y0.max(bounds.y1) };
                    if is_grey_pane(*fill_rgba) && r.height() > 100.0 && r.width() > 30.0 {
                        panes.push(r);
                    } else {
                        if let Some(c) = *fill_rgba {
                            if r.width() > 0.1 && r.height() > 1.5 && r.height() < 30.0 && r.width() < 30.0 {
                                glyph_fills.push((r, c));
                            }
                        }
                        if let Some(c) = fill_rgba.or(*stroke_rgba) {
                            if r.height() >= 5.0 && r.width() <= 3.0 {
                                vbars.push(VBar { x0: r.x0, x1: r.x1, y0: r.y0, y1: r.y1, rgba: c });
                            } else if r.width() >= 5.0 && r.height() <= 2.0 {
                                hlines.push(HLine { y0: r.y0, y1: r.y1, rgba: c });
                            }
                        }
                    }
                }
                DisplayCmd::DrawGlyphRun { origin: (x, y), font_size, rgba, .. }
                | DisplayCmd::DrawStyledGlyphRun { origin: (x, y), font_size, rgba, .. } => {
                    let r = PdfRect { x0: *x, y0: *y - *font_size, x1: *x + *font_size, y1: *y };
                    glyph_fills.push((r, *rgba));
                }
                _ => {}
            }
        }
        pages.push(PdfPage {
            vbars,
            hlines,
            panes,
            glyph_fills,
            chars: scene.text_index.chars,
        });
    }
    pages
}

fn export_pdf_bytes(docx_bytes: &[u8], name: &str, print_markup: bool) -> Vec<PdfPage> {
    export_pdf_of(ibis_formats::read(docx_bytes).expect("read synthetic docx"), name, print_markup)
}

fn export_pdf_of(presentation: ibis_doc_model::Presentation, name: &str, print_markup: bool) -> Vec<PdfPage> {
    let out_dir = crate::test_support::private_dir(&format!("k0192_tc_{name}_{}", if print_markup { "mk" } else { "clean" }));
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

fn find_word(page: &PdfPage, needle: &str) -> Option<PdfRect> {
    let want: Vec<char> = needle.chars().filter(|c| !c.is_whitespace()).collect();
    if want.is_empty() {
        return None;
    }
    let chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    (0..=chars.len().saturating_sub(want.len())).find_map(|i| {
        let slice = &chars[i..i + want.len()];
        slice.iter().map(|c| c.ch).eq(want.iter().copied()).then(|| {
            slice.iter().fold(slice[0].rect_pt, |r, c| PdfRect {
                x0: r.x0.min(c.rect_pt.x0),
                y0: r.y0.min(c.rect_pt.y0),
                x1: r.x1.max(c.rect_pt.x1),
                y1: r.y1.max(c.rect_pt.y1),
            })
        })
    })
}

fn run_color_of(page: &PdfPage, needle: &str) -> Option<[u8; 4]> {
    let rect = find_word(page, needle)?;
    page.glyph_fills.iter().find_map(|(r, c)| {
        let cx = (r.x0 + r.x1) * 0.5;
        let cy = (r.y0 + r.y1) * 0.5;
        (cx >= rect.x0 - 0.5 && cx <= rect.x1 + 0.5 && cy >= rect.y0 - 1.0 && cy <= rect.y1 + 1.0).then_some(*c)
    })
}

fn margin_vbars(page: &PdfPage, max_x: f32) -> Vec<&VBar> {
    page.vbars.iter().filter(|b| b.x0 < max_x && color_near(b.rgba, 0x000000, 3)).collect()
}

// ---- Minimal synthetic OOXML builder ----

const DEFAULT_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Yu Mincho"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Header">
    <w:name w:val="header"/><w:basedOn w:val="Normal"/><w:link w:val="HeaderChar"/>
    <w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>
  </w:style>
  <w:style w:type="character" w:customStyle="1" w:styleId="HeaderChar">
    <w:name w:val="Header Char"/><w:basedOn w:val="DefaultParagraphFont"/><w:link w:val="Header"/>
  </w:style>
  <w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/></w:style>
</w:styles>"#;

const DEFAULT_SECT: &str = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;

struct DocSpec<'a> {
    body: &'a str,
    sect: &'a str,
    styles: &'a str,
    headers: Vec<(&'a str, &'a str, &'a str)>, // (rid, type: default|first|even, xml)
    footers: Vec<(&'a str, &'a str, &'a str)>,
    comments: Option<&'a str>,
    settings: Option<&'a str>,
}

impl<'a> Default for DocSpec<'a> {
    fn default() -> Self {
        Self { body: "", sect: DEFAULT_SECT, styles: DEFAULT_STYLES, headers: Vec::new(), footers: Vec::new(), comments: None, settings: None }
    }
}

fn build_docx(spec: DocSpec<'_>) -> Vec<u8> {
    let mut zip = ZipWriter::new();
    let mut extra_ct = String::new();
    let mut extra_rels = String::new();
    let mut sect_refs = String::new();
    for (idx, (rid, kind, xml)) in spec.headers.iter().enumerate() {
        let fname = format!("header{}.xml", idx + 1);
        extra_ct.push_str(&format!("<Override PartName=\"/word/{fname}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>"));
        extra_rels.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"{fname}\"/>"));
        sect_refs.push_str(&format!("<w:headerReference w:type=\"{kind}\" r:id=\"{rid}\"/>"));
        zip.add(&format!("word/{fname}"), EntryMeta::new(), xml.as_bytes()).unwrap();
    }
    for (idx, (rid, kind, xml)) in spec.footers.iter().enumerate() {
        let fname = format!("footer{}.xml", idx + 1);
        extra_ct.push_str(&format!("<Override PartName=\"/word/{fname}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>"));
        extra_rels.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"{fname}\"/>"));
        sect_refs.push_str(&format!("<w:footerReference w:type=\"{kind}\" r:id=\"{rid}\"/>"));
        zip.add(&format!("word/{fname}"), EntryMeta::new(), xml.as_bytes()).unwrap();
    }
    if let Some(cxml) = spec.comments {
        extra_ct.push_str("<Override PartName=\"/word/comments.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml\"/>");
        extra_rels.push_str("<Relationship Id=\"rIdComments\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"comments.xml\"/>");
        zip.add("word/comments.xml", EntryMeta::new(), cxml.as_bytes()).unwrap();
    }
    if let Some(sxml) = spec.settings {
        extra_ct.push_str("<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>");
        extra_rels.push_str("<Relationship Id=\"rIdSettings\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>");
        zip.add("word/settings.xml", EntryMeta::new(), sxml.as_bytes()).unwrap();
    }
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>{extra_ct}</Types>"#
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>{extra_rels}</Relationships>"#
    );
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{}<w:sectPr>{}{}</w:sectPr></w:body></w:document>"#,
        spec.body, sect_refs, spec.sect
    );
    for (path, content) in [
        ("[Content_Types].xml", ct.as_str()),
        ("_rels/.rels", root_rels),
        ("word/_rels/document.xml.rels", doc_rels.as_str()),
        ("word/styles.xml", spec.styles),
        ("word/document.xml", doc_xml.as_str()),
    ] {
        zip.add(path, EntryMeta::new(), content.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

fn tc01_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p><w:r><w:t>Unchanged paragraph one before revisions.</w:t></w:r></w:p>
            <w:p>
              <w:r><w:t>Alpha </w:t></w:r>
              <w:ins w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>inserted long phrase that continues across enough words to wrap onto a second line cleanly when laid out on a standard letter page with one inch margins on both sides</w:t></w:r></w:ins>
              <w:r><w:t> middle </w:t></w:r>
              <w:del w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>removed words</w:delText></w:r></w:del>
              <w:r><w:t> tail.</w:t></w:r>
            </w:p>
            <w:p><w:ins w:id="3" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>Second consecutive revised paragraph.</w:t></w:r></w:ins></w:p>
            <w:p><w:r><w:t>Unchanged separator paragraph.</w:t></w:r></w:p>
            <w:p><w:del w:id="4" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>Separated deleted paragraph.</w:delText></w:r></w:del></w:p>
        "#,
        ..Default::default()
    })
}

fn tc02_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p><w:ins w:id="1" w:author="Author A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>AlphaA</w:t></w:r></w:ins></w:p>
            <w:p><w:ins w:id="2" w:author="Author B" w:date="2026-01-01T00:00:00Z"><w:r><w:t>BravoB</w:t></w:r></w:ins></w:p>
            <w:p><w:ins w:id="3" w:author="Author C" w:date="2026-01-01T00:00:00Z"><w:r><w:t>CharlieC</w:t></w:r></w:ins></w:p>
            <w:p><w:ins w:id="4" w:author="Author D" w:date="2026-01-01T00:00:00Z"><w:r><w:t>DeltaD</w:t></w:r></w:ins></w:p>
        "#,
        ..Default::default()
    })
}

fn tc03_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p>
              <w:r><w:t>Source: </w:t></w:r>
              <w:moveFromRangeStart w:id="1" w:name="m1" w:author="Author Move" w:date="2026-01-01T00:00:00Z"/>
              <w:moveFrom w:id="2" w:author="Author Move" w:date="2026-01-01T00:00:00Z"><w:r><w:t>MovedFromText</w:t></w:r></w:moveFrom>
              <w:moveFromRangeEnd w:id="1"/>
            </w:p>
            <w:p>
              <w:r><w:t>Target: </w:t></w:r>
              <w:moveToRangeStart w:id="3" w:name="m1" w:author="Author Move" w:date="2026-01-01T00:00:00Z"/>
              <w:moveTo w:id="4" w:author="Author Move" w:date="2026-01-01T00:00:00Z"><w:r><w:t>MovedToText</w:t></w:r></w:moveTo>
              <w:moveToRangeEnd w:id="3"/>
            </w:p>
        "#,
        ..Default::default()
    })
}

fn tc04_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p><w:r><w:t>Before table</w:t></w:r></w:p>
            <w:tbl>
              <w:tblPr><w:tblW w:w="9360" w:type="dxa"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr>
              <w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid>
              <w:tr><w:tc><w:p><w:r><w:t>Row1Unchanged</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell1B</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:tc><w:p><w:ins w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>Cell2AIns</w:t></w:r></w:ins></w:p></w:tc><w:tc><w:p><w:del w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>Cell2BDel</w:delText></w:r></w:del></w:p></w:tc></w:tr>
              <w:tr><w:trPr><w:ins w:id="3" w:author="Author One" w:date="2026-01-01T00:00:00Z"/></w:trPr><w:tc><w:p><w:r><w:t>Row3Ins</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell3B</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:trPr><w:del w:id="4" w:author="Author One" w:date="2026-01-01T00:00:00Z"/></w:trPr><w:tc><w:p><w:r><w:t>Row4Del</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell4B</w:t></w:r></w:p></w:tc></w:tr>
            </w:tbl>
            <w:p><w:r><w:t>After table</w:t></w:r></w:p>
        "#,
        ..Default::default()
    })
}

fn tc05_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p><w:r><w:t>UnchangedPara</w:t></w:r></w:p>
            <w:p><w:r><w:rPr><w:b/><w:rPrChange w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr><w:t>RunFormatBold</w:t></w:r></w:p>
            <w:p><w:pPr><w:jc w:val="center"/><w:pPrChange w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:pPr/></w:pPrChange></w:pPr><w:r><w:t>ParaFormatCentered</w:t></w:r></w:p>
        "#,
        ..Default::default()
    })
}

fn tc06_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p><w:pPr><w:rPr><w:del w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>DeletedMarkPara</w:t></w:r></w:p>
            <w:p><w:pPr><w:rPr><w:ins w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>InsertedMarkPara</w:t></w:r></w:p>
            <w:p><w:r><w:t>PlainThirdPara</w:t></w:r></w:p>
        "#,
        ..Default::default()
    })
}

fn tc07_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"<w:p><w:r><w:t>BodyMarkerAfterHeader</w:t></w:r></w:p>"#,
        headers: vec![(
            "rId2",
            "default",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:pPr><w:spacing w:after="200"/><w:rPr><w:del w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr>
    <w:r><w:t>HdrLine1 </w:t></w:r>
    <w:ins w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>HdrAdded</w:t></w:r></w:ins>
  </w:p>
  <w:p>
    <w:pPr><w:spacing w:before="120" w:after="200"/></w:pPr>
    <w:r><w:t>HdrLine2 </w:t></w:r>
    <w:del w:id="3" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>HdrRemoved</w:delText></w:r></w:del>
  </w:p>
</w:hdr>"#,
        )],
        ..Default::default()
    })
}

fn tc08_bytes() -> Vec<u8> {
    build_docx(DocSpec {
        body: r#"
            <w:p>
              <w:commentRangeStart w:id="0"/>
              <w:r><w:t>Annotated </w:t></w:r>
              <w:ins w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>RevisedPhrase</w:t></w:r></w:ins>
              <w:commentRangeEnd w:id="0"/>
              <w:r><w:commentReference w:id="0"/></w:r>
            </w:p>
        "#,
        comments: Some(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="0" w:author="Reviewer One" w:initials="RO" w:date="2026-01-01T00:00:00Z">
    <w:p><w:r><w:t>Sample review comment.</w:t></w:r></w:p>
  </w:comment>
</w:comments>"#,
        ),
        ..Default::default()
    })
}

// ---- T01-T23 Tests ----

/// T01 (R01): Left-margin revision bar X=36.0 pt (on 72 pt margin), W=0.72 pt, colour #000000; unchanged lines have no bar.
#[test]
fn k0192_tc_t01_margin_bar_position_width_color() {
    let pages = export_pdf_bytes(&tc01_bytes(), "t01", true);
    assert_eq!(pages.len(), 1);
    let bars = margin_vbars(&pages[0], 60.0);
    assert!(!bars.is_empty(), "expected black margin revision bars");
    for b in &bars {
        assert!((b.x0 - 36.0).abs() <= 0.5, "bar x0 should be 36.0 pt, got {:.2}", b.x0);
        assert!((b.w() - 0.72).abs() <= 0.15, "bar width should be 0.72 pt, got {:.2}", b.w());
        assert!(color_near(b.rgba, 0x000000, 2), "bar colour should be black, got {:?}", b.rgba);
    }
    let unchanged = find_word(&pages[0], "Unchangedparagraphone").expect("unchanged para");
    assert!(
        bars.iter().all(|b| b.y0 > unchanged.y1 || b.y1 < unchanged.y0),
        "unchanged paragraph 1 must not be covered by a margin bar: para={unchanged:?} bars={bars:?}"
    );
}

/// T02 (R01): Multi-line + consecutive revised paragraphs merge into one continuous bar; unchanged separator splits into 2 bars.
#[test]
fn k0192_tc_t02_continuous_bar_merge_and_split() {
    let pages = export_pdf_bytes(&tc01_bytes(), "t02", true);
    let bars = margin_vbars(&pages[0], 60.0);
    assert_eq!(bars.len(), 2, "expected exactly 2 merged bars separated by unchanged paragraph: {bars:?}");
    let p2 = find_word(&pages[0], "Alpha").expect("para 2");
    let p3 = find_word(&pages[0], "Secondconsecutive").expect("para 3");
    let sep = find_word(&pages[0], "Unchangedseparator").expect("para 4");
    let p5 = find_word(&pages[0], "Separateddeleted").expect("para 5");
    assert!(bars[0].y0 <= p2.y0 + 1.0 && bars[0].y1 >= p3.y1 - 1.0, "bar 0 covers para 2+3 continuously: {:?} vs p2={p2:?} p3={p3:?}", bars[0]);
    assert!(bars[0].y1 < sep.y0 + 2.0 && bars[1].y0 > sep.y1 - 2.0, "separator paragraph splits bar 0 and bar 1: sep={sep:?} bars={bars:?}");
    assert!(bars[1].y0 <= p5.y0 + 1.0 && bars[1].y1 >= p5.y1 - 1.0, "bar 1 covers para 5: {:?} vs p5={p5:?}", bars[1]);
}

/// T03 (R02): Table cell revisions and tracked row insert/delete produce left-margin bar (Row 1 unchanged has none; Rows 2-4 merge into 1 bar).
#[test]
fn k0192_tc_t03_table_revisions_margin_bar() {
    let pages = export_pdf_bytes(&tc04_bytes(), "t03", true);
    let bars = margin_vbars(&pages[0], 60.0);
    assert_eq!(bars.len(), 1, "expected 1 continuous margin bar covering rows 2-4: {bars:?}");
    let r1 = find_word(&pages[0], "Row1Unchanged").expect("row 1");
    let r2 = find_word(&pages[0], "Cell2AIns").expect("row 2");
    let r4 = find_word(&pages[0], "Row4Del").expect("row 4");
    assert!((bars[0].x0 - 36.0).abs() <= 0.5, "table bar in left margin at 36 pt: {:?}", bars[0]);
    assert!(bars[0].y0 > r1.y1 - 1.0, "unchanged row 1 has no bar: r1={r1:?} bar={:?}", bars[0]);
    assert!(bars[0].y0 <= r2.y0 + 2.0 && bars[0].y1 >= r4.y1 - 2.0, "bar covers rows 2-4 continuously: r2={r2:?} r4={r4:?} bar={:?}", bars[0]);
}

/// T04 (R02): Paragraph mark revisions (`w:pPr/w:rPr/w:del|ins`) and formatting revisions (`w:rPrChange`/`w:pPrChange`) produce margin bars.
#[test]
fn k0192_tc_t04_para_mark_and_format_revision_bars() {
    let p_mark = export_pdf_bytes(&tc06_bytes(), "t04_mark", true);
    let bars_mark = margin_vbars(&p_mark[0], 60.0);
    assert_eq!(bars_mark.len(), 1, "consecutive deleted+inserted para marks merge into 1 bar: {bars_mark:?}");
    let d_mark = find_word(&p_mark[0], "DeletedMarkPara").expect("del mark");
    let i_mark = find_word(&p_mark[0], "InsertedMarkPara").expect("ins mark");
    let plain = find_word(&p_mark[0], "PlainThirdPara").expect("plain");
    assert!(bars_mark[0].y0 <= d_mark.y0 + 1.0 && bars_mark[0].y1 >= i_mark.y1 - 1.0);
    assert!(bars_mark[0].y1 < plain.y0 + 2.0, "plain paragraph must not have bar");

    let p_fmt = export_pdf_bytes(&tc05_bytes(), "t04_fmt", true);
    let bars_fmt = margin_vbars(&p_fmt[0], 60.0);
    assert_eq!(bars_fmt.len(), 1, "consecutive rPrChange + pPrChange merge into 1 bar: {bars_fmt:?}");
    let unch = find_word(&p_fmt[0], "UnchangedPara").expect("unchanged");
    let rfmt = find_word(&p_fmt[0], "RunFormatBold").expect("rPrChange");
    let pfmt = find_word(&p_fmt[0], "ParaFormatCentered").expect("pPrChange");
    assert!(bars_fmt[0].y0 > unch.y1 - 1.0);
    assert!(bars_fmt[0].y0 <= rfmt.y0 + 1.0 && bars_fmt[0].y1 >= pfmt.y1 - 1.0);
}

/// T05 (R04): 4 distinct authors get 4 distinct Office 365 palette colours, author 1 is #D13438 (not legacy #C00000).
#[test]
fn k0192_tc_t05_multi_author_palette() {
    let pages = export_pdf_bytes(&tc02_bytes(), "t05", true);
    let ca = run_color_of(&pages[0], "AlphaA").expect("Author A color");
    let cb = run_color_of(&pages[0], "BravoB").expect("Author B color");
    let cc = run_color_of(&pages[0], "CharlieC").expect("Author C color");
    let cd = run_color_of(&pages[0], "DeltaD").expect("Author D color");
    assert!(color_near(ca, 0xD13438, 3), "Author A must be #D13438, got {ca:?}");
    assert!(!color_near(ca, 0xC00000, 3), "Author A must not be legacy #C00000");
    assert!(color_near(cb, 0x0078D4, 3), "Author B must be #0078D4, got {cb:?}");
    assert!(color_near(cc, 0x5C2E91, 3), "Author C must be #5C2E91, got {cc:?}");
    assert!(color_near(cd, 0x498205, 3), "Author D must be #498205, got {cd:?}");
    let unique: std::collections::HashSet<[u8; 3]> = [ca, cb, cc, cd].iter().map(|c| [c[0], c[1], c[2]]).collect();
    assert_eq!(unique.len(), 4, "all 4 authors must have distinct colours");
}

/// T06 (R05): `w:moveFrom` and `w:moveTo` render in dark green #2C6234 with double strikethrough (2 lines) and double underline (2 lines).
#[test]
fn k0192_tc_t06_move_from_to_green_double_lines() {
    let pages = export_pdf_bytes(&tc03_bytes(), "t06", true);
    let c_from = run_color_of(&pages[0], "MovedFromText").expect("moveFrom color");
    let c_to = run_color_of(&pages[0], "MovedToText").expect("moveTo color");
    assert!(color_near(c_from, 0x2C6234, 3), "moveFrom colour must be #2C6234, got {c_from:?}");
    assert!(color_near(c_to, 0x2C6234, 3), "moveTo colour must be #2C6234, got {c_to:?}");

    let r_from = find_word(&pages[0], "MovedFromText").expect("moveFrom rect");
    let r_to = find_word(&pages[0], "MovedToText").expect("moveTo rect");
    let green_from_lines: Vec<_> = pages[0]
        .hlines
        .iter()
        .filter(|h| color_near(h.rgba, 0x2C6234, 3) && h.y0 >= r_from.y0 - 2.0 && h.y1 <= r_from.y1 + 4.0)
        .collect();
    let green_to_lines: Vec<_> = pages[0]
        .hlines
        .iter()
        .filter(|h| color_near(h.rgba, 0x2C6234, 3) && h.y0 >= r_to.y0 - 2.0 && h.y1 <= r_to.y1 + 5.0)
        .collect();
    assert_eq!(green_from_lines.len(), 2, "moveFrom must have double strikethrough (2 green horizontal lines): {green_from_lines:?}");
    assert_eq!(green_to_lines.len(), 2, "moveTo must have double underline (2 green horizontal lines): {green_to_lines:?}");
}

/// T07 (R02, R04): Tracked changes inside a header produce margin bar and author-coloured underline/strike.
#[test]
fn k0192_tc_t07_header_tracked_changes() {
    let pages = export_pdf_bytes(&tc07_bytes(), "t07", true);
    let bars = margin_vbars(&pages[0], 60.0);
    assert_eq!(bars.len(), 1, "header revisions produce 1 merged left-margin bar: {bars:?}");
    let h1 = find_word(&pages[0], "HdrLine1").expect("header line 1");
    let h2 = find_word(&pages[0], "HdrLine2").expect("header line 2");
    assert!(bars[0].y0 <= h1.y0 + 1.0 && bars[0].y1 >= h2.y1 - 1.0, "bar covers header lines: bar={:?} h1={h1:?} h2={h2:?}", bars[0]);
    let c_add = run_color_of(&pages[0], "HdrAdded").expect("header added color");
    let c_rem = run_color_of(&pages[0], "HdrRemoved").expect("header removed color");
    assert!(color_near(c_add, 0xD13438, 3), "header insert colour #D13438: {c_add:?}");
    assert!(color_near(c_rem, 0xD13438, 3), "header delete colour #D13438: {c_rem:?}");
}

/// T08 (R06): Header inter-paragraph spacing collapses as `max(after, before)` matching Word 365 `tc12`.
#[test]
fn k0192_tc_t08_header_spacing_collapse() {
    let bytes = build_docx(DocSpec {
        body: r#"<w:p><w:r><w:t>BodyStartMarker</w:t></w:r></w:p>"#,
        sect: r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="1440" w:left="1440" w:header="360" w:footer="720" w:gutter="0"/>"#,
        headers: vec![(
            "rId2",
            "default",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:spacing w:before="0" w:after="200" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>HdrOne</w:t></w:r></w:p>
  <w:p><w:pPr><w:spacing w:before="120" w:after="200" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>HdrTwo</w:t></w:r></w:p>
  <w:p><w:pPr><w:spacing w:before="240" w:after="160" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>HdrThree</w:t></w:r></w:p>
</w:hdr>"#,
        )],
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t08", false);
    let h1 = find_word(&pages[0], "HdrOne").expect("H1");
    let h2 = find_word(&pages[0], "HdrTwo").expect("H2");
    let h3 = find_word(&pages[0], "HdrThree").expect("H3");
    let body = find_word(&pages[0], "BodyStartMarker").expect("Body");
    // Word 365 tc12 measured gaps: H2-H1 = 23.40 pt (13.44 line + max(10,6)=10), H3-H2 = 25.44 pt (13.44 + max(10,12)=12), Body-H3 = 21.50 pt (13.44 + 8).
    assert!((h2.y0 - h1.y0 - 23.40).abs() <= 1.5, "H2-H1 gap should be ~23.40 pt (collapsed max(10,6)), got {:.2}", h2.y0 - h1.y0);
    assert!((h3.y0 - h2.y0 - 25.44).abs() <= 1.5, "H3-H2 gap should be ~25.44 pt (collapsed max(10,12)), got {:.2}", h3.y0 - h2.y0);
    assert!((body.y0 - h3.y0 - 21.50).abs() <= 1.5, "Body-H3 gap should be ~21.50 pt, got {:.2}", body.y0 - h3.y0);
}

/// T09 (R07): Deleted paragraph mark in header keeps 2 lines in All Markup, joins into 1 line in None/Simple/clean print (Word 365 tc07).
#[test]
fn k0192_tc_t09_header_deleted_para_mark_joins() {
    let bytes = tc07_bytes();
    let all_pages = export_pdf_bytes(&bytes, "t09_all", true);
    let h1_all = find_word(&all_pages[0], "HdrLine1").expect("all H1");
    let h2_all = find_word(&all_pages[0], "HdrLine2").expect("all H2");
    let body_all = find_word(&all_pages[0], "BodyMarkerAfterHeader").expect("all body");
    assert!((h2_all.y0 - h1_all.y0) > 12.0, "All Markup keeps 2 header lines: h1={h1_all:?} h2={h2_all:?}");

    let clean_pages = export_pdf_bytes(&bytes, "t09_clean", false);
    let h1_clean = find_word(&clean_pages[0], "HdrLine1").expect("clean H1");
    let h2_clean = find_word(&clean_pages[0], "HdrLine2").expect("clean H2");
    let body_clean = find_word(&clean_pages[0], "BodyMarkerAfterHeader").expect("clean body");
    assert!((h2_clean.y0 - h1_clean.y0).abs() <= 1.0, "Clean print joins header paragraphs onto 1 line: h1={h1_clean:?} h2={h2_clean:?}");
    assert!(find_word(&clean_pages[0], "HdrRemoved").is_none(), "Clean print hides deleted text in header");
    assert!(body_clean.y0 < body_all.y0 - 8.0, "Clean print restores body Y above All Markup pushed Y: clean={:.2} all={:.2}", body_clean.y0, body_all.y0);
}

/// T10 (R07): First-page and even-page header/footer slots also join deleted paragraph marks when deleted text is hidden.
#[test]
fn k0192_tc_t10_first_and_even_header_footer_deleted_marks() {
    let hdr_first = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:rPr><w:del w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>FirstOne </w:t></w:r></w:p>
  <w:p><w:r><w:t>FirstTwo</w:t></w:r></w:p>
</w:hdr>"#;
    let hdr_even = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:rPr><w:del w:id="2" w:author="A" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>EvenOne </w:t></w:r></w:p>
  <w:p><w:r><w:t>EvenTwo</w:t></w:r></w:p>
</w:hdr>"#;
    let ftr_default = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:rPr><w:del w:id="3" w:author="A" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>FootOne </w:t></w:r></w:p>
  <w:p><w:r><w:t>FootTwo</w:t></w:r></w:p>
</w:ftr>"#;
    let bytes = build_docx(DocSpec {
        body: r#"<w:p><w:r><w:t>PageOneBody</w:t><w:br w:type="page"/><w:t>PageTwoBody</w:t><w:br w:type="page"/><w:t>PageThreeBody</w:t></w:r></w:p>"#,
        sect: r#"<w:titlePg/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
        headers: vec![("rId2", "first", hdr_first), ("rId3", "even", hdr_even)],
        footers: vec![("rId4", "default", ftr_default)],
        settings: Some(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:evenAndOddHeaders/></w:settings>"#),
        ..Default::default()
    });
    let clean = export_pdf_bytes(&bytes, "t10", false);
    assert_eq!(clean.len(), 3);
    let f1 = find_word(&clean[0], "FirstOne").expect("p1 FirstOne");
    let f2 = find_word(&clean[0], "FirstTwo").expect("p1 FirstTwo");
    assert!((f1.y0 - f2.y0).abs() <= 1.0, "first-page header deleted mark joined: {f1:?} vs {f2:?}");
    let e1 = find_word(&clean[1], "EvenOne").expect("p2 EvenOne");
    let e2 = find_word(&clean[1], "EvenTwo").expect("p2 EvenTwo");
    assert!((e1.y0 - e2.y0).abs() <= 1.0, "even-page header deleted mark joined: {e1:?} vs {e2:?}");
    let ft1 = find_word(&clean[2], "FootOne").expect("p3 FootOne");
    let ft2 = find_word(&clean[2], "FootTwo").expect("p3 FootTwo");
    assert!((ft1.y0 - ft2.y0).abs() <= 1.0, "footer deleted mark joined: {ft1:?} vs {ft2:?}");
}

/// T11 (R06): Character style `HeaderChar` in `<w:pStyle>` falls back to default paragraph style (`Normal`) matching Word 365 `tc11`/`tc11b`.
#[test]
fn k0192_tc_t11_header_char_pstyle_fallback() {
    let bytes = build_docx(DocSpec {
        body: r#"<w:p><w:r><w:t>BodyAfterHeaderChar</w:t></w:r></w:p>"#,
        sect: r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="1440" w:left="1440" w:header="360" w:footer="720" w:gutter="0"/>"#,
        headers: vec![(
            "rId2",
            "default",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr><w:r><w:t>HeaderRow1</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr><w:r><w:t>HeaderRow2</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="HeaderChar"/><w:pPrChange w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:pPr><w:pStyle w:val="Header"/></w:pPr></w:pPrChange></w:pPr></w:p>
</w:hdr>"#,
        )],
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t11", false);
    let h1 = find_word(&pages[0], "HeaderRow1").expect("H1");
    let body = find_word(&pages[0], "BodyAfterHeaderChar").expect("Body");
    // Word 365 tc11-none measured: H1 y0=20.16, Body y0=69.48 (gap = 49.32 pt = 2*13.44 + Normal(14.52+8.0)).
    assert!((body.y0 - h1.y0 - 49.32).abs() <= 1.5, "HeaderChar trailing empty paragraph must fall back to Normal (Word gap 49.32 pt), got {:.2}", body.y0 - h1.y0);
}

/// T12 (R08, D1 Option A): Format-change-only document without comments emits NO grey markup pane and NO page shrink; only left margin bar.
#[test]
fn k0192_tc_t12_format_change_only_no_pane_no_shrink() {
    let pages = export_pdf_bytes(&tc05_bytes(), "t12", true);
    assert!(pages[0].panes.is_empty(), "D1 Option A: no right grey markup pane without comments: {:?}", pages[0].panes);
    let unch = find_word(&pages[0], "UnchangedPara").expect("unchanged");
    assert!((unch.x0 - 72.0).abs() <= 1.0, "body must not be shrunk when there are no comments: x0={:.2}", unch.x0);
    assert!(!margin_vbars(&pages[0], 60.0).is_empty(), "left margin bar must still be drawn");
}

/// T13 (R08, R10): Tracked changes + comment together show right grey markup pane (page shrunk) AND left margin bar.
#[test]
fn k0192_tc_t13_tracked_changes_with_comment_coexist() {
    let pages = export_pdf_bytes(&tc08_bytes(), "t13", true);
    assert_eq!(pages[0].panes.len(), 1, "comment triggers right grey markup pane");
    let word_r = find_word(&pages[0], "Annotated").expect("body word");
    assert!(word_r.x0 < 65.0, "page is scaled down when markup pane is active: x0={:.2}", word_r.x0);
    let bars = margin_vbars(&pages[0], 50.0);
    assert_eq!(bars.len(), 1, "left margin bar coexists with comment pane: {bars:?}");
}

/// T14 (R09): `MarkupDisplayMode::Simple` renders normal text colour, hides deleted runs, and retains margin bar (even on delete-only paragraphs).
#[test]
fn k0192_tc_t14_simple_markup_mode() {
    let bytes = build_docx(DocSpec {
        body: r#"
            <w:p><w:r><w:t>Keep </w:t></w:r><w:ins w:id="1" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:t>InsWord</w:t></w:r></w:ins></w:p>
            <w:p><w:del w:id="2" w:author="Author One" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>OnlyDeleted</w:delText></w:r></w:del></w:p>
        "#,
        ..Default::default()
    });
    let view = MarkupView { mode: MarkupDisplayMode::Simple, ..MarkupView::default() };
    let pag = layout_with_view(&bytes, view, false, true);
    let items = &pag.pages[0].items;
    let red = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xD13438)));
    assert!(items.iter().any(|it| matches!(it, Item::Text { text, color, .. } if text.contains("InsWord") && *color != red)), "inserted text in Simple mode uses normal colour");
    assert!(!items.iter().any(|it| matches!(it, Item::Text { text, .. } if text.contains("OnlyDeleted"))), "deleted text hidden in Simple mode");
    let bars: Vec<_> = items.iter().filter(|it| matches!(it, Item::Rect { w, h, .. } if (*w - 0.72).abs() < 0.05 && *h > 5.0)).collect();
    assert!(!bars.is_empty(), "margin bar shown in Simple mode");
    // Delete-only paragraph also gets a bar (merged with para 1 -> taller than a single 22.5 pt paragraph).
    let total_bar_h: f32 = bars.iter().filter_map(|it| if let Item::Rect { h, .. } = it { Some(*h) } else { None }).sum();
    assert!(total_bar_h > 30.0, "delete-only paragraph must also receive a margin bar in Simple mode, total_bar_h={total_bar_h:.2}");
}

/// T15 (R09): `None`, `Original`, and `print_markup = false` suppress all margin bars and revision colours.
#[test]
fn k0192_tc_t15_none_original_and_print_markup_off() {
    let bytes = tc01_bytes();
    let red = hsla(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0xD13438)));
    for (mode, print, print_markup) in [
        (MarkupDisplayMode::None, false, true),
        (MarkupDisplayMode::Original, false, true),
        (MarkupDisplayMode::All, true, false),
    ] {
        let view = MarkupView { mode, ..MarkupView::default() };
        let pag = layout_with_view(&bytes, view, print, print_markup);
        let items = &pag.pages[0].items;
        let has_bar = items.iter().any(|it| matches!(it, Item::Rect { w, h, .. } if (*w - 0.72).abs() < 0.05 && *h > 5.0));
        let has_red = items.iter().any(|it| matches!(it, Item::Text { color, .. } if *color == red));
        assert!(!has_bar, "mode={mode:?} print={print} print_markup={print_markup} must have 0 margin bars");
        assert!(!has_red, "mode={mode:?} print={print} print_markup={print_markup} must have 0 revision-coloured text");
    }
}

/// T16 (R09): Reviewer filter hides a filtered author's bars and colours across body runs, para marks, format changes, table rows, and headers, while keeping shown authors.
#[test]
fn k0192_tc_t16_reviewer_filter_consistency() {
    let bytes = build_docx(DocSpec {
        body: r#"
            <w:p><w:ins w:id="1" w:author="HiddenRev" w:date="2026-01-01T00:00:00Z"><w:r><w:t>HiddenBody</w:t></w:r></w:ins></w:p>
            <w:p><w:pPr><w:pPrChange w:id="2" w:author="HiddenRev" w:date="2026-01-01T00:00:00Z"><w:pPr/></w:pPrChange></w:pPr><w:r><w:t>HiddenFmt</w:t></w:r></w:p>
            <w:p><w:r><w:t>PlainGap</w:t></w:r></w:p>
            <w:p><w:ins w:id="3" w:author="ShownRev" w:date="2026-01-01T00:00:00Z"><w:r><w:t>ShownBody</w:t></w:r></w:ins></w:p>
        "#,
        headers: vec![(
            "rId2",
            "default",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:ins w:id="4" w:author="HiddenRev" w:date="2026-01-01T00:00:00Z"><w:r><w:t>HiddenHdr</w:t></w:r></w:ins></w:p></w:hdr>"#,
        )],
        ..Default::default()
    });
    let mut shown = std::collections::BTreeSet::new();
    shown.insert("ShownRev".to_string());
    let view = MarkupView { mode: MarkupDisplayMode::All, shown_reviewers: Some(Arc::new(shown)), ..MarkupView::default() };
    let pag = layout_with_view(&bytes, view, false, true);
    let items = &pag.pages[0].items;
    let bars: Vec<(f32, f32)> = items
        .iter()
        .filter_map(|it| match it {
            Item::Rect { x, y, w, h, .. } if *x < 60.0 && (*w - 0.72).abs() < 0.05 && *h > 5.0 => Some((*y, *y + *h)),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 1, "only ShownRev paragraph produces a margin bar: {bars:?}");
    let shown_y = items
        .iter()
        .find_map(|it| if let Item::Text { text, y, .. } = it && text.contains("ShownBody") { Some(*y) } else { None })
        .expect("ShownBody");
    assert!(bars[0].0 <= shown_y && bars[0].1 >= shown_y - 5.0, "the sole bar covers ShownBody");
}

/// T17 (R10): Plain document without tracked changes has 0 margin bars, black text, and unaffected layout.
#[test]
fn k0192_tc_t17_plain_document_non_regression() {
    let bytes = build_docx(DocSpec {
        body: r#"<w:p><w:r><w:t>OrdinaryFirstParagraph</w:t></w:r></w:p><w:p><w:r><w:t>OrdinarySecondParagraph</w:t></w:r></w:p>"#,
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t17", true);
    assert_eq!(pages.len(), 1);
    assert!(margin_vbars(&pages[0], 60.0).is_empty(), "plain doc has 0 margin bars");
    assert!(pages[0].panes.is_empty(), "plain doc has 0 markup panes");
    let c = run_color_of(&pages[0], "OrdinaryFirstParagraph").expect("text color");
    assert!(color_near(c, 0x000000, 2), "plain doc text stays black: {c:?}");
}

/// T18 (R11 boundary): Empty header, empty author (`w:author=""`), and 15 authors (palette wrap-around) do not panic and colour correctly.
#[test]
fn k0192_tc_t18_empty_header_empty_author_and_15_authors() {
    let mut body = String::from(r#"<w:p><w:ins w:id="100" w:author="" w:date="2026-01-01T00:00:00Z"><w:r><w:t>EmptyAuth</w:t></w:r></w:ins></w:p>"#);
    for i in 1..=15 {
        body.push_str(&format!(
            r#"<w:p><w:ins w:id="{i}" w:author="Author{i:02}" w:date="2026-01-01T00:00:00Z"><w:r><w:t>Tag{i:02}</w:t></w:r></w:ins></w:p>"#
        ));
    }
    let bytes = build_docx(DocSpec {
        body: &body,
        headers: vec![("rId2", "default", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p/></w:hdr>"#)],
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t18", true);
    let c_empty = run_color_of(&pages[0], "EmptyAuth").expect("empty author");
    let c_01 = run_color_of(&pages[0], "Tag01").expect("author 01");
    let c_15 = run_color_of(&pages[0], "Tag15").expect("author 15");
    assert!(color_near(c_empty, 0xD13438, 3), "empty author maps to palette[0]: {c_empty:?}");
    assert!(color_near(c_01, 0xD13438, 3), "author 01 maps to palette[0]: {c_01:?}");
    assert!(color_near(c_15, 0xD13438, 3), "author 15 wraps to palette[0]: {c_15:?}");
}

/// T19 (R11, D3): Narrow margins (18, 36, 54 pt), wide margin (144 pt), and zero margin (0 pt) follow Word 365 COM measured bar X positions with no negative coordinates.
#[test]
fn k0192_tc_t19_narrow_wide_and_zero_margins() {
    for (tag, twips, expected_x) in [
        ("m18", 360, Some(13.5f32)),
        ("m36", 720, Some(18.0)),
        ("m54", 1080, Some(27.0)),
        ("m144", 2880, Some(108.0)),
        ("m0", 0, None),
    ] {
        let sect = format!(
            r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="{twips}" w:header="720" w:footer="720" w:gutter="0"/>"#
        );
        let bytes = build_docx(DocSpec {
            body: r#"<w:p><w:ins w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>MarginProbeLine</w:t></w:r></w:ins></w:p>"#,
            sect: &sect,
            ..Default::default()
        });
        let pages = export_pdf_bytes(&bytes, &format!("t19_{tag}"), true);
        let bars = margin_vbars(&pages[0], 130.0);
        match expected_x {
            Some(ex) => {
                assert_eq!(bars.len(), 1, "{tag}: expected 1 bar: {bars:?}");
                assert!(bars[0].x0 >= 0.0, "{tag}: bar x must be non-negative: {:?}", bars[0]);
                assert!((bars[0].x0 - ex).abs() <= 0.5, "{tag}: expected bar x={ex:.2}, got {:.2}", bars[0].x0);
            }
            None => {
                assert!(bars.is_empty(), "m0: zero left margin must draw 0 bars: {bars:?}");
            }
        }
    }
}

/// T20 (R11, D3): Two-column layout puts revision bars for both left and right columns in the page's left margin (x=36 pt) merged continuously, never in the column gutter.
#[test]
fn k0192_tc_t20_two_columns_left_margin_bar() {
    let bytes = build_docx(DocSpec {
        body: r#"
            <w:p><w:r><w:t>LeftCol1</w:t></w:r></w:p>
            <w:p><w:ins w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>LeftCol2Ins</w:t></w:r></w:ins></w:p>
            <w:p><w:r><w:br w:type="column"/><w:t>RightCol1</w:t></w:r></w:p>
            <w:p><w:r><w:t>RightCol2</w:t></w:r></w:p>
            <w:p><w:ins w:id="2" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>RightCol3Ins</w:t></w:r></w:ins></w:p>
        "#,
        sect: r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:cols w:num="2" w:space="720"/>"#,
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t20", true);
    let left_bars = margin_vbars(&pages[0], 60.0);
    assert_eq!(left_bars.len(), 1, "two columns merge into 1 left-margin bar: {left_bars:?}");
    let gutter_bars: Vec<_> = pages[0].vbars.iter().filter(|b| b.x0 > 200.0 && b.x0 < 330.0).collect();
    assert!(gutter_bars.is_empty(), "no revision bar in inter-column gutter: {gutter_bars:?}");
}

/// T21 (R11 boundary): Nested tracked changes (`w:ins` / `w:del` inside `w:moveTo`) render without panic and show a margin bar.
#[test]
fn k0192_tc_t21_nested_move_and_ins_del() {
    let bytes = build_docx(DocSpec {
        body: r#"
            <w:p>
              <w:moveTo w:id="1" w:author="Author A" w:date="2026-01-01T00:00:00Z">
                <w:r><w:t>OuterMove </w:t></w:r>
                <w:ins w:id="2" w:author="Author B" w:date="2026-01-01T00:00:00Z"><w:r><w:t>InnerIns </w:t></w:r></w:ins>
                <w:del w:id="3" w:author="Author C" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>InnerDel</w:delText></w:r></w:del>
              </w:moveTo>
            </w:p>
        "#,
        ..Default::default()
    });
    let pages = export_pdf_bytes(&bytes, "t21", true);
    assert_eq!(pages.len(), 1);
    assert_eq!(margin_vbars(&pages[0], 60.0).len(), 1, "nested move produces 1 margin bar");
    assert!(find_word(&pages[0], "OuterMove").is_some());
    assert!(find_word(&pages[0], "InnerIns").is_some());
    assert!(find_word(&pages[0], "InnerDel").is_some());
}

/// T22 (R11 boundary): Vertical (`tbRl`) section with tracked changes in header and body does not panic or emit negative coordinates.
#[test]
fn k0192_tc_t22_vertical_section_header_revisions_non_negative() {
    let bytes = build_docx(DocSpec {
        body: r#"<w:p><w:ins w:id="1" w:author="Author A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>縦書き変更本文</w:t></w:r></w:ins></w:p>"#,
        sect: r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:textDirection w:val="tbRl"/>"#,
        headers: vec![(
            "rId2",
            "default",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:ins w:id="2" w:author="Author A" w:date="2026-01-01T00:00:00Z"><w:r><w:t>VerticalHdrRev</w:t></w:r></w:ins></w:p></w:hdr>"#,
        )],
        ..Default::default()
    });
    let pag = layout_with_view(&bytes, MarkupView::default(), true, true);
    assert_eq!(pag.pages.len(), 1);
    for it in &pag.pages[0].items {
        if let Item::Rect { x, y, w, h, .. } = it {
            assert!(*x >= -0.01 && *y >= -0.01 && *w >= 0.0 && *h >= 0.0, "negative rect on vertical page: {it:?}");
        }
    }
    let pages = export_pdf_bytes(&bytes, "t22", true);
    assert_eq!(pages.len(), 1);
    for b in &pages[0].vbars {
        assert!(b.x0 >= -0.01 && b.y0 >= -0.01, "negative vbar in vertical PDF: {b:?}");
    }
}

/// T23 (Word 365 COM self-verification): When `IBIS_K0192_TC_WORD_PDFS` is set, verify Word 365's own probe PDFs pass the exact geometric & colour rules.
#[test]
fn k0192_tc_t23_word365_probe_pdfs_self_verify() {
    let Some(dir) = std::env::var_os("IBIS_K0192_TC_WORD_PDFS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let load = |name: &str| read_pdf(&std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("Word PDF {name}: {e}")));

    // tc01: 2 merged bars at x=36.0, w=0.72, black
    let tc01 = load("tc01_insert_delete_single.pdf");
    let bars01 = margin_vbars(&tc01[0], 60.0);
    assert_eq!(bars01.len(), 2, "Word tc01 bars: {bars01:?}");
    assert!((bars01[0].x0 - 36.0).abs() <= 0.5 && (bars01[0].w() - 0.72).abs() <= 0.15);

    // tc02: 4 authors distinct modern palette (#D13438, #0078D4, #5C2E91, #498205)
    let tc02 = load("tc02_multi_authors.pdf");
    assert!(color_near(run_color_of(&tc02[0], "Author A").unwrap(), 0xD13438, 3));
    assert!(color_near(run_color_of(&tc02[0], "Author B").unwrap(), 0x0078D4, 3));
    assert!(color_near(run_color_of(&tc02[0], "Author C").unwrap(), 0x5C2E91, 3));
    assert!(color_near(run_color_of(&tc02[0], "Author D").unwrap(), 0x498205, 3));

    // tc03: #2C6234 + 4 green horizontal lines (2 strike + 2 underline)
    let tc03 = load("tc03_move_from_to.pdf");
    assert!(color_near(run_color_of(&tc03[0], "Moved clause").unwrap(), 0x2C6234, 3));
    let green_hl: Vec<_> = tc03[0].hlines.iter().filter(|h| color_near(h.rgba, 0x2C6234, 3)).collect();
    assert_eq!(green_hl.len(), 4, "Word tc03 green double strike + double underline: {green_hl:?}");

    // tc04: 1 merged margin bar for rows 2-4
    let tc04 = load("tc04_table_revisions.pdf");
    assert_eq!(margin_vbars(&tc04[0], 60.0).len(), 1);

    // tc06: 1 merged margin bar for para mark revisions
    let tc06 = load("tc06_para_mark_revision.pdf");
    assert_eq!(margin_vbars(&tc06[0], 60.0).len(), 1);

    // tc07: All Markup keeps 2 header lines + bar; -none joins into 1 line
    let tc07 = load("tc07_header_tracked_changes.pdf");
    assert_eq!(margin_vbars(&tc07[0], 60.0).len(), 1);
    let tc07_none = load("tc07_header_tracked_changes-none.pdf");
    let h1 = find_word(&tc07_none[0], "Headerline1").unwrap();
    let h2 = find_word(&tc07_none[0], "Headerline2").unwrap();
    assert!((h1.y0 - h2.y0).abs() <= 1.0, "Word tc07-none joins header paragraphs");

    // tc09 / tc09b / tc09c / tc10: narrow/zero/wide margin & 2-column bar rules
    let tc09 = load("tc09_narrow_margin.pdf");
    assert!((margin_vbars(&tc09[0], 30.0)[0].x0 - 13.44).abs() <= 0.5);
    let tc09b = load("tc09b_zero_margin.pdf");
    assert!(margin_vbars(&tc09b[0], 30.0).is_empty());
    let tc09c = load("tc09c_wide_margin.pdf");
    assert!((margin_vbars(&tc09c[0], 130.0)[0].x0 - 108.0).abs() <= 0.5);
    let tc10 = load("tc10_two_columns.pdf");
    assert_eq!(margin_vbars(&tc10[0], 60.0).len(), 1);

    // tc11-none & tc12-none: HeaderChar fallback & header spacing collapse
    let tc11_none = load("tc11_header_char_style-none.pdf");
    let h1_11 = find_word(&tc11_none[0], "Headerrow1").unwrap();
    let b_11 = find_word(&tc11_none[0], "Bodystartmarker").unwrap();
    assert!((b_11.y0 - h1_11.y0 - 49.32).abs() <= 1.5);

    let tc12 = load("tc12_header_spacing_collapse.pdf");
    let c1 = find_word(&tc12[0], "H1after").unwrap();
    let c2 = find_word(&tc12[0], "H2before").unwrap();
    let c3 = find_word(&tc12[0], "H3before").unwrap();
    let cb = find_word(&tc12[0], "Bodystartmarker").unwrap();
    assert!((c2.y0 - c1.y0 - 23.40).abs() <= 1.5);
    assert!((c3.y0 - c2.y0 - 25.44).abs() <= 1.5);
    assert!((cb.y0 - c3.y0 - 21.50).abs() <= 1.5);
}

/// K0411: the shapes and pictures of a document marked deleted, in a PDF: with its markup each is there, with a bar beside its line and one line through the picture in the line of text;
/// without, none of them and no mark (Windows Word's PDFs, 2026-12-24).
#[test]
fn k0411_deleted_shapes_and_pictures_in_a_pdf() {
    use ibis_doc_model::{Block, FlowRunKind, Revision, RevisionKind};
    let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0408/alone.docx")).unwrap();
    let pages = |delete: bool, markup: bool| {
        let mut presentation = ibis_formats::read(&file).unwrap();
        let flow = Arc::make_mut(presentation.flow.as_mut().unwrap());
        let mut n = 0;
        for block in flow.body.iter_mut() {
            let Block::Paragraph(p) = block else { continue };
            for run in p.runs.iter_mut().filter(|r| matches!(r.kind, FlowRunKind::Shape(_) | FlowRunKind::Picture { .. })) {
                n += 1;
                run.revision = delete.then(|| Revision { kind: RevisionKind::Delete, author: "Reviewer".into(), date: Default::default(), also: None });
            }
        }
        assert_eq!(n, 4);
        export_pdf_of(presentation, &format!("k0411_{delete}"), markup)
    };
    let red = |page: &PdfPage| page.hlines.iter().filter(|l| color_near(l.rgba, 0xD13438, 3)).count();
    let marks = |delete: bool, markup: bool| {
        let pages = pages(delete, markup);
        (margin_vbars(&pages[0], 85.0).len(), red(&pages[0]), find_word(&pages[0], "Gamma").is_some(), find_word(&pages[0], "In line").is_some())
    };
    assert_eq!(marks(false, true), (0, 0, true, true), "nothing deleted");
    let marked = marks(true, true);
    assert!(marked.0 >= 1 && (marked.1, marked.2, marked.3) == (1, true, true), "with the markup: {marked:?}");
    assert_eq!(marks(true, false), (0, 0, false, true), "without the markup");
}
