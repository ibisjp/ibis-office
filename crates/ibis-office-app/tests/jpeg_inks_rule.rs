// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #450, the rule (D2 of `tasks/doc/test-design/issue-450.md`): a JPEG may hold CMYK inks, and the `image` crate and GPUI make plain colours of them (full cyan (0, 255, 255)).
//! A picture of a document becomes pixels by `ibis_office_render::cmyk_jpeg` (`jpeg_pixels`, `as_png`) or the preloader, which calls it. A place that decodes with the `image` crate (or a JPEG
//! decoder) a picture that can be a JPEG is in `ALLOWED` with the reason, or has `// jpeg-ok: <reason>` on its line or the line before. (That the pictures put in after a file was opened have one
//! way in needs no rule here: `Resources` keeps `images` to itself.)

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

/// The files that may decode a JPEG on their own, and why its inks do not matter there.
const ALLOWED: &[(&str, &str)] = &[
    ("ibis-office-render/src/cmyk_jpeg.rs", "the one place"),
    ("ibis-pixels/src/lib.rs", "the shrinking decoders under the one place: the preloader takes a CMYK JPEG out before them"),
    ("ibis-vsdx/src/bitmap.rs", "the size only: the picture is kept as its file and drawn by the one place"),
    ("ibis-formats/src/wpd.rs", "WordPerfect's embedded raster, made a PNG as it is read (#377)"),
    ("ibis-formats/src/hangul_structure.rs", "the HWP reader's fitting of a picture"),
    ("ibis-office-shell/src/file_actions.rs", "the program's own frames, for a GIF"),
    ("ibis-imgdiff", "the comparison tools"),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "benches"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// Whether `line` decodes a picture that can be a JPEG (one said to be of another kind on the line is not).
fn can_decode_a_jpeg(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let decodes = ["image::load_from_memory", "image::open(", "JpegDecoder::new", "jpeg_decoder::Decoder::new"].iter().any(|word| code.contains(word))
        || (code.contains("ImageReader::") && !code.contains("into_dimensions") && !code.starts_with("use "));
    decodes && !["Png", "Tiff", "Bmp", "Gif", "WebP"].iter().any(|kind| code.contains(&format!("ImageFormat::{kind})")))
}

fn name_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn a_jpeg_of_a_document_is_decoded_where_its_inks_are_known() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("crates");
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files", files.len());
    let mut found = Vec::new();
    let mut used = vec![false; ALLOWED.len()];
    for file in files {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        let lines = production(&text);
        // (A reader asked for the size only, on this line or the next, decodes nothing. One kept in a closure is asked again for the pixels.)
        let size_only = |n: usize| lines[n].1.contains("ImageReader::") && !lines[n].1.contains("|| ") && lines.get(n + 1).is_some_and(|l| l.1.contains("into_dimensions"));
        let hits: Vec<usize> = (0..lines.len()).filter(|&n| can_decode_a_jpeg(lines[n].1) && !size_only(n)).collect();
        if hits.is_empty() {
            continue;
        }
        let name = name_of(&file);
        if let Some(i) = ALLOWED.iter().position(|(place, _)| name.contains(place)) {
            used[i] = true;
            continue;
        }
        for n in hits {
            let said = lines[n].1.contains("jpeg-ok:") || (n > 0 && lines[n - 1].1.contains("jpeg-ok:"));
            if !said {
                found.push(format!("{name}:{}: {}", lines[n].0, lines[n].1.trim()));
            }
        }
    }
    assert!(found.is_empty(), "a JPEG is decoded where CMYK inks become plain colours (#450). Use `ibis_office_render::cmyk_jpeg::jpeg_pixels`, or say why not (`// jpeg-ok: <reason>`):\n{}", found.join("\n"));
    let stale: Vec<&str> = ALLOWED.iter().zip(used).filter(|(_, u)| !u).map(|((place, _), _)| *place).collect();
    assert!(stale.is_empty(), "in ALLOWED but decode nothing: {stale:?}");
}

#[test]
fn the_search_finds_them() {
    assert!(can_decode_a_jpeg("    let i = image::load_from_memory(&b).ok()?;"));
    assert!(can_decode_a_jpeg("    let i = image::load_from_memory_with_format(&b, image::ImageFormat::Jpeg).ok()?;"));
    assert!(can_decode_a_jpeg("    let i = image::load_from_memory_with_format(&b, kind).ok()?;"));
    assert!(!can_decode_a_jpeg("    let i = image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok()?;"));
    assert!(!can_decode_a_jpeg("    // image::load_from_memory(&b)"));
}
