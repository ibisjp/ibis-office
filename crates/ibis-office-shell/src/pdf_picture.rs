// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first page of a PDF as an SVG (paths, text as glyph outlines, pictures), so a PDF on the clipboard (what Office for Mac puts there for a
//! drawing or a copied picture of cells) is pasted as a vector picture, not as the bitmap beside it. The shell does not read the PDF itself: the
//! app hands over the reader of `ibis-office-pdf` (`svg::picture_svg`) when it starts (`register_hooks`), the interpreter every PDF of the app goes
//! through, with the stand-in CJK fonts (#362 T54: a PDF read here by a reader of its own drew no text of a font it does not embed).

use std::sync::OnceLock;

static READER: OnceLock<fn(&[u8]) -> Option<String>> = OnceLock::new();

/// Sets the reader (once; later calls do nothing).
pub fn register(reader: fn(&[u8]) -> Option<String>) {
    let _ = READER.set(reader);
}

/// The first page of `pdf` as an SVG, or `None` for bytes that are not a PDF the reader reads, a page that shows nothing, or no reader yet.
pub fn pdf_to_svg(pdf: &[u8]) -> Option<String> {
    READER.get()?(pdf)
}
