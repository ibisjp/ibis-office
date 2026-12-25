// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Gradients painted band by band: linear gradients (`Fill::Linear`) and
//! path gradients (`Fill::Path`), with any number of stops, the colours
//! mixed as PowerPoint mixes them (measured on its PDFs of the coverage
//! suites PFIL and PSHP): between the stops of a gradient of three or more,
//! the sRGB values in proportion; in a gradient of just two, each channel
//! stays near its higher value, moving by the square of the distance from
//! it (half way from yellow to blue is a light pinkish grey, not the darker
//! olive of the plain mix).
//!
//! The area (subpaths in a shape's own coordinates, 0..w × 0..h) is cut
//! into thin bands, each painted in one colour: across the gradient's
//! direction for a linear one; for a path one, from the outside in, each
//! band the area inside a smaller outline (an ellipse, a rectangle or the
//! shape itself) laid over the one before.

use gpui_kit::*;
use ibis_doc_model::{Color as DocColor, Fill, GradientPath, GradientStop};

type Pt = (f32, f32);

/// Whether `fill` is painted by `paint_gradient`.
pub(crate) fn is_gradient(fill: &Fill) -> bool {
    matches!(fill, Fill::Linear { .. } | Fill::TileLinear { .. } | Fill::Path { .. })
}

/// The colour of `stops` at `t` (0 to 1).
#[allow(dead_code)]
pub fn color_at(stops: &[GradientStop], t: f32) -> Hsla {
    color_at_mode(stops, t, true)
}

pub fn color_at_mode(stops: &[GradientStop], t: f32, powerpoint: bool) -> Hsla {
    let pos = t.clamp(0.0, 1.0) * 100_000.0;
    let (a, b) = match stops.iter().position(|s| s.position as f32 >= pos) {
        Some(0) => (stops[0], stops[0]),
        Some(i) => (stops[i - 1], stops[i]),
        None => {
            let last = *stops.last().unwrap_or(&GradientStop { position: 0, color: DocColor::BLACK });
            (last, last)
        }
    };
    let span = b.position as f32 - a.position as f32;
    let f = if span > 0.0 { (pos - a.position as f32) / span } else { 0.0 };
    let channels = |c: DocColor| {
        let v = c.rgb.0;
        [((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0, c.alpha.fraction()]
    };
    let (ca, cb) = (channels(a.color), channels(b.color));
    // A gradient of just two colours, or the same two mirrored (A at 0, B at 50% and A at 100%, which a two-colour gradient with its focus at the
    // middle is: PowerPoint's PDF of 025 draws each half as a two-colour gradient, as does PowerPoint's own pptx of it): each segment eases toward
    // the higher channel value.
    let mirrored = stops.len() == 3 && stops[0].position == 0 && stops[1].position == 50_000 && stops[2].position == 100_000 && stops[0].color == stops[2].color;
    let two = powerpoint && (stops.len() == 2 || mirrored);
    let mix = |i: usize| {
        let (a, b) = (ca[i], cb[i]);
        if !two {
            a + (b - a) * f
        } else if b < a {
            a - (a - b) * f * f
        } else {
            b - (b - a) * (1.0 - f) * (1.0 - f)
        }
    };
    Rgba { r: mix(0), g: mix(1), b: mix(2), a: ca[3] + (cb[3] - ca[3]) * f }.into()
}

/// `polygon` cut to the side of a line where `inside` is not negative.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn clip_half(polygon: &[Pt], inside: impl Fn(Pt) -> f32) -> Vec<Pt> {
    let mut out = Vec::with_capacity(polygon.len() + 4);
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        let (dp, dq) = (inside(p), inside(q));
        if dp >= 0.0 {
            out.push(p);
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            let f = dp / (dp - dq);
            out.push((p.0 + (q.0 - p.0) * f, p.1 + (q.1 - p.1) * f));
        }
    }
    out
}

/// `polygon` (simple, not necessarily convex) cut to the side of a line where `inside` (an affine function) is not negative, as the separate polygons it falls into
/// (`clip_half_multi` of one contour).
#[cfg(test)]
pub(crate) fn clip_half_all(polygon: &[Pt], inside: impl Fn(Pt) -> f32) -> Vec<Vec<Pt>> {
    clip_half_multi(&[polygon.to_vec()], inside)
}

/// The contours of a shape (a glyph's outer contours and its holes, together) cut to the side of a line where `inside` (an affine function) is not negative, as the polygons
/// the shape's part there is. Each contour cut alone (`clip_half`) leaves its parts joined by edges that run along the line twice, and a hole's piece lies on the outer
/// contour's piece with its edges on the line over the outer's: poppler, which snaps such edges to pixels per piece, left a hair of the fill across the glyph's open places (the
/// stripes over 文 in the PDF). The ends of the chains of the contours inside, sorted along the line, are the line's way through the shape in pairs: they close the chains
/// into polygons that have the holes cut in, with no edge twice.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
pub(crate) fn clip_half_multi(contours: &[Vec<Pt>], inside: impl Fn(Pt) -> f32) -> Vec<Vec<Pt>> {
    let one_piece = |contours: &[Vec<Pt>]| -> Vec<Vec<Pt>> { contours.iter().map(|c| clip_half(c, &inside)).filter(|c| c.len() >= 3).collect() };
    // The way along the line: the line's direction, from the function's gradient.
    let base = inside((0.0, 0.0));
    let g = (inside((1.0, 0.0)) - base, inside((0.0, 1.0)) - base);
    let along = |p: Pt| -g.1 * p.0 + g.0 * p.1;
    let mut whole: Vec<Vec<Pt>> = Vec::new();
    let mut chains: Vec<Vec<Pt>> = Vec::new();
    for polygon in contours {
        let n = polygon.len();
        if n < 3 {
            continue;
        }
        let d: Vec<f32> = polygon.iter().map(|&p| inside(p)).collect();
        if d.iter().all(|&v| v >= 0.0) {
            whole.push(polygon.clone());
            continue;
        }
        if d.iter().all(|&v| v < 0.0) {
            continue;
        }
        let cross = |i: usize| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            let f = d[i] / (d[i] - d[(i + 1) % n]);
            (p.0 + (q.0 - p.0) * f, p.1 + (q.1 - p.1) * f)
        };
        // The chains of the contour inside: from where it enters to where it leaves.
        let start = (0..n).find(|&i| d[i] < 0.0 && d[(i + 1) % n] >= 0.0).unwrap_or(0);
        let mut k = 0;
        while k < n {
            let i = (start + k) % n;
            if d[i] < 0.0 && d[(i + 1) % n] >= 0.0 {
                let mut chain = vec![cross(i)];
                let mut j = (i + 1) % n;
                let mut steps = k + 1;
                loop {
                    chain.push(polygon[j]);
                    let next = (j + 1) % n;
                    if d[next] < 0.0 {
                        chain.push(cross(j));
                        break;
                    }
                    j = next;
                    steps += 1;
                    if steps > n + 1 {
                        return one_piece(contours);
                    }
                }
                chains.push(chain);
                k = steps;
            } else {
                k += 1;
            }
        }
    }
    let mut ends: Vec<(f32, usize, bool)> = Vec::new();
    for (c, chain) in chains.iter().enumerate() {
        ends.push((along(chain[0]), c, true));
        ends.push((along(*chain.last().expect("a chain")), c, false));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Where each chain's entry and exit stand in the sorted order (`2 * chain + entry`).
    let mut rank = vec![0usize; chains.len() * 2];
    for (at, e) in ends.iter().enumerate() {
        rank[2 * e.1 + usize::from(e.2)] = at;
    }
    let partner = |c: usize, entry: bool| -> Option<(usize, bool)> {
        let other = ends.get(rank[2 * c + usize::from(entry)] ^ 1)?;
        Some((other.1, other.2))
    };
    let mut done = vec![false; chains.len()];
    let mut out = whole;
    for c0 in 0..chains.len() {
        if done[c0] {
            continue;
        }
        let mut poly: Vec<Pt> = Vec::new();
        let mut c = c0;
        loop {
            done[c] = true;
            poly.extend(chains[c].iter().copied());
            match partner(c, false) {
                // The way along the line from this chain's exit comes to another chain's entry.
                Some((next, true)) if next == c0 => break,
                Some((next, true)) if !done[next] => c = next,
                // The ends do not alternate (contours that cross): each contour on its own.
                _ => return one_piece(contours),
            }
        }
        if poly.len() >= 3 {
            out.push(poly);
        }
    }
    out
}

/// The contours of a shape cut to the inside of the convex polygon `clip` (`clip_half_multi` by each side: holes are cut into the polygons).
pub(crate) fn clip_convex_multi(contours: &[Vec<Pt>], clip: &[Pt]) -> Vec<Vec<Pt>> {
    let area: f32 = clip.iter().enumerate().map(|(i, a)| {
        let b = clip[(i + 1) % clip.len()];
        a.0 * b.1 - b.0 * a.1
    }).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut out = contours.to_vec();
    for (i, &a) in clip.iter().enumerate() {
        if out.is_empty() {
            break;
        }
        let b = clip[(i + 1) % clip.len()];
        out = clip_half_multi(&out, |p| sign * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)));
    }
    out
}

/// `polygon` cut to the inside of the convex polygon `clip`.
pub(crate) fn clip_convex(polygon: &[Pt], clip: &[Pt]) -> Vec<Pt> {
    let area: f32 = clip.iter().enumerate().map(|(i, a)| {
        let b = clip[(i + 1) % clip.len()];
        a.0 * b.1 - b.0 * a.1
    }).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut out = polygon.to_vec();
    for (i, &a) in clip.iter().enumerate() {
        if out.len() < 3 {
            break;
        }
        let b = clip[(i + 1) % clip.len()];
        out = clip_half(&out, |p| sign * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)));
    }
    out
}

/// Paint `fill` (a gradient) over the closed `subpaths` (a shape's own
/// coordinates in a `w` × `h` box), placed in the window by `map`;
/// `px_per_unit` is how many pixels a unit is (for the bands' width).
pub(crate) fn paint_gradient(
    window: &mut Window,
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    map: &dyn Fn(&[Pt]) -> Vec<Point<Pixels>>,
) {
    paint_gradient_color_mode(window, fill, subpaths, (w, h), px_per_unit, crate::shape_view::ColorMode::Color, map);
}

/// Paint `fill` (a gradient) with [`crate::shape_view::ColorMode`] applied (Color / Grayscale / HighContrast; K0265 T14).
pub(crate) fn paint_gradient_color_mode(
    window: &mut Window,
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    color_mode: crate::shape_view::ColorMode,
    map: &dyn Fn(&[Pt]) -> Vec<Point<Pixels>>,
) {
    paint_gradient_inner(window, fill, subpaths, (w, h), px_per_unit, true, color_mode, map);
}

pub fn paint_gradient_mode(
    window: &mut Window,
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    powerpoint: bool,
    map: &dyn Fn(&[Pt]) -> Vec<Point<Pixels>>,
) {
    paint_gradient_inner(window, fill, subpaths, (w, h), px_per_unit, powerpoint, crate::shape_view::ColorMode::Color, map);
}

fn paint_gradient_inner(
    window: &mut Window,
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    powerpoint: bool,
    color_mode: crate::shape_view::ColorMode,
    map: &dyn Fn(&[Pt]) -> Vec<Point<Pixels>>,
) {
    let cached = cached_gradient_bands(fill, subpaths, (w, h), px_per_unit, powerpoint);
    for (pieces, color) in cached.iter() {
        let color = if color_mode == crate::shape_view::ColorMode::Color {
            *color
        } else {
            crate::shape_view::apply_color_mode(Rgba::from(*color), color_mode)
        };
        if color.a <= 0.0 {
            continue;
        }
        let mut builder = PathBuilder::fill();
        let mut any = false;
        for piece in pieces.iter().filter(|p| p.len() >= 3) {
            let points = map(piece);
            builder.move_to(points[0]);
            for p in &points[1..] {
                builder.line_to(*p);
            }
            builder.close();
            any = true;
        }
        if any && let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }
}

fn hash_color(color: &ibis_doc_model::Color, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    color.rgb.0.hash(hasher);
    color.alpha.hash(hasher);
}

fn hash_stops(stops: &[ibis_doc_model::GradientStop], hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    stops.len().hash(hasher);
    for stop in stops {
        stop.position.hash(hasher);
        hash_color(&stop.color, hasher);
    }
}

fn hash_fill(fill: &Fill, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    std::mem::discriminant(fill).hash(hasher);
    match fill {
        Fill::None => {}
        Fill::Solid(c) => hash_color(c, hasher),
        Fill::Linear { angle, scaled, stops } => {
            angle.hash(hasher);
            scaled.hash(hasher);
            hash_stops(stops, hasher);
        }
        Fill::TileLinear { angle, scaled, stops, tile, flip } => {
            angle.hash(hasher);
            scaled.hash(hasher);
            hash_stops(stops, hasher);
            tile.hash(hasher);
            std::mem::discriminant(flip).hash(hasher);
        }
        Fill::Path { path, focus, stops } => {
            std::mem::discriminant(path).hash(hasher);
            focus.hash(hasher);
            hash_stops(stops, hasher);
        }
        Fill::Pattern { preset, foreground, background } => {
            preset.hash(hasher);
            hash_color(foreground, hasher);
            hash_color(background, hasher);
        }
        Fill::Image(media) => media.0.hash(hasher),
        Fill::TileImage { media, tx, ty, sx, sy, flip, align } => {
            media.0.hash(hasher);
            tx.hash(hasher);
            ty.hash(hasher);
            sx.hash(hasher);
            sy.hash(hasher);
            std::mem::discriminant(flip).hash(hasher);
            std::mem::discriminant(align).hash(hasher);
        }
        Fill::Blip(blip) => {
            blip.media.0.hash(hasher);
            blip.fill_rect.hash(hasher);
            blip.tile.is_some().hash(hasher);
            blip.rot_with_shape.hash(hasher);
        }
    }
}

fn subpaths_bits_eq(a: &[Vec<Pt>], b: &[Vec<Pt>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(sa, sb)| {
            sa.len() == sb.len()
                && sa
                    .iter()
                    .zip(sb.iter())
                    .all(|(&(ax, ay), &(bx, by))| ax.to_bits() == bx.to_bits() && ay.to_bits() == by.to_bits())
        })
}

fn gradient_cache_key(
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    powerpoint: bool,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hash_fill(fill, &mut hasher);
    subpaths.len().hash(&mut hasher);
    for sp in subpaths {
        sp.len().hash(&mut hasher);
        for &(x, y) in sp {
            x.to_bits().hash(&mut hasher);
            y.to_bits().hash(&mut hasher);
        }
    }
    w.to_bits().hash(&mut hasher);
    h.to_bits().hash(&mut hasher);
    px_per_unit.to_bits().hash(&mut hasher);
    powerpoint.hash(&mut hasher);
    hasher.finish()
}

struct CachedGradient {
    fill: Fill,
    subpaths: Vec<Vec<Pt>>,
    w_bits: u32,
    h_bits: u32,
    px_per_unit_bits: u32,
    powerpoint: bool,
    bands: std::rc::Rc<Vec<(Vec<Vec<Pt>>, Hsla)>>,
}

impl CachedGradient {
    fn matches(
        &self,
        fill: &Fill,
        subpaths: &[Vec<Pt>],
        (w, h): (f32, f32),
        px_per_unit: f32,
        powerpoint: bool,
    ) -> bool {
        self.w_bits == w.to_bits()
            && self.h_bits == h.to_bits()
            && self.px_per_unit_bits == px_per_unit.to_bits()
            && self.powerpoint == powerpoint
            && self.fill == *fill
            && subpaths_bits_eq(&self.subpaths, subpaths)
    }
}

fn cached_gradient_bands(
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    powerpoint: bool,
) -> std::rc::Rc<Vec<(Vec<Vec<Pt>>, Hsla)>> {
    ibis_tls::thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<u64, CachedGradient>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let key = gradient_cache_key(fill, subpaths, (w, h), px_per_unit, powerpoint);
    if let Some(bands) = CACHE.with(|c| {
        c.borrow()
            .get(&key)
            .filter(|entry| entry.matches(fill, subpaths, (w, h), px_per_unit, powerpoint))
            .map(|entry| entry.bands.clone())
    }) {
        return bands;
    }
    let mut out = Vec::new();
    gradient_pieces(fill, subpaths, (w, h), px_per_unit, powerpoint, &mut |pieces, color| {
        if pieces.iter().any(|p| p.len() >= 3) {
            out.push((pieces, color));
        }
    });
    let bands = std::rc::Rc::new(out);
    CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= 512 {
            map.clear();
        }
        map.insert(
            key,
            CachedGradient {
                fill: fill.clone(),
                subpaths: subpaths.to_vec(),
                w_bits: w.to_bits(),
                h_bits: h.to_bits(),
                px_per_unit_bits: px_per_unit.to_bits(),
                powerpoint,
                bands: bands.clone(),
            },
        );
    });
    bands
}

/// The bands `paint_gradient_mode` paints, in painting order (each laid over the ones before): polygons in the shape's own coordinates and the
/// colour of each, handed to `paint`. A soft edge (`soft_edge.rs`) takes them as layers of its picture, so every gradient is one code path.
pub(crate) fn gradient_pieces(
    fill: &Fill,
    subpaths: &[Vec<Pt>],
    (w, h): (f32, f32),
    px_per_unit: f32,
    powerpoint: bool,
    paint: &mut dyn FnMut(Vec<Vec<Pt>>, Hsla),
) {
    match fill {
        Fill::Linear { angle, scaled, stops } if !stops.is_empty() => {
            let a = (*angle as f32 / 60_000.0).to_radians();
            let n = if *scaled && w > 0.0 && h > 0.0 {
                (a.cos() / w, a.sin() / h)
            } else {
                (a.cos(), a.sin())
            };
            let t = |p: Pt| n.0 * p.0 + n.1 * p.1;
            let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(t);
            let (t0, t1) = corners.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            let extent = if *scaled && w > 0.0 && h > 0.0 {
                w.hypot(h) * px_per_unit
            } else {
                (t1 - t0) * px_per_unit
            };
            let bands = (extent.ceil() as usize).clamp(1, 256);
            let step = (t1 - t0) / bands as f32;
            // Each band reaches a pixel into the next, which is painted
            // over it, so that no seam shows between them.
            let overlap = n.0.hypot(n.1) / px_per_unit.max(1e-6);
            for i in 0..bands {
                let color = color_at_mode(stops, (i as f32 + 0.5) / bands as f32, powerpoint);
                if color.a <= 0.0 {
                    continue;
                }
                // (Not a see-through band: twice over, it would be darker.)
                let overlap = if color.a >= 1.0 { overlap } else { 0.0 };
                let lo = t0 + step * i as f32;
                let hi = if i + 1 == bands { t1 + overlap } else { lo + step + overlap };
                let parts = if i == 0 { subpaths.to_vec() } else { clip_half_multi(subpaths, |p| t(p) - lo) };
                let pieces: Vec<Vec<Pt>> = if i + 1 == bands { parts } else { clip_half_multi(&parts, |p| hi - t(p)) };
                paint(pieces, color);
            }
        }
        Fill::TileLinear { angle, scaled, stops, tile, flip } if !stops.is_empty() => {
            let [l, t, r, b] = tile.map(|v| v as f32 / 100_000.0);
            let tw = (w * (1.0 - r - l)).max(1.0);
            let th = (h * (1.0 - b - t)).max(1.0);
            let ox = w * l;
            let oy = h * t;
            let col_min = ((0.0 - ox) / tw).floor() as i32;
            let col_max = ((w - ox) / tw).ceil() as i32;
            let row_min = ((0.0 - oy) / th).floor() as i32;
            let row_max = ((h - oy) / th).ceil() as i32;
            let col_min = col_min.clamp(-10, 10);
            let col_max = col_max.clamp(-10, 10);
            let row_min = row_min.clamp(-10, 10);
            let row_max = row_max.clamp(-10, 10);

            for row in row_min..row_max {
                for col in col_min..col_max {
                    let x0 = ox + col as f32 * tw;
                    let x1 = x0 + tw;
                    let y0 = oy + row as f32 * th;
                    let y1 = y0 + th;

                    let is_flip_x = match flip {
                        ibis_doc_model::TileFlip::X | ibis_doc_model::TileFlip::Xy => col.rem_euclid(2) == 1,
                        _ => false,
                    };
                    let is_flip_y = match flip {
                        ibis_doc_model::TileFlip::Y | ibis_doc_model::TileFlip::Xy => row.rem_euclid(2) == 1,
                        _ => false,
                    };

                    let mut tile_angle = *angle;
                    if is_flip_x {
                        tile_angle = 10_800_000 - tile_angle;
                    }
                    if is_flip_y {
                        tile_angle = -tile_angle;
                    }
                    let tile_angle = tile_angle.rem_euclid(21_600_000);

                    let tile_subpaths: Vec<Vec<Pt>> = subpaths
                        .iter()
                        .map(|s| {
                            let s = clip_half(s, |p| p.0 - x0);
                            let s = clip_half(&s, |p| x1 - p.0);
                            let s = clip_half(&s, |p| p.1 - y0);
                            clip_half(&s, |p| y1 - p.1)
                        })
                        .filter(|s| s.len() >= 3)
                        .collect();
                    if tile_subpaths.is_empty() {
                        continue;
                    }

                    let a = (tile_angle as f32 / 60_000.0).to_radians();
                    let n = if *scaled && tw > 0.0 && th > 0.0 {
                        (a.cos() / tw, a.sin() / th)
                    } else {
                        (a.cos(), a.sin())
                    };
                    let t_proj = |p: Pt| n.0 * (p.0 - x0) + n.1 * (p.1 - y0);
                    let corners = [(0.0, 0.0), (tw, 0.0), (tw, th), (0.0, th)].map(|(px, py)| n.0 * px + n.1 * py);
                    let (t0, t1) = corners.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
                    let extent = if *scaled && tw > 0.0 && th > 0.0 {
                        tw.hypot(th) * px_per_unit
                    } else {
                        (t1 - t0) * px_per_unit
                    };
                    let bands = (extent.ceil() as usize).clamp(1, 256);
                    let step = (t1 - t0) / bands as f32;
                    let overlap = n.0.hypot(n.1) / px_per_unit.max(1e-6);
                    for i in 0..bands {
                        let color = color_at(stops, (i as f32 + 0.5) / bands as f32);
                        if color.a <= 0.0 {
                            continue;
                        }
                        let overlap = if color.a >= 1.0 { overlap } else { 0.0 };
                        let lo = t0 + step * i as f32;
                        let hi = if i + 1 == bands { t1 + overlap } else { lo + step + overlap };
                        let pieces: Vec<Vec<Pt>> = clip_half_multi(&clip_half_multi(&tile_subpaths, |p| t_proj(p) - lo), |p| hi - t_proj(p));
                        paint(pieces, color);
                    }
                }
            }
        }
        Fill::Path { path, focus, stops } if !stops.is_empty() => {
            let [l, t, r, b] = focus.map(|v| v as f32 / 100_000.0);
            let inner = (l * w, t * h, w - r * w, h - b * h);
            let inner = (inner.0.min(inner.2), inner.1.min(inner.3), inner.0.max(inner.2), inner.1.max(inner.3));
            let centre = ((inner.0 + inner.2) / 2.0, (inner.1 + inner.3) / 2.0);
            let lerp = |a: f32, b: f32, s: f32| a + (b - a) * s;
            let extent = w.max(h) / 2.0 * px_per_unit * if *path == GradientPath::Circle { std::f32::consts::SQRT_2 } else { 1.0 };
            let bands = (extent.ceil() as usize).clamp(1, 256);
            let semi_transparent = stops.iter().any(|st| !st.color.alpha.is_opaque());
            let signed_area = |p: &[Pt]| -> f32 {
                p.iter().enumerate().map(|(i, a)| {
                    let b = p[(i + 1) % p.len()];
                    a.0 * b.1 - b.0 * a.1
                }).sum::<f32>() / 2.0
            };
            let point_in_poly = |p: &[Pt], point: Pt| -> bool {
                let mut inside = false;
                for (i, a) in p.iter().enumerate() {
                    let b = p[(i + 1) % p.len()];
                    if (a.1 > point.1) != (b.1 > point.1) && point.0 < (b.0 - a.0) * (point.1 - a.1) / (b.1 - a.1) + a.0 {
                        inside = !inside;
                    }
                }
                inside
            };
            let with_winding = |mut p: Vec<Pt>, positive: bool| -> Vec<Pt> {
                let a = signed_area(&p);
                if (positive && a < 0.0) || (!positive && a > 0.0) {
                    p.reverse();
                }
                p
            };
            let contours_at = |s: f32| -> Vec<Vec<Pt>> {
                match path {
                    GradientPath::Shape => {
                        let scaled = |sub: &Vec<Pt>| -> Vec<Pt> { sub.iter().map(|&(x, y)| (centre.0 + (x - centre.0) * s, centre.1 + (y - centre.1) * s)).collect() };
                        // A hole (a part inside a bigger one, as a donut's) stays where it is, cut to the
                        // band's outline: scaled with the rest it would be filled with the bands.
                        let area = |p: &Vec<Pt>| -> f32 { signed_area(p).abs() };
                        subpaths
                            .iter()
                            .enumerate()
                            .map(|(j, sub)| {
                                let first = sub.first().copied().unwrap_or((0.0, 0.0));
                                let holder = subpaths.iter().enumerate().find(|(i, other)| *i != j && other.len() >= 3 && area(other) > area(sub) && point_in_poly(other, first));
                                match holder {
                                    Some((_, outer)) if sub.len() >= 3 => clip_convex(sub, &scaled(outer)),
                                    _ => scaled(sub),
                                }
                            })
                            .collect()
                    }
                    GradientPath::Rect => {
                        let rect = [
                            (lerp(inner.0, 0.0, s), lerp(inner.1, 0.0, s)),
                            (lerp(inner.2, w, s), lerp(inner.1, 0.0, s)),
                            (lerp(inner.2, w, s), lerp(inner.3, h, s)),
                            (lerp(inner.0, 0.0, s), lerp(inner.3, h, s)),
                        ];
                        clip_convex_multi(subpaths, &rect)
                    }
                    GradientPath::Circle => {
                        // The last stop is on the circle through the box's
                        // corners (measured: round, not an ellipse, in a
                        // box wider than it is tall).
                        let c = (lerp(centre.0, w / 2.0, s), lerp(centre.1, h / 2.0, s));
                        let r = lerp((inner.2 - inner.0).hypot(inner.3 - inner.1) / 2.0, w.hypot(h) / 2.0, s);
                        let (rx, ry) = (r, r);
                        let ellipse: Vec<Pt> = (0..72)
                            .map(|j| {
                                let a = j as f32 / 72.0 * std::f32::consts::TAU;
                                (c.0 + rx * a.cos(), c.1 + ry * a.sin())
                            })
                            .collect();
                        clip_convex_multi(subpaths, &ellipse)
                    }
                }
            };
            if semi_transparent {
                // K0265 (R3 / T05 / T07): for semi-transparent path gradients, paint non-overlapping annular
                // rings (outer + inner cutout under NonZero winding) so inner pixels are painted once instead
                // of being over-composited up to `bands` times. Multi-contour holes (e.g. donuts) invert their
                // winding polarity so true shape holes remain empty.
                let orient_slice = |raw: Vec<Vec<Pt>>, outer_positive: bool| -> Vec<Vec<Pt>> {
                    let valid: Vec<Vec<Pt>> = raw
                        .into_iter()
                        .filter(|p| p.len() >= 3 && signed_area(p).abs() > 1e-4)
                        .collect();
                    let areas: Vec<f32> = valid.iter().map(|p| signed_area(p).abs()).collect();
                    valid
                        .iter()
                        .enumerate()
                        .map(|(j, p)| {
                            let sample = p[0];
                            let depth = valid
                                .iter()
                                .enumerate()
                                .filter(|(i, other)| *i != j && areas[*i] > areas[j] && point_in_poly(other, sample))
                                .count();
                            let is_hole = depth % 2 == 1;
                            with_winding(p.clone(), if is_hole { !outer_positive } else { outer_positive })
                        })
                        .collect()
                };
                for i in 0..bands {
                    let color = color_at_mode(stops, (i as f32 + 0.5) / bands as f32, powerpoint);
                    if color.a <= 0.0 {
                        continue;
                    }
                    let s_hi = (i + 1) as f32 / bands as f32;
                    let mut pieces = orient_slice(contours_at(s_hi), true);
                    if i > 0 {
                        let s_lo = i as f32 / bands as f32;
                        pieces.extend(orient_slice(contours_at(s_lo), false));
                    }
                    if !pieces.is_empty() {
                        paint(pieces, color);
                    }
                }
            } else {
                // Opaque path gradients: paint nested solid contours from the outside in (no hairline seam between bands).
                for i in (0..bands).rev() {
                    let s = (i + 1) as f32 / bands as f32;
                    let color = color_at_mode(stops, (i as f32 + 0.5) / bands as f32, powerpoint);
                    paint(contours_at(s), color);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {

    // (Timing only: cargo test --release gradient_clip_timing -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn gradient_clip_timing() {
        let contours: Vec<Vec<(f32, f32)>> = (0..300)
            .map(|k| {
                let (cx, cy) = ((k % 20) as f32 * 30.0, (k / 20) as f32 * 30.0);
                (0..48).map(|i| { let a = i as f32 / 48.0 * std::f32::consts::TAU; (cx + 12.0 * a.cos() * (1.0 + 0.3 * (3.0 * a).sin()), cy + 12.0 * a.sin()) }).collect()
            })
            .collect();
        let now = ibis_office_base::clock::Instant::now();
        let mut n = 0;
        for b in 0..256 {
            let lo = b as f32 * 2.4;
            let parts = super::clip_half_multi(&contours, |p| p.0 - lo);
            n += super::clip_half_multi(&parts, |p| lo + 2.4 - p.0).len();
        }
        println!("multi: {:?} ({n} polygons)", now.elapsed());
        let now = ibis_office_base::clock::Instant::now();
        let mut m = 0;
        for b in 0..256 {
            let lo = b as f32 * 2.4;
            for c in &contours {
                let a = clip_half(c, |p| p.0 - lo);
                m += clip_half(&a, |p| lo + 2.4 - p.0).len().min(1);
            }
        }
        println!("single: {:?} ({m})", now.elapsed());
    }

    // A band across the notch of a U cuts it into two polygons, with no edge run twice along the band's side (which poppler draws as a hair).
    #[test]
    fn a_band_across_a_notch_leaves_separate_polygons() {
        // A U: 0..6 wide, 0..6 high, with the notch 2..4 wide from the top down to y = 2.
        let u = vec![(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (4.0, 6.0), (4.0, 2.0), (2.0, 2.0), (2.0, 6.0), (0.0, 6.0)];
        let upper = clip_half_all(&u, |p| p.1 - 3.0);
        assert_eq!(upper.len(), 2, "two arms: {upper:?}");
        let area = |p: &Vec<(f32, f32)>| p.iter().enumerate().map(|(i, a)| { let b = p[(i + 1) % p.len()]; a.0 * b.1 - b.0 * a.1 }).sum::<f32>().abs() / 2.0;
        let total: f32 = upper.iter().map(area).sum();
        assert!((total - 2.0 * 2.0 * 3.0).abs() < 1e-3, "{total}");
        assert!(upper.iter().all(|p| p.iter().all(|q| q.1 >= 3.0 - 1e-4)));
        // A ring (an outer square and a hole the other way round): the band across the hole is two polygons that have no edge on the other's.
        let ring = vec![vec![(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)], vec![(2.0, 2.0), (2.0, 4.0), (4.0, 4.0), (4.0, 2.0)]];
        let band = super::clip_half_multi(&super::clip_half_multi(&ring, |p| p.0 - 2.5), |p| 3.5 - p.0);
        assert_eq!(band.len(), 2, "{band:?}");
        assert!((band.iter().map(area).sum::<f32>() - 4.0).abs() < 1e-3, "the band of the ring is 1 wide and 6 - 2 high: {band:?}");
        // The whole of it above the cut and none above it are not split.
        assert_eq!(clip_half_all(&u, |p| p.1 + 1.0).len(), 1);
        assert!(clip_half_all(&u, |p| p.1 - 7.0).is_empty());
    }
    use super::{DocColor, GradientStop, clip_convex, clip_half, clip_half_all, color_at};
    use gpui_kit::Rgba;
    use ibis_doc_model::Rgb;

    #[test]
    fn colours_mix_as_powerpoint_mixes_them() {
        let stop = |position, rgb| GradientStop { position, color: DocColor::opaque(Rgb(rgb)) };
        let stops = [stop(0, 0xFFC000), stop(100_000, 0x4472C4)];
        let mid: Rgba = color_at(&stops, 0.5).into();
        // PowerPoint paints (206, 173, 143) there; not (162, 153, 98).
        assert!((mid.r * 255.0 - 208.0).abs() < 2.0 && (mid.g * 255.0 - 172.5).abs() < 2.0 && (mid.b * 255.0 - 147.0).abs() < 2.0, "{mid:?}");
        // With three stops, the plain mix.
        let three = [stop(0, 0xFF0000), stop(50_000, 0xFFFF00), stop(100_000, 0x0070C0)];
        let c: Rgba = color_at(&three, 0.75).into();
        assert!((c.r * 255.0 - 127.5).abs() < 1.0 && (c.g * 255.0 - 183.5).abs() < 1.0, "{c:?}");
    }

    #[test]
    fn a_square_cut_to_a_band() {
        let square = vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let band = clip_half(&clip_half(&square, |p| p.0 - 2.0), |p| 5.0 - p.0);
        let xs: Vec<f32> = band.iter().map(|p| p.0).collect();
        assert!(xs.iter().all(|x| (2.0..=5.0).contains(x)), "{band:?}");
        let diamond = [(5.0, 0.0), (10.0, 5.0), (5.0, 10.0), (0.0, 5.0)];
        let cut = clip_convex(&square, &diamond);
        let area: f32 = cut.iter().enumerate().map(|(i, a)| { let b = cut[(i + 1) % cut.len()]; a.0 * b.1 - b.0 * a.1 }).sum::<f32>().abs() / 2.0;
        assert!((area - 50.0).abs() < 0.01, "{cut:?}");
    }

    #[test]
    fn gradient_cache_reuses_and_distinguishes_inputs() {
        let stop = |position, rgb| GradientStop { position, color: DocColor::opaque(Rgb(rgb)) };
        let fill_a = ibis_doc_model::Fill::Linear {
            angle: 0,
            scaled: false,
            stops: vec![stop(0, 0xFF0000), stop(100_000, 0x0000FF)],
        };
        let fill_b = ibis_doc_model::Fill::Linear {
            angle: 5_400_000,
            scaled: false,
            stops: vec![stop(0, 0xFF0000), stop(100_000, 0x0000FF)],
        };
        let square = vec![vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]];
        let a1 = super::cached_gradient_bands(&fill_a, &square, (100.0, 100.0), 1.0, false);
        let a2 = super::cached_gradient_bands(&fill_a, &square, (100.0, 100.0), 1.0, false);
        let b1 = super::cached_gradient_bands(&fill_b, &square, (100.0, 100.0), 1.0, false);
        assert!(std::rc::Rc::ptr_eq(&a1, &a2), "identical gradient parameters should hit cache");
        assert!(!std::rc::Rc::ptr_eq(&a1, &b1), "different angle should produce distinct cached bands");
        assert!(!a1.is_empty());
        assert!(!b1.is_empty());
    }
}
