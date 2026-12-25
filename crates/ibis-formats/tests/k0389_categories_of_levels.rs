// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0389: a chart whose categories are of several levels (`c:multiLvlStrRef`: the years over their months) goes on
//! being saved, whatever is edited: its references follow the cells, and its cache holds them level by level.
use ibis_doc_model::{Axis, AxisKind, CellEdit, CellInput, CellValue, Chart, Command, Document, Presentation, SheetCommand, ShapeKind, SlideId};
use ibis_formats::{SaveOptions, SeriesRefs};
use ibis_ooxml::Package;

const CHART: &str = "xl/charts/chart1.xml";
type Levels = Vec<Vec<(usize, usize, String)>>;

fn book() -> Option<Vec<u8>> {
    ibis_doc_model::test_fixture::bytes("corpus-report/xlsx/multilevel-category.xlsx")
}

fn charts(p: &Presentation) -> Vec<&Chart> {
    p.slides.iter().flat_map(|s| &s.shapes).filter_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(&**c) } else { None }).collect()
}

/// The labels next to the axis, and the levels over them.
fn shown(c: &Chart) -> (Vec<String>, Levels) {
    let levels = c.axes.iter().find(|a| a.kind == AxisKind::Category).map(|a| a.category_levels.clone()).unwrap_or_default();
    (c.groups[0].series[0].categories.clone(), levels)
}

fn expected(inner: &[&str], outer: &[(usize, usize, &str)]) -> (Vec<String>, Levels) {
    (inner.iter().map(|s| s.to_string()).collect(), vec![outer.iter().map(|(a, b, t)| (*a, *b, t.to_string())).collect()])
}

fn put(sheet: SlideId, row: u32, column: u32, text: &str) -> SheetCommand {
    SheetCommand::SetCells { sheet, edits: vec![CellEdit { row, column, input: CellInput::Value(CellValue::Text(text.into())) }] }
}

/// The book edited and saved: the chart on the screen, the chart of the file read back, and its part.
fn saved(bytes: Vec<u8>, edits: impl FnOnce(SlideId) -> Vec<SheetCommand>) -> ((Vec<String>, Levels), (Vec<String>, Levels), String) {
    let opened = ibis_formats::open(bytes).unwrap();
    let mut doc = Document::new(opened.presentation.clone());
    let sheet = doc.presentation().slides[0].id;
    doc.execute(edits(sheet).into_iter().map(Command::Sheet).collect()).unwrap();
    let on_screen = shown(charts(doc.presentation())[0]);
    let out = opened.source.save(doc.presentation(), SaveOptions::default()).expect("the book is saved");
    let xml = String::from_utf8(Package::open(out.clone()).unwrap().read(CHART).unwrap().to_vec()).unwrap();
    (on_screen, shown(charts(&ibis_formats::read(&out).unwrap())[0]), xml)
}

fn with_chart(bytes: Vec<u8>, change: impl FnOnce(String) -> String) -> Vec<u8> {
    let mut package = Package::open(bytes).unwrap();
    let xml = change(String::from_utf8(package.read(CHART).unwrap().to_vec()).unwrap());
    package.set_bytes(CHART, xml.into_bytes());
    package.save(SaveOptions::default()).unwrap()
}

const MONTHS: [&str; 6] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"];
const YEARS: [(usize, usize, &str); 2] = [(0, 3, "Year A"), (3, 3, "Year B")];

#[test]
fn a_cell_no_chart_reads_leaves_the_chart_as_it_is() {
    let Some(bytes) = book() else { return };
    let before = String::from_utf8(Package::open(bytes.clone()).unwrap().read(CHART).unwrap().to_vec()).unwrap();
    let (screen, read, xml) = saved(bytes, |s| vec![put(s, 30, 8, "note")]);
    assert_eq!(screen, expected(&MONTHS, &YEARS));
    assert_eq!(read, screen);
    assert_eq!(xml, before);
}

#[test]
fn the_labels_of_every_level_follow_their_cells() {
    let Some(bytes) = book() else { return };
    let (screen, read, xml) = saved(bytes, |s| vec![put(s, 2, 1, "February"), put(s, 4, 0, "2027"), put(s, 5, 0, "2028")]);
    assert_eq!(screen, expected(&["Jan", "February", "Mar", "Apr", "May", "Jun"], &[(0, 3, "Year A"), (3, 1, "2027"), (4, 2, "2028")]));
    assert_eq!(read, screen);
    assert!(xml.contains("<c:multiLvlStrRef><c:f>Data!$A$2:$B$7</c:f><c:multiLvlStrCache><c:ptCount val=\"6\"/><c:lvl>"), "{xml}");
}

#[test]
fn the_reference_follows_the_sheets_name() {
    let Some(bytes) = book() else { return };
    let (screen, read, xml) = saved(bytes, |s| vec![SheetCommand::RenameSheet { sheet: s, name: "売上 2026".into() }]);
    assert_eq!(screen, expected(&MONTHS, &YEARS));
    assert_eq!(read, screen);
    assert!(xml.contains("<c:multiLvlStrRef><c:f>'売上 2026'!$A$2:$B$7</c:f>"), "{xml}");
}

#[test]
fn an_old_cache_or_none_is_read_from_the_cells() {
    let Some(bytes) = book() else { return };
    let old = with_chart(bytes.clone(), |x| x.replace("<c:v>Jan</c:v>", "<c:v>OLD</c:v>"));
    let none = with_chart(bytes, |x| {
        let (a, b) = (x.find("<c:multiLvlStrCache>").unwrap(), x.find("</c:multiLvlStrCache>").unwrap() + "</c:multiLvlStrCache>".len());
        format!("{}{}", &x[..a], &x[b..])
    });
    assert_eq!(shown(charts(&ibis_formats::read(&none).unwrap())[0]), expected(&MONTHS, &YEARS), "opened without a cache");
    for (what, bytes) in [("old", old), ("none", none)] {
        let (screen, read, _) = saved(bytes, |s| vec![put(s, 30, 8, "note")]);
        assert_eq!(screen, expected(&MONTHS, &YEARS), "{what}");
        if what == "old" {
            assert_eq!(read, screen, "{what}");
        }
    }
}

#[test]
fn a_range_of_one_column_is_categories_of_one_level() {
    let Some(bytes) = book() else { return };
    let bytes = with_chart(bytes, |x| x.replace("$A$2:$B$7", "$B$2:$B$7"));
    let (screen, read, xml) = saved(bytes, |s| vec![put(s, 2, 1, "February")]);
    assert_eq!(screen, (["Jan", "February", "Mar", "Apr", "May", "Jun"].map(String::from).to_vec(), Vec::new()));
    assert_eq!(read, screen);
    assert!(xml.contains("<c:strRef><c:f>Data!$B$2:$B$7</c:f>") && !xml.contains("multiLvlStrRef"), "{xml}");
}

#[test]
fn categories_in_rows_have_a_level_a_row() {
    let Some(bytes) = book() else { return };
    // Row 10: the years, row 11: the months, row 12: the values.
    let bytes = with_chart(bytes, |x| x.replace("Data!$A$2:$B$7", "Data!$B$10:$E$11").replace("Data!$C$2:$C$7", "Data!$B$12:$E$12"));
    let rows = [["2026", "", "2027", ""], ["Q1", "Q2", "Q1", "Q2"]];
    let (screen, read, _) = saved(bytes, |s| {
        let mut all: Vec<SheetCommand> = rows.iter().enumerate().flat_map(|(r, line)| line.iter().enumerate().filter(|(_, t)| !t.is_empty()).map(move |(c, t)| put(s, 9 + r as u32, 1 + c as u32, t))).collect();
        all.push(SheetCommand::SetCells { sheet: s, edits: (0..4).map(|i| CellEdit { row: 11, column: 1 + i, input: CellInput::Value(CellValue::Number(f64::from(i) + 1.0)) }).collect() });
        all
    });
    assert_eq!(screen, expected(&["Q1", "Q2", "Q1", "Q2"], &[(0, 2, "2026"), (2, 2, "2027")]));
    assert_eq!(read, screen);
}

#[test]
fn cells_that_cannot_be_read_keep_what_the_file_has() {
    let Some(bytes) = book() else { return };
    let bytes = with_chart(bytes, |x| x.replace("<c:f>Data!$A$2:$B$7", "<c:f>[1]Data!$A$2:$B$7"));
    let (screen, read, xml) = saved(bytes, |s| vec![SheetCommand::SetCells { sheet: s, edits: vec![CellEdit { row: 1, column: 2, input: CellInput::Value(CellValue::Number(99.0)) }] }]);
    assert_eq!(screen, expected(&MONTHS, &YEARS));
    assert_eq!(read, screen);
    assert!(xml.contains("<c:v>99</c:v>") && xml.contains("[1]Data!$A$2:$B$7"), "{xml}");
}

/// Every setting of the sheet's view and its tab, a pane frozen, a value typed: each is saved, and so is the book after it was taken back by an undo.
#[test]
fn a_book_is_saved_after_a_setting_of_the_sheet_and_after_its_undo() {
    let Some(bytes) = book() else { return };
    let edits: [(&str, fn(SlideId) -> SheetCommand); 9] = [
        ("tab colour", |sheet| SheetCommand::SetTabColor { sheet, color: Some(ibis_doc_model::Rgb(0xFF0000)) }),
        ("formulas shown", |sheet| SheetCommand::SetShowFormulas { sheet, shown: true }),
        ("zeros hidden", |sheet| SheetCommand::SetShowZeros { sheet, shown: false }),
        ("right to left", |sheet| SheetCommand::SetRightToLeft { sheet, on: true }),
        ("grid lines hidden", |sheet| SheetCommand::SetGridLines { sheet, shown: false }),
        ("headings hidden", |sheet| SheetCommand::SetHeadings { sheet, shown: false }),
        ("zoom", |sheet| SheetCommand::SetZoom { sheet, zoom: Some(150) }),
        ("panes frozen", |sheet| SheetCommand::Freeze { sheet, frozen: Some((1, 1)) }),
        ("a value of the chart", |sheet| SheetCommand::SetCells { sheet, edits: vec![CellEdit { row: 1, column: 2, input: CellInput::Value(CellValue::Number(99.0)) }] }),
    ];
    let before = String::from_utf8(Package::open(bytes.clone()).unwrap().read(CHART).unwrap().to_vec()).unwrap();
    for (what, edit) in edits {
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        let mut doc = Document::new(opened.presentation.clone());
        let sheet = doc.presentation().slides[0].id;
        let command = Command::Sheet(edit(sheet));
        let undo_step = !command.is_view_only();
        doc.execute(vec![command]).unwrap();
        let out = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(shown(charts(&ibis_formats::read(&out).unwrap())[0]), expected(&MONTHS, &YEARS), "{what}");
        // (The settings Excel has no undo step for: `Command::view_change`.)
        assert_eq!(doc.undo(), undo_step, "{what}");
        if !undo_step {
            continue;
        }
        let out = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap_or_else(|e| panic!("{what}, taken back: {e:?}"));
        let xml = String::from_utf8(Package::open(out).unwrap().read(CHART).unwrap().to_vec()).unwrap();
        assert_eq!(xml, before, "{what}, taken back: the chart's part is as it was");
    }
}

/// `c:multiLvlStrRef` in a chart's `extLst` alone (a series kept there as filtered out) is none of the chart's categories: the book is saved, the extension as it was.
#[test]
fn levels_in_an_extension_alone_stay_as_they_are() {
    let Some(bytes) = book() else { return };
    let ext = r#"<c:extLst><c:ext uri="{02D57815-91ED-43cb-92C2-25804820EDAC}" xmlns:c15="http://schemas.microsoft.com/office/drawing/2012/chart"><c15:filteredBarSeries><c15:ser><c:idx val="9"/><c:order val="9"/><c:cat><c:multiLvlStrRef><c:f>Data!$A$2:$B$7</c:f></c:multiLvlStrRef></c:cat></c15:ser></c15:filteredBarSeries></c:ext></c:extLst>"#;
    let bytes = with_chart(bytes, |x| {
        let x = x.replace("$A$2:$B$7", "$B$2:$B$7").replace("multiLvlStrRef", "strRef");
        let (a, b) = (x.find("<c:multiLvlStrCache>").unwrap(), x.find("</c:multiLvlStrCache>").unwrap() + "</c:multiLvlStrCache>".len());
        let x = format!("{}{}", &x[..a], &x[b..]);
        let at = ["</c:barChart>", "</c:lineChart>"].iter().find_map(|t| x.find(t)).expect("a bar or line chart");
        // (After the last child of the group, as the schema has it.)
        format!("{}{ext}{}", &x[..at], &x[at..])
    });
    let (screen, read, xml) = saved(bytes, |s| vec![put(s, 2, 1, "February")]);
    assert_eq!(screen.0[1], "February");
    assert_eq!(read, screen);
    assert!(xml.contains("filteredBarSeries") && xml.contains("<c:multiLvlStrRef><c:f>Data!$A$2:$B$7</c:f></c:multiLvlStrRef>"), "{xml}");
}

/// The data of a presentation's chart edited in a workbook whose categories are of two levels, then a label changed.
#[test]
fn a_presentations_chart_takes_and_keeps_levels() {
    let Some(book) = book() else { return };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/benchmark/earnings-presentation.pptx");
    let opened = ibis_formats::open(ibis_formats::test_files::pptx_with_embedded_chart_data(&std::fs::read(path).unwrap())).unwrap();
    let category = |a: &Axis| a.kind == AxisKind::Category && !a.deleted;
    let (slide, shape, chart) = opened
        .presentation
        .slides
        .iter()
        .find_map(|sl| {
            sl.shapes.iter().find_map(|sh| match &sh.kind {
                ShapeKind::Chart(c) if c.groups.len() == 1 && c.axes.iter().any(category) => Some((sl.id, sh.id, (**c).clone())),
                _ => None,
            })
        })
        .expect("a chart with a category axis");
    let workbook = ibis_formats::read(&book).unwrap();
    let refs = vec![SeriesRefs { name: None, categories: Some("Data!$A$2:$B$7".into()), values: Some("Data!$C$2:$C$7".into()), ..Default::default() }];
    let edited = ibis_formats::chart_from_data(&chart, &workbook, &refs);
    assert_eq!(shown(&edited), expected(&MONTHS, &YEARS));
    let mut doc = Document::new(opened.presentation.clone());
    opened.source.set_chart_data(shape, edited.clone(), ibis_formats::ChartData { workbook: book, series: refs });
    doc.execute(vec![Command::SetShapeKind { slide, shape, kind: Box::new(ShapeKind::Chart(Box::new(edited))) }]).unwrap();
    let out = opened.source.save(doc.presentation(), SaveOptions::default()).expect("the data is saved");
    let find = |p: &Presentation| p.slides.iter().flat_map(|s| &s.shapes).find(|s| s.id == shape).and_then(|s| if let ShapeKind::Chart(c) = &s.kind { Some((**c).clone()) } else { None }).unwrap();

    let again = ibis_formats::open(out.clone()).unwrap();
    let mut chart = find(&again.presentation);
    assert_eq!(shown(&chart), expected(&MONTHS, &YEARS));
    // A label of the innermost level, changed without the workbook editor.
    chart.groups[0].series[0].categories[1] = "February".into();
    let mut doc = Document::new(again.presentation.clone());
    doc.execute(vec![Command::SetShapeKind { slide, shape, kind: Box::new(ShapeKind::Chart(Box::new(chart))) }]).unwrap();
    // Fewer labels than cells (hidden rows are not in the cache): the label's cell is not known, and nothing is written over another cell.
    let mut package = Package::open(out).unwrap();
    let mut changed = 0;
    for name in package.names().map(str::to_string).collect::<Vec<_>>() {
        let Some(text) = package.read(&name).ok().and_then(|p| String::from_utf8(p).ok()).filter(|t| t.contains("multiLvlStrRef")) else { continue };
        package.set_bytes(&name, text.replace("$A$2:$B$7", "$A$2:$B$8").into_bytes());
        changed += 1;
    }
    assert_eq!(changed, 1);
    let hidden = ibis_formats::open(package.save(SaveOptions::default()).unwrap()).unwrap();
    assert!(hidden.source.save(doc.presentation(), SaveOptions::default()).is_err());

    let out = again.source.save(doc.presentation(), SaveOptions::default()).expect("the label is saved");
    let last = ibis_formats::open(out).unwrap();
    assert_eq!(shown(&find(&last.presentation)), expected(&["Jan", "February", "Mar", "Apr", "May", "Jun"], &YEARS));
    let data = last.source.chart_data(&last.presentation, slide, shape).unwrap();
    let cells = ibis_formats::read(&data.workbook).unwrap();
    let ShapeKind::Sheet(sheet) = &cells.slides[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Sheet(_))).unwrap().kind else { unreachable!() };
    assert_eq!(sheet.cell(2, 1).map(|c| c.text.as_str()), Some("February"));
}
