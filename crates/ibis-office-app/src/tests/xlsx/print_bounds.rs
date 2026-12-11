// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

#[test]
fn print_shaped_width_is_stable_in_sheet_points_at_different_print_scales() {
    let (_platform, mut app) = crate::export::headless_app();
    app.allow_parking();
    app.update(|cx| {
        let res = crate::render::shape_view::Resources::new(&ibis_doc_model::Presentation::new(), cx);
        let text_system = gpui_kit::WindowTextSystem::new(std::sync::Arc::clone(res.text_system()));
        let mut conditions = 0;
        for name in ["Arial", "Calibri", "Yu Gothic", "Aptos Narrow"] {
            if !res.has_typeface(name) { continue }
            for size in [9.0, 11.0, 14.0, 20.0] {
                for text in ["OVERFLOW wide text 0123456789", "Typography AV fi ellipsis...", "日本語の印刷文字幅"] { // i18n-ok（試験の入力の和文）
                    let font = gpui_kit::font(name);
                    let unit = ibis_formats::EXCEL_METRICS.pixel_pt() as f32;
                    let widths: Vec<_> = [0.5, 1.0, 1.3].into_iter().map(|scale| {
                        (crate::xlsx::sheet_view::printed_shaped_width(&text_system, text, &font, size, scale, false, None, None) / unit).round() as i64
                    }).collect();
                    assert_eq!(widths[0], widths[1], "{name} {size}pt, 50% and 100%: {text}");
                    assert_eq!(widths[1], widths[2], "{name} {size}pt, 100% and 130%: {text}");
                    conditions += 1;
                }
            }
        }
        assert!(conditions >= 12, "at least one actual installed typeface must be measured");
    });
}

/// The cache of the printed text's extent (`PRINT_REGIONS`, one for each thread) keys its entries by `fonts_generation`, which a headless export on any thread moves
/// (`text_system_replaced`): the tests run in parallel in one process export on other threads, so a run that saw the generation move is not a run of the cache alone and is
/// done again (it failed with 2 entries where 1 is right whenever `cargo test -p ibis-office-app --lib xlsx_` ran it beside the export tests).
#[test]
fn print_regions_cache_reuses_and_invalidates_for_edits_fonts_scale_and_release() {
    use std::sync::Arc;
    use ibis_doc_model::{CellKind, CellStyle, CellValue, Sheet, SheetCell};
    macro_rules! check {
        ($cond:expr, $($msg:tt)+) => { if !$cond { return Err(format!($($msg)+)); } };
    }
    let (_platform, mut app) = crate::export::headless_app();
    app.allow_parking();
    app.update(|cx| {
        let run = |cx: &mut gpui_kit::App| -> Result<(), String> {
            crate::xlsx::sheet_view::release_layouts();
            let presentation = ibis_doc_model::Presentation::new();
            let mut res = crate::render::shape_view::Resources::new(&presentation, cx);
            res.print = true;
            let text = "A long printed string that runs through empty columns".to_string();
            let mut sheet = Arc::new(Sheet {
                columns: vec![20 * 12_700; 2], rows: vec![20 * 12_700], default_column: 20 * 12_700, default_row: 20 * 12_700,
                styles: vec![CellStyle { font: Some("Arial".into()), font_size: 1100, ..CellStyle::default() }],
                cells: vec![SheetCell { row: 0, column: 0, value: CellValue::Text(text.clone()), text, kind: CellKind::Text, formula: None, style: 0, phonetic: None, runs: None }].into(),
                ..Sheet::default()
            });
            let cached = || crate::xlsx::sheet_view::PRINT_REGIONS.with(|cache| cache.borrow().len());
            let right = |r: &[ibis_doc_model::EmuRect]| r.iter().map(|r| r.right()).max();
            let before = crate::xlsx::sheet_view::printed_text_regions(&sheet, &res);
            check!(!before.is_empty(), "the text overflows");
            check!(crate::xlsx::sheet_view::printed_text_regions(&sheet, &res) == before, "the same regions again");
            check!(cached() == 1, "one entry, not {}", cached());
            check!(Arc::strong_count(&sheet) == 1, "extent cache must not force full-sheet copy-on-write");
            Arc::make_mut(&mut sheet).styles[0].font_size = 2000;
            let larger = crate::xlsx::sheet_view::printed_text_regions(&sheet, &res);
            check!(right(&larger) > right(&before), "a larger font reaches further");
            check!(cached() == 1, "the old sheet's Weak entry is evicted, not {}", cached());
            Arc::make_mut(&mut sheet).columns[0] = 1000 * 12_700;
            check!(crate::xlsx::sheet_view::printed_text_regions(&sheet, &res).is_empty(), "geometry edits invalidate a cached overflow");
            Arc::make_mut(&mut sheet).columns[0] = 20 * 12_700;
            Arc::make_mut(&mut sheet).cells[0].text.push_str(" and additional edited text");
            let edited = crate::xlsx::sheet_view::printed_text_regions(&sheet, &res);
            check!(right(&edited) > right(&larger), "an edited text reaches further");
            res.print_scale.set(0.5);
            check!(crate::xlsx::sheet_view::printed_text_regions(&sheet, &res) == edited, "the regions at another print scale");
            check!(cached() == 2, "print scale participates in the key: {} entries", cached());
            let mut new_resources = crate::render::shape_view::Resources::new(&presentation, cx);
            new_resources.print = true;
            new_resources.print_scale.set(0.5);
            crate::xlsx::sheet_view::printed_text_regions(&sheet, &new_resources);
            check!(cached() == 3, "new font/resources generation cannot reuse old layout entries: {} entries", cached());
            let sheets: Vec<_> = (0..=crate::xlsx::sheet_view::CACHED_LAYOUTS).map(|_| Arc::new((*sheet).clone())).collect();
            for s in &sheets { crate::xlsx::sheet_view::printed_text_regions(s, &res); }
            check!(cached() == crate::xlsx::sheet_view::CACHED_LAYOUTS, "the cache is full: {} entries", cached());
            let first_key = crate::xlsx::sheet_view::layout_key(&sheets[0], 1.0 / 12_700.0, &res);
            check!(!crate::xlsx::sheet_view::PRINT_REGIONS.with(|cache| cache.borrow().iter().any(|(key, _, _)| *key == first_key)), "oldest live sheet is evicted at the LRU boundary");
            crate::xlsx::sheet_view::release_layouts();
            check!(cached() == 0, "released: {} entries", cached());
            Ok(())
        };
        for _ in 0..50 {
            let generation = crate::render::shape_view::fonts_generation();
            let result = run(cx);
            if crate::render::shape_view::fonts_generation() != generation {
                continue;
            }
            if let Err(e) = result {
                panic!("{e}");
            }
            return;
        }
        panic!("the fonts' generation moved in each of 50 runs");
    });
}

/// K0145 / #325: a stacked text whose columns pass the cell's sides is part of what is printed: the extent of the printed text takes in the columns beyond the cell (Excel's PDF draws all of them).
#[test]
fn a_stacked_text_wider_than_its_cell_widens_the_printed_extent() {
    use std::sync::Arc;
    use ibis_doc_model::{CellKind, CellStyle, CellValue, Sheet, SheetCell};
    let (_platform, mut app) = crate::export::headless_app();
    app.allow_parking();
    app.update(|cx| {
        crate::xlsx::sheet_view::release_layouts();
        let mut res = crate::render::shape_view::Resources::new(&ibis_doc_model::Presentation::new(), cx);
        res.print = true;
        let text = "コンシューマープロダクト部門サポート課".to_string(); // i18n-ok（試験の入力の和文）
        let sheet = Arc::new(Sheet {
            columns: vec![40 * 12_700], rows: vec![45 * 12_700], default_column: 40 * 12_700, default_row: 45 * 12_700,
            styles: vec![CellStyle { font: Some("Arial".into()), font_size: 800, rotation: 255, wrap: true, ..CellStyle::default() }],
            cells: vec![SheetCell { row: 0, column: 0, value: CellValue::Text(text.clone()), text, kind: CellKind::Text, formula: None, style: 0, phonetic: None, runs: None }].into(),
            ..Sheet::default()
        });
        let regions = crate::xlsx::sheet_view::printed_text_regions(&sheet, &res);
        let (left, right) = (regions.iter().map(|r| r.x).min(), regions.iter().map(|r| r.right()).max());
        assert!(left.is_some_and(|l| l < 0) || right.is_some_and(|r| r > 40 * 12_700), "the columns beyond the cell are in the extent: {left:?}..{right:?}");
    });
}
