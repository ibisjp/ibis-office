// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The bytes of a save, made in one place for every way of saving (tasks/doc/test-design/web-save-format-by-name.md, R1 and R7): the window's
//! (保存, 名前を付けて保存, コピーを作成), the browser's and the host's, this server's `app_save_document` and the command line's `--export`. What is written
//! is chosen by the name (`ibis_formats::save_format::choose`); the formats' writers are called here only (`crates/ibis-office-app/tests/save_format_rule.rs`).

use ibis_doc_model::Presentation;
use ibis_formats::save_format::{self, Refusal, SaveFacts, SaveFormat};
use ibis_formats::{SaveOptions, Source};

/// What a save is made from.
pub struct SaveRequest<'a> {
    /// The model as it is written (a window's `presentation_for_save`: with what the screen keeps outside the model put in).
    pub model: &'a Presentation,
    /// The file as it was read (the package the changes are written in); None where there is none (the command line's text exports).
    pub source: Option<&'a Source>,
    /// The name written to (its extension chooses the format).
    pub name: &'a str,
    pub facts: SaveFacts,
    /// The sheet shown (a workbook written as .csv or .tsv is that sheet).
    pub sheet: usize,
    /// A copy beside the file (コピーを作成, AutoRecover, a backup), not the file saved: an OpenDocument file is then not protected with the file's password.
    pub copy: bool,
}

/// The bytes made.
pub struct SavedBytes {
    pub bytes: Vec<u8>,
    pub format: SaveFormat,
    /// The file's password may protect these bytes (the packages; not text, not OpenDocument saved as a copy).
    pub protect: bool,
    /// What a workbook written as .xls left out (said in the status bar).
    pub xls_report: Option<ibis_formats::XlsReport>,
}

/// Why nothing was made.
#[derive(Debug)]
pub enum SaveError {
    /// The name says a format this document is not written as: nothing is written.
    Refused(Refusal),
    /// The writer does not write a change of the model (K0321). `why` is the writer's own words, in Japanese; `undo`: without the change the document is saved
    /// ([`of_writer`]).
    Change { why: String, undo: bool },
    /// The writer failed.
    Failed(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Refused(Refusal::NotWritten(ext)) => write!(f, "a .{ext} is not written from this document (its name would say another format than its content)"),
            SaveError::Refused(Refusal::DrawingAsVsdxOnly) => f.write_str("a drawing is written as .vsdx only"),
            // The server's and the command line's words of a refused change stay the writer's own: programs outside tell the errors by them.
            SaveError::Change { why, .. } | SaveError::Failed(why) => f.write_str(why),
        }
    }
}

/// What a save writes: its bytes, or the kind's own package (made later by [`package`], where a window writes a large file part by part).
pub enum Planned {
    Bytes(SavedBytes),
    Package,
}

fn failed(e: impl ToString) -> SaveError {
    SaveError::Failed(e.to_string())
}

/// The error of a writer that wrote `model` on `source`: a refused change, or a failure.
///
/// A file of Office's own is compared with the model it was read as, so what is refused is a change made since, and undoing it lets the file be saved. A document built on a
/// blank package (Markdown, text, CSV...) is all change to its writer, and what is refused may have been in it when it was opened; a Marp deck's window changes it as it opens.
pub fn of_writer(error: &ibis_formats::Error, source: &Source, model: &Presentation) -> SaveError {
    if error.is_refusal() {
        SaveError::Change { why: error.to_string(), undo: !source.preserves_blank_baseline() && !source.is_blank_package() && model.marp.is_none() }
    } else {
        SaveError::Failed(error.to_string())
    }
}

fn source_of<'a>(request: &SaveRequest<'a>) -> Result<&'a Source, SaveError> {
    request.source.ok_or_else(|| SaveError::Failed("this document has no file to write it in yet".into()))
}

/// What is written under the request's name: the bytes, or [`Planned::Package`] (the kind's own package, as [`package`] makes it).
pub fn plan(request: &SaveRequest) -> Result<Planned, SaveError> {
    let format = save_format::choose(request.facts, request.name).map_err(SaveError::Refused)?;
    let made = |bytes: Vec<u8>, protect: bool| Ok(Planned::Bytes(SavedBytes { bytes, format, protect, xls_report: None }));
    if let Some(source) = request.source {
        source.forget_controls_made_rich();
    }
    let model = request.model;
    let own = |write: &dyn Fn(&Source) -> Result<Vec<u8>, ibis_formats::Error>| {
        let source = source_of(request)?;
        made(write(source).map_err(|e| of_writer(&e, source, model))?, true)
    };
    match format {
        SaveFormat::Package => Ok(Planned::Package),
        SaveFormat::DocumentPackage => {
            let source = source_of(request)?;
            let own = source.save(model, SaveOptions::default());
            // A document that has no package of its own (made from a .md, .txt...: its source is the blank document) is written on the blank document when its source cannot
            // place a paragraph of the model; a Word package's refusal is the answer (the original's parts would be lost).
            let bytes = if source.is_blank_package() {
                own.or_else(|_| ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Document)?).and_then(|blank| blank.source.save(model, SaveOptions::default())))
            } else {
                own
            };
            made(bytes.map_err(|e| of_writer(&e, source, model))?, true)
        }
        SaveFormat::PresentationPackage => own(&|source| source.save_presentation(model, SaveOptions::default())),
        SaveFormat::Template => own(&|source| source.save_template(model, SaveOptions::default())),
        SaveFormat::Slideshow => own(&|source| source.save_slideshow(model, SaveOptions::default())),
        SaveFormat::Odt => made(ibis_odf::export_docx_to_odt(model).map_err(failed)?, !request.copy),
        SaveFormat::Odp => made(ibis_odf::write_odp(model).map_err(failed)?, !request.copy),
        SaveFormat::Ods => {
            let bytes = match request.source {
                Some(source) => ibis_odf::write_ods_with_source(model, source),
                None => ibis_odf::write_ods(model),
            };
            made(bytes.map_err(failed)?, false)
        }
        SaveFormat::Markdown => made(ibis_formats::docx_convert::export_docx_format(model, ibis_formats::docx_convert::DocxConvertFormat::Markdown).map_err(failed)?, false),
        SaveFormat::MarpMarkdown => made(ibis_formats::marp::write::write(model).into_bytes(), false),
        SaveFormat::LawXml => made(ibis_formats::lawtext::export_presentation_to_law_xml(model).map_err(failed)?.into_bytes(), false),
        SaveFormat::Lawtext => made(ibis_formats::lawtext::export_presentation_to_lawtext(model).map_err(failed)?.into_bytes(), false),
        SaveFormat::Csv => made(ibis_formats::csv::sheet_to_csv(model, request.sheet), false),
        SaveFormat::Tsv => made(ibis_formats::csv::sheet_to_tsv(model, request.sheet), false),
        SaveFormat::Xls => {
            let (bytes, report) = ibis_formats::write_xls_report(model).map_err(failed)?;
            Ok(Planned::Bytes(SavedBytes { bytes, format, protect: false, xls_report: Some(report) }))
        }
        SaveFormat::Vsdx => {
            let diagram = model.diagram.as_deref().cloned().unwrap_or_default();
            made(ibis_vsdx::diagram::to_vsdx(&diagram).map_err(failed)?, false)
        }
        SaveFormat::PdfOriginal => {
            // A PDF opened with its password is written as it was: encrypted, with the same password (GitHub issue #352).
            let original = match model.pdf_protection.as_ref() {
                Some(protection) => protection.original.to_vec(),
                None => model.pdf_bytes.as_ref().map(|b| b.to_vec()).ok_or_else(|| SaveError::Failed("no PDF".into()))?,
            };
            made(original, false)
        }
    }
}

/// The kind's own package: the file as it was read with the changes written in.
pub fn package(source: &Source, model: &Presentation) -> Result<Vec<u8>, SaveError> {
    source.save(model, SaveOptions::default()).map_err(|e| of_writer(&e, source, model))
}

/// The bytes written under the request's name (the package made at once).
pub fn bytes(request: &SaveRequest) -> Result<SavedBytes, SaveError> {
    match plan(request)? {
        Planned::Bytes(bytes) => Ok(bytes),
        Planned::Package => Ok(SavedBytes { bytes: package(source_of(request)?, request.model)?, format: SaveFormat::Package, protect: true, xls_report: None }),
    }
}

/// The command line's `--export md`, `lawxml` and `lawtext`: what a save under the name writes; a workbook, or a presentation that is not a Marp deck, as the Markdown of
/// its text (an export of the command line only: no save writes them as .md, the choice refuses it).
pub fn command_line_text(request: &SaveRequest) -> Result<Vec<u8>, SaveError> {
    match bytes(request) {
        Err(SaveError::Refused(Refusal::NotWritten(ext)))
            if ibis_formats::document_types::is_markdown(&ext) && matches!(request.facts.kind, ibis_formats::Kind::Workbook | ibis_formats::Kind::Presentation) =>
        {
            ibis_formats::markdown::export_presentation_to_markdown(request.model).map(String::into_bytes).map_err(failed)
        }
        other => other.map(|saved| saved.bytes),
    }
}
