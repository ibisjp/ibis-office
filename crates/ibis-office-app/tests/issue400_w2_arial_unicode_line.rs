// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) W2: on a Mac, the line of a run in Arial Unicode MS is Word for Mac's. Word for Mac takes the Mac's own file
//! (`/System/Library/Fonts/Supplemental/Arial Unicode.ttf`): its `hhea` ascender and descender (2189 and 555 of 2048, the same as its usWin ones; not the OS/2 typo ones,
//! 1491, 430 and a gap of 270, nor the 2189 and 485 of Office's Windows file). A run in it as the ascii, hAnsi or eastAsia typeface makes the line 1.3 times that height,
//! the room shared above and below; a complex-script run (`w:rtl` or `w:cs`) whose cs typeface it is makes the line that height itself, without the 1.3.
//! Design: `tasks/doc/test-design/issue-400-W2.md`.
//!
//! The document is `test/fixtures/issue400-w2/w2.docx` (written by `scripts/gen-issue400-w2-fixture.py`; one case a page, the case list in `cases.tsv`).
//! Word for Mac's lines (`word.tsv`) are this file's own measure of Word for Mac 16.115.3's PDF of it (2026-12-20); today's lines of the Times New Roman cases
//! (`golden.macos.tsv`) its measure of ibisOffice's PDF before the change.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_w2_arial_unicode_line -- --ignored measure_a_pdf`.
//! To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/issue400-w2")
}

/// One row of `cases.tsv`.
#[derive(Clone, Debug)]
struct Case {
    id: String,
    kind: String,
    size: f32,
    rule: String,
}

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("cases.tsv")).expect("the case list");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case { id: f[0].into(), kind: f[1].into(), size: f[2].parse().expect("a size"), rule: f[3].into() }
        })
        .collect()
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
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).unwrap_or_else(|_| panic!("{name}"));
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

/// ibisOffice's PDF of the fixture `name` (a path under the fixture directory, without `.docx`), measured.
fn export(name: &str) -> Lines {
    let dir = root().join("target/issue400-w2").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(fixture_dir().join(format!("{name}.docx")))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let stem = Path::new(name).file_name().unwrap().to_string_lossy().into_owned();
    measure(std::fs::read(dir.join(format!("{stem}.pdf"))).expect("a PDF was written"))
}

/// ibisOffice's PDF of the fixture, measured once for all the tests of the run.
fn exported() -> Lines {
    static ONCE: std::sync::OnceLock<Lines> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| export("w2")).clone()
}

/// Word for Mac's PDF puts lines on a grid of 1/300 inch (0.24 pt): the first line's place is off by up to 0.24, a mean of four pitches by 0.06.
const ABOVE_TOLERANCE: f32 = 0.25;
const PITCH_TOLERANCE: f32 = 0.1;

fn compare(want: &Lines, pick: impl Fn(&Case) -> bool, above: f32, pitch: f32, what: &str) {
    let got = exported();
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        match (got.get(&c.id), want.get(&c.id)) {
            (Some(g), Some(w)) if (g.0 - w.0).abs() <= above && (g.1 - w.1).abs() <= pitch => {}
            (g, w) => wrong.push(format!("{} {} {}pt {}: ibisOffice {g:?}, {what} {w:?} (above the baseline, pitch)", c.id, c.kind, c.size, c.rule)),
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} of {n} cases unlike {what}:\n{}", wrong.len(), wrong.join("\n"));
}

/// The kinds whose Arial Unicode MS run is ascii, hAnsi or eastAsia (1.3 times the height) and those whose run is a complex script one (the height itself).
const TIMES_1_3: [&str; 4] = ["latin", "whole", "cjk", "quote"];
const COMPLEX: [&str; 2] = ["rtl", "cs"];

/// T1: a line with a run in Arial Unicode MS as its ascii, hAnsi or eastAsia typeface (Latin letters, the whole line, ideographs, a left double quotation mark)
/// is 1.3 times `hhea`'s height at sizes 10, 11, 12 and 20, single and 1.15 lines, at least 12 and 24 pt.
#[test]
fn w2_t1_an_arial_unicode_run_makes_the_line_1_3_times_its_hhea_height() {
    compare(&read_lines("word.tsv"), |c| TIMES_1_3.contains(&c.kind.as_str()) && c.rule != "exact18", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// T2: a complex-script run (right to left with lang ar-SA, or `w:cs`) whose cs typeface is Arial Unicode MS makes the line its `hhea` height, without the 1.3
/// (the bench's 2e04202552 and its versions: the rtl “ before "El botón").
#[test]
fn w2_t2_a_complex_script_arial_unicode_run_makes_the_line_its_hhea_height() {
    compare(&read_lines("word.tsv"), |c| COMPLEX.contains(&c.kind.as_str()) && c.rule != "exact18", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// T3: an exact line (18 pt) is 18 pt with its baseline where Word for Mac puts it, whatever the run (the setting the change must not touch).
#[test]
fn w2_t3_an_exact_line_is_untouched() {
    compare(&read_lines("word.tsv"), |c| c.rule == "exact18", ABOVE_TOLERANCE, PITCH_TOLERANCE, "Word for Mac");
}

/// T4: lines of Times New Roman alone keep today's place and pitch exactly (to 0.01 pt).
#[test]
fn w2_t4_times_new_roman_lines_keep_todays_line() {
    compare(&read_lines("golden.macos.tsv"), |c| c.kind == "none", 0.01, 0.01, "today's ibisOffice on macOS");
}

/// The `hhea` ascender and descender, the OS/2 typo ascender, descender and gap, the usWin ascent and descent, and the units per em of a TrueType file.
fn vertical_metrics(path: &str) -> ([f32; 2], [f32; 3], [f32; 2], f32) {
    let b = std::fs::read(path).expect("the font file");
    let u16_at = |o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
    let i16_at = |o: usize| i16::from_be_bytes([b[o], b[o + 1]]) as f32;
    let u32_at = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let table = |tag: &[u8; 4]| (0..u16_at(4) as usize).map(|i| 12 + 16 * i).find(|&r| &b[r..r + 4] == tag).map(|r| u32_at(r + 8)).expect("the table");
    let (head, hhea, os2) = (table(b"head"), table(b"hhea"), table(b"OS/2"));
    let upem = u16_at(head + 18) as f32;
    ([i16_at(hhea + 4), -i16_at(hhea + 6)], [i16_at(os2 + 68), -i16_at(os2 + 70), i16_at(os2 + 72)], [u16_at(os2 + 74) as f32, u16_at(os2 + 76) as f32], upem)
}

/// T5: Word for Mac's pitches are the `hhea` height (here the same as the usWin one) of the Mac's file, times 1.3 for an ascii or eastAsia run, times 1 for a
/// complex-script one, times the size and the line's spacing; the OS/2 typo height (with or without its gap) gives none of them. A guard on the identification
/// (`word.tsv` and the Mac's file), not on ibisOffice.
#[test]
fn w2_t5_word_for_macs_pitch_is_the_hhea_height_of_the_macs_file() {
    let (hhea, typo, win, upem) = vertical_metrics("/System/Library/Fonts/Supplemental/Arial Unicode.ttf");
    assert_eq!((hhea, win), ([2189.0, 555.0], [2189.0, 555.0]), "the Mac's file is the one measured");
    let height = (hhea[0] + hhea[1]) / upem;
    let typo_heights = [(typo[0] + typo[1]) / upem, (typo[0] + typo[1] + typo[2]) / upem];
    let word = read_lines("word.tsv");
    let mut wrong = Vec::new();
    for c in cases().iter().filter(|c| c.kind != "none" && (c.rule == "auto240" || c.rule == "auto276")) {
        let spacing = if c.rule == "auto240" { 1.0 } else { 1.15 };
        let k = if COMPLEX.contains(&c.kind.as_str()) { 1.0 } else { 1.3 };
        let pitch = word[&c.id].1;
        let want = k * height * c.size * spacing;
        if (pitch - want).abs() > PITCH_TOLERANCE {
            wrong.push(format!("{} {} {}pt {}: Word {pitch}, {k} x hhea {want}", c.id, c.kind, c.size, c.rule));
        }
        for t in typo_heights {
            for k in [1.0, 1.3] {
                assert!((pitch - k * t * c.size * spacing).abs() > PITCH_TOLERANCE, "{}: the typo height {t} x {k} gives Word's pitch too", c.id);
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T6: the rule in its general form, beyond Arial Unicode MS (`tasks/doc/test-design/issue-400-W2.md` section 6). A complex-script run (`w:cs`, or `w:rtl` with lang
/// ar-SA) loses the room of its East Asian line only where its typeface is both one of the Mac's own and has the Hebrew or Arabic code page: Arial Unicode MS. Office's
/// typefaces (游明朝, メイリオ, ＭＳ ゴシック, SimSun, Malgun Gothic, Yu Gothic, and Malgun Gothic Semilight, which has the Hebrew code page) and the Mac's own without those
/// code pages (Songti SC, Hiragino Mincho ProN W3, Apple SD Gothic Neo) keep it. Word for Mac 16.115.3's PDF of `cs-probe/probe.docx` (`scripts/gen-issue400-w2-cs-probe.py`,
/// 12 pt, single lines; `cs-probe/word.tsv`): each typeface's cs and rtl lines are as far from its latin line in ibisOffice as in Word. The difference is compared, not
/// the line itself: the lines of some of these typefaces are not yet Word for Mac's (游明朝 and Yu Gothic 20.10 for Word's 17.22, SimSun 13.80 for 15.54; not this change).
#[test]
fn w2_t6_only_a_macs_own_typeface_with_the_hebrew_or_arabic_code_page_loses_the_room_in_a_complex_script_run() {
    let tsv = std::fs::read_to_string(fixture_dir().join("cs-probe/probe.tsv")).expect("the probe's case list");
    let cases: Vec<(String, String, String)> = tsv
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].to_string(), f[1].to_string(), f[2].to_string())
        })
        .collect();
    let (word, got) = (read_lines("cs-probe/word.tsv"), export("cs-probe/probe"));
    let pitch = |lines: &Lines, face: &str, kind: &str| {
        let id = &cases.iter().find(|c| c.2 == face && c.1 == kind).unwrap_or_else(|| panic!("{face} {kind}")).0;
        lines.get(id).unwrap_or_else(|| panic!("{id} measured")).1
    };
    let faces: std::collections::BTreeSet<&str> = cases.iter().map(|c| c.2.as_str()).collect();
    assert_eq!(faces.len(), 12, "the probe's typefaces");
    let mut wrong = Vec::new();
    for face in faces {
        for kind in COMPLEX {
            let (w, g) = (pitch(&word, face, kind) - pitch(&word, face, "latin"), pitch(&got, face, kind) - pitch(&got, face, "latin"));
            if (w - g).abs() > PITCH_TOLERANCE {
                wrong.push(format!("{face} {kind}: ibisOffice {g:+.2} from its latin line, Word for Mac {w:+.2}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The case list holds every kind, size and line (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_every_kind_size_and_line() {
    let all = cases();
    let word = read_lines("word.tsv");
    for kind in ["none", "latin", "whole", "rtl", "cjk", "cs", "quote"] {
        for size in [10.0, 11.0, 12.0, 20.0] {
            for rule in ["auto240", "auto276", "exact18", "least12", "least24"] {
                let c = all.iter().find(|c| c.kind == kind && c.size == size && c.rule == rule).unwrap_or_else(|| panic!("{kind} {size} {rule}"));
                assert!(word.contains_key(&c.id), "{} measured in word.tsv", c.id);
            }
        }
    }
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
