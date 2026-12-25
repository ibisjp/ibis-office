// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Word for Mac: a bold Word synthesizes (a typeface with no bold face) widens each character by round(2 % of unitsPerEm) units and the
//! room between Japanese and Latin letters is a quarter of the widened em. The document is `test/fixtures/k0192-mac-probe/M2-bold-widening.docx` (ＭＳ ゴシック,
//! ＭＳ 明朝 and Hiragino Maru Gothic ProN W4, 10 to 20 pt, "あいう漢字ABCabc123" and the paragraph's label); the advances are Word 16.115.3's PDFs of it
//! (`mac-result.md` section 12, 2026-12-19): あ to い, A to B, and 字 to A less 字's advance.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

/// The characters of every page of the PDF ibisOffice writes for M2.
fn exported_chars() -> Vec<CharBox> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue400-mac-bold");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root.join("test/fixtures/k0192-mac-probe/M2-bold-widening.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let pdf = std::fs::read(dir.join("M2-bold-widening.pdf")).expect("a PDF was written");
    let mut container = PdfContainer::from_bytes(pdf).expect("our PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    (0..count).flat_map(|i| interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars).collect()
}

#[test]
fn f_a_bold_word_for_mac_synthesizes_is_wider_by_two_percent_of_an_em() {
    // (label, full-width advance, half-width advance)
    const WORD: &[(&str, f32, f32)] = &[
        ("N00", 10.0, 5.0), ("N01", 10.195, 5.195), ("N03", 10.705, 5.455), ("N05", 12.234, 6.234), ("N07", 20.390, 10.390),
        ("N09", 10.195, 5.195), ("N15", 20.390, 10.390),
        ("N16", 10.0, 7.6), ("N17", 10.200, 7.800), ("N19", 10.710, 8.190), ("N21", 12.240, 9.360), ("N23", 20.400, 15.599),
    ];
    let chars = exported_chars();
    let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
    for c in &chars {
        match lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 2.0) {
            Some(l) => l.1.push(c),
            None => lines.push((c.rect_pt.y1, vec![c])),
        }
    }
    for l in &mut lines {
        l.1.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
    }
    let mut wrong = Vec::new();
    for (label, full, half) in WORD {
        let Some((_, cs)) = lines.iter().find(|l| l.1.iter().map(|c| c.ch).collect::<String>().ends_with(label)) else {
            wrong.push(format!("{label}: no line"));
            continue;
        };
        let x = |ch: char| cs.iter().find(|c| c.ch == ch).map(|c| c.rect_pt.x0);
        let (Some(a), Some(u), Some(ji), Some(la), Some(lb)) = (x('あ'), x('う'), x('字'), x('A'), x('B')) else {
            wrong.push(format!("{label}: letters missing"));
            continue;
        };
        // あ, い and う are one em each in all three typefaces; A to B is A's advance (Hiragino Maru's Latin letters are proportional: A to C would be the mean of A and B).
        let (got_full, got_half) = ((u - a) / 2.0, lb - la);
        let gap = la - ji - got_full;
        if (got_full - full).abs() > 0.02 || (got_half - half).abs() > 0.02 || (gap - full / 4.0).abs() > 0.03 {
            wrong.push(format!("{label}: full {got_full:.3} half {got_half:.3} gap {gap:.3}, Word {full} {half} {:.3}", full / 4.0));
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word for Mac:\n{}", wrong.len(), wrong.join("\n"));
}
