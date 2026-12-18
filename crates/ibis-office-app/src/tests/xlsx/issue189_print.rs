// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #189 (the reporter's comment of 2026-12-02): the across position of the turned texts of `n7-xlsx.xlsx` (ＭＳ 明朝 10.5 pt, B6:E7: 45, 90, 135 and 255 degrees,
//! the standard alignment in row 6 and centred in row 7) in the PDF is Excel's within 0.25 pt. 0.8.10 had 45, 90 and 135 degrees 0.3 to 0.6 pt too far right (6f9372425 fixed it:
//! the room across a printed turned text is counted from the grid line). The page's ink is measured as the issue measures it: the middle across of each text's ink box.
//! And B2's furigana: aligned to the bottom, its text is where C2's (the same string, the reading not shown) is, as Excel prints it; it was 2.84 pt higher. The furigana of
//! `test/editing/xlsx-furigana-alignments.xlsx` (made for this test) aligned to the bottom, the middle and the top are where Excel prints them.

use crate::export::{Format, Options, export};

const FILE: &str = "test/github-issue/189/n7-xlsx.xlsx";
/// The pixels per inch the page is drawn at (`pdftoppm -r`): 1/60 pt a pixel, small beside the 0.25 pt allowed.
const DPI: f32 = 1200.;
/// The part of page 2 the eight texts are in (points from the page's top left: x, y, width, height): row 6 and row 7, without the row's label above them and the shape at the right.
const AREA: (f32, f32, f32, f32) = (0., 75., 245., 130.);

/// Excel's middles across (points from the page's left) of B6, C6, D6, E6, B7, C7, D7, E7: Microsoft 365 for Windows (16.0, this tree's Windows machine), the workbook printed to PDF
/// with COM in the office-check lock (`scripts/corpus/office_truth_win.ps1`), 2026-12-02, drawn with the same `pdftoppm` at 1200 dpi and measured as `ink_middles` does.
const EXCEL: [(&str, f32); 8] = [
    ("B6 45 degrees", 86.74),
    ("C6 90 degrees", 148.01),
    ("D6 135 degrees", 182.25),
    ("E6 255 degrees", 228.64),
    ("B7 45 degrees, centred", 88.18),
    ("C7 90 degrees, centred", 133.25),
    ("D7 135 degrees, centred", 178.89),
    ("E7 255 degrees, centred", 228.64),
];

/// The page `page` of `pdf` drawn in grey at `DPI`, cut to `AREA`.
fn draw(pdf: &std::path::Path, page: usize, out: &std::path::Path) -> image::GrayImage {
    let k = DPI / 72.;
    let stem = out.join("page");
    let status = crate::test_support::pdftoppm()
        .args(["-f", &page.to_string(), "-l", &page.to_string(), "-r", &DPI.to_string(), "-gray", "-png", "-singlefile"])
        .args(["-x", &((AREA.0 * k) as i32).to_string(), "-y", &((AREA.1 * k) as i32).to_string(), "-W", &((AREA.2 * k) as i32).to_string(), "-H", &((AREA.3 * k) as i32).to_string()])
        .arg(pdf)
        .arg(&stem)
        .status()
        .expect("pdftoppm（poppler）が要る");
    assert!(status.success(), "pdftoppm");
    image::open(stem.with_extension("png")).expect("the page's picture").to_luma8()
}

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

/// The middle across (points from the page's left) of each text's ink, row by row and from the left: the ink (darker than 140 of 255) is cut into rows where no ink is for 4 pt, and
/// each row into texts the same way.
fn ink_middles(image: &image::GrayImage) -> Vec<f32> {
    let k = DPI / 72.;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let ink = |x: usize, y: usize| image.get_pixel(x as u32, y as u32).0[0] < 140;
    let gap = (4. * k) as usize;
    let rows: Vec<bool> = (0..h).map(|y| (0..w).any(|x| ink(x, y))).collect();
    let mut out = Vec::new();
    for (top, bottom) in runs(&rows, gap) {
        let columns: Vec<bool> = (0..w).map(|x| (top..=bottom).any(|y| ink(x, y))).collect();
        for (left, right) in runs(&columns, gap) {
            out.push(AREA.0 + (left + right + 1) as f32 / 2. / k);
        }
    }
    out
}

/// The issue's workbook printed to PDF by this tree (`None`: the file is not here; `test/github-issue` is not committed).
fn n7_pdf(name: &str) -> Option<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(data) = std::fs::read(root.join(FILE)) else {
        eprintln!("skip: {FILE} is not in this tree (the issue's file, test/github-issue is not committed)");
        return None;
    };
    let presentation = ibis_formats::read(&data).expect("a workbook");
    let out_dir = crate::test_support::private_dir(name);
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "n7-xlsx".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("n7-xlsx.xlsx".into()),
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
    Some(out_dir.join("n7-xlsx.pdf"))
}

#[test]
fn issue189_turned_texts_are_where_excel_prints_them_across() {
    let Some(pdf) = n7_pdf("issue189_turned_x") else { return };
    let middles = ink_middles(&draw(&pdf, 2, pdf.parent().unwrap()));
    assert_eq!(middles.len(), EXCEL.len(), "eight turned texts on page 2: {middles:?}");
    let far: Vec<String> = EXCEL
        .iter()
        .zip(&middles)
        .filter(|((_, excel), ours)| (*ours - excel).abs() > 0.25)
        .map(|((name, excel), ours)| format!("{name}: Excel {excel:.2}, ibisOffice {ours:.2} ({:+.2} pt)", ours - excel))
        .collect();
    assert!(far.is_empty(), "more than 0.25 pt across from Excel:\n{}", far.join("\n"));
}

/// B2 (かきくけ with its reading さしすせ shown, aligned to the bottom) and C2 (the same string, the reading not shown) of page 1: Excel prints the two texts on one line (their boxes'
/// bottoms 0.00 pt apart in its PDF; 12 typefaces and sizes in `sheet_view`'s note), the reading above B2's.
#[test]
fn issue189_a_bottom_aligned_text_with_its_furigana_is_where_it_is_without_it() {
    let Some(pdf) = n7_pdf("issue189_furigana") else { return };
    let out = crate::test_support::pdftotext().args(["-bbox", "-f", "1", "-l", "1"]).arg(&pdf).arg("-").output().expect("pdftotext（poppler）が要る");
    let text = String::from_utf8_lossy(&out.stdout);
    let words: Vec<(f32, f32, f32, String)> = text
        .lines()
        .filter_map(|l| {
            let num = |key: &str| l.split(&format!("{key}=\"")).nth(1)?.split('"').next()?.parse::<f32>().ok();
            let word = l.split('>').nth(1)?.split('<').next()?.to_string();
            Some((num("xMin")?, num("yMin")?, num("yMax")?, word))
        })
        .collect();
    let base: Vec<_> = words.iter().filter(|w| w.3 == "かきくけ").collect(); // i18n-ok（試験の入力の和文）
    let ruby = words.iter().find(|w| w.3 == "さしすせ").expect("B2's reading"); // i18n-ok（試験の入力の和文）
    let b2 = base.iter().filter(|w| w.0 < 111.0).min_by(|a, b| a.1.total_cmp(&b.1)).expect("B2");
    let c2 = base.iter().find(|w| w.0 > 111.0).expect("C2");
    assert!((b2.2 - c2.2).abs() <= 0.25, "B2's text {:.2} pt from C2's (Excel: 0.00)", b2.2 - c2.2);
    // The reading is in the text's font and size (`phoneticPr/@fontId` 0): its box's bottom is its baseline's distance over the text's, Excel's 9.38 pt (the text's printed `above`, 78 pixels).
    let rise = b2.2 - ruby.2;
    assert!((rise - 9.38).abs() <= 0.1, "the reading's baseline {rise:.2} pt over the text's (Excel: 9.38)");
}

/// The words of every page of `pdf` (`pdftotext -bbox`): (page, xMin, yMin, yMax, word).
fn words(pdf: &std::path::Path) -> Vec<(usize, f32, f32, f32, String)> {
    let out = crate::test_support::pdftotext().arg("-bbox").arg(pdf).arg("-").output().expect("pdftotext（poppler）が要る");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut page = 0;
    let mut found = Vec::new();
    for l in text.lines() {
        if l.contains("<page ") {
            page += 1;
        }
        let num = |key: &str| l.split(&format!("{key}=\"")).nth(1)?.split('"').next()?.parse::<f32>().ok();
        let word = || Some(l.split('>').nth(1)?.split('<').next()?.to_string());
        if let (Some(x), Some(y0), Some(y1), Some(w)) = (num("xMin"), num("yMin"), num("yMax"), word()) {
            found.push((page, x, y0, y1, w));
        }
    }
    found
}

/// Excel 365's (Windows, this tree's machine, `scripts/corpus/office_truth_win.ps1`, 2026-12-07) distance down from the text without its reading (column C) to the same text with
/// its reading shown (column B), points, row by row of `test/editing/xlsx-furigana-alignments.xlsx`: typeface, size of the text (the reading's is 5, 6 and 9 pt), alignment.
const FURIGANA_EXCEL: [(&str, u32, &str, f32); 36] = [
    ("ＭＳ 明朝", 9, "bottom", 0.00),
    ("ＭＳ 明朝", 9, "center", 3.00),
    ("ＭＳ 明朝", 9, "top", 6.00),
    ("ＭＳ 明朝", 11, "bottom", 0.00),
    ("ＭＳ 明朝", 11, "center", 3.48),
    ("ＭＳ 明朝", 11, "top", 6.96),
    ("ＭＳ 明朝", 16, "bottom", 0.00),
    ("ＭＳ 明朝", 16, "center", 4.92),
    ("ＭＳ 明朝", 16, "top", 9.96),
    ("メイリオ", 9, "bottom", 0.00),
    ("メイリオ", 9, "center", 4.46),
    ("メイリオ", 9, "top", 8.88),
    ("メイリオ", 11, "bottom", 0.00),
    ("メイリオ", 11, "center", 5.16),
    ("メイリオ", 11, "top", 10.32),
    ("メイリオ", 16, "bottom", -0.48),
    ("メイリオ", 16, "center", 7.68),
    ("メイリオ", 16, "top", 15.12),
    ("游ゴシック", 9, "bottom", 0.00),
    ("游ゴシック", 9, "center", 4.08),
    ("游ゴシック", 9, "top", 8.04),
    ("游ゴシック", 11, "bottom", 0.00),
    ("游ゴシック", 11, "center", 4.80),
    ("游ゴシック", 11, "top", 9.48),
    ("游ゴシック", 16, "bottom", -0.24),
    ("游ゴシック", 16, "center", 6.99),
    ("游ゴシック", 16, "top", 13.92),
    ("ＭＳ Ｐゴシック", 9, "bottom", 0.00),
    ("ＭＳ Ｐゴシック", 9, "center", 3.00),
    ("ＭＳ Ｐゴシック", 9, "top", 6.00),
    ("ＭＳ Ｐゴシック", 11, "bottom", 0.00),
    ("ＭＳ Ｐゴシック", 11, "center", 3.48),
    ("ＭＳ Ｐゴシック", 11, "top", 6.96),
    ("ＭＳ Ｐゴシック", 16, "bottom", 0.00),
    ("ＭＳ Ｐゴシック", 16, "center", 4.92),
    ("ＭＳ Ｐゴシック", 16, "top", 9.99),
];

/// A cell with its furigana is placed as Excel places it, aligned to the bottom, the middle and the top, in four typefaces at three sizes (within 0.25 pt). Not checked: メイリオ and
/// 游ゴシック at 16 pt aligned to the bottom, where the text and its reading are higher than the row (Excel raises the text 0.48 and 0.24 pt; why is not known).
#[test]
fn issue189_furigana_is_placed_as_excel_places_it_at_every_alignment() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join("test/editing/xlsx-furigana-alignments.xlsx")).expect("the workbook");
    let presentation = ibis_formats::read(&data).expect("a workbook");
    let out_dir = crate::test_support::private_dir("issue189_furigana_alignments");
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "furigana".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("xlsx-furigana-alignments.xlsx".into()),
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
    let all = words(&out_dir.join("furigana.pdf"));
    let text = |column_b: bool| {
        let mut w: Vec<_> = all.iter().filter(|w| w.4 == "かきくけ" && (w.1 < 120.0) == column_b).collect(); // i18n-ok（試験の入力の和文）
        w.sort_by(|a, b| (a.0, a.3).partial_cmp(&(b.0, b.3)).unwrap());
        w
    };
    let (b, c) = (text(true), text(false));
    assert_eq!((b.len(), c.len()), (36, 36), "one text in B and one in C on each row");
    let mut far = Vec::new();
    for ((face, size, align, excel), (b, c)) in FURIGANA_EXCEL.iter().zip(b.iter().zip(&c)) {
        let ours = b.3 - c.3;
        let unexplained = *size == 16 && *align == "bottom" && *excel != 0.0;
        if !unexplained && (ours - excel).abs() > 0.25 {
            far.push(format!("{face} {size} pt {align}: Excel {excel:+.2}, ibisOffice {ours:+.2}"));
        }
    }
    assert!(far.is_empty(), "the text with its reading against the text without it, more than 0.25 pt from Excel:\n{}", far.join("\n"));
}
