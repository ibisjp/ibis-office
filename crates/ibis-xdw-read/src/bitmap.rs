// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Device-independent bitmaps carried by EMF drawing records.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, RgbaImage, codecs::bmp::BmpDecoder};

use crate::scan_emf::{positive, word};
use crate::{Error, Result};

pub(crate) fn stretch_dib(record: &[u8]) -> Result<RgbaImage> {
    if word(record, 64)? != 0 || (word(record, 68)? as u32 >> 16) & 255 != 0xcc {
        return Err(Error::UnsupportedDrawing);
    }
    let image = dib(record, 48, 16_777_216)?;
    let (width, height) = image.dimensions();
    if word(record, 32)? != 0
        || word(record, 36)? != 0
        || positive(record, 40)? != width as usize
        || positive(record, 44)? != height as usize
    {
        return Err(Error::UnsupportedDrawing);
    }
    Ok(image)
}

pub(crate) fn dib(record: &[u8], at: usize, max_pixels: u64) -> Result<RgbaImage> {
    let subfield = |offset: usize, len: usize| {
        let start = positive(record, offset)?;
        let length = positive(record, len)?;
        record
            .get(start..start.checked_add(length).ok_or(Error::Invalid)?)
            .ok_or(Error::Invalid)
    };
    let info = subfield(at, at + 4)?;
    let bits = subfield(at + 8, at + 12)?;
    if word(info, 16)? == 2 && word(info, 14)? & 0xffff == 4 {
        return rle4(info, bits, max_pixels);
    }
    // limit-ok: the count was checked against the limits of the reader (`Error::Limit`) or the data's length above
    let mut dib = Vec::with_capacity(info.len() + bits.len());
    dib.extend_from_slice(info);
    dib.extend_from_slice(bits);
    let decoder =
        BmpDecoder::new_without_file_header(Cursor::new(dib)).map_err(|_| Error::Invalid)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > max_pixels {
        return Err(Error::Limit);
    }
    Ok(DynamicImage::from_decoder(decoder)
        .map_err(|_| Error::Invalid)?
        .into_rgba8())
}

fn rle4(info: &[u8], mut data: &[u8], budget: u64) -> Result<RgbaImage> {
    if word(info, 0)? != 40 {
        return Err(Error::UnsupportedDrawing);
    }
    let width = positive(info, 4)?;
    let height = positive(info, 8)?;
    let count = width.checked_mul(height).ok_or(Error::Limit)?;
    if count == 0 || count as u64 > budget {
        return Err(Error::Limit);
    }
    let entries = match positive(info, 32)? {
        0 => 16,
        n @ 1..=16 => n,
        _ => return Err(Error::Invalid),
    };
    let palette = info.get(40..40 + entries * 4).ok_or(Error::Invalid)?;
    // limit-ok: the count was checked against the limits of the reader (`Error::Limit`) or the data's length above
    let mut image = vec![0u8; count];
    let (mut x, mut y) = (0usize, 0usize);
    loop {
        let n = usize::from(crate::byte(&mut data)?);
        let value = crate::byte(&mut data)?;
        let (length, literal) = match (n, value) {
            (0, 0) => {
                x = 0;
                y += 1;
                continue;
            }
            (0, 1) => break,
            (0, 2) => {
                x += usize::from(crate::byte(&mut data)?);
                y += usize::from(crate::byte(&mut data)?);
                if x > width || y >= height {
                    return Err(Error::Invalid);
                }
                continue;
            }
            (0, n) => {
                let length = usize::from(n);
                let bytes = length.div_ceil(2).next_multiple_of(2);
                let (values, tail) = data.split_at_checked(bytes).ok_or(Error::Invalid)?;
                data = tail;
                (length, Some(values))
            }
            (n, _) => (n, None),
        };
        // Some writers encode the final padding nibble of an odd-width row.
        if y >= height || x > width || x + length > width.next_multiple_of(2) {
            return Err(Error::Invalid);
        }
        let row = (height - 1 - y) * width;
        for i in 0..length.min(width - x) {
            let pair = literal.map_or(value, |bytes| bytes[i / 2]);
            image[row + x + i] = if i % 2 == 0 { pair >> 4 } else { pair & 15 };
        }
        x += length;
    }
    // limit-ok: the count was checked against the limits of the reader (`Error::Limit`) or the data's length above
    let mut rgba = Vec::with_capacity(count * 4);
    for index in image {
        let at = usize::from(index) * 4;
        let bgra = palette.get(at..at + 4).ok_or(Error::Invalid)?;
        rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], 255]);
    }
    RgbaImage::from_raw(width as u32, height as u32, rgba).ok_or(Error::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_odd_width_rle4_padding() {
        let mut info = [0u8; 48];
        for (offset, value) in [(0, 40i32), (4, 3), (8, 1), (32, 2)] {
            info[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        info[46] = 255;
        let image = rle4(&info, &[4, 0x10, 0, 0, 0, 1], 3).unwrap();
        assert_eq!(
            image.into_raw(),
            [255, 0, 0, 255, 0, 0, 0, 255, 255, 0, 0, 255]
        );
        assert_eq!(rle4(&info, &[5, 0x10, 0, 1], 3), Err(Error::Invalid));
    }

    /// A record holding a DIB the way `dib(record, 0, ..)` reads it: the offsets and sizes of the header and of the bits, then both.
    fn dib_record(width: i32, height: i32, bit_count: u16, compression: u32, palette: &[[u8; 3]], masks: &[u32], bits: &[u8]) -> Vec<u8> {
        let mut info = Vec::new();
        for value in [40i32, width, height] {
            info.extend(value.to_le_bytes());
        }
        info.extend(1u16.to_le_bytes());
        info.extend(bit_count.to_le_bytes());
        info.extend(compression.to_le_bytes());
        info.extend(0u32.to_le_bytes());
        info.extend([0u8; 8]);
        info.extend((palette.len() as u32).to_le_bytes());
        info.extend(0u32.to_le_bytes());
        for mask in masks {
            info.extend(mask.to_le_bytes());
        }
        for [r, g, b] in palette {
            info.extend([*b, *g, *r, 0]);
        }
        let mut record = Vec::new();
        for value in [16u32, info.len() as u32, 16 + info.len() as u32, bits.len() as u32] {
            record.extend(value.to_le_bytes());
        }
        record.extend(info);
        record.extend(bits);
        record
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];

    /// The pixels of the image row by row, top row first.
    fn pixels(image: &RgbaImage) -> Vec<[u8; 4]> {
        image.pixels().map(|p| p.0).collect()
    }

    /// #254 C03: each form of DIB a DocuWorks EMF can carry decodes to the pixels written by hand: 1, 4, 8, 24 and 32 bits, RLE8, bottom-up and top-down rows, rows
    /// padded to four bytes (a width of 3), and a palette. 3 x 2 pixels, top row `R G B`, bottom row `B W R`.
    #[test]
    fn decodes_each_form_of_dib() {
        let expected = vec![RED, GREEN, BLUE, BLUE, WHITE, RED];
        let palette = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        // 8 bits, BI_RGB: a row is 3 bytes padded to 4; bottom row first.
        let bits8 = [2, 3, 0, 0, 0, 1, 2, 0];
        let image = dib(&dib_record(3, 2, 8, 0, &palette, &[], &bits8), 0, 100).unwrap();
        assert_eq!(pixels(&image), expected);
        // 4 bits: 3 pixels in 2 bytes, padded to 4.
        let bits4 = [0x23, 0x00, 0, 0, 0x01, 0x20, 0, 0];
        let image = dib(&dib_record(3, 2, 4, 0, &palette, &[], &bits4), 0, 100).unwrap();
        assert_eq!(pixels(&image), expected);
        // 1 bit: palette of two (black and white), pixels 0 1 0 on the top row, 1 1 0 below.
        let image = dib(&dib_record(3, 2, 1, 0, &[[0, 0, 0], [255, 255, 255]], &[], &[0b1100_0000, 0, 0, 0, 0b0100_0000, 0, 0, 0]), 0, 100).unwrap();
        let black = [0, 0, 0, 255];
        assert_eq!(pixels(&image), vec![black, WHITE, black, WHITE, WHITE, black]);
        // 24 bits (blue, green, red per pixel), a row of 9 bytes padded to 12; bottom row first.
        let bits24 = [255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0];
        let image = dib(&dib_record(3, 2, 24, 0, &[], &[], &bits24), 0, 100).unwrap();
        assert_eq!(pixels(&image), vec![RED, GREEN, BLUE, BLUE, WHITE, RED]);
        // The same with a negative height: the top row first.
        let top_down = [0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 0, 0];
        let image = dib(&dib_record(3, -2, 24, 0, &[], &[], &top_down), 0, 100).unwrap();
        assert_eq!(pixels(&image), vec![RED, GREEN, BLUE, BLUE, WHITE, RED]);
        // 32 bits (blue, green, red, unused): 2 x 1.
        let image = dib(&dib_record(2, 1, 32, 0, &[], &[], &[0, 0, 255, 0, 0, 255, 0, 0]), 0, 100).unwrap();
        assert_eq!(pixels(&image), vec![RED, GREEN]);
        // RLE8: bottom row first: 2 of index 2, 1 of 3 (end of line); then 1 of 0, 1 of 1, 1 of 2 as an absolute run of 3 (padded to a word); end of bitmap.
        let rle8 = [2, 2, 1, 3, 0, 0, 0, 3, 0, 1, 2, 0, 0, 1];
        let image = dib(&dib_record(3, 2, 8, 1, &palette, &[], &rle8), 0, 100).unwrap();
        assert_eq!(pixels(&image), vec![RED, GREEN, BLUE, BLUE, BLUE, WHITE]);
    }

    /// #254 C03 / C04: a DIB with more pixels than the budget, and an RLE4 one with a header that is not 40 bytes, are refused with the right error.
    #[test]
    fn refuses_dibs_it_cannot_read() {
        let big = dib_record(10, 10, 8, 0, &[[0, 0, 0]], &[], &[0; 100]);
        assert_eq!(dib(&big, 0, 50).err(), Some(Error::Limit));
        // RLE4 with a header that is not the 40 bytes of BITMAPINFOHEADER is unsupported.
        let mut rle4 = dib_record(2, 2, 4, 2, &[[0, 0, 0]; 2], &[], &[2, 0x11, 0, 1]);
        rle4[16..20].copy_from_slice(&108i32.to_le_bytes());
        assert_eq!(dib(&rle4, 0, 100).err(), Some(Error::UnsupportedDrawing));
    }

    #[test]
    fn decodes_bottom_up_dib_rows_from_record_offsets() {
        let mut record = vec![0; 128];
        for (offset, value) in [
            (40, 1i32),
            (44, 2),
            (48, 80),
            (52, 40),
            (56, 120),
            (60, 8),
            (68, 0x00cc_0020),
            (80, 40),
            (84, 1),
            (88, 2),
            (92, 0x0018_0001),
        ] {
            record[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        record[120..].copy_from_slice(&[255, 0, 0, 0, 0, 0, 255, 0]);
        let image = stretch_dib(&record).unwrap();
        assert_eq!(image.dimensions(), (1, 2));
        assert_eq!(image.into_raw(), [255, 0, 0, 255, 0, 0, 255, 255]);
        assert_eq!(stretch_dib(&record[..127]), Err(Error::Invalid));
    }
}
