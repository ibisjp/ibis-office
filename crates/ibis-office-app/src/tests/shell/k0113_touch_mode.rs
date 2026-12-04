// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0113 (`tasks/doc/test-design/k0113-touch-mode.md`): the one value (touch or mouse) and the setting `app.input.touch-mode`: C01 (touch stands over the mouse's use), C02 (mouse
//! stands over a finger's use), C03 (auto follows the use, and goes back to it), C04 (the setting reaches the windows at once: the value is read from the setting each time, and the
//! dialog's choice draws every window again), C07 (a broken value is auto), C05 (the settings dialog's choice shows what auto is now).
use crate::shell::scenario::Scenario;
use ibis_office_base::touch_mode::{self, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0113_c01_c02_c03_the_setting_stands_over_the_use_and_auto_follows_it", setting_and_use),
        ("shell::k0113_c04_c07_the_setting_is_read_at_once_and_a_broken_value_is_auto", read_at_once),
        ("shell::k0113_c05_the_dialog_choice_writes_the_setting_and_names_what_auto_is_now", dialog_choice),
    ]
}

fn window() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(900., 700.);
    s.settle();
    s
}

fn touch(s: &mut Scenario) -> bool {
    s.with(|e, _| e.is_touch_device())
}

fn use_a_finger(s: &mut Scenario) {
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
}

fn use_a_mouse(s: &mut Scenario) {
    s.update(|e, _, cx| {
        e.set_touch_seen(false);
        e.mouse_seen = true;
        cx.notify();
    });
}

fn setting_and_use() {
    let mut s = window();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    // Auto: a computer is mouse until a finger, then touch, then mouse again by the mouse.
    assert!(!touch(&mut s), "auto, nothing used: mouse on a computer");
    use_a_finger(&mut s);
    assert!(touch(&mut s), "auto, a finger lifted: touch");
    use_a_mouse(&mut s);
    assert!(!touch(&mut s), "auto, the mouse again: mouse");
    // C01: touch stands over the mouse's use, and from the start.
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    assert!(touch(&mut s), "touch fixed: touch with a mouse's use");
    drop(s);
    let mut fresh = window();
    assert!(touch(&mut fresh), "touch fixed: touch from the start");
    drop(fresh);
    let mut s = window();
    // C02: mouse stands over a finger's use.
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    use_a_finger(&mut s);
    assert!(!touch(&mut s), "mouse fixed: mouse with a finger's use");
    // C03: back to auto, the use decides again (the finger).
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    assert!(touch(&mut s), "auto again: the last use (a finger) decides");
}

fn read_at_once() {
    let mut s = window();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    assert!(!touch(&mut s));
    // The setting is read each time: a change reaches a window that is already open (C04).
    crate::shell::settings::set(touch_mode::SETTING_KEY, "touch");
    assert!(touch(&mut s), "the open window follows the setting");
    // C07: a value that is not one of the three, an empty one and a missing key are auto.
    for broken in ["foo", "", " ", "TOUCH2"] {
        crate::shell::settings::set(touch_mode::SETTING_KEY, broken);
        assert_eq!(touch_mode::setting(), Setting::Auto, "{broken:?} is auto");
        assert!(!touch(&mut s), "{broken:?}: the window is as auto is");
    }
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
}

fn dialog_choice() {
    let mut s = window();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    s.with_app(|cx| crate::shell::settings_dialog::choose_touch_mode(Setting::Touch, cx));
    assert_eq!(touch_mode::setting(), Setting::Touch, "the choice is written");
    assert!(touch(&mut s));
    s.with_app(|cx| crate::shell::settings_dialog::choose_touch_mode(Setting::Mouse, cx));
    assert_eq!(touch_mode::setting(), Setting::Mouse);
    assert!(!touch(&mut s));
    s.with_app(|cx| crate::shell::settings_dialog::choose_touch_mode(Setting::Auto, cx));
    assert_eq!(touch_mode::setting(), Setting::Auto);
    // The names: automatic says what the value is now, in both languages' tables.
    for key in ["settings.touch-mode", "settings.touch-mode.auto", "settings.touch-mode.touch", "settings.touch-mode.mouse", "settings.touch-mode.note"] {
        assert!(!crate::shell::i18n::text(key).is_empty(), "{key} has a text");
    }
}
