// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! New, empty files (ファイル > 新規作成): the smallest packages Office opens,
//! written here (not copied from Office's templates), for the editor to
//! open as it opens a file, so a new file saves as an opened one does.

use crate::{Error, Kind};

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Single-source-of-truth default typography, language tags, margins, row height, and direction for
/// newly created files (DOCX, XLSX, PPTX, Markdown, TXT) across all 19 UI languages (+ future `pl`
/// and safe non-CJK fallback for unknown tags; GitHub issue #434).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocaleDefaults {
    /// Canonical BCP-47 language tag (e.g. `"en-US"`, `"vi-VN"`, `"ja-JP"`, `"ar-SA"`, `"zh-CN"`).
    pub bcp47: &'static str,
    /// Whether paragraphs, worksheets, and slide text styles run right-to-left (`ar`, `he`).
    pub right_to_left: bool,
    /// Whether this locale uses the legacy Japanese Office defaults (`ja`).
    pub is_japanese: bool,
    /// Whether this locale is an East Asian locale (`ja`, `zh-Hans`, `zh-Hant`, `ko`).
    pub is_cjk: bool,
    // --- DOCX ---
    pub docx_latin: &'static str,
    pub docx_east_asia: &'static str,
    pub docx_cs: &'static str,
    /// Half-points (`w:sz/@w:val`): 21 = 10.5 pt, 22 = 11 pt, 24 = 12 pt, 20 = 10 pt.
    pub docx_size_half_pt: u16,
    /// Complex-script half-points (`w:szCs/@w:val`).
    pub docx_size_cs_half_pt: u16,
    /// `w:lang/@w:val` (Latin / primary).
    pub docx_lang_val: &'static str,
    /// `w:lang/@w:eastAsia`.
    pub docx_lang_east_asia: &'static str,
    /// `w:lang/@w:bidi`.
    pub docx_lang_bidi: &'static str,
    /// Whether Normal paragraph style has `<w:jc w:val="both"/>` (`ja` only).
    pub docx_justified: bool,
    /// Whether `<w:docGrid w:type="lines" w:linePitch="360"/>` is emitted (`ja` only).
    pub docx_has_doc_grid: bool,
    /// Page margins in twips `(top, right, bottom, left)`.
    pub docx_margins_twips: (u32, u32, u32, u32),
    /// Header / footer distances in twips `(header, footer)`.
    pub docx_hf_twips: (u32, u32),
    // --- XLSX ---
    pub xlsx_font: &'static str,
    pub xlsx_size_pt: u16,
    /// Default row height in pt (`"20"` for `ja`, `"15"` otherwise).
    pub xlsx_row_height: &'static str,
    /// Excel font charset (`128` Japanese, `134` GB2312, `136` Big5, `129` Hangul, `0` ANSI).
    pub xlsx_charset: u16,
    /// Built-in Normal cellStyle name (`"標準"` for `ja`, `"Normal"` otherwise).
    pub xlsx_normal_style_name: &'static str,
    // --- PPTX ---
    pub pptx_major_latin: &'static str,
    pub pptx_minor_latin: &'static str,
    pub pptx_major_ea: &'static str,
    pub pptx_minor_ea: &'static str,
    /// Script tag for `<a:font script="...">` in theme1.xml (`"Jpan"`, `"Hans"`, `"Hant"`, `"Hang"`).
    pub pptx_ea_script: &'static str,
    /// Primary `lang` attribute on PPTX runs/defaults.
    pub pptx_lang: &'static str,
    /// `altLang` attribute on PPTX runs/defaults.
    pub pptx_alt_lang: &'static str,
}

impl LocaleDefaults {
    const fn non_cjk(bcp47: &'static str, right_to_left: bool) -> Self {
        Self {
            bcp47,
            right_to_left,
            is_japanese: false,
            is_cjk: false,
            docx_latin: "Calibri",
            docx_east_asia: "Yu Mincho",
            docx_cs: "Calibri",
            docx_size_half_pt: 22,
            docx_size_cs_half_pt: 22,
            docx_lang_val: bcp47,
            docx_lang_east_asia: "ja-JP",
            docx_lang_bidi: if right_to_left { bcp47 } else { "ar-SA" },
            docx_justified: false,
            docx_has_doc_grid: false,
            docx_margins_twips: (1440, 1440, 1440, 1440),
            docx_hf_twips: (720, 720),
            xlsx_font: "Calibri",
            xlsx_size_pt: 11,
            xlsx_row_height: "15",
            xlsx_charset: 0,
            xlsx_normal_style_name: "Normal",
            pptx_major_latin: "Calibri Light",
            pptx_minor_latin: "Calibri",
            pptx_major_ea: "游ゴシック Light", // i18n-ok（OOXML テーマ規定の日本語書体名）
            pptx_minor_ea: "游ゴシック", // i18n-ok（OOXML テーマ規定の日本語書体名）
            pptx_ea_script: "Jpan",
            pptx_lang: bcp47,
            pptx_alt_lang: "en-US",
        }
    }

    const JAPANESE: Self = Self {
        bcp47: "ja-JP",
        right_to_left: false,
        is_japanese: true,
        is_cjk: true,
        docx_latin: "游明朝", // i18n-ok（日本語 Word 既定の書体名）
        docx_east_asia: "游明朝", // i18n-ok（日本語 Word 既定の書体名）
        docx_cs: "Times New Roman",
        docx_size_half_pt: 21,
        docx_size_cs_half_pt: 22,
        docx_lang_val: "en-US",
        docx_lang_east_asia: "ja-JP",
        docx_lang_bidi: "ar-SA",
        docx_justified: true,
        docx_has_doc_grid: true,
        docx_margins_twips: (1985, 1701, 1701, 1701),
        docx_hf_twips: (851, 992),
        xlsx_font: "游ゴシック", // i18n-ok（日本語 Excel 既定の書体名）
        // K0418: what Excel for Windows makes of a new book (`scripts/corpus/k0418_excel_new_book_win.ps1`: 16.0, ja-JP).
        xlsx_size_pt: 11,
        xlsx_row_height: "18.75",
        xlsx_charset: 128,
        xlsx_normal_style_name: "標準", // i18n-ok（日本語 Excel 既定のセルスタイル名）
        pptx_major_latin: "Aptos Display",
        pptx_minor_latin: "Aptos",
        pptx_major_ea: "游ゴシック Light", // i18n-ok（日本語 PowerPoint 既定の書体名）
        pptx_minor_ea: "游ゴシック", // i18n-ok（日本語 PowerPoint 既定の書体名）
        pptx_ea_script: "Jpan",
        pptx_lang: "ja-JP",
        pptx_alt_lang: "en-US",
    };

    const ZH_HANS: Self = Self {
        bcp47: "zh-CN",
        right_to_left: false,
        is_japanese: false,
        is_cjk: true,
        docx_latin: "Calibri",
        docx_east_asia: "DengXian",
        docx_cs: "Calibri",
        docx_size_half_pt: 21,
        docx_size_cs_half_pt: 22,
        docx_lang_val: "en-US",
        docx_lang_east_asia: "zh-CN",
        docx_lang_bidi: "ar-SA",
        docx_justified: false,
        docx_has_doc_grid: false,
        docx_margins_twips: (1440, 1440, 1440, 1440),
        docx_hf_twips: (720, 720),
        xlsx_font: "DengXian",
        xlsx_size_pt: 11,
        xlsx_row_height: "15",
        xlsx_charset: 134,
        xlsx_normal_style_name: "Normal",
        pptx_major_latin: "Calibri Light",
        pptx_minor_latin: "Calibri",
        pptx_major_ea: "DengXian",
        pptx_minor_ea: "DengXian",
        pptx_ea_script: "Hans",
        pptx_lang: "zh-CN",
        pptx_alt_lang: "en-US",
    };

    const ZH_HANT: Self = Self {
        bcp47: "zh-TW",
        right_to_left: false,
        is_japanese: false,
        is_cjk: true,
        docx_latin: "Calibri",
        docx_east_asia: "Microsoft JhengHei",
        docx_cs: "Calibri",
        docx_size_half_pt: 24,
        docx_size_cs_half_pt: 24,
        docx_lang_val: "en-US",
        docx_lang_east_asia: "zh-TW",
        docx_lang_bidi: "ar-SA",
        docx_justified: false,
        docx_has_doc_grid: false,
        docx_margins_twips: (1440, 1440, 1440, 1440),
        docx_hf_twips: (720, 720),
        xlsx_font: "Microsoft JhengHei",
        xlsx_size_pt: 11,
        xlsx_row_height: "15",
        xlsx_charset: 136,
        xlsx_normal_style_name: "Normal",
        pptx_major_latin: "Calibri Light",
        pptx_minor_latin: "Calibri",
        pptx_major_ea: "Microsoft JhengHei",
        pptx_minor_ea: "Microsoft JhengHei",
        pptx_ea_script: "Hant",
        pptx_lang: "zh-TW",
        pptx_alt_lang: "en-US",
    };

    const KO: Self = Self {
        bcp47: "ko-KR",
        right_to_left: false,
        is_japanese: false,
        is_cjk: true,
        docx_latin: "Calibri",
        docx_east_asia: "Malgun Gothic",
        docx_cs: "Calibri",
        docx_size_half_pt: 20,
        docx_size_cs_half_pt: 20,
        docx_lang_val: "en-US",
        docx_lang_east_asia: "ko-KR",
        docx_lang_bidi: "ar-SA",
        docx_justified: false,
        docx_has_doc_grid: false,
        docx_margins_twips: (1440, 1440, 1440, 1440),
        docx_hf_twips: (720, 720),
        xlsx_font: "Malgun Gothic",
        xlsx_size_pt: 11,
        xlsx_row_height: "15",
        xlsx_charset: 129,
        xlsx_normal_style_name: "Normal",
        pptx_major_latin: "Calibri Light",
        pptx_minor_latin: "Calibri",
        pptx_major_ea: "Malgun Gothic",
        pptx_minor_ea: "Malgun Gothic",
        pptx_ea_script: "Hang",
        pptx_lang: "ko-KR",
        pptx_alt_lang: "en-US",
    };

    /// Resolve a UI language code or BCP-47/POSIX locale tag (e.g. `"vi"`, `"en-US"`, `"zh_Hant"`,
    /// `"pl"`, unknown `""`) into its [`LocaleDefaults`]. Never panics; unknown non-CJK codes safely
    /// fall back to non-CJK LTR (`en-US`, `Calibri`).
    pub fn for_locale(code: &str) -> Self {
        let trimmed = code.trim();
        let base = trimmed.split(['.', '@']).next().unwrap_or(trimmed);
        let mut parts = base.split(['-', '_']);
        let lang = parts.next().unwrap_or("").to_ascii_lowercase();
        let rest: Vec<String> = parts.map(|p| p.to_ascii_lowercase()).collect();
        match lang.as_str() {
            "ja" => Self::JAPANESE,
            "zh" => {
                let traditional = rest.iter().any(|p| matches!(p.as_str(), "hant" | "tw" | "hk" | "mo"));
                if traditional { Self::ZH_HANT } else { Self::ZH_HANS }
            }
            "ko" => Self::KO,
            "ar" => Self::non_cjk("ar-SA", true),
            "he" | "iw" => Self::non_cjk("he-IL", true),
            "vi" => Self::non_cjk("vi-VN", false),
            "id" | "in" => Self::non_cjk("id-ID", false),
            "de" => Self::non_cjk("de-DE", false),
            "es" => Self::non_cjk("es-ES", false),
            "fr" => Self::non_cjk("fr-FR", false),
            "it" => Self::non_cjk("it-IT", false),
            "nl" => Self::non_cjk("nl-NL", false),
            "pt" => Self::non_cjk("pt-BR", false),
            "ru" => Self::non_cjk("ru-RU", false),
            "tr" => Self::non_cjk("tr-TR", false),
            "hi" => Self::non_cjk("hi-IN", false),
            "th" => Self::non_cjk("th-TH", false),
            "pl" => Self::non_cjk("pl-PL", false),
            _ => Self::non_cjk("en-US", false),
        }
    }
}

/// An empty file of `kind` (Japanese defaults, preserved for backward compatibility).
pub fn blank_file(kind: Kind) -> Result<Vec<u8>, Error> {
    blank_file_for_locale(kind, "ja")
}

/// An empty file of `kind` for a user whose UI runs right to left (Hebrew, Arabic; K0129 Q2).
/// Retained for backward compatibility; prefer [`blank_file_for_locale`] when the UI language code is known.
pub fn blank_file_for(kind: Kind, right_to_left: bool) -> Result<Vec<u8>, Error> {
    blank_file_for_locale(kind, if right_to_left { "ar" } else { "ja" })
}

/// Target operating system for Markdown default sans-serif / gothic font selection (K0273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
    Ios,
    Android,
    Wasm,
}

impl TargetOs {
    /// All 6 supported target operating systems (for exhaustive matrix testing).
    pub const ALL: [Self; 6] = [Self::Windows, Self::MacOs, Self::Linux, Self::Ios, Self::Android, Self::Wasm];

    /// The operating system this binary was built for.
    pub const fn current() -> Self {
        #[cfg(target_family = "wasm")]
        {
            Self::Wasm
        }
        #[cfg(all(not(target_family = "wasm"), target_os = "windows"))]
        {
            Self::Windows
        }
        #[cfg(all(not(target_family = "wasm"), target_os = "macos"))]
        {
            Self::MacOs
        }
        #[cfg(all(not(target_family = "wasm"), target_os = "ios"))]
        {
            Self::Ios
        }
        #[cfg(all(not(target_family = "wasm"), target_os = "android"))]
        {
            Self::Android
        }
        #[cfg(all(
            not(target_family = "wasm"),
            not(target_os = "windows"),
            not(target_os = "macos"),
            not(target_os = "ios"),
            not(target_os = "android")
        ))]
        {
            Self::Linux
        }
    }
}

/// Default sans-serif / gothic typeface slots (`w:ascii`/`w:hAnsi`, `w:eastAsia`, `w:cs`) for a
/// Markdown document's `docDefaults` (K0273).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkdownFonts {
    pub latin: &'static str,
    pub east_asia: &'static str,
    pub cs: &'static str,
}

/// Resolve the OS-standard sans-serif / gothic fonts for a Markdown document in `locale` on `os` (K0273).
/// Pure function so every CI host can verify all 6 OSes × 20 languages without `#[cfg]` blind spots.
pub fn markdown_default_fonts(locale: &str, os: TargetOs) -> MarkdownFonts {
    let trimmed = locale.trim();
    let base = trimmed.split(['.', '@']).next().unwrap_or(trimmed);
    let mut parts = base.split(['-', '_']);
    let lang = parts.next().unwrap_or("").to_ascii_lowercase();
    let traditional_zh = lang == "zh" && parts.any(|p| matches!(p.to_ascii_lowercase().as_str(), "hant" | "tw" | "hk" | "mo"));

    let (latin, default_ea, default_cs) = match os {
        TargetOs::Windows => ("Segoe UI", "游ゴシック", "Segoe UI"), // i18n-ok（Windows 標準ゴシック書体名）
        TargetOs::MacOs | TargetOs::Ios => ("Helvetica Neue", "Hiragino Sans", "Helvetica Neue"),
        TargetOs::Linux => ("Noto Sans", "Noto Sans CJK JP", "Noto Sans"),
        TargetOs::Android => ("Roboto", "Noto Sans CJK JP", "Roboto"),
        TargetOs::Wasm => ("IBM Plex Sans", "Noto Sans JP", "IBM Plex Sans"),
    };

    let east_asia = match (lang.as_str(), traditional_zh, os) {
        ("zh", false, TargetOs::Windows) => "Microsoft YaHei",
        ("zh", true, TargetOs::Windows) => "Microsoft JhengHei",
        ("ko", _, TargetOs::Windows) => "Malgun Gothic",
        ("zh", false, TargetOs::MacOs | TargetOs::Ios) => "PingFang SC",
        ("zh", true, TargetOs::MacOs | TargetOs::Ios) => "PingFang TC",
        ("ko", _, TargetOs::MacOs | TargetOs::Ios) => "Apple SD Gothic Neo",
        ("zh", false, TargetOs::Linux | TargetOs::Android) => "Noto Sans CJK SC",
        ("zh", true, TargetOs::Linux | TargetOs::Android) => "Noto Sans CJK TC",
        ("ko", _, TargetOs::Linux | TargetOs::Android) => "Noto Sans CJK KR",
        ("zh", false, TargetOs::Wasm) => "Noto Sans SC",
        ("zh", true, TargetOs::Wasm) => "Noto Sans TC",
        ("ko", _, TargetOs::Wasm) => "Noto Sans KR",
        _ => default_ea,
    };

    let cs = match (lang.as_str(), os) {
        ("hi", TargetOs::Windows) => "Nirmala UI",
        ("th", TargetOs::Windows) => "Leelawadee UI",
        ("ar", TargetOs::MacOs | TargetOs::Ios) => "Geeza Pro",
        ("he" | "iw", TargetOs::MacOs | TargetOs::Ios) => "Arial Hebrew",
        ("hi", TargetOs::MacOs | TargetOs::Ios) => "Kohinoor Devanagari",
        ("th", TargetOs::MacOs | TargetOs::Ios) => "Thonburi",
        ("ar", TargetOs::Linux | TargetOs::Android | TargetOs::Wasm) => "Noto Sans Arabic",
        ("he" | "iw", TargetOs::Linux | TargetOs::Android | TargetOs::Wasm) => "Noto Sans Hebrew",
        ("hi", TargetOs::Linux | TargetOs::Android | TargetOs::Wasm) => "Noto Sans Devanagari",
        ("th", TargetOs::Linux | TargetOs::Android | TargetOs::Wasm) => "Noto Sans Thai",
        _ => default_cs,
    };

    MarkdownFonts { latin, east_asia, cs }
}

/// An empty file of `kind` tailored to the UI `locale` (20 languages + safe non-CJK
/// fallback; GitHub issues #434, #437).
pub fn blank_file_for_locale(kind: Kind, locale: &str) -> Result<Vec<u8>, Error> {
    let d = LocaleDefaults::for_locale(locale);
    match kind {
        Kind::Document => zip(&blank_docx_parts_for(&d, d.docx_justified, None, None)),
        Kind::Workbook => crate::csv::blank_workbook_for_locale(locale),
        Kind::Presentation => crate::new_file::new_presentation_for_locale(locale),
        Kind::Pdf => Ok(b"%PDF-1.4\n%%EOF\n".to_vec()),
        // A drawing has no package of its own to start from here (the `.vsdx` is written from the diagram): a blank document stands for the file's source, as a PDF's does.
        Kind::Diagram => zip(&blank_docx_parts_for(&LocaleDefaults::JAPANESE, true, None, None)),
    }
}

/// Default Markdown Normal-style line spacing in 240ths of a single line (`w:lineRule="auto"`):
/// `300` = 1.25x (+25% over the single-line baseline `240`).
const MARKDOWN_LINE_SPACING_240: u32 = 300;
/// Default Markdown Normal-style paragraph spacing before/after in twips (K0272 D1):
/// `100` twips = `5.0 pt` (roughly half the inter-line gap at 1.25x line spacing), symmetric
/// so adjacent paragraphs collapse to `5.0 pt` while tables and images get `5.0 pt` both above and below.
pub const MARKDOWN_PARA_SPACING_TWIPS: u32 = 100;

/// The empty document a Markdown text is built on (K0188, Japanese defaults): left-aligned Normal
/// style with 1.25x (`w:line="300"`) line spacing, symmetric `5.0 pt` paragraph spacing (K0272) and
/// the current OS's standard sans-serif / gothic fonts (K0273).
pub fn blank_markdown_file() -> Result<Vec<u8>, Error> {
    blank_markdown_file_for_locale("ja")
}

/// The empty document a Markdown text is built on for UI `locale` on the current OS (#434, K0270,
/// K0272, K0273): left-aligned Normal style with 1.25x (`w:line="300"`) line spacing, symmetric
/// `5.0 pt` (`w:before="100" w:after="100"`) paragraph spacing, OS-standard sans-serif / gothic
/// default fonts, and the locale's size, language tags, margins, and direction.
pub fn blank_markdown_file_for_locale(locale: &str) -> Result<Vec<u8>, Error> {
    blank_markdown_file_for_locale_and_os(locale, TargetOs::current())
}

/// The empty document a Markdown text is built on for UI `locale` and explicit target `os` (K0273).
pub fn blank_markdown_file_for_locale_and_os(locale: &str, os: TargetOs) -> Result<Vec<u8>, Error> {
    let d = LocaleDefaults::for_locale(locale);
    let fonts = markdown_default_fonts(locale, os);
    let spacing = (MARKDOWN_PARA_SPACING_TWIPS, MARKDOWN_PARA_SPACING_TWIPS, MARKDOWN_LINE_SPACING_240);
    let mut parts = blank_docx_parts_for(&d, false, Some(spacing), Some(fonts));
    // The character set of the locale's East Asian letters, the same as a new workbook's font (`xlsx_charset`); the other languages' East Asian
    // typeface is a Japanese one (`markdown_default_fonts`), Shift-JIS `128`. `w:charset` is the number in hexadecimal (ECMA-376 Part 1 17.8.3.2).
    let charset = if d.xlsx_charset == 0 { 128 } else { d.xlsx_charset };
    with_font_table(&mut parts, fonts.latin, fonts.east_asia, &format!("{charset:02X}"));
    zip(&parts)
}

/// Adds `word/fontTable.xml` naming `east_asia` with its `charset` and `latin` as a sans-serif (`w:family="swiss"`, variable pitch, ANSI), with its relationship
/// and content type (K0273 R11). The Latin entry is for a PC that lacks `latin` (Helvetica Neue, Noto Sans, Roboto on Windows): Word draws a typeface it lacks by
/// its entry, so a swiss one is drawn in a sans-serif (Calibri, Arial), not in Cambria, and ibisOffice draws it so too (no cross-system stand-in, K0273's metrics).
/// Word takes a typeface for East Asian letters only when the font table gives it an East Asian character set: without it, Word draws
/// Simplified Chinese in SimSun and ＭＳ 明朝 (measured with Word 365 on Windows, 2026-12-16, `tasks/doc/test-design/K0273-md-default-sans-font.md` 6.2).
fn with_font_table(parts: &mut Vec<(&'static str, String)>, latin: &str, east_asia: &str, charset: &str) {
    for (part, xml) in parts.iter_mut() {
        match *part {
            "[Content_Types].xml" => {
                *xml = xml.replace(
                    "</Types>",
                    r#"<Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>"#,
                )
            }
            "word/_rels/document.xml.rels" => {
                *xml = xml.replace("</Relationships>", &format!(r#"<Relationship Id="rId4" Type="{REL}/fontTable" Target="fontTable.xml"/></Relationships>"#))
            }
            _ => {}
        }
    }
    // The names of the tables are plain words (no `&`, `<` or `"` to escape).
    debug_assert!(![latin, east_asia].iter().any(|n| n.contains(['&', '<', '"'])));
    let latin_entry = if latin.eq_ignore_ascii_case(east_asia) {
        String::new()
    } else {
        format!(r#"<w:font w:name="{latin}"><w:charset w:val="00"/><w:family w:val="swiss"/><w:pitch w:val="variable"/></w:font>"#)
    };
    parts.push((
        "word/fontTable.xml",
        format!(r#"{XML}<w:fonts xmlns:w="{W}">{latin_entry}<w:font w:name="{east_asia}"><w:charset w:val="{charset}"/><w:family w:val="swiss"/><w:pitch w:val="variable"/></w:font></w:fonts>"#),
    ));
}

/// Build the `word/document.xml` part for a blank Word document with `d`'s page margins and docGrid.
fn blank_docx_document_xml(d: &LocaleDefaults) -> String {
    let (top, right, bottom, left) = d.docx_margins_twips;
    let (header, footer) = d.docx_hf_twips;
    let doc_grid = if d.docx_has_doc_grid {
        r#"<w:docGrid w:type="lines" w:linePitch="360"/>"#
    } else {
        ""
    };
    format!(
        r#"{XML}<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body><w:p/><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="{top}" w:right="{right}" w:bottom="{bottom}" w:left="{left}" w:header="{header}" w:footer="{footer}" w:gutter="0"/><w:cols w:space="425"/>{doc_grid}</w:sectPr></w:body></w:document>"#
    )
}

/// Whether `bytes` is the exact `word/document.xml` of any locale's blank document package
/// (used by [`crate::Source::is_blank_package`] so non-CJK / RTL blank documents are recognized
/// identically to Japanese ones).
pub(crate) fn is_blank_docx_document_xml(bytes: &[u8]) -> bool {
    bytes == blank_docx_document_xml(&LocaleDefaults::JAPANESE).as_bytes()
        || bytes == blank_docx_document_xml(&LocaleDefaults::for_locale("en")).as_bytes()
}

/// The parts of an empty Word document tailored to `d`. For Japanese (`d.is_japanese == true`,
/// `justified == true`, `normal_spacing == None`, `font_override == None`), the output is
/// byte-for-byte identical to the original Japanese Word defaults. `normal_spacing`: Normal's space
/// before, after (twips) and its line (240ths).
fn blank_docx_parts_for(
    d: &LocaleDefaults,
    justified: bool,
    normal_spacing: Option<(u32, u32, u32)>,
    font_override: Option<MarkdownFonts>,
) -> Vec<(&'static str, String)> {
    let content_types = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/></Types>"#
    );
    let package_rels = format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#);
    let document_rels = format!(
        r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{REL}/theme" Target="theme/theme1.xml"/></Relationships>"#
    );
    let document = blank_docx_document_xml(d);
    let ppr_default = if d.right_to_left { "<w:pPrDefault><w:pPr><w:bidi/></w:pPr></w:pPrDefault>" } else { "<w:pPrDefault/>" };
    let spacing = match normal_spacing {
        Some((before, after, line)) => format!(r#"<w:spacing w:before="{before}" w:after="{after}" w:line="{line}" w:lineRule="auto"/>"#),
        None => String::new(),
    };
    let jc = if justified { r#"<w:jc w:val="both"/>"# } else { "" };
    let (font_latin, font_east_asia, font_cs) = match font_override {
        Some(f) => (f.latin, f.east_asia, f.cs),
        None => (d.docx_latin, d.docx_east_asia, d.docx_cs),
    };
    let styles = format!(
        r#"{XML}<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{}" w:eastAsia="{}" w:hAnsi="{}" w:cs="{}"/><w:kern w:val="2"/><w:sz w:val="{}"/><w:szCs w:val="{}"/><w:lang w:val="{}" w:eastAsia="{}" w:bidi="{}"/></w:rPr></w:rPrDefault>{ppr_default}</w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="a"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl w:val="0"/>{spacing}{jc}</w:pPr></w:style><w:style w:type="character" w:default="1" w:styleId="a0"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/><w:unhideWhenUsed/></w:style><w:style w:type="table" w:default="1" w:styleId="a1"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="numbering" w:default="1" w:styleId="a2"><w:name w:val="No List"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/></w:style></w:styles>"#,
        font_latin,
        font_east_asia,
        font_latin,
        font_cs,
        d.docx_size_half_pt,
        d.docx_size_cs_half_pt,
        d.docx_lang_val,
        d.docx_lang_east_asia,
        d.docx_lang_bidi,
    );
    let settings = format!(
        r#"{XML}<w:settings xmlns:w="{W}"><w:defaultTabStop w:val="840"/><w:displayHorizontalDrawingGridEvery w:val="0"/><w:displayVerticalDrawingGridEvery w:val="2"/><w:characterSpacingControl w:val="compressPunctuation"/><w:compat><w:spaceForUL/><w:balanceSingleByteDoubleByteWidth/><w:doNotLeaveBackslashAlone/><w:ulTrailSpace/><w:doNotExpandShiftReturn/><w:adjustLineHeightInTable/><w:useFELayout/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat><w:themeFontLang w:val="{}" w:eastAsia="{}" w:bidi="{}"/></w:settings>"#,
        d.docx_lang_val,
        d.docx_lang_east_asia,
        d.docx_lang_bidi,
    );
    vec![
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", package_rels),
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", document_rels),
        ("word/styles.xml", styles),
        ("word/settings.xml", settings),
        ("word/theme/theme1.xml", crate::new_file::theme_365_for_locale(d)),
    ]
}

#[cfg(test)]
fn blank_docx_parts(right_to_left: bool, justified: bool) -> Vec<(&'static str, String)> {
    let d = LocaleDefaults::for_locale(if right_to_left { "ar" } else { "ja" });
    blank_docx_parts_for(&d, justified, None, None)
}

fn zip(parts: &[(&str, String)]) -> Result<Vec<u8>, Error> {
    let mut writer = ibis_ooxml::zip::Writer::new();
    for (name, xml) in parts {
        writer.add(name, ibis_ooxml::zip::EntryMeta::default(), xml.as_bytes()).map_err(|e| Error::new(format!("{e}")))?;
    }
    writer.finish().map_err(|e| Error::new(format!("{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue #388 T17: a new document's 禁則処理 is Word's new document's: 標準 (no `w:strictFirstAndLastChars`) and the standard lists
    /// (no `w:noLineBreaksBefore`/`After`). Word 365 16.0.20625's `Documents.Add()`: FarEastLineBreakLevel 0 and a settings part without them
    /// (`scripts/corpus/issue388_word_kinsoku_win.ps1`).
    #[test]
    fn issue388_t17_blank_settings_match_word() {
        let settings = blank_docx_parts(false, true).into_iter().find(|(name, _)| *name == "word/settings.xml").expect("settings.xml").1;
        for element in ["strictFirstAndLastChars", "noLineBreaksBefore", "noLineBreaksAfter"] {
            assert!(!settings.contains(element), "a new document has no w:{element}: {settings}");
        }
        let opened = crate::open(blank_file(Kind::Document).unwrap()).unwrap();
        let flow = opened.presentation.flow.as_deref().expect("a flow document");
        assert!(!flow.strict_first_and_last_chars && flow.no_line_start.is_none() && flow.no_line_end.is_none(), "標準");
    }

    /// A new document opens as a Word document of one empty A4 page, and
    /// typing into it saves and reads back.
    #[test]
    fn blank_document_opens_and_saves() {
        use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowPos};
        let data = blank_file(Kind::Document).unwrap();
        let opened = crate::open(data.clone()).unwrap();
        let flow = opened.presentation.flow.as_deref().expect("a flow document");
        assert_eq!(flow.page.size.width, 11906 * 635);
        assert_eq!(flow.page.size.height, 16838 * 635);
        assert_eq!(flow.body.len(), 1);
        let Block::Paragraph(p) = &flow.body[0] else { panic!("a paragraph") };
        let mut document = Document::new(opened.presentation.clone());
        document.execute(vec![Command::Flow(FlowCommand::InsertText { at: FlowPos::new(p.id, 0), text: "新しい文書".into(), format: None })]).unwrap();
        let saved = opened.source.save(document.presentation(), crate::SaveOptions::default()).unwrap();
        let reread = crate::read(&saved).unwrap();
        let Block::Paragraph(p) = &reread.flow.as_deref().unwrap().body[0] else { panic!("a paragraph") };
        assert_eq!(p.text(), "新しい文書");
        // Saved unchanged: the same file.
        assert_eq!(opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap(), data);
    }

    /// GitHub issue #290 reopen T35: a workbook with no theme part shows Microsoft 365's "Office" colours (Excel 365's `Workbook.Theme.ThemeColorScheme` of one:
    /// 0E2841 E8E8E8 156082 E97132 196B24 0F9ED5 A02B93 4EA72E 467886 96607D, as of a new workbook), not 2013's.
    #[test]
    fn issue290r_t35_no_theme_part() {
        let mut package = ibis_ooxml::Package::open(blank_file(Kind::Workbook).unwrap()).unwrap();
        for rel in package.relationships("xl/workbook.xml").unwrap() {
            if rel.kind.ends_with("/theme") {
                package.remove_relationship("xl/workbook.xml", &rel.id).unwrap();
            }
        }
        package.remove_override("xl/theme/theme1.xml").unwrap();
        package.remove("xl/theme/theme1.xml");
        let opened = crate::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
        let book = opened.presentation.workbook.as_ref().expect("a workbook");
        let colour = |name: &str| book.theme_colors.iter().find(|(n, _)| n == name).map(|(_, c)| c.0);
        assert_eq!(colour("dk2"), Some(0x0E2841));
        assert_eq!(colour("accent1"), Some(0x156082));
        assert_eq!(colour("accent6"), Some(0x4EA72E));
        assert_eq!(colour("hlink"), Some(0x467886));
    }

    /// K0129 Q2: a new document of a user whose UI runs right to left has paragraphs that run right to left by default, and keeps them so when saved and read back; for everyone else as before.
    #[test]
    fn a_new_document_runs_right_to_left_in_a_right_to_left_ui() {
        let bidi = |rtl: bool| {
            let opened = crate::open(blank_file_for(Kind::Document, rtl).unwrap()).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let flow = crate::read(&saved).unwrap().flow.clone().unwrap();
            flow.styles.defaults_para.bidi.unwrap_or(false)
        };
        assert!(bidi(true));
        assert!(!bidi(false));
        assert_eq!(blank_file_for(Kind::Document, false).unwrap(), blank_file(Kind::Document).unwrap());
    }

    /// K0129 Q2: a new workbook of a right-to-left UI has a sheet that runs right to left (column A at the right: `sheetView/@rightToLeft`), kept when saved; a new deck's text styles
    /// run right to left and start at the right; for everyone else as before.
    #[test]
    fn a_new_workbook_and_deck_run_right_to_left_in_a_right_to_left_ui() {
        let sheet_rtl = |rtl: bool| {
            let opened = crate::open(blank_file_for(Kind::Workbook, rtl).unwrap()).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let slide = &crate::read(&saved).unwrap().slides[0];
            let ibis_doc_model::ShapeKind::Sheet(sheet) = &slide.shapes[0].kind else { panic!("a sheet") };
            sheet.right_to_left
        };
        assert!(sheet_rtl(true));
        assert!(!sheet_rtl(false));
        let master = |rtl: bool| {
            let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(blank_file_for(Kind::Presentation, rtl).unwrap())).unwrap();
            let entry = archive.entries().iter().find(|e| e.name == "ppt/slideMasters/slideMaster1.xml").unwrap();
            String::from_utf8(archive.read(entry).unwrap()).unwrap()
        };
        let (rtl, ltr) = (master(true), master(false));
        assert!(rtl.contains("<p:bodyStyle><a:lvl1pPr") && rtl.contains("rtl=\"1\"") && !rtl.contains("rtl=\"0\""));
        assert!(!ltr.contains("rtl=\"1\""));
        assert_eq!(blank_file_for(Kind::Presentation, false).unwrap(), blank_file(Kind::Presentation).unwrap());
        for kind in [Kind::Workbook, Kind::Presentation] {
            assert!(crate::open(blank_file_for(kind, true).unwrap()).is_ok());
        }
    }

    /// A new workbook opens with one empty sheet.
    #[test]
    fn blank_workbook_opens() {
        let opened = crate::open(blank_file(Kind::Workbook).unwrap()).unwrap();
        assert_eq!(opened.presentation.slides.len(), 1);
    }

    /// GitHub issue #290: a new document of the three kinds carries Microsoft 365's "Office" theme (Aptos, accent1 156082), the file says Aptos, and
    /// it opens and saves unchanged.
    #[test]
    fn new_files_have_the_microsoft_365_theme() {
        for (kind, part) in [(Kind::Document, "word/theme/theme1.xml"), (Kind::Workbook, "xl/theme/theme1.xml"), (Kind::Presentation, "ppt/theme/theme1.xml")] {
            let data = blank_file(kind).unwrap();
            let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(data.clone())).unwrap();
            let entry = archive.entries().iter().find(|e| e.name == part).unwrap_or_else(|| panic!("{part}"));
            let theme = String::from_utf8(archive.read(entry).unwrap()).unwrap();
            assert!(theme.contains(r#"<a:latin typeface="Aptos Display""#) && theme.contains(r#"<a:latin typeface="Aptos""#), "{part}");
            assert!(theme.contains("156082") && theme.contains("0E2841") && !theme.contains("4472C4"), "{part}");
            let opened = crate::open(data).unwrap();
            assert!(!opened.presentation.slides.is_empty());
        }
    }

    fn read_part(zip_bytes: &[u8], part: &str) -> String {
        let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(zip_bytes.to_vec())).unwrap();
        let entry = archive.entries().iter().find(|e| e.name == part).unwrap_or_else(|| panic!("missing part {part}"));
        String::from_utf8(archive.read(entry).unwrap()).unwrap()
    }

    const NON_CJK_LTR: [(&str, &str); 13] = [
        ("en", "en-US"),
        ("vi", "vi-VN"),
        ("id", "id-ID"),
        ("de", "de-DE"),
        ("es", "es-ES"),
        ("fr", "fr-FR"),
        ("it", "it-IT"),
        ("nl", "nl-NL"),
        ("pt", "pt-BR"),
        ("ru", "ru-RU"),
        ("tr", "tr-TR"),
        ("hi", "hi-IN"),
        ("th", "th-TH"),
    ];

    /// #434 T01 (R1): all 13 non-CJK LTR UI languages produce DOCX with Calibri 11 pt, BCP-47 lang,
    /// left-aligned Normal (no `w:jc="both"`), 1 in (1440 twip) margins, no `w:docGrid`, no `w:bidi`.
    #[test]
    fn issue434_t01_non_cjk_ltr_docx_defaults() {
        for (code, bcp47) in NON_CJK_LTR {
            let bytes = blank_file_for_locale(Kind::Document, code).unwrap();
            let styles = read_part(&bytes, "word/styles.xml");
            let doc = read_part(&bytes, "word/document.xml");
            assert!(styles.contains(r#"w:ascii="Calibri""#), "{code}: styles={styles}");
            assert!(styles.contains(r#"w:hAnsi="Calibri""#), "{code}: styles={styles}");
            assert!(styles.contains(r#"w:cs="Calibri""#), "{code}: styles={styles}");
            assert!(styles.contains(r#"<w:sz w:val="22"/>"#), "{code}: 11pt sz=22");
            assert!(styles.contains(&format!(r#"<w:lang w:val="{bcp47}""#)), "{code}: lang={bcp47}");
            assert!(!styles.contains(r#"w:jc w:val="both""#), "{code}: must not justify");
            assert!(!styles.contains("<w:bidi/>"), "{code}: LTR must not have w:bidi");
            assert!(doc.contains(r#"w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#), "{code}: 1in margins");
            assert!(!doc.contains("w:docGrid"), "{code}: must not have w:docGrid");
            let opened = crate::open(bytes).unwrap();
            let flow = opened.presentation.flow.as_deref().unwrap();
            assert_eq!(flow.styles.defaults_run.font.as_deref(), Some("Calibri"), "{code}: opened latin font");
            assert_eq!(flow.styles.defaults_run.size, Some(1100), "{code}: opened 11pt");
        }
    }

    /// #434 T02 (R1): all 13 non-CJK LTR UI languages produce XLSX with Calibri 11 pt, row height 15, no RTL.
    #[test]
    fn issue434_t02_non_cjk_ltr_xlsx_defaults() {
        for (code, _) in NON_CJK_LTR {
            let bytes = blank_file_for_locale(Kind::Workbook, code).unwrap();
            let styles = read_part(&bytes, "xl/styles.xml");
            let sheet = read_part(&bytes, "xl/worksheets/sheet1.xml");
            assert!(styles.contains(r#"<name val="Calibri"/>"#), "{code}: styles={styles}");
            assert!(styles.contains(r#"<sz val="11"/>"#), "{code}: 11pt");
            assert!(!styles.contains("游ゴシック"), "{code}: no Yu Gothic"); // i18n-ok
            assert!(sheet.contains(r#"defaultRowHeight="15""#), "{code}: row height 15");
            assert!(!sheet.contains("rightToLeft"), "{code}: no RTL");
            let opened = crate::open(bytes).unwrap();
            let def = opened.presentation.workbook.as_ref().and_then(|w| w.default_style.as_ref()).expect("default_style");
            assert_eq!(def.font.as_deref(), Some("Calibri"), "{code}: opened workbook default font");
            assert_eq!(def.font_size, 1100, "{code}: opened workbook default size");
            let ibis_doc_model::ShapeKind::Sheet(s) = &opened.presentation.slides[0].shapes[0].kind else { panic!("sheet") };
            assert!(!s.right_to_left, "{code}: opened LTR");
        }
    }

    /// #434 T03 (R1): all 13 non-CJK LTR UI languages produce PPTX with Calibri Light / Calibri theme,
    /// BCP-47 lang across presentation/master/layout/slide (zero hardcoded `ja-JP`), no `rtl="1"`.
    #[test]
    fn issue434_t03_non_cjk_ltr_pptx_defaults() {
        for (code, bcp47) in NON_CJK_LTR {
            let bytes = blank_file_for_locale(Kind::Presentation, code).unwrap();
            let theme = read_part(&bytes, "ppt/theme/theme1.xml");
            assert!(theme.contains(r#"<a:latin typeface="Calibri Light""#), "{code}: major Calibri Light");
            assert!(theme.contains(r#"<a:latin typeface="Calibri""#), "{code}: minor Calibri");
            for part in [
                "ppt/presentation.xml",
                "ppt/slideMasters/slideMaster1.xml",
                "ppt/slideLayouts/slideLayout1.xml",
                "ppt/slides/slide1.xml",
            ] {
                let xml = read_part(&bytes, part);
                assert!(xml.contains(&format!(r#"lang="{bcp47}""#)), "{code} {part}: missing lang={bcp47}");
                assert!(!xml.contains(r#"lang="ja-JP""#), "{code} {part}: hardcoded ja-JP remained");
                assert!(!xml.contains(r#"rtl="1""#), "{code} {part}: LTR must not have rtl=1");
            }
            let opened = crate::open(bytes).unwrap();
            assert_eq!(opened.presentation.slides.len(), 1);
        }
    }

    /// #434 T04 (R2): RTL non-CJK (`ar`, `he`) × 3 formats have Calibri defaults + RTL + BCP-47 lang
    /// and survive `open -> save -> read` roundtrip.
    #[test]
    fn issue434_t04_rtl_ar_he_three_formats_defaults() {
        for (code, bcp47) in [("ar", "ar-SA"), ("he", "he-IL")] {
            // DOCX
            let docx = blank_file_for_locale(Kind::Document, code).unwrap();
            let d_styles = read_part(&docx, "word/styles.xml");
            let d_xml = read_part(&docx, "word/document.xml");
            assert!(d_styles.contains(r#"w:ascii="Calibri""#) && d_styles.contains(r#"<w:sz w:val="22"/>"#));
            assert!(d_styles.contains("<w:bidi/>"), "{code}: w:bidi");
            assert!(d_styles.contains(&format!(r#"w:bidi="{bcp47}""#)), "{code}: w:lang bidi");
            assert!(d_xml.contains(r#"w:top="1440""#) && !d_xml.contains("w:docGrid"));
            let opened = crate::open(docx).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let flow = crate::read(&saved).unwrap().flow.clone().unwrap();
            assert!(flow.styles.defaults_para.bidi.unwrap_or(false), "{code}: docx bidi roundtrip");
            assert_eq!(flow.styles.defaults_run.font.as_deref(), Some("Calibri"));

            // XLSX
            let xlsx = blank_file_for_locale(Kind::Workbook, code).unwrap();
            let x_styles = read_part(&xlsx, "xl/styles.xml");
            let x_sheet = read_part(&xlsx, "xl/worksheets/sheet1.xml");
            assert!(x_styles.contains(r#"<name val="Calibri"/>"#) && x_styles.contains(r#"<sz val="11"/>"#));
            assert!(x_sheet.contains(r#"defaultRowHeight="15""#) && x_sheet.contains(r#"rightToLeft="1""#));
            let opened = crate::open(xlsx).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let reread = crate::read(&saved).unwrap();
            let ibis_doc_model::ShapeKind::Sheet(s) = &reread.slides[0].shapes[0].kind else { panic!("sheet") };
            assert!(s.right_to_left, "{code}: xlsx RTL roundtrip");
            let def = reread.workbook.as_ref().and_then(|w| w.default_style.as_ref()).expect("default_style");
            assert_eq!(def.font.as_deref(), Some("Calibri"));

            // PPTX
            let pptx = blank_file_for_locale(Kind::Presentation, code).unwrap();
            let p_theme = read_part(&pptx, "ppt/theme/theme1.xml");
            let p_master = read_part(&pptx, "ppt/slideMasters/slideMaster1.xml");
            let p_slide = read_part(&pptx, "ppt/slides/slide1.xml");
            assert!(p_theme.contains(r#"<a:latin typeface="Calibri Light""#) && p_theme.contains(r#"<a:latin typeface="Calibri""#));
            assert!(p_master.contains(r#"rtl="1""#) && p_master.contains(r#"algn="r""#) && !p_master.contains(r#"rtl="0""#));
            assert!(p_slide.contains(&format!(r#"lang="{bcp47}""#)) && !p_slide.contains(r#"lang="ja-JP""#));
            let opened = crate::open(pptx).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            assert_eq!(crate::read(&saved).unwrap().slides.len(), 1);
        }
    }

    /// #434 T05 (R3): `ja` and parameterless `blank_file(kind)` are byte-for-byte identical and preserve
    /// all legacy Japanese Word / Excel / PowerPoint defaults.
    #[test]
    fn issue434_t05_ja_and_default_blank_unchanged() {
        for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
            assert_eq!(blank_file_for_locale(kind, "ja").unwrap(), blank_file(kind).unwrap(), "{kind:?}: ja == blank_file");
        }
        let docx = blank_file_for_locale(Kind::Document, "ja").unwrap();
        let styles = read_part(&docx, "word/styles.xml");
        let doc = read_part(&docx, "word/document.xml");
        assert!(styles.contains(r#"w:ascii="游明朝""#) && styles.contains(r#"<w:sz w:val="21"/>"#)); // i18n-ok
        assert!(styles.contains(r#"<w:jc w:val="both"/>"#) && styles.contains(r#"w:eastAsia="ja-JP""#));
        assert!(doc.contains(r#"w:top="1985" w:right="1701" w:bottom="1701" w:left="1701""#));
        assert!(doc.contains(r#"<w:docGrid w:type="lines" w:linePitch="360"/>"#));

        let xlsx = blank_file_for_locale(Kind::Workbook, "ja").unwrap();
        let x_styles = read_part(&xlsx, "xl/styles.xml");
        let x_sheet = read_part(&xlsx, "xl/worksheets/sheet1.xml");
        assert!(x_styles.contains(r#"<name val="游ゴシック"/>"#) && x_styles.contains(r#"<sz val="11"/>"#)); // i18n-ok
        assert!(x_sheet.contains(r#"defaultRowHeight="18.75""#));

        let pptx = blank_file_for_locale(Kind::Presentation, "ja").unwrap();
        let p_pres = read_part(&pptx, "ppt/presentation.xml");
        let p_theme = read_part(&pptx, "ppt/theme/theme1.xml");
        assert!(p_pres.contains(r#"lang="ja-JP""#));
        assert!(p_theme.contains(r#"<a:latin typeface="Aptos Display""#) && p_theme.contains("游ゴシック")); // i18n-ok
    }

    fn verify_cjk_locale(code: &str, bcp47: &str, ea_font: &str, docx_sz_half: u16) {
        // DOCX
        let docx = blank_file_for_locale(Kind::Document, code).unwrap();
        let d_styles = read_part(&docx, "word/styles.xml");
        assert!(d_styles.contains(r#"w:ascii="Calibri""#), "{code}: docx latin Calibri");
        assert!(d_styles.contains(&format!(r#"w:eastAsia="{ea_font}""#)), "{code}: docx EA {ea_font}");
        assert!(d_styles.contains(&format!(r#"<w:sz w:val="{docx_sz_half}"/>"#)), "{code}: docx sz={docx_sz_half}");
        assert!(d_styles.contains(&format!(r#"w:eastAsia="{bcp47}""#)), "{code}: docx lang {bcp47}");
        let opened = crate::open(docx).unwrap();
        let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
        let flow = crate::read(&saved).unwrap().flow.clone().unwrap();
        assert_eq!(flow.styles.defaults_run.font.as_deref(), Some("Calibri"));
        assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some(ea_font));

        // XLSX
        let xlsx = blank_file_for_locale(Kind::Workbook, code).unwrap();
        let x_styles = read_part(&xlsx, "xl/styles.xml");
        assert!(x_styles.contains(&format!(r#"<name val="{ea_font}"/>"#)), "{code}: xlsx font {ea_font}");
        assert!(x_styles.contains(r#"<sz val="11"/>"#), "{code}: xlsx 11pt");
        let opened = crate::open(xlsx).unwrap();
        let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
        let reread = crate::read(&saved).unwrap();
        let def = reread.workbook.as_ref().and_then(|w| w.default_style.as_ref()).expect("default_style");
        assert_eq!(def.font.as_deref(), Some(ea_font), "{code}: xlsx roundtrip font");
        assert_eq!(def.font_size, 1100);

        // PPTX
        let pptx = blank_file_for_locale(Kind::Presentation, code).unwrap();
        let p_theme = read_part(&pptx, "ppt/theme/theme1.xml");
        let p_slide = read_part(&pptx, "ppt/slides/slide1.xml");
        assert!(p_theme.contains(&format!(r#"<a:ea typeface="{ea_font}"/>"#)), "{code}: pptx theme EA {ea_font}");
        assert!(p_slide.contains(&format!(r#"lang="{bcp47}""#)) && !p_slide.contains(r#"lang="ja-JP""#));
        let opened = crate::open(pptx).unwrap();
        let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
        let reread = crate::read(&saved).unwrap();
        assert_eq!(reread.theme_fonts.as_ref().and_then(|t| t.minor.east_asian.as_deref()), Some(ea_font));
    }

    /// #434 T06 (R4): `zh-Hans` × 3 formats (`DengXian`, 10.5 pt DOCX / 11 pt XLSX, `zh-CN`).
    #[test]
    fn issue434_t06_zh_hans_three_formats_defaults() {
        verify_cjk_locale("zh-Hans", "zh-CN", "DengXian", 21);
    }

    /// #434 T07 (R4): `zh-Hant` × 3 formats (`Microsoft JhengHei`, 12 pt DOCX / 11 pt XLSX, `zh-TW`).
    #[test]
    fn issue434_t07_zh_hant_three_formats_defaults() {
        verify_cjk_locale("zh-Hant", "zh-TW", "Microsoft JhengHei", 24);
    }

    /// #434 T08 (R4): `ko` × 3 formats (`Malgun Gothic`, 10 pt DOCX / 11 pt XLSX, `ko-KR`).
    #[test]
    fn issue434_t08_ko_three_formats_defaults() {
        verify_cjk_locale("ko", "ko-KR", "Malgun Gothic", 20);
    }

    /// #434 T09 (R1, R10): future `pl`, unknown codes (`sv`, `""`), and casing/separator variants (`EN-us`, `zh_Hant`).
    #[test]
    fn issue434_t09_future_pl_and_unknown_locale_fallback() {
        let pl = LocaleDefaults::for_locale("pl");
        assert_eq!(pl.bcp47, "pl-PL");
        assert_eq!(pl.docx_latin, "Calibri");
        assert!(!pl.right_to_left);
        let pl_docx = blank_file_for_locale(Kind::Document, "pl").unwrap();
        assert!(read_part(&pl_docx, "word/styles.xml").contains(r#"<w:lang w:val="pl-PL""#));

        for unknown in ["sv", "", "xx-YY", "   "] {
            let d = LocaleDefaults::for_locale(unknown);
            assert_eq!(d.bcp47, "en-US", "unknown {unknown:?} falls back to en-US");
            assert_eq!(d.docx_latin, "Calibri");
            assert!(!d.right_to_left);
            for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
                assert!(crate::open(blank_file_for_locale(kind, unknown).unwrap()).is_ok());
            }
        }
        assert_eq!(LocaleDefaults::for_locale("EN-us").bcp47, "en-US");
        assert_eq!(LocaleDefaults::for_locale("EN-us").docx_latin, "Calibri");
        assert_eq!(LocaleDefaults::for_locale("zh_Hant").bcp47, "zh-TW");
        assert_eq!(LocaleDefaults::for_locale("zh_Hant").docx_east_asia, "Microsoft JhengHei");
    }
}
