// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0298 T13 (`tasks/doc/test-design/K0298.md`): every road that refused a picture with a side over 16384 px (`image_limit::within`/`bytes_within` as a gate) reads it shrunk
//! instead. The roads the scenarios cannot reach with a sample made here (DocuWorks' scans, DICOM, the Explorer thumbnails, the PDF's redaction) and the rest are listed with the
//! gate they had on 2026-12-23: each gate that is still there carries a `K0298:` note on its line or the three lines above it, saying why it stays (it refuses only a bomb, a size
//! the file cannot fill, or the road shrinks before it). A gate with no note fails.
use std::path::Path;

/// (file, the gate as it was written on 2026-12-23).
const GATES: &[(&str, &str)] = &[
    ("ibis-office-base/src/body_picture.rs", "image_limit::bytes_within(&file.bytes)"),
    ("ibis-office-render/src/preload.rs", "image_limit::bytes_within(&image.bytes)"),
    ("ibis-office-render/src/preload.rs", "image_limit::bytes_within(&bytes)"),
    ("ibis-formats/src/marp/build.rs", "image_limit::bytes_within(data)"),
    ("ibis-vsdx/src/bitmap.rs", "image_limit::within(pixels_x, pixels_y)"),
    ("ibis-xps/src/lib.rs", "image_limit::within(w, h)"),
    ("ibis-ofd/src/lib.rs", "image_limit::within(w, h)"),
    ("ibis-xdw-read/src/scan.rs", "image_limit::within(width, height)"),
    ("ibis-formats/src/dicom.rs", "image_limit::within(width, height)"),
    ("ibis-office-shellext/src/render.rs", "image_limit::within(w, h)"),
    ("ibis-pdf/src/redaction/image.rs", "fn check_image_limit"),
    ("ibis-pixels/src/lib.rs", "image_limit::within(w, h)"),
    ("ibis-pixels/src/lib.rs", "image_limit::bytes_within(bytes)"),
];

#[test]
fn t13_every_gate_of_the_limit_reads_shrunk_or_says_why_it_stays() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut bare = Vec::new();
    for (file, gate) in GATES {
        let src = std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let code = src.split("#[cfg(test)]").next().unwrap_or(&src);
        let lines: Vec<&str> = code.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            if line.contains(gate) && !lines[n.saturating_sub(3)..=n].iter().any(|l| l.contains("K0298:")) {
                bare.push(format!("{file}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(bare.is_empty(), "gates that still refuse a picture over 16384 px with no K0298 note ({}):\n{}", bare.len(), bare.join("\n"));
}
