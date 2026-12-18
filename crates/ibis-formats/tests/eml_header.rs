// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first table of an `.eml` (its header: Subject, From, To, Cc, Date), test design `tasks/doc/test-design/eml-header.md`: the tests of
//! the document read (b) and of the file saved (T09, T14, T17, T18 and the cells' lines). Where the table is drawn (T01–T08, T10–T12,
//! T18's coordinates) is in the scenarios of the document screen (`crates/ibis-office-docx/src/tests/scenario_eml_header.rs`).

use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowRunKind, FlowTable};
use ibis_formats::eml;
use ibis_formats::ibis_ooxml::SaveOptions;
use ibis_formats::test_files::part_text;

/// An `.eml` of the header lines `headers` and the plain text `body`.
fn mail(headers: &[(&str, &str)], body: &str) -> Vec<u8> {
    let mut text = String::new();
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n");
    text.push_str(body);
    text.into_bytes()
}

/// To of 30 people and Cc of 15 (`name <address>`, `, ` between them), as the mail of the request had many.
fn many(n: usize, domain: &str) -> String {
    (0..n).map(|i| format!("Person {i} <person{i}@{domain}>")).collect::<Vec<_>>().join(", ")
}

fn usual() -> Vec<u8> {
    mail(
        &[
            ("Subject", "Minutes of the meeting"),
            ("From", "Hata, Kasumi <k@example.com>"),
            ("To", "A <a@example.com>"),
            ("Cc", "B <b@example.com>"),
            ("Date", "Thu, 17 Dec 2026 13:45:08 +0900"),
        ],
        "Hello.\r\n",
    )
}

fn japanese() -> Vec<u8> {
    // RFC 2047 words: 会議の議事録 and 西村和成.
    mail(
        &[
            ("Subject", "=?UTF-8?B?5Lya6K2w44Gu6K2w5LqL6Yyy?="),
            ("From", "=?UTF-8?B?6KW/5p2R5ZKM5oiQ?= <n@example.jp>"),
            ("To", &many(30, "example.jp")),
            ("Cc", &many(15, "example.com")),
            ("Date", "Thu, 17 Dec 2026 13:45:08 +0900"),
        ],
        "本文。\r\n", // i18n-ok（試験のメールの文字）
    )
}

fn flow(data: &[u8]) -> FlowDocument {
    eml::open(data).expect("an eml").presentation.flow.as_deref().cloned().expect("a document")
}

fn header(doc: &FlowDocument) -> &FlowTable {
    match doc.body.first() {
        Some(Block::Table(t)) => t,
        other => panic!("the first block is the header's table: {other:?}"),
    }
}

fn text_of(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None }).collect::<String>(),
            Block::Table(t) => t.rows.iter().flat_map(|r| r.cells.iter()).map(|c| text_of(&c.blocks)).collect::<Vec<_>>().join("|"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The header's rows: its label and its value, as text.
fn rows(t: &FlowTable) -> Vec<(String, String)> {
    t.rows.iter().map(|r| (text_of(&r.cells[0].blocks), text_of(&r.cells[1].blocks))).collect()
}

/// R1 (the document read): a fixed table of all of the text's width, its grid the two columns in proportion.
fn spans_the_text(t: &FlowTable, what: &str) {
    assert_eq!(t.fixed_percent, Some(5000), "{what}: 100 % of the text's width");
    assert!(t.autofit.is_none(), "{what}: not fitted to its content");
    assert_eq!(t.columns.len(), 2, "{what}");
    assert!(t.columns[1] > t.columns[0], "{what}: the values' column is the wider (R2): {:?}", t.columns);
}

/// R3: every paragraph of the table is left aligned, its own alignment (the blank document's Normal justifies).
fn not_justified(t: &FlowTable, what: &str) {
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            for block in &cell.blocks {
                let Block::Paragraph(p) = block else { continue };
                assert_eq!(p.align, FlowAlign::Left, "{what}: row {r} cell {c}");
                assert_eq!(p.direct.align, Some(FlowAlign::Left), "{what}: row {r} cell {c} has it of its own");
            }
        }
    }
}

/// T09 (R3): the values' paragraphs are not justified (`both`, `distribute`), Latin and Japanese.
#[test]
fn eml_header_t09_value_alignment_is_not_justify() {
    for (what, data) in [("latin", usual()), ("japanese", japanese())] {
        let doc = flow(&data);
        let t = header(&doc);
        spans_the_text(t, what);
        not_justified(t, what);
    }
}

/// T14 (R6): saved as a docx and read again, the table is still 100 % of the text's width (`w:tblW` pct 5000, `w:tblLayout` fixed), its
/// columns in the same proportion, its paragraphs left aligned (`w:jc` left over the Normal's `both`), and its cells keep their lines.
#[test]
fn eml_header_t14_save_docx_reopen() {
    for (what, data) in [("latin", usual()), ("japanese", japanese())] {
        let opened = eml::open(&data).expect("an eml");
        let before = header(opened.presentation.flow.as_deref().unwrap()).clone();
        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("saved");
        let xml = part_text(&saved, "word/document.xml").expect("document.xml");
        let tbl = &xml[xml.find("<w:tbl>").expect("a table")..];
        assert!(tbl.contains(r#"<w:tblW w:w="5000" w:type="pct"/>"#), "{what}: {}", &tbl[..600.min(tbl.len())]);
        assert!(tbl.contains(r#"<w:tblLayout w:type="fixed"/>"#), "{what}");
        assert!(tbl.contains(r#"<w:jc w:val="left"/>"#), "{what}: the paragraphs' own alignment is written");
        assert!(tbl.contains("<w:tcBorders>"), "{what}: the cells' lines are written");
        // The grid is the two columns, and each cell is as wide as its column (K0280 (4): w:tblW, w:gridCol and w:tcW agree).
        let tbl = &tbl[..tbl.find("</w:tbl>").unwrap()];
        let numbers = |tag: &str| -> Vec<i64> {
            tbl.match_indices(tag).map(|(i, _)| { let rest = &tbl[i + tag.len()..]; rest[..rest.find('"').unwrap()].parse().unwrap() }).collect()
        };
        let grid = numbers(r#"<w:gridCol w:w=""#);
        assert_eq!(grid, before.columns.iter().map(|c| c / 635).collect::<Vec<_>>(), "{what}");
        let widths = numbers(r#"<w:tcW w:w=""#);
        assert_eq!(widths.len(), 2 * before.rows.len(), "{what}");
        for (k, w) in widths.iter().enumerate() {
            assert_eq!(*w, grid[k % 2], "{what}: cell {k}");
        }
        let doc = ibis_formats::read(&saved).expect("read again");
        let t = header(doc.flow.as_deref().unwrap());
        spans_the_text(t, what);
        not_justified(t, what);
        assert_eq!(t.columns[0] * before.columns[1], t.columns[1] * before.columns[0], "{what}: the same proportion");
        assert_eq!(rows(t), rows(&before), "{what}");
        for row in &t.rows {
            for cell in &row.cells {
                for side in &cell.borders {
                    let b = side.as_ref().expect("a line on each side");
                    assert_eq!((b.width, b.color.0), (6350, 0xD0D7DE), "{what}");
                }
            }
        }
    }
}

/// The cells' lines (D0D7DE, 0.5 pt) are the cells' own, so that the file is written with them (they were drawn as dashed grid lines).
#[test]
fn eml_header_cells_have_their_own_lines() {
    let doc = flow(&usual());
    for row in &header(&doc).rows {
        for cell in &row.cells {
            for side in &cell.own_borders {
                let b = side.as_ref().and_then(|b| b.as_ref()).expect("a line of its own on each side");
                assert_eq!((b.width, b.color.0), (6350, 0xD0D7DE));
            }
        }
    }
}

/// T17 (R7): the body after the table: its blocks, their order and text are as the mail has them; the header's rows are in order.
#[test]
fn eml_header_t17_body_untouched() {
    let html = "<html><body><p>First paragraph</p><table><tr><td>x</td><td>y</td></tr></table><p><a href=\"https://example.com/\">a link</a></p></body></html>";
    let mut data = mail(&[("Subject", "S"), ("From", "f@example.com"), ("To", "t@example.com"), ("Date", "Thu, 17 Dec 2026 13:45:08 +0900")], "");
    let at = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(data[..at].to_vec()).unwrap().replace("text/plain", "text/html");
    data = format!("{head}\r\n\r\n{html}\r\n").into_bytes();
    let doc = flow(&data);
    let t = header(&doc);
    assert_eq!(rows(t), [("Subject", "S"), ("From", "f@example.com"), ("To", "t@example.com"), ("Date", "Thu, 17 Dec 2026 13:45:08 +0900")].map(|(a, b)| (a.to_string(), b.to_string())));
    let body = text_of(&doc.body[1..]);
    for part in ["First paragraph", "x|y", "a link"] {
        assert!(body.contains(part), "{part} in {body:?}");
    }
    // The body's table is the mail's, not made the header's width.
    let inner = doc.body[1..].iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("the mail's table");
    assert_eq!(inner.fixed_percent, None);
}

/// T18 (R8): From only, an empty Subject, no Cc, an empty body: each a table of the text's width, not justified; the empty value's row is there.
#[test]
fn eml_header_t18_edge_cases() {
    let cases: [(&str, Vec<u8>); 4] = [
        ("from only", mail(&[("From", "f@example.com")], "Body.\r\n")),
        ("empty subject", mail(&[("Subject", ""), ("From", "f@example.com"), ("To", "t@example.com")], "Body.\r\n")),
        ("no cc", mail(&[("Subject", "S"), ("From", "f@example.com"), ("To", "t@example.com"), ("Date", "Thu, 17 Dec 2026 13:45:08 +0900")], "Body.\r\n")),
        ("empty body", mail(&[("Subject", "S"), ("From", "f@example.com")], "")),
    ];
    for (what, data) in cases {
        let doc = flow(&data);
        let t = header(&doc);
        spans_the_text(t, what);
        not_justified(t, what);
        let labels: Vec<String> = rows(t).into_iter().map(|(l, _)| l).collect();
        match what {
            "from only" => assert_eq!(labels, ["From"]),
            // An empty Subject is no row (the import takes an empty header for none); the rest of the table is as usual.
            "empty subject" => assert_eq!(labels, ["From", "To"], "{what}"),
            "no cc" => assert!(!labels.iter().any(|l| l == "Cc"), "{what}: {labels:?}"),
            _ => {}
        }
    }
}

/// The cells' widths written by their place in the row (they were found by the cell's id, which an `.eml`'s header table did not set): a
/// table of numbered cells (from HTML) is written as before: each `w:tcW` is the grid columns the cell covers, a cell over two columns
/// too, and the cells of the document read have ids of their own (with which the lookup by id found the same cells).
#[test]
fn eml_header_new_tables_cells_widths_by_place() {
    let html = br#"<html><body><table><tr><td style="width:100px">a</td><td style="width:300px">b</td><td style="width:50px">c</td></tr><tr><td colspan="2">d</td><td>e</td></tr></table></body></html>"#;
    let opened = ibis_formats::docx_convert::import_html(html).expect("html");
    let doc = opened.presentation.flow.as_deref().unwrap();
    let t = doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("a table");
    let ids: Vec<u32> = t.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.id)).collect();
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "the cells have ids of their own: {ids:?}");
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("saved");
    let xml = part_text(&saved, "word/document.xml").expect("document.xml");
    let attr = |tag: &str, from: &str| -> Vec<i64> {
        from.match_indices(tag).map(|(i, _)| { let rest = &from[i + tag.len()..]; rest[..rest.find('"').unwrap()].parse().unwrap() }).collect()
    };
    let grid = attr(r#"<w:gridCol w:w=""#, &xml);
    assert_eq!(grid.len(), 3, "{xml}");
    let rows: Vec<&str> = xml.split("<w:tr").skip(1).collect();
    assert_eq!(rows.len(), 2);
    for (r, row) in rows.iter().enumerate() {
        let mut at = 0usize;
        for cell in row.split("<w:tc>").skip(1) {
            let span = attr(r#"<w:gridSpan w:val=""#, cell).first().copied().unwrap_or(1) as usize;
            let width = attr(r#"<w:tcW w:w=""#, cell)[0];
            assert_eq!(width, grid[at..at + span].iter().sum::<i64>(), "row {r}: the cell at column {at}");
            at += span;
        }
        assert_eq!(at, 3, "row {r}");
    }
}

/// K0280 (Windows' condition): a table put in on the screen (表の挿入, `InsertTable`) and one whose column was made wider (`ColumnWidth`)
/// are written as before: no `w:tblLayout` fixed, no `w:tblW` pct (only a table with `fixed_percent`, the `.eml`'s header, has them),
/// and each `w:tcW` the grid columns its cell covers. The cells have ids of their own, so the lookup by id the writer used before found
/// the same cells and the same widths.
#[test]
fn eml_header_tables_made_on_the_screen_are_written_as_before() {
    use ibis_doc_model::flow_command::{FlowCommand, FlowPos, TableEdit, apply_to};
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank");
    let opened = ibis_formats::open(blank).expect("open");
    let mut presentation = opened.presentation.clone();
    let doc = std::sync::Arc::make_mut(presentation.flow.as_mut().unwrap());
    let Some(Block::Paragraph(first)) = doc.body.first() else { panic!("a paragraph") };
    let at = FlowPos::new(first.id, 0);
    apply_to(doc, FlowCommand::InsertTable { at, rows: 2, columns: 3, width: 5_400_000 }).expect("a table put in");
    let id = doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t.id) } else { None }).expect("the table");
    let saved_plain = opened.source.save(&presentation, SaveOptions::default()).expect("saved");
    let doc = std::sync::Arc::make_mut(presentation.flow.as_mut().unwrap());
    apply_to(doc, FlowCommand::EditTable { table: id, edit: TableEdit::ColumnWidth { column: 1, width: 2_700_000 } }).expect("a column wider");
    let saved_wider = opened.source.save(&presentation, SaveOptions::default()).expect("saved");
    for (what, saved) in [("put in", saved_plain), ("a column wider", saved_wider)] {
        let xml = part_text(&saved, "word/document.xml").expect("document.xml");
        let tbl = &xml[xml.find("<w:tbl>").expect("a table")..xml.find("</w:tbl>").unwrap()];
        assert!(!tbl.contains("tblLayout") && !tbl.contains(r#"w:type="pct""#), "{what}: {tbl}");
        let numbers = |tag: &str| -> Vec<i64> {
            tbl.match_indices(tag).map(|(i, _)| { let rest = &tbl[i + tag.len()..]; rest[..rest.find('"').unwrap()].parse().unwrap() }).collect()
        };
        let grid = numbers(r#"<w:gridCol w:w=""#);
        let widths = numbers(r#"<w:tcW w:w=""#);
        assert_eq!(grid.len(), 3, "{what}");
        assert_eq!(widths.len(), 6, "{what}");
        for (k, w) in widths.iter().enumerate() {
            assert_eq!(*w, grid[k % 3], "{what}: cell {k}");
        }
        let read = ibis_formats::read(&saved).expect("read again");
        let t = read.flow.as_deref().unwrap().body.iter().find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None }).unwrap();
        assert_eq!(t.fixed_percent, None, "{what}");
        let mut ids: Vec<u32> = t.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.id)).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "{what}: the cells have ids of their own");
    }
}
