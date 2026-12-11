// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one limit of the size of a picture the app makes (#350; #369; 2026-12-06 user: per side, no area limit): a picture, or the preview of a medical image, with a side over
//! [`MAX_SIDE`] (or 0) is refused before anything is decoded. Every place that decodes a picture asks this module (`within`, or `bytes_within` for the bytes of a file).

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
}
