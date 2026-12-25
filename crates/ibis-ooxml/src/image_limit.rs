// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one limit of the size of a picture the app makes (#350; #369; 2026-12-06 user: per side, no area limit): a picture, or the preview of a medical image, with a side over
//! [`MAX_SIDE`] (or 0) is not made: since K0298 (2026-12-23 user) a PNG or a JPEG over it is read shrunk while it is read, to [`fit_within`], and only a picture whose data cannot
//! fill the size it declares (a bomb) is refused. Every road that reads a picture asks this module (`readable_size`, `bytes_readable`) before anything is decoded.

/// The longest side a picture may have (16384: the biggest texture the machines have). Neither the width nor the height may be over it; the area is not limited (a picture inside the
/// limit has at most 16384 x 16384 pixels anyway).
pub const MAX_SIDE: u32 = 16384;

/// Whether a picture of `width` x `height` pixels is inside the limit: neither side 0, neither over [`MAX_SIDE`]. (Two comparisons of 32-bit numbers: nothing to overflow on a
/// 32-bit machine.)
pub fn within(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE
}

/// The size a picture's own header declares (the format is guessed from the bytes); nothing is decoded. `None` when the format has no header to read here (SVG, an unknown one).
pub fn declared_size(bytes: &[u8]) -> Option<(u32, u32)> {
    // decode-ok: the header's size only, no pixels (the limit asked before every decode).
    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Whether the picture in `bytes` may be decoded: its declared size is inside the limit, or it declares none that can be read (SVG, a format the decoders refuse themselves).
pub fn bytes_within(bytes: &[u8]) -> bool {
    declared_size(bytes).is_none_or(|(w, h)| within(w, h))
}

/// The size a picture over the limit is made at (K0298): its own shape, the longer side [`MAX_SIDE`] (the other at least 1). A size inside the limit is itself.
pub fn fit_within(width: u32, height: u32) -> (u32, u32) {
    if within(width, height) {
        return (width, height);
    }
    let scale = f64::from(MAX_SIDE) / f64::from(width.max(height).max(1));
    let side = |s: u32| ((f64::from(s) * scale).round() as u32).clamp(1, MAX_SIDE);
    (side(width), side(height))
}

/// The one gate of a picture's size (K0298, 2026-12-23 user): the size the picture's header declares when the app can read it — inside the limit, or over it and read shrunk while
/// it is read (a PNG's rows one at a time, a JPEG by the DCT: `ibis_pixels`), with data that can fill the size it declares (`can_fill`: a bomb, a huge size in a small file, cannot).
/// `None` for one that is refused, and for one that declares no size that can be read here (see `bytes_readable`).
pub fn readable_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (w, h) = declared_size(bytes)?;
    (within(w, h) || (w > 0 && h > 0 && shrinks_while_read(bytes) && can_fill(bytes, w, h))).then_some((w, h))
}

/// Whether the picture in `bytes` may be read (`readable_size`), or declares no size that can be read here (SVG, a format the decoders refuse themselves): the gate every road asks.
pub fn bytes_readable(bytes: &[u8]) -> bool {
    match declared_size(bytes) {
        None => true,
        Some(_) => readable_size(bytes).is_some(),
    }
}

/// Whether a picture over the limit is one that is read shrunk while it is read (the reader of `ibis_pixels`: PNG and JPEG; in the browser's build too, K0304).
fn shrinks_while_read(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// The most that deflate (RFC 1951) can shrink data by: 1032 to 1 (a run of a byte is a length of 258 for every two bits or so; zlib's "technical details", Mark Adler: "the
/// limit is 1032:1"). A PNG's image data (zlib, RFC 1950) cannot be less than its raw rows over this.
const DEFLATE_MAX_RATIO: u64 = 1032;

/// Whether the file can hold the pixels of the size it declares (K0298: the bomb is told by its data, not by its size).
/// * PNG: the IDAT chunks together are at least the raw pixel bytes (each row's samples, without the filter bytes) over [`DEFLATE_MAX_RATIO`].
/// * JPEG (Huffman, ITU-T T.81): every MCU codes at least one block, and every block at least its DC difference, a Huffman code of at least one bit (F.1.2.1; the first scan of a
///   progressive JPEG too, G.1.2.1); so the file has at least one bit for each MCU (the MCU is 8 x Hmax by 8 x Vmax pixels, A.2). An arithmetic-coded JPEG has no such bound: it is
///   not read over the limit.
fn can_fill(bytes: &[u8], width: u32, height: u32) -> bool {
    let (w, h) = (u64::from(width), u64::from(height));
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut at = 8usize;
        let (mut idat, mut bits_per_pixel) = (0u64, 0u64);
        while let Some(head) = bytes.get(at..at + 8) {
            let len = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
            let kind = &head[4..8];
            if kind == b"IHDR" {
                let Some(ihdr) = bytes.get(at + 8..at + 8 + 13) else { return false };
                let samples = match ihdr[9] {
                    0 | 3 => 1,
                    2 => 3,
                    4 => 2,
                    6 => 4,
                    _ => return false,
                };
                bits_per_pixel = samples * u64::from(ihdr[8]);
            } else if kind == b"IDAT" {
                idat += len;
            } else if kind == b"IEND" {
                break;
            }
            at = at.saturating_add(12).saturating_add(len as usize);
        }
        let raw = h * (w * bits_per_pixel).div_ceil(8);
        return bits_per_pixel > 0 && u128::from(idat) * u128::from(DEFLATE_MAX_RATIO) >= u128::from(raw);
    }
    // JPEG: the frame header (SOFn) gives the sampling factors.
    let mut at = 2usize;
    while let (Some(&0xFF), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let Some(len) = bytes.get(at + 2..at + 4).map(|l| usize::from(u16::from_be_bytes([l[0], l[1]]))) else { return false };
        match marker {
            // Huffman frames (baseline, extended, progressive, lossless, and their differential kinds).
            0xC0..=0xC3 | 0xC5..=0xC7 => {
                let Some(sof) = bytes.get(at + 4..at + 2 + len) else { return false };
                let Some(&count) = sof.get(5) else { return false };
                let factors = sof.get(6..6 + 3 * usize::from(count)).unwrap_or(&[]);
                if count == 0 || factors.len() != 3 * usize::from(count) {
                    return false;
                }
                let hmax = factors.chunks_exact(3).map(|c| u64::from(c[1] >> 4)).max().unwrap_or(0).max(1);
                let vmax = factors.chunks_exact(3).map(|c| u64::from(c[1] & 0x0F)).max().unwrap_or(0).max(1);
                let mcus = u128::from(w.div_ceil(8 * hmax)) * u128::from(h.div_ceil(8 * vmax));
                return (bytes.len() as u128) * 8 >= mcus;
            }
            // An arithmetic-coded frame, or the end of the header without a frame.
            0xC9..=0xCB | 0xCD..=0xCF | 0xD9 | 0xDA => return false,
            _ => at += 2 + len,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L01: the sides, each alone: 16384 passes, 16385 and 0 do not; the area is never a reason.
    #[test]
    fn l01_the_limit_is_per_side() {
        for (w, h) in [(16384, 1), (1, 16384), (16384, 16384), (1, 1), (8000, 16000)] {
            assert!(within(w, h), "{w}x{h}");
        }
        for (w, h) in [(16385, 1), (1, 16385), (16385, 16385), (20000, 1), (1, 20000), (0, 1), (1, 0), (u32::MAX, u32::MAX)] {
            assert!(!within(w, h), "{w}x{h}");
        }
    }

    /// #369 T15 (the web version, where `usize` is 32 bits): the judgement is of the sides alone (no product), so no size overflows it; what is inside the limit, made into RGBA bytes,
    /// fits a 32-bit `usize`.
    #[test]
    fn issue369_t15_the_judgement_does_not_overflow_on_32_bits() {
        assert!(!within(i32::MAX as u32, 1));
        assert!(!within(i32::MAX as u32, 2));
        assert!(!within(65535, 65535));
        assert!(!within(u32::MAX, u32::MAX));
        assert!(!within(0, 1) && !within(1, 0));
        assert!(within(16384, 16384) && !within(16384, 16385));
        assert!(u64::from(MAX_SIDE) * u64::from(MAX_SIDE) * 4 <= u64::from(u32::MAX), "the RGBA bytes of the biggest picture inside the limit fit a 32-bit usize");
    }

    /// L05 (the header's size is judged without decoding): a PNG whose IHDR says 20000 x 1 (and has no pixels) is refused, 16384 x 1 is not, and bytes that are no picture pass here
    /// (their decoder refuses them).
    #[test]
    fn l05_a_false_header_is_refused_without_decoding() {
        fn crc32(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for &b in bytes {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
                }
            }
            !crc
        }
        fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
            let mut c = (data.len() as u32).to_be_bytes().to_vec();
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            c.extend_from_slice(&body);
            c.extend_from_slice(&crc32(&body).to_be_bytes());
            c
        }
        // The signature, an IHDR that says `w` x `h` and the start of the pixel data (no pixels): all the header the size is read from.
        fn png_header(w: u32, h: u32) -> Vec<u8> {
            let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut ihdr = w.to_be_bytes().to_vec();
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
            b.extend_from_slice(&chunk(b"IHDR", &ihdr));
            b.extend_from_slice(&chunk(b"IDAT", &[]));
            b
        }
        assert!(!bytes_within(&png_header(20000, 1)));
        assert!(!bytes_within(&png_header(16385, 16385)));
        assert!(bytes_within(&png_header(16384, 1)));
        assert!(bytes_within(b"<svg/>"));
    }

    /// K0298: a picture over the limit is made at the limit, in its shape; one inside it is itself.
    #[test]
    fn k0298_fit_within_keeps_the_shape() {
        assert_eq!(fit_within(20000, 64), (16384, 52));
        assert_eq!(fit_within(64, 20000), (52, 16384));
        assert_eq!(fit_within(1_000_000, 1), (16384, 1));
        assert_eq!(fit_within(800, 600), (800, 600));
    }

    /// K0298: the gate tells a bomb by its data: a PNG that says 20000 x 20000 with a few bytes of image data, is refused; a real PNG over the limit is let through (on the native build).
    #[test]
    fn k0298_a_bomb_is_refused_by_its_data() {
        let mut bomb = png_header_for_test(20000, 20000);
        bomb.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
        assert!(!bytes_readable(&bomb));
        let mut wide = Vec::new();
        image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut wide), &vec![7u8; 40000], 20000, 2, image::ExtendedColorType::L8).unwrap();
        assert_eq!(readable_size(&wide), Some((20000, 2)));
    }

    fn png_header_for_test(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(&ihdr);
        b.extend_from_slice(&crc32_for_test(&ihdr).to_be_bytes());
        let idat = b"IDAT\x78\x9c\x63\x00\x00\x00\x01\x00\x01";
        b.extend_from_slice(&((idat.len() - 4) as u32).to_be_bytes());
        b.extend_from_slice(idat);
        b.extend_from_slice(&crc32_for_test(idat).to_be_bytes());
        b
    }

    fn crc32_for_test(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
}
