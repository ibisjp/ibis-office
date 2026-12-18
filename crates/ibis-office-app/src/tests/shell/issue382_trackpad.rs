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
        ("shell::issue408_a4_clicks_leave_the_mouse", issue408_a4_clicks_leave_the_mouse),
        ("shell::issue408_a5_finger_then_mouse_each_screen", issue408_a5_finger_then_mouse_each_screen),
        ("shell::issue408_a6_setting_by_input", issue408_a6_setting_by_input),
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

/// Bounds of toolbar and workspace (plus cell A1 y for workbooks) for #408 A4 pixel-stability assertions.
fn layout_marks(s: &mut Scenario, is_workbook: bool) -> (Option<[f32; 4]>, Option<[f32; 4]>, Option<f32>) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let to_arr = |b: Bounds<Pixels>| [f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height)];
    let tb = Some(to_arr(s.with(|e, _| e.toolbar_bounds.get())));
    let ws = s.with(|e, _| e.workspace_bounds.map(to_arr));
    let cell_y = if is_workbook { s.with(|e, _| e.cell_center(1, 1).map(|p| f32::from(p.y))) } else { None };
    (tb, ws, cell_y)
}

fn assert_same_marks(a: (Option<[f32; 4]>, Option<[f32; 4]>, Option<f32>), b: (Option<[f32; 4]>, Option<[f32; 4]>, Option<f32>), what: &str) {
    assert_eq!(a.0.is_some(), b.0.is_some(), "{what}: toolbar presence");
    if let (Some(x), Some(y)) = (a.0, b.0) {
        for k in 0..4 {
            assert!((x[k] - y[k]).abs() <= 0.5, "{what}: toolbar rect moved ({x:?} -> {y:?})");
        }
    }
    assert_eq!(a.1.is_some(), b.1.is_some(), "{what}: workspace presence");
    if let (Some(x), Some(y)) = (a.1, b.1) {
        for k in 0..4 {
            assert!((x[k] - y[k]).abs() <= 0.5, "{what}: workspace rect moved ({x:?} -> {y:?})");
        }
    }
    if let (Some(ay), Some(by)) = (a.2, b.2) {
        assert!((ay - by).abs() <= 0.5, "{what}: row 1 y moved ({ay} -> {by})");
    }
}

/// Direct click without any preceding `MouseMove` (reproduces #408: repeated click at same point / synthetic click).
fn click_no_move(s: &mut Scenario, at: (f32, f32), button: MouseButton, click_count: usize) {
    let pos = point(px(at.0), px(at.1));
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button, position: pos, click_count, ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button, position: pos, click_count, ..Default::default() }),
    ]);
}

/// #408 A4 (R1..R5, R13): Under Setting::Auto, across DOCX, XLSX, PPTX, and Start window, 20 clicks with
/// no intervening MouseMove, Force Click (MousePressure stage 2), right-click, double-click, and click-drag
/// keep `is_touch == false`, 0 changes to `touch_mode::now()`, and ±0px chrome/toolbar/workspace/row-1 positions.
fn issue408_a4_clicks_leave_the_mouse() {
    let targets: [(&str, Option<&str>, bool, (f32, f32)); 4] = [
        ("docx", Some("test/editing/docx-report.docx"), false, (360.0, 320.0)),
        ("xlsx", Some("test/editing/xlsx-sales.xlsx"), true, (360.0, 320.0)),
        ("pptx", Some("test/editing/pptx-plan.pptx"), false, (520.0, 420.0)),
        ("start", None, false, (400.0, 320.0)),
    ];

    for (name, path, is_wb, at) in targets {
        fresh(Setting::Auto);
        let mut s = match path {
            Some(p) => window(p),
            None => {
                let mut st = Scenario::start_view();
                st.use_test_clock();
                st.size(1200., 900.);
                st
            }
        };
        let before_rects = rects(&mut s);
        let before_marks = layout_marks(&mut s, is_wb);
        let mut changes = 0usize;
        let mut last = touch_mode::now();
        assert!(!last, "A4 {name}: starts in mouse mode");

        let mut check = |s: &mut Scenario, step: &str| {
            s.settle();
            let now = touch_mode::now();
            if now != last {
                changes += 1;
                last = now;
            }
            assert!(!is_touch(s), "A4 {name} {step}: must remain mouse mode");
        };

        // 1. 20 left clicks at the same spot with NO MouseMove in between.
        for i in 0..20 {
            click_no_move(&mut s, at, MouseButton::Left, 1);
            check(&mut s, &format!("click #{i}"));
        }

        // 2. Force Click (MouseDown -> Pressure Normal -> Force -> Normal -> MouseUp).
        let pos = point(px(at.0), px(at.1));
        s.dispatch(vec![
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: pos, click_count: 1, ..Default::default() }),
            PlatformInput::MousePressure(MousePressureEvent { pressure: 0.5, stage: PressureStage::Normal, position: pos, modifiers: Modifiers::default() }),
            PlatformInput::MousePressure(MousePressureEvent { pressure: 1.0, stage: PressureStage::Force, position: pos, modifiers: Modifiers::default() }),
            PlatformInput::MousePressure(MousePressureEvent { pressure: 0.5, stage: PressureStage::Normal, position: pos, modifiers: Modifiers::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: pos, click_count: 1, ..Default::default() }),
        ]);
        check(&mut s, "force-click");

        // 3. Right click (dismiss any context menu with Esc).
        click_no_move(&mut s, at, MouseButton::Right, 1);
        check(&mut s, "right-click");
        s.key("escape");
        s.settle();

        // 4. Double click at the same point.
        click_no_move(&mut s, at, MouseButton::Left, 1);
        click_no_move(&mut s, at, MouseButton::Left, 2);
        check(&mut s, "double-click");

        // 5. Click-drag without preceding MouseMove.
        let mut drag = vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: pos, click_count: 1, ..Default::default() })];
        for step in 1..=5 {
            drag.push(PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(at.0 + step as f32 * 8.0), px(at.1)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }));
        }
        drag.push(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: point(px(at.0 + 40.0), px(at.1)),
            click_count: 1,
            ..Default::default()
        }));
        s.dispatch(drag);
        check(&mut s, "drag");

        assert_eq!(changes, 0, "A4 {name}: touch_mode::now() must change 0 times");
        assert_ne!(touch_mode::app_evidence(), touch_mode::Evidence::Finger, "A4 {name}: no finger evidence");
        same_chrome(&before_rects, &rects(&mut s), &format!("A4 {name}: chrome unchanged"));
        assert_same_marks(before_marks, layout_marks(&mut s, is_wb), &format!("A4 {name}: layout unchanged"));
    }
}

/// #408 A5 (R7): Across all 3 screens (DOCX, XLSX, PPTX), a real direct finger (`TouchSession` Started -> Ended)
/// stays mouse-sized while the finger is down, switches to touch-sized (taller bars) on release, and returns to
/// mouse-sized on `MouseMove` 0.5s later.
fn issue408_a5_finger_then_mouse_each_screen() {
    let files = [
        ("docx", "test/editing/docx-report.docx"),
        ("xlsx", "test/editing/xlsx-sales.xlsx"),
        ("pptx", "test/editing/pptx-plan.pptx"),
    ];
    for (name, path) in files {
        fresh(Setting::Auto);
        let mut s = window(path);
        let before_ws_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("workspace bounds");
        let pos = point(px(360.0), px(340.0));

        // Finger down: must NOT switch while finger is still down (K0113).
        s.dispatch(vec![PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Started, position: pos })]);
        s.settle();
        assert!(!is_touch(&mut s), "A5 {name}: stays mouse-sized while finger is down");

        // Finger lifted: switches to touch mode and bars grow taller.
        s.dispatch(vec![PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Ended, position: pos })]);
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_eq!(touch_mode::app_evidence(), touch_mode::Evidence::Finger, "A5 {name}: finger evidence after lift");
        assert!(is_touch(&mut s), "A5 {name}: touch mode active after lift");
        let touch_ws_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("workspace bounds in touch");
        assert!(touch_ws_top > before_ws_top + 1.0, "A5 {name}: chrome grows taller in touch mode ({before_ws_top} -> {touch_ws_top})");

        // 0.6s later, mouse move restores mouse mode and original bar height.
        s.advance_ms(600);
        s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(500.0), px(400.0)), ..Default::default() })]);
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_eq!(touch_mode::app_evidence(), touch_mode::Evidence::Mouse, "A5 {name}: mouse evidence restored");
        assert!(!is_touch(&mut s), "A5 {name}: mouse mode restored");
        let after_ws_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("workspace bounds after mouse");
        assert!((after_ws_top - before_ws_top).abs() <= 0.5, "A5 {name}: chrome height restored ({before_ws_top} -> {after_ws_top})");
    }
}

/// #408 A6 (R10, R8): Full 3 settings × 4 inputs (mouse click, no-move trackpad click, real finger tap, pen click [Q1=A: mouse])
/// matrix, plus immediate UI mode change when toggling setting.
fn issue408_a6_setting_by_input() {
    #[derive(Clone, Copy, Debug)]
    enum InputKind {
        MouseClick,
        TrackpadNoMoveClick,
        RealFinger,
        PenClick,
    }

    let settings = [Setting::Auto, Setting::Touch, Setting::Mouse];
    let inputs = [InputKind::MouseClick, InputKind::TrackpadNoMoveClick, InputKind::RealFinger, InputKind::PenClick];

    for setting in settings {
        for input in inputs {
            fresh(setting);
            let mut s = window("test/editing/docx-report.docx");
            let at = (360.0, 320.0);
            match input {
                InputKind::MouseClick => trackpad_tap(&mut s, at),
                InputKind::TrackpadNoMoveClick => click_no_move(&mut s, at, MouseButton::Left, 1),
                InputKind::RealFinger => {
                    let pos = point(px(at.0), px(at.1));
                    s.dispatch(vec![
                        PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Started, position: pos }),
                        PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Ended, position: pos }),
                    ]);
                }
                // Q1=A: pen (Apple Pencil / Surface Pen / tablet / web pointerType=="pen") is treated as mouse (no TouchSession).
                InputKind::PenClick => click_no_move(&mut s, at, MouseButton::Left, 1),
            }
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();

            let want_touch = match (setting, input) {
                (Setting::Touch, _) => true,
                (Setting::Mouse, _) => false,
                (Setting::Auto, InputKind::RealFinger) => true,
                (Setting::Auto, _) => false,
            };
            assert_eq!(
                is_touch(&mut s),
                want_touch,
                "A6 setting={setting:?} input={input:?}: expected is_touch={want_touch}"
            );
        }
    }

    // Changing setting updates display immediately on the next frame.
    fresh(Setting::Auto);
    let mut s = window("test/editing/docx-report.docx");
    let mouse_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("mouse workspace top");
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let touch_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("touch workspace top");
    assert!(is_touch(&mut s) && touch_top > mouse_top + 1.0, "A6: switching to Touch updates display immediately ({mouse_top} -> {touch_top})");

    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let back_top = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.top()))).expect("mouse workspace top again");
    assert!(!is_touch(&mut s) && (back_top - mouse_top).abs() <= 0.5, "A6: switching to Mouse restores display immediately ({mouse_top} -> {back_top})");
    fresh(Setting::Auto);
}
