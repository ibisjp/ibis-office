// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane (design `tasks/doc/test-design/issue-400-markup.md`): a document with tracked changes and comments, exported to PDF with its
//! markup (`--export pdf --print-markup`, the bench's way), is printed as Word for Mac prints it: the grey markup pane (#F2F2F2) where Word for Mac puts it on the paper, the
//! page's body where Word for Mac puts it beside the pane, the comment boxes where Word for Mac puts them, as many pages of the same papers.
//!
//! The documents are `test/fixtures/issue400-comments/c*.docx` (written by its `make.py`; the text is ours): c01-c05 the bench's papers and margins, c06-c08,
//! c11-c15 the comments' kinds (several, many, long, without an anchor, resolved, a landscape section, more boxes than fit, a range over lines), c17-c22 the paper
//! far narrower, wider, lower and higher than Letter, c23-c30 Letter with the right margin in 0.5 pt steps. Not compared (the TSV keeps their rows as comments and
//! says why): c09 and c10, whose deletions this Mac's Word showed in balloons (a view setting; the bench's Word for Mac shows them in the text), and c16, whose
//! comment Word for Mac does not print (the user's decision follows Word for Windows there). Word for Mac's numbers are
//! `test/fixtures/office-truth/2026-12-21-issue400-markup-mac.tsv`: this file's own reading (`measure_a_folder`) of Word for Mac's PDFs of them (2026-12-21, the
//! steps of `tasks/doc/requests/issue-400-markup-mac-word.md`), so Word's PDF and ibisOffice's are read in one way.
//! The last test reads the bench's documents with comments and Word for Mac's PDFs of them (`test/neurotic_docx_bench`, third-party data never committed): it
//! says so and checks nothing where the bench is not.
//!
//! To measure a folder of PDFs into a TSV: `IBIS_400_MEASURE=<folder> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test
//! issue400_mac_markup -- --ignored measure_a_folder`.
//! macOS only: Word for Mac's rule is the macOS build's (`WordSystem::Mac`); the other systems' builds follow Word for Windows (`docx_issue400_comments_print`).
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::scene::{DisplayCmd, PdfRect};
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What a test reads of one page of a PDF (points, the origin at the paper's top left, y down).
struct Page {
    width: f32,
    height: f32,
    /// The grey (#F2F2F2) rectangles taller than 100 pt: the markup pane.
    panes: Vec<PdfRect>,
    /// The other shapes wider than 50 pt and taller than 5 pt whose left is in the pane: the comment boxes (a fill and its outline counted once).
    boxes: Vec<PdfRect>,
    chars: Vec<CharBox>,
}

fn grey(rgba: Option<[u8; 4]>) -> bool {
    rgba.is_some_and(|c| c[3] > 0 && (240..=244).contains(&c[0]) && (240..=244).contains(&c[1]) && (240..=244).contains(&c[2]))
}

fn read_pdf(pdf: Vec<u8>) -> Vec<Page> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let mut pages = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        let media = scene.info.crop_box;
        let mut shapes = Vec::new();
        let mut panes = Vec::new();
        for cmd in &scene.display_list {
            let (rect, fill, stroke) = match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => (*rect, *fill_rgba, None),
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => (*bounds, *fill_rgba, *stroke_rgba),
                _ => continue,
            };
            let rect = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
            if grey(fill) && rect.height() > 100.0 {
                panes.push(rect);
            } else if fill.is_some() || stroke.is_some() {
                shapes.push(rect);
            }
        }
        let mut boxes: Vec<PdfRect> = Vec::new();
        if let Some(pane) = panes.first() {
            for r in shapes.into_iter().filter(|r| r.x0 >= pane.x0 - 0.5 && r.width() > 50.0 && r.height() > 5.0) {
                if !boxes.iter().any(|k| (k.x0 - r.x0).abs() < 1.0 && (k.y0 - r.y0).abs() < 1.0 && (k.x1 - r.x1).abs() < 1.0 && (k.y1 - r.y1).abs() < 1.0) {
                    boxes.push(r);
                }
            }
        }
        boxes.sort_by(|a, b| a.y0.total_cmp(&b.y0));
        pages.push(Page { width: (media.x1 - media.x0).abs(), height: (media.y1 - media.y0).abs(), panes, boxes, chars: scene.text_index.chars });
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The box round the first `word` of `page` left of `before` (the body, not the pane), as one run of characters.
fn word(page: &Page, word: &str, before: f32) -> Option<PdfRect> {
    let want: Vec<char> = word.chars().collect();
    let chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    (0..chars.len().saturating_sub(want.len() - 1)).find_map(|i| {
        let run = &chars[i..i + want.len()];
        (run.iter().map(|c| c.ch).eq(want.iter().copied()) && run[0].rect_pt.x0 < before).then(|| {
            run.iter().fold(run[0].rect_pt, |r, c| PdfRect { x0: r.x0.min(c.rect_pt.x0), y0: r.y0.min(c.rect_pt.y0), x1: r.x1.max(c.rect_pt.x1), y1: r.y1.max(c.rect_pt.y1) })
        })
    })
}

/// One page as the TSV holds it: the paper, the pane, Alpha, Omega and the comment boxes (empty where there is none).
#[derive(Clone, Debug, Default, PartialEq)]
struct Measure {
    doc: String,
    page: usize,
    paper: [f32; 2],
    pane: Option<[f32; 4]>,
    alpha: Option<[f32; 4]>,
    omega: Option<[f32; 4]>,
    boxes: Vec<[f32; 4]>,
}

fn four(r: PdfRect) -> [f32; 4] {
    [r.x0, r.y0, r.x1, r.y1]
}

fn measure(doc: &str, pages: &[Page]) -> Vec<Measure> {
    pages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let before = p.panes.first().map_or(f32::MAX, |r| r.x0);
            Measure {
                doc: doc.to_string(),
                page: i + 1,
                paper: [p.width, p.height],
                pane: p.panes.first().copied().map(four),
                alpha: word(p, "Alpha", before).map(four),
                omega: word(p, "Omega", before).map(four),
                boxes: p.boxes.iter().copied().map(four).collect(),
            }
        })
        .collect()
}

const HEADER: &str = "doc\tpage\tpaper_w\tpaper_h\tpane\talpha\tomega\tboxes";

fn rect_text(r: &Option<[f32; 4]>) -> String {
    r.map_or(String::new(), |r| r.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(","))
}

fn line(m: &Measure) -> String {
    let boxes = m.boxes.iter().map(|b| rect_text(&Some(*b))).collect::<Vec<_>>().join(";");
    format!("{}\t{}\t{:.2}\t{:.2}\t{}\t{}\t{}\t{}", m.doc, m.page, m.paper[0], m.paper[1], rect_text(&m.pane), rect_text(&m.alpha), rect_text(&m.omega), boxes)
}

fn parse_rect(s: &str) -> Option<[f32; 4]> {
    let v: Vec<f32> = s.split(',').filter(|t| !t.is_empty()).map(|t| t.parse().expect("a number")).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

/// Word for Mac's pages of the fixtures (the comment lines, starting with '#', say where they come from).
fn word_for_mac() -> Vec<Measure> {
    let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-21-issue400-markup-mac.tsv")).expect("Word for Mac's measures");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("doc\t") && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Measure {
                doc: f[0].into(),
                page: f[1].parse().expect("a page"),
                paper: [f[2].parse().expect("a width"), f[3].parse().expect("a height")],
                pane: parse_rect(f[4]),
                alpha: parse_rect(f[5]),
                omega: parse_rect(f[6]),
                boxes: f.get(7).map_or(Vec::new(), |s| s.split(';').filter_map(parse_rect).collect()),
            }
        })
        .collect()
}

/// ibisOffice's PDFs of the documents `names` of `dir` (`--export pdf`, the markup printed unless `markup` is false), read; once a run for each (folder, markup).
fn exported(dir: &Path, names: &[String], markup: bool, tag: &str) -> Vec<(String, Vec<Page>)> {
    let out = root().join("target").join(format!("issue400-mac-markup-{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    let settings = out.join("settings");
    std::fs::create_dir_all(&settings).expect("the output folder");
    names
        .iter()
        .map(|name| {
            let mut run = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
            run.env("IBIS_SETTINGS_DIR", &settings).env("IBIS_NO_SINGLE_INSTANCE", "1").args(["--export", "pdf"]);
            // The CLI's `--export pdf` prints no markup unless asked (the user's answer d-400-export-comments A); the bench's runs ask with `--print-markup`.
            run.arg(if markup { "--print-markup" } else { "--no-print-markup" });
            let done = run.arg("--out-dir").arg(&out).arg(dir.join(format!("{name}.docx"))).output().expect("the app runs");
            assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
            (name.clone(), read_pdf(std::fs::read(out.join(format!("{name}.pdf"))).expect("a PDF was written")))
        })
        .collect()
}

fn fixtures_dir() -> PathBuf {
    root().join("test/fixtures/issue400-comments")
}

/// The fixtures Word for Mac's TSV has, in its order, without repeats.
fn measured_docs(word: &[Measure]) -> Vec<String> {
    let mut docs: Vec<String> = Vec::new();
    for m in word {
        if !docs.contains(&m.doc) {
            docs.push(m.doc.clone());
        }
    }
    docs
}

/// ibisOffice's measures of Word for Mac's fixtures, exported with the markup (once for the tests of this file).
fn ours_with_markup() -> &'static Vec<Measure> {
    static OURS: std::sync::OnceLock<Vec<Measure>> = std::sync::OnceLock::new();
    OURS.get_or_init(|| {
        let docs = measured_docs(&word_for_mac());
        exported(&fixtures_dir(), &docs, true, "fixtures").iter().flat_map(|(name, pages)| measure(name, pages)).collect()
    })
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn rect_near(a: &[f32; 4], b: &[f32; 4], tol: f32) -> bool {
    a.iter().zip(b).all(|(x, y)| near(*x, *y, tol))
}

/// How far the pane may be from Word for Mac's, each side (pt). Word for Mac's scale is k/300 (`tasks/doc/requests/issue-400-markup-mac-word.md` 1): one step of
/// it moves the pane's right edge on Letter by 806 / 300 = 2.7 pt, so 0.5 pt tells the steps apart.
const PANE_TOL: f32 = 0.5;
/// How far a word of the body may be from Word for Mac's (pt): the same typeface at the same scale; one step of the scale moves Omega's top on Letter by 0.9 pt.
const WORD_TOL: f32 = 0.6;
/// How far a comment box may be from Word for Mac's (pt).
const BOX_TOL: f32 = 1.0;

/// Compares, for every page Word for Mac printed, what `check` finds of ibisOffice's page with Word's, and fails with every difference at once.
fn compare(what: &str, check: impl Fn(&Measure, &Measure) -> Option<String>) {
    compare_but(what, &[], check);
}

/// `compare`, but not the documents `but`.
fn compare_but(what: &str, but: &[&str], check: impl Fn(&Measure, &Measure) -> Option<String>) {
    let macs = word_for_mac();
    assert!(macs.len() >= 36, "Word for Mac's TSV has the 36 pages of the 27 fixtures: {}", macs.len());
    let ours = ours_with_markup();
    let wrong: Vec<String> = macs
        .iter()
        .filter(|w| !but.contains(&w.doc.as_str()))
        .filter_map(|w| match ours.iter().find(|o| o.doc == w.doc && o.page == w.page) {
            None => Some(format!("{} page {}: ibisOffice has no such page", w.doc, w.page)),
            Some(o) => check(o, w).map(|why| format!("{} page {}: {why}", w.doc, w.page)),
        })
        .collect();
    assert!(wrong.is_empty(), "{what}: {} of {} pages unlike Word for Mac:\n{}", wrong.len(), macs.len(), wrong.join("\n"));
}

// ---- The tool ----

/// Writes what this file reads of every PDF of the folder `IBIS_400_MEASURE` to the TSV `IBIS_400_MEASURE_OUT` (Word for Mac's PDFs, for the numbers of the tests).
#[test]
#[ignore = "#400: a tool that measures PDFs, not a check"]
fn measure_a_folder() {
    let (Some(dir), Some(out)) = (std::env::var_os("IBIS_400_MEASURE"), std::env::var_os("IBIS_400_MEASURE_OUT")) else {
        eprintln!("IBIS_400_MEASURE and IBIS_400_MEASURE_OUT are not set: nothing to measure");
        return;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).expect("the folder").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "pdf")).collect();
    files.sort();
    let mut text = format!("{HEADER}\n");
    for file in files {
        let doc = file.file_stem().expect("a name").to_string_lossy().to_string();
        for m in measure(&doc, &read_pdf(std::fs::read(&file).expect("the PDF"))) {
            text.push_str(&line(&m));
            text.push('\n');
        }
    }
    std::fs::write(&out, text).expect("the TSV");
}

// ---- The fixtures against Word for Mac ----

/// T01 (R1, R2, R6): as many pages as Word for Mac, of the same papers (27 fixtures, 36 pages; c01's page 2 has no comment and still its pane; c07, c08 and c14 end
/// with Word for Mac's pages of the comments that did not fit, on the Mac's default paper A4, without a pane; c13's second section is landscape).
#[test]
#[ignore = "#400 Mac markup: Word for Mac's pages of the comments that do not fit (the docx lane implements it)"]
fn t01_the_papers_and_pages_are_word_for_macs() {
    let ours = ours_with_markup();
    let macs = word_for_mac();
    let wrong: Vec<String> = measured_docs(&macs)
        .into_iter()
        .filter_map(|doc| {
            let paper = |set: &[Measure]| set.iter().filter(|m| m.doc == doc).map(|m| (m.paper[0].round(), m.paper[1].round())).collect::<Vec<_>>();
            let (o, w) = (paper(ours), paper(&macs));
            (o != w).then(|| format!("{doc}: ibisOffice prints {o:?}, Word for Mac {w:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "the pages: {} documents unlike Word for Mac:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02 (R1, R3, R4, R8): on every page the one grey pane is Word for Mac's rectangle on the paper (within 0.5 pt): its left and right (the page's scale and the
/// right margin), its top and bottom (the page centred from top to bottom). Where Word for Mac has no pane (c11, whose comment is not in the text; the pages of
/// the comments that did not fit), ibisOffice has none either.
#[test]
#[ignore = "#400 Mac markup: the pane is Word for Mac's on every page but the pages of the comments that do not fit (T01), which are not made yet"]
fn t02_the_pane_is_where_word_for_mac_puts_it() {
    compare("the pane", |o, w| match (&o.pane, &w.pane) {
        (None, None) => None,
        (Some(a), Some(b)) if rect_near(a, b, PANE_TOL) => None,
        (a, b) => Some(format!("pane {a:?}, Word {b:?} (within {PANE_TOL} pt)")),
    });
}

/// T03 (R3, R4): the body's words Alpha (the first line) and Omega (lower down) are where Word for Mac draws them on the paper (within 0.6 pt each side): the
/// page's left offset and scale, and its place from top to bottom. Page 2 of c01 has Omega only.
#[test]
#[ignore = "#400 Mac markup: the body is Word for Mac's on every page but the pages of the comments that do not fit (T01), which are not made yet"]
fn t03_the_body_is_where_word_for_mac_puts_it() {
    compare("the body", |o, w| {
        let mut why = Vec::new();
        for (name, a, b) in [("Alpha", &o.alpha, &w.alpha), ("Omega", &o.omega, &w.omega)] {
            match (a, b) {
                (_, None) => {}
                (Some(a), Some(b)) if rect_near(a, b, WORD_TOL) => {}
                (a, b) => why.push(format!("{name} {a:?}, Word {b:?} (within {WORD_TOL} pt)")),
            }
        }
        (!why.is_empty()).then(|| why.join("; "))
    });
}

/// T04 (R5): as many comment boxes on each page as Word for Mac, each where Word for Mac draws it (within 1.0 pt each side).
#[test]
#[ignore = "#400 Mac markup: the pages of the comments that do not fit (T01: c07, c08, c14); the boxes of the other documents are Word for Mac's since 2026-12-22"]
fn t04_the_comment_boxes_are_where_word_for_mac_puts_them() {
    compare("the comment boxes", boxes_unlike);
}

/// The documents whose comments do not all fit on their pages (T01's pages: Word for Mac moves them to later pages by a rule not known yet).
const COMMENTS_NOT_FITTING: [&str; 3] = ["c07-many-comments", "c08-long-comment", "c14-boxes-do-not-fit"];

/// T04 but the documents of `COMMENTS_NOT_FITTING`, which T04 keeps: a box is as high as Word for Mac's and its first line where Word for Mac puts it (the heading's
/// line and 2.3 pt above it, `BALLOON_INSET_TOP` of `flow_layout.rs`), on the 24 other documents' 26 pages.
#[test]
fn t04b_the_comment_boxes_of_the_comments_that_fit_are_where_word_for_mac_puts_them() {
    compare_but("the comment boxes (those that fit)", &COMMENTS_NOT_FITTING, boxes_unlike);
}

fn boxes_unlike(o: &Measure, w: &Measure) -> Option<String> {
    (o.boxes.len() != w.boxes.len() || !o.boxes.iter().zip(&w.boxes).all(|(a, b)| rect_near(a, b, BOX_TOL)))
        .then(|| format!("boxes {:?}, Word {:?} (within {BOX_TOL} pt)", o.boxes, w.boxes))
}

// ---- What is not touched ----

/// T05 (R7): without the markup (`--no-print-markup`, Word's "No Markup"): no pane, no box, the page not made smaller: Alpha at the page's left margin and its
/// size, as many pages of the same papers (c01, c02, c03, c17, c20, c22).
#[test]
fn t05_without_the_markup_there_is_no_pane_and_no_scale() {
    // (fixture, left margin in pt) from make.py.
    let cases = [("c01-letter-1in", 72.0), ("c02-a4-1in", 72.0), ("c03-letter-landscape", 72.0), ("c17-paper-200pt-wide", 36.0), ("c20-paper-1400pt-wide", 72.0), ("c22-paper-1500pt-high", 72.0)];
    let names: Vec<String> = cases.iter().map(|c| c.0.to_string()).collect();
    let macs = word_for_mac();
    for ((name, pages), (_, left)) in exported(&fixtures_dir(), &names, false, "no-markup").iter().zip(cases) {
        let w: Vec<&Measure> = macs.iter().filter(|m| &m.doc == name).collect();
        assert_eq!(pages.len(), w.len(), "{name}: as many pages as with the markup");
        for (i, p) in pages.iter().enumerate() {
            assert!(p.panes.is_empty() && p.boxes.is_empty(), "{name} page {}: no pane, no box without the markup", i + 1);
            assert!(near(p.width, w[i].paper[0], 0.5) && near(p.height, w[i].paper[1], 0.5), "{name} page {}: the paper is the document's", i + 1);
        }
        let a = word(&pages[0], "Alpha", f32::MAX).unwrap_or_else(|| panic!("{name}: Alpha on page 1"));
        assert!(near(a.x0, left, 1.0), "{name}: Alpha at the left margin {left} (the page not made smaller); ibisOffice {}", a.x0);
    }
}

/// T06 (R8): a document with tracked changes and no comment (c10), and one whose comments are not referenced from the text (c11), have no pane and are not
/// made smaller with the markup either (Word for Mac's bench PDFs: `tasks/doc/test-design/issue-400-comments-print.md` R12, R13).
#[test]
fn t06_no_comment_in_the_text_no_pane() {
    let names = vec!["c10-changes-only".to_string(), "c11-comment-without-anchor".to_string()];
    for (name, pages) in exported(&fixtures_dir(), &names, true, "no-comment") {
        for (i, p) in pages.iter().enumerate() {
            assert!(p.panes.is_empty() && p.boxes.is_empty(), "{name} page {}: no pane and no box", i + 1);
        }
        let first = pages[0].chars.iter().filter(|c| !c.ch.is_whitespace()).map(|c| c.rect_pt.x0).fold(f32::MAX, f32::min);
        assert!(near(first, 72.0, 1.0), "{name}: the body at the 1-inch left margin (not made smaller); its leftmost character at {first}");
    }
}

// ---- The bench ----

/// Whether a comment of the document `docx` has its range across the start or the end of a table (`w:tbl` between its `commentRangeStart` and `commentRangeEnd`,
/// a range that starts in a table and ends after it included). Word for Mac prints no comment of such a document (the earlier design's R17: the bench's 28,
/// none with a comment in Word for Mac's PDF); the user's answer (board d-400-comment-pane, question 2, A) follows Word for Windows, which prints them (c16), so
/// T07 leaves them out (the design's section 5).
fn has_a_comment_across_a_table(docx: &Path) -> bool {
    let archive = ibis_ooxml::zip::Archive::open_file(docx).expect("the bench's document");
    let Some(entry) = archive.entries().iter().find(|e| e.name == "word/document.xml") else { return false };
    let xml = String::from_utf8_lossy(&archive.read(entry).expect("its document part")).into_owned();
    // The ids of the ranges open at this point, and whether a table started or ended since each opened.
    let mut open: Vec<(String, bool)> = Vec::new();
    let mut rest = xml.as_str();
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        let name = tag.split([' ', '/']).next().unwrap_or("");
        let id = || tag.split("w:id=\"").nth(1).and_then(|v| v.split('"').next()).unwrap_or("").to_string();
        if name == "w:tbl" || tag == "/w:tbl" {
            open.iter_mut().for_each(|(_, crossed)| *crossed = true);
        }
        match name {
            "w:commentRangeStart" => open.push((id(), false)),
            "w:commentRangeEnd" => {
                let id = id();
                if let Some(i) = open.iter().position(|(o, _)| *o == id)
                    && open.remove(i).1
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// The bench's list (`convert_1000.csv`: state, stem, docx, word_pdf, ...) and its folder, or `None` (said) where it is not. `IBIS_400_BENCH` names the folder
/// that has `convert_1000.csv`; else `test/neurotic_docx_bench/results/sets` (the list) under the bench, or `test/neurotic_docx_bench/full`.
fn bench() -> Option<(PathBuf, PathBuf)> {
    let base = root().join("test/neurotic_docx_bench");
    let tries: Vec<(PathBuf, PathBuf)> = match std::env::var_os("IBIS_400_BENCH") {
        Some(d) => vec![(PathBuf::from(&d).join("convert_1000.csv"), PathBuf::from(d))],
        None => vec![(base.join("results/sets/convert_1000.csv"), base.clone()), (base.join("full/convert_1000.csv"), base.join("full"))],
    };
    let found = tries.into_iter().find(|(list, _)| list.is_file());
    if found.is_none() {
        eprintln!("skipped: the bench (test/neurotic_docx_bench) is not in this tree; its data is never committed");
    }
    found
}

/// T07 (R1-R6, R9): every one of the bench's 122 documents with comments (`with_comments_clean` 26, `with_comments_tracking` 96) against Word for Mac's PDF of it:
/// as many pages of the same papers; a pane on the pages where Word has one and none where it has none, Word's rectangle on the paper (within 0.5 pt); as many
/// comment boxes on each page as Word. All the differences are listed at once.
#[test]
fn t07_the_benchs_documents_with_comments_are_word_for_macs() {
    let Some((list, dir)) = bench() else { return };
    let rows: Vec<Vec<String>> = std::fs::read_to_string(list).expect("the list").lines().skip(1).map(|l| l.split(',').map(str::to_string).collect()).filter(|f: &Vec<String>| f[0].starts_with("with_comments")).collect();
    assert_eq!(rows.len(), 122, "the bench's documents with comments");
    let work = root().join("target/issue400-mac-markup-bench");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("a folder");
    let mut wrong = Vec::new();
    let mut across = 0;
    for (n, row) in rows.iter().enumerate() {
        if has_a_comment_across_a_table(&dir.join(&row[2])) {
            across += 1;
            continue;
        }
        let stem = format!("b{n:03}");
        std::fs::copy(dir.join(&row[2]), work.join(format!("{stem}.docx"))).expect("the bench's document");
        let theirs = read_pdf(std::fs::read(dir.join(&row[3])).expect("Word for Mac's PDF"));
        let ours = exported(&work, std::slice::from_ref(&stem), true, "bench-one").remove(0).1;
        let what = &row[1];
        if ours.len() != theirs.len() {
            wrong.push(format!("{what}: {} pages, Word for Mac {}", ours.len(), theirs.len()));
            continue;
        }
        for (i, (o, w)) in ours.iter().zip(&theirs).enumerate() {
            let page = i + 1;
            if !near(o.width, w.width, 0.5) || !near(o.height, w.height, 0.5) {
                wrong.push(format!("{what} page {page}: paper {}x{}, Word {}x{}", o.width, o.height, w.width, w.height));
            }
            match (o.panes.first(), w.panes.first()) {
                (None, None) => {}
                (Some(a), Some(b)) if rect_near(&four(*a), &four(*b), PANE_TOL) => {}
                (a, b) => wrong.push(format!("{what} page {page}: pane {:?}, Word {:?}", a.map(|r| four(*r)), b.map(|r| four(*r)))),
            }
            if o.boxes.len() != w.boxes.len() {
                wrong.push(format!("{what} page {page}: {} comment boxes, Word {}", o.boxes.len(), w.boxes.len()));
            }
        }
    }
    eprintln!("left out: {across} documents with a comment across a table (Word for Windows's way, the board's d-400-comment-pane 2 A)");
    let docs = rows.iter().filter(|r| wrong.iter().any(|w| w.starts_with(&r[1]))).count();
    assert!(wrong.is_empty(), "{docs} of 122 documents unlike Word for Mac ({} differences):\n{}", wrong.len(), wrong.join("\n"));
}
