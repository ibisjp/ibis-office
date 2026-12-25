// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A user's report (Android, 0.8.10): flicking the start window up and down made the menu bar jump to the top and back to the bottom. The menu bar and the toolbar of a narrow window are at the
//! bottom for a finger and at the top for a mouse (`narrow_layout::bars_at_bottom`, until K0131: now the width's alone), and a finger that is down sends the mouse's events as it moves: the window took them, after the first half
//! second of the finger, for a mouse, and the bars went to the top under the finger and back to the bottom when it was lifted. The bars stay where they are while a finger is down, however long.
use super::Scenario;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::start_window_bars_stay_at_the_bottom_under_a_slow_flick", bars_stay_under_a_slow_flick as fn()),
        ("shell::start_window_k0131_a_hover_after_a_finger_is_a_mouse_and_the_bars_stay", a_hover_after_a_finger_is_a_mouse_and_the_bars_stay as fn()),
        ("shell::start_window_k0131_a_right_click_is_a_mouse", a_right_click_is_a_mouse as fn()),
        ("shell::start_window_k0131_the_wheel_and_a_drag_are_not_a_mouse", the_wheel_and_a_drag_are_not_a_mouse as fn()),
        ("shell::start_window_k0131_nothing_turns_a_mouse_under_a_finger", nothing_turns_a_mouse_under_a_finger as fn()),
        ("shell::start_window_k0131_a_narrow_window_with_only_a_mouse_has_the_bars_at_the_bottom", a_narrow_window_with_only_a_mouse_has_the_bars_at_the_bottom as fn()),
        ("xlsx::bars_stay_at_the_bottom_under_slow_swipes_up_down_and_sideways", xlsx_swipes as fn()),
        ("docx::bars_stay_at_the_bottom_under_slow_swipes_up_down_and_sideways", docx_swipes as fn()),
        ("pptx::bars_stay_at_the_bottom_under_slow_swipes_up_down_and_sideways", pptx_swipes as fn()),
    ]
}

fn touch(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

fn mouse_move(at: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position: at, ..Default::default() })
}

fn at_bottom(s: &mut Scenario) -> bool {
    s.update(|e, window, _| crate::shell::narrow_layout::bars_at_bottom(e, window))
}

/// The value of touch-or-mouse as the machine says it first (the setting is auto, no use of the application so far): what these scenarios start from, whatever an earlier scenario or the machine's own settings left.
fn fresh_touch_mode() {
    crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Auto.value());
    ibis_office_base::touch_mode::reset_evidence();
}

fn phone_start_window() -> Scenario {
    fresh_touch_mode();
    let mut s = Scenario::start_view();
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    s
}

/// A finger flicks the start window up and down for about 3 seconds (a slow flick, over the first half second of the finger), the mouse events it sends with it: the bars never leave the bottom.
fn bars_stay_under_a_slow_flick() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone_start_window();
    assert!(at_bottom(&mut s), "a phone's window has the bars at the bottom");
    for flick in 0..3 {
        let from = point(px(200.), px(500.));
        s.dispatch(vec![touch(TouchPhase::Started, from)]);
        for i in 1..=30 {
            let y = if flick % 2 == 0 { 500. - 8. * i as f32 } else { 260. + 8. * i as f32 };
            let at = point(px(200.), px(y));
            s.advance_ms(40);
            s.dispatch(vec![touch(TouchPhase::Moved, at), mouse_move(at)]);
            assert!(at_bottom(&mut s), "flick {flick}, step {i} ({} ms): the bars are at the bottom while the finger is down", i * 40);
        }
        s.dispatch(vec![touch(TouchPhase::Ended, point(px(200.), px(300.)))]);
        s.settle();
        assert!(at_bottom(&mut s), "flick {flick}: and after the finger is lifted");
        s.advance_ms(100);
    }
}

fn is_touch(s: &mut Scenario) -> bool {
    s.update(|e, _, _| e.is_touch_device())
}

fn wheel(at: Point<Pixels>, fingers: u8) -> PlatformInput {
    PlatformInput::ScrollWheel(ScrollWheelEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        touch_fingers: fingers,
    })
}

fn lift_a_finger(s: &mut Scenario) {
    s.dispatch(vec![touch(TouchPhase::Started, point(px(200.), px(500.)))]);
    s.advance_ms(100);
    s.dispatch(vec![touch(TouchPhase::Ended, point(px(200.), px(480.)))]);
    s.settle();
    s.advance_ms(900);
    assert!(is_touch(s), "setup: a finger was lifted: the window is used with fingers");
}

/// K0131: a hover (a move with no button pressed), after the finger has been lifted for a while, turns the value to a mouse's (the sizes of the controls: a convertible's mouse, a stylus that
/// hovers), but the bars stay at the bottom of the narrow window: where they are is the width's alone.
fn a_hover_after_a_finger_is_a_mouse_and_the_bars_stay() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone_start_window();
    lift_a_finger(&mut s);
    s.dispatch(vec![mouse_move(point(px(100.), px(100.)))]);
    s.settle();
    assert!(!is_touch(&mut s), "a hover turns the window to a mouse's");
    assert!(at_bottom(&mut s), "and the bars stay at the bottom");
}

/// K0131: a right click turns the value to a mouse's as well.
fn a_right_click_is_a_mouse() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone_start_window();
    lift_a_finger(&mut s);
    // (On the title row: the recent files and the logo take a right click of their own.)
    let at = point(px(300.), px(20.));
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false })]);
    s.settle();
    assert!(!is_touch(&mut s), "a right click turns the window to a mouse's");
    assert!(at_bottom(&mut s), "and the bars stay at the bottom");
}

/// K0131: the wheel is no evidence of a mouse (a trackpad's, a stylus's, a finger's coast): the value stays; and a move with a button pressed (a drag) is not a hover.
fn the_wheel_and_a_drag_are_not_a_mouse() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone_start_window();
    lift_a_finger(&mut s);
    s.dispatch(vec![wheel(point(px(100.), px(300.)), 0)]);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(100.), px(200.)), pressed_button: Some(MouseButton::Left), ..Default::default() })]);
    s.settle();
    assert!(is_touch(&mut s), "the wheel and a drag leave the value as it is");
    assert!(at_bottom(&mut s));
}

/// K0131: while a finger is down nothing turns the value to a mouse's, however long it is down (a hover and a right click arrive with it: a long press).
fn nothing_turns_a_mouse_under_a_finger() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone_start_window();
    s.advance_ms(2000);
    s.dispatch(vec![touch(TouchPhase::Started, point(px(200.), px(500.)))]);
    s.advance_ms(5000);
    let at = point(px(200.), px(500.));
    s.dispatch(vec![mouse_move(at), PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false })]);
    assert!(is_touch(&mut s), "a finger that has been down for 5 s: the hover and the right click are its own");
    assert!(at_bottom(&mut s));
    s.dispatch(vec![touch(TouchPhase::Ended, at)]);
    s.settle();
    assert!(is_touch(&mut s));
}

/// K0131: a narrow window of a machine with a touch input that has only ever had a mouse in use has its bars at the bottom too (the input in use is not what puts them there; the machine is, 2026-12-01: `narrow_touch_device.rs`).
fn a_narrow_window_with_only_a_mouse_has_the_bars_at_the_bottom() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    fresh_touch_mode();
    let mut s = Scenario::start_view();
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(false));
    s.settle();
    s.advance_ms(900);
    s.dispatch(vec![mouse_move(point(px(100.), px(100.)))]);
    s.settle();
    assert!(!is_touch(&mut s), "setup: a mouse's window");
    assert!(at_bottom(&mut s), "the bars of a narrow window are at the bottom with a mouse");
}

/// Slow swipes (about a second each, the mouse events of a finger with them) up, down, left and right on the document of a phone's window: the bars stay at the bottom (and so do the formula bar
/// of a sheet and the status bar with them, which follow them).
fn swipes_on(path: &str) {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = Scenario::open(path);
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    assert!(at_bottom(&mut s), "{path}: a phone's window has the bars at the bottom");
    for (n, (dx, dy)) in [(0.0f32, -240.0f32), (0.0, 240.0), (-160.0, 0.0), (160.0, 0.0)].into_iter().enumerate() {
        let from = point(px(200.), px(400.));
        s.dispatch(vec![touch(TouchPhase::Started, from)]);
        for i in 1..=25 {
            let t = i as f32 / 25.0;
            let at = point(px(200. + dx * t), px(400. + dy * t));
            s.advance_ms(40);
            s.dispatch(vec![touch(TouchPhase::Moved, at), mouse_move(at)]);
            assert!(at_bottom(&mut s), "{path}: swipe {n}, step {i} ({} ms): the bars are at the bottom while the finger is down", i * 40);
        }
        s.dispatch(vec![touch(TouchPhase::Ended, point(px(200. + dx), px(400. + dy)))]);
        s.settle();
        assert!(at_bottom(&mut s), "{path}: swipe {n}: and after the finger is lifted");
        for _ in 0..20 {
            s.advance_ms(16);
        }
    }
}

fn xlsx_swipes() {
    swipes_on("test/editing/xlsx-sales.xlsx");
}

fn docx_swipes() {
    swipes_on("test/editing/docx-report.docx");
}

fn pptx_swipes() {
    swipes_on("test/editing/pptx-plan.pptx");
}
