// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0273: Markdown default style uses OS-standard sans-serif / gothic fonts across all 6 OSes ×
//! 20 UI languages without altering normal blank DOCX / XLSX / PPTX files or Markdown monospace /
//! math / frontmatter overrides (T01–T07, T12).

use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRunKind};
use ibis_formats::markdown::{
    CODE_FONT, export_presentation_to_markdown, import_markdown_to_docx_bytes, open_markdown,
    open_markdown_file, open_markdown_file_for_locale, open_markdown_for_locale,
    open_markdown_with_base_dir,
};
use ibis_formats::{
    Kind, MarkdownFonts, SaveOptions, TargetOs, blank_file, blank_file_for_locale,
    blank_markdown_file, blank_markdown_file_for_locale, blank_markdown_file_for_locale_and_os,
    markdown_default_fonts, open, read,
};

const ALL_20_LOCALES: &[&str] = &[
    "ja", "en", "zh-Hans", "zh-Hant", "ko", "ar", "he", "vi", "id", "de",
    "es", "fr", "it", "nl", "pt", "ru", "tr", "hi", "th", "pl",
];

const FORBIDDEN_SERIF_SUBSTRINGS: &[&str] = &[
    "游明朝", // i18n-ok（禁止セリフ書体検査用）
    "Yu Mincho",
    "Times New Roman",
    "Mincho",
    "Serif",
    "Cambria",
    "MS Mincho",
];

fn read_part(zip_bytes: &[u8], path: &str) -> String {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(zip_bytes.to_vec())).expect("valid zip");
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name == path)
        .unwrap_or_else(|| panic!("missing part {path}"));
    String::from_utf8(archive.read(entry).expect("part readable")).expect("utf-8 xml")
}

fn collect_paragraphs<'a>(blocks: &'a [Block], out: &mut Vec<&'a FlowParagraph>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.push(p),
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_paragraphs(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn all_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    let mut out = Vec::new();
    collect_paragraphs(&doc.body, &mut out);
    out
}

fn assert_no_serif_in_xml(xml: &str, ctx: &str) {
    for bad in FORBIDDEN_SERIF_SUBSTRINGS {
        assert!(
            !xml.contains(bad),
            "{ctx}: forbidden serif/mincho typeface `{bad}` found in XML: {xml}"
        );
    }
}

/// T01 (R01): Exhaustive 6 OS × 20 languages (120 combinations) + unknown/variant locales matrix.
#[test]
fn k0273_t01_six_os_twenty_languages_matrix() {
    // Spot-check exact OS table entries required by D1.
    assert_eq!(
        markdown_default_fonts("ja", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "游ゴシック", cs: "Segoe UI" } // i18n-ok
    );
    assert_eq!(
        markdown_default_fonts("zh-Hans", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "Microsoft YaHei", cs: "Segoe UI" }
    );
    assert_eq!(
        markdown_default_fonts("zh-Hant", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "Microsoft JhengHei", cs: "Segoe UI" }
    );
    assert_eq!(
        markdown_default_fonts("ko", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "Malgun Gothic", cs: "Segoe UI" }
    );
    assert_eq!(
        markdown_default_fonts("hi", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "游ゴシック", cs: "Nirmala UI" } // i18n-ok
    );
    assert_eq!(
        markdown_default_fonts("th", TargetOs::Windows),
        MarkdownFonts { latin: "Segoe UI", east_asia: "游ゴシック", cs: "Leelawadee UI" } // i18n-ok
    );
    for os in [TargetOs::MacOs, TargetOs::Ios] {
        assert_eq!(markdown_default_fonts("ja", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Hiragino Sans", cs: "Helvetica Neue" });
        assert_eq!(markdown_default_fonts("zh-Hans", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "PingFang SC", cs: "Helvetica Neue" });
        assert_eq!(markdown_default_fonts("zh-Hant", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "PingFang TC", cs: "Helvetica Neue" });
        assert_eq!(markdown_default_fonts("ko", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Apple SD Gothic Neo", cs: "Helvetica Neue" });
        assert_eq!(markdown_default_fonts("ar", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Hiragino Sans", cs: "Geeza Pro" });
        assert_eq!(markdown_default_fonts("he", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Hiragino Sans", cs: "Arial Hebrew" });
        assert_eq!(markdown_default_fonts("hi", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Hiragino Sans", cs: "Kohinoor Devanagari" });
        assert_eq!(markdown_default_fonts("th", os), MarkdownFonts { latin: "Helvetica Neue", east_asia: "Hiragino Sans", cs: "Thonburi" });
    }
    assert_eq!(markdown_default_fonts("ja", TargetOs::Linux), MarkdownFonts { latin: "Noto Sans", east_asia: "Noto Sans CJK JP", cs: "Noto Sans" });
    assert_eq!(markdown_default_fonts("zh-Hans", TargetOs::Linux), MarkdownFonts { latin: "Noto Sans", east_asia: "Noto Sans CJK SC", cs: "Noto Sans" });
    assert_eq!(markdown_default_fonts("zh-Hant", TargetOs::Linux), MarkdownFonts { latin: "Noto Sans", east_asia: "Noto Sans CJK TC", cs: "Noto Sans" });
    assert_eq!(markdown_default_fonts("ko", TargetOs::Linux), MarkdownFonts { latin: "Noto Sans", east_asia: "Noto Sans CJK KR", cs: "Noto Sans" });
    assert_eq!(markdown_default_fonts("ar", TargetOs::Linux), MarkdownFonts { latin: "Noto Sans", east_asia: "Noto Sans CJK JP", cs: "Noto Sans Arabic" });
    assert_eq!(markdown_default_fonts("ja", TargetOs::Android), MarkdownFonts { latin: "Roboto", east_asia: "Noto Sans CJK JP", cs: "Roboto" });
    assert_eq!(markdown_default_fonts("ko", TargetOs::Android), MarkdownFonts { latin: "Roboto", east_asia: "Noto Sans CJK KR", cs: "Roboto" });
    assert_eq!(markdown_default_fonts("he", TargetOs::Android), MarkdownFonts { latin: "Roboto", east_asia: "Noto Sans CJK JP", cs: "Noto Sans Hebrew" });
    assert_eq!(markdown_default_fonts("ja", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans JP", cs: "IBM Plex Sans" });
    assert_eq!(markdown_default_fonts("zh-Hans", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans SC", cs: "IBM Plex Sans" });
    assert_eq!(markdown_default_fonts("zh-Hant", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans TC", cs: "IBM Plex Sans" });
    assert_eq!(markdown_default_fonts("ko", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans KR", cs: "IBM Plex Sans" });
    assert_eq!(markdown_default_fonts("hi", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans JP", cs: "Noto Sans Devanagari" });
    assert_eq!(markdown_default_fonts("th", TargetOs::Wasm), MarkdownFonts { latin: "IBM Plex Sans", east_asia: "Noto Sans JP", cs: "Noto Sans Thai" });

    // Full 6 OS × (20 locales + 4 unknown/variant locales) = 144 combinations.
    let all_inputs: Vec<&str> = ALL_20_LOCALES
        .iter()
        .copied()
        .chain(["", "sv", "EN-us", "zh_Hant"])
        .collect();
    for os in TargetOs::ALL {
        for &locale in &all_inputs {
            let f = markdown_default_fonts(locale, os);
            assert!(!f.latin.is_empty() && !f.east_asia.is_empty() && !f.cs.is_empty(), "{os:?}/{locale}: empty slot");
            let bytes = blank_markdown_file_for_locale_and_os(locale, os).expect("blank md zip");
            let styles = read_part(&bytes, "word/styles.xml");
            let theme = read_part(&bytes, "word/theme/theme1.xml");
            let want_rfonts = format!(
                r#"<w:rFonts w:ascii="{}" w:eastAsia="{}" w:hAnsi="{}" w:cs="{}"/>"#,
                f.latin, f.east_asia, f.latin, f.cs
            );
            assert!(
                styles.contains(&want_rfonts),
                "{os:?}/{locale}: expected {want_rfonts} in styles.xml, got: {styles}"
            );
            assert_no_serif_in_xml(&styles, &format!("{os:?}/{locale} styles.xml"));
            assert_no_serif_in_xml(&theme, &format!("{os:?}/{locale} theme1.xml"));
            // K0270 + K0188 preserved, with K0272's 5 pt before and after.
            assert!(styles.contains(r#"<w:spacing w:before="100" w:after="100" w:line="300" w:lineRule="auto"/>"#), "{os:?}/{locale}: w:line=300");
            assert!(!styles.contains(r#"w:jc w:val="both""#), "{os:?}/{locale}: left-aligned");
        }
    }
}

/// T02 (R01, R07): Every public Markdown entry point resolves `defaults_run` to `markdown_default_fonts`.
#[test]
fn k0273_t02_all_public_entry_points_unified() {
    let os = TargetOs::current();
    assert_eq!(blank_markdown_file().unwrap(), blank_markdown_file_for_locale("ja").unwrap());
    assert_eq!(
        blank_markdown_file_for_locale("ja").unwrap(),
        blank_markdown_file_for_locale_and_os("ja", os).unwrap()
    );

    let md = b"# Heading\n\nParagraph text.\n";
    let ja_fonts = markdown_default_fonts("ja", os);
    let en_fonts = markdown_default_fonts("en", os);

    let entries: Vec<(&str, MarkdownFonts, FlowDocument)> = vec![
        ("open_markdown", ja_fonts, open_markdown(md.to_vec()).unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("open_markdown_for_locale(ja)", ja_fonts, open_markdown_for_locale(md.to_vec(), "ja").unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("open_markdown_for_locale(en)", en_fonts, open_markdown_for_locale(md.to_vec(), "en").unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("open_markdown_with_base_dir", ja_fonts, open_markdown_with_base_dir(md.to_vec(), None).unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("open_markdown_file", ja_fonts, open_markdown_file(md.to_vec(), None).unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("open_markdown_file_for_locale(en)", en_fonts, open_markdown_file_for_locale(md.to_vec(), None, "en").unwrap().presentation.flow.unwrap().as_ref().clone()),
        ("import_markdown_to_docx_bytes", ja_fonts, read(&import_markdown_to_docx_bytes(md).unwrap()).unwrap().flow.unwrap().as_ref().clone()),
    ];

    for (label, want, flow) in entries {
        let dr = &flow.styles.defaults_run;
        assert_eq!(dr.font.as_deref(), Some(want.latin), "{label}: latin");
        assert_eq!(dr.h_ansi_font.as_deref(), Some(want.latin), "{label}: h_ansi");
        assert_eq!(dr.east_asian_font.as_deref(), Some(want.east_asia), "{label}: east_asia");
        assert_eq!(dr.cs_font.as_deref(), Some(want.cs), "{label}: cs");
    }
}

/// T03 (R02): Normal blank DOCX / XLSX / PPTX files across all 20 languages remain untouched.
#[test]
fn k0273_t03_normal_blank_files_unchanged() {
    assert_eq!(blank_file(Kind::Document).unwrap(), blank_file_for_locale(Kind::Document, "ja").unwrap());
    let ja_docx = blank_file_for_locale(Kind::Document, "ja").unwrap();
    let ja_styles = read_part(&ja_docx, "word/styles.xml");
    assert!(ja_styles.contains(r#"w:ascii="游明朝" w:eastAsia="游明朝" w:hAnsi="游明朝" w:cs="Times New Roman""#)); // i18n-ok
    assert!(ja_styles.contains(r#"<w:jc w:val="both"/>"#));
    assert!(!ja_styles.contains("w:spacing"));

    let en_docx = blank_file_for_locale(Kind::Document, "en").unwrap();
    let en_styles = read_part(&en_docx, "word/styles.xml");
    assert!(en_styles.contains(r#"w:ascii="Calibri" w:eastAsia="Yu Mincho" w:hAnsi="Calibri" w:cs="Calibri""#));
    assert!(!en_styles.contains("w:spacing"));

    for &locale in ALL_20_LOCALES {
        for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
            let bytes = blank_file_for_locale(kind, locale).unwrap();
            assert!(!bytes.is_empty(), "{kind:?}/{locale} blank file non-empty");
        }
    }
}

/// T04 (R03): Body paragraphs, headings H1–H6, lists, blockquotes, GFM tables, and HTML tables inherit
/// the locale/OS sans-serif / gothic default fonts (and headings keep bold + size).
#[test]
fn k0273_t04_inherited_blocks_use_sans_fonts() {
    let md = "\
# Heading One
## Heading Two
### Heading Three
#### Heading Four
##### Heading Five
###### Heading Six

Body paragraph text 日本語テキスト.

- Bullet item
1. Numbered item

> Quoted paragraph

| Col A | Col B |
| --- | --- |
| GFM cell | 123 |

<table><tr><td>HTML cell</td></tr></table>
";
    let os = TargetOs::current();
    for locale in ["ja", "en", "zh-Hans", "zh-Hant", "ko", "ar"] {
        let want = markdown_default_fonts(locale, os);
        let opened = open_markdown_for_locale(md.as_bytes().to_vec(), locale).unwrap();
        let flow = opened.presentation.flow.as_ref().unwrap();
        let paras = all_paragraphs(flow);
        assert!(paras.len() >= 12, "{locale}: expected >= 12 paragraphs, got {}", paras.len());

        let mut saw_h1 = false;
        let mut saw_gfm_cell = false;
        let mut saw_html_cell = false;
        for p in &paras {
            let text = p.text();
            if text.trim().is_empty() {
                continue;
            }
            for run in &p.runs {
                if let FlowRunKind::Text(t) = &run.kind
                    && !t.trim().is_empty()
                {
                    let rs = &run.style;
                    assert_eq!(rs.font.as_deref(), Some(want.latin), "{locale} `{text}`: latin");
                    assert_eq!(rs.east_asian_font.as_deref(), Some(want.east_asia), "{locale} `{text}`: ea");
                    assert_eq!(rs.cs_font.as_deref(), Some(want.cs), "{locale} `{text}`: cs");
                    if text.contains("Heading One") {
                        saw_h1 = true;
                        assert!(rs.bold, "{locale}: H1 bold");
                        assert!(rs.size >= 1800, "{locale}: H1 size preserved ({})", rs.size);
                    }
                    if text.contains("GFM cell") {
                        saw_gfm_cell = true;
                    }
                    if text.contains("HTML cell") {
                        saw_html_cell = true;
                    }
                }
            }
        }
        assert!(saw_h1 && saw_gfm_cell && saw_html_cell, "{locale}: missing expected blocks ({saw_h1}, {saw_gfm_cell}, {saw_html_cell})");
    }
}

/// T05 (R04): Monospace code, math, and watermark fallback protection.
#[test]
fn k0273_t05_code_math_and_watermark_preserved() {
    let md = "\
---
watermark: DRAFT
---

Text with `inline_code()` and inline math $x^2 + y^2$.

```rust
fn main() {}
```

$$
\\alpha + \\beta
$$
";
    let opened = open_markdown_for_locale(md.as_bytes().to_vec(), "ja").unwrap();
    let flow = opened.presentation.flow.as_ref().unwrap();

    // Watermark must not fall back to 游明朝 and must be the OS gothic east_asia font.
    let wm = flow.watermark.as_ref().expect("watermark parsed");
    assert_ne!(wm.font, "游明朝", "watermark must not use mincho"); // i18n-ok
    assert_eq!(wm.font, markdown_default_fonts("ja", TargetOs::current()).east_asia);

    let mut saw_inline_code = false;
    let mut saw_code_block = false;
    let mut saw_math = false;
    for p in all_paragraphs(flow) {
        for run in &p.runs {
            match &run.kind {
                FlowRunKind::Text(t) if t.contains("inline_code()") => {
                    saw_inline_code = true;
                    assert_eq!(run.style.font.as_deref(), Some(CODE_FONT), "inline code stays monospace");
                    assert_eq!(run.style.east_asian_font.as_deref(), Some("ＭＳ ゴシック")); // i18n-ok
                }
                FlowRunKind::Text(t) if t.contains("fn main()") => {
                    saw_code_block = true;
                    assert_eq!(run.style.font.as_deref(), Some(CODE_FONT), "code block stays monospace");
                    assert_eq!(run.style.east_asian_font.as_deref(), Some("ＭＳ ゴシック")); // i18n-ok
                }
                FlowRunKind::Math { .. } => {
                    saw_math = true;
                }
                _ => {}
            }
        }
    }
    assert!(saw_inline_code, "inline code run found");
    assert!(saw_code_block, "fenced code block run found");
    assert!(saw_math, "math run found");
}

/// T06 (R05): Explicit YAML frontmatter `font:` / `east_asian_font:` overrides default gothic fonts.
#[test]
fn k0273_t06_frontmatter_overrides_default_fonts() {
    let md_ja = "---\nfont: 游明朝\neast_asian_font: ＭＳ 明朝\n---\n\n本文テスト。\n"; // i18n-ok
    let opened_ja = open_markdown_for_locale(md_ja.as_bytes().to_vec(), "ja").unwrap();
    let flow_ja = opened_ja.presentation.flow.as_ref().unwrap();
    let p_ja = all_paragraphs(flow_ja).into_iter().find(|p| p.text().contains("本文テスト")).unwrap();
    assert_eq!(p_ja.runs[0].style.font.as_deref(), Some("游明朝")); // i18n-ok
    assert_eq!(p_ja.runs[0].style.east_asian_font.as_deref(), Some("ＭＳ 明朝")); // i18n-ok

    let md_en = "---\nfont: Georgia\n---\n\nBody override.\n";
    let opened_en = open_markdown_for_locale(md_en.as_bytes().to_vec(), "en").unwrap();
    let flow_en = opened_en.presentation.flow.as_ref().unwrap();
    let p_en = all_paragraphs(flow_en).into_iter().find(|p| p.text().contains("Body override")).unwrap();
    assert_eq!(p_en.runs[0].style.font.as_deref(), Some("Georgia"));
}

/// T07 (R06): Clean roundtrip — `is_blank_package() == true`, no spurious `font:` / `east_asian_font:`
/// in exported Markdown, and `.docx` save -> reload preserves the new gothic default fonts.
#[test]
fn k0273_t07_roundtrip_non_pollution_and_docx_persistence() {
    let os = TargetOs::current();
    for locale in ["ja", "en", "zh-Hans", "ar"] {
        let want = markdown_default_fonts(locale, os);
        let opened = open_markdown_for_locale(b"# Title\n\nParagraph text.\n".to_vec(), locale).unwrap();
        assert!(opened.source.is_blank_package(), "{locale}: is_blank_package");

        let exported_md = export_presentation_to_markdown(&opened.presentation).unwrap();
        assert!(!exported_md.contains("font:"), "{locale}: unexpected font: in {exported_md}");
        assert!(!exported_md.contains("east_asian_font:"), "{locale}: unexpected east_asian_font: in {exported_md}");

        let saved_docx = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
        let reloaded = open(saved_docx).unwrap();
        let dr = &reloaded.presentation.flow.as_ref().unwrap().styles.defaults_run;
        assert_eq!(dr.font.as_deref(), Some(want.latin), "{locale}: saved docx latin");
        assert_eq!(dr.east_asian_font.as_deref(), Some(want.east_asia), "{locale}: saved docx ea");
        assert_eq!(dr.cs_font.as_deref(), Some(want.cs), "{locale}: saved docx cs");
    }
}

/// T12 (R01, R07): Edge cases — empty file, BOM-only, single line, RTL `ar`/`he`, `pl`,
/// and case/separator locale variants `"JA-jp"`, `"zh_Hant"`.
#[test]
fn k0273_t12_edge_cases_and_locale_variants() {
    let os = TargetOs::current();
    for input in ["", "\u{FEFF}", "Single line"] {
        let opened = open_markdown(input.as_bytes().to_vec()).unwrap();
        let dr = &opened.presentation.flow.as_ref().unwrap().styles.defaults_run;
        let want = markdown_default_fonts("ja", os);
        assert_eq!(dr.font.as_deref(), Some(want.latin), "input={input:?}");
        assert_eq!(dr.east_asian_font.as_deref(), Some(want.east_asia), "input={input:?}");
    }

    for (locale, canonical, want_bidi) in [
        ("ar", "ar", true),
        ("he", "he", true),
        ("pl", "pl", false),
        ("JA-jp", "ja", false),
        ("zh_Hant", "zh-Hant", false),
    ] {
        let opened = open_markdown_for_locale(b"Sample.\n".to_vec(), locale).unwrap();
        let flow = opened.presentation.flow.as_ref().unwrap();
        let want = markdown_default_fonts(canonical, os);
        assert_eq!(flow.styles.defaults_run.font.as_deref(), Some(want.latin), "{locale}: latin");
        assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some(want.east_asia), "{locale}: ea");
        assert_eq!(flow.styles.defaults_run.cs_font.as_deref(), Some(want.cs), "{locale}: cs");
        assert_eq!(flow.styles.defaults_para.bidi.unwrap_or(false), want_bidi, "{locale}: bidi");
    }
}

/// The East Asian languages with the `w:charset` that says what a typeface is for (hexadecimal, ECMA-376 17.8.3.2).
const CHARSETS: [(&str, &str); 4] = [("ja", "80"), ("zh-Hans", "86"), ("zh-Hant", "88"), ("ko", "81")];

/// The `w:charset` of a typeface in `word/fontTable.xml`, where the package names that part as Word finds it (the relationship and the content type).
fn charset_in_font_table(docx: &[u8], face: &str) -> Result<String, String> {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(docx.to_vec())).expect("valid zip");
    if !archive.entries().iter().any(|e| e.name == "word/fontTable.xml") {
        return Err("no word/fontTable.xml".into());
    }
    let relation = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable";
    if !read_part(docx, "word/_rels/document.xml.rels").contains(relation) {
        return Err("no relationship to the font table".into());
    }
    if !read_part(docx, "[Content_Types].xml").contains("/word/fontTable.xml") {
        return Err("no content type of the font table".into());
    }
    let table = read_part(docx, "word/fontTable.xml");
    let name = format!("w:name=\"{face}\"");
    let font = table.split("<w:font ").find(|f| f.contains(&name)).ok_or_else(|| format!("{face} is not in the font table"))?;
    let font = font.split("</w:font>").next().unwrap();
    let charset = font.split("<w:charset").nth(1).and_then(|c| c.split("w:val=\"").nth(1)).and_then(|c| c.split('"').next());
    charset.map(str::to_uppercase).ok_or_else(|| format!("{face} has no w:charset"))
}

const CHARSET_SAMPLE: &str = "# \u{6a19}\u{984c}\n\n\u{6b63}\u{6587} text **\u{5f37}\u{8abf}** *\u{5f15}\u{7528}*\n";

/// T15 (R11): the East Asian typeface of each OS's table and language is in the font table with the language's charset. Word's only condition for using it (measured 2026-12-16).
#[test]
fn k0273_t15_font_table_names_the_east_asian_typeface_with_its_charset() {
    let mut wrong = Vec::new();
    for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux, TargetOs::Ios, TargetOs::Android, TargetOs::Wasm] {
        for (locale, charset) in CHARSETS {
            let face = markdown_default_fonts(locale, os).east_asia;
            let got = charset_in_font_table(&blank_markdown_file_for_locale_and_os(locale, os).unwrap(), face);
            if got.as_deref() != Ok(charset) {
                wrong.push(format!("{os:?} {locale} {face}: {got:?}, not {charset}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// K0273's metrics (2026-12-17): the Latin typeface of each OS's table is in the font table too, as a sans-serif (`w:family="swiss"`, variable pitch, ANSI `00`), so a PC
/// that lacks it (Helvetica Neue, Noto Sans, Roboto on Windows) draws it as Word draws a sans-serif it lacks (Calibri, Arial), not in a cross-system stand-in.
#[test]
fn k0273_font_table_names_the_latin_typeface_as_a_sans_serif() {
    let mut wrong = Vec::new();
    for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux, TargetOs::Ios, TargetOs::Android, TargetOs::Wasm] {
        for (locale, _) in CHARSETS.iter().chain(&[("en", "")]) {
            let face = markdown_default_fonts(locale, os).latin;
            let docx = blank_markdown_file_for_locale_and_os(locale, os).unwrap();
            if charset_in_font_table(&docx, face).as_deref() != Ok("00") {
                wrong.push(format!("{os:?} {locale} {face}: {:?}, not 00", charset_in_font_table(&docx, face)));
                continue;
            }
            let table = read_part(&docx, "word/fontTable.xml");
            let entry = table.split("<w:font ").find(|f| f.contains(&format!("w:name=\"{face}\""))).unwrap_or_default();
            if !entry.contains(r#"<w:family w:val="swiss"/>"#) || !entry.contains(r#"<w:pitch w:val="variable"/>"#) {
                wrong.push(format!("{os:?} {locale} {face}: {entry}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T16 (R11): it is there after a Markdown is opened, and after that document is saved as a .docx and opened and saved again.
#[test]
fn k0273_t16_font_table_is_kept_when_saved_as_docx() {
    let mut wrong = Vec::new();
    for (locale, charset) in CHARSETS {
        let face = markdown_default_fonts(locale, TargetOs::current()).east_asia;
        let opened = open_markdown_for_locale(CHARSET_SAMPLE.as_bytes().to_vec(), locale).unwrap();
        let first = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
        let again = open(first.clone()).unwrap();
        let second = again.source.save(&again.presentation, SaveOptions::default()).unwrap();
        for (what, docx) in [("saved", &first), ("saved again", &second)] {
            let got = charset_in_font_table(docx, face);
            if got.as_deref() != Ok(charset) {
                wrong.push(format!("{locale} {what}: {got:?}, not {charset}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T17 (R11, R12): the typefaces Word drew the text with, read from the PDF Word made. Windows with Word and poppler's pdffonts; takes the Office lock (`office_truth_win.ps1`).
/// `cargo test --release -p ibis-formats --test k0273_md_default_sans_font -- --ignored k0273_t17`
#[cfg(windows)]
#[test]
#[ignore = "本物の Word を使う（K0273 6 節の T17。手で回す）"]
fn k0273_t17_word_draws_with_the_typeface_named() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k0273-word");
    let _ = std::fs::remove_dir_all(&dir);
    let (docx, pdf) = (dir.join("docx"), dir.join("pdf"));
    std::fs::create_dir_all(&docx).unwrap();
    std::fs::create_dir_all(&pdf).unwrap();
    // The text in each language's own letters: a typeface that lacks one is replaced for that letter alone. With every kind of block: in a heading and a line alone Word takes the Traditional Chinese and
    // the Korean typeface even without the font table.
    // Heading, text, quote, item, column.
    let cases = [
        ("ja", ["\u{898b}\u{51fa}\u{3057}", "\u{672c}\u{6587}\u{3067}\u{3059}", "\u{5f15}\u{7528}\u{6587}", "\u{9805}\u{76ee}", "\u{5217}"], "YuGothic"),
        ("zh-Hans", ["\u{6807}\u{9898}\u{4e00}", "\u{8fd9}\u{662f}\u{6b63}\u{6587}", "\u{5f15}\u{7528}\u{6587}\u{5b57}", "\u{9879}\u{76ee}", "\u{5217}"], "MicrosoftYaHei"),
        ("zh-Hant", ["\u{6a19}\u{984c}\u{4e00}", "\u{9019}\u{662f}\u{6b63}\u{6587}", "\u{5f15}\u{7528}\u{6587}\u{5b57}", "\u{9805}\u{76ee}", "\u{5217}"], "MicrosoftJhengHei"),
        ("ko", ["\u{c81c}\u{baa9}", "\u{bcf8}\u{bb38}\u{c785}\u{b2c8}\u{b2e4}", "\u{c778}\u{c6a9}\u{bb38}", "\u{d56d}\u{baa9}", "\u{c5f4}"], "MalgunGothic"),
    ];
    for (locale, [heading, text, quote, item, column], _) in cases {
        let markdown = format!(
            "# {heading}\n\n{text} English 123 **{item}** *{quote}* `code x = 1`\n\n## {heading}\n\n- {item} 1\n- {item} 2\n\n1. {item}\n2. {item}\n\n> {quote}\n\n| {column} A | {column} B |\n| --- | --- |\n| {item} | 123 |\n\n```rust\nfn main() {{ let x = 1; }}\n```\n"
        );
        let opened = open_markdown_for_locale(markdown.into_bytes(), locale).unwrap();
        std::fs::write(docx.join(format!("{locale}.docx")), opened.source.save(&opened.presentation, SaveOptions::default()).unwrap()).unwrap();
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/corpus/office_truth_win.ps1");
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .args(["-Format", "docx", "-BesideOthers", "-TimeoutSec", "90", "-LockTimeoutSec", "1800", "-InDir"])
        .arg(&docx)
        .arg("-OutDir")
        .arg(&pdf)
        .status()
        .expect("powershell");
    assert!(status.success(), "Word opened the files");
    // The typefaces that stand in for one Word does not take as East Asian.
    const STAND_INS: [&str; 8] = ["SimSun", "NSimSun", "Mincho", "MSGothic", "Batang", "PMingLiU", "MingLiU", "Gulim"];
    let mut wrong = Vec::new();
    for (locale, _, want) in cases {
        let out = std::process::Command::new("pdffonts").arg(pdf.join(format!("{locale}.pdf"))).output().expect("pdffonts");
        let fonts = String::from_utf8_lossy(&out.stdout).into_owned();
        let names: Vec<&str> = fonts.lines().skip(2).filter_map(|l| l.split_whitespace().next()).map(|n| n.split_once('+').map_or(n, |(_, n)| n)).collect();
        if !names.iter().any(|n| n.starts_with(want)) || names.iter().any(|n| STAND_INS.iter().any(|s| n.contains(s))) {
            wrong.push(format!("{locale}: Word drew with {names:?}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
