// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) H: a group of paragraphs with `<w:pBdr><w:bottom w:val="none" w:sz="0" w:space="10"/>` has the room of its space under it
//! (no line is drawn, but Word for Mac and Word 365 for Windows keep the space: the bench's 547e741fe3). Design: `tasks/doc/test-design/issue-400-H.md`.
//!
//! The document is `test/fixtures/issue400-h/h.docx` (written by `scripts/gen-issue400-h-fixture.py`; one case a section, the case list in `cases.tsv`):
//! each paragraph is one line with a label "CnnnWk", whose baselines are read from the PDF. Word's baselines (`word.tsv`) are to be this file's measure
//! of Word for Mac's PDF of it (`tasks/doc/requests/issue-400-F-G-word.md` section 5); until then the tests that compare with Word are ignored.
//! Today's baselines (`golden.<os>.tsv`) are its measure of ibisOffice's PDF before the change.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_h_none_bottom_border_space -- --ignored measure_a_pdf`.
//! To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/issue400-h")
}

/// One row of `cases.tsv`, by the names of its header.
type Case = BTreeMap<String, String>;

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    let mut lines = tsv.lines();
    let header: Vec<String> = lines.next().expect("a header").trim_start_matches("# ").split('\t').map(String::from).collect();
    lines.filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| header.iter().cloned().zip(l.split('\t').map(String::from)).collect()).collect()
}

/// A case's baselines below the top margin, line 1 first.
type Baselines = BTreeMap<String, Vec<f32>>;

/// The page's top margin (1 inch).
const TOP: f32 = 72.0;

/// The baselines of every case: per page the characters are put in lines by their baseline (the bottom of their cells), and each line's label "CnnnWk" is read.
fn measure(pdf: Vec<u8>) -> Baselines {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let mut found: BTreeMap<String, BTreeMap<usize, f32>> = BTreeMap::new();
    for page in 0..count {
        let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, page).expect("the page").text_index.chars;
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
            match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 0.5) {
                Some(l) => l.1.push(c),
                None => lines.push((c.rect_pt.y1, vec![c])),
            }
        }
        for (y, mut line) in lines {
            line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let text: Vec<char> = line.iter().map(|c| c.ch).collect();
            for i in 0..text.len().saturating_sub(5) {
                if text[i] == 'C' && text[i + 1..i + 4].iter().all(char::is_ascii_digit) && text[i + 4] == 'W' && text[i + 5].is_ascii_digit() {
                    let id: String = text[i..i + 4].iter().collect();
                    found.entry(id).or_default().entry(text[i + 5].to_digit(10).unwrap() as usize).or_insert(y - TOP);
                }
            }
        }
    }
    found.into_iter().map(|(id, ks)| (id, ks.into_values().collect())).collect()
}

fn read_baselines(name: &str) -> Baselines {
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).unwrap_or_else(|_| panic!("{name} (not measured yet: tasks/doc/requests/issue-400-F-G-word.md)"));
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (id, ys) = l.split_once('\t').expect("an id and baselines");
            (id.to_string(), ys.split(',').map(|y| y.parse().expect("a baseline")).collect())
        })
        .collect()
}

fn write_baselines(path: &Path, lines: &Baselines) {
    let mut out = String::from("# id\tbaselines below the top margin, line 1 first\n");
    for (k, ys) in lines {
        out += &format!("{k}\t{}\n", ys.iter().map(|y| format!("{y:.3}")).collect::<Vec<_>>().join(","));
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// ibisOffice's PDF of the fixture, measured once for all the tests of the run.
fn exported() -> Baselines {
    static ONCE: std::sync::OnceLock<Baselines> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let dir = root().join("target/issue400-h");
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(fixture_dir().join("h.docx"))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        measure(std::fs::read(dir.join("h.pdf")).expect("a PDF was written"))
    })
    .clone()
}

/// Word's PDF puts lines on a grid of 1/300 inch (0.24 pt): each baseline is off by up to 0.24.
const TOLERANCE: f32 = 0.25;

fn describe(c: &Case) -> String {
    c.iter().filter(|(k, _)| k.as_str() != "id").map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
}

fn compare(want: &Baselines, pick: impl Fn(&Case) -> bool, tolerance: f32, what: &str) {
    let got = exported();
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        let (g, w) = (got.get(&c["id"]), want.get(&c["id"]));
        let same = matches!((g, w), (Some(g), Some(w)) if g.len() == w.len() && g.iter().zip(w).all(|(a, b)| (a - b).abs() <= tolerance));
        if !same {
            wrong.push(format!("{} {}: ibisOffice {g:?}, {what} {w:?}", c["id"], describe(c)));
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} of {n} cases unlike {what}:\n{}", wrong.len(), wrong.join("\n"));
}

fn plain_bottom(c: &Case) -> bool {
    c["side"] == "bottom" && c["next"] == "plain" && c["place"] == "body" && c["after"] == "0" && (c["sz"] == "0" || c["val"] == "single")
}

/// TH1: under a group (1 or 3 paragraphs) whose bottom border is `none` with a space of 1, 4, 10, 24 or 31 pt, the lines are where Word puts them.
#[test]
fn th1_a_none_bottom_border_keeps_its_space_under_the_group() {
    compare(&read_baselines("word.tsv"), |c| plain_bottom(c) && c["val"] == "none" && c["space"] != "0", TOLERANCE, "Word");
}

/// TH2: the same with `nil`.
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "Word measured on a Mac only; other OSes: check once")]
fn th2_a_nil_bottom_border_is_as_word_puts_it() {
    compare(&read_baselines("word.tsv"), |c| plain_bottom(c) && c["val"] == "nil" && c["space"] != "0", TOLERANCE, "Word");
}

/// TH3: the other cases of a `none` border with a space of 10: a size of 4 or 12, a next paragraph with a border of another space, with 12 pt before, with
/// the same border (it joins the group), in a table's cell, with 10 pt after each paragraph, and the top side.
#[test]
fn th3_the_other_cases_are_as_word_puts_them() {
    compare(&read_baselines("word.tsv"), |c| c["val"] == "none" && !plain_bottom(c), TOLERANCE, "Word");
}

/// TH4: what the requirement does not touch keeps today's lines exactly (to 0.01 pt): borders with no space, and drawn borders (single) of every space.
#[test]
fn th4_no_space_and_drawn_borders_keep_todays_lines() {
    let golden = format!("golden.{}.tsv", std::env::consts::OS);
    compare(&read_baselines(&golden), |c| plain_bottom(c) && (c["space"] == "0" || c["val"] == "single"), 0.01, "today's ibisOffice");
}

/// TH5: in Word, the gap under a `none` group with a space S is the gap of the same group with no space, plus S (a guard on `word.tsv` and on the reading of
/// the requirement, not on ibisOffice).
#[test]
fn th5_in_word_the_room_is_the_space() {
    let word = read_baselines("word.tsv");
    let all = cases();
    let gap = |c: &Case| {
        let ys = &word[&c["id"]];
        let n: usize = c["n"].parse().unwrap();
        ys[n] - ys[n - 1]
    };
    let mut wrong = Vec::new();
    for c in all.iter().filter(|c| plain_bottom(c) && c["val"] == "none" && c["space"] != "0") {
        let zero = all.iter().find(|z| plain_bottom(z) && z["val"] == "none" && z["n"] == c["n"] && z["space"] == "0").expect("the case with no space");
        let s: f32 = c["space"].parse().unwrap();
        if (gap(c) - gap(zero) - s).abs() > 2.0 * TOLERANCE {
            wrong.push(format!("{} {}: Word's gap {} is not the no-space gap {} + {s}", c["id"], describe(c), gap(c), gap(zero)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The case list holds every value, space, group size and place (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_the_design() {
    let all = cases();
    for val in ["none", "nil", "single"] {
        for space in ["0", "1", "4", "10", "24", "31"] {
            for n in ["1", "3"] {
                assert!(all.iter().any(|c| c["side"] == "bottom" && c["val"] == val && c["space"] == space && c["n"] == n && c["next"] == "plain" && c["place"] == "body"), "{val} {space} {n}");
            }
        }
    }
    for (key, value) in [("sz", "4"), ("sz", "12"), ("next", "other-space"), ("next", "before12"), ("next", "same"), ("place", "table"), ("after", "200"), ("side", "top")] {
        assert!(all.iter().any(|c| c[key] == value && c["val"] == "none"), "{key}={value}");
    }
    assert_eq!(all.len(), 45);
}

/// Measures a PDF (Word's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_a_pdf() {
    let pdf = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let lines = measure(std::fs::read(pdf).expect("the PDF"));
    assert_eq!(lines.len(), cases().len(), "every case measured");
    write_baselines(Path::new(&out), &lines);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    let lines = exported();
    assert_eq!(lines.len(), cases().len(), "every case measured");
    write_baselines(&fixture_dir().join(format!("golden.{}.tsv", std::env::consts::OS)), &lines);
}
