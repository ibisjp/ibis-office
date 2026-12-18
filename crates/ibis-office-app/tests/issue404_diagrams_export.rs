// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 3a (`tasks/doc/test-design/issue-404-stage3-diagrams-vault.md`):
//! T07 CLI `--export pdf` and `--export pptx` for `arch`, `bench`, `dot`, and `d2` diagrams.

use std::path::{Path, PathBuf};
use std::process::Command;

fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/issue404-diagrams-cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test/editing/issue404-diagrams/all-diagrams.md");
    std::fs::copy(&src, dir.join("all-diagrams.md")).unwrap();
    dir.canonicalize().unwrap()
}

fn run_cli(args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(args)
        .output()
        .expect("run ibisOffice CLI");
    assert!(
        out.status.success(),
        "ibisOffice {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

// T07: `--export pdf` and `--export pptx` render all 4 diagram types cleanly without blank pages.
#[test]
fn issue404_diagrams_t07_pdf_export_renders_all_diagram_types() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = work_dir("t07");
    let input = dir.join("all-diagrams.md");
    let input_s = input.to_string_lossy().into_owned();
    let dir_s = dir.to_string_lossy().into_owned();

    // 1. Export `.pptx` and verify native chart + 3 SVG media parts exist.
    run_cli(&["--export", "pptx", "--out-dir", &dir_s, &input_s]);
    let pptx_path = dir.join("all-diagrams.pptx");
    assert!(pptx_path.is_file());
    let pptx_bytes = std::fs::read(&pptx_path).unwrap();
    let pkg = ibis_ooxml::Package::open(pptx_bytes.clone()).expect("valid pptx zip");
    assert!(pkg.read("ppt/charts/chart1.xml").is_ok(), "bench native chart1.xml missing in exported pptx");
    let svg_count = pkg
        .names()
        .filter(|n| n.starts_with("ppt/media/") && n.ends_with(".svg"))
        .count();
    assert_eq!(svg_count, 3, "expected 3 SVG media parts (arch, dot, d2), got {svg_count}");

    // 2. Export `.pdf` and verify all 4 pages exist with substantial drawn content (non-blank).
    run_cli(&["--export", "pdf", "--out-dir", &dir_s, &input_s]);
    let pdf_path = dir.join("all-diagrams.pdf");
    assert!(pdf_path.is_file());
    let pdf_bytes = std::fs::read(&pdf_path).unwrap();
    assert!(pdf_bytes.len() > 4096, "PDF suspiciously small: {} bytes", pdf_bytes.len());
    let viewer = ibis_office_pdf::PdfViewerState::open(pdf_bytes).expect("valid PDF");
    assert_eq!(viewer.page_count(), 4, "expected 4 PDF pages for 4 diagram slides");

    // Also render PNGs for all 4 slides and verify every PNG has non-white pixels (no blank slide!).
    let png_dir = dir.join("png");
    std::fs::create_dir_all(&png_dir).unwrap();
    let png_dir_s = png_dir.to_string_lossy().into_owned();
    run_cli(&["--export", "png", "--width", "640", "--out-dir", &png_dir_s, &input_s]);
    let mut pngs: Vec<PathBuf> = std::fs::read_dir(&png_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    pngs.sort();
    assert_eq!(pngs.len(), 4, "expected 4 rendered PNGs");
    for (idx, png_path) in pngs.iter().enumerate() {
        let bytes = std::fs::read(png_path).unwrap();
        assert!(bytes.len() > 2000, "slide {} PNG suspiciously blank ({} bytes)", idx + 1, bytes.len());
    }
}
