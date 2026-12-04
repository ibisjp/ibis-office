// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A file with pages (a document, a PDF) opens in a narrow window (a phone) with the page fitted to the window's width, as Word's and Acrobat's mobile apps do: opened at 141% (a document) or
//! at the file's own zoom, only the left margin of a 595-point page is in a 390-point window and a vertical document's text, which starts at the right edge, is out of sight.
//! T1: vertical documents and PDFs in 390 × 780 show the whole page width, with ink on the screen. T2: horizontal ones fit too. T3: a desktop's width keeps the zoom it had.
//! T4: zooming and scrolling work after the opening.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::narrow_page_fit_t1_vertical_files_show_the_whole_page_width_in_a_phone_window", t1_vertical),
        ("shell::narrow_page_fit_t2_horizontal_files_fit_too", t2_horizontal),
        ("shell::narrow_page_fit_t3_a_desktop_width_keeps_its_zoom", t3_desktop),
        ("shell::narrow_page_fit_t4_zoom_and_scroll_work_after_opening", t4_zoom_works),
    ]
}

const VERTICAL_DOCX: &[&str] = &[
    "test/editing/docgrid-v-10x10.docx",
    "test/editing/drawing-grid-vertical.docx",
    "test/editing/drawing-grid-vertical-origin.docx",
    "test/editing/mirror-vertical-foot-0-center.docx",
    "test/editing/mirror-vertical-foot-720-left.docx",
    "test/editing/ms-p-vertical-advance.docx",
    "test/editing/vertical-quotes-hiragino.docx",
    "test/editing/vertical-underline.docx",
    "test/editing/vertical-footnote-mixed-size.docx",
];
const VERTICAL_PDF: &[&str] = &["test/editing/space-advance-mspmincho-v.pdf", "test/editing/space-advance-yumincho-v.pdf"];

/// The page's width on the screen, in pixels, and the window's.
fn page_width_and_window(s: &mut Scenario, window: f32) -> (f32, f32) {
    let page = s.with(|e, _| {
        let size = e.presentation().slide_size;
        size.width as f32 / ibis_doc_model::EMU_PER_INCH as f32 * e.px_per_inch_at_100() * e.current_zoom()
    });
    (page, window)
}

/// Dark pixels of the page's area in the right half of the window (a vertical text starts there; some of the files have one letter only).
fn ink_right_half(s: &mut Scenario) -> usize {
    let (w, rgba) = s.picture();
    let h = rgba.len() / 4 / w as usize;
    let mut n = 0;
    for y in (h / 8)..(h * 7 / 8) {
        for x in (w as usize / 2)..w as usize {
            let p = &rgba[(y * w as usize + x) * 4..][..3];
            if (p[0] as u32 + p[1] as u32 + p[2] as u32) < 450 {
                n += 1;
            }
        }
    }
    n
}

fn open_narrow(path: &str) -> Scenario {
    let mut s = Scenario::open_sized(path, 390.);
    s.size(390., 780.);
    s.settle();
    s
}

fn check_fits(path: &str, ink: bool) {
    let mut s = open_narrow(path);
    let (page, window) = if path.ends_with(".pdf") {
        s.with(|e, _| ibis_office_pdf::editor::widest_page_and_workspace_px(e)).expect("a PDF")
    } else {
        page_width_and_window(&mut s, 390.)
    };
    assert!(page <= window + 0.5, "{path}: the page is {page:.0} px wide in a window of {window}: the right of it is out of sight");
    if ink {
        let n = ink_right_half(&mut s);
        assert!(n >= 3, "{path}: there is no ink in the right half of the window ({n} dark pixels)");
    }
}

fn t1_vertical() {
    assert!(VERTICAL_DOCX.len() + VERTICAL_PDF.len() >= 5);
    for path in VERTICAL_DOCX.iter().chain(VERTICAL_PDF) {
        check_fits(path, true);
    }
}

fn t2_horizontal() {
    for path in ["test/editing/docx-report.docx", "test/editing/space-advance-mspmincho-h.pdf"] {
        check_fits(path, false);
    }
}

fn t3_desktop() {
    for width in [1200., 1600.] {
        let mut s = Scenario::open_sized("test/editing/docx-report.docx", width);
        let zoom = s.with(|e, _| e.zoom);
        assert_eq!(zoom, Some(1.41), "a document opens at 141% in {width}");
        drop(s);
        let mut s = Scenario::open_sized("test/editing/space-advance-mspmincho-v.pdf", width);
        let zoom = s.with(|e, _| e.zoom);
        assert_eq!(zoom, Some(1.0), "a PDF opens at 100% in {width}");
        drop(s);
    }
}

fn t4_zoom_works() {
    for path in ["test/editing/vertical-underline.docx", "test/editing/space-advance-mspmincho-v.pdf"] {
        let mut s = open_narrow(path);
        s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
        s.settle();
        assert!((s.with(|e, _| e.current_zoom()) - 2.0).abs() < 0.01, "{path}: zoom in");
        s.update(|e, w, cx| e.set_zoom(Some(0.5), w, cx));
        s.settle();
        assert!((s.with(|e, _| e.current_zoom()) - 0.5).abs() < 0.01, "{path}: zoom out");
        s.wheel((195., 400.), -300.);
        s.settle();
        s.update(|e, w, cx| e.set_zoom(None, w, cx));
        s.settle();
        if path.ends_with(".docx") {
            let (page, window) = page_width_and_window(&mut s, 390.);
            assert!(page <= window + 0.5, "{path}: fitting again fits");
        } else {
            let (page, workspace) = s.with(|e, _| ibis_office_pdf::editor::widest_page_and_workspace_px(e)).expect("a PDF");
            assert!(page <= workspace + 0.5, "{path}: fitting again fits ({page} in {workspace})");
        }
    }
}
