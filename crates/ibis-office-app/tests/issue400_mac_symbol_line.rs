// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) T1: on a Mac, whose Symbol has no glyph at U+F0B7 (#385: the bullet is a stand-in • of the text's typeface), a line of a Symbol bullet
//! is as high as Word for Mac's, Symbol's Windows ascent over the text's descent. The fixtures are `test/fixtures/k0192-mac-probe/M6-symbol-*.docx` (README (M6)):
//! three plain lines and five bullets under single lines; Word 16.115.3's PDFs give the mean pitches of the bullets below.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

/// The PDF ibisOffice writes for the fixture `M6-symbol-<name>.docx` (no window: `--export pdf`).
fn export(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue400-mac-symbol-line").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root.join("test/fixtures/k0192-mac-probe").join(format!("M6-symbol-{name}.docx")))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let pdf = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "pdf")).expect("a PDF was written");
    std::fs::read(pdf).unwrap()
}

/// The baselines of the lines of page 1 from the top (the `y` of each run's `Tm`; krilla writes `... 1 0 0 -1 x y Tm`).
fn baselines(pdf: &[u8]) -> Vec<f32> {
    use ibis_pdf::cos::CosObj;
    let mut file = ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let contents = file.deref(page.get(b"Contents").unwrap_or(&CosObj::Null)).unwrap();
    let CosObj::Stream { dict, data } = contents else { panic!("the page is one stream") };
    let content = String::from_utf8_lossy(&file.decode_stream(&dict, &data).unwrap()).into_owned();
    // Each run is in points times the scale of the `cm` before it (`q s 0 0 -s 0 792 cm`: the page's pixels to points).
    let mut ys: Vec<f32> = Vec::new();
    for (at, _) in content.match_indices("BT ") {
        let scale: f32 = content[..at].rsplit_once(" cm").and_then(|(head, _)| head.split_whitespace().rev().nth(5)).and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let run = &content[at..];
        let y: f32 = run.split(" Tm").next().unwrap().rsplit(' ').next().unwrap().parse::<f32>().expect("a number") * scale;
        if !ys.iter().any(|&at| (at - y).abs() < 0.01) {
            ys.push(y);
        }
    }
    ys.sort_by(f32::total_cmp);
    ys
}

/// The mean pitch of the five bullets (lines 4 to 8) and of the three plain lines (1 to 3) in the fixture `name`.
fn pitches(name: &str) -> (f32, f32) {
    let ys = baselines(&export(name));
    assert_eq!(ys.len(), 8, "{name}: three plain lines and five bullets: {ys:?}");
    ((ys[7] - ys[3]) / 4.0, (ys[2] - ys[0]) / 2.0)
}

#[test]
fn issue400_t1_symbol_stand_in_bullet_line_is_word_for_macs() {
    // (fixture, Word for Mac's mean pitch of the bullets, of the plain lines)
    for (name, bullets, plain) in [("calibri12", 15.30, 14.64), ("calibri11", 13.98, 13.44), ("tnr12", 14.70, 13.80), ("arial10", 12.18, 11.52)] {
        let (got_bullets, got_plain) = pitches(name);
        assert!((got_bullets - bullets).abs() <= 0.1, "{name}: the bullets' pitch, Word for Mac {bullets}, ibisOffice {got_bullets}");
        assert!((got_plain - plain).abs() <= 0.15, "{name}: the plain lines' pitch, Word for Mac {plain}, ibisOffice {got_plain}");
    }
}
