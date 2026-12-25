// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane's item 5 (requirement from Word for Mac's behaviour; design `tasks/doc/test-design/issue-400-E.md`): in a typeface the PC lacks
//! (Calibri, Calibri Light, Cambria, Consolas, Candara on a Mac), the underline's and the strikethrough's thickness and place against the baseline are Word for Mac's
//! (11 pt Calibri: an underline 0.72 pt thick about 1.16 pt under the baseline), regular and bold; typefaces the Mac has, and every typeface off a Mac, keep today's.
//!
//! The document is `test/fixtures/issue400-e/e.docx` (`scripts/gen-issue400-a-d-yu-fixtures.py`; one case a page, six lines each, the case list in `cases.tsv`).
//! The second, `issue400-e2/e2.docx` (the same script; 520 cases), finds Word for Mac's rule of the double and thick underline and the double strikethrough:
//! Calibri, Cambria and Consolas (the Mac lacks them) and Arial (it has), regular and bold, every kind of line, 8 to 72 pt.
//! Word for Mac's measures (`word.tsv`) are this file's measure of Word for Mac's PDF of it (the steps: `tasks/doc/requests/issue-400-E-word.md`); today's
//! (`golden.<os>.tsv`) are its measure of ibisOffice's PDF before the change.
//! To measure a PDF: `IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test issue400_mac_e_underline -- --ignored
//! measure_a_pdf`. To write this OS's golden from today's build: `IBIS_400_WRITE_GOLDEN=1` with `--ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ibis_pdf::scene::{DisplayCmd, PathCmd, PdfRect};
use ibis_pdf::{PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A document: "e" (`issue400-e/e.docx`) or "e2" (`issue400-e2/e2.docx`).
type Part = &'static str;

fn fixture_dir(part: Part) -> PathBuf {
    root().join(format!("test/fixtures/issue400-{part}"))
}

/// One row of `cases.tsv` (the columns of the 1/3/6 fixtures, and the decoration).
#[derive(Clone, Debug)]
struct Case {
    label: String,
    group: String,
    font: String,
    size: String,
    deco: String,
}

fn cases(part: Part) -> Vec<Case> {
    let tsv = std::fs::read_to_string(fixture_dir(part).join("cases.tsv")).expect("the case list");
    tsv.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Case {
                label: f[0].into(),
                group: f[1].into(),
                font: f[2].into(),
                size: f[5].into(),
                deco: f[11].into(),
            }
        })
        .collect()
}

/// A case's lines: each line (under the baseline: an underline, over it: a strikethrough) as its centre's distance from the baseline (positive under it) and its
/// thickness, from the top down: the medians over lines 2 to 6 (line 1 is left out, as in the line pitch tests: the first line under the margin).
type Strokes = Vec<(f32, f32)>;

fn read_measures(path: &Path) -> Option<BTreeMap<String, Strokes>> {
    let tsv = std::fs::read_to_string(path).ok()?;
    Some(
        tsv.lines()
            .skip(1)
            .map(|l| {
                let (k, v) = l.split_once('\t').expect("label and strokes");
                let strokes = v
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        let (o, t) = s.split_once('/').expect("offset/thickness");
                        (
                            o.parse().expect("an offset"),
                            t.parse().expect("a thickness"),
                        )
                    })
                    .collect();
                (k.to_string(), strokes)
            })
            .collect(),
    )
}

fn write_measures(path: &Path, measures: &BTreeMap<String, Strokes>) {
    let mut out = String::from("label\tstrokes (offset under the baseline/thickness; ...)\n");
    for (k, v) in measures {
        let s: Vec<String> = v.iter().map(|(o, t)| format!("{o:.3}/{t:.3}")).collect();
        out += &format!("{k}\t{}\n", s.join(";"));
    }
    std::fs::write(path, out).expect("the TSV is written");
}

/// A line drawn as a thin horizontal shape: a filled rectangle (a `DrawRect`, or a path of four sides: the glyphs are paths of many more) wider than twice its height
/// and thinner than 0.3 em, or a stroked horizontal segment (its thickness the stroke's width). Returns (left, right, centre y, thickness) in the page's y.
fn strokes_of(cmd: &DisplayCmd, size: f32) -> Vec<(f32, f32, f32, f32)> {
    let flat = |r: &PdfRect| {
        let (h, w) = ((r.y1 - r.y0).abs(), (r.x1 - r.x0).abs());
        (w > 2.0 * h && h < 0.3 * size + 0.05)
            .then(|| (r.x0.min(r.x1), r.x0.max(r.x1), (r.y0 + r.y1) / 2.0, h))
    };
    match cmd {
        DisplayCmd::DrawRect {
            rect,
            fill_rgba: Some(_),
        } => flat(rect).into_iter().collect(),
        DisplayCmd::DrawPath {
            bounds,
            commands,
            fill_rgba: Some(_),
            stroke_rgba: None,
            ..
        } if commands.len() <= 6 => flat(bounds).into_iter().collect(),
        DisplayCmd::DrawPath {
            commands,
            fill_rgba: None,
            stroke_rgba: Some(_),
            stroke_width,
            ..
        } if commands.len() <= 6 => {
            let mut out = Vec::new();
            let mut at = None;
            for c in commands {
                match *c {
                    PathCmd::MoveTo(x, y) => at = Some((x, y)),
                    PathCmd::LineTo(x, y) => {
                        if let Some((x0, y0)) = at
                            && (y - y0).abs() < 0.01
                            && (x - x0).abs() > 2.0 * stroke_width
                        {
                            out.push((x0.min(x), x0.max(x), y, *stroke_width));
                        }
                        at = Some((x, y));
                    }
                    _ => at = None,
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Measures each page: the case's six lines are found by their label's characters ("CnnnWk"). A line's baseline is the lowest baseline of its characters; its strokes are the thin shapes under the line's text between 0.6 em
/// over and 0.5 em under the baseline, as (distance under the baseline, thickness), from the top down; equal ones (the words of `u=words`) count once.
fn measure(pdf: Vec<u8>, cases: &[Case]) -> BTreeMap<String, Strokes> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container)
        .expect("its pages")
        .len();
    let by_label: BTreeMap<&str, &Case> = cases.iter().map(|c| (c.label.as_str(), c)).collect();
    let mut out = BTreeMap::new();
    for i in 0..count {
        let scene = interpret::interpret_page_scene(&mut container, i).expect("the page");
        let chars = &scene.text_index.chars;
        // The labels: (k, "Cnnn", the line's box from the label to the line's last character, the box of its "W").
        let mut labels: Vec<(u32, String, PdfRect, PdfRect)> = Vec::new();
        for n in 0..chars.len().saturating_sub(5) {
            let head: String = chars[n..n + 6].iter().map(|c| c.ch).collect();
            if !head.is_ascii()
                || !head.starts_with('C')
                || head.as_bytes()[4] != b'W'
                || !by_label.contains_key(&head[..4])
            {
                continue;
            }
            let Ok(k) = head[5..].parse::<u32>() else {
                continue;
            };
            let base = chars[n].rect_pt;
            let line = chars[n..]
                .iter()
                .take_while(|c| (c.rect_pt.y0 - base.y0).abs() < 0.5)
                .fold(base, |a, b| PdfRect {
                    x0: a.x0.min(b.rect_pt.x0),
                    y0: a.y0.min(b.rect_pt.y0),
                    x1: a.x1.max(b.rect_pt.x1),
                    y1: a.y1.max(b.rect_pt.y1),
                });
            labels.push((k, head[..4].to_string(), line, chars[n + 4].rect_pt));
        }
        let Some(label) = labels.first().map(|l| l.1.clone()) else {
            continue;
        };
        let size: f32 = by_label[label.as_str()].size.parse().expect("a size");
        let down = match (
            labels.iter().find(|l| l.0 == 1),
            labels.iter().find(|l| l.0 == 2),
        ) {
            (Some(a), Some(b)) => b.2.y0 > a.2.y0,
            _ => continue,
        };
        let shapes: Vec<(f32, f32, f32, f32)> = scene
            .display_list
            .iter()
            .flat_map(|c| strokes_of(c, size))
            .collect();
        let mut per_line: Vec<Strokes> = Vec::new();
        for (_, _, line, w) in labels.iter().filter(|l| l.0 >= 2) {
            // The baseline: the lowest baseline of the line's characters (a character's box ends at its baseline). Not the W glyph's foot: a W's
            // points reach under the baseline (Cambria's by 0.545 pt at 36 pt) and its outline can be wider than its box. Not the W's own box either:
            // in a made-up bold Word for Mac draws the glyphs about half their stroke above the baseline, where the line break's space stays.
            let on_line = chars.iter().filter(|c| (c.rect_pt.y1 - w.y1).abs() < 0.5).map(|c| c.rect_pt.y1);
            let base = if down { on_line.fold(w.y1, f32::max) } else { on_line.fold(w.y1, f32::min) };
            let mut s: Strokes = shapes
                .iter()
                .filter(|s| s.0 < line.x1 && s.1 > line.x0)
                .map(|s| (if down { s.2 - base } else { base - s.2 }, s.3))
                .filter(|(o, _)| *o > -0.6 * size && *o < 0.5 * size)
                .collect();
            s.sort_by(|a, b| a.0.total_cmp(&b.0));
            s.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01);
            per_line.push(s);
        }
        // Each stroke: the median over the lines that have the same count as the most lines.
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for s in &per_line {
            *counts.entry(s.len()).or_default() += 1;
        }
        let Some((&n, &lines)) = counts.iter().max_by_key(|(_, c)| **c) else {
            continue;
        };
        if lines < 3 {
            continue;
        }
        let same: Vec<&Strokes> = per_line.iter().filter(|s| s.len() == n).collect();
        let median = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        };
        let strokes = (0..n)
            .map(|j| {
                (
                    median(same.iter().map(|s| s[j].0).collect()),
                    median(same.iter().map(|s| s[j].1).collect()),
                )
            })
            .collect();
        out.insert(label, strokes);
    }
    out
}

fn exported(part: Part) -> BTreeMap<String, Strokes> {
    static E: OnceLock<BTreeMap<String, Strokes>> = OnceLock::new();
    static E2: OnceLock<BTreeMap<String, Strokes>> = OnceLock::new();
    let once = if part == "e" { &E } else { &E2 };
    once.get_or_init(|| {
        let dir = root().join("target/issue400-mac-e-underline").join(part);
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(fixture_dir(part).join(format!("{part}.docx")))
            .output()
            .expect("the app runs");
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
        measure(
            std::fs::read(dir.join(format!("{part}.pdf"))).expect("a PDF was written"),
            &cases(part),
        )
    })
    .clone()
}

fn describe(c: &Case) -> String {
    format!("{} {} {} {}pt {}", c.label, c.group, c.font, c.size, c.deco)
}

/// Compares the picked cases with `want`: the same number of strokes, each stroke's place and thickness within `tolerance` points.
fn compare(
    part: Part,
    want: &BTreeMap<String, Strokes>,
    pick: impl Fn(&Case) -> bool,
    tolerance: f32,
    whose: &str,
) {
    let got = exported(part);
    let mut wrong = Vec::new();
    let mut n = 0;
    for c in cases(part).iter().filter(|c| pick(c)) {
        n += 1;
        match (got.get(&c.label), want.get(&c.label)) {
            (Some(g), Some(w))
                if g.len() == w.len()
                    && g.iter().zip(w).all(|(a, b)| {
                        (a.0 - b.0).abs() <= tolerance && (a.1 - b.1).abs() <= tolerance
                    }) => {}
            (g, w) => wrong.push(format!("{}: ibisOffice {g:?}, {whose} {w:?}", describe(c))),
        }
    }
    assert!(n > 0, "no case picked");
    assert!(
        wrong.is_empty(),
        "{} of {n} cases unlike {whose}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Word for Mac's measures. Its PDF puts what it draws on a grid of 1/300 inch (0.24 pt): a place or a thickness is off by up to 0.12 pt; the cases allow that
/// and the 0.1 pt of the Windows decision (2026-12-20 01:51).
#[cfg(target_os = "macos")]
fn word(part: Part) -> BTreeMap<String, Strokes> {
    read_measures(&fixture_dir(part).join("word.tsv"))
        .unwrap_or_else(|| panic!("issue400-{part}/word.tsv: Word for Mac not measured yet"))
}

#[cfg(target_os = "macos")]
const WORD_TOLERANCE: f32 = 0.1 + 0.12;

fn golden(part: Part) -> BTreeMap<String, Strokes> {
    let name = format!("golden.{}.tsv", std::env::consts::OS);
    read_measures(&fixture_dir(part).join(&name))
        .unwrap_or_else(|| panic!("issue400-{part}/{name}: today's measure not written yet"))
}

/// TE1–TE10: each face at 11 pt, a single underline and a bold strikethrough.
#[cfg(target_os = "macos")]
#[test]
fn te01_lacking_faces_have_word_for_macs_lines() {
    compare("e", &word("e"), |c| c.group == "B", WORD_TOLERANCE, "Word for Mac");
}

/// TE11–TE35: all pairs of face × size (8, 11, 20, 36) × kind (single, double, thick underline, strikethrough, double strikethrough) × weight.
#[cfg(target_os = "macos")]
#[test]
fn te11_lacking_faces_all_pairs_have_word_for_macs_lines() {
    compare("e", &word("e"), |c| c.group == "P", WORD_TOLERANCE, "Word for Mac");
}

/// TE36–TE40: underline and strikethrough together, words only, a coloured run, 1 pt and 72 pt.
#[cfg(target_os = "macos")]
#[test]
fn te36_lacking_faces_edges_have_word_for_macs_lines() {
    compare("e", &word("e"), |c| c.group == "E", WORD_TOLERANCE, "Word for Mac");
}

/// TE41–TE45: typefaces the Mac has keep today's lines (to 0.01 pt).
/// C044 (Helvetica 11 pt, double) was 0.644 / 1.332 until 2026-12-22, when Helvetica's line became Word for Mac's (#400 Mac wave next, docx `word_line_of`: AppKit's
/// line, 20 % taller): the lines of text moved and both strokes with them by the rounding of their places (the formula of the strokes is unchanged), 0.078 pt up, to
/// 0.566 / 1.253. Word for Mac draws 0.600 / 1.800 (`word.tsv`): the first stroke is nearer to it, the second farther.
#[cfg(target_os = "macos")]
#[test]
fn te41_faces_the_mac_has_keep_today() {
    compare(
        "e",
        &golden("e"),
        |c| c.group == "K",
        0.01,
        "today's ibisOffice on macOS",
    );
}

/// TE50: E2, the faces the Mac lacks (Calibri, Cambria, Consolas), regular and bold, every kind of line, 8 to 72 pt: Word for Mac's lines.
#[cfg(target_os = "macos")]
#[test]
fn te50_e2_lacking_faces_have_word_for_macs_lines() {
    compare("e2", &word("e2"), |c| c.group == "X", WORD_TOLERANCE, "Word for Mac");
}

/// TE51: E2's Arial, a face the Mac has, keeps today's lines (to 0.01 pt).
#[cfg(target_os = "macos")]
#[test]
fn te51_e2_arial_keeps_today() {
    compare(
        "e2",
        &golden("e2"),
        |c| c.group == "K",
        0.01,
        "today's ibisOffice on macOS",
    );
}

/// TE46: off a Mac every case keeps today's lines (Windows has the faces; Linux draws as today).
#[cfg(not(target_os = "macos"))]
#[test]
#[cfg_attr(windows, ignore = "golden.windows.tsv is of the measure before 2026-12-21 (the baseline from the W glyph's foot): rewrite it on Windows with write_this_os_golden")]
fn te46_every_case_keeps_today_off_a_mac() {
    for part in ["e", "e2"] {
        compare(
            part,
            &golden(part),
            |_| true,
            0.01,
            &format!("today's ibisOffice on {}", std::env::consts::OS),
        );
    }
}

/// A guard on the fixture (not on ibisOffice): the faces, kinds, sizes and both weights are all there.
#[test]
fn the_case_list_covers_the_design() {
    let all = cases("e");
    for group in ["B", "P", "E", "K"] {
        assert!(all.iter().any(|c| c.group == group), "no case in {group}");
    }
    for face in ["Calibri", "Calibri Light", "Cambria", "Consolas", "Candara"] {
        for kind in ["u=single", "u=double", "u=thick", "strike", "dstrike"] {
            assert!(
                all.iter().any(|c| c.group == "P"
                    && c.font == face
                    && c.deco.split('+').any(|d| d == kind)),
                "P has no {kind} of {face}"
            );
        }
        for bold in [true, false] {
            assert!(
                all.iter().any(|c| c.group == "P"
                    && c.font == face
                    && c.deco.split('+').any(|d| d == "b") == bold),
                "P has no {face} bold={bold}"
            );
        }
    }
    for size in ["8", "11", "20", "36"] {
        assert!(
            all.iter().any(|c| c.group == "P" && c.size == size),
            "P has no {size} pt"
        );
    }
}

/// A guard on E2's fixture: every face × weight × kind × size once (4 × 2 × 5 × 13 = 520).
#[test]
fn the_e2_case_list_covers_the_design() {
    let all = cases("e2");
    assert_eq!(all.len(), 520);
    let mut seen = std::collections::BTreeSet::new();
    for c in &all {
        assert_eq!(c.group, if c.font == "Arial" { "K" } else { "X" }, "{}", describe(c));
        assert!(seen.insert((c.font.clone(), c.size.clone(), c.deco.clone())), "twice: {}", describe(c));
    }
    for face in ["Calibri", "Cambria", "Consolas", "Arial"] {
        for size in ["8", "9", "10", "11", "12", "14", "16", "20", "24", "28", "36", "48", "72"] {
            for kind in ["u=single", "u=double", "u=thick", "strike", "dstrike"] {
                for bold in ["", "b+"] {
                    assert!(seen.contains(&(face.to_string(), size.to_string(), format!("{bold}{kind}"))), "{face} {size} {bold}{kind}");
                }
            }
        }
    }
}

/// Measures a PDF (Word for Mac's) into a TSV: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_MEASURE=<pdf> IBIS_400_MEASURE_OUT=<tsv> [IBIS_400_MEASURE_PART=e2]"]
fn measure_a_pdf() {
    let pdf = std::env::var("IBIS_400_MEASURE").expect("IBIS_400_MEASURE");
    let out = std::env::var("IBIS_400_MEASURE_OUT").expect("IBIS_400_MEASURE_OUT");
    let part: Part = if std::env::var("IBIS_400_MEASURE_PART").as_deref() == Ok("e2") { "e2" } else { "e" };
    let all = cases(part);
    let measures = measure(std::fs::read(pdf).expect("the PDF"), &all);
    let missing: Vec<&String> = all
        .iter()
        .filter(|c| !measures.contains_key(&c.label))
        .map(|c| &c.label)
        .collect();
    assert!(missing.is_empty(), "every case measured: {missing:?}");
    write_measures(Path::new(&out), &measures);
}

/// Writes this OS's golden from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    for part in ["e", "e2"] {
        let measures = exported(part);
        let missing: Vec<String> = cases(part)
            .iter()
            .filter(|c| !measures.contains_key(&c.label))
            .map(|c| c.label.clone())
            .collect();
        assert!(missing.is_empty(), "{part}: every case measured: {missing:?}");
        write_measures(
            &fixture_dir(part).join(format!("golden.{}.tsv", std::env::consts::OS)),
            &measures,
        );
    }
}

/// Prints a page's drawing commands (not the glyph outlines): a tool for reading a PDF this file cannot measure, not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_DUMP=<pdf> IBIS_400_DUMP_PAGE=<0-based page>"]
fn dump_a_page() {
    let pdf = std::env::var("IBIS_400_DUMP").expect("IBIS_400_DUMP");
    let page: usize = std::env::var("IBIS_400_DUMP_PAGE")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let mut container =
        PdfContainer::from_bytes(std::fs::read(pdf).expect("the PDF")).expect("the PDF opens");
    let scene = interpret::interpret_page_scene(&mut container, page).expect("the page");
    for c in scene.text_index.chars.iter().take(12) {
        println!("char {:?} {:?}", c.ch, c.rect_pt);
    }
    for c in &scene.display_list {
        match c {
            DisplayCmd::DrawPath {
                bounds,
                commands,
                fill_rgba,
                stroke_rgba,
                stroke_width,
                ..
            } => {
                println!(
                    "path {bounds:?} n={} fill={fill_rgba:?} stroke={stroke_rgba:?} w={stroke_width}",
                    commands.len()
                )
            }
            DisplayCmd::DrawStyledGlyphRun {
                text,
                origin,
                font_size,
                ..
            } => println!("styled {origin:?} {font_size} {text:?}"),
            other => println!("{:.160}", format!("{other:?}")),
        }
    }
}
