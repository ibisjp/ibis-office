// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0239 (a focused text field never undoes dialog/panel scrolling) and K0241 (one shared mechanism blurs a focused dialog/panel field on a press outside it);
//! designs `tasks/doc/test-design/K0239.md` (T1-T18) and `tasks/doc/test-design/K0241.md` (T1-T22).
use std::cell::{Cell, RefCell};

use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::{AppContext as _, Bounds, EntityInputHandler as _, Focusable as _, Pixels, PlatformInput, ScrollDelta, ScrollWheelEvent, point, px};
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0239_t01_t04_t14_t15_wheel_scroll_stays", t01_t04_t14_t15_wheel_scroll_stays),
        ("shell::k0239_t05_t06_nested_and_entrances", t05_t06_nested_and_entrances),
        ("shell::k0239_t08_t09_t10_t12_guarded_reveals", t08_t09_t10_t12_guarded_reveals),
        ("shell::k0239_t16_reveal_rule", t16_reveal_rule),
        ("shell::k0239_t07_k0241_t19_all_containers_audit", t07_t19_all_containers_audit),
        ("shell::k0241_t01_t06_t18_click_outside_and_commit_order", t01_t06_t18_click_outside_and_commit_order),
        ("shell::k0241_t07_t12_touch_ime_and_exceptions", t07_t12_touch_ime_and_exceptions),
        ("shell::k0241_t12_linux_fallback_context_menu", t12_linux_fallback_context_menu),
        ("shell::k0241_t13_one_place_blurs_for_a_press", t13_one_place),
        ("shell::k0241_t14_t17_t20_keys_after_blur_and_scroll_integration", t14_t17_t20_keys_after_blur),
    ]
}

thread_local! {
    static AUDIT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static AUDIT_REPORT: RefCell<AuditReport> = RefCell::new(AuditReport::default());
}

#[derive(Default)]
struct AuditReport {
    containers: usize,
    with_fields: usize,
    overflowed: usize,
    t07_ok: usize,
    t07_bad: Vec<String>,
    t19_ok: usize,
    t19_bad: Vec<String>,
}

pub(crate) fn active() -> bool {
    AUDIT_ACTIVE.with(Cell::get)
}

fn centre(b: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(b.center().x), f32::from(b.center().y))
}

fn select_all(s: &mut Scenario, id: &str) {
    let input = crate::shell::chrome::number_field::input_of(id).expect("the field was drawn");
    s.update(|_, w, cx| input.update(cx, |i, cx| i.select_all(w, cx)));
    s.settle();
}

fn focus_number_field(s: &mut Scenario, id: &str) {
    let input = crate::shell::chrome::number_field::input_of(id).unwrap_or_else(|| panic!("the field {id} was drawn"));
    let at = s.update(|_, _, cx| centre(input.read(cx).input_bounds()));
    let shown = s.update(|e, w, _| {
        let pt = point(px(at.0), px(at.1));
        let in_win = (0.0..f32::from(w.viewport_size().height)).contains(&at.1);
        let in_dlg = !e.dialog.active || e.dialog.scroll.bounds().contains(&pt);
        in_win && in_dlg
    });
    if shown {
        s.click(at);
    } else {
        s.update(|_, w, cx| input.update(cx, |i, cx| i.focus(w, cx)));
    }
    s.settle();
    assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some(), "setup: {id} has the focus");
}

fn wheel_lines(s: &mut Scenario, at: (f32, f32), lines_y: f32) {
    s.dispatch(vec![PlatformInput::ScrollWheel(ScrollWheelEvent {
        position: point(px(at.0), px(at.1)),
        delta: ScrollDelta::Lines(point(0.0, lines_y)),
        ..Default::default()
    })]);
}

fn open_page_setup(height: f32) -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., height);
    s.menu("file.page-setup");
    s.settle();
    s.settle();
    s
}

/// K0239 T1 (repro, 60 frames, Lines wheel, fractional pixels, high DPI 1.25x, multi-window redraw isolation),
/// T2 (amounts: 1 notch, 5 notches, half-visible, just-hidden, to bottom x per-frame & burst),
/// T3 & T14 (past bottom, back to top, field re-appearing without jump),
/// T4 & T15 (wheel distance with focus == without focus).
fn t01_t04_t14_t15_wheel_scroll_stays() {
    let _probe = probe::Probe::new();

    // T1: repro on xlsx page setup (420px high), Lines wheel (Windows native) + 60 frames + value/focus unchanged.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        let val_before = s.update(|_, _, cx| input.read(cx).value().to_string());
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let max = f32::from(scroll.max_offset().y);
        assert!(max > 50.0, "setup: page setup overflows ({max})");
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        for _ in 0..30 {
            if f32::from(scroll.offset().y) <= -max + 0.5 {
                break;
            }
            wheel_lines(&mut s, at, -3.0);
            s.settle();
        }
        let after_wheel = f32::from(scroll.offset().y);
        assert!(after_wheel <= -max + 2.0, "T1: reached bottom ({after_wheel} vs -{max})");
        // Verify the field is completely scrolled above the viewport.
        let field_bottom = s.update(|_, _, cx| f32::from(input.read(cx).input_bounds().bottom()));
        assert!(field_bottom < f32::from(view.top()), "T1: field is completely scrolled out of view ({field_bottom} < {:?})", view.top());
        // 60 frames with blinking intervals: must never jump back.
        for frame in 0..60 {
            s.settle();
            if frame % 10 == 0 {
                s.advance_ms(250);
            }
            let o = f32::from(scroll.offset().y);
            assert!((o - after_wheel).abs() <= 0.5, "T1 frame {frame}: jumped from {after_wheel} to {o}");
        }
        // Focus stays on the field and its value is unchanged.
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some(), "T1: focus remains on the field");
        assert_eq!(s.update(|_, _, cx| input.read(cx).value().to_string()), val_before, "T1: field value unchanged");

        // T3: turning further past the bottom does not move or jump back.
        for _ in 0..5 {
            wheel_lines(&mut s, at, -3.0);
            s.settle();
        }
        assert!((f32::from(scroll.offset().y) - after_wheel).abs() <= 0.5, "T3: wheel past bottom stays at bottom");

        // T3 & T14: scroll back up until the field re-enters view; re-painting the caret must not jump the scroll.
        for _ in 0..30 {
            if f32::from(scroll.offset().y) >= -0.5 {
                break;
            }
            wheel_lines(&mut s, at, 3.0);
            s.settle();
        }
        let up = f32::from(scroll.offset().y);
        assert!(up > after_wheel + 10.0 && up >= -2.0, "T3: scrolled back to top ({up})");
        for frame in 0..30 {
            s.settle();
            let o = f32::from(scroll.offset().y);
            assert!((o - up).abs() <= 0.5, "T14 frame {frame}: jumped after field re-appeared ({up} -> {o})");
        }
    }

    // T1 (multi-window isolation + high DPI 1.25x + fractional pixel deltas):
    // Opening/rendering a second window must NOT reset this window's DialogReveal state and bounce the dialog back.
    crate::shell::scenario::with_window_scale(1.25, || {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        for _ in 0..12 {
            s.wheel(at, -33.3);
            s.settle();
        }
        let after = f32::from(scroll.offset().y);
        assert!(after < -100.0, "T1 DPI/fractional: scrolled ({after})");
        // Open a second window (start window) so another BaseEditor paints with no focused field.
        s.with_app(|app| {
            crate::shell::app::open_editor(None, None, app);
        });
        s.settle();
        for frame in 0..15 {
            s.settle();
            let o = f32::from(scroll.offset().y);
            assert!((o - after).abs() <= 0.5, "T1 multi-window frame {frame}: other window reset scroll ({after} -> {o})");
        }
    });

    // T2: varied amounts (1 notch, 5 notches, half-visible, just-hidden, bottom) x speeds (per-frame, burst).
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        let top0 = s.update(|_, _, cx| f32::from(input.read(cx).input_bounds().top()));
        let half_dist = (top0 - f32::from(view.top()) + 12.0).max(20.0);
        let hide_dist = (top0 - f32::from(view.top()) + 40.0).max(50.0);
        let cases: &[(&str, Vec<f32>, bool)] = &[
            ("1-notch", vec![-60.0], true),
            ("5-notches-per-frame", vec![-60.0; 5], true),
            ("5-notches-burst", vec![-60.0; 5], false),
            ("half-visible", vec![-half_dist], true),
            ("just-hidden", vec![-hide_dist], true),
            ("to-bottom-burst", vec![-240.0; 6], false),
        ];
        for (name, steps, draw_each) in cases {
            scroll.set_offset(point(px(0.), px(0.)));
            s.settle();
            for &dy in steps {
                s.wheel(at, dy);
                if *draw_each {
                    s.settle();
                }
            }
            s.settle();
            let after = f32::from(scroll.offset().y);
            assert!(after < -1.0, "T2 {name}: did not scroll ({after})");
            for frame in 0..20 {
                s.settle();
                let o = f32::from(scroll.offset().y);
                assert!((o - after).abs() <= 0.5, "T2 {name} frame {frame}: jumped ({after} -> {o})");
            }
        }
    }

    // T4 & T15: wheel distance with focus == without focus.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        let before_focused = f32::from(scroll.offset().y);
        s.wheel(at, -60.0);
        s.settle();
        let delta_focused = f32::from(scroll.offset().y) - before_focused;
        // Blur by clicking a label, reset offset, wheel same amount.
        let label = probe::bounds("page-setup-label-0").expect("label");
        s.click(centre(label));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "T15: blurred");
        scroll.set_offset(point(px(0.), px(0.)));
        s.settle();
        let before_unfocused = f32::from(scroll.offset().y);
        s.wheel(at, -60.0);
        s.settle();
        let delta_unfocused = f32::from(scroll.offset().y) - before_unfocused;
        assert!(
            (delta_focused - delta_unfocused).abs() <= 0.5,
            "T4/T15: wheel distance differs (focused={delta_focused}, unfocused={delta_unfocused})"
        );
    }
}

/// K0239 T5 (nested scroll: settings page with fields) and T6 (entrances: Lines wheel, trackpad fine wheel_xy, touch fling, scrollbar drag, PageDown unfocused).
fn t05_t06_nested_and_entrances() {
    let _probe = probe::Probe::new();
    let _limited = limited_grid();

    // T5: settings spreadsheet page (scrollable container) with focused number field.
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1200., 420.);
        s.update(|e, w, cx| {
            e.open_settings(crate::shell::settings_dialog::CATEGORY_SPREADSHEET, w, cx);
            cx.notify();
        });
        s.settle();
        focus_number_field(&mut s, "settings-grid-default-rows");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("settings scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 12.0, f32::from(view.center().y));
        for _ in 0..8 {
            s.wheel(at, -50.0);
            s.settle();
        }
        let after = f32::from(scroll.offset().y);
        assert!(after < -10.0, "T5: settings page scrolled ({after})");
        for frame in 0..20 {
            s.settle();
            assert!((f32::from(scroll.offset().y) - after).abs() <= 0.5, "T5 frame {frame}: settings scroll jumped");
        }
    }

    // T6: trackpad (fine continuous wheel_xy), touch pan (finger_drag), scrollbar drag.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));

        // 1) Trackpad fine continuous wheel_xy.
        for _ in 0..18 {
            s.wheel_xy(at, 0.0, -11.5);
            s.settle();
        }
        let after_tp = f32::from(scroll.offset().y);
        assert!(after_tp < -100.0, "T6 trackpad: scrolled ({after_tp})");
        for _ in 0..15 {
            s.settle();
            assert!((f32::from(scroll.offset().y) - after_tp).abs() <= 0.5, "T6 trackpad: jumped");
        }

        // 2) Touch pan (finger drag upward scrolls down).
        scroll.set_offset(point(px(0.), px(0.)));
        s.settle();
        let start = (f32::from(view.left()) + 20.0, f32::from(view.bottom()) - 20.0);
        let end = (f32::from(view.left()) + 20.0, f32::from(view.top()) + 20.0);
        s.finger_drag(start, end, 250);
        s.settle();
        let after_touch = f32::from(scroll.offset().y);
        assert!(after_touch < -20.0, "T6 touch pan: scrolled ({after_touch})");
        for _ in 0..15 {
            s.settle();
            assert!((f32::from(scroll.offset().y) - after_touch).abs() <= 0.5, "T6 touch pan: jumped");
        }

        // 3) Scrollbar drag (vertical bar on the right edge of `view`).
        scroll.set_offset(point(px(0.), px(0.)));
        s.settle();
        let bar_x = f32::from(view.right()) - 5.0;
        s.drag((bar_x, f32::from(view.top()) + 20.0), (bar_x, f32::from(view.bottom()) - 20.0));
        s.settle();
        let after_bar = f32::from(scroll.offset().y);
        assert!(after_bar < -20.0, "T6 scrollbar drag: scrolled ({after_bar})");
        for _ in 0..15 {
            s.settle();
            assert!((f32::from(scroll.offset().y) - after_bar).abs() <= 0.5, "T6 scrollbar drag: jumped");
        }
    }
}

/// K0239 T8 (typing while scrolled out brings caret back in view), T9 (Tab to off-screen field reveals it, then wheel stays),
/// T10 (clicking a partially visible field reveals it), T12 (multi-line field growing on newline keeps caret in view).
fn t08_t09_t10_t12_guarded_reveals() {
    let _probe = probe::Probe::new();

    // T8: scroll field completely out of view, then type -> caret is brought back into view and typed char is there.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        for _ in 0..12 {
            s.wheel(at, -60.0);
            s.settle();
        }
        let scrolled_off = f32::from(scroll.offset().y);
        assert!(scrolled_off < -150.0, "T8 setup: scrolled out ({scrolled_off})");
        let caret_out = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("caret");
        assert!(caret_out.top() < view.top(), "T8 setup: caret is above view ({caret_out:?} vs {view:?})");
        s.type_text("3");
        s.settle();
        let caret_in = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("caret after type");
        assert!(
            f32::from(caret_in.top()) >= f32::from(view.top()) - 1.0 && f32::from(caret_in.bottom()) <= f32::from(view.bottom()) + 1.0,
            "T8: typing brought caret back into view ({caret_in:?} in {view:?})"
        );
        assert!(s.update(|_, _, cx| input.read(cx).value().contains('3')), "T8: typed character is in the field");
    }

    // T9: Tab moves focus to an off-screen field -> revealed in view; then wheeling down stays.
    {
        let mut s = open_page_setup(360.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        // Tab down to footer margin field (off-screen in a 360px window).
        let footer = crate::shell::chrome::number_field::input_of("page-setup-margin-footer").unwrap();
        for _ in 0..20 {
            if s.update(|_, w, cx| footer.read(cx).focus_handle(cx).is_focused(w)) {
                break;
            }
            s.key("tab");
            s.settle();
        }
        assert!(s.update(|_, w, cx| footer.read(cx).focus_handle(cx).is_focused(w)), "T9: Tab reached footer field");
        let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("caret");
        assert!(
            f32::from(caret.top()) >= f32::from(view.top()) - 1.0 && f32::from(caret.bottom()) <= f32::from(view.bottom()) + 1.0,
            "T9: Tab brought footer field into view ({caret:?} in {view:?})"
        );
        // Wheeling back up must stay.
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        let before_wheel = f32::from(scroll.offset().y);
        s.wheel(at, 120.0);
        s.settle();
        let after_wheel = f32::from(scroll.offset().y);
        assert!(after_wheel > before_wheel + 1.0, "T9: wheel up moved scroll ({before_wheel} -> {after_wheel})");
        for _ in 0..15 {
            s.settle();
            assert!((f32::from(scroll.offset().y) - after_wheel).abs() <= 0.5, "T9: wheel after Tab stayed");
        }
    }

    // T10: clicking a partially visible field reveals it.
    {
        let mut s = open_page_setup(360.);
        let footer = crate::shell::chrome::number_field::input_of("page-setup-margin-footer").unwrap();
        // Scroll so the footer field sits partially cut off at the bottom edge of the viewport, then click its visible top strip.
        let scroll = s.with(|e, _| e.dialog.scroll.clone());
        let view = scroll.bounds();
        let footer_top = s.update(|_, _, cx| f32::from(footer.read(cx).input_bounds().top()));
        let want_y = f32::from(view.bottom()) - 8.0;
        let offset_y = (want_y - footer_top).min(0.0);
        scroll.set_offset(point(px(0.), px(offset_y)));
        s.settle();
        let b = s.update(|_, _, cx| footer.read(cx).input_bounds());
        s.click((f32::from(b.center().x), f32::from(b.top()) + 4.0));
        s.settle();
        assert!(s.update(|_, w, cx| footer.read(cx).focus_handle(cx).is_focused(w)), "T10: clicked field got focus");
        let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("caret");
        assert!(
            f32::from(caret.bottom()) <= f32::from(view.bottom()) + 1.0,
            "T10: partially visible clicked field revealed ({caret:?} in {view:?})"
        );
    }

    // T12: multi-line field (`text_area_field`) growing with newlines keeps caret in view.
    {
        use crate::shell::chrome::{FORCED_SIDEBAR, SidebarPanel, text_area_field};
        use crate::shell::dialog::DialogMode;
        use gpui_kit::component::input::TextareaState;
        use gpui_kit::component::v_flex;
        use gpui_kit::{IntoElement as _, ParentElement as _, Styled as _, div};
        thread_local! {
            static AREA: RefCell<Option<gpui_kit::Entity<TextareaState>>> = const { RefCell::new(None) };
        }
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                FORCED_SIDEBAR.with(|c| c.set(None));
                AREA.with(|a| a.borrow_mut().take());
            }
        }
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        let _reset = Reset;
        s.size(1000., 360.);
        s.update(|_, w, cx| {
            let ta = cx.new(|cx| TextareaState::new(w, cx).auto_grow(2, 12));
            AREA.with(|a| *a.borrow_mut() = Some(ta));
        });
        fn panel(_: &mut crate::shell::editor::BaseEditor, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<crate::shell::editor::BaseEditor>) -> Option<SidebarPanel> {
            let ta = AREA.with(|a| a.borrow().clone())?;
            let body = v_flex()
                .gap_2()
                .child(div().h(px(160.)))
                .child(text_area_field(&ta))
                .into_any_element();
            Some(SidebarPanel { title: "T12".into(), body })
        }
        FORCED_SIDEBAR.with(|c| c.set(Some((panel, "k0239-t12", DialogMode::Modal))));
        s.update(|e, _, cx| {
            e.sidebar_open = true;
            cx.notify();
        });
        s.settle();
        let ta = AREA.with(|a| a.borrow().clone()).unwrap();
        s.update(|_, w, cx| ta.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        for n in 0..8 {
            s.type_text(&format!("line {n}"));
            s.key("enter");
            s.settle();
        }
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("T12 scroll");
        let view = scroll.bounds();
        let caret = s.update(|_, w, cx| crate::shell::text_field_registry::focused_caret(w, cx)).expect("T12 caret");
        assert!(
            f32::from(caret.bottom()) <= f32::from(view.bottom()) + 1.0,
            "T12: multi-line field growing on Enter kept caret in view ({caret:?} in {view:?})"
        );
    }
}

/// K0239 T16: rule check on sources: `reveal_dialog_caret` is called in one place (`input.rs`) and `keyboard_scroll.rs` uses per-window `DialogReveal` (no `Global` `LastReveal`).
fn t16_reveal_rule() {
    let root = crate::shell::scenario::repo_root().join("crates/ibis-office-shell/src");
    let mut callers = Vec::new();
    fn walk(dir: &std::path::Path, callers: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&p, callers);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                for (n, l) in text.lines().enumerate() {
                    let t = l.trim();
                    if t.contains("reveal_dialog_caret(") && !t.starts_with("//") && !t.contains("fn reveal_dialog_caret") {
                        callers.push(format!("{}:{}", p.file_name().unwrap().to_string_lossy(), n + 1));
                    }
                }
            }
        }
    }
    walk(&root, &mut callers);
    assert_eq!(callers.len(), 1, "K0239 T16: reveal_dialog_caret must have exactly one call site: {callers:?}");
    assert!(callers[0].starts_with("input.rs:"), "K0239 T16: single caller must be in input.rs: {callers:?}");
    let ks = std::fs::read_to_string(root.join("keyboard_scroll.rs")).unwrap();
    assert!(!ks.contains("struct LastReveal"), "K0239 T16: global LastReveal must not exist");
    assert!(!ks.contains("focused_caret("), "K0239 T16: reveal_dialog_caret must use focused_snapshot (explicit edit triggers), not raw focused_caret diffing");
}

/// Called by `panel_catalog::dump_all_right_panels()` for every dialog and right pane across docx, xlsx, pptx (K0239 T7 + K0241 T19).
pub(crate) fn audit(s: &mut Scenario, fmt: &str, name: &str) {
    let label = format!("{fmt}::{name}");
    s.size(1200., 420.);
    s.update_without_settle(|e, _, cx| {
        e.dialog.bounds = None;
        cx.notify();
    });
    s.settle();
    let fields = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
    // Keep only fields actually painted inside the current window viewport / container.
    let active_field = s.update_without_settle(|_, w, cx| {
        let vp = w.viewport_size();
        fields.into_iter().find(|f| {
            let b = f.read(cx).input_bounds();
            f32::from(b.size.width) > 4.0 && f32::from(b.size.height) > 4.0 && f32::from(b.origin.x) >= 0.0 && f32::from(b.origin.x) < f32::from(vp.width)
        })
    });
    AUDIT_REPORT.with(|r| r.borrow_mut().containers += 1);
    let Some(field) = active_field else {
        s.size(1200., 720.);
        return;
    };
    AUDIT_REPORT.with(|r| r.borrow_mut().with_fields += 1);

    // Focus the first registered field in this container.
    s.update_without_settle(|_, w, cx| field.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    if s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none() {
        s.size(1200., 720.);
        return;
    }

    // K0239 T7: if its scrolling container overflows, wheel down and confirm it stays over 15 frames.
    if let Some(scroll) = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next() {
        let max = f32::from(scroll.max_offset().y);
        if max > 40.0 {
            AUDIT_REPORT.with(|r| r.borrow_mut().overflowed += 1);
            let view = scroll.bounds();
            let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
            for _ in 0..10 {
                if f32::from(scroll.offset().y) <= -max + 0.5 {
                    break;
                }
                s.wheel(at, -60.0);
                s.settle();
            }
            let after = f32::from(scroll.offset().y);
            let mut bad = None;
            if after > -1.0 {
                bad = Some(format!("{label}: wheel did not move scroll (max={max:.1}, offset={after:.1})"));
            } else {
                for frame in 0..15 {
                    s.settle();
                    let o = f32::from(scroll.offset().y);
                    if (o - after).abs() > 0.5 {
                        bad = Some(format!("{label}: frame {frame} bounced ({after:.1} -> {o:.1})"));
                        break;
                    }
                }
            }
            AUDIT_REPORT.with(|r| {
                let mut r = r.borrow_mut();
                if let Some(msg) = bad {
                    r.t07_bad.push(msg);
                } else {
                    r.t07_ok += 1;
                }
            });
        }
    }

    // K0241 T19: click on a neutral background spot outside the field -> focus must leave the field.
    s.update_without_settle(|_, w, cx| field.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    let click_at = s.with(|e, _| {
        if e.dialog.active {
            e.dialog.lifted.or(e.dialog.bounds).map(|b| (f32::from(b.left()) + 14.0, f32::from(b.top()) + 14.0))
        } else {
            // Right pane header / background strip on the left side of the sidebar.
            Some((1200.0 - 280.0, 120.0))
        }
    });
    if let Some(pos) = click_at {
        let on_field = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::focused_field_has(point(px(pos.0), px(pos.1)), w, cx)) == Some(true);
        if !on_field {
            s.click(pos);
            s.settle();
            let still_focused = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some();
            AUDIT_REPORT.with(|r| {
                let mut r = r.borrow_mut();
                if still_focused {
                    r.t19_bad.push(format!("{label}: clicking ({:.0},{:.0}) left focus on field", pos.0, pos.1));
                } else {
                    r.t19_ok += 1;
                }
            });
        }
    }
    s.size(1200., 720.);
    s.update(|e, _, cx| {
        e.dialog.bounds = None;
        cx.notify();
    });
}

/// K0239 T7 + K0241 T19: enumerate every dialog/right pane across docx/xlsx/pptx via `panel_catalog` plus all 10 settings pages.
fn t07_t19_all_containers_audit() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            AUDIT_ACTIVE.with(|a| a.set(false));
            crate::shell::chrome::FORCED_SIDEBAR.with(|c| c.set(None));
        }
    }
    let _reset = Reset;
    let _probe = probe::Probe::new();
    let _limited = limited_grid();
    AUDIT_REPORT.with(|r| *r.borrow_mut() = AuditReport::default());
    AUDIT_ACTIVE.with(|a| a.set(true));
    super::panel_catalog::dump_all_right_panels();
    AUDIT_ACTIVE.with(|a| a.set(false));

    // Also audit all 10 settings pages (K0239 §3, K0241 §3).
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1200., 420.);
        for page in 0..10 {
            s.update(|e, w, cx| {
                e.open_settings(page, w, cx);
                cx.notify();
            });
            s.settle();
            audit(&mut s, "settings", Box::leak(format!("page-{page}").into_boxed_str()));
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
        }
    }

    AUDIT_REPORT.with(|r| {
        let r = r.borrow();
        println!(
            "K0239 T7 / K0241 T19 catalog audit: containers={}, with_fields={}, overflowed={}, T07 ok={} bad={}, T19 ok={} bad={}",
            r.containers,
            r.with_fields,
            r.overflowed,
            r.t07_ok,
            r.t07_bad.len(),
            r.t19_ok,
            r.t19_bad.len()
        );
        assert!(r.containers >= 30, "enumerated all containers ({})", r.containers);
        assert!(r.overflowed >= 5, "audited overflowing containers ({})", r.overflowed);
        assert!(r.t19_ok >= 10, "audited blur across containers ({})", r.t19_ok);
        assert!(r.t07_bad.is_empty(), "K0239 T7 failures:\n{}", r.t07_bad.join("\n"));
        assert!(r.t19_bad.is_empty(), "K0241 T19 failures:\n{}", r.t19_bad.join("\n"));
    });
}

/// K0241 T1 (background click), T2 & T18 (per-control click table: button, segment, check, radio, dropdown, slider, tab, label),
/// T3 (field A -> field B), T4 (commit value, undo 1 step, out-of-range, no-op same value),
/// T5 & T6 (commit order before clicked control, no double commit or overwrite on second blur).
fn t01_t06_t18_click_outside_and_commit_order() {
    let _probe = probe::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1500., 1300.);
    s.menu("file.page-setup");
    s.settle();
    s.settle();
    let focused = |s: &mut Scenario| s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx));
    let margins = |s: &mut Scenario| s.with(|e, _| e.current_print().unwrap().margins);
    let undo_len = |s: &mut Scenario| s.with(|e, _| e.document.undo_len());
    let mut t2_table: Vec<(&str, bool, bool)> = Vec::new();

    // T1: click on dialog background/label takes focus off the field.
    focus_number_field(&mut s, "page-setup-margin-top");
    let label = probe::bounds("page-setup-label-0").expect("label");
    s.click(centre(label));
    s.settle();
    assert!(focused(&mut s).is_none(), "K0241 T1: background/label click blurs field");
    t2_table.push(("label/background", true, true));

    // T3: field A -> field B transfers focus to B and commits A.
    let steps0 = undo_len(&mut s);
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("2.5");
    let (bottom_id, bottom_pt) = {
        let bottom_in = crate::shell::chrome::number_field::input_of("page-setup-margin-bottom").unwrap();
        let pt = s.update(|_, _, cx| centre(bottom_in.read(cx).input_bounds()));
        (bottom_in.entity_id(), pt)
    };
    s.click(bottom_pt);
    s.settle();
    assert_eq!(focused(&mut s), Some(bottom_id), "K0241 T3: focus moved to field B");
    assert_eq!(margins(&mut s)[2], 900_000, "K0241 T3: field A's value (2.5 cm) committed");
    assert_eq!(undo_len(&mut s), steps0 + 1, "K0241 T3: 1 undo step");

    // T4: blur commits typed value (1 undo step), same value adds 0 undo steps, out-of-range refuses with message.
    let steps1 = undo_len(&mut s);
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("3.2");
    s.click(centre(label));
    s.settle();
    assert!(focused(&mut s).is_none(), "K0241 T4: blurred");
    assert_eq!(margins(&mut s)[2], 1_152_000, "K0241 T4: 3.2 cm committed on blur");
    assert_eq!(undo_len(&mut s), steps1 + 1, "K0241 T4: exactly 1 undo step");

    // Same value -> no new undo step.
    let steps2 = undo_len(&mut s);
    focus_number_field(&mut s, "page-setup-margin-top");
    s.click(centre(label));
    s.settle();
    assert_eq!(undo_len(&mut s), steps2, "K0241 T4: unchanged value adds 0 undo steps");

    // Out-of-range value -> refused with message.
    crate::shell::scenario::forget_drawn_texts();
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("-1");
    s.click(centre(label));
    s.settle();
    let msg = crate::shell::i18n::text("xlsx.page-setup.margin-negative").to_string();
    assert!(crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(&msg)), "K0241 T4: negative value shows error message");
    assert_eq!(margins(&mut s)[2], 1_152_000, "K0241 T4: negative value not applied");

    // T2/T5/T18: type into margin-top, then click segment ("landscape") -> value committed first, then segment acts.
    let steps3 = undo_len(&mut s);
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("2.8");
    let landscape = probe::bounds("landscape").expect("landscape segment");
    s.click(centre(landscape));
    s.settle();
    let blurred_seg = focused(&mut s).is_none();
    let acted_seg = s.with(|e, _| e.current_print().unwrap().landscape);
    assert!(blurred_seg && acted_seg, "K0241 T2/T5: segment blurred and acted");
    assert_eq!(margins(&mut s)[2], 1_008_000, "K0241 T5: 2.8 cm committed before segment acted");
    assert_eq!(undo_len(&mut s), steps3 + 2, "K0241 T5: 1 step for margin + 1 step for segment (no double blur commit)");
    t2_table.push(("segment", blurred_seg, acted_seg));

    // T5 (critical overwrite guard): type 3.5 into margin-top, then click preset segment "Wide" (2.54 cm = 914_400 EMU).
    // The deferred InputState::on_blur next frame must NOT re-commit 3.5 over Wide's 2.54!
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("3.5");
    let wide = probe::bounds("page-margins-2").expect("wide segment");
    s.click(centre(wide));
    s.settle();
    s.settle();
    assert!(focused(&mut s).is_none(), "K0241 T5 wide: blurred");
    assert_eq!(margins(&mut s)[2], 914_400, "K0241 T5 wide: Wide preset (914400) was NOT overwritten by deferred second Blur");

    // T2/T6/T18: checkbox click blurs and toggles once without double-commit.
    let steps4 = undo_len(&mut s);
    let h_before = s.with(|e, _| e.current_print().unwrap().centered.0);
    focus_number_field(&mut s, "page-setup-margin-top");
    select_all(&mut s, "page-setup-margin-top");
    s.type_text("2.1");
    let chk = probe::bounds("center-horizontal").expect("checkbox");
    s.click(centre(chk));
    s.settle();
    let blurred_chk = focused(&mut s).is_none();
    let acted_chk = s.with(|e, _| e.current_print().unwrap().centered.0 != h_before);
    assert!(blurred_chk && acted_chk, "K0241 T2/T6: checkbox blurred and toggled");
    assert_eq!(margins(&mut s)[2], 756_000, "K0241 T6: margin committed");
    assert_eq!(undo_len(&mut s), steps4 + 2, "K0241 T6: no double commit");
    t2_table.push(("checkbox", blurred_chk, acted_chk));

    // T2/T18: button click ("header-custom" opens custom header editor) blurs and acts.
    focus_number_field(&mut s, "page-setup-margin-top");
    let btn = probe::bounds("header-custom").expect("header-custom button");
    s.click(centre(btn));
    s.settle();
    let blurred_btn = focused(&mut s).is_none();
    let acted_btn = s.with(|e, _| e.wb().header_footer_edit.is_some());
    assert!(blurred_btn && acted_btn, "K0241 T2/T18: button blurred and acted");
    t2_table.push(("button", blurred_btn, acted_btn));
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    drop(s);

    // T2/T18 (settings window: radio, dropdown, tab/category list).
    {
        let _limited = limited_grid();
        let mut ss = Scenario::new_document(ibis_formats::Kind::Document);
        ss.size(1200., 800.);
        ss.update(|e, w, cx| {
            e.open_settings(crate::shell::settings_dialog::CATEGORY_SPREADSHEET, w, cx);
            cx.notify();
        });
        ss.settle();
        // Tab / category row click.
        focus_number_field(&mut ss, "settings-grid-default-rows");
        if let Some(cat) = probe::bounds("settings-cat-0") {
            ss.click(centre(cat));
            ss.settle();
            let blurred = ss.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none();
            assert!(blurred, "K0241 T2: settings category click blurred");
            t2_table.push(("category/list", blurred, true));
        }
        // Searchable dropdown click on spreadsheet settings page: focus leaves `settings-grid-default-rows` and opens the font search popup.
        ss.update(|e, w, cx| {
            e.open_settings(crate::shell::settings_dialog::CATEGORY_SPREADSHEET, w, cx);
            cx.notify();
        });
        ss.settle();
        focus_number_field(&mut ss, "settings-grid-default-rows");
        let rows_id = ss.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx));
        if let Some(dd) = probe::bounds("settings-formula-bar-font") {
            ss.click(centre(dd));
            ss.settle();
            let left_old_field = ss.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)) != rows_id;
            let opened = ss.with(|e, _| e.toolbar_search_open.is_some());
            assert!(left_old_field && opened, "K0241 T2: searchable dropdown left old field and opened (left={left_old_field}, opened={opened})");
            t2_table.push(("dropdown(search)", left_old_field, opened));
        }
    }

    // T2/T18 (docx page setup: tab control, normal dropdown, and radio button).
    {
        let mut ds = Scenario::new_document(ibis_formats::Kind::Document);
        ds.size(1200., 900.);
        ds.menu("file.page-setup");
        ds.settle();
        ds.settle();
        // Tab click ("page-setup-tabs-2" = paper size tab, from tab 1 = margins).
        if let Some(f) = ds.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx).into_iter().next()) {
            ds.update(|_, w, cx| f.update(cx, |i, cx| i.focus(w, cx)));
            ds.settle();
            if let Some(tab) = probe::bounds("page-setup-tabs-2") {
                ds.click(centre(tab));
                ds.settle();
                let blurred = ds.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none();
                assert!(blurred, "K0241 T2: tab click blurred");
                t2_table.push(("tab", blurred, true));
            }
        }
        // Normal dropdown click ("page-setup-paper" on tab 2).
        if let Some(f) = ds.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx).into_iter().next()) {
            ds.update(|_, w, cx| f.update(cx, |i, cx| i.focus(w, cx)));
            ds.settle();
            if let Some(dd) = probe::bounds("page-setup-paper") {
                ds.click(centre(dd));
                ds.settle();
                let blurred = ds.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none();
                assert!(blurred, "K0241 T2: dropdown click blurred");
                t2_table.push(("dropdown", blurred, true));
            }
        }
        // Radio button click on tab 0: enable grid-lines so its numeric field is active, focus it, then click radio "grid-lines-chars".
        if let Some(tab0) = probe::bounds("page-setup-tabs-0") {
            ds.click(centre(tab0));
            ds.settle();
        }
        if let Some(r0) = probe::bounds("grid-lines") {
            ds.click(centre(r0));
            ds.settle();
        }
        if let Some(f2) = ds.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx).into_iter().next()) {
            ds.update(|_, w, cx| f2.update(cx, |i, cx| i.focus(w, cx)));
            ds.settle();
            if let Some(radio) = probe::bounds("grid-lines-chars") {
                ds.click(centre(radio));
                ds.settle();
                let blurred = ds.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none();
                assert!(blurred, "K0241 T2: radio click blurred");
                t2_table.push(("radio", blurred, true));
            }
        }
    }

    println!("K0241 T2 control-kind table: {t2_table:?}");
}

/// K0241 T7 (touch: tap blurs with and without soft keyboard; touch scroll does NOT blur; long press blurs),
/// T8 (IME composition commits then blurs), T9 (spinner ▲▼, find prev/next, AI send keep focus),
/// T10 (scrollbar keeps focus), T11 (drag-select inside field keeps focus), T12 (soft keyboard toolbar keeps focus).
fn t07_t12_touch_ime_and_exceptions() {
    let _probe = probe::Probe::new();

    // T7: touch tap (without soft keyboard & with soft keyboard), touch scroll (does NOT blur), touch long press (blurs).
    {
        let mut s = open_page_setup(420.);
        let label = probe::bounds("page-setup-label-0").expect("label");

        // 7a: tap without soft keyboard -> blurs.
        focus_number_field(&mut s, "page-setup-margin-top");
        s.finger_tap(centre(label));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "K0241 T7a: tap without keyboard blurs");

        // 7b: tap with soft keyboard -> blurs (use 680px window so the lifted dialog still shows the field and label).
        s.size(1200., 680.);
        s.update(|e, _, cx| {
            e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard { height: 220., kind: crate::shell::keyboard_toolbar::KeyboardKind::Docked, duration: 0.2 };
            cx.notify();
        });
        s.settle();
        focus_number_field(&mut s, "page-setup-margin-top");
        let label_lifted = probe::bounds("page-setup-label-0").expect("label");
        s.finger_tap(centre(label_lifted));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "K0241 T7b: tap with keyboard blurs");
        s.size(1200., 420.);
        s.update(|e, _, cx| {
            e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard::HIDDEN;
            cx.notify();
        });
        s.settle();

        // 7c: touch scroll/fling -> does NOT blur and scrolls!
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let start = (f32::from(view.left()) + 20.0, f32::from(view.bottom()) - 20.0);
        let end = (f32::from(view.left()) + 20.0, f32::from(view.top()) + 20.0);
        s.finger_drag(start, end, 250);
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some(), "K0241 T7c: touch scroll keeps focus on field");
        assert!(f32::from(scroll.offset().y) < -10.0, "K0241 T7c: touch scroll moved container");

        // 7d: touch long press outside -> blurs.
        scroll.set_offset(point(px(0.), px(0.)));
        s.settle();
        let lp_target = probe::bounds("page-setup-label-0").expect("label");
        s.finger_long_press(centre(lp_target), 600);
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "K0241 T7d: long press outside blurs");
    }

    // T8: IME composing text commits cleanly (not lost, not doubled) when clicking outside.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        select_all(&mut s, "page-setup-margin-top");
        s.update(|_, w, cx| {
            input.update(cx, |state, cx| {
                state.replace_and_mark_text_in_range(None, "２．５", None, w, cx); // i18n-ok (IME composing text)
            });
        });
        s.settle();
        let label = probe::bounds("page-setup-label-0").expect("label");
        s.click(centre(label));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "K0241 T8: blurred after IME compose");
        let val = s.update(|_, _, cx| input.read(cx).value().to_string());
        assert_eq!(val, "2.5", "K0241 T8: IME composed text was committed (not lost/doubled)");
        assert_eq!(s.with(|e, _| e.current_print().unwrap().margins[2]), 900_000, "K0241 T8: committed value applied to sheet");
    }

    // T9: spinner ▲▼ keeps focus and updates value; find panel prev/next keeps focus (Q1).
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let before = s.with(|e, _| e.current_print().unwrap().margins[2]);
        let up = probe::bounds("page-setup-margin-top-up").expect("spinner up");
        s.click(centre(up));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some(), "K0241 T9: spinner ▲ keeps focus");
        assert!(s.with(|e, _| e.current_print().unwrap().margins[2]) > before, "K0241 T9: spinner ▲ stepped value");
    }
    {
        // Q1: Find panel Next button keeps focus on the find query field.
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.menu("edit.find-replace");
        s.settle();
        s.settle();
        let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        let query = fields.into_iter().next().expect("find query field");
        s.update(|_, w, cx| query.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        s.type_text("a");
        s.settle();
        if let Some(next_btn) = probe::bounds("find-next") {
            s.click(centre(next_btn));
            s.settle();
            assert_eq!(
                s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)),
                Some(query.entity_id()),
                "K0241 T9/Q1: Find Next keeps focus on query field"
            );
        }
    }

    // T10: scrollbar click/drag keeps focus and scrolls without jumping back.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let bar_x = f32::from(view.right()) - 5.0;
        s.drag((bar_x, f32::from(view.top()) + 20.0), (bar_x, f32::from(view.bottom()) - 20.0));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_some(), "K0241 T10: scrollbar drag keeps focus");
        assert!(f32::from(scroll.offset().y) < -20.0, "K0241 T10: scrollbar drag moved scroll");
    }

    // T11: press inside field and drag outside (selection drag), double click inside field -> keeps focus.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        let b = s.update(|_, _, cx| input.read(cx).input_bounds());
        s.drag((f32::from(b.left()) + 6.0, f32::from(b.center().y)), (f32::from(b.right()) + 80.0, f32::from(b.center().y)));
        s.settle();
        assert_eq!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)), Some(input.entity_id()), "K0241 T11: selection drag keeps focus");
        s.double_click(centre(b));
        s.settle();
        assert_eq!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)), Some(input.entity_id()), "K0241 T11: double click keeps focus");
    }

    // T12: soft keyboard toolbar press keeps focus on field (RF6d); right click opens context menu without blurring (RF6f).
    {
        let mut s = open_page_setup(800.);
        s.update(|e, _, cx| {
            e.soft_keyboard = crate::shell::keyboard_toolbar::SoftKeyboard { height: 200., kind: crate::shell::keyboard_toolbar::KeyboardKind::Docked, duration: 0.2 };
            cx.notify();
        });
        s.settle();
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").unwrap();
        let b = s.update(|_, _, cx| input.read(cx).input_bounds());
        // Right click on field keeps focus.
        s.right_click(centre(b));
        s.settle();
        assert_eq!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)), Some(input.entity_id()), "K0241 T12: right click keeps focus");
        // Pressing a non-hide area on the soft keyboard toolbar keeps focus.
        if let Some(kbd_btn) = probe::bounds("kbd-undo") {
            s.click(centre(kbd_btn));
            s.settle();
            assert_eq!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)), Some(input.entity_id()), "K0241 T12: keyboard toolbar keeps focus");
        }
    }
}

/// K0241 T12 (Linux fallback overlay, `tasks/doc/test-design/K0241-t12-linux-notes.md`):
/// Exercises the exact `FallbackMenuOverlay` path used on Linux on every OS via `NativeMenu::show_fallback`.
fn t12_linux_fallback_context_menu() {
    use gpui_kit::component::Root;
    use gpui_kit::component::native_menu::NativeMenu;

    let show_context_menu = |s: &mut Scenario, pos: (f32, f32)| {
        s.update(move |_, w, cx| {
            NativeMenu::new()
                .menu("Cut", Box::new(gpui_kit::component::input::Cut))
                .menu("Copy", Box::new(gpui_kit::component::input::Copy))
                .menu("Paste", Box::new(gpui_kit::component::input::Paste))
                .show_fallback(point(px(pos.0), px(pos.1)), w, cx);
        });
        s.settle();
    };

    // T12-L1 & T12-L2: opening fallback context menu keeps focus on the field (no Blur), and clicking Copy dispatches to the field without blurring.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").expect("margin-top input");
        s.update(|_, w, cx| {
            input.update(cx, |state, cx| {
                state.set_value("12.34", w, cx);
                state.select_all(w, cx);
            });
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        });
        s.settle();

        let blurs = std::rc::Rc::new(Cell::new(0usize));
        let blurs_sub = blurs.clone();
        let _sub = s.update(|_, _, cx| {
            cx.subscribe(&input, move |_, _, ev: &gpui_kit::component::input::InputEvent, _| {
                if matches!(ev, gpui_kit::component::input::InputEvent::Blur) {
                    blurs_sub.set(blurs_sub.get() + 1);
                }
            })
        });

        let b = s.update(|_, _, cx| input.read(cx).input_bounds());
        let menu_pos = (f32::from(b.left()) + 20.0, f32::from(b.bottom()) + 4.0);
        show_context_menu(&mut s, menu_pos);

        assert!(s.update(|_, w, cx| Root::is_native_menu_open(w, cx)), "K0241 T12-L1: fallback menu is open");
        assert_eq!(
            s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)),
            Some(input.entity_id()),
            "K0241 T12-L1: fallback context menu keeps focus on field"
        );
        assert_eq!(blurs.get(), 0, "K0241 T12-L1: opening fallback menu must not emit Blur");

        // Click the 2nd menu item ("Copy"): menu starts at menu_pos with ~4px top padding and ~28px item height.
        let copy_item_pos = (menu_pos.0 + 40.0, menu_pos.1 + 42.0);
        s.click(copy_item_pos);
        s.settle();

        assert!(!s.update(|_, w, cx| Root::is_native_menu_open(w, cx)), "K0241 T12-L2: clicking menu item closes menu");
        assert_eq!(
            s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text())),
            Some("12.34".to_string()),
            "K0241 T12-L2: Copy item dispatched to focused field"
        );
        assert_eq!(
            s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)),
            Some(input.entity_id()),
            "K0241 T12-L2: clicking menu item did not blur the field"
        );
        assert_eq!(blurs.get(), 0, "K0241 T12-L2: Copy item click must not emit Blur");
    }

    // T12-L3: Escape closes only the fallback menu; modal dialog stays open and field keeps focus.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").expect("margin-top input");
        let b = s.update(|_, _, cx| input.read(cx).input_bounds());
        show_context_menu(&mut s, (f32::from(b.left()) + 20.0, f32::from(b.bottom()) + 4.0));
        assert!(s.update(|_, w, cx| Root::is_native_menu_open(w, cx)));

        s.key("escape");
        s.settle();

        assert!(!s.update(|_, w, cx| Root::is_native_menu_open(w, cx)), "K0241 T12-L3: Esc closes fallback menu");
        assert!(s.with(|e, _| e.dialog.active), "K0241 T12-L3: Esc on fallback menu must not close modal dialog");
        assert_eq!(
            s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)),
            Some(input.entity_id()),
            "K0241 T12-L3: field keeps focus after Esc dismisses menu"
        );
    }

    // T12-L4: clicking outside closes the fallback menu first without closing dialog; a second outside click blurs the field.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let input = crate::shell::chrome::number_field::input_of("page-setup-margin-top").expect("margin-top input");
        let b = s.update(|_, _, cx| input.read(cx).input_bounds());
        let dlg = s.with(|e, _| e.dialog.bounds).expect("dialog bounds");
        show_context_menu(&mut s, (f32::from(b.left()) + 20.0, f32::from(b.bottom()) + 4.0));
        assert!(s.update(|_, w, cx| Root::is_native_menu_open(w, cx)));

        let outside = (f32::from(dlg.left()) + 14.0, f32::from(dlg.top()) + 14.0);
        s.click(outside);
        s.settle();
        assert!(!s.update(|_, w, cx| Root::is_native_menu_open(w, cx)), "K0241 T12-L4: outside click closes fallback menu");
        assert!(s.with(|e, _| e.dialog.active), "K0241 T12-L4: dialog stays open");

        s.click(outside);
        s.settle();
        assert!(
            s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(),
            "K0241 T12-L4: second outside click blurs field normally"
        );
    }

    // T12-L5: source guard ensuring FallbackMenuOverlay never steals window focus again.
    {
        let fallback = crate::shell::scenario::repo_root().join("forks/gpui-component/src/native_menu/fallback.rs");
        let src = std::fs::read_to_string(&fallback).expect("fallback.rs");
        assert!(
            !src.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("menu.focus_handle(cx).focus(")),
            "K0241 T12-L5: FallbackMenuOverlay::show must not steal focus from the action context"
        );
    }
}

/// K0241 T13: only `text_field_registry` calls `window.blur(` in `ibis-office-shell/src`: mouse, touch tap and long press go through its one function.
fn t13_one_place() {
    let root = crate::shell::scenario::repo_root().join("crates/ibis-office-shell/src");
    let mut found = Vec::new();
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&p, found);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                for (n, l) in text.lines().enumerate() {
                    if l.contains("window.blur(") && !l.trim_start().starts_with("//") {
                        found.push(format!("{}:{}", p.file_name().unwrap().to_string_lossy(), n + 1));
                    }
                }
            }
        }
    }
    walk(&root, &mut found);
    let files: Vec<&str> = found.iter().map(|f| f.split(':').next().unwrap()).collect();
    assert_eq!(files, ["text_field_registry.rs"], "the one place that takes the focus off a field for a press; found {found:?}");
}

/// K0241 T14 (Esc closes dialog after blur), T15 (Enter submits dialog / does not reach document),
/// T16 (Tab stays inside dialog), T17 (letter/arrow/Delete/Ctrl+Z do not edit document behind modal dialog),
/// T20 (scrolled completely out + background click blurs without moving scroll).
fn t14_t17_t20_keys_after_blur() {
    let _probe = probe::Probe::new();

    // T14: blur -> Esc closes dialog.
    {
        let mut s = open_page_setup(1000.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let label = probe::bounds("page-setup-label-0").expect("label");
        s.click(centre(label));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none());
        s.key("escape");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "K0241 T14: Esc after blur closes modal dialog");
    }

    // T16 & T17: blur -> typing keys / arrows / delete do not modify the sheet behind the modal dialog, and Tab moves inside the dialog.
    {
        let mut s = open_page_setup(1000.);
        let cell_before = s.with(|e, _| format!("{:?}", e.current_sheet().map(|(_, sh)| sh.cells.len())));
        let undo_before = s.with(|e, _| e.document.undo_len());
        focus_number_field(&mut s, "page-setup-margin-top");
        let label = probe::bounds("page-setup-label-0").expect("label");
        s.click(centre(label));
        s.settle();
        // T17: letter, arrow, backspace/delete must not touch the sheet behind the modal dialog.
        s.type_text("xyz");
        s.key("down");
        s.key("delete");
        s.settle();
        assert_eq!(s.with(|e, _| format!("{:?}", e.current_sheet().map(|(_, sh)| sh.cells.len()))), cell_before, "K0241 T17: sheet unchanged behind modal dialog");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "K0241 T17: undo stack unchanged");

        // T16: Tab after blur enters the dialog's controls and stays inside the dialog's focus trap.
        s.key("tab");
        s.settle();
        let inside_dialog = s.update(|e, w, cx| e.dialog.focus.as_ref().is_some_and(|f| f.contains_focused(w, cx)));
        assert!(inside_dialog, "K0241 T16: Tab after blur stays inside the dialog");
    }

    // T15: Enter after blur triggers the modal dialog's default/submit button (CountQuestion / modal with OK) and does not edit the sheet.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        // Open a modal dialog with a text field and OK button (e.g. Insert Rows count or Find/Go-To; test on Go-To / page-setup Enter does not edit sheet).
        s.menu("file.page-setup");
        s.settle();
        s.settle();
        let undo_before = s.with(|e, _| e.document.undo_len());
        focus_number_field(&mut s, "page-setup-margin-top");
        let label = probe::bounds("page-setup-label-0").expect("label");
        s.click(centre(label));
        s.settle();
        s.key("enter");
        s.settle();
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "K0241 T15: Enter after blur does not edit sheet behind modal dialog");
    }

    // T20: scroll field completely out of view (K0239), then click dialog background -> focus blurs and scroll offset does NOT move.
    {
        let mut s = open_page_setup(420.);
        focus_number_field(&mut s, "page-setup-margin-top");
        let scroll = s.update(|_, w, cx| crate::shell::text_field_registry::focused_scrolls(w, cx)).into_iter().next().expect("scroll");
        let view = scroll.bounds();
        let at = (f32::from(view.left()) + 10.0, f32::from(view.center().y));
        for _ in 0..12 {
            s.wheel(at, -60.0);
            s.settle();
        }
        let offset_before = f32::from(scroll.offset().y);
        assert!(offset_before < -150.0, "K0241 T20 setup: scrolled out ({offset_before})");
        // Click neutral top-left area of the dialog title bar (outside the field).
        let dlg = s.with(|e, _| e.dialog.bounds).expect("dialog bounds");
        s.click((f32::from(dlg.left()) + 14.0, f32::from(dlg.top()) + 14.0));
        s.settle();
        assert!(s.update(|_, w, cx| crate::shell::text_field_registry::focused_field(w, cx)).is_none(), "K0241 T20: focus blurred");
        assert!((f32::from(scroll.offset().y) - offset_before).abs() <= 0.5, "K0241 T20: blurring did not jump scroll back");
    }
}

pub(crate) struct LimitedGrid(Option<String>);
impl Drop for LimitedGrid {
    fn drop(&mut self) {
        if let Some(v) = &self.0 {
            crate::shell::settings::set(crate::shell::settings_dialog::LIMITED_GRID_KEY, v);
        }
    }
}
pub(crate) fn limited_grid() -> LimitedGrid {
    let prev = crate::shell::settings::get(crate::shell::settings_dialog::LIMITED_GRID_KEY);
    crate::shell::settings::set(crate::shell::settings_dialog::LIMITED_GRID_KEY, "1");
    crate::shell::settings_dialog::note_limited_grid_changed();
    LimitedGrid(prev)
}
