// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #291 (2026-12-08): the outline buttons' size follows the Normal font and the sheet's standard row, as Excel's (X18, X19 of `tasks/doc/test-design/issue-291.md`, and the
//! books of other fonts and row heights measured with them: `test/fixtures/office-truth/291-outline-button-size.tsv`).
use ibis_doc_model::ShapeKind;

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::sheet_metrics::outline_button_size;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue291_x18_x19_button_size_follows_the_normal_font_and_the_standard_row_at_every_zoom", by_font_row_and_zoom),
        ("xlsx::issue291_x24_a_new_books_buttons_are_its_fonts", new_book),
    ]
}

const PT: f64 = ibis_doc_model::EMU_PER_POINT as f64;

/// X18, X19 and the rest of the measure: every one of Excel's 186 sizes (9 Normal fonts at 25 to 400 %, and books of rows 9 to 40 pt high), to the pixel, from the fonts of this PC.
fn by_font_row_and_zoom() {
    let Some(truth) = ibis_doc_model::test_fixture::text("fixtures/office-truth/291-outline-button-size.tsv") else { return };
    if !cfg!(windows) {
        return; // The fonts measured (ＭＳ Ｐゴシック, 游ゴシック, メイリオ...) are Windows'.
    }
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.settle();
    let mut wrong = Vec::new();
    let mut n = 0;
    for line in truth.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let (font, size, row, zoom, want): (&str, f64, f64, u16, f32) = (f[0], f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap());
        let rows = s.with(|e, _| crate::row_fit::rows_by_ppem(&e.resources, font));
        let rows = rows.unwrap_or_else(|| panic!("{font} is measured on this PC"));
        let sheet = ibis_doc_model::Sheet {
            zoom: Some(zoom),
            default_row: (row * PT).round() as i64,
            normal_font_rows: ibis_doc_model::Unsaved(Some(((size * 100.0).round() as u32, rows))),
            ..Default::default()
        };
        let got = outline_button_size(&sheet);
        n += 1;
        if got != want {
            wrong.push(format!("{font} {size} pt, rows {row} pt, {zoom} %: {got} (Excel {want})"));
        }
    }
    assert!(n >= 180, "the measure has its lines ({n})");
    assert!(wrong.is_empty(), "X18/X19: {} of {n} differ from Excel's:\n{}", wrong.len(), wrong.join("\n"));
}

/// X24: a book made here has its Normal font's rows (the buttons are measured by the font, not only by the row), and the level buttons drawn are that size, at 100 and 200 %.
fn new_book() {
    if !cfg!(windows) {
        return;
    }
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    s.click_cell("A2");
    s.key("shift-down");
    s.key("shift-down");
    s.menu("xlsx.group");
    for zoom in [1.0f32, 2.0] {
        s.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
        s.key("ctrl-home");
        s.settle();
        let (b, has_rows, drawn) = s.with(|e, _| {
            let sheet = e.slide().shapes.iter().find_map(|sh| match &sh.kind { ShapeKind::Sheet(x) => Some(x.clone()), _ => None }).unwrap();
            let drawn: Vec<f32> = e.sheet_state().unwrap().header_geometry.borrow().outline_buttons.iter().map(|b| b.rect.2).collect();
            (outline_button_size(&sheet), sheet.normal_font_rows.is_some(), drawn)
        });
        let info = s.with(|e, _| e.slide().shapes.iter().find_map(|sh| match &sh.kind { ShapeKind::Sheet(x) => Some(format!("default_row {} zoom {:?} rows {:?}", x.default_row, x.zoom, x.normal_font_rows.0)), _ => None }));
        assert!(has_rows, "X24: the new book's sheet has its Normal font's rows ({info:?})");
        assert!(b > 1.0, "X24: {info:?}");
        assert!(!drawn.is_empty() && drawn.iter().all(|w| *w == b), "X24 {} %: the buttons drawn {drawn:?} are {b} px", zoom * 100.0);
        if zoom == 1.0 {
            // A new book's Normal font is Calibri 11 (Excel's: 19 px at 100 %, its row 20 px).
            assert_eq!(b, 19.0, "X24: 100 %");
        }
    }
}
