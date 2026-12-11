// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A PDF pasted as a picture (`svg::picture_svg`, which the shell's `pdf_picture` is given): the same interpreter as the viewer and the exports
//! (#362 T54), and the PDFs Office for Mac puts on the pasteboard (moved here from the shell's own PDF reader, which is gone).

use ibis_office_pdf::svg::picture_svg;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// T54: the reporter's file (`test/github-issue/362/`, not committed) pasted as a picture draws as many glyphs as the viewer's page: every kanji of
/// the four lines (the font is not embedded: the stand-in CJK font), and the Latin of the title.
#[test]
fn t54_the_reported_file_as_a_picture_is_the_viewers_page() {
    let Ok(pdf) = std::fs::read(root().join("test/github-issue/362/common-kanji-non-embedded.pdf")) else {
        eprintln!("the reported file is not there, skipped");
        return;
    };
    if ibis_office_pdf::cjk_fallback::provided(&ibis_pdf::cjk_font::CjkFontQuery {
        collection: ibis_pdf::cjk_font::CjkCollection::Japan1,
        serif: true,
        bold: false,
        italic: false,
        name: String::new(),
        vertical: false,
    })
    .is_none()
    {
        eprintln!("no Japanese font on this PC, skipped");
        return;
    }
    let svg = picture_svg(&pdf).expect("an SVG");
    let mut viewer = ibis_office_pdf::PdfViewerState::open(pdf).unwrap();
    let scene = viewer.page_scene(0).unwrap();
    let outlines = scene.display_list.iter().filter(|c| matches!(c, ibis_pdf::DisplayCmd::DrawPath { fill_rgba: Some(_), commands, .. } if !commands.is_empty())).count();
    let kanji = scene.text_index.chars.iter().filter(|c| !c.ch.is_ascii() && !c.ch.is_whitespace()).count();
    assert!(kanji >= 36 && outlines >= kanji, "{kanji} kanji, {outlines} outlines");
    assert_eq!(svg.matches("<path").count(), outlines, "the picture draws the viewer's outlines");
}

/// The PDF Office for Mac put on the pasteboard for a copied drawing (a freeform) reads into an SVG whose path is the drawing.
#[test]
fn the_pdf_of_a_copied_drawing_is_read() {
    let Some(pdf) = ibis_doc_model::test_fixture::bytes("editing/mac-office-shape.pdf") else { return };
    let svg = picture_svg(&pdf).expect("svg");
    assert!(svg.contains("<path") && svg.contains("fill=\"#"), "{svg}");
}

/// The PDF Excel for Mac puts on the pasteboard for a copied range (a TrueType subset, WinAnsi): its text is read as glyph outlines.
/// The file is in test/github-issue/83 (not committed); the test is skipped where it is not.
#[test]
fn the_pdf_of_copied_cells_is_read() {
    for file in ["excel-mac-copy.pdf", "copyAsFigure/0-com.adobe.pdf.bin"] {
        let Ok(pdf) = std::fs::read(root().join("test/github-issue/83").join(file)) else { continue };
        let svg = picture_svg(&pdf).expect("svg");
        // The lines of the cells and the glyphs of "A", "B", "1,000", "2,000".
        assert!(svg.matches("<path").count() > 10, "{file}: {svg}");
    }
}

/// T54's rule: no reader of PDF pages but `ibis-pdf`'s. A file outside it that matches a content stream's text operator (`Tj` as a pattern) is a
/// second reader of the page (the shell had one: it drew no text of a font the PDF does not embed). Writers of PDFs (`Tj` in what they write) are
/// not matched.
#[test]
fn t54_one_reader_of_pdf_pages() {
    let crates = root().join("crates");
    let mut stack = vec![crates];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "target" && name != "ibis-pdf" {
                    stack.push(p);
                }
            } else if name.ends_with(".rs") && p != std::path::Path::new(file!()) && !p.ends_with("tests/picture_svg.rs") {
                let t = std::fs::read_to_string(&p).unwrap();
                let reads = ["\"Tj\" =>", "\"Tj\" |", "b\"Tj\" =>", "b\"Tj\" |", "\"TJ\" =>", "b\"TJ\" =>"].iter().any(|k| t.contains(k));
                if reads {
                    found.push(p.display().to_string());
                }
            }
        }
    }
    assert!(found.is_empty(), "PDF pages read outside ibis-pdf: {found:?}");
}
