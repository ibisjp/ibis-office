// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #189 (the reporter's 12-02 comment, the turned texts' heights): a text turned 45 or 135 degrees is printed where Excel for Windows prints it in Arial, Calibri and
//! 游ゴシック too, not only in ＭＳ 明朝. Excel draws a turned line's glyphs from the top of the font's glyph box (`head`'s yMax), not from its GDI ascent (`usWinAscent`): the
//! line sits that much further down its own down (Arial 0.134 em, Calibri 0.074, 游ゴシック 0.305, ＭＳ 明朝 0). `test/fixtures/office-truth/189-turned-printed/turned.xlsx` (made by Excel:
//! "Hxg" in Arial, Calibri, 游ゴシック and ＭＳ 明朝 at 11 and 20 pt, turned 45 and 135 degrees, centred) and the middles of the ink of Excel 365's PDF of it.

use crate::export::{Format, Options, export};

const DIR: &str = "test/fixtures/office-truth/189-turned-printed";
/// The pixels per inch the pages are drawn at.
const DPI: f32 = 600.;
/// How far a text's ink may be from Excel's (points; the 0.25 pt of the issue's reporter, 12-09): before, 游ゴシック 20 pt at 45 degrees was 4.7 pt off.
const TOLERANCE: f32 = 0.25;
/// The same for the aligned ones (A9 of `tasks/doc/test-design/issue-189-turned-advance.md`: tightened from 0.6 to 0.25 pt; 120/120 cells within 0.24 pt).
const ALIGNED_TOLERANCE: f32 = 0.25;

/// Excel 365's (Windows, a development PC, 2026-12-08, the workbook's PDF by COM in the office-check lock) middles of each text's ink (page, row of texts, text in the row, x, y; points
/// from the page's top left), measured as `ink_middles` measures (texts cut where no ink is for 40 pixels of 600 dpi). Row 0 of page 1: 11 pt at 45 degrees, row 1: 11 pt at 135, row 2:
/// 20 pt at 45; page 2: 20 pt at 135. In a row: Arial, Calibri, 游ゴシック, ＭＳ 明朝.
const EXCEL: [(usize, usize, usize, f32, f32); 16] = [
    (1, 0, 0, 164.04, 134.76),
    (1, 0, 1, 277.92, 133.98),
    (1, 0, 2, 392.16, 136.50),
    (1, 0, 3, 504.96, 134.10),
    (1, 1, 0, 160.68, 252.60),
    (1, 1, 1, 275.34, 252.24),
    (1, 1, 2, 386.82, 254.76),
    (1, 1, 3, 503.46, 251.28),
    (1, 2, 0, 165.06, 372.78),
    (1, 2, 1, 279.18, 371.82),
    (1, 2, 2, 393.54, 376.14),
    (1, 2, 3, 505.02, 371.58),
    (2, 0, 0, 159.06, 117.06),
    (2, 0, 1, 274.14, 116.70),
    (2, 0, 2, 383.82, 121.38),
    (2, 0, 3, 502.32, 114.72),
];

/// The runs of `true` in `v` that are less than `gap` apart.
fn runs(v: &[bool], gap: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, _) in v.iter().enumerate().filter(|(_, on)| **on) {
        match out.last_mut() {
            Some(last) if i - last.1 <= gap => last.1 = i,
            _ => out.push((i, i)),
        }
    }
    out
}

/// The middles (x, y in points) of the texts' ink of page `page`, row by row and from the left: the ink (darker than 128) cut into rows where no ink is for 40 pixels, each row into
/// texts the same way, a text's middle across that of its columns and down that of its own ink.
fn ink_middles(pdf: &std::path::Path, page: usize, out: &std::path::Path) -> Vec<(f32, f32)> {
    let stem = out.join(format!("page-{page}"));
    let status = crate::test_support::pdftoppm()
        .args(["-f", &page.to_string(), "-l", &page.to_string(), "-r", &DPI.to_string(), "-gray", "-png", "-singlefile"])
        .arg(pdf)
        .arg(&stem)
        .status()
        .expect("pdftoppm（poppler）が要る");
    assert!(status.success(), "pdftoppm");
    let image = image::open(stem.with_extension("png")).expect("the page's picture").to_luma8();
    let k = DPI / 72.;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let ink = |x: usize, y: usize| image.get_pixel(x as u32, y as u32).0[0] < 128;
    let rows: Vec<bool> = (0..h).map(|y| (0..w).any(|x| ink(x, y))).collect();
    let mut found = Vec::new();
    for (top, bottom) in runs(&rows, 40) {
        let columns: Vec<bool> = (0..w).map(|x| (top..=bottom).any(|y| ink(x, y))).collect();
        for (left, right) in runs(&columns, 40) {
            let inked: Vec<usize> = (top..=bottom).filter(|&y| (left..=right).any(|x| ink(x, y))).collect();
            let (y0, y1) = (inked[0], inked[inked.len() - 1]);
            found.push(((left + right) as f32 / 2. / k, (y0 + y1) as f32 / 2. / k));
        }
    }
    found
}

/// `name`.xlsx of the fixtures printed to PDF by this tree.
fn printed(name: &str) -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join(DIR).join(format!("{name}.xlsx"))).expect("the workbook");
    let presentation = ibis_formats::read(&data).expect("a workbook");
    let out_dir = crate::test_support::private_dir(&format!("issue189_{name}"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.xlsx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    out_dir.join(format!("{name}.pdf"))
}

#[test]
fn issue189_turned_texts_are_where_excel_prints_them_in_every_typeface() {
    let pdf = printed("turned");
    let out_dir = pdf.parent().unwrap().to_path_buf();
    let pages = [ink_middles(&pdf, 1, &out_dir), ink_middles(&pdf, 2, &out_dir)];
    assert_eq!((pages[0].len(), pages[1].len()), (12, 4), "twelve texts on page 1 and four on page 2: {pages:?}");
    let typefaces = ["Arial", "Calibri", "游ゴシック", "ＭＳ 明朝"]; // i18n-ok（書体の名前）
    let mut far = Vec::new();
    for (page, row, text, x, y) in EXCEL {
        let (ox, oy) = pages[page - 1][row * 4 + text];
        if (ox - x).abs() > TOLERANCE || (oy - y).abs() > TOLERANCE {
            far.push(format!("page {page} row {row} {}: Excel ({x:.2}, {y:.2}), ibisOffice ({ox:.2}, {oy:.2})", typefaces[text]));
        }
    }
    assert!(far.is_empty(), "turned texts away from Excel's:\n{}", far.join("\n"));
}

/// Excel 365's middles of the ink of `aligned.xlsx` (page, x, y in points), as `ink_middles` measures them: "H" in Arial and ＭＳ 明朝 at 11, 20 and 36 pt turned 5 to 85 degrees by
/// tens and 90, aligned to the top and to the bottom of rows of 80 pt (a row a text pair, from the top: each size, each angle, top then bottom).
const EXCEL_ALIGNED: [(usize, f32, f32); 120] = [
    (1, 163.08, 82.74),
    (1, 276.90, 80.70),
    (1, 163.08, 225.78),
    (1, 276.90, 225.30),
    (1, 163.20, 270.72),
    (1, 276.78, 268.38),
    (1, 163.20, 412.32),
    (1, 276.78, 412.02),
    (1, 163.38, 458.40),
    (1, 276.78, 456.12),
    (1, 163.38, 599.04),
    (1, 276.78, 599.04),
    (1, 163.56, 645.60),
    (1, 276.84, 643.38),
    (2, 163.56, 126.72),
    (2, 276.84, 127.02),
    (2, 163.62, 173.46),
    (2, 276.72, 171.18),
    (2, 163.62, 313.62),
    (2, 276.72, 314.22),
    (2, 163.80, 360.18),
    (2, 276.78, 357.90),
    (2, 163.80, 500.94),
    (2, 276.78, 501.66),
    (2, 163.80, 546.54),
    (2, 276.72, 544.62),
    (2, 163.80, 688.26),
    (2, 276.72, 689.34),
    (3, 163.80, 62.52),
    (3, 276.78, 60.78),
    (3, 163.80, 205.80),
    (3, 276.78, 206.94),
    (3, 163.86, 248.40),
    (3, 276.66, 246.96),
    (3, 163.86, 393.72),
    (3, 276.66, 395.04),
    (3, 162.42, 434.82),
    (3, 276.78, 433.56),
    (3, 162.42, 581.46),
    (3, 276.78, 582.84),
    (3, 163.14, 633.12),
    (3, 276.84, 629.10),
    (3, 163.14, 765.00),
    (3, 276.84, 764.10),
    (4, 163.32, 102.00),
    (4, 276.96, 97.74),
    (4, 163.32, 231.12),
    (4, 276.96, 230.94),
    (4, 163.80, 290.04),
    (4, 276.90, 285.60),
    (4, 163.80, 417.36),
    (4, 276.90, 417.48),
    (4, 164.16, 477.48),
    (4, 277.02, 472.92),
    (4, 164.16, 603.72),
    (4, 277.02, 604.44),
    (4, 164.34, 664.38),
    (4, 276.84, 659.88),
    (5, 164.34, 120.54),
    (5, 276.84, 121.56),
    (5, 164.52, 180.60),
    (5, 276.90, 176.22),
    (5, 164.52, 307.68),
    (5, 276.90, 309.30),
    (5, 164.88, 366.24),
    (5, 276.96, 362.34),
    (5, 164.88, 495.36),
    (5, 276.96, 497.34),
    (5, 164.76, 551.64),
    (5, 276.84, 548.28),
    (5, 164.76, 683.40),
    (5, 276.84, 685.80),
    (6, 165.00, 66.42),
    (6, 276.96, 63.42),
    (6, 165.00, 201.66),
    (6, 276.96, 204.06),
    (6, 162.30, 252.30),
    (6, 276.96, 249.72),
    (6, 162.30, 389.58),
    (6, 276.96, 392.16),
    (6, 163.20, 458.10),
    (6, 277.02, 450.48),
    (6, 163.20, 570.06),
    (6, 277.02, 568.68),
    (6, 163.98, 647.58),
    (6, 277.08, 639.60),
    (6, 163.98, 754.74),
    (6, 277.08, 754.20),
    (7, 164.52, 116.82),
    (7, 277.14, 108.42),
    (7, 164.52, 220.50),
    (7, 277.14, 220.86),
    (7, 165.06, 304.26),
    (7, 277.14, 296.04),
    (7, 165.06, 406.38),
    (7, 277.14, 407.52),
    (7, 165.78, 490.98),
    (7, 277.20, 482.76),
    (7, 165.78, 592.86),
    (7, 277.20, 594.84),
    (7, 166.14, 676.44),
    (7, 277.32, 668.82),
    (8, 166.14, 110.10),
    (8, 277.32, 112.80),
    (8, 166.44, 191.04),
    (8, 277.38, 184.14),
    (8, 166.44, 298.02),
    (8, 277.38, 301.50),
    (8, 166.80, 375.06),
    (8, 277.44, 368.94),
    (8, 166.80, 486.66),
    (8, 277.44, 490.68),
    (8, 166.80, 558.12),
    (8, 277.32, 552.96),
    (8, 166.80, 675.96),
    (8, 277.32, 680.40),
    (9, 162.12, 73.02),
    (9, 277.44, 68.52),
    (9, 162.12, 194.46),
    (9, 277.44, 198.96),
];

/// A turned line aligned to the top or the bottom is where Excel prints it at every angle (GitHub issue #189, the 12-08 measures): the part of its pad along the line that is not the grid
/// line's 8 pixels goes across the cell by the sine of the angle (Excel's printer EMF: the room from the cell's clip to the line's box is `(pl - 0.96 pt) sin` at the bottom and that and
/// 2 S cos at the top, 42 cells). Before, the 90 degrees' room was kept at every angle: 1 to 5 pt off at 5 to 45 degrees.
#[test]
fn issue189_turned_texts_aligned_to_the_top_and_the_bottom_are_where_excel_prints_them() {
    let pdf = printed("aligned");
    let out_dir = pdf.parent().unwrap().to_path_buf();
    let mut ours = Vec::new();
    for page in 1..=9 {
        ours.extend(ink_middles(&pdf, page, &out_dir).into_iter().map(|(x, y)| (page, x, y)));
    }
    assert_eq!(ours.len(), EXCEL_ALIGNED.len(), "120 texts on 9 pages");
    let far: Vec<String> = EXCEL_ALIGNED
        .iter()
        .zip(&ours)
        .enumerate()
        .filter(|(_, ((page, x, y), (p, ox, oy)))| page != p || (ox - x).abs() > ALIGNED_TOLERANCE || (oy - y).abs() > ALIGNED_TOLERANCE)
        .map(|(i, ((page, x, y), (p, ox, oy)))| format!("text {}: Excel page {page} ({x:.2}, {y:.2}), ibisOffice page {p} ({ox:.2}, {oy:.2})", i + 1))
        .collect();
    assert!(far.is_empty(), "{} of 120 turned texts away from Excel's:\n{}", far.len(), far.join("\n"));
}
