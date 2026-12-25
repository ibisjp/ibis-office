// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0384: what a chart reads, after rows are put in, a sheet is renamed, cells are moved, …, is in the saved file what the
//! document says: for the file's charts, those put in and copied since, on a shown and on a hidden sheet, undone and done again.
use ibis_doc_model::sheet_command::SheetCommand;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{CellRange, Chart, Command, Document, EmuRect, Presentation, ShapeId, ShapeKind, SlideId};
use ibis_formats::{ChartData, NewChartKind, Opened, SeriesRefs};
use ibis_ooxml::SaveOptions;

/// Front, Hid (hidden), Very, Two, Last, each with A1:C5; a chart on Front and one on Hid, both of Hid's cells.
const BOOK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0318-hidden-sheets/hidden.xlsx");

fn slide(p: &Presentation, name: &str) -> SlideId {
    p.slides.iter().find(|s| s.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}")).id
}

/// Every chart of the workbook, those of the hidden sheets too: its sheet, and what it reads.
fn read(p: &Presentation) -> Vec<(String, String)> {
    let hidden = p.workbook.iter().flat_map(|w| &w.sheets).flat_map(|s| s.hidden_shapes.iter().map(move |x| (s.name.clone(), x)));
    let shown = p.slides.iter().flat_map(|s| s.shapes.iter().map(move |x| (s.name.clone().unwrap_or_default(), x)));
    let source = |c: &Chart| {
        let xml = c.ex_source.as_ref().map(|s| s.0.xml()).unwrap_or_default();
        xml.split("<cx:f").skip(1).filter_map(|t| Some(t.split_once('>')?.1.split_once('<')?.0.to_string())).collect::<Vec<_>>()
    };
    shown.chain(hidden).filter_map(|(sheet, x)| if let ShapeKind::Chart(c) = &x.kind { Some((sheet, format!("{:?} {:?}", c.cell_refs, source(c)))) } else { None }).collect()
}

/// The values the charts show.
fn values(p: &Presentation) -> Vec<Vec<Option<f64>>> {
    let shapes = p.slides.iter().flat_map(|s| &s.shapes).chain(p.workbook.iter().flat_map(|w| &w.sheets).flat_map(|s| &s.hidden_shapes));
    shapes.filter_map(|x| if let ShapeKind::Chart(c) = &x.kind { Some(c) } else { None }).map(|c| c.groups.iter().flat_map(|g| &g.series).flat_map(|s| s.values.iter().map(|v| v.map(|v| v.0))).collect()).collect()
}

fn insert(opened: &Opened, d: &mut Document, on: &str, kind: NewChartKind, refs: Vec<SeriesRefs>) -> ShapeId {
    let (id, sheet) = (d.ids().new_shape_id(), slide(d.presentation(), on));
    let shape = opened.source.new_sheet_chart(d.presentation(), sheet, id, EmuRect::new(3_000_000, 2_000_000, 3_000_000, 2_000_000), kind, refs).unwrap();
    put(d, sheet, shape);
    id
}

fn put(d: &mut Document, sheet: SlideId, shape: ibis_doc_model::Shape) {
    let at = d.presentation().slide(sheet).unwrap().shapes.len();
    d.execute(vec![Command::InsertShape { slide: sheet, shapes: vec![(at, shape)] }]).unwrap();
}

fn copy(opened: &Opened, d: &mut Document, of: ShapeId, to: &str) {
    let mut shape = d.presentation().slides.iter().flat_map(|s| &s.shapes).find(|s| s.id == of).unwrap().clone();
    shape.id = d.ids().new_shape_id();
    opened.source.note_chart_copy(of, shape.id);
    let sheet = slide(d.presentation(), to);
    put(d, sheet, shape);
}

/// A1:B5 of `sheet`.
fn refs(p: &Presentation, sheet: &str) -> Vec<SeriesRefs> {
    ibis_formats::refs_for_range(p, sheet, CellRange { first_row: 0, first_column: 0, last_row: 4, last_column: 1 }, true).unwrap()
}

/// The charts there are: one put in, one put in and given another range, copies of it and of the file's, a scatter chart, a waterfall.
fn charts(opened: &Opened, d: &mut Document) {
    let two = refs(d.presentation(), "Two");
    insert(opened, d, "Front", NewChartKind::ClusteredColumn, two.clone());
    let id = insert(opened, d, "Two", NewChartKind::ClusteredColumn, two.clone());
    let sheet = slide(d.presentation(), "Two");
    let ShapeKind::Chart(chart) = d.presentation().slide(sheet).unwrap().shapes.iter().find(|s| s.id == id).unwrap().kind.clone() else { panic!() };
    let other = ibis_formats::refs_for_range(d.presentation(), "Two", CellRange { first_row: 0, first_column: 0, last_row: 3, last_column: 2 }, true).unwrap();
    let after = ibis_formats::sheet_chart_from_data(&chart, d.presentation(), &other);
    opened.source.set_chart_data(id, after.clone(), ChartData { workbook: Vec::new(), series: other });
    d.execute(vec![Command::SetShapeKind { slide: sheet, shape: id, kind: Box::new(ShapeKind::Chart(Box::new(after))) }]).unwrap();
    copy(opened, d, id, "Last");
    let own = d.presentation().slide(slide(d.presentation(), "Front")).unwrap().shapes.iter().find(|s| matches!(s.kind, ShapeKind::Chart(_))).unwrap().id;
    copy(opened, d, own, "Two");
    let xy = ibis_formats::scatter_refs_for_range(d.presentation(), "Two", CellRange { first_row: 0, first_column: 1, last_row: 4, last_column: 2 }, true).unwrap();
    insert(opened, d, "Two", NewChartKind::Scatter, xy);
    insert(opened, d, "Two", NewChartKind::Waterfall, two);
}

#[test]
fn what_a_chart_reads_is_saved_as_the_document_has_it() {
    let out = std::env::var_os("K0384_OUT").map(std::path::PathBuf::from);
    let cells = |r: (u32, u32), c: (u32, u32)| CellRange { first_row: r.0, first_column: c.0, last_row: r.1, last_column: c.1 };
    type Edit = Box<dyn Fn(&Presentation) -> SheetCommand>;
    let on_two = |name: &'static str, f: fn(SlideId) -> SheetCommand| -> (&'static str, Edit) { (name, Box::new(move |p| f(slide(p, "Two")))) };
    let edits: Vec<(&str, Edit)> = vec![
        on_two("rows put in above", |sheet| SheetCommand::Insert { sheet, axis: Axis::Rows, at: 0, count: 2 }),
        on_two("rows put in between", |sheet| SheetCommand::Insert { sheet, axis: Axis::Rows, at: 2, count: 1 }),
        on_two("a row taken out", |sheet| SheetCommand::Delete { sheet, axis: Axis::Rows, at: 2, count: 1 }),
        on_two("a column put in", |sheet| SheetCommand::Insert { sheet, axis: Axis::Columns, at: 0, count: 1 }),
        on_two("renamed", |sheet| SheetCommand::RenameSheet { sheet, name: "it's new".into() }),
        ("cells moved", Box::new(move |p| SheetCommand::MoveCells { sheet: slide(p, "Two"), from: cells((0, 4), (0, 2)), row: 9, column: 5 })),
        // The hidden sheet's cells, which the file's charts read, and the hidden sheet's chart itself.
        ("the hidden sheet shown", Box::new(|p| SheetCommand::HideSheet { sheet: p.slides[0].id, index: 1, hidden: false, shape: ShapeId(990_001) })),
    ];
    let mut wrong = Vec::new();
    for (n, (name, edit)) in edits.iter().enumerate() {
        let opened = ibis_formats::open(std::fs::read(BOOK).unwrap()).unwrap();
        let mut d = Document::new(opened.presentation.clone());
        charts(&opened, &mut d);
        let before = read(d.presentation());
        let command = if n == 6 {
            // On a slide of its own (the ids given are new ones).
            SheetCommand::HideSheet { sheet: d.ids().new_slide_id(), index: 1, hidden: false, shape: d.ids().new_shape_id() }
        } else {
            edit(d.presentation())
        };
        d.execute(vec![Command::Sheet(command)]).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let after = read(d.presentation());
        assert_eq!(before != after, true, "{name} moves what the charts read");
        let mut check = |step: &str, d: &Document| {
            let line = format!("{name}, {step}");
            let saved = match opened.source.save(d.presentation(), SaveOptions::default()) {
                Ok(saved) => saved,
                Err(e) => return wrong.push(format!("{line}: refused: {e}")),
            };
            if let Some(out) = &out {
                std::fs::create_dir_all(out).unwrap();
                std::fs::write(out.join(format!("{n}-{step}.xlsx")), &saved).unwrap();
            }
            let again = ibis_formats::read(&saved).unwrap();
            let (a, b) = (read(d.presentation()), read(&again));
            if a != b {
                wrong.push(format!("{line}:\n  document {a:?}\n  file     {b:?}"));
            }
            if values(d.presentation()) != values(&again) {
                wrong.push(format!("{line}: values\n  document {:?}\n  file     {:?}", values(d.presentation()), values(&again)));
            }
        };
        check("done", &d);
        d.undo();
        assert_eq!(read(d.presentation()), before, "{name} undone");
        check("undone", &d);
        d.redo();
        assert_eq!(read(d.presentation()), after, "{name} done again");
        check("redone", &d);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The cells a hidden sheet's chart reads (here: of a sheet that is shown) moved, their sheet renamed, rows put in it: the chart
/// follows them in the document and in the file, hidden.
#[test]
fn a_hidden_sheets_chart_follows_the_cells_it_reads() {
    // The book with Hid's chart reading Two: made here, shown, and hidden again in the file.
    let mut package = ibis_ooxml::Package::open(std::fs::read(BOOK).unwrap()).unwrap();
    let part = "xl/charts/chart2.xml";
    let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
    package.set_bytes(part, xml.replace("'Hid'!", "'Two'!").into_bytes());
    let data = package.save(SaveOptions::default()).unwrap();
    for n in 0..3 {
        let opened = ibis_formats::open(data.clone()).unwrap();
        let mut d = Document::new(opened.presentation.clone());
        let sheet = slide(d.presentation(), "Two");
        let command = match n {
            0 => SheetCommand::Insert { sheet, axis: Axis::Rows, at: 0, count: 2 },
            1 => SheetCommand::RenameSheet { sheet, name: "new".into() },
            _ => SheetCommand::MoveCells { sheet, from: CellRange { first_row: 0, first_column: 0, last_row: 4, last_column: 2 }, row: 9, column: 5 },
        };
        let before = read(d.presentation());
        d.execute(vec![Command::Sheet(command)]).unwrap();
        let after = read(d.presentation());
        assert_ne!(before, after, "{n}");
        let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
        let again = ibis_formats::read(&saved).unwrap();
        assert_eq!(read(&again), after, "{n}");
        assert_eq!(values(&again), values(d.presentation()), "{n}");
        d.undo();
        assert_eq!(read(d.presentation()), before, "{n} undone");
    }
}
