// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Do the eight numbers of the settings window's scroll feel (`momentum_settings::momentum_params`, kept in `gpui_kit::scroll_motion::MotionParams`) reach what a finger scrolls? Each number is set far from
//! its default and a number of the motion is measured, on (a) a document's page (a `Div` inside gpui-base's `ScrollBounce`, `docx-body-bounce`) and (b) an open menu (a scrolling `Div` with the stretch of
//! `div_bounce.rs`). What was found by reading and by these runs (2026-12-03):
//!
//! * The fling (gestures.rs `ScrollPhysics`, shared by every `Div`) reads `deceleration`, `fling_v_high`, `fling_cap_time`, `boost_ratio`, `boost_factor` and `release_limit`: those scenarios pass.
//! * The stretch past an end and its return do not: the page's is `gpui-base` `ScrollBounceMotion::default()` (tracking 0.55, response 524 ms) and the menu's is `div_bounce.rs` (`TRACKING` 0.55,
//!   `RESPONSE_SECONDS` 0.524), neither reads `rubber_band` or `spring_period`; `scroll_motion::ScrollMotion`, which does, has no user but its own tests. Those four scenarios are in `ignored()` until
//!   the two places read the numbers.
use crate::shell::momentum_settings;
use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use ibis_office_base::touch_mode::{self, Setting};

/// The eight numbers, by their index in `momentum_params()`.
const RUBBER: usize = 0;
const DECELERATION: usize = 1;
const V_HIGH: usize = 2;
const CAP_TIME: usize = 3;
const BOOST_RATIO: usize = 4;
const BOOST_FACTOR: usize = 5;
const SPRING: usize = 6;
const RELEASE_LIMIT: usize = 7;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::momentum_deceleration_reaches_a_page", page_deceleration),
        ("shell::momentum_deceleration_reaches_a_menu", menu_deceleration),
        ("shell::momentum_fling_speed_reaches_a_page", page_fling_speed),
        ("shell::momentum_fling_speed_reaches_a_menu", menu_fling_speed),
        ("shell::momentum_cap_time_reaches_a_page", page_cap_time),
        ("shell::momentum_cap_time_reaches_a_menu", menu_cap_time),
        ("shell::momentum_release_limit_reaches_a_page", page_release_limit),
        ("shell::momentum_release_limit_reaches_a_menu", menu_release_limit),
        ("shell::momentum_boost_factor_reaches_a_page", page_boost_factor),
        ("shell::momentum_boost_ratio_reaches_a_page", page_boost_ratio),
    ]
}

/// Known faults: the stretch's two numbers are not read where fingers scroll (see the head of this file).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::momentum_rubber_band_reaches_a_page", page_rubber_band),
        ("shell::momentum_rubber_band_reaches_a_menu", menu_rubber_band),
        ("shell::momentum_spring_period_reaches_a_page", page_spring_period),
        ("shell::momentum_spring_period_reaches_a_menu", menu_spring_period),
    ]
}

/// Puts the touch setting and the numbers back at the end of a scenario.
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        momentum_settings::reset();
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

fn touch(s: &mut Scenario, phase: TouchPhase, x: f32, y: f32) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(px(x), px(y)), predicted_position: None, force: None })]);
}

/// A thing a finger scrolls, as the scenarios see it.
trait Scrolled {
    fn scenario(&mut self) -> &mut Scenario;
    /// Where the content is now along the scroll (pixels, growing as it goes on).
    fn position(&mut self) -> f32;
    /// How far past its start it is shown now (pixels).
    fn stretch(&mut self) -> f32;
    /// Where a finger goes down (x, y) so that moving it `dy` stays inside the thing.
    fn grip(&mut self) -> (f32, f32);
}

/// A document's page (a long public document, in the middle for a fling, at the top for a stretch).
struct Page(Scenario);
impl Page {
    fn new(middle: bool) -> Self {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
        let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
        s.use_test_clock();
        s.size(402., 800.);
        s.update(|e, _, _| e.set_touch_seen(true));
        s.settle();
        if middle {
            s.update(|e, _, _| {
                let o = e.workspace_scroll.offset();
                e.workspace_scroll.set_offset(point(o.x, px(-20000.)));
            });
            s.settle();
        }
        Self(s)
    }
}
impl Scrolled for Page {
    fn scenario(&mut self) -> &mut Scenario {
        &mut self.0
    }
    fn position(&mut self) -> f32 {
        self.0.with(|e, _| -f32::from(e.workspace_scroll.offset().y))
    }
    fn stretch(&mut self) -> f32 {
        self.0.with(|e, _| e.overscroll_y.get())
    }
    fn grip(&mut self) -> (f32, f32) {
        (200., 650.)
    }
}

/// The open Insert menu of a sheet in a window low enough to cut it (its scroll is the popup's own `Div`).
struct Menu(Scenario, #[allow(dead_code)] probe::Probe);
impl Menu {
    fn new() -> Self {
        use crate::shell::chrome::MenuId;
        let probe = probe::Probe::new();
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        // (Low, so that the menu is cut a lot: it scrolls about 500 px, room for a fling to show.)
        s.size(402., 250.);
        s.use_test_clock();
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            cx.notify();
        });
        s.settle();
        let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Insert).expect("the Insert menu"));
        s.hover((0., 0.));
        s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
        s.settle();
        probe::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        Self(s, probe)
    }
}
impl Scrolled for Menu {
    fn scenario(&mut self) -> &mut Scenario {
        &mut self.0
    }
    fn position(&mut self) -> f32 {
        self.0.with(|e, _| e.open_menu.as_ref().map_or(0., |m| m.scrolled_px()))
    }
    fn stretch(&mut self) -> f32 {
        self.0.with(|e, _| e.open_menu.as_ref().map_or(0., |m| m.stretch_px()))
    }
    fn grip(&mut self) -> (f32, f32) {
        let b = probe::bounds("submenu-popup").expect("the open menu's popup");
        (f32::from(b.center().x) - 30., f32::from(b.center().y))
    }
}

/// What a lift left: the content's place at the lift and what it did after (distances in pixels from the lift, at 32, 96 and 304 ms; where it stopped and when).
#[derive(Debug)]
struct Lift {
    at_32: f32,
    at_96: f32,
    at_304: f32,
    rest: f32,
    rest_ms: u32,
}

/// A finger at `speed` px/s along the scroll (`up`: the content goes on, the finger goes up) for about `ms` (at least 24), let go. Returns what the content did after it.
fn flick(t: &mut impl Scrolled, speed: f32, up: bool) -> Lift {
    let (x, y0) = t.grip();
    let ms = ((300.0 / speed * 1000.0).max(24.0) / 8.0).ceil() as u32 * 8;
    let sign = if up { -1.0 } else { 1.0 };
    let s = t.scenario();
    touch(s, TouchPhase::Started, x, y0);
    for step in 1..=ms / 8 {
        s.advance_ms(8);
        touch(s, TouchPhase::Moved, x, y0 + sign * speed * (8 * step) as f32 / 1000.0);
    }
    touch(s, TouchPhase::Ended, x, y0 + sign * speed * ms as f32 / 1000.0);
    let lift = t.position();
    let mut frames = 0u32;
    let (mut a32, mut a96, mut a304) = (0., 0., 0.);
    let (mut last, mut idle, mut rest_ms) = (lift, 0, 0);
    for _ in 0..(8000 / 16) {
        t.scenario().advance_ms(16);
        frames += 1;
        let now = t.position();
        match frames {
            2 => a32 = now - lift,
            6 => a96 = now - lift,
            19 => a304 = now - lift,
            _ => {}
        }
        idle = if (now - last).abs() < 0.01 { idle + 1 } else { 0 };
        if idle == 0 {
            rest_ms = frames * 16;
        }
        last = now;
        if idle > 5 && frames > 19 {
            break;
        }
    }
    Lift { at_32: a32, at_96: a96, at_304: a304, rest: last - lift, rest_ms }
}

fn differ(what: &str, a: f32, b: f32, least_ratio: f32) {
    let (low, high) = (a.abs().min(b.abs()), a.abs().max(b.abs()));
    assert!(high > 1.0 && low < high / least_ratio, "{what}: {a:.1} with the one number and {b:.1} with the other: the number does not reach it (a ratio of {least_ratio} was wanted)");
}

/// The deceleration: a flick of 3000 px/s coasts to a place; with the deceleration per ms of 0.99 (steeper) it stops sooner than with 0.9998.
fn deceleration<T: Scrolled>(make: fn() -> T, speed: f32) {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(DECELERATION, value);
        let mut t = make();
        let lift = flick(&mut t, speed, true);
        eprintln!("deceleration {value}: {lift:?}");
        lift
    };
    let (steep, long) = (measure(0.99), measure(0.9998));
    differ("how far it coasts", steep.rest, long.rest, 1.5);
}

fn page_deceleration() {
    deceleration(|| Page::new(true), 3000.);
}
fn menu_deceleration() {
    deceleration(Menu::new, 700.);
}

/// The fling speed's ceiling: a release at 6000 px/s is slowed to the ceiling within the cap time; the ceiling 1000 and 8000 give different first 100 ms.
fn fling_speed<T: Scrolled>(make: fn() -> T, speed: f32) {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(V_HIGH, value);
        let mut t = make();
        let lift = flick(&mut t, speed, true);
        eprintln!("fling speed ceiling {value}: {lift:?}");
        lift
    };
    let (low, high) = (measure(1000.), measure(8000.));
    differ("how far in the first 100 ms", low.at_96, high.at_96, 1.3);
}
fn page_fling_speed() {
    fling_speed(|| Page::new(true), 6000.);
}
fn menu_fling_speed() {
    fling_speed(Menu::new, 2500.);
}

/// The time the speed takes to fall to the ceiling: a short time and a long one give different first 100 ms for a release far over it.
fn cap_time<T: Scrolled>(make: fn() -> T, speed: f32, v_high: Option<f32>) {
    let _restore = Restore;
    let measure = |value: f32| {
        if let Some(v) = v_high {
            momentum_settings::set(V_HIGH, v);
        }
        momentum_settings::set(CAP_TIME, value);
        let mut t = make();
        let lift = flick(&mut t, speed, true);
        eprintln!("cap time {value}: {lift:?}");
        lift
    };
    let (short, long) = (measure(0.05), measure(1.0));
    differ("how far in the first 100 ms", short.at_96, long.at_96, 1.1);
}
fn page_cap_time() {
    cap_time(|| Page::new(true), 9000., None);
}
fn menu_cap_time() {
    cap_time(Menu::new, 3000., Some(1000.));
}

/// How many times the ceiling a finger's own speed is let count: with 1.0 a release far over the ceiling starts at the ceiling, with 3.0 at three times it.
fn release_limit<T: Scrolled>(make: fn() -> T, speed: f32, v_high: Option<f32>) {
    let _restore = Restore;
    let measure = |value: f32| {
        if let Some(v) = v_high {
            momentum_settings::set(V_HIGH, v);
        }
        momentum_settings::set(RELEASE_LIMIT, value);
        let mut t = make();
        let lift = flick(&mut t, speed, true);
        eprintln!("release limit {value}: {lift:?}");
        lift
    };
    let (one, three) = (measure(1.0), measure(3.0));
    differ("how far in the first 32 ms", one.at_32, three.at_32, 1.3);
}
fn page_release_limit() {
    release_limit(|| Page::new(true), 14000., None);
}
fn menu_release_limit() {
    release_limit(Menu::new, 4000., Some(1000.));
}

/// A second flick on content that is still going (the boost): the factor of the higher ceiling, 1.0 (none) and 4.0, gives a different second fling.
fn page_boost_factor() {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(BOOST_FACTOR, value);
        let mut t = Page::new(true);
        // The first flick, let go far over the ceiling; 200 ms later, while the content still goes at about the ceiling, the second.
        flick_for(&mut t, 12000., 200);
        let lift = second_flick(&mut t, 0);
        eprintln!("boost factor {value}: {lift:?}");
        lift
    };
    let (none, strong) = (measure(1.0), measure(4.0));
    differ("how far the second fling goes", none.rest, strong.rest, 1.3);
}

/// The speed the content must still have for the next flick to be boosted: with 0.3 a content that went on for 230 ms (about 0.4 of the ceiling by then, at the deceleration of 0.996, K0153 item 4) is caught fast enough, with 1.0 it is not.
fn page_boost_ratio() {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(BOOST_RATIO, value);
        let mut t = Page::new(true);
        flick_for(&mut t, 12000., 230);
        let lift = second_flick(&mut t, 0);
        eprintln!("boost ratio {value}: {lift:?}");
        lift
    };
    let (easy, hard) = (measure(0.3), measure(1.0));
    differ("how far the second fling goes", easy.rest, hard.rest, 1.3);
}

/// A flick (let go at `speed`) and then the content goes on for `ms` more, without waiting for it to stop.
fn flick_for(t: &mut impl Scrolled, speed: f32, ms: u32) {
    let (x, y0) = t.grip();
    let steps = ((300.0 / speed * 1000.0).max(24.0) / 8.0).ceil() as u32;
    let s = t.scenario();
    touch(s, TouchPhase::Started, x, y0);
    for step in 1..=steps {
        s.advance_ms(8);
        touch(s, TouchPhase::Moved, x, y0 - speed * (8 * step) as f32 / 1000.0);
    }
    touch(s, TouchPhase::Ended, x, y0 - speed * (8 * steps) as f32 / 1000.0);
    for _ in 0..(ms / 16) {
        s.advance_ms(16);
    }
}

/// A flick of 12000 px/s `wait_ms` after the last lift (the content is still going), and what it did.
fn second_flick(t: &mut impl Scrolled, wait_ms: u64) -> Lift {
    let steps = wait_ms / 16;
    for _ in 0..steps {
        t.scenario().advance_ms(16);
    }
    flick(t, 12000., true)
}

/// The rubber band: a pull of 300 px past the top, the finger still down: the page and the menu show a fraction of it that the coefficient says (0.55: about 0.43 for the page; 0.1: about a tenth).
fn rubber_band<T: Scrolled>(make: fn() -> T, grip: fn(&mut T) -> (f32, f32)) {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(RUBBER, value);
        let mut t = make();
        let (x, y0) = grip(&mut t);
        let s = t.scenario();
        touch(s, TouchPhase::Started, x, y0);
        for step in 1..=10 {
            s.advance_ms(16);
            touch(s, TouchPhase::Moved, x, y0 + 30. * step as f32);
        }
        s.advance_ms(16);
        s.settle();
        let shown = t.stretch();
        let s = t.scenario();
        touch(s, TouchPhase::Ended, x, y0 + 300.);
        eprintln!("rubber band {value}: a pull of 300 shows {shown:.1}");
        shown
    };
    let (normal, small) = (measure(0.55), measure(0.1));
    assert!(normal > 20.0, "setup: it stretches ({normal})");
    assert!(small < 0.5 * normal, "a rubber band of 0.1 shows {small}, as much as 0.55's {normal}: the number does not reach it");
}
fn page_rubber_band() {
    rubber_band(|| Page::new(false), |t| t.grip());
}
fn menu_rubber_band() {
    rubber_band(Menu::new, |t| t.grip());
}

/// The return spring: after a pull of 300 px is let go, the time the stretch takes to fall under a pixel is short with a period of 0.1 s and long with 1.5 s.
fn spring_period<T: Scrolled>(make: fn() -> T) {
    let _restore = Restore;
    let measure = |value: f32| {
        momentum_settings::set(SPRING, value);
        let mut t = make();
        let (x, y0) = t.grip();
        let s = t.scenario();
        touch(s, TouchPhase::Started, x, y0);
        for step in 1..=10 {
            s.advance_ms(16);
            touch(s, TouchPhase::Moved, x, y0 + 30. * step as f32);
        }
        s.advance_ms(16);
        touch(s, TouchPhase::Ended, x, y0 + 300.);
        let mut ms = 0u32;
        while t.stretch() > 1.0 && ms < 6000 {
            t.scenario().advance_ms(16);
            ms += 16;
        }
        eprintln!("spring period {value}: back in {ms} ms");
        ms as f32
    };
    let (quick, slow) = (measure(0.1), measure(1.5));
    differ("the time the return takes", quick, slow, 2.0);
}
fn page_spring_period() {
    spring_period(|| Page::new(false));
}
fn menu_spring_period() {
    spring_period(Menu::new);
}
