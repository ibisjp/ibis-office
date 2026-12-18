// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Clean-room pure-Rust WPG 2.0 vector graphics decoder and PNG rasterizer for WordPerfect 6.x (#377 R6/R7/R15).
//!
//! Specification reference: public Corel WordPerfect Graphics (WPG 2.0) binary record structure
//! (`\xFFWPC` prefix header, product type 1, file type 22, major version 2, variable-length record stream).
//! Zero external C/C++ libraries and zero code derived from `libwpg`.

use std::io::Cursor;

use ibis_doc_model::{EMU_PER_INCH, Emu};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use crate::Error;

/// WordPerfect Units per inch (`1200 WPU = 1 in = 914,400 EMU`, so `1 WPU = 762 EMU`).
pub const WPU_PER_INCH: i64 = 1200;
/// EMU per WPU (`914,400 / 1,200 = 762`).
pub const EMU_PER_WPU: i64 = EMU_PER_INCH / WPU_PER_INCH;

/// Maximum logical pixels allowed for a WPG 2 figure before rejection (#377 D6 / T42: 100M pixels).
pub const MAX_WPG_PIXELS: u64 = 100_000_000;
/// Maximum rasterization canvas side (keeps peak RGBA buffer <= 16 MiB while remaining sharp at 150 DPI).
const MAX_RENDER_DIM: u32 = 2048;
/// Maximum vertices per polyline/polygon/polycurve record.
pub const MAX_WPG_POINTS: usize = 65_536;
/// Maximum records read from a single WPG 2 stream.
const MAX_WPG_RECORDS: usize = 200_000;
/// Maximum nested group depth (#377 D6: 64).
const MAX_GROUP_DEPTH: usize = 64;

/// Rendered PNG image and original physical size (in EMU) produced from a WPG 2 stream.
#[derive(Clone, Debug)]
pub struct WpgRendered {
    pub png: Vec<u8>,
    pub width_emu: Emu,
    pub height_emu: Emu,
    pub pixel_width: u32,
    pub pixel_height: u32,
}

/// Whether `data` starts with a WordPerfect Graphics (`\xFFWPC`, file_type = 0x16) header.
pub fn is_wpg(data: &[u8]) -> bool {
    data.len() >= 16 && &data[0..4] == b"\xFFWPC" && data[9] == 0x16
}

/// Decode a WPG 2.0 binary payload and rasterize it into a PNG image.
pub fn render_wpg2_to_png(data: &[u8]) -> Result<WpgRendered, Error> {
    if data.len() < 16 || &data[0..4] != b"\xFFWPC" {
        return Err(Error::new("invalid WPG header"));
    }
    let data_offset = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let file_type = data[9];
    let major_version = data[10];
    let encryption = u16::from_le_bytes([data[12], data[13]]);
    if file_type != 0x16 {
        return Err(Error::new("not a WPG graphics stream"));
    }
    if encryption != 0 {
        return Err(Error::new("encrypted WPG graphics are not supported"));
    }
    if major_version != 2 {
        return Err(Error::new(format!("WPG major version {major_version} is not supported (WPG 2 only)")));
    }
    if data_offset < 16 || data_offset >= data.len() {
        return Err(Error::new("WPG 2 data offset out of range"));
    }

    let mut pos = data_offset;
    let mut precision_32 = false;
    let mut started = false;
    let mut bbox = (0i64, 0i64, 1200i64, 1200i64);
    let mut canvas: Option<Canvas> = None;
    let mut palette = default_palette();
    let mut pen = PenStyle::default();
    let mut brush = BrushStyle::None;
    let mut transforms: Vec<Affine2D> = vec![Affine2D::IDENTITY];
    let mut records = 0usize;

    while pos < data.len() {
        records += 1;
        if records > MAX_WPG_RECORDS {
            return Err(Error::new("WPG 2 record count exceeds limit"));
        }
        let Some((rec_type, payload, next_pos)) = read_wpg2_record(data, pos)? else {
            break;
        };
        pos = next_pos;

        match rec_type {
            // 0x01: Start WPG (precision + bounding box in WPU)
            0x01 => {
                if payload.len() < 9 {
                    return Err(Error::new("truncated WPG 2 Start record"));
                }
                precision_32 = (payload[0] & 0x01) != 0;
                let (x1, y1, x2, y2) = if precision_32 {
                    if payload.len() < 17 {
                        return Err(Error::new("truncated 32-bit WPG 2 Start record"));
                    }
                    (
                        i64::from(read_i32_le(payload, 1)?),
                        i64::from(read_i32_le(payload, 5)?),
                        i64::from(read_i32_le(payload, 9)?),
                        i64::from(read_i32_le(payload, 13)?),
                    )
                } else {
                    (
                        i64::from(read_i16_le(payload, 1)?),
                        i64::from(read_i16_le(payload, 3)?),
                        i64::from(read_i16_le(payload, 5)?),
                        i64::from(read_i16_le(payload, 7)?),
                    )
                };
                let min_x = x1.min(x2);
                let max_x = x1.max(x2);
                let min_y = y1.min(y2);
                let max_y = y1.max(y2);
                let w_wpu = max_x.saturating_sub(min_x);
                let h_wpu = max_y.saturating_sub(min_y);
                if w_wpu <= 0 || h_wpu <= 0 {
                    return Err(Error::new("WPG 2 bounding box has zero or negative size"));
                }
                // Check logical pixel count at 150 DPI against MAX_WPG_PIXELS (#377 D6 / T42).
                let logical_w = ((w_wpu as u128 * 150) / WPU_PER_INCH as u128).max(1);
                let logical_h = ((h_wpu as u128 * 150) / WPU_PER_INCH as u128).max(1);
                if logical_w.saturating_mul(logical_h) > u128::from(MAX_WPG_PIXELS) {
                    return Err(Error::new("WPG 2 dimensions exceed pixel limit"));
                }
                let (pw, ph) = fit_render_dims(logical_w as u32, logical_h as u32);
                bbox = (min_x, min_y, max_x, max_y);
                canvas = Some(Canvas::new(pw, ph, min_x as f64, min_y as f64, w_wpu as f64, h_wpu as f64));
                started = true;
            }
            // 0x02: End WPG
            0x02 => break,
            // 0x0C: Color Palette
            0x0C => {
                if payload.len() >= 4 {
                    let start_idx = read_u16_le(payload, 0)? as usize;
                    let count = read_u16_le(payload, 2)? as usize;
                    for i in 0..count {
                        let off = 4 + i * 3;
                        if off + 3 > payload.len() {
                            break;
                        }
                        let idx = start_idx + i;
                        if idx < palette.len() {
                            palette[idx] = [payload[off], payload[off + 1], payload[off + 2], 255];
                        }
                    }
                }
            }
            // 0x0D: Pen Style (`enabled: u8, width_wpu: u16, r, g, b, a` or palette index)
            0x0D => {
                if payload.len() >= 7 {
                    pen.enabled = payload[0] != 0;
                    pen.width_wpu = f64::from(read_u16_le(payload, 1)?).max(1.0);
                    pen.color = [payload[3], payload[4], payload[5], payload[6]];
                } else if payload.len() >= 4 {
                    pen.enabled = payload[0] != 0;
                    pen.width_wpu = f64::from(read_u16_le(payload, 1)?).max(1.0);
                    pen.color = palette.get(usize::from(payload[3])).copied().unwrap_or([0, 0, 0, 255]);
                }
            }
            // 0x0E: Brush Style (`kind: 0=none, 1=solid(r,g,b,a), 2=linear_gradient(r1,g1,b1,a1,r2,g2,b2,a2,angle_i16)`)
            0x0E => {
                if !payload.is_empty() {
                    brush = match payload[0] {
                        0 => BrushStyle::None,
                        1 if payload.len() >= 5 => BrushStyle::Solid([payload[1], payload[2], payload[3], payload[4]]),
                        1 if payload.len() >= 2 => {
                            BrushStyle::Solid(palette.get(usize::from(payload[1])).copied().unwrap_or([0, 0, 0, 255]))
                        }
                        2 if payload.len() >= 11 => BrushStyle::LinearGradient {
                            start: [payload[1], payload[2], payload[3], payload[4]],
                            end: [payload[5], payload[6], payload[7], payload[8]],
                            angle_deg: f64::from(read_i16_le(payload, 9)?),
                        },
                        _ => BrushStyle::None,
                    };
                }
            }
            // 0x10: Begin Group (optional 6 * f32 affine transform)
            0x10 => {
                if transforms.len() >= MAX_GROUP_DEPTH {
                    return Err(Error::new("WPG 2 group nesting exceeds limit"));
                }
                let parent = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                let local = if payload.len() >= 24 {
                    let cand = Affine2D {
                        a: f64::from(read_f32_le(payload, 0)?),
                        b: f64::from(read_f32_le(payload, 4)?),
                        c: f64::from(read_f32_le(payload, 8)?),
                        d: f64::from(read_f32_le(payload, 12)?),
                        tx: f64::from(read_f32_le(payload, 16)?),
                        ty: f64::from(read_f32_le(payload, 20)?),
                    };
                    if cand.a.is_finite()
                        && cand.b.is_finite()
                        && cand.c.is_finite()
                        && cand.d.is_finite()
                        && cand.tx.is_finite()
                        && cand.ty.is_finite()
                    {
                        cand
                    } else {
                        Affine2D::IDENTITY
                    }
                } else {
                    Affine2D::IDENTITY
                };
                transforms.push(parent.then(local));
            }
            // 0x11: End Group
            0x11 => {
                if transforms.len() > 1 {
                    transforms.pop();
                }
            }
            // 0x15: Polyline
            0x15 => {
                if let Some(cv) = canvas.as_mut() {
                    let pts = read_points(payload, precision_32)?;
                    let xform = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                    let tpts: Vec<(f64, f64)> = pts.into_iter().map(|p| xform.apply(p)).collect();
                    if pen.enabled {
                        cv.stroke_polyline(&tpts, false, &pen);
                    }
                }
            }
            // 0x16: Polygon
            0x16 => {
                if let Some(cv) = canvas.as_mut() {
                    let pts = read_points(payload, precision_32)?;
                    let xform = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                    let tpts: Vec<(f64, f64)> = pts.into_iter().map(|p| xform.apply(p)).collect();
                    cv.fill_polygon(&tpts, &brush);
                    if pen.enabled {
                        cv.stroke_polyline(&tpts, true, &pen);
                    }
                }
            }
            // 0x17: Rectangle
            0x17 => {
                if let Some(cv) = canvas.as_mut() {
                    let (x1, y1, x2, y2) = read_two_points(payload, precision_32)?;
                    let xform = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                    let pts = vec![
                        xform.apply((x1, y1)),
                        xform.apply((x2, y1)),
                        xform.apply((x2, y2)),
                        xform.apply((x1, y2)),
                    ];
                    cv.fill_polygon(&pts, &brush);
                    if pen.enabled {
                        cv.stroke_polyline(&pts, true, &pen);
                    }
                }
            }
            // 0x18: Ellipse (cx, cy, rx, ry)
            0x18 => {
                if let Some(cv) = canvas.as_mut() {
                    let (cx, cy, rx, ry) = read_two_points(payload, precision_32)?;
                    let rx = rx.abs();
                    let ry = ry.abs();
                    if rx > 0.0 && ry > 0.0 {
                        let xform = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                        const SEGMENTS: usize = 48;
                        let mut pts = Vec::with_capacity(SEGMENTS);
                        for i in 0..SEGMENTS {
                            let theta = 2.0 * std::f64::consts::PI * (i as f64) / (SEGMENTS as f64);
                            pts.push(xform.apply((cx + rx * theta.cos(), cy + ry * theta.sin())));
                        }
                        cv.fill_polygon(&pts, &brush);
                        if pen.enabled {
                            cv.stroke_polyline(&pts, true, &pen);
                        }
                    }
                }
            }
            // 0x19: Polycurve (cubic Bezier path: num_segments: u16, closed: u8, start(x,y), segments * 3 pts)
            0x19 => {
                if let Some(cv) = canvas.as_mut() {
                    let (pts, closed) = read_polycurve(payload, precision_32)?;
                    let xform = *transforms.last().unwrap_or(&Affine2D::IDENTITY);
                    let tpts: Vec<(f64, f64)> = pts.into_iter().map(|p| xform.apply(p)).collect();
                    if closed {
                        cv.fill_polygon(&tpts, &brush);
                    }
                    if pen.enabled {
                        cv.stroke_polyline(&tpts, closed, &pen);
                    }
                }
            }
            _ => {
                // Unknown/unsupported WPG 2 drawing record: reject if not even started, otherwise ignore metadata records safely.
                if !started {
                    return Err(Error::new("WPG 2 stream missing Start record"));
                }
            }
        }
    }

    let Some(cv) = canvas else {
        return Err(Error::new("WPG 2 stream contains no Start record"));
    };
    let width_emu = (bbox.2 - bbox.0).saturating_mul(EMU_PER_WPU).max(EMU_PER_WPU);
    let height_emu = (bbox.3 - bbox.1).saturating_mul(EMU_PER_WPU).max(EMU_PER_WPU);
    let pixel_width = cv.img.width();
    let pixel_height = cv.img.height();

    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(cv.img)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| Error::new(format!("WPG 2 PNG encode failed: {e}")))?;

    Ok(WpgRendered {
        png: png.into_inner(),
        width_emu,
        height_emu,
        pixel_width,
        pixel_height,
    })
}

fn fit_render_dims(w: u32, h: u32) -> (u32, u32) {
    let w = w.max(1);
    let h = h.max(1);
    if w <= MAX_RENDER_DIM && h <= MAX_RENDER_DIM {
        return (w, h);
    }
    let scale = (f64::from(MAX_RENDER_DIM) / f64::from(w.max(h))).min(1.0);
    (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1))
}

/// Read one WPG 2 variable-length record at `pos`: returns `(record_type, payload, next_pos)`.
fn read_wpg2_record(data: &[u8], pos: usize) -> Result<Option<(u8, &[u8], usize)>, Error> {
    if pos >= data.len() {
        return Ok(None);
    }
    if pos + 3 > data.len() {
        return Err(Error::new("truncated WPG 2 record header"));
    }
    let _ext = data[pos];
    let rec_type = data[pos + 1];
    let mut cur = pos + 2;
    let first = data[cur];
    cur += 1;
    let payload_len: usize = if first < 0xFF {
        usize::from(first)
    } else {
        if cur + 2 > data.len() {
            return Err(Error::new("truncated WPG 2 extended length"));
        }
        let low = u16::from_le_bytes([data[cur], data[cur + 1]]);
        cur += 2;
        if (low & 0x8000) == 0 {
            usize::from(low)
        } else {
            if cur + 2 > data.len() {
                return Err(Error::new("truncated WPG 2 32-bit length"));
            }
            let high = u16::from_le_bytes([data[cur], data[cur + 1]]);
            cur += 2;
            (usize::from(low & 0x7FFF) << 16) | usize::from(high)
        }
    };
    let end = cur.checked_add(payload_len).ok_or_else(|| Error::new("WPG 2 record length overflow"))?;
    if end > data.len() {
        return Err(Error::new("WPG 2 record extends past end of stream"));
    }
    Ok(Some((rec_type, &data[cur..end], end)))
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, Error> {
    let slice = buf.get(off..off + 2).ok_or_else(|| Error::new("WPG 2 unexpected EOF"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_i16_le(buf: &[u8], off: usize) -> Result<i16, Error> {
    let slice = buf.get(off..off + 2).ok_or_else(|| Error::new("WPG 2 unexpected EOF"))?;
    Ok(i16::from_le_bytes([slice[0], slice[1]]))
}

fn read_i32_le(buf: &[u8], off: usize) -> Result<i32, Error> {
    let slice = buf.get(off..off + 4).ok_or_else(|| Error::new("WPG 2 unexpected EOF"))?;
    Ok(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(buf: &[u8], off: usize) -> Result<f32, Error> {
    let slice = buf.get(off..off + 4).ok_or_else(|| Error::new("WPG 2 unexpected EOF"))?;
    let v = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
    if !v.is_finite() {
        return Err(Error::new("non-finite WPG 2 transform"));
    }
    Ok(v)
}

fn read_coord(buf: &[u8], off: usize, precision_32: bool) -> Result<(f64, usize), Error> {
    if precision_32 {
        Ok((f64::from(read_i32_le(buf, off)?), off + 4))
    } else {
        Ok((f64::from(read_i16_le(buf, off)?), off + 2))
    }
}

fn read_two_points(buf: &[u8], precision_32: bool) -> Result<(f64, f64, f64, f64), Error> {
    let (x1, o) = read_coord(buf, 0, precision_32)?;
    let (y1, o) = read_coord(buf, o, precision_32)?;
    let (x2, o) = read_coord(buf, o, precision_32)?;
    let (y2, _) = read_coord(buf, o, precision_32)?;
    Ok((x1, y1, x2, y2))
}

fn read_points(buf: &[u8], precision_32: bool) -> Result<Vec<(f64, f64)>, Error> {
    let count = usize::from(read_u16_le(buf, 0)?);
    if count > MAX_WPG_POINTS {
        return Err(Error::new("WPG 2 point count exceeds limit"));
    }
    let coord_bytes = if precision_32 { 8 } else { 4 };
    if 2usize.saturating_add(count.saturating_mul(coord_bytes)) > buf.len() {
        return Err(Error::new("truncated WPG 2 point list"));
    }
    // limit-ok: bounded by MAX_WPG_POINTS and payload buffer length
    let mut pts = Vec::with_capacity(count);
    let mut off = 2usize;
    for _ in 0..count {
        let (x, o) = read_coord(buf, off, precision_32)?;
        let (y, o) = read_coord(buf, o, precision_32)?;
        pts.push((x, y));
        off = o;
    }
    Ok(pts)
}

fn read_polycurve(buf: &[u8], precision_32: bool) -> Result<(Vec<(f64, f64)>, bool), Error> {
    if buf.len() < 3 {
        return Err(Error::new("truncated WPG 2 polycurve"));
    }
    let segments = usize::from(read_u16_le(buf, 0)?);
    let closed = buf[2] != 0;
    if segments > MAX_WPG_POINTS / 8 {
        return Err(Error::new("WPG 2 polycurve segment count exceeds limit"));
    }
    let mut off = 3usize;
    let (mut x0, o) = read_coord(buf, off, precision_32)?;
    let (mut y0, o) = read_coord(buf, o, precision_32)?;
    off = o;
    let mut pts = vec![(x0, y0)];
    const STEPS: usize = 8;
    for _ in 0..segments {
        let (cx1, o) = read_coord(buf, off, precision_32)?;
        let (cy1, o) = read_coord(buf, o, precision_32)?;
        let (cx2, o) = read_coord(buf, o, precision_32)?;
        let (cy2, o) = read_coord(buf, o, precision_32)?;
        let (x1, o) = read_coord(buf, o, precision_32)?;
        let (y1, o) = read_coord(buf, o, precision_32)?;
        off = o;
        for step in 1..=STEPS {
            let t = (step as f64) / (STEPS as f64);
            let mt = 1.0 - t;
            let x = mt * mt * mt * x0 + 3.0 * mt * mt * t * cx1 + 3.0 * mt * t * t * cx2 + t * t * t * x1;
            let y = mt * mt * mt * y0 + 3.0 * mt * mt * t * cy1 + 3.0 * mt * t * t * cy2 + t * t * t * y1;
            pts.push((x, y));
        }
        x0 = x1;
        y0 = y1;
    }
    Ok((pts, closed))
}

#[derive(Clone, Copy)]
struct Affine2D {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

impl Affine2D {
    const IDENTITY: Self = Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    fn then(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            tx: self.a * rhs.tx + self.c * rhs.ty + self.tx,
            ty: self.b * rhs.tx + self.d * rhs.ty + self.ty,
        }
    }

    fn apply(self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)
    }
}

#[derive(Clone, Copy)]
struct PenStyle {
    enabled: bool,
    width_wpu: f64,
    color: [u8; 4],
}

impl Default for PenStyle {
    fn default() -> Self {
        Self { enabled: true, width_wpu: 12.0, color: [0, 0, 0, 255] }
    }
}

#[derive(Clone, Copy)]
enum BrushStyle {
    None,
    Solid([u8; 4]),
    LinearGradient { start: [u8; 4], end: [u8; 4], angle_deg: f64 },
}

fn default_palette() -> Vec<[u8; 4]> {
    let mut p = vec![[0, 0, 0, 255]; 256];
    let base: [[u8; 4]; 16] = [
        [0, 0, 0, 255],
        [0, 0, 168, 255],
        [0, 168, 0, 255],
        [0, 168, 168, 255],
        [168, 0, 0, 255],
        [168, 0, 168, 255],
        [168, 84, 0, 255],
        [168, 168, 168, 255],
        [84, 84, 84, 255],
        [84, 84, 255, 255],
        [84, 255, 84, 255],
        [84, 255, 255, 255],
        [255, 84, 84, 255],
        [255, 84, 255, 255],
        [255, 255, 84, 255],
        [255, 255, 255, 255],
    ];
    p[..16].copy_from_slice(&base);
    p
}

struct Canvas {
    img: RgbaImage,
    min_x: f64,
    min_y: f64,
    scale_x: f64,
    scale_y: f64,
}

impl Canvas {
    fn new(w: u32, h: u32, min_x: f64, min_y: f64, w_wpu: f64, h_wpu: f64) -> Self {
        Self {
            img: RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 0])),
            min_x,
            min_y,
            scale_x: f64::from(w) / w_wpu,
            scale_y: f64::from(h) / h_wpu,
        }
    }

    /// Map WPG world coordinates (origin bottom-left) to raster pixel coordinates (origin top-left).
    fn to_px(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let px = (x - self.min_x) * self.scale_x;
        let py = f64::from(self.img.height()) - (y - self.min_y) * self.scale_y;
        (px, py)
    }

    fn blend(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.img.width() as i32 || y >= self.img.height() as i32 {
            return;
        }
        let sa = u32::from(src[3]);
        if sa == 0 {
            return;
        }
        let dst = self.img.get_pixel_mut(x as u32, y as u32);
        if sa == 255 {
            *dst = Rgba(src);
            return;
        }
        let da = u32::from(dst[3]);
        let inv = 255 - sa;
        let out_a = sa + (da * inv + 127) / 255;
        if out_a == 0 {
            return;
        }
        for c in 0..3 {
            let v = (u32::from(src[c]) * sa + (u32::from(dst[c]) * da * inv + 127) / 255) / out_a;
            dst[c] = v.min(255) as u8;
        }
        dst[3] = out_a.min(255) as u8;
    }

    fn stroke_polyline(&mut self, pts: &[(f64, f64)], closed: bool, pen: &PenStyle) {
        if pts.len() < 2 {
            return;
        }
        let radius = ((pen.width_wpu * self.scale_x.min(self.scale_y)) * 0.5).clamp(0.5, 32.0);
        let seg_count = if closed { pts.len() } else { pts.len() - 1 };
        for i in 0..seg_count {
            let (x0, y0) = self.to_px(pts[i]);
            let (x1, y1) = self.to_px(pts[(i + 1) % pts.len()]);
            self.stroke_segment(x0, y0, x1, y1, radius, pen.color);
        }
    }

    fn stroke_segment(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, radius: f64, color: [u8; 4]) {
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite() && radius.is_finite()) {
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = dx.hypot(dy).ceil().max(1.0).min(8192.0) as usize;
        let r_ceil = radius.ceil() as i32;
        let r2 = radius * radius;
        for s in 0..=steps {
            let t = (s as f64) / (steps as f64);
            let cx = x0 + dx * t;
            let cy = y0 + dy * t;
            let ix = cx.round() as i32;
            let iy = cy.round() as i32;
            for oy in -r_ceil..=r_ceil {
                for ox in -r_ceil..=r_ceil {
                    if f64::from(ox * ox + oy * oy) <= r2 + 0.25 {
                        self.blend(ix + ox, iy + oy, color);
                    }
                }
            }
        }
    }

    fn fill_polygon(&mut self, pts: &[(f64, f64)], brush: &BrushStyle) {
        if matches!(brush, BrushStyle::None) || pts.len() < 3 {
            return;
        }
        let px_pts: Vec<(f64, f64)> = pts.iter().map(|&p| self.to_px(p)).collect();
        if px_pts.iter().any(|&(x, y)| !x.is_finite() || !y.is_finite()) {
            return;
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(x, y) in &px_pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let y_start = (min_y.floor() as i32).max(0);
        let y_end = (max_y.ceil() as i32).min(self.img.height() as i32 - 1);
        let w_span = (max_x - min_x).max(1.0);
        let h_span = (max_y - min_y).max(1.0);
        let mut xs = Vec::new();

        for y in y_start..=y_end {
            let fy = f64::from(y) + 0.5;
            xs.clear();
            for i in 0..px_pts.len() {
                let (x0, y0) = px_pts[i];
                let (x1, y1) = px_pts[(i + 1) % px_pts.len()];
                if (y0 <= fy && y1 > fy) || (y1 <= fy && y0 > fy) {
                    let t = (fy - y0) / (y1 - y0);
                    xs.push(x0 + t * (x1 - x0));
                }
            }
            xs.sort_by(|a, b| a.total_cmp(b));
            for pair in xs.chunks_exact(2) {
                let x_start = (pair[0].floor() as i32).max(0);
                let x_end = (pair[1].ceil() as i32).min(self.img.width() as i32 - 1);
                for x in x_start..=x_end {
                    let color = match *brush {
                        BrushStyle::None => continue,
                        BrushStyle::Solid(c) => c,
                        BrushStyle::LinearGradient { start, end, angle_deg } => {
                            let rad = angle_deg.to_radians();
                            let nx = (f64::from(x) - min_x) / w_span;
                            let ny = (f64::from(y) - min_y) / h_span;
                            let t = (nx * rad.cos() + ny * rad.sin()).clamp(0.0, 1.0);
                            [
                                (f64::from(start[0]) * (1.0 - t) + f64::from(end[0]) * t).round() as u8,
                                (f64::from(start[1]) * (1.0 - t) + f64::from(end[1]) * t).round() as u8,
                                (f64::from(start[2]) * (1.0 - t) + f64::from(end[2]) * t).round() as u8,
                                (f64::from(start[3]) * (1.0 - t) + f64::from(end[3]) * t).round() as u8,
                            ]
                        }
                    };
                    self.blend(x, y, color);
                }
            }
        }
    }
}
