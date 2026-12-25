// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The nine items of `tasks/doc/requests/2026-12-01-mobile-touch-batch2.md` (design: `tasks/doc/test-design/mobile-touch-batch2.md`, B2-xx). Item 3 (the temporary tuning numbers of the
//! coasting and the bounce in the settings window) is here; the other items add their tests as they are made.
#[cfg(feature = "momentum-tuning")]
use crate::shell::momentum_settings::{self, momentum_params};
use gpui_kit::scroll_motion::{FlingBoost, MotionParams, ScrollMotion, capped_coast_at, motion_params, set_motion_params};
#[cfg(feature = "momentum-tuning")]
use gpui_kit::scroll_motion::rubber_band;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    #[cfg_attr(not(feature = "momentum-tuning"), allow(unused_mut))]
    let mut v: Vec<(&'static str, fn())> = vec![
        ("shell::b2_02_a_release_faster_than_the_ceiling_starts_at_1_2_times_it", release_speed),
        ("shell::b2_02_the_bounce_at_an_end_is_the_same_for_every_faster_release_and_comes_back_soon", bounce_is_bounded),
        ("shell::b2_02_a_boosted_fling_is_cut_to_1_2_times_its_ceiling", boosted_release),
        ("shell::b2_04_a_menu_opens_at_its_first_line_and_stays", menu_opens_at_the_top),
        ("shell::b2_04_a_pointer_resting_on_the_down_row_does_not_scroll_a_menu_with_fingers", menu_does_not_scroll_under_a_resting_pointer),
        ("shell::b2_04_a_button_tapped_by_a_finger_is_not_hover_coloured_and_a_mouse_move_after_it_is", button_is_not_hovered_after_a_finger),
        ("shell::b2_05_the_lines_of_a_menu_are_36_high_with_fingers", menu_lines_36),
        ("pptx::b2_07_the_status_bars_page_buttons_are_the_toolbars_buttons_size_and_distance", status_page_buttons),
        ("shell::b2_09_the_title_rows_buttons_are_squares_alike_apart_and_never_cut", title_row_buttons),
        ("shell::b2_06_01_03_the_bands_of_the_safe_area", safe_area_bands_pure),
        ("shell::b2_06_02_04_05_the_safe_area_is_painted_in_the_title_rows_colour", safe_area_painted),
        ("shell::b2_01_01_02_the_narrow_start_window_has_no_request_and_no_menu_bar", start_no_request_no_bar),
        ("shell::b2_01_03_to_08_the_narrow_start_window_order_and_sizes", start_order_and_sizes),
        ("shell::b2_01_09_to_12_the_narrow_start_window_does_not_scroll_and_has_no_state", start_no_scroll),
        ("shell::b2_08_01_02_04_every_button_answers_a_touch_down_and_a_scroll_takes_it_back", press_every_button),
        ("shell::b2_08_05_a_cancelled_touch_takes_the_press_back", press_cancelled),
        ("shell::b2_08_07_a_finger_shows_the_hover_on_a_menu_row", press_menu_rows),
        ("shell::b2_08_06_a_disabled_button_does_not_answer", press_disabled),
        ("shell::b2_08_08_a_second_finger_takes_the_press_back_and_a_long_hold_keeps_it", press_two_fingers_and_hold),
        ("shell::b2_02_09_a_page_does_not_fly_further_for_a_faster_release", fling_cap_on_a_page),
        ("shell::b2_01_13_the_narrow_start_window_is_the_same_in_ja_and_en_and_long_names_are_cut", start_languages),
        ("shell::b2_06_06_the_start_windows_safe_area_is_the_title_rows_colour", start_window_band),
        ("shell::b2_08_tooltip_no_tooltip_for_a_finger", tooltip_for_finger),
        ("shell::b2_09_02_03_the_groups_are_fixed_and_the_name_has_what_is_left", groups_fixed_name_the_rest),
        ("shell::b2_09_07_the_name_room_is_worked_out_in_one_place", one_place_for_the_name_room),
        ("shell::b2_09_r_a_mouses_title_row_is_what_it_was", mouse_title_row),
    ];
    #[cfg(feature = "momentum-tuning")]
    v.extend([
        ("shell::b2_03_defaults_are_the_physics_there_was_and_each_is_in_its_range", defaults as fn()),
        ("shell::b2_03_each_parameter_changes_the_physics", each_changes_the_physics as fn()),
        ("shell::b2_03_a_value_out_of_range_or_not_a_number_is_put_inside_or_refused", out_of_range as fn()),
        ("shell::b2_03_a_value_is_saved_applied_at_once_and_reset_goes_back", saved_applied_reset as fn()),
        ("shell::b2_03_the_settings_window_has_a_row_for_each_parameter_and_a_reset", settings_window as fn()),
        ("shell::b2_03_07_a_number_typed_in_the_settings_window_stays_by_enter_by_close_and_by_another_field", typed_numbers_stay as fn()),
    ]);
    v
}

/// The numbers the physics gives for a fixed fling and a fixed pull, to see that a parameter changes it.
#[cfg(feature = "momentum-tuning")]
fn feel() -> [f32; 6] {
    let (coast, _) = capped_coast_at(0., 3000., motion_params().fling_v_high, 0.5);
    let (fast, _) = capped_coast_at(0., 9000., motion_params().fling_v_high, 0.5);
    let pull = rubber_band(200., 800.);
    // The time a pull of 100 px past the start takes to come back, from a motion at rest.
    let mut m = ScrollMotion::new(0., 1000., 800.);
    m.drag(-100.);
    m.release(0.);
    let mut seconds = 0.;
    while m.is_moving() && seconds < 5. {
        m.tick(std::time::Duration::from_millis(10));
        seconds += 0.01;
    }
    // The ceiling of a fling let go at 9000 on content that was moving at 3500 when the finger came down (armed or not by the boost's ratio; the factor makes it higher).
    let mut boost = FlingBoost::default();
    boost.touch_down(3500.);
    let ceiling = boost.ceiling_for_release(9000.);
    [coast + fast, pull, seconds, m.offset(), ceiling, motion_params().fling_v_high]
}

/// A tuned scenario leaves the numbers as they were found.
struct Restore(MotionParams);
impl Drop for Restore {
    fn drop(&mut self) {
        reset_numbers();
        set_motion_params(self.0);
    }
}

/// The numbers of the scroll feel back to the defaults (a tuning build: and what it saved removed).
fn reset_numbers() {
    #[cfg(feature = "momentum-tuning")]
    momentum_settings::reset();
    #[cfg(not(feature = "momentum-tuning"))]
    set_motion_params(MotionParams::DEFAULT);
}

#[cfg(feature = "momentum-tuning")]
fn defaults() {
    let _restore = Restore(motion_params());
    momentum_settings::reset();
    assert_eq!(motion_params(), MotionParams::DEFAULT, "with nothing saved the scroll feel is the defaults (the constants it had)");
    for (i, p) in momentum_params().iter().enumerate() {
        assert!(p.min < p.max && p.default >= p.min && p.default <= p.max, "{}: the default is in its range", p.name);
        assert_eq!((p.min, p.max), MotionParams::RANGES[i], "{}: the range is the physics'", p.name);
        assert!((momentum_settings::value(i) - p.default).abs() < 1e-6, "{}: the value now is the default", p.name);
    }
    assert_eq!(momentum_params().len(), MotionParams::RANGES.len());
}

#[cfg(feature = "momentum-tuning")]
fn each_changes_the_physics() {
    let _restore = Restore(motion_params());
    for (i, p) in momentum_params().iter().enumerate() {
        momentum_settings::reset();
        momentum_settings::set(i, p.min);
        let low = feel();
        momentum_settings::set(i, p.max);
        let high = feel();
        let changed = low.iter().zip(&high).any(|(a, b)| (a - b).abs() > 0.01 * a.abs().max(b.abs()).max(1e-3));
        assert!(changed, "{}: the least and the most give the same feel {low:?} {high:?} (a row that does nothing)", p.name);
    }
}

#[cfg(feature = "momentum-tuning")]
fn out_of_range() {
    let _restore = Restore(motion_params());
    for (i, p) in momentum_params().iter().enumerate() {
        momentum_settings::reset();
        momentum_settings::set(i, p.max * 10.);
        assert!((momentum_settings::value(i) - p.max).abs() < 1e-6, "{}: too big goes to the most", p.name);
        momentum_settings::set(i, -p.max);
        assert!((momentum_settings::value(i) - p.min).abs() < 1e-6, "{}: negative goes to the least", p.name);
        let before = momentum_settings::value(i);
        momentum_settings::set(i, f32::NAN);
        momentum_settings::set(i, f32::INFINITY);
        assert_eq!(momentum_settings::value(i), before, "{}: not a number changes nothing", p.name);
        assert!(feel().iter().all(|v| v.is_finite()), "{}: the physics stays finite", p.name);
    }
    // A saved value that is not a number is the default.
    momentum_settings::reset();
    crate::shell::settings::set("app.momentum.fling-speed", "fast");
    assert_eq!(momentum_settings::from_settings(), MotionParams::DEFAULT);
}

#[cfg(feature = "momentum-tuning")]
fn saved_applied_reset() {
    let _restore = Restore(motion_params());
    momentum_settings::reset();
    let before = feel();
    momentum_settings::set(2, 6000.);
    assert_eq!(motion_params().fling_v_high, 6000., "applied at once");
    assert_ne!(feel(), before, "the next fling moves differently");
    assert_eq!(momentum_settings::from_settings().fling_v_high, 6000., "kept in the settings (a new run reads it)");
    set_motion_params(MotionParams::DEFAULT);
    momentum_settings::apply();
    assert_eq!(motion_params().fling_v_high, 6000., "applied again from the settings");
    momentum_settings::reset();
    assert_eq!(motion_params(), MotionParams::DEFAULT, "reset: the defaults");
    assert!(crate::shell::settings::get("app.momentum.fling-speed").is_none(), "and nothing is kept");
}

/// B2-03-01 (a source rule: the rows are made by the shared parts, one for each entry of `momentum_params`, and there is a reset).
#[cfg(feature = "momentum-tuning")]
fn settings_window() {
    let source = include_str!("../../../../ibis-office-shell/src/settings_dialog.rs");
    let section = &source[source.find("fn settings_momentum").expect("the section")..];
    let section = &section[..section.find("\n    /// スプレッドシート").expect("its end")];
    assert!(section.contains("for (index, p) in crate::momentum_settings::momentum_params()"), "a row for each parameter of the one list");
    // Since K0148 item 17 the number field is `settings_number` (the shared number field on a settings binding).
    assert!(section.contains("control_row(") && section.contains("settings_number("), "made of the shared row and number field");
    assert!(section.contains("settings-momentum-reset") && section.contains("momentum_settings::reset()"), "a reset");
    assert!(source.contains("self.settings_momentum(cx)"), "the General page shows the section");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Items 4 and 5: a menu opens with its first line in view (scroll 0) and does not move by itself; its lines are 36 high with fingers (the mouse's, 26, and the menu bar's 40 are what they were).

use crate::shell::chrome::MenuId;
use crate::shell::scenario::Scenario;
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};

fn open_insert(width: f32, height: f32, touch_on: bool) -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(width, height);
    s.update(move |e, _, cx| {
        e.set_touch_seen(touch_on);
        cx.notify();
    });
    s.settle();
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(id, _)| *id == MenuId::Insert).unwrap());
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s
}

fn menu_scroll(s: &mut Scenario) -> (f32, f32) {
    s.update(|e, window, _| {
        let m = e.open_menu.as_ref().expect("the menu is open");
        (m.scrolled_px(), m.stretch_px()).into_pair(m.max_scrolled_px(window))
    })
}
trait IntoPair {
    fn into_pair(self, max: f32) -> (f32, f32);
}
impl IntoPair for (f32, f32) {
    /// (scroll less the stretch: where the lines are drawn, the most it can scroll).
    fn into_pair(self, max: f32) -> (f32, f32) {
        (self.0 - self.1, max)
    }
}

/// A finger's tap at `at`: down, a moment, up (the clock moves).
fn tap(s: &mut Scenario, at: gpui_kit::Point<gpui_kit::Pixels>) {
    for (phase, wait) in [(TouchPhase::Started, 40), (TouchPhase::Ended, 16)] {
        s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })]);
        s.advance_ms(wait);
    }
}

/// B2-04-02: a menu opened by a finger's tap on the menu bar (the bars at the bottom of a narrow window: the menu rises from the bar, where the finger was) does not scroll by itself under the
/// pointer the finger left; with a mouse the ▼ still scrolls the menu on by hover; after a finger a real mouse move hovers again.
fn menu_does_not_scroll_under_a_resting_pointer() {
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(402., 480.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    let button = crate::shell::scenario::button_probe::bounds("menu-button-menu.insert").expect("the Insert menu's button");
    tap(&mut s, button.center());
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "the finger's tap opened the menu");
    for _ in 0..60 {
        s.advance_ms(16);
    }
    let (at, max) = menu_scroll(&mut s);
    assert!(max > 1., "setup: the menu is cut ({max})");
    assert!(at.abs() <= 0.5, "the menu did not scroll by itself under the pointer the finger left ({at})");
    // (K0148 item 9: a menu with fingers has no ▼ row any more, so nothing under the finger's last place can scroll it; the mouse's ▼ is B3-09-07, and the hover after a finger is the next test.)
    assert!(crate::shell::scenario::button_probe::bounds("menu-scroll-down").is_none(), "no ▼ row with fingers (K0148 item 9)");
}

/// B2-04 (the common fix): a button a finger tapped does not keep the hover colour; a mouse over it has it; the first mouse move after a finger is hovering again.
fn button_is_not_hovered_after_a_finger() {
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let hovered = crate::shell::scenario::button_probe::hovered;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let id = "menu-button-menu.help";
    let b = crate::shell::scenario::button_probe::bounds(id).expect("the Help menu's button");
    let at = (f32::from(b.center().x), f32::from(b.center().y));
    let frame = |s: &mut Scenario| {
        s.update(|_, _, cx| cx.notify());
        s.settle();
    };
    s.hover((600., 400.));
    frame(&mut s);
    assert_eq!(hovered(id), Some(false), "a mouse elsewhere: not hovered");
    s.hover(at);
    frame(&mut s);
    assert_eq!(hovered(id), Some(true), "setup: a mouse over the button: hovered");
    s.hover((600., 400.));
    frame(&mut s);
    // A finger taps it (the menu opens) and again (it closes): the pointer is left on the button, and nothing is hovered.
    tap(&mut s, b.center());
    s.settle();
    tap(&mut s, b.center());
    s.settle();
    frame(&mut s);
    assert!(s.with(|e, _| e.open_menu.is_none()), "setup: the second tap closed the menu");
    assert_eq!(hovered(id), Some(false), "after a finger's tap the button is not hovered");
    // A tool bar's button, a menu's line and the title row's too: nothing is hovered after a finger, wherever the finger was.
    s.hover(at);
    frame(&mut s);
    assert_eq!(hovered(id), Some(true), "a mouse move after the finger: hovered again");
}

/// B2-04-01 (a cut menu opens with its first line in view, at scroll 0, from the first frame) and -02 (it does not move by itself afterwards: a scroll or a bounce of a frame is found).
fn menu_opens_at_the_top() {
    let mut s = open_insert(402., 480., true);
    // The first frame: before anything has been settled.
    let (first, _) = menu_scroll(&mut s);
    assert!(first.abs() <= 0.5, "the menu opens at its first line (scroll {first})");
    let mut seen = vec![first];
    let mut max_cut = 0.;
    for _ in 0..60 {
        s.advance_ms(16);
        let (at, max) = menu_scroll(&mut s);
        max_cut = f32::max(max_cut, max);
        seen.push(at);
    }
    assert!(max_cut > 1., "setup: the Insert menu is cut at 402x480 ({max_cut})");
    let worst = seen.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    assert!(worst <= 0.5, "the menu does not scroll or bounce by itself: {seen:?}");
    // Scrolled and closed, it opens at the first line again, also after another menu.
    s.update(|e, window, cx| {
        if let Some(m) = e.open_menu.as_ref() {
            m.scroll_by_for_scenarios(200.);
        }
        e.close_menu(cx);
        let _ = window;
    });
    s.settle();
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(id, _)| *id == MenuId::Insert).unwrap());
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    let (again, _) = menu_scroll(&mut s);
    assert!(again.abs() <= 0.5, "opened again: the first line ({again})");
}

/// B2-05-01: with fingers every line of a menu is 36 high; the menu bar's row is 40 (K0153 item 2), and with a mouse the line is 26.
fn menu_lines_36() {
    use ibis_office_base::touch_mode::{self, Setting};
    let _restore = TouchAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    assert_eq!(crate::shell::menu_bar::item_row(), 36.0, "a line of a menu with fingers");
    assert_eq!(crate::shell::menu_bar::menu_bar_height(), 40.0, "the menu bar's row with fingers is 40 (K0153 item 2; K0148 had 36)");
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    assert_eq!(crate::shell::menu_bar::item_row(), 26.0, "a line of a menu with a mouse is what it was");
}

struct TouchAuto;
impl Drop for TouchAuto {
    fn drop(&mut self) {
        use ibis_office_base::touch_mode::{self, Setting};
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 2: a finger let go faster than the ceiling of the fling (V_HIGH, 4000; twice it when boosted) has its speed cut to 1.2 times the ceiling; the bounce at an end is then bounded.
// Decided (design, section 5): the ceiling the 1.2 is of is the fling's own (boosted: 8000, so 9600); BOUNCE_MAX = 40% of the length of the axis, BOUNCE_BACK_MAX = 1.5 s.

const V_HIGH: f32 = 4000.0;
const BOUNCE_MAX: f32 = 0.4;
const BOUNCE_BACK_MAX: f32 = 1.5;

fn speed_at_start(v: f32, ceiling: f32) -> f32 {
    capped_coast_at(0., v, ceiling, 0.).1
}

/// B2-02-01, -02, -03.
fn release_speed() {
    let _restore = Restore(motion_params());
    reset_numbers();
    for factor in [0.5, 0.9, 1.0] {
        let v = factor * V_HIGH;
        assert!((speed_at_start(v, V_HIGH) - v).abs() <= 0.001 * v, "{factor} x V_HIGH: no change");
        assert!((speed_at_start(-v, V_HIGH) + v).abs() <= 0.001 * v, "{factor} x V_HIGH, upwards");
    }
    for factor in [1.01, 1.2, 1.5, 3., 10., 100.] {
        let v = factor * V_HIGH;
        let want = 1.2 * V_HIGH;
        assert!((speed_at_start(v, V_HIGH) - want).abs() <= 0.001 * want, "{factor} x V_HIGH starts at {} (not {want})", speed_at_start(v, V_HIGH));
        assert!((speed_at_start(-v, V_HIGH) + want).abs() <= 0.001 * want, "{factor} x V_HIGH upwards keeps its sign and size");
    }
}

/// How far a content let go at `speed` into an end goes past it, and the time it takes to rest: `at_start` the top end (offset 0) or the far one.
fn bounce(speed: f32, at_start: bool, ceiling: f32) -> (f32, f32, Vec<f32>) {
    let extent = 800.;
    let max = 2000.;
    let mut m = ScrollMotion::new(if at_start { 0. } else { max }, max, extent);
    m.drag(0.);
    m.release_capped(if at_start { -speed } else { speed }, ceiling);
    let mut over = 0.0f32;
    let mut seconds = 0.;
    let mut past = Vec::new();
    while m.is_moving() && seconds < 10. {
        m.tick(std::time::Duration::from_millis(5));
        seconds += 0.005;
        let beyond = if at_start { -m.offset() } else { m.offset() - max };
        over = over.max(beyond);
        past.push(beyond);
    }
    (over, seconds, past)
}

/// B2-02-04, -05, -06: at both ends, the most it goes out and the time back are bounded, the same for every release over the limit, and the return neither oscillates nor lingers.
fn bounce_is_bounded() {
    let _restore = Restore(motion_params());
    reset_numbers();
    for at_start in [true, false] {
        let (a, ta, _) = bounce(1.2 * V_HIGH, at_start, V_HIGH);
        let (b, tb, past) = bounce(10. * V_HIGH, at_start, V_HIGH);
        assert!(a > 5., "setup: it goes out ({a})");
        assert!(b <= BOUNCE_MAX * 800., "at the {} end: the most it goes out {b} is at most {} (40% of 800)", if at_start { "top" } else { "far" }, BOUNCE_MAX * 800.);
        assert!(tb <= BOUNCE_BACK_MAX, "the time back {tb} s is at most {BOUNCE_BACK_MAX}");
        assert!((a - b).abs() <= 0.01 * a && (ta - tb).abs() <= 0.01 * ta, "1.2 x and 10 x V_HIGH go out alike: {a} {b}, {ta} {tb}");
        // After the peak it only comes back: it never goes more than a pixel the other way.
        let peak = past.iter().cloned().fold(f32::MIN, f32::max);
        let at = past.iter().position(|v| *v == peak).unwrap();
        assert!(past[at..].windows(2).all(|w| w[1] <= w[0] + 0.01), "after the peak the way back is steady");
        assert!(past.iter().all(|v| *v >= -1.0), "it does not swing to the other side");
    }
}

/// B2-02-07: a fling that began on content already moving fast is let the boosted ceiling (8000), and cut to 1.2 times it (9600); it is 4800 again once it has stopped.
fn boosted_release() {
    let _restore = Restore(motion_params());
    reset_numbers();
    let mut boost = FlingBoost::default();
    boost.touch_down(3500.);
    let ceiling = boost.ceiling_for_release(20000.);
    assert_eq!(ceiling, 2. * V_HIGH, "boosted");
    assert!((speed_at_start(20000., ceiling) - 1.2 * ceiling).abs() <= 1.0, "cut to 1.2 x the boosted ceiling: {}", speed_at_start(20000., ceiling));
    boost.stopped();
    boost.touch_down(0.);
    assert_eq!(boost.ceiling_for_release(20000.), V_HIGH, "not boosted any more");
    assert!((speed_at_start(20000., V_HIGH) - 1.2 * V_HIGH).abs() <= 1.0, "4800 again");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 7: the status bar's ＜ ＞ (a presentation with fingers) are as wide as the toolbar's buttons and as far apart as they are. Item 9: the title row's buttons are squares the height of the row, as far apart
// alike, and never cut or lying over each other (the ▾ of the file's menu leaves where there is no room for it); the name takes what is left.

fn bounds_of(id: &str) -> Option<(f32, f32, f32, f32)> {
    crate::shell::scenario::button_probe::bounds(id).map(|b| (f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height)))
}

fn touch_scenario(path: &str, width: f32) -> Scenario {
    use ibis_office_base::touch_mode::{self, Setting};
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open(path);
    s.size(width, 800.);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// B2-07-01, -02, -03, -04: a presentation's ＜ ＞ with fingers.
fn status_page_buttons() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    for width in [402., 719.] {
        let s = touch_scenario("test/editing/pptx-plan.pptx", width);
        let (prev, next) = (bounds_of("status-page-prev").expect("＜"), bounds_of("status-page-next").expect("＞"));
        let toolbar_button = ibis_office_shell::chrome::button_height();
        assert!((prev.2 - toolbar_button).abs() <= 0.5 && (next.2 - toolbar_button).abs() <= 0.5, "B2-07-01 {width}: as wide as the toolbar's buttons ({toolbar_button}): {} {}", prev.2, next.2);
        let gap = next.0 - (prev.0 + prev.2);
        assert!((gap - ibis_office_shell::chrome::TOOLBAR_BUTTON_GAP).abs() <= 0.5, "B2-07-02 {width}: as far apart as the toolbar's buttons: {gap}");
        let row = ibis_office_base::touch_mode::control_size(26.);
        assert!(prev.3 <= row + 0.5 && next.3 <= row + 0.5, "B2-07-03 {width}: no taller than the status bar's row ({row}): {} {}", prev.3, next.3);
        let page = bounds_of("status-page").expect("the page number");
        assert!(next.0 + next.2 <= page.0 + 0.5, "B2-07-04 {width}: the page number is after them");
        drop(s);
    }
}

/// B2-09-04, -05, -06: every button of the title row is a square the height of the row, they are as far apart alike, none is cut by the window or lies over another.
fn title_row_buttons() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let ids = ["undo", "redo", "ai-assistant", "title-draw", "show-comments", "outline", "thumbnails-pane", "notes-pane", "sidebar"];
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        // (hindi-clipping-and-narrow-title N1: the phones' widths 320, 360, 390, 414 beside the old 402 and the 719 below the narrow layout's border.)
        for width in [320., 360., 390., 402., 414., 719.] {
            // A Mac's title row starts 78 px in (the traffic lights): 320 cannot hold the buttons of a document there (the other platforms' 14 can: 320 is run on them).
            if width < 402. && cfg!(target_os = "macos") {
                continue;
            }
            let s = touch_scenario(path, width);
            let mut found: Vec<(f32, &str, (f32, f32, f32, f32))> = ids.iter().filter_map(|id| bounds_of(id).filter(|b| b.1 < 20.).map(|b| (b.0, *id, b))).collect();
            found.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            assert!(found.len() >= 4, "{path} {width}: the buttons were read ({})", found.len());
            let row = found[0].2 .3;
            for (_, id, b) in &found {
                assert!((b.2 - row).abs() <= 0.5 && (b.3 - row).abs() <= 0.5 && row >= 40.0 - 0.5, "B2-09-05 {path} {width}: {id} is a square of the row's height ({row}): {b:?}");
                assert!(b.0 >= -0.5 && b.0 + b.2 <= width + 0.5, "B2-09-04 {path} {width}: {id} is cut by the window: {b:?}");
            }
            // Neighbours: no overlap; the space between the buttons of a group is the same all along.
            let mut gaps = Vec::new();
            for w in found.windows(2) {
                let gap = w[1].2 .0 - (w[0].2 .0 + w[0].2 .2);
                assert!(gap >= -0.5, "B2-09-01 {path} {width}: {} lies over {}", w[1].1, w[0].1);
                // (The name and the ▾ are between the two groups: a gap of a group is where the two are next to each other.)
                if gap < 12.0 {
                    gaps.push(gap);
                }
            }
            let (low, high) = gaps.iter().fold((f32::MAX, f32::MIN), |(l, h), g| (l.min(*g), h.max(*g)));
            assert!(high - low <= 0.5, "B2-09-06 {path} {width}: the space between the buttons is alike: {gaps:?}");
            // The ▾ of the file's menu does not lie over the button at its right.
            if let Some(arrow) = bounds_of("title-file-menu") {
                for (_, id, b) in &found {
                    let over = arrow.0 < b.0 + b.2 - 0.5 && arrow.0 + arrow.2 > b.0 + 0.5;
                    assert!(!over, "B2-09-01 {path} {width}: the ▾ of the file's menu {arrow:?} lies over {id} {b:?}");
                }
            }
            drop(s);
        }
    }
}

const TITLE_IDS: [&str; 9] = ["undo", "redo", "ai-assistant", "title-draw", "show-comments", "outline", "thumbnails-pane", "notes-pane", "sidebar"];

/// The title row's buttons of the scenario, left to right: `(id, left, width)`.
fn title_buttons() -> Vec<(&'static str, f32, f32)> {
    let mut found: Vec<(&'static str, f32, f32)> = TITLE_IDS.iter().filter_map(|id| bounds_of(id).filter(|b| b.1 < 20.).map(|b| (*id, b.0, b.2))).collect();
    found.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    found
}

fn named_copy(source: &str, name: &str) -> String {
    let ext = std::path::Path::new(source).extension().unwrap().to_string_lossy().into_owned();
    let root = crate::shell::scenario::repo_root();
    let dir = root.join("target/b2-names");
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join(format!("{name}.{ext}"));
    std::fs::copy(root.join(source), &to).unwrap();
    to.to_string_lossy().into_owned()
}

/// B2-09-02 (the buttons at each side stand where they stood and are as wide, whatever the file's name is) and -03 (the name is between the two groups: it never reaches into either, however long it is).
fn groups_fixed_name_the_rest() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        for width in [402., 719., 1000.] {
            let mut groups: Vec<Vec<(&'static str, f32, f32)>> = Vec::new();
            let mut names = Vec::new();
            for name in ["a", "a-file-with-a-name-that-is-very-very-long-indeed-for-a-title-row-to-hold-in-it-all", "全角の長い名前のファイルの名前の長さを試すための名前です全角の長い名前の長い名前"] {
                let s = touch_scenario(&named_copy(source, name), width);
                groups.push(title_buttons());
                names.push(bounds_of("title-file-name"));
                drop(s);
            }
            assert!(groups[0].len() >= 4, "{source} {width}: the buttons were read");
            for g in &groups[1..] {
                assert_eq!(g.len(), groups[0].len(), "B2-09-02 {source} {width}: the same buttons whatever the name");
                for (a, b) in g.iter().zip(&groups[0]) {
                    assert!(a.0 == b.0 && (a.1 - b.1).abs() <= 0.5 && (a.2 - b.2).abs() <= 0.5, "B2-09-02 {source} {width}: {a:?} against {b:?}: the groups move with the name");
                }
            }
            // The two groups: the left one is undo and redo (and what is before them), the right one begins at the first button after the middle.
            let redo = groups[0].iter().find(|b| b.0 == "redo").expect("redo");
            let left_end = redo.1 + redo.2;
            let right_start = groups[0].iter().filter(|b| b.1 > left_end + 0.5).map(|b| b.1).fold(f32::MAX, f32::min);
            for (i, name) in names.iter().enumerate() {
                if let Some(n) = name {
                    assert!(n.0 >= left_end - 0.5, "B2-09-03 {source} {width} name {i}: the name begins at {} inside the left group (ends {left_end})", n.0);
                    assert!(n.0 + n.2 <= right_start + 0.5, "B2-09-03 {source} {width} name {i}: the name ends at {} inside the right group (begins {right_start})", n.0 + n.2);
                }
            }
        }
    }
}

/// B2-09-07 (a rule: the title row's name room is worked out in `chrome.rs` only: no screen has a title row of its own).
fn one_place_for_the_name_room() {
    let root = crate::shell::scenario::repo_root();
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if entry.file_name() != "tests" && entry.file_name() != "target" {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    walk(&root.join("crates"), &mut files);
    let mut users = Vec::new();
    for path in files {
        let Ok(source) = std::fs::read_to_string(&path) else { continue };
        let code: String = source.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        if code.contains("TITLE_NAME_MIN_WIDTH") || code.contains("fn title_row_room") || code.contains("fn title_name_fits") {
            users.push(path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    users.sort();
    users.dedup();
    let allowed = ["crates/ibis-office-shell/src/chrome.rs"];
    let not_chrome: Vec<&String> = users.iter().filter(|u| !allowed.contains(&u.as_str()) && !u.contains("/tests/") && !u.ends_with("scenario.rs") && !u.contains("button_probe")).collect();
    assert!(not_chrome.is_empty(), "B2-09-07: the title row's name room is worked out in chrome.rs only; it is also in {not_chrome:?}");
    assert!(users.iter().any(|u| allowed.contains(&u.as_str())), "setup: chrome.rs has it");
}

/// B2-09-R: with a mouse the title row's buttons are what they were: squares 32 wide (`TITLE_BUTTON_WIDTH`), side by side with no gap (this batch changes the file menu's arrow in a window with no room for it, and nothing here).
fn mouse_title_row() {
    use ibis_office_base::touch_mode::{self, Setting};
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(source);
        s.size(1000., 800.);
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let found: Vec<(&'static str, f32, f32, f32)> = TITLE_IDS.iter().filter_map(|id| bounds_of(id).filter(|b| b.1 < 40.).map(|b| (*id, b.0, b.2, b.3))).collect();
        assert!(found.len() >= 4, "{source}: the buttons were read");
        for (id, _, w, h) in &found {
            assert!((w - 32.0).abs() <= 0.5 && (h - 32.0).abs() <= 0.5, "B2-09-R {source}: {id} is {w}x{h}, a mouse's 32x32");
        }
        let mut sorted = found.clone();
        sorted.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        for w in sorted.windows(2) {
            let gap = w[1].1 - (w[0].1 + w[0].2);
            assert!(gap >= -0.5, "B2-09-R {source}: {} lies over {}", w[1].0, w[0].0);
        }
        drop(s);
    }
}

/// The text of the settings window's field of parameter `index` (the field's own input, as the window shows it).
#[cfg(feature = "momentum-tuning")]
fn momentum_field_text(s: &mut Scenario, index: usize) -> String {
    let name = momentum_params()[index].name;
    let input = crate::shell::chrome::number_field::input_of(&format!("settings-momentum-{name}")).expect("the field was drawn");
    s.update(|_, _, cx| input.read(cx).value().to_string())
}

/// Put the focus in the field of parameter `index` and replace its text with `text` by typing.
#[cfg(feature = "momentum-tuning")]
fn type_in_momentum_field(s: &mut Scenario, index: usize, text: &str) {
    let name = momentum_params()[index].name;
    let input = crate::shell::chrome::number_field::input_of(&format!("settings-momentum-{name}")).expect("the field was drawn");
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    s.type_text(text);
}

#[cfg(feature = "momentum-tuning")]
fn open_general_settings() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1200., 900.);
    s.settle();
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    s
}

/// B2-03-07 (the user, with a phone, 12-02: a number typed in the scroll-feel fields was back to the default when the window was opened again): what is typed stays whether it ends
/// with Enter, with the dialog's close with the focus still in the field, or with another field taking the focus. Each is checked after the window is opened again, in the field's
/// text (what the window shows) and in the physics (`motion_params()`, what the scroll uses).
#[cfg(feature = "momentum-tuning")]
fn typed_numbers_stay() {
    let _guard = TouchAuto;
    for (way, wanted) in [("enter", 1.2f32), ("close", 1.1), ("other-field", 1.3)] {
        momentum_settings::reset();
        let mut s = open_general_settings();
        let index = 5; // boost-factor (0.25 steps)
        let before = momentum_settings::value(index);
        type_in_momentum_field(&mut s, index, &format!("{wanted}"));
        match way {
            "enter" => s.key("enter"),
            "close" => {}
            _ => type_in_momentum_field(&mut s, 6, "1.5"),
        }
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
        assert!((momentum_settings::value(index) - wanted).abs() < 1e-4, "B2-03-07 {way}: the physics is {} after the close (it was {before}, typed {wanted})", momentum_settings::value(index));
        assert!(crate::shell::settings::get("app.momentum.boost-factor").is_some(), "B2-03-07 {way}: saved");
        // Applied from the saved value, as at the next start.
        momentum_settings::apply();
        assert!((momentum_settings::value(index) - wanted).abs() < 1e-4, "B2-03-07 {way}: the saved value is read back");
        s.update(|e, w, cx| e.open_settings(0, w, cx));
        s.settle();
        let shown = momentum_field_text(&mut s, index);
        assert_eq!(shown.parse::<f32>().ok(), Some(wanted), "B2-03-07 {way}: the field shows {shown:?} when the window is opened again");
        drop(s);
    }
    momentum_settings::reset();
}

fn touch_at(s: &mut Scenario, phase: TouchPhase, at: gpui_kit::Point<gpui_kit::Pixels>) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })]);
}

fn draw_frame(s: &mut Scenario) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// The colour (RGB) of the window at `(x, y)` in points.
fn pixel_at(s: &mut Scenario, x: f32, y: f32) -> [i32; 3] {
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let scale = width as f32 / viewport;
    let (px, py) = ((x * scale) as usize, (y * scale) as usize);
    let i = (py * width as usize + px) * 4;
    [rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32]
}

fn far(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    a.iter().zip(&b).any(|(x, y)| (x - y).abs() > by)
}

/// B2-08-01 (every button of the screen shows the hover colour at the touch-down: the window's own hover answer and the pixel at the button's edge, which is the mouse's hover colour), -02 (in
/// the frame of the touch-down, with no time passed) and -04 (a touch that turns into a scroll takes it back, and nothing is run).
fn press_every_button() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut missing: Vec<String> = Vec::new();
    let mut not_taken_back: Vec<String> = Vec::new();
    let mut no_colour: Vec<String> = Vec::new();
    let mut tested = 0;
    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = touch_scenario(source, 402.);
        let (vw, vh) = (402., 800.);
        let ids = probe::all();
        for id in ids {
            if id == "undo" || id == "redo" {
                continue;
            }
            let Some(b) = probe::bounds(&id) else { continue };
            let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            if w < 12. || h < 12. || x < 0. || y < 0. || x + w > vw || y + h > vh {
                continue;
            }
            let label = format!("{source}:{id}");
            let edge = (x + 3., y + h / 2.);
            let before = pixel_at(&mut s, edge.0, edge.1);
            touch_at(&mut s, TouchPhase::Started, b.center());
            draw_frame(&mut s);
            tested += 1;
            let hovered = probe::hovered(&id) == Some(true);
            let pressed = pixel_at(&mut s, edge.0, edge.1);
            // What the mouse's hover looks like there (the finger is taken off by a cancel, and the pointer is put on the button).
            touch_at(&mut s, TouchPhase::Cancelled, b.center());
            draw_frame(&mut s);
            s.hover((f32::from(b.center().x), f32::from(b.center().y)));
            draw_frame(&mut s);
            let mouse = pixel_at(&mut s, edge.0, edge.1);
            s.hover((200., 790.));
            draw_frame(&mut s);
            if far(before, mouse, 1) {
                // The mouse shows a colour: the finger must show one too (K0153 item 3: the active colour, which is not the hover's; `b4_03` tells which and how far from the background).
                if !far(before, pressed, 1) {
                    missing.push(format!("{label} (hovered {hovered}, pixel {before:?} -> {pressed:?}, a mouse's hover {mouse:?})"));
                }
            } else {
                // No hover colour at this place even for a mouse (a button with no hover style, or the place is not its background): reported, not counted.
                no_colour.push(format!("{label} (hovered {hovered}, {before:?} -> pressed {pressed:?}, mouse {mouse:?})"));
            }
            touch_at(&mut s, TouchPhase::Started, b.center());
            draw_frame(&mut s);
            // It turns into a scroll: the colour goes, and nothing is run.
            let count = probe::dispatch_count();
            touch_at(&mut s, TouchPhase::Moved, gpui_kit::point(b.center().x, b.center().y + px(30.)));
            s.advance_ms(16);
            draw_frame(&mut s);
            touch_at(&mut s, TouchPhase::Ended, gpui_kit::point(b.center().x, b.center().y + px(30.)));
            s.advance_ms(16);
            draw_frame(&mut s);
            let after = pixel_at(&mut s, edge.0, edge.1);
            if probe::hovered(&id) == Some(true) || far(before, after, 2) || probe::dispatch_count() != count {
                not_taken_back.push(format!("{label} (hovered {:?}, pixel {before:?} -> {after:?}, run {})", probe::hovered(&id), probe::dispatch_count() - count));
            }
            // (A menu a button opened is closed again, for the next one.)
            s.key("escape");
        }
    }
    assert!(tested > 20, "setup: buttons were pressed ({tested})");
    eprintln!("B2-08-01: no hover colour at the sampled place even for a mouse ({}): {no_colour:#?}", no_colour.len());
    assert!(missing.is_empty(), "B2-08-01/02: {} of {tested} buttons show nothing at the touch-down: {missing:#?}", missing.len());
    assert!(not_taken_back.is_empty(), "B2-08-04: {} buttons keep the colour after the touch became a scroll: {not_taken_back:#?}", not_taken_back.len());
}

/// B2-08-05 (the touch is cancelled, as when a notice covers the screen): the colour of the press goes, the hover is off and nothing is run. (The window's being made inactive is the
/// platform's: the scenario platform has no way to say it, so that half is for the device, B2-08-D.)
fn press_cancelled() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    let (vw, vh) = (402., 800.);
    let (mut pressed_count, mut stuck): (usize, Vec<String>) = (0, Vec::new());
    for id in probe::all() {
        if id == "undo" || id == "redo" {
            continue;
        }
        let Some(b) = probe::bounds(&id) else { continue };
        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        if w < 12. || h < 12. || x < 0. || y < 0. || x + w > vw || y + h > vh {
            continue;
        }
        let edge = (x + 3., y + h / 2.);
        let before = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Started, b.center());
        draw_frame(&mut s);
        let pressed = pixel_at(&mut s, edge.0, edge.1);
        if !far(before, pressed, 2) {
            // (Nothing shows at this place for this button: B2-08-01's to count.)
            touch_at(&mut s, TouchPhase::Cancelled, b.center());
            draw_frame(&mut s);
            continue;
        }
        pressed_count += 1;
        let count = probe::dispatch_count();
        touch_at(&mut s, TouchPhase::Cancelled, b.center());
        s.advance_ms(16);
        draw_frame(&mut s);
        let after = pixel_at(&mut s, edge.0, edge.1);
        if probe::hovered(&id) == Some(true) || far(before, after, 2) || probe::dispatch_count() != count {
            stuck.push(format!("{id} (hovered {:?}, pixel {before:?} -> pressed {pressed:?} -> {after:?}, run {})", probe::hovered(&id), probe::dispatch_count() - count));
        }
        s.key("escape");
    }
    assert!(pressed_count >= 5, "setup: buttons showed a press ({pressed_count})");
    assert!(stuck.is_empty(), "B2-08-05: {} buttons keep the press after the touch was cancelled: {stuck:#?}", stuck.len());
}

/// B2-08-07: with a menu open, a finger's touch-down on a row (36 high) shows the row's hover colour, as every button does (B2-08-01). The rows that are not for choosing (the separator, a
/// heading) are not probed as rows; the ones that open a submenu are left out by their own ids.
fn press_menu_rows() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Insert).expect("the Insert menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    probe::clear();
    draw_frame(&mut s);
    let (vw, vh) = (402., 800.);
    // (A row's probe is its label's box: the row's own background is read at the popup's left edge, at the label's middle.)
    let popup = probe::bounds("submenu-popup").expect("the open menu's popup");
    let rows: Vec<String> = probe::all().into_iter().filter(|id| id.starts_with("menu-item-")).collect();
    assert!(rows.len() >= 3, "setup: the open menu shows rows ({:?})", probe::all());
    let mut flat: Vec<String> = Vec::new();
    let mut no_colour: Vec<String> = Vec::new();
    let mut tested = 0;
    for id in rows {
        let Some(b) = probe::bounds(&id) else { continue };
        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        if w < 12. || h < 12. || x < 0. || y < 0. || x + w > vw || y + h > vh {
            continue;
        }
        let edge = (f32::from(popup.origin.x) + 4., y + h / 2.);
        let before = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Started, b.center());
        draw_frame(&mut s);
        tested += 1;
        let pressed = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Cancelled, b.center());
        draw_frame(&mut s);
        // What the mouse's hover looks like there.
        s.hover((f32::from(b.center().x), f32::from(b.center().y)));
        draw_frame(&mut s);
        let mouse = pixel_at(&mut s, edge.0, edge.1);
        s.hover((vw - 2., vh - 2.));
        draw_frame(&mut s);
        if far(before, mouse, 1) {
            // (K0153 item 3: a line a finger is down on has the active colour, not the hover one; `b4_03` asks which.)
            if !far(before, pressed, 1) {
                flat.push(format!("{id} (pixel {before:?} -> {pressed:?}, a mouse's hover {mouse:?}, at {edge:?})"));
            }
        } else {
            no_colour.push(format!("{id} (mouse {mouse:?} at {edge:?})"));
        }
    }
    eprintln!("B2-08-07: no hover colour even for a mouse at the sampled place ({}): {no_colour:#?}", no_colour.len());
    assert!(tested >= 3, "setup: rows were pressed ({tested})");
    assert!(flat.is_empty(), "B2-08-07: {} of {tested} menu rows show no hover colour at the touch-down: {flat:#?}", flat.len());
}

/// B2-08-06: a button that cannot be pressed (undo with nothing to undo) shows no pressed colour at the touch-down.
fn press_disabled() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    let b = probe::bounds("undo").expect("undo");
    let edge = (f32::from(b.origin.x) + 3., f32::from(b.origin.y) + f32::from(b.size.height) / 2.);
    let before = pixel_at(&mut s, edge.0, edge.1);
    touch_at(&mut s, TouchPhase::Started, b.center());
    draw_frame(&mut s);
    let pressed = pixel_at(&mut s, edge.0, edge.1);
    assert!(!far(before, pressed, 1), "B2-08-06: a disabled undo shows a pressed colour {before:?} -> {pressed:?}");
    touch_at(&mut s, TouchPhase::Ended, b.center());
    draw_frame(&mut s);
}

/// The dedicated tooltip test: a mouse over a toolbar button shows its tooltip after a while; a finger's tap (and its press, held) shows none, also after the time a mouse needs.
fn tooltip_for_finger() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    let shown = |s: &mut Scenario| s.update(|_, w, _| w.tooltip_shown());
    // A mouse first: one of the toolbar's buttons that has a tooltip (setup).
    let mut s = {
        crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Mouse.value());
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        draw_frame(&mut s);
        s
    };
    let mut with_tooltip = None;
    for id in probe::all() {
        let Some(b) = probe::bounds(&id) else { continue };
        if f32::from(b.origin.y) < 40. || f32::from(b.origin.y) > 200. || f32::from(b.size.width) < 12. {
            continue;
        }
        s.hover((10., 790.));
        s.advance_ms(100);
        s.hover((f32::from(b.center().x), f32::from(b.center().y)));
        for _ in 0..50 {
            s.advance_ms(50);
        }
        if shown(&mut s) {
            with_tooltip = Some(id);
            break;
        }
    }
    // (If no button shows a tooltip to a mouse in the scenario's clock, the test still checks that a finger shows none, on the first toolbar button, and says so.)
    let tooltip_setup = with_tooltip.is_some();
    if !tooltip_setup {
        eprintln!("B2-08 tooltip: no button showed a tooltip to a mouse in the scenario: the finger check has no positive control");
    }
    let id = with_tooltip.unwrap_or_else(|| probe::all().into_iter().find(|i| i.starts_with("font-")).expect("a toolbar button"));
    drop(s);
    // A finger.
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 1200.);
    let b = probe::bounds(&id).expect("the button with a touch");
    touch_at(&mut s, TouchPhase::Started, b.center());
    draw_frame(&mut s);
    assert!(!shown(&mut s), "a finger's press shows no tooltip");
    s.advance_ms(40);
    touch_at(&mut s, TouchPhase::Ended, b.center());
    for _ in 0..80 {
        s.advance_ms(30);
    }
    assert!(!shown(&mut s), "after a finger's tap there is no tooltip, however long it waits");
}

/// The narrow start window of `width` x `height` with fingers, and `files` recent files (the files need not be there).
fn start_at(width: f32, height: f32, files: usize) -> Scenario {
    use ibis_office_base::touch_mode::{self, Setting};
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::start_view();
    s.size(width, height);
    let paths: Vec<std::path::PathBuf> = (0..files).map(|i| std::path::PathBuf::from(format!("/nowhere/a-recent-file-number-{i}.xlsx"))).collect();
    s.update(|e, _, cx| {
        e.recent_files = paths;
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    // (The probe keeps what an earlier frame drew: what the window was before it was made narrow is forgotten, and the frame is drawn again.)
    crate::shell::scenario::button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

fn bx(id: &str) -> (f32, f32, f32, f32) {
    bounds_of(id).unwrap_or_else(|| panic!("{id} is drawn"))
}

fn first_tile() -> (f32, f32, f32, f32) {
    let id = crate::shell::scenario::button_probe::all().into_iter().filter(|i| i.starts_with("start-new-") && i != "start-new-row").min().expect("a page of 新規作成");
    bx(&id)
}

/// B2-01-01 (no 協力のお願い box) and -02 (no menu bar; the other screens' narrow windows and the wide start window keep theirs).
fn start_no_request_no_bar() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    crate::shell::start_menu::force_bar(true);
    for width in [320., 402., 719.] {
        let s = start_at(width, 800., 3);
        for id in ["start-request", "start-request-body", "start-request-more", "start-request-less", "start-request-text"] {
            assert!(bounds_of(id).is_none(), "B2-01-01 {width}: {id} is not there");
        }
        assert!(bounds_of("menu-bar").is_none(), "B2-01-02 {width}: the narrow start window has no menu bar");
        drop(s);
    }
    let s = start_at(1000., 800., 3);
    assert!(bounds_of("menu-bar").is_some(), "B2-01-02: the wide start window keeps its menu bar");
    drop(s);
    let s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    assert!(bounds_of("menu-bar").is_some(), "B2-01-02: a narrow window of a document keeps its menu bar");
    drop(s);
    crate::shell::start_menu::force_bar(false);
}

/// B2-01-03 (order: logo, recent files, 選択, 新規作成), -04 (from the top: the space above the logo is the same at every height), -05 (the logo is at most 90 high and whole in the
/// width, with its proportions), -06 (the open row's height is fixed, at a finger's least), -07 (the pages' row too), -08 (the recent files take what is left).
fn start_order_and_sizes() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let mut tops = Vec::new();
    let mut opens = Vec::new();
    let mut tiles = Vec::new();
    let mut recents = Vec::new();
    for height in [480., 600., 800., 1200.] {
        let s = start_at(402., height, 5);
        let (logo, recent, open, tile) = (bx("start-app-logo"), bx("start-recent"), bx("start-open"), first_tile());
        let bottom = |r: (f32, f32, f32, f32)| r.1 + r.3;
        assert!(bottom(logo) <= recent.1 + 0.5, "B2-01-03 {height}: logo above recent: {logo:?} {recent:?}");
        assert!(bottom(recent) <= open.1 + 0.5, "B2-01-03 {height}: recent above open: {recent:?} {open:?}");
        assert!(bottom(open) <= tile.1 + 0.5, "B2-01-03 {height}: open above new: {open:?} {tile:?}");
        if let Some(version) = bounds_of("start-version") {
            assert!(bottom(logo) <= version.1 + 0.5, "B2-01-03 {height}: the version is under the logo");
        }
        assert!(bottom(tile) <= height + 0.5, "B2-01-10 {height}: the pages are in the window ({tile:?})");
        tops.push(logo.1);
        opens.push(open.3);
        tiles.push(tile.3);
        recents.push(recent.3);
        drop(s);
    }
    let same = |v: &[f32]| v.iter().all(|x| (x - v[0]).abs() <= 0.5);
    assert!(same(&tops), "B2-01-04: the logo's top is the same at each height {tops:?}");
    assert!(same(&opens), "B2-01-06: the open row's height is the same at each height {opens:?}");
    assert!(opens[0] >= 40.0 - 0.5, "B2-01-06: at least a finger's {}", opens[0]);
    assert!(same(&tiles), "B2-01-07: the pages' height is the same at each height {tiles:?}");
    for w in recents.windows(2).zip([120., 200., 400.]) {
        assert!((w.0[1] - w.0[0] - w.1).abs() <= 1.0, "B2-01-08: the recent files take just the height that is added ({recents:?})");
    }
    assert!(recents[0] >= 0.0, "B2-01-08: not negative at the least height");
    // B2-01-05: the logo.
    let mut aspects = Vec::new();
    for width in [320., 402., 719.] {
        let s = start_at(width, 800., 3);
        let logo = bx("start-app-logo");
        assert!(logo.3 <= 90.5, "B2-01-05 {width}: at most 90 high ({})", logo.3);
        assert!(logo.0 >= 0.0 && logo.0 + logo.2 <= width + 0.5, "B2-01-05 {width}: whole in the width {logo:?}");
        aspects.push(logo.2 - logo.3 * crate::shell::chrome::LOGO_ASPECT);
        drop(s);
    }
    assert!(aspects.iter().all(|a| a.abs() <= 1.5), "B2-01-05: the proportions stay (the width less the height times the logo's aspect, within a pixel and a half: the sizes are rounded to the pixel): {aspects:?}");
    // An extreme height: nothing negative, nothing over its neighbour.
    let s = start_at(402., 300., 5);
    let (logo, recent, open, tile) = (bx("start-app-logo"), bx("start-recent"), bx("start-open"), first_tile());
    assert!(recent.3 >= 0.0 && logo.1 + logo.3 <= recent.1 + 0.5 && recent.1 + recent.3 <= open.1 + 0.5 && open.1 + open.3 <= tile.1 + 0.5, "B2-01-08: at 300 high nothing overlaps: {logo:?} {recent:?} {open:?} {tile:?}");
    drop(s);
}

/// B2-01-09 (the view does not scroll: a finger's drag down it moves nothing), -11 (0, 1 and 20 recent files: the same places) and -12 (wide and narrow again: as at first).
fn start_no_scroll() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let places = || (bx("start-app-logo"), bx("start-recent"), bx("start-open"), first_tile());
    let mut s = start_at(402., 600., 20);
    let first = places();
    // A drag over the logo and over 選択 (not over the list).
    for from in [bx("start-app-logo"), bx("start-open")] {
        let at = from.center_xy();
        s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Started, position: gpui_kit::point(px(at.0), px(at.1)), predicted_position: None, force: None })]);
        for step in 1..=8 {
            s.advance_ms(16);
            s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Moved, position: gpui_kit::point(px(at.0), px(at.1 - 25.0 * step as f32)), predicted_position: None, force: None })]);
        }
        s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Ended, position: gpui_kit::point(px(at.0), px(at.1 - 200.)), predicted_position: None, force: None })]);
        for _ in 0..30 {
            s.advance_ms(16);
        }
        s.settle();
        let now = places();
        assert!(now == first, "B2-01-09: the view did not scroll: {first:?} -> {now:?}");
    }
    drop(s);
    for files in [0, 1] {
        let s = start_at(402., 600., files);
        let (logo, recent, open, tile) = places();
        assert!(logo == first.0 && recent == first.1 && open == first.2 && tile == first.3, "B2-01-11 {files} files: the same places as with 20");
        drop(s);
    }
    // B2-01-12: wide, then narrow again.
    let mut s = start_at(402., 600., 3);
    let before = places();
    s.size(1000., 600.);
    s.settle();
    s.size(402., 600.);
    s.settle();
    assert!(places() == before, "B2-01-12: narrow, wide and narrow again is as it was");
}

trait CenterXy {
    fn center_xy(&self) -> (f32, f32);
}
impl CenterXy for (f32, f32, f32, f32) {
    fn center_xy(&self) -> (f32, f32) {
        (self.0 + self.2 / 2., self.1 + self.3 / 2.)
    }
}

/// B2-06-01 (which sides get a band, how thick and in what colour, from one function) and -03 (no safe area: no band).
fn safe_area_bands_pure() {
    use crate::shell::safe_area::{Side, bands};
    let (top, bottom) = (0x112233, 0x445566);
    assert!(bands([0., 0., 0., 0.], top, bottom).is_empty(), "B2-06-03: no safe area, no band");
    for notch in [24., 48., 63.] {
        assert_eq!(bands([0., notch, 0., 0.], top, bottom), vec![(Side::Top, notch, top)], "B2-06-01 {notch}: the top band, in the title row's colour");
    }
    assert_eq!(bands([0., 48., 0., 24.], top, bottom), vec![(Side::Top, 48., top), (Side::Bottom, 24., bottom)], "the bottom band is the last row's colour");
    assert_eq!(bands([63., 0., 63., 0.], top, bottom), vec![(Side::Left, 63., top), (Side::Right, 63., top)], "B2-06-04: the notch's sides in the title row's colour");
}

/// B2-06-02 (the strip of the safe area at the top is painted in the title row's colour, not black, and the title row begins under it), -04 (landscape: the sides too, and the content keeps in
/// from them) and -05 (the colour follows the theme: light and dark).
fn safe_area_painted() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    for dark in [false, true] {
        let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
        s.update(move |_, _, cx| crate::shell::palette::force(dark, cx));
        {
            let _area = crate::shell::safe_area::ForcedSafeArea::new([0., 48., 0., 0.]);
            crate::shell::scenario::button_probe::clear();
            draw_frame(&mut s);
            let band = [pixel_at(&mut s, 200., 2.), pixel_at(&mut s, 200., 24.), pixel_at(&mut s, 200., 46.), pixel_at(&mut s, 3., 5.)];
            assert!(band.iter().all(|p| p.iter().any(|c| *c > 30) || dark), "B2-06-02 dark {dark}: the band is not black ({band:?})");
            assert!(band.iter().all(|p| *p == band[0]), "B2-06-02 dark {dark}: the band is one colour ({band:?})");
            let title = pixel_at(&mut s, 3., 52.);
            assert!(!far(band[0], title, 2), "B2-06-02/05 dark {dark}: the band {:?} is the title row's colour {title:?}", band[0]);
            let undo = bx("undo");
            assert!(undo.1 >= 48. - 0.5, "B2-06-02: the title row's buttons are under the band ({undo:?})");
        }
        {
            let _area = crate::shell::safe_area::ForcedSafeArea::new([40., 0., 40., 0.]);
            s.size(800., 402.);
            crate::shell::scenario::button_probe::clear();
            draw_frame(&mut s);
            let sides = [pixel_at(&mut s, 5., 200.), pixel_at(&mut s, 795., 200.)];
            let title = pixel_at(&mut s, 60., 3.);
            assert!(!far(sides[0], sides[1], 1) && !far(sides[0], title, 2), "B2-06-04 dark {dark}: both sides are in the title row's colour ({sides:?} against {title:?})");
            let undo = bx("undo");
            assert!(undo.0 >= 40. - 0.5, "B2-06-04: the content keeps in from the left side ({undo:?})");
        }
        drop(s);
    }
    // The theme is left as it was found (light): the appearance is one for the whole process, and a dark one left forced coloured the tests that came after (the gate's order).
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    s.update(|_, _, cx| crate::shell::palette::force(false, cx));
    drop(s);
}

/// A touch of finger `id`.
fn finger_at(s: &mut Scenario, id: u64, phase: TouchPhase, at: gpui_kit::Point<gpui_kit::Pixels>) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(id), phase, position: at, predicted_position: None, force: None })]);
}

/// B2-08-08: a second finger (the start of a pinch) takes the first one's press back (the colour goes, nothing is run), and a finger that stays down (a long press: the wait for a context menu)
/// keeps the colour for as long as it is down.
fn press_two_fingers_and_hold() {
    use crate::shell::scenario::button_probe as probe;
    let _restore = TouchAuto;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    let mut s = touch_scenario("test/editing/xlsx-sales.xlsx", 402.);
    let (vw, vh) = (402., 800.);
    let (mut pressed_count, mut kept_by_two, mut lost_by_hold): (usize, Vec<String>, Vec<String>) = (0, Vec::new(), Vec::new());
    for id in probe::all() {
        if id == "undo" || id == "redo" {
            continue;
        }
        let Some(b) = probe::bounds(&id) else { continue };
        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        if w < 12. || h < 12. || x < 0. || y < 0. || x + w > vw || y + h > vh {
            continue;
        }
        let edge = (x + 3., y + h / 2.);
        let before = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Started, b.center());
        draw_frame(&mut s);
        let pressed = pixel_at(&mut s, edge.0, edge.1);
        if !far(before, pressed, 2) {
            // (Nothing shows at this place for this button: B2-08-01's to count.)
            touch_at(&mut s, TouchPhase::Cancelled, b.center());
            draw_frame(&mut s);
            continue;
        }
        pressed_count += 1;
        // A second finger comes down somewhere else: the first one's press is gone and nothing was run.
        let count = probe::dispatch_count();
        finger_at(&mut s, 2, TouchPhase::Started, point(px(vw / 2.), px(vh / 2.)));
        s.advance_ms(16);
        draw_frame(&mut s);
        let two = pixel_at(&mut s, edge.0, edge.1);
        finger_at(&mut s, 2, TouchPhase::Ended, point(px(vw / 2.), px(vh / 2.)));
        touch_at(&mut s, TouchPhase::Ended, b.center());
        s.advance_ms(16);
        draw_frame(&mut s);
        if far(before, two, 2) || probe::dispatch_count() != count {
            kept_by_two.push(format!("{id} (pixel {before:?} -> pressed {pressed:?} -> with two fingers {two:?}, run {})", probe::dispatch_count() - count));
        }
        s.key("escape");
        // A long hold: a second of the finger down, and the colour is still there.
        touch_at(&mut s, TouchPhase::Started, b.center());
        draw_frame(&mut s);
        for _ in 0..20 {
            s.advance_ms(50);
        }
        draw_frame(&mut s);
        let held = pixel_at(&mut s, edge.0, edge.1);
        if far(pressed, held, 2) {
            lost_by_hold.push(format!("{id} (pressed {pressed:?}, after 1 s {held:?})"));
        }
        touch_at(&mut s, TouchPhase::Cancelled, b.center());
        s.advance_ms(16);
        draw_frame(&mut s);
        s.key("escape");
    }
    assert!(pressed_count >= 5, "setup: buttons showed a press ({pressed_count})");
    assert!(kept_by_two.is_empty(), "B2-08-08: {} buttons keep the press when a second finger comes down: {kept_by_two:#?}", kept_by_two.len());
    assert!(lost_by_hold.is_empty(), "B2-08-08: {} buttons lose the press while the finger stays down: {lost_by_hold:#?}", lost_by_hold.len());
}

/// A long document (a public benchmark file) of a phone, with the test clock, scrolled into the middle.
fn fling_doc() -> Scenario {
    use ibis_office_base::touch_mode::{self, Setting};
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    s.update(|e, _, _| {
        let o = e.workspace_scroll.offset();
        e.workspace_scroll.set_offset(point(o.x, px(-20000.)));
    });
    s.settle();
    s
}

/// How far the page coasts after a finger that goes up it at `speed` px/s lets go (a sample every 8 ms, as K0133's T-19 does: 15 of them, or as many as 640 px of the page allow, from 650: the bars at the bottom are not the page).
fn coast_after_flick(speed: f32) -> f32 {
    let mut s = fling_doc();
    let scroll_y = |s: &mut Scenario| s.with(|e, _| -f32::from(e.workspace_scroll.offset().y));
    let from = 650.0f32;
    let steps = ((640.0 / (speed * 0.008)).floor() as u32).clamp(2, 15);
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Started, position: point(px(200.), px(from)), predicted_position: None, force: None })]);
    for step in 1..=steps {
        s.advance_ms(8);
        let y = from - speed * (8 * step) as f32 / 1000.0;
        s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Moved, position: point(px(200.), px(y)), predicted_position: None, force: None })]);
    }
    let y = from - speed * (8 * steps) as f32 / 1000.0;
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase: TouchPhase::Ended, position: point(px(200.), px(y)), predicted_position: None, force: None })]);
    let at_lift = scroll_y(&mut s);
    let mut last = at_lift;
    let mut idle = 0;
    for _ in 0..(8000 / 16) {
        s.advance_ms(16);
        let now = scroll_y(&mut s);
        idle = if (now - last).abs() < 0.01 { idle + 1 } else { 0 };
        last = now;
        if idle > 5 {
            break;
        }
    }
    last - at_lift
}

/// B2-02-09: on a page (three screens of content and more), a release at 10 times the fast speed coasts no further than one at 1.2 times it (the release speed is cut at 1.2 V_HIGH): 1.5, 3 and 10 times
/// are the same to a pixel (all cut), 1.2 times (the cut itself, within the 2% the finger's own speed has) is not shorter than 10 times by more than that.
fn fling_cap_on_a_page() {
    use gpui_kit::scroll_motion::FLING_V_HIGH;
    let _restore = TouchAuto;
    let at = |times: f32| coast_after_flick(FLING_V_HIGH * times);
    let (d12, d15, d3, d10) = (at(1.2), at(1.5), at(3.0), at(10.0));
    eprintln!("B2-02-09: coasting distances at 1.2, 1.5, 3, 10 times V_HIGH: {d12} {d15} {d3} {d10}");
    assert!(d15 > 100.0, "setup: the page coasts ({d15})");
    assert!((d3 - d15).abs() <= 1.0 && (d10 - d15).abs() <= 1.0, "B2-02-09: a faster release does not coast further: 1.5x {d15}, 3x {d3}, 10x {d10}");
    assert!(d10 <= d12 + 1.0 + 0.02 * d12, "B2-02-09: 10x ({d10}) goes no further than 1.2x ({d12})");
}

/// B2-01-13: ja and en give the same places on the narrow start window; a very long file name (and folder) is cut in its row and does not push the row's ⋯ out of the window.
fn start_languages() {
    use crate::shell::i18n::{self, Language};
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            i18n::show(Language::Japanese);
        }
    }
    let _back = Back;
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let places = || (bx("start-app-logo"), bx("start-recent"), bx("start-open"), first_tile());
    let mut seen = Vec::new();
    for language in [Language::Japanese, Language::English] {
        i18n::show(language);
        let s = start_at(402., 600., 3);
        seen.push(places());
        drop(s);
    }
    assert!(seen[0] == seen[1], "B2-01-13: ja and en lay the narrow start window out the same: {:?} against {:?}", seen[0], seen[1]);
    for language in [Language::Japanese, Language::English] {
        i18n::show(language);
        let long = "a-very-long-file-name-of-a-recent-file-that-does-not-fit-the-width-of-a-phone-at-all-and-goes-on-and-on";
        let mut s = start_at(402., 600., 0);
        s.update(move |e, _, cx| {
            e.recent_files = vec![std::path::PathBuf::from(format!("/nowhere/{long}-folder/{long}.xlsx"))];
            cx.notify();
        });
        s.settle();
        crate::shell::scenario::button_probe::clear();
        draw_frame(&mut s);
        let more = bx("row-actions-0");
        assert!(more.0 >= 0.0 && more.0 + more.2 <= 402.0 + 0.5, "B2-01-13 {language:?}: the row's ⋯ is inside the window with a long name: {more:?}");
        let recent = bx("start-recent");
        assert!(more.0 >= recent.0 - 0.5 && more.0 + more.2 <= recent.0 + recent.2 + 0.5, "B2-01-13 {language:?}: the row's ⋯ is inside the recent files' area: {more:?} in {recent:?}");
        drop(s);
    }
}

/// B2-06-06: the narrow start window has the title row, and the safe area above it is that row's colour (one colour, not black) as in the other screens.
fn start_window_band() {
    let _restore = TouchAuto;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    for dark in [false, true] {
        let mut s = start_at(402., 800., 2);
        s.update(move |_, _, cx| crate::shell::palette::force(dark, cx));
        {
            let _area = crate::shell::safe_area::ForcedSafeArea::new([0., 48., 0., 0.]);
            crate::shell::scenario::button_probe::clear();
            draw_frame(&mut s);
            let band = [pixel_at(&mut s, 200., 2.), pixel_at(&mut s, 200., 24.), pixel_at(&mut s, 200., 46.), pixel_at(&mut s, 3., 5.)];
            let title = pixel_at(&mut s, 3., 52.);
            eprintln!("B2-06-06 dark {dark}: the band {band:?}, the title row under it {title:?}");
            assert!(band.iter().all(|p| *p == band[0]), "B2-06-06 dark {dark}: the band is one colour ({band:?})");
            assert!(dark || band[0].iter().any(|c| *c > 30), "B2-06-06: the band is not black ({band:?})");
            assert!(!far(band[0], title, 2), "B2-06-06 dark {dark}: the band {:?} is the title row's colour {title:?}", band[0]);
        }
        drop(s);
    }
    let mut s = start_at(402., 800., 2);
    s.update(|_, _, cx| crate::shell::palette::force(false, cx));
    drop(s);
}
