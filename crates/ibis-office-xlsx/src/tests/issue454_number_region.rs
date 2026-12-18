// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #454 (`tasks/doc/test-design/issue-454-number-field-decimal-separator.md`), T13: the number fields of the workbook screen's dialogs and panes in a
//! region with the decimal comma.
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::{Scenario, button_probe as probe};
use crate::shell::text_field_registry::painted_fields;
use gpui_kit::Entity;
use gpui_kit::component::input::InputState;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::{ControlKind, ShapeKind};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::issue454_xlsx_dialogs_and_panels_comma_region", dialogs_and_panes)]
}

fn value(s: &mut Scenario, input: &Entity<InputState>) -> String {
    let input = input.clone();
    s.with(move |_, cx| input.read(cx).value().to_string())
}

fn type_over(s: &mut Scenario, input: &Entity<InputState>, text: &str, key: &str) {
    let field = input.clone();
    s.update(move |_, w, cx| {
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        })
    });
    s.settle();
    s.type_text(text);
    if !key.is_empty() {
        s.key(key);
    }
    s.settle();
    s.settle();
}

fn fraction(text: &str, separator: char) -> bool {
    text.split_once(separator).is_some_and(|(a, b)| a.ends_with(|c: char| c.is_ascii_digit()) && b.starts_with(|c: char| c.is_ascii_digit()))
}

/// No field on the screen has a number with `.`; the texts.
fn only_commas(s: &mut Scenario, what: &str) -> Vec<String> {
    let texts = painted_numbers(s, what);
    assert!(!texts.is_empty(), "{what}: no field is on the screen");
    texts
}

/// As `only_commas`, for a tab that may have no field.
fn painted_numbers(s: &mut Scenario, what: &str) -> Vec<String> {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let fields = s.update(|_, w, cx| painted_fields(w, cx));
    let texts: Vec<String> = fields.iter().map(|f| value(s, f)).collect();
    let wrong: Vec<&String> = texts.iter().filter(|t| fraction(t, '.')).collect();
    assert!(wrong.is_empty(), "{what}: {wrong:?} in {texts:?}");
    texts
}

fn press(s: &mut Scenario, id: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = probe::bounds(id).unwrap_or_else(|| panic!("{id} is not on the screen"));
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

fn dialogs_and_panes() {
    let _probe = probe::Probe::new();
    with_region(Region::named("de-DE").unwrap(), || {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1500., 1300.);
        s.simulate_window_active(true);

        // The height of a row and the width of a column.
        let sizes = |s: &mut Scenario| {
            s.with(|e, _| {
                let (_, sheet) = e.current_sheet().expect("a sheet");
                (sheet.rows[3], sheet.columns[1])
            })
        };
        s.click_cell("B4");
        for (typed, rows) in [("22,5", true), ("24.5", true), ("10,5", false), ("12.25", false)] {
            s.update(|e, w, cx| if rows { e.open_row_height_panel(w, cx) } else { e.open_column_width_panel(w, cx) });
            s.settle();
            only_commas(&mut s, "the size of rows and columns");
            let field = s.with(|e, _| e.wb().panels.row_col_size.as_ref().unwrap().value.clone());
            type_over(&mut s, &field, typed, "enter");
            let number: f64 = typed.replace(',', ".").parse().unwrap();
            let (row, column) = sizes(&mut s);
            let (now, unit) = if rows { (row, 12_700.) } else { (column, 12_700. * 6.4) };
            assert!((now as f64 - number * unit).abs() <= 1., "{typed}: {now}");
            // Opened again the field has the number with the comma, and Enter without an edit writes nothing.
            s.update(|e, w, cx| if rows { e.open_row_height_panel(w, cx) } else { e.open_column_width_panel(w, cx) });
            s.settle();
            let field = s.with(|e, _| e.wb().panels.row_col_size.as_ref().unwrap().value.clone());
            assert_eq!(value(&mut s, &field), typed.replace('.', ","));
            s.key("enter");
            s.settle();
            assert_eq!(sizes(&mut s), (row, column), "{typed}: Enter without an edit");
        }
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // A chart: the pane on each tab, the scale of its values, and a series.
        let chart = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Chart(_))).unwrap().id);
        s.update(move |e, w, cx| {
            e.selection = Some(chart);
            e.change_sheet_chart(
                |c| {
                    if let Some(axis) = c.axes.iter_mut().find(|a| a.kind == ibis_doc_model::chart::AxisKind::Value) {
                        axis.min = Some(ibis_doc_model::chart::Number(0.5));
                    }
                },
                cx,
            );
            e.open_sheet_chart_panel(w, cx);
        });
        s.settle();
        let mut numbers = 0;
        for tab in 0..3 {
            for axis in 0..4 {
                s.update(move |e, _, cx| {
                    if let Some(p) = e.wb_mut().chart_edit.as_mut() {
                        p.tab = tab;
                        p.axis_tab = axis;
                        p.detail_open = [true; 3];
                    }
                    cx.notify();
                });
                s.settle();
                // (Not every tab has a number: the first, and an axis the chart does not have.)
                numbers += painted_numbers(&mut s, &format!("the chart's tab {tab} {axis}")).len();
            }
        }
        assert!(numbers > 4, "the fields of the chart's pane: {numbers}");
        // The axis of the values.
        s.update(|e, _, cx| {
            if let Some(p) = e.wb_mut().chart_edit.as_mut() {
                (p.tab, p.axis_tab) = (1, 1);
            }
            cx.notify();
        });
        s.settle();
        let (min, max) = s.with(|e, _| {
            let p = e.wb().chart_edit.as_ref().unwrap();
            (p.min.clone(), p.max.clone())
        });
        assert_eq!(value(&mut s, &min), "0,5");
        for (typed, number) in [("1,5", 1.5), ("2.25", 2.25)] {
            type_over(&mut s, &min, typed, "");
            type_over(&mut s, &max, "1.000.000,5", "");
            s.update(|e, _, cx| e.apply_sheet_chart_panel(cx));
            s.settle();
            let scale = s.with(move |e, _| match &e.slide().shape(chart).unwrap().kind {
                ShapeKind::Chart(c) => c.axes.iter().find(|a| a.kind == ibis_doc_model::chart::AxisKind::Value).map(|a| (a.min.map(|n| n.0), a.max.map(|n| n.0))),
                _ => None,
            });
            assert_eq!(scale, Some((Some(number), Some(1_000_000.5))), "{typed}");
        }
        // Enter and leaving the field write the number that was read: 1,234 is 1234 in en-US (a group), never 1.234 the next time.
        let scale = |s: &mut Scenario| {
            s.with(move |e, _| match &e.slide().shape(chart).unwrap().kind {
                ShapeKind::Chart(c) => c.axes.iter().find(|a| a.kind == ibis_doc_model::chart::AxisKind::Value).and_then(|a| a.min).map(|n| n.0),
                _ => None,
            })
        };
        type_over(&mut s, &min, "2.5", "enter");
        assert_eq!((scale(&mut s), value(&mut s, &min).as_str()), (Some(2.5), "2,5"));
        with_region(Region::named("en-US").unwrap(), || {
            s.update(|_, _, cx| cx.notify());
            s.settle();
            type_over(&mut s, &min, "1,234", "enter");
            assert_eq!((scale(&mut s), value(&mut s, &min).as_str()), (Some(1234.), "1234"));
            s.update(|e, _, cx| e.apply_sheet_chart_panel(cx));
            assert_eq!(scale(&mut s), Some(1234.));
        });
        s.update(|_, _, cx| cx.notify());
        s.settle();
        type_over(&mut s, &min, "2,25", "enter");
        assert_eq!(scale(&mut s), Some(2.25));
        s.update(|e, w, cx| e.open_chart_series_editor(Some(0), w, cx));
        s.settle();
        for tab in 0..4 {
            s.update(move |e, _, cx| {
                if let Some(edit) = e.wb_mut().chart_edit.as_mut().and_then(|p| p.series_editor.as_mut()) {
                    edit.tab = tab;
                }
                cx.notify();
            });
            s.settle();
            only_commas(&mut s, &format!("the series' tab {tab}"));
        }
        let (color, width) = s.with(|e, _| {
            let edit = e.wb().chart_edit.as_ref().unwrap().series_editor.as_ref().unwrap();
            (edit.stroke.clone(), edit.line_width.clone())
        });
        // (The tab of the line; a line with no colour is no line, and has no width.)
        s.update(|e, _, cx| {
            if let Some(edit) = e.wb_mut().chart_edit.as_mut().and_then(|p| p.series_editor.as_mut()) {
                edit.tab = 1;
            }
            cx.notify();
        });
        s.settle();
        type_over(&mut s, &color, "#FF0000", "");
        type_over(&mut s, &width, "2,25", "");
        s.update(|e, w, cx| e.apply_chart_series_editor(w, cx));
        s.settle();
        s.update(|e, w, cx| e.open_chart_series_editor(Some(0), w, cx));
        s.settle();
        let width = s.with(|e, _| e.wb().chart_edit.as_ref().unwrap().series_editor.as_ref().unwrap().line_width.clone());
        assert_eq!(value(&mut s, &width), "2,25", "the width of the line");
        s.update(|e, w, cx| e.cancel_chart_series_editor(w, cx));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // The analysis tools: each tool's numbers as they are offered, and read with both separators.
        s.update(|e, w, cx| e.open_analysis_panel(w, cx));
        s.settle();
        only_commas(&mut s, "the analysis tools");
        assert_eq!(crate::analysis_panel::number_of("0,05"), Some(0.05));
        assert_eq!(crate::analysis_panel::number_of("0.05"), Some(0.05));
        assert_eq!(crate::analysis_panel::number_of("0,,05"), None);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // A form control: 10,5 pt is not 10 pt.
        s.update(|e, w, cx| {
            e.insert_form_control(ControlKind::Button, cx);
            let id = e.slide().shapes.last().unwrap().id;
            e.selection = Some(id);
            e.open_control_properties_panel(w, cx);
        });
        s.settle();
        only_commas(&mut s, "a form control");
        let control = s.with(|e, _| e.slide().shapes.last().unwrap().id);
        let size = s.with(|e, _| e.wb().panels.control_properties.as_ref().unwrap().font_size.clone());
        type_over(&mut s, &size, "10,5", "");
        s.update(|e, w, cx| e.apply_control_properties_panel(w, cx));
        s.settle();
        let font = s.with(move |e, _| match &e.slide().shape(control).unwrap().kind {
            ShapeKind::Control(c) => c.font_size,
            _ => None,
        });
        assert_eq!(font, Some(1050));
        s.update(move |e, w, cx| {
            e.selection = Some(control);
            e.open_control_properties_panel(w, cx);
        });
        s.settle();
        assert!(only_commas(&mut s, "a form control").contains(&"10,5".to_owned()));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // The format of cells (the fields that follow the cell) and the pane of a shape.
        s.click_cell("B4");
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        let size = s.with(|e, _| e.custom_format_fields().expect("the format of cells")).input("size").expect("the size");
        type_over(&mut s, &size, "13,5", "enter");
        assert_eq!(s.with(|e, _| e.current_style().font_size), 1350);
        only_commas(&mut s, "the format of cells");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
        let shape = s.update(|e, _, cx| e.insert_sheet_shape("rect", cx));
        s.update(move |e, w, cx| {
            e.selection = Some(shape);
            e.open_sheet_frame_panel(w, cx);
        });
        s.settle();
        only_commas(&mut s, "the pane of a shape");
        let frame = move |s: &mut Scenario| s.with(move |e, _| e.slide().shape(shape).unwrap().frame);
        let width = s.with(|e, _| e.frame_panel_field(1)).expect("the width");
        for (typed, emu) in [("12,5", 4_500_000), ("8.5", 3_060_000)] {
            type_over(&mut s, &width, typed, "enter");
            assert_eq!(frame(&mut s).width, emu, "{typed}");
            assert_eq!(value(&mut s, &width), typed.replace('.', ","));
        }
        press(&mut s, "xlsx-shape-format-width-up");
        let stepped = value(&mut s, &width);
        assert!(fraction(&stepped, ','), "{stepped}");
        let now = frame(&mut s);
        type_over(&mut s, &width, &stepped, "enter");
        assert_eq!(frame(&mut s), now, "the text the step wrote is the number");
    });
}
