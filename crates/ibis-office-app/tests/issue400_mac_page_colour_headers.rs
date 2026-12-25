// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192): on a Mac, a document with a page colour (`w:background`, shown or not) has its body where Word for Mac puts it: every header has one
//! more empty paragraph of the default style under its own, a missing header is one empty paragraph of the `header` style (else the default one) and that one
//! (`flow_layout`'s `mac_page_colour_parts`). The fixtures are `test/fixtures/k0192-mac-probe/P-*.docx` and `C2`/`C3` (README (C) and (P)): two paragraphs Abc and Def
//! of 12 pt Times New Roman under Normal (11 pt Calibri, 1.15 lines, 10 pt after), a header 36 pt from the top. Word 16.115.3's PDFs give how much lower Abc's
//! baseline is than in `P-c4nobg` (no header, no page colour: 83.28 pt).
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

/// The PDF ibisOffice writes for the fixture `<name>.docx` (no window: `--export pdf`).
fn export(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue400-mac-page-colour-headers").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root.join("test/fixtures/k0192-mac-probe").join(format!("{name}.docx")))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let pdf = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "pdf")).expect("a PDF was written");
    std::fs::read(pdf).unwrap()
}

/// The bottom of the box of Abc's `A` on page 1 (one `A` on the page).
fn a_bottom(name: &str) -> f32 {
    let mut doc = ibis_office_pdf::PdfViewerState::open(export(name)).expect("our PDF opens");
    assert_eq!(doc.page_count(), 1, "{name}: one page");
    let scene = doc.page_scene(0).expect("the page reads");
    let a: Vec<f32> = scene.text_index.chars.iter().filter(|c| c.ch == 'A').map(|c| c.rect_pt.y0.max(c.rect_pt.y1)).collect();
    assert_eq!(a.len(), 1, "{name}: one A on the page");
    a[0]
}

#[test]
fn issue400_page_colour_moves_the_body_as_word_for_mac() {
    let reference = a_bottom("P-c4nobg");
    // (fixture, how much lower Word for Mac's Abc is than P-c4nobg's)
    for (name, drop) in [
        // No header: two empty Normal paragraphs, 36 + 2 × 25.44 = 86.88, over the 72 pt margin.
        ("P-c4", 14.88),
        ("C4-no-header-page-color-and-display-mode14", 14.88),
        // The page colour without displayBackgroundShape (not drawn) does the same; displayBackgroundShape alone nothing.
        ("C2-page-color-white-only-mode15", 14.88),
        ("C3-display-background-only-mode15", 0.0),
        // A header of one empty paragraph, of a line, the first page's of a line: one empty Normal paragraph under it.
        ("C1-page-color-white-and-display-mode15", 14.88),
        ("P-h1text", 14.88),
        ("P-h1textnobg", 0.0),
        ("P-title", 14.88),
        // Three empty paragraphs and the added one: 36 + 4 × 25.44.
        ("P-h3empty", 65.76),
        // A 20 pt single-spaced `header` paragraph (24.41) and a Normal one; also where the header is missing but the style is there.
        ("P-hsty", 13.92),
        ("P-hstyabsent", 13.92),
        // A line whose paragraph mark is 20 pt (the line is the text's 11 pt, single, nothing after) and a Normal paragraph.
        ("P-hbig", 2.88),
        // A footer keeps its own paragraphs; the header is as P-c4's.
        ("P-ftr3", 14.88),
    ] {
        let got = a_bottom(name) - reference;
        assert!((got - drop).abs() <= 0.3, "{name}: Abc lower by {got} than without a page colour, Word for Mac {drop}");
    }
}
