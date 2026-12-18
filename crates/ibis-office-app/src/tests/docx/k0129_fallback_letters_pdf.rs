// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129: the letters a typeface lacks (Arabic, Hebrew, Thai, Hindi and Japanese words set in Times New Roman, bold, italic and both) are drawn with the face the system laid them out with. Its
//! glyph numbers were taken for another face's, now and then, so the PDF of one document was not the same each time (Thai letters came out as "Ćć"). The glyphs themselves are looked at in the
//! fork's tests (`direct_write::tests::k0129_*`).
use crate::export::{Format, Options, export};

fn pdf(file: &str, dir: &str, name: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join("test/editing").join(file)).expect("the file");
    let presentation = ibis_formats::read(&data).expect("a document");
    let out_dir = crate::test_support::private_dir(dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(file.into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
        markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF")
}

#[test]
fn k0129_ten_pdfs_of_a_document_are_the_same() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    for file in ["k0129-cs-runs.docx", "k0129-rtl-bold.docx"] {
        let pdfs: Vec<Vec<u8>> = (0..10).map(|n| pdf(file, "k0129_fallback_letters", &format!("{n}-{file}"))).collect();
        for (n, pdf) in pdfs.iter().enumerate() {
            assert!(*pdf == pdfs[0], "{file}: the PDF {n} differs from the first ({} and {} bytes)", pdf.len(), pdfs[0].len());
        }
    }
}
