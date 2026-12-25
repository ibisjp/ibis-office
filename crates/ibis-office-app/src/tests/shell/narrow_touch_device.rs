// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0131, the user's decision of 2026-12-01: the menu bar and the toolbar of a narrow window (under 720) are at the bottom only on a machine that has a touch input (`touch_mode::device_has_touch`:
//! iOS and Android always, Windows by `SM_DIGITIZER`, macOS never, Linux by its input devices, the browser by `navigator.maxTouchPoints`), not by the input in use now (a mouse, a stylus or a hover
//! does not move them). T1 a machine with a mouse alone: the bars on top at 600; T2 a machine with touch: at the bottom at 600, and a hover or a right click (the mouse in use) leaves them there;
//! T3 a machine with touch at 1200: on top; T4 the width of a phone (390) on a phone: at the bottom. (T5 is the K0131 and K0133 scenarios that were there, which go on as they were: the scenarios'
//! machine has a touch screen unless a scenario says it has none.)
use super::Scenario;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::narrow_touch_t1_a_machine_with_a_mouse_alone_keeps_the_bars_on_top_at_600", t1 as fn()),
        ("shell::narrow_touch_t2_a_machine_with_touch_has_the_bars_at_the_bottom_at_600_whatever_is_in_use", t2 as fn()),
        ("shell::narrow_touch_t3_a_machine_with_touch_has_the_bars_on_top_at_1200", t3 as fn()),
        ("shell::narrow_touch_t4_a_phone_has_the_bars_at_the_bottom_at_390", t4 as fn()),
    ]
}

/// The scenario's machine has no touch input while this lives (and what it was after).
struct NoTouchScreen(Option<bool>);
impl NoTouchScreen {
    fn new() -> Self {
        Self(ibis_office_base::touch_mode::set_device_touch_override(Some(false)))
    }
}
impl Drop for NoTouchScreen {
    fn drop(&mut self) {
        ibis_office_base::touch_mode::set_device_touch_override(self.0);
    }
}

fn mouse_move(at: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position: at, ..Default::default() })
}

fn at_bottom(s: &mut Scenario) -> bool {
    s.update(|e, window, _| crate::shell::narrow_layout::bars_at_bottom(e, window))
}

fn fresh() {
    crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Auto.value());
    ibis_office_base::touch_mode::reset_evidence();
}

fn window(width: f32) -> Scenario {
    fresh();
    let mut s = Scenario::start_view();
    s.use_test_clock();
    s.size(width, 800.);
    s.settle();
    s
}

/// T1: a machine with a mouse alone (a desktop window dragged narrow): 600 wide, the bars are on top, with a document too.
fn t1() {
    let _mouse_alone = NoTouchScreen::new();
    let mut s = window(600.);
    assert!(!at_bottom(&mut s), "a mouse alone: the bars are on top at 600");
    drop(s);
    let mut doc = {
        fresh();
        let mut d = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
        d.size(600., 800.);
        d.settle();
        d
    };
    assert!(!at_bottom(&mut doc), "a workbook too");
    // A finger lifted on it (a touch screen's first touch is not enough to say the machine has one: the machine says): still on top.
    doc.update(|e, _, _| e.set_touch_seen(true));
    doc.settle();
    assert!(!at_bottom(&mut doc), "a finger that came is not what moves the bars on a machine that has no touch input");
}

/// T2: a machine with touch: 600 wide, the bars are at the bottom; the mouse in use (a hover, a right click) leaves them there.
fn t2() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = window(600.);
    assert!(at_bottom(&mut s), "a machine with touch: the bars are at the bottom at 600");
    s.dispatch(vec![mouse_move(point(px(100.), px(100.)))]);
    s.settle();
    assert!(!s.update(|e, _, _| e.is_touch_device()), "setup: the hover made the window a mouse's");
    assert!(at_bottom(&mut s), "a hover: the bars stay at the bottom");
    let at = point(px(300.), px(20.));
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false })]);
    s.settle();
    assert!(at_bottom(&mut s), "a right click: the bars stay at the bottom");
}

/// T3: a machine with touch, 1200 wide: the bars are on top.
fn t3() {
    let mut s = window(1200.);
    assert!(!at_bottom(&mut s), "1200 wide: the bars are on top whatever the machine");
}

/// T4: a phone (iOS or Android: `ForcedMobileOs`), 390 wide: the bars are at the bottom, with the machine's answer `touch` or not (a phone has touch: `system_has_touch`).
fn t4() {
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = window(390.);
    assert!(at_bottom(&mut s), "a phone's width on a phone: the bars are at the bottom");
    let _no_screen_answer = NoTouchScreen::new();
    assert!(at_bottom(&mut s), "and a phone is a touch device whatever the scenario's machine says");
}
