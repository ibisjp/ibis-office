// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0325: what lies over a scrollbar (a dialog, a menu) gets the press, not the bar under it. The bar's own side (thumb and track, both axes, a drag that goes on over other things) is tested in the
//! fork (`gpui-base`, `scrollbar.rs`); here are the screens' real bars with the app's real dialog and menu on them.

use gpui_kit::{Bounds, Pixels, point, px};

use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0325_t01_a_dialogs_button_over_a_scrollbar_is_pressed", t01),
        ("shell::k0325_t02_a_menus_line_over_a_scrollbar_is_pressed", t02),
    ]
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];
/// Half the width of a bar (`gpui-base`'s `WIDTH`, 16).
const HALF: f32 = 8.0;

fn workspace(s: &mut Scenario) -> Bounds<Pixels> {
    s.with(|e, _| e.workspace_bounds).expect("the workspace")
}

fn offset(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| (f32::from(e.workspace_scroll.offset().x), f32::from(e.workspace_scroll.offset().y)))
}

/// The dialog's button `Cancel` is moved over the bar, and pressed there.
fn t01() {
    for file in FILES {
        for vertical in [true, false] {
            for finger in [false, true] {
                let what = format!("{file}, vertical {vertical}, finger {finger}");
                let mut s = Scenario::open(file);
                // Much larger than the window: both bars are there.
                s.update(|e, w, cx| e.set_zoom(Some(4.0), w, cx));
                let _probe = button_probe::Probe::new();
                let ws = workspace(&mut s);
                let bar = if vertical {
                    (f32::from(ws.right()) - HALF, f32::from(ws.origin.y) + f32::from(ws.size.height) * 0.6)
                } else {
                    (f32::from(ws.origin.x) + f32::from(ws.size.width) * 0.6, f32::from(ws.bottom()) - HALF)
                };
                // The bar is where it is taken to be: a press on its track scrolls.
                let start = offset(&mut s);
                s.click(bar);
                assert_ne!(offset(&mut s), start, "setup: {what}: the track is at {bar:?}");

                s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
                let button = button_probe::bounds("dialog-cancel").unwrap_or_else(|| panic!("setup: {what}: {:?}", button_probe::all()));
                let by = point(px(bar.0) - button.center().x, px(bar.1) - button.center().y);
                s.update(|e, _, cx| {
                    e.dialog.bounds.as_mut().unwrap().origin += by;
                    e.dialog.user_moved = true;
                    cx.notify();
                });
                let button = button_probe::bounds("dialog-cancel").unwrap();
                assert!(button.contains(&point(px(bar.0), px(bar.1))), "setup: {what}: the button {button:?} is over the bar at {bar:?}");
                let before = offset(&mut s);
                if finger {
                    s.finger_tap(bar);
                } else {
                    s.click(bar);
                }
                assert!(!s.with(|e, _| e.zoom_dialog_open), "{what}: the button closes the dialog");
                assert_eq!(offset(&mut s), before, "{what}: the bar under it is not pressed");

                // With nothing over it the bar works as before.
                // (A finger makes the bars above the workspace higher: its place is asked again.)
                let ws = workspace(&mut s);
                // (Not at the very top of the presentation screen's bar: a press there did not scroll before K0325 either.)
                let down = if file.ends_with(".pptx") { 200.0 } else { 40.0 };
                let other = if vertical { (f32::from(ws.right()) - HALF, f32::from(ws.origin.y) + down) } else { (f32::from(ws.origin.x) + 40.0, f32::from(ws.bottom()) - HALF) };
                s.click(other);
                assert_ne!(offset(&mut s), before, "{what}: the bar itself still works");
            }
        }
    }
}

/// A menu opened beside the vertical bar goes over it; a press where its line lies over the bar is the line's.
fn t02() {
    use crate::shell::chrome::{MenuEntry, MenuItem};
    use std::sync::atomic::{AtomicU32, Ordering};
    static PRESSED: AtomicU32 = AtomicU32::new(0);
    for file in FILES {
        for finger in [false, true] {
            let mut s = Scenario::open(file);
            s.update(|e, w, cx| e.set_zoom(Some(4.0), w, cx));
            // (The bar is at the right of the workspace, and the sidebar beyond it: room for the menu.)
            let ws = workspace(&mut s);
            let at = (f32::from(ws.right()) - 40.0, f32::from(ws.origin.y) + 60.0);
            s.update(|e, w, cx| {
                let line = MenuItem::new("k0325", "A line long enough to go over the bar").on(|_, _, _| {
                    PRESSED.fetch_add(1, Ordering::Relaxed);
                });
                e.open_popup_entries(vec![MenuEntry::Item(line)], point(px(at.0), px(at.1)), w, cx);
            });
            s.settle();
            PRESSED.store(0, Ordering::Relaxed);
            s.screenshot("menu-over-the-bar");
            let before = offset(&mut s);
            // (The menu ends 7 pixels from the window's edge: its line is over the left part of the bar.)
            let over_the_bar = (f32::from(ws.right()) - 13.0, at.1 + 18.0);
            if finger {
                s.finger_tap(over_the_bar);
            } else {
                s.click(over_the_bar);
            }
            assert_eq!(PRESSED.load(Ordering::Relaxed), 1, "{file}, finger {finger}: the line is pressed");
            assert_eq!(offset(&mut s), before, "{file}, finger {finger}: the bar under it is not");
        }
    }
}
