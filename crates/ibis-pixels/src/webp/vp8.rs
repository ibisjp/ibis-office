// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust RFC 6386 streaming VP8 (Lossy WebP Key-Frame) decoder (#369 Stage 2).
//!
//! Decodes intra-only VP8 key-frames in a 2-macroblock-row sliding window (32 luma rows + 16 chroma rows),
//! applying exact RFC 6386 intra prediction (from unfiltered previous-MB-row pixels), WHT/IDCT,
//! and normal/simple in-loop deblocking filters without ever allocating a full-frame YUV or RGBA buffer.

use super::vp8_tables::*;
use crate::Error;

// Intra 16x16 Y / 8x8 UV modes
const DC_PRED: u8 = 0;
const V_PRED: u8 = 1;
const H_PRED: u8 = 2;
const TM_PRED: u8 = 3;
const B_PRED: u8 = 4;

// Intra 4x4 subblock modes
const B_DC_PRED: u8 = 0;
const B_TM_PRED: u8 = 1;
const B_VE_PRED: u8 = 2;
const B_HE_PRED: u8 = 3;
const B_LD_PRED: u8 = 4;
const B_RD_PRED: u8 = 5;
const B_VR_PRED: u8 = 6;
const B_VL_PRED: u8 = 7;
const B_HD_PRED: u8 = 8;
const B_HU_PRED: u8 = 9;

const KF_YMODE_TREE: [i8; 8] = [-4, 2, 4, 6, -0, -1, -2, -3];
const UV_MODE_TREE: [i8; 6] = [-0, 2, -1, 4, -2, -3];
const BMODE_TREE: [i8; 18] = [-0, 2, -1, 4, -2, 6, 8, 12, -3, 10, -5, -6, -4, 14, -7, 16, -8, -9];
const COEFF_TREE: [i8; 22] = [-11, 2, -0, 4, -1, 6, 8, 12, -2, 10, -3, -4, 14, 16, -5, -6, 18, 20, -7, -8, -9, -10];
const SEG_TREE: [i8; 6] = [2, 4, -0, -1, -2, -3];

/// RFC 6386 §7 Boolean arithmetic decoder.
struct BoolDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    range: u32,
    value: u32,
    bit_count: i32,
    overflow_bytes: usize,
}

impl<'a> BoolDecoder<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Error> {
        if data.is_empty() {
            return Err(Error::Broken("empty VP8 boolean partition".into()));
        }
        let b0 = u32::from(data[0]);
        let b1 = if data.len() > 1 { u32::from(data[1]) } else { 0 };
        Ok(Self {
            data,
            pos: data.len().min(2),
            range: 255,
            value: (b0 << 8) | b1,
            bit_count: 8,
            overflow_bytes: 0,
        })
    }

    #[inline]
    fn read_bool(&mut self, prob: u8) -> bool {
        let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
        let big_split = split << 8;
        let bit = if self.value >= big_split {
            self.range -= split;
            self.value -= big_split;
            true
        } else {
            self.range = split;
            false
        };
        let shift = self.range.leading_zeros() - 24;
        self.range <<= shift;
        self.value <<= shift;
        self.bit_count -= shift as i32;
        if self.bit_count <= 0 {
            if self.pos < self.data.len() {
                self.value |= u32::from(self.data[self.pos]) << (-self.bit_count);
                self.pos += 1;
            } else {
                self.overflow_bytes += 1;
            }
            self.bit_count += 8;
        }
        bit
    }

    #[inline]
    fn read_flag(&mut self) -> bool {
        self.read_bool(128)
    }

    #[inline]
    fn read_literal(&mut self, bits: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..bits {
            v = (v << 1) | u32::from(self.read_flag());
        }
        v
    }

    #[inline]
    fn read_signed(&mut self, bits: u32) -> i32 {
        let mag = self.read_literal(bits) as i32;
        if self.read_flag() { -mag } else { mag }
    }

    #[inline]
    fn read_tree(&mut self, tree: &[i8], probs: &[u8]) -> u8 {
        let mut i = 0i8;
        loop {
            let prob = probs[(i as usize) >> 1];
            let next = tree[i as usize + usize::from(self.read_bool(prob))];
            if next <= 0 {
                return (-next) as u8;
            }
            i = next;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct SegmentQuant {
    y1_dc: i16,
    y1_ac: i16,
    y2_dc: i16,
    y2_ac: i16,
    uv_dc: i16,
    uv_ac: i16,
    lf_level: i32,
}

struct Vp8Header {
    width: u32,
    height: u32,
    mb_w: usize,
    mb_h: usize,
    seg_enabled: bool,
    update_mb_seg_map: bool,
    seg_probs: [u8; 3],
    filter_type: u8,
    sharpness: i32,
    lf_delta_enabled: bool,
    ref_lf_deltas: [i32; 4],
    mode_lf_deltas: [i32; 4],
    quants: [SegmentQuant; 4],
    mb_no_skip_coeff: bool,
    prob_skip_false: u8,
    coeff_probs: [[[[u8; 11]; 3]; 8]; 4],
}

fn clamp_q(v: i32) -> usize {
    v.clamp(0, 127) as usize
}

fn parse_vp8_header<'a>(chunk: &'a [u8]) -> Result<(Vp8Header, BoolDecoder<'a>, Vec<BoolDecoder<'a>>), Error> {
    if chunk.len() < 10 {
        return Err(Error::Broken("truncated VP8 frame header".into()));
    }
    let tag = u32::from(chunk[0]) | (u32::from(chunk[1]) << 8) | (u32::from(chunk[2]) << 16);
    if (tag & 1) != 0 {
        return Err(Error::Broken("VP8 frame is not a key frame".into()));
    }
    let part0_size = (tag >> 5) as usize;
    if chunk[3] != 0x9D || chunk[4] != 0x01 || chunk[5] != 0x2A {
        return Err(Error::Broken("invalid VP8 key-frame sync code".into()));
    }
    let raw_w = u16::from_le_bytes([chunk[6], chunk[7]]);
    let raw_h = u16::from_le_bytes([chunk[8], chunk[9]]);
    let width = u32::from(raw_w & 0x3FFF);
    let height = u32::from(raw_h & 0x3FFF);
    if !ibis_ooxml::image_limit::within(width, height) {
        return Err(Error::TooLarge);
    }
    if 10 + part0_size > chunk.len() || part0_size == 0 {
        return Err(Error::Broken("VP8 partition 0 exceeds chunk length".into()));
    }

    let mut bd = BoolDecoder::new(&chunk[10..10 + part0_size])?;
    let _color_space = bd.read_flag();
    let _clamping = bd.read_flag();

    // Segmentation (RFC 6386 §9.3)
    let seg_enabled = bd.read_flag();
    let mut update_mb_seg_map = false;
    let mut seg_abs = false;
    let mut seg_q = [0i32; 4];
    let mut seg_lf = [0i32; 4];
    let mut seg_probs = [255u8; 3];
    if seg_enabled {
        update_mb_seg_map = bd.read_flag();
        let update_seg_data = bd.read_flag();
        if update_seg_data {
            seg_abs = bd.read_flag();
            for q in &mut seg_q {
                if bd.read_flag() {
                    *q = bd.read_signed(7);
                }
            }
            for lf in &mut seg_lf {
                if bd.read_flag() {
                    *lf = bd.read_signed(6);
                }
            }
        }
        if update_mb_seg_map {
            for p in &mut seg_probs {
                if bd.read_flag() {
                    *p = bd.read_literal(8) as u8;
                }
            }
        }
    }

    // Loop filter parameters (RFC 6386 §9.4)
    let filter_type = u8::from(bd.read_flag());
    let base_lf = bd.read_literal(6) as i32;
    let sharpness = bd.read_literal(3) as i32;
    let lf_delta_enabled = bd.read_flag();
    let mut ref_lf_deltas = [0i32; 4];
    let mut mode_lf_deltas = [0i32; 4];
    if lf_delta_enabled && bd.read_flag() {
        for d in &mut ref_lf_deltas {
            if bd.read_flag() {
                *d = bd.read_signed(6);
            }
        }
        for d in &mut mode_lf_deltas {
            if bd.read_flag() {
                *d = bd.read_signed(6);
            }
        }
    }

    // Token partitions (RFC 6386 §9.5)
    let log2_parts = bd.read_literal(2);
    let num_parts = 1usize << log2_parts;
    let part_table_start = 10 + part0_size;
    let table_bytes = (num_parts - 1) * 3;
    if part_table_start + table_bytes > chunk.len() {
        return Err(Error::Broken("VP8 token partition size table truncated".into()));
    }
    let mut data_off = part_table_start + table_bytes;
    // limit-ok: RFC 6386 §9.5 log2_parts is 2 bits, so num_parts is at most 8
    let mut partitions = Vec::with_capacity(num_parts);
    for p in 0..num_parts {
        let end = if p + 1 < num_parts {
            let t = part_table_start + p * 3;
            let sz = usize::from(chunk[t]) | (usize::from(chunk[t + 1]) << 8) | (usize::from(chunk[t + 2]) << 16);
            data_off.checked_add(sz).filter(|&e| e <= chunk.len()).ok_or_else(|| Error::Broken("VP8 token partition out of bounds".into()))?
        } else {
            chunk.len()
        };
        partitions.push(BoolDecoder::new(&chunk[data_off..end])?);
        data_off = end;
    }

    // Quantization indices (RFC 6386 §9.6)
    let y_ac_qi = bd.read_literal(7) as i32;
    let y_dc_delta = if bd.read_flag() { bd.read_signed(4) } else { 0 };
    let y2_dc_delta = if bd.read_flag() { bd.read_signed(4) } else { 0 };
    let y2_ac_delta = if bd.read_flag() { bd.read_signed(4) } else { 0 };
    let uv_dc_delta = if bd.read_flag() { bd.read_signed(4) } else { 0 };
    let uv_ac_delta = if bd.read_flag() { bd.read_signed(4) } else { 0 };

    let mut quants = [SegmentQuant::default(); 4];
    for s in 0..4 {
        let base_q = if !seg_enabled {
            y_ac_qi
        } else if seg_abs {
            seg_q[s]
        } else {
            y_ac_qi + seg_q[s]
        };
        let lf = if !seg_enabled {
            base_lf
        } else if seg_abs {
            seg_lf[s]
        } else {
            base_lf + seg_lf[s]
        };
        quants[s] = SegmentQuant {
            y1_dc: DC_QLOOKUP[clamp_q(base_q + y_dc_delta)],
            y1_ac: AC_QLOOKUP[clamp_q(base_q)],
            y2_dc: DC_QLOOKUP[clamp_q(base_q + y2_dc_delta)].saturating_mul(2),
            y2_ac: ((i32::from(AC_QLOOKUP[clamp_q(base_q + y2_ac_delta)]) * 155) / 100).max(8) as i16,
            uv_dc: DC_QLOOKUP[clamp_q(base_q + uv_dc_delta)].min(132),
            uv_ac: AC_QLOOKUP[clamp_q(base_q + uv_ac_delta)],
            lf_level: lf.clamp(0, 63),
        };
    }

    let _refresh_entropy = bd.read_flag();

    // Token probability updates (RFC 6386 §13.4)
    let mut coeff_probs = DEFAULT_COEFF_PROBS;
    for i in 0..4 {
        for j in 0..8 {
            for k in 0..3 {
                for t in 0..11 {
                    if bd.read_bool(COEFF_UPDATE_PROBS[i][j][k][t]) {
                        coeff_probs[i][j][k][t] = bd.read_literal(8) as u8;
                    }
                }
            }
        }
    }

    let mb_no_skip_coeff = bd.read_flag();
    let prob_skip_false = if mb_no_skip_coeff { bd.read_literal(8) as u8 } else { 0 };

    let hdr = Vp8Header {
        width,
        height,
        mb_w: (width as usize).div_ceil(16),
        mb_h: (height as usize).div_ceil(16),
        seg_enabled,
        update_mb_seg_map,
        seg_probs,
        filter_type,
        sharpness,
        lf_delta_enabled,
        ref_lf_deltas,
        mode_lf_deltas,
        quants,
        mb_no_skip_coeff,
        prob_skip_false,
        coeff_probs,
    };
    Ok((hdr, bd, partitions))
}

#[inline]
fn decode_extra_cat(bd: &mut BoolDecoder<'_>, probs: &[u8], base: i32) -> i32 {
    let mut v = 0i32;
    for &p in probs {
        v = (v << 1) | i32::from(bd.read_bool(p));
    }
    base + v
}

/// Decode one 4x4 transform block (RFC 6386 §13.3); returns true if any coefficient was non-zero.
fn decode_block(
    bd: &mut BoolDecoder<'_>,
    probs: &[[[u8; 11]; 3]; 8],
    start_idx: usize,
    initial_ctx: usize,
    dc_q: i16,
    ac_q: i16,
    out: &mut [i32; 16],
) -> bool {
    let mut ctx = initial_ctx;
    let mut idx = start_idx;
    let mut skip_eob = false;
    let mut has_nz = false;

    while idx < 16 {
        let band = COEFF_BANDS[idx];
        let p = &probs[band][ctx];
        let mut node: i8 = if skip_eob { 2 } else { 0 };
        let tok = loop {
            let prob = p[(node as usize) >> 1];
            let next = COEFF_TREE[node as usize + usize::from(bd.read_bool(prob))];
            if next <= 0 {
                break (-next) as u8;
            }
            node = next;
        };
        if tok == 11 {
            // EOB
            break;
        }
        if tok == 0 {
            ctx = 0;
            skip_eob = true;
            idx += 1;
            continue;
        }
        skip_eob = false;
        let mag = match tok {
            1..=4 => i32::from(tok),
            5 => decode_extra_cat(bd, CAT1_PROBS, 5),
            6 => decode_extra_cat(bd, CAT2_PROBS, 7),
            7 => decode_extra_cat(bd, CAT3_PROBS, 11),
            8 => decode_extra_cat(bd, CAT4_PROBS, 19),
            9 => decode_extra_cat(bd, CAT5_PROBS, 35),
            _ => decode_extra_cat(bd, CAT6_PROBS, 67),
        };
        let signed = if bd.read_flag() { -mag } else { mag };
        let q = if idx == 0 { i32::from(dc_q) } else { i32::from(ac_q) };
        out[ZIGZAG[idx]] = signed * q;
        has_nz = true;
        ctx = if mag == 1 { 1 } else { 2 };
        idx += 1;
    }
    has_nz
}

/// RFC 6386 §14.4 4x4 Inverse Walsh-Hadamard Transform (for Y2 DC block).
fn iwht4x4(input: &[i32; 16]) -> [i32; 16] {
    let mut tmp = [0i32; 16];
    for c in 0..4 {
        let a = input[c] + input[12 + c];
        let b = input[4 + c] + input[8 + c];
        let cc = input[4 + c] - input[8 + c];
        let d = input[c] - input[12 + c];
        tmp[c] = a + b;
        tmp[4 + c] = cc + d;
        tmp[8 + c] = a - b;
        tmp[12 + c] = d - cc;
    }
    let mut out = [0i32; 16];
    for r in 0..4 {
        let off = r * 4;
        let a = tmp[off] + tmp[off + 3];
        let b = tmp[off + 1] + tmp[off + 2];
        let cc = tmp[off + 1] - tmp[off + 2];
        let d = tmp[off] - tmp[off + 3];
        out[off] = (a + b + 3) >> 3;
        out[off + 1] = (cc + d + 3) >> 3;
        out[off + 2] = (a - b + 3) >> 3;
        out[off + 3] = (d - cc + 3) >> 3;
    }
    out
}

/// RFC 6386 §14.3 4x4 Inverse DCT added onto a 4x4 prediction block inside `plane` with `stride`.
fn idct4x4_add(coeffs: &[i32; 16], plane: &mut [u8], base: usize, stride: usize) {
    #[inline]
    fn mul_c1(x: i32) -> i32 {
        x + ((x * 20091) >> 16)
    }
    #[inline]
    fn mul_c2(x: i32) -> i32 {
        (x * 35468) >> 16
    }

    let mut tmp = [0i32; 16];
    for c in 0..4 {
        let a = coeffs[c] + coeffs[8 + c];
        let b = coeffs[c] - coeffs[8 + c];
        let t1 = mul_c2(coeffs[4 + c]) - mul_c1(coeffs[12 + c]);
        let t2 = mul_c1(coeffs[4 + c]) + mul_c2(coeffs[12 + c]);
        tmp[c] = a + t2;
        tmp[4 + c] = b + t1;
        tmp[8 + c] = b - t1;
        tmp[12 + c] = a - t2;
    }
    for r in 0..4 {
        let off = r * 4;
        let a = tmp[off] + tmp[off + 2];
        let b = tmp[off] - tmp[off + 2];
        let t1 = mul_c2(tmp[off + 1]) - mul_c1(tmp[off + 3]);
        let t2 = mul_c1(tmp[off + 1]) + mul_c2(tmp[off + 3]);
        let row_off = base + r * stride;
        let vals = [(a + t2 + 4) >> 3, (b + t1 + 4) >> 3, (b - t1 + 4) >> 3, (a - t2 + 4) >> 3];
        for c in 0..4 {
            plane[row_off + c] = (i32::from(plane[row_off + c]) + vals[c]).clamp(0, 255) as u8;
        }
    }
}

/// Intra prediction for 16x16 luma or 8x8 chroma (`N = 16` or `8`, RFC 6386 §12.2).
fn predict_nxn(mode: u8, n: usize, plane: &mut [u8], stride: usize, mbx: usize, mby: usize, top_unfiltered: &[u8]) {
    let x0 = mbx * n;
    let has_top = mby > 0;
    let has_left = mbx > 0;

    match mode {
        DC_PRED => {
            let val = if !has_top && !has_left {
                128u8
            } else {
                let mut sum = 0u32;
                let mut shift = if n == 16 { 4u32 } else { 3u32 };
                if has_top {
                    for x in 0..n {
                        sum += u32::from(top_unfiltered[x0 + x]);
                    }
                }
                if has_left {
                    for y in 0..n {
                        sum += u32::from(plane[y * stride + x0 - 1]);
                    }
                }
                if has_top && has_left {
                    shift += 1;
                }
                ((sum + (1 << (shift - 1))) >> shift) as u8
            };
            for y in 0..n {
                plane[y * stride + x0..y * stride + x0 + n].fill(val);
            }
        }
        V_PRED => {
            for y in 0..n {
                if has_top {
                    plane[y * stride + x0..y * stride + x0 + n].copy_from_slice(&top_unfiltered[x0..x0 + n]);
                } else {
                    plane[y * stride + x0..y * stride + x0 + n].fill(127);
                }
            }
        }
        H_PRED => {
            for y in 0..n {
                let lv = if has_left { plane[y * stride + x0 - 1] } else { 129 };
                plane[y * stride + x0..y * stride + x0 + n].fill(lv);
            }
        }
        TM_PRED => {
            let tl = if has_top && has_left {
                i32::from(top_unfiltered[x0 - 1])
            } else if has_top {
                129
            } else {
                127
            };
            for y in 0..n {
                let lv = if has_left { i32::from(plane[y * stride + x0 - 1]) } else { 129 };
                for x in 0..n {
                    let tv = if has_top { i32::from(top_unfiltered[x0 + x]) } else { 127 };
                    plane[y * stride + x0 + x] = (lv + tv - tl).clamp(0, 255) as u8;
                }
            }
        }
        _ => {}
    }
}

/// Intra 4x4 subblock prediction (RFC 6386 §12.3, all 10 `B_*_PRED` modes).
fn predict_b4x4(mode: u8, plane: &mut [u8], stride: usize, mbx: usize, mby: usize, bx: usize, by: usize, top_unfiltered: &[u8]) {
    let x = mbx * 16 + bx * 4;
    let y = by * 4;
    let mut a = [127u8; 8]; // A[0..4] = top, A[4..8] = top-right (E)
    let mut l = [129u8; 4]; // L[0..4] = left
    let p: u8; // top-left

    if by == 0 {
        if mby > 0 {
            a[0..4].copy_from_slice(&top_unfiltered[x..x + 4]);
            for k in 0..4 {
                a[4 + k] = top_unfiltered[(x + 4 + k).min(top_unfiltered.len() - 1)];
            }
            p = if x > 0 { top_unfiltered[x - 1] } else { 129 };
        } else {
            p = 127;
        }
    } else {
        let top_row = (y - 1) * stride;
        a[0..4].copy_from_slice(&plane[top_row + x..top_row + x + 4]);
        if bx < 3 {
            a[4..8].copy_from_slice(&plane[top_row + x + 4..top_row + x + 8]);
        } else if mby > 0 {
            // RFC 6386 §12.3: rightmost subblock column takes E from macroblock's top row.
            let mb_right = mbx * 16 + 16;
            for k in 0..4 {
                a[4 + k] = top_unfiltered[(mb_right + k).min(top_unfiltered.len() - 1)];
            }
        }
        p = if x > 0 { plane[top_row + x - 1] } else { 129 };
    }

    if x > 0 {
        for r in 0..4 {
            l[r] = plane[(y + r) * stride + x - 1];
        }
    }

    #[inline]
    fn avg2(x: u8, y: u8) -> u8 {
        ((u16::from(x) + u16::from(y) + 1) >> 1) as u8
    }
    #[inline]
    fn avg3(x: u8, y: u8, z: u8) -> u8 {
        ((u16::from(x) + 2 * u16::from(y) + u16::from(z) + 2) >> 2) as u8
    }

    let mut dst = [[0u8; 4]; 4];
    match mode {
        B_DC_PRED => {
            let sum: u32 = a[0..4].iter().chain(l.iter()).map(|&v| u32::from(v)).sum();
            let v = ((sum + 4) >> 3) as u8;
            dst = [[v; 4]; 4];
        }
        B_TM_PRED => {
            let pv = i32::from(p);
            for r in 0..4 {
                for c in 0..4 {
                    dst[r][c] = (i32::from(l[r]) + i32::from(a[c]) - pv).clamp(0, 255) as u8;
                }
            }
        }
        B_VE_PRED => {
            let row = [avg3(p, a[0], a[1]), avg3(a[0], a[1], a[2]), avg3(a[1], a[2], a[3]), avg3(a[2], a[3], a[4])];
            dst = [row; 4];
        }
        B_HE_PRED => {
            let col = [avg3(p, l[0], l[1]), avg3(l[0], l[1], l[2]), avg3(l[1], l[2], l[3]), avg3(l[2], l[3], l[3])];
            for r in 0..4 {
                dst[r] = [col[r]; 4];
            }
        }
        B_LD_PRED => {
            let d = [
                avg3(a[0], a[1], a[2]),
                avg3(a[1], a[2], a[3]),
                avg3(a[2], a[3], a[4]),
                avg3(a[3], a[4], a[5]),
                avg3(a[4], a[5], a[6]),
                avg3(a[5], a[6], a[7]),
                avg3(a[6], a[7], a[7]),
            ];
            for r in 0..4 {
                for c in 0..4 {
                    dst[r][c] = d[r + c];
                }
            }
        }
        B_RD_PRED => {
            let e = [l[3], l[2], l[1], l[0], p, a[0], a[1], a[2], a[3]];
            let d = [
                avg3(e[0], e[1], e[2]),
                avg3(e[1], e[2], e[3]),
                avg3(e[2], e[3], e[4]),
                avg3(e[3], e[4], e[5]),
                avg3(e[4], e[5], e[6]),
                avg3(e[5], e[6], e[7]),
                avg3(e[6], e[7], e[8]),
            ];
            for r in 0..4 {
                for c in 0..4 {
                    dst[r][c] = d[3 + c - r];
                }
            }
        }
        B_VR_PRED => {
            let e = [l[3], l[2], l[1], l[0], p, a[0], a[1], a[2], a[3]];
            dst[0] = [avg2(e[4], e[5]), avg2(e[5], e[6]), avg2(e[6], e[7]), avg2(e[7], e[8])];
            dst[1] = [avg3(e[3], e[4], e[5]), avg3(e[4], e[5], e[6]), avg3(e[5], e[6], e[7]), avg3(e[6], e[7], e[8])];
            dst[2] = [avg3(e[2], e[3], e[4]), dst[0][0], dst[0][1], dst[0][2]];
            dst[3] = [avg3(e[1], e[2], e[3]), dst[1][0], dst[1][1], dst[1][2]];
        }
        B_VL_PRED => {
            dst[0] = [avg2(a[0], a[1]), avg2(a[1], a[2]), avg2(a[2], a[3]), avg2(a[3], a[4])];
            dst[1] = [avg3(a[0], a[1], a[2]), avg3(a[1], a[2], a[3]), avg3(a[2], a[3], a[4]), avg3(a[3], a[4], a[5])];
            dst[2] = [dst[0][1], dst[0][2], dst[0][3], avg3(a[4], a[5], a[6])];
            dst[3] = [dst[1][1], dst[1][2], dst[1][3], avg3(a[5], a[6], a[7])];
        }
        B_HD_PRED => {
            let e = [l[3], l[2], l[1], l[0], p, a[0], a[1], a[2], a[3]];
            dst[0] = [avg2(e[3], e[4]), avg3(e[3], e[4], e[5]), avg3(e[4], e[5], e[6]), avg3(e[5], e[6], e[7])];
            dst[1] = [avg2(e[2], e[3]), avg3(e[2], e[3], e[4]), dst[0][0], dst[0][1]];
            dst[2] = [avg2(e[1], e[2]), avg3(e[1], e[2], e[3]), dst[1][0], dst[1][1]];
            dst[3] = [avg2(e[0], e[1]), avg3(e[0], e[1], e[2]), dst[2][0], dst[2][1]];
        }
        B_HU_PRED => {
            dst[0] = [avg2(l[0], l[1]), avg3(l[0], l[1], l[2]), avg2(l[1], l[2]), avg3(l[1], l[2], l[3])];
            dst[1] = [dst[0][2], dst[0][3], avg2(l[2], l[3]), avg3(l[2], l[3], l[3])];
            dst[2] = [dst[1][2], dst[1][3], l[3], l[3]];
            dst[3] = [l[3]; 4];
        }
        _ => {}
    }

    for r in 0..4 {
        plane[(y + r) * stride + x..((y + r) * stride + x + 4)].copy_from_slice(&dst[r]);
    }
}

// ----- RFC 6386 §15 In-Loop Deblocking Filter --------------------------------

#[inline]
fn clamp_s8(v: i32) -> i32 {
    v.clamp(-128, 127)
}

#[inline]
fn common_adjust(p1: &mut u8, p0: &mut u8, q0: &mut u8, q1: &mut u8, use_outer: bool) {
    let p1s = i32::from(*p1) - 128;
    let p0s = i32::from(*p0) - 128;
    let q0s = i32::from(*q0) - 128;
    let q1s = i32::from(*q1) - 128;
    let mut a = clamp_s8(3 * (q0s - p0s) + if use_outer { clamp_s8(p1s - q1s) } else { 0 });
    let a1 = clamp_s8(a + 4) >> 3;
    let a2 = clamp_s8(a + 3) >> 3;
    *p0 = (p0s + a2 + 128).clamp(0, 255) as u8;
    *q0 = (q0s - a1 + 128).clamp(0, 255) as u8;
    if !use_outer {
        a = (a1 + 1) >> 1;
        *p1 = (p1s + a + 128).clamp(0, 255) as u8;
        *q1 = (q1s - a + 128).clamp(0, 255) as u8;
    }
}

#[inline]
fn filter_edge_8(v: &mut [u8; 8], ilim: i32, elim: i32, hev_thresh: i32, is_mb_edge: bool, simple: bool) {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = v.map(i32::from);
    if simple {
        if 2 * (p0 - q0).abs() + ((p1 - q1).abs() >> 1) <= elim {
            let (mut rp1, mut rp0, mut rq0, mut rq1) = (v[2], v[3], v[4], v[5]);
            common_adjust(&mut rp1, &mut rp0, &mut rq0, &mut rq1, true);
            v[3] = rp0;
            v[4] = rq0;
        }
        return;
    }
    if 2 * (p0 - q0).abs() + ((p1 - q1).abs() >> 1) > elim
        || (p3 - p2).abs() > ilim
        || (p2 - p1).abs() > ilim
        || (p1 - p0).abs() > ilim
        || (q3 - q2).abs() > ilim
        || (q2 - q1).abs() > ilim
        || (q1 - q0).abs() > ilim
    {
        return;
    }
    let hev = (p1 - p0).abs() > hev_thresh || (q1 - q0).abs() > hev_thresh;
    if !is_mb_edge || hev {
        let (mut rp1, mut rp0, mut rq0, mut rq1) = (v[2], v[3], v[4], v[5]);
        common_adjust(&mut rp1, &mut rp0, &mut rq0, &mut rq1, hev);
        v[2] = rp1;
        v[3] = rp0;
        v[4] = rq0;
        v[5] = rq1;
    } else {
        let p2s = p2 - 128;
        let p1s = p1 - 128;
        let p0s = p0 - 128;
        let q0s = q0 - 128;
        let q1s = q1 - 128;
        let q2s = q2 - 128;
        let w = clamp_s8(clamp_s8(p1s - q1s) + 3 * (q0s - p0s));
        let a3 = (27 * w + 63) >> 7;
        let a2 = (18 * w + 63) >> 7;
        let a1 = (9 * w + 63) >> 7;
        v[1] = (p2s + a1 + 128).clamp(0, 255) as u8;
        v[2] = (p1s + a2 + 128).clamp(0, 255) as u8;
        v[3] = (p0s + a3 + 128).clamp(0, 255) as u8;
        v[4] = (q0s - a3 + 128).clamp(0, 255) as u8;
        v[5] = (q1s - a2 + 128).clamp(0, 255) as u8;
        v[6] = (q2s - a1 + 128).clamp(0, 255) as u8;
    }
}

fn filter_v_edge(plane: &mut [u8], stride: usize, x: usize, height: usize, ilim: i32, elim: i32, hev: i32, is_mb: bool, simple: bool) {
    for y in 0..height {
        let off = y * stride + x - 4;
        let mut s: [u8; 8] = plane[off..off + 8].try_into().unwrap();
        filter_edge_8(&mut s, ilim, elim, hev, is_mb, simple);
        plane[off..off + 8].copy_from_slice(&s);
    }
}

fn filter_h_edge_within(plane: &mut [u8], stride: usize, x0: usize, width: usize, y: usize, ilim: i32, elim: i32, hev: i32, simple: bool) {
    for x in x0..x0 + width {
        let mut s = [
            plane[(y - 4) * stride + x],
            plane[(y - 3) * stride + x],
            plane[(y - 2) * stride + x],
            plane[(y - 1) * stride + x],
            plane[y * stride + x],
            plane[(y + 1) * stride + x],
            plane[(y + 2) * stride + x],
            plane[(y + 3) * stride + x],
        ];
        filter_edge_8(&mut s, ilim, elim, hev, false, simple);
        for k in 0..8 {
            plane[(y - 4 + k) * stride + x] = s[k];
        }
    }
}

fn filter_h_edge_between(prev: &mut [u8], curr: &mut [u8], stride: usize, prev_h: usize, x0: usize, width: usize, ilim: i32, elim: i32, hev: i32, simple: bool) {
    for x in x0..x0 + width {
        let mut s = [
            prev[(prev_h - 4) * stride + x],
            prev[(prev_h - 3) * stride + x],
            prev[(prev_h - 2) * stride + x],
            prev[(prev_h - 1) * stride + x],
            curr[x],
            curr[stride + x],
            curr[2 * stride + x],
            curr[3 * stride + x],
        ];
        filter_edge_8(&mut s, ilim, elim, hev, true, simple);
        for k in 0..4 {
            prev[(prev_h - 4 + k) * stride + x] = s[k];
            curr[k * stride + x] = s[4 + k];
        }
    }
}

struct MbRow {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl MbRow {
    fn new(mb_w: usize) -> Self {
        let y_stride = mb_w * 16;
        let uv_stride = mb_w * 8;
        // limit-ok: 16 luma + 8 chroma rows of an image_limit-checked width (<= 384 KiB at 16384 px)
        Self { y: vec![0u8; y_stride * 16], u: vec![0u8; uv_stride * 8], v: vec![0u8; uv_stride * 8] }
    }
}

#[inline]
fn yuv_to_rgb(yv: u8, uv: u8, vv: u8) -> [u8; 3] {
    // ITU-R BT.601 studio-swing 14-bit fixed-point conversion (matches libwebp / image-webp).
    let y = (i32::from(yv) - 16) * 19077;
    let u = i32::from(uv) - 128;
    let v = i32::from(vv) - 128;
    let r = ((y + 26149 * v + 8192) >> 14).clamp(0, 255) as u8;
    let g = ((y - 6419 * u - 13320 * v + 8192) >> 14).clamp(0, 255) as u8;
    let b = ((y + 33050 * u + 8192) >> 14).clamp(0, 255) as u8;
    [r, g, b]
}

#[inline]
fn upsample_chroma_pixel(row0: &[u8], row1: &[u8], x: usize, uv_w: usize) -> u8 {
    let cx = x >> 1;
    let nx = if (x & 1) == 0 {
        cx.saturating_sub(1)
    } else {
        (cx + 1).min(uv_w - 1)
    };
    let a = u32::from(row0[cx]);
    let b = u32::from(row0[nx]);
    let c = u32::from(row1[cx]);
    let d = u32::from(row1[nx]);
    ((9 * a + 3 * b + 3 * c + d + 8) >> 4) as u8
}

/// Stream-decode a VP8 key-frame chunk row-by-row, calling `on_row(y, rgba_row)` for each row `0..height`.
/// If `alpha_row` is provided, it supplies `width` alpha bytes per scanline; otherwise alpha is 255.
pub(crate) fn decode_vp8_rows(
    chunk: &[u8],
    mut next_alpha_row: impl FnMut(u32, &mut [u8]) -> Result<(), Error>,
    mut on_row: impl FnMut(u32, &[u8]),
) -> Result<(u32, u32), Error> {
    let (hdr, mut bd, mut partitions) = parse_vp8_header(chunk)?;
    let (w, h) = (hdr.width as usize, hdr.height as usize);
    let (mb_w, mb_h) = (hdr.mb_w, hdr.mb_h);
    let y_stride = mb_w * 16;
    let uv_stride = mb_w * 8;

    let mut prev_row = MbRow::new(mb_w);
    let mut curr_row = MbRow::new(mb_w);
    // Unfiltered bottom scanlines of the previous MB row for RFC 6386 intra prediction.
    // limit-ok: one scanline of image_limit-checked width
    let mut y_top_unfiltered = vec![127u8; y_stride];
    let mut u_top_unfiltered = vec![127u8; uv_stride];
    let mut v_top_unfiltered = vec![127u8; uv_stride];

    // Top-row context states (O(mb_w) bytes).
    // limit-ok: 4 bytes per macroblock of image_limit-checked width
    let mut top_bmode = vec![B_DC_PRED; mb_w * 4];
    let mut top_nz_y2 = vec![0u8; mb_w];
    let mut top_nz_y1 = vec![0u8; mb_w * 4];
    let mut top_nz_u = vec![0u8; mb_w * 2];
    let mut top_nz_v = vec![0u8; mb_w * 2];

    // Filtered bottom chroma scanline of the MB row before `prev_row` for 4:2:0 fancy upsampling.
    // limit-ok: one chroma scanline of image_limit-checked width
    let mut prev_bottom_u = vec![128u8; uv_stride];
    let mut prev_bottom_v = vec![128u8; uv_stride];

    // limit-ok: one RGBA scanline + one alpha scanline of image_limit-checked width
    let mut rgba_row = vec![255u8; w * 4];
    let mut alpha_buf = vec![255u8; w];
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);

    let emit_mb_row = |row: &MbRow,
                       mby_emit: usize,
                       top_u: &[u8],
                       top_v: &[u8],
                       bot_u: Option<&[u8]>,
                       bot_v: Option<&[u8]>,
                       next_alpha: &mut dyn FnMut(u32, &mut [u8]) -> Result<(), Error>,
                       on_row: &mut dyn FnMut(u32, &[u8]),
                       rgba_row: &mut [u8],
                       alpha_buf: &mut [u8]|
     -> Result<(), Error> {
        let y_start = mby_emit * 16;
        let y_end = (y_start + 16).min(h);
        for ry in 0..(y_end - y_start) {
            let y_abs = y_start + ry;
            next_alpha(y_abs as u32, alpha_buf)?;
            let y_off = ry * y_stride;
            let cy = ry >> 1;
            let cy_abs = y_abs >> 1;
            let u0 = &row.u[cy * uv_stride..(cy + 1) * uv_stride];
            let v0 = &row.v[cy * uv_stride..(cy + 1) * uv_stride];
            let (u1, v1) = if (ry & 1) == 0 {
                if cy > 0 {
                    (&row.u[(cy - 1) * uv_stride..cy * uv_stride], &row.v[(cy - 1) * uv_stride..cy * uv_stride])
                } else if mby_emit > 0 {
                    (top_u, top_v)
                } else {
                    (u0, v0)
                }
            } else if cy_abs + 1 >= uv_h {
                (u0, v0)
            } else if cy + 1 < 8 {
                (&row.u[(cy + 1) * uv_stride..(cy + 2) * uv_stride], &row.v[(cy + 1) * uv_stride..(cy + 2) * uv_stride])
            } else if let (Some(bu), Some(bv)) = (bot_u, bot_v) {
                (bu, bv)
            } else {
                (u0, v0)
            };
            for x in 0..w {
                let uu = upsample_chroma_pixel(u0, u1, x, uv_w);
                let vv = upsample_chroma_pixel(v0, v1, x, uv_w);
                let rgb = yuv_to_rgb(row.y[y_off + x], uu, vv);
                let dst = x * 4;
                rgba_row[dst] = rgb[0];
                rgba_row[dst + 1] = rgb[1];
                rgba_row[dst + 2] = rgb[2];
                rgba_row[dst + 3] = alpha_buf[x];
            }
            on_row(y_abs as u32, rgba_row);
        }
        Ok(())
    };

    for mby in 0..mb_h {
        let mut left_bmode = [B_DC_PRED; 4];
        let mut left_nz_y2 = 0u8;
        let mut left_nz_y1 = [0u8; 4];
        let mut left_nz_u = [0u8; 2];
        let mut left_nz_v = [0u8; 2];

        let p_idx = mby % partitions.len();
        let part = &mut partitions[p_idx];
        // Per-MB loop filter parameters stored for this MB row only (O(mb_w)).
        let mut mb_lf_meta: Vec<(i32, bool)> = Vec::with_capacity(mb_w);

        for mbx in 0..mb_w {
            let seg = if hdr.seg_enabled && hdr.update_mb_seg_map {
                bd.read_tree(&SEG_TREE, &hdr.seg_probs) as usize
            } else {
                0
            };
            let skip_coeff = hdr.mb_no_skip_coeff && bd.read_bool(hdr.prob_skip_false);
            let y_mode = bd.read_tree(&KF_YMODE_TREE, &KF_YMODE_PROBS);

            let mut sub_modes = [B_DC_PRED; 16];
            if y_mode == B_PRED {
                for by in 0..4 {
                    for bx in 0..4 {
                        let above = if by == 0 { top_bmode[mbx * 4 + bx] } else { sub_modes[(by - 1) * 4 + bx] };
                        let left = if bx == 0 { left_bmode[by] } else { sub_modes[by * 4 + bx - 1] };
                        let m = bd.read_tree(&BMODE_TREE, &KF_BMODE_PROBS[usize::from(above)][usize::from(left)]);
                        sub_modes[by * 4 + bx] = m;
                    }
                }
                for bx in 0..4 {
                    top_bmode[mbx * 4 + bx] = sub_modes[12 + bx];
                }
                for by in 0..4 {
                    left_bmode[by] = sub_modes[by * 4 + 3];
                }
            } else {
                let bm = match y_mode {
                    V_PRED => B_VE_PRED,
                    H_PRED => B_HE_PRED,
                    TM_PRED => B_TM_PRED,
                    _ => B_DC_PRED,
                };
                for bx in 0..4 {
                    top_bmode[mbx * 4 + bx] = bm;
                }
                left_bmode = [bm; 4];
            }
            let uv_mode = bd.read_tree(&UV_MODE_TREE, &KF_UV_MODE_PROBS);

            let q = hdr.quants[seg];
            let mut has_any_nz = false;

            if y_mode == B_PRED {
                for by in 0..4 {
                    for bx in 0..4 {
                        predict_b4x4(sub_modes[by * 4 + bx], &mut curr_row.y, y_stride, mbx, mby, bx, by, &y_top_unfiltered);
                        if !skip_coeff {
                            let mut coeffs = [0i32; 16];
                            let ctx = usize::from(top_nz_y1[mbx * 4 + bx]) + usize::from(left_nz_y1[by]);
                            let nz = decode_block(part, &hdr.coeff_probs[3], 0, ctx, q.y1_dc, q.y1_ac, &mut coeffs);
                            top_nz_y1[mbx * 4 + bx] = u8::from(nz);
                            left_nz_y1[by] = u8::from(nz);
                            if nz {
                                has_any_nz = true;
                                idct4x4_add(&coeffs, &mut curr_row.y, (by * 4) * y_stride + mbx * 16 + bx * 4, y_stride);
                            }
                        } else {
                            top_nz_y1[mbx * 4 + bx] = 0;
                            left_nz_y1[by] = 0;
                        }
                    }
                }
            } else {
                predict_nxn(y_mode, 16, &mut curr_row.y, y_stride, mbx, mby, &y_top_unfiltered);
                if !skip_coeff {
                    let mut y2_coeffs = [0i32; 16];
                    let y2_ctx = usize::from(top_nz_y2[mbx]) + usize::from(left_nz_y2);
                    let y2_nz = decode_block(part, &hdr.coeff_probs[1], 0, y2_ctx, q.y2_dc, q.y2_ac, &mut y2_coeffs);
                    top_nz_y2[mbx] = u8::from(y2_nz);
                    left_nz_y2 = u8::from(y2_nz);
                    let y2_dc = if y2_nz { iwht4x4(&y2_coeffs) } else { [0i32; 16] };
                    if y2_nz {
                        has_any_nz = true;
                    }
                    for by in 0..4 {
                        for bx in 0..4 {
                            let mut coeffs = [0i32; 16];
                            coeffs[0] = y2_dc[by * 4 + bx];
                            let ctx = usize::from(top_nz_y1[mbx * 4 + bx]) + usize::from(left_nz_y1[by]);
                            let nz = decode_block(part, &hdr.coeff_probs[0], 1, ctx, q.y1_dc, q.y1_ac, &mut coeffs);
                            top_nz_y1[mbx * 4 + bx] = u8::from(nz);
                            left_nz_y1[by] = u8::from(nz);
                            if nz || coeffs[0] != 0 {
                                has_any_nz = true;
                                idct4x4_add(&coeffs, &mut curr_row.y, (by * 4) * y_stride + mbx * 16 + bx * 4, y_stride);
                            }
                        }
                    }
                } else {
                    top_nz_y2[mbx] = 0;
                    left_nz_y2 = 0;
                    for bx in 0..4 {
                        top_nz_y1[mbx * 4 + bx] = 0;
                    }
                    left_nz_y1 = [0; 4];
                }
            }

            // U and V chroma planes (8x8)
            predict_nxn(uv_mode, 8, &mut curr_row.u, uv_stride, mbx, mby, &u_top_unfiltered);
            predict_nxn(uv_mode, 8, &mut curr_row.v, uv_stride, mbx, mby, &v_top_unfiltered);
            if !skip_coeff {
                for by in 0..2 {
                    for bx in 0..2 {
                        let mut coeffs = [0i32; 16];
                        let ctx = usize::from(top_nz_u[mbx * 2 + bx]) + usize::from(left_nz_u[by]);
                        let nz = decode_block(part, &hdr.coeff_probs[2], 0, ctx, q.uv_dc, q.uv_ac, &mut coeffs);
                        top_nz_u[mbx * 2 + bx] = u8::from(nz);
                        left_nz_u[by] = u8::from(nz);
                        if nz {
                            has_any_nz = true;
                            idct4x4_add(&coeffs, &mut curr_row.u, (by * 4) * uv_stride + mbx * 8 + bx * 4, uv_stride);
                        }
                    }
                }
                for by in 0..2 {
                    for bx in 0..2 {
                        let mut coeffs = [0i32; 16];
                        let ctx = usize::from(top_nz_v[mbx * 2 + bx]) + usize::from(left_nz_v[by]);
                        let nz = decode_block(part, &hdr.coeff_probs[2], 0, ctx, q.uv_dc, q.uv_ac, &mut coeffs);
                        top_nz_v[mbx * 2 + bx] = u8::from(nz);
                        left_nz_v[by] = u8::from(nz);
                        if nz {
                            has_any_nz = true;
                            idct4x4_add(&coeffs, &mut curr_row.v, (by * 4) * uv_stride + mbx * 8 + bx * 4, uv_stride);
                        }
                    }
                }
            } else {
                top_nz_u[mbx * 2] = 0;
                top_nz_u[mbx * 2 + 1] = 0;
                left_nz_u = [0; 2];
                top_nz_v[mbx * 2] = 0;
                top_nz_v[mbx * 2 + 1] = 0;
                left_nz_v = [0; 2];
            }

            // Compute effective loop filter level for this MB (RFC 6386 §15.1, keyframe = INTRA_FRAME).
            let mut level = q.lf_level;
            if hdr.lf_delta_enabled {
                level += hdr.ref_lf_deltas[0];
                if y_mode == B_PRED {
                    level += hdr.mode_lf_deltas[0];
                }
            }
            level = level.clamp(0, 63);
            let filter_subblocks = has_any_nz || y_mode == B_PRED;
            mb_lf_meta.push((level, filter_subblocks));
        }

        // Save unfiltered bottom scanlines of `curr_row` BEFORE loop-filtering `curr_row`!
        y_top_unfiltered.copy_from_slice(&curr_row.y[15 * y_stride..16 * y_stride]);
        u_top_unfiltered.copy_from_slice(&curr_row.u[7 * uv_stride..8 * uv_stride]);
        v_top_unfiltered.copy_from_slice(&curr_row.v[7 * uv_stride..8 * uv_stride]);

        // Apply in-loop deblocking filter for `curr_row` (including top MB edge against `prev_row`).
        let simple = hdr.filter_type != 0;
        for (mbx, &(level, filter_sub)) in mb_lf_meta.iter().enumerate() {
            if level == 0 {
                continue;
            }
            let mut ilim = level;
            if hdr.sharpness > 0 {
                ilim >>= if hdr.sharpness > 4 { 2 } else { 1 };
                ilim = ilim.min(9 - hdr.sharpness);
            }
            ilim = ilim.max(1);
            let mblim = 2 * (level + 2) + ilim;
            let blim = 2 * level + ilim;
            let hev = if level >= 40 { 2 } else if level >= 15 { 1 } else { 0 };

            // Vertical edges
            if mbx > 0 {
                filter_v_edge(&mut curr_row.y, y_stride, mbx * 16, 16, ilim, mblim, hev, true, simple);
                if !simple {
                    filter_v_edge(&mut curr_row.u, uv_stride, mbx * 8, 8, ilim, mblim, hev, true, false);
                    filter_v_edge(&mut curr_row.v, uv_stride, mbx * 8, 8, ilim, mblim, hev, true, false);
                }
            }
            if filter_sub {
                for off in [4usize, 8, 12] {
                    filter_v_edge(&mut curr_row.y, y_stride, mbx * 16 + off, 16, ilim, blim, hev, false, simple);
                }
                if !simple {
                    filter_v_edge(&mut curr_row.u, uv_stride, mbx * 8 + 4, 8, ilim, blim, hev, false, false);
                    filter_v_edge(&mut curr_row.v, uv_stride, mbx * 8 + 4, 8, ilim, blim, hev, false, false);
                }
            }
            // Horizontal edges
            if mby > 0 {
                filter_h_edge_between(&mut prev_row.y, &mut curr_row.y, y_stride, 16, mbx * 16, 16, ilim, mblim, hev, simple);
                if !simple {
                    filter_h_edge_between(&mut prev_row.u, &mut curr_row.u, uv_stride, 8, mbx * 8, 8, ilim, mblim, hev, false);
                    filter_h_edge_between(&mut prev_row.v, &mut curr_row.v, uv_stride, 8, mbx * 8, 8, ilim, mblim, hev, false);
                }
            }
            if filter_sub {
                for off in [4usize, 8, 12] {
                    filter_h_edge_within(&mut curr_row.y, y_stride, mbx * 16, 16, off, ilim, blim, hev, simple);
                }
                if !simple {
                    filter_h_edge_within(&mut curr_row.u, uv_stride, mbx * 8, 8, 4, ilim, blim, hev, false);
                    filter_h_edge_within(&mut curr_row.v, uv_stride, mbx * 8, 8, 4, ilim, blim, hev, false);
                }
            }
        }

        // `prev_row` is now completely loop-filtered; emit its 16 scanlines straight to the sink!
        if bd.overflow_bytes > 4 || part.overflow_bytes > 4 {
            return Err(Error::Broken("truncated VP8 boolean stream".into()));
        }
        if mby > 0 {
            emit_mb_row(
                &prev_row,
                mby - 1,
                &prev_bottom_u,
                &prev_bottom_v,
                Some(&curr_row.u[..uv_stride]),
                Some(&curr_row.v[..uv_stride]),
                &mut next_alpha_row,
                &mut on_row,
                &mut rgba_row,
                &mut alpha_buf,
            )?;
            prev_bottom_u.copy_from_slice(&prev_row.u[7 * uv_stride..8 * uv_stride]);
            prev_bottom_v.copy_from_slice(&prev_row.v[7 * uv_stride..8 * uv_stride]);
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
    }

    if bd.overflow_bytes > 4 || partitions.iter().any(|p| p.overflow_bytes > 4) {
        return Err(Error::Broken("truncated VP8 boolean stream".into()));
    }
    // Emit the final MB row (now in `prev_row`).
    if mb_h > 0 {
        emit_mb_row(
            &prev_row,
            mb_h - 1,
            &prev_bottom_u,
            &prev_bottom_v,
            None,
            None,
            &mut next_alpha_row,
            &mut on_row,
            &mut rgba_row,
            &mut alpha_buf,
        )?;
    }

    Ok((hdr.width, hdr.height))
}
