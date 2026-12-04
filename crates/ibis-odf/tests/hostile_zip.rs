// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A zip bomb made as an OpenDocument file is refused before its XML is expanded (#340).
use ibis_ooxml::zip::{EntryMeta, Writer};

/// An archive with `mimetype` and a `content.xml` of `xml_bytes` bytes of one repeated character (a few hundred kilobytes deflated).
fn bomb(mimetype: &str, xml_bytes: usize) -> Vec<u8> {
    let mut zip = Writer::new();
    zip.add("mimetype", EntryMeta::default(), mimetype.as_bytes()).unwrap();
    zip.add("content.xml", EntryMeta::default(), &vec![b' '; xml_bytes]).unwrap();
    zip.finish().unwrap()
}

const BOMB: usize = 200 * 1024 * 1024;

fn refused(error: impl std::fmt::Display) -> bool {
    error.to_string().contains("展開すると")
}

#[test]
fn a_spreadsheet_that_expands_far_beyond_its_size_is_refused() {
    let data = bomb("application/vnd.oasis.opendocument.spreadsheet", BOMB);
    assert!(data.len() < 1 << 20, "the bomb is small: {} bytes", data.len());
    let error = ibis_odf::read(&data).err().expect("refused");
    assert!(refused(error), "refused for its expansion");
}

#[test]
fn a_presentation_that_expands_far_beyond_its_size_is_refused() {
    let data = bomb("application/vnd.oasis.opendocument.presentation", BOMB);
    let error = ibis_odf::odp_to_pptx(&data).err().expect("refused");
    assert!(refused(error), "refused for its expansion");
}

#[test]
fn a_text_document_that_expands_far_beyond_its_size_is_refused() {
    let data = bomb("application/vnd.oasis.opendocument.text", BOMB);
    let error = ibis_odf::import_odt_to_docx_bytes(&data).err().expect("refused");
    assert!(refused(error), "refused for its expansion");
}

#[test]
fn an_ordinary_file_is_not_refused() {
    let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/libreoffice_small.ods")).unwrap();
    assert!(ibis_odf::read(&data).is_ok());
}

/// The same archive with every uncompressed size in the central directory and in the local headers set to `declared`: the file
/// says its XML is small while the deflate stream inside is large.
fn lying(mut data: Vec<u8>, declared: u32) -> Vec<u8> {
    let at = |data: &[u8], sig: [u8; 4]| (0..data.len() - 3).filter(|&i| data[i..i + 4] == sig).collect::<Vec<_>>();
    for i in at(&data, *b"PK\x01\x02") {
        // The uncompressed size of an entry that is deflated (the stored `mimetype` is left as it is).
        if data[i + 10] == 8 {
            data[i + 24..i + 28].copy_from_slice(&declared.to_le_bytes());
        }
    }
    for i in at(&data, *b"PK\x03\x04") {
        if data[i + 8] == 8 {
            data[i + 22..i + 26].copy_from_slice(&declared.to_le_bytes());
        }
    }
    data
}

#[test]
fn an_archive_that_declares_small_sizes_but_holds_a_large_stream_is_not_expanded() {
    for (mimetype, run) in [
        ("application/vnd.oasis.opendocument.spreadsheet", (|d: &[u8]| ibis_odf::read(d).err().map(|e| e.to_string())) as fn(&[u8]) -> Option<String>),
        ("application/vnd.oasis.opendocument.presentation", |d| ibis_odf::odp_to_pptx(d).err().map(|e| e.to_string())),
        ("application/vnd.oasis.opendocument.text", |d| ibis_odf::import_odt_to_docx_bytes(d).err().map(|e| e.to_string())),
    ] {
        let data = lying(bomb(mimetype, BOMB), 1000);
        let error = run(&data).expect("refused");
        assert!(!error.is_empty());
    }
}
