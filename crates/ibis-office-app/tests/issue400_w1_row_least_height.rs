// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) W1: a table row whose least height (`w:trHeight`, `atLeast` or the rule left out) is more than the room left on the page goes whole to
//! the next page, in every compatibility mode; one whose least height fits is divided as before (below mode 15 at any line, in mode 15 with widow and orphan control).
//! An exact height is never divided: the row stays when it fits and goes whole when it does not. Design: `tasks/doc/test-design/issue-400-W1.md`.
//!
//! The documents are `test/fixtures/issue400-w1/w1-m<mode>.docx` (written by `scripts/gen-issue400-w1-fixture.py`; one case a page, the case list in `cases.tsv`).
//! Word for Mac's places (`word.tsv`) are this file's own measure of Word for Mac 16.115.3's PDFs of them (2026-12-20): for each mark of a case ("CnnW1" … the
//! cell's lines, "CnnL" the label cell, "CnnA" the paragraph after the table) its page counted from the case's first page and its baseline.
//! To measure PDFs: `IBIS_400_MEASURE=<pdf>,<pdf>… IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_w1_row_least_height -- --ignored measure_a_pdf`.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/issue400-w1")
}

/// One row of `cases.tsv`.
#[derive(Clone, Debug)]
struct Case {
    id: String,
    group: String,
    document: String,
    mode: String,
    room: String,
    cols: String,
    rule: String,
    rel: String,
    height: String,
    rows: String,
    extra: String,
}

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                id: f[0].into(),
                group: f[1].into(),
                document: f[2].into(),
                mode: f[3].into(),
                room: f[4].into(),
                cols: f[5].into(),
                rule: f[6].into(),
                rel: f[7].into(),
                height: f[8].into(),
                rows: f[9].into(),
                extra: f[10].into(),
            }
        })
        .collect()
}

/// (case, mark) → (page counted from the case's first page, baseline in points from the top).
type Places = BTreeMap<(String, String), (i32, f32)>;

/// The marks of a line's text: "C" and two digits, then S, A, L, K, R1 or W and a digit (two cells side by side read as one line: "C08LC08W1").
fn marks(text: &str) -> Vec<(String, String)> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < c.len() {
        if c[i] == 'C' && c[i + 1].is_ascii_digit() && c[i + 2].is_ascii_digit() {
            let id: String = c[i..i + 3].iter().collect();
            let mark = match c[i + 3] {
                'S' | 'A' | 'L' | 'K' => Some(c[i + 3].to_string()),
                'W' | 'R' if c.get(i + 4).is_some_and(|d| d.is_ascii_digit()) => Some(format!("{}{}", c[i + 3], c[i + 4])),
                _ => None,
            };
            if let Some(mark) = mark {
                i += 3 + mark.len();
                out.push((id, mark));
                continue;
            }
        }
        i += 1;
    }
    out
}

/// The places of every mark in the PDFs: per page the characters are put in lines (by their baseline, the bottom of their cells), and the first place of a mark wins.
fn measure(pdfs: &[Vec<u8>]) -> Places {
    let mut out = Places::new();
    for pdf in pdfs {
        let mut container = PdfContainer::from_bytes(pdf.clone()).expect("the PDF opens");
        let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
        let mut found: BTreeMap<(String, String), (i32, f32)> = BTreeMap::new();
        for page in 0..count {
            let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, page).expect("the page").text_index.chars;
            let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
            for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
                // One line's characters share their baseline; a clipped line under an exact height lies within half a point of the next line, so no wider tolerance.
                match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 0.01) {
                    Some(l) => l.1.push(c),
                    None => lines.push((c.rect_pt.y1, vec![c])),
                }
            }
            for (y, mut line) in lines {
                line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
                let text: String = line.iter().map(|c| c.ch).collect();
                for key in marks(&text) {
                    found.entry(key).or_insert((page as i32, y));
                }
            }
        }
        for ((id, mark), (page, y)) in &found {
            let start = found.get(&(id.clone(), "S".to_string())).map(|s| s.0).expect("every case has its first line");
            out.insert((id.clone(), mark.clone()), (page - start, *y));
        }
    }
    out
}

fn read_places(name: &str) -> Places {
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).unwrap_or_else(|_| panic!("{name}"));
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            ((f[0].to_string(), f[1].to_string()), (f[2].parse().expect("a page"), f[3].parse().expect("a baseline")))
        })
        .collect()
}

/// ibisOffice's PDFs of the three documents, measured once for all the tests of the run.
fn exported() -> Places {
    static ONCE: std::sync::OnceLock<Places> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let dir = root().join("target/issue400-w1");
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let mut documents: Vec<String> = cases().into_iter().map(|c| c.document).collect();
        documents.sort();
        documents.dedup();
        let pdfs: Vec<Vec<u8>> = documents
            .iter()
            .map(|doc| {
                let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
                    .env("IBIS_SETTINGS_DIR", &settings)
                    .env("IBIS_NO_SINGLE_INSTANCE", "1")
                    .args(["--export", "pdf", "--out-dir"])
                    .arg(&dir)
                    .arg(fixture_dir().join(doc))
                    .output()
                    .expect("the app runs");
                assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
                std::fs::read(dir.join(doc.replace(".docx", ".pdf"))).expect("a PDF was written")
            })
            .collect();
        measure(&pdfs)
    })
    .clone()
}

fn describe(c: &Case) -> String {
    format!("{} mode {} {} {} {} {} ({} twips) rows {} {}", c.id, c.mode, c.room, c.cols, c.rule, c.rel, c.height, c.rows, c.extra)
}

/// Word for Mac's PDF puts lines on a grid of 1/300 inch (0.24 pt).
const TOLERANCE: f32 = 0.3;

/// Compares every mark Word for Mac drew of the cases `pick` chooses: the same page from the case's first page, the baseline within `TOLERANCE`. Under an exact
/// height only the first line, the label and the paragraph after are compared: the cell's other lines are clipped (Word's PDF still holds their text).
fn compare(pick: impl Fn(&Case) -> bool) {
    let got = exported();
    let word = read_places("word.tsv");
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        for ((id, mark), want) in word.range((c.id.clone(), String::new())..).take_while(|((id, _), _)| *id == c.id) {
            if c.rule == "exact" && mark.starts_with('W') && mark != "W1" {
                continue;
            }
            match got.get(&(id.clone(), mark.clone())) {
                Some(g) if g.0 == want.0 && (g.1 - want.1).abs() <= TOLERANCE => {}
                g => wrong.push(format!("{} {mark}: ibisOffice {g:?}, Word for Mac {want:?}", describe(c))),
            }
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} marks unlike Word for Mac:\n{}", wrong.len(), wrong.join("\n"));
}

/// T1 (C04, C11, C18, C25, C32, C39, C46, C53, C60, C67, C74, C81, C85, C88, C92, C94, C95, C96): a least height more than the room (by 10 twips) sends the row
/// whole to the next page, in modes 12, 14 and 15, in one column, two, and two centred, with the rule written out or left out, first or second row of its table; a
/// least height more than a whole page puts the row first on the next page, fills it and goes on (it is not sent on again).
#[test]
fn w1_t1_a_least_height_over_the_room_sends_the_row_whole() {
    compare(|c| c.rule == "least" && c.rel == "above");
}

/// T2: a least height within the room (10 twips less, or the room itself) leaves the row's division as it is today: below mode 15 at any line, in mode 15 as widow
/// and orphan control says; `w:val="0"` is no least height.
#[test]
fn w1_t2_a_least_height_within_the_room_divides_the_row_as_before() {
    compare(|c| c.rule == "least" && c.rel != "above");
}

/// T3: an exact height is never divided: the row stays where it fits (its lines under the height clipped) and goes whole where it does not.
#[test]
fn w1_t3_an_exact_height_keeps_the_row_whole() {
    compare(|c| c.rule == "exact");
}

/// T4: a row without a height divides as today (b59be0c10d: any line below mode 15), and `w:cantSplit` keeps it whole (the setting the change must not touch).
#[test]
fn w1_t4_a_row_without_a_height_divides_as_before() {
    compare(|c| c.rule == "none");
}

/// The case list holds every level of every axis and the boundary on both sides (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_every_axis_and_both_sides_of_the_boundary() {
    let all = cases();
    for mode in ["12", "14", "15"] {
        assert!(all.iter().any(|c| c.mode == mode && c.rule == "least" && c.rel == "above"), "mode {mode}");
    }
    for room in ["r12", "r24"] {
        for cols in ["one", "two", "twova"] {
            for rule in ["least", "exact"] {
                for rel in ["below", "equal", "above"] {
                    for mode in ["14", "15"] {
                        assert!(all.iter().any(|c| c.room == room && c.cols == cols && c.rule == rule && c.rel == rel && c.mode == mode), "{room} {cols} {rule} {rel} {mode}");
                    }
                }
            }
        }
    }
    for extra in ["hrule-atleast", "val0", "cantsplit", "page"] {
        assert!(all.iter().any(|c| c.extra == extra), "{extra}");
    }
    assert!(all.iter().any(|c| c.rows == "2") && all.iter().any(|c| c.group == "E"));
    let word = read_places("word.tsv");
    for c in &all {
        assert!(word.contains_key(&(c.id.clone(), "W1".to_string())) && word.contains_key(&(c.id.clone(), "A".to_string())), "{} measured in word.tsv", c.id);
    }
}

/// Measures PDFs (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf>,<pdf>… IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_a_pdf() {
    let pdfs: Vec<Vec<u8>> = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE").split(',').map(|p| std::fs::read(p).expect("the PDF")).collect();
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let places = measure(&pdfs);
    let mut text = String::from("# id\tmark\tpage_from_start\tbaseline\n");
    for ((id, mark), (page, y)) in &places {
        text += &format!("{id}\t{mark}\t{page}\t{y:.2}\n");
    }
    std::fs::write(out, text).expect("the TSV is written");
}
