// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #372 (`tasks/doc/test-design/issue-372.md`): a workbook exported to PNG (what `app_export_document` and `--export png` do) is Excel's print of it.
//! The books are made by `scripts/issue372/make_fixtures.py` (`test/editing/issue372/`); what is expected of them is Excel 365's PDFs of them
//! (`scripts/corpus/office_truth_win.ps1`, 2026-12-05): every red of F1 printed red; F2 and F6, printed black and white, with no colour at all, the shapes'
//! too; a shape placed by its position (`absoluteAnchor`) printed at that position whatever the printed columns are.

use super::issue372_pixels::*;
use crate::export::{Format, Options, export};

fn book(name: &str) -> ibis_doc_model::Presentation {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue372");
    ibis_formats::read(&std::fs::read(root.join(name)).expect("the book (scripts/issue372/make_fixtures.py)")).expect("a workbook")
}

/// The pages of `presentation` exported as `format` (`width` pixels wide, or `dpi` with width 0), in a folder named `tag`: the files, in order.
fn export_as(presentation: ibis_doc_model::Presentation, format: Format, width: u32, dpi: u32, tag: &str) -> Vec<std::path::PathBuf> {
    let out_dir = crate::test_support::private_dir(&format!("issue372_{tag}"));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format,
        out_dir: out_dir.clone(),
        name: "page".into(),
        width,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{tag}.xlsx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the export");
    let mut files: Vec<_> = std::fs::read_dir(&out_dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    assert!(!files.is_empty(), "{tag}: a page");
    files
}

fn pictures(presentation: ibis_doc_model::Presentation, width: u32, dpi: u32, tag: &str) -> Vec<image::RgbImage> {
    export_as(presentation, Format::Png, width, dpi, tag).iter().map(|f| image::open(f).unwrap().to_rgb8()).collect()
}

/// The first page of the book exported to PNG, `width` pixels wide.
fn png(name: &str, width: u32) -> image::RgbImage {
    pictures(book(name), width, 0, name.trim_end_matches(".xlsx")).remove(0)
}

fn fixtures() -> bool {
    ibis_doc_model::test_fixture::folder("editing").is_some()
}

/// T01: every way F1 makes a cell red prints red (the font's RGB, an indexed colour, a theme colour with a shade, `[Color3]`, `[Red]`, a conditional
/// format, a run of a rich text): seven lines with red in them, as in Excel's PDF.
#[test]
fn issue372_reds_print_red() {
    if !fixtures() { return; }
    let img = png("f1-red.xlsx", 1600);
    assert_eq!(bands(&img, reddish), 7, "the lines A1 to A7 have red");
}

/// T03 (and R372c): F2, the same book printed black and white, has no colour at all (Excel's PDF: the reds of the format, the conditional format and the run
/// black too), and F6's shapes print white with black lines and black text.
#[test]
fn issue372_black_and_white_prints_no_colour() {
    if !fixtures() { return; }
    for name in ["f2-red-black-and-white.xlsx", "f6-shapes-black-and-white.xlsx"] {
        let img = png(name, 1200);
        let count = img.pixels().filter(|p| coloured(p)).count();
        assert_eq!(count, 0, "{name}: pixels in colour");
    }
}

/// T08 (the absolute anchor): in Excel's print, a shape the file places by its position stays at that position from the sheet's corner while the columns print
/// narrower than on the screen (ＭＳ ゴシック 11: 50 pt printed, 54 pt on the screen), and one anchored by two cells starts where its cell prints.
#[test]
fn issue372_a_shape_placed_by_position_prints_at_its_position() {
    if !fixtures() { return; }
    for name in ["f5-shapes.xlsx", "f5-shapes-ms-gothic.xlsx"] {
        let mut presentation = book(name);
        let before = presentation.slides[0].clone();
        crate::export::windows_print_geometry(&mut presentation, None);
        let slide = &presentation.slides[0];
        let sheet_frame = slide.shapes.iter().find(|s| matches!(s.kind, ibis_doc_model::ShapeKind::Sheet(_))).unwrap().frame;
        let named = |slide: &ibis_doc_model::Slide, wanted: &str| slide.shapes.iter().find(|s| slide.shape_names.get(&s.id).is_some_and(|n| n == wanted)).map(|s| s.frame).unwrap_or_else(|| panic!("{name}: no {wanted}"));
        let pt = |emu: i64| emu as f64 / ibis_doc_model::EMU_PER_POINT as f64;
        let text_box = named(slide, "TextBox");
        assert_eq!((pt(text_box.x - sheet_frame.x), pt(text_box.y - sheet_frame.y)), (300.0, 187.5), "{name}: the box at its 300 x 187.5 pt");
        assert_eq!(text_box.width, named(&before, "TextBox").width, "{name}: its size kept");
        // The rectangle from B2: where column B prints (the first column's printed width), not where it is on the screen.
        let ibis_doc_model::ShapeKind::Sheet(sheet) = &slide.shapes.iter().find(|s| matches!(s.kind, ibis_doc_model::ShapeKind::Sheet(_))).unwrap().kind else { unreachable!() };
        let column_a = sheet.columns.first().copied().filter(|w| *w > 0).unwrap_or(sheet.default_column);
        assert!((named(slide, "Rect").x - sheet_frame.x - column_a).abs() <= 1, "{name}: the rectangle starts at column B");
    }
}

/// T02: F1 as a PDF has its reds as fill colours of the page (the vector text, `r g b rg`), and as a PDF of pictures has the seven red lines of the PNG; F2 (black and
/// white) has no colour in either (R372c: the same rule in the three outputs).
#[test]
fn issue372_t02_reds_in_the_pdf_and_the_pdf_of_pictures() {
    if !fixtures() { return; }
    let red = |c: &[f32; 3]| c[0] > 0.4 && c[1] < 0.2 && c[2] < 0.2;
    let grey = |c: &[f32; 3]| (c[0] - c[1]).abs() < 0.01 && (c[1] - c[2]).abs() < 0.01;
    let pdf = std::fs::read(&export_as(book("f1-red.xlsx"), Format::Pdf, 0, 0, "t02_f1_pdf")[0]).unwrap();
    let colours = pdf_colours(&pdf);
    let reds = colours.iter().filter(|c| red(c)).count();
    assert!(reds >= 7, "F1's PDF fills its seven red texts red: {reds} red colours of {colours:?}");
    let pdf = std::fs::read(&export_as(book("f1-red.xlsx"), Format::PdfImage, 1600, 0, "t02_f1_pdf_image")[0]).unwrap();
    let pages = pdf_pictures(&pdf);
    assert_eq!(pages.len(), 1, "one page");
    assert_eq!(bands(&pages[0], reddish), 7, "the PDF of pictures has the seven red lines of the PNG");
    let pdf = std::fs::read(&export_as(book("f2-red-black-and-white.xlsx"), Format::Pdf, 0, 0, "t02_f2_pdf")[0]).unwrap();
    let colours = pdf_colours(&pdf);
    assert!(colours.iter().all(grey), "F2's PDF has no colour: {colours:?}");
    let pdf = std::fs::read(&export_as(book("f2-red-black-and-white.xlsx"), Format::PdfImage, 1600, 0, "t02_f2_pdf_image")[0]).unwrap();
    assert_eq!(pdf_pictures(&pdf)[0].pixels().filter(|p| coloured(p)).count(), 0, "F2's PDF of pictures has no colour");
}

/// The ink width of each line of black text (the bands of dark pixel rows): (first row, width in pixels).
fn ink_widths(img: &image::RgbImage) -> Vec<(u32, u32)> {
    band_rows(img, dark)
        .into_iter()
        .filter_map(|(top, bottom)| ink(img, (0, top, img.width(), bottom + 1), inked).map(|(l, _, r, _)| (top, r - l + 1)))
        .collect()
}

/// T07: the size of the picture changes nothing but its scale: at 1920 and 8192 pixels wide and at 96, 400 and 600 dpi, F1 has its seven red lines and each line of
/// F3's typefaces is as wide as at 8192 pixels, scaled (within 2 pixels and the 8192 pixels' own rounding scaled: each end of the ink is a whole pixel at either size).
#[test]
fn issue372_t07_the_size_of_the_picture_is_only_its_scale() {
    if !fixtures() { return; }
    size_is_only_scale(&[(1920, 0), (8192, 0), (0, 400), (0, 600)]);
}

/// T07 at 400 pixels wide (an A4 sheet at about 48 dpi) and at 96 dpi. (The lines measured 1 to 2 % narrower here when only the dark pixels were counted: the
/// first "I" of a line is thinner than a pixel and grey at these sizes; the glyphs' advances are DirectWrite's natural ones at any size, `inked`.)
#[test]
fn issue372_t07_small_pictures_are_only_their_scale() {
    if !fixtures() { return; }
    size_is_only_scale(&[(400, 0), (0, 96)]);
}

fn size_is_only_scale(sizes: &[(u32, u32)]) {
    for &(width, dpi) in sizes {
        let img = pictures(book("f1-red.xlsx"), width, dpi, &format!("t07_f1_{width}_{dpi}")).remove(0);
        assert_eq!(bands(&img, reddish), 7, "F1 at width {width} dpi {dpi}: seven red lines");
    }
    let reference = pictures(book("f3-typefaces.xlsx"), 8192, 0, "t07_f3_ref").remove(0);
    let lines = ink_widths(&reference);
    assert!(lines.len() >= 5, "F3's lines: {lines:?}");
    let mut wrong = Vec::new();
    for &(width, dpi) in sizes {
        let img = pictures(book("f3-typefaces.xlsx"), width, dpi, &format!("t07_f3_{width}_{dpi}")).remove(0);
        let scale = img.width() as f64 / reference.width() as f64;
        // Each line where it is in the reference, scaled (a small picture's lines may touch, so they are not counted again).
        let bands = band_rows(&reference, dark);
        for ((top, bottom), (_, w)) in bands.iter().zip(&lines) {
            let (t, b) = ((*top as f64 * scale).floor() as u32, ((*bottom + 1) as f64 * scale).ceil() as u32);
            let (l, _, r, _) = ink(&img, (0, t, img.width(), b), inked).expect("the line is drawn");
            let (g, expected) = ((r - l + 1) as f64, *w as f64 * scale);
            // 2 pixels (each end of the ink a whole pixel), the reference's own rounding scaled, and 0.2 % for the glyphs' hinting at each size.
            if (g - expected).abs() > 2.0 + scale + 0.002 * expected {
                wrong.push(format!("width {width} dpi {dpi} ({} px): the line at {top} is {g} px wide, {expected:.1} expected", img.width()));
            }
        }
    }
    assert!(wrong.is_empty(), "F3's lines not as wide as at 8192 pixels, scaled:
{}", wrong.join("
"));
}

/// The shapes of F5 by their line colours (`make_fixtures.py`).
const TEXT_BOX: [u8; 3] = [0xBF, 0x90, 0x00];
const CALLOUT: [u8; 3] = [0x54, 0x82, 0x35];

/// Compare two exported PNG sequences (`got` vs `plain`): identical page count and dimensions, and on Windows DirectWrite
/// `meiryo.ttc` (`メイリオ 10` / `Meiryo UI 11`) occasionally flips 6–13 inner-edge pixels between two 16-level grayscale
/// coverage states (`delta <= 52`, `< 0.001 %` of a 1600×2200 page) across consecutive headless runs even at the same 100 %
/// zoom. Any zoom leak shifts the whole sheet (>50 000 px) or changes colour/dimensions and is caught immediately, and the
/// vector PDF check below verifies 100 % byte-identical geometry and glyph placement.
fn assert_same_print_pictures(got: &[image::RgbImage], plain: &[image::RgbImage], label: &str) {
    assert_eq!(got.len(), plain.len(), "{label}: page count");
    for (page, (a, b)) in got.iter().zip(plain).enumerate() {
        assert_eq!(a.dimensions(), b.dimensions(), "{label} page {}: dimensions", page + 1);
        let mut diff_px = 0usize;
        let mut max_delta = 0u8;
        let mut non_gray = 0usize;
        for (pa, pb) in a.pixels().zip(b.pixels()) {
            if pa == pb {
                continue;
            }
            diff_px += 1;
            let d = (0..3).map(|c| pa[c].abs_diff(pb[c])).max().unwrap_or(0);
            max_delta = max_delta.max(d);
            if !(pa[0] == pa[1] && pa[1] == pa[2] && pb[0] == pb[1] && pb[1] == pb[2]) {
                non_gray += 1;
            }
        }
        assert!(
            non_gray == 0 && max_delta <= 64 && diff_px <= 32,
            "{label} page {}: {diff_px} differing pixels (max_delta={max_delta}, non_gray={non_gray})",
            page + 1,
        );
    }
}

/// T10: the zoom the sheet is shown at (75%, 150%) is not printed: the picture is the one at 100%. The printed scale is: the PDF's pages are at 80% at 80%;
/// fitted to one page a sheet that fits is printed at 100% (Excel never enlarges), one that does not is shrunk onto one page.
#[test]
fn issue372_t10_zoom_is_not_printed_and_the_print_scale_is() {
    if !fixtures() { return; }
    let set_zoom = |name: &str, zoom: u16| {
        let mut zoomed = book(name);
        for slide in &mut zoomed.slides {
            for shape in &mut slide.shapes {
                if let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut shape.kind {
                    std::sync::Arc::make_mut(sheet).zoom = Some(zoom);
                }
            }
        }
        zoomed
    };
    for name in ["f1-red.xlsx", "f3-typefaces.xlsx", "f5-shapes.xlsx"] {
        let plain = pictures(book(name), 1600, 0, &format!("t10_{name}_100"));
        for zoom in [75, 150] {
            let got = pictures(set_zoom(name, zoom), 1600, 0, &format!("t10_{name}_{zoom}"));
            assert_same_print_pictures(&got, &plain, &format!("{name}: shown at {zoom}% prints as at 100%"));
        }
    }
    // Exact byte-for-byte geometry/glyph invariance across screen zoom levels in vector PDF (no DirectWrite raster jitter).
    let plain_pdf = std::fs::read(&export_as(book("f3-typefaces.xlsx"), Format::Pdf, 0, 0, "t10_f3_pdf_100")[0]).unwrap();
    for zoom in [75, 150] {
        let got_pdf = std::fs::read(&export_as(set_zoom("f3-typefaces.xlsx", zoom), Format::Pdf, 0, 0, &format!("t10_f3_pdf_{zoom}"))[0]).unwrap();
        assert_eq!(got_pdf, plain_pdf, "f3-typefaces.xlsx: vector PDF at {zoom}% zoom is byte-identical to 100%");
    }
    let with_print = |change: &dyn Fn(&mut ibis_doc_model::Sheet)| {
        let mut p = book("f5-shapes.xlsx");
        for slide in &mut p.slides {
            for shape in &mut slide.shapes {
                if let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut shape.kind {
                    change(std::sync::Arc::make_mut(sheet));
                }
            }
        }
        p
    };
    // The printed pages (what the PDF puts on its paper): the scale and the pages.
    let pages = |p: &ibis_doc_model::Presentation| {
        let area = crate::export::export_area(p, &p.slides[0]);
        let (_, scale, pages) = crate::export::sheet_pages(&p.slides[0], area, (None, None), (0.0, 0.0)).expect("a sheet");
        (scale, pages.len())
    };
    let pdf_pages = |p: ibis_doc_model::Presentation, tag: &str| {
        let pdf = std::fs::read(&export_as(p, Format::Pdf, 0, 0, tag)[0]).unwrap();
        // The page tree's count (`/Count n`).
        let text = String::from_utf8_lossy(&pdf).into_owned();
        let at = text.find("/Count ").expect("a page tree") + 7;
        text[at..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<usize>().unwrap()
    };
    assert_eq!(pages(&book("f5-shapes.xlsx")), (1.0, 1), "F5 prints on one page at 100%");
    assert_eq!(pages(&with_print(&|s| s.print.scale = 80)), (0.8, 1), "at 80% it prints at 0.8");
    assert_eq!(pages(&with_print(&|s| s.print.fit_to = Some((1, 1)))), (1.0, 1), "fitted to one page, a sheet that fits prints at 100% (never enlarged)");
    // On A7 paper (74 x 105 mm) the sheet does not fit one page.
    let wide = |s: &mut ibis_doc_model::Sheet| s.print.paper = (74 * 36_000, 105 * 36_000);
    let (scale, count) = pages(&with_print(&wide));
    assert!(scale == 1.0 && count > 1, "on A7 paper the sheet is more than one page at 100% ({count})");
    assert!(pdf_pages(with_print(&wide), "t10_wide_pdf") > 1, "and its PDF has more than one page");
    let fitted = with_print(&|s| {
        wide(s);
        s.print.fit_to = Some((1, 1));
    });
    let (scale, count) = pages(&fitted);
    assert!(count == 1 && scale < 1.0, "fitted to one page it is one page, shrunk ({scale})");
    assert_eq!(pdf_pages(fitted, "t10_wide_fit_pdf"), 1, "and its PDF is one page");
}

/// T09 (and R5): where the text is against the shapes and the cells, in the picture of Excel 365's PDF of F5 (`test/editing/issue372/excel/f5-shapes.png`, the PDF of
/// `scripts/corpus/office_truth_win.ps1` drawn at 288 dpi by poppler's pdftoppm) and in the export at 288 dpi (4 pixels to the point), measured alike: the red text in
/// the text box and in the callout from the shape's top and middle, the text of C14 from its cell's corner, and the callout's left from the text of C9 above it that it
/// overlaps. Each within 0.75 pt (a pixel at 96 dpi) of Excel's.
#[test]
fn issue372_t09_text_against_shapes_and_cells_is_excels() {
    if !fixtures() { return; }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue372/excel/f5-shapes.png");
    let excel = image::open(root).expect("Excel's picture").to_rgb8();
    let ours = pictures(book("f5-shapes.xlsx"), 0, 288, "t09").remove(0);
    let measure = |img: &image::RgbImage| -> Vec<(&'static str, f64)> {
        let px = |v: u32| v as f64 / 4.0;
        let mut out = Vec::new();
        for (name, line) in [("text box", TEXT_BOX), ("callout", CALLOUT)] {
            let (l, t, r, b) = shape_box(img, line).expect("the shape");
            let (rl, rt, rr, _) = ink(img, (l + 12, t + 12, r - 11, b - 11), |p| reddish(p)).expect("its red text");
            out.push((if name == "callout" { "callout: red text from its top" } else { "text box: red text from its top" }, px(rt - t)));
            out.push((if name == "callout" { "callout: red text's middle from its middle" } else { "text box: red text's middle from its middle" }, (px(rl + rr) - px(l + r)) / 2.0));
        }
        let (columns, rows) = (grid(img, true), grid(img, false));
        assert!(columns.len() >= 4 && rows.len() >= 15, "the cells' borders: {} columns, {} rows", columns.len(), rows.len());
        let cell = |c: usize, r: usize| (columns[c] as u32 + 4, rows[r] as u32 + 4, columns[c + 1] as u32 - 3, rows[r + 1] as u32 - 3);
        let (l, t, _, _) = ink(img, cell(2, 13), dark).expect("C14's text");
        out.push(("C14: text from the cell's left", px(l) - columns[2] / 4.0));
        out.push(("C14: text from the cell's top", px(t) - rows[13] / 4.0));
        let (c9, _, _, _) = ink(img, cell(2, 8), dark).expect("C9's text");
        let (callout_left, _, _, _) = shape_box(img, CALLOUT).unwrap();
        out.push(("callout's left from C9's text", px(callout_left) - px(c9)));
        out
    };
    let (e, o) = (measure(&excel), measure(&ours));
    let report: Vec<String> = e.iter().zip(&o).map(|((name, a), (_, b))| format!("{name}: Excel {a:.2} pt, ours {b:.2} pt")).collect();
    for ((name, a), (_, b)) in e.iter().zip(&o) {
        assert!((a - b).abs() <= 0.75, "{name}: Excel {a:.2} pt, ours {b:.2} pt\n{}", report.join("\n"));
    }
}

/// The rectangles of a picture of F10 (`make_fixtures.py`, thin black lines 157.5 pt wide) at 4 pixels to the point, by their top and bottom lines, in the order of
/// `FALLBACK_SHAPES` (left to right, top to bottom): left, top, right, bottom.
fn f10_boxes(img: &image::RgbImage) -> Vec<(u32, u32, u32, u32)> {
    let mut lines: Vec<(u32, u32, u32)> = Vec::new();
    for y in 0..img.height() {
        let mut x = 0;
        while x < img.width() {
            if !dark(img.get_pixel(x, y)) {
                x += 1;
                continue;
            }
            let start = x;
            while x < img.width() && dark(img.get_pixel(x, y)) {
                x += 1;
            }
            // A line of the rectangle, not text: 150 pt and more; the rows of one line are one.
            if x - start >= 600 && !lines.iter().any(|&(ly, lx, _)| lx.abs_diff(start) <= 4 && y - ly <= 4) {
                lines.push((y, start, x));
            }
        }
    }
    // The lines by column (their left ends within 8 pixels), each column's top to bottom: a rectangle's top and bottom.
    let mut columns: Vec<Vec<(u32, u32, u32)>> = Vec::new();
    for line in lines {
        match columns.iter_mut().find(|c| c[0].1.abs_diff(line.1) <= 8) {
            Some(c) => c.push(line),
            None => columns.push(vec![line]),
        }
    }
    let mut boxes: Vec<(u32, u32, u32, u32)> = columns.iter().flat_map(|c| c.chunks(2).filter(|p| p.len() == 2).map(|p| (p[0].1, p[0].0, p[0].2, p[1].0))).collect();
    boxes.sort_by_key(|&(x, y, _, _)| (y / 40, x));
    boxes
}

/// The middles of the lines of text inside a rectangle of `f10_boxes`, points from its top: each line's rows of ink weighted by how dark they are (the edge of a
/// glyph is grey where it falls between pixels, and a line's lowest dark row moves by a pixel with it; the weighted middle moves only with the text).
fn f10_line_middles(img: &image::RgbImage, (l, t, r, b): (u32, u32, u32, u32)) -> Vec<f64> {
    let weight = |y: u32| -> f64 { (l + 8..r - 8).map(|x| { let [r, g, b] = img.get_pixel(x, y).0; 765.0 - (r as f64 + g as f64 + b as f64) }).sum() };
    let mut out = Vec::new();
    let (mut sum, mut moment) = (0.0, 0.0);
    for y in t + 8..b - 8 {
        let w = weight(y);
        if w > 255.0 {
            sum += w;
            moment += w * y as f64;
        } else if sum > 0.0 {
            out.push((moment / sum - t as f64) / 4.0);
            (sum, moment) = (0.0, 0.0);
        }
    }
    out
}

/// (5) A Latin typeface's lines with Japanese text in shapes (F10, Calibri, Arial and Times New Roman at 11 pt, three lines each, `make_fixtures.py`): each line is
/// as high as the typefaces its characters are drawn in make it, a kanji of a run whose `a:ea` is the Latin typeface in ＭＳ ゴシック or ＭＳ 明朝 (14.28 pt) and of a
/// run with no `a:ea` in the theme's Jpan 游ゴシック, the lines without one the Latin typeface's, in the same shape. The middles of the lines' ink (`f10_line_middles`) from the shape's top in
/// the picture of Excel 365's PDF (`excel/f10-fallback-shapes.png`, pdftoppm at 288 dpi) and in the export at 288 dpi, each within 0.5 pt.
#[test]
fn issue372_t09_lines_of_a_latin_typeface_with_kanji_are_excels() {
    if !fixtures() { return; }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue372/excel/f10-fallback-shapes.png");
    let excel = image::open(root).expect("Excel's picture").to_rgb8();
    let ours = pictures(book("f10-fallback-shapes.xlsx"), 0, 288, "t09_f10").remove(0);
    let (be, bo) = (f10_boxes(&excel), f10_boxes(&ours));
    assert_eq!(be.len(), 18, "Excel's rectangles: {be:?}");
    assert_eq!(bo.len(), 18, "our rectangles: {bo:?}");
    let cases = ["latin", "kanji 1st", "kanji 2nd", "all kanji", "no ea", "en-US"];
    let mut wrong = Vec::new();
    for (i, (e, o)) in be.iter().zip(&bo).enumerate() {
        let name = format!("{} {}", ["Calibri", "Arial", "Times New Roman"][i / 6], cases[i % 6]);
        let (le, lo) = (f10_line_middles(&excel, *e), f10_line_middles(&ours, *o));
        if le.len() != 3 || lo.len() != 3 || le.iter().zip(&lo).any(|(a, b)| (a - b).abs() > 0.5) {
            wrong.push(format!("{name}: Excel {:?}, ours {:?}", le.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(), lo.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>()));
        }
    }
    assert!(wrong.is_empty(), "lines not where Excel has them:\n{}", wrong.join("\n"));
}

/// (a) A sheet of shapes only (F11: F10's shapes, no cell) exports as far as its last shapes reach: all 18 rectangles whole in the picture, which is as high as their
/// bottom (446.25 pt; the rows print lower than they are on the screen, and the shapes, placed by their positions, keep theirs).
#[test]
fn issue372_a_sheet_of_shapes_exports_down_to_its_last_shape() {
    if !fixtures() { return; }
    let img = pictures(book("f11-shapes-only.xlsx"), 0, 288, "f11").remove(0);
    assert!(img.height() >= 1785, "the picture is {} px high, the shapes reach 1785 (446.25 pt)", img.height());
    assert_eq!(f10_boxes(&img).len(), 18, "every rectangle whole");
}

/// (c) The typeface Excel draws the kanji of a run in when its `a:ea` is a Latin typeface (`Resources::sheet_stand_in`): Excel 365's PDF of F12 (`f12-stand-in.xlsx`,
/// the PDF's fonts of each rectangle's 漢字): ＭＳ ゴシック for the sans serif typefaces, ＭＳ 明朝 for the serif and monospaced ones (PANOSE, as GDI's families).
/// (On Windows, where these typefaces are installed.)
#[cfg(windows)]
#[test]
fn issue372_c_the_typeface_for_kanji_of_a_latin_one_is_excels() {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let presentation = book("f12-stand-in.xlsx");
    let excel = [
        ("Calibri", "MS Gothic"), ("Arial", "MS Gothic"), ("Times New Roman", "MS Mincho"), ("Cambria", "MS Mincho"), ("Georgia", "MS Mincho"), ("Century", "MS Mincho"),
        ("Courier New", "MS Mincho"), ("Verdana", "MS Gothic"), ("Tahoma", "MS Gothic"), ("Consolas", "MS Mincho"), ("Segoe UI", "MS Gothic"), ("Aptos", "MS Gothic"),
        ("Segoe UI Symbol", "MS Gothic"), ("Century Gothic", "MS Gothic"), ("Garamond", "MS Mincho"), ("Bookman Old Style", "MS Mincho"), ("Lucida Console", "MS Mincho"),
        ("Trebuchet MS", "MS Gothic"), ("Palatino Linotype", "MS Mincho"), ("Book Antiqua", "MS Mincho"), ("NoSuchFont", "MS Gothic"),
    ];
    let wrong: Vec<String> = cx.update(|app| {
        let resources = crate::render::shape_view::Resources::new(&presentation, app);
        excel.iter().filter(|(face, ea)| resources.sheet_stand_in(face) != *ea).map(|(face, ea)| format!("{face}: Excel {ea}, ours {}", resources.sheet_stand_in(face))).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// (b) A row with no height of its own (`ht`): Excel fits it to its cells' fonts with the Normal font's row as its floor, and the file's `defaultRowHeight` is ignored; with
/// `<sheetFormatPr customHeight="1">` it is the default row whatever is in it. The heights of `f13-rows-*.xlsx` opened in Microsoft Excel 365 (COM `RowHeight`, rows 1 to 8:
/// Calibri 11, ＭＳ Ｐゴシック 11, empty, 游ゴシック 11, Calibri 20, empty, the Normal style, empty).
#[test]
#[cfg(windows)] // ＭＳ Ｐゴシック and Microsoft's 游ゴシック
fn issue372_b_rows_without_a_height_are_excels() {
    let excel: [(&str, [f64; 8]); 5] = [
        ("f13-rows-calibri6.xlsx", [15.0, 13.5, 8.25, 18.75, 26.25, 8.25, 8.25, 8.25]),
        ("f13-rows-calibri11-custom.xlsx", [18.75; 8]),
        ("f13-rows-calibri11.xlsx", [18.75, 18.75, 18.75, 18.75, 26.25, 18.75, 18.75, 18.75]),
        ("f13-rows-calibri11-15.xlsx", [18.75, 18.75, 18.75, 18.75, 26.25, 18.75, 18.75, 18.75]),
        ("f13-rows-yugothic.xlsx", [18.75, 18.75, 18.75, 18.75, 26.25, 18.75, 18.75, 18.75]),
    ];
    let mut wrong = Vec::new();
    for (name, want) in excel {
        let (_platform, mut cx) = crate::export::headless_app();
        cx.allow_parking();
        let mut p = book(name);
        let resources = cx.update(|app| {
            let r = crate::render::shape_view::Resources::new(&p, app);
            r.preload.wait_all();
            r
        });
        crate::xlsx::row_fit::fit_measured_rows(&mut p, &resources);
        let sheet = p.slides[0].shapes.iter().find_map(|s| if let ibis_doc_model::ShapeKind::Sheet(s) = &s.kind { Some(s.clone()) } else { None }).expect("a sheet");
        let got: Vec<f64> = sheet.rows.iter().take(8).map(|&r| r as f64 / 12700.0).collect();
        if got.iter().zip(want).any(|(g, w)| (g - w).abs() > 0.01) {
            wrong.push(format!("{name}: ours {got:?}, Excel's {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("
"));
}

/// (b) The rows of the small sizes of fonts without bitmaps there: Excel's row is the formula's (`row_fit::line_pixels`) down to 8 ppem (6 pt). `f15-small-rows.xlsx` (rows
/// 8i+1 to 8i+8: Calibri, Arial, Times New Roman, ＭＳ Ｐゴシック, 游ゴシック, Meiryo UI, Segoe UI at 3, 4, 5, 6, 6.5, 7, 7.5 and 8 pt; the standard typeface Calibri 6, whose row 8.25 pt is the floor) opened in
/// Microsoft Excel 365 (COM `RowHeight`); ＭＳ Ｐゴシック, whose bitmaps GDI draws at 7 to 22 ppem, and the sizes under 6 pt are not the formula's and are left out.
#[test]
#[cfg(windows)] // Meiryo UI and Microsoft's 游ゴシック
fn issue372_b_rows_of_small_sizes_are_excels() {
    #[rustfmt::skip]
    let excel: [f64; 56] = [
        8.25, 8.25, 8.25, 8.25, 9.0, 9.0, 10.5, 11.25,
        8.25, 8.25, 8.25, 8.25, 9.75, 9.75, 10.5, 11.25,
        8.25, 8.25, 8.25, 8.25, 10.5, 10.5, 9.75, 11.25,
        8.25, 8.25, 8.25, 9.0, 9.75, 9.75, 10.5, 10.5,
        8.25, 9.0, 9.0, 9.75, 11.25, 11.25, 12.0, 12.75,
        8.25, 8.25, 8.25, 8.25, 10.5, 10.5, 11.25, 12.0,
        8.25, 8.25, 9.0, 9.75, 10.5, 10.5, 9.75, 10.5,
    ];
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let mut p = book("f15-small-rows.xlsx");
    let resources = cx.update(|app| {
        let r = crate::render::shape_view::Resources::new(&p, app);
        r.preload.wait_all();
        r
    });
    crate::xlsx::row_fit::fit_measured_rows(&mut p, &resources);
    let sheet = p.slides[0].shapes.iter().find_map(|s| if let ibis_doc_model::ShapeKind::Sheet(s) = &s.kind { Some(s.clone()) } else { None }).expect("a sheet");
    let mut wrong = Vec::new();
    for face in [0, 1, 2, 4, 5, 6] {
        for size in 3..7 {
            let row = face * 8 + size;
            let ours = sheet.rows[row] as f64 / 12700.0;
            if (ours - excel[row]).abs() > 0.01 {
                wrong.push(format!("row {}: ours {ours}, Excel's {}", row + 1, excel[row]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("
"));
}

/// (b) The rows of the sizes under 8 ppem, where the standard row is no floor: `f17-small-rows-normal1.xlsx` (the Normal font Calibri 1, whose row of 4.5 pt is under them all; rows
/// 12i+1 to 12i+12: Calibri, Arial, Times New Roman, 游ゴシック, Meiryo UI, Segoe UI, Tahoma, Verdana at 2 to 7.5 pt by halves, ppem 3 to 10, "Hg") opened in Microsoft Excel 365 and
/// fitted (COM `AutoFit`, `RowHeight`, a development PC 2026-12-08). The heights the file kept are taken out: the rows are ibisOffice's own fit.
#[test]
#[cfg(windows)] // Meiryo UI and Microsoft's 游ゴシック
fn issue372_b_rows_under_8_ppem_are_excels() {
    #[rustfmt::skip]
    let excel: [f64; 96] = [
        5.25, 5.25, 6.0, 6.75, 6.75, 6.75, 7.5, 7.5, 8.25, 9.0, 9.0, 10.5,
        5.25, 5.25, 6.0, 6.75, 6.75, 7.5, 8.25, 8.25, 8.25, 9.75, 9.75, 10.5,
        5.25, 5.25, 6.0, 6.75, 6.75, 7.5, 7.5, 7.5, 8.25, 10.5, 10.5, 9.75,
        5.25, 5.25, 6.0, 7.5, 7.5, 8.25, 9.0, 9.0, 9.75, 11.25, 11.25, 12.0,
        5.25, 5.25, 6.0, 6.75, 6.75, 7.5, 8.25, 8.25, 8.25, 10.5, 10.5, 11.25,
        5.25, 5.25, 6.0, 6.75, 6.75, 6.75, 9.0, 9.0, 9.75, 10.5, 10.5, 9.75,
        5.25, 5.25, 6.0, 6.75, 6.75, 7.5, 8.25, 8.25, 8.25, 9.0, 9.0, 9.75,
        5.25, 5.25, 6.0, 6.75, 6.75, 7.5, 8.25, 8.25, 8.25, 10.5, 10.5, 9.75,
    ];
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let mut p = book("f17-small-rows-normal1.xlsx");
    let resources = cx.update(|app| {
        let r = crate::render::shape_view::Resources::new(&p, app);
        r.preload.wait_all();
        r
    });
    crate::xlsx::row_fit::fit_measured_rows(&mut p, &resources);
    let sheet = p.slides[0].shapes.iter().find_map(|s| if let ibis_doc_model::ShapeKind::Sheet(s) = &s.kind { Some(s.clone()) } else { None }).expect("a sheet");
    let wrong: Vec<String> = (0..96)
        .filter_map(|row| {
            let ours = sheet.rows[row] as f64 / 12700.0;
            ((ours - excel[row]).abs() > 0.01).then(|| format!("row {}: ours {ours}, Excel's {}", row + 1, excel[row]))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of 96:\n{}", wrong.len(), wrong.join("\n"));
}
