// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (b) (design: `tasks/doc/design/323-image-memory.md`): a picture decoded to a size smaller than its own, without making the picture's whole RGBA first.
//!
//! This is for a picture that has to be shown smaller than it is stored when the pictures on the screen are over the limit of the graphics memory (the pictures under the limit are decoded
//! at their own size as before: the user's decision of 2026-11-30). The caller gives the size it wants; a size that is not smaller than the picture's own is refused (`NotSmaller`) and
//! the caller decodes as it always did.
//!
//! * **JPEG**: `jpeg-decoder` decodes at 1/2, 1/4 or 1/8 of the size by the DCT (the smallest of them that is still as large as the target), which gives the colour bytes of the scaled picture
//!   (RGB or grey: 3 or 1 byte a pixel, not 4, and a quarter of a picture's pixels at 1/2): they go through the area average below, row by row, to the target.
//! * **PNG**: the rows come from the decoder one at a time and go through the area average as they come: what is held is the output (the target's RGBA), a row of sums and the row being
//!   read, never the picture's own RGBA. An interlaced (Adam7) PNG has its rows out of order: it is refused (`Unsupported`) and decoded whole by the caller.
//! * The shrinking is the area average (the exact coverage of each source pixel in each target pixel, the colours weighted by their alpha): no filter has a factor chosen to fit.
//!
//! A picture whose own size says more than [`MAX_IMAGE_PIXELS`] pixels is refused (`TooLarge`) before anything is made of it (a false size in a header does not allocate), and a
//! broken picture is an error (`Broken`), never a panic; what was read of it is not given back.

use image::RgbaImage;
use std::io::Cursor;

/// The most pixels a picture may have (16384 x 16384: the biggest texture the machines have).
pub const MAX_IMAGE_PIXELS: u64 = 16384 * 16384;

/// The kinds of picture that are shrunk while they are decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    // (The browser's build has the browser decode a JPEG or a PNG, `browser_shrink`: only the GIF's frames are shrunk here there.)
    #[cfg(not(target_family = "wasm"))]
    Jpeg,
    #[cfg(not(target_family = "wasm"))]
    Png,
    /// A GIF of one frame (a GIF that plays keeps its frames: `Unsupported`).
    Gif,
}

/// Why a picture was not shrunk while it was decoded.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The target is not smaller than the picture: decode it as always.
    NotSmaller,
    /// The kind of picture is not one this does (an interlaced PNG, a CMYK JPEG, a 16-bit or an odd colour type): decode it as always.
    Unsupported,
    /// The size the picture says is over [`MAX_IMAGE_PIXELS`] (or is 0).
    TooLarge,
    /// The picture is broken.
    Broken(String),
}

/// The area average of rows given one at a time: `push_row` takes the rows of a picture of `src_w` x `src_h` pixels, `finish` gives the picture of `w` x `h`. The sums are of
/// the colours multiplied by the alpha (so a transparent pixel has no colour to give), and the result is made straight again.
struct Shrinker {
    src_w: usize,
    src_h: usize,
    w: usize,
    h: usize,
    /// For each target column, the source columns it covers and by how much (in pixels, a fraction at the two ends).
    columns: Vec<Vec<(usize, f32)>>,
    /// The sums of the target row being made: r*a, g*a, b*a, a for each target pixel.
    sums: Vec<f32>,
    /// One source row shrunk across: the same four sums.
    across: Vec<f32>,
    out: RgbaImage,
    /// The next source row, and the target row being made with where it starts and ends in source rows.
    next_row: usize,
    out_row: usize,
}

impl Shrinker {
    // limit-ok: w and h are at most the target size, and the source passed `check` (MAX_IMAGE_PIXELS, 16384 x 16384) before this is made
    fn new(src_w: usize, src_h: usize, w: usize, h: usize) -> Self {
        let columns = (0..w)
            .map(|ox| {
                let (lo, hi) = (ox as f64 * src_w as f64 / w as f64, (ox + 1) as f64 * src_w as f64 / w as f64);
                let first = lo.floor() as usize;
                let last = (hi.ceil() as usize).min(src_w);
                (first..last).map(|sx| (sx, ((hi.min(sx as f64 + 1.0)) - lo.max(sx as f64)).max(0.0) as f32)).collect()
            })
            .collect();
        Self { src_w, src_h, w, h, columns, sums: vec![0.0; w * 4], across: vec![0.0; w * 4], out: RgbaImage::new(w as u32, h as u32), next_row: 0, out_row: 0 }
    }

    /// The source rows `[lo, hi)` the target row `row` covers.
    fn rows_of(&self, row: usize) -> (f64, f64) {
        (row as f64 * self.src_h as f64 / self.h as f64, (row + 1) as f64 * self.src_h as f64 / self.h as f64)
    }

    fn emit(&mut self) {
        let norm = (self.src_w as f32 / self.w as f32) * (self.src_h as f32 / self.h as f32);
        for ox in 0..self.w {
            let s = &self.sums[ox * 4..ox * 4 + 4];
            let alpha = s[3];
            let pixel = if alpha <= 0.0 { [0, 0, 0, 0] } else { [(s[0] / alpha).round().clamp(0.0, 255.0) as u8, (s[1] / alpha).round().clamp(0.0, 255.0) as u8, (s[2] / alpha).round().clamp(0.0, 255.0) as u8, (alpha / norm).round().clamp(0.0, 255.0) as u8] };
            self.out.put_pixel(ox as u32, self.out_row as u32, image::Rgba(pixel));
        }
        self.sums.iter_mut().for_each(|v| *v = 0.0);
        self.out_row += 1;
    }

    /// The next source row, as RGBA bytes (`src_w` x 4).
    fn push_row(&mut self, rgba: &[u8]) {
        if self.next_row >= self.src_h || self.out_row >= self.h {
            return;
        }
        for (ox, columns) in self.columns.iter().enumerate() {
            let mut sum = [0f32; 4];
            for &(sx, weight) in columns {
                let p = &rgba[sx * 4..sx * 4 + 4];
                let a = p[3] as f32;
                sum[0] += weight * p[0] as f32 * a;
                sum[1] += weight * p[1] as f32 * a;
                sum[2] += weight * p[2] as f32 * a;
                sum[3] += weight * a;
            }
            self.across[ox * 4..ox * 4 + 4].copy_from_slice(&sum);
        }
        // The row is [y, y + 1) in source rows: it goes to the target row it is in, and the part past that row's end to the next.
        let y = self.next_row as f64;
        let mut from = y;
        while from < y + 1.0 - 1e-9 && self.out_row < self.h {
            let (_, hi) = self.rows_of(self.out_row);
            let to = (y + 1.0).min(hi);
            let weight = (to - from) as f32;
            for (s, a) in self.sums.iter_mut().zip(&self.across) {
                *s += a * weight;
            }
            from = to;
            if to >= hi - 1e-9 {
                self.emit();
            }
        }
        self.next_row += 1;
    }

    fn finish(mut self) -> RgbaImage {
        // A last target row that the rounding left open.
        if self.out_row < self.h && self.next_row >= self.src_h {
            self.emit();
        }
        self.out
    }
}

fn check(width: u64, height: u64, target: (u32, u32)) -> Result<(), Error> {
    if width == 0 || height == 0 || width * height > MAX_IMAGE_PIXELS {
        return Err(Error::TooLarge);
    }
    if target.0 == 0 || target.1 == 0 || (target.0 as u64 >= width && target.1 as u64 >= height) {
        return Err(Error::NotSmaller);
    }
    Ok(())
}

/// `data` (a picture of `kind`) decoded to `target` (width, height), the area average of the whole picture. The target is made no bigger than the picture in either direction.
pub fn decode_shrunk(data: &[u8], kind: Kind, target: (u32, u32)) -> Result<RgbaImage, Error> {
    match kind {
        #[cfg(not(target_family = "wasm"))]
        Kind::Jpeg => jpeg(data, target),
        #[cfg(not(target_family = "wasm"))]
        Kind::Png => png(data, target),
        Kind::Gif => gif(data, target),
    }
}

/// `decode_shrunk` for the kinds that have more than a picture: a GIF that plays gives each of its frames shrunk to `target`, with its delay; the others give the one picture.
#[cfg_attr(target_family = "wasm", allow(unreachable_patterns))] // On the browser build `Kind` has the GIF only.
pub fn decode_shrunk_frames(data: &[u8], kind: Kind, target: (u32, u32)) -> Result<Vec<image::Frame>, Error> {
    match kind {
        Kind::Gif => gif_frames(data, target),
        other => Ok(vec![image::Frame::new(decode_shrunk(data, other, target)?)]),
    }
}

/// The frames of a GIF (the decoder puts each on the whole picture) shrunk to `target`, each with its delay.
fn gif_frames(data: &[u8], target: (u32, u32)) -> Result<Vec<image::Frame>, Error> {
    use image::{AnimationDecoder as _, ImageDecoder as _};
    let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(data)).map_err(|e| Error::Broken(e.to_string()))?;
    let (width, height) = decoder.dimensions();
    check(width as u64, height as u64, target)?;
    let mut out = Vec::new();
    for frame in decoder.into_frames() {
        let frame = frame.map_err(|e| Error::Broken(e.to_string()))?;
        let delay = frame.delay();
        let picture = frame.into_buffer();
        let (src_w, src_h) = (picture.width() as usize, picture.height() as usize);
        let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
        let mut shrinker = Shrinker::new(src_w, src_h, w, h);
        for row in picture.as_raw().chunks_exact(src_w * 4) {
            shrinker.push_row(row);
        }
        out.push(image::Frame::from_parts(shrinker.finish(), 0, 0, delay));
    }
    if out.is_empty() {
        return Err(Error::Broken("no frame".into()));
    }
    Ok(out)
}

/// A GIF of one frame, shrunk as the others are (the area average); a GIF that plays is shrunk frame by frame (`decode_shrunk_frames`).
fn gif(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    use image::{AnimationDecoder as _, ImageDecoder as _};
    let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(data)).map_err(|e| Error::Broken(e.to_string()))?;
    let (width, height) = decoder.dimensions();
    check(width as u64, height as u64, target)?;
    let mut frames = decoder.into_frames();
    let first = frames.next().ok_or_else(|| Error::Broken("no frame".into()))?.map_err(|e| Error::Broken(e.to_string()))?;
    if frames.next().is_some() {
        // A GIF that plays is not one picture.
        return Err(Error::Unsupported);
    }
    let picture = first.into_buffer();
    let (src_w, src_h) = (picture.width() as usize, picture.height() as usize);
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
    let mut shrinker = Shrinker::new(src_w, src_h, w, h);
    for row in picture.as_raw().chunks_exact(src_w * 4) {
        shrinker.push_row(row);
    }
    Ok(shrinker.finish())
}

#[cfg(not(target_family = "wasm"))]
// limit-ok: the frame passed `check` (MAX_IMAGE_PIXELS) above, and the pixels are as long as the frame says
fn jpeg(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(data));
    decoder.read_info().map_err(|e| Error::Broken(e.to_string()))?;
    let info = decoder.info().ok_or_else(|| Error::Broken("no frame".into()))?;
    check(info.width as u64, info.height as u64, target)?;
    let (scaled_w, scaled_h) = decoder.scale(target.0.min(u16::MAX as u32) as u16, target.1.min(u16::MAX as u32) as u16).map_err(|e| Error::Broken(e.to_string()))?;
    let pixels = decoder.decode().map_err(|e| Error::Broken(e.to_string()))?;
    let info = decoder.info().ok_or_else(|| Error::Broken("no frame".into()))?;
    let channels = match info.pixel_format {
        jpeg_decoder::PixelFormat::L8 => 1,
        jpeg_decoder::PixelFormat::RGB24 => 3,
        _ => return Err(Error::Unsupported),
    };
    let (src_w, src_h) = (scaled_w as usize, scaled_h as usize);
    if pixels.len() != src_w * src_h * channels {
        return Err(Error::Broken("the pixels are not the size the frame says".into()));
    }
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
    let mut shrinker = Shrinker::new(src_w, src_h, w, h);
    let mut row = vec![0u8; src_w * 4];
    for source in pixels.chunks_exact(src_w * channels) {
        for (x, p) in source.chunks_exact(channels).enumerate() {
            let rgba = if channels == 1 { [p[0], p[0], p[0], 255] } else { [p[0], p[1], p[2], 255] };
            row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
        }
        shrinker.push_row(&row);
    }
    Ok(shrinker.finish())
}

#[cfg(not(target_family = "wasm"))]
fn png(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| Error::Broken(e.to_string()))?;
    let (width, height, interlaced) = {
        let info = reader.info();
        (info.width as u64, info.height as u64, info.interlaced)
    };
    check(width, height, target)?;
    if interlaced {
        return Err(Error::Unsupported);
    }
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return Err(Error::Unsupported);
    }
    let channels = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(Error::Unsupported),
    };
    let (src_w, src_h) = (width as usize, height as usize);
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
    let mut shrinker = Shrinker::new(src_w, src_h, w, h);
    let mut row = vec![0u8; src_w * 4];
    for _ in 0..src_h {
        let source = reader.next_row().map_err(|e| Error::Broken(e.to_string()))?.ok_or_else(|| Error::Broken("the picture has fewer rows than it says".into()))?;
        let source = source.data();
        if source.len() < src_w * channels {
            return Err(Error::Broken("a row is short".into()));
        }
        for (x, p) in source.chunks_exact(channels).take(src_w).enumerate() {
            let rgba = match channels {
                1 => [p[0], p[0], p[0], 255],
                2 => [p[0], p[0], p[0], p[1]],
                3 => [p[0], p[1], p[2], 255],
                _ => [p[0], p[1], p[2], p[3]],
            };
            row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
        }
        shrinker.push_row(&row);
    }
    Ok(shrinker.finish())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use image::ImageEncoder as _;

    /// A photo-like picture: smooth gradients with texture, so that it does not compress to nothing.
    fn photo(w: u32, h: u32) -> image::RgbImage {
        image::RgbImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)).wrapping_mul(2246822519) >> 27;
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            image::Rgb([
                (fx * 200.0 + n as f32 * 1.5 + (fy * 40.0).sin() * 20.0).clamp(0.0, 255.0) as u8,
                (fy * 200.0 + n as f32 + (fx * 30.0).cos() * 25.0).clamp(0.0, 255.0) as u8,
                ((fx + fy) * 100.0 + n as f32 * 2.0).clamp(0.0, 255.0) as u8,
            ])
        })
    }

    fn jpeg_of(image: &image::RgbImage) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(image).unwrap();
        out
    }

    fn png_of(image: &image::RgbImage) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out).write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8).unwrap();
        out
    }

    fn psnr(a: &RgbaImage, b: &RgbaImage) -> f64 {
        assert_eq!(a.dimensions(), b.dimensions());
        let sum: f64 = a.pixels().zip(b.pixels()).flat_map(|(p, q)| (0..3).map(move |c| (p[c] as f64 - q[c] as f64).powi(2))).sum();
        let mse = sum / (a.width() as f64 * a.height() as f64 * 3.0);
        if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
    }

    /// The area average of known pixels: a constant picture stays, 2 x 2 blocks give their mean, a half transparent colour is not darkened by the transparent part, a ratio that is not whole
    /// (3 to 2) weighs the middle pixel for both, and the picture is no bigger or smaller than it was asked.
    fn gif_of(frames: usize) -> Vec<u8> {
        use image::codecs::gif::{GifEncoder, Repeat};
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            encoder.set_repeat(Repeat::Infinite).unwrap();
            for n in 0..frames {
                // The left half red, the right half blue (the second frame the other way round).
                let image = RgbaImage::from_fn(40, 20, |x, _| if (x < 20) == (n % 2 == 0) { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) });
                encoder.encode_frame(image::Frame::new(image)).unwrap();
            }
        }
        out
    }

    /// A GIF of one frame is shrunk as a PNG is (K0323 T64); one that plays keeps its frames (left to the decoder that has them all).
    #[test]
    fn a_gif_of_one_frame_is_shrunk_and_an_animation_is_not() {
        let one = decode_shrunk(&gif_of(1), Kind::Gif, (20, 10)).unwrap();
        assert_eq!(one.dimensions(), (20, 10));
        assert_eq!(one.get_pixel(2, 5).0, [255, 0, 0, 255], "the left is red");
        assert_eq!(one.get_pixel(17, 5).0, [0, 0, 255, 255], "the right is blue");
        assert_eq!(decode_shrunk(&gif_of(1), Kind::Gif, (40, 20)), Err(Error::NotSmaller));
        assert_eq!(decode_shrunk(&gif_of(2), Kind::Gif, (20, 10)), Err(Error::Unsupported));
        // ...but frame by frame, each of the frames is shrunk, the second the other way round.
        let frames = decode_shrunk_frames(&gif_of(2), Kind::Gif, (20, 10)).unwrap();
        assert_eq!(frames.len(), 2);
        assert!(frames.iter().all(|f| f.buffer().dimensions() == (20, 10)));
        assert_eq!(frames[0].buffer().get_pixel(2, 5).0, [255, 0, 0, 255]);
        assert_eq!(frames[1].buffer().get_pixel(2, 5).0, [0, 0, 255, 255]);
    }

    #[test]
    fn the_area_average_of_known_pixels() {
        let mut s = Shrinker::new(4, 4, 2, 2);
        for y in 0..4u8 {
            let row: Vec<u8> = (0..4u8).flat_map(|x| if (x + y) % 2 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).collect();
            s.push_row(&row);
        }
        let out = s.finish();
        assert_eq!(out.dimensions(), (2, 2));
        assert!(out.pixels().all(|p| p[0] == 128 && p[3] == 255), "a checkerboard is grey: {:?}", out.get_pixel(0, 0));
        // A red pixel with alpha 255 next to a transparent one: the colour stays red, the alpha halves.
        let mut s = Shrinker::new(2, 1, 1, 1);
        s.push_row(&[255, 0, 0, 255, 0, 255, 0, 0]);
        let p = *s.finish().get_pixel(0, 0);
        assert_eq!(p.0, [255, 0, 0, 128]);
        // 3 columns to 2: the middle one is shared half and half.
        let mut s = Shrinker::new(3, 1, 2, 1);
        s.push_row(&[0, 0, 0, 255, 90, 90, 90, 255, 180, 180, 180, 255]);
        let out = s.finish();
        assert_eq!((out.get_pixel(0, 0)[0], out.get_pixel(1, 0)[0]), (30, 150), "(0 + 90/2) / 1.5 and (90/2 + 180) / 1.5");
    }

    /// MQ (measured against an independent reference: `image`'s Lanczos resize of the whole decoded picture): the shrunk decoding of a JPEG and of a PNG at several ratios, whole and not,
    /// is near the reference. The PSNR is written out; the least is held at 30 dB for now (the design's provisional 35 dB with Lanczos is for the final decision after the measuring).
    #[test]
    fn shrunk_decoding_is_near_a_lanczos_reference() {
        let source = photo(1024, 768);
        let (jpeg, png) = (jpeg_of(&source), png_of(&source));
        let full_jpeg = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).unwrap().to_rgba8();
        let full_png = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap().to_rgba8();
        for (w, h) in [(512, 384), (256, 192), (128, 96), (100, 75), (333, 250), (64, 48)] {
            for (name, data, kind, full) in [("jpeg", &jpeg, Kind::Jpeg, &full_jpeg), ("png", &png, Kind::Png, &full_png)] {
                let ours = decode_shrunk(data, kind, (w, h)).unwrap();
                assert_eq!(ours.dimensions(), (w, h), "{name} {w}x{h}");
                let reference = image::imageops::resize(full, w, h, image::imageops::FilterType::Lanczos3);
                let db = psnr(&ours, &reference);
                eprintln!("k0323 shrink {name} 1024x768 -> {w}x{h}: PSNR {db:.1} dB against Lanczos");
                assert!(db >= 30.0, "{name} {w}x{h}: {db:.1} dB");
            }
        }
    }

    /// R6 and the rules of the target: a target that is not smaller is refused, a target of a PNG is made without the picture's whole RGBA by a row at a time (the same result as the
    /// whole picture through the same averaging), and an interlaced PNG is refused.
    #[test]
    fn targets_and_the_png_kinds() {
        let source = photo(300, 200);
        let png = png_of(&source);
        assert_eq!(decode_shrunk(&png, Kind::Png, (300, 200)), Err(Error::NotSmaller));
        assert_eq!(decode_shrunk(&png, Kind::Png, (400, 300)), Err(Error::NotSmaller));
        let rows = decode_shrunk(&png, Kind::Png, (150, 100)).unwrap();
        let mut whole = Shrinker::new(300, 200, 150, 100);
        for row in image::DynamicImage::ImageRgb8(source.clone()).to_rgba8().rows() {
            whole.push_row(&row.flat_map(|p| p.0).collect::<Vec<u8>>());
        }
        assert_eq!(rows, whole.finish(), "a row at a time is the same as the whole picture averaged");
        // Interlaced (Adam7) is not done here.
        let mut interlaced = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut interlaced, 300, 200);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            // png 0.17 writes no interlaced data; the header bit is set by hand below.
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(source.as_raw()).unwrap();
        }
        // The interlace method is the last byte of the IHDR data (offset 28 of the file); set it to 1 (Adam7). The data is then not Adam7, so the picture is refused or broken, not shrunk.
        interlaced[28] = 1;
        assert!(matches!(decode_shrunk(&interlaced, Kind::Png, (150, 100)), Err(Error::Unsupported | Error::Broken(_))));
    }

    /// MD01 and MD02: broken pictures are errors and never panics: cut short at every sort of place, a size that lies (65535 x 65535 over a few bytes), nothing at all.
    #[test]
    fn broken_pictures_are_errors() {
        let source = photo(200, 150);
        let (jpeg, png) = (jpeg_of(&source), png_of(&source));
        for (kind, data) in [(Kind::Jpeg, &jpeg), (Kind::Png, &png)] {
            for cut in [0usize, 1, 2, 10, 30, data.len() / 4, data.len() / 2, data.len() * 3 / 4] {
                match decode_shrunk(&data[..cut], kind, (50, 40)) {
                    Err(_) => {}
                    Ok(image) => panic!("{kind:?} cut at {cut} gave a {}x{} picture", image.width(), image.height()),
                }
            }
            assert!(decode_shrunk(&[], kind, (50, 40)).is_err());
        }
        // The header of a PNG saying 65535 x 65535: refused by its size before anything is made (and not a panic by the missing data).
        let mut lie = png.clone();
        lie[16..20].copy_from_slice(&65535u32.to_be_bytes());
        lie[20..24].copy_from_slice(&65535u32.to_be_bytes());
        assert!(decode_shrunk(&lie, Kind::Png, (50, 40)).is_err());
        // The same for the frame of a JPEG (SOF0: height and width at the 5th and 7th byte after the marker).
        let mut lie = jpeg.clone();
        let sof = lie.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        lie[sof + 5..sof + 7].copy_from_slice(&65535u16.to_be_bytes());
        lie[sof + 7..sof + 9].copy_from_slice(&65535u16.to_be_bytes());
        assert!(decode_shrunk(&lie, Kind::Jpeg, (50, 40)).is_err());
    }
}
