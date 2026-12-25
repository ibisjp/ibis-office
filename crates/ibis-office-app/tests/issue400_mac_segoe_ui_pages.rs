// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (the user's OK of 2026-12-21): a document in Segoe UI, which the Mac does not have, is set by Segoe UI's own advances
//! (`data/fallback-widths/segoe_ui_advance.tsv`), not its stand-in's (Arial's): its lines are as wide as Word's, and it has as many pages as Word's PDF of it.
//! The document is the bench's `clean__16e531d5a8` (`test/neurotic_docx_bench`, not in git: the test says so and passes where it is absent).

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{PdfContainer, interpret};

const STEM: &str = "16e531d5a8_17a3cbea2f582b789a9fc35c9ab70b7126430c5acbb822d0";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pages(pdf: Vec<u8>) -> usize {
    let mut file = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    ibis_pdf::scene::collect_pages(&mut file).unwrap().len()
}

/// The first page's lines, from the start of the first character but spaces to the start of the last (where the layout put them: the last glyph's own width is the drawn
/// typeface's, Arial's here), a line where the baseline moves 3 pt.
fn line_widths(pdf: Vec<u8>) -> Vec<f32> {
    let mut file = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let chars = interpret::interpret_page_scene(&mut file, 0).unwrap().text_index.chars;
    let mut lines: Vec<(f32, f32, f32)> = Vec::new();
    for c in chars.iter().filter(|c| !c.ch.is_whitespace()) {
        let (x0, y) = (c.rect_pt.x0.min(c.rect_pt.x1), c.rect_pt.y0.max(c.rect_pt.y1));
        match lines.last_mut() {
            Some((at, start, end)) if (*at - y).abs() < 3.0 => {
                *start = start.min(x0);
                *end = end.max(x0);
            }
            _ => lines.push((y, x0, x0)),
        }
    }
    lines.into_iter().map(|(_, start, end)| end - start).collect()
}

/// The bench's document and Word's PDF of it, where they are here.
fn bench() -> Option<(PathBuf, PathBuf)> {
    let clean = root().join("test/neurotic_docx_bench/full/corpus/word/clean");
    let (docx, word_pdf) = (clean.join("docx").join(format!("{STEM}.docx")), clean.join("pdf").join(format!("{STEM}.pdf")));
    if !docx.exists() || !word_pdf.exists() {
        eprintln!("skipped: the bench's {STEM} is not here");
        return None;
    }
    Some((docx, word_pdf))
}

#[test]
fn the_lines_of_a_document_in_segoe_ui_are_as_wide_as_words() {
    let Some((docx, word_pdf)) = bench() else { return };
    let ours = line_widths(export(&docx, "widths"));
    let words = line_widths(std::fs::read(&word_pdf).unwrap());
    assert_eq!(ours.len(), words.len(), "lines: ours {ours:?}, Word's {words:?}");
    // The first four lines are others' business: the title and the two lines under it are Calibri Light (Carlito here), and Word draws the © of the fourth in Aptos
    // (the run names Segoe UI for its ASCII characters only; © is a character of the `hAnsi` slot, which the document leaves to the default).
    for (o, w) in ours.iter().zip(&words).skip(4) {
        // Within 1% (before, the lines had Arial's widths).
        assert!((o - w).abs() <= w * 0.01, "a line {o:.2} pt wide, Word's {w:.2}: ours {ours:?}, Word's {words:?}");
    }
}

/// (Its lines of 16.92 pt are the English Word's defaults for a document with no docDefaults, 278/240 (d7bdee1c28), and its two-column tables' first column a quarter
/// of the text, the cells' `w:tcW` 1250 pct of a fixed table of 5000 pct, `issue400_pct_fixed`.)
#[test]
fn a_document_in_segoe_ui_has_words_pages() {
    let Some((docx, word_pdf)) = bench() else { return };
    let ours = pages(export(&docx, "pages"));
    let words = pages(std::fs::read(&word_pdf).unwrap());
    assert_eq!(ours, words, "pages: ours {ours}, Word's {words}");
}

fn export(docx: &Path, tag: &str) -> Vec<u8> {
    let dir = root().join("target").join("issue400-mac-segoe-ui-pages").join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    // The bench's PDFs are of Word for Mac in English: the document has no docDefaults, and takes the English Word's (d7bdee1c28).
    std::fs::write(settings.join("settings.txt"), "app.language=en\n").unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(docx)
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    std::fs::read(dir.join(format!("{STEM}.pdf"))).unwrap()
}
