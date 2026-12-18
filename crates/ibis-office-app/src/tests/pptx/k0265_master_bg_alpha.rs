// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0265 (design: `tasks/doc/test-design/K0265-pptx-master-bg-alpha.md`):
//! Semi-transparent gradient slide backgrounds and table cell fills must composite once over
//! their backdrop without double-painting (`with_fill` + `paint_gradient`), and non-opaque slide
//! backgrounds must composite over a white paper base across every presentation view (including
//! dark mode). Covers T01, T02, T04–T16 (T03 lives in `ibis-office-render::shape_view::tests`).

use std::io::Cursor;

use ibis_doc_model::{
    Alpha, Color, EmuRect, Fill, GradientPath, GradientStop, Media, MediaFormat, MediaId,
    Presentation, Rgb, Shape, ShapeId, ShapeKind, Table, TextBody, TextStyle, TileAlign, TileFlip,
};
use ibis_formats::Kind;
use ibis_ooxml::{Package, SaveOptions as OoxmlSaveOptions};

use crate::export::{Format, Options, export};
use crate::export_print::PrintColor;
use crate::pptx::ext::*;
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::k0265_t01_master_semi_transparent_linear_bg_png_rgb", t01_master_semi_transparent_linear_bg_png_rgb),
        ("pptx::k0265_t02_master_semi_transparent_linear_bg_pdf_export", t02_master_semi_transparent_linear_bg_pdf_export),
        ("pptx::k0265_t04_all_views_and_dark_mode_white_paper_base", t04_all_views_and_dark_mode_white_paper_base),
        ("pptx::k0265_t05_semi_transparent_path_gradient_bg_no_double_paint", t05_semi_transparent_path_gradient_bg_no_double_paint),
        ("pptx::k0265_t06_table_cell_semi_transparent_linear_gradient_no_double", t06_table_cell_semi_transparent_linear_gradient_no_double),
        ("pptx::k0265_t07_table_cell_semi_transparent_path_gradient_no_double", t07_table_cell_semi_transparent_path_gradient_no_double),
        ("pptx::k0265_t08_semi_transparent_solid_bg_over_white", t08_semi_transparent_solid_bg_over_white),
        ("pptx::k0265_t09_semi_transparent_picture_bg_over_white", t09_semi_transparent_picture_bg_over_white),
        ("pptx::k0265_t10_layout_bg_overrides_master_without_bleed", t10_layout_bg_overrides_master_without_bleed),
        ("pptx::k0265_t11_slide_bg_overrides_layout_and_master", t11_slide_bg_overrides_layout_and_master),
        ("pptx::k0265_t12_bg_ref_theme_semi_transparent_gradient", t12_bg_ref_theme_semi_transparent_gradient),
        ("pptx::k0265_t13_opaque_gradients_shapes_pattern_tile_non_regression", t13_opaque_gradients_shapes_pattern_tile_non_regression),
        ("pptx::k0265_t14_color_mode_and_xlsx_print_skip_non_regression", t14_color_mode_and_xlsx_print_skip_non_regression),
        ("pptx::k0265_t15_gradient_edge_cases_zero_alpha_multistop_angles", t15_gradient_edge_cases_zero_alpha_multistop_angles),
        ("pptx::k0265_t16_master_bg_roundtrip_save_preserves_inheritance", t16_master_bg_roundtrip_save_preserves_inheritance),
    ]
}

// ---------------------------------------------------------------------------
// Synthetic PPTX XML & pixel helpers
// ---------------------------------------------------------------------------

/// Exact reproduction gradient XML (`#8488C4 alpha=31000` -> `#9EA8E2 alpha=0`, `ang=5400000`).
const REPRO_MASTER_BG_XML: &str = concat!(
    r#"<p:bg><p:bgPr><a:gradFill>"#,
    r#"<a:gsLst>"#,
    r#"<a:gs pos="0"><a:srgbClr val="8488C4"><a:alpha val="31000"/></a:srgbClr></a:gs>"#,
    r#"<a:gs pos="100000"><a:srgbClr val="9EA8E2"><a:alpha val="0"/></a:srgbClr></a:gs>"#,
    r#"</a:gsLst>"#,
    r#"<a:lin ang="5400000"/>"#,
    r#"</a:gradFill></p:bgPr></p:bg>"#,
);

/// Expected single-composite of `#8488C4` at `31%` over `#FFFFFF`: `(217, 218, 237)`.
const EXPECTED_TOP_RGB: [u8; 3] = [217, 218, 237];
/// Double-painted bug value (`52.39%` over `#FFFFFF`): `(191, 193, 224)`.
const DOUBLE_PAINT_BUG_RGB: [u8; 3] = [191, 193, 224];
const WHITE_RGB: [u8; 3] = [255, 255, 255];

fn replace_or_insert_bg(xml: &str, bg_xml: Option<&str>) -> String {
    let stripped = if let Some(start) = xml.find("<p:bg>")
        && let Some(end_rel) = xml[start..].find("</p:bg>")
    {
        format!("{}{}", &xml[..start], &xml[start + end_rel + "</p:bg>".len()..])
    } else {
        xml.to_string()
    };
    let Some(bg_xml) = bg_xml else { return stripped };
    if let Some(pos) = stripped.find("<p:spTree>") {
        format!("{}{}{}", &stripped[..pos], bg_xml, &stripped[pos..])
    } else {
        panic!("missing <p:spTree> in XML");
    }
}

/// Remove placeholder shapes from `slide1.xml` so background pixels are unobstructed across the slide.
fn strip_slide_shapes(xml: &str) -> String {
    let Some(sp_start) = xml.find("<p:spTree>") else { return xml.to_string() };
    let Some(sp_end) = xml.find("</p:spTree>") else { return xml.to_string() };
    let empty_tree = concat!(
        r#"<p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
        r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
        r#"</p:spTree>"#,
    );
    format!("{}{}{}", &xml[..sp_start], empty_tree, &xml[sp_end + "</p:spTree>".len()..])
}

/// Build a blank PPTX with optional `<p:bg>...</p:bg>` on master, layout, and slide (empty slide shapes).
fn build_pptx_with_bgs(
    master_bg: Option<&str>,
    layout_bg: Option<&str>,
    slide_bg: Option<&str>,
    theme_bg_styles: Option<&str>,
) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Presentation).expect("blank pptx");
    let mut pkg = Package::open(blank).expect("open blank pptx");

    let master_xml = String::from_utf8(pkg.read("ppt/slideMasters/slideMaster1.xml").unwrap()).unwrap();
    let master_xml = replace_or_insert_bg(&master_xml, master_bg);
    pkg.set_bytes("ppt/slideMasters/slideMaster1.xml", master_xml.into_bytes());

    let layout_xml = String::from_utf8(pkg.read("ppt/slideLayouts/slideLayout1.xml").unwrap()).unwrap();
    let layout_xml = replace_or_insert_bg(&layout_xml, layout_bg);
    pkg.set_bytes("ppt/slideLayouts/slideLayout1.xml", layout_xml.into_bytes());

    let slide_xml = String::from_utf8(pkg.read("ppt/slides/slide1.xml").unwrap()).unwrap();
    let slide_xml = strip_slide_shapes(&replace_or_insert_bg(&slide_xml, slide_bg));
    pkg.set_bytes("ppt/slides/slide1.xml", slide_xml.into_bytes());

    if let Some(bg_styles) = theme_bg_styles {
        let theme_xml = String::from_utf8(pkg.read("ppt/theme/theme1.xml").unwrap()).unwrap();
        let start = theme_xml.find("<a:bgFillStyleLst>").expect("bgFillStyleLst start");
        let end = theme_xml.find("</a:bgFillStyleLst>").expect("bgFillStyleLst end") + "</a:bgFillStyleLst>".len();
        let updated = format!("{}<a:bgFillStyleLst>{}</a:bgFillStyleLst>{}", &theme_xml[..start], bg_styles, &theme_xml[end..]);
        pkg.set_bytes("ppt/theme/theme1.xml", updated.into_bytes());
    }

    pkg.save(OoxmlSaveOptions::default()).expect("save synthetic pptx")
}

fn make_solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("encode png");
    out.into_inner()
}

fn export_options(name: &str, format: Format, out_dir: std::path::PathBuf, color: PrintColor) -> Options {
    Options {
        format,
        out_dir,
        name: name.to_string(),
        width: 960,
        dpi: 0,
        slides: vec![1],
        layout: false,
        file_name: Some(format!("{name}.pptx")),
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: false,
        markup_view: Default::default(),
        color,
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
    }
}

fn export_slide1_png_pres(pres: Presentation, tag: &str, color: PrintColor) -> image::RgbaImage {
    let out_dir = crate::test_support::private_dir(&format!("k0265_png_{tag}"));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let opts = export_options(tag, Format::Png, out_dir.clone(), color);
    export(pres, &opts).expect("export slide PNG");
    let single = out_dir.join(format!("{tag}.png"));
    let paged = out_dir.join(format!("{tag}-01.png"));
    let path = if single.exists() { single } else { paged };
    image::open(&path).unwrap_or_else(|e| panic!("open PNG {}: {e}", path.display())).to_rgba8()
}

fn export_slide1_png(pptx_bytes: &[u8], tag: &str) -> image::RgbaImage {
    let pres = ibis_formats::read(pptx_bytes).expect("read pptx");
    export_slide1_png_pres(pres, tag, PrintColor::Color)
}

pub(super) fn export_slide1_pdf_bytes_pres(pres: Presentation, tag: &str) -> Vec<u8> {
    export_slide1_pdf_bytes_with_color(pres, tag, PrintColor::Color)
}

fn export_slide1_pdf_bytes_with_color(pres: Presentation, tag: &str, color: PrintColor) -> Vec<u8> {
    let out_dir = crate::test_support::private_dir(&format!("k0265_pdf_{tag}"));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let opts = export_options(tag, Format::Pdf, out_dir.clone(), color);
    export(pres, &opts).expect("export slide PDF");
    std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read exported PDF")
}

fn open_scenario_pptx(pptx_bytes: &[u8], name: &str) -> Scenario {
    let dir = crate::test_support::private_dir(&format!("k0265_sc_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.pptx"));
    std::fs::write(&path, pptx_bytes).unwrap();
    Scenario::open(path.to_str().unwrap())
}

/// Rasterize page 1 of a PDF to RGBA pixels: prefers `pdftoppm` (independent Poppler rasterizer)
/// when installed, and falls back to ibisOffice's own PDF reader + PNG export so it runs on every OS.
fn rasterize_pdf_page1(pdf_bytes: &[u8], tag: &str) -> image::RgbaImage {
    let dir = crate::test_support::private_dir(&format!("k0265_pdfrast_{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pdf_path = dir.join("in.pdf");
    std::fs::write(&pdf_path, pdf_bytes).unwrap();
    let prefix = dir.join("page");
    let poppler = std::process::Command::new("pdftoppm")
        .args(["-png", "-r", "96", "-f", "1", "-l", "1"])
        .arg(&pdf_path)
        .arg(&prefix)
        .output();
    if let Ok(out) = poppler
        && out.status.success()
    {
        for suffix in ["-1.png", "-01.png"] {
            let p = dir.join(format!("page{suffix}"));
            if p.exists() {
                return image::open(&p).expect("open pdftoppm png").to_rgba8();
            }
        }
    }
    let pdf_pres = ibis_formats::read(pdf_bytes).expect("read exported PDF via ibis-pdf");
    export_slide1_png_pres(pdf_pres, &format!("{tag}_pdf_fallback"), PrintColor::Color)
}

/// Count PDF shading (`sh`) operators across page 1's raw content stream(s).
fn count_pdf_sh_operators_page1(pdf_bytes: &[u8]) -> usize {
    use ibis_office_pdf::ibis_pdf::container::PdfContainer;
    use ibis_office_pdf::ibis_pdf::cos::CosObj;
    let mut container = PdfContainer::from_bytes(pdf_bytes.to_vec()).expect("valid PDF");
    let pages = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let page_id = pages[0].object_id;
    let Ok(page_obj) = container.resolve(page_id) else { return 0 };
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
    text.split_whitespace().filter(|tok| *tok == "sh").count()
}

fn rgb_at(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let p = img.get_pixel(x.min(img.width() - 1), y.min(img.height() - 1));
    [p[0], p[1], p[2]]
}

/// Average RGB over a 3x3 pixel patch centered at `(cx, cy)` to avoid single-pixel rasterizer AA jitter.
fn rgb_avg_3x3(img: &image::RgbaImage, cx: u32, cy: u32) -> [u8; 3] {
    let mut sum = [0u32; 3];
    let mut n = 0u32;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let x = (cx as i32 + dx).clamp(0, img.width() as i32 - 1) as u32;
            let y = (cy as i32 + dy).clamp(0, img.height() as i32 - 1) as u32;
            let p = rgb_at(img, x, y);
            sum[0] += p[0] as u32;
            sum[1] += p[1] as u32;
            sum[2] += p[2] as u32;
            n += 1;
        }
    }
    [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
}

/// Map logical `slide_layout()` coordinates to physical pixels in `img` captured from a 1200x800 `Scenario` window.
fn slide_sample_points(s: &mut Scenario, img: &image::RgbaImage) -> (u32, u32, u32, u32) {
    let sx = img.width() as f32 / 1200.0;
    let sy = img.height() as f32 / 800.0;
    s.with(|e, _| {
        let layout = e.slide_layout().expect("slide layout");
        let size = e.presentation().size_of(e.slide());
        let ox = f32::from(layout.origin.x);
        let oy = f32::from(layout.origin.y);
        let w = f32::from(layout.to_px(size.width));
        let h = f32::from(layout.to_px(size.height));
        (
            ((ox + w * 0.5) * sx) as u32,
            ((oy + 4.0) * sy) as u32,
            ((oy + h * 0.5) * sy) as u32,
            ((oy + h - 4.0) * sy) as u32,
        )
    })
}

fn assert_rgb_near(actual: [u8; 3], expected: [u8; 3], tol: u8, label: &str) {
    let diff = [
        actual[0].abs_diff(expected[0]),
        actual[1].abs_diff(expected[1]),
        actual[2].abs_diff(expected[2]),
    ];
    assert!(
        diff[0] <= tol && diff[1] <= tol && diff[2] <= tol,
        "{label}: actual RGB({},{},{}) vs expected RGB({},{},{}) (tol ±{tol}, diff={diff:?})",
        actual[0], actual[1], actual[2], expected[0], expected[1], expected[2]
    );
}

fn composite_over_white(rgb: [u8; 3], alpha: f32) -> [u8; 3] {
    let ch = |c: u8| ((c as f32 * alpha) + (255.0 * (1.0 - alpha))).round().clamp(0.0, 255.0) as u8;
    [ch(rgb[0]), ch(rgb[1]), ch(rgb[2])]
}

fn color_alpha(rgb: u32, ooxml_alpha: i64) -> Color {
    Color::opaque(Rgb(rgb)).with_alpha(Alpha::from_ooxml(ooxml_alpha))
}

fn blank_presentation_with_bg(background: Fill) -> Presentation {
    let mut pres = ibis_formats::blank(Kind::Presentation);
    pres.slides[0].shapes.clear();
    pres.slides[0].background = background;
    pres
}

// ---------------------------------------------------------------------------
// T01: Reproduction PPTX -> PNG export RGB matches single composite
// ---------------------------------------------------------------------------

fn t01_master_semi_transparent_linear_bg_png_rgb() {
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), None, None, None);
    let img = export_slide1_png(&pptx, "t01");
    let cx = img.width() / 2;
    let top = rgb_at(&img, cx, 2);
    let mid = rgb_at(&img, cx, img.height() / 2);
    let bot = rgb_at(&img, cx, img.height() - 2);

    assert_ne!(top, DOUBLE_PAINT_BUG_RGB, "T01: top pixel must not be double-painted (191,193,224)");
    assert_rgb_near(top, EXPECTED_TOP_RGB, 2, "T01 PNG top");
    // Midpoint (~50%): average RGB (#9198D3) at ~15.5% over white -> ~(238, 239, 248)
    let expected_mid = composite_over_white([0x91, 0x98, 0xD3], 0.155);
    assert_rgb_near(mid, expected_mid, 4, "T01 PNG middle");
    assert_rgb_near(bot, WHITE_RGB, 1, "T01 PNG bottom");
}

// ---------------------------------------------------------------------------
// T02: Reproduction PPTX -> PDF vector export stream & rasterized RGB
// ---------------------------------------------------------------------------

fn t02_master_semi_transparent_linear_bg_pdf_export() {
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), None, None, None);
    let pres = ibis_formats::read(&pptx).expect("read pptx");
    let pdf = export_slide1_pdf_bytes_pres(pres, "t02");
    assert!(pdf.starts_with(b"%PDF-"), "T02: exported bytes must be a valid PDF");

    let sh_ops = count_pdf_sh_operators_page1(&pdf);
    assert_eq!(sh_ops, 0, "T02: PDF page 1 must not emit a duplicate `sh` shading Quad alongside band paths");

    let img = rasterize_pdf_page1(&pdf, "t02");
    let cx = img.width() / 2;
    let top = rgb_at(&img, cx, 3);
    let bot = rgb_at(&img, cx, img.height() - 3);
    assert_rgb_near(top, EXPECTED_TOP_RGB, 2, "T02 PDF raster top");
    assert_rgb_near(bot, WHITE_RGB, 1, "T02 PDF raster bottom");
}

// ---------------------------------------------------------------------------
// T04: All views (Edit, Thumbnail, Grid, Slideshow, Master, Notes) + Dark Mode
// ---------------------------------------------------------------------------

fn t04_all_views_and_dark_mode_white_paper_base() {
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), None, None, None);

    for dark in [false, true] {
        let mode_label = if dark { "dark" } else { "light" };
        let mut s = open_scenario_pptx(&pptx, &format!("t04_{mode_label}"));
        s.size(1200.0, 800.0);
        if dark {
            s.update(|_, window, cx| gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, Some(window), cx));
            s.settle();
        }
        // 1. Edit canvas: sample slide top & bottom via slide_layout() scaled to capture DPI
        let img = s.first_frame();
        let (x, y_top, _, y_bot) = slide_sample_points(&mut s, &img);
        let top = rgb_at(&img, x, y_top);
        let bot = rgb_at(&img, x, y_bot);
        assert_rgb_near(top, EXPECTED_TOP_RGB, 3, &format!("T04 edit canvas ({mode_label}) top"));
        assert_rgb_near(bot, WHITE_RGB, 2, &format!("T04 edit canvas ({mode_label}) bottom (no dark bleed)"));

        // 2. Thumbnail card: left sidebar thumbnail area should also contain bright white bottom (no dark bleed)
        let sx = img.width() as f32 / 1200.0;
        let sy = img.height() as f32 / 800.0;
        let tx0 = (20.0 * sx) as u32;
        let tx1 = (180.0 * sx) as u32;
        let ty0 = (120.0 * sy) as u32;
        let ty1 = (300.0 * sy) as u32;
        let thumb_has_white = (tx0..tx1).step_by(2).any(|tx| {
            (ty0..ty1).step_by(2).any(|ty| {
                let p = rgb_at(&img, tx, ty);
                p[0] >= 250 && p[1] >= 250 && p[2] >= 250
            })
        });
        assert!(thumb_has_white, "T04 thumbnail ({mode_label}): slide thumbnail must have white paper bottom");

        // 3. Slide sorter / Grid view renders cleanly without dark bleed
        s.menu("pptx.grid-view");
        s.settle();
        let grid_img = s.first_frame();
        let grid_has_top = (40..grid_img.width().saturating_sub(40)).step_by(4).any(|gx| {
            (100..grid_img.height().saturating_sub(60)).step_by(4).any(|gy| {
                let p = rgb_at(&grid_img, gx, gy);
                p[0].abs_diff(EXPECTED_TOP_RGB[0]) <= 5
                    && p[1].abs_diff(EXPECTED_TOP_RGB[1]) <= 5
                    && p[2].abs_diff(EXPECTED_TOP_RGB[2]) <= 5
            })
        });
        assert!(grid_has_top, "T04 grid view ({mode_label}): slide card must render single-composited gradient");
        s.menu("pptx.normal-view");
        s.settle();

        // 4. Master view & Notes Page view render single-composited gradient without dark bleed
        s.menu("pptx.master-view");
        s.settle();
        let master_img = s.first_frame();
        let master_has_top = (40..master_img.width().saturating_sub(40)).step_by(4).any(|mx| {
            (100..master_img.height().saturating_sub(60)).step_by(4).any(|my| {
                let p = rgb_at(&master_img, mx, my);
                p[0].abs_diff(EXPECTED_TOP_RGB[0]) <= 5
                    && p[1].abs_diff(EXPECTED_TOP_RGB[1]) <= 5
                    && p[2].abs_diff(EXPECTED_TOP_RGB[2]) <= 5
            })
        });
        assert!(master_has_top, "T04 master view ({mode_label}): slide master must render single-composited gradient");
        s.menu("pptx.master-view");
        s.settle();

        s.menu("pptx.notes-page-view");
        s.settle();
        let notes_img = s.first_frame();
        let notes_has_top = (40..notes_img.width().saturating_sub(40)).step_by(4).any(|nx| {
            (100..notes_img.height().saturating_sub(60)).step_by(4).any(|ny| {
                let p = rgb_at(&notes_img, nx, ny);
                p[0].abs_diff(EXPECTED_TOP_RGB[0]) <= 5
                    && p[1].abs_diff(EXPECTED_TOP_RGB[1]) <= 5
                    && p[2].abs_diff(EXPECTED_TOP_RGB[2]) <= 5
            })
        });
        assert!(notes_has_top, "T04 notes page view ({mode_label}): slide preview must render single-composited gradient");
        s.menu("pptx.normal-view");
        s.settle();

        // 5. Slideshow view: sample top & bottom of full-screen slide
        s.update(|e, w, cx| e.start_slideshow(w, cx));
        s.settle();
        let show_img = s.first_frame();
        let show_cx = show_img.width() / 2;
        // Find top and bottom non-black rows of the centered 16:9 slide in slideshow
        let first_slide_y = (0..show_img.height()).find(|&y| {
            let p = rgb_at(&show_img, show_cx, y);
            p[0] > 40 || p[1] > 40 || p[2] > 40
        }).expect("slideshow slide top");
        let last_slide_y = (0..show_img.height()).rev().find(|&y| {
            let p = rgb_at(&show_img, show_cx, y);
            p[0] > 40 || p[1] > 40 || p[2] > 40
        }).expect("slideshow slide bottom");
        assert_rgb_near(rgb_at(&show_img, show_cx, first_slide_y + 3), EXPECTED_TOP_RGB, 3, &format!("T04 slideshow ({mode_label}) top"));
        assert_rgb_near(rgb_at(&show_img, show_cx, last_slide_y.saturating_sub(3)), WHITE_RGB, 2, &format!("T04 slideshow ({mode_label}) bottom"));
        s.key("escape");
        s.settle();
    }
}

// ---------------------------------------------------------------------------
// T05: Semi-transparent Path gradient (`Fill::Path` circle & rect) -> PNG & PDF
// ---------------------------------------------------------------------------

fn t05_semi_transparent_path_gradient_bg_no_double_paint() {
    for (name, path_kind) in [("circle", GradientPath::Circle), ("rect", GradientPath::Rect)] {
        // Case A: uniform 31% alpha from center to edge -> both center and corner must be (217, 218, 237), NEVER over-composited!
        let uniform_fill = Fill::Path {
            path: path_kind,
            focus: [50_000, 50_000, 50_000, 50_000],
            stops: vec![
                GradientStop { position: 0, color: color_alpha(0x8488C4, 31_000) },
                GradientStop { position: 100_000, color: color_alpha(0x8488C4, 31_000) },
            ],
        };
        let pres_a = blank_presentation_with_bg(uniform_fill.clone());
        let png_a = export_slide1_png_pres(pres_a.clone(), &format!("t05a_{name}"), PrintColor::Color);
        assert_rgb_near(rgb_at(&png_a, 4, 4), EXPECTED_TOP_RGB, 3, &format!("T05a {name} PNG corner"));
        assert_rgb_near(rgb_at(&png_a, png_a.width() / 2, png_a.height() / 2), EXPECTED_TOP_RGB, 3, &format!("T05a {name} PNG center"));
        let pdf_a = export_slide1_pdf_bytes_pres(pres_a, &format!("t05a_{name}"));
        let pdf_img_a = rasterize_pdf_page1(&pdf_a, &format!("t05a_{name}"));
        assert_rgb_near(rgb_at(&pdf_img_a, 4, 4), EXPECTED_TOP_RGB, 3, &format!("T05a {name} PDF corner"));
        assert_rgb_near(rgb_at(&pdf_img_a, pdf_img_a.width() / 2, pdf_img_a.height() / 2), EXPECTED_TOP_RGB, 3, &format!("T05a {name} PDF center"));

        // Case B: center alpha=0 -> edge alpha=31% -> corner=(217,218,237), center=(255,255,255)
        let fade_fill = Fill::Path {
            path: path_kind,
            focus: [50_000, 50_000, 50_000, 50_000],
            stops: vec![
                GradientStop { position: 0, color: color_alpha(0x8488C4, 0) },
                GradientStop { position: 100_000, color: color_alpha(0x8488C4, 31_000) },
            ],
        };
        let pres_b = blank_presentation_with_bg(fade_fill);
        let png_b = export_slide1_png_pres(pres_b.clone(), &format!("t05b_{name}"), PrintColor::Color);
        assert_rgb_near(rgb_at(&png_b, 4, 4), EXPECTED_TOP_RGB, 3, &format!("T05b {name} PNG corner"));
        assert_rgb_near(rgb_at(&png_b, png_b.width() / 2, png_b.height() / 2), WHITE_RGB, 3, &format!("T05b {name} PNG center"));
        let pdf_b = export_slide1_pdf_bytes_pres(pres_b, &format!("t05b_{name}"));
        let pdf_img_b = rasterize_pdf_page1(&pdf_b, &format!("t05b_{name}"));
        assert_rgb_near(rgb_at(&pdf_img_b, 4, 4), EXPECTED_TOP_RGB, 3, &format!("T05b {name} PDF corner"));
        assert_rgb_near(rgb_at(&pdf_img_b, pdf_img_b.width() / 2, pdf_img_b.height() / 2), WHITE_RGB, 3, &format!("T05b {name} PDF center"));
    }
}

// ---------------------------------------------------------------------------
// T06: Twin bug — table cell semi-transparent linear gradient (PNG & PDF)
// ---------------------------------------------------------------------------

fn presentation_with_single_cell_table(cell_fill: Fill) -> Presentation {
    let mut pres = blank_presentation_with_bg(Fill::Solid(Color::opaque(Rgb::WHITE)));
    let slide_size = pres.slide_size;
    let frame = EmuRect::new(0, 0, slide_size.width, slide_size.height);
    let mut table = Table::new_grid(1, 1, slide_size.width, slide_size.height);
    table.rows[0].cells[0].borders = Default::default();
    table.rows[0].cells[0].fill = cell_fill;
    let shape = Shape::new(ShapeId(100), frame, ShapeKind::Table(Box::new(table)));
    pres.slides[0].shapes.push(shape);
    pres
}

fn t06_table_cell_semi_transparent_linear_gradient_no_double() {
    let cell_fill = Fill::Linear {
        angle: 5_400_000,
        scaled: true,
        stops: vec![
            GradientStop { position: 0, color: color_alpha(0x8488C4, 31_000) },
            GradientStop { position: 100_000, color: color_alpha(0x9EA8E2, 0) },
        ],
    };
    let pres = presentation_with_single_cell_table(cell_fill);
    let png = export_slide1_png_pres(pres.clone(), "t06", PrintColor::Color);
    let cx = png.width() / 2;
    assert_rgb_near(rgb_at(&png, cx, 6), EXPECTED_TOP_RGB, 3, "T06 table cell PNG top");
    assert_rgb_near(rgb_at(&png, cx, png.height() - 6), WHITE_RGB, 2, "T06 table cell PNG bottom");

    let pdf = export_slide1_pdf_bytes_pres(pres, "t06");
    assert_eq!(count_pdf_sh_operators_page1(&pdf), 0, "T06: table cell PDF must not emit duplicate `sh` shading");
    let pdf_img = rasterize_pdf_page1(&pdf, "t06");
    let pcx = pdf_img.width() / 2;
    assert_rgb_near(rgb_at(&pdf_img, pcx, 6), EXPECTED_TOP_RGB, 3, "T06 table cell PDF top");
    assert_rgb_near(rgb_at(&pdf_img, pcx, pdf_img.height() - 6), WHITE_RGB, 2, "T06 table cell PDF bottom");
}

// ---------------------------------------------------------------------------
// T07: Twin bug — table cell semi-transparent path gradient (PNG & PDF)
// ---------------------------------------------------------------------------

fn t07_table_cell_semi_transparent_path_gradient_no_double() {
    let cell_fill = Fill::Path {
        path: GradientPath::Rect,
        focus: [50_000, 50_000, 50_000, 50_000],
        stops: vec![
            GradientStop { position: 0, color: color_alpha(0x8488C4, 0) },
            GradientStop { position: 100_000, color: color_alpha(0x8488C4, 31_000) },
        ],
    };
    let pres = presentation_with_single_cell_table(cell_fill);
    let png = export_slide1_png_pres(pres.clone(), "t07", PrintColor::Color);
    assert_rgb_near(rgb_at(&png, 8, 8), EXPECTED_TOP_RGB, 3, "T07 table cell path PNG corner");
    assert_rgb_near(rgb_at(&png, png.width() / 2, png.height() / 2), WHITE_RGB, 3, "T07 table cell path PNG center");

    let pdf = export_slide1_pdf_bytes_pres(pres, "t07");
    let pdf_img = rasterize_pdf_page1(&pdf, "t07");
    assert_rgb_near(rgb_avg_3x3(&pdf_img, 6, 6), EXPECTED_TOP_RGB, 3, "T07 table cell path PDF corner");
    assert_rgb_near(rgb_at(&pdf_img, pdf_img.width() / 2, pdf_img.height() / 2), WHITE_RGB, 3, "T07 table cell path PDF center");
}

// ---------------------------------------------------------------------------
// T08: Semi-transparent solid background over white (PNG, PDF, Dark Mode edit)
// ---------------------------------------------------------------------------

fn t08_semi_transparent_solid_bg_over_white() {
    let solid_bg_xml = r#"<p:bg><p:bgPr><a:solidFill><a:srgbClr val="8488C4"><a:alpha val="31000"/></a:srgbClr></a:solidFill></p:bgPr></p:bg>"#;
    let pptx = build_pptx_with_bgs(Some(solid_bg_xml), None, None, None);

    let png = export_slide1_png(&pptx, "t08");
    assert_rgb_near(rgb_at(&png, png.width() / 2, png.height() / 2), EXPECTED_TOP_RGB, 2, "T08 PNG");

    let pdf = export_slide1_pdf_bytes_pres(ibis_formats::read(&pptx).unwrap(), "t08");
    let pdf_img = rasterize_pdf_page1(&pdf, "t08");
    assert_rgb_near(rgb_at(&pdf_img, pdf_img.width() / 2, pdf_img.height() / 2), EXPECTED_TOP_RGB, 2, "T08 PDF");

    // Dark mode edit canvas must still composite over white paper (not dark workspace)
    let mut s = open_scenario_pptx(&pptx, "t08_dark");
    s.size(1200.0, 800.0);
    s.update(|_, window, cx| gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, Some(window), cx));
    s.settle();
    let cap = s.first_frame();
    let (cx, _, cy, _) = slide_sample_points(&mut s, &cap);
    assert_rgb_near(rgb_at(&cap, cx, cy), EXPECTED_TOP_RGB, 3, "T08 dark mode edit canvas");
}

// ---------------------------------------------------------------------------
// T09: Semi-transparent picture background (alphaModFix & RGBA PNG) -> PNG & PDF
// ---------------------------------------------------------------------------

fn build_pptx_with_blip_bg(png_bytes: Vec<u8>, alpha_mod_fix: Option<u32>) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Presentation).expect("blank pptx");
    let mut pkg = Package::open(blank).expect("open blank pptx");
    pkg.set_bytes("ppt/media/bg.png", png_bytes);
    let rid = pkg
        .add_relationship(
            "ppt/slides/slide1.xml",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image",
            "../media/bg.png",
            false,
        )
        .expect("add bg image rel");
    let alpha_xml = alpha_mod_fix.map_or(String::new(), |a| format!(r#"<a:alphaModFix amt="{a}"/>"#));
    let bg_xml = format!(
        r#"<p:bg><p:bgPr><a:blipFill><a:blip r:embed="{rid}">{alpha_xml}</a:blip><a:stretch><a:fillRect/></a:stretch></a:blipFill></p:bgPr></p:bg>"#
    );
    let slide_xml = String::from_utf8(pkg.read("ppt/slides/slide1.xml").unwrap()).unwrap();
    let slide_xml = strip_slide_shapes(&replace_or_insert_bg(&slide_xml, Some(&bg_xml)));
    pkg.set_bytes("ppt/slides/slide1.xml", slide_xml.into_bytes());
    pkg.save(OoxmlSaveOptions::default()).expect("save blip bg pptx")
}

fn t09_semi_transparent_picture_bg_over_white() {
    // (a) Opaque #8488C4 PNG with alphaModFix="31000"
    let pptx_mod = build_pptx_with_blip_bg(make_solid_png(32, 32, [0x84, 0x88, 0xC4, 255]), Some(31_000));
    let png_mod = export_slide1_png(&pptx_mod, "t09_mod");
    assert_rgb_near(rgb_at(&png_mod, png_mod.width() / 2, png_mod.height() / 2), EXPECTED_TOP_RGB, 3, "T09a alphaModFix PNG");
    let pdf_mod = export_slide1_pdf_bytes_pres(ibis_formats::read(&pptx_mod).unwrap(), "t09_mod");
    let pdf_img_mod = rasterize_pdf_page1(&pdf_mod, "t09_mod");
    assert_rgb_near(rgb_at(&pdf_img_mod, pdf_img_mod.width() / 2, pdf_img_mod.height() / 2), EXPECTED_TOP_RGB, 3, "T09a alphaModFix PDF");

    // (b) RGBA PNG with alpha = 79/255 (~31%)
    let pptx_rgba = build_pptx_with_blip_bg(make_solid_png(32, 32, [0x84, 0x88, 0xC4, 79]), None);
    let png_rgba = export_slide1_png(&pptx_rgba, "t09_rgba");
    assert_rgb_near(rgb_at(&png_rgba, png_rgba.width() / 2, png_rgba.height() / 2), EXPECTED_TOP_RGB, 3, "T09b RGBA PNG");
    let pdf_rgba = export_slide1_pdf_bytes_pres(ibis_formats::read(&pptx_rgba).unwrap(), "t09_rgba");
    let pdf_img_rgba = rasterize_pdf_page1(&pdf_rgba, "t09_rgba");
    assert_rgb_near(rgb_at(&pdf_img_rgba, pdf_img_rgba.width() / 2, pdf_img_rgba.height() / 2), EXPECTED_TOP_RGB, 3, "T09b RGBA PDF");
}

// ---------------------------------------------------------------------------
// T10: Layout <p:bg> overrides master semi-transparent gradient without bleed
// ---------------------------------------------------------------------------

fn t10_layout_bg_overrides_master_without_bleed() {
    let red_layout_bg = concat!(
        r#"<p:bg><p:bgPr><a:gradFill><a:gsLst>"#,
        r#"<a:gs pos="0"><a:srgbClr val="C44040"><a:alpha val="31000"/></a:srgbClr></a:gs>"#,
        r#"<a:gs pos="100000"><a:srgbClr val="C44040"><a:alpha val="0"/></a:srgbClr></a:gs>"#,
        r#"</a:gsLst><a:lin ang="5400000"/></a:gradFill></p:bgPr></p:bg>"#,
    );
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), Some(red_layout_bg), None, None);
    let img = export_slide1_png(&pptx, "t10");
    let expected_red = composite_over_white([0xC4, 0x40, 0x40], 0.31);
    assert_rgb_near(rgb_at(&img, img.width() / 2, 2), expected_red, 3, "T10 layout red override top");
    assert_rgb_near(rgb_at(&img, img.width() / 2, img.height() - 2), WHITE_RGB, 2, "T10 layout red override bottom");
}

// ---------------------------------------------------------------------------
// T11: Slide <p:bg> overrides both layout and master without bleed
// ---------------------------------------------------------------------------

fn t11_slide_bg_overrides_layout_and_master() {
    let red_layout_bg = concat!(
        r#"<p:bg><p:bgPr><a:gradFill><a:gsLst>"#,
        r#"<a:gs pos="0"><a:srgbClr val="C44040"><a:alpha val="31000"/></a:srgbClr></a:gs>"#,
        r#"<a:gs pos="100000"><a:srgbClr val="C44040"><a:alpha val="0"/></a:srgbClr></a:gs>"#,
        r#"</a:gsLst><a:lin ang="5400000"/></a:gradFill></p:bgPr></p:bg>"#,
    );
    let green_slide_bg = concat!(
        r#"<p:bg><p:bgPr><a:gradFill><a:gsLst>"#,
        r#"<a:gs pos="0"><a:srgbClr val="40C440"><a:alpha val="31000"/></a:srgbClr></a:gs>"#,
        r#"<a:gs pos="100000"><a:srgbClr val="40C440"><a:alpha val="0"/></a:srgbClr></a:gs>"#,
        r#"</a:gsLst><a:lin ang="5400000"/></a:gradFill></p:bgPr></p:bg>"#,
    );
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), Some(red_layout_bg), Some(green_slide_bg), None);
    let img = export_slide1_png(&pptx, "t11");
    let expected_green = composite_over_white([0x40, 0xC4, 0x40], 0.31);
    assert_rgb_near(rgb_at(&img, img.width() / 2, 2), expected_green, 3, "T11 slide green override top");
    assert_rgb_near(rgb_at(&img, img.width() / 2, img.height() - 2), WHITE_RGB, 2, "T11 slide green override bottom");
}

// ---------------------------------------------------------------------------
// T12: <p:bgRef idx="1002"> theme bgFillStyleLst semi-transparent gradient
// ---------------------------------------------------------------------------

fn t12_bg_ref_theme_semi_transparent_gradient() {
    let bg_styles = concat!(
        r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
        r#"<a:gradFill><a:gsLst>"#,
        r#"<a:gs pos="0"><a:srgbClr val="8488C4"><a:alpha val="31000"/></a:srgbClr></a:gs>"#,
        r#"<a:gs pos="100000"><a:srgbClr val="9EA8E2"><a:alpha val="0"/></a:srgbClr></a:gs>"#,
        r#"</a:gsLst><a:lin ang="5400000"/></a:gradFill>"#,
        r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
    );
    let bg_ref_xml = r#"<p:bg><p:bgRef idx="1002"><a:schemeClr val="bg1"/></p:bgRef></p:bg>"#;
    let pptx = build_pptx_with_bgs(Some(bg_ref_xml), None, None, Some(bg_styles));
    let img = export_slide1_png(&pptx, "t12");
    assert_rgb_near(rgb_at(&img, img.width() / 2, 2), EXPECTED_TOP_RGB, 2, "T12 bgRef top");
    assert_rgb_near(rgb_at(&img, img.width() / 2, img.height() - 2), WHITE_RGB, 2, "T12 bgRef bottom");
}

// ---------------------------------------------------------------------------
// T13: Non-regression — opaque 2-stop/3-stop/path gradients, auto_shape, pattern, tile image
// ---------------------------------------------------------------------------

fn t13_opaque_gradients_shapes_pattern_tile_non_regression() {
    // 1. Opaque 3-stop linear gradient (red -> green -> blue)
    let lin3 = Fill::Linear {
        angle: 5_400_000,
        scaled: true,
        stops: vec![
            GradientStop { position: 0, color: Color::opaque(Rgb(0xFF0000)) },
            GradientStop { position: 50_000, color: Color::opaque(Rgb(0x00FF00)) },
            GradientStop { position: 100_000, color: Color::opaque(Rgb(0x0000FF)) },
        ],
    };
    let img = export_slide1_png_pres(blank_presentation_with_bg(lin3), "t13_lin3", PrintColor::Color);
    let cx = img.width() / 2;
    assert_rgb_near(rgb_at(&img, cx, 2), [255, 0, 0], 4, "T13 opaque 3-stop top red");
    assert_rgb_near(rgb_at(&img, cx, img.height() / 2), [0, 255, 0], 6, "T13 opaque 3-stop mid green");
    assert_rgb_near(rgb_at(&img, cx, img.height() - 2), [0, 0, 255], 4, "T13 opaque 3-stop bottom blue");

    // 2. Opaque path gradient (center red -> corner blue)
    let path_opaque = Fill::Path {
        path: GradientPath::Rect,
        focus: [50_000, 50_000, 50_000, 50_000],
        stops: vec![
            GradientStop { position: 0, color: Color::opaque(Rgb(0xFF0000)) },
            GradientStop { position: 100_000, color: Color::opaque(Rgb(0x0000FF)) },
        ],
    };
    let img_p = export_slide1_png_pres(blank_presentation_with_bg(path_opaque), "t13_path", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_p, img_p.width() / 2, img_p.height() / 2), [255, 0, 0], 6, "T13 opaque path center red");
    assert_rgb_near(rgb_at(&img_p, 2, 2), [0, 0, 255], 6, "T13 opaque path corner blue");

    // 3. Semi-transparent gradient on an auto_shape over white slide
    let mut pres_sh = blank_presentation_with_bg(Fill::Solid(Color::opaque(Rgb::WHITE)));
    let sz = pres_sh.slide_size;
    let mut auto = ibis_doc_model::AutoShape::text_box(
        Fill::Linear {
            angle: 5_400_000,
            scaled: true,
            stops: vec![
                GradientStop { position: 0, color: color_alpha(0x8488C4, 31_000) },
                GradientStop { position: 100_000, color: color_alpha(0x9EA8E2, 0) },
            ],
        },
        TextBody::plain("", TextStyle::default()),
    );
    auto.stroke = None;
    pres_sh.slides[0].shapes.push(Shape::new(ShapeId(101), EmuRect::new(0, 0, sz.width, sz.height), ShapeKind::Auto(auto)));
    let img_sh = export_slide1_png_pres(pres_sh, "t13_shape", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_sh, img_sh.width() / 2, 4), EXPECTED_TOP_RGB, 3, "T13 auto_shape gradient top");

    // 4. Pattern fill background (`pct50` draws distinct black/white dots when cell*scale >= 1.0,
    // or a 50% grey blend RGB(128,128,128) when downscaled below 1px per cell in `paint_pattern`).
    let pat = Fill::Pattern {
        preset: "pct50".into(),
        foreground: Color::opaque(Rgb(0x000000)),
        background: Color::opaque(Rgb(0xFFFFFF)),
    };
    let img_pat = export_slide1_png_pres(blank_presentation_with_bg(pat), "t13_pat", PrintColor::Color);
    let has_dots = img_pat.pixels().any(|p| p[0] < 100) && img_pat.pixels().any(|p| p[0] > 200);
    let center_pat = rgb_at(&img_pat, img_pat.width() / 2, img_pat.height() / 2);
    let is_mid_grey = center_pat[0].abs_diff(128) <= 8 && center_pat[1].abs_diff(128) <= 8 && center_pat[2].abs_diff(128) <= 8;
    assert!(
        has_dots || is_mid_grey,
        "T13 pattern background must render pct50 dots or 50% grey blend, got center={center_pat:?}"
    );

    // 5. TileImage background
    let mut pres_tile = blank_presentation_with_bg(Fill::None);
    let mid = MediaId(9001);
    pres_tile.media.push(Media {
        id: mid,
        format: MediaFormat::Png,
        data: std::sync::Arc::from(make_solid_png(16, 16, [0x44, 0x88, 0xCC, 255])),
    });
    pres_tile.slides[0].background = Fill::TileImage {
        media: mid,
        tx: 0,
        ty: 0,
        sx: 100_000,
        sy: 100_000,
        flip: TileFlip::None,
        align: TileAlign::TopLeft,
    };
    let img_tile = export_slide1_png_pres(pres_tile, "t13_tile", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_tile, img_tile.width() / 2, img_tile.height() / 2), [0x44, 0x88, 0xCC], 3, "T13 tile image");
}

// ---------------------------------------------------------------------------
// T14: ColorMode (Grayscale / HighContrast) & XLSX print white-skip non-regression
// ---------------------------------------------------------------------------

fn t14_color_mode_and_xlsx_print_skip_non_regression() {
    let pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), None, None, None);

    // 1. Screen ColorMode::Grayscale: #8488C4 luma = 142; 31% over white -> 220 (1x composite, not double-painted!)
    let mut s = open_scenario_pptx(&pptx, "t14_modes");
    s.size(1200.0, 800.0);
    s.update(|e, _, cx| {
        e.resources.color_mode = crate::render::shape_view::ColorMode::Grayscale;
        cx.notify();
    });
    s.settle();
    let img_g = s.first_frame();
    let (x, y_top, _, y_bot) = slide_sample_points(&mut s, &img_g);
    let top_g = rgb_at(&img_g, x, y_top);
    assert!(
        top_g[0].abs_diff(top_g[1]) <= 1 && top_g[1].abs_diff(top_g[2]) <= 1,
        "T14 screen Grayscale top must be neutral grey, got {top_g:?}"
    );
    let expected_gray = composite_over_white([142, 142, 142], 0.31);
    assert_rgb_near(top_g, expected_gray, 3, "T14 screen Grayscale 1x composite top (not double-painted)");
    assert_rgb_near(rgb_at(&img_g, x, y_bot), WHITE_RGB, 2, "T14 screen Grayscale bottom");

    // 2. Screen ColorMode::HighContrast: neutral monochrome
    s.update(|e, _, cx| {
        e.resources.color_mode = crate::render::shape_view::ColorMode::HighContrast;
        cx.notify();
    });
    s.settle();
    let img_hc = s.first_frame();
    let top_hc = rgb_at(&img_hc, x, y_top);
    assert!(
        top_hc[0] == top_hc[1] && top_hc[1] == top_hc[2],
        "T14 screen HighContrast top must be monochrome, got {top_hc:?}"
    );

    // 3. PDF export PrintColor::Gray & PrintColor::BlackWhite
    let pdf_g = export_slide1_pdf_bytes_with_color(ibis_formats::read(&pptx).unwrap(), "t14_pdf_gray", PrintColor::Gray);
    let pdf_img_g = rasterize_pdf_page1(&pdf_g, "t14_pdf_gray");
    let pdf_top_g = rgb_at(&pdf_img_g, pdf_img_g.width() / 2, 3);
    assert!(
        pdf_top_g[0].abs_diff(pdf_top_g[1]) <= 2 && pdf_top_g[1].abs_diff(pdf_top_g[2]) <= 2,
        "T14 PDF Gray top must be neutral grey, got {pdf_top_g:?}"
    );
    assert_rgb_near(pdf_top_g, expected_gray, 4, "T14 PDF Gray 1x composite top");

    let pdf_bw = export_slide1_pdf_bytes_with_color(ibis_formats::read(&pptx).unwrap(), "t14_pdf_bw", PrintColor::BlackWhite);
    let pdf_img_bw = rasterize_pdf_page1(&pdf_bw, "t14_pdf_bw");
    let pdf_top_bw = rgb_at(&pdf_img_bw, pdf_img_bw.width() / 2, 3);
    assert!(
        pdf_top_bw[0].abs_diff(pdf_top_bw[1]) <= 2 && pdf_top_bw[1].abs_diff(pdf_top_bw[2]) <= 2,
        "T14 PDF BlackWhite top must be monochrome, got {pdf_top_bw:?}"
    );

    // Drop the presentation scenario before opening the workbook scenario (Scenario::ONE_AT_A_TIME).
    drop(s);

    // 4. XLSX print white-skip (`shape_view.rs:4843`): white-bg slide containing a Sheet with `res.print = true`
    let mut s_wb = Scenario::new_document(Kind::Workbook);
    s_wb.update(|e, _, _| {
        e.resources.print = true;
        let sheet_slide = e.slide().clone();
        assert!(sheet_slide.shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Sheet(_))), "workbook slide has Sheet");
        let mut backdrop = crate::render::shape_view::slide_backdrop(&sheet_slide, 1.0, &e.resources);
        use gpui_kit::Styled as _;
        assert!(
            backdrop.style().background.is_none(),
            "T14: printed XLSX sheet slide with opaque white bg must keep skipping its white background Quad"
        );
        e.resources.print = false;
    });
}

// ---------------------------------------------------------------------------
// T15: Edge cases — all alpha=0, 3-stop mid semi-transparent, angles 0/180/270, TileLinear
// ---------------------------------------------------------------------------

fn t15_gradient_edge_cases_zero_alpha_multistop_angles() {
    // 1. All stops alpha=0 -> pure white everywhere
    let clear = Fill::Linear {
        angle: 5_400_000,
        scaled: true,
        stops: vec![
            GradientStop { position: 0, color: color_alpha(0x8488C4, 0) },
            GradientStop { position: 100_000, color: color_alpha(0x9EA8E2, 0) },
        ],
    };
    let img0 = export_slide1_png_pres(blank_presentation_with_bg(clear), "t15_zero", PrintColor::Color);
    assert_rgb_near(rgb_at(&img0, img0.width() / 2, 2), WHITE_RGB, 1, "T15 all-zero top");
    assert_rgb_near(rgb_at(&img0, img0.width() / 2, img0.height() / 2), WHITE_RGB, 1, "T15 all-zero mid");
    assert_rgb_near(rgb_at(&img0, img0.width() / 2, img0.height() - 2), WHITE_RGB, 1, "T15 all-zero bottom");

    // 2. 3-stop: 0% opaque red, 50% #8488C4 alpha=31%, 100% opaque blue -> midpoint is single-composited (217,218,237)
    let mid_semi = Fill::Linear {
        angle: 5_400_000,
        scaled: true,
        stops: vec![
            GradientStop { position: 0, color: Color::opaque(Rgb(0xFF0000)) },
            GradientStop { position: 50_000, color: color_alpha(0x8488C4, 31_000) },
            GradientStop { position: 100_000, color: Color::opaque(Rgb(0x0000FF)) },
        ],
    };
    let img3 = export_slide1_png_pres(blank_presentation_with_bg(mid_semi), "t15_mid3", PrintColor::Color);
    let cx = img3.width() / 2;
    assert_rgb_near(rgb_at(&img3, cx, 2), [255, 0, 0], 4, "T15 3-stop top red");
    assert_rgb_near(rgb_at(&img3, cx, img3.height() / 2), EXPECTED_TOP_RGB, 5, "T15 3-stop mid 31% single composite");
    assert_rgb_near(rgb_at(&img3, cx, img3.height() - 2), [0, 0, 255], 4, "T15 3-stop bottom blue");

    // 3. Angles 0° (left->right), 180° (right->left), 270° (bottom->top)
    let make_ang = |ang: i32| Fill::Linear {
        angle: ang,
        scaled: true,
        stops: vec![
            GradientStop { position: 0, color: color_alpha(0x8488C4, 31_000) },
            GradientStop { position: 100_000, color: color_alpha(0x9EA8E2, 0) },
        ],
    };
    let img_0 = export_slide1_png_pres(blank_presentation_with_bg(make_ang(0)), "t15_ang0", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_0, 2, img_0.height() / 2), EXPECTED_TOP_RGB, 3, "T15 ang=0 left");
    assert_rgb_near(rgb_at(&img_0, img_0.width() - 2, img_0.height() / 2), WHITE_RGB, 2, "T15 ang=0 right");

    let img_180 = export_slide1_png_pres(blank_presentation_with_bg(make_ang(10_800_000)), "t15_ang180", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_180, img_180.width() - 2, img_180.height() / 2), EXPECTED_TOP_RGB, 3, "T15 ang=180 right");
    assert_rgb_near(rgb_at(&img_180, 2, img_180.height() / 2), WHITE_RGB, 2, "T15 ang=180 left");

    let img_270 = export_slide1_png_pres(blank_presentation_with_bg(make_ang(16_200_000)), "t15_ang270", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_270, img_270.width() / 2, img_270.height() - 2), EXPECTED_TOP_RGB, 3, "T15 ang=270 bottom");
    assert_rgb_near(rgb_at(&img_270, img_270.width() / 2, 2), WHITE_RGB, 2, "T15 ang=270 top");

    // 4. TileLinear with semi-transparent stops -> single composite without double-paint
    let tile_lin = Fill::TileLinear {
        angle: 5_400_000,
        scaled: false,
        stops: vec![
            GradientStop { position: 0, color: color_alpha(0x8488C4, 31_000) },
            GradientStop { position: 100_000, color: color_alpha(0x9EA8E2, 0) },
        ],
        tile: [0, 0, 0, 0],
        flip: TileFlip::None,
    };
    let img_tl = export_slide1_png_pres(blank_presentation_with_bg(tile_lin), "t15_tilelin", PrintColor::Color);
    assert_rgb_near(rgb_at(&img_tl, img_tl.width() / 2, 2), EXPECTED_TOP_RGB, 3, "T15 TileLinear top");
    assert_rgb_near(rgb_at(&img_tl, img_tl.width() / 2, img_tl.height() - 2), WHITE_RGB, 2, "T15 TileLinear bottom");
}

// ---------------------------------------------------------------------------
// T16: Save roundtrip — unmodified & text-edited saves preserve master <p:bg> inheritance
// ---------------------------------------------------------------------------

fn t16_master_bg_roundtrip_save_preserves_inheritance() {
    let orig_pptx = build_pptx_with_bgs(Some(REPRO_MASTER_BG_XML), None, None, None);

    // 1. Unmodified save -> slide1.xml still has no <p:bg>, reopened PNG matches (217,218,237)
    let opened = ibis_formats::open(orig_pptx.clone()).expect("open orig pptx");
    let saved_unmodified = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save unmodified");
    let pkg1 = Package::open(saved_unmodified.clone()).expect("open unmodified zip");
    let slide1_xml = String::from_utf8(pkg1.read("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(!slide1_xml.contains("<p:bg"), "T16: unmodified save must not duplicate <p:bg> onto slide1.xml");
    let img1 = export_slide1_png(&saved_unmodified, "t16_unmodified");
    assert_rgb_near(rgb_at(&img1, img1.width() / 2, 2), EXPECTED_TOP_RGB, 2, "T16 unmodified save top");

    // 2. Text-edited save -> slide1.xml still has no <p:bg>, reopened PNG still matches (217,218,237)
    let mut opened2 = ibis_formats::open(orig_pptx).expect("reopen orig pptx");
    opened2.presentation.slides[0].shapes.push(Shape::new(
        ShapeId(9002),
        EmuRect::new(4_000_000, 3_000_000, 3_000_000, 800_000),
        ShapeKind::TextBox(TextBody::plain("K0265 edited text", TextStyle::default())),
    ));
    let saved_edited = opened2.source.save(&opened2.presentation, ibis_formats::SaveOptions::default()).expect("save edited");
    let pkg2 = Package::open(saved_edited.clone()).expect("open edited zip");
    let slide1_xml2 = String::from_utf8(pkg2.read("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(!slide1_xml2.contains("<p:bg"), "T16: edited save must not duplicate <p:bg> onto slide1.xml");
    let img2 = export_slide1_png(&saved_edited, "t16_edited");
    assert_rgb_near(rgb_at(&img2, img2.width() / 2, 2), EXPECTED_TOP_RGB, 2, "T16 edited save top");
    assert_rgb_near(rgb_at(&img2, img2.width() / 2, img2.height() - 2), WHITE_RGB, 1, "T16 edited save bottom");
}
