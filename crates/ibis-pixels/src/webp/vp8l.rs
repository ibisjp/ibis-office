// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust RFC 9649 §3 streaming VP8L (Lossless WebP) decoder (#369 Stage 2).
//!
//! Decodes a VP8L bitstream row-by-row using a bounded LZ77 ring buffer (at most `MAX_RING_BYTES` = 8 MiB)
//! and streams all 4 inverse transforms (`ColorIndexing`, `SubtractGreen`, `ColorTransform`, `PredictorTransform`)
//! one scanline at a time (`O(width)` working rows), never allocating a full-frame RGBA buffer.

use crate::Error;

/// Maximum LZ77 history ring buffer size (8 MiB = 2,097,152 ARGB pixels: 524 full rows at 4000 px, 262 rows at 8000 px).
const MAX_RING_BYTES: usize = 8 << 20;
/// Maximum allowed bytes for a single VP8L transform/meta-prefix sub-image (16 MiB).
const MAX_SUBIMAGE_BYTES: usize = 16 << 20;

/// RFC 9649 §3.5.2.1 2D spatial distance lookup table (`(dx, dy)` for distance codes `1..=120`).
const DIST_MAP: [(i8, i8); 120] = [
    (0, 1), (1, 0), (1, 1), (-1, 1), (0, 2), (2, 0), (1, 2), (-1, 2), (2, 1), (-2, 1), (2, 2), (-2, 2),
    (0, 3), (3, 0), (1, 3), (-1, 3), (3, 1), (-3, 1), (2, 3), (-2, 3), (3, 2), (-3, 2), (0, 4), (4, 0),
    (1, 4), (-1, 4), (4, 1), (-4, 1), (3, 3), (-3, 3), (2, 4), (-2, 4), (4, 2), (-4, 2), (0, 5), (3, 4),
    (-3, 4), (4, 3), (-4, 3), (5, 0), (1, 5), (-1, 5), (5, 1), (-5, 1), (2, 5), (-2, 5), (5, 2), (-5, 2),
    (4, 4), (-4, 4), (3, 5), (-3, 5), (5, 3), (-5, 3), (0, 6), (6, 0), (1, 6), (-1, 6), (6, 1), (-6, 1),
    (2, 6), (-2, 6), (6, 2), (-6, 2), (4, 5), (-4, 5), (5, 4), (-5, 4), (3, 6), (-3, 6), (6, 3), (-6, 3),
    (0, 7), (7, 0), (1, 7), (-1, 7), (5, 5), (-5, 5), (7, 1), (-7, 1), (4, 6), (-4, 6), (6, 4), (-6, 4),
    (2, 7), (-2, 7), (7, 2), (-7, 2), (3, 7), (-3, 7), (7, 3), (-7, 3), (5, 6), (-5, 6), (6, 5), (-6, 5),
    (8, 0), (4, 7), (-4, 7), (7, 4), (-7, 4), (8, 1), (8, 2), (6, 6), (-6, 6), (8, 3), (5, 7), (-5, 7),
    (7, 5), (-7, 5), (8, 4), (6, 7), (-6, 7), (7, 6), (-7, 6), (8, 5), (7, 7), (-7, 7), (8, 6), (8, 7),
];

const CODE_LEN_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// LSB-first bitstream reader for VP8L.
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, buf: 0, bits: 0 }
    }

    #[inline]
    fn fill(&mut self) {
        while self.bits <= 56 && self.pos < self.data.len() {
            self.buf |= u64::from(self.data[self.pos]) << self.bits;
            self.bits += 8;
            self.pos += 1;
        }
    }

    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        if self.bits < n {
            self.fill();
            if self.bits < n {
                return Err(Error::Broken("truncated VP8L bitstream".into()));
            }
        }
        let val = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }

    #[inline]
    fn peek_bits(&mut self, n: u32) -> u32 {
        if self.bits < n {
            self.fill();
        }
        (self.buf & ((1u64 << n) - 1)) as u32
    }

    #[inline]
    fn consume(&mut self, n: u32) -> Result<(), Error> {
        if self.bits < n {
            self.fill();
            if self.bits < n {
                return Err(Error::Broken("truncated VP8L bitstream".into()));
            }
        }
        self.buf >>= n;
        self.bits -= n;
        Ok(())
    }
}

/// Two-level canonical Huffman table for LSB-first VP8L decoding (max code length 15 bits).
const ROOT_BITS: u32 = 9;
const ROOT_SIZE: usize = 1 << ROOT_BITS;

#[derive(Clone, Debug)]
enum HuffmanTree {
    Single(u16),
    Pair(u16, u16),
    Table {
        /// Packed entry: `(bits << 16) | symbol` for direct hits (`bits <= ROOT_BITS`),
        /// or `((sub_bits << 24) | 0x8000_0000 | sub_offset)` for 2nd-level subtable pointers.
        root: Vec<u32>,
        sub: Vec<u32>,
    },
}

impl HuffmanTree {
    fn from_code_lengths(lengths: &[u8]) -> Result<Self, Error> {
        let mut counts = [0u32; 16];
        let mut non_zero = 0usize;
        let mut last_sym = 0u16;
        let mut max_bits = 0u32;
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 15 {
                return Err(Error::Broken("VP8L Huffman code length > 15".into()));
            }
            if len > 0 {
                counts[usize::from(len)] += 1;
                non_zero += 1;
                last_sym = sym as u16;
                max_bits = max_bits.max(u32::from(len));
            }
        }
        if non_zero == 0 {
            return Err(Error::Broken("empty VP8L Huffman tree".into()));
        }
        if non_zero == 1 {
            if lengths[usize::from(last_sym)] != 1 {
                return Err(Error::Broken("invalid single-symbol VP8L Huffman code length".into()));
            }
            return Ok(Self::Single(last_sym));
        }

        // Canonical prefix code assignment and Kraft inequality check.
        let mut next_code = [0u32; 16];
        let mut code = 0u32;
        for bits in 1..=15usize {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }
        // Complete prefix tree check (RFC 9649 §3.5.2.2).
        let final_code = code + counts[15];
        if final_code != (1u32 << 15) {
            return Err(Error::Broken("incomplete or oversubscribed VP8L Huffman tree".into()));
        }

        let mut root = vec![0u32; ROOT_SIZE];
        let mut sub = Vec::new();

        // Determine per-root-bucket max secondary length for codes > ROOT_BITS.
        let mut sub_max = [0u8; ROOT_SIZE];
        // limit-ok: lengths.len() <= 2328 (VP8L max alphabet 256 + 24 + 2^11)
        let mut assigned = Vec::with_capacity(non_zero);
        for (sym, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let l = usize::from(len);
            let c = next_code[l];
            next_code[l] += 1;
            let rev = reverse_bits(c, l as u32);
            assigned.push((sym as u16, len, rev));
            if l as u32 > ROOT_BITS {
                let bucket = (rev as usize) & (ROOT_SIZE - 1);
                sub_max[bucket] = sub_max[bucket].max(len - ROOT_BITS as u8);
            }
        }

        // Allocate 2nd-level subtables.
        let mut sub_offsets = [0usize; ROOT_SIZE];
        for bucket in 0..ROOT_SIZE {
            let sb = u32::from(sub_max[bucket]);
            if sb > 0 {
                let off = sub.len();
                sub_offsets[bucket] = off;
                // limit-ok: at most ROOT_SIZE (512) buckets, each sb <= 6 (<= 64 entries)
                sub.resize(off + (1usize << sb), 0);
                root[bucket] = 0x8000_0000 | (sb << 24) | (off as u32);
            }
        }

        // Populate root and secondary tables.
        for (sym, len, rev) in assigned {
            let l = u32::from(len);
            if l <= ROOT_BITS {
                let entry = (l << 16) | u32::from(sym);
                let step = 1usize << l;
                let mut idx = rev as usize;
                while idx < ROOT_SIZE {
                    root[idx] = entry;
                    idx += step;
                }
            } else {
                let bucket = (rev as usize) & (ROOT_SIZE - 1);
                let sb = u32::from(sub_max[bucket]);
                let rem_bits = l - ROOT_BITS;
                let entry = (rem_bits << 16) | u32::from(sym);
                let off = sub_offsets[bucket];
                let size = 1usize << sb;
                let step = 1usize << rem_bits;
                let mut idx = (rev >> ROOT_BITS) as usize;
                while idx < size {
                    sub[off + idx] = entry;
                    idx += step;
                }
            }
        }

        let _ = max_bits;
        Ok(Self::Table { root, sub })
    }

    #[inline]
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, Error> {
        match self {
            Self::Single(sym) => Ok(*sym),
            Self::Pair(s0, s1) => Ok(if br.read_bits(1)? == 0 { *s0 } else { *s1 }),
            Self::Table { root, sub } => {
                let bits = br.peek_bits(ROOT_BITS) as usize;
                let entry = root[bits];
                if (entry & 0x8000_0000) == 0 {
                    let len = (entry >> 16) & 0xFF;
                    if len == 0 {
                        return Err(Error::Broken("invalid VP8L Huffman code".into()));
                    }
                    br.consume(len)?;
                    Ok((entry & 0xFFFF) as u16)
                } else {
                    br.consume(ROOT_BITS)?;
                    let sb = (entry >> 24) & 0x7F;
                    let off = (entry & 0x00FF_FFFF) as usize;
                    let sub_idx = br.peek_bits(sb) as usize;
                    let sub_entry = sub[off + sub_idx];
                    let len = (sub_entry >> 16) & 0xFF;
                    if len == 0 {
                        return Err(Error::Broken("invalid VP8L secondary Huffman code".into()));
                    }
                    br.consume(len)?;
                    Ok((sub_entry & 0xFFFF) as u16)
                }
            }
        }
    }
}

#[inline]
fn reverse_bits(mut val: u32, n: u32) -> u32 {
    let mut out = 0u32;
    for _ in 0..n {
        out = (out << 1) | (val & 1);
        val >>= 1;
    }
    out
}

fn read_huffman_tree(br: &mut BitReader<'_>, alphabet_size: usize) -> Result<HuffmanTree, Error> {
    let is_simple = br.read_bits(1)?;
    if is_simple != 0 {
        let num_symbols = br.read_bits(1)? + 1;
        let is_first_8bits = br.read_bits(1)?;
        let sym0 = br.read_bits(if is_first_8bits != 0 { 8 } else { 1 })? as usize;
        if sym0 >= alphabet_size {
            return Err(Error::Broken("VP8L simple Huffman symbol out of range".into()));
        }
        if num_symbols == 1 {
            return Ok(HuffmanTree::Single(sym0 as u16));
        }
        let sym1 = br.read_bits(8)? as usize;
        if sym1 >= alphabet_size {
            return Err(Error::Broken("VP8L simple 2-symbol Huffman invalid".into()));
        }
        // RFC 9649 §3.5.2.2: bit 0 always maps to sym0 and bit 1 to sym1 regardless of symbol order.
        return Ok(HuffmanTree::Pair(sym0 as u16, sym1 as u16));
    }

    let num_code_lengths = br.read_bits(4)? as usize + 4;
    let mut cl_lengths = [0u8; 19];
    for &slot in CODE_LEN_ORDER.iter().take(num_code_lengths) {
        cl_lengths[slot] = br.read_bits(3)? as u8;
    }
    let cl_tree = HuffmanTree::from_code_lengths(&cl_lengths)?;

    let max_symbol = if br.read_bits(1)? != 0 {
        let len_nbits = 2 + 2 * br.read_bits(3)?;
        let m = 2 + br.read_bits(len_nbits)? as usize;
        if m > alphabet_size {
            return Err(Error::Broken("VP8L max_symbol exceeds alphabet size".into()));
        }
        m
    } else {
        alphabet_size
    };

    // limit-ok: alphabet_size <= 2328 (VP8L max 256 + 24 + 2^11)
    let mut lengths = vec![0u8; alphabet_size];
    let mut prev_len = 8u8;
    let mut sym = 0usize;
    let mut decoded_symbols = 0usize;
    while sym < alphabet_size && decoded_symbols < max_symbol {
        let code = cl_tree.decode(br)?;
        decoded_symbols += 1;
        match code {
            0..=15 => {
                lengths[sym] = code as u8;
                sym += 1;
                if code != 0 {
                    prev_len = code as u8;
                }
            }
            16 => {
                let repeat = 3 + br.read_bits(2)? as usize;
                if sym + repeat > alphabet_size {
                    return Err(Error::Broken("VP8L Huffman repeat overflow".into()));
                }
                for _ in 0..repeat {
                    lengths[sym] = prev_len;
                    sym += 1;
                }
            }
            17 => {
                let repeat = 3 + br.read_bits(3)? as usize;
                if sym + repeat > alphabet_size {
                    return Err(Error::Broken("VP8L Huffman zero repeat overflow".into()));
                }
                sym += repeat;
            }
            18 => {
                let repeat = 11 + br.read_bits(7)? as usize;
                if sym + repeat > alphabet_size {
                    return Err(Error::Broken("VP8L Huffman long zero repeat overflow".into()));
                }
                sym += repeat;
            }
            _ => return Err(Error::Broken("invalid VP8L code-length symbol".into())),
        }
    }
    HuffmanTree::from_code_lengths(&lengths)
}

#[inline]
fn decode_lz77_prefix(br: &mut BitReader<'_>, code: u32) -> Result<usize, Error> {
    if code < 4 {
        Ok((code + 1) as usize)
    } else {
        let extra = (code - 2) >> 1;
        let offset = (2 + (code & 1)) << extra;
        let bits = br.read_bits(extra)?;
        Ok((offset + bits + 1) as usize)
    }
}

struct PrefixGroup {
    green: HuffmanTree,
    red: HuffmanTree,
    blue: HuffmanTree,
    alpha: HuffmanTree,
    dist: HuffmanTree,
}

impl PrefixGroup {
    fn read(br: &mut BitReader<'_>, cache_bits: u32) -> Result<Self, Error> {
        let green_size = 256 + 24 + if cache_bits > 0 { 1usize << cache_bits } else { 0 };
        Ok(Self {
            green: read_huffman_tree(br, green_size)?,
            red: read_huffman_tree(br, 256)?,
            blue: read_huffman_tree(br, 256)?,
            alpha: read_huffman_tree(br, 256)?,
            dist: read_huffman_tree(br, 40)?,
        })
    }
}

struct ImageStreamState {
    width: usize,
    height: usize,
    cache_bits: u32,
    color_cache: Vec<u32>,
    meta_bits: u32,
    meta_w: usize,
    meta_img: Vec<u16>,
    groups: Vec<PrefixGroup>,
    ring: Vec<u32>,
    ring_pos: usize,
    emitted: usize,
    pending_copy_len: usize,
    pending_copy_dist: usize,
}

impl ImageStreamState {
    fn read_header(br: &mut BitReader<'_>, width: usize, height: usize, allow_meta: bool) -> Result<Self, Error> {
        let cache_bits = if br.read_bits(1)? != 0 {
            let b = br.read_bits(4)?;
            if !(1..=11).contains(&b) {
                return Err(Error::Broken(format!("invalid VP8L color cache bits {b}")));
            }
            b
        } else {
            0
        };
        let color_cache = if cache_bits > 0 { vec![0u32; 1usize << cache_bits] } else { Vec::new() };

        let mut meta_bits = 0u32;
        let mut meta_w = 0usize;
        let mut meta_img = Vec::new();
        let mut num_groups = 1usize;

        if allow_meta && br.read_bits(1)? != 0 {
            meta_bits = br.read_bits(3)? + 2;
            meta_w = div_ceil_pow2(width, meta_bits);
            let meta_h = div_ceil_pow2(height, meta_bits);
            let raw = decode_subimage(br, meta_w, meta_h)?;
            let mut max_g = 0u16;
            // limit-ok: meta-prefix sub-image already bounded by MAX_SUBIMAGE_BYTES in decode_subimage
            meta_img = Vec::with_capacity(raw.len());
            for px in raw {
                let g = ((px >> 8) & 0xFFFF) as u16;
                max_g = max_g.max(g);
                meta_img.push(g);
            }
            num_groups = usize::from(max_g) + 1;
            if num_groups > 65536 {
                return Err(Error::Broken("too many VP8L meta-prefix groups".into()));
            }
        }

        // limit-ok: bounded upfront capacity; grows on demand up to 65536 only as bitstream supplies valid groups
        let mut groups = Vec::with_capacity(num_groups.min(256));
        for _ in 0..num_groups {
            groups.push(PrefixGroup::read(br, cache_bits)?);
        }

        let total_px = width.checked_mul(height).ok_or(Error::TooLarge)?;
        let ring_cap = total_px.min(MAX_RING_BYTES / 4).max(width.saturating_mul(16).min(total_px)).max(1);
        // limit-ok: bounded by MAX_RING_BYTES (8 MiB) or 16 scanlines of an image_limit-checked width
        let ring = vec![0u32; ring_cap];

        Ok(Self {
            width,
            height,
            cache_bits,
            color_cache,
            meta_bits,
            meta_w,
            meta_img,
            groups,
            ring,
            ring_pos: 0,
            emitted: 0,
            pending_copy_len: 0,
            pending_copy_dist: 0,
        })
    }

    #[inline]
    fn group_at(&self, x: usize, y: usize) -> &PrefixGroup {
        if self.meta_bits == 0 {
            &self.groups[0]
        } else {
            let idx = (y >> self.meta_bits) * self.meta_w + (x >> self.meta_bits);
            &self.groups[usize::from(self.meta_img[idx])]
        }
    }

    #[inline]
    fn push_pixel(&mut self, px: u32, out_row: &mut [u32], x: usize) {
        out_row[x] = px;
        self.ring[self.ring_pos] = px;
        self.ring_pos += 1;
        if self.ring_pos == self.ring.len() {
            self.ring_pos = 0;
        }
        self.emitted += 1;
        if self.cache_bits > 0 {
            let key = (px.wrapping_mul(0x1E35_A7BD)) >> (32 - self.cache_bits);
            self.color_cache[key as usize] = px;
        }
    }

    /// Decode one scanline of `self.width` ARGB pixels into `out_row`.
    fn decode_row(&mut self, br: &mut BitReader<'_>, y: usize, out_row: &mut [u32]) -> Result<(), Error> {
        let mut x = 0usize;
        let w = self.width;
        let ring_len = self.ring.len();
        while x < w {
            if self.pending_copy_len > 0 {
                let take = self.pending_copy_len.min(w - x);
                let dist = self.pending_copy_dist;
                for _ in 0..take {
                    let src_idx = if self.ring_pos >= dist {
                        self.ring_pos - dist
                    } else {
                        self.ring_pos + ring_len - dist
                    };
                    let px = self.ring[src_idx];
                    self.push_pixel(px, out_row, x);
                    x += 1;
                }
                self.pending_copy_len -= take;
                continue;
            }

            let sym = self.group_at(x, y).green.decode(br)? as u32;
            if sym < 256 {
                let g = sym;
                let group = self.group_at(x, y);
                let r = u32::from(group.red.decode(br)?);
                let b = u32::from(group.blue.decode(br)?);
                let a = u32::from(group.alpha.decode(br)?);
                let px = (a << 24) | (r << 16) | (g << 8) | b;
                self.push_pixel(px, out_row, x);
                x += 1;
            } else if sym < 256 + 24 {
                let len = decode_lz77_prefix(br, sym - 256)?;
                let dist_sym = u32::from(self.group_at(x, y).dist.decode(br)?);
                let dist_code = decode_lz77_prefix(br, dist_sym)?;
                let dist = if dist_code <= 120 {
                    let (dx, dy) = DIST_MAP[dist_code - 1];
                    let d = (dy as isize) * (w as isize) + (dx as isize);
                    if d < 1 { 1usize } else { d as usize }
                } else {
                    dist_code - 120
                };
                if dist == 0 || dist > self.emitted {
                    return Err(Error::Broken("VP8L LZ77 back-reference before start of image".into()));
                }
                if dist > ring_len {
                    // Valid VP8L back-reference deeper than our 8 MiB ring window (D1): fall back safely.
                    return Err(Error::Unsupported);
                }
                let remaining_pixels = self.width * self.height - self.emitted;
                if len > remaining_pixels {
                    return Err(Error::Broken("VP8L LZ77 copy overflows image".into()));
                }
                self.pending_copy_len = len;
                self.pending_copy_dist = dist;
            } else {
                let cache_idx = (sym - 256 - 24) as usize;
                if cache_idx >= self.color_cache.len() {
                    return Err(Error::Broken("VP8L color cache index out of bounds".into()));
                }
                let px = self.color_cache[cache_idx];
                self.push_pixel(px, out_row, x);
                x += 1;
            }
        }
        Ok(())
    }
}

#[inline]
fn div_ceil_pow2(n: usize, bits: u32) -> usize {
    (n + (1usize << bits) - 1) >> bits
}

fn decode_subimage(br: &mut BitReader<'_>, w: usize, h: usize) -> Result<Vec<u32>, Error> {
    let bytes = w.checked_mul(h).and_then(|n| n.checked_mul(4)).ok_or(Error::TooLarge)?;
    if bytes > MAX_SUBIMAGE_BYTES {
        return Err(Error::Unsupported);
    }
    let mut state = ImageStreamState::read_header(br, w, h, false)?;
    // limit-ok: bounded by MAX_SUBIMAGE_BYTES (16 MiB) above
    let mut out = vec![0u32; w * h];
    for y in 0..h {
        state.decode_row(br, y, &mut out[y * w..(y + 1) * w])?;
    }
    Ok(out)
}

enum Transform {
    Predictor { size_bits: u32, sub_w: usize, data: Vec<u32>, prev_row: Vec<u32> },
    Color { size_bits: u32, sub_w: usize, data: Vec<u32> },
    SubtractGreen,
    ColorIndexing { width_bits: u32, orig_w: usize, palette: [u32; 256], unpack_buf: Vec<u32> },
}

#[inline]
fn add_argb(a: u32, b: u32) -> u32 {
    let lo = (a & 0x00FF_00FF).wrapping_add(b & 0x00FF_00FF) & 0x00FF_00FF;
    let hi = ((a >> 8) & 0x00FF_00FF).wrapping_add((b >> 8) & 0x00FF_00FF) & 0x00FF_00FF;
    lo | (hi << 8)
}

#[inline]
fn average2(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xFEFE_FEFE) >> 1) + (a & b)
}

#[inline]
fn select_predictor(l: u32, t: u32, tl: u32) -> u32 {
    let mut pa = 0i32;
    let mut pb = 0i32;
    for shift in [0, 8, 16, 24] {
        let lv = ((l >> shift) & 0xFF) as i32;
        let tv = ((t >> shift) & 0xFF) as i32;
        let tlv = ((tl >> shift) & 0xFF) as i32;
        let p = lv + tv - tlv;
        pa += (p - lv).abs();
        pb += (p - tv).abs();
    }
    // RFC 9649 §3.4.1: ties (`pL == pT`) choose `T`.
    if pa < pb { l } else { t }
}

#[inline]
fn clamp_add_subtract_full(l: u32, t: u32, tl: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0, 8, 16, 24] {
        let v = (((l >> shift) & 0xFF) as i32 + ((t >> shift) & 0xFF) as i32 - ((tl >> shift) & 0xFF) as i32).clamp(0, 255) as u32;
        out |= v << shift;
    }
    out
}

#[inline]
fn clamp_add_subtract_half(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0, 8, 16, 24] {
        let av = ((a >> shift) & 0xFF) as i32;
        let bv = ((b >> shift) & 0xFF) as i32;
        let v = (av + (av - bv) / 2).clamp(0, 255) as u32;
        out |= v << shift;
    }
    out
}

#[inline]
fn color_transform_delta(t: i8, c: u8) -> i32 {
    (i32::from(t) * i32::from(c as i8)) >> 5
}

/// Streaming VP8L decoder that yields one ARGB (`u32`) scanline per call to `next_row`.
pub(crate) struct Vp8lStream<'a> {
    pub width: u32,
    pub height: u32,
    br: BitReader<'a>,
    transforms: Vec<Transform>,
    state: ImageStreamState,
    coded_w: usize,
    row_buf: Vec<u32>,
    next_y: usize,
}

impl<'a> Vp8lStream<'a> {
    /// Parse a standalone VP8L chunk (starts with 0x2F signature + 14-bit width/height header).
    pub(crate) fn new(chunk: &'a [u8]) -> Result<Self, Error> {
        if chunk.len() < 5 || chunk[0] != 0x2F {
            return Err(Error::Broken("missing VP8L signature".into()));
        }
        let header = u32::from_le_bytes([chunk[1], chunk[2], chunk[3], chunk[4]]);
        let width = (header & 0x3FFF) + 1;
        let height = ((header >> 14) & 0x3FFF) + 1;
        let version = (header >> 29) & 0x07;
        if version != 0 {
            return Err(Error::Broken(format!("unsupported VP8L version {version}")));
        }
        if !ibis_ooxml::image_limit::within(width, height) {
            return Err(Error::TooLarge);
        }
        Self::from_raw(&chunk[5..], width, height)
    }

    /// Parse a headerless VP8L stream with externally supplied dimensions (used for lossless `ALPH` chunks).
    pub(crate) fn from_raw(payload: &'a [u8], width: u32, height: u32) -> Result<Self, Error> {
        if !ibis_ooxml::image_limit::within(width, height) {
            return Err(Error::TooLarge);
        }
        let mut br = BitReader::new(payload);
        let mut cur_w = width as usize;
        let h = height as usize;
        let mut transforms = Vec::new();
        let mut seen = [false; 4];

        while br.read_bits(1)? != 0 {
            let kind = br.read_bits(2)? as usize;
            if seen[kind] {
                return Err(Error::Broken("duplicate VP8L transform".into()));
            }
            seen[kind] = true;
            match kind {
                0 => {
                    let size_bits = br.read_bits(3)? + 2;
                    let sub_w = div_ceil_pow2(cur_w, size_bits);
                    let sub_h = div_ceil_pow2(h, size_bits);
                    let data = decode_subimage(&mut br, sub_w, sub_h)?;
                    // limit-ok: one ARGB scanline of image_limit-checked width
                    transforms.push(Transform::Predictor { size_bits, sub_w, data, prev_row: vec![0u32; cur_w] });
                }
                1 => {
                    let size_bits = br.read_bits(3)? + 2;
                    let sub_w = div_ceil_pow2(cur_w, size_bits);
                    let sub_h = div_ceil_pow2(h, size_bits);
                    let data = decode_subimage(&mut br, sub_w, sub_h)?;
                    transforms.push(Transform::Color { size_bits, sub_w, data });
                }
                2 => {
                    transforms.push(Transform::SubtractGreen);
                }
                3 => {
                    let table_size = br.read_bits(8)? as usize + 1;
                    let raw_pal = decode_subimage(&mut br, table_size, 1)?;
                    let mut palette = [0u32; 256];
                    let mut acc = 0u32;
                    for (i, &p) in raw_pal.iter().enumerate() {
                        acc = add_argb(acc, p);
                        palette[i] = acc;
                    }
                    let width_bits = if table_size <= 2 {
                        3
                    } else if table_size <= 4 {
                        2
                    } else if table_size <= 16 {
                        1
                    } else {
                        0
                    };
                    let orig_w = cur_w;
                    cur_w = div_ceil_pow2(orig_w, width_bits);
                    // limit-ok: one ARGB scanline of image_limit-checked width
                    transforms.push(Transform::ColorIndexing { width_bits, orig_w, palette, unpack_buf: vec![0u32; orig_w] });
                }
                _ => unreachable!(),
            }
        }

        let state = ImageStreamState::read_header(&mut br, cur_w, h, true)?;
        // limit-ok: one ARGB scanline of image_limit-checked width
        let row_buf = vec![0u32; width as usize];
        Ok(Self { width, height, br, transforms, state, coded_w: cur_w, row_buf, next_y: 0 })
    }

    /// Decode the next scanline as ARGB (`0xAARRGGBB`) slice of length `self.width`.
    pub(crate) fn next_argb_row(&mut self) -> Result<&[u32], Error> {
        let y = self.next_y;
        if y >= self.height as usize {
            return Err(Error::Broken("VP8L row read past height".into()));
        }
        let mut active_w = self.coded_w;
        self.state.decode_row(&mut self.br, y, &mut self.row_buf[..active_w])?;

        // Apply inverse transforms in reverse order on this single scanline.
        for t in self.transforms.iter_mut().rev() {
            match t {
                Transform::SubtractGreen => {
                    for px in &mut self.row_buf[..active_w] {
                        let a = *px & 0xFF00_0000;
                        let g = ((*px >> 8) & 0xFF) as u8;
                        let r = (((*px >> 16) & 0xFF) as u8).wrapping_add(g);
                        let b = ((*px & 0xFF) as u8).wrapping_add(g);
                        *px = a | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
                    }
                }
                Transform::Color { size_bits, sub_w, data } => {
                    let row_off = (y >> *size_bits) * *sub_w;
                    for (x, px) in self.row_buf[..active_w].iter_mut().enumerate() {
                        let cte = data[row_off + (x >> *size_bits)];
                        let g2r = (cte & 0xFF) as i8;
                        let g2b = ((cte >> 8) & 0xFF) as i8;
                        let r2b = ((cte >> 16) & 0xFF) as i8;
                        let a = *px & 0xFF00_0000;
                        let r = ((*px >> 16) & 0xFF) as u8;
                        let g = ((*px >> 8) & 0xFF) as u8;
                        let b = (*px & 0xFF) as u8;
                        let nr = r.wrapping_add(color_transform_delta(g2r, g) as u8);
                        let nb = b.wrapping_add(color_transform_delta(g2b, g) as u8).wrapping_add(color_transform_delta(r2b, nr) as u8);
                        *px = a | (u32::from(nr) << 16) | (u32::from(g) << 8) | u32::from(nb);
                    }
                }
                Transform::Predictor { size_bits, sub_w, data, prev_row } => {
                    let row_off = (y >> *size_bits) * *sub_w;
                    let w = active_w;
                    for x in 0..w {
                        let pred = if y == 0 && x == 0 {
                            0xFF00_0000
                        } else if y == 0 {
                            self.row_buf[x - 1]
                        } else if x == 0 {
                            prev_row[0]
                        } else {
                            let mode = (data[row_off + (x >> *size_bits)] >> 8) & 0xFF;
                            let l = self.row_buf[x - 1];
                            let t = prev_row[x];
                            let tl = prev_row[x - 1];
                            // RFC 9649 §3.4.1: at x == w - 1, TR wraps to the first pixel of the current row.
                            let tr = if x + 1 < w { prev_row[x + 1] } else { self.row_buf[0] };
                            match mode {
                                0 => 0xFF00_0000,
                                1 => l,
                                2 => t,
                                3 => tr,
                                4 => tl,
                                5 => average2(average2(l, tr), t),
                                6 => average2(l, tl),
                                7 => average2(l, t),
                                8 => average2(tl, t),
                                9 => average2(t, tr),
                                10 => average2(average2(l, tl), average2(t, tr)),
                                11 => select_predictor(l, t, tl),
                                12 => clamp_add_subtract_full(l, t, tl),
                                13 => clamp_add_subtract_half(average2(l, t), tl),
                                _ => return Err(Error::Broken(format!("invalid VP8L predictor mode {mode}"))),
                            }
                        };
                        self.row_buf[x] = add_argb(self.row_buf[x], pred);
                    }
                    prev_row[..w].copy_from_slice(&self.row_buf[..w]);
                }
                Transform::ColorIndexing { width_bits, orig_w, palette, unpack_buf } => {
                    if *width_bits == 0 {
                        for px in &mut self.row_buf[..*orig_w] {
                            let idx = ((*px >> 8) & 0xFF) as usize;
                            *px = palette[idx];
                        }
                    } else {
                        let bpp = 8u32 >> *width_bits;
                        let mask = (1u32 << bpp) - 1;
                        let per_px = 1usize << *width_bits;
                        for x in 0..*orig_w {
                            let packed = (self.row_buf[x >> *width_bits] >> 8) & 0xFF;
                            let shift = ((x & (per_px - 1)) as u32) * bpp;
                            let idx = ((packed >> shift) & mask) as usize;
                            unpack_buf[x] = palette[idx];
                        }
                        self.row_buf[..*orig_w].copy_from_slice(&unpack_buf[..*orig_w]);
                    }
                    active_w = *orig_w;
                }
            }
        }

        self.next_y += 1;
        Ok(&self.row_buf[..self.width as usize])
    }
}
