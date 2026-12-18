// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0259 T06: PDF export of `k0259-red-rect-margin.xlsx` (`defaultRowHeight="20.1" customHeight="1"`,
//! `zoomScale="95"`) matches Windows Excel 365 M2 PDF truth within 1.0 pt, proving `zoomScale="95"`
//! does not contaminate PDF export.
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::DisplayCmd;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn k0259_pdf_red_rect_matches_excel_at_20_1_pt() {
    let src = root().join("test/editing/k0259-red-rect-margin.xlsx");
    let out_dir = root().join("target/k0259-pdf-test");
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

    let pdf_path = out_dir.join("k0259-red-rect-margin.pdf");
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(&pdf_path).expect("read exported pdf"))
        .expect("open exported pdf");

    let mut found: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut img_heights: Vec<f32> = Vec::new();
    for page_idx in 0..doc.page_count() {
        let scene = doc.page_scene(page_idx).expect("page scene");
        let img_bounds = scene.display_list.iter().find_map(|cmd| match cmd {
            DisplayCmd::DrawImage { bounds, .. }
                if (bounds.x1 - bounds.x0) > 500.0 && (bounds.y1 - bounds.y0) > 300.0 =>
            {
                Some(*bounds)
            }
            _ => None,
        });
        let Some(ib) = img_bounds else { continue };
        img_heights.push(ib.y1 - ib.y0);
        for cmd in &scene.display_list {
            if let DisplayCmd::DrawPath {
                bounds,
                stroke_rgba: Some(rgba),
                ..
            } = cmd
            {
                let (w, h) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
                if rgba[0] > 200 && rgba[1] < 50 && rgba[2] < 50 && w > 30.0 && h > 10.0 {
                    found.push((bounds.x0 - ib.x0, bounds.y0 - ib.y0, w, h));
                }
            }
        }
    }

    // BgImage height must stay 738 pt (100% print scale), NOT scaled by sheetView/@zoomScale="95" (~701 pt).
    assert!(
        img_heights.iter().any(|&h| (h - 738.07).abs() <= 1.0),
        "T06: BgImage PDF height contaminated by zoomScale=95: got {img_heights:?} (expected ~738.07 pt)"
    );

    // M2 Windows Excel 365 PDF truth (m2_excel_h20.10_z95.pdf, relative to BgImage origin):
    let expected: &[(&str, (f32, f32, f32, f32))] = &[
        ("Red4", (93.360, 86.245, 170.880, 17.930)),
        ("Red8", (1155.690, 166.885, 134.470, 17.930)),
        ("Red11", (1155.420, 239.125, 214.180, 18.280)),
        ("Red21", (322.370, 428.965, 170.880, 17.930)),
    ];
    for &(name, (ex, ey, ew, eh)) in expected {
        let best = found
            .iter()
            .min_by(|a, b| {
                let da = (a.0 - ex).abs() + (a.1 - ey).abs();
                let db = (b.0 - ex).abs() + (b.1 - ey).abs();
                da.total_cmp(&db)
            })
            .unwrap_or_else(|| panic!("T06: no red shape found in PDF (found={found:?})"));
        assert!(
            (best.0 - ex).abs() <= 1.0
                && (best.1 - ey).abs() <= 1.0
                && (best.2 - ew).abs() <= 1.0
                && (best.3 - eh).abs() <= 1.0,
            "T06 {name}: PDF got ({:.3}, {:.3}, {:.3}, {:.3}) pt, Excel PDF ({ex:.3}, {ey:.3}, {ew:.3}, {eh:.3}) pt",
            best.0,
            best.1,
            best.2,
            best.3
        );
    }
}
