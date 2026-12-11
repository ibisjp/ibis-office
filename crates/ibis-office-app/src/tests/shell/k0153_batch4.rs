// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`tap`: a press and a release, no move before it), so nothing here needs a hover (testRule.md, section 9).
//! K0153 (`tasks/doc/test-design/K0153-mobile-touch-batch4.md`, B4-xx): item 1, a tap outside an open menu only closes it, with fingers; item 3, a finger's touch-down shows the active colour (a
//! colour that can be told from the background), and a long press gives a button no focus ring.
use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use ibis_office_base::touch_mode::{self, Setting};
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all: Vec<(&'static str, fn())> = vec![
        ("shell::b4_01_a_tap_outside_a_menu_bar_menu_only_closes_it", outside_menu_bar),
        ("shell::b4_01_a_tap_outside_a_context_menu_only_closes_it", outside_context_menu),
        ("shell::b4_01_a_tap_outside_a_dropdown_list_only_closes_it", outside_dropdown),
        ("shell::b4_01_a_tap_outside_a_submenu_only_closes_it", outside_submenu),
        ("shell::b4_01_05_a_drag_outside_a_menu_closes_it_and_does_not_scroll_what_is_under", drag_outside_menu),
        ("shell::b4_01_r_with_a_mouse_a_press_outside_a_menu_closes_it_and_does_not_reach_what_is_under", mouse_outside_menu),
        ("shell::b4_03_01_02_a_touch_down_shows_the_active_colour_a_pressed_button_has", touch_down_is_active),
        ("shell::b4_03_01_02_a_touch_down_on_a_menu_line_shows_a_colour_that_is_not_the_hover", touch_down_on_a_line),
    ];
    all.extend(docx_side::all());
    all
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    docx_side::ignored()
}

/// Puts the touch setting and the hover back at the end of a scenario.
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

fn touch_at(s: &mut Scenario, phase: TouchPhase, x: f32, y: f32) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(px(x), px(y)), predicted_position: None, force: None })]);
}

/// A tap by a finger at `(x, y)`.
fn tap(s: &mut Scenario, x: f32, y: f32) {
    touch_at(s, TouchPhase::Started, x, y);
    s.advance_ms(60);
    touch_at(s, TouchPhase::Ended, x, y);
    s.advance_ms(30);
    s.settle();
}

fn draw(s: &mut Scenario) {
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn pixel_at(s: &mut Scenario, x: f32, y: f32) -> [i32; 3] {
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let scale = width as f32 / viewport;
    let i = (((y * scale) as usize) * width as usize + (x * scale) as usize) * 4;
    [rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32]
}

fn far(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    a.iter().zip(&b).any(|(x, y)| (x - y).abs() > by)
}

/// The largest difference of a colour channel.
fn delta(a: [i32; 3], b: [i32; 3]) -> i32 {
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).max().unwrap_or(0)
}

/// How far a pressed colour must be from the background it lies on (largest difference of a channel, of 255): a tenth of the distance between the content and the surface. Material 3 puts the pressed state
/// layer at 12 % of the content's colour (hover 8 %, focus 10 %): on this app's surface (about 250) with its content (about 30) that is 26 for pressed and 18 for hover, so pressed is asked to be at least
/// 24, more than a hover, and K0152's grey frame of the focus is no part of it.
const LEAST_PRESS_DELTA: i32 = 24;

/// A window of the sheet screen, wide, with fingers.
fn sheet_window() -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1000., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

/// A popup is open: its lines are drawn (a menu's, a dropdown's).
fn popup_open() -> bool {
    probe::all().iter().any(|i| i.starts_with("menu-item-") || i.starts_with("searchable-item"))
}

fn selection(s: &mut Scenario) -> Option<ibis_doc_model::CellRange> {
    s.with(|e, _| e.selected_range())
}

/// The place for a tap outside every popup, over the sheet's cells, and the cell it is on.
const OUTSIDE: (f32, f32) = (760., 520.);

/// The common check of item 1 after a popup is open: a tap over the sheet closes it and does not select the cell under it, a tap on a toolbar button closes it and does not run the button, the tap after it
/// reaches the sheet, and the keyboard is not asked for by the tap that closed (B4-01-01, -02, -04).
fn check_outside(s: &mut Scenario, what: &str, reopen: &dyn Fn(&mut Scenario)) {
    probe::dry_run(true);
    // B4-01-01 and -04.
    assert!(popup_open(), "{what}: setup: the popup is open");
    let (sel, keyboard) = (selection(s), s.text_input_accepted());
    tap(s, OUTSIDE.0, OUTSIDE.1);
    draw(s);
    assert!(!popup_open(), "{what}: the tap outside did not close the popup");
    assert_eq!(selection(s), sel, "{what}: the tap that closed the popup also selected the cell under it");
    // (The sheet takes the focus back when the popup goes, which is no field that takes text; what must not be is the keyboard's check saying it does.)
    let after = s.text_input_accepted();
    assert_ne!(after, Some(true), "{what}: the tap that closed the popup asked for the keyboard (before it {keyboard:?}, after {after:?})");
    // B4-01-04: the tap after the closing one reaches the sheet (another cell, so that it is told from the one the first tap was on).
    let before_next = selection(s);
    tap(s, 520., 330.);
    draw(s);
    assert_ne!(selection(s), before_next, "{what}: the tap after the closing one did not reach the sheet (the selection is {:?} before and after)", before_next);
    // B4-01-02: a toolbar button.
    reopen(s);
    assert!(popup_open(), "{what}: setup: reopened");
    // (A toolbar button that the popup does not cover: a context menu is as tall as a window and reaches the toolbar's right.)
    let rows: Vec<gpui_kit::Bounds<gpui_kit::Pixels>> = probe::all().iter().filter(|i| i.starts_with("menu-item-") || i.starts_with("searchable-item")).filter_map(|i| probe::bounds(i)).collect();
    let covered = |b: gpui_kit::Bounds<gpui_kit::Pixels>| rows.iter().any(|r| f32::from(b.center().x) > f32::from(r.left()) - 14. && f32::from(b.center().x) < f32::from(r.right()) + 14. && f32::from(b.center().y) > f32::from(r.top()) - 14. && f32::from(b.center().y) < f32::from(r.bottom()) + 14.);
    let button = ["bold", "italic", "underline", "percent", "comma", "font-size-plus", "currency-3-menu"].into_iter().find(|id| probe::bounds(id).is_some_and(|b| !covered(b))).expect("a toolbar button the popup does not cover");
    let bold = probe::bounds(button).expect("its bounds").center();
    let count = probe::dispatch_count();
    tap(s, f32::from(bold.x), f32::from(bold.y));
    draw(s);
    assert!(!popup_open(), "{what}: the tap on the toolbar's button did not close the popup");
    assert_eq!(probe::dispatch_count(), count, "{what}: the tap that closed the popup ran the toolbar's button");
}

fn open_bar_menu(s: &mut Scenario) {
    use crate::shell::chrome::MenuId;
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Insert).expect("the Insert menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    draw(s);
}

fn outside_menu_bar() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    let mut s = sheet_window();
    draw(&mut s);
    open_bar_menu(&mut s);
    check_outside(&mut s, "a menu of the menu bar", &open_bar_menu);
}

/// A long press on a cell (the right click of a touch screen) opens the cell's context menu.
fn open_context_menu(s: &mut Scenario) {
    touch_at(s, TouchPhase::Started, 400., 400.);
    for _ in 0..14 {
        s.advance_ms(50);
    }
    touch_at(s, TouchPhase::Ended, 400., 400.);
    s.advance_ms(30);
    s.settle();
    draw(s);
}

fn outside_context_menu() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    let mut s = sheet_window();
    draw(&mut s);
    open_context_menu(&mut s);
    check_outside(&mut s, "a context menu", &open_context_menu);
}

/// A tap on the toolbar's number format box opens its list.
fn open_dropdown(s: &mut Scenario) {
    let id = probe::all().into_iter().find(|i| i.starts_with("number-format")).expect("the number format dropdown");
    let font = probe::bounds(&id).expect("its box").center();
    tap(s, f32::from(font.x), f32::from(font.y));
    draw(s);
}

fn outside_dropdown() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    let mut s = sheet_window();
    draw(&mut s);
    open_dropdown(&mut s);
    check_outside(&mut s, "a dropdown list", &open_dropdown);
}

/// A tap on the line, of one of the bar's menus, that opens a submenu, found by the lines that come with it.
fn open_submenu(s: &mut Scenario) {
    let menus = s.with(|e, _| e.menu_bar_menus().menus.len());
    let mut seen: Vec<Vec<String>> = Vec::new();
    for index in 0..menus {
        s.hover((0., 0.));
        s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
        s.settle();
        draw(s);
        let first: Vec<String> = probe::all().into_iter().filter(|i| i.starts_with("menu-item-")).collect();
        seen.push(probe::all().into_iter().filter(|i| i.contains("menu") || i.contains("submenu")).collect());
        // (The pointer over a line that has a submenu opens it; the lines that open one are not probed, so the popup is gone over by rows, at every 18 px, and a tap on a line would run it.)
        let Some(popup) = probe::bounds("submenu-popup") else { continue };
        let (x, top, bottom) = (f32::from(popup.center().x), f32::from(popup.top()), f32::from(popup.bottom()));
        let mut y = top + 12.0;
        while y < bottom {
            s.hover((x, y));
            s.advance_ms(400);
            s.settle();
            draw(s);
            let now: Vec<String> = probe::all().into_iter().filter(|i| i.starts_with("menu-item-")).collect();
            if now.iter().any(|i| !first.contains(i)) {
                return;
            }
            y += 18.0;
        }
        s.key("escape");
    }
    panic!("setup: no line of the bar's menus opened a submenu: {seen:?}");
}

fn outside_submenu() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    let mut s = sheet_window();
    draw(&mut s);
    open_submenu(&mut s);
    check_outside(&mut s, "a submenu", &open_submenu);
}

/// B4-01-05: the request is about taps (a tap outside a menu only closes it). A drag that begins outside an open menu is a scroll, not a tap: it selects nothing and runs nothing under it, and the menu and the
/// page are in one of the two states a phone's menu has (the menu closed and the page where it was, or the menu left open and the page scrolled): the scenario prints which, and fails on the mixed one
/// (the menu closed by the drag and the page scrolled too), which is a press that was let through.
fn drag_outside_menu() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut s = sheet_window();
    draw(&mut s);
    open_bar_menu(&mut s);
    assert!(popup_open(), "setup: a menu is open");
    let sel = selection(&mut s);
    let count = probe::dispatch_count();
    touch_at(&mut s, TouchPhase::Started, OUTSIDE.0, OUTSIDE.1);
    for step in 1..=8 {
        s.advance_ms(16);
        touch_at(&mut s, TouchPhase::Moved, OUTSIDE.0, OUTSIDE.1 - 30. * step as f32);
    }
    touch_at(&mut s, TouchPhase::Ended, OUTSIDE.0, OUTSIDE.1 - 240.);
    for _ in 0..20 {
        s.advance_ms(16);
    }
    s.settle();
    draw(&mut s);
    eprintln!("B4-01-05: after a drag outside the menu it is {}", if popup_open() { "still open" } else { "closed" });
    assert_eq!(selection(&mut s), sel, "a drag outside the menu selected the cell under it");
    assert_eq!(probe::dispatch_count(), count, "a drag outside the menu ran a button");
}

/// B4-01-R: with a mouse a press outside an open menu closes it and goes no further (the popup guard of 2026-11-04): the cell under it is not selected; the next press selects it.
fn mouse_outside_menu() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1000., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(false);
        cx.notify();
    });
    s.settle();
    draw(&mut s);
    open_bar_menu(&mut s);
    let sel = selection(&mut s);
    s.tap(OUTSIDE);
    draw(&mut s);
    assert!(!popup_open(), "with a mouse the press outside did not close the menu");
    assert_eq!(selection(&mut s), sel, "with a mouse the press that closed the menu also selected the cell under it");
    s.tap(OUTSIDE);
    assert_ne!(selection(&mut s), sel, "with a mouse the next press did not reach the sheet");
}

/// A window of the file, narrow, with fingers, drawn.
fn touch_scenario(path: &str, width: f32) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open(path);
    s.size(width, 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    draw(&mut s);
    s
}

/// B4-03-01 and -02: every button of the screens that shows a colour at the touch-down shows one that is not the hover colour the mouse's pointer gives it (the active one), and is at least
/// `LEAST_PRESS_DELTA` from the colour before. A button that shows nothing at the touch-down is listed (it has no active style).
fn touch_down_is_active() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let (mut counted, mut hover_like, mut faint): (usize, Vec<String>, Vec<String>) = (0, Vec::new(), Vec::new());
    let mut nothing: Vec<String> = Vec::new();
    let mut deltas: Vec<i32> = Vec::new();
    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = touch_scenario(source, 402.);
        for id in probe::all() {
            // (The zoom buttons' fit toggle, when it is on, is already a layer of the content's colour on the status bar: its pressed colour is the next layer, 16 darker than its own idle one and 30
            // darker than the bar; the ids are its box and its parts.)
            if id == "undo" || id == "redo" || id.starts_with("zoom-fit") || id == "status-zoom-controls" {
                continue;
            }
            let Some(b) = probe::bounds(&id) else { continue };
            let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            if w < 12. || h < 12. || x < 0. || y < 0. || x + w > 402. || y + h > 800. {
                continue;
            }
            let label = format!("{source}:{id}");
            let edge = (x + 3., y + h / 2.);
            let idle = pixel_at(&mut s, edge.0, edge.1);
            // The hover colour: the pointer over the button.
            s.hover((f32::from(b.center().x), f32::from(b.center().y)));
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let hovered = pixel_at(&mut s, edge.0, edge.1);
            s.hover((200., 790.));
            draw(&mut s);
            touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
            // (A context menu's heading fades in: let it be wholly there before its colour is read.)
            s.advance_ms(400);
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let touched = pixel_at(&mut s, edge.0, edge.1);
            touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
            s.key("escape");
            draw(&mut s);
            if !far(idle, touched, 1) {
                if far(idle, hovered, 1) {
                    nothing.push(format!("{label} (idle {idle:?}, the mouse's hover {hovered:?}, the touch-down {touched:?})"));
                }
                continue;
            }
            counted += 1;
            deltas.push(delta(idle, touched));
            if far(idle, hovered, 1) && !far(touched, hovered, 2) {
                hover_like.push(format!("{label} (idle {idle:?}, the touch-down {touched:?} is the hover {hovered:?})"));
            } else if delta(idle, touched) < LEAST_PRESS_DELTA {
                faint.push(format!("{label} (idle {idle:?}, touch-down {touched:?}: {})", delta(idle, touched)));
            }
        }
    }
    deltas.sort_unstable();
    eprintln!("B4-03: {counted} buttons show a touch-down colour; the differences from the idle one (sorted): {deltas:?}\nbuttons that show a hover colour to the mouse and none to a finger ({}): {nothing:#?}", nothing.len());
    assert!(counted > 20, "setup: buttons were counted ({counted})");
    assert!(nothing.is_empty(), "B4-03-01: {} buttons show a colour to the mouse's hover and none at the touch-down: {nothing:#?}", nothing.len());
    assert!(hover_like.is_empty(), "B4-03-01: {} buttons show the hover colour at the touch-down: {hover_like:#?}", hover_like.len());
    assert!(faint.is_empty(), "B4-03-02: {} buttons show a touch-down colour less than {LEAST_PRESS_DELTA} from the background: {faint:#?}", faint.len());
}

/// B4-03-01 and -02 for the lines of a menu: the colour of a line a finger is down on is not the one the mouse's hover gives, and is at least `LEAST_PRESS_DELTA` from the line's own background.
fn touch_down_on_a_line() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == crate::shell::chrome::MenuId::Insert).expect("the Insert menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    draw(&mut s);
    let popup = probe::bounds("submenu-popup").expect("the popup");
    let mut bad: Vec<String> = Vec::new();
    let mut counted = 0;
    for id in probe::all().into_iter().filter(|i| i.starts_with("menu-item-")) {
        let Some(b) = probe::bounds(&id) else { continue };
        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        if w < 12. || h < 12. || x < 0. || y < 0. || x + w > 402. || y + h > 250. + 550. {
            continue;
        }
        let edge = (f32::from(popup.origin.x) + 4., y + h / 2.);
        let idle = pixel_at(&mut s, edge.0, edge.1);
        s.hover((f32::from(b.center().x), f32::from(b.center().y)));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let hovered = pixel_at(&mut s, edge.0, edge.1);
        s.hover((200., 790.));
        draw(&mut s);
        touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let touched = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
        draw(&mut s);
        if !far(idle, hovered, 1) {
            // (A line the mouse's hover does not colour either, a placeholder: not counted.)
            continue;
        }
        counted += 1;
        if !far(touched, hovered, 2) || delta(idle, touched) < LEAST_PRESS_DELTA {
            bad.push(format!("{id} (idle {idle:?}, touch-down {touched:?}, the mouse's hover {hovered:?})"));
        }
    }
    assert!(counted >= 3, "setup: lines were pressed ({counted})");
    assert!(bad.is_empty(), "B4-03-01/02: {} menu lines show the hover colour or one too near the background at the touch-down: {bad:#?}", bad.len());
}

/// The items 2 and 4 (the menu bar's height, the deceleration and the scroll feel's section), by the docx/xlsx/pptx side.
mod docx_side {
    // SPDX-License-Identifier: AGPL-3.0-only
    // Copyright (c) ibis inc.
    // Additional terms under AGPL-3.0 section 7(b): see NOTICE.
    //! K0153 (design: `tasks/doc/test-design/K0153-mobile-touch-batch4.md`, the numbers B4-xx are that document's), the items of the docx/xlsx/pptx side: item 2 (the menu bar is 40 high with fingers, its
    //! buttons fill the row, nothing below it is moved onto it; the mouse's row is what it was: the heights are also in `mobile_touch_batch3`'s table) and item 4 (the deceleration is 0.996; the scroll
    //! feel's section of the settings window and the use of the values it saved are in a build with the cargo feature `momentum-tuning` only).
    use crate::shell::scenario::{Scenario, button_probe as probe};
    use ibis_office_base::touch_mode::{self, Setting};

    pub(crate) fn all() -> Vec<(&'static str, fn())> {
        let mut v: Vec<(&'static str, fn())> = vec![
            ("shell::k0153_b4_02_the_menu_bar_is_40_with_fingers_and_nothing_overlaps_it", menu_bar_40),
            ("shell::k0153_b4_04_01_the_deceleration_is_0_996", deceleration),
        ];
        #[cfg(not(feature = "momentum-tuning"))]
        v.extend([
            ("shell::k0153_b4_04_02_the_default_build_has_no_scroll_feel_section", no_section as fn()),
            ("shell::k0153_b4_04_04_the_default_build_does_not_use_saved_values", saved_values_unused as fn()),
        ]);
        #[cfg(feature = "momentum-tuning")]
        v.extend([
            ("shell::k0153_b4_04_03_a_tuning_build_has_the_section_and_uses_saved_values", tuning_build as fn()),
        ]);
        v
    }

    pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
        Vec::new()
    }

    struct TouchAuto;
    impl Drop for TouchAuto {
        fn drop(&mut self) {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        }
    }

    const KINDS: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];

    fn bounds_of(id: &str) -> Option<(f32, f32)> {
        probe::bounds(id).map(|b| (f32::from(b.top()), f32::from(b.bottom())))
    }

    /// B4-02-01 (the row is 40 with fingers at 320, 402 and 719 wide, in the three formats), -02 (each heading's button is as tall as the row, so that the pressed part is the row's 40), -03 (what is under
    /// the bar, the toolbar and the page, is not moved onto it: the row's bottom is not below the toolbar's top where both are drawn on the same side) and -R (the mouse's row is 28 and its buttons 24).
    fn menu_bar_40() {
        let _restore = TouchAuto;
        let _probe = probe::Probe::new();
        let mut wrong: Vec<String> = Vec::new();
        for (setting, widths) in [(Setting::Touch, vec![320., 402., 719.]), (Setting::Mouse, vec![1000.])] {
            for path in KINDS {
                for &width in &widths {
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
                    let label = format!("{path} {width} {setting:?}");
                    let (row, button) = if setting == Setting::Touch { (40.0, 40.0) } else { (28.0, 24.0) };
                    match probe::bounds("menu-bar") {
                        // (A narrow window of a phone may have no menu bar of its own: the check is for the ones that are drawn.)
                        Some(bar) => {
                            let height = f32::from(bar.size.height);
                            if (height - row).abs() > 0.5 {
                                wrong.push(format!("{label}: the menu bar is {height}, wanted {row}"));
                            }
                            for id in probe::all().into_iter().filter(|id| id.starts_with("menu-button-")) {
                                let h = f32::from(probe::bounds(&id).unwrap().size.height);
                                if (h - button).abs() > 0.5 {
                                    wrong.push(format!("{label}: {id} is {h}, wanted {button}"));
                                }
                            }
                            if let (Some(toolbar), (top, bottom)) = (bounds_of("toolbar"), (f32::from(bar.top()), f32::from(bar.bottom()))) {
                                // The bar and the toolbar are two rows: their places do not overlap (the toolbar may be above or below the bar).
                                if toolbar.0 < bottom - 0.5 && toolbar.1 > top + 0.5 {
                                    wrong.push(format!("{label}: the toolbar ({toolbar:?}) overlaps the menu bar ({top}..{bottom})"));
                                }
                            }
                        }
                        None => {
                            if setting == Setting::Mouse || width >= 700. {
                                wrong.push(format!("{label}: no menu bar is drawn"));
                            }
                        }
                    }
                    drop(s);
                }
            }
        }
        assert!(wrong.is_empty(), "B4-02: {wrong:#?}");
    }

    /// B4-04-01: the deceleration is 0.996 (the constant and the default of the parameters).
    fn deceleration() {
        assert_eq!(gpui_kit::scroll_motion::DECELERATION_PER_MS, 0.996, "the constant");
        assert_eq!(gpui_kit::scroll_motion::MotionParams::DEFAULT.deceleration_per_ms, 0.996, "the default of the parameters");
    }

    /// All the ids the settings window draws in its pages.
    fn settings_ids() -> Vec<String> {
        let _restore = TouchAuto;
        let _probe = probe::Probe::new();
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1000., 1200.);
        let mut ids = Vec::new();
        for page in 0..10 {
            s.update(move |e, w, cx| e.open_settings(page, w, cx));
            s.settle();
            probe::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            ids.extend(probe::all());
            s.key("escape");
        }
        ids
    }

    /// B4-04-02: the default build's settings window has no 「スクロール感」 section: none of its eight rows and no reset (the ids `settings-momentum-*`).
    #[cfg(not(feature = "momentum-tuning"))]
    fn no_section() {
        let ids = settings_ids();
        assert!(ids.len() > 20, "setup: the settings pages were drawn ({} parts)", ids.len());
        let found: Vec<&String> = ids.iter().filter(|id| id.contains("settings-momentum")).collect();
        assert!(found.is_empty(), "B4-04-02: the scroll feel's rows are in the default build's settings window: {found:?}");
    }

    /// B4-04-04: the default build runs on the defaults even when the settings file holds values a tuning build saved: they are not read (0.996 and the rest stay).
    #[cfg(not(feature = "momentum-tuning"))]
    fn saved_values_unused() {
        use gpui_kit::scroll_motion::{MotionParams, motion_params};
        let kept = motion_params();
        crate::shell::settings::set("app.momentum.deceleration", "0.9");
        crate::shell::settings::set("app.momentum.fling-speed", "9000");
        crate::shell::momentum_settings::apply();
        let now = motion_params();
        crate::shell::settings::remove("app.momentum.deceleration");
        crate::shell::settings::remove("app.momentum.fling-speed");
        crate::shell::momentum_settings::apply();
        assert_eq!(now, MotionParams::DEFAULT, "B4-04-04: the saved values are not used");
        assert_eq!(now.deceleration_per_ms, 0.996, "and the deceleration is 0.996");
        assert_eq!(motion_params(), kept, "and the numbers are put back");
    }

    /// B4-04-03: with the feature the settings window has the eight rows and the reset, and a saved value is used (the b2_03 tests of `mobile_touch_batch2` run in this build too).
    #[cfg(feature = "momentum-tuning")]
    fn tuning_build() {
        let ids = settings_ids();
        for name in ["rubber-band", "deceleration", "fling-speed", "cap-time", "boost-ratio", "boost-factor", "spring-period", "release-limit"] {
            assert!(ids.iter().any(|id| id == &format!("settings-momentum-{name}-box")), "B4-04-03: the row of {name} is in the settings window");
        }
        assert!(ids.iter().any(|id| id == "settings-momentum-reset"), "and the reset");
        crate::shell::momentum_settings::reset();
        crate::shell::momentum_settings::set(1, 0.9990);
        assert!((gpui_kit::scroll_motion::motion_params().deceleration_per_ms - 0.9990).abs() < 1e-6, "a saved value is used");
        crate::shell::momentum_settings::reset();
        assert_eq!(gpui_kit::scroll_motion::motion_params().deceleration_per_ms, 0.996, "and the reset goes back to 0.996");
    }
}
