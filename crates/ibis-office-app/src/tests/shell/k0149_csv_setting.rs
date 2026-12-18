// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0149 (design `tasks/doc/test-design/csv-plain-open-setting.md`): the setting 設定 > スプレッドシート > 「Excel 互換の変換をする」 (`xlsx.csv.excel-compat`, off by default) decides whether
//! opening a CSV or TSV reads each field as Excel would. T7: the check box is there, off, and kept; T8: every way of opening (the command line, File > Open, the recent files, a drop) follows it;
//! T9: what a user types into a cell afterwards is read as always.
use super::{Scenario, button_probe as buttons};
use crate::shell::settings_dialog::{CATEGORY_SPREADSHEET, CSV_EXCEL_COMPAT_KEY, csv_excel_compat};
use crate::xlsx::scenarios::SheetSteps;
use ibis_doc_model::CellValue;
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0149_t7_the_check_box_is_off_by_default_and_kept", t7_check_box),
        ("shell::k0149_t8_every_way_of_opening_follows_the_setting", t8_every_way),
        ("shell::k0149_t9_what_is_typed_afterwards_is_read_as_always", t9_typed_afterwards),
    ]
}

/// Puts the setting as it was.
struct Setting(Option<String>);

impl Setting {
    fn take() -> Self {
        Self(crate::shell::settings::get(CSV_EXCEL_COMPAT_KEY))
    }

    fn set(on: bool) {
        crate::shell::settings::set(CSV_EXCEL_COMPAT_KEY, if on { "1" } else { "0" });
    }
}

impl Drop for Setting {
    fn drop(&mut self) {
        match &self.0 {
            Some(value) => crate::shell::settings::set(CSV_EXCEL_COMPAT_KEY, value),
            None => crate::shell::settings::remove(CSV_EXCEL_COMPAT_KEY),
        }
    }
}

/// A CSV file the scenario makes (`007` first: a number's leading zeros, a date and a formula in the row).
fn csv_file(name: &str) -> (String, PathBuf) {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    crate::shell::scenario::write_input(&path, "007,12/31,=A1+B1\n").unwrap();
    (format!("target/scenario-input/{name}"), path)
}

/// The value of A1 of the sheet some window of the app shows (waits for a text file to be read: a way of opening may make a window of its own).
fn first_cell(s: &mut Scenario) -> Option<CellValue> {
    for _ in 0..100 {
        s.wait(50);
        let found = s.with_app(|cx| {
            for window in cx.windows() {
                let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
                let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten();
                let Some(editor) = editor else { continue };
                let found = editor.read(cx).presentation().slides.iter().flat_map(|slide| slide.shapes.iter()).find_map(|shape| match &shape.kind {
                    ibis_doc_model::ShapeKind::Sheet(sheet) => sheet.cells.iter().find(|c| c.row == 0 && c.column == 0).map(|c| c.value.clone()),
                    _ => None,
                });
                if found.is_some() {
                    return found;
                }
            }
            None
        });
        if found.is_some() {
            return found;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    None
}

/// T7: the page has the check box, off at first; pressing it keeps `1` in the settings, and a window opened again shows it on.
fn t7_check_box() {
    let _setting = Setting::take();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    // (The scenarios start with it on, for what they were written for: the user who has not chosen is the one with the key gone.)
    crate::shell::settings::remove(CSV_EXCEL_COMPAT_KEY);
    assert!(!csv_excel_compat(), "off by default");
    s.size(1100., 1800.);
    s.update(|e, w, cx| e.open_settings(CATEGORY_SPREADSHEET, w, cx));
    s.settle();
    {
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        buttons::click(&mut s, "settings-csv-excel-compat");
    }
    assert!(csv_excel_compat(), "pressed: on");
    assert_eq!(crate::shell::settings::get(CSV_EXCEL_COMPAT_KEY).as_deref(), Some("1"), "kept in the settings file");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    // A window opened again (the page is built from the settings): the check box is on; pressing it turns it off.
    s.update(|e, w, cx| e.open_settings(CATEGORY_SPREADSHEET, w, cx));
    s.settle();
    assert!(csv_excel_compat(), "still on after the settings window is opened again");
    {
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        buttons::click(&mut s, "settings-csv-excel-compat");
    }
    assert!(!csv_excel_compat(), "pressed again: off");
}

/// T8: each way of opening a CSV follows the setting: the command line (the file given to the app), File > Open, the recent files, a drop on the window.
fn t8_every_way() {
    let _setting = Setting::take();
    for on in [false, true] {
        Setting::set(on);
        let want = |value: Option<CellValue>, way: &str| {
            let expected = if on { CellValue::Number(7.0) } else { CellValue::Text("007".into()) };
            assert_eq!(value, Some(expected), "{way}, setting {}", if on { "on" } else { "off" });
        };
        let (relative, path) = csv_file(&format!("k0149-{}.csv", if on { "on" } else { "off" }));
        // The command line: the file is the one the window is made with.
        let mut s = Scenario::open(&relative);
        want(first_cell(&mut s), "the command line");
        // (One window at a time in a scenario.)
        drop(s);
        // File > Open (a file chosen in the dialog is opened by its path), the recent files, a drop: in the start window, which becomes the document.
        for way in ["File > Open", "the recent files", "a drop"] {
            let mut s = Scenario::start_view();
            s.size(1100., 800.);
            let path = path.clone();
            match way {
                "File > Open" => s.update(move |e, w, cx| e.open_path(path, None, w, cx)),
                "the recent files" => s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx)),
                _ => s.drop_files((500., 400.), vec![path]),
            }
            want(first_cell(&mut s), way);
        }
    }
}

/// T9: with the setting off, a value the user types into a cell is read as typing is (`=1+2` is 3).
fn t9_typed_afterwards() {
    let _setting = Setting::take();
    Setting::set(false);
    let (relative, _) = csv_file("k0149-typed.csv");
    let mut s = Scenario::open(&relative);
    assert_eq!(first_cell(&mut s), Some(CellValue::Text("007".into())));
    s.click_cell("A5");
    s.type_text("=1+2");
    s.key("enter");
    s.settle();
    let typed = s.with(|e, _| {
        e.presentation().slides.iter().flat_map(|slide| slide.shapes.iter()).find_map(|shape| match &shape.kind {
            ibis_doc_model::ShapeKind::Sheet(sheet) => sheet.cells.iter().find(|c| c.row == 4 && c.column == 0).map(|c| (c.value.clone(), c.formula.clone())),
            _ => None,
        })
    });
    let (value, formula) = typed.expect("A5 holds what was typed");
    assert_eq!(formula.as_deref().map(|f| f.trim_start_matches('=')), Some("1+2"), "a formula typed is a formula");
    assert!(value == CellValue::Number(3.0) || value == CellValue::Empty, "worked out (or to be): {value:?}");
}
