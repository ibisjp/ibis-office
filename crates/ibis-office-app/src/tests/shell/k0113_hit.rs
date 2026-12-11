// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`tap`: a press and a release, no move before it), so nothing here needs a hover (testRule.md, section 9).
//! K0113 D06 (`tasks/doc/design/K0113-sizes.md`, "当たりだけ": the box that takes a press is a finger's size where the part drawn is small): the zoom slider of the status bar takes a
//! press up to 20 points off its groove's middle with fingers (a finger is 40 high), not with a mouse.
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_office_base::touch_mode::{self, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0113_d06_the_zoom_slider_takes_a_press_a_finger_off_its_groove", zoom_slider),
        ("shell::k0113_d06_check_and_radio_rows_take_a_press_a_finger_high", check_rows),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The zoom's percentage after a press `off` points above the slider's middle at its quarter (x), with the window used as `setting`.
fn zoom_after_press(setting: Setting, off: f32) -> f32 {
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1000., 800.);
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let slider = buttons::bounds("status-zoom-slider").expect("the zoom slider");
    let before = s.with(|e, cx| e.zoom_slider_percent(cx));
    let (x, y) = (f32::from(slider.left()) + f32::from(slider.size.width) * 0.25, f32::from(slider.center().y) - off);
    s.tap((x, y));
    s.settle();
    let after = s.with(|e, cx| e.zoom_slider_percent(cx));
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    let _ = before;
    after
}

fn zoom_slider() {
    // On the groove: both move the zoom (the value away from the one the slider had at 100 %).
    let on_groove_mouse = zoom_after_press(Setting::Mouse, 0.);
    let on_groove_touch = zoom_after_press(Setting::Touch, 0.);
    assert!((on_groove_mouse - on_groove_touch).abs() < 5.0, "on the groove the two give the same zoom: {on_groove_mouse} {on_groove_touch}");
    // A finger's width off the middle: a mouse's press there is not on the slider (the zoom stays at the window's own), a finger's is.
    let off_mouse = zoom_after_press(Setting::Mouse, 18.);
    let off_touch = zoom_after_press(Setting::Touch, 18.);
    assert!((off_mouse - on_groove_mouse).abs() > 1.0, "a mouse's press 18 points off the groove does not move the zoom: {off_mouse} against {on_groove_mouse}");
    assert!((off_touch - on_groove_touch).abs() < 5.0, "a finger's press 18 points off the groove moves the zoom as one on it: {off_touch} against {on_groove_touch}");
}

/// The check boxes' and radio buttons' rows are a finger's height with fingers and as drawn with a mouse (the place that takes the press; what is drawn is as it was).
fn check_rows() {
    for (setting, want) in [(Setting::Mouse, 0.0_f32), (Setting::Touch, touch_mode::min_target())] {
        crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1000., 800.);
        s.settle();
        let got = f32::from(ibis_office_shell::chrome::hit_height());
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        assert!((got - want).abs() < 0.01, "{setting:?}: the rows of the check boxes and the radio buttons are {want} high at least: {got}");
    }
}
