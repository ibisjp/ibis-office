// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0256: Title-bar tab strip `+ ▼` new-tab menu and tab right-click context menu unified onto
//! the shared `gpui_kit::component::menu::PopupMenu` (`BaseEditor::open_popup_entries` + `chrome::fill_menu`).
//! Independent test design: `tasks/doc/test-design/K0256-tab-bar-popup-menu.md` (T01-T10; T11 in
//! `k0214_tabs_rule.rs` & `scripts/lint-shared-parts.py`).

use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use super::{Scenario, button_probe as buttons, repo_root};
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0256_t01_plus_dropdown_outside_clicks", t01_plus_dropdown_outside_clicks),
        ("shell::k0256_t02_tab_context_menu_outside_clicks", t02_tab_context_menu_outside_clicks),
        ("shell::k0256_t03_dismiss_paths_and_focus_return", t03_dismiss_paths_and_focus_return),
        ("shell::k0256_t04_plus_dropdown_keyboard_and_all_four_kinds", t04_plus_dropdown_keyboard_and_all_four_kinds),
        ("shell::k0256_t05_tab_context_menu_two_windows_and_keyboard", t05_tab_context_menu_two_windows_and_keyboard),
        ("shell::k0256_t06_narrow_light_dark_and_touch_height", t06_narrow_light_dark_and_touch_height),
        ("shell::k0256_t07_all_five_formats", t07_all_five_formats),
        ("shell::k0256_t09_untouched_tab_features_and_no_double_popup", t09_untouched_tab_features_and_no_double_popup),
        ("shell::k0256_t10_boundary_external_close_and_single_tab_disabled", t10_boundary_external_close_and_single_tab_disabled),
    ]
}

fn center(id: &str) -> (f32, f32) {
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("{id} not rendered; available: {:?}", buttons::all()));
    (f32::from(b.center().x), f32::from(b.center().y))
}

fn popup_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.shape_edit.popup.is_some())
}

fn middle_click(s: &mut Scenario, (x, y): (f32, f32)) {
    let position = point(px(x), px(y));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Middle, position, click_count: 1, ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Middle, position, click_count: 1, ..Default::default() }),
    ]);
}

fn five_outside_targets(s: &mut Scenario) -> Vec<(&'static str, (f32, f32))> {
    let bar = buttons::bounds("document-tab-bar").expect("document-tab-bar bounds");
    let title_empty = (f32::from(bar.origin.x + bar.size.width) - 24.0, f32::from(bar.center().y));
    let other_tab = center("doc-tab-1");
    let _ = s;
    vec![
        ("document body", (600.0, 420.0)),
        ("toolbar", (200.0, 82.0)),
        ("another tab", other_tab),
        ("title bar empty space", title_empty),
        ("menu bar", (72.0, 48.0)),
    ]
}

/// T01 (R01, R02): clicking `+ ▼` opens shared `PopupMenu`; clicking any of the 5 outside areas dismisses it immediately.
fn t01_plus_dropdown_outside_clicks() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    let targets = five_outside_targets(&mut s);
    for (label, pos) in targets {
        buttons::click(&mut s, "doc-tab-new-menu");
        s.settle();
        assert!(popup_open(&mut s), "{label}: +▼ popup must open");
        assert!(buttons::bounds("menu-item-tab.new.document").is_some(), "{label}: shared PopupMenu items rendered");

        s.click(pos);
        s.settle();
        assert!(!popup_open(&mut s), "{label}: outside click at {pos:?} must dismiss +▼ popup immediately");
    }
}

/// T02 (R01, R02): right-clicking a tab opens shared `PopupMenu`; clicking any of the 5 outside areas dismisses it immediately.
fn t02_tab_context_menu_outside_clicks() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(1, w, cx);
    });
    s.settle();

    // Open context menu on tab 1 (right side) so tab 0 lies strictly outside the menu rect.
    let bar = buttons::bounds("document-tab-bar").expect("document-tab-bar bounds");
    let title_empty = (f32::from(bar.origin.x + bar.size.width) - 24.0, f32::from(bar.center().y));
    let targets = vec![
        ("document body", (600.0, 420.0)),
        ("toolbar", (200.0, 82.0)),
        ("another tab", center("doc-tab-0")),
        ("title bar empty space", title_empty),
        ("menu bar", (72.0, 48.0)),
    ];
    for (label, pos) in targets {
        s.right_click(center("doc-tab-1"));
        s.settle();
        assert!(popup_open(&mut s), "{label}: tab context popup must open");
        assert!(buttons::bounds("menu-item-tab.close").is_some(), "{label}: shared PopupMenu tab.close rendered");

        s.click(pos);
        s.settle();
        assert!(!popup_open(&mut s), "{label}: outside click at {pos:?} must dismiss tab context popup immediately");
    }
}

/// T03 (R03): both menus dismiss via (a) Escape, (b) re-clicking `▼`, (c) clicking an item, and (d) window deactivation,
/// returning keyboard focus cleanly to the editor afterwards.
fn t03_dismiss_paths_and_focus_return() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    // (a) Escape closes both menus and returns focus to editor.
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    s.key("escape");
    s.settle();
    assert!(!popup_open(&mut s), "(a) Escape closes +▼ menu");
    s.type_text("K0256ESC");
    s.settle();
    assert!(s.with(|e, _| e.is_dirty()), "(a) focus returned to editor after +▼ Escape");

    s.right_click(center("doc-tab-0"));
    s.settle();
    assert!(popup_open(&mut s));
    s.key("escape");
    s.settle();
    assert!(!popup_open(&mut s), "(a) Escape closes tab context menu");

    // (b) Re-clicking `▼` toggles closed (popup_guard absorbs the outside press so it does NOT reopen).
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    s.click(center("doc-tab-new-menu"));
    s.settle();
    assert!(!popup_open(&mut s), "(b) re-clicking ▼ closes +▼ menu without reopening");

    // (c) Clicking an item executes the action and closes the menu.
    let before = s.with(|e, _| e.tab_count());
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    buttons::click(&mut s, "menu-item-tab.new.presentation");
    s.settle();
    assert!(!popup_open(&mut s), "(c) clicking item closes +▼ menu");
    assert_eq!(s.with(|e, _| e.tab_count()), before + 1);
    assert_eq!(s.with(|e, _| e.kind()), Kind::Presentation);

    // Tab context item click: move active tab left.
    s.right_click(center("doc-tab-2"));
    s.settle();
    assert!(popup_open(&mut s));
    buttons::click(&mut s, "menu-item-tab.move-left");
    s.settle();
    assert!(!popup_open(&mut s), "(c) clicking item closes tab context menu");
    assert_eq!(s.with(|e, _| e.active_tab_index()), 1);

    // (d) Window deactivation closes both menus and keeps editor ready on reactivation.
    // Activate the headless window first so `window_was_active` transitions true -> false on deactivation.
    s.simulate_window_active(true);
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    s.simulate_window_active(false);
    assert!(!popup_open(&mut s), "(d) window deactivation closes +▼ menu");
    s.simulate_window_active(true);

    s.right_click(center("doc-tab-0"));
    s.settle();
    assert!(popup_open(&mut s));
    s.simulate_window_active(false);
    assert!(!popup_open(&mut s), "(d) window deactivation closes tab context menu");
    s.simulate_window_active(true);
}

/// T04 (R04, R05): `+ ▼` keyboard navigation (`down` + `enter`) and mouse clicks for all 4 kinds.
fn t04_plus_dropdown_keyboard_and_all_four_kinds() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.settle();

    // Keyboard: open `+ ▼`, press `down` twice (Document -> Workbook), press `enter`.
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    s.key("down");
    s.key("down");
    s.key("enter");
    s.settle();
    assert!(!popup_open(&mut s), "Enter executes and closes +▼ menu");
    assert_eq!(s.with(|e, _| e.tab_count()), 2);
    assert_eq!(s.with(|e, _| e.kind()), Kind::Workbook, "keyboard selected Workbook");

    // Mouse clicks for all 4 kinds.
    for (item_id, expected) in [
        ("menu-item-tab.new.document", Kind::Document),
        ("menu-item-tab.new.workbook", Kind::Workbook),
        ("menu-item-tab.new.presentation", Kind::Presentation),
        ("menu-item-tab.new.diagram", Kind::Diagram),
    ] {
        let count_before = s.with(|e, _| e.tab_count());
        buttons::click(&mut s, "doc-tab-new-menu");
        s.settle();
        assert!(popup_open(&mut s));
        buttons::click(&mut s, item_id);
        s.settle();
        assert!(!popup_open(&mut s), "{item_id}: closes popup");
        assert_eq!(s.with(|e, _| e.tab_count()), count_before + 1, "{item_id}: adds 1 tab");
        assert_eq!(s.with(|e, _| e.kind()), expected, "{item_id}: activates {expected:?}");
    }
}

/// T05 (R04, R05): 2 windows (Win A: 3 tabs, Win B: 1 tab); verify enabled/disabled actions,
/// keyboard navigation (`down`/`up`/`enter`), move left/right, detach, move to window B, close, close others.
fn t05_tab_context_menu_two_windows_and_keyboard() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.new_tab_of_kind(Kind::Diagram, w, cx);
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 4);

    // Detach tab 3 via right-click menu to create Window B (leaving Window A with 3 tabs: Doc, Wb, Pptx).
    s.right_click(center("doc-tab-3"));
    s.settle();
    assert!(popup_open(&mut s));
    buttons::click(&mut s, "menu-item-window.move-tab-to-new-window");
    s.settle();
    assert!(!popup_open(&mut s));
    assert_eq!(s.window_count(), 2, "detach created Window B");
    assert_eq!(s.with(|e, _| e.tab_count()), 3, "Window A has 3 tabs");

    // Refresh so Window A knows about Window B in `open_documents`.
    s.update(|_, w, cx| {
        w.refresh();
        cx.notify();
    });
    s.settle();

    // Tab 0 (leftmost): move-left is disabled; clicking it does nothing, and keyboard skips disabled item to move-right.
    let doc0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    s.right_click(center("doc-tab-0"));
    s.settle();
    assert!(popup_open(&mut s));
    assert!(buttons::bounds("menu-item-tab.move-left").is_some());
    assert!(buttons::bounds("menu-item-tab.move-right").is_some());
    assert!(buttons::bounds("menu-item-tab.move-to-window").is_some(), "Window B listed in move-to-window");
    // K0267: upper section has 3 enabled file-name items (`copy-name`, `copy-path`, `rename`), then separator + disabled `tab.move-left` (skipped) -> 4th `down` lands on `tab.move-right`.
    for _ in 0..4 {
        s.key("down");
    }
    s.key("enter");
    s.settle();
    assert!(!popup_open(&mut s));
    assert_eq!(s.with(|e, _| e.tab(1).unwrap().document_id), doc0_id, "keyboard moved tab 0 right to index 1");

    // Tab 1 (middle): move left back to 0 via mouse click.
    s.right_click(center("doc-tab-1"));
    s.settle();
    buttons::click(&mut s, "menu-item-tab.move-left");
    s.settle();
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), doc0_id, "move-left restored tab to index 0");

    // Move tab 2 to Window B via `menu-item-tab.move-to-window`.
    s.right_click(center("doc-tab-2"));
    s.settle();
    buttons::click(&mut s, "menu-item-tab.move-to-window");
    s.settle();
    assert!(!popup_open(&mut s));
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "tab moved to Window B");

    // Add a 3rd tab then test `close` and `close-others`.
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Presentation, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 3);

    s.right_click(center("doc-tab-2"));
    s.settle();
    buttons::click(&mut s, "menu-item-tab.close");
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "tab.close closed 1 tab");

    let keep_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    s.right_click(center("doc-tab-0"));
    s.settle();
    buttons::click(&mut s, "menu-item-tab.close-others");
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "tab.close-others kept only target tab");
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), keep_id);
}

/// T06 (R06): narrow window (500x600), normal window (1200x800), light/dark theme, and touch mode (36 px row height)
/// keep both menus fully inside the window with 0 px overflow.
fn t06_narrow_light_dark_and_touch_height() {
    struct RestoreTouch;
    impl Drop for RestoreTouch {
        fn drop(&mut self) {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        }
    }
    let _touch_guard = RestoreTouch;
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });

    let assert_items_fit = |width: f32, height: f32, tag: &str| {
        let menu_ids: Vec<String> = buttons::all().into_iter().filter(|id| id.starts_with("menu-item-tab.")).collect();
        assert!(!menu_ids.is_empty(), "{tag}: menu items must be rendered");
        for id in &menu_ids {
            let b = buttons::bounds(id).expect("item bounds");
            let left = f32::from(b.origin.x);
            let top = f32::from(b.origin.y);
            let right = f32::from(b.origin.x + b.size.width);
            let bottom = f32::from(b.origin.y + b.size.height);
            assert!(
                left >= -0.5 && top >= -0.5 && right <= width + 0.5 && bottom <= height + 0.5,
                "{tag}: {id} overflowed window {width}x{height}: ({left}, {top})..({right}, {bottom})"
            );
        }
    };

    // K0269: `>= 720px` boundary narrow tab bar (720x600) in light and dark modes + `< 720px` (500x600) narrow title tap menu.
    s.size(720., 600.);
    s.settle();
    for dark in [false, true] {
        s.with_app(move |cx| crate::shell::palette::force(dark, cx));
        s.settle();

        buttons::click(&mut s, "doc-tab-new-menu");
        s.settle();
        assert!(popup_open(&mut s));
        assert_items_fit(720.0, 600.0, if dark { "narrow720-dark-+v" } else { "narrow720-light-+v" });
        s.key("escape");
        s.settle();

        // Pick the rightmost visible tab inside the 720 px strip so right-click lands within the strip's clip bounds.
        let bar = buttons::bounds("document-tab-bar").expect("720px tab bar bounds");
        // At 720 px the `+ ▼` buttons are in the bar too (K0269 D4): a tab under them is not the one right-clicked.
        let bar_right = ["doc-tab-new", "doc-tab-new-menu"]
            .iter()
            .filter_map(|id| buttons::bounds(id))
            .map(|b| f32::from(b.origin.x))
            .fold(f32::from(bar.origin.x + bar.size.width), f32::min);
        let visible_tab = (0..3)
            .rev()
            .find(|i| buttons::bounds(&format!("doc-tab-{i}")).is_some_and(|b| f32::from(b.center().x) < bar_right - 4.0))
            .expect("at least one tab visible in 720px strip");
        s.right_click(center(&format!("doc-tab-{visible_tab}")));
        s.settle();
        assert!(popup_open(&mut s));
        assert_items_fit(720.0, 600.0, if dark { "narrow720-dark-ctx" } else { "narrow720-light-ctx" });
        s.key("escape");
        s.settle();
    }
    // `< 720px` (500x600): title-file-name tap opens shared PopupMenu cleanly inside 500x600 in light and dark.
    s.size(500., 600.);
    s.settle();
    for dark in [false, true] {
        s.with_app(move |cx| crate::shell::palette::force(dark, cx));
        s.settle();
        buttons::click(&mut s, "title-file-name");
        s.settle();
        assert!(popup_open(&mut s));
        assert_items_fit(500.0, 600.0, if dark { "narrow500-dark-title" } else { "narrow500-light-title" });
        s.key("escape");
        s.settle();
    }
    s.with_app(|cx| crate::shell::palette::force(false, cx));

    // Normal 1200x800 with touch mode ON: verify shared PopupMenu 36 px row height.
    s.size(1200., 800.);
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    s.settle();

    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    let touch_row = buttons::bounds("menu-item-tab.new.document").expect("touch menu item bounds");
    let touch_h = f32::from(touch_row.size.height);
    assert!(touch_h >= 35.5, "touch mode +▼ PopupMenu row height must be >= 36 px (got {touch_h})");
    assert_items_fit(1200.0, 800.0, "touch-1200-+v");
    s.key("escape");
    s.settle();

    s.right_click(center("doc-tab-0"));
    s.settle();
    assert!(popup_open(&mut s));
    let ctx_row = buttons::bounds("menu-item-tab.close").expect("touch ctx item bounds");
    let ctx_h = f32::from(ctx_row.size.height);
    assert!(ctx_h >= 35.5, "touch mode tab context PopupMenu row height must be >= 36 px (got {ctx_h})");
    assert_items_fit(1200.0, 800.0, "touch-1200-ctx");
    s.key("escape");
    s.settle();
}

/// T07 (R07): all 5 formats (DOCX, XLSX, PPTX, VSDX, PDF) share the exact same PopupMenu behavior.
fn t07_all_five_formats() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let pdf_path = repo_root().join("test/editing/docx-smartart-word-align.pdf");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.new_tab_of_kind(Kind::Diagram, w, cx);
        e.open_path_in_new_tab(pdf_path.clone(), None, w, cx);
    });
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        if s.with(|e, _| e.has_document && !e.loading && e.tab_count() == 5) {
            break;
        }
    }
    assert_eq!(s.with(|e, _| e.tab_count()), 5);

    let expected_kinds = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram, Kind::Pdf];
    for (idx, expected) in expected_kinds.into_iter().enumerate() {
        s.update(move |e, w, cx| e.select_tab(idx, w, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.kind()), expected);

        // +▼ menu opens and closes on outside click.
        buttons::click(&mut s, "doc-tab-new-menu");
        s.settle();
        assert!(popup_open(&mut s), "{expected:?}: +▼ opens");
        s.click((600.0, 420.0));
        s.settle();
        assert!(!popup_open(&mut s), "{expected:?}: +▼ closes on outside click");

        // Tab right-click opens and closes on Escape.
        s.right_click(center(&format!("doc-tab-{idx}")));
        s.settle();
        assert!(popup_open(&mut s), "{expected:?}: tab context menu opens");
        s.key("escape");
        s.settle();
        assert!(!popup_open(&mut s), "{expected:?}: tab context menu closes on Escape");
    }
}

/// T09 (R08): untouched tab bar features (`+` click, tab switch, middle-click close, drag preview,
/// and switching between `+ ▼` and tab context menu with no double popup).
fn t09_untouched_tab_features_and_no_double_popup() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.settle();

    // `+` button single click adds a same-kind (Document) tab.
    buttons::click(&mut s, "doc-tab-new");
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "+ button adds same-kind tab");
    assert_eq!(s.with(|e, _| e.kind()), Kind::Document);

    // Tab click switches active tab.
    s.click(center("doc-tab-0"));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_tab_index()), 0);

    // Opening `+ ▼`, then right-clicking a tab: outside click dismisses cleanly with no double popup.
    buttons::click(&mut s, "doc-tab-new-menu");
    s.settle();
    assert!(popup_open(&mut s));
    s.right_click(center("doc-tab-0"));
    s.settle();
    // Outside press closes the first popup (popup_guard), never leaving two popups stacked.
    assert!(!popup_open(&mut s), "right-clicking outside +▼ dismisses it cleanly");

    // Middle-click closes tab 1.
    middle_click(&mut s, center("doc-tab-1"));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "middle-click closed tab 1");

    // Add 2 tabs and verify drag preview state (`render_tab_drag_preview`) still works cleanly.
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let from = center("doc-tab-0");
    let to = center("doc-tab-2");
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: point(px(from.0), px(from.1)), ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: point(px(from.0), px(from.1)), click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: point(px(to.0), px(to.1)), pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_some()), "drag preview state active");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(px(to.0), px(to.1)), click_count: 1, ..Default::default() })]);
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_none()), "drag completed cleanly");
}

/// T10 (R09): boundary cases: closing the target tab externally while its context menu is open
/// never panics or closes another tab; clicking disabled items on a 1-tab window is a no-op.
fn t10_boundary_external_close_and_single_tab_disabled() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 2);

    // Open tab 1's context menu, then externally close tab 1 while popup is open.
    let tab0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    s.right_click(center("doc-tab-1"));
    s.settle();
    assert!(popup_open(&mut s));
    s.update(|e, w, cx| e.close_tab(1, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 1);
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), tab0_id);

    // Clicking the now-stale `tab.close` item (if popup is still open) must NOT panic or close tab 0.
    if popup_open(&mut s) && buttons::bounds("menu-item-tab.close").is_some() {
        buttons::click(&mut s, "menu-item-tab.close");
        s.settle();
    }
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "tab 0 must never be closed by stale tab 1 menu");
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), tab0_id);

    // 1-tab window: right-click and click every disabled item -> no panic, tab state unchanged.
    for disabled_id in [
        "menu-item-tab.move-left",
        "menu-item-tab.move-right",
        "menu-item-window.move-tab-to-new-window",
        "menu-item-tab.close-others",
    ] {
        s.right_click(center("doc-tab-0"));
        s.settle();
        assert!(popup_open(&mut s));
        buttons::click(&mut s, disabled_id);
        s.settle();
        assert_eq!(s.with(|e, _| e.tab_count()), 1, "{disabled_id}: must not change 1-tab state");
        assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), tab0_id);
        if popup_open(&mut s) {
            s.key("escape");
            s.settle();
        }
    }
}
