// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0089, changed by K0164: in a narrow window of a touch device (`narrow_layout::bars_at_bottom`) the spreadsheet screen's formula bar is at the lower
//! edge of the body, just above the sheet tabs (design: `tasks/doc/test-design/K0164-mobile-sheet-formula-bar-above-tabs.md`; FB1 is its T1, FB5 its T6). K0061's
//! bottom order is the document, the status bar, the menu bar, the toolbar, and the toolbar is the last row of every screen. A wide window is as it was
//! (the formula bar above the grid, under the toolbar). With the soft keyboard up (K0064) the bars at the bottom give way to the keyboard's toolbar; the
//! formula bar and the sheet tabs, which belong to the body, stay just above it (K0164 D1, A).
use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::*;
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0164_t1_the_formula_bar_is_just_above_the_sheet_tabs", fb1_order),
        ("shell::k0089_fb2_the_formula_bar_still_edits_the_cell", fb2_edits),
        ("shell::k0089_fb3_a_wide_window_and_a_mouse_keep_the_formula_bar_above_the_grid", fb3_unchanged),
        ("shell::k0089_fb4_the_expanded_formula_bar_grows_upward_and_overlaps_no_bar", fb4_expanded),
        ("shell::k0164_t6_with_the_soft_keyboard_the_formula_bar_and_the_tabs_stay_above_the_keyboards_toolbar", fb5_keyboard),
        ("shell::k0089_fb6_the_layout_follows_the_window_and_the_finger", fb6_follows),
        ("shell::k0164_t9_without_sheet_tabs_the_formula_bar_is_under_the_grid", t9_no_tabs),
        ("shell::k0164_t10_a_turn_of_the_window_changes_the_order_each_time", t10_turn),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![]
}

fn book(width: f32, height: f32, touch: bool) -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(width, height);
    s.update(move |e, _, cx| {
        e.set_touch_seen(touch);
        cx.notify();
    });
    s.settle();
    s
}

/// The rows of a spreadsheet window, as drawn (tops and bottoms in points): the formula bar, the toolbar, the menu bar's first button, the first cell's
/// middle.
#[derive(Debug, Clone, Copy)]
struct Rows {
    formula: (f32, f32),
    toolbar: (f32, f32),
    tabs: (f32, f32),
    menu_top: f32,
    first_cell_y: f32,
}

/// The formula bar's row ends where the sheet tabs begin: the probes record the inside of each (the bar's bottom border, 1 pt, and the tabs' top border, 1 pt, lie between the two
/// rectangles), so the rectangles are 2 pt apart, to the rounding of a pixel.
fn abuts(formula_bottom: f32, tabs_top: f32) -> bool {
    (tabs_top - formula_bottom - 2.0).abs() <= 0.5
}

fn rows(s: &mut Scenario) -> Rows {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    // The bar's whole row (its own padding included: the probe "formula-bar"), not its text field (`bar_bounds`).
    let formula = buttons::bounds("formula-bar").unwrap_or_else(|| panic!("the formula bar's row: {:?}", buttons::all()));
    let toolbar = s.with(|e, _| e.toolbar_bounds.get());
    let menu = buttons::bounds("menu-button-menu.file").or_else(|| buttons::bounds("menu-button-menu.edit")).unwrap_or_else(|| panic!("a menu of the bar: {:?}", buttons::all()));
    let cell = s.with(|e, _| e.cell_center(0, 0)).expect("a cell is on screen");
    let tabs = buttons::bounds("sheet-tabs").unwrap_or_else(|| panic!("the sheet tabs: {:?}", buttons::all()));
    Rows { formula: (f32::from(formula.top()), f32::from(formula.bottom())), tabs: (f32::from(tabs.top()), f32::from(tabs.bottom())), toolbar: (f32::from(toolbar.top()), f32::from(toolbar.bottom())), menu_top: f32::from(menu.top()), first_cell_y: f32::from(cell.y) }
}

/// FB1 = K0164 T1: under 720 px on a touch device (719 and 400, 874 high) from the top the grid, the formula bar, the sheet tabs, the menu bar, the toolbar:
/// the formula bar's row ends where the sheet tabs begin (`abuts`), and the toolbar is the last row, at the window's bottom.
fn fb1_order() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    for width in [719.0, 400.0] {
        let mut s = book(width, 874.0, true);
        let r = rows(&mut s);
        assert!(r.first_cell_y < r.formula.0, "{width}: the grid is above the formula bar ({r:?})");
        assert!(abuts(r.formula.1, r.tabs.0), "{width}: the formula bar is just above the sheet tabs ({r:?})");
        assert!(r.tabs.1 <= r.menu_top + 1.0, "{width}: the sheet tabs are above the menu bar ({r:?})");
        assert!(r.menu_top <= r.toolbar.0 + 1.0, "{width}: the menu bar is above the toolbar ({r:?})");
        assert!(r.toolbar.1 <= 874.5 && r.toolbar.1 >= 874.0 - 1.0 - 8.0, "{width}: the toolbar is the last row, at the window's bottom ({r:?})");
    }
}

/// FB2: the bar at the bottom works: a tap on its text, typing and Enter put the text in the cell (A1) the bar belongs to.
fn fb2_edits() {
    let mut s = book(719.0, 874.0, true);
    let r = rows(&mut s);
    s.click_cell("A1");
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let text = buttons::bounds("formula-bar-text").map(|b| b.center()).unwrap_or_else(|| point(px(200.), px((r.formula.0 + r.formula.1) / 2.0)));
    let t = |phase| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: text, predicted_position: None, force: None });
    s.dispatch(vec![t(TouchPhase::Started)]);
    s.advance_ms(60);
    s.dispatch(vec![t(TouchPhase::Ended)]);
    s.settle();
    s.key("cmd-a");
    s.type_text("k0089");
    s.key("enter");
    s.settle();
    assert_eq!(s.shown("A1"), "k0089", "the text typed in the bar at the bottom is the cell's");
}

/// FB3 (unchanged; passes now): at 720 and wider with a finger, and under 720 with a mouse only (K0077), the formula bar is under the toolbar and above
/// the grid, as it was.
fn fb3_unchanged() {
    // K0131: a narrow window has its bars (the formula bar too) at the bottom with a mouse as well: only the wide windows are as they were.
    for (width, touch) in [(720.0, true), (1200.0, true), (720.0, false), (1200.0, false)] {
        let mut s = book(width, 874.0, touch);
        let r = rows(&mut s);
        assert!(r.menu_top <= r.toolbar.0 + 1.0, "{width} touch {touch}: the menu bar then the toolbar ({r:?})");
        assert!(r.toolbar.1 <= r.formula.0 + 1.0, "{width} touch {touch}: the formula bar is under the toolbar ({r:?})");
        assert!(r.formula.1 <= r.first_cell_y, "{width} touch {touch}: and above the grid ({r:?})");
    }
}

/// FB4: the formula bar expanded (its ▼, `toggle_formula_bar_expanded`) grows upward: its bottom stays where it was (on the sheet tabs), it is taller, and the
/// sheet tabs and the bars below it do not move.
fn fb4_expanded() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = book(719.0, 874.0, true);
    let before = rows(&mut s);
    s.update(|e, _, cx| e.toggle_formula_bar_expanded(cx));
    s.settle();
    let after = rows(&mut s);
    assert!(after.formula.1 - after.formula.0 > before.formula.1 - before.formula.0 + 20.0, "it is taller ({before:?} -> {after:?})");
    assert!((after.formula.1 - before.formula.1).abs() < 1.5, "its bottom is where it was ({before:?} -> {after:?})");
    assert!(after.formula.1 <= after.tabs.0 + 1.5 && (after.tabs.0 - before.tabs.0).abs() < 1.5, "the sheet tabs are below it and did not move ({before:?} -> {after:?})");
    assert!((after.toolbar.0 - before.toolbar.0).abs() < 1.5, "the toolbar did not move ({before:?} -> {after:?})");
}

/// FB5 = K0164 T6 (D1, A): with the soft keyboard up (a phone's, 300 pt) the menu bar and the toolbar give way to the keyboard's toolbar as K0064 has it, and the
/// formula bar and the sheet tabs, which belong to the body, stay: the tabs' bottom at the keyboard's toolbar's top, the formula bar just above the tabs, all above the keyboard.
fn fb5_keyboard() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = book(719.0, 874.0, true);
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let kbd = buttons::bounds("kbd-undo").or_else(|| buttons::bounds("kbd-hide")).unwrap_or_else(|| panic!("the keyboard's toolbar: {:?}", buttons::all()));
    let formula = buttons::bounds("formula-bar").unwrap_or_else(|| panic!("the formula bar's row: {:?}", buttons::all()));
    let tabs = buttons::bounds("sheet-tabs").unwrap_or_else(|| panic!("the sheet tabs: {:?}", buttons::all()));
    assert!(f32::from(tabs.bottom()) <= f32::from(kbd.top()) + 1.5, "the sheet tabs are above the keyboard's toolbar ({tabs:?} {kbd:?})");
    assert!(abuts(f32::from(formula.bottom()), f32::from(tabs.top())), "the formula bar is just above the sheet tabs ({formula:?} {tabs:?})");
    assert!(f32::from(kbd.bottom()) <= 874.0 - 300.0 + 1.5, "all above the keyboard ({kbd:?})");
    assert!(buttons::bounds("menu-button-menu.file").is_none(), "the menu bar is not drawn under the keyboard's toolbar");
    let cell = s.with(|e, _| e.cell_center(0, 0)).expect("the grid is on screen");
    assert!(f32::from(cell.y) < f32::from(formula.top()), "the grid is above the formula bar");
}

/// FB6: the layout follows the window and the finger: a touch window 1200 → 719 → 1200 has the formula bar above the grid, at the bottom, above the grid
/// again; a mouse-only 719 keeps it above the grid, and the first touch moves it down.
fn fb6_follows() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    {
        let mut s = book(1200.0, 874.0, true);
        let r = rows(&mut s);
        assert!(r.formula.1 <= r.first_cell_y, "1200: above the grid ({r:?})");
        s.size(719.0, 874.0);
        s.settle();
        let r = rows(&mut s);
        assert!(r.formula.0 > r.first_cell_y && r.formula.1 <= r.toolbar.0 + 1.0, "719: low, above the bars ({r:?})");
        s.size(1200.0, 874.0);
        s.settle();
        let r = rows(&mut s);
        assert!(r.formula.1 <= r.first_cell_y, "back at 1200: above the grid ({r:?})");
    }
    let mut s = book(719.0, 874.0, false);
    let r = rows(&mut s);
    assert!(r.formula.0 > r.first_cell_y, "719 with a mouse (K0131): low too ({r:?})");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    let r = rows(&mut s);
    assert!(r.formula.0 > r.first_cell_y, "the first touch: still low ({r:?})");
}

/// K0164 T9: a sheet without tabs (the data grid in a chart's pane with one sheet, `shows_sheet_tabs` false) in a narrow touch window: the formula bar is just under the grid,
/// and there are no sheet tabs.
fn t9_no_tabs() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(390.0, 844.0);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.grid_only = true;
        cx.notify();
    });
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(!s.with(|e, _| e.shows_sheet_tabs()), "a grid-only sheet of one workbook sheet has no tabs");
    assert!(buttons::bounds("sheet-tabs").is_none(), "no sheet tabs are drawn");
    let formula = buttons::bounds("formula-bar").unwrap_or_else(|| panic!("the formula bar's row: {:?}", buttons::all()));
    let cell = s.with(|e, _| e.cell_center(0, 0)).expect("the grid is on screen");
    assert!(f32::from(cell.y) < f32::from(formula.top()), "the formula bar is under the grid ({formula:?})");
}

/// K0164 T10: the window turned, 1000 wide -> 390 -> 1000 (a tablet or phone turned): each time the order is the window's own, nothing of the earlier one stays: wide the formula bar is above
/// the grid; narrow it is under the grid, on the sheet tabs, above the menu bar and the toolbar.
fn t10_turn() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = book(1000.0, 844.0, true);
    let r = rows(&mut s);
    assert!(r.formula.1 <= r.first_cell_y, "1000: the formula bar is above the grid ({r:?})");
    for width in [390.0, 1000.0, 390.0] {
        s.size(width, 844.0);
        s.settle();
        let r = rows(&mut s);
        if width < 720.0 {
            assert!(r.first_cell_y < r.formula.0 && abuts(r.formula.1, r.tabs.0) && r.tabs.1 <= r.menu_top + 1.0 && r.menu_top <= r.toolbar.0 + 1.0, "{width}: grid, formula bar, tabs, menu bar, toolbar ({r:?})");
        } else {
            assert!(r.formula.1 <= r.first_cell_y && r.toolbar.1 <= r.formula.0 + 1.0, "{width}: the formula bar is above the grid, under the toolbar ({r:?})");
        }
    }
}
