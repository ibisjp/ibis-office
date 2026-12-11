// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The reflection of a text (`w14:reflection` of a Word run, `a:reflection` of a run's `a:effectLst`): where its mirrored glyphs are and how
//! they fade. One rule for a document's text and a text box's (GitHub issue #309).
//!
//! Measured on Word 365's PDF of the reporter's `word-art.docx` (游明朝 36 pt, `sy` −90 %, `dist` 0, `stA` 53 %, `endPos` 35.5 %; Word
//! paints the reflection as a bitmap of about 200 dpi):
//! - the glyphs are mirrored about the baseline and scaled by `|sy|` from it (the lowest bar of 字, 9.9 pt above the baseline, is
//!   8.83 pt below it in the reflection: 0.9 × 9.9 = 8.91);
//! - nothing of the reflection is above the baseline (its first row with ink is 0.01 pt below it);
//! - the fade runs from the baseline down over `|sy|` × the line's part above the baseline: `stA` at `stPos`, `endA` at `endPos` of that
//!   height (Word's alpha falls to 0 at 14.1 pt; 0.355 × 0.9 × 42.8 pt = 13.7, 游明朝's line above its baseline its Windows ascent and
//!   half the room Word adds to an East Asian typeface's line);
//! - the line is each application's own: Word's and Excel's (the Windows ascent with GDI's external leading or an East Asian typeface's
//!   room above it), PowerPoint's (1.2 × the size divided as the ascent and descent divide it). Measured on the PDFs of Word, PowerPoint
//!   and Excel 365 (`scripts/corpus/make_reflection_probe_309.py --grid`, `make_reflection_probe_309_office.py`: "HEH" in Arial, Times
//!   New Roman, 游明朝, メイリオ and ＭＳ ゴシック at 12, 24 and 48 pt, `endPos` 45 and 90 %): the fade's length over `endPos` × `|sy|`
//!   is the line's part above the baseline within 1 to 3 % in each, and not the typeface's ascent and descent (Word 0.93 em for Arial,
//!   1.23 for メイリオ; PowerPoint 0.97 and 0.84, against their 1.12 and 1.50); the fade starts at the baseline (no offset, within 0.03 em);
//! - the colour is the text's fill mirrored (a gradient light at the bottom of the text is light at the top of the reflection).
//!
//! The ECMA-376 attributes (Part 1, 20.1.8.50 `reflection`): `dist` along `dir` from the text, `sx`/`sy` the scale (a negative `sy`
//! mirrors), `stA`/`stPos`/`endA`/`endPos` the fade along `fadeDir`. The blur (`blurRad`, 0.5 pt in Word's presets) is not drawn.

use ibis_doc_model::{Alpha, Color, Fill, GradientStop, Reflection};

const EMU_PER_POINT: f32 = 12_700.0;

/// The mirrored place of the point (`x`, `y`) of a text whose baseline is at `baseline` and whose left is `left` (pixels, `px_per_point`
/// pixels a point): `dist` along `dir`, scaled by `sx` from the left and by `sy` from the baseline (a negative `sy` mirrors).
pub fn reflected_point(r: &Reflection, (x, y): (f32, f32), left: f32, baseline: f32, px_per_point: f32) -> (f32, f32) {
    let (dx, dy) = offset(r, px_per_point);
    (left + dx + r.sx as f32 / 100_000.0 * (x - left), baseline + dy - r.sy as f32 / 100_000.0 * (baseline - y))
}

/// The reflection's box for a text of `ascent` and `descent` (pixels) on `baseline`: its top and height. The text's box mirrored and scaled.
pub fn reflected_box(r: &Reflection, ascent: f32, descent: f32, baseline: f32, px_per_point: f32) -> (f32, f32) {
    let s = (r.sy as f32 / 100_000.0).abs();
    let (_, dy) = offset(r, px_per_point);
    (baseline + dy - s * descent, s * (ascent + descent))
}

fn offset(r: &Reflection, px_per_point: f32) -> (f32, f32) {
    let d = r.distance as f32 / EMU_PER_POINT * px_per_point;
    let a = (r.direction as f32 / 60_000.0).to_radians();
    (d * a.cos(), d * a.sin())
}

/// The fill of the reflection over its box (`reflected_box`, `width` wide), top to bottom: the text's `fill` (its box `width` by ascent +
/// descent) mirrored, its alpha times the fade over `line_above` (the part of the text's line above its baseline, in the application's
/// own line), and nothing above the baseline; a fill of another kind (a pattern, a picture) is reflected in `base`, the text's colour.
/// `ascent`, `descent`, `line_above` and `width` in any one unit.
pub fn reflection_fill(r: &Reflection, fill: &Fill, base: Color, ascent: f32, descent: f32, line_above: f32, width: f32) -> Fill {
    let height = (ascent + descent).max(f32::EPSILON);
    // `u` runs down the reflection's box (0 its top, 1 its bottom); the baseline is at `axis`, and the text's own point there is
    // `1 − u` of the text's box from its top. The fade's positions are of the line above the baseline (`span` of the box).
    let axis = (descent / height).clamp(0.0, 1.0);
    let span = (line_above / height).max(f32::EPSILON);
    let fade = |u: f32| -> f32 {
        let p = (u - axis) / span * 100_000.0;
        let (sp, ep) = (r.start_pos as f32, r.end_pos as f32);
        let (sa, ea) = (r.start_alpha.clamp(0, 100_000) as f32, r.end_alpha.clamp(0, 100_000) as f32);
        if p <= sp {
            sa
        } else if p >= ep || ep <= sp {
            ea
        } else {
            sa + (ea - sa) * (p - sp) / (ep - sp)
        }
    };
    // The colour of the text's fill at the point `t` of its box from the top, down its middle.
    let color_at = |t: f32| -> Color {
        match fill {
            Fill::Solid(c) => *c,
            Fill::Linear { angle, stops, .. } if !stops.is_empty() => {
                let theta = (*angle as f32 / 60_000.0).to_radians();
                let (dx, dy) = (theta.cos(), theta.sin());
                let reach = (dx.abs() * width / 2.0 + dy.abs() * height / 2.0).max(f32::EPSILON);
                let along = (0.5 + (t - 0.5) * height * dy / (2.0 * reach)).clamp(0.0, 1.0);
                stop_color(stops, along)
            }
            Fill::Linear { stops, .. } | Fill::Path { stops, .. } => stops.first().map_or(base, |s| s.color),
            _ => base,
        }
    };
    let mut at: Vec<f32> = vec![0.0, 1.0, axis, axis + span * r.start_pos as f32 / 100_000.0, axis + span * r.end_pos as f32 / 100_000.0];
    if let Fill::Linear { angle, stops, .. } = fill {
        let theta = (*angle as f32 / 60_000.0).to_radians();
        let (dx, dy) = (theta.cos(), theta.sin());
        let reach = (dx.abs() * width / 2.0 + dy.abs() * height / 2.0).max(f32::EPSILON);
        if dy.abs() > f32::EPSILON {
            // Where each stop is down the text's middle, mirrored.
            at.extend(stops.iter().map(|s| 1.0 - (0.5 + (s.position as f32 / 100_000.0 - 0.5) * 2.0 * reach / (height * dy))));
        }
    }
    at.retain(|u| (0.0..=1.0).contains(u));
    at.sort_by(f32::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let stop = |u: f32, alpha_of: f32| {
        let c = color_at(1.0 - u);
        GradientStop { position: (u * 100_000.0).round() as u32, color: Color { alpha: Alpha::from_ooxml((c.alpha.ooxml() as f32 * alpha_of / 100_000.0).round() as i64), ..c } }
    };
    let mut stops: Vec<GradientStop> = Vec::new();
    for &u in &at {
        if u < axis {
            stops.push(stop(u, 0.0));
        } else if (u - axis).abs() < 1e-6 {
            // Nothing above the baseline: the fade starts there at once.
            stops.push(stop(u, 0.0));
            stops.push(stop(u, fade(u)));
        } else {
            stops.push(stop(u, fade(u)));
        }
    }
    Fill::Linear { angle: 5_400_000, scaled: false, stops }
}

/// The colour at `t` (0 to 1) of a gradient's stops, each channel and the alpha straight between the two stops round it.
fn stop_color(stops: &[GradientStop], t: f32) -> Color {
    let pos = t * 100_000.0;
    let (a, b) = match stops.iter().position(|s| s.position as f32 >= pos) {
        Some(0) => (stops[0], stops[0]),
        Some(i) => (stops[i - 1], stops[i]),
        None => (stops[stops.len() - 1], stops[stops.len() - 1]),
    };
    let span = b.position as f32 - a.position as f32;
    let f = if span > 0.0 { ((pos - a.position as f32) / span).clamp(0.0, 1.0) } else { 0.0 };
    let mix = |x: u32, y: u32| ((x as f32) * (1.0 - f) + (y as f32) * f).round() as u32;
    let (ca, cb) = (a.color.rgb.0, b.color.rgb.0);
    let rgb = ibis_doc_model::Rgb((mix(ca >> 16 & 255, cb >> 16 & 255) << 16) | (mix(ca >> 8 & 255, cb >> 8 & 255) << 8) | mix(ca & 255, cb & 255));
    let alpha = Alpha::from_ooxml(((a.color.alpha.ooxml() as f32) * (1.0 - f) + (b.color.alpha.ooxml() as f32) * f).round() as i64);
    Color { rgb, alpha, theme: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word_preset() -> Reflection {
        Reflection { blur: 6_350, start_alpha: 53_000, end_alpha: 300, start_pos: 0, end_pos: 35_500, distance: 0, direction: 5_400_000, fade_direction: 5_400_000, sx: 100_000, sy: -90_000, kx: 0, ky: 0, align: ibis_doc_model::TileAlign::BottomLeft, rot_with_shape: true }
    }

    #[test]
    fn the_reflection_is_mirrored_about_the_baseline_and_scaled_by_sy() {
        // word-art.docx: the lowest bar of 字 9.9 pt above the baseline is 8.91 pt below it in the reflection (Word: 8.83).
        let (_, y) = reflected_point(&word_preset(), (0.0, 100.0 - 9.9), 0.0, 100.0, 1.0);
        assert!((y - 108.91).abs() < 0.01, "{y}");
    }

    #[test]
    fn the_fade_starts_at_the_baseline_and_ends_at_end_pos_of_the_line_above_it() {
        // 游明朝 36 pt: ascent 2038, descent 598 of 2048; Word's line above the baseline the ascent and half its room, 395 of 2048.
        let (a, d) = (2038.0 / 2048.0 * 36.0, 598.0 / 2048.0 * 36.0);
        let above = (2038.0 + 395.0) / 2048.0 * 36.0;
        let Fill::Linear { stops, .. } = reflection_fill(&word_preset(), &Fill::Solid(Color::BLACK), Color::BLACK, a, d, above, 72.0) else { panic!() };
        let (_, height) = reflected_box(&word_preset(), a, d, 0.0, 1.0);
        let below = |s: &GradientStop| s.position as f32 / 100_000.0 * height - 0.9 * d;
        let first = stops.iter().find(|s| s.color.alpha.ooxml() > 0).unwrap();
        assert!(below(first).abs() < 0.01 && first.color.alpha.ooxml() == 53_000, "{stops:?}");
        let end = stops.iter().find(|s| s.color.alpha.ooxml() == 300).unwrap();
        // Word's fade reaches nothing at 14.1 pt below the baseline: 0.355 × 0.9 × 42.77 = 13.67.
        assert!((below(end) - 0.355 * 0.9 * above).abs() < 0.05, "{}", below(end));
        assert!(stops.iter().filter(|s| below(s) < -0.01).all(|s| s.color.alpha.ooxml() == 0), "nothing above the baseline: {stops:?}");
    }

    #[test]
    fn a_vertical_gradient_is_mirrored() {
        let dark = Color::opaque(ibis_doc_model::Rgb(0x500050));
        let light = Color::opaque(ibis_doc_model::Rgb(0xD080D0));
        let fill = Fill::Linear { angle: 5_400_000, scaled: false, stops: vec![GradientStop { position: 0, color: dark }, GradientStop { position: 100_000, color: light }] };
        let Fill::Linear { stops, .. } = reflection_fill(&word_preset(), &fill, dark, 30.0, 10.0, 32.0, 60.0) else { panic!() };
        // At the baseline the reflection has the text's colour at the descent line, near its light bottom.
        let at_axis = stops.iter().find(|s| s.color.alpha.ooxml() > 0).unwrap();
        assert_eq!(at_axis.color.rgb, stop_color(&[GradientStop { position: 0, color: dark }, GradientStop { position: 100_000, color: light }], 0.75).rgb);
    }

    #[test]
    fn the_fade_is_as_long_as_the_line_above_the_baseline_not_the_typefaces_box() {
        // メイリオ 48 pt in PowerPoint: ascent 2171, descent 901 of 2048; PowerPoint's line 1.2 × 48 pt, 2171/3072 of it above the baseline
        // (40.71 pt). PowerPoint's fade at endPos 90 % and sy -90 % reached 0 at 0.833 em × 0.81 = 32.0 pt below the baseline.
        let r = Reflection { end_pos: 90_000, ..word_preset() };
        let (a, d) = (2171.0 / 2048.0 * 48.0, 901.0 / 2048.0 * 48.0);
        let above = 1.2 * 48.0 * 2171.0 / 3072.0;
        let Fill::Linear { stops, .. } = reflection_fill(&r, &Fill::Solid(Color::BLACK), Color::BLACK, a, d, above, 100.0) else { panic!() };
        let (_, height) = reflected_box(&r, a, d, 0.0, 1.0);
        let end = stops.iter().find(|s| s.color.alpha.ooxml() == 300).unwrap();
        let below = end.position as f32 / 100_000.0 * height - 0.9 * d;
        // (0.9 × 0.9 × 40.71 = 32.97: within 2 % of PowerPoint's 32.39.)
        assert!((below / (0.833 * 0.81 * 48.0) - 1.0).abs() < 0.02, "{below}");
    }
}
