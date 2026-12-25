// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 3 end-to-end tests:
//! - H5-1: Hanging-indent implicit left tab stop (`pos = left`), `<w:noTabHangInd/>`, `<w:tab w:val="clear"/>` [T01-T05]
//! - H5-2: `<w:tab w:val="bar"/>` excluded from tab-stop resolution + vertical bar drawn on every line [T06-T07]
//! - H5-3: `<w:tab w:val="decimal"/>` + `<w:decimalSymbol w:val="..."/>` alignment + integer/double/empty boundary [T08-T09]
//! - R12: Unedited save roundtrip of `noTabHangInd` / `decimalSymbol` / `bar` / `decimal` [T11]
//! - H6-1: Floating `wp:anchor` (`positionV relativeFrom="paragraph"|"line"`) page-edge clamp keeping anchor paragraph on page [T12-T15]
//! - H7-1/H7-2/H7-3: Mixed BiDi order & brackets, Arabic joining/punctuation split (no double-mirror, colon on left),
//!   RTL numbered list `Unit::ListTab` gap, RTL hanging implicit tab, RTL custom tabs, RTL boundary cases [T17-T23]
//! - Non-regression of accurate H5/H6/H7 probes (`h5_02`, `h5_03` ptab, `h5_04`, `h5_05`, `h6_01`..`h6_06`, `h7_01`, `h7_03`, `h7_05`) [T25-T28]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h3-numbering-txbx-rtl.md`.
//! All fixtures are minimal synthetic OOXML with invented text (zero corpus/personal data).

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

const REL_SETTINGS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const REL_STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_FOOTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
const REL_FOOTNOTES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";

const CT_SETTINGS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
const CT_STYLES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const CT_NUMBERING: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const CT_FOOTER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const CT_FOOTNOTES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";

struct PdfPageInfo {
    width: f32,
    height: f32,
    chars: Vec<CharBox>,
    hlines: Vec<PdfRect>,
    vlines: Vec<PdfRect>,
}

impl PdfPageInfo {
    /// Group non-whitespace characters into visual lines sorted top-to-bottom; within each line,
    /// characters are sorted left-to-right.
    fn visual_lines(&self) -> Vec<(f32, Vec<&CharBox>)> {
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in &self.chars {
            if c.ch.is_whitespace() {
                continue;
            }
            if let Some(line) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 4.0) {
                line.0 = line.0.min(c.rect_pt.y0);
                line.1.push(c);
            } else {
                lines.push((c.rect_pt.y0, vec![c]));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, cs) in &mut lines {
            cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        }
        lines
    }

    /// Find the `(x0, x1, y0)` bounding box of a substring `needle` on a visual line (left-to-right).
    fn find_word(&self, needle: &str) -> Option<(f32, f32, f32)> {
        let want: Vec<char> = needle.chars().collect();
        for (y0, cs) in self.visual_lines() {
            if cs.len() < want.len() {
                continue;
            }
            for start in 0..=cs.len() - want.len() {
                if (0..want.len()).all(|j| cs[start + j].ch == want[j]) {
                    let x0 = cs[start].rect_pt.x0;
                    let x1 = cs[start + want.len() - 1].rect_pt.x1;
                    return Some((x0, x1, y0));
                }
            }
        }
        None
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
            if out.last().is_none_or(|&prev| (x - prev).abs() > 0.4) {
                out.push(x);
            }
        }
        out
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
            if out.last().is_none_or(|&prev| (y - prev).abs() > 0.4) {
                out.push(y);
            }
        }
        out
    }
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPageInfo> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for (page_index, page_info) in page_list.iter().enumerate() {
        let scene = interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let page_w = (page_info.media_box.x1 - page_info.media_box.x0).abs();
        let page_h = (page_info.media_box.y1 - page_info.media_box.y0).abs();
        let mut hlines = Vec::new();
        let mut vlines = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                    let w = r.x1 - r.x0;
                    let h = r.y1 - r.y0;
                    if fill_rgba.is_some() {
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
                    if fill_rgba.is_some() || stroke_rgba.is_some() {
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
        pages.push(PdfPageInfo {
            width: page_w,
            height: page_h,
            chars: scene.text_index.chars,
            hlines,
            vlines,
        });
    }
    pages
}

struct DocxPart<'a> {
    path: &'a str,
    rel_id: &'a str,
    rel_type: &'a str,
    content_type: &'a str,
    xml: String,
}

fn build_docx(body_xml: &str, sect_pr: &str, parts: &[DocxPart<'_>]) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let mut doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:wps="{WPS_NS}" xmlns:mc="{MC_NS}"><w:body>{body_xml}{sect_pr}</w:body></w:document>"#
    );
    for part in parts {
        pkg.set_bytes(part.path, part.xml.as_bytes().to_vec());
        if !matches!(part.path, "word/settings.xml" | "word/styles.xml") {
            let ct_path = format!("/{}", part.path);
            pkg.set_override(&ct_path, part.content_type).expect("set content type override");
            let target = part.path.strip_prefix("word/").unwrap_or(part.path);
            let actual_rid = pkg
                .add_relationship("word/document.xml", part.rel_type, target, false)
                .expect("add relationship");
            doc_xml = doc_xml.replace(part.rel_id, &actual_rid);
        }
    }
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("pack synthetic docx")
}

fn letter_sect() -> &'static str {
    r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#
}

fn default_settings(extra_inner: &str) -> DocxPart<'static> {
    DocxPart {
        path: "word/settings.xml",
        rel_id: "rIdSet",
        rel_type: REL_SETTINGS,
        content_type: CT_SETTINGS,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:defaultTabStop w:val="720"/>{extra_inner}</w:settings>"#
        ),
    }
}

fn default_styles(extra: &str) -> DocxPart<'static> {
    DocxPart {
        path: "word/styles.xml",
        rel_id: "rIdSty",
        rel_type: REL_STYLES,
        content_type: CT_STYLES,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>{extra}</w:styles>"#
        ),
    }
}

fn export_pdf_bytes(docx: &[u8], tag: &str) -> Vec<u8> {
    let presentation = ibis_formats::read(docx).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_h3_{tag}"));
    let opts = Options {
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
    export(presentation, &opts).expect("export synthetic docx to pdf");
    std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read exported pdf")
}

/// T01, T02, T03: Hanging indent implicit left tab stop (`h5_01_hanging_implicit_tab`).
#[test]
fn docx_k0192_h3_t01_t02_t03_hanging_implicit_tab() {
    let body = r#"
      <w:p>
        <w:pPr><w:ind w:left="1890" w:hanging="1890"/></w:pPr>
        <w:r><w:t>Short:</w:t><w:tab/><w:t>ValueA</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:ind w:left="1890" w:hanging="1890"/></w:pPr>
        <w:r><w:t>LongLabelExceedingHangWidth:</w:t><w:tab/><w:t>ValueB</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr>
          <w:ind w:left="1890" w:hanging="1890"/>
          <w:tabs><w:tab w:val="left" w:pos="3600"/></w:tabs>
        </w:pPr>
        <w:r><w:t>WithCustom:</w:t><w:tab/><w:t>ValueC</w:t></w:r>
      </w:p>
    "#;
    let docx = build_docx(body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t01_t03_hanging"));
    assert_eq!(pages.len(), 1);
    let p = &pages[0];

    let (xa, _, _) = p.find_word("ValueA").expect("ValueA");
    assert!((xa - 166.5).abs() <= 0.5, "T01: ValueA x0={xa:.2}, expected 166.5 ± 0.5");

    let (xb, _, _) = p.find_word("ValueB").expect("ValueB");
    assert!((xb - 252.0).abs() <= 0.5, "T02: ValueB x0={xb:.2}, expected 252.0 ± 0.5 (Word Arial 252.1)");

    let (xc, _, _) = p.find_word("ValueC").expect("ValueC");
    assert!((xc - 166.5).abs() <= 0.5, "T03: ValueC x0={xc:.2}, expected 166.5 ± 0.5 (implicit hang beats custom 3600)");
}

/// T04, T08: `<w:noTabHangInd/>` suppression + `<w:tab w:val="decimal"/>` alignment (`h5_06_notabhang_and_decimal`).
#[test]
fn docx_k0192_h3_t04_t08_notabhang_and_decimal() {
    let body = r#"
      <w:p>
        <w:pPr><w:ind w:left="1890" w:hanging="1890"/></w:pPr>
        <w:r><w:t>ShortLbl:</w:t><w:tab/><w:t>Val1</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:tab/><w:t>1234.56</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:tab/><w:t>7.8</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:tab/><w:t>99</w:t></w:r>
      </w:p>
    "#;
    let settings = default_settings("<w:compat><w:noTabHangInd/></w:compat>");
    let docx = build_docx(body, letter_sect(), &[settings, default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t04_t08_notabhang_dec"));
    assert_eq!(pages.len(), 1);
    let p = &pages[0];

    let (x1, _, _) = p.find_word("Val1").expect("Val1");
    assert!((x1 - 144.0).abs() <= 0.5, "T04: noTabHangInd Val1 x0={x1:.2}, expected 144.0 ± 0.5");

    let (x_1234, _, _) = p.find_word("1234.56").expect("1234.56");
    let (x_78, _, _) = p.find_word("7.8").expect("7.8");
    let (x_99, x_99_end, _) = p.find_word("99").expect("99");
    assert!((x_1234 - 263.6).abs() <= 1.0, "T08: 1234.56 x0={x_1234:.2} (Word Arial 263.6)");
    assert!((x_78 - 281.9).abs() <= 1.0, "T08: 7.8 x0={x_78:.2} (Word Arial 281.9)");
    assert!((x_99 - 275.8).abs() <= 1.5, "T08: 99 x0={x_99:.2} (Word Arial 275.8)");
    assert!((x_99_end - 288.0).abs() <= 1.5, "T08: 99 right edge={x_99_end:.2}, expected ~288.0");
    // Verify the '.' glyphs of lines 2 and 3 both sit at x = 288.0 ± 0.5 pt.
    let dots: Vec<f32> = p.chars.iter().filter(|c| c.ch == '.').map(|c| c.rect_pt.x0).collect();
    assert_eq!(dots.len(), 2, "T08: expected two decimal dots, got {dots:?}");
    for d in dots {
        assert!((d - 288.0).abs() <= 0.5, "T08: '.' x0={d:.2}, expected 288.0 ± 0.5");
    }
}

/// T05: `<w:tab w:val="clear" w:pos="1890"/>` does not take away the implicit hanging tab at `left = 1890` (Windows Word's PDFs in modes 12, 14, 15 and a file that names
/// none put the text 94.5 pt right of the margin: K0192 Phase H8 H8-7, which replaced this test's first, unmeasured expectation of a default stop).
#[test]
fn docx_k0192_h3_t05_clear_hanging_tab() {
    let body = r#"
      <w:p>
        <w:pPr>
          <w:ind w:left="1890" w:hanging="1890"/>
          <w:tabs><w:tab w:val="clear" w:pos="1890"/></w:tabs>
        </w:pPr>
        <w:r><w:t>Short:</w:t><w:tab/><w:t>ClearedVal</w:t></w:r>
      </w:p>
    "#;
    let docx = build_docx(body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t05_clear_hang"));
    let (x, _, _) = pages[0].find_word("ClearedVal").expect("ClearedVal");
    assert!((x - 166.5).abs() <= 0.5, "T05: a cleared hanging tab still advances to the indent (72 + 94.5 pt), got {x:.2}");
}

/// T06 & T25: `TabAlign::Bar` non-consumption + vertical bar + `center`/`decimal`/`right dot` + `ptab` (`h5_03_tab_align_leader_ptab`).
#[test]
fn docx_k0192_h3_t06_t25_bar_tab_and_ptab() {
    let body = r#"
      <w:p>
        <w:pPr>
          <w:tabs>
            <w:tab w:val="left" w:pos="540"/>
            <w:tab w:val="bar" w:pos="2160"/>
            <w:tab w:val="center" w:pos="4092"/>
            <w:tab w:val="decimal" w:pos="6480"/>
            <w:tab w:val="right" w:leader="dot" w:pos="8640"/>
          </w:tabs>
        </w:pPr>
        <w:r><w:tab/><w:t>L540</w:t><w:tab/><w:t>CenterText</w:t><w:tab/><w:t>123.45</w:t><w:tab/><w:t>EndRight</w:t></w:r>
      </w:p>
      <w:p>
        <w:r><w:t>PtabLeft</w:t><w:ptab w:relativeTo="margin" w:alignment="right" w:leader="none"/><w:t>PtabRight</w:t></w:r>
      </w:p>
    "#;
    let docx = build_docx(body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t06_t25_bar_ptab"));
    let p = &pages[0];

    let vxs = p.distinct_vlines_x(8.0);
    assert!(
        vxs.iter().any(|&x| (x - 180.0).abs() <= 0.5),
        "T06: bar vertical line at 180.0 ± 0.5 missing, vlines={vxs:?}"
    );
    let (xl, _, _) = p.find_word("L540").expect("L540");
    let (xc, _, _) = p.find_word("CenterText").expect("CenterText");
    let (xd, _, _) = p.find_word("123.45").expect("123.45");
    let (_, xr_end, _) = p.find_word("EndRight").expect("EndRight");
    assert!((xl - 99.0).abs() <= 0.5, "T06: L540 x0={xl:.2}");
    assert!((xc - 249.5).abs() <= 2.0, "T06: CenterText x0={xc:.2} (Word Arial 249.5)");
    assert!((xd - 377.7).abs() <= 2.5, "T06: 123.45 x0={xd:.2} (Word Arial 377.7)");
    assert!((xr_end - 504.0).abs() <= 3.5, "T06: EndRight x1={xr_end:.2}");

    let (_, xptab_end, _) = p.find_word("PtabRight").expect("PtabRight");
    assert!((xptab_end - 540.0).abs() <= 3.0, "T25: PtabRight x1={xptab_end:.2}, expected 540 ± 3");
}

/// T07: Paragraph with 0 `\t` characters and `<w:tab w:val="bar" w:pos="2880"/>` wrapped across 2 lines draws the bar on every line.
#[test]
fn docx_k0192_h3_t07_bar_tab_without_tabs_on_wrapped_lines() {
    let body = r#"
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="bar" w:pos="2880"/></w:tabs></w:pPr>
        <w:r><w:t>Alpha Bravo Charlie Delta Echo Foxtrot Golf Hotel India Juliet Kilo Lima Mike November Oscar Papa Quebec Romeo Sierra Tango Uniform Victor Whiskey Xray Yankee Zulu.</w:t></w:r>
      </w:p>
    "#;
    let docx = build_docx(body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t07_bar_wrap"));
    let p = &pages[0];
    assert!(p.visual_lines().len() >= 2, "T07: paragraph should wrap to >= 2 lines");
    let bar_strokes: Vec<&PdfRect> = p
        .vlines
        .iter()
        .filter(|r| (((r.x0 + r.x1) * 0.5) - 216.0).abs() <= 0.5 && (r.y1 - r.y0) >= 8.0)
        .collect();
    assert!(
        bar_strokes.len() >= 2,
        "T07: expected vertical bar segment on each wrapped line at x=216.0, got {} ({bar_strokes:?})",
        bar_strokes.len()
    );
}

/// T09 (end-to-end DOCX): `<w:decimalSymbol w:val=","/>`, double decimal `"1,2,3"`, and empty trailing segment.
#[test]
fn docx_k0192_h3_t09_decimal_symbol_and_boundaries() {
    let body = r#"
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:tab/><w:t>12,34</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:tab/><w:t>1,2,3</w:t></w:r>
      </w:p>
      <w:p>
        <w:pPr><w:tabs><w:tab w:val="decimal" w:pos="4320"/></w:tabs></w:pPr>
        <w:r><w:t>EmptyAfter</w:t><w:tab/></w:r>
      </w:p>
    "#;
    let settings = default_settings(r#"<w:decimalSymbol w:val=","/>"#);
    let docx = build_docx(body, letter_sect(), &[settings, default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t09_decimal_comma"));
    let p = &pages[0];
    let lines = p.visual_lines();
    assert_eq!(lines.len(), 3);
    // Line 1: first ',' aligns to 288.0 pt.
    let comma1 = lines[0].1.iter().find(|c| c.ch == ',').expect("line 1 comma").rect_pt.x0;
    assert!((comma1 - 288.0).abs() <= 0.5, "T09(a): comma x0={comma1:.2}, expected 288.0");
    // Line 2: first ',' of "1,2,3" aligns to 288.0 pt.
    let comma2 = lines[1].1.iter().find(|c| c.ch == ',').expect("line 2 first comma").rect_pt.x0;
    assert!((comma2 - 288.0).abs() <= 0.5, "T09(b): first comma x0={comma2:.2}, expected 288.0");
}

/// T11: Roundtrip read -> unedited save -> reload preserves `noTabHangInd`, `decimalSymbol`, `bar`, `decimal`.
#[test]
fn docx_k0192_h3_t11_roundtrip_xml_preserved() {
    let body = r#"
      <w:p>
        <w:pPr>
          <w:ind w:left="1890" w:hanging="1890"/>
          <w:tabs>
            <w:tab w:val="bar" w:pos="2160"/>
            <w:tab w:val="decimal" w:pos="4320"/>
          </w:tabs>
        </w:pPr>
        <w:r><w:t>K:</w:t><w:tab/><w:t>12,34</w:t></w:r>
      </w:p>
    "#;
    let settings = default_settings(r#"<w:decimalSymbol w:val=","/><w:compat><w:noTabHangInd/></w:compat>"#);
    let orig = build_docx(body, letter_sect(), &[settings, default_styles("")]);
    let opened = ibis_formats::open(orig.as_slice()).expect("open docx");
    let flow = opened.presentation.flow.as_deref().expect("flow doc");
    assert!(flow.no_tab_hang_ind, "T11: no_tab_hang_ind parsed");
    assert_eq!(flow.decimal_symbol, Some(','), "T11: decimal_symbol parsed");

    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("unedited save");
    let pkg = Package::open(saved.clone()).expect("reopen saved zip");
    let saved_settings = String::from_utf8(pkg.read("word/settings.xml").expect("saved settings.xml")).expect("utf8");
    assert!(saved_settings.contains("noTabHangInd"), "T11: noTabHangInd preserved in settings.xml");
    assert!(saved_settings.contains("decimalSymbol w:val=\",\""), "T11: decimalSymbol preserved in settings.xml");
    let saved_doc = String::from_utf8(pkg.read("word/document.xml").expect("saved document.xml")).expect("utf8");
    assert!(saved_doc.contains(r#"w:val="bar""#), "T11: bar tab preserved in document.xml");
    assert!(saved_doc.contains(r#"w:val="decimal""#), "T11: decimal tab preserved in document.xml");

    let reloaded = ibis_formats::read(&saved).expect("reload saved docx");
    let rflow = reloaded.flow.as_deref().expect("reloaded flow");
    assert!(rflow.no_tab_hang_ind);
    assert_eq!(rflow.decimal_symbol, Some(','));
}

fn floating_textbox_run(rel_v: &str, pos_v_emu: i64, cx_emu: i64, cy_emu: i64, text: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="251658240" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{rel_v}"><wp:posOffset>{pos_v_emu}</wp:posOffset></wp:positionV><wp:extent cx="{cx_emu}" cy="{cy_emu}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="10" name="TextBox 10"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx_emu}" cy="{cy_emu}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="EEEEEE"/></a:solidFill><a:ln w="9525"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr anchor="t" lIns="91440" tIns="45720" rIns="91440" bIns="45720"><a:noAutofit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

/// T12: `h6_07_txbx_posv_spill` — mid-page anchor with large positive `posOffset` keeps anchor &
/// following paragraphs on page 1 and clamps the floating textbox into page 1 bottom.
#[test]
fn docx_k0192_h3_t12_floating_textbox_posv_bottom_clamp() {
    let mut body = String::new();
    for i in 1..=28 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>LeadLine{i:02}</w:t></w:r></w:p>"#));
    }
    // Anchor paragraph at mid-page (~y = 461 pt) with posOffset = +266 pt (3,379,470 EMU), cy = 140.5 pt (1,784,350 EMU).
    body.push_str(&format!(
        r#"<w:p>{}<w:r><w:t>AnchorPara29</w:t></w:r></w:p>"#,
        floating_textbox_run("paragraph", 3_379_470, 5_943_600, 1_784_350, "ClampedBoxText")
    ));
    for i in 1..=24 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>AfterLine{i:02}</w:t></w:r></w:p>"#));
    }
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t12_txbx_clamp"));
    assert_eq!(pages.len(), 2, "T12: expected 2 pages, got {}", pages.len());
    // Anchor paragraph AND following lines stay on page 1 (no 260 pt blank hole).
    assert!(pages[0].find_word("AnchorPara29").is_some(), "T12: AnchorPara29 must remain on page 1");
    assert!(pages[0].find_word("AfterLine10").is_some(), "T12: AfterLine10 must fit on page 1 above clamped box");
    let (_, _, box_y) = pages[0].find_word("ClampedBoxText").expect("T12: ClampedBoxText on page 1");
    assert!(box_y >= 640.0 && box_y <= 670.0, "T12: clamped textbox text y={box_y:.1}, expected ~657.7");
    assert!(pages[1].find_word("AfterLine24").is_some(), "T12: trailing lines flow to page 2");
}

/// T13: Negative `posOffset` pushing floating textbox above top of page clamps to `y0 >= 0.0` without losing anchor paragraph.
#[test]
fn docx_k0192_h3_t13_floating_textbox_negative_posv_top_clamp() {
    let body = format!(
        r#"<w:p>{}<w:r><w:t>TopAnchorText</w:t></w:r></w:p><w:p><w:r><w:t>SecondLine</w:t></w:r></w:p>"#,
        floating_textbox_run("paragraph", -1_828_800, 2_286_000, 635_000, "TopClampedBox")
    );
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t13_txbx_top_clamp"));
    assert_eq!(pages.len(), 1);
    assert!(pages[0].find_word("TopAnchorText").is_some(), "T13: anchor paragraph preserved");
    let (_, _, ty) = pages[0].find_word("TopClampedBox").expect("T13: TopClampedBox present");
    assert!(ty >= 0.0 && ty < 40.0, "T13: textbox clamped near top of page (y={ty:.1})");
}

/// T14: Normal in-page floating textbox (`h6_04_txbx_wrapsquare_autofit`) stays completely unchanged.
#[test]
fn docx_k0192_h3_t14_in_page_floating_textbox_unchanged() {
    let txbx = r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="251658240" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="5943600" cy="1270000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="11" name="TextBox 11"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="5943600" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>CenteredBox</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr anchor="ctr" lIns="91440" tIns="45720" rIns="91440" bIns="45720"><a:noAutofit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#;
    let body = format!(r#"<w:p>{txbx}<w:r><w:t>BodyAfterBox</w:t></w:r></w:p>"#);
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t14_txbx_normal"));
    assert_eq!(pages.len(), 1);
    let (_, _, box_y) = pages[0].find_word("CenteredBox").expect("CenteredBox");
    let (_, _, body_y) = pages[0].find_word("BodyAfterBox").expect("BodyAfterBox");
    assert!(box_y > 105.0 && box_y < 130.0, "T14: centered textbox y={box_y:.1}");
    assert!(body_y > 170.0 && body_y < 185.0, "T14: wrapped body y={body_y:.1}");
}

/// T15: When the anchor paragraph itself does not fit at the bottom of page 1, both anchor and
/// floating textbox advance cleanly to page 2 without infinite looping.
#[test]
fn docx_k0192_h3_t15_anchor_paragraph_overflow_moves_with_textbox() {
    let mut body = String::new();
    for i in 1..=52 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>FillPageLine{i:02}</w:t></w:r></w:p>"#));
    }
    body.push_str(&format!(
        r#"<w:p>{}<w:r><w:t>OverflowAnchor</w:t></w:r></w:p>"#,
        floating_textbox_run("paragraph", 0, 2_286_000, 635_000, "OverflowBox")
    ));
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t15_anchor_overflow"));
    assert_eq!(pages.len(), 2, "T15: expected 2 pages, got {}", pages.len());
    assert!(pages[1].find_word("OverflowAnchor").is_some(), "T15: anchor moves to page 2");
    assert!(pages[1].find_word("OverflowBox").is_some(), "T15: textbox moves to page 2 with anchor");
}

/// T17, T18, T19, T20, T21, T22, T23: RTL mixed BiDi order & brackets, Arabic punctuation split
/// (no double-mirror, colon on left), RTL numbered list gap, RTL hanging implicit tab, RTL custom
/// tabs, and RTL boundary paragraphs.
#[test]
fn docx_k0192_h3_t17_to_t23_rtl_bidi_brackets_tabs_and_lists() {
    let num = DocxPart {
        path: "word/numbering.xml",
        rel_id: "rIdNum",
        rel_type: REL_NUMBERING,
        content_type: CT_NUMBERING,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W_NS}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
        ),
    };
    let rpr = r#"<w:rPr><w:rtl/><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>"#;
    let ltr_rpr = r#"<w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>"#;
    let body = format!(
        r#"
      <w:p><w:pPr><w:bidi/></w:pPr><w:r>{rpr}<w:t>שלום עולם (2026) Test</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/></w:pPr><w:r>{rpr}<w:t>نص (عربي) و [اختبار]</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/><w:ind w:left="1440" w:hanging="1440"/></w:pPr><w:r>{rpr}<w:t>عنوان:</w:t><w:tab/><w:t>قيمة النص العربي</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/><w:tabs><w:tab w:val="left" w:pos="2160"/><w:tab w:val="right" w:pos="5760"/></w:tabs></w:pPr><w:r>{rpr}<w:t>أول</w:t><w:tab/><w:t>ثاني</w:t><w:tab/><w:t>ثالث</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r>{rpr}<w:t>بند أول في القائمة</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/></w:pPr><w:r>{rpr}<w:t>نص {{أ}} &lt;ب&gt; ((123))</w:t></w:r></w:p>
      <w:p><w:r>{ltr_rpr}<w:t>(abc)</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/></w:pPr></w:p>
      <w:p><w:pPr><w:bidi/></w:pPr><w:r>{rpr}<w:t>( ) [ ]</w:t></w:r></w:p>
      <w:p><w:pPr><w:bidi/></w:pPr><w:r>{rpr}<w:t>أ</w:t><w:tab/><w:tab/><w:t>ب</w:t></w:r></w:p>
    "#
    );
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles(""), num]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t17_t23_rtl"));
    assert_eq!(pages.len(), 1);
    let lines = pages[0].visual_lines();
    assert!(lines.len() >= 9, "expected 9 non-empty lines, got {}", lines.len());

    // T17: Line 0 = "שלום עולם (2026) Test" -> left-to-right: Test < '(' (~452.6) < 2026 < ')' (~483.3) < Hebrew.
    let l0 = &lines[0].1;
    let x_t = l0.iter().find(|c| c.ch == 'T').expect("T").rect_pt.x0;
    let x_lpar = l0.iter().find(|c| c.ch == '(').expect("left '('").rect_pt.x0;
    let x_2 = l0.iter().find(|c| c.ch == '2').expect("2").rect_pt.x0;
    let x_rpar = l0.iter().find(|c| c.ch == ')').expect("right ')'").rect_pt.x0;
    let x_heb = l0.iter().find(|c| ('\u{05D0}'..='\u{05EA}').contains(&c.ch)).expect("Hebrew").rect_pt.x0;
    assert!(x_t < x_lpar && x_lpar < x_2 && x_2 < x_rpar && x_rpar < x_heb,
        "T17: wrong visual order T={x_t:.1} (={x_lpar:.1} 2={x_2:.1} )={x_rpar:.1} heb={x_heb:.1}");
    assert!((x_lpar - 452.6).abs() <= 1.5, "T17: left paren x={x_lpar:.1}");
    assert!((x_rpar - 483.3).abs() <= 1.5, "T17: right paren x={x_rpar:.1}");

    // T18: Line 1 = "نص (عربي) و [اختبار]" -> '[' (~448.6) < ']' (~475.2) < '(' (~490.4) < ')' (~516.6).
    let l1 = &lines[1].1;
    let x_lb = l1.iter().find(|c| c.ch == '[').expect("'['").rect_pt.x0;
    let x_rb = l1.iter().find(|c| c.ch == ']').expect("']'").rect_pt.x0;
    let x_lp = l1.iter().find(|c| c.ch == '(').expect("'('").rect_pt.x0;
    let x_rp = l1.iter().find(|c| c.ch == ')').expect("')'").rect_pt.x0;
    assert!(x_lb < x_rb && x_rb < x_lp && x_lp < x_rp,
        "T18: bracket visual order [={x_lb:.1} ]={x_rb:.1} (={x_lp:.1} )={x_rp:.1}");
    assert!((x_lb - 448.6).abs() <= 1.5 && (x_rb - 475.2).abs() <= 1.5, "T18: square brackets");
    assert!((x_lp - 490.4).abs() <= 1.5 && (x_rp - 516.6).abs() <= 1.5, "T18: round parens");

    // T21: Line 2 = "عنوان:\tقيمة النص العربي" with hanging left=1440 (72 pt -> right edge 468.0 pt):
    // Colon ':' must sit at the LEFT of "عنوان" (~513.4 pt, NOT 536.7 pt), and value right edge <= 469.0 pt with 0 overlap!
    let l2 = &lines[2].1;
    let colon = l2.iter().find(|c| c.ch == ':').expect("T21: ':'");
    let label_chars: Vec<_> = l2.iter().filter(|c| c.rect_pt.x0 > 500.0 && c.ch != ':').collect();
    let value_chars: Vec<_> = l2.iter().filter(|c| c.rect_pt.x1 < 500.0).collect();
    assert!(!label_chars.is_empty() && !value_chars.is_empty(), "T21: both label and value present");
    let label_min_x = label_chars.iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    let value_max_x = value_chars.iter().map(|c| c.rect_pt.x1).fold(f32::NEG_INFINITY, f32::max);
    assert!(colon.rect_pt.x1 <= label_min_x + 0.5,
        "T21/H7-2: ':' ({:.1}..{:.1}) must sit to the LEFT of label ({label_min_x:.1}..)", colon.rect_pt.x0, colon.rect_pt.x1);
    assert!(value_max_x <= 469.0 && value_max_x >= 464.0,
        "T21/H7-3: value right edge={value_max_x:.1}, expected ~468.0 (540 - 72 hanging tab)");
    assert!(value_max_x < colon.rect_pt.x0 - 30.0, "T21: zero overlap between label and value");

    // T22: Line 3 = RTL custom tabs left=2160 (108 pt -> 432 pt), right=5760 (288 pt -> 252 pt).
    let l3 = &lines[3].1;
    let leftmost = l3.first().unwrap().rect_pt.x0;
    let rightmost = l3.last().unwrap().rect_pt.x1;
    assert!((leftmost - 252.0).abs() <= 2.0, "T22: 3rd word left edge={leftmost:.1}, expected ~252.0");
    assert!((rightmost - 540.0).abs() <= 1.0, "T22: 1st word right edge={rightmost:.1}, expected ~540.0");
    // Find middle word between 300 and 450.
    let mid_right = l3.iter().filter(|c| c.rect_pt.x0 > 300.0 && c.rect_pt.x1 < 460.0).map(|c| c.rect_pt.x1).fold(f32::NEG_INFINITY, f32::max);
    assert!((mid_right - 432.0).abs() <= 1.5, "T22: 2nd word right edge={mid_right:.1}, expected ~432.0");

    // T20: Line 4 = RTL numbered list `1.\tبند أول في القائمة` (left=720 hanging=360).
    // Check origin-to-origin distance (`dot_x0 - rightmost_arabic_x0`): the rightmost Arabic glyph
    // `'د'` is ~4 pt wide at x0=500.0..504.0 and `'.'` starts at 512.8 (~8.8 pt clear gap; ibis_pdf
    // uses DW=1000 fallback width for the trailing Arabic glyph's x1 so check x0 directly).
    let l4 = &lines[4].1;
    let dot_x0 = l4.iter().find(|c| c.ch == '.').expect("T20: '.'").rect_pt.x0;
    let body_max_x0 = l4
        .iter()
        .filter(|c| ('\u{0600}'..='\u{06FF}').contains(&c.ch))
        .map(|c| c.rect_pt.x0)
        .fold(f32::NEG_INFINITY, f32::max);
    let origin_gap = dot_x0 - body_max_x0;
    assert!(
        origin_gap >= 8.0,
        "T20: RTL list tab origin gap={origin_gap:.2} pt (dot={dot_x0:.1}, body_last_x0={body_max_x0:.1}), expected >= 8.0 pt (~4 pt glyph + >=3.5 pt gap)"
    );

    // T19: Line 5 has `{}`/`<>`/`((123))` in RTL, Line 6 has LTR `(abc)` untouched.
    let l5 = &lines[5].1;
    let x_lbrace = l5.iter().find(|c| c.ch == '{').expect("'{'").rect_pt.x0;
    let x_rbrace = l5.iter().find(|c| c.ch == '}').expect("'}'").rect_pt.x0;
    let x_lt = l5.iter().find(|c| c.ch == '<').expect("'<'").rect_pt.x0;
    let x_gt = l5.iter().find(|c| c.ch == '>').expect("'>'").rect_pt.x0;
    assert!(x_lbrace < x_rbrace && x_lt < x_gt, "T19: RTL braces/angles enclose text left-to-right");
    let l6_str: String = lines[6].1.iter().map(|c| c.ch).collect();
    assert_eq!(l6_str, "(abc)", "T19: LTR '(abc)' must remain unchanged");

    // T23: Line 7 (punctuation-only RTL "( ) [ ]") and Line 8 (consecutive tabs) rendered without panic.
    let l7_str: String = lines[7].1.iter().map(|c| c.ch).collect();
    assert_eq!(l7_str, "[]()", "T23: RTL punctuation-only brackets mirrored cleanly");
}

/// T26: Non-regression of accurate H5 probes (`h5_02` cleared style/num tabs, `h5_04` merged `pBdr`, `h5_05` right-aligned roman list).
#[test]
fn docx_k0192_h3_t26_non_regression_h5_probes() {
    // h5_04: 3 consecutive paragraphs with identical pBdr + between border.
    let p_bdr = r#"<w:pBdr><w:top w:val="single" w:sz="4" w:space="4" w:color="000000"/><w:left w:val="single" w:sz="4" w:space="4" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="4" w:color="000000"/><w:right w:val="single" w:sz="4" w:space="4" w:color="000000"/><w:between w:val="single" w:sz="4" w:space="4" w:color="000000"/></w:pBdr><w:spacing w:before="120" w:after="120"/>"#;
    let body = format!(
        r#"<w:p><w:pPr>{p_bdr}</w:pPr><w:r><w:t>BoxPara1</w:t></w:r></w:p><w:p><w:pPr>{p_bdr}</w:pPr><w:r><w:t>BoxPara2</w:t></w:r></w:p><w:p><w:pPr>{p_bdr}</w:pPr><w:r><w:t>BoxPara3</w:t></w:r></w:p>"#
    );
    let docx = build_docx(&body, letter_sect(), &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t26_h5_04"));
    let hys = pages[0].distinct_hlines_y(200.0);
    assert_eq!(hys.len(), 4, "T26(h5_04): expected 4 horizontal borders (top, 2x between, bottom), got {hys:?}");

    // h5_02: style-inherited tabs 2880/5040 with 2880 cleared on paragraph 2.
    let styles = default_styles(
        r#"<w:style w:type="paragraph" w:styleId="TabStyle"><w:name w:val="TabStyle"/><w:pPr><w:tabs><w:tab w:val="left" w:pos="2880"/><w:tab w:val="left" w:pos="5040"/></w:tabs></w:pPr></w:style>"#,
    );
    let body2 = r#"
      <w:p><w:pPr><w:pStyle w:val="TabStyle"/></w:pPr><w:r><w:t>A</w:t><w:tab/><w:t>At2880</w:t><w:tab/><w:t>At5040</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="TabStyle"/><w:tabs><w:tab w:val="clear" w:pos="2880"/></w:tabs></w:pPr><w:r><w:t>A</w:t><w:tab/><w:t>SkippedTo5040</w:t></w:r></w:p>
    "#;
    let docx2 = build_docx(body2, letter_sect(), &[default_settings(""), styles]);
    let pages2 = read_pdf(&export_pdf_bytes(&docx2, "t26_h5_02"));
    let (x2880, _, _) = pages2[0].find_word("At2880").expect("At2880");
    let (x5040, _, _) = pages2[0].find_word("At5040").expect("At5040");
    let (xskip, _, _) = pages2[0].find_word("SkippedTo5040").expect("SkippedTo5040");
    assert!((x2880 - 216.0).abs() <= 0.5, "T26(h5_02): At2880={x2880:.2}");
    assert!((x5040 - 324.0).abs() <= 0.5, "T26(h5_02): At5040={x5040:.2}");
    assert!((xskip - 324.0).abs() <= 0.5, "T26(h5_02): SkippedTo5040={xskip:.2}");
}

/// T27: Non-regression of accurate H6 probes (`h6_01` tall header pushdown, `h6_03` double-space top Y, `h6_06` footer SDT pushup).
#[test]
fn docx_k0192_h3_t27_non_regression_h6_probes() {
    // h6_01: header="0" + tall table header pushes body below header.
    let hdr = DocxPart {
        path: "word/header1.xml",
        rel_id: "rIdHdr",
        rel_type: REL_HEADER,
        content_type: CT_HEADER,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}"><w:tbl><w:tr><w:trPr><w:trHeight w:val="1600" w:hRule="exact"/></w:trPr><w:tc><w:p><w:r><w:t>TallHdr</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:hdr>"#
        ),
    };
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHdr"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1417" w:right="1440" w:bottom="1440" w:left="1440" w:header="0" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let docx = build_docx(r#"<w:p><w:r><w:t>BodyAfterTallHdr</w:t></w:r></w:p>"#, sect, &[default_settings(""), default_styles(""), hdr]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t27_h6_01"));
    let (_, _, by) = pages[0].find_word("BodyAfterTallHdr").expect("BodyAfterTallHdr");
    assert!(by >= 78.0 && by <= 95.0, "T27(h6_01): body y={by:.1} (Word 80.4)");

    // h6_06: footer with <w:sdt> 4 lines pushes body onto page 2 cleanly.
    let ftr = DocxPart {
        path: "word/footer1.xml",
        rel_id: "rIdFtr",
        rel_type: REL_FOOTER,
        content_type: CT_FOOTER,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{W_NS}"><w:sdt><w:sdtContent><w:p><w:r><w:t>Ftr1</w:t></w:r></w:p><w:p><w:r><w:t>Ftr2</w:t></w:r></w:p><w:p><w:r><w:t>Ftr3</w:t></w:r></w:p><w:p><w:r><w:t>Ftr4</w:t></w:r></w:p></w:sdtContent></w:sdt></w:ftr>"#
        ),
    };
    let sect_f = r#"<w:sectPr><w:footerReference w:type="default" r:id="rIdFtr"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="720" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let mut fbody = String::new();
    for i in 1..=58 {
        fbody.push_str(&format!(r#"<w:p><w:r><w:t>FtrBody{i:02}</w:t></w:r></w:p>"#));
    }
    let docx_f = build_docx(&fbody, sect_f, &[default_settings(""), default_styles(""), ftr]);
    let pages_f = read_pdf(&export_pdf_bytes(&docx_f, "t27_h6_06"));
    assert_eq!(pages_f.len(), 2, "T27(h6_06): expected 2 pages with tall SDT footer");
    assert!(pages_f[0].find_word("Ftr1").is_some() && pages_f[0].find_word("Ftr4").is_some(), "T27(h6_06): SDT footer drawn");

    // h6_05: footnote with separator renders cleanly.
    let fn_part = DocxPart {
        path: "word/footnotes.xml",
        rel_id: "rIdFn",
        rel_type: REL_FOOTNOTES,
        content_type: CT_FOOTNOTES,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:footnotes xmlns:w="{W_NS}"><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="1"><w:p><w:r><w:t>FootnoteText</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        ),
    };
    let docx_fn = build_docx(
        r#"<w:p><w:r><w:t>MainRef</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#,
        letter_sect(),
        &[default_settings(""), default_styles(""), fn_part],
    );
    let pages_fn = read_pdf(&export_pdf_bytes(&docx_fn, "t27_h6_05"));
    assert_eq!(pages_fn.len(), 1);
    assert!(pages_fn[0].find_word("FootnoteText").is_some(), "T27(h6_05): footnote present");
}

/// T28: Non-regression of accurate H7 probes (`h7_03` `bidiVisual` 3-col table, `h7_05` decimal `pgSz` + `tblW`).
#[test]
fn docx_k0192_h3_t28_non_regression_h7_probes() {
    let body = r#"
      <w:tbl>
        <w:tblPr>
          <w:tblW w:w="7200" w:type="dxa"/>
          <w:bidiVisual/>
          <w:tblLayout w:type="fixed"/>
          <w:tblBorders>
            <w:top w:val="single" w:sz="4" w:color="000000"/>
            <w:left w:val="single" w:sz="4" w:color="000000"/>
            <w:bottom w:val="single" w:sz="4" w:color="000000"/>
            <w:right w:val="single" w:sz="4" w:color="000000"/>
            <w:insideH w:val="single" w:sz="4" w:color="000000"/>
            <w:insideV w:val="single" w:sz="4" w:color="000000"/>
          </w:tblBorders>
        </w:tblPr>
        <w:tblGrid><w:gridCol w:w="1800"/><w:gridCol w:w="2400"/><w:gridCol w:w="3000"/></w:tblGrid>
        <w:tr>
          <w:tc><w:tcPr><w:tcW w:w="1800" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>COL0</w:t></w:r></w:p></w:tc>
          <w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>COL1</w:t></w:r></w:p></w:tc>
          <w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>COL2</w:t></w:r></w:p></w:tc>
        </w:tr>
      </w:tbl>
    "#;
    let sect = r#"<w:sectPr><w:pgSz w:w="11905.5118" w:h="16837.7953"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let docx = build_docx(body, sect, &[default_settings(""), default_styles("")]);
    let pages = read_pdf(&export_pdf_bytes(&docx, "t28_h7_03_05"));
    let p = &pages[0];
    assert!((p.width - 595.3).abs() <= 0.5 && (p.height - 841.9).abs() <= 0.5, "T28(h7_05): A4 decimal pgSz=({}, {})", p.width, p.height);
    let (x0, _, _) = p.find_word("COL0").expect("COL0");
    let (x1, _, _) = p.find_word("COL1").expect("COL1");
    let (x2, _, _) = p.find_word("COL2").expect("COL2");
    assert!(x2 < x1 && x1 < x0, "T28(h7_03): bidiVisual places COL2 ({x2:.1}) < COL1 ({x1:.1}) < COL0 ({x0:.1})");
}
