// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0152 (`tasks/doc/test-design/K0152-rest-pressed-colour.md`):
//! - K52-01 / K52-02: dark mode full scan (all buttons, menu lines, dialog buttons, sheet tabs) brightens by >= 24 on touch-down.
//! - K52-10 / K52-11 / K52-12: `zoom-fit` (on and off, light and dark) changes by >= 24 on touch-down while idle "on" tint is preserved.
//! - K52-R / K52-U2 / K52-U3: mouse hover/active stability and cross-format pressed colour consistency across docx/xlsx/pptx.

use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use ibis_office_base::touch_mode::{self, Setting};
use ibis_office_shell::palette;

const LEAST_PRESS_DELTA: i32 = 24;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0152_dark_mode_buttons_menu_dialog_and_tabs_brighten", dark_mode_full_scan),
        ("shell::k0152_zoom_fit_on_and_off_in_light_and_dark", zoom_fit_on_and_off),
        ("shell::k0152_mouse_regression_and_cross_format_consistency", mouse_and_cross_format),
    ]
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

fn touch_at(s: &mut Scenario, phase: TouchPhase, x: f32, y: f32) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(px(x), px(y)), predicted_position: None, force: None })]);
}

fn draw(s: &mut Scenario) {
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn pixel_at(s: &mut Scenario, x: f32, y: f32) -> [i32; 3] {
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let width = width as usize;
    let scale = width as f32 / viewport.max(1.);
    let px_x = ((x * scale).round() as usize).min(width.saturating_sub(1));
    let height = rgba.len() / 4 / width.max(1);
    let px_y = ((y * scale).round() as usize).min(height.saturating_sub(1));
    let i = (px_y * width + px_x) * 4;
    [i32::from(rgba[i]), i32::from(rgba[i + 1]), i32::from(rgba[i + 2])]
}

fn delta(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs())
}

fn luma(c: [i32; 3]) -> i32 {
    c[0] + c[1] + c[2]
}

fn far(a: [i32; 3], b: [i32; 3], limit: i32) -> bool {
    delta(a, b) > limit
}

fn open_window(path: &str, width: f32, dark: bool, touch: bool) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch } else { Setting::Mouse }.value());
    let mut s = Scenario::open(path);
    s.size(width, 800.);
    s.update(move |e, _, cx| {
        palette::force(dark, cx);
        e.set_touch_seen(touch);
        cx.notify();
    });
    s.settle();
    draw(&mut s);
    s
}

fn release_palette(s: &mut Scenario) {
    s.update(|_, _, cx| palette::release(cx));
    s.settle();
}

/// K52-01 & K52-02: dark mode full scan across docx, xlsx, pptx (all buttons with empty exclusion list, Insert menu lines,
/// dialog buttons + panel close, and workbook sheet tabs). Every pressed colour must brighten (`luma(touched) > luma(idle)`),
/// differ from hover, and move by at least `LEAST_PRESS_DELTA` (24).
fn dark_mode_full_scan() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    // The window's own buttons (Windows, Linux) are seen on a Mac too.
    let controls = crate::shell::chrome::scenario_client_window_controls();

    let (mut counted, mut nothing, mut hover_like, mut darker_or_faint) = (0usize, Vec::new(), Vec::new(), Vec::new());
    let mut dark_deltas = Vec::new();

    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = open_window(source, 402., true, true);
        for id in probe::all() {
            let Some(b) = probe::bounds(&id) else { continue };
            let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            if w < 12. || h < 12. || x < 0. || y < 0. || x + w > 402. || y + h > 800. {
                continue;
            }
            let label = format!("{source}:{id}");
            let edge = (x + 3., y + h / 2.);
            let idle = pixel_at(&mut s, edge.0, edge.1);
            s.hover((f32::from(b.center().x), f32::from(b.center().y)));
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let hovered = pixel_at(&mut s, edge.0, edge.1);
            s.hover((200., 790.));
            draw(&mut s);
            touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
            s.advance_ms(400);
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let touched = pixel_at(&mut s, edge.0, edge.1);
            touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
            s.key("escape");
            draw(&mut s);
            if !far(idle, touched, 1) {
                if far(idle, hovered, 1) {
                    nothing.push(format!("{label} (idle {idle:?}, hover {hovered:?}, touch {touched:?})"));
                }
                continue;
            }
            counted += 1;
            let d = delta(idle, touched);
            dark_deltas.push(d);
            if far(idle, hovered, 1) && !far(touched, hovered, 2) {
                hover_like.push(format!("{label} (idle {idle:?}, touch {touched:?} == hover {hovered:?})"));
            } else if luma(touched) <= luma(idle) || d < LEAST_PRESS_DELTA {
                darker_or_faint.push(format!("{label} (idle {idle:?} -> touch {touched:?}, delta={d})"));
            }
        }
        release_palette(&mut s);
    }

    dark_deltas.sort_unstable();
    eprintln!("K52-01/02 dark buttons: {counted} pressed, min_delta={:?}, deltas={dark_deltas:?}", dark_deltas.first());
    assert!(counted > 20, "K52-01 setup: expected >20 buttons in dark mode, got {counted}");
    assert!(nothing.is_empty(), "K52-01: dark buttons hovered but not pressed: {nothing:#?}");
    assert!(hover_like.is_empty(), "K52-01: dark buttons pressed == hover: {hover_like:#?}");
    assert!(darker_or_faint.is_empty(), "K52-01/02: dark buttons darkened or delta < {LEAST_PRESS_DELTA}: {darker_or_faint:#?}");
    drop(controls);

    // Dark mode menu lines (Insert menu), on a phone's window: #459, a desktop keeps its bars on top whatever its input; the bars at the bottom of a narrow window
    // (the menu bar that scrolls sideways, every menu in it) are a phone's or a tablet's (iOS, Android).
    let phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = open_window("test/editing/xlsx-sales.xlsx", 402., true, true);
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == crate::shell::chrome::MenuId::Insert).expect("Insert menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    draw(&mut s);
    let popup = probe::bounds("submenu-popup").expect("submenu popup");
    let mut menu_counted = 0usize;
    let mut menu_bad = Vec::new();
    for id in probe::all().into_iter().filter(|i| i.starts_with("menu-item-")) {
        let Some(b) = probe::bounds(&id) else { continue };
        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        if w < 12. || h < 12. || x < 0. || y < 0. || x + w > 402. || y + h > 800. {
            continue;
        }
        let edge = (f32::from(popup.origin.x) + 4., y + h / 2.);
        let idle = pixel_at(&mut s, edge.0, edge.1);
        s.hover((f32::from(b.center().x), f32::from(b.center().y)));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let hovered = pixel_at(&mut s, edge.0, edge.1);
        s.hover((200., 790.));
        draw(&mut s);
        touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let touched = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
        draw(&mut s);
        if !far(idle, hovered, 1) {
            continue;
        }
        menu_counted += 1;
        let d = delta(idle, touched);
        // Dark popup menu surface is [10,10,10]: gpui-component's dark accent hover is [38,38,38], while the unified
        // 12% white pressed layer yields [40,40,40] (delta=+30 >= 24, strictly brighter than idle and distinct from hover).
        if touched == hovered || luma(touched) <= luma(idle) || d < LEAST_PRESS_DELTA {
            menu_bad.push(format!("{id} (idle {idle:?}, hover {hovered:?}, touch {touched:?}, delta={d})"));
        }
    }
    release_palette(&mut s);
    drop(s);
    drop(phone);
    assert!(menu_counted >= 3, "K52-01 setup: dark menu lines counted={menu_counted}");
    assert!(menu_bad.is_empty(), "K52-01/02 dark menu lines failed: {menu_bad:#?}");

    // Dark mode dialog buttons (Link modal dialog: ActionBar Cancel button + panel-close ×).
    probe::dry_run(false);
    let mut s = open_window("test/editing/docx-report.docx", 1000., true, true);
    s.menu("insert.link");
    s.settle();
    draw(&mut s);
    let mut dialog_checked = 0usize;
    for id in ["dialog-cancel", "panel-close"] {
        let Some(b) = probe::bounds(id) else { continue };
        let edge = (f32::from(b.origin.x) + 3., f32::from(b.center().y));
        let idle = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let touched = pixel_at(&mut s, edge.0, edge.1);
        touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
        draw(&mut s);
        let d = delta(idle, touched);
        assert!(luma(touched) > luma(idle) && d >= LEAST_PRESS_DELTA, "K52-01 dark dialog {id}: idle {idle:?} -> touch {touched:?} (delta={d})");
        eprintln!("K52-01 dark dialog {id}: idle {idle:?} -> touch {touched:?} (delta={d})");
        dialog_checked += 1;
    }
    release_palette(&mut s);
    drop(s);
    assert!(dialog_checked >= 2, "K52-01 setup: expected both dialog-cancel and panel-close probed, got {dialog_checked}");
}

/// K52-10 / K52-11 / K52-12: `zoom-fit`, `zoom-fit-background`, and `status-zoom-controls` show delta >= 24 when pressed
/// in BOTH "on" and "off" states, in BOTH light and dark modes, while preserving the idle "on" tint.
fn zoom_fit_on_and_off() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);
    // A phone's 402 window with the bars at the bottom: iOS (#459: on Windows, macOS and Linux a touch screen keeps the bars on top).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();

    for source in ["test/editing/docx-report.docx", "test/editing/pptx-plan.pptx"] {
        for dark in [false, true] {
            let mut s = open_window(source, 402., dark, true);
            // Explicitly enable fit-to-window (zoom = None -> zoom-fit ON; docx opens at 100% by default).
            s.update(|e, w, cx| e.set_zoom(None, w, cx));
            s.settle();
            draw(&mut s);
            let b_on = probe::bounds("zoom-fit").expect("zoom-fit bounds");
            let edge = (f32::from(b_on.origin.x) + 3., f32::from(b_on.center().y));
            let idle_on = pixel_at(&mut s, edge.0, edge.1);
            touch_at(&mut s, TouchPhase::Started, f32::from(b_on.center().x), f32::from(b_on.center().y));
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let touched_on = pixel_at(&mut s, edge.0, edge.1);
            touch_at(&mut s, TouchPhase::Cancelled, f32::from(b_on.center().x), f32::from(b_on.center().y));
            draw(&mut s);
            let d_on = delta(idle_on, touched_on);
            assert!(d_on >= LEAST_PRESS_DELTA, "K52-10 {source} dark={dark} ON: idle {idle_on:?} -> touch {touched_on:?} (delta={d_on})");
            if dark {
                assert!(luma(touched_on) > luma(idle_on), "K52-10 dark ON must brighten: {idle_on:?} -> {touched_on:?}");
            } else {
                assert!(luma(touched_on) < luma(idle_on), "K52-10 light ON must darken: {idle_on:?} -> {touched_on:?}");
            }

            // Switch zoom to fixed 100% (zoom-fit OFF).
            s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
            s.settle();
            draw(&mut s);
            let b_off = probe::bounds("zoom-fit").expect("zoom-fit bounds off");
            let edge_off = (f32::from(b_off.origin.x) + 3., f32::from(b_off.center().y));
            let idle_off = pixel_at(&mut s, edge_off.0, edge_off.1);
            // K52-12: idle "on" tint is distinct from idle "off" surface.
            let tint_diff = delta(idle_on, idle_off);
            assert!(tint_diff >= 10, "K52-12 {source} dark={dark}: idle ON {idle_on:?} must remain visibly tinted over OFF {idle_off:?} (diff={tint_diff})");
            if !dark {
                assert!(luma(idle_on) < luma(idle_off), "K52-12 light ON tint must be darker than OFF surface");
            } else {
                assert!(luma(idle_on) > luma(idle_off), "K52-12 dark ON tint must be brighter than OFF surface");
            }

            touch_at(&mut s, TouchPhase::Started, f32::from(b_off.center().x), f32::from(b_off.center().y));
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let touched_off = pixel_at(&mut s, edge_off.0, edge_off.1);
            touch_at(&mut s, TouchPhase::Cancelled, f32::from(b_off.center().x), f32::from(b_off.center().y));
            draw(&mut s);
            let d_off = delta(idle_off, touched_off);
            assert!(d_off >= LEAST_PRESS_DELTA, "K52-10 {source} dark={dark} OFF: idle {idle_off:?} -> touch {touched_off:?} (delta={d_off})");
            if dark {
                assert!(luma(touched_off) > luma(idle_off), "K52-10 dark OFF must brighten: {idle_off:?} -> {touched_off:?}");
            } else {
                assert!(luma(touched_off) < luma(idle_off), "K52-10 light OFF must darken: {idle_off:?} -> {touched_off:?}");
            }
            eprintln!("K52-10/12 {source} dark={dark}: ON {idle_on:?}->{touched_on:?} (d={d_on}), OFF {idle_off:?}->{touched_off:?} (d={d_off}), tint_diff={tint_diff}");
            release_palette(&mut s);
        }
    }
}

/// K52-R & K52-U3: mouse hover/active stability in light & dark, and identical pressed colour across docx, xlsx, pptx
/// for buttons on the same surface.
fn mouse_and_cross_format() {
    let _restore = Restore;
    let _probe = probe::Probe::new();
    probe::dry_run(true);

    // K52-U3: menu bar ("menu-button-menu.file") and toolbar ("menu-search-0") buttons sit on shared surfaces across docx, xlsx, pptx.
    for dark in [false, true] {
        let mut menu_samples: Vec<(&str, [i32; 3], [i32; 3], [i32; 3])> = Vec::new();
        let mut toolbar_samples: Vec<(&str, [i32; 3], [i32; 3], [i32; 3])> = Vec::new();
        for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
            let mut s = open_window(source, 1000., dark, false);
            for (kind, id) in [("menu", "menu-button-menu.file"), ("toolbar", "menu-search-0")] {
                let b = probe::bounds(id).unwrap_or_else(|| panic!("{source}: missing {id}"));
                let edge = (f32::from(b.origin.x) + 3., f32::from(b.center().y));
                let idle = pixel_at(&mut s, edge.0, edge.1);
                s.hover((f32::from(b.center().x), f32::from(b.center().y)));
                s.update(|_, _, cx| cx.notify());
                s.settle();
                let hovered = pixel_at(&mut s, edge.0, edge.1);
                assert!(far(idle, hovered, 2), "K52-R {source} dark={dark} mouse hover did not change {id}: idle {idle:?}, hover {hovered:?}");
                s.hover((500., 790.));
                draw(&mut s);
                touch_at(&mut s, TouchPhase::Started, f32::from(b.center().x), f32::from(b.center().y));
                s.update(|_, _, cx| cx.notify());
                s.settle();
                let touched = pixel_at(&mut s, edge.0, edge.1);
                touch_at(&mut s, TouchPhase::Cancelled, f32::from(b.center().x), f32::from(b.center().y));
                draw(&mut s);
                let d = delta(idle, touched);
                assert!(d >= LEAST_PRESS_DELTA, "K52-U3 {source} dark={dark} {id}: idle {idle:?} -> {touched:?} (d={d})");
                assert!(far(touched, hovered, 2), "K52-R {source} dark={dark} {id}: pressed {touched:?} should differ from mouse hover {hovered:?}");
                if dark {
                    assert!(luma(touched) > luma(idle), "K52-U3 dark must brighten");
                } else {
                    assert!(luma(touched) < luma(idle), "K52-U3 light must darken");
                }
                if kind == "menu" {
                    menu_samples.push((source, idle, hovered, touched));
                } else {
                    toolbar_samples.push((source, idle, hovered, touched));
                }
            }
            release_palette(&mut s);
            drop(s);
        }
        // All 3 formats have the same idle, mouse hover, and pressed colour on shared menu-bar and toolbar surfaces.
        for (kind, samples) in [("menu", &menu_samples), ("toolbar", &toolbar_samples)] {
            for pair in samples.windows(2) {
                assert!(delta(pair[0].1, pair[1].1) <= 1, "K52-U3 dark={dark} {kind} idle mismatch: {:?} vs {:?}", pair[0], pair[1]);
                assert!(delta(pair[0].2, pair[1].2) <= 1, "K52-U3 dark={dark} {kind} hover mismatch: {:?} vs {:?}", pair[0], pair[1]);
                assert!(delta(pair[0].3, pair[1].3) <= 1, "K52-U3 dark={dark} {kind} pressed mismatch: {:?} vs {:?}", pair[0], pair[1]);
            }
            eprintln!("K52-U3 dark={dark} {kind} cross-format samples (src, idle, hover, pressed): {samples:?}");
        }
    }
}
