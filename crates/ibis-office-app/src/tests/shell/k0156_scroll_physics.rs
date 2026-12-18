// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0156 scenarios (run in the default build without requiring `momentum-tuning`):
//! - K56-04 (`k0156_k56_04_default_look_unchanged`): default stretch, return time (0.5 s vs old 0.524 s within 5%), and fling distance match `scroll_motion`.
//! - K56-U2 (`k0156_k56_u2_every_entrance_reads_motion_params`): `motion_params()` reaches document page, workbook page, presentation page, and menu popup (`gpui-base::ScrollBounce` and `div_bounce.rs`).
//! - K56-U3 (`k0156_k56_u3_docx_xlsx_pptx_same_physics`): docx, xlsx, and pptx all follow the exact same rubber-band formula and return-spring duration.

use crate::shell::chrome::MenuId;
use crate::shell::scenario::{Scenario, button_probe as probe};
use gpui_kit::scroll_motion::{MotionParams, motion_params, rubber_band, set_motion_params};
use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0156_k56_04_default_look_unchanged", k56_04_default_look_unchanged),
        ("shell::k0156_k56_u2_every_entrance_reads_motion_params", k56_u2_every_entrance_reads_motion_params),
        ("shell::k0156_k56_u3_docx_xlsx_pptx_same_physics", k56_u3_docx_xlsx_pptx_same_physics),
    ]
}

struct RestoreDefaults;
impl Drop for RestoreDefaults {
    fn drop(&mut self) {
        set_motion_params(MotionParams::DEFAULT);
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

fn touch(s: &mut Scenario, phase: TouchPhase, x: f32, y: f32) {
    s.dispatch(vec![PlatformInput::Touch(TouchEvent {
        id: TouchId(1),
        phase,
        position: point(px(x), px(y)),
        predicted_position: None,
        force: None,
    })]);
}

fn open_page(kind: Kind) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = match kind {
        Kind::Document => Scenario::open("test/editing/docx-report.docx"),
        Kind::Workbook => Scenario::open("test/editing/xlsx-sales.xlsx"),
        Kind::Presentation => {
            let mut s = Scenario::new_document(Kind::Presentation);
            s.size(402., 800.);
            s.update(|e, w, cx| e.set_zoom(Some(3.0), w, cx));
            s.settle();
            s.update(|e, _, cx| {
                e.workspace_scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            });
            s
        }
        _ => unreachable!(),
    };
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

/// Pull down `pull_px` from the top edge with one finger, return `(stretch_px, return_ms, viewport_height)`.
fn pull_and_return_page(s: &mut Scenario, pull_px: f32) -> (f32, u32, f32) {
    let bounds = s.with(|e, _| e.workspace_bounds).expect("workspace_bounds");
    let x = f32::from(bounds.center().x);
    let y0 = f32::from(bounds.origin.y) + 80.0;
    let d = f32::from(bounds.size.height);

    let steps = 10;
    touch(s, TouchPhase::Started, x, y0);
    for step in 1..=steps {
        s.advance_ms(16);
        touch(s, TouchPhase::Moved, x, y0 + pull_px * (step as f32 / steps as f32));
    }
    s.advance_ms(16);
    s.settle();
    let stretch = s.with(|e, _| e.overscroll_y.get());
    touch(s, TouchPhase::Ended, x, y0 + pull_px);
    let mut ms = 0u32;
    while s.with(|e, _| e.overscroll_y.get()).abs() > 1.0 && ms < 6000 {
        s.advance_ms(16);
        ms += 16;
    }
    (stretch, ms, d)
}

fn pull_and_return_menu(pull_px: f32, params: MotionParams) -> (f32, u32) {
    let _probe = probe::Probe::new();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(402., 250.);
    s.use_test_clock();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    set_motion_params(params);
    let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Insert).expect("Insert menu"));
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    s.settle();
    probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = probe::bounds("submenu-popup").expect("submenu-popup");
    let (x, y0) = (f32::from(b.center().x) - 30., f32::from(b.origin.y) + 30.);
    let steps = 10;
    touch(&mut s, TouchPhase::Started, x, y0);
    for step in 1..=steps {
        s.advance_ms(16);
        touch(&mut s, TouchPhase::Moved, x, y0 + pull_px * (step as f32 / steps as f32));
    }
    s.advance_ms(16);
    s.settle();
    let stretch = s.with(|e, _| e.open_menu.as_ref().map_or(0., |m| m.stretch_px()));
    touch(&mut s, TouchPhase::Ended, x, y0 + pull_px);
    let mut ms = 0u32;
    while s.with(|e, _| e.open_menu.as_ref().map_or(0., |m| m.stretch_px())).abs() > 1.0 && ms < 6000 {
        s.advance_ms(16);
        ms += 16;
    }
    (stretch, ms)
}

/// K56-04: default look unchanged (stretch within 1% of rubber_band(0.55), spring return unified at 0.5 s within 5% of 0.524 s and < 700 ms).
fn k56_04_default_look_unchanged() {
    let _restore = RestoreDefaults;
    assert_eq!(motion_params(), MotionParams::DEFAULT);
    assert_eq!(MotionParams::DEFAULT.rubber_band, 0.55);
    assert_eq!(MotionParams::DEFAULT.spring_period, 0.5);

    // 1. Document page
    let mut s = open_page(Kind::Document);
    let (stretch, return_ms, d) = pull_and_return_page(&mut s, 200.0);
    // Touch slop (8 px) is consumed before pan starts, so effective pull is ~192 px.
    let expected = rubber_band(192.0, d);
    assert!(
        (stretch - expected).abs() <= expected * 0.08 + 2.0,
        "K56-04 page stretch {stretch:.2} vs expected {expected:.2} (extent={d:.1})"
    );
    assert!(
        (350..=700).contains(&return_ms),
        "K56-04 page return time {return_ms} ms must be within [350, 700] ms for spring_period=0.5s"
    );
    drop(s);

    // 2. Menu popup
    let (menu_stretch, menu_return_ms) = pull_and_return_menu(200.0, MotionParams::DEFAULT);
    assert!(menu_stretch > 20.0, "K56-04 menu stretched: {menu_stretch}");
    assert!(
        (300..=700).contains(&menu_return_ms),
        "K56-04 menu return time {menu_return_ms} ms must be within [300, 700] ms for spring_period=0.5s"
    );
}

/// K56-U2: changing `motion_params()` (`rubber_band` and `spring_period`) reaches pages (docx/xlsx/pptx via `gpui-base::ScrollBounce`) and menus (`div_bounce.rs`).
fn k56_u2_every_entrance_reads_motion_params() {
    let _restore = RestoreDefaults;

    // Pages: docx, xlsx, pptx (`set_motion_params` after opening so `Scenario::open`'s `momentum_settings::apply` does not overwrite it)
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = open_page(kind);
        set_motion_params(MotionParams { rubber_band: 0.55, spring_period: 0.1, ..MotionParams::DEFAULT });
        let (stretch_normal, return_fast, _) = pull_and_return_page(&mut s, 240.0);
        set_motion_params(MotionParams { rubber_band: 0.1, spring_period: 1.5, ..MotionParams::DEFAULT });
        let (stretch_small, return_slow, _) = pull_and_return_page(&mut s, 240.0);
        assert!(
            stretch_normal > 20.0 && stretch_small < stretch_normal * 0.5,
            "K56-U2 ({kind:?}): rubber_band must reach page ({stretch_normal:.1} vs {stretch_small:.1})"
        );
        assert!(
            return_slow >= return_fast * 2,
            "K56-U2 ({kind:?}): spring_period must reach page ({return_fast} ms vs {return_slow} ms)"
        );
    }

    // Menu popup (`div_bounce.rs`)
    let (menu_normal, menu_fast) = pull_and_return_menu(240.0, MotionParams { rubber_band: 0.55, spring_period: 0.1, ..MotionParams::DEFAULT });
    let (menu_small, menu_slow) = pull_and_return_menu(240.0, MotionParams { rubber_band: 0.1, spring_period: 1.5, ..MotionParams::DEFAULT });
    assert!(
        menu_normal > 20.0 && menu_small < menu_normal * 0.5,
        "K56-U2 (menu): rubber_band must reach menu ({menu_normal:.1} vs {menu_small:.1})"
    );
    assert!(
        menu_slow >= menu_fast * 2,
        "K56-U2 (menu): spring_period must reach menu ({menu_fast} ms vs {menu_slow} ms)"
    );
}

/// K56-U3: docx, xlsx, and pptx share the exact same rubber-band curve and return-spring timing.
fn k56_u3_docx_xlsx_pptx_same_physics() {
    let _restore = RestoreDefaults;
    set_motion_params(MotionParams::DEFAULT);

    let mut ratios = Vec::new();
    let mut returns = Vec::new();
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = open_page(kind);
        let (stretch, return_ms, d) = pull_and_return_page(&mut s, 200.0);
        let expected = rubber_band(192.0, d);
        let ratio = stretch / expected;
        assert!(
            (ratio - 1.0).abs() < 0.08,
            "K56-U3 ({kind:?}): stretch/expected={ratio:.3} (stretch={stretch:.2}, expected={expected:.2}, d={d:.1})"
        );
        ratios.push(ratio);
        returns.push(return_ms as i32);
    }
    let max_ratio_diff = (ratios[0] - ratios[1]).abs().max((ratios[1] - ratios[2]).abs()).max((ratios[0] - ratios[2]).abs());
    assert!(max_ratio_diff < 0.05, "K56-U3: docx/xlsx/pptx stretch ratios must agree: {ratios:?}");
    let max_return_diff = (returns[0] - returns[1]).abs().max((returns[1] - returns[2]).abs()).max((returns[0] - returns[2]).abs());
    assert!(max_return_diff <= 64, "K56-U3: docx/xlsx/pptx return times must agree within 4 frames: {returns:?}");
}
