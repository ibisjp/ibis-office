// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Files that are looked at as pages (PDF, OFD, XPS, DocuWorks): the same for the desktop's reader (`read_file`) and the web's opening
//! (the file picker, the host's `load`), so a file opens the same way in both.

/// Whether the file is one of the page formats: by its extension, or by what it starts with.
pub fn is_fixed_layout(extension: Option<&str>, data: &[u8]) -> bool {
    extension.is_some_and(ibis_formats::document_types::is_fixed_layout_extension)
        || data.starts_with(b"%PDF-")
        || ibis_ofd::is_ofd(data)
        || ibis_xps::is_xps(data)
        || ibis_xdw::is_xdw(data)
        || ibis_vsdx::is_vsdx(data)
}

/// Internal English reason for files whose format is not supported (K0189 D5-B); translated in windows by [`readable`].
pub use ibis_formats::UNSUPPORTED_FORMAT_ERROR;

/// What opening a file says when it is protected and needs its password (`read_file::NEEDS_PASSWORD`), and when the password given is not the file's.
pub(crate) const NEEDS_PASSWORD: &str = "\u{1}needs-password";
pub(crate) const WRONG_PASSWORD: &str = "\u{1}wrong-password";

/// What an error of `read_file` says to a person: the markers the windows ask for a password by (`NEEDS_PASSWORD`, `WRONG_PASSWORD`) in words, the rest as it is (GitHub issue #347: a template or
/// a recovered file that is protected showed the marker itself).
pub fn readable(error: &str) -> String {
    if error == NEEDS_PASSWORD || error == WRONG_PASSWORD {
        return crate::i18n::text("_shell.this-file-is-protected-with-a-password").to_string();
    }
    // What the readers of protected files say is English (the command line prints it as it is): the window says it in its language.
    const WHOLE: [(&str, &str); 9] = [
        ("a password-protected OpenDocument file", "_shell.odf-protected-unsupported"),
        ("an encrypted, distribution-only or DRM-protected HWP 5.0 file", "_shell.hwp-protected-unsupported"),
        ("a password-protected PowerPoint 97-2003 (.ppt)", "_shell.ppt-protected"),
        ("a password-protected Excel 97-2003 (.xls)", "_shell.xls-protected"),
        (ibis_formats::epub::FIXED_LAYOUT_ERROR, "_shell.epub-fixed-layout"),
        (ibis_formats::epub::ENCRYPTED_ERROR, "_shell.epub-encrypted"),
        (ibis_formats::wpd::ENCRYPTED_ERROR, "_shell.wpd-encrypted"),
        (ibis_formats::wpd::UNSUPPORTED_VERSION_ERROR, "_shell.wpd-unsupported-version"),
        (UNSUPPORTED_FORMAT_ERROR, "file.unsupported-format"),
    ];
    if let Some((_, key)) = WHOLE.iter().find(|(start, _)| error.starts_with(start)) {
        return crate::i18n::text(key).to_string();
    }
    // `DecryptError`: the part in the last parentheses is what is not supported or damaged.
    let what = || error.rsplit_once('(').and_then(|(_, rest)| rest.strip_suffix(')')).unwrap_or("");
    if error.starts_with("this file's encryption (") {
        return crate::i18n::format("_shell.encryption-unsupported", &[("what", &what())]);
    }
    if error.starts_with("the encrypted file cannot be read (") {
        return crate::i18n::format("_shell.encryption-damaged", &[("what", &what())]);
    }
    error.to_string()
}

/// The sizes (points) of the pages of the file. A DocuWorks file (read-only) takes its pages from `ibis_xdw`, with no PDF behind it.
///
/// A PDF with an open password is opened with `password`; `raw` then becomes the file read in the clear (the viewer reads the pages from it), `protection`
/// keeps the file as it was and what the password allows, and a file that needs the password, or the wrong one, is the error `NEEDS_PASSWORD` or
/// `WRONG_PASSWORD` (GitHub issue #352).
fn page_boxes(raw: &mut std::sync::Arc<[u8]>, password: Option<&str>, protection: &mut Option<ibis_doc_model::PdfProtection>) -> Result<Vec<(f32, f32)>, String> {
    let sizes = |infos: Vec<ibis_pdf::PageInfo>| infos.into_iter().map(|p| (p.crop_box.width(), p.crop_box.height())).collect();
    Ok(if ibis_xdw::is_xdw(raw) {
        sizes(ibis_xdw::XdwContainer::from_bytes(raw.clone()).map_err(|e| crate::i18n::text(e.message()).to_string())?.page_infos())
    } else if ibis_vsdx::is_vsdx(raw) {
        sizes(ibis_vsdx::VsdxContainer::from_bytes(raw.clone()).map_err(|e| e.to_string())?.page_infos())
    } else if ibis_ofd::is_ofd(raw) {
        sizes(ibis_ofd::OfdContainer::from_bytes(raw.clone()).map_err(|e| e.to_string())?.page_infos())
    } else if ibis_xps::is_xps(raw) {
        sizes(ibis_xps::XpsContainer::from_bytes(raw.clone()).map_err(|e| e.to_string())?.page_infos())
    } else {
        let mut container = ibis_pdf::PdfContainer::from_bytes_with_password(raw.clone(), password.unwrap_or("")).map_err(|e| match e.kind() {
            ibis_pdf::ErrorKind::NeedsPassword => NEEDS_PASSWORD.to_string(),
            ibis_pdf::ErrorKind::WrongPassword => WRONG_PASSWORD.to_string(),
            ibis_pdf::ErrorKind::Other => e.to_string(),
        })?;
        let boxes = sizes(ibis_pdf::scene::collect_pages(&mut container).map_err(|e| e.to_string())?);
        if container.is_encrypted() {
            let rights = container.permissions();
            let original = raw.clone();
            *raw = container.save(ibis_pdf::SaveMode::FullRewrite).map_err(|e| e.to_string())?.into();
            *protection = Some(ibis_doc_model::PdfProtection {
                original,
                password: password.unwrap_or("").to_string(),
                print: rights.print,
                modify: rights.modify,
                copy: rights.copy,
                annotate: rights.annotate,
            });
        }
        boxes
    })
}

/// The file as a model with one empty slide per page (the viewer reads the pages from `pdf_bytes`).
pub fn open_fixed_layout(raw: std::sync::Arc<[u8]>, password: Option<&str>) -> Result<ibis_formats::Opened, String> {
    let mut raw = raw;
    // A drawing ibisOffice wrote (`ibis_vsdx::diagram::from_vsdx` takes only its own output) opens for editing; any other .vsdx is looked at.
    if ibis_vsdx::is_vsdx(&raw) {
        if let Ok(diagram) = ibis_vsdx::diagram::from_vsdx(&raw) {
            let mut presentation = ibis_formats::blank(ibis_formats::Kind::Diagram);
            let page = ibis_doc_model::EmuSize::new((diagram.page.0 * ibis_doc_model::EMU_PER_POINT as f64).round() as i64, (diagram.page.1 * ibis_doc_model::EMU_PER_POINT as f64).round() as i64);
            presentation.slide_size = page;
            presentation.diagram = Some(std::sync::Arc::new(diagram));
            let blank = ibis_formats::blank_file(ibis_formats::Kind::Diagram).map_err(|e| e.to_string())?;
            let source = ibis_formats::open_blank_for_import(blank).map_err(|e| e.to_string())?.source;
            return Ok(ibis_formats::Opened { presentation, source });
        }
    }
    let mut protection = None;
    let page_boxes = page_boxes(&mut raw, password, &mut protection)?;
    let size = |w: f32, h: f32| ibis_doc_model::EmuSize::new((w as i64) * ibis_doc_model::EMU_PER_POINT, (h as i64) * ibis_doc_model::EMU_PER_POINT);
    let first_size = page_boxes.first().map(|&(w, h)| size(w, h)).unwrap_or_else(|| size(595.0, 842.0));
    let mut presentation = ibis_doc_model::Presentation::empty(first_size);
    for &(w, h) in &page_boxes {
        let mut slide = ibis_doc_model::Slide::new(presentation.new_slide_id());
        slide.size = Some(size(w, h));
        presentation.slides.push(slide);
    }
    presentation.pdf_bytes = Some(raw);
    presentation.pdf_protection = protection;
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).map_err(|e| e.to_string())?;
    let source = ibis_formats::open_blank_for_import(blank).map_err(|e| e.to_string())?.source;
    Ok(ibis_formats::Opened { presentation, source })
}

/// `ibis_odf::open` for any file, the page formats included (the web's opening and the host's `load`).
/// Whether a file of this name is a workbook a window reads a sheet at a time (GitHub issue #418): an .xlsx, .xlsm, .xltx or .xltm.
pub fn is_staged_workbook_name(name: &str) -> bool {
    ibis_formats::document_types::name_extension(name).is_some_and(ibis_formats::document_types::is_staged_workbook)
}

/// As `open_any`, for a window: a workbook named so (`is_staged_workbook_name`) is read a sheet at a time, and the rest is returned
/// for the window to read (`BaseEditor::set_book_rest`, GitHub issue #418).
pub fn open_any_staged(name: &str, data: Vec<u8>) -> Result<(ibis_formats::Opened, Option<ibis_formats::BookRest>), String> {
    if is_staged_workbook_name(name) && !ibis_formats::is_encrypted(&data) && ibis_formats::can_open_staged(&data) {
        return ibis_formats::open_staged(data).map_err(|e| e.to_string());
    }
    open_by_name(name, data, true).map(|opened| (opened, None))
}

pub fn open_any(name: &str, data: Vec<u8>) -> Result<ibis_formats::Opened, String> {
    open_by_name(name, data, false)
}

/// Like [`open_any`], but refuses unknown extensions and malformed document payloads instead of falling back to a text table (K0295 R09 / T23).
pub fn open_any_strict(name: &str, data: Vec<u8>) -> Result<ibis_formats::Opened, String> {
    open_by_name(name, data, true)
}

/// `refuse_text`: a file named as a document whose content is of no document format is an error (#321: an embedding page is told once), not a table of its text.
fn open_by_name(name: &str, data: Vec<u8>, refuse_text: bool) -> Result<ibis_formats::Opened, String> {
    let extension = name.rsplit_once('.').map(|(_, e)| e);
    if is_fixed_layout(extension, &data) {
        return open_fixed_layout(data.into(), None);
    }
    // A Hancom document (HWP 5.0, HWPX) opens as a converted Word document, which is saved as a new .docx.
    if let Some(format) = ibis_formats::hwp::Format::detect(extension, &data) {
        return format.open(&data).map_err(|e| e.to_string());
    }
    // A WordPerfect 6.x document (.wpd / .wp6) opens as an editable converted Word document (#377).
    if ibis_formats::wpd::detect(extension, &data) {
        return ibis_formats::wpd::open(&data).map_err(|e| e.to_string());
    }
    // An RFC 5322 / MIME email file (.eml) opens as an editable converted Word document with zero external network access (K0260).
    if ibis_formats::eml::detect(extension, &data) {
        return ibis_formats::eml::open(&data).map_err(|e| e.to_string());
    }
    let ui_locale = crate::i18n::language().code();
    // A statute (.lawtext, .law.txt, the 法令標準 XML) opens as the desktop's 開く opens it (`read_file`): as a document of its law Markdown, which saving can write
    // back as Lawtext or 法令標準 XML.
    if let Some(law) = ibis_formats::lawtext::path_input_to_markdown(std::path::Path::new(name), &data).map_err(|e| e.to_string())? {
        return ibis_formats::markdown::open_markdown_with_base_dir_for_locale(law.into_bytes(), None, ui_locale).map_err(|e| e.to_string());
    }
    // A file named as a table (`.csv`, `.tsv`, `.tab`) is a table whatever its text looks like (#368).
    if extension.is_some_and(ibis_formats::Kind::is_text_table_extension) {
        return ibis_odf::open_progressive_table_with(data, usize::MAX, None).map(|(opened, _)| opened).map_err(|e| e.to_string());
    }
    // Text/HTML/RTF/Markdown documents open as documents on the browser & host just as `read_file.rs` does on desktop (K0173 R10).
    if let Some(fmt) = extension.and_then(ibis_formats::docx_convert::DocxConvertFormat::from_extension) {
        match fmt {
            ibis_formats::docx_convert::DocxConvertFormat::Markdown => {
                return ibis_formats::markdown::open_markdown_file_for_locale(data, None, ui_locale).map_err(|e| e.to_string());
            }
            ibis_formats::docx_convert::DocxConvertFormat::Odt => {
                return ibis_odf::import_odt(&data).map_err(|e| e.to_string());
            }
            ibis_formats::docx_convert::DocxConvertFormat::Rtf | ibis_formats::docx_convert::DocxConvertFormat::Html => {
                return ibis_formats::docx_convert::import_docx_format_for_locale(&data, fmt, ui_locale).map_err(|e| e.to_string());
            }
            ibis_formats::docx_convert::DocxConvertFormat::Txt if !(ibis_formats::dpc::is_dpc_ef(&data) || ibis_formats::uke::is_uke(&data)) => {
                return ibis_formats::docx_convert::import_docx_format_for_locale(&data, fmt, ui_locale).map_err(|e| e.to_string());
            }
            _ => {}
        }
    }
    let known_ext = extension.is_some_and(ibis_formats::document_types::is_known_openable_or_aux);
    let known_content = ibis_formats::is_legacy_binary(&data) || ibis_formats::dpc::is_dpc_ef(&data) || ibis_formats::uke::is_uke(&data);
    if !known_ext && !known_content {
        return Err(UNSUPPORTED_FORMAT_ERROR.to_string());
    }
    if refuse_text && extension.is_some_and(ibis_formats::document_types::names_a_document) {
        let encrypted = ibis_formats::is_encrypted(&data);
        return ibis_odf::open_named_document_for_locale(data, ui_locale).map_err(|e| match e.to_string() {
            // (The browser asks for no password: it says what the file is.)
            error if encrypted && error == UNSUPPORTED_FORMAT_ERROR => readable(NEEDS_PASSWORD),
            error => error,
        });
    }
    ibis_odf::open_for_locale(data, ui_locale).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue #321 (T3): what the browser opens (`open_any_staged`), for every extension that names a document: content that is of no document format is an error with a reason a person
    /// can read, not a table of its text; a text format, an extension not in the list and content of another document format are as before.
    #[test]
    fn issue321_t3_a_file_named_as_a_document_that_is_none_is_an_error() {
        use ibis_formats::document_types::{GROUPS, flags};
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        let picture = [&png[..], &(0..400u32).map(|i| (i * 37 + 11) as u8).collect::<Vec<_>>()].concat();
        let sjis = b"\x93\xfa\x96\x7b,1\r\n".to_vec();
        let contents: [(&str, Vec<u8>); 5] = [("no bytes", Vec::new()), ("16 bytes of a PNG", png), ("a picture", picture), ("plain text", b"hello plain text\n".to_vec()), ("a Shift_JIS table", sjis.clone())];
        let mut failed = Vec::new();
        for entry in GROUPS.iter().flat_map(|g| g.entries) {
            for (what, bytes) in &contents {
                // (Another word processor's document is read before this, by `ForeignFormat`.)
                let name = format!("file.{}", entry.extension);
                let opened = open_any_staged(&name, bytes.clone());
                if entry.has(flags::TEXT_FORMAT) {
                    if *what == "plain text" && opened.is_err() {
                        failed.push(format!("{name}, {what}: refused"));
                    }
                } else if opened.is_ok() {
                    // An email is itself plain text.
                    if ibis_formats::eml::is_extension(entry.extension) {
                        continue;
                    }
                    failed.push(format!("{name}, {what}: opened"));
                } else if let Err(error) = opened && error.contains("CSV") {
                    failed.push(format!("{name}, {what}: {error}"));
                }
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
        // Text tables, whatever the code they are written in.
        for (name, bytes) in [("a.csv", sjis.clone()), ("a.tsv", "日本\t1\n".into()), ("a.csv", Vec::new())] {
            assert!(open_any_staged(name, bytes).is_ok(), "{name}");
        }
        assert_eq!(open_any_staged("x.zzz", sjis).err().as_deref(), Some(UNSUPPORTED_FORMAT_ERROR), "an extension not in the list is refused as before");
        for name in ["docx-encrypted.docx", "xlsx-encrypted.xlsx"] {
            let path = ibis_doc_model::test_fixture::path(&format!("editing/{name}")).expect("the fixture");
            assert_eq!(open_any_staged(name, std::fs::read(path).unwrap()).err(), Some(readable(NEEDS_PASSWORD)), "{name}: a protected document says so");
        }
        // Content of another document format opens as what it is.
        let book = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
        let document = ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap();
        assert!(open_any_staged("book.xlsx", book.clone()).unwrap().0.presentation.slides.len() == 1);
        for (name, bytes) in [("book.docx", book), ("report.xlsx", document)] {
            assert!(open_any_staged(name, bytes).is_ok(), "{name}");
        }
        for (path, name) in [("editing/legacy-compat.xls", "old.xlsx"), ("editing/docgrid-h-20x25.doc", "old.docx"), ("editing/docgrid-h-20x25.docx", "new.doc")] {
            let path = ibis_doc_model::test_fixture::path(path).expect("the fixture");
            assert!(open_any_staged(name, std::fs::read(path).unwrap()).is_ok(), "{name}");
        }
    }

    /// GitHub issue #347: the reader of a protected OpenDocument file says its reason in English (the command line prints it as it is); a window says it in the language shown, from the table of
    /// words (`_shell.odf-protected-unsupported`), and never in a language that has no entry but English.
    #[test]
    fn a_protected_opendocument_file_is_said_in_english_by_the_reader_and_in_the_language_shown_by_a_window() {
        use crate::i18n::{self, Language};
        let path = ibis_doc_model::test_fixture::path("editing/odf-encrypted.ods");
        let Some(path) = path else { return };
        let said = ibis_odf::open(std::fs::read(path).unwrap()).err().expect("refused").to_string();
        assert!(said.is_ascii() && said.contains("OpenDocument"), "the reader says it in English: {said}");
        let original = i18n::language();
        for language in Language::ALL {
            i18n::show(language);
            let expected = i18n::lookup_in(language, "_shell.odf-protected-unsupported").expect("the key is in the table");
            assert_eq!(readable(&said), expected, "{language:?}");
        }
        i18n::show(original);
    }

    #[test]
    fn a_docuworks_file_opens_as_pages_by_extension_or_content() {
        let bytes = include_bytes!("../../ibis-xdw-read/tests/fixtures/rotated-emf-scan.xdw").to_vec();
        assert!(is_fixed_layout(Some("XDW"), &[]));
        assert!(is_fixed_layout(None, &bytes));
        let opened = open_any("scan.xdw", bytes.clone()).unwrap();
        assert_eq!(opened.presentation.slides.len(), 2);
        assert!(opened.presentation.pdf_bytes.as_deref().is_some_and(ibis_xdw::is_xdw));
        // The same bytes under another name are found by what they start with.
        assert_eq!(open_any("scan.bin", bytes).unwrap().presentation.slides.len(), 2);
    }

    /// A one-paragraph HWPX package (the package part, one section).
    fn tiny_hwpx(text: &str) -> Vec<u8> {
        let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="a" href="section0.xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
        let section = format!(r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>{text}</hp:t></hp:run></hp:p></hs:sec>"#);
        let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
        for (name, data) in [("mimetype", b"application/hwp+zip".as_slice()), ("Contents/content.hpf", package.as_bytes()), ("Contents/section0.xml", section.as_bytes())] {
            writer.add(name, Default::default(), data).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn a_hancom_document_opens_as_a_word_document_by_extension_or_content() {
        let bytes = tiny_hwpx("본문");
        for name in ["a.hwpx", "a.bin"] {
            let opened = open_any(name, bytes.clone()).unwrap();
            assert_eq!(ibis_formats::Kind::of(&opened.presentation), ibis_formats::Kind::Document, "{name}");
            let flow = opened.presentation.flow.as_ref().unwrap();
            assert!(matches!(&flow.body[0], ibis_doc_model::Block::Paragraph(p) if p.text() == "본문"), "{name}");
        }
        // The file dialog offers both Hancom extensions as documents.
        assert_eq!(ibis_formats::Kind::from_extension("hwp"), Some(ibis_formats::Kind::Document));
        assert_eq!(ibis_formats::Kind::from_extension("HWPX"), Some(ibis_formats::Kind::Document));
        assert!(ibis_formats::Kind::OPENABLE_EXTENSIONS.contains(&"hwp") && ibis_formats::Kind::OPENABLE_EXTENSIONS.contains(&"hwpx"));
        // A file of another kind is not taken for one.
        assert!(ibis_formats::hwp::Format::detect(Some("docx"), b"PK").is_none());
    }

    #[test]
    fn the_hancom_credit_is_the_required_korean_notice() {
        assert_eq!(ibis_formats::hwp::SPEC_CREDIT, "본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.");
    }

    #[test]
    fn a_docx_is_not_a_page_file() {
        assert!(!is_fixed_layout(Some("docx"), b"PK\x03\x04"));
    }
}
