// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 Wave 4 (h4/h6): where the body starts under a header that has a 100 pt picture, by how the picture is placed and wrapped (inline, no wrap, behind
//! the text, square, top and bottom from the paragraph, the page and the margin, a negative offset), with and without a word after the picture in the header's paragraph.
//! A watch: all 16 were on Windows Word 365's baselines when it was written (2026-12-21).
//!
//! The documents are `test/fixtures/issue400-wave4-header/` (written by its `make.py`); Word's baselines are
//! `test/fixtures/office-truth/2026-12-21-issue400-wave4-header-win.tsv`. The text is Calibri, which ibisOffice draws in its own Carlito where Calibri is not
//! installed (the same metrics). A character's box in the PDF is the typeface's ascent to its descent, so the baseline is told by how far each box is from
//! h2's body line (Word's 82.46 pt: the top margin and the line's ascent).
#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// (document, body baseline, header baseline) of Word's PDFs.
fn word() -> Vec<(String, f32, Option<f32>)> {
    let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-21-issue400-wave4-header-win.tsv")).expect("Word's measures");
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("doc\t") && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].to_string(), f[1].parse().unwrap(), f.get(2).and_then(|s| s.parse().ok()))
        })
        .collect()
}

/// The bottom of the box of the first character of the first word that starts with `word` on the first page (the scene's boxes are from the paper's top).
fn foot_of(chars: &[CharBox], word: &str) -> Option<f32> {
    let text: String = chars.iter().map(|c| c.ch).collect();
    let at = text.find(word)?;
    let i = text[..at].chars().count();
    let r = &chars[i].rect_pt;
    Some(r.y0.max(r.y1))
}

/// T1: the body's first line and the header's word are on Word's baselines, to 0.1 pt, in all 16 documents.
#[test]
fn the_body_starts_where_word_puts_it_under_a_header_picture() {
    let want = word();
    assert_eq!(want.len(), 16, "Word's 16 measured documents");
    let dir = root().join("target").join("issue400-wave4-header");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    for (name, _, _) in &want {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(root().join("test/fixtures/issue400-wave4-header").join(format!("{name}.docx")))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
    }
    let feet = |name: &str| {
        let pdf = std::fs::read(dir.join(format!("{name}.pdf"))).expect("a PDF was written");
        let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
        let chars = interpret::interpret_page_scene(&mut container, 0).expect("the page").text_index.chars;
        (foot_of(&chars, "Alpha").expect("Alpha"), foot_of(&chars, "Header"))
    };
    // The box's foot under the baseline (Carlito's and Calibri's descent at 11 pt), from h2, whose body line is at the top margin.
    let below = feet("h2-wrapnone").0 - 82.46;
    let mut wrong = Vec::new();
    for (name, body, header) in &want {
        let (got_body, got_header) = feet(name);
        if (got_body - below - body).abs() > 0.1 {
            wrong.push(format!("{name}: the body's baseline at {:.2}, Word {body}", got_body - below));
        }
        match (header, got_header) {
            (Some(h), Some(g)) if (g - below - h).abs() > 0.1 => wrong.push(format!("{name}: the header's baseline at {:.2}, Word {h}", g - below)),
            (Some(_), None) => wrong.push(format!("{name}: no header word")),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
