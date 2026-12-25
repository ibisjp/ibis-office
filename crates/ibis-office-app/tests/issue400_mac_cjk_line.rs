// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192): the line pitch of the Mac's own East Asian typefaces (Hiragino Mincho ProN W3, Hiragino Maru Gothic ProN W4, Hiragino Sans W6, Songti SC,
//! Apple SD Gothic Neo), which are not in Office's metric table, must be Word for Mac's on a Mac; typefaces in the table, other typefaces, and every typeface on Windows and Linux
//! keep today's pitch. Design: `tasks/doc/test-design/issue-400-mac-cjk-line.md`.
//!
//! The document is `test/fixtures/k0192-mac-probe/M7-cjk-line.docx` (written by `scripts/gen-issue400-cjk-line-fixture.py`; one case a page, the case list in
//! `M7-cjk-line-cases.tsv`). Word for Mac's pitches (`M7-cjk-line-word.tsv`) are this file's own measure of Word for Mac 16.115.3's PDF of it; today's pitches
//! (`M7-cjk-line-golden.<os>.tsv`) are its measure of ibisOffice's PDF before the change.
//! Windows' golden C37 (Times New Roman with Songti SC, 8 pt, at least 30 pt, mixed text) is 30.000, not the 30.080 of before: Windows Word 365's PDF of the fixture
//! (16.0.20625, en-US, hidden COM, 2026-12-22; `M7-cjk-line-word.windows.tsv`) has 30.006, which ibisOffice draws since the English Word's `w:hint="eastAsia"` rule.
//! C66 and C67 (Helvetica, which Windows draws in Arial) are 17.900 and 15.560 since #461's stand-ins, not the 15.880 and 13.860 of before: Windows Word 365 has 17.900
//! and 15.580 (the same file).
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_cjk_line -- --ignored measure_a_pdf`.
//! To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    root().join("test/fixtures/k0192-mac-probe")
}

/// One row of `M7-cjk-line-cases.tsv`.
#[derive(Clone, Debug)]
struct Case {
    label: String,
    group: String,
    ascii: String,
    east_asia: String,
    size: String,
    rule: String,
    text: String,
    weight: String,
    kind: String,
    grid: String,
}

fn cases() -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir().join("M7-cjk-line-cases.tsv")).expect("the case list");
    tsv.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                label: f[0].into(),
                group: f[1].into(),
                ascii: f[2].into(),
                east_asia: f[3].into(),
                size: f[4].into(),
                rule: f[5].into(),
                text: f[6].into(),
                weight: f[7].into(),
                kind: f[8].into(),
                grid: f[9].into(),
            }
        })
        .collect()
}

fn read_pitches(name: &str) -> Option<BTreeMap<String, f32>> {
    let tsv = std::fs::read_to_string(fixture_dir().join(name)).ok()?;
    Some(
        tsv.lines()
            .skip(1)
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_string(), v.trim().parse().expect("a pitch")))
            .collect(),
    )
}

fn write_pitches(path: &Path, pitches: &BTreeMap<String, f32>) {
    let mut out = String::from("label\tpitch\n");
    for (k, v) in pitches {
        out += &format!("{k}\t{v:.3}\n");
    }
    std::fs::write(path, out).expect("the TSV is written");
}

fn is_cjk(ch: char) -> bool {
    let u = ch as u32;
    (0x3040..=0x30FF).contains(&u) || (0x3400..=0x9FFF).contains(&u) || (0xAC00..=0xD7A3).contains(&u) || (0x1100..=0x11FF).contains(&u) || (0x3130..=0x318F).contains(&u)
}

/// The mean line pitch of each case, read from the PDF: per page the characters are put in lines (by the bottom of their boxes), and each line's position is the median
/// bottom of one kind of character (the East Asian ones where the text has them, else the Latin letters), so that a line of two typefaces is compared with itself.
/// "para": from the second line to the last (the first holds the label); "empty": a quarter of the distance between the two label lines; "single": from the first to the last.
fn measure(pdf: Vec<u8>, cases: &[Case]) -> BTreeMap<String, f32> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let by_label: BTreeMap<&str, &Case> = cases.iter().map(|c| (c.label.as_str(), c)).collect();
    let mut out = BTreeMap::new();
    for i in 0..count {
        let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars;
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
            match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 2.0) {
                Some(l) => l.1.push(c),
                None => lines.push((c.rect_pt.y1, vec![c])),
            }
        }
        let text = |l: &Vec<&CharBox>| -> String {
            let mut s = l.clone();
            s.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            s.iter().map(|c| c.ch).collect()
        };
        let Some(label) = lines.iter().map(|l| text(&l.1)).find_map(|t| t.get(..3).filter(|p| p.starts_with('C') && p[1..].chars().all(|d| d.is_ascii_digit())).map(str::to_string)) else {
            continue;
        };
        let Some(case) = by_label.get(label.as_str()) else { continue };
        // Lines in reading order: the label's line is the first.
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        if text(&lines.last().unwrap().1).starts_with(&label) && !text(&lines[0].1).starts_with(&label) {
            lines.reverse();
        }
        let cjk = case.text != "latin";
        let position = |l: &Vec<&CharBox>, skip_label: bool| -> Option<f32> {
            let mut s = l.clone();
            s.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let mut ys: Vec<f32> =
                s.iter().skip(if skip_label { 3 } else { 0 }).filter(|c| if cjk { is_cjk(c.ch) } else { c.ch.is_ascii_alphabetic() }).map(|c| c.rect_pt.y1).collect();
            if ys.is_empty() {
                return None;
            }
            ys.sort_by(f32::total_cmp);
            Some(ys[ys.len() / 2])
        };
        let pitch = match case.kind.as_str() {
            "empty" => {
                let ends: Vec<f32> = lines.iter().filter(|l| text(&l.1).starts_with(&label)).map(|l| l.0).collect();
                (ends.len() == 2).then(|| (ends[1] - ends[0]).abs() / 4.0)
            }
            _ => {
                let from = if case.kind == "single" { 0 } else { 1 };
                let known: Vec<(usize, f32)> =
                    lines.iter().enumerate().skip(from).filter_map(|(n, l)| position(&l.1, case.kind == "single").map(|y| (n, y))).collect();
                match (known.first(), known.last()) {
                    (Some(a), Some(b)) if b.0 > a.0 => Some((b.1 - a.1).abs() / (b.0 - a.0) as f32),
                    _ => None,
                }
            }
        };
        if let Some(p) = pitch {
            out.insert(label, p);
        }
    }
    out
}

/// ibisOffice's PDF of the fixture, measured: written once for all the tests of the run (they run in parallel, and each writing it into the same folder removed the
/// others' PDF before they read it).
fn exported() -> BTreeMap<String, f32> {
    static ONCE: std::sync::OnceLock<BTreeMap<String, f32>> = std::sync::OnceLock::new();
    ONCE.get_or_init(export).clone()
}

fn export() -> BTreeMap<String, f32> {
    let dir = root().join("target/issue400-mac-cjk-line");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(fixture_dir().join("M7-cjk-line.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    measure(std::fs::read(dir.join("M7-cjk-line.pdf")).expect("a PDF was written"), &cases())
}

fn describe(c: &Case) -> String {
    format!("{} {}/{} {}pt {} {} {} {} {}", c.label, c.ascii, c.east_asia, c.size, c.rule, c.text, c.weight, c.kind, c.grid)
}

/// Compares the cases of `groups` (or of `labels`) with `want`, within `tolerance` points. Every case must have been measured on both sides.
fn compare(got: &BTreeMap<String, f32>, want: &BTreeMap<String, f32>, pick: impl Fn(&Case) -> bool, tolerance: f32, what: &str) {
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases().iter().filter(|c| pick(c)) {
        n += 1;
        match (got.get(&c.label), want.get(&c.label)) {
            (Some(g), Some(w)) if (g - w).abs() <= tolerance => {}
            (g, w) => wrong.push(format!("{}: ibisOffice {g:?}, {what} {w:?}", describe(c))),
        }
    }
    assert!(n > 0, "no case picked");
    assert!(wrong.is_empty(), "{} of {n} cases unlike {what}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Word for Mac's pitches. Its PDF puts lines on a grid of 1/300 inch (0.24 pt), so a mean of k pitches is off by up to 0.24 / k (k is 4 or more here): the cases allow
/// 0.1 pt (the Windows decision of 2026-12-20 01:51) and that rounding.
#[cfg(target_os = "macos")]
fn word() -> BTreeMap<String, f32> {
    read_pitches("M7-cjk-line-word.tsv").expect("M7-cjk-line-word.tsv")
}

#[cfg(target_os = "macos")]
const WORD_TOLERANCE: f32 = 0.1 + 0.24 / 4.0;

const MAC_FACES: [&str; 5] = ["Hiragino Mincho ProN W3", "Hiragino Maru Gothic ProN W4", "Hiragino Sans W6", "Songti SC", "Apple SD Gothic Neo"];

/// T1–T25: the grid Word for Mac was first measured on (5 typefaces × 10.5/12 pt × single/1.15 lines, Latin text) and each typeface's own script at 12 pt, 1.15 lines.
#[cfg(target_os = "macos")]
#[test]
fn t01_mac_own_cjk_faces_measured_grid_has_word_for_macs_pitch() {
    compare(&exported(), &word(), |c| c.group == "B", WORD_TOLERANCE, "Word for Mac");
}

/// T26–T55: all pairs of typeface × size (8, 10.5, 12, 20) × rule (auto 1, 1.15, 2 lines, exactly 18 pt, at least 12 pt, at least 30 pt) × text (Latin, own script,
/// own script with Times New Roman Latin) × weight (regular, bold).
#[cfg(target_os = "macos")]
#[test]
fn t26_mac_own_cjk_faces_all_pairs_have_word_for_macs_pitch() {
    compare(&exported(), &word(), |c| c.group == "P", WORD_TOLERANCE, "Word for Mac");
}

/// T71–T78 (not T75, which is in T56): empty paragraphs (the paragraph mark's typeface), one-line paragraphs, a Mac face named for ascii with ＭＳ 明朝 for eastAsia,
/// and the document grid (lines snap to 18 pt multiples).
#[cfg(target_os = "macos")]
#[test]
fn t71_mac_own_cjk_faces_edges_have_word_for_macs_pitch() {
    compare(&exported(), &word(), |c| c.group == "E", WORD_TOLERANCE, "Word for Mac");
}

/// T56–T70 and T75: on a Mac, typefaces in Office's metric table (ＭＳ 明朝, Times New Roman), a Latin Mac face (Helvetica), a name that is not installed
/// ("Hiragino Fake W3") and a Mac face named only for eastAsia under Latin text keep today's pitch exactly (to 0.01 pt). Not 游明朝's three (`yu_mincho_of_k`), which
/// `t59_yu_mincho_has_word_for_macs_pitch` compares with Word for Mac.
/// The four with Helvetica (C65, C66, C67, C75) were made Word for Mac's line of a typeface of the Mac's own on 2026-12-22 (#400 Mac wave next, docx `word_line_of`:
/// AppKit's line, Helvetica's with AppKit's 20 % more) and so moved toward Word for Mac's pitches of `M7-cjk-line-word.tsv`: C65 12.336 to 12.600 (Word 12.624), C66
/// 16.22 to 16.56 (Word 17.88), C67 14.30 to 14.40 (Word 15.56), C75 14.112 to 14.400 (Word 14.400). The golden has the new values.
#[cfg(target_os = "macos")]
#[test]
fn t56_other_faces_keep_todays_pitch_on_a_mac() {
    let golden = read_pitches("M7-cjk-line-golden.macos.tsv").expect("M7-cjk-line-golden.macos.tsv");
    compare(&exported(), &golden, |c| c.group == "K" && !yu_mincho_of_k(c), 0.01, "today's ibisOffice on macOS");
}

/// The cases of K whose eastAsia typeface is 游明朝 (C59, C60 and C61).
#[cfg(target_os = "macos")]
fn yu_mincho_of_k(c: &Case) -> bool {
    c.group == "K" && c.east_asia == "游明朝" // i18n-ok（書体の名前）
}

/// T59–T61: 游明朝 at 10.5 pt single, 12 pt 1.15 lines and 12 pt at least 12 pt (Latin, its own script, Times New Roman's Latin with it) have Word for Mac's pitch.
/// They were in T56 (today's pitch kept) until #400 item 6 (`tasks/doc/test-design/issue-400-YuMincho.md`, the user's decision of 2026-12-20 20:31): Word for Mac makes
/// the line of 游明朝 1.3 times the `hhea` height of its own copy, 17.19 pt at 12 pt, where today's was the Windows height's (20.08), and this file's Word measures of them
/// (`M7-cjk-line-word.tsv`: 15.072, 19.800, 17.200) are that line, not today's.
#[cfg(target_os = "macos")]
#[test]
fn t59_yu_mincho_has_word_for_macs_pitch() {
    compare(&exported(), &word(), yu_mincho_of_k, WORD_TOLERANCE, "Word for Mac");
}

/// T79: off a Mac every case keeps today's pitch (the Mac's faces are not there; what stands in for them must not change).
#[cfg(not(target_os = "macos"))]
#[test]
fn t79_every_case_keeps_todays_pitch_off_a_mac() {
    let os = std::env::consts::OS;
    let name = format!("M7-cjk-line-golden.{os}.tsv");
    let golden = read_pitches(&name).unwrap_or_else(|| panic!("{name}"));
    compare(&exported(), &golden, |_| true, 0.01, &format!("today's ibisOffice on {os}"));
}

/// The case list names the five Mac faces and keeps the groups apart (a guard on the fixture, not on ibisOffice).
#[test]
fn the_case_list_covers_every_mac_face_in_every_group() {
    let all = cases();
    for group in ["B", "P"] {
        for face in MAC_FACES {
            assert!(all.iter().any(|c| c.group == group && c.east_asia == face), "{group} has no case of {face}");
        }
    }
    // No case of K draws a letter with a Mac face (C75 names one for eastAsia, but its text is Latin only).
    assert!(all.iter().filter(|c| c.group == "K").all(|c| !MAC_FACES.contains(&c.ascii.as_str()) && (c.text == "latin" || !MAC_FACES.contains(&c.east_asia.as_str()))));
    assert!(all.iter().any(|c| c.kind == "empty") && all.iter().any(|c| c.kind == "single") && all.iter().any(|c| c.grid == "grid"));
    assert!(all.iter().any(|c| c.weight == "bold") && all.iter().any(|c| c.text == "mixed"));
    for rule in ["auto240", "auto276", "auto480", "exact18", "least12", "least30"] {
        assert!(all.iter().any(|c| c.rule == rule), "no case of {rule}");
    }
    for size in ["8", "10.5", "12", "20"] {
        assert!(all.iter().any(|c| c.size == size), "no case of {size} pt");
    }
}

/// Measures a PDF (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_a_pdf() {
    let pdf = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let pitches = measure(std::fs::read(pdf).expect("the PDF"), &cases());
    assert_eq!(pitches.len(), cases().len(), "every case measured: {:?}", cases().iter().filter(|c| !pitches.contains_key(&c.label)).map(|c| &c.label).collect::<Vec<_>>());
    write_pitches(Path::new(&out), &pitches);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    let pitches = exported();
    assert_eq!(pitches.len(), cases().len(), "every case measured: {:?}", cases().iter().filter(|c| !pitches.contains_key(&c.label)).map(|c| &c.label).collect::<Vec<_>>());
    write_pitches(&fixture_dir().join(format!("M7-cjk-line-golden.{}.tsv", std::env::consts::OS)), &pitches);
}
