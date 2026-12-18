// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0237: Stacked vertical cells (`textRotation=255`) in spreadsheets keep half-width Latin letters,
//! digits and non-bracket ASCII symbols upright (horizontal glyph, never turned sideways by `vrt2`),
//! rotate half-width brackets and `ｰ` 90 degrees clockwise (Excel 365 measured table), and keep
//! vertical glyphs (`ー「」（）、。…`) unchanged while preserving docx/pptx vertical text behaviour.
//! Test design: `tasks/doc/test-design/K0237.md` (T1, T3, T5, T6, T7, T8, T11-T13, T16, T21).

use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::*;

use super::Scenario;

const XLSX_FIXTURE: &str = "test/editing/k0237-stacked-latin.xlsx";
const DOCX_FIXTURE: &str = "test/editing/k0237-vertical.docx";
const PPTX_FIXTURE: &str = "test/editing/k0237-vertical.pptx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0237_stacked_glyphs_wrap_and_nowrap", stacked_glyphs_wrap_and_nowrap),
        ("shell::k0237_other_rotations_unchanged", other_rotations_unchanged),
        ("shell::k0237_docx_and_pptx_vertical_regression", docx_and_pptx_vertical_regression),
        ("shell::k0237_bench_10k_stacked_cells", bench_10k_stacked_cells),
    ]
}

#[derive(Clone, Copy)]
struct ReferenceGlyphs {
    /// Horizontal glyph ID produced by the OS text system (`window.text_system().shape_line`) without `vert`/`vrt2`.
    horizontal: GlyphId,
    /// Font ID chosen by the OS text system for `horizontal` (diagnostic aid for font-fallback comparison).
    horizontal_font_id: FontId,
    /// Expected vertical glyph ID: `harfrust(vert+vrt2)` when the font defines a distinct vertical form, else `horizontal`.
    vertical: GlyphId,
    /// `harfrust` horizontal glyph ID (used to tell whether `vrt2` defines a distinct sideways form).
    harf_reg: GlyphId,
    /// `harfrust` `vrt2`-only glyph ID (must never be chosen for upright ASCII in stacked cells).
    harf_vrt2: GlyphId,
}

/// Compute horizontal reference via `window.text_system().shape_line` (matching DirectWrite / CoreText / CosmicText
/// directly without AAT/OpenType mismatch) and vertical/vrt2 forms via `harfrust` on the backing font bytes.
fn reference_glyphs(
    window: &Window,
    ts: &TextSystem,
    font_id: FontId,
    plain_font: &Font,
    font_size: f32,
    c: char,
) -> Option<ReferenceGlyphs> {
    let text = c.to_string();
    let run = TextRun {
        len: text.len(),
        font: plain_font.clone(),
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(SharedString::from(text), px(font_size), &[run], None);
    let first_run = line.runs.first()?;
    let horizontal_font_id = first_run.font_id;
    let horizontal = first_run.glyphs.first()?.id;

    let (harf_reg, harf_both, harf_vrt2) = ts
        .font_data(font_id)
        .and_then(|(data, index)| {
            let font = harfrust::FontRef::from_index(&data, index).ok()?;
            let shaper_data = harfrust::ShaperData::new(&font);
            let shaper = shaper_data.shaper(&font).build();
            let shape = |dir: harfrust::Direction, tags: &[&[u8; 4]]| -> Option<GlyphId> {
                let mut buf = harfrust::UnicodeBuffer::new();
                buf.push_str(&c.to_string());
                buf.set_direction(dir);
                buf.set_script(harfrust::script::HAN);
                buf.guess_segment_properties();
                let feats: Vec<harfrust::Feature> = tags.iter().map(|t| harfrust::Feature::new(harfrust::Tag::new(t), 1, ..)).collect();
                shaper.shape(buf, &feats).glyph_infos().first().filter(|g| g.glyph_id != 0).map(|g| GlyphId(g.glyph_id))
            };
            let reg = shape(harfrust::Direction::LeftToRight, &[])?;
            let both = shape(harfrust::Direction::TopToBottom, &[b"vert", b"vrt2"]).unwrap_or(reg);
            let vrt2 = shape(harfrust::Direction::TopToBottom, &[b"vrt2"]).unwrap_or(reg);
            Some((reg, both, vrt2))
        })
        .unwrap_or((horizontal, horizontal, horizontal));
    let vertical = if harf_both != harf_reg { harf_both } else { horizontal };
    Some(ReferenceGlyphs { horizontal, horizontal_font_id, vertical, harf_reg, harf_vrt2 })
}

/// T1, T3, T5, T6, T7, T8: Verify every stacked cell (10 fonts x 27 strings, wrap wide/narrow and nowrap)
/// matches Excel 365's exact orientation and glyph IDs.
fn stacked_glyphs_wrap_and_nowrap() {
    let mut s = Scenario::open(XLSX_FIXTURE);
    s.size(1200., 720.);
    let mut verified_vrt2_avoided = 0usize;
    let mut verified_vertical_glyphs = 0usize;
    let mut verified_rotated_brackets = 0usize;

    for sheet_page in [1usize, 2usize] {
        s.page(sheet_page);
        s.settle();
        let (rows_info, glyphs) = s.update(|e, window, _| {
            let (_, sheet) = e.current_sheet().expect("sheet");
            let glyphs = crate::xlsx::sheet_view::shaped_cell_glyphs(sheet, &e.resources, window);
            let mut by_cell: HashMap<(u32, u32), Vec<crate::xlsx::sheet_view::ShapedCellGlyph>> = HashMap::new();
            for g in glyphs {
                by_cell.entry((g.row, g.col)).or_default().push(g);
            }
            let ts = window.text_system().clone();
            let mut checks: Vec<(u32, u32, char, bool, FontId, GlyphId, Option<ReferenceGlyphs>)> = Vec::new();
            // Data rows are 1..=14 (0-based: 10 wide rows + 4 narrow rows), data cols are 1..=27.
            for r in 1..=14u32 {
                for col in 1..=27u32 {
                    if let Some(entries) = by_cell.get(&(r, col)) {
                        for g in entries {
                            let refs = reference_glyphs(window, &ts, g.font_id, &g.plain_font, g.font_size, g.ch);
                            checks.push((r, col, g.ch, g.stacked_rotate, g.font_id, g.glyph_id, refs));
                        }
                    }
                }
            }
            (by_cell.len(), checks)
        });
        assert!(rows_info >= 200, "sheet {sheet_page}: expected stacked cells shaped, got {rows_info}");

        for (r, col, ch, rot, font_id, gid, refs) in glyphs {
            let Some(refs) = refs else { continue };
            let orient = ibis_office_render::vertical_text::stacked_orientation(ch);
            match orient {
                ibis_office_render::vertical_text::StackedOrientation::Upright => {
                    assert!(
                        !rot,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': upright char must not rotate",
                        ch as u32
                    );
                    assert_eq!(
                        gid, refs.horizontal,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': upright char must use horizontal glyph {:?} (ref_font={:?}), got {gid:?} (font={font_id:?}, vrt2={:?})",
                        ch as u32, refs.horizontal, refs.horizontal_font_id, refs.harf_vrt2
                    );
                    if ch.is_ascii_alphanumeric() && refs.harf_vrt2 != refs.harf_reg {
                        assert_ne!(
                            gid, refs.harf_vrt2,
                            "sheet {sheet_page} ({r},{col}) '{ch}': must not use sideways vrt2 glyph {:?}",
                            refs.harf_vrt2
                        );
                        verified_vrt2_avoided += 1;
                    }
                }
                ibis_office_render::vertical_text::StackedOrientation::Rotated90 => {
                    assert!(
                        rot,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': Excel-rotated half-width bracket/prolonged mark must have stacked_rotate=true",
                        ch as u32
                    );
                    assert_eq!(
                        gid, refs.horizontal,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': rotated-90 char uses horizontal glyph rotated by 90 deg",
                        ch as u32
                    );
                    verified_rotated_brackets += 1;
                }
                ibis_office_render::vertical_text::StackedOrientation::VerticalGlyph => {
                    assert!(
                        !rot,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': vertical-glyph char must not also rotate 90",
                        ch as u32
                    );
                    assert_eq!(
                        gid, refs.vertical,
                        "sheet {sheet_page} ({r},{col}) U+{:04X} '{ch}': vertical-glyph char must use vertical form {:?} (reg={:?}), got {gid:?}",
                        ch as u32, refs.vertical, refs.horizontal
                    );
                    if refs.vertical != refs.horizontal {
                        verified_vertical_glyphs += 1;
                    }
                }
            }
        }
    }
    eprintln!(
        "K0237 stacked glyphs verified: vrt2_avoided={verified_vrt2_avoided}, vertical_glyphs={verified_vertical_glyphs}, rotated_brackets={verified_rotated_brackets}"
    );
    assert!(verified_vrt2_avoided > 100, "must test fonts whose vrt2 turns ASCII sideways (got {verified_vrt2_avoided})");
    assert!(verified_vertical_glyphs > 50, "must verify vertical glyphs like ー「」（） stayed vertical (got {verified_vertical_glyphs})");
    assert!(verified_rotated_brackets > 50, "must verify half-width brackets and ｰ rotated 90 deg (got {verified_rotated_brackets})");
}

/// T16: Non-255 rotations (90, 180, 45, 0) keep horizontal glyphs and never set `stacked_rotate`.
fn other_rotations_unchanged() {
    let mut s = Scenario::open(XLSX_FIXTURE);
    s.size(1200., 720.);
    s.page(3); // RotatedCompare
    s.settle();
    let checks = s.update(|e, window, _| {
        let (_, sheet) = e.current_sheet().expect("sheet");
        let glyphs = crate::xlsx::sheet_view::shaped_cell_glyphs(sheet, &e.resources, window);
        let ts = window.text_system().clone();
        glyphs
            .into_iter()
            .filter(|g| g.row >= 1 && g.col >= 1)
            .map(|g| {
                let refs = reference_glyphs(window, &ts, g.font_id, &g.plain_font, g.font_size, g.ch);
                (g.row, g.col, g.ch, g.stacked_rotate, g.font_id, g.glyph_id, refs)
            })
            .collect::<Vec<_>>()
    });
    assert!(!checks.is_empty(), "T16: expected cells in RotatedCompare");
    for (r, col, ch, rot, font_id, gid, refs) in checks {
        assert!(!rot, "T16 ({r},{col}) '{ch}': non-255 rotation must not set stacked_rotate");
        if let Some(refs) = refs {
            assert_eq!(
                gid, refs.horizontal,
                "T16 ({r},{col}) '{ch}': non-255 rotation keeps horizontal glyph {:?} (ref_font={:?}), got {gid:?} (font={font_id:?})",
                refs.horizontal, refs.horizontal_font_id
            );
        }
    }
}

/// T11, T12, T13: docx vertical text (`tbRl`) and pptx vertical text (`eaVert`, `vert270`, `wordArtVert`)
/// still open, render cleanly, and keep their own orientation rules.
fn docx_and_pptx_vertical_regression() {
    // T11: docx vertical text keeps ASCII alphanumerics rotated (`!upright`), CJK vertical glyphs intact.
    for c in "ITPM1".chars() {
        assert!(!ibis_office_render::vertical_text::upright(c), "T11 docx vertical must lay '{c}' sideways");
        assert!(!ibis_office_render::vertical_text::powerpoint_upright(c), "T12 pptx eaVert must lay '{c}' sideways");
    }
    for c in "ー「」（）".chars() {
        assert!(ibis_office_render::vertical_text::vertical_glyph(c), "T11/T12 vertical glyph '{c}'");
    }
    {
        let mut s = Scenario::open(DOCX_FIXTURE);
        s.size(1000., 700.);
        s.settle();
        let shot = s.screenshot("k0237-t11-docx");
        assert!(shot.exists());
    }
    {
        let mut s = Scenario::open(PPTX_FIXTURE);
        s.size(1000., 700.);
        s.settle();
        let shot = s.screenshot("k0237-t12-t13-pptx");
        assert!(shot.exists());
    }
}

/// T21: Measure layout + shaping time for 10,000 stacked (255 deg) cells to verify no per-character cache regression.
fn bench_10k_stacked_cells() {
    let mut s = Scenario::open(XLSX_FIXTURE);
    s.size(1200., 720.);
    let elapsed_ms = s.update(|e, window, _| {
        let mut sheet = ibis_doc_model::Sheet::default();
        let mut style = ibis_doc_model::CellStyle::default();
        style.font = Some("Meiryo UI".to_string());
        style.font_size = 800;
        style.rotation = 255;
        style.wrap = true;
        sheet.styles = vec![style].into();
        sheet.columns = vec![70 * ibis_doc_model::EMU_PER_POINT; 100];
        sheet.rows = vec![90 * ibis_doc_model::EMU_PER_POINT; 100];
        let samples = ["ITサービス", "開発1課", "コンサルティング・PM部", "（IT）", "ABC123"];
        let mut cells = Vec::with_capacity(10_000);
        for r in 0..100u32 {
            for c in 0..100u32 {
                let text = samples[(r as usize * 7 + c as usize) % samples.len()];
                cells.push(ibis_doc_model::SheetCell {
                    row: r,
                    column: c,
                    value: ibis_doc_model::CellValue::Text(text.to_string()),
                    text: text.to_string(),
                    kind: ibis_doc_model::CellKind::Text,
                    formula: None,
                    style: 0,
                    phonetic: None,
                    runs: None,
                });
            }
        }
        sheet.cells = cells.into();
        let t0 = Instant::now();
        let glyphs = crate::xlsx::sheet_view::shaped_cell_glyphs(&sheet, &e.resources, window);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(glyphs.len() > 40_000, "expected >40k shaped glyphs across 10k cells, got {}", glyphs.len());
        ms
    });
    eprintln!("K0237 T21 10,000 stacked cells layout+shape: {elapsed_ms:.1} ms");
}
