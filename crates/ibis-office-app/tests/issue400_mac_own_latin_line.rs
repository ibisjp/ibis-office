// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (the Mac lane's next wave, T03's cause): Word for Mac's line of a Latin typeface of the Mac's own (Palatino, Hoefler Text, Geneva, Helvetica ...)
//! is AppKit's, `hhea`'s ascender, descender and lineGap, with AppKit's 20 % more for Helvetica, not the Windows ascent and descent (docx `word_line_of`).
//!
//! The documents are `test/fixtures/issue400-mac-own-latin/l12.docx` and `l20.docx` (written by its `make.py`): each typeface, regular and bold, three single-spaced
//! one-line paragraphs at 12 and 20 pt. Word for Mac 16.115's pitches (the third line's baseline less the first's, halved; its PDFs on 2026-12-22) are
//! `test/fixtures/office-truth/2026-12-22-issue400-mac-own-latin-lines.tsv`. Word sets its lines on 1/300 in (0.24 pt), so a pitch of two lines is within 0.12 pt of
//! the true one.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The characters of each page of a PDF.
fn read_pdf(pdf: Vec<u8>) -> Vec<Vec<CharBox>> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let mut pages = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        pages.push(scene.text_index.chars);
        Ok(())
    })
    .expect("the pages of the PDF");
    pages
}

/// The page (1-based) and the top of the first character of `word` (a run of characters, the whole word: the next one is a space or the end).
fn find(pages: &[Vec<CharBox>], word: &str) -> Option<(usize, f32)> {
    let want: Vec<char> = word.chars().collect();
    pages.iter().enumerate().find_map(|(p, chars)| {
        let chars: Vec<&CharBox> = chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
        (0..chars.len().saturating_sub(want.len() - 1))
            .find(|&i| chars[i..i + want.len()].iter().map(|c| c.ch).eq(want.iter().copied()) && chars.get(i + want.len()).is_none_or(|c| c.ch == 'H'))
            .map(|i| (p + 1, chars[i].rect_pt.y0))
    })
}

#[test]
fn the_lines_of_the_macs_own_latin_typefaces_are_word_for_macs() {
    let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-22-issue400-mac-own-latin-lines.tsv")).expect("Word for Mac's pitches");
    let rows: Vec<Vec<&str>> = tsv.lines().skip(1).filter(|l| !l.is_empty()).map(|l| l.split('\t').collect()).collect();
    let out = root().join("target/issue400-mac-own-latin");
    let _ = std::fs::remove_dir_all(&out);
    let settings = out.join("settings");
    std::fs::create_dir_all(&settings).expect("the output folder");
    let (mut tried, mut wrong) = (0, Vec::new());
    for doc in ["l12", "l20"] {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--no-print-markup", "--out-dir"])
            .arg(&out)
            .arg(root().join(format!("test/fixtures/issue400-mac-own-latin/{doc}.docx")))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{doc}: {}", String::from_utf8_lossy(&done.stderr));
        let pages = read_pdf(std::fs::read(out.join(format!("{doc}.pdf"))).expect("a PDF was written"));
        for row in rows.iter().filter(|r| r[0] == doc) {
            let style = if row[2] == "1" { 'B' } else { 'R' };
            let (first, third) = (format!("{}{style}0", row[1]), format!("{}{style}2", row[1]));
            let word: f32 = row[8].parse().expect("a pitch");
            match (find(&pages, &first), find(&pages, &third)) {
                (Some((p0, y0)), Some((p2, y2))) if p0 == p2 => {
                    tried += 1;
                    let ours = (y2 - y0) / 2.0;
                    if (ours - word).abs() > 0.15 {
                        wrong.push(format!("{doc} {first}: ibisOffice {ours:.2} pt a line, Word for Mac {word:.2}"));
                    }
                }
                // (Our lines may break the pages elsewhere than Word's: only the typefaces whose three lines are on one page in both are compared.)
                _ => {}
            }
        }
    }
    assert!(tried >= 45, "only {tried} of the typefaces' lines were found on one page");
    assert!(wrong.is_empty(), "{} of {tried}:\n{}", wrong.len(), wrong.join("\n"));
}
