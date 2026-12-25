// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 (tasks/doc/test-design/K0215-segment-row-dropdown-width.md T20, T21, T40): every pane and dialog of the catalog (`panel_catalog`, on the three screens),
//! at its own width and at the narrowest (a dialog 320): every labelled segment row by the row rule, every unlabelled one from the row's left, and in every segment
//! control the highlight moves to an item pressed.
use super::{Scenario, button_probe as buttons};
use crate::shell::scenario::row_probe::{self, RowKind};
use gpui_kit::{px, Bounds, Pixels};
use std::cell::{Cell, RefCell};

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static RULE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static MOTION: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SEEN: RefCell<(usize, usize, usize)> = const { RefCell::new((0, 0, 0)) };
    /// The scenario clock's time (ms) the next `motion` starts from: the clock only goes forward over the run, so a highlight that moved in an earlier
    /// `motion` (its start kept by the control) is never seen as starting again.
    static CLOCK: Cell<u64> = const { Cell::new(0) };
}

/// T40's time (K0291): the highlight's movement goes by the scenario's clock (`clock::Instant`), moved by hand as much as the real time that was slept
/// before, so the frames read are the same ones (at the press, 30 % of the way, after the end) without waiting for them. The clock is the machine's again
/// after `motion`.
struct MotionClock;
impl MotionClock {
    fn on() -> Self {
        ibis_office_base::clock::use_test_clock(true);
        ibis_office_base::clock::advance_test_clock(CLOCK.with(Cell::get));
        MotionClock
    }
    /// `ms` milliseconds pass for the movement (and the app's timers), and what they asked for is run.
    fn pass(&self, s: &mut Scenario, ms: u64) {
        CLOCK.with(|c| c.set(c.get() + ms));
        s.advance_ms(ms);
    }
}
impl Drop for MotionClock {
    fn drop(&mut self) {
        // A second past every movement begun in this `motion`.
        CLOCK.with(|c| c.set(c.get() + 1000));
        ibis_office_base::clock::use_test_clock(false);
    }
}

pub(crate) fn active() -> bool {
    ACTIVE.with(|v| v.get())
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0215_every_labelled_segment_row_wraps_by_the_rule", run)]
}

/// The rows the screen draws now (the probe on for two frames).
fn rows(s: &mut Scenario) -> Vec<row_probe::RowRecord> {
    row_probe::start();
    for _ in 0..2 {
        s.update_without_settle(|_, _, cx| cx.notify());
        s.settle();
    }
    let rows = row_probe::rows();
    row_probe::stop();
    rows.into_iter().filter(|r| r.row.is_some() && r.control.is_some()).collect()
}

fn check(s: &mut Scenario, what: &str) {
    for r in rows(s) {
        if r.kind != RowKind::Segment && r.label.is_empty() {
            continue;
        }
        SEEN.with(|n| {
            let mut n = n.borrow_mut();
            if r.kind == RowKind::Segment {
                if r.label.is_empty() { n.1 += 1 } else { n.0 += 1 }
            }
        });
        for e in row_probe::rule_errors(&r) {
            RULE.with(|v| v.borrow_mut().push(format!("{what}: {e}")));
        }
    }
}

fn near(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    (a.origin.x - b.origin.x).abs() <= px(1.) && (a.origin.y - b.origin.y).abs() <= px(1.) && (a.size.width - b.size.width).abs() <= px(1.)
}

/// T40: in each segment control drawn, press an enabled item that is not the current one: halfway the highlight is between, at the end on the item.
fn motion(s: &mut Scenario, what: &str) {
    let seconds = crate::shell::chrome::motion::SELECTION_SECONDS;
    let highlights: Vec<String> = buttons::all().into_iter().filter(|k| k.starts_with("segment-highlight-")).collect();
    if highlights.is_empty() {
        return;
    }
    let clock = MotionClock::on();
    let wait = |s: &mut Scenario, ms: f32| clock.pass(s, ms as u64);
    for key in highlights {
        let Some(start) = buttons::bounds(&key) else { continue };
        // A pane in view behind a modal dialog (K0247) takes no press: its controls are tried with the pane's own screen.
        if s.with(|e, _| e.dialog_is_modal().then_some(e.dialog.bounds).flatten()).is_some_and(|d| !d.contains(&start.center())) {
            continue;
        }
        // A control under a dialog's footer (the dialog is held to the window's area under the toolbar, and scrolls): its chosen item pressed first brings it into view (the
        // highlight does not move: the item is the chosen one), then everything is read where it is now.
        let chosen = buttons::all().into_iter().filter(|k| !k.starts_with("segment-")).find(|k| buttons::bounds(k).is_some_and(|b| near(b, start)));
        if let Some(chosen) = &chosen
            && s.with(|e, _| e.dialog.bounds).is_some_and(|d| start.origin.y + start.size.height > d.origin.y + d.size.height - s.with(|e, _| e.dialog.footer_height) - px(5.))
        {
            buttons::click(s, chosen);
            wait(s, seconds * 1000. + 30.);
            s.update_without_settle(|_, _, cx| cx.notify());
            s.settle();
        }
        let Some(start) = buttons::bounds(&key) else { continue };
        // The items of this control: the buttons in the control's row of the probe that holds the highlight.
        let control = rows(s).into_iter().filter(|r| r.kind == RowKind::Segment).filter_map(|r| r.control).find(|c| c.contains(&start.center()));
        let Some(control) = control else { continue };
        let item = buttons::all().into_iter().filter(|k| !k.starts_with("segment-")).filter_map(|k| buttons::bounds(&k).map(|b| (k, b))).find(|(_, b)| control.contains(&b.center()) && !near(*b, start) && b.size.width > px(4.) && (b.size.height - start.size.height).abs() <= px(2.) && b.size.width < control.size.width);
        let Some((id, target)) = item else { continue };
        // The item chosen now, pressed again afterwards: the screen is left as it was for the catalog's next screen.
        let original = buttons::all().into_iter().filter(|k| !k.starts_with("segment-")).find(|k| buttons::bounds(k).is_some_and(|b| near(b, start)));
        SEEN.with(|n| n.borrow_mut().2 += 1);
        // A try where neither the frame of the press nor the one 30 % of the time later is on the way says nothing about the movement (when it went by the machine's clock, a busy
        // machine drew the first frame after the press when the movement was over): the control is put back and pressed again, three times at most. A highlight that jumps is at
        // the end in every one of them.
        let mut left = 3;
        loop {
            left -= 1;
            buttons::click(s, &id);
            // The frame drawn by the press, then one about 30 % of the time later: one of them is on the way.
            let shown = buttons::bounds(&key);
            wait(s, seconds * 300.);
            s.update_without_settle(|_, _, cx| cx.notify());
            s.settle();
            let middle = buttons::bounds(&key);
            wait(s, seconds * 1000. + 30.);
            s.update_without_settle(|_, _, cx| cx.notify());
            s.settle();
            let end = buttons::bounds(&key);
            let target = buttons::bounds(&id).unwrap_or(target);
            // The old item where it is now (the press may scroll the pane to the item).
            let start = original.as_deref().and_then(buttons::bounds).unwrap_or(start);
            let between = |m: Pixels, a: Pixels, b: Pixels| m > a.min(b) + px(2.) && m < a.max(b) - px(2.);
            let on_the_way = |m: Bounds<Pixels>| if (start.origin.y - target.origin.y).abs() > px(1.) { between(m.origin.y, start.origin.y, target.origin.y) } else { between(m.origin.x, start.origin.x, target.origin.x) };
            let moved = shown.is_some_and(on_the_way) || middle.is_some_and(on_the_way);
            let arrived = end.is_some_and(|e| near(e, target));
            if moved && arrived {
                break;
            }
            let again = original.as_ref().filter(|o| left > 0 && arrived && buttons::bounds(o).is_some());
            let Some(original) = again else {
                MOTION.with(|v| v.borrow_mut().push(format!("{what} {id}: from {start:?}, at the press {shown:?}, halfway {middle:?}, at the end {end:?}, the item {target:?}")));
                break;
            };
            buttons::click(s, original);
            wait(s, seconds * 1000. + 30.);
            s.settle();
        }
        if let Some(original) = original
            && buttons::bounds(&original).is_some()
        {
            buttons::click(s, &original);
            wait(s, seconds * 1000. + 30.);
            s.settle();
        }
    }
}

/// Called by the catalog for each screen it opens (`panel_catalog::dump_all_right_panels`).
pub(crate) fn audit(s: &mut Scenario, fmt: &str, name: &str) {
    let what = format!("{fmt}::{name}");
    check(s, &what);
    let dialog = s.dialog_width();
    if dialog.is_some() && std::env::var_os("IBIS_K0215_NO_NARROW").is_none() {
        s.set_dialog_width(320.);
        check(s, &format!("{what} at 320"));
        s.update(|e, _, cx| {
            e.dialog.bounds = None;
            cx.notify();
        });
        s.settle();
    }
    if std::env::var_os("IBIS_K0215_NO_MOTION").is_none() {
        motion(s, &what);
    }
}

fn run() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.with(|v| v.set(false));
            crate::shell::chrome::FORCED_SIDEBAR.with(|v| v.set(None));
            row_probe::stop();
        }
    }
    let _reset = Reset;
    let _probe = buttons::Probe::new();
    RULE.with(|v| v.borrow_mut().clear());
    MOTION.with(|v| v.borrow_mut().clear());
    SEEN.with(|n| *n.borrow_mut() = (0, 0, 0));
    CLOCK.with(|c| c.set(0));
    ACTIVE.with(|v| v.set(true));
    super::panel_catalog::dump_all_right_panels();
    let (labelled, unlabelled, moved) = SEEN.with(|n| *n.borrow());
    let rule = RULE.with(|v| v.borrow().clone());
    let motion = MOTION.with(|v| v.borrow().clone());
    println!("K0215: {labelled} labelled segment rows, {unlabelled} unlabelled, {moved} highlights pressed; {} rule errors, {} motion errors", rule.len(), motion.len());
    let dir = crate::shell::scenario::repo_root().join("target/k0215");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rows-everywhere.txt"), format!("T20/T21\n{}\nT40\n{}\n", rule.join("\n"), motion.join("\n"))).unwrap();
    assert!(rule.is_empty() && motion.is_empty(), "T20/T21:\n{}\nT40:\n{}", rule.join("\n"), motion.join("\n"));
}
