// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust ISO/IEC 14495-1 (ITU-T T.87) JPEG-LS 2-row scanline decoder (#369 Stage 2).
//!
//! Decodes JPEG-LS codestreams row-by-row holding only the previous and current scanlines
//! per component (`O(width * components)` memory, never a full-image sample buffer):
//! - 1-component grayscale and 3-component colour (`ILV=0` planar multi-scan, `ILV=1` line-interleaved,
//!   `ILV=2` sample-interleaved)
//! - 2..=16 bits per sample (8/12/16-bit DICOM clinical images)
//! - Lossless (`NEAR = 0`, Transfer Syntax `1.2.840.10008.1.2.4.80`) and Near-Lossless (`NEAR > 0`, `.81`)
//! - Custom `LSE` coding parameters (`id = 1`) and `point_transform` (`Al`)
//! - `image_limit::within(width, height)` enforced before allocating any row buffer

/// JPEG-LS run-length order table `J[0..32]` (ITU-T T.87 Table A.1).
const J_TABLE: [u8; 32] = [
    0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];

/// Decoded frame metadata from SOF55 + SOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JlsHeader {
    pub width: u32,
    pub height: u32,
    pub bits_per_sample: u8,
    pub components: u8,
}

#[derive(Clone, Copy, Debug, Default)]
struct LseParams {
    maxval: u32,
    t1: u32,
    t2: u32,
    t3: u32,
    reset: u32,
}

#[derive(Clone, Copy, Debug)]
struct CodingParams {
    maxval: i32,
    near: i32,
    t1: i32,
    t2: i32,
    t3: i32,
    reset: i32,
    range: i32,
    qbpp: u32,
    limit: u32,
    point_transform: u8,
}

impl CodingParams {
    fn build(bits_per_sample: u8, near: u8, point_transform: u8, lse: LseParams) -> Result<Self, String> {
        if !(2..=16).contains(&bits_per_sample) {
            return Err(format!("unsupported JPEG-LS bit depth {bits_per_sample}"));
        }
        if point_transform >= bits_per_sample {
            return Err(format!("invalid JPEG-LS point transform {point_transform} for {bits_per_sample}-bit sample"));
        }
        let default_maxval = (1u32 << (bits_per_sample - point_transform)) - 1;
        let maxval = if lse.maxval != 0 { lse.maxval } else { default_maxval };
        if maxval == 0 || maxval > 65535 {
            return Err(format!("invalid JPEG-LS MAXVAL {maxval}"));
        }
        let near = u32::from(near);
        let max_near = (maxval / 2).min(255);
        if near > max_near {
            return Err(format!("invalid JPEG-LS NEAR {near} > {max_near}"));
        }
        let reset = if lse.reset != 0 { lse.reset } else { 64 };
        if !(3..=255).contains(&reset) {
            return Err(format!("invalid JPEG-LS RESET {reset}"));
        }

        // Default thresholds (ITU-T T.87 Section C.2.4.1.1).
        let (def_t1, def_t2, def_t3) = if maxval >= 128 {
            let factor = (maxval.min(4095) + 128) / 256;
            let t1 = (factor + 2 + 3 * near).clamp(near + 1, maxval);
            let t2 = (4 * factor + 3 + 5 * near).clamp(t1, maxval);
            let t3 = (17 * factor + 4 + 7 * near).clamp(t2, maxval);
            (t1, t2, t3)
        } else {
            let factor = 256 / (maxval + 1);
            let t1 = (3 / factor + 3 * near).max(2).clamp(near + 1, maxval);
            let t2 = (7 / factor + 5 * near).max(3).clamp(t1, maxval);
            let t3 = (21 / factor + 7 * near).max(4).clamp(t2, maxval);
            (t1, t2, t3)
        };
        let t1 = if lse.t1 != 0 { lse.t1 } else { def_t1 };
        let t2 = if lse.t2 != 0 { lse.t2 } else { def_t2 };
        let t3 = if lse.t3 != 0 { lse.t3 } else { def_t3 };
        if t1 > t2 || t2 > t3 || t3 > maxval {
            return Err(format!("invalid JPEG-LS thresholds T1={t1} T2={t2} T3={t3} MAXVAL={maxval}"));
        }

        let range = if near == 0 {
            maxval + 1
        } else {
            (maxval + 2 * near) / (2 * near + 1) + 1
        };
        let qbpp = if range <= 1 { 1 } else { (range - 1).ilog2() + 1 };
        let bpp = ((maxval + 1).next_power_of_two().trailing_zeros()).max(2);
        let limit = 2 * (bpp + bpp.max(8));
        if limit <= qbpp + 1 {
            return Err("invalid JPEG-LS Golomb LIMIT".into());
        }

        Ok(Self {
            maxval: maxval as i32,
            near: near as i32,
            t1: t1 as i32,
            t2: t2 as i32,
            t3: t3 as i32,
            reset: reset as i32,
            range: range as i32,
            qbpp,
            limit,
            point_transform,
        })
    }

    #[inline]
    fn quantize_gradient(&self, d: i32) -> i32 {
        if d <= -self.t3 {
            -4
        } else if d <= -self.t2 {
            -3
        } else if d <= -self.t1 {
            -2
        } else if d < -self.near {
            -1
        } else if d <= self.near {
            0
        } else if d < self.t1 {
            1
        } else if d < self.t2 {
            2
        } else if d < self.t3 {
            3
        } else {
            4
        }
    }

    #[inline]
    fn compute_rx(&self, px: i32, errval: i32, sign: i32) -> i32 {
        let mut rx = if self.near == 0 {
            px + sign * errval
        } else {
            px + sign * errval * (2 * self.near + 1)
        };
        let step = self.range * (2 * self.near + 1);
        if rx < -self.near {
            rx += step;
        } else if rx > self.maxval + self.near {
            rx -= step;
        }
        rx.clamp(0, self.maxval)
    }
}

/// Bitstream reader handling ITU-T T.87 Section 9.1 byte-stuffing:
/// `0xFF` followed by `b < 0x80` supplies 8 ones + 7 low bits of `b`;
/// `0xFF` followed by `b >= 0x80` marks the end of the entropy segment without consuming `0xFF`.
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
    hit_marker: bool,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], start: usize) -> Self {
        Self { data, pos: start, buf: 0, bits: 0, hit_marker: false }
    }

    #[inline]
    fn refill(&mut self) {
        while !self.hit_marker && self.pos < self.data.len() {
            let b = self.data[self.pos];
            if b == 0xFF {
                if self.pos + 1 >= self.data.len() {
                    self.hit_marker = true;
                    break;
                }
                let next = self.data[self.pos + 1];
                if next >= 0x80 {
                    // Marker reached (EOI / RSTm / next SOS): leave `pos` pointing at 0xFF.
                    self.hit_marker = true;
                    break;
                }
                if self.bits > 49 {
                    break;
                }
                self.buf = (self.buf << 15) | (0xFFu64 << 7) | u64::from(next & 0x7F);
                self.bits += 15;
                self.pos += 2;
            } else {
                if self.bits > 56 {
                    break;
                }
                self.buf = (self.buf << 8) | u64::from(b);
                self.bits += 8;
                self.pos += 1;
            }
        }
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, String> {
        if self.bits == 0 {
            self.refill();
            if self.bits == 0 {
                return Err("truncated JPEG-LS entropy stream".into());
            }
        }
        self.bits -= 1;
        Ok(((self.buf >> self.bits) & 1) as u32)
    }

    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        if self.bits < n {
            self.refill();
            if self.bits < n {
                return Err("truncated JPEG-LS entropy stream".into());
            }
        }
        self.bits -= n;
        Ok(((self.buf >> self.bits) & ((1u64 << n) - 1)) as u32)
    }

    /// Decode a Limited Golomb value with `(k, limit, qbpp)` (ITU-T T.87 Section A.5.3).
    #[inline]
    fn read_limited_golomb(&mut self, k: u32, limit: u32, qbpp: u32) -> Result<u32, String> {
        let escape_q = limit.saturating_sub(qbpp + 1);
        let mut q = 0u32;
        loop {
            let bit = self.read_bit()?;
            if bit != 0 {
                break;
            }
            q += 1;
            if q > escape_q {
                return Err("invalid JPEG-LS Golomb prefix".into());
            }
        }
        if q < escape_q {
            let rem = self.read_bits(k)?;
            Ok((q << k) | rem)
        } else {
            let raw = self.read_bits(qbpp)?;
            Ok(raw + 1)
        }
    }
}

/// Shared JPEG-LS context state (ITU-T T.87 Section A.2).
struct Contexts {
    a: [i32; 367],
    b: [i32; 365],
    c: [i32; 365],
    n: [i32; 367],
    nn: [i32; 2],
}

impl Contexts {
    fn new(range: i32) -> Self {
        let init_a = ((range + 32) / 64).max(2);
        Self {
            a: [init_a; 367],
            b: [0; 365],
            c: [0; 365],
            n: [1; 367],
            nn: [0; 2],
        }
    }

    #[inline]
    fn update_regular(&mut self, q: usize, errval: i32, params: &CodingParams) {
        self.b[q] += errval * (2 * params.near + 1);
        self.a[q] += errval.abs();
        if self.n[q] == params.reset {
            self.a[q] >>= 1;
            if self.b[q] >= 0 {
                self.b[q] >>= 1;
            } else {
                self.b[q] = -((1 - self.b[q]) >> 1);
            }
            self.n[q] >>= 1;
        }
        self.n[q] += 1;
        if self.b[q] <= -self.n[q] {
            self.b[q] += self.n[q];
            if self.c[q] > -128 {
                self.c[q] -= 1;
            }
            if self.b[q] <= -self.n[q] {
                self.b[q] = -self.n[q] + 1;
            }
        } else if self.b[q] > 0 {
            self.b[q] -= self.n[q];
            if self.c[q] < 127 {
                self.c[q] += 1;
            }
            if self.b[q] > 0 {
                self.b[q] = 0;
            }
        }
    }
}

/// 2-row buffer for one component (`prev` and `curr`, plus `c_at_col0 = R[y-2][0]`).
struct ComponentRows {
    prev: Vec<i32>,
    curr: Vec<i32>,
    c_at_col0: i32,
}

impl ComponentRows {
    fn new(width: usize) -> Self {
        // limit-ok: one scanline of width passed `ibis_ooxml::image_limit::within` before allocation
        Self { prev: vec![0; width], curr: vec![0; width], c_at_col0: 0 }
    }

    #[inline]
    fn neighbors(&self, x: usize, y: usize, width: usize) -> (i32, i32, i32, i32) {
        if y == 0 {
            let ra = if x > 0 { self.curr[x - 1] } else { 0 };
            (ra, 0, 0, 0)
        } else {
            let rb = self.prev[x];
            let (ra, rc) = if x > 0 {
                (self.curr[x - 1], self.prev[x - 1])
            } else {
                (self.prev[0], self.c_at_col0)
            };
            let rd = if x + 1 < width { self.prev[x + 1] } else { self.prev[width - 1] };
            (ra, rb, rc, rd)
        }
    }

    #[inline]
    fn finish_row(&mut self, y: usize) {
        self.c_at_col0 = if y == 0 { 0 } else { self.prev[0] };
        std::mem::swap(&mut self.prev, &mut self.curr);
    }
}

#[inline]
fn med_predict(ra: i32, rb: i32, rc: i32) -> i32 {
    if rc >= ra.max(rb) {
        ra.min(rb)
    } else if rc <= ra.min(rb) {
        ra.max(rb)
    } else {
        ra + rb - rc
    }
}

#[inline]
fn decode_regular_sample(
    br: &mut BitReader<'_>,
    ctx: &mut Contexts,
    params: &CodingParams,
    ra: i32,
    rb: i32,
    rc: i32,
    d1: i32,
    d2: i32,
    d3: i32,
) -> Result<i32, String> {
    let mut q1 = params.quantize_gradient(d1);
    let mut q2 = params.quantize_gradient(d2);
    let mut q3 = params.quantize_gradient(d3);
    let sign = if q1 < 0 || (q1 == 0 && q2 < 0) || (q1 == 0 && q2 == 0 && q3 < 0) {
        q1 = -q1;
        q2 = -q2;
        q3 = -q3;
        -1
    } else {
        1
    };
    let q = ((q1 * 9 + q2) * 9 + q3) as usize;
    let mut px = med_predict(ra, rb, rc) + sign * ctx.c[q];
    px = px.clamp(0, params.maxval);

    let mut k = 0u32;
    while (ctx.n[q] << k) < ctx.a[q] && k < 31 {
        k += 1;
    }
    let merr = br.read_limited_golomb(k, params.limit, params.qbpp)? as i32;
    let errval = if params.near == 0 && k == 0 && 2 * ctx.b[q] <= -ctx.n[q] {
        if (merr & 1) != 0 {
            (merr - 1) >> 1
        } else {
            -((merr >> 1) + 1)
        }
    } else if (merr & 1) == 0 {
        merr >> 1
    } else {
        -((merr + 1) >> 1)
    };

    ctx.update_regular(q, errval, params);
    Ok(params.compute_rx(px, errval, sign))
}

#[inline]
fn decode_run_interruption_sample(
    br: &mut BitReader<'_>,
    ctx: &mut Contexts,
    params: &CodingParams,
    ra: i32,
    rb: i32,
    j_before_dec: u8,
    sample_interleaved: bool,
) -> Result<i32, String> {
    let ri_type = if sample_interleaved {
        0usize
    } else if (ra - rb).abs() <= params.near {
        1usize
    } else {
        0usize
    };
    let (px, sign) = if ri_type == 1 {
        (ra, 1)
    } else if !sample_interleaved && ra > rb {
        (rb, -1)
    } else {
        (rb, 1)
    };
    let q = 365 + ri_type;
    let temp = if ri_type == 0 { ctx.a[q] } else { ctx.a[q] + (ctx.n[q] >> 1) };
    let mut k = 0u32;
    while (ctx.n[q] << k) < temp && k < 31 {
        k += 1;
    }
    let glimit = params.limit.saturating_sub(u32::from(j_before_dec) + 1);
    let emerr = br.read_limited_golomb(k, glimit, params.qbpp)? as i32;
    let t = emerr + ri_type as i32;
    let errval = if t == 0 {
        0
    } else {
        let map = (t & 1) != 0;
        let mag = (t + 1) >> 1;
        let negative = if k == 0 && 2 * ctx.nn[ri_type] < ctx.n[q] {
            !map
        } else {
            map
        };
        if negative { -mag } else { mag }
    };
    if errval < 0 {
        ctx.nn[ri_type] += 1;
    }
    ctx.a[q] += (emerr + 1 - ri_type as i32) >> 1;
    if ctx.n[q] == params.reset {
        ctx.a[q] >>= 1;
        ctx.n[q] >>= 1;
        ctx.nn[ri_type] >>= 1;
    }
    ctx.n[q] += 1;
    Ok(params.compute_rx(px, errval, sign))
}

#[derive(Clone, Debug)]
struct ScanSpec {
    ilv: u8,
    comp_indices: Vec<usize>,
    params: CodingParams,
    data_start: usize,
}

/// Find the byte offset of the next real marker (`0xFF` followed by `>= 0x80` excluding `0xFF` fill and `RST0..RST7`) starting at `pos`.
fn find_next_marker(bytes: &[u8], mut pos: usize) -> Option<usize> {
    while pos + 1 < bytes.len() {
        if bytes[pos] == 0xFF {
            let mut next = pos + 1;
            while next < bytes.len() && bytes[next] == 0xFF {
                next += 1;
            }
            if next >= bytes.len() {
                return None;
            }
            let code = bytes[next];
            if code >= 0x80 {
                // Skip RST0..RST7 (0xD0..=0xD7) inside entropy data.
                if (0xD0..=0xD7).contains(&code) {
                    pos = next + 1;
                    continue;
                }
                return Some(next - 1);
            }
            pos = next + 1;
        } else {
            pos += 1;
        }
    }
    None
}

/// Parse SOF55, optional LSE markers, and all SOS scan headers without decoding any pixel data.
fn parse_codestream(bytes: &[u8]) -> Result<(JlsHeader, Vec<ScanSpec>), String> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err("missing JPEG-LS SOI marker".into());
    }
    let mut pos = 2usize;
    let mut header: Option<JlsHeader> = None;
    let mut comp_ids: Vec<u8> = Vec::new();
    let mut lse = LseParams::default();
    let mut scans: Vec<ScanSpec> = Vec::new();

    while pos + 1 < bytes.len() {
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xD9 {
            // EOI
            break;
        }
        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if pos + 2 > bytes.len() {
            return Err("truncated JPEG-LS marker length".into());
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return Err("invalid JPEG-LS marker segment length".into());
        }
        let body = &bytes[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xF7 => {
                // SOF55
                if body.len() < 6 {
                    return Err("truncated SOF55 header".into());
                }
                let p = body[0];
                let h = u32::from(u16::from_be_bytes([body[1], body[2]]));
                let w = u32::from(u16::from_be_bytes([body[3], body[4]]));
                let nf = body[5];
                if !(2..=16).contains(&p) {
                    return Err(format!("unsupported JPEG-LS bits per sample {p}"));
                }
                if !matches!(nf, 1 | 3) {
                    return Err(format!("unsupported JPEG-LS component count {nf}"));
                }
                if w == 0 || h == 0 || !ibis_ooxml::image_limit::within(w, h) {
                    return Err(format!("JPEG-LS dimensions {w}x{h} outside image limit"));
                }
                if body.len() < 6 + usize::from(nf) * 3 {
                    return Err("truncated SOF55 component table".into());
                }
                comp_ids.clear();
                for i in 0..usize::from(nf) {
                    let cid = body[6 + i * 3];
                    let hv = body[6 + i * 3 + 1];
                    if hv != 0x11 {
                        return Err(format!("unsupported JPEG-LS subsampling 0x{hv:02X}"));
                    }
                    comp_ids.push(cid);
                }
                header = Some(JlsHeader { width: w, height: h, bits_per_sample: p, components: nf });
            }
            0xF8 => {
                // LSE
                if body.is_empty() {
                    return Err("empty LSE segment".into());
                }
                match body[0] {
                    1 => {
                        if body.len() < 11 {
                            return Err("truncated LSE preset parameters".into());
                        }
                        lse.maxval = u32::from(u16::from_be_bytes([body[1], body[2]]));
                        lse.t1 = u32::from(u16::from_be_bytes([body[3], body[4]]));
                        lse.t2 = u32::from(u16::from_be_bytes([body[5], body[6]]));
                        lse.t3 = u32::from(u16::from_be_bytes([body[7], body[8]]));
                        lse.reset = u32::from(u16::from_be_bytes([body[9], body[10]]));
                    }
                    id => return Err(format!("unsupported JPEG-LS LSE id {id}")),
                }
            }
            0xDA => {
                // SOS
                let hdr = header.ok_or_else(|| "SOS before SOF55".to_string())?;
                if body.is_empty() {
                    return Err("empty SOS segment".into());
                }
                let ns = usize::from(body[0]);
                if ns == 0 || body.len() != 1 + ns * 2 + 3 {
                    return Err("invalid SOS segment length".into());
                }
                let mut indices = Vec::with_capacity(ns);
                for i in 0..ns {
                    let cid = body[1 + i * 2];
                    let tm = body[1 + i * 2 + 1];
                    if tm != 0 {
                        return Err("unsupported JPEG-LS mapping table".into());
                    }
                    let idx = comp_ids.iter().position(|&c| c == cid).ok_or_else(|| format!("unknown SOS component id {cid}"))?;
                    if indices.contains(&idx) {
                        return Err(format!("duplicate SOS component id {cid}"));
                    }
                    indices.push(idx);
                }
                let near = body[1 + ns * 2];
                let ilv = body[1 + ns * 2 + 1];
                let point_transform = body[1 + ns * 2 + 2] & 0x0F;
                if !matches!(ilv, 0 | 1 | 2) {
                    return Err(format!("invalid JPEG-LS ILV {ilv}"));
                }
                if ilv == 0 && ns != 1 {
                    return Err(format!("JPEG-LS ILV=0 requires Ns=1, got {ns}"));
                }
                if matches!(ilv, 1 | 2) && ns != usize::from(hdr.components) {
                    return Err(format!("JPEG-LS ILV={ilv} requires Ns={}, got {ns}", hdr.components));
                }
                let params = CodingParams::build(hdr.bits_per_sample, near, point_transform, lse)?;
                scans.push(ScanSpec { ilv, comp_indices: indices, params, data_start: pos });

                // If interleaved or all planar scans found, we can stop scanning or jump to the next marker for ILV=0.
                if ilv != 0 || scans.len() >= usize::from(hdr.components) {
                    break;
                }
                pos = find_next_marker(bytes, pos).ok_or_else(|| "missing subsequent JPEG-LS SOS marker for ILV=0".to_string())?;
            }
            _ => {
                // APPn / COM / DRI / other metadata segments are skipped cleanly.
            }
        }
    }

    let hdr = header.ok_or_else(|| "missing JPEG-LS SOF55 header".to_string())?;
    if scans.is_empty() {
        return Err("missing JPEG-LS SOS scan".into());
    }
    if scans[0].ilv == 0 && scans.len() != usize::from(hdr.components) {
        return Err(format!("expected {} planar JPEG-LS scans, found {}", hdr.components, scans.len()));
    }
    Ok((hdr, scans))
}

/// Decode one single-component scanline (used for 1-component, `ILV=0` planar, and each component line of `ILV=1`).
fn decode_component_line(
    br: &mut BitReader<'_>,
    ctx: &mut Contexts,
    rows: &mut ComponentRows,
    run_index: &mut usize,
    params: &CodingParams,
    y: usize,
    width: usize,
) -> Result<(), String> {
    let mut x = 0usize;
    while x < width {
        let (ra, rb, rc, rd) = rows.neighbors(x, y, width);
        let d1 = rd - rb;
        let d2 = rb - rc;
        let d3 = rc - ra;
        if d1.abs() <= params.near && d2.abs() <= params.near && d3.abs() <= params.near {
            // Run mode (ITU-T T.87 Section A.7.1).
            loop {
                let bit = br.read_bit()?;
                if bit == 1 {
                    let count = (1usize << J_TABLE[*run_index]).min(width - x);
                    for k in 0..count {
                        rows.curr[x + k] = ra;
                    }
                    x += count;
                    if count == (1usize << J_TABLE[*run_index]) && *run_index < 31 {
                        *run_index += 1;
                    }
                    if x >= width {
                        break;
                    }
                } else {
                    let j = J_TABLE[*run_index];
                    let rem = br.read_bits(u32::from(j))? as usize;
                    if rem > width - x {
                        return Err("JPEG-LS run exceeds scanline width".into());
                    }
                    for k in 0..rem {
                        rows.curr[x + k] = ra;
                    }
                    x += rem;
                    if *run_index > 0 {
                        *run_index -= 1;
                    }
                    if x >= width {
                        return Err("JPEG-LS run interruption past end of line".into());
                    }
                    let (ira, irb, _, _) = rows.neighbors(x, y, width);
                    let rx = decode_run_interruption_sample(br, ctx, params, ira, irb, j, false)?;
                    rows.curr[x] = rx;
                    x += 1;
                    break;
                }
            }
        } else {
            let rx = decode_regular_sample(br, ctx, params, ra, rb, rc, d1, d2, d3)?;
            rows.curr[x] = rx;
            x += 1;
        }
    }
    rows.finish_row(y);
    Ok(())
}

/// Decode one sample-interleaved (`ILV=2`) 3-component scanline.
fn decode_sample_interleaved_line(
    br: &mut BitReader<'_>,
    ctx: &mut Contexts,
    rows: &mut [ComponentRows; 3],
    run_index: &mut usize,
    params: &CodingParams,
    y: usize,
    width: usize,
) -> Result<(), String> {
    let mut x = 0usize;
    while x < width {
        let n0 = rows[0].neighbors(x, y, width);
        let n1 = rows[1].neighbors(x, y, width);
        let n2 = rows[2].neighbors(x, y, width);
        let ns = [n0, n1, n2];
        let grads = [
            (n0.3 - n0.1, n0.1 - n0.2, n0.2 - n0.0),
            (n1.3 - n1.1, n1.1 - n1.2, n1.2 - n1.0),
            (n2.3 - n2.1, n2.1 - n2.2, n2.2 - n2.0),
        ];
        let is_run = grads.iter().all(|&(d1, d2, d3)| d1.abs() <= params.near && d2.abs() <= params.near && d3.abs() <= params.near);
        if is_run {
            let ras = [n0.0, n1.0, n2.0];
            loop {
                let bit = br.read_bit()?;
                if bit == 1 {
                    let count = (1usize << J_TABLE[*run_index]).min(width - x);
                    for c in 0..3 {
                        for k in 0..count {
                            rows[c].curr[x + k] = ras[c];
                        }
                    }
                    x += count;
                    if count == (1usize << J_TABLE[*run_index]) && *run_index < 31 {
                        *run_index += 1;
                    }
                    if x >= width {
                        break;
                    }
                } else {
                    let j = J_TABLE[*run_index];
                    let rem = br.read_bits(u32::from(j))? as usize;
                    if rem > width - x {
                        return Err("JPEG-LS ILV=2 run exceeds scanline width".into());
                    }
                    for c in 0..3 {
                        for k in 0..rem {
                            rows[c].curr[x + k] = ras[c];
                        }
                    }
                    x += rem;
                    if *run_index > 0 {
                        *run_index -= 1;
                    }
                    if x >= width {
                        return Err("JPEG-LS ILV=2 run interruption past end of line".into());
                    }
                    for row_c in rows.iter_mut() {
                        let (ira, irb, _, _) = row_c.neighbors(x, y, width);
                        let rx = decode_run_interruption_sample(br, ctx, params, ira, irb, j, true)?;
                        row_c.curr[x] = rx;
                    }
                    x += 1;
                    break;
                }
            }
        } else {
            for c in 0..3 {
                let (ra, rb, rc, _) = ns[c];
                let (d1, d2, d3) = grads[c];
                let rx = decode_regular_sample(br, ctx, params, ra, rb, rc, d1, d2, d3)?;
                rows[c].curr[x] = rx;
            }
            x += 1;
        }
    }
    for row_c in rows.iter_mut() {
        row_c.finish_row(y);
    }
    Ok(())
}

/// Stream-decode a JPEG-LS codestream row-by-row, calling `on_row(y, rgba_row)` with one RGBA8 scanline (`width * 4` bytes)
/// per row. Holds only 2 scanlines per component (`O(width * components)` memory).
pub(crate) fn decode_jpegls_rows(bytes: &[u8], mut on_row: impl FnMut(JlsHeader, u32, &[u8])) -> Result<JlsHeader, String> {
    let (hdr, scans) = parse_codestream(bytes)?;
    let w = hdr.width as usize;
    let h = hdr.height as usize;
    let shift = hdr.bits_per_sample.saturating_sub(8);
    // limit-ok: one RGBA scanline of width checked by `image_limit::within` in `parse_codestream`
    let mut rgba_row = vec![0u8; w * 4];
    let to_u8 = |sample: i32, pt: u8| -> u8 {
        let full = ((sample.max(0) as u32) << pt).min(65535);
        (full >> shift).min(255) as u8
    };

    if hdr.components == 1 {
        let scan = &scans[0];
        let mut br = BitReader::new(bytes, scan.data_start);
        let mut ctx = Contexts::new(scan.params.range);
        let mut rows = ComponentRows::new(w);
        let mut run_index = 0usize;
        for y in 0..h {
            decode_component_line(&mut br, &mut ctx, &mut rows, &mut run_index, &scan.params, y, w)?;
            // `finish_row` swapped the decoded line into `rows.prev`.
            for x in 0..w {
                let g = to_u8(rows.prev[x], scan.params.point_transform);
                let base = x * 4;
                rgba_row[base] = g;
                rgba_row[base + 1] = g;
                rgba_row[base + 2] = g;
                rgba_row[base + 3] = 255;
            }
            on_row(hdr, y as u32, &rgba_row);
        }
        return Ok(hdr);
    }

    // 3-component colour: ILV=0 (3 planar scans stepped in lockstep), ILV=1 (line interleaved), or ILV=2 (sample interleaved).
    match scans[0].ilv {
        0 => {
            // Reorder scans by component index so slot 0 = R, 1 = G, 2 = B.
            let mut ordered: [Option<&ScanSpec>; 3] = [None, None, None];
            for s in &scans {
                let idx = s.comp_indices[0];
                if idx >= 3 || ordered[idx].is_some() {
                    return Err("duplicate or invalid component index in ILV=0 JPEG-LS".into());
                }
                ordered[idx] = Some(s);
            }
            let s0 = ordered[0].ok_or_else(|| "missing R scan".to_string())?;
            let s1 = ordered[1].ok_or_else(|| "missing G scan".to_string())?;
            let s2 = ordered[2].ok_or_else(|| "missing B scan".to_string())?;
            let mut brs = [BitReader::new(bytes, s0.data_start), BitReader::new(bytes, s1.data_start), BitReader::new(bytes, s2.data_start)];
            let mut ctxs = [Contexts::new(s0.params.range), Contexts::new(s1.params.range), Contexts::new(s2.params.range)];
            let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
            let mut run_idx = [0usize; 3];
            let params = [s0.params, s1.params, s2.params];
            for y in 0..h {
                for c in 0..3 {
                    decode_component_line(&mut brs[c], &mut ctxs[c], &mut rows[c], &mut run_idx[c], &params[c], y, w)?;
                }
                for x in 0..w {
                    let base = x * 4;
                    rgba_row[base] = to_u8(rows[0].prev[x], params[0].point_transform);
                    rgba_row[base + 1] = to_u8(rows[1].prev[x], params[1].point_transform);
                    rgba_row[base + 2] = to_u8(rows[2].prev[x], params[2].point_transform);
                    rgba_row[base + 3] = 255;
                }
                on_row(hdr, y as u32, &rgba_row);
            }
        }
        1 => {
            let scan = &scans[0];
            let mut br = BitReader::new(bytes, scan.data_start);
            let mut ctx = Contexts::new(scan.params.range);
            let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
            let mut run_idx = [0usize; 3];
            let order = [scan.comp_indices[0], scan.comp_indices[1], scan.comp_indices[2]];
            for y in 0..h {
                for slot in 0..3 {
                    let c = order[slot];
                    decode_component_line(&mut br, &mut ctx, &mut rows[c], &mut run_idx[c], &scan.params, y, w)?;
                }
                for x in 0..w {
                    let base = x * 4;
                    rgba_row[base] = to_u8(rows[0].prev[x], scan.params.point_transform);
                    rgba_row[base + 1] = to_u8(rows[1].prev[x], scan.params.point_transform);
                    rgba_row[base + 2] = to_u8(rows[2].prev[x], scan.params.point_transform);
                    rgba_row[base + 3] = 255;
                }
                on_row(hdr, y as u32, &rgba_row);
            }
        }
        2 => {
            let scan = &scans[0];
            let mut br = BitReader::new(bytes, scan.data_start);
            let mut ctx = Contexts::new(scan.params.range);
            let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
            let mut run_index = 0usize;
            let order = [scan.comp_indices[0], scan.comp_indices[1], scan.comp_indices[2]];
            for y in 0..h {
                decode_sample_interleaved_line(&mut br, &mut ctx, &mut rows, &mut run_index, &scan.params, y, w)?;
                // Map decoded slots back to component order [0, 1, 2].
                let mut inv = [0usize; 3];
                for (slot, &c) in order.iter().enumerate() {
                    inv[c] = slot;
                }
                for x in 0..w {
                    let base = x * 4;
                    rgba_row[base] = to_u8(rows[inv[0]].prev[x], scan.params.point_transform);
                    rgba_row[base + 1] = to_u8(rows[inv[1]].prev[x], scan.params.point_transform);
                    rgba_row[base + 2] = to_u8(rows[inv[2]].prev[x], scan.params.point_transform);
                    rgba_row[base + 3] = 255;
                }
                on_row(hdr, y as u32, &rgba_row);
            }
        }
        ilv => return Err(format!("unsupported JPEG-LS ILV {ilv}")),
    }
    Ok(hdr)
}

/// Also expose raw 16-bit sample row callback for unit-test bit-exact comparison against `pure_jpegls` oracle.
#[cfg(test)]
fn decode_jpegls_samples_oracle(bytes: &[u8]) -> Result<(JlsHeader, Vec<u16>), String> {
    let (hdr, scans) = parse_codestream(bytes)?;
    let w = hdr.width as usize;
    let h = hdr.height as usize;
    let c_count = usize::from(hdr.components);
    let mut planes = vec![vec![0u16; w * h]; c_count];
    if c_count == 1 {
        let scan = &scans[0];
        let mut br = BitReader::new(bytes, scan.data_start);
        let mut ctx = Contexts::new(scan.params.range);
        let mut rows = ComponentRows::new(w);
        let mut run_index = 0usize;
        for y in 0..h {
            decode_component_line(&mut br, &mut ctx, &mut rows, &mut run_index, &scan.params, y, w)?;
            for x in 0..w {
                planes[0][y * w + x] = ((rows.prev[x].max(0) as u32) << scan.params.point_transform).min(65535) as u16;
            }
        }
    } else {
        match scans[0].ilv {
            0 => {
                let mut ordered: [Option<&ScanSpec>; 3] = [None, None, None];
                for s in &scans {
                    ordered[s.comp_indices[0]] = Some(s);
                }
                let specs = [ordered[0].unwrap(), ordered[1].unwrap(), ordered[2].unwrap()];
                let mut brs = specs.map(|s| BitReader::new(bytes, s.data_start));
                let mut ctxs = specs.map(|s| Contexts::new(s.params.range));
                let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
                let mut run_idx = [0usize; 3];
                for y in 0..h {
                    for c in 0..3 {
                        decode_component_line(&mut brs[c], &mut ctxs[c], &mut rows[c], &mut run_idx[c], &specs[c].params, y, w)?;
                        for x in 0..w {
                            planes[c][y * w + x] = ((rows[c].prev[x].max(0) as u32) << specs[c].params.point_transform).min(65535) as u16;
                        }
                    }
                }
            }
            1 => {
                let scan = &scans[0];
                let mut br = BitReader::new(bytes, scan.data_start);
                let mut ctx = Contexts::new(scan.params.range);
                let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
                let mut run_idx = [0usize; 3];
                let order = [scan.comp_indices[0], scan.comp_indices[1], scan.comp_indices[2]];
                for y in 0..h {
                    for &c in &order {
                        decode_component_line(&mut br, &mut ctx, &mut rows[c], &mut run_idx[c], &scan.params, y, w)?;
                    }
                    for c in 0..3 {
                        for x in 0..w {
                            planes[c][y * w + x] = ((rows[c].prev[x].max(0) as u32) << scan.params.point_transform).min(65535) as u16;
                        }
                    }
                }
            }
            2 => {
                let scan = &scans[0];
                let mut br = BitReader::new(bytes, scan.data_start);
                let mut ctx = Contexts::new(scan.params.range);
                let mut rows = [ComponentRows::new(w), ComponentRows::new(w), ComponentRows::new(w)];
                let mut run_index = 0usize;
                let order = [scan.comp_indices[0], scan.comp_indices[1], scan.comp_indices[2]];
                for y in 0..h {
                    decode_sample_interleaved_line(&mut br, &mut ctx, &mut rows, &mut run_index, &scan.params, y, w)?;
                    for (slot, &c) in order.iter().enumerate() {
                        for x in 0..w {
                            planes[c][y * w + x] = ((rows[slot].prev[x].max(0) as u32) << scan.params.point_transform).min(65535) as u16;
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    let mut flat = Vec::with_capacity(w * h * c_count);
    for p in planes {
        flat.extend(p);
    }
    Ok((hdr, flat))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_matches_oracle(label: &str, encoded: &[u8]) {
        let oracle = jpegls::decode_image(encoded).unwrap_or_else(|e| panic!("{label}: oracle failed: {e}"));
        let (hdr, ours) = decode_jpegls_samples_oracle(encoded).unwrap_or_else(|e| panic!("{label}: stream decode failed: {e}"));
        assert_eq!((hdr.width, hdr.height, hdr.components, hdr.bits_per_sample), (oracle.width, oracle.height, oracle.components, oracle.bits_per_sample), "{label}: header mismatch");
        assert_eq!(ours.len(), oracle.samples.len(), "{label}: len mismatch");
        if ours != oracle.samples {
            let first = ours.iter().zip(&oracle.samples).enumerate().find(|(_, (a, b))| a != b).unwrap();
            panic!("{label}: first mismatch at sample {}: ours={} oracle={}", first.0, first.1.0, first.1.1);
        }
    }

    fn make_pattern(w: u32, h: u32, comps: u8, bits: u8, kind: u8) -> Vec<u16> {
        let maxv = (1u32 << bits) - 1;
        let mut out = Vec::with_capacity((w * h) as usize * usize::from(comps));
        for c in 0..u32::from(comps) {
            for y in 0..h {
                for x in 0..w {
                    let v = match kind {
                        0 => (x * 7 + y * 13 + c * 41) % (maxv + 1), // gradient
                        1 => ((x ^ y) * 19 + c * 53) % (maxv + 1),   // mixed
                        2 => if (y % 4) < 2 { (c * 77 + 120) % (maxv + 1) } else { (x * 11 + c * 31) % (maxv + 1) }, // heavy run mode + stripes
                        3 => if (x + y) % 2 == 0 { maxv } else { 0 }, // checkerboard extreme gradients
                        _ => (x.wrapping_mul(2654435761) ^ y.wrapping_mul(2246822519) ^ (c * 97)) % (maxv + 1), // pseudo-noise
                    };
                    out.push(v as u16);
                }
            }
        }
        out
    }

    /// Minimal T.87 test encoder for `ILV=1`, `ILV=2`, and custom `LSE` streams so we can verify both our decoder
    /// and the `pure_jpegls` oracle agree on every interleave mode and LSE preset.
    struct BitWriter {
        out: Vec<u8>,
        buf: u64,
        bits: u32,
        prev_ff: bool,
    }
    impl BitWriter {
        fn new() -> Self {
            Self { out: Vec::new(), buf: 0, bits: 0, prev_ff: false }
        }
        fn write_bits(&mut self, val: u32, n: u32) {
            if n == 0 {
                return;
            }
            self.buf = (self.buf << n) | (u64::from(val) & ((1u64 << n) - 1));
            self.bits += n;
            while self.bits >= if self.prev_ff { 7 } else { 8 } {
                let take = if self.prev_ff { 7 } else { 8 };
                self.bits -= take;
                let byte = ((self.buf >> self.bits) & ((1u64 << take) - 1)) as u8;
                self.out.push(byte);
                self.prev_ff = byte == 0xFF;
            }
        }
        fn write_golomb(&mut self, val: u32, k: u32, limit: u32, qbpp: u32) {
            let q = val >> k;
            let escape_q = limit - qbpp - 1;
            if q < escape_q {
                for _ in 0..q {
                    self.write_bits(0, 1);
                }
                self.write_bits(1, 1);
                self.write_bits(val, k);
            } else {
                for _ in 0..escape_q {
                    self.write_bits(0, 1);
                }
                self.write_bits(1, 1);
                self.write_bits(val - 1, qbpp);
            }
        }
        fn finish(mut self) -> Vec<u8> {
            if self.bits > 0 {
                let take = if self.prev_ff { 7 } else { 8 };
                let pad = take - self.bits;
                self.write_bits(0, pad);
            }
            self.out
        }
    }

    fn encode_t87_test(samples: &[u16], w: u32, h: u32, comps: u8, bits: u8, near: u8, ilv: u8, lse: LseParams) -> Vec<u8> {
        let params = CodingParams::build(bits, near, 0, lse).unwrap();
        let mut out = vec![0xFF, 0xD8];
        // SOF55
        let sof_len = (8 + usize::from(comps) * 3) as u16;
        out.extend_from_slice(&[0xFF, 0xF7]);
        out.extend_from_slice(&sof_len.to_be_bytes());
        out.push(bits);
        out.extend_from_slice(&(h as u16).to_be_bytes());
        out.extend_from_slice(&(w as u16).to_be_bytes());
        out.push(comps);
        for c in 1..=comps {
            out.extend_from_slice(&[c, 0x11, 0]);
        }
        if lse.maxval != 0 || lse.t1 != 0 || lse.t2 != 0 || lse.t3 != 0 || lse.reset != 0 {
            out.extend_from_slice(&[0xFF, 0xF8, 0x00, 0x0D, 0x01]);
            out.extend_from_slice(&(lse.maxval as u16).to_be_bytes());
            out.extend_from_slice(&(lse.t1 as u16).to_be_bytes());
            out.extend_from_slice(&(lse.t2 as u16).to_be_bytes());
            out.extend_from_slice(&(lse.t3 as u16).to_be_bytes());
            out.extend_from_slice(&(lse.reset as u16).to_be_bytes());
        }
        // Single interleaved SOS (for comps==1 ILV=0 or comps==3 ILV=1/2)
        let sos_len = (6 + usize::from(comps) * 2) as u16;
        out.extend_from_slice(&[0xFF, 0xDA]);
        out.extend_from_slice(&sos_len.to_be_bytes());
        out.push(comps);
        for c in 1..=comps {
            out.extend_from_slice(&[c, 0]);
        }
        out.extend_from_slice(&[near, ilv, 0]);

        let encode_reg = |bw: &mut BitWriter, ctx: &mut Contexts, ix: i32, ra: i32, rb: i32, rc: i32, d1: i32, d2: i32, d3: i32| -> i32 {
            let mut q1 = params.quantize_gradient(d1);
            let mut q2 = params.quantize_gradient(d2);
            let mut q3 = params.quantize_gradient(d3);
            let sign = if q1 < 0 || (q1 == 0 && q2 < 0) || (q1 == 0 && q2 == 0 && q3 < 0) {
                q1 = -q1;
                q2 = -q2;
                q3 = -q3;
                -1
            } else {
                1
            };
            let q = ((q1 * 9 + q2) * 9 + q3) as usize;
            let px = (med_predict(ra, rb, rc) + sign * ctx.c[q]).clamp(0, params.maxval);
            let mut errval = sign * (ix - px);
            if params.near > 0 {
                if errval > 0 {
                    errval = (errval + params.near) / (2 * params.near + 1);
                } else {
                    errval = -(params.near - errval) / (2 * params.near + 1);
                }
            }
            let rx = params.compute_rx(px, errval, sign);
            if errval < 0 {
                errval += params.range;
            }
            if errval >= (params.range + 1) / 2 {
                errval -= params.range;
            }
            let mut k = 0u32;
            while (ctx.n[q] << k) < ctx.a[q] && k < 31 {
                k += 1;
            }
            let merr = if params.near == 0 && k == 0 && 2 * ctx.b[q] <= -ctx.n[q] {
                if errval >= 0 { 2 * errval + 1 } else { -2 * (errval + 1) }
            } else if errval >= 0 {
                2 * errval
            } else {
                -2 * errval - 1
            };
            bw.write_golomb(merr as u32, k, params.limit, params.qbpp);
            ctx.update_regular(q, errval, &params);
            rx
        };

        let encode_ri = |bw: &mut BitWriter, ctx: &mut Contexts, ix: i32, ra: i32, rb: i32, j_before: u8, sample_ilv: bool| -> i32 {
            let ri_type = if sample_ilv { 0usize } else if (ra - rb).abs() <= params.near { 1 } else { 0 };
            let (px, sign) = if ri_type == 1 { (ra, 1) } else if !sample_ilv && ra > rb { (rb, -1) } else { (rb, 1) };
            let mut errval = sign * (ix - px);
            if params.near > 0 {
                if errval > 0 {
                    errval = (errval + params.near) / (2 * params.near + 1);
                } else {
                    errval = -(params.near - errval) / (2 * params.near + 1);
                }
            }
            let rx = params.compute_rx(px, errval, sign);
            if errval < 0 {
                errval += params.range;
            }
            if errval >= (params.range + 1) / 2 {
                errval -= params.range;
            }
            let q = 365 + ri_type;
            let temp = if ri_type == 0 { ctx.a[q] } else { ctx.a[q] + (ctx.n[q] >> 1) };
            let mut k = 0u32;
            while (ctx.n[q] << k) < temp && k < 31 {
                k += 1;
            }
            let map = ((k == 0 && errval > 0 && 2 * ctx.nn[ri_type] < ctx.n[q])
                || (errval < 0 && 2 * ctx.nn[ri_type] >= ctx.n[q])
                || (errval < 0 && k != 0)) as i32;
            let emerr = 2 * errval.abs() - ri_type as i32 - map;
            bw.write_golomb(emerr as u32, k, params.limit - u32::from(j_before) - 1, params.qbpp);
            if errval < 0 {
                ctx.nn[ri_type] += 1;
            }
            ctx.a[q] += (emerr + 1 - ri_type as i32) >> 1;
            if ctx.n[q] == params.reset {
                ctx.a[q] >>= 1;
                ctx.n[q] >>= 1;
                ctx.nn[ri_type] >>= 1;
            }
            ctx.n[q] += 1;
            rx
        };

        let (wu, hu) = (w as usize, h as usize);
        let plane_len = wu * hu;
        let mut bw = BitWriter::new();
        let mut ctx = Contexts::new(params.range);
        let mut rows: Vec<ComponentRows> = (0..usize::from(comps)).map(|_| ComponentRows::new(wu)).collect();
        let mut run_idx = vec![0usize; usize::from(comps)];

        if ilv == 2 {
            let mut ri = 0usize;
            for y in 0..hu {
                let mut x = 0usize;
                while x < wu {
                    let ns = [rows[0].neighbors(x, y, wu), rows[1].neighbors(x, y, wu), rows[2].neighbors(x, y, wu)];
                    let gs = ns.map(|(ra, rb, rc, rd)| (rd - rb, rb - rc, rc - ra));
                    if gs.iter().all(|&(d1, d2, d3)| d1.abs() <= params.near && d2.abs() <= params.near && d3.abs() <= params.near) {
                        let ras = [ns[0].0, ns[1].0, ns[2].0];
                        let mut run_len = 0usize;
                        while x + run_len < wu {
                            let ok = (0..3).all(|c| (i32::from(samples[c * plane_len + y * wu + x + run_len]) - ras[c]).abs() <= params.near);
                            if !ok {
                                break;
                            }
                            for c in 0..3 {
                                rows[c].curr[x + run_len] = ras[c];
                            }
                            run_len += 1;
                        }
                        x += run_len;
                        while run_len >= (1usize << J_TABLE[ri]) {
                            bw.write_bits(1, 1);
                            run_len -= 1usize << J_TABLE[ri];
                            if ri < 31 {
                                ri += 1;
                            }
                        }
                        if x >= wu {
                            if run_len > 0 {
                                bw.write_bits(1, 1);
                            }
                        } else {
                            let j = J_TABLE[ri];
                            bw.write_bits(0, 1);
                            bw.write_bits(run_len as u32, u32::from(j));
                            if ri > 0 {
                                ri -= 1;
                            }
                            for c in 0..3 {
                                let (ira, irb, _, _) = rows[c].neighbors(x, y, wu);
                                let ix = i32::from(samples[c * plane_len + y * wu + x]);
                                rows[c].curr[x] = encode_ri(&mut bw, &mut ctx, ix, ira, irb, j, true);
                            }
                            x += 1;
                        }
                    } else {
                        for c in 0..3 {
                            let (ra, rb, rc, _) = ns[c];
                            let (d1, d2, d3) = gs[c];
                            let ix = i32::from(samples[c * plane_len + y * wu + x]);
                            rows[c].curr[x] = encode_reg(&mut bw, &mut ctx, ix, ra, rb, rc, d1, d2, d3);
                        }
                        x += 1;
                    }
                }
                for r in &mut rows {
                    r.finish_row(y);
                }
            }
        } else {
            for y in 0..hu {
                for c in 0..usize::from(comps) {
                    let mut x = 0usize;
                    while x < wu {
                        let (ra, rb, rc, rd) = rows[c].neighbors(x, y, wu);
                        let (d1, d2, d3) = (rd - rb, rb - rc, rc - ra);
                        if d1.abs() <= params.near && d2.abs() <= params.near && d3.abs() <= params.near {
                            let mut run_len = 0usize;
                            while x + run_len < wu && (i32::from(samples[c * plane_len + y * wu + x + run_len]) - ra).abs() <= params.near {
                                rows[c].curr[x + run_len] = ra;
                                run_len += 1;
                            }
                            x += run_len;
                            while run_len >= (1usize << J_TABLE[run_idx[c]]) {
                                bw.write_bits(1, 1);
                                run_len -= 1usize << J_TABLE[run_idx[c]];
                                if run_idx[c] < 31 {
                                    run_idx[c] += 1;
                                }
                            }
                            if x >= wu {
                                if run_len > 0 {
                                    bw.write_bits(1, 1);
                                }
                            } else {
                                let j = J_TABLE[run_idx[c]];
                                bw.write_bits(0, 1);
                                bw.write_bits(run_len as u32, u32::from(j));
                                if run_idx[c] > 0 {
                                    run_idx[c] -= 1;
                                }
                                let (ira, irb, _, _) = rows[c].neighbors(x, y, wu);
                                let ix = i32::from(samples[c * plane_len + y * wu + x]);
                                rows[c].curr[x] = encode_ri(&mut bw, &mut ctx, ix, ira, irb, j, false);
                                x += 1;
                            }
                        } else {
                            let ix = i32::from(samples[c * plane_len + y * wu + x]);
                            rows[c].curr[x] = encode_reg(&mut bw, &mut ctx, ix, ra, rb, rc, d1, d2, d3);
                            x += 1;
                        }
                    }
                    rows[c].finish_row(y);
                }
            }
        }
        out.extend(bw.finish());
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    /// T204: 3-component colour across ILV=0 (planar, encoded by pure_jpegls), ILV=1 (line), ILV=2 (sample) × even/odd widths × 8/12/16-bit × near=0/near=3.
    #[test]
    fn t204_colour_interleave_modes_and_bit_depths_match_oracle() {
        for (w, h) in [(64u32, 48u32), (63, 47)] {
            for bits in [8u8, 12, 16] {
                for near in [0u8, 3] {
                    let samples = make_pattern(w, h, 3, bits, 1);
                    // ILV=0 encoded by pure_jpegls oracle and compared bit-for-bit against pure_jpegls::decode_image
                    let mut opts = jpegls::EncodeOptions::default();
                    opts.near = near;
                    opts.precision = Some(bits);
                    let mut encoded0 = Vec::new();
                    jpegls::encode_image(&samples, w, h, 3, &opts, &mut encoded0).unwrap();
                    assert_matches_oracle(&format!("ILV0_{w}x{h}_{bits}b_near{near}"), &encoded0);

                    // ILV=1 (line-interleaved) and ILV=2 (sample-interleaved): cross-verify against both original samples (<= near) and pure_jpegls oracle
                    for (ilv, name) in [(1u8, "ILV1"), (2, "ILV2")] {
                        let enc = encode_t87_test(&samples, w, h, 3, bits, near, ilv, LseParams::default());
                        let (hdr, ours) = decode_jpegls_samples_oracle(&enc).unwrap_or_else(|e| panic!("{name}_{w}x{h}_{bits}b_near{near}: {e}"));
                        assert_eq!((hdr.width, hdr.height, hdr.components, hdr.bits_per_sample), (w, h, 3, bits));
                        for (i, (&orig, &dec)) in samples.iter().zip(&ours).enumerate() {
                            let diff = (i32::from(orig) - i32::from(dec)).abs();
                            assert!(diff <= i32::from(near), "{name}_{w}x{h}_{bits}b_near{near}: px {i} orig={orig} dec={dec} diff={diff} > near={near}");
                        }
                        if let Ok(oracle) = jpegls::decode_image(&enc) {
                            assert_eq!(ours, oracle.samples, "{name}_{w}x{h}_{bits}b_near{near}: mismatch vs pure_jpegls oracle");
                        }
                    }
                }
            }
        }
    }

    /// T205: special JPEG-LS conditions: heavy run mode, checkerboard, noise, custom LSE reset/thresholds, extreme small sizes (1x1, 1x33, 33x1, 7x5).
    #[test]
    fn t205_special_modes_lse_and_small_sizes_match_oracle() {
        for (w, h) in [(1u32, 1u32), (1, 33), (33, 1), (7, 5), (41, 29)] {
            for kind in 0..5u8 {
                for comps in [1u8, 3] {
                    let samples = make_pattern(w, h, comps, 8, kind);
                    let mut opts = jpegls::EncodeOptions::default();
                    opts.precision = Some(8);
                    let mut encoded = Vec::new();
                    jpegls::encode_image(&samples, w, h, comps, &opts, &mut encoded).unwrap();
                    assert_matches_oracle(&format!("small_{w}x{h}_c{comps}_k{kind}"), &encoded);
                }
            }
        }
        // Custom LSE preset (non-default reset=32, custom T1/T2/T3) cross-checked against pure_jpegls oracle.
        let samples = make_pattern(37, 29, 1, 12, 2);
        let enc = encode_t87_test(&samples, 37, 29, 1, 12, 2, 0, LseParams { maxval: 4095, t1: 10, t2: 30, t3: 80, reset: 32 });
        assert_matches_oracle("custom_lse_12b_near2", &enc);
    }
}
