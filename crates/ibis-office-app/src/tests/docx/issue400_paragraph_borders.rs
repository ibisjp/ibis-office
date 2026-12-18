// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (F400, the bench's page counts): (R-A) consecutive paragraphs with the same paragraph borders are one bordered group, as Word draws them, and
//! (R-B) a `<w:br/>` directly in a `<w:p>` (not in a `<w:r>`) is a line break. The design, the requirements and where every number comes from:
//! `tasks/doc/test-design/issue-400-paragraph-borders.md`.
//!
//! The documents are `test/fixtures/issue400-pborder/*.docx` (made by `make.py` there; the text is ours): Letter, 1" margins, Calibri 11 pt, single spacing. The expected
//! numbers are what Word printed for them: Microsoft 365 Word on Windows (a development PC, 2026-12-08), `scripts/corpus/office_truth_win.ps1 -Format docx`, read with [`read_pdf`]
//! below (`issue400_b00_measure_pdfs` prints it for the PDFs of a folder). Points, the origin at the page's top left, y down. The checks compare distances between words
//! (the same typeface on both sides, so the glyph boxes cancel out), the number of horizontal border lines, and where a line is.
//!
//! The last test reads the bench's own documents and Word's PDFs (`test/neurotic_docx_bench`, third-party data that is never committed): it ends, saying so, where the
//! bench is not.

use crate::export::{Format, Options, export};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};

/// A horizontal line on the page: the pieces of a border drawn at one height, joined.
#[derive(Clone, Copy, Debug)]
struct HLine {
    /// The middle of the line, top to bottom.
    y: f32,
    x0: f32,
    x1: f32,
    rgba: [u8; 4],
}

/// What a test reads of one page of a PDF (the tests of `issue400_tables.rs` read it too).
pub(super) struct Page {
    pub(super) chars: Vec<CharBox>,
    /// Horizontal lines (thinner than 3 pt) at least 100 pt long.
    lines: Vec<HLine>,
    /// Grey fills (shading) taller than 5 pt.
    greys: Vec<PdfRect>,
    /// Where the vertical lines (thinner than 3 pt, taller than 5 pt: a table's borders) are across, their middles, left to right, one for each place.
    pub(super) columns: Vec<f32>,
}

fn grey(c: [u8; 4]) -> bool {
    c[3] > 0 && (200..=235).contains(&c[0]) && c[0] == c[1] && c[1] == c[2]
}

/// The pages of `pdf`.
pub(super) fn read_pdf(pdf: &[u8]) -> Vec<Page> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("a PDF");
    let mut pages = Vec::new();
    ibis_office_pdf::ibis_pdf::interpret::visit_export_scenes(&mut container, |scene| {
        let mut pieces: Vec<HLine> = Vec::new();
        let mut greys = Vec::new();
        let mut columns: Vec<f32> = Vec::new();
        for cmd in &scene.display_list {
            let (rect, colour) = match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba: Some(c) } => (*rect, *c),
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => match stroke_rgba.or(*fill_rgba) {
                    Some(c) => (*bounds, c),
                    None => continue,
                },
                _ => continue,
            };
            let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
            if r.height() < 3.0 && r.width() > 0.2 {
                pieces.push(HLine { y: (r.y0 + r.y1) / 2.0, x0: r.x0, x1: r.x1, rgba: colour });
            } else if r.height() > 5.0 && r.width() > 50.0 && grey(colour) {
                greys.push(r);
            } else if r.width() < 3.0 && r.height() > 5.0 {
                let x = (r.x0 + r.x1) / 2.0;
                if !columns.iter().any(|c| (c - x).abs() < 0.5) {
                    columns.push(x);
                }
            }
        }
        // Word draws a border as a corner, the line and a corner; ibisOffice may draw it as one stroke. Pieces at one height that touch are one line.
        pieces.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x0.total_cmp(&b.x0)));
        let mut lines: Vec<HLine> = Vec::new();
        for p in pieces {
            match lines.iter_mut().find(|l| (l.y - p.y).abs() < 0.3 && p.x0 <= l.x1 + 1.0 && p.x1 >= l.x0 - 1.0) {
                Some(l) => {
                    l.x0 = l.x0.min(p.x0);
                    l.x1 = l.x1.max(p.x1);
                }
                None => lines.push(p),
            }
        }
        lines.retain(|l| l.x1 - l.x0 > 100.0);
        lines.sort_by(|a, b| a.y.total_cmp(&b.y));
        columns.sort_by(f32::total_cmp);
        pages.push(Page { chars: scene.text_index.chars, lines, greys, columns });
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The box round the first `word` of `page`, as one run of characters (spaces skipped).
pub(super) fn find(page: &Page, word: &str) -> Option<PdfRect> {
    let want: Vec<char> = word.chars().collect();
    let chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    (0..chars.len().saturating_sub(want.len() - 1)).find_map(|i| {
        let run = &chars[i..i + want.len()];
        run.iter().map(|c| c.ch).eq(want.iter().copied()).then(|| {
            run.iter().fold(run[0].rect_pt, |r, c| PdfRect { x0: r.x0.min(c.rect_pt.x0), y0: r.y0.min(c.rect_pt.y0), x1: r.x1.max(c.rect_pt.x1), y1: r.y1.max(c.rect_pt.y1) })
        })
    })
}

pub(super) fn word(what: &str, page: &Page, name: &str) -> PdfRect {
    find(page, name).unwrap_or_else(|| panic!("{what}: the word {name:?} is on the page"))
}

/// The fixture `name` (`test/fixtures/issue400-pborder/<name>.docx`) exported as the CLI's `--export pdf` does it. With `IBIS_400_WORD_PDFS` set to a folder of Word's
/// PDFs of the fixtures (`<name>.pdf`), the tests read those instead: every check then has to pass, which shows that the expected numbers are Word's as this reading
/// sees them.
fn export_fixture(name: &str) -> Vec<Page> {
    if let Some(dir) = std::env::var_os("IBIS_400_WORD_PDFS") {
        return read_pdf(&std::fs::read(std::path::Path::new(&dir).join(format!("{name}.pdf"))).expect("Word's PDF of the fixture"));
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-pborder");
    let data = std::fs::read(root.join(format!("{name}.docx"))).expect("the fixture");
    export_bytes(&data, name)
}

/// `data` (a .docx) exported as the CLI's `--export pdf` does it, and read.
pub(super) fn export_bytes(data: &[u8], name: &str) -> Vec<Page> {
    let presentation = ibis_formats::read(data).expect("a document");
    let out_dir = crate::test_support::private_dir(&format!("issue400_pborder_{name}"));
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
        print_markup: false,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF"))
}

/// How far a distance between two words, or a line, may be from Word's (pt). Word's own numbers move by 0.12 pt between documents (its rounding to its units).
const TOL: f32 = 0.75;

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= TOL
}

/// The top of `b` is `expected` below the top of `a` (both on `page`), as Word draws them.
fn assert_gap(what: &str, page: &Page, a: &str, b: &str, expected: f32) {
    let (ra, rb) = (word(what, page, a), word(what, page, b));
    let got = rb.y0 - ra.y0;
    assert!(near(got, expected), "{what}: {b} is {expected} pt below {a} in Word's PDF (within {TOL} pt); in ibisOffice's, {got:.2} pt");
}

/// The horizontal lines of `page` from 6 pt above the top of `from` to the middle of `to` (`None`: the page's top or end).
fn lines_between(page: &Page, what: &str, from: Option<&str>, to: Option<&str>) -> Vec<HLine> {
    let top = from.map_or(f32::MIN, |w| word(what, page, w).y0 - 6.0);
    // The middle of the word: a bottom border is above its line, whatever height the glyph boxes of the PDF have.
    let bottom = to.map_or(f32::MAX, |w| {
        let r = word(what, page, w);
        (r.y0 + r.y1) / 2.0
    });
    page.lines.iter().copied().filter(|l| l.y > top && l.y < bottom).collect()
}

/// As many horizontal lines as Word draws round the group, from above Para01 to Omega.
fn assert_lines(what: &str, page: &Page, from: Option<&str>, to: Option<&str>, expected: usize) -> Vec<HLine> {
    let lines = lines_between(page, what, from, to);
    let ys: Vec<String> = lines.iter().map(|l| format!("{:.2} [{:.1}..{:.1}]", l.y, l.x0, l.x1)).collect();
    assert_eq!(lines.len(), expected, "{what}: Word draws {expected} horizontal border lines here; ibisOffice draws {} at {ys:?}", lines.len());
    lines
}

fn assert_pages(what: &str, pages: &[Page], expected: usize) {
    assert_eq!(pages.len(), expected, "{what}: Word prints {expected} page(s); ibisOffice {}", pages.len());
}

// ---- The measurements (a tool, not a check) ----

/// Prints what [`read_pdf`] reads of every PDF of the folder `IBIS_400_MEASURE` (Word's PDFs, for the numbers of the tests; or ibisOffice's): the pages, the words
/// Para01..Para70, Omega, Alpha, Bravo, After, and the horizontal lines and grey fills. `cargo test --release -p ibis-office-app --lib issue400_b00 -- --ignored --nocapture`.
#[cfg_attr(windows, test)]
#[ignore = "#400: a tool that prints measurements, not a check"]
fn issue400_b00_measure_pdfs() {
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
            println!(" p{}", i + 1);
            let mut names: Vec<String> = (1..=70).map(|n| format!("Para{n:02}")).collect();
            names.extend(["Omega", "Alpha", "Bravo", "After"].iter().map(|s| s.to_string()));
            for name in names {
                if let Some(r) = find(page, &name) {
                    println!("   word {name:<7} x0={:.2} y0={:.2} x1={:.2} y1={:.2}", r.x0, r.y0, r.x1, r.y1);
                }
            }
            for l in &page.lines {
                println!("   line y={:.2} x={:.2}..{:.2} rgba={:?}", l.y, l.x0, l.x1, l.rgba);
            }
            for g in &page.greys {
                println!("   grey [{:.2}, {:.2}, {:.2}, {:.2}]", g.x0, g.y0, g.x1, g.y1);
            }
        }
    }
}

// ---- R-A: one group of paragraphs with the same borders ----

/// T01 (b01): three paragraphs with the same four sides are one box: one line above the first, one below the last, none between; the paragraphs are one line apart.
#[cfg_attr(windows, test)]
fn issue400_t01_paragraphs_with_the_same_borders_are_one_box() {
    let pages = export_fixture("b01-four-sides");
    let what = "b01";
    assert_pages(what, &pages, 1);
    let p = &pages[0];
    let lines = assert_lines(what, p, None, Some("Omega"), 2);
    assert!(near(lines[0].y, 72.24), "{what}: the top line is at the top margin, 72.24 in Word's PDF; ibisOffice's at {:.2}", lines[0].y);
    assert_gap(what, p, "Para01", "Para02", 13.44);
    assert_gap(what, p, "Para02", "Para03", 13.44);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T02 (b02): with a between border, a line between each two paragraphs of the group (top, 2 between, bottom).
#[cfg_attr(windows, test)]
fn issue400_t02_a_between_border_is_drawn_between_the_paragraphs_of_a_group() {
    let pages = export_fixture("b02-between");
    let what = "b02";
    let p = &pages[0];
    let lines = assert_lines(what, p, None, Some("Omega"), 4);
    let (p1, p2, p3) = (word(what, p, "Para01"), word(what, p, "Para02"), word(what, p, "Para03"));
    assert!(lines[1].y > p1.y1 && lines[1].y < p2.y0 && lines[2].y > p2.y1 && lines[2].y < p3.y0, "{what}: a between line under Para01 and under Para02: {lines:?}");
    assert_gap(what, p, "Para01", "Para02", 15.96);
    assert_gap(what, p, "Para02", "Para03", 15.84);
    assert_gap(what, p, "Para01", "Omega", 46.68);
}

/// T03 (b03): top and bottom only, bottom space 31 pt: the space and the bottom line come once, under the last paragraph.
#[cfg_attr(windows, test)]
fn issue400_t03_the_bottom_space_of_a_group_comes_once_under_its_last_paragraph() {
    let pages = export_fixture("b03-top-bottom-space31");
    let what = "b03";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Para02", 13.44);
    assert_gap(what, p, "Para02", "Para03", 13.44);
    assert_gap(what, p, "Para01", "Omega", 71.88);
}

/// Three separate boxes (T04-T08, T20, T23): six lines from Para01 to Omega, and the distances Word has.
fn assert_three_boxes(what: &str, name: &str, p1_p2: f32, p2_p3: f32, p1_omega: f32) -> Vec<Page> {
    let pages = export_fixture(name);
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 6);
    assert_gap(what, p, "Para01", "Para02", p1_p2);
    assert_gap(what, p, "Para02", "Para03", p2_p3);
    assert_gap(what, p, "Para01", "Omega", p1_omega);
    pages
}

/// T04 (b04): the middle paragraph's border colour differs: three boxes, the middle one red.
#[cfg_attr(windows, test)]
fn issue400_t04_a_different_border_colour_starts_a_new_box() {
    let pages = assert_three_boxes("b04", "b04-colour-differs", 16.44, 16.44, 47.76);
    let red = pages[0].lines.iter().filter(|l| l.rgba[0] > 200 && l.rgba[1] < 60 && l.rgba[2] < 60).count();
    assert_eq!(red, 2, "b04: the middle box's top and bottom lines are red, as in Word's PDF; ibisOffice has {red} red lines");
}

/// T05 (b05): the middle paragraph's border width differs: three boxes.
#[cfg_attr(windows, test)]
fn issue400_t05_a_different_border_width_starts_a_new_box() {
    assert_three_boxes("b05", "b05-size-differs", 17.40, 17.40, 49.68);
}

/// T06 (b06): the middle paragraph's bottom space differs: three boxes.
#[cfg_attr(windows, test)]
fn issue400_t06_a_different_border_space_starts_a_new_box() {
    assert_three_boxes("b06", "b06-space-differs", 16.44, 23.40, 54.72);
}

/// T07 (b07): the middle paragraph's left indent differs: three boxes, the middle one starting at its indent.
#[cfg_attr(windows, test)]
fn issue400_t07_a_different_left_indent_starts_a_new_box() {
    let pages = assert_three_boxes("b07", "b07-left-indent-differs", 16.44, 16.44, 47.76);
    let left = pages[0].lines[0].x0;
    let indented = pages[0].lines.iter().filter(|l| near(l.x0 - left, 36.0)).count();
    assert_eq!(indented, 2, "b07: the middle box's lines start 36 pt (its 0.5\" indent) right of the others', as in Word's PDF (102.14 and 66.14); lines {:?}", pages[0].lines);
}

/// T08 (b08): the middle paragraph's right indent differs: three boxes, the middle one ending at its indent.
#[cfg_attr(windows, test)]
fn issue400_t08_a_different_right_indent_starts_a_new_box() {
    let pages = assert_three_boxes("b08", "b08-right-indent-differs", 16.44, 16.44, 47.76);
    let right = pages[0].lines[0].x1;
    let indented = pages[0].lines.iter().filter(|l| near(right - l.x1, 36.0)).count();
    assert_eq!(indented, 2, "b08: the middle box's lines end 36 pt (its 0.5\" indent) left of the others', as in Word's PDF (509.98 and 545.98); lines {:?}", pages[0].lines);
}

/// T09 (b09): only the first-line indent differs: still one box.
#[cfg_attr(windows, test)]
fn issue400_t09_a_different_first_line_indent_keeps_the_group() {
    let pages = export_fixture("b09-first-line-differs");
    let what = "b09";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T10 (b10): 6 pt before and 12 pt after on every paragraph: the first one's space before is above the top line, the paragraphs keep their spacing inside the box,
/// the last one's space after is below the bottom line.
#[cfg_attr(windows, test)]
fn issue400_t10_paragraph_spacing_stays_inside_one_box() {
    let pages = export_fixture("b10-spacing");
    let what = "b10";
    let p = &pages[0];
    let lines = assert_lines(what, p, None, Some("Omega"), 2);
    assert!(near(lines[0].y, 78.37), "{what}: the top line is 6 pt (the space before) under the margin, 78.37 in Word's PDF; ibisOffice's at {:.2}", lines[0].y);
    assert_gap(what, p, "Para01", "Para02", 25.32);
    assert_gap(what, p, "Para02", "Para03", 25.44);
    assert_gap(what, p, "Para01", "Omega", 77.76);
}

/// T11 (b22): 12 pt before and 6 pt after: the same as T10 with the larger space before.
#[cfg_attr(windows, test)]
fn issue400_t11_a_larger_space_before_stays_inside_one_box() {
    let pages = export_fixture("b22-spacing-before-larger");
    let what = "b22";
    let p = &pages[0];
    let lines = assert_lines(what, p, None, Some("Omega"), 2);
    assert!(near(lines[0].y, 84.38), "{what}: the top line is 12 pt under the margin, 84.38 in Word's PDF; ibisOffice's at {:.2}", lines[0].y);
    assert_gap(what, p, "Para01", "Para02", 25.32);
    assert_gap(what, p, "Para02", "Para03", 25.44);
    assert_gap(what, p, "Para01", "Omega", 71.76);
}

/// T12 (b23): only the middle paragraph has 12 pt after: the spacing does not split the group.
#[cfg_attr(windows, test)]
fn issue400_t12_a_different_spacing_keeps_the_group() {
    let pages = export_fixture("b23-spacing-differs");
    let what = "b23";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para02", "Para03", 25.44);
    assert_gap(what, p, "Para01", "Omega", 53.88);
}

/// T13 (b11): every paragraph shaded: one box, and the grey is unbroken from the top line to the bottom line.
#[cfg_attr(windows, test)]
fn issue400_t13_the_shading_of_a_group_is_unbroken() {
    let pages = export_fixture("b11-shading");
    let what = "b11";
    let p = &pages[0];
    let lines = assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Omega", 41.88);
    let mut greys = p.greys.clone();
    greys.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    assert!(!greys.is_empty(), "{what}: the paragraphs are shaded grey");
    let (top, bottom) = (greys[0].y0, greys.iter().map(|g| g.y1).fold(f32::MIN, f32::max));
    let gaps = greys.windows(2).any(|w| w[1].y0 > w[0].y1 + 0.5);
    assert!(near(top, lines[0].y) && near(bottom, lines[1].y) && !gaps, "{what}: the grey fills the box from line to line without a gap (Word: 72.48..114.86); ibisOffice's {greys:?}");
}

/// T14 (b12): only the middle paragraph shaded: the shading does not split the group.
#[cfg_attr(windows, test)]
fn issue400_t14_a_different_shading_keeps_the_group() {
    let pages = export_fixture("b12-shading-differs");
    let what = "b12";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T15 (b13): a group of 70 goes on to page 2: no bottom line at the end of page 1, no top line (nor its space) at the top of page 2.
#[cfg_attr(windows, test)]
fn issue400_t15_a_group_over_a_page_end_is_open_at_the_page_end() {
    let pages = export_fixture("b13-over-a-page");
    let what = "b13";
    assert_pages(what, &pages, 2);
    assert_lines(what, &pages[0], None, None, 1);
    assert_lines(what, &pages[1], None, Some("Omega"), 1);
    assert!(find(&pages[0], "Para48").is_some() && find(&pages[1], "Para49").is_some(), "{what}: Word's page 1 ends with Para48 and page 2 starts with Para49");
    let first = word(what, &pages[1], "Para49").y0 - word(what, &pages[0], "Para01").y0;
    assert!(near(first, -1.44), "{what}: page 2's first line is 1.44 pt higher than page 1's (no top border, no border space); ibisOffice {first:.2}");
}

/// T16 (b14): a page break before the middle paragraph: page 1 has a closed box round Para01, page 2 a box round Para02 and Para03.
#[cfg_attr(windows, test)]
fn issue400_t16_a_page_break_before_ends_the_group_and_starts_a_new_one() {
    let pages = export_fixture("b14-page-break-before");
    let what = "b14";
    assert_pages(what, &pages, 2);
    assert_lines(what, &pages[0], None, None, 2);
    assert_lines(what, &pages[1], None, Some("Omega"), 2);
    assert_gap(what, &pages[1], "Para02", "Para03", 13.44);
    assert_gap(what, &pages[1], "Para02", "Omega", 28.44);
}

/// T17 (b15): the group in a table's cell is one box too.
#[cfg_attr(windows, test)]
fn issue400_t17_a_group_in_a_cell_is_one_box() {
    let pages = export_fixture("b15-in-a-cell");
    let what = "b15";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Para02", 13.44);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T18 (b16): borders from a style and the same borders set directly are the same: one box.
#[cfg_attr(windows, test)]
fn issue400_t18_borders_from_a_style_and_set_directly_are_compared_by_their_values() {
    let pages = export_fixture("b16-style-and-direct");
    let what = "b16";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T19 (b17): Para01 and Para02 have a between border, Para03 not: Word draws 4 lines (top, between, one line between Para02 and Para03, bottom).
#[cfg_attr(windows, test)]
fn issue400_t19_a_paragraph_without_the_between_border_is_not_in_the_group() {
    let pages = export_fixture("b17-between-differs");
    let what = "b17";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 4);
    assert_gap(what, p, "Para01", "Para02", 15.84);
    assert_gap(what, p, "Para02", "Para03", 15.00);
    assert_gap(what, p, "Para01", "Omega", 45.72);
}

/// T20 (b18): the middle paragraph's borders are double lines: three boxes (the double lines are two lines each).
#[cfg_attr(windows, test)]
fn issue400_t20_a_different_border_style_starts_a_new_box() {
    let pages = export_fixture("b18-style-differs");
    let what = "b18";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 8);
    assert_gap(what, p, "Para01", "Para02", 17.40);
    assert_gap(what, p, "Para02", "Para03", 17.40);
    assert_gap(what, p, "Para01", "Omega", 49.68);
}

/// T21 (b19): an empty unbordered paragraph between two pairs: two boxes.
#[cfg_attr(windows, test)]
fn issue400_t21_an_unbordered_paragraph_ends_the_group() {
    let pages = export_fixture("b19-empty-paragraph-between");
    let what = "b19";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 4);
    assert_gap(what, p, "Para01", "Para02", 13.44);
    assert_gap(what, p, "Para03", "Para04", 13.44);
    assert_gap(what, p, "Para01", "Omega", 71.64);
}

/// T22 (b20): 40 paragraphs bordered as the bench's documents are (bottom space 31 pt): Word puts them on one page, in one box.
#[cfg_attr(windows, test)]
fn issue400_t22_forty_bordered_paragraphs_fit_on_one_page_as_in_word() {
    let pages = export_fixture("b20-bench-like-40");
    let what = "b20";
    assert_pages(what, &pages, 1);
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Para40", 523.88);
    assert_gap(what, p, "Para01", "Omega", 568.76);
}

/// T23 (b21): the middle paragraph has no sides: three boxes.
#[cfg_attr(windows, test)]
fn issue400_t23_a_paragraph_without_the_sides_starts_a_new_box() {
    assert_three_boxes("b21", "b21-sides-differ", 16.44, 16.44, 47.76);
}

/// T24: the bench's two documents named in the report (G2) have Word's page count. Skipped where the bench is not (third-party data, never committed).
#[cfg_attr(windows, test)]
fn issue400_t24_the_benchs_bordered_documents_have_words_page_count() {
    let root = std::env::var_os("IBIS_BENCH_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/neurotic_docx_bench"));
    let dir = root.join("corpus/word/clean");
    if !dir.is_dir() {
        eprintln!("{} is not here: the bench's documents are not checked", dir.display());
        return;
    }
    let mut failed = Vec::new();
    for stem in ["331a2e0623_cc7edf29ba_rejected_tracking", "a6bdad436b_00e1eabab4f0fdde08a033b7d3af988ce75f7e80207c9918"] {
        let docx = std::fs::read(dir.join(format!("docx/{stem}.docx"))).expect("the bench's document");
        let word_pages = read_pdf(&std::fs::read(dir.join(format!("pdf/{stem}.pdf"))).expect("Word's PDF")).len();
        let ours = export_bytes(&docx, &stem[..10]).len();
        if ours != word_pages {
            failed.push(format!("{}: Word {word_pages} page(s), ibisOffice {ours}", &stem[..10]));
        }
    }
    assert!(failed.is_empty(), "the bench's documents with bordered groups have Word's page count: {failed:?}");
}

// ---- R-B: a w:br directly in a w:p ----

/// T30 (r01): Alpha, a `<w:br/>` directly in the paragraph, Bravo: Bravo starts the next line.
#[cfg_attr(windows, test)]
fn issue400_t30_a_break_directly_in_a_paragraph_starts_a_new_line() {
    let pages = export_fixture("r01-br-middle");
    let what = "r01";
    let p = &pages[0];
    assert_gap(what, p, "Alpha", "Bravo", 13.44);
    assert_gap(what, p, "Alpha", "Omega", 26.88);
    let (a, b) = (word(what, p, "Alpha"), word(what, p, "Bravo"));
    assert!(near(b.x0, a.x0), "{what}: Bravo starts at the left margin, under Alpha ({:.2}); ibisOffice's at {:.2}", a.x0, b.x0);
}

/// T31 (r02): a break first in the paragraph: an empty first line, Alpha on the second.
#[cfg_attr(windows, test)]
fn issue400_t31_a_break_first_in_a_paragraph_leaves_an_empty_line() {
    let pages = export_fixture("r02-br-start");
    let what = "r02";
    let p = &pages[0];
    assert_gap(what, p, "Alpha", "Omega", 13.44);
    // Alpha is where the second line of a paragraph at the top of the page is: Bravo of r05 (Word: both 87.62 in PyMuPDF's reading, 84.86 in this one).
    let second = word(what, &export_fixture("r05-br-in-run")[0], "Bravo").y0;
    let alpha = word(what, p, "Alpha").y0;
    assert!(near(alpha, second), "{what}: Alpha is on the second line, where r05's Bravo is ({second:.2}); ibisOffice's at {alpha:.2}");
}

/// T32 (r03): a break last in the paragraph: an empty line after Alpha.
#[cfg_attr(windows, test)]
fn issue400_t32_a_break_last_in_a_paragraph_adds_an_empty_line() {
    let pages = export_fixture("r03-br-end");
    assert_gap("r03", &pages[0], "Alpha", "Omega", 26.88);
}

/// T33 (r04): two breaks: Bravo two lines under Alpha.
#[cfg_attr(windows, test)]
fn issue400_t33_two_breaks_directly_in_a_paragraph_are_two_lines() {
    let pages = export_fixture("r04-br-two");
    let what = "r04";
    assert_gap(what, &pages[0], "Alpha", "Bravo", 26.88);
    assert_gap(what, &pages[0], "Bravo", "Omega", 13.44);
}

/// T34 (r05): the same break inside a run (a guard: ibisOffice does this already).
#[cfg_attr(windows, test)]
fn issue400_t34_a_break_in_a_run_starts_a_new_line() {
    let pages = export_fixture("r05-br-in-run");
    assert_gap("r05", &pages[0], "Alpha", "Bravo", 13.44);
    assert_gap("r05", &pages[0], "Alpha", "Omega", 26.88);
}

/// T35 (r06): a page break (`w:type="page"`) directly in the paragraph: Bravo is on page 2.
#[cfg_attr(windows, test)]
fn issue400_t35_a_page_break_directly_in_a_paragraph_starts_a_new_page() {
    let pages = export_fixture("r06-br-page");
    let what = "r06";
    assert_pages(what, &pages, 2);
    assert!(find(&pages[0], "Alpha").is_some() && find(&pages[1], "Bravo").is_some(), "{what}: Alpha on page 1, Bravo on page 2");
    assert_gap(what, &pages[1], "Bravo", "Omega", 13.44);
}

/// T36 (r08): a `<w:tab/>` directly in the paragraph is not a tab in Word: Bravo follows Alpha with no space (a guard).
#[cfg_attr(windows, test)]
fn issue400_t36_a_tab_directly_in_a_paragraph_is_ignored() {
    let pages = export_fixture("r08-tab");
    let what = "r08";
    let p = &pages[0];
    let (a, b) = (word(what, p, "Alpha"), word(what, p, "Bravo"));
    assert!(b.x0 - a.x1 < 1.0 && near(a.y0, b.y0), "{what}: Bravo follows Alpha on its line with no space, as in Word's PDF (B at 97.71); ibisOffice's Alpha ends at {:.2}, Bravo starts at {:.2}", a.x1, b.x0);
    assert_gap(what, p, "Alpha", "Omega", 13.44);
}

/// T37 (r09): a break directly in a bordered paragraph of a group: the break is a line inside the one box.
#[cfg_attr(windows, test)]
fn issue400_t37_a_break_in_a_bordered_paragraph_is_a_line_inside_the_box() {
    let pages = export_fixture("r09-br-in-a-group");
    let what = "r09";
    let p = &pages[0];
    assert_lines(what, p, None, Some("Omega"), 2);
    assert_gap(what, p, "Para01", "Bravo", 13.44);
    assert_gap(what, p, "Para01", "Para02", 26.88);
    assert_gap(what, p, "Para01", "Omega", 41.88);
}

/// T25 (b24): T11's spacing without any border: Word puts the larger of the space after and the next space before between two paragraphs (a guard: the group
/// changes only the borders and their spaces, not the paragraphs' spacing).
#[cfg_attr(windows, test)]
fn issue400_t25_the_spacing_without_borders_is_the_larger_of_after_and_before() {
    let pages = export_fixture("b24-spacing-no-border");
    let what = "b24";
    assert_gap(what, &pages[0], "Para01", "Para02", 25.44);
    assert_gap(what, &pages[0], "Para01", "Omega", 70.32);
}
