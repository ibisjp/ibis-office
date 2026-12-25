// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`TouchEvent`s, as gpui's recognizer takes them), so nothing here needs a hover (testRule.md, section 9).
//! K0287 (mac-hbounce; the user, 2026-12-18, Android A303SH: "xlsxを開いて右にフリックすると、ヘッダ列より左が表示されますが、そこで減速してもとに戻るまでの時間が長いです。
//! 下にフリックではそのようなことがありません。縦と横で違うのですか？" / "戻る時間で横と縦で違う気がします。"): the stretch past an end and its return behave the same across
//! (the left end) as down (the top end), as `UIScrollView` does: after the fingers lift the stretch does not go on building up with the coasting, and it springs back at once.
//! Design: `tasks/doc/test-design/K0287.md` (the numbers H.. are its table's).
//!
//! What is measured, for a gesture on one axis, from the moment the fingers lift: the stretch on that axis (`touch_overscroll`) every 16 ms for 3 s. The return is the critically damped
//! spring of K0065 U7, `(x0 + (v0 + w x0) t) e^(-w t)` with `w = 2 pi / spring_period` (K0156: `motion_params().spring_period`, 0.5 s): whatever the speed at the lift, it is at its
//! farthest no later than `1 / w` (80 ms) after it, it never stands still while it is stretched (the spring moves until it is back), and it is back (under 1 px) within a second
//! (`(100 + (6000 + 1257) 0.7) e^(-8.8)` = 0.8 px: a stretch of 100 px let go at 6000 px/s is back in 0.7 s). The user's video: across, the stretch grew for 0.5 s after the lift, to
//! eight tenths of the width, stood for 1.3 s and was back after 2 s; down, it came back at once.
//!
//! A platform's own path (Android's, iOS's touches) is not exercised here: the design's D1 and D2 ask for it on the emulator and the simulator (`tasks/doc/requests/K0287-devices.md`).
use crate::shell::scenario::Scenario;
use gpui_kit::scroll_motion::motion_params;
use gpui_kit::*;
#[allow(unused_imports)]
use ibis_office_docx::ext::*;
#[allow(unused_imports)]
use ibis_office_xlsx::ext::*;
use ibis_office_base::touch_mode::{self, Setting};

/// Every test of the design (H01..H33).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::mac_hbounce_h01_xlsx_flick_one_finger_across", h01),
        ("shell::mac_hbounce_h02_xlsx_flick_one_finger_down", h02),
        ("shell::mac_hbounce_h03_xlsx_hold_and_lift_two_fingers_across", h03),
        ("shell::mac_hbounce_h04_xlsx_hold_and_lift_two_fingers_down", h04),
        ("shell::mac_hbounce_h05_xlsx_caught_and_lifted_one_finger_across", h05),
        ("shell::mac_hbounce_h06_xlsx_caught_and_lifted_one_finger_down", h06),
        ("shell::mac_hbounce_h07_pptx_flick_two_fingers_across", h07),
        ("shell::mac_hbounce_h08_pptx_flick_two_fingers_down", h08),
        ("shell::mac_hbounce_h09_pptx_hold_and_lift_one_finger_across", h09),
        ("shell::mac_hbounce_h10_pptx_hold_and_lift_one_finger_down", h10),
        ("shell::mac_hbounce_h11_pptx_caught_and_lifted_two_fingers_across", h11),
        ("shell::mac_hbounce_h12_pptx_caught_and_lifted_two_fingers_down", h12),
        ("shell::mac_hbounce_h13_docx_flick_one_finger_across", h13),
        ("shell::mac_hbounce_h14_docx_flick_one_finger_down", h14),
        ("shell::mac_hbounce_h15_docx_hold_and_lift_two_fingers_across", h15),
        ("shell::mac_hbounce_h16_docx_hold_and_lift_two_fingers_down", h16),
        ("shell::mac_hbounce_h17_docx_caught_and_lifted_two_fingers_across", h17),
        ("shell::mac_hbounce_h18_docx_caught_and_lifted_two_fingers_down", h18),
        ("shell::mac_hbounce_h19_xlsx_flick_two_fingers_across_after_a_pull_down", h19),
        ("shell::mac_hbounce_h20_xlsx_flick_two_fingers_down_after_a_pull_across", h20),
        ("shell::mac_hbounce_h21_pptx_caught_one_finger_across_after_a_pull_down", h21),
        ("shell::mac_hbounce_h22_pptx_caught_one_finger_down_after_a_pull_across", h22),
        ("shell::mac_hbounce_h23_docx_hold_and_lift_one_finger_across_after_a_pull_down", h23),
        ("shell::mac_hbounce_h24_docx_hold_and_lift_one_finger_down_after_a_pull_across", h24),
        ("shell::mac_hbounce_h25_xlsx_across_and_down_return_alike", h25),
        ("shell::mac_hbounce_h26_pptx_across_and_down_return_alike", h26),
        ("shell::mac_hbounce_h27_docx_across_and_down_return_alike", h27),
        ("shell::mac_hbounce_h28_xlsx_a_flick_away_from_the_end_does_not_stretch", h28),
        ("shell::mac_hbounce_h29_an_empty_workbook_flicked_across_springs_back", h29),
        ("shell::mac_hbounce_h30_a_tablet_sized_workbook_flicked_across_springs_back", h30),
        ("shell::mac_hbounce_h31_xlsx_flick_across_after_a_flick_down", h31),
        ("shell::mac_hbounce_h32_xlsx_flick_down_after_a_flick_across", h32),
        ("shell::mac_hbounce_h33_xlsx_flick_across_after_a_flick_across", h33),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Xlsx,
    Pptx,
    Docx,
    /// A new, empty workbook.
    EmptyXlsx,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Axis {
    /// The fingers go right: the content is pulled past its left end.
    Across,
    /// The fingers go down: the content is pulled past its top end.
    Down,
}

impl Axis {
    fn other(self) -> Axis {
        match self {
            Axis::Across => Axis::Down,
            Axis::Down => Axis::Across,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Gesture {
    /// The user's: 300 px toward the end in 96 ms, the fingers lifted where the last move left them, at speed.
    Flick,
    /// 150 px toward the end in 480 ms, the fingers held still for 200 ms, then lifted where they are (an `Ended` with no move since the last `Moved`).
    HoldAndLift,
    /// The flick, and 48 ms after its lift (the content past the end) a finger put down and lifted 48 ms later where it went down (a `Started` and an `Ended` with no move).
    CaughtAndLifted,
}

const STEP_MS: u64 = 16;
/// How long the stretch is watched after the lift.
const WATCH_MS: u64 = 3000;
/// Within this the stretch is back at the end, whatever the speed at the lift (the module's note: the spring brings 100 px let go at 6000 px/s back in 0.7 s).
const BACK_WITHIN_MS: u64 = 1000;

fn touch(id: u64, phase: TouchPhase, x: f32, y: f32) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(id), phase, position: point(px(x), px(y)), predicted_position: None, force: None })
}

/// The screen, with fingers seen (the bars are a finger's size from the start), at its top left end. A phone's size (402 × 800) unless `size` says.
fn open(screen: Screen, size: (f32, f32)) -> Scenario {
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = match screen {
        Screen::Xlsx => Scenario::open("test/editing/xlsx-sales.xlsx"),
        Screen::EmptyXlsx => Scenario::new_document(ibis_formats::Kind::Workbook),
        Screen::Docx => Scenario::open("test/editing/docx-report.docx"),
        Screen::Pptx => Scenario::new_document(ibis_formats::Kind::Presentation),
    };
    s.use_test_clock();
    s.size(size.0, size.1);
    s.settle();
    // The document and the slide zoomed to 300 % scroll both ways; they are put at their top left end (as K0065's tests put the slide).
    if matches!(screen, Screen::Docx | Screen::Pptx) {
        s.update(|e, w, cx| e.set_zoom(Some(3.0), w, cx));
        s.settle();
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        });
    }
    if matches!(screen, Screen::Docx | Screen::Pptx) {
        let room = s.with(|e, _| e.workspace_scroll.max_offset());
        assert!(f32::from(room.x) > 50.0 && f32::from(room.y) > 50.0, "{screen:?} at 300 %: it scrolls both ways (setup; room {room:?})");
    }
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_overscroll()), (0.0, 0.0), "{screen:?}: no stretch to start with");
    s
}

/// Where the content is (x, y): the sheet's first cell's middle, the document's and the slide's scroll offset.
fn position(s: &mut Scenario) -> (f32, f32) {
    if s.with(|e, _| e.sheet_state().is_some()) {
        return s.with(|e, _| e.cell_center(0, 0).map(|p| (f32::from(p.x), f32::from(p.y)))).expect("the first cell is shown");
    }
    s.with(|e, _| {
        let o = e.workspace_scroll.offset();
        (f32::from(o.x), f32::from(o.y))
    })
}

fn stretch(s: &mut Scenario, axis: Axis) -> f32 {
    let (x, y) = s.with(|e, _| e.touch_overscroll());
    match axis {
        Axis::Across => x,
        Axis::Down => y,
    }
}

fn body(s: &mut Scenario) -> Bounds<Pixels> {
    s.with(|e, _| e.workspace_bounds).expect("the workspace is laid out")
}

/// The fingers (1 or 2, 120 px apart across the other axis) put down in the middle of the body less half of `travel`, moved `travel` px along `axis` in `ms` (a move each 16 ms),
/// and lifted where they are when `lift`. Returns where they are.
fn fingers(s: &mut Scenario, count: usize, axis: Axis, travel: f32, ms: u64, lift: bool) -> Vec<(f32, f32)> {
    let c = body(s).center();
    let (cx, cy) = (f32::from(c.x), f32::from(c.y));
    let (dx, dy) = match axis {
        Axis::Across => (travel, 0.0),
        Axis::Down => (0.0, travel),
    };
    let apart: Vec<(f32, f32)> = match (count, axis) {
        (1, _) => vec![(0.0, 0.0)],
        (_, Axis::Across) => vec![(0.0, -60.0), (0.0, 60.0)],
        (_, Axis::Down) => vec![(-60.0, 0.0), (60.0, 0.0)],
    };
    let start: Vec<(f32, f32)> = apart.iter().map(|(ax, ay)| (cx + ax - dx / 2.0, cy + ay - dy / 2.0)).collect();
    s.dispatch(start.iter().enumerate().map(|(i, &(x, y))| touch(i as u64 + 1, TouchPhase::Started, x, y)).collect());
    let steps = (ms / STEP_MS).max(1);
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        s.dispatch(start.iter().enumerate().map(|(i, &(x, y))| touch(i as u64 + 1, TouchPhase::Moved, x + dx * t, y + dy * t)).collect());
        s.advance_ms(STEP_MS);
    }
    let end: Vec<(f32, f32)> = start.iter().map(|&(x, y)| (x + dx, y + dy)).collect();
    if lift {
        lift_at(s, &end);
    }
    end
}

fn lift_at(s: &mut Scenario, at: &[(f32, f32)]) {
    s.dispatch(at.iter().enumerate().map(|(i, &(x, y))| touch(i as u64 + 1, TouchPhase::Ended, x, y)).collect());
}

/// The stretch on `axis` each 16 ms for `WATCH_MS`, from the lift, and the other axis's stretch at its largest meanwhile.
fn watch(s: &mut Scenario, axis: Axis) -> (Vec<f32>, f32) {
    let mut out = vec![stretch(s, axis)];
    let mut other = stretch(s, axis.other()).abs();
    // Only the clock moves (no `settle`, which redraws the window whether or not anything asked): as on a phone, a frame is drawn only when something asked for one, so a
    // return that does not ask for its frames stands still here as it does there.
    for _ in 0..(WATCH_MS / STEP_MS) {
        s.advance_ms(STEP_MS);
        out.push(stretch(s, axis));
        other = other.max(stretch(s, axis.other()).abs());
    }
    (out, other)
}

/// What the stretch after a lift did.
#[derive(Debug)]
struct Return {
    at_lift: f32,
    farthest: f32,
    /// When it was farthest (ms after the lift).
    farthest_ms: u64,
    /// When it was back under 1 px to stay (ms after the lift; `None`: not within `WATCH_MS`).
    back_ms: Option<u64>,
    /// The longest time it stood still (moved under 0.25 px a frame) while stretched more than 3 px (ms).
    stood_ms: u64,
}

fn read_return(series: &[f32]) -> Return {
    let a: Vec<f32> = series.iter().map(|v| v.abs()).collect();
    let (farthest_i, farthest) = a.iter().copied().enumerate().fold((0, 0.0f32), |best, (i, v)| if v > best.1 { (i, v) } else { best });
    let back = (0..a.len()).find(|&i| a[i..].iter().all(|v| *v < 1.0));
    let (mut stood, mut run) = (0u64, 0u64);
    for w in a.windows(2) {
        // Over 3 px: under it the spring's own tail moves less than 0.25 px a frame (w x dt = 12.6 x 3 x 0.016 = 0.6 px at 3 px; 0.24 px at 1.2 px).
        if w[1] > 3.0 && (w[1] - w[0]).abs() < 0.25 {
            run += STEP_MS;
            stood = stood.max(run);
        } else {
            run = 0;
        }
    }
    Return { at_lift: a[0], farthest, farthest_ms: farthest_i as u64 * STEP_MS, back_ms: back.map(|i| i as u64 * STEP_MS), stood_ms: stood }
}

/// The spring's `1 / w` (ms): the latest a critically damped spring let go with any speed toward the outside is at its farthest.
fn spring_peak_ms() -> u64 {
    let w = std::f32::consts::TAU / motion_params().spring_period;
    (1000.0 / w).ceil() as u64
}

/// Does `gesture` with `count` fingers along `axis` on `s` (at its top left end) and gives what the stretch did from the last lift. Checks first that the gesture stretched it.
fn gesture_return(s: &mut Scenario, what: &str, gesture: Gesture, count: usize, axis: Axis) -> (Return, f32) {
    match gesture {
        Gesture::Flick => {
            fingers(s, count, axis, 300.0, 96, true);
        }
        Gesture::HoldAndLift => {
            let at = fingers(s, count, axis, 150.0, 480, false);
            for _ in 0..(200 / STEP_MS) {
                s.advance_ms(STEP_MS);
            }
            s.settle();
            assert!(stretch(s, axis).abs() > 10.0, "{what}: held past the end, it is stretched ({})", stretch(s, axis));
            lift_at(s, &at);
        }
        Gesture::CaughtAndLifted => {
            fingers(s, count, axis, 300.0, 96, true);
            for _ in 0..(48 / STEP_MS) {
                s.advance_ms(STEP_MS);
            }
            s.settle();
            let c = body(s).center();
            let (x, y) = (f32::from(c.x), f32::from(c.y));
            s.dispatch(vec![touch(9, TouchPhase::Started, x, y)]);
            for _ in 0..(48 / STEP_MS) {
                s.advance_ms(STEP_MS);
            }
            s.settle();
            assert!(stretch(s, axis).abs() > 5.0, "{what}: caught past the end, it is stretched ({})", stretch(s, axis));
            s.dispatch(vec![touch(9, TouchPhase::Ended, x, y)]);
        }
    }
    let (series, other) = watch(s, axis);
    let r = read_return(&series);
    let shown: Vec<String> = series.iter().take(80).map(|v| format!("{v:.0}")).collect();
    eprintln!("mac-hbounce {what}: stretch every 16 ms from the lift: {}", shown.join(" "));
    if gesture == Gesture::Flick {
        assert!(r.farthest > 5.0, "{what}: the flick took it past the end ({r:?})");
    }
    (r, other)
}

/// H01..H24: the stretch after the lift does what the spring does: farthest no later than `1 / w` after the lift (with a frame's room), never standing still while stretched for
/// more than a frame, back within `BACK_WITHIN_MS`, after a hold and lift (no speed) never farther than at the lift; the other axis never stretched; the content back where it was.
fn case(screen: Screen, gesture: Gesture, count: usize, axis: Axis, pull_first: bool) {
    case_after(screen, gesture, count, axis, if pull_first { Before::Pull } else { Before::Nothing })
}

/// What was done before the gesture.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Before {
    Nothing,
    /// The other axis pulled past its end (150 px in 480 ms) and let go where the fingers were.
    Pull,
    /// A flick (one finger, the user's) past the end along this axis, let to come back (K0287: what a hand on a phone did before the flick that overshot).
    Flick(Axis),
}

fn case_after(screen: Screen, gesture: Gesture, count: usize, axis: Axis, before: Before) {
    let what = format!("{screen:?} {gesture:?} {count} finger(s) {axis:?} after {before:?}");
    let mut s = open(screen, (402.0, 800.0));
    let rest = position(&mut s);
    if let Before::Flick(first) = before {
        fingers(&mut s, 1, first, 300.0, 96, true);
        for _ in 0..(1500 / STEP_MS) {
            s.advance_ms(STEP_MS);
        }
        s.settle();
        assert!(stretch(&mut s, first).abs() < 1.0, "{what}: the first flick is back ({})", stretch(&mut s, first));
        let now = position(&mut s);
        assert!((now.0 - rest.0).abs() < 0.5 && (now.1 - rest.1).abs() < 0.5, "{what}: the first flick left the content at its end ({rest:?} -> {now:?})");
    }
    if before == Before::Pull {
        // The other axis pulled past its end and let go: it is back before the gesture.
        let at = fingers(&mut s, 1, axis.other(), 150.0, 480, false);
        lift_at(&mut s, &at);
        for _ in 0..(1000 / STEP_MS) {
            s.advance_ms(STEP_MS);
        }
        s.settle();
        assert!(stretch(&mut s, axis.other()).abs() < 1.0, "{what}: the first pull is back ({})", stretch(&mut s, axis.other()));
    }
    let (r, other) = gesture_return(&mut s, &what, gesture, count, axis);
    let peak = spring_peak_ms() + STEP_MS;
    assert!(r.farthest_ms <= peak, "{what}: farthest {} ms after the lift, later than the spring's {peak} ms: the stretch went on building after the fingers lifted ({r:?})", r.farthest_ms);
    if gesture == Gesture::HoldAndLift {
        assert!(r.farthest <= r.at_lift + 0.5, "{what}: let go with no speed, it never goes farther than at the lift ({r:?})");
    }
    assert!(r.stood_ms <= STEP_MS, "{what}: it stood still for {} ms while stretched: the spring moves until it is back ({r:?})", r.stood_ms);
    assert!(r.back_ms.is_some_and(|ms| ms <= BACK_WITHIN_MS), "{what}: back under 1 px within {BACK_WITHIN_MS} ms ({r:?})");
    assert!(other < 0.5, "{what}: the other axis is not stretched ({other})");
    let now = position(&mut s);
    assert!((now.0 - rest.0).abs() < 0.5 && (now.1 - rest.1).abs() < 0.5, "{what}: the content is back where it was at its end ({rest:?} -> {now:?})");
}

fn h01() {
    case(Screen::Xlsx, Gesture::Flick, 1, Axis::Across, false)
}
fn h02() {
    case(Screen::Xlsx, Gesture::Flick, 1, Axis::Down, false)
}
fn h03() {
    case(Screen::Xlsx, Gesture::HoldAndLift, 2, Axis::Across, false)
}
fn h04() {
    case(Screen::Xlsx, Gesture::HoldAndLift, 2, Axis::Down, false)
}
fn h05() {
    case(Screen::Xlsx, Gesture::CaughtAndLifted, 1, Axis::Across, false)
}
fn h06() {
    case(Screen::Xlsx, Gesture::CaughtAndLifted, 1, Axis::Down, false)
}
fn h07() {
    case(Screen::Pptx, Gesture::Flick, 2, Axis::Across, false)
}
fn h08() {
    case(Screen::Pptx, Gesture::Flick, 2, Axis::Down, false)
}
fn h09() {
    case(Screen::Pptx, Gesture::HoldAndLift, 1, Axis::Across, false)
}
fn h10() {
    case(Screen::Pptx, Gesture::HoldAndLift, 1, Axis::Down, false)
}
fn h11() {
    case(Screen::Pptx, Gesture::CaughtAndLifted, 2, Axis::Across, false)
}
fn h12() {
    case(Screen::Pptx, Gesture::CaughtAndLifted, 2, Axis::Down, false)
}
fn h13() {
    case(Screen::Docx, Gesture::Flick, 1, Axis::Across, false)
}
fn h14() {
    case(Screen::Docx, Gesture::Flick, 1, Axis::Down, false)
}
fn h15() {
    case(Screen::Docx, Gesture::HoldAndLift, 2, Axis::Across, false)
}
fn h16() {
    case(Screen::Docx, Gesture::HoldAndLift, 2, Axis::Down, false)
}
fn h17() {
    case(Screen::Docx, Gesture::CaughtAndLifted, 2, Axis::Across, false)
}
fn h18() {
    case(Screen::Docx, Gesture::CaughtAndLifted, 2, Axis::Down, false)
}
fn h19() {
    case(Screen::Xlsx, Gesture::Flick, 2, Axis::Across, true)
}
fn h20() {
    case(Screen::Xlsx, Gesture::Flick, 2, Axis::Down, true)
}
fn h21() {
    case(Screen::Pptx, Gesture::CaughtAndLifted, 1, Axis::Across, true)
}
fn h22() {
    case(Screen::Pptx, Gesture::CaughtAndLifted, 1, Axis::Down, true)
}
fn h23() {
    case(Screen::Docx, Gesture::HoldAndLift, 1, Axis::Across, true)
}
fn h24() {
    case(Screen::Docx, Gesture::HoldAndLift, 1, Axis::Down, true)
}

/// H25..H27: the user's question ("縦と横で違うのですか？"): the same flick with one finger across and down: both at their farthest by the spring's `1 / w`, and back within
/// 160 ms of each other (the two stretches differ only by the band of a width and of a height, a difference of `ln(x1 / x0) / w` in the spring's time: 23 ms for 160 px and
/// 120 px; the user's were 2 s and about 0.5 s).
fn alike(screen: Screen) {
    let mut times = Vec::new();
    for axis in [Axis::Across, Axis::Down] {
        let what = format!("{screen:?} flick {axis:?}");
        let mut s = open(screen, (402.0, 800.0));
        let (r, _) = gesture_return(&mut s, &what, Gesture::Flick, 1, axis);
        times.push((axis, r.farthest_ms, r.back_ms.unwrap_or(WATCH_MS + STEP_MS)));
    }
    let (across, down) = (times[0], times[1]);
    assert!(across.1.abs_diff(down.1) <= 2 * STEP_MS, "{screen:?}: farthest at the same time across and down (ms after the lift): {times:?}");
    assert!(across.2.abs_diff(down.2) <= 160, "{screen:?}: back in the same time across and down (ms after the lift): {times:?}");
}

fn h25() {
    alike(Screen::Xlsx)
}
fn h26() {
    alike(Screen::Pptx)
}
fn h27() {
    alike(Screen::Docx)
}

/// H28 (the edge's other side): at the left end and the top end, a flick away from the end (fingers left, up) scrolls into the sheet and stretches nothing.
fn h28() {
    for axis in [Axis::Across, Axis::Down] {
        let mut s = open(Screen::Xlsx, (402.0, 800.0));
        let rest = position(&mut s);
        fingers(&mut s, 1, axis, -300.0, 96, true);
        let (series, other) = watch(&mut s, axis);
        let most = series.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(most < 0.5 && other < 0.5, "{axis:?}: a flick away from the end stretches nothing ({most}, other {other})");
        let now = position(&mut s);
        let moved = match axis {
            Axis::Across => rest.0 - now.0,
            Axis::Down => rest.1 - now.1,
        };
        assert!(moved > 100.0, "{axis:?}: it scrolled into the sheet ({rest:?} -> {now:?})");
    }
}

/// H29 (empty): a new, empty workbook flicked across springs back as the spring does.
fn h29() {
    case(Screen::EmptyXlsx, Gesture::Flick, 1, Axis::Across, false)
}

/// H30 (the window's size): a tablet's window (1024 × 1366): the flick across springs back as the spring does.
/// H31..H33 (R14, K0287): the gesture before does not change the return: the user's flick across after a flick down, down after across, and across after across, each first
/// flick let to come back.
fn h31() {
    case_after(Screen::Xlsx, Gesture::Flick, 1, Axis::Across, Before::Flick(Axis::Down))
}
fn h32() {
    case_after(Screen::Xlsx, Gesture::Flick, 1, Axis::Down, Before::Flick(Axis::Across))
}
fn h33() {
    case_after(Screen::Xlsx, Gesture::Flick, 1, Axis::Across, Before::Flick(Axis::Across))
}

fn h30() {
    let what = "tablet xlsx flick across";
    let mut s = open(Screen::Xlsx, (1024.0, 1366.0));
    let (r, _) = gesture_return(&mut s, what, Gesture::Flick, 1, Axis::Across);
    let peak = spring_peak_ms() + STEP_MS;
    assert!(r.farthest_ms <= peak && r.stood_ms <= STEP_MS && r.back_ms.is_some_and(|ms| ms <= BACK_WITHIN_MS), "{what}: as the spring does ({r:?})");
}
