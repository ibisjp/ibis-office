// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #461, the rest: what the attached files showed differently from Word and PowerPoint, one rule a test
//! (`tasks/doc/test-design/issue-461-rest.md`). The files are `test/fixtures/issue461/` (`scripts/corpus/issue461_rest_fixtures.py`), the
//! right answers `test/fixtures/issue461/office.windows.tsv`: Microsoft 365 for Windows (Word and PowerPoint through `office_truth_win.ps1`,
//! 2026-12-22), read by `scripts/corpus/issue461_rest_truth.py` the way these tests read ibisOffice's PDF (points from the page's top left,
//! y down).
//!
//! All of them failed before the fix (each also has a guard that passed); T01 to T10 pass since it (`all()`).

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};

const DIR: &str = "test/fixtures/issue461";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue461_rest_t01_paragraph_objects_are_placed_from_the_paragraphs_own_top", t01_own_paragraph_objects as fn()),
        ("shell::issue461_rest_t02_a_table_after_a_paragraph_is_not_pushed_below_its_lower_object", t02_table_after_paragraph_object),
        ("shell::issue461_rest_t03_spaces_and_brackets_of_rtl_runs_separate_english_runs", t03_rtl_run_neutrals),
        ("shell::issue461_rest_t04_a_dash_ending_a_line_stays_after_the_word_before_it", t04_dash_at_line_end),
        ("shell::issue461_rest_t05_bismillah_u_fdfd_is_calibris_whole_ligature", t05_bismillah),
        ("shell::issue461_rest_t06_a_control_bound_to_the_author_shows_the_author", t06_author_bound_control),
        ("shell::issue461_rest_t07_a_missing_family_with_a_weight_word_falls_back_to_the_regular_face", t07_missing_face_weight_word),
        ("shell::issue461_rest_t08_issue_file_digital_principal_is_eight_pages", t08_issue_file_pages),
        ("shell::issue461_rest_t09_a_table_row_under_an_objects_band_goes_below_it", t09_table_rows_under_object_band),
        ("shell::issue461_rest_t10_bismillah_in_a_cell_and_a_shape_is_calibris_whole_ligature", t10_bismillah_cell_and_shape),
    ]
}

/// (T08 passes since the Mathematical Alphanumeric Symbols of its equations, plain text in Cambria Math and not OMML, are drawn in Cambria Math at its widths: `fallback_typeface_east_asian`.)
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

// ----- the answers -----

/// The rows of `office.windows.tsv` (file, key, value).
fn office_rows() -> Vec<[String; 3]> {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(DIR).join("office.windows.tsv")).expect("office.windows.tsv");
    tsv.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() == 3).then(|| [c[0].to_string(), c[1].to_string(), c[2].to_string()])
        })
        .collect()
}

/// Office's value of `key` for `file`.
fn office(file: &str, key: &str) -> String {
    office_rows().into_iter().find(|r| r[0] == file && r[1] == key).map(|r| r[2].clone()).unwrap_or_else(|| panic!("{file} {key} in office.windows.tsv"))
}

fn office_pt(file: &str, key: &str) -> f32 {
    office(file, key).parse().unwrap()
}

/// The `lineN.latin` values of `file`, in order.
fn office_lines(file: &str) -> Vec<String> {
    let rows = office_rows();
    (1..).map_while(|n| rows.iter().find(|r| r[0] == file && r[1] == format!("line{n}.latin")).map(|r| r[2].clone())).collect()
}

// ----- ibisOffice's PDF -----

/// `bytes` exported as the command line's `--export pdf <name>` does it, into a folder of the test's own: the PDF's path.
fn export(bytes: &[u8], name: &str) -> PathBuf {
    let parsed = crate::parse_args_from(vec!["--export".to_string(), "pdf".to_string(), name.to_string()]).expect("the arguments");
    let stem = Path::new(name).file_stem().unwrap().to_string_lossy().into_owned();
    let out = crate::test_support::private_dir(&format!("issue461_rest_{stem}"));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out.clone(), stem.clone(), Some(name.to_string()), bytes).expect("export_options");
    let presentation = ibis_formats::read(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    crate::export::export(presentation, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
    out.join(format!("{stem}.pdf"))
}

fn export_fixture(file: &str) -> PathBuf {
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join(DIR).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    export(&bytes, file)
}

/// What a test reads of a page: its filled shapes (box, colour) and its characters.
struct Page {
    fills: Vec<(PdfRect, [u8; 3])>,
    chars: Vec<CharBox>,
}

fn read_pages(pdf: &Path) -> Vec<Page> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(std::fs::read(pdf).expect("the PDF")).expect("a PDF");
    let mut pages = Vec::new();
    ibis_office_pdf::ibis_pdf::interpret::visit_export_scenes(&mut container, |scene| {
        let mut fills = Vec::new();
        for cmd in &scene.display_list {
            let (rect, fill) = match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => (*rect, *fill_rgba),
                DisplayCmd::DrawPath { bounds, fill_rgba, .. } => (*bounds, *fill_rgba),
                _ => continue,
            };
            if let Some(c) = fill.filter(|c| c[3] > 0) {
                let rect = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                fills.push((rect, [c[0], c[1], c[2]]));
            }
        }
        pages.push(Page { fills, chars: scene.text_index.chars });
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The top of the first fill of `colour` wider than 3pt.
fn fill_top(page: &Page, colour: [u8; 3]) -> Option<f32> {
    page.fills.iter().filter(|(r, c)| *c == colour && r.width() > 3.0).map(|(r, _)| r.y0).reduce(f32::min)
}

/// The characters `keep` keeps, as lines (a new line where a character's middle is more than 4pt below the line's first), each left to
/// right with a space where the gap is over 2pt; as `issue461_rest_truth.py` reads Office's PDF.
fn lines_of(page: &Page, keep: impl Fn(char) -> bool) -> Vec<String> {
    let mut chars: Vec<(f32, f32, f32, char)> =
        page.chars.iter().filter(|c| keep(c.ch)).map(|c| ((c.rect_pt.y0 + c.rect_pt.y1) / 2.0, c.rect_pt.x0, c.rect_pt.x1, c.ch)).collect();
    chars.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut lines: Vec<Vec<(f32, f32, f32, char)>> = Vec::new();
    for c in chars {
        match lines.last_mut() {
            Some(line) if c.0 - line[0].0 <= 4.0 => line.push(c),
            _ => lines.push(vec![c]),
        }
    }
    lines
        .into_iter()
        .map(|mut line| {
            line.sort_by(|a, b| a.1.total_cmp(&b.1));
            let (mut text, mut right) = (String::new(), None::<f32>);
            for (_, x0, x1, ch) in line {
                if right.is_some_and(|r| x0 - r > 2.0) {
                    text.push(' ');
                }
                text.push(ch);
                right = Some(x1);
            }
            text
        })
        .collect()
}

fn latin(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '-' || ch == '\u{2013}'
}

/// The width in points of what is drawn on page 1 (Poppler's pdftoppm at 144 dpi, gray, pixels darker than 128).
fn ink_width(pdf: &Path) -> f32 {
    let base = pdf.with_file_name(format!("{}-ink", pdf.file_stem().unwrap().to_string_lossy()));
    let status = Command::new("pdftoppm").args(["-r", "144", "-f", "1", "-l", "1", "-singlefile", "-gray"]).arg(pdf).arg(&base).status().expect("pdftoppm（poppler）が要る");
    assert!(status.success(), "pdftoppm");
    let data = std::fs::read(format!("{}.pgm", base.display())).unwrap();
    let mut at = 0;
    let mut token = || {
        while data[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !data[at].is_ascii_whitespace() {
            at += 1;
        }
        String::from_utf8_lossy(&data[start..at]).into_owned()
    };
    assert_eq!(token(), "P5");
    let (w, h): (usize, usize) = (token().parse().unwrap(), token().parse().unwrap());
    let _ = token();
    let gray = &data[at + 1..];
    let cols: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| gray[y * w + x] < 128)).collect();
    assert!(!cols.is_empty(), "nothing drawn on {}", pdf.display());
    (cols[cols.len() - 1] - cols[0] + 1) as f32 / 2.0
}

/// The fonts of a PDF: each `/BaseFont` less its subset tag, sorted, once each.
fn base_fonts(pdf: &Path) -> String {
    let bytes = std::fs::read(pdf).unwrap();
    let key = b"/BaseFont";
    let mut names = std::collections::BTreeSet::new();
    let mut i = 0;
    while let Some(p) = bytes[i..].windows(key.len()).position(|w| w == key) {
        let mut j = i + p + key.len();
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if bytes.get(j) == Some(&b'/') {
            let start = j + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || b"+_-".contains(&bytes[end])) {
                end += 1;
            }
            let name = String::from_utf8_lossy(&bytes[start..end]).into_owned();
            names.insert(name.rsplit('+').next().unwrap().to_string());
        }
        i = j;
    }
    names.into_iter().collect::<Vec<_>>().join(" ")
}

/// The scenario goes on only where ibisOffice has each typeface of `names` itself (asked after an export, which reads the PC's list), else it ends as skipped. Not whether a file is there:
/// the copies Word for Mac carries in its own folder are not read by ibisOffice, which draws Carlito for Calibri. On Windows, whose Office brings them, a typeface not found is a fault.
fn needs_typefaces(names: &[&str]) {
    for name in names {
        if !ibis_office_render::metafile_fonts::has_typeface_itself(name) {
            assert!(!cfg!(windows), "{name} is not found on this Windows");
            ibis_doc_model::test_fixture::skip_for_typeface(name);
        }
    }
}

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

// ----- the tests -----

const W01: &str = "w01_own_paragraph_objects";
const W02: &str = "w02_table_after_paragraph_object";
const W03: &str = "w03_bidi_rtl_runs";
const W04: &str = "w04_bismillah_calibri";
const W05: &str = "w05_author_bound_control";
const P01: &str = "p01_missing_face_weight_word";

/// T01 (R1, Proposal.docx page 1): three objects anchored in one paragraph, each placed from the paragraph: the right square 3pt below the
/// paragraph's top and the band 39.1pt below it, as Word, not below the left square (top-and-bottom wrapping) the paragraph moved under.
/// The left square is the guard (right before the fix).
fn t01_own_paragraph_objects() {
    let page = &read_pages(&export_fixture(&format!("{W01}.docx")))[0];
    let mut wrong = Vec::new();
    for (key, colour) in [("red.top", [255, 0, 0]), ("green.top", [0, 160, 0]), ("blue.top", [0, 0, 255])] {
        let want = office_pt(W01, key);
        match fill_top(page, colour) {
            Some(got) if near(got, want, 1.0) => {}
            got => wrong.push(format!("{key}: ibisOffice {got:?}, Word {want}")),
        }
    }
    assert!(wrong.is_empty(), "objects placed from the paragraph's own top as Word: {wrong:?}");
}

/// T02 (R2, Digital.Principal.H.W.docx page 3): a paragraph whose object (top-and-bottom wrapping) is 83pt below it, then a table: the
/// table follows the paragraph's line, as Word; it is not pushed below the object. The object's place is the guard.
fn t02_table_after_paragraph_object() {
    let page = &read_pages(&export_fixture(&format!("{W02}.docx")))[0];
    let orange = fill_top(page, [255, 128, 0]);
    let table = page.fills.iter().filter(|(r, c)| *c == [0, 0, 0] && r.width() > 20.0 && r.height() < 2.0).map(|(r, _)| r.y0).reduce(f32::min);
    let (want_orange, want_table) = (office_pt(W02, "orange.top"), office_pt(W02, "table.top"));
    assert!(orange.is_some_and(|o| near(o, want_orange, 1.0)), "the object's top: ibisOffice {orange:?}, Word {want_orange}");
    assert!(table.is_some_and(|t| near(t, want_table, 1.0)), "the table's top: ibisOffice {table:?}, Word {want_table} (the object's top {want_orange})");
}

/// The Latin lines of w03 against Word's, `range` of them (1-based).
fn w03_against_word(range: std::ops::RangeInclusive<usize>) -> Vec<String> {
    let page = &read_pages(&export_fixture(&format!("{W03}.docx")))[0];
    let (got, want) = (lines_of(page, latin), office_lines(W03));
    assert_eq!(got.len(), want.len(), "lines with English: ibisOffice {got:?}, Word {want:?}");
    range.filter(|&n| got[n - 1] != want[n - 1]).map(|n| format!("line {n}: ibisOffice {:?}, Word {:?}", got[n - 1], want[n - 1])).collect()
}

/// T03 (R3, EIGRP.docx and OSPF.docx): in a right-to-left paragraph, a space or bracket in a run marked right-to-left (`w:rtl`) is
/// right-to-left: English runs on either side of it are two, ordered right to left (lines 1 and 2). Line 3, whose space and brackets are in
/// runs not marked so, is the guard: one English run.
fn t03_rtl_run_neutrals() {
    let wrong = w03_against_word(1..=3);
    assert!(wrong.is_empty(), "English words in a right-to-left paragraph ordered as Word: {wrong:?}");
}

/// T04 (R4, OSPF.docx): a right-to-left paragraph with the English run "Link-State Database – LSDB" broken across lines at several widths:
/// the levels are resolved over the whole paragraph and then each line is reordered, so the dash stays to the right of the word before it
/// ("Database –" ending the line), as Word. Lines 4-9 (not broken) and the lines without a dash are the guards.
fn t04_dash_at_line_end() {
    let wrong = w03_against_word(4..=office_lines(W03).len());
    assert!(wrong.is_empty(), "the dash of a broken English run where Word puts it: {wrong:?}");
}

/// T05 (R5, Proposal.docx page 3's header): U+FDFD in Calibri (bold and regular, 18pt) is Calibri's whole ligature: its default `liga`
/// for the Arabic script puts five more glyphs after it, the width Word draws (about 124pt), not the one glyph (about 21pt).
fn t05_bismillah() {
    let pdf = export_fixture(&format!("{W04}.docx"));
    needs_typefaces(&["Calibri"]);
    let got = ink_width(&pdf);
    let want = office_pt(W04, "ink.width");
    assert!(near(got, want, 3.0), "the width U+FDFD is drawn: ibisOffice {got}pt, Word {want}pt");
}

/// T06 (R6, Digital.Principal.H.W.docx's last line): a content control bound to the core properties' author shows the author of the file
/// ("Fictitious Writer"), as Word, not its cached text ("Me").
fn t06_author_bound_control() {
    let page = &read_pages(&export_fixture(&format!("{W05}.docx")))[0];
    let lines = lines_of(page, |c| !c.is_whitespace());
    let got = lines.get(1).map(|l| l.replace(' ', ""));
    let want = office(W05, "line2");
    assert_eq!(got.as_deref(), Some(want.as_str()), "the second line: ibisOffice {lines:?}");
}

/// T07 (R7, wireless_.pptx slide 2): a typeface this PC does not have whose name ends in a weight word ("Aileron Black", "Aileron Bold",
/// "Aileron Light", "Calibri Black") is drawn in the theme's regular face, as PowerPoint, not in a face of that weight. "Arial Black" and
/// "Calibri Light" (faces this PC has) are the guards.
fn t07_missing_face_weight_word() {
    let pdf = export_fixture(&format!("{P01}.pptx"));
    needs_typefaces(&["Calibri", "Calibri Light", "Arial Black"]);
    let got = base_fonts(&pdf);
    let want = office(P01, "fonts");
    assert_eq!(got, want, "the fonts of the slide's PDF");
}

/// T08 (the issue's file): Digital.Principal.H.W.docx is 8 pages, as Word (10 before the fix: page 3 ran over). The file is the issue's
/// attachment (`test/github-issue/461/`, never committed): without it, the test says so and ends.
fn t08_issue_file_pages() {
    let path = crate::shell::scenario::repo_root().join("test/github-issue/461/Digital.Principal.H.W.docx");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("T08: {} is not here: skipped", path.display());
        return;
    };
    let pages = read_pages(&export(&bytes, "Digital.Principal.H.W.docx")).len();
    assert_eq!(pages, 8, "pages of Digital.Principal.H.W.docx: Word 8");
}

/// The middles of the first characters of the words `ROW1`, `ROW2`, `ROW3`, `AFTER` and `LAST` (each starts a line of its own).
fn word_mids(page: &Page) -> Vec<(&'static str, Option<f32>)> {
    ["ROW1", "ROW2", "ROW3", "AFTER", "LAST"]
        .into_iter()
        .map(|w| {
            let first = w.chars().next().unwrap();
            let rest: Vec<char> = w.chars().skip(1).collect();
            let at = page.chars.iter().enumerate().find(|(i, c)| c.ch == first && rest.iter().enumerate().all(|(k, r)| page.chars.get(i + 1 + k).is_some_and(|n| n.ch == *r)));
            (w, at.map(|(_, c)| (c.rect_pt.y0 + c.rect_pt.y1) / 2.0))
        })
        .collect()
}

/// T09 (R2 continued): a table after a paragraph whose object (top-and-bottom wrapping) is 5, 20 and 40pt below it: Word puts each row
/// the object's band would cover below the object (w06c: row 1 above it, rows 2 and 3 below), and a table under the band whole (w06a, w06b).
/// w06a and w06b are the guards (right before the fix).
fn t09_table_rows_under_object_band() {
    let mut wrong = Vec::new();
    for f in ["w06a_table_under_object_band", "w06b_table_under_object_band", "w06c_table_under_object_band"] {
        let page = &read_pages(&export_fixture(&format!("{f}.docx")))[0];
        for (w, got) in word_mids(page) {
            let want = office_pt(f, &format!("{w}.mid"));
            if !got.is_some_and(|g| near(g, want, 2.0)) {
                wrong.push(format!("{f} {w}: ibisOffice {got:?}, Word {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "the lines of tables under an object's band as Word: {wrong:?}");
}

/// T10 (#461 rest, the screens of sheets and slides): U+FDFD in Calibri 18pt (bold and regular) in a cell and in a shape is drawn as wide as
/// Excel and PowerPoint draw it (Calibri's `liga` for the Arabic script: six glyphs, about 125pt), not one glyph (about 21pt).
fn t10_bismillah_cell_and_shape() {
    let mut wrong = Vec::new();
    for (f, ext) in [("x01_bismillah_calibri", "xlsx"), ("p02_bismillah_calibri", "pptx")] {
        let pdf = export_fixture(&format!("{f}.{ext}"));
        needs_typefaces(&["Calibri"]);
        let got = ink_width(&pdf);
        let want = office_pt(f, "ink.width");
        if !near(got, want, 3.0) {
            wrong.push(format!("{f}: ibisOffice {got}pt, Office {want}pt"));
        }
    }
    assert!(wrong.is_empty(), "the width U+FDFD is drawn: {wrong:?}");
}
