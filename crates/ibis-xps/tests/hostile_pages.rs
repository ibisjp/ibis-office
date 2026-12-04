// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A package whose few hundred bytes of references name millions of pages is refused, and a document or a page named again is read once (#343).
use ibis_ooxml::zip::{EntryMeta, Writer};

/// A package: `documents` references to one document that names `pages` pages, all the same part.
fn package(documents: usize, pages: usize) -> Vec<u8> {
    let mut zip = Writer::new();
    let add = |zip: &mut Writer, name: &str, text: String| zip.add(name, EntryMeta::default(), text.as_bytes()).unwrap();
    add(&mut zip, "FixedDocSeq.fdseq", format!("<FixedDocumentSequence>{}</FixedDocumentSequence>", r#"<DocumentReference Source="/Documents/1/FixedDoc.fdoc"/>"#.repeat(documents)));
    add(&mut zip, "Documents/1/FixedDoc.fdoc", format!("<FixedDocument>{}</FixedDocument>", r#"<PageContent Source="Pages/1.fpage"/>"#.repeat(pages)));
    add(&mut zip, "Documents/1/Pages/1.fpage", r#"<FixedPage Width="400" Height="300"/>"#.to_string());
    zip.finish().unwrap()
}

#[test]
fn references_that_name_millions_of_pages_are_refused() {
    let data = package(400, 400);
    assert!(data.len() < 4096, "the file is small: {} bytes", data.len());
    let error = ibis_xps::XpsContainer::from_bytes(data).err().expect("refused").to_string();
    assert!(error.contains("100000"), "{error}");
}

#[test]
fn a_document_and_a_page_named_again_are_read_as_they_were_and_once() {
    let container = ibis_xps::XpsContainer::from_bytes(package(3, 4)).expect("a package");
    assert_eq!(container.page_count(), 12);
    assert!(container.page_infos().iter().all(|p| (p.media_box.x1 - 300.0).abs() < 0.01), "each page has the size its part says (400 px = 300 pt)");
}
