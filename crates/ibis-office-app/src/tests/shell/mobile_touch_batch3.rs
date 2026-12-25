// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The 17 items of `tasks/doc/requests/2026-12-02-mobile-touch-batch3.md` (K0148; design: `tasks/doc/test-design/mobile-touch-batch3.md`, the numbers B3-xx are that document's).
use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use ibis_office_base::touch_mode::{self, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut v: Vec<(&'static str, fn())> = vec![
        ("shell::b3_10_a_a_tap_on_each_field_leaves_the_window_taking_text", tap_each_field),
        ("shell::b3_01_02_05_06_bars_and_rows_with_fingers_and_with_a_mouse", bar_heights),
        ("shell::b3_01_02_text_fields_and_dropdown_rows_with_fingers", fields_and_rows),
        ("shell::b3_01_10_11_the_touch_heights_come_from_touch_mode_only", heights_rule),
        ("shell::b3_07_the_formula_bar_is_40_and_its_fields_36", formula_bar_heights),
        ("shell::b3_08_the_formula_bars_arrow_and_the_name_box", formula_bar_arrow),
        ("shell::b3_03_04_a_menu_rises_from_the_bar_and_stays_in_the_safe_area", menu_place),
        ("shell::b3_14_a_dialog_rises_above_the_soft_keyboard", dialog_above_keyboard),
        ("shell::k0354_undo_and_redo_are_taken_before_the_keyboard_app", chords_before_the_keyboard_app),
        ("shell::b3_16_a_number_pads_key_events_type_their_digits_and_signs", ime_key_events),
        ("shell::b3_15_the_caret_of_a_sidebar_panels_field_is_in_view", sidebar_caret),
        ("shell::b3_12_the_quick_access_toolbar_is_called_toolbar_customize", renamed),
        ("shell::b3_11_a_narrow_settings_window_has_scrolling_tabs", settings_tabs),
        ("shell::b4_03_04_a_long_press_does_not_give_a_button_the_focus_ring", long_press_does_not_focus_a_button),
        ("shell::b3_09_a_cut_menu_has_soft_shadows_with_fingers_and_arrows_with_a_mouse", menu_shadows),
        ("shell::b3_01_01_05_the_dialogs_buttons_are_36_with_fingers_and_the_mouses_again_with_a_mouse", dialog_buttons),
        ("shell::b3_01_06_09_every_part_of_every_screen_has_the_height_of_its_kind", every_part),
        ("shell::b3_07_04_the_formula_bar_at_the_bottom_is_as_high_as_the_one_at_the_top", formula_bar_bottom),
        ("shell::b3_08_06_a_widened_formula_bar_follows_the_window_when_it_turns", formula_bar_turns),
    ];
    v.extend([
        ("shell::b3_13_a_tap_outside_the_focused_field_puts_the_keyboard_away_and_goes_on", tap_outside_field as fn()),
        ("shell::b3_14_03_15_the_caret_of_a_field_is_brought_into_the_dialogs_view", caret_in_view as fn()),
        ("shell::b3_16_number_fields_ask_for_the_number_pad", number_pad as fn()),
        ("shell::b3_13_03_a_tap_outside_a_sidebar_panels_field_puts_the_keyboard_away", tap_outside_panel_field as fn()),
        ("shell::b3_13_06_back_puts_the_keyboard_away_and_leaves_the_dialog", back_puts_keyboard_away as fn()),
        ("shell::b3_13_07_a_tap_in_the_body_keeps_the_keyboard", tap_in_body_keeps_keyboard as fn()),
        ("shell::b3_13_r_with_a_mouse_a_click_outside_a_field_is_what_it_was", mouse_click_outside_field as fn()),
        ("shell::b3_10_04_06_r_the_keyboard_is_asked_for_by_a_tap_only_and_not_again_after_it_is_put_away", keyboard_scope as fn()),
        ("shell::b3_02_02_05_02_06_02_what_lies_in_the_bars_lies_inside_them", bar_contents as fn()),
        ("shell::b3_02_03_06_03_the_bars_at_the_bottom_follow_one_another", bottom_bars as fn()),
        ("shell::scenario_start_a_limited_grid_left_on_by_one_scenario", leaves_limited_grid_on as fn()),
        ("shell::scenario_start_b_the_next_scenario_starts_with_it_off", starts_with_limited_grid_off as fn()),
        ("shell::b3_14_06_a_low_window_has_the_dialog_above_the_keyboard", low_window_dialog as fn()),
    ]);
    #[cfg(feature = "momentum-tuning")]
    v.push(("shell::aquos_rubber_band_setting_reaches_the_stretch_of_a_documents_page", rubber_band_setting_reaches_the_page));
    v
}

/// Reproductions of faults found and not yet mended (K0156 moved the AQUOS rubber-band test into `all()`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// Puts the touch setting back at the end of a test.
struct TouchAuto;
impl Drop for TouchAuto {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// Enables `LIMITED_GRID_KEY` so `settings-grid-default-rows` is enabled and focusable (K0228 T28 forbids focusing disabled fields), and restores the previous value on drop.
struct LimitedGridOn(Option<String>);
impl LimitedGridOn {
    fn new() -> Self {
        let prev = crate::shell::settings::get(crate::shell::settings_dialog::LIMITED_GRID_KEY);
        crate::shell::settings::set(crate::shell::settings_dialog::LIMITED_GRID_KEY, "1");
        crate::shell::settings_dialog::note_limited_grid_changed();
        Self(prev)
    }
}
impl Drop for LimitedGridOn {
    fn drop(&mut self) {
        match self.0.as_deref() {
            Some(v) => crate::shell::settings::set(crate::shell::settings_dialog::LIMITED_GRID_KEY, v),
            None => crate::shell::settings::remove(crate::shell::settings_dialog::LIMITED_GRID_KEY),
        }
        crate::shell::settings_dialog::note_limited_grid_changed();
    }
}

fn tap(s: &mut Scenario, at: gpui_kit::Point<gpui_kit::Pixels>) {
    for (phase, wait) in [(TouchPhase::Started, 60), (TouchPhase::Ended, 30)] {
        s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })]);
        s.advance_ms(wait);
    }
    s.settle();
}

/// A phone's window of the file, on a phone's OS (a file that is opened has no keyboard until a place to type in is tapped: K0133 item 5), with fingers.
fn phone(path: &str) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open(path);
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

/// What the soft keyboard's check after a tap asks: whether the window's focused field takes text now (`None`: no field has the focus).
fn accepted(s: &mut Scenario) -> Option<bool> {
    s.text_input_accepted()
}

/// B3-10-01/02/03/05 (the app's side of the soft keyboard: after a finger's tap on a place to type in, the window's text input takes text, so that the platform's check shows the keyboard;
/// a file just opened has no keyboard, and the first tap on a field is enough). Each field of each format is tapped on a fresh window.
fn tap_each_field() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let _os = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut not_taking: Vec<String> = Vec::new();
    for (path, ids) in [("test/editing/xlsx-sales.xlsx", vec!["formula-bar-name-box", "formula-bar"]), ("test/editing/docx-report.docx", vec![]), ("test/editing/pptx-plan.pptx", vec![])] {
        let mut s = phone(path);
        let first = accepted(&mut s);
        if first == Some(true) {
            not_taking.push(format!("{path}: just opened, the window already takes text ({first:?}): the keyboard comes up by itself"));
        }
        for id in ids {
            let Some(b) = probe::bounds(id) else {
                not_taking.push(format!("{path}: {id} is not drawn"));
                continue;
            };
            tap(&mut s, b.center());
            let now = accepted(&mut s);
            if now != Some(true) {
                not_taking.push(format!("{path}: after a tap on {id} the window's input takes text: {now:?}"));
            }
            // away again (a tap on the page's empty place), so that the next field starts from the same place
            s.update(|_, w, cx| w.blur(cx));
            s.settle();
        }
        // The page.
        tap(&mut s, point(px(200.), px(380.)));
        let body = accepted(&mut s);
        eprintln!("B3-10: {path}: after a tap in the middle of the page the window's input takes text: {body:?}");
    }
    assert!(not_taking.is_empty(), "B3-10-A: {not_taking:#?}");
}

const KINDS: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];

fn height_of(id: &str) -> Option<f32> {
    probe::bounds(id).map(|b| f32::from(b.size.height))
}

fn near(what: &str, got: Option<f32>, want: f32) -> Result<(), String> {
    match got {
        Some(h) if (h - want).abs() <= 0.5 => Ok(()),
        other => Err(format!("{what}: {other:?}, wanted {want}")),
    }
}

/// B3-01-04 (the toolbar is 40 with fingers), B3-02-01 (the menu bar 40 since K0153 item 2), B3-05-01 (the sheet tabs' row 36), B3-06-01 (the status bar 36), at 402 and 1000 wide, in the three formats; and
/// the -R of each (a mouse's values are what they were: toolbar 36, menu bar 28, sheet tabs 30, status bar 26).
fn bar_heights() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let mut wrong: Vec<String> = Vec::new();
    for (setting, wide_only) in [(Setting::Touch, false), (Setting::Mouse, true)] {
        for path in KINDS {
            for width in [402., 1000.] {
                if wide_only && width < 700. {
                    continue;
                }
                crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
                let mut s = Scenario::open(path);
                s.size(width, 800.);
                s.update(|e, _, cx| {
                    e.set_touch_seen(setting == Setting::Touch);
                    cx.notify();
                });
                s.settle();
                probe::clear();
                s.update(|_, _, cx| cx.notify());
                s.settle();
                let (toolbar, menu, status, tabs) = if setting == Setting::Touch { (40., 40., 36., 36.) } else { (36., 28., 26., 30.) };
                let label = format!("{path} {width} {setting:?}");
                let mut check = |what: &str, got: Option<f32>, want: f32| {
                    if let Err(e) = near(&format!("{label} {what}"), got, want) {
                        wrong.push(e);
                    }
                };
                check("toolbar", height_of("toolbar"), toolbar);
                check("menu-bar", height_of("menu-bar"), menu);
                // (The probes of the status bar and the sheet tabs lie inside their 1 px border above.)
                check("status-bar", height_of("status-bar").map(|h| h + 1.0), status);
                if path.ends_with("xlsx") {
                    check("sheet-tabs", height_of("sheet-tabs").map(|h| h + 1.0), tabs);
                } else if probe::bounds("sheet-tabs").is_some() {
                    wrong.push(format!("{label}: a sheet-tabs row in a document that has none"));
                }
                drop(s);
            }
        }
    }
    assert!(wrong.is_empty(), "B3-01-04, B3-02-01, B3-05-01, B3-06-01 and their -R: {wrong:#?}");
}

/// B3-01-02 (text fields are 36 high with fingers) and -03 (the rows of an open dropdown list are 36).
fn fields_and_rows() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    // The number fields of the settings window's pages (their boxes end in `-box`; the scroll feel's, which a tuning build has too, are among them).
    let mut heights: Vec<f32> = Vec::new();
    for page in 0..10 {
        s.update(move |e, w, cx| e.open_settings(page, w, cx));
        s.settle();
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        // (The boxes of 拡張子の関連付け's buttons on a Mac are no fields: `every_part` looks at them.)
        heights.extend(probe::all().into_iter().filter(|id| id.ends_with("-box") && !id.starts_with("settings-assoc-default-")).filter_map(|id| height_of(&id)));
        s.key("escape");
    }
    eprintln!("B3-01-02: the text fields of the settings window's pages: {heights:?}");
    assert!(!heights.is_empty(), "setup: the page has text fields");
    assert!(heights.iter().all(|h| (h - 36.0).abs() <= 0.5), "B3-01-02: every text field is 36 high with fingers: {heights:?}");
    // A dropdown's rows.
    drop(s);
    let mut s = Scenario::start_view();
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.recent_files = vec![std::path::PathBuf::from("/nowhere/a-recent-file.xlsx")];
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    probe::click(&mut s, "row-actions-0");
    s.settle();
    let rows: Vec<(String, f32)> = probe::all().into_iter().filter(|i| i.contains("searchable-item")).filter_map(|i| height_of(&i).map(|h| (i, h))).collect();
    assert!(!rows.is_empty(), "setup: the dropdown shows rows ({:?})", probe::all());
    let bad: Vec<&(String, f32)> = rows.iter().filter(|(_, h)| (h - 36.0).abs() > 0.5).collect();
    assert!(bad.is_empty(), "B3-01-03: the rows of an open dropdown are 36 high with fingers: {bad:?}");
}

/// Every `.rs` file under `crates/*/src` that is not a test, as (path from the root, text).
fn app_sources() -> Vec<(String, String)> {
    let root = crate::shell::scenario::repo_root();
    let mut out = Vec::new();
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name();
                if name != "tests" && name != "target" {
                    walk(&path, root, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push((path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), text));
                }
            }
        }
    }
    for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        walk(&krate.path().join("src"), &root, &mut out);
    }
    out
}

/// B3-01-10 (the height a part has with fingers comes from the constants of `touch_mode`: no part writes 36 or 40 beside a touch call) and -11 (the constants are used by the parts; the finger's
/// target `min_target` (40) is not what a part's height is made of).
fn heights_rule() {
    let sources = app_sources();
    // The allowed lines (file, needle, why): the title row's own height is a finger's target (40) and is not changed by K0148.
    let allowed: [(&str, &str, &str); 4] = [
        ("crates/ibis-office-shell/src/chrome.rs", "toolbar_height(36.0)", "the toolbar row's height with a mouse, the value `toolbar_height` raises with fingers"),
        ("crates/ibis-office-shell/src/menu_bar.rs", "control_size(36.0)", "the title row's height, which the menu bar's bottom is counted from"),
        ("crates/ibis-office-shell/src/chrome.rs", "control_size(36.)", "the title row's height"),
        ("crates/ibis-office-base/src/app_data.rs", "touch_mode::now()", "a comment about the cost of the call"),
    ];
    let is_number = |line: &str| {
        let bytes: Vec<char> = line.chars().collect();
        (0..bytes.len()).any(|i| {
            let rest: String = bytes[i..].iter().take(4).collect();
            (rest.starts_with("36") || rest.starts_with("40"))
                && (i == 0 || !bytes[i - 1].is_alphanumeric() && bytes[i - 1] != '_' && bytes[i - 1] != '.')
                && !bytes.get(i + 2).is_some_and(|c| c.is_ascii_digit())
        })
    };
    let mut found = Vec::new();
    for (path, text) in &sources {
        if path.ends_with("touch_mode.rs") || path.contains("scenario") || path.contains("/tests/") {
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("touch_mode") && is_number(code) && !allowed.iter().any(|(f, needle, _)| path == f && line.contains(needle)) {
                found.push(format!("{path}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "B3-01-10: a height of 36 or 40 written beside a touch call (use the constants of touch_mode): {found:#?}");
    for (file, needle) in [
        ("crates/ibis-office-shell/src/chrome.rs", "control_height("),
        ("crates/ibis-office-shell/src/chrome.rs", "toolbar_height("),
        ("crates/ibis-office-shell/src/menu_bar.rs", "bar_height("),
        ("crates/ibis-office-shell/src/status_bar.rs", "bar_height("),
        ("crates/ibis-office-xlsx/src/sheet_ui.rs", "bar_height("),
        ("crates/ibis-office-shell/src/chrome/dropdown_list.rs", "control_height("),
    ] {
        let text = &sources.iter().find(|(p, _)| p == file).unwrap_or_else(|| panic!("{file}")).1;
        assert!(text.contains(needle), "B3-01-11: {file} makes a height with {needle}");
    }
    // The finger's target (40) is not a part's height: `min_target()` stays for widths and hit sizes (the keyboard toolbar's own height is one).
    let users: Vec<&str> = sources.iter().filter(|(p, t)| t.contains("min_target()") && !p.ends_with("touch_mode.rs") && !p.contains("scenario")).map(|(p, _)| p.as_str()).collect();
    eprintln!("B3-01-11: files that use min_target(): {users:?}");
}

/// An xlsx window of `width` x `height` with the setting (fingers or the mouse), the probe cleared and the frame drawn again.
fn workbook(width: f32, height: f32, setting: Setting) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(width, height);
    s.update(move |e, _, cx| {
        e.set_touch_seen(setting == Setting::Touch);
        cx.notify();
    });
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// B3-07-01 (the formula bar is 40 high with fingers), -02 (the name box's field and the formula's field are 36), -03 (the fields are inside the bar) and -04 (the bar at the bottom of a
/// narrow window is as high as the one at the top of a wide one), and the -R (with a mouse: the bar 30, the fields 22).
fn formula_bar_heights() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let mut wrong: Vec<String> = Vec::new();
    for (setting, bar, field) in [(Setting::Touch, 40., 36.), (Setting::Mouse, 30., 22.)] {
        for width in if setting == Setting::Touch { vec![402., 1000.] } else { vec![1000.] } {
            let s = workbook(width, 800., setting);
            let label = format!("{width} {setting:?}");
            // (the bar's probe lies inside its 1 px border below)
            if let Err(e) = near(&format!("{label} formula-bar"), height_of("formula-bar").map(|h| h + 1.0), bar) {
                wrong.push(e);
            }
            if let Err(e) = near(&format!("{label} the formula's field"), height_of("formula-bar-field").map(|h| h + 2.0), field) {
                wrong.push(e);
            }
            if setting == Setting::Touch {
                if let Err(e) = near(&format!("{label} the name box"), height_of("formula-bar-name-box"), field) {
                    wrong.push(e);
                }
            }
            if let (Some(b), Some(f)) = (probe::bounds("formula-bar"), probe::bounds("formula-bar-field")) {
                if f32::from(f.top()) < f32::from(b.top()) - 0.5 || f32::from(f.bottom()) > f32::from(b.bottom()) + 0.5 {
                    wrong.push(format!("{label}: the formula's field {f:?} is not inside the bar {b:?}"));
                }
            }
            drop(s);
        }
    }
    assert!(wrong.is_empty(), "B3-07: {wrong:#?}");
}

/// B3-08-01/02 (the arrow of the formula bar at the bottom of a narrow window: up when it is folded, down when it is widened), -03 (at the top the other way), -04 (a narrow window with the
/// formula widened hides the name box and gives its room to the formula), -05 (a wide window keeps the name box).
fn formula_bar_arrow() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let arrow = || (probe::bounds("formula-bar-expand-up").is_some(), probe::bounds("formula-bar-expand-down").is_some());
    let press = |s: &mut Scenario| {
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let id = if probe::bounds("formula-bar-expand-up").is_some() { "formula-bar-expand-up" } else { "formula-bar-expand-down" };
        let b = probe::bounds(id).expect("the arrow");
        tap(s, b.center());
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
    };
    // Narrow, with fingers: the bars are at the bottom.
    let mut s = workbook(402., 800., Setting::Touch);
    assert_eq!(arrow(), (true, false), "B3-08-01: folded at the bottom: the arrow is up");
    let (name_before, field_before) = (probe::bounds("formula-bar-name-box").map(|b| f32::from(b.size.width)), height_of("formula-bar-field").map(|_| f32::from(probe::bounds("formula-bar-field").unwrap().size.width)));
    assert!(name_before.is_some(), "setup: the name box is there when folded");
    press(&mut s);
    assert_eq!(arrow(), (false, true), "B3-08-02: widened at the bottom: the arrow is down");
    assert!(probe::bounds("formula-bar-name-box").is_none(), "B3-08-04: the name box is hidden in a narrow window with the formula widened");
    let field_after = f32::from(probe::bounds("formula-bar-field").expect("the field").size.width);
    assert!(field_after >= field_before.unwrap() + name_before.unwrap() - 1.0, "B3-08-04: the formula's field has the name box's room ({field_after} from {field_before:?} and {name_before:?})");
    press(&mut s);
    assert_eq!(arrow(), (true, false), "B3-08-02: folded again: the arrow is up");
    assert!(probe::bounds("formula-bar-name-box").is_some(), "B3-08-04: the name box is back when folded");
    drop(s);
    // Wide, a mouse: the bar is at the top; the old arrows.
    let mut s = workbook(1000., 800., Setting::Mouse);
    assert_eq!(arrow(), (false, true), "B3-08-03: folded at the top: the arrow is down");
    press(&mut s);
    assert_eq!(arrow(), (true, false), "B3-08-03: widened at the top: the arrow is up");
    assert!(probe::bounds("formula-bar-name-box").is_some(), "B3-08-05: a wide window keeps the name box");
    drop(s);
}

/// The xlsx window with `menu` open (its index in the bar by `id`), at `width` x `height`, with the setting.
fn open_menu(width: f32, height: f32, setting: Setting, id: crate::shell::chrome::MenuId) -> Scenario {
    let _ = std::marker::PhantomData::<()>;
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(width, height);
    s.update(move |e, _, cx| {
        e.set_touch_seen(setting == Setting::Touch);
        cx.notify();
    });
    s.settle();
    let index = s.with(move |e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == id).expect("the menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// B3-03-01 (a menu that rises from the bar at the bottom ends where the bar begins), -04-01 (a menu is inside the safe area, above and below) and -04-R (with no safe area the place is the same).
fn menu_place() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    use crate::shell::chrome::MenuId;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    // B3-03-01 at 402 x 500 with fingers: the Insert menu is cut and rises from the bar.
    let s = open_menu(402., 500., Setting::Touch, MenuId::Insert);
    let (popup, bar) = (probe::bounds("submenu-popup").expect("the open menu is cut: its popup is probed"), probe::bounds("menu-bar").expect("the menu bar"));
    assert!((f32::from(popup.bottom()) - f32::from(bar.top())).abs() <= 0.5, "B3-03-01: the menu's bottom {} is the bar's top {}", f32::from(popup.bottom()), f32::from(bar.top()));
    let plain = (f32::from(popup.top()), f32::from(popup.bottom()));
    drop(s);
    // B3-04-01: the same menu with a safe area of 48 above and 34 below.
    {
        let _area = crate::shell::safe_area::ForcedSafeArea::new([0., 48., 0., 34.]);
        let s = open_menu(402., 500., Setting::Touch, MenuId::Insert);
        let (popup, bar) = (probe::bounds("submenu-popup").expect("its popup"), probe::bounds("menu-bar").expect("the bar"));
        assert!(f32::from(popup.top()) >= 48. - 0.5, "B3-04-01: the menu's top {} is not inside the safe area's top (48)", f32::from(popup.top()));
        assert!(f32::from(popup.bottom()) <= 500. - 34. + 0.5, "B3-04-01: the menu's bottom {} is not inside the safe area's bottom (466)", f32::from(popup.bottom()));
        assert!((f32::from(popup.bottom()) - f32::from(bar.top())).abs() <= 0.5, "B3-03-01 with a safe area: the menu's bottom {} is the bar's top {}", f32::from(popup.bottom()), f32::from(bar.top()));
        drop(s);
    }
    // B3-04-R: no safe area, the same place as at first.
    let s = open_menu(402., 500., Setting::Touch, MenuId::Insert);
    let popup = probe::bounds("submenu-popup").expect("its popup");
    assert!((f32::from(popup.top()) - plain.0).abs() <= 0.5 && (f32::from(popup.bottom()) - plain.1).abs() <= 0.5, "B3-04-R: with no safe area the menu is where it was");
    drop(s);
}

/// B3-09-01 (no ▲ ▼ rows with fingers), -02 (at the top: a shadow at the bottom only, 4 high, the popup's width, at its bottom edge), -03 (halfway: both), -04 (at the end: the top one only),
/// -05 (a menu that is not cut has none), -07 and -R (with a mouse the rows are there and no shadows).
fn menu_shadows() {
    use crate::shell::chrome::MenuId;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let shadows = |s: &mut Scenario| {
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        (probe::bounds("menu-shadow-top"), probe::bounds("menu-shadow-bottom"))
    };
    let s = open_menu(402., 500., Setting::Touch, MenuId::Insert);
    let mut s = s;
    assert!(probe::bounds("menu-scroll-up").is_none() && probe::bounds("menu-scroll-down").is_none(), "B3-09-01: no ▲ ▼ rows with fingers");
    let (top, bottom) = shadows(&mut s);
    assert!(top.is_none(), "B3-09-02: no shadow at the top of a menu that is at its top");
    let (bottom, popup) = (bottom.expect("B3-09-02: a shadow at the bottom: the menu goes on below"), probe::bounds("submenu-popup").expect("the popup"));
    assert!((f32::from(bottom.size.width) - f32::from(popup.size.width)).abs() <= 0.5 && (f32::from(bottom.left()) - f32::from(popup.left())).abs() <= 0.5, "B3-09-02: the shadow is the popup's width");
    assert!((f32::from(bottom.size.height) - 4.0).abs() <= 1.0, "B3-09-02: 4 high ({})", f32::from(bottom.size.height));
    assert!((f32::from(bottom.bottom()) - f32::from(popup.bottom())).abs() <= 0.5, "B3-09-02: at the popup's bottom edge");
    // Halfway.
    s.with(|e, _| e.open_menu.as_ref().expect("open").scroll_by_for_scenarios(40.));
    let (top, bottom) = shadows(&mut s);
    assert!(top.is_some() && bottom.is_some(), "B3-09-03: halfway both shadows ({} {})", top.is_some(), bottom.is_some());
    // At the end.
    s.with(|e, _| e.open_menu.as_ref().expect("open").scroll_by_for_scenarios(100000.));
    let (top, bottom) = shadows(&mut s);
    assert!(top.is_some() && bottom.is_none(), "B3-09-04: at the end only the top one ({} {})", top.is_some(), bottom.is_some());
    drop(s);
    // A short menu: none.
    let mut s = open_menu(402., 800., Setting::Touch, MenuId::Help);
    let (top, bottom) = shadows(&mut s);
    assert!(top.is_none() && bottom.is_none(), "B3-09-05: a menu that is not cut has no shadow");
    drop(s);
    // The mouse: the rows, no shadows.
    let mut s = open_menu(1000., 400., Setting::Mouse, MenuId::Insert);
    let (top, bottom) = shadows(&mut s);
    assert!(probe::bounds("menu-scroll-down").is_some(), "B3-09-07: with a mouse the ▼ row is there");
    assert!(top.is_none() && bottom.is_none(), "B3-09-07: and no shadow");
    drop(s);
}

/// A window with the settings window open and a soft keyboard up (`height` high), with fingers.
fn settings_with_keyboard(height: f32) -> Scenario {
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1200., 1000.);
    s.update(move |e, w, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = SoftKeyboard { height, kind: KeyboardKind::Docked, duration: 0.25 };
        e.open_settings(crate::shell::settings_dialog::CATEGORY_SPREADSHEET, w, cx);
        cx.notify();
    });
    s.settle();
    s
}

/// A number field of the settings window's spreadsheet page takes the focus; the keyboard is up.
fn focus_number_field(s: &mut Scenario, id: &str) {
    let input = crate::shell::chrome::number_field::input_of(id).expect("the field was drawn");
    s.update(|_, w, cx| input.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
}

/// The number field the tests focus: the whole-number field at the lower end of the spreadsheet page (the page is longer than the 520 high dialog).
const FIELD: &str = "settings-grid-default-rows";

/// B3-13-01 (a tap outside the focused field takes the focus off it: nothing takes text, which is what the keyboard's check asks, so the keyboard goes), -02 (the tap goes on: a check box
/// under it is pressed), -04 (a tap in the field keeps the focus), -05 (with no keyboard up the focus stays as it was).
fn tap_outside_field() {
    let _restore = TouchAuto;
    let _limited = LimitedGridOn::new();
    let _probe = probe::Probe::new();
    let mut s = settings_with_keyboard(300.);
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    focus_number_field(&mut s, FIELD);
    assert_eq!(accepted(&mut s), Some(true), "setup: the field has the focus and takes text");
    // B3-13-04: a tap in the field.
    let field = probe::bounds(&format!("{FIELD}-box"));
    if let Some(b) = field {
        tap(&mut s, b.center());
        assert_eq!(accepted(&mut s), Some(true), "B3-13-04: a tap in the field keeps the focus");
    }
    // B3-13-01/02: a tap on the check box of the page ("limited grid", above the field, in view with it): the focus goes and the check box is pressed (its setting turns off).
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    focus_number_field(&mut s, FIELD);
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let target = probe::bounds("settings-limited-grid").expect("the check box is in the page's view");
    let dialog = s.with(|e, _| e.dialog.lifted.or(e.dialog.bounds)).expect("the dialog");
    assert!(f32::from(target.top()) >= f32::from(dialog.top()) && f32::from(target.bottom()) <= f32::from(dialog.bottom()), "setup: the check box {target:?} is inside the dialog {dialog:?}");
    assert_eq!(accepted(&mut s), Some(true), "setup: the field has the focus again");
    tap(&mut s, target.center());
    assert!(accepted(&mut s) != Some(true), "B3-13-01: the field has lost the focus: nothing takes text now ({:?})", accepted(&mut s));
    assert_eq!(crate::shell::settings::get(crate::shell::settings_dialog::LIMITED_GRID_KEY).as_deref(), Some("0"), "B3-13-02: the tap went on to the check box: it turned off");
    // B3-13-05 is the plain test below (no keyboard up: a tap on a button presses it and nothing asks for a keyboard to be put away).
    drop(s);
}

fn dialog_bounds(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| e.dialog.lifted.or(e.dialog.bounds).map(|b| (f32::from(b.top()), f32::from(b.bottom()))).expect("the dialog is open"))
}

/// B3-14-01 (the dialog's bottom is the keyboard's top), -02 (its top is not above the safe area's bottom: it is cut shorter), -04 (the keyboard goes: the dialog is where it was, three times),
/// -05 (a keyboard of another height: the bottom follows) and -R (no keyboard: the dialog is where it was).
fn dialog_above_keyboard() {
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    let _restore = TouchAuto;
    let mut s = settings_with_keyboard(0.);
    let plain = dialog_bounds(&mut s);
    let set_keyboard = |s: &mut Scenario, height: f32| {
        s.update(move |e, _, cx| {
            e.soft_keyboard = if height > 0. { SoftKeyboard { height, kind: KeyboardKind::Docked, duration: 0.25 } } else { SoftKeyboard::HIDDEN };
            cx.notify();
        });
        s.settle();
    };
    for round in 0..3 {
        set_keyboard(&mut s, 300.);
        let (_, bottom) = dialog_bounds(&mut s);
        assert!((bottom - (1000. - 300.)).abs() <= 0.5, "B3-14-01 round {round}: the dialog's bottom {bottom} is the keyboard's top 700");
        set_keyboard(&mut s, 400.);
        let (_, bottom) = dialog_bounds(&mut s);
        assert!((bottom - (1000. - 400.)).abs() <= 0.5, "B3-14-05 round {round}: the bottom follows a keyboard of another height ({bottom})");
        set_keyboard(&mut s, 0.);
        assert_eq!(dialog_bounds(&mut s), plain, "B3-14-04/R round {round}: the dialog is where it was");
    }
    drop(s);
    // B3-14-02: a window so low that the dialog's top would be above the safe area's bottom.
    let _area = crate::shell::safe_area::ForcedSafeArea::new([0., 48., 0., 0.]);
    let mut s = settings_with_keyboard(0.);
    s.size(1200., 560.);
    s.settle();
    set_keyboard(&mut s, 400.);
    let (top, bottom) = dialog_bounds(&mut s);
    assert!(top >= 48. - 0.5 && bottom <= 560. - 400. + 0.5, "B3-14-02: the dialog ({top}..{bottom}) is inside the safe area's bottom 48 and the keyboard's top 160");
}

/// B3-14-03 and B3-15-01/04/05 (the caret of a field that has the focus is brought into the part of the dialog that shows its content, by the least scroll, and nothing moves when it is in view),
/// with a keyboard up and without.
fn caret_in_view() {
    let _restore = TouchAuto;
    let _limited = LimitedGridOn::new();
    for keyboard in [0., 300.] {
        let mut s = settings_with_keyboard(keyboard);
        // The field is at the lower end of the page: below the 520 high dialog's fold.
        focus_number_field(&mut s, FIELD);
        for _ in 0..3 {
            s.advance_ms(50);
            s.settle();
        }
        let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("the focused field's caret is painted");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("the field is in a scrolling part");
        let (view, offset) = (scroll.bounds(), scroll.offset());
        assert!(f32::from(caret.top()) >= f32::from(view.top()) - 0.5 && f32::from(caret.bottom()) <= f32::from(view.bottom()) + 0.5, "B3-14-03/15-01 keyboard {keyboard}: the caret {caret:?} is in the view {view:?}");
        // B3-15-04: in view: nothing moves.
        for _ in 0..3 {
            s.advance_ms(50);
            s.settle();
        }
        assert_eq!(scroll.offset(), offset, "B3-15-04 keyboard {keyboard}: the caret is in view and the scroll does not move");
        drop(s);
    }
}

/// B3-16-01/02 (the kind of a field of numbers from its spec: whole or with a decimal point, signed or not), -03 (the Android `inputType` of each kind) and -04 (the number field that has the focus
/// makes the kind a number's; the ordinary field, or none, the text's).
fn number_pad() {
    use crate::shell::chrome::SpinnerSpec;
    use crate::shell::keyboard_kind::{InputKind, android_input_type, for_spec};
    let spec = |min: f32, decimals: u8| SpinnerSpec::new(1., 5).range(min, 1000.).decimals(decimals);
    assert_eq!(for_spec(&spec(1., 0)), InputKind::Integer, "whole numbers, not below 1: the whole number pad");
    assert_eq!(for_spec(&spec(-50., 0)), InputKind::SignedInteger, "whole numbers that may be negative");
    assert_eq!(for_spec(&spec(0., 2)), InputKind::Decimal, "with decimals: a decimal point");
    assert_eq!(for_spec(&spec(-1., 1)), InputKind::SignedDecimal, "with decimals that may be negative: both");
    assert_eq!(android_input_type(InputKind::Text), 0x0002_0001, "text: TYPE_CLASS_TEXT with TYPE_TEXT_FLAG_MULTI_LINE");
    assert_eq!(android_input_type(InputKind::Integer), 0x2, "TYPE_CLASS_NUMBER");
    assert_eq!(android_input_type(InputKind::Decimal), 0x2002, "with TYPE_NUMBER_FLAG_DECIMAL");
    assert_eq!(android_input_type(InputKind::SignedInteger), 0x1002, "with TYPE_NUMBER_FLAG_SIGNED");
    assert_eq!(android_input_type(InputKind::SignedDecimal), 0x3002, "with both");
    use crate::shell::keyboard_kind::ios_keyboard_type;
    assert_eq!((ios_keyboard_type(InputKind::Text), ios_keyboard_type(InputKind::Integer), ios_keyboard_type(InputKind::Decimal), ios_keyboard_type(InputKind::SignedInteger), ios_keyboard_type(InputKind::SignedDecimal)), (0, 4, 8, 2, 2), "iOS: default, number pad, decimal pad, numbers and punctuation for those with a sign");
    // The focus.
    let _restore = TouchAuto;
    let mut s = settings_with_keyboard(300.);
    focus_number_field(&mut s, "settings-csv-font-size");
    let kind = s.update(|_, w, cx| crate::shell::text_field_registry::focused_kind(w, cx));
    assert_eq!(kind, InputKind::Decimal, "B3-16-04: a number field has the focus: the number pad (this one takes decimals, not below 0)");
    s.update(|_, w, cx| w.blur(cx));
    s.settle();
    let kind = s.update(|_, w, cx| crate::shell::text_field_registry::focused_kind(w, cx));
    assert_eq!(kind, InputKind::Text, "B3-16-04: no number field has the focus: the ordinary keyboard");
}

/// B3-15 for a sidebar panel: the Find and Replace panel of a document in a low narrow window with a keyboard up, so that the panel scrolls. The field lowest in the panel takes the focus: the
/// panel's scroll must have moved (the offset before and after differ) and the caret is in the view of the part that scrolls it.
fn sidebar_caret() {
    let _restore = TouchAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open("test/editing/docx-report.docx");
    // (Since K0375 the bars give their height to so low a window: 488 leaves the panel the 104 points it had in one of 640 with the bars, and it scrolls.)
    s.size(1000., 488.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard { height: 340., kind: crate::shell::keyboard_toolbar::KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    s.menu("edit.find-replace");
    for _ in 0..4 {
        s.advance_ms(60);
        s.settle();
    }
    s.update(|_, w, cx| w.blur(cx));
    s.settle();
    // (The panel's own first field was focused as it opened and may have moved it: start from the top.)
    s.update(|e, _, cx| { e.sidebar_scroll.set_offset(gpui_kit::point(px(0.), px(0.))); cx.notify(); });
    s.settle();
    let before = s.with(|e, _| e.sidebar_scroll.offset());
    // The field lowest in the panel.
    let fields = s.update(|_, _, cx| crate::shell::text_field_registry::registered_fields(cx));
    assert!(!fields.is_empty(), "setup: the panel has text fields");
    let lowest = s.update(|_, _, cx| fields.iter().max_by(|a, b| f32::from(a.read(cx).input_bounds().top()).total_cmp(&f32::from(b.read(cx).input_bounds().top()))).cloned()).expect("a field");
    s.update(|_, w, cx| lowest.update(cx, |i, cx| i.focus(w, cx)));
    for _ in 0..4 {
        s.advance_ms(60);
        s.settle();
    }
    let after = s.with(|e, _| e.sidebar_scroll.offset());
    let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("the field's caret is painted");
    let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("the field is in a scrolling part");
    let view = scroll.bounds();
    assert!(f32::from(caret.top()) >= f32::from(view.top()) - 0.5 && f32::from(caret.bottom()) <= f32::from(view.bottom()) + 0.5, "B3-15 sidebar: the caret {caret:?} is in the view {view:?}");
    assert!(after.y < before.y - px(0.5), "B3-15 sidebar: the panel's scroll moved to bring the caret in ({:?} -> {:?})", before.y, after.y);
}

/// B3-12-01/02 (the page's name is "ツールバーカスタマイズ" in ja and "Customize Toolbar" in en, and in all 19 languages a new short one, not the old name, shorter than it, at most 1.5 times the English name's letters) and -03
/// (the old names are in no table of the UI's words).
fn renamed() {
    let root = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    // (language, the old name of the page)
    let old: [(&str, &str); 19] = [
        ("ar", "شريط الوصول السريع"),
        ("de", "Symbolleiste für den Schnellzugriff"),
        ("en", "Quick Access Toolbar"),
        ("es", "Barra de herramientas de acceso rápido"),
        ("fr", "Barre d'outils Accès rapide"),
        ("he", "סרגל גישה מהירה"),
        ("hi", "त्वरित पहुँच टूलबार"),
        ("id", "Bilah Alat Akses Cepat"),
        ("it", "Barra di accesso rapido"),
        ("ja", "クイック アクセス ツール バー"),
        ("ko", "빠른 실행 도구 모음"),
        ("nl", "Snelle toegang werkbalk"),
        ("pt", "Barra de Ferramentas de Acesso Rápido"),
        ("ru", "Панель быстрого доступа"),
        ("th", "แถบเครื่องมือด่วน"),
        ("tr", "Hızlı Erişim Araç Çubuğu"),
        ("vi", "Thanh công cụ truy nhập nhanh"),
        ("zh-Hans", "快速访问工具栏"),
        ("zh-Hant", "快速存取工具列"),
    ];
    let value = |lang: &str, key: &str| -> String {
        let text = std::fs::read_to_string(root.join(lang).join("shell.tsv")).unwrap_or_else(|e| panic!("{lang}: {e}"));
        text.lines().find_map(|l| l.strip_prefix(&format!("{key}\t")).map(str::to_string)).unwrap_or_else(|| panic!("{lang}: {key}"))
    };
    assert_eq!(value("ja", "settings.qat"), "ツールバーカスタマイズ", "B3-12-01");
    assert_eq!(value("en", "settings.qat"), "Customize Toolbar", "B3-12-02: English");
    for (lang, was) in old {
        for key in ["settings.qat", "settings.qat.customize"] {
            let now = value(lang, key);
            assert!(!now.trim().is_empty() && now != was, "B3-12-02 {lang} {key}: a new name ({now:?})");
            assert!(now.chars().count() < was.chars().count(), "B3-12-02 {lang} {key}: {now:?} is shorter than {was:?}");
            // (Short by the width of the writing, not by words counted at spaces: Vietnamese spaces every syllable, Thai has none. The English name's letters are the measure: at most 1.5 times. The 1.5 has no source of its own: the user's request is a short name of about two words (2026-12-02), and the English name's length is the guide for it.)
            let english = value("en", key).chars().count();
            assert!(now.chars().count() * 2 <= english * 3, "B3-12-02 {lang} {key}: at most 1.5 times the English name's letters ({now:?} against {english})");
        }
    }
    // #437: Polish and any language added after B3-12 also keep concise `settings.qat` / `settings.qat.customize` labels (<= 1.5x English).
    for lang in crate::shell::i18n::Language::ALL.iter().map(|l| l.code()) {
        for key in ["settings.qat", "settings.qat.customize"] {
            let now = value(lang, key);
            assert!(!now.trim().is_empty(), "B3-12-02 {lang} {key}: non-empty");
            let english = value("en", key).chars().count();
            assert!(now.chars().count() * 2 <= english * 3, "B3-12-02 {lang} {key}: at most 1.5 times the English name's letters ({now:?} against {english})");
        }
    }
    // B3-12-03: no table of the words of the UI has an old name left (the 19 languages' tables of every file).
    let mut left = Vec::new();
    for (lang, was) in old {
        let spaced_free = was.replace(' ', "");
        for entry in std::fs::read_dir(root.join(lang)).expect("the language's folder").flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "tsv") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for (n, line) in text.lines().enumerate() {
                    let flat = line.replace(' ', "");
                    if line.contains(was) || (lang == "ja" && flat.contains(&spaced_free)) {
                        left.push(format!("{}:{}", path.file_name().unwrap().to_string_lossy(), n + 1));
                    }
                }
            }
        }
    }
    assert!(left.is_empty(), "B3-12-03: an old name of the quick access toolbar is left in the UI's tables: {left:?}");
}

fn settings_open_at(width: f32, height: f32) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(width, height);
    s.update(|e, w, cx| {
        e.set_touch_seen(true);
        e.open_settings(0, w, cx);
        cx.notify();
    });
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// B3-11-01 (a narrow settings window has the tabs `settings-tabs` and no tabs when it is wide), -02 (a tab for each page, a tap on it shows the page), -03 (the strip is wider than the
/// window at 402: it scrolls sideways), -04 (a tab is at most a third of the dialog's width, at 320, 402 and 719), -06 (the tab that is selected is in view).
fn settings_tabs() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let pages: Vec<usize> = (0..10).filter(|i| crate::shell::settings_dialog::category_listed(*i)).collect();
    for width in [320., 402., 719.] {
        let mut s = settings_open_at(width, 700.);
        let tabs = probe::bounds("settings-tabs").unwrap_or_else(|| panic!("B3-11-01 {width}: the tabs are there"));
        let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
        let mut widest = 0f32;
        for i in 0..pages.len() {
            let tab = probe::bounds(&format!("settings-tab-{i}")).unwrap_or_else(|| panic!("B3-11-02 {width}: a tab for page #{i}"));
            widest = widest.max(f32::from(tab.size.width));
        }
        assert!(widest <= f32::from(dialog.size.width) / 3.0 + 0.5, "B3-11-04 {width}: a tab is at most a third of the dialog's width ({widest} of {})", f32::from(dialog.size.width));
        if width == 402. {
            let last = probe::bounds(&format!("settings-tab-{}", pages.len() - 1)).expect("the last tab");
            assert!(f32::from(last.right()) > f32::from(tabs.right()) + 0.5, "B3-11-03: the strip is wider than the window and scrolls ({last:?} against {tabs:?})");
            // B3-11-02/06: a tap on a tab that is in view shows its page; then selecting the last page brings its tab into view.
            let second = probe::bounds("settings-tab-1").expect("the second tab");
            tap(&mut s, second.center());
            let shown = s.with(|e, _| e.settings_category());
            assert_eq!(shown, Some(pages[1]), "B3-11-02: a tap on the second tab shows its page");
            s.update(|e, _, cx| e.settings_choose_category(pages[pages.len() - 1], cx));
            for _ in 0..3 {
                s.advance_ms(60);
                s.settle();
            }
            probe::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let last = probe::bounds(&format!("settings-tab-{}", pages.len() - 1)).expect("the last tab");
            let tabs = probe::bounds("settings-tabs").expect("the tabs");
            assert!(f32::from(last.right()) <= f32::from(tabs.right()) + 0.5 && f32::from(last.left()) >= f32::from(tabs.left()) - 0.5, "B3-11-06: the selected tab is in view ({last:?} in {tabs:?})");
        }
        drop(s);
    }
    // Wide: the list beside the page, no tabs.
    let s = settings_open_at(1000., 700.);
    assert!(probe::bounds("settings-tabs").is_none(), "B3-11-01: a wide window has no tabs");
    drop(s);
}

/// The window of the file at `width` x 800 with the zoom dialog open (a dialog with the common OK and Cancel), with the setting.
fn zoom_dialog_open(path: &str, width: f32, setting: Setting) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let mut s = Scenario::open(path);
    s.size(width, 800.);
    s.update(move |e, w, cx| {
        e.set_touch_seen(setting == Setting::Touch);
        e.open_zoom_dialog(w, cx);
        cx.notify();
    });
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// The colour (RGB) of the window at `(x, y)` in points.
fn pixel_at(s: &mut Scenario, x: f32, y: f32) -> [i32; 3] {
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let scale = width as f32 / viewport;
    let i = (((y * scale) as usize) * width as usize + (x * scale) as usize) * 4;
    [rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32]
}

/// The cancel button's whole height by its pixels: the probe's 34 is inside a 1 px border, so the border is the row just above its top and the one at its bottom, and the rows beyond are the dialog's own
/// colour: 36 whole (B3-01-01).
fn cancel_outer_height_is_36(s: &mut Scenario) -> Result<(), String> {
    let b = probe::bounds("dialog-cancel").ok_or("no cancel button")?;
    let (x, top, bottom) = (f32::from(b.center().x), f32::from(b.top()), f32::from(b.bottom()));
    let far = |a: [i32; 3], c: [i32; 3]| a.iter().zip(&c).any(|(p, q)| (p - q).abs() > 6);
    let (above, below) = (pixel_at(s, x, top - 8.0), pixel_at(s, x, bottom + 8.0));
    let (border_top, border_bottom) = (pixel_at(s, x, top - 0.5), pixel_at(s, x, bottom + 0.5));
    let (outside_top, outside_bottom) = (pixel_at(s, x, top - 1.5), pixel_at(s, x, bottom + 1.5));
    if far(border_top, above) && far(border_bottom, below) && !far(outside_top, above) && !far(outside_bottom, below) {
        Ok(())
    } else {
        Err(format!("the border is not 1 px outside the probe {b:?}: above {above:?}, border {border_top:?}, beyond {outside_top:?}; below {below:?}, border {border_bottom:?}, beyond {outside_bottom:?}"))
    }
}

/// B3-01-01 (the buttons of a dialog, the primary OK and the plain cancel, are 36 high with fingers, in the three formats, narrow and wide) and -05 (the heights come from the touch setting: the same
/// window turned to the mouse has what a window that began with the mouse has).
fn dialog_buttons() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let ids = ["zoom-dialog-ok", "dialog-cancel"];
    let mut wrong: Vec<String> = Vec::new();
    for path in KINDS {
        for width in [402., 1000.] {
            let mut s = zoom_dialog_open(path, width, Setting::Touch);
            for id in ids {
                // (The cancel button has a 1 px border and its probe lies inside it: 34 is 36 whole.)
                if let Err(e) = near(&format!("{path} {width} {id}"), height_of(id), if id == "dialog-cancel" { 34.0 } else { 36.0 }) {
                    wrong.push(e);
                }
            }
            if let Err(e) = cancel_outer_height_is_36(&mut s) {
                wrong.push(format!("{path} {width}: the cancel button is not 36 whole: {e}"));
            }
            // Turned to the mouse in the same window.
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
            s.update(|e, _, cx| {
                e.set_touch_seen(false);
                cx.notify();
            });
            s.settle();
            probe::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let turned: Vec<Option<f32>> = ids.iter().map(|id| height_of(id)).collect();
            drop(s);
            let fresh = zoom_dialog_open(path, width, Setting::Mouse);
            let began: Vec<Option<f32>> = ids.iter().map(|id| height_of(id)).collect();
            drop(fresh);
            if turned != began || turned.iter().any(|h| h.is_none()) {
                wrong.push(format!("{path} {width}: turned to the mouse the buttons are {turned:?}, with a window that began with the mouse {began:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "B3-01-01, B3-01-05: {wrong:#?}");
}

/// The height a part of this id has with fingers, as drawn by `probe` (a probe that lies inside a 1 px border of its bar is told here: the number is what is measured). `None`: the table does not
/// know the part (B3-01-06: whoever adds a part says here which height it has).
fn touch_height(id: &str) -> Option<f32> {
    const FIXED: [(&str, f32); 8] = [("toolbar", 40.0), ("menu-bar", 40.0), ("status-bar", 35.0), ("sheet-tabs", 35.0), ("formula-bar", 39.0), ("formula-bar-field", 34.0), ("formula-bar-name-box", 36.0), ("dialog-cancel", 34.0)];
    if let Some((_, h)) = FIXED.iter().find(|(name, _)| *name == id) {
        return Some(*h);
    }
    if id.ends_with("-ok") || id.ends_with("-cancel") || id.starts_with("searchable-item") || (id.starts_with("settings-momentum-") && id.ends_with("-box")) {
        return Some(36.0);
    }
    None
}

/// What the design says a kind of part is with fingers (B3-01-06: the numbers are the request's and the design's, not what the app was seen to draw; a kind that is not here fails the test, and whoever
/// adds a part says here what it is meant to be). `Is(h)`: its height as the probe measures it. `Free(why)`: the design gives no height (text, pictures, panes, rows whose height is their text's).
enum Design {
    Is(f32),
    /// At least this high (rows that grow with their text).
    AtLeast(f32),
    Free(&'static str),
}

const DESIGN: &[(Design, &[&str])] = &[
    // The buttons and fields: 36 (B3-01-01, -02; the toolbar's icon buttons, the menu bar's, the status bar's ＜ ＞, the settings' number fields, the dropdowns' arrows).
    (Design::Is(36.0), &["align", "align-center", "align-left", "align-right", "background", "bold", "border-color", "border-color-23-menu", "borders", "borders-24-menu", "bullets", "bullets-33-menu", "checklist", "clear-format", "comma", "currency", "currency-3-menu", "decimal-less", "decimal-more", "equation", "fill", "fill-22-menu", "font-size-caret", "font-size-minus", "font-size-plus", "format-paint", "formatting-marks", "formula-bar-expand-up", "functions", "functions-42-menu", "halign", "highlight", "highlight-15-menu", "highlight-19-menu", "image", "indent-less", "indent-more", "insert-image", "insert-image-6-menu", "insert-line", "insert-line-8-menu", "insert-shape", "insert-shape-7-menu", "interaction-mode", "italic", "layout", "line-spacing", "link", "menu-search", "merge", "merge-25-menu", "name-box-dropdown", "new-slide", "new-slide-1-menu", "number-format", "numbered", "numbered-34-menu", "percent", "set-reading-order-left-to-right", "set-reading-order-right-to-left", "settings-ai-add", "settings-ai-add-empty", "settings-csv-font-size-box", "settings-export-resolution-box", "settings-grid-default-columns-box", "settings-grid-default-rows-box", "settings-interval-box", "settings-sheet-list-search-min-box", "spelling", "status-page-next", "status-page-prev", "strikethrough", "text-color", "text-color-14-menu", "text-color-18-menu", "theme", "tool-select", "tool-text", "transition", "transition-options", "transition-sound", "underline", "underline-13-menu", "underline-16-menu", "valign", "valign-bottom", "valign-center", "valign-top", "vertical-align", "wrap", "zoom-fit"]),
    // The buttons and fields that have a 1 px border: 36 whole, and the probe lies inside the border (the pixels of the cancel button of a dialog show the border 1 px outside the probe: `dialog_buttons`).
    (Design::Is(34.0), &["cmyk-profile-file", "cmyk-profile-reset", "cmyk-profile-source", "dialog-default-close", "font", "font-size-edit", "settings-ai-log-delete", "settings-ai-log-folder", "settings-ai-log-open", "settings-csv-font", "settings-formula-bar-font", "settings-language", "settings-momentum-reset", "settings-qat-customize", "settings-region", "settings-toolbar-customize-docx", "settings-toolbar-customize-pptx", "settings-toolbar-customize-xlsx", "settings-touch-mode", "settings-xml-views-open", "style"]),
    // The sheet tabs' row is 36 (B3-05-01) and its probe lies inside the border above.
    (Design::Is(35.0), &["sheet-add"]),
    // The title row's buttons are squares of the row's height, a finger's 40 (K0133, B2-09; not changed by K0148).
    // The menu bar's buttons fill its row: 40 with fingers (K0153 item 2, B4-02-02).
    (Design::Is(40.0), &["editor-app-logo", "menu-button-menu.animations", "menu-button-menu.data", "menu-button-menu.design", "menu-button-menu.edit", "menu-button-menu.file", "menu-button-menu.formulas", "menu-button-menu.help", "menu-button-menu.insert", "menu-button-menu.layout", "menu-button-menu.mailings", "menu-button-menu.page-layout", "menu-button-menu.references", "menu-button-menu.review", "menu-button-menu.slide-show", "menu-button-menu.transitions", "menu-button-menu.view", "menu-button-menu.window", "menu-button-overflow"]),
    (Design::Is(40.0), &["ai-assistant", "back-to-start", "notes-pane", "outline", "redo", "show-comments", "sidebar", "thumbnails-pane", "title-draw", "undo"]),
    (Design::Free("a group that is empty when the width does not show it"), &["status-zoom-controls"]),
    (Design::Free("a thin line"), &["notes-divider", "tab-indicator-settings-tab", "pane-divider"]),
    (Design::Free("text"), &["start-version", "status-page"]),
    (Design::Free("the status bar's zoom button's background: it has its own size"), &["zoom-fit-background"]),
    (Design::Free("a picture"), &["editor-app-logo-image", "start-app-logo"]),
    (Design::Free("the file's name and its menu: the name takes the room the buttons leave (B2-09)"), &["title-file-menu", "title-file-name"]),
    // The settings window's tabs are pressed with a finger: a control's 36 (item 11 gives their width, the coordinator's decision of 2026-12-02 their height).
    (Design::Is(36.0), &["NamedInteger(\"settings-tab\", 0)", "NamedInteger(\"settings-tab\", 1)", "NamedInteger(\"settings-tab\", 2)", "NamedInteger(\"settings-tab\", 3)", "NamedInteger(\"settings-tab\", 4)", "NamedInteger(\"settings-tab\", 5)", "NamedInteger(\"settings-tab\", 6)", "NamedInteger(\"settings-tab\", 7)", "NamedInteger(\"settings-tab\", 8)", "NamedInteger(\"settings-tab\", 9)", "settings-tab", "settings-tabs"]),
    (Design::AtLeast(40.0), &["cmyk-profile", "cmyk-profile-simple", "settings-ai-apply-ask", "settings-ai-apply-auto", "settings-ai-send-log", "settings-check-updates", "settings-limited-grid", "settings-marks", "settings-scrollbars-always", "settings-autorecover", "settings-backup", "settings-csv-excel-compat", "settings-keep-unsaved", "settings-links-warning", "settings-snap-to-grid"]),
    (Design::Free("a drawn mark of a selection (a 4 px handle): its touch target is not its drawn size"), &["note-handles", "pptx-selection-handles", "workspace-group-handles", "workspace-selection-handles"]),
    // Links in the running text of About, as high as their line (about-privacy, added on 2026-12-23, is one of the same row).
    (Design::Free("text"), &["about-powered", "about-url", "about-privacy", "about-licenses"]),
    (Design::Free("the start window's rows: the open row's height is fixed by B2-01-06 (44), the tiles are the pages' and the recent files take what is left"), &["start-open", "start-new-docx", "start-new-pptx", "start-new-row", "start-new-vsdx", "start-new-xlsx", "start-recent"]),
];

/// Collect every id currently recorded in `probe` with its height, recording widget kinds.
fn collect_probe_heights() -> Vec<(String, f32)> {
    probe::all()
        .into_iter()
        .filter_map(|id| {
            let h = height_of(&id)?;
            if let Some(kind) = probe::kind_of(&id) {
                SEEN_KINDS.with(|m| {
                    m.borrow_mut().insert(id.clone(), kind);
                });
            }
            Some((id, h))
        })
        .collect()
}

/// Every id drawn now with its height, as (id, height).
fn drawn_heights(s: &mut Scenario) -> Vec<(String, f32)> {
    probe::clear();
    s.update_without_settle(|_, _, cx| cx.notify());
    s.draw_once();
    collect_probe_heights()
}

thread_local! {
    /// What each part drawn so far is (`probe::kind_of`), by id: the walk of every part sorts the parts the id tables do not know by it.
    static SEEN_KINDS: std::cell::RefCell<std::collections::BTreeMap<String, &'static str>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// A part's name without its number: `NamedInteger("page-setup-tabs", 2)` is `page-setup-tabs`, `settings-tab-3` is `settings-tab`.
fn base_name(id: &str) -> String {
    // A part of a list (`NamedInteger`) is its name, less the number a name may end in as a plain id does (the handles of a selected shape are named by the shape's
    // id, `workspace-selection-handles-12`: every selected shape has them, K0142).
    let id = id.strip_prefix("NamedInteger(\"").map_or(id, |rest| rest.split('"').next().unwrap_or(rest));
    id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_').to_string()
}

/// What the design says of a part by what it is (B3-01-06: the kinds of part the request names), for the parts whose id the tables do not name. `Ok`: it is as designed or the design gives it no height;
/// `Err(why)`: its height is not the design's.
/// * `button` (a pressed part with a label or an icon: `action_button`, a tab, a list item that is pressed): a finger's control is 36 (34 where the probe lies inside a 1 px border: 36 whole);
///   at least 36 for a row that grows with its text is allowed only through `DEVIATIONS`;
/// * `toggle` (a radio or a check box, with its row): at least 40 (the settings window's rows);
/// * `control` (a row, a field, a chooser that is not a button): at least 34 (a field with a border), a row grows with its text;
/// * `bounds` (a place, a pane, a strip, a handle): the design gives no height.
fn by_widget(kind: &str, height: f32) -> Result<(), String> {
    let near = |want: f32| (height - want).abs() <= 0.5;
    match kind {
        "button" if near(36.0) || near(34.0) => Ok(()),
        "button" => Err(format!("a button is 36 high with fingers (34 inside a border), it is {height}")),
        "toggle" if height >= 39.5 => Ok(()),
        "toggle" => Err(format!("a radio or a check box row is at least 40 high with fingers, it is {height}")),
        "control" if height >= 33.5 => Ok(()),
        "control" => Err(format!("a field or a row is at least 34 high with fingers, it is {height}")),
        _ => Ok(()),
    }
}

/// The parts (by name, as `base_name` gives it, and the heights they have) that are not what the design says (`by_widget`) and are not fixed yet: each is a thing to be corrected, listed here so that the
/// test passes with what is known and fails with what is new (a part that is not here and is not as designed fails; a part here that is as designed now fails, so that the list only goes down).
/// Empty now: every part of the walked screens is as designed (the close buttons of the modes, the row actions, the menu rows and the colour pickers were corrected). A new one goes here only with the reason it is
/// not corrected yet.
const DEVIATIONS: &[(&str, &[f32], &str)] = &[];

/// The screens of one window (the three formats' own, the settings window's pages, a dialog, the start window) across all `widths` with fingers,
/// reusing one window per screen kind instead of reopening for each width.
fn screens_for_widths(widths: &[f32]) -> Vec<(f32, Vec<(String, Vec<(String, f32)>)>)> {
    let mut by_width: Vec<(f32, Vec<(String, Vec<(String, f32)>)>)> = widths.iter().map(|&w| (w, Vec::new())).collect();
    for (kind_idx, path) in KINDS.iter().enumerate() {
        let mut s = phone(path);
        for (width, out) in &mut by_width {
            s.size(*width, 800.);
            out.push(((*path).to_string(), drawn_heights(&mut s)));
            if kind_idx == 0 {
                for page in 0..10 {
                    s.update(move |e, w, cx| e.open_settings(page, w, cx));
                    out.push((format!("settings page {page}"), drawn_heights(&mut s)));
                }
                s.update(|e, w, cx| e.close_dialog(w, cx));
                s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
                out.push(("zoom dialog".into(), drawn_heights(&mut s)));
                s.update(|e, w, cx| e.close_dialog(w, cx));
            }
        }
    }
    let mut s = Scenario::start_view();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    for (width, out) in &mut by_width {
        s.size(*width, 800.);
        out.push(("start window".into(), drawn_heights(&mut s)));
    }
    by_width
}

/// Words of a command's id that end the window or wait on the OS (quitting, a new window, a file window that the platform shows): the command is not run to be measured.
const NOT_RUN: &[&str] = &["quit", "exit", "close", "new-window", "file.new", "file.open", "print"];

/// The panels and dialogs the commands of the three formats open (B3-01-07: the sidebars' panels and the dialogs other than the zoom dialog, found from the commands the windows have, not by name):
/// each enabled command of the quick access list (`quick_access_candidates`, every command of the format) is run in the window of its format at `width`; one that draws a part that was not
/// drawn before has opened a panel or a dialog, and its parts are taken as (label, ids with heights). `only` (the pairs of a first walk) runs those alone. Gives the screens and the pairs that opened something.
fn command_screens(width: f32, only: Option<&[(String, String)]>) -> (Vec<(String, Vec<(String, f32)>)>, Vec<(String, String)>) {
    let mut screens = Vec::new();
    let mut opened = Vec::new();
    for path in KINDS {
        let mut s = phone(path);
        s.size(width, 800.);
        let ids: Vec<String> = match only {
            Some(pairs) => pairs.iter().filter(|(p, _)| p == path).map(|(_, id)| id.clone()).collect(),
            None => s.with(|e, _| e.quick_access_candidates()),
        };
        let mut before: std::collections::BTreeSet<String> = drawn_heights(&mut s).into_iter().map(|(id, _)| id).collect();
        let mut refresh_before = false;
        for id in ids {
            if NOT_RUN.iter().any(|word| id.contains(word)) {
                continue;
            }
            let handler = s.with(|e, _| {
                let mut menus = e.menus();
                menus.find_mut(&id).filter(|item| item.enabled()).and_then(|item| item.handler.clone())
            });
            let Some(handler) = handler else { continue };
            if refresh_before {
                before = drawn_heights(&mut s).into_iter().map(|(id, _)| id).collect();
                refresh_before = false;
            }
            s.update(|e, w, cx| handler(e, w, cx));
            let parts = drawn_heights(&mut s);
            let opened_something = parts.iter().any(|(id, _)| !before.contains(id));
            let changed_parts = opened_something || parts.len() != before.len();
            if opened_something {
                screens.push((format!("{path} command {id}"), parts));
                opened.push((path.to_string(), id.clone()));
            }
            // Put away what was opened: whenever any new part, dialog, sidebar, menu, mode, or selection appeared,
            // run Escape + `close_dialog` unconditionally so format-specific panels that do not set `e.dialog.active` are closed too.
            let needs_close = changed_parts
                || s.with(|e, _| {
                    use crate::docx::ext::*;
                    e.dialog.active
                        || e.dialog.key.is_some()
                        || e.open_dialog_primary().is_some()
                        || e.sidebar_open
                        || e.open_menu.is_some()
                        || e.text_editing().is_some()
                        || e.armed_kind().is_some()
                        || !e.selected_ids().is_empty()
                });
            if needs_close {
                s.key("escape");
                s.update(|e, w, cx| {
                    e.close_dialog(w, cx);
                    e.sidebar_open = false;
                    cx.notify();
                });
                refresh_before = true;
            }
        }
    }
    (screens, opened)
}

/// B3-01-06 (a table of the heights: a part the table does not know is a failure), -07 (every part of the screens: the three formats, every page of the settings window, a dialog, the start window,
/// has the height of its kind), -08 (at 320, 402 and 719 wide: the same heights) and -09 (on a phone's OS and on a computer with fingers: the same heights). The sidebars' panels and the dialogs
/// are walked by the commands that open them (`command_screens`); the web build's browser check is the device's (E).
fn every_part() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut wrong: Vec<String> = Vec::new();
    // The parts that are not as the design says by what they are (`by_widget`): "name (height): why" and how many times.
    let mut off: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut seen = 0;
    // The commands that open a panel or a dialog are found once (at the phone's width 402), keeping those 402 screens to reuse directly instead of walking 402 a second time.
    let (mut cmd_402, opening) = command_screens(402., None);
    eprintln!("B3-01-07: {} commands open a panel or a dialog", opening.len());
    assert!(opening.len() > 20, "setup: the commands that open a panel or a dialog were found ({})", opening.len());
    let widths = [320., 402., 719.];
    for mobile_os in [false, true] {
        let _os = mobile_os.then(crate::shell::mobile_os::ForcedMobileOs::new);
        for (width, mut all_screens) in screens_for_widths(&widths) {
            // The panels and dialogs do not depend on the OS: walked once, with the computer's.
            if !mobile_os {
                if (width - 402.).abs() < 0.1 {
                    all_screens.append(&mut cmd_402);
                } else {
                    all_screens.extend(command_screens(width, Some(&opening)).0);
                }
            }
            for (label, parts) in all_screens {
                for (id, height) in parts {
                    seen += 1;
                    // The buttons of the Mac's 拡張子の関連付け wrap their label (K0238: `wrapping_action_button`), and the probe inside one has the label's height; its box is the button's. Which rows have a button
                    // is the machine's (the application each format opens with).
                    if id.starts_with("settings-assoc-default-set-") || id.starts_with("settings-assoc-default-restore-") {
                        if id.ends_with("-box") && height < 35.5 {
                            wrong.push(format!("{label} {width} phone-os {mobile_os}: {id} is {height}, a button is at least 36"));
                        }
                        continue;
                    }
                    // A cancel button has a 1 px border and its probe lies inside it (34 is 36 whole), or it is a plain button of 36.
                    if id.ends_with("-cancel") && ((height - 34.0).abs() <= 0.5 || (height - 36.0).abs() <= 0.5) {
                        continue;
                    }
                    match touch_height(&id) {
                        Some(want) => {
                            if (height - want).abs() > 0.5 {
                                wrong.push(format!("{label} {width} phone-os {mobile_os}: {id} is {height}, wanted {want}"));
                            }
                        }
                        None => {
                            let kind = base_name(&id);
                            match DESIGN.iter().find(|(_, names)| names.contains(&kind.as_str())) {
                                Some((Design::Is(want), _)) => {
                                    if (want - height).abs() > 0.5 {
                                        wrong.push(format!("{label} {width} phone-os {mobile_os}: {id} is {height}, the design says {want}"));
                                    }
                                }
                                Some((Design::AtLeast(least), _)) => {
                                    if height < least - 0.5 {
                                        wrong.push(format!("{label} {width} phone-os {mobile_os}: {id} is {height}, the design says at least {least}"));
                                    }
                                }
                                Some((Design::Free(_), _)) => {}
                                None => {
                                    // The parts the tables do not name: by what the part is.
                                    let widget = SEEN_KINDS.with(|m| m.borrow().get(&id).copied()).unwrap_or("bounds");
                                    if let Err(why) = by_widget(widget, height) {
                                        *off.entry(format!("{kind} ({height}): {why}")).or_default() += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(seen > 100, "setup: the screens were walked ({seen} parts)");
    eprintln!("B3-01-07: {seen} parts walked; parts off the design by what they are ({}): {off:#?}", off.len());
    assert!(wrong.is_empty(), "B3-01-07/08/09: {} parts have a height other than their kind's: {wrong:#?}", wrong.len());
    // The parts off the design are known (`DEVIATIONS`, to be corrected): a new one fails, and one that is as designed now has to leave the list.
    let known = |entry: &str| DEVIATIONS.iter().any(|(name, heights, _)| entry.starts_with(&format!("{name} (")) && heights.iter().any(|h| entry.contains(&format!("({h}):"))));
    let new: Vec<&String> = off.keys().filter(|entry| !known(entry)).collect();
    assert!(new.is_empty(), "B3-01-06/07: {} parts are off the design and are not in `DEVIATIONS` (correct them, or list them with the reason): {new:#?}", new.len());
    let gone: Vec<&str> = DEVIATIONS.iter().filter(|(name, heights, _)| !off.keys().any(|entry| entry.starts_with(&format!("{name} (")) && heights.iter().any(|h| entry.contains(&format!("({h}):"))))).map(|(name, _, _)| *name).collect();
    assert!(gone.is_empty(), "B3-01-06/07: {} parts of `DEVIATIONS` are as designed now: take them off the list: {gone:#?}", gone.len());
}

/// B3-07-04: the formula bar at the bottom of a narrow window (fingers) is as high as the one at the top of a wide one, and is where it is said to be.
fn formula_bar_bottom() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let narrow = workbook(402., 800., Setting::Touch);
    let low = probe::bounds("formula-bar").expect("the bar of a narrow window");
    assert!(f32::from(low.top()) > 400.0, "B3-07-04: a narrow window's formula bar is at the bottom ({low:?})");
    drop(narrow);
    let wide = workbook(1000., 800., Setting::Touch);
    let high = probe::bounds("formula-bar").expect("the bar of a wide window");
    assert!(f32::from(high.top()) < 400.0, "B3-07-04: a wide window's formula bar is at the top ({high:?})");
    assert!((f32::from(low.size.height) - f32::from(high.size.height)).abs() <= 0.5, "B3-07-04: the bar at the bottom ({}) is as high as the one at the top ({})", f32::from(low.size.height), f32::from(high.size.height));
    drop(wide);
}

/// B3-08-06: with the formula widened, turning the window (402 wide to 800 wide and back) keeps it widened (the bar stays taller than a folded one), and what depends on the width follows: the name box
/// is hidden only in the narrow window, and the arrow points the way the bar (at the bottom or at the top) says.
fn formula_bar_turns() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let redraw = |s: &mut Scenario| {
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
    };
    let state = |s: &mut Scenario, redraw: &dyn Fn(&mut Scenario)| {
        redraw(s);
        let bar = probe::bounds("formula-bar").expect("the formula bar");
        let down = probe::bounds("formula-bar-expand-down").is_some();
        let up = probe::bounds("formula-bar-expand-up").is_some();
        (f32::from(bar.size.height), f32::from(bar.top()), up, down, probe::bounds("formula-bar-name-box").is_some())
    };
    let mut s = workbook(402., 800., Setting::Touch);
    let folded_narrow = state(&mut s, &redraw);
    let button = probe::bounds("formula-bar-expand-up").or_else(|| probe::bounds("formula-bar-expand-down")).expect("the arrow");
    tap(&mut s, button.center());
    let widened_narrow = state(&mut s, &redraw);
    assert!(widened_narrow.0 > folded_narrow.0 + 0.5 && !widened_narrow.4, "setup: widened in the narrow window: taller, no name box ({folded_narrow:?} -> {widened_narrow:?})");
    // Turned: 800 wide, 402 high.
    s.size(800., 402.);
    s.settle();
    let turned = state(&mut s, &redraw);
    assert!(turned.4, "B3-08-06: the name box is back in a window of 800 ({turned:?})");
    assert!(turned.0 > 41.0, "B3-08-06: the formula is still widened after the turn (the bar is {} high)", turned.0);
    let at_bottom = turned.1 > 201.0;
    assert!(if at_bottom { turned.3 && !turned.2 } else { turned.2 && !turned.3 }, "B3-08-06: the arrow of a widened bar is down at the bottom and up at the top ({turned:?}, bottom {at_bottom})");
    // Turned back.
    s.size(402., 800.);
    s.settle();
    let back = state(&mut s, &redraw);
    assert!(back.0 > folded_narrow.0 + 0.5 && !back.4 && back.3 && !back.2, "B3-08-06: back in the narrow window it is widened as before ({widened_narrow:?} -> {back:?})");
    drop(s);
}

// The soft keyboard's key events (Android's `sendKeyEvent`): the crate is Android's only, so its one pure file is included here.
#[path = "../../../../gpui-android/src/ime_key.rs"]
mod ime_key;

/// B3-16 (AQUOS, 2026-12-02: with the number pad up, Backspace worked and digits did not: the pad sends KEYCODE_0..9 / NUMPAD as key events, which the input connection did not type): the digits of
/// the main row and of the pad are typed whatever the NumLock (the unicode char of the event may be 0), the pad's signs as they are, a key that has a character is typed as it is (letters, a symbol,
/// a capital, a non-ASCII letter), and a key that has none (an arrow, shift, a control character, a dead accent) is not.
fn ime_key_events() {
    use ime_key::text_for_key;
    for digit in 0..10 {
        assert_eq!(text_for_key(7 + digit, 0).as_deref(), Some(&*digit.to_string()), "KEYCODE_{digit} with no unicode char");
        assert_eq!(text_for_key(144 + digit, 0).as_deref(), Some(&*digit.to_string()), "KEYCODE_NUMPAD_{digit} with no unicode char (NumLock off)");
        assert_eq!(text_for_key(144 + digit, '0' as i32 + digit).as_deref(), Some(&*digit.to_string()), "KEYCODE_NUMPAD_{digit}");
    }
    for (code, text) in [(154, "/"), (155, "*"), (156, "-"), (157, "+"), (158, "."), (159, ","), (161, "="), (162, "("), (163, ")")] {
        assert_eq!(text_for_key(code, 0).as_deref(), Some(text), "the pad's key {code}");
    }
    // Other keys with a character: as it is (KEYCODE_A = 29, with shift 'A'; KEYCODE_COMMA = 55; KEYCODE_SPACE = 62; a letter outside ASCII).
    assert_eq!(text_for_key(29, 'a' as i32).as_deref(), Some("a"));
    assert_eq!(text_for_key(29, 'A' as i32).as_deref(), Some("A"));
    assert_eq!(text_for_key(55, ',' as i32).as_deref(), Some(","));
    assert_eq!(text_for_key(62, ' ' as i32).as_deref(), Some(" "));
    assert_eq!(text_for_key(0, 'あ' as i32).as_deref(), Some("あ"));
    // No character: nothing typed.
    for (code, unicode) in [(19, 0), (20, 0), (59, 0), (66, 10), (111, 0x1b), (67, 0x7f), (29, i32::MIN | '`' as i32)] {
        assert_eq!(text_for_key(code, unicode), None, "key {code} unicode {unicode:#x} types nothing");
    }
}

/// K0354: Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y are taken before the keyboard app; every other key is not (typing, the other shortcuts, with Alt or Meta held), and none while text is being composed.
fn chords_before_the_keyboard_app() {
    use ime_key::chord_before_ime;
    let (y, z) = (53, 54);
    assert_eq!(chord_before_ime(z, true, false, false, false, false), Some("ctrl-z"));
    assert_eq!(chord_before_ime(z, true, true, false, false, false), Some("ctrl-shift-z"));
    assert_eq!(chord_before_ime(y, true, false, false, false, false), Some("ctrl-y"));
    for key in [y, z] {
        for shift in [false, true] {
            assert_eq!(chord_before_ime(key, false, shift, false, false, false), None, "{key} is typed");
            assert_eq!(chord_before_ime(key, true, shift, true, false, false), None, "{key} with Alt");
            assert_eq!(chord_before_ime(key, true, shift, false, true, false), None, "{key} with Meta");
            assert_eq!(chord_before_ime(key, true, shift, false, false, true), None, "{key} while composing");
        }
    }
    for key in (0..320).filter(|k| *k != y && *k != z) {
        assert_eq!(chord_before_ime(key, true, false, false, false, false), None, "key {key} is not taken");
    }
}

fn touch_at(s: &mut Scenario, phase: TouchPhase, at: gpui_kit::Point<gpui_kit::Pixels>) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })]);
}

/// How far a document's page shows past its top when a finger has pulled it 300 px down from the top (the finger still down), with the rubber band coefficient `coefficient`.
#[cfg(feature = "momentum-tuning")]
fn page_stretch_for(coefficient: f32) -> f32 {
    crate::shell::momentum_settings::set(0, coefficient);
    let mut s = phone(KINDS[0]);
    s.size(402., 800.);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    touch_at(&mut s, TouchPhase::Started, point(px(200.), px(300.)));
    for step in 1..=10 {
        s.advance_ms(16);
        touch_at(&mut s, TouchPhase::Moved, point(px(200.), px(300. + 30. * step as f32)));
    }
    s.advance_ms(16);
    s.settle();
    let shown = s.with(|e, _| e.overscroll_y.get());
    touch_at(&mut s, TouchPhase::Ended, point(px(200.), px(600.)));
    shown
}

/// AQUOS (2026-12-03, fixed in K0156): the settings window's 'rubber band' number (default 0.55) reaches the document's
/// page (`gpui-base::ScrollBounce` / `div_bounce` both read `scroll_motion::motion_params().rubber_band`). With 0.1 the page shows less than half of 0.55.
#[cfg(feature = "momentum-tuning")]
fn rubber_band_setting_reaches_the_page() {
    let _restore = TouchAuto;
    let (default, small) = (page_stretch_for(0.55), page_stretch_for(0.1));
    crate::shell::momentum_settings::reset();
    eprintln!("the page's stretch for a pull of 300 px: {default:.1} with 0.55, {small:.1} with 0.1");
    assert!(default > 20.0, "setup: the page stretches ({default})");
    assert!(small < 0.5 * default, "a rubber band of 0.1 shows {small}, as much as 0.55's {default}: the setting does not reach the page");
}

/// AQUOS (2026-12-03): a finger held on a button for 500 ms (the long press, which enters as a right click at the spot) gives it the keyboard focus (`forks/gpui-pre/src/elements/div.rs` focuses what a mouse down of any
/// button hits, unless something prevented it; `Button` prevents it for the left button only), so its focus ring (a grey border) comes 0.5 s after the pressed colour. A touch must not focus the button.
fn long_press_does_not_focus_a_button() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    // A phone's menu bar scrolls sideways with every menu in it. (#459: a desktop's narrow window folds the last ones into the ▾, a touch screen or not.)
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone(KINDS[0]);
    s.size(402., 800.);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = probe::bounds("menu-button-menu.layout").expect("a menu bar button");
    let before = s.update(|_, w, cx| w.focused(cx));
    touch_at(&mut s, TouchPhase::Started, b.center());
    for _ in 0..12 {
        s.advance_ms(50);
    }
    s.settle();
    let held = s.update(|_, w, cx| w.focused(cx));
    touch_at(&mut s, TouchPhase::Cancelled, b.center());
    assert!(before == held, "a long press on a button gave it the focus (a focus ring appears 0.5 s after the pressed colour)");
}

/// B3-13-03: the same as B3-13-01 for a panel of the sidebar (the Find and Replace panel's field): a tap outside the focused field, on the panel's own title place, takes the focus off it.
fn tap_outside_panel_field() {
    let _restore = TouchAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1000., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard { height: 300., kind: crate::shell::keyboard_toolbar::KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    s.menu("edit.find-replace");
    for _ in 0..4 {
        s.advance_ms(60);
        s.settle();
    }
    let fields = s.update(|_, _, cx| crate::shell::text_field_registry::registered_fields(cx));
    assert!(!fields.is_empty(), "setup: the panel has text fields");
    let first = fields[0].clone();
    s.update(|_, w, cx| first.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    assert_eq!(accepted(&mut s), Some(true), "setup: the panel's field has the focus");
    // The panel's top edge, which is no field: the sidebar's scroll area begins there.
    let view = s.with(|e, _| e.sidebar_scroll.bounds());
    tap(&mut s, point(view.center().x, view.top() + px(3.)));
    assert!(accepted(&mut s) != Some(true), "B3-13-03: a tap outside the panel's field left the focus in it ({:?})", accepted(&mut s));
}

/// B3-13-06: Back with a keyboard up puts the keyboard away first (the step of `handle_back`), and leaves the dialog open.
fn back_puts_keyboard_away() {
    use crate::shell::back_button::BackOutcome;
    let _restore = TouchAuto;
    let _limited = LimitedGridOn::new();
    let mut s = settings_with_keyboard(300.);
    focus_number_field(&mut s, FIELD);
    assert_eq!(accepted(&mut s), Some(true), "setup: the field has the focus");
    let outcome = s.update(|e, w, cx| e.handle_back(w, cx));
    s.settle();
    assert_eq!(outcome, BackOutcome::Consumed, "B3-13-06: Back with a keyboard up is one press that is used");
    assert!(s.with(|e, _| !e.soft_keyboard.visible()), "B3-13-06: the keyboard is put away");
    assert!(accepted(&mut s) != Some(true), "B3-13-06: nothing takes text now ({:?}): the keyboard is not asked for again", accepted(&mut s));
    assert!(s.with(|e, _| e.dialog.bounds.is_some()), "B3-13-06: the dialog is still open (one press, one thing)");
}

/// B3-13-07: a tap in the body (a place to type in, not a field of the shared part) keeps the keyboard: the body takes text after it, with a keyboard up too.
fn tap_in_body_keeps_keyboard() {
    let _restore = TouchAuto;
    let _os = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone("test/editing/docx-report.docx");
    tap(&mut s, point(px(200.), px(380.)));
    assert_eq!(accepted(&mut s), Some(true), "B3-13-07: a tap in the body: it takes text");
    s.update(|e, _, cx| {
        e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard { height: 300., kind: crate::shell::keyboard_toolbar::KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    tap(&mut s, point(px(220.), px(300.)));
    assert_eq!(accepted(&mut s), Some(true), "B3-13-07: a second tap in the body with the keyboard up keeps it");
}

/// B3-13-R: with a mouse a click outside the focused field is what it was: it reaches the check box under it, and no keyboard is asked for.
fn mouse_click_outside_field() {
    let _restore = TouchAuto;
    let _limited = LimitedGridOn::new();
    let mut s = settings_with_keyboard(0.);
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let _probe = probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    focus_number_field(&mut s, FIELD);
    assert_eq!(accepted(&mut s), Some(true), "setup: the field has the focus");
    let target = probe::bounds("settings-limited-grid").expect("the check box is in the page's view");
    s.click((f32::from(target.center().x), f32::from(target.center().y)));
    assert_eq!(crate::shell::settings::get(crate::shell::settings_dialog::LIMITED_GRID_KEY).as_deref(), Some("0"), "B3-13-R: the click went on to the check box");
    assert!(s.with(|e, _| !e.soft_keyboard.visible()), "B3-13-R: no keyboard");
}

/// B3-10-04 (what is shut is the program's focus, not a finger's: a file just opened, and after programme-made changes, takes no text; a tap on the body does), B3-10-06 (a tap outside a field
/// that puts the keyboard away is not followed by a request for it: the state stays the same in the frames after) and B3-10-R (a computer with a mouse has no closed keyboard and no keyboard).
fn keyboard_scope() {
    let _restore = TouchAuto;
    {
        let _os = crate::shell::mobile_os::ForcedMobileOs::new();
        let mut s = phone("test/editing/docx-report.docx");
        assert!(accepted(&mut s) != Some(true), "B3-10-04: just opened, no text input ({:?})", accepted(&mut s));
        // Changes that the program makes (a notify, time passing, the window's size) do not open the keyboard.
        s.size(402., 700.);
        s.advance_ms(600);
        s.settle();
        assert!(accepted(&mut s) != Some(true), "B3-10-04: after the program's own changes the keyboard is still shut ({:?})", accepted(&mut s));
        tap(&mut s, point(px(200.), px(380.)));
        assert_eq!(accepted(&mut s), Some(true), "B3-10-04: a finger's tap opens it");
    }
    {
        // B3-10-06.
        let _limited = LimitedGridOn::new();
        let mut s = settings_with_keyboard(300.);
        focus_number_field(&mut s, FIELD);
        let _probe = probe::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        focus_number_field(&mut s, FIELD);
        assert_eq!(accepted(&mut s), Some(true), "B3-10-06 setup: the field has the focus");
        let target = probe::bounds("settings-limited-grid").expect("the check box is in view");
        tap(&mut s, target.center());
        for frame in 0..6 {
            s.advance_ms(50);
            s.settle();
            assert!(accepted(&mut s) != Some(true), "B3-10-06 frame {frame}: the keyboard is asked for again after it was put away");
        }
    }
    // B3-10-R.
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1000., 800.);
    s.settle();
    assert!(s.with(|e, _| !e.keyboard_closed && !e.soft_keyboard.visible()), "B3-10-R: with a mouse the window takes the typing at once and there is no keyboard");
}

/// B3-14-06: a window turned on its side (800 x 360) with a keyboard of 200: the dialog is between the top of the safe area and the keyboard's top, and the caret of the field is in view.
fn low_window_dialog() {
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    let _restore = TouchAuto;
    let _limited = LimitedGridOn::new();
    let mut s = settings_with_keyboard(0.);
    s.size(800., 360.);
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard { height: 200., kind: KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    let (top, bottom) = dialog_bounds(&mut s);
    assert!(top >= -0.5, "B3-14-06 (14-02): the dialog's top {top} is inside the window");
    assert!((bottom - 160.).abs() <= 0.5, "B3-14-06 (14-01): the dialog's bottom {bottom} is the keyboard's top 160");
    focus_number_field(&mut s, FIELD);
    for _ in 0..3 {
        s.advance_ms(50);
        s.settle();
    }
    let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("the caret is painted");
    let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("the field is in a scrolling part");
    let view = scroll.bounds();
    assert!(f32::from(caret.top()) >= f32::from(view.top()) - 0.5 && f32::from(caret.bottom()) <= f32::from(view.bottom()) + 0.5, "B3-14-06 (14-03): the caret {caret:?} is in the view {view:?}");
}

/// A window of the file at `width` x 800 with fingers, the probe drawn once.
fn bars_window(path: &str, width: f32) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open(path);
    s.size(width, 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// B3-02-02 (the buttons of the menu bar, `menu-button-*`, are inside the bar's row and no taller than it), B3-05-02 (the sheet tabs' arrows are inside the row and a finger's size across: the probe lies
/// inside a 1 px border, so 34 is 36 whole) and B3-06-02 (every part of the status bar, `status-*`, is inside its row). The bars' probes lie inside a 1 px border: 1 px is allowed at an edge.
/// B3-05-03 (a document and a presentation have no sheet tabs) is the check of `bar_heights`.
fn bar_contents() {
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let mut wrong: Vec<String> = Vec::new();
    let inside = |what: &str, id: &str, row: gpui_kit::Bounds<gpui_kit::Pixels>, wrong: &mut Vec<String>| {
        if let Some(b) = probe::bounds(id) {
            if f32::from(b.top()) < f32::from(row.top()) - 1.0 || f32::from(b.bottom()) > f32::from(row.bottom()) + 1.0 {
                wrong.push(format!("{what}: {id} {b:?} is not inside the row {row:?}"));
            }
        }
    };
    for path in KINDS {
        for width in [402., 1000.] {
            let _s = bars_window(path, width);
            let ids = probe::all();
            let label = format!("{path} {width}");
            if let Some(bar) = probe::bounds("menu-bar") {
                let buttons: Vec<&String> = ids.iter().filter(|i| i.starts_with("menu-button-")).collect();
                if buttons.is_empty() {
                    wrong.push(format!("{label}: B3-02-02: no menu button is drawn"));
                }
                for id in buttons {
                    inside(&format!("{label} B3-02-02"), id, bar, &mut wrong);
                    if probe::bounds(id).is_some_and(|b| f32::from(b.size.height) > f32::from(bar.size.height) + 0.5) {
                        wrong.push(format!("{label}: B3-02-02: {id} is taller than the bar"));
                    }
                }
            }
            if let Some(row) = probe::bounds("status-bar") {
                for id in ids.iter().filter(|i| i.starts_with("status-") && i.as_str() != "status-bar") {
                    inside(&format!("{label} B3-06-02"), id, row, &mut wrong);
                }
            } else {
                wrong.push(format!("{label}: B3-06-02: no status bar"));
            }
            if path.ends_with("xlsx") {
                let row = probe::bounds("sheet-tabs").expect("the sheet tabs");
                for id in ["sheet-tabs-left", "sheet-tabs-right"] {
                    inside(&format!("{label} B3-05-02"), id, row, &mut wrong);
                    if let Some(b) = probe::bounds(id) {
                        if f32::from(b.size.height) < 34.0 - 0.5 {
                            wrong.push(format!("{label}: B3-05-02: {id} is {} high: less than a finger's 36 (34 inside the border)", f32::from(b.size.height)));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// B3-02-03 and B3-06-03: in a narrow window with fingers the bars are at the bottom: status bar, then menu bar, then toolbar, each against the next (a bar's probe lies inside a 1 px border: 1.5 px
/// is allowed), the last at the window's bottom, so that together they are the status bar's 36, the menu bar's 40 and the toolbar's 40 high; the toolbar is 40 as it is at the top.
fn bottom_bars() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    for path in KINDS {
        let _s = bars_window(path, 402.);
        let (status, menu, toolbar) = (probe::bounds("status-bar").expect("status bar"), probe::bounds("menu-bar").expect("menu bar"), probe::bounds("toolbar").expect("toolbar"));
        let g = |b: gpui_kit::Bounds<gpui_kit::Pixels>| (f32::from(b.top()), f32::from(b.bottom()));
        let (st, sb, mt, mb, tt, tb) = (g(status).0, g(status).1, g(menu).0, g(menu).1, g(toolbar).0, g(toolbar).1);
        // The status bar's and the menu bar's probes are the bars' own boxes: the menu bar begins where the status bar ends. The toolbar is a rounded pill (`toolbar_row_height`: the buttons' 40, a
        // margin of 2 above and below it, K0133 item 6) held in a row of its own: its probe lies 2 below the menu bar's end (measured 712..752, 754..794 in the three formats at 402 x 800), and what is
        // left under it (up to the window's bottom) is the holder's margin, no more than 8.
        assert!(mt > st && tt > mt, "B3-06-03 {path}: the order is status bar, menu bar, toolbar ({st} {mt} {tt})");
        assert!((mt - sb).abs() <= 0.5, "B3-06-03 {path}: the menu bar {mt} begins where the status bar ends {sb}");
        assert!(((tt - mb) - 2.0).abs() <= 0.5, "B3-06-03 {path}: the toolbar's pill {tt} is 2 below the menu bar's end {mb} (its margin)");
        assert!(tb <= 800.5 && 800. - tb <= 8.0, "B3-06-03 {path}: the toolbar ends in the holder's margin above the window's bottom ({tb})");
        assert!((((tb - st) + 1.0) - (36. + 40. + 2. + 40.)).abs() <= 0.5, "B3-06-03 {path}: status bar 36 (its probe is 1 inside its top border) + menu bar 40 + margin 2 + toolbar 40 from {st} to {tb}");
        assert!((f32::from(toolbar.size.height) - 40.).abs() <= 0.5 && (f32::from(menu.size.height) - 40.).abs() <= 0.5, "B3-02-03 {path}: the toolbar and the menu bar are 40 each at the bottom");
    }
}

/// The runner starts each scenario with the limited grid off (it is read once and kept): this one turns it on, by the setting and by the way a press does, and does not put it back.
/// It must come just before `starts_with_limited_grid_off` in the list.
fn leaves_limited_grid_on() {
    crate::shell::settings::set(crate::shell::settings_dialog::LIMITED_GRID_KEY, "1");
    crate::shell::settings_dialog::note_limited_grid_changed();
    assert!(crate::shell::settings_dialog::limited_grid(), "setup: on");
}

/// The next scenario: it is off (the sheet draws no + buttons at its edge: the gate of 2026-12-09 failed b2_08_08 and b3_01_06_09 in a whole run for this).
fn starts_with_limited_grid_off() {
    assert!(!crate::shell::settings_dialog::limited_grid(), "the limited grid was left on by the scenario before this one");
    assert_eq!(crate::shell::settings::get(crate::shell::settings_dialog::LIMITED_GRID_KEY), None, "the setting was left by the scenario before this one");
}
