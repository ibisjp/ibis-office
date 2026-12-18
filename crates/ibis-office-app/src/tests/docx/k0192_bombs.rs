// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 end-to-end DOCX layout, render-fallback, and PDF export tests (T10, T11, T12, T14, T15, T16d, T17).
//! All fixtures are minimal original synthetic OOXML/PNG/GIF bytes built in memory.

use crate::export::{Format, Options, export};
use ibis_doc_model::{EmuSize, MediaFormat, Presentation};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, PdfContainer, interpret};
use std::time::{Duration, Instant};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

fn read_pdf_pages(pdf: &[u8]) -> Vec<(f32, f32, String)> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let mut pages = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        let text: String = scene.text_index.chars.iter().map(|c: &CharBox| c.ch).collect();
        pages.push((scene.info.media_box.width(), scene.info.media_box.height(), text));
        Ok(())
    })
    .expect("visit PDF scenes");
    pages
}

fn export_docx_to_pdf(docx: &[u8], name: &str) -> Vec<(f32, f32, String)> {
    let presentation = ibis_formats::read(docx).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_{name}"));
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
    let pdf = std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF");
    read_pdf_pages(&pdf)
}

fn docx_with_body(body_inner: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body>{body_inner}</w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

/// Minimal valid PNG header declaring `width x height` (IHDR + empty IDAT + IEND).
/// `image_limit::bytes_within` inspects IHDR and rejects > 16384 without decoding.
fn synthetic_png_header(width: u32, height: u32) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let c = crc32(&out[start..]);
        out.extend_from_slice(&c.to_be_bytes());
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[1, 0, 0, 0, 0]); // 1-bit grayscale
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &[0x78, 0x01, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x01]);
    push_chunk(&mut out, b"IEND", &[]);
    out
}

/// Minimal GIF89a header declaring `width x height` in Logical Screen Descriptor + 2-color GCT + 1 image descriptor.
fn synthetic_gif_header(width: u16, height: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&[0x80, 0x00, 0x00]); // GCT flag=1, 2 colors (6 bytes)
    out.extend_from_slice(&[0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF]);
    out.push(0x2C); // Image Separator
    out.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // left=0, top=0
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&[0x00, 0x02, 0x00, 0x3B]); // packed=0, LZW min=2, empty sub-block, trailer
    out
}

#[test]
fn t10_many_sections_linear_layout_and_header_inherit() {
    let section_count = 500usize;
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let hdr_rid = pkg.add_relationship("word/document.xml", REL_HEADER, "header1.xml", false).expect("add header rel");
    let hdr_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}"><w:p><w:r><w:t>SharedBanner500</w:t></w:r></w:p></w:hdr>"#
    );
    pkg.set_bytes("word/header1.xml", hdr_xml.into_bytes());

    let mut body = String::with_capacity(section_count * 120);
    // Section 1 defines the default header; sections 2..=500 inherit it.
    body.push_str(&format!(
        r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="{hdr_rid}"/><w:type w:val="nextPage"/></w:sectPr></w:pPr><w:r><w:t>Sec1</w:t></w:r></w:p>"#
    ));
    for i in 2..section_count {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/></w:sectPr></w:pPr><w:r><w:t>Sec{i}</w:t></w:r></w:p>"#
        ));
    }
    body.push_str(&format!(r#"<w:p><w:r><w:t>Sec{section_count}</w:t></w:r></w:p><w:sectPr/>"#));
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body>{body}</w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    let docx = pkg.save(SaveOptions::default()).expect("save docx");

    // Verify O(S) all_section_setups_and_parts matches legacy resolved_part and completes linearly.
    let t0 = Instant::now();
    let pres = ibis_formats::read(&docx).expect("read 500-section docx");
    let flow = pres.flow.as_ref().expect("flow");
    let (setups, parts) = ibis_doc_model::flow_command::all_section_setups_and_parts(flow);
    assert_eq!(setups.len(), section_count);
    assert_eq!(parts.len(), section_count);
    for (idx, p) in parts.iter().enumerate() {
        assert!(!p[0].is_empty(), "section {} must inherit header from section 1", idx + 1);
    }

    let pages = export_docx_to_pdf(&docx, "t10_500_sections");
    let elapsed = t0.elapsed();
    assert!(pages.len() >= section_count, "expected >= {section_count} pages, got {}", pages.len());
    assert!(elapsed < Duration::from_secs(15), "500-section layout + PDF export too slow: {elapsed:?}");
    for idx in [0, section_count / 2, section_count - 1] {
        let compact: String = pages[idx].2.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("SharedBanner500"), "page {} missing inherited header: {compact}", idx + 1);
    }
}

#[test]
fn t11_oversized_png_skipped_and_text_exported() {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let huge_png = synthetic_png_header(32_768, 32_768);
    assert!(!ibis_formats::image_limit::bytes_within(&huge_png));
    pkg.set_bytes("word/media/image1.png", huge_png);
    let img_rid = pkg.add_relationship("word/document.xml", REL_IMAGE, "media/image1.png", false).expect("add image rel");

    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">
<w:body>
  <w:p><w:r><w:t>Harbor signal alpha.</w:t></w:r></w:p>
  <w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Big"/><a:graphic><a:graphicData uri="{PIC_NS}"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Big"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{img_rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
  <w:sectPr/>
</w:body>
</w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    let docx = pkg.save(SaveOptions::default()).expect("save docx");

    let t0 = Instant::now();
    let pages = export_docx_to_pdf(&docx, "t11_oversized_png");
    assert!(t0.elapsed() < Duration::from_secs(5), "T11 export took too long: {:?}", t0.elapsed());
    assert!(!pages.is_empty());
    let all_text: String = pages.iter().map(|(_, _, t)| t.as_str()).collect::<Vec<_>>().join(" ");
    let compact: String = all_text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("Harborsignalalpha."), "sentinel text missing from PDF: {all_text:?}");
}

#[test]
fn t12_all_render_fallback_paths_respect_image_limit() {
    let huge_png = synthetic_png_header(32_768, 32_768);
    let huge_gif = synthetic_gif_header(32_768, 32_768);
    assert!(!ibis_formats::image_limit::bytes_within(&huge_png));
    assert!(!ibis_formats::image_limit::bytes_within(&huge_gif));

    let mut pres = Presentation::empty(EmuSize::new(914_400 * 8, 914_400 * 11));
    let png_id = pres.add_media(MediaFormat::Png, huge_png.clone());
    let gif_id = pres.add_media(MediaFormat::Gif, huge_gif);

    let (_platform, mut cx) = crate::export::headless_app_with_renderer(false);
    cx.update(|app| {
        let mut res = ibis_office_render::shape_view::Resources::new(&pres, app);
        res.preload.wait_all();

        // (a) Standard picture lookup + SVG/raw fallback + source lookup must refuse oversized PNG.
        assert!(res.picture(png_id).is_none(), "oversized PNG must not fall back to ImageSource::Image");
        assert!(res.source(png_id).is_none(), "oversized PNG must not leak via Resources::source");
        // Also verify direct insertion after open (`add_picture`) never leaks via `source()`.
        let added_id = ibis_doc_model::MediaId(99);
        res.add_picture(added_id, MediaFormat::Png, &huge_png);
        assert!(res.source(added_id).is_none(), "oversized PNG inserted via add_picture must not leak via Resources::source");
        // picture-source-ok: synthetic test fixture verifying svg_picture_shown refuses oversized images
        let raw_arc = std::sync::Arc::new(gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, huge_png.clone()));
        assert!(
            matches!(res.svg_picture_shown(raw_arc, None), gpui_kit::ImageSource::Render(_)),
            "svg_picture_shown must return empty RenderImage, never ImageSource::Image, for oversized PNG"
        );

        // (b) Oversized PNG tile-fill path: `res.picture(png_id)` returns None and bytes_within is false before load_from_memory.
        assert!(res.picture_at_size(png_id, 200.0, 200.0).is_none());

        // (c) Oversized GIF both static and animated must return None without decoding.
        assert!(res.picture(gif_id).is_none(), "oversized static GIF must be rejected");
        res.animate_pictures.set(true);
        assert!(res.picture(gif_id).is_none(), "oversized animated GIF must be rejected");
    });
}

#[test]
fn t14_extreme_i32_page_size_and_margins_normalized() {
    let docx = docx_with_body(
        r#"<w:p><w:r><w:t>Beacon north 04.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="2147483647" w:h="2147483647"/><w:pgMar w:top="-2147483648" w:right="0" w:bottom="-2147483648" w:left="0"/></w:sectPr>"#,
    );
    let pages = export_docx_to_pdf(&docx, "t14_s4_extreme");
    assert!(!pages.is_empty());
    let (w, h, ref text) = pages[0];
    assert!(w > 10.0 && w <= 1600.0 && h > 10.0 && h <= 1600.0, "normalized page size out of bounds: {w}x{h} pt");
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("Beaconnorth04."), "S4 body text missing: {text:?}");
}

#[test]
fn t15_zero_page_size_normalized() {
    let docx = docx_with_body(
        r#"<w:p><w:r><w:t>Beacon south 05.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="0" w:h="0"/><w:pgMar w:top="0" w:right="0" w:bottom="0" w:left="0"/></w:sectPr>"#,
    );
    let pages = export_docx_to_pdf(&docx, "t15_s5_zero");
    assert!(!pages.is_empty());
    let (w, h, ref text) = pages[0];
    assert!(w > 10.0 && w <= 1600.0 && h > 10.0 && h <= 1600.0, "normalized zero page size out of bounds: {w}x{h} pt");
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("Beaconsouth05."), "S5 body text missing: {text:?}");

    // T16(d) PDF verification: overlapping left+right margins fall back so body text renders.
    let docx_overlap = docx_with_body(
        r#"<w:p><w:r><w:t>Margin fallback ok.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="8000" w:bottom="1440" w:left="8000"/></w:sectPr>"#,
    );
    let pages_overlap = export_docx_to_pdf(&docx_overlap, "t16d_overlap_margins");
    let compact_ov: String = pages_overlap[0].2.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact_ov.contains("Marginfallbackok."), "T16d body text missing: {:?}", pages_overlap[0].2);
}

#[test]
fn t17_minimal_package_without_styles_or_margins() {
    for (tag, sentinel, expected) in [
        ("c0", "Signal alpha.", "Signalalpha."),
        ("c1", "Signal beta.", "Signalbeta."),
    ] {
        let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
        let mut pkg = Package::open(blank).expect("open blank docx");
        pkg.remove("word/styles.xml");
        let doc_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body><w:p><w:r><w:t>{sentinel}</w:t></w:r></w:p></w:body></w:document>"#
        );
        pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
        let docx = pkg.save(SaveOptions::default()).expect("save minimal docx");
        let pages = export_docx_to_pdf(&docx, &format!("t17_{tag}"));
        assert_eq!(pages.len(), 1, "{tag}: expected 1 page");
        let compact: String = pages[0].2.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains(expected), "{tag}: sentinel missing: {:?}", pages[0].2);
    }
}
