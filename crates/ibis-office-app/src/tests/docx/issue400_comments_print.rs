// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (F400): a document with comments printed with its markup (`--export pdf`, the print option 変更履歴とコメントを印刷する on) is the page Word prints: the
//! page made smaller beside a grey markup pane on the right, each comment in a box in the pane beside its line. The design, the requirements and where every number comes
//! from: `tasks/doc/test-design/issue-400-comments-print.md`.
//!
//! The documents are `test/fixtures/issue400-comments/c*.docx` (made by `make.py` there; the text is ours). The expected numbers are what Word printed for them: Microsoft 365
//! Word on Windows (a development PC, 2026-12-08, UI in Japanese), `scripts/corpus/office_truth_win.ps1 -Format docx -SaveAs revisions` (`ExportAsFixedFormat` with
//! `wdExportDocumentWithMarkup`, the markup "all", the view Word opens the document in), read with [`read_pdf`] below, the same reading as ibisOffice's PDF gets
//! (`issue400_t00_measure_pdfs` prints it for the PDFs of a folder). Points, the origin at the page's top left, y down.
//!
//! The last tests read the bench's own documents and Word's PDFs (`test/neurotic_docx_bench`, third-party data that is never committed): they end, saying so, where the bench is not.

use crate::export::{Format, Options, export};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};

/// What a test reads of one page of a PDF.
struct Page {
    width: f32,
    height: f32,
    /// The grey (#F2F2F2) rectangles taller than 100 pt: Word's markup pane.
    panes: Vec<PdfRect>,
    /// The other filled or stroked shapes wider than 50 pt and taller than 5 pt whose left is in the pane: the comment boxes.
    boxes: Vec<PdfRect>,
    chars: Vec<CharBox>,
}

fn grey(rgba: Option<[u8; 4]>) -> bool {
    rgba.is_some_and(|c| c[3] > 0 && (240..=244).contains(&c[0]) && (240..=244).contains(&c[1]) && (240..=244).contains(&c[2]))
}

/// The pages of `pdf`.
fn read_pdf(pdf: &[u8]) -> Vec<Page> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("a PDF");
    let mut pages = Vec::new();
    ibis_office_pdf::ibis_pdf::interpret::visit_export_scenes(&mut container, |scene| {
        let media = scene.info.crop_box;
        let mut shapes = Vec::new();
        let mut panes = Vec::new();
        for cmd in &scene.display_list {
            let (rect, fill, stroke) = match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => (*rect, *fill_rgba, None),
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => (*bounds, *fill_rgba, *stroke_rgba),
                _ => continue,
            };
            let rect = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
            if grey(fill) && rect.height() > 100.0 {
                panes.push(rect);
            } else if fill.is_some() || stroke.is_some() {
                shapes.push(rect);
            }
        }
        let boxes = match panes.first() {
            Some(pane) => shapes.into_iter().filter(|r| r.x0 >= pane.x0 - 0.5 && r.width() > 50.0 && r.height() > 5.0).fold(Vec::new(), |mut kept: Vec<PdfRect>, r| {
                // A box drawn as a fill and then as its outline is one box.
                if !kept.iter().any(|k| (k.x0 - r.x0).abs() < 1.0 && (k.y0 - r.y0).abs() < 1.0 && (k.x1 - r.x1).abs() < 1.0 && (k.y1 - r.y1).abs() < 1.0) {
                    kept.push(r);
                }
                kept
            }),
            None => Vec::new(),
        };
        pages.push(Page { width: (media.x1 - media.x0).abs(), height: (media.y1 - media.y0).abs(), panes, boxes, chars: scene.text_index.chars });
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The box round the first `word` of `page` whose left is left of `before` (the body, not the pane), as one run of characters.
fn word(page: &Page, word: &str, before: f32) -> Option<PdfRect> {
    let want: Vec<char> = word.chars().collect();
    let chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    (0..chars.len().saturating_sub(want.len() - 1)).find_map(|i| {
        let run = &chars[i..i + want.len()];
        (run.iter().map(|c| c.ch).eq(want.iter().copied()) && run[0].rect_pt.x0 < before).then(|| {
            run.iter().fold(run[0].rect_pt, |r, c| PdfRect { x0: r.x0.min(c.rect_pt.x0), y0: r.y0.min(c.rect_pt.y0), x1: r.x1.max(c.rect_pt.x1), y1: r.y1.max(c.rect_pt.y1) })
        })
    })
}

/// The text inside `rect` (the characters whose centre is in it), in the PDF's order, spaces as they are.
fn text_in(page: &Page, rect: PdfRect) -> String {
    page.chars
        .iter()
        .filter(|c| {
            let (x, y) = ((c.rect_pt.x0 + c.rect_pt.x1) / 2.0, (c.rect_pt.y0 + c.rect_pt.y1) / 2.0);
            x >= rect.x0 && x <= rect.x1 && y >= rect.y0 && y <= rect.y1
        })
        .map(|c| c.ch)
        .collect()
}

/// The fixture `name` (`test/fixtures/issue400-comments/<name>.docx`) exported as the CLI's `--export pdf` does it, with the markup (`markup`) or with `--no-print-markup`.
fn export_fixture(name: &str, markup: bool) -> Vec<Page> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-comments");
    let data = std::fs::read(root.join(format!("{name}.docx"))).expect("the fixture");
    export_bytes(&data, name, markup)
}

fn export_bytes(data: &[u8], name: &str, markup: bool) -> Vec<Page> {
    let presentation = ibis_formats::read(data).expect("a document");
    let out_dir = crate::test_support::private_dir(&format!("issue400_{name}_{markup}"));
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
        print_markup: markup,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF"))
}

fn near(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

/// How far a pane may be from Word's, each side (pt): Word's own pane ends 0.4 pt short of the paper's edge or 0.5 pt past it, by its rounding.
const PANE_TOL: f32 = 0.75;
/// How far a word of the body may be from Word's (pt): the same typeface, the same scale.
const WORD_TOL: f32 = 1.0;

/// `page`'s one pane is `expected` (x0, y0, x1, y1).
fn assert_pane(what: &str, page: &Page, expected: [f32; 4]) {
    assert_eq!(page.panes.len(), 1, "{what}: one grey markup pane (#F2F2F2) on the page, as Word prints it; found {:?}", page.panes);
    let p = page.panes[0];
    let got = [p.x0, p.y0, p.x1, p.y1];
    assert!(got.iter().zip(expected).all(|(g, e)| near(*g, e, PANE_TOL)), "{what}: the pane is Word's {expected:?} (within {PANE_TOL} pt); ibisOffice's is {got:?}");
}

/// `name` on `page` (in the body, left of `before`) starts at `x` and has its top at `y`, as Word draws it.
fn assert_word(what: &str, page: &Page, name: &str, before: f32, x: f32, y: f32) {
    let r = word(page, name, before).unwrap_or_else(|| panic!("{what}: the word {name:?} is on the page"));
    assert!(near(r.x0, x, WORD_TOL) && near(r.y0, y, WORD_TOL), "{what}: {name:?} is where Word draws it, ({x}, {y}) (within {WORD_TOL} pt); ibisOffice's is ({}, {})", r.x0, r.y0);
}

/// The page sizes of `pages` are `sizes` (as many pages as Word prints).
fn assert_pages(what: &str, pages: &[Page], sizes: &[(f32, f32)]) {
    let got: Vec<(f32, f32)> = pages.iter().map(|p| (p.width, p.height)).collect();
    assert!(got.len() == sizes.len() && got.iter().zip(sizes).all(|(g, e)| near(g.0, e.0, 0.5) && near(g.1, e.1, 0.5)), "{what}: Word prints {} pages of {sizes:?}; ibisOffice {} of {got:?}", sizes.len(), got.len());
}

const LETTER: (f32, f32) = (612.0, 792.0);
const LETTER_LANDSCAPE: (f32, f32) = (792.0, 612.0);
const A4: (f32, f32) = (595.32, 841.92);

// ---- The measurements (a tool, not a check) ----

/// Prints what [`read_pdf`] reads of every PDF of the folder `IBIS_400_MEASURE` (Word's PDFs, for the numbers of the tests; or ibisOffice's): the pages, the panes, the boxes
/// and their text, the words Alpha, Omega, Bravo, Charlie and Row01..Row20. `cargo test --release -p ibis-office-app --lib issue400_t00 -- --ignored --nocapture`.
#[cfg_attr(windows, test)]
#[ignore = "#400: a tool that prints measurements, not a check"]
fn issue400_t00_measure_pdfs() {
    let Some(dir) = std::env::var_os("IBIS_400_MEASURE") else {
        eprintln!("IBIS_400_MEASURE is not set: nothing to measure");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir).expect("the folder").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "pdf")).collect();
    files.sort();
    for file in files {
        let pages = read_pdf(&std::fs::read(&file).expect("the PDF"));
        println!("# {} pages {}", file.file_name().unwrap().to_string_lossy(), pages.len());
        for (i, page) in pages.iter().enumerate() {
            let pane = page.panes.first().copied();
            println!(" p{} {:.2}x{:.2} pane={}", i + 1, page.width, page.height, pane.map_or("-".to_string(), |p| format!("[{:.2}, {:.2}, {:.2}, {:.2}]", p.x0, p.y0, p.x1, p.y1)));
            let before = pane.map_or(f32::MAX, |p| p.x0);
            let mut names: Vec<String> = ["Alpha", "Omega", "Bravo", "Charlie", "This", "inserted", "deleted", "Nothing"].iter().map(|s| s.to_string()).collect();
            names.extend((1..=30).map(|n| format!("Row{n:02}")));
            names.extend((1..=30).map(|n| format!("Line{n:02}")));
            for name in names {
                if let Some(r) = word(page, &name, before) {
                    println!("   word {name:<8} x0={:.2} y0={:.2} x1={:.2} y1={:.2}", r.x0, r.y0, r.x1, r.y1);
                }
            }
            for b in &page.boxes {
                println!("   box [{:.2}, {:.2}, {:.2}, {:.2}] {:?}", b.x0, b.y0, b.x1, b.y1, text_in(page, *b).chars().take(60).collect::<String>());
            }
        }
    }
}

// ---- The fixtures against Word for Windows ----
// Each number below is Word's (2026-12-08, `issue400_t00_measure_pdfs` over `office_truth_win.ps1 -SaveAs revisions`): the pane [x0, y0, x1, y1] and the words' (x0, y0)
// with the markup, and with no markup (`<name>-none.pdf`, Item 0) for T13, T14 and T18.

/// The pane of a Letter page with a 1-inch right margin: 612 / (612 - 72 + 266.4) = 0.7589 of the page, the pane from 549.0 to 806.0 page points (9.1 pt right of the
/// text, to 3.7 in. right of the text's right edge), the page centred from top to bottom.
const LETTER_1IN_PANE: [f32; 4] = [416.40, 95.43, 611.64, 696.10];
/// The left and right of the comment boxes in `LETTER_1IN_PANE`.
const LETTER_1IN_BOX_X: (f32, f32) = (433.51, 608.09);
/// How far a box may be from Word's (pt).
const BOX_TOL: f32 = 1.5;

/// `page`'s boxes, top to bottom, each with its text.
fn boxes_with_text(page: &Page) -> Vec<(PdfRect, String)> {
    let mut boxes: Vec<(PdfRect, String)> = page.boxes.iter().map(|b| (*b, text_in(page, *b))).collect();
    boxes.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
    boxes
}

/// `page` has a box with the left and right `x` and the top `y0` whose text has `label` and `text`.
fn assert_box(what: &str, page: &Page, x: (f32, f32), y0: f32, label: &str, text: &str) {
    let boxes = boxes_with_text(page);
    let Some((b, t)) = boxes.iter().find(|(_, t)| t.contains(label)) else {
        panic!("{what}: a comment box whose text has {label:?} (the initials and the comment's number, as Word labels it); the boxes are {boxes:?}")
    };
    assert!(t.contains(text), "{what}: the box {label} has the comment's text {text:?}; it has {t:?}");
    assert!(
        near(b.x0, x.0, BOX_TOL) && near(b.x1, x.1, BOX_TOL) && near(b.y0, y0, BOX_TOL),
        "{what}: the box {label} is where Word draws it, left {} right {} top {y0} (within {BOX_TOL} pt); ibisOffice's is {b:?}",
        x.0,
        x.1
    );
}

/// T01 (R1, R2, R5): Letter, 1-inch margins, a comment on page 1 and none on page 2: both pages have the pane at Word's place; two pages, as without the pane.
#[cfg_attr(windows, test)]
fn issue400_t01_letter_pane_on_every_page() {
    let pages = export_fixture("c01-letter-1in", true);
    assert_pages("c01", &pages, &[LETTER, LETTER]);
    assert_pane("c01 page 1", &pages[0], LETTER_1IN_PANE);
    assert_pane("c01 page 2 (no comment on it)", &pages[1], LETTER_1IN_PANE);
}

/// T02 (R3): the page is drawn at 0.7589 of its size, its left at the paper's left, centred from top to bottom: Alpha and Omega where Word draws them.
#[cfg_attr(windows, test)]
fn issue400_t02_letter_page_is_scaled_beside_the_pane() {
    let pages = export_fixture("c01-letter-1in", true);
    assert_pages("c01", &pages, &[LETTER, LETTER]);
    assert_word("c01 page 1", &pages[0], "Alpha", LETTER_1IN_PANE[0], 54.60, 149.59);
    assert_word("c01 page 1", &pages[0], "Omega", LETTER_1IN_PANE[0], 54.60, 272.74);
    assert_word("c01 page 2", &pages[1], "Omega", LETTER_1IN_PANE[0], 54.60, 166.61);
}

/// T03 (R2, R3, R4): A4, 1-inch margins: 595.32 / (595.32 - 72 + 266.4) = 0.7538.
#[cfg_attr(windows, test)]
fn issue400_t03_a4() {
    let pages = export_fixture("c02-a4-1in", true);
    assert_pages("c02", &pages, &[A4]);
    assert_pane("c02", &pages[0], [401.09, 103.70, 595.03, 738.02]);
    assert_word("c02", &pages[0], "Alpha", 401.09, 54.24, 157.52);
    assert_word("c02", &pages[0], "Omega", 401.09, 54.24, 269.00);
    assert_box("c02", &pages[0], (418.01, 591.50), 157.94, "[IT1]", "First comment.");
}

/// T04 (R2, R3, R4): Letter landscape, 1-inch margins: 792 / (792 - 72 + 266.4) = 0.8029; the pane as tall as the page, centred.
#[cfg_attr(windows, test)]
fn issue400_t04_letter_landscape() {
    let pages = export_fixture("c03-letter-landscape", true);
    assert_pages("c03", &pages, &[LETTER_LANDSCAPE]);
    assert_pane("c03", &pages[0], [585.72, 60.36, 792.53, 552.10]);
    assert_word("c03", &pages[0], "Alpha", 585.72, 57.84, 117.72);
    assert_word("c03", &pages[0], "Omega", 585.72, 57.84, 206.93);
    assert_box("c03", &pages[0], (603.84, 788.76), 118.22, "[IT1]", "First comment.");
}

/// T05 (R2, R3): Letter, 2-inch left and right margins, 0.5-inch top and bottom: 612 / (612 - 144 + 266.4) = 0.8333.
#[cfg_attr(windows, test)]
fn issue400_t05_wide_side_margins() {
    let pages = export_fixture("c04-letter-wide-margins", true);
    assert_pages("c04", &pages, &[LETTER]);
    assert_pane("c04", &pages[0], [397.58, 66.00, 612.12, 726.10]);
    assert_word("c04", &pages[0], "Alpha", 397.58, 120.02, 95.49);
    assert_word("c04", &pages[0], "Omega", 397.58, 120.02, 267.12);
    assert_box("c04", &pages[0], (416.38, 608.21), 96.02, "[IT1]", "First comment.");
}

/// T06 (R2, R3): Letter, a 0.25-inch right margin: 612 / (612 - 18 + 266.4) = 0.7113.
#[cfg_attr(windows, test)]
fn issue400_t06_narrow_right_margin() {
    let pages = export_fixture("c05-letter-narrow-right", true);
    assert_pages("c05", &pages, &[LETTER]);
    assert_pane("c05", &pages[0], [429.22, 114.27, 612.44, 677.98]);
    assert_word("c05", &pages[0], "Alpha", 429.22, 51.24, 165.09);
    assert_word("c05", &pages[0], "Omega", 429.22, 51.24, 270.41);
    assert_box("c05", &pages[0], (445.27, 609.10), 165.50, "[IT1]", "First comment.");
}

/// T07 (R6, R7): the one comment of c01 is a box in the pane beside its line, labelled with the initials and number 1, with the comment's text; page 2 has no box.
#[cfg_attr(windows, test)]
fn issue400_t07_comment_box_place_and_text() {
    let pages = export_fixture("c01-letter-1in", true);
    assert_pages("c01", &pages, &[LETTER, LETTER]);
    assert_box("c01 page 1", &pages[0], LETTER_1IN_BOX_X, 150.02, "[IT1]", "First comment.");
    assert_eq!(boxes_with_text(&pages[0]).len(), 1, "c01 page 1: one box for its one comment; {:?}", boxes_with_text(&pages[0]));
    assert!(boxes_with_text(&pages[1]).is_empty(), "c01 page 2: no box (no comment on it); {:?}", boxes_with_text(&pages[1]));
}

/// T08 (R6, R7, R8): three comments by two people on paragraphs 1, 3 and 5: boxes [IT1], [RV2], [IT3] (numbered through the document, whoever wrote them), top to
/// bottom, each beside its line.
#[cfg_attr(windows, test)]
fn issue400_t08_three_comments_in_order() {
    let pages = export_fixture("c06-three-comments", true);
    assert_pages("c06", &pages, &[LETTER]);
    assert_pane("c06", &pages[0], LETTER_1IN_PANE);
    assert_word("c06", &pages[0], "Bravo", LETTER_1IN_PANE[0], 54.60, 205.66);
    assert_word("c06", &pages[0], "Charlie", LETTER_1IN_PANE[0], 54.60, 261.82);
    assert_box("c06", &pages[0], LETTER_1IN_BOX_X, 150.02, "[IT1]", "First comment.");
    assert_box("c06", &pages[0], LETTER_1IN_BOX_X, 206.09, "[RV2]", "Second comment.");
    assert_box("c06", &pages[0], LETTER_1IN_BOX_X, 262.25, "[IT3]", "Third comment.");
    let order: Vec<String> = boxes_with_text(&pages[0]).into_iter().map(|(_, t)| t).collect();
    assert!(
        order.len() == 3 && order[0].contains("First") && order[1].contains("Second") && order[2].contains("Third"),
        "c06: the boxes top to bottom are the comments in the document's order; {order:?}"
    );
}

/// T09 (R5, R6): 30 lines with a comment each: the boxes fit beside their lines; Word keeps the pages it has without the markup (lines 1-29 on page 1, line 30 on
/// page 2), 29 boxes on page 1 and [IT30] on page 2.
#[cfg_attr(windows, test)]
fn issue400_t09_thirty_comments_keep_the_pages() {
    let pages = export_fixture("c07-many-comments", true);
    assert_pages("c07", &pages, &[LETTER, LETTER]);
    assert!(
        word(&pages[0], "Line29", LETTER_1IN_PANE[0]).is_some() && word(&pages[1], "Line30", LETTER_1IN_PANE[0]).is_some(),
        "c07: lines 1-29 on page 1, line 30 on page 2, as Word breaks them"
    );
    let first = boxes_with_text(&pages[0]);
    assert_eq!(first.len(), 29, "c07 page 1: 29 boxes; {first:?}");
    assert_box("c07 page 1", &pages[0], LETTER_1IN_BOX_X, 150.02, "[IT1]", "Comment number 1 on");
    assert_box("c07 page 1", &pages[0], LETTER_1IN_BOX_X, 627.65, "[IT29]", "Comment number 29 on");
    assert_box("c07 page 2", &pages[1], LETTER_1IN_BOX_X, 150.02, "[IT30]", "Comment number 30 on");
}

/// T10 (R9): 20 short lines with a comment of three lines each: the boxes do not fit beside their lines. Word stacks them under one another (none overlaps, in the
/// document's order), the first five whole (three lines, 29.86 pt), the others cut to two lines (21.58 pt) with a "…" mark, all on the one page; the last ends at 638.95.
#[cfg_attr(windows, test)]
fn issue400_t10_boxes_that_do_not_fit_move_down_and_shrink() {
    let pages = export_fixture("c14-boxes-do-not-fit", true);
    assert_pages("c14", &pages, &[LETTER]);
    let boxes = boxes_with_text(&pages[0]);
    let numbered: Vec<&(PdfRect, String)> = boxes.iter().filter(|(_, t)| t.contains("[IT")).collect();
    assert_eq!(numbered.len(), 20, "c14: 20 boxes on the one page; {boxes:?}");
    for (n, (b, t)) in numbered.iter().enumerate() {
        assert!(t.contains(&format!("[IT{}]", n + 1)), "c14: box {} from the top is [IT{}]; {t:?}", n + 1, n + 1);
        assert!(b.y1 <= LETTER_1IN_PANE[3], "c14: box {} is inside the pane; {b:?}", n + 1);
    }
    for pair in numbered.windows(2) {
        assert!(pair[1].0.y0 >= pair[0].0.y1 - 0.1, "c14: the boxes do not overlap; {:?} then {:?}", pair[0].0, pair[1].0);
    }
    assert!(near(numbered[0].0.y0, 150.02, BOX_TOL) && near(numbered[0].0.height(), 29.86, BOX_TOL), "c14: the first box is Word's, top 150.02 and 29.86 tall (three lines); {:?}", numbered[0].0);
    assert!(near(numbered[5].0.height(), 21.58, BOX_TOL), "c14: the sixth box is cut to two lines (21.58 tall) as Word cuts it; {:?}", numbered[5].0);
    assert!(near(numbered[19].0.y1, 638.95, 3.0), "c14: the last box ends where Word's ends, 638.95 (within 3 pt); {:?}", numbered[19].0);
}

/// T11 (R10): a comment of 12 long paragraphs: Word draws one box from beside its line (150.02) down to 638.21 and cuts the rest (a "…" mark); no page is added.
#[cfg_attr(windows, test)]
fn issue400_t11_long_comment_is_cut() {
    let pages = export_fixture("c08-long-comment", true);
    assert_pages("c08", &pages, &[LETTER]);
    assert_pane("c08", &pages[0], LETTER_1IN_PANE);
    let boxes = boxes_with_text(&pages[0]);
    let Some((b, t)) = boxes.iter().find(|(_, t)| t.contains("[IT1]")) else { panic!("c08: the box [IT1]; {boxes:?}") };
    assert!(near(b.y0, 150.02, BOX_TOL) && near(b.y1, 638.21, 3.0), "c08: the box is Word's, from 150.02 to 638.21; {b:?}");
    assert!(t.contains("Paragraph 1 of the long comment") && !t.contains("Paragraph 12"), "c08: the box begins with the comment and is cut before its last paragraph, as Word's; {t:?}");
}

/// T12 (R11): a comment and tracked changes: the pane and the box as with the comment alone; the inserted and the deleted words stay in the line (no balloon for them).
#[cfg_attr(windows, test)]
fn issue400_t12_comment_and_tracked_changes() {
    let pages = export_fixture("c09-comment-and-changes", true);
    assert_pages("c09", &pages, &[LETTER]);
    assert_pane("c09", &pages[0], LETTER_1IN_PANE);
    assert_word("c09", &pages[0], "inserted", LETTER_1IN_PANE[0], 120.50, 166.61);
    assert_word("c09", &pages[0], "deleted", LETTER_1IN_PANE[0], 187.78, 166.61);
    assert_word("c09", &pages[0], "Omega", LETTER_1IN_PANE[0], 54.60, 239.79);
    assert_eq!(boxes_with_text(&pages[0]).len(), 1, "c09: one box, the comment's (the deletion is not a balloon); {:?}", boxes_with_text(&pages[0]));
    assert_box("c09", &pages[0], LETTER_1IN_BOX_X, 150.02, "[IT1]", "First comment.");
}

/// T13 (R12): tracked changes and no comment: no pane, the page at its own size (the words where Word's markup PDF has them).
#[cfg_attr(windows, test)]
fn issue400_t13_changes_only_no_pane() {
    let pages = export_fixture("c10-changes-only", true);
    assert_pages("c10", &pages, &[LETTER]);
    assert!(pages[0].panes.is_empty(), "c10: no pane without a comment; {:?}", pages[0].panes);
    assert_word("c10", &pages[0], "This", f32::MAX, 72.02, 71.42);
    assert_word("c10", &pages[0], "deleted", f32::MAX, 247.61, 71.42);
    assert_word("c10", &pages[0], "Omega", f32::MAX, 72.02, 167.90);
}

/// T14 (R13): a comment that nothing in the document refers to: no pane, the page at its own size.
#[cfg_attr(windows, test)]
fn issue400_t14_comment_without_anchor_no_pane() {
    let pages = export_fixture("c11-comment-without-anchor", true);
    assert_pages("c11", &pages, &[LETTER]);
    assert!(pages[0].panes.is_empty(), "c11: no pane for a comment without an anchor; {:?}", pages[0].panes);
    assert_word("c11", &pages[0], "Nothing", f32::MAX, 72.02, 71.42);
    assert_word("c11", &pages[0], "Omega", f32::MAX, 72.02, 196.82);
}

/// T15 (R14): a resolved comment (`w15:done="1"`) is printed as any other.
#[cfg_attr(windows, test)]
fn issue400_t15_resolved_comment_has_a_box() {
    let pages = export_fixture("c12-resolved-comment", true);
    assert_pages("c12", &pages, &[LETTER]);
    assert_pane("c12", &pages[0], LETTER_1IN_PANE);
    assert_box("c12", &pages[0], LETTER_1IN_BOX_X, 150.02, "[IT1]", "Resolved comment.");
}

/// T16 (R1, R4): a portrait section with a comment, then a landscape one without: each page has the pane of its own size and margins.
#[cfg_attr(windows, test)]
fn issue400_t16_each_section_its_own_pane() {
    let pages = export_fixture("c13-portrait-then-landscape", true);
    assert_pages("c13", &pages, &[LETTER, LETTER_LANDSCAPE]);
    assert_pane("c13 page 1", &pages[0], LETTER_1IN_PANE);
    assert_pane("c13 page 2", &pages[1], [585.72, 60.36, 792.53, 552.10]);
    assert_word("c13 page 1", &pages[0], "Omega", LETTER_1IN_PANE[0], 54.60, 205.66);
    assert_word("c13 page 2", &pages[1], "Omega", 585.72, 57.84, 147.43);
}

/// T17 (R7): a range over three lines: the box is beside the line of the range's last character (the third), not its first.
#[cfg_attr(windows, test)]
fn issue400_t17_box_beside_the_last_line_of_the_range() {
    let pages = export_fixture("c15-range-over-lines", true);
    assert_pages("c15", &pages, &[LETTER]);
    assert_box("c15", &pages[0], LETTER_1IN_BOX_X, 172.06, "[IT1]", "First comment.");
}

/// T18 (R15): `--no-print-markup`: no pane, no box, the page at its own size, as Word's PDF with no markup (Item 0).
#[cfg_attr(windows, test)]
fn issue400_t18_no_print_markup_no_pane_no_scale() {
    let pages = export_fixture("c01-letter-1in", false);
    assert_pages("c01 without markup", &pages, &[LETTER, LETTER]);
    for (i, page) in pages.iter().enumerate() {
        assert!(page.panes.is_empty(), "c01 without markup, page {}: no pane; {:?}", i + 1, page.panes);
    }
    assert!(!pages[0].chars.iter().map(|c| c.ch).collect::<String>().contains("First comment"), "c01 without markup: the comment's text is not printed");
    assert_word("c01 without markup", &pages[0], "Alpha", f32::MAX, 72.02, 71.42);
    assert_word("c01 without markup", &pages[0], "Omega", f32::MAX, 72.02, 233.78);
    assert_word("c01 without markup", &pages[1], "Omega", f32::MAX, 72.02, 93.86);
}

/// T21 (R17, the user's decision): a range that starts in a table's cell and ends after the table: Word for Windows prints it as any other comment, the box beside the
/// cell's line (the range's last character). Word for Mac prints no comment at all for such a document (T22). One of the two is kept when the user decides.
#[cfg_attr(windows, test)]
#[ignore = "#400: ユーザーの判断待ち（Windows の Word に合わせるなら外す。T22 と逆）"]
fn issue400_t21_range_out_of_a_table_windows() {
    let pages = export_fixture("c16-range-out-of-a-table", true);
    assert_pages("c16", &pages, &[LETTER]);
    assert_pane("c16", &pages[0], LETTER_1IN_PANE);
    assert_box("c16", &pages[0], LETTER_1IN_BOX_X, 150.38, "[IT1]", "Comment on table.");
}

// ---- The bench's documents against Word for Mac (the bench's own PDFs) ----

/// The bench's folder, or `None` (said) where it is not: its files are never committed, so the test checks nothing there (not through `test_fixture`, whose
/// `IBIS_REQUIRE_FIXTURES` would fail the morning's run on a tree that never has them).
fn bench() -> Option<std::path::PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/neurotic_docx_bench");
    if dir.join("results/sets/convert_1000.csv").is_file() {
        Some(dir)
    } else {
        eprintln!("skipped: test/neurotic_docx_bench is not in this tree (the bench's data is never committed)");
        None
    }
}

/// The bench's document whose stem ends with `tail`: its .docx bytes, and Word's PDF of it read.
fn bench_document(dir: &std::path::Path, tail: &str) -> (Vec<u8>, Vec<Page>) {
    let list = std::fs::read_to_string(dir.join("results/sets/convert_1000.csv")).expect("the bench's list");
    let row = list.lines().find(|l| l.split(',').nth(1).is_some_and(|stem| stem.ends_with(tail))).unwrap_or_else(|| panic!("{tail} in the bench's list"));
    let cols: Vec<&str> = row.split(',').collect();
    let docx = std::fs::read(dir.join(cols[2])).expect("the bench's document");
    let pdf = std::fs::read(dir.join(cols[3])).expect("Word's PDF of it");
    (docx, read_pdf(&pdf))
}

/// The pane of `page` in the page's own points before it was made smaller: (left, right, the scale), the scale being the pane's height over the page's.
fn pane_in_page_points(page: &Page) -> Option<(f32, f32, f32)> {
    page.panes.first().map(|p| {
        let s = p.height() / page.height;
        (p.x0 / s, p.x1 / s, s)
    })
}

/// T19, T20 (R5, R16): four of the bench's documents with comments (Letter with 1-inch and 1.25-inch side margins, A4 with portrait and landscape sections, A4 with a
/// 1.25-inch right margin), against Word for Mac's PDFs: as many pages of the same sizes; a pane on the pages where Word has one, in the page's own points where Word's
/// is (within 1.5 pt: right margin + 9.1 to + 266.4), as tall as the page and centred; the scale within 2 % of Word for Mac's (Word for Windows' formula gives 1.5 %
/// more: the user's decision, the design's 4); as many boxes on each page as Word.
#[cfg_attr(windows, test)]
fn issue400_t19_bench_documents_pane_and_pages() {
    let Some(dir) = bench() else { return };
    for tail in ["485599b4e9_rejected_tracking", "red_strikethrough_demo_style_default_missing_red", "29e129626a_s21_sandwich_p_l_p", "2a13c07e5e98b98100d6"] {
        let (docx, word_pages) = bench_document(&dir, tail);
        let pages = export_bytes(&docx, "bench", true);
        let sizes: Vec<(f32, f32)> = word_pages.iter().map(|p| (p.width, p.height)).collect();
        assert_pages(tail, &pages, &sizes);
        for (i, (ours, word)) in pages.iter().zip(&word_pages).enumerate() {
            let what = format!("{tail} page {}", i + 1);
            match (pane_in_page_points(ours), pane_in_page_points(word)) {
                (Some(o), Some(w)) => {
                    assert!(near(o.0, w.0, 1.5) && near(o.1, w.1, 1.5), "{what}: the pane in the page's points is Word's, {:.2} to {:.2} (within 1.5 pt); ibisOffice's {:.2} to {:.2}", w.0, w.1, o.0, o.1);
                    assert!((o.2 / w.2 - 1.0).abs() <= 0.02, "{what}: the page is made as small as Word makes it, {:.4} (within 2 %); ibisOffice {:.4}", w.2, o.2);
                    let p = ours.panes[0];
                    assert!(near(p.y0, (ours.height - p.height()) / 2.0, 1.0) && near(p.height(), ours.height * o.2, 0.5), "{what}: the pane is as tall as the page and centred; {p:?}");
                    // The comments of a range that Word for Mac does not print and Word for Windows does (R17, decided for now to follow Windows: a development PC's
                    // board d-400-comment-pane, question 2, answer A): 485599b4e9's comments 4 and 5 start in the paragraph "Sign-off" and end after the table
                    // under it (their `commentRangeEnd` between the table and the next paragraph). Word for Mac's PDF has no box on page 3; this PC's Word
                    // (Microsoft 365, `target/c400-design/bench-win/letter1in.pdf`, the same file) prints both there, [AS5] and [AS6R5], as ibisOffice does.
                    let windows_only = if tail == "485599b4e9_rejected_tracking" && i == 2 { 2 } else { 0 };
                    assert_eq!(ours.boxes.len(), word.boxes.len() + windows_only, "{what}: as many comment boxes as Word's (and the {windows_only} only Word for Windows prints)");
                }
                (None, None) => {}
                (o, w) => panic!("{what}: Word's pane (in page points, scale) is {w:?}; ibisOffice's {o:?}"),
            }
        }
    }
}

/// T22 (R17, the user's decision): the bench's document whose one comment starts in a table's cell and ends after the table: Word for Mac printed no comment and no pane
/// (two pages at their own size; so for all 27 such documents of the bench). Word for Windows prints the comment (T21).
#[cfg_attr(windows, test)]
#[ignore = "#400: ユーザーの判断待ち（ベンチの Mac の Word に合わせるなら外す。T21 と逆）"]
fn issue400_t22_range_out_of_a_table_mac_bench() {
    let Some(dir) = bench() else { return };
    let (docx, word_pages) = bench_document(&dir, "fcd2a42b64_r4_04_accept_tracked");
    let pages = export_bytes(&docx, "bench_table", true);
    assert_pages("r4_04_accept_tracked", &pages, &word_pages.iter().map(|p| (p.width, p.height)).collect::<Vec<_>>());
    assert!(word_pages.iter().all(|p| p.panes.is_empty()), "Word for Mac's PDF has no pane");
    for (i, page) in pages.iter().enumerate() {
        assert!(page.panes.is_empty() && page.boxes.is_empty(), "r4_04_accept_tracked page {}: no pane, no box, as Word for Mac prints it; {:?}", i + 1, page.panes);
    }
}
