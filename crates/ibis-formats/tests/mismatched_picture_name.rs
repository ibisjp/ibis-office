// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! #306: a picture part named `image1.jpg` (content type image/jpeg) that holds PNG bytes is a PNG, as PowerPoint, Word and Excel read it:
//! the format is told by the first bytes, not by the name or the content type. Opening and saving does not rename or change the part.

use ibis_doc_model::MediaFormat;
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};
use std::sync::Arc;

/// `file` with each PNG part of `media_dir` named `.jpg` (the relationships follow, and the content types have a default for `jpg`).
fn png_parts_named_jpg(file: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../").join(file);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let archive = Archive::new(Arc::from(bytes)).unwrap();
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let mut data = archive.read(entry).unwrap();
        let is_png_part = entry.name.contains("/media/") && entry.name.to_ascii_lowercase().ends_with(".png");
        if entry.name.ends_with(".rels") {
            data = String::from_utf8_lossy(&data).replace(".png\"", ".jpg\"").into_bytes();
        }
        if entry.name == "[Content_Types].xml" {
            let text = String::from_utf8_lossy(&data).into_owned();
            if !text.contains("Extension=\"jpg\"") {
                data = text.replacen("<Default ", "<Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default ", 1).into_bytes();
            }
        }
        let name = if is_png_part { entry.name[..entry.name.len() - 4].to_string() + ".jpg" } else { entry.name.clone() };
        writer.add(&name, EntryMeta::new(), &data).unwrap();
    }
    writer.finish().unwrap()
}

fn png_count(presentation: &ibis_doc_model::Presentation) -> usize {
    presentation.media.iter().filter(|m| m.format == MediaFormat::Png).count()
}

#[test]
fn the_format_of_a_picture_is_what_its_first_bytes_show() {
    if !fixtures_present() { return; }
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    assert_eq!(MediaFormat::of("ppt/media/image1.jpg", png), MediaFormat::Png);
    assert_eq!(MediaFormat::of("ppt/media/image1.png", b"\xff\xd8\xff\xe0"), MediaFormat::Jpeg);
    assert_eq!(MediaFormat::of("word/media/x.tmp", png), MediaFormat::Png);
    // No magic number to go by: the name says.
    assert_eq!(MediaFormat::of("ppt/media/image1.svg", b"<svg/>"), MediaFormat::Svg);
    assert_eq!(MediaFormat::of("ppt/media/clip.mp4", png), MediaFormat::Mp4);
    assert_eq!(MediaFormat::of("ppt/media/image1.jpg", b"not a picture"), MediaFormat::Jpeg);
}

#[test]
fn a_png_in_a_jpg_part_is_a_png_in_pptx_docx_and_xlsx_and_saves_as_it_was() {
    if !fixtures_present() { return; }
    for file in ["test/editing/k0066-emoji.pptx", "test/editing/autospace-letters.docx", "test/editing/xlsx-cell-images-excel.xlsx"] {
        let original = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../").join(file)).unwrap();
        let before = png_count(&ibis_formats::open(original).unwrap().presentation);
        assert!(before > 0, "{file} has a PNG picture");
        let renamed = png_parts_named_jpg(file);
        let opened = ibis_formats::open(renamed.clone()).unwrap();
        assert_eq!(png_count(&opened.presentation), before, "{file}: the pictures are PNG whatever the part is called");
        assert!(!opened.presentation.media.iter().any(|m| m.format == MediaFormat::Jpeg), "{file}: none is taken for a JPEG");
        // Saved without a change: the same parts, the same bytes (the format is not rewritten).
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
        let (a, b) = (Archive::new(Arc::from(renamed)).unwrap(), Archive::new(Arc::from(saved)).unwrap());
        for entry in a.entries().iter().filter(|e| e.name.ends_with(".jpg")) {
            let same = b.entries().iter().find(|e| e.name == entry.name).unwrap_or_else(|| panic!("{file}: {} is still there", entry.name));
            assert_eq!(b.read(same).unwrap(), a.read(entry).unwrap(), "{file}: {} is as it was", entry.name);
        }
    }
}

/// Writes the renamed files for the PDF comparison with the desktop Office (`cargo test ... -- --ignored`; the files are in target/mismatch306/).
#[test]
#[ignore]
fn write_the_renamed_files() {
    if !fixtures_present() { return; }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mismatch306");
    for (kind, file) in [("pptx", "test/editing/k0066-emoji.pptx"), ("docx", "test/editing/autospace-letters.docx"), ("xlsx", "test/editing/xlsx-cell-images-excel.xlsx")] {
        let dir = out.join(kind);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("renamed.{kind}")), png_parts_named_jpg(file)).unwrap();
        std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../").join(file), dir.join(format!("original.{kind}"))).unwrap();
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
