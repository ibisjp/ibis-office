// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0276 (design `tasks/doc/test-design/K0276.md`): the Quick Look preview of a CSV, a TSV and a Markdown file has no page breaks. A CSV or TSV shows at most
//! 1000 lines of the file on one page as wide as its columns, with a grey notice under the last line when the file has more; a Markdown file is one page of portrait
//! width. The preview of a 1,000,000-line CSV or TSV is drawn faster than the system's own viewer (2 s).
//!
//! Every test runs `ql_render` (what the extension does, in a process of its own) on a file written here and reads the PDF it makes with the app's PDF reader.
//! The heading (the first line) is not counted (the user's answer to the design's Q1, (b)): the heading and 1000 lines under it are shown, 1001 lines of the file; the
//! notice comes when the file has more lines than that. The thumbnail reads about 50 lines only (Q2, (b)); a file cut where Quick Look stops reading has the notice too (Q3, (a)).
//!
//! Changed by K-ql-md-width (the user's way 1, 2026-12-19; `tasks/doc/test-design/K-ql-md-width.md` 6): the cells are drawn at their own size, so the one page holds
//! the lines that fit a PDF page's height (14,400 pt) at that size, fewer than the 1001 read where they are as high as a line of text; the notice says how many
//! lines it shows. The tests that counted on 1001 lines on the page find that number (N) from the page instead: T03, T07, T19, T23, T24, T25, T26 and `check_table`.
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_office_base::i18n::Language;
use ibis_office_pdf::PdfViewerState;
use ibis_office_pdf::ibis_pdf::{DisplayCmd, PdfRect};
use ibis_quicklook::Status;

/// The most lines of a CSV or TSV file the preview reads: the heading and 1000 lines (Q1 (b)). It shows those of them that fit one page at their own size (K-ql-md-width).
const SHOWN: usize = 1001;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("k0276-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The preview of `file` (every page, as Quick Look's preview asks: `--pages` not given) as a PDF, and the status `ql_render` printed.
fn preview(file: &Path, work: &Path) -> (i32, Vec<u8>) {
    let out = work.join(format!("{}.pdf", file.file_name().unwrap().to_string_lossy()));
    let output = Command::new(env!("CARGO_BIN_EXE_ql_render"))
        .arg(file)
        .arg(&out)
        .env("HOME", work)
        .env("IBIS_DATA_DIR", work)
        .env("IBIS_SETTINGS_DIR", work)
        .output()
        .expect("spawn ql_render");
    let status = String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|l| l.trim().parse::<i32>().ok())
        .unwrap_or_else(|| panic!("no status from ql_render: stdout={} stderr={}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)));
    (status, std::fs::read(&out).unwrap_or_default())
}

/// The pages of a PDF: their size (width, height in points) and their characters with their boxes.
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

    fn text(&mut self, page: usize) -> String {
        self.chars(page).into_iter().map(|(c, _)| c).collect()
    }

    fn display(&mut self, page: usize) -> Vec<DisplayCmd> {
        self.state.page_scene(page).expect("the page is read").display_list.clone()
    }
}

/// The box of the first place `word` is on the page (its characters in a row), if it is there.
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

fn mid_y(r: &PdfRect) -> f32 {
    (r.y0 + r.y1) / 2.0
}

/// The name of line `n` of a file (1 is the first line, the heading): the first cell of the line, so that each line is found on the page by it.
fn line_name(n: usize) -> String {
    format!("L{n:07}")
}

/// A table file of `lines` lines (the first the heading) and `columns` columns, cells separated by `sep`; the first cell of each line is its `line_name`, the last
/// column's heading `LASTCOLUMN`. `final_newline`: whether the last line ends with a line break.
fn table(lines: usize, columns: usize, sep: char, final_newline: bool) -> String {
    let mut s = String::new();
    for n in 1..=lines {
        let mut cells = vec![line_name(n)];
        for c in 1..columns {
            cells.push(if n == 1 { if c == columns - 1 { "LASTCOLUMN".to_string() } else { format!("Heading{c}") } } else { format!("{}", n * 10 + c) });
        }
        s.push_str(&cells.join(&sep.to_string()));
        if n < lines || final_newline {
            s.push('\n');
        }
    }
    s
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// The text on the page under the last line shown (farther from the first line than the last line is), apart from the table's lines.
fn under_the_last_line(chars: &[(char, PdfRect)], first: &PdfRect, last: &PdfRect) -> Vec<(char, PdfRect)> {
    let down = if mid_y(last) > mid_y(first) { 1.0 } else { -1.0 };
    let line_height = (last.y1 - last.y0).abs().max(1.0);
    chars.iter().filter(|(c, r)| !c.is_whitespace() && (mid_y(r) - mid_y(last)) * down > line_height * 0.75).cloned().collect()
}

/// The colours the text in `area` is painted with (glyph runs whose start is in it, glyph outlines and fills that fall in it).
fn colours_in(display: &[DisplayCmd], area: &PdfRect) -> Vec<[u8; 4]> {
    let grown = PdfRect { x0: area.x0 - 2.0, y0: area.y0 - 2.0, x1: area.x1 + 2.0, y1: area.y1 + 2.0 };
    let inside = |x: f32, y: f32| x >= grown.x0 && x <= grown.x1 && y >= grown.y0 && y <= grown.y1;
    let within = |b: &PdfRect| inside(b.x0.min(b.x1), b.y0.min(b.y1)) && inside(b.x0.max(b.x1), b.y0.max(b.y1));
    display
        .iter()
        .filter_map(|cmd| match cmd {
            DisplayCmd::DrawGlyphRun { origin, rgba, .. } | DisplayCmd::DrawStyledGlyphRun { origin, rgba, .. } if inside(origin.0, origin.1) => Some(*rgba),
            DisplayCmd::DrawPath { bounds, fill_rgba: Some(rgba), .. } if within(bounds) => Some(*rgba),
            _ => None,
        })
        .collect()
}

/// A grey: the three channels alike, neither black nor white.
fn grey(c: &[u8; 4]) -> bool {
    let (r, g, b) = (c[0] as i32, c[1] as i32, c[2] as i32);
    (r - g).abs() <= 12 && (g - b).abs() <= 12 && (64..=224).contains(&r)
}

/// The box around the characters `chars`.
fn around(chars: &[(char, PdfRect)]) -> PdfRect {
    PdfRect {
        x0: chars.iter().map(|(_, r)| r.x0.min(r.x1)).fold(f32::MAX, f32::min),
        y0: chars.iter().map(|(_, r)| r.y0.min(r.y1)).fold(f32::MAX, f32::min),
        x1: chars.iter().map(|(_, r)| r.x0.max(r.x1)).fold(f32::MIN, f32::max),
        y1: chars.iter().map(|(_, r)| r.y0.max(r.y1)).fold(f32::MIN, f32::max),
    }
}

/// A picture: its pixels in rows from the top, red, green and blue.
struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Picture {
    /// `P6`, the picture `pdftoppm` writes.
    fn ppm(bytes: &[u8]) -> Option<Picture> {
        let mut at = 0;
        let mut field = || {
            let start = at + bytes[at..].iter().position(|b| !b.is_ascii_whitespace())?;
            at = start + bytes[start..].iter().position(|b| b.is_ascii_whitespace())?;
            std::str::from_utf8(&bytes[start..at]).ok()
        };
        let (kind, width, height, depth) = (field()?, field()?.parse().ok()?, field()?.parse().ok()?, field()?);
        let rgb = bytes.get(at + 1..at + 1 + width * height * 3)?.to_vec();
        (kind == "P6" && depth == "255").then_some(Picture { width, height, rgb })
    }

    /// A BMP of 24 or 32 bits, the one `sips` writes (a clear pixel is white paper).
    fn bmp(bytes: &[u8]) -> Option<Picture> {
        let int = |at: usize| Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let (data, width, tall, each) = (int(10)? as usize, int(18)? as usize, int(22)?, *bytes.get(28)? as usize / 8);
        let (height, line) = (tall.unsigned_abs() as usize, (width * each).div_ceil(4) * 4);
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let from = data + line * if tall > 0 { height - 1 - y } else { y };
            for pixel in bytes.get(from..from + width * each)?.chunks(each) {
                let clear = each == 4 && pixel[3] == 0;
                rgb.extend(if clear { [255; 3] } else { [pixel[2], pixel[1], pixel[0]] });
            }
        }
        (bytes.starts_with(b"BM") && matches!(each, 3 | 4)).then_some(Picture { width, height, rgb })
    }

    /// The first page of the PDF at `pdf` as another program draws it (poppler's `pdftoppm`, or `sips` of macOS), `None` (said) where there is neither: the PDF's letters say what
    /// is written on the page, not what is seen of it.
    fn of_first_page(pdf: &Path) -> Option<Picture> {
        // `pdftoppm` puts `.ppm` after the name it is given.
        let made = pdf.with_file_name("picture");
        if Command::new("pdftoppm").args(["-r", "72", "-f", "1", "-l", "1", "-singlefile"]).arg(pdf).arg(&made).output().is_ok_and(|o| o.status.success()) {
            return Some(Picture::ppm(&std::fs::read(made.with_extension("ppm")).expect("pdftoppm's picture")).expect("a P6 picture"));
        }
        if cfg!(target_os = "macos") {
            let output = Command::new("sips").args(["-s", "format", "bmp"]).arg(pdf).arg("--out").arg(made.with_extension("bmp")).output().expect("sips");
            assert!(output.status.success(), "sips draws the page: {}", String::from_utf8_lossy(&output.stderr));
            return Some(Picture::bmp(&std::fs::read(made.with_extension("bmp")).expect("sips' picture")).expect("a BMP picture"));
        }
        eprintln!("skipped: no pdftoppm (poppler) here to draw the page with");
        None
    }

    /// The left and right ends (parts of the picture's width) of the pixels of the rows `rows` that `wanted` says yes to.
    fn ends(&self, rows: std::ops::Range<f32>, wanted: impl Fn(&[u8; 4]) -> bool) -> Option<(f32, f32)> {
        let row = |part: f32| ((part * self.height as f32) as usize).min(self.height);
        let columns = (row(rows.start)..row(rows.end)).flat_map(|y| (0..self.width).map(move |x| (x, y)));
        let (mut left, mut right) = (usize::MAX, 0);
        for (x, y) in columns {
            let p = &self.rgb[(y * self.width + x) * 3..][..3];
            if wanted(&[p[0], p[1], p[2], 255]) {
                left = left.min(x);
                right = right.max(x + 1);
            }
        }
        (left < right).then(|| (left as f32 / self.width as f32, right as f32 / self.width as f32))
    }

    /// How many pixels of the rows `rows` (parts of the picture's height, 0 the top) `wanted` says yes to.
    fn count(&self, rows: std::ops::Range<f32>, wanted: impl Fn(&[u8; 4]) -> bool) -> usize {
        let row = |part: f32| ((part * self.height as f32) as usize).min(self.height) * self.width * 3;
        self.rgb[row(rows.start)..row(rows.end)].chunks(3).filter(|p| wanted(&[p[0], p[1], p[2], 255])).count()
    }
}

/// What the preview of a table file of `lines` lines (the heading too) shows, checked: one page; every column (the last column's heading is on the page, inside it); the
/// file's first N lines and none after, N no more than `SHOWN` and fewer only where one more line would not fit one PDF page (K-ql-md-width: the cells at their own
/// size); under the last line shown a grey notice that says N when the file has more lines, nothing when not. N.
fn check_table(name: &str, text: &str, lines: usize, what: &str) -> usize {
    let work = tmp(name);
    let file = write(&work, name, text);
    let (status, pdf) = preview(&file, &work);
    assert_eq!(status, Status::Ok as i32, "{what}: the preview is drawn");
    let mut pages = Pages::read(&pdf);
    assert_eq!(pages.count(), 1, "{what}: one page, no page break (down or across)");
    let (width, height) = pages.size(0);
    let chars = pages.chars(0);
    let last_column = find(&chars, "LASTCOLUMN").unwrap_or_else(|| panic!("{what}: the last column is on the page"));
    assert!(last_column.x0.max(last_column.x1) <= width + 0.5, "{what}: the last column is inside the page ({:?}, page width {width})", last_column);
    let page_text: String = chars.iter().map(|(c, _)| *c).collect();
    let shown = (1..=lines.min(SHOWN)).rev().find(|n| page_text.contains(&line_name(*n))).unwrap_or_else(|| panic!("{what}: lines are shown"));
    for n in [1, 2, shown.saturating_sub(1).max(1), shown].into_iter().filter(|n| *n <= shown) {
        assert!(page_text.contains(&line_name(n)), "{what}: line {n} of the file is shown");
    }
    if lines > shown {
        assert!(!page_text.contains(&line_name(shown + 1)), "{what}: line {} of the file is not shown", shown + 1);
        assert!(!page_text.contains(&line_name(lines)), "{what}: the last line of the file is not shown");
    }
    let first = find(&chars, &line_name(1)).unwrap();
    let last = find(&chars, &line_name(shown)).unwrap();
    let notice = under_the_last_line(&chars, &first, &last);
    if lines > shown {
        assert!(!notice.is_empty(), "{what}: a notice is under the last line shown");
        let said: String = notice.iter().map(|(c, _)| *c).collect();
        assert!(said.contains(&shown.to_string()), "{what}: the notice says the {shown} lines shown: {said:?}");
        let colours = colours_in(&pages.display(0), &around(&notice));
        assert!(!colours.is_empty() && colours.iter().all(grey), "{what}: the notice is grey: {colours:?}");
        let body = colours_in(&pages.display(0), &last);
        assert!(!body.iter().all(grey), "{what}: the lines are not grey as the notice is: {body:?}");
        if shown < SHOWN && shown > 1 {
            let pitch = (mid_y(&find(&chars, &line_name(2)).unwrap()) - mid_y(&first)).abs();
            assert!(height + pitch > 14_400.0 - 0.5, "{what}: {shown} lines, where one more ({pitch} pt) would still fit the page ({height} pt of 14,400)");
        }
    } else {
        let said: String = notice.iter().map(|(c, _)| *c).collect();
        assert!(said.is_empty(), "{what}: nothing under the last line when every line is shown: {said:?}");
    }
    let _ = std::fs::remove_dir_all(&work);
    shown
}

/// N, the lines of a table of 5 columns whose lines are as high as a line of text that the preview shows under its notice (K-ql-md-width): what a file of 1500 lines shows.
fn lines_with_the_notice(sep: char, ext: &str) -> usize {
    check_table(&format!("probe.{ext}"), &table(1500, 5, sep, true), 1500, &format!("{ext}, 1500 lines"))
}

/// T01, T02, T05 (R1, R2, R4, R5): a CSV and a TSV of 1500 lines and 40 columns (wider than a printed page, longer than one): one page as wide as the columns, the heading
/// and the first 1000 lines under it, a grey notice under them.
#[test]
fn k0276_t01_a_long_wide_table_is_one_page_of_1000_lines_and_a_grey_notice() {
    for (sep, ext) in [(',', "csv"), ('\t', "tsv")] {
        check_table(&format!("wide.{ext}"), &table(1500, 40, sep, true), 1500, ext);
    }
}

/// T03, T04 (R4, R5): the boundaries of the limit. K-ql-md-width (the user's way 1) moved it from the heading and 1000 lines to the lines that fit one page at their own
/// size: N with the notice under them, N + 1 without it (the notice's row is a line's). A file of N + 1 lines (with and without the last line break) shows every line and
/// no notice; one of N + 2 shows N, and the notice.
#[test]
fn k0276_t03_the_lines_that_fit_have_no_notice_and_one_more_has_it() {
    for (sep, ext) in [(',', "csv"), ('\t', "tsv")] {
        let n = lines_with_the_notice(sep, ext);
        assert!(n < 1000, "{ext}: lines as high as a line of text do not all fit at their own size: {n}");
        let all = check_table(&format!("fit.{ext}"), &table(n + 1, 5, sep, true), n + 1, &format!("{ext}, {} lines", n + 1));
        assert_eq!(all, n + 1, "{ext}: {} lines are all shown", n + 1);
        let all = check_table(&format!("fit-no-final-newline.{ext}"), &table(n + 1, 5, sep, false), n + 1, &format!("{ext}, {} lines, no last line break", n + 1));
        assert_eq!(all, n + 1, "{ext}: {} lines without the last line break are all shown", n + 1);
        let cut = check_table(&format!("one-more.{ext}"), &table(n + 2, 5, sep, true), n + 2, &format!("{ext}, {} lines", n + 2));
        assert_eq!(cut, n, "{ext}: {} lines show {n} and the notice", n + 2);
    }
}

/// T06 (R4, the ends): a file of the heading only, of 2 lines, and an empty file: drawn, one page, no notice; the empty one is no failure.
#[test]
// (Passes on main, 2026-12-16, and must still after the change: a guard.)
fn k0276_t06_short_and_empty_tables() {
    for (sep, ext) in [(',', "csv"), ('\t', "tsv")] {
        check_table(&format!("heading-only.{ext}"), &table(1, 3, sep, true), 1, &format!("{ext}, the heading only"));
        check_table(&format!("two.{ext}"), &table(2, 3, sep, true), 2, &format!("{ext}, 2 lines"));
        let work = tmp(&format!("empty-{ext}"));
        let file = write(&work, &format!("empty.{ext}"), "");
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{ext}: an empty file is drawn (a blank page, not a failure)");
        assert_eq!(Pages::read(&pdf).count(), 1, "{ext}: an empty file is one page");
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// The benchmark file `test/benchmark/<name>` (1,000,000 lines and a heading, 20 columns; made by `scripts/benchmark-data/gen_csv.py`, the TSV the same with tabs), or `None`
/// (said) where it is not: it is made by hand and never committed nor in the shared test data, so a tree without it is not in want of it (not through `test_fixture`, whose
/// `IBIS_REQUIRE_FIXTURES` would fail the morning's run on a tree that never has it).
fn benchmark(name: &str) -> Option<PathBuf> {
    let path = root().join("test/benchmark").join(name);
    if path.is_file() {
        return Some(path);
    }
    eprintln!("skipped: test/benchmark/{name} is not in this tree: make it as test/benchmark/README.md says (the TSV is the CSV with tabs)");
    None
}

/// T07 (R1, R4, R5): the user's file, kpi-1m-rows (1,000,001 lines, 20 columns, 116 MB; Quick Look reads the first 4 MiB on macOS): one page, the heading and the
/// first lines under it, as many as fit the page at their own size (K-ql-md-width; before: 1000), not the 1001st under the heading.
#[test]
fn k0276_t07_the_million_line_files_show_their_first_lines_on_one_page() {
    for name in ["kpi-1m-rows.csv", "kpi-1m-rows.tsv"] {
        let Some(file) = benchmark(name) else { continue };
        let work = tmp(name);
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        let mut pages = Pages::read(&pdf);
        assert_eq!(pages.count(), 1, "{name}: one page");
        let text = pages.text(0);
        // Line 2 is 2000/01/01, line 1002 the 1001st day (2002/09/27). (How a date cell is shown is the app's; the test reads the file's form.)
        for (date, shown) in [("2000/01/01", true), ("2002/09/27", false)] {
            assert_eq!(text.contains(date), shown, "{name}: {date} {}", if shown { "is shown" } else { "is not shown" });
        }
        assert!(text.contains("Support"), "{name}: the last column (Support) is on the page");
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// T08 (R6): the preview of the 1,000,000-line CSV and TSV is made in less than the system's viewer takes to show the CSV (2 s; the TSV 4 s: the CSV's is the bound for
/// both, as both show the same 1000 lines). The time of the whole `ql_render` process (reading, drawing, the PDF), the file already read once (the system's cache),
/// the slowest of 3. Release build only, on the Mac (as the user measured).
#[test]
#[ignore = "K0276: 速さ。release で流す"]
fn k0276_t08_the_million_line_preview_is_faster_than_the_system_viewer() {
    assert!(!cfg!(debug_assertions), "T08 measures a release build: cargo test --release");
    for name in ["kpi-1m-rows.csv", "kpi-1m-rows.tsv"] {
        let Some(file) = benchmark(name) else { continue };
        let work = tmp(&format!("speed-{name}"));
        let _ = preview(&file, &work);
        let mut slowest = 0.0f64;
        for _ in 0..3 {
            let start = ibis_office_base::clock::Instant::now();
            let (status, _) = preview(&file, &work);
            let took = start.elapsed().as_secs_f64();
            assert_eq!(status, Status::Ok as i32, "{name}: drawn");
            slowest = slowest.max(took);
        }
        // Beside the system's own viewer, as the user measured it (CSV 2 s or less, TSV about 4 s): the design's table 4.1 is made from these lines.
        let system = if name.ends_with(".csv") { "2 s or less" } else { "about 4 s" };
        eprintln!("K0276 T08: {name}: ibisOffice {slowest:.2} s (the slowest of 3), the system's viewer {system}");
        assert!(slowest < 2.0, "{name}: {slowest:.2} s, not less than 2 s");
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// A Markdown file of `paragraphs` paragraphs (each named `P0001`...), a line of 400 characters with no space, and a table of 20 columns (the last heading `LASTCOLUMN`).
fn markdown(paragraphs: usize) -> String {
    let mut s = String::from("# K0276\n\n");
    s.push_str(&"x".repeat(400));
    s.push_str("\n\n");
    let heads: Vec<String> = (1..20).map(|c| format!("Heading{c}")).chain(["LASTCOLUMN".to_string()]).collect();
    s.push_str(&format!("| {} |\n|{}\n", heads.join(" | "), " --- |".repeat(20)));
    s.push_str(&format!("| {} |\n\n", (1..=20).map(|c| format!("cell{c}")).collect::<Vec<_>>().join(" | ")));
    for n in 1..=paragraphs {
        s.push_str(&format!("P{n:04} The paragraphs of a long Markdown file, more than a printed page holds.\n\n"));
    }
    s
}

/// The widths of portrait paper a Markdown file is printed on (A4 and US Letter, in points).
const PORTRAIT_WIDTHS: [f32; 2] = [595.28, 612.0];

/// T09, T10 (R3, R7): a Markdown file longer than many printed pages, with a line of 400 characters and a table of 20 columns: one page, of portrait paper's width
/// (A4 or Letter), taller than wide; nothing reaches past the page's right edge; the first and the last paragraph are on it.
#[test]
fn k0276_t09_markdown_is_one_portrait_page_with_nothing_past_its_edge() {
    let work = tmp("md");
    let file = write(&work, "long.md", &markdown(300));
    let (status, pdf) = preview(&file, &work);
    assert_eq!(status, Status::Ok as i32, "drawn");
    let mut pages = Pages::read(&pdf);
    assert_eq!(pages.count(), 1, "one page, no page break");
    let (width, height) = pages.size(0);
    assert!(PORTRAIT_WIDTHS.iter().any(|w| (width - w).abs() < 1.0), "portrait paper's width: {width}");
    assert!(height > width, "taller than wide: {width} x {height}");
    let chars = pages.chars(0);
    let past: Vec<char> = chars.iter().filter(|(_, r)| r.x0.max(r.x1) > width + 0.5).map(|(c, _)| *c).take(20).collect();
    assert!(past.is_empty(), "nothing past the right edge (no scrolling across): {past:?}");
    let text: String = chars.iter().map(|(c, _)| *c).collect();
    for p in ["P0001", "P0300", "LASTCOLUMN"] {
        assert!(text.contains(p), "{p} is on the page");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// T11 (R3, the ends): a Markdown file of one line, and an empty one: one page of portrait width each.
#[test]
// (Passes on main, 2026-12-16, and must still after the change: a guard.)
fn k0276_t11_short_and_empty_markdown() {
    let work = tmp("md-short");
    for (name, text) in [("one.md", "One line.\n"), ("empty.md", "")] {
        let file = write(&work, name, text);
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        let pages = Pages::read(&pdf);
        assert_eq!(pages.count(), 1, "{name}: one page");
        let (width, _) = pages.size(0);
        assert!(PORTRAIT_WIDTHS.iter().any(|w| (width - w).abs() < 1.0), "{name}: portrait paper's width: {width}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// T12 (R8, what is not touched): the other formats keep their printed pages in the preview: a Word document of several pages is still several pages of its paper; a
/// workbook's printed pages and a presentation's slides are each no larger than a sheet of paper or a slide.
#[test]
fn k0276_t12_the_other_formats_keep_their_pages() {
    let work = tmp("other-formats");
    for (name, several) in [("docx-report.docx", true), ("ibis-src.xlsx", false), ("cmyk-icc-ramps.pptx", false)] {
        let file = root().join("test/editing").join(name);
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        let pages = Pages::read(&pdf);
        if several {
            assert!(pages.count() > 1, "{name}: a document of several pages keeps them: {}", pages.count());
        }
        let sizes: Vec<(f32, f32)> = (0..pages.count()).map(|p| pages.size(p)).collect();
        assert!(sizes.iter().all(|(w, h)| *w < 1100.0 && *h < 1100.0), "{name}: each page is a sheet of paper or a slide: {sizes:?}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// T13 (Q2 (b), the thumbnail; an iPhone's preview asks for a few pages): asked for the first page only (`--pages 1`), a long and wide CSV is drawn as the top of the
/// table only: one page, the heading and the first lines on it, not the 51st line under the heading (line 52 of the file), the page not much taller than wide. The user:
/// 「サムネイルのときは、50行ぐらい読むだけで良い。」
#[test]
// (Passes on main, 2026-12-16, and must still after the change: a guard.)
fn k0276_t13_the_thumbnail_is_the_top_of_the_table() {
    let work = tmp("thumb");
    let file = write(&work, "long.csv", &table(1500, 40, ',', true));
    let out = work.join("thumb.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_ql_render")).arg(&file).arg(&out).arg("--pages").arg("1").env("HOME", &work).env("IBIS_DATA_DIR", &work).output().expect("spawn");
    assert!(output.status.success(), "ql_render ends well");
    let mut pages = Pages::read(&std::fs::read(&out).expect("a PDF"));
    assert_eq!(pages.count(), 1, "one page");
    let text = pages.text(0);
    assert!(text.contains(&line_name(1)) && text.contains(&line_name(2)), "the heading and the first line are on it");
    assert!(!text.contains(&line_name(52)), "not the 51st line under the heading: the thumbnail reads about 50 lines");
    let (w, h) = pages.size(0);
    assert!(h <= w * 2.0, "the top of the table, not the whole of it: {w} x {h}");
    let _ = std::fs::remove_dir_all(&work);
}

/// T21 (Q2 (b), R6): the thumbnail of the 1,000,000-line CSV and TSV reads about 50 lines only (the user: 「サムネイルのときは、50行ぐらい読むだけで良い。」): made in less
/// than 1 s (release, the slowest of 3), and the 51st line under the heading is not on it.
#[test]
#[ignore = "K0276: 速さ。release で流す"]
fn k0276_t21_the_thumbnail_of_a_million_lines_is_quick() {
    assert!(!cfg!(debug_assertions), "T21 measures a release build: cargo test --release");
    for name in ["kpi-1m-rows.csv", "kpi-1m-rows.tsv"] {
        let Some(file) = benchmark(name) else { continue };
        let work = tmp(&format!("thumb-{name}"));
        let _ = timed(&file, &work, &["--pages", "1"]);
        let mut slowest = 0.0f64;
        for _ in 0..3 {
            let (took, status, _, _) = timed(&file, &work, &["--pages", "1"]);
            assert_eq!(status, Status::Ok as i32, "{name}: drawn");
            slowest = slowest.max(took);
        }
        eprintln!("K0276 T21: {name}: thumbnail {slowest:.2} s (the slowest of 3)");
        assert!(slowest < 1.0, "{name}: thumbnail {slowest:.2} s, not less than 1 s");
        let mut pages = Pages::read(&std::fs::read(work.join("timed.pdf")).unwrap());
        // The 51st line under the heading is the 51st day: 2000/02/20.
        assert!(!pages.text(0).contains("2000/02/20"), "{name}: the 51st line under the heading is not on the thumbnail");
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// T22 (Q3 (a)): a CSV whose lines are long (900 lines of about 6,000 bytes, 5.4 MB) is cut where Quick Look stops reading (4 MiB on macOS, 1 MiB elsewhere) before line
/// 1001: one page, the lines read, the last line of the file not shown, and a grey notice under the last line shown (the file is not shown whole).
#[test]
fn k0276_t22_a_file_cut_before_1000_lines_has_the_notice_too() {
    let work = tmp("cut");
    let long = "y".repeat(6000);
    let text: String = (1..=900).map(|n| format!("{},{long}\n", line_name(n))).collect();
    let file = write(&work, "long-lines.csv", &text);
    let (status, pdf) = preview(&file, &work);
    assert_eq!(status, Status::Ok as i32, "drawn");
    let mut pages = Pages::read(&pdf);
    assert_eq!(pages.count(), 1, "one page");
    let chars = pages.chars(0);
    let page_text: String = chars.iter().map(|(c, _)| *c).collect();
    assert!(!page_text.contains(&line_name(900)), "the last line of the file is not shown (the file is cut)");
    let last = (1..900).rev().find(|n| page_text.contains(&line_name(*n))).expect("some lines are shown");
    let notice = under_the_last_line(&chars, &find(&chars, &line_name(1)).unwrap(), &find(&chars, &line_name(last)).unwrap());
    let notice: Vec<(char, PdfRect)> = notice.into_iter().filter(|(c, _)| *c != 'y').collect();
    assert!(!notice.is_empty(), "a notice is under line {last}, the last shown");
    let colours = colours_in(&pages.display(0), &around(&notice));
    assert!(!colours.is_empty() && colours.iter().all(grey), "the notice is grey: {colours:?}");
    let _ = std::fs::remove_dir_all(&work);
}

/// T23 (R5, the notice whole): in the longest languages and in Arabic and Hebrew, under a narrow table of one column, a table whose page is as high as a PDF page may be
/// (at 100 % since K-ql-md-width: the lines that fit it) and one whose page is as wide (its scale under 100 %): every letter of the notice is on the page, inside it, under the last line, and the row's letters are whole (none
/// reaches the page's foot).
#[test]
fn k0276_t23_the_notice_is_whole_in_every_language_and_at_the_limit() {
    // 300 columns of one digit: wider than a PDF page, and short enough to be read whole (1 MiB).
    let wide: String = (1..=1002).map(|n| format!("{}{}\n", line_name(n), ",1".repeat(299))).collect();
    let tables = [("narrow", table(1002, 1, ',', true)), ("wide", wide)];
    for language in ["ja", "en", "de", "ru", "ar", "he"] {
        for (kind, text) in &tables {
            if *kind == "wide" && language != "ja" {
                continue;
            }
            let what = format!("{language}, {kind}");
            let work = tmp(&format!("notice-{language}-{kind}"));
            write(&work, "settings.txt", &format!("app.language={language}\n"));
            let file = write(&work, "t.csv", text);
            let (status, pdf) = preview(&file, &work);
            assert_eq!(status, Status::Ok as i32, "{what}: drawn");
            if let Some(dir) = std::env::var_os("K0276_KEEP") {
                std::fs::write(Path::new(&dir).join(format!("{language}-{kind}.pdf")), &pdf).unwrap();
            }
            let mut pages = Pages::read(&pdf);
            assert_eq!(pages.count(), 1, "{what}: one page");
            let (width, height) = pages.size(0);
            assert!(width <= 14_400.0 && height <= 14_400.0 && width.max(height) > 14_000.0, "{what}: the page is at a PDF page's limit: {width} x {height}");
            let chars = pages.chars(0);
            let first = find(&chars, &line_name(1)).unwrap();
            let (shown, last) = (1..=SHOWN).rev().find_map(|n| find(&chars, &line_name(n)).map(|r| (n, r))).unwrap_or_else(|| panic!("{what}: lines are shown"));
            let notice = under_the_last_line(&chars, &first, &last);
            let language_of = Language::from_code(language).expect("a language");
            let form = format!("quicklook.table-preview-head#{}", ibis_office_base::i18n::plural_category(language_of, shown as u64));
            let words = ibis_office_base::i18n::lookup_in(language_of, &form).expect("the notice's words").replace("{n}", &shown.to_string());
            let said: String = notice.iter().map(|(c, _)| *c).collect();
            assert!(said.contains(&shown.to_string()) || matches!(language, "ar" | "he"), "{what}: the notice says the {shown} lines shown: {said:?}");
            // Arabic and Hebrew: the joined forms CoreText draws are not read back one letter each from the PDF (the Mac, 2026-12-18), so the picture says they are whole.
            let right_to_left = matches!(language, "ar" | "he");
            if !right_to_left {
                assert_eq!(notice.len(), words.chars().filter(|c| !c.is_whitespace()).count(), "{what}: every letter of {words:?} is drawn: {said:?}");
                let place = around(&notice);
                assert!(place.x0 >= 0.0 && place.x1 <= width && place.y0.min(place.y1) >= 0.0 && place.y0.max(place.y1) <= height, "{what}: inside the page ({width} x {height}): {place:?}");
            }
            // Seen whole: the grey under the last line starts where the lines do (not cut at the sheet's edge), ends inside the page and is as long as its words are at
            // least (a third of the line's height a letter).
            if *kind == "narrow"
                && let Some(picture) = Picture::of_first_page(&work.join("t.csv.pdf"))
            {
                let foot = if mid_y(&first) < mid_y(&last) { last.y0.max(last.y1) } else { height - last.y0.min(last.y1) };
                let line = (last.y1 - last.y0).abs();
                let (left, right) = picture.ends(foot / height..1.0, grey).unwrap_or_else(|| panic!("{what}: the notice is seen"));
                let (left, right) = (left * width, right * width);
                assert!(left >= first.x0.min(first.x1) - 1.0 && right < width, "{what}: the notice is seen from {left} to {right}, from where the lines start ({}) and inside the page ({width})", first.x0);
                let least = words.chars().count() as f32 * line / 3.0;
                assert!(right - left >= least, "{what}: the notice is seen {} pt long, not the {least} pt its {} letters take at least", right - left, words.chars().count());
            } else if right_to_left {
                assert_eq!(notice.len(), words.chars().filter(|c| !c.is_whitespace()).count(), "{what}: every letter of {words:?} is drawn (no picture of the page here): {said:?}");
            }
            let _ = std::fs::remove_dir_all(&work);
        }
    }
}

/// T26 (R5, the notice seen): the page drawn as a picture by another program has grey pixels under the last line where there is a notice and nothing there where there is none,
/// in Japanese and in English. The letters in the PDF do not say so: under the end of the slide they are written and cut away (the Mac's Japanese, 2026-12-18).
#[test]
fn k0276_t26_the_notice_is_seen_in_a_picture_of_the_page() {
    for language in ["ja", "en"] {
        for (sep, ext) in [(',', "csv"), ('\t', "tsv")] {
            // N + 1 lines are all shown, N + 2 are cut to N and the notice (T03).
            let n = lines_with_the_notice(sep, ext);
            for lines in [n + 1, n + 2] {
                let what = format!("{language}, {ext}, {lines} lines");
                let work = tmp(&format!("seen-{language}-{ext}-{lines}"));
                write(&work, "settings.txt", &format!("app.language={language}\n"));
                let (status, pdf) = preview(&write(&work, &format!("t.{ext}"), &table(lines, 5, sep, true)), &work);
                assert_eq!(status, Status::Ok as i32, "{what}: drawn");
                let Some(picture) = Picture::of_first_page(&work.join(format!("t.{ext}.pdf"))) else { return };
                let mut pages = Pages::read(&pdf);
                let (_, height) = pages.size(0);
                let chars = pages.chars(0);
                let shown = if lines > n + 1 { n } else { lines };
                let (first, last) = (find(&chars, &line_name(1)).unwrap(), find(&chars, &line_name(shown)).unwrap());
                // The last line and what is under it, from the top.
                let (top, foot) = if mid_y(&first) < mid_y(&last) { (last.y0.min(last.y1), last.y0.max(last.y1)) } else { (height - last.y0.max(last.y1), height - last.y0.min(last.y1)) };
                let inked = picture.count(top / height..foot / height, |c| c[0] < 200);
                assert!(inked > 50, "{what}: the last line is seen at {top}..{foot} of {height}: {inked} pixels");
                let seen = picture.count(foot / height..1.0, |c| c[0] < 250);
                let greys = picture.count(foot / height..1.0, grey);
                if lines > shown {
                    assert!(greys > 100, "{what}: the notice is seen under the last line: {greys} grey pixels, {seen} not white");
                } else {
                    assert_eq!(seen, 0, "{what}: nothing under the last line");
                }
                let _ = std::fs::remove_dir_all(&work);
            }
        }
    }
}

/// T24 (R1, R5): cells of long text, the page as wide as a PDF page may be and drawn at many scales: one page with the notice under the last line, not the notice cut away
/// (under 300 rows, where the grid goes on past the table) nor on a page of its own (many rows, each rounded up at the scale).
#[test]
fn k0276_t24_the_notice_stays_on_the_page_at_every_scale() {
    for letters in [1500usize, 2400, 2700, 3000, 4000, 6000, 12_000] {
        let work = tmp(&format!("scale-{letters}"));
        let long = "y".repeat(letters);
        let text: String = (1..=5_400_000 / letters).map(|n| format!("{},{long}\n", line_name(n))).collect();
        let file = write(&work, "long.csv", &text);
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{letters} letters: drawn");
        let mut pages = Pages::read(&pdf);
        assert_eq!(pages.count(), 1, "{letters} letters: one page");
        let chars = pages.chars(0);
        let (shown, last) = (1..=1001).rev().find_map(|n| find(&chars, &line_name(n)).map(|r| (n, r))).expect("some lines are shown");
        let notice = under_the_last_line(&chars, &find(&chars, &line_name(1)).unwrap(), &last);
        let said: String = notice.iter().map(|(c, _)| *c).filter(|c| *c != 'y').collect();
        assert!(said.contains(&shown.to_string()), "{letters} letters: the notice is under the last line and says the {shown} lines shown: {said:?}");
        let _ = std::fs::remove_dir_all(&work);
    }
}

/// T25 (R1): a table drawn at 100 % has the paper it had: its rows, a quarter of an inch at the head and the foot and as much for the last line; one with the notice (cut
/// where Quick Look stops reading, before it is as high as a PDF page) is the notice's row higher, and no more.
#[test]
fn k0276_t25_the_paper_of_a_table_at_full_size() {
    let work = tmp("paper");
    let size = |name: &str, text: &str| {
        let (status, pdf) = preview(&write(&work, name, text), &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        Pages::read(&pdf)
    };
    let (ten, thirty) = (size("ten.csv", &table(10, 3, ',', true)).size(0), size("thirty.csv", &table(30, 3, ',', true)).size(0));
    let row = (thirty.1 - ten.1) / 20.0;
    assert!((10.0..30.0).contains(&row), "the rows are as high as a line of text: {row}");
    assert!((ten.1 - (10.0 * row + 54.0)).abs() < 0.1, "10 rows of {row} pt and 54 pt round them: {}", ten.1);
    assert!((ten.0 - thirty.0).abs() < 0.1, "as wide: {} and {}", ten.0, thirty.0);
    // A letter of 4 bytes: 520 of them a line come to the end of what is read while the page is neither as high nor as wide as it may be.
    let long = "\u{20bb7}".repeat(520);
    let text: String = (1..=2300).map(|n| format!("{},{long}\n", line_name(n))).collect();
    let mut pages = size("cut.csv", &text);
    assert_eq!(pages.count(), 1, "one page");
    let (width, height) = pages.size(0);
    if cfg!(target_os = "macos") {
        // 4 MiB are read there: 1000 lines, higher than a PDF page at 100 %.
        assert!(height <= 14_400.0);
    } else {
        assert!(width < 14_000.0 && height < 14_000.0, "at 100 %: {width} x {height}");
        let text = pages.text(0);
        let shown = (1..=1001).rev().find(|n| text.contains(&line_name(*n))).unwrap();
        assert!(text.contains(&format!("{shown}")), "the notice is there and says the {shown} lines shown");
        assert!((height - ((shown + 1) as f32 * row + 54.0)).abs() < 0.1, "{shown} lines and the notice's, {row} pt each, and 54 pt: {height}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// The time `ql_render` takes for `file` (`extra`: more arguments), its status, the PDF's size in bytes and its first page's size.
fn timed(file: &Path, work: &Path, extra: &[&str]) -> (f64, i32, usize, (f32, f32)) {
    let out = work.join("timed.pdf");
    let start = ibis_office_base::clock::Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_ql_render")).arg(file).arg(&out).args(extra).env("HOME", work).env("IBIS_DATA_DIR", work).env("IBIS_SETTINGS_DIR", work).output().expect("spawn");
    let took = start.elapsed().as_secs_f64();
    let status = String::from_utf8_lossy(&output.stdout).lines().find_map(|l| l.trim().parse::<i32>().ok()).unwrap_or(-1);
    let pdf = std::fs::read(&out).unwrap_or_default();
    let size = if pdf.is_empty() { (0.0, 0.0) } else { Pages::read(&pdf).size(0) };
    (took, status, pdf.len(), size)
}

/// T17 (R4, R6, R10; the grounds of the limit): the CSV cut to 1000, 2000, 5000 and 10,000 lines (20 columns as kpi-1m-rows), drawn as the preview, and under
/// the memory an iOS extension has (`--budget-mb 120`): the time, the PDF's size and the page's height, printed as a table for the design (`K0276.md` 4.1). What
/// is asked of the 1000 lines: drawn under the iOS budget, in less than 2 s, its page no higher than a PDF page may be (14,400 units, ISO 32000-1 annex C).
#[test]
#[ignore = "K0276: 測る。release で流す"]
fn k0276_t17_the_grounds_of_1000_lines() {
    let work = tmp("grounds");
    let mut rows = vec!["lines\tseconds\tpdf_bytes\tpage_height_pt\tstatus_ios_budget".to_string()];
    for lines in [1000usize, 2000, 5000, 10_000] {
        let file = write(&work, &format!("l{lines}.csv"), &table(lines + 1, 20, ',', true));
        let (took, status, bytes, (_, height)) = timed(&file, &work, &[]);
        let (_, ios, _, _) = timed(&file, &work, &["--budget-mb", "120"]);
        rows.push(format!("{lines}\t{took:.2}\t{bytes}\t{height:.0}\t{ios}"));
        assert_eq!(status, Status::Ok as i32, "{lines} lines: drawn");
        if lines == 1000 {
            assert_eq!(ios, Status::Ok as i32, "1000 lines: drawn within the iOS extension's memory");
            assert!(took < 2.0, "1000 lines: {took:.2} s");
            assert!(height <= 14_400.0, "1000 lines: the page is {height} pt high, over a PDF page's limit");
        }
    }
    eprintln!("K0276 T17:\n{}", rows.join("\n"));
    let _ = std::fs::remove_dir_all(&work);
}

/// T18 (R2, the ends; Q4): a table as wide as a sheet can be (16,384 columns) and a cell of 20,000 characters: drawn, not refused, the PDF read; and no page larger than a PDF
/// page may be (14,400 units on a side, ISO 32000-1 annex C), so that every viewer shows it. (How what does not fit is shown is the user's Q4; this asks only the limit.)
#[test]
// (Passes on main, 2026-12-16, and must still after the change: a guard.)
fn k0276_t18_a_very_wide_table_stays_within_a_pdf_page() {
    let work = tmp("very-wide");
    let long_cell = "w".repeat(20_000);
    for (name, text) in [("cols16384.csv", table(3, 16_384, ',', true)), ("long-cell.tsv", format!("{}\tB\n{long_cell}\tb\n", line_name(1)))] {
        let file = write(&work, name, &text);
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        let pages = Pages::read(&pdf);
        for p in 0..pages.count() {
            let (w, h) = pages.size(p);
            assert!(w <= 14_400.0 && h <= 14_400.0, "{name}: page {p} is {w} x {h} pt, over a PDF page's limit");
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// T19 (R4, the encodings): a CSV in Shift_JIS, one in UTF-8 with a BOM and a TSV in UTF-16 (little-endian, with its BOM) of 1002 lines with Japanese: one page, the
/// Japanese read as it is, the last line shown too (K-ql-md-width: the lines that fit the page at their own size; before: line 1001), and line 1002 not.
#[test]
fn k0276_t19_encodings() {
    let text = |sep: char| -> String {
        let mut s = String::new();
        for n in 1..=1002 {
            s.push_str(&format!("{}{sep}\u{65e5}\u{672c}\u{8a9e}{n}\n", line_name(n)));
        }
        s
    };
    let work = tmp("encodings");
    // Shift_JIS of "日本語" is 93 FA 96 7B 8C EA: written byte by byte (the text is ASCII but for these three).
    let sjis: Vec<u8> = text(',').replace("\u{65e5}\u{672c}\u{8a9e}", "\u{1}").bytes().flat_map(|b| if b == 1 { vec![0x93, 0xFA, 0x96, 0x7B, 0x8C, 0xEA] } else { vec![b] }).collect();
    let bom_utf8: Vec<u8> = [&[0xEF, 0xBB, 0xBF][..], text(',').as_bytes()].concat();
    let utf16: Vec<u8> = [0xFFu8, 0xFE].into_iter().chain(text('\t').encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
    for (name, bytes) in [("sjis.csv", sjis), ("bom.csv", bom_utf8), ("utf16.tsv", utf16)] {
        let file = work.join(name);
        std::fs::write(&file, bytes).unwrap();
        let (status, pdf) = preview(&file, &work);
        assert_eq!(status, Status::Ok as i32, "{name}: drawn");
        let mut pages = Pages::read(&pdf);
        assert_eq!(pages.count(), 1, "{name}: one page");
        let t = pages.text(0);
        let shown = (1..=1002).rev().find(|n| t.contains(&line_name(*n))).unwrap_or_else(|| panic!("{name}: lines are shown"));
        assert!(t.contains(&format!("\u{65e5}\u{672c}\u{8a9e}{shown}")), "{name}: the Japanese of line {shown}, the last shown, is read as it is");
        assert!(!t.contains("\u{65e5}\u{672c}\u{8a9e}1002"), "{name}: line 1002 is not shown");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// T20 (R2, R3, right to left): a CSV of Arabic and Hebrew cells (1002 lines) and a Markdown file of Arabic paragraphs: one page each; the text is there; nothing past the
/// Markdown page's edge; the CSV's notice.
#[test]
fn k0276_t20_right_to_left() {
    let work = tmp("rtl");
    let arabic = "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}";
    let hebrew = "\u{05e9}\u{05dc}\u{05d5}\u{05dd}";
    let mut csv = String::new();
    // The heading names its last column as `table` does: `check_table` finds the last column by it.
    csv.push_str(&format!("{},{arabic},LASTCOLUMN\n", line_name(1)));
    for n in 2..=1002 {
        csv.push_str(&format!("{},{arabic},{hebrew}\n", line_name(n)));
    }
    check_table("rtl.csv", &csv, 1002, "Arabic and Hebrew CSV");
    let md: String = (1..=200).map(|n| format!("{arabic} {hebrew} {n}\n\n")).collect();
    let file = write(&work, "rtl.md", &md);
    let (status, pdf) = preview(&file, &work);
    assert_eq!(status, Status::Ok as i32, "rtl.md: drawn");
    let mut pages = Pages::read(&pdf);
    assert_eq!(pages.count(), 1, "rtl.md: one page");
    let (width, _) = pages.size(0);
    assert!(PORTRAIT_WIDTHS.iter().any(|w| (width - w).abs() < 1.0), "rtl.md: portrait paper's width: {width}");
    let chars = pages.chars(0);
    assert!(chars.iter().all(|(_, r)| r.x0.max(r.x1) <= width + 0.5 && r.x0.min(r.x1) >= -0.5), "rtl.md: nothing past the page's edges");
    let _ = std::fs::remove_dir_all(&work);
}
