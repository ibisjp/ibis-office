// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Reading a file for editing (on a thread of its own), with its password if it has one.

use crate::timing;

/// A file read for editing: its model, and what saving it needs.
#[cfg(not(target_family = "wasm"))]
pub struct Loaded {
    pub presentation: ibis_doc_model::Presentation,
    pub source: std::sync::Arc<ibis_formats::Source>,
    /// The password a protected file was opened with: saving protects it again.
    pub password: Option<String>,
    /// A document of another word processor (一太郎, OASYS): its format and its bytes. The window shows it read only.
    pub foreign_original: Option<(crate::foreign::ForeignFormat, Vec<u8>)>,
    pub jtd_gallery: bool,
    pub(crate) csv_stream: Option<std::sync::mpsc::Receiver<ibis_formats::CsvProgressiveChunk>>,
    /// An XML file read as a list of its fields (#293): the window shows it as a new document, and saving asks where (the XML is left as it is).
    pub xml_view: bool,
    /// The rest of a workbook read a sheet at a time (`read_file_staged`, GitHub issue #418): the window reads it (`BaseEditor::set_book_rest`).
    pub rest: Option<ibis_formats::BookRest>,
}

/// What `read_file` says when the file is protected and needs its password.
pub const NEEDS_PASSWORD: &str = crate::fixed_layout::NEEDS_PASSWORD;
/// What it says when the password given is not the file's.
pub const WRONG_PASSWORD: &str = crate::fixed_layout::WRONG_PASSWORD;

pub use crate::fixed_layout::readable;

/// What to say of a file read for something that cannot ask for a password (a comparison, a combination): that it is protected, when it is (an Office file with a password, an OpenDocument file with
/// an encryption), else `None` (GitHub issue #347).
pub fn protected_message(data: &[u8]) -> Option<String> {
    (ibis_formats::is_encrypted(data) || ibis_odf::is_encrypted(data)).then(|| crate::i18n::text("_shell.this-file-is-protected-with-a-password").to_string())
}

/// The file at `path`, read and parsed. Its pictures and fonts start
/// decoding on other threads (`preload`).
#[cfg(not(target_family = "wasm"))]
pub fn read_file(path: &std::path::Path) -> Result<Loaded, String> {
    read_file_with(path, None)
}

/// As `read_file`, for a window: a workbook (.xlsx and its kin, read into memory, not protected) is read a sheet at a time (GitHub issue #418):
/// the model has the sheet the file shows read and the others standing in, and `Loaded::rest` reads them, which the window takes
/// (`BaseEditor::set_book_rest`). Any other file is read as `read_file` reads it.
#[cfg(not(target_family = "wasm"))]
pub fn read_file_staged(path: &std::path::Path) -> Result<Loaded, String> {
    if !crate::fixed_layout::is_staged_workbook_name(&path.to_string_lossy()) || std::fs::metadata(path).map_or(true, |m| m.len() >= positioned_read_from()) {
        return read_file(path);
    }
    catch_read_panic(path, || {
        timing::mark_read_start();
        let read_t0 = crate::clock::Instant::now();
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        if ibis_formats::is_encrypted(&data) || !ibis_formats::can_open_staged(&data) {
            return read_file_unguarded(path, None);
        }
        timing::mark("read");
        let (mut opened, rest) = ibis_calc::eval::convert::with_opening_file(Some(path.to_string_lossy().into_owned()), || ibis_formats::open_staged(data)).map_err(|e| {
            note_open_failed(path);
            e.to_string()
        })?;
        for (_, driver) in crate::format::drivers() {
            driver.note_opened(path);
        }
        opened.presentation.opened_from_legacy = false;
        timing::mark("parsed");
        eprintln!("ibisOffice timing: read_file total: {:.1} ms (a sheet at a time: {})", read_t0.elapsed().as_secs_f64() * 1000.0, rest.is_some());
        crate::render::preload::Preload::start_for_next(&opened.presentation);
        Ok(Loaded { presentation: opened.presentation, source: std::sync::Arc::new(opened.source), password: None, csv_stream: None, foreign_original: None, jtd_gallery: false, xml_view: false, rest })
    })
}

/// As `read_file`; `password` opens a protected file (パスワードを使用して暗号化).
#[cfg(not(target_family = "wasm"))]
pub fn read_file_with(path: &std::path::Path, password: Option<&str>) -> Result<Loaded, String> {
    catch_read_panic(path, || read_file_unguarded(path, password))
}

/// Run `read` for the file at `path`. One file's reader going wrong must close that file only: every window shares this
/// process, so a panic here would take the other open documents with it (review 0.8.5, C1). The panic is caught and becomes
/// this file's open error. (No `panic = "abort"` is set anywhere in the workspace, so the unwind reaches this frame.)
#[cfg(not(target_family = "wasm"))]
pub fn catch_read_panic<T>(path: &std::path::Path, read: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|payload| {
        let what = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
        log::error!("{}: the reader panicked: {what}", path.display());
        note_open_failed(path);
        Err(crate::i18n::text("file.read-crashed").to_string())
    })
}

/// From this size an Office package (docx, xlsx, pptx, ...) is opened from its file by position, not read into memory whole (#323 (d)): below it, reading the file in one go is faster, and
/// it is what was always done. 64 MiB is the design's start; the start-up measurements (`scripts/startup-bench.ps1`, MT04) say where the two meet. `IBIS_POSITIONED_READ_FROM` (bytes) sets
/// it for those measurements.
pub const POSITIONED_READ_FROM: u64 = 64 << 20;

fn positioned_read_from() -> u64 {
    std::env::var("IBIS_POSITIONED_READ_FROM").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(POSITIONED_READ_FROM)
}

/// Whether `path`'s extension is one of an Office package of the three kinds (the macro, template and show forms too).
fn is_office_package_name(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::document_types::is_ooxml_package)
}

/// A big Office package opened by position (see `POSITIONED_READ_FROM`): `None` when the file is smaller, or not a package this reads that way (an encrypted file, a legacy one, a zip that is
/// not Office's): the caller reads it whole as for any other file.
#[cfg(not(target_family = "wasm"))]
fn read_big_package(path: &std::path::Path) -> Option<Loaded> {
    if !is_office_package_name(path) || std::fs::metadata(path).ok()?.len() < positioned_read_from() {
        return None;
    }
    let read_t0 = crate::clock::Instant::now();
    // The volatile cells calculated again on open (CELL("filename") among them) need the file's path, as in the other way of opening.
    let mut opened = match ibis_calc::eval::convert::with_opening_file(Some(path.to_string_lossy().into_owned()), || ibis_formats::open_package_file(path)) {
        Ok(opened) => opened,
        Err(error) => {
            log::info!("{}: not opened by position ({error}); read whole", path.display());
            return None;
        }
    };
    timing::mark("read");
    timing::mark("parsed");
    for (_, driver) in crate::format::drivers() {
        driver.note_opened(path);
    }
    opened.presentation.opened_from_legacy = false;
    let total_ms = read_t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!("ibisOffice timing: read_file total: {total_ms:.1} ms (opened by position, the file is not held in memory)");
    crate::render::preload::Preload::start_for_next(&opened.presentation);
    Some(Loaded { presentation: opened.presentation, source: std::sync::Arc::new(opened.source), password: None, csv_stream: None, foreign_original: None, jtd_gallery: false, xml_view: false, rest: None })
}

/// The most of a log shown (the end of it: the lines are in time order).
const LOG_SHOWN_BYTES: usize = 2 * 1024 * 1024;

/// The text of a log file for reading: UTF-16 with a mark is decoded, else UTF-8 with the replacement character for what is not; a BOM and control characters other than the tab and
/// line ends are left out; the lines end with a line feed; past `LOG_SHOWN_BYTES` the last of it, from the start of a line.
pub(crate) fn log_text(data: &[u8]) -> String {
    let data = if data.len() > LOG_SHOWN_BYTES {
        let tail = &data[data.len() - LOG_SHOWN_BYTES..];
        tail.iter().position(|&b| b == b'\n').map_or(tail, |at| &tail[at + 1..])
    } else {
        data
    };
    let text = if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) {
        let be = data[0] == 0xFE;
        let units: Vec<u16> = data[2..].chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data)).into_owned()
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

#[cfg(not(target_family = "wasm"))]
fn read_file_unguarded(path: &std::path::Path, password: Option<&str>) -> Result<Loaded, String> {
    timing::mark_read_start();
    if let Some(loaded) = read_big_package(path) {
        return Ok(loaded);
    }
    let read_t0 = crate::clock::Instant::now();
    let mut data = std::fs::read(path).map_err(|e| e.to_string())?;
    // A log (`updater.log`: K0125) is text for reading: what is not UTF-8 is shown as the replacement character, control characters (NUL) are left out,
    // and a log past 2 MiB shows its last 2 MiB (from a line's start).
    let is_log = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("log"));
    if is_log {
        data = log_text(&data).into_bytes();
    }
    if let Some(format) = crate::foreign::ForeignFormat::detect(&path.to_string_lossy(), &data) {
        let (presentation, jtd_gallery) = format.read(&data)?;
        let blank = ibis_formats::blank_file_for_locale(ibis_formats::Kind::Document, crate::i18n::language().code()).map_err(|e| e.to_string())?;
        let source = ibis_formats::open_blank_for_import(blank).map_err(|e| e.to_string())?.source;
        crate::render::preload::Preload::start_for_next(&presentation);
        return Ok(Loaded { presentation, source: std::sync::Arc::new(source), password: None, csv_stream: None, foreign_original: Some((format, data)), jtd_gallery, xml_view: false, rest: None });
    }
    if crate::fixed_layout::is_fixed_layout(path.extension().and_then(|e| e.to_str()), &data) {
        let opened = crate::fixed_layout::open_fixed_layout(data.into(), password)?;
        return Ok(Loaded { presentation: opened.presentation, source: std::sync::Arc::new(opened.source), password: None, csv_stream: None, foreign_original: None, jtd_gallery: false, xml_view: false, rest: None });
    }
    let read_fs_ms = read_t0.elapsed().as_secs_f64() * 1000.0;
    timing::mark("read");
    let mut used = None;
    // An encrypted Word 97-2003 document is read as the .docx `decrypt` makes of it (its extension no longer tells what it is).
    let was_word_97 = ibis_formats::is_encrypted_word_97(&data);
    if ibis_formats::is_encrypted(&data) {
        let Some(password) = password else { return Err(NEEDS_PASSWORD.to_string()) };
        data = ibis_formats::decrypt(&data, password).map_err(|e| if e == ibis_formats::DecryptError::WrongPassword { WRONG_PASSWORD.to_string() } else { e.to_string() })?;
        used = Some(password.to_string());
    }
    let open_t0 = crate::clock::Instant::now();
    // An old binary file (.xls, .ppt, .doc): read by its content, not by its extension.
    let is_legacy_binary = ibis_formats::is_legacy_binary(&data) || was_word_97;
    // (What the name says is taken as far as the content agrees: a `.doc` that is a docx package, or an RTF, is read as what it is.)
    let external_document_format = if is_log { Some(ibis_formats::docx_convert::DocxConvertFormat::Txt) } else if was_word_97 { None } else { ibis_formats::docx_convert::DocxConvertFormat::from_path(path).and_then(|f| f.by_content(&data)) };
    // A DPC E/F or RECEIPTC file is a plain text file by its name (EF....txt): taken by what is in it, a sheet, not the text of a document.
    let external_document_format = external_document_format.filter(|f| *f != ibis_formats::docx_convert::DocxConvertFormat::Txt || !(ibis_formats::dpc::is_dpc_ef(&data) || ibis_formats::uke::is_uke(&data)));
    // An XML file that is not a law (the law XML above is a document): its fields as a read-only list, by a display definition when one fits (#293).
    let xml_view = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")) && !ibis_formats::lawtext::is_law_xml(&data);
    let ui_locale = crate::i18n::language().code();
    let open_result = if let Some(law_md) = ibis_formats::lawtext::path_input_to_markdown(path, &data).map_err(|e| {
        note_open_failed(path);
        e.to_string()
    })? {
        // K0271 D5: generated Markdown uses data: URIs only; never resolve local relative image paths.
        ibis_formats::markdown::open_markdown_with_base_dir_for_locale(law_md.into_bytes(), None, ui_locale).map(|opened| (opened, None))
    } else if let Some(dicom_md) = ibis_formats::dicom::input_to_markdown(&data).map_err(|e| {
        note_open_failed(path);
        e.to_string()
    })? {
        ibis_formats::markdown::open_markdown_with_base_dir_for_locale(dicom_md.into_bytes(), None, ui_locale).map(|opened| (opened, None))
    } else if let Some(fhir_md) = ibis_formats::fhir::input_to_markdown(&data).map_err(|e| {
        note_open_failed(path);
        e.to_string()
    })? {
        ibis_formats::markdown::open_markdown_with_base_dir_for_locale(fhir_md.into_bytes(), None, ui_locale).map(|opened| (opened, None))
    } else if let Some(opened) = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
        // A CycloneDX SBOM or CBOM, or an OSV-Scanner result: opened as an editable review workbook (#279, #280).
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        ibis_formats::sbom_review::open_table((&name, &data)).map_err(|e| {
            note_open_failed(path);
            e
        })?
    } else {
        None
    } {
        Ok((opened, None))
    } else if xml_view {
        let definition = path.file_stem().zip(path.parent()).map(|(stem, dir)| dir.join(format!("{}.view.json", stem.to_string_lossy())));
        crate::xml_preview::open(&data, definition.as_deref()).map(|opened| (opened, None)).map_err(ibis_formats::Error::new)
    } else if external_document_format == Some(ibis_formats::docx_convert::DocxConvertFormat::Markdown) {
        // A Marp deck opens as a presentation, other Markdown as a document (the one function every way of opening uses: GitHub #404).
        ibis_formats::markdown::open_markdown_file_for_locale(data, path.parent(), ui_locale).map(|opened| (opened, None))
    } else if let Some(format) = ibis_formats::hwp::Format::detect(path.extension().and_then(|e| e.to_str()), &data) {
        // A Hancom document (HWP 5.0, HWPX): opened as a converted Word document (saved as a new .docx).
        format.open(&data).map(|opened| (opened, None))
    } else if ibis_formats::wpd::detect(path.extension().and_then(|e| e.to_str()), &data) {
        // A WordPerfect 6.x document (.wpd, .wp6): opened as an editable converted Word document (K0173 AskSaveAs .docx; #377).
        ibis_formats::wpd::open(&data).map(|opened| (opened, None))
    } else if ibis_formats::eml::detect(path.extension().and_then(|e| e.to_str()), &data) {
        // An RFC 5322 / MIME email file (.eml): opened as an editable converted Word document with zero external network access (K0260).
        ibis_formats::eml::open(&data).map(|opened| (opened, None))
    } else if let Some(format) = external_document_format {
        (if format == ibis_formats::docx_convert::DocxConvertFormat::Odt { ibis_odf::import_odt(&data) } else { ibis_formats::docx_convert::import_docx_format_for_locale(&data, format, ui_locale) }).map(|opened| (opened, None))
    } else {
        // K0189 D5-B / T8: refuse files outside the openable/converted list unless recognized by binary/DPC/UKE content.
        let ext = path.extension().and_then(|e| e.to_str());
        let known_ext = ext.is_some_and(ibis_formats::document_types::is_known_openable_or_aux);
        let known_content = is_legacy_binary || ibis_formats::dpc::is_dpc_ef(&data) || ibis_formats::uke::is_uke(&data);
        if !known_ext && !known_content {
            note_open_failed(path);
            return Err(crate::fixed_layout::UNSUPPORTED_FORMAT_ERROR.to_string());
        }
        // The volatile cells calculated again on open (CELL("filename") among them) need the file's path.
        // A file named as a table (`.csv`, `.tsv`, `.tab`) is a table whatever its text looks like (#368: Markdown marks in a cell opened it as a document).
        let named_table = ext.is_some_and(ibis_formats::Kind::is_text_table_extension);
        ibis_calc::eval::convert::with_opening_file(Some(path.to_string_lossy().into_owned()), || {
            if named_table {
                ibis_odf::open_progressive_table_with(data, 100_000, crate::settings_dialog::csv_font().as_ref())
            } else {
                // An ODP takes the theme of the UI language at opening (its typefaces stay those of that language until it is opened again).
                ibis_odf::open_progressive_with_locale(data, 100_000, crate::settings_dialog::csv_font().as_ref(), ui_locale)
            }
        })
    };
    let (opened, csv_stream) = open_result.map_err(|e| {
        note_open_failed(path);
        e.to_string()
    })?;
    for (_, driver) in crate::format::drivers() {
        driver.note_opened(path);
    }
    let mut opened = opened;
    opened.presentation.opened_from_legacy = is_legacy_binary;
    let open_ms = open_t0.elapsed().as_secs_f64() * 1000.0;
    timing::mark("parsed");
    let total_file_ms = read_t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!("ibisOffice timing: read_file total: {total_file_ms:.1} ms (fs::read: {read_fs_ms:.1} ms, open: {open_ms:.1} ms)");
    crate::render::preload::Preload::start_for_next(&opened.presentation);
    Ok(Loaded { presentation: opened.presentation, source: std::sync::Arc::new(opened.source), password: used, csv_stream, foreign_original: None, jtd_gallery: false, xml_view, rest: None })
}

/// Tell every format that the file at `path` could not be parsed (in the order of their registration, as they were told
/// before the shell was a crate of its own: the workbook's, then the document's).
fn note_open_failed(path: &std::path::Path) {
    for (_, driver) in crate::format::drivers() {
        driver.note_open_failed(path);
    }
}

/// Let the queries of a workbook read the files their sources name (`Excel.Workbook(File.Contents(path))`): the model has no file reader of
/// its own, so it is given this one (the app's, which reads every format). Called once at start; the browser reads no files.
#[cfg(not(target_family = "wasm"))]
pub fn register_query_workbook_loader() {
    ibis_doc_model::query::set_workbook_loader(|path| read_file(std::path::Path::new(path)).map(|loaded| loaded.presentation));
}

#[cfg(all(test, not(target_family = "wasm")))]
mod hancom_tests {
    #[test]
    fn a_hwpx_file_opens_as_a_word_document() {
        let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="a" href="section0.xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
        let section = r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>신청서</hp:t></hp:run></hp:p></hs:sec>"#;
        let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
        for (name, data) in [("mimetype", b"application/hwp+zip".as_slice()), ("Contents/content.hpf", package.as_bytes()), ("Contents/section0.xml", section.as_bytes())] {
            writer.add(name, Default::default(), data).unwrap();
        }
        let path = std::env::temp_dir().join(format!("ibis-hancom-{}.hwpx", std::process::id()));
        std::fs::write(&path, writer.finish().unwrap()).unwrap();
        let loaded = super::read_file(&path);
        std::fs::remove_file(&path).unwrap();
        let loaded = loaded.unwrap();
        assert_eq!(ibis_formats::Kind::of(&loaded.presentation), ibis_formats::Kind::Document);
        let flow = loaded.presentation.flow.as_ref().unwrap();
        assert!(matches!(&flow.body[0], ibis_doc_model::Block::Paragraph(p) if p.text() == "신청서"));
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod sbom_tests {
    #[test]
    fn osv_and_cyclonedx_json_open_as_editable_workbooks() {
        for (name, refreshable) in [("old.osv.json", true), ("old.cdx.json", false)] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/sbom-review").join(name);
            let loaded = super::read_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(ibis_formats::Kind::of(&loaded.presentation), ibis_formats::Kind::Workbook, "{name}");
            assert_eq!(ibis_formats::sbom_review::can_refresh(&loaded.presentation), refreshable, "{name}");
        }
        // Another JSON file is read as it was.
        let path = std::env::temp_dir().join(format!("ibis-plain-{}.json", std::process::id()));
        std::fs::write(&path, br#"{"hello":"world"}"#).unwrap();
        let loaded = super::read_file(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(loaded.is_ok_and(|l| ibis_formats::sbom_review::can_refresh(&l.presentation) == false));
    }
}

#[cfg(test)]
mod log_text_tests {
    use super::log_text;

    /// K0125: a log is text for reading.
    #[test]
    fn a_log_is_read_as_lines_of_text() {
        assert_eq!(log_text(b"\xEF\xBB\xBFone\r\ntwo\rthree\nfo\0ur\n"), "one\ntwo\nthree\nfour\n");
        assert_eq!(log_text(b"ba\xFFd"), "ba\u{FFFD}d");
        assert_eq!(log_text(&[0xFF, 0xFE, b'a', 0, b'\n', 0]), "a\n");
        // Past 2 MiB: the end of it, from the start of a line; a single line has no start to find and shows its end.
        let line = "2026-11-30 13:00:00 info a line\n";
        let big = line.repeat(5 * 1024 * 1024 / line.len());
        let shown = log_text(big.as_bytes());
        assert!(shown.len() <= 2 * 1024 * 1024 && shown.len() > 2 * 1024 * 1024 - line.len() * 2 && shown.starts_with("2026-11-30"));
        assert_eq!(log_text("x".repeat(5 * 1024 * 1024).as_bytes()).len(), 2 * 1024 * 1024);
    }
}
