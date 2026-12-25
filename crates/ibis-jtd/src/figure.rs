// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Ichitaro `Figure` + `FigureData/{main_data,layout_data <n>}/{FDMIndex,FDMVector}` vector figure decoder
//! (K0290 Round 30C-1/30C-2: `0x0160` line, `0x0460` ellipse with left-margin arc clip, `0x0660` polyline/polygon,
//! `0x0960` cubic Bezier, `0x0a60` filled wrapper, `0x0b60` group).

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use ibis_doc_model::drawing::{Color, Fill, Geometry, Stroke};
use ibis_doc_model::model::{AutoShape, FloatingAnchor, Shape, ShapeId, ShapeKind};
use ibis_doc_model::shape_geometry::{FormulaGeometry, GeometryDef, GeometryPath, PathFill, PathOp};
use ibis_doc_model::{EmuRect, Rgb};

use crate::frame::FigureFrame;

/// 1/40 mm in EMU (`914_400 / 1_016 = 900`, exact): native coordinate and stroke unit of `FDMVector`.
const QUARTER_TENTH_MM_EMU: i64 = 900;
/// 1/100 mm in EMU (`914_400 / 2_540 = 360`, exact): native position unit of `Frame`.
const HUNDREDTH_MM_EMU: i64 = 360;
/// 1/600 inch in EMU (`914_400 / 600 = 1_524`, exact): hairline width when `w_raw == 0`.
const HAIRLINE_EMU: i64 = 914_400 / 600;

/// Explicit safety limits against malformed or adversarial files (`K0290-fdm-vector-basic.md` R4).
const MAX_FIGURE_STREAM: usize = 32 * 1024 * 1024;
const MAX_FIGURE_ENTRIES: usize = 4_096;
const MAX_FDM_SLOTS: usize = 4_096;
const MAX_FDM_ENTRIES: usize = 16_384;
const MAX_POLYGON_POINTS: usize = 4_096;
const MAX_GROUP_CHILDREN: usize = 4_096;
const MAX_GROUP_DEPTH: usize = 8;
const MAX_SHAPES_PER_FRAME: usize = 4_096;
const MAX_LAYOUT_BANKS: usize = 256;
/// Bytes of records read for one frame, a record counted again at each depth it is read at. The length of a record is a `u16` and its children lie side by side in it, so
/// the records at one depth of a real figure are never more than `u16::MAX` bytes together; only children that name the same place many times get past this, and those
/// multiply at every depth without a shape coming out for `MAX_SHAPES_PER_FRAME` to count.
const MAX_RECORD_BYTES_PER_FRAME: usize = (MAX_GROUP_DEPTH + 1) * u16::MAX as usize;

const TAG_FIGURE_LINK: u16 = 0x0601;
const TAG_LINE: u16 = 0x0160;
const TAG_ELLIPSE: u16 = 0x0460;
const TAG_POLYGON: u16 = 0x0660;
const TAG_BEZIER: u16 = 0x0960;
const TAG_FILLED: u16 = 0x0a60;
const TAG_GROUP: u16 = 0x0b60;
const POLY_FLAG_CLOSED: u16 = 0x0004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FigureLink {
    bank: u16,
    slot: u16,
    item: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FdmBbox {
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FdmEntry {
    vec_offset: usize,
    bbox: FdmBbox,
}

#[derive(Debug, Default)]
struct FdmIndex {
    slots: Vec<Vec<FdmEntry>>,
}

/// One decoded vector primitive ready to be attached to a paragraph as a floating `model::Shape`.
#[derive(Debug, Clone)]
pub(crate) struct VectorShape {
    pub offset_x: i64,
    pub offset_y: i64,
    pub width: i64,
    pub height: i64,
    pub flip_h: bool,
    pub flip_v: bool,
    pub paper: bool,
    pub kind: ShapeKind,
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn bei32(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Decode `Figure` stream TLV links (`tag == 0x0601`, `len == 12`) corresponding 1:1 to `KIND_FIGURE` frames.
fn parse_figure_links(data: &[u8]) -> Vec<FigureLink> {
    let mut out = Vec::new();
    if data.len() < 8 {
        return out;
    }
    let mut at = 8usize;
    while at.saturating_add(4) <= data.len() && out.len() < MAX_FIGURE_ENTRIES {
        let Some(tag) = be16(data, at) else { break };
        let Some(len) = be16(data, at + 2).map(usize::from) else { break };
        let body_start = at + 4;
        let Some(body_end) = body_start.checked_add(len).filter(|&e| e <= data.len()) else { break };
        if tag == TAG_FIGURE_LINK && len == 12 {
            if let (Some(slot_id), Some(item)) = (be32(data, body_start + 4), be16(data, body_start + 8)) {
                out.push(FigureLink {
                    bank: (slot_id >> 16) as u16,
                    slot: (slot_id & 0xffff) as u16,
                    item,
                });
            }
        }
        at = body_end;
    }
    out
}

/// Decode `FDMIndex` stream (`0x030b`, `0x0001`, `n_slots`, `0x0000`, slot table, 22-byte entries).
fn parse_fdm_index(data: &[u8]) -> Option<FdmIndex> {
    if data.len() < 8 || be16(data, 0)? != 0x030b || be16(data, 2)? != 0x0001 {
        return None;
    }
    let n_slots = usize::from(be16(data, 4)?);
    if n_slots > MAX_FDM_SLOTS {
        return None;
    }
    let entry_start = 8usize.checked_add(n_slots.checked_mul(6)?)?;
    if entry_start > data.len() {
        return None;
    }
    let mut slots = Vec::with_capacity(n_slots);
    let mut cursor = 0usize;
    for s in 0..n_slots {
        let base_off = be32(data, 8 + s * 6)? as usize;
        let count = usize::from(be16(data, 8 + s * 6 + 4)?);
        let next_cursor = cursor.checked_add(count)?;
        if next_cursor > MAX_FDM_ENTRIES {
            return None;
        }
        let mut entries = Vec::with_capacity(count);
        for k in 0..count {
            let e_at = entry_start.checked_add((cursor + k).checked_mul(22)?)?;
            if e_at.checked_add(22)? > data.len() {
                return None;
            }
            let rel_off = be32(data, e_at)? as usize;
            let vec_offset = base_off.checked_add(rel_off)?;
            let bbox = FdmBbox {
                xmin: bei32(data, e_at + 6)?,
                xmax: bei32(data, e_at + 10)?,
                ymin: bei32(data, e_at + 14)?,
                ymax: bei32(data, e_at + 18)?,
            };
            entries.push(FdmEntry { vec_offset, bbox });
        }
        cursor = next_cursor;
        slots.push(entries);
    }
    Some(FdmIndex { slots })
}

/// Decode a big-endian Windows `COLORREF` (`0x00_BB_GG_RR`) into an opaque `Color`.
pub(crate) fn decode_colorref(color_raw: u32) -> Color {
    Color::opaque(Rgb::from_rgb(
        (color_raw & 0xff) as u8,
        ((color_raw >> 8) & 0xff) as u8,
        ((color_raw >> 16) & 0xff) as u8,
    ))
}

/// Decode common 10-byte style header `[6..16]`: stroke width (`1/40 mm`, 0 -> hairline) and COLORREF (`0x00_BB_GG_RR`).
fn parse_stroke(rec: &[u8]) -> Option<Stroke> {
    let w_raw = be16(rec, 8)?;
    let color_raw = be32(rec, 10)?;
    let width = if w_raw > 0 {
        i64::from(w_raw) * QUARTER_TENTH_MM_EMU
    } else {
        HAIRLINE_EMU
    };
    Some(Stroke::solid(decode_colorref(color_raw), width))
}

/// Decode `FigureData/layout_info` (`[count: u32 BE, box_ids: u32 BE * count]`).
fn parse_layout_info(data: &[u8]) -> Vec<u32> {
    let Some(count) = be32(data, 0).map(|n| n as usize) else { return Vec::new() };
    if count > MAX_LAYOUT_BANKS {
        return Vec::new();
    }
    let Some(need) = count.checked_mul(4).and_then(|n| n.checked_add(4)) else { return Vec::new() };
    if need > data.len() {
        return Vec::new();
    }
    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let Some(id) = be32(data, 4 + i * 4) else { break };
        ids.push(id);
    }
    ids
}

/// Clip a paragraph-anchored unfilled `0x0460` ellipse extending into the left margin (`offset_x < 0`)
/// at the left margin boundary `x = 0` (`K0290-fdm-vector-bezier-fill-clip.md` R4, copies `k01`/`k02`).
/// Returns `None` when the ellipse lies entirely left of the margin (`offset_x + w <= 0`).
fn clipped_right_ellipse_arc(
    offset_x: i64,
    offset_y: i64,
    w: i64,
    h: i64,
    stroke: Stroke,
    paper: bool,
) -> Option<VectorShape> {
    if offset_x + w <= 0 || w <= 0 || h <= 0 {
        return None;
    }
    let rx = (w as f64) * 0.5;
    let ry = (h as f64) * 0.5;
    let cx = (offset_x as f64) + rx;
    let cy = (offset_y as f64) + ry;
    let cos_cut = (-cx / rx).clamp(-1.0, 1.0);
    let theta_cut = cos_cut.acos();
    if !(theta_cut > 1e-6) {
        return None;
    }
    let x_min = 0i64;
    let x_max = offset_x + w;
    let (y_min, y_max) = if theta_cut >= FRAC_PI_2 {
        (offset_y, offset_y + h)
    } else {
        let dy = ry * theta_cut.sin();
        ((cy - dy).floor() as i64, (cy + dy).ceil() as i64)
    };
    let arc_w = (x_max - x_min).max(1);
    let arc_h = (y_max - y_min).max(1);

    let n_segs = ((2.0 * theta_cut) / FRAC_PI_2).ceil().clamp(1.0, 4.0) as usize;
    let d_theta = (2.0 * theta_cut) / (n_segs as f64);
    // Exact cubic Bezier approximation factor for a circular/elliptical arc of sweep `d_theta`.
    let alpha = (4.0 / 3.0) * (d_theta * 0.25).tan();

    let pt_x = |x: f64| ((x - x_min as f64).round() as i64).clamp(0, arc_w).to_string();
    let pt_y = |y: f64| ((y - y_min as f64).round() as i64).clamp(0, arc_h).to_string();
    let eval = |t: f64| (cx + rx * t.cos(), cy + ry * t.sin());

    // limit-ok: n_segs is clamped to 1..=4 (at most 5 PathOp entries for a <= 2*pi arc split at <= pi/2).
    let mut ops = Vec::with_capacity(1 + n_segs);
    let t_start = -theta_cut;
    let (_, sy) = eval(t_start);
    ops.push(PathOp::MoveTo("0".to_string(), pt_y(sy)));
    for s in 0..n_segs {
        let t0 = t_start + d_theta * (s as f64);
        let t1 = if s + 1 == n_segs { theta_cut } else { t_start + d_theta * ((s + 1) as f64) };
        let (x0, y0) = eval(t0);
        let (x1, y1) = eval(t1);
        let c1x = x0 - alpha * rx * t0.sin();
        let c1y = y0 + alpha * ry * t0.cos();
        let c2x = x1 + alpha * rx * t1.sin();
        let c2y = y1 - alpha * ry * t1.cos();
        let end_x = if s + 1 == n_segs { "0".to_string() } else { pt_x(x1) };
        ops.push(PathOp::CubicTo([
            pt_x(c1x),
            pt_y(c1y),
            pt_x(c2x),
            pt_y(c2y),
            end_x,
            pt_y(y1),
        ]));
    }
    let path = GeometryPath {
        width: arc_w,
        height: arc_h,
        fill: PathFill::None,
        stroke: true,
        ops,
    };
    let geom = Geometry::Formula(FormulaGeometry {
        preset: None,
        adjust: Vec::new(),
        def: Arc::new(GeometryDef {
            paths: vec![path],
            ..GeometryDef::default()
        }),
    });
    Some(VectorShape {
        offset_x: x_min,
        offset_y: y_min,
        width: arc_w,
        height: arc_h,
        flip_h: false,
        flip_v: false,
        paper,
        kind: ShapeKind::Auto(AutoShape::new(geom, Fill::None, Some(stroke))),
    })
}

/// The shapes of a frame's record and of the records in it, at most `MAX_RECORD_BYTES_PER_FRAME` of them read.
fn decode_record(
    rec: &[u8],
    frame_x_emu: i64,
    frame_y_emu: i64,
    paper: bool,
    bbox: FdmBbox,
    fill_override: Option<Fill>,
    depth: usize,
    out: &mut Vec<VectorShape>,
) {
    let mut bytes_left = MAX_RECORD_BYTES_PER_FRAME;
    decode_record_within(rec, frame_x_emu, frame_y_emu, paper, bbox, fill_override, depth, &mut bytes_left, out);
}

/// `decode_record` of one record; `bytes_left` is what the frame may still read, 0 once a record did not fit in it (nothing more is read then).
fn decode_record_within(
    rec: &[u8],
    frame_x_emu: i64,
    frame_y_emu: i64,
    paper: bool,
    bbox: FdmBbox,
    fill_override: Option<Fill>,
    depth: usize,
    bytes_left: &mut usize,
    out: &mut Vec<VectorShape>,
) {
    if depth > MAX_GROUP_DEPTH || out.len() >= MAX_SHAPES_PER_FRAME {
        return;
    }
    let Some(left) = bytes_left.checked_sub(rec.len()) else {
        *bytes_left = 0;
        return;
    };
    *bytes_left = left;
    if rec.len() < 16 {
        return;
    }
    let Some(tag) = be16(rec, 2) else { return };
    match tag {
        TAG_LINE => {
            if rec.len() < 32 {
                return;
            }
            let Some(stroke) = parse_stroke(rec) else { return };
            let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                (bei32(rec, 16), bei32(rec, 20), bei32(rec, 24), bei32(rec, 28))
            else {
                return;
            };
            let min_x = x1.min(x2);
            let max_x = x1.max(x2);
            let min_y = y1.min(y2);
            let max_y = y1.max(y2);
            let w = (i64::from(max_x) - i64::from(min_x)) * QUARTER_TENTH_MM_EMU;
            let h = (i64::from(max_y) - i64::from(min_y)) * QUARTER_TENTH_MM_EMU;
            if w == 0 && h == 0 {
                return;
            }
            let rel_x = (i64::from(min_x) - i64::from(bbox.xmin)) * QUARTER_TENTH_MM_EMU;
            let rel_y = (i64::from(min_y) - i64::from(bbox.ymin)) * QUARTER_TENTH_MM_EMU;
            out.push(VectorShape {
                offset_x: frame_x_emu + rel_x,
                offset_y: frame_y_emu + rel_y,
                width: w,
                height: h,
                flip_h: x1 > x2,
                flip_v: y1 > y2,
                paper,
                kind: ShapeKind::Line(stroke),
            });
        }
        TAG_ELLIPSE => {
            if rec.len() < 34 {
                return;
            }
            let Some(stroke) = parse_stroke(rec) else { return };
            let (Some(cx), Some(cy), Some(rx), Some(ry)) =
                (bei32(rec, 16), bei32(rec, 20), be16(rec, 24), be16(rec, 26))
            else {
                return;
            };
            if rx == 0 || ry == 0 {
                return;
            }
            let rx_i = i64::from(rx);
            let ry_i = i64::from(ry);
            let rel_x = (i64::from(cx) - rx_i - i64::from(bbox.xmin)) * QUARTER_TENTH_MM_EMU;
            let rel_y = (i64::from(cy) - ry_i - i64::from(bbox.ymin)) * QUARTER_TENTH_MM_EMU;
            let offset_x = frame_x_emu + rel_x;
            let offset_y = frame_y_emu + rel_y;
            let w = rx_i * 2 * QUARTER_TENTH_MM_EMU;
            let h = ry_i * 2 * QUARTER_TENTH_MM_EMU;
            let fill = fill_override.unwrap_or(Fill::None);
            if !paper && offset_x < 0 && matches!(fill, Fill::None) {
                if let Some(arc) = clipped_right_ellipse_arc(offset_x, offset_y, w, h, stroke, paper) {
                    out.push(arc);
                }
                return;
            }
            out.push(VectorShape {
                offset_x,
                offset_y,
                width: w,
                height: h,
                flip_h: false,
                flip_v: false,
                paper,
                kind: ShapeKind::Auto(AutoShape::new(Geometry::Ellipse, fill, Some(stroke))),
            });
        }
        TAG_POLYGON => {
            if rec.len() < 18 {
                return;
            }
            let Some(flags) = be16(rec, 6) else { return };
            let Some(stroke) = parse_stroke(rec) else { return };
            let Some(n_pts) = be16(rec, 16).map(usize::from) else { return };
            if n_pts < 2 || n_pts > MAX_POLYGON_POINTS {
                return;
            }
            let Some(need) = n_pts.checked_mul(8).and_then(|n| n.checked_add(18)) else { return };
            if need > rec.len() {
                return;
            }
            let mut pts = Vec::with_capacity(n_pts);
            let (mut vx_min, mut vx_max) = (i32::MAX, i32::MIN);
            let (mut vy_min, mut vy_max) = (i32::MAX, i32::MIN);
            for i in 0..n_pts {
                let (Some(px), Some(py)) = (bei32(rec, 18 + i * 8), bei32(rec, 22 + i * 8)) else { return };
                vx_min = vx_min.min(px);
                vx_max = vx_max.max(px);
                vy_min = vy_min.min(py);
                vy_max = vy_max.max(py);
                pts.push((px, py));
            }
            let w = (i64::from(vx_max) - i64::from(vx_min)) * QUARTER_TENTH_MM_EMU;
            let h = (i64::from(vy_max) - i64::from(vy_min)) * QUARTER_TENTH_MM_EMU;
            if w == 0 && h == 0 {
                return;
            }
            let rel_x = (i64::from(vx_min) - i64::from(bbox.xmin)) * QUARTER_TENTH_MM_EMU;
            let rel_y = (i64::from(vy_min) - i64::from(bbox.ymin)) * QUARTER_TENTH_MM_EMU;
            let closed = flags & POLY_FLAG_CLOSED != 0;
            let fill = fill_override.unwrap_or(Fill::None);
            // For a 2-point open unfilled polyline, emit a native Line so 1D horizontal/vertical segments render cleanly.
            if !closed && pts.len() == 2 && matches!(fill, Fill::None) {
                let ((x1, y1), (x2, y2)) = (pts[0], pts[1]);
                out.push(VectorShape {
                    offset_x: frame_x_emu + rel_x,
                    offset_y: frame_y_emu + rel_y,
                    width: w,
                    height: h,
                    flip_h: x1 > x2,
                    flip_v: y1 > y2,
                    paper,
                    kind: ShapeKind::Line(stroke),
                });
                return;
            }
            let mut ops = Vec::with_capacity(pts.len() + usize::from(closed));
            let coord = |v: i32, origin: i32| ((i64::from(v) - i64::from(origin)) * QUARTER_TENTH_MM_EMU).to_string();
            ops.push(PathOp::MoveTo(coord(pts[0].0, vx_min), coord(pts[0].1, vy_min)));
            let last_idx = if closed && pts.len() > 2 && pts.last() == pts.first() {
                pts.len() - 1
            } else {
                pts.len()
            };
            for &(px, py) in &pts[1..last_idx] {
                ops.push(PathOp::LineTo(coord(px, vx_min), coord(py, vy_min)));
            }
            if closed {
                ops.push(PathOp::Close);
            }
            let path_fill = if matches!(fill, Fill::None) { PathFill::None } else { PathFill::Normal };
            let path = GeometryPath {
                width: w,
                height: h,
                fill: path_fill,
                stroke: true,
                ops,
            };
            let geom = Geometry::Formula(FormulaGeometry {
                preset: None,
                adjust: Vec::new(),
                def: Arc::new(GeometryDef {
                    paths: vec![path],
                    ..GeometryDef::default()
                }),
            });
            out.push(VectorShape {
                offset_x: frame_x_emu + rel_x,
                offset_y: frame_y_emu + rel_y,
                width: w,
                height: h,
                flip_h: false,
                flip_v: false,
                paper,
                kind: ShapeKind::Auto(AutoShape::new(geom, fill, Some(stroke))),
            });
        }
        TAG_BEZIER => {
            if rec.len() < 18 {
                return;
            }
            let Some(flags) = be16(rec, 6) else { return };
            let Some(stroke) = parse_stroke(rec) else { return };
            let Some(n_pts) = be16(rec, 16).map(usize::from) else { return };
            if n_pts < 2 || n_pts > MAX_POLYGON_POINTS {
                return;
            }
            let Some(anchors_bytes) = n_pts.checked_mul(8) else { return };
            let Some(handles_bytes) = (n_pts - 1).checked_mul(16) else { return };
            let Some(handles_start) = 18usize.checked_add(anchors_bytes) else { return };
            let Some(need) = handles_start.checked_add(handles_bytes) else { return };
            if need > rec.len() {
                return;
            }
            let mut anchors = Vec::with_capacity(n_pts);
            let (mut vx_min, mut vx_max) = (i64::MAX, i64::MIN);
            let (mut vy_min, mut vy_max) = (i64::MAX, i64::MIN);
            for i in 0..n_pts {
                let (Some(px), Some(py)) = (bei32(rec, 18 + i * 8), bei32(rec, 22 + i * 8)) else { return };
                let (px, py) = (i64::from(px), i64::from(py));
                vx_min = vx_min.min(px);
                vx_max = vx_max.max(px);
                vy_min = vy_min.min(py);
                vy_max = vy_max.max(py);
                anchors.push((px, py));
            }
            let mut segs = Vec::with_capacity(n_pts - 1);
            for i in 0..n_pts - 1 {
                let h_at = handles_start + i * 16;
                let (Some(ox), Some(oy), Some(ix), Some(iy)) = (
                    bei32(rec, h_at),
                    bei32(rec, h_at + 4),
                    bei32(rec, h_at + 8),
                    bei32(rec, h_at + 12),
                ) else {
                    return;
                };
                let (ox, oy, ix, iy) = (i64::from(ox), i64::from(oy), i64::from(ix), i64::from(iy));
                let is_line = ox == 0 && oy == 0 && ix == 0 && iy == 0;
                let (Some(c1x), Some(c1y), Some(c2x), Some(c2y)) = (
                    anchors[i].0.checked_add(ox),
                    anchors[i].1.checked_add(oy),
                    anchors[i + 1].0.checked_add(ix),
                    anchors[i + 1].1.checked_add(iy),
                ) else {
                    return;
                };
                if !is_line {
                    vx_min = vx_min.min(c1x).min(c2x);
                    vx_max = vx_max.max(c1x).max(c2x);
                    vy_min = vy_min.min(c1y).min(c2y);
                    vy_max = vy_max.max(c1y).max(c2y);
                }
                segs.push((is_line, (c1x, c1y), (c2x, c2y), anchors[i + 1]));
            }
            let Some(w) = vx_max.checked_sub(vx_min).and_then(|d| d.checked_mul(QUARTER_TENTH_MM_EMU)) else { return };
            let Some(h) = vy_max.checked_sub(vy_min).and_then(|d| d.checked_mul(QUARTER_TENTH_MM_EMU)) else { return };
            if w == 0 && h == 0 {
                return;
            }
            let Some(rel_x) = vx_min.checked_sub(i64::from(bbox.xmin)).and_then(|d| d.checked_mul(QUARTER_TENTH_MM_EMU)) else { return };
            let Some(rel_y) = vy_min.checked_sub(i64::from(bbox.ymin)).and_then(|d| d.checked_mul(QUARTER_TENTH_MM_EMU)) else { return };
            let coord = |v: i64, origin: i64| ((v - origin) * QUARTER_TENTH_MM_EMU).to_string();
            let closed = flags & POLY_FLAG_CLOSED != 0;
            let mut ops = Vec::with_capacity(1 + segs.len() + usize::from(closed));
            ops.push(PathOp::MoveTo(coord(anchors[0].0, vx_min), coord(anchors[0].1, vy_min)));
            for &(is_line, c1, c2, end) in &segs {
                if is_line {
                    ops.push(PathOp::LineTo(coord(end.0, vx_min), coord(end.1, vy_min)));
                } else {
                    ops.push(PathOp::CubicTo([
                        coord(c1.0, vx_min),
                        coord(c1.1, vy_min),
                        coord(c2.0, vx_min),
                        coord(c2.1, vy_min),
                        coord(end.0, vx_min),
                        coord(end.1, vy_min),
                    ]));
                }
            }
            if closed {
                ops.push(PathOp::Close);
            }
            let fill = fill_override.unwrap_or(Fill::None);
            let path_fill = if matches!(fill, Fill::None) { PathFill::None } else { PathFill::Normal };
            let path = GeometryPath {
                width: w,
                height: h,
                fill: path_fill,
                stroke: true,
                ops,
            };
            let geom = Geometry::Formula(FormulaGeometry {
                preset: None,
                adjust: Vec::new(),
                def: Arc::new(GeometryDef {
                    paths: vec![path],
                    ..GeometryDef::default()
                }),
            });
            out.push(VectorShape {
                offset_x: frame_x_emu + rel_x,
                offset_y: frame_y_emu + rel_y,
                width: w,
                height: h,
                flip_h: false,
                flip_v: false,
                paper,
                kind: ShapeKind::Auto(AutoShape::new(geom, fill, Some(stroke))),
            });
        }
        TAG_FILLED => {
            if rec.len() < 46 {
                return;
            }
            let Some(count) = be16(rec, 6).map(usize::from) else { return };
            if count == 0 || count > MAX_GROUP_CHILDREN {
                return;
            }
            let Some(table_end) = count.checked_mul(2).and_then(|n| n.checked_add(44)) else { return };
            if table_end > rec.len() {
                return;
            }
            let Some(fill_kind) = be32(rec, 12) else { return };
            let Some(fill_color) = be32(rec, 36) else { return };
            // `fill_kind == 0`: solid fill using COLORREF at [36..40] (`509549` white arrow);
            // `fill_kind != 0` (e.g. `0x01000000` in `noin2-2` circles): transparent (`Fill::None`).
            let child_fill = if fill_kind == 0 {
                Some(Fill::Solid(decode_colorref(fill_color)))
            } else {
                Some(Fill::None)
            };
            for i in 0..count {
                if out.len() >= MAX_SHAPES_PER_FRAME || *bytes_left == 0 {
                    break;
                }
                let Some(off) = be16(rec, 44 + i * 2).map(usize::from) else { break };
                if off < table_end || off.saturating_add(6) > rec.len() {
                    continue;
                }
                let Some(clen) = be16(rec, off + 4).map(usize::from) else { continue };
                if clen < 6 || off.checked_add(clen).is_none_or(|e| e > rec.len()) {
                    continue;
                }
                decode_record_within(
                    &rec[off..off + clen],
                    frame_x_emu,
                    frame_y_emu,
                    paper,
                    bbox,
                    child_fill.clone(),
                    depth + 1,
                    bytes_left,
                    out,
                );
            }
        }
        TAG_GROUP => {
            if rec.len() < 52 {
                return;
            }
            let Some(count) = be16(rec, 6).map(usize::from) else { return };
            if count > MAX_GROUP_CHILDREN {
                return;
            }
            let Some(table_end) = count.checked_mul(2).and_then(|n| n.checked_add(52)) else { return };
            if table_end > rec.len() {
                return;
            }
            for i in 0..count {
                if out.len() >= MAX_SHAPES_PER_FRAME || *bytes_left == 0 {
                    break;
                }
                let Some(off) = be16(rec, 52 + i * 2).map(usize::from) else { break };
                // Guard against cyclic or backward offsets pointing into the group header.
                if off < table_end || off.saturating_add(6) > rec.len() {
                    continue;
                }
                let Some(clen) = be16(rec, off + 4).map(usize::from) else { continue };
                if clen < 6 || off.checked_add(clen).is_none_or(|e| e > rec.len()) {
                    continue;
                }
                decode_record_within(
                    &rec[off..off + clen],
                    frame_x_emu,
                    frame_y_emu,
                    paper,
                    bbox,
                    fill_override.clone(),
                    depth + 1,
                    bytes_left,
                    out,
                );
            }
        }
        // Unsupported tags (e.g. 0x1460 empty text slot): skip safely without panicking.
        _ => {}
    }
}

/// Decoded vector figures for a document: body figures (`FigureData/main_data`) and
/// per-layout-box figures (`FigureData/layout_data <box_id>`), each keyed by `Frame::number`.
#[derive(Debug, Default)]
pub(crate) struct DocumentFigures {
    pub main: BTreeMap<u32, Vec<VectorShape>>,
    pub layout_boxes: BTreeMap<u32, BTreeMap<u32, Vec<VectorShape>>>,
}

fn load_bank(data: &[u8], dir: &str) -> Option<(FdmIndex, Vec<u8>)> {
    let idx_path = format!("FigureData/{dir}/FDMIndex");
    let vec_path = format!("FigureData/{dir}/FDMVector");
    let idx_stream = ibis_ooxml::cfb::stream_path(data, &idx_path).ok()?;
    let vec_stream = ibis_ooxml::cfb::stream_path(data, &vec_path).ok()?;
    if idx_stream.len() > MAX_FIGURE_STREAM || vec_stream.len() > MAX_FIGURE_STREAM {
        return None;
    }
    let index = parse_fdm_index(&idx_stream)?;
    Some((index, vec_stream))
}

fn decode_frame_entry(
    index: &FdmIndex,
    vec_stream: &[u8],
    link: FigureLink,
    frame: &FigureFrame,
) -> Vec<VectorShape> {
    let Some(entry) = index
        .slots
        .get(usize::from(link.slot))
        .and_then(|s| s.get(usize::from(link.item)))
        .copied()
    else {
        return Vec::new();
    };
    if entry.vec_offset.saturating_add(6) > vec_stream.len() {
        return Vec::new();
    }
    let Some(rec_len) = be16(vec_stream, entry.vec_offset + 4).map(usize::from) else { return Vec::new() };
    let Some(rec_end) = entry.vec_offset.checked_add(rec_len).filter(|&e| e <= vec_stream.len()) else {
        return Vec::new();
    };
    if rec_len < 6 {
        return Vec::new();
    }
    // Negative `Frame.x` is preserved without clamping to 0 (`K0290-fdm-vector-basic.md` R3);
    // paragraph-anchored `0x0460` ellipses handle left-margin clipping inside `decode_record` (R4).
    let frame_x_emu = i64::from(frame.x) * HUNDREDTH_MM_EMU;
    let frame_y_emu = i64::from(frame.y) * HUNDREDTH_MM_EMU;
    let mut shapes = Vec::new();
    decode_record(
        &vec_stream[entry.vec_offset..rec_end],
        frame_x_emu,
        frame_y_emu,
        frame.paper,
        entry.bbox,
        None,
        0,
        &mut shapes,
    );
    shapes
}

/// Read all `FigureData/main_data` and `FigureData/layout_data <n>` vector figures keyed by `Frame::number`.
/// Returns empty maps cleanly when streams are absent, truncated, oversized, or damaged.
pub(crate) fn read_figures(
    data: &[u8],
    frames: &[FigureFrame],
) -> DocumentFigures {
    let mut out = DocumentFigures::default();
    if frames.is_empty() {
        return out;
    }
    let Ok(fig_stream) = ibis_ooxml::cfb::stream_path(data, "Figure") else { return out };
    if fig_stream.len() > MAX_FIGURE_STREAM {
        return out;
    }
    let links = parse_figure_links(&fig_stream);
    let main_bank = load_bank(data, "main_data");
    let layout_ids = ibis_ooxml::cfb::stream_path(data, "FigureData/layout_info")
        .ok()
        .filter(|b| b.len() <= MAX_FIGURE_STREAM)
        .map(|b| parse_layout_info(&b))
        .unwrap_or_default();
    let mut layout_banks: BTreeMap<u32, Option<(FdmIndex, Vec<u8>)>> = BTreeMap::new();

    for frame in frames {
        if !frame.paragraph && !frame.paper {
            continue;
        }
        let Some(&link) = links.get(frame.figure_index) else { continue };
        if link.bank == 0 {
            let Some((index, vec_stream)) = main_bank.as_ref() else { continue };
            let shapes = decode_frame_entry(index, vec_stream, link, frame);
            if !shapes.is_empty() {
                out.main.insert(frame.number, shapes);
            }
        } else {
            let Some(&box_id) = layout_ids.get(usize::from(link.bank - 1)) else { continue };
            let bank = layout_banks
                .entry(box_id)
                .or_insert_with(|| load_bank(data, &format!("layout_data {box_id}")));
            let Some((index, vec_stream)) = bank.as_ref() else { continue };
            let shapes = decode_frame_entry(index, vec_stream, link, frame);
            if !shapes.is_empty() {
                out.layout_boxes.entry(box_id).or_default().insert(frame.number, shapes);
            }
        }
    }
    out
}

/// Convert decoded `VectorShape` primitives into floating `ibis_doc_model::model::Shape` items.
pub(crate) fn into_model_shapes(
    shapes: Vec<VectorShape>,
    next_shape: &mut u64,
    order_base: u32,
) -> Vec<Shape> {
    shapes
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let id = *next_shape;
            *next_shape += 1;
            let (rel_h, rel_v) = if s.paper { ("page", "page") } else { ("margin", "paragraph") };
            Shape {
                id: ShapeId(id),
                frame: EmuRect::new(0, 0, s.width, s.height),
                rotation: 0,
                flip_h: s.flip_h,
                flip_v: s.flip_v,
                kind: s.kind,
                floating: Some(FloatingAnchor {
                    offset_x: s.offset_x,
                    offset_y: s.offset_y,
                    relative_h: rel_h.to_string(),
                    relative_v: rel_v.to_string(),
                    wrap: "none".to_string(),
                    behind_doc: true,
                    allow_overlap: true,
                    layout_in_cell: false,
                    relative_height: FloatingAnchor::DEFAULT_RELATIVE_HEIGHT + order_base + i as u32,
                    ..FloatingAnchor::default()
                }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_line_rec(w_raw: u16, colorref: u32, x1: i32, y1: i32, x2: i32, y2: i32) -> Vec<u8> {
        let mut b = Vec::with_capacity(32);
        b.extend_from_slice(&0x0100u16.to_be_bytes());
        b.extend_from_slice(&TAG_LINE.to_be_bytes());
        b.extend_from_slice(&32u16.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&w_raw.to_be_bytes());
        b.extend_from_slice(&colorref.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&x1.to_be_bytes());
        b.extend_from_slice(&y1.to_be_bytes());
        b.extend_from_slice(&x2.to_be_bytes());
        b.extend_from_slice(&y2.to_be_bytes());
        b
    }

    fn make_ellipse_rec(w_raw: u16, colorref: u32, cx: i32, cy: i32, rx: u16, ry: u16) -> Vec<u8> {
        let mut b = Vec::with_capacity(34);
        b.extend_from_slice(&0x0100u16.to_be_bytes());
        b.extend_from_slice(&TAG_ELLIPSE.to_be_bytes());
        b.extend_from_slice(&34u16.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&w_raw.to_be_bytes());
        b.extend_from_slice(&colorref.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&cx.to_be_bytes());
        b.extend_from_slice(&cy.to_be_bytes());
        b.extend_from_slice(&rx.to_be_bytes());
        b.extend_from_slice(&ry.to_be_bytes());
        b.extend_from_slice(&[0x00, 0x00, 0x5a, 0x00, 0x00, 0x00]);
        b
    }

    fn make_poly_rec(flags: u16, w_raw: u16, colorref: u32, pts: &[(i32, i32)]) -> Vec<u8> {
        let len = (18 + pts.len() * 8) as u16;
        let mut b = Vec::with_capacity(usize::from(len));
        b.extend_from_slice(&0x0100u16.to_be_bytes());
        b.extend_from_slice(&TAG_POLYGON.to_be_bytes());
        b.extend_from_slice(&len.to_be_bytes());
        b.extend_from_slice(&flags.to_be_bytes());
        b.extend_from_slice(&w_raw.to_be_bytes());
        b.extend_from_slice(&colorref.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&(pts.len() as u16).to_be_bytes());
        for &(x, y) in pts {
            b.extend_from_slice(&x.to_be_bytes());
            b.extend_from_slice(&y.to_be_bytes());
        }
        b
    }

    fn make_bezier_rec(
        flags: u16,
        w_raw: u16,
        colorref: u32,
        anchors: &[(i32, i32)],
        handles: &[((i32, i32), (i32, i32))],
    ) -> Vec<u8> {
        assert_eq!(anchors.len(), handles.len() + 1);
        let tail_len = (anchors.len() + 1) & !1;
        let len = (18 + anchors.len() * 8 + handles.len() * 16 + tail_len) as u16;
        let mut b = Vec::with_capacity(usize::from(len));
        b.extend_from_slice(&0xff00u16.to_be_bytes());
        b.extend_from_slice(&TAG_BEZIER.to_be_bytes());
        b.extend_from_slice(&len.to_be_bytes());
        b.extend_from_slice(&flags.to_be_bytes());
        b.extend_from_slice(&w_raw.to_be_bytes());
        b.extend_from_slice(&colorref.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&(anchors.len() as u16).to_be_bytes());
        for &(x, y) in anchors {
            b.extend_from_slice(&x.to_be_bytes());
            b.extend_from_slice(&y.to_be_bytes());
        }
        for &((ox, oy), (ix, iy)) in handles {
            b.extend_from_slice(&ox.to_be_bytes());
            b.extend_from_slice(&oy.to_be_bytes());
            b.extend_from_slice(&ix.to_be_bytes());
            b.extend_from_slice(&iy.to_be_bytes());
        }
        b.resize(usize::from(len), 0);
        b
    }

    fn make_filled_rec(fill_kind: u32, fill_color: u32, child: &[u8]) -> Vec<u8> {
        let len = (46 + child.len()) as u16;
        let mut b = vec![0u8; 46];
        b[0..2].copy_from_slice(&0xff00u16.to_be_bytes());
        b[2..4].copy_from_slice(&TAG_FILLED.to_be_bytes());
        b[4..6].copy_from_slice(&len.to_be_bytes());
        b[6..8].copy_from_slice(&1u16.to_be_bytes());
        b[12..16].copy_from_slice(&fill_kind.to_be_bytes());
        b[36..40].copy_from_slice(&fill_color.to_be_bytes());
        b[44..46].copy_from_slice(&46u16.to_be_bytes());
        b.extend_from_slice(child);
        b
    }

    #[test]
    fn k0290_r30c1_t1_synthetic_primitives_and_groups() {
        let bbox = FdmBbox { xmin: 100, xmax: 500, ymin: 200, ymax: 600 };

        // 1. 0x0160: horizontal hairline (w_raw=0), vertical, down-right, and down-left diagonals + COLORREF RGB.
        let mut out = Vec::new();
        decode_record(&make_line_rec(0, 0x0000_00ff, 100, 200, 300, 200), -360, 720, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].offset_x, out[0].offset_y, out[0].width, out[0].height), (-360, 720, 200 * 900, 0));
        assert!(!out[0].flip_h && !out[0].flip_v);
        match &out[0].kind {
            ShapeKind::Line(s) => {
                assert_eq!(s.width, HAIRLINE_EMU);
                assert_eq!(s.color, Color::opaque(Rgb::from_rgb(255, 0, 0)));
            }
            other => panic!("expected Line, got {other:?}"),
        }

        // Diagonal down-left (x1 > x2, y1 < y2 -> flip_h=true, flip_v=false) + green (0x0000ff00) + width 16.
        out.clear();
        decode_record(&make_line_rec(16, 0x0000_ff00, 300, 200, 100, 400), 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].flip_h && !out[0].flip_v);
        match &out[0].kind {
            ShapeKind::Line(s) => {
                assert_eq!(s.width, 16 * 900);
                assert_eq!(s.color, Color::opaque(Rgb::from_rgb(0, 255, 0)));
            }
            other => panic!("expected Line, got {other:?}"),
        }

        // Diagonal up-left (x1 > x2, y1 > y2 -> flip_h=true, flip_v=true) + blue (0x00ff0000).
        out.clear();
        decode_record(&make_line_rec(32, 0x00ff_0000, 300, 400, 100, 200), 0, 0, false, bbox, None, 0, &mut out);
        assert!(out[0].flip_h && out[0].flip_v);
        match &out[0].kind {
            ShapeKind::Line(s) => {
                assert_eq!(s.width, 32 * 900);
                assert_eq!(s.color, Color::opaque(Rgb::from_rgb(0, 0, 255)));
            }
            other => panic!("expected Line, got {other:?}"),
        }

        // 2. 0x0460: Ellipse bbox and Fill::None.
        out.clear();
        decode_record(&make_ellipse_rec(16, 0x0000_00ff, 250, 350, 100, 80), 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].offset_x, out[0].offset_y, out[0].width, out[0].height), (50 * 900, 70 * 900, 200 * 900, 160 * 900));
        match &out[0].kind {
            ShapeKind::Auto(a) => {
                assert_eq!(a.geometry, Geometry::Ellipse);
                assert_eq!(a.fill, Fill::None);
                assert_eq!(a.stroke.as_ref().map(|s| s.width), Some(16 * 900));
            }
            other => panic!("expected Ellipse AutoShape, got {other:?}"),
        }

        // 3. 0x0660: Open polyline (no Close) vs closed polygon (flags & 4 -> Close, duplicate closing vertex dropped).
        out.clear();
        decode_record(&make_poly_rec(0, 8, 0, &[(100, 200), (200, 200), (200, 300)]), 0, 0, false, bbox, None, 0, &mut out);
        match &out[0].kind {
            ShapeKind::Auto(a) => match &a.geometry {
                Geometry::Formula(f) => {
                    assert_eq!(f.def.paths[0].ops.len(), 3);
                    assert!(!f.def.paths[0].ops.contains(&PathOp::Close));
                }
                other => panic!("expected Formula, got {other:?}"),
            },
            other => panic!("expected Auto, got {other:?}"),
        }
        out.clear();
        decode_record(
            &make_poly_rec(POLY_FLAG_CLOSED, 32, 0, &[(100, 200), (300, 200), (300, 400), (100, 400), (100, 200)]),
            0,
            0,
            false,
            bbox,
            None,
            0,
            &mut out,
        );
        match &out[0].kind {
            ShapeKind::Auto(a) => match &a.geometry {
                Geometry::Formula(f) => {
                    assert_eq!(f.def.paths[0].ops.last(), Some(&PathOp::Close));
                    assert_eq!(f.def.paths[0].ops.len(), 5); // MoveTo + 3 LineTo + Close
                }
                other => panic!("expected Formula, got {other:?}"),
            },
            other => panic!("expected Auto, got {other:?}"),
        }

        // 4. 0x0b60: Group with 1 line + 1 truncated 0x0960 child + 1 0x1460 zero-len slot -> emits 1 line cleanly.
        let child_line = make_line_rec(8, 0, 100, 200, 200, 200);
        let child_bezier: Vec<u8> = [0xff, 0x00, 0x09, 0x60, 0x00, 0x10].into_iter().chain([0u8; 10]).collect();
        let child_slot: Vec<u8> = [0xff, 0x00, 0x14, 0x60, 0x00, 0x00, 0x00, 0x08].to_vec();
        let table_end = 52 + 3 * 2;
        let off0 = table_end as u16;
        let off1 = (table_end + child_line.len()) as u16;
        let off2 = (table_end + child_line.len() + child_bezier.len()) as u16;
        let total_len = (table_end + child_line.len() + child_bezier.len() + child_slot.len()) as u16;
        let mut grp = vec![0u8; 52];
        grp[0..2].copy_from_slice(&0x0100u16.to_be_bytes());
        grp[2..4].copy_from_slice(&TAG_GROUP.to_be_bytes());
        grp[4..6].copy_from_slice(&total_len.to_be_bytes());
        grp[6..8].copy_from_slice(&3u16.to_be_bytes());
        grp.extend_from_slice(&off0.to_be_bytes());
        grp.extend_from_slice(&off1.to_be_bytes());
        grp.extend_from_slice(&off2.to_be_bytes());
        grp.extend_from_slice(&child_line);
        grp.extend_from_slice(&child_bezier);
        grp.extend_from_slice(&child_slot);
        out.clear();
        decode_record(&grp, 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1, "group must expand supported 0x0160 and skip truncated/unsupported children");
    }

    #[test]
    fn k0290_r30c1_t1_malformed_and_cyclic_inputs_do_not_panic() {
        // Truncated FDMIndex / invalid magic / huge slot count.
        assert!(parse_fdm_index(&[]).is_none());
        assert!(parse_fdm_index(&[0x03, 0x0b, 0x00, 0x01, 0xff, 0xff, 0x00, 0x00]).is_none());
        assert!(parse_figure_links(&[0, 1, 0, 4, 0, 2, 0, 1, 0x06, 0x01, 0xff, 0xff]).is_empty());

        // Cyclic 0x0b60 pointing to offset 0 (backward) and truncated child offset.
        let bbox = FdmBbox { xmin: 0, xmax: 100, ymin: 0, ymax: 100 };
        let mut cyclic = vec![0u8; 56];
        cyclic[0..2].copy_from_slice(&0x0100u16.to_be_bytes());
        cyclic[2..4].copy_from_slice(&TAG_GROUP.to_be_bytes());
        cyclic[4..6].copy_from_slice(&56u16.to_be_bytes());
        cyclic[6..8].copy_from_slice(&2u16.to_be_bytes());
        cyclic[52..54].copy_from_slice(&0u16.to_be_bytes()); // backward cycle!
        cyclic[54..56].copy_from_slice(&0xffffu16.to_be_bytes()); // OOB!
        let mut out = Vec::new();
        decode_record(&cyclic, 0, 0, false, bbox, None, 0, &mut out);
        assert!(out.is_empty());

        // Truncated 0x0160 / 0x0460 / 0x0660 with huge point count.
        decode_record(&[0x01, 0x00, 0x01, 0x60, 0x00, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, 0, false, bbox, None, 0, &mut out);
        decode_record(&[0x01, 0x00, 0x06, 0x60, 0x00, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff], 0, 0, false, bbox, None, 0, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn k0290_r30c2_t1_bezier_filled_and_left_margin_clip() {
        let bbox = FdmBbox { xmin: 100, xmax: 500, ymin: 200, ymax: 600 };
        let mut out = Vec::new();

        // 1. 0x0960: mixed CubicTo + LineTo + CubicTo, color=red, w_raw=24, open vs closed.
        let bez = make_bezier_rec(
            0x0080,
            24,
            0x0000_00ff,
            &[(100, 200), (160, 260), (160, 400), (100, 460)],
            &[((30, 0), (0, -30)), ((0, 0), (0, 0)), ((0, 30), (30, 0))],
        );
        decode_record(&bez, 1000, 2000, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        match &out[0].kind {
            ShapeKind::Auto(a) => {
                assert_eq!(a.fill, Fill::None);
                let st = a.stroke.as_ref().unwrap();
                assert_eq!(st.width, 24 * 900);
                assert_eq!(st.color, Color::opaque(Rgb::from_rgb(255, 0, 0)));
                let Geometry::Formula(f) = &a.geometry else { panic!("expected Formula") };
                let ops = &f.def.paths[0].ops;
                assert!(matches!(ops[0], PathOp::MoveTo(..)));
                assert!(matches!(ops[1], PathOp::CubicTo(..)));
                assert!(matches!(ops[2], PathOp::LineTo(..)));
                assert!(matches!(ops[3], PathOp::CubicTo(..)));
                assert!(!ops.contains(&PathOp::Close));
            }
            other => panic!("expected Auto, got {other:?}"),
        }
        // Closed Bezier (flags & 4) appends PathOp::Close.
        out.clear();
        let bez_closed = make_bezier_rec(
            0x0084,
            10,
            0,
            &[(100, 200), (200, 200), (200, 300)],
            &[((20, 0), (0, -20)), ((0, 0), (0, 0))],
        );
        decode_record(&bez_closed, 0, 0, false, bbox, None, 0, &mut out);
        let ShapeKind::Auto(a) = &out[0].kind else { panic!("expected Auto") };
        let Geometry::Formula(f) = &a.geometry else { panic!("expected Formula") };
        assert_eq!(f.def.paths[0].ops.last(), Some(&PathOp::Close));

        // 2. 0x0a60: fill_kind==0 white fill + PathFill::Normal vs fill_kind==0x01000000 Fill::None.
        let poly = make_poly_rec(POLY_FLAG_CLOSED, 0, 0, &[(100, 200), (200, 200), (200, 400), (100, 400), (100, 200)]);
        out.clear();
        decode_record(&make_filled_rec(0, 0x00ff_ffff, &poly), 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        match &out[0].kind {
            ShapeKind::Auto(a) => {
                assert_eq!(a.fill, Fill::Solid(Color::opaque(Rgb::from_rgb(255, 255, 255))));
                let Geometry::Formula(f) = &a.geometry else { panic!("expected Formula") };
                assert_eq!(f.def.paths[0].fill, PathFill::Normal);
            }
            other => panic!("expected Auto, got {other:?}"),
        }
        let ell = make_ellipse_rec(16, 0, 250, 350, 100, 100);
        out.clear();
        decode_record(&make_filled_rec(0x0100_0000, 0x0000_0000, &ell), 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        match &out[0].kind {
            ShapeKind::Auto(a) => {
                assert_eq!(a.geometry, Geometry::Ellipse);
                assert_eq!(a.fill, Fill::None);
            }
            other => panic!("expected Auto, got {other:?}"),
        }

        // 3. 0x0460 left-margin clip:
        //    (a) straddling x=0 (offset_x = -830*360, w = 2*333*900 = 599_400 > 298_800) -> clipped open cubic arc at offset_x=0.
        let c_bbox = FdmBbox { xmin: 0, xmax: 682, ymin: 0, ymax: 682 };
        let red_ell = make_ellipse_rec(16, 0x0000_00ff, 341, 341, 333, 333);
        let frame_x = -830 * 360;
        let frame_y = 470 * 360;
        out.clear();
        decode_record(&red_ell, frame_x, frame_y, false, c_bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        let orig_right = frame_x + (341 + 333) * 900;
        let orig_top = frame_y + (341 - 333) * 900;
        let orig_h = 666 * 900;
        assert_eq!(out[0].offset_x, 0);
        assert_eq!(out[0].width, orig_right);
        assert_eq!(out[0].offset_y, orig_top);
        assert_eq!(out[0].height, orig_h);
        match &out[0].kind {
            ShapeKind::Auto(a) => {
                assert_eq!(a.fill, Fill::None);
                let Geometry::Formula(f) = &a.geometry else { panic!("expected clipped Formula arc") };
                let ops = &f.def.paths[0].ops;
                assert!(matches!(ops.first(), Some(PathOp::MoveTo(x, _)) if x == "0"));
                assert!(ops.iter().any(|op| matches!(op, PathOp::CubicTo(..))));
                assert!(!ops.contains(&PathOp::Close));
                for op in ops {
                    match op {
                        PathOp::MoveTo(x, _) | PathOp::LineTo(x, _) => assert!(x.parse::<i64>().unwrap() >= 0),
                        PathOp::CubicTo(c) => {
                            assert!(c[0].parse::<i64>().unwrap() >= 0);
                            assert!(c[2].parse::<i64>().unwrap() >= 0);
                            assert!(c[4].parse::<i64>().unwrap() >= 0);
                        }
                        _ => {}
                    }
                }
            }
            other => panic!("expected Auto, got {other:?}"),
        }

        //    (b) offset_x >= 0 stays Geometry::Ellipse.
        out.clear();
        decode_record(&red_ell, 500 * 360, frame_y, false, c_bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0].kind, ShapeKind::Auto(a) if a.geometry == Geometry::Ellipse));

        //    (c) offset_x + w <= 0 is omitted entirely.
        out.clear();
        decode_record(&red_ell, -2000 * 360, frame_y, false, c_bbox, None, 0, &mut out);
        assert!(out.is_empty());

        //    (d) 0x0160 line with offset_x < 0 is NOT clipped.
        out.clear();
        decode_record(&make_line_rec(8, 0, 100, 200, 300, 200), -800 * 360, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].offset_x, -800 * 360);
    }

    #[test]
    fn k0290_r30c2_t1_malformed_and_cyclic_inputs() {
        let bbox = FdmBbox { xmin: 0, xmax: 100, ymin: 0, ymax: 100 };
        let mut out = Vec::new();
        // Truncated 0x0960 with n_pts=4 but no handle data.
        decode_record(&[0xff, 0x00, 0x09, 0x60, 0x00, 0x16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0], 0, 0, false, bbox, None, 0, &mut out);
        assert!(out.is_empty());
        // Cyclic 0x0a60 pointing to offset 0 (backward) and OOB offset.
        let mut cyc = vec![0u8; 48];
        cyc[2..4].copy_from_slice(&TAG_FILLED.to_be_bytes());
        cyc[4..6].copy_from_slice(&48u16.to_be_bytes());
        cyc[6..8].copy_from_slice(&2u16.to_be_bytes());
        cyc[44..46].copy_from_slice(&0u16.to_be_bytes());
        cyc[46..48].copy_from_slice(&0xffffu16.to_be_bytes());
        decode_record(&cyc, 0, 0, false, bbox, None, 0, &mut out);
        assert!(out.is_empty());
        // Invalid / oversized / truncated layout_info.
        assert!(parse_layout_info(&[]).is_empty());
        assert!(parse_layout_info(&0xffff_ffffu32.to_be_bytes()).is_empty());
        assert!(parse_layout_info(&[0, 0, 0, 2, 0, 0, 0, 0]).is_empty());
        assert_eq!(parse_layout_info(&[0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 5]), vec![0, 5]);
    }

    /// A record of `tag` whose `children` table entries all name the one record after the table.
    fn make_same_child_rec(tag: u16, children: usize, child: &[u8]) -> Vec<u8> {
        let table = if tag == TAG_GROUP { 52 } else { 44 };
        let start = table + children * 2;
        let mut b = vec![0u8; table];
        b[2..4].copy_from_slice(&tag.to_be_bytes());
        b[4..6].copy_from_slice(&((start + child.len()) as u16).to_be_bytes());
        b[6..8].copy_from_slice(&(children as u16).to_be_bytes());
        for _ in 0..children {
            b.extend_from_slice(&(start as u16).to_be_bytes());
        }
        b.extend_from_slice(child);
        b
    }

    /// Children that all name the same place, at every depth: 500 to the power of 8 records to read and no shape. The reading ends, and what comes out before the end stays.
    #[test]
    fn children_naming_the_same_place_do_not_multiply_without_end() {
        const CHILDREN: usize = 500;
        let bbox = FdmBbox { xmin: 0, xmax: 100, ymin: 0, ymax: 100 };
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for tag in [TAG_GROUP, TAG_FILLED] {
                // An empty text slot: read, and nothing drawn.
                let mut rec = vec![0u8; 16];
                rec[2..4].copy_from_slice(&0x1460u16.to_be_bytes());
                rec[4..6].copy_from_slice(&16u16.to_be_bytes());
                for _ in 0..MAX_GROUP_DEPTH {
                    rec = make_same_child_rec(tag, CHILDREN, &rec);
                }
                let mut out = Vec::new();
                decode_record(&rec, 0, 0, false, bbox, None, 0, &mut out);
                assert!(out.is_empty());

                // A line before the same group: it is kept.
                let line = make_line_rec(8, 0, 100, 200, 200, 200);
                let mut top = vec![0u8; 52];
                top[2..4].copy_from_slice(&TAG_GROUP.to_be_bytes());
                top[6..8].copy_from_slice(&2u16.to_be_bytes());
                top.extend_from_slice(&56u16.to_be_bytes());
                top.extend_from_slice(&((56 + line.len()) as u16).to_be_bytes());
                top.extend_from_slice(&line);
                top.extend_from_slice(&rec);
                let len = top.len() as u16;
                top[4..6].copy_from_slice(&len.to_be_bytes());
                let mut out = Vec::new();
                decode_record(&top, 0, 0, false, bbox, None, 0, &mut out);
                assert_eq!(out.len(), 1);
            }
            let _ = done.send(());
        });
        wait.recv_timeout(std::time::Duration::from_secs(10)).expect("the reading ends");
    }

    /// The largest real figure is read whole: groups in groups down to the last depth, the innermost full of lines, near the 65 535 bytes a record's length can say.
    #[test]
    fn the_largest_nested_group_is_read_whole() {
        let bbox = FdmBbox { xmin: 0, xmax: 100, ymin: 0, ymax: 100 };
        let line = make_line_rec(8, 0, 100, 200, 200, 200);
        let lines = 1900;
        let start = 52 + lines * 2;
        let mut rec = vec![0u8; 52];
        rec[2..4].copy_from_slice(&TAG_GROUP.to_be_bytes());
        rec[4..6].copy_from_slice(&((start + lines * line.len()) as u16).to_be_bytes());
        rec[6..8].copy_from_slice(&(lines as u16).to_be_bytes());
        for i in 0..lines {
            rec.extend_from_slice(&((start + i * line.len()) as u16).to_be_bytes());
        }
        for _ in 0..lines {
            rec.extend_from_slice(&line);
        }
        for _ in 0..MAX_GROUP_DEPTH - 1 {
            rec = make_same_child_rec(TAG_GROUP, 1, &rec);
        }
        assert!(rec.len() > 64_000 && rec.len() <= usize::from(u16::MAX));
        let mut out = Vec::new();
        decode_record(&rec, 0, 0, false, bbox, None, 0, &mut out);
        assert_eq!(out.len(), lines);
    }
}
