// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust streaming WebP decoder for `ibis-pixels` (#369 Stage 2).
//!
//! Handles RIFF/WEBP containers:
//! - Simple `VP8 ` (lossy) via 2-MB-row streaming (`vp8.rs`)
//! - Simple `VP8L` (lossless) via row-by-row streaming (`vp8l.rs`)
//! - Extended `VP8X` + `ALPH` (uncompressed or lossless-compressed alpha with None/H/V/Gradient filter) + `VP8 ` / `VP8L`
//! - Extended `VP8X` + `ANIM` + first `ANMF` frame (streamed onto canvas row-by-row)
//!
//! Never allocates a full-frame RGBA buffer; feeds scanlines straight into [`crate::Shrinker`].

mod vp8;
mod vp8_tables;
mod vp8l;

use crate::{Error, Shrinker, check};
use image::RgbaImage;

/// Streaming `ALPH` chunk reader (uncompressed or VP8L-compressed + optional 1-row filter undo).
enum AlphaSource<'a> {
    Opaque,
    Raw { data: &'a [u8], width: usize, next_y: usize },
    Vp8l(vp8l::Vp8lStream<'a>),
}

struct AlphaReader<'a> {
    source: AlphaSource<'a>,
    filter: u8,
    prev: Vec<u8>,
}

impl<'a> AlphaReader<'a> {
    fn opaque() -> Self {
        Self { source: AlphaSource::Opaque, filter: 0, prev: Vec::new() }
    }

    fn from_chunk(chunk: &'a [u8], width: u32, height: u32) -> Result<Self, Error> {
        if chunk.is_empty() {
            return Err(Error::Broken("empty WebP ALPH chunk".into()));
        }
        let flags = chunk[0];
        let compression = flags & 0x03;
        let filter = (flags >> 2) & 0x03;
        let payload = &chunk[1..];
        let w = width as usize;
        let h = height as usize;
        let source = match compression {
            0 => {
                let needed = w.checked_mul(h).ok_or(Error::TooLarge)?;
                if payload.len() < needed {
                    return Err(Error::Broken("truncated uncompressed WebP ALPH chunk".into()));
                }
                AlphaSource::Raw { data: payload, width: w, next_y: 0 }
            }
            1 => AlphaSource::Vp8l(vp8l::Vp8lStream::from_raw(payload, width, height)?),
            _ => return Err(Error::Broken(format!("invalid WebP ALPH compression {compression}"))),
        };
        // limit-ok: one alpha scanline of image_limit-checked width
        let prev = if filter != 0 { vec![0u8; w] } else { Vec::new() };
        Ok(Self { source, filter, prev })
    }

    fn read_row(&mut self, y: u32, out: &mut [u8]) -> Result<(), Error> {
        match &mut self.source {
            AlphaSource::Opaque => {
                out.fill(255);
                return Ok(());
            }
            AlphaSource::Raw { data, width, next_y } => {
                let start = *next_y * *width;
                let end = start + *width;
                if end > data.len() {
                    return Err(Error::Broken("WebP ALPH raw row out of bounds".into()));
                }
                out.copy_from_slice(&data[start..end]);
                *next_y += 1;
            }
            AlphaSource::Vp8l(stream) => {
                let argb = stream.next_argb_row()?;
                for (dst, &px) in out.iter_mut().zip(argb) {
                    *dst = ((px >> 8) & 0xFF) as u8;
                }
            }
        }

        // Undo RFC 9649 §2.7.1.3 alpha filtering in-place using only `prev` (1 scanline).
        let w = out.len();
        match self.filter {
            0 => {}
            1 => {
                // Horizontal
                for x in 0..w {
                    let pred = if x > 0 {
                        out[x - 1]
                    } else if y > 0 {
                        self.prev[0]
                    } else {
                        0
                    };
                    out[x] = out[x].wrapping_add(pred);
                }
                self.prev.copy_from_slice(out);
            }
            2 => {
                // Vertical
                for x in 0..w {
                    let pred = if y > 0 {
                        self.prev[x]
                    } else if x > 0 {
                        out[x - 1]
                    } else {
                        0
                    };
                    out[x] = out[x].wrapping_add(pred);
                }
                self.prev.copy_from_slice(out);
            }
            3 => {
                // Gradient
                for x in 0..w {
                    let pred = if y == 0 && x == 0 {
                        0
                    } else if y == 0 {
                        out[x - 1]
                    } else if x == 0 {
                        self.prev[0]
                    } else {
                        (i32::from(out[x - 1]) + i32::from(self.prev[x]) - i32::from(self.prev[x - 1])).clamp(0, 255) as u8
                    };
                    out[x] = out[x].wrapping_add(pred);
                }
                self.prev.copy_from_slice(out);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

/// Read next RIFF chunk `(fourcc, payload)` starting at `*pos`, advancing `*pos` past any even-byte padding.
fn next_chunk<'a>(data: &'a [u8], pos: &mut usize) -> Result<Option<([u8; 4], &'a [u8])>, Error> {
    if *pos >= data.len() {
        return Ok(None);
    }
    if *pos + 8 > data.len() {
        return Err(Error::Broken("truncated WebP RIFF chunk header".into()));
    }
    let fourcc: [u8; 4] = data[*pos..*pos + 4].try_into().unwrap();
    let size = u32::from_le_bytes(data[*pos + 4..*pos + 8].try_into().unwrap()) as usize;
    let payload_start = *pos + 8;
    let payload_end = payload_start.checked_add(size).ok_or_else(|| Error::Broken("WebP chunk size overflow".into()))?;
    if payload_end > data.len() {
        return Err(Error::Broken("truncated WebP chunk payload".into()));
    }
    *pos = payload_end + (size & 1);
    Ok(Some((fourcc, &data[payload_start..payload_end])))
}

fn read_u24_le(b: &[u8]) -> u32 {
    u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16)
}

/// Stream a single `VP8 ` or `VP8L` payload (with optional `ALPH`) through `on_row(y, rgba_row)`.
fn stream_frame_payload(
    bitstream: ([u8; 4], &[u8]),
    alph_chunk: Option<&[u8]>,
    expected_dims: Option<(u32, u32)>,
    mut on_row: impl FnMut(u32, &[u8]),
) -> Result<(u32, u32), Error> {
    match &bitstream.0 {
        b"VP8L" => {
            let mut stream = vp8l::Vp8lStream::new(bitstream.1)?;
            let (w, h) = (stream.width, stream.height);
            if let Some((ew, eh)) = expected_dims
                && (w != ew || h != eh)
            {
                return Err(Error::Broken(format!("VP8L dims {w}x{h} != expected {ew}x{eh}")));
            }
            // limit-ok: one RGBA scanline of image_limit-checked width
            let mut rgba_row = vec![0u8; w as usize * 4];
            for y in 0..h {
                let argb = stream.next_argb_row()?;
                for (i, &px) in argb.iter().enumerate() {
                    let dst = i * 4;
                    rgba_row[dst] = ((px >> 16) & 0xFF) as u8;
                    rgba_row[dst + 1] = ((px >> 8) & 0xFF) as u8;
                    rgba_row[dst + 2] = (px & 0xFF) as u8;
                    rgba_row[dst + 3] = ((px >> 24) & 0xFF) as u8;
                }
                on_row(y, &rgba_row);
            }
            Ok((w, h))
        }
        b"VP8 " => {
            if bitstream.1.len() < 10 {
                return Err(Error::Broken("truncated VP8 bitstream".into()));
            }
            let w = u32::from(u16::from_le_bytes([bitstream.1[6], bitstream.1[7]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([bitstream.1[8], bitstream.1[9]]) & 0x3FFF);
            if !ibis_ooxml::image_limit::within(w, h) {
                return Err(Error::TooLarge);
            }
            if let Some((ew, eh)) = expected_dims
                && (w != ew || h != eh)
            {
                return Err(Error::Broken(format!("VP8 dims {w}x{h} != expected {ew}x{eh}")));
            }
            let mut alpha = match alph_chunk {
                Some(a) => AlphaReader::from_chunk(a, w, h)?,
                None => AlphaReader::opaque(),
            };
            vp8::decode_vp8_rows(bitstream.1, |y, buf| alpha.read_row(y, buf), |y, row| on_row(y, row))
        }
        _ => Err(Error::Unsupported),
    }
}

/// Inspect WebP container header dimensions without decoding pixels.
/// Also returns the declared RIFF end offset (`<= data.len()`).
fn webp_dimensions(data: &[u8]) -> Result<(u32, u32, usize), Error> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err(Error::Broken("not a RIFF WEBP container".into()));
    }
    let riff_size = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    if riff_size < 4 || 8usize.saturating_add(riff_size) > data.len() {
        return Err(Error::Broken("truncated WebP RIFF container".into()));
    }
    let riff_end = 8 + riff_size;
    let riff = &data[..riff_end];
    let mut pos = 12usize;
    let Some((fourcc, payload)) = next_chunk(riff, &mut pos)? else {
        return Err(Error::Broken("empty WEBP container".into()));
    };
    let (w, h) = match &fourcc {
        b"VP8 " => {
            if payload.len() < 10 || payload[3] != 0x9D || payload[4] != 0x01 || payload[5] != 0x2A {
                return Err(Error::Broken("invalid VP8 header".into()));
            }
            let w = u32::from(u16::from_le_bytes([payload[6], payload[7]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([payload[8], payload[9]]) & 0x3FFF);
            (w, h)
        }
        b"VP8L" => {
            if payload.len() < 5 || payload[0] != 0x2F {
                return Err(Error::Broken("invalid VP8L header".into()));
            }
            let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
            ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)
        }
        b"VP8X" => {
            if payload.len() < 10 {
                return Err(Error::Broken("truncated VP8X chunk".into()));
            }
            (read_u24_le(&payload[4..7]) + 1, read_u24_le(&payload[7..10]) + 1)
        }
        _ => return Err(Error::Broken("unknown initial WEBP chunk".into())),
    };
    Ok((w, h, riff_end))
}

/// Decode a WebP image shrunk to `target` without allocating a full-frame RGBA buffer.
pub(crate) fn decode_webp_shrunk(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let (w, h, riff_end) = webp_dimensions(data)?;
    check(u64::from(w), u64::from(h), target)?;
    let riff = &data[..riff_end];
    let (tw, th) = (target.0.min(w), target.1.min(h));
    let mut pos = 12usize;
    let Some((first_id, first_payload)) = next_chunk(riff, &mut pos)? else {
        return Err(Error::Broken("empty WEBP container".into()));
    };

    let mut shrinker = Shrinker::new(w as usize, h as usize, tw as usize, th as usize);
    match &first_id {
        b"VP8 " | b"VP8L" => {
            stream_frame_payload((first_id, first_payload), None, Some((w, h)), |_y, row| shrinker.push_row(row))?;
            Ok(shrinker.finish())
        }
        b"VP8X" => {
            let mut alph: Option<&[u8]> = None;
            let mut anim_bg = [0u8; 4];
            let mut frame: Option<([u8; 4], &[u8])> = None;
            let mut anmf: Option<&[u8]> = None;
            while let Some((id, payload)) = next_chunk(riff, &mut pos)? {
                match &id {
                    b"ALPH" => alph = Some(payload),
                    b"VP8 " | b"VP8L" => {
                        frame = Some((id, payload));
                        break;
                    }
                    b"ANIM" => {
                        if payload.len() >= 4 {
                            // WebP ANIM background color is stored in BGRA byte order.
                            anim_bg = [payload[2], payload[1], payload[0], payload[3]];
                        }
                    }
                    b"ANMF" => {
                        anmf = Some(payload);
                        break;
                    }
                    _ => {} // ICCP, EXIF, XMP, unknown ancillary chunks skipped cleanly
                }
            }

            if let Some(f) = frame {
                stream_frame_payload(f, alph, Some((w, h)), |_y, row| shrinker.push_row(row))?;
                return Ok(shrinker.finish());
            }

            if let Some(anmf_payload) = anmf {
                if anmf_payload.len() < 16 {
                    return Err(Error::Broken("truncated WebP ANMF chunk".into()));
                }
                let fx = read_u24_le(&anmf_payload[0..3]) * 2;
                let fy = read_u24_le(&anmf_payload[3..6]) * 2;
                let fw = read_u24_le(&anmf_payload[6..9]) + 1;
                let fh = read_u24_le(&anmf_payload[9..12]) + 1;
                if fx.checked_add(fw).is_none_or(|e| e > w) || fy.checked_add(fh).is_none_or(|e| e > h) {
                    return Err(Error::Broken("WebP ANMF frame exceeds canvas bounds".into()));
                }
                let mut sub_pos = 16usize;
                let mut sub_alph: Option<&[u8]> = None;
                let mut sub_frame: Option<([u8; 4], &[u8])> = None;
                while let Some((sid, spayload)) = next_chunk(anmf_payload, &mut sub_pos)? {
                    match &sid {
                        b"ALPH" => sub_alph = Some(spayload),
                        b"VP8 " | b"VP8L" => {
                            sub_frame = Some((sid, spayload));
                            break;
                        }
                        _ => {}
                    }
                }
                let sub_frame = sub_frame.ok_or_else(|| Error::Broken("WebP ANMF missing VP8/VP8L frame".into()))?;
                if fx == 0 && fy == 0 && fw == w && fh == h {
                    stream_frame_payload(sub_frame, sub_alph, Some((w, h)), |_y, row| shrinker.push_row(row))?;
                } else {
                    // Stream canvas background rows before/after and pad left/right without full-canvas allocation.
                    // limit-ok: one canvas RGBA scanline of image_limit-checked width
                    let mut bg_row = Vec::with_capacity(w as usize * 4);
                    for _ in 0..w {
                        bg_row.extend_from_slice(&anim_bg);
                    }
                    for _ in 0..fy {
                        shrinker.push_row(&bg_row);
                    }
                    let mut line = bg_row.clone();
                    let left_off = fx as usize * 4;
                    let right_off = left_off + fw as usize * 4;
                    stream_frame_payload(sub_frame, sub_alph, Some((fw, fh)), |_y, frow| {
                        line[left_off..right_off].copy_from_slice(frow);
                        shrinker.push_row(&line);
                    })?;
                    for _ in (fy + fh)..h {
                        shrinker.push_row(&bg_row);
                    }
                }
                return Ok(shrinker.finish());
            }

            Err(Error::Broken("VP8X container missing image bitstream".into()))
        }
        _ => Err(Error::Broken("unexpected WebP chunk".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, decode_shrunk, read_at};

    fn oracle_shrink(webp: &[u8], target: (u32, u32)) -> RgbaImage {
        let mut dec = image_webp::WebPDecoder::new(std::io::Cursor::new(webp)).expect("oracle open");
        let (w, h) = dec.dimensions();
        let has_alpha = dec.has_alpha();
        let mut buf = vec![0u8; w as usize * h as usize * if has_alpha { 4 } else { 3 }];
        dec.read_image(&mut buf).expect("oracle decode");
        let mut sh = Shrinker::new(w as usize, h as usize, target.0.min(w) as usize, target.1.min(h) as usize);
        if has_alpha {
            for row in buf.chunks_exact(w as usize * 4) {
                sh.push_row(row);
            }
        } else {
            let mut rgba = vec![255u8; w as usize * 4];
            for row in buf.chunks_exact(w as usize * 3) {
                for (i, rgb) in row.chunks_exact(3).enumerate() {
                    rgba[i * 4..i * 4 + 3].copy_from_slice(rgb);
                }
                sh.push_row(&rgba);
            }
        }
        sh.finish()
    }

    fn riff_chunk(fourcc: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + body.len() + (body.len() & 1));
        out.extend_from_slice(fourcc);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        if (body.len() & 1) != 0 {
            out.push(0);
        }
        out
    }

    fn wrap_riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut payload = b"WEBP".to_vec();
        for &(id, body) in chunks {
            payload.extend(riff_chunk(id, body));
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend(payload);
        out
    }

    fn u24(v: u32) -> [u8; 3] {
        let b = v.to_le_bytes();
        [b[0], b[1], b[2]]
    }

    /// Minimal RFC 6386 VP8 boolean encoder + intra-only lossy frame generator for deterministic tests
    /// (verified bit-by-bit against the independent `image-webp 0.2.4` decoder).
    struct BoolEnc {
        out: Vec<u8>,
        low: u32,
        range: u32,
        bits: i32,
    }
    impl BoolEnc {
        fn new() -> Self {
            Self { out: Vec::new(), low: 0, range: 255, bits: -24 }
        }
        fn put_bool(&mut self, bit: bool, prob: u8) {
            let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
            if bit {
                self.low += split;
                self.range -= split;
            } else {
                self.range = split;
            }
            while self.range < 128 {
                self.range <<= 1;
                if (self.low & 0x8000_0000) != 0 {
                    for b in self.out.iter_mut().rev() {
                        if *b != 255 {
                            *b += 1;
                            break;
                        }
                        *b = 0;
                    }
                }
                self.low <<= 1;
                self.bits += 1;
                if self.bits == 0 {
                    self.out.push((self.low >> 24) as u8);
                    self.low &= 0x00FF_FFFF;
                    self.bits = -8;
                }
            }
        }
        fn put_flag(&mut self, b: bool) {
            self.put_bool(b, 128);
        }
        fn put_lit(&mut self, v: u32, n: u32) {
            for i in (0..n).rev() {
                self.put_flag(((v >> i) & 1) != 0);
            }
        }
        fn put_tree(&mut self, tree: &[i8], probs: &[u8], sym: u8) {
            // Walk tree to find path to -sym
            let mut path = Vec::new();
            fn find(tree: &[i8], idx: usize, target: i8, path: &mut Vec<(usize, bool)>) -> bool {
                for bit in [false, true] {
                    let next = tree[idx + usize::from(bit)];
                    path.push((idx >> 1, bit));
                    if next == target {
                        return true;
                    }
                    if next > 0 && find(tree, next as usize, target, path) {
                        return true;
                    }
                    path.pop();
                }
                false
            }
            assert!(find(tree, 0, -(sym as i8), &mut path));
            for (pi, bit) in path {
                self.put_bool(bit, probs[pi]);
            }
        }
        fn finish(mut self) -> Vec<u8> {
            for _ in 0..32 {
                self.put_flag(false);
            }
            self.out
        }
    }

    /// Build a valid RFC 6386 VP8 lossy bitstream (DC_PRED + Y2/UV DC tokens + optional normal loop filter)
    /// where each macroblock gets a distinct Y/U/V value based on `(mbx, mby)`.
    fn build_vp8_lossy_chunk(w: u32, h: u32, lf_level: u32) -> Vec<u8> {
        let mb_w = (w as usize).div_ceil(16);
        let mb_h = (h as usize).div_ceil(16);
        let mut p0 = BoolEnc::new();
        p0.put_flag(false); // color_space
        p0.put_flag(false); // clamping
        p0.put_flag(false); // segmentation disabled
        p0.put_flag(false); // normal loop filter
        p0.put_lit(lf_level, 6);
        p0.put_lit(0, 3); // sharpness
        p0.put_flag(false); // lf deltas disabled
        p0.put_lit(0, 2); // 1 token partition
        p0.put_lit(10, 7); // y_ac_qi = 10
        for _ in 0..5 {
            p0.put_flag(false); // no q deltas
        }
        p0.put_flag(false); // refresh_entropy
        // No coeff prob updates
        for i in 0..4 {
            for j in 0..8 {
                for k in 0..3 {
                    for t in 0..11 {
                        p0.put_bool(false, vp8_tables::COEFF_UPDATE_PROBS[i][j][k][t]);
                    }
                }
            }
        }
        p0.put_flag(false); // mb_no_skip_coeff = false

        let mut p1 = BoolEnc::new();
        let mut top_y2 = vec![0usize; mb_w];
        let mut top_y1 = vec![0usize; mb_w * 4];
        let mut top_u = vec![0usize; mb_w * 2];
        let mut top_v = vec![0usize; mb_w * 2];

        let put_dc_only = |enc: &mut BoolEnc, plane: usize, start_idx: usize, ctx: usize, val: i32| -> bool {
            let probs = &vp8_tables::DEFAULT_COEFF_PROBS[plane];
            if val == 0 {
                enc.put_bool(false, probs[vp8_tables::COEFF_BANDS[start_idx]][ctx][0]); // EOB
                return false;
            }
            // Non-zero DC token (1..=4) then EOB
            let mag = val.unsigned_abs().min(4) as u8;
            enc.put_tree(&[-11, 2, -0, 4, -1, 6, 8, 12, -2, 10, -3, -4, 14, 16, -5, -6, 18, 20, -7, -8, -9, -10], &probs[vp8_tables::COEFF_BANDS[start_idx]][ctx], mag);
            enc.put_flag(val < 0);
            let next_ctx = if mag == 1 { 1 } else { 2 };
            enc.put_bool(false, probs[vp8_tables::COEFF_BANDS[start_idx + 1]][next_ctx][0]); // EOB
            true
        };

        for mby in 0..mb_h {
            let mut left_y2 = 0usize;
            let mut left_y1 = [0usize; 4];
            let mut left_u = [0usize; 2];
            let mut left_v = [0usize; 2];
            for mbx in 0..mb_w {
                p0.put_tree(&[-4, 2, 4, 6, -0, -1, -2, -3], &vp8_tables::KF_YMODE_PROBS, 0); // DC_PRED
                p0.put_tree(&[-0, 2, -1, 4, -2, -3], &vp8_tables::KF_UV_MODE_PROBS, 0); // DC_PRED
                let dc_y = if (mbx + mby) % 2 == 0 { 2 } else { -2 };
                let nz_y2 = put_dc_only(&mut p1, 1, 0, top_y2[mbx] + left_y2, dc_y);
                top_y2[mbx] = usize::from(nz_y2);
                left_y2 = usize::from(nz_y2);
                for by in 0..4 {
                    for bx in 0..4 {
                        let nz = put_dc_only(&mut p1, 0, 1, top_y1[mbx * 4 + bx] + left_y1[by], 0);
                        top_y1[mbx * 4 + bx] = usize::from(nz);
                        left_y1[by] = usize::from(nz);
                    }
                }
                for by in 0..2 {
                    for bx in 0..2 {
                        let nz = put_dc_only(&mut p1, 2, 0, top_u[mbx * 2 + bx] + left_u[by], if mbx % 2 == 0 { 3 } else { -2 });
                        top_u[mbx * 2 + bx] = usize::from(nz);
                        left_u[by] = usize::from(nz);
                    }
                }
                for by in 0..2 {
                    for bx in 0..2 {
                        let nz = put_dc_only(&mut p1, 2, 0, top_v[mbx * 2 + bx] + left_v[by], if mby % 2 == 0 { -3 } else { 2 });
                        top_v[mbx * 2 + bx] = usize::from(nz);
                        left_v[by] = usize::from(nz);
                    }
                }
            }
        }

        let part0 = p0.finish();
        let part1 = p1.finish();
        let tag = ((part0.len() as u32) << 5) | (1 << 4); // keyframe, show_frame=1
        let mut out = Vec::with_capacity(10 + part0.len() + part1.len());
        out.push((tag & 0xFF) as u8);
        out.push(((tag >> 8) & 0xFF) as u8);
        out.push(((tag >> 16) & 0xFF) as u8);
        out.extend_from_slice(&[0x9D, 0x01, 0x2A]);
        out.extend_from_slice(&(w as u16).to_le_bytes());
        out.extend_from_slice(&(h as u16).to_le_bytes());
        out.extend(part0);
        out.extend(part1);
        out
    }

    fn encode_vp8l(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image_webp::WebPEncoder::new(&mut out).encode(rgba, w, h, image_webp::ColorType::Rgba8).unwrap();
        out
    }

    /// T211: WebP variations — VP8L (gradients/palette/alpha triggering transforms), VP8 lossy (odd & non-16-multiple
    /// dims 37x53, 17x1, 1x17, 1x1 with loop filter), VP8X+ALPH (raw & lossless alpha), and ANIM/ANMF 2-frame (1st frame).
    #[test]
    fn t211_webp_format_variations_match_image_webp_oracle() {
        // 1. VP8L lossless with rich RGBA gradients & few-colour palette image (triggers Predictor/Color/SubtractGreen/ColorIndexing)
        for (label, w, h, palette_only) in [("vp8l_grad_64x48", 64u32, 48u32, false), ("vp8l_odd_53x37", 53, 37, false), ("vp8l_pal_48x40", 48, 40, true)] {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    if palette_only {
                        let c = match (x / 4 + y / 4) % 4 {
                            0 => [240u8, 40, 20, 255],
                            1 => [20, 200, 80, 200],
                            2 => [30, 60, 230, 128],
                            _ => [0, 0, 0, 0],
                        };
                        rgba.extend_from_slice(&c);
                    } else {
                        rgba.extend_from_slice(&[((x * 5 + y * 3) % 256) as u8, ((x * 2 + y * 7) % 256) as u8, ((x ^ y) * 9 % 256) as u8, if (x + y) % 5 == 0 { 0 } else { 200 }]);
                    }
                }
            }
            let webp = encode_vp8l(&rgba, w, h);
            let target = (w / 2, h / 2);
            let got = decode_shrunk(&webp, Kind::Webp, target).unwrap_or_else(|e| panic!("{label}: {e:?}"));
            let exp = oracle_shrink(&webp, target);
            let diff = got.as_raw().iter().zip(exp.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
            assert!(diff <= 1, "{label}: max diff vs image-webp oracle = {diff}");
        }

        // 2. VP8 lossy (with loop filter) across non-16-multiple and edge dimensions
        for (w, h, target) in [(64u32, 48u32, (32, 24)), (37, 53, (19, 27)), (17, 1, (9, 1)), (1, 17, (1, 9))] {
            let vp8_chunk = build_vp8_lossy_chunk(w, h, 20);
            let webp = wrap_riff(&[(b"VP8 ", &vp8_chunk)]);
            let got = decode_shrunk(&webp, Kind::Webp, target).unwrap_or_else(|e| panic!("vp8_{w}x{h}: {e:?}"));
            let exp = oracle_shrink(&webp, target);
            let diff = got.as_raw().iter().zip(exp.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
            assert!(diff <= 2, "vp8_{w}x{h}: max diff vs image-webp oracle = {diff}");
            assert!(got.pixels().all(|p| p.0[3] == 255), "opaque VP8 must emit A=255");
        }
        // 1x1 VP8 edge dimension (verify streaming VP8 decoder directly + read_at(None))
        {
            let vp8_1x1 = build_vp8_lossy_chunk(1, 1, 10);
            let webp = wrap_riff(&[(b"VP8 ", &vp8_1x1)]);
            let mut got_px = [0u8; 4];
            let dims = stream_frame_payload((*b"VP8 ", &vp8_1x1), None, Some((1, 1)), |_y, row| {
                got_px.copy_from_slice(row);
            })
            .expect("vp8 1x1");
            assert_eq!(dims, (1, 1));
            let exp = oracle_shrink(&webp, (1, 1));
            let diff = got_px.iter().zip(exp.get_pixel(0, 0).0).map(|(&a, b)| a.abs_diff(b)).max().unwrap_or(0);
            assert!(diff <= 2 && got_px[3] == 255, "vp8 1x1 diff={diff} px={got_px:?}");
        }

        // 3. VP8X + ALPH (uncompressed raw alpha & lossless VP8L-compressed alpha) + VP8 lossy
        for (alph_mode, filter) in [(0u8, 0u8), (0, 3), (1, 0)] {
            let (w, h) = (40u32, 32u32);
            let vp8_chunk = build_vp8_lossy_chunk(w, h, 10);
            let mut vp8x = vec![0u8; 10];
            vp8x[0] = 0x10; // ALPH flag
            vp8x[4..7].copy_from_slice(&u24(w - 1));
            vp8x[7..10].copy_from_slice(&u24(h - 1));
            let mut alph = vec![alph_mode | (filter << 2)];
            if alph_mode == 0 {
                // Raw alpha (for filter=3 gradient, encode trivial delta=0 after first pixel = 128)
                for y in 0..h {
                    for x in 0..w {
                        alph.push(if filter == 0 { if x < w / 3 { 0 } else if x < 2 * w / 3 { 128 } else { 255 } } else if x == 0 && y == 0 { 160 } else { 0 });
                    }
                }
            } else {
                // Lossless VP8L alpha: encode an RGBA image whose green channel holds alpha, strip 12-byte RIFF + 8-byte VP8L header + 5-byte VP8L signature
                let mut a_rgba = Vec::with_capacity((w * h * 4) as usize);
                for _y in 0..h {
                    for x in 0..w {
                        let a = if x < w / 3 { 0 } else if x < 2 * w / 3 { 128 } else { 255 };
                        a_rgba.extend_from_slice(&[0, a, 0, 255]);
                    }
                }
                let full_vp8l = encode_vp8l(&a_rgba, w, h);
                alph.extend_from_slice(&full_vp8l[25..]); // skip RIFF(12) + VP8L chunk hdr(8) + VP8L 5-byte header
            }
            let webp = wrap_riff(&[(b"VP8X", &vp8x), (b"ALPH", &alph), (b"VP8 ", &vp8_chunk)]);
            let got = decode_shrunk(&webp, Kind::Webp, (20, 16)).unwrap_or_else(|e| panic!("vp8x_alph_{alph_mode}_f{filter}: {e:?}"));
            let exp = oracle_shrink(&webp, (20, 16));
            let diff = got.as_raw().iter().zip(exp.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
            assert!(diff <= 2, "vp8x_alph_{alph_mode}_f{filter}: max diff vs oracle = {diff}");
        }

        // 4. ANIM / ANMF (2 frames; streaming decoder extracts 1st frame matching oracle)
        let (cw, ch) = (40u32, 32u32);
        let mut f1_rgba = Vec::with_capacity((cw * ch * 4) as usize);
        let mut f2_rgba = Vec::with_capacity((cw * ch * 4) as usize);
        for y in 0..ch {
            for x in 0..cw {
                f1_rgba.extend_from_slice(&[(x * 6) as u8, (y * 7) as u8, 200, 255]);
                f2_rgba.extend_from_slice(&[200, 10, 10, 255]);
            }
        }
        let f1_vp8l = encode_vp8l(&f1_rgba, cw, ch);
        let f2_vp8l = encode_vp8l(&f2_rgba, cw, ch);
        let make_anmf = |vp8l_riff: &[u8]| -> Vec<u8> {
            let mut b = vec![0u8; 16];
            b[6..9].copy_from_slice(&u24(cw - 1));
            b[9..12].copy_from_slice(&u24(ch - 1));
            b[12..15].copy_from_slice(&u24(100)); // 100 ms
            b.extend_from_slice(&vp8l_riff[12..]); // VP8L chunk
            b
        };
        let mut vp8x = vec![0u8; 10];
        vp8x[0] = 0x02; // ANIM flag
        vp8x[4..7].copy_from_slice(&u24(cw - 1));
        vp8x[7..10].copy_from_slice(&u24(ch - 1));
        let anim = [0u8; 6];
        let anmf1 = make_anmf(&f1_vp8l);
        let anmf2 = make_anmf(&f2_vp8l);
        let webp = wrap_riff(&[(b"VP8X", &vp8x), (b"ANIM", &anim), (b"ANMF", &anmf1), (b"ANMF", &anmf2)]);
        let got = decode_shrunk(&webp, Kind::Webp, (20, 16)).expect("anim 1st frame");
        let exp = oracle_shrink(&webp, (20, 16));
        let diff = got.as_raw().iter().zip(exp.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
        assert!(diff <= 1, "anim 1st frame max diff vs oracle = {diff}");
    }

    /// T212: Non-shrinking targets (`None` and `Some((500, 500))` on a 120x80 WebP) return native 120x80 matching oracle.
    #[test]
    fn t212_webp_not_smaller_and_none_return_native_size() {
        let (w, h) = (120u32, 80u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[(x * 2) as u8, (y * 3) as u8, 120, 220]);
            }
        }
        let webp = encode_vp8l(&rgba, w, h);
        assert_eq!(decode_shrunk(&webp, Kind::Webp, (500, 500)), Err(Error::NotSmaller));
        let full_none = read_at(&webp, None).expect("read_at None");
        let full_big = read_at(&webp, Some((500, 500))).expect("read_at 500x500");
        assert_eq!(full_none.dimensions(), (w, h));
        assert_eq!(full_big.dimensions(), (w, h));
        assert_eq!(full_none.as_raw(), &rgba);
        assert_eq!(full_big.as_raw(), &rgba);
    }
}
