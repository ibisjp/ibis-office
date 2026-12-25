// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), d-400-mac-page-colour (the user's answer A): on a Mac only, a document with a page colour (`w:background`) is laid out as Word for
//! Mac lays it out (Word for Mac then gives the header and the footer empty paragraphs of its own, and they push the body down). Documents without a page colour,
//! and every document on Windows and Linux, keep today's layout. Design: `tasks/doc/test-design/issue-400-mac-page-colour.md`.
//!
//! The documents are `test/fixtures/k0192-mac-probe/page-colour/Pnn.docx` (written by `scripts/gen-issue400-page-colour-fixtures.py`, the case list in
//! `cases.tsv`). Word for Mac's positions (`word.tsv`) are this file's own measure of Word for Mac 16.115.3's PDFs of them; today's positions
//! (`golden.<os>.tsv`) its measure of ibisOffice's PDFs before the change.
//! To measure a folder of PDFs: `IBIS_400PC_MEASURE=<dir> IBIS_400PC_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_page_colour -- --ignored measure_pdfs`.
//! To write this OS's golden from today's build: `IBIS_400PC_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/k0192-mac-probe/page-colour")
}

/// The columns of a case in `cases.tsv`, by name.
type Case = BTreeMap<String, String>;

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    let mut lines = tsv.lines();
    let head: Vec<&str> = lines.next().expect("a header").split('\t').collect();
    lines.filter(|l| !l.is_empty()).map(|l| head.iter().zip(l.split('\t')).map(|(k, v)| (k.to_string(), v.to_string())).collect()).collect()
}

/// What is measured on a document's PDF: the baselines (pt from the top of the page) of Abc (the body's first line), of the last body line of page 1 and of
/// the first body line of page 2 with their numbers, of the header's first and second line and of the footer's line. `None` where the document has no such line.
const FIELDS: [&str; 8] = ["abc", "last_n", "last_y", "p2_n", "p2_y", "hdr1", "hdr2", "ftr"];
type Measure = BTreeMap<&'static str, Option<f32>>;
/// The body's positions, and the header's and footer's.
#[cfg(target_os = "macos")]
const BODY: [&str; 5] = ["abc", "last_n", "last_y", "p2_n", "p2_y"];
#[cfg(target_os = "macos")]
const HEADER_FOOTER: [&str; 3] = ["hdr1", "hdr2", "ftr"];

/// The lines of a page: (baseline, text in reading order). The cell of a glyph runs from its baseline one em up, so the larger y of a box (the page's top is
/// y 0) is the baseline whatever the font.
fn lines_of(chars: &[CharBox]) -> Vec<(f32, String)> {
    let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
    for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
        match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 1.0) {
            Some(l) => l.1.push(c),
            None => lines.push((c.rect_pt.y1, vec![c])),
        }
    }
    let mut out: Vec<(f32, String)> = lines
        .into_iter()
        .map(|(y, mut cs)| {
            cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            (y, cs.iter().map(|c| c.ch).collect())
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn numbered(text: &str, mark: char) -> Option<u32> {
    let rest = text.strip_prefix(mark)?;
    rest.get(..2).filter(|d| d.chars().all(|c| c.is_ascii_digit()))?.parse().ok()
}

fn measure(pdf: Vec<u8>) -> Measure {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let mut pages = Vec::new();
    for i in 0..count.min(2) {
        pages.push(lines_of(&interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars));
    }
    let mut m: Measure = FIELDS.iter().map(|f| (*f, None)).collect();
    let first = &pages[0];
    m.insert("abc", first.iter().find(|l| l.1.starts_with("Abc")).map(|l| l.0));
    if let Some((y, n)) = first.iter().filter_map(|l| numbered(&l.1, 'L').map(|n| (l.0, n))).max_by_key(|x| x.1) {
        m.insert("last_n", Some(n as f32));
        m.insert("last_y", Some(y));
    }
    if let Some((y, n)) = pages.get(1).and_then(|p| p.iter().filter_map(|l| numbered(&l.1, 'L').map(|n| (l.0, n))).min_by_key(|x| x.1)) {
        m.insert("p2_n", Some(n as f32));
        m.insert("p2_y", Some(y));
    }
    let header: Vec<f32> = first.iter().filter(|l| numbered(&l.1, 'H').is_some()).map(|l| l.0).collect();
    m.insert("hdr1", header.first().copied());
    m.insert("hdr2", header.get(1).copied());
    m.insert("ftr", first.iter().find(|l| numbered(&l.1, 'F').is_some()).map(|l| l.0));
    m
}

fn read_measures(name: &str) -> Option<BTreeMap<String, Measure>> {
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).ok()?;
    Some(
        tsv.lines()
            .skip(1)
            .filter(|l| !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let m = FIELDS.iter().zip(&f[1..]).map(|(k, v)| (*k, (*v != "-").then(|| v.parse().expect("a number")))).collect();
                (f[0].to_string(), m)
            })
            .collect(),
    )
}

fn write_measures(path: &Path, all: &BTreeMap<String, Measure>) {
    let mut out = format!("label\t{}\n", FIELDS.join("\t"));
    for (label, m) in all {
        let cells: Vec<String> = FIELDS.iter().map(|f| m[f].map_or("-".to_string(), |v| format!("{v:.2}"))).collect();
        out += &format!("{label}\t{}\n", cells.join("\t"));
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// ibisOffice's PDFs of the cases `pick` takes, measured.
fn exported(pick: &dyn Fn(&Case) -> bool) -> BTreeMap<String, Measure> {
    let dir = root().join("target/issue400-mac-page-colour");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut out = BTreeMap::new();
    for case in cases().iter().filter(|c| pick(c)) {
        let label = &case["label"];
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(fixture_dir().join(format!("{label}.docx")))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{label}: {}", String::from_utf8_lossy(&done.stderr));
        out.insert(label.clone(), measure(std::fs::read(dir.join(format!("{label}.pdf"))).expect("a PDF was written")));
    }
    out
}

/// Compares the `fields` of the cases `pick` takes: positions within `tolerance` pt (the last line of page 1 within `last_tolerance`), line numbers exactly; a line
/// one side has and the other has not is a difference.
fn compare(pick: &dyn Fn(&Case) -> bool, fields: &[&str], want: &BTreeMap<String, Measure>, tolerance: f32, last_tolerance: f32, what: &str) {
    let got = exported(pick);
    assert!(!got.is_empty(), "no case picked");
    let mut wrong = Vec::new();
    for case in cases().iter().filter(|c| pick(c)) {
        let label = &case["label"];
        let (g, w) = (&got[label], want.get(label).unwrap_or_else(|| panic!("{label} is not in {what}")));
        for &f in fields {
            let ok = match (g[f], w[f]) {
                (Some(a), Some(b)) if f.ends_with("_n") => a == b,
                (Some(a), Some(b)) => (a - b).abs() <= if f == "last_y" { last_tolerance } else { tolerance },
                (None, None) => true,
                _ => false,
            };
            if !ok {
                let about: Vec<String> = case.iter().filter(|(k, _)| *k != "label").map(|(k, v)| format!("{k}={v}")).collect();
                wrong.push(format!("{label} {f}: ibisOffice {:?}, {what} {:?} ({})", g[f], w[f], about.join(" ")));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differences from {what}:\n{}", wrong.len(), wrong.join("\n"));
}

#[cfg(target_os = "macos")]
fn coloured(c: &Case) -> bool {
    c["colour"] != "none"
}

/// Word for Mac's PDF puts lines on a grid of 1/300 inch (0.24 pt): a baseline is within 0.12 pt of where Word placed it. Down a page of some fifty lines the grid
/// adds up to one step: without a page colour today's last line of page 1 is up to 0.24 pt from Word's (P33), the other positions up to 0.12.
#[cfg(target_os = "macos")]
const WORD_TOLERANCE: f32 = 0.15;
#[cfg(target_os = "macos")]
const WORD_LAST_LINE_TOLERANCE: f32 = 0.27;

#[cfg(target_os = "macos")]
fn word() -> BTreeMap<String, Measure> {
    read_measures("word.tsv").expect("word.tsv")
}

/// TG (P13–P24): a page colour (white) with every header (none, an empty paragraph, one line, two lines) and footer (none, empty, one line).
#[cfg(target_os = "macos")]
#[test]
fn tg_a_page_colour_lays_out_as_word_for_mac_with_every_header_and_footer() {
    compare(&|c| c["group"] == "G" && coloured(c), &FIELDS, &word(), WORD_TOLERANCE, WORD_LAST_LINE_TOLERANCE, "Word for Mac");
}

/// P: all pairs of colour (none, white, yellow), header, footer, typeface and size (Calibri 11, Times New Roman 16), margins (1 inch with the header at 0.5,
/// 0.5 inch with the header at 0.25) and Normal's spacing (after 10 pt 1.15 lines, none and single); the coloured ones, the body's positions.
#[cfg(target_os = "macos")]
#[test]
fn tp_a_page_colour_puts_the_body_where_word_for_mac_does_in_all_pairs() {
    compare(&|c| c["group"] == "P" && coloured(c), &BODY, &word(), WORD_TOLERANCE, WORD_LAST_LINE_TOLERANCE, "Word for Mac");
}

/// The header's and footer's lines of P's coloured cases, and of H (Times New Roman 16 without a colour): a line of Times New Roman 16 in a header or footer is
/// 0.24 pt above Word for Mac's today, with a colour or without (P28, P32, P49, P50). It is not the page colour's, so it waits apart.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "#400 mac header line: Times 16 のヘッダーの行が 0.24pt 上、ページの色とは別"]
fn th_header_and_footer_lines_are_where_word_for_mac_puts_them() {
    compare(&|c| (c["group"] == "P" && coloured(c)) || c["group"] == "H", &HEADER_FOOTER, &word(), WORD_TOLERANCE, WORD_LAST_LINE_TOLERANCE, "Word for Mac");
}

/// E: compatibility mode 14, a colour without displayBackgroundShape, the header and footer at 0, a top margin of 2 inches, a different first page, a theme
/// colour, Normal with 12 pt before; the coloured ones.
#[cfg(target_os = "macos")]
#[test]
fn te_a_page_colour_lays_out_as_word_for_mac_at_the_edges() {
    compare(&|c| c["group"] == "E" && coloured(c), &FIELDS, &word(), WORD_TOLERANCE, WORD_LAST_LINE_TOLERANCE, "Word for Mac");
}

/// Every case without a page colour (G, P, and displayBackgroundShape alone in E) keeps today's layout on a Mac (to 0.01 pt).
#[cfg(target_os = "macos")]
#[test]
fn tk_no_page_colour_keeps_todays_layout_on_a_mac() {
    let golden = read_measures("golden.macos.tsv").expect("golden.macos.tsv");
    compare(&|c| !coloured(c), &FIELDS, &golden, 0.01, 0.01, "today's ibisOffice on macOS");
}

/// Off a Mac every case keeps today's layout, a page colour or not.
#[cfg(not(target_os = "macos"))]
#[test]
fn tw_every_case_keeps_todays_layout_off_a_mac() {
    let os = std::env::consts::OS;
    let name = format!("golden.{os}.tsv");
    let golden = read_measures(&name).unwrap_or_else(|| panic!("{name}"));
    compare(&|_| true, &FIELDS, &golden, 0.01, 0.01, &format!("today's ibisOffice on {os}"));
}

/// The case list has every level of every axis, coloured and not (a guard on the fixtures, not on ibisOffice).
#[test]
fn the_case_list_has_every_level() {
    let all = cases();
    for (key, levels) in [
        ("colour", &["none", "FFFFFF", "FFFF00", "theme"][..]),
        ("header", &["none", "empty", "one", "two"][..]),
        ("footer", &["none", "empty", "one"][..]),
        ("font", &["calibri11", "times16"][..]),
        ("margin", &["m1", "m2", "top2in", "hdr0"][..]),
        ("spacing", &["s1", "s2", "before12"][..]),
        ("mode", &["14", "15"][..]),
        ("display", &["auto", "yes", "no"][..]),
        ("first", &["no", "yes"][..]),
    ] {
        for level in levels {
            assert!(all.iter().any(|c| c[key] == *level), "no case of {key}={level}");
        }
    }
    for header in ["none", "empty", "one", "two"] {
        for footer in ["none", "empty", "one"] {
            for colour in ["none", "FFFFFF"] {
                assert!(all.iter().any(|c| c["group"] == "G" && c["header"] == header && c["footer"] == footer && c["colour"] == colour), "G lacks {colour} {header} {footer}");
            }
        }
    }
    for c in &all {
        assert!(fixture_dir().join(format!("{}.docx", c["label"])).exists(), "{} has no document", c["label"]);
    }
}

/// Measures a folder of PDFs named after the cases (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400PC_MEASURE=<dir> IBIS_400PC_MEASURE_OUT=<tsv>"]
fn measure_pdfs() {
    let dir = PathBuf::from(std::env::var("IBIS_400PC_MEASURE").expect("IBIS_400PC_MEASURE"));
    let out = std::env::var("IBIS_400PC_MEASURE_OUT").expect("IBIS_400PC_MEASURE_OUT");
    let all = cases().iter().map(|c| (c["label"].clone(), measure(std::fs::read(dir.join(format!("{}.pdf", c["label"]))).expect("the PDF")))).collect();
    write_measures(Path::new(&out), &all);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400PC_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400PC_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_measures(&fixture_dir().join(format!("golden.{}.tsv", std::env::consts::OS)), &exported(&|_| true));
}
