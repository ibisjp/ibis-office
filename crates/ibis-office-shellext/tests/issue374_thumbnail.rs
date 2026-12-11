// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #374 (design: `tasks/doc/test-design/issue-374.md`), T11 (I5): the thumbnail handler that Explorer loads reads the zip in its own process (the picture a file
//! keeps of itself). In this crate's tests (moved from the app's `issue374_entries.rs`): the app names this crate through the shell only (tests/crate_layering.rs).
#![cfg(windows)]

#[path = "../../ibis-ooxml/tests/zip_cases/mod.rs"]
mod zip_cases;

use ibis_formats::Kind;

/// V01 to V16 of the docx, xlsx and pptx give no picture or a picture, never a panic (a panic in the DLL takes Explorer down).
#[test]
fn issue374_t11_the_explorer_thumbnail_never_panics() {
    let mut wrong = Vec::new();
    for (ext, kind) in [("docx", Kind::Document), ("xlsx", Kind::Workbook), ("pptx", Kind::Presentation)] {
        let good = ibis_formats::blank_file(kind).unwrap();
        for (case, zip) in zip_cases::broken(&good) {
            if std::panic::catch_unwind(|| ibis_office_shellext::render::embedded_thumbnail(&zip, 256)).is_err() {
                wrong.push(format!("{ext} {case}: a panic"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
