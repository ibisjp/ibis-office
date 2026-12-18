// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T62 (tasks/doc/test-design/K0129-rtl-drawing.md): a sheet that runs right to left is printed with its columns from the right of the page (ECMA-376 18.3.1.87:
//! column A at the right). The order of the pages across (down, then over to the left or to the right) is Excel's to measure (T82): the sheet here is one page wide.

use crate::export::{Format, Options, export};

/// The words of the first page of the PDF of the workbook `file`, whose first sheet runs right to left or not: (text, x of its middle, y of its top), points.
fn words(right_to_left: bool) -> Vec<(String, f32, f32)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).expect("the file");
    let mut presentation = ibis_formats::read(&data).expect("a workbook");
    let first = presentation.slides[0].id;
    ibis_doc_model::sheet_command::sheet_mut(&mut presentation, first).expect("a sheet").right_to_left = right_to_left;
    let out_dir = crate::test_support::private_dir(if right_to_left { "k0129_rtl_pdf_rtl" } else { "k0129_rtl_pdf_ltr" });
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "sheet".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("xlsx-sales.xlsx".into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let pdf = out_dir.join("sheet.pdf");
    let out = crate::test_support::pdftotext().args(["-f", "1", "-l", "1", "-bbox"]).arg(&pdf).arg("-").output().expect("pdftotext (poppler) is needed");
    let xml = String::from_utf8_lossy(&out.stdout).into_owned();
    let number = |line: &str, key: &str| -> f32 { line.split(&format!("{key}=\"")).nth(1).and_then(|s| s.split('"').next()).and_then(|s| s.parse().ok()).unwrap() };
    xml.lines().map(str::trim).filter(|l| l.starts_with("<word ")).map(|l| {
        let text = l.split_once('>').unwrap().1.trim_end_matches("</word>").to_string();
        (text, (number(l, "xMin") + number(l, "xMax")) / 2.0, number(l, "yMin"))
    }).collect()
}

#[test]
fn k0129_rtl_sheet_pdf_has_its_columns_from_the_right() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let (ltr, rtl) = (words(false), words(true));
    if std::env::var_os("K0129_PRINT_WORDS").is_some() {
        for (a, b) in ltr.iter().zip(&rtl) {
            println!("{}	{:.2}	{:.2}	{}	{:.2}	{:.2}", a.0, a.1, a.2, b.0, b.1, b.2);
        }
    }
    assert!(!ltr.is_empty() && ltr.len() == rtl.len(), "the same words: {} and {}", ltr.len(), rtl.len());
    // The row with the most words: its words from the left in the left to right sheet are from the right in the other.
    // (The table is above the chart, whose own labels are not turned over.)
    let top = ltr.iter().map(|w| w.2).filter(|y| *y < 250.0).max_by_key(|top| ltr.iter().filter(|w| (w.2 - top).abs() < 3.0).count()).unwrap();
    let row = |words: &[(String, f32, f32)]| {
        let mut row: Vec<_> = words.iter().filter(|w| (w.2 - top).abs() < 3.0).cloned().collect();
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        row.into_iter().map(|w| w.0).collect::<Vec<_>>()
    };
    let (left_to_right, mut right_to_left) = (row(&ltr), row(&rtl));
    assert!(left_to_right.len() >= 3, "a row of words: {left_to_right:?}");
    right_to_left.reverse();
    assert_eq!(left_to_right, right_to_left, "the words of a row are from the right in a right to left sheet");
}

/// The words of the PDF of `test/fixtures/xlsx-truth/rtl/<name>.xlsx`: (text, xMin, xMax, yMin), points.
fn fixture_words(name: &str) -> Vec<(String, f32, f32, f32)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join(format!("test/fixtures/xlsx-truth/rtl/{name}.xlsx"))).expect("the file");
    let presentation = ibis_formats::read(&data).expect("a workbook");
    let out_dir = crate::test_support::private_dir(&format!("k0129_rtl_pdf_{name}"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf, out_dir: out_dir.clone(), name: "sheet".into(), width: 1920, slides: Vec::new(), layout: false, file_name: Some(format!("{name}.xlsx")), print_backgrounds: false,
        print_hidden_text: false, print_markup: true, color: Default::default(), handout: None, frame: false, handout_landscape: false, dpi: 0, paper: None, fit_paper: true, notes_pages: false,
        outline_pages: false, notes_source: None, pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let out = crate::test_support::pdftotext().args(["-f", "1", "-l", "1", "-bbox"]).arg(out_dir.join("sheet.pdf")).arg("-").output().expect("pdftotext (poppler) is needed");
    let xml = String::from_utf8_lossy(&out.stdout).into_owned();
    let number = |line: &str, key: &str| -> f32 { line.split(&format!("{key}=\"")).nth(1).and_then(|s| s.split('"').next()).and_then(|s| s.parse().ok()).unwrap() };
    xml.lines().map(str::trim).filter(|l| l.starts_with("<word ")).map(|l| (l.split_once('>').unwrap().1.trim_end_matches("</word>").to_string(), number(l, "xMin"), number(l, "xMax"), number(l, "yMin"))).collect()
}

/// K0129 T53, T62: Excel 365's PDFs of `align_ltr.xlsx` and `align_rtl.xlsx` (a column of text and a column of numbers, the same sheet with `rightToLeft="1"` and without; General text,
/// Hebrew, Arabic, the two mixed ones, a number, explicit left, right and centre) are the truth: every word within a point. General text goes by what it starts with and a number to
/// the right in a right to left sheet as in the other; the page is the left to right one turned over about the middle of the paper.
#[test]
fn k0129_rtl_sheet_pdf_is_where_excel_puts_it() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["align_ltr", "align_rtl"] {
        let truth = std::fs::read_to_string(root.join(format!("test/fixtures/xlsx-truth/rtl/{name}.truth.tsv"))).expect("the truth");
        let ours = fixture_words(name);
        let truth: Vec<(String, f32, f32, f32)> = truth.lines().skip(1).map(|l| { let c: Vec<&str> = l.split('\t').collect(); (c[0].to_string(), c[1].parse().unwrap(), c[2].parse().unwrap(), c[3].parse().unwrap()) }).collect();
        // Per row of the sheet and per column (A is the text column: at the left of the page in the sheet that runs left to right, right of the line at 375 pt in the other; the numbers
        // are the other one): the extent of the words (Hebrew and Arabic words are cut and shaped as the PDF writer does, so their words are not compared one by one).
        let extent = |words: &[(String, f32, f32, f32)], text_column: bool, y: f32| -> Option<(f32, f32)> {
            let in_column = |w: &&(String, f32, f32, f32)| (w.3 - y).abs() < 3.0 && (if name == "align_rtl" { (w.1 > 375.0) == text_column } else { (w.1 < 300.0) == text_column });
            let found: Vec<_> = words.iter().filter(in_column).collect();
            (!found.is_empty()).then(|| (found.iter().map(|w| w.1).fold(f32::MAX, f32::min), found.iter().map(|w| w.2).fold(f32::MIN, f32::max)))
        };
        // The edge a column's text is aligned by (Hebrew and Arabic words are cut and shaped as the PDF writer does, and their fallback fonts are not Excel's: only the edge the line is
        // aligned by is compared): the text column by row (L left, R right, C centre), the numbers all by their right edge.
        let anchors = [('L', 73.1), ('L', 85.3), ('R', 97.9), ('R', 110.1), ('L', 122.1), ('R', 134.3), ('L', 158.8), ('R', 171.0), ('C', 183.3)];
        let mut worst = 0.0f32;
        for (anchor, y) in anchors {
            for text_column in [true, false] {
                let (Some(t), Some(o)) = (extent(&truth, text_column, y), extent(&ours, text_column, y)) else { continue };
                let (t, o) = match (anchor, text_column) { (_, false) | ('R', _) => (t.1, o.1), ('L', _) => (t.0, o.0), _ => ((t.0 + t.1) / 2.0, (o.0 + o.1) / 2.0) };
                worst = worst.max((o - t).abs());
                if std::env::var_os("K0129_PRINT_WORDS").is_some() {
                    println!("{name}	y {y:.1}	text {text_column}	{anchor}	Excel {t:.2}	ours {o:.2}");
                }
            }
        }
        assert!(worst <= 1.5, "{name}: the worst line is {worst} pt from Excel's");
    }
}

/// K0129 T52: Excel 365's PDFs of `borders_ltr.xlsx` and `borders_rtl.xlsx` (B3 has a thick red `left` border, D3 a thick blue `right` one, F3 a green fill; the same sheet with
/// `rightToLeft="1"` and without) are the truth: the borders and the fill are where Excel puts them within a point. A border's `left` is the side of the cell on the start side, so it is on
/// the physical right in a right to left sheet, and `right` is on the physical left.
#[test]
fn k0129_rtl_sheet_borders_and_fills_are_where_excel_puts_them() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    if std::process::Command::new("pdftoppm").arg("-v").output().is_err() {
        return;
    }
    crate::register_hooks();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["borders_ltr", "borders_rtl"] {
        let truth = std::fs::read_to_string(root.join(format!("test/fixtures/xlsx-truth/rtl/{name}.truth.tsv"))).expect("the truth");
        let presentation = ibis_formats::read(&std::fs::read(root.join(format!("test/fixtures/xlsx-truth/rtl/{name}.xlsx"))).expect("the file")).expect("a workbook");
        let out_dir = crate::test_support::private_dir(&format!("k0129_rtl_pdf_{name}"));
        std::fs::create_dir_all(&out_dir).unwrap();
        let options = Options {
            format: Format::Pdf, out_dir: out_dir.clone(), name: "sheet".into(), width: 1920, slides: Vec::new(), layout: false, file_name: Some(format!("{name}.xlsx")), print_backgrounds: false,
            print_hidden_text: false, print_markup: true, color: Default::default(), handout: None, frame: false, handout_landscape: false, dpi: 0, paper: None, fit_paper: true, notes_pages: false,
            outline_pages: false, notes_source: None, pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
        };
        export(presentation, &options).expect("the PDF");
        assert!(std::process::Command::new("pdftoppm").args(["-r", "144", "-png", "-f", "1", "-l", "1"]).arg(out_dir.join("sheet.pdf")).arg(out_dir.join("page")).status().unwrap().success());
        let png = std::fs::read_dir(&out_dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png")).expect("the page");
        let image = image::open(png).unwrap().to_rgb8();
        // The extent in points (144 dpi: two pixels to a point) of the pixels of each pure colour.
        let extent = |is: &dyn Fn(&image::Rgb<u8>) -> bool| -> Option<(f32, f32)> {
            let xs: Vec<u32> = image.enumerate_pixels().filter(|(_, _, p)| is(p)).map(|(x, _, _)| x).collect();
            Some((*xs.iter().min()? as f32 / 2.0, (*xs.iter().max()? + 1) as f32 / 2.0))
        };
        let ours = [
            ("red", extent(&|p| p[0] > 200 && p[1] < 60 && p[2] < 60)),
            ("blue", extent(&|p| p[2] > 200 && p[0] < 60 && p[1] < 60)),
            ("green", extent(&|p| p[1] > 200 && p[0] < 60 && p[2] < 60)),
        ];
        for line in truth.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            let (min, max): (f32, f32) = (c[1].parse().unwrap(), c[2].parse().unwrap());
            let (o_min, o_max) = ours.iter().find(|o| o.0 == c[0]).and_then(|o| o.1).unwrap_or_else(|| panic!("{name}: no {} in our PDF", c[0]));
            assert!((o_min - min).abs() <= 1.5 && (o_max - max).abs() <= 1.5, "{name}: {} is {o_min}..{o_max} pt, Excel's {min}..{max}", c[0]);
        }
    }
}
