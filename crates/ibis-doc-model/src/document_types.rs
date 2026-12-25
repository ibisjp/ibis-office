// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The single source of truth for every file extension, document kind, MIME type, UTI, save format,
//! and picker subset in ibisOffice (K0185, K0189 D1-A).
//!
//! No other production file outside this module hardcodes extension lists or extension string comparisons
//! (enforced by `crates/ibis-office-app/tests/k0189_extension_list_rule.rs`, T30–T32).

/// The high-level document kind associated with a file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocKind {
    Presentation,
    Workbook,
    Document,
    Pdf,
    /// A drawing (`.vsdx` that ibisOffice wrote and edits, #292).
    Diagram,
}

impl DocKind {
    /// The canonical extension of `self` (used when creating a new file or adding a default extension).
    pub const fn own_extension(self) -> &'static str {
        match self {
            DocKind::Document => EXT_DOCX,
            DocKind::Workbook => EXT_XLSX,
            DocKind::Presentation => EXT_PPTX,
            DocKind::Pdf => EXT_PDF,
            DocKind::Diagram => EXT_VSDX,
        }
    }

    /// Parse a canonical kind name (`"docx"`, `"xlsx"`, `"pptx"`, `"pdf"`, `"vsdx"`), case-insensitive.
    pub fn from_own_extension(ext: &str) -> Option<Self> {
        if ext.eq_ignore_ascii_case(EXT_DOCX) {
            Some(DocKind::Document)
        } else if ext.eq_ignore_ascii_case(EXT_XLSX) {
            Some(DocKind::Workbook)
        } else if ext.eq_ignore_ascii_case(EXT_PPTX) {
            Some(DocKind::Presentation)
        } else if ext.eq_ignore_ascii_case(EXT_PDF) {
            Some(DocKind::Pdf)
        } else if ext.eq_ignore_ascii_case(EXT_VSDX) {
            Some(DocKind::Diagram)
        } else {
            None
        }
    }

    /// Whether the app draws the first page of a file of this kind as a picture (K0185).
    pub const fn draws_first_page(self) -> bool {
        match self {
            DocKind::Presentation | DocKind::Workbook | DocKind::Document | DocKind::Pdf | DocKind::Diagram => true,
        }
    }
}

/// Canonical individual extension constants (kept only here so callers never write extension literals).
pub const EXT_DOCX: &str = "docx";
pub const EXT_DOC: &str = "doc";
pub const EXT_HTML: &str = "html";
pub const EXT_XLSX: &str = "xlsx";
pub const EXT_PPTX: &str = "pptx";
pub const EXT_PDF: &str = "pdf";
pub const EXT_VSDX: &str = "vsdx";
pub const EXT_MD: &str = "md";
pub const EXT_CSV: &str = "csv";
pub const EXT_TSV: &str = "tsv";
pub const EXT_ODS: &str = "ods";
pub const EXT_XLS: &str = "xls";
pub const EXT_ODT: &str = "odt";
pub const EXT_TXT: &str = "txt";
pub const EXT_RTF: &str = "rtf";
pub const EXT_CRTX: &str = "crtx";
pub const EXT_XML: &str = "xml";
pub const EXT_LAWTEXT: &str = "lawtext";
pub const EXT_JSON: &str = "json";
pub const EXT_EML: &str = "eml";

/// Editable new-document kinds accepted by MCP `app_new_document`.
pub const NEW_DOCUMENT_KINDS: [&str; 4] = [EXT_DOCX, EXT_XLSX, EXT_PPTX, EXT_VSDX];

/// Screen-level customizable toolbar format ids (`("docx", "settings.document")`, ...).
pub const TOOLBAR_SCREEN_FORMATS: [(&str, &str); 3] = [
    (EXT_DOCX, "settings.document"),
    (EXT_XLSX, "settings.spreadsheet"),
    (EXT_PPTX, "settings.presentation"),
];

/// Canonical PDF export standards shared by CLI `--export`, MCP `app_export_document`, and `app.export.pdf-standard` (#417 D11 / T32 / T36).
pub const PDF_STANDARDS: [&str; 5] = ["pdf", "pdf-ua-1", "pdfa-2a", "pdfa-2b", "pdfa-3b"];

/// Export formats supported by MCP `app_export` (`pdf`, `png`, `pdf-ua-1`, `pdfa-2a`, `pdfa-2b`, `pdfa-3b`, `pptx`).
pub const MCP_EXPORT_FORMATS: [&str; 7] = ["pdf", "png", "pdf-ua-1", "pdfa-2a", "pdfa-2b", "pdfa-3b", "pptx"];

/// CLI `--export` help list (kept here so `cli_help.rs` does not repeat format extension names).
pub const CLI_EXPORT_FORMATS_HELP: &str = "png, pdf, pdf-ua-1, pdfa-2a, pdfa-2b, pdfa-3b, pdf-image, html, md, pptx, docx, txt, lawxml, lawtext, sbom-review, sbom-table, tls-cbom, cbom-plan, cbom-check, row-heights, ui";

/// What the app does with the files of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The app edits and saves the format.
    Editor,
    /// The app only shows it (or reads it to convert).
    Viewer,
}

/// Property bitflags on an [`Entry`].
pub mod flags {
    pub const NONE: u32 = 0;
    pub const MACROS: u32 = 1 << 0;
    pub const SLIDESHOW: u32 = 1 << 1;
    pub const TEMPLATE: u32 = 1 << 2;
    pub const TEXT_TABLE: u32 = 1 << 3;
    pub const MARKDOWN: u32 = 1 << 4;
    pub const OOXML_PACKAGE: u32 = 1 << 5;
    pub const OLD_PRESENTATION: u32 = 1 << 6;
    pub const SAVE_AS_NEW: u32 = 1 << 7;
    pub const TEXT_FORMAT: u32 = 1 << 8;
    pub const STAGED_WORKBOOK: u32 = 1 << 9;
    pub const OOXML_DOCUMENT: u32 = 1 << 10;
    pub const OPENDOCUMENT: u32 = 1 << 11;
    pub const FIXED_LAYOUT: u32 = 1 << 12;
    pub const TAB_DELIMITED: u32 = 1 << 13;
    pub const AUDIT_OFFICE: u32 = 1 << 14;
    pub const FOREIGN_CONVERT_DOCX: u32 = 1 << 15;
    pub const READ_ONLY: u32 = 1 << 16;
    /// Format without a native page-break concept that defaults to Web Layout in the document screen (K0261 R9 / D3).
    pub const PAGELESS_DEFAULT: u32 = 1 << 17;
}

/// One extension of a group with all of its metadata (kind, UTI, MIME types, property flags, macro-free counterpart).
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub extension: &'static str,
    pub kind: DocKind,
    /// The identifier of the system's or Office's uniform type; `None` where the extension is all there is.
    pub uti: Option<&'static str>,
    /// MIME types for Linux freedesktop / Android / Web (first is primary).
    pub mimes: &'static [&'static str],
    /// Bitmask of [`flags`].
    pub props: u32,
    /// Macro-free counterpart extension when stripping macros on save (`docm -> docx`, etc.).
    pub macro_free: Option<&'static str>,
}

impl Entry {
    pub const fn has(&self, flag: u32) -> bool {
        (self.props & flag) != 0
    }
}

const fn e(
    extension: &'static str,
    kind: DocKind,
    uti: Option<&'static str>,
    mimes: &'static [&'static str],
    props: u32,
    macro_free: Option<&'static str>,
) -> Entry {
    Entry { extension, kind, uti, mimes, props, macro_free }
}

/// The files of one kind, as Finder / Open dialog lists them.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub name: &'static str,
    /// i18n key for the group's display name in the Open dialog (`file.open-filter.*`).
    pub i18n_key: &'static str,
    /// The icon file of the app's Resources (macOS), if the group has its own.
    pub icon: Option<&'static str>,
    pub role: Role,
    pub entries: &'static [Entry],
}

/// A type the app itself declares (exported on macOS, imported on iOS).
#[derive(Clone, Copy, Debug)]
pub struct OwnType {
    pub extension: &'static str,
    pub description: &'static str,
    pub conforms_to: &'static [&'static str],
    pub mime: &'static [&'static str],
}

/// An external UTI imported on iOS so its filename extension resolves even when the owning app (e.g. Apple Mail or a Markdown app on Simulator / clean devices) is absent.
#[derive(Clone, Copy, Debug)]
struct ImportedType {
    uti: &'static str,
    extensions: &'static [&'static str],
    description: &'static str,
    conforms_to: &'static [&'static str],
    mime: &'static [&'static str],
}

/// External UTIs used in `GROUPS` that are not declared in iOS `MobileCoreTypes.bundle` (verified against iOS 26.4 RuntimeRoot).
const IMPORTED_EXTERNAL_TYPES: &[ImportedType] = &[
    ImportedType {
        uti: "net.daringfireball.markdown",
        extensions: &["md", "markdown"],
        description: "Markdown document",
        conforms_to: &["public.plain-text"],
        mime: &["text/markdown"],
    },
    ImportedType {
        uti: "com.apple.mail.email",
        extensions: &["eml"],
        description: "Email message",
        conforms_to: &["public.data", "public.email-message"],
        mime: &["message/rfc822"],
    },
];

pub const OWN_TYPES: &[OwnType] = &[
    OwnType { extension: "xps", description: "XPS document", conforms_to: &["public.data", "public.content"], mime: &["application/vnd.ms-xpsdocument"] },
    OwnType { extension: "oxps", description: "OpenXPS document", conforms_to: &["public.data", "public.content"], mime: &["application/oxps"] },
    OwnType { extension: "xdw", description: "DocuWorks document", conforms_to: &["public.data", "public.content"], mime: &["application/vnd.fujixerox.docuworks"] },
    OwnType { extension: "xbd", description: "DocuWorks binder", conforms_to: &["public.data", "public.content"], mime: &["application/vnd.fujixerox.docuworks.binder"] },
    OwnType { extension: "tab", description: "Tab-separated text", conforms_to: &["public.tab-separated-values-text"], mime: &[] },
];

/// The identifier of the app's own type for `extension`.
pub fn own_uti(extension: &str) -> String {
    format!("jp.ne.ibis.ibisOffice.{extension}")
}

const MD_UTI: Option<&str> = Some("net.daringfireball.markdown");

use flags as F;

/// The single authoritative table of every openable extension and its group.
pub const GROUPS: &[Group] = &[
    Group {
        name: "Document (Word, OpenDocument text)",
        i18n_key: "file.open-filter.document",
        icon: Some("DocIcon"),
        role: Role::Editor,
        entries: &[
            e("docx", DocKind::Document, Some("org.openxmlformats.wordprocessingml.document"), &["application/vnd.openxmlformats-officedocument.wordprocessingml.document"], F::OOXML_PACKAGE | F::OOXML_DOCUMENT | F::AUDIT_OFFICE, None),
            e("docm", DocKind::Document, Some("org.openxmlformats.wordprocessingml.document.macroenabled"), &["application/vnd.ms-word.document.macroEnabled.12"], F::MACROS | F::OOXML_PACKAGE | F::OOXML_DOCUMENT | F::AUDIT_OFFICE, Some("docx")),
            e("dotx", DocKind::Document, Some("org.openxmlformats.wordprocessingml.template"), &["application/vnd.openxmlformats-officedocument.wordprocessingml.template"], F::TEMPLATE | F::OOXML_PACKAGE | F::OOXML_DOCUMENT, None),
            e("dotm", DocKind::Document, Some("org.openxmlformats.wordprocessingml.template.macroenabled"), &["application/vnd.ms-word.template.macroEnabled.12"], F::MACROS | F::TEMPLATE | F::OOXML_PACKAGE | F::OOXML_DOCUMENT, Some("dotx")),
            e("doc", DocKind::Document, Some("com.microsoft.word.doc"), &["application/msword"], F::SAVE_AS_NEW, None),
            e("dot", DocKind::Document, Some("com.microsoft.word.dot"), &["application/msword"], F::TEMPLATE | F::SAVE_AS_NEW, None),
            e("odt", DocKind::Document, Some("org.oasis-open.opendocument.text"), &["application/vnd.oasis.opendocument.text"], F::SAVE_AS_NEW | F::OPENDOCUMENT, None),
            e("ott", DocKind::Document, Some("org.oasis-open.opendocument.text-template"), &["application/vnd.oasis.opendocument.text-template"], F::TEMPLATE | F::SAVE_AS_NEW | F::OPENDOCUMENT, None),
        ],
    },
    Group {
        name: "Spreadsheet (Excel, OpenDocument spreadsheet)",
        i18n_key: "file.open-filter.spreadsheet",
        icon: Some("SheetIcon"),
        role: Role::Editor,
        entries: &[
            e("xlsx", DocKind::Workbook, Some("org.openxmlformats.spreadsheetml.sheet"), &["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"], F::OOXML_PACKAGE | F::STAGED_WORKBOOK | F::AUDIT_OFFICE, None),
            e("xlsm", DocKind::Workbook, Some("org.openxmlformats.spreadsheetml.sheet.macroenabled"), &["application/vnd.ms-excel.sheet.macroEnabled.12"], F::MACROS | F::OOXML_PACKAGE | F::STAGED_WORKBOOK | F::AUDIT_OFFICE, Some("xlsx")),
            e("xlsb", DocKind::Workbook, Some("com.microsoft.excel.sheet.binary.macroenabled"), &["application/vnd.ms-excel.sheet.binary.macroEnabled.12"], F::NONE, None),
            e("xls", DocKind::Workbook, Some("com.microsoft.excel.xls"), &["application/vnd.ms-excel"], F::SAVE_AS_NEW, None),
            e("xltx", DocKind::Workbook, Some("org.openxmlformats.spreadsheetml.template"), &["application/vnd.openxmlformats-officedocument.spreadsheetml.template"], F::TEMPLATE | F::OOXML_PACKAGE | F::STAGED_WORKBOOK, None),
            e("xltm", DocKind::Workbook, Some("org.openxmlformats.spreadsheetml.template.macroenabled"), &["application/vnd.ms-excel.template.macroEnabled.12"], F::MACROS | F::TEMPLATE | F::OOXML_PACKAGE | F::STAGED_WORKBOOK, Some("xltx")),
            e("xlk", DocKind::Workbook, None, &["application/x-ibisoffice-xlk"], F::NONE, None),
            e("ods", DocKind::Workbook, Some("org.oasis-open.opendocument.spreadsheet"), &["application/vnd.oasis.opendocument.spreadsheet"], F::SAVE_AS_NEW | F::OPENDOCUMENT, None),
            e("ots", DocKind::Workbook, Some("org.oasis-open.opendocument.spreadsheet-template"), &["application/vnd.oasis.opendocument.spreadsheet-template"], F::TEMPLATE | F::OPENDOCUMENT, None),
        ],
    },
    Group {
        name: "CSV / TSV text table",
        i18n_key: "file.open-filter.csv",
        icon: Some("SheetIcon"),
        role: Role::Editor,
        entries: &[
            e("csv", DocKind::Workbook, Some("public.comma-separated-values-text"), &["text/csv"], F::TEXT_TABLE | F::TEXT_FORMAT, None),
            e("tsv", DocKind::Workbook, Some("public.tab-separated-values-text"), &["text/tab-separated-values"], F::TEXT_TABLE | F::TEXT_FORMAT | F::TAB_DELIMITED, None),
            e("tab", DocKind::Workbook, Some("jp.ne.ibis.ibisOffice.tab"), &["application/x-ibisoffice-tab"], F::TEXT_TABLE | F::TEXT_FORMAT | F::TAB_DELIMITED, None),
        ],
    },
    Group {
        name: "Presentation (PowerPoint, OpenDocument presentation)",
        i18n_key: "file.open-filter.presentation",
        icon: Some("SlideIcon"),
        role: Role::Editor,
        entries: &[
            e("pptx", DocKind::Presentation, Some("org.openxmlformats.presentationml.presentation"), &["application/vnd.openxmlformats-officedocument.presentationml.presentation"], F::OOXML_PACKAGE | F::AUDIT_OFFICE, None),
            e("pptm", DocKind::Presentation, Some("org.openxmlformats.presentationml.presentation.macroenabled"), &["application/vnd.ms-powerpoint.presentation.macroEnabled.12"], F::MACROS | F::OOXML_PACKAGE | F::AUDIT_OFFICE, Some("pptx")),
            e("ppsx", DocKind::Presentation, Some("org.openxmlformats.presentationml.slideshow"), &["application/vnd.openxmlformats-officedocument.presentationml.slideshow"], F::SLIDESHOW | F::OOXML_PACKAGE, None),
            e("ppsm", DocKind::Presentation, Some("org.openxmlformats.presentationml.slideshow.macroenabled"), &["application/vnd.ms-powerpoint.slideshow.macroEnabled.12"], F::MACROS | F::SLIDESHOW | F::OOXML_PACKAGE, Some("ppsx")),
            e("potx", DocKind::Presentation, Some("org.openxmlformats.presentationml.template"), &["application/vnd.openxmlformats-officedocument.presentationml.template"], F::TEMPLATE | F::OOXML_PACKAGE, None),
            e("potm", DocKind::Presentation, Some("org.openxmlformats.presentationml.template.macroenabled"), &["application/vnd.ms-powerpoint.template.macroEnabled.12"], F::MACROS | F::TEMPLATE | F::OOXML_PACKAGE, Some("potx")),
            e("ppt", DocKind::Presentation, Some("com.microsoft.powerpoint.ppt"), &["application/vnd.ms-powerpoint"], F::OLD_PRESENTATION | F::SAVE_AS_NEW, None),
            e("pps", DocKind::Presentation, Some("com.microsoft.powerpoint.pps"), &["application/vnd.ms-powerpoint"], F::OLD_PRESENTATION | F::SAVE_AS_NEW, None),
            e("pot", DocKind::Presentation, Some("com.microsoft.powerpoint.pot"), &["application/vnd.ms-powerpoint"], F::TEMPLATE | F::OLD_PRESENTATION | F::SAVE_AS_NEW, None),
            e("odp", DocKind::Presentation, Some("org.oasis-open.opendocument.presentation"), &["application/vnd.oasis.opendocument.presentation"], F::OLD_PRESENTATION | F::SAVE_AS_NEW | F::OPENDOCUMENT, None),
            e("otp", DocKind::Presentation, Some("org.oasis-open.opendocument.presentation-template"), &["application/vnd.oasis.opendocument.presentation-template"], F::TEMPLATE | F::OLD_PRESENTATION | F::SAVE_AS_NEW | F::OPENDOCUMENT, None),
        ],
    },
    Group {
        name: "Markdown document",
        i18n_key: "file.open-filter.markdown",
        icon: Some("DocIcon"),
        role: Role::Editor,
        entries: &[
            e("md", DocKind::Document, MD_UTI, &["text/markdown"], F::MARKDOWN | F::TEXT_FORMAT | F::PAGELESS_DEFAULT, None),
            e("markdown", DocKind::Document, MD_UTI, &["text/markdown"], F::MARKDOWN | F::TEXT_FORMAT | F::PAGELESS_DEFAULT, None),
        ],
    },
    Group {
        name: "Hangul document",
        i18n_key: "file.open-filter.hangul",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("hwp", DocKind::Document, None, &["application/x-hwp"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX, None),
            e("hwpx", DocKind::Document, None, &["application/x-hwpx"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX, None),
        ],
    },
    Group {
        name: "EPUB book",
        i18n_key: "file.open-filter.epub",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("epub", DocKind::Document, Some("org.idpf.epub-container"), &["application/epub+zip"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX, None),
        ],
    },
    Group {
        name: "WordPerfect document",
        i18n_key: "file.open-filter.wordperfect",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("wpd", DocKind::Document, None, &["application/vnd.wordperfect"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX, None),
            e("wp6", DocKind::Document, None, &["application/vnd.wordperfect"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX, None),
        ],
    },
    Group {
        name: "Email message",
        i18n_key: "file.open-filter.eml",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("eml", DocKind::Document, Some("com.apple.mail.email"), &["message/rfc822"], F::SAVE_AS_NEW | F::FOREIGN_CONVERT_DOCX | F::PAGELESS_DEFAULT, None),
        ],
    },
    Group {
        name: "Ichitaro document",
        i18n_key: "file.open-filter.ichitaro",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("jtd", DocKind::Document, None, &["application/x-ichitaro-jtd"], F::READ_ONLY, None),
            e("jtt", DocKind::Document, None, &["application/x-ichitaro-jtt"], F::READ_ONLY, None),
            e("jttc", DocKind::Document, None, &["application/x-ichitaro-jttc"], F::READ_ONLY, None),
        ],
    },
    Group {
        name: "OASYS document",
        i18n_key: "file.open-filter.oasys",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("oas", DocKind::Document, None, &["application/x-oasys"], F::READ_ONLY, None),
            e("oa2", DocKind::Document, None, &["application/x-oasys-win"], F::READ_ONLY, None),
        ],
    },
    Group {
        name: "PDF document",
        i18n_key: "file.open-filter.pdf",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("pdf", DocKind::Pdf, Some("com.adobe.pdf"), &["application/pdf"], F::SAVE_AS_NEW | F::FIXED_LAYOUT, None),
        ],
    },
    Group {
        name: "OFD document",
        i18n_key: "file.open-filter.ofd",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("ofd", DocKind::Pdf, None, &["application/ofd"], F::FIXED_LAYOUT | F::READ_ONLY, None),
        ],
    },
    Group {
        name: "XPS document",
        i18n_key: "file.open-filter.xps",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("xps", DocKind::Pdf, Some("jp.ne.ibis.ibisOffice.xps"), &["application/vnd.ms-xpsdocument"], F::FIXED_LAYOUT | F::READ_ONLY, None),
            e("oxps", DocKind::Pdf, Some("jp.ne.ibis.ibisOffice.oxps"), &["application/oxps"], F::FIXED_LAYOUT | F::READ_ONLY, None),
        ],
    },
    Group {
        name: "DocuWorks document",
        i18n_key: "file.open-filter.xdw",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("xdw", DocKind::Pdf, Some("jp.ne.ibis.ibisOffice.xdw"), &["application/vnd.fujixerox.docuworks"], F::FIXED_LAYOUT | F::READ_ONLY, None),
        ],
    },
    Group {
        name: "DocuWorks binder",
        i18n_key: "file.open-filter.xbd",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("xbd", DocKind::Pdf, Some("jp.ne.ibis.ibisOffice.xbd"), &["application/vnd.fujixerox.docuworks.binder"], F::FIXED_LAYOUT | F::READ_ONLY, None),
        ],
    },
    Group {
        name: "Visio drawing",
        i18n_key: "file.open-filter.vsdx",
        icon: None,
        role: Role::Viewer,
        entries: &[
            e("vsdx", DocKind::Pdf, None, &["application/vnd.ms-visio.drawing"], F::FIXED_LAYOUT, None),
        ],
    },
];

/// Every openable extension (flat slice derived from [`GROUPS`], verified 1-to-1 by tests).
pub const OPENABLE_EXTENSIONS: &[&str] = &[
    "pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "ppt", "pps", "pot", "odp", "otp",
    "xlsx", "xlsm", "xlsb", "xls", "ods", "ots", "csv", "tsv", "tab", "xltx", "xltm", "xlk",
    "docx", "docm", "dotx", "dotm", "doc", "dot", "odt", "ott", "hwp", "hwpx", "epub", "wpd", "wp6", "eml", "md", "markdown", "jtd", "jtt", "jttc", "oas", "oa2",
    "pdf", "ofd", "xps", "oxps", "xdw", "xbd", "vsdx",
];

/// The extensions of text tables (`csv`, `tsv`, `tab`).
pub const TEXT_TABLE_EXTENSIONS: &[&str] = &["csv", "tsv", "tab"];

/// The text formats the app reads by converting them to a document (`DocxConvertFormat`), also offered in associations.
pub const ALSO_CONVERTED: &[&str] = &["rtf", "txt"];

/// Picture file extensions accepted by picture insertion commands and drag-and-drop (K0230 R1 / T12).
pub const PICTURE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "svg", "tif", "tiff", "emf", "wmf"];

/// Additional known format extensions (non-openable or special-purpose) used by `save_format` refusal checks.
pub const AUXILIARY_FORMAT_EXTENSIONS: &[&str] = &[
    "xlt", "xla", "xlam", "ppa", "ppam", "txt", "text", "log", "rtf", "html", "htm", "xml", "lawtext",
    "json", "svg", "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "emf", "wmf",
];

/// Non-openable extensions that still trigger "Save as new file" instead of overwriting when read (`editor.rs`).
const EXTRA_SAVE_AS_NEW_EXTENSIONS: &[&str] = &["rtf", "txt", "text", "log", "html", "htm"];

/// Non-`GROUPS` pageless text/markup extensions that default to Web Layout when opened in the document screen (K0261 R9 / D3).
const EXTRA_PAGELESS_DEFAULT_EXTENSIONS: &[&str] = &["html", "htm", "txt", "text", "log"];

/// Settings > File associations table groups (19 rows, K0106/K0111/K0189).
pub const ASSOC_FORMATS: &[(&str, &[&str])] = &[
    ("settings.assoc.docx", &["docx", "docm", "dotx", "dotm", "doc", "dot"]),
    ("settings.assoc.odt", &["odt", "ott"]),
    ("settings.assoc.rtf", &["rtf"]),
    ("settings.assoc.markdown", &["md", "markdown"]),
    ("settings.assoc.text", &["txt"]),
    ("settings.assoc.xlsx", &["xlsx", "xlsm", "xlsb", "xls", "xltx", "xltm", "xlk"]),
    ("settings.assoc.ods", &["ods", "ots"]),
    ("settings.assoc.csv", &["csv", "tsv", "tab"]),
    ("settings.assoc.pptx", &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "ppt", "pps", "pot"]),
    ("settings.assoc.odp", &["odp", "otp"]),
    ("settings.assoc.pdf", &["pdf"]),
    ("settings.assoc.xps", &["xps", "oxps"]),
    ("settings.assoc.ofd", &["ofd"]),
    ("settings.assoc.xdw", &["xdw", "xbd"]),
    ("settings.assoc.hangul", &["hwp", "hwpx"]),
    ("settings.assoc.epub", &["epub"]),
    ("settings.assoc.wordperfect", &["wpd", "wp6"]),
    ("settings.assoc.eml", &["eml"]),
    ("settings.assoc.ichitaro", &["jtd", "jtt", "jttc"]),
    ("settings.assoc.oasys", &["oas", "oa2"]),
    ("settings.assoc.visio", &["vsdx"]),
];

/// Save-as dialog format choices for each screen (i18n label key, extension).
pub const SAVE_FORMATS_DOCUMENT: &[(&str, &str)] = &[
    ("file.save-format.docx", "docx"),
    ("file.save-format.dotx", "dotx"),
    ("file.save-format.odt", "odt"),
    ("file.save-format.md", "md"),
];

pub const SAVE_FORMATS_WORKBOOK: &[(&str, &str)] = &[
    ("file.save-format.xlsx", "xlsx"),
    ("file.save-format.xltx", "xltx"),
    ("file.save-format.xls", "xls"),
    ("file.save-format.ods", "ods"),
    ("file.save-format.csv", "csv"),
    ("file.save-format.tsv", "tsv"),
];

pub const SAVE_FORMATS_PRESENTATION: &[(&str, &str)] = &[
    ("file.save-format.pptx", "pptx"),
    ("file.save-format.ppsx", "ppsx"),
    ("file.save-format.potx", "potx"),
    ("file.save-format.odp", "odp"),
];

pub const SAVE_FORMATS_VSDX: &[(&str, &str)] = &[
    ("file.save-format.vsdx", "vsdx"),
];

/// All extensions that `save_format::writable_extensions` checks against `choose`.
pub const WRITABLE_CANDIDATE_EXTENSIONS: &[&str] = &[
    "docx", "docm", "dotx", "dotm", "odt", "md", "markdown", "xml", "lawtext",
    "xlsx", "xlsm", "xltx", "xltm", "xls", "ods", "csv", "tsv", "tab", "txt",
    "pptx", "pptm", "potx", "potm", "ppsx", "ppsm", "odp",
    "vsdx", "pdf",
];

// ---- Lookup and predicate helpers (single table lookup) ----

/// Whether `extension` (with or without leading `.`, ASCII case-insensitive) is a supported picture format (K0230).
pub fn is_picture_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    PICTURE_EXTENSIONS.iter().any(|p| p.eq_ignore_ascii_case(ext))
}

/// Whether `path` has a supported picture extension (K0230).
pub fn is_picture_path(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(is_picture_extension)
}

/// Whether `name` (file name or path string, e.g. from browser `File.name`) has a supported picture extension (K0230 R10).
pub fn is_picture_name(name: &str) -> bool {
    name.rsplit(['/', '\\'])
        .next()
        .and_then(|base| base.rsplit_once('.'))
        .is_some_and(|(stem, ext)| !stem.is_empty() && is_picture_extension(ext))
}

/// Look up an openable extension entry (case-insensitive, with or without leading `.`).
pub fn entry_of_in<'a>(groups: &'a [Group], extension: &str) -> Option<&'a Entry> {
    let ext = extension.trim_start_matches('.');
    groups.iter().flat_map(|g| g.entries.iter()).find(|entry| entry.extension.eq_ignore_ascii_case(ext))
}

/// Look up an openable extension entry in [`GROUPS`].
pub fn entry_of(extension: &str) -> Option<&'static Entry> {
    entry_of_in(GROUPS, extension)
}

/// The [`DocKind`] of `extension`, looked up from [`GROUPS`].
pub fn kind_from_extension_in(groups: &[Group], extension: &str) -> Option<DocKind> {
    entry_of_in(groups, extension).map(|e| e.kind)
}

/// The [`DocKind`] of `extension`, looked up from [`GROUPS`].
pub fn kind_from_extension(extension: &str) -> Option<DocKind> {
    kind_from_extension_in(GROUPS, extension)
}

/// Every openable extension from `groups` in group order (T22).
pub fn openable_extensions_in(groups: &[Group]) -> Vec<&'static str> {
    groups.iter().flat_map(|g| g.entries.iter().map(|e| e.extension)).collect()
}

/// Every openable extension as `Vec<String>` for `PathFilter::extensions`.
pub fn openable_extensions_vec() -> Vec<String> {
    openable_extensions_in(GROUPS).into_iter().map(str::to_string).collect()
}

/// Filter list `(group i18n key, extensions)` for the Open dialog derived from `groups` (T22, D2-A).
pub fn open_dialog_filters_in(groups: &[Group]) -> Vec<(&'static str, Vec<&'static str>)> {
    groups.iter().map(|g| (g.i18n_key, g.entries.iter().map(|e| e.extension).collect())).collect()
}

/// Whether `extension` names a file with macros (`docm`, `xlsm`, `pptm`, `ppsm`, `potm`, `dotm`, `xltm`).
/// Note: matches historical `Kind::has_macros` (`docm`, `xlsm`, `pptm`, `ppsm`, `potm`) plus template macros via `is_macro_enabled`.
pub fn has_macros(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    entry_of(ext).is_some_and(|e| e.has(F::MACROS) && !matches!(e.extension, "dotm" | "xltm"))
}

/// Macro-free counterpart extension when saving without macros (`xlsm -> xlsx`, `docm -> docx`, ...).
pub fn macro_free_extension(extension: &str) -> Option<&'static str> {
    entry_of(extension).and_then(|e| e.macro_free)
}

pub fn is_slideshow(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::SLIDESHOW))
}

pub fn is_template(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case(EXT_CRTX) || entry_of(ext).is_some_and(|e| e.has(F::TEMPLATE))
}

pub fn is_chart_template(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case(EXT_CRTX)
}

pub fn is_text_table(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::TEXT_TABLE))
}

pub fn is_tab_delimited(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::TAB_DELIMITED))
}

pub fn is_tsv(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case(EXT_TSV)
}

pub fn is_csv(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case(EXT_CSV)
}

pub fn is_markdown(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::MARKDOWN))
}

pub fn is_markdown_or_text_export(format: &str) -> bool {
    is_markdown(format) || format.eq_ignore_ascii_case(EXT_TXT) || format.eq_ignore_ascii_case("text")
}

pub fn is_ooxml_package(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::OOXML_PACKAGE))
}

pub fn is_ooxml_document(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::OOXML_DOCUMENT))
}

pub fn is_staged_workbook(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::STAGED_WORKBOOK))
}

pub fn is_old_presentation(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::OLD_PRESENTATION))
}

pub fn is_fixed_layout_extension(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::FIXED_LAYOUT))
}

pub fn is_save_as_new_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    entry_of(ext).is_some_and(|e| e.has(F::SAVE_AS_NEW))
        || EXTRA_SAVE_AS_NEW_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_text_quicklook_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case(EXT_TXT) || entry_of(ext).is_some_and(|e| e.has(F::TEXT_FORMAT))
}

pub fn is_audit_office_extension(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::AUDIT_OFFICE))
}

pub fn is_foreign_docx_convert_extension(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::FOREIGN_CONVERT_DOCX))
}

/// Whether `extension` names a pageless document format (`.md`, `.markdown`, `.eml`, `.html`, `.htm`, `.txt`, `.text`, `.log`)
/// that defaults to Web Layout when opened in the document screen (K0261 R9 / D3).
pub fn is_pageless_default_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    entry_of(ext).is_some_and(|e| e.has(F::PAGELESS_DEFAULT))
        || EXTRA_PAGELESS_DEFAULT_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

/// Read-only foreign/fixed-layout extensions that are never edited or overwritten in place (K0173 R12).
pub fn is_read_only_extension(extension: &str) -> bool {
    entry_of(extension).is_some_and(|e| e.has(F::READ_ONLY))
}

/// Whether the extension names a document that is never plain text (a table of text and Markdown are): content of no document format is then an error (#321).
pub fn names_a_document(extension: &str) -> bool {
    entry_of(extension.trim_start_matches('.')).is_some_and(|e| !e.has(F::TEXT_FORMAT))
}

pub fn is_editable_core_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case(EXT_DOCX) || ext.eq_ignore_ascii_case(EXT_XLSX) || ext.eq_ignore_ascii_case(EXT_PPTX)
}

pub fn is_ext(extension: &str, target: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case(target)
}

pub fn is_hwp(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case("hwp")
}

pub fn is_hwpx(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case("hwpx")
}

pub fn is_epub(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case("epub")
}

pub fn is_wordperfect(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case("wpd") || ext.eq_ignore_ascii_case("wp6")
}

/// Whether `extension` (with or without leading `.`, ASCII case-insensitive) is an RFC 5322 email file (`eml`).
pub fn is_eml(extension: &str) -> bool {
    extension.trim_start_matches('.').eq_ignore_ascii_case(EXT_EML)
}

pub fn is_oasys(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case("oas") || ext.eq_ignore_ascii_case("oa2")
}

pub fn is_ichitaro(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case("jtd") || ext.eq_ignore_ascii_case("jtt") || ext.eq_ignore_ascii_case("jttc")
}

pub fn is_docx_convert_txt(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case(EXT_TXT) || ext.eq_ignore_ascii_case("text")
}

pub fn is_html(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
}

pub fn is_slide_deck_paper_extension(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    ext.eq_ignore_ascii_case("pptx") || ext.eq_ignore_ascii_case("ppt") || ext.eq_ignore_ascii_case("odp")
}

/// Whether `name` (file name or path) ends with an extension of `subset` (or `.md` etc.).
pub fn path_extension(path: &std::path::Path) -> Option<&str> {
    path.extension().and_then(|e| e.to_str())
}

pub fn name_extension(name: &str) -> Option<&str> {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => Some(ext),
        _ => None,
    }
}

pub fn path_has_ext(path: &std::path::Path, target: &str) -> bool {
    path_extension(path).is_some_and(|e| e.eq_ignore_ascii_case(target))
}

pub fn name_has_ext(name: &str, target: &str) -> bool {
    name_extension(name).is_some_and(|e| e.eq_ignore_ascii_case(target))
}

/// Whether a file with `extension` can be opened by the desktop/web reader (either in [`GROUPS`] or an auxiliary converted/structured format).
pub fn is_known_openable_or_aux(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    entry_of(ext).is_some()
        || ALSO_CONVERTED.iter().any(|e| e.eq_ignore_ascii_case(ext))
        || EXTRA_SAVE_AS_NEW_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
        || ext.eq_ignore_ascii_case(EXT_XML)
        || ext.eq_ignore_ascii_case(EXT_LAWTEXT)
        || ext.eq_ignore_ascii_case(EXT_JSON)
}

/// Whether `path` has a known openable or auxiliary converted/structured extension.
pub fn is_known_openable_or_aux_path(path: &std::path::Path) -> bool {
    path_extension(path).is_some_and(is_known_openable_or_aux)
}

/// Save routing decision for `save_format::choose`, table-driven inside `document_types.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveChoice {
    Package,
    DocumentPackage,
    PresentationPackage,
    Template,
    Slideshow,
    Odt,
    Ods,
    Odp,
    Markdown,
    MarpMarkdown,
    LawXml,
    Lawtext,
    Csv,
    Tsv,
    Xls,
    Vsdx,
    PdfOriginal,
}

/// Choose the save format for `(kind, ext_lower, name_lower, law, marp)`, or `None` if `ext_lower` is not written for `kind`.
pub fn choose_save(kind: DocKind, ext_lower: &str, name_lower: &str, law: bool, marp: bool) -> Option<SaveChoice> {
    match kind {
        DocKind::Pdf => Some(SaveChoice::PdfOriginal),
        DocKind::Diagram => (ext_lower == EXT_VSDX).then_some(SaveChoice::Vsdx),
        DocKind::Document => match ext_lower {
            "docx" | "docm" => Some(SaveChoice::DocumentPackage),
            "dotx" | "dotm" => Some(SaveChoice::Template),
            "odt" => Some(SaveChoice::Odt),
            "md" | "markdown" => Some(SaveChoice::Markdown),
            "xml" if law => Some(SaveChoice::LawXml),
            "lawtext" if law => Some(SaveChoice::Lawtext),
            "txt" if law && name_lower.ends_with(".law.txt") => Some(SaveChoice::Lawtext),
            _ => None,
        },
        DocKind::Workbook => match ext_lower {
            "xlsx" | "xlsm" => Some(SaveChoice::Package),
            "xltx" | "xltm" => Some(SaveChoice::Template),
            "xls" => Some(SaveChoice::Xls),
            "ods" => Some(SaveChoice::Ods),
            "csv" => Some(SaveChoice::Csv),
            "tsv" | "tab" | "txt" => Some(SaveChoice::Tsv),
            _ => None,
        },
        DocKind::Presentation => match ext_lower {
            "pptx" | "pptm" => Some(SaveChoice::PresentationPackage),
            "potx" | "potm" => Some(SaveChoice::Template),
            "ppsx" | "ppsm" => Some(SaveChoice::Slideshow),
            "odp" => Some(SaveChoice::Odp),
            "md" | "markdown" if marp => Some(SaveChoice::MarpMarkdown),
            _ => None,
        },
    }
}

/// Whether `extension` names any known file format (openable or auxiliary).
pub fn names_a_format(extension: &str) -> bool {
    let ext = extension.trim_start_matches('.');
    entry_of(ext).is_some() || AUXILIARY_FORMAT_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

// ---- Named subsets for pickers, MCP, SQL, compare, and audit (K0189 R10, T15, T18, T32) ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerSubset {
    /// Mail merge recipient data sources (workbooks + CSV/TSV).
    MailMergeSources,
    /// Mail merge spreadsheet sources (`xlsx`, `xlsm`, `xls`).
    MailMergeSpreadsheets,
    /// Mail merge CSV/TSV sources (`csv`, `tsv`).
    MailMergeDelimited,
    /// External workbook links (`xlsx`, `xlsm`, `xlsb`).
    ExternalLinkWorkbooks,
    /// OOXML workbooks (`xlsx`, `xlsm`, `xltx`, `xltm`).
    OoxmlWorkbooks,
    /// OOXML documents (`docx`, `docm`, `dotx`, `dotm`).
    OoxmlDocuments,
    /// Document templates & Word docs (`dotx`, `dotm`, `docx`, `docm`).
    DocumentTemplates,
    /// MCP DOCX-only read/convert subset (`docx`, `docm`, `dotx`).
    McpDocxSources,
    /// PowerPoint comparison (`pptx`).
    PresentationCompare,
    /// PowerPoint package subset for MCP slide import (`pptx`, `pptm`, `potx`, `potm`, `ppsx`).
    PresentationPackages,
    /// Markdown documents (`md`, `markdown`).
    Markdown,
    /// Delimited text files (`csv`, `tsv`, `txt`).
    DelimitedText,
    /// All SQL data sources (delimited + parquet + sqlite + arrow + jsonl + avro + access).
    SqlDataSources,
    /// Document/law text comparison (`xml`, `lawtext`, `txt`, `md`).
    CompareText,
    /// Document comparison readable extensions (`xml`, `md`, `txt`).
    CompareReadable,
    /// CBOM / PQC audit documents.
    AuditDocuments,
    /// Windows "Open with" text-table override list (`.csv`, `.tsv`).
    OpenWithTextTablesDotted,
    /// The files a host's page may hand over as bytes (`IbisOfficeHandle.openBytes`).
    HostBytes,
}

pub fn subset_extensions(subset: PickerSubset) -> &'static [&'static str] {
    match subset {
        PickerSubset::MailMergeSources => &["xlsx", "csv", "tsv", "xls", "xlsm"],
        PickerSubset::MailMergeSpreadsheets => &["xlsx", "xlsm", "xls"],
        PickerSubset::MailMergeDelimited => &["csv", "tsv"],
        PickerSubset::ExternalLinkWorkbooks => &["xlsx", "xlsm", "xlsb"],
        PickerSubset::OoxmlWorkbooks => &["xlsx", "xlsm", "xltx", "xltm"],
        PickerSubset::OoxmlDocuments => &["docx", "docm", "dotx", "dotm"],
        PickerSubset::DocumentTemplates => &["dotx", "dotm", "docx", "docm"],
        PickerSubset::McpDocxSources => &["docx", "docm", "dotx"],
        PickerSubset::PresentationCompare => &["pptx"],
        PickerSubset::PresentationPackages => &["pptx", "pptm", "potx", "potm", "ppsx"],
        PickerSubset::Markdown => &["md", "markdown"],
        PickerSubset::DelimitedText => &["csv", "tsv", "txt"],
        PickerSubset::SqlDataSources => &["csv", "tsv", "txt", "parquet", "sqlite", "sqlite3", "db", "arrow", "ipc", "feather", "jsonl", "ndjson", "avro", "mdb", "accdb"],
        PickerSubset::CompareText => &["xml", "lawtext", "txt", "md"],
        PickerSubset::CompareReadable => &[".xml", ".md", ".txt"],
        PickerSubset::AuditDocuments => &["pdf", "docx", "xlsx", "pptx", "docm", "xlsm", "pptm", "p7s", "p7m", "cms", "sig", "pem", "der", "cer", "crt", "txt"],
        PickerSubset::OpenWithTextTablesDotted => &[".csv", ".tsv"],
        PickerSubset::HostBytes => &["csv", "tsv", "tab", "xlsx", "xlsm", "docx", "docm", "pptx", "pptm", "pdf"],
    }
}

pub fn subset_extensions_vec(subset: PickerSubset) -> Vec<String> {
    subset_extensions(subset).iter().map(|e| (*e).to_string()).collect()
}

pub fn matches_subset(extension: &str, subset: PickerSubset) -> bool {
    let ext = extension.trim_start_matches('.');
    subset_extensions(subset).iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext))
}

/// Comma-separated `.ext` accept attribute for the browser `<input type="file">` for a subset.
pub fn web_accept_for_subset(subset: PickerSubset) -> String {
    subset_extensions(subset)
        .iter()
        .map(|e| format!(".{}", e.trim_start_matches('.')))
        .collect::<Vec<_>>()
        .join(",")
}

/// SQL data source extensions by `SqlSourceKind` tag (`ibis_doc_model::query::sql_def`).
pub fn sql_source_extensions(kind_key: &str) -> &'static [&'static str] {
    match kind_key {
        "csv" => &["csv", "tsv", "txt"],
        "parquet" => &["parquet"],
        "sqlite" => &["sqlite", "sqlite3", "db"],
        "arrow" => &["arrow", "ipc", "feather"],
        "json-lines" => &["jsonl", "ndjson"],
        "avro" => &["avro"],
        "access" => &["mdb", "accdb"],
        _ => &[],
    }
}

// ---- MCP openable extensions (K0189 T18, T22) ----

/// Every extension allowed by MCP `app_open_document` (derived from `groups`, T18/T22).
pub fn mcp_openable_extensions_in(groups: &[Group]) -> Vec<&'static str> {
    openable_extensions_in(groups)
}

/// Every extension allowed by MCP `app_open_document`.
pub fn mcp_openable_extensions() -> Vec<&'static str> {
    mcp_openable_extensions_in(GROUPS)
}

// ---- Web accept attribute (K0189 D3-A, T13, T22) ----

/// Comma-separated `accept` string for `<input type="file">` covering every extension and MIME in `groups`.
pub fn web_accept_in(groups: &[Group]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for group in groups {
        for entry in group.entries {
            let dot = format!(".{}", entry.extension);
            if !parts.contains(&dot) {
                parts.push(dot);
            }
        }
    }
    for mime in linux_mime_list_in(groups) {
        let m = mime.to_string();
        if !parts.contains(&m) {
            parts.push(m);
        }
    }
    parts.join(",")
}

/// Comma-separated `accept` string for the browser file picker (all openable extensions + MIME types).
pub fn web_accept() -> String {
    web_accept_in(GROUPS)
}

// ---- Linux (freedesktop), Android, Windows, macOS, iOS declarations (K0185, K0189 T20/T22) ----

/// An extension the shared MIME database has no type for (or has one with another name).
pub const LINUX_OWN_MIMES: &[(&str, &str, &[&str])] = &[
    ("application/x-ibisoffice-xlk", "ibisOffice spreadsheet", &["xlk"]),
    ("application/x-ibisoffice-tab", "Tab-separated text", &["tab"]),
    ("application/x-hwp", "Hangul document", &["hwp"]),
    ("application/x-hwpx", "Hangul document (HWPX)", &["hwpx"]),
    ("application/vnd.wordperfect", "WordPerfect document", &["wpd", "wp6"]),
    ("application/x-ichitaro-jtd", "Ichitaro document", &["jtd"]),
    ("application/x-ichitaro-jtt", "Ichitaro template", &["jtt"]),
    ("application/x-ichitaro-jttc", "Ichitaro document (compressed)", &["jttc"]),
    ("application/x-oasys", "OASYS document", &["oas"]),
    ("application/x-oasys-win", "OASYS/Win document", &["oa2"]),
    ("application/ofd", "OFD document", &["ofd"]),
    ("application/vnd.fujixerox.docuworks", "DocuWorks document", &["xdw"]),
    ("application/vnd.fujixerox.docuworks.binder", "DocuWorks binder", &["xbd"]),
    ("application/vnd.ms-visio.drawing", "Visio drawing", &["vsdx"]),
];

/// MIME types of an openable extension (looked up from [`GROUPS`], plus `xlt`/`txt`/`rtf` fallback for embedded PDF files).
pub fn linux_mimes(extension: &str) -> &'static [&'static str] {
    let ext = extension.trim_start_matches('.');
    if let Some(entry) = entry_of(ext) {
        return entry.mimes;
    }
    match ext.to_ascii_lowercase().as_str() {
        "xlt" => &["application/vnd.ms-excel"],
        "txt" => &["text/plain"],
        "rtf" => &["application/rtf", "text/rtf"],
        _ => &[],
    }
}

/// Primary MIME type of `extension` (or `"application/octet-stream"` when unknown), used for PDF embedded files etc.
pub fn mime_type_or_octet_stream(extension: &str) -> &'static str {
    let ext = extension.trim_start_matches('.');
    if let Some(m) = linux_mimes(ext).first().copied() {
        return m;
    }
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "xml" => "application/xml",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Every MIME type of `groups`, each once, in group order (T22).
pub fn linux_mime_list_in(groups: &[Group]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for group in groups {
        for entry in group.entries {
            for mime in entry.mimes {
                if !out.contains(mime) {
                    out.push(mime);
                }
            }
        }
    }
    out
}

/// Every MIME type of the openable extensions, each once, in the order of [`GROUPS`].
pub fn linux_mime_list() -> Vec<&'static str> {
    linux_mime_list_in(GROUPS)
}

/// The `MimeType=` line of `crates/ibis-office-app/linux/ibisoffice.desktop`.
pub fn linux_desktop_mime_line() -> String {
    format!("MimeType={};", linux_mime_list().join(";"))
}

/// The shared-mime-info file `jp.ne.ibis.ibisOffice.mime.xml`.
pub fn linux_mime_xml() -> String {
    let mut text = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n");
    for (mime, comment, extensions) in LINUX_OWN_MIMES {
        text.push_str(&format!("  <mime-type type=\"{mime}\">\n    <comment>{comment}</comment>\n"));
        for extension in *extensions {
            text.push_str(&format!("    <glob pattern=\"*.{extension}\"/>\n"));
        }
        text.push_str("  </mime-type>\n");
    }
    text.push_str("</mime-info>\n");
    text
}

/// Android manifest generated MIME data lines for `<intent-filter>` (K0189 T20).
pub const ANDROID_BEGIN: &str = "<!-- begin generated: ibis-document-types android (crates/ibis-doc-model/src/document_types.rs; do not edit by hand) -->";
pub const ANDROID_END: &str = "<!-- end generated -->";
/// Android manifest generated MIME data lines for `ACTION_SEND` share receiver (GitHub #435 D5 / R03).
pub const ANDROID_SEND_BEGIN: &str = "<!-- begin generated: ibis-document-types android-send (crates/ibis-doc-model/src/document_types.rs; do not edit by hand) -->";
pub const ANDROID_SEND_END: &str = "<!-- end generated android-send -->";

pub fn android_manifest_mimes_in(groups: &[Group]) -> String {
    let mut out = String::new();
    for mime in linux_mime_list_in(groups) {
        out.push_str(&format!("                <data android:mimeType=\"{mime}\" />\n"));
    }
    out.push_str("                <data android:mimeType=\"application/octet-stream\" />\n");
    out
}

pub fn android_manifest_mimes() -> String {
    android_manifest_mimes_in(GROUPS)
}

/// Android `ACTION_SEND` `<intent-filter>` MIME data lines: every openable document MIME type from
/// the single table (excluding generic `application/octet-stream` so Share sheets stay scoped to
/// supported documents; GitHub #435 D5 / R03).
pub fn android_send_manifest_mimes_in(groups: &[Group]) -> String {
    let mut out = String::new();
    for mime in linux_mime_list_in(groups) {
        out.push_str(&format!("                <data android:mimeType=\"{mime}\" />\n"));
    }
    out
}

pub fn android_send_manifest_mimes() -> String {
    android_send_manifest_mimes_in(GROUPS)
}

/// A kind of file as Windows lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowsKind {
    pub progid: &'static str,
    pub icon: u32,
    pub name: &'static str,
}

pub const WINDOWS_KINDS: [WindowsKind; 4] = [
    WindowsKind { progid: "ibisOffice.Document", icon: 2, name: "ibisOffice document" },
    WindowsKind { progid: "ibisOffice.Spreadsheet", icon: 3, name: "ibisOffice spreadsheet" },
    WindowsKind { progid: "ibisOffice.Presentation", icon: 4, name: "ibisOffice presentation" },
    WindowsKind { progid: "ibisOffice.Viewer", icon: 2, name: "ibisOffice viewer document" },
];

fn windows_kind_of_group(group: &Group) -> &'static WindowsKind {
    let progid = match (group.role, group.icon) {
        (Role::Viewer, _) => "ibisOffice.Viewer",
        (_, Some("SheetIcon")) => "ibisOffice.Spreadsheet",
        (_, Some("SlideIcon")) => "ibisOffice.Presentation",
        _ => "ibisOffice.Document",
    };
    WINDOWS_KINDS.iter().find(|k| k.progid == progid).unwrap_or(&WINDOWS_KINDS[0])
}

pub fn group_of_in<'a>(groups: &'a [Group], extension: &str) -> Option<&'a Group> {
    let ext = extension.trim_start_matches('.');
    groups.iter().find(|g| g.entries.iter().any(|entry| entry.extension.eq_ignore_ascii_case(ext)))
}

/// The group of `extension` (any case).
pub fn group_of(extension: &str) -> Option<&'static Group> {
    group_of_in(GROUPS, extension)
}

/// The Windows kind of `extension` (any case, with or without the dot).
pub fn windows_kind(extension: &str) -> Option<&'static WindowsKind> {
    let extension = extension.trim_start_matches('.');
    group_of(extension).map(windows_kind_of_group).or_else(|| ALSO_CONVERTED.iter().any(|e| e.eq_ignore_ascii_case(extension)).then_some(&WINDOWS_KINDS[0]))
}

/// The program IDs of Explorer's "Open with" list from `groups` (T22).
pub fn windows_kinds_in(groups: &[Group]) -> Vec<(&'static str, Vec<String>)> {
    let mut kinds: Vec<(&'static str, Vec<String>)> = WINDOWS_KINDS.iter().map(|k| (k.progid, Vec::new())).collect();
    for group in groups {
        let progid = windows_kind_of_group(group).progid;
        let list = &mut kinds.iter_mut().find(|(p, _)| *p == progid).unwrap().1;
        list.extend(group.entries.iter().map(|entry| format!(".{}", entry.extension)));
    }
    kinds
}

/// The program IDs of Explorer's "Open with" list, with the extensions of each (with the dot).
pub fn windows_kinds() -> Vec<(&'static str, Vec<String>)> {
    windows_kinds_in(GROUPS)
}

/// Whether the app draws the first page of a file of `extension` (K0185).
pub fn draws_first_page(extension: &str) -> bool {
    let extension = extension.trim_start_matches('.');
    kind_from_extension(extension).is_some_and(DocKind::draws_first_page) || ALSO_CONVERTED.iter().any(|e| e.eq_ignore_ascii_case(extension))
}

/// The extensions (no dot) whose first page the app draws.
pub fn drawn_extensions() -> Vec<&'static str> {
    OPENABLE_EXTENSIONS.iter().chain(ALSO_CONVERTED).copied().filter(|e| draws_first_page(e)).collect()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn plist_strings(indent: &str, values: &[String]) -> String {
    let mut out = String::from("<array>\n");
    for v in values {
        out.push_str(&format!("{indent}\t<string>{}</string>\n", xml_escape(v)));
    }
    out.push_str(&format!("{indent}</array>"));
    out
}

fn utis_of(group: &Group) -> Vec<String> {
    let mut utis: Vec<String> = Vec::new();
    for uti in group.entries.iter().filter_map(|entry| entry.uti) {
        if !utis.iter().any(|u| u == uti) {
            utis.push(uti.to_string());
        }
    }
    utis
}

/// The uniform type identifier used for `LSItemContentTypes` on macOS (K0185):
/// `.markdown` returns `None` so LaunchServices matches by `CFBundleTypeExtensions`
/// instead of a single UTI that may not match third-party UTI bindings.
fn macos_uti(entry: &Entry) -> Option<&'static str> {
    if entry.extension == "markdown" {
        return None;
    }
    entry.uti
}

fn emit_doc_type_dict(out: &mut String, name: &str, icon: Option<&str>, role: Role, utis: &[String], extensions: &[String]) {
    out.push_str("\t\t<dict>\n");
    out.push_str(&format!("\t\t\t<key>CFBundleTypeName</key><string>{}</string>\n", xml_escape(name)));
    if let Some(icon) = icon {
        out.push_str(&format!("\t\t\t<key>CFBundleTypeIconFile</key><string>{icon}</string>\n"));
    }
    let role = match role {
        Role::Editor => "Editor",
        Role::Viewer => "Viewer",
    };
    out.push_str(&format!("\t\t\t<key>CFBundleTypeRole</key><string>{role}</string>\n\t\t\t<key>LSHandlerRank</key><string>Alternate</string>\n"));
    if !utis.is_empty() {
        out.push_str(&format!("\t\t\t<key>LSItemContentTypes</key>\n\t\t\t{}\n", plist_strings("\t\t\t", utis)));
    }
    if !extensions.is_empty() {
        out.push_str(&format!("\t\t\t<key>CFBundleTypeExtensions</key>\n\t\t\t{}\n", plist_strings("\t\t\t", extensions)));
    }
    out.push_str("\t\t</dict>\n");
}

fn document_types_plist(groups: &[Group], by_extension: bool) -> String {
    let mut out = String::from("\t<key>CFBundleDocumentTypes</key>\n\t<array>\n");
    for group in groups {
        if !by_extension {
            let mut utis = utis_of(group);
            for entry in group.entries {
                if entry.uti.is_none() {
                    utis.push(own_uti(entry.extension));
                }
            }
            emit_doc_type_dict(&mut out, group.name, group.icon, group.role, &utis, &[]);
            continue;
        }
        let mut typed_utis: Vec<String> = Vec::new();
        let mut typed_exts: Vec<String> = Vec::new();
        let mut untyped_exts: Vec<String> = Vec::new();
        for entry in group.entries {
            if let Some(uti) = macos_uti(entry) {
                if !typed_utis.iter().any(|u| u == uti) {
                    typed_utis.push(uti.to_string());
                }
                typed_exts.push(entry.extension.to_string());
            } else {
                untyped_exts.push(entry.extension.to_string());
            }
        }
        if !typed_exts.is_empty() {
            emit_doc_type_dict(&mut out, group.name, group.icon, group.role, &typed_utis, &typed_exts);
        }
        if !untyped_exts.is_empty() {
            let name = if typed_exts.is_empty() {
                group.name.to_string()
            } else {
                format!("{} (by extension)", group.name)
            };
            emit_doc_type_dict(&mut out, &name, group.icon, group.role, &[], &untyped_exts);
        }
    }
    out.push_str("\t</array>\n");
    out
}

fn type_declaration(uti: &str, description: &str, conforms_to: &[&str], extension: &str, mime: &[&str]) -> String {
    type_declaration_exts(uti, description, conforms_to, &[extension], mime)
}

fn type_declaration_exts(uti: &str, description: &str, conforms_to: &[&str], extensions: &[&str], mime: &[&str]) -> String {
    let mut out = String::from("\t\t<dict>\n");
    out.push_str(&format!("\t\t\t<key>UTTypeIdentifier</key><string>{uti}</string>\n\t\t\t<key>UTTypeDescription</key><string>{}</string>\n", xml_escape(description)));
    let conforms: String = conforms_to.iter().map(|c| format!("<string>{c}</string>")).collect();
    out.push_str(&format!("\t\t\t<key>UTTypeConformsTo</key><array>{conforms}</array>\n"));
    out.push_str("\t\t\t<key>UTTypeTagSpecification</key>\n\t\t\t<dict>\n");
    let exts: String = extensions.iter().map(|e| format!("<string>{e}</string>")).collect();
    out.push_str(&format!("\t\t\t\t<key>public.filename-extension</key><array>{exts}</array>\n"));
    if !mime.is_empty() {
        out.push_str(&format!("\t\t\t\t<key>public.mime-type</key>\n\t\t\t\t<array>{}</array>\n", mime.iter().map(|m| format!("<string>{m}</string>")).collect::<String>()));
    }
    out.push_str("\t\t\t</dict>\n\t\t</dict>\n");
    out
}

fn exported_declarations() -> String {
    let mut out = String::from("\t<key>UTExportedTypeDeclarations</key>\n\t<array>\n");
    for t in OWN_TYPES {
        out.push_str(&type_declaration(&own_uti(t.extension), t.description, t.conforms_to, t.extension, t.mime));
    }
    out.push_str("\t</array>\n");
    out
}

fn imported_declarations(groups: &[Group]) -> String {
    let mut out = String::from("\t<key>UTImportedTypeDeclarations</key>\n\t<array>\n");
    for t in OWN_TYPES {
        out.push_str(&type_declaration(&own_uti(t.extension), t.description, t.conforms_to, t.extension, t.mime));
    }
    for t in IMPORTED_EXTERNAL_TYPES {
        out.push_str(&type_declaration_exts(t.uti, t.description, t.conforms_to, t.extensions, t.mime));
    }
    for group in groups {
        for entry in group.entries {
            if entry.uti.is_none() {
                out.push_str(&type_declaration(&own_uti(entry.extension), &format!("{} (.{})", group.name, entry.extension), &["public.data", "public.content"], entry.extension, &[]));
            }
        }
    }
    out.push_str("\t</array>\n");
    out
}

/// The macOS app's `CFBundleDocumentTypes` and `UTExportedTypeDeclarations`.
pub fn macos_fragment() -> String {
    format!("{}{}", document_types_plist(GROUPS, true), exported_declarations())
}

/// The iOS app's `CFBundleDocumentTypes` and `UTImportedTypeDeclarations`.
pub fn ios_fragment() -> String {
    format!("{}{}", document_types_plist(GROUPS, false), imported_declarations(GROUPS))
}

/// The marks between which `apps/ios/Info.plist` holds [`ios_fragment`].
pub const IOS_BEGIN: &str = "<!-- begin generated: ibis-document-types ios (crates/ibis-formats/src/document_types.rs; do not edit by hand) -->";
pub const IOS_END: &str = "<!-- end generated -->";
