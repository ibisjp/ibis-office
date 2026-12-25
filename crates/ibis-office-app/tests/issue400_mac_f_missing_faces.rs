// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) F: on a Mac, a line in a face of a typeface that has no file for it (the bold of Lucida Sans Unicode, the italic of Tahoma,
//! the bold italic of Goudy Old Style: Word makes the face up) is as high as Word for Mac's (Lucida Sans Unicode bold 11 pt: 16.9 pt), and the faces
//! that have a file keep today's line. Design: `tasks/doc/test-design/issue-400-F.md`.
//!
//! The document is `test/fixtures/issue400-f/f.docx` (written by `scripts/gen-issue400-f-g-fixtures.py`; one case a page, the case list in `cases.tsv`).
//! Word for Mac's lines (`word.tsv`) are to be this file's measure of Word for Mac's PDF of it (`tasks/doc/requests/issue-400-F-G-word.md`); until then the
//! tests that compare with Word are ignored. Today's lines (`golden.macos.tsv`) are its measure of ibisOffice's PDF before the change.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_f_missing_faces -- --ignored measure_a_pdf`.
//! To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
#![cfg(target_os = "macos")]

const FIXTURE: &str = "test/fixtures/issue400-f";
const DOC: &str = "f";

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
        // Whitespace counts for the baseline (the line break's glyph), not for the label.
        for c in chars.iter() {
            match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 0.5) {
                Some(l) => l.1.push(c),
                None => lines.push((c.rect_pt.y1, vec![c])),
            }
        }
        let mut found: BTreeMap<(String, usize), f32> = BTreeMap::new();
        for (_, mut line) in lines {
            // The line's baseline is its lowest: Word for Mac draws a made-up bold (filled and stroked glyphs) about half its stroke higher, while the
            // line's other glyphs (the line break's) stay on the baseline.
            let y = line.iter().map(|c| c.rect_pt.y1).fold(f32::MIN, f32::max);
            line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let text: Vec<char> = line.iter().map(|c| c.ch).filter(|ch| !ch.is_whitespace()).collect();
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

/// The usWin ascent and descent and the units per em of a TrueType file (the first face of a collection).
fn win_height(path: &str) -> f32 {
    let b = std::fs::read(path).unwrap_or_else(|_| panic!("{path}"));
    let u16_at = |o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
    let u32_at = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let base = if &b[0..4] == b"ttcf" { u32_at(12) } else { 0 };
    let table = |tag: &[u8; 4]| (0..u16_at(base + 4) as usize).map(|i| base + 12 + 16 * i).find(|&r| &b[r..r + 4] == tag).map(|r| u32_at(r + 8)).expect("the table");
    let (head, os2) = (table(b"head"), table(b"OS/2"));
    (u16_at(os2 + 74) as f32 + u16_at(os2 + 76) as f32) / u16_at(head + 18) as f32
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

fn missing(c: &Case) -> bool {
    c["missing"] == "missing"
}

/// TF1: a line all in a face that has no file (bold, italic, bold italic of 9 typefaces), at 8, 11 and 20 pt, single lines, is Word for Mac's line.
#[test]
#[ignore = "the made-up faces now take their regular face's line (#400 F) and Century Word for Mac's own copy's (#400 (4)); what fails is the made-up faces of Franklin Gothic Medium, Goudy Old Style and Bell MT, which Office for Windows does not ship, and Tahoma's italic at 1.15 lines"]
fn tf1_a_made_up_face_makes_word_for_macs_line() {
    compare(&read_lines("word.tsv"), |c| missing(c) && c["kind"] == "whole" && c["rule"] == "auto240", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TF2: the same at 11 pt with 1.15 lines and at least 24 pt (larger than the line).
#[test]
#[ignore = "the made-up faces now take their regular face's line (#400 F) and Century Word for Mac's own copy's (#400 (4)); what fails is the made-up faces of Franklin Gothic Medium, Goudy Old Style and Bell MT, which Office for Windows does not ship, and Tahoma's italic at 1.15 lines"]
fn tf2_a_made_up_face_with_other_line_rules_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| missing(c) && c["kind"] == "whole" && (c["rule"] == "auto276" || c["rule"] == "least24"), ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TF3: a Times New Roman label and a run in a made-up face: the line is the taller of the two, as Word for Mac's.
#[test]
#[ignore = "the made-up faces now take their regular face's line (#400 F) and Century Word for Mac's own copy's (#400 (4)); what fails is the made-up faces of Franklin Gothic Medium, Goudy Old Style and Bell MT, which Office for Windows does not ship, and Tahoma's italic at 1.15 lines"]
fn tf3_a_made_up_face_beside_times_new_roman_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| missing(c) && c["kind"] == "mixed", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TF4: an exact line (18 pt) is 18 pt with its baseline where Word for Mac puts it, whatever the face.
#[test]
fn tf4_an_exact_line_is_word_for_macs() {
    compare(&read_lines("word.tsv"), |c| c["rule"] == "exact18", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// TF5: the faces that have a file (the regular of every typeface, Tahoma's bold, Franklin Gothic Medium's italic, all of Verdana and Times New Roman) keep
/// today's place and pitch exactly (to 0.01 pt), every size and line rule.
#[test]
fn tf5_faces_that_have_a_file_keep_todays_line() {
    compare(&read_lines("golden.macos.tsv"), |c| !missing(c), 0.01, 0.01, "today's ibisOffice on macOS");
}

/// The file of the regular face of a typeface of the fixture (Word for Mac's own fonts, else the Mac's).
fn regular_file(typeface: &str) -> String {
    let word = "/Applications/Microsoft Word.app/Contents/Resources/DFonts/";
    let mac = "/System/Library/Fonts/Supplemental/";
    match typeface {
        "Lucida Sans Unicode" => format!("{word}Lucida Sans Unicode.ttf"),
        "Tahoma" => format!("{word}tahoma.ttf"),
        "Comic Sans MS" => format!("{mac}Comic Sans MS.ttf"),
        "Impact" => format!("{mac}Impact.ttf"),
        "Franklin Gothic Medium" => format!("{word}Franklin Gothic Medium.ttf"),
        "Goudy Old Style" => format!("{word}Goudy Old Style.ttf"),
        "Bell MT" => format!("{word}BellMT.ttf"),
        "Lucida Console" => format!("{word}Lucida Console.ttf"),
        "Century" => format!("{word}Century.ttf"),
        other => panic!("no file listed for {other}"),
    }
}

/// TF6: Word for Mac's pitch of a made-up face is the usWin height (usWinAscent + usWinDescent) of the typeface's regular file times the size and the
/// line's spacing (the commander's reading of #400, Lucida Sans Unicode bold 11 pt 16.9 pt). A guard on that reading and on `word.tsv`, not on ibisOffice:
/// if it fails, the reading is wrong and the design is to be told, not the tests TF1 to TF3.
#[test]
#[ignore = "Word for Mac does not follow it for the made-up bold italic of Goudy Old Style (1.2 x the size) and Bell MT (20 pt): see issue-400-F.md"]
fn tf6_word_for_macs_pitch_is_the_regular_files_win_height() {
    let word = read_lines("word.tsv");
    let mut wrong = Vec::new();
    for c in cases().iter().filter(|c| missing(c) && c["kind"] == "whole" && (c["rule"] == "auto240" || c["rule"] == "auto276")) {
        let spacing = if c["rule"] == "auto240" { 1.0 } else { 1.15 };
        let want = win_height(&regular_file(&c["typeface"])) * size(c) * spacing;
        let pitch = word[&c["id"]].1;
        if (pitch - want).abs() > PITCH_TOLERANCE {
            wrong.push(format!("{} {}: Word {pitch}, the regular file's win height {want:.2}", c["id"], describe(c)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The example of #400: Lucida Sans Unicode bold 11 pt, a single line, is 16.9 pt in Word for Mac (a guard on `word.tsv`).
#[test]
fn tf7_the_example_is_16_9_pt() {
    let word = read_lines("word.tsv");
    let c = cases().into_iter().find(|c| c["typeface"] == "Lucida Sans Unicode" && c["face"] == "b" && c["kind"] == "whole" && c["size"] == "11" && c["rule"] == "auto240").expect("the case");
    assert!((word[&c["id"]].1 - 16.9).abs() <= PITCH_TOLERANCE, "{:?}", word[&c["id"]]);
}

/// The case list holds every typeface and face, the missing ones as the fonts are (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_the_design() {
    let all = cases();
    let typefaces: std::collections::BTreeSet<&str> = all.iter().map(|c| c["typeface"].as_str()).collect();
    assert_eq!(typefaces.len(), 11, "{typefaces:?}");
    for t in &typefaces {
        for face in ["r", "b", "i", "bi"] {
            let n = all.iter().filter(|c| c["typeface"] == *t && c["face"] == face).count();
            assert_eq!(n, 7, "{t} {face}: 3 sizes, 3 rules and the mixed line");
        }
    }
    let missing_faces = all.iter().filter(|c| missing(c)).map(|c| (c["typeface"].clone(), c["face"].clone())).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(missing_faces.len(), 20, "{missing_faces:?}");
    for (face, at_least) in [("b", 5), ("i", 6), ("bi", 9)] {
        assert!(missing_faces.iter().filter(|m| m.1 == face).count() >= at_least, "{face} missing in at least {at_least} typefaces");
    }
    // The regular face of every typeface but the controls has a file listed for TF6.
    for t in typefaces.iter().filter(|t| !["Verdana", "Times New Roman"].contains(t)) {
        assert!(Path::new(&regular_file(t)).exists() || !Path::new("/Applications/Microsoft Word.app").exists(), "{t}: {}", regular_file(t));
    }
}
