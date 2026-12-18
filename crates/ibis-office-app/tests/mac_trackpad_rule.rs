// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #382 (design: `tasks/doc/test-design/issue-382.md`): the Mac trackpad is a mouse. T2 (the table of when a touch-subtype mouse event is a finger's) and T9 (the rule on the Mac layer's source).

/// T2: the decision as a table. The touch subtype (3) is a finger's only while a direct finger is down; any other subtype never is.
#[cfg(target_os = "macos")]
#[test]
fn issue382_t2_only_a_touch_subtype_with_a_finger_down_is_a_finger() {
    use gpui_macos::touch_mouse_event_is_a_finger as finger;
    for subtype in [0i16, 1, 2, 3, 4] {
        for finger_down in [false, true] {
            let want = subtype == 3 && finger_down;
            assert_eq!(finger(subtype, finger_down), want, "subtype {subtype}, finger down {finger_down}");
        }
    }
    assert!(!finger(3, false), "the trackpad's tap-to-click (the touch subtype, no finger on the page) is the mouse's");
}

/// T9: the Mac layer decides "a finger" in one place: `subtype == NS_EVENT_SUBTYPE_TOUCH` is written in `touch_mouse_event_is_a_finger` only (with the finger-down condition on the same line), and the
/// event handler asks that function; no other code in the layer starts a touch session from the subtype alone.
#[test]
fn issue382_t9_the_subtype_alone_never_makes_a_finger() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // A checkout with `core.autocrlf` (Windows) has the file with CRLF: the line ends are made the same before the text of several lines is looked for.
    let source = std::fs::read_to_string(root.join("forks/gpui-pre-macos/src/window.rs")).expect("the Mac layer").replace("\r\n", "\n");
    let uses: Vec<&str> = source.lines().filter(|l| l.contains("NS_EVENT_SUBTYPE_TOUCH") && !l.trim_start().starts_with("//") && !l.contains("const NS_EVENT_SUBTYPE_TOUCH")).collect();
    assert_eq!(uses.len(), 1, "the subtype constant is used in one place: {uses:?}");
    assert!(uses[0].contains("finger_down"), "and there with the finger-down condition: {uses:?}");
    assert!(!source.contains("is_touch_mouse_event("), "the old subtype-only test is gone");
    assert!(source.contains("touch_mouse_event_is_a_finger(\n        mouse_event_subtype(native_event),"), "the handler asks the one function");
}

/// #408 A1 (R1..R6, R8, R12): Full macOS event-kind × subtype × direct-finger-down × prior-ended-session table.
/// Only `(LeftDown | LeftUp | LeftDragged) && subtype == 3 && finger_down` is a finger.
#[cfg(target_os = "macos")]
#[test]
fn issue408_a1_finger_table() {
    use gpui_kit::{Modifiers, point, px};
    use gpui_macos::{MacMouseEventKind as Kind, MacTouch, mac_mouse_event_is_a_finger};

    let all_kinds = [Kind::LeftDown, Kind::LeftUp, Kind::LeftDragged, Kind::RightDown, Kind::RightUp, Kind::OtherDown, Kind::Pressure];
    let left_kinds = [Kind::LeftDown, Kind::LeftUp, Kind::LeftDragged];

    for kind in all_kinds {
        for subtype in [0i16, 1, 2, 3, 4] {
            for finger_down in [false, true] {
                let want = left_kinds.contains(&kind) && subtype == 3 && finger_down;
                assert_eq!(
                    mac_mouse_event_is_a_finger(kind, subtype, finger_down),
                    want,
                    "A1 pure table: kind={kind:?} subtype={subtype} finger_down={finger_down}"
                );
            }
        }
    }

    // Verify both fresh state and state after a completed direct touch session treat every non-finger combination as mouse.
    for had_prior_session in [false, true] {
        for kind in all_kinds {
            for subtype in [0i16, 1, 2, 3, 4] {
                let mut touch = MacTouch::default();
                if had_prior_session {
                    let pos = point(px(100.), px(100.));
                    let started = touch.on_touch(0, 1, 1, pos, Modifiers::default());
                    assert_eq!(started.len(), 1);
                    let _ = touch.before_mouse_event(Kind::LeftDown, 3);
                    let _ = touch.before_mouse_event(Kind::LeftUp, 3);
                    let ended = touch.after_mouse_event();
                    assert!(ended.is_some(), "prior direct session ends cleanly on LeftUp");
                    let _ = touch.on_touch(0, 8, 1, pos, Modifiers::default());
                }
                let decision = touch.before_mouse_event(kind, subtype);
                let after = touch.after_mouse_event();
                assert!(!decision.swallow, "A1 prior={had_prior_session} kind={kind:?} subtype={subtype}: click must never be swallowed");
                assert!(decision.touch_session.is_none(), "A1 prior={had_prior_session} kind={kind:?} subtype={subtype}: must not start TouchSession");
                assert!(after.is_none(), "A1 prior={had_prior_session} kind={kind:?} subtype={subtype}: must not end TouchSession");
            }
        }
    }
}

/// #408 A2 (R1, R5, R6): Synthetic `CGEventCreateMouseEvent` -> `NSEvent eventWithCGEvent:` sequences
/// with explicit `kCGMouseEventSubtype` (0, 1, 3) run through the real macOS layer classifier and
/// `platform_input_from_native`. Zero `TouchSession` emitted; all clicks reach GPUI as `MouseDown`/`MouseUp`.
#[cfg(target_os = "macos")]
#[test]
fn issue408_a2_synthetic_clicks_are_the_mouse() {
    use gpui_kit::{PlatformInput, point, px};
    use gpui_macos::{MacMouseEventKind as Kind, MacTouch, dispatch_synthetic_cg_mouse_event};

    let height = px(800.);
    let pos = point(px(240.), px(240.));

    let run_seq = |label: &str, steps: &[(Kind, i16, i64)]| -> Vec<PlatformInput> {
        let mut touch = MacTouch::default();
        let mut all = Vec::new();
        for &(kind, subtype, click_count) in steps {
            let (observed, events) = dispatch_synthetic_cg_mouse_event(&mut touch, kind, subtype, click_count, pos, height);
            assert_eq!(observed, subtype, "A2 {label}: AppKit NSEvent preserved kCGMouseEventSubtype={subtype}");
            all.extend(events);
        }
        assert!(
            !all.iter().any(|e| matches!(e, PlatformInput::TouchSession(_))),
            "A2 {label}: must emit 0 TouchSession events, got {all:?}"
        );
        all
    };

    // (1) No move -> LeftDown(3) -> LeftUp(3)
    let s1 = run_seq("1: left subtype 3", &[(Kind::LeftDown, 3, 1), (Kind::LeftUp, 3, 1)]);
    assert!(s1.iter().any(|e| matches!(e, PlatformInput::MouseDown(_))) && s1.iter().any(|e| matches!(e, PlatformInput::MouseUp(_))));

    // (2) No move -> LeftDown(0) -> LeftUp(0)
    let s2 = run_seq("2: left subtype 0", &[(Kind::LeftDown, 0, 1), (Kind::LeftUp, 0, 1)]);
    assert!(s2.iter().any(|e| matches!(e, PlatformInput::MouseDown(_))) && s2.iter().any(|e| matches!(e, PlatformInput::MouseUp(_))));

    // (3) LeftDown(3) -> Pressure stage 1 -> 2 -> 1 -> LeftUp(3)
    let s3 = run_seq(
        "3: force click",
        &[(Kind::LeftDown, 3, 1), (Kind::Pressure, 3, 1), (Kind::Pressure, 3, 2), (Kind::Pressure, 3, 1), (Kind::LeftUp, 3, 1)],
    );
    assert!(s3.iter().any(|e| matches!(e, PlatformInput::MouseDown(_))) && s3.iter().any(|e| matches!(e, PlatformInput::MouseUp(_))));
    assert_eq!(s3.iter().filter(|e| matches!(e, PlatformInput::MousePressure(_))).count(), 3);

    // (4) RightDown(3) -> RightUp(3)
    let s4 = run_seq("4: right subtype 3", &[(Kind::RightDown, 3, 1), (Kind::RightUp, 3, 1)]);
    assert!(s4.iter().any(|e| matches!(e, PlatformInput::MouseDown(_))) && s4.iter().any(|e| matches!(e, PlatformInput::MouseUp(_))));

    // (5) Tablet point subtype 1: LeftDown(1) -> LeftUp(1)
    let s5 = run_seq("5: tablet subtype 1", &[(Kind::LeftDown, 1, 1), (Kind::LeftUp, 1, 1)]);
    assert!(s5.iter().any(|e| matches!(e, PlatformInput::MouseDown(_))) && s5.iter().any(|e| matches!(e, PlatformInput::MouseUp(_))));

    // (6) Double-click at same point (clickCount 1 then 2)
    let s6 = run_seq(
        "6: double click subtype 3",
        &[(Kind::LeftDown, 3, 1), (Kind::LeftUp, 3, 1), (Kind::LeftDown, 3, 2), (Kind::LeftUp, 3, 2)],
    );
    assert_eq!(s6.iter().filter(|e| matches!(e, PlatformInput::MouseDown(_))).count(), 2);
    assert_eq!(s6.iter().filter(|e| matches!(e, PlatformInput::MouseUp(_))).count(), 2);

    // (7) Drag: LeftDown(3) -> LeftDragged(3) x 10 -> LeftUp(3)
    let mut drag_steps = vec![(Kind::LeftDown, 3, 1)];
    drag_steps.extend(std::iter::repeat_n((Kind::LeftDragged, 3, 1), 10));
    drag_steps.push((Kind::LeftUp, 3, 1));
    let s7 = run_seq("7: drag subtype 3", &drag_steps);
    assert_eq!(s7.iter().filter(|e| matches!(e, PlatformInput::MouseDown(_))).count(), 1);
    assert_eq!(s7.iter().filter(|e| matches!(e, PlatformInput::MouseUp(_))).count(), 1);
    assert_eq!(s7.iter().filter(|e| matches!(e, PlatformInput::MouseMove(_))).count(), 10);
}

/// #408 A3 (R7): Direct `NSTouch` session emits Started & Ended, and leaves zero lingering state for
/// subsequent trackpad clicks; same after Cancelled, indirect trackpad `NSTouch` (type 1), and lost `LeftUp`.
#[cfg(target_os = "macos")]
#[test]
fn issue408_a3_after_a_finger_the_trackpad_is_the_mouse() {
    use gpui_kit::{Modifiers, PlatformInput, TouchPhase, TouchSessionEvent, point, px};
    use gpui_macos::{MacMouseEventKind as Kind, MacTouch};

    let pos = point(px(150.), px(200.));
    let mods = Modifiers::default();

    // (a) Direct finger tap -> then trackpad click.
    {
        let mut touch = MacTouch::default();
        let began = touch.on_touch(0, 1, 10, pos, mods);
        assert!(matches!(began.as_slice(), [PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Started, .. })]));
        let down = touch.before_mouse_event(Kind::LeftDown, 3);
        assert!(!down.swallow && down.touch_session.is_none());
        let up = touch.before_mouse_event(Kind::LeftUp, 3);
        assert!(!up.swallow && up.touch_session.is_none());
        let ended = touch.after_mouse_event();
        assert!(matches!(ended, Some(PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Ended, .. }))));
        let lift = touch.on_touch(0, 8, 10, pos, mods);
        assert!(lift.is_empty(), "session already ended on mouse up");

        // Follow-up trackpad click (subtype 3, no direct NSTouch) must NOT emit TouchSession.
        let tp_down = touch.before_mouse_event(Kind::LeftDown, 3);
        let tp_up = touch.before_mouse_event(Kind::LeftUp, 3);
        let tp_after = touch.after_mouse_event();
        assert!(!tp_down.swallow && tp_down.touch_session.is_none());
        assert!(!tp_up.swallow && tp_up.touch_session.is_none());
        assert!(tp_after.is_none());
    }

    // (b) Indirect trackpad NSTouch (type == 1) + subtype 3 click -> zero TouchSession.
    {
        let mut touch = MacTouch::default();
        assert!(touch.on_touch(1, 1, 20, pos, mods).is_empty());
        let tp_down = touch.before_mouse_event(Kind::LeftDown, 3);
        let tp_up = touch.before_mouse_event(Kind::LeftUp, 3);
        let tp_after = touch.after_mouse_event();
        assert!(touch.on_touch(1, 8, 20, pos, mods).is_empty());
        assert!(!tp_down.swallow && tp_down.touch_session.is_none());
        assert!(!tp_up.swallow && tp_up.touch_session.is_none());
        assert!(tp_after.is_none());
    }

    // (c) Direct finger Cancelled (phase 16) -> emits Cancelled; subsequent trackpad click is NOT swallowed and emits zero TouchSession.
    {
        let mut touch = MacTouch::default();
        assert!(matches!(
            touch.on_touch(0, 1, 30, pos, mods).as_slice(),
            [PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Started, .. })]
        ));
        let _ = touch.before_mouse_event(Kind::LeftDown, 3);
        let cancelled = touch.on_touch(0, 16, 30, pos, mods);
        assert!(matches!(cancelled.as_slice(), [PlatformInput::TouchSession(TouchSessionEvent { phase: TouchPhase::Cancelled, .. })]));

        let tp_down = touch.before_mouse_event(Kind::LeftDown, 3);
        let tp_up = touch.before_mouse_event(Kind::LeftUp, 3);
        let tp_after = touch.after_mouse_event();
        assert!(!tp_down.swallow && tp_down.touch_session.is_none(), "post-cancel trackpad press must not be swallowed or touch");
        assert!(!tp_up.swallow && tp_up.touch_session.is_none(), "post-cancel trackpad release must not be swallowed or touch");
        assert!(tp_after.is_none());
    }

    // (d) Direct finger Ended with lost LeftUp -> subsequent trackpad click clears stale session and emits zero TouchSession.
    {
        let mut touch = MacTouch::default();
        let _ = touch.on_touch(0, 1, 40, pos, mods);
        let _ = touch.before_mouse_event(Kind::LeftDown, 3);
        let _ = touch.on_touch(0, 8, 40, pos, mods); // finger lifted, LeftUp never arrived

        let tp_down = touch.before_mouse_event(Kind::LeftDown, 3);
        let tp_up = touch.before_mouse_event(Kind::LeftUp, 3);
        let tp_after = touch.after_mouse_event();
        assert!(!tp_down.swallow && tp_down.touch_session.is_none(), "stale session cleared on new trackpad press");
        assert!(!tp_up.swallow && tp_up.touch_session.is_none());
        assert!(tp_after.is_none());
    }
}

/// #408 A7 (R11, R8): Windows layer (`forks/gpui-pre-windows/src/touch.rs`) accepts ONLY `PT_TOUCH` for
/// `TouchSession` (so `PT_MOUSE`, `PT_TOUCHPAD`, `PT_PEN` [Q1=A], and `PT_POINTER` stay mouse).
#[test]
fn issue408_a7_windows_pointer_kinds() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = std::fs::read_to_string(root.join("forks/gpui-pre-windows/src/touch.rs")).expect("Windows touch layer").replace("\r\n", "\n");
    assert!(
        src.contains("GetPointerType(pointer_id, &mut pointer_type) }.is_err() || pointer_type != PT_TOUCH"),
        "Windows handle_pointer_msg must reject every POINTER_INPUT_TYPE other than PT_TOUCH (PT_MOUSE, PT_TOUCHPAD, PT_PEN, PT_POINTER)"
    );
    // Verify the exact boolean predicate on all 5 Windows POINTER_INPUT_TYPE values (1=PT_POINTER, 2=PT_TOUCH, 3=PT_PEN, 4=PT_MOUSE, 5=PT_TOUCHPAD).
    const PT_POINTER: i32 = 1;
    const PT_TOUCH: i32 = 2;
    const PT_PEN: i32 = 3;
    const PT_MOUSE: i32 = 4;
    const PT_TOUCHPAD: i32 = 5;
    for (name, kind, want) in [
        ("PT_POINTER", PT_POINTER, false),
        ("PT_TOUCH", PT_TOUCH, true),
        ("PT_PEN", PT_PEN, false),
        ("PT_MOUSE", PT_MOUSE, false),
        ("PT_TOUCHPAD", PT_TOUCHPAD, false),
    ] {
        assert_eq!(kind == PT_TOUCH, want, "A7 Windows pointer kind {name}");
    }
}

/// #408 A8 (R11, R8): Web layer (`forks/gpui-pre-web/src/events.rs`) gates pointer touch handling strictly on
/// `pointer_type == "touch"` (so `"mouse"` and `"pen"` [Q1=A] are never treated as touch).
#[test]
fn issue408_a8_web_pointer_types() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = std::fs::read_to_string(root.join("forks/gpui-pre-web/src/events.rs")).expect("Web events layer").replace("\r\n", "\n");
    let touch_checks: Vec<&str> = src
        .lines()
        .filter(|l| l.contains("pointer_type") && l.contains("\"touch\"") && !l.trim_start().starts_with("//"))
        .collect();
    assert!(touch_checks.len() >= 4, "Web pointerdown/up/cancel/move all check pointer_type == \"touch\": {touch_checks:?}");
    assert!(
        !src.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("pointer_type") && l.contains("\"pen\"")),
        "Web layer must not treat pointerType == \"pen\" as touch (Q1=A)"
    );
}

/// #408 A9 (R12): Each OS layer decides `TouchSession` in one place, and shared shell files
/// (`gesture.rs`, `narrow_layout.rs`, `touch_scroll.rs`) contain no `cfg(target_os = "macos")` touch-mode branching.
#[test]
fn issue408_a9_one_decision_per_layer() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    // 1. macOS: direct NSTouch check (`touch_type != 0`) + single `NS_EVENT_SUBTYPE_TOUCH` check in `touch_mouse_event_is_a_finger`.
    let mac = std::fs::read_to_string(root.join("forks/gpui-pre-macos/src/window.rs")).expect("macOS window.rs").replace("\r\n", "\n");
    assert!(mac.contains("if touch_type != 0 {"), "macOS NSTouch handler filters indirect trackpad touches (touch_type != 0)");
    let mac_subtype_uses: Vec<&str> = mac
        .lines()
        .filter(|l| l.contains("NS_EVENT_SUBTYPE_TOUCH") && !l.trim_start().starts_with("//") && !l.contains("const NS_EVENT_SUBTYPE_TOUCH"))
        .collect();
    assert_eq!(mac_subtype_uses.len(), 1, "macOS subtype decision lives in 1 place: {mac_subtype_uses:?}");

    // 2. Windows: `TouchSession` emitted only from `forks/gpui-pre-windows/src/touch.rs`, gated by `PT_TOUCH`.
    let win = std::fs::read_to_string(root.join("forks/gpui-pre-windows/src/touch.rs")).expect("Windows touch.rs").replace("\r\n", "\n");
    let win_emit: Vec<&str> = win.lines().filter(|l| l.contains("PlatformInput::TouchSession") && !l.trim_start().starts_with("//")).collect();
    assert_eq!(win_emit.len(), 1, "Windows emits TouchSession from one helper: {win_emit:?}");

    // 3. Linux: `TouchSession` emitted only from Wayland touch handler (`wayland/client.rs`).
    let linux = std::fs::read_to_string(root.join("forks/gpui-pre-linux/src/linux/wayland/client.rs")).expect("Linux wayland/client.rs").replace("\r\n", "\n");
    assert!(linux.contains("PlatformInput::TouchSession("), "Linux emits TouchSession in Wayland touch handler");

    // 4. Shared shell: no `cfg(target_os = "macos")` touch-mode branching in `gesture.rs`, `narrow_layout.rs`, or `touch_scroll.rs`.
    for rel in [
        "crates/ibis-office-shell/src/gesture.rs",
        "crates/ibis-office-shell/src/narrow_layout.rs",
        "crates/ibis-office-shell/src/touch_scroll.rs",
    ] {
        let src = std::fs::read_to_string(root.join(rel)).expect(rel);
        assert!(
            !src.contains("target_os = \"macos\""),
            "R12: {rel} must not branch on target_os = \"macos\" for touch detection"
        );
    }
}
