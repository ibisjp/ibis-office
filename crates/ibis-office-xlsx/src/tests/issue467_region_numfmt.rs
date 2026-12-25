// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #467 (`tasks/doc/test-design/issue-467.md`):
//! Spreadsheet cell display, status bar summaries, chart axis & data labels, F2 / formula bar
//! edit roundtrip, dynamic region switching, and UI-language independence.
//!
//! - T08: `xlsx::issue467_t08_cells_display_regional_separators`
//! - T09: `xlsx::issue467_t09_status_bar_summary_uses_regional_separators`
//! - T10: `xlsx::issue467_t10_chart_axis_and_data_labels_follow_region`
//! - T11: `xlsx::issue467_t11_f2_enter_roundtrip_keeps_number`
//! - T13: `xlsx::issue467_t13_switching_region_updates_open_sheet_status_and_chart`
//! - T15: `xlsx::issue467_t15_region_decides_not_ui_language`

use super::SheetSteps;
use crate::ext::*;
use crate::shell::i18n::{self, Language};
use crate::shell::region_setting;
use crate::shell::scenario::{Scenario, drawn_texts, forget_drawn_texts, scenario_dir};
use crate::shell::settings_dialog;
use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
use ibis_calc::input::DateOrder;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::sheet::CellKind;
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{
    CellRange, CellValue, Command, DataLabels, SheetCommand, StyleChange,
};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue467_t08_cells_display_regional_separators", t08_cells_display_regional_separators as fn()),
        ("xlsx::issue467_t09_status_bar_summary_uses_regional_separators", t09_status_bar_summary_uses_regional_separators),
        ("xlsx::issue467_t10_chart_axis_and_data_labels_follow_region", t10_chart_axis_and_data_labels_follow_region),
        ("xlsx::issue467_t11_f2_enter_roundtrip_keeps_number", t11_f2_enter_roundtrip_keeps_number),
        ("xlsx::issue467_t13_switching_region_updates_open_sheet_status_and_chart", t13_switching_region_updates_open_sheet_status_and_chart),
        ("xlsx::issue467_t15_region_decides_not_ui_language", t15_region_decides_not_ui_language),
    ]
}

fn polish_region() -> Region {
    Region::from_settings("pl-PL", ',', '\u{00A0}', "3;0", ';', DateOrder::Dmy, '.', "zł")
}

fn new_sheet() -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    s.settle();
    s
}

fn set_number_format(s: &mut Scenario, range: CellRange, code: &str) {
    let code = code.to_string();
    s.update(move |e, _, cx| {
        let sheet = e.current_slide;
        let _ = e.document.execute(vec![Command::Sheet(SheetCommand::SetFormat {
            sheet,
            ranges: vec![range],
            change: StyleChange::NumberFormat(code),
        })]);
        cx.notify();
    });
    s.settle();
}

fn select_cells(s: &mut Scenario, from: (u32, u32), to: (u32, u32)) {
    let p0 = s.with(|e, _| e.cell_center(from.0, from.1).expect("start cell visible"));
    let p1 = s.with(|e, _| e.cell_center(to.0, to.1).expect("end cell visible"));
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: p0,
            click_count: 1,
            ..Default::default()
        }),
        PlatformInput::MouseMove(MouseMoveEvent {
            position: p1,
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: p1,
            click_count: 1,
            ..Default::default()
        }),
    ]);
    s.settle();
}

fn chart_texts(s: &mut Scenario) -> Vec<String> {
    forget_drawn_texts();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    drawn_texts()
}

struct LangGuard(Language);
impl LangGuard {
    fn set(lang: Language) -> Self {
        let prev = i18n::language();
        i18n::show(lang);
        Self(prev)
    }
}
impl Drop for LangGuard {
    fn drop(&mut self) {
        i18n::show(self.0);
    }
}

struct SettingsEnvGuard {
    prev: Option<std::ffi::OsString>,
    dir: std::path::PathBuf,
}
impl SettingsEnvGuard {
    fn new(name: &str) -> Self {
        let dir = scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var_os("IBIS_SETTINGS_DIR");
        // SAFETY: scenarios run serially on the main thread.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        Self { prev, dir }
    }
}
impl Drop for SettingsEnvGuard {
    fn drop(&mut self) {
        // SAFETY: scenarios run serially on the main thread.
        match &self.prev {
            Some(v) => unsafe { std::env::set_var("IBIS_SETTINGS_DIR", v) },
            None => unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") },
        }
        region_setting::apply();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// T08 (R1, R2): typing `1,5`, `2,25`, `1234,5` (`#,##0.00`) in `pl-PL` and `de-DE`
/// displays regional decimal & thousands separators and stores right-aligned numeric values.
fn t08_cells_display_regional_separators() {
    for (label, region, expected_a3) in [
        ("pl-PL", polish_region(), "1\u{00A0}234,50"),
        ("de-DE", Region::named("de-DE").unwrap(), "1.234,50"),
    ] {
        with_region(region, || {
            let mut s = new_sheet();
            s.click_cell("A1");
            s.enter("1,5", "enter");
            s.click_cell("A2");
            s.enter("2,25", "enter");
            s.click_cell("A3");
            s.enter("1234,5", "enter");
            set_number_format(
                &mut s,
                CellRange { first_row: 2, first_column: 0, last_row: 2, last_column: 0 },
                "#,##0.00",
            );

            assert_eq!(s.value("A1"), CellValue::Number(1.5), "{label}: A1 value");
            assert_eq!(s.shown("A1"), "1,5", "{label}: A1 display");
            assert_eq!(s.value("A2"), CellValue::Number(2.25), "{label}: A2 value");
            assert_eq!(s.shown("A2"), "2,25", "{label}: A2 display");
            assert_eq!(s.value("A3"), CellValue::Number(1234.5), "{label}: A3 value");
            assert_eq!(s.shown("A3"), expected_a3, "{label}: A3 formatted display");

            // Numeric cells keep `CellKind::Number` (right-aligned in Excel / ibisOffice).
            for (row, name) in [(0, "A1"), (1, "A2"), (2, "A3")] {
                let kind = s.with(move |e, _| {
                    sheet_of_slide(e.slide()).unwrap().cell(row, 0).unwrap().kind
                });
                assert_eq!(kind, CellKind::Number, "{label}: {name} must stay numeric (right-aligned)");
            }
        });
    }
}

/// T09 (R3): status bar default & custom summaries format numbers with the region's separators,
/// and edge cases (single cell -> None, text-only -> count only) stay intact.
fn t09_status_bar_summary_uses_regional_separators() {
    for (label, region) in [
        ("pl-PL", polish_region()),
        ("de-DE", Region::named("de-DE").unwrap()),
    ] {
        with_region(region, || {
            let mut s = new_sheet();
            s.click_cell("A1");
            s.enter("1,5", "enter");
            s.click_cell("A2");
            s.enter("2,25", "enter");

            // Edge case: 1 cell selected -> no summary.
            s.click_cell("A1");
            assert_eq!(s.with(|e, _| e.range_summary()), None, "{label}: 1 cell has no summary");

            // Select A1:A2 -> default mask shows average 1,875, count 2, sum 3,75.
            select_cells(&mut s, (0, 0), (0, 1));
            let default_summary = s
                .with(|e, _| e.range_summary())
                .unwrap_or_else(|| panic!("{label}: A1:A2 summary missing"));
            assert!(
                default_summary.contains("1,875") && default_summary.contains("3,75"),
                "{label}: default status summary must use comma decimal, got: {default_summary:?}"
            );
            assert!(
                !default_summary.contains("1.875") && !default_summary.contains("3.75"),
                "{label}: dot decimal leaked into status summary: {default_summary:?}"
            );

            // Custom mask with Min and Max enabled.
            s.update(|e, _, cx| {
                e.toggle_status_summary_flag(crate::STATUS_SUMMARY_MIN, cx);
                e.toggle_status_summary_flag(crate::STATUS_SUMMARY_MAX, cx);
            });
            s.settle();
            let custom_summary = s
                .with(|e, _| e.range_summary())
                .unwrap_or_else(|| panic!("{label}: custom summary missing"));
            assert!(
                custom_summary.contains("1,5") && custom_summary.contains("2,25"),
                "{label}: custom status summary must show min 1,5 and max 2,25, got: {custom_summary:?}"
            );
            assert!(
                !custom_summary.contains("1.5") && !custom_summary.contains("2.25"),
                "{label}: dot decimal leaked into custom summary: {custom_summary:?}"
            );

            // Edge case: text-only cells -> count only, no numeric decimal.
            s.click_cell("B1");
            s.enter("alpha", "enter");
            s.click_cell("B2");
            s.enter("beta", "enter");
            select_cells(&mut s, (1, 0), (1, 1));
            let text_summary = s
                .with(|e, _| e.range_summary())
                .unwrap_or_else(|| panic!("{label}: text-only summary missing"));
            assert!(
                text_summary.contains('2') && !text_summary.contains(',') && !text_summary.contains('.'),
                "{label}: text-only summary should show count only, got: {text_summary:?}"
            );
        });
    }
}

/// T10 (R4): inserted column chart (axis ticks + data labels) and `chart_ex` waterfall chart
/// format labels using regional decimal & thousands separators (`pl-PL`, `de-DE`, `de-CH`).
fn t10_chart_axis_and_data_labels_follow_region() {
    for (label, region) in [
        ("pl-PL", polish_region()),
        ("de-DE", Region::named("de-DE").unwrap()),
    ] {
        with_region(region, || {
            let mut s = new_sheet();
            s.click_cell("A1");
            s.enter("1,5", "enter");
            s.click_cell("A2");
            s.enter("2,25", "enter");
            select_cells(&mut s, (0, 0), (0, 1));
            s.menu("pptx.insert-chart.column");
            s.settle();

            // Turn on value data labels on the inserted chart so both axis ticks and data labels are tested.
            s.update(|e, _, cx| {
                e.change_sheet_chart(
                    |c| {
                        for g in &mut c.groups {
                            for ser in &mut g.series {
                                ser.labels = Some(DataLabels {
                                    show_value: true,
                                    ..Default::default()
                                });
                            }
                        }
                    },
                    cx,
                );
            });
            s.settle();

            let texts = chart_texts(&mut s);
            assert!(
                texts.iter().any(|t| t == "0,5" || t == "1,5" || t == "2,5"),
                "{label}: column chart Y-axis ticks must use comma decimal, got: {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t == "1,5") && texts.iter().any(|t| t == "2,25"),
                "{label}: column chart data labels must show '1,5' and '2,25', got: {texts:?}"
            );
            assert!(
                !texts.iter().any(|t| t == "0.5" || t == "1.5" || t == "2.25"),
                "{label}: dot-decimal label leaked into chart: {texts:?}"
            );

            // Also verify chart_ex path (waterfall) under comma region.
            select_cells(&mut s, (0, 0), (0, 1));
            s.menu("pptx.insert-chart.waterfall");
            s.settle();
            let all_texts = chart_texts(&mut s);
            assert!(
                all_texts.iter().any(|t| t.contains(',')),
                "{label}: chart_ex waterfall labels must use comma decimal, got: {all_texts:?}"
            );
            assert!(
                !all_texts.iter().any(|t| t == "0.5" || t == "1.5" || t == "2.25"),
                "{label}: dot-decimal leaked into chart_ex waterfall: {all_texts:?}"
            );
        });
    }

    // de-CH: apostrophe thousands grouping (\u{2019}) and dot decimal in chart ticks/labels.
    with_region(Region::named("de-CH").unwrap(), || {
        let mut s = new_sheet();
        s.click_cell("A1");
        s.enter("1234.5", "enter");
        s.click_cell("A2");
        s.enter("2500.75", "enter");
        set_number_format(
            &mut s,
            CellRange { first_row: 0, first_column: 0, last_row: 1, last_column: 0 },
            "#,##0.00",
        );
        select_cells(&mut s, (0, 0), (0, 1));
        s.menu("pptx.insert-chart.column");
        s.settle();
        s.update(|e, _, cx| {
            e.change_sheet_chart(
                |c| {
                    for g in &mut c.groups {
                        for ser in &mut g.series {
                            ser.labels = Some(DataLabels {
                                show_value: true,
                                ..Default::default()
                            });
                        }
                    }
                },
                cx,
            );
        });
        s.settle();
        let texts = chart_texts(&mut s);
        assert!(
            texts.iter().any(|t| t.contains('\u{2019}')),
            "de-CH: chart labels must use U+2019 thousands separator, got: {texts:?}"
        );
    });
}

/// T11 (R8, D1 Plan A): F2 edit and formula-bar edit text use the regional decimal separator
/// so pressing F2 -> Enter roundtrips cleanly as `CellValue::Number` (never turns into text).
fn t11_f2_enter_roundtrip_keeps_number() {
    for (label, region) in [
        ("pl-PL", polish_region()),
        ("de-DE", Region::named("de-DE").unwrap()),
    ] {
        with_region(region, || {
            let mut s = new_sheet();

            // Plain decimal number: 1,5
            s.click_cell("A1");
            s.enter("1,5", "enter");
            assert_eq!(s.value("A1"), CellValue::Number(1.5), "{label}: A1 initial value");
            assert_eq!(s.shown("A1"), "1,5", "{label}: A1 initial display");

            s.click_cell("A1");
            s.key("f2");
            s.settle();
            let edit_a1 = s.with(|e, _| e.cell_edit().map(|c| c.text.clone()));
            assert_eq!(edit_a1.as_deref(), Some("1,5"), "{label}: F2 edit text for A1 must use comma");
            s.key("enter");
            s.settle();
            assert_eq!(s.value("A1"), CellValue::Number(1.5), "{label}: A1 must stay Number after F2->Enter");
            assert_eq!(s.shown("A1"), "1,5", "{label}: A1 display after F2->Enter");

            // Percentage: 12,5% (Excel auto-applies 0.00% display -> "12,50%", while F2 edit shows "12,5%")
            s.click_cell("A2");
            s.enter("12,5%", "enter");
            assert_eq!(s.value("A2"), CellValue::Number(0.125), "{label}: A2 initial value");
            assert_eq!(s.shown("A2"), "12,50%", "{label}: A2 initial display");

            s.click_cell("A2");
            s.key("f2");
            s.settle();
            let edit_a2 = s.with(|e, _| e.cell_edit().map(|c| c.text.clone()));
            assert_eq!(edit_a2.as_deref(), Some("12,5%"), "{label}: F2 edit text for A2 must use comma");
            s.key("enter");
            s.settle();
            assert_eq!(s.value("A2"), CellValue::Number(0.125), "{label}: A2 must stay Number after F2->Enter");
            assert_eq!(s.shown("A2"), "12,50%", "{label}: A2 display after F2->Enter");
        });
    }
}

/// T13 (R9): changing `app.region.name` via `settings_dialog::choose_region` immediately updates
/// open workbook cell display text (without dirtying the workbook), status bar summary, and chart labels.
fn t13_switching_region_updates_open_sheet_status_and_chart() {
    let _env = SettingsEnvGuard::new("xlsx::issue467_t13_switching_region");

    let mut s = new_sheet();
    s.update(|_, _, cx| settings_dialog::choose_region("en-US", cx));
    s.settle();

    // Populate cells & chart while in en-US.
    s.click_cell("A1");
    s.enter("1234.5", "enter");
    set_number_format(
        &mut s,
        CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 },
        "#,##0.00",
    );
    s.click_cell("B1");
    s.enter("1.5", "enter");
    s.click_cell("B2");
    s.enter("2.25", "enter");
    select_cells(&mut s, (1, 0), (1, 1));
    s.menu("pptx.insert-chart.column");
    s.settle();

    // Mark clean baseline so we can verify region switch does not dirty the document.
    s.update(|e, _, _| e.document.mark_clean());
    assert!(!s.with(|e, _| e.document.is_dirty()), "clean before region switch");

    // Re-select B1:B2 for status bar check.
    select_cells(&mut s, (1, 0), (1, 1));
    assert_eq!(s.shown("A1"), "1,234.50", "en-US initial A1");
    let us_summary = s.with(|e, _| e.range_summary()).expect("en-US summary");
    assert!(us_summary.contains("1.875") && us_summary.contains("3.75"), "en-US summary: {us_summary:?}");
    let us_chart = chart_texts(&mut s);
    assert!(us_chart.iter().any(|t| t == "0.5" || t == "1.5" || t == "2.5"), "en-US chart: {us_chart:?}");

    // Switch dynamically to de-DE: open sheet, status bar, and chart update immediately without dirtying.
    s.update(|_, _, cx| settings_dialog::choose_region("de-DE", cx));
    s.settle();
    assert_eq!(s.shown("A1"), "1.234,50", "de-DE dynamic A1");
    assert_eq!(s.shown("B1"), "1,5", "de-DE dynamic B1");
    assert_eq!(s.shown("B2"), "2,25", "de-DE dynamic B2");
    assert!(!s.with(|e, _| e.document.is_dirty()), "region switch must not mark workbook dirty");
    let de_summary = s.with(|e, _| e.range_summary()).expect("de-DE summary");
    assert!(de_summary.contains("1,875") && de_summary.contains("3,75"), "de-DE dynamic summary: {de_summary:?}");
    let de_chart = chart_texts(&mut s);
    assert!(de_chart.iter().any(|t| t == "0,5" || t == "1,5" || t == "2,5"), "de-DE dynamic chart: {de_chart:?}");
    assert!(!de_chart.iter().any(|t| t == "0.5" || t == "1.5" || t == "2.5"), "en-US ticks lingered: {de_chart:?}");

    // Switch back to en-US: everything reverts immediately.
    s.update(|_, _, cx| settings_dialog::choose_region("en-US", cx));
    s.settle();
    assert_eq!(s.shown("A1"), "1,234.50", "reverted en-US A1");
    assert!(!s.with(|e, _| e.document.is_dirty()), "revert must not mark workbook dirty");
    let reverted_summary = s.with(|e, _| e.range_summary()).expect("reverted summary");
    assert!(reverted_summary.contains("1.875") && reverted_summary.contains("3.75"), "reverted summary: {reverted_summary:?}");
    let reverted_chart = chart_texts(&mut s);
    assert!(reverted_chart.iter().any(|t| t == "0.5" || t == "1.5" || t == "2.5"), "reverted chart: {reverted_chart:?}");
}

/// T15 (R10): UI display language is orthogonal to numeric separators; region setting alone decides.
fn t15_region_decides_not_ui_language() {
    // English UI + de-DE region -> comma decimal, dot thousands.
    {
        let _lang = LangGuard::set(Language::English);
        with_region(Region::named("de-DE").unwrap(), || {
            let mut s = new_sheet();
            s.click_cell("A1");
            s.enter("1234,5", "enter");
            set_number_format(
                &mut s,
                CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 },
                "#,##0.00",
            );
            s.click_cell("B1");
            s.enter("1,5", "enter");
            s.click_cell("B2");
            s.enter("2,25", "enter");
            select_cells(&mut s, (1, 0), (1, 1));
            assert_eq!(s.shown("A1"), "1.234,50", "EN UI + de-DE region A1");
            let summary = s.with(|e, _| e.range_summary()).expect("summary");
            assert!(summary.contains("1,875") && summary.contains("3,75"), "EN UI + de-DE summary: {summary:?}");
        });
    }

    // Polish UI + en-US region -> dot decimal, comma thousands.
    {
        let _lang = LangGuard::set(Language::Polish);
        with_region(Region::named("en-US").unwrap(), || {
            let mut s = new_sheet();
            s.click_cell("A1");
            s.enter("1234.5", "enter");
            set_number_format(
                &mut s,
                CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 },
                "#,##0.00",
            );
            s.click_cell("B1");
            s.enter("1.5", "enter");
            s.click_cell("B2");
            s.enter("2.25", "enter");
            select_cells(&mut s, (1, 0), (1, 1));
            assert_eq!(s.shown("A1"), "1,234.50", "PL UI + en-US region A1");
            let summary = s.with(|e, _| e.range_summary()).expect("summary");
            assert!(summary.contains("1.875") && summary.contains("3.75"), "PL UI + en-US summary: {summary:?}");
        });
    }
}
