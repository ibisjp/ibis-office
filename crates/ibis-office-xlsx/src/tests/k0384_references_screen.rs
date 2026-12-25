// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0384, K0382 on the screen: a chart put in and not yet saved, and a pivot table, read the cells they read after rows are put in above
//! those and their sheet is renamed, when the file is opened again. (`crates/ibis-formats/tests/k0384_chart_references.rs`,
//! `k0382_pivot_source.rs`: every change, undone and done again.)
use super::SheetSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::sheet_command::SheetCommand;
use ibis_doc_model::{Command, ShapeKind};
use ibis_formats::NewChartKind;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0384_a_new_chart_and_a_pivot_table_read_the_moved_cells", moved)]
}

/// What the charts and the pivot tables of the workbook read, and the values the charts show.
fn read(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let mut out = Vec::new();
        for slide in &e.presentation().slides {
            for shape in &slide.shapes {
                match &shape.kind {
                    ShapeKind::Chart(c) => {
                        let values: Vec<_> = c.groups.iter().flat_map(|g| &g.series).map(|s| s.values.iter().map(|v| v.map(|v| v.0)).collect::<Vec<_>>()).collect();
                        out.push(format!("{:?} {values:?}", c.cell_refs));
                    }
                    ShapeKind::Sheet(sheet) => out.extend(sheet.pivots.iter().map(|p| format!("{:?} {:?}", p.source, p.location))),
                    _ => {}
                }
            }
        }
        out
    })
}

fn moved() {
    let mut s = Scenario::open("test/fixtures/k0382-pivot/pivot.xlsx");
    s.update(|e, window, cx| {
        let data = e.presentation().slides.iter().find(|s| s.name.as_deref() == Some("Data")).unwrap().id;
        e.select_slide(data, window, cx);
    });
    s.click_cell("A1");
    for key in ["shift-right", "shift-down", "shift-down", "shift-down", "shift-down"] {
        s.key(key);
    }
    s.update(|e, window, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, window, cx));
    let before = read(&mut s);
    assert_eq!(before.len(), 2, "{before:?}");
    // Two rows selected: two rows are put in.
    s.click_cell("A1");
    s.key("shift-down");
    s.menu("xlsx.insert-row-above");
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::RenameSheet { sheet, name: "it's new".into() })], cx);
    });
    let after = read(&mut s);
    assert!(after.iter().any(|t| t.contains("$B$4:$B$7") && t.contains("it''s new") && t.contains("[Some(1.0), Some(2.0), Some(3.0), Some(4.0)]")), "{after:?}");
    assert!(after.iter().any(|t| t.contains("\"it's new\"") && t.contains("first_row: 2")), "{after:?}");
    s.save_as("k0384.xlsx");
    s.reload_saved();
    assert_eq!(read(&mut s), after);
}
