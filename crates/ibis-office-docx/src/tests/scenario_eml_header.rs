// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first table of an `.eml` (its header: Subject, From, To, Cc, Date) as the document screen lays it out, test design
//! `tasks/doc/test-design/eml-header.md` (T01–T08, T10–T12, T18's coordinates): as wide as the text, whatever its width (the Web layout's
//! window, A4 or Letter, the margins), the labels on one line in a column narrower than the values', and the values' letters as a left
//! aligned paragraph puts them (the blank document's Normal justifies, which spread them). The model and the file saved: `ibis-formats`'
//! `tests/eml_header.rs`. A tolerance of 0.5 pt is for the rounding of the columns' edges to Word's 1/300 inch, not a measured coefficient.

use std::sync::Arc;

use ibis_doc_model::{Block, DocumentViewMode, EmuSize, FlowAlign, FlowDocument, FlowParagraph};

use super::flow_layout::{self, Item, Pagination};
use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root, write_input};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::eml_header_t01_table_spans_the_text_width", t01_table_spans_the_text_width),
        ("docx::eml_header_t02_print_a4_spans_margins", t02_print_a4_spans_margins),
        ("docx::eml_header_t03_print_letter_follows_page", t03_print_letter_follows_page),
        ("docx::eml_header_t04_web_width_follows", t04_web_width_follows),
        ("docx::eml_header_t05_margins_follow", t05_margins_follow),
        ("docx::eml_header_t06_label_column_fits_value_column_takes_rest", t06_label_column_fits_value_column_takes_rest),
        ("docx::eml_header_t07_value_not_justified_latin", t07_value_not_justified_latin),
        ("docx::eml_header_t08_value_not_justified_japanese", t08_value_not_justified_japanese),
        ("docx::eml_header_t10_many_recipients_wrap_inside", t10_many_recipients_wrap_inside),
        ("docx::eml_header_t11_long_subject_wraps", t11_long_subject_wraps),
        ("docx::eml_header_t12_unbreakable_address_stays_inside", t12_unbreakable_address_stays_inside),
        ("docx::eml_header_t18_edge_cases", t18_edge_cases),
    ]
}

const TOLERANCE: f32 = 0.5;
const EMU_PER_PT: f32 = 12_700.0;

/// An `.eml` of the header lines `headers` and the plain text `body`, written for the scenario to open.
fn mail(name: &str, headers: &[(&str, &str)], body: &str) -> String {
    let mut text = String::new();
    for (key, value) in headers {
        text.push_str(&format!("{key}: {value}\r\n"));
    }
    text.push_str("MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n");
    text.push_str(body);
    let file = format!("target/scenario-input/eml-header-{name}.eml");
    write_input(repo_root().join(&file), text).unwrap();
    file
}

fn many(n: usize, domain: &str) -> String {
    (0..n).map(|i| format!("Person {i} <person{i}@{domain}>")).collect::<Vec<_>>().join(", ")
}

const DATE: &str = "Thu, 17 Dec 2026 13:45:08 +0900";

fn usual() -> String {
    mail("usual", &[("Subject", "Minutes of the meeting"), ("From", "Hata, Kasumi <k@example.com>"), ("To", "A <a@example.com>"), ("Cc", "B <b@example.com>"), ("Date", DATE)], "Hello.\r\n")
}

fn japanese() -> String {
    // RFC 2047 words: 会議の議事録 and 西村和成.
    mail("japanese", &[("Subject", "=?UTF-8?B?5Lya6K2w44Gu6K2w5LqL6Yyy?="), ("From", "=?UTF-8?B?6KW/5p2R5ZKM5oiQ?= <n@example.jp>"), ("To", "A <a@example.com>"), ("Date", DATE)], "Body.\r\n")
}

/// The document opened, and laid out as it is or after `change`.
struct Opened {
    s: Scenario,
    doc: Arc<FlowDocument>,
}

fn open(file: &str) -> Opened {
    let mut s = Scenario::open(file);
    let doc = s.with(|e, _| e.flow().expect("a document").clone());
    Opened { s, doc }
}

impl Opened {
    /// Laid out afresh (a document of its own: the layout keeps its paginations by the document).
    fn pages(&mut self, doc: &FlowDocument) -> Arc<Pagination> {
        let doc = Arc::new(doc.clone());
        self.s.with(|e, _| flow_layout::pages(&doc, &e.resources))
    }
    fn table(&self) -> u32 {
        match self.doc.body.first() {
            Some(Block::Table(t)) => t.id,
            other => panic!("the header's table first: {other:?}"),
        }
    }
    /// The paragraph after the table (the empty one the import puts there): where the text starts and how wide it is.
    fn after(&self) -> u32 {
        match self.doc.body.get(1) {
            Some(Block::Paragraph(p)) => p.id,
            other => panic!("a paragraph after the table: {other:?}"),
        }
    }
    /// The paragraph of the value in row `row`.
    fn value(&self, row: usize) -> FlowParagraph {
        let Some(Block::Table(t)) = self.doc.body.first() else { panic!() };
        match t.rows[row].cells[1].blocks.first() {
            Some(Block::Paragraph(p)) => p.clone(),
            other => panic!("{other:?}"),
        }
    }
    fn label(&self, row: usize) -> u32 {
        let Some(Block::Table(t)) = self.doc.body.first() else { panic!() };
        match t.rows[row].cells[0].blocks.first() {
            Some(Block::Paragraph(p)) => p.id,
            other => panic!("{other:?}"),
        }
    }
    fn rows(&self) -> usize {
        let Some(Block::Table(t)) = self.doc.body.first() else { panic!() };
        t.rows.len()
    }
}

fn items(pages: &Pagination) -> impl Iterator<Item = &Item> {
    pages.pages.iter().flat_map(|p| p.items.iter())
}

/// The table's cells: (row, column, x, w).
fn cells(pages: &Pagination, table: u32) -> Vec<(u32, u32, f32, f32)> {
    items(pages).filter_map(|it| match *it { Item::Cell { table: t, row, col, x, w, .. } if t == table => Some((row, col, x, w)), _ => None }).collect()
}

/// The table's left and right edges.
fn edges(pages: &Pagination, table: u32) -> (f32, f32) {
    let cells = cells(pages, table);
    assert!(!cells.is_empty(), "the table is laid out");
    (cells.iter().map(|c| c.2).fold(f32::MAX, f32::min), cells.iter().map(|c| c.2 + c.3).fold(f32::MIN, f32::max))
}

/// The lines of paragraph `para`: (x, y, h, avail, where its text ends from x).
fn lines(pages: &Pagination, para: u32) -> Vec<(f32, f32, f32, f32, f32)> {
    items(pages)
        .filter_map(|it| match it {
            Item::Line { para: p, x, y, h, avail, stops, .. } if *p == para => Some((*x, *y, *h, *avail, stops.last().map_or(0.0, |s| s.1))),
            _ => None,
        })
        .collect()
}

/// The text's left and right edges: the paragraph after the table, which has no indent.
fn text_edges(pages: &Pagination, after: u32) -> (f32, f32) {
    let (x, _, _, avail, _) = *lines(pages, after).first().expect("the paragraph after the table is laid out");
    (x, x + avail)
}

/// The characters of each line of paragraph `para` and where each starts, from the line's start.
fn glyphs(pages: &Pagination, para: u32) -> Vec<Vec<(char, f32)>> {
    let texts: Vec<(f32, f32, char)> = items(pages)
        .filter_map(|it| match it {
            Item::Text { x, y, text, offsets, .. } => Some(text.chars().zip(offsets.iter()).map(|(c, dx)| (*x + dx, *y, c)).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    lines(pages, para)
        .into_iter()
        .map(|(x, y, h, avail, _)| {
            let mut line: Vec<(char, f32)> =
                texts.iter().filter(|(gx, gy, _)| *gy >= y - 0.01 && *gy <= y + h + 0.01 && *gx >= x - 0.01 && *gx <= x + avail + 0.01).map(|(gx, _, c)| (*c, gx - x)).collect();
            line.sort_by(|a, b| a.1.total_cmp(&b.1));
            line
        })
        .collect()
}

/// T01–T05's look: the table's left and right edges are the text's.
fn spans(o: &mut Opened, doc: &FlowDocument, what: &str) -> (f32, f32) {
    let pages = o.pages(doc);
    spans_in(o, &pages, what)
}

fn spans_in(o: &Opened, pages: &Pagination, what: &str) -> (f32, f32) {
    let pages = pages;
    let (left, right) = edges(&pages, o.table());
    let (text_left, text_right) = text_edges(&pages, o.after());
    assert!((left - text_left).abs() <= TOLERANCE && (right - text_right).abs() <= TOLERANCE, "{what}: the table {left}..{right}, the text {text_left}..{text_right}");
    (text_left, text_right)
}

/// The document in the printed layout on a page `size` (EMU) with left and right margins `sides`.
fn printed(doc: &FlowDocument, size: EmuSize, sides: i64) -> FlowDocument {
    let mut doc = doc.clone();
    doc.view_mode = DocumentViewMode::Print;
    doc.page.size = size;
    doc.page.left = sides;
    doc.page.right = sides;
    doc
}

const A4: EmuSize = EmuSize { width: 11_906 * 635, height: 16_838 * 635 };
const LETTER: EmuSize = EmuSize { width: 12_240 * 635, height: 15_840 * 635 };

/// T01 (R1): the Web layout of its default width.
fn t01_table_spans_the_text_width() {
    let mut o = open(&usual());
    let doc = o.doc.clone();
    assert_eq!(doc.view_mode, DocumentViewMode::Web);
    spans(&mut o, &doc, "web");
}

/// T02 (R1): printed on A4, its margins: as wide as the page less the margins.
fn t02_print_a4_spans_margins() {
    let mut o = open(&usual());
    let doc = printed(&o.doc, A4, o.doc.page.left);
    let (l, r) = spans(&mut o, &doc, "A4");
    let want = (A4.width - 2 * doc.page.left) as f32 / EMU_PER_PT;
    assert!((r - l - want).abs() <= TOLERANCE, "A4: {} for {want}", r - l);
}

/// T03 (R5): on Letter, the Letter's text width (not the A4's).
fn t03_print_letter_follows_page() {
    let mut o = open(&usual());
    let a4 = printed(&o.doc, A4, 1440 * 635);
    let letter = printed(&o.doc, LETTER, 1440 * 635);
    let (l, r) = spans(&mut o, &letter, "Letter");
    let (al, ar) = spans(&mut o, &a4, "A4");
    assert!((r - l - (LETTER.width - 2 * 1440 * 635) as f32 / EMU_PER_PT).abs() <= TOLERANCE && (r - l - (ar - al)).abs() > 1.0, "Letter {} A4 {}", r - l, ar - al);
}

/// T04 (R5): the Web layout narrow, as it is and wide.
fn t04_web_width_follows() {
    let mut o = open(&usual());
    let doc = o.doc.clone();
    for width in [320.0, 467.7, 900.0] {
        // The window's width of the Web layout as its handles set it (laid out before the window brings it back to the setting's).
        let fresh = Arc::new((*doc).clone());
        let pages = o.s.update_without_settle(|e, _, _| {
            e.resources.web_layout_width_pt = Some(width);
            flow_layout::pages(&fresh, &e.resources)
        });
        let (l, r) = spans_in(&o, &pages, &format!("web {width}"));
        assert!((r - l - width).abs() <= TOLERANCE + 0.5, "web {width}: the text {l}..{r}");
    }
}

/// T05 (R5): margins of 10 and 40 mm at the sides.
fn t05_margins_follow() {
    let mut o = open(&usual());
    for mm in [10.0f64, 40.0] {
        let sides = (mm / 25.4 * 914_400.0).round() as i64;
        let doc = printed(&o.doc, A4, sides);
        let (l, r) = spans(&mut o, &doc, &format!("{mm} mm"));
        assert!((r - l - (A4.width - 2 * sides) as f32 / EMU_PER_PT).abs() <= TOLERANCE, "{mm} mm: {}", r - l);
    }
}

/// T06's look (R2): each label on one line inside its cell (its text and the cell's margins), and the values' column the wider.
fn labels_fit(o: &mut Opened, doc: &FlowDocument, what: &str) {
    let pages = o.pages(doc);
    let cells = cells(&pages, o.table());
    let width = |col: u32| cells.iter().find(|c| c.1 == col).map(|c| c.3).expect("a cell");
    let (label_w, value_w) = (width(0), width(1));
    assert!(value_w > label_w, "{what}: values {value_w}, labels {label_w}");
    for row in 0..o.rows() {
        let lines = lines(&pages, o.label(row));
        assert_eq!(lines.len(), 1, "{what}: label {row} on one line");
        let (x, _, _, _, end) = lines[0];
        let cell = cells.iter().find(|c| c.0 == row as u32 && c.1 == 0).unwrap();
        assert!(x + end <= cell.2 + cell.3 + 0.01, "{what}: label {row} ends at {} in a cell to {}", x + end, cell.2 + cell.3);
    }
}

/// T06 (R2).
fn t06_label_column_fits_value_column_takes_rest() {
    let mut o = open(&usual());
    let doc = o.doc.clone();
    labels_fit(&mut o, &doc, "web");
    let a4 = printed(&o.doc, A4, 1440 * 635);
    labels_fit(&mut o, &a4, "A4");
}

/// T07's look (R3): each line of the value in row `row` has its characters where a left aligned paragraph of the same text and
/// formatting, wide enough, has them (from the line's start): no space is widened, no letters spread.
fn value_not_spread(o: &mut Opened, row: usize, what: &str) {
    let value = o.value(row);
    let mut doc = (*o.doc).clone();
    let mut reference = value.clone();
    reference.id = 900_001;
    reference.align = FlowAlign::Left;
    reference.direct.align = Some(FlowAlign::Left);
    doc.body.push(Block::Paragraph(reference));
    // The cell's lines as the document has them; the reference on a page wide enough for one line (200 inches).
    let cell = glyphs(&o.pages(&o.doc.clone()), value.id);
    let wide = printed(&doc, EmuSize { width: 200 * 914_400, height: A4.height }, 1440 * 635);
    let reference = glyphs(&o.pages(&wide), 900_001);
    assert!(!cell.is_empty() && reference.len() == 1, "{what}: laid out, the reference on {} line(s)", reference.len());
    // Each line of the cell: its characters from the line's start, against the same characters in the reference from where they start.
    let all: Vec<(char, f32)> = reference.concat();
    let mut at = 0usize;
    for (n, line) in cell.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let chars: Vec<char> = line.iter().map(|g| g.0).collect();
        at += (at..all.len()).position(|i| all[i..].iter().map(|g| g.0).take(chars.len()).eq(chars.iter().copied())).unwrap_or_else(|| panic!("{what}: line {n} found in the reference"));
        let start = all[at].1;
        for (k, &(c, x)) in line.iter().enumerate() {
            let (rc, rx) = all[at + k];
            assert_eq!(c, rc, "{what}: line {n}");
            assert!((x - (rx - start)).abs() <= 0.05, "{what}: line {n}, {c:?} at {x}, a left aligned paragraph has it at {}", rx - start);
        }
        at += line.len();
    }
}

/// T07 (R3): Latin values (the From of a name with a comma, and a long To that wraps).
fn t07_value_not_justified_latin() {
    let file = mail("latin", &[("From", "Hata, Kasumi <k@example.com>"), ("To", &many(6, "example.com")), ("Date", DATE)], "Body.\r\n");
    let mut o = open(&file);
    for row in 0..o.rows() {
        value_not_spread(&mut o, row, &format!("row {row}"));
    }
}

/// T08 (R3): Japanese values (a name, a subject).
fn t08_value_not_justified_japanese() {
    let mut o = open(&japanese());
    for row in 0..o.rows() {
        value_not_spread(&mut o, row, &format!("row {row}"));
    }
}

/// T10 (R4): To of 30 people and Cc of 15: inside the text, the values over lines, not spread, the labels' column as T06.
fn t10_many_recipients_wrap_inside() {
    let file = mail("many", &[("Subject", "S"), ("From", "f@example.com"), ("To", &many(30, "example.jp")), ("Cc", &many(15, "example.com")), ("Date", DATE)], "Body.\r\n");
    let mut o = open(&file);
    let doc = o.doc.clone();
    spans(&mut o, &doc, "web");
    labels_fit(&mut o, &doc, "web");
    let pages = o.pages(&doc);
    assert!(lines(&pages, o.value(2).id).len() > 1, "the To wraps");
    for row in [2, 3] {
        value_not_spread(&mut o, row, &format!("row {row}"));
    }
}

/// T11 (R4): a subject of 300 characters, English and Japanese.
fn t11_long_subject_wraps() {
    let japanese = "議事録".repeat(100); // i18n-ok（試験のメールの文字）
    for (name, subject) in [("long-en", "word ".repeat(60)), ("long-ja", japanese)] {
        let file = mail(name, &[("Subject", &subject), ("From", "f@example.com"), ("Date", DATE)], "Body.\r\n");
        let mut o = open(&file);
        let doc = o.doc.clone();
        spans(&mut o, &doc, name);
        labels_fit(&mut o, &doc, name);
        let pages = o.pages(&doc);
        assert!(lines(&pages, o.value(0).id).len() > 1, "{name}: the subject wraps");
        value_not_spread(&mut o, 0, name);
    }
}

/// T12 (R4): an address of 200 characters without a space: the table no wider than the text (Before the fix: it was).
fn t12_unbreakable_address_stays_inside() {
    let address = format!("{}@example.com", "a".repeat(188));
    let file = mail("unbreakable", &[("From", &address), ("To", "t@example.com")], "Body.\r\n");
    let mut o = open(&file);
    let doc = o.doc.clone();
    spans(&mut o, &doc, "web");
    let a4 = printed(&o.doc, A4, 1440 * 635);
    spans(&mut o, &a4, "A4");
}

/// T18 (R8): From only, an empty Subject, no Cc, an empty body: T01, T06 and T07's looks.
fn t18_edge_cases() {
    let cases = [
        mail("from-only", &[("From", "Hata, Kasumi <k@example.com>")], "Body.\r\n"),
        mail("empty-subject", &[("Subject", ""), ("From", "Hata, Kasumi <k@example.com>"), ("To", "t@example.com")], "Body.\r\n"),
        mail("no-cc", &[("Subject", "S"), ("From", "Hata, Kasumi <k@example.com>"), ("To", "t@example.com"), ("Date", DATE)], "Body.\r\n"),
        mail("empty-body", &[("Subject", "S"), ("From", "Hata, Kasumi <k@example.com>")], ""),
    ];
    for file in cases {
        let mut o = open(&file);
        let doc = o.doc.clone();
        spans(&mut o, &doc, &file);
        labels_fit(&mut o, &doc, &file);
        let pages = o.pages(&doc);
        for row in 0..o.rows() {
            let cell = cells(&pages, o.table()).into_iter().find(|c| c.0 == row as u32 && c.1 == 1).expect("the value's cell");
            assert!(cell.3 > 0.0, "{file}: row {row}");
            if !o.value(row).runs.is_empty() {
                value_not_spread(&mut o, row, &format!("{file} row {row}"));
            }
        }
    }
}
