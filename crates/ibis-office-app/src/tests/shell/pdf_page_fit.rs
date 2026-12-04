// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A PDF's "fit the page width" (no zoom) draws the widest page across the workspace, less the pad at each side, and follows the window's width; a number chosen (100%) stays what it is.
//! T1: in 1200 and 390 wide windows the widest page fits the workspace. T2: the zoom follows the window's width when it changes. T3: a number's zoom stays when the width changes.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::pdf_page_fit_t1_fit_puts_the_widest_page_across_the_workspace", t1_fit),
        ("shell::pdf_page_fit_t2_the_fit_follows_the_window_s_width", t2_follows),
        ("shell::pdf_page_fit_t3_a_number_stays_when_the_width_changes", t3_number),
        ("shell::pdf_page_fit_t4_the_zoom_shown_is_the_fit_s", t4_shown_zoom),
    ]
}

const PDF: &str = "test/editing/space-advance-mspmincho-h.pdf";
/// The pad at each side of the pages (`PAGE_PAD_PX` of the viewer).
const PAD: f32 = 32.0;

fn widths(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| ibis_office_pdf::editor::widest_page_and_workspace_px(e)).expect("a PDF window")
}

fn fit(s: &mut Scenario) {
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() <= 1.0, "{what}: {a} against {b}");
}

fn t1_fit() {
    for width in [1200., 390.] {
        let mut s = Scenario::open_sized(PDF, width);
        fit(&mut s);
        let (page, workspace) = widths(&mut s);
        near(page, workspace - 2.0 * PAD, &format!("{width}: the widest page across the workspace"));
    }
}

fn t2_follows() {
    let mut s = Scenario::open_sized(PDF, 1200.);
    fit(&mut s);
    let mut seen = Vec::new();
    for width in [800., 390., 1000.] {
        s.size(width, 780.);
        s.settle();
        let (page, workspace) = widths(&mut s);
        near(page, workspace - 2.0 * PAD, &format!("{width}: it follows"));
        seen.push(page);
    }
    assert!(seen[1] < seen[0] && seen[0] < seen[2], "the page is narrower in a narrower window: {seen:?}");
}

fn t3_number() {
    let mut s = Scenario::open_sized(PDF, 1200.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();
    let (before, _) = widths(&mut s);
    for width in [600., 390., 1400.] {
        s.size(width, 780.);
        s.settle();
        let (page, _) = widths(&mut s);
        near(page, before, &format!("{width}: 100% stays"));
    }
}

/// The zoom the status bar shows follows the fit: with no zoom it is the zoom that fits (`scale_for`), whatever the window's width; a number is that number.
fn shown_zoom(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.current_zoom())
}

fn t4_shown_zoom() {
    let mut s = Scenario::open_sized(PDF, 1200.);
    // The widest page in points: its width in pixels at 100% (96/72 pixels to a point).
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();
    let widest_pt = widths(&mut s).0 * 72.0 / 96.0;
    fit(&mut s);
    let mut seen = Vec::new();
    for width in [1200., 600., 390., 1000.] {
        s.size(width, 780.);
        s.settle();
        let (_, workspace) = widths(&mut s);
        let expected = (workspace - 2.0 * PAD) / (widest_pt * 96.0 / 72.0);
        let shown = shown_zoom(&mut s);
        assert!((shown - expected).abs() < 0.005, "{width}: the status bar's {shown} against the fit's {expected}");
        seen.push(shown);
    }
    assert!(seen[1] < seen[0] && seen[2] < seen[1], "the zoom shown follows the window: {seen:?}");
    s.update(|e, w, cx| e.set_zoom(Some(1.5), w, cx));
    s.settle();
    for width in [1200., 500.] {
        s.size(width, 780.);
        s.settle();
        assert!((shown_zoom(&mut s) - 1.5).abs() < 0.001, "{width}: a number shows as it is");
    }
}
