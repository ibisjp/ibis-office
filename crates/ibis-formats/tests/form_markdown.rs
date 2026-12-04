// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// The `{{form:ID}}` design is masanork's (ibis-office commits d673334b and 65049d55, contributed under the ibisOffice CLA).
//! #270: a DOCX form template as Markdown: each field is `{{form:ID}}`, and the Markdown makes the same fields again.
use ibis_formats::markdown::{export_docx_to_markdown, import_markdown_to_docx_bytes};
use ibis_formats::{form_data, form_template, read_docx};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TEMPLATE: &[u8] = include_bytes!("../../../test/fixtures/docx-form/elementary-school-template.docx");

fn text_of(bytes: &[u8]) -> String {
    fn walk(blocks: &[ibis_doc_model::Block], out: &mut Vec<String>) {
        for b in blocks {
            match b {
                ibis_doc_model::Block::Paragraph(p) => out.push(p.text()),
                ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, out)),
            }
        }
    }
    let mut texts = Vec::new();
    walk(&read_docx(bytes).unwrap().flow.unwrap().body, &mut texts);
    texts.join("\n")
}

/// M1: the fields of a DOCX template are `{{form:ID}}` in its Markdown, and the Markdown makes the same fields (the same IDs, as many times).
#[test]
fn the_fields_go_through_markdown_and_come_back() {
    let markdown = export_docx_to_markdown(TEMPLATE).unwrap();
    let counts = form_template::inspect(TEMPLATE).unwrap();
    assert!(!counts.is_empty());
    for id in counts.keys() {
        assert!(markdown.contains(&format!("{{{{form:{id}}}}}")), "{id} in the Markdown");
    }
    let rebuilt = import_markdown_to_docx_bytes(markdown.as_bytes()).unwrap();
    assert_eq!(form_template::inspect(&rebuilt).unwrap(), counts);
    assert_eq!(form_template::inspect_markdown(markdown.as_bytes()).unwrap(), counts);
}

/// M2: a literal `{{form:x}}` in the text is not a field; it stays text through the Markdown.
#[test]
fn a_literal_marker_stays_text() {
    let md = r"Name: {{form:pupil.name}} and \{{form:literal}}.";
    let docx = import_markdown_to_docx_bytes(md.as_bytes()).unwrap();
    assert_eq!(form_template::inspect(&docx).unwrap().keys().collect::<Vec<_>>(), ["pupil.name"]);
    assert!(text_of(&docx).contains("{{form:literal}}"));
    let back = export_docx_to_markdown(&docx).unwrap();
    assert!(back.contains(r"\{{form:literal}}") && back.contains("{{form:pupil.name}}"), "{back}");
}

/// M3: a Markdown template with the digest of the Markdown in the definition is filled directly and gives the DOCX of the DOCX template; a changed Markdown is refused.
#[test]
fn a_markdown_template_is_filled_directly() {
    let markdown = export_docx_to_markdown(TEMPLATE).unwrap();
    let mut definition: Value = serde_json::from_str(include_str!("../../../test/fixtures/docx-form/form.json")).unwrap();
    let record: Value = serde_json::from_str(include_str!("../../../test/fixtures/docx-form/record.json")).unwrap();
    assert!(form_template::fill_markdown(markdown.as_bytes(), &definition, &record).is_err(), "no markdownTemplateSha256");
    definition["markdownTemplateSha256"] = json!(format!("{:x}", Sha256::digest(markdown.as_bytes())));
    let filled = form_template::fill_markdown(markdown.as_bytes(), &definition, &record).unwrap();
    let text = text_of(&filled);
    assert!(text.contains("平成31年4月2日"), "{text}");
    assert!(form_template::fill_markdown(format!("{markdown}\n").as_bytes(), &definition, &record).is_err(), "a changed Markdown");
    let _ = form_data::parse_structured("a: 1").unwrap();
}

const SCHOOL_RECORD: &[u8] = include_bytes!("../../../test/fixtures/docx-form/full-school-record/template.docx");

/// What a table of a document is laid out as: its column widths, alignment, and for each row its height and the anchor, the paragraphs' alignment, spacing and mark size of each cell.
fn tables(bytes: &[u8]) -> Vec<String> {
    let flow = read_docx(bytes).unwrap().flow.unwrap();
    flow.body
        .iter()
        .filter_map(|b| match b {
            ibis_doc_model::Block::Table(t) => Some(t),
            _ => None,
        })
        .map(|t| {
            let rows: Vec<String> = t
                .rows
                .iter()
                .map(|r| {
                    let cells: Vec<String> = r
                        .cells
                        .iter()
                        .map(|c| {
                            let paragraphs: Vec<String> = c
                                .blocks
                                .iter()
                                .filter_map(|b| match b {
                                    ibis_doc_model::Block::Paragraph(p) => Some(format!("{:?}/{}/{}/{:?}/{:?}", p.align, p.space_before, p.space_after, p.line, p.mark_format.size)),
                                    _ => None,
                                })
                                .collect();
                            format!("{:?}:{}", c.anchor, paragraphs.join(","))
                        })
                        .collect();
                    format!("{:?}|{}", r.height, cells.join(";"))
                })
                .collect();
            format!("{:?}/{:?}\n{}", t.columns, t.align, rows.join("\n"))
        })
        .collect()
}

/// M4 (#270): a detailed form (the fictional school record of masanork's fork: 12 tables, 372 fields in 388 places) goes through Markdown and keeps its fields and the layout
/// of its tables (column widths, row heights, anchors, the paragraphs' alignment, spacing and size), and the page grid and margins.
#[test]
fn a_detailed_form_keeps_its_layout_through_markdown() {
    let markdown = export_docx_to_markdown(SCHOOL_RECORD).unwrap();
    let counts = form_template::inspect(SCHOOL_RECORD).unwrap();
    assert_eq!((counts.len(), counts.values().sum::<usize>()), (372, 388));
    let rebuilt = import_markdown_to_docx_bytes(markdown.as_bytes()).unwrap();
    assert_eq!(form_template::inspect(&rebuilt).unwrap(), counts);
    let (before, after) = (tables(SCHOOL_RECORD), tables(&rebuilt));
    assert_eq!(before.len(), 12);
    assert_eq!(before.len(), after.len());
    for (n, (a, b)) in before.iter().zip(&after).enumerate() {
        assert_eq!(a, b, "table {n}");
    }
    let (a, b) = (read_docx(SCHOOL_RECORD).unwrap().flow.unwrap().page, read_docx(&rebuilt).unwrap().flow.unwrap().page);
    assert_eq!((a.top, a.right, a.bottom, a.left, a.doc_grid_type, a.line_pitch), (b.top, b.right, b.bottom, b.left, b.doc_grid_type, b.line_pitch));
}

/// M5: a document with no form field is written as before: no layout comment in its Markdown and no `docx-spacing`.
#[test]
fn a_document_without_fields_is_written_as_before() {
    let docx = import_markdown_to_docx_bytes("# Title\n\nA paragraph.\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n".as_bytes()).unwrap();
    let markdown = export_docx_to_markdown(&docx).unwrap();
    assert!(!markdown.contains("docx-") && !markdown.contains("page_grid"), "{markdown}");
    assert!(markdown.contains("| 1 | 2 |"), "{markdown}");
}
