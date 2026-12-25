// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #490 (`tasks/doc/test-design/issue-490.md`):
//! On macOS fullscreen, once the traffic light buttons are hidden, the title row's left inset
//! must collapse so the leftmost icons shift left; leaving fullscreen (or revealing the traffic
//! lights at the top edge) restores the traffic-light inset.

use crate::shell::scenario::{Scenario, button_probe};
use gpui_kit::component::theme::{Theme, ThemeMode};
use ibis_formats::Kind;

const THREE_SCREENS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];
/// What the title row has left of `undo`, after its inset: `start_window_button` (32 px) and the row's gap (8 px), and on Windows the icon of the system menu (28 px) and a gap before them.
const BEFORE_UNDO_PX: f32 = if cfg!(target_os = "windows") { 40.0 + 36.0 } else { 40.0 };

fn undo_left(label: &str) -> f32 {
    let b = button_probe::bounds("undo").unwrap_or_else(|| panic!("{label}: undo button bounds not recorded"));
    f32::from(b.origin.x)
}

fn toggle_fullscreen(s: &mut Scenario) {
    button_probe::clear();
    s.update(|_, window, cx| {
        window.toggle_fullscreen();
        cx.notify();
    });
    s.settle();
}

fn settle_probed(s: &mut Scenario) {
    button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// T01 (R1): On macOS, entering fullscreen (with traffic lights hidden) must shift the title row's
/// leftmost icons left on Document, Workbook, and Presentation screens.
fn t01_fullscreen_title_row_shifts_left_on_three_screens() {
    let _probe = button_probe::Probe::new();
    for kind in THREE_SCREENS {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        settle_probed(&mut s);
        let windowed_undo_x = undo_left(&format!("T01 windowed {kind:?}"));
        let windowed_inset = windowed_undo_x - BEFORE_UNDO_PX;

        toggle_fullscreen(&mut s);
        assert!(s.update(|_, w, _| w.is_fullscreen()), "T01 {kind:?}: window must be fullscreen");
        let fs_undo_x = undo_left(&format!("T01 fullscreen {kind:?}"));
        let fs_inset = fs_undo_x - BEFORE_UNDO_PX;

        if cfg!(target_os = "macos") {
            assert!(
                windowed_inset >= 70.0,
                "T01 {kind:?}: windowed macOS title-row left inset must clear traffic lights (>= 70px), got {windowed_inset:.1}px"
            );
            assert!(
                fs_inset <= 24.0,
                "T01 {kind:?}: fullscreen macOS title-row left inset with hidden traffic lights must collapse (<= 24px), got {fs_inset:.1}px"
            );
            assert!(
                windowed_undo_x - fs_undo_x >= 50.0,
                "T01 {kind:?}: fullscreen undo button must shift left by >= 50px (windowed={windowed_undo_x:.1}px, fs={fs_undo_x:.1}px)"
            );
        } else {
            assert!(
                (windowed_undo_x - fs_undo_x).abs() <= 1.0,
                "T01 {kind:?}: non-macOS title-row inset must stay unchanged across fullscreen"
            );
        }
    }
}

/// T02 (R1, R3): Entering fullscreen and then exiting fullscreen must shift left and then restore
/// the exact original windowed traffic-light inset on all three screens.
fn t02_exit_fullscreen_restores_traffic_light_inset() {
    let _probe = button_probe::Probe::new();
    for kind in THREE_SCREENS {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        settle_probed(&mut s);
        let before = undo_left(&format!("T02 before {kind:?}"));

        toggle_fullscreen(&mut s);
        let during = undo_left(&format!("T02 during {kind:?}"));

        toggle_fullscreen(&mut s);
        assert!(!s.update(|_, w, _| w.is_fullscreen()), "T02 {kind:?}: window must exit fullscreen");
        let after = undo_left(&format!("T02 after {kind:?}"));

        if cfg!(target_os = "macos") {
            assert!(
                before - during >= 50.0,
                "T02 {kind:?}: fullscreen must shift left before restore (before={before:.1}, during={during:.1})"
            );
        }
        assert!(
            (after - before).abs() <= 0.5,
            "T02 {kind:?}: exiting fullscreen must restore original x (before={before:.1}, after={after:.1})"
        );
    }
}

/// T03 (R1, R4): Fullscreen left shift works across narrow (640px) and wide (1200px) widths and
/// Light/Dark themes without overlapping `undo`/`redo`/`sidebar` or overflowing the viewport.
fn t03_fullscreen_left_shift_narrow_and_themes_no_overlap() {
    let _probe = button_probe::Probe::new();
    for (width, mode) in [(640.0f32, ThemeMode::Light), (1200.0, ThemeMode::Dark)] {
        let mut s = Scenario::new_document(Kind::Workbook);
        s.size(width, 800.);
        button_probe::clear();
        s.update(move |_, window, cx| {
            Theme::change(mode, Some(window), cx);
            cx.notify();
        });
        s.settle();
        let before = undo_left("T03 before");

        toggle_fullscreen(&mut s);
        let undo = button_probe::bounds("undo").expect("T03 undo bounds");
        let redo = button_probe::bounds("redo").expect("T03 redo bounds");
        let sidebar = button_probe::bounds("sidebar").expect("T03 sidebar bounds");

        if cfg!(target_os = "macos") {
            assert!(
                before - f32::from(undo.origin.x) >= 50.0,
                "T03 w={width} {mode:?}: fullscreen must shift left (before={before:.1}, after={:.1})",
                f32::from(undo.origin.x)
            );
        }
        assert!(
            f32::from(undo.right()) <= f32::from(redo.origin.x) + 0.5,
            "T03 w={width} {mode:?}: undo and redo must not overlap"
        );
        assert!(
            f32::from(sidebar.right()) <= width + 0.5,
            "T03 w={width} {mode:?}: sidebar button must stay inside viewport ({:.1} <= {width})",
            f32::from(sidebar.right())
        );
    }
}

/// T04 (R4 guard): In compact mode (title row hidden, toolbar at top), toolbar left inset clears
/// traffic lights in windowed mode on macOS and shifts left in fullscreen.
fn t04_compact_toolbar_inset_follows_fullscreen() {
    let _probe = button_probe::Probe::new();
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 800.);
    button_probe::clear();
    s.update(|e, _, cx| {
        e.chrome_compact = true;
        cx.notify();
    });
    s.settle();
    let windowed_tb = button_probe::bounds("toolbar").expect("T04 windowed toolbar bounds");

    toggle_fullscreen(&mut s);
    let fs_tb = button_probe::bounds("toolbar").expect("T04 fullscreen toolbar bounds");

    toggle_fullscreen(&mut s);
    let restored_tb = button_probe::bounds("toolbar").expect("T04 restored toolbar bounds");

    if cfg!(target_os = "macos") {
        assert!(
            f32::from(windowed_tb.origin.x) >= 70.0,
            "T04: compact windowed toolbar must clear traffic lights, got {:.1}",
            f32::from(windowed_tb.origin.x)
        );
        assert!(
            f32::from(fs_tb.origin.x) <= 16.0,
            "T04: compact fullscreen toolbar must shift left, got {:.1}",
            f32::from(fs_tb.origin.x)
        );
    }
    assert!(
        (f32::from(restored_tb.origin.x) - f32::from(windowed_tb.origin.x)).abs() <= 0.5,
        "T04: exiting fullscreen must restore compact toolbar inset"
    );
}

/// T05 (R3 guard): Windowed mode on all three screens keeps traffic-light clearance on macOS and
/// standard 14px padding on non-macOS.
fn t05_windowed_traffic_light_inset_guard() {
    let _probe = button_probe::Probe::new();
    for kind in THREE_SCREENS {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        settle_probed(&mut s);
        let inset = undo_left(&format!("T05 {kind:?}")) - BEFORE_UNDO_PX;
        if cfg!(target_os = "macos") {
            assert!(inset >= 70.0, "T05 {kind:?}: macOS windowed inset must clear traffic lights, got {inset:.1}");
        } else {
            assert!((inset - 14.0).abs() <= 4.0, "T05 {kind:?}: non-macOS windowed inset must stay ~14px, got {inset:.1}");
        }
    }
}

/// T06 (R3 guard): Start window (no document) stays intact across fullscreen enter/exit.
fn t06_start_window_fullscreen_roundtrip_guard() {
    let _probe = button_probe::Probe::new();
    let mut s = Scenario::start_view();
    s.size(1100., 800.);
    settle_probed(&mut s);
    let before = button_probe::bounds("start-app-logo").expect("T06 logo before");
    toggle_fullscreen(&mut s);
    let during = button_probe::bounds("start-app-logo").expect("T06 logo during");
    assert!(f32::from(during.right()) <= 1100.5, "T06: the logo stays within viewport in fullscreen");
    toggle_fullscreen(&mut s);
    let after = button_probe::bounds("start-app-logo").expect("T06 logo after");
    assert!(
        (f32::from(after.origin.x) - f32::from(before.origin.x)).abs() <= 0.5,
        "T06: the start window's logo is where it was after exiting fullscreen"
    );
}

/// T07 (R3 guard): Toggling fullscreen does not alter document content or undo stack.
fn t07_fullscreen_toggle_preserves_document_and_undo() {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 800.);
    s.settle();
    let undo_before = s.with(|e, _| e.document.undo_len());
    let dirty_before = s.with(|e, _| e.is_dirty());
    toggle_fullscreen(&mut s);
    toggle_fullscreen(&mut s);
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "T07: undo stack must not change");
    assert_eq!(s.with(|e, _| e.is_dirty()), dirty_before, "T07: dirty flag must not change");
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue490_t01_fullscreen_title_row_shifts_left_on_three_screens", t01_fullscreen_title_row_shifts_left_on_three_screens),
        ("shell::issue490_t02_exit_fullscreen_restores_traffic_light_inset", t02_exit_fullscreen_restores_traffic_light_inset),
        ("shell::issue490_t03_fullscreen_left_shift_narrow_and_themes_no_overlap", t03_fullscreen_left_shift_narrow_and_themes_no_overlap),
        ("shell::issue490_t04_compact_toolbar_inset_follows_fullscreen", t04_compact_toolbar_inset_follows_fullscreen),
        ("shell::issue490_t05_windowed_traffic_light_inset_guard", t05_windowed_traffic_light_inset_guard),
        ("shell::issue490_t06_start_window_fullscreen_roundtrip_guard", t06_start_window_fullscreen_roundtrip_guard),
        ("shell::issue490_t07_fullscreen_toggle_preserves_document_and_undo", t07_fullscreen_toggle_preserves_document_and_undo),
    ]
}
