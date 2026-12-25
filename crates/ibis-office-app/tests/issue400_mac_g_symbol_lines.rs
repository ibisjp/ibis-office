// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) G: on a Mac, a line with a character of a symbol typeface (Wingdings, Wingdings 2, Wingdings 3, Webdings, Symbol), as `w:sym`
//! or as text (U+F0xx, or the plain character), in the body or in a table's cell, is as high as Word for Mac's (Wingdings 16 pt in a table: 17.75 pt);
//! lines without one keep today's. Design: `tasks/doc/test-design/issue-400-G.md`.
//!
//! The document is `test/fixtures/issue400-g/g.docx` (written by `scripts/gen-issue400-f-g-fixtures.py`; one case a section, the case list in `cases.tsv`).
//! Each line's label is Times New Roman 6 pt, lower than every symbol line, so the symbol makes the line. Word for Mac's lines (`word.tsv`) are to be
//! this file's measure of Word for Mac's PDF of it (`tasks/doc/requests/issue-400-F-G-word.md`); until then the tests that compare with Word are ignored.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_g_symbol_lines -- --ignored measure_a_pdf`.
//! To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
#![cfg(target_os = "macos")]

const FIXTURE: &str = "test/fixtures/issue400-g";
const DOC: &str = "g";

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join(FIXTURE)
}

/// One row of `cases.tsv`, by the names of its header.
type Case = BTreeMap<String, String>;

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    let mut lines = tsv.lines();
    let header: Vec<String> = lines.next().expect("a header").trim_start_matches("# ").split('\t').map(String::from).collect();
    lines.filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| header.iter().cloned().zip(l.split('\t').map(String::from)).collect()).collect()
}

fn size(c: &Case) -> f32 {
    c["size"].parse().expect("a size")
}

/// A case's line: the first line's baseline below the top margin (the room above the baseline) and the mean pitch of lines 2 to 6.
type Lines = BTreeMap<String, (f32, f32)>;

/// The page's top margin (1 inch).
const TOP: f32 = 72.0;

/// The lines of every case: per page the characters are put in lines by their baseline (the bottom of their cells), and each line's mark "CnnnWk" is read.
fn measure(pdf: Vec<u8>) -> Lines {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let mut out = Lines::new();
    for page in 0..count {
        let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, page).expect("the page").text_index.chars;
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
            match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 0.5) {
                Some(l) => l.1.push(c),
                None => lines.push((c.rect_pt.y1, vec![c])),
            }
        }
        let mut found: BTreeMap<(String, usize), f32> = BTreeMap::new();
        for (y, mut line) in lines {
            line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let text: Vec<char> = line.iter().map(|c| c.ch).collect();
            for i in 0..text.len().saturating_sub(5) {
                if text[i] == 'C' && text[i + 1..i + 4].iter().all(char::is_ascii_digit) && text[i + 4] == 'W' && text[i + 5].is_ascii_digit() {
                    let id: String = text[i..i + 4].iter().collect();
                    found.entry((id, text[i + 5].to_digit(10).unwrap() as usize)).or_insert(y);
                }
            }
        }
        let ids: Vec<String> = found.keys().map(|k| k.0.clone()).collect();
        for id in ids {
            let y = |k: usize| found.get(&(id.clone(), k)).copied();
            if let (Some(y1), Some(y2), Some(y6)) = (y(1), y(2), y(6)) {
                out.insert(id, (y1 - TOP, (y6 - y2) / 4.0));
            }
        }
    }
    out
}

fn read_lines(name: &str) -> Lines {
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).unwrap_or_else(|_| panic!("{name} (not measured yet: tasks/doc/requests/issue-400-F-G-word.md)"));
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].to_string(), (f[1].parse().expect("an ascent"), f[2].parse().expect("a pitch")))
        })
        .collect()
}

fn write_lines(path: &Path, lines: &Lines) {
    let mut out = String::from("# id\tabove_baseline\tpitch\n");
    for (k, (a, p)) in lines {
        out += &format!("{k}\t{a:.3}\t{p:.3}\n");
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// ibisOffice's PDF of the fixture, measured once for all the tests of the run.
fn exported() -> Lines {
    static ONCE: std::sync::OnceLock<Lines> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let dir = root().join("target").join(Path::new(FIXTURE).file_name().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(fixture_dir().join(format!("{DOC}.docx")))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        measure(std::fs::read(dir.join(format!("{DOC}.pdf"))).expect("a PDF was written"))
    })
    .clone()
}

/// Word for Mac's PDF puts lines on a grid of 1/300 inch (0.24 pt): the first line's place is off by up to 0.24, a mean of four pitches by 0.06.
const ABOVE_TOLERANCE: f32 = 0.25;
const PITCH_TOLERANCE: f32 = 0.1;

fn describe(c: &Case) -> String {
    c.iter().filter(|(k, _)| k.as_str() != "id").map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" ")
}

fn compare(want: &Lines, pick: impl Fn(&Case) -> bool, above: f32, pitch: f32, what: &str) {
    let got = exported();
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        match (got.get(&c["id"]), want.get(&c["id"])) {
            (Some(g), Some(w)) if (g.0 - w.0).abs() <= above && (g.1 - w.1).abs() <= pitch => {}
            (g, w) => wrong.push(format!("{} {}: ibisOffice {g:?}, {what} {w:?} (above the baseline, pitch)", c["id"], describe(c))),
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} of {n} cases unlike {what}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Measures a PDF (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_a_pdf() {
    let pdf = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let lines = measure(std::fs::read(pdf).expect("the PDF"));
    assert_eq!(lines.len(), cases().len(), "every case measured");
    write_lines(Path::new(&out), &lines);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    let lines = exported();
    assert_eq!(lines.len(), cases().len(), "every case measured");
    write_lines(&fixture_dir().join(format!("golden.{}.tsv", std::env::consts::OS)), &lines);
}

const SYMBOL: [&str; 3] = ["sym", "pua", "ascii"];

/// TG1: in the body, a line with a symbol character (w:sym, U+F0xx text, plain text) of each of the 5 typefaces at 8, 11, 16 and 24 pt, single lines, is
/// Word for Mac's line.
#[test]
fn tg1_a_symbol_line_in_the_body_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["place"] == "body" && SYMBOL.contains(&c["kind"].as_str()) && c["rule"] == "auto240", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TG2: the same in a table's cell (the example of #400: Wingdings 16 pt, 17.75 pt).
#[test]
fn tg2_a_symbol_line_in_a_table_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["place"] == "table" && SYMBOL.contains(&c["kind"].as_str()) && c["rule"] == "auto240", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TG3: a w:sym at 16 pt with 1.15 lines and at least 24 pt, in the body and in a table.
#[test]
fn tg3_other_line_rules_are_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["rule"] == "auto276" || c["rule"] == "least24", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TG4: Times New Roman text of the same size before the symbol: the line is the taller of the two, as Word for Mac's.
#[test]
fn tg4_a_symbol_after_text_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["kind"] == "text", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TG5: an exact line (18 pt) with a symbol is 18 pt with its baseline where Word for Mac puts it.
#[test]
fn tg5_an_exact_line_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["rule"] == "exact18", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TG6: lines without a symbol (the 6 pt label alone, in the body and in a table) keep today's place and pitch exactly (to 0.01 pt).
#[test]
fn tg6_lines_without_a_symbol_keep_todays_line() {
    compare(&read_lines("golden.macos.tsv"), |c| c["kind"] == "none", 0.01, 0.01, "today's ibisOffice on macOS");
}

/// The example of #400: Wingdings 16 pt in a table's cell, a single line, is 17.75 pt in Word for Mac (a guard on `word.tsv`).
#[test]
fn tg7_the_example_is_17_75_pt() {
    let word = read_lines("word.tsv");
    let c = cases().into_iter().find(|c| c["typeface"] == "Wingdings" && c["kind"] == "sym" && c["place"] == "table" && size(c) == 16.0 && c["rule"] == "auto240").expect("the case");
    assert!((word[&c["id"]].1 - 17.75).abs() <= PITCH_TOLERANCE, "{:?}", word[&c["id"]]);
}

/// The case list holds every typeface, kind, place and size (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_the_design() {
    let all = cases();
    for place in ["body", "table"] {
        for typeface in ["Wingdings", "Wingdings 2", "Wingdings 3", "Webdings", "Symbol"] {
            for kind in SYMBOL {
                for s in ["8", "11", "16", "24"] {
                    assert!(all.iter().any(|c| c["place"] == place && c["typeface"] == typeface && c["kind"] == kind && c["size"] == s && c["rule"] == "auto240"), "{place} {typeface} {kind} {s}");
                }
            }
            for rule in ["auto276", "exact18", "least24"] {
                assert!(all.iter().any(|c| c["place"] == place && c["typeface"] == typeface && c["rule"] == rule), "{place} {typeface} {rule}");
            }
            assert!(all.iter().any(|c| c["place"] == place && c["typeface"] == typeface && c["kind"] == "text"), "{place} {typeface} text");
        }
        assert_eq!(all.iter().filter(|c| c["place"] == place && c["kind"] == "none").count(), 4, "{place}: the controls");
    }
    assert_eq!(all.len(), 168);
}
