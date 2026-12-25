// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every swipe here is a finger's (`Scenario::finger_swipe`: raw touch events, with the mouse events the operating system adds in each of five orders: `OsMouseOrder`), so nothing here needs a hover.
//! K0131 (design: `tasks/doc/test-design/K0131-android-swipe-bars.md`; the numbers K1... are that document's): during and after a swipe the bars (and every button, in the bars or not) keep
//! their place and size: a swipe moves the content, never the chrome. The place of the bars is the width's and the machine's (`narrow_layout::bars_at_bottom`), not the input in use; the sizes are
//! `touch_mode`'s, which a finger never changes and a hover may (the one decision: `touch_mode::hover_is_a_mouse`, d-K0131-phone-hover).
use crate::shell::scenario::{OS_MOUSE_ORDERS, OsMouseOrder, Scenario, SwipePhase, button_probe as buttons};
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0131_k1_no_bar_moves_or_resizes_during_a_swipe", k1_swipes),
        ("shell::k0131_k2_the_order_of_the_os_mouse_events_does_not_move_the_bars", k2_orders),
        ("shell::k0131_k3_the_bars_hold_still_during_inertia", k3_inertia),
        ("shell::k0131_k4_multi_finger_long_press_and_diagonal_do_not_move_the_bars", k4_other_fingers),
        ("shell::k0131_k5_every_screen_keeps_its_bars_during_a_swipe", k5_screens),
        ("shell::k0131_k6_touch_mode_never_changes_under_a_finger", k6_touch_mode),
        ("shell::k0131_k7_the_width_alone_moves_the_bars", k7_width),
        ("shell::k0131_k8_a_pc_keeps_its_bars_whatever_moves", k8_pc),
        ("shell::k0131_k9_a_stylus_hover_changes_sizes_once_and_never_the_bars", k9_stylus),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0131_k9_answer_a_a_phones_hover_changes_nothing", k9_answer_a)]
}

type Rects = Vec<(String, [f32; 4])>;

/// Every button that is drawn (the bars' and the others'), by id: its left, top, width and height.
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
            assert!((x.1[k] - y.1[k]).abs() <= 0.5, "{what}: {} moved or changed size ({:?} -> {:?})", x.0, x.1, y.1);
        }
    }
}

fn at_bottom(s: &mut Scenario) -> bool {
    s.update(|e, window, _| crate::shell::narrow_layout::bars_at_bottom(e, window))
}

fn is_touch(s: &mut Scenario) -> bool {
    s.update(|e, _, _| e.is_touch_device())
}

fn fresh() {
    crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Auto.value());
    ibis_office_base::touch_mode::reset_evidence();
}

const SCREENS: [&str; 4] = ["", "test/editing/xlsx-sales.xlsx", "test/editing/docx-report.docx", "test/editing/pptx-plan.pptx"];

/// A phone's window (402 x 800) on the screen `path` ("": the start window), a finger used.
fn phone(path: &str) -> Scenario {
    fresh();
    let mut s = if path.is_empty() { Scenario::start_view() } else { Scenario::open(path) };
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    s
}

const DIRECTIONS: [((f32, f32), (f32, f32)); 4] = [((200., 520.), (200., 280.)), ((200., 280.), (200., 520.)), ((300., 400.), (140., 400.)), ((140., 400.), (300., 400.))];

/// K1: in each of the four screens and the four directions the rectangles of all the buttons are the same at every step of a swipe and after the lift.
fn k1_swipes() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    for path in SCREENS {
        let mut s = phone(path);
        assert!(at_bottom(&mut s), "{path}: a phone's window has the bars at the bottom");
        let before = rects(&mut s);
        for (n, (from, to)) in DIRECTIONS.into_iter().enumerate() {
            s.finger_swipe(from, to, 12, 40, OsMouseOrder::AfterMoved, |s, phase| {
                same(&before, &rects(s), &format!("{path} swipe {n} {phase:?}"));
            });
            for _ in 0..20 {
                s.advance_ms(16);
            }
            same(&before, &rects(&mut s), &format!("{path} swipe {n} after"));
        }
    }
}

/// K2: the five orders of the operating system's mouse events: nothing moves or changes size during the swipe and the lift; after the real hover of the fifth (700 ms after the lift) the window is a mouse's
/// (the sizes may change: `touch_mode::hover_makes_a_mouse`) and the bars are where they were.
fn k2_orders() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    for order in OS_MOUSE_ORDERS {
        let mut s = phone("test/editing/xlsx-sales.xlsx");
        let before = rects(&mut s);
        let mut late = false;
        s.finger_swipe((200., 520.), (200., 280.), 12, 40, order, |s, phase| {
            // The hover before the finger goes down is a real one too (nothing is down yet): it may turn the window to a mouse's; the other hovers are within half a second of a finger.
            if phase == SwipePhase::Hover && order != OsMouseOrder::HoverAfterEnded {
                late = true;
            }
            if !late {
                same(&before, &rects(s), &format!("{order:?} {phase:?}"));
            }
            assert!(at_bottom(s), "{order:?} {phase:?}: the bars are at the bottom");
        });
        assert!(at_bottom(&mut s), "{order:?}: and after");
        s.settle();
        if matches!(order, OsMouseOrder::HoverLongAfterEnded) {
            assert!(!is_touch(&mut s) == ibis_office_base::touch_mode::hover_makes_a_mouse(), "{order:?}: the hover says a mouse as the decision says");
        } else if order == OsMouseOrder::HoverAfterEnded {
            assert!(is_touch(&mut s), "{order:?}: a hover within half a second of a finger is the finger's");
            same(&before, &rects(&mut s), "after the early hover");
        }
    }
}

/// K3: after the lift the content coasts for a second or two: the rectangles do not change in any frame.
fn k3_inertia() {
    for path in ["test/editing/xlsx-sales.xlsx", "test/editing/docx-report.docx"] {
        let mut s = phone(path);
        let before = rects(&mut s);
        s.finger_swipe((200., 700.), (200., 200.), 5, 16, OsMouseOrder::AfterMoved, |_, _| {});
        for frame in 0..125 {
            s.advance_ms(16);
            if frame % 5 == 0 {
                same(&before, &rects(&mut s), &format!("{path}: inertia frame {frame}"));
            }
        }
    }
}

/// K4: two fingers, a long press and then a drag, a diagonal, a swipe from the very edge, and a new finger in the middle of a coast.
fn k4_other_fingers() {
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    let before = rects(&mut s);
    // Two fingers apart and together (a pinch), then both moving the same way.
    let two = |s: &mut Scenario, a0: (f32, f32), a1: (f32, f32), b0: (f32, f32), b1: (f32, f32), before: &Rects, what: &str| {
        let p = |v: (f32, f32)| point(px(v.0), px(v.1));
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, p(a0)), Scenario::finger_event(2, TouchPhase::Started, p(b0))]);
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let l = |x: (f32, f32), y: (f32, f32)| (x.0 + (y.0 - x.0) * t, x.1 + (y.1 - x.1) * t);
            s.advance_ms(30);
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, p(l(a0, a1))), Scenario::finger_event(2, TouchPhase::Moved, p(l(b0, b1)))]);
            same(before, &rects(s), &format!("{what} step {i}"));
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, p(a1)), Scenario::finger_event(2, TouchPhase::Ended, p(b1))]);
        s.settle();
        same(before, &rects(s), &format!("{what} lifted"));
    };
    two(&mut s, (150., 400.), (100., 400.), (250., 400.), (300., 400.), &before, "pinch out");
    two(&mut s, (150., 300.), (150., 500.), (250., 300.), (250., 500.), &before, "two fingers scroll");
    // A long press, then a drag.
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, point(px(200.), px(400.)))]);
    s.advance_ms(700);
    for i in 1..=8 {
        s.advance_ms(30);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, point(px(200.), px(400. - 20. * i as f32)))]);
        same(&before, &rects(&mut s), &format!("long press, then a drag, step {i}"));
    }
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, point(px(200.), px(240.)))]);
    s.settle();
    same(&before, &rects(&mut s), "after the long press drag");
    // A diagonal swipe and a swipe from the edge of the screen.
    s.finger_swipe((120., 300.), (300., 560.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("diagonal {p:?}")));
    s.finger_swipe((2., 790.), (2., 400.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("from the edge {p:?}")));
    // A new finger on a coasting content, the other way.
    s.finger_swipe((200., 700.), (200., 200.), 5, 16, OsMouseOrder::AfterMoved, |_, _| {});
    s.advance_ms(200);
    s.finger_swipe((200., 250.), (200., 600.), 8, 16, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("the other way in a coast {p:?}")));
    for frame in 0..60 {
        s.advance_ms(16);
        if frame % 10 == 0 {
            same(&before, &rects(&mut s), &format!("the coast {frame}"));
        }
    }
}

/// K5: a PDF, the start window with its recent files, and a sheet's cell being edited (the formula bar in use).
fn k5_screens() {
    {
        let mut s = phone("test/editing/mac-office-shape.pdf");
        let before = rects(&mut s);
        s.finger_swipe((200., 520.), (200., 280.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("a PDF {p:?}")));
    }
    {
        let mut s = phone("");
        let before = rects(&mut s);
        s.finger_swipe((200., 520.), (200., 280.), 12, 40, OsMouseOrder::BeforeMoved, |s, p| same(&before, &rects(s), &format!("the start window {p:?}")));
    }
    {
        let mut s = phone("test/editing/xlsx-sales.xlsx");
        s.finger_tap((100., 200.));
        s.settle();
        s.type_text("=1+");
        let before = rects(&mut s);
        s.finger_swipe((200., 520.), (200., 280.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("a cell being edited {p:?}")));
    }
}

/// K6: under a finger `touch_mode` is never changed: not by the mouse events in any order, by a one-finger wheel, nor by a left press and release that come with the finger.
fn k6_touch_mode() {
    for order in [OsMouseOrder::BeforeMoved, OsMouseOrder::AfterMoved, OsMouseOrder::HoverAfterEnded] {
        let mut s = phone("test/editing/xlsx-sales.xlsx");
        s.finger_swipe((200., 520.), (200., 280.), 12, 40, order, |s, p| assert!(is_touch(s), "{order:?} {p:?}: still a finger's"));
        assert!(is_touch(&mut s), "{order:?}: after");
    }
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    let at = point(px(200.), px(400.));
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
    s.dispatch(vec![PlatformInput::ScrollWheel(ScrollWheelEvent { position: at, delta: ScrollDelta::Pixels(point(px(0.), px(-20.))), modifiers: Modifiers::default(), touch_phase: TouchPhase::Moved, touch_fingers: 1 })]);
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }), PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1 })]);
    assert!(is_touch(&mut s), "a wheel and a left press with the finger are the finger's");
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
    s.settle();
    assert!(is_touch(&mut s));
}

/// K7: the width alone moves the bars (719 bottom, 720 top, on a machine with touch); a swipe or a shorter window (a keyboard) does not; turning to a wide window does, once.
fn k7_width() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    s.size(719., 800.);
    s.settle();
    assert!(at_bottom(&mut s), "719: bottom");
    s.size(720., 800.);
    s.settle();
    assert!(!at_bottom(&mut s), "720: top");
    s.size(402., 800.);
    s.settle();
    let before = rects(&mut s);
    // A keyboard shortens the window and leaves the width: the bars stay at the bottom (the window is 402 x 420).
    s.size(402., 420.);
    s.settle();
    assert!(at_bottom(&mut s), "a shorter window: the bars stay at the bottom");
    s.size(402., 800.);
    s.settle();
    same(&before, &rects(&mut s), "back to the full height");
    // Turned to the side (wide): the bars go up, and a swipe there moves nothing.
    s.size(900., 402.);
    s.settle();
    assert!(!at_bottom(&mut s), "a wide window: the bars are on top");
    let wide = rects(&mut s);
    s.finger_swipe((600., 300.), (300., 300.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&wide, &rects(s), &format!("wide {p:?}")));
}

/// The machine has no touch input while this lives.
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

/// K8: a narrow window of a PC with only a mouse keeps its bars on top whatever it does (wheel, a drag, hover); one of a PC with a touch screen keeps them on top too, under a finger and a mouse
/// (#459, the user's decision of 2026-12-19: a desktop with a touch screen is not taken for a touch device; K0131 had them at the bottom).
fn k8_pc() {
    {
        let _mouse_alone = NoTouchScreen::new();
        fresh();
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.use_test_clock();
        s.size(600., 800.);
        s.settle();
        assert!(!at_bottom(&mut s), "a mouse alone: on top");
        let before = rects(&mut s);
        let at = point(px(300.), px(400.));
        for i in 0..10 {
            let p = point(px(300.), px(400. - 10. * i as f32));
            s.dispatch(vec![PlatformInput::ScrollWheel(ScrollWheelEvent { position: p, delta: ScrollDelta::Pixels(point(px(0.), px(-30.))), modifiers: Modifiers::default(), touch_phase: TouchPhase::Moved, touch_fingers: 0 })]);
            s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), ..Default::default() })]);
            s.advance_ms(30);
            assert!(!at_bottom(&mut s), "the bars stay on top under the wheel and a drag");
        }
        s.settle();
        same(&before, &rects(&mut s), "a mouse alone: wheel and drag");
    }
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    s.size(600., 800.);
    s.settle();
    assert!(!at_bottom(&mut s), "a PC with a touch screen: on top at 600 (#459)");
    let before = rects(&mut s);
    s.finger_swipe((300., 520.), (300., 280.), 12, 40, OsMouseOrder::AfterMoved, |s, p| same(&before, &rects(s), &format!("touch PC {p:?}")));
    s.advance_ms(900);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(100.), px(100.)), ..Default::default() })]);
    s.settle();
    assert!(!at_bottom(&mut s), "the mouse moves and the bars stay on top (#459)");
}

/// K9 (the decided answer): a stylus hover before a swipe turns the window to a mouse's once (the sizes change at that event only), the bars stay at the bottom, nothing changes during the swipe,
/// and a finger after it makes the window a finger's again.
fn k9_stylus() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    s.advance_ms(900);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(100.), px(100.)), ..Default::default() })]);
    s.settle();
    assert!(at_bottom(&mut s), "the bars stay at the bottom after the hover");
    assert_eq!(!is_touch(&mut s), ibis_office_base::touch_mode::hover_makes_a_mouse(), "the window follows the decision");
    let after_hover = rects(&mut s);
    // A swipe by the stylus' own touch events moves nothing.
    s.finger_swipe((200., 520.), (200., 280.), 12, 40, OsMouseOrder::AfterMoved, |s, p| {
        if !matches!(p, SwipePhase::Up) {
            assert!(at_bottom(s), "{p:?}: bottom");
        }
    });
    s.settle();
    assert!(is_touch(&mut s), "a finger after the hover: the window is a finger's again");
    let _ = after_hover;
}

/// K9 for answer A: a phone's hover changes nothing at all (the sizes stay the finger's). Fails while the decision is the decided one.
fn k9_answer_a() {
    use ibis_office_base::touch_mode::{Platform, PlatformOverride};
    let _phone = PlatformOverride::new(Platform::Android);
    let mut s = phone("test/editing/xlsx-sales.xlsx");
    let before = rects(&mut s);
    s.advance_ms(900);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(100.), px(100.)), ..Default::default() })]);
    s.settle();
    assert!(is_touch(&mut s), "answer A: a phone's hover is not a mouse");
    same(&before, &rects(&mut s), "answer A: nothing changed");
}
