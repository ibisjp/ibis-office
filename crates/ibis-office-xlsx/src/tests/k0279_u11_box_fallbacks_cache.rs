// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0279 U11 (`tasks/doc/test-design/U2500.md`): `BoxFallbacks` box-drawing glyph coverage
//! (`U+2500..=U+259F`) is cached once per resolved font family in `Resources` (independent of
//! weight, slant, and size) so building `sheet_fonts` for a 5,000-style workbook does not repeat
//! `160 * faces` advance queries per style.

use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellStyle, Sheet};
use std::time::Instant;

fn make_5000_styles(fonts: &[&str]) -> Sheet {
    let mut sheet = Sheet::default();
    let per_font = 5000 / fonts.len();
    let mut styles = Vec::with_capacity(5000);
    for &name in fonts {
        for idx in 0..per_font {
            let bold = (idx & 1) != 0;
            let italic = (idx & 2) != 0;
            let size = 600 + ((idx >> 2) as u32) * 10;
            styles.push(CellStyle {
                font: Some(name.to_string()),
                font_size: size,
                bold,
                italic,
                ..CellStyle::default()
            });
        }
    }
    assert_eq!(styles.len(), 5000);
    sheet.styles = styles;
    sheet
}

pub(crate) fn box_fallbacks_5000_styles() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.with(|e, _| {
        let res = &e.resources;
        let mixed = make_5000_styles(&["Segoe UI", "Calibri", "Arial", "Candara", "Tahoma"]);
        let t0 = Instant::now();
        let fonts_cold = crate::sheet_view::sheet_fonts(&mixed, res);
        let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let cache_after_mixed = res.box_drawing_coverage_cache_len();

        let t1 = Instant::now();
        let fonts_warm = crate::sheet_view::sheet_fonts(&mixed, res);
        let warm_ms = t1.elapsed().as_secs_f64() * 1000.0;
        let cache_after_warm = res.box_drawing_coverage_cache_len();

        let all_segoe = make_5000_styles(&["Segoe UI"]);
        let t2 = Instant::now();
        let segoe_fonts = crate::sheet_view::sheet_fonts(&all_segoe, res);
        let segoe_ms = t2.elapsed().as_secs_f64() * 1000.0;
        let cache_after_segoe = res.box_drawing_coverage_cache_len();

        eprintln!(
            "K0279 U11 5000-style sheet_fonts: mixed_cold={cold_ms:.2}ms mixed_warm={warm_ms:.2}ms all_segoe={segoe_ms:.2}ms cache_families={cache_after_mixed}->{cache_after_warm}->{cache_after_segoe}"
        );

        assert_eq!(fonts_cold.len(), 5001);
        assert_eq!(fonts_warm.len(), 5001);
        assert_eq!(segoe_fonts.len(), 5001);

        // Cache size scales strictly with distinct resolved font families (never with style count 5,000),
        // and subsequent builds with the same families add zero entries.
        if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows {
            assert!(cache_after_mixed > 0 && cache_after_mixed <= 12, "cache should hold only distinct families, got {cache_after_mixed}");
            assert_eq!(cache_after_warm, cache_after_mixed, "warm redraw must not grow coverage cache");
            assert_eq!(cache_after_segoe, cache_after_mixed, "5000 Segoe UI weight/slant/size styles must reuse cached family coverage");
            // Same (font, bold, italic) at different font sizes shares the exact same Arc<BoxFallbacks>.
            assert!(std::sync::Arc::ptr_eq(&segoe_fonts[0].boxes, &segoe_fonts[4].boxes));
        }

        // Verify fallback behaviour is identical across all weight/slant/size combinations of Segoe UI (indices 0..4).
        if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows {
            let expected = |idx: usize| {
                let b = &segoe_fonts[idx].boxes;
                let run = |text: &str| -> Vec<Option<String>> {
                    let mut carried = None;
                    text.chars()
                        .map(|c| b.face_for(c, &mut carried).map(|fi| b.face_family(fi).to_string()))
                        .collect()
                };
                (run("x─x"), run("x┌x"), run("x─┌x"), run("x┌─x"), run("あ─そ"), run("┌x─"))
            };
            let base = expected(0);
            assert_eq!(base.0[1].as_deref(), Some("Arial"), "x─x: {:?}", base.0);
            assert!(
                base.1[1].as_deref().is_some_and(|f| f.contains("Gothic") || f.contains("ゴシック")),
                "x┌x: {:?}",
                base.1
            );
            assert_eq!(base.2[1], base.2[2], "x─┌x carries Arial: {:?}", base.2);
            assert_eq!(base.3[1], base.3[2], "x┌─x carries MS Gothic: {:?}", base.3);
            assert_eq!(base.4[1], base.1[1], "あ─そ carries MS Gothic: {:?}", base.4);
            assert_eq!(base.5[2], base.0[1], "┌x─ resets after x: {:?}", base.5);
            for idx in [1, 2, 3, 17, 250, 999, 4999] {
                assert_eq!(expected(idx), base, "style {idx} differs from regular Segoe UI");
            }
            // Calibri (index 1000) and Arial (index 2000) have ─ natively -> None.
            for idx in [1000, 1001, 2000, 2001] {
                let mut carried = None;
                assert_eq!(fonts_cold[idx].boxes.face_for('─', &mut carried), None, "style {idx} should draw ─ natively");
            }
        }
    });
}
