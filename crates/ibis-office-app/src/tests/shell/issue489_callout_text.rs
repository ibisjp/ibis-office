// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #489: the text of a callout sits where PowerPoint puts it, in the PDF, on the screen and while it is edited, in every
//! screen that has callouts (`tasks/doc/test-design/issue-489.md`). The files are `test/fixtures/issue489/`
//! (`scripts/corpus/issue489_fixtures.py`), the right answers `test/fixtures/issue489/golden.windows.tsv` (Microsoft 365 for Windows,
//! measured 2026-12-22: the box of each callout's word on the PDF page by Poppler's pdftotext, points from the top left).
//!
//! - `all()`: what already matches and must stay so (guards).
//! - `ignored()`: #489: 実装待ち.

use std::path::{Path, PathBuf};

use crate::shell::scenario::Scenario;
use ibis_doc_model::{Geometry, ShapeKind};

const DIR: &str = "test/fixtures/issue489";
/// How far (points) the centre of a word may be from Office's: the PDF text boxes of the same font agree to 0.3pt today (golden.windows.tsv).
const TOLERANCE_PT: f32 = 1.0;
const WINDOW: (f32, f32) = (1400.0, 1000.0);

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue489_t01_pptx_callout_text_in_the_pdf_where_powerpoint_puts_it", t01_pptx_pdf as fn()),
        ("shell::issue489_t02_docx_xlsx_callout_text_in_the_pdf", t02_docx_xlsx_pdf),
        ("shell::issue489_t03_callouts_are_read_as_their_preset_not_a_polygon", t03_preset_kept),
        ("shell::issue489_t04_saved_callouts_keep_prst_geom_and_adjustments", t04_round_trip),
    ]
}

// #489: 実装待ち（tasks/doc/test-design/issue-489.md）。実装したら all() へ移す。
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue489_t05_pptx_caret_starts_where_the_word_is_drawn", t05_caret_on_screen as fn()),
        ("shell::issue489_t06_pptx_screen_text_where_powerpoint_draws_it", t06_screen_ink),
    ]
}

struct Golden {
    file: String,
    slide: usize,
    word: String,
    what: String,
    x: f32,
    y: f32,
    x0: f32,
}

fn golden() -> Vec<Golden> {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(DIR).join("golden.windows.tsv")).expect("golden.windows.tsv");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("file\t"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Golden { file: f[0].into(), slide: f[1].parse().unwrap(), word: f[2].into(), what: f[3].into(), x: f[4].parse().unwrap(), y: f[5].parse().unwrap(), x0: f[6].parse().unwrap() }
        })
        .collect()
}

fn fixture(file: &str) -> Vec<u8> {
    std::fs::read(crate::shell::scenario::repo_root().join(DIR).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// `file` exported as `--export pdf` does it, into a folder of the test's own.
fn export(file: &str) -> PathBuf {
    let name = Path::new(file).file_name().unwrap().to_string_lossy().into_owned();
    let bytes = fixture(file);
    let parsed = crate::parse_args_from(["--export".to_string(), "pdf".to_string(), name.clone()]).expect("the arguments");
    let stem = Path::new(&name).file_stem().unwrap().to_string_lossy().into_owned();
    let out = crate::test_support::private_dir(&format!("issue489_{stem}"));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out.clone(), stem.clone(), Some(name.clone()), &bytes).expect("export_options");
    crate::export::export(ibis_formats::read(&bytes).expect("read"), &options).expect("export");
    out.join(format!("{stem}.pdf"))
}

/// The centre (points from the page's top left) of each word of page `page` (1-based) of the PDF.
fn word_centres(pdf: &Path, page: usize) -> Vec<(String, f32, f32)> {
    let out = crate::test_support::pdftotext().args(["-bbox", "-f", &page.to_string(), "-l", &page.to_string()]).arg(pdf).arg("-").output().expect("pdftotext（poppler）が要る");
    let html = String::from_utf8_lossy(&out.stdout).into_owned();
    let attr = |tag: &str, name: &str| -> f32 {
        let at = tag.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
        tag[at..].split('"').next().unwrap().parse().unwrap()
    };
    html.split("<word ").skip(1).map(|w| {
        let (tag, rest) = w.split_once('>').unwrap();
        let text = rest.split("</word>").next().unwrap().to_string();
        (text, (attr(tag, "xMin") + attr(tag, "xMax")) / 2.0, (attr(tag, "yMin") + attr(tag, "yMax")) / 2.0)
    }).collect()
}

fn against_golden(prefix: &str) -> Vec<String> {
    let rows: Vec<Golden> = golden().into_iter().filter(|g| g.file.starts_with(prefix)).collect();
    let mut wrong = Vec::new();
    let mut files: Vec<&str> = rows.iter().map(|g| g.file.as_str()).collect();
    files.dedup();
    for file in files {
        let pdf = export(file);
        for g in rows.iter().filter(|g| g.file == file) {
            match word_centres(&pdf, g.slide).into_iter().find(|w| w.0 == g.word) {
                None => wrong.push(format!("{file} {} {}: 語 {} が無い", g.slide, g.what, g.word)),
                Some((_, x, y)) if (x - g.x).abs() > TOLERANCE_PT || (y - g.y).abs() > TOLERANCE_PT => {
                    wrong.push(format!("{file} {} {}: ({x:.1}, {y:.1})、Office ({:.1}, {:.1})", g.slide, g.what, g.x, g.y))
                }
                _ => {}
            }
        }
    }
    wrong
}

/// T01 (R1・R2・R3): the 23 presets, 16 tails, 9 anchors × alignments and 9 states of the presentation screen.
fn t01_pptx_pdf() {
    let wrong = against_golden("pptx/");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (R5): the same callouts in a document (Word) and on a sheet (Excel, anchored absolutely: the columns are not the subject).
fn t02_docx_xlsx_pdf() {
    let mut wrong = against_golden("docx/");
    wrong.extend(against_golden("xlsx/"));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T03 (R4): every callout is read as its preset (not a freeform): the 23 presets of c01 keep their names, the wedges and clouds of c02 their adjustments.
fn t03_preset_kept() {
    let mut wrong = Vec::new();
    for file in ["pptx/c01_presets_default.pptx", "pptx/c02_tails.pptx"] {
        let p = ibis_formats::read(&fixture(file)).expect("read");
        for (i, slide) in p.slides.iter().enumerate() {
            let shape = slide.shapes.iter().find(|s| matches!(&s.kind, ShapeKind::Auto(_))).expect("a callout");
            let ShapeKind::Auto(a) = &shape.kind else { unreachable!() };
            match &a.geometry {
                Geometry::Formula(f) if f.preset.as_deref().is_some_and(|p| p.to_ascii_lowercase().contains("callout")) => {}
                other => wrong.push(format!("{file} slide {}: {:?}", i + 1, std::mem::discriminant(other))),
            }
        }
    }
    assert!(wrong.is_empty(), "吹き出しが図形の種類として読まれない：{wrong:#?}");
}

/// T04 (R4): saved by ibisOffice, the callouts are still `<a:prstGeom prst="…Callout">` with their `adj` (PowerPoint can still move the tail).
fn t04_round_trip() {
    let mut s = Scenario::open(&crate::shell::scenario::repo_root().join(DIR).join("pptx/c02_tails.pptx").to_string_lossy());
    let bytes = s.with(|e, _| e.current_bytes()).expect("saved");
    let zip = ibis_ooxml::zip::Archive::new(bytes.into()).expect("zip");
    let mut wrong = Vec::new();
    for n in 1..=16 {
        let name = format!("ppt/slides/slide{n}.xml");
        let entry = zip.entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name}"));
        let xml = String::from_utf8(zip.read(entry).unwrap()).unwrap();
        if !xml.contains("Callout\"") || xml.contains("<a:custGeom") || !xml.contains("name=\"adj1\"") {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "保存で吹き出しが多角形・調整なしになる：{wrong:?}");
}

/// Opens `file` in a window of 1400 x 1000 and shows slide `slide` (0-based); the shape's text is not being edited.
fn show(s: &mut Scenario, slide: usize) {
    s.update(|e, w, cx| {
        let id = e.presentation().slides[slide].id;
        e.select_slide(id, w, cx);
    });
    s.settle();
}

/// Slide points of a window point.
/// Slide points to window pixels.
fn from_slide_pt(s: &mut Scenario, x: f32, y: f32) -> (f32, f32) {
    s.with(|e, _| {
        let layout = e.slide_layout().expect("the slide is laid out");
        let per_pt = f32::from(layout.to_px(12_700));
        (f32::from(layout.origin.x) + x * per_pt, f32::from(layout.origin.y) + y * per_pt)
    })
}

fn to_slide_pt(s: &mut Scenario, x: f32, y: f32) -> (f32, f32) {
    s.with(|e, _| {
        let layout = e.slide_layout().expect("the slide is laid out");
        let per_pt = f32::from(layout.to_px(12_700));
        ((x - f32::from(layout.origin.x)) / per_pt, (y - f32::from(layout.origin.y)) / per_pt)
    })
}

/// T05 (R6): editing the text of a callout (a double click on it, the caret then put at the start of its text) puts the caret at the left
/// of the word as PowerPoint draws it (the text does not move when it is clicked into): the wedges and clouds with their tails in four places, the 9 anchors.
fn t05_caret_on_screen() {
    let rows = golden();
    let mut wrong = Vec::new();
    for file in ["pptx/c02_tails.pptx", "pptx/c03_anchor_align.pptx"] {
        let mut s = Scenario::open(&crate::shell::scenario::repo_root().join(DIR).join(file).to_string_lossy());
        s.size(WINDOW.0, WINDOW.1);
        for g in rows.iter().filter(|g| g.file == file) {
            show(&mut s, g.slide - 1);
            let id = s.with(|e, _| e.slide().shapes[0].id);
            s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
            s.settle();
            s.key("ctrl-home");
            let caret = s.with(|e, _| e.caret_bounds()).expect("the caret");
            let (x, y) = to_slide_pt(&mut s, f32::from(caret.origin.x), f32::from(caret.origin.y + caret.size.height / 2.0));
            if (x - g.x0).abs() > 1.5 || (y - g.y).abs() > 3.0 {
                wrong.push(format!("{file} {} {}: caret ({x:.1}, {y:.1}), PowerPoint's word starts at ({:.1}, {:.1})", g.slide, g.what, g.x0, g.y));
            }
            s.key("escape");
            s.key("escape");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The box (slide points) of the black ink (the text: the callouts are filled light blue and outlined dark blue) of a screenshot of the slide: left
/// and right of the whole word, top and bottom of its first letter.
fn text_ink(s: &mut Scenario, label: &str) -> Option<(f32, f32, f32, f32)> {
    let shot = s.screenshot(label);
    let image = image::open(shot).unwrap().to_rgba8();
    // The window is 1400 wide (`s.size`); the screenshot is that times the screen's scale.
    let scale = image.width() as f32 / WINDOW.0;
    // Only the slide (720 x 540 pt, the decks' sldSz): the menus, the toolbar and the status bar have dark text too.
    let (sx0, sy0) = from_slide_pt(s, 0.0, 0.0);
    let (sx1, sy1) = from_slide_pt(s, 720.0, 540.0);
    let inside = |x: u32, y: u32| {
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        x > sx0 + 2.0 && x < sx1 - 2.0 && y > sy0 + 2.0 && y < sy1 - 2.0
    };
    // Text: dark and grey (the outline 2F5597 is blue: b much more than r).
    let ink = |x: u32, y: u32, p: &image::Rgba<u8>| {
        let [r, g, b, _] = p.0;
        inside(x, y) && r < 90 && g < 90 && b < 90 && (b as i32 - r as i32) < 30
    };
    let (mut x0, mut x1) = (u32::MAX, 0);
    for (x, y, p) in image.enumerate_pixels() {
        if ink(x, y, p) {
            (x0, x1) = (x0.min(x), x1.max(x));
        }
    }
    // Up and down from the first letter only (the words are "W" and 3 letters of a-j): the "g" and "j" of some words hang below the
    // line and would move the box down, where the PDF's word box does not move. "W" is the first quarter of the word.
    let first = x0.saturating_add((x1.saturating_sub(x0)) / 4);
    let (mut y0, mut y1) = (u32::MAX, 0);
    for (x, y, p) in image.enumerate_pixels() {
        if x <= first && ink(x, y, p) {
            (y0, y1) = (y0.min(y), y1.max(y));
        }
    }
    (x1 > 0 && y1 > 0).then(|| {
        let (ax, ay) = to_slide_pt(s, x0 as f32 / scale, y0 as f32 / scale);
        let (bx, by) = to_slide_pt(s, x1 as f32 / scale, y1 as f32 / scale);
        (ax, ay, bx, by)
    })
}

/// T06 (R6): on the screen (not edited), the word of each callout is drawn where PowerPoint draws it: the centre of the black ink
/// within 1.5pt of the PDF's word centre (the 23 presets and the 16 tails).
fn t06_screen_ink() {
    let rows = golden();
    let mut wrong = Vec::new();
    for file in ["pptx/c01_presets_default.pptx", "pptx/c02_tails.pptx"] {
        let mut s = Scenario::open(&crate::shell::scenario::repo_root().join(DIR).join(file).to_string_lossy());
        s.size(WINDOW.0, WINDOW.1);
        for g in rows.iter().filter(|g| g.file == file) {
            show(&mut s, g.slide - 1);
            match text_ink(&mut s, &format!("issue489-{}-{}", Path::new(file).file_stem().unwrap().to_string_lossy(), g.slide)) {
                Some((x0, y0, x1, y1)) => {
                    let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                    if (x - g.x).abs() > 1.5 || (y - g.y).abs() > 1.5 {
                        wrong.push(format!("{file} {} {}: screen ({x:.1}, {y:.1}), PowerPoint ({:.1}, {:.1})", g.slide, g.what, g.x, g.y));
                    }
                }
                None => wrong.push(format!("{file} {} {}: no text on the screen", g.slide, g.what)),
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
