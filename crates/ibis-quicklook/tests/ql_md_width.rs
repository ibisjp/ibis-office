// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K-ql-md-width (design `tasks/doc/test-design/K-ql-md-width.md`; the numbers W.. are its table's). The user (2026-12-19, macOS 26.7, 0.8.13): "スクショ撮りました。.mdのプレビューで、
//! デフォルトの幅が狭すぎて文字が小さくなります。幅を広げて見やすい文字の大きさにしてください。" and "tsvも同様です。文字がよめる大きさが良いです。特にtsvでは、横スクロールもできた方がよいし、
//! ズーム機能もあるとよい。" The way chosen (the user's A, 2026-12-19): the preview stays a PDF; the first size of the window macOS and iOS are told follows that PDF's page;
//! a table is drawn at its own size (a wide PDF, its columns not narrowed to fit a page); scrolling across and zooming are the system's PDF view's.
//!
//! What "its own size" is, without a number chosen here: the same text drawn in a preview small enough that nothing has to be made smaller (a table of 3 lines, a
//! Markdown file of a few paragraphs) is the reference: in the large preview the same characters are as tall and as wide as there (within 2 %, the rounding of a
//! glyph's box). The window, the scrolling and the pinch are the system's and are checked on the Mac and on iOS by hand (the design's D1 and D2,
//! `tasks/doc/requests/K-ql-md-width-devices.md`).
//!
//! Every drawing runs `ql_render` (what the extension does, in a process of its own) on a file written here and reads the PDF with the app's PDF reader.
#![cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_office_pdf::PdfViewerState;
use ibis_office_pdf::ibis_pdf::PdfRect;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("qlw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What `ql_render` made of `file`: its status, the PDF, and the peak memory footprint (MB) `/usr/bin/time -l` measured. `pages`: 0 is the preview (every page), 1 the thumbnail.
fn render(file: &Path, work: &Path, pages: u32) -> (i32, Vec<u8>, f64) {
    let out = work.join(format!("{}-{pages}.pdf", file.file_name().unwrap().to_string_lossy()));
    let mut cmd = Command::new("/usr/bin/time");
    cmd.arg("-l").arg(env!("CARGO_BIN_EXE_ql_render")).arg(file).arg(&out);
    if pages > 0 {
        cmd.arg("--pages").arg(pages.to_string());
    }
    let output = cmd.env("HOME", work).env("IBIS_DATA_DIR", work).env("IBIS_SETTINGS_DIR", work).output().expect("spawn ql_render");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let status = stdout.lines().find_map(|l| l.trim().parse::<i32>().ok()).unwrap_or_else(|| panic!("no status from ql_render: stdout={stdout} stderr={stderr}"));
    let footprint = stderr.lines().find(|l| l.contains("peak memory footprint")).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
    (status, std::fs::read(&out).unwrap_or_default(), footprint / (1024.0 * 1024.0))
}

struct Pages {
    state: PdfViewerState,
}

impl Pages {
    fn read(pdf: &[u8]) -> Pages {
        Pages { state: PdfViewerState::open(pdf.to_vec()).expect("the preview is a PDF the app reads") }
    }

    fn count(&self) -> usize {
        self.state.pages.len()
    }

    fn size(&self, page: usize) -> (f32, f32) {
        let b = self.state.pages[page].media_box;
        ((b.x1 - b.x0).abs(), (b.y1 - b.y0).abs())
    }

    fn chars(&mut self, page: usize) -> Vec<(char, PdfRect)> {
        let scene = self.state.page_scene(page).expect("the page is read");
        scene.text_index.chars.iter().map(|c| (c.ch, c.rect_pt)).collect()
    }

    /// The box of `word` on whichever page has it first: (page, box).
    fn find(&mut self, word: &str) -> Option<(usize, PdfRect)> {
        (0..self.count()).find_map(|p| find(&self.chars(p), word).map(|r| (p, r)))
    }

    fn text(&mut self) -> String {
        (0..self.count()).flat_map(|p| self.chars(p).into_iter().map(|(c, _)| c).collect::<Vec<_>>()).collect()
    }
}

fn find(chars: &[(char, PdfRect)], word: &str) -> Option<PdfRect> {
    let w: Vec<char> = word.chars().collect();
    let at = chars.windows(w.len()).position(|run| run.iter().map(|(c, _)| *c).eq(w.iter().copied()))?;
    let run = &chars[at..at + w.len()];
    Some(PdfRect {
        x0: run.iter().map(|(_, r)| r.x0.min(r.x1)).fold(f32::MAX, f32::min),
        y0: run.iter().map(|(_, r)| r.y0.min(r.y1)).fold(f32::MAX, f32::min),
        x1: run.iter().map(|(_, r)| r.x0.max(r.x1)).fold(f32::MIN, f32::max),
        y1: run.iter().map(|(_, r)| r.y0.max(r.y1)).fold(f32::MIN, f32::max),
    })
}

fn height(r: &PdfRect) -> f32 {
    (r.y1 - r.y0).abs()
}

fn width(r: &PdfRect) -> f32 {
    (r.x1 - r.x0).abs()
}

fn line_name(n: usize) -> String {
    format!("L{n:07}")
}

/// A table of `lines` lines (the first the heading) and `columns` columns: the first cell of each line is its `line_name`, the last column's heading `LASTCOLUMN`, the
/// other cells words as long as a user's (`r12c3-45678`).
fn table(lines: usize, columns: usize, sep: char) -> String {
    let mut s = String::new();
    for n in 1..=lines {
        let mut cells = vec![line_name(n)];
        for c in 1..columns {
            cells.push(if n == 1 { if c == columns - 1 { "LASTCOLUMN".to_string() } else { format!("Heading{c}") } } else { format!("r{n}c{c}-{}", 10000 + n * 7 + c) });
        }
        s.push_str(&cells.join(&sep.to_string()));
        s.push('\n');
    }
    s
}

/// A Markdown file of a heading and `paragraphs` paragraphs, each starting with its name (`P0000001`).
fn markdown(paragraphs: usize) -> String {
    let mut s = String::from("# Heading\n\n");
    for n in 1..=paragraphs {
        s.push_str(&format!("P{n:07} Quick Look shows this paragraph of the preview at the size the document gives its text.\n\n"));
    }
    s
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// `word` in the preview of `big` is drawn as tall and as wide as in the preview of `small` (the reference: nothing made smaller), within 2 %.
fn same_size_as_reference(what: &str, small: &Path, big: &Path, word: &str, work: &Path) {
    let (s_status, s_pdf, _) = render(small, work, 0);
    let (b_status, b_pdf, _) = render(big, work, 0);
    assert_eq!((s_status, b_status), (0, 0), "{what}: both are drawn");
    let (_, reference) = Pages::read(&s_pdf).find(word).unwrap_or_else(|| panic!("{what}: {word} is in the small preview"));
    let mut big_pages = Pages::read(&b_pdf);
    let (page, shown) = big_pages.find(word).unwrap_or_else(|| panic!("{what}: {word} is in the large preview"));
    let (h, w) = (height(&shown) / height(&reference), width(&shown) / width(&reference));
    assert!(
        (h - 1.0).abs() <= 0.02 && (w - 1.0).abs() <= 0.02,
        "{what}: {word} is drawn at {:.0} % of its height and {:.0} % of its width at its own size (page {} of {}, {:?} pt): the preview makes the text smaller",
        h * 100.0,
        w * 100.0,
        page + 1,
        big_pages.count(),
        big_pages.size(page)
    );
}

/// W01 (guard): a long Markdown file (2000 paragraphs, longer than one PDF page may be) has its body at its own size.
#[test]
fn ql_md_width_w01_a_long_markdown_file_is_at_its_own_size() {
    let work = tmp("w01");
    let small = write(&work, "small.md", &markdown(3));
    let big = write(&work, "big.md", &markdown(2000));
    same_size_as_reference("Markdown", &small, &big, "P0000002", &work);
}

/// W02 (guard): the user's Markdown file's length (about 200 paragraphs) is at its own size.
#[test]
fn ql_md_width_w02_a_markdown_file_of_the_users_length_is_at_its_own_size() {
    let work = tmp("w02");
    let small = write(&work, "small.md", &markdown(3));
    let big = write(&work, "user.md", &markdown(200));
    same_size_as_reference("Markdown", &small, &big, "P0000002", &work);
}

/// W03: a TSV of 1000 lines and 20 columns (the user's) has its cells at their own size.
#[test]
fn ql_md_width_w03_a_tsv_of_1000_lines_is_at_its_own_size() {
    let work = tmp("w03");
    let small = write(&work, "small.tsv", &table(3, 20, '\t'));
    let big = write(&work, "big.tsv", &table(1001, 20, '\t'));
    same_size_as_reference("TSV", &small, &big, &line_name(2), &work);
}

/// W04: the same for a CSV.
#[test]
fn ql_md_width_w04_a_csv_of_1000_lines_is_at_its_own_size() {
    let work = tmp("w04");
    let small = write(&work, "small.csv", &table(3, 20, ','));
    let big = write(&work, "big.csv", &table(1001, 20, ','));
    same_size_as_reference("CSV", &small, &big, &line_name(2), &work);
}

/// W05: the columns are not narrowed: from the first cell of a line to the end of the last column's heading is as wide as in the reference (a table of 3 lines).
#[test]
fn ql_md_width_w05_the_columns_of_a_tsv_are_not_narrowed() {
    let work = tmp("w05");
    let span = |file: &Path| {
        let (status, pdf, _) = render(file, &work, 0);
        assert_eq!(status, 0);
        let mut pages = Pages::read(&pdf);
        let (p1, first) = pages.find(&line_name(1)).expect("the heading's first cell");
        let (p2, last) = pages.find("LASTCOLUMN").expect("the last column's heading");
        assert_eq!(p1, p2, "the heading is on one page: the columns are on one wide page, not cut across pages");
        last.x1.max(last.x0) - first.x0.min(first.x1)
    };
    let small = write(&work, "small.tsv", &table(3, 20, '\t'));
    let big = write(&work, "big.tsv", &table(1001, 20, '\t'));
    let (reference, shown) = (span(&small), span(&big));
    assert!((shown / reference - 1.0).abs() <= 0.02, "the 20 columns span {shown:.0} pt; at their own size {reference:.0} pt");
}

/// W06 (K0276, changed by the user's way 1 of 2026-12-19: one page at the cells' own size holds the lines that fit it, and the notice says how many): the lines shown are
/// the file's first N, in order, the N+1st is not, N is fewer than the heading and 1000 lines (they do not fit one PDF page at their own size), and the notice under them
/// says N.
#[test]
fn ql_md_width_w06_every_line_of_the_tsv_preview_is_there() {
    let work = tmp("w06");
    write(&work, "settings.txt", "app.language=en\n");
    let big = write(&work, "big.tsv", &table(1500, 20, '\t'));
    let (status, pdf) = { let (s, p, _) = render(&big, &work, 0); (s, p) };
    assert_eq!(status, 0);
    let mut pages = Pages::read(&pdf);
    assert_eq!(pages.count(), 1, "one page (K0276)");
    let text = pages.text();
    let shown = (1..=1001).rev().find(|n| text.contains(&line_name(*n))).expect("lines are shown");
    let mut from = 0;
    for n in 1..=shown {
        let at = text[from..].find(&line_name(n)).unwrap_or_else(|| panic!("line {n} is shown, after line {}", n - 1));
        from += at;
    }
    assert!(!text.contains(&line_name(shown + 1)), "line {} is not shown", shown + 1);
    assert!(shown < 1001, "{shown} lines: the heading and 1000 lines do not fit one PDF page at their own size");
    let said: String = text[from..].chars().filter(|c| !c.is_whitespace()).collect();
    let notice: String = format!("The preview shows the first {shown} rows.").chars().filter(|c| !c.is_whitespace()).collect();
    assert!(said.contains(&notice), "the notice says the {shown} lines shown: {said:?}");
}

/// The peak footprint of the preview of a TSV of 1000 lines and 20 columns on macOS today (origin/main faa5cf9857, this test's way: 292 MB; already over K0068 Q2's
/// 100 MB, which was measured on smaller samples: told to the commander, not this request's to mend).
const TSV_FOOTPRINT_TODAY_MB: f64 = 292.0;

/// W07 (guard): drawing the table at its own size does not cost more memory than today's drawing (within 10 %, the run-to-run spread of the footprint).
#[test]
fn ql_md_width_w07_the_tsv_preview_costs_no_more_memory() {
    let work = tmp("w07");
    let big = write(&work, "big.tsv", &table(1001, 20, '\t'));
    let (status, _, footprint) = render(&big, &work, 0);
    assert_eq!(status, 0);
    assert!(footprint > 0.0 && footprint <= TSV_FOOTPRINT_TODAY_MB * 1.1, "footprint {footprint:.0} MB; today {TSV_FOOTPRINT_TODAY_MB} MB");
}

/// W08 (guard, the edge: one cell): a TSV of one cell is drawn, with its cell.
#[test]
fn ql_md_width_w08_a_tsv_of_one_cell_is_drawn() {
    let work = tmp("w08");
    let one = write(&work, "one.tsv", "ONLYCELL\n");
    let (status, pdf, _) = render(&one, &work, 0);
    assert_eq!(status, 0);
    assert!(Pages::read(&pdf).find("ONLYCELL").is_some(), "the cell is shown");
}

/// W09 (guard, the edge: empty): an empty TSV and an empty Markdown file give what they give today (a page with nothing, status 0).
#[test]
fn ql_md_width_w09_empty_files_are_as_before() {
    let work = tmp("w09");
    for name in ["empty.tsv", "empty.md"] {
        let file = write(&work, name, "");
        let (status, pdf, _) = render(&file, &work, 0);
        assert_eq!(status, 0, "{name}: status");
        assert!(Pages::read(&pdf).count() >= 1, "{name}: a page");
    }
}

/// W10..W13 (guards, the other formats are not changed): the pages' count and size of a document, a workbook, a presentation (a wide slide) and a mail, as today.
fn pages_as_before(what: &str, file: &Path, work: &Path, count: usize, size: (f32, f32)) {
    let (status, pdf, _) = render(file, work, 0);
    assert_eq!(status, 0, "{what}: drawn");
    let pages = Pages::read(&pdf);
    assert_eq!(pages.count(), count, "{what}: pages");
    for p in 0..pages.count() {
        let (w, h) = pages.size(p);
        assert!((w - size.0).abs() < 0.5 && (h - size.1).abs() < 0.5, "{what}: page {} is {w:.1} x {h:.1} pt, as before {:?}", p + 1, size);
    }
}

#[test]
fn ql_md_width_w10_a_document_is_as_before() {
    pages_as_before("docx", &root().join("test/editing/docx-report.docx"), &tmp("w10"), 3, (595.0, 842.0));
}

#[test]
fn ql_md_width_w11_a_workbook_is_as_before() {
    pages_as_before("xlsx", &root().join("test/editing/xlsx-sales.xlsx"), &tmp("w11"), 4, (595.2756, 841.8898));
}

#[test]
fn ql_md_width_w12_a_wide_presentation_is_as_before() {
    pages_as_before("pptx", &root().join("test/editing/slideshow-check.pptx"), &tmp("w12"), 3, (960.0, 540.0));
}

#[test]
fn ql_md_width_w13_a_mail_is_as_before() {
    let work = tmp("w13");
    let eml = write(&work, "mail.eml", "From: alice@example.com\r\nTo: bob@example.com\r\nSubject: Quick Look width\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello Quick Look\r\n");
    let (status, pdf, _) = render(&eml, &work, 0);
    assert_eq!(status, 0, "mail: drawn");
    let mut pages = Pages::read(&pdf);
    assert!(pages.find("Hello").is_some(), "mail: its text");
    let (w, _) = pages.size(0);
    assert!((w - EML_PAGE_WIDTH).abs() < 0.5, "mail: page width {w:.1} pt, as before {EML_PAGE_WIDTH}");
}

/// The page width of a mail's preview today (measured on origin/main faa5cf9857).
const EML_PAGE_WIDTH: f32 = 595.3;

/// W14, W15 (guards): the thumbnail (the first page only) of a Markdown file and of a TSV is still made.
#[test]
fn ql_md_width_w14_w15_the_thumbnails_are_made() {
    let work = tmp("w14");
    for (name, text, word) in [("t.md", markdown(200), "P0000001".to_string()), ("t.tsv", table(1001, 20, '\t'), line_name(1))] {
        let file = write(&work, name, &text);
        let (status, pdf, _) = render(&file, &work, 1);
        assert_eq!(status, 0, "{name}: thumbnail drawn");
        let mut pages = Pages::read(&pdf);
        assert_eq!(pages.count(), 1, "{name}: one page");
        assert!(pages.find(&word).is_some(), "{name}: its top is on it");
    }
}

/// The size a preview provider tells the system for the PDF (`initWithDataOfContentType:UTTypePDF contentSize:<this>`), as written in its source.
/// `None` in a tree without apps/ (the public one): the test is skipped.
fn told_size(provider: &str) -> Option<String> {
    let source = ibis_doc_model::test_fixture::app_text(provider)?;
    let at = source.find("initWithDataOfContentType:UTTypePDF contentSize:").unwrap_or_else(|| panic!("{provider}: the PDF reply"));
    let rest = &source[at + "initWithDataOfContentType:UTTypePDF contentSize:".len()..];
    Some(rest[..rest.find(" dataCreationBlock").unwrap_or(rest.len())].trim().to_string())
}

/// A size written as two numbers (`CGSizeMake(612, 792)`): the same for every file, whatever its page.
fn fixed(size: &str) -> bool {
    size.strip_prefix("CGSizeMake(")
        .and_then(|s| s.strip_suffix(')'))
        .is_some_and(|s| s.split(',').all(|n| n.trim().parse::<f64>().is_ok()))
}

/// W16: macOS is told the size of the PDF's page (bounded by the screen), not one size for every file.
#[test]
fn ql_md_width_w16_macos_is_told_the_size_of_the_page() {
    let Some(size) = told_size("apps/macos/quicklook/PreviewProvider.m") else { return };
    assert!(!fixed(&size), "macOS is told {size} for every file: the window does not follow the page");
}

/// W17: the same on iOS.
#[test]
fn ql_md_width_w17_ios_is_told_the_size_of_the_page() {
    let Some(size) = told_size("apps/ios/quicklook/PreviewProvider.m") else { return };
    assert!(!fixed(&size), "iOS is told {size} for every file: the view does not follow the page");
}

/// W18 (added with the fix, R3 and R4): the page of a table is as wide as its columns and text, not wider. Quick Look fits a PDF page's width to its window, so a page
/// wider than the table shows the table smaller (0.8.13: a page of 4091 pt for 20 columns whose text ends at about 1600 pt, the user's picture `shot-tsv.png`). Room
/// beside the text: the paper's quarter inch on each side, the printer's last grid line (a quarter inch) and what is left of the last column past its text (at most a
/// column).
#[test]
fn ql_md_width_w18_the_page_of_a_tsv_is_as_wide_as_its_columns() {
    let work = tmp("w18");
    for lines in [3, 1001] {
        let file = write(&work, &format!("t{lines}.tsv"), &table(lines, 20, '\t'));
        let (status, pdf, _) = render(&file, &work, 0);
        assert_eq!(status, 0, "{lines} lines: drawn");
        let mut pages = Pages::read(&pdf);
        let (width, _) = pages.size(0);
        let right = pages.chars(0).iter().map(|(_, r)| r.x0.max(r.x1)).fold(0.0f32, f32::max);
        assert!(width - right <= 54.0 + 100.0, "{lines} lines: the page is {width:.0} pt wide, the text ends at {right:.0} pt");
    }
}
