// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400: a run in Lucida Sans Unicode, which the Mac does not have (Word for Mac has its own), is drawn in macOS's Lucida Grande, the same design
//! with the same advances of the ASCII letters, and set by the advances of Windows' file (`data/fallback-widths/lucida_sans_unicode_advance.tsv`), also for the
//! characters whose advances in Lucida Grande are others (¦ ª ® ° · ł ƒ ŀ). Before, it was drawn in Carlito with gaps between the letters.
//! The document is `test/fixtures/issue400-lucida/lucida-runs.docx` (12 pt).

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The advance of `c` in the table (font units of 2048), the regular face's (the file has no other).
fn table_advance(c: char) -> f32 {
    let tsv = std::fs::read_to_string(root().join("crates/ibis-office-render/data/fallback-widths/lucida_sans_unicode_advance.tsv")).unwrap();
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.starts_with('@')) {
        let mut cells = line.split('\t');
        let head = cells.next().unwrap();
        let (a, b) = head.split_once('-').unwrap_or((head, head));
        let (a, b) = (u32::from_str_radix(a, 16).unwrap(), u32::from_str_radix(b, 16).unwrap());
        if (a..=b).contains(&(c as u32)) {
            return cells.next().map_or(2048.0, |v| v.parse().unwrap());
        }
    }
    panic!("{c} is not in the table")
}

fn export() -> Vec<u8> {
    let dir = root().join("target").join("issue400-mac-lucida-sans-unicode");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root().join("test/fixtures/issue400-lucida/lucida-runs.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    std::fs::read(dir.join("lucida-runs.pdf")).unwrap()
}

/// The names (`BaseFont`, without the subset's tag) of the page's fonts.
fn font_names(pdf: &[u8]) -> Vec<String> {
    use ibis_pdf::cos::CosObj;
    let mut file = PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let entry = |file: &mut PdfContainer, dict: &ibis_pdf::cos::CosDict, key: &[u8]| file.deref(dict.get(key).unwrap_or(&CosObj::Null)).unwrap();
    let resources = entry(&mut file, &page, b"Resources").as_dict().cloned().unwrap();
    let fonts = entry(&mut file, &resources, b"Font").as_dict().cloned().unwrap();
    let keys: Vec<Vec<u8>> = fonts.entries().iter().map(|(k, _)| k.clone()).collect();
    keys.iter()
        .filter_map(|k| match entry(&mut file, &fonts, k).as_dict().and_then(|d| d.get(b"BaseFont").cloned()) {
            Some(CosObj::Name(n)) => Some(String::from_utf8_lossy(&n).rsplit('+').next().unwrap().to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_run_in_lucida_sans_unicode_is_drawn_in_lucida_grande_at_windows_advances() {
    let pdf = export();
    let names = font_names(&pdf);
    assert!(names.iter().all(|n| n.starts_with("LucidaGrande")), "the page's fonts: {names:?}");
    let mut file = PdfContainer::from_bytes(pdf).unwrap();
    let chars = interpret::interpret_page_scene(&mut file, 0).unwrap().text_index.chars;
    let x0 = |c: &ibis_pdf::CharBox| c.rect_pt.x0.min(c.rect_pt.x1);
    let mut checked = 0;
    for pair in chars.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        // Characters of one line (the baseline within 1 pt), each at the one before it plus its advance of the table at 12 pt.
        if (a.rect_pt.y0.max(a.rect_pt.y1) - b.rect_pt.y0.max(b.rect_pt.y1)).abs() > 1.0 || a.ch.is_whitespace() {
            continue;
        }
        let want = table_advance(a.ch) / 2048.0 * 12.0;
        assert!((x0(b) - x0(a) - want).abs() < 0.05, "{} advances {:.3} pt, the table's {want:.3}", a.ch, x0(b) - x0(a));
        checked += 1;
    }
    assert_eq!(checked, 24 + 7, "the pairs of the two lines but the one after the space");
}
