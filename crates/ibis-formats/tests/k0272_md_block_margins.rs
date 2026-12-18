// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0272 model & round-trip tests (`tasks/doc/test-design/K0272-md-paragraph-block-margins.md`):
//! T01 (template & 7 locales + blank DOCX non-regression), T06 (GFM & HTML table cell zero
//! before/after + line spacing inheritance), T10 (frontmatter `paragraph_spacing` & `{docx-spacing=...}`
//! overrides), T11 (`is_blank_package` & unedited Markdown export cleanliness), T12 (`.docx` save/reload
//! & `FlowCommand::SetParagraphFormat` Undo/Redo), T13 (all 5 public Markdown entry points & edge cases).

use ibis_doc_model::{
    Block, Command, Document, EMU_PER_POINT, FlowCommand, FlowDocument, FlowParagraph, LineHeight,
    ParaChange,
};
use ibis_formats::markdown::{
    export_presentation_to_markdown, import_markdown_to_docx_bytes, open_markdown,
    open_markdown_file, open_markdown_for_locale, open_markdown_with_base_dir,
};
use ibis_formats::{
    Kind, SaveOptions, blank_file, blank_file_for_locale, blank_markdown_file,
    blank_markdown_file_for_locale, open, read,
};

const EXPECTED_SPACE_EMU: i64 = 5 * EMU_PER_POINT;

fn read_part(zip_bytes: &[u8], part: &str) -> String {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(zip_bytes.to_vec())).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name == part)
        .unwrap_or_else(|| panic!("missing part {part}"));
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

fn first_body_paragraph(doc: &FlowDocument) -> &FlowParagraph {
    doc.body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .expect("expected body paragraph")
}

fn collect_table_paragraphs<'a>(doc: &'a FlowDocument) -> Vec<&'a FlowParagraph> {
    let mut out = Vec::new();
    for b in &doc.body {
        if let Block::Table(t) = b {
            for row in &t.rows {
                for cell in &row.cells {
                    for cb in &cell.blocks {
                        if let Block::Paragraph(p) = cb {
                            out.push(p);
                        }
                    }
                }
            }
        }
    }
    out
}

/// T01 (R01): `blank_markdown_file()` and `blank_markdown_file_for_locale` across all 7 locales
/// emit `w:before="100" w:after="100" w:line="300" w:lineRule="auto"`, resolve Normal paragraphs
/// to `5.0 pt / 5.0 pt / Auto(300)`, and leave normal blank DOCX completely unchanged (`0/0/Auto(240)`).
#[test]
fn k0272_t01_blank_template_locales_and_docx_non_regression() {
    assert_eq!(blank_markdown_file().unwrap(), blank_markdown_file_for_locale("ja").unwrap());

    for locale in ["ja", "en", "zh-Hans", "zh-Hant", "ko", "ar", "pl"] {
        let md_bytes = blank_markdown_file_for_locale(locale).unwrap();
        let md_styles = read_part(&md_bytes, "word/styles.xml");
        assert!(
            md_styles.contains(r#"<w:spacing w:before="100" w:after="100" w:line="300" w:lineRule="auto"/>"#),
            "T01 {locale}: markdown styles.xml missing expected w:spacing: {md_styles}"
        );

        let opened = open_markdown_for_locale(b"Paragraph one.\n\nParagraph two.\n".to_vec(), locale).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        let p = first_body_paragraph(doc);
        assert_eq!(p.space_before, EXPECTED_SPACE_EMU, "T01 {locale}: space_before == 5 pt");
        assert_eq!(p.space_after, EXPECTED_SPACE_EMU, "T01 {locale}: space_after == 5 pt");
        assert_eq!(p.line, LineHeight::Auto(300), "T01 {locale}: line == Auto(300)");

        // Normal blank DOCX must NOT carry Markdown spacing.
        let docx_bytes = blank_file_for_locale(Kind::Document, locale).unwrap();
        let docx_styles = read_part(&docx_bytes, "word/styles.xml");
        assert!(
            !docx_styles.contains("<w:spacing"),
            "T01 {locale}: normal blank DOCX must not emit w:spacing: {docx_styles}"
        );
        let opened_docx = open(docx_bytes).unwrap();
        let docx_p = first_body_paragraph(opened_docx.presentation.flow.as_ref().unwrap());
        assert_eq!(docx_p.space_before, 0, "T01 {locale}: normal DOCX space_before == 0");
        assert_eq!(docx_p.space_after, 0, "T01 {locale}: normal DOCX space_after == 0");
        assert_eq!(docx_p.line, LineHeight::Auto(240), "T01 {locale}: normal DOCX line == Auto(240)");
    }

    let default_docx = blank_file(Kind::Document).unwrap();
    assert!(!read_part(&default_docx, "word/styles.xml").contains("<w:spacing"));
}

/// T06 (R04): GFM pipe table cells and HTML `<table>` cells (including caption and rowspan continuation
/// cells) resolve to `space_before == 0`, `space_after == 0`, and inherit `LineHeight::Auto(300)`.
/// Form-template `<!-- docx-p:... -->` direct spacing still overrides the zero default.
#[test]
fn k0272_t06_table_cells_zero_before_after_and_inherit_line_height() {
    let md = "\
Before GFM.

| H1 | H2 |
| --- | --- |
| A | B |
| C | D |

Before HTML.

<table>
<caption>Summary</caption>
<tr><th rowspan=\"2\">Span</th><th>Val</th></tr>
<tr><td>100</td></tr>
</table>

After HTML.
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    let cell_paras = collect_table_paragraphs(doc);
    assert!(cell_paras.len() >= 10, "T06: expected GFM + HTML table cell paragraphs, got {}", cell_paras.len());
    for p in cell_paras {
        assert_eq!(p.space_before, 0, "T06: table cell {:?} space_before must be 0", p.text());
        assert_eq!(p.space_after, 0, "T06: table cell {:?} space_after must be 0", p.text());
        assert_eq!(p.line, LineHeight::Auto(300), "T06: table cell {:?} must inherit Auto(300)", p.text());
    }

    // Form-template explicit `<!-- docx-p:align;before;after;line;size -->` inside a cell overrides 0/0.
    let form_md = "\
| <!-- docx-p:left;40;60;auto=240;210 --> Cell |
| --- |
| Plain |
";
    let opened_form = open_markdown(form_md.as_bytes().to_vec()).unwrap();
    let form_cells = collect_table_paragraphs(opened_form.presentation.flow.as_ref().unwrap());
    assert_eq!(form_cells[0].space_before, 40 * 635, "T06: explicit form cell before preserved");
    assert_eq!(form_cells[0].space_after, 60 * 635, "T06: explicit form cell after preserved");
    assert_eq!(form_cells[1].space_before, 0, "T06: plain cell before stays 0");
    assert_eq!(form_cells[1].space_after, 0, "T06: plain cell after stays 0");
}

/// T06 (R04): a table inserted in a Markdown text has the same cells as one read from it (a text with no table included); one inserted in a Word
/// document takes no Markdown style.
#[test]
fn k0272_t06b_an_inserted_table_has_the_cells_of_a_read_one() {
    let insert = |presentation: &ibis_doc_model::Presentation| {
        let mut document = Document::new(presentation.clone());
        let at = ibis_doc_model::FlowPos::new(first_body_paragraph(presentation.flow.as_ref().unwrap()).id, 0);
        document.execute(vec![Command::Flow(FlowCommand::InsertTable { at, rows: 2, columns: 2, width: 300 * EMU_PER_POINT })]).unwrap();
        document.presentation().clone()
    };
    let md = insert(&open_markdown(b"Only a paragraph.\n".to_vec()).unwrap().presentation);
    let cells = collect_table_paragraphs(md.flow.as_ref().unwrap());
    assert_eq!(cells.len(), 4);
    for p in cells {
        assert_eq!((p.space_before, p.space_after, p.line), (0, 0, LineHeight::Auto(300)), "T06b: inserted cell");
    }
    let docx = insert(&open(blank_file(Kind::Document).unwrap()).unwrap().presentation);
    for p in collect_table_paragraphs(docx.flow.as_ref().unwrap()) {
        assert_eq!(p.style, None, "T06b: a Word document's inserted cell has no style of its own");
    }
}

/// T08b: A paragraph made a list item on the screen (`ParaChange::List`) takes the same style as the items of a list that was read, gives it back when the list is
/// taken away, and is written the same; a Word document's paragraph keeps its own style.
#[test]
fn k0272_t08b_a_paragraph_made_an_item_is_one_of_a_tight_list() {
    let made = |presentation: &ibis_doc_model::Presentation| {
        let mut document = Document::new(presentation.clone());
        let flow = presentation.flow.as_ref().unwrap();
        let ids: Vec<u32> = flow.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).collect();
        let (first, last) = (ids[0], *ids.last().unwrap());
        let (numbering, num_id) = flow.styles.numbering.with_new_list(true);
        document
            .execute(vec![
                Command::Flow(FlowCommand::SetNumbering { numbering }),
                Command::Flow(FlowCommand::SetParagraphFormat { first, last, change: ParaChange::List(Some(num_id)) }),
            ])
            .unwrap();
        (document, first, last)
    };
    let paras = |d: &Document| -> Vec<FlowParagraph> {
        d.presentation().flow.as_ref().unwrap().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None }).collect()
    };
    let opened = open_markdown(b"one\n\ntwo\n".to_vec()).unwrap();
    let before = paras(&Document::new(opened.presentation.clone()));
    let (mut document, first, last) = made(&opened.presentation);
    let read_items = paras(&Document::new(open_markdown(b"- one\n- two\n".to_vec()).unwrap().presentation));
    for (p, read) in paras(&document).iter().zip(&read_items) {
        assert!(p.contextual_spacing, "T08b: no space between the items");
        assert_eq!((&p.style, p.contextual_spacing, p.space_before, p.space_after), (&read.style, read.contextual_spacing, read.space_before, read.space_after), "T08b: as an item that was read");
    }
    document.execute(vec![Command::Flow(FlowCommand::SetParagraphFormat { first, last, change: ParaChange::List(None) })]).unwrap();
    for (p, was) in paras(&document).iter().zip(&before) {
        assert_eq!((&p.style, p.contextual_spacing, p.space_before, p.space_after), (&was.style, was.contextual_spacing, was.space_before, was.space_after), "T08b: a paragraph again");
    }
    let (word, _, _) = made(&open(blank_file(Kind::Document).unwrap()).unwrap().presentation);
    for p in paras(&word) {
        assert_eq!(p.style, None, "T08b: a Word document's item has no style of its own");
    }
}

/// T10 (R07): Frontmatter `paragraph_spacing` presets (`no_space`, `default`, `compact`, `tight`,
/// `open`, `relaxed`, `double`) and per-paragraph `{docx-spacing=0;0;exact=300}` override the
/// Markdown Normal defaults (`5 pt / 5 pt / Auto(300)`).
#[test]
fn k0272_t10_frontmatter_and_direct_docx_spacing_overrides() {
    let cases = [
        ("no_space", 0, 0, LineHeight::Auto(240)),
        ("default", 0, 0, LineHeight::Auto(240)),
        ("compact", 0, 4 * EMU_PER_POINT, LineHeight::Auto(240)),
        ("tight", 0, 6 * EMU_PER_POINT, LineHeight::Auto(276)),
        ("open", 0, 10 * EMU_PER_POINT, LineHeight::Auto(276)),
        ("relaxed", 0, 6 * EMU_PER_POINT, LineHeight::Auto(360)),
        ("double", 0, 8 * EMU_PER_POINT, LineHeight::Auto(480)),
    ];
    for (name, exp_before, exp_after, exp_line) in cases {
        let md = format!("---\nparagraph_spacing: {name}\n---\n\nBody paragraph.\n");
        let opened = open_markdown(md.into_bytes()).unwrap();
        let p = first_body_paragraph(opened.presentation.flow.as_ref().unwrap());
        assert_eq!(p.space_before, exp_before, "T10 {name}: space_before");
        assert_eq!(p.space_after, exp_after, "T10 {name}: space_after");
        assert_eq!(p.line, exp_line, "T10 {name}: line");
    }

    let md_attr = "Custom spacing paragraph. {docx-spacing=0;0;exact=300}\n\nNormal paragraph.\n";
    let opened = open_markdown(md_attr.as_bytes().to_vec()).unwrap();
    let doc = opened.presentation.flow.as_ref().unwrap();
    let paras: Vec<&FlowParagraph> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(paras[0].space_before, 0, "T10 attr: before overridden to 0");
    assert_eq!(paras[0].space_after, 0, "T10 attr: after overridden to 0");
    assert_eq!(paras[0].line, LineHeight::Exact(300 * 635), "T10 attr: exact=300");
    assert_eq!(paras[1].space_before, EXPECTED_SPACE_EMU, "T10 attr: neighbor keeps default 5 pt");
    assert_eq!(paras[1].space_after, EXPECTED_SPACE_EMU, "T10 attr: neighbor keeps default 5 pt");
}

/// T11 (R08): `source.is_blank_package() == true`, unedited `export_presentation_to_markdown`
/// leaks none of `paragraph_spacing:`, `docx-spacing=`, `<!-- docx-p:`, and keeps tight lists tight.
#[test]
fn k0272_t11_blank_package_and_clean_markdown_roundtrip() {
    let png_data_uri = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let md = format!(
        "\
First paragraph.

| Col A | Col B |
| --- | --- |
| 1 | 2 |

![Pixel]({png_data_uri})

- Tight one
- Tight two
- Tight three

- Loose alpha

- Loose beta

Final paragraph.
"
    );
    let opened = open_markdown(md.into_bytes()).unwrap();
    assert!(opened.source.is_blank_package(), "T11: Markdown source must remain is_blank_package() == true");

    let exported = export_presentation_to_markdown(&opened.presentation).unwrap();
    assert!(!exported.contains("paragraph_spacing:"), "T11: must not leak paragraph_spacing: {exported}");
    assert!(!exported.contains("docx-spacing="), "T11: must not leak docx-spacing=: {exported}");
    assert!(!exported.contains("<!-- docx-p:"), "T11: must not leak <!-- docx-p:: {exported}");
    assert!(
        exported.contains("- Tight one\n- Tight two\n- Tight three\n"),
        "T11: tight list must stay tight without blank lines between items:\n{exported}"
    );
    assert!(
        exported.contains("- Loose alpha\n\n- Loose beta\n"),
        "T11: loose list must stay loose with blank line between items:\n{exported}"
    );
}

/// T12 (R08): `.docx` save -> reload preserves `Normal` (`5 pt / 5 pt / Auto(300)`),
/// `MarkdownTableCell` (`0 / 0 / Auto(300)`), and `MarkdownListItem` (`contextual_spacing == true`);
/// `FlowCommand::SetParagraphFormat` -> Undo -> Redo round-trips cleanly.
#[test]
fn k0272_t12_docx_save_reload_and_set_paragraph_format_undo_redo() {
    let md = "\
Paragraph one.

| H |
| --- |
| V |

- Tight A
- Tight B
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let saved_docx = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    let reloaded = read(&saved_docx).unwrap();
    let rdoc = reloaded.flow.as_ref().unwrap();

    let p0 = first_body_paragraph(rdoc);
    assert_eq!(p0.space_before, EXPECTED_SPACE_EMU, "T12: reloaded Normal before == 5 pt");
    assert_eq!(p0.space_after, EXPECTED_SPACE_EMU, "T12: reloaded Normal after == 5 pt");
    assert_eq!(p0.line, LineHeight::Auto(300), "T12: reloaded Normal line == Auto(300)");

    let cells = collect_table_paragraphs(rdoc);
    for c in cells {
        assert_eq!(c.space_before, 0, "T12: reloaded table cell before == 0");
        assert_eq!(c.space_after, 0, "T12: reloaded table cell after == 0");
        assert_eq!(c.line, LineHeight::Auto(300), "T12: reloaded table cell line == Auto(300)");
    }

    let list_paras: Vec<&FlowParagraph> = rdoc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) if p.list.is_some() => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(list_paras.len(), 2, "T12: 2 tight list items after reload");
    for lp in list_paras {
        assert!(lp.contextual_spacing, "T12: reloaded tight list item keeps contextual_spacing");
    }

    // Undo/Redo of SpaceBefore + SpaceAfter edits on paragraph 0.
    let mut document = Document::new(opened.presentation.clone());
    let pid = first_body_paragraph(document.presentation().flow.as_ref().unwrap()).id;
    document
        .execute(vec![
            Command::Flow(FlowCommand::SetParagraphFormat {
                first: pid,
                last: pid,
                change: ParaChange::SpaceBefore(12 * EMU_PER_POINT),
            }),
            Command::Flow(FlowCommand::SetParagraphFormat {
                first: pid,
                last: pid,
                change: ParaChange::SpaceAfter(14 * EMU_PER_POINT),
            }),
        ])
        .unwrap();
    let edited = first_body_paragraph(document.presentation().flow.as_ref().unwrap());
    assert_eq!(edited.space_before, 12 * EMU_PER_POINT);
    assert_eq!(edited.space_after, 14 * EMU_PER_POINT);

    document.undo();
    let undone = first_body_paragraph(document.presentation().flow.as_ref().unwrap());
    assert_eq!(undone.space_before, EXPECTED_SPACE_EMU, "T12: undo restores 5 pt before");
    assert_eq!(undone.space_after, EXPECTED_SPACE_EMU, "T12: undo restores 5 pt after");

    document.redo();
    let redone = first_body_paragraph(document.presentation().flow.as_ref().unwrap());
    assert_eq!(redone.space_before, 12 * EMU_PER_POINT, "T12: redo reapplies 12 pt before");
    assert_eq!(redone.space_after, 14 * EMU_PER_POINT, "T12: redo reapplies 14 pt after");
}

/// T13 (R09): All 5 public Markdown entry points and boundary inputs (empty, BOM-only, 1 line, 120 paragraphs).
#[test]
fn k0272_t13_all_entrypoints_and_edge_cases() {
    let sample = b"Entry test paragraph.\n";
    let check_flow = |label: &str, doc: &FlowDocument| {
        let p = first_body_paragraph(doc);
        assert_eq!(p.space_before, EXPECTED_SPACE_EMU, "T13 {label}: before == 5 pt");
        assert_eq!(p.space_after, EXPECTED_SPACE_EMU, "T13 {label}: after == 5 pt");
        assert_eq!(p.line, LineHeight::Auto(300), "T13 {label}: line == Auto(300)");
    };

    check_flow("open_markdown", open_markdown(sample.to_vec()).unwrap().presentation.flow.as_ref().unwrap());
    check_flow(
        "open_markdown_for_locale",
        open_markdown_for_locale(sample.to_vec(), "en").unwrap().presentation.flow.as_ref().unwrap(),
    );
    check_flow(
        "open_markdown_with_base_dir",
        open_markdown_with_base_dir(sample.to_vec(), None).unwrap().presentation.flow.as_ref().unwrap(),
    );

    let from_file = open_markdown_file(sample.to_vec(), None).unwrap();
    check_flow("open_markdown_file", from_file.presentation.flow.as_ref().unwrap());

    let docx_bytes = import_markdown_to_docx_bytes(sample).unwrap();
    let imported = read(&docx_bytes).unwrap();
    check_flow("import_markdown_to_docx_bytes", imported.flow.as_ref().unwrap());

    // Edge cases: empty, BOM-only, 1 line, 120 paragraphs.
    for (label, data) in [
        ("empty", Vec::<u8>::new()),
        ("bom_only", b"\xEF\xBB\xBF".to_vec()),
        ("single_line", b"Only one line.".to_vec()),
    ] {
        let opened = open_markdown(data).unwrap();
        let doc = opened.presentation.flow.as_ref().unwrap();
        if let Some(p) = doc.body.iter().find_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        }) {
            assert_eq!(p.space_before, EXPECTED_SPACE_EMU, "T13 {label}: before");
            assert_eq!(p.space_after, EXPECTED_SPACE_EMU, "T13 {label}: after");
            assert_eq!(p.line, LineHeight::Auto(300), "T13 {label}: line");
        }
    }

    let many = (1..=120).map(|i| format!("Paragraph number {i}.")).collect::<Vec<_>>().join("\n\n");
    let opened_many = open_markdown(many.into_bytes()).unwrap();
    let many_paras: Vec<&FlowParagraph> = opened_many
        .presentation
        .flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(many_paras.len(), 120);
    for (idx, p) in many_paras.iter().enumerate() {
        assert_eq!(p.space_before, EXPECTED_SPACE_EMU, "T13 120-para #{idx}: before");
        assert_eq!(p.space_after, EXPECTED_SPACE_EMU, "T13 120-para #{idx}: after");
    }
}
