// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one place where the pictures of a document's body are drawn (#323, `tasks/doc/test-design/issue-323-grey-frames.md` T1-T5): every format (docx, xlsx, pptx and the ones read
//! into them, the fixed layout viewer's PDF, XPS, OFD, XDW and Visio, Markdown, jtd, hwp) asks this module for its pictures' elements (`img`) and paints (`paint`, `paint_soft`),
//! and not GPUI. Each picture asked for in a frame is admitted (`picture_cache::admit`) in the order it is asked for, while the pictures of the frame fit the limit of the graphics
//! memory; one that does not fit is drawn as the grey box with "out of memory" in it (the fork's `RenderImage::new_placeholder`, drawn by `Window::paint_image` and its variants), as
//! the fixed layout viewer has always done. The formats know nothing of how: they hand over the picture and the place.
//!
//! What is not a body picture (an icon, a colour editor's swatch, a character of the browser's vertical text) is drawn by its own code and says so with a
//! `// body-picture-ok: <reason>` comment (`tests/body_picture_rule.rs` reads the sources for it).
use std::sync::Arc;
use std::sync::Mutex;

use gpui_kit::{AnyElement, App, Bounds, ColorTransform, Corners, Img, ImageSource, Pixels, RenderImage, ShapeOutline, Window};

use crate::picture_cache::{self, Picture};

/// What the pictures asked for in the frame that is being built came to (K3 of the test design).
#[derive(Clone, Debug, Default)]
pub struct FrameStats {
    /// The frame (`picture_cache::frame`).
    pub frame: u64,
    /// Pictures asked for in the frame (an element or a paint each; the same picture twice is two).
    pub asked: usize,
    /// Of them, drawn as the pictures they are.
    pub drawn: usize,
    /// Of them, drawn as the grey box.
    pub grey: usize,
    /// The bytes of the graphics memory the pictures admitted so far in the frame take (the same picture asked for twice counts once).
    pub bytes: usize,
    /// The places painted as the grey box (`paint`, `paint_soft`), in the order painted: left, top, width, height in pixels.
    pub grey_boxes: Vec<[f32; 4]>,
    /// The pictures in the frame that are the grey with no words (`reading`: the picture was let go of, or is not made yet): not counted in `asked`, and none of them when the pictures are all made (T57).
    pub reading: usize,
}

static STATS: Mutex<FrameStats> = Mutex::new(FrameStats { frame: 0, asked: 0, drawn: 0, grey: 0, bytes: 0, grey_boxes: Vec::new(), reading: 0 });

/// A picture drawn as the grey with no words (`reading`).
fn note_reading() {
    let frame = picture_cache::frame();
    let mut stats = STATS.lock().unwrap_or_else(|e| e.into_inner());
    if stats.frame != frame {
        *stats = FrameStats { frame, ..Default::default() };
    }
    stats.reading += 1;
}

fn note(grey: bool, place: Option<Bounds<Pixels>>, bytes: usize) {
    let frame = picture_cache::frame();
    let mut stats = STATS.lock().unwrap_or_else(|e| e.into_inner());
    if stats.frame != frame {
        *stats = FrameStats { frame, ..Default::default() };
    }
    stats.asked += 1;
    if grey {
        stats.grey += 1;
        if let Some(b) = place {
            stats.grey_boxes.push([f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)]);
        }
    } else {
        stats.drawn += 1;
        let _ = bytes;
        stats.bytes = picture_cache::admitted_bytes();
    }
}

/// Forgets what the frames so far asked for: what `frame_stats` gives is then of the frames from now on (a test that opens another document says so, so that the last frame of the one
/// before, which asked for pictures, is not taken for this one's).
pub fn reset_stats() {
    *STATS.lock().unwrap_or_else(|e| e.into_inner()) = FrameStats::default();
}

/// What the pictures of the last frame that asked for any came to.
pub fn frame_stats() -> FrameStats {
    STATS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

ibis_tls::thread_local! {
    /// The pictures asked for now are a thumbnail's (`thumbnails`): they are admitted after the body's.
    static THUMBNAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The bytes the body's pictures took in the frame before and in the frame now: (frame now, before, now).
static BODY: Mutex<(u64, usize, usize)> = Mutex::new((0, 0, 0));

/// Builds what `f` makes (the thumbnails of a presentation's slides, the pages of a document in a list) as the thumbnails of the window: their pictures count against the same limit, but
/// the body comes first: they leave the room the body's pictures took in the frame before, so that a body picture that comes after them in the tree is not the one left grey.
pub fn thumbnails<R>(f: impl FnOnce() -> R) -> R {
    let before = THUMBNAILS.with(|t| t.replace(true));
    let result = f();
    THUMBNAILS.with(|t| t.set(before));
    result
}

/// An element that is the thumbnails of the window (`thumbnails`) when it is laid out, prepared and painted, as well as when it was built: the pictures that are asked for as it is painted (a picture
/// turned, cut or soft at its edge is painted by a canvas, after the whole tree is built) are the thumbnails' too.
pub struct Thumbnails(AnyElement);

impl Thumbnails {
    pub fn new(element: impl gpui_kit::IntoElement) -> Self {
        Thumbnails(element.into_any_element())
    }
}

impl gpui_kit::IntoElement for Thumbnails {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui_kit::Element for Thumbnails {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _id: Option<&gpui_kit::GlobalElementId>, _inspector_id: Option<&gpui_kit::InspectorElementId>, window: &mut Window, cx: &mut App) -> (gpui_kit::LayoutId, ()) {
        (thumbnails(|| self.0.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _id: Option<&gpui_kit::GlobalElementId>, _inspector_id: Option<&gpui_kit::InspectorElementId>, _bounds: Bounds<Pixels>, _state: &mut (), window: &mut Window, cx: &mut App) {
        thumbnails(|| self.0.prepaint(window, cx));
    }

    fn paint(&mut self, _id: Option<&gpui_kit::GlobalElementId>, _inspector_id: Option<&gpui_kit::InspectorElementId>, _bounds: Bounds<Pixels>, _state: &mut (), _prepaint: &mut (), window: &mut Window, cx: &mut App) {
        thumbnails(|| self.0.paint(window, cx));
    }
}

/// The room the body's pictures are still to take in this frame, by what they took in the frame before.
fn body_reserve() -> usize {
    let frame = picture_cache::frame();
    let mut body = BODY.lock().unwrap_or_else(|e| e.into_inner());
    if body.0 != frame {
        // (A frame in which the body asked for no picture, one still being made, leaves what the last that did.)
        *body = (frame, if body.2 > 0 { body.2 } else { body.1 }, 0);
    }
    body.1.saturating_sub(body.2)
}

fn body_took(bytes: usize) {
    let mut body = BODY.lock().unwrap_or_else(|e| e.into_inner());
    body.2 += bytes;
}

/// The picture to draw in the place of `image`: itself when the frame has room for it after the pictures asked for before, otherwise the grey box. A grey box (or the one pixel
/// that stands for a picture being read again) is drawn as it is, and costs nothing.
fn admit(image: Arc<RenderImage>, place: Option<Bounds<Pixels>>) -> Arc<RenderImage> {
    if Arc::ptr_eq(&image, &empty()) {
        return image;
    }
    if let Some(label) = image.placeholder_label() {
        // The grey box with a label is a picture that did not fit; the one without is a picture that is being read again (`reading`), which nothing counts.
        if !label.is_empty() {
            note(true, place, 0);
        } else {
            note_reading();
        }
        return image;
    }
    let key = Arc::as_ptr(&image) as usize as u64;
    let need = image.picture_bytes();
    let thumbnail = THUMBNAILS.with(|t| t.get());
    let reserve = body_reserve();
    if !thumbnail {
        // What the body asks for counts whether it fits or not, so that the thumbnails leave the room for one that did not.
        body_took(need);
    }
    if picture_cache::admit_leaving(key, need, if thumbnail { reserve } else { 0 }) {
        note(false, place, need);
        image
    } else {
        note(true, place, 0);
        picture_cache::grey_picture()
    }
}

/// What the pixels of a picture of a file take in the graphics memory (width x height x 4), from the header; `None` when the format has no header to read here (SVG).
fn decoded_bytes(file: &gpui_kit::Image) -> Option<usize> {
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&file.bytes[..])).with_guessed_format().ok()?.into_dimensions().ok()?;
    (width as usize).checked_mul(height as usize)?.checked_mul(4)
}

/// `admit` for a picture that is not decoded here: by its key and the bytes it will take.
fn admit_bytes(key: u64, need: usize) -> bool {
    let thumbnail = THUMBNAILS.with(|t| t.get());
    let reserve = body_reserve();
    if !thumbnail {
        body_took(need);
    }
    let fits = picture_cache::admit_leaving(key, need, if thumbnail { reserve } else { 0 });
    note(!fits, None, need);
    fits
}

/// The grey box drawn for a picture that was let go of and is being read again (no label, one pixel stretched to the picture's place; the same grey as the box of one that does not fit).
pub fn reading() -> Arc<RenderImage> {
    static READING: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
    // picture-source-ok: one grey box for every picture being read again, never in a picture cache (it is never dropped).
    READING.get_or_init(|| Arc::new(RenderImage::new_placeholder(String::new().into()))).clone()
}

/// A 1x1 transparent picture used to keep an unallowed progressive-step picture invisible until its step arrives (never counted against graphics memory).
pub fn empty() -> Arc<RenderImage> {
    static EMPTY: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
    EMPTY
        .get_or_init(|| {
            let buffer = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
            // picture-source-ok: one 1x1 transparent pixel shared across progressive steps, never dropped.
            // decode-ok: static 1x1 transparent placeholder, not a document picture decode.
            Arc::new(RenderImage::new([image::Frame::new(buffer)]))
        })
        .clone()
}

/// A picture of the body that is already decoded, as GPUI's source of an image.
pub fn render(image: Arc<RenderImage>) -> ImageSource {
    ImageSource::Render(image)
}

/// A picture of the body that GPUI is to decode itself (it is counted by its bytes, as every picture asked for is).
pub fn file(image: Arc<gpui_kit::Image>) -> ImageSource {
    ImageSource::Image(image)
}

ibis_tls::thread_local! {
    /// The pictures built now are a worksheet's: asked for as they are painted, and only the ones in view (`seen_only`).
    static SEEN_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// True while probing picture readiness without drawing a frame: skips memory admission and frame stats.
    static PROBING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Held while probing which pictures a page requires without mutating frame admission stats.
pub fn probing() -> Probing {
    Probing(PROBING.with(|p| p.replace(true)))
}

/// Guard returned by [`probing`].
pub struct Probing(bool);

impl Drop for Probing {
    fn drop(&mut self) {
        PROBING.with(|p| p.set(self.0));
    }
}

/// Held while the elements of a worksheet's pictures are built (#323 (b)): a sheet builds every picture it has at once and paints only the ones that scroll into view, so a picture
/// is admitted when it is painted and only if some of it is in the window's content mask (what is out of view is not the frame's, and the room it took goes to the ones that came
/// into view; a picture that does not fit is the grey box as before). The other formats build what they draw, and ask when they build.
pub fn seen_only(on: bool) -> SeenOnly {
    SeenOnly(SEEN_ONLY.with(|s| s.replace(on)))
}

/// Held while a worksheet's pictures are built (`seen_only`).
pub struct SeenOnly(bool);

impl Drop for SeenOnly {
    fn drop(&mut self) {
        SEEN_ONLY.with(|s| s.set(self.0));
    }
}

/// The element that shows a picture of the body (GPUI's `img`), as the grey box when the frame has no room for it.
pub fn img(source: impl Into<ImageSource>) -> Img {
    if PROBING.with(|p| p.get()) {
        return gpui_kit::img(source.into());
    }
    if SEEN_ONLY.with(|s| s.get()) {
        // Admitted as it is painted, by the part of it in view (the fork's `Img::filter_at_paint`, which does not paint what is wholly out of view).
        return gpui_kit::img(source.into()).filter_at_paint(|image, seen| admit(image, Some(seen)));
    }
    let source = match source.into() {
        ImageSource::Render(image) => ImageSource::Render(admit(image, None)),
        // A picture GPUI decodes itself (a GIF's first frame, an SVG that could not be rasterized here): it is counted by the pixels it will have, from its header, as every picture
        // asked for is; one that does not fit is the grey box. One whose size cannot be read is drawn as it is.
        // A picture with a side over the app's one limit is the grey box, whatever its bytes would take (`image_limit`).
        // K0298: stays: GPUI decodes these whole (a GIF's frames, an SVG); a PNG or a JPEG over the limit comes here made by the preload, read shrunk (`ImageSource::Render`).
        ImageSource::Image(file) if !ibis_formats::image_limit::bytes_within(&file.bytes) => {
            note(true, None, 0);
            ImageSource::Render(picture_cache::grey_picture())
        }
        ImageSource::Image(file) => match decoded_bytes(&file) {
            Some(need) if !admit_bytes(Arc::as_ptr(&file) as *const u8 as usize as u64, need) => ImageSource::Render(picture_cache::grey_picture()),
            _ => {
                note(false, None, 0);
                ImageSource::Image(file)
            }
        },
        other => {
            note(false, None, 0);
            other
        }
    };
    gpui_kit::img(source)
}

/// Paints a picture of the body (GPUI's `Window::paint_image`), as the grey box when the frame has no room for it.
pub fn paint(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    image_bounds: Bounds<Pixels>,
    corner_radii: Corners<Pixels>,
    image: Arc<RenderImage>,
    frame_index: usize,
    grayscale: bool,
) -> gpui_kit::Result<()> {
    let visible = bounds.intersect(&image_bounds);
    window.paint_image(bounds, image_bounds, corner_radii, admit(image, Some(visible)), frame_index, grayscale)
}

/// The picture of an image, `reduction` times smaller in each direction (1: as it is): each pixel of a smaller picture is the average of the `reduction` x
/// `reduction` pixels it covers (premultiplied by alpha, so a clear edge does not bleed its colour), so a page drawn small holds a picture of the size it is
/// drawn at and the sampler does not skip lines of the scan.
// limit-ok: `rgba` must be width * height * 4 bytes (checked above), and the output is no larger
pub fn picture_from_rgba(width: u32, height: u32, rgba: &[u8], reduction: u32) -> Option<Arc<RenderImage>> {
    // checked_mul: a width and height from a file whose product overflows `usize` are not the length of `rgba` (GitHub issues #350, #351).
    if width == 0 || height == 0 || (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return None;
    }
    let by = reduction.max(1) as usize;
    let (out_w, out_h) = ((width as usize / by).max(1), (height as usize / by).max(1));
    let mut bgra = Vec::with_capacity(out_w * out_h * 4);
    if by == 1 {
        for px_rgba in rgba.chunks_exact(4) {
            bgra.extend_from_slice(&[px_rgba[2], px_rgba[1], px_rgba[0], px_rgba[3]]);
        }
    } else {
        for oy in 0..out_h {
            for ox in 0..out_w {
                let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
                for y in oy * by..((oy + 1) * by).min(height as usize) {
                    for x in ox * by..((ox + 1) * by).min(width as usize) {
                        let at = (y * width as usize + x) * 4;
                        let alpha = u32::from(rgba[at + 3]);
                        r += u32::from(rgba[at]) * alpha;
                        g += u32::from(rgba[at + 1]) * alpha;
                        b += u32::from(rgba[at + 2]) * alpha;
                        a += alpha;
                        n += 1;
                    }
                }
                let (a_out, divide) = (a / n.max(1), a.max(1));
                bgra.extend_from_slice(&[(b / divide) as u8, (g / divide) as u8, (r / divide) as u8, a_out as u8]);
            }
        }
    }
    let buffer = image::RgbaImage::from_raw(out_w as u32, out_h as u32, bgra)?;
    // picture-source-ok: the picture is made for a viewer's cache, which keeps it in the shared picture cache.
    // decode-ok: the one place that makes a picture of the body from decoded pixels (a reader's bitmap, at the size the page shows it).
    Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
}


/// Paints a picture of the body with an outline, a soft edge, a turn, a mirror and a colour change (GPUI's `Window::paint_image_soft`), as the grey box when the frame has no room
/// for it.
#[allow(clippy::too_many_arguments)]
pub fn paint_soft(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    image_bounds: Bounds<Pixels>,
    corner_radii: Corners<Pixels>,
    elliptical: bool,
    outline: Option<&ShapeOutline>,
    soft_edge: Option<(Pixels, Pixels)>,
    image: Arc<RenderImage>,
    frame_index: usize,
    grayscale: bool,
    rotation: f32,
    flip_h: bool,
    flip_v: bool,
    color: ColorTransform,
) -> gpui_kit::Result<()> {
    let visible = bounds.intersect(&image_bounds);
    window.paint_image_soft(bounds, image_bounds, corner_radii, elliptical, outline, soft_edge, admit(image, Some(visible)), frame_index, grayscale, rotation, flip_h, flip_v, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose width and height multiply past `usize` is refused, not wrapped into a small size (GitHub issues #350, #351).
    #[test]
    fn a_picture_of_a_size_that_overflows_is_refused() {
        assert!(picture_from_rgba(u32::MAX, u32::MAX, &[0; 16], 1).is_none());
        assert!(picture_from_rgba(u32::MAX, 4, &[0; 16], 1).is_none());
        assert!(picture_from_rgba(2, 2, &[0; 16], 1).is_some());
    }

    /// #323 T3: a picture GPUI is left to decode is counted by the pixels it will have, from its header (a GIF as well as a PNG); an SVG has none to read.
    /// #323 T75: the grey with no words of a picture being read again is one picture for all of them (not made for each), has no label, and costs the graphics memory nothing.
    #[test]
    fn the_grey_of_a_picture_being_read_again_is_one_wordless_picture_that_costs_nothing() {
        let (a, b) = (reading(), reading());
        assert!(Arc::ptr_eq(&a, &b), "one picture for every picture being read again");
        assert_eq!(a.placeholder_label().map(|l| l.is_empty()), Some(true), "it is a placeholder with no words");
        let before = picture_cache::admitted_bytes();
        let shown = admit(a.clone(), None);
        assert!(Arc::ptr_eq(&shown, &a), "it is drawn as it is");
        assert_eq!(picture_cache::admitted_bytes(), before, "and is counted nowhere");
    }

    #[test]
    fn a_picture_left_to_gpui_is_counted_by_its_header() {
        let png = {
            let image = image::RgbaImage::from_pixel(30, 20, image::Rgba([1, 2, 3, 255]));
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(image).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let file = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png);
        assert_eq!(decoded_bytes(&file), Some(30 * 20 * 4));
        let svg = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Svg, b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec());
        assert_eq!(decoded_bytes(&svg), None);
    }
}
