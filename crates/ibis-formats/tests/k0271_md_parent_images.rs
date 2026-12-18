// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0271 integration tests (T01..T23): local Markdown parent-directory relative images (`../asset/...`)
//! with extension + magic-byte / safe-SVG double validation and defense-in-depth security checks.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ibis_doc_model::{Block, FlowDocument, FlowRunKind, Media, MediaFormat};
use ibis_formats::eml;
use ibis_formats::markdown::{
    open_markdown_file_for_locale, open_markdown_with_base_dir, open_markdown_with_base_dir_for_locale,
};
use ibis_formats::marp;
use ibis_formats::marp::handout::{HandoutOptions, export_handout_docx};

static SEQ: AtomicUsize = AtomicUsize::new(0);

/// Isolated temporary workspace inside `target/test-out/` (cleaned automatically on Drop).
struct WorkDir(PathBuf);

impl WorkDir {
    fn new(tag: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-out")
            .join(format!("k0271_{}_{}_{}", std::process::id(), id, tag));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create WorkDir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_raster(w: u32, h: u32, fmt: image::ImageFormat) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([0x24, 0x68, 0xAC, 0xFF]));
    let mut out = Vec::new();
    match fmt {
        image::ImageFormat::Jpeg => {
            image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .write_to(&mut Cursor::new(&mut out), fmt)
                .expect("encode jpeg");
        }
        _ => {
            img.write_to(&mut Cursor::new(&mut out), fmt).expect("encode raster");
        }
    }
    out
}

fn make_png(w: u32, h: u32) -> Vec<u8> {
    make_raster(w, h, image::ImageFormat::Png)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut c = (data.len() as u32).to_be_bytes().to_vec();
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    c.extend_from_slice(&body);
    c.extend_from_slice(&crc32(&body).to_be_bytes());
    c
}

/// Minimal PNG header (valid CRC32 IHDR + empty IDAT) declaring arbitrary dimensions without pixel memory.
fn make_png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    b.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    b.extend_from_slice(&png_chunk(b"IDAT", &[]));
    b
}

fn make_svg(w: u32, h: u32) -> Vec<u8> {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#0078d4"/></svg>"##
    )
    .into_bytes()
}

fn make_emf() -> Vec<u8> {
    let mut b = vec![0u8; 88];
    b[0..4].copy_from_slice(&1u32.to_le_bytes()); // EMR_HEADER
    b[4..8].copy_from_slice(&88u32.to_le_bytes()); // nSize
    b[40..44].copy_from_slice(b" EMF"); // dSignature
    b
}

fn make_placeable_wmf() -> Vec<u8> {
    let mut b = vec![0u8; 40];
    b[0..4].copy_from_slice(b"\xD7\xCD\xC6\x9A");
    b[22..26].copy_from_slice(b"\x01\x00\x09\x00");
    b
}

fn make_standard_wmf() -> Vec<u8> {
    let mut b = vec![0u8; 24];
    b[0..4].copy_from_slice(b"\x01\x00\x09\x00");
    b
}

fn collect_blocks_pictures(
    blocks: &[Block],
    media: &[Media],
    out: &mut Vec<(MediaFormat, ibis_doc_model::EmuSize, String)>,
) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let FlowRunKind::Picture { media: id, size, look } = &r.kind {
                        let fmt = media
                            .iter()
                            .find(|m| m.id == *id)
                            .map(|m| m.format)
                            .expect("media id must exist");
                        out.push((fmt, *size, look.alt_text.description.clone()));
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_blocks_pictures(&cell.blocks, media, out);
                    }
                }
            }
        }
    }
}

fn collect_pictures(doc: &FlowDocument, media: &[Media]) -> Vec<(MediaFormat, ibis_doc_model::EmuSize, String)> {
    let mut out = Vec::new();
    collect_blocks_pictures(&doc.body, media, &mut out);
    out
}

fn collect_blocks_text(blocks: &[Block], out: &mut String) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if r.format.hidden == Some(true) || r.style.hidden {
                        continue;
                    }
                    if let FlowRunKind::Text(s) = &r.kind {
                        out.push_str(s);
                    }
                }
                out.push('\n');
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_blocks_text(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn all_text(doc: &FlowDocument) -> String {
    let mut out = String::new();
    collect_blocks_text(&doc.body, &mut out);
    out
}

// =========================================================================
// 4.1 Normal cases (T01..T06)
// =========================================================================

#[test]
fn k0271_t01_markdown_parent_and_multi_level_relative_images() {
    let wd = WorkDir::new("t01");
    let shared = wd.path().join("shared");
    let asset = wd.path().join("sub/asset");
    let doc_dir = wd.path().join("sub/doc");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&doc_dir).unwrap();

    std::fs::write(asset.join("sample.png"), make_png(80, 40)).unwrap();
    std::fs::write(shared.join("pic.jpg"), make_raster(60, 30, image::ImageFormat::Jpeg)).unwrap();

    let md = "![parent](../asset/sample.png)\n\n![up2](../../shared/pic.jpg)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&doc_dir)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);

    assert_eq!(pics.len(), 2, "T01: both single and multi-level parent images must load");
    assert_eq!(pics[0].0, MediaFormat::Png);
    assert_eq!(pics[0].2, "parent");
    assert_eq!(pics[0].1.width, 80 * 9_525);
    assert_eq!(pics[0].1.height, 40 * 9_525);

    assert_eq!(pics[1].0, MediaFormat::Jpeg);
    assert_eq!(pics[1].2, "up2");
    assert_eq!(pics[1].1.width, 60 * 9_525);
    assert_eq!(pics[1].1.height, 30 * 9_525);
}

#[test]
fn k0271_t02_html_img_and_table_cell_parent_relative_images() {
    let wd = WorkDir::new("t02");
    let asset = wd.path().join("asset");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(asset.join("sample.png"), make_png(100, 50)).unwrap();
    std::fs::write(asset.join("logo.svg"), make_svg(220, 54)).unwrap();

    let md = r#"<p><img src="../asset/sample.png" width="200" alt="P-HTML"></p>

<table>
  <tr>
    <td><img src="../asset/logo.svg" height="54" alt="T-SVG"></td>
  </tr>
</table>
"#;
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let flow = opened.presentation.flow.as_ref().unwrap();
    let pics = collect_pictures(flow, &opened.presentation.media);
    let text = all_text(flow);

    assert_eq!(pics.len(), 2, "T02: HTML <img> and table-cell SVG <img> must load");
    assert_eq!(pics[0].0, MediaFormat::Png);
    assert_eq!(pics[0].2, "P-HTML");
    assert_eq!(pics[0].1.width, 200 * 9_525);
    assert_eq!(pics[0].1.height, 100 * 9_525);

    assert_eq!(pics[1].0, MediaFormat::Svg);
    assert_eq!(pics[1].2, "T-SVG");
    assert_eq!(pics[1].1.height, 54 * 9_525);
    assert_eq!(pics[1].1.width, 220 * 9_525, "SVG viewBox aspect ratio should drive width");

    assert!(!text.contains("P-HTML"), "must not fall back to alt text: {text}");
    assert!(!text.contains("T-SVG"), "must not fall back to alt text: {text}");
}

#[test]
fn k0271_t03_marp_slides_and_handout_parent_relative_images() {
    let wd = WorkDir::new("t03");
    let asset = wd.path().join("asset");
    let deck_dir = wd.path().join("slides");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&deck_dir).unwrap();

    std::fs::write(asset.join("bg.png"), make_png(160, 90)).unwrap();
    std::fs::write(asset.join("fig.png"), make_png(80, 60)).unwrap();

    let deck = "---\nmarp: true\n---\n\n# Parent Image Slide\n\n![bg](../asset/bg.png)\n\n![fig](../asset/fig.png)\n\n:::handout\nHandout figure:\n\n![handout-fig](../asset/fig.png)\n:::\n";
    let opened = marp::open(deck.as_bytes(), Some(&deck_dir)).expect("marp::open");
    assert!(
        opened.presentation.media.len() >= 2,
        "T03: Marp slide must embed parent-dir bg.png and fig.png, got {}",
        opened.presentation.media.len()
    );

    let handout = export_handout_docx(
        &opened.presentation,
        &HandoutOptions { base_dir: Some(&deck_dir), ..Default::default() },
    )
    .expect("export_handout_docx");
    let reopened = ibis_odf::read(&handout.docx_bytes).expect("reopen handout docx");
    assert!(!reopened.media.is_empty(), "T03: handout DOCX must embed ../asset/fig.png");
}

#[test]
fn k0271_t04_real_publish_readme_ja_parent_images() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let docs_dir = repo_root.join("publish/docs");
    let readme_path = docs_dir.join("README-ja.md");
    let bytes = std::fs::read(&readme_path).expect("read publish/docs/README-ja.md");

    let opened = open_markdown_file_for_locale(bytes, Some(&docs_dir), "ja").expect("open README-ja.md");
    let flow = opened.presentation.flow.as_ref().unwrap();
    let pics = collect_pictures(flow, &opened.presentation.media);
    let text = all_text(flow);

    // publish/docs/README-ja.md references 9 ../asset/* images (6 SVG, 1 PNG, 1 JPG, 1 SVG logo).
    assert!(
        pics.len() >= 9,
        "T04: expected all 9 ../asset/* images in publish/docs/README-ja.md to load, got {}",
        pics.len()
    );
    assert!(pics.iter().any(|p| p.0 == MediaFormat::Svg), "T04: SVG images must load");
    assert!(pics.iter().any(|p| p.0 == MediaFormat::Png), "T04: screenshots.png must load");
    assert!(pics.iter().any(|p| p.0 == MediaFormat::Jpeg), "T04: video-ja.jpg must load");

    // Logo SVG (width="480", viewBox="0 0 600 133") should preserve aspect ratio (~480x106 px).
    let logo = pics
        .iter()
        .find(|p| p.2 == "ibisOffice" && p.0 == MediaFormat::Svg)
        .expect("T04: ibisOffice logo SVG must load as Picture");
    assert_eq!(logo.1.width, 480 * 9_525);
    let expected_logo_h = ((480.0_f64 * 9_525.0) * (133.0 / 600.0)).round() as i64;
    assert!(
        (logo.1.height - expected_logo_h).abs() <= 9_525,
        "T04: logo height should match viewBox 600x133 ratio (~{expected_logo_h}), got {}",
        logo.1.height
    );

    assert!(
        !text.contains("ibisOffice で開いた Word・Excel・PowerPoint の文書"),
        "T04: screenshots.png must not fall back to alt text"
    );
}

#[test]
fn k0271_t05_all_allowlisted_formats_and_uppercase_extensions() {
    let wd = WorkDir::new("t05");
    let asset = wd.path().join("asset");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    let files: Vec<(&str, Vec<u8>, MediaFormat)> = vec![
        ("a.png", make_png(16, 12), MediaFormat::Png),
        ("A_UPPER.PNG", make_png(16, 12), MediaFormat::Png),
        ("b.jpg", make_raster(16, 12, image::ImageFormat::Jpeg), MediaFormat::Jpeg),
        ("c.jpeg", make_raster(16, 12, image::ImageFormat::Jpeg), MediaFormat::Jpeg),
        ("d.jpe", make_raster(16, 12, image::ImageFormat::Jpeg), MediaFormat::Jpeg),
        ("e.gif", make_raster(16, 12, image::ImageFormat::Gif), MediaFormat::Gif),
        ("f.webp", make_raster(16, 12, image::ImageFormat::WebP), MediaFormat::Webp),
        ("g.bmp", make_raster(16, 12, image::ImageFormat::Bmp), MediaFormat::Bmp),
        ("h.tif", make_raster(16, 12, image::ImageFormat::Tiff), MediaFormat::Tiff),
        ("i.tiff", make_raster(16, 12, image::ImageFormat::Tiff), MediaFormat::Tiff),
        ("j.svg", make_svg(40, 20), MediaFormat::Svg),
        ("J_UPPER.SVG", make_svg(40, 20), MediaFormat::Svg),
        ("k.emf", make_emf(), MediaFormat::Emf),
        ("l.wmf", make_placeable_wmf(), MediaFormat::Wmf),
        ("m.wmf", make_standard_wmf(), MediaFormat::Wmf),
    ];

    let mut md = String::new();
    for (name, bytes, _) in &files {
        std::fs::write(asset.join(name), bytes).unwrap();
        md.push_str(&format!("![{name}](../asset/{name})\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);

    assert_eq!(pics.len(), files.len(), "T05: every allowlisted format must load");
    for ((name, _, expected_fmt), (actual_fmt, _, alt)) in files.iter().zip(pics.iter()) {
        assert_eq!(alt, name);
        assert_eq!(actual_fmt, expected_fmt, "T05: format mismatch for {name}");
    }
}

#[test]
fn k0271_t06_query_fragment_percent_space_dotdot_and_backslash_relative() {
    let wd = WorkDir::new("t06");
    let asset = wd.path().join("asset");
    let spaced = wd.path().join("my assets");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&spaced).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(asset.join("a.png"), make_png(24, 16)).unwrap();
    std::fs::write(spaced.join("a b.png"), make_png(24, 16)).unwrap();

    let md = "\
![q](../asset/a.png?raw=1#sec)\n\n\
![sp](../my%20assets/a%20b.png)\n\n\
![dot](./../asset/a.png)\n\n\
<img src=\"..\\asset\\a.png\" alt=\"bs\">\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);

    assert_eq!(pics.len(), 4, "T06: query/fragment, %20, ./../, and backslash relative paths must load");
}

// =========================================================================
// 4.2 Security negative tests (T07..T19)
// =========================================================================

#[test]
fn k0271_t07_non_image_extensions_rejected_even_with_valid_png_bytes() {
    let wd = WorkDir::new("t07");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(wd.path().join("Cargo.toml"), b"[package]\nname = \"x\"\n").unwrap();
    std::fs::write(wd.path().join("secret.txt"), b"top secret").unwrap();
    std::fs::write(wd.path().join("id_rsa"), b"-----BEGIN OPENSSH PRIVATE KEY-----").unwrap();
    std::fs::write(wd.path().join("config.yaml"), b"token: abc").unwrap();
    std::fs::write(wd.path().join("real_png.txt"), make_png(16, 16)).unwrap();

    let md = "\
<img src=\"../Cargo.toml\" alt=\"ALT-TOML\">\n\n\
<img src=\"../secret.txt\" alt=\"ALT-TXT\">\n\n\
<img src=\"../id_rsa\" alt=\"ALT-RSA\">\n\n\
<img src=\"../config.yaml\" alt=\"ALT-YAML\">\n\n\
<img src=\"../real_png.txt\" alt=\"ALT-REALPNG\">\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let flow = opened.presentation.flow.as_ref().unwrap();
    let pics = collect_pictures(flow, &opened.presentation.media);
    let text = all_text(flow);

    assert_eq!(pics.len(), 0, "T07: non-image extensions must always be rejected");
    for alt in ["ALT-TOML", "ALT-TXT", "ALT-RSA", "ALT-YAML", "ALT-REALPNG"] {
        assert!(text.contains(alt), "T07: expected fallback alt {alt} in {text}");
    }
}

#[test]
fn k0271_t08_spoofed_raster_and_metafile_extensions_rejected() {
    let wd = WorkDir::new("t08");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    let payloads: &[(&str, &[u8])] = &[
        ("fake_text.png", b"plain text pretending to be png"),
        ("fake_passwd.jpg", b"root:x:0:0:root:/root:/bin/bash\n"),
        ("fake_pem.gif", b"-----BEGIN RSA PRIVATE KEY-----\nMIIE...\n"),
        ("fake_empty.webp", b""),
        ("fake_short.bmp", b"BM12"),
        ("fake_bm_text.bmp", b"BM this is just plain text longer than twenty six bytes!"),
        ("fake_junk.tiff", b"NOT_A_TIFF_AT_ALL_123456"),
        ("fake_emf.emf", b"not an emf file with enough bytes to exceed forty four bytes in length"),
        ("fake_wmf.wmf", b"not a wmf file with enough bytes to exceed twenty two bytes"),
    ];

    let mut md = String::new();
    for (name, data) in payloads {
        std::fs::write(wd.path().join(name), data).unwrap();
        md.push_str(&format!("![{name}](../{name})\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T08: all spoofed raster/metafile payloads must be rejected");
}

#[test]
fn k0271_t09_spoofed_and_malicious_svg_rejected() {
    let wd = WorkDir::new("t09");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    let cases: &[(&str, &[u8])] = &[
        ("plain.svg", b"just plain text, not xml"),
        ("non_svg.svg", b"<root><child>hello</child></root>"),
        (
            "xxe.svg",
            br#"<!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><svg>&xxe;</svg>"#,
        ),
        ("script.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>"),
        ("script_upper.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><SCRIPT>alert(1)</SCRIPT></svg>"),
        ("js_href.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><a href=\"javascript:alert(1)\"/></svg>"),
        ("nul.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\">\x00</svg>"),
    ];

    let mut md = String::new();
    for (name, data) in cases {
        std::fs::write(wd.path().join(name), data).unwrap();
        md.push_str(&format!("![{name}](../{name})\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T09: all spoofed and malicious SVGs must be rejected");
}

#[test]
fn k0271_t10_cross_format_svg_raster_spoofing_rejected() {
    let wd = WorkDir::new("t10");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(wd.path().join("svg_as.png"), make_svg(32, 32)).unwrap();
    std::fs::write(wd.path().join("png_as.svg"), make_png(32, 32)).unwrap();

    let md = "![a](../svg_as.png)\n\n![b](../png_as.svg)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T10: SVG/raster cross-spoofing must be rejected");
}

#[test]
fn k0271_t11_uri_schemes_case_insensitive_rejected() {
    let wd = WorkDir::new("t11");
    let asset = wd.path().join("asset");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&docs).unwrap();
    let valid_png = asset.join("a.png");
    std::fs::write(&valid_png, make_png(16, 16)).unwrap();

    let urls = [
        format!("file://{}", valid_png.display()),
        format!("FILE://{}", valid_png.display()),
        "FILE:///C:/Windows/win.ini".to_string(),
        "File:../asset/a.png".to_string(),
        "ftp://example.com/a.png".to_string(),
        "javascript:alert(1)".to_string(),
        "vbscript:msgbox(1)".to_string(),
        "smb://server/share/a.png".to_string(),
        "customscheme:../asset/a.png".to_string(),
    ];

    let mut md = String::new();
    for (i, u) in urls.iter().enumerate() {
        md.push_str(&format!("![m{i}]({u})\n\n<img src=\"{u}\" alt=\"h{i}\">\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T11: all URI schemes must be rejected from local loading");
}

#[test]
fn k0271_t12_absolute_and_rooted_paths_rejected_even_for_valid_png() {
    let wd = WorkDir::new("t12");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    let abs_png = wd.path().join("abs_valid.png");
    std::fs::write(&abs_png, make_png(16, 16)).unwrap();

    let md = format!(
        "![etc](/etc/passwd)\n\n\
         ![abs]({})\n\n\
         <img src=\"{}\" alt=\"ABS-HTML\">\n\n\
         <img src=\"\\windows_root.png\" alt=\"WIN-ROOT\">\n",
        abs_png.display(),
        abs_png.display(),
    );
    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T12: absolute/rooted paths must be rejected even for valid PNGs");
}

#[test]
fn k0271_t13_windows_drive_relative_unc_and_device_paths_rejected() {
    let wd = WorkDir::new("t13");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(wd.path().join("a.png"), make_png(16, 16)).unwrap();

    let urls = [
        r"C:\a.png",
        "C:/a.png",
        "C:a.png",
        "c:../a.png",
        r"\\server\share\a.png",
        "//server/share/a.png",
        r"\\?\C:\a.png",
        r"\\.\CON.png",
    ];
    let mut md = String::new();
    for (i, u) in urls.iter().enumerate() {
        // Test Markdown syntax (does not treat // as external HTTPS placeholder).
        md.push_str(&format!("![u{i}](<{u}>)\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T13: Windows drive-relative/UNC/device paths must be rejected on all OSes");
}

#[test]
fn k0271_t14_control_chars_nul_and_encoded_separators_rejected() {
    let wd = WorkDir::new("t14");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(wd.path().join("a.png"), make_png(16, 16)).unwrap();

    let urls = [
        "../a.png\0.png",
        "../a%00.png",
        "../a\n.png",
        "%2fetc%2fpasswd.png",
        "%5c%5cserver%5cshare%5ca.png",
    ];
    let mut md = String::new();
    for (i, u) in urls.iter().enumerate() {
        md.push_str(&format!("<img src=\"{u}\" alt=\"c{i}\">\n\n"));
    }

    let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T14: NUL, control chars, and encoded path separators must be rejected");
}

#[test]
fn k0271_t15_percent_encoded_parent_traversal_double_validated() {
    let wd = WorkDir::new("t15");
    let asset = wd.path().join("asset");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(wd.path().join("secret.txt"), b"secret").unwrap();
    std::fs::write(wd.path().join("fake.png"), b"not a png").unwrap();
    std::fs::write(asset.join("valid.png"), make_png(20, 10)).unwrap();

    let md = "\
![sec](%2e%2e/secret.txt)\n\n\
![fake](%2e%2e/fake.png)\n\n\
![ok](%2e%2e/asset/valid.png)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);

    assert_eq!(pics.len(), 1, "T15: only double-validated %2e%2e/asset/valid.png may load");
    assert_eq!(pics[0].2, "ok");
    assert_eq!(pics[0].0, MediaFormat::Png);
}

#[test]
fn k0271_t16_symlink_attacks_rejected_and_valid_image_symlink_allowed() {
    let wd = WorkDir::new("t16");
    let asset = wd.path().join("asset");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    let secret_txt = wd.path().join("secret.txt");
    let fake_png = wd.path().join("fake.png");
    let valid_png = asset.join("valid.png");
    let valid_svg = asset.join("valid.svg");
    std::fs::write(&secret_txt, b"secret contents").unwrap();
    std::fs::write(&fake_png, b"spoofed png text").unwrap();
    std::fs::write(&valid_png, make_png(24, 12)).unwrap();
    std::fs::write(&valid_svg, make_svg(24, 12)).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&secret_txt, docs.join("link_txt.png")).unwrap();
        symlink(&fake_png, docs.join("link_fake.png")).unwrap();
        symlink(wd.path(), docs.join("dir_link")).unwrap();
        symlink(&valid_svg, docs.join("link_cross.png")).unwrap();
        symlink(&valid_png, docs.join("good.png")).unwrap();

        let md = "\
![a](link_txt.png)\n\n\
![b](link_fake.png)\n\n\
![c](dir_link/secret.txt)\n\n\
![d](link_cross.png)\n\n\
![good](good.png)\n";
        let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
        let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
        assert_eq!(pics.len(), 1, "T16: only valid image->image symlink may load");
        assert_eq!(pics[0].2, "good");
        assert_eq!(pics[0].0, MediaFormat::Png);
    }
    #[cfg(not(unix))]
    {
        // On Windows without symlink privileges, still verify non-symlink path baseline does not panic.
        let md = "![ok](../asset/valid.png)\n";
        let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
        let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
        assert_eq!(pics.len(), 1);
    }
}

#[test]
fn k0271_t17_directory_and_missing_paths_do_not_panic() {
    let wd = WorkDir::new("t17");
    let asset = wd.path().join("asset");
    let dir_png = wd.path().join("dir.png");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::create_dir_all(&dir_png).unwrap();
    std::fs::create_dir_all(&docs).unwrap();

    let md = "\
![d1](../asset)\n\n\
![d2](../dir.png/)\n\n\
![d3](../dir.png)\n\n\
![missing](../no-such.png)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T17: directories and missing files must cleanly return None");
}

#[test]
fn k0271_t18_oversized_png_and_svg_rejected_before_reading() {
    let wd = WorkDir::new("t18");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    // 32 MiB + 1 B sparse PNG header file (rejected via metadata length before reading).
    let huge_png = wd.path().join("huge.png");
    {
        let mut f = std::fs::File::create(&huge_png).unwrap();
        std::io::Write::write_all(&mut f, &make_png_header(16, 16)).unwrap();
        f.set_len(32 * 1024 * 1024 + 1).unwrap();
    }

    // 4 MiB + 1 B SVG file (rejected before reading).
    let huge_svg = wd.path().join("huge.svg");
    {
        let mut svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><!--".to_vec();
        let target = 4 * 1024 * 1024 + 1;
        let suffix = b"--></svg>";
        svg.resize(target - suffix.len(), b'a');
        svg.extend_from_slice(suffix);
        assert_eq!(svg.len(), target);
        std::fs::write(&huge_svg, &svg).unwrap();
    }

    let md = "![hp](../huge.png)\n\n![hs](../huge.svg)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T18: files over 32 MiB (raster) / 4 MiB (SVG) must be rejected");
}

#[test]
fn k0271_t19_pixel_bomb_headers_rejected_and_16384_boundary_allowed() {
    let wd = WorkDir::new("t19");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(wd.path().join("bomb_w.png"), make_png_header(16385, 1)).unwrap();
    std::fs::write(wd.path().join("bomb_h.png"), make_png_header(1, 16385)).unwrap();
    std::fs::write(wd.path().join("bomb_huge.png"), make_png_header(100_000, 100_000)).unwrap();
    std::fs::write(wd.path().join("bomb_zero.png"), make_png_header(0, 10)).unwrap();
    std::fs::write(wd.path().join("ok_edge.png"), make_png_header(16384, 1)).unwrap();

    let md = "\
![bw](../bomb_w.png)\n\n\
![bh](../bomb_h.png)\n\n\
![bu](../bomb_huge.png)\n\n\
![bz](../bomb_zero.png)\n\n\
![edge](../ok_edge.png)\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);

    assert_eq!(pics.len(), 1, "T19: all pixel bombs must be rejected while 16384x1 boundary passes");
    assert_eq!(pics[0].2, "edge");
    assert_eq!(pics[0].0, MediaFormat::Png);
}

// =========================================================================
// 4.3 Isolation & confinement tests (T20..T23)
// =========================================================================

#[test]
fn k0271_t20_none_base_dir_loads_zero_local_images() {
    let wd = WorkDir::new("t20");
    let asset = wd.path().join("asset");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::write(asset.join("valid.png"), make_png(16, 16)).unwrap();

    let md = "![m](../asset/valid.png)\n\n<img src=\"../asset/valid.png\" alt=\"NONE-BASE\">\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), None).unwrap();
    let flow = opened.presentation.flow.as_ref().unwrap();
    let pics = collect_pictures(flow, &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T20: base_dir=None must never access the filesystem");
    assert!(all_text(flow).contains("NONE-BASE"));
}

#[test]
fn k0271_t21_eml_never_loads_parent_relative_local_images() {
    let wd = WorkDir::new("t21");
    let asset = wd.path().join("asset");
    std::fs::create_dir_all(&asset).unwrap();
    std::fs::write(asset.join("valid.png"), make_png(16, 16)).unwrap();

    let raw_eml = concat!(
        "From: alice@example.com\r\n",
        "To: bob@example.com\r\n",
        "Subject: K0271 EML isolation\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: text/html; charset=utf-8\r\n",
        "\r\n",
        "<html><body><p>Body</p><img src=\"../asset/valid.png\" alt=\"EML-IMG\"></body></html>\r\n",
    );
    let opened = eml::open(raw_eml.as_bytes()).expect("eml::open");
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0, "T21: .eml must never load local filesystem images");
}

#[test]
fn k0271_t22_read_file_generated_markdown_paths_pass_none_base_dir() {
    let read_file_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/read_file.rs");
    let src = std::fs::read_to_string(&read_file_path).expect("read read_file.rs");

    for (label, marker) in [
        ("lawtext", "law_md.into_bytes()"),
        ("dicom", "dicom_md.into_bytes()"),
        ("fhir", "fhir_md.into_bytes()"),
    ] {
        let line = src
            .lines()
            .find(|l| l.contains(marker))
            .unwrap_or_else(|| panic!("T22: missing {label} open line in read_file.rs"));
        assert!(
            line.contains("open_markdown_with_base_dir_for_locale") && line.contains(", None, ui_locale)"),
            "T22: {label} generated Markdown must pass base_dir=None, got: {line}"
        );
        assert!(
            !line.contains("path.parent()"),
            "T22: {label} generated Markdown must not pass path.parent(), got: {line}"
        );
    }

    // Functional check: opening generated Markdown with base_dir=None never reads parent images.
    let md = "![gen](../asset/secret.png)\n";
    let opened = open_markdown_with_base_dir_for_locale(md.as_bytes().to_vec(), None, "ja").unwrap();
    let pics = collect_pictures(opened.presentation.flow.as_ref().unwrap(), &opened.presentation.media);
    assert_eq!(pics.len(), 0);
}

#[test]
fn k0271_t23_bibliography_and_marp_brand_stay_strictly_confined() {
    let wd = WorkDir::new("t23");
    let docs = wd.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();

    std::fs::write(
        wd.path().join("outside.bib"),
        "@article{secret2026,\n  author = {Outside Author},\n  title = {Secret Outside Bib},\n  year = {2026}\n}\n",
    )
    .unwrap();
    std::fs::write(wd.path().join("outside.yaml"), "brand_primary: \"#ff0000\"\n").unwrap();

    // Marp brand: YAML must stay strictly confined inside base_dir.
    assert!(
        marp::parse::load_brand_file("../outside.yaml", Some(&docs)).is_none(),
        "T23: Marp brand: ../outside.yaml must remain strictly rejected"
    );

    // Markdown .bib frontmatter must stay strictly confined inside base_dir.
    let md = "---\nbibliography: ../outside.bib\n---\n\nSee [@secret2026].\n";
    let opened = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&docs)).unwrap();
    let text = all_text(opened.presentation.flow.as_ref().unwrap());
    assert!(
        !text.contains("Secret Outside Bib") && !text.contains("Outside Author"),
        "T23: bibliography ../outside.bib must remain strictly rejected, got: {text}"
    );
}
