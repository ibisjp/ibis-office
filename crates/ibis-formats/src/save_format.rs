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

/// The extensions that name a format of some kind (written, or read only): a name with one of them that the kind does not write is refused. The others
/// (`saved.foo`) name no format, and the package is written under them as they are.
const FORMAT_EXTENSIONS: &[&str] = &["xlt", "xla", "xlam", "ppa", "ppam", "txt", "text", "rtf", "html", "htm", "xml", "lawtext", "json", "svg", "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "emf", "wmf"];

fn names_a_format(extension: &str) -> bool {
    let e = extension.to_ascii_lowercase();
    Kind::OPENABLE_EXTENSIONS.contains(&e.as_str()) || FORMAT_EXTENSIONS.contains(&e.as_str())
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
    let written = match facts.kind {
        Kind::Pdf => Some(SaveFormat::PdfOriginal),
        Kind::Diagram => return if e == "vsdx" { Ok(SaveFormat::Vsdx) } else { Err(Refusal::DrawingAsVsdxOnly) },
        Kind::Document => match e.as_str() {
            "docx" | "docm" => Some(SaveFormat::DocumentPackage),
            "dotx" | "dotm" => Some(SaveFormat::Template),
            "odt" => Some(SaveFormat::Odt),
            "md" | "markdown" => Some(SaveFormat::Markdown),
            "xml" if facts.law => Some(SaveFormat::LawXml),
            "lawtext" if facts.law => Some(SaveFormat::Lawtext),
            "txt" if facts.law && name.to_ascii_lowercase().ends_with(".law.txt") => Some(SaveFormat::Lawtext),
            _ => None,
        },
        Kind::Workbook => match e.as_str() {
            "xlsx" | "xlsm" => Some(SaveFormat::Package),
            "xltx" | "xltm" => Some(SaveFormat::Template),
            "xls" => Some(SaveFormat::Xls),
            "ods" => Some(SaveFormat::Ods),
            "csv" => Some(SaveFormat::Csv),
            "tsv" | "tab" | "txt" => Some(SaveFormat::Tsv),
            _ => None,
        },
        Kind::Presentation => match e.as_str() {
            "pptx" | "pptm" => Some(SaveFormat::PresentationPackage),
            "potx" | "potm" => Some(SaveFormat::Template),
            "ppsx" | "ppsm" => Some(SaveFormat::Slideshow),
            "odp" => Some(SaveFormat::Odp),
            "md" | "markdown" if facts.marp => Some(SaveFormat::MarpMarkdown),
            _ => None,
        },
    };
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
    match kind {
        Kind::Document => "docx",
        Kind::Workbook => "xlsx",
        Kind::Presentation => "pptx",
        Kind::Pdf => "pdf",
        Kind::Diagram => "vsdx",
    }
}

/// Every extension written for a document of `facts` (lower case): what the MCP server takes in `app_save_document` (D6).
pub fn writable_extensions(facts: SaveFacts) -> Vec<&'static str> {
    const ALL: &[&str] = &[
        "docx", "docm", "dotx", "dotm", "odt", "md", "markdown", "xml", "lawtext", "xlsx", "xlsm", "xltx", "xltm", "xls", "ods", "csv", "tsv", "tab", "txt", "pptx", "pptm", "potx",
        "potm", "ppsx", "ppsm", "odp", "vsdx", "pdf",
    ];
    ALL.iter().copied().filter(|e| choose(facts, &format!("a.{e}")).is_ok()).collect()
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
