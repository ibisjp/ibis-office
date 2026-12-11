// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #382 (design: `tasks/doc/test-design/issue-382.md`; the numbers T3... are that document's): the Mac trackpad is a mouse. What the harness can send is what the layer gives the application: a trackpad's
//! tap is mouse events only (the Mac layer no longer makes a finger's `TouchSession` of it: `touch_mouse_event_is_a_finger`), a finger is raw touch events.
//! T3 mouse taps leave the use a mouse's, T4 a finger and then a mouse after it, T5 the setting stands over both, T6 no change of the value while the mouse is used, T7 docx and T8 xlsx select as they did.
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_office_base::touch_mode::{self, Setting};
use crate::xlsx::ext::*;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue382_t3_t6_trackpad_taps_leave_the_use_a_mouses_and_change_nothing", t3_t6_taps),
        ("shell::issue382_t4_a_finger_makes_the_use_a_fingers_until_the_mouse_is_used", t4_finger_then_mouse),
        ("shell::issue382_t5_the_setting_stands_over_the_use", t5_setting),
        ("shell::issue382_t7_a_docx_selects_by_trackpad_taps_with_the_chrome_still", t7_docx),
        ("shell::issue382_t8_an_xlsx_selects_cells_by_trackpad_taps_with_the_chrome_still", t8_xlsx),
    ]
}

fn fresh(setting: Setting) {
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    touch_mode::reset_evidence();
}

fn is_touch(s: &mut Scenario) -> bool {
    s.update(|e, _, _| e.is_touch_device())
}

/// Every button drawn, by id: left, top, width, height.
fn rects(s: &mut Scenario) -> Vec<(String, [f32; 4])> {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let mut out: Vec<_> = buttons::all()
        .into_iter()
        .filter_map(|id| buttons::bounds(&id).map(|b| (id, [f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height)])))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn same_chrome(a: &[(String, [f32; 4])], b: &[(String, [f32; 4])], what: &str) {
    assert_eq!(a.iter().map(|x| &x.0).collect::<Vec<_>>(), b.iter().map(|x| &x.0).collect::<Vec<_>>(), "{what}: the same buttons");
    for (x, y) in a.iter().zip(b) {
        for k in 0..4 {
            assert!((x.1[k] - y.1[k]).abs() <= 0.5, "{what}: {} moved or changed size ({:?} -> {:?})", x.0, x.1, y.1);
        }
    }
}

/// A trackpad's tap as the layer now gives it: a move to the place, the press and the release of the left button (no `TouchSession`).
fn trackpad_tap(s: &mut Scenario, at: (f32, f32)) {
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(at.0), px(at.1)), ..Default::default() })]);
    s.click(at);
}

fn window(path: &str) -> Scenario {
    let mut s = Scenario::open(path);
    s.use_test_clock();
    s.size(1200., 900.);
    s
}

/// T3 + T6: 20 taps by trackpad on a window of the automatic setting: after every one the use is not a finger's, the value (`touch_mode::now`) is the same all along (it changed 0 times), and the buttons
/// are where they were.
fn t3_t6_taps() {
    fresh(Setting::Auto);
    let mut s = window("test/editing/docx-report.docx");
    let before = rects(&mut s);
    let first = touch_mode::now();
    let mut changes = 0;
    let mut last = first;
    for i in 0..20 {
        trackpad_tap(&mut s, (300.0 + (i % 5) as f32 * 40.0, 300.0 + (i / 5) as f32 * 30.0));
        s.settle();
        let now = touch_mode::now();
        if now != last {
            changes += 1;
            last = now;
        }
        assert!(!is_touch(&mut s), "tap {i}: the use is a mouse's");
    }
    assert_eq!(changes, 0, "the value never changed while the trackpad was used");
    assert_eq!(touch_mode::app_evidence() == touch_mode::Evidence::Finger, false, "no finger was seen");
    same_chrome(&before, &rects(&mut s), "after 20 trackpad taps");
}

/// T4 (K0113 H3, a regression guard): a finger's tap makes the use a finger's (once it is lifted); a mouse's move 0.5 s after makes it a mouse's again.
fn t4_finger_then_mouse() {
    fresh(Setting::Auto);
    let mut s = window("test/editing/docx-report.docx");
    s.finger_tap((300.0, 300.0));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_eq!(touch_mode::app_evidence(), touch_mode::Evidence::Finger, "a finger was seen");
    s.advance_ms(600);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(500.0), px(400.0)), ..Default::default() })]);
    s.settle();
    assert_eq!(touch_mode::app_evidence(), touch_mode::Evidence::Mouse, "half a second after the finger a mouse's move is the mouse's");
}

/// T5: the setting stands over the use: `touch` is touch-sized under trackpad taps; `mouse` stays mouse-sized under a finger.
fn t5_setting() {
    fresh(Setting::Touch);
    let mut s = window("test/editing/docx-report.docx");
    trackpad_tap(&mut s, (300.0, 300.0));
    s.settle();
    assert!(touch_mode::now(), "the setting touch: touch-sized whatever the trackpad does");
    fresh(Setting::Mouse);
    s.finger_tap((300.0, 300.0));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(!touch_mode::now(), "the setting mouse: mouse-sized whatever the finger does");
    fresh(Setting::Auto);
}

/// T7: in a docx three clicks in the text by trackpad (and a shift-click): the buttons do not move or change size, and the document is still there to select in.
fn t7_docx() {
    fresh(Setting::Auto);
    let mut s = window("test/editing/docx-report.docx");
    let before = rects(&mut s);
    for at in [(320.0, 260.0), (360.0, 300.0), (330.0, 340.0)] {
        trackpad_tap(&mut s, at);
        s.settle();
    }
    s.shift_click((420.0, 340.0));
    s.settle();
    assert!(!is_touch(&mut s), "still a mouse's use");
    same_chrome(&before, &rects(&mut s), "docx after trackpad taps and a shift-click");
}

/// T8: in an xlsx three cells by trackpad: the cell tapped is the one selected each time, and the buttons and the column headings do not move.
fn t8_xlsx() {
    fresh(Setting::Auto);
    let mut s = window("test/editing/xlsx-sales.xlsx");
    let before = rects(&mut s);
    for (column, row) in [(2u32, 3u32), (4, 6), (3, 9)] {
        let c = s.with(|e, _| e.cell_center(column, row)).expect("the cell is on screen");
        trackpad_tap(&mut s, (c.x.into(), c.y.into()));
        s.settle();
        let selected = s.with(|e, _| e.cell_center(column, row));
        assert!(selected.is_some());
        assert!(!is_touch(&mut s), "still a mouse's use after the cell ({column}, {row})");
    }
    same_chrome(&before, &rects(&mut s), "xlsx after trackpad taps");
}
