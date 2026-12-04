// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (a), the rule of the first decode: a picture of a document's body is decoded in one place, `ibis_office_render::preload` (and `shrink_decode`, which it calls), at the size it
//! is shown at (`preload::shown_hints` reads every format's model for the size at 100 % zoom; a draw that asks for more says so by `note_shown`). A format does not decode a body
//! picture on its own (`image::load_from_memory`, `ImageReader`, `to_image_data`, `RenderImage::new`): it asks `Resources::picture` and draws what `body_picture` gives.
//!
//! A plain search of the source, as `body_picture_rule.rs` does; the code under `tests/` and after a `#[cfg(test)]` is left out. A place that decodes something that is not a body picture,
//! or a body picture that is not yet decoded in the one place, is in `ALLOWED` with the reason; a new one is not allowed without a line there (or `// decode-ok: <reason>` on its line or the
//! line before). (The search stops at the first `#[cfg(test)]` of a file, as `body_picture_rule.rs` does: `ibis-office-pdf/src/cache.rs` has its `RenderImage::new` after one, so it is not seen; the
//! fixed-layout viewers are to move to the one place: #323 section 10, T74.)

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

/// The files that decode an image, with why that is not the first decode of a body picture. The ones marked TODO are body pictures of the fixed-layout and markdown viewers, which
/// decode at their own size in their own cache and draw through `body_picture` (the grey box tests T13 to T19 hold the limit): to be moved to the one place.
const ALLOWED: &[(&str, &str)] = &[
    ("ibis-office-render/src/preload.rs", "the one place: the first decode of the body's pictures, at the size shown"),
    ("ibis-office-base/src/body_picture.rs", "the one place that makes a picture of the body from decoded pixels (the fixed-layout viewers' bitmaps, at the size the page shows them: `picture_from_rgba`), and the grey box"),
    ("ibis-office-render/src/blur_shadow.rs", "a generated mask, not a picture of the document"),
    ("ibis-office-render/src/browser_raster.rs", "the browser's rasterizer (no threads: the one place's job there, `decoded_here`)"),
    ("ibis-office-render/src/media_web.rs", "a video's frame in the browser"),
    ("ibis-xps/src/lib.rs", "the XPS reader decodes the file's bitmap to pixels for the page scene (CPU, transient); the texture is made by body_picture::picture_from_rgba at the size the page shows"),
    ("ibis-ofd/src/lib.rs", "the OFD reader decodes the file's bitmap to pixels for the page scene (as the XPS reader); the texture is made at the size shown"),
    ("ibis-xdw-read/src/scan.rs", "DocuWorks' scanned page: the reader decodes its bitmap to pixels for the page scene; the texture is made at the size shown"),
    ("ibis-vsdx/src/bitmap.rs", "Visio's bitmap: the reader decodes it to pixels for the page scene; the texture is made at the size shown"),
    ("ibis-formats/src/hangul_structure.rs", "a test helper of the structure reader"),
    ("ibis-office-shell/src/shape_items.rs", "the shape insertion's thumbnail (not the body)"),
    ("ibis-office-shell/src/compress.rs", "the picture compression's re-encoding of a file's pictures (not drawing)"),
    ("ibis-office-shell/src/file_actions.rs", "the Windows/Mac file icon of a recent file (not the body)"),
    ("ibis-office-shell/src/native_shape_clipboard.rs", "the clipboard's picture (not the body)"),
    ("ibis-office-shell/src/linux_desktop.rs", "the desktop icon (not the body)"),
    ("ibis-office-shellext/src/render.rs", "the Explorer's thumbnail and preview handler (not the app's window)"),
    ("ibis-imgdiff", "the comparison tools"),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// Whether `line` decodes an image by itself.
fn decodes_image(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    ["image::load_from_memory", "image::load(", "image::open(", "ImageReader", "RenderImage::new(", "to_image_data(", "to_releasable_image_data("].iter().any(|word| code.contains(word))
}

fn allowed(path: &Path) -> bool {
    let name = path.to_string_lossy().replace('\\', "/");
    ALLOWED.iter().any(|(suffix, _)| name.contains(suffix))
}

#[test]
fn the_pictures_of_the_body_are_decoded_in_one_place() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files {
        if allowed(&file) {
            continue;
        }
        let bytes = std::fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let lines = production(&text);
        for (n, (number, line)) in lines.iter().enumerate() {
            if decodes_image(line) {
                let said = line.contains("decode-ok") || (n > 0 && lines[n - 1].1.contains("decode-ok"));
                if !said {
                    found.push(format!("{}:{}: {}", file.display(), number, line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "a picture is decoded outside the one place (`ibis_office_render::preload`, which decodes at the size shown). Ask `Resources::picture`; a place that is not a body picture goes in ALLOWED with its reason, or says `// decode-ok: <reason>`:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_allowed_files_decode_something() {
    // A file that is allowed but no longer decodes anything is taken out of the list (the list stays as short as the truth).
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let mut stale = Vec::new();
    for (suffix, _) in ALLOWED {
        let mut hit = false;
        let mut exists = false;
        for file in files.iter().filter(|f| f.to_string_lossy().replace('\\', "/").contains(suffix)) {
            exists = true;
            let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
            if production(&text).iter().any(|(_, line)| decodes_image(line)) {
                hit = true;
            }
        }
        // (The comparison tools are examples and binaries: not all are walked.)
        if *suffix != "ibis-imgdiff" && (!exists || !hit) {
            stale.push(*suffix);
        }
    }
    assert!(stale.is_empty(), "files in ALLOWED that decode nothing (or do not exist): {stale:?}");
}

#[test]
fn the_search_finds_them() {
    assert!(decodes_image("    let img = image::load_from_memory(&bytes).unwrap();"));
    assert!(decodes_image("    Arc::new(RenderImage::new([frame]))"));
    assert!(decodes_image("    let r = ImageReader::with_format(c, f);"));
    assert!(decodes_image("    image.to_image_data(renderer)"));
    assert!(!decodes_image("    // image::load_from_memory(&bytes)"));
    assert!(!decodes_image("    let size = header_size(bytes);"));
}
