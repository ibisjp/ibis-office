// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0231 T04: PDF export relative positions of twoCellAnchor shapes vs oneCellAnchor background image
//! match Windows Excel 365 PDF (M2) within 1.0 pt.
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::DisplayCmd;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn k0231_pdf_shape_relative_to_image_matches_excel() {
    let src = root().join("test/editing/k0231-shape-on-image.xlsx");
    let out_dir = root().join("target/k0231-pdf-test");
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();

    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "pdf", "--slides", "1", "--out-dir"])
        .arg(&out_dir)
        .arg(&src)
        .output()
        .expect("run ibisOffice --export pdf");
    assert!(
        done.status.success(),
        "ibisOffice --export pdf failed: {}",
        String::from_utf8_lossy(&done.stderr)
    );

    let pdf_path = out_dir.join("k0231-shape-on-image.pdf");
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(&pdf_path).expect("read exported pdf"))
        .expect("open exported pdf");

    // Collect every red-stroked shape's (dx, dy, w, h) relative to the page's background image origin.
    let mut found: Vec<(f32, f32, f32, f32)> = Vec::new();
    for page_idx in 0..doc.page_count() {
        let scene = doc.page_scene(page_idx).expect("page scene");
        let img_origin = scene.display_list.iter().find_map(|cmd| match cmd {
            DisplayCmd::DrawImage { bounds, .. }
                if (bounds.x1 - bounds.x0) > 500.0 && (bounds.y1 - bounds.y0) > 300.0 =>
            {
                Some((bounds.x0, bounds.y0))
            }
            _ => None,
        });
        let Some((ix, iy)) = img_origin else { continue };
        for cmd in &scene.display_list {
            if let DisplayCmd::DrawPath {
                bounds,
                stroke_rgba: Some(rgba),
                ..
            } = cmd
            {
                let (w, h) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
                if rgba[0] > 200 && rgba[1] < 50 && rgba[2] < 50 && w > 30.0 && h > 10.0 {
                    found.push((bounds.x0 - ix, bounds.y0 - iy, w, h));
                }
            }
        }
    }

    // M2 Windows Excel 365 PDF truth (k0231-shape-on-image-main-100.pdf, relative to BgImage):
    let expected: &[(&str, (f32, f32, f32, f32))] = &[
        ("RedA", (22.62, 95.63, 93.38, 18.29)),
        ("Note21", (155.28, 423.36, 232.92, 40.32)),
        ("RedB", (1196.50, 162.96, 134.34, 18.14)),
        ("RedC", (1196.14, 232.80, 214.17, 18.29)),
    ];
    for &(name, (ex, ey, ew, eh)) in expected {
        let best = found
            .iter()
            .min_by(|a, b| {
                let da = (a.0 - ex).abs() + (a.1 - ey).abs();
                let db = (b.0 - ex).abs() + (b.1 - ey).abs();
                da.total_cmp(&db)
            })
            .unwrap_or_else(|| panic!("T04: no red shape found in PDF (found={found:?})"));
        assert!(
            (best.0 - ex).abs() <= 1.0
                && (best.1 - ey).abs() <= 1.0
                && (best.2 - ew).abs() <= 1.0
                && (best.3 - eh).abs() <= 1.0,
            "T04 {name}: PDF got ({:.2}, {:.2}, {:.2}, {:.2}) pt, Excel PDF ({ex:.2}, {ey:.2}, {ew:.2}, {eh:.2}) pt (all found={found:?})",
            best.0,
            best.1,
            best.2,
            best.3
        );
    }
}
