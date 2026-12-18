// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0188 R5 / R6 / R7 independent test suite (`tasks/doc/test-design/K0188-markdown-html-r5-r6.md`, T01–T36 unit/format tests).
//! All fixtures are 100% fictitious (`test/editing/k0188/` and RFC 2606 `example.com` / `images.example.test`).

use std::cell::RefCell;
use std::path::PathBuf;

use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowParagraph, FlowRunKind, Link, MediaFormat, VerticalMerge};
use ibis_formats::docx_convert::export_txt;
use ibis_formats::eml_fetch::{
    FetchLimits, HttpHopTransport, MAX_IMAGE_FETCH_BYTES, MAX_TOTAL_FETCH_BYTES, RawHopResponse, ValidatedUrl,
    fetch_external_images_batch, validate_external_url,
};
use ibis_formats::markdown::{
    export_presentation_to_markdown, fetch_markdown_external_image_with_transport,
    import_markdown_to_docx_bytes, open_markdown, open_markdown_with_base_dir,
};

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0188")
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = fixture_dir().join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn open_fixture(name: &str) -> ibis_formats::Opened {
    let dir = fixture_dir();
    open_markdown_with_base_dir(fixture_bytes(name), Some(&dir)).unwrap()
}

fn flow(opened: &ibis_formats::Opened) -> &FlowDocument {
    opened.presentation.flow.as_ref().unwrap()
}

fn collect_paragraphs<'a>(blocks: &'a [Block], out: &mut Vec<&'a FlowParagraph>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.push(p),
            Block::Table(t) => {
                for r in &t.rows {
                    for c in &r.cells {
                        collect_paragraphs(&c.blocks, out);
                    }
                }
            }
        }
    }
}

fn all_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    let mut out = Vec::new();
    collect_paragraphs(&doc.body, &mut out);
    out
}

fn shown_text(doc: &FlowDocument) -> String {
    let mut out = String::new();
    for p in all_paragraphs(doc) {
        if p.mark_format.hidden == Some(true)
            && p.runs.iter().all(|r| r.format.hidden == Some(true) || r.style.hidden)
        {
            continue;
        }
        for r in &p.runs {
            if r.format.hidden == Some(true) || r.style.hidden {
                continue;
            }
            match &r.kind {
                FlowRunKind::Text(t) => out.push_str(t),
                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => out.push('\n'),
                FlowRunKind::Tab => out.push('\t'),
                _ => {}
            }
        }
        out.push('\n');
    }
    out
}

fn make_png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([0x25, 0x63, 0xEB, 0xFF]));
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
    buf
}

fn make_jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([0xDC, 0x26, 0x26]));
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg).unwrap();
    buf
}

fn make_gif(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([0x16, 0xA3, 0x4A, 0xFF]));
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Gif).unwrap();
    buf
}

fn make_webp(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([0x93, 0x33, 0xEA, 0xFF]));
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::WebP).unwrap();
    buf
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

struct MockTransport<F> {
    hops: RefCell<Vec<String>>,
    handler: F,
}

impl<F: Fn(&ValidatedUrl) -> Result<RawHopResponse, String>> MockTransport<F> {
    fn new(handler: F) -> Self {
        Self { hops: RefCell::new(Vec::new()), handler }
    }
}

impl<F: Fn(&ValidatedUrl) -> Result<RawHopResponse, String>> HttpHopTransport for MockTransport<F> {
    fn get_hop(&self, url: &ValidatedUrl, _limits: FetchLimits) -> Result<RawHopResponse, String> {
        self.hops.borrow_mut().push(url.full.clone());
        (self.handler)(url)
    }
}

// ============================================================================
// T01–T04: `<a>`, anchors, dangerous schemes, `<br>`
// ============================================================================

#[test]
fn k0188_t01_external_html_links_and_attribute_variants() {
    let o = open_fixture("html-tags.md");
    let text = shown_text(flow(&o));
    assert!(text.contains("LINK-TEXT"), "{text}");
    assert!(text.contains("TD-LINK"), "{text}");
    assert!(!text.contains("<a "), "{text}");
    assert!(!text.contains("href="), "{text}");
    assert!(!text.contains("</a>"), "{text}");

    let has_url = |needle: &str, url: &str| {
        all_paragraphs(flow(&o)).iter().flat_map(|p| &p.runs).any(|r| {
            r.format.hidden != Some(true)
                && matches!(&r.kind, FlowRunKind::Text(t) if t.contains(needle))
                && r.link.as_ref() == Some(&Link::Url(url.to_string()))
        })
    };
    assert!(has_url("LINK-TEXT", "https://example.com/page"));
    assert!(has_url("TD-LINK", "https://example.com/in-cell"));

    // Uppercase, single quotes, `>` inside quoted attribute, multiline `<a\nhref=...>`.
    let md = "<A HREF='https://example.com/up'>UPPER</A>\n\n\
              <a title=\"a>b\" href=\"https://example.com/gt\">GT-ATTR</a>\n\n\
              <a\nhref=\"https://example.com/ml\">MULTILINE</a>\n";
    let o2 = open_markdown(md.as_bytes().to_vec()).unwrap();
    let t2 = shown_text(flow(&o2));
    for expected in ["UPPER", "GT-ATTR", "MULTILINE"] {
        assert!(t2.contains(expected), "{expected} missing in {t2}");
    }
    assert!(!t2.contains("<A") && !t2.contains("<a") && !t2.contains("href="), "{t2}");
    for (label, url) in [
        ("UPPER", "https://example.com/up"),
        ("GT-ATTR", "https://example.com/gt"),
        ("MULTILINE", "https://example.com/ml"),
    ] {
        assert!(
            all_paragraphs(flow(&o2)).iter().flat_map(|p| &p.runs).any(|r| {
                r.format.hidden != Some(true)
                    && matches!(&r.kind, FlowRunKind::Text(t) if t == label)
                    && r.link.as_ref() == Some(&Link::Url(url.to_string()))
            }),
            "missing link {label} -> {url}"
        );
    }
}

#[test]
fn k0188_t02_internal_anchor_links_percent_encoding_and_heading_anchor() {
    let md = "# <a name=\"h-anc\"></a>1. P1 概要\n\n\
              <a href=\"#anchor-target\">ANCHOR-LINK</a> と <a href=\"#1-p1-%E6%A6%82%E8%A6%81\">ENC-LINK</a> と <a href=\"#no-such\">MISSING</a>。\n\n\
              <a id=\"anchor-target\"></a>到達先段落。\n";
    let o = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&o);
    let text = shown_text(doc);
    assert!(!text.contains("<a") && !text.contains("</a>"), "{text}");

    let paras = all_paragraphs(doc);
    let heading = paras.iter().find(|p| p.bookmarks.iter().any(|b| b == "1-p1-概要")).expect("GitHub slug heading");
    assert!(heading.bookmarks.iter().any(|b| b == "h-anc"), "heading <a name> preserved: {:?}", heading.bookmarks);

    let target = paras.iter().find(|p| p.bookmarks.iter().any(|b| b == "anchor-target")).expect("id anchor paragraph");
    assert!(target.runs.iter().any(|r| r.format.hidden != Some(true) && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("到達先"))));

    let has_anchor = |label: &str, name: &str| {
        paras.iter().flat_map(|p| &p.runs).any(|r| {
            r.format.hidden != Some(true)
                && matches!(&r.kind, FlowRunKind::Text(t) if t == label)
                && r.link.as_ref() == Some(&Link::Anchor(name.to_string()))
        })
    };
    assert!(has_anchor("ANCHOR-LINK", "anchor-target"));
    assert!(has_anchor("ENC-LINK", "1-p1-概要"));
    assert!(has_anchor("MISSING", "no-such"));
}

#[test]
fn k0188_t03_dangerous_link_schemes_and_malformed_anchors() {
    let md = "<a href=\"javascript:alert(1)\">JS</a> \
              <a href=\"vbscript:msgbox(1)\">VB</a> \
              <a href=\"data:text/html,<script>1</script>\">DATA</a> \
              <a>BARE</a>\n\n\
              <a href=\"https://example.com/unclosed\">UNCLOSED\n\n\
              NEXT-PARA-CLEAN\n";
    let o = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&o);
    let text = shown_text(doc);
    for word in ["JS", "VB", "DATA", "BARE", "UNCLOSED", "NEXT-PARA-CLEAN"] {
        assert!(text.contains(word), "{word} missing in {text}");
    }
    assert!(!text.contains("javascript:") && !text.contains("<a"), "{text}");
    for dangerous in ["JS", "VB", "DATA", "BARE", "NEXT-PARA-CLEAN"] {
        let linked = all_paragraphs(doc).iter().flat_map(|p| &p.runs).any(|r| {
            r.format.hidden != Some(true)
                && matches!(&r.kind, FlowRunKind::Text(t) if t.contains(dangerous))
                && r.link.is_some()
        });
        assert!(!linked, "{dangerous} must NOT carry an active Link");
    }
}

#[test]
fn k0188_t04_br_variants_in_all_contexts() {
    let md = "# H1<br>H2<br/>H3\n\n\
              BR-A<br>BR-B<br/>BR-C<br />BR-D<BR>BR-E\n\n\
              - L1<br/>L2\n\n\
              > Q1<br />Q2\n\n\
              <a href=\"https://example.com/br\">A1<BR>A2</a>\n\n\
              | Col1 | Col2 |\n| --- | --- |\n| G1<br>G2 | G3<br/>G4<br />G5<BR>G6 |\n\n\
              <table><tr><td>T1<br>T2<br/>T3<br />T4<BR>T5</td></tr></table>\n";
    let o = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&o);
    let text = shown_text(doc);
    assert!(!text.contains("<br") && !text.contains("<BR"), "{text}");
    assert!(text.contains("BR-A\nBR-B\nBR-C\nBR-D\nBR-E"), "{text}");
    assert!(text.contains("H1\nH2\nH3"), "{text}");
    assert!(text.contains("L1\nL2"), "{text}");
    assert!(text.contains("Q1\nQ2"), "{text}");
    assert!(text.contains("A1\nA2"), "{text}");
    assert!(text.contains("G1\nG2"), "{text}");
    assert!(text.contains("G3\nG4\nG5\nG6"), "{text}");
    assert!(text.contains("T1\nT2\nT3\nT4\nT5"), "{text}");
}

// ============================================================================
// T07 (model part): `<nobr>` + link + table cell
// ============================================================================

#[test]
fn k0188_t07_nobr_model_attributes_with_link_and_table_cell() {
    let o = open_fixture("html-nobr.md");
    let doc = flow(&o);
    let text = shown_text(doc);
    assert!(!text.contains("<nobr>") && !text.contains("</nobr>"), "{text}");
    assert!(text.contains("NOBR LINK TEXT"), "{text}");
    assert!(text.contains("CELL NOBR SHORT"), "{text}");

    let has_nobr_link = all_paragraphs(doc).iter().flat_map(|p| &p.runs).any(|r| {
        r.format.hidden != Some(true)
            && r.style.no_break
            && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("NOBR LINK TEXT"))
            && r.link.as_ref() == Some(&Link::Url("https://example.com/nb".to_string()))
    });
    assert!(has_nobr_link, "<nobr><a href=...> must have both no_break and Link::Url");

    let has_cell_nobr = all_paragraphs(doc).iter().flat_map(|p| &p.runs).any(|r| {
        r.format.hidden != Some(true)
            && r.style.no_break
            && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("CELL NOBR SHORT"))
    });
    assert!(has_cell_nobr, "<td><nobr> must set no_break");
}

// ============================================================================
// T08–T10, T12, T14–T17: `<img>` local / data URI / external fetch & SSRF
// ============================================================================

#[test]
fn k0188_t08_local_img_dimensions_and_aspect_ratio() {
    let md = "Explicit: <img src=\"k0188-pixel.png\" width=\"120\" height=\"60\" alt=\"PIXEL-ALT\">\n\n\
              WidthOnly: <img src=\"k0188-pixel.png\" width=\"80\" alt=\"W-ONLY\">\n\n\
              HeightOnly: <img src=\"k0188-pixel.png\" height=\"30\" alt=\"H-ONLY\">\n\n\
              <table><tr><td><img src=\"k0188-pixel.png\" width=\"24\" height=\"12\" alt=\"CELL-PIX\"></td></tr></table>\n";
    let dir = fixture_dir();
    let o = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&dir)).unwrap();
    let doc = flow(&o);
    let text = shown_text(doc);
    assert!(!text.contains("<img") && !text.contains("PIXEL-ALT"), "{text}");

    let pics: Vec<(String, ibis_doc_model::EmuSize)> = all_paragraphs(doc)
        .iter()
        .flat_map(|p| &p.runs)
        .filter_map(|r| match &r.kind {
            FlowRunKind::Picture { size, look, .. } => Some((look.alt_text.description.clone(), *size)),
            _ => None,
        })
        .collect();
    assert_eq!(pics.len(), 4, "all 4 local images loaded: {pics:?}");
    // 120px = 90pt = 1,143,000 EMU; 60px = 45pt = 571,500 EMU (96 dpi = 9525 EMU/px)
    assert_eq!(pics[0].0, "PIXEL-ALT");
    assert_eq!(pics[0].1.width, 120 * 9_525);
    assert_eq!(pics[0].1.height, 60 * 9_525);
    // k0188-pixel.png is 24x12 (2:1) -> width 80px => height 40px
    assert_eq!(pics[1].0, "W-ONLY");
    assert_eq!(pics[1].1.width, 80 * 9_525);
    assert_eq!(pics[1].1.height, 40 * 9_525);
    // height 30px => width 60px
    assert_eq!(pics[2].0, "H-ONLY");
    assert_eq!(pics[2].1.width, 60 * 9_525);
    assert_eq!(pics[2].1.height, 30 * 9_525);
    assert_eq!(pics[3].0, "CELL-PIX");
}

#[test]
fn k0188_t09_local_img_missing_traversal_and_no_src() {
    let md = "Missing: <img src=\"no-such-file.png\" alt=\"MISSING-ALT\">\n\n\
              Traversal: <img src=\"../../../Cargo.toml\" alt=\"TRAV-ALT\">\n\n\
              AbsUnix: <img src=\"/etc/passwd\" alt=\"ABS-UNIX\">\n\n\
              AbsWin: <img src=\"C:\\Windows\\win.ini\" alt=\"ABS-WIN\">\n\n\
              NoSrc: <img alt=\"NO-SRC\">\n";
    let dir = fixture_dir();
    let o = open_markdown_with_base_dir(md.as_bytes().to_vec(), Some(&dir)).unwrap();
    let doc = flow(&o);
    let pic_count = all_paragraphs(doc)
        .iter()
        .flat_map(|p| &p.runs)
        .filter(|r| matches!(r.kind, FlowRunKind::Picture { .. }))
        .count();
    assert_eq!(pic_count, 0, "none of missing/traversal/absolute/no-src may load as Picture");
    let text = shown_text(doc);
    assert!(!text.contains("<img"), "{text}");
    for alt in ["MISSING-ALT", "TRAV-ALT", "ABS-UNIX", "ABS-WIN", "NO-SRC"] {
        assert!(text.contains(alt), "fallback alt {alt} missing: {text}");
    }
}

#[test]
fn k0188_t10_data_uri_images_png_jpeg_gif_webp_and_rejections() {
    let png = b64(&make_png(20, 10));
    let jpg = b64(&make_jpeg(20, 10));
    let gif = b64(&make_gif(20, 10));
    let webp = b64(&make_webp(20, 10));
    // Crafted PNG header claiming 100,000 x 100,000 px (pixel bomb -> rejected by image_limit::within)
    let mut bomb = make_png(2, 2);
    bomb[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let bomb_b64 = b64(&bomb);

    let md = format!(
        "<img src=\"data:image/png;base64,{png}\" width=\"40\" alt=\"D-PNG\">\n\n\
         <img src=\"data:image/jpeg;base64,{jpg}\" width=\"40\" alt=\"D-JPG\">\n\n\
         <img src=\"data:image/gif;base64,{gif}\" width=\"40\" alt=\"D-GIF\">\n\n\
         <img src=\"data:image/webp;base64,{webp}\" width=\"40\" alt=\"D-WEBP\">\n\n\
         <img src=\"data:image/png;base64,!!!not-base64!!!\" alt=\"BAD-B64\">\n\n\
         <img src=\"data:text/html;base64,PGI+aGk8L2I+\" alt=\"BAD-MIME\">\n\n\
         <img src=\"data:image/png;base64,{bomb_b64}\" alt=\"BAD-BOMB\">\n"
    );
    let o = open_markdown(md.into_bytes()).unwrap();
    let doc = flow(&o);
    assert!(o.presentation.external_resources.is_empty(), "data: URI must not queue network fetch");

    let pics: Vec<(String, MediaFormat)> = all_paragraphs(doc)
        .iter()
        .flat_map(|p| &p.runs)
        .filter_map(|r| match &r.kind {
            FlowRunKind::Picture { media, look, .. } => {
                let fmt = o.presentation.media.iter().find(|m| m.id == *media)?.format;
                Some((look.alt_text.description.clone(), fmt))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        pics,
        vec![
            ("D-PNG".into(), MediaFormat::Png),
            ("D-JPG".into(), MediaFormat::Jpeg),
            ("D-GIF".into(), MediaFormat::Gif),
            ("D-WEBP".into(), MediaFormat::Webp),
        ]
    );
    let text = shown_text(doc);
    for alt in ["BAD-B64", "BAD-MIME", "BAD-BOMB"] {
        assert!(text.contains(alt), "rejected data URI fallback {alt} missing: {text}");
    }
}

#[test]
fn k0188_t12_shared_eml_fetch_pipeline_single_source() {
    let png = make_png(16, 8);
    let t = MockTransport::new(|_| {
        Ok(RawHopResponse {
            status: 200,
            content_type: Some("image/png".into()),
            location: None,
            body: png.clone(),
        })
    });
    let fetched = fetch_markdown_external_image_with_transport(
        "//images.example.test/ok.png",
        FetchLimits::default(),
        &t,
    )
    .expect("protocol-relative public URL must normalize and fetch");
    assert_eq!(fetched.format, MediaFormat::Png);
    assert_eq!((fetched.width_px, fetched.height_px), (16, 8));
    assert_eq!(t.hops.borrow().as_slice(), &["https://images.example.test/ok.png"]);

    // Structural single-source guard: `markdown/html.rs` must not shell out to curl or re-implement SSRF IP checks.
    let html_src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/markdown/html.rs"),
    )
    .unwrap();
    assert!(!html_src.contains("Command::new(\"curl\")"), "must reuse eml_fetch, no duplicate curl");
    assert!(!html_src.contains("is_loopback"), "must reuse eml_fetch::validate_external_url");
}

#[test]
fn k0188_t14_external_fetch_errors_404_500_timeout_offline() {
    for (label, resp) in [
        ("404", Ok(RawHopResponse { status: 404, content_type: Some("text/plain".into()), location: None, body: b"not found".to_vec() })),
        ("500", Ok(RawHopResponse { status: 500, content_type: Some("text/plain".into()), location: None, body: b"err".to_vec() })),
        ("timeout", Err("request timed out".to_string())),
        ("offline", Err("connection refused".to_string())),
    ] {
        let t = MockTransport::new(|_| resp.clone());
        let res = fetch_markdown_external_image_with_transport(
            "https://images.example.test/fail.png",
            FetchLimits::default(),
            &t,
        );
        assert!(res.is_err(), "{label} must return Err, not Ok");
    }
}

#[test]
fn k0188_t15_ssrf_and_forbidden_schemes_blocked_zero_hops() {
    let blocked = [
        "http://127.0.0.1/a.png",
        "http://localhost/a.png",
        "http://[::1]/a.png",
        "http://10.0.0.1/a.png",
        "http://172.16.0.1/a.png",
        "http://192.168.1.1/a.png",
        "http://169.254.169.254/latest",
        "http://100.64.0.1/a.png",
        "http://2130706433/a.png",
        "http://0x7f000001/a.png",
        "http://foo.local/a.png",
        "http://user:pass@images.example.test/a.png",
        "file:///etc/hosts",
        "javascript:alert(1)",
        "ftp://images.example.test/a.png",
    ];
    for url in blocked {
        assert!(validate_external_url(url).is_err(), "validate_external_url must reject {url}");
        let t = MockTransport::new(|_| panic!("transport must NEVER be called for blocked URL {url}"));
        assert!(
            fetch_markdown_external_image_with_transport(url, FetchLimits::default(), &t).is_err(),
            "markdown fetch must reject {url}"
        );
        assert!(t.hops.borrow().is_empty(), "0 hops for {url}");

        // Opening Markdown containing this `<img src="...">` must NOT register it in `external_resources`.
        let md = format!("<img src=\"{url}\" alt=\"BLOCKED\">\n");
        let o = open_markdown(md.into_bytes()).unwrap();
        assert!(
            o.presentation.external_resources.is_empty(),
            "blocked URL {url} must not register in external_resources"
        );
        assert!(shown_text(flow(&o)).contains("BLOCKED"));
    }
}

#[test]
fn k0188_t16_redirect_limit_and_per_hop_ssrf_revalidation() {
    let png = make_png(8, 8);
    // (1) 3 public redirects (<= 5) -> succeeds
    let t_ok = MockTransport::new(|u| match u.path_and_query.as_str() {
        "/r0" => Ok(RawHopResponse { status: 301, content_type: None, location: Some("https://images.example.test/r1".into()), body: vec![] }),
        "/r1" => Ok(RawHopResponse { status: 302, content_type: None, location: Some("https://images.example.test/r2".into()), body: vec![] }),
        "/r2" => Ok(RawHopResponse { status: 302, content_type: None, location: Some("https://images.example.test/final.png".into()), body: vec![] }),
        _ => Ok(RawHopResponse { status: 200, content_type: Some("image/png".into()), location: None, body: png.clone() }),
    });
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/r0", FetchLimits::default(), &t_ok).is_ok());
    assert_eq!(t_ok.hops.borrow().len(), 4);

    // (2) 6 redirects (> 5) -> fails
    let t_many = MockTransport::new(|u| {
        let n: usize = u.path_and_query.trim_start_matches("/hop").parse().unwrap_or(0);
        Ok(RawHopResponse {
            status: 302,
            content_type: None,
            location: Some(format!("https://images.example.test/hop{}", n + 1)),
            body: vec![],
        })
    });
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/hop0", FetchLimits::default(), &t_many).is_err());

    // (3) Redirect to loopback or file:// rejected at hop 2
    for evil_target in ["http://127.0.0.1/secret.png", "file:///etc/passwd"] {
        let t_evil = MockTransport::new(|_| Ok(RawHopResponse {
            status: 302,
            content_type: None,
            location: Some(evil_target.to_string()),
            body: vec![],
        }));
        assert!(
            fetch_markdown_external_image_with_transport("https://images.example.test/start", FetchLimits::default(), &t_evil).is_err(),
            "redirect to {evil_target} must be rejected"
        );
        assert_eq!(t_evil.hops.borrow().len(), 1, "must not connect to {evil_target}");
    }
}

#[test]
fn k0188_t17_mime_magic_svg_size_and_pixel_bomb_guards() {
    // (1) text/html
    let t_html = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("text/html".into()),
        location: None,
        body: b"<html><body>nope</body></html>".to_vec(),
    }));
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/a", FetchLimits::default(), &t_html).is_err());

    // (2) image/png with corrupt magic
    let t_corrupt = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("image/png".into()),
        location: None,
        body: b"NOT_A_PNG_BYTES".to_vec(),
    }));
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/b", FetchLimits::default(), &t_corrupt).is_err());

    // (3) image/svg+xml
    let t_svg = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("image/svg+xml".into()),
        location: None,
        body: b"<svg onload=\"alert(1)\"></svg>".to_vec(),
    }));
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/c.svg", FetchLimits::default(), &t_svg).is_err());

    // (4) Single-image > 10 MiB (test with tight custom limit + default constant verification)
    assert_eq!(MAX_IMAGE_FETCH_BYTES, 10 * 1024 * 1024);
    assert_eq!(MAX_TOTAL_FETCH_BYTES, 32 * 1024 * 1024);
    let big_png = {
        let mut p = make_png(8, 8);
        p.resize(2_048, 0);
        p
    };
    let t_single = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("image/png".into()),
        location: None,
        body: big_png.clone(),
    }));
    let tight = FetchLimits { max_single_bytes: 1_024, max_total_bytes: 4_096, ..FetchLimits::default() };
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/big.png", tight, &t_single).is_err());

    // (5) Batch total limit exceeded
    let ok_png = make_png(8, 8);
    let t_batch = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("image/png".into()),
        location: None,
        body: ok_png.clone(),
    }));
    let batch_lim = FetchLimits { max_single_bytes: ok_png.len() + 10, max_total_bytes: ok_png.len() + 10, ..FetchLimits::default() };
    let urls = vec!["https://images.example.test/1.png".to_string(), "https://images.example.test/2.png".to_string()];
    let res = fetch_external_images_batch(&urls, batch_lim, &t_batch);
    assert!(res[0].is_ok());
    assert!(res[1].is_err(), "second image must exceed max_total_bytes");

    // (6) Pixel bomb PNG header
    let mut bomb = make_png(2, 2);
    bomb[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let t_bomb = MockTransport::new(|_| Ok(RawHopResponse {
        status: 200,
        content_type: Some("image/png".into()),
        location: None,
        body: bomb.clone(),
    }));
    assert!(fetch_markdown_external_image_with_transport("https://images.example.test/bomb.png", FetchLimits::default(), &t_bomb).is_err());
}

// ============================================================================
// T18–T23: HTML `<table>` + `colspan` / `rowspan` + DoS + GFM non-interference
// ============================================================================

#[test]
fn k0188_t18_basic_html_table_th_and_structural_wrappers() {
    let o = open_fixture("html-tags.md");
    let doc = flow(&o);
    let text = shown_text(doc);
    for forbidden in ["<table>", "</table>", "<tr>", "<th>", "<td>"] {
        assert!(!text.contains(forbidden), "raw {forbidden} leaked: {text}");
    }
    let tbl = doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("HTML table");
    assert_eq!(tbl.rows.len(), 3);
    assert!(tbl.rows[0].header);
    assert_eq!(tbl.rows[0].cells.len(), 2);
    assert!(tbl.rows[0].cells[0].shading.is_some(), "<th> should have header shading");
    let th_bold = match &tbl.rows[0].cells[0].blocks[0] {
        Block::Paragraph(p) => p.runs.iter().any(|r| r.format.hidden != Some(true) && r.style.bold),
        _ => false,
    };
    assert!(th_bold, "<th> text should be bold");

    // Structural wrappers (`<thead>`, `<tbody>`, `<tfoot>`, `<caption>`, `<colgroup>`, `<col>`)
    let o2 = open_fixture("html-table-span.md");
    let t2 = shown_text(flow(&o2));
    for forbidden in ["<thead>", "<tbody>", "<tfoot>", "<caption>", "<colgroup>", "<col>"] {
        assert!(!t2.contains(forbidden), "{forbidden} leaked: {t2}");
    }
    assert!(t2.contains("架空テスト表キャプション"), "{t2}");
}

#[test]
fn k0188_t19_t20_html_table_colspan_rowspan_and_docx_roundtrip() {
    let o = open_fixture("html-table-span.md");
    let doc = flow(&o);
    let tbl = doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("first span table");
    assert_eq!(tbl.columns.len(), 4, "4 grid columns");
    // Row 0: caption (span 4)
    assert_eq!(tbl.rows[0].cells[0].span, 4);
    // Row 1 (thead): 列A (1), 結合見出しBC (colspan=2), 列D (1)
    assert_eq!(tbl.rows[1].cells.len(), 3);
    assert_eq!(tbl.rows[1].cells[1].span, 2);
    // Row 2: 縦結合A1-A2 (rowspan=2, Start), B1, C1, D1
    assert_eq!(tbl.rows[2].cells[0].merge, VerticalMerge::Start);
    assert_eq!(tbl.rows[2].cells.len(), 4);
    // Row 3: Continue (col 0), 複合2x2 (colspan=2, rowspan=2, Start), D2
    assert_eq!(tbl.rows[3].cells[0].merge, VerticalMerge::Continue);
    assert_eq!(tbl.rows[3].cells[0].span, 1);
    assert_eq!(tbl.rows[3].cells[1].span, 2);
    assert_eq!(tbl.rows[3].cells[1].merge, VerticalMerge::Start);
    // Row 4: A3 (col 0), Continue (span=2 for compound 2x2!), D3 (col 3)
    assert_eq!(tbl.rows[4].cells[0].merge, VerticalMerge::None);
    assert_eq!(tbl.rows[4].cells[1].span, 2);
    assert_eq!(tbl.rows[4].cells[1].merge, VerticalMerge::Continue);
    assert_eq!(tbl.rows[4].cells[2].span, 1);
    // Row 5 (tfoot): colspan=3 + 100
    assert_eq!(tbl.rows[5].cells[0].span, 3);
    assert_eq!(tbl.rows[5].cells[1].span, 1);

    // Every row's total span sums to 4.
    for (ri, r) in tbl.rows.iter().enumerate() {
        let sum: u32 = r.cells.iter().map(|c| c.span).sum();
        assert_eq!(sum, 4, "row {ri} span sum mismatch");
    }

    // Save to `.docx` and reload: `w:gridSpan` and `w:vMerge` survive!
    let docx_bytes = import_markdown_to_docx_bytes(&fixture_bytes("html-table-span.md")).unwrap();
    let pkg = ibis_formats::ibis_ooxml::Package::open(docx_bytes.clone()).unwrap();
    let doc_xml = String::from_utf8(pkg.read("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(doc_xml.contains("w:gridSpan w:val=\"2\""), "w:gridSpan missing in docx XML");
    assert!(doc_xml.contains("w:gridSpan w:val=\"3\""), "w:gridSpan=3 missing in docx XML");
    assert!(doc_xml.contains("w:vMerge w:val=\"restart\""), "w:vMerge restart missing in docx XML");
    let reloaded = ibis_formats::open(docx_bytes).unwrap();
    let r_tbl = reloaded.presentation.flow.as_ref().unwrap().body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
    assert_eq!(r_tbl.rows[3].cells[1].span, 2);
    assert_eq!(r_tbl.rows[3].cells[1].merge, VerticalMerge::Start);
    assert_eq!(r_tbl.rows[4].cells[1].span, 2);
    assert_eq!(r_tbl.rows[4].cells[1].merge, VerticalMerge::Continue);
}

#[test]
fn k0188_t21_html_table_cell_nested_inlines_and_uneven_rows() {
    let o = open_fixture("html-table-span.md");
    let doc = flow(&o);
    let tables: Vec<_> = doc.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect();
    assert!(tables.len() >= 4, "expected 3 HTML tables + 1 GFM table, got {}", tables.len());
    let t_nest = tables[1];
    assert_eq!(t_nest.columns.len(), 3);
    // Uneven row (row 2 had 1 cell) is padded cleanly to 3 columns.
    let row2_span: u32 = t_nest.rows[2].cells.iter().map(|c| c.span).sum();
    assert_eq!(row2_span, 3);
    // Cell 0 of row 1 has bold, italic, underline, MD bold, inline code.
    let mut c0_paras = Vec::new();
    collect_paragraphs(&t_nest.rows[1].cells[0].blocks, &mut c0_paras);
    let c0_runs: Vec<_> = c0_paras.iter().flat_map(|p| &p.runs).filter(|r| r.format.hidden != Some(true)).collect();
    assert!(c0_runs.iter().any(|r| r.style.bold && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("太字"))));
    assert!(c0_runs.iter().any(|r| r.style.italic && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("斜体"))));
    assert!(c0_runs.iter().any(|r| r.style.underline && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("下線"))));
    // Cell 1 has HTML link, MD link, and local Picture.
    let mut c1_paras = Vec::new();
    collect_paragraphs(&t_nest.rows[1].cells[1].blocks, &mut c1_paras);
    assert!(c1_paras.iter().flat_map(|p| &p.runs).any(|r| r.link.as_ref() == Some(&Link::Url("https://example.com/cell".into()))));
    assert!(c1_paras.iter().flat_map(|p| &p.runs).any(|r| r.link.as_ref() == Some(&Link::Url("https://example.com/md".into()))));
    assert!(c1_paras.iter().flat_map(|p| &p.runs).any(|r| matches!(r.kind, FlowRunKind::Picture { .. })));
    // Cell 2 has LineBreak, no_break, and <kbd>.
    let mut c2_paras = Vec::new();
    collect_paragraphs(&t_nest.rows[1].cells[2].blocks, &mut c2_paras);
    assert!(c2_paras.iter().flat_map(|p| &p.runs).any(|r| matches!(r.kind, FlowRunKind::LineBreak)));
    assert!(c2_paras.iter().flat_map(|p| &p.runs).any(|r| r.style.no_break));
}

#[test]
fn k0188_t22_html_table_malformed_huge_spans_unclosed_and_deep_nesting_dos() {
    let o = open_fixture("html-table-span.md");
    let tables: Vec<_> = flow(&o).body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect();
    let t_bad = tables[2];
    assert!(t_bad.columns.len() <= 100, "colspan=99999 must be clamped safely");
    assert!(t_bad.rows.len() <= 10, "rowspan=99999 must not inflate rows");

    // Unclosed `<table><tr><td>...` + 64-deep nested `<table>`
    let mut deep = String::new();
    for _ in 0..70 {
        deep.push_str("<table><tr><td>");
    }
    deep.push_str("DEEP-SAFE");
    for _ in 0..70 {
        deep.push_str("</td></tr></table>");
    }
    deep.push_str("\n\n<table><tr><td>UNCLOSED-CELL");
    let o_dos = open_markdown(deep.into_bytes()).unwrap();
    let txt = shown_text(flow(&o_dos));
    assert!(txt.contains("DEEP-SAFE"), "{txt}");
    assert!(txt.contains("UNCLOSED-CELL"), "{txt}");
}

#[test]
fn k0188_t23_gfm_pipe_table_does_not_interpret_html_colspan() {
    let o = open_fixture("html-table-span.md");
    let tables: Vec<_> = flow(&o).body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect();
    let gfm = tables.last().expect("GFM table");
    assert_eq!(gfm.columns.len(), 2);
    assert_eq!(gfm.rows[1].cells[0].span, 1, "GFM pipe table must NOT apply HTML colspan");
    assert_eq!(gfm.rows[1].cells.len(), 2);
}

// ============================================================================
// T24–T27: Formatting tags `<b>`/`<strong>`/`<i>`/`<em>`/`<u>` & `<kbd>`
// ============================================================================

#[test]
fn k0188_t24_t25_t26_t27_html_formatting_nesting_boundaries_and_kbd() {
    let o = open_fixture("html-formatting.md");
    let doc = flow(&o);
    let text = shown_text(doc);
    for forbidden in ["<b>", "</b>", "<strong>", "<i>", "<em>", "<u>", "<B ", "<span"] {
        assert!(!text.contains(forbidden), "raw tag {forbidden} leaked: {text}");
    }

    let find_run = |needle: &str| {
        all_paragraphs(doc)
            .into_iter()
            .flat_map(|p| &p.runs)
            .find(|r| r.format.hidden != Some(true) && matches!(&r.kind, FlowRunKind::Text(t) if t.contains(needle)))
            .unwrap_or_else(|| panic!("run {needle:?} not found in {text}"))
    };
    // T24 single tags
    assert!(find_run("FMT-B").style.bold);
    assert!(find_run("FMT-STRONG").style.bold);
    assert!(find_run("FMT-I").style.italic);
    assert!(find_run("FMT-EM").style.italic);
    assert!(find_run("FMT-U").style.underline);

    // T25 uppercase, attributes, triple nest, Markdown mix
    assert!(find_run("FMT-UPPER-B").style.bold);
    assert!(find_run("FMT-MIX-STRONG").style.bold);
    assert!(find_run("FMT-UPPER-EM").style.italic);
    assert!(find_run("FMT-UPPER-U").style.underline);
    assert!(find_run("FMT-SPAN-STRONG").style.bold);
    let triple = find_run("三重装飾");
    assert!(triple.style.bold && triple.style.italic && triple.style.underline, "triple nest failed");
    assert!(find_run("MD太字").style.bold);
    assert!(find_run("HTML斜体").style.italic);
    let u_link = find_run("下線リンク");
    assert!(u_link.style.underline && u_link.link.as_ref() == Some(&Link::Url("https://example.com/u".into())));
    let b_link = find_run("MDリンク");
    assert!(b_link.style.bold && b_link.link.as_ref() == Some(&Link::Url("https://example.com/m".into())));
    let mix_bi = find_run("斜体");
    assert!(mix_bi.style.italic);

    // T26 unclosed does NOT leak to next paragraph, cross-over works, 1000-deep safe
    assert!(find_run("未閉じ太字").style.bold);
    assert!(!find_run("次の通常段落").style.bold, "unclosed <b> must NOT leak into next paragraph");
    let cross = find_run("交差");
    assert!(cross.style.bold && cross.style.italic);

    let mut deep_b = String::new();
    for _ in 0..1_000 {
        deep_b.push_str("<b>");
    }
    deep_b.push_str("DEEP-1000");
    for _ in 0..1_000 {
        deep_b.push_str("</b>");
    }
    let o_deep = open_markdown(deep_b.into_bytes()).unwrap();
    assert!(shown_text(flow(&o_deep)).contains("DEEP-1000"));

    // T27 `#421` `<kbd>` non-regression + `.md` roundtrip
    let kbd = find_run("Ctrl");
    assert!(kbd.style.highlight.is_some() && kbd.style.border.is_some(), "<kbd> must keep keytop style");
    let md_out = export_presentation_to_markdown(&o.presentation).unwrap();
    assert!(md_out.contains("<kbd>Ctrl</kbd>"), "<kbd> lost on roundtrip: {md_out}");

    // T24 DOCX export keeps w:b, w:i, w:u
    let docx = import_markdown_to_docx_bytes(&fixture_bytes("html-formatting.md")).unwrap();
    let pkg = ibis_formats::ibis_ooxml::Package::open(docx).unwrap();
    let xml = String::from_utf8(pkg.read("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(xml.contains("<w:b/>") && xml.contains("<w:i/>") && xml.contains("<w:u "));
}

// ============================================================================
// T28–T30: Unknown tags, non-tags/entities/escapes/autolinks/code, `<style>`/comments
// ============================================================================

#[test]
fn k0188_t28_unknown_and_structural_tags_hidden_inner_kept() {
    let o = open_fixture("html-tags.md");
    let doc = flow(&o);
    let text = shown_text(doc);
    let txt_export = export_txt(doc);
    // Check the unknown/structural tags section (before the non-tag/code/entity section where literal `<div>` is intentional).
    let text_before_nontag = text.split("タグではない文字").next().unwrap_or(&text);
    let txt_before_nontag = txt_export.split("タグではない文字").next().unwrap_or(&txt_export);
    for raw in ["<span", "<font", "<sup", "<mark", "<small", "<foo-bar", "<div", "<center", "<details", "<summary", "<p "] {
        assert!(!text_before_nontag.contains(raw), "shown_text leaked {raw}: {text_before_nontag}");
        assert!(!txt_before_nontag.contains(raw), "export_txt leaked {raw}: {txt_before_nontag}");
    }
    for body in ["TAG-SPAN", "TAG-FONT", "TAG-SUP", "TAG-MARK", "TAG-SMALL", "TAG-CUSTOM", "TAG-DIV 行 1", "TAG-DIV 行 2", "TAG-CENTER", "TAG-SUMMARY", "TAG-DETAILS 本文", "TAG-P"] {
        assert!(text.contains(body), "shown_text lost {body}: {text}");
        assert!(txt_export.contains(body), "export_txt lost {body}: {txt_export}");
    }
    // R5 tags nested inside `<div>` / `<details>` still take effect!
    let nested = "<div class=\"wrap\">\n<b>IN-DIV-B</b> <a href=\"https://example.com/d\">IN-DIV-A</a>\n</div>\n";
    let o2 = open_markdown(nested.as_bytes().to_vec()).unwrap();
    let d2 = flow(&o2);
    assert!(all_paragraphs(d2).iter().flat_map(|p| &p.runs).any(|r| r.style.bold && matches!(&r.kind, FlowRunKind::Text(t) if t == "IN-DIV-B")));
    assert!(all_paragraphs(d2).iter().flat_map(|p| &p.runs).any(|r| r.link.as_ref() == Some(&Link::Url("https://example.com/d".into()))));
}

#[test]
fn k0188_t29_non_tags_entities_escapes_autolinks_and_code_untouched() {
    let o = open_fixture("html-tags.md");
    let text = shown_text(flow(&o));
    for must_exist in [
        "a < b", "1<2", "x <3", "5 > 3", "<=", "<-", "<<",
        "<div>", "ENTITY-DIV",
        "<div>CODE-SPAN</div>",
        "<div>FENCE-DIV</div>",
        "<https://example.com/auto>", "<someone@example.com>",
        "<div>ESCAPED-DIV</div>",
    ] {
        assert!(text.contains(must_exist), "non-tag {must_exist:?} damaged:\n{text}");
    }
    // Also indented code block + inline code `<b>CODE</b>` + fenced `<table>`
    let md = "Inline `<b>CODE</b>` here.\n\n```\n<table><tr><td>FENCE</td></tr></table>\n```\n\n    <div>INDENT</div>\n";
    let o2 = open_markdown(md.as_bytes().to_vec()).unwrap();
    let t2 = shown_text(flow(&o2));
    assert!(t2.contains("<b>CODE</b>"), "{t2}");
    assert!(t2.contains("<table><tr><td>FENCE</td></tr></table>"), "{t2}");
    assert!(t2.contains("<div>INDENT</div>"), "{t2}");
}

#[test]
fn k0188_t30_style_comment_hidden_in_txt_and_directives_preserved() {
    let o = open_fixture("style-comment.md");
    let txt = export_txt(flow(&o));
    // Outside the code section, `<style>` and `<!--` must never leak; inside the code section they remain literal.
    let before_code = txt.split("コードの中は、そのまま表示する：").next().unwrap_or(&txt);
    for hidden in ["HIDDEN-COMMENT-1", "HIDDEN-COMMENT-2", "hidden-style", "<style>", "<!--"] {
        assert!(!before_code.contains(hidden), "export_txt leaked {hidden}:\n{before_code}");
    }
    assert!(txt.contains("<style>.in-fence { color: red }</style>"), "fenced code <style> must stay literal");
    assert!(txt.contains("<!-- CODE-COMMENT -->"), "fenced code comment must stay literal");
    for n in 1..=12 {
        assert!(txt.contains(&format!("SHOWN-{n}")), "export_txt lost SHOWN-{n}");
    }
}

// ============================================================================
// T31–T33, T36: `.md` → `.md` verbatim roundtrip, locality, `guard.rs`, `.docx` save
// ============================================================================

#[test]
fn k0188_t31_unmodified_md_roundtrip_preserves_original_html_syntax() {
    let o = open_fixture("html-roundtrip.md");
    let written = export_presentation_to_markdown(&o.presentation).unwrap();
    for exact in [
        "<a href=\"https://example.com/rt\">RT-LINK</a>",
        "BR-A<br>BR-B<br/>BR-C<br />BR-D",
        "<b>RT-B</b>",
        "<strong>RT-STRONG</strong>",
        "<i>RT-I</i>",
        "<em>RT-EM</em>",
        "<u>RT-U</u>",
        "<nobr>RT-NOBR text</nobr>",
        "<span style=\"color:red\">RT-SPAN</span>",
        "<style>\n.rt { color: red }\n</style>",
        "<!-- RT-COMMENT -->",
        "<table>\n<tr><th>RT-TH-1</th><th colspan=\"2\">RT-TH-2</th></tr>\n<tr><td rowspan=\"2\">RT-TD-1</td><td>RT-TD-2</td><td>RT-TD-3</td></tr>\n<tr><td>RT-TD-4</td><td>RT-TD-5</td></tr>\n</table>",
        "<img src=\"k0188-pixel.png\" width=\"120\" height=\"60\" alt=\"RT-ALT\">",
        "<img src=\"https://images.example.test/rt.png\" width=\"100\" height=\"40\" alt=\"RT-EXT\">",
        "<div>\nRT-DIV\n</div>",
        "<a href=\"#rt-target\">RT-LIST-LINK</a>",
    ] {
        assert!(written.contains(exact), "roundtrip lost exact HTML {exact:?}:\n{written}");
    }
    assert!(!written.contains("data:image/"), "local/external <img> must NOT expand to base64:\n{written}");
    assert!(!written.contains("[RT-LINK]("), "<a> must NOT rewrite to Markdown link:\n{written}");
    assert!(!written.contains("**RT-STRONG**"), "<strong> must NOT rewrite to **:\n{written}");
    assert!(!written.contains("++RT-U++"), "<u> must NOT rewrite to ++:\n{written}");
}

#[test]
fn k0188_t32_unrelated_edit_keeps_all_other_html_byte_identical() {
    let mut o = open_fixture("html-roundtrip.md");
    let before = export_presentation_to_markdown(&o.presentation).unwrap();
    // Modify only `EDIT-ME` paragraph
    let doc = std::sync::Arc::make_mut(o.presentation.flow.as_mut().unwrap());
    for b in &mut doc.body {
        if let Block::Paragraph(p) = b {
            for r in &mut p.runs {
                if let FlowRunKind::Text(t) = &mut r.kind && t.contains("EDIT-ME") {
                    *t = t.replace("EDIT-ME", "EDIT-ME-1");
                }
            }
        }
    }
    let after = export_presentation_to_markdown(&o.presentation).unwrap();
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    assert_eq!(before_lines.len(), after_lines.len());
    let diffs: Vec<(usize, &str, &str)> = before_lines
        .iter()
        .zip(after_lines.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, *a, *b))
        .collect();
    assert_eq!(diffs.len(), 1, "expected exactly 1 changed line, got: {diffs:?}");
    assert!(diffs[0].1.contains("EDIT-ME") && diffs[0].2.contains("EDIT-ME-1"));
}

#[test]
fn k0188_t33_guard_keeps_r5_r6_rich_not_markdown_source() {
    let o = open_fixture("html-roundtrip.md");
    let doc = flow(&o);
    let source_paras: Vec<String> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) if p.style.as_deref() == Some("MarkdownSource") && p.mark_format.hidden != Some(true) => Some(p.text()),
            _ => None,
        })
        .collect();
    assert!(
        source_paras.is_empty(),
        "visible R5/R6 HTML blocks must NOT fall back to MarkdownSource raw text: {source_paras:?}"
    );
}

#[test]
fn k0188_t36_md_to_docx_preserves_formatting_links_spans_images_and_left_align() {
    for name in ["html-tags.md", "html-formatting.md", "html-table-span.md"] {
        let o = open_fixture(name);
        let rebased = std::sync::Arc::new(o.source).rebased(&o.presentation);
        let bytes = rebased.save(&o.presentation, ibis_formats::SaveOptions::default()).unwrap();
        let reopened = ibis_formats::open(bytes).unwrap();
        let doc = reopened.presentation.flow.as_ref().unwrap();
        let text = shown_text(doc);
        assert!(!text.contains("<span") && !text.contains("<table") && !text.contains("<strong>"), "{name} leaked raw tags after docx reload: {text}");
        let justified = all_paragraphs(doc)
            .into_iter()
            .any(|p| p.align == FlowAlign::Justify && p.direct.align != Some(FlowAlign::Justify));
        assert!(!justified, "{name}: reopened docx Normal must remain left-aligned");
    }
}
