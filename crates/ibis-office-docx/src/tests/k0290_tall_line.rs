// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290 H5 (`tasks/doc/test-design/K0290-tall-line.md`): a line of exact spacing whose paragraph says it grows (`FlowParagraph::exact_line_grows`, Ichitaro's
//! paragraphs on the page's grid) is taller by as much as its largest text is larger than the paragraph mark, and its baseline is 0.88 of the larger of the
//! two below its top (`FlowDocument::exact_line_baseline_em`); a paragraph that does not grow (a line feed of its own, 0x20) keeps its spacing. Ichitaro
//! 2026's PDFs of copies of okhotsk 解散届 (a grid of 18.14 pt, the mark 10.49 pt) and of 458045 (a line feed of its own of 20.98 pt).

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowParagraph, FlowRun, FlowRunKind, LineHeight};
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0290_h5_only_a_line_on_the_grid_grows_by_its_larger_text", only_a_line_on_the_grid_grows_by_its_larger_text),
        ("docx::k0290_g2_0x20_paragraph_keeps_character_grid", char_grid_kept_with_0x20_exact_feed),
        ("docx::k0290_s2_ichitaro_prop18_half_width_and_line_end", ichitaro_prop18_half_width_and_line_end),
        ("docx::k0290_b3_ichitaro_box_valign_uses_visual_bottom", ichitaro_box_valign_uses_visual_bottom),
        ("docx::k0290_r2_grid_multiple_line_taking", grid_multiple_line_taking),
        ("docx::k0290_r3_proportional_130_line_feed", proportional_130_line_feed),
        ("docx::k0290_a_ichitaro_table_border_thickness", ichitaro_table_border_thickness),
        ("docx::k0290_b_gridmultiple_table_rows", gridmultiple_table_rows),
        ("docx::k0290_s1_ichitaro_space_wrap", ichitaro_space_wrap),
        ("docx::k0290_r16_t1_punct_pair_kerning", ichitaro_punct_pair_kerning),
        ("docx::k0290_r17_t1_ichitaro_oikomi", ichitaro_oikomi),
        ("docx::k0290_r18_t1_halfwidth_brackets", ichitaro_halfwidth_brackets),
        ("docx::k0290_r19_t1_offgrid_straddle", ichitaro_offgrid_straddle),
        ("docx::k0290_r20_t1_ichitaro_footer", ichitaro_footer_page_number),
        ("docx::k0290_r22b_t1_fw_digit_autospace", ichitaro_fw_digit_autospace),
        ("docx::k0290_r23a_t1_grid_added_scale", ichitaro_grid_added_scale),
        ("docx::k0290_r23b_t1_fit_text_scale", ichitaro_fit_text_scale),
        ("docx::k0290_r24_t1_ichitaro_raise_no_line_grow", ichitaro_raise_no_line_grow),
        ("docx::k0290_r26a_t2_para_char_space_override", ichitaro_para_char_space_override),
        ("docx::k0290_r26b_t2_compat15_and_trailing_grid_added", ichitaro_compat15_and_trailing_grid_added),
        ("docx::k0290_r26c_t1_exact_row_wrap_ichitaro_vs_word", ichitaro_exact_row_wrap_vs_word),
        ("docx::k0290_r26c_t2_exact_row_boundaries_and_oikomi", ichitaro_exact_row_boundaries_and_oikomi),
    ]
}

/// The mark's size, the document's own in the copies of 解散届 (10.49 pt), in hundredths of a point.
const MARK: u32 = 1049;
/// The grid's pitch of 解散届, 18.14 pt, in EMU.
const PITCH: i64 = 230_378;

/// A paragraph of `text` at `size` (hundredths of a point) in lines of exactly `PITCH`, the mark at `MARK`, growing or not.
fn paragraph(id: u32, text: &str, size: u32, grows: bool) -> FlowParagraph {
    let mut p = FlowParagraph { id, line: LineHeight::Exact(PITCH), exact_line_grows: grows, ..FlowParagraph::default() };
    p.mark.size = MARK;
    p.mark.east_asian_font = Some("ＭＳ 明朝".into());
    let mut run = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
    run.style.size = size;
    run.style.east_asian_font = Some("ＭＳ 明朝".into());
    p.runs.push(run);
    p
}

/// The baselines of the first page of a document of a title at `size` over a line of text at the mark's size, in Ichitaro's way (`exact_line_baseline_em`).
fn baselines(s: &mut Scenario, size: u32, grows: bool) -> Vec<f32> {
    s.with(|e, _| {
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = Some(880);
        doc.body = vec![Block::Paragraph(paragraph(1, "題名", size, grows)), Block::Paragraph(paragraph(2, "本文", MARK, grows))];
        let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
        let mut ys: Vec<f32> = Vec::new();
        for it in &pages.pages[0].items {
            if let Item::Text { y, .. } = it
                && !ys.iter().any(|b| (b - y).abs() < 0.05)
            {
                ys.push(*y);
            }
        }
        ys.sort_by(f32::total_cmp);
        ys
    })
}

fn only_a_line_on_the_grid_grows_by_its_larger_text() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let (pitch, mark) = (PITCH as f32 / 12_700.0, MARK as f32 / 100.0);
    let mut wrong = Vec::new();
    // (the title's size, whether its lines grow, the baselines' gap expected): growing, the line is the pitch plus (size − mark) and the baseline 0.88 em of the
    // larger below the top, so the next baseline is pitch + 0.12 (size − mark) under it; a smaller title is placed as the mark; not growing, the line is the pitch.
    for (size, grows, want) in [(2001u32, true, pitch + 0.12 * (20.01 - mark)), (1599, true, pitch + 0.12 * (15.99 - mark)), (800, true, pitch), (2001, false, pitch - 0.88 * (20.01 - mark))] {
        let ys = baselines(&mut s, size, grows);
        let gap = ys.get(1).zip(ys.first()).map(|(b, a)| b - a);
        if !gap.is_some_and(|g| (g - want).abs() <= 0.05) {
            wrong.push(format!("title {} pt, grows {grows}: the gap {gap:?}, expected {want:.2} ({ys:?})", size as f32 / 100.0));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// K0290 G2 (`tasks/doc/test-design/K0290-0x20-grid-and-grow.md` R1): on an Ichitaro character grid (`LinesAndChars` + `char_space`),
/// a paragraph with a 0x20 exact line feed (`snap_to_grid = true`, `exact_line_grows = false`) places full-width characters at the grid
/// pitch (`size + char_space`), while a run with `flags & 0x100` (`run.style.snap_to_grid = false`) stays at its plain font size.
fn char_grid_kept_with_0x20_exact_feed() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mark_pt = MARK as f32 / 100.0;
    let added_pt = 1.50f32;
    let added_emu = (added_pt * 12_700.0).round() as i64;
    let measure = |s: &mut Scenario, run_snap: bool| -> Option<f32> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(added_emu);
            doc.page.line_pitch = Some(PITCH);
            let mut p = paragraph(1, "あいうえお", MARK, false);
            p.snap_to_grid = true;
            p.runs[0].style.snap_to_grid = run_snap;
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            pages.pages[0].items.iter().find_map(|it| match it {
                Item::Text { offsets, .. } if offsets.len() >= 2 => Some(offsets[1] - offsets[0]),
                _ => None,
            })
        })
    };
    let on_grid = measure(&mut s, true);
    let off_grid = measure(&mut s, false);
    assert!(
        on_grid.is_some_and(|dx| (dx - (mark_pt + added_pt)).abs() <= 0.05),
        "0x20 paragraph on char grid: dx={on_grid:?}, expected ~{:.2}",
        mark_pt + added_pt
    );
    assert!(
        off_grid.is_some_and(|dx| (dx - mark_pt).abs() <= 0.05),
        "flags & 0x100 run off char grid: dx={off_grid:?}, expected ~{mark_pt:.2}"
    );
}

/// K0290 S2 (`tasks/doc/test-design/K0290-0x400a-and-prop18.md` R3・R4): in an Ichitaro document (`exact_line_baseline_em.is_some()`),
/// character spacing (`prop 18`) scales by 0.5x on half-width characters and 1.0x on full-width characters, positive spacing is trimmed
/// after the last visible character of a line (right/center alignment), negative spacing stays at the line end, and a run with
/// `snap_to_grid = false` does not add `char_space`. Word documents (`exact_line_baseline_em = None`) keep 1.0x on half-width characters.
fn ichitaro_prop18_half_width_and_line_end() {
    use ibis_doc_model::FlowAlign;
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let measure_xs = |s: &mut Scenario, ichitaro: bool, align: FlowAlign, text: &str, size_hp: u32, spacing_emu: i64, run_snap: bool, char_space_emu: Option<i64>| -> Vec<f32> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            if char_space_emu.is_some() {
                doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
                doc.page.char_space = char_space_emu;
                doc.page.line_pitch = Some(PITCH);
            }
            let mut p = paragraph(1, text, size_hp, false);
            p.align = align;
            p.snap_to_grid = true;
            p.runs[0].style.snap_to_grid = run_snap;
            p.runs[0].style.spacing = spacing_emu;
            p.runs[0].style.font = Some("ＭＳ 明朝".into());
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut xs = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { x, offsets, .. } = it {
                    for &o in offsets.iter() {
                        xs.push(*x + o);
                    }
                }
            }
            xs.sort_by(f32::total_cmp);
            xs
        })
    };

    // (i) Half-width 0.5x vs full-width 1.0x in Ichitaro (458040 `工事(委託業務)名`, 13.97 pt + 2.10 pt).
    let sp_210 = 74 * 360; // +74 * 1/100 mm = +2.098 pt
    let sp_210_pt = sp_210 as f32 / 12_700.0;
    let xs_jtd = measure_xs(&mut s, true, FlowAlign::Left, "工事(委託)", 1397, sp_210, false, None);
    assert!(xs_jtd.len() >= 5, "expected 6 chars, got {xs_jtd:?}");
    let full_dx = xs_jtd[1] - xs_jtd[0];
    let half_dx = xs_jtd[3] - xs_jtd[2];
    assert!(
        (full_dx - (13.97 + sp_210_pt)).abs() <= 0.15,
        "Ichitaro full-width with +2.10 pt spacing: dx={full_dx:.2}, expected ~{:.2}",
        13.97 + sp_210_pt
    );
    assert!(
        (half_dx - (13.97 / 2.0 + sp_210_pt * 0.5)).abs() <= 0.15,
        "Ichitaro half-width '(' with +2.10 pt spacing: dx={half_dx:.2}, expected ~{:.2}",
        13.97 / 2.0 + sp_210_pt * 0.5
    );

    // (v) Word document keeps 1.0x on half-width '(' (not halved).
    let xs_word = measure_xs(&mut s, false, FlowAlign::Left, "工事(委託)", 1397, sp_210, false, None);
    let word_half_dx = xs_word[3] - xs_word[2];
    assert!(
        (word_half_dx - (13.97 / 2.0 + sp_210_pt)).abs() <= 0.15,
        "Word half-width '(' must keep 1.0x spacing: dx={word_half_dx:.2}, expected ~{:.2}",
        13.97 / 2.0 + sp_210_pt
    );

    // (ii) & (iii) Line-end trimming in Ichitaro: positive spacing trimmed on right/center alignment; negative spacing stays.
    let xs_r0 = measure_xs(&mut s, true, FlowAlign::Right, "協同組合", 1100, 0, false, None);
    let xs_rpos = measure_xs(&mut s, true, FlowAlign::Right, "協同組合", 1100, 200 * 360, false, None);
    let xs_rneg = measure_xs(&mut s, true, FlowAlign::Right, "協同組合", 1100, -50 * 360, false, None);
    let neg_pt = 50.0 * 360.0 / 12_700.0;
    assert!(
        (xs_rpos.last().unwrap() - xs_r0.last().unwrap()).abs() <= 0.08,
        "Ichitaro right-aligned positive spacing must not push last char left: pos={:?} vs zero={:?}",
        xs_rpos.last(),
        xs_r0.last()
    );
    assert!(
        ((xs_rneg.last().unwrap() - xs_r0.last().unwrap()) - neg_pt).abs() <= 0.08,
        "Ichitaro right-aligned negative spacing must stay at line end: neg={:?} vs zero={:?} (+{neg_pt:.2})",
        xs_rneg.last(),
        xs_r0.last()
    );

    // Centered: center of (first + last + 11.00)/2 matches zero-spacing center when spacing > 0.
    let xs_c0 = measure_xs(&mut s, true, FlowAlign::Center, "理事会議事録", 1100, 0, false, None);
    let xs_cpos = measure_xs(&mut s, true, FlowAlign::Center, "理事会議事録", 1100, 100 * 360, false, None);
    let mid_c0 = (xs_c0[0] + *xs_c0.last().unwrap() + 11.0) / 2.0;
    let mid_cpos = (xs_cpos[0] + *xs_cpos.last().unwrap() + 11.0) / 2.0;
    assert!(
        (mid_cpos - mid_c0).abs() <= 0.08,
        "Ichitaro centered positive spacing must keep line center: pos={mid_cpos:.2} vs zero={mid_c0:.2}"
    );

    // (iv) On a char_space > 0 grid paragraph, run_snap = false + negative spacing does not add char_space.
    let sp_m17 = -17 * 360;
    let xs_grid = measure_xs(&mut s, true, FlowAlign::Left, "異動届出", 1000, sp_m17, false, Some((0.89 * 12_700.0) as i64));
    let dx_grid = xs_grid[1] - xs_grid[0];
    let want_grid = 10.0 + sp_m17 as f32 / 12_700.0;
    assert!(
        (dx_grid - want_grid).abs() <= 0.08,
        "Ichitaro prop 18 run must ignore grid char_space: dx={dx_grid:.2}, expected ~{want_grid:.2}"
    );
}

fn ichitaro_box_valign_uses_visual_bottom() {
    // K0290 B-3: in an Ichitaro document (`exact_line_baseline_em = Some(880)`), Middle/Bottom
    // vertical alignment inside a layout box aligns to the visual bottom of the last line's em box
    // (11.0 pt inside a 21.0 pt box -> Middle +5.0 pt, Bottom +10.0 pt; copies l10/l11 of 458040).
    // Word documents (`exact_line_baseline_em = None`) keep full line-box height (~0 pt shift).
    use ibis_doc_model::{
        EmuRect, FlowAlign, FlowRunStyle, FlowText, VerticalAnchor,
        drawing::Fill,
        model::{AutoShape, FloatingAnchor, Shape, ShapeId, ShapeKind},
        text::{Insets, TextBody, TextStyle},
    };
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let measure_y = |s: &mut Scenario, ichitaro: bool, anchor: VerticalAnchor| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let pitch_emu = (21.0 * 12_700.0) as i64;
            let mut inner_p = FlowParagraph {
                id: 10,
                align: FlowAlign::Left,
                snap_to_grid: false,
                line: LineHeight::Exact(pitch_emu),
                ..FlowParagraph::default()
            };
            inner_p.mark.size = 1100;
            inner_p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            inner_p.runs.push(FlowRun {
                kind: FlowRunKind::Text("百".into()),
                style: FlowRunStyle { size: 1048, east_asian_font: Some("ＭＳ 明朝".into()), ..FlowRunStyle::default() },
                ..Default::default()
            });
            let mut tb = TextBody::plain("百", TextStyle { font_size: 1100, ..Default::default() });
            tb.insets = Insets { left: 0, top: 0, right: 0, bottom: 0 };
            tb.anchor = anchor;
            let read_as = tb.paragraphs.clone();
            tb.flow = Some(Arc::new(FlowText { blocks: vec![Block::Paragraph(inner_p)], read_as }));
            let shape = Shape {
                id: ShapeId(1),
                frame: EmuRect::new(0, 0, (40.0 * 12_700.0) as i64, pitch_emu),
                rotation: 0,
                flip_h: false,
                flip_v: false,
                kind: ShapeKind::Auto(AutoShape {
                    geometry: ibis_doc_model::drawing::Geometry::Rect,
                    fill: Fill::None,
                    stroke: None,
                    text: Some(tb),
                    tilt: None,
                    shadow: None,
                    glow: None,
                    inner_shadow: None,
                    soft_edge: None,
                    reflection: None,
                    bevel: None,
                    text_box: false,
                }),
                floating: Some(FloatingAnchor {
                    offset_x: 0,
                    offset_y: 0,
                    relative_h: "margin".into(),
                    relative_v: "paragraph".into(),
                    wrap: "none".into(),
                    ..Default::default()
                }),
            };
            let mut host = FlowParagraph { id: 1, ..FlowParagraph::default() };
            host.runs.push(FlowRun { kind: FlowRunKind::Shape(Box::new(shape)), ..Default::default() });
            doc.body = vec![Block::Paragraph(host)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let items = pages.pages[0].shape_texts.get(&0).expect("shape_texts for box");
            items
                .iter()
                .find_map(|it| match it {
                    Item::Text { y, text, .. } if text.contains('百') => Some(*y),
                    _ => None,
                })
                .expect("百 text item")
        })
    };

    let jtd_top = measure_y(&mut s, true, VerticalAnchor::Top);
    let jtd_mid = measure_y(&mut s, true, VerticalAnchor::Middle);
    let jtd_bot = measure_y(&mut s, true, VerticalAnchor::Bottom);
    assert!(
        ((jtd_mid - jtd_top) - 5.0).abs() <= 0.25,
        "Ichitaro Middle must shift ~+5.0 pt: top={jtd_top:.2}, mid={jtd_mid:.2}"
    );
    assert!(
        ((jtd_bot - jtd_top) - 10.0).abs() <= 0.25,
        "Ichitaro Bottom must shift ~+10.0 pt: top={jtd_top:.2}, bot={jtd_bot:.2}"
    );

    let word_top = measure_y(&mut s, false, VerticalAnchor::Top);
    let word_mid = measure_y(&mut s, false, VerticalAnchor::Middle);
    let word_bot = measure_y(&mut s, false, VerticalAnchor::Bottom);
    assert!(
        (word_mid - word_top).abs() <= 0.1 && (word_bot - word_top).abs() <= 0.1,
        "Word box vertical alignment must remain unchanged: top={word_top:.2}, mid={word_mid:.2}, bot={word_bot:.2}"
    );
}

fn grid_multiple_line_taking() {
    // K0290-tall-line-modes.md B3 (R2): GridMultiple takes n = ceil(1.3 * size / P).max(1) lines
    // with baseline top + 0.88 * (mark + (n - 1) * P); fixed mm (grows=false) and Word are unchanged.
    use ibis_doc_model::ExactLineGrowMode;
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let pitch_pt = 14.28f32;
    let pitch_emu = (pitch_pt * 12_700.0) as i64;
    let mark_hp = 1044u32;
    let mark_pt = mark_hp as f32 / 100.0;
    let run_case = |s: &mut Scenario, ichitaro: bool, grows: bool, size_hp: u32| -> (f32, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.exact_line_grow_mode = ExactLineGrowMode::GridMultiple;
            let mk = |id: u32, text: &str, sz: u32| {
                let mut p = FlowParagraph {
                    id,
                    line: LineHeight::Exact(pitch_emu),
                    exact_line_grows: grows,
                    ..FlowParagraph::default()
                };
                p.mark.size = mark_hp;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                let mut r = FlowRun { kind: FlowRunKind::Text(text.into()), ..FlowRun::default() };
                r.style.size = sz;
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                p.runs.push(r);
                p
            };
            doc.body = vec![Block::Paragraph(mk(1, "題名", size_hp)), Block::Paragraph(mk(2, "本文", mark_hp))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<f32> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { y, .. } = it
                    && !ys.iter().any(|b| (b - y).abs() < 0.05)
                {
                    ys.push(*y);
                }
            }
            ys.sort_by(f32::total_cmp);
            (ys[0] - pages.pages[0].text_area[1], ys[1] - ys[0])
        })
    };
    // 1 line (10.80 pt: 1.3 * 10.80 = 14.04 <= 14.28), 2 lines (11.04 / 15.00 / 21.00 / 21.96: 1.3 * 21.96 = 28.548 <= 28.56),
    // 3 lines (22.00 [d07_57_22_0pt: 1.3 * 22.00 = 28.60 > 28.56] / 24.00).
    for (sz, n) in [(1080, 1.0f32), (1104, 2.0), (1500, 2.0), (2100, 2.0), (2196, 2.0), (2200, 3.0), (2400, 3.0)] {
        let (y0, dy) = run_case(&mut s, true, true, sz);
        let growth = (n - 1.0) * pitch_pt;
        let want_y0 = 0.88 * (mark_pt + growth);
        let want_dy = n * pitch_pt + 0.88 * mark_pt - want_y0;
        assert!((y0 - want_y0).abs() <= 0.15, "sz={sz} n={n}: y0={y0:.2}, want {want_y0:.2}");
        assert!((dy - want_dy).abs() <= 0.15, "sz={sz} n={n}: dy={dy:.2}, want {want_dy:.2}");
    }
    // Fixed mm (grows=false) does not take extra lines.
    let (_, fixed_dy) = run_case(&mut s, true, false, 1500);
    assert!((fixed_dy - (pitch_pt + 0.88 * (mark_pt - 15.0))).abs() <= 0.15, "fixed mm dy={fixed_dy:.2}");
    // Word (exact_line_baseline_em = None) ignores GridMultiple even if field is set.
    let (_, word_dy_small) = run_case(&mut s, false, true, 1080);
    let (_, word_dy_large) = run_case(&mut s, false, true, 2400);
    assert!((word_dy_large - word_dy_small).abs() <= 0.15, "Word must ignore GridMultiple: {word_dy_small:.2} vs {word_dy_large:.2}");
}

fn proportional_130_line_feed() {
    // K0290-tall-line-modes.md B3 (R3): Proportional130 sizes non-fixed lines to `1.3 * size * ratio`
    // (12.0 pt -> 15.60 pt; 0.8x -> 12.48 pt), keeps fixed-mm 0x20 feed unchanged (14.28 pt), and places
    // baselines at `top + 0.88 * (1.3 * size)`. Word (`exact_line_baseline_em = None`) is unaffected.
    use ibis_doc_model::ExactLineGrowMode;
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let grid_pt = 13.62f32;
    let grid_emu = (grid_pt * 12_700.0) as i64;
    let run_case = |s: &mut Scenario, ichitaro: bool, line_pt: f32, grows: bool, size_hp: u32| -> (f32, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.exact_line_grow_mode = ExactLineGrowMode::Proportional130;
            doc.page.line_pitch = Some(grid_emu);
            let line_emu = (line_pt * 12_700.0) as i64;
            let mk = |id: u32, text: &str| {
                let mut p = FlowParagraph {
                    id,
                    line: LineHeight::Exact(line_emu),
                    exact_line_grows: grows,
                    ..FlowParagraph::default()
                };
                p.mark.size = size_hp;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                let mut r = FlowRun { kind: FlowRunKind::Text(text.into()), ..FlowRun::default() };
                r.style.size = size_hp;
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                p.runs.push(r);
                p
            };
            doc.body = vec![Block::Paragraph(mk(1, "一行目")), Block::Paragraph(mk(2, "二行目"))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<f32> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { y, .. } = it
                    && !ys.iter().any(|b| (b - y).abs() < 0.05)
                {
                    ys.push(*y);
                }
            }
            ys.sort_by(f32::total_cmp);
            (ys[0] - pages.pages[0].text_area[1], ys[1] - ys[0])
        })
    };
    // 1.0x (no 0x20): 12.0 pt -> 15.60 pt; baseline 0.88 * 15.60 = 13.73 pt.
    let (y0, dy) = run_case(&mut s, true, grid_pt, true, 1200);
    assert!((y0 - 0.88 * 15.60).abs() <= 0.15, "1.0x y0={y0:.2}");
    assert!((dy - 15.60).abs() <= 0.15, "1.0x dy={dy:.2}");
    // 0.8x ratio: 12.0 pt -> 12.48 pt.
    let (_, dy_80) = run_case(&mut s, true, grid_pt * 0.8, true, 1200);
    assert!((dy_80 - 12.48).abs() <= 0.15, "0.8x dy={dy_80:.2}");
    // Fixed mm 14.28 pt (grows=false): feed stays 14.28 pt, baseline = 0.88 * 1.3 * size (copies d14/b16/d15).
    for sz in [1044u32, 1296, 1596] {
        let (fy0, fdy) = run_case(&mut s, true, 14.28, false, sz);
        let want_y0 = 0.88 * 1.3 * (sz as f32 / 100.0);
        assert!((fy0 - want_y0).abs() <= 0.15, "fixed sz={sz} y0={fy0:.2}, want {want_y0:.2}");
        assert!((fdy - 14.28).abs() <= 0.15, "fixed sz={sz} dy={fdy:.2}");
    }
    // Word ignores Proportional130 (feed stays exact grid_pt).
    let (_, word_dy) = run_case(&mut s, false, grid_pt, true, 1200);
    assert!((word_dy - grid_pt).abs() <= 0.15, "Word must ignore Proportional130: dy={word_dy:.2}");
}

fn ichitaro_table_border_thickness() {
    // K0290-table-border-thickness.md T1 (R1・R2・R3): in an Ichitaro document, table border thickness
    // (0.5 pt vs 3.0 pt) does not shift horizontal rule centres, cell text, or following body text,
    // and cell borders align on the exact row-boundary centre with `row.lines` (no 0.30 pt split).
    // Word (`exact_line_baseline_em = None`) keeps its border-thickness shifts unchanged.
    use ibis_doc_model::{BorderStyle, FlowBorder, FlowCell, FlowRow, FlowRowLine, FlowTable, Rgb, RowHeight};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let pitch_pt = 16.80f32;
    let pitch_emu = (pitch_pt * 12_700.0) as i64;
    let mark_hp = 1044u32;
    let run_case = |s: &mut Scenario, ichitaro: bool, border_pt: f32| -> (Vec<f32>, Vec<f32>, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let border = FlowBorder {
                width: (border_pt * 12_700.0).round() as i64,
                color: Rgb::BLACK,
                style: BorderStyle::Single,
                space: 0,
                art: None,
                auto: false,
                theme: None,
            };
            let mk_p = |id: u32, text: &str| {
                let mut p = FlowParagraph {
                    id,
                    line: LineHeight::Exact(pitch_emu),
                    ..FlowParagraph::default()
                };
                p.mark.size = mark_hp;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                let mut r = FlowRun { kind: FlowRunKind::Text(text.into()), ..FlowRun::default() };
                r.style.size = mark_hp;
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                p.runs.push(r);
                p
            };
            // 3 rows x 2 cols: left cell carries cell.borders[2], right cell uses row.lines on row 0 bottom
            // (reproducing the 458051 / 18-doc split-hline case).
            let mut rows = Vec::new();
            for r in 0..3u32 {
                let top = if r == 0 { Some(border) } else { None };
                let left_bot = Some(border);
                let right_bot = if r == 0 { None } else { Some(border) };
                let c0 = FlowCell {
                    id: 100 + r * 2,
                    blocks: vec![Block::Paragraph(mk_p(200 + r * 2, &format!("行{r}左")))],
                    borders: [top, Some(border), left_bot, Some(border)],
                    ..FlowCell::default()
                };
                let c1 = FlowCell {
                    id: 101 + r * 2,
                    blocks: vec![Block::Paragraph(mk_p(201 + r * 2, &format!("行{r}右")))],
                    borders: [top, Some(border), right_bot, Some(border)],
                    ..FlowCell::default()
                };
                let mut lines = Vec::new();
                if r == 0 {
                    // Partial horizontal rule on the bottom boundary of row 0, right half (5000..10000).
                    lines.push(FlowRowLine { x1: 5_000, y1: 10_000, x2: 10_000, y2: 10_000, border });
                }
                rows.push(FlowRow {
                    id: 50 + r,
                    cells: vec![c0, c1],
                    height: RowHeight::Exact(pitch_emu),
                    lines,
                    ..FlowRow::default()
                });
            }
            let table = FlowTable {
                id: 10,
                rows,
                columns: vec![2_000_000, 2_000_000],
                ..FlowTable::default()
            };
            doc.body = vec![Block::Table(table), Block::Paragraph(mk_p(300, "表直後本文"))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut hlines: Vec<f32> = Vec::new();
            let mut texts: Vec<f32> = Vec::new();
            let mut row0_bot_ys: Vec<f32> = Vec::new();
            let top_y = pages.pages[0].text_area[1];
            for it in &pages.pages[0].items {
                match it {
                    Item::Rect { y, w, h, .. } if *w > 50.0 && *h <= 6.0 => {
                        let cy = *y + *h / 2.0 - top_y;
                        hlines.push(cy);
                    }
                    Item::Stroke { x, y, x2, y2, .. } if (*y - *y2).abs() < 0.05 && (*x2 - *x).abs() > 50.0 => {
                        hlines.push(*y - top_y);
                    }
                    Item::Text { y, .. } => {
                        let ty = *y - top_y;
                        if !texts.iter().any(|b| (b - ty).abs() < 0.05) {
                            texts.push(ty);
                        }
                    }
                    _ => {}
                }
            }
            hlines.sort_by(f32::total_cmp);
            texts.sort_by(f32::total_cmp);
            // Collect distinct horizontal-rule centres around the row 0/1 boundary (~pitch_pt - lift).
            for &cy in &hlines {
                if (cy - (hlines[0] + pitch_pt)).abs() < 4.0 && !row0_bot_ys.iter().any(|b| (b - cy).abs() < 0.005) {
                    row0_bot_ys.push(cy);
                }
            }
            let max_split = if row0_bot_ys.len() >= 2 { row0_bot_ys.last().unwrap() - row0_bot_ys.first().unwrap() } else { 0.0 };
            let mut uniq_h: Vec<f32> = Vec::new();
            for &cy in &hlines {
                if !uniq_h.iter().any(|b| (b - cy).abs() < 0.05) {
                    uniq_h.push(cy);
                }
            }
            (uniq_h, texts, max_split)
        })
    };

    // 1 & 2: Ichitaro 0.5 pt vs 3.0 pt: rules, cell text, body text after table all invariant, and no cell.borders vs row.lines split.
    let (h_thin, t_thin, split_thin) = run_case(&mut s, true, 0.5);
    let (h_thick, t_thick, split_thick) = run_case(&mut s, true, 3.0);
    assert!(split_thin <= 0.01 && split_thick <= 0.01, "Ichitaro cell.borders vs row.lines split: thin={split_thin:.3}, thick={split_thick:.3}");
    assert_eq!(h_thin.len(), 4, "Ichitaro thin must have 4 unique hlines: {h_thin:?}");
    assert_eq!(h_thick.len(), 4, "Ichitaro thick must have 4 unique hlines: {h_thick:?}");
    for (k, (&a, &b)) in h_thin.iter().zip(&h_thick).enumerate() {
        assert!((a - b).abs() <= 0.05, "Ichitaro hline[{k}] shifted with thickness: thin={a:.2}, thick={b:.2}");
    }
    assert_eq!(t_thin.len(), 4, "Ichitaro must have 4 text lines (3 rows + body): {t_thin:?}");
    assert_eq!(t_thick.len(), 4);
    for (k, (&a, &b)) in t_thin.iter().zip(&t_thick).enumerate() {
        assert!((a - b).abs() <= 0.05, "Ichitaro text[{k}] shifted with thickness: thin={a:.2}, thick={b:.2}");
    }

    // 3: Word control: 0.5 pt -> 3.0 pt MUST still shift cell text and body text after the table.
    let (_, wt_thin, _) = run_case(&mut s, false, 0.5);
    let (_, wt_thick, _) = run_case(&mut s, false, 3.0);
    assert!(
        wt_thick[0] - wt_thin[0] >= 2.0 && wt_thick[3] - wt_thin[3] >= 2.0,
        "Word must preserve border-thickness shifts: thin={wt_thin:?}, thick={wt_thick:?}"
    );
}

fn gridmultiple_table_rows() {
    // K0290-gridmultiple-table-rows.md U1 (R2・R3・R4): in an Ichitaro `GridMultiple` table
    // (grid P = 14.76 pt, mark = 10.49 pt), `0xa2=[1,1]` (`CellAnchor::Bottom`) fixed-mm rows
    // (21.00 / clamped 14.76 / 30.00 pt) keep uniform grid lift `(P - mark)/2` and bottomward
    // baselines `lift_grid + 0.88 * (mark + (H - P).max(0))`, whereas `0xa2`-absent (`CellAnchor::Top`)
    // fixed-mm rows (20.98 pt `t21`/`noin1-2 r25`, 7.68 pt `t19`) keep normal baselines and shift
    // only their lower boundary by their own `ichitaro_cell_middle` (`edge_lift(k) = lifts[k-1]`).
    // Continuous and Word documents are unaffected.
    use ibis_doc_model::{BorderStyle, CellAnchor, ExactLineGrowMode, FlowBorder, FlowCell, FlowRow, FlowTable, Rgb, RowHeight};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let grid_pt = 14.76f32;
    let grid_emu = (grid_pt * 12_700.0).round() as i64;
    let mark_hp = 1049u32;
    let mark_pt = mark_hp as f32 / 100.0;
    let lift_grid = (grid_pt - mark_pt) / 2.0;
    let border = FlowBorder {
        width: (0.60f32 * 12_700.0).round() as i64,
        color: Rgb::BLACK,
        style: BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    };
    let run_case = |s: &mut Scenario, ichitaro: bool, mode: ExactLineGrowMode| -> (Vec<f32>, Vec<f32>) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.exact_line_grow_mode = mode;
            doc.page.line_pitch = Some(grid_emu);
            let spec: [(f32, bool, CellAnchor, &str); 8] = [
                (grid_pt, true, CellAnchor::Top, "標準零"),
                (21.00, false, CellAnchor::Bottom, "固定二十一"),
                (grid_pt, false, CellAnchor::Bottom, "クランプ済"),
                (30.00, false, CellAnchor::Bottom, "固定三十"),
                (20.98, false, CellAnchor::Top, "非属性大"),
                (grid_pt, true, CellAnchor::Top, "標準五"),
                (7.68, false, CellAnchor::Top, "非属性小"),
                (grid_pt, true, CellAnchor::Top, "標準七"),
            ];
            let mut rows = Vec::new();
            for (idx, (h_pt, grows, anchor, text)) in spec.iter().enumerate() {
                let h_emu = (*h_pt * 12_700.0).round() as i64;
                let mut p = FlowParagraph {
                    id: 200 + idx as u32,
                    line: LineHeight::Exact(h_emu),
                    exact_line_grows: *grows,
                    ..FlowParagraph::default()
                };
                p.mark.size = mark_hp;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                let mut r = FlowRun { kind: FlowRunKind::Text((*text).into()), ..FlowRun::default() };
                r.style.size = mark_hp;
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                p.runs.push(r);
                let cell = FlowCell {
                    id: 100 + idx as u32,
                    anchor: *anchor,
                    blocks: vec![Block::Paragraph(p)],
                    borders: [if idx == 0 { Some(border) } else { None }, Some(border), Some(border), Some(border)],
                    ..FlowCell::default()
                };
                rows.push(FlowRow {
                    id: 50 + idx as u32,
                    cells: vec![cell],
                    height: RowHeight::Exact(h_emu),
                    ..FlowRow::default()
                });
            }
            let table = FlowTable {
                id: 10,
                rows,
                columns: vec![4_000_000],
                ..FlowTable::default()
            };
            let mut after = FlowParagraph {
                id: 300,
                line: LineHeight::Exact(grid_emu),
                exact_line_grows: true,
                ..FlowParagraph::default()
            };
            after.mark.size = mark_hp;
            after.mark.east_asian_font = Some("ＭＳ 明朝".into());
            let mut ar = FlowRun { kind: FlowRunKind::Text("表後本文".into()), ..FlowRun::default() };
            ar.style.size = mark_hp;
            ar.style.east_asian_font = Some("ＭＳ 明朝".into());
            after.runs.push(ar);
            doc.body = vec![Block::Table(table), Block::Paragraph(after)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let top_y = pages.pages[0].text_area[1];
            let mut hlines: Vec<f32> = Vec::new();
            let mut texts: Vec<f32> = Vec::new();
            for it in &pages.pages[0].items {
                match it {
                    Item::Rect { y, w, h, .. } if *w > 50.0 && *h <= 4.0 => {
                        let cy = *y + *h / 2.0 - top_y;
                        if !hlines.iter().any(|b| (b - cy).abs() < 0.05) {
                            hlines.push(cy);
                        }
                    }
                    Item::Text { y, .. } => {
                        let ty = *y - top_y;
                        if !texts.iter().any(|b| (b - ty).abs() < 0.05) {
                            texts.push(ty);
                        }
                    }
                    _ => {}
                }
            }
            hlines.sort_by(f32::total_cmp);
            texts.sort_by(f32::total_cmp);
            (hlines, texts)
        })
    };

    // 1: GridMultiple:
    // - rows 0..3 (grid / Bottom 21.00 / Bottom 14.76 / Bottom 30.00): exact gaps & bottomward baselines.
    // - row 4 (Top 20.98, t21): upper rule unmoved, lower rule shifts up by (20.98 - 14.76)/2 = 3.11 pt
    //   -> gap 17.87 pt, next row 5 gap 17.87 pt; baseline stays normal `lift_grid + 0.88 * mark`.
    // - row 6 (Top 7.68, t19): upper rule unmoved, lower rule shifts down by lift_grid = 2.135 pt
    //   -> gap 9.815 pt, next row 7 gap 12.625 pt.
    let (gm_h, gm_t) = run_case(&mut s, true, ExactLineGrowMode::GridMultiple);
    assert_eq!(gm_h.len(), 9, "GridMultiple must have 9 horizontal rules: {gm_h:?}");
    assert_eq!(gm_t.len(), 9, "GridMultiple must have 8 row texts + 1 body text: {gm_t:?}");
    let t21_shift = (20.98 - grid_pt) / 2.0;
    let want_gaps = [
        grid_pt,
        21.00,
        grid_pt,
        30.00,
        20.98 - t21_shift,
        grid_pt + t21_shift,
        7.68 + lift_grid,
        grid_pt - lift_grid,
    ];
    for (k, &wg) in want_gaps.iter().enumerate() {
        let got_gap = gm_h[k + 1] - gm_h[k];
        assert!((got_gap - wg).abs() <= 0.10, "row {k} rule gap={got_gap:.2}, want {wg:.2} (h={gm_h:?})");
    }
    for (k, h_pt) in [(0usize, grid_pt), (1, 21.00), (2, grid_pt), (3, 30.00)] {
        let got_from_top = gm_t[k] - gm_h[k];
        let want_from_top = lift_grid + 0.88 * (mark_pt + (h_pt - grid_pt).max(0.0));
        assert!(
            (got_from_top - want_from_top).abs() <= 0.15,
            "row {k} Bottom baseline from top rule={got_from_top:.2}, want {want_from_top:.2}"
        );
    }
    // Row 4 (Top 20.98, t21/noin1-2 r25): normal baseline (NOT bottomward).
    let r4_from_top = gm_t[4] - gm_h[4];
    let want_r4 = lift_grid + 0.88 * mark_pt;
    assert!(
        (r4_from_top - want_r4).abs() <= 0.15,
        "row 4 Top 20.98 baseline from top rule={r4_from_top:.2}, want normal {want_r4:.2}"
    );

    // 2: Continuous control (K0290-table-rule-lifts.md R2, copy `h01`): interior boundaries now also
    // use upper-row `bot_lift` (row 0 gap stays `grid_pt`, no distortion from row 1), while
    // `CellAnchor::Bottom` does NOT activate GridMultiple bottomward baselines on row 1.
    let (ct_h, ct_t) = run_case(&mut s, true, ExactLineGrowMode::Continuous);
    assert_eq!(ct_h.len(), 9);
    assert_eq!(ct_t.len(), 9);
    assert!(
        ((ct_h[1] - ct_h[0]) - grid_pt).abs() <= 0.15,
        "Continuous row 0 gap must match grid_pt {grid_pt:.2} with upper-row boundary lift: got {:.2}",
        ct_h[1] - ct_h[0]
    );
    assert!(
        ((ct_t[1] - ct_h[1]) - want_r4).abs() <= 0.15,
        "Continuous row 1 must keep normal (non-bottomward) baseline: got {:.2}, want {want_r4:.2}",
        ct_t[1] - ct_h[1]
    );
    assert!(
        (gm_t[8] - ct_t[8]).abs() <= 0.10,
        "table total height must match between GridMultiple and Continuous: gm={:.2}, ct={:.2}",
        gm_t[8],
        ct_t[8]
    );

    // 3: Word control: Word ignores GridMultiple completely.
    let (w_gm_h, w_gm_t) = run_case(&mut s, false, ExactLineGrowMode::GridMultiple);
    let (w_ct_h, w_ct_t) = run_case(&mut s, false, ExactLineGrowMode::Continuous);
    assert_eq!(w_gm_h.len(), w_ct_h.len());
    for (a, b) in w_gm_h.iter().zip(&w_ct_h) {
        assert!((a - b).abs() <= 0.01, "Word rules must be unchanged: {a:.2} vs {b:.2}");
    }
    for (a, b) in w_gm_t.iter().zip(&w_ct_t) {
        assert!((a - b).abs() <= 0.01, "Word texts must be unchanged: {a:.2} vs {b:.2}");
    }
}

/// K0290 S1 (`tasks/doc/test-design/K0290-ichitaro-space-wrap.md` R1–R3): in an Ichitaro document,
/// half-width `' '` and paragraph-ending full-width `'\u{3000}'` wrap onto the next line as soon as
/// they exceed the line width instead of hanging past the right edge (copies `c06`, `s01..s05`),
/// and breaking before `' '` leaves the preceding character on line 1 while preserving the wrapped
/// spaces at the start of line 2 (and still respecting `no_line_end` kinsoku). Word documents keep
/// their existing trailing-space hanging behaviour unchanged.
fn ichitaro_space_wrap() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let size_hp = 1000u32; // 10.0 pt (half-width cell = 5.0 pt, full-width cell = 10.0 pt)
    let pitch_pt = 15.0f32;
    let pitch_emu = (pitch_pt * 12_700.0).round() as i64;
    let margin_emu = 720_000i64;
    // Line room = 100.0 pt (20 half-width cells / 10 full-width cells).
    let room_emu = (100.0f32 * 12_700.0).round() as i64;

    let layout_text = |s: &mut Scenario, ichitaro: bool, text: &str| -> (f32, Vec<(f32, f32, String)>) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.balance_single_double_byte_width = true;
            doc.page.size.width = margin_emu * 2 + room_emu;
            doc.page.left = margin_emu;
            doc.page.right = margin_emu;
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(0);
            doc.page.line_pitch = Some(pitch_emu);
            let make_p = |id: u32, t: &str| {
                let mut p = FlowParagraph {
                    id,
                    line: LineHeight::Exact(pitch_emu),
                    snap_to_grid: true,
                    kinsoku: true,
                    word_wrap: true,
                    ..FlowParagraph::default()
                };
                p.mark.size = size_hp;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                p.mark.font = Some("ＭＳ 明朝".into());
                let mut r = FlowRun { kind: FlowRunKind::Text(t.to_string()), ..FlowRun::default() };
                r.style.size = size_hp;
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                r.style.font = Some("ＭＳ 明朝".into());
                r.style.snap_to_grid = true;
                p.runs.push(r);
                p
            };
            doc.body = vec![Block::Paragraph(make_p(1, text)), Block::Paragraph(make_p(2, "後"))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            let mut texts: Vec<(f32, f32, String)> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { x, y, text, .. } = it {
                    texts.push((*x - left_x, *y, text.to_string()));
                }
            }
            (left_x, texts)
        })
    };

    let marker_y = |items: &[(f32, f32, String)]| -> f32 {
        items.iter().find(|(_, _, t)| t.contains('後')).expect("marker paragraph").1
    };

    // 1. Ichitaro: 20 half-width spaces fit in 1 line; 21 half-width spaces wrap to 2 lines (c06 vs s01).
    let (_, fit_items) = layout_text(&mut s, true, &" ".repeat(20));
    let (_, over_sp_items) = layout_text(&mut s, true, &" ".repeat(21));
    let y_fit = marker_y(&fit_items);
    let y_over_sp = marker_y(&over_sp_items);
    assert!(
        ((y_over_sp - y_fit) - pitch_pt).abs() <= 0.15,
        "Ichitaro 21 half-spaces must wrap to 2 lines (+{pitch_pt:.2} pt), got dy={:.2}",
        y_over_sp - y_fit
    );

    // 2. Ichitaro: 11 full-width spaces wrap to 2 lines (s03).
    let (_, over_fw_items) = layout_text(&mut s, true, &"\u{3000}".repeat(11));
    let y_over_fw = marker_y(&over_fw_items);
    assert!(
        ((y_over_fw - y_fit) - pitch_pt).abs() <= 0.15,
        "Ichitaro 11 full-width spaces must wrap to 2 lines (+{pitch_pt:.2} pt), got dy={:.2}",
        y_over_fw - y_fit
    );

    // 3. Ichitaro: 10 full-width chars + 3 trailing half-width spaces wrap to 2 lines (s04).
    let (_, trail_items) = layout_text(&mut s, true, &format!("{}{}", "あ".repeat(10), " ".repeat(3)));
    let y_trail = marker_y(&trail_items);
    assert!(
        ((y_trail - y_fit) - pitch_pt).abs() <= 0.15,
        "Ichitaro text + 3 trailing spaces must wrap to 2 lines (+{pitch_pt:.2} pt), got dy={:.2}",
        y_trail - y_fit
    );

    // 4. Ichitaro: mid-paragraph spaces keep '印' on line 1 and wrap excess spaces onto line 2 before 'A' (s05 / mhlw y-5).
    // 14 half-spaces (70 pt) + '印' (10 pt) = 80 pt -> 4 half-spaces fit on line 1 (20 pt); 3 half-spaces (15 pt) wrap to line 2 before 'A'.
    let mid = format!("{}印{}A", " ".repeat(14), " ".repeat(7));
    let (_, mid_items) = layout_text(&mut s, true, &mid);
    let seal = mid_items.iter().find(|(_, _, t)| t.contains('印')).expect("印 item");
    let letter_a = mid_items.iter().find(|(_, _, t)| t.contains('A')).expect("A item");
    assert!(
        ((letter_a.1 - seal.1) - pitch_pt).abs() <= 0.15,
        "Ichitaro mid-paragraph spaces must keep 印 on line 1 and place A on line 2: seal={seal:?}, A={letter_a:?}"
    );
    let seal_x = seal.0 + seal.2.chars().take_while(|&ch| ch == ' ').count() as f32 * 5.0;
    let letter_a_x = letter_a.0 + letter_a.2.chars().take_while(|&ch| ch == ' ').count() as f32 * 5.0;
    assert!(
        (seal_x - 70.0).abs() <= 0.5,
        "印 must stay at x≈70 pt on line 1 (not pulled to line 2): seal={seal:?} (eff_x={seal_x:.2})"
    );
    assert!(
        (letter_a_x - 15.0).abs() <= 0.5,
        "A must be shifted right by 3 wrapped half-spaces (≈15 pt) on line 2: A={letter_a:?} (eff_x={letter_a_x:.2})"
    );

    // 4b. Ichitaro: kinsoku `no_line_end` ('「') before overflowing spaces still moves '「' to line 2 (R2).
    let kinsoku_case = format!("{}「{}い", "あ".repeat(9), " ".repeat(3));
    let (_, kin_items) = layout_text(&mut s, true, &kinsoku_case);
    let open_br = kin_items.iter().find(|(_, _, t)| t.contains('「')).expect("「 item");
    let first_a = kin_items.iter().find(|(_, _, t)| t.contains('あ')).expect("あ item");
    assert!(
        ((open_br.1 - first_a.1) - pitch_pt).abs() <= 0.15,
        "kinsoku no_line_end '「' must move to line 2 with following spaces: first={first_a:?}, open={open_br:?}"
    );

    // 5. Word control: 21 half-width spaces and 11 full-width spaces hang on 1 line (Word unchanged, R3).
    let (_, w_fit) = layout_text(&mut s, false, &" ".repeat(20));
    let (_, w_sp) = layout_text(&mut s, false, &" ".repeat(21));
    let (_, w_fw) = layout_text(&mut s, false, &"\u{3000}".repeat(11));
    assert!(
        (marker_y(&w_sp) - marker_y(&w_fit)).abs() <= 0.05,
        "Word 21 half-spaces must hang on 1 line: dy={:.2}",
        marker_y(&w_sp) - marker_y(&w_fit)
    );
    assert!(
        (marker_y(&w_fw) - marker_y(&w_fit)).abs() <= 0.05,
        "Word 11 full-width spaces must hang on 1 line: dy={:.2}",
        marker_y(&w_fw) - marker_y(&w_fit)
    );
}

fn ichitaro_punct_pair_kerning() {
    // K0290-punct-pair-kerning.md R16-T1 (R1・R2・R3):
    // 1) Ichitaro (`exact_line_baseline_em = Some(0.88)`) with `kern = Some(2)` and `char_space = 14_400 EMU`
    //    (+1.13 pt, `k06`) squeezes the first char of all 7 pairs (`「（`, `）（`, `）。`, `。）`, `、「`, `・（`, `）・`)
    //    by `em / 2` (so each pair's advance is `pitch - em / 2`, even on a short last line) while keeping
    //    Western `AV` (Times New Roman) unkerned (`k01`).
    // 2) Ichitaro with `kern = None` (`m3[1] = 3`, `k02`/`k05`) keeps all 7 pairs at full `pitch`.
    // 3) Word (`exact_line_baseline_em = None`) with `kern = Some(2)` still kerns Western `AV`.
    use ibis_doc_model::{DocGridType, FlowAlign};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let measure = |s: &mut Scenario, ichitaro: bool, kern: Option<u32>, char_space: Option<i64>, text: &str, font: &str, marker: &str| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = false;
            doc.page.doc_grid_type = if char_space.is_some() { DocGridType::LinesAndChars } else { DocGridType::Lines };
            doc.page.char_space = char_space;
            doc.page.line_pitch = Some(212_400);
            let mut p = FlowParagraph {
                id: 1,
                align: FlowAlign::Justify,
                snap_to_grid: true,
                ..FlowParagraph::default()
            };
            let mut r = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
            r.style.size = 1048; // 10.48 pt (`k06`)
            r.style.east_asian_font = Some(font.into());
            r.style.font = Some(font.into());
            r.style.kern = kern;
            r.style.snap_to_grid = true;
            // Trailing marker run so we measure the exact start x after `text`.
            let mut m = r.clone();
            m.kind = FlowRunKind::Text(marker.into());
            p.runs = vec![r, m];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .find_map(|it| match it {
                    Item::Text { x, text, .. } if text.contains(marker) => Some(*x - left_x),
                    _ => None,
                })
                .expect("trailing marker")
        })
    };

    let em = 10.48_f32;
    let pitch = em + 14_400.0 / 12_700.0; // 11.6139 pt (`k06` alps_101)
    let pairs = ["「（", "）（", "）。", "。）", "、「", "・（", "）・"];

    // 1 & 2: All 7 pairs on a short line: Ichitaro kern=Some(2) -> 2*pitch - em/2; kern=None -> 2*pitch.
    for pair in pairs {
        let w_on = measure(&mut s, true, Some(2), Some(14_400), pair, "ＭＳ 明朝", "終");
        let w_off = measure(&mut s, true, None, Some(14_400), pair, "ＭＳ 明朝", "終");
        let exp_on = 2.0 * pitch - em / 2.0;
        let exp_off = 2.0 * pitch;
        assert!(
            (w_on - exp_on).abs() <= 0.15,
            "Ichitaro pair {pair} kern=Some(2): got {w_on:.2}, expected {exp_on:.2} (pitch-em/2)"
        );
        assert!(
            (w_off - exp_off).abs() <= 0.15,
            "Ichitaro pair {pair} kern=None: got {w_off:.2}, expected {exp_off:.2} (uncompressed)"
        );
    }

    // 3: Western `AV` in Times New Roman: Ichitaro must NOT kern even with kern=Some(2); Word MUST kern.
    let i_av_on = measure(&mut s, true, Some(2), None, "AV", "Times New Roman", "X");
    let i_av_off = measure(&mut s, true, None, None, "AV", "Times New Roman", "X");
    assert!(
        (i_av_on - i_av_off).abs() <= 0.01,
        "Ichitaro must suppress Western pair kerning on AV: on={i_av_on:.3}, off={i_av_off:.3}"
    );
    let w_av_on = measure(&mut s, false, Some(2), None, "AV", "Times New Roman", "X");
    let w_av_off = measure(&mut s, false, None, None, "AV", "Times New Roman", "X");
    assert!(
        w_av_on < w_av_off - 0.1,
        "Word must preserve Western pair kerning on AV: on={w_av_on:.3}, off={w_av_off:.3}"
    );
}

fn ichitaro_oikomi() {
    // K0290-ichitaro-oikomi.md R17-T1 (R2・R3):
    // 1) Squeeze ON (`overflow_punct=false, compress_punctuation=true`):
    //    - 1 interior `、` + overflowing `。`: both shrink by `over / 2` onto 1 line; `。` right edge overhangs by ~`over / 2`.
    //    - 2 interior `「` + overflowing `。`: both `「` shift left (inset) by `over / 3`, onto 1 line (`o01b`).
    //    - 2 interior `・` + overflowing `。`: `・` are untouched; `。` alone absorbs `over <= width/2` (`o01b`).
    //    - 2 interior `、` + overflowing normal kanji `漢`: must NOT squeeze; wraps to 2 lines (`o01` P4).
    //    - Overflow exceeding total capacity (0 interior puncts, `over = 10 pt > 5 pt`): pushes out to 2 lines (`o02`).
    // 2) Hang ON (`overflow_punct=true, compress_punctuation=false`): interior `、` untouched, `。` hangs (`o03 == o04`).
    // 3) Word (`exact_line_baseline_em = None`, `compress_punctuation = true`): Word squeeze unchanged.
    use ibis_doc_model::{DocGridType, FlowAlign};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let pitch_pt = 15.0f32;
    let pitch_emu = (pitch_pt * 12_700.0).round() as i64;
    let margin_emu = 720_000i64;
    // Room = 103.0 pt (10 full-width 10 pt chars = 100 pt; 11th char overflows by 7.0 pt? No: room = 107.0 pt ->
    // 10 chars = 100 pt, 11th char = 110 pt -> over = 3.0 pt; and with room = 100.0 pt -> 11th char over = 10.0 pt!).
    let layout = |s: &mut Scenario, ichitaro: bool, overflow_punct: bool, compress_punct: bool, room_pt: f32, text: &str| -> Vec<(f32, f32, String)> {
        let room_emu = (room_pt * 12_700.0).round() as i64;
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = compress_punct;
            doc.page.size.width = margin_emu * 2 + room_emu;
            doc.page.left = margin_emu;
            doc.page.right = margin_emu;
            doc.page.doc_grid_type = DocGridType::LinesAndChars;
            doc.page.char_space = Some(0);
            doc.page.line_pitch = Some(pitch_emu);
            let make_p = |id: u32, t: &str| {
                let mut p = FlowParagraph {
                    id,
                    align: FlowAlign::Justify,
                    line: LineHeight::Exact(pitch_emu),
                    snap_to_grid: true,
                    kinsoku: true,
                    overflow_punct,
                    ..FlowParagraph::default()
                };
                p.direct.overflow_punct = (!overflow_punct).then_some(false);
                p.mark.size = 1000;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                p.mark.font = Some("ＭＳ 明朝".into());
                // Split into 1-char runs with distinct non-layout color tags so every character's exact x is observable.
                for (ci, ch) in t.chars().enumerate() {
                    let mut r = FlowRun { kind: FlowRunKind::Text(ch.to_string()), ..FlowRun::default() };
                    r.style.size = 1000;
                    r.style.east_asian_font = Some("ＭＳ 明朝".into());
                    r.style.font = Some("ＭＳ 明朝".into());
                    r.style.snap_to_grid = true;
                    r.style.color = ibis_doc_model::Rgb::from_rgb((ci as u8) & 1, 0, 0);
                    p.runs.push(r);
                }
                p
            };
            doc.body = vec![Block::Paragraph(make_p(1, text)), Block::Paragraph(make_p(2, "終"))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Text { x, y, text, .. } => Some((*x - left_x, *y, text.to_string())),
                    _ => None,
                })
                .collect()
        })
    };
    let line_count = |items: &[(f32, f32, String)]| -> usize {
        let y0 = items[0].1;
        let y_end = items.iter().find(|(_, _, t)| t.contains('終')).expect("終").1;
        ((y_end - y0) / pitch_pt).round() as usize
    };
    let find_x = |items: &[(f32, f32, String)], ch: char| -> f32 {
        items.iter().find(|(_, _, t)| t.contains(ch)).unwrap_or_else(|| panic!("missing {ch} in {items:?}")).0
    };

    // 1a. Squeeze ON, 1 interior `、` + overflowing `。` (11 chars = 110 pt in room 106 pt -> over = 4.0 pt, share = 2.0 pt each).
    let t_comma = "あああ、いいいいいい。";
    let sq_comma = layout(&mut s, true, false, true, 106.0, t_comma);
    assert_eq!(line_count(&sq_comma), 1, "1a must fit in 1 line by squeezing: {sq_comma:?}");
    let x_after_comma = find_x(&sq_comma, 'い');
    assert!((x_after_comma - 38.0).abs() <= 0.25, "1a `、` must shrink by 2.0 pt (い at x≈38): got {x_after_comma:.2}");
    let x_period = find_x(&sq_comma, '。');
    assert!((x_period - 98.0).abs() <= 0.25, "1a `。` must sit at x≈98 (right edge 108 = room+2): got {x_period:.2}");

    // 1b. Squeeze ON, 2 interior `「` + overflowing `。` (over = 6.0 pt in room 104 pt -> share = 2.0 pt each, `「` left inset -2.0).
    let t_open = "ああ「いい「うううう。";
    let sq_open = layout(&mut s, true, false, true, 104.0, t_open);
    assert_eq!(line_count(&sq_open), 1, "1b must fit in 1 line by squeezing `「` insets: {sq_open:?}");
    let x_u = find_x(&sq_open, 'う');
    assert!((x_u - 56.0).abs() <= 0.3, "1b two `「` must each shrink by 2.0 pt (う at x≈56): got {x_u:.2}");

    // 1c. Squeeze ON, 2 interior `・` + overflowing `。` (over = 4.0 pt in room 106 pt -> `・` untouched, `。` absorbs 4.0 pt).
    let t_dot = "ああ・いい・うううう。";
    let sq_dot = layout(&mut s, true, false, true, 106.0, t_dot);
    assert_eq!(line_count(&sq_dot), 1, "1c `。` alone absorbs 4.0 pt <= 5.0 pt: {sq_dot:?}");
    let x_u_dot = find_x(&sq_dot, 'う');
    assert!((x_u_dot - 60.0).abs() <= 0.25, "1c `・` must NOT be squeezed (う stays at x≈60): got {x_u_dot:.2}");

    // 1d. Squeeze ON, 2 interior `、` + overflowing NORMAL kanji `漢` (over = 2.0 pt in room 108 pt -> must NOT squeeze, 2 lines).
    let t_norm = "ああ、いい、うううう漢";
    let sq_norm = layout(&mut s, true, false, true, 108.0, t_norm);
    assert_eq!(line_count(&sq_norm), 2, "1d normal kanji must NOT trigger Ichitaro oikomi: {sq_norm:?}");

    // 1e. Squeeze ON, 0 interior puncts + overflowing `。` by 8.0 pt (> 5.0 pt cap, room 102 pt -> push-out to 2 lines).
    let t_over = "ああああああああああ。";
    let sq_over = layout(&mut s, true, false, true, 102.0, t_over);
    assert_eq!(line_count(&sq_over), 2, "1e over > total cap must push out to 2 lines: {sq_over:?}");

    // 1f. Squeeze ON with positive char_space and pair-kerned `）「` at line end (`1242587_022`):
    //     `）` already has width `em/2 + char_space`; trailing `char_space` is dropped so interior `（` absorbs `em/2`.
    let layout_cs = |s: &mut Scenario, text: &str, room_pt: f32| -> Vec<(f32, f32, String)> {
        let room_emu = (room_pt * 12_700.0).round() as i64;
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            doc.compress_punctuation = true;
            doc.page.size.width = margin_emu * 2 + room_emu;
            doc.page.left = margin_emu;
            doc.page.right = margin_emu;
            doc.page.doc_grid_type = DocGridType::LinesAndChars;
            doc.page.char_space = Some(1_778); // +0.14 pt (`1242587_022`)
            doc.page.line_pitch = Some(pitch_emu);
            let mut p = FlowParagraph {
                id: 1,
                align: FlowAlign::Justify,
                line: LineHeight::Exact(pitch_emu),
                snap_to_grid: true,
                kinsoku: true,
                overflow_punct: false,
                ..FlowParagraph::default()
            };
            p.direct.overflow_punct = Some(false);
            p.mark.size = 1000;
            p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            p.mark.font = Some("ＭＳ 明朝".into());
            let mut r = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
            r.style.size = 1000;
            r.style.east_asian_font = Some("ＭＳ 明朝".into());
            r.style.font = Some("ＭＳ 明朝".into());
            r.style.kern = Some(2);
            r.style.snap_to_grid = true;
            p.runs.push(r);
            let mut p2 = p.clone();
            p2.id = 2;
            p2.runs = vec![FlowRun { kind: FlowRunKind::Text("終".into()), style: p.runs[0].style.clone(), ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p), Block::Paragraph(p2)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Text { x, y, text, .. } => Some((*x - left_x, *y, text.to_string())),
                    _ => None,
                })
                .collect()
        })
    };
    // 10 cells * 10.14 pt = 101.4 pt room; 11th char `）` is pair-kerned before `「` (width 5.14 pt).
    let sq_pair = layout_cs(&mut s, "あああああ（いいいい）「う", 101.4);
    assert_eq!(line_count(&sq_pair), 2, "1f `）` must stay on line 1 (only `「う` on line 2): {sq_pair:?}");
    let y0_pair = sq_pair[0].1;
    assert!(
        sq_pair.iter().any(|(_, y, t)| (*y - y0_pair).abs() <= 0.2 && t.contains('）')),
        "1f `）` must be squeezed onto line 1: {sq_pair:?}"
    );

    // 2. Hang ON (`overflow_punct=true, compress_punctuation=false`): interior `、` untouched, `。` hangs on 1 line.
    let hang_comma = layout(&mut s, true, true, false, 106.0, t_comma);
    assert_eq!(line_count(&hang_comma), 1, "2 hanging mode must fit in 1 line: {hang_comma:?}");
    let x_after_comma_hang = find_x(&hang_comma, 'い');
    assert!((x_after_comma_hang - 40.0).abs() <= 0.25, "2 hanging mode must NOT squeeze `、` (い at x≈40): got {x_after_comma_hang:.2}");

    // 3. Word control (`ichitaros()==false`, `compress_punctuation=true`): Word still squeezes normal kanji `漢` on 1 line.
    let word_norm = layout(&mut s, false, true, true, 108.0, t_norm);
    assert_eq!(line_count(&word_norm), 1, "3 Word compress_punctuation must stay unchanged: {word_norm:?}");
}

fn ichitaro_halfwidth_brackets() {
    // K0290-halfwidth-brackets.md R18-T1 (R2・R3):
    // 1) Ichitaro + `kern = Some(1)` (`0x1007 m3[1] = 1`):
    //    - Solo opening bracket (including at line start `k03`): left-shifted by `em/2`, width `em/2`.
    //    - Solo closing bracket: width `em/2`, no left shift.
    //    - Solo middle dot `・`: left-shifted by `em/4`, width `em/2` (`o07`).
    //    - Solo stops `、` `。`: full `em` width (`o07`).
    //    - All 7 pairs from `k03`: `「（` 6.0, `）（` 0.0, `）。` 6.0, `。）` 6.0, `、「` 6.0, `・（` 3.0, `）・` 3.0 (at em=12pt).
    // 2) Ichitaro + `kern = Some(2)` (default) and Word (`exact_line_baseline_em = None`, `kern = Some(1)`):
    //    solo brackets and `・` stay full `em` width.
    use ibis_doc_model::{DocGridType, FlowAlign, Rgb};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let em = 12.0_f32;
    let layout_xs = |s: &mut Scenario, ichitaro: bool, kern: Option<u32>, text: &str| -> Vec<(char, f32)> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = false;
            doc.page.doc_grid_type = DocGridType::LinesAndChars;
            doc.page.char_space = Some(0);
            doc.page.line_pitch = Some(228_600);
            let mut p = FlowParagraph { id: 1, align: FlowAlign::Justify, snap_to_grid: true, ..FlowParagraph::default() };
            p.mark.size = 1200;
            for (ci, ch) in text.chars().enumerate() {
                let mut r = FlowRun { kind: FlowRunKind::Text(ch.to_string()), ..FlowRun::default() };
                r.style.size = 1200; // 12.0 pt (`k03`, `o07`)
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                r.style.font = Some("ＭＳ 明朝".into());
                r.style.kern = kern;
                r.style.snap_to_grid = true;
                r.style.color = Rgb::from_rgb((ci as u8) & 1, 0, 0);
                p.runs.push(r);
            }
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Text { x, text, offsets, .. } => {
                        text.chars().next().map(|ch| (ch, *x + offsets.first().copied().unwrap_or(0.0) - left_x))
                    }
                    _ => None,
                })
                .collect()
        })
    };

    // 1a. Line-start opening bracket (`k03` `（あ`): `（` shifted left by `-em/2 = -6.0`, `あ` at `6.0`.
    let ls = layout_xs(&mut s, true, Some(1), "（あ");
    assert!((ls[0].1 - (-6.0)).abs() <= 0.15, "line-start `（` must shift left by -6.0: {ls:?}");
    assert!((ls[1].1 - 6.0).abs() <= 0.15, "char after line-start `（` must sit at 6.0: {ls:?}");

    // 1b. Solo punctuation (`o07`): `あ「い）う、え。お・か`
    let solo = layout_xs(&mut s, true, Some(1), "あ「い）う、え。お・か");
    let dxs: Vec<f32> = solo.windows(2).map(|w| w[1].1 - w[0].1).collect();
    let exp_solo = [6.0, 12.0, 12.0, 6.0, 12.0, 12.0, 12.0, 12.0, 9.0, 9.0];
    for (idx, (&got, &exp)) in dxs.iter().zip(&exp_solo).enumerate() {
        assert!((got - exp).abs() <= 0.15, "solo idx={idx} ({}->{}): got {got:.2}, exp {exp:.2}", solo[idx].0, solo[idx + 1].0);
    }

    // 1c. All 7 pairs from `k03`: `「（`, `）（`, `）。`, `。）`, `、「`, `・（`, `）・`
    for (pair, exp_dx) in [
        ("「（", 6.0),
        ("）（", 0.0),
        ("）。", 6.0),
        ("。）", 6.0),
        ("、「", 6.0),
        ("・（", 3.0),
        ("）・", 3.0),
    ] {
        let xs = layout_xs(&mut s, true, Some(1), &format!("あ{pair}い"));
        let dx = xs[2].1 - xs[1].1;
        assert!((dx - exp_dx).abs() <= 0.15, "k03 pair {pair}: got {dx:.2}, exp {exp_dx:.2} ({xs:?})");
    }

    // 2. Non-regression: Ichitaro `kern = Some(2)` and Word (`ichitaro=false, kern = Some(1)`) keep solo brackets full em.
    for (ichitaro, kern, label) in [(true, Some(2), "Ichitaro kern=2"), (false, Some(1), "Word kern=1")] {
        let xs = layout_xs(&mut s, ichitaro, kern, "あ「い）う・え");
        for w in xs.windows(2) {
            let dx = w[1].1 - w[0].1;
            assert!((dx - em).abs() <= 0.15, "{label} solo must stay {em:.1}: {}->{} got {dx:.2}", w[0].0, w[1].0);
        }
    }
}

fn ichitaro_offgrid_straddle() {
    // K0290-offgrid-straddle.md R19-T1 (R1・R2・R3):
    // Ichitaro body paragraph with `p.snap_to_grid = true` and run `r.style.snap_to_grid = false`
    // (`prop 20` off-grid run, outside table cells) straddles `room` when `x < room < x + w`,
    // squeezing interior punctuation (`start..i`, excluding `i` itself) when `compress_punctuation`
    // is ON and capacity covers `over`, and hanging a trailing stop after the straddling char.
    use ibis_doc_model::{DocGridType, FlowAlign, FlowCell, FlowRow, FlowTable, Rgb};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);

    let layout = |s: &mut Scenario,
                  ichitaro: bool,
                  p_snap: bool,
                  r_snap: bool,
                  in_table: bool,
                  overflow_punct: bool,
                  compress_punct: bool,
                  room_pt: f32,
                  text: &str|
     -> Vec<(char, f32, f32)> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = compress_punct;
            doc.page.doc_grid_type = DocGridType::LinesAndChars;
            doc.page.char_space = None;
            doc.page.line_pitch = Some(228_600);
            let margin = 900_000_i64;
            doc.page.left = margin;
            doc.page.right = margin;
            let room_emu = (room_pt as f64 * 12_700.0).round() as i64;
            doc.page.size.width = margin * 2 + room_emu;
            let mut p = FlowParagraph {
                id: 1,
                align: FlowAlign::Justify,
                snap_to_grid: p_snap,
                overflow_punct,
                ..FlowParagraph::default()
            };
            p.mark.size = 1200;
            for (ci, ch) in text.chars().enumerate() {
                let mut r = FlowRun { kind: FlowRunKind::Text(ch.to_string()), ..FlowRun::default() };
                r.style.size = 1200; // 12.0 pt
                r.style.east_asian_font = Some("ＭＳ 明朝".into());
                r.style.font = Some("ＭＳ 明朝".into());
                r.style.snap_to_grid = r_snap;
                r.style.color = Rgb::from_rgb((ci as u8) & 1, 0, 0);
                p.runs.push(r);
            }
            if in_table {
                let cell = FlowCell { id: 3, blocks: vec![Block::Paragraph(p)], ..FlowCell::default() };
                let row = FlowRow { id: 4, cells: vec![cell], ..FlowRow::default() };
                let table = FlowTable { id: 2, columns: vec![room_emu], rows: vec![row], ..FlowTable::default() };
                doc.body = vec![Block::Table(table)];
            } else {
                doc.body = vec![Block::Paragraph(p)];
            }
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Text { x, y, text, offsets, .. } => {
                        text.chars().next().map(|ch| (ch, *x + offsets.first().copied().unwrap_or(0.0) - left_x, *y))
                    }
                    _ => None,
                })
                .collect()
        })
    };
    let line_count = |items: &[(char, f32, f32)]| -> usize {
        let mut ys: Vec<f32> = Vec::new();
        for &(_, _, y) in items {
            if !ys.iter().any(|&py| (py - y).abs() <= 0.5) {
                ys.push(y);
            }
        }
        ys.len()
    };

    // 1. Punct-free 38 chars (`r01` vs `r02`):
    //    37 chars = 444.0 pt. With room = 445.0 pt (+1.0 pt left), 38th char straddles onto 1 line;
    //    with room = 443.6 pt (-0.4 pt), 37th char straddles and 38th wraps to line 2.
    let s38: String = "あ".repeat(38);
    let r01 = layout(&mut s, true, true, false, false, true, true, 445.0, &s38);
    assert_eq!(line_count(&r01), 1, "r01: 38th char starting at 444 < 445 must straddle on 1 line: len={}", r01.len());
    assert!((r01[37].1 - 444.0).abs() <= 0.2, "r01: 38th char x={:.2}", r01[37].1);
    let r02 = layout(&mut s, true, true, false, false, true, true, 443.6, &s38);
    assert_eq!(line_count(&r02), 2, "r02: 38th char starting at 444 >= 443.6 must wrap to line 2");

    // 2. Interior `、` squeeze (`o05` / `o06` / `r04`):
    //    38 chars with 1 interior `、` (`o05`: room=453.5, over=2.5 <= 6.0 -> squeezed so 38th ends at 453.5;
    //    `o06`: room=449.3, over=6.7 > 6.0 -> unsqueezed straddle, 38th starts at 444.0;
    //    `r04`: compress_punctuation=false -> unsqueezed straddle, 38th starts at 444.0).
    let s38_comma = format!("ああ、{}", "あ".repeat(35));
    let o05 = layout(&mut s, true, true, false, false, true, true, 453.5, &s38_comma);
    assert_eq!(line_count(&o05), 1, "o05: 38 chars with interior `、` must fit on 1 line");
    assert!((o05[37].1 + 12.0 - 453.5).abs() <= 0.25, "o05: 38th right edge must hit room 453.5, got {:.2}", o05[37].1 + 12.0);
    assert!((o05[3].1 - o05[2].1 - 9.5).abs() <= 0.25, "o05: interior `、` must squeeze to ~9.5, got {:.2}", o05[3].1 - o05[2].1);

    let o06 = layout(&mut s, true, true, false, false, true, true, 449.3, &s38_comma);
    assert_eq!(line_count(&o06), 1, "o06: over capacity still straddles on 1 line");
    assert!((o06[3].1 - o06[2].1 - 12.0).abs() <= 0.2, "o06: over capacity must NOT squeeze `、`, got {:.2}", o06[3].1 - o06[2].1);
    assert!((o06[37].1 - 444.0).abs() <= 0.2, "o06: 38th char unsqueezed at 444.0, got {:.2}", o06[37].1);

    let r04 = layout(&mut s, true, true, false, false, true, false, 453.5, &s38_comma);
    assert_eq!(line_count(&r04), 1, "r04: compress_punctuation=false still straddles on 1 line");
    assert!((r04[3].1 - r04[2].1 - 12.0).abs() <= 0.2, "r04: compress_punctuation=false must NOT squeeze `、`, got {:.2}", r04[3].1 - r04[2].1);

    // 3. Straddling char itself is `、` (`r03 p2`: room=439.3, 36 chars = 432.0, 37th is `、` + 38th `次`):
    //    `、` itself must NOT be squeezed and preceding 36 chars must NOT be justify-stretched.
    let s_r03_p2 = format!("{}、次", "あ".repeat(36));
    let r03 = layout(&mut s, true, true, false, false, true, true, 439.3, &s_r03_p2);
    assert_eq!(line_count(&r03), 2, "r03 p2: 37th `、` straddles, 38th `次` wraps");
    assert!((r03[36].1 - 432.0).abs() <= 0.2, "r03 p2: straddling `、` must stay at 432.0 (not stretched), got {:.2}", r03[36].1);
    assert!((r03[37].2 - r03[36].2).abs() > 1.0, "r03 p2: 38th `次` must be on line 2");

    // 4. Straddle + hanging stop (`alps_203` line 2: 38th `す` straddles, 39th `。` hangs):
    let s_alps203 = format!("{}す。", "あ".repeat(37));
    let a203 = layout(&mut s, true, true, false, false, true, true, 453.5, &s_alps203);
    assert_eq!(line_count(&a203), 1, "alps_203: 38th `す` straddles and 39th `。` hangs on 1 line");
    assert!((a203[37].1 - 444.0).abs() <= 0.2, "alps_203: `す` at 444.0, got {:.2}", a203[37].1);
    assert!((a203[38].1 - 456.0).abs() <= 0.2, "alps_203: `。` hangs at 456.0, got {:.2}", a203[38].1);

    // 5. Non-target guards: on-grid run (`r_snap=true`), LayoutBox (`p_snap=false`), table cell, and Word
    //    must wrap 38 chars at room=445.0 onto 2 lines.
    for (ichitaro, p_snap, r_snap, in_table, label) in [
        (true, true, true, false, "on-grid run"),
        (true, false, false, false, "LayoutBox p_snap=false"),
        (true, true, false, true, "table cell"),
        (false, true, false, false, "Word"),
    ] {
        let g = layout(&mut s, ichitaro, p_snap, r_snap, in_table, true, true, 445.0, &s38);
        assert_eq!(line_count(&g), 2, "guard {label}: must NOT off-grid straddle 38 chars in 445.0 pt");
    }

    // 6. Hanging priority (`o03 == o04`): on-grid run with BOTH `overflow_punct=true` and `compress_punctuation=true`
    //    must hang `。` without squeezing interior `、`.
    let s_o03 = format!("ああ、{}。", "あ".repeat(7)); // 10 chars = 120.0 pt + `。`
    let o03 = layout(&mut s, true, true, true, false, true, true, 120.0, &s_o03);
    let o04 = layout(&mut s, true, true, true, false, true, false, 120.0, &s_o03);
    assert_eq!(line_count(&o03), 1, "o03: `。` must hang on 1 line");
    assert!((o03[3].1 - o03[2].1 - 12.0).abs() <= 0.2, "o03: hanging takes priority, `、` unsqueezed: {:.2}", o03[3].1 - o03[2].1);
    assert!((o03[10].1 - o04[10].1).abs() <= 0.05, "o03 == o04: {:.2} vs {:.2}", o03[10].1, o04[10].1);

    // 7. Off-grid hanging stop with interior `、` (`alps_201` line 7): hanging takes priority over squeeze (`、` stays 12.0, `。` hangs).
    let s_a201 = format!("ああ、{}。", "あ".repeat(34)); // 37 chars = 444.0 + `。` = 456.0 in room=453.5
    let a201 = layout(&mut s, true, true, false, false, true, true, 453.5, &s_a201);
    assert_eq!(line_count(&a201), 1, "alps_201: `。` must hang on 1 line");
    assert!((a201[3].1 - a201[2].1 - 12.0).abs() <= 0.2, "alps_201: interior `、` must stay unsqueezed: {:.2}", a201[3].1 - a201[2].1);

    // 8. Line with ASCII half-width chars (`r07` vs `orig_124`/`r08`): full-width `（）` straddles on 1 line,
    //    while ASCII `()` / `a`/`b` wraps the overflowing full-width char onto line 2.
    let s_r07 = format!("ああ（ああ）{}", "あ".repeat(32)); // 38 full-width = 456.0 in room=453.5
    let s_r08 = format!("ああ(ああ){}", "あ".repeat(33)); // 37 full + 2 half = 456.0 in room=453.5
    let r07 = layout(&mut s, true, true, false, false, true, false, 453.5, &s_r07);
    let r08 = layout(&mut s, true, true, false, false, true, false, 453.5, &s_r08);
    assert_eq!(line_count(&r07), 1, "r07: full-width `（）` line must straddle on 1 line");
    assert_eq!(line_count(&r08), 2, "r08: line containing ASCII `()` must NOT off-grid straddle");
}

/// K0290-footer-page-number.md R20-T1 (R2): Ichitaro footer bottom-margin clamp (`f02`/`f03`),
/// `first_page = 0` + `title_page = true` cover suppression (`f04`), single-page suppression (`f06`),
/// and Word non-regression (single-page footer drawn and unclamped).
fn ichitaro_footer_page_number() {
    use ibis_doc_model::{FlowAlign, FlowRunStyle};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    const EMU_PT: f32 = 12_700.0;
    const PAGE_H: i64 = 10_692_000; // 841.89 pt (A4)
    const MARGIN_B: i64 = 932_400;  // 25.90 mm = 73.42 pt (furo)
    const DIST_10MM: i64 = 360_000; // 10.00 mm = 28.35 pt (f02)
    const DIST_40MM: i64 = 1_440_000; // 40.00 mm = 113.39 pt > MARGIN_B (f03)

    let footer_block = || {
        let style = FlowRunStyle {
            size: 1080,
            font: Some("ＭＳ ゴシック".into()),
            east_asian_font: Some("ＭＳ ゴシック".into()),
            snap_to_grid: false,
            ..FlowRunStyle::default()
        };
        let mut p = FlowParagraph {
            id: 100,
            align: FlowAlign::Center,
            line: LineHeight::Exact(1080 * 127),
            snap_to_grid: false,
            ..FlowParagraph::default()
        };
        p.mark = style.clone();
        p.runs = vec![
            FlowRun { kind: FlowRunKind::Text("- ".into()), style: style.clone(), ..FlowRun::default() },
            FlowRun { kind: FlowRunKind::PageNumber, style: style.clone(), ..FlowRun::default() },
            FlowRun { kind: FlowRunKind::Text(" -".into()), style, ..FlowRun::default() },
        ];
        vec![Block::Paragraph(p)]
    };
    let body_pages = |two_pages: bool| {
        let mut p1 = FlowParagraph { id: 1, ..FlowParagraph::default() };
        p1.runs.push(FlowRun { kind: FlowRunKind::Text("本文1".into()), ..FlowRun::default() });
        if !two_pages {
            return vec![Block::Paragraph(p1)];
        }
        p1.runs.push(FlowRun { kind: FlowRunKind::PageBreak, ..FlowRun::default() });
        let mut p2 = FlowParagraph { id: 2, ..FlowParagraph::default() };
        p2.runs.push(FlowRun { kind: FlowRunKind::Text("本文2".into()), ..FlowRun::default() });
        vec![Block::Paragraph(p1), Block::Paragraph(p2)]
    };

    // Returns per-page (footer_text, footer_top_from_bottom_pt, body_top_y_pt)
    let run = |s: &mut Scenario, ichitaro: bool, two_pages: bool, dist: i64, first_page: u32, title_page: bool| -> Vec<(String, Option<f32>, Option<f32>)> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.size.height = PAGE_H;
            doc.page.bottom = MARGIN_B;
            doc.page.bottom_exact = true;
            doc.page.footer = dist;
            doc.page.first_page = first_page;
            doc.title_page = title_page;
            doc.footer = footer_block();
            doc.footer_first = Vec::new();
            doc.body = body_pages(two_pages);
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            pages.pages.iter().map(|pg| {
                let mut body_y = None;
                let mut ftr_text = String::new();
                let mut ftr_top: Option<f32> = None;
                for (idx, it) in pg.items.iter().enumerate() {
                    let is_hf = idx >= pg.hf_after_range.0 && idx < pg.hf_after_range.1;
                    if let Item::Line { y, .. } = it {
                        if is_hf {
                            ftr_top = Some(ftr_top.map_or(*y, |prev| prev.min(*y)));
                        } else if body_y.is_none() {
                            body_y = Some(*y);
                        }
                    }
                    if is_hf && let Item::Text { text, .. } = it {
                        ftr_text.push_str(text);
                    }
                }
                (ftr_text, ftr_top.map(|t| pg.height - t), body_y)
            }).collect()
        })
    };

    let mb_pt = MARGIN_B as f32 / EMU_PT;
    let d10_pt = DIST_10MM as f32 / EMU_PT;

    // 1. Ichitaro 2-page dist=10mm (unclamped): footer sits near dist + line_h (~39 pt from bottom).
    let r_10 = run(&mut s, true, true, DIST_10MM, 1, false);
    assert_eq!(r_10.len(), 2);
    assert_eq!(r_10[0].0, "- 1 -");
    assert_eq!(r_10[1].0, "- 2 -");
    let h_from_b_10 = r_10[0].1.expect("p1 footer top");
    assert!((h_from_b_10 - (d10_pt + 10.8)).abs() <= 0.5, "dist=10mm footer top from bottom: {h_from_b_10:.2}");

    // 2. Ichitaro 2-page dist=40mm > margin_bottom: clamped at page_h - margin_bottom (73.42 pt), body Y unchanged.
    let r_40 = run(&mut s, true, true, DIST_40MM, 1, false);
    assert_eq!(r_40[0].0, "- 1 -");
    let h_from_b_40 = r_40[0].1.expect("p1 clamped footer top");
    assert!((h_from_b_40 - mb_pt).abs() <= 0.2, "dist=40mm must clamp to margin_bottom={mb_pt:.2}, got {h_from_b_40:.2}");
    assert_eq!(r_40[0].2, r_10[0].2, "body top Y must not shift under clamped footer");

    // 3. Ichitaro start_page=0 + title_page=true: p1 hidden, p2 "- 1 -".
    let r_0 = run(&mut s, true, true, DIST_10MM, 0, true);
    assert_eq!(r_0[0].0, "", "p1 must hide footer when start_page=0");
    assert_eq!(r_0[1].0, "- 1 -", "p2 must print - 1 - when start_page=0");

    // 4. Ichitaro 1-page document: footer suppressed (`f06`).
    let r_1p = run(&mut s, true, false, DIST_10MM, 1, false);
    assert_eq!(r_1p.len(), 1);
    assert_eq!(r_1p[0].0, "", "1-page Ichitaro doc must suppress footer");

    // 5. Word non-regression: 1-page footer IS drawn, and dist=40mm is NOT clamped to margin_bottom.
    let w_1p = run(&mut s, false, false, DIST_40MM, 1, false);
    assert_eq!(w_1p[0].0, "- 1 -", "Word 1-page footer must still render");
    let w_from_b = w_1p[0].1.expect("Word footer top");
    assert!(w_from_b > mb_pt + 20.0, "Word footer must NOT clamp to margin_bottom: {w_from_b:.2} vs {mb_pt:.2}");
}

/// K0290-table-wrap-and-fw-digit-space.md R22B-T1 (R2・R3):
/// 1) Ichitaro `auto_space_letters` treats full-width digits `'０'..='９'` as Japanese on both sides
///    (`m３` / `３m` get `+0.25 em`, `m3` gets `0.0`; Word keeps `m３` at `0.0`).
/// 2) Word compat_mode >= 15 autospace squeeze (`flow_layout.rs` L8102) does not fire in Ichitaro
///    documents, while remaining intact in Word documents.
fn ichitaro_fw_digit_autospace() {
    use ibis_doc_model::FlowAlign;
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);

    // Part 1: Autospace between Western letter and full-width digit (`t04`: 10 pt -> +2.5 pt in Ichitaro, 0.0 in Word).
    let measure_after = |s: &mut Scenario, ichitaro: bool, text: &str| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let mut p = FlowParagraph {
                id: 1,
                auto_space_letters: true,
                auto_space_digits: true,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![
                FlowRun { kind: FlowRunKind::Text(text.to_string()), style: style.clone(), ..FlowRun::default() },
                FlowRun { kind: FlowRunKind::Text("。".into()), style, ..FlowRun::default() },
            ];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .find_map(|it| match it {
                    Item::Text { x, text, .. } if text.contains('。') => Some(*x - left_x),
                    _ => None,
                })
                .expect("marker")
        })
    };

    let i_m3fw = measure_after(&mut s, true, "m３");
    let i_3fwm = measure_after(&mut s, true, "３m");
    let i_m3hw = measure_after(&mut s, true, "m3");
    let w_m3fw = measure_after(&mut s, false, "m３");
    assert!(
        (i_m3fw - w_m3fw - 2.5).abs() <= 0.2,
        "Ichitaro `m３` must add +0.25 em (+2.5 pt) over Word: ichi={i_m3fw:.2}, word={w_m3fw:.2}"
    );
    assert!(
        (i_3fwm - i_m3fw).abs() <= 0.2,
        "Ichitaro `３m` must also add +0.25 em: `３m`={i_3fwm:.2} vs `m３`={i_m3fw:.2}"
    );
    assert!(
        (i_m3hw - 10.0).abs() <= 0.2,
        "Ichitaro `m3` (ASCII digit) must stay ~10.0 pt (no autospace), got {i_m3hw:.2}"
    );

    // Part 2: L8102 compat_mode >= 15 autospace squeeze guard:
    // `"あああma"` has natural width 10+10+10 + 2.5(auto_space) + 5+5 = 42.5 pt in room = 41.5 pt (over = 1.0 pt <= 1.25 pt).
    // Use `FlowAlign::Distribute` so both Word and Ichitaro bypass L7568 (`Justify`-only `justify_choice`) and reach L8102 directly.
    // Word compat >= 15 Distribute squeezes auto_space to fit 1 line; Ichitaro does NOT squeeze and wraps to 2 lines.
    let line_count_in_room = |s: &mut Scenario, ichitaro: bool| -> usize {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let margin = 720_000_i64;
            let room_emu = (41.5_f32 * 12_700.0).round() as i64;
            doc.page.left = margin;
            doc.page.right = margin;
            doc.page.size.width = margin * 2 + room_emu;
            let mut p = FlowParagraph {
                id: 1,
                align: FlowAlign::Distribute,
                auto_space_letters: true,
                auto_space_digits: true,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text("あああma".into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<f32> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { y, .. } = it
                    && !ys.iter().any(|&py| (py - *y).abs() <= 0.5)
                {
                    ys.push(*y);
                }
            }
            ys.len()
        })
    };
    assert_eq!(line_count_in_room(&mut s, true), 2, "Ichitaro must NOT squeeze auto_space via Word compat>=15 L8102");
    assert_eq!(line_count_in_room(&mut s, false), 1, "Word compat>=15 Justify must keep squeezing auto_space onto 1 line");
}

/// K0290 R23A-T1 (`tasks/doc/test-design/K0290-grid-added-scale.md` R1/R2):
/// In Ichitaro (`exact_line_baseline_em.is_some()`) on a character grid (`char_space > 0`),
/// `grid_added` scales by `(char_size / base_size) * (style.scale / 100.0)` for both CJK and
/// fixed-width half-width ASCII, while `snap_to_grid = false` stays at `grid_added = 0.0`.
/// In Word (`exact_line_baseline_em.is_none()`), `grid_added` remains flat `pt(char_space)`.
fn ichitaro_grid_added_scale() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let added_pt = 2.0_f32;
    let added_emu = (added_pt * 12_700.0).round() as i64;
    let step_of = |s: &mut Scenario, ichitaro: bool, text: &str, size_100: u32, scale: u32, run_snap: bool| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(added_emu);
            let mut p = FlowParagraph {
                id: 1,
                snap_to_grid: true,
                auto_space_letters: false,
                auto_space_digits: false,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000; // base = 10.0 pt
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = size_100;
            style.scale = scale;
            style.snap_to_grid = run_snap;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            let mut marker_style = ibis_doc_model::FlowRunStyle::default();
            marker_style.size = 1000;
            marker_style.east_asian_font = Some("ＭＳ 明朝".into());
            marker_style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![
                FlowRun { kind: FlowRunKind::Text(text.to_string()), style, ..FlowRun::default() },
                FlowRun { kind: FlowRunKind::Text("。".into()), style: marker_style, ..FlowRun::default() },
            ];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            let end_x = pages.pages[0]
                .items
                .iter()
                .find_map(|it| match it {
                    Item::Text { x, text, .. } if text.contains('。') => Some(*x - left_x),
                    _ => None,
                })
                .expect("marker");
            end_x / text.chars().count() as f32
        })
    };

    // Ichitaro: base = 10.0 pt, char_space = 2.0 pt
    let i_sz20 = step_of(&mut s, true, "あああ", 2000, 100, true);
    assert!((i_sz20 - 24.0).abs() <= 0.05, "Ichitaro sz=20pt scale=100% expected 24.0 pt, got {i_sz20:.2}");
    let i_sz5 = step_of(&mut s, true, "あああ", 500, 100, true);
    assert!((i_sz5 - 6.0).abs() <= 0.05, "Ichitaro sz=5pt scale=100% expected 6.0 pt, got {i_sz5:.2}");
    let i_w50_cjk = step_of(&mut s, true, "あああ", 1000, 50, true);
    assert!((i_w50_cjk - 6.0).abs() <= 0.05, "Ichitaro sz=10pt scale=50% CJK expected 6.0 pt, got {i_w50_cjk:.2}");
    let i_w50_ascii = step_of(&mut s, true, "aaaa", 1000, 50, true);
    assert!((i_w50_ascii - 3.0).abs() <= 0.05, "Ichitaro sz=10pt scale=50% ASCII expected 3.0 pt, got {i_w50_ascii:.2}");
    let i_w200 = step_of(&mut s, true, "あああ", 1000, 200, true);
    assert!((i_w200 - 24.0).abs() <= 0.05, "Ichitaro sz=10pt scale=200% expected 24.0 pt, got {i_w200:.2}");
    let i_offgrid = step_of(&mut s, true, "あああ", 2000, 100, false);
    assert!((i_offgrid - 20.0).abs() <= 0.05, "Ichitaro snap_to_grid=false expected 20.0 pt, got {i_offgrid:.2}");

    // Word non-regression: flat char_space = 2.0 pt regardless of size/scale
    let w_sz20 = step_of(&mut s, false, "あああ", 2000, 100, true);
    assert!((w_sz20 - 22.0).abs() <= 0.05, "Word sz=20pt scale=100% must stay flat 22.0 pt, got {w_sz20:.2}");
    let w_w50 = step_of(&mut s, false, "あああ", 1000, 50, true);
    assert!((w_w50 - 7.0).abs() <= 0.05, "Word sz=10pt scale=50% must stay flat 7.0 pt, got {w_w50:.2}");

    // R1-2: `ichitaro_oikomi_plan` `over_eff <= 0.0 && end_cs > 0.0` (trimming `end_cs` alone fits `。`
    // and does not prematurely block following `）` in `。）`).
    // Base 10 pt + char_space 2 pt -> each char 12 pt; 5 chars `"あ、ああい"` = 60 pt; `"。"` = 12 pt (glyph 10 pt, end_cs 2 pt);
    // in room = 70.5 pt: 60 + 12 = 72 > 70.5, but 60 + 10 = 70.0 <= 70.5 -> must stay on 1 line!
    // Also test `"（あ、ああい。）"` (pair-kerned `。` width 7 pt, glyph 5 pt, end_cs 2 pt) in room = 77.5 pt:
    // 6 chars `"（あ、ああい"` = 72 pt + `。` 7 = 79 > 77.5, glyph 72 + 5 = 77 <= 77.5, then `）` (glyph 10 pt) squeezed via `（`, `、`, `）` -> 1 line!
    let oikomi_lines = |s: &mut Scenario, text: &str, room_pt: f32| -> usize {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            doc.compress_punctuation = true;
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(added_emu);
            let margin = 720_000_i64;
            doc.page.left = margin;
            doc.page.right = margin;
            doc.page.size.width = margin * 2 + (room_pt * 12_700.0).round() as i64;
            let mut p = FlowParagraph {
                id: 1,
                snap_to_grid: true,
                kinsoku: true,
                overflow_punct: false,
                align: ibis_doc_model::FlowAlign::Justify,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.kern = Some(2);
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.to_string()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<f32> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { y, .. } = it
                    && !ys.iter().any(|&py| (py - *y).abs() <= 0.5)
                {
                    ys.push(*y);
                }
            }
            ys.len()
        })
    };
    assert_eq!(oikomi_lines(&mut s, "あ、ああい。", 70.5), 1, "R1-2: `。` fitting after end_cs trim must stay on 1 line");
    assert_eq!(oikomi_lines(&mut s, "（あ、ああい。）", 77.5), 1, "R1-2: `。）` after `。` end_cs trim must stay on 1 line");

    // R1-3: Ichitaro proportional MS font (`ＭＳ Ｐゴシック`) Bold must not widen advance over Regular (`m06_msp_bold`).
    let msp_step = |s: &mut Scenario, bold: bool| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            let mut p = FlowParagraph { id: 1, snap_to_grid: false, ..FlowParagraph::default() };
            p.mark.size = 1400;
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1400;
            style.bold = bold;
            style.east_asian_font = Some("ＭＳ Ｐゴシック".into());
            style.font = Some("ＭＳ Ｐゴシック".into());
            let mut marker_style = ibis_doc_model::FlowRunStyle::default();
            marker_style.size = 1000;
            marker_style.east_asian_font = Some("ＭＳ 明朝".into());
            marker_style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![
                FlowRun { kind: FlowRunKind::Text("現地調査".into()), style, ..FlowRun::default() },
                FlowRun { kind: FlowRunKind::Text("。".into()), style: marker_style, ..FlowRun::default() },
            ];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            pages.pages[0]
                .items
                .iter()
                .find_map(|it| match it {
                    Item::Text { x, text, .. } if text.contains('。') => Some((*x - left_x) / 4.0),
                    _ => None,
                })
                .expect("marker")
        })
    };
    let msp_reg = msp_step(&mut s, false);
    let msp_bold = msp_step(&mut s, true);
    assert!(
        (msp_bold - msp_reg).abs() <= 0.05,
        "R1-3: Ichitaro MS PGothic Bold ({msp_bold:.2}) must match Regular ({msp_reg:.2})"
    );
}

/// K0290 R23B-T1 (`tasks/doc/test-design/K0290-fit-text-scale.md` R1/R2):
/// In Ichitaro (`exact_line_baseline_em.is_some()`), `fit_text` (`REC 0x0 sub=7`) preserves `style.scale`
/// (`Item::Scaled { xscale }`) for both spreading (`goal >= total_scaled`) and tightening (`goal < total_scaled`),
/// distributing `(goal - total_scaled) / (n - 1)` as inter-character gap (copy `m03`).
/// In Word (`!ichitaros()`), `w:fitText` keeps ignoring `style.scale` and overwriting `squeeze`.
fn ichitaro_fit_text_scale() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    // Returns `(glyph_xscales, char_xs_from_left)` for a 4-char `"自由曲げ"` run with `size=10pt, scale=50%` fitted to `goal_pt`.
    let measure = |s: &mut Scenario, ichitaro: bool, goal_pt: f32| -> (Vec<f32>, Vec<f32>) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let mut p = FlowParagraph { id: 1, snap_to_grid: false, ..FlowParagraph::default() };
            p.mark.size = 1000;
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.scale = 50;
            style.fit_text = Some(((goal_pt * 20.0).round() as u32, 1));
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text("自由曲げ".into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let left_x = pages.pages[0].text_area[0];
            let mut xscales = Vec::new();
            let mut xs = Vec::new();
            for it in &pages.pages[0].items {
                match it {
                    Item::Scaled { x, xscale, .. } => {
                        xscales.push(*xscale);
                        xs.push(*x - left_x);
                    }
                    Item::Text { x, offsets, text, .. } if !text.trim().is_empty() => {
                        for off in offsets.iter() {
                            xscales.push(1.0);
                            xs.push(*x + *off - left_x);
                        }
                    }
                    _ => {}
                }
            }
            (xscales, xs)
        })
    };

    // Ichitaro spread: 4 chars * 5.0 pt = 20.0 pt fitted to 32.0 pt -> xscale = 0.5, step = 5.0 + 12.0/3 = 9.0 pt, last x = 27.0 pt (span_w = 32.0 pt)
    let (i_sp_sc, i_sp_xs) = measure(&mut s, true, 32.0);
    assert_eq!(i_sp_sc.len(), 4, "Ichitaro spread must emit 4 glyphs: {i_sp_sc:?}");
    assert!(i_sp_sc.iter().all(|&sc| (sc - 0.5).abs() <= 0.02), "Ichitaro spread must keep xscale=0.5, got {i_sp_sc:?}");
    assert!((i_sp_xs[1] - i_sp_xs[0] - 9.0).abs() <= 0.05 && (i_sp_xs[3] - 27.0).abs() <= 0.05, "Ichitaro spread step=9.0 / last_x=27.0, got {i_sp_xs:?}");

    // Ichitaro tighten: 4 chars * 5.0 pt = 20.0 pt fitted to 14.0 pt -> xscale = 0.5, step = 5.0 - 6.0/3 = 3.0 pt, last x = 9.0 pt (span_w = 14.0 pt)
    let (i_ti_sc, i_ti_xs) = measure(&mut s, true, 14.0);
    assert_eq!(i_ti_sc.len(), 4, "Ichitaro tighten must emit 4 glyphs: {i_ti_sc:?}");
    assert!(i_ti_sc.iter().all(|&sc| (sc - 0.5).abs() <= 0.02), "Ichitaro tighten must keep xscale=0.5, got {i_ti_sc:?}");
    assert!((i_ti_xs[1] - i_ti_xs[0] - 3.0).abs() <= 0.05 && (i_ti_xs[3] - 9.0).abs() <= 0.05, "Ichitaro tighten step=3.0 / last_x=9.0, got {i_ti_xs:?}");

    // Word non-regression: w:fitText ignores scale=50% (uses natural 40.0 pt -> goal=32.0 pt gives xscale = 32/40 = 0.80, NOT 0.50!)
    let (w_sc, _w_xs) = measure(&mut s, false, 32.0);
    assert!(w_sc.iter().all(|&sc| (sc - 0.8).abs() <= 0.02), "Word w:fitText must keep ignoring scale=50% (xscale=0.80), got {w_sc:?}");
}

/// K0290 R24-T1 (`tasks/doc/test-design/K0290-prop19-vertical-shift.md` R2):
/// In Ichitaro (`exact_line_baseline_em.is_some()`), `FlowRunStyle::raise` (`StyleSpan prop 19`) shifts
/// only the drawn glyph Y (`-raise / 2.0` pt) without growing line height or shifting subsequent lines,
/// both in non-Exact body paragraphs and in table cells (copies `v01..v03`).
/// In Word (`!ichitaros()`), non-Exact `w:position` (`raise`) continues to grow the line height.
fn ichitaro_raise_no_line_grow() {
    use ibis_doc_model::{FlowCell, FlowRow, FlowTable};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);

    // Measure `(target_y, next_line_y)` in a non-Exact body paragraph or a 2-row table.
    let measure_body = |s: &mut Scenario, ichitaro: bool, raise_hp: i32| -> (f32, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::Default;
            doc.page.line_pitch = None;
            let mk_p = |id: u32, text: &str, raise: i32| {
                let mut p = FlowParagraph { id, line: LineHeight::Auto(240), snap_to_grid: false, ..FlowParagraph::default() };
                p.mark.size = 1000;
                let mut style = ibis_doc_model::FlowRunStyle::default();
                style.size = 1000;
                style.raise = raise;
                style.east_asian_font = Some("ＭＳ 明朝".into());
                style.font = Some("ＭＳ 明朝".into());
                p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
                p
            };
            doc.body = vec![Block::Paragraph(mk_p(1, "対象", raise_hp)), Block::Paragraph(mk_p(2, "次行", 0))];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let y_of = |needle: &str| {
                pages.pages[0]
                    .items
                    .iter()
                    .find_map(|it| match it {
                        Item::Text { y, text, .. } if text.contains(needle) => Some(*y),
                        _ => None,
                    })
                    .expect(needle)
            };
            (y_of("対象"), y_of("次行"))
        })
    };

    let measure_table = |s: &mut Scenario, raise_hp: i32| -> (f32, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            let mk_row = |id: u32, text: &str, raise: i32| {
                let mut p = FlowParagraph { id, line: LineHeight::Auto(240), snap_to_grid: false, ..FlowParagraph::default() };
                p.mark.size = 1000;
                let mut style = ibis_doc_model::FlowRunStyle::default();
                style.size = 1000;
                style.raise = raise;
                style.east_asian_font = Some("ＭＳ 明朝".into());
                style.font = Some("ＭＳ 明朝".into());
                p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
                FlowRow {
                    id: id + 100,
                    cells: vec![FlowCell { id: id + 200, blocks: vec![Block::Paragraph(p)], ..FlowCell::default() }],
                    ..FlowRow::default()
                }
            };
            let table = FlowTable {
                id: 10,
                columns: vec![2_000_000],
                rows: vec![mk_row(1, "セル対象", raise_hp), mk_row(2, "次セル", 0)],
                ..FlowTable::default()
            };
            doc.body = vec![Block::Table(table)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let y_of = |needle: &str| {
                pages.pages[0]
                    .items
                    .iter()
                    .find_map(|it| match it {
                        Item::Text { y, text, .. } if text.contains(needle) => Some(*y),
                        _ => None,
                    })
                    .expect(needle)
            };
            (y_of("セル対象"), y_of("次セル"))
        })
    };

    // 1. Ichitaro body non-Exact: raise=+20 (-10 pt) & raise=-20 (+10 pt) shift text without moving next line.
    let (ib0, in0) = measure_body(&mut s, true, 0);
    let (ib_up, in_up) = measure_body(&mut s, true, 20);
    let (ib_dn, in_dn) = measure_body(&mut s, true, -20);
    assert!(((ib_up - ib0) - (-10.0)).abs() <= 0.05, "Ichitaro body raise=+20 must shift y by -10.0 pt, got {:.2}", ib_up - ib0);
    assert!(((ib_dn - ib0) - 10.0).abs() <= 0.05, "Ichitaro body raise=-20 must shift y by +10.0 pt, got {:.2}", ib_dn - ib0);
    assert!((in_up - in0).abs() <= 0.01, "Ichitaro body raise=+20 must NOT grow line height: next dy={:.2}", in_up - in0);
    assert!((in_dn - in0).abs() <= 0.01, "Ichitaro body raise=-20 must NOT grow line height: next dy={:.2}", in_dn - in0);

    // 2. Ichitaro table cell non-Exact: same pure Y shift, next row Y unchanged.
    let (tb0, tn0) = measure_table(&mut s, 0);
    let (tb_up, tn_up) = measure_table(&mut s, 20);
    let (tb_dn, tn_dn) = measure_table(&mut s, -20);
    assert!(((tb_up - tb0) - (-10.0)).abs() <= 0.05, "Ichitaro cell raise=+20 must shift y by -10.0 pt, got {:.2}", tb_up - tb0);
    assert!(((tb_dn - tb0) - 10.0).abs() <= 0.05, "Ichitaro cell raise=-20 must shift y by +10.0 pt, got {:.2}", tb_dn - tb0);
    assert!((tn_up - tn0).abs() <= 0.01, "Ichitaro cell raise=+20 must NOT move next row: dy={:.2}", tn_up - tn0);
    assert!((tn_dn - tn0).abs() <= 0.01, "Ichitaro cell raise=-20 must NOT move next row: dy={:.2}", tn_dn - tn0);

    // 3. Word non-regression: non-Exact raise=+20 MUST grow line height (above +10 pt, below clamped to 0 -> net ~+7.1 pt).
    let (_wb0, wn0) = measure_body(&mut s, false, 0);
    let (_wb_up, wn_up) = measure_body(&mut s, false, 20);
    assert!(
        (wn_up - wn0) >= 6.0,
        "Word non-Exact raise=+20 must keep growing line height: next dy={:.2}",
        wn_up - wn0
    );
}

/// K0290-para-0002-columns.md T2 (R3): when an Ichitaro paragraph carries a `0x0002` override
/// (`mark.snap_to_grid = false, mark.spacing = cs_override`), `flow_layout` uses `cs_override`
/// instead of the section's `char_space` for full-width (+1.0x), half-width fixed-width (+0.5x),
/// and Round 23A scaled characters, while normal Ichitaro paragraphs and Word documents keep
/// using the section's `char_space`.
fn ichitaro_para_char_space_override() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let sec_cs_emu = (2.0f32 * 12_700.0).round() as i64; // section char_space = +2.0 pt
    let ovr_cs_emu = (5.0f32 * 12_700.0).round() as i64; // override char_space = +5.0 pt

    let measure_step = |s: &mut Scenario, ichitaro: bool, override_cs: Option<i64>, text: &str, run_size: u32| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(sec_cs_emu);
            let mut p = FlowParagraph { id: 1, snap_to_grid: true, ..FlowParagraph::default() };
            p.mark.size = 1000;
            p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            p.mark.font = Some("ＭＳ 明朝".into());
            if let Some(cs) = override_cs {
                p.mark.snap_to_grid = false;
                p.mark.spacing = cs;
            }
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = run_size;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut xs = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { x, offsets, .. } = it {
                    for &dx in offsets.iter() {
                        xs.push(*x + dx);
                    }
                }
            }
            assert!(xs.len() >= 2, "expected >= 2 glyphs for {text:?}, got {xs:?}");
            xs[1] - xs[0]
        })
    };

    // 1. Ichitaro full-width 'ああ' (10 pt): normal uses +2.0 -> 12.0 pt; override uses +5.0 -> 15.0 pt.
    let i_norm_fw = measure_step(&mut s, true, None, "ああ", 1000);
    let i_ovr_fw = measure_step(&mut s, true, Some(ovr_cs_emu), "ああ", 1000);
    assert!((i_norm_fw - 12.0).abs() <= 0.15, "Ichitaro normal fw step={i_norm_fw:.2}, want 12.0");
    assert!((i_ovr_fw - 15.0).abs() <= 0.15, "Ichitaro override fw step={i_ovr_fw:.2}, want 15.0");

    // 2. Ichitaro half-width fixed-width 'AA' (10 pt -> 5.0 pt): override uses +5.0/2 = +2.5 -> 7.5 pt.
    let i_ovr_hw = measure_step(&mut s, true, Some(ovr_cs_emu), "AA", 1000);
    assert!((i_ovr_hw - 7.5).abs() <= 0.15, "Ichitaro override hw step={i_ovr_hw:.2}, want 7.5");

    // 3. Ichitaro scaled small full-width 'ああ' (5 pt vs 10 pt mark, Round 23A): 5.0 + 5.0 * 0.5 = 7.5 pt.
    let i_ovr_small = measure_step(&mut s, true, Some(ovr_cs_emu), "ああ", 500);
    assert!((i_ovr_small - 7.5).abs() <= 0.15, "Ichitaro override small fw step={i_ovr_small:.2}, want 7.5");

    // 4. Word non-regression: even if mark.snap_to_grid=false/spacing=+5pt, Word ignores it and keeps section +2.0 -> 12.0 pt.
    let w_ovr_fw = measure_step(&mut s, false, Some(ovr_cs_emu), "ああ", 1000);
    assert!((w_ovr_fw - 12.0).abs() <= 0.15, "Word must ignore mark override and keep 12.0 pt, got {w_ovr_fw:.2}");
}

/// K0290-compat15-wrap-and-0x30.md T2 (R1・R2):
/// (a) Ichitaro justified paragraph with `compress_punctuation = false` (ぶら下げ ON) does NOT
///     trigger Word compat-15 space shrinking (`justify_choice` L7620 / `justify_overflow_room` L8299),
///     so `"          (m 2)"` overflowing the cell wraps onto 2 lines, whereas Word compat-15 keeps 1 line.
/// (b) Ichitaro grid paragraph excludes a line-end character's positive `grid_added` during wrap check
///     (e.g. `+0.036 pt` overflow where the glyph fits within `room`), keeping 1 line, whereas Word wraps to 2 lines.
fn ichitaro_compat15_and_trailing_grid_added() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);

    // Part (a): Word compat-15 space shrinking leak check (saitama_11790 p16 row#11 pattern).
    // 10 half-width spaces (10 * 5.0 = 50 pt) + "(m" (10 pt) + " " (5 pt) + "2)" (10 pt) = 75.0 pt.
    // In a 73.5 pt line (overflow = 1.5 pt < space_shrink of 11 spaces):
    // - Word compat-15 shrinks ASCII spaces and keeps 1 line.
    // - Ichitaro (exact_line_baseline_em = Some(880), compress_punctuation = false) must NOT shrink and wraps to 2 lines.
    let line_count_a = |s: &mut Scenario, ichitaro: bool| -> usize {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = false;
            doc.page.size.width = (73.5f32 * 12_700.0).round() as i64;
            doc.page.left = 0;
            doc.page.right = 0;
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(0);
            let mut p = FlowParagraph {
                id: 1,
                align: ibis_doc_model::FlowAlign::Justify,
                snap_to_grid: true,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            p.mark.font = Some("ＭＳ 明朝".into());
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text("          (m 2)".into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<i32> = pages.pages[0]
                .items
                .iter()
                .filter_map(|it| if let Item::Text { y, .. } = it { Some((*y * 10.0).round() as i32) } else { None })
                .collect();
            ys.sort_unstable();
            ys.dedup();
            ys.len()
        })
    };
    let i_lines_a = line_count_a(&mut s, true);
    let w_lines_a = line_count_a(&mut s, false);
    assert_eq!(i_lines_a, 2, "T2(a): Ichitaro must not apply Word compat-15 space shrink (expected 2 lines, got {i_lines_a})");
    assert_eq!(w_lines_a, 1, "T2(a): Word compat-15 must keep 1 line via space shrink (got {w_lines_a})");

    // Part (b): Ichitaro trailing positive grid_added wrap exclusion (keibinahenkou2402 p4 pattern).
    // 5 full-width chars (10 pt, char_space = +1.0 pt -> pitch 11.0 pt):
    // 4 * 11.0 + 10.0 = 54.0 pt (glyph right edge), 5 * 11.0 = 55.0 pt (with trailing grid_added +1.0 pt).
    // With room = 54.5 pt (glyph fits by 0.5 pt, grid_added overflows by +0.5 pt):
    // - Ichitaro keeps all 5 chars on 1 line.
    // - Word keeps its existing wrap behavior (wraps 5th char to line 2).
    let line_count_b = |s: &mut Scenario, ichitaro: bool| -> usize {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.size.width = (54.5f32 * 12_700.0).round() as i64;
            doc.page.left = 0;
            doc.page.right = 0;
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some((1.0f32 * 12_700.0).round() as i64);
            let mut p = FlowParagraph {
                id: 1,
                align: ibis_doc_model::FlowAlign::Left,
                snap_to_grid: true,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            p.mark.font = Some("ＭＳ 明朝".into());
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text("あいうえお".into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<i32> = pages.pages[0]
                .items
                .iter()
                .filter_map(|it| if let Item::Text { y, .. } = it { Some((*y * 10.0).round() as i32) } else { None })
                .collect();
            ys.sort_unstable();
            ys.dedup();
            ys.len()
        })
    };
    let i_lines_b = line_count_b(&mut s, true);
    let w_lines_b = line_count_b(&mut s, false);
    assert_eq!(i_lines_b, 1, "T2(b): Ichitaro must exclude trailing positive grid_added on wrap check (expected 1 line, got {i_lines_b})");
    assert_eq!(w_lines_b, 2, "T2(b): Word must preserve existing wrap behavior (expected 2 lines, got {w_lines_b})");
}

/// K0290-exact-row-wrap-and-oikomi.md T1 (R1, explicit Word non-regression verification):
/// A closed `RowHeight::Exact` table cell whose text wraps onto 2 lines:
/// - In an Ichitaro document (`exact_line_baseline_em = Some(880)`): row 0 grows to hold both lines
///   (row 1 shifts down by ~1 line height) and line 2 text is rendered (not clipped).
/// - In a Word document (`exact_line_baseline_em = None`): row 0 keeps its fixed `Exact` height
///   (row 1 stays at the exact fixed offset) and line 2 text stays clipped.
fn ichitaro_exact_row_wrap_vs_word() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let exact_h_emu = (14.0f32 * 12_700.0).round() as i64; // 14 pt exact row height
    let col_w_emu = (50.0f32 * 12_700.0).round() as i64; // 50 pt wide cell (fits ~5 chars of 10 pt)
    let line_border = ibis_doc_model::FlowBorder {
        width: 7_620,
        color: ibis_doc_model::Rgb::BLACK,
        style: ibis_doc_model::BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    };

    let run_case = |s: &mut Scenario, ichitaro: bool| -> (f32, f32, bool) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            let make_para = |id: u32, text: &str| {
                let mut p = FlowParagraph {
                    id,
                    line: ibis_doc_model::LineHeight::Exact(exact_h_emu),
                    ..FlowParagraph::default()
                };
                p.mark.size = 1000;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                p.mark.font = Some("ＭＳ 明朝".into());
                let mut style = ibis_doc_model::FlowRunStyle::default();
                style.size = 1000;
                style.east_asian_font = Some("ＭＳ 明朝".into());
                style.font = Some("ＭＳ 明朝".into());
                p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
                p
            };
            let r0 = ibis_doc_model::FlowRow {
                height: ibis_doc_model::RowHeight::Exact(exact_h_emu),
                cells: vec![ibis_doc_model::FlowCell {
                    id: 10,
                    span: 1,
                    own_borders: [Some(Some(line_border)); 4],
                    blocks: vec![Block::Paragraph(make_para(11, "あいうえおかきく"))],
                    ..ibis_doc_model::FlowCell::default()
                }],
                ..ibis_doc_model::FlowRow::default()
            };
            let r1 = ibis_doc_model::FlowRow {
                height: ibis_doc_model::RowHeight::Exact(exact_h_emu),
                cells: vec![ibis_doc_model::FlowCell {
                    id: 20,
                    span: 1,
                    own_borders: [Some(Some(line_border)); 4],
                    blocks: vec![Block::Paragraph(make_para(21, "次行"))],
                    ..ibis_doc_model::FlowCell::default()
                }],
                ..ibis_doc_model::FlowRow::default()
            };
            let mut tbl = ibis_doc_model::FlowTable {
                id: 1,
                columns: vec![col_w_emu],
                rows: vec![r0, r1],
                ..ibis_doc_model::FlowTable::default()
            };
            tbl.resolve_borders();
            doc.body = vec![Block::Table(tbl)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut y_first = None;
            let mut y_next = None;
            let mut has_wrapped = false;
            for it in &pages.pages[0].items {
                if let Item::Text { y, text, .. } = it {
                    if text.contains('あ') {
                        y_first = Some(*y);
                    }
                    if text.contains('く') {
                        has_wrapped = true;
                    }
                    if text.contains("次行") {
                        y_next = Some(*y);
                    }
                }
            }
            (y_first.expect("row 0 line 1"), y_next.expect("row 1 text"), has_wrapped)
        })
    };

    let (iy0, iy1, i_wrapped) = run_case(&mut s, true);
    let (wy0, wy1, w_wrapped) = run_case(&mut s, false);
    // (a) Ichitaro: row 0 grows to 2 lines (~28 pt) and wrapped char 'く' is visible.
    assert!(i_wrapped, "T1(a): Ichitaro wrapped line 2 ('く') must not be clipped");
    assert!(
        iy1 - iy0 >= 25.0,
        "T1(a): Ichitaro exact row must grow to ~28 pt (2 lines), got dy={:.2}",
        iy1 - iy0
    );
    // (b) Word: row 0 stays fixed at exact 14 pt and wrapped char 'く' stays clipped.
    assert!(!w_wrapped, "T1(b): Word RowHeight::Exact must keep clipping wrapped line 2 ('く')");
    assert!(
        (wy1 - wy0 - 14.0).abs() <= 1.5,
        "T1(b): Word RowHeight::Exact must stay fixed at 14 pt, got dy={:.2}",
        wy1 - wy0
    );
}

/// K0290-exact-row-wrap-and-oikomi.md T2 (R1・R2):
/// (a) `w01` boundary: trailing whitespace-only wrapped line 2 in a closed Ichitaro exact cell
///     does NOT grow the row.
/// (b) `c05` boundary: an open vertical continuation cell (`borders[2]=None`, next row has no
///     `row.lines` and same-column cell has `borders[0]=None`) does NOT grow the row.
/// (c) `w02` / `001189415` boundary: `ichitaro_oikomi_plan` includes a line-start opening bracket
///     (`k == start`), so `'（注６）'` fits on 1 line in 3.0 cells with left inset shifted, while
///     `'（注６あ'` and `'あ注６）'` wrap to 2 lines.
fn ichitaro_exact_row_boundaries_and_oikomi() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let exact_h_emu = (14.0f32 * 12_700.0).round() as i64;
    let col_w_emu = (50.0f32 * 12_700.0).round() as i64;
    let line_border = ibis_doc_model::FlowBorder {
        width: 7_620,
        color: ibis_doc_model::Rgb::BLACK,
        style: ibis_doc_model::BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    };

    let row_dy = |s: &mut Scenario, r0_text: &str, open_vertical: bool| -> f32 {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            let make_para = |id: u32, text: &str| {
                let mut p = FlowParagraph {
                    id,
                    line: ibis_doc_model::LineHeight::Exact(exact_h_emu),
                    ..FlowParagraph::default()
                };
                p.mark.size = 1000;
                p.mark.east_asian_font = Some("ＭＳ 明朝".into());
                p.mark.font = Some("ＭＳ 明朝".into());
                let mut style = ibis_doc_model::FlowRunStyle::default();
                style.size = 1000;
                style.east_asian_font = Some("ＭＳ 明朝".into());
                style.font = Some("ＭＳ 明朝".into());
                if !text.is_empty() {
                    p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
                }
                p
            };
            let r0_borders = if open_vertical {
                [Some(Some(line_border)), Some(Some(line_border)), Some(None), Some(Some(line_border))]
            } else {
                [Some(Some(line_border)); 4]
            };
            let r1_borders = if open_vertical {
                [Some(None), Some(Some(line_border)), Some(Some(line_border)), Some(Some(line_border))]
            } else {
                [Some(Some(line_border)); 4]
            };
            let r0 = ibis_doc_model::FlowRow {
                height: ibis_doc_model::RowHeight::Exact(exact_h_emu),
                cells: vec![ibis_doc_model::FlowCell {
                    id: 10,
                    span: 1,
                    own_borders: r0_borders,
                    blocks: vec![Block::Paragraph(make_para(11, r0_text))],
                    ..ibis_doc_model::FlowCell::default()
                }],
                ..ibis_doc_model::FlowRow::default()
            };
            let r1 = ibis_doc_model::FlowRow {
                height: ibis_doc_model::RowHeight::Exact(exact_h_emu),
                cells: vec![ibis_doc_model::FlowCell {
                    id: 20,
                    span: 1,
                    own_borders: r1_borders,
                    blocks: vec![Block::Paragraph(make_para(21, ""))],
                    ..ibis_doc_model::FlowCell::default()
                }],
                ..ibis_doc_model::FlowRow::default()
            };
            let r2 = ibis_doc_model::FlowRow {
                height: ibis_doc_model::RowHeight::Exact(exact_h_emu),
                cells: vec![ibis_doc_model::FlowCell {
                    id: 30,
                    span: 1,
                    own_borders: [Some(Some(line_border)); 4],
                    blocks: vec![Block::Paragraph(make_para(31, "次行"))],
                    ..ibis_doc_model::FlowCell::default()
                }],
                ..ibis_doc_model::FlowRow::default()
            };
            let mut tbl = ibis_doc_model::FlowTable {
                id: 1,
                columns: vec![col_w_emu],
                rows: vec![r0, r1, r2],
                ..ibis_doc_model::FlowTable::default()
            };
            tbl.resolve_borders();
            doc.body = vec![Block::Table(tbl)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut y0 = None;
            let mut y2 = None;
            for it in &pages.pages[0].items {
                if let Item::Text { y, text, .. } = it {
                    if text.contains('あ') {
                        y0 = Some(*y);
                    }
                    if text.contains("次行") {
                        y2 = Some(*y);
                    }
                }
            }
            y2.expect("row 2") - y0.expect("row 0")
        })
    };

    // (a) w01: closed cell with trailing spaces only ('あいうえ    ' = 40 pt + 20 pt = 60 pt > 50 pt) -> no row growth (2 * 14 = 28 pt).
    let dy_ws = row_dy(&mut s, "あいうえ    ", false);
    assert!(
        (dy_ws - 28.0).abs() <= 1.5,
        "T2(a) w01: trailing whitespace-only line 2 must not grow row (expected ~28 pt, got {dy_ws:.2})"
    );

    // (b) c05: open vertical continuation cell wrapping non-whitespace text -> no row growth (2 * 14 = 28 pt).
    let dy_open = row_dy(&mut s, "あいうえおかきく", true);
    assert!(
        (dy_open - 28.0).abs() <= 1.5,
        "T2(b) c05: open vertical continuation cell must not grow row (expected ~28 pt, got {dy_open:.2})"
    );

    // (c) w02 / 001189415: oikomi includes line-start opening bracket '（' at k == start.
    // 3.0 cells = 30.0 pt (10 pt font, char_space = 0):
    // - '（注６）' (40 pt, both '（' at start and '）' at end give 5 + 5 = 10 pt) -> 1 line, first char shifted left.
    // - '（注６あ' (4th char 'あ' not no_line_start) -> 2 lines.
    // - 'あ注６）' (only '）' can give 5 pt < 10 pt) -> 2 lines.
    let oikomi_case = |s: &mut Scenario, text: &str| -> (usize, f32) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            doc.compress_punctuation = true;
            doc.page.size.width = (30.0f32 * 12_700.0).round() as i64;
            doc.page.left = 0;
            doc.page.right = 0;
            doc.page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
            doc.page.char_space = Some(0);
            let mut p = FlowParagraph {
                id: 1,
                align: ibis_doc_model::FlowAlign::Justify,
                kinsoku: true,
                overflow_punct: false,
                snap_to_grid: true,
                ..FlowParagraph::default()
            };
            p.mark.size = 1000;
            p.mark.east_asian_font = Some("ＭＳ 明朝".into());
            p.mark.font = Some("ＭＳ 明朝".into());
            let mut style = ibis_doc_model::FlowRunStyle::default();
            style.size = 1000;
            style.east_asian_font = Some("ＭＳ 明朝".into());
            style.font = Some("ＭＳ 明朝".into());
            p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.into()), style, ..FlowRun::default() }];
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let mut ys: Vec<i32> = Vec::new();
            let mut min_x = f32::INFINITY;
            for it in &pages.pages[0].items {
                if let Item::Text { x, y, offsets, .. } = it {
                    ys.push((*y * 10.0).round() as i32);
                    for &dx in offsets.iter() {
                        min_x = min_x.min(*x + dx);
                    }
                }
            }
            ys.sort_unstable();
            ys.dedup();
            (ys.len(), min_x)
        })
    };
    let (lines_both, min_x_both) = oikomi_case(&mut s, "（注６）");
    let (lines_open, _) = oikomi_case(&mut s, "（注６あ");
    let (lines_close, _) = oikomi_case(&mut s, "あ注６）");
    assert_eq!(lines_both, 1, "T2(c): '（注６）' must fit on 1 line via start+end bracket oikomi (got {lines_both})");
    assert!(
        min_x_both < -4.0,
        "T2(c): line-start '（' must shift left by ~0.5 em (~-5.0 pt), got min_x={min_x_both:.2}"
    );
    assert_eq!(lines_open, 2, "T2(c) w02a: '（注６あ' must wrap to 2 lines (got {lines_open})");
    assert_eq!(lines_close, 2, "T2(c) w02b: 'あ注６）' must wrap to 2 lines (got {lines_close})");
}
