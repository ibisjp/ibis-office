// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17 (`tasks/doc/test-design/mobile-touch-batch3.md` B3-17-01, 02, 04), the settings window's pages on `Binding<_, Saved>`: a control pressed in a page is in the settings file at
//! once (a), what the window shows is what the file says, so a page opened again shows the changed value (c), and a value that is not valid is not kept (B3-17-04, the key's own test is
//! `k0148_binding`). The settings window has no Undo: the way back is the same control pressed again, which is saved at once too (b).
#[allow(unused_imports)]
use crate::docx::ext::*;
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0148_settings_window_a_pressed_control_is_saved_at_once_and_shown_again", pages)]
}

/// The settings file's lines now, as (key, value).
fn saved() -> Vec<(String, String)> {
    let Some(file) = ibis_office_base::settings::directory().map(|d| d.join("settings.txt")) else { return Vec::new() };
    std::fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

fn refresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn open(s: &mut Scenario, category: usize) {
    s.update(move |e, w, cx| e.open_settings(category, w, cx));
    s.settle();
    refresh(s);
}

/// Every page but the file associations (which write the registry): the check boxes the page draws first are pressed one by one; one whose press changed the settings file must, after the page is
/// closed and opened again, be drawn as it was left, and pressed again it shows what it showed before (b).
fn pages() {
    let before = saved();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 1800.);
    let mut changed = 0;
    let mut wrong = Vec::new();
    for category in 0..10 {
        if category == 6 {
            continue;
        }
        open(&mut s, category);
        let _probe = buttons::Probe::new();
        refresh(&mut s);
        let keys: Vec<String> = buttons::toggles().into_iter().filter(|(key, _, disabled, radio)| !disabled && !radio && !key.contains("settings-check-updates") && buttons::bounds(key).is_some()).map(|t| t.0).collect();
        for key in keys {
            refresh(&mut s);
            let Some((was, disabled, _)) = buttons::toggle_of(&key) else { continue };
            if disabled || buttons::bounds(&key).is_none() {
                continue;
            }
            let file = saved();
            buttons::click(&mut s, &key);
            s.settle();
            if s.with(|e, _| e.interaction_layer().is_confirmation()) {
                s.key("escape");
                s.settle();
                continue;
            }
            // (a) at once: the file, before the window is closed.
            if saved() == file {
                continue;
            }
            changed += 1;
            // (c) the page opened again shows what was saved.
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
            open(&mut s, category);
            match buttons::toggle_of(&key) {
                Some((now, _, _)) if now != was => {}
                other => wrong.push(format!("{key}: was {was}, saved, shown again as {other:?}")),
            }
            // (b) pressed again, the page shows what it showed before.
            if buttons::bounds(&key).is_some() {
                buttons::click(&mut s, &key);
                s.settle();
                // The file may now say the default value in words where it said nothing: the page is what is compared.
                refresh(&mut s);
                match buttons::toggle_of(&key) {
                    Some((again, _, _)) if again == was => {}
                    other => wrong.push(format!("{key}: pressed again it shows {other:?}, it was {was}")),
                }
            }
        }
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }
    // Put back what the pages changed (the tests after this one see what they always saw).
    for (key, _) in saved() {
        if !before.iter().any(|(k, _)| *k == key) {
            crate::shell::settings::remove(&key);
        }
    }
    for (key, value) in &before {
        if crate::shell::settings::get(key).as_deref() != Some(value.as_str()) {
            crate::shell::settings::set(key, value);
        }
    }
    #[cfg(feature = "momentum-tuning")]
    crate::shell::momentum_settings::reset();
    crate::shell::settings_dialog::note_limited_grid_changed();
    assert!(wrong.is_empty(), "the settings pages: {wrong:#?}");
    assert!(changed >= 5, "a press of a control is saved at once ({changed} controls of the pages were pressed and saved)");
}
