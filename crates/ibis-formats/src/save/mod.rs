// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Saving: a file as it was read, with the changes made to its
//! [`Presentation`] written into it.
//!
//! How a save works:
//!
//! 1. [`open`] reads a file into a `Presentation` (as [`crate::read`] does)
//!    and keeps, in a [`Source`], everything needed to write it again: the
//!    whole original package (every part's bytes), the `Presentation` as it
//!    was read (the *baseline*), and a *source map* telling where in the
//!    package each thing of the model came from (a part and the path of an
//!    element in it, see `ibis_ooxml::XmlDocument::element_path`).
//! 2. Edits go through `ibis_doc_model::Command`s, with undo and redo, and
//!    change only the model.
//! 3. [`Source::save`] compares the current `Presentation` with the
//!    baseline. For each difference, the format's writer (`pptx.rs`,
//!    `xlsx.rs`, `docx.rs`) finds the element the source map names in the
//!    original part, parsed as a tree that keeps everything
//!    (`ibis_ooxml::xml`), and changes that element only. Parts with no
//!    change are written back as their original compressed bytes.
//!
//! A save is a function of the original file, the baseline and the current
//! model, so saving again (after more edits) starts from the original file
//! again and needs nothing from the previous save.
//!
//! A change a writer cannot write yet is an error naming it, never dropped
//! silently: the file is not written, and the user is told.
//!
//! Adding an edit a format can save: see `tasks/doc/editing-status.md`
//! (「形式の担当が機能を足す手順」).

pub mod docx;
pub mod pptx;
pub(crate) mod pptx_new;
pub mod staged;
pub(crate) mod blip_effects;
pub(crate) mod pptx_cmyk;
mod pptx_sections;
pub(crate) mod pptx_guides;
pub(crate) mod pptx_ibis;
mod pptx_groups;
pub(crate) mod pptx_chart;
mod pptx_comments;
mod pptx_media_timing;
mod pptx_timing;
mod pptx_foreign;
mod pptx_header_footer;
mod pptx_links;
mod pptx_zoom;
mod pptx_theme;
mod pptx_chart_type;
pub(crate) mod chart_topology;
mod left_behind;
mod text_only_controls;
pub(crate) mod pptx_chart_data;
pub use pptx_foreign::ForeignSlide;
pub(crate) mod pptx_new_chart;
pub(crate) mod pptx_chart_ex;
pub use pptx_new_chart::NewChartKind;

#[derive(Clone)]
pub(crate) struct NewChartEntry {
    pub(crate) kind: NewChartKind,
    pub(crate) template: Option<ibis_doc_model::Chart>,
    /// A chart of a sheet: where its series take their data from.
    pub(crate) refs: Vec<pptx_chart_data::SeriesRefs>,
    /// A chart pasted from chart `copy_of` of the file (a workbook's): saved as a copy of that chart's part, with the changes
    /// made to it since (`kind`, `template` and `refs` are not used). See [`Source::note_chart_copy`].
    pub(crate) copy_of: Option<ibis_doc_model::ShapeId>,
    /// A chart pasted from another file: saved as a copy of its part there, with the changes made to it since (`kind`, `template` and `refs`
    /// are not used). See [`Source::note_foreign_chart`].
    pub(crate) foreign: Option<ForeignChart>,
}

/// A chart of another file to paste (GitHub issue #367): that file as saved when the chart was copied, the chart's part in it, and the chart
/// as read from it (what the changes made to the pasted chart are measured from). Excel keeps such a chart's part, its references to the cells of
/// the other workbook and the values it showed then (its cache).
#[derive(Clone, Debug)]
pub struct ForeignChart {
    pub data: Arc<[u8]>,
    pub part: String,
    pub chart: ibis_doc_model::Chart,
    /// Where the file it was copied from is on disk (`None`: never saved): a workbook pasted in links to it (`[1]Sheet!A1`, as Excel does).
    pub path: Option<std::path::PathBuf>,
    /// The name its window shows (`Book1` for one never saved): what a presentation or a document links to when it has no file, as Office does.
    pub name: String,
}

pub(crate) mod pptx_notes;
mod pptx_media_prune;
mod pptx_layouts;
pub(crate) mod pptx_shapes;
pub(crate) mod pptx_table;
pub(crate) mod pptx_transition;
mod pptx_show;
mod pptx_text;
pub mod xlsx;

use std::sync::Arc;

use ibis_doc_model::Presentation;
pub use ibis_ooxml::SaveOptions;
use ibis_ooxml::Package;
use ibis_ooxml::zip::{EntryMeta, Writer};

use crate::{Error, Kind};

/// Reject shapes unsupported by the new-shape writer before destructive edits.
/// Successful serialization does not establish Office rendering fidelity.
pub fn check_shape_insertion(shape: &ibis_doc_model::Shape) -> Result<(), Error> {
    pptx_new::check_shape_insertion(shape)
}

impl From<ibis_ooxml::Error> for Error {
    fn from(err: ibis_ooxml::Error) -> Self {
        Error::new(err.message())
    }
}

/// Where the things of a model came from, by format.
#[derive(Clone, Debug)]
pub(crate) enum SourceMap {
    Presentation(pptx::SourceMap),
    Workbook(xlsx::SourceMap),
    Document(docx::SourceMap),
}

/// What is needed to save a file that was read: see the module's documentation.
#[derive(Clone)]
pub struct Source {
    kind: Kind,
    package: Package,
    baseline: Presentation,
    /// Built onto a blank package (a `.csv`/`.tsv`, Markdown, DPC, UKE, OASYS, JTD, XML preview...): the baseline is the empty document/sheet, whatever the window makes of the open model, so the imported contents are always the changes to save (`rebased` and `baseline_to_finish` leave the baseline alone).
    from_text: bool,
    map: SourceMap,
    /// New slides made with their layout's placeholders ([`Source::new_slide`]).
    new_slides: Arc<std::sync::Mutex<std::collections::HashMap<ibis_doc_model::SlideId, pptx::NewSlide>>>,
    /// New charts ([`Source::new_chart`]): the template as read (`None`
    /// while it is being made).
    new_charts: Arc<std::sync::Mutex<std::collections::HashMap<ibis_doc_model::ShapeId, NewChartEntry>>>,
    /// Charts' data edited in the workbook editor ([`Source::set_chart_data`]).
    chart_data: Arc<std::sync::Mutex<pptx_chart_data::ChartDataEdits>>,
    /// Cached check of whether a chart's embedded workbook can be opened (`Source::chart_data_editable` / `doc_chart_data_editable`).
    chart_workbook_ok: Arc<std::sync::Mutex<std::collections::HashMap<ibis_doc_model::ShapeId, bool>>>,
    /// The content controls the last save made rich text ones ([`Source::controls_made_rich`]).
    made_rich: Arc<std::sync::Mutex<Vec<String>>>,
    /// SHA-256 digest of the raw package bytes as opened (used by VBA trust store verification, #252).
    source_sha256: [u8; 32],
    /// Exact original UTF-8 Markdown source when opened from a `.md`/`.markdown` or Marp file (K0282).
    raw_markdown: Option<Arc<str>>,
}

pub(crate) fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}

#[cfg(not(target_family = "wasm"))]
fn sha256_file(path: &std::path::Path) -> Result<[u8; 32], Error> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| Error::new(format!("failed to hash {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| Error::new(format!("failed to read {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// A file read for editing: its model, and what saving it needs.
pub struct Opened {
    pub presentation: Presentation,
    pub source: Source,
}

/// A chunk of streaming CSV cells and row heights sent to the UI during progressive loading.
#[derive(Clone, Debug)]
pub struct CsvProgressiveChunk {
    pub cells: Vec<ibis_doc_model::SheetCell>,
    pub heights: Vec<ibis_doc_model::Emu>,
    pub current_rows: usize,
    pub is_last: bool,
}

/// Read a `.pptx`, `.xlsx`, `.docx`, or `.csv` for editing and saving.
/// For large CSV files exceeding `first_chunk_rows`, the presentation returned holds the first
/// `first_chunk_rows` rows (so the UI can render immediately), and a channel receiver yields
/// subsequent chunks in the background.
pub fn open_progressive(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    open_progressive_with(data, first_chunk_rows, None)
}

/// As `open_progressive`; a text file (.csv, .tsv, .txt) is shown in `csv_font` (the family and size the user chose, #243) instead of
/// the usual 游ゴシック 12 pt.
pub fn open_progressive_with(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
    csv_font: Option<&crate::csv::CsvFont>,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    open_progressive_impl(data, first_chunk_rows, csv_font, Named::Nothing)
}

/// As `open_progressive_with` for a file whose name says it is a table (`.csv`, `.tsv`, `.tab`, #368): a text that looks like Markdown, DICOM or FHIR by its content is still read as the table its name
/// says (a cell with `**`, `](` or a line starting `# `, `- ` or `1. ` made a CSV open as a document).
pub fn open_progressive_table_with(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
    csv_font: Option<&crate::csv::CsvFont>,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    open_progressive_impl(data, first_chunk_rows, csv_font, Named::Table)
}

/// The reason a file that is not the document its name says is refused (K0189 D5-B, #321): English for the command line, said in the user's language by the windows.
pub const UNSUPPORTED_FORMAT_ERROR: &str = "this file format is not supported by ibisOffice";

/// What the name of a file says of text that no reader of a document takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// Nothing: read as a table.
    Nothing,
    /// A table (`.csv`, `.tsv`, `.tab`): read as one whatever the text looks like (#368).
    Table,
    /// A document (`.xlsx`, `.docx`, `.pptx`...): refused (#321).
    Document,
}

/// As `open` for a file whose name says it is a document (`document_types::names_a_document`): content of any document format opens as what it is, and the rest
/// (no bytes, a picture, plain text) is an error, not a table of its text (#321).
pub fn open_named_document(data: impl Into<Arc<[u8]>>) -> Result<Opened, Error> {
    open_progressive_impl(data, usize::MAX, None, Named::Document).map(|(opened, _)| opened)
}

fn open_progressive_impl(
    data: impl Into<Arc<[u8]>>,
    first_chunk_rows: usize,
    csv_font: Option<&crate::csv::CsvFont>,
    named: Named,
) -> Result<(Opened, Option<std::sync::mpsc::Receiver<CsvProgressiveChunk>>), Error> {
    let mut data: Arc<[u8]> = data.into();
    crate::progress::reset();
    if crate::is_opendocument(&data) {
        return Err(Error::new(crate::ODF_MESSAGE));
    }
    // A bare BIFF stream (Excel 2.x to 4.0): told, not read as text (#321 T11).
    if crate::xls::is_bare_biff(&data) {
        return Err(crate::xls::bare_biff_error());
    }
    // A reflowable EPUB: opened directly through Markdown on a blank DOCX base (#376; saving makes a new .docx, the book is never written).
    if crate::epub::is_epub(&data) {
        let opened = crate::epub::open(&data)?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }
    // A WordPerfect 6.x document (.wpd / .wp6): converted to editable DOCX while carrying non-fatal import notices (#377).
    if crate::wpd::is_wordperfect(&data) {
        let opened = crate::wpd::open(&data)?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }
    // An old workbook (.xls): read into the .xlsx the rest reads.
    if crate::ppt::is_ppt(&data) {
        data = crate::ppt_write::to_pptx(&data)?.into();
    }
    if crate::xls::is_xls(&data) {
        data = crate::xls::to_xlsx(&data)?.into();
    }
    // A binary workbook (.xlsb) likewise.
    if crate::xlsb::is_xlsb(&data) {
        data = crate::xlsb::to_xlsx(&data)?.into();
    }
    // An old Word document (.doc) likewise.
    if crate::docx_convert::is_doc(&data) {
        data = crate::docx_convert::import_doc_to_docx_bytes(&data)?.into();
    }
    if named != Named::Table && crate::markdown::is_markdown(&data) {
        let opened = crate::markdown::open_markdown_file(data.to_vec(), None)?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }

    let mut csv_records = None;
    #[allow(unused_mut)]
    let mut csv_rx = None;

    if let Some(dicom_md) = if named == Named::Table { None } else { crate::dicom::input_to_markdown(&data)? } {
        let opened = crate::markdown::open_markdown(dicom_md.into_bytes())?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }

    if let Some(fhir_md) = if named == Named::Table { None } else { crate::fhir::input_to_markdown(&data)? } {
        let opened = crate::markdown::open_markdown(fhir_md.into_bytes())?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }

    if crate::dpc::is_dpc_ef(&data) {
        let opened = crate::dpc::open_dpc_ef(&data)?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }

    if crate::uke::is_uke(&data) {
        let opened = crate::uke::open_uke(&data)?;
        crate::progress::fraction(1.0);
        return Ok((opened, None));
    }

    if crate::csv::is_csv(&data) {
        if named == Named::Document {
            return Err(Error::new(UNSUPPORTED_FORMAT_ERROR));
        }
        let text: std::sync::Arc<str> = std::sync::Arc::from(crate::csv::decode(&data)?);
        crate::progress::fraction(0.02);
        let delimiter = crate::csv::detect_delimiter(&text);
        let mut iter = crate::csv::CsvRecordIter::new(&text, delimiter);

        let mut first = Vec::new();
        while first.len() < first_chunk_rows {
            if let Some(record) = iter.next() {
                first.push(record);
            } else {
                break;
            }
        }
        crate::progress::fraction(0.15);

        let remaining_offset = iter.position();
        // The cells the first rows make: room the last chunk's list keeps in front of its own, for the app to put them there
        // without a copy of the whole list.
        #[cfg(not(target_family = "wasm"))]
        let first_cells_hint: usize = first.iter().map(|r| r.len()).sum();
        // The cells the rest will make, from the size of the text left against the first rows' (a few per cent over): the list
        // that gets them is made this big at once, so that it neither grows by doubling (3.7 GB for 2.3 GB of 21 million cells)
        // nor stands beside the batches it is filled from (the thread that fills it is not on the web).
        #[cfg(not(target_family = "wasm"))]
        let estimated_cells = if first.is_empty() || remaining_offset == 0 {
            0
        } else {
            let rest_bytes = (text.len() - remaining_offset.min(text.len())) as f64;
            let per_row = remaining_offset as f64 / first.len() as f64;
            let cells_per_row = first_cells_hint as f64 / first.len() as f64;
            (rest_bytes / per_row.max(1.0) * cells_per_row * 1.03) as usize
        };
        if remaining_offset < text.len() {
            #[cfg(not(target_family = "wasm"))]
            {
                let (tx, rx) = std::sync::mpsc::channel();
                csv_rx = Some(rx);

                let text_clone = text.clone();
                let csv_font = csv_font.cloned();
                // The setting, read on this thread (the reading thread has no test's choice).
                let typing = ibis_calc::input::CsvTyping::current();
                std::thread::spawn(move || {
                    let mut iter = crate::csv::CsvRecordIter::new(&text_clone[remaining_offset..], delimiter);
                    const BATCH_SIZE: usize = 100_000;
                    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                    let mut batch = Vec::with_capacity(BATCH_SIZE);
                    let mut processed = first_chunk_rows;
                    let mut base_style = ibis_doc_model::CellStyle { vertical: ibis_doc_model::CellVerticalAlign::Top, vertical_set: true, ..Default::default() };
                    // The rows after the first chunk are shown in the chosen font as the first ones are (#243).
                    if let Some(f) = &csv_font {
                        base_style.font = Some(f.name.clone());
                        base_style.font_size = (f.size_pt * 100.0).round() as _;
                    }
                    let mut sheet_styles = Vec::new();
                    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                    let mut all_cells: Vec<ibis_doc_model::SheetCell> = Vec::with_capacity(estimated_cells + first_cells_hint);
                    let mut all_heights = Vec::new();

                    while let Some(rec) = iter.next() {
                        batch.push(rec);
                        if batch.len() >= BATCH_SIZE {
                            let (cells, heights) = crate::xlsx::process_csv_chunk(
                                processed,
                                &batch,
                                &base_style,
                                &mut sheet_styles,
                                typing,
                            );
                            processed += batch.len();
                            batch.clear();
                            all_cells.extend(cells);
                            all_heights.extend(heights);

                            // Send lightweight progress update to UI without moving heavy cells
                            if tx.send(CsvProgressiveChunk {
                                cells: Vec::new(),
                                heights: Vec::new(),
                                current_rows: processed,
                                is_last: false,
                            }).is_err() {
                                return;
                            }
                        }
                    }
                    if !batch.is_empty() {
                        let (cells, heights) = crate::xlsx::process_csv_chunk(
                            processed,
                            &batch,
                            &base_style,
                            &mut sheet_styles,
                            typing,
                        );
                        processed += batch.len();
                        all_cells.extend(cells);
                        all_heights.extend(heights);
                    }
                    let _ = tx.send(CsvProgressiveChunk {
                        cells: all_cells,
                        heights: all_heights,
                        current_rows: processed,
                        is_last: true,
                    });
                });
            }
        }

        csv_records = Some(first);
        data = crate::csv::workbook_from_with_font("", "Sheet1", ',', csv_font)?.into();
    }

    let package = Package::open(data.clone())?;
    let mut csv_baseline = None;
    let (kind, presentation, map) = if crate::reader::is_workbook(&data)? {
        let (presentation, map) = match &csv_records {
            // The file as it was read is the empty sheet: the cells are changes to save.
            Some(records) => {
                let (empty, map) = crate::reader::read_xlsx_with_sources(&data)?;
                csv_baseline = Some(empty);
                (crate::reader::read_xlsx_with_records(&data, Some(records))?.0, map)
            }
            None => crate::reader::read_xlsx_with_sources(&data)?,
        };
        (Kind::Workbook, presentation, SourceMap::Workbook(map))
    } else if crate::docx::is_document(&crate::package::Package::new(&data)?)? {
        let (presentation, map) = crate::docx::read_with_sources(&data)?;
        (Kind::Document, presentation, SourceMap::Document(map))
    } else {
        let (presentation, map) = crate::reader::read_with_sources(&data)?;
        (Kind::Presentation, presentation, SourceMap::Presentation(map))
    };
    let source = Source { kind, package, from_text: csv_baseline.is_some(), baseline: csv_baseline.unwrap_or_else(|| presentation.clone()), map, new_slides: Default::default(), new_charts: Default::default(), chart_data: Default::default(), chart_workbook_ok: Default::default(), made_rich: Default::default(), source_sha256: sha256_bytes(&data), raw_markdown: None };
    crate::progress::fraction(1.0);
    #[cfg(not(target_family = "wasm"))]
    std::thread::spawn(move || drop(csv_records));
    Ok((Opened { presentation, source }, csv_rx))
}

/// Read an OOXML package (`.pptx`, `.xlsx`, `.docx`) from a file **by position** (#323 (d)): its end record and central directory are read first and a part's bytes when it is asked for, a
/// few MB at a time, so the file is not held in memory whole; saving copies the parts that were not changed from the file as they are. Another program that changes the file meanwhile
/// gives the error "the file was changed" (the size and time of change are looked at at each read, and each part's CRC at its end), not a crash. For the files that are not such a
/// package (a zip that is not Office's, an encrypted file, a legacy format, anything else) this is an `Err`, and the caller reads the file whole as it does for every other kind.
#[cfg(not(target_family = "wasm"))]
pub fn open_package_file(path: &std::path::Path) -> Result<Opened, Error> {
    crate::progress::reset();
    let archive = ibis_ooxml::zip::Archive::open_file(path)?;
    let package = Package::from_archive(archive.clone())?;
    let reader = crate::package::Package::from_archive(crate::zip::Archive::from_ooxml(&archive))?;
    let (kind, presentation, map) = if crate::reader::is_workbook_package(&reader)? {
        let (presentation, map) = crate::reader::read_xlsx_with_package(&reader, None)?;
        (Kind::Workbook, presentation, SourceMap::Workbook(map))
    } else if crate::docx::is_document(&reader)? {
        let (presentation, map) = crate::docx::read_with_package(&reader)?;
        (Kind::Document, presentation, SourceMap::Document(map))
    } else {
        let (presentation, map) = crate::reader::read_with_package(&reader)?;
        (Kind::Presentation, presentation, SourceMap::Presentation(map))
    };
    let source_sha256 = sha256_file(path)?;
    let source = Source { kind, package, from_text: false, baseline: presentation.clone(), map, new_slides: Default::default(), new_charts: Default::default(), chart_data: Default::default(), chart_workbook_ok: Default::default(), made_rich: Default::default(), source_sha256, raw_markdown: None };
    crate::progress::fraction(1.0);
    Ok(Opened { presentation, source })
}

/// Whether `data` is a workbook package `open_staged` reads a sheet at a time (one whose new charts read every sheet is read whole all the same).
pub fn can_open_staged(data: &[u8]) -> bool {
    crate::reader::is_workbook(data).unwrap_or(false)
}

/// Read a workbook (`.xlsx`) a sheet at a time (GitHub issue #418, `staged`): the model as opening shows it (the sheet the file shows read,
/// the others standing in), and the rest to read. Any other file, and a workbook that cannot be read so, is read whole (`open`), with no rest.
pub fn open_staged(data: impl Into<Arc<[u8]>>) -> Result<(Opened, Option<staged::BookRest>), Error> {
    let data: Arc<[u8]> = data.into();
    if can_open_staged(&data) {
        crate::progress::reset();
        let opened = staged::open_staged(data)?;
        crate::progress::fraction(1.0);
        return Ok(opened);
    }
    open(data).map(|opened| (opened, None))
}

/// Read a `.pptx`, `.xlsx` or `.docx` for editing and saving.
pub fn open(data: impl Into<Arc<[u8]>>) -> Result<Opened, Error> {
    open_progressive(data, usize::MAX).map(|(opened, _)| opened)
}

/// Open a blank OOXML package (`blank_file` / `blank_markdown_file`) as the base for an imported non-OOXML document (Markdown, DPC, UKE, OASYS, JTD, XML preview...).
/// Marks the source so opening it in a window (`Source::rebased` / `Source::baseline_to_finish`) keeps the empty package as the baseline instead of overwriting it with the parsed model;
/// otherwise saving to OOXML without an edit would see no diff and write the empty blank package (K0188 A7/C5).
pub fn open_blank_for_import(data: impl Into<Arc<[u8]>>) -> Result<Opened, Error> {
    let mut opened = open(data)?;
    opened.source.from_text = true;
    Ok(opened)
}

impl Source {
    /// The package read (for the parts the model does not keep, such as the theme).
    pub(crate) fn package(&self) -> &Package {
        &self.package
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Exact original UTF-8 Markdown source when opened from a `.md` / `.markdown` or Marp file (K0282).
    pub fn raw_markdown(&self) -> Option<&str> {
        self.raw_markdown.as_deref()
    }

    pub(crate) fn set_raw_markdown(&mut self, text: impl Into<Arc<str>>) {
        self.raw_markdown = Some(text.into());
    }

    /// Return a copy of this source with updated raw Markdown text (used after saving an edited Markdown source, K0282).
    pub fn with_raw_markdown(mut self: Arc<Self>, text: impl Into<Arc<str>>) -> Arc<Self> {
        Arc::make_mut(&mut self).raw_markdown = Some(text.into());
        self
    }

    /// Whether this source is the blank document of the application (`blank_file` / `blank_file_for_locale`): a document made from another kind of file (Markdown, text...) has no package of its own, and what
    /// is written to a Word file is then the model on the blank document. A real file's source is never this (the file would be replaced by a blank one).
    pub fn is_blank_package(&self) -> bool {
        const PART: &str = "word/document.xml";
        self.kind == Kind::Document
            && self
                .package
                .read(PART)
                .is_ok_and(|own| crate::blank::is_blank_docx_document_xml(&own))
    }

    /// Whether the file as it was read has digital signatures (the OPC `digital-signature/origin` relationship, issue #232).
    pub fn has_signature(&self) -> bool {
        ibis_ooxml::signature::has_signature(&self.package)
    }

    /// What the digital signatures of the file as it was read are (`ibis_ooxml::signature::inspect`: the digests and the
    /// signature value only; nothing about the certificate).
    pub fn inspect_signatures(&self) -> ibis_ooxml::signature::Inspection {
        ibis_ooxml::signature::inspect(&self.package)
    }

    /// This source with `current` as the model it was read as: what the window
    /// does to a file as it opens it (fields, tables of contents, pages, row
    /// heights, today's date) is not an edit of the user's, so it is no change
    /// to save. A file opened and saved with no edit is then the original file
    /// byte for byte, whatever the window made of it (review 0.8.5, 開いた直後の書き換え).
    /// The baseline, for what the window finishes after the file opened (a workbook's sheets fitted to their rows after the first frame,
    /// GitHub issue #418): done to the baseline as to the model, it is no change to save either. `None` for a text file (its baseline is the
    /// empty sheet, not the model).
    /// Whether this source keeps its empty baseline across window-open normalisation (`rebased` / `baseline_to_finish`), as every non-OOXML document built onto a blank package must (CSV, Markdown, DPC, UKE, OASYS, JTD, XML preview...).
    pub fn preserves_blank_baseline(&self) -> bool {
        self.from_text
    }

    pub fn baseline_to_finish(&mut self) -> Option<&mut Presentation> {
        (!self.from_text).then_some(&mut self.baseline)
    }

    pub fn rebased(mut self: Arc<Self>, current: &Presentation) -> Arc<Self> {
        // An imported file built onto a blank package (CSV, Markdown, DPC, UKE, OASYS, JTD, XML preview...) has the empty package as its baseline: rebased onto the model it would save nothing (the saved OOXML would be blank).
        if self.from_text {
            return self;
        }
        Arc::make_mut(&mut self).baseline = current.clone();
        self
    }

    /// The model as it was read.
    pub fn baseline(&self) -> &Presentation {
        &self.baseline
    }

    /// The file with the changes from the baseline to `current` written in.
    /// With no changes, it is the original file byte for byte (unless
    /// `options.regenerate_xml`).
    pub fn save(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        // テーマの色・フォント・効果 changed: the themes written first, and the
        // file read back as the baseline (what the theme gives the shapes
        // the model has not changed).
        if let SourceMap::Presentation(_) = &self.map
            && (current.theme_colors != self.baseline.theme_colors
                || current.theme_fonts != self.baseline.theme_fonts
                || current.theme_effects != self.baseline.theme_effects)
        {
            let themed = self.themed(current)?;
            return themed.save_as_is(current, options);
        }
        self.save_as_is(current, options)
    }

    /// Save as a PowerPoint Slide Show (`.ppsx` or `.ppsm`), setting the main
    /// presentation part's content type to `presentationml.slideshow.main+xml`
    /// (or `slideshow.macroEnabled.main+xml`).
    pub fn save_slideshow(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        let SourceMap::Presentation(map) = &self.map else {
            return Err(Error::new("プレゼンテーションではありません"));
        };
        let is_macro = self.package.content_type(&map.presentation)?
            .is_some_and(|ct| ct.contains("macroEnabled"));
        let ct = if is_macro {
            "application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml"
        } else {
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml"
        };
        let mut s = self.clone();
        s.package.set_override(&map.presentation, ct)?;
        s.save(current, options)
    }

    /// Save as a PowerPoint Presentation (`.pptx` or `.pptm`), setting the main
    /// presentation part's content type to `presentationml.presentation.main+xml`
    /// (or `presentation.macroEnabled.main+xml`).
    pub fn save_presentation(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        let SourceMap::Presentation(map) = &self.map else {
            return Err(Error::new("プレゼンテーションではありません"));
        };
        let is_macro = self.package.content_type(&map.presentation)?
            .is_some_and(|ct| ct.contains("macroEnabled"));
        let ct = if is_macro {
            "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml"
        } else {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"
        };
        let mut s = self.clone();
        s.package.set_override(&map.presentation, ct)?;
        s.save(current, options)
    }

    /// Save as an Office Template (`.potx`, `.potm`, `.xltx`, `.xltm`, `.dotx`, `.dotm`),
    /// setting the main part's content type to the appropriate template content type.
    pub fn save_template(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        let (main_part, ct) = match &self.map {
            SourceMap::Presentation(map) => {
                let is_macro = self.package.content_type(&map.presentation)?
                    .is_some_and(|ct| ct.contains("macroEnabled"));
                let ct = if is_macro {
                    "application/vnd.ms-powerpoint.template.macroEnabled.main+xml"
                } else {
                    "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml"
                };
                (&map.presentation, ct)
            }
            SourceMap::Workbook(map) => {
                let is_macro = self.package.content_type(&map.workbook)?
                    .is_some_and(|ct| ct.contains("macroEnabled"));
                let ct = if is_macro {
                    "application/vnd.ms-excel.template.macroEnabled.main+xml"
                } else {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml"
                };
                (&map.workbook, ct)
            }
            SourceMap::Document(map) => {
                let is_macro = self.package.content_type(&map.body_part)?
                    .is_some_and(|ct| ct.contains("macroEnabled"));
                let ct = if is_macro {
                    "application/vnd.ms-word.template.macroEnabled.main+xml"
                } else {
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml"
                };
                (&map.body_part, ct)
            }
        };
        let mut s = self.clone();
        s.package.set_override(main_part, ct)?;
        s.save(current, options)
    }

    /// Save the active theme as an Office Theme file (`.thmx`).
    pub fn save_theme(&self, current: &Presentation, theme_name: Option<&str>) -> Result<Vec<u8>, Error> {
        let theme_part = match &self.map {
            SourceMap::Presentation(map) => {
                let parts = pptx_theme::theme_parts(&self.package, &map.presentation)?;
                parts.into_iter().next()
                    .or_else(|| self.package.names().find(|n| n.ends_with("theme1.xml")).map(|s| s.to_string()))
            }
            SourceMap::Workbook(_) | SourceMap::Document(_) => {
                self.package.names().find(|n| n.ends_with("theme1.xml")).map(|s| s.to_string())
            }
        };

        let theme_xml = if let Some(part) = theme_part {
            let mut doc = self.package.xml(&part)?.clone();
            pptx_theme::write_theme_elements(&mut doc, &current.theme_colors, current.theme_fonts.as_ref(), crate::ui_east_asian_script());
            pptx_theme::write_object_defaults(&mut doc, &current.object_defaults)?;
            if let Some(effects) = current.theme_effects.as_deref() {
                pptx_theme::write_theme_effects(&mut doc, effects)?;
            }
            if let Some(name) = theme_name {
                if let Some(root) = doc.root_element() {
                    doc.set_attr(root, "name", name);
                }
            }
            doc.to_bytes()
        } else {
            let name = theme_name.unwrap_or("Office Theme");
            let mut colors_xml = String::new();
            for (k, rgb) in &current.theme_colors {
                colors_xml.push_str(&format!("<a:{k}><a:srgbClr val=\"{:06X}\"/></a:{k}>", rgb.0 & 0xffffff));
            }
            let fmt_scheme = current.theme_effects.as_deref()
                .and_then(crate::theme_effects::find_effect_preset)
                .map(crate::theme_effects::generate_fmt_scheme_xml)
                .unwrap_or_else(|| {
                    format!(
                        r#"<a:fmtScheme name="{name}">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="50000"/><a:satMod val="300000"/></a:schemeClr></a:gs><a:gs pos="35000"><a:schemeClr val="phClr"><a:tint val="37000"/><a:satMod val="220000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:tint val="15000"/><a:satMod val="131000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="16200000" scaled="1"/></a:gradFill><a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:shade val="100000"/><a:satMod val="130000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:tint val="50000"/><a:satMod val="350000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="16200000" scaled="0"/></a:gradFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/></a:ln><a:ln w="25400" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/></a:ln><a:ln w="38100" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/><a:satMod val="170000"/></a:schemeClr></a:solidFill><a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="93000"/><a:satMod val="150000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="98000"/><a:satMod val="130000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill></a:bgFillStyleLst>
    </a:fmtScheme>"#
                    )
                });
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}">
  <a:themeElements>
    <a:clrScheme name="{name}">
      {colors_xml}
    </a:clrScheme>
    <a:fontScheme name="{name}">
      <a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    {fmt_scheme}
  </a:themeElements>
  <a:objectDefaults/>
  <a:extraClrSchemeLst/>
</a:theme>"#
            ).into_bytes()
        };

        let mut writer = Writer::new();
        let meta = EntryMeta::new();

        let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/theme/theme/themeManager.xml" ContentType="application/vnd.openxmlformats-officedocument.themeManager+xml"/>
  <Override PartName="/theme/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
</Types>"#;
        writer.add("[Content_Types].xml", meta, content_types.as_bytes())?;

        let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="theme/theme/themeManager.xml"/>
</Relationships>"#;
        writer.add("_rels/.rels", meta, root_rels.as_bytes())?;

        let theme_mgr_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme1.xml"/>
</Relationships>"#;
        writer.add("theme/theme/_rels/themeManager.xml.rels", meta, theme_mgr_rels.as_bytes())?;

        let theme_mgr = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<thm:themeManager xmlns:thm="http://schemas.openxmlformats.org/drawingml/2006/thememanager"/>"#;
        writer.add("theme/theme/themeManager.xml", meta, theme_mgr.as_bytes())?;

        writer.add("theme/theme/theme1.xml", meta, &theme_xml)?;

        let bytes = writer.finish()?;
        Ok(bytes)
    }

    /// Save without the macros (`.xlsx` from an `.xlsm`, `.xltx` from an
    /// `.xltm`, and so on): the main part's content type the one without
    /// macros, and the macros' parts (`vbaProject.bin`, its signature and
    /// `vbaData.xml`) and the relationships to them left out. A file
    /// without macros is saved as it is.
    pub fn save_without_macros(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        let main_part = match &self.map {
            SourceMap::Presentation(map) => &map.presentation,
            SourceMap::Workbook(map) => &map.workbook,
            SourceMap::Document(map) => &map.body_part,
        };
        let mut s = self.clone();
        let current_type = s.package.content_type(main_part)?.unwrap_or_default();
        if let Some(plain) = current_type.contains("macroEnabled").then(|| {
            current_type
                .replace("application/vnd.ms-excel.sheet.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml")
                .replace("application/vnd.ms-excel.template.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml")
                .replace("application/vnd.ms-word.document.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml")
                .replace("application/vnd.ms-word.template.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml")
                .replace("application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml")
                .replace("application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml")
                .replace("application/vnd.ms-powerpoint.template.macroEnabled.main+xml", "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml")
        }) {
            s.package.set_override(main_part, &plain)?;
        }
        let is_macro_part = |name: &str| {
            let l = name.to_ascii_lowercase();
            let base = l.rsplit('/').next().unwrap_or("");
            base == "vbaproject.bin" || base == "vbaprojectsignature.bin" || base == "vbadata.xml"
        };
        let names: Vec<String> = s.package.names().map(str::to_string).collect();
        for name in &names {
            if name.ends_with(".rels") || is_macro_part(name) {
                continue;
            }
            let Ok(rels) = s.package.relationships(name) else { continue };
            for rel in rels.iter().filter(|r| !r.external && is_macro_part(&r.target)).collect::<Vec<_>>() {
                s.package.remove_relationship(name, &rel.id)?;
            }
        }
        for name in names.iter().filter(|n| is_macro_part(n)) {
            let _ = s.package.remove_override(name);
            s.package.remove(name);
        }
        s.save(current, options)
    }

    /// SHA-256 digest of the exact package bytes as opened (GitHub issue #252 trust store).
    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }

    /// OOXML relationship type for embedded workbook `vbaProject.bin`.
    const VBA_PROJECT_REL: &'static str =
        "http://schemas.microsoft.com/office/2006/relationships/vbaProject";

    /// Path of the workbook's `vbaProject.bin` part if present via the OOXML `vbaProject` relationship.
    pub fn workbook_vba_part(&self) -> Result<Option<String>, Error> {
        let SourceMap::Workbook(map) = &self.map else {
            return Ok(None);
        };
        let mut projects = self
            .package
            .relationships(&map.workbook)?
            .into_iter()
            .filter(|rel| rel.kind == Self::VBA_PROJECT_REL);
        let Some(project) = projects.next() else {
            return Ok(None);
        };
        if projects.next().is_some() {
            return Err(Error::new("Workbook has more than one VBA project relationship"));
        }
        let part = project
            .target_part(&map.workbook)
            .ok_or_else(|| Error::new("Workbook VBA project has an external target"))?;
        Ok(Some(part))
    }

    /// Whether this workbook package contains an embedded `vbaProject.bin` part.
    /// Fails closed (`true`) if the workbook has malformed/duplicate `vbaProject` relationships so
    /// the disabled-by-default macro warning is never silently suppressed.
    pub fn has_vba_project(&self) -> bool {
        match self.workbook_vba_part() {
            Ok(Some(part)) => self.package.contains(&part),
            Ok(None) => false,
            Err(_) => true,
        }
    }

    /// Read the raw `vbaProject.bin` CFB bytes if this workbook contains a VBA project.
    pub fn vba_project_bytes(&self) -> Result<Option<Vec<u8>>, Error> {
        let Some(part) = self.workbook_vba_part()? else {
            return Ok(None);
        };
        if !self.package.contains(&part) {
            return Ok(None);
        }
        Ok(Some(self.package.read(&part)?))
    }

    /// Return a cloned `Source` with `vbaProject.bin` installed or updated and macro-enabled content type set.
    pub fn with_vba_project(&self, vba_bytes: Vec<u8>) -> Result<Source, Error> {
        const VBA_TYPE: &str = "application/vnd.ms-office.vbaProject";
        const XLSM_TYPE: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
        let SourceMap::Workbook(map) = &self.map else {
            return Err(Error::new("VBA project is only supported on workbooks"));
        };
        let mut next = self.clone();
        let part = match next.workbook_vba_part()? {
            Some(existing) => existing,
            None => {
                let target_part = map.workbook.rsplit_once('/').map_or_else(
                    || "vbaProject.bin".to_owned(),
                    |(parent, _)| format!("{parent}/vbaProject.bin"),
                );
                next.package
                    .add_relationship(&map.workbook, Self::VBA_PROJECT_REL, "vbaProject.bin", false)?;
                target_part
            }
        };
        next.package.set_bytes(&part, vba_bytes);
        next.package.set_override(&part, VBA_TYPE)?;
        next.package.set_override(&map.workbook, XLSM_TYPE)?;
        Ok(next)
    }

    /// The file as read, with the theme `colors`, `fonts`, and optional `effects` written in.
    fn themed_bytes(&self, colors: &[(String, ibis_doc_model::Rgb)], fonts: Option<&ibis_doc_model::ThemeFonts>, effects: Option<&str>) -> Result<Vec<u8>, Error> {
        let SourceMap::Presentation(map) = &self.map else { return Err(unsupported("テーマ")) };
        let mut package = self.package.clone();
        pptx_theme::write(&mut package, &map.presentation, colors, fonts)?;
        if let Some(effects) = effects {
            pptx_theme::write_effects(&mut package, &map.presentation, Some(effects))?;
        }
        Ok(package.save(SaveOptions::default())?)
    }

    /// The source for the file with the theme of `current`: the themes written, the baseline read back; the new slides and charts stay.
    fn themed(&self, current: &Presentation) -> Result<Source, Error> {
        let data = self.themed_bytes(&current.theme_colors, current.theme_fonts.as_ref(), current.theme_effects.as_deref())?;
        let opened = open(data)?;
        let mut source = opened.source;
        source.new_slides = self.new_slides.clone();
        let (new_charts, chart_data) = self.charts_in_theme(current);
        source.new_charts = Arc::new(std::sync::Mutex::new(new_charts));
        source.chart_data = Arc::new(std::sync::Mutex::new(chart_data));
        Ok(source)
    }

    /// The charts made and the chart data edited since the file was read, as they look in the theme of `current`: what a chart is compared with to see what was changed in it
    /// (else its colours that follow the theme count as changes to the chart: K0347). A chart that `current` holds in the look it was recorded in (one a Marp deck makes) is
    /// compared in that look.
    fn charts_in_theme(&self, current: &Presentation) -> (std::collections::HashMap<ibis_doc_model::ShapeId, NewChartEntry>, pptx_chart_data::ChartDataEdits) {
        let retheme = |chart: &mut ibis_doc_model::Chart| {
            chart.retheme(&current.theme_colors);
            chart.retheme_fonts(current.theme_fonts.as_ref());
        };
        let mut new_charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut chart_data = self.chart_data.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for shape in current.slides.iter().flat_map(|s| &s.shapes) {
            let ibis_doc_model::ShapeKind::Chart(now) = &shape.kind else { continue };
            if !new_charts.contains_key(&shape.id) && !chart_data.contains_key(&shape.id) {
                continue;
            }
            let mut themed = (**now).clone();
            retheme(&mut themed);
            if themed != **now {
                continue;
            }
            new_charts.get_mut(&shape.id).and_then(|e| e.template.as_mut()).into_iter().for_each(retheme);
            chart_data.get_mut(&shape.id).into_iter().flatten().for_each(|(chart, _)| retheme(chart));
        }
        (new_charts, chart_data)
    }

    /// テーマの色・フォント: the commands that give `current` the theme
    /// `colors` and `fonts`, with the shapes, backgrounds, backdrops and
    /// layouts it draws in the new colours (shapes the model has changed
    /// since it was read keep what they have).
    pub fn retheme(&self, current: &Presentation, colors: Vec<(String, ibis_doc_model::Rgb)>, fonts: Option<ibis_doc_model::ThemeFonts>) -> Result<Vec<ibis_doc_model::Command>, Error> {
        use ibis_doc_model::Command;
        let before = crate::read(&self.themed_bytes(&current.theme_colors, current.theme_fonts.as_ref(), current.theme_effects.as_deref())?)?;
        let after = crate::read(&self.themed_bytes(&colors, fonts.as_ref(), current.theme_effects.as_deref())?)?;
        // The shapes the model has changed since it was read (and so the file cannot redraw) follow the theme as the command gives it.
        let mut themed = current.clone();
        let _ = themed.apply(Command::SetTheme { colors: colors.clone(), fonts: fonts.clone() });
        let mut commands = vec![Command::SetTheme { colors, fonts }];
        for slide in &current.slides {
            let (Some(was), Some(now)) = (before.slide(slide.id), after.slide(slide.id)) else { continue };
            let mut new = themed.slide(slide.id).unwrap_or(slide).clone();
            for (shape, kept) in new.shapes.iter_mut().zip(&slide.shapes) {
                let (Some(old), Some(fresh)) = (was.shape(kept.id), now.shape(kept.id)) else { continue };
                let mut same = old.clone();
                same.frame = kept.frame;
                if same == *kept {
                    let frame = kept.frame;
                    *shape = fresh.clone();
                    shape.frame = frame;
                }
            }
            if slide.background == was.background { new.background = now.background.clone(); }
            new.backdrop = now.backdrop.iter().map(|s| { let mut s = s.clone(); s.frame = current.layout_scale.rect(s.frame); s }).collect();
            if new != *slide { commands.push(Command::SetSlide { slide: new }); }
        }
        let layouts = after.layouts.iter().map(|l| l.scaled(current.layout_scale)).collect();
        commands.push(Command::SetLayouts { layouts, scale: current.layout_scale });
        Ok(commands)
    }

    /// Apply theme `colors` and `fonts` to only the specified slides (`slide_ids`).
    /// The shapes, backgrounds and backdrops of the specified slides are updated to
    /// their appearance under the new theme colors, while leaving the rest of the
    /// presentation intact.
    pub fn retheme_slides(&self, current: &Presentation, slide_ids: &[ibis_doc_model::SlideId], colors: Vec<(String, ibis_doc_model::Rgb)>, fonts: Option<ibis_doc_model::ThemeFonts>) -> Result<Vec<ibis_doc_model::Command>, Error> {
        use ibis_doc_model::Command;
        let before = crate::read(&self.themed_bytes(&current.theme_colors, current.theme_fonts.as_ref(), None)?)?;
        let after = crate::read(&self.themed_bytes(&colors, fonts.as_ref(), None)?)?;
        let mut commands = Vec::new();
        for slide in &current.slides {
            if !slide_ids.contains(&slide.id) { continue; }
            let (Some(was), Some(now)) = (before.slide(slide.id), after.slide(slide.id)) else { continue };
            let mut new = slide.clone();
            for shape in &mut new.shapes {
                let (Some(old), Some(fresh)) = (was.shape(shape.id), now.shape(shape.id)) else { continue };
                let mut same = old.clone();
                same.frame = shape.frame;
                if same == *shape {
                    let frame = shape.frame;
                    *shape = fresh.clone();
                    shape.frame = frame;
                    // The presentation's theme stays as it was (only these slides take the colours): a shape whose colours the palette changes keeps the new colours themselves, not
                    // references that the file read again would work out under the presentation's theme (#389 keeps the references a file has). A shape the palette does not
                    // change is left exactly as it was: its references still work out to the colours it has (the slide chosen with nothing to recolour does not change).
                    if *shape != same {
                        shape.detach_theme_colors();
                    }
                }
            }
            if slide.background == was.background && now.background != was.background {
                new.background = now.background.clone();
                new.background.detach_theme_colors();
            }
            new.backdrop = now.backdrop.iter().map(|s| { let mut s = s.clone(); s.frame = current.layout_scale.rect(s.frame); s }).collect();
            if new != *slide { commands.push(Command::SetSlide { slide: new }); }
        }
        Ok(commands)
    }

    /// テーマ効果 (Theme Effects: `a:fmtScheme`): the commands that give `current` the new
    /// theme effect preset, re-evaluating shapes styled with theme effects.
    pub fn retheme_effects(&self, current: &Presentation, effects: &str) -> Result<Vec<ibis_doc_model::Command>, Error> {
        use ibis_doc_model::Command;
        let before = crate::read(&self.themed_bytes(&current.theme_colors, current.theme_fonts.as_ref(), current.theme_effects.as_deref())?)?;
        let after = crate::read(&self.themed_bytes(&current.theme_colors, current.theme_fonts.as_ref(), Some(effects))?)?;
        let mut commands = vec![Command::SetThemeEffects { name: Some(effects.to_string()) }];
        for slide in &current.slides {
            let (Some(was), Some(now)) = (before.slide(slide.id), after.slide(slide.id)) else { continue };
            let mut new = slide.clone();
            for shape in &mut new.shapes {
                let (Some(old), Some(fresh)) = (was.shape(shape.id), now.shape(shape.id)) else { continue };
                let mut same = old.clone();
                same.frame = shape.frame;
                if same == *shape {
                    let frame = shape.frame;
                    *shape = fresh.clone();
                    shape.frame = frame;
                }
            }
            if slide.background == was.background { new.background = now.background.clone(); }
            new.backdrop = now.backdrop.iter().map(|s| { let mut s = s.clone(); s.frame = current.layout_scale.rect(s.frame); s }).collect();
            if new != *slide { commands.push(Command::SetSlide { slide: new }); }
        }
        let layouts = after.layouts.iter().map(|l| l.scaled(current.layout_scale)).collect();
        commands.push(Command::SetLayouts { layouts, scale: current.layout_scale });
        Ok(commands)
    }


    /// The content controls for text only that the last save wrote as rich text ones, by name: what was put in them (a link, a field...) is something Word does not open in one for text (K0433).
    pub fn controls_made_rich(&self) -> Vec<String> {
        self.made_rich.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// A save begins, of any format (one of text has no controls to say anything about).
    pub fn forget_controls_made_rich(&self) {
        self.made_rich.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn save_as_is(&self, current: &Presentation, options: SaveOptions) -> Result<Vec<u8>, Error> {
        let mut package = self.package.clone();
        self.write_changes_into(&mut package, current)?;
        Ok(package.save(options)?)
    }

    /// Whether the file's original parts are read by position from the file (`open_package_file`): saving it by `save_streaming` does not hold the saved file in memory.
    pub fn is_file_backed(&self) -> bool {
        self.package.is_file_backed()
    }

    /// `save` put on `stream` as the file is made (#323 (d)), the same bytes: `Ok(None)` when this save has a step that is made in memory (the theme changed: the file is written and read
    /// again), which the caller does by `save`.
    pub fn save_streaming(&self, current: &Presentation, options: SaveOptions, stream: impl std::io::Write + Send + 'static) -> Result<Option<u64>, Error> {
        if let SourceMap::Presentation(_) = &self.map
            && (current.theme_colors != self.baseline.theme_colors || current.theme_fonts != self.baseline.theme_fonts || current.theme_effects != self.baseline.theme_effects)
        {
            return Ok(None);
        }
        let mut package = self.package.clone();
        self.write_changes_into(&mut package, current)?;
        Ok(Some(package.save_streaming(options, stream)?))
    }

    /// The changes from the baseline to `current` written into `package` (a copy of the one that was read), and nothing kept of what they took out (K0372, K0374): a text that was replaced
    /// or a picture that was deleted is not to be found in the saved file.
    fn write_changes_into(&self, package: &mut Package, current: &Presentation) -> Result<(), Error> {
        self.write_edits_into(package, current)?;
        if let SourceMap::Document(_) = &self.map {
            let made = text_only_controls::make_rich(package, &self.package)?;
            *self.made_rich.lock().unwrap_or_else(|e| e.into_inner()) = made;
        }
        left_behind::take_out(package, &self.package, &self.map, current)
    }

    fn write_edits_into(&self, package: &mut Package, current: &Presentation) -> Result<(), Error> {
        match &self.map {
            SourceMap::Presentation(map) => {
                let new_slides = self.new_slides.lock().unwrap_or_else(|e| e.into_inner());
                let new_charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
                let chart_data = self.chart_data.lock().unwrap_or_else(|e| e.into_inner());
                pptx::write_changes(package, map, &self.baseline, current, &new_slides, &new_charts, &chart_data)?
            }
            SourceMap::Workbook(map) => {
                let chart_data = self.chart_data.lock().unwrap_or_else(|e| e.into_inner());
                let new_charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
                xlsx::write_changes(package, map, &self.baseline, current, &chart_data, &new_charts)?
            }
            SourceMap::Document(map) if current.theme_colors != self.baseline.theme_colors || current.theme_fonts != self.baseline.theme_fonts => {
                let (new_charts, chart_data) = self.charts_in_theme(current);
                docx::write_changes(package, map, &self.baseline, current, &new_charts, &chart_data)?
            }
            SourceMap::Document(map) => {
                let chart_data = self.chart_data.lock().unwrap_or_else(|e| e.into_inner());
                let new_charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
                docx::write_changes(package, map, &self.baseline, current, &new_charts, &chart_data)?
            }
        }
        Ok(())
    }
}

impl Source {
    /// 挿入 > グラフ: a new chart `id` in `frame` on slide `slide` of
    /// `current`, as PowerPoint makes one (a clustered column chart of its
    /// sample data, in an embedded workbook): written and read back, as the
    /// model holds it. Saving writes its chart part and the changes to it.
    pub fn new_chart(&self, current: &Presentation, slide: ibis_doc_model::SlideId, id: ibis_doc_model::ShapeId, frame: ibis_doc_model::EmuRect) -> Result<ibis_doc_model::Shape, Error> {
        self.new_chart_kind(current, slide, id, frame, NewChartKind::ClusteredColumn)
    }

    /// 挿入 > グラフ: a new chart of `kind` (`ClusteredColumn`, `Pie`, etc.)
    /// with its sample data in an embedded workbook.
    pub fn new_chart_kind(&self, current: &Presentation, slide: ibis_doc_model::SlideId, id: ibis_doc_model::ShapeId, frame: ibis_doc_model::EmuRect, kind: NewChartKind) -> Result<ibis_doc_model::Shape, Error> {
        if !matches!(self.map, SourceMap::Presentation(_)) {
            return Err(Error::new("プレゼンテーションではありません"));
        }
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのスライドがありません"))?;
        let empty = ibis_doc_model::Chart {
            groups: Vec::new(),
            axes: Vec::new(),
            legend: None,
            title: None,
            plot_area: None,
            background: ibis_doc_model::Fill::None,
            border: None,
            plot_background: ibis_doc_model::Fill::None,
            plot_border: None,
            disp_blanks_as: None,
            plot_vis_only: true,
            data_table: None,
            style: None,
            pivot_source: None,
            rounded_corners: false,
            title_overlay: false,
            ex: None,
            ex_format: None,
            excel_layout: false,
            word_layout: false,
            lang_is_ja: false,
            cell_refs: Vec::new(),
            ex_source: None,
        };
        let mut changed = current.clone();
        changed.slides[index].shapes.push(ibis_doc_model::Shape { id, frame, rotation: 0, flip_h: false, flip_v: false, kind: ibis_doc_model::ShapeKind::Chart(Box::new(empty)), floating: None });
        let lock = || self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
        lock().insert(id, NewChartEntry { kind, template: None, refs: Vec::new(), copy_of: None, foreign: None });
        let made = (|| {
            let again = crate::read(&self.save(&changed, SaveOptions::default())?)?;
            let read = again.slides.get(index).and_then(|s| s.shapes.last()).cloned().ok_or_else(|| Error::new("新しいグラフを読み直せません"))?;
            match &read.kind {
                ibis_doc_model::ShapeKind::Chart(c) => Ok(((**c).clone(), ibis_doc_model::Shape { id, ..read })),
                _ => Err(Error::new("新しいグラフを読み直せません")),
            }
        })();
        match made {
            Ok((chart, shape)) => {
                lock().insert(id, NewChartEntry { kind, template: Some(chart), refs: Vec::new(), copy_of: None, foreign: None });
                Ok(shape)
            }
            Err(e) => {
                lock().remove(&id);
                Err(e)
            }
        }
    }

    /// Chart `copy` was pasted from chart `original` of this file (⌘C, ⌘V): a copy of a chart inserted since is saved as that
    /// one is (its kind, template and cells); a copy of the file's own chart (workbook, document or presentation) as a copy of its part.
    pub fn note_chart_copy(&self, original: ibis_doc_model::ShapeId, copy: ibis_doc_model::ShapeId) {
        let mut charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = charts.get(&original).cloned() {
            charts.insert(copy, entry);
            return;
        }
        let known = match &self.map {
            SourceMap::Workbook(map) => map.charts.iter().any(|c| c.shape == original),
            SourceMap::Presentation(map) => map.shapes.contains_key(&original),
            SourceMap::Document(_) => true,
        };
        if known {
            charts.insert(copy, NewChartEntry { kind: NewChartKind::ClusteredColumn, template: None, refs: Vec::new(), copy_of: Some(original), foreign: None });
        }
    }

    /// Chart `shape` of `current` (workbook, presentation or document, as `current` has it now) for pasting into another file:
    /// the file saved, the chart's part in it and the chart read back. `None` where the file cannot be saved or the chart is not a part of it.
    pub fn foreign_chart(&self, current: &Presentation, shape: ibis_doc_model::ShapeId) -> Option<ForeignChart> {
        if let Some(flow) = current.flow.as_deref() {
            let mut list = Vec::new();
            docx::charts_in(&flow.body, &mut list);
            let ordinal = list.iter().position(|(id, _)| *id == shape)?;
            let data: Arc<[u8]> = self.save(current, SaveOptions::default()).ok()?.into();
            let opened = open(data.clone()).ok()?;
            let SourceMap::Document(map) = &opened.source.map else { return None };
            let flow2 = opened.presentation.flow.as_deref()?;
            let mut list2 = Vec::new();
            docx::charts_in(&flow2.body, &mut list2);
            let (_, chart) = list2.get(ordinal)?;
            let pkg = ibis_ooxml::Package::open(data.clone()).ok()?;
            let part = docx::chart_part_by_ordinal(&pkg, map, flow2, ordinal).ok()?;
            return Some(ForeignChart { data, part, chart: (*chart).clone(), path: None, name: String::new() });
        }
        let (slide, nth) = current.slides.iter().enumerate().find_map(|(i, s)| {
            let charts = s.shapes.iter().filter(|x| matches!(x.kind, ibis_doc_model::ShapeKind::Chart(_)));
            charts.enumerate().find(|(_, x)| x.id == shape).map(|(n, _)| (i, n))
        })?;
        let data: Arc<[u8]> = self.save(current, SaveOptions::default()).ok()?.into();
        let opened = open(data.clone()).ok()?;
        let again = opened.presentation.slides.get(slide)?.shapes.iter().filter(|x| matches!(x.kind, ibis_doc_model::ShapeKind::Chart(_))).nth(nth)?;
        let ibis_doc_model::ShapeKind::Chart(chart) = &again.kind else { return None };
        let part = match &opened.source.map {
            SourceMap::Workbook(map) => map.charts.iter().find(|c| c.shape == again.id)?.chart.clone(),
            SourceMap::Presentation(map) => {
                let src = map.shapes.get(&again.id)?;
                let pkg = ibis_ooxml::Package::open(data.clone()).ok()?;
                pptx_shapes::chart_part_at(&pkg, &src.part, &src.path).ok()?
            }
            _ => return None,
        };
        Some(ForeignChart { data, part, chart: (**chart).clone(), path: None, name: String::new() })
    }

    /// Chart `copy` was pasted from another file (`Source::foreign_chart` there): saving copies its part from that file.
    pub fn note_foreign_chart(&self, copy: ibis_doc_model::ShapeId, foreign: ForeignChart) {
        let mut charts = self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
        charts.insert(copy, NewChartEntry { kind: NewChartKind::ClusteredColumn, template: None, refs: Vec::new(), copy_of: None, foreign: Some(foreign) });
    }

    /// Whether chart `id` was inserted (挿入 > グラフ) since the file was opened: only such a chart's changes can be saved.
    pub fn has_new_chart(&self, id: ibis_doc_model::ShapeId) -> bool {
        self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id)
    }

    /// 挿入 > グラフ in a document: a new inline chart of `kind` with its sample data in an embedded workbook
    /// at `at` (in the body), `size` big, written and read back as the model holds it. The shape's id is `id`.
    /// Saving writes its chart part and the changes made to it since.
    pub fn new_doc_chart(&self, current: &Presentation, at: ibis_doc_model::FlowPos, id: ibis_doc_model::ShapeId, size: ibis_doc_model::EmuSize, kind: NewChartKind) -> Result<ibis_doc_model::Shape, Error> {
        use ibis_doc_model::{FlowCommand, FlowRunKind, ShapeKind};
        if !matches!(self.map, SourceMap::Document(_)) {
            return Err(Error::new("文書ではありません"));
        }
        // limit-ok: walks the document model, whose groups and tables nest at most `MAX_PARSE_DEPTH` / `MAX_TABLE_NESTING` (readers and commands keep to it)
        fn charts(blocks: &[ibis_doc_model::Block], out: &mut Vec<ibis_doc_model::Shape>) {
            for b in blocks {
                match b {
                    ibis_doc_model::Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(s) = &r.kind && matches!(s.kind, ShapeKind::Chart(_)) {
                                out.push((**s).clone());
                            }
                        }
                    }
                    ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| charts(&c.blocks, out)),
                }
            }
        }
        let flow = current.flow.as_ref().ok_or_else(|| Error::new("文書ではありません"))?;
        let shape = ibis_doc_model::Shape { id, frame: ibis_doc_model::EmuRect::new(0, 0, size.width, size.height), rotation: 0, flip_h: false, flip_v: false, kind: ShapeKind::Chart(Box::new(ibis_doc_model::Chart::empty())), floating: None };
        let mut changed = current.clone();
        let mut doc = (**flow).clone();
        ibis_doc_model::flow_command::apply_to(&mut doc, FlowCommand::InsertChart { at, shape: Box::new(shape) }).map_err(|_| Error::new("ここにはグラフを挿入できません"))?;
        let mut before = Vec::new();
        charts(&doc.body, &mut before);
        let ordinal = before.iter().position(|s| s.id == id).ok_or_else(|| Error::new("ここにはグラフを挿入できません"))?;
        changed.flow = Some(std::sync::Arc::new(doc));
        let lock = || self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
        lock().insert(id, NewChartEntry { kind, template: None, refs: Vec::new(), copy_of: None, foreign: None });
        let made = (|| {
            let again = crate::read(&self.save(&changed, SaveOptions::default())?)?;
            let mut read = Vec::new();
            charts(&again.flow.as_ref().ok_or_else(|| Error::new("新しいグラフを読み直せません"))?.body, &mut read);
            let read = read.get(ordinal).cloned().ok_or_else(|| Error::new("新しいグラフを読み直せません"))?;
            match &read.kind {
                ShapeKind::Chart(c) => Ok(((**c).clone(), ibis_doc_model::Shape { id, frame: ibis_doc_model::EmuRect::new(0, 0, size.width, size.height), floating: None, ..read })),
                _ => Err(Error::new("新しいグラフを読み直せません")),
            }
        })();
        match made {
            Ok((chart, shape)) => {
                lock().insert(id, NewChartEntry { kind, template: Some(chart), refs: Vec::new(), copy_of: None, foreign: None });
                Ok(shape)
            }
            Err(e) => {
                lock().remove(&id);
                Err(e)
            }
        }
    }

    /// 挿入 > グラフ in a workbook: a new chart of `kind` on sheet `slide`
    /// of `current` over the cells `refs` name (the series by columns or
    /// rows: see [`pptx_chart_data::refs_for_range`]), no workbook of its
    /// own. Written and read back for its look, then valued from the cells.
    /// Saving writes its chart part and the changes made to it since.
    pub fn new_sheet_chart(&self, current: &Presentation, slide: ibis_doc_model::SlideId, id: ibis_doc_model::ShapeId, frame: ibis_doc_model::EmuRect, kind: NewChartKind, refs: Vec<pptx_chart_data::SeriesRefs>) -> Result<ibis_doc_model::Shape, Error> {
        self.new_sheet_chart_rows(current, slide, id, frame, kind, refs, None)
    }

    /// [`Source::new_sheet_chart`] for a picture of the chart (the 挿入 > グラフ menu's tiles): the workbook that is
    /// written and read back for the chart's look holds only the rows up to `last_row` of each sheet, so the cost
    /// follows the rows the picture shows and not the size of the sheets (#203). `refs` must lie within them.
    pub fn new_sheet_chart_preview(&self, current: &Presentation, slide: ibis_doc_model::SlideId, id: ibis_doc_model::ShapeId, frame: ibis_doc_model::EmuRect, kind: NewChartKind, refs: Vec<pptx_chart_data::SeriesRefs>, last_row: u32) -> Result<ibis_doc_model::Shape, Error> {
        self.new_sheet_chart_rows(current, slide, id, frame, kind, refs, Some(last_row))
    }

    /// Forget the new chart `id` that `new_sheet_chart_preview` made (a picture that is made, drawn and not inserted: nothing is left of it in the source).
    pub fn forget_new_chart(&self, id: ibis_doc_model::ShapeId) {
        self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    fn new_sheet_chart_rows(&self, current: &Presentation, slide: ibis_doc_model::SlideId, id: ibis_doc_model::ShapeId, frame: ibis_doc_model::EmuRect, kind: NewChartKind, refs: Vec<pptx_chart_data::SeriesRefs>, last_row: Option<u32>) -> Result<ibis_doc_model::Shape, Error> {
        if !matches!(self.map, SourceMap::Workbook(_)) {
            return Err(Error::new("ブックではありません"));
        }
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのシートがありません"))?;
        let empty = ibis_doc_model::Chart {
            groups: Vec::new(),
            axes: Vec::new(),
            legend: None,
            title: None,
            plot_area: None,
            background: ibis_doc_model::Fill::None,
            border: None,
            plot_background: ibis_doc_model::Fill::None,
            plot_border: None,
            disp_blanks_as: None,
            plot_vis_only: true,
            data_table: None,
            style: None,
            pivot_source: None,
            rounded_corners: false,
            title_overlay: false,
            ex: None,
            ex_format: None,
            excel_layout: false,
            word_layout: false,
            lang_is_ja: false,
            cell_refs: Vec::new(),
            ex_source: None,
        };
        let mut changed = current.clone();
        if let Some(last_row) = last_row {
            for shape in changed.slides.iter_mut().flat_map(|s| s.shapes.iter_mut()) {
                if let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut shape.kind
                    && sheet.cells.last().is_some_and(|c| c.row > last_row)
                {
                    let kept = sheet.cells_in_rows(0, last_row).to_vec();
                    std::sync::Arc::make_mut(sheet).cells = kept.into();
                }
            }
        }
        changed.slides[index].shapes.push(ibis_doc_model::Shape { id, frame, rotation: 0, flip_h: false, flip_v: false, kind: ibis_doc_model::ShapeKind::Chart(Box::new(empty)), floating: None });
        let lock = || self.new_charts.lock().unwrap_or_else(|e| e.into_inner());
        lock().insert(id, NewChartEntry { kind, template: None, refs: refs.clone(), copy_of: None, foreign: None });
        let made = (|| {
            let again = crate::read(&self.save(&changed, SaveOptions::default())?)?;
            let read = again.slides.get(index).and_then(|s| s.shapes.last()).cloned().ok_or_else(|| Error::new("新しいグラフを読み直せません"))?;
            match &read.kind {
                ibis_doc_model::ShapeKind::Chart(c) => Ok(((**c).clone(), read)),
                _ => Err(Error::new("新しいグラフを読み直せません")),
            }
        })();
        match made {
            Ok((template, read)) => {
                // A chartEx chart (waterfall…) was read back with its cells' values cached: it is that.
                let mut chart = if kind.is_chart_ex() || refs.is_empty() { template.clone() } else { pptx_chart_data::sheet_chart_from_data(&template, current, &refs) };
                // A series with no name cell is named by its number, as Excel does ("系列1"), not by the template's sample name.
                if !kind.is_chart_ex() {
                    for (i, (series, r)) in chart.groups.iter_mut().flat_map(|g| g.series.iter_mut()).zip(refs.iter()).enumerate() {
                        if r.name.is_none() {
                            series.name = crate::series_name(i + 1); // i18n-ok（文書に保存する名前）
                        }
                    }
                }
                lock().insert(id, NewChartEntry { kind, template: Some(template), refs, copy_of: None, foreign: None });
                Ok(ibis_doc_model::Shape { id, kind: ibis_doc_model::ShapeKind::Chart(Box::new(chart)), ..read })
            }
            Err(e) => {
                lock().remove(&id);
                Err(e)
            }
        }
    }

    /// The slide parts of a file's slides, in their order (for pasting its
    /// slides into another file: see [`Source::paste_slide`]).
    pub fn slide_parts(&self, presentation: &Presentation) -> Vec<Option<String>> {
        let SourceMap::Presentation(map) = &self.map else { return Vec::new() };
        presentation.slides.iter().map(|s| map.slides.get(&s.id).map(|src| src.part.clone())).collect()
    }

    /// スライドの貼り付け from another file (貼り付け先のテーマを使用): a
    /// new slide `id` at `index` of `current` made of `foreign`'s slide
    /// part (its shapes, pictures, charts…), following layout `layout` of
    /// this file: written and read back, its shapes numbered by `new_id`.
    /// Saving copies the part so, and writes the changes made to it since.
    /// Also returns the media (pictures) it shows, to add to the model, and
    /// the layouts it brings (keeping its formatting: its master's), to add
    /// to the model's.
    pub fn paste_slide(
        &self,
        current: &Presentation,
        index: usize,
        id: ibis_doc_model::SlideId,
        layout: ibis_doc_model::LayoutId,
        foreign: ForeignSlide,
        mut new_id: impl FnMut() -> ibis_doc_model::ShapeId,
    ) -> Result<(ibis_doc_model::Slide, Vec<ibis_doc_model::Media>, Vec<ibis_doc_model::Layout>), Error> {
        if !matches!(self.map, SourceMap::Presentation(_)) {
            return Err(Error::new("プレゼンテーションではありません"));
        }
        let layout = current.layout(layout).ok_or_else(|| Error::new("そのレイアウトがありません"))?;
        let index = index.min(current.slides.len());
        let mut changed = current.clone();
        changed.slides.insert(index, ibis_doc_model::Slide::from_layout(id, layout));
        let lock = || self.new_slides.lock().unwrap_or_else(|e| e.into_inner());
        lock().insert(id, pptx::NewSlide { shapes: Vec::new(), groups: Vec::new(), animations: Vec::new(), sources: Default::default(), foreign: Some(foreign.clone()) });
        let made = (|| {
            let opened = open(self.save(&changed, SaveOptions::default())?)?;
            let SourceMap::Presentation(map) = &opened.source.map else { return Err(Error::new("読み直せません")) };
            let again = opened.presentation.slides.get(index).ok_or_else(|| Error::new("貼り付けたスライドを読み直せません"))?;
            let mut ids: std::collections::HashMap<ibis_doc_model::ShapeId, ibis_doc_model::ShapeId> = std::collections::HashMap::new();
            for shape in &again.shapes {
                ids.insert(shape.id, new_id());
            }
            let sources = again.shapes.iter().filter_map(|s| Some((ids[&s.id], map.shapes.get(&s.id)?.clone()))).collect();
            let mut slide = renumbered(again, id, &ids);
            // The layouts it brings: the read-back file's after this file's
            // (its master is added last), numbered here.
            let mut layouts: Vec<ibis_doc_model::Layout> = opened.presentation.layouts.iter().skip(current.layouts.len()).cloned().collect();
            let mut layout_ids = std::collections::HashMap::new();
            for l in &mut layouts {
                let fresh = ibis_doc_model::LayoutId(new_id().0);
                layout_ids.insert(l.id, fresh);
                l.id = fresh;
                l.master = None;
            }
            // This file's layout (the read-back file numbers its own).
            slide.layout = match again.layout.and_then(|l| layout_ids.get(&l)) {
                Some(own) => Some(*own),
                None => Some(layout.id),
            };
            // The pictures it and its layouts show (wherever a media id is named).
            let named = format!("{slide:?}{layouts:?}");
            let media: Vec<ibis_doc_model::Media> = opened.presentation.media.iter().filter(|m| named.contains(&format!("{:?}", m.id))).cloned().collect();
            Ok((slide, sources, media, layouts))
        })();
        match made {
            Ok((slide, sources, media, layouts)) => {
                lock().insert(id, pptx::NewSlide { shapes: slide.shapes.clone(), groups: slide.groups.clone(), animations: slide.animations.clone(), sources, foreign: Some(foreign) });
                Ok((slide, media, layouts))
            }
            Err(e) => {
                lock().remove(&id);
                Err(e)
            }
        }
    }

    /// A new slide `id` to put at `index` of `current`, following layout
    /// `layout` with its placeholders empty, as PowerPoint makes one
    /// (新しいスライド): the file is written with it and the slide read back
    /// for them (their places, text formats and prompts), its shapes
    /// numbered by `new_id`. Saving writes them as the placeholders they are.
    pub fn new_slide(
        &self,
        current: &Presentation,
        index: usize,
        id: ibis_doc_model::SlideId,
        layout: ibis_doc_model::LayoutId,
        mut new_id: impl FnMut() -> ibis_doc_model::ShapeId,
    ) -> Result<ibis_doc_model::Slide, Error> {
        if !matches!(self.map, SourceMap::Presentation(_)) {
            return Err(Error::new("プレゼンテーションではありません"));
        }
        let layout = current.layout(layout).ok_or_else(|| Error::new("そのレイアウトがありません"))?;
        let index = index.min(current.slides.len());
        let mut changed = current.clone();
        changed.slides.insert(index, ibis_doc_model::Slide::from_layout(id, layout));
        let lock = || self.new_slides.lock().unwrap_or_else(|e| e.into_inner());
        lock().insert(id, pptx::NewSlide::default());
        let made = (|| {
            let opened = open(self.save(&changed, SaveOptions::default())?)?;
            let SourceMap::Presentation(map) = &opened.source.map else { return Err(Error::new("読み直せません")) };
            let again = opened.presentation.slides.get(index).ok_or_else(|| Error::new("新しいスライドを読み直せません"))?;
            let mut slide = ibis_doc_model::Slide::from_layout(id, layout);
            let mut sources = std::collections::HashMap::new();
            let mut ids = std::collections::HashMap::new();
            for shape in &again.shapes {
                let fresh = new_id();
                ids.insert(shape.id, fresh);
                if let Some(source) = map.shapes.get(&shape.id) {
                    sources.insert(fresh, source.clone());
                }
                slide.shapes.push(ibis_doc_model::Shape { id: fresh, ..shape.clone() });
            }
            slide.placeholders = again.placeholders.iter().filter_map(|(k, v)| Some((*ids.get(k)?, v.clone()))).collect();
            slide.shape_names = again.shape_names.iter().filter_map(|(k, v)| Some((*ids.get(k)?, v.clone()))).collect();
            slide.hidden_shapes = again.hidden_shapes.iter().filter_map(|k| ids.get(k).copied()).collect();
            slide.shape_links = again.shape_links.iter().filter_map(|(k, v)| Some((*ids.get(k)?, v.clone()))).collect();
            slide.shape_link_tooltips = again.shape_link_tooltips.iter().filter_map(|(k, v)| Some((*ids.get(k)?, v.clone()))).collect();
            slide.aspect_locked = again.aspect_locked.iter().filter_map(|k| ids.get(k).copied()).collect();
            slide.shape_alt_texts = again.shape_alt_texts.iter().filter_map(|(k, v)| Some((*ids.get(k)?, v.clone()))).collect();
            slide.decorative_shapes = again.decorative_shapes.iter().filter_map(|k| ids.get(k).copied()).collect();
            slide.ibis_wrap = again.ibis_wrap.iter().filter_map(|(k, v)| Some((*ids.get(k)?, *v))).collect();
            slide.ibis_wrap_ignore = again.ibis_wrap_ignore.iter().filter_map(|k| ids.get(k).copied()).collect();
            slide.text_chains = again.text_chains.iter().map(|c| ibis_doc_model::TextChain { boxes: c.boxes.iter().filter_map(|k| ids.get(k).copied()).collect(), joined: c.joined.clone(), padding: c.padding.clone() }).filter(|c| c.boxes.len() == c.joined.len()).collect();
            Ok((slide, sources))
        })();
        match made {
            Ok((slide, sources)) => {
                lock().insert(id, pptx::NewSlide { shapes: slide.shapes.clone(), groups: slide.groups.clone(), animations: slide.animations.clone(), sources, foreign: None });
                Ok(slide)
            }
            Err(e) => {
                lock().remove(&id);
                Err(e)
            }
        }
    }

    /// Slide `slide` of `current` following layout `layout` (レイアウトの
    /// 適用, see `Presentation::with_layout`), with what it inherits from
    /// the new layout and master (text formats, theme colours): the file is
    /// written with the change and the slide read back for that.
    pub fn with_layout(&self, current: &Presentation, slide: ibis_doc_model::SlideId, layout: ibis_doc_model::LayoutId) -> Result<ibis_doc_model::Slide, Error> {
        let mut last = current.slides.iter().flat_map(|s| s.shapes.iter()).map(|s| s.id.0).max().unwrap_or(0);
        self.with_layout_ids(current, slide, layout, &mut || {
            last += 1;
            ibis_doc_model::ShapeId(last)
        })
    }

    /// [`Source::with_layout`], numbering the empty placeholders the new
    /// layout adds by `new_id` (see `Presentation::with_layout_ids`).
    pub fn with_layout_ids(&self, current: &Presentation, slide: ibis_doc_model::SlideId, layout: ibis_doc_model::LayoutId, new_id: &mut dyn FnMut() -> ibis_doc_model::ShapeId) -> Result<ibis_doc_model::Slide, Error> {
        let mut new = current.with_layout_ids(slide, layout, new_id).ok_or_else(|| Error::new("そのスライドかレイアウトがありません"))?;
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのスライドがありません"))?;
        let mut changed = current.clone();
        changed.slides[index] = new.clone();
        let data = self.save(&changed, SaveOptions::default())?;
        let reread = crate::read(&data)?;
        let Some(again) = reread.slides.get(index) else { return Ok(new) };
        if again.shapes.len() != new.shapes.len() {
            return Ok(new);
        }
        // Everything as read back (the new layout and master give text its
        // format, and colours their theme), under the model's ids.
        // A chart that was added or whose data was edited stays the chart it was recorded as: the save finds its workbook by it (K0347).
        let recorded = |id: ibis_doc_model::ShapeId| self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id) || self.chart_data.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id);
        for (shape, read) in new.shapes.iter_mut().zip(&again.shapes) {
            let before = std::mem::replace(shape, read.clone());
            shape.id = before.id;
            if matches!(before.kind, ibis_doc_model::ShapeKind::Chart(_)) && recorded(before.id) {
                shape.kind = before.kind;
            }
        }
        new.background = again.background.clone();
        Ok(new)
    }
}

impl Source {
    /// データの編集: chart `shape` of slide `slide` of `current` as its
    /// workbook and the references its series take their data from (as
    /// saving `current` writes them); a workbook made from the chart's data
    /// for a chart with none.
    pub fn chart_data(&self, current: &Presentation, slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId) -> Result<pptx_chart_data::ChartData, Error> {
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのスライドがありません"))?;
        let at = current.slides[index].shape_index(shape).ok_or_else(|| Error::new("その図形がありません"))?;
        let ibis_doc_model::ShapeKind::Chart(chart) = &current.slides[index].shapes[at].kind else { return Err(Error::new("グラフではありません")) };
        let again = open(self.save(current, SaveOptions::default())?)?;
        let SourceMap::Presentation(map) = &again.source.map else { return Err(Error::new("プレゼンテーションではありません")) };
        let read = again.presentation.slides.get(index).filter(|s| s.shapes.len() == current.slides[index].shapes.len()).ok_or_else(|| Error::new("読み直せません"))?;
        let source = map.shapes.get(&read.shapes[at].id).ok_or_else(|| Error::new("グラフの部品がありません"))?;
        let part = pptx_shapes::chart_part_at(&again.source.package, &source.part, &source.path)?;
        pptx_chart_data::read_chart_data(&again.source.package, &part, chart)
    }

    /// データの編集 of a chart in a document: chart `shape` of `current` as its workbook and the references its
    /// series take their data from (as saving `current` writes them); a workbook made from the chart's data for
    /// a chart with none.
    pub fn doc_chart_data(&self, current: &Presentation, shape: ibis_doc_model::ShapeId) -> Result<pptx_chart_data::ChartData, Error> {
        // limit-ok: walks a document tree whose nest is kept by every reader and command (`MAX_TABLE_NESTING`, `valid_groups`)
        fn charts<'a>(blocks: &'a [ibis_doc_model::Block], out: &mut Vec<(ibis_doc_model::ShapeId, &'a ibis_doc_model::Chart)>) {
            for b in blocks {
                match b {
                    ibis_doc_model::Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let ibis_doc_model::FlowRunKind::Shape(s) = &r.kind && let ibis_doc_model::ShapeKind::Chart(c) = &s.kind {
                                out.push((s.id, c));
                            }
                        }
                    }
                    ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| charts(&c.blocks, out)),
                }
            }
        }
        let flow = current.flow.as_ref().ok_or_else(|| Error::new("文書ではありません"))?;
        let mut all = Vec::new();
        charts(&flow.body, &mut all);
        let ordinal = all.iter().position(|(id, _)| *id == shape).ok_or_else(|| Error::new("グラフではありません"))?;
        let chart = all[ordinal].1;
        let again = open(self.save(current, SaveOptions::default())?)?;
        let SourceMap::Document(map) = &again.source.map else { return Err(Error::new("文書ではありません")) };
        let reread = again.presentation.flow.as_ref().ok_or_else(|| Error::new("読み直せません"))?;
        let part = docx::chart_part_by_ordinal(&again.source.package, map, reread, ordinal)?;
        pptx_chart_data::read_chart_data(&again.source.package, &part, chart)
    }

    /// Whether this source is an actual spreadsheet workbook file (not a plain-text CSV fallback or another format).
    pub fn is_workbook_file(&self) -> bool {
        !self.from_text && self.kind == Kind::Workbook
    }

    /// Shared cached check for `chart_data_editable` and `doc_chart_data_editable` (K0235):
    /// returns false for chartEx, zero-series charts, broken chart-part references, or unopenable/non-workbook data.
    fn chart_workbook_editable(&self, shape: ibis_doc_model::ShapeId, chart: &ibis_doc_model::Chart, part: Option<Result<String, Error>>) -> bool {
        if chart.ex.is_some() || !chart.groups.iter().any(|g| !g.series.is_empty()) {
            return false;
        }
        if self.chart_data.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&shape)
            || self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&shape)
        {
            return true;
        }
        if let Some(&ok) = self.chart_workbook_ok.lock().unwrap_or_else(|e| e.into_inner()).get(&shape) {
            return ok;
        }
        let ok = match part {
            Some(Ok(part)) => pptx_chart_data::read_chart_data(&self.package, &part, chart)
                .and_then(|data| open(data.workbook))
                .is_ok_and(|o| o.source.is_workbook_file()),
            Some(Err(_)) => false,
            None => pptx_chart_data::workbook_from_chart(chart)
                .and_then(|data| open(data.workbook))
                .is_ok_and(|o| o.source.is_workbook_file()),
        };
        self.chart_workbook_ok.lock().unwrap_or_else(|e| e.into_inner()).insert(shape, ok);
        ok
    }

    /// Whether データの編集… can open chart `shape` on `slide` of `current` (K0235): not chartEx,
    /// at least one series, and its workbook (embedded or fallback) opens cleanly. Cached per shape
    /// without re-saving the file so menu construction stays O(1).
    pub fn chart_data_editable(&self, current: &Presentation, slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId) -> bool {
        let Some(ibis_doc_model::ShapeKind::Chart(chart)) = current.slide(slide).and_then(|s| s.shape(shape)).map(|s| &s.kind) else {
            return false;
        };
        let part = match &self.map {
            SourceMap::Presentation(map) => map.shapes.get(&shape).map(|src| pptx_shapes::chart_part_at(&self.package, &src.part, &src.path)),
            _ => return false,
        };
        self.chart_workbook_editable(shape, chart, part)
    }

    /// Whether データの編集… can open document chart `shape` of `current` (K0235): not chartEx,
    /// at least one series, and its workbook (embedded or fallback) opens cleanly.
    pub fn doc_chart_data_editable(&self, current: &Presentation, shape: ibis_doc_model::ShapeId) -> bool {
        // limit-ok: walks a document tree whose nest is kept by every reader and command (`MAX_TABLE_NESTING`)
        fn find_chart(blocks: &[ibis_doc_model::Block], target: ibis_doc_model::ShapeId) -> Option<&ibis_doc_model::Chart> {
            for b in blocks {
                match b {
                    ibis_doc_model::Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let ibis_doc_model::FlowRunKind::Shape(s) = &r.kind && s.id == target && let ibis_doc_model::ShapeKind::Chart(c) = &s.kind {
                                return Some(c);
                            }
                        }
                    }
                    ibis_doc_model::Block::Table(t) => {
                        if let Some(c) = t.rows.iter().flat_map(|r| &r.cells).find_map(|c| find_chart(&c.blocks, target)) {
                            return Some(c);
                        }
                    }
                }
            }
            None
        }
        let Some(flow) = current.flow.as_ref() else { return false };
        let Some(chart) = find_chart(&flow.body, shape) else { return false };
        let part = match (&self.map, self.baseline.flow.as_ref()) {
            (SourceMap::Document(map), Some(old_flow)) => {
                if find_chart(&old_flow.body, shape).is_some() {
                    Some(docx::existing_chart_part(&self.package, map, &old_flow.body, shape))
                } else {
                    None
                }
            }
            _ => return false,
        };
        self.chart_workbook_editable(shape, chart, part)
    }

    /// The references the series of sheet chart `shape` (as `chart`) take their data from: those of the latest data edit that gave it these series, else the file's.
    pub fn sheet_chart_refs(&self, shape: ibis_doc_model::ShapeId, chart: &ibis_doc_model::Chart) -> Option<Vec<pptx_chart_data::SeriesRefs>> {
        // The chart knows what it reads (and follows the cells as they change).
        if !chart.cell_refs.is_empty() {
            return Some(pptx_chart_data::refs_of(chart));
        }
        if let Some(d) = self.chart_data.lock().unwrap_or_else(|e| e.into_inner()).get(&shape).and_then(|edits| edits.iter().rev().find(|(c, _)| c.groups == chart.groups)).map(|(_, d)| d.series.clone()) {
            return Some(d);
        }
        if let Some(entry) = self.new_charts.lock().unwrap_or_else(|e| e.into_inner()).get(&shape)
            && !entry.kind.is_chart_ex()
        {
            return Some(entry.refs.clone());
        }
        let SourceMap::Workbook(map) = &self.map else { return None };
        let source = map.charts.iter().find(|s| s.shape == shape)?;
        Some(pptx_chart_data::chart_refs(&self.package.xml(&source.chart).ok()?))
    }

    /// Chart `shape` made (as `chart`) from `data` edited in the workbook
    /// editor: saving a model with that chart writes its series and caches
    /// from the data, and the workbook into the file.
    pub fn set_chart_data(&self, shape: ibis_doc_model::ShapeId, chart: ibis_doc_model::Chart, data: pptx_chart_data::ChartData) {
        self.chart_data.lock().unwrap_or_else(|e| e.into_inner()).entry(shape).or_default().push((chart, data));
        self.chart_workbook_ok.lock().unwrap_or_else(|e| e.into_inner()).insert(shape, true);
    }

    /// A chartEx chart `shape` with its data edited in the workbook editor (`data`): the chart as
    /// it reads back from the file written with that data, under the model's id. The data is
    /// kept for the chart read back, not for the one before (an undo gives the old data back).
    pub fn chart_ex_with_data(&self, current: &Presentation, slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId, data: pptx_chart_data::ChartData) -> Result<ibis_doc_model::Shape, Error> {
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのスライドがありません"))?;
        let at = current.slides[index].shape_index(shape).ok_or_else(|| Error::new("その図形がありません"))?;
        let ibis_doc_model::ShapeKind::Chart(old) = &current.slides[index].shapes[at].kind else { return Err(Error::new("グラフではありません")) };
        let lock = || self.chart_data.lock().unwrap_or_else(|e| e.into_inner());
        // The data as written once, for reading the chart back.
        lock().entry(shape).or_default().push(((**old).clone(), data.clone()));
        let read = self.as_read(current, slide, shape);
        if let Some(edits) = lock().get_mut(&shape) {
            edits.pop();
        }
        let read = read?;
        if let ibis_doc_model::ShapeKind::Chart(c) = &read.kind {
            self.set_chart_data(shape, (**c).clone(), data);
        }
        Ok(read)
    }

    /// Shape `shape` of slide `slide` of `current` as it reads back once
    /// saved (what a table's style gives a new row's cells, and the like),
    /// under the model's id; the shape as it is when it cannot be.
    pub fn as_read(&self, current: &Presentation, slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId) -> Result<ibis_doc_model::Shape, Error> {
        let index = current.slide_index(slide).ok_or_else(|| Error::new("そのスライドがありません"))?;
        let at = current.slides[index].shape_index(shape).ok_or_else(|| Error::new("その図形がありません"))?;
        let data = self.save(current, SaveOptions::default())?;
        let reread = crate::read(&data)?;
        let again = reread.slides.get(index).filter(|s| s.shapes.len() == current.slides[index].shapes.len()).ok_or_else(|| Error::new("読み直せません"))?;
        let mut read = again.shapes[at].clone();
        read.id = shape;
        // A table's rows and columns keep where they came from in the
        // original (the saved file numbers them anew).
        if let (ibis_doc_model::ShapeKind::Table(r), ibis_doc_model::ShapeKind::Table(c)) = (&mut read.kind, &current.slides[index].shapes[at].kind)
            && r.rows.len() == c.rows.len()
        {
            r.column_sources = c.column_sources.clone();
            for (row, was) in r.rows.iter_mut().zip(&c.rows) {
                row.source = was.source;
            }
        }
        Ok(read)
    }
}

/// The commands that make table `shape` of slide `slide` of `current` into `table` with its frame grown by `grow` (width, height in EMU), the table as it reads back once saved
/// (what a table's style gives new cells) when there is a `source` and it can be: the window's 行・列の挿入と削除 and the tools' (K0158) are this one change, one undo step.
pub fn table_change(source: Option<&Source>, current: &Presentation, slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId, table: ibis_doc_model::Table, grow: (i64, i64)) -> Vec<ibis_doc_model::Command> {
    use ibis_doc_model::{Command, ShapeKind};
    let Some(mut shaped) = current.slide_index(slide).and_then(|i| current.slides[i].shape(shape)).cloned() else { return Vec::new() };
    shaped.kind = ShapeKind::Table(Box::new(table));
    shaped.frame.width = (shaped.frame.width + grow.0).max(1);
    shaped.frame.height = (shaped.frame.height + grow.1).max(1);
    if let Some(source) = source {
        let mut changed = current.clone();
        if let Some(i) = changed.slide_index(slide)
            && let Some(target) = changed.slides[i].shapes.iter_mut().find(|s| s.id == shape)
        {
            *target = shaped.clone();
            match source.as_read(&changed, slide, shape) {
                Ok(read) => shaped.kind = read.kind,
                Err(err) => log::warn!("table not read back: {err}"),
            }
        }
    }
    vec![Command::SetShapeKind { slide, shape, kind: Box::new(shaped.kind) }, Command::SetFrame { slide, frames: vec![(shape, shaped.frame)], with_attached: true }]
}

/// An error for a change the writer cannot save yet.
pub(crate) fn unsupported(what: impl std::fmt::Display) -> Error {
    Error::refusal(format!("{what}はまだ保存できません"))
}

/// Slide `slide` as slide `id`, its shapes' ids changed by `ids` wherever
/// they are named (placeholders, attached shapes, groups, animations,
/// comments).
pub(crate) fn renumbered(slide: &ibis_doc_model::Slide, id: ibis_doc_model::SlideId, ids: &std::collections::HashMap<ibis_doc_model::ShapeId, ibis_doc_model::ShapeId>) -> ibis_doc_model::Slide {
    use ibis_doc_model::{GroupMember, ShapeGroup};
    let map = |s: ibis_doc_model::ShapeId| ids.get(&s).copied().unwrap_or(s);
    // limit-ok: walks the document model, whose groups and tables nest at most `MAX_PARSE_DEPTH` / `MAX_TABLE_NESTING` (readers and commands keep to it)
    fn group(g: &ShapeGroup, map: &dyn Fn(ibis_doc_model::ShapeId) -> ibis_doc_model::ShapeId) -> ShapeGroup {
        ShapeGroup {
            children: g
                .children
                .iter()
                .map(|c| match c {
                    GroupMember::Shape(s) => GroupMember::Shape(map(*s)),
                    GroupMember::Group(inner) => GroupMember::Group(Box::new(group(inner, map))),
                })
                .collect(),
            ..g.clone()
        }
    }
    let mut out = slide.clone();
    out.id = id;
    for shape in &mut out.shapes {
        shape.id = map(shape.id);
    }
    out.placeholders = slide.placeholders.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.shape_names = slide.shape_names.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.hidden_shapes = slide.hidden_shapes.iter().map(|k| map(*k)).collect();
    out.shape_links = slide.shape_links.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.shape_link_tooltips = slide.shape_link_tooltips.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.aspect_locked = slide.aspect_locked.iter().map(|k| map(*k)).collect();
    out.shape_alt_texts = slide.shape_alt_texts.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.decorative_shapes = slide.decorative_shapes.iter().map(|k| map(*k)).collect();
    out.ibis_wrap = slide.ibis_wrap.iter().map(|(k, v)| (map(*k), *v)).collect();
    out.ibis_wrap_ignore = slide.ibis_wrap_ignore.iter().map(|k| map(*k)).collect();
    out.text_chains = slide.text_chains.iter().map(|c| ibis_doc_model::TextChain { boxes: c.boxes.iter().map(|k| map(*k)).collect(), joined: c.joined.clone(), padding: c.padding.clone() }).collect();
    out.shape_placements = slide.shape_placements.iter().map(|(k, v)| (map(*k), *v)).collect();
    out.shape_prints = slide.shape_prints.iter().map(|(k, v)| (map(*k), *v)).collect();
    out.shape_two_cell = slide.shape_two_cell.iter().map(|k| map(*k)).collect();
    out.shape_anchors = slide.shape_anchors.iter().map(|(k, v)| (map(*k), *v)).collect();
    out.shape_formulas = slide.shape_formulas.iter().map(|(k, v)| (map(*k), v.clone())).collect();
    out.attached = slide.attached.iter().map(|(k, v)| (map(*k), v.iter().map(|s| map(*s)).collect())).collect();
    out.groups = slide.groups.iter().map(|g| group(g, &map)).collect();
    for a in &mut out.animations {
        a.shape = map(a.shape);
    }
    for c in &mut out.comments {
        c.shape = c.shape.map(map);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #434 T12 (R5, R11): `Source::is_blank_package()` returns `true` for blank DOCX across all
    /// locales (`en`, `vi`, `ar`, `zh-Hans`, `ko`, `ja`) and `false` for a real document with text.
    #[test]
    fn issue434_t12_is_blank_package_all_locales() {
        for locale in ["en", "vi", "ar", "he", "zh-Hans", "zh-Hant", "ko", "ja", "pl"] {
            let bytes = crate::blank_file_for_locale(Kind::Document, locale).unwrap();
            let opened = open(bytes).unwrap();
            assert!(opened.source.is_blank_package(), "{locale}: blank DOCX must be recognized as blank package");
        }
        // A real document with body text must return false.
        let non_blank = crate::docx_convert::import_txt_to_docx_bytes_for_locale(b"Hello real body", "vi").unwrap();
        let opened = open(non_blank).unwrap();
        assert!(!opened.source.is_blank_package(), "real document with body text must not be a blank package");
    }
}

mod chart_format;
