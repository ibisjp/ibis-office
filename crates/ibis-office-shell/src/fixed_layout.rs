// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Files that are looked at as pages (PDF, OFD, XPS, DocuWorks): the same for the desktop's reader (`read_file`) and the web's opening
//! (the file picker, the host's `load`), so a file opens the same way in both.

/// Whether the file is one of the page formats: by its extension, or by what it starts with.
pub fn is_fixed_layout(extension: Option<&str>, data: &[u8]) -> bool {
    extension.is_some_and(|ext| ["pdf", "ofd", "xps", "oxps", "xdw", "xbd", "vsdx"].iter().any(|x| ext.eq_ignore_ascii_case(x)))
        || data.starts_with(b"%PDF-")
        || ibis_ofd::is_ofd(data)
        || ibis_xps::is_xps(data)
        || ibis_xdw::is_xdw(data)
        || ibis_vsdx::is_vsdx(data)
}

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
    const WHOLE: [(&str, &str); 6] = [
        ("a password-protected OpenDocument file", "_shell.odf-protected-unsupported"),
        ("an encrypted, distribution-only or DRM-protected HWP 5.0 file", "_shell.hwp-protected-unsupported"),
        ("a password-protected PowerPoint 97-2003 (.ppt)", "_shell.ppt-protected"),
        ("a password-protected Excel 97-2003 (.xls)", "_shell.xls-protected"),
        (ibis_formats::epub::FIXED_LAYOUT_ERROR, "_shell.epub-fixed-layout"),
        (ibis_formats::epub::ENCRYPTED_ERROR, "_shell.epub-encrypted"),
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
            let source = ibis_formats::open(blank).map_err(|e| e.to_string())?.source;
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
    let source = ibis_formats::open(blank).map_err(|e| e.to_string())?.source;
    Ok(ibis_formats::Opened { presentation, source })
}

/// `ibis_odf::open` for any file, the page formats included (the web's opening and the host's `load`).
/// Whether a file of this name is a workbook a window reads a sheet at a time (GitHub issue #418): an .xlsx, .xlsm, .xltx or .xltm.
pub fn is_staged_workbook_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| matches!(e.to_ascii_lowercase().as_str(), "xlsx" | "xlsm" | "xltx" | "xltm"))
}

/// As `open_any`, for a window: a workbook named so (`is_staged_workbook_name`) is read a sheet at a time, and the rest is returned
/// for the window to read (`BaseEditor::set_book_rest`, GitHub issue #418).
pub fn open_any_staged(name: &str, data: Vec<u8>) -> Result<(ibis_formats::Opened, Option<ibis_formats::BookRest>), String> {
    if is_staged_workbook_name(name) && !ibis_formats::is_encrypted(&data) && ibis_formats::can_open_staged(&data) {
        return ibis_formats::open_staged(data).map_err(|e| e.to_string());
    }
    open_any(name, data).map(|opened| (opened, None))
}

pub fn open_any(name: &str, data: Vec<u8>) -> Result<ibis_formats::Opened, String> {
    let extension = name.rsplit_once('.').map(|(_, e)| e);
    if is_fixed_layout(extension, &data) {
        return open_fixed_layout(data.into(), None);
    }
    // A Hancom document (HWP 5.0, HWPX) opens as a converted Word document, which is saved as a new .docx.
    if let Some(format) = ibis_formats::hwp::Format::detect(extension, &data) {
        return format.open(&data).map_err(|e| e.to_string());
    }
    // A statute (.lawtext, .law.txt, the 法令標準 XML) opens as the desktop's 開く opens it (`read_file`): as a document of its law Markdown, which saving can write
    // back as Lawtext or 法令標準 XML.
    if let Some(law) = ibis_formats::lawtext::path_input_to_markdown(std::path::Path::new(name), &data).map_err(|e| e.to_string())? {
        return ibis_formats::markdown::open_markdown_with_base_dir(law.into_bytes(), None).map_err(|e| e.to_string());
    }
    // A file named as a table (`.csv`, `.tsv`, `.tab`) is a table whatever its text looks like (#368).
    if extension.is_some_and(ibis_formats::Kind::is_text_table_extension) {
        return ibis_odf::open_progressive_table_with(data, usize::MAX, None).map(|(opened, _)| opened).map_err(|e| e.to_string());
    }
    ibis_odf::open(data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
