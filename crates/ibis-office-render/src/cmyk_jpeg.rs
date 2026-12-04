// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A CMYK or YCCK JPEG (four components) as an sRGB picture.
//!
//! The four planes are read as they are (`zune-jpeg`, the decoder the `image` crate uses, asked for the picture's own colour
//! space), made into inks, and the CMYK converter in use turns the inks into sRGB: the ICC profile the user chose, or the open
//! model of `ibis_doc_model::OpenCmykConverter`. Photoshop and most other programs write such a JPEG with an Adobe `APP14`
//! marker and the inks inverted (255 is no ink): transform 0 is CMYK, transform 2 is YCCK (the first three planes are YCbCr
//! of the inverted inks). A picture with no Adobe marker has the inks as they are.
//!
//! The converter is sampled on a 17-point grid of the four inks once, and each pixel is the multilinear mix of the 16 nearest
//! grid points (the way printers' tables are read): the profile's conversion is slow, and a photograph has millions of pixels.

use std::sync::Arc;

use ibis_doc_model::{Cmyk, CmykConverter, OpenCmykConverter, Rgb};
use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformExecutor, TransformOptions};
use image::{Rgba, RgbaImage};
use zune_core::{colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

/// Points of the grid on each ink.
const GRID: usize = 17;

/// The Adobe `APP14` marker's colour transform (0 CMYK, 1 YCbCr, 2 YCCK), if the picture has the marker.
fn adobe_transform(data: &[u8]) -> Option<u8> {
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        match marker {
            0xff => i += 1,
            0xd8 | 0x01 | 0xd0..=0xd7 => i += 2,
            0xda | 0xd9 => return None,
            _ => {
                let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
                if marker == 0xee {
                    let payload = data.get(i + 4..i + 2 + len)?;
                    if payload.len() >= 12 && &payload[..5] == b"Adobe" {
                        return Some(payload[11]);
                    }
                }
                i += 2 + len;
            }
        }
    }
    None
}

/// The ICC profile inside the picture (`APP2` segments `ICC_PROFILE\0`, the profile cut in numbered pieces; the pieces are joined in order).
fn embedded_profile(data: &[u8]) -> Option<Vec<u8>> {
    let mut pieces: Vec<(u8, &[u8])> = Vec::new();
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        match marker {
            0xff => i += 1,
            0xd8 | 0x01 | 0xd0..=0xd7 => i += 2,
            0xda | 0xd9 => break,
            _ => {
                let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
                if len < 2 || i + 2 + len > data.len() {
                    break;
                }
                let payload = &data[i + 4..i + 2 + len];
                if marker == 0xe2 && payload.len() > 14 && &payload[..12] == b"ICC_PROFILE\0" {
                    pieces.push((payload[12], &payload[14..]));
                }
                i += 2 + len;
            }
        }
    }
    if pieces.is_empty() {
        return None;
    }
    pieces.sort_by_key(|(n, _)| *n);
    Some(pieces.into_iter().flat_map(|(_, b)| b.iter().copied()).collect())
}

/// The conversion of a CMYK profile to sRGB (what PowerPoint does with the profile a CMYK picture carries): perceptual (the profile's `A2B0`).
/// Measured on PowerPoint for Windows (`.ppt` corpus 017, a Lab-based CMYK profile of 557 KB, 922 x 922 pixels, PowerPoint's own RGB picture in its PDF
/// against the four planes of the file): the mean absolute error per channel (R, G, B) of 20 000 pixels is 5.2, 5.9, 9.1 with `A2B0` (perceptual) against
/// 6.6, 6.9, 7.1 with `A2B1` (relative colorimetric); the old table path, which searched the inverse table for a colour in gamut, 12.4, 15.3, 18.7.
struct EmbeddedProfile {
    to_rgb: Arc<dyn TransformExecutor<f32> + Send + Sync>,
}

impl EmbeddedProfile {
    fn new(bytes: &[u8]) -> Option<Self> {
        let profile = ColorProfile::new_from_slice(bytes).ok()?;
        if profile.color_space != DataColorSpace::Cmyk {
            return None;
        }
        let options = TransformOptions { rendering_intent: RenderingIntent::Perceptual, ..Default::default() };
        let to_rgb = profile.create_transform_f32(Layout::Rgba, &ColorProfile::new_srgb(), Layout::Rgb, options).ok()?;
        Some(Self { to_rgb })
    }
}

impl CmykConverter for EmbeddedProfile {
    fn name(&self) -> String {
        "embedded".into()
    }
    fn to_rgb(&self, cmyk: Cmyk) -> Rgb {
        self.to_rgb_fractions(cmyk.fractions())
    }
    fn to_rgb_fractions(&self, ink: [f64; 4]) -> Rgb {
        let src = ink.map(|v| v.clamp(0.0, 1.0) as f32);
        let mut dst = [0.0f32; 3];
        if self.to_rgb.transform(&src, &mut dst).is_err() {
            return OpenCmykConverter.to_rgb(Cmyk::from_fractions(ink));
        }
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgb::from_rgb(b(dst[0]), b(dst[1]), b(dst[2]))
    }
    fn to_cmyk(&self, rgb: Rgb) -> Cmyk {
        OpenCmykConverter.to_cmyk(rgb)
    }
}

/// The converter sampled on the grid: sRGB (0 to 255) at each point `[c][m][y][k]`.
// limit-ok: GRID is a constant of this file
fn sample(converter: &dyn CmykConverter) -> Vec<[f32; 3]> {
    let mut grid = Vec::with_capacity(GRID * GRID * GRID * GRID);
    let at = |i: usize| i as f64 / (GRID - 1) as f64;
    for c in 0..GRID {
        for m in 0..GRID {
            for y in 0..GRID {
                for k in 0..GRID {
                    let rgb = converter.to_rgb_fractions([at(c), at(m), at(y), at(k)]);
                    grid.push([rgb.r() as f32, rgb.g() as f32, rgb.b() as f32]);
                }
            }
        }
    }
    grid
}

/// The colour of inks `ink` (0 to 255 each) from the sampled grid.
fn lookup(grid: &[[f32; 3]], ink: [u8; 4]) -> [u8; 3] {
    let mut index = [0usize; 4];
    let mut frac = [0f32; 4];
    for d in 0..4 {
        let p = ink[d] as f32 / 255.0 * (GRID - 1) as f32;
        let i = (p.floor() as usize).min(GRID - 2);
        index[d] = i;
        frac[d] = p - i as f32;
    }
    let mut out = [0f32; 3];
    for corner in 0..16usize {
        let mut weight = 1f32;
        let mut flat = 0usize;
        for d in 0..4 {
            let bit = (corner >> d) & 1;
            weight *= if bit == 1 { frac[d] } else { 1.0 - frac[d] };
            flat = flat * GRID + index[d] + bit;
        }
        if weight > 0.0 {
            for (o, v) in out.iter_mut().zip(grid[flat]) {
                *o += weight * v;
            }
        }
    }
    out.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

/// The inks of one pixel from its four stored samples: `stored` as the file has them, whether the file's inks are inverted and
/// whether the first three are YCbCr (YCCK).
fn inks(stored: [u8; 4], inverted: bool, ycck: bool) -> [u8; 4] {
    let [a, b, c, k] = stored;
    let [x, y, z] = if ycck {
        // JFIF's YCbCr to RGB. What a decoder gives as CMYK is 255 minus this (libjpeg), and an Adobe picture's inks are 255 minus
        // that again: the ink is the converted value itself.
        let (yy, cb, cr) = (a as f32, b as f32 - 128.0, c as f32 - 128.0);
        let r = (yy + 1.402 * cr).round().clamp(0.0, 255.0) as u8;
        let g = (yy - 0.344_136 * cb - 0.714_136 * cr).round().clamp(0.0, 255.0) as u8;
        let bl = (yy + 1.772 * cb).round().clamp(0.0, 255.0) as u8;
        [r, g, bl]
    } else {
        [a, b, c]
    };
    if inverted && !ycck {
        [255 - x, 255 - y, 255 - z, 255 - k]
    } else if inverted {
        [x, y, z, 255 - k]
    } else {
        [x, y, z, k]
    }
}

/// The picture as sRGB: through the ICC profile it carries when it carries a CMYK one (PowerPoint does so), else through `converter` (the user's
/// profile, or the open model); `None` when it is not a four-component JPEG or cannot be decoded.
pub fn decode(data: &[u8], converter: &dyn CmykConverter) -> Option<RgbaImage> {
    match embedded_profile(data).and_then(|bytes| EmbeddedProfile::new(&bytes)) {
        Some(own) => decode_with(data, &own),
        None => decode_with(data, converter),
    }
}

fn decode_with(data: &[u8], converter: &dyn CmykConverter) -> Option<RgbaImage> {
    let mut decoder = JpegDecoder::new_with_options(data, DecoderOptions::default());
    decoder.decode_headers().ok()?;
    let space = decoder.get_input_colorspace()?;
    if !matches!(space, ColorSpace::CMYK | ColorSpace::YCCK) {
        return None;
    }
    let (width, height) = {
        let info = decoder.info()?;
        (info.width as u32, info.height as u32)
    };
    // The picture's own colour space as the output: the four planes as they are (upsampled), no conversion.
    decoder.set_options(DecoderOptions::default().jpeg_set_out_colorspace(space));
    let planes = decoder.decode().ok()?;
    if planes.len() < width as usize * height as usize * 4 {
        return None;
    }
    let inverted = adobe_transform(data).is_some();
    let ycck = space == ColorSpace::YCCK;
    let grid = sample(converter);
    let mut out = RgbaImage::new(width, height);
    for (px, stored) in out.pixels_mut().zip(planes.chunks_exact(4)) {
        let [r, g, b] = lookup(&grid, inks([stored[0], stored[1], stored[2], stored[3]], inverted, ycck));
        *px = Rgba([r, g, b, 255]);
    }
    Some(out)
}

#[cfg(test)]
#[path = "tests/cmyk_jpeg.rs"]
mod tests;
