// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Android's two faults found on the emulator (`tasks/doc/test-design/android-back-and-splash-black.md`; the numbers BK1... and BS1... are that document's): (a) after a file is
//! closed, Back on the start window does not leave the app (the key never reached the receiver of `AndroidBack`); (b) the first frame of the start window (BS1) and the one
//! condition the splash logo goes by (BS2 and BS3 are in `gpui-android` and `splash_rule`). The key goes through `Scenario::key("androidback")`, as `gpui-android`'s
//! `send_key` writes it, and what the receiver did is read from `back_button::observe`.
use crate::shell::back_button::{BackOutcome, observe};
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::bk1_back_after_closing_a_document_leaves_the_app_every_format", bk1 as fn()),
        ("shell::bk2_back_reaches_the_app_whatever_has_the_focus", bk2),
        ("shell::bk3_closing_a_document_leaves_no_stale_back_state", bk3),
        ("shell::bk4_back_is_stable_across_cycles", bk4),
        ("shell::bs1_the_first_frame_of_the_start_window_has_content", bs1),
    ]
}

const KINDS: [Kind; 4] = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram];

fn phone_start() -> Scenario {
    use ibis_office_base::touch_mode::{self, Setting};
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::start_view();
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

fn new_file(s: &mut Scenario, kind: Kind) {
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.has_document), "{kind:?}: a new file is open");
}

fn has_doc(s: &mut Scenario) -> bool {
    s.with(|e, _| e.has_document)
}

fn bk1() {
    let _os = ForcedMobileOs::new();
    for kind in KINDS {
        observe::clear();
        let mut s = phone_start();
        new_file(&mut s, kind);
        s.key("androidback");
        assert!(!has_doc(&mut s), "BK1 {kind:?}: the first Back closes the new file (nothing was changed)");
        assert_eq!(observe::outcomes(), vec![BackOutcome::ReturnedToStart], "BK1 {kind:?}: the key reached the receiver and closed the file");
        s.key("androidback");
        assert_eq!(
            observe::outcomes(),
            vec![BackOutcome::ReturnedToStart, BackOutcome::LeaveApp],
            "BK1 {kind:?}: the second Back, on the start window, is the app's leaving (the key reaches the receiver)"
        );
        drop(s);
    }
}

fn bk2() {
    let _os = ForcedMobileOs::new();
    for kind in KINDS {
        for (name, focus) in [("focus_handle", 0), ("list_focus", 1), ("nothing", 2)] {
            observe::clear();
            let mut s = phone_start();
            new_file(&mut s, kind);
            s.key("androidback");
            assert!(!has_doc(&mut s), "BK2 {kind:?}/{name}: closed");
            s.update(|e, w, cx| match focus {
                0 => e.focus_handle.focus(w, cx),
                1 => e.list_focus.focus(w, cx),
                _ => w.blur(cx),
            });
            s.settle();
            let before = observe::presses();
            s.key("androidback");
            assert_eq!(observe::presses(), before + 1, "BK2 {kind:?}/{name}: the key reaches the receiver of AndroidBack whatever has the focus");
            assert_eq!(observe::outcomes().last().copied(), Some(BackOutcome::LeaveApp), "BK2 {kind:?}/{name}: and it is the app's leaving");
            drop(s);
        }
    }
}

fn bk3() {
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    let _os = ForcedMobileOs::new();
    for (name, stale) in [("keyboard", 0), ("menu", 1)] {
        observe::clear();
        let mut s = phone_start();
        new_file(&mut s, Kind::Document);
        match stale {
            0 => s.update(|e, _, cx| {
                e.soft_keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
                cx.notify();
            }),
            _ => s.update(|e, w, cx| e.open_menu_at(0, w, cx)),
        }
        s.settle();
        // The file is closed with whatever is up (the OS owns the keyboard: it stays up until the OS hides it, and the first Back then hides it).
        s.update(|e, w, cx| e.force_close_file(w, cx));
        s.settle();
        assert!(!has_doc(&mut s), "BK3 {name}: closed");
        assert!(s.with(|e, _| e.open_menu.is_none()), "BK3 {name}: no menu of the file's screen is left");
        if stale == 0 {
            s.key("androidback");
            assert_eq!(observe::outcomes().last().copied(), Some(BackOutcome::Consumed), "BK3 {name}: the first Back hides the keyboard that is up");
            s.update(|e, _, cx| {
                e.soft_keyboard = SoftKeyboard::HIDDEN;
                cx.notify();
            });
            s.settle();
        }
        s.key("androidback");
        assert_eq!(observe::outcomes().last().copied(), Some(BackOutcome::LeaveApp), "BK3 {name}: Back on the start window leaves the app");
        drop(s);
    }
}

fn bk4() {
    let _os = ForcedMobileOs::new();
    observe::clear();
    let mut s = phone_start();
    for cycle in 1..=3 {
        new_file(&mut s, Kind::Document);
        s.key("androidback");
        s.key("androidback");
        assert_eq!(observe::leaves(), cycle, "BK4: cycle {cycle}: one leaving each time");
    }
    drop(s);
}

/// BS1: the very first frame of the start window (before anything settles) has the start window's content (not a black frame, not an empty one).
fn bs1() {
    let mut s = Scenario::start_unsettled();
    let image = s.first_frame();
    let (w, h) = image.dimensions();
    let mut black = 0u64;
    let mut total = 0u64;
    let mut colours = std::collections::HashMap::<[u8; 3], u64>::new();
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            let p = image.get_pixel(x, y).0;
            total += 1;
            if p[0] < 8 && p[1] < 8 && p[2] < 8 {
                black += 1;
            }
            *colours.entry([p[0], p[1], p[2]]).or_default() += 1;
        }
    }
    assert!(black * 10 < total * 9, "BS1: the first frame is not a black one ({black}/{total} black)");
    let top = colours.values().copied().max().unwrap_or(0);
    assert!(colours.len() > 3 && top * 100 / total >= 50, "BS1: the background is most of it, and there is content ({} colours)", colours.len());
    drop(s);
}
