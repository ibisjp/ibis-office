// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #459 (Windows 11, 0.8.12): a narrow window moved the menu bar and the toolbar to the bottom. The user's decision (2026-12-19): on Windows, macOS and Linux a machine
//! with a touch input is not taken for a touch device, so the desktop application never moves the bars to the bottom; iOS and Android stay as they are.
//! Design: `tasks/doc/test-design/issue-459.md` (the numbers T01... are that document's).
//!
//! The scenarios' machine has a touch screen (`scenario.rs` sets `set_device_touch_override(Some(true))` before each one): the reporter's case on a desktop build.
use super::Scenario;
use crate::shell::scenario::button_probe as buttons;
use gpui_kit::*;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue459_t01_a_desktop_with_a_touch_screen_keeps_the_bars_on_top_when_narrow", t01 as fn()),
        ("shell::issue459_t02_a_narrow_desktop_window_is_laid_out_the_same_with_or_without_a_touch_screen", t02),
        ("shell::issue459_t03_a_finger_on_a_desktop_does_not_move_the_bars_down", t03),
        ("shell::issue459_t04_no_touch_mode_setting_moves_the_bars_down_on_a_desktop", t04),
        ("shell::issue459_t05_the_bars_stay_on_top_while_a_desktop_window_is_resized", t05),
        ("shell::issue459_t06_the_bars_at_the_bottom_for_every_combination", t06),
        ("shell::issue459_t07_a_phone_keeps_the_bars_at_the_bottom_when_narrow", t07),
        ("shell::issue459_t08_a_narrow_desktop_window_keeps_the_zoom_controls_on_the_three_screens", t08),
        ("shell::issue459_t10_a_menu_of_a_narrow_desktop_window_opens_and_closes_as_on_a_wide_one", t10),
        ("shell::issue459_t11_a_wide_window_is_the_same_with_or_without_touch_and_no_setting_is_written", t11),
        ("shell::issue459_t12_the_setting_touch_folds_the_bars_of_a_narrow_desktop_window", t12),
        ("shell::issue459_t13_the_status_bar_zoom_stays_inside_a_narrow_desktop_window", t13),
    ]
}

/// The start window and the three screens.
const SCREENS: [&str; 4] = ["", "test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];

/// The scenario's machine has a touch input (`true`) or not (`false`) while this lives, and what it was after.
struct TouchScreen(Option<bool>);
impl TouchScreen {
    fn new(has: bool) -> Self {
        Self(ibis_office_base::touch_mode::set_device_touch_override(Some(has)))
    }
}
impl Drop for TouchScreen {
    fn drop(&mut self) {
        ibis_office_base::touch_mode::set_device_touch_override(self.0);
    }
}

/// The setting at auto and no use of the application so far.
fn fresh() {
    crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Auto.value());
    ibis_office_base::touch_mode::reset_evidence();
}

/// `path` ("" the start window) in a window `width` x 800.
fn screen(path: &str, width: f32) -> Scenario {
    fresh();
    let mut s = if path.is_empty() { Scenario::start_view() } else { Scenario::open(path) };
    s.use_test_clock();
    s.size(width, 800.);
    s.settle();
    s
}

fn at_bottom(s: &mut Scenario) -> bool {
    s.update(|e, window, _| crate::shell::narrow_layout::bars_at_bottom(e, window))
}

type Rects = Vec<(String, [f32; 4])>;

/// Every button that is drawn, by id: its left, top, width and height.
fn rects(s: &mut Scenario) -> Rects {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let mut out: Rects = buttons::all()
        .into_iter()
        .filter_map(|id| buttons::bounds(&id).map(|b| (id, [f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height)])))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn same(a: &Rects, b: &Rects, what: &str) {
    let ids = |r: &Rects| r.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(ids(a), ids(b), "{what}: the same buttons are drawn");
    for (x, y) in a.iter().zip(b) {
        for k in 0..4 {
            assert!((x.1[k] - y.1[k]).abs() <= 0.5, "{what}: {} is elsewhere or of another size ({:?} / {:?})", x.0, x.1, y.1);
        }
    }
}

/// The headings of the menu bar (and its ︙) that are drawn: id and rectangle.
fn menu_headings(s: &mut Scenario) -> Rects {
    rects(s).into_iter().filter(|(id, _)| id.starts_with("menu-button-")).collect()
}

/// The bars are on top: `bars_at_bottom` says no, and every heading of the menu bar that is drawn is in the upper half of the window. A screen with a document
/// must draw its menu bar (the start window of a narrow window may have none: `editor.rs`, `start_menu::shows_bar`).
fn bars_on_top(s: &mut Scenario, has_menu_bar: bool, what: &str) {
    assert!(!at_bottom(s), "{what}: the bars are on top (bars_at_bottom)");
    let height = s.update(|_, window, _| f32::from(window.viewport_size().height));
    let headings = menu_headings(s);
    if has_menu_bar {
        assert!(!headings.is_empty(), "{what}: the menu bar is drawn");
    }
    for (id, r) in headings {
        assert!(r[1] < height / 2.0, "{what}: {id} is at the top of the window (top {} of {height})", r[1]);
    }
}

fn touch(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

/// T01 (R1, R2): a desktop build on a machine with a touch screen, the setting auto, nothing used yet: at 719, 600 and 320 the bars are on top, on the start window and the three screens.
fn t01() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for path in SCREENS {
        for width in [719.0, 600.0, 320.0] {
            let mut s = screen(path, width);
            bars_on_top(&mut s, !path.is_empty(), &format!("touch PC {path:?} at {width}"));
        }
    }
}

/// T02 (R2, R6): a narrow desktop window (600) is laid out the same, button for button, on a machine with a touch screen and on one with a mouse alone: the menu bar and the toolbar on
/// top and folded as with a mouse (︙, ▾), the toolbar's ^, the formula bar above the grid, the format's icon in the title row, the sheet tabs' arrows, the zoom controls.
fn t02() {
    let _probe = buttons::Probe::new();
    for path in SCREENS {
        let mouse_alone = {
            let _no_touch = TouchScreen::new(false);
            let mut s = screen(path, 600.);
            rects(&mut s)
        };
        let _touch_screen = TouchScreen::new(true);
        let mut s = screen(path, 600.);
        same(&mouse_alone, &rects(&mut s), &format!("{path:?} at 600: a touch PC as a mouse-only PC"));
    }
}

/// T03 (R3): a finger on a desktop with a touch screen (a tap, then a swipe, lifted) does not move the bars down, on the start window and the three screens.
fn t03() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for path in SCREENS {
        let mut s = screen(path, 600.);
        let at = point(px(300.), px(450.));
        s.dispatch(vec![touch(TouchPhase::Started, at)]);
        s.advance_ms(60);
        s.dispatch(vec![touch(TouchPhase::Ended, at)]);
        s.settle();
        s.advance_ms(900);
        s.dispatch(vec![touch(TouchPhase::Started, point(px(300.), px(500.)))]);
        for i in 1..=8 {
            s.advance_ms(16);
            s.dispatch(vec![touch(TouchPhase::Moved, point(px(300.), px(500. - 20. * i as f32)))]);
            assert!(!at_bottom(&mut s), "{path:?}: on top while the finger moves");
        }
        s.dispatch(vec![touch(TouchPhase::Ended, point(px(300.), px(340.)))]);
        s.settle();
        s.update(|e, _, _| e.set_touch_seen(true));
        s.settle();
        bars_on_top(&mut s, !path.is_empty(), &format!("{path:?}: after a finger was lifted"));
    }
}

/// T04 (R4): on a desktop the setting `app.input.touch-mode` = `touch`, `mouse` or a value that is none of the three does not move the bars down (on a machine with touch and one without).
fn t04() {
    let _probe = buttons::Probe::new();
    for has_touch in [true, false] {
        let _screen = TouchScreen::new(has_touch);
        for value in ["touch", "mouse", "foo"] {
            let mut s = screen("test/editing/xlsx-sales.xlsx", 600.);
            crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, value);
            s.update(|_, _, cx| cx.notify());
            s.settle();
            bars_on_top(&mut s, true, &format!("touch screen {has_touch}, setting {value:?}"));
        }
    }
    fresh();
}

/// T05 (R1, R5): a desktop window with a touch screen narrowed and widened (1200, 600, 719, 720, 400, 1200) keeps its bars on top at every width.
fn t05() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx"] {
        let mut s = screen(path, 1200.);
        for width in [1200.0, 600.0, 719.0, 720.0, 400.0, 1200.0] {
            s.size(width, 800.);
            s.settle();
            bars_on_top(&mut s, true, &format!("{path:?} resized to {width}"));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum System {
    Desktop,
    Ios,
    Android,
}

/// T06 (R1–R4, R7): the whole table: the system (a desktop build, iOS, Android) x the machine's touch input x the setting (auto, touch, mouse, not known) x the use (none, a finger, a mouse)
/// x the width (600, 1200): 144 points. The bars are at the bottom only on iOS and Android in a narrow window.
fn t06() {
    use ibis_office_base::touch_mode::{Evidence, SETTING_KEY, note_evidence};
    let mut s = screen("test/editing/xlsx-sales.xlsx", 600.);
    let mut failures = Vec::new();
    for width in [600.0_f32, 1200.0] {
        s.size(width, 800.);
        s.settle();
        for system in [System::Desktop, System::Ios, System::Android] {
            let _ios = (system == System::Ios).then(crate::shell::mobile_os::ForcedMobileOs::new);
            let _android = (system == System::Android).then(crate::shell::mobile_os::ForcedAndroidOs::new);
            for has_touch in [true, false] {
                let _screen = TouchScreen::new(has_touch);
                for setting in ["auto", "touch", "mouse", "foo"] {
                    crate::shell::settings::set(SETTING_KEY, setting);
                    for evidence in [Evidence::None, Evidence::Finger, Evidence::Mouse] {
                        note_evidence(evidence);
                        let want = system != System::Desktop && width < 720.0;
                        let got = at_bottom(&mut s);
                        if got != want {
                            failures.push(format!("{system:?} touch={has_touch} setting={setting} {evidence:?} width={width}: at the bottom {got}, want {want}"));
                        }
                    }
                }
            }
        }
    }
    fresh();
    assert!(failures.is_empty(), "{} of 144:\n{}", failures.len(), failures.join("\n"));
}

/// T07 (R7, passes before the change too): iOS and Android are as they were: at the bottom at 390, 600 and 719, on top at 720 and 1024, on the start window and a workbook; a mouse's hover
/// at 600 leaves them at the bottom.
fn t07() {
    for android in [false, true] {
        let _ios = (!android).then(crate::shell::mobile_os::ForcedMobileOs::new);
        let _android = android.then(crate::shell::mobile_os::ForcedAndroidOs::new);
        for path in ["", "test/editing/xlsx-sales.xlsx"] {
            let mut s = screen(path, 390.);
            for (width, want) in [(390.0, true), (600.0, true), (719.0, true), (720.0, false), (1024.0, false)] {
                s.size(width, 800.);
                s.settle();
                assert_eq!(at_bottom(&mut s), want, "android={android} {path:?} at {width}");
            }
            s.size(600., 800.);
            s.settle();
            s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(100.), px(100.)), ..Default::default() })]);
            s.settle();
            assert!(at_bottom(&mut s), "android={android} {path:?}: a hover leaves the bars at the bottom");
        }
    }
}

/// T08 (R6): a narrow desktop window (600) on a machine with a touch screen keeps the zoom's slider and its − and + (K0080 takes them away only where the bars are at the bottom).
fn t08() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        fresh();
        let mut s = Scenario::new_document(kind);
        s.size(600., 800.);
        // A finger has touched the window (K0113): the status bar leaves the zoom out only when the bars are at the bottom and the window is used by touch (`editor.rs`,
        // `render_status_bar(at_bottom && is_touch_device())`), so without it the zoom would be drawn even with the bars at the bottom.
        s.update(|e, _, _| e.set_touch_seen(true));
        s.settle();
        bars_on_top(&mut s, true, &format!("{kind:?} at 600 after a finger"));
        let drawn: Vec<String> = rects(&mut s).into_iter().map(|(id, _)| id).collect();
        for part in ["status-zoom-slider", "status-zoom-out", "status-zoom-in"] {
            assert!(drawn.iter().any(|id| id == part), "{kind:?} at 600: {part} is drawn");
        }
    }
}

/// T10 (R6, the menus' common contract): in a narrow desktop window (600, a touch screen) a menu of the bar opens from its heading at the top, ↓ moves in it, Esc closes it, and a click
/// outside it closes it.
fn t10() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    let mut s = screen("test/editing/docx-report.docx", 600.);
    let headings = menu_headings(&mut s);
    let (id, r) = headings
        .iter()
        .filter(|(id, _)| id != "menu-button-overflow")
        .min_by(|a, b| a.1[0].total_cmp(&b.1[0]))
        .or_else(|| headings.first())
        .cloned()
        .expect("a heading of the menu bar is drawn");
    let center = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let is_open = |s: &mut Scenario| s.with(|e, _| e.open_menu.is_some());
    s.click(center);
    s.settle();
    assert!(is_open(&mut s), "{id}: a click opens the menu");
    assert!(!at_bottom(&mut s), "{id}: with the menu open the bars are on top");
    let height = s.update(|_, window, _| f32::from(window.viewport_size().height));
    assert!(center.1 < height / 2.0, "{id}: the heading is at the top ({} of {height})", center.1);
    s.key("down");
    assert!(is_open(&mut s), "{id}: ↓ moves in the menu and leaves it open");
    s.key("escape");
    assert!(!is_open(&mut s), "{id}: Esc closes the menu");
    s.click(center);
    s.settle();
    assert!(is_open(&mut s), "{id}: opened again");
    // A point of the document beside the menu (the menu hangs from the heading's left and may be wider than 300: a point at x 300 was the menu's own), the
    // buttons drawn there told if it is not the document.
    let width = s.with(|e, _| e.open_menu.as_ref().map(|m| m.width())).expect("the menu is open");
    let outside = (r[0] + width + 40., 500.);
    assert!(outside.0 < 560., "{id}: the menu ({width} wide from {}) leaves room for the document beside it at 600", r[0]);
    let under: Vec<String> = rects(&mut s).into_iter().filter(|(_, r)| outside.0 >= r[0] && outside.0 < r[0] + r[2] && outside.1 >= r[1] && outside.1 < r[1] + r[3]).map(|(id, _)| id).collect();
    s.click(outside);
    s.settle();
    assert!(!is_open(&mut s), "{id}: a click on the document closes the menu (drawn at {outside:?}: {under:?})");
}

/// T11 (untouched things, passes before the change too): a wide window (1200) is the same button for button with a touch screen and without one, on the start window and the three
/// screens; and narrowing and widening a window writes no setting and does not change the touch value (the sizes of K0113).
fn t11() {
    let _probe = buttons::Probe::new();
    for path in SCREENS {
        let mouse_alone = {
            let _no_touch = TouchScreen::new(false);
            let mut s = screen(path, 1200.);
            rects(&mut s)
        };
        let _touch_screen = TouchScreen::new(true);
        let mut s = screen(path, 1200.);
        same(&mouse_alone, &rects(&mut s), &format!("{path:?} at 1200: a touch PC as a mouse-only PC"));
    }
    let _touch_screen = TouchScreen::new(true);
    let mut s = screen("test/editing/docx-report.docx", 1200.);
    let setting_before = ibis_office_base::settings::get(ibis_office_base::touch_mode::SETTING_KEY);
    let touch_before = s.update(|e, _, _| e.is_touch_device());
    for width in [600.0, 320.0, 1200.0] {
        s.size(width, 800.);
        s.settle();
        assert_eq!(ibis_office_base::settings::get(ibis_office_base::touch_mode::SETTING_KEY), setting_before, "at {width}: the setting is not written");
        assert_eq!(s.update(|e, _, _| e.is_touch_device()), touch_before, "at {width}: the width does not change the touch value");
    }
}

/// T12 (the Mac's check of 2026-12-20: at 600 with the setting `touch` the menu bar and the toolbar ran past the window's right edge, ヘルプ and
/// ウィンドウ cut, as they scrolled sideways with no finger to swipe them): on a desktop the setting `touch` (large buttons) and a finger used folds
/// the bars into the ︙ and the ▾ as the mouse does. On the three screens at 600 and 400 every button of the menu bar and the toolbar is inside the
/// window, and the bars do not scroll.
fn t12() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for path in &SCREENS[1..] {
        for width in [600.0, 400.0] {
            let what = format!("{path:?} at {width}, setting touch");
            let mut s = screen(path, width);
            crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, "touch");
            ibis_office_base::touch_mode::note_evidence(ibis_office_base::touch_mode::Evidence::Finger);
            s.update(|e, _, cx| {
                e.set_touch_seen(true);
                cx.notify();
            });
            s.settle();
            assert!(s.update(|e, _, _| e.is_touch_device()), "{what}: setup: the buttons are the large ones (touch)");
            let right = s.update(|_, window, _| f32::from(window.viewport_size().width));
            let drawn = rects(&mut s);
            // (The menu bar and the toolbar: the rows down to the toolbar's lower edge.)
            let bars_bottom = s.with(|e, _| f32::from(e.toolbar_bounds.get().bottom()));
            let out: Vec<_> = drawn.iter().filter(|(_, r)| r[1] < bars_bottom && r[0] + r[2] > right + 0.5).collect();
            assert!(out.is_empty(), "{what}: every button of the menu bar and the toolbar is inside the window (its right edge {right}): {out:?}");
            assert!(drawn.iter().any(|(id, _)| id == "toolbar-more-button"), "{what}: the toolbar folds into the ︙");
            let (menu, toolbar) = s.with(|e, _| (crate::shell::narrow_layout::more_to_scroll(&e.menu_bar_scroll), crate::shell::narrow_layout::more_to_scroll(&e.toolbar_scroll)));
            assert_eq!((menu, toolbar), ((false, false), (false, false)), "{what}: the bars do not scroll");
        }
    }
    fresh();
}

/// T13 (found by T12 on Windows, 2026-12-20: at 400 with the setting `touch` the status bar's zoom, `status-zoom-controls` 214..514, ran past the
/// window's right edge): the status bar of the three screens folds its zoom (the slider first, then − and +) so that what is drawn is inside the
/// window, keeping the percentage and fitting; a wide window keeps every part. One status bar for the three screens (`status_bar.rs`, `ZoomFold`).
fn t13() {
    let _probe = buttons::Probe::new();
    let _touch_screen = TouchScreen::new(true);
    for path in &SCREENS[1..] {
        for width in [1280.0, 600.0, 400.0] {
            let what = format!("{path:?} at {width}, setting touch");
            let mut s = screen(path, width);
            crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, "touch");
            ibis_office_base::touch_mode::note_evidence(ibis_office_base::touch_mode::Evidence::Finger);
            s.update(|e, _, cx| {
                e.set_touch_seen(true);
                cx.notify();
            });
            s.settle();
            let right = s.update(|_, window, _| f32::from(window.viewport_size().width));
            let drawn = rects(&mut s);
            let zoom: Vec<_> = drawn.iter().filter(|(id, _)| id.starts_with("status-zoom") || id == "zoom-fit").collect();
            let out: Vec<_> = zoom.iter().filter(|(_, r)| r[0] + r[2] > right + 0.5).collect();
            assert!(out.is_empty(), "{what}: the status bar's zoom is inside the window (its right edge {right}): {out:?}");
            let percent = s.with(|e, _| e.zoom_trigger_bounds.get());
            assert!(percent.is_some_and(|b| f32::from(b.right()) <= right + 0.5), "{what}: the percentage is drawn, inside the window: {percent:?}");
            if width >= 1280.0 {
                for part in ["status-zoom-slider", "status-zoom-out", "status-zoom-in"] {
                    assert!(zoom.iter().any(|(id, _)| id == part), "{what}: a wide window keeps {part}");
                }
            }
        }
    }
    fresh();
}
