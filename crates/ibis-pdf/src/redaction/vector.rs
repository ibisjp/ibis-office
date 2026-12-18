// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Vector path and shading removal/clipping for irreversible PDF redaction (#405 R7 / D3).
//!
//! Subpaths wholly inside a redaction rectangle (such as outlined glyphs or vector shapes) are
//! physically removed from the content stream. Paths partially crossing a redaction rectangle are
//! clipped in page space to the strict exterior so zero interior coordinates survive while pixels
//! outside the rectangle remain unchanged (R13).

use crate::redaction::content::{ContentOp, INTERSECT_EPS, Matrix, RectF64, cos_num};

#[derive(Clone, Debug)]
enum PathSeg {
    Line((f64, f64)),
    Cubic((f64, f64), (f64, f64), (f64, f64), (f64, f64)),
}

#[derive(Clone, Debug)]
struct Subpath {
    raw_ops: Vec<ContentOp>,
    start: (f64, f64),
    current: (f64, f64),
    segments: Vec<PathSeg>,
    closed: bool,
    bbox: Option<RectF64>,
}

impl Subpath {
    fn new(start: (f64, f64), op: ContentOp) -> Self {
        Self {
            raw_ops: vec![op],
            start,
            current: start,
            segments: Vec::new(),
            closed: false,
            bbox: Some(RectF64::normalized(start.0, start.1, start.0, start.1)),
        }
    }

    fn expand_bbox(&mut self, x: f64, y: f64) {
        let pt = RectF64::normalized(x, y, x, y);
        self.bbox = Some(match self.bbox {
            Some(b) => b.union(pt),
            None => pt,
        });
    }

    fn flatten_points(&self) -> Vec<(f64, f64)> {
        let mut pts = Vec::new();
        if self.segments.is_empty() {
            return pts;
        }
        pts.push(self.start);
        for seg in &self.segments {
            match *seg {
                PathSeg::Line(p1) => pts.push(p1),
                PathSeg::Cubic(p0, p1, p2, p3) => {
                    const STEPS: usize = 12;
                    for s in 1..=STEPS {
                        let t = s as f64 / STEPS as f64;
                        let mt = 1.0 - t;
                        let x = mt * mt * mt * p0.0
                            + 3.0 * mt * mt * t * p1.0
                            + 3.0 * mt * t * t * p2.0
                            + t * t * t * p3.0;
                        let y = mt * mt * mt * p0.1
                            + 3.0 * mt * mt * t * p1.1
                            + 3.0 * mt * t * t * p2.1
                            + t * t * t * p3.1;
                        pts.push((x, y));
                    }
                }
            }
        }
        pts
    }
}

/// Accumulates pending path construction operators (`m`, `l`, `c`, `v`, `y`, `h`, `re`)
/// until a painting or clipping terminator (`S`, `s`, `f`, `F`, `f*`, `B`, `B*`, `b`, `b*`, `n`).
#[derive(Clone, Debug, Default)]
pub struct PathBuilder {
    subpaths: Vec<Subpath>,
    pending_clip: Option<Vec<u8>>, // `W` or `W*`
}

impl PathBuilder {
    pub fn is_empty(&self) -> bool {
        self.subpaths.is_empty() && self.pending_clip.is_none()
    }

    pub fn clear(&mut self) {
        self.subpaths.clear();
        self.pending_clip = None;
    }

    pub fn set_clip(&mut self, op: &[u8]) {
        self.pending_clip = Some(op.to_vec());
    }

    pub fn pending_clip(&self) -> Option<&[u8]> {
        self.pending_clip.as_deref()
    }

    /// Bounding box of the currently built path in page space.
    pub fn page_bbox(&self) -> Option<RectF64> {
        let mut acc: Option<RectF64> = None;
        for sp in &self.subpaths {
            if let Some(b) = sp.bbox {
                acc = Some(match acc {
                    Some(a) => a.union(b),
                    None => b,
                });
            }
        }
        acc
    }

    pub fn push_op(&mut self, op: ContentOp, ctm: Matrix) -> bool {
        match op.operator.as_slice() {
            b"m" if op.operands.len() >= 2 => {
                if let (Some(x), Some(y)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    let pt = ctm.transform_point(x, y);
                    self.subpaths.push(Subpath::new(pt, op));
                    return true;
                }
                false
            }
            b"l" if op.operands.len() >= 2 => {
                if let (Some(x), Some(y)) = (op.operands[0].as_f64(), op.operands[1].as_f64())
                    && let Some(sp) = self.subpaths.last_mut()
                {
                    let pt = ctm.transform_point(x, y);
                    sp.segments.push(PathSeg::Line(pt));
                    sp.current = pt;
                    sp.expand_bbox(pt.0, pt.1);
                    sp.raw_ops.push(op);
                    return true;
                }
                false
            }
            b"c" if op.operands.len() >= 6 => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    op.operands[0].as_f64(),
                    op.operands[1].as_f64(),
                    op.operands[2].as_f64(),
                    op.operands[3].as_f64(),
                    op.operands[4].as_f64(),
                    op.operands[5].as_f64(),
                ) && let Some(sp) = self.subpaths.last_mut()
                {
                    let p0 = sp.current;
                    let p1 = ctm.transform_point(x1, y1);
                    let p2 = ctm.transform_point(x2, y2);
                    let p3 = ctm.transform_point(x3, y3);
                    sp.segments.push(PathSeg::Cubic(p0, p1, p2, p3));
                    sp.current = p3;
                    sp.expand_bbox(p1.0, p1.1);
                    sp.expand_bbox(p2.0, p2.1);
                    sp.expand_bbox(p3.0, p3.1);
                    sp.raw_ops.push(op);
                    return true;
                }
                false
            }
            b"v" if op.operands.len() >= 4 => {
                if let (Some(x2), Some(y2), Some(x3), Some(y3)) = (
                    op.operands[0].as_f64(),
                    op.operands[1].as_f64(),
                    op.operands[2].as_f64(),
                    op.operands[3].as_f64(),
                ) && let Some(sp) = self.subpaths.last_mut()
                {
                    let p0 = sp.current;
                    let p2 = ctm.transform_point(x2, y2);
                    let p3 = ctm.transform_point(x3, y3);
                    sp.segments.push(PathSeg::Cubic(p0, p0, p2, p3));
                    sp.current = p3;
                    sp.expand_bbox(p2.0, p2.1);
                    sp.expand_bbox(p3.0, p3.1);
                    sp.raw_ops.push(op);
                    return true;
                }
                false
            }
            b"y" if op.operands.len() >= 4 => {
                if let (Some(x1), Some(y1), Some(x3), Some(y3)) = (
                    op.operands[0].as_f64(),
                    op.operands[1].as_f64(),
                    op.operands[2].as_f64(),
                    op.operands[3].as_f64(),
                ) && let Some(sp) = self.subpaths.last_mut()
                {
                    let p0 = sp.current;
                    let p1 = ctm.transform_point(x1, y1);
                    let p3 = ctm.transform_point(x3, y3);
                    sp.segments.push(PathSeg::Cubic(p0, p1, p3, p3));
                    sp.current = p3;
                    sp.expand_bbox(p1.0, p1.1);
                    sp.expand_bbox(p3.0, p3.1);
                    sp.raw_ops.push(op);
                    return true;
                }
                false
            }
            b"h" => {
                if let Some(sp) = self.subpaths.last_mut() {
                    if sp.current != sp.start {
                        let start = sp.start;
                        sp.segments.push(PathSeg::Line(start));
                        sp.current = start;
                    }
                    sp.closed = true;
                    sp.raw_ops.push(op);
                    return true;
                }
                false
            }
            b"re" if op.operands.len() >= 4 => {
                if let (Some(x), Some(y), Some(w), Some(h)) = (
                    op.operands[0].as_f64(),
                    op.operands[1].as_f64(),
                    op.operands[2].as_f64(),
                    op.operands[3].as_f64(),
                ) {
                    let p0 = ctm.transform_point(x, y);
                    let p1 = ctm.transform_point(x + w, y);
                    let p2 = ctm.transform_point(x + w, y + h);
                    let p3 = ctm.transform_point(x, y + h);
                    let mut sp = Subpath::new(p0, op);
                    sp.segments.push(PathSeg::Line(p1));
                    sp.segments.push(PathSeg::Line(p2));
                    sp.segments.push(PathSeg::Line(p3));
                    sp.segments.push(PathSeg::Line(p0));
                    sp.current = p0;
                    sp.closed = true;
                    sp.expand_bbox(p1.0, p1.1);
                    sp.expand_bbox(p2.0, p2.1);
                    sp.expand_bbox(p3.0, p3.1);
                    self.subpaths.push(sp);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Flush path construction operators verbatim (used for `n` clipping or when no redaction rect intersects).
    pub fn flush_raw(&mut self, terminator: ContentOp, out: &mut Vec<ContentOp>) {
        for sp in self.subpaths.drain(..) {
            out.extend(sp.raw_ops);
        }
        if let Some(clip_op) = self.pending_clip.take() {
            out.push(ContentOp::new(&clip_op, Vec::new()));
        }
        out.push(terminator);
    }

    /// Flush a painted path (`S`, `s`, `f`, `F`, `f*`, `B`, `B*`, `b`, `b*`), removing any subpaths
    /// wholly inside `rects` and clipping partially overlapping subpaths to the strict exterior.
    /// Returns `(vectors_modified_count)`.
    pub fn flush_painted(
        &mut self,
        paint_op: ContentOp,
        ctm: Matrix,
        rects: &[RectF64],
        out: &mut Vec<ContentOp>,
    ) -> usize {
        if self.subpaths.is_empty() {
            if let Some(clip_op) = self.pending_clip.take() {
                out.push(ContentOp::new(&clip_op, Vec::new()));
            }
            out.push(paint_op);
            return 0;
        }

        // Fast path: if no subpath intersects any redaction rect, emit 100% verbatim.
        let any_hit = self.subpaths.iter().any(|sp| {
            sp.bbox
                .is_some_and(|b| rects.iter().any(|r| b.intersects(*r)))
        });
        if !any_hit {
            self.flush_raw(paint_op, out);
            return 0;
        }

        let op_name = paint_op.operator.as_slice();
        let is_fill = matches!(op_name, b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*");
        let is_stroke = matches!(op_name, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*");
        let closes_first = matches!(op_name, b"s" | b"b" | b"b*");
        let even_odd = matches!(op_name, b"f*" | b"B*" | b"b*");

        // If a clipping operator was attached to this painted path (`W f` / `W* S`), preserve the clip
        // only if at least part of the path lies outside redaction rects.
        let clip_op = self.pending_clip.take();
        let subpaths = std::mem::take(&mut self.subpaths);

        let all_contained = subpaths
            .iter()
            .all(|sp| sp.bbox.is_some_and(|b| rects.iter().any(|r| b.contained_in(*r))));
        if all_contained {
            // Every subpath lies strictly inside a redaction rect -> physically drop everything!
            return subpaths.len();
        }

        if let Some(clip) = clip_op {
            // Emit non-contained subpaths as clipping path so exterior content retains its clip.
            let mut emitted_clip = false;
            for sp in &subpaths {
                if sp.bbox.is_some_and(|b| rects.iter().any(|r| b.contained_in(*r))) {
                    continue;
                }
                out.extend(sp.raw_ops.iter().cloned());
                emitted_clip = true;
            }
            if emitted_clip {
                out.push(ContentOp::new(&clip, Vec::new()));
                out.push(ContentOp::new(b"n", Vec::new()));
            }
        }

        let Some(inv_ctm) = ctm.invert() else {
            // Degenerate CTM: drop intersecting subpaths safely.
            let mut untouched = Vec::new();
            let mut dropped = 0usize;
            for sp in subpaths {
                if sp.bbox.is_some_and(|b| rects.iter().any(|r| b.intersects(*r))) {
                    dropped += 1;
                } else {
                    untouched.extend(sp.raw_ops);
                }
            }
            if !untouched.is_empty() {
                out.extend(untouched);
                out.push(paint_op);
            }
            return dropped;
        };

        let mut modified = 0usize;
        let mut fill_ops: Vec<ContentOp> = Vec::new();
        let mut stroke_ops: Vec<ContentOp> = Vec::new();

        for sp in subpaths {
            let Some(bbox) = sp.bbox else {
                continue;
            };
            if !rects.iter().any(|r| bbox.intersects(*r)) {
                if is_fill {
                    fill_ops.extend(sp.raw_ops.iter().cloned());
                }
                if is_stroke {
                    stroke_ops.extend(sp.raw_ops.iter().cloned());
                }
                continue;
            }
            // Partially overlapping subpath: clip in page space against complement of `rects`.
            let pts = sp.flatten_points();
            if pts.len() < 2 {
                continue;
            }

            // For a stroked-only subpath (such as a hollow table cell border surrounding redacted text),
            // if none of its actual edge segments intersect any redaction rect, preserve `raw_ops` verbatim
            // so closed corner joins (`re` / `h`) remain pixel-identical (R13).
            if is_stroke && !is_fill {
                let mut segs: Vec<((f64, f64), (f64, f64))> =
                    pts.windows(2).map(|w| (w[0], w[1])).collect();
                if (sp.closed || closes_first)
                    && let (Some(&first), Some(&last)) = (pts.first(), pts.last())
                    && (first.0 - last.0).abs() + (first.1 - last.1).abs() > 1e-6
                {
                    segs.push((last, first));
                }
                if !segs
                    .iter()
                    .any(|&(a, b)| rects.iter().any(|&r| segment_intersects_rect(a, b, r)))
                {
                    stroke_ops.extend(sp.raw_ops.iter().cloned());
                    continue;
                }
            }

            modified += 1;
            if rects.iter().any(|r| bbox.contained_in(*r)) {
                continue;
            }

            if is_fill {
                let polys = subtract_rects_from_polygon(&pts, rects);
                for poly in polys {
                    emit_polygon_ops(&poly, inv_ctm, &mut fill_ops);
                }
            }
            if is_stroke {
                let mut segs: Vec<((f64, f64), (f64, f64))> =
                    pts.windows(2).map(|w| (w[0], w[1])).collect();
                if (sp.closed || closes_first)
                    && let (Some(&first), Some(&last)) = (pts.first(), pts.last())
                    && (first.0 - last.0).abs() + (first.1 - last.1).abs() > 1e-6
                {
                    segs.push((last, first));
                }
                let ext_segs = subtract_rects_from_segments(segs, rects);
                for (a, b) in ext_segs {
                    let ua = inv_ctm.transform_point(a.0, a.1);
                    let ub = inv_ctm.transform_point(b.0, b.1);
                    stroke_ops.push(ContentOp::new(b"m", vec![cos_num(ua.0), cos_num(ua.1)]));
                    stroke_ops.push(ContentOp::new(b"l", vec![cos_num(ub.0), cos_num(ub.1)]));
                }
            }
        }

        if is_fill && !fill_ops.is_empty() {
            out.extend(fill_ops);
            out.push(ContentOp::new(if even_odd { b"f*" } else { b"f" }, Vec::new()));
        }
        if is_stroke && !stroke_ops.is_empty() {
            out.extend(stroke_ops);
            out.push(ContentOp::new(b"S", Vec::new()));
        }
        modified
    }
}

/// Emit a shading (`sh`) operator with redaction applied:
/// - wholly inside a redaction rect -> dropped completely (R7),
/// - wholly outside -> emitted verbatim,
/// - partially overlapping -> clipped out around the redaction rects using even-odd clip (`W* n`).
pub fn emit_redacted_shading(
    op: ContentOp,
    shading_page_bbox: RectF64,
    page_box: RectF64,
    ctm: Matrix,
    rects: &[RectF64],
    out: &mut Vec<ContentOp>,
) -> usize {
    if !rects.iter().any(|r| shading_page_bbox.intersects(*r)) {
        out.push(op);
        return 0;
    }
    if rects.iter().any(|r| shading_page_bbox.contained_in(*r)) {
        return 1;
    }
    let Some(inv_ctm) = ctm.invert() else {
        return 1;
    };
    let outer = page_box.union(shading_page_bbox);
    out.push(ContentOp::new(b"q", Vec::new()));
    emit_rect_in_user_space(outer, inv_ctm, out);
    for &r in rects {
        if shading_page_bbox.intersects(r) {
            emit_rect_in_user_space(r, inv_ctm, out);
        }
    }
    out.push(ContentOp::new(b"W*", Vec::new()));
    out.push(ContentOp::new(b"n", Vec::new()));
    out.push(op);
    out.push(ContentOp::new(b"Q", Vec::new()));
    1
}

fn emit_rect_in_user_space(r: RectF64, inv_ctm: Matrix, out: &mut Vec<ContentOp>) {
    let corners = [
        inv_ctm.transform_point(r.x0, r.y0),
        inv_ctm.transform_point(r.x1, r.y0),
        inv_ctm.transform_point(r.x1, r.y1),
        inv_ctm.transform_point(r.x0, r.y1),
    ];
    out.push(ContentOp::new(b"m", vec![cos_num(corners[0].0), cos_num(corners[0].1)]));
    for pt in &corners[1..] {
        out.push(ContentOp::new(b"l", vec![cos_num(pt.0), cos_num(pt.1)]));
    }
    out.push(ContentOp::new(b"h", Vec::new()));
}

fn emit_polygon_ops(poly: &[(f64, f64)], inv_ctm: Matrix, out: &mut Vec<ContentOp>) {
    if poly.len() < 3 {
        return;
    }
    let p0 = inv_ctm.transform_point(poly[0].0, poly[0].1);
    out.push(ContentOp::new(b"m", vec![cos_num(p0.0), cos_num(p0.1)]));
    for &(x, y) in &poly[1..] {
        let p = inv_ctm.transform_point(x, y);
        out.push(ContentOp::new(b"l", vec![cos_num(p.0), cos_num(p.1)]));
    }
    out.push(ContentOp::new(b"h", Vec::new()));
}

/// Return `true` if segment `a -> b` intersects the interior of rectangle `r`.
fn segment_intersects_rect(a: (f64, f64), b: (f64, f64), r: RectF64) -> bool {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let checks = [
        (-dx, a.0 - r.x0),
        (dx, r.x1 - a.0),
        (-dy, a.1 - r.y0),
        (dy, r.y1 - a.1),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-12 {
            if q < -INTERSECT_EPS {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                if t > t0 {
                    t0 = t;
                }
            } else {
                if t < t0 {
                    return false;
                }
                if t < t1 {
                    t1 = t;
                }
            }
        }
    }
    t0 < t1 - 1e-9
}

/// Subtract all `rects` from a list of line segments in page space, returning only strictly exterior segments.
fn subtract_rects_from_segments(
    mut segs: Vec<((f64, f64), (f64, f64))>,
    rects: &[RectF64],
) -> Vec<((f64, f64), (f64, f64))> {
    for &r in rects {
        // limit-ok: bounded by segments already in memory
        let mut next = Vec::with_capacity(segs.len());
        for (a, b) in segs {
            subtract_rect_from_segment(a, b, r, &mut next);
        }
        segs = next;
    }
    segs
}

/// Split segment `a -> b` around rectangle `r` using Liang-Barsky parametric clipping,
/// pushing only the 0, 1, or 2 pieces lying strictly outside `r`.
fn subtract_rect_from_segment(
    a: (f64, f64),
    b: (f64, f64),
    r: RectF64,
    out: &mut Vec<((f64, f64), (f64, f64))>,
) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let checks = [
        (-dx, a.0 - r.x0),
        (dx, r.x1 - a.0),
        (-dy, a.1 - r.y0),
        (dy, r.y1 - a.1),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                // Parallel and strictly outside -> keep entire segment.
                out.push((a, b));
                return;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    out.push((a, b));
                    return;
                }
                if t > t0 {
                    t0 = t;
                }
            } else {
                if t < t0 {
                    out.push((a, b));
                    return;
                }
                if t < t1 {
                    t1 = t;
                }
            }
        }
    }
    if t0 >= t1 - 1e-9 {
        out.push((a, b));
        return;
    }
    if t0 > 1e-6 {
        let mid = (a.0 + dx * t0, a.1 + dy * t0);
        out.push((a, mid));
    }
    if t1 < 1.0 - 1e-6 {
        let mid = (a.0 + dx * t1, a.1 + dy * t1);
        out.push((mid, b));
    }
}

/// Subtract all `rects` from a polygon via exact 4-strip half-plane decomposition (Sutherland-Hodgman).
fn subtract_rects_from_polygon(poly: &[(f64, f64)], rects: &[RectF64]) -> Vec<Vec<(f64, f64)>> {
    let mut polys: Vec<Vec<(f64, f64)>> = vec![poly.to_vec()];
    for &r in rects {
        let mut next = Vec::new();
        for p in polys {
            let Some(pb) = polygon_bbox(&p) else {
                continue;
            };
            if !pb.intersects(r) {
                next.push(p);
                continue;
            }
            if pb.contained_in(r) {
                continue;
            }
            // Decompose complement of `r` into 4 disjoint exterior regions:
            // 1. Left: x <= r.x0
            let left = clip_half_plane(&p, |pt| pt.0 <= r.x0 + INTERSECT_EPS, |a, b| {
                intersect_x(a, b, r.x0)
            });
            if left.len() >= 3 {
                next.push(left);
            }
            // 2. Right: x >= r.x1
            let right = clip_half_plane(&p, |pt| pt.0 >= r.x1 - INTERSECT_EPS, |a, b| {
                intersect_x(a, b, r.x1)
            });
            if right.len() >= 3 {
                next.push(right);
            }
            // Middle vertical band: r.x0 <= x <= r.x1
            let mid_x = clip_half_plane(&p, |pt| pt.0 >= r.x0 - INTERSECT_EPS, |a, b| {
                intersect_x(a, b, r.x0)
            });
            let mid_x = clip_half_plane(&mid_x, |pt| pt.0 <= r.x1 + INTERSECT_EPS, |a, b| {
                intersect_x(a, b, r.x1)
            });
            if mid_x.len() >= 3 {
                // 3. Bottom: y <= r.y0
                let bot = clip_half_plane(&mid_x, |pt| pt.1 <= r.y0 + INTERSECT_EPS, |a, b| {
                    intersect_y(a, b, r.y0)
                });
                if bot.len() >= 3 {
                    next.push(bot);
                }
                // 4. Top: y >= r.y1
                let top = clip_half_plane(&mid_x, |pt| pt.1 >= r.y1 - INTERSECT_EPS, |a, b| {
                    intersect_y(a, b, r.y1)
                });
                if top.len() >= 3 {
                    next.push(top);
                }
            }
        }
        polys = next;
        // Safety cap against pathological fragmentation on hostile inputs.
        if polys.len() > 2048 {
            polys.truncate(2048);
            break;
        }
    }
    polys
}

fn polygon_bbox(pts: &[(f64, f64)]) -> Option<RectF64> {
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if x0.is_finite() {
        Some(RectF64 { x0, y0, x1, y1 })
    } else {
        None
    }
}

fn clip_half_plane(
    poly: &[(f64, f64)],
    inside: impl Fn((f64, f64)) -> bool,
    intersect: impl Fn((f64, f64), (f64, f64)) -> (f64, f64),
) -> Vec<(f64, f64)> {
    if poly.is_empty() {
        return Vec::new();
    }
    // limit-ok: bounded by polygon vertex list already in memory
    let mut out = Vec::with_capacity(poly.len() + 2);
    let mut s = *poly.last().unwrap();
    let mut s_in = inside(s);
    for &e in poly {
        let e_in = inside(e);
        if e_in {
            if !s_in {
                out.push(intersect(s, e));
            }
            out.push(e);
        } else if s_in {
            out.push(intersect(s, e));
        }
        s = e;
        s_in = e_in;
    }
    out
}

fn intersect_x(a: (f64, f64), b: (f64, f64), x: f64) -> (f64, f64) {
    let dx = b.0 - a.0;
    if dx.abs() < 1e-12 {
        (x, a.1)
    } else {
        let t = ((x - a.0) / dx).clamp(0.0, 1.0);
        (x, a.1 + (b.1 - a.1) * t)
    }
}

fn intersect_y(a: (f64, f64), b: (f64, f64), y: f64) -> (f64, f64) {
    let dy = b.1 - a.1;
    if dy.abs() < 1e-12 {
        (a.0, y)
    } else {
        let t = ((y - a.1) / dy).clamp(0.0, 1.0);
        (a.0 + (b.0 - a.0) * t, y)
    }
}
