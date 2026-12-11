// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! image-limit L02 and L04 (`tasks/doc/test-design/image-limit-per-side.md`): the size limit of a picture is one function (`ibis_formats::image_limit`), judged per side with no
//! product, and every file of the workspace that decodes a picture either asks it or is on the list of the roads that wait for the user's decision (section 9 of the design). A
//! new caller that is on neither list fails this test.
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !matches!(path.file_name().and_then(|n| n.to_str()), Some("tests" | "target" | "forks")) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The code of a file before its test module, with line comments taken off.
fn code_of(path: &Path) -> String {
    let src = std::fs::read_to_string(path).unwrap();
    let src = src.split("#[cfg(test)]").next().unwrap().split("#[cfg(all(test").next().unwrap().to_string();
    src.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n")
}

/// L02: the judgement compares the sides one by one; there is no area constant and no product in it.
#[test]
fn l02_the_limit_has_no_area() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let limit = code_of(&root.join("../ibis-ooxml/src/image_limit.rs"));
    let within = limit.split("pub fn within").nth(1).unwrap().split("\n}").next().unwrap();
    assert!(!within.contains('*'), "within() has no product: {within}");
    assert!(within.contains("MAX_SIDE"));
    let mut files = Vec::new();
    rust_files(&root.join(".."), &mut files);
    for f in &files {
        let code = code_of(f);
        if f.ends_with("ibis-xdw-read/src/scan.rs") {
            continue; // its own limit (4096 x 4096) waits for the user's decision (design 9.3)
        }
        assert!(!code.contains("MAX_IMAGE_PIXELS"), "{}: the area limit is gone", f.display());
    }
}

/// The roads that decode a picture and do not ask `image_limit` yet: each waits for a decision of the user (design section 9) or for a layering decision (the crate cannot
/// reach `ibis-formats`), with the reason.
const WAITING: &[(&str, &str)] = &[
    ("ibis-formats/src/hwpx.rs", "decodes a picture of a HWPX; the budget (9.1) decides"),
    ("ibis-office-shell/src/font_preview.rs", "decodes BMPs the app itself made (font previews), not an input"),
    ("ibis-office-shell/src/linux_desktop.rs", "decodes the app's own PNG icon"),
    ("ibis-office-pdf/src/markdown.rs", "decodes the app's own PNG (the code is inside a test or an export of the app's pages)"),
    ("ibis-office-render/src/cmyk_jpeg.rs", "the CMYK decoder itself; its one caller (`preload::cmyk_jpeg_as_png`) asks `image_limit` first"),
    ("j2k-rs/src/decode.rs", "the JPEG 2000 decoder itself; its caller (dicom.rs) asks `pixels_within` (image_limit) first"),
    ("ibis-office-shell/src/file_actions.rs", "puts the app's own exported page images together as a GIF, not an input"),
    ("ibis-imgdiff/src/grid_main.rs", "a development tool for comparing images"),
    ("ibis-imgdiff/src/sidebyside_main.rs", "a development tool"),
    ("ibis-imgdiff/src/main.rs", "a development tool"),
    ("ibis-imgdiff/examples/crop_compare.rs", "a development tool"),
    ("ibis-imgdiff/examples/page_ink.rs", "a development tool"),
    ("ibis-imgdiff/examples/side_by_side.rs", "a development tool"),
    ("ibis-imgdiff/examples/inspect_crop.rs", "a development tool"),
    ("ibis-emf/src/emf/plus.rs", "reads a size only, from a header"),
    ("ibis-formats/src/markdown.rs", "reads a size only, from a header"),
];

/// L04: a file that calls a decoder either contains `image_limit` or is on `WAITING`.
#[test]
fn l04_every_decoding_file_asks_the_one_limit_or_waits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let decoders = [
        "load_from_memory",
        "image::open(",
        "to_releasable_image_data",
        "to_image_data",
        "jpeg_decoder::Decoder",
        "png::Decoder",
        "zune_jpeg",
        "GifDecoder",
        "ImageReader",
        ".decode()",
    ];
    let mut unknown = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel.ends_with("ibis-ooxml/src/image_limit.rs") || rel.ends_with("ibis-formats/src/image_limit.rs") {
            continue;
        }
        let code = code_of(f);
        if !decoders.iter().any(|d| code.contains(d)) {
            continue;
        }
        if code.contains("image_limit") || WAITING.iter().any(|(p, _)| rel == *p) {
            continue;
        }
        unknown.push(rel);
    }
    assert!(unknown.is_empty(), "files that decode a picture without the one limit (ask `image_limit`, or add to WAITING with a reason): {unknown:?}");
}
