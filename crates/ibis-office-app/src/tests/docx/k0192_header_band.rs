// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400: a header's lines under a shape that wraps the text above and below it (`wrapTopAndBottom`), in mode 15.
//! The documents are `test/fixtures/k0192-header-band` (invented text), the numbers Windows Word's PDFs of them, 2026-12-17.

#[cfg(windows)]
use crate::docx_k0192_phase_h6::export_pdf_pages;

/// A shape of 30 pt with 3.6 pt over and under it, 12.95 pt over its paragraph, at its top and 10 pt under it: the header's text starts under the shape, and the body's text under the header.
#[test]
#[cfg(windows)]
fn a_headers_text_starts_under_its_shape_wherever_that_is() {
    let mut wrong = Vec::new();
    for (name, lines) in [
        ("m12-t", &[("H0", 66.0), ("H1", 77.52), ("BODY", 89.06)][..]),
        ("m12-empty", &[("BODY", 81.38)]),
        ("0-t", &[("H0", 78.98), ("H1", 90.5), ("BODY", 101.9)]),
        ("0-empty", &[("BODY", 90.5)]),
        ("10-t", &[("H0", 88.94), ("H1", 100.46), ("BODY", 111.98)]),
        ("10-empty", &[("BODY", 100.46)]),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-header-band/band-header-15-{name}.docx"));
        let pages = export_pdf_pages(&std::fs::read(path).expect("the fixture"), &format!("k0192_band_{name}"));
        for (word, want) in lines {
            let got = pages[0].find_word(word).unwrap_or_else(|| panic!("{name}: no {word}")).3;
            if (got - want).abs() > 0.3 {
                wrong.push(format!("{name} {word}: {got:.2}, Word {want:.2}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
