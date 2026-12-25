// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400: a typeface Word for Mac lacks altogether (no name it knows, no altName) is set by Cambria (`w:family` roman) or Calibri (swiss), which Word for
//! Mac has in its own fonts, whatever draws it here (Times New Roman for Cambria, Carlito for Calibri). Word for Mac 16 (Japanese UI, 2026-12-21) on the documents of
//! `test/fixtures/issue400-altname-cloud` (`make.py`, 12 pt, Letter, 1" margins): the last word, 0123456789, starts at 272.96 pt in Cambria (zq-noalt-roman) and
//! 259.88 pt in Calibri (zq-noalt-swiss). ibisOffice sets the roman one by Times New Roman's advances, at 278.67 pt. Setting every such name by Cambria (tried 2026-12-21) also
//! moved Californian FB, an Office cloud typeface that Word for Mac downloads and draws as itself (the bench's PDF of tracking_without_comments__531cf3d312).

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Where the last word of the first line starts (pt from the page's left), in ibisOffice's PDF of the fixture `name`.
fn last_word_start(name: &str) -> f32 {
    let dir = root().join("target").join("issue400-mac-missing-latin").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root().join("test/fixtures/issue400-altname-cloud").join(format!("{name}.docx")))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let mut file = PdfContainer::from_bytes(std::fs::read(dir.join(format!("{name}.pdf"))).unwrap()).expect("our PDF opens");
    let chars = interpret::interpret_page_scene(&mut file, 0).unwrap().text_index.chars;
    let after_space = chars.windows(2).filter(|p| p[0].ch == ' ').last().expect("a space").to_vec();
    after_space[1].rect_pt.x0.min(after_space[1].rect_pt.x1)
}

#[test]
#[ignore = "not yet: a name of an Office cloud typeface (Californian FB in the bench's 531cf3d312) is downloaded and drawn as itself by Word for Mac, so the rule needs to know those names first (tasks/todo-docx.md)"]
fn a_typeface_word_lacks_is_set_by_cambria_or_calibri() {
    for (name, word) in [("zq-noalt-roman", 272.96), ("zq-noalt-swiss", 259.88)] {
        let ours = last_word_start(name);
        assert!((ours - word).abs() < 0.3, "{name}: the last word at {ours:.2} pt, Word for Mac's {word}");
    }
}
