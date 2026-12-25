// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #157 (stage 1): fonts that come after the first drawing (the browser version reads the downloaded ones in the background) make the sheet
//! laid out again: what a text measures changed, and the layouts kept and the shaped texts of the sheet are by the fonts' generation.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue157_a_sheet_is_laid_out_again_when_fonts_come_late", laid_out_again),
        ("xlsx::k0426_a_charts_labels_are_measured_once_for_the_fonts_there_are", labels_measured_once),
    ]
}

fn laid_out_again() {
    // The kept layouts are a fixed number (`CACHED_LAYOUTS`) shared by the scenarios of the run: with the cache full from earlier ones a new layout pushes the oldest out and the count stays.
    crate::sheet_view::release_layouts();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();
    let before = crate::sheet_view::layouts_kept();
    assert!(before >= 1, "the sheet was laid out");
    let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Bold.ttf")).expect("a font file");
    assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
    s.update(|_, _, cx| cx.refresh_windows());
    s.settle();
    assert!(crate::sheet_view::layouts_kept() > before, "a layout was made again for the new fonts, beside the old one ({before} -> {})", crate::sheet_view::layouts_kept());
}

/// K0426: the widest of a chart's category labels is measured once, whatever is drawn again, and once more when fonts came.
fn labels_measured_once() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();
    let measured = |s: &mut Scenario| s.with(|e, _| e.resources.label_lists_measured());
    assert_eq!(measured(&mut s), 1, "the layout and the drawing ask for the one chart's labels, measured once");
    s.update(|_, _, cx| cx.refresh_windows());
    s.settle();
    assert_eq!(measured(&mut s), 1, "drawn again, not measured again");
    let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Bold.ttf")).expect("a font file");
    assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
    s.update(|_, _, cx| cx.refresh_windows());
    s.settle();
    assert_eq!(measured(&mut s), 2, "measured with the fonts there are now");
}
