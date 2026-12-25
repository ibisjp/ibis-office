// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane's next wave (design `tasks/doc/test-design/issue-400-mac-wave-next.md`): the shapes of the bench's lowest documents that are
//! not waiting for the user's decisions, exported to PDF with the markup (`--export pdf --print-markup`, the bench's lane) as Word for Mac prints them.
//!
//! The documents are `test/fixtures/issue400-wave-next/w*.docx` (written by its `make.py`; the text and the picture are ours). Word for Mac's numbers are
//! `test/fixtures/office-truth/2026-12-22-issue400-wave-next-mac.tsv`: this file's own reading (`measure_a_folder`) of Word for Mac's PDFs of them, so Word's PDF
//! and ibisOffice's are read in one way. T03 reads a bench document and Word for Mac's PDF of it (`test/neurotic_docx_bench`, third-party data never
//! committed): it says so and checks nothing where the bench is not.
//!
//! To measure a folder of PDFs into a TSV: `IBIS_400_MEASURE=<folder> IBIS_400_MEASURE_OUT=<tsv> cargo test --release -p ibis-office-app --test
//! issue400_mac_wave_next -- --ignored measure_a_folder`.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ibis_pdf::scene::{DisplayCmd, PdfRect};
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The words the fixtures put once each where a test looks (the first of each on a page, left of the markup pane).
const WORDS: [&str; 5] = ["Alpha", "Omega", "Kilo", "Lima", "Mike"];

/// What a test reads of one page of a PDF (points, the origin at the paper's top left, y down).
struct Page {
    width: f32,
    height: f32,
    /// The grey (#F2F2F2) rectangles taller than 100 pt: the markup pane.
    panes: Vec<PdfRect>,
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
        let panes = scene
            .display_list
            .iter()
            .filter_map(|cmd| match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => Some((*rect, *fill_rgba)),
                DisplayCmd::DrawPath { bounds, fill_rgba, .. } => Some((*bounds, *fill_rgba)),
                _ => None,
            })
            .map(|(r, fill)| (PdfRect { x0: r.x0.min(r.x1), y0: r.y0.min(r.y1), x1: r.x0.max(r.x1), y1: r.y0.max(r.y1) }, fill))
            .filter(|(r, fill)| grey(*fill) && r.height() > 100.0)
            .map(|(r, _)| r)
            .collect();
        pages.push(Page { width: (media.x1 - media.x0).abs(), height: (media.y1 - media.y0).abs(), panes, chars: scene.text_index.chars });
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The box round the first `word` of `page` left of `before`, as one run of characters, and the left of the line it is on (its first character: a bullet, a
/// number or the word itself).
fn word(page: &Page, word: &str, before: f32) -> Option<([f32; 4], f32)> {
    let want: Vec<char> = word.chars().collect();
    let chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    let i = (0..chars.len().saturating_sub(want.len() - 1)).find(|&i| {
        let run = &chars[i..i + want.len()];
        run.iter().map(|c| c.ch).eq(want.iter().copied()) && run[0].rect_pt.x0 < before
    })?;
    let run = &chars[i..i + want.len()];
    let r = run.iter().fold(run[0].rect_pt, |r, c| PdfRect { x0: r.x0.min(c.rect_pt.x0), y0: r.y0.min(c.rect_pt.y0), x1: r.x1.max(c.rect_pt.x1), y1: r.y1.max(c.rect_pt.y1) });
    let mid = (r.y0 + r.y1) / 2.0;
    let lead = chars.iter().filter(|c| ((c.rect_pt.y0 + c.rect_pt.y1) / 2.0 - mid).abs() < 2.0 && c.rect_pt.x0 < before).map(|c| c.rect_pt.x0).fold(r.x0, f32::min);
    Some(([r.x0, r.y0, r.x1, r.y1], lead))
}

/// One page as the TSV holds it: the paper, the pane and the words found (with the left of their line).
#[derive(Clone, Debug, Default, PartialEq)]
struct Measure {
    doc: String,
    page: usize,
    paper: [f32; 2],
    pane: Option<[f32; 4]>,
    words: Vec<(String, [f32; 4], f32)>,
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
                pane: p.panes.first().map(|r| [r.x0, r.y0, r.x1, r.y1]),
                words: WORDS.iter().filter_map(|w| word(p, w, before).map(|(r, lead)| (w.to_string(), r, lead))).collect(),
            }
        })
        .collect()
}

const HEADER: &str = "doc\tpage\tpaper_w\tpaper_h\tpane\twords";

fn rect_text(r: &[f32; 4]) -> String {
    r.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(",")
}

fn line(m: &Measure) -> String {
    let words = m.words.iter().map(|(n, r, lead)| format!("{n}={},{lead:.2}", rect_text(r))).collect::<Vec<_>>().join(";");
    format!("{}\t{}\t{:.2}\t{:.2}\t{}\t{}", m.doc, m.page, m.paper[0], m.paper[1], m.pane.as_ref().map_or(String::new(), rect_text), words)
}

fn numbers(s: &str) -> Vec<f32> {
    s.split(',').filter(|t| !t.is_empty()).map(|t| t.parse().expect("a number")).collect()
}

/// Word for Mac's pages of the fixtures (the comment lines, starting with '#', say where they come from).
fn word_for_mac() -> &'static [Measure] {
    static WORD: OnceLock<Vec<Measure>> = OnceLock::new();
    WORD.get_or_init(|| {
        let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-22-issue400-wave-next-mac.tsv")).expect("Word for Mac's measures");
        tsv.lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("doc\t") && !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let pane = numbers(f[4]);
                Measure {
                    doc: f[0].into(),
                    page: f[1].parse().expect("a page"),
                    paper: [f[2].parse().expect("a width"), f[3].parse().expect("a height")],
                    pane: (pane.len() == 4).then(|| [pane[0], pane[1], pane[2], pane[3]]),
                    words: f.get(5).map_or(Vec::new(), |s| {
                        s.split(';')
                            .filter(|t| !t.is_empty())
                            .map(|t| {
                                let (name, v) = t.split_once('=').expect("name=numbers");
                                let v = numbers(v);
                                (name.to_string(), [v[0], v[1], v[2], v[3]], v[4])
                            })
                            .collect()
                    }),
                }
            })
            .collect()
    })
}

/// ibisOffice's PDFs of the documents `names` of `dir` (`--export pdf` with `--print-markup`, or `--no-print-markup` if `markup` is false), read.
fn exported(dir: &Path, names: &[&str], markup: bool, tag: &str) -> Vec<(String, Vec<Page>)> {
    let out = root().join("target").join(format!("issue400-mac-wave-next-{tag}"));
    let _ = std::fs::remove_dir_all(&out);
    let settings = out.join("settings");
    std::fs::create_dir_all(&settings).expect("the output folder");
    names
        .iter()
        .map(|name| {
            let mut run = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
            run.env("IBIS_SETTINGS_DIR", &settings).env("IBIS_NO_SINGLE_INSTANCE", "1").args(["--export", "pdf"]);
            // The bench's lane prints the markup (`--print-markup`); the CLI's `--export pdf` leaves it out unless asked (d-400-export-comments A).
            run.arg(if markup { "--print-markup" } else { "--no-print-markup" });
            let done = run.arg("--out-dir").arg(&out).arg(dir.join(format!("{name}.docx"))).output().expect("the app runs");
            assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
            (name.to_string(), read_pdf(std::fs::read(out.join(format!("{name}.pdf"))).expect("a PDF was written")))
        })
        .collect()
}

fn fixtures_dir() -> PathBuf {
    root().join("test/fixtures/issue400-wave-next")
}

/// ibisOffice's measures of the fixtures Word for Mac's TSV has, exported with the markup (once for the tests of this file).
fn ours() -> &'static [Measure] {
    static OURS: OnceLock<Vec<Measure>> = OnceLock::new();
    OURS.get_or_init(|| {
        let mut docs: Vec<&str> = Vec::new();
        for m in word_for_mac() {
            if !docs.contains(&m.doc.as_str()) {
                docs.push(&m.doc);
            }
        }
        exported(&fixtures_dir(), &docs, true, "fixtures").iter().flat_map(|(name, pages)| measure(name, pages)).collect()
    })
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}

fn rect_near(a: &[f32; 4], b: &[f32; 4], tol: f32) -> bool {
    a.iter().zip(b).all(|(x, y)| near(*x, *y, tol))
}

/// The pane is Word's within 0.5 pt (a step of Word for Mac's scale moves the pane's right edge 2.7 pt on Letter, `issue400_mac_markup`).
const PANE_TOL: f32 = 0.5;
/// A word is Word's within 0.6 pt each side (`issue400_mac_markup`), the left of its line within the same.
const WORD_TOL: f32 = 0.6;

/// Compares, for the pages of `docs` Word for Mac printed, the pane (if `pane`) and the words `words`, and fails with every difference at once.
fn compare(what: &str, docs: &[&str], pane: bool, words: &[&str]) {
    let macs: Vec<&Measure> = word_for_mac().iter().filter(|m| docs.contains(&m.doc.as_str())).collect();
    let all: Vec<&str> = macs.iter().map(|m| m.doc.as_str()).collect();
    for doc in docs {
        assert!(all.contains(doc), "Word for Mac's TSV has {doc}");
    }
    let mut wrong = Vec::new();
    for w in &macs {
        let Some(o) = ours().iter().find(|o| o.doc == w.doc && o.page == w.page) else {
            wrong.push(format!("{} page {}: ibisOffice has no such page", w.doc, w.page));
            continue;
        };
        if !near(o.paper[0], w.paper[0], 0.5) || !near(o.paper[1], w.paper[1], 0.5) {
            wrong.push(format!("{} page {}: paper {:?}, Word {:?}", w.doc, w.page, o.paper, w.paper));
        }
        if pane {
            let same = match (&o.pane, &w.pane) {
                (None, None) => true,
                (Some(a), Some(b)) => rect_near(a, b, PANE_TOL),
                _ => false,
            };
            if !same {
                wrong.push(format!("{} page {}: pane {:?}, Word {:?} (within {PANE_TOL} pt)", w.doc, w.page, o.pane, w.pane));
            }
        }
        for name in words {
            let find = |m: &Measure| m.words.iter().find(|(n, ..)| n == name).map(|(_, r, lead)| (*r, *lead));
            match (find(o), find(w)) {
                (_, None) => {}
                (Some((a, la)), Some((b, lb))) if rect_near(&a, &b, WORD_TOL) && near(la, lb, WORD_TOL) => {}
                (a, b) => wrong.push(format!("{} page {}: {name} {a:?}, Word {b:?} (box, left of its line; within {WORD_TOL} pt)", w.doc, w.page)),
            }
        }
    }
    assert!(wrong.is_empty(), "{what}: {} differences from Word for Mac:\n{}", wrong.len(), wrong.join("\n"));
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
    std::fs::write(out, text).expect("the TSV");
}

// ---- The fixtures against Word for Mac ----

/// T01 (R1): a document with tracked changes and no comment, whose table has a deleted cell (`w:cellDel`), is printed with Word for Mac's markup pane on
/// every page (also page 2, without any change) and its page made smaller beside it: the pane's rectangle, and the body's words (Alpha, the cells' Kilo and Mike,
/// Omega) where Word for Mac draws them.
#[test]
fn t01_a_deleted_cell_gets_word_for_macs_pane_on_every_page() {
    compare("a deleted cell", &["w01-cell-deleted"], true, &["Alpha", "Kilo", "Mike", "Omega"]);
}

/// T02 (R2, R3): a header's table that a square-wrapped picture overlaps (the picture anchored at the next paragraph, w08; anchored before the table, w06) is
/// moved below the picture, and the body starts below the header; where the picture does not overlap the table (w05) the table stays on top and the body's
/// first line wraps beside the picture, which reaches into the body. Kilo (the table), Lima (the picture's paragraph) and Alpha (the body) where Word for Mac
/// draws them.
#[test]
fn t02_a_header_table_moves_below_the_picture_that_overlaps_it() {
    compare(
        "a header's table and picture",
        &["w05-header-table-and-picture", "w06-header-picture-then-table", "w08-header-table-and-nudged-picture"],
        false,
        &["Kilo", "Lima", "Alpha"],
    );
}

// ---- A bench document against Word for Mac's PDF of it ----

/// The bench's folder (`IBIS_400_BENCH`, or the tree's `test/neurotic_docx_bench/full`), if it is there.
fn bench() -> Option<PathBuf> {
    let dir = std::env::var_os("IBIS_400_BENCH").map(PathBuf::from).unwrap_or_else(|| root().join("test/neurotic_docx_bench/full"));
    dir.join("convert_1000.csv").is_file().then_some(dir)
}

/// The top of the first `word` on page `page` (1-based) of a PDF.
fn top(pages: &[Page], page: usize, word: &str) -> Option<f32> {
    let want: Vec<char> = word.chars().collect();
    let chars: Vec<&CharBox> = pages[page - 1].chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    (0..chars.len().saturating_sub(want.len() - 1)).find(|&i| chars[i..i + want.len()].iter().map(|c| c.ch).eq(want.iter().copied())).map(|i| chars[i].rect_pt.y0)
}

/// T03 (R4): paragraphs whose marks are deleted (tracked) are spaced as Word for Mac spaces them: on page 1 of the bench's 4ade5f9207 (its 11-page version) the
/// line of "prensa" is as far below the first line ("Pasto") as in Word for Mac's PDF (within 1 pt). Between them are three heading lines, which both draw at
/// the same places, and the three deleted paragraphs "I - Leitura da Ata", "II - Leitura de ..." and "III - Pauta de ...", whose marks are deleted. Passes, saying so, where the bench is not.
/// (What spaced them out was not the deleted marks but their typeface, Palatino, the Mac's own: Word for Mac's line of it is AppKit's, 1.1 em, not the Windows 1.656 em; the docx
/// lane's `word_line_of`.)
#[test]
fn t03_paragraphs_with_deleted_marks_are_spaced_as_word_for_mac_spaces_them() {
    let Some(dir) = bench() else {
        eprintln!("the bench (test/neurotic_docx_bench) is not in this tree: nothing to check");
        return;
    };
    let csv = std::fs::read_to_string(dir.join("convert_1000.csv")).expect("the bench's list");
    let row = csv
        .lines()
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|f| f.len() > 7 && f[1].starts_with("tracking_without_comments__4ade5f9207") && f[7] == "11")
        .expect("4ade5f9207's 11-page version in the bench's list");
    let src = dir.join(row[2]);
    let tmp = root().join("target/issue400-mac-wave-next-bench");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("a folder");
    std::fs::copy(&src, tmp.join("4ade.docx")).expect("a copy of the document");
    let ours = exported(&tmp, &["4ade"], true, "bench-4ade").remove(0).1;
    let word = read_pdf(std::fs::read(dir.join(row[3])).expect("Word for Mac's PDF"));
    let gap = |pages: &[Page], who: &str| {
        let (from, to) = (top(pages, 1, "Pasto"), top(pages, 1, "prensa"));
        from.zip(to).map(|(a, b)| b - a).unwrap_or_else(|| panic!("{who}'s page 1 has Pasto and prensa: {from:?} {to:?}"))
    };
    let (w, o) = (gap(&word, "Word for Mac"), gap(&ours, "ibisOffice"));
    assert!(near(o, w, 1.0), "from the first line (Pasto) to the line of prensa: ibisOffice {o} pt, Word for Mac {w} pt (within 1 pt)");
}

// ---- What is not touched ----

/// T04 (R5): without the markup (`--no-print-markup`) the document with a deleted cell has no pane and its page is not made smaller (Alpha at the 1-inch left
/// margin); a document with tracked changes and neither a comment nor a deleted cell (`issue400-comments/c10-changes-only`) has no pane with the markup.
#[test]
fn t04_no_pane_without_the_markup_or_without_a_deleted_cell() {
    for (name, pages) in exported(&fixtures_dir(), &["w01-cell-deleted"], false, "no-markup") {
        for (i, p) in pages.iter().enumerate() {
            assert!(p.panes.is_empty(), "{name} page {}: a pane without the markup", i + 1);
        }
        let alpha = word(&pages[0], "Alpha", f32::MAX).expect("Alpha").0;
        assert!(near(alpha[0], 72.0, WORD_TOL), "{name}: Alpha at {alpha:?}, not at the 1-inch margin");
    }
    for (name, pages) in exported(&root().join("test/fixtures/issue400-comments"), &["c10-changes-only"], true, "changes-only") {
        for (i, p) in pages.iter().enumerate() {
            assert!(p.panes.is_empty(), "{name} page {}: a pane without a comment or a deleted cell", i + 1);
        }
    }
}
