// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192: the widths of the columns of a table of 100 % with percent columns, against Word's (`test/fixtures/k0192-percent-columns/word.txt`: Word 16.0.20625 asked for the
//! cells' widths by `scripts/corpus/k0192_percent_columns.ps1`; the documents by `k0192_percent_columns.py`: an `n` of 6 pt, cell margins of 5.4 pt, the cells shaded in turn).

use std::path::PathBuf;

use crate::docx_k0192_phase_h6::export_pdf_pages;

/// The tables that are not as Word lays them out yet (`tasks/todo-docx.md`): words wider together than the text in mode 12 (Word's table runs out over the margin), a word over two columns
/// that has room, the rest of less than 100 % when a percent column's word is wider than its share. One that becomes right is to be taken out.
const LATER: &[&str] = &[
    "least-45-45-12", "least-80-12", "least-pct-40-40-20-12", "only-50-50-45-12", "span-mix-12", "span-mix-15", "span-pct-12", "span-pct-over-12", "under-pct-25-30-12", "under-pct-25-30-15",
];

/// The same of `more.tsv`, by its numbers; most are tables whose own width is in points (`half`) or `auto`, which are not laid out by the percents here.
const MORE_LATER: &[&str] = &[
    "N04-12", "N05-12", "N06-12", "N07-12", "N09-12", "N10-12", "N10-15", "N11-12", "N12-12", "N14-12", "N14-15", "P12-12",
    "P13-12", "P14-12", "P15-12", "P16-12", "P17-12", "P21-12", "P22-12", "P22-15", "P23-12", "P24-12", "P32-12", "P32-15",
    "P33-12", "P33-15", "P34-12", "P34-15", "P35-12", "P35-15", "P36-12", "P37-12", "P38-12", "P40-12", "P41-12", "P45-12",
    "P47-12", "P48-12", "P49-12", "P50-12", "P51-12", "P52-12", "P53-12", "P54-12", "P55-12", "P56-12", "P56-15", "P57-12",
    "P57-15", "P58-12", "P58-15", "P59-12", "P59-15", "P60-12", "P61-12", "P62-12", "P64-12", "P65-12", "P66-12", "P67-12",
    "P67-15", "P68-12", "P69-12", "P70-12", "P70-15", "P71-12", "P72-12", "X24-12", "X24-15", "X25-12", "X25-15", "X26-12",
    "X26-15", "X27-12", "X27-15", "X28-12", "X28-15", "X41-12", "X41-15", "X44-12", "X44-15", "X45-12", "X45-15",
];

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0192-percent-columns")).join(name)
}

/// Word's widths: the table's name, its rows.
fn word(mode: u32) -> Vec<(String, Vec<Vec<f32>>)> {
    let text = std::fs::read_to_string(fixture("word.txt")).expect("word.txt");
    let rows = |cells: &str| cells.split('|').map(|r| r.split_whitespace().map(|w| w.parse().expect("a width")).collect()).collect();
    text.lines()
        .filter_map(|l| l.strip_prefix(&format!("{mode} ")))
        .map(|l| l.split_once(' ').map(|(name, cells)| (name.to_string(), rows(cells))).expect("a table"))
        .collect()
}

/// The widths of the shaded cells of the PDF, by rows, in the order of the document.
fn ours(docx: &[u8], tag: &str) -> Vec<Vec<f32>> {
    let mut rows: Vec<Vec<f32>> = Vec::new();
    for page in export_pdf_pages(docx, tag) {
        let shaded = page.boxes.iter().filter(|b| b.fill.is_some_and(|f| matches!(f[..3], [0xe0, 0xe0, 0xff] | [0xff, 0xe0, 0xe0])));
        let mut cells: Vec<(f32, f32, f32)> = shaded.map(|b| (b.rect.y0, b.rect.x0, b.rect.x1 - b.rect.x0)).collect();
        cells.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut last = f32::MIN;
        for (y, _, w) in cells {
            if y - last > 1.0 {
                rows.push(Vec::new());
                last = y;
            }
            rows.last_mut().expect("a row").push(w);
        }
    }
    rows
}

/// How far each table's cells are from Word's: the name, the most of its cells' differences, ours.
fn differences(mode: u32) -> Vec<Difference> {
    compared(mode, &format!("pct{mode}.docx"), word(mode))
}

/// The same of the second set of tables (`more.tsv`, the test design's: `full`, `half` and `auto` tables, more words, `dxa` columns, `noWrap`, thick borders).
fn more_differences(mode: u32) -> Vec<Difference> {
    let text = std::fs::read_to_string(fixture("more.tsv")).expect("more.tsv");
    let want = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect::<Vec<_>>()).filter(|c| c[1] == mode.to_string());
    let rows = |cells: &str| cells.split('|').map(|r| r.split_whitespace().map(|w| w.parse().expect("a width")).collect()).collect();
    compared(mode, &format!("more{mode}.docx"), want.map(|c| (format!("{} {} {}", c[0], c[2], c[3]), rows(c[5]))).collect())
}

type Difference = (String, f32, Vec<Vec<f32>>);

fn compared(mode: u32, file: &str, word: Vec<(String, Vec<Vec<f32>>)>) -> Vec<Difference> {
    let docx = std::fs::read(fixture(file)).expect("the fixture");
    let mut rows = ours(&docx, &format!("k0192_percent_{file}")).into_iter();
    let out: Vec<_> = word
        .into_iter()
        .map(|(name, want)| {
            let got: Vec<Vec<f32>> = rows.by_ref().take(want.len()).collect();
            let same = got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| a.len() == b.len());
            assert!(same, "mode {mode} {name}: {got:?} against {want:?}");
            let far = got.iter().flatten().zip(want.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            println!("mode {mode} {name}: {far:.2} {got:.1?}");
            (name, far, got)
        })
        .collect();
    assert!(rows.next().is_none(), "mode {mode}: a row more than Word's");
    out
}

/// The share a column without a width was held to (a quarter of the table) is gone, and no other takes its place.
#[test]
fn no_share_of_the_table_caps_a_column() {
    let source = include_str!("../../../../ibis-office-docx/src/flow_layout.rs");
    let from = source.find("fn fitted_columns_of(").expect("the function");
    let body = &source[from..from + source[from..].find("fn borders_inside_width(").expect("the next one")];
    assert!(!body.contains("* 0.25") && !body.contains("other_budget"), "a column's width is its word's, not a share of the table");
}

/// Word's numbers are to 0.1 pt and its columns to 1/20 pt; a line of columns adds these up.
const TOLERANCE: f32 = 0.3;

#[test]
#[cfg(windows)]
fn the_columns_beside_percents_are_words() {
    let all: Vec<_> = [12, 15].into_iter().flat_map(|mode| differences(mode).into_iter().map(move |(name, far, got)| (format!("{name}-{mode}"), far, got))).collect();
    assert_eq!(all.len(), 80, "the tables");
    let far: Vec<_> = all.iter().filter(|(name, far, _)| (*far > TOLERANCE) != LATER.contains(&name.as_str())).collect();
    assert!(far.is_empty(), "{far:.1?}");
}

/// The tables of `LATER` and `MORE_LATER` too (`tasks/todo-docx.md`).
#[test]
#[cfg(windows)]
#[ignore = "the tables of LATER are not as Word lays them out yet"]
fn every_table_is_words() {
    let first = [12, 15].into_iter().flat_map(differences).filter(|(_, far, _)| *far > TOLERANCE);
    let far: Vec<_> = first.chain([12, 15].into_iter().flat_map(more_differences).filter(|(_, far, _)| *far > MORE_TOLERANCE)).collect();
    assert!(far.is_empty(), "{far:.1?}");
}

/// The test design's tolerance for a column (its tables are measured apart, with other borders and contents).
const MORE_TOLERANCE: f32 = 1.5;

#[test]
#[cfg(windows)]
fn more_tables_are_words() {
    let all: Vec<_> = [12, 15].into_iter().flat_map(more_differences).collect();
    assert_eq!(all.len(), 276, "the tables");
    let far: Vec<_> = all.iter().filter(|(name, far, _)| (*far > MORE_TOLERANCE) != MORE_LATER.contains(&name.split(' ').next().unwrap_or_default())).collect();
    assert!(far.is_empty(), "{far:.1?}");
}

/// The tables are as wide after the document is opened, a word of it changed, and saved.
#[test]
#[cfg(windows)]
fn the_widths_are_the_same_after_a_save() {
    for mode in [12, 15] {
        let before = std::fs::read(fixture(&format!("pct{mode}.docx"))).expect("the fixture");
        let mut opened = ibis_formats::open(before.clone()).expect("it opens");
        let flow = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().expect("a document"));
        let table = flow.body.iter_mut().find_map(|b| if let ibis_doc_model::Block::Table(t) = b { Some(t) } else { None }).expect("a table");
        let Some(ibis_doc_model::Block::Paragraph(first)) = table.rows[0].cells[0].blocks.first_mut() else { panic!("a paragraph") };
        first.runs[0].kind = ibis_doc_model::FlowRunKind::Text("i".into());
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("it saves");
        assert_ne!(saved, before, "the word is saved");
        let (a, b) = (ours(&before, &format!("k0192_percent_{mode}_a")), ours(&saved, &format!("k0192_percent_{mode}_b")));
        assert_eq!(a.len(), b.len());
        let far = a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(far <= 0.05, "mode {mode}: {far}");
    }
}
