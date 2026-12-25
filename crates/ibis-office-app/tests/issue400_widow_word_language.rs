// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (the bench's fca2e2d2fb): a document with no default paragraph style (Normal) has the Normal style of the Word that opens it, and widow
//! control with it: off in the Japanese Word (Windows Word 16.0.20625's PDFs of `test/fixtures/k0192-0814/widow-*.docx`), on in the English one (Word for Mac en-US's
//! PDF of fca2e2d2fb). ibisOffice stands for the Word of the language its UI shows (`ibis_formats`' `normal_template`, decided 2026-12-21): the command line's export
//! with the UI in Japanese and in English. `widow-*`: a paragraph `Para` of three lines whose first line alone fits at the page's foot.
//! A document with `w:docDefaults` but no `w:pPrDefault`, as these, takes the paragraph defaults of the Word that opens it (f9ff219ca0): the English Word's lines are 278/240
//! (the bench's 37d8f80c24, `w:rPrDefault` Calibri 12 pt only and an empty Normal: lines of 16.97 pt = 14.65 x 278/240 and 8 pt after in Word for Mac en-US's PDF), so the
//! 59 lines no longer fill page 1 there. The English cases of widow control use `test/fixtures/issue400-widow-en/widow-*-single.docx` (`make.py`: the same documents
//! with `w:line="240"` on every paragraph). Word in English was not run on these documents (the Mac's Word has the Japanese UI).
#![cfg(any(target_os = "macos", windows))]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The page (from 1) `Para` starts on in ibisOffice's PDF of `widow-<doc>.docx` exported with the UI in `language` (a code of the settings).
fn para_page(doc: &str, language: &str) -> Option<usize> {
    let dir = root().join("target").join("issue400-widow-word-language").join(format!("{doc}-{language}"));
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(settings.join("settings.txt"), format!("app.language={language}\n")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root().join(if doc.ends_with("-single") { "test/fixtures/issue400-widow-en" } else { "test/fixtures/k0192-0814" }).join(format!("widow-{doc}.docx")))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let mut container = PdfContainer::from_bytes(std::fs::read(dir.join(format!("widow-{doc}.pdf"))).expect("a PDF was written")).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    (0..count).find(|&i| {
        let text: String = interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars.iter().map(|c| c.ch).collect();
        text.contains("Para")
    }).map(|i| i + 1)
}

/// T1: with no Normal style and nothing setting widow control, `Para`'s first line stays at the foot of page 1 in the Japanese Word and goes on with its
/// paragraph to page 2 in the English one; a paragraph that sets it itself (`on`, `off`) is as it says in both.
#[test]
fn widow_control_without_a_normal_style_is_the_ui_languages_words() {
    let want = [
        ("absent-59-m15", "ja", 1),
        ("on-59-m15", "ja", 2),
        // The English Word's own paragraph defaults (278/240 lines) fit 52 of the 59 lines on page 1, so Para is on page 2 whatever widow control says (f9ff219ca0).
        ("absent-59-m15", "en", 2),
        ("absent-59-m14", "en", 2),
        ("on-59-m15", "en", 2),
        ("off-59-m15", "en", 2),
        // The same with single lines set on every paragraph (`test/fixtures/issue400-widow-en`): the 59 lines fill page 1, and widow control is the English Word's.
        ("absent-59-m15-single", "en", 2),
        ("on-59-m15-single", "en", 2),
        ("off-59-m15-single", "en", 1),
    ];
    let wrong: Vec<String> = want
        .iter()
        .filter_map(|&(doc, language, page)| {
            let got = para_page(doc, language);
            (got != Some(page)).then(|| format!("widow-{doc} with the UI in {language}: Para on page {got:?}, the Word of that language page {page}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
