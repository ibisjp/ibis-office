// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0128 (design: `tasks/doc/test-design/K0128.md`; the numbers T1... are that document's): the ＜ of the title row (`back-to-start`) and the format's icon beside it as a button
//! (`back-to-start-icon`) are for iOS, iPadOS and Android only. A computer has neither, with a mouse or with a finger on it; the icon is then a mark. A scenario on a computer takes
//! the mobile system with `mobile_os::ForcedMobileOs`. The browser (wasm) has no scenario: its answer is `chrome::back_arrow_shown`'s own test, and its one switch.
//! The rest (`tasks/doc/test-design/K0128-remaining.md`): T5 (the touch size, pressed with a finger), T9 (a PDF), T10 (a drawing; skipped where `test/vsdx-samples` is not there), T13 (a host: `chrome.rs`'s own unit test `k0128_t13_a_host_keeps_it_hidden`), T14 (the title row's count with a finger on a computer), T16 (the ＜ after an edit asks to save). T15 (the K0067 and K0081 tests follow K0128) is
//! already done in those files (`ForcedMobileOs`).
use crate::shell::mobile_os::{self, ForcedMobileOs, ForcedSingleWindow};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all = list();
    // T10 needs a drawing: skipped where `test/vsdx-samples` is not (the same as `issue235_pdf.rs`); the run's list then does not have it.
    if crate::shell::scenario::repo_root().join(DRAWING).exists() {
        all.push(("shell::k0128_t10_a_drawing_screen_follows_the_same_rule", t10_drawing));
    }
    all
}

const DRAWING: &str = "test/vsdx-samples/01-basic-flowchart.vsdx";

fn list() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0128_t1_a_computer_with_a_finger_has_no_back_arrow", t1_computer_with_a_finger),
        ("shell::k0128_t2_a_mouse_only_computer_has_none", t2_mouse_only),
        ("shell::k0128_t3_mobile_os_has_the_back_arrow_and_the_icon", t3_mobile),
        ("shell::k0128_t4_a_narrow_mobile_window_has_only_the_arrow", t4_narrow_mobile),
        ("shell::k0128_t6_the_icon_is_only_a_mark_on_a_computer", t6_icon_is_a_mark),
        ("shell::k0128_t7_the_start_window_is_still_reachable_from_the_file_menu", t7_file_menu),
        ("shell::k0128_t8_the_menu_bars_logo_still_opens_the_start_window", t8_logo),
        ("shell::k0128_t11_mobile_back_arrow_keeps_its_effect", t11_mobile_effect),
        ("shell::k0128_t5_the_arrow_keeps_the_touch_size", t5_touch_size),
        ("shell::k0128_t9_a_pdf_screen_follows_the_same_rule", t9_pdf),
        ("shell::k0128_t14_the_title_row_counts_without_the_arrow", t14_row_count),
        ("shell::k0128_t16_arrow_after_an_edit_asks_to_save", t16_asks_to_save),
        ("shell::k0128_t12_a_finger_then_a_mouse_never_shows_it", t12_finger_then_mouse),
        ("shell::k0128_c3_single_window_close_file_returns_to_start_without_closing_window", c3_single_window_close_file),
        ("shell::k0128_c4_single_window_close_file_dirty_keeps_window", c4_single_window_close_file_dirty),
        ("shell::k0128_c5_single_window_close_file_on_start_view_is_noop", c5_single_window_close_on_start),
        ("shell::k0128_c6_host_connected_close_file_beats_single_window", c6_host_connected_close_beats_single_window),
        ("shell::k0128_c7_desktop_close_file_still_closes_window", c7_desktop_close_file_still_closes_window),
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

/// A finger's tap (raw touch events) on the middle of the button `id`.
fn finger_press(s: &mut Scenario, id: &str) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("{id} is drawn: {:?}", buttons::all()));
    s.finger_tap((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

/// T5: on a mobile system the ＜ is a title button's size (the undo button's), at least the touch minimum, and a finger's press on it asks to save (K0067) and goes to the start.
fn t5_touch_size() {
    let _probe = buttons::Probe::new();
    let _mobile = ForcedMobileOs::new();
    let mut s = screen(Kind::Document, 1000.0, true);
    let _ = back_buttons(&mut s);
    let arrow = buttons::bounds("back-to-start").expect("the ＜");
    let undo = buttons::bounds("title-undo").or_else(|| buttons::bounds("undo")).expect("the undo button");
    assert!((f32::from(arrow.size.width) - f32::from(undo.size.width)).abs() < 0.5, "the ＜ is the undo button's width ({:?} {:?})", arrow.size, undo.size);
    assert!(f32::from(arrow.size.width) >= ibis_office_base::touch_mode::min_target() - 0.5, "at least the finger's target: {:?}", arrow.size);
    // A finger's press, no edit: the start view in the same window.
    finger_press(&mut s, "back-to-start");
    assert!(!s.with(|e, _| e.has_document) || s.window_count() == 2, "the press went back to the start");
}

/// T9: a PDF screen follows the same rule: no ＜ on a computer (with a finger or not, at 1000 and 400), on a mobile system the ＜ and the icon at 1000 and the ＜ alone at 400.
fn t9_pdf() {
    let _probe = buttons::Probe::new();
    let open = |width: f32, touch: bool| {
        let mut s = Scenario::open("test/editing/mac-office-shape.pdf");
        s.size(width, 700.);
        s.update(move |e, _, cx| {
            e.set_touch_seen(touch);
            cx.notify();
        });
        s.settle();
        s
    };
    for width in [1000.0, 400.0] {
        for touch in [true, false] {
            let mut s = open(width, touch);
            assert!(back_buttons(&mut s).is_empty(), "a PDF on a computer at {width} (touch {touch})");
        }
    }
    let _mobile = ForcedMobileOs::new();
    let mut s = open(1000.0, true);
    assert_eq!(back_buttons(&mut s), ["back-to-start", "back-to-start-icon"], "a PDF on a mobile system at 1000");
    drop(s);
    let mut s = open(400.0, true);
    assert_eq!(back_buttons(&mut s), ["back-to-start"], "a PDF on a mobile system at 400");
}

/// T14: on a computer with a finger the title row is counted without the ＜ (`left` in `chrome.rs`): at every width it keeps at least the title buttons a mobile system's row keeps (which has the ＜ and,
/// from 720, the icon button besides: one or no more button to make room for), and its right end is inside the window. (Fingers make the buttons wider than a mouse's: a finger's row is compared with a
/// finger's, not with a mouse-only row.)
fn t14_row_count() {
    let _probe = buttons::Probe::new();
    let row = |width: f32, mobile: bool| {
        let _mobile = mobile.then(ForcedMobileOs::new);
        let mut s = screen(Kind::Document, width, true);
        let _ = back_buttons(&mut s);
        let mut ids: Vec<String> = buttons::all().into_iter().filter(|id| id.starts_with("title-") || id == "undo" || id == "redo").collect();
        ids.sort();
        let right = ids.iter().filter_map(|id| buttons::bounds(id)).map(|b| f32::from(b.right())).fold(0.0, f32::max);
        (ids, right)
    };
    for width in [1000.0, 719.0, 600.0, 500.0, 400.0] {
        let computer = row(width, false);
        let mobile = row(width, true);
        assert!(mobile.0.iter().all(|id| computer.0.contains(id)), "at {width}: the computer's row keeps what the mobile row keeps ({:?} vs {:?})", computer.0, mobile.0);
        assert!(computer.1 <= width + 0.5, "at {width}: the row ends inside the window ({})", computer.1);
    }
}

/// T16: after an edit the ＜ (pressed with a finger) asks to save: キャンセル stays in the edit, 保存しない goes to the start without the file.
fn t16_asks_to_save() {
    let _probe = buttons::Probe::new();
    let _mobile = ForcedMobileOs::new();
    let mut s = screen(Kind::Workbook, 1000.0, true);
    s.update(|e, _, _| e.keyboard_closed = false);
    s.type_text("abc");
    assert!(s.with(|e, _| e.is_dirty()));
    finger_press(&mut s, "back-to-start");
    assert!(s.with(|e, _| e.has_document && e.save_confirm_dialog_open), "it asks first");
    finger_press(&mut s, "save-confirm-cancel");
    assert!(s.with(|e, _| e.has_document && !e.save_confirm_dialog_open && e.is_dirty()), "キャンセル: back in the edit, unchanged");
    finger_press(&mut s, "back-to-start");
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "asks again");
    finger_press(&mut s, "save-confirm-discard");
    assert!(!s.with(|e, _| e.has_document), "保存しない: the start view, the file is closed");
}

/// T10: a drawing (vsdx) screen follows the same rule as T9.
fn t10_drawing() {
    let _probe = buttons::Probe::new();
    let open = |width: f32, touch: bool| {
        let mut s = Scenario::open(DRAWING);
        s.size(width, 700.);
        s.update(move |e, _, cx| {
            e.set_touch_seen(touch);
            cx.notify();
        });
        s.settle();
        s
    };
    for width in [1000.0, 400.0] {
        for touch in [true, false] {
            let mut s = open(width, touch);
            assert!(back_buttons(&mut s).is_empty(), "a drawing on a computer at {width} (touch {touch})");
        }
    }
    let _mobile = ForcedMobileOs::new();
    let mut s = open(1000.0, true);
    assert_eq!(back_buttons(&mut s), ["back-to-start", "back-to-start-icon"], "a drawing on a mobile system at 1000");
    drop(s);
    let mut s = open(400.0, true);
    assert_eq!(back_buttons(&mut s), ["back-to-start"], "a drawing on a mobile system at 400");
}

/// K0128 C3 (`tasks/doc/test-design/k0128-close-file-single-window.md`): in a single-window non-mobile environment (like Web),
/// `CloseFile` on docx, xlsx, pptx and pdf returns to the start view without removing the window, while `is_mobile_os()` stays false.
fn c3_single_window_close_file() {
    let _single = ForcedSingleWindow::new();
    assert!(!mobile_os::is_mobile_os(), "non-mobile single-window (Web) keeps is_mobile_os() == false");
    assert!(mobile_os::is_single_window());
    let cases: [(&str, fn() -> Scenario); 4] = [
        ("docx", || Scenario::new_document(Kind::Document)),
        ("xlsx", || Scenario::new_document(Kind::Workbook)),
        ("pptx", || Scenario::new_document(Kind::Presentation)),
        ("pdf", || Scenario::open("test/editing/mac-office-shape.pdf")),
    ];
    for (label, open_case) in cases {
        let mut s = open_case();
        assert!(s.with(|e, _| e.has_document && e.file_id != 0), "{label}: document open before close");
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert_eq!(s.window_count(), 1, "{label}: single-window close must not remove the window");
        assert!(s.with(|e, _| !e.has_document && e.file_name.is_none() && e.file_id == 0), "{label}: returned to start view");
        assert!(!mobile_os::is_mobile_os(), "{label}: is_mobile_os() remains false");
        drop(s);
    }
}

/// K0128 C4: in a single-window environment with unsaved edits, `CloseFile` asks to save (`close_window_after_confirm == false`),
/// キャンセル keeps the document and edits, and 保存しない returns to the start view without removing the window.
fn c4_single_window_close_file_dirty() {
    let _probe = buttons::Probe::new();
    let _single = ForcedSingleWindow::new();
    let mut s = screen(Kind::Workbook, 1000.0, false);
    s.type_text("hello");
    assert!(s.with(|e, _| e.is_dirty()));
    s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "save confirmation dialog opens");
    assert!(s.with(|e, _| !e.close_window_after_confirm), "single-window close must not close window after confirm");
    assert_eq!(s.window_count(), 1);
    buttons::click(&mut s, "save-confirm-cancel");
    s.settle();
    assert!(s.with(|e, _| e.has_document && !e.save_confirm_dialog_open && e.is_dirty()), "cancel keeps document and edits");
    assert_eq!(s.window_count(), 1);
    s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "asks again");
    buttons::click(&mut s, "save-confirm-discard");
    s.settle();
    assert_eq!(s.window_count(), 1, "discard must keep the window alive in single-window mode");
    assert!(s.with(|e, _| !e.has_document && !e.save_confirm_dialog_open), "returned to start view");
}

/// K0128 C5: in a single-window environment, `CloseFile` on the start view is a no-op and keeps the window alive.
fn c5_single_window_close_on_start() {
    let _single = ForcedSingleWindow::new();
    let mut s = Scenario::start_view();
    assert!(s.with(|e, _| !e.has_document));
    s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
    s.settle();
    assert_eq!(s.window_count(), 1, "start view close must keep the window alive in single-window mode");
    assert!(s.with(|e, _| !e.has_document));
}

/// K0128 C6: when a host is connected (`host::is_connected()`), `CloseFile` delegates to the host (K0037) even in single-window mode.
fn c6_host_connected_close_beats_single_window() {
    use crate::shell::host::{self, HostCapabilities, HostEvent, HostOptions, MemoryHost};
    use std::rc::Rc;

    let _single = ForcedSingleWindow::new();
    // 1. Clean document: host receives CloseRequested immediately, document stays shown (not start view).
    {
        let host = MemoryHost::new();
        let folder = host.add_folder(None, "Docs", true);
        let bytes = ibis_formats::blank_file(Kind::Document).expect("blank docx");
        let file = host.add_file(Some(&folder), "host.docx", &bytes);
        host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
        host.set_current(Some(&file));
        let mut s = Scenario::start_view();
        let version = host.version_of(&file).expect("version");
        s.update(|e, w, cx| e.host_load("host.docx".into(), bytes, version, Some(folder), false, None, true, w, cx).expect("host_load"));
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert!(host.events().contains(&HostEvent::CloseRequested), "clean host doc tells host to close: {:?}", host.events());
        assert!(s.with(|e, _| e.has_document), "clean host doc does not jump to start view");
        assert_eq!(s.window_count(), 1);
        drop(s);
        host::uninstall();
    }
    // 2. Dirty document: opens save confirmation bound to HostAfter::Close (not single-window start return).
    {
        let host = MemoryHost::new();
        let folder = host.add_folder(None, "Docs", true);
        let bytes = ibis_formats::blank_file(Kind::Workbook).expect("blank xlsx");
        let file = host.add_file(Some(&folder), "host.xlsx", &bytes);
        host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
        host.set_current(Some(&file));
        let mut s = Scenario::start_view();
        let version = host.version_of(&file).expect("version");
        s.update(|e, w, cx| e.host_load("host.xlsx".into(), bytes, version, Some(folder), false, None, true, w, cx).expect("host_load"));
        s.type_text("edited");
        assert!(s.with(|e, _| e.is_dirty()));
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.save_confirm_dialog_open), "dirty host doc asks to save");
        assert!(s.with(|e, _| e.host.after_confirm == Some(crate::shell::host_editor::HostAfter::Close)), "save dialog targets HostAfter::Close");
        assert!(s.with(|e, _| e.has_document), "dirty host doc stays open pending choice");
        drop(s);
        host::uninstall();
    }
}

/// K0128 C7: on desktop (`!is_mobile_os()`, `!is_single_window()`), `CloseFile` still closes the window
/// for clean documents, start view, dirty documents after discard, and closes only one view when multiple windows share a file.
fn c7_desktop_close_file_still_closes_window() {
    let _probe = buttons::Probe::new();
    assert!(!mobile_os::is_mobile_os() && !mobile_os::is_single_window());
    // (1) Clean document closes its window.
    {
        let mut s = Scenario::new_document(Kind::Document);
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert_eq!(s.window_count(), 0, "desktop clean doc closes window");
    }
    // (2) Start view closes its window.
    {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert_eq!(s.window_count(), 0, "desktop start view closes window");
    }
    // (3) Dirty document asks with `close_window_after_confirm == true` and closes on discard.
    {
        let mut s = screen(Kind::Workbook, 1000.0, false);
        s.type_text("dirty");
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.save_confirm_dialog_open && e.close_window_after_confirm), "desktop dirty close sets close_window_after_confirm");
        buttons::click(&mut s, "save-confirm-discard");
        s.settle();
        assert_eq!(s.window_count(), 0, "desktop dirty discard closes window");
    }
    // (4) Multiple windows sharing a workbook: closing one closes only that view and leaves the peer alive.
    {
        let mut s = Scenario::new_document(Kind::Workbook);
        s.menu("window.new-window");
        s.settle();
        assert_eq!(s.window_count(), 2, "second window opened on same workbook");
        s.update(|e, w, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx));
        s.settle();
        assert_eq!(s.window_count(), 1, "closing one shared window leaves the other alive");
    }
}
