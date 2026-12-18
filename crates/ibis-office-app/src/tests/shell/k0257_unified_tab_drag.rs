// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0257 scenarios (`tasks/doc/test-design/K0257-unified-tab-drag-and-flare.md`):
//! - T09: Title-bar document tab 1/3 swap threshold, slide animation `generation`, and zero duplicate source-slot drawing.
//! - T10: Vertical horizontal-clamp inside `[strip_top - 0.5*H, strip_bottom + 0.5*H]` (0 px vertical drift).
//! - T11: Detach transition beyond `0.5 * H` margin, new-window detach on drop, and smooth re-entry into horizontal clamp.
//! - T12: 2-window cross-window transfer and Escape cancel compatibility.
//! - T13: Bottom-left & bottom-right inverted concave R (`R = 6 px`) flare pixel verification across
//!        1-tab / 3-tab, light / dark themes, narrow 500 px, touch mode, and in-strip drag.
//! - T15: Boundary cases (1-tab drag, 12-tab scrolled strip, external tab close mid-drag).

use gpui_kit::component::Root;
use gpui_kit::{AnyWindowHandle, Bounds, Entity, EntityId, Pixels, Point, point, px};
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use crate::shell::chrome::{
    TAB_CORNER_RADIUS, TabDragDestination, TabDragFinish, TabDragSnapshot, tab_drag_snapshot,
};
use crate::shell::editor::BaseEditor;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::k0257_t09_file_tab_one_third_slide_and_no_duplicate",
            t09_file_tab_one_third_slide_and_no_duplicate,
        ),
        (
            "shell::k0257_t10_vertical_clamp_zero_y_drift",
            t10_vertical_clamp_zero_y_drift,
        ),
        (
            "shell::k0257_t11_half_height_detach_and_reenter",
            t11_half_height_detach_and_reenter,
        ),
        (
            "shell::k0257_t12_cross_window_transfer_and_escape",
            t12_cross_window_transfer_and_escape,
        ),
        (
            "shell::k0257_t13_bottom_concave_flare_pixels",
            t13_bottom_concave_flare_pixels,
        ),
        (
            "shell::k0257_t15_boundary_single_tab_12_tabs_and_close_mid_drag",
            t15_boundary_single_tab_12_tabs_and_close_mid_drag,
        ),
    ]
}

fn tab_bounds(s: &mut Scenario, index: usize) -> Bounds<Pixels> {
    s.with(|e, _| e.tab_bounds_snapshot()[index])
}

fn tab_center(s: &mut Scenario, index: usize) -> Point<Pixels> {
    let b = tab_bounds(s, index);
    point(
        b.origin.x + px(f32::from(b.size.width) * 0.5),
        b.origin.y + px(f32::from(b.size.height) * 0.5),
    )
}

fn drag_snap(s: &mut Scenario) -> Option<TabDragSnapshot> {
    s.update(|e, w, _| tab_drag_snapshot(e, w))
}

fn refresh_all_windows(s: &mut Scenario) {
    let windows = s.with_app(|cx| cx.windows());
    for w in windows {
        s.update_window(w, |w, _| w.refresh());
    }
    s.settle();
}

fn other_editor_windows(
    s: &mut Scenario,
    exclude_entity: EntityId,
) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
    s.with_app(|cx| {
        let mut out = Vec::new();
        for handle in cx.windows() {
            let Some(root) = handle.downcast::<Root>() else { continue };
            let editor = root
                .update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok())
                .ok()
                .flatten();
            if let Some(editor) = editor
                && editor.entity_id() != exclude_entity
            {
                out.push((handle, editor));
            }
        }
        out
    })
}

/// K0257 T09 (R02, R03, R06):
/// - Moving tab 0 across 0.25 of tab 1's width does NOT swap (`generation == 0`).
/// - Moving across 0.40 of tab 1's width swaps `order` to `[id1, id0, id2]` and bumps `generation >= 1`.
/// - Source slot renders ONLY an empty gap (no duplicate `doc-tab-0` rendered in the strip while dragging).
fn t09_file_tab_one_third_slide_and_no_duplicate() {
    let _probe = buttons::Probe::new();
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    let (id0, id1, id2) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });
    let c0 = tab_center(&mut s, 0);
    let b1 = tab_bounds(&mut s, 1);

    // Move to 0.25 of tab 1 width (<= 1/3): drag is active, but order is unchanged.
    let at_25 = point(b1.origin.x + px(f32::from(b1.size.width) * 0.25), c0.y);
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        e.update_tab_drag_at(at_25, w.bounds().origin + at_25, w, cx);
    });
    s.settle();
    let snap25 = drag_snap(&mut s).expect("T09: drag active at 0.25");
    assert!(snap25.dragging, "T09: dragging active at 0.25");
    assert_eq!(snap25.order, vec![id0, id1, id2], "T09: 0.25 of tab 1 must not swap");
    assert_eq!(snap25.generation, 0, "T09: generation remains 0 before 1/3");
    assert_eq!(snap25.destination, TabDragDestination::SameWindow { target: 0 });

    // Move to 0.40 of tab 1 width (> 1/3): swaps order and fires slide animation generation.
    let at_40 = point(b1.origin.x + px(f32::from(b1.size.width) * 0.40), c0.y);
    s.update(|e, w, cx| {
        e.update_tab_drag_at(at_40, w.bounds().origin + at_40, w, cx);
    });
    s.settle();
    let snap40 = drag_snap(&mut s).expect("T09: drag active at 0.40");
    assert_eq!(snap40.order, vec![id1, id0, id2], "T09: 0.40 of tab 1 swaps order");
    assert!(snap40.generation >= 1, "T09: slide animation generation bumped ({})", snap40.generation);
    assert_eq!(snap40.destination, TabDragDestination::SameWindow { target: 1 });

    // Verify zero duplicate source-slot tab rendering: `doc-tab-0` is omitted (replaced by empty gap)
    // while non-dragged neighbours `doc-tab-1` and `doc-tab-2` are painted.
    assert!(
        buttons::bounds("doc-tab-0").is_none(),
        "T09: dragged source slot doc-tab-0 must be replaced by an empty gap, not duplicated"
    );
    assert!(
        buttons::bounds("doc-tab-1").is_some() && buttons::bounds("doc-tab-2").is_some(),
        "T09: neighbour tabs doc-tab-1 & doc-tab-2 remain rendered"
    );
    s.screenshot("k0257-t09-in-strip-drag");

    // Drop commits the reordered sequence without dirtying documents.
    let fin = s.update(|e, w, cx| e.finish_tab_drag_now(w, cx));
    s.settle();
    assert_eq!(fin, TabDragFinish::Reordered);
    assert_eq!(
        s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()),
        vec![id1, id0, id2],
        "T09: drop commits reordered tab strip"
    );
    assert!(!s.with(|e, _| e.has_any_dirty_tab()), "T09: reordering never dirties documents");
}

/// K0257 T10 (R04):
/// While pointer Y oscillates within `[strip_top - 0.5*H, strip_bottom + 0.5*H]` (H = 36 px -> margin = 18 px),
/// destination stays `SameWindow` and the dragged tab preview Y stays locked to `tab_top` with 0 px drift.
fn t10_vertical_clamp_zero_y_drift() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    let bar = s.with(|e, _| e.tab_bar_bounds_snapshot());
    let strip_top = f32::from(bar.origin.y);
    let title_h = f32::from(bar.size.height);
    let strip_bottom = strip_top + title_h;
    assert!((title_h - 36.0).abs() <= 2.0, "T10: expected ~36 px title bar, got {title_h}");

    let c0 = tab_center(&mut s, 0);
    let b1 = tab_bounds(&mut s, 1);
    s.update(|e, w, _| e.begin_tab_drag_at(0, c0, w));
    let expected_y = drag_snap(&mut s).expect("T10: initial snap").tab_top;

    let ys = [
        strip_top + 10.0,
        strip_bottom,
        strip_bottom + 10.0,
        strip_bottom + 15.0, // <= 0.5 * H (18 px)
        strip_top - 10.0,    // >= -18 px
        strip_bottom + 0.5 * title_h - 0.5,
    ];
    for (step, &y) in ys.iter().enumerate() {
        let pos = point(b1.origin.x + px(f32::from(b1.size.width) * (0.20 + 0.08 * step as f32)), px(y));
        s.update(|e, w, cx| {
            e.update_tab_drag_at(pos, w.bounds().origin + pos, w, cx);
        });
        s.settle();
        let snap = drag_snap(&mut s).expect("T10: active snap");
        assert!(snap.dragging, "T10 step {step}: dragging active");
        assert!(
            matches!(snap.destination, TabDragDestination::SameWindow { .. }),
            "T10 step {step} (y={y}): expected SameWindow inside 0.5*H margin, got {:?}",
            snap.destination
        );
        assert!(snap.in_strip_visual, "T10 step {step}: in-strip visual active");
        assert!(
            (snap.preview_origin.1 - expected_y).abs() < 0.01,
            "T10 step {step} (y={y}): vertical drift detected! preview_y={} vs expected_y={expected_y}",
            snap.preview_origin.1
        );
    }

    s.update(|e, _, cx| {
        e.cancel_tab_drag_now(cx);
    });
}

/// K0257 T11 (R05):
/// - Moving pointer below `strip_bottom + 0.5 * H + 4 px` enters `Detach` (free cursor tracking) and spawns a new window on drop.
/// - Moving outside `0.5 * H` and returning inside (`strip_bottom + 5 px`) before drop reverts to `SameWindow` without opening a new window.
fn t11_half_height_detach_and_reenter() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1000., 720.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
    });
    s.settle();

    let bar = s.with(|e, _| e.tab_bar_bounds_snapshot());
    let title_h = f32::from(bar.size.height);
    let strip_bottom = f32::from(bar.bottom());

    // (c) Re-entry test first (so window stays 1-window 2-tabs for (a)/(b)):
    let c1 = tab_center(&mut s, 1);
    let outside = point(c1.x + px(20.0), px(strip_bottom + 0.5 * title_h + 4.0));
    let back_in = point(c1.x + px(20.0), px(strip_bottom + 5.0));
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(outside, w.bounds().origin + outside, w, cx);
    });
    s.settle();
    let snap_out = drag_snap(&mut s).expect("T11(c): outside snap");
    assert_eq!(snap_out.destination, TabDragDestination::Detach, "T11(c): outside 0.5*H+4 enters Detach");
    assert!(!snap_out.in_strip_visual, "T11(c): detached mode unlocks vertical tracking");
    assert!(
        snap_out.preview_origin.1 > snap_out.tab_top + 10.0,
        "T11(c): detached preview follows cursor vertically (preview_y={} vs tab_top={})",
        snap_out.preview_origin.1,
        snap_out.tab_top
    );

    s.update(|e, w, cx| {
        e.update_tab_drag_at(back_in, w.bounds().origin + back_in, w, cx);
    });
    s.settle();
    let snap_in = drag_snap(&mut s).expect("T11(c): re-entered snap");
    assert!(
        matches!(snap_in.destination, TabDragDestination::SameWindow { .. }),
        "T11(c): returning to strip_bottom+5 restores SameWindow, got {:?}",
        snap_in.destination
    );
    assert!(snap_in.in_strip_visual, "T11(c): re-entry restores horizontal clamp");
    assert!((snap_in.preview_origin.1 - snap_in.tab_top).abs() < 0.01);
    let fin_reenter = s.update(|e, w, cx| e.finish_tab_drag_now(w, cx));
    s.settle();
    assert_ne!(fin_reenter, TabDragFinish::Detached, "T11(c): re-entered drop must not detach");
    assert_eq!(s.window_count(), 1, "T11(c): still 1 window after re-entered drop");

    // (a) & (b): Drag outside `0.5 * H + 4 px` and drop -> spawns new window.
    let c1 = tab_center(&mut s, 1);
    let outside2 = point(c1.x + px(80.0), px(strip_bottom + 0.5 * title_h + 4.0));
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(outside2, w.bounds().origin + outside2, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::Detach));
        e.finish_tab_drag_now(w, cx)
    });
    refresh_all_windows(&mut s);
    assert_eq!(fin, TabDragFinish::Detached, "T11(b): dropping beyond 0.5*H+4 detaches to new window");
    assert_eq!(s.window_count(), 2, "T11(b): 2 windows after detach");
}

/// K0257 T12 (R05, R09):
/// 2-window cross-window transfer via outside margin + Escape cancel compatibility.
fn t12_cross_window_transfer_and_escape() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(900., 680.);
    s.update(|e, w, cx| {
        w.move_to(point(px(20.), px(40.)));
        e.new_tab_of_kind(Kind::Workbook, w, cx);
    });
    s.settle();
    let win_a_entity = s.with(|e, _| e.entity_id);
    let moved_id = s.with(|e, _| e.tab(1).unwrap().document_id);

    s.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| {
            e.new_file(Kind::Presentation, w, cx);
            w.move_to(point(px(960.), px(40.)));
        });
    });
    refresh_all_windows(&mut s);
    let (win_b, editor_b) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("T12: Window B exists");
    let win_b_entity = editor_b.entity_id();

    let target_screen = s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                let b0 = editor_b.read(cx).tab_bounds_snapshot()[0];
                ow.bounds().origin + point(b0.origin.x + px(f32::from(b0.size.width) * 0.8), b0.origin.y + px(12.))
            })
            .unwrap()
    });

    // Escape cancel during cross-window hover leaves both windows untouched.
    let c1 = tab_center(&mut s, 1);
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        let local = target_screen - w.bounds().origin;
        e.update_tab_drag_at(local, target_screen, w, cx);
        assert!(matches!(
            e.tab_drag_destination(),
            Some(TabDragDestination::OtherWindow { target_entity, .. }) if target_entity == win_b_entity
        ));
    });
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_none()), "T12: Escape cancels cross-window drag");
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "T12: Window A retains 2 tabs after Escape");
    assert_eq!(s.with_app(|cx| editor_b.read(cx).tab_count()), 1, "T12: Window B retains 1 tab after Escape");

    // Transfer via outside margin -> Window B tab bar -> drop.
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        let out_mid = point(c1.x, px(120.));
        e.update_tab_drag_at(out_mid, w.bounds().origin + out_mid, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::Detach));
        let local = target_screen - w.bounds().origin;
        e.update_tab_drag_at(local, target_screen, w, cx);
        e.finish_tab_drag_now(w, cx)
    });
    refresh_all_windows(&mut s);
    assert_eq!(fin, TabDragFinish::Transferred, "T12: tab transferred to Window B");
    assert_eq!(s.with(|e, _| e.tab_count()), 1);
    assert_eq!(s.with_app(|cx| editor_b.read(cx).tab_count()), 2);
    assert!(s.with_app(|cx| editor_b.read(cx).tab_index_by_document_id(moved_id).is_some()));
}

fn color_dist(a: [u8; 4], b: [u8; 4]) -> u32 {
    a[0].abs_diff(b[0]) as u32 + a[1].abs_diff(b[1]) as u32 + a[2].abs_diff(b[2]) as u32
}

fn sample_pixel(img: &image::RgbaImage, sx: f32, sy: f32, x: f32, y: f32) -> [u8; 4] {
    let px_i = (x * sx).round().clamp(0.0, (img.width() - 1) as f32) as u32;
    let py_i = (y * sy).round().clamp(0.0, (img.height() - 1) as f32) as u32;
    img.get_pixel(px_i, py_i).0
}

/// Verify bottom-left and bottom-right inverted concave R (`R = TAB_CORNER_RADIUS`) flares in a rendered screenshot.
/// `outer_tab` is the tab's outer border box (`[outer_x0 .. outer_x1] x [outer_y0 .. outer_y1]`).
fn assert_concave_flares(
    label: &str,
    img: &image::RgbaImage,
    vp_w: f32,
    vp_h: f32,
    outer_tab: Bounds<Pixels>,
) {
    let sx = img.width() as f32 / vp_w;
    let sy = img.height() as f32 / vp_h;
    let x0 = f32::from(outer_tab.origin.x);
    let x1 = f32::from(outer_tab.right());
    let y0 = f32::from(outer_tab.origin.y);
    let y1 = f32::from(outer_tab.bottom());
    let r = TAB_CORNER_RADIUS;

    // Sample active_bg inside the lower-middle of the active tab (below icon/text baseline).
    let active_bg = sample_pixel(img, sx, sy, x0 + (x1 - x0) * 0.5, y1 - 2.0);
    // Sample title-bar background (APP_BG) safely above the top-left rounded corner of the tab.
    let app_bg = sample_pixel(img, sx, sy, (x0 - 2.0).max(1.0), (y0 - 2.0).max(1.0));
    assert!(
        color_dist(active_bg, app_bg) >= 8,
        "T13 [{label}]: active_bg {active_bg:?} and app_bg {app_bg:?} must be distinguishable"
    );

    // Left concave flare box [x0 - r .. x0] x [y1 - r .. y1]:
    // - Outer top-left corner (x0 - r + 1.0, y1 - r + 1.0) lies outside the concave curve -> app_bg.
    // - Inner bottom wedge (x0 - 1.0, y1 - 0.5) lies strictly inside the outward flare -> active_bg.
    // - Inner tab pixel (x0 + 1.5, y1 - r) has zero double-border jog -> active_bg.
    let left_outer = sample_pixel(img, sx, sy, x0 - r + 1.0, y1 - r + 1.0);
    let left_inner = sample_pixel(img, sx, sy, x0 - 1.0, y1 - 0.5);
    let left_no_jog = sample_pixel(img, sx, sy, x0 + 1.5, y1 - r);
    assert!(
        color_dist(left_outer, app_bg) < color_dist(left_outer, active_bg),
        "T13 [{label}]: left flare outer corner {left_outer:?} must remain app_bg {app_bg:?}, not active_bg {active_bg:?}"
    );
    assert!(
        color_dist(left_inner, active_bg) < color_dist(left_inner, app_bg),
        "T13 [{label}]: left flare bottom-inner pixel {left_inner:?} must be filled with active_bg {active_bg:?} (not right-angle app_bg {app_bg:?})"
    );
    assert!(
        color_dist(left_no_jog, active_bg) <= 6,
        "T13 [{label}]: left flare top junction must have zero border jog ({left_no_jog:?} vs {active_bg:?})"
    );

    // Right concave flare box [x1 .. x1 + r] x [y1 - r .. y1]:
    let right_outer = sample_pixel(img, sx, sy, x1 + r - 1.0, y1 - r + 1.0);
    let right_inner = sample_pixel(img, sx, sy, x1 + 1.0, y1 - 0.5);
    let right_no_jog = sample_pixel(img, sx, sy, x1 - 1.5, y1 - r);
    assert!(
        color_dist(right_outer, app_bg) < color_dist(right_outer, active_bg),
        "T13 [{label}]: right flare outer corner {right_outer:?} must remain app_bg {app_bg:?}, not active_bg {active_bg:?}"
    );
    assert!(
        color_dist(right_inner, active_bg) < color_dist(right_inner, app_bg),
        "T13 [{label}]: right flare bottom-inner pixel {right_inner:?} must be filled with active_bg {active_bg:?} (not right-angle app_bg {app_bg:?})"
    );
    assert!(
        color_dist(right_no_jog, active_bg) <= 6,
        "T13 [{label}]: right flare top junction must have zero border jog ({right_no_jog:?} vs {active_bg:?})"
    );
}

fn outer_active_bounds(inner: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(inner.origin.x - px(1.0), inner.origin.y - px(1.0)),
        gpui_kit::size(inner.size.width + px(2.0), inner.size.height + px(1.0)),
    )
}

/// K0257 T13 (R07):
/// Pixel-level verification of bottom-left and bottom-right concave R flares across:
/// 1-tab light, 3-tab light (first/middle/last active), 3-tab dark, 720 px (the narrowest window with the tab bar), touch mode,
/// and in-strip dragged active tab.
fn t13_bottom_concave_flare_pixels() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1100., 700.);
    s.settle();

    // 1. 1-tab light theme.
    let img_1 = image::open(s.screenshot("k0257-t13-1tab-light")).expect("shot").to_rgba8();
    let b0 = outer_active_bounds(tab_bounds(&mut s, 0));
    assert_concave_flares("1tab-light", &img_1, 1100., 700., b0);

    // 2. 3-tab light theme (active tab 0, 1, 2).
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    for active in [0usize, 1, 2] {
        s.update(|e, w, cx| e.select_tab(active, w, cx));
        s.settle();
        let img = image::open(s.screenshot(&format!("k0257-t13-3tab-light-active{active}")))
            .expect("shot")
            .to_rgba8();
        let b = outer_active_bounds(tab_bounds(&mut s, active));
        assert_concave_flares(&format!("3tab-light-active{active}"), &img, 1100., 700., b);
    }

    // 3. In-strip dragged active tab (tab 1 dragged horizontally).
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    let c1 = tab_center(&mut s, 1);
    let dragged_pos = point(c1.x + px(18.0), c1.y + px(8.0));
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(dragged_pos, w.bounds().origin + dragged_pos, w, cx);
    });
    s.settle();
    let snap = drag_snap(&mut s).expect("T13: in-strip drag snap");
    let b1_orig = outer_active_bounds(tab_bounds(&mut s, 1));
    let drag_card_bounds = Bounds::new(
        point(px(snap.dragged_left), px(snap.tab_top)),
        gpui_kit::size(b1_orig.size.width, gpui_kit::px(30.0)),
    );
    let img_drag = image::open(s.screenshot("k0257-t13-in-strip-drag-light")).expect("shot").to_rgba8();
    assert_concave_flares("in-strip-drag-light", &img_drag, 1100., 700., drag_card_bounds);
    s.update(|e, _, cx| {
        e.cancel_tab_drag_now(cx);
    });
    s.settle();

    // 4. 3-tab dark theme.
    s.with_app(|cx| crate::shell::palette::force(true, cx));
    s.settle();
    let img_dark = image::open(s.screenshot("k0257-t13-3tab-dark")).expect("shot").to_rgba8();
    let b_dark = outer_active_bounds(tab_bounds(&mut s, 1));
    assert_concave_flares("3tab-dark", &img_dark, 1100., 700., b_dark);
    s.with_app(|cx| crate::shell::palette::release(cx));
    s.settle();

    // 5. The narrowest viewport that has the tab bar, 720 px: below it the file name with its menu stands in its place (K0269 R01; 500 px before that). Tab 0 is selected so both edges lie inside the
    // narrowed scroll viewport.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.size(720., 700.);
    s.settle();
    let img_narrow = image::open(s.screenshot("k0257-t13-narrow-720")).expect("shot").to_rgba8();
    let b_narrow = outer_active_bounds(tab_bounds(&mut s, 0));
    assert_concave_flares("narrow-720", &img_narrow, 720., 700., b_narrow);

    // 6. Touch mode (taller title bar H = 44 px).
    struct TouchReset;
    impl Drop for TouchReset {
        fn drop(&mut self) {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        }
    }
    let _reset_touch = TouchReset;
    s.size(1100., 700.);
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    s.settle();
    let img_touch = image::open(s.screenshot("k0257-t13-touch")).expect("shot").to_rgba8();
    let b_touch = outer_active_bounds(tab_bounds(&mut s, 1));
    // In touch mode tab_h = 44 == title_h = 44, so sample app_bg to the left/right outside the tab box.
    let sx = img_touch.width() as f32 / 1100.0;
    let sy = img_touch.height() as f32 / 700.0;
    let x0 = f32::from(b_touch.origin.x);
    let x1 = f32::from(b_touch.right());
    let y1 = f32::from(b_touch.bottom());
    let active_bg = sample_pixel(&img_touch, sx, sy, x0 + (x1 - x0) * 0.5, y1 - 2.0);
    let app_bg = sample_pixel(&img_touch, sx, sy, x0 - TAB_CORNER_RADIUS + 1.0, y1 - TAB_CORNER_RADIUS + 1.0);
    let left_inner = sample_pixel(&img_touch, sx, sy, x0 - 1.0, y1 - 0.5);
    let right_inner = sample_pixel(&img_touch, sx, sy, x1 + 1.0, y1 - 0.5);
    assert!(
        color_dist(active_bg, app_bg) >= 8,
        "T13 [touch]: distinct active_bg {active_bg:?} vs app_bg {app_bg:?}"
    );
    assert!(
        color_dist(left_inner, active_bg) < color_dist(left_inner, app_bg),
        "T13 [touch]: left concave flare filled ({left_inner:?} vs {active_bg:?})"
    );
    assert!(
        color_dist(right_inner, active_bg) < color_dist(right_inner, app_bg),
        "T13 [touch]: right concave flare filled ({right_inner:?} vs {active_bg:?})"
    );
    drop(_reset_touch);
}

/// K0257 T15 (R10):
/// Boundary cases:
/// (a) 1-tab drag inside strip (no-op revert) & outside strip (D44 window move, no new window),
/// (b) 12-tab horizontally scrolling strip drag across overflowed tabs,
/// (c) closing the dragged tab externally mid-drag cancels cleanly without panic.
fn t15_boundary_single_tab_12_tabs_and_close_mid_drag() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(960., 700.);
    s.settle();

    // (a) 1-tab inside strip -> SameWindow { target: 0 } -> Reverted; outside -> Detach -> MovedWindow.
    let c0 = tab_center(&mut s, 0);
    let fin_in = s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        let p = point(c0.x + px(40.0), c0.y);
        e.update_tab_drag_at(p, w.bounds().origin + p, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::SameWindow { target: 0 }));
        e.finish_tab_drag_now(w, cx)
    });
    assert_eq!(fin_in, TabDragFinish::Reverted, "T15(a): 1-tab in-strip drag reverts safely");
    assert_eq!(s.window_count(), 1);

    let fin_out = s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        let p = point(c0.x + px(40.0), px(220.0));
        e.update_tab_drag_at(p, w.bounds().origin + p, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::Detach));
        e.finish_tab_drag_now(w, cx)
    });
    s.settle();
    assert_eq!(fin_out, TabDragFinish::MovedWindow, "T15(a): 1-tab outside drop keeps D44 window move");
    assert_eq!(s.window_count(), 1);

    // (b) 12-tab horizontally scrolling strip: edge-scrolls and reorders cleanly without panic.
    let kinds = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram];
    s.update(|e, w, cx| {
        for i in 0..11 {
            e.new_tab_of_kind(kinds[i % 4], w, cx);
        }
        e.select_tab(0, w, cx);
    });
    let _probe = buttons::Probe::new();
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 12);
    let id0 = s.with(|e, _| e.tab(0).unwrap().document_id);
    let c0 = tab_center(&mut s, 0);
    let scroll_right = buttons::bounds("doc-tab-new")
        .map(|b| f32::from(b.origin.x) - 8.0)
        .unwrap_or_else(|| f32::from(s.with(|e, _| e.tab_bar_bounds_snapshot()).right()) - 60.0);
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        let near_right = point(px(scroll_right - 10.0), c0.y);
        for _ in 0..25 {
            e.update_tab_drag_at(near_right, w.bounds().origin + near_right, w, cx);
        }
    });
    s.settle();
    let snap12 = drag_snap(&mut s).expect("T15(b): 12-tab drag active");
    let pos0 = snap12.order.iter().position(|&id| id == id0).unwrap();
    assert!(pos0 >= 2, "T15(b): tab 0 moved across multiple tabs in 12-tab strip (pos={pos0})");
    let fin12 = s.update(|e, w, cx| e.finish_tab_drag_now(w, cx));
    s.settle();
    assert_eq!(fin12, TabDragFinish::Reordered, "T15(b): 12-tab drop reordered cleanly");

    // (c) External close of the dragged tab mid-drag cancels cleanly without panic.
    let active_idx = s.with(|e, _| e.active_tab_index());
    let c_active = tab_center(&mut s, active_idx);
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(active_idx, c_active, w);
        let p = point(c_active.x + px(30.0), c_active.y);
        e.update_tab_drag_at(p, w.bounds().origin + p, w, cx);
        assert!(e.tab_drag_destination().is_some());
        e.close_tab(active_idx, w, cx);
    });
    s.settle();
    assert!(drag_snap(&mut s).is_none(), "T15(c): external close mid-drag cancels drag cleanly");
    assert_eq!(s.with(|e, _| e.tab_count()), 11, "T15(c): remaining 11 tabs intact");
}
