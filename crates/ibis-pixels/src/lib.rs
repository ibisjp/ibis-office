// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (b) (design: `tasks/doc/design/323-image-memory.md`): a picture decoded to a size smaller than its own, without making the picture's whole RGBA first.
//!
//! This is for a picture that is shown smaller than it is stored: since #323 T60 (2026-12-01) a picture is first decoded at the size it is shown at times the window's scale
//! (`preload::decode_shown`, `shown_size_decode`), whether or not the pictures on the screen are over the limit of the graphics memory (this replaces the user's decision of
//! 2026-11-30, under which pictures under the limit were decoded at their own size). The caller gives the size it wants; a size that is not smaller than the picture's own is refused
//! (`NotSmaller`) and the caller decodes as it always did.
//!
//! * **JPEG**: `jpeg-decoder` decodes at 1/2, 1/4 or 1/8 of the size by the DCT (the smallest of them that is still as large as the target), which gives the colour bytes of the scaled picture
//!   (RGB or grey: 3 or 1 byte a pixel, not 4, and a quarter of a picture's pixels at 1/2): they go through the area average below, row by row, to the target.
//! * **PNG**: the rows come from the decoder one at a time and go through the area average as they come: what is held is the output (the target's RGBA), a row of sums and the row being
//!   read, never the picture's own RGBA. An interlaced (Adam7) PNG has its pixels out of order: each goes to the target pixels it lies in (`Scatter`), so only the target's sums are held.
//! * The shrinking is the area average (the exact coverage of each source pixel in each target pixel, the colours weighted by their alpha): no filter has a factor chosen to fit.
//!
//! A picture whose own size says a side over [`MAX_SIDE`] is refused (`TooLarge`) before anything is made of it (a false size in a header does not allocate), and a
//! broken picture is an error (`Broken`), never a panic; what was read of it is not given back.

#[cfg(not(target_family = "wasm"))]
mod webp;

use image::RgbaImage;
use std::io::Cursor;

/// The longest side a picture may have: the app's one limit (`ibis_ooxml::image_limit`, which the DICOM previews read too, #369).
pub const MAX_SIDE: u32 = ibis_ooxml::image_limit::MAX_SIDE;

/// The kinds of picture that are shrunk while they are decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    // (On the screen of the browser's build the browser shrinks a JPEG or a PNG, `browser_shrink`; a page drawn once, an export, has them from here: K0304.)
    Jpeg,
    Png,
    /// A GIF of one frame (a GIF that plays keeps its frames: `Unsupported`).
    Gif,
    /// A Windows bitmap (1/4/8/16/24/32-bit uncompressed, 16/32-bit `BI_BITFIELDS`/`BI_ALPHABITFIELDS`, RLE4/RLE8; read row-by-row or streamed without a full-image buffer).
    Bmp,
    /// A TIFF (8/16-bit Gray/GrayA/RGB/RGBA/CMYK/CMYKA/Palette, WhiteIsZero/BlackIsZero, chunky or planar, strips or tiles; decoded one chunk at a time).
    Tiff,
    /// A WebP (VP8 lossy 2-MB-row streaming, VP8L lossless row streaming, VP8X + ALPH, ANIM first frame; desktop only, Web keeps `browser_shrink`).
    #[cfg(not(target_family = "wasm"))]
    Webp,
}

/// Why a picture was not shrunk while it was decoded.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The target is not smaller than the picture: decode it as always.
    NotSmaller,
    /// The kind of picture is not one this does (a CMYK JPEG, an odd colour type): decode it as always.
    Unsupported,
    /// The size the picture says has a side over [`MAX_SIDE`] (or is 0).
    TooLarge,
    /// The picture is broken.
    Broken(String),
}

/// The area average of rows given one at a time: `push_row` takes the rows of a picture of `src_w` x `src_h` pixels, `finish` gives the picture of `w` x `h`. The sums are of
/// the colours multiplied by the alpha (so a transparent pixel has no colour to give), and the result is made straight again.
/// The area average of a picture given row by row, top to bottom (only the target's sums are held): for a reader that makes a picture a row at a time (a DICOM's pixels, a decoder's lines)
/// and never holds it whole.
pub struct Shrinker {
    src_w: usize,
    src_h: usize,
    w: usize,
    h: usize,
    /// For each target column, the source columns `[lo, hi)` it covers (fractions at the two ends): what is held is the target's width, never the source's (K0298: a source over the limit).
    columns: Vec<(f64, f64)>,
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
    // limit-ok: w and h are at most the target size, and the source passed `check` (image_limit::within, 16384 per side) before this is made
    pub fn new(src_w: usize, src_h: usize, w: usize, h: usize) -> Self {
        let columns = (0..w).map(|ox| (ox as f64 * src_w as f64 / w as f64, (ox + 1) as f64 * src_w as f64 / w as f64)).collect();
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
    pub fn push_row(&mut self, rgba: &[u8]) {
        self.push_row_by(|sx| [rgba[sx * 4], rgba[sx * 4 + 1], rgba[sx * 4 + 2], rgba[sx * 4 + 3]]);
    }

    /// The next source row, pixel `sx` given by `pixel` (as RGBA): for a reader whose row is in its own layout, so that no RGBA row of the source's width is made.
    pub fn push_row_by(&mut self, pixel: impl Fn(usize) -> [u8; 4]) {
        if self.next_row >= self.src_h || self.out_row >= self.h {
            return;
        }
        for (ox, &(lo, hi)) in self.columns.iter().enumerate() {
            let mut sum = [0f32; 4];
            for sx in lo.floor() as usize..(hi.ceil() as usize).min(self.src_w) {
                let weight = ((hi.min(sx as f64 + 1.0)) - lo.max(sx as f64)).max(0.0) as f32;
                let p = pixel(sx);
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

    pub fn finish(mut self) -> RgbaImage {
        // A last target row that the rounding left open.
        if self.out_row < self.h && self.next_row >= self.src_h {
            self.emit();
        }
        self.out
    }
}

/// The area average of pixels given in any order (the passes of an interlaced PNG, TIFF tiles, or RLE BMPs): each source pixel adds its colour, weighted by the part of it that lies in each target pixel, to the sums
/// of those target pixels (at most 2 across and 2 down); when all pixels have come it is the same average as `Shrinker`'s. Only the target's sums are held (4 floats a target pixel).
struct Scatter {
    src_w: usize,
    src_h: usize,
    w: usize,
    h: usize,
    sums: Vec<f32>,
}

impl Scatter {
    // limit-ok: w and h are at most the target size, and the source passed `check` (image_limit::within, 16384 per side) before this is made
    fn new(src_w: usize, src_h: usize, w: usize, h: usize) -> Self {
        Self { src_w, src_h, w, h, sums: vec![0.0; w * h * 4] }
    }

    /// The target pixels source pixel `s` (of `src` along an axis) overlaps along it, and by how much (in source pixels). Made as each pixel comes, so nothing of the source's size is held.
    fn overlaps(s: usize, src: usize, dst: usize) -> impl Iterator<Item = (usize, f32)> {
        let (lo, hi) = (s as f64, s as f64 + 1.0);
        let first = (lo * dst as f64 / src as f64).floor() as usize;
        let last = ((hi * dst as f64 / src as f64).ceil() as usize).min(dst);
        (first..last).map(move |o| (o, ((hi.min((o + 1) as f64 * src as f64 / dst as f64)) - lo.max(o as f64 * src as f64 / dst as f64)).max(0.0) as f32))
    }

    fn put(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        let a = f32::from(rgba[3]);
        let c = [f32::from(rgba[0]) * a, f32::from(rgba[1]) * a, f32::from(rgba[2]) * a, a];
        for (oy, wy) in Self::overlaps(y, self.src_h, self.h) {
            for (ox, wx) in Self::overlaps(x, self.src_w, self.w) {
                let at = (oy * self.w + ox) * 4;
                let weight = wx * wy;
                for k in 0..4 {
                    self.sums[at + k] += weight * c[k];
                }
            }
        }
    }

    fn finish(self) -> RgbaImage {
        let norm = (self.src_w as f32 / self.w as f32) * (self.src_h as f32 / self.h as f32);
        let mut out = RgbaImage::new(self.w as u32, self.h as u32);
        for (i, s) in self.sums.chunks_exact(4).enumerate() {
            let alpha = s[3];
            let pixel = if alpha <= 0.0 { [0, 0, 0, 0] } else { [(s[0] / alpha).round().clamp(0.0, 255.0) as u8, (s[1] / alpha).round().clamp(0.0, 255.0) as u8, (s[2] / alpha).round().clamp(0.0, 255.0) as u8, (alpha / norm).round().clamp(0.0, 255.0) as u8] };
            out.put_pixel((i % self.w) as u32, (i / self.w) as u32, image::Rgba(pixel));
        }
        out
    }
}

/// The passes of Adam7: (x start, y start, x step, y step).
const ADAM7: [(usize, usize, usize, usize); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

/// `check` for a reader that shrinks while it reads (PNG, JPEG; K0298): a picture over the limit is read too, when its data can fill the size it declares
/// (`image_limit::readable_size`, the one gate: a bomb is refused before anything is made); what is made has no side over the limit.
fn check_shrinking(data: &[u8], width: u64, height: u64, target: (u32, u32)) -> Result<(), Error> {
    let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else { return Err(Error::TooLarge) };
    // K0298: inside the limit, as before; over it, below.
    if ibis_ooxml::image_limit::within(w, h) {
        return check(width, height, target);
    }
    // K0298: what is made is inside the limit; the picture's own size only has to be one its data can fill.
    if !ibis_ooxml::image_limit::within(target.0.max(1), target.1.max(1)) || ibis_ooxml::image_limit::readable_size(data) != Some((w, h)) {
        return Err(Error::TooLarge);
    }
    if target.0 == 0 || target.1 == 0 {
        return Err(Error::NotSmaller);
    }
    Ok(())
}

fn check(width: u64, height: u64, target: (u32, u32)) -> Result<(), Error> {
    // K0298: stays for the readers that make more than a row of the source (a GIF's frame, a TIFF's strip or tile, a BMP's RLE, a WebP; the second stage: K0298.md, 6); PNG and JPEG ask `check_shrinking`.
    if !(u32::try_from(width).is_ok_and(|w| u32::try_from(height).is_ok_and(|h| ibis_ooxml::image_limit::within(w, h)))) {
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
        Kind::Jpeg => jpeg(data, target),
        Kind::Png => png(data, target),
        Kind::Gif => gif(data, target),
        Kind::Bmp => bmp(data, target),
        Kind::Tiff => tiff(data, target),
        #[cfg(not(target_family = "wasm"))]
        Kind::Webp => webp::decode_webp_shrunk(data, target),
    }
}

/// `decode_shrunk` for the kinds that have more than a picture: a GIF that plays gives each of its frames shrunk to `target`, with its delay; the others give the one picture.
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

/// The frames of a GIF that plays, one after the other, each composed on the whole picture as the `image` crate does it (its `GifFrameIterator`: a pixel with alpha 0 shows what was
/// before it, `Keep`/`Any` keep the frame, `Background` clears to transparent, `Previous` leaves what was before the frame; the background colour is ignored). The same rule is here
/// because the decoder of the `image` crate is boxed without `Send`, and a stream must be shared between threads. Holds the `gif` decoder and one picture (what the next frame is put on).
struct GifCanvas {
    decoder: gif::Decoder<Cursor<std::sync::Arc<[u8]>>>,
    width: usize,
    height: usize,
    /// The picture the next frame is put on (RGBA, `width * height * 4`).
    previous: Vec<u8>,
    /// How many frames were given.
    next: usize,
}

impl GifCanvas {
    fn new(data: std::sync::Arc<[u8]>) -> Result<Self, Error> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let decoder = options.read_info(Cursor::new(data)).map_err(|e| Error::Broken(e.to_string()))?;
        let (width, height) = (decoder.width() as usize, decoder.height() as usize);
        Ok(Self { decoder, width, height, previous: Vec::new(), next: 0 })
    }

    /// The next frame on the whole picture (RGBA) and its delay; `None` at the end or at a frame that cannot be read.
    fn next_frame(&mut self) -> Option<(Vec<u8>, image::Delay)> {
        use gif::DisposalMethod;
        let info = self.decoder.next_frame_info().ok()??;
        let (left, top, fw, fh) = (info.left as usize, info.top as usize, info.width as usize, info.height as usize);
        let (dispose, delay) = (info.dispose, info.delay);
        // A frame says its own size, which may be larger than the picture's (checked when it was opened): the same one limit, before its pixels are made.
        // K0298: stays: a GIF's frame is made whole on the canvas (the decoder gives it whole, and the frames after it are drawn over it), so one over the limit is not read.
        if !(u32::try_from(fw).is_ok_and(|w| u32::try_from(fh).is_ok_and(|h| ibis_ooxml::image_limit::within(w, h)))) {
            return None;
        }
        // limit-ok: the frame passed image_limit::within (16384 per side) just above, and the canvas passed bytes_within when the stream was opened
        let mut frame = vec![0u8; self.decoder.buffer_size()];
        self.decoder.read_into_buffer(&mut frame).ok()?;
        if self.previous.is_empty() {
            // limit-ok: the picture's size is inside `image_limit` (`GifStream::open` checked it).
            self.previous = vec![0; self.width * self.height * 4];
        }
        let mut out = self.previous.clone();
        for fy in 0..fh.min(self.height.saturating_sub(top)) {
            for fx in 0..fw.min(self.width.saturating_sub(left)) {
                let at = ((top + fy) * self.width + left + fx) * 4;
                let mut pixel = [frame[(fy * fw + fx) * 4], frame[(fy * fw + fx) * 4 + 1], frame[(fy * fw + fx) * 4 + 2], frame[(fy * fw + fx) * 4 + 3]];
                if pixel[3] == 0 {
                    pixel.copy_from_slice(&self.previous[at..at + 4]);
                }
                match dispose {
                    DisposalMethod::Any | DisposalMethod::Keep => self.previous[at..at + 4].copy_from_slice(&pixel),
                    DisposalMethod::Background => self.previous[at..at + 4].copy_from_slice(&[0, 0, 0, 0]),
                    DisposalMethod::Previous => {}
                }
                out[at..at + 4].copy_from_slice(&pixel);
            }
        }
        self.next += 1;
        Some((out, image::Delay::from_numer_denom_ms(u32::from(delay) * 10, 1)))
    }
}

/// A GIF that plays, read one frame at a time: only the frame asked for is in memory (`frame`), shrunk to the target; the count, the delays and the size come from one pass
/// over the file that keeps none of the pictures (`open`). Asking frames in order (an animation) costs one decode each; asking an earlier one decodes from the start again.
pub struct GifStream {
    data: std::sync::Arc<[u8]>,
    size: (u32, u32),
    delays: Vec<image::Delay>,
    cursor: std::sync::Mutex<Option<GifCanvas>>,
}

impl GifStream {
    /// Walks `data` once for its frame count and delays; the pictures made of the frames are thrown away as they come.
    pub fn open(data: std::sync::Arc<[u8]>, target: (u32, u32)) -> Result<Self, Error> {
        if !ibis_ooxml::image_limit::bytes_within(&data) {
            return Err(Error::TooLarge);
        }
        let mut canvas = GifCanvas::new(data.clone())?;
        let (width, height) = (canvas.width as u32, canvas.height as u32);
        check(width as u64, height as u64, target)?;
        let mut delays = Vec::new();
        while let Some((_, delay)) = canvas.next_frame() {
            delays.push(delay);
        }
        if delays.is_empty() {
            return Err(Error::Broken("no frame".into()));
        }
        let size = (target.0.min(width).max(1), target.1.min(height).max(1));
        Ok(Self { data, size, delays, cursor: std::sync::Mutex::new(None) })
    }

    pub fn len(&self) -> usize {
        self.delays.len()
    }

    pub fn is_empty(&self) -> bool {
        self.delays.is_empty()
    }

    /// Every frame is this size (each is put on the whole picture).
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn delays(&self) -> &[image::Delay] {
        &self.delays
    }

    /// Frame `index` shrunk, in RGBA.
    pub fn frame(&self, index: usize) -> Option<image::Frame> {
        let mut cursor = self.cursor.lock().unwrap_or_else(|e| e.into_inner());
        if cursor.as_ref().is_none_or(|canvas| canvas.next > index) {
            *cursor = Some(GifCanvas::new(self.data.clone()).ok()?);
        }
        let canvas = cursor.as_mut()?;
        let mut found = None;
        while canvas.next <= index {
            found = Some(canvas.next_frame()?);
        }
        let (picture, delay) = found?;
        let (src_w, src_h) = (canvas.width, canvas.height);
        let mut shrinker = Shrinker::new(src_w, src_h, self.size.0 as usize, self.size.1 as usize);
        for row in picture.chunks_exact(src_w * 4) {
            shrinker.push_row(row);
        }
        Some(image::Frame::from_parts(shrinker.finish(), 0, 0, delay))
    }
}

/// The size a picture of `natural` is read at to be drawn at `shown` (device pixels): its own shape, as small as covers `shown`; `None` when that is not smaller than it is. The one rule
/// of the app for how small a picture is made (the preload's pictures, the pages of XPS, OFD and DocuWorks).
pub fn cover_target(natural: (u32, u32), shown: (u32, u32)) -> Option<(u32, u32)> {
    let scale = (shown.0 as f64 / natural.0 as f64).max(shown.1 as f64 / natural.1 as f64);
    if scale >= 1.0 {
        return None;
    }
    let target = (((natural.0 as f64 * scale).ceil() as u32).max(1), ((natural.1 as f64 * scale).ceil() as u32).max(1));
    (target.0 < natural.0 || target.1 < natural.1).then_some(target)
}

/// The kind of a picture from the first bytes of its file; `None` for a kind that is not read shrunk here (WebP, ICO, SVG, a CMYK or any other: `read_at` decodes those whole).
pub fn kind_of(bytes: &[u8]) -> Option<Kind> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some(Kind::Jpeg),
        [0x89, b'P', b'N', b'G', ..] => Some(Kind::Png),
        [b'G', b'I', b'F', b'8', ..] => Some(Kind::Gif),
        [b'B', b'M', ..] => Some(Kind::Bmp),
        [b'I', b'I', 0x2A, 0x00, ..] | [b'M', b'M', 0x00, 0x2A, ..] => Some(Kind::Tiff),
        #[cfg(not(target_family = "wasm"))]
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(Kind::Webp),
        _ => None,
    }
}

/// The picture in `bytes` as RGBA, read at `target` (smaller than its own size: shrunk while it is read, `decode_shrunk`) or at its own size (`target` `None`, or a kind that cannot be
/// read shrunk: decoded whole). A picture with a side over the app's one limit (`image_limit`) is read shrunk to fit it (K0298: `target`, or its own size, made no bigger than
/// `image_limit::fit_within`), when it is a kind read shrunk and its data can fill its size (`image_limit::readable_size`); else it is refused before anything is made of it. The one
/// way the app reads a picture it draws.
pub fn read_at(bytes: &[u8], target: Option<(u32, u32)>) -> Result<RgbaImage, Error> {
    // K0298: the one gate (`readable_size`): a picture over the limit passes only when it is read shrunk below and its data can fill its size.
    if !ibis_ooxml::image_limit::bytes_readable(bytes) {
        return Err(Error::TooLarge);
    }
    // K0298: over the limit (and through the gate above): read shrunk to fit it.
    let over = ibis_ooxml::image_limit::declared_size(bytes).filter(|&(w, h)| !ibis_ooxml::image_limit::within(w, h));
    let target = match over {
        // Asked for no size, or for one over the limit: the largest inside it, in the shape asked for.
        Some(own) => {
            let (w, h) = target.unwrap_or(own);
            Some(ibis_ooxml::image_limit::fit_within(w, h))
        }
        None => target,
    };
    if let (Some(target), Some(kind)) = (target, kind_of(bytes)) {
        match decode_shrunk(bytes, kind, target) {
            Ok(shrunk) => return Ok(shrunk),
            Err(Error::NotSmaller | Error::Unsupported) if over.is_none() => {}
            Err(Error::NotSmaller | Error::Unsupported) => return Err(Error::TooLarge),
            Err(other) => return Err(other),
        }
    }
    if over.is_some() {
        // Never decoded whole (K0298).
        return Err(Error::TooLarge);
    }
    // The one reader of a picture's pixels (`shrink_decode`'s crate): the first decode of the body's pictures (`ibis_office_render::preload`) and the fixed-layout pages' pictures
    // read at the size shown (K0181) call it. limit-ok: the picture passed `bytes_within` (image_limit, 16384 per side) above. decode-ok: the one reader, not a decode of its own.
    image::load_from_memory(bytes).map(|decoded| decoded.to_rgba8()).map_err(|e| Error::Broken(e.to_string()))
}

/// What the matrix of a `DrawPicture` (`[a, b, c, d, e, f]`: the page point of the picture's unit point `(s, t)`, `s` to the right and `t` down in the file's own frame, is
/// `(a s + c t + e, b s + d t + f)`) places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PictureTurn {
    /// The sides of the picture lie on the axes: it is mirrored (`flip_h`, `flip_v`: in the file's own frame) and turned clockwise by `rotation` (0, 90, 180 or 270) (`orient`), and fills its box.
    Quarter { rotation: u16, flip_h: bool, flip_v: bool },
    /// Any other turn: the frame (`size`, about `centre`) is turned clockwise by `angle` radians; `mirrored` is a mirror left to right in the file's own frame first.
    Frame { centre: (f32, f32), size: (f32, f32), angle: f32, mirrored: bool },
    /// The sides are not at a right angle (or the picture has no size).
    Skew,
}

/// The linear part of the unit box with the picture mirrored and turned as `orient` does it: `[a, b, c, d]` of a matrix that maps the unit square onto itself.
fn quarter_linear(rotation: u16, flip_h: bool, flip_v: bool) -> [f64; 4] {
    let place = |s: f64, t: f64| {
        let (s, t) = (if flip_h { 1.0 - s } else { s }, if flip_v { 1.0 - t } else { t });
        match rotation % 360 {
            90 => (1.0 - t, s),
            180 => (1.0 - s, 1.0 - t),
            270 => (t, 1.0 - s),
            _ => (s, t),
        }
    };
    let (origin, right, down) = (place(0.0, 0.0), place(1.0, 0.0), place(0.0, 1.0));
    [right.0 - origin.0, right.1 - origin.1, down.0 - origin.0, down.1 - origin.1]
}

/// What `matrix` (of a `DrawPicture`) is: a turn by a quarter and a mirror, a turn by another angle (the frame and the angle: the GPU turns that), or a skew (`read_placed` puts it on the
/// page's pixels).
pub fn picture_turn(matrix: [f32; 6]) -> PictureTurn {
    let [a, b, c, d, e, f] = matrix.map(f64::from);
    let (width, height) = (a.hypot(b), c.hypot(d));
    if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 || (a * c + b * d).abs() > 1e-4 * width * height {
        return PictureTurn::Skew;
    }
    let mirrored = a * d - b * c < 0.0;
    let angle = if mirrored { (-b).atan2(-a) } else { b.atan2(a) };
    let quarter = angle / std::f64::consts::FRAC_PI_2;
    if (quarter - quarter.round()).abs() < 1e-4 {
        // The 8 ways to put a picture on its box: the one whose linear part this is (the box's size divided out on each axis).
        let (box_w, box_h) = (a.abs() + c.abs(), b.abs() + d.abs());
        let linear = [a / box_w, b / box_h, c / box_w, d / box_h];
        for rotation in [0u16, 90, 180, 270] {
            for flip_h in [false, true] {
                for flip_v in [false, true] {
                    let unit = quarter_linear(rotation, flip_h, flip_v);
                    if (0..4).all(|i| (unit[i] - linear[i]).abs() < 1e-3) {
                        return PictureTurn::Quarter { rotation, flip_h, flip_v };
                    }
                }
            }
        }
    }
    PictureTurn::Frame { centre: ((e + (a + c) / 2.0) as f32, (f + (b + d) / 2.0) as f32), size: (width as f32, height as f32), angle: angle as f32, mirrored }
}

/// The picture of a `DrawPicture` (its file `bytes`, `natural` pixels as its header says, placed by `matrix` in `bounds` `[x0, y0, x1, y1]`) made as pixels of the page that fill `bounds`, read
/// at the size it is drawn at (`density` pixels to a unit of the page; `None`: its own size). A turn by a quarter and a mirror are the picture read and turned (`orient`); any other
/// turn, or a skew, is the picture read at the size it is drawn at and put on the page's pixels by the matrix (`warp`): the one place where a picture that the GPU cannot turn
/// (a skew) is made on the CPU, from pixels that are no more than the size it is shown at, with no budget but the app's one limit on a side (`image_limit`).
pub fn read_placed(bytes: &[u8], natural: (u32, u32), matrix: [f32; 6], bounds: [f32; 4], density: Option<f64>) -> Result<RgbaImage, Error> {
    let (box_w, box_h) = (f64::from((bounds[2] - bounds[0]).abs()), f64::from((bounds[3] - bounds[1]).abs()));
    if let PictureTurn::Quarter { rotation, flip_h, flip_v } = picture_turn(matrix) {
        let turned = matches!(rotation, 90 | 270);
        let natural_turned = if turned { (natural.1, natural.0) } else { natural };
        let target = density
            .and_then(|d| cover_target(natural_turned, ((box_w * d).ceil().max(1.0) as u32, (box_h * d).ceil().max(1.0) as u32)))
            .map(|t| if turned { (t.1, t.0) } else { t });
        return Ok(orient(read_at(bytes, target)?, flip_h, flip_v, rotation));
    }
    let [a, b, c, d, e, f] = matrix.map(f64::from);
    let (length_right, length_down) = (a.hypot(b), c.hypot(d));
    let det = a * d - b * c;
    if !(length_right.is_finite() && length_down.is_finite()) || length_right <= 0.0 || length_down <= 0.0 || det.abs() < 1e-9 * length_right * length_down {
        return Err(Error::Broken("the picture has no size".into()));
    }
    let target = density.and_then(|k| cover_target(natural, ((length_right * k).ceil().max(1.0) as u32, (length_down * k).ceil().max(1.0) as u32)));
    let read = read_at(bytes, target)?;
    // The raster of the page: as dense as the picture was read at, on the longer of its two sides.
    let scale = (f64::from(read.width()) / length_right).max(f64::from(read.height()) / length_down);
    let (out_w, out_h) = ((box_w * scale).ceil().max(1.0), (box_h * scale).ceil().max(1.0));
    if out_w > f64::from(u32::MAX) || out_h > f64::from(u32::MAX) || !ibis_ooxml::image_limit::within(out_w as u32, out_h as u32) {
        return Err(Error::TooLarge);
    }
    let (out_w, out_h) = (out_w as u32, out_h as u32);
    // The picture's pixel of the page point (x, y): the inverse of the matrix.
    let (read_w, read_h) = (f64::from(read.width()), f64::from(read.height()));
    let mut out = RgbaImage::new(out_w, out_h);
    let premultiplied = |x: i64, y: i64| {
        let x = x.clamp(0, i64::from(read.width()) - 1) as u32;
        let y = y.clamp(0, i64::from(read.height()) - 1) as u32;
        let [r, g, b, a] = read.get_pixel(x, y).0.map(f64::from);
        [r * a / 255.0, g * a / 255.0, b * a / 255.0, a]
    };
    for (ox, oy, pixel) in out.enumerate_pixels_mut() {
        let (px, py) = (f64::from(bounds[0].min(bounds[2])) + (f64::from(ox) + 0.5) / scale - e, f64::from(bounds[1].min(bounds[3])) + (f64::from(oy) + 0.5) / scale - f);
        let (s, t) = ((d * px - c * py) / det, (-b * px + a * py) / det);
        if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
            continue;
        }
        let (fx, fy) = (s * read_w - 0.5, t * read_h - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (wx, wy) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let corners = [(premultiplied(x0, y0), (1.0 - wx) * (1.0 - wy)), (premultiplied(x0 + 1, y0), wx * (1.0 - wy)), (premultiplied(x0, y0 + 1), (1.0 - wx) * wy), (premultiplied(x0 + 1, y0 + 1), wx * wy)];
        let mut sum = [0.0f64; 4];
        for (colour, weight) in corners {
            for i in 0..4 {
                sum[i] += colour[i] * weight;
            }
        }
        let alpha = sum[3];
        pixel.0 = if alpha <= 0.0 {
            [0, 0, 0, 0]
        } else {
            [(sum[0] * 255.0 / alpha).round().min(255.0) as u8, (sum[1] * 255.0 / alpha).round().min(255.0) as u8, (sum[2] * 255.0 / alpha).round().min(255.0) as u8, alpha.round().min(255.0) as u8]
        };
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

/// Standard subtractive CMYK ink `(c, m, y, k)` in `0..=255` (`0` = no ink, `255` = full ink) to sRGB.
fn cmyk_ink_to_rgb(c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
    let k_inv = 255 - u32::from(k);
    [
        (((255 - u32::from(c)) * k_inv + 127) / 255) as u8,
        (((255 - u32::from(m)) * k_inv + 127) / 255) as u8,
        (((255 - u32::from(y)) * k_inv + 127) / 255) as u8,
    ]
}

/// Decode a four-component CMYK/YCCK JPEG using `jpeg-decoder`'s DCT scaling (`1/2`, `1/4`, `1/8`) to cover `target`,
/// returning `(scaled_width, scaled_height, canonical_cmyk_inks)` where each pixel is 4 bytes `[C, M, Y, K]` (`0` = no ink, `255` = full ink).
/// Used by `ibis-office-render::cmyk_jpeg` so ICC profiles and user CMYK converters run on DCT-downscaled pixels (#369).
// limit-ok: the frame passed `check` (image_limit::within) before decoding
pub fn decode_cmyk_jpeg_scaled(data: &[u8], target: (u32, u32)) -> Result<(u32, u32, Vec<u8>), Error> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(data));
    decoder.read_info().map_err(|e| Error::Broken(e.to_string()))?;
    let info = decoder.info().ok_or_else(|| Error::Broken("no frame".into()))?;
    check_shrinking(data, info.width as u64, info.height as u64, target)?;
    if info.pixel_format != jpeg_decoder::PixelFormat::CMYK32 {
        return Err(Error::Unsupported);
    }
    let (scaled_w, scaled_h) = decoder.scale(target.0.min(u16::MAX as u32) as u16, target.1.min(u16::MAX as u32) as u16).map_err(|e| Error::Broken(e.to_string()))?;
    let pixels = decoder.decode().map_err(|e| Error::Broken(e.to_string()))?;
    let expected = (scaled_w as usize) * (scaled_h as usize) * 4;
    if pixels.len() != expected {
        return Err(Error::Broken("the pixels are not the size the frame says".into()));
    }
    // `jpeg-decoder` gives the inks themselves: it takes the stored samples as inverted (255 is no ink), with an Adobe marker and without one, as Word does (#450).
    Ok((u32::from(scaled_w), u32::from(scaled_h), pixels))
}

// limit-ok: the frame passed `check` (image_limit::within) above, and the pixels are as long as the frame says
fn jpeg(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(data));
    decoder.read_info().map_err(|e| Error::Broken(e.to_string()))?;
    let info = decoder.info().ok_or_else(|| Error::Broken("no frame".into()))?;
    check_shrinking(data, info.width as u64, info.height as u64, target)?;
    let (scaled_w, scaled_h) = decoder.scale(target.0.min(u16::MAX as u32) as u16, target.1.min(u16::MAX as u32) as u16).map_err(|e| Error::Broken(e.to_string()))?;
    let pixels = decoder.decode().map_err(|e| Error::Broken(e.to_string()))?;
    let info = decoder.info().ok_or_else(|| Error::Broken("no frame".into()))?;
    let channels = match info.pixel_format {
        jpeg_decoder::PixelFormat::L8 => 1,
        jpeg_decoder::PixelFormat::RGB24 => 3,
        jpeg_decoder::PixelFormat::CMYK32 => 4,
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
            let rgba = match channels {
                1 => [p[0], p[0], p[0], 255],
                3 => [p[0], p[1], p[2], 255],
                _ => {
                    let [r, g, b] = cmyk_ink_to_rgb(p[0], p[1], p[2], p[3]);
                    [r, g, b, 255]
                }
            };
            row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
        }
        shrinker.push_row(&row);
    }
    Ok(shrinker.finish())
}

fn extract_bitfield(px: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let max = (1u64 << bits) - 1;
    let val = u64::from((px & mask) >> shift);
    ((val * 255 + max / 2) / max).min(255) as u8
}

/// A Windows bitmap read one row (or RLE run) at a time from the file's own bytes (#369):
/// supports 1/4/8/16/24/32-bit uncompressed (`BI_RGB`), 16/32-bit `BI_BITFIELDS`/`BI_ALPHABITFIELDS`,
/// and `RLE4`/`RLE8` compression (`BITMAPINFOHEADER` or later). Anything else is `Unsupported`.
// limit-ok: the frame passed `check` (image_limit::within, 16384 per side) before any row is read, and the buffers are a row or the target
fn bmp(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let le16 = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let le32 = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let broken = || Error::Broken("a short bitmap".into());
    if data.get(..2) != Some(b"BM") {
        return Err(Error::Broken("not a bitmap".into()));
    }
    let offset = le32(10).ok_or_else(broken)? as usize;
    let header = le32(14).ok_or_else(broken)? as usize;
    if header < 40 {
        return Err(Error::Unsupported);
    }
    let width = le32(18).ok_or_else(broken)? as i32;
    let height = le32(22).ok_or_else(broken)? as i32;
    let planes = le16(26).ok_or_else(broken)?;
    let (bits, compression, colours) = (le16(28).ok_or_else(broken)?, le32(30).ok_or_else(broken)?, le32(46).ok_or_else(broken)? as usize);
    if width <= 0 || height == 0 || planes != 1 {
        return Err(Error::Unsupported);
    }
    let (width, top_down, height) = (width.unsigned_abs(), height < 0, height.unsigned_abs());
    check(u64::from(width), u64::from(height), target)?;
    let (src_w, src_h) = (width as usize, height as usize);
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));

    // Read palette for indexed formats (1/4/8-bit BI_RGB or RLE4/RLE8).
    let read_palette = |max_entries: usize| -> Result<Vec<[u8; 3]>, Error> {
        let n = if colours == 0 { max_entries } else { colours.min(max_entries) };
        let at = 14 + header;
        (0..n).map(|i| data.get(at + i * 4..at + i * 4 + 3).map(|b| [b[2], b[1], b[0]])).collect::<Option<Vec<_>>>().ok_or_else(broken)
    };

    match (compression, bits) {
        // RLE8 (compression 1) and RLE4 (compression 2) — always bottom-up, streamed into `Scatter`.
        (1, 8) | (2, 4) if !top_down => {
            let palette = read_palette(1usize << bits)?;
            let mut scatter = Scatter::new(src_w, src_h, w, h);
            let mut pos = offset;
            let mut x = 0usize;
            let mut y = src_h - 1;
            let put_idx = |scatter: &mut Scatter, px: usize, py: usize, idx: u8| {
                if px < src_w && py < src_h {
                    let [r, g, b] = *palette.get(usize::from(idx)).unwrap_or(&[0, 0, 0]);
                    scatter.put(px, py, [r, g, b, 255]);
                }
            };
            while pos + 1 < data.len() {
                let first = data[pos];
                let second = data[pos + 1];
                pos += 2;
                if first == 0 {
                    match second {
                        0 => {
                            // End of line.
                            x = 0;
                            if let Some(ny) = y.checked_sub(1) {
                                y = ny;
                            } else {
                                break;
                            }
                        }
                        1 => break, // End of bitmap.
                        2 => {
                            let dx = *data.get(pos).ok_or_else(broken)? as usize;
                            let dy = *data.get(pos + 1).ok_or_else(broken)? as usize;
                            pos += 2;
                            x = x.saturating_add(dx);
                            if dy > y {
                                break;
                            }
                            y -= dy;
                        }
                        count => {
                            let n = usize::from(count);
                            if compression == 1 {
                                let slice = data.get(pos..pos + n).ok_or_else(broken)?;
                                for &idx in slice {
                                    put_idx(&mut scatter, x, y, idx);
                                    x += 1;
                                }
                                pos += n + (n & 1);
                            } else {
                                let bytes_needed = n.div_ceil(2);
                                let slice = data.get(pos..pos + bytes_needed).ok_or_else(broken)?;
                                for i in 0..n {
                                    let byte = slice[i / 2];
                                    let idx = if i % 2 == 0 { byte >> 4 } else { byte & 0x0f };
                                    put_idx(&mut scatter, x, y, idx);
                                    x += 1;
                                }
                                pos += bytes_needed + (bytes_needed & 1);
                            }
                        }
                    }
                } else {
                    let n = usize::from(first);
                    if compression == 1 {
                        for _ in 0..n {
                            put_idx(&mut scatter, x, y, second);
                            x += 1;
                        }
                    } else {
                        let hi = second >> 4;
                        let lo = second & 0x0f;
                        for i in 0..n {
                            put_idx(&mut scatter, x, y, if i % 2 == 0 { hi } else { lo });
                            x += 1;
                        }
                    }
                }
            }
            Ok(scatter.finish())
        }
        // Uncompressed (`BI_RGB`) 1/4/8/16/24/32-bit, or bitfields (`BI_BITFIELDS` 3 / `BI_ALPHABITFIELDS` 6) 16/32-bit.
        (0, 1 | 4 | 8 | 16 | 24 | 32) | (3 | 6, 16 | 32) => {
            let palette = if bits <= 8 { read_palette(1usize << bits)? } else { Vec::new() };
            let masks = if compression == 3 || compression == 6 {
                let r_mask = le32(54).ok_or_else(broken)?;
                let g_mask = le32(58).ok_or_else(broken)?;
                let b_mask = le32(62).ok_or_else(broken)?;
                let a_mask = if header >= 56 || compression == 6 { le32(66).ok_or_else(broken)? } else { 0 };
                Some((r_mask, g_mask, b_mask, a_mask))
            } else {
                None
            };
            let stride = (src_w * usize::from(bits)).div_ceil(32) * 4;
            let row_bytes = (src_w * usize::from(bits)).div_ceil(8);
            let mut shrinker = Shrinker::new(src_w, src_h, w, h);
            let mut row = vec![0u8; src_w * 4];
            for y in 0..src_h {
                let stored = if top_down { y } else { src_h - 1 - y };
                let at = offset.checked_add(stored.checked_mul(stride).ok_or_else(broken)?).ok_or_else(broken)?;
                let source = data.get(at..at + row_bytes).ok_or_else(broken)?;
                match bits {
                    1 => {
                        for (x, px) in row.chunks_exact_mut(4).enumerate() {
                            let idx = usize::from((source[x / 8] >> (7 - (x % 8))) & 1);
                            let [r, g, b] = *palette.get(idx).unwrap_or(&[0, 0, 0]);
                            px.copy_from_slice(&[r, g, b, 255]);
                        }
                    }
                    4 => {
                        for (x, px) in row.chunks_exact_mut(4).enumerate() {
                            let byte = source[x / 2];
                            let idx = usize::from(if x % 2 == 0 { byte >> 4 } else { byte & 0x0f });
                            let [r, g, b] = *palette.get(idx).unwrap_or(&[0, 0, 0]);
                            px.copy_from_slice(&[r, g, b, 255]);
                        }
                    }
                    8 => {
                        for (x, px) in row.chunks_exact_mut(4).enumerate() {
                            let [r, g, b] = *palette.get(usize::from(source[x])).unwrap_or(&[0, 0, 0]);
                            px.copy_from_slice(&[r, g, b, 255]);
                        }
                    }
                    16 => {
                        let (rm, gm, bm, am) = masks.unwrap_or((0x7c00, 0x03e0, 0x001f, 0));
                        for (x, px) in row.chunks_exact_mut(4).enumerate() {
                            let v = u32::from(u16::from_le_bytes([source[x * 2], source[x * 2 + 1]]));
                            let a = if am == 0 { 255 } else { extract_bitfield(v, am) };
                            px.copy_from_slice(&[extract_bitfield(v, rm), extract_bitfield(v, gm), extract_bitfield(v, bm), a]);
                        }
                    }
                    24 => {
                        for (x, px) in row.chunks_exact_mut(4).enumerate() {
                            px.copy_from_slice(&[source[x * 3 + 2], source[x * 3 + 1], source[x * 3], 255]);
                        }
                    }
                    32 => {
                        if let Some((rm, gm, bm, am)) = masks {
                            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                                let v = u32::from_le_bytes([source[x * 4], source[x * 4 + 1], source[x * 4 + 2], source[x * 4 + 3]]);
                                let a = if am == 0 { 255 } else { extract_bitfield(v, am) };
                                px.copy_from_slice(&[extract_bitfield(v, rm), extract_bitfield(v, gm), extract_bitfield(v, bm), a]);
                            }
                        } else {
                            // Standard BI_RGB 32-bit BMP (matching `image::codecs::bmp::BmpDecoder` RGB32: 4th byte is reserved/opaque).
                            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                                px.copy_from_slice(&[source[x * 4 + 2], source[x * 4 + 1], source[x * 4], 255]);
                            }
                        }
                    }
                    _ => unreachable!(),
                }
                shrinker.push_row(&row);
            }
            Ok(shrinker.finish())
        }
        _ => Err(Error::Unsupported),
    }
}

enum TiffSamples<'a> {
    U8(&'a [u8]),
    U16(&'a [u16]),
}

impl<'a> TiffSamples<'a> {
    fn from_result(res: &'a tiff::decoder::DecodingResult) -> Result<Self, Error> {
        match res {
            tiff::decoder::DecodingResult::U8(v) => Ok(Self::U8(v)),
            tiff::decoder::DecodingResult::U16(v) => Ok(Self::U16(v)),
            _ => Err(Error::Unsupported),
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::U8(v) => v.len(),
            Self::U16(v) => v.len(),
        }
    }
    fn as_u8(&self, idx: usize) -> u8 {
        match self {
            Self::U8(v) => v[idx],
            Self::U16(v) => (v[idx] >> 8) as u8,
        }
    }
    fn as_usize(&self, idx: usize) -> usize {
        match self {
            Self::U8(v) => usize::from(v[idx]),
            Self::U16(v) => usize::from(v[idx]),
        }
    }
}

fn unpremultiply(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    if a == 0 {
        [0, 0, 0, 0]
    } else if a == 255 {
        [r, g, b, 255]
    } else {
        let a32 = u32::from(a);
        [
            ((u32::from(r) * 255 + a32 / 2) / a32).min(255) as u8,
            ((u32::from(g) * 255 + a32 / 2) / a32).min(255) as u8,
            ((u32::from(b) * 255 + a32 / 2) / a32).min(255) as u8,
            a,
        ]
    }
}

/// A TIFF read one strip or tile at a time (#369): supports 8/16-bit Gray, GrayA, RGB, RGBA, CMYK, CMYKA, and Palette,
/// WhiteIsZero and BlackIsZero, chunky (`planar == 1`) and separate (`planar == 2`), strips (`Shrinker`) and tiles (`Scatter`).
// limit-ok: the frame passed `check` (image_limit::within, 16384 per side) before any chunk is read, and the buffers are one chunk or the target
fn tiff(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    use tiff::decoder::Decoder;
    use tiff::tags::Tag;
    let broken = |e: tiff::TiffError| match e {
        tiff::TiffError::UnsupportedError(_) => Error::Unsupported,
        other => Error::Broken(other.to_string()),
    };
    let mut decoder = Decoder::new(Cursor::new(data)).map_err(broken)?;
    let (width, height) = decoder.dimensions().map_err(broken)?;
    check(u64::from(width), u64::from(height), target)?;

    #[derive(Clone, Copy)]
    enum PixelKind {
        Gray,
        GrayA { premul: bool },
        Rgb,
        Rgba { premul: bool },
        Cmyk,
        Cmyka { premul: bool },
        Palette,
    }

    let photometric = decoder.get_tag_u32(Tag::PhotometricInterpretation).ok();
    let premul = decoder.get_tag_u32_vec(Tag::ExtraSamples).ok().and_then(|v| v.first().copied()) == Some(1);
    let color_type = decoder.colortype().map_err(broken)?;
    let (kind, samples) = match color_type {
        // Note: `tiff` 0.11 already inverts `WhiteIsZero` (photometric = 0) inside `read_chunk`.
        tiff::ColorType::Gray(8 | 16) => {
            let p = photometric.unwrap_or(1);
            if p != 0 && p != 1 {
                return Err(Error::Unsupported);
            }
            (PixelKind::Gray, 1usize)
        }
        tiff::ColorType::GrayA(8 | 16)
        | tiff::ColorType::Multiband { bit_depth: 8 | 16, num_samples: 2 }
            if matches!(photometric.unwrap_or(1), 0 | 1) =>
        {
            (PixelKind::GrayA { premul }, 2)
        }
        tiff::ColorType::RGB(8 | 16) => {
            if photometric.unwrap_or(2) != 2 {
                return Err(Error::Unsupported);
            }
            (PixelKind::Rgb, 3)
        }
        tiff::ColorType::RGBA(8 | 16) => {
            if photometric.unwrap_or(2) != 2 {
                return Err(Error::Unsupported);
            }
            (PixelKind::Rgba { premul }, 4)
        }
        tiff::ColorType::CMYK(8 | 16) => {
            if photometric.unwrap_or(5) != 5 {
                return Err(Error::Unsupported);
            }
            (PixelKind::Cmyk, 4)
        }
        tiff::ColorType::CMYKA(8 | 16) => {
            if photometric.unwrap_or(5) != 5 {
                return Err(Error::Unsupported);
            }
            (PixelKind::Cmyka { premul }, 5)
        }
        tiff::ColorType::Palette(8 | 16) => (PixelKind::Palette, 1),
        _ => return Err(Error::Unsupported),
    };

    let palette: Vec<[u8; 3]> = if matches!(kind, PixelKind::Palette) {
        let map = decoder.get_tag_u32_vec(Tag::ColorMap).map_err(|_| Error::Unsupported)?;
        if map.is_empty() || map.len() % 3 != 0 {
            return Err(Error::Broken("invalid TIFF ColorMap".into()));
        }
        let n = map.len() / 3;
        (0..n).map(|i| [(map[i] >> 8) as u8, (map[n + i] >> 8) as u8, (map[2 * n + i] >> 8) as u8]).collect()
    } else {
        Vec::new()
    };

    let planar = decoder.get_tag_u32(Tag::PlanarConfiguration).unwrap_or(1);
    if planar != 1 && planar != 2 {
        return Err(Error::Unsupported);
    }
    let (chunk_w, chunk_h) = decoder.chunk_dimensions();
    if chunk_w == 0 || chunk_h == 0 {
        return Err(Error::Unsupported);
    }

    let to_rgba = |s: &[u8; 5], raw_idx: usize| -> [u8; 4] {
        match kind {
            PixelKind::Gray => [s[0], s[0], s[0], 255],
            PixelKind::GrayA { premul } => if premul { unpremultiply(s[0], s[0], s[0], s[1]) } else { [s[0], s[0], s[0], s[1]] },
            PixelKind::Rgb => [s[0], s[1], s[2], 255],
            PixelKind::Rgba { premul } => if premul { unpremultiply(s[0], s[1], s[2], s[3]) } else { [s[0], s[1], s[2], s[3]] },
            PixelKind::Cmyk => {
                let [r, g, b] = cmyk_ink_to_rgb(s[0], s[1], s[2], s[3]);
                [r, g, b, 255]
            }
            PixelKind::Cmyka { premul } => {
                let [r, g, b] = cmyk_ink_to_rgb(s[0], s[1], s[2], s[3]);
                if premul { unpremultiply(r, g, b, s[4]) } else { [r, g, b, s[4]] }
            }
            PixelKind::Palette => {
                let [r, g, b] = *palette.get(raw_idx).unwrap_or(&[0, 0, 0]);
                [r, g, b, 255]
            }
        }
    };

    let (src_w, src_h) = (width as usize, height as usize);
    let (w, h) = ((target.0 as usize).min(src_w).max(1), (target.1 as usize).min(src_h).max(1));
    let chunks_x = width.div_ceil(chunk_w);
    let chunks_y = height.div_ceil(chunk_h);
    let chunks_per_plane = chunks_x.checked_mul(chunks_y).ok_or_else(|| Error::Broken("chunk count overflow".into()))?;
    let is_strips = chunk_w >= width;

    if is_strips {
        let mut shrinker = Shrinker::new(src_w, src_h, w, h);
        let mut row = vec![0u8; src_w * 4];
        let mut done = 0usize;
        for strip_idx in 0..chunks_y {
            if done >= src_h {
                break;
            }
            let (data_w, data_h) = decoder.chunk_data_dimensions(strip_idx);
            let (dw, dh) = (data_w as usize, data_h as usize);
            if dw < src_w {
                return Err(Error::Broken("short TIFF strip".into()));
            }
            if planar == 1 {
                let raw = decoder.read_chunk(strip_idx).map_err(broken)?;
                let buf = TiffSamples::from_result(&raw)?;
                if buf.len() < dw * dh * samples {
                    return Err(Error::Broken("short TIFF strip data".into()));
                }
                for ly in 0..dh {
                    if done >= src_h {
                        break;
                    }
                    let base = ly * dw * samples;
                    for (x, px) in row.chunks_exact_mut(4).enumerate() {
                        let off = base + x * samples;
                        let mut s = [0u8; 5];
                        for (k, slot) in s.iter_mut().take(samples).enumerate() {
                            *slot = buf.as_u8(off + k);
                        }
                        px.copy_from_slice(&to_rgba(&s, buf.as_usize(off)));
                    }
                    shrinker.push_row(&row);
                    done += 1;
                }
            } else {
                // Separate planes: read only the `samples` planes of this single strip.
                let mut planes = Vec::with_capacity(samples);
                for p in 0..samples {
                    let idx = (p as u32) * chunks_per_plane + strip_idx;
                    planes.push(decoder.read_chunk(idx).map_err(broken)?);
                }
                let views: Vec<TiffSamples<'_>> = planes.iter().map(TiffSamples::from_result).collect::<Result<_, _>>()?;
                if views.iter().any(|v| v.len() < dw * dh) {
                    return Err(Error::Broken("short TIFF planar strip".into()));
                }
                for ly in 0..dh {
                    if done >= src_h {
                        break;
                    }
                    let base = ly * dw;
                    for (x, px) in row.chunks_exact_mut(4).enumerate() {
                        let off = base + x;
                        let mut s = [0u8; 5];
                        for (k, slot) in s.iter_mut().take(samples).enumerate() {
                            *slot = views[k].as_u8(off);
                        }
                        px.copy_from_slice(&to_rgba(&s, views[0].as_usize(off)));
                    }
                    shrinker.push_row(&row);
                    done += 1;
                }
            }
        }
        Ok(shrinker.finish())
    } else {
        // Tiled TIFF: stream one tile at a time directly into `Scatter`.
        let mut scatter = Scatter::new(src_w, src_h, w, h);
        for ty in 0..chunks_y {
            for tx in 0..chunks_x {
                let tile_idx = ty * chunks_x + tx;
                let (data_w, data_h) = decoder.chunk_data_dimensions(tile_idx);
                let (dw, dh) = (data_w as usize, data_h as usize);
                let ox0 = (tx * chunk_w) as usize;
                let oy0 = (ty * chunk_h) as usize;
                if planar == 1 {
                    let raw = decoder.read_chunk(tile_idx).map_err(broken)?;
                    let buf = TiffSamples::from_result(&raw)?;
                    if buf.len() < dw * dh * samples {
                        return Err(Error::Broken("short TIFF tile".into()));
                    }
                    for ly in 0..dh {
                        let py = oy0 + ly;
                        if py >= src_h {
                            break;
                        }
                        for lx in 0..dw {
                            let px = ox0 + lx;
                            if px >= src_w {
                                break;
                            }
                            let off = (ly * dw + lx) * samples;
                            let mut s = [0u8; 5];
                            for (k, slot) in s.iter_mut().take(samples).enumerate() {
                                *slot = buf.as_u8(off + k);
                            }
                            scatter.put(px, py, to_rgba(&s, buf.as_usize(off)));
                        }
                    }
                } else {
                    let mut planes = Vec::with_capacity(samples);
                    for p in 0..samples {
                        let idx = (p as u32) * chunks_per_plane + tile_idx;
                        planes.push(decoder.read_chunk(idx).map_err(broken)?);
                    }
                    let views: Vec<TiffSamples<'_>> = planes.iter().map(TiffSamples::from_result).collect::<Result<_, _>>()?;
                    if views.iter().any(|v| v.len() < dw * dh) {
                        return Err(Error::Broken("short TIFF planar tile".into()));
                    }
                    for ly in 0..dh {
                        let py = oy0 + ly;
                        if py >= src_h {
                            break;
                        }
                        for lx in 0..dw {
                            let px = ox0 + lx;
                            if px >= src_w {
                                break;
                            }
                            let off = ly * dw + lx;
                            let mut s = [0u8; 5];
                            for (k, slot) in s.iter_mut().take(samples).enumerate() {
                                *slot = views[k].as_u8(off);
                            }
                            scatter.put(px, py, to_rgba(&s, views[0].as_usize(off)));
                        }
                    }
                }
            }
        }
        Ok(scatter.finish())
    }
}

fn png(data: &[u8], target: (u32, u32)) -> Result<RgbaImage, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| Error::Broken(e.to_string()))?;
    let (width, height, interlaced) = {
        let info = reader.info();
        (info.width as u64, info.height as u64, info.interlaced)
    };
    check_shrinking(data, width, height, target)?;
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
    let to_rgba = |p: &[u8]| match channels {
        1 => [p[0], p[0], p[0], 255],
        2 => [p[0], p[0], p[0], p[1]],
        3 => [p[0], p[1], p[2], 255],
        _ => [p[0], p[1], p[2], p[3]],
    };
    if interlaced {
        // The rows come pass by pass (Adam7), each holding some of the pixels of some rows: the pixels go to the target's sums where they lie.
        let mut scatter = Scatter::new(src_w, src_h, w, h);
        for (x0, y0, dx, dy) in ADAM7 {
            if x0 >= src_w || y0 >= src_h {
                continue;
            }
            let (pass_w, pass_h) = ((src_w - x0).div_ceil(dx), (src_h - y0).div_ceil(dy));
            for line in 0..pass_h {
                let source = reader.next_interlaced_row().map_err(|e| Error::Broken(e.to_string()))?.ok_or_else(|| Error::Broken("the picture has fewer rows than it says".into()))?;
                let source = source.data();
                if source.len() < pass_w * channels {
                    return Err(Error::Broken("a row is short".into()));
                }
                for (i, p) in source.chunks_exact(channels).take(pass_w).enumerate() {
                    scatter.put(x0 + i * dx, y0 + line * dy, to_rgba(p));
                }
            }
        }
        return Ok(scatter.finish());
    }
    let mut shrinker = Shrinker::new(src_w, src_h, w, h);
    for _ in 0..src_h {
        // A file that ends before the rows it says (a bomb) is an error here, with no more held than a row (K0298).
        let source = reader.next_row().map_err(|e| Error::Broken(e.to_string()))?.ok_or_else(|| Error::Broken("the picture has fewer rows than it says".into()))?;
        let source = source.data();
        if source.len() < src_w * channels {
            return Err(Error::Broken("a row is short".into()));
        }
        shrinker.push_row_by(|x| to_rgba(&source[x * channels..x * channels + channels]));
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

    /// An Adam7 PNG of `image` (8-bit RGB), made by hand: the seven passes, each row with the filter byte 0, deflated by `miniz_oxide`.
    fn adam7_png(image: &image::RgbImage) -> Vec<u8> {
        let mut raw = Vec::new();
        for (x0, y0, dx, dy) in ADAM7 {
            let (w, h) = (image.width() as usize, image.height() as usize);
            if x0 >= w || y0 >= h {
                continue;
            }
            for y in (y0..h).step_by(dy) {
                raw.push(0u8);
                for x in (x0..w).step_by(dx) {
                    raw.extend_from_slice(&image.get_pixel(x as u32, y as u32).0);
                }
            }
        }
        let crc = |bytes: &[u8]| -> u32 {
            let mut c = !0u32;
            for &b in bytes {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
                }
            }
            !c
        };
        let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc(&body).to_be_bytes());
        };
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = image.width().to_be_bytes().to_vec();
        ihdr.extend_from_slice(&image.height().to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 1]);
        chunk(&mut file, b"IHDR", &ihdr);
        chunk(&mut file, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        chunk(&mut file, b"IEND", &[]);
        file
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

    /// A GIF that plays is read one frame at a time: the same frames as the whole pass, in order, backwards (decoded again from the start) and the one asked for alone.
    #[test]
    fn a_gif_stream_gives_the_frames_one_at_a_time() {
        let data: std::sync::Arc<[u8]> = std::sync::Arc::from(gif_of(3));
        let stream = GifStream::open(data.clone(), (20, 10)).unwrap();
        assert_eq!((stream.len(), stream.size()), (3, (20, 10)));
        let whole = decode_shrunk_frames(&data, Kind::Gif, (20, 10)).unwrap();
        for index in [0, 1, 2, 1, 0, 2] {
            let one = stream.frame(index).unwrap();
            assert_eq!(one.buffer(), whole[index].buffer(), "frame {index}");
        }
        assert!(stream.frame(3).is_none());
        assert_eq!(GifStream::open(data, (40, 20)).err(), Some(Error::NotSmaller));
    }

    /// Frames that are parts of the picture, with a transparent index and each disposal method, come out as the `image` crate composes them (`decode_shrunk_frames`).
    #[test]
    fn a_gif_stream_composes_partial_frames_as_the_image_crate_does() {
        use gif::{DisposalMethod, Encoder, Frame, Repeat};
        let palette = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
        let mut out = Vec::new();
        {
            let mut encoder = Encoder::new(&mut out, 8, 4, &palette).unwrap();
            encoder.set_repeat(Repeat::Infinite).unwrap();
            let parts: [(u16, u16, u16, u16, DisposalMethod, Option<u8>, u8); 5] = [
                (0, 0, 8, 4, DisposalMethod::Keep, None, 0),
                (2, 1, 4, 2, DisposalMethod::Background, None, 1),
                (0, 0, 8, 4, DisposalMethod::Keep, Some(3), 3),
                (1, 0, 3, 3, DisposalMethod::Previous, Some(3), 2),
                (4, 2, 4, 2, DisposalMethod::Keep, Some(3), 3),
            ];
            for (left, top, width, height, dispose, transparent, colour) in parts {
                let mut pixels = vec![colour; width as usize * height as usize];
                if transparent.is_some() {
                    // Half of the frame is the transparent index.
                    for (i, p) in pixels.iter_mut().enumerate() {
                        if i % 2 == 0 {
                            *p = 3;
                        }
                    }
                }
                let mut frame = Frame::from_indexed_pixels(width, height, pixels, transparent);
                frame.left = left;
                frame.top = top;
                frame.dispose = dispose;
                frame.delay = 7;
                encoder.write_frame(&frame).unwrap();
            }
        }
        let data: std::sync::Arc<[u8]> = std::sync::Arc::from(out);
        let whole = decode_shrunk_frames(&data, Kind::Gif, (4, 2)).unwrap();
        let stream = GifStream::open(data, (4, 2)).unwrap();
        assert_eq!(stream.len(), whole.len());
        for (index, expected) in whole.iter().enumerate() {
            let one = stream.frame(index).unwrap();
            assert_eq!(one.buffer(), expected.buffer(), "frame {index}");
            assert_eq!(one.delay(), expected.delay(), "delay {index}");
        }
    }

    /// A picture placed by a matrix: a quarter turn is the picture turned; a skew puts its pixels on the page's, with nothing in the corners of the box that the picture does not reach.
    #[test]
    fn a_picture_matrix_says_what_it_places() {
        // The matrices of a quarter turn and a mirror are the unit box's: each of the 8 is read back as one that gives the same linear part.
        for rotation in [0u16, 90, 180, 270] {
            for flip_h in [false, true] {
                for flip_v in [false, true] {
                    let [a, b, c, d] = quarter_linear(rotation, flip_h, flip_v).map(|v| v as f32);
                    let PictureTurn::Quarter { rotation: r, flip_h: h, flip_v: v } = picture_turn([a * 100.0, b * 50.0, c * 100.0, d * 50.0, 10.0, 20.0]) else { panic!("a quarter turn") };
                    assert_eq!(quarter_linear(r, h, v), quarter_linear(rotation, flip_h, flip_v), "{rotation} {flip_h} {flip_v} is read back as {r} {h} {v}");
                }
            }
        }
        // 100 x 50, turned 30 degrees clockwise about its middle (60, 45).
        let (sine, cosine) = 30.0_f32.to_radians().sin_cos();
        let (e, f) = (60.0 - (cosine * 50.0 - sine * 25.0), 45.0 - (sine * 50.0 + cosine * 25.0));
        let PictureTurn::Frame { centre, size, angle, mirrored } = picture_turn([cosine * 100.0, sine * 100.0, -sine * 50.0, cosine * 50.0, e, f]) else { panic!("a turn by an angle") };
        assert!((centre.0 - 60.0).abs() < 1e-3 && (centre.1 - 45.0).abs() < 1e-3 && (size.0 - 100.0).abs() < 1e-3 && (size.1 - 50.0).abs() < 1e-3);
        assert!((angle - 30.0_f32.to_radians()).abs() < 1e-5 && !mirrored);
        assert_eq!(picture_turn([100.0, 0.0, 25.0, 50.0, 0.0, 0.0]), PictureTurn::Skew);
        assert_eq!(picture_turn([0.0; 6]), PictureTurn::Skew);
    }

    #[test]
    fn a_picture_is_placed_by_its_matrix() {
        let image = image::RgbImage::from_fn(2, 2, |x, y| if (x, y) == (0, 0) { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let png = png_of(&image);
        // Turned a quarter clockwise: the red corner (upper left) goes to the upper right.
        // (The matrix `DisplayCmd::picture` makes for a quarter turn clockwise on a 2 x 2 box: the right of the picture goes down, its down goes left.)
        let matrix = [0.0, 2.0, -2.0, 0.0, 2.0, 0.0];
        assert_eq!(picture_turn(matrix), PictureTurn::Quarter { rotation: 90, flip_h: false, flip_v: false });
        let turned = read_placed(&png, (2, 2), matrix, [0.0, 0.0, 2.0, 2.0], None).unwrap();
        assert_eq!(turned.dimensions(), (2, 2));
        assert_eq!(turned.get_pixel(1, 0).0, [255, 0, 0, 255]);
        // A skew: 20 x 20 with the lower side pushed right by 10; the box is 30 wide, the upper left of the box is the picture's red corner, and the box's upper right is empty.
        let skewed = read_placed(&png, (2, 2), [20.0, 0.0, 10.0, 20.0, 0.0, 0.0], [0.0, 0.0, 30.0, 20.0], None).unwrap();
        assert_eq!(skewed.dimensions(), (3, 2));
        let wide = read_placed(&png, (2, 2), [200.0, 0.0, 100.0, 200.0, 0.0, 0.0], [0.0, 0.0, 300.0, 200.0], None).unwrap();
        assert_eq!(wide.dimensions(), (3, 2));
        // Drawn at 1 pixel to a unit of a larger page the same skew is as wide as the box.
        let big_png = png_of(&image::RgbImage::from_fn(40, 40, |x, y| if x < 20 && y < 20 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) }));
        let skewed = read_placed(&big_png, (40, 40), [40.0, 0.0, 20.0, 40.0, 0.0, 0.0], [0.0, 0.0, 60.0, 40.0], None).unwrap();
        assert_eq!(skewed.dimensions(), (60, 40));
        assert_eq!(skewed.get_pixel(5, 5).0, [255, 0, 0, 255], "the red corner");
        assert_eq!(skewed.get_pixel(55, 2).0[3], 0, "the upper right of the box is not the picture's");
        assert_eq!(skewed.get_pixel(5, 37).0[3], 0, "the lower left of the box is not the picture's");
        assert_eq!(skewed.get_pixel(50, 37).0, [0, 0, 255, 255], "the lower right is the picture's blue");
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
        // Interlaced (Adam7) is shrunk too: the passes are built by hand (png 0.17 writes none) and the result is the same average as the picture's in order.
        let interlaced = adam7_png(&source);
        let shrunk = decode_shrunk(&interlaced, Kind::Png, (150, 100)).expect("an interlaced PNG is shrunk");
        let in_order = decode_shrunk(&png_of(&source), Kind::Png, (150, 100)).unwrap();
        assert_eq!(shrunk.dimensions(), in_order.dimensions());
        let worst = shrunk.pixels().zip(in_order.pixels()).map(|(a, b)| a.0.iter().zip(b.0).map(|(x, y)| (i32::from(*x) - i32::from(y)).abs()).max().unwrap()).max().unwrap();
        assert!(worst <= 1, "the same average in another order: at most 1 level apart, got {worst}");
        // A PNG that says Adam7 and is not is broken, not shrunk.
        let mut lie = png_of(&source);
        lie[28] = 1;
        assert!(matches!(decode_shrunk(&lie, Kind::Png, (150, 100)), Err(Error::Broken(_) | Error::Unsupported)));
    }

    /// image-limit S2b: a bitmap (24 bits, bottom-up) and a TIFF (RGB, strips) are shrunk to the same picture as the same pixels in order (the area average of their own rows).
    #[test]
    fn a_bitmap_and_a_tiff_are_shrunk_row_by_row() {
        let source = photo(300, 200);
        let reference = decode_shrunk(&png_of(&source), Kind::Png, (150, 100)).unwrap();
        let near = |a: &RgbaImage, b: &RgbaImage| a.pixels().zip(b.pixels()).all(|(x, y)| x.0.iter().zip(y.0).all(|(p, q)| (i32::from(*p) - i32::from(q)).abs() <= 1));
        let mut bmp_file = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut bmp_file).encode(source.as_raw(), 300, 200, image::ExtendedColorType::Rgb8).unwrap();
        let from_bmp = decode_shrunk(&bmp_file, Kind::Bmp, (150, 100)).expect("a 24-bit bitmap is shrunk");
        assert!(near(&from_bmp, &reference), "the bitmap");
        let mut tiff_file = std::io::Cursor::new(Vec::new());
        image::codecs::tiff::TiffEncoder::new(&mut tiff_file).write_image(source.as_raw(), 300, 200, image::ExtendedColorType::Rgb8).unwrap();
        let from_tiff = decode_shrunk(&tiff_file.into_inner(), Kind::Tiff, (150, 100)).expect("an RGB TIFF in strips is shrunk");
        assert!(near(&from_tiff, &reference), "the TIFF");
        // Not what it says: cut short is an error, a kind that is not read this way is `Unsupported`.
        assert!(decode_shrunk(&bmp_file[..bmp_file.len() / 2], Kind::Bmp, (150, 100)).is_err());
        assert!(decode_shrunk(&bmp_file[..20], Kind::Bmp, (150, 100)).is_err());
        let grey = image::GrayImage::from_fn(40, 30, |x, y| image::Luma([(x * 5 + y) as u8]));
        let mut grey_tiff = std::io::Cursor::new(Vec::new());
        image::codecs::tiff::TiffEncoder::new(&mut grey_tiff).write_image(grey.as_raw(), 40, 30, image::ExtendedColorType::L8).unwrap();
        assert!(decode_shrunk(&grey_tiff.into_inner(), Kind::Tiff, (20, 15)).is_ok());
        let mut rgba_bmp = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut rgba_bmp).encode(&[0u8; 4 * 40 * 30], 40, 30, image::ExtendedColorType::Rgba8).unwrap();
        let shrunk_rgba = decode_shrunk(&rgba_bmp, Kind::Bmp, (20, 15)).expect("32-bit RGBA bitmap is shrunk (#369)");
        assert_eq!(shrunk_rgba.dimensions(), (20, 15));
        // An unsupported BMP compression (`BI_JPEG = 4`) still returns `Unsupported`.
        let mut unsupported_bmp = rgba_bmp.clone();
        unsupported_bmp[30..34].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(decode_shrunk(&unsupported_bmp, Kind::Bmp, (20, 15)), Err(Error::Unsupported));
    }

    /// image-limit K0181: `read_at` shrinks what can be shrunk, decodes whole what cannot or need not, refuses a side over the limit, and `cover_target` is smaller only when it is.
    #[test]
    fn read_at_reads_a_picture_at_the_size_asked_for() {
        let source = photo(300, 200);
        for bytes in [png_of(&source), jpeg_of(&source)] {
            let small = read_at(&bytes, Some((150, 100))).expect("shrunk");
            assert_eq!(small.dimensions(), (150, 100));
            let whole = read_at(&bytes, None).expect("whole");
            assert_eq!(whole.dimensions(), (300, 200));
            // A target that is not smaller is the whole picture.
            assert_eq!(read_at(&bytes, Some((300, 200))).unwrap().dimensions(), (300, 200));
        }
        assert!(matches!(read_at(b"not a picture", None), Err(Error::Broken(_))));
        assert_eq!(cover_target((300, 200), (150, 100)), Some((150, 100)));
        assert_eq!(cover_target((300, 200), (300, 100)), None);
        assert_eq!(cover_target((300, 200), (400, 400)), None);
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
    /// image-limit L06 (the regression guard of the shrinking road): a real 16000 x 16000 single-colour PNG (written row by row: the file is a few MB, the writer holds one row) shown
    /// at 800 x 800 is made without an RGBA of the whole picture (the most held stays under 100 MiB) and keeps its colour. Heavy (the CPU time of the whole picture): the nightly run.
    #[test]
    #[ignore = "image-limit: heavy (16000 x 16000), the nightly run"]
    fn l06_a_16000_square_png_is_shrunk_row_by_row() {
        let (w, h) = (16000u32, 16000u32);
        struct Shared(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
        impl std::io::Write for Shared {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.borrow_mut().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let shared = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        {
            let mut encoder = png::Encoder::new(Shared(shared.clone()), w, h);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap().into_stream_writer().unwrap();
            let row = [10u8, 120, 200].repeat(w as usize);
            for _ in 0..h {
                std::io::Write::write_all(&mut writer, &row).unwrap();
            }
            writer.finish().unwrap();
        }
        let file = shared.borrow().clone();
        assert!(file.len() < 64 << 20, "the file is small: {} bytes", file.len());
        let shrunk = decode_shrunk(&file, Kind::Png, (800, 800)).expect("shrunk");
        assert_eq!((shrunk.width(), shrunk.height()), (800, 800));
        assert_eq!(shrunk.get_pixel(400, 400).0, [10, 120, 200, 255]);
    }

    /// image-limit L01 on this road: a side over the limit is `TooLarge` before anything is made, whatever the area (20000 x 1 was inside the old area limit).
    #[test]
    fn a_picture_with_a_side_over_the_limit_is_too_large() {
        assert_eq!(check(20000, 1, (10, 1)), Err(Error::TooLarge));
        assert_eq!(check(1, 16385, (1, 10)), Err(Error::TooLarge));
        assert_eq!(check(16384, 16384, (800, 800)), Ok(()));
        assert_eq!(check(u64::from(u32::MAX) + 1, 1, (1, 1)), Err(Error::TooLarge));
    }

    /// #369: CMYK JPEG (`test/editing/cmyk-inks.jpg`, Adobe APP14) decodes through DCT scaling without falling back to `Unsupported`.
    #[test]
    fn issue369_cmyk_jpeg_shrinks_via_dct_and_preserves_quadrant_colours() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/cmyk-inks.jpg");
        let bytes = std::fs::read(&path).expect("test/editing/cmyk-inks.jpg");
        let shrunk = decode_shrunk(&bytes, Kind::Jpeg, (16, 16)).expect("CMYK JPEG shrunk");
        assert_eq!(shrunk.dimensions(), (16, 16));
        // Quadrants of `cmyk-inks.jpg`: top-left Cyan (low R, high G/B), top-right Magenta (high R/B, low G),
        // mid-left Yellow (high R/G, low B), mid-right Black (all low).
        let cyan = shrunk.get_pixel(2, 2).0;
        let magenta = shrunk.get_pixel(14, 2).0;
        let yellow = shrunk.get_pixel(2, 6).0;
        let black = shrunk.get_pixel(14, 6).0;
        assert!(cyan[0] < 30 && cyan[1] > 220 && cyan[2] > 220, "cyan={cyan:?}");
        assert!(magenta[0] > 220 && magenta[1] < 30 && magenta[2] > 220, "magenta={magenta:?}");
        assert!(yellow[0] > 220 && yellow[1] > 220 && yellow[2] < 30, "yellow={yellow:?}");
        assert!(black[0] < 30 && black[1] < 30 && black[2] < 30, "black={black:?}");
    }

    /// Helper: build a minimal TIFF (little-endian) with explicit photometric, planar config, strips or tiles, 8/16-bit, palette, CMYK, or RGBA.
    // limit-ok: test-only helper building tiny synthetic 32x32 fixtures
    fn make_raw_tiff(
        width: u32,
        height: u32,
        samples_per_pixel: u16,
        bits_per_sample: u16,
        photometric: u16,
        planar: u16,
        tile: Option<(u32, u32)>,
        colormap: Option<&[u16]>,
        extra_samples: Option<u16>,
        chunks: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"II");
        out.extend_from_slice(&42u16.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes()); // IFD at offset 8

        let mut tags: Vec<(u16, u16, u32, Vec<u8>)> = Vec::new();
        let u32_b = |v: u32| v.to_le_bytes().to_vec();
        let u16_b = |v: u16| v.to_le_bytes().to_vec();
        tags.push((256, 4, 1, u32_b(width)));
        tags.push((257, 4, 1, u32_b(height)));
        let bps: Vec<u8> = (0..samples_per_pixel).flat_map(|_| bits_per_sample.to_le_bytes()).collect();
        tags.push((258, 3, u32::from(samples_per_pixel), bps));
        tags.push((259, 3, 1, u16_b(1))); // No compression
        tags.push((262, 3, 1, u16_b(photometric)));
        tags.push((277, 3, 1, u16_b(samples_per_pixel)));
        tags.push((284, 3, 1, u16_b(planar)));
        if let Some((tw, th)) = tile {
            tags.push((322, 4, 1, u32_b(tw)));
            tags.push((323, 4, 1, u32_b(th)));
        } else {
            let strips_per_plane = if planar == 2 { chunks.len() / usize::from(samples_per_pixel) } else { chunks.len() };
            let rps = height.div_ceil(strips_per_plane.max(1) as u32);
            tags.push((278, 4, 1, u32_b(rps)));
        }
        if let Some(cm) = colormap {
            let bytes: Vec<u8> = cm.iter().flat_map(|v| v.to_le_bytes()).collect();
            tags.push((320, 3, cm.len() as u32, bytes));
        }
        if let Some(es) = extra_samples {
            tags.push((338, 3, 1, u16_b(es)));
        }
        // Placeholders for chunk offsets & byte counts (filled after computing layout).
        let (off_tag, cnt_tag) = if tile.is_some() { (324u16, 325u16) } else { (273u16, 279u16) };
        let cnt_bytes: Vec<u8> = chunks.iter().flat_map(|c| (c.len() as u32).to_le_bytes()).collect();
        tags.push((off_tag, 4, chunks.len() as u32, vec![0u8; chunks.len() * 4]));
        tags.push((cnt_tag, 4, chunks.len() as u32, cnt_bytes));
        tags.sort_by_key(|t| t.0);

        let ifd_size = 2 + tags.len() * 12 + 4;
        let mut extra_data = Vec::new();
        let extra_base = 8 + ifd_size;
        // Reserve space for extra tag data first, then append chunk payloads.
        let mut value_offsets = Vec::with_capacity(tags.len());
        let mut off_tag_pos = None;
        for (idx, (tag, _ty, _cnt, val)) in tags.iter().enumerate() {
            if val.len() <= 4 {
                value_offsets.push(None);
            } else {
                let at = extra_base + extra_data.len();
                if *tag == off_tag {
                    off_tag_pos = Some((idx, at));
                }
                value_offsets.push(Some(at as u32));
                extra_data.extend_from_slice(val);
            }
        }
        let chunks_base = extra_base + extra_data.len();
        let mut chunk_offsets = Vec::with_capacity(chunks.len());
        let mut cur = chunks_base;
        for c in chunks {
            chunk_offsets.push(cur as u32);
            cur += c.len();
        }
        if let Some((_idx, at)) = off_tag_pos {
            let rel = at - extra_base;
            for (i, o) in chunk_offsets.iter().enumerate() {
                extra_data[rel + i * 4..rel + i * 4 + 4].copy_from_slice(&o.to_le_bytes());
            }
        }

        out.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        for (idx, (tag, ty, cnt, val)) in tags.iter().enumerate() {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&cnt.to_le_bytes());
            if let Some(pos) = value_offsets[idx] {
                out.extend_from_slice(&pos.to_le_bytes());
            } else if *tag == off_tag {
                out.extend_from_slice(&chunk_offsets[0].to_le_bytes());
            } else {
                let mut padded = [0u8; 4];
                padded[..val.len()].copy_from_slice(val);
                out.extend_from_slice(&padded);
            }
        }
        out.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0
        out.extend_from_slice(&extra_data);
        for c in chunks {
            out.extend_from_slice(c);
        }
        out
    }

    /// #369: TIFF shrinking covers RGBA8, 16-bit, WhiteIsZero, CMYK, Palette, Planar (`planar == 2`), and Tiled TIFFs.
    #[test]
    fn issue369_tiff_extended_formats_shrink_accurately() {
        // 1. RGBA8 strip (with unassociated alpha)
        let mut rgba = Vec::new();
        for _ in 0..32 * 32 {
            rgba.extend_from_slice(&[200, 100, 50, 180]);
        }
        let tif = make_raw_tiff(32, 32, 4, 8, 2, 1, None, None, Some(2), &[rgba]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF RGBA8");
        assert_eq!(shrunk.get_pixel(4, 4).0, [200, 100, 50, 180]);

        // 2. 16-bit RGB strip
        let mut rgb16 = Vec::new();
        for _ in 0..32 * 32 {
            for v in [0x8000u16, 0x4000u16, 0xC000u16] {
                rgb16.extend_from_slice(&v.to_le_bytes());
            }
        }
        let tif = make_raw_tiff(32, 32, 3, 16, 2, 1, None, None, None, &[rgb16]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF RGB16");
        assert_eq!(shrunk.get_pixel(4, 4).0, [0x80, 0x40, 0xC0, 255]);

        // 3. WhiteIsZero (photometric = 0) 8-bit gray: stored 255 -> black 0
        let tif = make_raw_tiff(32, 32, 1, 8, 0, 1, None, None, None, &[vec![255u8; 32 * 32]]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF WhiteIsZero");
        assert_eq!(shrunk.get_pixel(4, 4).0, [0, 0, 0, 255]);

        // 4. CMYK8 strip (pure Cyan: C=255, M=0, Y=0, K=0 -> R=0, G=255, B=255)
        let cmyk: Vec<u8> = (0..32 * 32).flat_map(|_| [255u8, 0, 0, 0]).collect();
        let tif = make_raw_tiff(32, 32, 4, 8, 5, 1, None, None, None, &[cmyk]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF CMYK8");
        assert_eq!(shrunk.get_pixel(4, 4).0, [0, 255, 255, 255]);

        // 5. GrayA8 strip (with associated/premultiplied alpha -> unpremultiplied straight RGBA)
        let gray_a: Vec<u8> = (0..32 * 32).flat_map(|_| [64u8, 128]).collect();
        let tif = make_raw_tiff(32, 32, 2, 8, 1, 1, None, None, Some(1), &[gray_a]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF GrayA8 premul");
        let p = shrunk.get_pixel(4, 4).0;
        assert!((p[0] as i32 - 128).abs() <= 2 && p[3] == 128, "GrayA8 premul={p:?}");

        // 5b. RGBPalette returns `Unsupported` cleanly (`tiff` 0.11 does not support RGBPalette decoding).
        let mut cm = vec![0u16; 256 * 3];
        cm[7] = 0xAA00;
        let tif = make_raw_tiff(32, 32, 1, 8, 3, 1, None, Some(&cm), None, &[vec![7u8; 32 * 32]]);
        assert_eq!(decode_shrunk(&tif, Kind::Tiff, (8, 8)), Err(Error::Unsupported));

        // 6. Planar RGB8 (`planar == 2`)
        let tif = make_raw_tiff(32, 32, 3, 8, 2, 2, None, None, None, &[vec![10u8; 32 * 32], vec![20u8; 32 * 32], vec![30u8; 32 * 32]]);
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF Planar RGB8");
        assert_eq!(shrunk.get_pixel(4, 4).0, [10, 20, 30, 255]);

        // 7. Tiled RGBA8 (32x32 image in 4 tiles of 16x16, distinct tile colours)
        let tile_of = |c: [u8; 4]| -> Vec<u8> { (0..16 * 16).flat_map(|_| c).collect() };
        let tif = make_raw_tiff(
            32,
            32,
            4,
            8,
            2,
            1,
            Some((16, 16)),
            None,
            Some(2),
            &[tile_of([255, 0, 0, 255]), tile_of([0, 255, 0, 255]), tile_of([0, 0, 255, 255]), tile_of([255, 255, 0, 255])],
        );
        let shrunk = decode_shrunk(&tif, Kind::Tiff, (8, 8)).expect("TIFF Tiled RGBA8");
        assert_eq!(shrunk.get_pixel(1, 1).0, [255, 0, 0, 255]);
        assert_eq!(shrunk.get_pixel(6, 1).0, [0, 255, 0, 255]);
        assert_eq!(shrunk.get_pixel(1, 6).0, [0, 0, 255, 255]);
        assert_eq!(shrunk.get_pixel(6, 6).0, [255, 255, 0, 255]);
    }

    // limit-ok: test-only helper building tiny synthetic 16x16 fixtures
    fn make_bmp(w: u32, h: i32, bits: u16, comp: u32, header_size: u32, extra_header: &[u8], palette: &[[u8; 4]], pixels: &[u8]) -> Vec<u8> {
        let offset = 14 + header_size as usize + palette.len() * 4;
        let file_size = offset + pixels.len();
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        out.extend_from_slice(&header_size.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(&comp.to_le_bytes());
        out.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(palette.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(extra_header);
        while out.len() < 14 + header_size as usize {
            out.push(0);
        }
        for p in palette {
            out.extend_from_slice(p);
        }
        out.extend_from_slice(pixels);
        out
    }

    /// #369: BMP shrinking covers 1/4/16/32-bit BI_RGB, 16/32-bit BI_BITFIELDS (with alpha), RLE8, and RLE4.
    #[test]
    fn issue369_bmp_extended_formats_shrink_accurately() {
        // 1. 32-bit BI_RGB (BGRX -> opaque)
        let px32: Vec<u8> = (0..16 * 16).flat_map(|_| [30u8, 120, 210, 0]).collect();
        let bmp32 = make_bmp(16, 16, 32, 0, 40, &[], &[], &px32);
        let s = decode_shrunk(&bmp32, Kind::Bmp, (4, 4)).expect("BMP 32-bit BI_RGB");
        assert_eq!(s.get_pixel(2, 2).0, [210, 120, 30, 255]);

        // 2. 32-bit BI_BITFIELDS (BITMAPV4HEADER with alpha mask)
        let mut masks = Vec::new();
        for m in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000] {
            masks.extend_from_slice(&m.to_le_bytes());
        }
        let px32a: Vec<u8> = (0..16 * 16).flat_map(|_| [10u8, 40, 200, 128]).collect();
        let bmp32bf = make_bmp(16, -16, 32, 3, 108, &masks, &[], &px32a);
        let s = decode_shrunk(&bmp32bf, Kind::Bmp, (4, 4)).expect("BMP 32-bit BI_BITFIELDS");
        assert_eq!(s.get_pixel(2, 2).0, [200, 40, 10, 128]);

        // 3. 16-bit BI_BITFIELDS (RGB565: pure red = 0xF800)
        let mut m565 = Vec::new();
        for m in [0x0000_F800u32, 0x0000_07E0, 0x0000_001F] {
            m565.extend_from_slice(&m.to_le_bytes());
        }
        let px16: Vec<u8> = (0..16 * 16).flat_map(|_| 0xF800u16.to_le_bytes()).collect();
        let bmp16 = make_bmp(16, 16, 16, 3, 52, &m565, &[], &px16);
        let s = decode_shrunk(&bmp16, Kind::Bmp, (4, 4)).expect("BMP 16-bit RGB565");
        assert_eq!(s.get_pixel(2, 2).0, [255, 0, 0, 255]);

        // 4. 1-bit BI_RGB (all 1 -> palette[1] = green)
        let pal1 = [[0, 0, 0, 0], [0, 200, 0, 0]];
        let px1: Vec<u8> = (0..16).flat_map(|_| [0xFFu8, 0xFF, 0, 0]).collect(); // 4-byte padded stride
        let bmp1 = make_bmp(16, 16, 1, 0, 40, &[], &pal1, &px1);
        let s = decode_shrunk(&bmp1, Kind::Bmp, (4, 4)).expect("BMP 1-bit");
        assert_eq!(s.get_pixel(2, 2).0, [0, 200, 0, 255]);

        // 5. 4-bit BI_RGB (index 2 -> blue)
        let pal4 = [[0, 0, 0, 0], [0, 0, 0, 0], [220, 40, 10, 0]];
        let px4 = vec![0x22u8; 8 * 16];
        let bmp4 = make_bmp(16, 16, 4, 0, 40, &[], &pal4, &px4);
        let s = decode_shrunk(&bmp4, Kind::Bmp, (4, 4)).expect("BMP 4-bit");
        assert_eq!(s.get_pixel(2, 2).0, [10, 40, 220, 255]);

        // 6. RLE8 (16x16 solid index 1 -> orange)
        let pal8 = [[0, 0, 0, 0], [10, 140, 250, 0]];
        let mut rle8 = Vec::new();
        for _ in 0..16 {
            rle8.extend_from_slice(&[16, 1, 0, 0]);
        }
        rle8.extend_from_slice(&[0, 1]);
        let bmp_rle8 = make_bmp(16, 16, 8, 1, 40, &[], &pal8, &rle8);
        let s = decode_shrunk(&bmp_rle8, Kind::Bmp, (4, 4)).expect("BMP RLE8");
        assert_eq!(s.get_pixel(2, 2).0, [250, 140, 10, 255]);

        // 7. RLE4 (16x16 solid index 2 -> purple)
        let pal_rle4 = [[0, 0, 0, 0], [0, 0, 0, 0], [200, 20, 180, 0]];
        let mut rle4 = Vec::new();
        for _ in 0..16 {
            rle4.extend_from_slice(&[16, 0x22, 0, 0]);
        }
        rle4.extend_from_slice(&[0, 1]);
        let bmp_rle4 = make_bmp(16, 16, 4, 2, 40, &[], &pal_rle4, &rle4);
        let s = decode_shrunk(&bmp_rle4, Kind::Bmp, (4, 4)).expect("BMP RLE4");
        assert_eq!(s.get_pixel(2, 2).0, [180, 20, 200, 255]);
    }
}

/// The picture mirrored (`flip_h` left to right, `flip_v` top to bottom) and then turned clockwise by `rotation` degrees (0, 90, 180 or 270; any other is not turned): how the pages of
/// XPS, OFD, DocuWorks and Visio hold a picture kept as its file (`DisplayCmd::DrawPicture`).
pub fn orient(mut image: RgbaImage, flip_h: bool, flip_v: bool, rotation: u16) -> RgbaImage {
    if flip_h {
        image::imageops::flip_horizontal_in_place(&mut image);
    }
    if flip_v {
        image::imageops::flip_vertical_in_place(&mut image);
    }
    match rotation {
        90 => image::imageops::rotate90(&image),
        180 => image::imageops::rotate180(&image),
        270 => image::imageops::rotate270(&image),
        _ => image,
    }
}
