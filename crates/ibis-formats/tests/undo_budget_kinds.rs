// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350 T04 (U10): every kind of document has the same undo history and the same budget. For each `Kind` (listed by a `match` with no catch-all: a new kind does not
//! compile until it is here) a new document of that kind takes steps of about 1 MB to three times the budget: the history stays within the budget and the oldest steps go.

use std::sync::Arc;

use ibis_doc_model::command::UNDO_HISTORY_BYTES;
use ibis_doc_model::{Command, Document, EmbeddedFont};
use ibis_formats::Kind;

const MB: usize = 1 << 20;

fn every_kind() -> Vec<Kind> {
    let all = [Kind::Presentation, Kind::Workbook, Kind::Document, Kind::Pdf, Kind::Diagram];
    // A kind added to `Kind` is a compile error here until it is listed above.
    for kind in all {
        match kind {
            Kind::Presentation | Kind::Workbook | Kind::Document | Kind::Pdf | Kind::Diagram => {}
        }
    }
    all.to_vec()
}

fn font_step(doc: &mut Document, n: usize) {
    let font = EmbeddedFont { typeface: format!("F{n}"), bold: false, italic: false, data: Arc::from(vec![n as u8; MB]) };
    doc.execute(vec![Command::SetEmbeddedFonts { fonts: vec![font] }]).unwrap();
}

#[test]
fn issue350_every_kind_has_the_same_budget() {
    for kind in every_kind() {
        let mut doc = Document::new(ibis_formats::blank(kind));
        assert_eq!(Kind::of(doc.presentation()), kind, "a new document of {kind:?} is of that kind");
        let n = 3 * UNDO_HISTORY_BYTES / MB;
        for i in 1..=n {
            font_step(&mut doc, i);
            assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES, "T04 {kind:?}: within the budget after step {i}");
        }
        let kept = doc.undo_steps();
        assert!(kept > 0 && kept < n / 2, "T04 {kind:?}: the oldest steps went ({kept} of {n} kept)");
        for _ in 0..kept {
            assert!(doc.undo());
        }
        assert_eq!(doc.presentation().fonts[0].typeface, format!("F{}", n - kept), "T04 {kind:?}: back to the oldest step kept");
        assert!(!doc.can_undo());
    }
}
