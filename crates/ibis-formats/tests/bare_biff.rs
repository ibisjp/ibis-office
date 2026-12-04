// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #321 T11: a workbook of Excel 2.x, 3.0 or 4.0 (a bare BIFF stream, no compound file) given as a `.xls` is refused with a message, not read as text (it was: a page
//! of garbage). This PC's Excel 365 refuses the same files too ("blocked by the File Block settings", `tasks/doc/test-design/issue-321.md`, T11). The files are
//! `test/editing/xls-biff{2,3,4}-sales.xls`, written by hand (a few cells; no names). The BIFF5 workbook of the same folder (in a compound file) is still read.

use std::path::Path;

fn read(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn a_bare_biff_workbook_is_refused_with_a_message() {
    if !fixtures_present() { return; }
    for name in ["xls-biff2-sales.xls", "xls-biff3-sales.xls", "xls-biff4-sales.xls"] {
        let data = read(name);
        let message = ibis_formats::read(&data).err().unwrap_or_else(|| panic!("{name}: read")).to_string();
        assert!(message.contains("BIFF2"), "{name}: {message}");
        let message = ibis_formats::open_progressive(data, 1000).err().unwrap_or_else(|| panic!("{name}: open")).to_string();
        assert!(message.contains("BIFF2"), "{name}: {message}");
    }
}

#[test]
fn a_biff5_workbook_in_a_compound_file_is_still_read() {
    if !fixtures_present() { return; }
    let data = read("xls-biff5-sales.xls");
    assert!(ibis_formats::read(&data).is_ok());
}

#[test]
fn text_that_looks_a_little_like_a_record_is_not_refused() {
    if !fixtures_present() { return; }
    // A CSV whose first bytes are not a BOF.
    let csv = "a,b\n1,2\n".as_bytes().to_vec();
    assert!(ibis_formats::open_progressive(csv, 1000).is_ok());
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
