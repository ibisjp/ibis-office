// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350 and #351: a damaged .ppt or .doc is read, and converted, in a time of its own: it ends with a result or with a reason, and does not go on for ever. The damage is one number
//! put over the real one in a file that opens: the indent level of a paragraph of a .ppt (u16: 65535 took for ever, each level asked the level above three times), and the table depth
//! `sprmPItap` of a .doc (u32: 2^32 - 1 took all the memory). The two files are the .ppt and the .doc of `test/editing` (the company's own: in a tree without them the tests are skipped).
//! A number past the limit is the limit: the file is read as one whose deepest level, or deepest table, it is.
#[path = "common/fixtures.rs"]
mod fixtures;

use std::sync::mpsc;
use std::time::Duration;

/// Reads `data` in a thread of its own and waits `seconds` for it: a read that does not end in that time fails the test (the thread is left; the test process ends with the test).
fn read_within(data: Vec<u8>, seconds: u64, what: &str) -> Result<ibis_doc_model::Presentation, String> {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let _ = send.send(ibis_formats::read(&data).map_err(|e| e.to_string()));
        })
        .unwrap();
    match receive.recv_timeout(Duration::from_secs(seconds)) {
        Ok(result) => result,
        Err(_) => panic!("{what}: not read in {seconds} s"),
    }
}

/// The indent level of every paragraph of a .ppt (the `StyleTextPropAtom`s, type 0x0FA1: a run is a u32 count, then a u16 level) set to `level`.
fn with_indent_level(ppt: &[u8], level: u16) -> Vec<u8> {
    let mut out = ppt.to_vec();
    let mut at = 0;
    while let Some(found) = out[at..].windows(4).position(|w| w == [0x00, 0x00, 0xA1, 0x0F]) {
        let start = at + found;
        // (The atom's header is 8 bytes; its first run's level is 4 bytes into the data.)
        let level_at = start + 8 + 4;
        if level_at + 2 <= out.len() {
            out[level_at..level_at + 2].copy_from_slice(&level.to_le_bytes());
        }
        at = start + 4;
    }
    out
}

/// Every `sprmPItap` (0x6649: the bytes 49 66 and a u32) of a .doc set to `depth`.
fn with_itap(doc: &[u8], depth: u32) -> Vec<u8> {
    let mut out = doc.to_vec();
    let mut at = 0;
    while let Some(found) = out[at..].windows(2).position(|w| w == [0x49, 0x66]) {
        let start = at + found;
        if start + 6 <= out.len() {
            out[start + 2..start + 6].copy_from_slice(&depth.to_le_bytes());
        }
        at = start + 2;
    }
    out
}

#[test]
fn a_ppt_with_an_indent_level_of_any_size_is_read_in_time() {
    let Some(folder) = fixtures::folder("editing") else { return };
    let ppt = std::fs::read(folder.join("legacy-compat.ppt")).expect("the .ppt");
    let mut outcomes = Vec::new();
    for level in [0u16, 1, 2, 3, 4, 5, 6, 8, 12, 16, 20, 32, 40, 64, 255, 256, 4096, 65535] {
        let read = read_within(with_indent_level(&ppt, level), 20, &format!("indent level {level}"));
        outcomes.push((level, read.map(|p| p.slides.len())));
    }
    // What is read with the deepest level that there is is what is read with a level past it.
    let at = |level: u16| outcomes.iter().find(|(l, _)| *l == level).map(|(_, r)| r.clone()).unwrap();
    for level in [5u16, 8, 40, 4096, 65535] {
        assert_eq!(at(level), at(4), "level {level} is read as level 4");
    }
}

#[test]
fn a_doc_with_a_table_depth_of_any_size_is_read_in_time() {
    let Some(folder) = fixtures::folder("editing") else { return };
    let doc = std::fs::read(folder.join("legacy-compat.doc")).expect("the .doc");
    for depth in [0u32, 1, 2, 3, 8, 16, 63, 64, 65, 100, 255, 1000, 1001, 65535, 1 << 20, 1 << 24, 1 << 31, u32::MAX] {
        // (A refusal is as good as a result: what matters is that it ends, and with no more than the memory the file is worth.)
        let _ = read_within(with_itap(&doc, depth), 20, &format!("table depth {depth}"));
    }
}

/// A .docx whose body has a table in the cell of a table, `depth` deep (the cell of the innermost has a word).
fn nested_tables_docx(depth: usize) -> Vec<u8> {
    let mut body = String::from("<w:p><w:r><w:t>core</w:t></w:r></w:p>");
    for _ in 0..depth {
        body = format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{body}<w:p/></w:tc></w:tr></w:tbl>");
    }
    // (The blank document of the program, with its body put in place.)
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("a blank document");
    let mut package = ibis_ooxml::Package::open(blank).expect("the blank document opens");
    let document = String::from_utf8(package.read("word/document.xml").expect("its body")).expect("text");
    let start = document.find("<w:body>").expect("a body") + "<w:body>".len();
    let end = document.rfind("<w:sectPr").expect("a section");
    let nested = format!("{}{body}{}", &document[..start], &document[end..]);
    package.set_bytes("word/document.xml", nested.into_bytes());
    package.save(ibis_ooxml::SaveOptions::default()).expect("saved")
}

#[test]
fn a_docx_with_tables_nested_a_thousand_deep_is_read_in_time() {
    for depth in [1usize, 10, 63, 100, 1000, 10_000] {
        let _ = read_within(nested_tables_docx(depth), 20, &format!("{depth} nested tables"));
    }
}
