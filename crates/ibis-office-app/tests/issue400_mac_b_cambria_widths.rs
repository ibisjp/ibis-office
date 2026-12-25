// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane's item 2 (requirement from Word for Mac's behaviour; design `tasks/doc/test-design/issue-400-B.md`): a document written in Cambria
//! (regular, bold, italic, bold italic), which the Mac does not have, has Word for Mac's character widths, line breaks and page count; typefaces the Mac has, and
//! every typeface off a Mac, keep today's.
//!
//! The documents are `test/fixtures/issue400-b/{w,l,p1,p2,p3}.docx` (`scripts/gen-issue400-b-fixtures.py`; the cases of w and l in `cases.tsv`).
//! Word for Mac's measures (`word.tsv`) are this file's measure of Word for Mac's PDFs of them (the steps: `tasks/doc/requests/issue-400-B-word.md`); today's
//! (`golden.<os>.tsv`) are its measure of ibisOffice's PDFs before the change.
//! To measure PDFs: `IBIS_400_MEASURE=<folder with w.pdf l.pdf p1.pdf p2.pdf p3.pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app
//! --test issue400_mac_b_cambria_widths -- --ignored measure_pdfs`. To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored
//! write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ibis_pdf::{CharBox, PdfContainer, interpret};

const DOCS: [&str; 5] = ["w", "l", "p1", "p2", "p3"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/issue400-b")
}

/// One row of `cases.tsv`.
#[derive(Clone, Debug)]
struct Case {
    label: String,
    group: String,
    doc: String,
    face: String,
    style: String,
    size: String,
    text: String,
    align: String,
    width: String,
    kern: String,
}

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    tsv.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                label: f[0].into(),
                group: f[1].into(),
                doc: f[2].into(),
                face: f[3].into(),
                style: f[4].into(),
                size: f[5].into(),
                text: f[6].into(),
                align: f[7].into(),
                width: f[8].into(),
                kern: f[9].into(),
            }
        })
        .collect()
}

/// The measures, by key: "Cnnn" (w: each character's left edge (spaces left out) from the string's first, in points, comma-separated; l: each line's last 12 characters
/// without spaces, " | "-separated), "p1:pages" (the page count) and "p1:3" (page 3's first 20 characters without spaces).
type Measures = BTreeMap<String, String>;

fn read_measures(path: &Path) -> Option<Measures> {
    let tsv = std::fs::read_to_string(path).ok()?;
    Some(tsv.lines().skip(1).filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

fn write_measures(path: &Path, m: &Measures) {
    let mut out = String::from("key\tmeasure\n");
    for (k, v) in m {
        out += &format!("{k}\t{v}\n");
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// The page's characters in lines (by the bottom of their boxes, top line first) and each line left to right.
fn lines_of(chars: &[CharBox]) -> Vec<Vec<CharBox>> {
    let mut lines: Vec<(f32, Vec<CharBox>)> = Vec::new();
    for c in chars {
        match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 1.0) {
            Some(l) => l.1.push(c.clone()),
            None => lines.push((c.rect_pt.y1, vec![c.clone()])),
        }
    }
    for l in lines.iter_mut() {
        l.1.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
    }
    // y grows down in the PDFs measured here (`interpret_page_scene` puts the top of the page at 0).
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.into_iter().map(|l| l.1).collect()
}

fn text(line: &[CharBox]) -> String {
    line.iter().map(|c| c.ch).collect()
}

fn squeezed(line: &[CharBox]) -> String {
    line.iter().map(|c| c.ch).filter(|c| !c.is_whitespace()).collect()
}

fn tail(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Measures one document's PDF into `out`.
fn measure(doc: &str, pdf: Vec<u8>, out: &mut Measures) {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let pages: Vec<Vec<Vec<CharBox>>> =
        (0..count).map(|i| lines_of(&interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars)).collect();
    match doc {
        "w" => {
            for line in pages.iter().flatten() {
                let t = text(line);
                let Some(label) = t.get(..5).filter(|l| l.starts_with('C') && l.ends_with('W')).map(|l| l[..4].to_string()) else { continue };
                // The string: what follows the label, without spaces (a PDF need not draw a space as a character).
                let rest: Vec<&CharBox> = line.iter().skip(5).filter(|c| !c.ch.is_whitespace()).collect();
                let Some(first) = rest.first() else { continue };
                let x: Vec<String> = rest.iter().map(|c| format!("{:.2}", c.rect_pt.x0 - first.rect_pt.x0)).collect();
                out.insert(label, x.join(","));
            }
        }
        "l" => {
            for page in &pages {
                let Some(at) = page.iter().position(|l| {
                    let t = text(l);
                    t.len() == 5 && t.starts_with('C') && t.ends_with('L')
                }) else {
                    continue;
                };
                let label = text(&page[at])[..4].to_string();
                let lines: Vec<String> = page[at + 1..].iter().map(|l| tail(&squeezed(l), 12)).collect();
                out.insert(label, lines.join(" | "));
            }
        }
        _ => {
            out.insert(format!("{doc}:pages"), count.to_string());
            for (i, page) in pages.iter().enumerate() {
                let first = page.first().map(|l| head(&squeezed(l), 20)).unwrap_or_default();
                out.insert(format!("{doc}:{}", i + 1), first);
            }
        }
    }
}

fn measure_folder(dir: &Path) -> Measures {
    let mut out = Measures::new();
    for doc in DOCS {
        let pdf = std::fs::read(dir.join(format!("{doc}.pdf"))).unwrap_or_else(|_| panic!("{doc}.pdf"));
        measure(doc, pdf, &mut out);
    }
    out
}

fn exported() -> Measures {
    static ONCE: OnceLock<Measures> = OnceLock::new();
    ONCE.get_or_init(|| {
        let dir = root().join("target/issue400-mac-b");
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        for doc in DOCS {
            let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
                .env("IBIS_SETTINGS_DIR", &settings)
                .env("IBIS_NO_SINGLE_INSTANCE", "1")
                .args(["--export", "pdf", "--out-dir"])
                .arg(&dir)
                .arg(fixture_dir().join(format!("{doc}.docx")))
                .output()
                .expect("the app runs");
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        }
        measure_folder(&dir)
    })
    .clone()
}

fn describe(c: &Case) -> String {
    format!("{} {} {} {} {}pt {} {} width {} kern {}", c.label, c.group, c.face, c.style, c.size, c.text, c.align, c.width, c.kern)
}

/// Each character's left edge from the string's first: the same count, and each within 0.25 pt and 0.3% of its distance (Word for Mac's PDF places text
/// to 1/300 inch, 0.24 pt; the 0.3% is the rounding of a width to the font's units over a line).
fn same_positions(got: &str, want: &str) -> bool {
    let g: Vec<f32> = got.split(',').filter_map(|x| x.parse().ok()).collect();
    let w: Vec<f32> = want.split(',').filter_map(|x| x.parse().ok()).collect();
    g.len() == w.len() && g.iter().zip(&w).all(|(a, b)| (a - b).abs() <= 0.25 + 0.003 * b.abs())
}

/// Compares the picked cases (w: positions; l: the line ends exactly) with `want`.
fn compare_cases(want: &Measures, pick: impl Fn(&Case) -> bool, exact_positions: bool, whose: &str) {
    let got = exported();
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        let (g, w) = (got.get(&c.label), want.get(&c.label));
        let ok = match (g, w) {
            (Some(g), Some(w)) if c.doc == "w" && !exact_positions => same_positions(g, w),
            (Some(g), Some(w)) => g == w,
            _ => false,
        };
        if !ok {
            wrong.push(format!("{}:\n  ibisOffice {g:?}\n  {whose} {w:?}", describe(c)));
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} of {n} cases unlike {whose}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Compares the page documents: the page count and each page's first characters.
fn compare_pages(want: &Measures, whose: &str) {
    let got = exported();
    let keys: Vec<&String> = want.keys().filter(|k| k.starts_with('p')).collect();
    assert!(!keys.is_empty(), "no page measure in {whose}'s");
    let wrong: Vec<String> = keys.iter().filter(|k| got.get(**k) != want.get(**k)).map(|k| format!("{k}: ibisOffice {:?}, {whose} {:?}", got.get(*k), want[*k])).collect();
    assert!(wrong.is_empty(), "{} page measures unlike {whose}:\n{}", wrong.len(), wrong.join("\n"));
}

#[cfg(target_os = "macos")]
fn word() -> Measures {
    read_measures(&fixture_dir().join("word.tsv")).expect("issue400-b/word.tsv: Word for Mac not measured yet")
}

fn golden() -> Measures {
    let name = format!("golden.{}.tsv", std::env::consts::OS);
    read_measures(&fixture_dir().join(&name)).unwrap_or_else(|| panic!("issue400-b/{name}: today's measure not written yet"))
}

/// TB1–TB40: every character set in every style of Cambria at 11 pt: each character's place is Word for Mac's.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb01_cambria_widths_are_word_for_macs() {
    compare_cases(&word(), |c| c.doc == "w" && c.group == "B", false, "Word for Mac");
}

/// TB41–TB70: all pairs of set × style × size (8, 14, 24) × kerning.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb41_cambria_widths_all_pairs_are_word_for_macs() {
    compare_cases(&word(), |c| c.doc == "w" && c.group == "P", false, "Word for Mac");
}

/// TB71–TB72: 1 pt and 72 pt.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb71_cambria_widths_edges_are_word_for_macs() {
    compare_cases(&word(), |c| c.doc == "w" && c.group == "E", false, "Word for Mac");
}

/// TB79–TB90: each prose in each style at 11 pt: every line ends where Word for Mac's does.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb79_cambria_lines_break_as_word_for_macs() {
    compare_cases(&word(), |c| c.doc == "l" && c.group == "B", true, "Word for Mac");
}

/// TB91–TB106: all pairs of size × style × alignment × width × kerning × text.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb91_cambria_lines_all_pairs_break_as_word_for_macs() {
    compare_cases(&word(), |c| c.doc == "l" && c.group == "P", true, "Word for Mac");
}

/// TB109–TB111: the three page documents have Word for Mac's page count and each page starts with Word for Mac's line.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "word.tsv waits for Word for Mac (tasks/doc/requests/issue-400-B-word.md)"]
fn tb109_cambria_pages_are_word_for_macs() {
    compare_pages(&word(), "Word for Mac");
}

/// TB73–TB78 and TB107–TB108: typefaces the Mac has (and Calibri, drawn by Carlito) keep today's places and line ends on a Mac.
#[cfg(target_os = "macos")]
#[test]
fn tb73_other_faces_keep_today_on_a_mac() {
    compare_cases(&golden(), |c| c.group == "K", true, "today's ibisOffice on macOS");
}

/// TB112: off a Mac every case and page keeps today's.
#[cfg(not(target_os = "macos"))]
#[test]
fn tb112_everything_keeps_today_off_a_mac() {
    let os = std::env::consts::OS;
    compare_cases(&golden(), |_| true, true, &format!("today's ibisOffice on {os}"));
    compare_pages(&golden(), &format!("today's ibisOffice on {os}"));
}

/// A guard on the fixture (not on ibisOffice): the sets, styles, sizes, widths and alignments of the design are all there.
#[test]
fn the_case_list_covers_the_design() {
    let all = cases();
    for doc in ["w", "l"] {
        for group in ["B", "P", "K"] {
            assert!(all.iter().any(|c| c.doc == doc && c.group == group), "{doc} has no case in {group}");
        }
        for style in ["regular", "bold", "italic", "bolditalic"] {
            assert!(all.iter().any(|c| c.doc == doc && c.group == "P" && c.style == style), "{doc} P has no {style}");
        }
        for kern in ["on", "off"] {
            assert!(all.iter().any(|c| c.doc == doc && c.group == "P" && c.kern == kern), "{doc} P has no kerning {kern}");
        }
    }
    for set in ["lower", "upper", "digits", "punct", "latin1", "extA", "greek", "cyrillic", "symbols", "words"] {
        assert_eq!(all.iter().filter(|c| c.doc == "w" && c.group == "B" && c.text == set).count(), 4, "w B: {set} in 4 styles");
    }
    for width in ["2.5", "4", "6.5"] {
        assert!(all.iter().any(|c| c.doc == "l" && c.group == "P" && c.width == width), "l P has no width {width}");
    }
    for align in ["left", "justify"] {
        assert!(all.iter().any(|c| c.doc == "l" && c.group == "P" && c.align == align), "l P has no {align}");
    }
}

/// Measures Word for Mac's PDFs (a folder of w.pdf, l.pdf, p1.pdf, p2.pdf, p3.pdf) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<folder> IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_pdfs() {
    let dir = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let m = measure_folder(Path::new(&dir));
    let missing: Vec<String> = cases().iter().map(|c| c.label.clone()).filter(|l| !m.contains_key(l)).collect();
    assert!(missing.is_empty(), "every case measured: {missing:?}");
    write_measures(Path::new(&out), &m);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    let m = exported();
    let missing: Vec<String> = cases().iter().map(|c| c.label.clone()).filter(|l| !m.contains_key(l)).collect();
    assert!(missing.is_empty(), "every case measured: {missing:?}");
    write_measures(&fixture_dir().join(format!("golden.{}.tsv", std::env::consts::OS)), &m);
}
