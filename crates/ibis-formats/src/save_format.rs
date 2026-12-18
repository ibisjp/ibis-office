// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one choice of what is written under a file's name (its extension): every save chooses here, the window's (保存, 名前を付けて保存, コピーを作成), the
//! browser's and the host's (Ctrl+S, the file window, the download, the snapshot), the MCP server's `app_save_document` and the command line's `--export`
//! (tasks/doc/test-design/web-save-format-by-name.md, R1). The bytes are made in one place too: `ibis_doc_service::save_bytes`, from this answer.
//!
//! The rules (the design's D1, D2, D2b, D4, D5):
//! - an extension a kind writes is written as that format (a document's `.md` is Markdown, a Marp deck's `.md` its Markdown, a workbook's `.csv` the sheet shown);
//! - an extension that names a format the kind does not write (a document as `.pptx` or `.txt`, a workbook as `.md`, a presentation that is not a Marp deck as
//!   `.md`, an older binary format) is refused: [`Refusal::NotWritten`], nothing is written (a name that says one format and bytes of another);
//! - an extension that names no format (`saved.foo`, `report.v2`), or none, is the kind's own package;
//! - OpenDocument is written on every way (the browser's too);
//! - a law document (opened from Lawtext or law XML) writes `.xml` and `.lawtext`; no other document does.

use crate::Kind;

/// What is known of the document when its bytes are chosen: its kind, whether it is a Marp deck, whether it was read from a law file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveFacts {
    pub kind: Kind,
    pub marp: bool,
    pub law: bool,
}

impl SaveFacts {
    /// The facts of `presentation`, read from `name` (the file's name, for a law document read from `.lawtext`).
    pub fn of(presentation: &ibis_doc_model::Presentation, name: Option<&str>) -> Self {
        Self { kind: Kind::of(presentation), marp: presentation.marp.is_some(), law: is_law_document(presentation, name) }
    }
}

/// What the bytes under the name are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFormat {
    /// The kind's own package (the file as it was read, with the changes): a workbook as .xlsx/.xlsm, any kind under a name that says no format.
    Package,
    /// A document as .docx/.docm (a document read from a .md or a .txt is put on the blank document).
    DocumentPackage,
    /// A presentation as .pptx/.pptm.
    PresentationPackage,
    /// An Office template (.dotx, .dotm, .xltx, .xltm, .potx, .potm).
    Template,
    /// A slide show (.ppsx, .ppsm).
    Slideshow,
    Odt,
    Ods,
    Odp,
    /// A document as Markdown.
    Markdown,
    /// A Marp deck as its Markdown (GitHub #404).
    MarpMarkdown,
    LawXml,
    Lawtext,
    /// The sheet shown as CSV (UTF-8 with a BOM, CRLF).
    Csv,
    /// The sheet shown as tab separated text.
    Tsv,
    /// A workbook as an Excel 97-2003 file.
    Xls,
    /// A drawing as its .vsdx.
    Vsdx,
    /// A PDF as the bytes it was read from (it is looked at, not changed).
    PdfOriginal,
}

/// Why nothing is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The name says a format this kind does not write (the extension, lower case): `file.save-extension-not-written`.
    NotWritten(String),
    /// A drawing is written as .vsdx only: `vsdx.export-extension`.
    DrawingAsVsdxOnly,
}

impl Refusal {
    /// The key of the words that say it (`ibis-office-base`'s tables), and the extension they name.
    pub fn message_key(&self) -> (&'static str, Option<&str>) {
        match self {
            Refusal::NotWritten(ext) => ("file.save-extension-not-written", Some(ext)),
            Refusal::DrawingAsVsdxOnly => ("vsdx.export-extension", None),
        }
    }
}

fn names_a_format(extension: &str) -> bool {
    ibis_doc_model::document_types::names_a_format(extension)
}

/// The extension of `name` (the part after its last dot, when there is something before the dot), as it is written.
pub fn extension_of(name: &str) -> Option<&str> {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => Some(ext),
        _ => None,
    }
}

/// The format written under `name` (its extension; any case), or why nothing is written.
pub fn choose(facts: SaveFacts, name: &str) -> Result<SaveFormat, Refusal> {
    let Some(ext) = extension_of(name) else {
        return Ok(own_format(facts));
    };
    let e = ext.to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();
    let kind: ibis_doc_model::document_types::DocKind = facts.kind.into();
    if facts.kind == Kind::Diagram {
        return match ibis_doc_model::document_types::choose_save(kind, &e, &name_lower, facts.law, facts.marp) {
            Some(_) => Ok(SaveFormat::Vsdx),
            None => Err(Refusal::DrawingAsVsdxOnly),
        };
    }
    let written = ibis_doc_model::document_types::choose_save(kind, &e, &name_lower, facts.law, facts.marp).map(|c| match c {
        ibis_doc_model::document_types::SaveChoice::Package => SaveFormat::Package,
        ibis_doc_model::document_types::SaveChoice::DocumentPackage => SaveFormat::DocumentPackage,
        ibis_doc_model::document_types::SaveChoice::PresentationPackage => SaveFormat::PresentationPackage,
        ibis_doc_model::document_types::SaveChoice::Template => SaveFormat::Template,
        ibis_doc_model::document_types::SaveChoice::Slideshow => SaveFormat::Slideshow,
        ibis_doc_model::document_types::SaveChoice::Odt => SaveFormat::Odt,
        ibis_doc_model::document_types::SaveChoice::Ods => SaveFormat::Ods,
        ibis_doc_model::document_types::SaveChoice::Odp => SaveFormat::Odp,
        ibis_doc_model::document_types::SaveChoice::Markdown => SaveFormat::Markdown,
        ibis_doc_model::document_types::SaveChoice::MarpMarkdown => SaveFormat::MarpMarkdown,
        ibis_doc_model::document_types::SaveChoice::LawXml => SaveFormat::LawXml,
        ibis_doc_model::document_types::SaveChoice::Lawtext => SaveFormat::Lawtext,
        ibis_doc_model::document_types::SaveChoice::Csv => SaveFormat::Csv,
        ibis_doc_model::document_types::SaveChoice::Tsv => SaveFormat::Tsv,
        ibis_doc_model::document_types::SaveChoice::Xls => SaveFormat::Xls,
        ibis_doc_model::document_types::SaveChoice::Vsdx => SaveFormat::Vsdx,
        ibis_doc_model::document_types::SaveChoice::PdfOriginal => SaveFormat::PdfOriginal,
    });
    match written {
        Some(format) => Ok(format),
        // D2: the one place a name of another format is refused (were it to be written as the package, this line would say so).
        None if names_a_format(&e) => Err(Refusal::NotWritten(e)),
        None => Ok(own_format(facts)),
    }
}

/// What a name without a format is written as: the kind's own package.
fn own_format(facts: SaveFacts) -> SaveFormat {
    match facts.kind {
        Kind::Pdf => SaveFormat::PdfOriginal,
        Kind::Diagram => SaveFormat::Vsdx,
        _ => SaveFormat::Package,
    }
}

/// The kind's own extension, put on a name typed without one.
pub fn own_extension(kind: Kind) -> &'static str {
    kind.own_extension()
}

/// Every extension written for a document of `facts` (lower case): what the MCP server takes in `app_save_document` (D6).
pub fn writable_extensions(facts: SaveFacts) -> Vec<&'static str> {
    ibis_doc_model::document_types::WRITABLE_CANDIDATE_EXTENSIONS.iter().copied().filter(|e| choose(facts, &format!("a.{e}")).is_ok()).collect()
}

/// What opening a file under `name` does for its displayed name and for ⌘S (K0173 R12: the one rule shared by desktop, browser, host, and MCP).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenPolicy {
    /// Keep the file's own name and path; ⌘S writes over it in its own format.
    Overwrite,
    /// Keep the file's own name and remember its folder (no writable path); ⌘S announces the new format (`target_ext`) and opens Save As.
    AskSaveAs(&'static str),
    /// Keep the file's own name; read-only (never overwritten).
    ReadOnly,
    /// A template: opens as a new untitled document of the kind.
    NewFromTemplate,
}

/// The one policy deciding how an opened file of `facts` and `name` is named and saved (K0173 R12).
///
/// - Templates (`is_template`: OOXML, legacy `.dot`/`.pot`, ODF `.ott`/`.otp`/`.ots`) open as new untitled documents (`NewFromTemplate`).
/// - Fixed-layout / foreign read-only formats (`Kind::Pdf`, `.jtd`/`.jtt`/`.jttc`, `.oas`/`.oa2`, `.xdw`/`.xbd`, `.ofd`, `.xps`/`.oxps`) stay read-only (`ReadOnly`).
/// - Writable formats (`choose(facts, name).is_ok()`) keep their own name & path and overwrite in place (`Overwrite`).
/// - Unwritable imported formats (`.hwp`, `.hwpx`, `.epub`, `.doc`, `.rtf`, `.txt`/`.text`/`.log`, `.html`/`.htm`, non-law `.xml`, `.ppt`, `.pps`, `.xlsb`, `.xlk`, workbook `.json`) keep their own name on open and ask for Save As as the kind's own extension (`AskSaveAs`).
pub fn open_policy(facts: SaveFacts, name: &str) -> OpenPolicy {
    if let Some(ext) = extension_of(name) {
        let lower = ext.to_ascii_lowercase();
        if crate::is_template(&lower) {
            return OpenPolicy::NewFromTemplate;
        }
        if ibis_doc_model::document_types::is_read_only_extension(&lower) {
            return OpenPolicy::ReadOnly;
        }
    }
    if facts.kind == Kind::Pdf {
        return OpenPolicy::ReadOnly;
    }
    match choose(facts, name) {
        Ok(_) => OpenPolicy::Overwrite,
        Err(_) => OpenPolicy::AskSaveAs(own_extension(facts.kind)),
    }
}

/// Whether `name` can be overwritten in its own format under `facts` (K0173).
pub fn can_overwrite_name(facts: SaveFacts, name: &str) -> bool {
    open_policy(facts, name) == OpenPolicy::Overwrite
}

/// The file name proposed by Save As / download / MCP default save for a document of `facts` opened as `name`.
///
/// For `AskSaveAs(ext)` this replaces the extension with `.{ext}` (e.g. `hancom-sample.hwpx` → `hancom-sample.docx`);
/// for `Overwrite` and others it keeps `name` as is (e.g. `report.odt` → `report.odt`).
pub fn proposed_save_name(facts: SaveFacts, name: &str) -> String {
    match open_policy(facts, name) {
        OpenPolicy::AskSaveAs(ext) => {
            let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
            match file.rsplit_once('.') {
                Some((stem, _)) if !stem.is_empty() => format!("{stem}.{ext}"),
                _ if !file.is_empty() => format!("{file}.{ext}"),
                _ => format!("document.{ext}"),
            }
        }
        _ => name.to_string(),
    }
}

/// Lower-case dotted format label for `name` (e.g. `".hwpx"`), used in the R4 save-as notice.
pub fn format_label(name: &str) -> String {
    match extension_of(name) {
        Some(ext) => format!(".{}", ext.to_ascii_lowercase()),
        None => String::new(),
    }
}

/// Whether the document was read from a law file: a `.lawtext` (`.law.txt`) name, or law Markdown (its first blocks say 法令番号:).
pub fn is_law_document(presentation: &ibis_doc_model::Presentation, name: Option<&str>) -> bool {
    if Kind::of(presentation) != Kind::Document {
        return false;
    }
    let by_name = name.is_some_and(|name| {
        let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
        name.ends_with(".lawtext") || name.ends_with(".law.txt")
    });
    by_name
        || presentation.flow.as_ref().is_some_and(|flow| {
            flow.body.iter().take(8).any(|block| match block {
                ibis_doc_model::flow::Block::Paragraph(p) => p.text().trim_start().starts_with("法令番号:"), // i18n-ok: the marker of a statute in law Markdown, data not UI text
                _ => false,
            })
        })
}
