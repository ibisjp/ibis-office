// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust preview PNG rasterizer for edited MathType OLE equations (#403, R5).
//!
//! Renders an [`ibis_doc_model::math::Math`] tree to an anti-aliased 300-DPI RGBA PNG using
//! `ttf-parser` outlines and `tiny-skia` (both already in the workspace dependency tree — no
//! external math fonts bundled, keeping GUST/LPPL and EULA fonts out of the build, R16).

use std::sync::OnceLock;

use ibis_doc_model::drawing::Rgb;
use ibis_doc_model::math::{FracKind, Math};
use tiny_skia::{Color as SkiaColor, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder};

use crate::Error;

/// Render resolution for regenerated `v:imagedata` preview PNGs (300 DPI = 4.167 px/pt).
const DPI: f32 = 300.0;
const PX_PER_PT: f32 = DPI / 72.0;
/// Padding around the typeset math box, in points.
const PAD_PT: f32 = 1.5;
/// Hard cap on preview bitmap dimensions (pixels) to bound memory use (R10).
const MAX_PREVIEW_W_PX: u32 = 2400;
const MAX_PREVIEW_H_PX: u32 = 1200;

/// Rendered preview PNG and its logical Word display size in points.
#[derive(Clone, Debug)]
pub struct RenderedPreview {
    pub png: Vec<u8>,
    pub width_pt: f64,
    pub height_pt: f64,
}

static FALLBACK_FONT_BYTES: OnceLock<Vec<u8>> = OnceLock::new();
static RESOLVED_FONT: OnceLock<Option<(Vec<u8>, u32)>> = OnceLock::new();

/// Register an application-bundled fallback font (e.g. `IBMPlexSans-Regular.ttf`, OFL-1.1) for
/// environments without OS math fonts (such as `wasm32-unknown-unknown`).
pub fn register_fallback_font(bytes: Vec<u8>) {
    let _ = FALLBACK_FONT_BYTES.set(bytes);
}

#[cfg(not(target_arch = "wasm32"))]
fn load_os_math_font() -> Option<(Vec<u8>, u32)> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(extra) = std::env::var("IBIS_EXTRA_FONT_DIRS") {
        for part in std::env::split_paths(&extra) {
            dirs.push(part);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(std::path::PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(std::path::PathBuf::from(r"C:\Windows\Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(std::path::PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(std::path::PathBuf::from("/Library/Fonts"));
        dirs.push(std::path::PathBuf::from("/System/Library/Fonts"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs.push(std::path::PathBuf::from("/usr/share/fonts/opentype/stix-word"));
        dirs.push(std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu"));
        dirs.push(std::path::PathBuf::from("/usr/share/fonts/truetype/liberation"));
        dirs.push(std::path::PathBuf::from("/usr/share/fonts/TTF"));
    }

    let candidates: &[(&str, u32)] = &[
        ("cambria.ttc", 1), // Cambria Math is face 1 inside Windows cambria.ttc
        ("cambria.ttc", 0),
        ("STIXTwoMath-Regular.otf", 0),
        ("STIXTwoMath.otf", 0),
        ("STIXMath-Regular.otf", 0),
        ("DejaVuSerif.ttf", 0),
        ("LiberationSerif-Regular.ttf", 0),
        ("times.ttf", 0),
        ("Times New Roman.ttf", 0),
        ("arial.ttf", 0),
    ];

    for (name, preferred_index) in candidates {
        for dir in &dirs {
            let path = dir.join(name);
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let index = if Face::parse(&bytes, *preferred_index).is_ok() {
                *preferred_index
            } else if Face::parse(&bytes, 0).is_ok() {
                0
            } else {
                continue;
            };
            return Some((bytes, index));
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
fn load_os_math_font() -> Option<(Vec<u8>, u32)> {
    None
}

fn resolved_font() -> Option<(&'static [u8], u32)> {
    if let Some((bytes, idx)) = RESOLVED_FONT.get_or_init(load_os_math_font).as_ref() {
        return Some((bytes.as_slice(), *idx));
    }
    FALLBACK_FONT_BYTES.get().map(|b| (b.as_slice(), 0))
}

#[derive(Clone, Debug)]
enum Op {
    Text { x: f32, y: f32, text: String, size: f32, italic: bool, color: Rgb },
    Rect { x: f32, y: f32, w: f32, h: f32, color: Rgb },
    Line { x0: f32, y0: f32, x1: f32, y1: f32, t: f32, color: Rgb },
}

#[derive(Clone, Debug, Default)]
struct Box2D {
    w: f32,
    ascent: f32,
    descent: f32,
    ops: Vec<Op>,
}

impl Box2D {
    fn put(&mut self, other: Box2D, dx: f32, dy: f32) {
        self.ascent = self.ascent.max(other.ascent - dy);
        self.descent = self.descent.max(other.descent + dy);
        self.w = self.w.max(dx + other.w);
        for mut op in other.ops {
            match &mut op {
                Op::Text { x, y, .. } | Op::Rect { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Op::Line { x0, y0, x1, y1, .. } => {
                    *x0 += dx;
                    *x1 += dx;
                    *y0 += dy;
                    *y1 += dy;
                }
            }
            self.ops.push(op);
        }
    }
}

struct Layouter<'a> {
    face: Option<Face<'a>>,
    upem: f32,
}

impl<'a> Layouter<'a> {
    fn new(face: Option<Face<'a>>) -> Self {
        let upem = face.as_ref().map(|f| f64::from(f.units_per_em()) as f32).filter(|v| *v > 0.0).unwrap_or(1000.0);
        Self { face, upem }
    }

    fn char_advance(&self, c: char, size: f32) -> f32 {
        if let Some(face) = &self.face
            && let Some(gid) = face.glyph_index(c)
            && let Some(adv) = face.glyph_hor_advance(gid)
        {
            return (adv as f32 / self.upem) * size;
        }
        // Fallback monospace advance if glyph is absent from the loaded face.
        match c {
            ' ' => size * 0.30,
            'i' | 'l' | '1' | '.' | ',' | ':' | ';' | '(' | ')' | '|' => size * 0.38,
            _ => size * 0.58,
        }
    }

    fn measure(&self, text: &str, size: f32) -> (f32, f32, f32) {
        let w: f32 = text.chars().map(|c| self.char_advance(c, size)).sum();
        let (asc, desc) = if let Some(face) = &self.face {
            let a = (face.ascender() as f32 / self.upem).clamp(0.65, 1.05);
            let d = (-face.descender() as f32 / self.upem).clamp(0.18, 0.45);
            (a * size, d * size)
        } else {
            (0.80 * size, 0.25 * size)
        };
        (w, asc, desc)
    }

    fn is_italic_token(text: &str, upright: bool) -> bool {
        if upright {
            return false;
        }
        let mut chars = text.chars();
        let Some(first) = chars.next() else { return false };
        if chars.next().is_some() {
            return false;
        }
        first.is_ascii_alphabetic() || matches!(first, 'α'..='ω' | 'ϑ' | 'ϕ' | 'ϖ' | 'ϱ' | 'ϵ')
    }

    fn typeset(&self, node: &Math, size: f32, upright: bool, color: Rgb, depth: usize) -> Box2D {
        if depth > 48 {
            return Box2D::default();
        }
        let s = size.max(4.0);
        let axis = 0.26 * s;
        let rule = (0.06 * s).max(0.45);
        match node {
            Math::Text(t) => {
                if t.is_empty() {
                    return Box2D { w: 0.0, ascent: 0.75 * s, descent: 0.22 * s, ops: Vec::new() };
                }
                let mut out = Box2D::default();
                let mut x = 0.0f32;
                for c in t.chars() {
                    let cs = c.to_string();
                    let pad = match c {
                        '+' | '−' | '-' | '×' | '÷' | '±' | '∓' | '⋅' => 0.20 * s,
                        '=' | '<' | '>' | '≤' | '≥' | '≠' | '≈' | '≡' | '→' | '←' | '↔' => 0.24 * s,
                        _ => 0.0,
                    };
                    if pad > 0.0 && x > 0.0 {
                        x += pad;
                    }
                    let italic = Self::is_italic_token(&cs, upright);
                    let (w, asc, desc) = self.measure(&cs, s);
                    out.ascent = out.ascent.max(asc);
                    out.descent = out.descent.max(desc);
                    out.ops.push(Op::Text { x, y: 0.0, text: cs, size: s, italic, color });
                    x += w + if pad > 0.0 { pad } else { 0.0 };
                }
                out.w = x;
                out
            }
            Math::Row(items) => {
                let mut out = Box2D::default();
                let mut x = 0.0f32;
                for item in items {
                    let b = self.typeset(item, s, upright, color, depth + 1);
                    let bw = b.w;
                    out.put(b, x, 0.0);
                    x += bw;
                }
                out
            }
            Math::Colored { color: c, body } => self.typeset(body, s, upright, *c, depth + 1),
            Math::Frac { num, den, kind } => match kind {
                FracKind::Linear => {
                    let nb = self.typeset(num, s, upright, color, depth + 1);
                    let sb = self.typeset(&Math::Text("/".into()), s, true, color, depth + 1);
                    let db = self.typeset(den, s, upright, color, depth + 1);
                    let mut out = Box2D::default();
                    let mut x = 0.0;
                    let w1 = nb.w;
                    out.put(nb, x, 0.0);
                    x += w1;
                    let w2 = sb.w;
                    out.put(sb, x, 0.0);
                    x += w2;
                    out.put(db, x, 0.0);
                    out
                }
                FracKind::Bar | FracKind::NoBar | FracKind::Skew => {
                    let sub_s = s * 0.82;
                    let nb = self.typeset(num, sub_s, upright, color, depth + 1);
                    let db = self.typeset(den, sub_s, upright, color, depth + 1);
                    let gap = 0.14 * s;
                    let pad = 0.12 * s;
                    let inner_w = nb.w.max(db.w);
                    let total_w = inner_w + pad * 2.0;
                    let mut out = Box2D::default();
                    let num_y = -(axis + rule * 0.5 + gap + nb.descent);
                    let den_y = -axis + rule * 0.5 + gap + db.ascent;
                    let nx = pad + (inner_w - nb.w) * 0.5;
                    let dx = pad + (inner_w - db.w) * 0.5;
                    out.put(nb, nx, num_y);
                    out.put(db, dx, den_y);
                    if matches!(kind, FracKind::Bar | FracKind::Skew) {
                        out.ops.push(Op::Rect { x: pad * 0.5, y: -axis - rule * 0.5, w: total_w - pad, h: rule, color });
                    }
                    out.w = out.w.max(total_w);
                    out
                }
            },
            Math::Script { base, sub, sup } => {
                let bb = self.typeset(base, s, upright, color, depth + 1);
                let mut out = Box2D::default();
                let bw = bb.w;
                let base_asc = bb.ascent;
                let base_desc = bb.descent;
                out.put(bb, 0.0, 0.0);
                let sc = s * 0.70;
                let x = bw + 0.04 * s;
                if let Some(sp) = sup {
                    let sb = self.typeset(sp, sc, false, color, depth + 1);
                    let dy = -(base_asc * 0.55).max(0.36 * s);
                    out.put(sb, x, dy);
                }
                if let Some(sb_node) = sub {
                    let sb = self.typeset(sb_node, sc, false, color, depth + 1);
                    let dy = (base_desc * 0.6 + 0.18 * s).max(0.24 * s);
                    out.put(sb, x, dy);
                }
                out
            }
            Math::Radical { degree, body } => {
                let bb = self.typeset(body, s, upright, color, depth + 1);
                let gap = 0.14 * s;
                let top_y = -(bb.ascent + gap + rule);
                let bot_y = bb.descent + 0.06 * s;
                let hook_w = 0.55 * s;
                let mut deg_w = 0.0f32;
                let mut out = Box2D::default();
                if let Some(deg) = degree {
                    let db = self.typeset(deg, s * 0.58, false, color, depth + 1);
                    deg_w = (db.w - hook_w * 0.35).max(0.0);
                    out.put(db, 0.0, top_y * 0.45);
                }
                let rx = deg_w;
                let body_x = rx + hook_w + 0.08 * s;
                let bw = bb.w;
                out.put(bb, body_x, 0.0);
                // Radical sign polyline + overbar.
                let mid_y = (top_y + bot_y) * 0.45;
                out.ops.push(Op::Line { x0: rx, y0: mid_y, x1: rx + hook_w * 0.25, y1: mid_y - 0.06 * s, t: rule, color });
                out.ops.push(Op::Line { x0: rx + hook_w * 0.25, y0: mid_y - 0.06 * s, x1: rx + hook_w * 0.55, y1: bot_y, t: rule * 1.4, color });
                out.ops.push(Op::Line { x0: rx + hook_w * 0.55, y0: bot_y, x1: rx + hook_w, y1: top_y, t: rule, color });
                out.ops.push(Op::Rect { x: rx + hook_w, y: top_y - rule * 0.5, w: bw + 0.14 * s, h: rule, color });
                out.ascent = out.ascent.max(-top_y + rule);
                out.descent = out.descent.max(bot_y);
                out.w = out.w.max(body_x + bw + 0.14 * s);
                out
            }
            Math::Delimited { open, close, sep, items } => {
                let mut inner = Box2D::default();
                let mut x = 0.0f32;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 && !sep.is_empty() {
                        let sb = self.typeset(&Math::Text(sep.clone()), s, true, color, depth + 1);
                        let sw = sb.w;
                        inner.put(sb, x, 0.0);
                        x += sw;
                    }
                    let ib = self.typeset(item, s, upright, color, depth + 1);
                    let iw = ib.w;
                    inner.put(ib, x, 0.0);
                    x += iw;
                }
                let mut out = Box2D::default();
                let mut cur_x = 0.0f32;
                if !open.is_empty() {
                    let ob = self.typeset(&Math::Text(open.clone()), s, true, color, depth + 1);
                    let ow = ob.w;
                    out.put(ob, cur_x, 0.0);
                    cur_x += ow;
                }
                let iw = inner.w;
                out.put(inner, cur_x, 0.0);
                cur_x += iw;
                if !close.is_empty() {
                    let cb = self.typeset(&Math::Text(close.clone()), s, true, color, depth + 1);
                    out.put(cb, cur_x, 0.0);
                }
                out
            }
            Math::Nary { op, sub, sup, body, stacked } => {
                let op_s = s * 1.45;
                let ob = self.typeset(&Math::Text(op.clone()), op_s, true, color, depth + 1);
                let mut out = Box2D::default();
                let sc = s * 0.65;
                if *stacked {
                    let sub_b = sub.as_ref().map(|n| self.typeset(n, sc, false, color, depth + 1));
                    let sup_b = sup.as_ref().map(|n| self.typeset(n, sc, false, color, depth + 1));
                    let col_w = ob
                        .w
                        .max(sub_b.as_ref().map_or(0.0, |b| b.w))
                        .max(sup_b.as_ref().map_or(0.0, |b| b.w));
                    let ob_asc = ob.ascent;
                    let ob_desc = ob.descent;
                    let ox = (col_w - ob.w) * 0.5;
                    out.put(ob, ox, 0.12 * s);
                    if let Some(sb) = sup_b {
                        let sx = (col_w - sb.w) * 0.5;
                        let sy = -(ob_asc - 0.12 * s + 0.12 * s + sb.descent);
                        out.put(sb, sx, sy);
                    }
                    if let Some(sb) = sub_b {
                        let sx = (col_w - sb.w) * 0.5;
                        let sy = ob_desc + 0.12 * s + 0.10 * s + sb.ascent;
                        out.put(sb, sx, sy);
                    }
                    let bb = self.typeset(body, s, upright, color, depth + 1);
                    out.put(bb, col_w + 0.16 * s, 0.0);
                } else {
                    let ow = ob.w;
                    let ob_asc = ob.ascent;
                    let ob_desc = ob.descent;
                    out.put(ob, 0.0, 0.10 * s);
                    let mut next_x = ow + 0.06 * s;
                    if let Some(sp) = sup {
                        let sb = self.typeset(sp, sc, false, color, depth + 1);
                        next_x = next_x.max(ow + 0.06 * s + sb.w);
                        out.put(sb, ow + 0.06 * s, -(ob_asc * 0.55));
                    }
                    if let Some(sb_n) = sub {
                        let sb = self.typeset(sb_n, sc, false, color, depth + 1);
                        next_x = next_x.max(ow + 0.06 * s + sb.w);
                        out.put(sb, ow + 0.06 * s, ob_desc * 0.65);
                    }
                    let bb = self.typeset(body, s, upright, color, depth + 1);
                    out.put(bb, next_x + 0.12 * s, 0.0);
                }
                out
            }
            Math::Function { name, arg } => {
                let nb = self.typeset(name, s, true, color, depth + 1);
                let ab = self.typeset(arg, s, false, color, depth + 1);
                let mut out = Box2D::default();
                let nw = nb.w;
                out.put(nb, 0.0, 0.0);
                out.put(ab, nw + 0.16 * s, 0.0);
                out
            }
            Math::Mark { base, mark, over } => {
                let bb = self.typeset(base, s, upright, color, depth + 1);
                let bw = bb.w;
                let ba = bb.ascent;
                let bd = bb.descent;
                let mut out = Box2D::default();
                out.put(bb, 0.0, 0.0);
                if matches!(mark.as_str(), "\u{0304}" | "\u{0305}" | "¯" | "_" | "\u{0332}") {
                    let y = if *over { -(ba + 0.12 * s) } else { bd + 0.12 * s };
                    out.ops.push(Op::Rect { x: 0.0, y, w: bw.max(0.3 * s), h: rule, color });
                    out.ascent = out.ascent.max(-y + rule);
                    out.descent = out.descent.max(y + rule);
                } else {
                    let mb = self.typeset(&Math::Text(mark.clone()), s * 0.72, false, color, depth + 1);
                    let mx = (bw - mb.w) * 0.5;
                    let my = if *over { -(ba + 0.10 * s) } else { bd + mb.ascent + 0.06 * s };
                    out.put(mb, mx.max(0.0), my);
                }
                out
            }
            Math::Matrix(rows) => {
                let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
                if cols == 0 {
                    return Box2D::default();
                }
                let mut grid: Vec<Vec<Box2D>> = Vec::new();
                let mut col_w = vec![0.0f32; cols];
                let mut row_asc = Vec::new();
                let mut row_desc = Vec::new();
                for r in rows {
                    let mut gr = Vec::new();
                    let (mut a, mut d) = (0.75 * s, 0.25 * s);
                    for (c, cell) in r.iter().enumerate() {
                        let cb = self.typeset(cell, s, upright, color, depth + 1);
                        col_w[c] = col_w[c].max(cb.w);
                        a = a.max(cb.ascent);
                        d = d.max(cb.descent);
                        gr.push(cb);
                    }
                    row_asc.push(a);
                    row_desc.push(d);
                    grid.push(gr);
                }
                let col_gap = 0.60 * s;
                let row_gap = 0.25 * s;
                let total_h: f32 = row_asc.iter().zip(&row_desc).map(|(a, d)| a + d).sum::<f32>()
                    + row_gap * rows.len().saturating_sub(1) as f32;
                let mut out = Box2D::default();
                let mut y = -total_h * 0.5 - axis;
                for (ri, gr) in grid.into_iter().enumerate() {
                    let baseline = y + row_asc[ri];
                    let mut x = 0.0f32;
                    for (ci, cb) in gr.into_iter().enumerate() {
                        let cx = x + (col_w[ci] - cb.w) * 0.5;
                        out.put(cb, cx, baseline);
                        x += col_w[ci] + col_gap;
                    }
                    y += row_asc[ri] + row_desc[ri] + row_gap;
                }
                out
            }
            Math::EqArray(rows) => {
                let mut out = Box2D::default();
                let mut rendered: Vec<Box2D> = rows.iter().map(|r| self.typeset(r, s, upright, color, depth + 1)).collect();
                let row_gap = 0.25 * s;
                let total_h: f32 = rendered.iter().map(|b| b.ascent + b.descent).sum::<f32>()
                    + row_gap * rendered.len().saturating_sub(1) as f32;
                let mut y = -total_h * 0.5 - axis;
                for b in rendered.drain(..) {
                    let baseline = y + b.ascent;
                    let step = b.ascent + b.descent + row_gap;
                    out.put(b, 0.0, baseline);
                    y += step;
                }
                out
            }
        }
    }
}

struct SkiaOutline {
    pb: PathBuilder,
    scale: f32,
    tx: f32,
    ty: f32,
    skew: f32,
}

impl SkiaOutline {
    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        let sx = x * self.scale;
        let sy = -y * self.scale;
        (self.tx + sx - sy * self.skew, self.ty + sy)
    }
}

impl OutlineBuilder for SkiaOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.pt(x, y);
        self.pb.move_to(px, py);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.pt(x, y);
        self.pb.line_to(px, py);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p1x, p1y) = self.pt(x1, y1);
        let (px, py) = self.pt(x, y);
        self.pb.quad_to(p1x, p1y, px, py);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p1x, p1y) = self.pt(x1, y1);
        let (p2x, p2y) = self.pt(x2, y2);
        let (px, py) = self.pt(x, y);
        self.pb.cubic_to(p1x, p1y, p2x, p2y, px, py);
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

/// Minimal fallback stroke mark when no font face or glyph outline is available,
/// ensuring a visible ink stroke is still rasterized at the character's position.
fn draw_fallback_glyph(pixmap: &mut Pixmap, x: f32, y: f32, size_px: f32, paint: &Paint) {
    let mut pb = PathBuilder::new();
    let w = size_px * 0.48;
    let h = size_px * 0.65;
    let x0 = x + size_px * 0.06;
    let y0 = y - h;
    pb.move_to(x0, y0);
    pb.line_to(x0 + w, y0);
    pb.line_to(x0 + w, y);
    pb.line_to(x0, y);
    pb.close();
    if let Some(path) = pb.finish() {
        let stroke = Stroke { width: (size_px * 0.08).max(1.0), ..Stroke::default() };
        pixmap.stroke_path(&path, paint, &stroke, Transform::identity(), None);
    }
}

/// Render `math` to a 300-DPI RGBA PNG preview and return its logical Word size in points (R5, T6).
pub fn render_math_preview(math: &Math, font_size_pt: f32, color: Option<Rgb>) -> Result<RenderedPreview, Error> {
    let font_size = font_size_pt.clamp(6.0, 72.0);
    let base_color = color.unwrap_or(Rgb(0x000000));
    let face = resolved_font().and_then(|(bytes, idx)| Face::parse(bytes, idx).ok());
    let layouter = Layouter::new(face);
    let boxed = layouter.typeset(math, font_size, false, base_color, 0);

    let content_w_pt = boxed.w.max(font_size * 0.5);
    let content_asc_pt = boxed.ascent.max(font_size * 0.75);
    let content_desc_pt = boxed.descent.max(font_size * 0.25);
    let total_w_pt = content_w_pt + PAD_PT * 2.0;
    let total_h_pt = content_asc_pt + content_desc_pt + PAD_PT * 2.0;

    let raw_w_px = (total_w_pt * PX_PER_PT).ceil().max(4.0);
    let raw_h_px = (total_h_pt * PX_PER_PT).ceil().max(4.0);
    let downscale = (MAX_PREVIEW_W_PX as f32 / raw_w_px).min(MAX_PREVIEW_H_PX as f32 / raw_h_px).min(1.0);
    let scale = PX_PER_PT * downscale;
    let w_px = (total_w_pt * scale).ceil().clamp(4.0, MAX_PREVIEW_W_PX as f32) as u32;
    let h_px = (total_h_pt * scale).ceil().clamp(4.0, MAX_PREVIEW_H_PX as f32) as u32;

    let mut pixmap = Pixmap::new(w_px, h_px).ok_or_else(|| Error::new("MathType プレビュー画像の確保に失敗しました"))?;
    let origin_x = PAD_PT * scale;
    let baseline_y = (PAD_PT + content_asc_pt) * scale;

    for op in &boxed.ops {
        match op {
            Op::Text { x, y, text, size, italic, color } => {
                let mut paint = Paint::default();
                paint.set_color(SkiaColor::from_rgba8(color.r(), color.g(), color.b(), 255));
                paint.anti_alias = true;
                let mut cx = origin_x + x * scale;
                let cy = baseline_y + y * scale;
                let glyph_scale = (*size * scale) / layouter.upem;
                for c in text.chars() {
                    let adv = layouter.char_advance(c, *size) * scale;
                    if !c.is_whitespace() {
                        let drawn = if let Some(face) = &layouter.face
                            && let Some(gid) = face.glyph_index(c)
                        {
                            let mut builder = SkiaOutline {
                                pb: PathBuilder::new(),
                                scale: glyph_scale,
                                tx: cx,
                                ty: cy,
                                skew: if *italic { 0.18 } else { 0.0 },
                            };
                            if face.outline_glyph(gid, &mut builder).is_some()
                                && let Some(path) = builder.pb.finish()
                            {
                                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if !drawn {
                            draw_fallback_glyph(&mut pixmap, cx, cy, *size * scale, &paint);
                        }
                    }
                    cx += adv;
                }
            }
            Op::Rect { x, y, w, h, color } => {
                let mut paint = Paint::default();
                paint.set_color(SkiaColor::from_rgba8(color.r(), color.g(), color.b(), 255));
                paint.anti_alias = true;
                if let Some(rect) = Rect::from_xywh(origin_x + x * scale, baseline_y + y * scale, (w * scale).max(1.0), (h * scale).max(1.0)) {
                    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
            Op::Line { x0, y0, x1, y1, t, color } => {
                let mut paint = Paint::default();
                paint.set_color(SkiaColor::from_rgba8(color.r(), color.g(), color.b(), 255));
                paint.anti_alias = true;
                let mut pb = PathBuilder::new();
                pb.move_to(origin_x + x0 * scale, baseline_y + y0 * scale);
                pb.line_to(origin_x + x1 * scale, baseline_y + y1 * scale);
                if let Some(path) = pb.finish() {
                    let stroke = Stroke { width: (t * scale).max(1.0), ..Stroke::default() };
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
    }

    // Un-premultiply tiny-skia's premultiplied RGBA into straight RGBA for PNG encoding.
    let mut img = image::RgbaImage::new(w_px, h_px);
    for (dst, px) in img.pixels_mut().zip(pixmap.pixels()) {
        let a = px.alpha();
        *dst = if a == 0 {
            image::Rgba([0, 0, 0, 0])
        } else if a == 255 {
            image::Rgba([px.red(), px.green(), px.blue(), 255])
        } else {
            let un = |v: u8| ((u16::from(v) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8;
            image::Rgba([un(px.red()), un(px.green()), un(px.blue()), a])
        };
    }
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| Error::new(format!("MathType プレビュー PNG の書き出しに失敗しました: {e}")))?;

    Ok(RenderedPreview {
        png: png.into_inner(),
        width_pt: f64::from(w_px) / f64::from(scale),
        height_pt: f64::from(h_px) / f64::from(scale),
    })
}
