// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0187 T12 (tasks/doc/test-design/K0187-filter-live-update.md): リアルタイム更新 is one setting of the app, the same in every workbook and window.

use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe as buttons;
use crate::xlsx::scenarios::SheetSteps;
use crate::xlsx::ext::*;

/// The setting of リアルタイム更新 (`crate::xlsx`'s `filter::LIVE_UPDATE_KEY`).
const LIVE_UPDATE_KEY: &str = "xlsx.filter.live-update";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0187_t12_shared_by_every_workbook_and_window", shared_by_every_workbook_and_window)]
}

fn workbook(name: &str) -> std::path::PathBuf {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    crate::shell::scenario::write_input(&path, "名前,金額\n佐藤,100\n鈴木,200\n").unwrap(); // i18n-ok (test data)
    path
}

fn open_panel(s: &mut Scenario) -> bool {
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let corner = s.with(|e, _| e.cell_corner(0, 0)).unwrap();
    s.click((f32::from(corner.x) - 6.0, f32::from(corner.y) - 6.0));
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "the ▼ opens its panel");
    buttons::toggle_of("filter-live-update").expect("the check box of リアルタイム更新").0
}

/// T12: unticked in the panel of B1's window, the panel of another workbook's window (a second window of the app) has it unticked too.
fn shared_by_every_workbook_and_window() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let first_path = workbook("k0187-t12-first.csv");
    let mut s = Scenario::open(&first_path.to_string_lossy());
    let _probe = buttons::Probe::new();
    assert!(open_panel(&mut s));
    s.settle();
    buttons::click(&mut s, "filter-live-update");
    s.settle();
    buttons::click(&mut s, "filter-cancel");
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_none()));
    let windows = s.window_count();
    let first = s.with(|e, _| e as *const _ as usize);
    let second_path = workbook("k0187-t12-second.csv");
    s.with_app(|cx| crate::shell::app::open_editor_for(second_path, None, cx));
    s.settle();
    assert_eq!(s.window_count(), windows + 1, "a second window");
    assert!(s.use_window_showing(|e| e as *const _ as usize != first), "the second window's editor");
    assert!(!open_panel(&mut s), "unticked in the other workbook's window too");
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}
