// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0162 (design: `tasks/doc/test-design/K0162-mobile-dialog-close-no-soft-keyboard.md`; T numbers are the design's): closing a dialog does not bring the soft keyboard up when it was not up before the dialog
//! opened (the tap on the dialog's close button was taken for a tap on the text under it, K0091), and it is there again when it was. What the platform asks after a tap is `accepts_text_now`; the real keyboard is for the
//! simulators (T11-T13).
use super::k_kbd_close::{accepts, document, press_hide, pt, tap, text_screen_pos, workbook};
use crate::docx::scenarios::DocSteps;
use crate::shell::back_button::observe;
use crate::shell::dialog::InteractionLayer;
use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_formats::Kind;
use ibis_office_docx::ext::*;
use ibis_office_xlsx::ext::*;
use ibis_office_xlsx::scenarios::SheetSteps;
use std::rc::Rc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0162_t1_t7_t8_a_closed_keyboard_stays_closed_over_a_dialog_and_its_closing", closed_stays_closed),
        ("shell::k0162_t2_every_way_of_closing_leaves_the_keyboard_closed", every_way_of_closing),
        ("shell::k0162_t4_a_sheet_too", sheet),
        ("shell::k0162_t5_an_open_keyboard_is_back_after_the_dialog", open_comes_back),
        ("shell::k0162_a5_android_back_key_closes_modal_dialogs_and_keeps_keyboard_closed", a5_android_back_closes_modals),
        ("shell::k0162_a6_android_back_key_closes_all_eight_confirmation_layers", a6_android_back_closes_confirmations),
        ("shell::k0162_a7_android_back_key_closes_sheet_range_and_modeless_dialogs", a7_android_back_closes_sheet_range_and_modeless),
        ("shell::k0162_a8_android_back_closes_child_dialog_to_parent_only", a8_android_back_closes_child_to_parent),
        ("shell::k0162_a9_autofocus_dialogs_ok_cancel_x_back_never_show_keyboard", a9_autofocus_dialogs_all_close_paths),
        ("shell::k0162_a10_confirmation_and_modeless_taps_keep_keyboard_closed", a10_confirmation_and_modeless_taps),
        ("shell::k0162_a11_format_input_accepts_text_input_respects_overlays", a11_format_input_respects_overlays),
        ("shell::k0162_a12_open_keyboard_restores_and_hardware_keys_work_after_close", a12_restore_hardware_and_tap),
        ("shell::k0162_a13_migrated_dialogs_across_crates_close_cleanly", a13_migrated_dialogs_across_crates),
    ]
}

fn keyboard_closed(s: &mut Scenario) -> bool {
    s.with(|e, _| e.keyboard_closed)
}

fn open_settings(s: &mut Scenario) {
    s.menu("tools.settings");
    assert!(s.with(|e, _| e.dialog_is_modal()), "setup: the settings are a modal dialog");
}

/// A touch tap on the page, where the text is, while the dialog is over it (the finger on the dialog's button has the page's text under it).
fn tap_text_under_the_dialog(s: &mut Scenario) {
    let (id, _) = s.paragraph(0);
    let at = text_screen_pos(s, ibis_doc_model::FlowPos::new(id, 1));
    tap(s, pt(at.0, at.1));
}

/// T1, T7, T8: with the keyboard closed (the ⌄), a dialog opened, a finger on the text under it (the close button's place), and the dialog closed: the keyboard is still closed and the platform is told
/// "no text input"; a tap on the text afterwards asks for it (K0091).
fn closed_stays_closed() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _os = ForcedMobileOs::new();
    let mut s = document();
    press_hide(&mut s);
    assert!(keyboard_closed(&mut s) && !accepts(&mut s));
    open_settings(&mut s);
    tap_text_under_the_dialog(&mut s);
    assert!(keyboard_closed(&mut s), "T8: a tap with the dialog over the text does not allow the keyboard");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    assert!(!s.with(|e, _| e.dialog_is_modal()), "the dialog is closed");
    assert!(keyboard_closed(&mut s) && !accepts(&mut s), "T1: closed, the keyboard is not asked for");
    tap_text_under_the_dialog(&mut s);
    assert!(accepts(&mut s), "T7: a tap on the text asks for it again");
}

/// T2: by Esc, by the × and by the dialog's own close.
fn every_way_of_closing() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _os = ForcedMobileOs::new();
    for how in ["escape", "close"] {
        let mut s = document();
        press_hide(&mut s);
        open_settings(&mut s);
        tap_text_under_the_dialog(&mut s);
        if how == "escape" {
            s.key("escape");
        } else {
            s.update(|e, w, cx| e.close_dialog(w, cx));
        }
        s.settle();
        assert!(!s.with(|e, _| e.dialog_is_modal()), "{how}: closed");
        assert!(!accepts(&mut s), "{how}: the keyboard is not asked for");
    }
}

/// T4: a worksheet (a tap on a cell under the dialog).
fn sheet() {
    let mut s = workbook();
    press_hide(&mut s);
    open_settings(&mut s);
    let c = s.with(|e, _| e.cell_center(2, 2)).expect("a cell is on screen");
    tap(&mut s, c);
    assert!(keyboard_closed(&mut s), "a tap on a cell under the dialog does not allow the keyboard");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    assert!(!accepts(&mut s), "closed, the keyboard is not asked for");
}

/// T5 (D1 A): with the keyboard up before the dialog, it is up after it closes.
fn open_comes_back() {
    let mut s = document();
    assert!(accepts(&mut s), "setup: the keyboard is up");
    open_settings(&mut s);
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    assert!(accepts(&mut s), "T5: it is back after the dialog");
}

const PHONE_KBD: SoftKeyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };

fn mobile_screen(s: &mut Scenario) {
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = PHONE_KBD;
        cx.notify();
    });
    s.settle();
}

fn mobile_pivot_workbook() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-pivot-not-refreshed.xlsx");
    mobile_screen(&mut s);
    // A phone's 100% is 72 pixels an inch (#431); this is a phone's screen on the test's own system, whose 100% may be 96.
    s.update(|e, window, cx| e.set_zoom(Some(72.0 / crate::shell::editor::SHEET_PX_PER_INCH_AT_100), window, cx));
    s.settle();
    s.click_cell("A4");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = PHONE_KBD;
        cx.notify();
    });
    s.type_text("1");
    // Cancel the cell edit so A4 stays inside the pivot table cleanly while keeping soft_keyboard up for press_hide.
    s.key("escape");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        e.soft_keyboard = PHONE_KBD;
        cx.notify();
    });
    s.settle();
    s
}

fn mobile_presentation() -> Scenario {
    let mut s = Scenario::new_document(Kind::Presentation);
    mobile_screen(&mut s);
    s.update(|e, w, cx| {
        let id = e.document.ids().new_shape_id();
        let frame = ibis_doc_model::EmuRect::new(914_400, 914_400, 3_657_600, 914_400);
        e.execute(
            vec![ibis_doc_model::Command::InsertShape {
                slide: e.current_slide,
                shapes: vec![(0, ibis_doc_model::Shape::text_box(id, frame, "box"))],
            }],
            cx,
        );
        e.begin_text_edit(id, false, false, w, cx);
    });
    s.settle();
    s
}

/// Touch-tap a probed button via GPUI's real touch gesture pipeline (`TouchPhase::Started` -> 40ms -> `TouchPhase::Ended`, which synthesizes the tap press).
fn touch_button(s: &mut Scenario, id: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("button `{id}` not rendered"));
    s.finger_tap_at(b.center());
}

fn assert_editor_focused(s: &mut Scenario, label: &str) {
    let focused = s.update(|e, w, _| e.focus_handle.is_focused(w));
    assert!(focused, "{label}: focus returned to editor focus_handle");
}

/// A5 (R11, R1, R14): real `s.key("androidback")` closes modal dialogs across DOCX, XLSX, and PPTX without closing the document or showing the soft keyboard.
fn a5_android_back_closes_modals() {
    let _os = ForcedMobileOs::new();

    // 1-3: DOCX modals (`tools.settings`, `docx.paragraph.details`, `file.page-setup`)
    for menu_id in ["tools.settings", "docx.paragraph.details", "file.page-setup"] {
        observe::clear();
        let mut s = document();
        press_hide(&mut s);
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 {menu_id}: setup keyboard closed");
        s.menu(menu_id);
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.active), "A5 {menu_id}: modal opened");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A5 {menu_id}: AndroidBack reached back_button receiver");
        assert!(s.with(|e, _| !e.dialog_is_modal() && !e.dialog.active), "A5 {menu_id}: modal closed");
        assert!(s.with(|e, _| e.has_document), "A5 {menu_id}: document stays open");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 {menu_id}: keyboard stays closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A5 {menu_id}: platform input handler rejects text");
        drop(s);
    }

    // 4: XLSX modal (`xlsx.pivot-options`)
    {
        observe::clear();
        let mut s = mobile_pivot_workbook();
        press_hide(&mut s);
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 xlsx.pivot-options: setup keyboard closed");
        s.menu("xlsx.pivot-options");
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.active), "A5 xlsx.pivot-options: modal opened");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A5 xlsx.pivot-options: AndroidBack reached receiver");
        assert!(s.with(|e, _| !e.dialog_is_modal() && !e.dialog.active), "A5 xlsx.pivot-options: modal closed");
        assert!(s.with(|e, _| e.has_document), "A5 xlsx.pivot-options: workbook stays open");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 xlsx.pivot-options: keyboard stays closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A5 xlsx.pivot-options: platform input handler rejects text");
        drop(s);
    }

    // 5: PPTX modal (`file.page-setup` -> slide size dialog)
    {
        observe::clear();
        let mut s = mobile_presentation();
        press_hide(&mut s);
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 pptx/page-setup: setup keyboard closed");
        s.menu("file.page-setup");
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.active), "A5 pptx/page-setup: modal opened");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A5 pptx/page-setup: AndroidBack reached receiver");
        assert!(s.with(|e, _| !e.dialog_is_modal() && !e.dialog.active), "A5 pptx/page-setup: modal closed");
        assert!(s.with(|e, _| e.has_document), "A5 pptx/page-setup: presentation stays open");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A5 pptx/page-setup: keyboard stays closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A5 pptx/page-setup: platform input handler rejects text");
        drop(s);
    }
}

/// A6 (R11, R1, R14): real `s.key("androidback")` closes all 8 confirmation/message/About layers without closing the document or reopening the soft keyboard.
fn a6_android_back_closes_confirmations() {
    let _os = ForcedMobileOs::new();
    let cases: [(&str, InteractionLayer, fn(&mut Scenario)); 8] = [
        ("Save", InteractionLayer::Save, |s| { s.update(|e, _, cx| e.ask_to_save(false, cx)); }),
        ("Alert", InteractionLayer::Alert, |s| { s.update(|e, _, cx| e.show_alert("Alert".into(), "Body".into(), cx)); }),
        ("Ask", InteractionLayer::Ask, |s| { s.update(|e, _, cx| e.ask("Ask".into(), "Question".into(), Rc::new(|_, _| {}), cx)); }),
        ("About", InteractionLayer::About, |s| { s.update(|e, _, cx| e.show_about(cx)); }),
        ("Message", InteractionLayer::Message, |s| { s.update(|e, _, cx| e.show_panel_message("Notice".into(), cx)); }),
        ("CommentDelete", InteractionLayer::CommentDelete, |s| {
            s.update(|e, _, cx| {
                e.comment_delete = Some(crate::shell::comments::PendingDelete {
                    ui: Default::default(),
                    confirm: Rc::new(|_, _| {}),
                });
                cx.notify();
            });
        }),
        ("External", InteractionLayer::External, |s| {
            s.update(|e, _, cx| {
                e.office_path_confirm_dialog_open = true;
                cx.notify();
            });
        }),
        ("FileChanged", InteractionLayer::FileChanged, |s| {
            s.update(|e, _, cx| {
                e.watch.dialog = true;
                cx.notify();
            });
        }),
    ];

    for (name, expected_layer, open_fn) in cases {
        observe::clear();
        let mut s = document();
        press_hide(&mut s);
        open_fn(&mut s);
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), expected_layer, "A6 {name}: layer active");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A6 {name}: AndroidBack reached receiver");
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document, "A6 {name}: returned to Document layer");
        assert!(s.with(|e, _| e.has_document), "A6 {name}: document stays open");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A6 {name}: keyboard stays closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A6 {name}: platform input handler rejects text");
        drop(s);
    }
}

/// A7 (R12, R1, R14): real `s.key("androidback")` closes `SheetRange` and modeless dialogs (`go_to_panel`, `watch_window_panel`) without falling through to `back_to_start`.
fn a7_android_back_closes_sheet_range_and_modeless() {
    let _os = ForcedMobileOs::new();

    // 1: go_to_panel (modeless in DOCX)
    {
        observe::clear();
        let mut s = document();
        press_hide(&mut s);
        s.menu("edit.go-to");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_modal()), "A7 go_to: modeless dialog open");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A7 go_to: AndroidBack reached receiver");
        assert!(s.with(|e, _| !e.dialog.active && e.interaction_layer() == InteractionLayer::Document), "A7 go_to: closed");
        assert!(s.with(|e, _| e.has_document), "A7 go_to: document NOT closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A7 go_to: keyboard stays closed");
        drop(s);
    }

    // 2: watch_window_panel (modeless)
    {
        observe::clear();
        let mut s = workbook();
        press_hide(&mut s);
        s.menu("xlsx.watch-window");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_modal()), "A7 watch_window: modeless dialog open");
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A7 watch_window: AndroidBack reached receiver");
        assert!(s.with(|e, _| !e.dialog.active && e.interaction_layer() == InteractionLayer::Document), "A7 watch_window: closed");
        assert!(s.with(|e, _| e.has_document), "A7 watch_window: workbook NOT closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A7 watch_window: keyboard stays closed");
        drop(s);
    }

    // 3: SheetRange (range picker active inside Goal Seek)
    {
        observe::clear();
        let _probe = buttons::Probe::new();
        let mut s = workbook();
        press_hide(&mut s);
        s.update(|e, w, cx| e.open_goal_seek(w, cx));
        s.settle();
        buttons::click(&mut s, "goal_seek-p-formula");
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::SheetRange, "A7 SheetRange: active");
        // 1st Back: closes SheetRange picker back to its owner dialog (Goal Seek) without closing the workbook.
        let before = observe::presses();
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 1, "A7 SheetRange: 1st AndroidBack reached receiver");
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Settings, "A7 SheetRange: 1st Back exits range pick back to owner dialog");
        assert!(s.with(|e, _| e.has_document), "A7 SheetRange: workbook NOT closed after 1st Back");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A7 SheetRange: keyboard stays closed after 1st Back");

        // 2nd Back: closes the owner dialog (Goal Seek) to Document without closing the workbook.
        s.key("androidback");
        s.settle();
        assert_eq!(observe::presses(), before + 2, "A7 SheetRange: 2nd AndroidBack reached receiver");
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document, "A7 SheetRange: 2nd Back closed owner dialog to Document");
        assert!(s.with(|e, _| !e.dialog.active), "A7 SheetRange: dialog inactive");
        assert!(s.with(|e, _| e.has_document), "A7 SheetRange: workbook NOT closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A7 SheetRange: keyboard stays closed");
        drop(s);
    }
}

/// A8 (R11, R10, R1): nested parent/child dialog (`Paragraph` -> `Tabs`) closes child first on 1st `androidback` and parent on 2nd `androidback`.
fn a8_android_back_closes_child_to_parent() {
    let _os = ForcedMobileOs::new();
    observe::clear();
    let _probe = buttons::Probe::new();
    let mut s = document();
    press_hide(&mut s);
    s.menu("docx.paragraph.details");
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.parent.is_none()), "A8: parent opened");
    buttons::click(&mut s, "para-tabs");
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.parent.is_some()), "A8: child dialog stacked on parent");

    // 1st Back: closes child only, parent remains open.
    s.key("androidback");
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_modal() && e.dialog.parent.is_none()), "A8: 1st Back restored parent");
    assert!(s.with(|e, _| e.has_document), "A8: document stays open after 1st Back");

    // 2nd Back: closes parent, document remains open, keyboard stays closed.
    s.key("androidback");
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_modal() && !e.dialog.active), "A8: 2nd Back closed parent");
    assert!(s.with(|e, _| e.has_document), "A8: document stays open after 2nd Back");
    assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A8: keyboard stays closed");
    assert_ne!(s.text_input_accepted(), Some(true), "A8: platform input handler rejects text");
}

/// A9 (R1, R4, R8, R10, R13): auto-focus dialogs (`Page Setup`, `Align & Indent`, `Pivot Options`) closed via OK / Cancel / × / `androidback` never pop the soft keyboard.
fn a9_autofocus_dialogs_all_close_paths() {
    let _os = ForcedMobileOs::new();
    enum CloseWay { Ok(&'static str), Cancel(&'static str), X, Back }

    // DOCX Page Setup & Align & Indent (Paragraph)
    let docx_cases: [(&str, &str, &str, &str); 2] = [
        ("PageSetup", "file.page-setup", "page-setup-apply", "page-setup-close-target"),
        ("Paragraph", "docx.paragraph.details", "para-apply", "para-cancel"),
    ];
    for (name, menu_id, ok_id, cancel_id) in docx_cases {
        for (way_name, way) in [
            ("ok", CloseWay::Ok(ok_id)),
            ("cancel", CloseWay::Cancel(cancel_id)),
            ("x", CloseWay::X),
            ("back", CloseWay::Back),
        ] {
            let _probe = buttons::Probe::new();
            let mut s = document();
            press_hide(&mut s);
            s.menu(menu_id);
            s.settle();
            assert!(s.with(|e, _| e.dialog.active && e.sidebar_open), "A9 {name}/{way_name}: dialog open");
            if name == "Paragraph" && way_name == "ok" {
                // #261: Paragraph Apply keeps the dialog open with a message when nothing changed; toggle widow_control (defaults true) to false so OK applies and closes.
                s.update(|e, _, cx| e.toggle_paragraph_widow_control(false, cx));
            }
            match way {
                CloseWay::Ok(id) | CloseWay::Cancel(id) => touch_button(&mut s, id),
                CloseWay::X => touch_button(&mut s, crate::shell::chrome::PANEL_CLOSE_ID),
                CloseWay::Back => s.key("androidback"),
            }
            // K0221: Paragraph's primary button (`para-apply`) is now OK (applies and closes).
            let stays_open = false;
            // Check immediately after 1 painted frame (mirrors gpui-android's post-dispatch_frame check) AND after settle().
            s.advance_ms(16);
            if !stays_open {
                assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A9 {name}/{way_name} (1-frame): closed");
            }
            assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A9 {name}/{way_name} (1-frame): keyboard closed");
            assert_ne!(s.text_input_accepted(), Some(true), "A9 {name}/{way_name} (1-frame): no stale InputState accepting text");
            s.settle();
            if !stays_open {
                assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A9 {name}/{way_name} (settled): closed");
                assert_editor_focused(&mut s, &format!("A9 {name}/{way_name}"));
            }
            assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A9 {name}/{way_name} (settled): keyboard closed");
            assert_ne!(s.text_input_accepted(), Some(true), "A9 {name}/{way_name} (settled): platform input rejects text");
            drop(s);
        }
    }

    // XLSX Pivot Options
    for (way_name, way) in [
        ("ok", CloseWay::Ok("pivot-opt-ok")),
        ("cancel", CloseWay::Cancel("pivot-opt-cancel")),
        ("x", CloseWay::X),
        ("back", CloseWay::Back),
    ] {
        let _probe = buttons::Probe::new();
        let mut s = mobile_pivot_workbook();
        press_hide(&mut s);
        s.menu("xlsx.pivot-options");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.sidebar_open), "A9 PivotOptions/{way_name}: dialog open");
        match way {
            CloseWay::Ok(id) | CloseWay::Cancel(id) => touch_button(&mut s, id),
            CloseWay::X => touch_button(&mut s, crate::shell::chrome::PANEL_CLOSE_ID),
            CloseWay::Back => s.key("androidback"),
        }
        s.advance_ms(16);
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A9 PivotOptions/{way_name} (1-frame): closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A9 PivotOptions/{way_name} (1-frame): keyboard closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A9 PivotOptions/{way_name} (1-frame): no stale InputState");
        s.settle();
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A9 PivotOptions/{way_name} (settled): keyboard closed");
        assert_ne!(s.text_input_accepted(), Some(true), "A9 PivotOptions/{way_name} (settled): platform input rejects text");
        assert_editor_focused(&mut s, &format!("A9 PivotOptions/{way_name}"));
        drop(s);
    }
}

/// A10 (R4, R9): touch taps on confirmation dialogs and inside modeless dialog bounds keep the keyboard closed,
/// while taps OUTSIDE `SheetRange` bounds still pick sheet cells.
fn a10_confirmation_and_modeless_taps() {
    let _os = ForcedMobileOs::new();

    // (1) Confirmations: Ask, Alert, Save, About — tap over body text while open, then close.
    let conf_cases: [(&str, fn(&mut Scenario)); 4] = [
        ("Ask", |s| { s.update(|e, _, cx| e.ask("Ask".into(), "Confirm?".into(), Rc::new(|_, _| {}), cx)); }),
        ("Alert", |s| { s.update(|e, _, cx| e.show_alert("Alert".into(), "Message".into(), cx)); }),
        ("Save", |s| { s.update(|e, _, cx| e.ask_to_save(false, cx)); }),
        ("About", |s| { s.update(|e, _, cx| e.show_about(cx)); }),
    ];
    for (name, open_fn) in conf_cases {
        let mut s = document();
        press_hide(&mut s);
        open_fn(&mut s);
        s.settle();
        tap_text_under_the_dialog(&mut s);
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 {name}: tap under confirmation keeps keyboard closed");
        s.key("androidback");
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document, "A10 {name}: closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 {name}: stays closed after dismissal");
        drop(s);
    }

    // (1b) Open menu popup over body text (as tapping "Page Setup..." in the Layout menu on mobile):
    // tapping over body text while a menu is open must NOT flip `keyboard_closed` to false.
    {
        let mut s = document();
        press_hide(&mut s);
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_some()), "A10 menu: menu open");
        tap_text_under_the_dialog(&mut s);
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 menu: tap on menu item over body text keeps keyboard closed");
        drop(s);
    }

    // (2) Modeless dialogs (`go_to_panel` in DOCX, `watch_window_panel` in XLSX): tap inside `dialog.bounds` keeps keyboard closed.
    {
        let mut s = document();
        press_hide(&mut s);
        s.menu("edit.go-to");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_modal()), "A10 go_to: modeless open");
        let bounds = s.with(|e, _| e.dialog.lifted.or(e.dialog.bounds)).expect("go_to dialog bounds");
        tap(&mut s, bounds.center());
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 go_to: tap inside modeless bounds keeps keyboard closed");
        s.key("androidback");
        s.settle();
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 go_to: closed, keyboard stays closed");
        drop(s);
    }
    {
        let mut s = workbook();
        press_hide(&mut s);
        s.menu("xlsx.watch-window");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_modal()), "A10 watch_window: modeless open");
        let bounds = s.with(|e, _| e.dialog.lifted.or(e.dialog.bounds)).expect("watch_window dialog bounds");
        tap(&mut s, bounds.center());
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 watch_window: tap inside modeless bounds keeps keyboard closed");
        s.key("androidback");
        s.settle();
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 watch_window: closed, keyboard stays closed");
        drop(s);
    }

    // (3) `SheetRange`: tap inside `dialog.bounds` keeps keyboard closed, AND tap OUTSIDE `dialog.bounds` on a cell still picks the range.
    {
        let _probe = buttons::Probe::new();
        let mut s = workbook();
        press_hide(&mut s);
        s.update(|e, w, cx| e.open_goal_seek(w, cx));
        s.settle();
        buttons::click(&mut s, "goal_seek-p-formula");
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::SheetRange, "A10 SheetRange: active");
        let bounds = s.with(|e, _| e.dialog.lifted.or(e.dialog.bounds)).expect("SheetRange dialog bounds");
        tap(&mut s, bounds.center());
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A10 SheetRange: tap inside bounds keeps keyboard closed");

        // Re-enter SheetRange (tapping inside the picker bar confirmed/closed it) and tap a visible cell strictly outside dialog bounds to confirm range picking still works.
        if s.with(|e, _| e.interaction_layer()) != InteractionLayer::SheetRange {
            buttons::click(&mut s, "goal_seek-p-formula");
            s.settle();
            assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::SheetRange, "A10 SheetRange: re-opened for outside cell pick");
        }
        let mut outside_cell = None;
        for row in 1..25 {
            for col in 0..6 {
                if let Some(c) = s.with(|e, _| e.cell_center(col, row)) {
                    let ok = s.with(|e, _| {
                        e.workspace_bounds.is_some_and(|w| w.contains(&c))
                            && !e.dialog.bounds.is_some_and(|b| b.contains(&c))
                            && !e.dialog.lifted.is_some_and(|b| b.contains(&c))
                            && e.cell_under(c) == Some((col, row))
                    });
                    if ok {
                        outside_cell = Some((row, col, c));
                        break;
                    }
                }
            }
            if outside_cell.is_some() {
                break;
            }
        }
        let (row, col, cell_pt) = outside_cell.expect("a visible cell outside SheetRange dialog");
        s.finger_tap_at(cell_pt);
        s.settle();
        let formula_val = s.with(|e, cx| {
            e.sheet_state()
                .and_then(|st| st.panels.goal_seek.as_ref())
                .map(|p| p.formula.read(cx).value().to_string())
                .unwrap_or_default()
        });
        let expected_col = (b'A' + col as u8) as char;
        let expected_ref = format!("{expected_col}{}", row + 1);
        assert!(
            formula_val.contains(&expected_ref),
            "A10 SheetRange: tapping cell outside dialog picked `{expected_ref}`, got `{formula_val}`"
        );
        drop(s);
    }
}

/// A11 (R9): `FormatInput::accepts_text_input` (queried via `Window::text_input_accepted`) respects `keyboard_closed`, modal dialogs, and confirmation layers.
fn a11_format_input_respects_overlays() {
    let _os = ForcedMobileOs::new();
    let mut s = document();
    // On mobile OS, files open with `keyboard_closed = true` (K0153); tap body text to open the keyboard first.
    tap_text_under_the_dialog(&mut s);

    // (3) Open keyboard, no overlay -> Some(true)
    assert!(accepts(&mut s), "A11(3): setup accepts_text_now is true");
    assert_eq!(s.text_input_accepted(), Some(true), "A11(3): FormatInput::accepts_text_input returns true with open keyboard and no overlay");

    // (2a) Open keyboard + Alert confirmation -> not Some(true)
    // Hide the docked soft_keyboard overlay state (as the OS does when a non-input Alert takes over) while keeping `keyboard_closed == false`,
    // so `s.key("androidback")` hits step 3 (dismiss Alert) rather than step 1 (hide soft keyboard).
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard::HIDDEN;
        e.show_alert("Alert".into(), "Overlay".into(), cx);
    });
    s.settle();
    assert!(!accepts(&mut s), "A11(2a): accepts_text_now false over Alert");
    assert_ne!(s.text_input_accepted(), Some(true), "A11(2a): FormatInput rejects text over Alert");
    s.key("androidback");
    s.settle();
    assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document, "A11(2a): Alert dismissed");
    assert_eq!(s.text_input_accepted(), Some(true), "A11(2a): back to true after Alert closes");

    // (2b) Open keyboard + Ask confirmation -> not Some(true)
    s.update(|e, _, cx| e.ask("Ask".into(), "Overlay".into(), Rc::new(|_, _| {}), cx));
    s.settle();
    assert!(!accepts(&mut s), "A11(2b): accepts_text_now false over Ask");
    assert_ne!(s.text_input_accepted(), Some(true), "A11(2b): FormatInput rejects text over Ask");
    s.key("androidback");
    s.settle();

    // (2c) Open keyboard + modal dialog (`tools.settings`) -> FormatInput rejects text
    open_settings(&mut s);
    assert!(!accepts(&mut s), "A11(2c): accepts_text_now false over modal Settings");
    assert_ne!(s.text_input_accepted(), Some(true), "A11(2c): FormatInput rejects text over modal Settings");
    s.key("androidback");
    s.settle();

    // (1) Closed keyboard on document -> not Some(true)
    s.update(|e, _, cx| {
        e.soft_keyboard = PHONE_KBD;
        cx.notify();
    });
    s.settle();
    press_hide(&mut s);
    assert!(!accepts(&mut s), "A11(1): accepts_text_now false when keyboard_closed");
    assert_ne!(s.text_input_accepted(), Some(true), "A11(1): FormatInput rejects text when keyboard_closed");
}

/// A12 (R2, R3, R6, and R7 desktop check): open keyboard restores after closing dialogs, hardware keys type immediately after close, body tap reopens soft keyboard, and desktop stays unchanged.
fn a12_restore_hardware_and_tap() {
    // (1) R2: open keyboard restores after Page Setup (OK/Cancel/Back), Settings (Back), Alert (Back)
    {
        let _os = ForcedMobileOs::new();
        for (label, open_and_close) in [
            ("PageSetup-OK", 0u8),
            ("PageSetup-Cancel", 1),
            ("PageSetup-Back", 2),
            ("Settings-Back", 3),
            ("Alert-Back", 4),
        ] {
            let _probe = buttons::Probe::new();
            let mut s = document();
            tap_text_under_the_dialog(&mut s);
            assert!(accepts(&mut s), "A12(1) {label}: setup keyboard up");
            match open_and_close {
                0 => { s.menu("file.page-setup"); s.settle(); touch_button(&mut s, "page-setup-apply"); }
                1 => { s.menu("file.page-setup"); s.settle(); touch_button(&mut s, "page-setup-close-target"); }
                2 => {
                    s.menu("file.page-setup");
                    s.update(|e, _, cx| { e.soft_keyboard = SoftKeyboard::HIDDEN; cx.notify(); });
                    s.settle();
                    s.key("androidback");
                }
                3 => {
                    open_settings(&mut s);
                    s.update(|e, _, cx| { e.soft_keyboard = SoftKeyboard::HIDDEN; cx.notify(); });
                    s.settle();
                    s.key("androidback");
                }
                _ => {
                    s.update(|e, _, cx| { e.soft_keyboard = SoftKeyboard::HIDDEN; e.show_alert("A".into(), "B".into(), cx); });
                    s.settle();
                    s.key("androidback");
                }
            }
            s.settle();
            assert!(accepts(&mut s), "A12(1) {label}: R2 open keyboard restored after dialog close");
            drop(s);
        }
    }

    // (2) R3 & (3) R6: after Page Setup OK with keyboard closed, hardware key "x" types into body AND body tap reopens soft keyboard
    {
        let _os = ForcedMobileOs::new();
        let _probe = buttons::Probe::new();
        let mut s = document();
        let before_text = s.paragraph(0).1;
        press_hide(&mut s);
        s.menu("file.page-setup");
        s.settle();
        touch_button(&mut s, "page-setup-apply");
        s.settle();
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A12(2): keyboard still closed after OK");
        s.type_text("x");
        s.settle();
        let after_text = s.paragraph(0).1;
        assert!(after_text.contains('x') && after_text != before_text, "A12(2) R3: hardware key typed into body (`{before_text}` -> `{after_text}`)");

        // R6: tapping body text reopens the soft keyboard
        tap_text_under_the_dialog(&mut s);
        assert!(accepts(&mut s), "A12(3) R6: tap on body text after close reopens soft keyboard");
        drop(s);
    }

    // (4) A17④ / R7: desktop (no ForcedMobileOs) — closing Page Setup and Settings leaves body immediately typeable.
    {
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1000., 700.);
        s.settle();
        let (id, _) = s.paragraph(0);
        s.click_text(ibis_doc_model::FlowPos::new(id, 0));
        s.menu("file.page-setup");
        s.settle();
        buttons::click(&mut s, "page-setup-apply");
        s.settle();
        s.type_text("Z");
        s.settle();
        assert!(s.paragraph(0).1.contains('Z'), "A12(4) R7 desktop: immediate typing after Page Setup OK");

        s.menu("tools.settings");
        s.settle();
        s.key("escape");
        s.settle();
        s.type_text("Q");
        s.settle();
        assert!(s.paragraph(0).1.contains('Q'), "A12(4) R7 desktop: immediate typing after Settings Esc");
    }
}

/// A13 (R5, R10): representative migrated dialogs across all 4 crates (`shell`, `docx`, `xlsx`, `pptx`) close cleanly through `close_dialog`.
fn a13_migrated_dialogs_across_crates() {
    let _os = ForcedMobileOs::new();

    // shell: Replace Fonts (Cancel) & Rename File (Cancel)
    {
        let _probe = buttons::Probe::new();
        let mut s = document();
        press_hide(&mut s);
        s.menu("edit.replace-fonts");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "A13 shell/replace-fonts: open");
        touch_button(&mut s, "dialog-cancel");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A13 shell/replace-fonts: closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 shell/replace-fonts: keyboard closed");
        assert_editor_focused(&mut s, "A13 shell/replace-fonts");

        s.update(|e, w, cx| e.open_rename_file_dialog(w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "A13 shell/rename-file: open");
        touch_button(&mut s, "dialog-cancel");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A13 shell/rename-file: closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 shell/rename-file: keyboard closed");
        assert_editor_focused(&mut s, "A13 shell/rename-file");
        drop(s);
    }

    // docx: Page Setup (OK), Paragraph (Apply), Print (×), Link (Cancel)
    {
        let _probe = buttons::Probe::new();
        let mut s = document();
        press_hide(&mut s);
        for (label, menu_id, btn_id) in [
            ("docx/page-setup", "file.page-setup", "page-setup-apply"),
            ("docx/paragraph", "docx.paragraph.details", "para-cancel"),
            ("docx/print", "file.print", crate::shell::chrome::PANEL_CLOSE_ID),
            ("docx/link", "insert.link", "dialog-cancel"),
        ] {
            s.menu(menu_id);
            s.settle();
            assert!(s.with(|e, _| e.dialog.active), "A13 {label}: open");
            touch_button(&mut s, btn_id);
            s.settle();
            assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A13 {label}: closed");
            assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 {label}: keyboard closed");
            assert_editor_focused(&mut s, &format!("A13 {label}"));
        }
        drop(s);
    }

    // xlsx: Page Setup (×), Pivot Options (OK), Name Manager dialog (Cancel), Watch Window (×)
    {
        let _probe = buttons::Probe::new();
        let mut s = mobile_pivot_workbook();
        press_hide(&mut s);
        for (label, menu_id, btn_id) in [
            ("xlsx/page-setup", "file.page-setup", crate::shell::chrome::PANEL_CLOSE_ID),
            ("xlsx/pivot-options", "xlsx.pivot-options", "pivot-opt-ok"),
            ("xlsx/watch-window", "xlsx.watch-window", crate::shell::chrome::PANEL_CLOSE_ID),
        ] {
            s.menu(menu_id);
            s.settle();
            let diag = s.with(|e, _| (e.dialog.active, e.sidebar_open, e.dialog.key, e.status.clone(), e.selected_range()));
            assert!(diag.0, "A13 {label}: open; diag={diag:?}");
            touch_button(&mut s, btn_id);
            s.settle();
            // K0247 R2: `file.page-setup` opened while the auto pivot fields pane is visible restores that right pane on close;
            // dialogs that replaced/had no right pane close the sidebar completely.
            assert!(s.with(|e, _| !e.dialog.active && (label == "xlsx/page-setup" || !e.sidebar_open)), "A13 {label}: closed");
            assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 {label}: keyboard closed");
            assert_editor_focused(&mut s, &format!("A13 {label}"));
        }
        // Name Manager pane -> New Name modal dialog (`names_dialog`) -> Cancel (returns to pane, keeping sidebar per `keeps_sidebar_after_dialog`)
        s.menu("xlsx.name-manager");
        s.settle();
        buttons::click(&mut s, "names-add");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("names_dialog")), "A13 xlsx/names-dialog: open");
        touch_button(&mut s, "names-dialog-cancel");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active), "A13 xlsx/names-dialog: modal closed");
        assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 xlsx/names-dialog: keyboard closed");
        drop(s);
    }

    // pptx: Slide Size (Cancel), Properties (Apply)
    {
        let _probe = buttons::Probe::new();
        let mut s = mobile_presentation();
        press_hide(&mut s);
        for (label, menu_id, btn_id) in [
            ("pptx/slide-size", "file.page-setup", "pptx-size-apply"),
            ("pptx/properties", "file.info", "dialog-cancel"),
        ] {
            s.menu(menu_id);
            s.settle();
            assert!(s.with(|e, _| e.dialog.active), "A13 {label}: open");
            touch_button(&mut s, btn_id);
            s.settle();
            assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "A13 {label}: closed");
            assert!(keyboard_closed(&mut s) && !accepts(&mut s), "A13 {label}: keyboard closed");
            assert_editor_focused(&mut s, &format!("A13 {label}"));
        }
        drop(s);
    }
}
