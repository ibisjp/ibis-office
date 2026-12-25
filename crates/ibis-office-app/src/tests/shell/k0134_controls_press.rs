// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0134 (docs/rule/uiDesignRule.md 1): the radios and check boxes of the dialogs and panels went through `radio_group_row` / `checkbox_row`; every one of them is pressed by its
//! rendered place (`button_probe::click`, which scrolls the dialog or the pane to it) and must change: a check box flips, a radio is on after the press. A control that
//! closes or rebuilds the panel counts as changed, a question it asks is answered by Escape. One runner (`press_every_control`) for every panel, which only has to be opened: it
//! scrolls the dialog or the pane from top to bottom, presses what each page shows, and keeps the keys it pressed. The controls are the ones the frame drew
//! (`button_probe::toggles`, recorded by `chrome::radio_button`, `chrome::checkbox_button` and `chrome::Checkbox`).
//!
//! The rule: every id of a radio or check box in a file a panel test claims (`CLAIMS`) is pressed by that test, or named in its skip list with the reason. The files that are
//! converted but claimed by no test are listed in `UNCLAIMED`, and the rule test `k0134_every_converted_control_is_pressed` fails when a file with radios or check boxes in a
//! row is in neither (the list shrinks as the panels are covered; `scripts/audit-converted-controls.py` makes the same list).
use crate::docx::ext::*;
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use std::collections::BTreeSet;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0134_press_docx_print_panel_controls", docx_print),
        ("shell::k0134_press_docx_picture_panel_controls", docx_picture),
        ("shell::k0134_press_xlsx_chart_panel_controls", xlsx_chart),
        ("shell::k0134_press_xlsx_pivot_options_controls", xlsx_pivot_options),
        ("shell::k0134_press_xlsx_pivot_group_controls", xlsx_pivot_group),
        ("shell::k0134_press_xlsx_sparkline_controls", xlsx_sparkline),
        ("shell::k0134_press_xlsx_table_design_controls", xlsx_table_design),
        ("shell::k0134_press_xlsx_find_controls", xlsx_find),
        ("shell::k0134_press_xlsx_sort_ask_controls", xlsx_sort_ask),
        ("shell::k0134_table_design_pane_keeps_the_selection", xlsx_table_design_selection),
        ("shell::k0134_press_docx_find_controls", docx_find),
        ("shell::k0134_press_pptx_print_controls", pptx_print),
        ("shell::k0134_press_docx_compress_controls", docx_compress),
        ("shell::k0134_press_docx_paragraph_controls", docx_paragraph),
        ("shell::k0134_press_pptx_show_panel_controls", pptx_show),
        ("shell::k0134_press_docx_merge_controls", docx_merge),
        ("shell::k0134_press_pptx_animation_options_controls", pptx_animation),
        ("shell::k0134_press_settings_dialog_controls", settings),
        ("shell::k0134_press_docx_ruby_controls", docx_ruby),
        ("shell::k0134_press_xlsx_verifiable_credentials_controls", xlsx_verifiable_credentials),
        ("shell::k0134_press_pdf_redaction_controls", pdf_redaction),
        ("shell::k0134_press_xlsx_vba_userform_controls", xlsx_vba_userform),
        ("shell::k0134_every_converted_control_is_pressed", rule),
    ]
}

/// The files (under `crates/`) whose radios and check boxes a test presses: (the test, the files, the ids it leaves out with the reason).
const CLAIMS: &[(&str, &[&str], &[(&str, &str)])] = &[
    ("docx_print", &["ibis-office-docx/src/print_panel.rs"], &[("docx-print-range-selection", "refused while nothing is selected")]),
    ("docx_picture", &["ibis-office-docx/src/picture_panel.rs"], &[]),
    ("xlsx_pivot_options", &["ibis-office-xlsx/src/pivot_options.rs"], &[]),
    ("xlsx_pivot_group", &["ibis-office-xlsx/src/pivot_group.rs"], &[]),
    ("xlsx_sparkline", &["ibis-office-xlsx/src/sparkline_dialog.rs"], &[]),
    ("xlsx_table_design", &["ibis-office-xlsx/src/table_design.rs"], &[]),
    ("xlsx_find", &["ibis-office-xlsx/src/find.rs"], &[]),
    ("xlsx_sort_ask", &["ibis-office-xlsx/src/sort_range.rs"], &[]),
    ("docx_find", &["ibis-office-docx/src/find.rs"], &[]),
    ("pptx_print", &["ibis-office-pptx/src/print_panel.rs"], &[]),
    ("docx_compress", &["ibis-office-shell/src/compress.rs"], &[]),
    ("docx_paragraph", &["ibis-office-docx/src/paragraph_panel.rs"], &[]),
    ("docx_ruby", &["ibis-office-docx/src/ruby_panel.rs"], &[]),
    ("pptx_show", &["ibis-office-pptx/src/show_panel.rs"], &[]),
    ("docx_merge", &["ibis-office-docx/src/merge_panel/workflow.rs", "ibis-office-docx/src/merge_panel/workflow/review.rs"], &[
        ("merge-replace-ack", "drawn only when the chosen kind would replace the body (follow-up: a kind change in the test)"), ("merge-inline-replace-ack", "same, in the pane"),
        ("merge-one-file", "drawn only on the output page when the output is a document (follow-up)"), ("merge-separate-file", "same"),
        ("merge-warnings-ack", "drawn only when the review finds warnings (follow-up: a document with an unmapped field)"),
    ]),
    ("pptx_animation", &["ibis-office-pptx/src/animation_ui.rs"], &[("anim-opt-trigger-bookmark", "drawn only for an effect whose trigger is a media bookmark (needs a pptx with a video bookmark)")]),
    ("settings", &["ibis-office-shell/src/settings_dialog.rs"], &[("settings-check-updates", "its state is read back from the settings store, which does not change in the scenario; on a real window (2026-12-01, start-ibis.ps1) it flips on every press")]),
    ("xlsx_chart", &["ibis-office-xlsx/src/chart_edit.rs", "ibis-office-xlsx/src/chart_series.rs"], &[
        ("chart-ex-box-", "needs an extended box-and-whisker chart (follow-up)"), ("chart-ex-closed-right", "needs an extended histogram (follow-up)"), ("chart-ex-treemap-overlapping", "needs an extended treemap (follow-up)"),
        ("chart-sec-", "needs a chart with a secondary value axis (follow-up)"), ("chart-ser-", "needs a chart with a series axis (follow-up)"),
        ("chart-series-", "the series editor (follow-up: its edit button has no painted place in the scenario)"),
    ]),
    ("xlsx_verifiable_credentials", &["ibis-office-xlsx/src/verifiable_credentials.rs"], &[]),
    ("pdf_redaction", &["ibis-office-pdf/src/redaction_dialog.rs"], &[]),
    ("xlsx_vba_userform", &["ibis-office-xlsx/src/vba_ui.rs"], &[]),
];

/// Converted files no test presses yet: the work that is left (K0134).
const UNCLAIMED: &[&str] = &[
    "ibis-office-docx/src/accessibility.rs",
    "ibis-office-docx/src/control_panel.rs",
    "ibis-office-docx/src/goto.rs",
    "ibis-office-docx/src/help_panels.rs",
    "ibis-office-docx/src/math_panel.rs",
    "ibis-office-docx/src/page_setup.rs",
    "ibis-office-docx/src/quick_parts.rs",
    "ibis-office-docx/src/repair.rs",
    "ibis-office-docx/src/ruler_panel.rs",
    "ibis-office-docx/src/source_manager.rs",
    "ibis-office-docx/src/style_new.rs",
    "ibis-office-docx/src/style_panel.rs",
    "ibis-office-docx/src/table_formula_panel.rs",
    "ibis-office-docx/src/table_size_panel.rs",
    "ibis-office-docx/src/tate_chu_yoko_panel.rs",
    "ibis-office-docx/src/text_box_panel.rs",
    "ibis-office-pptx/src/grid_guides_panel.rs",
    "ibis-office-pptx/src/master_view.rs",
    "ibis-office-pptx/src/notes_marks_panel.rs",
    "ibis-office-pptx/src/photo_album.rs",
    "ibis-office-pptx/src/properties_panel.rs",
    "ibis-office-pptx/src/threed_and_nav.rs",
    "ibis-office-pptx/src/timing_panel.rs",
    "ibis-office-shell/src/ai/settings_page.rs",
    "ibis-office-shell/src/alt_text_panel.rs",
    "ibis-office-shell/src/autocorrect.rs",
    "ibis-office-shell/src/autorecover.rs",
    "ibis-office-shell/src/chart_panel.rs",
    "ibis-office-shell/src/cmyk_profile.rs",
    "ibis-office-shell/src/dicom_dialog.rs",
    "ibis-office-shell/src/effect_editor.rs",
    "ibis-office-shell/src/find.rs",
    "ibis-office-shell/src/font_setup_dialog.rs",
    "ibis-office-shell/src/frame_panel.rs",
    "ibis-office-shell/src/header_footer.rs",
    "ibis-office-shell/src/ink_panel.rs",
    "ibis-office-shell/src/print_common.rs",
    "ibis-office-vsdx/src/editor.rs",
    "ibis-office-xlsx/src/advanced_filter.rs",
    "ibis-office-xlsx/src/analysis_panel.rs",
    "ibis-office-xlsx/src/arrange_windows.rs",
    "ibis-office-xlsx/src/backup_save_panel.rs",
    "ibis-office-xlsx/src/cell_styles.rs",
    "ibis-office-xlsx/src/cells_dialog.rs",
    "ibis-office-xlsx/src/chart_template.rs",
    "ibis-office-xlsx/src/conditional_edit.rs",
    "ibis-office-xlsx/src/consolidate.rs",
    "ibis-office-xlsx/src/custom_format.rs",
    "ibis-office-xlsx/src/custom_views.rs",
    "ibis-office-xlsx/src/dedupe_edit.rs",
    "ibis-office-xlsx/src/filter.rs",
    "ibis-office-xlsx/src/forecast_sheet.rs",
    "ibis-office-xlsx/src/frame_panel.rs",
    "ibis-office-xlsx/src/goto_special.rs",
    "ibis-office-xlsx/src/header_footer_edit.rs",
    "ibis-office-xlsx/src/import_text.rs",
    "ibis-office-xlsx/src/machine_readability_panel.rs",
    "ibis-office-xlsx/src/paste_special_dialog.rs",
    "ibis-office-xlsx/src/pivot.rs",
    "ibis-office-xlsx/src/pivot_fields.rs",
    "ibis-office-xlsx/src/print.rs",
    "ibis-office-xlsx/src/protection.rs",
    "ibis-office-xlsx/src/query_editor.rs",
    "ibis-office-xlsx/src/repair.rs",
    "ibis-office-xlsx/src/series.rs",
    "ibis-office-xlsx/src/sheet_transfer.rs",
    "ibis-office-xlsx/src/slicer_settings.rs",
    "ibis-office-xlsx/src/solver_panel.rs",
    "ibis-office-xlsx/src/sort_edit.rs",
    "ibis-office-xlsx/src/subtotal_dialog.rs",
    "ibis-office-xlsx/src/table_edit.rs",
    "ibis-office-xlsx/src/text_columns.rs",
    "ibis-office-xlsx/src/validation.rs",
    "ibis-office-xlsx/src/xml_maps.rs",
];

thread_local! {
    static PRESSED: std::cell::RefCell<BTreeSet<String>> = const { std::cell::RefCell::new(BTreeSet::new()) };
}

/// Where the wheel turns the open dialog or the right pane.
fn scroll_point(s: &mut Scenario) -> (f32, f32) {
    let (dialog, workspace) = s.with(|e, _| (e.dialog.bounds.filter(|_| e.dialog.active), e.workspace_bounds));
    match (dialog, workspace) {
        (Some(d), _) => (f32::from(d.origin.x + d.size.width - gpui_kit::px(18.)), f32::from(d.origin.y + gpui_kit::px(70.))),
        (None, Some(w)) => (f32::from(w.origin.x + w.size.width - gpui_kit::px(40.)), f32::from(w.origin.y + gpui_kit::px(120.))),
        _ => (600., 300.),
    }
}

fn refresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// Presses every radio and check box the open panel draws (but those whose key holds a text of `skip`) from the top to the bottom of the panel; returns how many were pressed.
fn press_every_control(s: &mut Scenario, what: &str, skip: &[&str]) -> usize {
    let at = scroll_point(s);
    for _ in 0..12 {
        s.wheel(at, 720.);
    }
    s.settle();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut failures = Vec::new();
    let mut idle = 0;
    for _ in 0..80 {
        refresh(s);
        let candidates: Vec<String> = buttons::toggles()
            .into_iter()
            .filter(|(key, _, disabled, _)| !disabled && !visited.contains(key) && !skip.iter().any(|k| key.contains(k)) && buttons::bounds(key).is_some())
            .map(|t| t.0)
            .collect();
        let before_count = visited.len();
        for key in candidates {
            // The state as drawn now (an earlier press may have changed the panel).
            refresh(s);
            let Some((before, disabled, radio)) = buttons::toggle_of(&key) else { continue };
            if disabled || buttons::bounds(&key).is_none() {
                continue;
            }
            visited.insert(key.clone());
            buttons::click(s, &key);
            let pressed = buttons::last_click();
            s.settle();
            // A press that asks a question (the CMYK mode asks before it turns on) is a change of the screen: the question is answered by Escape.
            let asked = s.with(|e, _| e.interaction_layer().is_confirmation());
            if asked {
                s.key("escape");
                s.settle();
            }
            refresh(s);
            match buttons::toggle_of(&key) {
                _ if asked => {}
                // The panel was rebuilt or closed by the press: changed.
                None => {}
                Some((after, _, _)) => {
                    let ok = if radio { after } else { after != before };
                    if !ok {
                        failures.push(format!("{key} ({}) was {before} and is {after}; {pressed}", if radio { "radio" } else { "check box" }));
                    }
                }
            }
        }
        if visited.len() == before_count {
            idle += 1;
            if idle >= 3 {
                break;
            }
        } else {
            idle = 0;
        }
        s.wheel(at, -300.);
        s.settle();
    }
    assert!(failures.is_empty(), "{what}: pressed {}, these did not change: {failures:?}", visited.len());
    PRESSED.with(|p| p.borrow_mut().extend(visited.iter().cloned()));
    visited.len()
}

/// The ids of the radios and check boxes of a source file (the first text after `radio_button(`, `checkbox_button(` or `Checkbox::new(`), as `scripts/audit-converted-controls.py` takes them.
fn ids_of(file: &str) -> BTreeSet<String> {
    let path = crate::shell::scenario::repo_root().join("crates").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut ids = BTreeSet::new();
    for opener in ["radio_button(", "checkbox_button(", "checkbox_button_shown(", "checkbox_button_a11y(", "Checkbox::new("] {
        let mut from = 0;
        while let Some(i) = text[from..].find(opener) {
            let at = from + i + opener.len();
            from = at;
            let rest = text[at..].trim_start();
            let rest = rest.strip_prefix("SharedString::from(").unwrap_or(rest).trim_start();
            let rest = rest.strip_prefix("format!(").unwrap_or(rest).trim_start();
            if let Some(body) = rest.strip_prefix('"')
                && let Some(end) = body.find('"')
            {
                let id = &body[..end];
                if id.chars().all(|c| c.is_ascii_alphanumeric() || "_.-{}".contains(c)) && !id.is_empty() {
                    ids.insert(id.to_string());
                }
            }
        }
    }
    ids
}

/// Every id of the files the test claims was pressed, or is left out with a reason.
fn covers(test: &str) {
    let (_, files, leave) = CLAIMS.iter().find(|c| c.0 == test).expect("a claim");
    let pressed = PRESSED.with(|p| p.borrow().clone());
    let mut missing = Vec::new();
    for file in *files {
        for id in ids_of(file) {
            if leave.iter().any(|(l, _)| id.starts_with(l)) {
                continue;
            }
            // A made-up id (`format!("name-{i}")`): the text before the `{`; a tuple id (`("name", i)`) shows as `NamedInteger("name", i)`.
            let stem = id.split('{').next().unwrap_or(&id);
            if !pressed.iter().any(|k| k == &id || k.starts_with(stem) || k.contains(&format!("\"{stem}\""))) {
                missing.push(format!("{file}: {id}"));
            }
        }
    }
    assert!(missing.is_empty(), "{test}: radios and check boxes no press reached: {missing:?}");
}

fn pdf_redaction() {
    let mut s = super::issue405_redaction_ui::open_sample();
    s.size(1100., 1000.);
    s.menu("tools.redact-pdf");
    s.settle();
    let _probe = buttons::Probe::new();
    // The seven kinds, the candidates found with them, and the record.
    assert!(press_every_control(&mut s, "the redaction dialog of a PDF", &[]) > 7);
    covers("pdf_redaction");
}

fn docx_print() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    // The selection range is refused while nothing is selected (the label says so): it cannot change (CLAIMS).
    assert!(press_every_control(&mut s, "the document's print panel", &["docx-print-range-selection"]) > 5);
    covers("docx_print");
}

fn docx_picture() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    let pic_pos = s.with(|e, _| {
        let doc = e.flow().unwrap();
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                let mut off = 0;
                for r in &p.runs {
                    if matches!(r.kind, ibis_doc_model::FlowRunKind::Picture { .. }) {
                        return ibis_doc_model::FlowPos::new(p.id, off);
                    }
                    off += r.len();
                }
            }
        }
        panic!("picture in docx-report.docx");
    });
    s.update(move |e, w, cx| {
        e.set_caret(pic_pos, false, cx);
        e.open_picture_edit(w, cx);
    });
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the picture panel", &[]) > 5);
    covers("docx_picture");
}

/// The chart panel's tabs (the format tab, the series and the chart), and the axis tab with its own (the categories, the values...): the controls of each are pressed.
fn press_chart_panel(s: &mut Scenario, what: &str) -> usize {
    let mut pressed = 0;
    for tab in 0..3 {
        refresh(s);
        let tab_key = format!("NamedInteger(\"chart-format-tab\", {tab})");
        if buttons::bounds(&tab_key).is_none() {
            continue;
        }
        buttons::click(s, &tab_key);
        s.update(|e, _, cx| e.open_chart_detail_sections(cx));
        s.settle();
        for axis in 0..4 {
            refresh(s);
            let key = format!("NamedInteger(\"chart-axis-tab\", {axis})");
            if buttons::bounds(&key).is_some() {
                buttons::click(s, &key);
                s.settle();
            } else if axis > 0 {
                continue;
            }
            pressed += press_every_control(s, &format!("{what}, tab {tab}, axis tab {axis}"), &[]);
        }
    }
    pressed
}

fn open_chart(s: &mut Scenario) {
    let chart_id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Chart(_))).unwrap().id);
    s.update(move |e, _, _| e.selection = Some(chart_id));
    s.update(|e, w, cx| e.open_sheet_chart_panel(w, cx));
    s.settle();
}

fn xlsx_chart() {
    use ibis_doc_model::chart::{ChartDataTable, ChartType, View3D};
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    open_chart(&mut s);
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let mut pressed = press_chart_panel(&mut s, "the chart panel");
    assert!(pressed > 3, "pressed {pressed}");
    // What the chart's kind or parts add: the 3-D view, the data table, the stock chart's lines, a scatter chart with its series editor.
    type Change = fn(&mut ibis_doc_model::Chart);
    let variants: [(&str, Change); 4] = [
        ("3-D", |c| c.groups[0].three_d = Some(View3D::default())),
        ("data table", |c| c.data_table = Some(ChartDataTable::default())),
        ("stock", |c| c.groups[0].kind = ChartType::Stock { up_down_bars: true, hi_low_lines: true, drop_lines: true }),
        ("scatter", |c| c.groups[0].kind = ChartType::Scatter { smooth: false }),
    ];
    for (name, change) in variants {
        s.update(move |e, _, cx| e.change_sheet_chart(change, cx));
        s.settle();
        // The panel takes the chart as it was when it was opened: it is opened again.
        s.update(|e, w, cx| e.close_dialog(w, cx));
        open_chart(&mut s);
        pressed += press_chart_panel(&mut s, &format!("the chart panel with {name}"));
        // The editor of the first series (a dialog over the pane).
        refresh(&mut s);
        let edit = "chart-series-rows-chart-series-edit-0";
        if buttons::bounds(edit).is_none() {
            // On the series tab.
            buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 1)");
            s.settle();
            refresh(&mut s);
        }
        if buttons::bounds(edit).is_some() {
            buttons::click(&mut s, edit);
            s.settle();
            pressed += press_every_control(&mut s, &format!("the series editor with {name}"), &[]);
            s.key("escape");
            s.settle();
        }
    }
    assert!(pressed > 3, "pressed {pressed}");
    covers("xlsx_chart");
}

fn pivot_scenario() -> Scenario {
    use crate::xlsx::ext::*;
    let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
    s.size(1100., 1800.);
    let cell = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        let p = &sh.pivots[0];
        (p.location.first_column, p.location.first_row + 1)
    });
    s.update(move |e, _, _| e.set_cell(cell.0, cell.1));
    s
}

fn xlsx_pivot_options() {
    let mut s = pivot_scenario();
    s.update(|e, w, cx| e.open_pivot_options(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the pivot table options", &[]) > 3);
    covers("xlsx_pivot_options");
}

/// The grouping panel of a pivot field of numbers that read as dates (serials between 20000 and 80000): the number page, then the date page (by years, quarters, months, days).
fn xlsx_pivot_group() {
    let mut s = pivot_scenario();
    s.update(|e, w, cx| {
        let slide = e.current_slide;
        let (_, sh) = e.current_sheet().unwrap();
        let p = &sh.pivots[0];
        let cell = (p.location.first_column + p.first_data_col, p.location.first_row + p.first_data_row);
        let st = e.wb_mut();
        st.cells.insert(slide, cell);
        st.cell_ends.insert(slide, cell);
        e.open_pivot_group(w, cx);
    });
    s.settle();
    let _probe = buttons::Probe::new();
    let mut pressed = press_every_control(&mut s, "the pivot grouping, a field of numbers (the sample's data cell)", &["pivot-group-type-date"]);
    refresh(&mut s);
    buttons::click(&mut s, "pivot-group-type-date");
    s.settle();
    pressed += press_every_control(&mut s, "the pivot grouping, dates", &[]);
    assert!(pressed > 6, "pressed {pressed}");
    covers("xlsx_pivot_group");
}

fn xlsx_sparkline() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_sparkline_panel(None, w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the sparkline panel", &[]) > 5);
    covers("xlsx_sparkline");
}

/// The table design pane: the options tab, the commands tab (the totals), and the new table style panel it opens.
fn xlsx_table_design() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    // The table ends at the last row of the sample, so a total row fits under it.
    let last = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (0..sh.rows.len() as u32).rev().find(|r| (0..4).any(|c| sh.cell(*r, c).is_some_and(|x| !x.value.is_empty()))).unwrap()
    });
    s.click_cell(&format!("A{}", last - 2));
    let mut pressed = 0;
    // The new table style panel, over a table the cell is in.
    s.update(move |e, w, cx| {
        let _ = e.make_table(ibis_doc_model::CellRange { first_column: 0, first_row: last - 3, last_column: 3, last_row: last }, true, cx);
        e.open_new_table_style(w, cx);
    });
    s.settle();
    {
        let _probe = buttons::Probe::new();
        refresh(&mut s);
        pressed += press_every_control(&mut s, "the new table style", &[]);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
    for tab in 0..2 {
        s.update(move |e, w, cx| {
            let _ = e.make_table(ibis_doc_model::CellRange { first_column: 0, first_row: last - 3, last_column: 3, last_row: last }, true, cx);
            e.open_table_design(w, cx);
            let panel = e.wb_mut().panels.table_design.as_mut().unwrap();
            panel.tab = tab;
        });
        s.settle();
        let _probe = buttons::Probe::new();
        refresh(&mut s);
        // The totals: on (the check box), then the column whose function is chosen.
        if buttons::bounds("table-totals").is_some() {
            buttons::click(&mut s, "table-totals");
            s.settle();
            refresh(&mut s);
            if buttons::bounds("table-total-0").is_some() {
                buttons::click(&mut s, "table-total-0");
                s.settle();
            }
        }
        pressed += press_every_control(&mut s, &format!("the table design, tab {tab}"), &[]);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
    assert!(pressed > 8, "pressed {pressed}");
    covers("xlsx_table_design");
}

/// A press in the table design pane must not move the sheet's selection (it once looked as if the selection left the table after a check box).
fn xlsx_table_design_selection() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    let last = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (0..sh.rows.len() as u32).rev().find(|r| (0..4).any(|c| sh.cell(*r, c).is_some_and(|x| !x.value.is_empty()))).unwrap()
    });
    // A data row (A1 notation is 1-based). On the header cell, turning the header row off leaves the table, as in Excel (checked 2026-12-01: table A1:C6, B4 selected, B4 selected, ShowHeaders off -> table A2:C6, selection unchanged; the cell stays where it is, so the header cell is outside the table afterwards).
    s.click_cell(&format!("A{}", last - 1));
    for tab in 0..2 {
        s.update(move |e, w, cx| {
            let _ = e.make_table(ibis_doc_model::CellRange { first_column: 0, first_row: last - 3, last_column: 3, last_row: last }, true, cx);
            e.open_table_design(w, cx);
            e.wb_mut().panels.table_design.as_mut().unwrap().tab = tab;
        });
        s.settle();
        let _probe = buttons::Probe::new();
        refresh(&mut s);
        let at = s.with(|e, _| (e.current_cell(), e.selected_range()));
        let keys: Vec<String> = buttons::toggles().into_iter().filter(|t| !t.2).map(|t| t.0).collect();
        for key in keys {
            refresh(&mut s);
            if buttons::bounds(&key).is_none() { continue; }
            buttons::click(&mut s, &key);
            s.settle();
            let (now, inside) = s.with(|e, _| ((e.current_cell(), e.selected_range()), e.current_cell().is_some_and(|(c, r)| e.current_sheet().is_some_and(|(_, sh)| sh.tables.iter().any(|t| (t.range.first_row..=t.range.last_row).contains(&r) && (t.range.first_column..=t.range.last_column).contains(&c))))));
            assert_eq!(now, at, "tab {tab}: pressing {key} moved the selection");
            assert!(inside, "tab {tab}: pressing {key} left the table");
        }
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
}

fn xlsx_find() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| {
        e.open_sheet_find(w, cx);
        e.sheet_state_mut().unwrap().find.as_mut().unwrap().replace_mode = true;
    });
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the sheet find", &[]) > 3);
    covers("xlsx_find");
}

/// The question before a sort of a part of a column (K0397).
fn xlsx_sort_ask() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 800.);
    s.click_cell("B3");
    s.key("shift-down");
    s.menu("xlsx.sort");
    s.settle();
    assert!(s.with(|e, _| e.dialog.active), "the question is open");
    let _probe = buttons::Probe::new();
    assert_eq!(press_every_control(&mut s, "the question before a sort", &[]), 2);
    covers("xlsx_sort_ask");
}

fn docx_find() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_find(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the document find", &[]) > 1);
    covers("docx_find");
}

fn pptx_print() {
    use crate::pptx::ext::*;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_print_panel(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    let mut pressed = press_every_control(&mut s, "the presentation print panel", &[]);
    // With a paper the pages are fitted to it (or not): its check box shows.
    s.update(|e, _, cx| e.set_print_paper(Some("a4"), cx));
    s.settle();
    pressed += press_every_control(&mut s, "the presentation print panel, with a paper", &[]);
    assert!(pressed > 3);
    covers("pptx_print");
}

fn docx_compress() {
    // A picture is selected: the check box "only the selected pictures" can be on.
    let mut s = Scenario::open("test/editing/pptx-picture-color-effects.pptx");
    s.size(1100., 1800.);
    let picture = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Picture(_))).unwrap().id);
    s.update(move |e, _, _| e.selection = Some(picture));
    s.update(|e, w, cx| e.open_compress_panel(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the compress panel", &[]) > 1);
    covers("docx_compress");
}

fn docx_paragraph() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the paragraph panel", &[]) > 3);
    covers("docx_paragraph");
}

/// The ruby (ルビ) panel of the first character of the first paragraph with text (#380).
fn docx_ruby() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| {
        let (para, offset) = e
            .flow()
            .unwrap()
            .body
            .iter()
            .find_map(|b| {
                let ibis_doc_model::Block::Paragraph(p) = b else { return None };
                let mut at = 0;
                for run in &p.runs {
                    if matches!(&run.kind, ibis_doc_model::FlowRunKind::Text(t) if !t.is_empty()) {
                        return Some((p.id, at));
                    }
                    at += run.len();
                }
                None
            })
            .expect("a paragraph with text");
        let state = e.doc_state_mut().unwrap();
        state.anchor = Some(ibis_doc_model::FlowPos::new(para, offset));
        state.caret = Some(ibis_doc_model::FlowPos::new(para, offset + 1));
        e.open_ruby(w, cx);
    });
    assert!(s.with(|e, _| e.doc_state().unwrap().ruby.is_some()), "the ruby panel opened");
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the ruby panel", &[]) >= 1);
    covers("docx_ruby");
}

/// The animation options pane of a fade-in effect added to the first shape (the animation pane open, as the user does it).
fn pptx_animation() {
    use crate::pptx::ext::*;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1100., 1800.);
    s.click_shape(0);
    s.toolbar_menu("motion", "pptx.animation.in.fade");
    s.toolbar_menu("motion", "pptx.animation.pane");
    s.update(|e, _, cx| e.open_animation_options_panel(0, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the animation options", &[]) > 3);
    covers("pptx_animation");
}

/// The mail merge: each step of the pane, and each task dialog (recipients, import, columns, filter, condition, mapping, kind, output).
fn docx_merge() {
    use crate::docx::merge_panel::{MergeDialog, MergeStep};
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_merge(w, cx));
    s.update(|e, _, cx| {
        e.set_merge_data(
            ["Name", "Company", "City"].map(str::to_string).to_vec(),
            vec![vec!["Alice".into(), "Aoba".into(), "Tokyo".into()], vec!["Bob".into(), "Sakura".into(), "Osaka".into()]],
            cx,
        );
    });
    s.settle();
    let mut pressed = 0;
    for step in [MergeStep::Recipients, MergeStep::Compose, MergeStep::Preview, MergeStep::Output] {
        s.update(move |e, _, cx| {
            e.doc_state_mut().unwrap().merge.as_mut().unwrap().step = step;
            cx.notify();
        });
        s.settle();
        let _probe = buttons::Probe::new();
        pressed += press_every_control(&mut s, &format!("the merge pane, {step:?}"), &[]);
    }
    // The task dialogs are drawn in the pane, in place of the step.
    s.update(|e, _, cx| {
        e.doc_state_mut().unwrap().merge.as_mut().unwrap().step = MergeStep::Recipients;
        cx.notify();
    });
    for task in [MergeDialog::Recipients, MergeDialog::Import, MergeDialog::Columns, MergeDialog::Filter, MergeDialog::Condition, MergeDialog::Mapping, MergeDialog::Kind, MergeDialog::Output] {
        s.update(move |e, _, cx| e.open_merge_task(task, cx));
        s.settle();
        let _probe = buttons::Probe::new();
        pressed += press_every_control(&mut s, &format!("the merge dialog {task:?}"), &[]);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
    assert!(pressed > 2, "pressed {pressed}");
    covers("docx_merge");
}

fn pptx_show() {
    use crate::pptx::ext::*;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_show_panel(w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert!(press_every_control(&mut s, "the slide show settings", &[]) > 3);
    covers("pptx_show");
}

/// Every category of the settings dialog (but the file associations, which write the registry: a check of its own).
/// The settings file's lines now, as (key, value): a test that presses every control of the settings window changes what it saves (the limited grid of a spreadsheet, the scroll-feel numbers, ...).
fn saved_settings() -> Vec<(String, String)> {
    let Some(file) = ibis_office_base::settings::directory().map(|d| d.join("settings.txt")) else { return Vec::new() };
    std::fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

fn settings() {
    // What was saved before: put back at the end, so that the tests after this one (k0065 types 200 rows into a new sheet, which a saved limited grid stops) see what they always saw.
    let before = saved_settings();
    // Put back at the end, also when a press fails (a failing press left the touch setting and the AutoRecover settings as pressed, and the scenarios after it, in a run of 40 in one process, failed:
    // issue330's finger drags, the autorecover scenarios, 12-02). The AutoRecover settings are a file of their own (the check box of the save page turns them off).
    struct PutBack {
        settings: Vec<(String, String)>,
        autorecover: crate::shell::autorecover::AutoRecoverConfig,
    }
    impl Drop for PutBack {
        fn drop(&mut self) {
            let after = saved_settings();
            for (key, _) in &after {
                if !self.settings.iter().any(|(k, _)| k == key) {
                    crate::shell::settings::remove(key);
                }
            }
            for (key, value) in &self.settings {
                if crate::shell::settings::get(key).as_deref() != Some(value.as_str()) {
                    crate::shell::settings::set(key, value);
                }
            }
            crate::shell::autorecover::save_autorecover_config(&self.autorecover);
            #[cfg(feature = "momentum-tuning")]
            crate::shell::momentum_settings::reset();
            // The limited grid is read once and kept (`LIMITED_GRID_CACHE`): the press turned it on, so it is read again from what was put back (k0065 types 200 rows into a new sheet, which a 5 by 10 grid stops).
            crate::shell::settings_dialog::note_limited_grid_changed();
        }
    }
    let put_back = PutBack { settings: before, autorecover: crate::shell::autorecover::load_autorecover_config() };
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    let mut pressed = 0;
    for category in 0..10 {
        if category == 6 {
            continue;
        }
        s.update(move |e, w, cx| e.open_settings(category, w, cx));
        s.settle();
        let _probe = buttons::Probe::new();
        pressed += press_every_control(&mut s, &format!("the settings, category {category}"), &["settings-check-updates"]);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
    drop(put_back);
    assert!(pressed > 3);
    covers("settings");
}

/// K0072 U4: every check box of the verifiable credentials pane (発行, 提示, 検証) is pressed by its rendered place and flips.
fn xlsx_verifiable_credentials() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.insert_sheet(w, cx));
    s.menu("xlsx.show-verifiable-credentials");
    s.settle();
    let _probe = buttons::Probe::new();
    let mut pressed = 0;
    // 発行 tab: vc-include-holder-key.
    s.update(|e, _, cx| e.set_verifiable_credentials_tab(1, cx));
    s.settle();
    pressed += press_every_control(&mut s, "verifiable credentials (issue)", &[]);
    // Apply PID template and create an issuer key + issue via the rendered buttons so we have a real SD-JWT and selective claims.
    buttons::click(&mut s, "vc-template-pid");
    s.settle();
    buttons::click(&mut s, "vc-create-issuer-key");
    s.settle();
    // Ensure holder-key checkbox is off so issuer key alone is enough to issue, then issue.
    s.update(|e, _, cx| {
        e.set_verifiable_credential_include_holder_key(false, cx);
        e.issue_verifiable_credential(cx);
    });
    let sd_jwt = s.with(|e, _| {
        e.sheet_state()
            .unwrap()
            .panels
            .verifiable_credentials
            .as_ref()
            .unwrap()
            .issued
            .as_ref()
            .expect("issued SD-JWT")
            .sd_jwt
            .clone()
    });
    // 提示 tab: selective-disclosure checkboxes (`vc-disclose`).
    s.update(|e, _, cx| e.set_verifiable_credentials_tab(0, cx));
    s.settle();
    pressed += press_every_control(&mut s, "verifiable credentials (present)", &[]);
    // 検証 tab: verify with no issuer public key so verification fails and `vc-import-unverified` is enabled and pressable.
    s.update(|e, _, cx| e.set_verifiable_credentials_tab(2, cx));
    let cred_area = s.with(|e, _| e.sheet_state().unwrap().panels.verifiable_credentials.as_ref().unwrap().credential.clone());
    s.update(move |_, w, cx| cred_area.update(cx, |st, cx| st.set_value(sd_jwt, w, cx)));
    s.update(|e, _, cx| e.verify_verifiable_credential(cx));
    s.settle();
    pressed += press_every_control(&mut s, "verifiable credentials (verify)", &[]);
    // Clean up the temporary scenario issuer key via the UI delete confirmation.
    s.update(|e, _, cx| e.set_verifiable_credentials_tab(1, cx));
    s.settle();
    buttons::click(&mut s, "vc-delete-issuer-key");
    s.settle();
    buttons::click(&mut s, "ask-ok");
    s.settle();
    assert!(pressed >= 3, "pressed {pressed}");
    covers("xlsx_verifiable_credentials");
}

/// A UserForm of a macro: its check box and its option buttons (the form's own code runs on every press).
fn xlsx_vba_userform() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 900.);
    s.settle();
    let control = |name: &str, kind: &str, caption: &str, group: Option<&str>| ibis_office_xlsx::vba_ui::VbaUserFormControl {
        name: name.into(),
        kind: kind.into(),
        caption: caption.into(),
        value: String::new(),
        checked: false,
        numeric_value: 0,
        min: 0,
        max: 100,
        items: Vec::new(),
        selected_index: -1,
        control_source: None,
        group_name: group.map(str::to_string),
        text_input: None,
    };
    let controls = vec![control("chkActive", "CheckBox", "Active", None), control("optA", "OptionButton", "Option A", Some("G1")), control("optB", "OptionButton", "Option B", Some("G1"))];
    let dll = crate::scenario_list::vba_dll::path();
    s.update(move |e, w, cx| e.open_vba_userform_panel("UserForm1".into(), true, false, controls, Some(dll), w, cx));
    s.settle();
    let _probe = buttons::Probe::new();
    assert_eq!(press_every_control(&mut s, "a UserForm", &[]), 3);
    covers("xlsx_vba_userform");
}

/// The rule: a file that has radios or check boxes in a row is claimed by a press test or listed in `UNCLAIMED`.
fn rule() {
    let claimed: BTreeSet<&str> = CLAIMS.iter().flat_map(|c| c.1.iter().copied()).collect();
    let root = crate::shell::scenario::repo_root().join("crates");
    let mut stack = vec![root.clone()];
    let mut unlisted = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "tests" | "node_modules") {
                    stack.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") || name.starts_with("scenario") || name.ends_with("_tests.rs") || path.to_string_lossy().replace('\\', "/").contains("/tests/") {
                continue;
            }
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            // The parts themselves (chrome.rs, chrome/) are pressed through every panel.
            if rel.starts_with("ibis-office-shell/src/chrome") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let has_row = text.contains("radio_group_row(") || text.contains("checkbox_row(");
            let has_control = ["radio_button(", "checkbox_button(", "checkbox_button_shown(", "checkbox_button_a11y(", "Checkbox::new("].iter().any(|o| text.contains(o));
            if has_row && has_control && !claimed.contains(rel.as_str()) && !UNCLAIMED.contains(&rel.as_str()) {
                unlisted.push(rel);
            }
        }
    }
    unlisted.sort();
    let stale: Vec<&&str> = UNCLAIMED.iter().filter(|u| claimed.contains(**u)).collect();
    assert!(stale.is_empty(), "files both claimed by a press test and listed in UNCLAIMED (take them out of the list): {stale:?}");
    assert!(unlisted.is_empty(), "files with radios or check boxes in a row that no press test claims and UNCLAIMED does not list: {unlisted:?}");
}
