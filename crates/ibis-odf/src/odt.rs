// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OpenDocument Text (`.odt`, ODF 1.2/1.3) import and export (moved from ibis-formats' `docx_convert`).

use ibis_doc_model::{FlowDocument, Presentation};
use ibis_formats::{Error, Opened};
use ibis_formats::zip::Archive;

// =========================================================================
// 5. OpenDocument Text (.odt) — DOCX-FILE-012
// =========================================================================

/// Export a `FlowDocument` as an OASIS OpenDocument Text (`.odt`) ZIP package.
pub fn export_odt(doc: &FlowDocument) -> Result<Vec<u8>, Error> {
    export_odt_with_media(doc, &[])
}

/// `export_odt`, with the pictures of the document (`media`) written beside the text (`odt_write`: the whole model, written straight from it, as OpenDocument 1.3).
pub fn export_odt_with_media(doc: &FlowDocument, media: &[ibis_doc_model::Media]) -> Result<Vec<u8>, Error> {
    crate::odt_write::export(doc, media)
}

/// What a document has that `export_odt_with_media` does not write, as the keys of the words that name each (`docx.odt-unkept.<key>`); empty when it writes everything.
pub fn odt_unkept(doc: &FlowDocument) -> Vec<&'static str> {
    crate::odt_write::unkept(doc)
}

/// Export a `Presentation` (Word `.docx`) as OpenDocument Text (`.odt`) bytes.
pub fn export_docx_to_odt(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    let doc = presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("Word 文書データがありません"))?;
    export_odt_with_media(doc, &presentation.media)
}

/// Convert OpenDocument Text (`.odt`) bytes into `.docx` package bytes.
pub fn import_odt_to_docx_bytes(data: &[u8]) -> Result<Vec<u8>, Error> {
    crate::odt_import::import(data)
}

/// Whether `data` is an OpenDocument text document or template (a zip whose `mimetype` says so).
pub fn is_odt(data: &[u8]) -> bool {
    if !data.starts_with(b"PK") {
        return false;
    }
    let Ok(archive) = Archive::new(data) else { return false };
    archive.read_bounded("mimetype", 256).ok().flatten().is_some_and(|m| m.starts_with(b"application/vnd.oasis.opendocument.text"))
}

/// Open OpenDocument Text (`.odt`) bytes as an editable Word document (`Opened`).
pub fn import_odt(data: &[u8]) -> Result<Opened, Error> {
    let docx_bytes = import_odt_to_docx_bytes(data)?;
    ibis_formats::open(docx_bytes).map(with_reader_note_paragraphs)
}

/// `opened`, read from an .odt, with its notes marked as ending with the empty paragraph the import adds to every note (`odt_import`, the `note` arm, as
/// Word's reader of an .odt does): the .odt writer leaves out that paragraph, and only in these notes (#249). Every way an .odt is opened goes through here
/// (`import_odt`, `open_for_locale`, `open_progressive_with_locale`).
pub(crate) fn with_reader_note_paragraphs(mut opened: Opened) -> Opened {
    if let Some(flow) = opened.presentation.flow.as_mut() {
        let flow = std::sync::Arc::make_mut(flow);
        flow.odt_reader_note_paragraphs = [flow.footnotes.iter().map(|n| n.id).collect(), flow.endnotes.iter().map(|n| n.id).collect()];
    }
    opened
}

