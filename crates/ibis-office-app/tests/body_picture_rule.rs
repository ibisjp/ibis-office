// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 T1 and T2 (`tasks/doc/test-design/issue-323-grey-frames.md`): the pictures of a document's body are drawn in one place,
//! `ibis_office_base::body_picture`, which leaves the ones that do not fit the limit of the graphics memory as the grey box with "out of memory" in it. A format asks that module
//! for a picture's element (`body_picture::img`) or paint (`body_picture::paint`, `paint_soft`) and does not call GPUI's `img(...)`, `Window::paint_image*` or make an
//! `ImageSource` itself. What is not a picture of the body (a character of the browser's vertical text, an icon) says so with a `// body-picture-ok: <reason>` comment on its
//! line or the line before.
//!
//! A plain search of the source, as `clock_rule.rs` does for the clock; the code under `tests/` and after a `#[cfg(test)]` is left out.

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            // The code that is not a document viewer: the tools, the phones' platform layers and the examples.
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "body_picture.rs" && name != "tests.rs" {
            out.push(path);
        }
    }
}

fn is_pattern(line: &str) -> bool {
    let code = line.trim_start();
    code.contains("matches!(")
        || code.starts_with("if let")
        || code.contains("let ImageSource")
        || code.contains("let Some(ImageSource")
        || (code.trim_start_matches('|').trim_start().starts_with("ImageSource::") && code.contains("=>"))
        || code.starts_with("Some(ImageSource::") && code.contains("=>") && !code.contains("=> Some(")
}

/// Whether `line` draws a picture of the body by itself.
fn draws_picture(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let bytes = code.as_bytes();
    let bare_img = code.match_indices("img(").any(|(at, _)| at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || matches!(bytes[at - 1], b'_' | b':' | b'.')));
    code.contains("paint_image") || bare_img || (code.contains("ImageSource::") && !is_pattern(code))
}

#[test]
fn the_pictures_of_the_body_are_drawn_by_body_picture_only() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let lines = production(&text);
        for (n, (number, line)) in lines.iter().enumerate() {
            if draws_picture(line) {
                let said = line.contains("body-picture-ok") || (n > 0 && lines[n - 1].1.contains("body-picture-ok"));
                if !said {
                    found.push(format!("{}:{}: {}", file.display(), number, line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "本文の画像を body_picture の外で描いている（ibis_office_base::body_picture の img・paint・paint_soft を通す。本文でないものは `// body-picture-ok: <理由>`）:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_search_finds_them() {
    assert!(draws_picture("    let _ = window.paint_image(a, a, Corners::default(), p, 0, false);"));
    assert!(draws_picture("    let _ = window.paint_image_soft(a, b);"));
    assert!(draws_picture("    .child(img(image).size_full())"));
    assert!(draws_picture("    Some(ImageSource::Render(image))"));
    assert!(!draws_picture("    .child(body_picture::img(image).size_full())"));
    assert!(!draws_picture("    ImageSource::Render(image) => Some((image, kind)),"));
    assert!(!draws_picture("    let x = matches!(&image, ImageSource::Render(d) if d.frame_count() > 1);"));
    assert!(!draws_picture("    // window.paint_image(a, b)"));
}

/// T2: the grey box and its label come from one place: the label is looked up once and the PDF viewer has no grey box of its own.
#[test]
fn the_grey_box_and_its_label_are_in_one_place() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let (mut labels, mut own_box) = (Vec::new(), Vec::new());
    for file in files {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        for (number, line) in production(&text) {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if line.contains("\"image.out-of-memory\"") {
                labels.push(format!("{}:{number}", file.display()));
            }
            if line.contains("fn paint_out_of_memory") || line.contains("PLACEHOLDER_RGBA") || line.contains("fn reload_placeholder") {
                own_box.push(format!("{}:{number}", file.display()));
            }
        }
    }
    assert_eq!(labels.len(), 1, "the label of the grey box is looked up in one place: {labels:?}");
    assert!(own_box.is_empty(), "a format draws a grey box of its own: {own_box:?}");
}

/// T5: the part's entrance does not know the formats: it takes GPUI's pictures, places and the order the pictures are asked for in, and none of a format's own types.
#[test]
fn the_part_knows_no_format() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("ibis-office-base/src/body_picture.rs");
    let text = std::fs::read_to_string(&path).expect("the part");
    let code: String = production(&text).iter().map(|(_, line)| *line).filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    for word in ["PageScene", "Slide", "Sheet", "Presentation", "ibis_doc_model", "ibis_pdf", "ibis_office_docx", "ibis_office_xlsx", "ibis_office_pptx", "ibis_office_render"] {
        assert!(!code.contains(word), "body_picture.rs names {word}: a format's type");
    }
}
