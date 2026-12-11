// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #367, W4a (Microsoft 365 on Windows, 2026-12-05): a workbook's chart pasted in a presentation with Ctrl+V is linked to the workbook (the
//! chart's external `oleObject` relationship, named by its `externalData`); a workbook never saved is linked by the name its window shows (`Book1`).

use ibis_doc_model::{Command, ShapeKind};
use ibis_ooxml::Package;

fn pasted(path: Option<std::path::PathBuf>, name: &str) -> Vec<(bool, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let book = ibis_formats::open(std::fs::read(root.join("xlsx-compatibility-v1.xlsx")).unwrap()).unwrap();
    let chart = book.presentation.slides.iter().flat_map(|s| &s.shapes).find(|s| matches!(s.kind, ShapeKind::Chart(_))).expect("a chart").clone();
    let foreign = ibis_formats::ForeignChart { path, name: name.to_string(), ..book.source.foreign_chart(&book.presentation, chart.id).expect("the chart for another file") };
    let deck = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Presentation).unwrap()).unwrap();
    let mut edited = deck.presentation.clone();
    let id = edited.new_shape_id();
    let slide = edited.slides[0].id;
    edited.apply(Command::InsertShape { slide, shapes: vec![(0, ibis_doc_model::Shape { id, ..chart })] }).unwrap();
    deck.source.note_foreign_chart(id, foreign);
    let saved = Package::open(deck.source.save(&edited, ibis_formats::SaveOptions::default()).unwrap()).unwrap();
    assert!(!saved.names().any(|n| n.starts_with("ppt/embeddings/")), "nothing embedded");
    saved
        .names()
        .filter(|n| n.starts_with("ppt/charts/chart") && n.ends_with(".xml"))
        .flat_map(|c| saved.relationships(c).unwrap())
        .filter(|r| r.kind.ends_with("/oleObject"))
        .map(|r| (r.external, r.target))
        .collect()
}

#[test]
fn a_chart_of_an_unsaved_book_links_to_its_windows_name() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    assert_eq!(pasted(None, "Book1"), vec![(true, "Book1".to_string())]);
}

#[test]
fn a_chart_of_a_saved_book_links_to_its_file() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let file = if cfg!(windows) { r"C:\Users\someone\book.xlsx" } else { "/Users/someone/book.xlsx" };
    let want = if cfg!(windows) { r"file:///C:\Users\someone\book.xlsx" } else { "file:///Users/someone/book.xlsx" };
    assert_eq!(pasted(Some(file.into()), "book.xlsx"), vec![(true, want.to_string())]);
}
