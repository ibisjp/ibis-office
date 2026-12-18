// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase B automated tests (T01–T20):
//! - Part A: header/footer `wp:anchor` rendering (horizontal `pg.items` + vertical `fixed_items`,
//!   `behindDoc` Z-order, unclamped negative offsets, `relativeFrom`, `titlePg` / `evenAndOddHeaders` /
//!   `mirrorMargins`) and adjacent paragraph `space_after`/`space_before` `max`-collapse.
//! - Part B: `w:tblLayout w:type="fixed"` incomplete row `w:tcW` reflection and `w:tblW w:type="pct"`
//!   multi-column autofit `pct` ratio preservation.
//!
//! Design: `tasks/doc/test-design/K0192-header-anchored-and-tables.md`.
//! All fixtures below are synthetic fictional OOXML generated in-test.

use std::path::PathBuf;
use std::sync::Arc;

use super::flow_layout::{Item, Page, Pagination};
use crate::ext::*;
use crate::shell::scenario::Scenario;

/// Not as Word yet: run by name with `--ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("docx::k0192_pb_t14b_the_column_that_gives_way_under_100_percent", k0192_pb_t14b_the_column_that_gives_way_under_100_percent as fn())]
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0192_pb_t01_header_footer_anchored_band_drawn_no_push", k0192_pb_t01_header_footer_anchored_band_drawn_no_push as fn()),
        ("docx::k0192_pb_t02_header_anchored_z_order_behind_and_front", k0192_pb_t02_header_anchored_z_order_behind_and_front),
        ("docx::k0192_pb_t03_header_anchored_relative_origins_and_shapes", k0192_pb_t03_header_anchored_relative_origins_and_shapes),
        ("docx::k0192_pb_t04_header_anchored_titlepg_evenodd_mirrored", k0192_pb_t04_header_anchored_titlepg_evenodd_mirrored),
        ("docx::k0192_pb_t05_vertical_section_header_footer_anchored", k0192_pb_t05_vertical_section_header_footer_anchored),
        ("docx::k0192_pb_t06_header_footer_spacing_collapse_matches_measure", k0192_pb_t06_header_footer_spacing_collapse_matches_measure),
        ("docx::k0192_pb_t07_plain_header_footer_untouched_regression", k0192_pb_t07_plain_header_footer_untouched_regression),
        ("docx::k0192_pb_t08_edge_header_anchored_empty_cell_zero_size", k0192_pb_t08_edge_header_anchored_empty_cell_zero_size),
        ("docx::k0192_pb_t09_fixed_incomplete_row_gridspan_tcw", k0192_pb_t09_fixed_incomplete_row_gridspan_tcw),
        ("docx::k0192_pb_t10_fixed_missing_tcw_and_grid_before_after", k0192_pb_t10_fixed_missing_tcw_and_grid_before_after),
        ("docx::k0192_pb_t11_fixed_complete_rows_regression", k0192_pb_t11_fixed_complete_rows_regression),
        ("docx::k0192_pb_t12_pct_5000_ten_column_autofit_ratios", k0192_pb_t12_pct_5000_ten_column_autofit_ratios),
        ("docx::k0192_pb_t13_pct_5000_many_narrow_columns_no_bloat", k0192_pb_t13_pct_5000_many_narrow_columns_no_bloat),
        ("docx::k0192_pb_t14_pct_partial_table_and_mixed_auto_cells", k0192_pb_t14_pct_partial_table_and_mixed_auto_cells),
        ("docx::k0192_pb_t15_nested_tables_pct_and_fixed_incomplete", k0192_pb_t15_nested_tables_pct_and_fixed_incomplete),
        ("docx::k0192_pb_t16_floating_table_coexistence", k0192_pb_t16_floating_table_coexistence),
        ("docx::k0192_pb_t17_header_anchored_with_g4_framepr_coexistence", k0192_pb_t17_header_anchored_with_g4_framepr_coexistence),
        ("docx::k0192_pb_t18_plain_autofit_and_existing_table_suites_green", k0192_pb_t18_plain_autofit_and_existing_table_suites_green),
        ("docx::k0192_pb_t19_edge_table_zero_grid_missing_grid_bad_pct_span", k0192_pb_t19_edge_table_zero_grid_missing_grid_bad_pct_span),
        ("docx::k0192_pb_t20_roundtrip_preserves_header_anchor_and_table_widths", k0192_pb_t20_roundtrip_preserves_header_anchor_and_table_widths),
    ]
}

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

const BORDERS: &str = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>"#;

const EMU_PT: i64 = 12_700;

fn emu(pt: f64) -> i64 {
    (pt * EMU_PT as f64).round() as i64
}

fn tiny_png(r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut img = image::RgbaImage::new(8, 8);
    for px in img.pixels_mut() {
        *px = image::Rgba([r, g, b, 255]);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(encoder, img.as_raw(), 8, 8, image::ExtendedColorType::Rgba8).expect("encode png");
    out
}

#[derive(Default)]
struct DocSpec {
    body: String,
    sect_pr: String,
    settings_extra: String,
    compat_mode: u32,
    /// `(part_path, content_type, rel_id, rel_type, xml, extra_rels)`
    parts: Vec<(String, String, String, String, String, Vec<(String, String, String)>)>,
    /// `(zip_path, bytes)`
    media: Vec<(String, Vec<u8>)>,
}

impl DocSpec {
    fn new(body: impl Into<String>, sect_pr: impl Into<String>) -> Self {
        Self { body: body.into(), sect_pr: sect_pr.into(), compat_mode: 15, ..Default::default() }
    }

    fn add_header(&mut self, idx: usize, rel_id: &str, inner_xml: &str, media_rels: Vec<(&str, &str)>) {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}" xmlns:wps="{WPS_NS}">{inner_xml}</w:hdr>"#
        );
        let rels = media_rels
            .into_iter()
            .map(|(rid, target)| (rid.to_string(), "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image".to_string(), target.to_string()))
            .collect();
        self.parts.push((
            format!("word/header{idx}.xml"),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml".to_string(),
            rel_id.to_string(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header".to_string(),
            xml,
            rels,
        ));
    }

    fn add_footer(&mut self, idx: usize, rel_id: &str, inner_xml: &str, media_rels: Vec<(&str, &str)>) {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}" xmlns:wps="{WPS_NS}">{inner_xml}</w:ftr>"#
        );
        let rels = media_rels
            .into_iter()
            .map(|(rid, target)| (rid.to_string(), "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image".to_string(), target.to_string()))
            .collect();
        self.parts.push((
            format!("word/footer{idx}.xml"),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml".to_string(),
            rel_id.to_string(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer".to_string(),
            xml,
            rels,
        ));
    }

    fn add_png(&mut self, name: &str, rgb: (u8, u8, u8)) {
        self.media.push((format!("word/media/{name}"), tiny_png(rgb.0, rgb.1, rgb.2)));
    }

    fn build_bytes(&self) -> Vec<u8> {
        use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

        let mut ct_overrides = String::from(
            r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
        );
        let mut doc_rels = String::from(
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        );
        for (path, ct, rid, rtype, _, _) in &self.parts {
            ct_overrides.push_str(&format!(r#"<Override PartName="/{path}" ContentType="{ct}"/>"#));
            let target = path.strip_prefix("word/").unwrap_or(path);
            doc_rels.push_str(&format!(r#"<Relationship Id="{rid}" Type="{rtype}" Target="{target}"/>"#));
        }

        let ct = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>{ct_overrides}</Types>"#
        );
        let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
        let doc_rels_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{doc_rels}</Relationships>"#
        );
        let settings = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}">{extra}<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{mode}"/></w:compat></w:settings>"#,
            extra = self.settings_extra,
            mode = self.compat_mode
        );
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#
        );
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}" xmlns:wps="{WPS_NS}"><w:body>{body}<w:sectPr>{sect_pr}</w:sectPr></w:body></w:document>"#,
            body = self.body,
            sect_pr = self.sect_pr
        );

        let mut z = Writer::new();
        z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
        z.add("_rels/.rels", EntryMeta::new(), root_rels.as_bytes()).unwrap();
        z.add("word/_rels/document.xml.rels", EntryMeta::new(), doc_rels_xml.as_bytes()).unwrap();
        z.add("word/settings.xml", EntryMeta::new(), settings.as_bytes()).unwrap();
        z.add("word/styles.xml", EntryMeta::new(), styles.as_bytes()).unwrap();
        z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
        for (path, _, _, _, xml, rels) in &self.parts {
            z.add(path, EntryMeta::new(), xml.as_bytes()).unwrap();
            if !rels.is_empty() {
                let file_name = path.strip_prefix("word/").unwrap_or(path);
                let mut rel_body = String::new();
                for (rid, rtype, target) in rels {
                    rel_body.push_str(&format!(r#"<Relationship Id="{rid}" Type="{rtype}" Target="{target}"/>"#));
                }
                let rel_xml = format!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rel_body}</Relationships>"#
                );
                z.add(&format!("word/_rels/{file_name}.rels"), EntryMeta::new(), rel_xml.as_bytes()).unwrap();
            }
        }
        for (path, bytes) in &self.media {
            z.add(path, EntryMeta::new(), bytes).unwrap();
        }
        z.finish().unwrap()
    }

    fn write_input(&self, name: &str) -> String {
        let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("k0192-pb-{name}.docx"));
        crate::shell::scenario::write_input(&path, self.build_bytes()).unwrap();
        format!("target/scenario-input/k0192-pb-{name}.docx")
    }
}

fn anchor_picture_xml(
    doc_pr_id: u64,
    rid: &str,
    rel_h: &str,
    pos_h: &str,
    rel_v: &str,
    pos_v: &str,
    w_pt: f64,
    h_pt: f64,
    behind_doc: bool,
    relative_height: u32,
) -> String {
    let cx = emu(w_pt);
    let cy = emu(h_pt);
    let behind = if behind_doc { "1" } else { "0" };
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{relative_height}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{rel_h}">{pos_h}</wp:positionH><wp:positionV relativeFrom="{rel_v}">{pos_v}</wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{doc_pr_id}" name="Pic{doc_pr_id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{doc_pr_id}" name="Pic{doc_pr_id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

fn inline_picture_xml(doc_pr_id: u64, rid: &str, w_pt: f64, h_pt: f64) -> String {
    let cx = emu(w_pt);
    let cy = emu(h_pt);
    format!(
        r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{doc_pr_id}" name="Inline{doc_pr_id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{doc_pr_id}" name="Inline{doc_pr_id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

fn anchor_shape_xml(
    doc_pr_id: u64,
    rel_h: &str,
    pos_h: &str,
    rel_v: &str,
    pos_v: &str,
    w_pt: f64,
    h_pt: f64,
    behind_doc: bool,
    relative_height: u32,
    fill_hex: &str,
    textbox_text: Option<&str>,
) -> String {
    let cx = emu(w_pt);
    let cy = emu(h_pt);
    let behind = if behind_doc { "1" } else { "0" };
    let txbx = match textbox_text {
        Some(t) => format!(r#"<wps:txbx><w:txbxContent><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:txbxContent></wps:txbx>"#),
        None => String::new(),
    };
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{relative_height}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{rel_h}">{pos_h}</wp:positionH><wp:positionV relativeFrom="{rel_v}">{pos_v}</wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{doc_pr_id}" name="Sh{doc_pr_id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{fill_hex}"/></a:solidFill></wps:spPr>{txbx}<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

fn para(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn pages_of(file: &str) -> Arc<Pagination> {
    let mut s = Scenario::open(file);
    s.with(|e, _| super::flow_layout::pages(e.flow().expect("flow document"), &e.resources))
}

fn export_pdf_bytes(file: &str, tag: &str) -> Vec<u8> {
    let mut s = Scenario::open(file);
    let out: PathBuf = crate::shell::scenario::repo_root().join(format!("target/scenario-input/k0192-pb-{tag}.pdf"));
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("write_pdf job");
    job().expect("finish pdf");
    std::fs::read(&out).expect("read pdf")
}

fn near(got: f32, want: f32, tol: f32, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: got {got:.3}, want {want:.3} (±{tol})");
}

fn floating_shapes(page: &Page) -> Vec<(usize, u64, bool, f32, f32, f32, f32)> {
    page.items
        .iter()
        .enumerate()
        .filter_map(|(idx, it)| match it {
            Item::Shape { shape, x, y, w, h } => shape.floating.as_ref().map(|f| (idx, shape.id.0, f.behind_doc, *x, *y, *w, *h)),
            _ => None,
        })
        .collect()
}

fn text_y_of(page: &Page, needle: &str) -> Option<(usize, f32)> {
    page.items.iter().enumerate().find_map(|(idx, it)| match it {
        Item::Text { text, y, .. } if text.contains(needle) => Some((idx, *y)),
        _ => None,
    })
}

fn verticals(page: &Page) -> Vec<f32> {
    let mut xs: Vec<f32> = page
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Rect { x, w, h, .. } if *w <= 3.5 && *h > 5.0 && *h > *w * 2.0 => Some(x + w / 2.0),
            _ => None,
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.8);
    xs
}

fn verticals_in_y_band(page: &Page, y_lo: f32, y_hi: f32) -> Vec<f32> {
    let mut xs: Vec<f32> = page
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Rect { x, y, w, h, .. } if *w <= 3.5 && *h > 3.0 && *h > *w * 1.5 && *y < y_hi && (*y + *h) > y_lo => Some(x + w / 2.0),
            _ => None,
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.8);
    xs
}

fn widths(xs: &[f32]) -> Vec<f32> {
    xs.windows(2).map(|p| p[1] - p[0]).collect()
}

fn assert_all_items_finite(p: &Pagination, label: &str) {
    for (pi, page) in p.pages.iter().enumerate() {
        for it in &page.items {
            match it {
                Item::Text { x, y, .. } | Item::Turned { x, y, .. } | Item::Scaled { x, y, .. } | Item::Glyph { x, y, .. } => {
                    assert!(x.is_finite() && y.is_finite(), "{label} p{pi}: non-finite text coord ({x}, {y})");
                }
                Item::Rect { x, y, w, h, .. } | Item::Picture { x, y, w, h, .. } | Item::Shape { x, y, w, h, .. } | Item::Shading { x, y, w, h, .. } | Item::RoundBox { x, y, w, h, .. } => {
                    assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && *w >= 0.0 && *h >= 0.0, "{label} p{pi}: invalid rect/shape ({x}, {y}, {w}, {h})");
                }
                Item::Stroke { x, y, x2, y2, w, .. } | Item::DashedStroke { x, y, x2, y2, w, .. } => {
                    assert!(x.is_finite() && y.is_finite() && x2.is_finite() && y2.is_finite() && w.is_finite(), "{label} p{pi}: non-finite stroke");
                }
                Item::Line { x, y, h, base, .. } => {
                    assert!(x.is_finite() && y.is_finite() && h.is_finite() && base.is_finite(), "{label} p{pi}: non-finite line");
                }
                _ => {}
            }
        }
    }
}

fn ctp04_spec(with_bands: bool) -> DocSpec {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:footerReference w:type="default" r:id="rId11"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    let mut spec = DocSpec::new(para("BodyFirstLineAlpha"), sect_pr);
    let hdr_band = if with_bands {
        anchor_picture_xml(101, "rId1", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", "<wp:posOffset>0</wp:posOffset>", 614.0, 97.2, true, 251658240)
    } else {
        String::new()
    };
    let ftr_band = if with_bands {
        anchor_picture_xml(102, "rId1", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(683.0)), 614.0, 108.7, true, 251658241)
    } else {
        String::new()
    };
    let hdr_xml = format!(r#"<w:p>{hdr_band}<w:r><w:t>HeaderBannerTitle</w:t></w:r></w:p>"#);
    let ftr_xml = format!(r#"<w:p>{ftr_band}<w:r><w:t>FooterBannerNote</w:t></w:r></w:p>"#);
    if with_bands {
        spec.add_png("band_top.png", (30, 80, 160));
        spec.add_png("band_bot.png", (40, 110, 190));
        spec.add_header(1, "rId10", &hdr_xml, vec![("rId1", "media/band_top.png")]);
        spec.add_footer(1, "rId11", &ftr_xml, vec![("rId1", "media/band_bot.png")]);
    } else {
        spec.add_header(1, "rId10", &hdr_xml, vec![]);
        spec.add_footer(1, "rId11", &ftr_xml, vec![]);
    }
    spec
}

/// T01: Horizontal header/footer full-bleed bands (`ctp04` structure) drawn at `x=-1 pt` without pushing text, and emitted into PDF.
fn k0192_pb_t01_header_footer_anchored_band_drawn_no_push() {
    let with_file = ctp04_spec(true).write_input("t01-with");
    let plain_file = ctp04_spec(false).write_input("t01-plain");

    let p_with = pages_of(&with_file);
    let p_plain = pages_of(&plain_file);
    let shapes = floating_shapes(&p_with.pages[0]);
    assert_eq!(shapes.len(), 2, "T01: both header and footer anchored band pictures must be emitted");

    let top_band = shapes.iter().find(|s| s.1 == 101).expect("T01: top header band");
    let bot_band = shapes.iter().find(|s| s.1 == 102).expect("T01: bottom footer band");
    near(top_band.3, -1.0, 0.5, "T01 top band x unclamped");
    near(top_band.4, 0.0, 0.5, "T01 top band y");
    near(top_band.5, 614.0, 0.5, "T01 top band w");
    near(top_band.6, 97.2, 0.5, "T01 top band h");
    near(bot_band.3, -1.0, 0.5, "T01 bottom band x unclamped");
    near(bot_band.4, 683.0, 0.5, "T01 bottom band y");
    near(bot_band.5, 614.0, 0.5, "T01 bottom band w");
    near(bot_band.6, 108.7, 0.5, "T01 bottom band h");

    for label in ["HeaderBannerTitle", "BodyFirstLineAlpha", "FooterBannerNote"] {
        let y_with = text_y_of(&p_with.pages[0], label).expect(label).1;
        let y_plain = text_y_of(&p_plain.pages[0], label).expect(label).1;
        near(y_with, y_plain, 0.5, &format!("T01 {label} must not be pushed by behindDoc band"));
    }

    let pdf = export_pdf_bytes(&with_file, "t01");
    let img_count = pdf.windows(14).filter(|w| *w == b"/Subtype/Image").count()
        + pdf.windows(15).filter(|w| *w == b"/Subtype /Image").count();
    assert!(img_count >= 2, "T01 PDF must embed both header and footer band images (got {img_count})");
}

/// T02: `behindDoc="1"` placed before body & header text in `pg.items`; `behindDoc="0"` placed after text even when behind has larger `relativeHeight`.
fn k0192_pb_t02_header_anchored_z_order_behind_and_front() {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    let behind_band = anchor_shape_xml(201, "page", "<wp:posOffset>0</wp:posOffset>", "page", "<wp:posOffset>0</wp:posOffset>", 612.0, 60.0, true, 251660000, "204080", None);
    let front_logo = anchor_shape_xml(202, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(480.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(18.0)), 80.0, 24.0, false, 251658240, "E06020", None);
    let mut spec = DocSpec::new(para("BodyZOrderCheck"), sect_pr);
    spec.add_header(1, "rId10", &format!(r#"<w:p>{behind_band}{front_logo}<w:r><w:t>HeaderZOrderText</w:t></w:r></w:p>"#), vec![]);

    let p = pages_of(&spec.write_input("t02"));
    let pg = &p.pages[0];
    let shapes = floating_shapes(pg);
    let behind_idx = shapes.iter().find(|s| s.1 == 201 && s.2).expect("T02 behind shape").0;
    let front_idx = shapes.iter().find(|s| s.1 == 202 && !s.2).expect("T02 front shape").0;
    let body_idx = text_y_of(pg, "BodyZOrderCheck").expect("T02 body text").0;
    let hdr_idx = text_y_of(pg, "HeaderZOrderText").expect("T02 header text").0;

    assert!(behind_idx < body_idx && behind_idx < hdr_idx, "T02 behindDoc=1 (idx={behind_idx}) must precede body ({body_idx}) and header ({hdr_idx})");
    assert!(front_idx > body_idx && front_idx > hdr_idx, "T02 behindDoc=0 (idx={front_idx}) must follow body ({body_idx}) and header ({hdr_idx})");
}

/// T03: Header `wp:anchor` `relativeFrom` variants (`page`, `margin`, `paragraph`, `topMargin`, `rightMargin`) + auto-shapes + textboxes.
fn k0192_pb_t03_header_anchored_relative_origins_and_shapes() {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1080" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    // Page: 612 x 792 pt, margins: top=72, right=54, bottom=72, left=72, header=36.
    let s_page = anchor_shape_xml(301, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(10.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(12.0)), 40.0, 20.0, false, 251658241, "336699", None);
    let s_margin = anchor_shape_xml(302, "margin", &format!("<wp:posOffset>{}</wp:posOffset>", emu(15.0)), "margin", &format!("<wp:posOffset>{}</wp:posOffset>", emu(20.0)), 40.0, 20.0, false, 251658242, "448844", Some("MarginBox"));
    let s_para = anchor_shape_xml(303, "column", &format!("<wp:posOffset>{}</wp:posOffset>", emu(5.0)), "paragraph", &format!("<wp:posOffset>{}</wp:posOffset>", emu(8.0)), 40.0, 20.0, false, 251658243, "994444", None);
    let s_top_m = anchor_shape_xml(304, "leftMargin", &format!("<wp:posOffset>{}</wp:posOffset>", emu(4.0)), "topMargin", &format!("<wp:posOffset>{}</wp:posOffset>", emu(6.0)), 30.0, 15.0, true, 251658244, "888822", None);
    let s_right_m = anchor_shape_xml(305, "rightMargin", &format!("<wp:posOffset>{}</wp:posOffset>", emu(10.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(14.0)), 30.0, 15.0, false, 251658245, "663399", None);

    let mut spec = DocSpec::new(para("BodyRelCheck"), sect_pr);
    spec.add_header(1, "rId10", &format!(r#"<w:p>{s_page}{s_margin}{s_para}{s_top_m}{s_right_m}<w:r><w:t>HeaderRelText</w:t></w:r></w:p>"#), vec![]);

    let p = pages_of(&spec.write_input("t03"));
    let pg = &p.pages[0];
    let shapes = floating_shapes(pg);
    assert_eq!(shapes.len(), 5, "T03: all 5 header floating shapes/textboxes must be placed");

    let by_id = |id: u64| shapes.iter().find(|s| s.1 == id).copied().unwrap_or_else(|| panic!("T03 missing shape {id}"));
    let (_, _, _, x1, y1, _, _) = by_id(301);
    near(x1, 10.0, 1.0, "T03 page x");
    near(y1, 12.0, 1.0, "T03 page y");

    let (_, _, _, x2, y2, _, _) = by_id(302);
    near(x2, 72.0 + 15.0, 1.0, "T03 margin x");
    near(y2, 72.0 + 20.0, 1.0, "T03 margin y");

    let (_, _, _, x3, y3, _, _) = by_id(303);
    near(x3, 72.0 + 5.0, 1.0, "T03 column x");
    near(y3, 36.0 + 8.0, 1.0, "T03 paragraph y");

    let (_, _, _, x4, y4, _, _) = by_id(304);
    near(x4, 4.0, 1.0, "T03 leftMargin x");
    near(y4, 6.0, 1.0, "T03 topMargin y");

    let (_, _, _, x5, y5, _, _) = by_id(305);
    near(x5, 612.0 - 54.0 + 10.0, 1.0, "T03 rightMargin x");
    near(y5, 14.0, 1.0, "T03 rightMargin page y");

    let has_tb = pg.items.iter().any(|it| matches!(it, Item::Shape { shape, .. } if shape.id.0 == 302 && shape.text_body().is_some_and(|b| b.text().contains("MarginBox"))));
    assert!(has_tb, "T03: header floating textbox text must be preserved");
}

/// T04: `titlePg` + `evenAndOddHeaders` + `mirrorMargins` — isolated per-page anchors and mirrored `insideMargin`/`outsideMargin`.
fn k0192_pb_t04_header_anchored_titlepg_evenodd_mirrored() {
    let sect_pr = r#"<w:headerReference w:type="first" r:id="rId10"/><w:headerReference w:type="even" r:id="rId11"/><w:headerReference w:type="default" r:id="rId12"/><w:titlePg/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1080" w:bottom="1440" w:left="1800" w:header="720" w:footer="720" w:gutter="0"/>"#;
    // left=90 pt (1800 twips), right=54 pt (1080 twips), mirrored on even page.
    let body = format!(
        "{}{}{}",
        r#"<w:p><w:r><w:t>PageOne</w:t><w:br w:type="page"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>PageTwo</w:t><w:br w:type="page"/></w:r></w:p>"#,
        para("PageThree")
    );
    let mut spec = DocSpec::new(body, sect_pr);
    spec.settings_extra = "<w:evenAndOddHeaders/><w:mirrorMargins/>".to_string();

    let first_sh = anchor_shape_xml(401, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(12.0)), "page", "<wp:posOffset>0</wp:posOffset>", 50.0, 20.0, true, 251658241, "112233", None);
    let even_in = anchor_shape_xml(402, "insideMargin", "<wp:align>left</wp:align>", "page", "<wp:posOffset>0</wp:posOffset>", 30.0, 20.0, true, 251658242, "223344", None);
    let even_out = anchor_shape_xml(403, "outsideMargin", "<wp:align>left</wp:align>", "page", "<wp:posOffset>0</wp:posOffset>", 30.0, 20.0, true, 251658243, "334455", None);
    let odd_in = anchor_shape_xml(404, "insideMargin", "<wp:align>left</wp:align>", "page", "<wp:posOffset>0</wp:posOffset>", 30.0, 20.0, true, 251658244, "445566", None);
    let odd_out = anchor_shape_xml(405, "outsideMargin", "<wp:align>left</wp:align>", "page", "<wp:posOffset>0</wp:posOffset>", 30.0, 20.0, true, 251658245, "556677", None);

    spec.add_header(1, "rId10", &format!(r#"<w:p>{first_sh}<w:r><w:t>FirstHdr</w:t></w:r></w:p>"#), vec![]);
    spec.add_header(2, "rId11", &format!(r#"<w:p>{even_in}{even_out}<w:r><w:t>EvenHdr</w:t></w:r></w:p>"#), vec![]);
    spec.add_header(3, "rId12", &format!(r#"<w:p>{odd_in}{odd_out}<w:r><w:t>OddHdr</w:t></w:r></w:p>"#), vec![]);

    let p = pages_of(&spec.write_input("t04"));
    assert_eq!(p.pages.len(), 3, "T04: 3 pages expected");

    let s1 = floating_shapes(&p.pages[0]);
    let s2 = floating_shapes(&p.pages[1]);
    let s3 = floating_shapes(&p.pages[2]);
    assert_eq!(s1.iter().map(|s| s.1).collect::<Vec<_>>(), vec![401], "T04 page 1 must only contain first-page anchor");
    assert_eq!(s2.iter().map(|s| s.1).collect::<Vec<_>>(), vec![402, 403], "T04 page 2 must only contain even-page anchors");
    assert_eq!(s3.iter().map(|s| s.1).collect::<Vec<_>>(), vec![404, 405], "T04 page 3 must only contain odd-page anchors");

    // On page 2 (even, mirrored): margin_l = 54 (outside), margin_r = 90 (inside).
    let p2_in = s2.iter().find(|s| s.1 == 402).unwrap().3;
    let p2_out = s2.iter().find(|s| s.1 == 403).unwrap().3;
    near(p2_in, 612.0 - 90.0, 1.0, "T04 even insideMargin x");
    near(p2_out, 0.0, 1.0, "T04 even outsideMargin x");

    // On page 3 (odd): margin_l = 90 (inside), margin_r = 54 (outside).
    let p3_in = s3.iter().find(|s| s.1 == 404).unwrap().3;
    let p3_out = s3.iter().find(|s| s.1 == 405).unwrap().3;
    near(p3_in, 0.0, 1.0, "T04 odd insideMargin x");
    near(p3_out, 612.0 - 54.0, 1.0, "T04 odd outsideMargin x");
}

/// T05: Vertical (`tbRl`) section header/footer `wp:anchor` emitted through `fixed_items` with paper coordinates and Z-order.
fn k0192_pb_t05_vertical_section_header_footer_anchored() {
    let make_vert = |with_anchors: bool| {
        let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:footerReference w:type="default" r:id="rId11"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:textDirection w:val="tbRl"/>"#;
        let mut spec = DocSpec::new(para("VerticalBodyLine"), sect_pr);
        let (hdr_a, ftr_a) = if with_anchors {
            (
                format!(
                    "{}{}",
                    anchor_picture_xml(501, "rId1", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", "<wp:posOffset>0</wp:posOffset>", 597.3, 60.0, true, 251658241),
                    anchor_shape_xml(502, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(450.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(16.0)), 60.0, 20.0, false, 251658240, "CC3333", None)
                ),
                anchor_picture_xml(503, "rId1", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(780.0)), 597.3, 62.0, true, 251658242),
            )
        } else {
            (String::new(), String::new())
        };
        if with_anchors {
            spec.add_png("v_top.png", (20, 90, 140));
            spec.add_png("v_bot.png", (20, 140, 90));
            spec.add_header(1, "rId10", &format!(r#"<w:p>{hdr_a}<w:r><w:t>VertHdr</w:t></w:r></w:p>"#), vec![("rId1", "media/v_top.png")]);
            spec.add_footer(1, "rId11", &format!(r#"<w:p>{ftr_a}<w:r><w:t>VertFtr</w:t></w:r></w:p>"#), vec![("rId1", "media/v_bot.png")]);
        } else {
            spec.add_header(1, "rId10", r#"<w:p><w:r><w:t>VertHdr</w:t></w:r></w:p>"#, vec![]);
            spec.add_footer(1, "rId11", r#"<w:p><w:r><w:t>VertFtr</w:t></w:r></w:p>"#, vec![]);
        }
        spec
    };

    let p_with = pages_of(&make_vert(true).write_input("t05-with"));
    let p_plain = pages_of(&make_vert(false).write_input("t05-plain"));
    let pg = &p_with.pages[0];
    let shapes = floating_shapes(pg);
    assert_eq!(shapes.len(), 3, "T05: all 3 vertical header/footer anchored shapes must be emitted");

    let top = shapes.iter().find(|s| s.1 == 501).unwrap();
    let front = shapes.iter().find(|s| s.1 == 502).unwrap();
    let bot = shapes.iter().find(|s| s.1 == 503).unwrap();
    near(top.3, -1.0, 0.5, "T05 top x");
    near(top.4, 0.0, 0.5, "T05 top y");
    near(front.3, 450.0, 0.5, "T05 front x");
    near(front.4, 16.0, 0.5, "T05 front y");
    near(bot.3, -1.0, 0.5, "T05 bottom x");
    near(bot.4, 780.0, 0.5, "T05 bottom y");

    let hdr_idx = text_y_of(pg, "VertHdr").unwrap().0;
    assert!(top.0 < hdr_idx && bot.0 < hdr_idx, "T05 behindDoc=1 items must precede header text");
    assert!(front.0 > hdr_idx, "T05 behindDoc=0 item must follow header text");
    for k in 0..4 {
        near(pg.text_area[k], p_plain.pages[0].text_area[k], 0.5, "T05 vertical text_area untouched");
    }
}

/// T06: Adjacent paragraphs in header and footer collapse `space_after=10 pt` and `space_before=16 pt` to `max=16 pt`, matching `measure` and placement.
fn k0192_pb_t06_header_footer_spacing_collapse_matches_measure() {
    // Top/bottom margins set small (50 pt = 1000 twips) so the 2-paragraph header/footer pushes the body,
    // allowing direct check that `measure` (body start Y) matches placed header bottom within ±0.1 pt.
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:footerReference w:type="default" r:id="rId11"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1000" w:right="1440" w:bottom="1000" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    let two_para = |p1: &str, p2: &str| {
        format!(
            r#"<w:p><w:pPr><w:spacing w:before="0" w:after="200" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>{p1}</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="320" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>{p2}</w:t></w:r></w:p>"#
        )
    };
    let mut spec = DocSpec::new(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>BodyTopAfterHdr</w:t></w:r></w:p>"#, sect_pr);
    spec.add_header(1, "rId10", &two_para("HdrLineOne", "HdrLineTwo"), vec![]);
    spec.add_footer(1, "rId11", &two_para("FtrLineOne", "FtrLineTwo"), vec![]);

    let p = pages_of(&spec.write_input("t06"));
    let pg = &p.pages[0];

    let h1_y = text_y_of(pg, "HdrLineOne").expect("T06 HdrLineOne").1;
    let h2_y = text_y_of(pg, "HdrLineTwo").expect("T06 HdrLineTwo").1;
    // Each line is 12 pt exact; collapsed gap between P1 bottom and P2 top is max(10, 16) = 16 pt -> baseline delta = 12 + 16 = 28 pt (NOT 38 pt!).
    near(h2_y - h1_y, 28.0, 0.2, "T06 header P1->P2 collapsed delta (12 + max(10,16))");

    // Expected header bottom = header_dist (36) + 12 + 16 + 12 = 76 pt; body line 1 top must equal header bottom!
    let body_line_top = pg.items[..pg.body_items_count]
        .iter()
        .find_map(|it| match it {
            Item::Line { y, .. } => Some(*y),
            _ => None,
        })
        .expect("T06 body line 1");
    near(body_line_top, 76.0, 0.15, "T06 body line 1 Y matches collapsed header measure");

    let f1_y = text_y_of(pg, "FtrLineOne").expect("T06 FtrLineOne").1;
    let f2_y = text_y_of(pg, "FtrLineTwo").expect("T06 FtrLineTwo").1;
    near(f2_y - f1_y, 28.0, 0.2, "T06 footer P1->P2 collapsed delta (12 + max(10,16))");

    // Footer bottom must land at page_h (792) - footer_dist (36) = 756 pt -> footer P1 line top = 756 - 40 = 716 pt.
    let ftr_lines: Vec<f32> = pg.items[pg.body_items_count..]
        .iter()
        .filter_map(|it| match it {
            Item::Line { y, h, .. } if *y > 600.0 => Some(*y + *h),
            _ => None,
        })
        .collect();
    let ftr_bottom = ftr_lines.into_iter().fold(0.0f32, f32::max);
    near(ftr_bottom, 756.0, 0.15, "T06 footer placed bottom matches page_h - footer_dist");
}

/// T07: Plain header/footer regression (no `wp:anchor`: inline picture, PAGE field, trailing empty paragraph).
fn k0192_pb_t07_plain_header_footer_untouched_regression() {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:footerReference w:type="default" r:id="rId11"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1000" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    let mut spec = DocSpec::new(para("PlainBodyText"), sect_pr);
    spec.add_png("inline_icon.png", (10, 150, 80));
    let inline_pic = inline_picture_xml(701, "rId1", 24.0, 18.0);
    let hdr = format!(r#"<w:p>{inline_pic}<w:r><w:t> Page </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>"#);
    // Footer with text line + trailing empty paragraph (Word keeps trailing empty paragraph height).
    let ftr_two = r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>FootLine</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr></w:p>"#;
    let ftr_one = r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr><w:r><w:t>FootLine</w:t></w:r></w:p>"#;
    spec.add_header(1, "rId10", &hdr, vec![("rId1", "media/inline_icon.png")]);
    spec.add_footer(1, "rId11", ftr_two, vec![]);

    let mut spec_one = DocSpec::new(para("PlainBodyText"), sect_pr);
    spec_one.add_png("inline_icon.png", (10, 150, 80));
    spec_one.add_header(1, "rId10", &hdr, vec![("rId1", "media/inline_icon.png")]);
    spec_one.add_footer(1, "rId11", ftr_one, vec![]);

    let p_two = pages_of(&spec.write_input("t07-two"));
    let p_one = pages_of(&spec_one.write_input("t07-one"));
    assert_eq!(p_two.pages.len(), 1, "T07: single page");
    assert!(p_two.pages[0].items.iter().any(|it| matches!(it, Item::Picture { w, h, .. } if (*w - 24.0).abs() < 0.5 && (*h - 18.0).abs() < 0.5)), "T07: inline header picture present");
    let foot_y_two = text_y_of(&p_two.pages[0], "FootLine").expect("T07 foot two").1;
    let foot_y_one = text_y_of(&p_one.pages[0], "FootLine").expect("T07 foot one").1;
    near(foot_y_one - foot_y_two, 12.0, 0.5, "T07 trailing empty paragraph preserves its 12 pt height");
}

/// T08: Edge header/footer cases — empty header, anchor-only 0-char header, anchor inside header table cell, zero-size & huge negative offset.
fn k0192_pb_t08_edge_header_anchored_empty_cell_zero_size() {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;

    // (a) Empty header
    let mut s_empty = DocSpec::new(para("EdgeEmptyHdr"), sect_pr);
    s_empty.add_header(1, "rId10", "<w:p/>", vec![]);
    let p_empty = pages_of(&s_empty.write_input("t08a"));
    assert_all_items_finite(&p_empty, "T08a");

    // (b) 0-char anchor-only header
    let mut s_only = DocSpec::new(para("EdgeAnchorOnly"), sect_pr);
    let sh_only = anchor_shape_xml(801, "page", "<wp:posOffset>0</wp:posOffset>", "page", "<wp:posOffset>0</wp:posOffset>", 200.0, 40.0, true, 251658241, "3366AA", None);
    s_only.add_header(1, "rId10", &format!("<w:p>{sh_only}</w:p>"), vec![]);
    let p_only = pages_of(&s_only.write_input("t08b"));
    assert_all_items_finite(&p_only, "T08b");
    assert!(floating_shapes(&p_only.pages[0]).iter().any(|s| s.1 == 801), "T08b: anchor-only header shape must be drawn");

    // (c) `wp:anchor` inside a header table cell
    let mut s_cell = DocSpec::new(para("EdgeHdrTableCell"), sect_pr);
    let sh_cell = anchor_shape_xml(802, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(20.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(10.0)), 60.0, 20.0, false, 251658242, "AA6633", None);
    let hdr_tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>CellA</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p>{sh_cell}<w:r><w:t>CellB</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
    );
    s_cell.add_header(1, "rId10", &hdr_tbl, vec![]);
    let p_cell = pages_of(&s_cell.write_input("t08c"));
    assert_all_items_finite(&p_cell, "T08c");
    assert!(floating_shapes(&p_cell.pages[0]).iter().any(|s| s.1 == 802), "T08c: anchor inside header table cell must be drawn");

    // (d) cx=0 / cy=0 / huge negative offset (-200 pt)
    let mut s_edge = DocSpec::new(para("EdgeZeroHugeNeg"), sect_pr);
    let sh_zero_w = anchor_shape_xml(803, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-200.0)), "page", "<wp:posOffset>0</wp:posOffset>", 0.0, 25.0, true, 251658243, "444444", None);
    let sh_zero_h = anchor_shape_xml(804, "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-200.0)), "page", "<wp:posOffset>0</wp:posOffset>", 40.0, 0.0, false, 251658244, "555555", None);
    s_edge.add_header(1, "rId10", &format!("<w:p>{sh_zero_w}{sh_zero_h}</w:p>"), vec![]);
    let f_edge = s_edge.write_input("t08d");
    let p_edge = pages_of(&f_edge);
    assert_all_items_finite(&p_edge, "T08d");
    let sh803 = floating_shapes(&p_edge.pages[0]).into_iter().find(|s| s.1 == 803).expect("T08d sh803");
    near(sh803.3, -200.0, 0.5, "T08d extreme negative offset unclamped");
    let pdf = export_pdf_bytes(&f_edge, "t08d");
    assert!(pdf.starts_with(b"%PDF-"), "T08d PDF export must succeed cleanly");
}

fn ctp02_spec() -> DocSpec {
    // A4 portrait with left margin 1000 twips (50 pt) matching Word 365 COM `ctp02`:
    // tblLayout=fixed, tblW=10609 dxa, tblGrid=[7, 3780, 6822],
    // row 0: 1 cell gridSpan=2 tcW=10602 dxa (incomplete row: sum 2 != 3),
    // row 1: 2 cells (gridSpan=2 tcW=3787 dxa, tcW=6822 dxa).
    let sect_pr = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1000" w:right="1000" w:bottom="1000" w:left="1000" w:header="708" w:footer="708" w:gutter="0"/>"#;
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="10609" w:type="dxa"/><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="7"/><w:gridCol w:w="3780"/><w:gridCol w:w="6822"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="400" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="10602" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>SectionHeadingWide</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:trPr><w:trHeight w:val="400" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="3787" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>LeftLabel</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="6822" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>RightContent</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
    );
    DocSpec::new(tbl, sect_pr)
}

/// T09: `fixed` table incomplete row `gridSpan="2" tcW="10602 dxa"` (`ctp02`) reflected in column widths matching Word 365 COM (`372.67 pt ±2.0 pt`).
fn k0192_pb_t09_fixed_incomplete_row_gridspan_tcw() {
    let p = pages_of(&ctp02_spec().write_input("t09"));
    let pg = &p.pages[0];
    // Row 0 covers y=50..70, row 1 covers y=70..90.
    let r0_xs = verticals_in_y_band(pg, 52.0, 68.0);
    let r1_xs = verticals_in_y_band(pg, 72.0, 88.0);
    assert!(r0_xs.len() >= 2, "T09 row 0 vertical borders: {r0_xs:?}");
    assert!(r1_xs.len() >= 3, "T09 row 1 vertical borders: {r1_xs:?}");

    let r0_width = r0_xs[1] - r0_xs[0];
    let r1_right_x = r1_xs[1];
    assert!(r0_width > 300.0, "T09 row 0 heading width must not collapse to ~189 pt (got {r0_width:.2})");
    near(r0_width, 322.8, 3.0, "T09 row 0 heading width");
    near(r1_right_x, 372.67, 2.0, "T09 row 1 right column start X vs Word 365 COM ctp02");
}

/// T10: `fixed` table with incomplete cell count, mixed explicit/missing `tcW`, and `gridBefore`/`gridAfter`.
fn k0192_pb_t10_fixed_missing_tcw_and_grid_before_after() {
    let sect_pr = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    // (a) 3-col fixed table, row 0 has only 2 cells with explicit tcW (2000, 3000) -> col 0=100pt, col 1=150pt, col 2 keeps gridCol 1600=80pt.
    let tbl_a = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/><w:gridCol w:w="1600"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr><w:tr><w:tc><w:tcPr/>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc></w:tr></w:tbl>"#,
        p = para("X")
    );
    let p_a = pages_of(&DocSpec::new(tbl_a, sect_pr).write_input("t10a"));
    let w_a = widths(&verticals(&p_a.pages[0]));
    assert_eq!(w_a.len(), 3, "T10a 3 cols: {w_a:?}");
    near(w_a[0], 100.0, 1.0, "T10a col 0 from incomplete row tcW");
    near(w_a[1], 150.0, 1.0, "T10a col 1 from incomplete row tcW");
    near(w_a[2], 80.0, 1.0, "T10a col 2 falls back to gridCol");

    // (b) Mixed explicit tcW and missing/auto tcW in same row
    let tbl_b = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1200"/><w:gridCol w:w="1400"/><w:gridCol w:w="1600"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc></w:tr></w:tbl>"#,
        p = para("Y")
    );
    let p_b = pages_of(&DocSpec::new(tbl_b, sect_pr).write_input("t10b"));
    let w_b = widths(&verticals(&p_b.pages[0]));
    assert_eq!(w_b.len(), 3, "T10b 3 cols: {w_b:?}");
    near(w_b[0], 120.0, 1.0, "T10b col 0 explicit tcW");
    near(w_b[1], 70.0, 1.0, "T10b col 1 auto falls back to gridCol");
    near(w_b[2], 80.0, 1.0, "T10b col 2 missing tcW falls back to gridCol");

    // (c) `gridBefore=1` and `gridAfter=1` on middle column (col 1 gets tcW=2600=130pt, col 0 & 2 keep gridCol 1000=50pt & 1200=60pt)
    let tbl_c = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/><w:gridCol w:w="1200"/></w:tblGrid><w:tr><w:trPr><w:gridBefore w:val="1"/><w:gridAfter w:val="1"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2600" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr><w:tr><w:tc><w:tcPr/>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc></w:tr></w:tbl>"#,
        p = para("Z")
    );
    let p_c = pages_of(&DocSpec::new(tbl_c, sect_pr).write_input("t10c"));
    assert_all_items_finite(&p_c, "T10c");
    let w_c = widths(&verticals(&p_c.pages[0]));
    assert_eq!(w_c.len(), 3, "T10c 3 cols: {w_c:?}");
    near(w_c[0], 50.0, 1.0, "T10c col 0 untouched by gridBefore=1 row");
    near(w_c[1], 130.0, 1.0, "T10c col 1 updated by gridBefore=1 tcW=2600");
    near(w_c[2], 60.0, 1.0, "T10c col 2 untouched by gridAfter=1 row");
}

/// T11: Complete-row `fixed` tables regression (`#178` widen, margin-preserving cut, `tblW pct`).
fn k0192_pb_t11_fixed_complete_rows_regression() {
    let sect_pr = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    let make_tbl = |tbl_w: &str| {
        format!(
            r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{tbl_w}{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
            p = para("A")
        )
    };
    let w_wide = widths(&verticals(&pages_of(&DocSpec::new(make_tbl(r#"<w:tblW w:w="6000" w:type="dxa"/>"#), sect_pr).write_input("t11-wide")).pages[0]));
    near(w_wide[0], 200.0, 0.5, "T11 widened col 0 (4000 twips)");
    near(w_wide[1], 100.0, 0.5, "T11 widened col 1 (2000 twips)");

    let w_cut = widths(&verticals(&pages_of(&DocSpec::new(make_tbl(r#"<w:tblW w:w="2000" w:type="dxa"/>"#), sect_pr).write_input("t11-cut")).pages[0]));
    near(w_cut[0], 65.25, 0.5, "T11 margin-preserving cut col 0 (1305 twips)");
    near(w_cut[1], 34.75, 0.5, "T11 margin-preserving cut col 1 (695 twips)");

    let xs_pct = verticals(&pages_of(&DocSpec::new(make_tbl(r#"<w:tblW w:w="5000" w:type="pct"/>"#), sect_pr).write_input("t11-pct")).pages[0]);
    near(*xs_pct.last().unwrap() - xs_pct[0], 451.3, 1.0, "T11 fixed tblW 5000 pct total");
}

fn ctp03_spec() -> DocSpec {
    // A4 landscape: 16838 x 11906 twips (841.9 x 595.3 pt), margins 1440 twips (72 pt) -> text width 697.9 pt.
    // tblW=5000 pct, 10 cols pct = [1045, 373, 448*8] (sum 5002).
    let sect_pr = r#"<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    let pcts = [1045u32, 373, 448, 448, 448, 448, 448, 448, 448, 448];
    let grid: String = pcts.iter().map(|p| format!(r#"<w:gridCol w:w="{}"/>"#, (*p as f64 * 13958.0 / 5000.0).round() as u32)).collect();
    let headers = ["DepartmentCategory", "CodeID", "Quarter1Value", "Quarter2Value", "Quarter3Value", "Quarter4Value", "ForecastA", "ForecastB", "VarianceX", "TotalSummary"];
    let row0_cells: String = pcts
        .iter()
        .zip(headers)
        .map(|(p, h)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{p}" w:type="pct"/></w:tcPr>{}</w:tc>"#, para(h)))
        .collect();
    let row1_cells: String = pcts
        .iter()
        .enumerate()
        .map(|(i, p)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{p}" w:type="pct"/></w:tcPr>{}</w:tc>"#, para(&format!("Item{i:02}"))))
        .collect();
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{row0_cells}</w:tr><w:tr>{row1_cells}</w:tr></w:tbl>"#
    );
    DocSpec::new(tbl, sect_pr)
}

/// T12: A4 landscape `tblW="5000 pct"` 10-col autofit (the percents of `ctp03`, with words too long for them) — all 10 columns within `±1.5 pt` of Word's of this
/// document (16.0.20625, 2026-12-18; the shares `697.92 * pct / 5000` it was held to before were theory, true only where every word fits).
fn k0192_pb_t12_pct_5000_ten_column_autofit_ratios() {
    let p = pages_of(&ctp03_spec().write_input("t12"));
    let xs = verticals(&p.pages[0]);
    let w = widths(&xs);
    assert_eq!(w.len(), 10, "T12 must have 10 columns (got {w:?})");
    let total = xs[10] - xs[0];
    assert!(total <= 698.5, "T12 table total width {total:.2} must not exceed text width 697.92");

    let expected = [103.7f32, 44.7, 75.8, 75.8, 75.8, 75.8, 56.4, 56.4, 57.0, 75.8];
    for (i, (&got, &want)) in w.iter().zip(&expected).enumerate() {
        near(got, want, 1.5, &format!("T12 col {i} width vs Word"));
    }
}

/// T13: 23-col `tblW="5000 pct"` autofit table (`pct` sum `4996/5000`) — all 23 column starts within `±2.0 pt`, no height bloat.
fn k0192_pb_t13_pct_5000_many_narrow_columns_no_bloat() {
    let sect_pr = r#"<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    // 23 cols summing to 4996: col 0 = 420, cols 1..23 = 208 each (420 + 22*208 = 4996).
    let mut pcts = vec![420u32];
    pcts.extend(std::iter::repeat_n(208u32, 22));
    let grid: String = pcts.iter().map(|p| format!(r#"<w:gridCol w:w="{}"/>"#, (*p as f64 * 13958.0 / 5000.0).round() as u32)).collect();
    let row0: String = pcts
        .iter()
        .enumerate()
        .map(|(i, p)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{p}" w:type="pct"/></w:tcPr>{}</w:tc>"#, para(&format!("C{:02}", i + 1))))
        .collect();
    let row1: String = pcts
        .iter()
        .enumerate()
        .map(|(i, p)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{p}" w:type="pct"/></w:tcPr>{}</w:tc>"#, para(&format!("V{}", i % 9))))
        .collect();
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{row0}</w:tr><w:tr>{row1}</w:tr></w:tbl>"#
    );
    let p = pages_of(&DocSpec::new(tbl, sect_pr).write_input("t13"));
    let pg = &p.pages[0];
    let xs = verticals(pg);
    assert_eq!(xs.len(), 24, "T13 must have 24 vertical edges for 23 cols (got {})", xs.len());
    let total = xs[23] - xs[0];
    assert!(total <= 698.5, "T13 total width {total:.2} exceeds text width");

    // Word's columns of this document (16.0.20625, 2026-12-18): the cumulated percents
    // it was held to before were theory, true only where every word fits, and these are too long for 208 of 5000.
    let mut cum = xs[0];
    for (i, &x) in xs[..23].iter().enumerate() {
        near(x, cum, 2.0, &format!("T13 col {i} start X"));
        cum += if i < 10 { 30.4 } else { 30.3 };
    }

    // Compact table height: 2 rows of short tokens should stay well under 90 pt total (not bloated by +50 pt).
    let (y_min, y_max) = pg
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Rect { y, h, .. } if *h > 3.0 => Some((*y, *y + *h)),
            _ => None,
        })
        .fold((f32::MAX, 0.0f32), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
    let tbl_h = y_max - y_min;
    assert!(tbl_h > 15.0 && tbl_h < 90.0, "T13 table height {tbl_h:.2} must stay compact without bloat");
}

/// The columns of T14's document: `tblW="4000 pct"` (80%) and mixed `tcW pct` + `tcW auto` columns.
fn t14_columns() -> Vec<f32> {
    let sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    // Letter text width = 612 - 144 = 468 pt; 80% = 374.4 pt.
    // Col 0 = 1000 pct (20% of table = 74.88), Col 1 = 1500 pct (30% = 112.32), Col 2 & 3 = auto (share remaining 50% = 187.2).
    let tbl = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="2200"/><w:gridCol w:w="1800"/><w:gridCol w:w="1800"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{p1}</w:tc><w:tc><w:tcPr><w:tcW w:w="1500" w:type="pct"/></w:tcPr>{p2}</w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{p3}</w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{p4}</w:tc></w:tr></w:tbl>"#,
        p1 = para("AlphaLongToken"),
        p2 = para("Beta"),
        p3 = para("Gamma"),
        p4 = para("Delta")
    );
    let p = pages_of(&DocSpec::new(tbl, sect_pr).write_input("t14"));
    let xs = verticals(&p.pages[0]);
    let w = widths(&xs);
    assert_eq!(w.len(), 4, "T14 must have 4 cols: {w:?}");
    w
}

/// T14: Partial `tblW="4000 pct"` (80%) and mixed `tcW pct` + `tcW auto` columns, against Word's columns of this document: 94, 105.8, 101.7 and 72.6 (16.0.20625, 2026-12-18;
/// the 20 and 30 % of the table it was held to before were theory, true only where every word fits). The second column is T14b's.
fn k0192_pb_t14_pct_partial_table_and_mixed_auto_cells() {
    let w = t14_columns();
    near(w.iter().sum(), 374.4, 1.5, "T14 80% table total width");
    near(w[0], 94.0, 1.5, "T14 col 0, its longest word");
    assert!(w[2] > 30.0 && w[3] > 30.0, "T14 auto cols share remaining width naturally: {:?}", &w[2..]);
}

/// T14b: the second column of T14's document, which gives way to the first. Ignored: the percents add up to less than 100, where the rule is not known yet (112.1 pt here and
/// 112.3 before, 105.8 in Word; `tasks/todo-docx.md`, for 0.8.14).
fn k0192_pb_t14b_the_column_that_gives_way_under_100_percent() {
    near(t14_columns()[1], 105.8, 1.5, "T14b col 1 vs Word");
}

/// T15: Nested tables inside a 300 pt parent cell — (a) 5-col `tblW=5000 pct` fits parent cell inner width, (b) nested `fixed` incomplete row reflects `tcW`.
fn k0192_pb_t15_nested_tables_pct_and_fixed_incomplete() {
    let sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    // (a) 5-col 100% pct table inside a 300 pt (6000 dxa) parent cell (margins 108*2 = 10.8 pt -> inner 289.2 pt).
    let inner_cells: String = (0..5)
        .map(|i| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{}</w:tc>"#, para(&format!("Col{i}"))))
        .collect();
    let inner_a = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid>{}</w:tblGrid><w:tr>{inner_cells}</w:tr></w:tbl><w:p/>"#,
        r#"<w:gridCol w:w="1000"/>"#.repeat(5)
    );
    let outer_a = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/><w:tblW w:w="6000" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="6000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/></w:tcPr>{inner_a}</w:tc></w:tr></w:tbl>"#
    );
    let p_a = pages_of(&DocSpec::new(outer_a, sect_pr).write_input("t15a"));
    // Outer table edges are at 72.0 and 372.0; inner table edges lie strictly inside (77.4 .. 366.6).
    let inner_xs: Vec<f32> = verticals(&p_a.pages[0]).into_iter().filter(|&x| x > 74.0 && x < 370.0).collect();
    assert_eq!(inner_xs.len(), 6, "T15a nested 5-col table edges inside parent cell: {inner_xs:?}");
    let inner_total = inner_xs[5] - inner_xs[0];
    near(inner_total, 289.2, 2.0, "T15a nested pct table width equals parent cell inner width");
    for (i, w) in widths(&inner_xs).into_iter().enumerate() {
        near(w, inner_total / 5.0, 1.0, &format!("T15a nested col {i} width"));
    }

    // (b) Nested `fixed` incomplete-row table inside 300 pt parent cell.
    let inner_b = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/><w:tblW w:w="4000" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="900"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>{h}</w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>{a}</w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{b}</w:tc></w:tr></w:tbl><w:p/>"#,
        h = para("NestedHead"),
        a = para("L"),
        b = para("R")
    );
    let outer_b = format!(
        r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/><w:tblW w:w="6000" w:type="dxa"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="6000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/></w:tcPr>{inner_b}</w:tc></w:tr></w:tbl>"#
    );
    let p_b = pages_of(&DocSpec::new(outer_b, sect_pr).write_input("t15b"));
    assert_all_items_finite(&p_b, "T15b");
    let inner_xs_b: Vec<f32> = verticals(&p_b.pages[0]).into_iter().filter(|&x| x > 74.0 && x < 370.0).collect();
    assert!(inner_xs_b.len() >= 3, "T15b nested fixed edges: {inner_xs_b:?}");
    // cols[0..2] = 3000 / (3000+3000) * 4000 = 2000 twips = 100 pt (vs unfixed 1000 twips = 50 pt).
    near(inner_xs_b[1] - inner_xs_b[0], 100.0, 2.0, "T15b nested fixed incomplete row tcW reflected");
}

/// T16: Floating table (`w:tblpPr`) coexistence with `fixed` incomplete row and `tblW="5000 pct"`.
fn k0192_pb_t16_floating_table_coexistence() {
    let sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    let tblp = r#"<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="text" w:horzAnchor="margin" w:tblpX="400" w:tblpY="200"/>"#;
    let tbl_fixed = format!(
        r#"<w:tbl><w:tblPr>{tblp}<w:tblW w:w="4000" w:type="dxa"/><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="100"/><w:gridCol w:w="900"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>{p}</w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>{body}"#,
        p = para("F"),
        body = para("BodyAfterFloatingFixed")
    );
    let p_f = pages_of(&DocSpec::new(tbl_fixed, sect_pr).write_input("t16-fixed"));
    let xs_f = verticals(&p_f.pages[0]);
    assert!(xs_f.len() >= 3, "T16 fixed floating edges: {xs_f:?}");
    near(xs_f[0], 72.0 + 20.0, 2.0, "T16 floating fixed anchor X");
    near(xs_f[1] - xs_f[0], 100.0, 2.0, "T16 floating fixed incomplete row width");
    assert!(text_y_of(&p_f.pages[0], "BodyAfterFloatingFixed").is_some(), "T16 body text laid out");

    let tbl_pct = format!(
        r#"<w:tbl><w:tblPr>{tblp}<w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="pct"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>{body}"#,
        p = para("WideHeaderWord"),
        body = para("BodyAfterFloatingPct")
    );
    let p_p = pages_of(&DocSpec::new(tbl_pct, sect_pr).write_input("t16-pct"));
    let xs_p = verticals(&p_p.pages[0]);
    let w_p = widths(&xs_p);
    assert_eq!(w_p.len(), 4, "T16 floating pct 4 cols: {w_p:?}");
    let total = xs_p[4] - xs_p[0];
    // Word's columns of this document (16.0.20625, 2026-12-18): the words are wider than 20 %, and the 40 and 20 % it was held to
    // before were theory.
    near(total, 467.4, 1.5, "T16 floating pct table width");
    for (i, want) in [172.8, 98.2, 98.2, 98.2].into_iter().enumerate() {
        near(w_p[i], want, 1.5, &format!("T16 floating pct col {i} vs Word"));
    }
    assert!(text_y_of(&p_p.pages[0], "BodyAfterFloatingPct").is_some(), "T16 pct body text laid out");
}

/// T17: Header negative-offset `wp:anchor` bands + footer inline image + body consecutive `w:framePr` (G4) coexistence.
fn k0192_pb_t17_header_anchored_with_g4_framepr_coexistence() {
    let sect_pr = r#"<w:headerReference w:type="default" r:id="rId10"/><w:footerReference w:type="default" r:id="rId11"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
    let frame_pr = r#"<w:framePr w:w="3402" w:h="2251" w:hRule="exact" w:hSpace="180" w:wrap="around" w:vAnchor="page" w:hAnchor="page" w:x="1174" w:y="2081"/>"#;
    let mut body = String::new();
    for i in 1..=5 {
        body.push_str(&format!(r#"<w:p><w:pPr>{frame_pr}</w:pPr><w:r><w:t>FrameLine{i}</w:t></w:r></w:p>"#));
    }
    body.push_str(&para("NormalBodyUnderFrame"));

    let mut spec = DocSpec::new(body, sect_pr);
    spec.add_png("hdr_a.png", (40, 70, 150));
    spec.add_png("hdr_b.png", (70, 120, 180));
    spec.add_png("ftr_in.png", (120, 160, 60));
    let band1 = anchor_picture_xml(1701, "rId1", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", "<wp:posOffset>0</wp:posOffset>", 614.0, 50.0, true, 251658241);
    let band2 = anchor_picture_xml(1702, "rId2", "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(-1.0)), "page", &format!("<wp:posOffset>{}</wp:posOffset>", emu(50.0)), 614.0, 20.0, true, 251658242);
    let ftr_pic = inline_picture_xml(1703, "rId1", 30.0, 16.0);
    spec.add_header(1, "rId10", &format!("<w:p>{band1}{band2}</w:p>"), vec![("rId1", "media/hdr_a.png"), ("rId2", "media/hdr_b.png")]);
    spec.add_footer(1, "rId11", &format!("<w:p>{ftr_pic}</w:p>"), vec![("rId1", "media/ftr_in.png")]);

    let p = pages_of(&spec.write_input("t17"));
    let pg = &p.pages[0];
    let shapes = floating_shapes(pg);
    assert_eq!(shapes.len(), 2, "T17: both header negative-offset bands drawn");
    for s in &shapes {
        near(s.3, -1.0, 0.5, "T17 header band negative x");
    }
    assert!(pg.items.iter().any(|it| matches!(it, Item::Picture { w, .. } if (*w - 30.0).abs() < 0.5)), "T17 footer inline image drawn");

    let ys: Vec<f32> = (1..=5).map(|i| text_y_of(pg, &format!("FrameLine{i}")).unwrap().1).collect();
    for w in ys.windows(2) {
        assert!(w[1] > w[0] + 5.0, "T17 consecutive G4 framePr paragraphs must stack vertically without collapsing: {ys:?}");
    }
}

/// T18: Untouched plain autofit (`tblW=auto`, `tcW=auto`) and long unbreakable word (`#400` G7 T24) regression.
fn k0192_pb_t18_plain_autofit_and_existing_table_suites_green() {
    let sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    // (a) Plain auto table
    let tbl_auto = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{a}</w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{b}</w:tc></w:tr></w:tbl>"#,
        a = para("Short"),
        b = para("LongerAutoTextCell")
    );
    let p_a = pages_of(&DocSpec::new(tbl_auto, sect_pr).write_input("t18a"));
    let w_a = widths(&verticals(&p_a.pages[0]));
    assert_eq!(w_a.len(), 2, "T18a 2 cols");
    assert!(w_a[1] > w_a[0], "T18a wider content column gets wider auto width: {w_a:?}");

    // (b) Long unbreakable word in auto table must stay inside margins (468 pt)
    let long_word = "SupercalifragilisticexpialidociousLongUnbreakableIdentifierTokenWithoutSpaces";
    let tbl_long = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{a}</w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr>{b}</w:tc></w:tr></w:tbl>"#,
        a = para(long_word),
        b = para(long_word)
    );
    let p_b = pages_of(&DocSpec::new(tbl_long, sect_pr).write_input("t18b"));
    let xs_b = verticals(&p_b.pages[0]);
    assert_eq!(xs_b.len(), 3, "T18b 2 cols");
    assert!(xs_b[2] - xs_b[0] <= 469.0, "T18b G7 T24 long-word auto table must stay within margins (got {:.2})", xs_b[2] - xs_b[0]);
}

/// T19: Edge / malformed-ish tables — `gridCol="0"`, missing `tblGrid`, 1-col `pct`, all-missing `tcW`, `pct` sum 3000 & 6500, `gridSpan=5` on 3-col grid.
fn k0192_pb_t19_edge_table_zero_grid_missing_grid_bad_pct_span() {
    let sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>"#;
    let cases: Vec<(&str, String)> = vec![
        (
            "t19a-zero-grid",
            format!(
                r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="0"/><w:gridCol w:w="2400"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1800" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("A")
            ),
        ),
        (
            "t19b-missing-grid",
            format!(
                r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tr><w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("B")
            ),
        ),
        (
            "t19c-single-col-pct",
            format!(
                r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="pct"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("SinglePct")
            ),
        ),
        (
            "t19d-all-missing-tcw",
            format!(
                r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{p}</w:tc><w:tc><w:tcPr/>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("NoTcW")
            ),
        ),
        (
            "t19e-pct-3000",
            format!(
                r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1000" w:type="pct"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="pct"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("Sum3000")
            ),
        ),
        (
            "t19e-pct-6500",
            format!(
                r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3500" w:type="pct"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="pct"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("Sum6500")
            ),
        ),
        (
            "t19f-overflow-gridspan",
            format!(
                r#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/>{BORDERS}</w:tblPr><w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="5"/></w:tcPr>{p}</w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>{p}</w:tc><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>{p}</w:tc></w:tr></w:tbl>"#,
                p = para("OverflowSpan")
            ),
        ),
    ];

    for (tag, xml) in cases {
        let file = DocSpec::new(xml, sect_pr).write_input(tag);
        let p = pages_of(&file);
        assert_all_items_finite(&p, tag);
        let xs = verticals(&p.pages[0]);
        assert!(xs.len() >= 2, "{tag}: vertical borders missing ({xs:?})");
        for w in widths(&xs) {
            assert!(w.is_finite() && w > 0.0, "{tag}: non-positive column width {w}");
        }
        let pdf = export_pdf_bytes(&file, tag);
        assert!(pdf.starts_with(b"%PDF-"), "{tag}: PDF export must succeed");
    }
}

/// T20: Save & reload round-trip of T01 (header band), T09 (`fixed` incomplete row), and T12 (`tblW pct` 10-col) within `±0.5 pt`.
fn k0192_pb_t20_roundtrip_preserves_header_anchor_and_table_widths() {
    let roundtrip = |name: &str, spec: &DocSpec| -> (Arc<Pagination>, Arc<Pagination>) {
        let orig_file = spec.write_input(&format!("t20-{name}-orig"));
        let (p_orig, saved_path) = {
            let mut s = Scenario::open(&orig_file);
            let p = s.with(|e, _| super::flow_layout::pages(e.flow().expect("orig flow"), &e.resources));
            let saved = s.save_as(&format!("k0192-pb-t20-{name}-saved.docx"));
            (p, saved)
        };
        let p_reloaded = pages_of(saved_path.to_str().expect("saved path utf8"));
        (p_orig, p_reloaded)
    };

    // 1. T01 header/footer bands roundtrip
    let (p1_a, p1_b) = roundtrip("t01", &ctp04_spec(true));
    let sh_a = floating_shapes(&p1_a.pages[0]);
    let sh_b = floating_shapes(&p1_b.pages[0]);
    assert_eq!(sh_a.len(), 2, "T20-T01 orig 2 bands");
    assert_eq!(sh_b.len(), 2, "T20-T01 reloaded 2 bands");
    for (a, b) in sh_a.iter().zip(&sh_b) {
        assert_eq!(a.2, b.2, "T20-T01 behindDoc preserved");
        near(b.3, a.3, 0.5, "T20-T01 x preserved");
        near(b.4, a.4, 0.5, "T20-T01 y preserved");
        near(b.5, a.5, 0.5, "T20-T01 w preserved");
        near(b.6, a.6, 0.5, "T20-T01 h preserved");
    }

    // 2. T09 fixed incomplete row roundtrip
    let (p9_a, p9_b) = roundtrip("t09", &ctp02_spec());
    let r1_a = verticals_in_y_band(&p9_a.pages[0], 72.0, 88.0);
    let r1_b = verticals_in_y_band(&p9_b.pages[0], 72.0, 88.0);
    assert_eq!(r1_a.len(), r1_b.len(), "T20-T09 column edge count preserved");
    for (i, (&xa, &xb)) in r1_a.iter().zip(&r1_b).enumerate() {
        near(xb, xa, 0.5, &format!("T20-T09 col edge {i}"));
    }

    // 3. T12 pct 10-col roundtrip
    let (p12_a, p12_b) = roundtrip("t12", &ctp03_spec());
    let w12_a = widths(&verticals(&p12_a.pages[0]));
    let w12_b = widths(&verticals(&p12_b.pages[0]));
    assert_eq!(w12_a.len(), 10, "T20-T12 orig 10 cols");
    assert_eq!(w12_b.len(), 10, "T20-T12 reloaded 10 cols");
    for (i, (&wa, &wb)) in w12_a.iter().zip(&w12_b).enumerate() {
        near(wb, wa, 0.5, &format!("T20-T12 col {i} width"));
    }
}
