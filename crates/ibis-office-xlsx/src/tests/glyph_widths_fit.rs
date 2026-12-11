// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A column fitted to its text (`fit_columns`, `GlyphWidths`) measures a glyph of a fixed-pitch Japanese typeface (ＭＳ ゴシック's, a Calibri cell's kana drawn in it) as one or two of
//! the typeface's half-width cells on the screen, as the cell is drawn (GitHub issue #407 T14). Against Excel 365's AutoFit of the same cells
//! (`test/fixtures/office-truth/2026-12-09-k0177/glyph-widths-autofit.tsv`): each column within a character's step (7 pixels of Calibri 11, 5.25 pt) of Excel's.
use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root};

/// Not yet met (`ignored`): Excel's column grows more than a character's step per full-width character past 3 of them (ＭＳ ゴシック 11: 16 pixels a character for 1 to 3,
/// 17.5 to 18 for 5 to 12; this program 16 for all), and its padding is 3 to 5 pixels wider for one character. 13 of 36 columns are past 5.25 pt (ＭＳ ゴシック 11, Calibri 14).
pub(super) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("xlsx::glyph_widths_fit_kana_columns", fit)]
}

fn fit() {
    let truth = std::fs::read_to_string(repo_root().join("test/fixtures/office-truth/2026-12-09-k0177/glyph-widths-autofit.tsv")).unwrap();
    let rows: Vec<Vec<String>> = truth.lines().filter(|l| !l.starts_with('#') && !l.starts_with("sheet")).map(|l| l.split('\t').map(str::to_string).collect()).collect();
    let mut s = Scenario::open("test/fixtures/office-truth/k0177/glyph-widths.xlsx");
    s.size(1600., 1000.);
    s.settle();
    let mut off = Vec::new();
    let mut sheet = String::new();
    for r in &rows {
        if r[0] != sheet {
            sheet = r[0].clone();
            let at = format!("'{sheet}'!A1");
            s.update(move |e, w, cx| {
                e.go_to_reference(&at, w, cx);
            });
            s.settle();
            for column in 0..9 {
                s.update(move |e, w, cx| e.fit_columns(column, w, cx));
                s.settle();
            }
        }
        let column = r[1].chars().next().unwrap() as u32 - 'A' as u32;
        let want: f32 = r[4].parse().unwrap();
        let got = s.with(move |e, _| {
            let (_, sheet) = e.current_sheet().expect("a sheet");
            sheet.columns.get(column as usize).copied().unwrap_or(sheet.default_column) as f32 / ibis_doc_model::EMU_PER_POINT as f32
        });
        eprintln!("{} {} {}: {got:.2} pt, Excel {want}", r[0], r[1], r[2]);
        if (got - want).abs() > 5.25 {
            off.push(format!("{} {} {}: {got:.2} pt, Excel's {want}", r[0], r[1], r[2]));
        }
    }
    assert!(off.is_empty(), "{}", off.join("\n"));
}
