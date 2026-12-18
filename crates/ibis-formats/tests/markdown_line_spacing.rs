// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Markdown default style line spacing (+25%, `w:line="300"` `w:lineRule="auto"`):
//! T01, T04, T05, T06, T07, T08, T09, T10 (T02 and T03 live in `ibis-office-app` scenarios
//! so they measure real `flow_layout` line advance on the main thread across Web & Print layout).

use ibis_doc_model::{Block, Command, Document, FlowAlign, FlowCommand, FlowDocument, FlowParagraph, LineHeight, ParaChange};
use ibis_formats::markdown::{
    export_presentation_to_markdown, import_markdown_to_docx_bytes, open_markdown,
    open_markdown_file, open_markdown_for_locale, open_markdown_with_base_dir,
};
use ibis_formats::{
    Kind, SaveOptions, blank_file, blank_file_for_locale, blank_markdown_file,
    blank_markdown_file_for_locale, open, read,
};

fn read_part(zip_bytes: &[u8], part: &str) -> String {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(zip_bytes.to_vec())).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name == part)
        .unwrap_or_else(|| panic!("missing part {part}"));
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

fn collect_all_paragraphs<'a>(blocks: &'a [Block], out: &mut Vec<&'a FlowParagraph>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.push(p),
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_all_paragraphs(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn all_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    let mut out = Vec::new();
    collect_all_paragraphs(&doc.body, &mut out);
    out
}

/// T01: `blank_markdown_file()` (`ja`) and `blank_markdown_file_for_locale` across
/// `en`, `zh-Hans`, `zh-Hant`, `ko`, `ar`, `pl` emit `w:line="300"` + `w:lineRule="auto"`
/// in `word/styles.xml`, and `open_markdown_for_locale` resolves normal paragraphs to `Auto(300)`.
#[test]
fn md_line_spacing_t01_blank_template_and_locales() {
    let ja_default = blank_markdown_file().unwrap();
    let ja_locale = blank_markdown_file_for_locale("ja").unwrap();
    assert_eq!(ja_default, ja_locale);

    for locale in ["ja", "en", "zh-Hans", "zh-Hant", "ko", "ar", "pl"] {
        let bytes = blank_markdown_file_for_locale(locale).unwrap();
        let styles = read_part(&bytes, "word/styles.xml");
        assert!(
            styles.contains(r#"<w:spacing w:before="100" w:after="100" w:line="300" w:lineRule="auto"/>"#),
            "{locale}: word/styles.xml must declare 100/100/300/auto spacing (K0270 + K0272): {styles}"
        );

        let opened = open_markdown_for_locale(b"Hello Markdown paragraph.\n".to_vec(), locale).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        let paras = all_paragraphs(doc);
        assert!(!paras.is_empty(), "{locale}: expected paragraph");
        assert_eq!(
            paras[0].line,
            LineHeight::Auto(300),
            "{locale}: normal paragraph must resolve to LineHeight::Auto(300)"
        );
    }
}

/// T04: Headings H1-H3, unordered/ordered/loose lists, continuation paragraphs, blockquotes,
/// and Markdown table cells all inherit `LineHeight::Auto(300)` from Normal.
#[test]
fn md_line_spacing_t04_inherited_blocks() {
    let md = "\
# Heading One

## Heading Two

### Heading Three

- Bullet A
- Bullet B

1. Ordered 1
2. Ordered 2

- Loose item 1

  Continuation paragraph inside loose list.

- Loose item 2

> Quoted paragraph line.

| Col A | Col B |
| --- | --- |
| Cell 1 | Cell 2 |
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    let paras = all_paragraphs(doc);
    assert!(paras.len() >= 13, "expected all block types, got {}", paras.len());
    for p in &paras {
        assert_eq!(
            p.line,
            LineHeight::Auto(300),
            "paragraph {:?} must inherit LineHeight::Auto(300), got {:?}",
            p.text(),
            p.line
        );
    }
    // Explicitly verify each block category was present.
    let texts: Vec<String> = paras.iter().map(|p| p.text()).collect();
    for expected in [
        "Heading One",
        "Heading Two",
        "Heading Three",
        "Bullet A",
        "Ordered 1",
        "Loose item 1",
        "Continuation paragraph inside loose list.",
        "Quoted paragraph line.",
        "Col A",
        "Cell 1",
    ] {
        assert!(
            texts.iter().any(|t| t.contains(expected)),
            "missing expected block text {expected:?} in {texts:?}"
        );
    }
}

/// T05: Explicit frontmatter `paragraph_spacing` (`relaxed`, `double`, `default`) and
/// per-paragraph `{docx-spacing=0;0;exact=300}` override the Markdown 1.25x default.
#[test]
fn md_line_spacing_t05_explicit_overrides() {
    for (preset, expected) in [
        ("relaxed", LineHeight::Auto(360)),
        ("double", LineHeight::Auto(480)),
        ("default", LineHeight::Auto(240)),
    ] {
        let md = format!("---\nparagraph_spacing: {preset}\n---\n\nBody paragraph.\n");
        let opened = open_markdown(md.into_bytes()).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        let paras = all_paragraphs(doc);
        assert_eq!(
            paras[0].line, expected,
            "frontmatter paragraph_spacing={preset} must resolve to {expected:?}"
        );
    }

    let md_exact = "Exact spaced paragraph. {docx-spacing=0;0;exact=300}\n\nDefault paragraph.\n";
    let opened = open_markdown(md_exact.as_bytes().to_vec()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    let paras = all_paragraphs(doc);
    assert_eq!(paras.len(), 2);
    assert_eq!(paras[0].line, LineHeight::Exact(300 * 635));
    assert_eq!(paras[1].line, LineHeight::Auto(300));
}

/// T06: Fenced code blocks retain `LineHeight::Auto(276)` while surrounding paragraphs use `Auto(300)`.
#[test]
fn md_line_spacing_t06_code_block_preserved() {
    let md = "Before code.\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\nAfter code.\n";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    let paras = all_paragraphs(doc);
    let before = paras.iter().find(|p| p.text().contains("Before code.")).expect("before");
    let code = paras.iter().find(|p| p.text().contains("fn main()")).expect("code");
    let after = paras.iter().find(|p| p.text().contains("After code.")).expect("after");
    assert_eq!(before.line, LineHeight::Auto(300));
    assert_eq!(code.line, LineHeight::Auto(276));
    assert_eq!(after.line, LineHeight::Auto(300));
}

/// T07: Non-regression: (1) normal blank DOCX stays `Auto(240)` with no `w:spacing` across locales;
/// (2) Markdown keeps left align, font, size, margins, RTL, and `docGrid` intact.
#[test]
fn md_line_spacing_t07_non_regression_blank_docx_and_md_attrs() {
    // (1) Normal blank DOCX unchanged.
    assert_eq!(blank_file(Kind::Document).unwrap(), blank_file_for_locale(Kind::Document, "ja").unwrap());
    for locale in ["ja", "en", "ar", "zh-Hans", "ko"] {
        let bytes = blank_file_for_locale(Kind::Document, locale).unwrap();
        let styles = read_part(&bytes, "word/styles.xml");
        assert!(
            !styles.contains("w:spacing"),
            "{locale}: normal blank DOCX must not emit w:spacing in word/styles.xml: {styles}"
        );
        let opened = open(bytes).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        assert_eq!(all_paragraphs(doc)[0].line, LineHeight::Auto(240), "{locale}: normal blank DOCX must stay Auto(240)");
    }

    // (2) Markdown attributes preserved (K0273: OS-standard sans-serif / gothic default fonts).
    let ja_fonts = ibis_formats::markdown_default_fonts("ja", ibis_formats::TargetOs::current());
    let ja_md = blank_markdown_file_for_locale("ja").unwrap();
    let ja_doc_xml = read_part(&ja_md, "word/document.xml");
    let ja_styles = read_part(&ja_md, "word/styles.xml");
    assert!(ja_doc_xml.contains(r#"<w:docGrid w:type="lines" w:linePitch="360"/>"#), "ja docGrid preserved");
    assert!(ja_doc_xml.contains(r#"w:top="1985" w:right="1701" w:bottom="1701" w:left="1701""#));
    assert!(
        ja_styles.contains(&format!(r#"w:ascii="{}""#, ja_fonts.latin))
            && ja_styles.contains(&format!(r#"w:eastAsia="{}""#, ja_fonts.east_asia))
            && ja_styles.contains(r#"<w:sz w:val="21"/>"#)
    );
    assert!(!ja_styles.contains(r#"w:jc w:val="both""#), "Markdown Normal must remain left aligned");

    let opened_ja = open_markdown_for_locale(b"Sample text.\n".to_vec(), "ja").unwrap();
    assert_eq!(all_paragraphs(opened_ja.presentation.flow.as_ref().unwrap())[0].align, FlowAlign::Left);

    let ar_fonts = ibis_formats::markdown_default_fonts("ar", ibis_formats::TargetOs::current());
    let ar_md = blank_markdown_file_for_locale("ar").unwrap();
    let ar_styles = read_part(&ar_md, "word/styles.xml");
    let ar_doc_xml = read_part(&ar_md, "word/document.xml");
    assert!(ar_styles.contains("<w:bidi/>"), "ar Markdown keeps RTL");
    assert!(
        ar_styles.contains(&format!(r#"w:ascii="{}""#, ar_fonts.latin))
            && ar_styles.contains(&format!(r#"w:cs="{}""#, ar_fonts.cs))
            && ar_styles.contains(r#"<w:sz w:val="22"/>"#)
    );
    assert!(!ar_doc_xml.contains("w:docGrid"), "ar Markdown has no docGrid");
}

/// T08: `source.is_blank_package() == true` across `ja`/`en`/`ar`, and `write_markdown`
/// does not emit spurious `paragraph_spacing:` or `docx-spacing=`.
#[test]
fn md_line_spacing_t08_blank_package_and_clean_write_back() {
    for locale in ["ja", "en", "ar"] {
        let opened = open_markdown_for_locale(b"# Title\n\nFirst paragraph.\n\nSecond paragraph.\n".to_vec(), locale).unwrap();
        assert!(
            opened.source.is_blank_package(),
            "{locale}: Markdown opened source must still be recognized as blank package"
        );
        let written = export_presentation_to_markdown(&opened.presentation).unwrap();
        assert!(!written.contains("paragraph_spacing:"), "{locale}: unexpected paragraph_spacing in {written}");
        assert!(!written.contains("docx-spacing="), "{locale}: unexpected docx-spacing in {written}");
    }
}

/// T09: Saving Markdown to `.docx` and reopening preserves `Auto(300)` in `Normal`;
/// `FlowCommand::SetParaFormat` -> `undo` restores `Auto(300)` -> `redo` reapplies the override.
#[test]
fn md_line_spacing_t09_docx_roundtrip_and_undo_redo() {
    let opened = open_markdown(b"Paragraph for save and undo.\n".to_vec()).unwrap();
    let saved_docx = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    let reloaded = read(&saved_docx).unwrap();
    let rflow = reloaded.flow.as_ref().unwrap();
    assert_eq!(all_paragraphs(rflow)[0].line, LineHeight::Auto(300));
    let normal_id = rflow.styles.default_paragraph.as_ref().expect("default Normal style");
    assert_eq!(rflow.styles.styles[normal_id].para.line, Some(LineHeight::Auto(300)));

    let mut document = Document::new(opened.presentation.clone());
    let para_id = all_paragraphs(document.presentation().flow.as_ref().unwrap())[0].id;
    document
        .execute(vec![Command::Flow(FlowCommand::SetParagraphFormat {
            first: para_id,
            last: para_id,
            change: ParaChange::LineSpacing(LineHeight::Auto(360)),
        })])
        .unwrap();
    assert_eq!(all_paragraphs(document.presentation().flow.as_ref().unwrap())[0].line, LineHeight::Auto(360));

    assert!(document.undo());
    assert_eq!(all_paragraphs(document.presentation().flow.as_ref().unwrap())[0].line, LineHeight::Auto(300));

    assert!(document.redo());
    assert_eq!(all_paragraphs(document.presentation().flow.as_ref().unwrap())[0].line, LineHeight::Auto(360));
}

/// T10: Edge cases (empty, BOM-only, single line, >100 lines) and all public Markdown entry points.
#[test]
fn md_line_spacing_t10_edges_and_all_entry_points() {
    // Empty and BOM-only
    for input in ["", "\u{feff}"] {
        let opened = open_markdown(input.as_bytes().to_vec()).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        for p in all_paragraphs(doc) {
            assert_eq!(p.line, LineHeight::Auto(300), "input {input:?}");
        }
    }

    // Single line and >100 lines
    let single = open_markdown(b"Single line".to_vec()).unwrap();
    assert_eq!(all_paragraphs(single.presentation.flow.as_ref().unwrap())[0].line, LineHeight::Auto(300));

    let long_md: String = (1..=120).map(|i| format!("Paragraph {i} body line.\n\n")).collect();
    let opened_long = open_markdown(long_md.as_bytes().to_vec()).unwrap();
    let long_paras = all_paragraphs(opened_long.presentation.flow.as_ref().unwrap());
    assert_eq!(long_paras.len(), 120);
    assert!(long_paras.iter().all(|p| p.line == LineHeight::Auto(300)));

    // All entry points
    let sample = b"Entry point check paragraph.\n";
    let e1 = open_markdown(sample.to_vec()).unwrap();
    let e2 = open_markdown_with_base_dir(sample.to_vec(), None).unwrap();
    let e3 = open_markdown_file(sample.to_vec(), None).unwrap();
    let docx_bytes = import_markdown_to_docx_bytes(sample).unwrap();
    let e4 = open(docx_bytes).unwrap();
    for (name, opened) in [
        ("open_markdown", e1),
        ("open_markdown_with_base_dir", e2),
        ("open_markdown_file", e3),
        ("import_markdown_to_docx_bytes", e4),
    ] {
        let paras = all_paragraphs(opened.presentation.flow.as_ref().unwrap());
        assert_eq!(paras[0].line, LineHeight::Auto(300), "{name}: must resolve to Auto(300)");
    }
}
