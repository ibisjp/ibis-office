// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #358 (design: `tasks/doc/test-design/issue-358.md`): a slide's PNG is its size in inches times the resolution, not 1920 pixels wide. T4, T11, T12, T18.

use std::path::Path;
use std::process::Command;

fn png_size(dir: &Path) -> (u32, u32) {
    let file = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png")).expect("a PNG was written");
    let bytes = std::fs::read(file).unwrap();
    let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

fn export(name: &str, extra: &[&str]) -> (u32, u32) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue358-export").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "png", "--range", "1", "--out-dir"]).arg(&dir).args(extra).arg(root.join("test/editing/k0129-pptx-rtl-table-0.pptx")).output().expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    png_size(&dir)
}

fn slide_inches() -> (f64, f64) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let presentation = ibis_formats::read(&std::fs::read(root.join("test/editing/k0129-pptx-rtl-table-0.pptx")).unwrap()).unwrap();
    (presentation.slide_size.width as f64 / 914_400.0, presentation.slide_size.height as f64 / 914_400.0)
}

/// T12: `--dpi 96` is the slide's size in inches times 96, each rounded; a portrait or a landscape page keeps its way round (T18).
#[test]
fn issue358_cli_dpi_is_the_size_in_inches_times_it() {
    let (w, h) = slide_inches();
    for dpi in [96u32, 150] {
        let (pw, ph) = export(&format!("dpi{dpi}"), &["--dpi", &dpi.to_string()]);
        assert_eq!((pw, ph), ((w * dpi as f64).round() as u32, (h * dpi as f64).round() as u32), "at {dpi} dpi");
        assert_eq!(pw > ph, w > h, "the way round");
    }
}

/// T12: `--width` is the width, the height follows the shape of the page, and it wins over `--dpi`.
#[test]
fn issue358_cli_explicit_width_wins() {
    let (w, h) = slide_inches();
    let (pw, ph) = export("width", &["--width", "1000", "--dpi", "96"]);
    assert_eq!(pw, 1000);
    assert!((ph as f64 - 1000.0 * h / w).abs() <= 1.0, "the height {ph} follows the shape");
}

/// T11: with neither, the resolution of the settings (400 dpi unless the user changed it) decides, not 1920 pixels.
#[test]
fn issue358_cli_png_is_not_1920_wide_by_default() {
    let (w, _) = slide_inches();
    let (pw, _) = export("default", &[]);
    let dpi = (pw as f64 / w).round();
    assert!(!((pw == 1920) && dpi != 1920.0 / w.round()), "the width {pw} is the page's inches times the resolution");
    assert!((pw as f64 - w * dpi).abs() <= 1.0 && dpi >= 1.0);
}

/// T17: the PNG says its resolution as PowerPoint's does (`pHYs`, pixels per metre, the whole number below dpi / 0.0254): 96 dpi is 3779.
#[test]
fn issue358_png_phys_matches_dpi() {
    for (dpi, per_metre) in [(96u32, 3779u32), (400, 15748), (150, 5905)] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/issue358-export").join(format!("phys{dpi}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "png", "--range", "1", "--dpi", &dpi.to_string(), "--out-dir"]).arg(&dir).arg(root.join("test/editing/k0129-pptx-rtl-table-0.pptx")).output().unwrap();
        assert!(done.status.success());
        let file = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png")).unwrap();
        let bytes = std::fs::read(file).unwrap();
        assert_eq!(&bytes[33 + 4..33 + 8], b"pHYs");
        let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
        assert_eq!((at(33 + 8), at(33 + 12), bytes[33 + 16]), (per_metre, per_metre, 1), "at {dpi} dpi");
    }
}

fn export_file(name: &str, file: &str, extra: &[&str]) -> (u32, u32) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue358-export").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "png", "--range", "1", "--out-dir"]).arg(&dir).args(extra).arg(root.join(file)).output().expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    png_size(&dir)
}

/// T15: a document's PNG is its page's inches times the resolution (the page of `autospace-letters.docx` is 11900 x 16840 twips: 793 x 1123 at 96 dpi, 1983 x 2807 at 240), not 1920 pixels wide.
#[test]
fn issue358_docx_png_size() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    for (dpi, w, h) in [(96u32, 793u32, 1123u32), (240, 1983, 2807)] {
        let size = export_file(&format!("docx{dpi}"), "test/editing/autospace-letters.docx", &["--dpi", &dpi.to_string()]);
        assert_eq!(size, (w, h), "at {dpi} dpi");
    }
}

/// T16: a worksheet's PNG is the area it shows (the used cells) in inches times the resolution: the same area at twice the resolution is twice as many pixels (each side rounded), not 1920 wide.
#[test]
fn issue358_xlsx_png_size() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    let (w96, h96) = export_file("xlsx96", "test/editing/dup-row-height.xlsx", &["--dpi", "96"]);
    let (w192, h192) = export_file("xlsx192", "test/editing/dup-row-height.xlsx", &["--dpi", "192"]);
    assert!(w192.abs_diff(w96 * 2) <= 1 && h192.abs_diff(h96 * 2) <= 1, "{w96}x{h96} at 96 dpi, {w192}x{h192} at 192 dpi");
    assert!(w96 != 1920 && w96 < 1000);
}
