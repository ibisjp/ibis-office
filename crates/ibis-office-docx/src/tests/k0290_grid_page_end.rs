// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290 P6 / E2 / W2 (`tasks/doc/test-design/K0290-grid-page-end.md`, `K0290-widow-tab-0x20.md`): in Ichitaro's way of placing lines
//! (`FlowDocument::exact_line_baseline_em`), a body line outside a table opens the next page whenever its box runs past the text area's bottom
//! (both grid lines and 0x20 own-feed lines, and empty lines except trailing empty paragraphs before a page break or the body's end). On a
//! paragraph's last line (including a one-line paragraph), the 0x20 second feed (`line + space_after`, positive or negative `space_after`) decides
//! whether the line fits. The page is the form of fukushima seizo1reiyo6: 60 lines of a pitch cut down to 1/100 mm (151200 EMU) in a text area
//! of 9072130 EMU, so the 60th line ends 130 EMU above the bottom.

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowParagraph, FlowRun, FlowRunKind, LineHeight};
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0290_p6_a_grid_line_fits_the_page_whole", a_grid_line_fits_the_page_whole),
        ("docx::k0290_e2_0x20_second_feed_at_page_end", own_feed_second_value_at_page_end),
        ("docx::k0290_w2_widow_and_orphan_splits", widow_and_orphan_splits),
        ("docx::k0290_g1_ichitaro_group_shape_keeps_anchor_line", ichitaro_group_shape_keeps_anchor_line),
    ]
}

/// The paragraph mark's size, 10.8 pt, in hundredths of a point.
const MARK: u32 = 1080;
/// The pitch, 4.20 mm, in EMU.
const PITCH: i64 = 151_200;
/// The lines of the page.
const LINES: i64 = 60;
/// A4's height, in EMU.
const HEIGHT: i64 = 10_692_130;
/// seizo1reiyo6's top margin, in EMU.
const TOP: i64 = 720_000;

/// A paragraph of `text` (none: an empty one) at `size` (hundredths of a point) in lines of exactly `PITCH`, the mark at `MARK`, on the grid or not.
fn paragraph(id: u32, text: &str, size: u32, grid: bool) -> FlowParagraph {
    let mut p = FlowParagraph { id, line: LineHeight::Exact(PITCH), exact_line_grows: grid, ..FlowParagraph::default() };
    p.mark.size = MARK;
    p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
    if !text.is_empty() {
        let mut run = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
        run.style.size = size;
        run.style.east_asian_font = Some("ＭＳ ゴシック".into());
        p.runs.push(run);
    }
    p
}

/// The baselines of each page of a document of `paragraphs` on a page whose text area is `area` EMU high.
fn baselines(s: &mut Scenario, paragraphs: Vec<FlowParagraph>, area: i64) -> Vec<Vec<f32>> {
    s.with(|e, _| {
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = Some(880);
        doc.page.size.height = HEIGHT;
        doc.page.top = TOP;
        doc.page.bottom = HEIGHT - TOP - area;
        doc.page.line_pitch = Some(PITCH);
        doc.page.doc_grid_type = ibis_doc_model::DocGridType::Lines;
        doc.body = paragraphs.into_iter().map(Block::Paragraph).collect();
        let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
        pages
            .pages
            .iter()
            .map(|page| {
                let mut ys: Vec<f32> = Vec::new();
                for it in &page.items {
                    if let Item::Text { y, .. } = it
                        && !ys.iter().any(|b| (b - y).abs() < 0.05)
                    {
                        ys.push(*y);
                    }
                }
                ys.sort_by(f32::total_cmp);
                ys
            })
            .collect()
    })
}

/// `count` paragraphs of one character each, the first at `first` (hundredths of a point), the one at index `empty` (if any) empty.
fn lines(count: u32, first: u32, empty: Option<u32>, grid: bool) -> Vec<FlowParagraph> {
    (0..count).map(|i| paragraph(i + 1, if Some(i) == empty { "" } else { "あ" }, if i == 0 { first } else { MARK }, grid)).collect()
}

/// Notes in `wrong` where the pages do not have `want` lines each.
fn check(wrong: &mut Vec<String>, name: &str, pages: &[Vec<f32>], want: &[usize]) {
    let got: Vec<usize> = pages.iter().map(Vec::len).collect();
    if got != want {
        wrong.push(format!("{name}: lines a page {got:?}, expected {want:?}"));
    }
}

fn a_grid_line_fits_the_page_whole() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let area = 9_072_130;
    let pitch = PITCH as f32 / 12_700.0;
    let mut wrong = Vec::new();
    // The 60 lines fit with the pitch cut down to 1/100 mm (their boxes end 130 EMU, 0.01 pt, above the bottom); a 61st opens p. 2.
    check(&mut wrong, "60 grid lines", &baselines(&mut s, lines(60, MARK, None, true), area), &[60]);
    check(&mut wrong, "61 grid lines", &baselines(&mut s, lines(61, MARK, None, true), area), &[60, 1]);
    // The first line 0.03 pt taller (its text 0.03 pt over the mark) pushes the 60th line's box 0.02 pt past the bottom: it opens p. 2, its baseline and its
    // text far above the bottom (isetu's 41st line with its title 0.76 pt and more over the mark).
    check(&mut wrong, "60 grid lines, the first 0.03 pt taller", &baselines(&mut s, lines(60, MARK + 3, None, true), area), &[59, 1]);
    // An empty 60th line is moved the same way: the 61st line, the first of p. 2 when the 60th fits, is then the second (seizo1reiyo3 p. 2).
    let fits = baselines(&mut s, lines(61, MARK, Some(59), true), area);
    let moved = baselines(&mut s, lines(61, MARK + 3, Some(59), true), area);
    check(&mut wrong, "an empty 60th line that fits", &fits, &[59, 1]);
    check(&mut wrong, "an empty 60th line pushed past the bottom", &moved, &[59, 1]);
    let gap = moved.get(1).and_then(|p| p.first()).zip(fits.get(1).and_then(|p| p.first())).map(|(a, b)| a - b);
    if !gap.is_some_and(|g| (g - pitch).abs() <= 0.05) {
        wrong.push(format!("the 61st line is {gap:?} lower on p. 2 when the empty 60th is moved, expected the pitch {pitch:.3}"));
    }
    // The same empty 60th line as the body's last paragraph stays: moving it would open a page of nothing (mhlw y-1 keeps one page).
    check(&mut wrong, "an empty last paragraph pushed past the bottom", &baselines(&mut s, lines(60, MARK + 3, Some(59), true), area), &[59]);
    // K0290-widow-tab-0x20.md R2: a line of a paragraph with its own 0x20 feed (`exact_line_grows = false`) also needs its whole box above
    // the text area's bottom (0 pt overhang), and stays when its box fits exactly.
    let short = |pt: f32| LINES * PITCH - (pt * 12_700.0) as i64;
    check(&mut wrong, "60 lines of their own feed, fits exactly", &baselines(&mut s, lines(60, MARK, None, false), LINES * PITCH), &[60]);
    check(&mut wrong, "60 lines of their own feed, 0.02 pt past", &baselines(&mut s, lines(60, MARK, None, false), short(0.02)), &[59, 1]);
    check(&mut wrong, "60 lines of their own feed, 1.0 pt past", &baselines(&mut s, lines(60, MARK, None, false), short(1.0)), &[59, 1]);
    // On the grid, the same 1.0 pt past moves it.
    check(&mut wrong, "60 grid lines, 1.0 pt past", &baselines(&mut s, lines(60, MARK, None, true), short(1.0)), &[59, 1]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// K0290 E2 (`tasks/doc/test-design/K0290-widow-tab-0x20.md` R2): outside a table, an Ichitaro 0x20 line (fixed mm or ratio) moves to the next page
/// if its box runs 0.01 pt past the text area's bottom and stays if it fits exactly; on a paragraph's last line (one-line or multi-line), the 0x20
/// second feed (`line + space_after`, whether `space_after` is positive or negative) decides page-end overflow (`t19` p2 / `t20` p1); a trailing empty
/// paragraph keeps its exception and never opens a blank page.
fn own_feed_second_value_at_page_end() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let mm = |v: i64| v * 360; // 1/100 mm -> EMU
    let feed_para = |id: u32, text: &str, first_emu: i64, second_emu: i64, two_lines: bool| -> FlowParagraph {
        let mut p = FlowParagraph {
            id,
            line: LineHeight::Exact(first_emu),
            space_after: second_emu - first_emu,
            exact_line_grows: false,
            widow_control: false,
            ..FlowParagraph::default()
        };
        p.mark.size = MARK;
        p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
        if !text.is_empty() {
            let mut run = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
            run.style.size = MARK;
            run.style.east_asian_font = Some("ＭＳ ゴシック".into());
            p.runs.push(run);
            if two_lines {
                p.runs.push(FlowRun { kind: FlowRunKind::LineBreak, ..FlowRun::default() });
                let mut run2 = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
                run2.style.size = MARK;
                run2.style.east_asian_font = Some("ＭＳ ゴシック".into());
                p.runs.push(run2);
            }
        }
        p
    };
    // 4 lead lines of 4.00 mm (16.00 mm) in a 20.09 mm area -> 4.09 mm remaining (same remaining room as tyo1yo p1).
    let lead_4 = || -> Vec<FlowParagraph> { (1..=4).map(|id| feed_para(id, "あ", mm(400), mm(400), false)).collect() };
    let area = mm(2009);
    // Exact boundary on fixed mm feed: 4.09 mm fits, 4.10 mm (0.01 mm = 0.028 pt past) moves to p. 2.
    let mut exact_fit = lead_4();
    exact_fit.push(feed_para(5, "あ", mm(409), mm(409), false));
    check(&mut wrong, "0x20 fixed mm exact fit (4.09 mm)", &baselines(&mut s, exact_fit, area), &[5]);
    let mut past_001 = lead_4();
    past_001.push(feed_para(5, "あ", mm(410), mm(410), false));
    check(&mut wrong, "0x20 fixed mm 0.01 mm past (4.10 mm)", &baselines(&mut s, past_001, area), &[4, 1]);
    // 1-line paragraph with positive after (t19: [8, 300, 8, 460]): second feed 4.60 mm > 4.09 mm -> p. 2.
    let mut t19 = lead_4();
    t19.push(feed_para(5, "あ", mm(300), mm(460), false));
    check(&mut wrong, "0x20 1-line positive after (t19: 3.00/4.60)", &baselines(&mut s, t19, area), &[4, 1]);
    // 1-line paragraph with negative after (t20: [8, 460, 8, 300]): second feed 3.00 mm <= 4.09 mm -> p. 1.
    let mut t20 = lead_4();
    t20.push(feed_para(5, "あ", mm(460), mm(300), false));
    check(&mut wrong, "0x20 1-line negative after (t20: 4.60/3.00)", &baselines(&mut s, t20, area), &[5]);
    // 2-line paragraph: first line takes 4.00 mm (leaving 4.09 mm for the 2nd line in a 24.09 mm area).
    let area2 = mm(2409);
    let mut multi_pos = lead_4();
    multi_pos.push(feed_para(5, "あ", mm(400), mm(460), true));
    check(&mut wrong, "0x20 2-line last line positive after (4.00/4.60)", &baselines(&mut s, multi_pos, area2), &[5, 1]);
    let mut multi_neg = lead_4();
    multi_neg.push(feed_para(5, "あ", mm(400), mm(300), true));
    check(&mut wrong, "0x20 2-line last line negative after (4.00/3.00)", &baselines(&mut s, multi_neg, area2), &[6]);
    // Trailing empty 0x20 paragraph past the bottom keeps its exception and never opens a blank page.
    let mut trail_empty = lead_4();
    trail_empty.push(feed_para(5, "", mm(460), mm(460), false));
    check(&mut wrong, "0x20 trailing empty stays on p. 1", &baselines(&mut s, trail_empty, area), &[4]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// K0290 W2 (`tasks/doc/test-design/K0290-widow-tab-0x20.md` R1): Ichitaro paragraphs (`widow_control = false`)
/// allow 1+1, 1+2, 2+1, 1+3 and 3+1 splits at the page end, while a Word paragraph (default `widow_control = true`)
/// moves a 2-line paragraph whole onto the next page rather than leaving one line alone.
fn widow_and_orphan_splits() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let area = 5 * PITCH;
    let mut wrong = Vec::new();
    let multi = |id: u32, line_count: usize, widow_control: bool| -> FlowParagraph {
        let mut p = FlowParagraph {
            id,
            line: LineHeight::Exact(PITCH),
            exact_line_grows: true,
            widow_control,
            ..FlowParagraph::default()
        };
        p.mark.size = MARK;
        p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
        for k in 0..line_count {
            if k > 0 {
                p.runs.push(FlowRun { kind: FlowRunKind::LineBreak, ..FlowRun::default() });
            }
            let mut run = FlowRun { kind: FlowRunKind::Text(format!("行{}", k + 1)), ..FlowRun::default() };
            run.style.size = MARK;
            run.style.east_asian_font = Some("ＭＳ ゴシック".into());
            p.runs.push(run);
        }
        p
    };
    let doc_with = |lead: u32, para_lines: usize, widow_control: bool| -> Vec<FlowParagraph> {
        let mut v: Vec<FlowParagraph> = (0..lead).map(|i| {
            let mut p = paragraph(i + 1, "あ", MARK, true);
            p.widow_control = widow_control;
            p
        }).collect();
        v.push(multi(lead + 1, para_lines, widow_control));
        v
    };
    // Ichitaro (`widow_control = false`): 5-line page splits 2..4-line paragraphs cleanly as 1+1, 1+2, 2+1, 1+3, 3+1.
    check(&mut wrong, "Ichitaro 2-line 1+1", &baselines(&mut s, doc_with(4, 2, false), area), &[5, 1]);
    check(&mut wrong, "Ichitaro 3-line 1+2", &baselines(&mut s, doc_with(4, 3, false), area), &[5, 2]);
    check(&mut wrong, "Ichitaro 3-line 2+1", &baselines(&mut s, doc_with(3, 3, false), area), &[5, 1]);
    check(&mut wrong, "Ichitaro 4-line 1+3", &baselines(&mut s, doc_with(4, 4, false), area), &[5, 3]);
    check(&mut wrong, "Ichitaro 4-line 3+1", &baselines(&mut s, doc_with(2, 4, false), area), &[5, 1]);
    // Word default (`widow_control = true`): a 2-line paragraph at 1+1 moves whole to p. 2.
    let word_pages = s.with(|e, _| {
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = None;
        doc.page.size.height = HEIGHT;
        doc.page.top = TOP;
        doc.page.bottom = HEIGHT - TOP - area;
        doc.page.line_pitch = Some(PITCH);
        doc.page.doc_grid_type = ibis_doc_model::DocGridType::Lines;
        doc.body = doc_with(4, 2, true).into_iter().map(Block::Paragraph).collect();
        let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
        pages.pages.iter().map(|page| {
            let mut ys: Vec<f32> = Vec::new();
            for it in &page.items {
                if let Item::Text { y, .. } = it && !ys.iter().any(|b| (b - y).abs() < 0.05) {
                    ys.push(*y);
                }
            }
            ys
        }).collect::<Vec<_>>()
    });
    check(&mut wrong, "Word 2-line avoids 1+1", &word_pages, &[4, 2]);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// K0290 G1 (`tasks/doc/test-design/K0290-widow-tab-0x20.md` R7 & R5): in Ichitaro documents, `interleave_shapes`
/// compares the frame's `band_top` against each line's text em-box bottom (`cursor + line_text_em.min(tp.height) <= band_top + 0.01`,
/// where `line_text_em` is the line's largest text size, or `p.mark.size / 100.0` for an empty line), then advances `cursor` by the
/// line pitch `tp.height` (46 Ichitaro 2026 copies in `test/ichitaro/k0290-r7`: `shiteiishi_shinseisyo` 10.43 below / 10.49 above,
/// `458057` 10.35 below / 10.49 above, `458040` empty 12 pt 11.91 below / 12.05 above, 2nd line 26.93 below / 27.00 above).
/// Word documents keep `cursor + tp.height <= band_top + 0.01` (`W5-B1` `wb01`/`wb02`).
fn ichitaro_group_shape_keeps_anchor_line() {
    use ibis_doc_model::{EmuRect, drawing, model};
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let pt_to_emu = |p: f32| (p * 12_700.0).round() as i64;
    let shape_h_pt = 116.0f32;
    let shape_h_emu = pt_to_emu(shape_h_pt);
    let make_shape = |id: u64, off_y: i64, h: i64, wrap: &str| -> model::Shape {
        model::Shape {
            id: model::ShapeId(id),
            frame: EmuRect::new(0, 0, pt_to_emu(280.0), h),
            rotation: 0,
            flip_h: false,
            flip_v: false,
            kind: model::ShapeKind::Auto(model::AutoShape {
                geometry: drawing::Geometry::Rect,
                fill: drawing::Fill::None,
                stroke: None,
                text: None,
                tilt: None,
                shadow: None,
                glow: None,
                inner_shadow: None,
                soft_edge: None,
                reflection: None,
                bevel: None,
                text_box: false,
            }),
            floating: Some(model::FloatingAnchor {
                offset_x: 0,
                offset_y: off_y,
                relative_h: "margin".to_string(),
                relative_v: "paragraph".to_string(),
                wrap: wrap.to_string(),
                wrap_text: None,
                dist_l: 0,
                dist_r: 0,
                ..Default::default()
            }),
        }
    };
    let top_pt = TOP as f32 / 12_700.0;
    let run_case = |s: &mut Scenario, ichitaro: bool, pitch_pt: f32, anchor_para: FlowParagraph, next_para: Option<FlowParagraph>| -> (Vec<(String, f32)>, Option<f32>) {
        let pitch_emu = pt_to_emu(pitch_pt);
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.page.size.height = HEIGHT;
            doc.page.top = TOP;
            doc.page.bottom = TOP;
            doc.page.line_pitch = Some(pitch_emu);
            let mut body = vec![Block::Paragraph(anchor_para)];
            if let Some(p2) = next_para {
                body.push(Block::Paragraph(p2));
            }
            doc.body = body;
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let texts: Vec<(String, f32)> = pages.pages[0]
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Text { text, y, .. } => Some((text.to_string(), *y)),
                    _ => None,
                })
                .collect();
            let ov_y = pages.pages[0].items.iter().find_map(|it| match it {
                Item::Shape { shape, y, .. } if shape.id == model::ShapeId(2) => Some(*y),
                _ => None,
            });
            (texts, ov_y)
        })
    };
    let make_para = |id: u32, text: &str, text_size: u32, mark_size: u32, pitch_pt: f32| -> FlowParagraph {
        let mut p = FlowParagraph { id, line: LineHeight::Exact(pt_to_emu(pitch_pt)), exact_line_grows: true, widow_control: false, ..FlowParagraph::default() };
        p.mark.size = mark_size;
        p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
        if !text.is_empty() {
            let mut run = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
            run.style.size = text_size;
            run.style.east_asian_font = Some("ＭＳ ゴシック".into());
            p.runs.push(run);
        }
        p
    };
    let attach_pair = |p: &mut FlowParagraph, off_pt: f32| {
        let off_emu = pt_to_emu(off_pt);
        p.runs.push(FlowRun { kind: FlowRunKind::Shape(Box::new(make_shape(1, off_emu, shape_h_emu, "topAndBottom"))), ..FlowRun::default() });
        p.runs.push(FlowRun { kind: FlowRunKind::Shape(Box::new(make_shape(2, off_emu, pt_to_emu(1.0), "none"))), ..FlowRun::default() });
    };

    // 1. Ichitaro 1st-line text em-box boundary (`shiteiishi_shinseisyo`: em=10.49 pt, pitch=18.00 pt):
    //    `offset_y = 10.49` and `17.88` keep the anchor line above the shape; `10.43` pushes it below the shape.
    let pitch_18 = 18.0f32;
    for (label, off_pt, expect_above) in [("em-exact 10.49 above", 10.49f32, true), ("near-pitch 17.88 above", 17.88f32, true), ("below-em 10.43 below", 10.43f32, false)] {
        let mut p1 = make_para(1, "申請", 1049, 1049, pitch_18);
        attach_pair(&mut p1, off_pt);
        let (texts, ov_y) = run_case(&mut s, true, pitch_18, p1, None);
        let text_y = texts.first().map(|(_, y)| *y);
        let above_base = top_pt + 10.49 * 0.88;
        let below_base = top_pt + off_pt + shape_h_pt + 10.49 * 0.88;
        let want_y = if expect_above { above_base } else { below_base };
        if !text_y.is_some_and(|y| (y - want_y).abs() < 1.0) {
            wrong.push(format!("Ichitaro {label}: text y={text_y:?}, expected ~{want_y:.2}"));
        }
        if expect_above && !ov_y.is_some_and(|y| (y - (top_pt + off_pt)).abs() < 1.0) {
            wrong.push(format!("Ichitaro {label}: overlay y={ov_y:?}, expected ~{:.2}", top_pt + off_pt));
        }
    }

    // 2. Ichitaro empty paragraph (`458040`: mark.size=12.00 pt, pitch=15.00 pt):
    //    `offset_y = 12.05` keeps the empty anchor line above (next para at `top + 12.05 + shape_h`);
    //    `offset_y = 11.91` pushes the empty anchor line below (next para shifted down by `+15.00 pt`).
    let pitch_15 = 15.0f32;
    for (label, off_pt, expect_above) in [("empty 12.05 above", 12.05f32, true), ("empty 11.91 below", 11.91f32, false)] {
        let mut p1 = make_para(1, "", 1200, 1200, pitch_15);
        attach_pair(&mut p1, off_pt);
        let p2 = make_para(2, "次", 1200, 1200, pitch_15);
        let (texts, _) = run_case(&mut s, true, pitch_15, p1, Some(p2));
        let next_y = texts.first().map(|(_, y)| *y);
        let want_next = top_pt + off_pt + shape_h_pt + if expect_above { 0.0 } else { pitch_15 } + 12.0 * 0.88;
        if !next_y.is_some_and(|y| (y - want_next).abs() < 1.0) {
            wrong.push(format!("Ichitaro {label}: next para y={next_y:?}, expected ~{want_next:.2}"));
        }
    }

    // 3. Ichitaro 2nd line (`shiteiishi_shinseisyo`: line 1 pitch=18.00, line 2 em=9.00 -> bottom 27.00 pt):
    //    `offset_y = 26.93` keeps line 1 above and pushes line 2 below; `offset_y = 27.00` keeps both lines above.
    for (label, off_pt, expect_l2_above) in [("2nd-line 26.93 below", 26.93f32, false), ("2nd-line 27.00 above", 27.00f32, true)] {
        let mut p1 = make_para(1, "一", 1049, 900, pitch_18);
        p1.exact_line_grows = false;
        p1.runs.push(FlowRun { kind: FlowRunKind::LineBreak, ..FlowRun::default() });
        let mut r2 = FlowRun { kind: FlowRunKind::Text("二".to_string()), ..FlowRun::default() };
        r2.style.size = 900;
        r2.style.east_asian_font = Some("ＭＳ ゴシック".into());
        p1.runs.push(r2);
        attach_pair(&mut p1, off_pt);
        let (texts, _) = run_case(&mut s, true, pitch_18, p1, None);
        let l1_y = texts.iter().find(|(t, _)| t == "一").map(|(_, y)| *y);
        let l2_y = texts.iter().find(|(t, _)| t == "二").map(|(_, y)| *y);
        let want_l1 = top_pt + 10.49 * 0.88;
        let want_l2 = if expect_l2_above { top_pt + pitch_18 + 9.0 * 0.88 } else { top_pt + off_pt + shape_h_pt + 9.0 * 0.88 };
        if !l1_y.is_some_and(|y| (y - want_l1).abs() < 1.0) {
            wrong.push(format!("Ichitaro {label}: line 1 y={l1_y:?}, expected ~{want_l1:.2}"));
        }
        if !l2_y.is_some_and(|y| (y - want_l2).abs() < 1.0) {
            wrong.push(format!("Ichitaro {label}: line 2 y={l2_y:?}, expected ~{want_l2:.2}"));
        }
    }

    // 4. Ichitaro far-offset (`458057` / `458061`): `offset_y = 200 pt` keeps the overlay at `top + 200 pt`.
    let off_far_pt = 200.0f32;
    let mut p_far = make_para(1, "", 1049, 1049, pitch_18);
    attach_pair(&mut p_far, off_far_pt);
    let (_, ov_far) = run_case(&mut s, true, pitch_18, p_far, None);
    if !ov_far.is_some_and(|y| (y - (top_pt + off_far_pt)).abs() < 1.0) {
        wrong.push(format!("Ichitaro far-offset overlay y={ov_far:?}, expected ~{:.2}", top_pt + off_far_pt));
    }

    // 5. Word (`exact_line_baseline_em = None`): keeps the `tp.height <= band_top + 0.01` W5-B1 threshold —
    //    a WTB shape whose `offset_y` is 0.12 pt shorter than the anchor line pitch pushes the anchor line below the shape.
    let off_near_pt = pitch_18 - 0.12;
    let mut wp1 = make_para(1, "", 1049, 1049, pitch_18);
    wp1.widow_control = true;
    wp1.runs.push(FlowRun { kind: FlowRunKind::Shape(Box::new(make_shape(1, pt_to_emu(off_near_pt), shape_h_emu, "topAndBottom"))), ..FlowRun::default() });
    let mut wp2 = make_para(2, "下", 1049, 1049, pitch_18);
    wp2.widow_control = true;
    let (w_texts, _) = run_case(&mut s, false, pitch_18, wp1, Some(wp2));
    let word_body_y = w_texts.first().map(|(_, y)| *y);
    let want_ichitaro_next = top_pt + off_near_pt + shape_h_pt + 10.49 * 0.88;
    if !word_body_y.is_some_and(|y| y > want_ichitaro_next + pitch_18 * 0.5) {
        wrong.push(format!("Word W5-B1 0.01pt guard: body y={word_body_y:?}, expected > {:.2}", want_ichitaro_next + pitch_18 * 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
