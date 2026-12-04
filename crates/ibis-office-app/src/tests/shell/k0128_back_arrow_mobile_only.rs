// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0128 (design: `tasks/doc/test-design/K0128.md`; the numbers T1... are that document's): the ＜ of the title row (`back-to-start`) and the format's icon beside it as a button
//! (`back-to-start-icon`) are for iOS, iPadOS and Android only. A computer has neither, with a mouse or with a finger on it; the icon is then a mark. A scenario on a computer takes
//! the mobile system with `mobile_os::ForcedMobileOs`. The browser (wasm) has no scenario: its answer is `chrome::back_arrow_shown`'s own test, and its one switch.
//! Not here: T5 (the touch size: K0081's NT5 and K0113's tests keep it), T9 to T11 and T13 (a PDF or a drawing, a host: the title row is the same code; the design's
//! cases are left to the real machines S1 to W2), T14 (the row's count: K0081's NT5).
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0128_t1_a_computer_with_a_finger_has_no_back_arrow", t1_computer_with_a_finger),
        ("shell::k0128_t2_a_mouse_only_computer_has_none", t2_mouse_only),
        ("shell::k0128_t3_mobile_os_has_the_back_arrow_and_the_icon", t3_mobile),
        ("shell::k0128_t4_a_narrow_mobile_window_has_only_the_arrow", t4_narrow_mobile),
        ("shell::k0128_t6_the_icon_is_only_a_mark_on_a_computer", t6_icon_is_a_mark),
        ("shell::k0128_t7_the_start_window_is_still_reachable_from_the_file_menu", t7_file_menu),
        ("shell::k0128_t8_the_menu_bars_logo_still_opens_the_start_window", t8_logo),
        ("shell::k0128_t11_mobile_back_arrow_keeps_its_effect", t11_mobile_effect),
        ("shell::k0128_t12_a_finger_then_a_mouse_never_shows_it", t12_finger_then_mouse),
    ]
}

const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

fn screen(kind: Kind, width: f32, touch: bool) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(width, 700.);
    s.update(move |e, _, cx| {
        e.set_touch_seen(touch);
        cx.notify();
    });
    s.settle();
    s
}

fn back_buttons(s: &mut Scenario) -> Vec<String> {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let mut ids: Vec<String> = buttons::all().into_iter().filter(|id| id.starts_with("back-to-start")).collect();
    ids.sort();
    ids
}

/// T1: a computer with a finger on it (touch seen) has no ＜ and no icon button, at 1000, 719 and 400.
fn t1_computer_with_a_finger() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for width in [1000.0, 719.0, 400.0] {
            let mut s = screen(kind, width, true);
            assert!(back_buttons(&mut s).is_empty(), "{kind:?} at {width} with a finger");
        }
    }
}

/// T2 (a regression): a mouse-only computer has none.
fn t2_mouse_only() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        let mut s = screen(kind, 1000.0, false);
        assert!(back_buttons(&mut s).is_empty(), "{kind:?}");
    }
}

/// T3: on a mobile system (width 1000: an iPad) the ＜ and the icon, whether or not a finger has been seen.
fn t3_mobile() {
    let _probe = buttons::Probe::new();
    let _mobile = ForcedMobileOs::new();
    for kind in KINDS {
        for touch in [true, false] {
            let mut s = screen(kind, 1000.0, touch);
            assert_eq!(back_buttons(&mut s), ["back-to-start", "back-to-start-icon"], "{kind:?} (touch {touch})");
        }
    }
}

/// T4: a narrow window (719, 400) of a mobile system keeps the ＜ and has no icon button (K0081).
fn t4_narrow_mobile() {
    let _probe = buttons::Probe::new();
    let _mobile = ForcedMobileOs::new();
    for kind in KINDS {
        for width in [719.0, 400.0] {
            let mut s = screen(kind, width, true);
            assert_eq!(back_buttons(&mut s), ["back-to-start"], "{kind:?} at {width}");
        }
    }
}

/// T6: on a computer with a finger the format's icon is not a button (it is drawn as a mark: `start_window_button`).
fn t6_icon_is_a_mark() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        let mut s = screen(kind, 1000.0, true);
        assert!(!back_buttons(&mut s).iter().any(|id| id == "back-to-start-icon"), "{kind:?}: no icon button");
        assert!(s.with(|e, _| e.has_document), "{kind:?}: the file is still open");
    }
}

/// T7: with a finger on a computer the start window is still reached from ファイル > スタートウィンドウ (the file stays open in its window).
fn t7_file_menu() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        let mut s = screen(kind, 1000.0, true);
        assert!(s.menu_state("file.start-window").is_some(), "{kind:?}: the line is there");
        s.menu("file.start-window");
        s.settle();
        assert_eq!(s.window_count(), 2, "{kind:?}: the start window opened");
        assert!(s.with(|e, _| e.has_document), "{kind:?}: and the file stays open");
    }
}

/// T8: the menu bar's ibisOffice logo (the quickest way back to the start on a computer) opens the start window with a finger on the computer, and the file stays open.
/// (Closing the window, Ctrl+W, ends the process and shows no start window: it is no way back, and no test here.)
fn t8_logo() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        let mut s = screen(kind, 1200.0, true);
        buttons::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        buttons::click(&mut s, "editor-app-logo");
        s.settle();
        assert_eq!(s.window_count(), 2, "{kind:?}: the start window opened");
        assert!(s.with(|e, _| e.has_document), "{kind:?}: and the file stays open");
    }
}

/// T11 (a regression): on a mobile system the ＜ closes the file into the start view, asking first when there are edits.
fn t11_mobile_effect() {
    let _probe = buttons::Probe::new();
    let _mobile = ForcedMobileOs::new();
    let mut s = screen(Kind::Workbook, 1000.0, true);
    // K0133 item 5: a file made or opened on a phone starts with its keyboard closed until the user taps the text: here the tap is said.
    s.update(|e, _, _| e.keyboard_closed = false);
    s.type_text("abc");
    assert!(s.with(|e, _| e.is_dirty()));
    buttons::click(&mut s, "back-to-start");
    s.settle();
    assert!(s.with(|e, _| e.has_document && e.save_confirm_dialog_open), "it asks first, and the file stays until it is answered");
}

/// T12: a finger and then a mouse again: the ＜ never appears or goes on a computer.
fn t12_finger_then_mouse() {
    let _probe = buttons::Probe::new();
    let mut s = screen(Kind::Document, 1000.0, false);
    assert!(back_buttons(&mut s).is_empty(), "the mouse");
    for touch in [true, false, true] {
        s.update(move |e, _, cx| {
            e.set_touch_seen(touch);
            cx.notify();
        });
        s.settle();
        assert!(back_buttons(&mut s).is_empty(), "touch {touch}");
    }
}
