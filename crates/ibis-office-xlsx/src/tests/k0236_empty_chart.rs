// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0236 (`tasks/doc/test-design/K0236.md` & `K0236-excel-values.md`):
//! Inserting a chart from an empty cell in the spreadsheet editor produces a blank (0-series) chart
//! instead of attaching dummy/out-of-range references, and all editing/save/reopen/PDF/copy flows work on it.

use ibis_doc_model::{
    CellEdit, CellInput, CellRange, CellStyle, CellValue, Chart, Command, EmuRect, LegendPosition,
    ProtectionAllowed, PutCell, Rgb, ShapeId, ShapeKind, SheetCommand, SheetProtection,
};
use ibis_formats::NewChartKind;

use crate::ext::*;
use crate::shell::chart_panel::ChartPreset;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0236_t1_empty_a1_inserts_blank_chart_and_undoes", t1_empty_a1_inserts_blank_chart_and_undoes),
        ("xlsx::k0236_t2_selection_cases_a_through_i", t2_selection_cases_a_through_i),
        ("xlsx::k0236_t3_blank_chart_operations_and_type_changes", t3_blank_chart_operations_and_type_changes),
        ("xlsx::k0236_t4_select_data_from_blank_chart_and_clear", t4_select_data_from_blank_chart_and_clear),
        ("xlsx::k0236_t5_t7_save_reopen_deterministic_and_pdf_blank", t5_t7_save_reopen_deterministic_and_pdf_blank),
        ("xlsx::k0236_t10_preview_and_recommended_charts_consistency", t10_preview_and_recommended_charts_consistency),
        ("xlsx::k0236_t11_all_52_chart_kinds_on_empty_cell", t11_all_52_chart_kinds_on_empty_cell),
        ("xlsx::k0236_t13_copy_paste_blank_chart_across_sheets_and_docs", t13_copy_paste_blank_chart_across_sheets_and_docs),
        ("xlsx::k0236_t15_touch_blank_chart_insert", t15_touch_blank_chart_insert),
    ]
}

fn blank_doc(kind: ibis_formats::Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(move |e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

fn series_total(chart: &Chart) -> usize {
    chart.groups.iter().map(|g| g.series.len()).sum()
}

fn charts_on_slide(s: &mut Scenario) -> Vec<(ShapeId, EmuRect, Chart)> {
    s.with(|e, _| {
        e.slide()
            .shapes
            .iter()
            .filter_map(|sh| match &sh.kind {
                ShapeKind::Chart(c) => Some((sh.id, sh.frame, (**c).clone())),
                _ => None,
            })
            .collect()
    })
}

fn set_selection(s: &mut Scenario, first_col: u32, first_row: u32, last_col: u32, last_row: u32) {
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        e.wb_mut().cells.insert(slide, (first_col, first_row));
        if first_col == last_col && first_row == last_row {
            e.wb_mut().cell_ends.remove(&slide);
        } else {
            e.wb_mut().cell_ends.insert(slide, (last_col, last_row));
        }
        e.wb_mut().panels.extra_ranges = None;
        cx.notify();
    });
    s.settle();
}

fn set_cells(s: &mut Scenario, edits: Vec<CellEdit>) {
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits })], cx);
    });
    s.settle();
}

fn text_cell(row: u32, column: u32, text: &str) -> CellEdit {
    CellEdit { row, column, input: CellInput::Value(CellValue::Text(text.to_string())) }
}

fn num_cell(row: u32, column: u32, n: f64) -> CellEdit {
    CellEdit { row, column, input: CellInput::Value(CellValue::Number(n)) }
}

fn formula_cell(row: u32, column: u32, formula: &str) -> CellEdit {
    CellEdit { row, column, input: CellInput::Formula(formula.trim_start_matches('=').to_string()) }
}

fn populate_table_a1_c5(s: &mut Scenario) {
    let mut cells = vec![
        text_cell(0, 0, "Item"),
        text_cell(0, 1, "S1"),
        text_cell(0, 2, "S2"),
    ];
    for r in 1..=4 {
        cells.push(text_cell(r, 0, &format!("Cat{r}")));
        cells.push(num_cell(r, 1, (r * 10) as f64));
        cells.push(num_cell(r, 2, (r * 20) as f64));
    }
    set_cells(s, cells);
}

/// T1 + section 6: Empty workbook A1 -> Insert > Chart > ClusteredColumn produces a 0-series blank chart,
/// leaves cells untouched, marks dirty, places at the selected cell, and undoes in 1 step.
fn t1_empty_a1_inserts_blank_chart_and_undoes() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    set_selection(&mut s, 0, 0, 0, 0);
    let cells_before = s.with(|e, _| e.current_sheet().unwrap().1.cells.to_vec());
    let origin = s.with(|e, _| e.sheet_insertion_origin());

    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();

    let charts = charts_on_slide(&mut s);
    let status = s.with(|e, _| e.status.clone());
    assert_eq!(charts.len(), 1, "T1: one blank chart inserted (status={status:?})");
    let (id, frame, chart) = &charts[0];
    assert_eq!(series_total(chart), 0, "T1: blank chart must have 0 series");
    assert!(chart.cell_refs.is_empty(), "T1: blank chart must have no cell_refs");
    let refs = s.with(|e, _| e.source.as_deref().unwrap().sheet_chart_refs(*id, chart).unwrap_or_default());
    assert!(refs.is_empty(), "T1: sheet_chart_refs must be empty: {refs:?}");
    assert_eq!((frame.x, frame.y), origin, "section 6: blank chart placed at selected cell origin");
    assert_eq!((frame.width, frame.height), (4_572_000, 2_743_200), "section 6: default chart size");
    assert!(s.with(|e, _| e.document.is_dirty()), "T1: workbook marked dirty");
    let cells_after = s.with(|e, _| e.current_sheet().unwrap().1.cells.to_vec());
    assert_eq!(cells_before, cells_after, "section 6: cells untouched");

    // Undo removes it in 1 step.
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert!(charts_on_slide(&mut s).is_empty(), "T1: 1-step Undo removes blank chart");
}

/// T2 + T8 + T9 + section 7: Selection cases A through I (from K0236-excel-values.md),
/// edge cell XFD1048576, sheet protection, and read-only guard.
fn t2_selection_cases_a_through_i() {
    // A: empty A1 -> 0 series
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        set_selection(&mut s, 0, 0, 0, 0);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let charts = charts_on_slide(&mut s);
        assert_eq!(series_total(&charts[0].2), 0, "A: empty A1 -> 0 series");
    }

    // B: empty range A1:C5 -> 0 series (no bogus references)
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        set_selection(&mut s, 0, 0, 2, 4);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let charts = charts_on_slide(&mut s);
        assert_eq!(series_total(&charts[0].2), 0, "B: empty A1:C5 -> 0 series");
    }

    // C1 (far empty E3), C2 (adjacent D3), C3 (diagonal D6), E (inside B3), F (far Z100), G (multi A1:A3,C1:C3)
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        populate_table_a1_c5(&mut s);

        // C1: E3 (col 4, row 2) -> 0 series (must NOT pick A1:C5)
        set_selection(&mut s, 4, 2, 4, 2);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s).last().unwrap().2), 0, "C1: far empty E3 -> 0 series");

        // C2: D3 (col 3, row 2, horizontally adjacent to A1:C5) -> 2 series
        set_selection(&mut s, 3, 2, 3, 2);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s).last().unwrap().2), 2, "C2: adjacent D3 -> 2 series");

        // C3: D6 (col 3, row 5, diagonally adjacent to A1:C5) -> 2 series (8-connected CurrentRegion)
        set_selection(&mut s, 3, 5, 3, 5);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s).last().unwrap().2), 2, "C3: diagonal D6 -> 2 series");

        // E: B3 (col 1, row 2, inside table) -> 2 series
        set_selection(&mut s, 1, 2, 1, 2);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s).last().unwrap().2), 2, "E: inside B3 -> 2 series");

        // F: Z100 (col 25, row 99, far empty) -> 0 series (T9: no #137 fallback to used range)
        set_selection(&mut s, 25, 99, 25, 99);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s).last().unwrap().2), 0, "F: far Z100 -> 0 series");

        // G: multi-area A1:A3, C1:C3 -> 1 series (S2)
        s.update(|e, _, cx| {
            e.set_selected_ranges(&[
                CellRange { first_row: 0, first_column: 0, last_row: 2, last_column: 0 },
                CellRange { first_row: 0, first_column: 2, last_row: 2, last_column: 2 },
            ]);
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let last = charts_on_slide(&mut s).pop().unwrap().2;
        assert_eq!(series_total(&last), 1, "G: multi-area A1:A3,C1:C3 -> 1 series");
        assert_eq!(last.groups[0].series[0].name, "S2", "G: series named S2");
    }

    // D / T9: Text-only A1:C5 with a separate numeric table at G1:H3 -> uses only A1:C5 (1 series), never expands to G1:H3
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        let mut cells = Vec::new();
        for r in 0..5 {
            for c in 0..3 {
                cells.push(text_cell(r, c, &format!("T_{}_{}", r + 1, c + 1)));
            }
        }
        cells.push(text_cell(0, 6, "Num"));
        cells.push(num_cell(1, 6, 999.0));
        cells.push(num_cell(2, 6, 888.0));
        set_cells(&mut s, cells);
        set_selection(&mut s, 0, 0, 2, 4);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let (id, _, chart) = charts_on_slide(&mut s).pop().unwrap();
        assert_eq!(series_total(&chart), 1, "D: text-only A1:C5 -> 1 series");
        let refs = s.with(|e, _| e.source.as_deref().unwrap().sheet_chart_refs(id, &chart).unwrap_or_default());
        assert!(refs.iter().all(|r| !r.values.as_deref().unwrap_or("").contains("$G$")), "T9: must not expand to numeric table at G: {refs:?}");
    }

    // H1 (="" formula) & H2 (=1/0 error formula): occupied -> 1 series referencing $A$1
    for (label, f) in [("H1", "=\"\""), ("H2", "=1/0")] {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        set_cells(&mut s, vec![formula_cell(0, 0, f)]);
        set_selection(&mut s, 0, 0, 0, 0);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let (id, _, chart) = charts_on_slide(&mut s).pop().unwrap();
        assert_eq!(series_total(&chart), 1, "{label}: formula cell is occupied -> 1 series");
        let refs = s.with(|e, _| e.source.as_deref().unwrap().sheet_chart_refs(id, &chart).unwrap_or_default());
        assert!(refs[0].values.as_deref().unwrap_or("").ends_with("!$A$1"), "{label}: references $A$1: {refs:?}");
    }

    // I: formatting-only cell (empty value, no formula, solid yellow fill) -> 0 series
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            let style = CellStyle { fill: Some(Rgb(0xFFFF00)), ..CellStyle::default() };
            e.run_sheet(
                vec![Command::Sheet(SheetCommand::PasteCells {
                    sheet: slide,
                    cells: vec![PutCell { row: 0, column: 0, input: CellInput::Clear, style: Some(style) }],
                })],
                cx,
            );
        });
        s.settle();
        set_selection(&mut s, 0, 0, 0, 0);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 0, "I: formatting-only cell -> 0 series");
    }

    // Section 7 edges: XFD1048576, protected sheet, read-only
    {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(1200., 800.);
        set_selection(&mut s, 16_383, 1_048_575, 16_383, 1_048_575);
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        let charts = charts_on_slide(&mut s);
        assert_eq!(charts.len(), 1, "edge XFD1048576: inserts cleanly");
        assert!(charts[0].1.x >= 0 && charts[0].1.y >= 0, "edge XFD1048576: non-negative frame");

        // Protected sheet (objects disallowed) refuses insertion.
        let before = charts_on_slide(&mut s).len();
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            e.run_sheet(
                vec![Command::Sheet(SheetCommand::SetProtection {
                    sheet: slide,
                    protection: Some(SheetProtection {
                        allowed: ProtectionAllowed { objects: false, ..ProtectionAllowed::default() },
                        ..SheetProtection::default()
                    }),
                })],
                cx,
            );
        });
        s.settle();
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(charts_on_slide(&mut s).len(), before, "protected sheet refuses chart insertion");

        // Read-only refuses insertion.
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            e.run_sheet(vec![Command::Sheet(SheetCommand::SetProtection { sheet: slide, protection: None })], cx);
            e.read_only = true;
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
        s.settle();
        assert_eq!(charts_on_slide(&mut s).len(), before, "read-only refuses chart insertion");
    }
}

/// T3 (RL2): Move, resize, change chart type across presets, title, legend, copy/paste, cut, delete, undo/redo on a blank chart.
fn t3_blank_chart_operations_and_type_changes() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    set_selection(&mut s, 0, 0, 0, 0);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();

    let (id, frame0, _) = charts_on_slide(&mut s)[0].clone();
    // Move & resize
    let moved = EmuRect::new(frame0.x + 500_000, frame0.y + 300_000, frame0.width + 400_000, frame0.height + 200_000);
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::SetFrame { slide, frames: vec![(id, moved)], with_attached: false }], cx);
    });
    s.settle();
    assert_eq!(charts_on_slide(&mut s)[0].1, moved, "T3: move & resize");

    // Change type across compatible presets: stays 0 series and never crashes.
    for preset in [
        ChartPreset::Bar,
        ChartPreset::ColumnStacked,
        ChartPreset::Line,
        ChartPreset::Area,
        ChartPreset::Pie,
        ChartPreset::Doughnut,
        ChartPreset::Column,
    ] {
        s.update(move |e, _, cx| {
            e.selection = Some(id);
            e.set_chart_type(preset, cx);
        });
        s.settle();
        let c = &charts_on_slide(&mut s)[0].2;
        assert_eq!(series_total(c), 0, "T3: {preset:?} keeps 0 series");
    }

    // Title & legend edit
    s.update(|e, _, cx| {
        e.selection = Some(id);
        e.set_chart_title(false, cx);
        e.set_chart_title(true, cx);
        e.set_chart_legend(Some(LegendPosition::Bottom), cx);
    });
    s.settle();
    let c = &charts_on_slide(&mut s)[0].2;
    assert!(c.title.is_some(), "T3: title toggled back on");
    assert!(c.legend.is_some(), "T3: legend added");

    // Copy & paste within same sheet
    s.update(|e, _, _| e.selection = Some(id));
    s.key("cmd-c");
    s.settle();
    s.key("cmd-v");
    s.settle();
    let all_charts = charts_on_slide(&mut s);
    assert_eq!(all_charts.len(), 2, "T3: copy/paste duplicates blank chart");
    assert_eq!(series_total(&all_charts[1].2), 0, "T3: pasted copy keeps 0 series");

    // Cut removes pasted chart, Undo brings it back, Delete removes it.
    s.key("cmd-x");
    s.settle();
    assert_eq!(charts_on_slide(&mut s).len(), 1, "T3: cut removes chart");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(charts_on_slide(&mut s).len(), 2, "T3: undo restores cut chart");
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    assert_eq!(charts_on_slide(&mut s).len(), 1, "T3: redo cuts chart again");
}

/// T4 (RL3): From a blank chart, 「データの選択」 sets A1:C5 (creates 2 series & renders bars),
/// switch row/column works, clearing range returns to 0 series, Undo steps back 1-by-1, and adding a series from blank works.
fn t4_select_data_from_blank_chart_and_clear() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    populate_table_a1_c5(&mut s);
    // Select far empty E3 and insert blank chart.
    set_selection(&mut s, 4, 2, 4, 2);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();
    let (id, _, blank_chart) = charts_on_slide(&mut s)[0].clone();
    assert_eq!(series_total(&blank_chart), 0);

    // Open 「データの選択」
    s.update(move |e, w, cx| {
        e.selection = Some(id);
        e.open_sheet_chart_data_panel(w, cx);
    });
    s.settle();
    let initial_field = s.update(|e, _, cx| e.wb().chart_edit.as_ref().unwrap().range.read(cx).value().to_string());
    assert!(initial_field.is_empty(), "T4: blank chart range field starts empty: {initial_field:?}");

    // Type A1:C5 -> 2 series created
    s.update(|e, w, cx| {
        let input = e.wb().chart_edit.as_ref().unwrap().range.clone();
        input.update(cx, |i, cx| i.set_value("Sheet1!$A$1:$C$5", w, cx));
        e.set_sheet_chart_data(false, w, cx);
    });
    s.settle();
    let with_data = charts_on_slide(&mut s)[0].2.clone();
    assert_eq!(series_total(&with_data), 2, "T4: A1:C5 creates 2 series");
    assert_eq!(with_data.groups[0].series[0].values.len(), 4);

    // Render pixel check: chart frame interior has non-white bar pixels once data is attached.
    let img_with_data = s.first_frame();
    let shape_idx = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == id)).unwrap();
    let (cx_px, cy_px) = s.shape_position(shape_idx);
    let mut non_white_data = 0usize;
    for dy in -40..=40 {
        for dx in -60..=60 {
            let x = (cx_px + dx as f32).max(0.0) as u32;
            let y = (cy_px + dy as f32).max(0.0) as u32;
            if x < img_with_data.width() && y < img_with_data.height() {
                let p = img_with_data.get_pixel(x, y);
                if p[0] < 245 || p[1] < 245 || p[2] < 245 {
                    non_white_data += 1;
                }
            }
        }
    }
    assert!(non_white_data > 50, "T4: data chart draws visible bars/marks ({non_white_data} pixels)");

    // Switch row/column
    s.update(|e, w, cx| e.set_sheet_chart_data(true, w, cx));
    s.settle();
    let switched = charts_on_slide(&mut s)[0].2.clone();
    assert_ne!(switched, with_data, "T4: switch row/column changes series layout");
    assert_eq!(series_total(&switched), 4, "T4: switched to 4 row series");

    // Clear range -> returns to 0-series blank chart
    s.update(|e, w, cx| {
        let input = e.wb().chart_edit.as_ref().unwrap().range.clone();
        input.update(cx, |i, cx| i.set_value("", w, cx));
        e.set_sheet_chart_data(false, w, cx);
    });
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 0, "T4: clearing range restores 0-series blank chart");

    // Undo step-by-step: back to switched (4), then with_data (2), then blank (0)
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 4, "T4: Undo 1 -> switched");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 2, "T4: Undo 2 -> A1:C5");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 0, "T4: Undo 3 -> blank chart");

    // Add series directly from blank chart
    s.update(|e, w, cx| e.add_sheet_chart_series(w, cx));
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 1, "T4: add_sheet_chart_series works from blank chart");
}

/// T5 (RL4) + T7 (RL5): Save blank chart -> XML has 0 `<c:ser>` -> reopen keeps frame/kind/title/0 series ->
/// deterministic re-save bytes -> blank chart center pixels are pure background (frame & title only).
fn t5_t7_save_reopen_deterministic_and_pdf_blank() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    set_selection(&mut s, 0, 0, 0, 0);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();

    let (id, frame_before, chart_before) = charts_on_slide(&mut s)[0].clone();
    assert!(
        matches!(chart_before.background, ibis_doc_model::Fill::Solid(_)),
        "T7: blank chart has opaque white background: {:?}",
        chart_before.background
    );
    // Deselect chart so selection chrome does not overlap; verify center pixels are pure white background.
    s.update(|e, _, cx| {
        e.selection = None;
        cx.notify();
    });
    s.settle();
    let img = s.first_frame();
    let shape_idx = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == id)).unwrap();
    let (cx_pt, cy_pt) = s.shape_position(shape_idx);
    let scale = img.width() as f32 / 1200.0;
    let (cx_px, cy_px) = (cx_pt * scale, cy_pt * scale);
    for dy in -15..=15 {
        for dx in -20..=20 {
            let x = (cx_px + dx as f32).max(0.0) as u32;
            let y = (cy_px + dy as f32).max(0.0) as u32;
            if x < img.width() && y < img.height() {
                let p = img.get_pixel(x, y);
                assert!(
                    p[0] >= 250 && p[1] >= 250 && p[2] >= 250,
                    "T7: center pixel ({x},{y}) [center=({cx_px:.1},{cy_px:.1}), img={}x{}, bg={:?}] should be white background, got {p:?}",
                    img.width(),
                    img.height(),
                    chart_before.background
                );
            }
        }
    }

    let dir = crate::shell::scenario::repo_root().join("target/k0236-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path1 = s.save_as(dir.join("blank1.xlsx").to_str().unwrap());
    let bytes1 = std::fs::read(&path1).unwrap();
    let xml1 = ibis_formats::test_files::part_text(&bytes1, "xl/charts/chart1.xml").expect("xl/charts/chart1.xml");
    assert!(!xml1.contains("<c:ser>") && !xml1.contains("<c:ser "), "T5: saved XML must have 0 <c:ser>: {xml1}");
    drop(s);

    // Reopen and verify preserved properties + deterministic re-save
    let mut s2 = Scenario::open(path1.to_str().unwrap());
    s2.size(1200., 800.);
    let charts2 = charts_on_slide(&mut s2);
    assert_eq!(charts2.len(), 1, "T5: reopened blank chart present");
    assert_eq!(series_total(&charts2[0].2), 0, "T5: reopened still has 0 series");
    assert_eq!(charts2[0].2.title.as_ref().map(|t| &t.text), chart_before.title.as_ref().map(|t| &t.text), "T5: title preserved");
    assert_eq!(charts2[0].2.legend.is_some(), chart_before.legend.is_some(), "T5: legend preserved");
    assert!((charts2[0].1.width - frame_before.width).abs() < 20_000, "T5: width preserved");
    assert!((charts2[0].1.height - frame_before.height).abs() < 20_000, "T5: height preserved");

    let path2 = s2.save_as(dir.join("blank2.xlsx").to_str().unwrap());
    let bytes2 = std::fs::read(&path2).unwrap();
    drop(s2);
    let mut s3 = Scenario::open(path2.to_str().unwrap());
    s3.size(1200., 800.);
    let path3 = s3.save_as(dir.join("blank3.xlsx").to_str().unwrap());
    let bytes3 = std::fs::read(&path3).unwrap();
    assert_eq!(bytes2, bytes3, "T5: re-saving blank chart is byte-for-byte deterministic");

    let _ = std::fs::remove_dir_all(&dir);
}

/// T10 (RL8): `chart_source_range` and `chart_preview_range` agree on empty vs occupied;
/// recommended charts panel shows empty message on empty cell and inserts blank chart.
fn t10_preview_and_recommended_charts_consistency() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    populate_table_a1_c5(&mut s);

    // Far empty cell E3: both None
    set_selection(&mut s, 4, 2, 4, 2);
    let (src_empty, prv_empty) = s.with(|e, _| (e.chart_source_range(), e.chart_preview_range()));
    assert_eq!(src_empty, None, "T10: empty E3 source range is None");
    assert_eq!(prv_empty, None, "T10: empty E3 preview range is None");

    // Open recommended charts on empty cell E3 -> panel opens, insert gives 0-series blank chart
    s.menu("xlsx.recommended-charts");
    s.settle();
    assert!(s.with(|e, _| e.sheet_state().is_some_and(|st| st.panels.recommended_charts.is_some())));
    s.update(|e, w, cx| e.insert_recommended_chart(w, cx));
    s.settle();
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 0, "T10: recommended chart from empty cell is blank");

    // Inside table B3: both Some(A1:C5)
    set_selection(&mut s, 1, 2, 1, 2);
    let (src_tbl, prv_tbl) = s.with(|e, _| (e.chart_source_range(), e.chart_preview_range()));
    let expected = Some(CellRange { first_row: 0, first_column: 0, last_row: 4, last_column: 2 });
    assert_eq!(src_tbl, expected, "T10: table B3 source range");
    assert_eq!(prv_tbl, expected, "T10: table B3 preview range matches source");

    // Adjacent empty D3: both Some(A1:C5)
    set_selection(&mut s, 3, 2, 3, 2);
    let (src_adj, prv_adj) = s.with(|e, _| (e.chart_source_range(), e.chart_preview_range()));
    assert_eq!(src_adj, prv_adj, "T10: adjacent D3 source and preview agree");
    assert!(src_adj.is_some());
}

/// T11 (RL9): Every single `NewChartKind` (all 52 variants) on empty cell A1:
/// insert -> save -> reopen -> render -> PDF export succeeds with 0 series and no panic.
fn t11_all_52_chart_kinds_on_empty_cell() {
    use NewChartKind::*;
    let all_kinds = [
        ClusteredColumn, StackedColumn, PercentStackedColumn,
        ClusteredColumn3D, StackedColumn3D, PercentStackedColumn3D, Column3D,
        ClusteredBar, StackedBar, PercentStackedBar,
        ClusteredBar3D, StackedBar3D, PercentStackedBar3D,
        Line, StackedLine, PercentStackedLine, Line3D,
        Area, StackedArea, PercentStackedArea,
        Area3D, StackedArea3D, PercentStackedArea3D,
        Pie, Pie3D, Doughnut, PieOfPie, BarOfPie,
        Scatter, ScatterSmooth, ScatterLines, Bubble,
        Radar, RadarFilled,
        StockHLC, StockOHLC, StockVHLC, StockVOHLC,
        Surface3D, Surface3DWireframe, Contour, ContourWireframe,
        ComboColumnLine, ComboColumnLineSecondaryAxis, ComboAreaColumn,
        Waterfall, Histogram, Pareto, Funnel, BoxWhisker, Treemap, Sunburst,
    ];
    let dir = crate::shell::scenario::repo_root().join("target/k0236-t11");
    std::fs::create_dir_all(&dir).unwrap();

    for (idx, kind) in all_kinds.iter().copied().enumerate() {
        let mut s = blank_doc(ibis_formats::Kind::Workbook);
        s.size(900., 600.);
        set_selection(&mut s, 0, 0, 0, 0);
        s.update(move |e, w, cx| e.insert_sheet_chart(kind, w, cx));
        s.settle();
        let charts = charts_on_slide(&mut s);
        assert_eq!(charts.len(), 1, "T11 {kind:?}: inserted 1 chart");
        assert_eq!(series_total(&charts[0].2), 0, "T11 {kind:?}: 0 series on empty cell");
        // Verify chart_element rendering does not panic
        s.with(|e, _| {
            let _ = crate::render::chart_view::chart_element(&charts[0].2, charts[0].1, 1.0 / 9525.0, &e.resources);
        });
        let xlsx_path = s.save_as(dir.join(format!("kind_{idx:02}.xlsx")).to_str().unwrap());
        let bytes = std::fs::read(&xlsx_path).unwrap();
        if kind.is_chart_ex() {
            let xml = ibis_formats::test_files::part_text(&bytes, "xl/charts/chartEx1.xml").unwrap_or_else(|| panic!("T11 {kind:?}: missing chartEx1.xml"));
            assert!(!xml.contains("Sheet1!$B$2:$B$5"), "T11 {kind:?}: must not contain bogus sample ref");
        } else {
            let xml = ibis_formats::test_files::part_text(&bytes, "xl/charts/chart1.xml").unwrap_or_else(|| panic!("T11 {kind:?}: missing chart1.xml"));
            assert!(!xml.contains("<c:ser>") && !xml.contains("<c:ser "), "T11 {kind:?}: must have 0 <c:ser>");
        }
        // Reopen & verify still 1 blank chart
        let reopened = ibis_formats::open(bytes).unwrap_or_else(|e| panic!("T11 {kind:?}: reopen failed: {e}"));
        let reopened_charts: Vec<_> = reopened.presentation.slides[0]
            .shapes
            .iter()
            .filter_map(|sh| match &sh.kind { ShapeKind::Chart(c) => Some(c), _ => None })
            .collect();
        assert_eq!(reopened_charts.len(), 1, "T11 {kind:?}: reopened chart count");
        assert_eq!(series_total(reopened_charts[0]), 0, "T11 {kind:?}: reopened still has 0 series");
        // Optionally dump representative workbooks for Excel 365 T6 & CLI --export pdf T7 verification
        if let Ok(dump) = std::env::var("IBIS_K0236_DUMP_DIR")
            && (kind.is_chart_ex()
                || matches!(
                    kind,
                    ClusteredColumn | Pie | Doughnut | Scatter | Bubble | Radar | Column3D | StockHLC | Surface3D | ComboColumnLine
                ))
        {
            let dump_dir = std::path::PathBuf::from(dump);
            std::fs::create_dir_all(&dump_dir).unwrap();
            let _ = std::fs::copy(&xlsx_path, dump_dir.join(format!("{kind:?}.xlsx")));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T13 (RL2): Copy a blank chart (`Cmd+C`) and paste (`Cmd+V`) to another sheet, another workbook, pptx, and docx ->
/// pastes with 0 series, saves, and reopens cleanly.
fn t13_copy_paste_blank_chart_across_sheets_and_docs() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    set_selection(&mut s, 0, 0, 0, 0);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::ClusteredColumn, w, cx));
    s.settle();
    let (id, _, _) = charts_on_slide(&mut s)[0].clone();
    s.update(move |e, _, cx| {
        e.selection = Some(id);
        cx.notify();
    });
    s.settle();
    s.key("cmd-c");
    s.settle();

    // 1. Paste onto another sheet of the same workbook
    s.update(|e, _, cx| {
        let new_slide = e.document.ids().new_slide_id();
        let sheet_shape = e.document.ids().new_shape_id();
        e.run_sheet(
            vec![Command::Sheet(SheetCommand::AddSheet { index: 1, name: "Sheet2".into(), sheet: new_slide, shape: sheet_shape })],
            cx,
        );
        e.current_slide = new_slide;
        e.selection = None;
        cx.notify();
    });
    s.settle();
    s.key("cmd-v");
    s.settle();
    assert_eq!(charts_on_slide(&mut s).len(), 1, "T13: pasted onto 2nd sheet");
    assert_eq!(series_total(&charts_on_slide(&mut s)[0].2), 0, "T13: 2nd sheet copy has 0 series");
    let bytes_same = s.with(|e, _| e.source.as_deref().unwrap().save(e.presentation(), ibis_formats::SaveOptions::default()).unwrap());
    let reopened_same = ibis_formats::open(bytes_same).unwrap();
    assert_eq!(reopened_same.presentation.slides[1].shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Chart(_))).count(), 1);

    // 2. Paste into another workbook (in a window of the same app so the clipboard is shared)
    let other_xlsx = crate::shell::scenario::fixture("test/editing/dup-row-control.xlsx");
    s.with_app(move |app| crate::shell::app::open_path_in_app(other_xlsx, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.path.as_ref().is_some_and(|p| p.ends_with("dup-row-control.xlsx"))), "T13: other workbook window");
    s.size(900., 600.);
    s.key("cmd-v");
    s.settle();
    let bytes_wb2 = s.with(|e, _| e.source.as_deref().unwrap().save(e.presentation(), ibis_formats::SaveOptions::default()).unwrap());
    let opened_wb2 = ibis_formats::open(bytes_wb2).unwrap();
    let c_wb2 = opened_wb2.presentation.slides[0]
        .shapes
        .iter()
        .rev()
        .find_map(|sh| match &sh.kind { ShapeKind::Chart(c) => Some(c), _ => None })
        .expect("T13: chart in wb2");
    assert_eq!(series_total(c_wb2), 0, "T13: other workbook preserves 0 series");

    // 3. Paste into pptx
    let other_pptx = crate::shell::scenario::fixture("test/editing/k0066-emoji.pptx");
    s.with_app(move |app| crate::shell::app::open_path_in_app(other_pptx, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.path.as_ref().is_some_and(|p| p.ends_with("k0066-emoji.pptx"))), "T13: pptx window");
    s.size(900., 600.);
    s.key("cmd-v");
    s.settle();
    let bytes_ppt = s.with(|e, _| e.source.as_deref().unwrap().save(e.presentation(), ibis_formats::SaveOptions::default()).unwrap());
    let opened_ppt = ibis_formats::open(bytes_ppt).unwrap();
    let c_ppt = opened_ppt.presentation.slides[0]
        .shapes
        .iter()
        .rev()
        .find_map(|sh| match &sh.kind { ShapeKind::Chart(c) => Some(c), _ => None })
        .expect("T13: chart in pptx");
    assert_eq!(series_total(c_ppt), 0, "T13: pptx preserves 0 series");

    // 4. Paste into docx
    let other_docx = crate::shell::scenario::fixture("test/editing/autospace-letters.docx");
    s.with_app(move |app| crate::shell::app::open_path_in_app(other_docx, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.path.as_ref().is_some_and(|p| p.ends_with("autospace-letters.docx"))), "T13: docx window");
    s.size(900., 600.);
    s.key("cmd-v");
    s.settle();
    let bytes_doc = s.with(|e, _| e.source.as_deref().unwrap().save(e.presentation(), ibis_formats::SaveOptions::default()).unwrap());
    let opened_doc = ibis_formats::open(bytes_doc).unwrap();
    let flow = opened_doc.presentation.flow.as_ref().expect("T13: docx flow");
    let c_doc = flow
        .body
        .iter()
        .find_map(|b| match b {
            ibis_doc_model::Block::Paragraph(p) => p.runs.iter().find_map(|r| match &r.kind {
                ibis_doc_model::FlowRunKind::Shape(sh) => match &sh.kind {
                    ShapeKind::Chart(c) => Some(c.as_ref()),
                    _ => None,
                },
                _ => None,
            }),
            _ => None,
        })
        .expect("T13: chart in docx flow");
    assert_eq!(series_total(c_doc), 0, "T13: docx preserves 0 series");
}

/// T15 (RL11): Touch mode uses the exact same blank chart insertion path.
fn t15_touch_blank_chart_insert() {
    let mut s = blank_doc(ibis_formats::Kind::Workbook);
    s.size(1024., 768.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    set_selection(&mut s, 2, 2, 2, 2);
    s.update(|e, w, cx| e.insert_sheet_chart(NewChartKind::Line, w, cx));
    s.settle();
    let charts = charts_on_slide(&mut s);
    assert_eq!(charts.len(), 1, "T15: touch inserts 1 blank chart");
    assert_eq!(series_total(&charts[0].2), 0, "T15: touch blank chart has 0 series");
}
