// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OpenDocument files for ibisOffice: text (`.odt`, `.ott`), spreadsheets (`.ods`, `.ots`) and presentations (`.odp`, `.otp`).
//!
//! A file is read as the OOXML package made from it (`ods` -> `.xlsx`, `odp` -> `.pptx`, `odt` -> `.docx`), which `ibis-formats`
//! then reads; a workbook, a presentation or a text document is written as OpenDocument. This crate sits above `ibis-formats`:
//! `ibis_formats::read` and `ibis_formats::open` do not read OpenDocument, [`read`] and [`open`] here do (and read every other
//! format as `ibis-formats` does).

mod enhanced_geometry;
mod odf;
mod ods;
mod ods_write;
pub mod odp;
mod odp_anim;
mod odp_chart_style;
mod odp_shape;
mod odp_style;
mod odp_text;
mod odp_write;
pub mod odt;
mod odt_import;
mod odf_chart;
mod odt_write;

use std::sync::Arc;

use ibis_doc_model::Presentation;
use ibis_formats::{CsvProgressiveChunk, Error, Opened, Source};

pub use odp::to_pptx as odp_to_pptx;
pub use odt::{export_docx_to_odt, export_odt, export_odt_with_media, import_odt, import_odt_to_docx_bytes, is_odt, odt_unkept};

/// Whether `data` is an OpenDocument spreadsheet, presentation or text document.
pub fn is_odf(data: &[u8]) -> bool {
    ods::is_ods(data) || odp::is_odp(data) || odt::is_odt(data)
}

/// The presentation as an OpenDocument presentation (`.odp`).
pub fn write_odp(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    odp_write::write(presentation)
}

/// The workbook as an OpenDocument spreadsheet (`.ods`).
pub fn write_ods(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    ods_write::write(presentation)
}

/// The workbook as an OpenDocument spreadsheet, its charts' series reading the cells they read in the file `source` was
/// opened from (so the charts follow the cells in the other program too).
pub fn write_ods_with_source(presentation: &Presentation, source: &Source) -> Result<Vec<u8>, Error> {
    ods_write::write_with(presentation, &|id, chart| source.sheet_chart_refs(id, chart))
}

/// `data` as the OOXML package made from it when it is an OpenDocument file, else `None`.
pub fn to_ooxml(data: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    if (ods::is_ods(data) || odp::is_odp(data) || odt::is_odt(data)) && is_encrypted(data) {
        return Err(Error::new("a password-protected OpenDocument file is not supported (encryption-data in the manifest)"));
    }
    if ods::is_ods(data) {
        ods::to_xlsx(data).map(Some)
    } else if odp::is_odp(data) {
        odp::to_pptx(data).map(Some)
    } else if odt::is_odt(data) {
        odt::import_odt_to_docx_bytes(data).map(Some)
    } else {
        Ok(None)
    }
}

/// Whether an OpenDocument file has parts encrypted with a password (its `META-INF/manifest.xml` has an `encryption-data`): they cannot be read here, and that is said, not shown as a
/// broken file (GitHub issue #347 T13).
pub fn is_encrypted(data: &[u8]) -> bool {
    if !data.starts_with(b"PK") {
        return false;
    }
    let Ok(archive) = ibis_formats::zip::Archive::new(data) else { return false };
    archive.read_bounded("META-INF/manifest.xml", 4 << 20).ok().flatten().is_some_and(|m| m.windows(15).any(|w| w == b"encryption-data"))
}

/// `ibis_formats::read`, for OpenDocument files too.
pub fn read(data: &[u8]) -> Result<Presentation, Error> {
    match to_ooxml(data)? {
        Some(converted) => ibis_formats::read(&converted),
        None => ibis_formats::read(data),
    }
}

/// `ibis_formats::open`, for OpenDocument files too.
pub fn open(data: impl Into<Arc<[u8]>>) -> Result<Opened, Error> {
    let data: Arc<[u8]> = data.into();
    match to_ooxml(&data)? {
        Some(converted) => ibis_formats::open(converted),
        None => ibis_formats::open(data),
    }
}

/// `ibis_formats::open_progressive`, for OpenDocument files too.
pub fn open_progressive(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    open_progressive_with(data, first_chunk_rows, None)
}

/// `ibis_formats::open_progressive_with`, for OpenDocument files too.
pub fn open_progressive_with(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
    csv_font: Option<&ibis_formats::csv::CsvFont>,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    let data: Arc<[u8]> = data.into();
    match to_ooxml(&data)? {
        Some(converted) => ibis_formats::open_progressive_with(converted, first_chunk_rows, csv_font),
        None => ibis_formats::open_progressive_with(data, first_chunk_rows, csv_font),
    }
}

/// `ibis_formats::open_progressive_table_with` (a file named `.csv`, `.tsv`, `.tab`: read as a table whatever its text looks like, #368).
pub fn open_progressive_table_with(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
    csv_font: Option<&ibis_formats::csv::CsvFont>,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    ibis_formats::open_progressive_table_with(data, first_chunk_rows, csv_font)
}

/// Refuses an XML part whose elements are nested deeper than `ibis_ooxml::nesting::MAX_ELEMENT_NESTING` (GitHub issue #351: the readers follow a nest with calls inside calls and a file nested thousands
/// deep overflowed the stack, which ends the whole program).
pub(crate) fn check_nesting(name: &str, text: &str) -> Result<(), Error> {
    if ibis_ooxml::nesting::element_nesting_exceeds(text.as_bytes(), ibis_ooxml::nesting::MAX_ELEMENT_NESTING) {
        return Err(Error::new(format!("{name}: 要素の入れ子が深すぎます（{} 重まで）", ibis_ooxml::nesting::MAX_ELEMENT_NESTING))); // i18n-ok
    }
    Ok(())
}

/// A part that is read where a damaged one is no more than missing (styles, meta, an embedded chart): `None` when its elements are nested deeper than `MAX_ELEMENT_NESTING` or it is not XML. Every
/// part of an ODF package that is read goes through `check_nesting` or this (`tests::every_xml_part_is_checked_for_nesting`), GitHub issues #350, #351.
pub(crate) fn parse_lenient(text: &str, allow_dtd: bool) -> Option<roxmltree::Document<'_>> {
    if ibis_ooxml::nesting::element_nesting_exceeds(text.as_bytes(), ibis_ooxml::nesting::MAX_ELEMENT_NESTING) {
        return None;
    }
    roxmltree::Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd, ..Default::default() }).ok()
}
