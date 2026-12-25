// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #429 (`tasks/doc/test-design/issue-429.md`): a sheet printed (the PDF, the PNG, the PDF of pictures) has the lines Excel prints and no other:
//! no line where hidden rows or hidden columns are (the reporter's sheet printed one at the top of its print area, whose rows 3-12 are hidden).
//! The books are made by `scripts/issue429/make_fixtures.py` (`test/editing/issue429/`): the shown cells have cyan borders and a black number, the hidden
//! cells red borders (and in some books a red fill and a red text). What is expected is Excel 365's PDF of each (`test/github-issue/429/fixtures-excel/`, not committed: 3.7 MB of PDFs,
//! shared with `scripts/test-data.py`;
//! `scripts/corpus/office_truth_win.ps1`, this tree's Windows machine), measured as ours is: the pages, the red (none where Excel prints none), the cyan
//! lines across and down, and the black texts' rows.

use super::issue372_pixels::dark;
use crate::export::{Format, Options, export};
use image::{Rgb, RgbImage};

/// The pixels per inch the pages are drawn at: 4 pixels to the point, so that a thin line scaled to 70% is still a pixel of its colour.
const DPI: u32 = 288;
/// A line is a run of its colour at least this long (pixels: 6 pt), longer than a figure of the black numbers and shorter than the narrowest cell printed.
const RUN: u32 = 24;

fn red(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    i16::from(r) - i16::from(g) > 60 && i16::from(r) - i16::from(b) > 60
}

fn cyan(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    i16::from(b) - i16::from(r) > 60 && i16::from(g) - i16::from(r) > 30
}

/// What a page shows of the test books.
#[derive(Debug, PartialEq, Default, Clone)]
struct Measure {
    red_pixels: usize,
    red_across: usize,
    red_down: usize,
    cyan_across: usize,
    cyan_down: usize,
    text_rows: usize,
    dark_across: usize,
    dark_down: usize,
}

/// The lines of `which` across (`across`) or down: the pixel rows (columns) with a run of `which` at least `RUN` long, those next to one another one line.
fn lines(img: &RgbImage, which: fn(&Rgb<u8>) -> bool, across: bool, run: u32) -> usize {
    let (outer, inner) = if across { (img.height(), img.width()) } else { (img.width(), img.height()) };
    let mut count = 0;
    let mut previous = false;
    for o in 0..outer {
        let mut longest = 0;
        let mut current = 0;
        for i in 0..inner {
            let p = if across { img.get_pixel(i, o) } else { img.get_pixel(o, i) };
            if which(p) {
                current += 1;
                longest = longest.max(current);
            } else {
                current = 0;
            }
        }
        let hit = longest >= run;
        if hit && !previous {
            count += 1;
        }
        previous = hit;
    }
    count
}

fn measure(img: &RgbImage) -> Measure {
    Measure {
        red_pixels: img.pixels().filter(|p| red(p)).count(),
        red_across: lines(img, red, true, RUN),
        red_down: lines(img, red, false, RUN),
        cyan_across: lines(img, cyan, true, RUN),
        cyan_down: lines(img, cyan, false, RUN),
        text_rows: super::issue372_pixels::bands(img, dark),
        dark_across: 0,
        dark_down: 0,
    }
}

/// The real books, whose borders are black: the black lines at least 30 pt long across and down, and the bands of pixel rows with black ink (`text_rows`): a mark
/// left where hidden rows are (a dot above the reporter's table, the end of a line 0 pt long) is a band of its own that Excel's page does not have.
fn measure_black(img: &RgbImage) -> Measure {
    Measure { dark_across: lines(img, dark, true, 120), dark_down: lines(img, dark, false, 120), text_rows: super::issue372_pixels::bands(img, dark), ..Measure::default() }
}

fn repo() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The pages of `pdf` drawn at `DPI`.
fn draw(pdf: &std::path::Path, out: &std::path::Path) -> Vec<RgbImage> {
    std::fs::create_dir_all(out).unwrap();
    let stem = out.join("page");
    let status = crate::test_support::pdftoppm().args(["-r", &DPI.to_string(), "-png"]).arg(pdf).arg(&stem).status().expect("pdftoppm（poppler）が要る");
    assert!(status.success(), "pdftoppm {}", pdf.display());
    let mut files: Vec<_> = std::fs::read_dir(out).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    files.sort();
    files.iter().map(|f| image::open(f).unwrap().to_rgb8()).collect()
}

/// The book `path` exported as `format` by this tree, its pages as pictures at `DPI`.
fn ours(path: &std::path::Path, format: Format, tag: &str) -> Vec<RgbImage> {
    ours_of(read(path), path, format, tag)
}

fn read(path: &std::path::Path) -> ibis_doc_model::Presentation {
    ibis_formats::read(&std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).expect("a workbook")
}

/// `presentation` (the book `path`) exported as `format`, its pages as pictures at `DPI`.
fn ours_of(presentation: ibis_doc_model::Presentation, path: &std::path::Path, format: Format, tag: &str) -> Vec<RgbImage> {
    let out_dir = crate::test_support::private_dir(&format!("issue429_{tag}"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format,
        out_dir: out_dir.clone(),
        name: "book".into(),
        width: 0,
        slides: Vec::new(),
        layout: false,
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: DPI,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
        markup_view: Default::default(),
    };
    export(presentation, &options).expect("the export");
    match format {
        Format::Png => {
            let mut files: Vec<_> = std::fs::read_dir(&out_dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
            files.sort();
            files.iter().map(|f| image::open(f).unwrap().to_rgb8()).collect()
        }
        _ => draw(&out_dir.join("book.pdf"), &out_dir.join("pages")),
    }
}

fn book(name: &str) -> Option<std::path::PathBuf> {
    ibis_doc_model::test_fixture::folder("editing")?;
    Some(repo().join("test/editing/issue429").join(format!("{name}.xlsx")))
}

/// Excel's pages of the book `name`.
fn excel(name: &str) -> Option<Vec<RgbImage>> {
    let pdf = repo().join("test/github-issue/429/fixtures-excel").join(format!("{name}.pdf"));
    if !pdf.is_file() {
        eprintln!("skip: Excel's PDF {} is not in this tree (test/github-issue is not committed: scripts/test-data.py pull)", pdf.display());
        return None;
    }
    Some(draw(&pdf, &crate::test_support::private_dir(&format!("issue429_excel_{name}"))))
}

/// What is wrong of `got` against Excel's `want`, page by page: empty when they are alike.
fn differences(got: &[Measure], want: &[Measure]) -> Vec<String> {
    let mut out = Vec::new();
    if got.len() != want.len() {
        out.push(format!("pages: Excel {}, ibisOffice {}", want.len(), got.len()));
    }
    for (page, (g, w)) in got.iter().zip(want).enumerate() {
        let page = page + 1;
        if w.red_pixels == 0 && g.red_pixels > 0 {
            out.push(format!("page {page}: red (a hidden cell's border, fill or text) printed: {} pixels, {} lines across, {} down; Excel prints none", g.red_pixels, g.red_across, g.red_down));
        }
        if w.red_pixels > 0 && (g.red_across, g.red_down) != (w.red_across, w.red_down) {
            out.push(format!("page {page}: red lines across, down: Excel {:?}, ibisOffice {:?}", (w.red_across, w.red_down), (g.red_across, g.red_down)));
        }
        if (g.cyan_across, g.cyan_down) != (w.cyan_across, w.cyan_down) {
            out.push(format!("page {page}: the shown cells' lines across, down: Excel {:?}, ibisOffice {:?}", (w.cyan_across, w.cyan_down), (g.cyan_across, g.cyan_down)));
        }
        if g.text_rows != w.text_rows {
            out.push(format!("page {page}: the rows of black text: Excel {}, ibisOffice {}", w.text_rows, g.text_rows));
        }
        if (g.dark_across, g.dark_down) != (w.dark_across, w.dark_down) {
            out.push(format!("page {page}: black lines across, down: Excel {:?}, ibisOffice {:?}", (w.dark_across, w.dark_down), (g.dark_across, g.dark_down)));
        }
    }
    out
}

/// The book `name` printed by `format` is Excel's print of it.
fn like_excel(name: &str, format: Format) {
    let Some(path) = book(name) else { return };
    let tag = format!("{name}_{}", match format { Format::Png => "png", Format::Pdf => "pdf", Format::PdfImage => "pdf_image" });
    let Some(excel) = excel(name) else { return };
    let want: Vec<Measure> = excel.iter().map(measure).collect();
    let got: Vec<Measure> = ours(&path, format, &tag).iter().map(measure).collect();
    let wrong = differences(&got, &want);
    assert!(wrong.is_empty(), "{name} ({tag}) is not Excel's print:\n{}", wrong.join("\n"));
}

/// Excel's print of the test books has no red at all (the borders, fills and texts of hidden cells are not printed) but where the rows are shown (`v00-shown`):
/// what the tests compare against is what Excel does, and this is what it does. Passes now; it fails only when Excel's PDFs are made again and differ.
#[test]
fn issue429_excel_prints_no_hidden_cell_and_the_shown_red() {
    if book("v00-shown").is_none() { return }
    let names = std::fs::read_to_string(repo().join("test/editing/issue429/fixtures.tsv")).unwrap();
    let mut wrong = Vec::new();
    for line in names.lines().filter(|l| !l.starts_with('#')) {
        let name = line.split('\t').next().unwrap();
        if name.starts_with("s-") { continue }
        let Some(pages) = excel(name) else { return };
        let reds: usize = pages.iter().map(|p| measure(p).red_pixels).sum();
        let shown = name == "v00-shown";
        if shown != (reds > 0) {
            wrong.push(format!("{name}: {reds} red pixels in Excel's PDF"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The fixtures, a test each (`fail`: failed before the fix of #429; `pass`: passed before it too).
macro_rules! like_excel_tests {
    (fail: [$($f:ident => $fname:literal),* $(,)?] pass: [$($p:ident => $pname:literal),* $(,)?]) => {
        $( #[test] fn $f() { like_excel($fname, Format::Pdf) } )*
        $( #[test] fn $p() { like_excel($pname, Format::Pdf) } )*
    };
}

like_excel_tests! {
    fail: [
        issue429_t01_rows_hidden_at_the_print_area_head_print_no_line => "i00-issue-shape",
        issue429_t02_pairwise_p02 => "p02",
        issue429_t02_pairwise_p03 => "p03",
        issue429_t02_pairwise_p04 => "p04",
        issue429_t02_pairwise_p05 => "p05",
        issue429_t02_pairwise_p06 => "p06",
        issue429_t02_pairwise_p08 => "p08",
        issue429_t02_pairwise_p10 => "p10",
        issue429_t02_pairwise_p11 => "p11",
        issue429_t02_pairwise_p12 => "p12",
        issue429_t02_pairwise_p15 => "p15",
        issue429_t03_hidden_rows_left_border_is_not_printed => "d-rows-left",
        issue429_t03_hidden_rows_right_border_is_not_printed => "d-rows-right",
        issue429_t03_hidden_rows_diagonal_up_is_not_printed => "d-rows-diagonalUp",
        issue429_t03_hidden_rows_diagonal_down_is_not_printed => "d-rows-diagonalDown",
        issue429_t03_hidden_columns_right_border_is_not_printed => "d-cols-right",
        issue429_t03_hidden_columns_diagonal_up_is_not_printed => "d-cols-diagonalUp",
        issue429_t03_hidden_columns_diagonal_down_is_not_printed => "d-cols-diagonalDown",
        issue429_t04_hidden_rows_medium_border_is_not_printed => "d-style-medium",
        issue429_t04_hidden_rows_dashed_border_is_not_printed => "d-style-dashed",
        issue429_t04_hidden_rows_dotted_border_is_not_printed => "d-style-dotted",
        issue429_t04_hidden_rows_thick_border_is_not_printed => "d-style-thick",
        issue429_t04_hidden_rows_double_border_is_not_printed => "d-style-double",
        issue429_t04_hidden_rows_medium_dashed_border_is_not_printed => "d-style-mediumDashed",
        issue429_t04_hidden_rows_dash_dot_border_is_not_printed => "d-style-dashDot",
        issue429_t04_hidden_rows_medium_dash_dot_border_is_not_printed => "d-style-mediumDashDot",
        issue429_t04_hidden_rows_dash_dot_dot_border_is_not_printed => "d-style-dashDotDot",
        issue429_t04_hidden_rows_medium_dash_dot_dot_border_is_not_printed => "d-style-mediumDashDotDot",
        issue429_t04_hidden_rows_slant_dash_dot_border_is_not_printed => "d-style-slantDashDot",
        issue429_t05_hidden_rows_crossing_a_hidden_column_print_no_line => "e3-rows-and-columns",
        issue429_t06_the_same_rows_hidden_print_no_red => "h00-hidden",
    ]
    pass: [
        issue429_t02_pairwise_p01 => "p01",
        issue429_t02_pairwise_p07 => "p07",
        issue429_t02_pairwise_p09 => "p09",
        issue429_t02_pairwise_p13 => "p13",
        issue429_t02_pairwise_p14 => "p14",
        issue429_t03_hidden_rows_top_border_is_not_printed => "d-rows-top",
        issue429_t03_hidden_rows_bottom_border_is_not_printed => "d-rows-bottom",
        issue429_t03_hidden_columns_top_border_is_not_printed => "d-cols-top",
        issue429_t03_hidden_columns_bottom_border_is_not_printed => "d-cols-bottom",
        issue429_t03_hidden_columns_left_border_is_not_printed => "d-cols-left",
        issue429_t04_hidden_rows_thin_border_is_not_printed => "d-style-thin",
        issue429_t04_hidden_rows_hair_border_is_not_printed => "d-style-hair",
        issue429_t05_one_hidden_row_prints_no_line => "e1-one-row",
        issue429_t05_all_rows_of_the_area_hidden_but_one_print_no_line => "e2-all-but-one",
        issue429_t05_a_hidden_row_above_the_print_area_prints_no_line => "e4-hidden-row-above-area",
        issue429_t05_rows_of_height_zero_print_no_line => "e5-zero-height",
        issue429_t06_shown_red_borders_are_printed_as_excel => "v00-shown",
        // T18: the kinds of line (thin, thick, double, a diagonal) by every way to hide (rows, columns, a collapsed group of rows, of columns).
        issue429_t18_thin_lines_of_hidden_rows_are_not_printed => "m-thin-rows",
        issue429_t18_thin_lines_of_hidden_columns_are_not_printed => "m-thin-cols",
        issue429_t18_thin_lines_of_collapsed_rows_are_not_printed => "m-thin-rows-outline",
        issue429_t18_thin_lines_of_collapsed_columns_are_not_printed => "m-thin-cols-outline",
        issue429_t18_thick_lines_of_hidden_rows_are_not_printed => "m-thick-rows",
        issue429_t18_thick_lines_of_hidden_columns_are_not_printed => "m-thick-cols",
        issue429_t18_thick_lines_of_collapsed_rows_are_not_printed => "m-thick-rows-outline",
        issue429_t18_thick_lines_of_collapsed_columns_are_not_printed => "m-thick-cols-outline",
        issue429_t18_double_lines_of_hidden_rows_are_not_printed => "m-double-rows",
        issue429_t18_double_lines_of_hidden_columns_are_not_printed => "m-double-cols",
        issue429_t18_double_lines_of_collapsed_rows_are_not_printed => "m-double-rows-outline",
        issue429_t18_double_lines_of_collapsed_columns_are_not_printed => "m-double-cols-outline",
        issue429_t18_diagonals_of_hidden_rows_are_not_printed => "m-diagonal-rows",
        issue429_t18_diagonals_of_hidden_columns_are_not_printed => "m-diagonal-cols",
        issue429_t18_diagonals_of_collapsed_rows_are_not_printed => "m-diagonal-rows-outline",
        issue429_t18_diagonals_of_collapsed_columns_are_not_printed => "m-diagonal-cols-outline",
    ]
}

/// T07: the PNG export (`--export png`, MCP's PNG, ファイル > 書き出し > PNG) of the issue's shape is Excel's print.
#[test]
fn issue429_t07_png_export_of_rows_hidden_at_the_head_has_no_line() {
    like_excel("i00-issue-shape", Format::Png);
}

/// T08: the PDF of pictures of the issue's shape is Excel's print.
#[test]
fn issue429_t08_pdf_of_pictures_of_rows_hidden_at_the_head_has_no_line() {
    like_excel("i00-issue-shape", Format::PdfImage);
}

/// A real book of `test/github-issue/<issue>/` (not committed; `scripts/test-data.py pull`) whose hidden rows have cells with borders: its black lines across and
/// down, at least 30 pt long, and its bands of black ink, as many as in Excel 365's PDF of it (`test/github-issue/<issue>/excel/<stem>.pdf`, made with `scripts/corpus/office_truth_win.ps1`;
/// a reporter's own PDF is not what is expected).
fn real_book_like_excel(issue: &str, file: &str) {
    let dir = repo().join("test/github-issue").join(issue);
    let stem = file.trim_end_matches(".xlsx");
    let (book, truth) = (dir.join(file), dir.join("excel").join(format!("{stem}.pdf")));
    if !book.is_file() || !truth.is_file() {
        eprintln!("skip: test/github-issue/{issue}/{file} and its Excel PDF are not in this tree (not committed)");
        return;
    }
    let tag = format!("real_{issue}_{}", stem.chars().filter(char::is_ascii_alphanumeric).collect::<String>());
    let got: Vec<Measure> = ours(&book, Format::Pdf, &tag).iter().map(measure_black).collect();
    let want: Vec<Measure> = draw(&truth, &crate::test_support::private_dir(&format!("issue429_excel_{tag}"))).iter().map(measure_black).collect();
    let wrong = differences(&got, &want);
    assert!(wrong.is_empty(), "{issue}/{file} is not Excel's print:\n{}", wrong.join("\n"));
}

/// T09: the reporter's book.
#[test]
fn issue429_t09_the_reporters_book_prints_the_lines_excel_prints() {
    real_book_like_excel("429", "test勤務管理表_ibis.xlsx");
}

/// `presentation` with the cells of hidden rows and hidden columns plain: no border, fill or text (a style of nothing). Excel prints none of these (T00), so a book
/// prints as this does.
fn without_hidden_cells(mut presentation: ibis_doc_model::Presentation) -> ibis_doc_model::Presentation {
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut shape.kind {
                let sheet = std::sync::Arc::make_mut(sheet);
                let plain = sheet.styles.len() as u32;
                sheet.styles.push(ibis_doc_model::CellStyle::default());
                let hidden: Vec<usize> = sheet.cells.iter().enumerate().filter(|(_, c)| sheet.is_row_hidden(c.row) || sheet.is_col_hidden(c.column)).map(|(i, _)| i).collect();
                for i in hidden {
                    let cell = &mut sheet.cells[i];
                    cell.style = plain as _;
                    cell.text.clear();
                }
                sheet.cells.bump_content_id();
            }
        }
    }
    presentation
}

/// T17: a real book prints as it does with its hidden cells plain (`without_hidden_cells`), pixel for pixel but the edges of the texts (a pixel lighter or darker by less
/// than 96 of 255).
fn real_book_prints_as_without_hidden_cells(issue: &str, file: &str) {
    let path = repo().join("test/github-issue").join(issue).join(file);
    if !path.is_file() {
        eprintln!("skip: test/github-issue/{issue}/{file} is not in this tree (not committed)");
        return;
    }
    let tag = format!("plain_{issue}_{}", file.trim_end_matches(".xlsx").chars().filter(char::is_ascii_alphanumeric).collect::<String>());
    let got = ours(&path, Format::Pdf, &format!("{tag}_as_is"));
    let want = ours_of(without_hidden_cells(read(&path)), &path, Format::Pdf, &tag);
    assert_eq!(got.len(), want.len(), "{issue}/{file}: pages");
    let mut wrong = Vec::new();
    for (page, (g, w)) in got.iter().zip(&want).enumerate() {
        let differ: Vec<(u32, u32)> = g.enumerate_pixels().filter(|(x, y, p)| {
            let q = w.get_pixel(*x, *y);
            p.0.iter().zip(q.0).any(|(a, b)| a.abs_diff(b) >= 96)
        }).map(|(x, y, _)| (x, y)).collect();
        if let Some(first) = differ.first() {
            wrong.push(format!("page {}: {} pixels printed that the hidden cells made, the first at {:?} pt", page + 1, differ.len(), (first.0 as f32 * 72. / DPI as f32, first.1 as f32 * 72. / DPI as f32)));
        }
    }
    assert!(wrong.is_empty(), "{issue}/{file}: what the hidden cells have is printed:\n{}", wrong.join("\n"));
}

/// T17: the real books with bordered cells in hidden rows (all that `test/` has: a scan of every .xlsx of test/corpus, test/private, test/github-issue,
/// test/editing, test/benchmark and test/coverage, 2026-12-19): the reporter's and #96's two.
#[test]
fn issue429_t17_real_book_429_prints_nothing_of_its_hidden_cells() {
    real_book_prints_as_without_hidden_cells("429", "test勤務管理表_ibis.xlsx");
}

#[test]
fn issue429_t17_real_book_96_bus_new_prints_nothing_of_its_hidden_cells() {
    real_book_prints_as_without_hidden_cells("96", "bus_new.xlsx");
}

#[test]
fn issue429_t17_real_book_96_sim_prints_nothing_of_its_hidden_cells() {
    real_book_prints_as_without_hidden_cells("96", "sim.xlsx");
}


/// The breaks of one pixel or more in the top line of the table on `img` (the first rows from the top whose dark pixels are more than half
/// the page wide; the lines further down may be dotted): each as (y, x) of its first pixel.
fn breaks_in_top_line(img: &RgbImage) -> Vec<(u32, u32)> {
    let long = |y: u32| (0..img.width()).filter(|&x| dark(img.get_pixel(x, y))).count() * 2 > img.width() as usize;
    let Some(top) = (0..img.height()).find(|&y| long(y)) else { return Vec::new() };
    let mut out = Vec::new();
    for y in (top..img.height()).take_while(|&y| long(y)) {
        let row: Vec<bool> = (0..img.width()).map(|x| dark(img.get_pixel(x, y))).collect();
        let (Some(first), Some(last)) = (row.iter().position(|&d| d), row.iter().rposition(|&d| d)) else { continue };
        out.extend((first..last).filter(|&x| !row[x] && row[x - 1]).map(|x| (y, x as u32)));
    }
    out
}

/// T19 (found by T16 on Windows, 12-19): the reporter's book's top line of the table (row 17's bottom line, B to E, and row 18's top
/// line, F on) runs on without a break where the column line of E18:E20 meets it from below, as in Excel's PDF: the end of a line
/// at a corner follows the lines that meet the corner from both sides of it.
#[test]
fn issue429_t19_the_reporters_book_has_no_break_in_the_tables_top_line() {
    let dir = repo().join("test/github-issue/429");
    let (path, truth) = (dir.join("test勤務管理表_ibis.xlsx"), dir.join("excel/test勤務管理表_ibis.pdf")); // i18n-ok (the reporter's file name)
    if !path.is_file() || !truth.is_file() {
        eprintln!("skip: test/github-issue/429 is not in this tree (not committed)");
        return;
    }
    let excel = draw(&truth, &crate::test_support::private_dir("issue429_t19_excel"));
    assert!(excel.iter().all(|p| breaks_in_top_line(p).is_empty()), "Excel's PDF has no break in the table's top line");
    let got = ours(&path, Format::Pdf, "t19");
    let wrong: Vec<String> = got.iter().enumerate().filter_map(|(i, p)| {
        let b = breaks_in_top_line(p);
        (!b.is_empty()).then(|| format!("page {}: {} breaks, the first at (y, x) {:?} px of {DPI} dpi", i + 1, b.len(), b[0]))
    }).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
