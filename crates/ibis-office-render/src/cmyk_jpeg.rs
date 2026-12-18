// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A CMYK or YCCK JPEG (four components) as an sRGB picture.
//!
//! The four planes are read as they are (`zune-jpeg`, the decoder the `image` crate uses, asked for the picture's own colour
//! space), made into inks, and the CMYK converter in use turns the inks into sRGB: the ICC profile the user chose, or the open
//! model of `ibis_doc_model::OpenCmykConverter`. The inks are stored inverted (255 is no ink): with an Adobe `APP14` marker
//! transform 0 is CMYK, transform 2 is YCCK (the first three planes are YCbCr of the inverted inks); a picture with no Adobe
//! marker is read inverted too, as Word 16.0 for Windows reads it (measured for #450: `tasks/doc/test-design/issue-450.md`).
//!
//! This is the one way a four-component JPEG becomes colours (#450): the pictures read from a file, those put in after it was
//! opened (`Resources::add_shared_picture`), and the pictures made again from another (the compression, a diagram's, the
//! clipboard's) all come here. What reads a JPEG on its own with the `image` crate or leaves it to GPUI makes full cyan (0, 255, 255).
//!
//! The converter is sampled on a 17-point grid of the four inks once, and each pixel is the multilinear mix of the 16 nearest
//! grid points (the way printers' tables are read): the profile's conversion is slow, and a photograph has millions of pixels.

#[cfg(all(feature = "export", not(target_family = "wasm")))]
use std::sync::Arc;

use ibis_doc_model::CmykConverter;
#[cfg(all(feature = "export", not(target_family = "wasm")))]
use ibis_doc_model::{Cmyk, OpenCmykConverter, Rgb};
#[cfg(all(feature = "export", not(target_family = "wasm")))]
use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformExecutor, TransformOptions};
use image::{Rgba, RgbaImage};
use zune_core::{colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

/// Points of the grid on each ink.
const GRID: usize = 17;

/// Whether `data` is a JPEG of four components (CMYK or YCCK).
pub fn is_cmyk(data: &[u8]) -> bool {
    data.starts_with(&[0xff, 0xd8]) && components(data) == Some(4)
}

/// How many colour components a JPEG has (from its frame header), if it has one.
pub(crate) fn components(data: &[u8]) -> Option<u8> {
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
            // A frame header (not DHT, JPG, DAC): precision, height, width, components.
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => return data.get(i + 9).copied(),
            0xda | 0xd9 => return None,
            _ => i += 2 + u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize,
        }
    }
    None
}

/// The ICC profile inside the picture (`APP2` segments `ICC_PROFILE\0`, the profile cut in numbered pieces; the pieces are joined in order).
#[cfg(all(feature = "export", not(target_family = "wasm")))]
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
#[cfg(all(feature = "export", not(target_family = "wasm")))]
struct EmbeddedProfile {
    to_rgb: Arc<dyn TransformExecutor<f32> + Send + Sync>,
}

#[cfg(all(feature = "export", not(target_family = "wasm")))]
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

#[cfg(all(feature = "export", not(target_family = "wasm")))]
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

/// The inks of one pixel from its four stored samples (inverted: 255 is no ink); `ycck`: the first three are YCbCr.
fn inks(stored: [u8; 4], ycck: bool) -> [u8; 4] {
    let [a, b, c, k] = stored;
    if ycck {
        // JFIF's YCbCr to RGB. What a decoder gives as CMYK is 255 minus this (libjpeg), and the inks are 255 minus that again:
        // the ink is the converted value itself.
        let (yy, cb, cr) = (a as f32, b as f32 - 128.0, c as f32 - 128.0);
        let r = (yy + 1.402 * cr).round().clamp(0.0, 255.0) as u8;
        let g = (yy - 0.344_136 * cb - 0.714_136 * cr).round().clamp(0.0, 255.0) as u8;
        let bl = (yy + 1.772 * cb).round().clamp(0.0, 255.0) as u8;
        [r, g, bl, 255 - k]
    } else {
        [255 - a, 255 - b, 255 - c, 255 - k]
    }
}

/// The picture as sRGB: through the ICC profile it carries when it carries a CMYK one (PowerPoint does so), else through `converter` (the user's
/// profile, or the open model); `None` when it is not a four-component JPEG or cannot be decoded.
pub fn decode(data: &[u8], converter: &dyn CmykConverter) -> Option<RgbaImage> {
    with_converter(data, converter, |c| decode_with(data, c, None))
}

/// `run` with the converter of the picture's own profile, else with `converter`. (The browser's build has no ICC engine: there the
/// profile inside a picture is not read and `converter` makes the colours.)
fn with_converter<T>(data: &[u8], converter: &dyn CmykConverter, run: impl Fn(&dyn CmykConverter) -> T) -> T {
    #[cfg(all(feature = "export", not(target_family = "wasm")))]
    if let Some(own) = embedded_profile(data).and_then(|bytes| EmbeddedProfile::new(&bytes)) {
        return run(&own);
    }
    let _ = data;
    run(converter)
}

/// A JPEG's pixels as the document shows them: a four-component one through [`decode`] with the converter in use, any other as the `image`
/// crate reads it. For what makes a picture again from a file's (the compression, a diagram's picture, the clipboard's). `None` when it is
/// over the size limit or cannot be read.
#[cfg(not(target_family = "wasm"))]
pub fn jpeg_pixels(data: &[u8]) -> Option<image::DynamicImage> {
    if !ibis_formats::image_limit::bytes_within(data) {
        return None;
    }
    if is_cmyk(data) {
        return decode(data, &*ibis_office_base::cmyk::converter()).map(image::DynamicImage::ImageRgba8);
    }
    // jpeg-ok: three components or one: no inks
    // decode-ok: the one place for a JPEG that is made again (compressed, put on the clipboard), not for drawing
    image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()
}

/// A four-component JPEG as an RGB PNG of its own size, for what cannot take the JPEG (a picture wrapped in SVG, the clipboard). `None`
/// for any other picture.
pub fn as_png(data: &[u8]) -> Option<Vec<u8>> {
    use image::ImageEncoder as _;
    if !is_cmyk(data) || !ibis_formats::image_limit::bytes_within(data) {
        return None;
    }
    let rgba = decode(data, &*ibis_office_base::cmyk::converter())?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8).ok()?;
    Some(png)
}

/// The picture decoded at `target` (smaller than its natural size) using `jpeg-decoder`'s DCT scaling (`1/2`, `1/4`, `1/8`)
/// before running the ICC profile or `converter` 17-point grid lookup, then shrunk via `ibis_pixels::Shrinker` (#369).
/// Falls back to `None` when not a four-component JPEG or not smaller than `target`.
pub fn decode_shrunk(data: &[u8], converter: &dyn CmykConverter, target: (u32, u32)) -> Option<RgbaImage> {
    #[cfg(not(target_family = "wasm"))]
    return with_converter(data, converter, |c| decode_shrunk_with(data, c, target));
    // (`ibis-pixels` has no `jpeg-decoder` in the browser: the planes at their own size, each row turned into colours and shrunk as it is.)
    #[cfg(target_family = "wasm")]
    return with_converter(data, converter, |c| decode_with(data, c, Some(target)));
}

#[cfg(not(target_family = "wasm"))]
fn decode_shrunk_with(data: &[u8], converter: &dyn CmykConverter, target: (u32, u32)) -> Option<RgbaImage> {
    let (scaled_w, scaled_h, inks_buf) = ibis_pixels::decode_cmyk_jpeg_scaled(data, target).ok()?;
    let (src_w, src_h) = (scaled_w as usize, scaled_h as usize);
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
    let grid = sample(converter);
    let mut shrinker = ibis_pixels::Shrinker::new(src_w, src_h, w, h);
    // limit-ok: one scanline of DCT-scaled width <= MAX_SIDE (checked by `ibis_pixels::decode_cmyk_jpeg_scaled`)
    let mut row = vec![0u8; src_w * 4];
    for source in inks_buf.chunks_exact(src_w * 4) {
        for (x, ink) in source.chunks_exact(4).enumerate() {
            let [r, g, b] = lookup(&grid, [ink[0], ink[1], ink[2], ink[3]]);
            row[x * 4..x * 4 + 4].copy_from_slice(&[r, g, b, 255]);
        }
        shrinker.push_row(&row);
    }
    Some(shrinker.finish())
}

/// The picture at its own size, or shrunk to `target` row by row.
fn decode_with(data: &[u8], converter: &dyn CmykConverter, target: Option<(u32, u32)>) -> Option<RgbaImage> {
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
    if width == 0 || height == 0 || planes.len() < width as usize * height as usize * 4 {
        return None;
    }
    let ycck = space == ColorSpace::YCCK;
    let grid = sample(converter);
    if let Some((w, h)) = target {
        let (src_w, src_h) = (width as usize, height as usize);
        let mut shrinker = ibis_pixels::Shrinker::new(src_w, src_h, (w as usize).clamp(1, src_w), (h as usize).clamp(1, src_h));
        // limit-ok: one line of a picture inside `image_limit` (the callers ask it first)
        let mut row = vec![0u8; src_w * 4];
        for source in planes.chunks_exact(src_w * 4).take(src_h) {
            for (px, stored) in row.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
                let [r, g, b] = lookup(&grid, inks([stored[0], stored[1], stored[2], stored[3]], ycck));
                px.copy_from_slice(&[r, g, b, 255]);
            }
            shrinker.push_row(&row);
        }
        return Some(shrinker.finish());
    }
    let mut out = RgbaImage::new(width, height);
    for (px, stored) in out.pixels_mut().zip(planes.chunks_exact(4)) {
        let [r, g, b] = lookup(&grid, inks([stored[0], stored[1], stored[2], stored[3]], ycck));
        *px = Rgba([r, g, b, 255]);
    }
    Some(out)
}

#[cfg(test)]
#[path = "tests/cmyk_jpeg.rs"]
mod tests;
