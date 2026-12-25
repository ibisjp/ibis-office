// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane's items 1, 3 and 6 (requirements from Word for Mac's behaviour; designs `tasks/doc/test-design/issue-400-A.md`, `issue-400-D.md`,
//! `issue-400-YuMincho.md`):
//! - A (item 1): a name no PC has whose font table altName is Cambria takes Word for Mac's line (Cambria's) on a Mac, where Cambria is not installed.
//! - D (item 3): a name the PC lacks that has a same-width stand-in (Liberation Serif → Times New Roman and the like) is drawn in its font table altName where the PC
//!   has that, before the stand-in: Word for Mac's line and the altName's widths.
//! - Yu (item 6): 游明朝・Yu Gothic and the faces like them take Word for Mac's line on a Mac (12 pt single lines: 17.19 pt, where Windows' Word gives 20.1).
//!
//! The documents are `test/fixtures/issue400-{a,d,yu}/{a,d,yu}.docx` (written by `scripts/gen-issue400-a-d-yu-fixtures.py`; one case a page, the case list in
//! `cases.tsv`). Word for Mac's measures (`word.tsv`) are this file's measure of Word for Mac's PDF of each (the steps: `tasks/doc/requests/issue-400-A-D-Yu-word.md`);
//! today's (`golden.<os>.tsv`) are its measure of ibisOffice's PDF before the change.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_SET=<a|d|yu> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_a_d_yu
//! -- --ignored measure_a_pdf`. To write this OS's goldens from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ibis_pdf::{CharBox, PdfContainer, interpret};

const SETS: [&str; 3] = ["a", "d", "yu"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir(set: &str) -> PathBuf {
    root().join(format!("test/fixtures/issue400-{set}"))
}

/// One row of a `cases.tsv`.
#[derive(Clone, Debug)]
struct Case {
    label: String,
    group: String,
    font: String,
    east: String,
    alt: String,
    size: String,
    rule: String,
    text: String,
    after: String,
    place: String,
    grid: String,
}

fn cases(set: &str) -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir(set).join("cases.tsv")).expect("the case list");
    tsv.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                label: f[0].into(),
                group: f[1].into(),
                font: f[2].into(),
                east: f[3].into(),
                alt: f[4].into(),
                size: f[5].into(),
                rule: f[6].into(),
                text: f[7].into(),
                after: f[8].into(),
                place: f[9].into(),
                grid: f[10].into(),
            }
        })
        .collect()
}

/// A case's measure: the mean pitch of lines 2 to 6, and the width of line 2's text after its label (the typeface it was drawn in).
#[derive(Clone, Copy, Debug)]
struct Measure {
    pitch: f32,
    width: f32,
}

fn read_measures(path: &Path) -> Option<BTreeMap<String, Measure>> {
    let tsv = std::fs::read_to_string(path).ok()?;
    Some(
        tsv.lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (
                    f[0].to_string(),
                    Measure {
                        pitch: f[1].trim().parse().expect("a pitch"),
                        width: f[2].trim().parse().expect("a width"),
                    },
                )
            })
            .collect(),
    )
}

fn write_measures(path: &Path, measures: &BTreeMap<String, Measure>) {
    let mut out = String::from("label\tpitch\twidth\n");
    for (k, m) in measures {
        out += &format!("{k}\t{:.3}\t{:.2}\n", m.pitch, m.width);
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// Measures each page: the characters are put in lines (by the bottom of their boxes); the lines that start with the label "CnnnWk" are the case's six lines.
/// The pitch is a quarter of the distance from line 2 to line 6 (line 1 is the first under the margin, whose position is not a pitch), each line placed at the
/// median bottom of its label's six characters (drawn in the case's own typeface, so that both PDFs compare one typeface with itself). The width is from the
/// right of line 2's label to the right of its last character.
fn measure(pdf: Vec<u8>, cases: &[Case]) -> BTreeMap<String, Measure> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container)
        .expect("its pages")
        .len();
    let known: std::collections::BTreeSet<&str> = cases.iter().map(|c| c.label.as_str()).collect();
    let mut out = BTreeMap::new();
    for i in 0..count {
        let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, i)
            .expect("the page")
            .text_index
            .chars;
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
            match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 1.0) {
                Some(l) => l.1.push(c),
                None => lines.push((c.rect_pt.y1, vec![c])),
            }
        }
        let mut by_line: BTreeMap<u32, (f32, f32, f32)> = BTreeMap::new();
        let mut label = None;
        for (_, l) in lines.iter_mut() {
            l.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let head: String = l.iter().take(6).map(|c| c.ch).collect();
            if head.len() < 6
                || !head.is_ascii()
                || !known.contains(&head[..4])
                || head.as_bytes()[4] != b'W'
            {
                continue;
            }
            let Some(k) = head[5..].parse::<u32>().ok() else {
                continue;
            };
            label = Some(head[..4].to_string());
            let mut ys: Vec<f32> = l.iter().take(6).map(|c| c.rect_pt.y1).collect();
            ys.sort_by(f32::total_cmp);
            let right = l.iter().map(|c| c.rect_pt.x1).fold(f32::MIN, f32::max);
            by_line.insert(k, (ys[3], l[5].rect_pt.x1, right));
        }
        let (Some(label), Some(a), Some(b)) = (label, by_line.get(&2), by_line.get(&6)) else {
            continue;
        };
        out.insert(
            label,
            Measure {
                pitch: (b.0 - a.0).abs() / 4.0,
                width: a.2 - a.1,
            },
        );
    }
    out
}

/// ibisOffice's PDFs of the three fixtures, measured once for all the tests of the run.
fn exported(set: &str) -> BTreeMap<String, Measure> {
    static ONCE: OnceLock<BTreeMap<String, BTreeMap<String, Measure>>> = OnceLock::new();
    ONCE.get_or_init(|| {
        let dir = root().join("target/issue400-mac-a-d-yu");
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let mut all = BTreeMap::new();
        for set in SETS {
            let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
                .env("IBIS_SETTINGS_DIR", &settings)
                .env("IBIS_NO_SINGLE_INSTANCE", "1")
                .args(["--export", "pdf", "--out-dir"])
                .arg(&dir)
                .arg(fixture_dir(set).join(format!("{set}.docx")))
                .output()
                .expect("the app runs");
            assert!(
                done.status.success(),
                "{}",
                String::from_utf8_lossy(&done.stderr)
            );
            let pdf = std::fs::read(dir.join(format!("{set}.pdf"))).expect("a PDF was written");
            all.insert(set.to_string(), measure(pdf, &cases(set)));
        }
        all
    })[set]
        .clone()
}

fn describe(c: &Case) -> String {
    format!(
        "{} {} [{}/{} alt {}] {}pt {} {} after {} {} {}",
        c.label, c.group, c.font, c.east, c.alt, c.size, c.rule, c.text, c.after, c.place, c.grid
    )
}

/// Compares the picked cases of `set` with `want`: the pitch within `tolerance` points, and (where `widths`) the width within 1% or 0.5 pt (the typeface
/// it was drawn in: Georgia is about 7% wider than Times New Roman, Verdana 15% wider than Arial). Every picked case must be measured on both sides.
fn compare(
    set: &str,
    want: &BTreeMap<String, Measure>,
    pick: impl Fn(&Case) -> bool,
    tolerance: f32,
    widths: bool,
    whose: &str,
) {
    let got = exported(set);
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases(set).iter().filter(|c| pick(c)) {
        n += 1;
        match (got.get(&c.label), want.get(&c.label)) {
            (Some(g), Some(w)) => {
                let pitch_ok = (g.pitch - w.pitch).abs() <= tolerance;
                let width_ok = !widths || (g.width - w.width).abs() <= (w.width * 0.01).max(0.5);
                if !pitch_ok || !width_ok {
                    wrong.push(format!(
                        "{}: ibisOffice {:.3} pt / {:.1} wide, {whose} {:.3} / {:.1}",
                        describe(c),
                        g.pitch,
                        g.width,
                        w.pitch,
                        w.width
                    ));
                }
            }
            (g, w) => wrong.push(format!(
                "{}: ibisOffice {g:?}, {whose} {w:?} (not measured)",
                describe(c)
            )),
        }
    }
    assert!(n > 0, "no case picked");
    assert!(
        wrong.is_empty(),
        "{} of {n} cases of {set} unlike {whose}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Word for Mac's measures. Its PDF puts lines on a grid of 1/300 inch (0.24 pt), so the mean of 4 pitches is off by up to 0.06; the cases allow 0.1 pt
/// (the Windows decision of 2026-12-20 01:51, as `issue400_mac_cjk_line`) and that rounding.
#[cfg(target_os = "macos")]
fn word(set: &str) -> BTreeMap<String, Measure> {
    read_measures(&fixture_dir(set).join("word.tsv"))
        .unwrap_or_else(|| panic!("issue400-{set}/word.tsv: Word for Mac not measured yet"))
}

#[cfg(target_os = "macos")]
const WORD_TOLERANCE: f32 = 0.1 + 0.24 / 4.0;

fn golden(set: &str) -> BTreeMap<String, Measure> {
    let os = std::env::consts::OS;
    let name = format!("golden.{os}.tsv");
    read_measures(&fixture_dir(set).join(&name))
        .unwrap_or_else(|| panic!("issue400-{set}/{name}: today's measure not written yet"))
}

fn asserted(c: &Case) -> bool {
    matches!(c.group.as_str(), "B" | "P" | "E")
}

// ---- A (item 1) ----

/// TA1–TA6: altName Cambria at the bench document's shape (11 pt, 1.15 lines, 10 pt after; a plain name and a CSS-like `"Name", sans-serif`) and at 9–24 pt.
#[cfg(target_os = "macos")]
#[test]
fn ta01_alt_cambria_has_word_for_macs_pitch() {
    compare(
        "a",
        &word("a"),
        |c| c.group == "B",
        WORD_TOLERANCE,
        false,
        "Word for Mac",
    );
}

/// TA7–TA22: all pairs of size (9, 11, 12, 14, 24) × rule (single, 1.15, 1.5, at least 12, at least 30) × space after (0, 10 pt) × name form × run or style.
#[cfg(target_os = "macos")]
#[test]
fn ta07_alt_cambria_all_pairs_have_word_for_macs_pitch() {
    compare(
        "a",
        &word("a"),
        |c| c.group == "P",
        WORD_TOLERANCE,
        false,
        "Word for Mac",
    );
}

/// TA23–TA27: exactly 18 pt, 1 pt, 72 pt, the document grid (18 pt lines) and kanji in the run (Cambria has none: Word for Mac draws them in another face).
#[cfg(target_os = "macos")]
#[test]
fn ta23_alt_cambria_edges_have_word_for_macs_pitch() {
    compare(
        "a",
        &word("a"),
        |c| c.group == "E",
        WORD_TOLERANCE,
        false,
        "Word for Mac",
    );
}

/// TA28–TA33: kept as today on a Mac (to 0.01 pt): altName Georgia (on the PC), the name Cambria itself (with and without an entry), an altName no PC has,
/// an entry without an altName, and no entry.
#[cfg(target_os = "macos")]
#[test]
fn ta28_other_names_keep_todays_pitch_on_a_mac() {
    compare(
        "a",
        &golden("a"),
        |c| c.group == "K",
        0.01,
        true,
        "today's ibisOffice on macOS",
    );
}

// ---- D (item 3) ----

/// TD1–TD6: each of Liberation Serif, Liberation Sans, Liberation Mono, Tinos, Arimo and Caladea at 12 pt, with an altName the Mac has: Word for Mac's pitch
/// and the altName's widths.
#[cfg(target_os = "macos")]
#[test]
fn td01_alt_before_the_same_width_stand_in() {
    compare(
        "d",
        &word("d"),
        |c| c.group == "B",
        WORD_TOLERANCE,
        true,
        "Word for Mac",
    );
}

/// TD7–TD24: all pairs of name × size (9, 11, 20) × rule × run or style.
#[cfg(target_os = "macos")]
#[test]
fn td07_alt_before_the_same_width_stand_in_all_pairs() {
    compare(
        "d",
        &word("d"),
        |c| c.group == "P",
        WORD_TOLERANCE,
        true,
        "Word for Mac",
    );
}

/// TD25–TD27: 11 pt 1.15 lines with 10 pt after, exactly 18 pt, kanji under a Latin name whose altName is a Japanese face.
#[cfg(target_os = "macos")]
#[test]
fn td25_alt_before_the_same_width_stand_in_edges() {
    compare(
        "d",
        &word("d"),
        |c| c.group == "E",
        WORD_TOLERANCE,
        true,
        "Word for Mac",
    );
}

/// TD28–TD31: kept as today (to 0.01 pt and the width): an altName no PC has (the stand-in stays), no entry, a name the PC has (Arial, altName Georgia), and
/// Times New Roman.
#[cfg(target_os = "macos")]
#[test]
fn td28_other_names_keep_today_on_a_mac() {
    compare(
        "d",
        &golden("d"),
        |c| c.group == "K",
        0.01,
        true,
        "today's ibisOffice on macOS",
    );
}

// ---- Yu (item 6) ----

/// TY1–TY10: 游明朝, 游ゴシック, Yu Gothic, Yu Mincho and 游ゴシック Light at 12 pt single lines (17.19 pt), and 游明朝 at 9–36 pt.
#[cfg(target_os = "macos")]
#[test]
fn ty01_yu_faces_have_word_for_macs_pitch() {
    compare(
        "yu",
        &word("yu"),
        |c| c.group == "B",
        WORD_TOLERANCE,
        true,
        "Word for Mac",
    );
}

/// TY11–TY40: all pairs of face × size (9, 10.5, 12, 14, 20, 36) × rule (single, 1.15, 1.5, at least 12, at least 30) × text (kanji-kana, Latin in the face,
/// Times New Roman Latin with the face for eastAsia).
#[cfg(target_os = "macos")]
#[test]
fn ty11_yu_faces_all_pairs_have_word_for_macs_pitch() {
    compare(
        "yu",
        &word("yu"),
        |c| c.group == "P",
        WORD_TOLERANCE,
        false,
        "Word for Mac",
    );
}

/// TY41–TY46: the document grid, 1.15 lines with 10 pt after, exactly 18 pt, 1 pt, 48 pt, and 游明朝 for eastAsia only under Latin text.
#[cfg(target_os = "macos")]
#[test]
fn ty41_yu_faces_edges_have_word_for_macs_pitch() {
    compare(
        "yu",
        &word("yu"),
        |c| c.group == "E",
        WORD_TOLERANCE,
        false,
        "Word for Mac",
    );
}

/// TY47–TY51: kept as today on a Mac: ＭＳ 明朝, ＭＳ ゴシック, メイリオ (hhea and usWin agree), Hiragino Mincho ProN W3 (measured in K0192), Times New Roman.
#[cfg(target_os = "macos")]
#[test]
fn ty47_other_faces_keep_today_on_a_mac() {
    compare(
        "yu",
        &golden("yu"),
        |c| c.group == "K",
        0.01,
        true,
        "today's ibisOffice on macOS",
    );
}

// ---- off a Mac ----

/// TZ1: off a Mac every case of the three keeps today's pitch and width (Windows' Word uses usWin for 游明朝, and Windows has Cambria; Linux draws as today).
#[cfg(not(target_os = "macos"))]
#[test]
fn tz01_every_case_keeps_today_off_a_mac() {
    for set in SETS {
        compare(
            set,
            &golden(set),
            |_| true,
            0.01,
            true,
            &format!("today's ibisOffice on {}", std::env::consts::OS),
        );
    }
}

/// K0503: a line of Times New Roman and 游明朝 (36 pt) is as wide as Word's (132.22 pt): the space between a Latin letter and a Japanese character is by the average width of Times
/// New Roman, which the table of Office's typefaces has where the PC has only Liberation Serif (it was 134.88 pt by that one's).
#[test]
fn k0503_the_space_after_a_latin_letter_is_words_with_a_stand_in_too() {
    let ours = exported("yu");
    let wrong: Vec<String> = (["C016", "C031"].iter()).filter(|label| (ours[**label].width - 132.22).abs() > 0.05).map(|label| format!("{label}: {} pt", ours[*label].width)).collect();
    assert!(wrong.is_empty(), "Word: 132.22 pt, here: {wrong:?}");
}

/// A guard on the fixtures (not on ibisOffice): every group the tests pick has cases, each name ibisOffice lacks has one altName across the three, and the
/// factors the designs list are all there.
#[test]
fn the_case_lists_cover_the_designs() {
    let mut alts: BTreeMap<String, String> = BTreeMap::new();
    for set in SETS {
        let all = cases(set);
        for group in ["B", "P", "E", "K"] {
            assert!(
                all.iter().any(|c| c.group == group),
                "{set} has no case in {group}"
            );
        }
        for c in all.iter().filter(|c| c.alt != "-") {
            let was = alts.entry(c.font.clone()).or_insert_with(|| c.alt.clone());
            assert_eq!(
                was, &c.alt,
                "{} has two altNames (Word for Mac would draw both with the first)",
                c.font
            );
        }
        assert!(
            all.iter().filter(|c| asserted(c)).count() >= 20,
            "{set} has too few asserted cases"
        );
    }
    let a = cases("a");
    assert!(a.iter().filter(|c| asserted(c)).all(|c| c.alt == "Cambria"));
    assert!(
        a.iter().any(|c| c.font.contains("sans-serif"))
            && a.iter().any(|c| c.place == "style")
            && a.iter().any(|c| c.grid == "grid")
    );
    let d = cases("d");
    for name in [
        "Liberation Serif",
        "Liberation Sans",
        "Liberation Mono",
        "Tinos",
        "Arimo",
        "Caladea",
    ] {
        assert!(
            d.iter().any(|c| c.group == "B" && c.font == name),
            "D has no 12 pt case of {name}"
        );
    }
    let yu = cases("yu");
    for face in [
        "游明朝",
        "游ゴシック",
        "Yu Gothic",
        "Yu Mincho",
        "游ゴシック Light",
    ] {
        assert!(
            yu.iter()
                .any(|c| c.group == "B" && c.font == face && c.size == "12" && c.rule == "auto240"),
            "Yu has no 12 pt case of {face}"
        );
    }
    for text in ["native", "latin", "mixed"] {
        assert!(
            yu.iter().any(|c| c.group == "P" && c.text == text),
            "Yu has no pair of {text}"
        );
    }
}

/// Measures a PDF (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_SET=<a|d|yu> IBIS_400_MEASURE_OUT=<tsv>"]
fn measure_a_pdf() {
    let pdf = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let set = std::env::var("IBIS_400_MEASURE_SET").expect("IBIS_400_MEASURE_SET");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let all = cases(&set);
    let measures = measure(std::fs::read(pdf).expect("the PDF"), &all);
    let missing: Vec<&String> = all
        .iter()
        .filter(|c| !measures.contains_key(&c.label))
        .map(|c| &c.label)
        .collect();
    assert!(missing.is_empty(), "every case measured: {missing:?}");
    write_measures(Path::new(&out), &measures);
}

/// Writes this OS's goldens from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    for set in SETS {
        let measures = exported(set);
        let missing: Vec<String> = cases(set)
            .iter()
            .filter(|c| !measures.contains_key(&c.label))
            .map(|c| c.label.clone())
            .collect();
        assert!(
            missing.is_empty(),
            "{set}: every case measured: {missing:?}"
        );
        write_measures(
            &fixture_dir(set).join(format!("golden.{}.tsv", std::env::consts::OS)),
            &measures,
        );
    }
}
