// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #418: a workbook read a sheet at a time (`ibis_formats::open_staged`, `BookRest`) is the workbook read whole: the sheet
//! the file shows is read at opening and the others stand in (`Sheet::unread`); read to the end, in any order, the pages and the workbook's
//! own things are those of the whole read.

use ibis_doc_model::{Presentation, ShapeKind};

fn repo(path: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

/// The workbooks: the public benchmark's (22 sheets), and the issue's own and its synthetic one where this tree has them (not committed).
fn books() -> Vec<(String, Vec<u8>)> {
    ["test/benchmark/coffee-chain-sales-report.xlsx", "target/issue418/kukan.xlsx", "target/issue418/user.xlsx"]
        .into_iter()
        .filter_map(|p| std::fs::read(repo(p)).ok().map(|d| (p.to_string(), d)))
        .collect()
}

fn unread(p: &Presentation) -> Vec<bool> {
    p.slides.iter().map(ibis_formats::is_unread).collect()
}

fn active_position(p: &Presentation) -> usize {
    let wb = p.workbook.as_deref().unwrap();
    wb.sheets.get(wb.active_tab).and_then(|s| s.slide).and_then(|id| p.slides.iter().position(|s| s.id == id)).unwrap_or(0)
}

fn sheet_of(p: &Presentation, i: usize) -> std::sync::Arc<ibis_doc_model::Sheet> {
    p.slides[i].shapes.iter().find_map(|s| if let ShapeKind::Sheet(sh) = &s.kind { Some(sh.clone()) } else { None }).unwrap()
}

/// The workbook read a sheet at a time is the one read whole: page by page where the file opens at its first sheet (both read in the same
/// order: the ids of the shapes are the same), else sheet by sheet (the ids of the shapes are numbered in the order read).
fn same_book(name: &str, read: &Presentation, whole: &Presentation) {
    assert_eq!(read.slides.len(), whole.slides.len(), "{name}: pages");
    let same_order = active_position(whole) == 0;
    for (i, (a, b)) in read.slides.iter().zip(&whole.slides).enumerate() {
        assert_eq!(a.id, b.id, "{name}: page {i}'s id");
        assert_eq!(a.name, b.name, "{name}: page {i}'s name");
        if same_order {
            assert!(a == b, "{name}: page {i} ({:?}) is not the whole read's", a.name);
        } else {
            assert!(sheet_of(read, i) == sheet_of(whole, i), "{name}: sheet {i} ({:?}) is not the whole read's", a.name);
        }
    }
    assert!(read.workbook == whole.workbook, "{name}: the workbook's own things");
    assert_eq!(read.media.len(), whole.media.len(), "{name}: the pictures");
    assert_eq!(read.slide_size, whole.slide_size, "{name}: the size");
}

#[test]
fn opening_reads_the_sheet_shown_and_the_rest_is_the_whole_read() {
    let books = books();
    assert!(!books.is_empty());
    for (name, data) in books {
        let whole = ibis_formats::open(data.clone()).unwrap().presentation;
        let (opened, rest) = ibis_formats::open_staged(data).unwrap();
        let mut rest = rest.unwrap_or_else(|| panic!("{name}: read a sheet at a time"));
        let mut read = opened.presentation;
        let active = active_position(&whole);
        let first = unread(&read);
        assert!(!first[active], "{name}: the sheet the file shows is read");
        assert_eq!(first.iter().filter(|u| !**u).count(), 1, "{name}: only it");
        assert_eq!(rest.left(), whole.slides.len() - 1, "{name}: the sheets left");
        assert!(sheet_of(&read, active) == sheet_of(&whole, active), "{name}: as the whole read has it");
        while !rest.finished() {
            let pieces = rest.step();
            // A step ends a sheet at most (a big sheet takes several, the workbook's last steps too: `reader::read_xlsx_core`).
            assert!(pieces.len() <= 1, "{name}: a sheet a step");
            for piece in pieces {
                piece.put_into(&mut read).unwrap_or_else(|| panic!("{name}: a piece in its place"));
            }
        }
        assert_eq!(rest.left(), 0);
        assert!(unread(&read).iter().all(|u| !u), "{name}: every sheet read");
        let (_, source, _) = rest.finish(&mut read).unwrap();
        same_book(&name, &read, &whole);
        assert!(source.baseline() == &read, "{name}: the baseline is the model");
    }
}

#[test]
fn a_sheet_asked_for_is_read_next_and_the_end_is_the_same() {
    for (name, data) in books() {
        let whole = ibis_formats::open(data.clone()).unwrap().presentation;
        let (opened, rest) = ibis_formats::open_staged(data).unwrap();
        let mut rest = rest.unwrap();
        let mut read = opened.presentation;
        let last = read.slides.len() - 1;
        if last == active_position(&whole) {
            continue;
        }
        let pieces = rest.read_now(last);
        assert_eq!(pieces.iter().map(|p| p.position).collect::<Vec<_>>(), vec![last], "{name}: the sheet asked for, and only it");
        for piece in pieces {
            piece.put_into(&mut read).unwrap();
        }
        let left = unread(&read);
        assert!(!left[last] && left.iter().filter(|u| !**u).count() == 2, "{name}: it and the first read");
        // What is read meanwhile is the whole read's sheet (the ids of its shapes aside: they are numbered in the order read).
        let sheet = |p: &Presentation, i: usize| p.slides[i].shapes.iter().find_map(|s| if let ShapeKind::Sheet(sh) = &s.kind { Some(sh.clone()) } else { None }).unwrap();
        assert!(sheet(&read, last) == sheet(&whole, last), "{name}: the sheet asked for");
        // `finish` reads the rest.
        let (_, _, _) = rest.finish(&mut read).unwrap();
        assert!(unread(&read).iter().all(|u| !u));
        for i in 0..read.slides.len() {
            assert!(sheet(&read, i) == sheet(&whole, i), "{name}: sheet {i}");
        }
    }
}

/// T22: a sheet found broken late (not the one shown): the sheet shown is there, the others are read, and the broken one is told by its name
/// (it is an empty sheet in the model; the whole read, which has to be one piece, still fails).
#[test]
fn a_broken_sheet_found_late_is_told_and_the_others_are_shown() {
    let Some((name, data)) = books().into_iter().next() else { panic!("a workbook") };
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(data)).unwrap();
    let sheets: Vec<&ibis_ooxml::zip::Entry> = archive.entries().iter().filter(|e| e.name.starts_with("xl/worksheets/sheet") && e.name.ends_with(".xml")).collect();
    let broken = sheets.last().unwrap().name.clone();
    let mut out = ibis_ooxml::zip::Writer::new();
    for entry in archive.entries() {
        if entry.name == broken {
            let mut xml = archive.read(entry).unwrap();
            xml.truncate(xml.len() / 2);
            xml.extend_from_slice(b"<row><c ");
            out.add(&entry.name, entry.meta.clone(), &xml).unwrap();
        } else {
            out.copy(&archive, entry).unwrap();
        }
    }
    let bytes = out.finish().unwrap();
    assert!(ibis_formats::open(bytes.clone()).is_err(), "{name}: the whole read fails");
    let (opened, rest) = ibis_formats::open_staged(bytes).unwrap();
    let mut rest = rest.unwrap();
    let mut read = opened.presentation;
    while !rest.finished() {
        for piece in rest.step() {
            piece.put_into(&mut read).unwrap();
        }
    }
    let (_, _, told) = rest.finish(&mut read).unwrap();
    assert_eq!(told.len(), 1, "{name}: one sheet told");
    assert!(unread(&read).iter().all(|u| !u), "{name}: every sheet read, the broken one empty");
}

/// T15 (D5): formulas on the first sheet that refer to sheets not read yet, with no value in the file, show no value (an empty cell, not 0,
/// #REF! or #NAME?) until the workbook's last steps calculate them; then they are the whole read's.
#[test]
fn first_sheet_formulas_wait_for_the_sheets_they_refer_to() {
    let Ok(data) = std::fs::read(repo("target/issue418/first-refers.xlsx")) else { return };
    let whole = ibis_formats::open(data.clone()).unwrap().presentation;
    let (opened, rest) = ibis_formats::open_staged(data).unwrap();
    let mut rest = rest.unwrap();
    let mut read = opened.presentation;
    let formulas = |p: &Presentation| -> Vec<(u32, u32, String)> { sheet_of(p, 0).cells.iter().filter(|c| c.formula.is_some()).map(|c| (c.row, c.column, format!("{:?}", c.value))).collect() };
    let waiting = formulas(&read);
    assert_eq!(waiting.len(), 3, "the three formulas");
    assert!(*sheet_of(&read, 0).calc_waiting, "the sheet is marked: its formulas show that they wait (T15, D5)");
    for (row, column, value) in &waiting {
        assert!(value.contains("Empty") || value == "Empty", "({row},{column}) shows no value while the sheets it refers to are not read: {value}");
    }
    while !rest.finished() {
        for piece in rest.step() {
            piece.put_into(&mut read).unwrap();
        }
    }
    rest.finish(&mut read).unwrap();
    assert!(!*sheet_of(&read, 0).calc_waiting, "the mark is gone when the sheets are read");
    assert_eq!(formulas(&read), formulas(&whole), "after the last steps, the whole read's values");
    assert!(formulas(&read).iter().all(|(_, _, v)| !v.contains("Empty")), "calculated");
}
