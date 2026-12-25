// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Typesetting and drawing a math formula ([`Math`]), for every format.
//!
//! [`typeset`] lays a formula out as a [`MathBox`]: its width, how far it
//! reaches above and below its baseline, and the pieces to draw (text and
//! rules), all in pixels at a font size. It measures text through a
//! closure, so the layout needs no window. [`paint`] draws a box.
//!
//! The spacing and sizes are plain typographic proportions of the font
//! size (the markup, ECMA-376 22.1, names the parts but gives no numbers).

use gpui_kit::*;
use ibis_doc_model::math::{FracKind, Math};

/// One thing to draw. `x` is from the box's left, `y` from its baseline
/// (down is positive).
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// `color`: the colour of its run (`Math::Colored`); none: the formula's.
    Text { x: f32, y: f32, text: String, size: f32, italic: bool, color: Option<ibis_doc_model::drawing::Rgb> },
    /// A filled rectangle.
    Rule { x: f32, y: f32, w: f32, h: f32, color: Option<ibis_doc_model::drawing::Rgb> },
    /// A straight line of a thickness.
    Line { x0: f32, y0: f32, x1: f32, y1: f32, t: f32, color: Option<ibis_doc_model::drawing::Rgb> },
    /// A glyph of the maths font by its number (a grown accent's variant or a part of its assembly, which no character names: #398), its
    /// origin at (`x`, `y`). `family` and `count` name the face it is a glyph of (its family and its number of glyphs): a renderer whose face
    /// of that family is another draws `fallback` there instead.
    Glyph { x: f32, y: f32, glyph: u16, size: f32, family: String, count: u16, fallback: String, color: Option<ibis_doc_model::drawing::Rgb> },
}

/// A typeset formula.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MathBox {
    pub width: f32,
    /// Above the baseline.
    pub ascent: f32,
    /// Below the baseline.
    pub descent: f32,
    pub pieces: Vec<Piece>,
}

impl MathBox {
    fn shifted(mut self, dx: f32, dy: f32) -> Vec<Piece> {
        for p in &mut self.pieces {
            match p {
                Piece::Text { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Piece::Rule { x, y, .. } | Piece::Glyph { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Piece::Line { x0, y0, x1, y1, .. } => {
                    *x0 += dx;
                    *x1 += dx;
                    *y0 += dy;
                    *y1 += dy;
                }
            }
        }
        self.pieces
    }

    fn put(&mut self, other: MathBox, dx: f32, dy: f32) {
        self.ascent = self.ascent.max(other.ascent - dy);
        self.descent = self.descent.max(other.descent + dy);
        self.width = self.width.max(dx + other.width);
        self.pieces.extend(other.shifted(dx, dy));
    }
}

/// A text's width, ascent and descent at a size (pixels), upright or italic.
pub(crate) type Measure<'a> = &'a mut dyn FnMut(&str, f32, bool) -> (f32, f32, f32);

// The proportions of the font size come from the maths font's MATH table (`math_font`). These are not in it: the space round a
// binary operator and a relation (TeX's medium and thick spaces are 4/18 and 5/18 of an em; the first is a little more
// here, as PowerPoint draws it), and the sizes of a matrix and of a stretched square bracket, measured on PowerPoint's.
/// The space on each side of a binary operator.
const OP_PAD: f32 = 0.26;
/// The space on each side of a relation (=, <, →…).
const REL_PAD: f32 = 0.278;

fn mx() -> &'static crate::math_font::MathMetrics {
    crate::math_font::metrics()
}

ibis_tls::thread_local! {
    /// Whether the formula being laid out is in script size (a superscript, a subscript, a limit): operators have no space
    /// round them there.
    static SCRIPTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether the formula being laid out is in cramped style (under a bar or a root, or in a subscript): its superscripts
    /// are raised less.
    static CRAMPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `f` with script size on.
fn scripted<T>(f: impl FnOnce() -> T) -> T {
    let before = SCRIPTED.with(|c| c.replace(true));
    let out = f();
    SCRIPTED.with(|c| c.set(before));
    out
}

/// `f` with cramped style on.
fn cramped<T>(f: impl FnOnce() -> T) -> T {
    let before = CRAMPED.with(|c| c.replace(true));
    let out = f();
    CRAMPED.with(|c| c.set(before));
    out
}

/// A combining mark or spacing accent, drawn over or under its base as an accent.
fn is_accent_char(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x20D0..=0x20FF | 0x2DC | 0x2C6 | 0x2C7 | 0x2D9 | 0xA8 | 0xB4 | 0x60 | 0xAF)
}

/// A non-combining horizontal stretch mark (`m:groupChr`, #399): drawn above or below the base's ink
/// (never overlapping the base like a combining accent over its own origin), stretched to the base's width.
fn is_stretch_mark(c: char) -> bool {
    matches!(c, '→' | '←' | '↔' | '⏜' | '⏝' | '⏞' | '⏟' | '⎴' | '⎵')
}

// Names of functions: upright, with a thin space before their argument.
// The names are `ibis_doc_model::latex::FUNCTION_NAMES` (#399: one list for the reader and the drawing).

fn is_operator(c: char) -> bool {
    matches!(c, '+' | '−' | '-' | '±' | '∓' | '×' | '÷' | '·' | '=' | '≠' | '≈' | '≤' | '≥' | '<' | '>' | '→' | '←' | '↔' | '⇒' | '⇔' | '∈' | '∉' | '⊂' | '⊆' | '∪' | '∩' | '∝' | '≡')
}

/// Lays `math` out at `size` pixels.
pub fn typeset(math: &Math, size: f32, measure: Measure) -> MathBox {
    let mut boxed = lay(math, size, false, measure);
    // The line of a formula is at least as high as the maths font's, and the font's leading higher than its highest part.
    boxed.ascent = (boxed.ascent + size * mx().leading).max(size * mx().ascent);
    boxed.descent = boxed.descent.max(size * mx().descent);
    boxed
}

/// How far the ink of `text` reaches above and below its baseline (of its size), as the maths font draws it. `None`: the
/// font has no glyph for some character, and the font's own ascent and descent stand.
fn ink_of(text: &str) -> Option<(f32, f32)> {
    let mut ascent = 0.0f32;
    let mut descent = 0.0f32;
    for c in text.chars().filter(|c| *c != ' ') {
        let (below, above) = mx().ink(c)?;
        ascent = ascent.max(above);
        descent = descent.max(below);
    }
    Some((ascent, descent))
}

fn text_box(text: &str, size: f32, italic: bool, measure: Measure) -> MathBox {
    text_box_as(text, text, size, italic, measure)
}

/// `shown` drawn, its ink taken from what `ink` is.
fn text_box_as(shown: &str, ink: &str, size: f32, italic: bool, measure: Measure) -> MathBox {
    let (w, mut a, mut d) = measure(shown, size, italic);
    let _ = ink;
    if let Some((ink_a, ink_d)) = ink_of(shown) {
        (a, d) = (ink_a * size, ink_d * size);
    }
    MathBox { width: w, ascent: a, descent: d, pieces: vec![Piece::Text { x: 0.0, y: 0.0, text: shown.to_string(), size, italic, color: None }] }
}

/// The italic letter `c` as the Unicode math italic (𝑥, 𝛼), which maths fonts draw with their own italic shapes and
/// spacing (what OMML stores for an italic variable); other characters stay as they are.
fn math_italic(c: char) -> char {
    let at = |base: u32, from: char| char::from_u32(base + (c as u32 - from as u32)).unwrap_or(c);
    match c {
        'h' => '\u{210E}',
        'ı' => '\u{1D6A4}',
        'a'..='z' => at(0x1D44E, 'a'),
        'A'..='Z' => at(0x1D434, 'A'),
        'α'..='ω' => at(0x1D6FC, 'α'),
        _ => c,
    }
}

/// `boxed` with the text in the colour `color` (a run's own colour).
fn colored(mut boxed: MathBox, color: ibis_doc_model::drawing::Rgb) -> MathBox {
    for piece in &mut boxed.pieces {
        // Only what has no colour of its own (a run inside keeps its own).
        match piece {
            Piece::Text { color: c, .. } | Piece::Rule { color: c, .. } | Piece::Line { color: c, .. } | Piece::Glyph { color: c, .. } if c.is_none() => *c = Some(color),
            _ => {}
        }
    }
    boxed
}

fn lay(math: &Math, size: f32, upright: bool, m: Measure) -> MathBox {
    match math {
        Math::Text(t) => lay_text(t, size, upright || ibis_doc_model::latex::is_function_name(t), m, false),
        Math::Colored { color, body } => colored(lay(body, size, upright, m), *color),
        Math::Row(items) => {
            // A leading + − ± of a text is a sign unless something comes before it (then it is a binary operator).
            let mut laid = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let after_operand = i > 0 && !items[i - 1].run_text().is_some_and(|t| t.chars().last().is_some_and(is_operator));
                laid.push(match item {
                    Math::Text(t) => lay_text(t, size, upright || ibis_doc_model::latex::is_function_name(t), m, after_operand),
                    Math::Colored { color, body } => match &**body {
                        Math::Text(t) => colored(lay_text(t, size, upright || ibis_doc_model::latex::is_function_name(t), m, after_operand), *color),
                        other => colored(lay(other, size, upright, m), *color),
                    },
                    other => lay(other, size, upright, m),
                });
            }
            lay_row(laid, size)
        }
        Math::Frac { num, den, kind } => match kind {
            FracKind::Linear => {
                let (n, d) = (lay(num, size, upright, m), lay(den, size, upright, m));
                lay_row(vec![n, text_box("/", size, false, m), d], size)
            }
            FracKind::Skew => {
                // The numerator above and before the slash, the denominator below and after it.
                let small = size * 0.85;
                let (n, d) = (lay(num, small, upright, m), lay(den, small, upright, m));
                let slash_w = size * 0.35;
                let mut out = MathBox::default();
                let (nw, dw) = (n.width, d.width);
                out.put(n, 0.0, -size * 0.4);
                out.pieces.push(Piece::Line { x0: nw + size * 0.02, y0: size * 0.3, x1: nw + size * 0.02 + slash_w, y1: -size * 1.0, t: size * mx().rule, color: None });
                out.ascent = out.ascent.max(size * 1.0);
                out.descent = out.descent.max(size * 0.3);
                out.put(d, nw + slash_w * 0.8, size * 0.45);
                out.width = nw + slash_w * 0.8 + dw;
                out
            }
            FracKind::Bar | FracKind::NoBar => {
                let bar = *kind == FracKind::Bar;
                let (n, d) = (lay(num, size, upright, m), cramped(|| lay(den, size, upright, m)));
                let w = n.width.max(d.width);
                let thick = if bar { (size * mx().rule).max(1.0) } else { 0.0 };
                let axis = size * mx().axis;
                let gap = size * mx().frac_gap;
                // Each part sits where the font says (display style), further away if it would come nearer than the least gap.
                let up = (size * mx().num_up).max(axis + thick / 2.0 + gap + n.descent);
                let down = (size * mx().den_down).max(thick / 2.0 - axis + gap + d.ascent);
                let mut out = MathBox { width: w, ..Default::default() };
                if bar {
                    out.pieces.push(Piece::Rule { x: 0.0, y: -axis - thick / 2.0, w, h: thick, color: None });
                }
                out.ascent = axis + thick / 2.0;
                out.descent = thick / 2.0 - axis;
                let (nw, dw) = (n.width, d.width);
                out.put(n, (w - nw) / 2.0, -up);
                out.put(d, (w - dw) / 2.0, down);
                out.width = w;
                out
            }
        },
        Math::Script { base, sub, sup } => {
            let glyph_base = base.run_text().is_some_and(|t| t.chars().count() == 1);
            let b = lay(base, size, upright, m);
            let small = size * mx().script;
            let bw = b.width;
            let basc = b.ascent;
            let bdesc = b.descent;
            let mut out = MathBox::default();
            out.put(b, 0.0, 0.0);
            let was_cramped = CRAMPED.with(std::cell::Cell::get);
            let sup_box = sup.as_ref().map(|s| scripted(|| lay(s, small, upright, m)));
            let sub_box = sub.as_ref().map(|s| scripted(|| cramped(|| lay(s, small, upright, m))));
            // How far the baselines of the scripts are from the base's. A single glyph as the base is not measured for its
            // height (as in TeX); a bigger base holds the script away from its edge.
            let mut up = sup_box.as_ref().map(|s| {
                let shift = size * if was_cramped { mx().sup_up_cramped } else { mx().sup_up };
                let mut u = shift.max(s.descent + size * mx().sup_bottom_min);
                if !glyph_base {
                    u = u.max(basc - small * mx().sup_drop);
                }
                u
            });
            let mut down = sub_box.as_ref().map(|s| {
                let mut v = (size * mx().sub_down).max(s.ascent - size * mx().sub_top_max);
                if !glyph_base {
                    v = v.max(bdesc + small * mx().sub_drop);
                }
                v
            });
            // Both: the scripts are kept apart by at least the gap the font names.
            if let (Some(u), Some(v), Some(sp), Some(sb)) = (up, down, sup_box.as_ref(), sub_box.as_ref()) {
                let gap = (u - sp.descent) - (sb.ascent - v);
                let least = size * mx().sub_sup_gap;
                if gap < least {
                    down = Some(v + (least - gap));
                    up = Some(u);
                }
            }
            let kern = size * mx().script_space;
            let mut x_end = bw;
            if let (Some(s), Some(u)) = (sup_box, up) {
                x_end = x_end.max(bw + s.width + kern);
                out.put(s, bw, -u);
            }
            if let (Some(s), Some(v)) = (sub_box, down) {
                x_end = x_end.max(bw + s.width + kern);
                out.put(s, bw, v);
            }
            out.width = x_end;
            out
        }
        Math::Radical { degree, body } => {
            let b = cramped(|| lay(body, size, upright, m));
            let bar = (size * mx().rad_rule).max(1.0);
            let pad = 0.0;
            let sign_w = size * mx().advance('√').unwrap_or(0.6);
            let top = b.ascent + size * mx().rad_gap + bar;
            let deg = degree.as_ref().map(|d| lay(d, size * 0.55, upright, m));
            let deg_w = deg.as_ref().map_or(0.0, |d| d.width);
            let x0 = (deg_w - size * 0.2).max(0.0);
            let mut out = MathBox::default();
            // The tick, the long stroke, and the bar over the body.
            let bottom = b.descent + size * 0.05;
            out.pieces.push(Piece::Line { x0, y0: -top * 0.45, x1: x0 + sign_w * 0.2, y1: -top * 0.5, t: bar, color: None });
            out.pieces.push(Piece::Line { x0: x0 + sign_w * 0.2, y0: -top * 0.5, x1: x0 + sign_w * 0.5, y1: bottom, t: bar * 1.5, color: None });
            out.pieces.push(Piece::Line { x0: x0 + sign_w * 0.5, y0: bottom, x1: x0 + sign_w, y1: -top + bar / 2.0, t: bar, color: None });
            out.pieces.push(Piece::Rule { x: x0 + sign_w, y: -top, w: b.width + pad * 2.0, h: bar, color: None });
            out.width = x0 + sign_w;
            out.ascent = top;
            out.descent = bottom;
            let bw = b.width;
            out.put(b, x0 + sign_w + pad, 0.0);
            out.width = x0 + sign_w + pad * 2.0 + bw;
            if let Some(d) = deg {
                out.put(d, 0.0, -(top * 0.55));
            }
            out
        }
        Math::Nary { op, sub, sup, body, stacked } => {
            let integral = !ibis_doc_model::math::stacked_by_default(op);
            let first = op.chars().next();
            // Use the maths font's OpenType MATH display variant directly when available (Cambria Math / STIX Two Math):
            // its advance width, ink box, and italic correction govern limit placement without ad-hoc factors (#403 R9).
            let (o, glyph_below, ink_top, ink_bottom, ic) = match (first.and_then(|c| mx().big_operator(c)), mx().family(), mx().glyph_count()) {
                (Some(b), Some(family), Some(count)) => {
                    let ow = size * b.variant_advance;
                    let above = size * b.variant_above;
                    let below = size * b.variant_below;
                    let pieces = vec![Piece::Glyph {
                        x: 0.0,
                        y: 0.0,
                        glyph: b.variant_glyph,
                        size,
                        family: family.to_string(),
                        count,
                        fallback: op.clone(),
                        color: None,
                    }];
                    (MathBox { width: ow, ascent: above, descent: below, pieces }, 0.0, above, below, size * b.variant_italic_correction)
                }
                _ => {
                    // Fallback when no OpenType MATH display variant exists: scale the base glyph (and compose double/triple integrals).
                    let (scale, ink_below, ink_above, centre_em) = (2.0, 0.21, 0.7, if integral { 0.19 } else { mx().axis });
                    let big = size * scale;
                    let centre = size * centre_em;
                    let (glyph, copies) = match op.as_str() {
                        "∬" => ("∫", 2),
                        "∭" => ("∫", 3),
                        "∯" => ("∮", 2),
                        "∰" => ("∮", 3),
                        other => (other, 1),
                    };
                    let o = if copies > 1 {
                        let one = text_box(glyph, big, false, m);
                        let step = one.width * 0.62;
                        let mut combined = MathBox { width: step * (copies - 1) as f32 + one.width, ascent: one.ascent, descent: one.descent, pieces: Vec::new() };
                        for k in 0..copies {
                            combined.pieces.extend(one.clone().shifted(step * k as f32, 0.0));
                        }
                        combined
                    } else {
                        text_box_as(op, "", big, false, m)
                    };
                    let glyph_below = (ink_above - ink_below) / 2.0 * big - centre;
                    let ink_top = centre + (ink_above + ink_below) / 2.0 * big;
                    let ink_bottom = (ink_above + ink_below) / 2.0 * big - centre;
                    let ic = first.map_or(0.0, |c| big * mx().italic_correction(c));
                    (o, glyph_below, ink_top, ink_bottom, ic)
                }
            };
            let small = size * mx().script;
            let (s, u) = (sub.as_ref().map(|s| scripted(|| cramped(|| lay(s, small, upright, m)))), sup.as_ref().map(|s| scripted(|| lay(s, small, upright, m))));
            let mut out = MathBox::default();
            let ow = o.width;
            if *stacked {
                // Limits centred over and under the sign, at the least distances the font names.
                // Per OpenType MATH (MathItalicsCorrectionInfo), slanted large operators shift upper limits by +ic/2 and lower limits by -ic/2.
                let half_ic = ic / 2.0;
                let center_base = ow / 2.0;
                let left_u = u.as_ref().map_or(0.0, |b| center_base + half_ic - b.width / 2.0);
                let left_s = s.as_ref().map_or(0.0, |b| center_base - half_ic - b.width / 2.0);
                let shift_x = (-left_u.min(left_s).min(0.0)).max(0.0);
                out.put(o, shift_x, glyph_below);
                let mut w = shift_x + ow;
                if let Some(u) = u {
                    let x = shift_x + left_u;
                    let uw = u.width;
                    let dy = -(ink_top + (size * mx().upper_rise).max(size * mx().upper_gap + u.descent));
                    out.put(u, x, dy);
                    w = w.max(x + uw);
                }
                if let Some(s) = s {
                    let x = shift_x + left_s;
                    let sw = s.width;
                    let dy = ink_bottom + (size * mx().lower_drop).max(size * mx().lower_gap + s.ascent);
                    out.put(s, x, dy);
                    w = w.max(x + sw);
                }
                out.width = w;
            } else {
                // Subscript/superscript limits beside the operator (OpenType MATH MathItalicsCorrectionInfo, #403 R9):
                // superscript starts at the operator's advance width (`ow`); subscript is tucked left by the variant's italic correction (`ow - ic`).
                out.put(o, 0.0, glyph_below);
                let mut w = ow;
                if let Some(u) = u {
                    let x = ow;
                    w = w.max(x + u.width);
                    out.put(u, x, -(ink_top - size * mx().sup_drop));
                }
                if let Some(s) = s {
                    let x = (ow - ic).max(0.0);
                    w = w.max(x + s.width);
                    out.put(s, x, ink_bottom);
                }
                out.width = w;
            }
            let b = lay(body, size, upright, m);
            let x = out.width + size * if *stacked { 0.09 } else { 0.04 };
            let bw = b.width;
            out.put(b, x, 0.0);
            out.width = x + bw;
            out
        }
        Math::Delimited { open, close, sep, items } => {
            let mut inner = MathBox::default();
            let parts: Vec<MathBox> = items.iter().map(|i| lay(i, size, upright, m)).collect();
            let sep_box = if items.len() > 1 && !sep.is_empty() { Some(text_box(sep, size, false, m)) } else { None };
            let mut x = 0.0;
            for (i, p) in parts.into_iter().enumerate() {
                if i > 0 && let Some(s) = &sep_box {
                    let w = s.width;
                    inner.put(s.clone(), x + size * 0.1, 0.0);
                    x += w + size * 0.2;
                }
                let w = p.width;
                inner.put(p, x, 0.0);
                x += w;
            }
            inner.width = x;
            brackets(inner, open, close, size, m)
        }
        Math::Function { name, arg } => {
            let n = lay(name, size, true, m);
            let a = lay(arg, size, upright, m);
            // A thin space (3/18 of the size, TeX's) between the name and what it is applied to.
            let space = MathBox { width: size * 3.0 / 18.0, ..Default::default() };
            lay_row(vec![n, space, a], size)
        }
        Math::Mark { base, mark, over } => {
            let b = lay(base, size, upright, m);
            let base_attach = single_letter(base, upright).and_then(|c| mx().top_accent_x(c)).map(|x| x * size);
            let _small = size * 0.8;
            let w = b.width;
            let mut out = MathBox::default();
            let (ba, bd) = (b.ascent, b.descent);
            out.put(b, 0.0, 0.0);
            // An overbar or an underbar (`m:bar`; U+0305 is an accent, `m:acc`, as Word holds `\bar`: #398): the rule at the font's gap from the
            // base's ink (the box of a text is its ink), its thickness, and the space the font keeps beyond it.
            let overline = matches!(mark.as_str(), "\u{332}" | "‾" | "¯" | "_");
            let single_mark = (mark.chars().count() == 1).then(|| mark.chars().next()).flatten();
            let grown = (*over).then_some(single_mark).flatten().filter(|c| matches!(*c as u32, 0x300..=0x36F | 0x20D0..=0x20FF));
            if overline {
                let mx = mx();
                let (y, rule) = if *over { (-(ba + size * (mx.overbar_gap + mx.overbar_rule)), mx.overbar_rule) } else { (bd + size * mx.underbar_gap, mx.underbar_rule) };
                out.put(MathBox { width: w, pieces: vec![Piece::Rule { x: 0.0, y: 0.0, w, h: size * rule, color: None }], ..Default::default() }, 0.0, y);
                if *over {
                    out.ascent = out.ascent.max(-y + size * mx.overbar_extra);
                } else {
                    out.descent = out.descent.max(y + size * (mx.underbar_rule + mx.underbar_extra));
                }
            } else if let Some(c) = single_mark.filter(|c| is_stretch_mark(*c)) {
                // Non-combining horizontal stretch mark (`m:groupChr`, e.g. `\overrightarrow{AB}`, #399):
                // placed clear of the base's ink (never overlapping it as a combining accent would), stretched to `w`.
                let gap = size * if *over { mx().overbar_gap } else { mx().underbar_gap };
                if let (Some(family), Some(count), Some(glyphs)) = (mx().family().map(str::to_string), mx().glyph_count(), mx().horizontal_accent(c, w / size)) {
                    let gw = (glyphs.x1 - glyphs.x0) * size;
                    let total_w = w.max(gw);
                    if gw > w {
                        let shift = (gw - w) / 2.0;
                        let moved = std::mem::take(&mut out);
                        out = MathBox { width: moved.width, ascent: moved.ascent, descent: moved.descent, pieces: moved.shifted(shift, 0.0) };
                    }
                    let x = (total_w - gw) / 2.0 - glyphs.x0 * size;
                    let pieces = glyphs.parts.iter().map(|(glyph, at)| Piece::Glyph { x: at * size, y: 0.0, glyph: *glyph, size, family: family.clone(), count, fallback: c.to_string(), color: None }).collect();
                    let ink_h = (glyphs.above + glyphs.below).max(0.0) * size;
                    if *over {
                        let dy = -(ba + gap + glyphs.below * size);
                        out.put(MathBox { width: 0.0, ascent: glyphs.above * size, descent: glyphs.below.max(0.0) * size, pieces }, x, dy);
                        out.ascent = out.ascent.max(ba + gap + ink_h);
                    } else {
                        let dy = bd + gap + glyphs.above * size;
                        out.put(MathBox { width: 0.0, ascent: glyphs.above.max(0.0) * size, descent: glyphs.below * size, pieces }, x, dy);
                        out.descent = out.descent.max(bd + gap + ink_h);
                    }
                    out.width = total_w;
                } else {
                    let g = text_box_as(&c.to_string(), "", size, false, m);
                    let gw = g.width;
                    let total_w = w.max(gw);
                    if gw > w {
                        let shift = (gw - w) / 2.0;
                        let moved = std::mem::take(&mut out);
                        out = MathBox { width: moved.width, ascent: moved.ascent, descent: moved.descent, pieces: moved.shifted(shift, 0.0) };
                    }
                    let x = (total_w - gw) / 2.0;
                    let (ga, gd) = (g.ascent, g.descent);
                    if *over {
                        let dy = -(ba + gap + gd);
                        out.put(g, x, dy);
                        out.ascent = out.ascent.max(ba + gap + ga + gd);
                    } else {
                        let dy = bd + gap + ga;
                        out.put(g, x, dy);
                        out.descent = out.descent.max(bd + gap + ga + gd);
                    }
                    out.width = total_w;
                }
            } else if let Some((c, family, count, glyphs)) = grown.and_then(|c| {
                // A combining accent over its base, the font's own glyph of it: over a base of more than one character, grown with the
                // font's horizontal variants and assembly to the base's width (OpenType MATH, MathVariants: "stretching accents like tilde
                // when they are put over several characters"). Over one character, the widest symmetric span around its top-accent
                // attachment that stays inside `[0, adv]` (`2 * min(a, adv - a)`, using the glyph's own advance without italic
                // correction), matching Word's single-letter variant selection (#398).
                let target = match single_letter(base, upright) {
                    Some(ch) => match (mx().advance(ch), mx().top_accent_x(ch)) {
                        (Some(adv), Some(a)) => (2.0 * a.min(adv - a)).max(0.0),
                        _ => w / size,
                    },
                    None => w / size,
                };
                Some((c, mx().family()?.to_string(), mx().glyph_count()?, mx().horizontal_accent(c, target)?))
            }) {
                let lift = (ba - size * mx().accent_base_height).max(0.0);
                let x = base_attach.unwrap_or(w / 2.0) - glyphs.attach * size;
                let pieces = glyphs.parts.iter().map(|(glyph, at)| Piece::Glyph { x: at * size, y: 0.0, glyph: *glyph, size, family: family.clone(), count, fallback: c.to_string(), color: None }).collect();
                out.put(MathBox { width: 0.0, ascent: glyphs.above * size, descent: 0.0, pieces }, x, -lift);
                out.ascent = out.ascent.max(lift + glyphs.above * size);
                out.width = out.width.max(w);
            } else if mark.chars().count() == 1 && mark.chars().next().is_some_and(is_accent_char) {
                // An accent: the maths font's own glyph (a combining mark: it stands over its origin), centred on the base and
                // lifted when the base is higher than the font's accent base height.
                let c = mark.chars().next().unwrap_or(' ');
                // A combining mark drawn alone is not placed where its shape says: its spacing look-alike is drawn instead.
                let c = match c {
                    '\u{300}' => '`',
                    '\u{301}' => '\u{B4}',
                    '\u{302}' => '\u{2C6}',
                    '\u{303}' => '\u{2DC}',
                    '\u{304}' => '\u{AF}',
                    '\u{306}' => '\u{2D8}',
                    '\u{307}' => '\u{2D9}',
                    '\u{308}' => '\u{A8}',
                    '\u{30C}' => '\u{2C7}',
                    other => other,
                };
                if let (Some((below, above)), Some((x0, x1))) = (mx().ink(c), mx().ink_x(c)) {
                    let lift = if *over { (ba - size * mx().accent_base_height).max(0.0) } else { 0.0 };
                    let g = text_box_as(&c.to_string(), "", size, false, m);
                    // The accent's attachment point (its own, or the middle of its ink) over the base's (the glyph's, when the base is one letter; else the middle of its width): #398.
                    let hold = mx().top_accent_x(c).unwrap_or((x0 + x1) / 2.0) * size;
                    let x = base_attach.unwrap_or(w / 2.0) - hold;
                    if *over {
                        out.put(MathBox { width: 0.0, ascent: above * size, descent: 0.0, pieces: g.pieces }, x, -lift);
                        out.ascent = out.ascent.max(lift + above * size);
                    } else {
                        let drop = bd + size * 0.05 + above * size;
                        out.put(MathBox { width: 0.0, ascent: 0.0, descent: below * size, pieces: g.pieces }, x, drop);
                        out.descent = out.descent.max(drop + below.max(0.0) * size);
                    }
                }
                out.width = out.width.max(w);
            } else {
                // A limit (`lim` over x→0): at script size, centred under or over the base, at the distances the font names.
                // Never propagate an upright function name's `upright = true` into its limit variables (#399 T3d1-d4).
                let limit = if mark.starts_with("█(") && mark.ends_with(')') {
                    scripted(|| lay(&ibis_doc_model::math::parse_linear(mark), size * mx().script, false, m))
                } else {
                    scripted(|| lay_text(mark, size * mx().script, false, m, false))
                };
                let lw = limit.width;
                let at = (w - lw) / 2.0;
                if at < 0.0 {
                    // The limit is wider than the base: the base moves right to be centred over it.
                    let moved = std::mem::take(&mut out);
                    out = MathBox { width: moved.width, ascent: moved.ascent, descent: moved.descent, pieces: moved.shifted(-at, 0.0) };
                }
                if *over {
                    let dy = -((size * mx().upper_rise).max(ba + size * mx().upper_gap + limit.descent));
                    out.put(limit, at.max(0.0), dy);
                } else {
                    let dy = (size * mx().lower_drop).max(bd + size * mx().lower_gap + limit.ascent);
                    out.put(limit, at.max(0.0), dy);
                }
                out.width = out.width.max(w).max(lw);
            }
            out
        }
        Math::EqArray(rows) => {
            // Each row split where its `&` is: the left parts end at one place, the right parts begin there.
            let parts: Vec<(MathBox, MathBox)> = rows
                .iter()
                .map(|r| {
                    let (left, right) = split_at_marker(r);
                    (lay(&left, size, upright, m), lay(&right, size, upright, m))
                })
                .collect();
            let left_width = parts.iter().map(|(l, _)| l.width).fold(0.0, f32::max);
            let gap = size * 0.3;
            let heights: Vec<(f32, f32)> = parts.iter().map(|(l, r)| (l.ascent.max(r.ascent).max(size * 0.7), l.descent.max(r.descent).max(size * 0.2))).collect();
            let total: f32 = heights.iter().map(|(a, d)| a + d).sum::<f32>() + gap * parts.len().saturating_sub(1) as f32;
            let mut y = -(total / 2.0) - size * mx().axis;
            let mut out = MathBox::default();
            let mut width = left_width;
            for (i, (l, r)) in parts.into_iter().enumerate() {
                let (a, d) = heights[i];
                y += a;
                let lw = l.width;
                let rw = r.width;
                out.put(l, left_width - lw, y);
                out.put(r, left_width, y);
                width = width.max(left_width + rw);
                y += d + gap;
            }
            out.width = width;
            out
        }
        Math::Matrix(rows) => {
            let cells: Vec<Vec<MathBox>> = rows.iter().map(|r| r.iter().map(|c| lay(c, size, upright, m)).collect()).collect();
            let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
            let widths: Vec<f32> = (0..columns).map(|c| cells.iter().filter_map(|r| r.get(c)).map(|b| b.width).fold(0.0, f32::max)).collect();
            let col_gap = size;
            let mut out = MathBox::default();
            // Each row's height above and below its baseline, and the baselines' distances (at least 1.167 of the size).
            let heights: Vec<(f32, f32)> = cells.iter().map(|r| (r.iter().map(|b| b.ascent).fold(size * 0.68, f32::max), r.iter().map(|b| b.descent).fold(0.0, f32::max))).collect();
            let pitches: Vec<f32> = (1..cells.len()).map(|i| (size * 1.167).max(heights[i - 1].1 + heights[i].0 + size * 0.17)).collect();
            let total = heights.first().map_or(0.0, |h| h.0) + pitches.iter().sum::<f32>() + heights.last().map_or(0.0, |h| h.1);
            // Centred on the axis.
            let mut y = -(total / 2.0) - size * mx().axis + heights.first().map_or(0.0, |h| h.0);
            for (r, row) in cells.into_iter().enumerate() {
                if r > 0 {
                    y += pitches[r - 1];
                }
                let mut x = 0.0;
                for (c, cell) in row.into_iter().enumerate() {
                    let cw = cell.width;
                    out.put(cell, x + (widths[c] - cw) / 2.0, y);
                    x += widths[c] + col_gap;
                }
            }
            out.width = widths.iter().sum::<f32>() + col_gap * columns.saturating_sub(1) as f32;
            out
        }
    }
}

/// The glyph a base of one letter is drawn with (the Unicode math italic of a letter that is italic), for the accent over it to take its attachment point from.
fn single_letter(base: &Math, upright: bool) -> Option<char> {
    // A loop, not a recursion: it goes down a row of one item or a colour to what is inside.
    let mut base = base;
    loop {
        match base {
            Math::Text(t) => {
                let mut chars = t.chars();
                let c = chars.next().filter(|_| chars.next().is_none())?;
                return Some(if !upright && (c.is_ascii_alphabetic() || matches!(c, 'α'..='ω')) { math_italic(c) } else { c });
            }
            Math::Row(items) if items.len() == 1 => base = &items[0],
            Math::Colored { body, .. } => base = body,
            _ => return None,
        }
    }
}

/// A row of an equation array split at its `&` (the part before it and the part after; all of it before when there is none).
fn split_at_marker(row: &Math) -> (Math, Math) {
    let items: Vec<Math> = match row {
        Math::Row(v) => v.clone(),
        other => vec![other.clone()],
    };
    for (i, item) in items.iter().enumerate() {
        if let Math::Text(t) = item
            && let Some((before, after)) = t.split_once('&')
        {
            let mut left: Vec<Math> = items[..i].to_vec();
            if !before.is_empty() {
                left.push(Math::Text(before.to_string()));
            }
            let mut right: Vec<Math> = Vec::new();
            if !after.is_empty() {
                right.push(Math::Text(after.to_string()));
            }
            right.extend(items[i + 1..].iter().cloned());
            return (Math::Row(left), Math::Row(right));
        }
    }
    (row.clone(), Math::Row(Vec::new()))
}

fn lay_text(t: &str, size: f32, upright: bool, m: Measure, after_operand: bool) -> MathBox {
    // Letters are italic; digits, operators and the rest upright.
    let mut items = Vec::new();
    let mut run = String::new();
    let mut italic = false;
    let flush = |run: &mut String, italic: bool, items: &mut Vec<MathBox>, m: Measure| {
        if !run.is_empty() {
            if italic {
                let shown: String = run.chars().map(math_italic).collect();
                let mut boxed = text_box_as(&shown, run, size, false, m);
                // The slant of the last letter leans over what comes next (the italic correction).
                boxed.width += size * run.chars().last().map_or(0.0, |c| mx().italic_correction(math_italic(c)));
                items.push(boxed);
            } else {
                items.push(text_box(run, size, false, m));
            }
            run.clear();
        }
    };
    // Whether what came before can be an operand: then an operator is binary (with space round it), else it is a sign.
    let mut operand = after_operand;
    for c in t.chars() {
        let it = !upright && c.is_alphabetic() && c.is_ascii_alphabetic() || (!upright && matches!(c, 'α'..='ω' | 'ϕ' | 'ϑ' | 'ϵ'));
        if it != italic {
            flush(&mut run, italic, &mut items, m);
            italic = it;
        }
        if c == '\u{a0}' {
            // A no-break space typed in a formula is as wide as the size (measured on PowerPoint's).
            flush(&mut run, italic, &mut items, m);
            items.push(MathBox { width: size, ..Default::default() });
            continue;
        }
        if is_operator(c) {
            flush(&mut run, italic, &mut items, m);
            items.push(text_box(&c.to_string(), size, false, m));
            // Space around a binary operator or a relation, none round a sign.
            let last = items.pop().expect("the operator");
            let relation = matches!(c, '=' | '≠' | '≈' | '≤' | '≥' | '<' | '>' | '→' | '←' | '↔' | '⇒' | '⇔' | '∈' | '∉' | '⊂' | '⊆' | '∝' | '≡');
            let sign = !operand && matches!(c, '+' | '−' | '-' | '±' | '∓');
            let pad = if sign && !relation || SCRIPTED.with(std::cell::Cell::get) { 0.0 } else if relation { size * REL_PAD } else { size * OP_PAD };
            items.push(MathBox { width: last.width + 2.0 * pad, ascent: last.ascent, descent: last.descent, pieces: last.shifted(pad, 0.0) });
            operand = false;
        } else {
            run.push(c);
            operand = true;
        }
    }
    flush(&mut run, italic, &mut items, m);
    lay_row(items, size)
}

fn lay_row(items: Vec<MathBox>, _size: f32) -> MathBox {
    let mut out = MathBox::default();
    let mut x = 0.0;
    for b in items {
        let w = b.width;
        out.put(b, x, 0.0);
        x += w;
    }
    out.width = x;
    out
}

/// A bracket pair around `inner`, drawn tall enough for it.
fn brackets(inner: MathBox, open: &str, close: &str, size: f32, m: Measure) -> MathBox {
    // What the brackets span is kept symmetric about the maths axis (the greater reach above or below it, twice).
    let axis = size * mx().axis;
    let height = 2.0 * (inner.ascent - axis).max(inner.descent + axis);
    // A bracket grows when what it holds is higher than the font's `DelimitedSubFormulaMinHeight`: then it is the font's
    // variant that is the first at least as high as what it holds.
    let own = mx().ink('(').map_or(0.93, |(below, above)| below + above);
    let grown = height / (size * own);
    let scale = if height > size * mx().delimited_min { open.chars().next().and_then(|c| mx().delimiter_scale(c, height / size)).unwrap_or(grown) } else { 1.0 };
    let bs = size * scale;
    let mut out = MathBox::default();
    let mut x = 0.0;
    let (top, bottom) = (-inner.ascent, inner.descent);
    let place = |glyph: &str, out: &mut MathBox, x: &mut f32, m: Measure| {
        if glyph.is_empty() {
            return;
        }
        // A tall square bracket is drawn as a stem with two short serifs, as the maths font's stretched one is (a scaled glyph
        // would be heavy and wide).
        if scale > 1.2 && (glyph == "[" || glyph == "]") {
            let (stem, serif, w) = (size * 0.11, size * 0.055, size * 0.33);
            let (stem_x, serif_x) = if glyph == "[" { (*x + size * 0.11, *x + size * 0.11) } else { (*x + w - size * 0.11 - stem, *x + w - size * 0.11 - size * 0.22) };
            out.pieces.push(Piece::Rule { x: stem_x, y: top, w: stem, h: bottom - top, color: None });
            out.pieces.push(Piece::Rule { x: serif_x, y: top, w: size * 0.22, h: serif, color: None });
            out.pieces.push(Piece::Rule { x: serif_x, y: bottom - serif, w: size * 0.22, h: serif, color: None });
            out.ascent = out.ascent.max(-top);
            out.descent = out.descent.max(bottom);
            *x += w;
            return;
        }
        let g = text_box(glyph, bs, false, m);
        let w = g.width;
        // The glyph's ink centred on the axis.
        let ink_centre = glyph.chars().next().and_then(|c| mx().ink(c)).map_or(axis / bs.max(1.0), |(below, above)| (above - below) / 2.0);
        out.put(g, *x, -axis + ink_centre * bs);
        *x += w;
    };
    place(open, &mut out, &mut x, m);
    let iw = inner.width;
    out.put(inner, x, 0.0);
    x += iw;
    place(close, &mut out, &mut x, m);
    out.width = x;
    out
}

/// Draws `boxed` with its baseline at `origin` (the left end).
pub fn paint(boxed: &MathBox, origin: Point<Pixels>, color: Hsla, font: &Font, window: &mut Window, cx: &mut App) {
    for piece in &boxed.pieces {
        match piece {
            Piece::Text { x, y, text, size, italic, color: own } => {
                let color = own.map_or(color, |c| crate::shape_view::hsla(ibis_doc_model::Color::opaque(c)));
                let mut f = font.clone();
                if *italic {
                    f.style = FontStyle::Italic;
                }
                let run = TextRun { len: text.len(), font: f, color, background_color: None, underline: None, strikethrough: None };
                let shaped = window.text_system().shape_line(text.clone().into(), px(*size), &[run], None);
                let at = point(origin.x + px(*x), origin.y + px(*y) - shaped.ascent);
                let _ = shaped.paint(at, px(*size * 1.2), gpui_kit::TextAlign::Left, None, window, cx);
            }
            Piece::Rule { x, y, w, h, color: own } => {
                let color = own.map_or(color, |c| crate::shape_view::hsla(ibis_doc_model::Color::opaque(c)));
                window.paint_quad(fill(Bounds::new(point(origin.x + px(*x), origin.y + px(*y)), size(px(*w), px(*h))), color));
            }
            Piece::Line { x0, y0, x1, y1, t, color: own } => {
                let color = own.map_or(color, |c| crate::shape_view::hsla(ibis_doc_model::Color::opaque(c)));
                let mut path = Path::new(point(origin.x + px(*x0), origin.y + px(*y0)));
                // A thin parallelogram along the line.
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt().max(0.001);
                let (nx, ny) = (-dy / len * t / 2.0, dx / len * t / 2.0);
                let p = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
                path.line_to(p(x1 + nx, y1 + ny));
                path.line_to(p(x1 - nx, y1 - ny));
                path.line_to(p(x0 - nx, y0 - ny));
                path.line_to(p(x0 + nx, y0 + ny));
                window.paint_path(path, color);
            }
            Piece::Glyph { x, y, glyph, size, family, count, fallback, color: own } => {
                let color = own.map_or(color, |c| crate::shape_view::hsla(ibis_doc_model::Color::opaque(c)));
                let at = (f32::from(origin.x) + x, f32::from(origin.y) + y);
                match glyph_face(family, *count, window) {
                    Some(id) => crate::rich_text::paint_glyph_at(window, at, 0.0, id, gpui_kit::GlyphId(u32::from(*glyph)), *size, color, None),
                    None => {
                        let run = TextRun { len: fallback.len(), font: font.clone(), color, background_color: None, underline: None, strikethrough: None };
                        let shaped = window.text_system().shape_line(fallback.clone().into(), px(*size), &[run], None);
                        let _ = shaped.paint(point(px(at.0), px(at.1) - shaped.ascent), px(*size * 1.2), gpui_kit::TextAlign::Left, None, window, cx);
                    }
                }
            }
        }
    }
}

/// The font of the text system that is the face `family` with `count` glyphs (a glyph piece's: #398); `None` when its face of that family
/// is another one (or none).
pub fn glyph_face(family: &str, count: u16, window: &Window) -> Option<gpui_kit::FontId> {
    let system = window.text_system();
    let id = system.resolve_font(&gpui_kit::font(family.to_string()));
    let (data, index) = system.font_data(id)?;
    let face = ttf_parser::Face::parse(&data, index).ok()?;
    (face.number_of_glyphs() == count).then_some(id)
}

/// A measure that uses a text system with `font`.
pub(crate) fn text_measure<'a>(font: Font, text_system: &'a gpui_kit::WindowTextSystem) -> impl FnMut(&str, f32, bool) -> (f32, f32, f32) + 'a {
    move |text, size, italic| {
        let mut f = font.clone();
        if italic {
            f.style = FontStyle::Italic;
        }
        let run = TextRun { len: text.len(), font: f, color: black(), background_color: None, underline: None, strikethrough: None };
        let shaped = text_system.shape_line(text.to_string().into(), px(size), &[run], None);
        (f32::from(shaped.width), f32::from(shaped.ascent), f32::from(shaped.descent))
    }
}

/// A measure that uses the window's text system with `font`.
pub fn window_measure<'a>(font: Font, window: &'a mut Window) -> impl FnMut(&str, f32, bool) -> (f32, f32, f32) + 'a {
    move |text, size, italic| {
        let mut f = font.clone();
        if italic {
            f.style = FontStyle::Italic;
        }
        let run = TextRun { len: text.len(), font: f, color: black(), background_color: None, underline: None, strikethrough: None };
        let shaped = window.text_system().shape_line(text.to_string().into(), px(size), &[run], None);
        (f32::from(shaped.width), f32::from(shaped.ascent), f32::from(shaped.descent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn t(s: &str) -> Box<Math> {
        Box::new(Math::Text(s.to_string()))
    }

    fn fake(text: &str, size: f32, _italic: bool) -> (f32, f32, f32) {
        (text.chars().count() as f32 * size * 0.5, size * 0.8, size * 0.2)
    }

    #[test]
    fn a_fraction_has_its_numerator_above_and_denominator_below_the_bar() {
        let b = typeset(&Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Bar }, 20.0, &mut fake);
        let y_of = |s: &str| b.pieces.iter().find_map(|p| match p {
            Piece::Text { text, y, .. } if text == s => Some(*y),
            _ => None,
        }).unwrap();
        let bar = b.pieces.iter().find_map(|p| match p { Piece::Rule { y, .. } => Some(*y), _ => None }).unwrap();
        let (a, b2) = (math_italic('a').to_string(), math_italic('b').to_string());
        assert!(y_of(&a) < bar && bar < y_of(&b2) - 20.0 * 0.6, "num {} bar {} den {}", y_of(&a), bar, y_of(&b2));
        assert!(b.ascent > 0.0 && b.descent > 0.0);
    }

    #[test]
    fn a_superscript_is_smaller_and_raised() {
        let b = typeset(&Math::Script { base: t("x"), sub: None, sup: Some(t("2")) }, 20.0, &mut fake);
        let sup = b.pieces.iter().find_map(|p| match p { Piece::Text { text, y, size, .. } if text == "2" => Some((*y, *size)), _ => None }).unwrap();
        assert!(sup.0 < 0.0 && sup.1 < 20.0);
        assert!(b.width > 10.0);
    }

    #[test]
    fn a_row_puts_its_items_side_by_side_with_space_round_an_operator() {
        let b = typeset(&Math::Text("a=b".into()), 20.0, &mut fake);
        // a and b (10 each, and what an italic letter leans over what follows) and = (10 + 2 * the relation's space).
        let lean_a = 20.0 * mx().italic_correction(math_italic('a'));
        let lean_b = 20.0 * mx().italic_correction(math_italic('b'));
        assert!((b.width - (30.0 + lean_a + lean_b + 2.0 * 20.0 * REL_PAD)).abs() < 0.01, "{}", b.width);
        // A sign at the start has no space round it; after something it is an operator.
        assert!((typeset(&Math::Text("−b".into()), 20.0, &mut fake).width - (20.0 + lean_b)).abs() < 0.01);
        let after = typeset(&Math::Row(vec![Math::Text("a".into()), Math::Text("−b".into())]), 20.0, &mut fake).width;
        assert!((after - (30.0 + lean_a + lean_b + 2.0 * 20.0 * OP_PAD)).abs() < 0.01, "{after}");
    }

    #[test]
    fn an_equation_array_lines_its_rows_up_at_the_marker() {
        let rows = Math::EqArray(vec![Math::Text("x&=1".into()), Math::Text("yyyy&=2".into())]);
        let b = typeset(&rows, 20.0, &mut fake);
        let eq_x: Vec<f32> = b.pieces.iter().filter_map(|p| match p { Piece::Text { x, text, .. } if text.contains('=') => Some(*x), _ => None }).collect();
        assert_eq!(eq_x.len(), 2);
        assert!((eq_x[0] - eq_x[1]).abs() < 0.01, "the = of the rows is at one place: {eq_x:?}");
    }

    #[test]
    fn a_sum_stacks_its_limits_and_a_matrix_has_its_cells_in_columns() {
        let sum = typeset(&Math::Nary { op: "∑".into(), sub: Some(t("i")), sup: Some(t("n")), body: t("x"), stacked: true }, 20.0, &mut fake);
        assert!(sum.ascent > 20.0 && sum.descent > 4.0);
        let m = typeset(&Math::Matrix(vec![vec![Math::Text("1".into()), Math::Text("2".into())], vec![Math::Text("3".into()), Math::Text("4".into())]]), 20.0, &mut fake);
        assert!(m.width > 20.0 && m.ascent + m.descent > 35.0);
    }

    #[test]
    fn a_matrix_is_centred_on_the_axis_and_a_sum_has_its_limits_clear_of_the_sign() {
        let cell = |c: &str| Math::Text(c.into());
        let m = typeset(&Math::Matrix(vec![vec![cell("1"), cell("2")], vec![cell("3"), cell("4")]]), 36.0, &mut fake);
        let ys: Vec<f32> = m.pieces.iter().filter_map(|p| match p { Piece::Text { y, .. } => Some(*y), _ => None }).collect();
        let (top, bottom) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
        assert!(((top + bottom) / 2.0 + 36.0 * mx().axis).abs() < 36.0 * 0.5, "the rows are about the axis: {top} {bottom}");
        // The baselines are at least 1.167 of the size apart, and further apart where the rows would come closer than 0.17 of the size (`Math::Matrix`). How far the rows reach above and
        // below their baselines is the maths font's ink where the PC has the font (Cambria, STIX Two Math) and the measure's ascent and descent where it has none (the fake font's
        // 0.8 and 0.2 make 1.17 of the size, over the 1.167), so the expected distance is made of the cells' own boxes (GitHub issue #341).
        let (upper, lower) = (lay(&cell("1"), 36.0, false, &mut fake), lay(&cell("3"), 36.0, false, &mut fake));
        let pitch = (36.0 * 1.167_f32).max(upper.descent + lower.ascent.max(36.0 * 0.68) + 36.0 * 0.17);
        assert!(bottom - top >= 36.0 * 1.167 - 0.01, "the baselines are at least 1.167 of the size apart: {}", bottom - top);
        assert!((bottom - top - pitch).abs() < 0.01, "the baselines are {pitch} apart: {}", bottom - top);
        let sum = typeset(&Math::Nary { op: "∑".into(), sub: Some(t("k")), sup: Some(t("n")), body: t("x"), stacked: true }, 36.0, &mut fake);
        let y_of = |s: &str| sum.pieces.iter().find_map(|p| match p { Piece::Text { text, y, .. } if *text == math_italic(s.chars().next().unwrap()).to_string() => Some(*y), _ => None }).unwrap();
        // The upper limit's baseline is above the sign and the lower one's under it.
        assert!(y_of("n") < -36.0 * mx().upper_rise && y_of("k") > 36.0 * mx().lower_drop * 0.5, "{} {}", y_of("n"), y_of("k"));
    }

    #[test]
    fn a_function_name_is_upright_with_a_thin_space_and_a_no_break_space_is_as_wide_as_the_size() {
        let f = typeset(&Math::Function { name: t("sin"), arg: t("x") }, 36.0, &mut fake);
        // sin (3 characters of the fake font) + the thin space + x (one character, with what an italic letter leans over).
        let lean = 36.0 * mx().italic_correction(math_italic('x'));
        assert!((f.width - (3.0 * 36.0 * 0.5 + 36.0 * 3.0 / 18.0 + 36.0 * 0.5 + lean)).abs() < 0.01, "{}", f.width);
        let plain = |m: &MathBox| m.pieces.iter().any(|p| matches!(p, Piece::Text { text, italic: false, .. } if text == "sin"));
        assert!(plain(&f), "the name is drawn as it is, upright");
        let gap = typeset(&Math::Text("a\u{a0}b".into()), 36.0, &mut fake).width - typeset(&Math::Text("ab".into()), 36.0, &mut fake).width;
        // The no-break space is as wide as the size; the letter before it, now the end of its own italic run, leans over it (its italic correction).
        let lean_a = 36.0 * mx().italic_correction(math_italic('a'));
        assert!((gap - (36.0 + lean_a)).abs() < 0.01, "{gap}");
    }

    /// The ink of what a formula draws other than its text (em of `size`; down is positive): left, right, top, bottom; `None`: nothing.
    fn mark_ink(b: &MathBox, size: f32) -> Option<(f32, f32, f32, f32)> {
        let mut ink: Option<(f32, f32, f32, f32)> = None;
        let mut add = |x0: f32, x1: f32, y0: f32, y1: f32| {
            ink = Some(ink.map_or((x0, x1, y0, y1), |(a, b, c, d)| (a.min(x0), b.max(x1), c.min(y0), d.max(y1))));
        };
        for p in &b.pieces {
            match p {
                Piece::Glyph { x, y, glyph, .. } => {
                    let (l, r, below, above) = mx().glyph_ink(*glyph)?;
                    add(x + l * size, x + r * size, y - above * size, y + below * size);
                }
                Piece::Rule { x, y, w, h, .. } => add(*x, x + w, *y, y + h),
                _ => {}
            }
        }
        ink.map(|(a, b, c, d)| (a / size, b / size, c / size, d / size))
    }

    /// The ink of the formula's text (em of `size`; down is positive): left, right, top, bottom.
    fn text_ink(b: &MathBox, size: f32) -> Option<(f32, f32, f32, f32)> {
        let mut ink: Option<(f32, f32, f32, f32)> = None;
        for p in &b.pieces {
            if let Piece::Text { x, y, text, .. } = p {
                let mut at = *x;
                for c in text.chars() {
                    let (l, r) = mx().ink_x(c)?;
                    let (below, above) = mx().ink(c)?;
                    let i = (at + l * size, at + r * size, y - above * size, y + below * size);
                    ink = Some(ink.map_or(i, |(a, b, c, d)| (a.min(i.0), b.max(i.1), c.min(i.2), d.max(i.3))));
                    at += mx().advance(c)? * size;
                }
            }
        }
        ink.map(|(a, b, c, d)| (a / size, b / size, c / size, d / size))
    }

    /// #398 T6, T7, T9 (in the formula, with Cambria Math, the font Word draws them with; another font: nothing to compare): the accent's
    /// gap over its base G, its height over the base's ink bottom H, its middle from the base's middle X, and its width W and height h, all
    /// in em, as Word's (measured on its PDF of the same formulas made with its LaTeX input at 1200 dpi: test/github-issue/398/truth). The
    /// difference allowed (D2): 0.03 em for G, H and X, 0.05 em for W and h. The letters are a text of one character each; `AB` two.
    #[test]
    fn issue398_accents_stand_as_words() {
        if mx().family() != Some("Cambria Math") {
            return;
        }
        let ob = ibis_doc_model::latex::OVERBAR;
        // (base, mark, over, Word's G, H, X, W, h)
        let cases: &[(&str, &str, bool, [f32; 5])] = &[
            ("a", "\u{20D7}", true, [0.0818, 0.5564, 0.0518, 0.3709, 0.2400]),
            ("V", "\u{20D7}", true, [0.0709, 0.7418, 0.0164, 0.5455, 0.2400]),
            ("v", "\u{20D7}", true, [0.0764, 0.5618, 0.0764, 0.3709, 0.2400]),
            ("x", "\u{20D7}", true, [0.0818, 0.5564, 0.0818, 0.3709, 0.2400]),
            ("A", "\u{20D7}", true, [0.0764, 0.7473, 0.1827, 0.3709, 0.2400]),
            ("b", "\u{20D7}", true, [0.0764, 0.7745, 0.0382, 0.4800, 0.2400]),
            ("f", "\u{20D7}", true, [0.0818, 0.9982, 0.1664, 0.3709, 0.2400]),
            ("1", "\u{20D7}", true, [0.0764, 0.7473, -0.0055, 0.5564, 0.2400]),
            ("AB", "\u{20D7}", true, [0.0764, 0.7473, 0.0273, 1.2873, 0.2400]),
            ("a", "\u{302}", true, [0.0545, 0.5291, 0.0355, 0.4036, 0.1855]),
            ("V", "\u{302}", true, [0.0436, 0.7145, 0.0218, 0.4036, 0.1527]),
            ("f", "\u{302}", true, [0.0545, 0.9709, 0.1500, 0.2945, 0.1527]),
            ("a", "\u{305}", true, [0.1200, 0.5945, 0.0273, 0.4309, 0.0491]),
            ("V", "\u{305}", true, [0.1091, 0.7800, 0.0136, 0.4309, 0.0491]),
            ("f", "\u{305}", true, [0.1200, 1.0364, 0.1800, 0.3655, 0.0491]),
            ("a", ob, true, [0.1745, 0.6491, -0.0027, 0.5782, 0.0655]),
            ("V", ob, true, [0.1636, 0.8345, 0.0055, 0.6655, 0.0655]),
            ("f", ob, true, [0.1745, 1.0909, 0.0300, 0.5891, 0.0655]),
            ("a", "\u{307}", true, [0.0982, 0.5727, 0.0300, 0.1091, 0.1145]),
            ("V", "\u{307}", true, [0.0873, 0.7582, 0.0164, 0.1091, 0.1145]),
            ("f", "\u{307}", true, [0.0982, 1.0145, 0.1445, 0.1091, 0.1145]),
            ("a", "\u{308}", true, [0.0982, 0.5727, 0.0300, 0.3164, 0.1145]),
            ("V", "\u{308}", true, [0.0873, 0.7582, 0.0164, 0.3164, 0.1145]),
            ("f", "\u{308}", true, [0.0982, 1.0145, 0.1445, 0.3164, 0.1145]),
            ("a", "\u{303}", true, [0.0818, 0.5564, 0.0300, 0.3927, 0.1200]),
            ("V", "\u{303}", true, [0.0764, 0.7473, 0.0164, 0.3927, 0.1091]),
            ("f", "\u{303}", true, [0.0873, 1.0036, 0.1418, 0.3218, 0.1036]),
            ("a", "\u{332}", false, [0.1691, 0.2291, -0.0027, 0.5782, 0.0655]),
            ("V", "\u{332}", false, [0.1800, 0.2400, 0.0055, 0.6655, 0.0655]),
            ("f", "\u{332}", false, [0.1745, 0.2345, 0.0300, 0.5891, 0.0655]),
        ];
        // The text measured by the maths font's own advances and ink (what the font gives a renderer).
        let mut font_measure = |text: &str, size: f32, _italic: bool| -> (f32, f32, f32) {
            let w: f32 = text.chars().map(|c| mx().advance(c).unwrap_or(0.5)).sum();
            let (below, above) = text.chars().filter_map(|c| mx().ink(c)).fold((0.0f32, 0.0f32), |(b, a), (cb, ca)| (b.max(cb), a.max(ca)));
            (w * size, above * size, below * size)
        };
        let size = 40.0;
        let mut wrong = Vec::new();
        for (base, mark, over, word) in cases {
            let b = typeset(&Math::Mark { base: t(base), mark: (*mark).into(), over: *over }, size, &mut font_measure);
            let (Some(a), Some(l)) = (mark_ink(&b, size), text_ink(&b, size)) else {
                wrong.push(format!("{base} {mark:?}: no ink"));
                continue;
            };
            let (g, h) = if *over { (l.2 - a.3, l.3 - a.3) } else { (a.2 - l.3, a.3 - l.3) };
            let ours = [g, h, (a.0 + a.1) / 2.0 - (l.0 + l.1) / 2.0, a.1 - a.0, a.3 - a.2];
            for (i, (name, allowed)) in [("G", 0.03), ("H", 0.03), ("X", 0.03), ("W", 0.05), ("h", 0.05)].iter().enumerate() {
                if (ours[i] - word[i]).abs() > *allowed {
                    wrong.push(format!("{base} {mark:?} {name}: {:.4}, Word {:.4}", ours[i], word[i]));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// #398 T8 (subscript size): `\vec` inside a subscript (`x_{\vec{v}}`, `x_{\vec{V}}`, `x_{\vec{a}}`) stays strictly above
    /// the subscript letter (`G > 0`), keeps the single base arrow glyph over narrow-attachment letters (`v`, `a`) without
    /// over-assembling, and grows the arrow over wide-attachment `V` consistently with text size.
    #[test]
    fn issue398_t8_subscript_vec_geometry() {
        if mx().family() != Some("Cambria Math") {
            return;
        }
        let mut font_measure = |text: &str, size: f32, _italic: bool| -> (f32, f32, f32) {
            let w: f32 = text.chars().map(|c| mx().advance(c).unwrap_or(0.5)).sum();
            let (below, above) = text.chars().filter_map(|c| mx().ink(c)).fold((0.0f32, 0.0f32), |(b, a), (cb, ca)| (b.max(cb), a.max(ca)));
            (w * size, above * size, below * size)
        };
        let size = 40.0;
        let sub_size = size * mx().script;
        for (latex, expect_grown, expected_w_em) in [
            (r"x_{\vec{v}}", false, 0.3682f32),
            (r"x_{\vec{a}}", false, 0.3682f32),
            (r"x_{\vec{V}}", true, 0.5479f32),
        ] {
            let expr = ibis_doc_model::latex::parse_latex(latex);
            let b = typeset(&expr, size, &mut font_measure);
            let sub_pieces: Vec<Piece> = b
                .pieces
                .iter()
                .filter(|p| match p {
                    Piece::Text { size: s, .. } | Piece::Glyph { size: s, .. } => (*s - sub_size).abs() < 0.01,
                    _ => false,
                })
                .cloned()
                .collect();
            let glyph_parts = sub_pieces.iter().filter(|p| matches!(p, Piece::Glyph { .. })).count();
            assert_eq!(glyph_parts > 1, expect_grown, "{latex}: unexpected glyph assembly part count ({glyph_parts})");
            let sub_box = MathBox { pieces: sub_pieces, ..Default::default() };
            let a = mark_ink(&sub_box, sub_size).expect("subscript accent ink");
            let l = text_ink(&sub_box, sub_size).expect("subscript base ink");
            let gap = l.2 - a.3;
            let width = a.1 - a.0;
            assert!(gap > 0.04 && gap < 0.14, "{latex}: gap={gap:.4} em (must be positive without overlap)");
            assert!((width - expected_w_em).abs() < 0.02, "{latex}: arrow width={width:.4} em, expected {expected_w_em:.4} em");
        }
    }

    /// #399 T8 fixes:
    /// (1) S14 `\overrightarrow{AB}` sits clearly above `AB` (no overlap; ascent grows above `AB`).
    /// (2) S11 `a \equiv b \pmod{m}` draws `mod` upright and `m` italic.
    /// (3) T3d1–d4 `\lim_{n\to\infty}` / `\max_i` / `\sup_{x\in A}` / `\liminf_n` draw function upright and limit variables italic.
    #[test]
    fn issue399_t8_overrightarrow_pmod_and_limlow_italic() {
        let mut fake = |text: &str, size: f32, _italic: bool| (text.chars().count() as f32 * size * 0.5, size * 0.7, size * 0.2);

        // (1) S14: `\overrightarrow{AB}` must sit above `AB`, increasing ascent well past `AB` alone.
        let ab = typeset(&ibis_doc_model::latex::parse_latex("AB"), 12.0, &mut fake);
        let vec_ab = typeset(&ibis_doc_model::latex::parse_latex(r"\overrightarrow{AB}"), 12.0, &mut fake);
        assert!(vec_ab.ascent > ab.ascent + 2.0, "arrow must lift ascent above AB: vec_ab={} vs ab={}", vec_ab.ascent, ab.ascent);

        // (2) S11: `a \equiv b \pmod{m}` -> `mod` upright (ASCII "mod"), `m` italic (math italic U+1D45A).
        let pmod = typeset(&ibis_doc_model::latex::parse_latex(r"a \equiv b \pmod{m}"), 12.0, &mut fake);
        let texts: Vec<&str> = pmod.pieces.iter().filter_map(|p| match p { Piece::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
        assert!(texts.iter().any(|t| *t == "mod"), "expected upright 'mod' in {texts:?}");
        assert!(texts.iter().any(|t| t.contains(math_italic('m'))), "expected italic 'm' in {texts:?}");

        // (3) T3d1-d4: limit variables under upright function names must be math-italic, not upright.
        for (latex, expected_var) in [
            (r"\lim_{n\to\infty} a_n", 'n'),
            (r"\max_i x_i", 'i'),
            (r"\sup_{x\in A} f", 'x'),
            (r"\liminf_n a_n", 'n'),
        ] {
            let b = typeset(&ibis_doc_model::latex::parse_latex(latex), 12.0, &mut fake);
            let italic_ch = math_italic(expected_var);
            let has_italic_limit = b.pieces.iter().any(|p| match p {
                Piece::Text { text, size, .. } => *size < 11.0 && text.contains(italic_ch),
                _ => false,
            });
            assert!(has_italic_limit, "{latex}: limit variable '{expected_var}' must be math-italic (U+{:X}): {:?}", italic_ch as u32, b.pieces);
        }
    }

    /// #403 / #399b W2 (R9): all 162 combinations of large operator limits
    /// (9 operators × 3 limit modes [default, `\limits`, `\nolimits`] × 3 subscript lengths × 2 sub/subsup).
    /// Verifies OpenType MATH italic-correction placement and zero ink overlap between the operator and its limits.
    #[test]
    fn issue399b_w2_nary_162_limits_no_overlap_and_italic_correction() {
        let ops = [
            (r"\int", '∫'),
            (r"\iint", '∬'),
            (r"\iiint", '∭'),
            (r"\oint", '∮'),
            (r"\oiint", '∯'),
            (r"\sum", '∑'),
            (r"\prod", '∏'),
            (r"\bigcup", '⋃'),
            (r"\bigoplus", '⨁'),
        ];
        let modes = ["", r"\limits", r"\nolimits"];
        let subs = ["C", "x=0", r"\partial V"];
        let sups: [Option<&str>; 2] = [None, Some("n")];
        let mut font_measure = |text: &str, size: f32, _italic: bool| -> (f32, f32, f32) {
            let w: f32 = text.chars().map(|c| mx().advance(c).unwrap_or(0.5)).sum();
            let (below, above) = text.chars().filter_map(|c| mx().ink(c)).fold((0.0f32, 0.0f32), |(b, a), (cb, ca)| (b.max(cb), a.max(ca)));
            (w * size, above * size, below * size)
        };
        let size = 40.0f32;
        let sub_size = size * mx().script;
        let mut checked = 0usize;
        for (op_cmd, op_ch) in ops {
            let big = mx().big_operator(op_ch);
            for mode in modes {
                for sub in subs {
                    for sup in sups {
                        let latex = match sup {
                            Some(u) => format!("{op_cmd}{mode}_{{{sub}}}^{{{u}}} x"),
                            None => format!("{op_cmd}{mode}_{{{sub}}} x"),
                        };
                        let math = ibis_doc_model::latex::parse_latex(&latex);
                        let b = typeset(&math, size, &mut font_measure);
                        // Extract operator glyph piece and limit text pieces.
                        let op_glyph = b.pieces.iter().find_map(|p| match p {
                            Piece::Glyph { x, y, glyph, .. } => Some((*x, *y, *glyph)),
                            _ => None,
                        });
                        let sub_pieces: Vec<(f32, f32, f32, f32)> = b
                            .pieces
                            .iter()
                            .filter_map(|p| match p {
                                Piece::Text { x, y, text, size: s, .. } if (*s - sub_size).abs() < 0.01 && *y > 0.0 => {
                                    let (below, above) = text.chars().filter_map(|c| mx().ink(c)).fold((0.0f32, 0.0f32), |(cb, ca), (b0, a0)| (cb.max(b0), ca.max(a0)));
                                    Some((*x, *y - above * sub_size, *y + below * sub_size, *y))
                                }
                                _ => None,
                            })
                            .collect();
                        assert!(!sub_pieces.is_empty(), "{latex}: subscript must be typeset");
                        let sub_x_min = sub_pieces.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                        let sub_y_top = sub_pieces.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                        let is_stacked = match mode {
                            r"\limits" => true,
                            r"\nolimits" => false,
                            _ => ibis_doc_model::math::stacked_by_default(&op_ch.to_string()),
                        };
                        if let (Some(bo), Some((ox, oy, _))) = (big, op_glyph) {
                            let op_bottom = oy + bo.variant_below * size;
                            let op_adv = bo.variant_advance * size;
                            let op_ic = bo.variant_italic_correction * size;
                            if is_stacked {
                                // Lower limit must sit strictly below the operator's ink bottom.
                                assert!(sub_y_top >= op_bottom + size * mx().lower_gap - 0.01, "{latex}: stacked sub_y_top={sub_y_top:.2} overlaps op_bottom={op_bottom:.2}");
                            } else {
                                // Side subscript must sit at `ox + (adv - ic)` per OpenType MATH MathItalicsCorrectionInfo.
                                let want_x = ox + (op_adv - op_ic).max(0.0);
                                assert!((sub_x_min - want_x).abs() < 0.5, "{latex}: sub_x={sub_x_min:.2} != adv-ic={want_x:.2} (adv={op_adv:.2}, ic={op_ic:.2})");
                                // For non-slanted operators (∑, ∏, ⋃, ⨁, ic=0), subscript must sit completely right of operator advance.
                                if op_ic == 0.0 {
                                    assert!(sub_x_min >= ox + op_adv - 0.01, "{latex}: non-slanted sub overlaps operator");
                                }
                            }
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 162, "all 9 x 3 x 3 x 2 = 162 W2 combinations verified");
    }
}
