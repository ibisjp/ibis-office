// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Decoding a document's pictures and embedded fonts on other threads, from
//! the moment the file is parsed, so the window opens while they decode and
//! the first slide shows as soon as its own pictures are ready.
//!
//! Pictures are decoded in the order they are first seen: the first slide's
//! first, then the next slide's, and so on, as PowerPoint fills its slide
//! list. `prioritize` puts a slide's pictures ahead when it is shown.
//! Drawing uses a picture once it is decoded (`Preload::decoded`), and a
//! thumbnail waits for all of its slide's pictures (`Preload::slide_ready`).
//! The editor redraws as they come (`Preload::generation`).
//!
//! In the browser, which has no threads here, nothing is decoded ahead:
//! pictures are left to GPUI's image loading, fonts decoded when asked for.
// The browser uses only part of this.
#![cfg_attr(target_family = "wasm", allow(dead_code))]

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use gpui_kit::{Image, ImageFormat, RenderImage};
use ibis_doc_model::{EmbeddedFont, Fill, Media, MediaFormat, MediaId, Presentation, Shape, ShapeKind, Slide, TextBody};

use crate::picture_svg::Encoding;

/// A picture made from a media part: GPUI's image, and its encoded data
/// when it can be wrapped in SVG (to rotate, cut or recolour it).
pub(crate) type Prepared = (Arc<Image>, Option<(Encoding, Arc<[u8]>)>);

/// An embedded font decoded to TrueType: its family and data, or `None`
/// when it could not be decoded.
pub(crate) type DecodedFont = Option<(String, Vec<u8>)>;

enum Picture {
    Queued,
    Decoding,
    /// Decoded: the picture is in `State::done` (the shared picture cache), or was dropped from it to make room and is decoded again when asked for.
    Done,
    /// Could not be decoded here; left to GPUI's own loading.
    Failed,
    /// Not decoded ahead: the decoded pixels of the pictures before it had spent the budget (`pixel_budget`). It is decoded when it is asked for (`decoded`, `prioritize`) and its
    /// pixels go once it is drawn (#323 C05).
    Deferred,
}

/// A picture made of an SVG (a rotated, cut or recoloured picture) on a thread of its own: the first draw of a big one takes most of a second (measured: 0.74 s for a
/// rotated picture of 4000 x 3000 pixels), which must not stop the frame (#323).
enum SvgJob {
    Running,
    Done(Arc<RenderImage>),
    Failed,
}

/// What `Preload::svg_raster` gives.
pub(crate) enum SvgRaster {
    /// The picture, made; the caller keeps it (in the shared picture cache).
    Ready(Arc<RenderImage>),
    /// Being made: draw a grey box for now; the editor draws again when it is done (`generation`).
    Pending,
    /// Could not be made.
    Failed,
    /// Not made here (the browser has no threads): left to GPUI.
    Unavailable,
}

enum FontSlot {
    Pending,
    Ready(DecodedFont),
    Taken,
}

#[derive(Default)]
struct State {
    /// Media parts not yet taken to be prepared, by index.
    next_prepare: usize,
    /// Media parts prepared (or found unusable) so far.
    prepared_count: usize,
    prepared: HashMap<MediaId, Prepared>,
    /// Pictures to decode, the next first.
    queue: VecDeque<MediaId>,
    pictures: HashMap<MediaId, Picture>,
    /// The decoded pictures (releasable ones: their pixels leave the CPU once they are in the atlas), in the shared picture cache: counted in its one total, dropped
    /// from over its limit when no frame uses them and nothing on the screen holds them, taken out of the atlas, and decoded again from the compressed bytes when
    /// asked for (#323: the still pictures of every document).
    done: crate::picture_cache::PictureCache<MediaId, Arc<RenderImage>>,
    /// The pictures dropped from `done` that are being decoded again: what is drawn for them meanwhile is a grey box (`Resources::picture`), not nothing.
    reloading: std::collections::HashSet<MediaId>,
    /// The pictures asked for (shown, dropped and drawn again): decoded whatever the pixels held (`pixel_budget`).
    demanded: std::collections::HashSet<MediaId>,
    /// How big each picture is drawn, the most the draws asked for, in device pixels (`Preload::note_shown`, #323 (a)).
    shown: HashMap<MediaId, (u32, u32)>,
    /// The size each JPEG or PNG is stored at (read from its header the first time it is asked for); `None` for another kind.
    natural: HashMap<MediaId, Option<(u32, u32)>>,
    /// The pictures that are over the limit and shown smaller than they are held: made again at the size they are shown at, by one thread at a time (`shrinking`).
    shrink_queue: Vec<MediaId>,
    shrinking: bool,
    /// The pictures made of SVGs on their own threads, by the id of the SVG's bytes.
    svg_jobs: HashMap<u64, SvgJob>,
    /// The browser's own resizing (`browser_shrink`) could not make these: they are decoded here, as before.
    #[cfg(target_family = "wasm")]
    shrink_failed: std::collections::HashSet<MediaId>,
    /// What counts as the pixels held when a picture is decoded ahead (tests: the pictures of this preload only, `held_pixels`).
    #[cfg(test)]
    meter: Option<fn(&State) -> usize>,
    /// Embedded fonts by the address of their data.
    fonts: HashMap<usize, FontSlot>,
    /// Fonts whose data is the same as another's, to the other's address.
    aliases: HashMap<usize, usize>,
}

pub(crate) struct Shared {
    media: Vec<Media>,
    state: Mutex<State>,
    changed: Condvar,
    /// Counts decoded pictures, for the editor to redraw when it moves.
    generation: AtomicU64,
}

/// The pictures and fonts of one presentation, decoding.
#[derive(Clone)]
pub struct Preload {
    shared: Arc<Shared>,
    /// Whether pictures are decoded here (not in the browser).
    threaded: bool,
    /// In the browser: whether the pictures are decoded when they are asked for and kept in the shared picture cache (`decoded_here`). Not for a workbook: its sheet builds all of its
    /// pictures at once (in view or not) and is not built again as it scrolls, so what the cache holds is not what is in view, and the browser lost its graphics context when it
    /// was tried (#323 (b), X102: 100 pictures of 4096 x 3072); its pictures stay with GPUI's own loading, as before.
    cache_in_browser: bool,
}

/// The preload started for the document just read, waiting for its
/// `Resources`.
static NEXT: Mutex<Option<(Vec<usize>, Preload)>> = Mutex::new(None);

/// The addresses of a presentation's media data, which identify it.
fn key(presentation: &Presentation) -> Vec<usize> {
    presentation.media.iter().map(|m| Arc::as_ptr(&m.data) as *const u8 as usize).collect()
}

fn font_key(font: &EmbeddedFont) -> usize {
    Arc::as_ptr(&font.data) as *const u8 as usize
}

impl Preload {
    /// Start decoding `presentation`'s pictures and fonts, for the
    /// `Resources` made for it next (`Preload::for_presentation`).
    pub fn start_for_next(presentation: &Presentation) {
        let preload = Self::start(presentation);
        *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some((key(presentation), preload));
    }

    /// The preload started for `presentation`, or a new one.
    pub(crate) fn for_presentation(presentation: &Presentation) -> Self {
        let mut next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        if next.as_ref().is_some_and(|(k, _)| *k == key(presentation)) {
            return next.take().expect("just checked").1;
        }
        drop(next);
        Self::start(presentation)
    }

    fn start(presentation: &Presentation) -> Self {
        Self::start_with(presentation, cfg!(not(target_family = "wasm")))
    }

    /// `start`, with whether the pictures are decoded on threads of their own (not in the browser) given: the tests make the browser's preload on the machine they run on.
    fn start_with(presentation: &Presentation, threaded: bool) -> Self {
        trace("start: a new preload");
        #[allow(unused_mut)]
        let mut first = State::default();
        #[cfg(test)]
        {
            first.meter = *TEST_METER.lock().unwrap_or_else(|e| e.into_inner());
        }
        let shared = Arc::new(Shared {
            media: presentation.media.clone(),
            state: Mutex::new(first),
            changed: Condvar::new(),
            generation: AtomicU64::new(0),
        });
        let cache_in_browser = !presentation.slides.iter().any(|slide| slide.shapes.iter().any(|shape| matches!(shape.kind, ShapeKind::Sheet(_))));
        let preload = Self { shared, threaded, cache_in_browser };
        if !threaded {
            // Prepared at once; decoded as drawn, at the size shown (the hints of the model first, then what the draws ask for: `note_shown`).
            let mut state = preload.lock();
            for (media, hint) in shown_hints(presentation) {
                let entry = state.shown.entry(media).or_insert((0, 0));
                *entry = (entry.0.max(hint.0), entry.1.max(hint.1));
            }
            for media in &preload.shared.media {
                if let Some(prepared) = prepare(media) {
                    state.prepared.insert(media.id, prepared);
                }
            }
            state.next_prepare = preload.shared.media.len();
            state.prepared_count = preload.shared.media.len();
            drop(state);
            return preload;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let mut state = preload.lock();
            // The pictures in the order the slides show them, then the rest.
            let mut order = Vec::new();
            for slide in &presentation.slides {
                slide_media(slide, &mut order);
            }
            order.extend(presentation.media.iter().map(|m| m.id));
            // How big each picture is drawn at 100 % zoom, in device pixels (the retina factor `picture_at_size` counts on): a picture is decoded at that size, not at its own, the first
            // time (#323 (a)); a draw that asks for more (a zoom) decodes it again bigger (`note_shown`). One place for every format: the slides' pictures (pptx, and the pictures of a
            // sheet), the document's pictures (docx and the formats read into its model).
            for (media, hint) in shown_hints(presentation) {
                let entry = state.shown.entry(media).or_insert((0, 0));
                *entry = (entry.0.max(hint.0), entry.1.max(hint.1));
            }
            for id in order {
                if let std::collections::hash_map::Entry::Vacant(e) = state.pictures.entry(id) {
                    e.insert(Picture::Queued);
                    state.queue.push_back(id);
                }
            }
            // Each font on a thread of its own: the large ones take longest.
            // A font stored twice (for two styles) is decoded once.
            let mut seen: Vec<&EmbeddedFont> = Vec::new();
            for font in &presentation.fonts {
                let k = font_key(font);
                if state.fonts.contains_key(&k) {
                    continue;
                }
                if let Some(first) = seen.iter().find(|f| f.data == font.data) {
                    state.aliases.insert(k, font_key(first));
                    continue;
                }
                seen.push(font);
                state.fonts.insert(k, FontSlot::Pending);
                let (shared, data) = (preload.shared.clone(), font.data.clone());
                std::thread::spawn(move || {
                    // The window waits for the fonts: ahead of the pictures.
                    set_priority(Priority::Interactive);
                    let decoded = decode_font(&data);
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.fonts.insert(k, FontSlot::Ready(decoded));
                    shared.changed.notify_all();
                });
            }
            // Cores left by the main thread and the fonts decoding.
            let fonts = state.fonts.len();
            drop(state);
            let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
            let workers = cores.saturating_sub(1 + fonts).clamp(2, 8);
            for _ in 0..workers {
                let shared = preload.shared.clone();
                std::thread::spawn(move || {
                    set_priority(Priority::Initiated);
                    work(&shared)
                });
            }
        }
        preload
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The pictures made from the media so far, without waiting.
    pub(crate) fn prepared_now(&self) -> HashMap<MediaId, Prepared> {
        self.lock().prepared.clone()
    }

    /// Prepare a single media item on demand if not already prepared.
    pub(crate) fn prepared_one(&self, id: MediaId) -> Option<Prepared> {
        {
            let state = self.lock();
            if let Some(prepared) = state.prepared.get(&id) {
                return Some(prepared.clone());
            }
            if matches!(state.pictures.get(&id), Some(Picture::Failed)) {
                return None;
            }
        }
        let media = self.shared.media.iter().find(|m| m.id == id)?.clone();
        let prepared = prepare(&media);
        let mut state = self.lock();
        if let Some(p) = state.prepared.get(&id) {
            return Some(p.clone());
        }
        match &prepared {
            Some(p) => {
                state.prepared.insert(id, p.clone());
                state.prepared_count += 1;
            }
            None => {
                state.pictures.insert(id, Picture::Failed);
                state.prepared_count += 1;
            }
        }
        self.shared.changed.notify_all();
        prepared
    }

    /// Whether `id` refers to a media format that can be drawn as an image.
    pub(crate) fn is_image_supported(&self, id: MediaId) -> bool {
        self.shared.media.iter().find(|m| m.id == id).is_some_and(|m| image_format(m.format).is_some() || matches!(m.format, MediaFormat::Emf | MediaFormat::Wmf))
    }

    /// The pictures made from the media, waiting until all are.
    #[allow(dead_code)]
    pub fn prepared(&self) -> HashMap<MediaId, Prepared> {
        let mut state = self.lock();
        while state.prepared_count < self.shared.media.len() {
            state = self.shared.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.prepared.clone()
    }

    /// `font` decoded, waiting for it if it is still decoding.
    pub fn font(&self, font: &EmbeddedFont) -> DecodedFont {
        let mut state = self.lock();
        let k = font_key(font);
        let k = state.aliases.get(&k).copied().unwrap_or(k);
        loop {
            match state.fonts.get(&k) {
                Some(FontSlot::Pending) => state = self.shared.changed.wait(state).unwrap_or_else(|e| e.into_inner()),
                Some(FontSlot::Ready(_)) => {
                    // Taken once: the same data is registered once
                    // (`Fonts::add_embedded` finds it by its hash after).
                    let Some(FontSlot::Ready(decoded)) = state.fonts.insert(k, FontSlot::Taken) else { unreachable!() };
                    return decoded;
                }
                Some(FontSlot::Taken) | None => {
                    drop(state);
                    return decode_font(&font.data);
                }
            }
        }
    }

    /// The picture of `media`, decoded: `Ok(None)` while it is still
    /// decoding, `Err(())` when it is left to GPUI (not decoded here).
    pub fn decoded(&self, media: MediaId) -> Result<Option<Arc<RenderImage>>, ()> {
        if !self.threaded {
            return if self.cache_in_browser { self.decoded_here(media) } else { Err(()) };
        }
        let mut state = self.lock();
        let State { pictures, done, queue, reloading, demanded, .. } = &mut *state;
        match pictures.get(&media) {
            Some(Picture::Done) => match {
                // What the pictures of all the caches hold is over the limit: what no frame uses and nothing holds goes before this one is looked up.
                done.trim_to_limit();
                // (A picture that does not fit what the frame has room for is the grey box where it is drawn, `ibis_office_base::body_picture`: it is looked up, so marked used, all the same.)
                done.get(&media)
            } {
                Some(image) => Ok(Some(image.clone())),
                None => {
                    // Dropped to make room: decoded again (the compressed bytes are the model's), and the draw that asked for it comes again when it is.
                    pictures.insert(media, Picture::Queued);
                    reloading.insert(media);
                    demanded.insert(media);
                    queue.push_front(media);
                    trace("decoded: a picture dropped from the cache is queued again");
                    self.shared.changed.notify_all();
                    // The workers of the first pass are gone when the queue was empty: one more takes this picture.
                    self.spawn_worker();
                    Ok(None)
                }
            },
            Some(Picture::Queued | Picture::Decoding) => Ok(None),
            Some(Picture::Deferred) => {
                // Asked for: decoded now (the draw that asked comes again when it is).
                pictures.insert(media, Picture::Queued);
                demanded.insert(media);
                queue.push_front(media);
                trace("decoded: a deferred picture is asked for");
                self.shared.changed.notify_all();
                self.spawn_worker();
                Ok(None)
            }
            Some(Picture::Failed) | None => Err(()),
        }
    }

    /// The browser has no threads: the picture is decoded here, when it is asked for (what GPUI's own loading did when it drew it, with the pictures of the document in no cache),
    /// and is kept in the shared picture cache like the pictures the threads decode: counted in its one total, dropped from over its limit when no frame uses it and nothing holds it,
    /// handed back for the window's atlas to let go of (`take_dropped`), and decoded again from the compressed bytes when it is asked for again (#323 (b): X102, 100 pictures of
    /// 4096 x 3072 in a docx or an xlsx took 3.7 GB of the browser's graphics memory with no cache to bound it). `Err` when it cannot be decoded, which is left to GPUI as before.
    fn decoded_here(&self, media: MediaId) -> Result<Option<Arc<RenderImage>>, ()> {
        {
            let mut state = self.lock();
            if matches!(state.pictures.get(&media), Some(Picture::Failed)) {
                return Err(());
            }
            // The browser is making it (`browser_shrink`): the draw comes again when it is made.
            if matches!(state.pictures.get(&media), Some(Picture::Decoding)) {
                return Ok(None);
            }
            // What the pictures of all the caches hold is over the limit: what no frame uses and nothing holds goes before this one is looked up.
            state.done.trim_to_limit();
            if let Some(image) = state.done.get(&media) {
                return Ok(Some(image.clone()));
            }
            // Over the limit still after what no frame uses went:
            if crate::picture_cache::total_bytes() > crate::picture_cache::limit() {
                // What the frame before held and this one does not ask for goes (`trim_stale`).
                state.done.trim_stale();
            }
            if crate::picture_cache::total_bytes() > crate::picture_cache::limit() {
                // Still over the limit: what is held is this frame's (a sheet builds all of its pictures at once, in view or not: the elements are built once and only painted as it scrolls,
                // so what is in view is not known here). This one is not decoded and not kept; it is left to GPUI (`Err`), which decodes it when it is painted, as the browser did
                // before, so that the cache holds at most its limit and one picture. (A picture that waits as a grey box until room is made would stay grey: nothing builds the
                // elements again as a sheet scrolls. Asking at paint time is the way to bound what GPUI loads too: a follow-up, see the report of #323 (b).)
                return Err(());
            }
        }
        let (image, source) = self.prepared_one(media).ok_or(())?;
        // At the size it is shown at (the same decode as the threads', here on the one thread there is).
        let (target, shown) = {
            let mut state = self.lock();
            (state.target_under_pressure(media), state.shown.get(&media).copied())
        };
        // Where the browser can resize as it decodes, it is asked to (a JPEG or a PNG shown smaller than it is), and the draw comes again when it is made; else the decode here.
        #[cfg(target_family = "wasm")]
        if let (Some(target), Some((encoding, bytes))) = (target, source.as_ref()) {
            let mime = match encoding {
                Encoding::Jpeg => Some("image/jpeg"),
                Encoding::Png => Some("image/png"),
                // A GIF of one frame is one picture for the browser; a GIF that plays is shrunk frame by frame (`decode_at`).
                Encoding::Gif if gif_frame_count(bytes) == 1 => Some("image/gif"),
                _ => None,
            };
            if let Some(mime) = mime
                && !self.lock().shrink_failed.contains(&media)
            {
                record_decode(self.lock().natural_size(media), Some(target));
                self.lock().pictures.insert(media, Picture::Decoding);
                let shared = self.shared.clone();
                crate::browser_shrink::start(bytes, mime, target, move |made| {
                    let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    match made.and_then(|m| image::RgbaImage::from_raw(m.width, m.height, m.bgra)) {
                        Some(buffer) => {
                            // decode-ok: the browser's own resizing gives the pixels; this is the one place that makes the picture of them.
                            let picture = Arc::new(RenderImage::new([image::Frame::new(buffer)])); // picture-source-ok: kept in the preloader's `done` map (the shared picture cache of the document's pictures).
                            state.done.insert(media, picture);
                            state.pictures.insert(media, Picture::Done);
                        }
                        None => {
                            state.shrink_failed.insert(media);
                            state.pictures.remove(&media);
                        }
                    }
                    shared.generation.fetch_add(1, Ordering::AcqRel);
                    shared.changed.notify_all();
                });
                return Ok(None);
            }
        }
        record_decode(self.lock().natural_size(media), target);
        let decoded = decode_at(&image, source, target, shown, gpui_kit::SvgRenderer::new(Arc::new(())));
        let mut state = self.lock();
        match decoded {
            Ok(image) => {
                state.done.insert(media, image.clone());
                state.pictures.insert(media, Picture::Done);
                state.reloading.remove(&media);
                Ok(Some(image))
            }
            Err(err) => {
                log::warn!("picture could not be decoded: {err}");
                state.pictures.insert(media, Picture::Failed);
                Err(())
            }
        }
    }

    /// The picture made of `image` (an SVG: rotated, cut or recoloured), made on a thread of its own the first time it is asked for. `Ready` is given once (the caller
    /// keeps the picture); `Pending` while it is being made.
    ///
    /// `shown`: the size the picture is shown at, in device pixels, when it is one the document holds (an SVG picture of its own): it is rasterized at that size (its own shape), not at its
    /// own size times GPUI's smoothing factor (a 4000 x 3000 SVG was a picture of 8000 x 6000: 192 MB). The picture of another size is another job (`svg_key`).
    pub(crate) fn svg_raster(&self, image: &Arc<Image>, shown: Option<(u32, u32)>) -> SvgRaster {
        if !self.threaded {
            return SvgRaster::Unavailable;
        }
        let id = svg_key(image.id(), shown);
        let mut state = self.lock();
        match state.svg_jobs.get(&id) {
            Some(SvgJob::Running) => return SvgRaster::Pending,
            Some(SvgJob::Failed) => return SvgRaster::Failed,
            Some(SvgJob::Done(_)) => {
                let Some(SvgJob::Done(picture)) = state.svg_jobs.remove(&id) else { unreachable!("just matched") };
                return SvgRaster::Ready(picture);
            }
            None => {}
        }
        state.svg_jobs.insert(id, SvgJob::Running);
        drop(state);
        #[cfg(not(target_family = "wasm"))]
        {
            let (shared, image) = (self.shared.clone(), image.clone());
            std::thread::spawn(move || {
                set_priority(Priority::Initiated);
                let made = rasterize_svg(&image, shown, gpui_kit::SvgRenderer::new(Arc::new(())));
                let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                state.svg_jobs.insert(id, match made {
                    Ok(picture) => SvgJob::Done(picture),
                    Err(err) => {
                        log::warn!("a picture made of an SVG could not be made: {err}");
                        SvgJob::Failed
                    }
                });
                shared.generation.fetch_add(1, Ordering::AcqRel);
                shared.changed.notify_all();
            });
        }
        SvgRaster::Pending
    }

    /// The size `media` is shown at, in device pixels: what the model says (`shown_hints`) or the draws asked for (`note_shown`), the most of them.
    pub(crate) fn shown_of(&self, media: MediaId) -> Option<(u32, u32)> {
        self.lock().shown.get(&media).copied()
    }

    /// The picture of `media` is drawn at `(w, h)` device pixels (#323 (a)). The most it is asked for is kept. Over the limit of the graphics memory, a picture that is held bigger than it is
    /// shown is made again at the size it is shown at, the one that shrinks most first (`work_shrinks`); and a picture that was made smaller and is now shown bigger than it is held, with
    /// the pictures under the limit again, is decoded again at its own size (the picture is not stretched).
    pub(crate) fn note_shown(&self, media: MediaId, w: f32, h: f32) {
        if !(w >= 1.0 && h >= 1.0) {
            return;
        }
        let shown = (w.ceil().min(65535.0) as u32, h.ceil().min(65535.0) as u32);
        let mut state = self.lock();
        let entry = state.shown.entry(media).or_insert((0, 0));
        *entry = (entry.0.max(shown.0), entry.1.max(shown.1));
        let shown = *entry;
        // (The browser has no thread to make a picture again: what it holds is decoded again when it is asked for, at the size shown by then.)
        if !self.threaded {
            return;
        }
        if !matches!(state.pictures.get(&media), Some(Picture::Done)) {
            return;
        }
        let Some(natural) = state.natural_size(media) else { return };
        let Some(held) = state.done.peek(&media).map(|image| (image.size(0).width.0.max(0) as u32, image.size(0).height.0.max(0) as u32)) else { return };
        if crate::picture_cache::over_limit() {
            let mode = crate::picture_cache::downscale();
            if mode == crate::picture_cache::Downscale::Off {
                return;
            }
            if cover_target(natural, shown).is_some_and(|t| held.0 > t.0 && held.1 > t.1) {
                if !state.shrink_queue.contains(&media) {
                    state.shrink_queue.push(media);
                    drop(state);
                    self.spawn_shrinker();
                }
            }
        } else if held.0 < natural.0.min(shown.0) || held.1 < natural.1.min(shown.1) {
            // Held smaller than it is drawn: its own size again (it is not stretched).
            state.pictures.insert(media, Picture::Queued);
            state.demanded.insert(media);
            state.reloading.insert(media);
            state.queue.push_front(media);
            drop(state);
            self.shared.changed.notify_all();
            self.spawn_worker();
        }
    }

    /// One thread that makes the pictures in `shrink_queue` again, smaller, the one that shrinks most first and one at a time, until none is left.
    fn spawn_shrinker(&self) {
        #[cfg(not(target_family = "wasm"))]
        {
            {
                let mut state = self.lock();
                if state.shrinking {
                    return;
                }
                state.shrinking = true;
            }
            let shared = self.shared.clone();
            std::thread::spawn(move || {
                set_priority(Priority::Initiated);
                work_shrinks(&shared);
            });
        }
    }

    /// Whether `media`, once decoded, was dropped to make room and is being decoded again.
    pub(crate) fn is_reloading(&self, media: MediaId) -> bool {
        self.lock().reloading.contains(&media)
    }

    /// Whether all of `slide`'s pictures are decoded (or left to GPUI).
    pub fn slide_ready(&self, slide: &Slide) -> bool {
        if !self.threaded {
            return true;
        }
        let mut media = Vec::new();
        slide_media(slide, &mut media);
        let state = self.lock();
        media.iter().all(|m| !matches!(state.pictures.get(m), Some(Picture::Queued | Picture::Decoding | Picture::Deferred)))
    }

    /// Every picture asked for is in its final form: nothing is waiting to be decoded, decoded again (dropped for room), made smaller or on its way (the CPU's or the graphics
    /// card's way). The measurement of the two ways (`tasks/benchmark/323-downscale-cpu-vs-fbo-*.tsv`) takes this, with a frame drawn after it, as the end of a switch.
    pub fn all_final(&self) -> bool {
        if !self.threaded {
            return true;
        }
        let state = self.lock();
        state.pictures.values().all(|p| !matches!(p, Picture::Queued | Picture::Decoding))
            && state.reloading.is_empty()
            && state.shrink_queue.is_empty()
            && !state.shrinking

    }

    /// Decode `slide`'s pictures before the others still waiting.
    pub fn prioritize(&self, slide: &Slide) {
        let mut media = Vec::new();
        slide_media(slide, &mut media);
        let mut state = self.lock();
        let mut queued = false;
        for m in media.into_iter().rev() {
            if matches!(state.pictures.get(&m), Some(Picture::Deferred)) {
                state.pictures.insert(m, Picture::Queued);
            }
            if matches!(state.pictures.get(&m), Some(Picture::Queued)) {
                state.demanded.insert(m);
                state.queue.push_front(m);
                queued = true;
                trace("prioritize");
            }
        }
        drop(state);
        self.shared.changed.notify_all();
        // The workers of the first pass are gone when the queue was empty (as in `decoded`): one more takes what was put back (a picture that was deferred, asked for by the slide that is shown, was
        // never decoded when the workers were gone, and the slide waited for it for ever).
        if queued {
            self.spawn_worker();
        }
    }

    /// One more worker for the pictures put in the queue again: the workers of the first pass are gone when the queue was empty.
    fn spawn_worker(&self) {
        #[cfg(not(target_family = "wasm"))]
        if self.threaded {
            let shared = self.shared.clone();
            std::thread::spawn(move || {
                set_priority(Priority::Interactive);
                work(&shared)
            });
        }
    }

    /// Changes each time a picture is decoded.
    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }

    /// Whether every picture is decoded (or left to GPUI).
    pub fn finished(&self) -> bool {
        let state = self.lock();
        if !self.threaded {
            // (The browser makes the pictures it is asked to make smaller on its own: `browser_shrink`.)
            return !state.pictures.values().any(|p| matches!(p, Picture::Decoding));
        }
        state.pictures.values().all(|p| matches!(p, Picture::Done | Picture::Failed | Picture::Deferred)) && !state.svg_jobs.values().any(|j| matches!(j, SvgJob::Running))
    }

    /// Wait until the first pass is over: every picture is prepared and the ones that were being decoded or waiting are decoded. The pictures past the pixel budget (`Deferred`) are not
    /// waited for and not decoded: they are decoded when they are drawn (`decoded`), as the budget (#323 C05) is for. (For printing and the export, which draw every picture once, see
    /// `wait_every_picture`.)
    #[cfg(any(headless_export, target_family = "wasm", target_os = "ios"))]
    pub fn wait_all(&self) {
        let mut state = self.lock();
        while self.threaded
            && (state.prepared_count < self.shared.media.len()
                || state.pictures.values().any(|p| matches!(p, Picture::Queued | Picture::Decoding))
                || state.svg_jobs.values().any(|j| matches!(j, SvgJob::Running)))
        {
            let (guard, timeout) = self.shared.changed.wait_timeout(state, std::time::Duration::from_secs(8)).unwrap_or_else(|e| e.into_inner());
            state = guard;
            if timeout.timed_out() {
                let count = |f: fn(&Picture) -> bool| state.pictures.values().filter(|p| f(p)).count();
                log::warn!("wait_all has waited 8 s: prepared {}/{} queued {} decoding {} deferred {} done {} failed {} queue {} svg_running {}", state.prepared_count, self.shared.media.len(),
                    count(|p| matches!(p, Picture::Queued)), count(|p| matches!(p, Picture::Decoding)), count(|p| matches!(p, Picture::Deferred)), count(|p| matches!(p, Picture::Done)), count(|p| matches!(p, Picture::Failed)),
                    state.queue.len(), state.svg_jobs.values().filter(|j| matches!(j, SvgJob::Running)).count());
            }
        }
    }

    /// Wait until every picture is decoded, as for printing and the export (they draw each picture once, and cannot draw it again when it is decoded): the pictures left `Deferred`
    /// are asked for here and decoded, whatever pixels are held (they let their pixels go when drawn). The workers of the first pass are gone when the queue was empty (as in
    /// `decoded`): one more takes them.
    #[cfg(any(headless_export, target_family = "wasm", target_os = "ios"))]
    pub fn wait_every_picture(&self) {
        {
            let mut state = self.lock();
            let deferred: Vec<MediaId> = state.pictures.iter().filter(|(_, p)| matches!(p, Picture::Deferred)).map(|(id, _)| *id).collect();
            for id in deferred {
                state.pictures.insert(id, Picture::Queued);
                state.demanded.insert(id);
                state.queue.push_back(id);
            }
        }
        self.shared.changed.notify_all();
        self.spawn_worker();
        self.wait_all();
    }
}

#[cfg(not(target_family = "wasm"))]
enum Priority {
    /// What the window waits for.
    Interactive,
    /// What is shown as soon as it is ready.
    Initiated,
}

/// Run the current thread at `priority` (macOS's quality of service, which
/// also picks the cores it runs on).
#[cfg(not(target_family = "wasm"))]
fn set_priority(priority: Priority) {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        let class = match priority {
            Priority::Interactive => 0x21, // QOS_CLASS_USER_INTERACTIVE
            Priority::Initiated => 0x19,   // QOS_CLASS_USER_INITIATED
        };
        // SAFETY: sets only the calling thread's own scheduling class.
        unsafe { pthread_set_qos_class_self_np(class, 0) };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = priority;
}

/// A worker: prepares media parts while any are left, then decodes pictures
/// from the queue until none are.
#[cfg(not(target_family = "wasm"))]
fn work(shared: &Shared) {
    let renderer = gpui_kit::SvgRenderer::new(Arc::new(()));
    let lock = || shared.state.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let (media, already_done) = {
            let mut state = lock();
            if state.next_prepare >= shared.media.len() {
                break;
            }
            let index = state.next_prepare;
            state.next_prepare += 1;
            let m = &shared.media[index];
            let done = state.prepared.contains_key(&m.id) || matches!(state.pictures.get(&m.id), Some(Picture::Failed));
            (m.clone(), done)
        };
        if already_done {
            continue;
        }
        let prepared = prepare(&media);
        let mut state = lock();
        if !state.prepared.contains_key(&media.id) && !matches!(state.pictures.get(&media.id), Some(Picture::Failed)) {
            match prepared {
                Some(prepared) => {
                    state.prepared.insert(media.id, prepared);
                }
                None => {
                    state.pictures.insert(media.id, Picture::Failed);
                }
            }
            state.prepared_count += 1;
            shared.changed.notify_all();
        }
    }
    loop {
        let (id, image) = {
            let mut state = lock();
            loop {
                // A picture can wait here to be prepared by another worker.
                let next = state.queue.iter().position(|id| match state.pictures.get(id) {
                    Some(Picture::Queued) => state.prepared.contains_key(id),
                    _ => false,
                });
                if let Some(at) = next {
                    let id = state.queue.remove(at).expect("found in the queue");
                    // Decoded ahead only while the pixels held are under the budget (a document of many pictures decoded them all and held them until each was drawn: 4.5 to 6.8 GB in a
                    // reopened document, #323 C05); what is asked for (shown, drawn again) is decoded whatever is held, and its pixels go when it is drawn.
                    if !state.demanded.contains(&id) && held_pixels(&state) >= pixel_budget() {
                        state.pictures.insert(id, Picture::Deferred);
                        shared.generation.fetch_add(1, Ordering::AcqRel);
                        shared.changed.notify_all();
                        continue;
                    }
                    state.demanded.remove(&id);
                    state.pictures.insert(id, Picture::Decoding);
                    break (id, state.prepared[&id].0.clone());
                }
                let State { queue, pictures, .. } = &mut *state;
                queue.retain(|id| matches!(pictures.get(id), Some(Picture::Queued)));
                let preparing = state.prepared_count < shared.media.len();
                if state.queue.is_empty() && !preparing {
                    return;
                }
                if !preparing {
                    // Queued media that is not a picture.
                    let rest: Vec<MediaId> = state.queue.drain(..).collect();
                    for id in rest {
                        state.pictures.insert(id, Picture::Failed);
                    }
                    shared.changed.notify_all();
                    return;
                }
                state = shared.changed.wait(state).unwrap_or_else(|e| e.into_inner());
            }
        };
        // Over the limit of the graphics memory, a picture that is shown smaller than it is stored is decoded at the size it is shown (#323 (a), (b)); under it, at its own size.
        let (target, natural) = {
            let mut state = lock();
            (state.target_under_pressure(id), state.natural_size(id))
        };
        record_decode(natural, target);
        let started = ibis_office_base::clock::Instant::now();
        let shown = lock().shown.get(&id).copied();
        let decoded = decode_at(&image, shared.source_of(id), target, shown, renderer.clone());
        if std::env::var_os("IBIS_PRELOAD_TRACE").is_some() {
            eprintln!("PRELOADTRACE decoded {id:?} at {target:?} in {} ms", started.elapsed().as_millis());
        }
        DECODES.fetch_add(1, Ordering::Relaxed);
        let mut state = lock();
        state.reloading.remove(&id);
        let outcome = match decoded {
            Ok(image) => {
                state.done.insert(id, image);
                Picture::Done
            }
            Err(err) => {
                log::warn!("picture could not be decoded: {err}");
                Picture::Failed
            }
        };
        state.pictures.insert(id, outcome);
        shared.generation.fetch_add(1, Ordering::AcqRel);
        shared.changed.notify_all();
    }
}

impl State {
    /// The size `id` is stored at, from its header (JPEG and PNG only).
    fn natural_size(&mut self, id: MediaId) -> Option<(u32, u32)> {
        if let Some(known) = self.natural.get(&id) {
            return *known;
        }
        let size = self.prepared.get(&id).and_then(|(_, source)| source.as_ref()).and_then(|(encoding, bytes)| header_size(*encoding, bytes));
        self.natural.insert(id, size);
        size
    }

    /// The size to decode `id` at when it is drawn smaller than it is stored (what the draws asked for, or the slides' frames at 100 % zoom when it was not drawn yet): the least that still
    /// covers the draw, in the picture's own shape. A picture of 12 million pixels shown in a corner is never made at its own size (the first decode, not after the pictures filled the memory).
    fn target_under_pressure(&mut self, id: MediaId) -> Option<(u32, u32)> {
        if crate::picture_cache::downscale() != crate::picture_cache::Downscale::Cpu || !crate::picture_cache::shown_size_decode() {
            return None;
        }
        let natural = self.natural_size(id)?;
        let shown = *self.shown.get(&id)?;
        cover_target(natural, shown)
    }

}

/// The format of a picture of IMAGE (`web_image`) as the preload knows it; `None` for the formats that are decoded as they are (BMP, TIFF, ICO, WEBP).
fn encoding_of(format: gpui_kit::ImageFormat) -> Option<Encoding> {
    match format {
        gpui_kit::ImageFormat::Png => Some(Encoding::Png),
        gpui_kit::ImageFormat::Jpeg => Some(Encoding::Jpeg),
        gpui_kit::ImageFormat::Gif => Some(Encoding::Gif),
        _ => None,
    }
}

/// The size a picture of IMAGE is stored at, from its header (JPEG, PNG, GIF): what the cell lays it out by, whatever size it is decoded at.
pub(crate) fn stored_size(format: gpui_kit::ImageFormat, bytes: &[u8]) -> Option<(u32, u32)> {
    header_size(encoding_of(format)?, bytes)
}

/// The size a picture of IMAGE is made at to be shown at `shown`: `None` when it is not to be made smaller (not a kind that is, not smaller than it is, or the shrinking turned off).
pub(crate) fn shown_target(format: gpui_kit::ImageFormat, bytes: &[u8], shown: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let (encoding, shown) = (encoding_of(format)?, shown?);
    if crate::picture_cache::downscale() != crate::picture_cache::Downscale::Cpu || !crate::picture_cache::shown_size_decode() {
        return None;
    }
    header_size(encoding, bytes).and_then(|natural| cover_target(natural, shown))
}

/// A picture of IMAGE decoded for a cell that shows it at `shown` (device pixels): at the size that covers it when that is smaller than it is stored (#323, the cell's pictures: the
/// same first decode as the document's), else as GPUI decodes it.
pub(crate) fn decode_shown(format: gpui_kit::ImageFormat, bytes: &[u8], shown: Option<(u32, u32)>, renderer: gpui_kit::SvgRenderer) -> Option<Arc<RenderImage>> {
    let encoding = encoding_of(format);
    let target = shown_target(format, bytes, shown);
    // picture-source-ok: the picture is kept in the shared picture cache by `web_image` (DECODED).
    let image = Arc::new(Image::from_bytes(format, bytes.to_vec()));
    let source = encoding.map(|encoding| (encoding, Arc::<[u8]>::from(bytes)));
    decode_at(&image, source, target, shown, renderer).ok()
}

/// The size of a JPEG or a PNG from its header.
fn header_size(encoding: Encoding, bytes: &[u8]) -> Option<(u32, u32)> {
    let format = match encoding {
        Encoding::Jpeg => image::ImageFormat::Jpeg,
        Encoding::Png => image::ImageFormat::Png,
        Encoding::Gif => image::ImageFormat::Gif,
        _ => return None,
    };
    image::ImageReader::with_format(std::io::Cursor::new(bytes), format).into_dimensions().ok().filter(|&(w, h)| w > 0 && h > 0)
}

/// The size a picture of `natural` is made at to be drawn at `shown` (device pixels): its own shape, as small as covers `shown`; `None` when that is not smaller than it is.
fn cover_target(natural: (u32, u32), shown: (u32, u32)) -> Option<(u32, u32)> {
    let scale = (shown.0 as f64 / natural.0 as f64).max(shown.1 as f64 / natural.1 as f64);
    if scale >= 1.0 {
        return None;
    }
    let target = (((natural.0 as f64 * scale).ceil() as u32).max(1), ((natural.1 as f64 * scale).ceil() as u32).max(1));
    (target.0 < natural.0 || target.1 < natural.1).then_some(target)
}

/// The key of the picture made of the SVG `id` for the size `shown` (the same SVG at another size is another picture; `None` is the SVG at its own size).
pub(crate) fn svg_key(id: u64, shown: Option<(u32, u32)>) -> u64 {
    match shown {
        None => id,
        Some((w, h)) => {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (id, w, h).hash(&mut hasher);
            hasher.finish()
        }
    }
}

/// An SVG rasterized: at the size it is shown at (`shown`, device pixels) in its own shape when that is known (its size is the SVG's own, `ParsedSvg::size`), else as GPUI does (at its own
/// size, twice). The raster is a picture of the body made here, in the one place that makes them.
fn rasterize_svg(image: &Arc<Image>, shown: Option<(u32, u32)>, renderer: gpui_kit::SvgRenderer) -> Result<Arc<RenderImage>, String> {
    if let Some((shown_w, shown_h)) = shown
        && let Ok(svg) = renderer.parse_svg(&image.bytes)
    {
        let (w, h) = svg.size();
        if w > 0.0 && h > 0.0 {
            // Its own shape, as small as covers the size shown (a vector picture is made as big as it is shown, bigger than its own size when it is shown bigger).
            let scale = (shown_w as f32 / w).max(shown_h as f32 / h);
            let target = (((w * scale).ceil() as i32).max(1), ((h * scale).ceil() as i32).max(1));
            record_decode(Some((w.ceil() as u32, h.ceil() as u32)), Some((target.0 as u32, target.1 as u32)));
            let size = gpui_kit::SvgSize::ExactSize(gpui_kit::size(gpui_kit::DevicePixels(target.0), gpui_kit::DevicePixels(target.1)));
            return renderer.render_parsed(&svg, size).map_err(|e| e.to_string());
        }
    }
    record_decode(None, None);
    image.to_releasable_image_data(renderer).map_err(|e| e.to_string())
}

/// `image` decoded: at `target` (smaller than it is) when that is asked for and the kind is one that is shrunk while it is decoded (`shrink_decode`), else as GPUI decodes it.
fn decode_at(image: &Arc<Image>, source: Option<(Encoding, Arc<[u8]>)>, target: Option<(u32, u32)>, shown: Option<(u32, u32)>, renderer: gpui_kit::SvgRenderer) -> Result<Arc<RenderImage>, String> {
    // A vector picture has no size of its own to shrink from: it is made at the size it is shown at (`rasterize_svg`).
    if matches!(source, Some((Encoding::Svg, _))) && shown.is_some() && crate::picture_cache::downscale() == crate::picture_cache::Downscale::Cpu && crate::picture_cache::shown_size_decode() {
        return rasterize_svg(image, shown, renderer);
    }
    // (In the browser's build the browser shrinks a JPEG or a PNG, `decoded_here`: only a GIF is shrunk here.)
    if let (Some(target), Some((encoding, bytes))) = (target, source) {
        let kind = match encoding {
            #[cfg(not(target_family = "wasm"))]
            Encoding::Jpeg => Some(crate::shrink_decode::Kind::Jpeg),
            #[cfg(not(target_family = "wasm"))]
            Encoding::Png => Some(crate::shrink_decode::Kind::Png),
            Encoding::Gif => Some(crate::shrink_decode::Kind::Gif),
            _ => None,
        };
        if let Some(kind) = kind {
            if let Some(frames) = shrunk_frames(&bytes, kind, target) {
                // Releasable as GPUI's own: the pixels go from the CPU once they are in the atlas and are made again, at this size, when they are asked for.
                let reload: Arc<dyn Fn() -> Option<smallvec::SmallVec<[image::Frame; 1]>> + Send + Sync> = Arc::new(move || shrunk_frames(&bytes, kind, target));
                return Ok(Arc::new(RenderImage::new_releasable(frames, reload)));
            }
        }
    }
    let _ = target;
    image.to_releasable_image_data(renderer).map_err(|e| e.to_string())
}

/// How many pictures a GIF holds (its image blocks, counted without decoding any); 0 when it is not a GIF that can be walked.
#[cfg(any(target_family = "wasm", test))] // The browser's own resizing asks it; the tests count frames with it.
pub(crate) fn gif_frame_count(bytes: &[u8]) -> usize {
    if bytes.len() < 13 || !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return 0;
    }
    let skip_blocks = |mut at: usize| -> Option<usize> {
        loop {
            let size = *bytes.get(at)? as usize;
            at += 1 + size;
            if size == 0 {
                return Some(at);
            }
        }
    };
    let table = |flags: u8| if flags & 0x80 != 0 { 3usize << ((flags & 7) + 1) } else { 0 };
    let mut at = 13 + table(bytes[10]);
    let mut frames = 0;
    while let Some(&mark) = bytes.get(at) {
        match mark {
            0x21 => match skip_blocks(at + 2) {
                Some(next) => at = next,
                None => return 0,
            },
            0x2C => {
                let Some(&flags) = bytes.get(at + 9) else { return 0 };
                frames += 1;
                match skip_blocks(at + 10 + table(flags) + 1) {
                    Some(next) => at = next,
                    None => return 0,
                }
            }
            0x3B => return frames,
            _ => return 0,
        }
    }
    0
}

/// The frames of a picture made at `target`, in the byte order GPUI draws (BGRA, the colours straight: `to_image_data`'s).
fn shrunk_frames(bytes: &[u8], kind: crate::shrink_decode::Kind, target: (u32, u32)) -> Option<smallvec::SmallVec<[image::Frame; 1]>> {
    let frames = crate::shrink_decode::decode_shrunk_frames(bytes, kind, target).ok()?;
    Some(
        frames
            .into_iter()
            .map(|frame| {
                let (delay, mut rgba) = (frame.delay(), frame.into_buffer());
                for pixel in rgba.pixels_mut() {
                    pixel.0.swap(0, 2);
                }
                image::Frame::from_parts(rgba, 0, 0, delay)
            })
            .collect(),
    )
}

impl Shared {
    /// The encoded data of `id` (JPEG, PNG, ...) when it was prepared.
    fn source_of(&self, id: MediaId) -> Option<(Encoding, Arc<[u8]>)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).prepared.get(&id).and_then(|(_, source)| source.clone())
    }
}

/// Makes the pictures of `shrink_queue` again at the size they are shown at (#323 (a)): the one with the highest ratio of held pixels to shown pixels first, one at a time; each new picture
/// takes the place of the one held (which goes out of the atlas: the cache hands it back), so the memory of the big one is free when the next is made.
#[cfg(not(target_family = "wasm"))]
fn work_shrinks(shared: &Shared) {
    let renderer = gpui_kit::SvgRenderer::new(Arc::new(()));
    let lock = || shared.state.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let (id, target) = {
            let mut state = lock();
            let mut best: Option<(usize, f64, (u32, u32))> = None;
            for (at, id) in state.shrink_queue.clone().into_iter().enumerate() {
                let (Some(natural), Some(shown)) = (state.natural_size(id), state.shown.get(&id).copied()) else { continue };
                let Some(target) = cover_target(natural, shown) else { continue };
                let held = state.done.peek(&id).map(|i| (i.size(0).width.0.max(0) as f64) * (i.size(0).height.0.max(0) as f64)).unwrap_or(0.0);
                let ratio = held / (target.0 as f64 * target.1 as f64).max(1.0);
                if best.is_none_or(|(_, r, _)| ratio > r) {
                    best = Some((at, ratio, target));
                }
            }
            let Some((at, _, target)) = best else {
                state.shrink_queue.clear();
                state.shrinking = false;
                return;
            };
            let id = state.shrink_queue.remove(at);
            (id, target)
        };
        let made = match shared.prepared_image(id) {
            Some(image) => decode_at(&image, shared.source_of(id), Some(target), None, renderer.clone()),
            None => Err("no picture".to_string()),
        };
        let mut state = lock();
        if let Ok(image) = made {
            dump_for_comparison(&image);
            // The picture that was held goes, and the smaller one takes its place.
            state.done.insert(id, image);
            shared.generation.fetch_add(1, Ordering::AcqRel);
            shared.changed.notify_all();
        }
    }
}

impl Shared {
    fn prepared_image(&self, id: MediaId) -> Option<Arc<Image>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).prepared.get(&id).map(|(image, _)| image.clone())
    }
}

#[cfg(target_family = "wasm")]
fn work_shrinks(_: &Shared) {}

/// How many bytes of decoded pixels the pictures may hold while they wait to be drawn (`gpui_kit::cpu_pixel_bytes`); a picture decoded past it lets its pixels go at once.
/// Provisional with the graphics memory's limit (#323 F01).
/// `IBIS_PRELOAD_TRACE`: says where a picture is put in a queue (to find a picture decoded again and again).
fn trace(what: &str) {
    if std::env::var_os("IBIS_PRELOAD_TRACE").is_some() {
        eprintln!("PRELOADTRACE {what} (decodes so far {}, frame {})", DECODES.load(Ordering::Relaxed), crate::picture_cache::frame());
    }
}

/// How many pictures the workers have decoded in this process (for the benchmarks that look for a picture decoded again and again).
static DECODES: AtomicU64 = AtomicU64::new(0);

/// `IBIS_SHRINK_DUMP=<dir>`: the first pictures made smaller are written as PNGs (`cpu-<n>.png`), to be compared with an independent shrink (Lanczos) for the quality
/// (`scripts/image-cache-bench/quality.py`, #323 T37).
fn dump_for_comparison(image: &RenderImage) {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let Some(dir) = std::env::var_os("IBIS_SHRINK_DUMP") else { return };
    let n = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if n > 4 {
        return;
    }
    let Some(bytes) = image.pixels(0) else { return };
    let mut rgba = bytes.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    if let Some(buffer) = image::RgbaImage::from_raw(image.size(0).width.0 as u32, image.size(0).height.0 as u32, rgba) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = buffer.save(std::path::Path::new(&dir).join(format!("cpu-{n}.png")));
    }
}

/// How many pictures the workers have decoded so far.
pub fn decodes() -> u64 {
    DECODES.load(Ordering::Relaxed)
}

static PIXEL_BUDGET: AtomicUsize = AtomicUsize::new(128 << 20);

fn pixel_budget() -> usize {
    PIXEL_BUDGET.load(Ordering::Relaxed)
}

/// The pixels held, as the budget counts them: the whole process's (`gpui_kit::cpu_pixel_bytes`: what GPUI decoded too); in a test, what its `meter` says, so that a test is not
/// moved by the pixels the other tests of the process hold.
fn held_pixels(state: &State) -> usize {
    #[cfg(test)]
    if let Some(meter) = state.meter {
        return meter(state);
    }
    let _ = state;
    gpui_kit::cpu_pixel_bytes()
}

/// The meter a test gives the preload it starts (read by `start_with`).
#[cfg(test)]
static TEST_METER: Mutex<Option<fn(&State) -> usize>> = Mutex::new(None);

/// Sets the budget of `pixel_budget` (tests).
pub fn set_pixel_budget(bytes: usize) {
    PIXEL_BUDGET.store(bytes, Ordering::Relaxed);
}

/// The picture GPUI draws for `media`, if it can draw one.
fn prepare(media: &Media) -> Option<Prepared> {
    let (format, bytes) = decode(media)?;
    let encoding = match format {
        ImageFormat::Png => Some(Encoding::Png),
        ImageFormat::Jpeg => Some(Encoding::Jpeg),
        ImageFormat::Gif => Some(Encoding::Gif),
        ImageFormat::Webp => Some(Encoding::Webp),
        ImageFormat::Svg => Some(Encoding::Svg),
        _ => None,
    };
    // One compressed copy: the model's own bytes, shared by GPUI's image and the source of a vector picture (#323).
    let source = encoding.map(|encoding| (encoding, bytes.clone()));
    // picture-source-ok: the compressed bytes shared with the model (Media.data); the decoded picture is a releasable one made from them.
    Some((Arc::new(Image::from_shared(format, bytes)), source))
}

/// What GPUI draws of a metafile put in after the file was opened (pasted, inserted): the SVG it draws, or the bitmap it holds.
pub(crate) fn metafile_picture(format: MediaFormat, data: &[u8]) -> Option<(ImageFormat, Arc<[u8]>)> {
    decode(&Media { id: MediaId(0), format, data: data.into() })
}

/// A picture GPUI can draw, as its encoding and bytes. Metafiles give the
/// bitmap they carry when they draw nothing.
fn decode(media: &Media) -> Option<(ImageFormat, Arc<[u8]>)> {
    match media.format {
        MediaFormat::Emf => {
            // The bitmap when that is all the metafile holds, else what it draws as SVG, else a bitmap it carries.
            match ibis_emf::emf_picture(&media.data) {
                Some(ibis_emf::Picture::Svg(svg)) => return Some((ImageFormat::Svg, Arc::from(svg.into_bytes()))),
                Some(ibis_emf::Picture::Image(format, bytes)) => return Some((metafile_image_format(format), Arc::from(bytes))),
                None => {}
            }
            let (format, bytes) = ibis_emf::extract_image(&media.data)?;
            Some((metafile_image_format(format), Arc::from(bytes)))
        }
        MediaFormat::Wmf => ibis_emf::wmf_to_svg(&media.data).map(|svg| (ImageFormat::Svg, Arc::from(svg.into_bytes()))),
        // A CMYK (or YCCK) JPEG is turned into RGB here: wrapped as SVG (for a transparent colour, a
        // rotation, a duotone) it would be decoded as three components a pixel.
        MediaFormat::Jpeg if jpeg_components(&media.data) == Some(4) => match cmyk_jpeg_as_png(&media.data) {
            Some(png) => Some((ImageFormat::Png, Arc::from(png))),
            None => Some((ImageFormat::Jpeg, media.data.clone())),
        },
        _ => Some((image_format(media.format)?, media.data.clone())),
    }
}

/// How many colour components a JPEG has (from its frame header), if it has one.
fn jpeg_components(data: &[u8]) -> Option<u8> {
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

/// A CMYK or YCCK JPEG as an RGB PNG.
#[cfg(all(feature = "export", not(target_family = "wasm")))]
fn cmyk_jpeg_as_png(data: &[u8]) -> Option<Vec<u8>> {
    use image::ImageEncoder as _;
    // The four planes are read as they are; the profile inside the picture (whatever its connection space), else the CMYK converter in use (the chosen
    // ICC profile, or the open model), makes the colours (`render/cmyk_jpeg.rs`).
    let rgba = crate::cmyk_jpeg::decode(data, &*ibis_office_base::cmyk::converter())
        .or_else(|| image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok().map(|img| img.to_rgba8()))?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8).ok()?;
    Some(png)
}

#[cfg(any(not(feature = "export"), target_family = "wasm"))]
fn cmyk_jpeg_as_png(_: &[u8]) -> Option<Vec<u8>> {
    None
}

fn metafile_image_format(format: ibis_emf::ImageFormat) -> ImageFormat {
    match format {
        ibis_emf::ImageFormat::Png => ImageFormat::Png,
        ibis_emf::ImageFormat::Jpeg => ImageFormat::Jpeg,
        ibis_emf::ImageFormat::Gif => ImageFormat::Gif,
        ibis_emf::ImageFormat::Bmp => ImageFormat::Bmp,
        ibis_emf::ImageFormat::Tiff => ImageFormat::Tiff,
    }
}

fn image_format(format: MediaFormat) -> Option<ImageFormat> {
    Some(match format {
        MediaFormat::Png => ImageFormat::Png,
        MediaFormat::Jpeg => ImageFormat::Jpeg,
        MediaFormat::Gif => ImageFormat::Gif,
        MediaFormat::Bmp => ImageFormat::Bmp,
        MediaFormat::Tiff => ImageFormat::Tiff,
        MediaFormat::Webp => ImageFormat::Webp,
        MediaFormat::Svg => ImageFormat::Svg,
        _ => return None,
    })
}

/// An embedded font as TrueType, unless its licence forbids using it here.
fn decode_font(data: &[u8]) -> DecodedFont {
    // A plain font file (a Word file's embedded font, already restored from its obfuscation).
    if let Some(embedding) = ibis_eot::embedding_of_font(data) {
        if embedding == ibis_eot::Embedding::Restricted {
            return None;
        }
        return Some((ibis_eot::family_name(data)?, data.to_vec()));
    }
    match ibis_eot::header(data).map(|h| h.embedding) {
        Ok(ibis_eot::Embedding::Restricted) | Err(_) => return None,
        Ok(_) => {}
    }
    let ttf = ibis_eot::decode(data).ok()?;
    Some((ibis_eot::family_name(&ttf)?, ttf))
}

/// The media `slide` draws, in drawing order, added to `out`.
/// What one decode of a picture was: the size the file stores it at (read from its header; `None` for a kind that has none: an SVG) and the size it was decoded at (`None`: its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeRecord {
    pub natural: Option<(u32, u32)>,
    pub target: Option<(u32, u32)>,
}

static DECODE_LOG: Mutex<Vec<DecodeRecord>> = Mutex::new(Vec::new());

fn record_decode(natural: Option<(u32, u32)>, target: Option<(u32, u32)>) {
    let mut log = DECODE_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if log.len() < 100_000 {
        log.push(DecodeRecord { natural, target });
    }
}

/// The decodes since `clear_decode_log` (the tests of the first decode's size read it: a picture decoded at its own size where it is shown smaller is a decode with no `target`).
pub fn decode_log() -> Vec<DecodeRecord> {
    DECODE_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Forgets the decodes so far.
pub fn clear_decode_log() {
    DECODE_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// How big each picture of the model is drawn at 100 % zoom: `(media, (width, height))` in device pixels, by the window's scale (`picture_cache::display_scale`) (a picture is drawn in
/// more than one place: the largest is kept by the caller). Every format's model is read here (the first decode of the pictures is at this size: one place, #323 (a)): the slides'
/// shapes (a presentation's, and the pictures of a worksheet, which are shapes of its slide) and the flow document's runs, tables, headers, footers and notes (a document's).
pub(crate) fn shown_hints(presentation: &Presentation) -> Vec<(MediaId, (u32, u32))> {
    shown_hints_at(presentation, ibis_office_base::picture_cache::display_scale())
}

/// `shown_hints` for a window of scale `scale`.
pub(crate) fn shown_hints_at(presentation: &Presentation, scale: f32) -> Vec<(MediaId, (u32, u32))> {
    use ibis_doc_model::flow::{Block, FlowRunKind};
    thread_local! {
        static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(2.0) };
    }
    SCALE.with(|s| s.set(scale));
    fn device(emu: i64, visible: f64) -> u32 {
        ((emu.max(0) as f64 / 9525.0 * f64::from(SCALE.with(std::cell::Cell::get)) / visible).ceil().min(65535.0) as u32).max(1)
    }
    fn picture(out: &mut Vec<(MediaId, (u32, u32))>, picture: &ibis_doc_model::Picture, width: i64, height: i64) {
        let visible = |a: i32, b: i32| (1.0 - (a as f64 + b as f64) / 100_000.0).max(0.01);
        let (vw, vh) = (visible(picture.crop.left, picture.crop.right), visible(picture.crop.top, picture.crop.bottom));
        out.push((picture.media, (device(width, vw), device(height, vh))));
    }
    fn shape(out: &mut Vec<(MediaId, (u32, u32))>, shape: &Shape) {
        if let ShapeKind::Picture(p) = &shape.kind {
            picture(out, p, shape.frame.width, shape.frame.height);
        }
    }
    // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
    fn blocks(out: &mut Vec<(MediaId, (u32, u32))>, list: &[Block]) {
        for block in list {
            match block {
                Block::Paragraph(paragraph) => {
                    for run in &paragraph.runs {
                        match &run.kind {
                            FlowRunKind::Picture { media, size, look } => {
                                let mut p = ibis_doc_model::Picture::new(*media);
                                p.crop = look.crop;
                                picture(out, &p, size.width, size.height);
                            }
                            FlowRunKind::Shape(s) => shape(out, s),
                            _ => {}
                        }
                    }
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        blocks(out, &cell.blocks);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for slide in &presentation.slides {
        for s in slide.backdrop.iter().chain(&slide.shapes) {
            shape(&mut out, s);
        }
    }
    if let Some(flow) = &presentation.flow {
        for list in [&flow.body, &flow.header, &flow.footer, &flow.header_first, &flow.footer_first, &flow.header_even, &flow.footer_even] {
            blocks(&mut out, list);
        }
        for note in flow.footnotes.iter().chain(&flow.endnotes) {
            blocks(&mut out, &note.blocks);
        }
    }
    out
}

pub fn slide_media(slide: &Slide, out: &mut Vec<MediaId>) {
    fill_media(&slide.background, out);
    for shape in slide.backdrop.iter().chain(&slide.shapes).chain(&slide.notes_shapes) {
        shape_media(shape, out);
    }
}

fn shape_media(shape: &Shape, out: &mut Vec<MediaId>) {
    match &shape.kind {
        ShapeKind::Picture(picture) => out.push(picture.media),
        ShapeKind::Auto(auto) => {
            fill_media(&auto.fill, out);
            if let Some(text) = &auto.text {
                text_media(text, out);
            }
        }
        ShapeKind::TextBox(text) => text_media(text, out),
        ShapeKind::Table(table) => {
            for cell in table.rows.iter().flat_map(|row| &row.cells) {
                fill_media(&cell.fill, out);
                text_media(&cell.text, out);
            }
        }
        _ => {}
    }
}

fn fill_media(fill: &Fill, out: &mut Vec<MediaId>) {
    match fill {
        Fill::Image(media) | Fill::TileImage { media, .. } => out.push(*media),
        Fill::Blip(blip) => out.push(blip.media),
        _ => {}
    }
}

fn text_media(text: &TextBody, out: &mut Vec<MediaId>) {
    out.extend(text.paragraphs.iter().filter_map(|p| p.bullet.as_ref()?.picture));
}

/// The tests of this file take turns: they count the pixels the whole process holds (`cpu_pixel_bytes`).
#[cfg(all(test, not(target_family = "wasm")))]
pub(crate) static TEST_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use ibis_doc_model::Presentation;

    fn solid_png(colour: [u8; 3]) -> Vec<u8> {
        use image::ImageEncoder as _;
        let raw: Vec<u8> = (0..64 * 64).flat_map(|_| [colour[0], colour[1], colour[2], 255]).collect();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&raw, 64, 64, image::ExtendedColorType::Rgba8).unwrap();
        png
    }

    /// Asks for `media` until the preload has it decoded (a picture dropped for room is decoded again on the worker threads and the draw that asked comes again).
    fn decoded_when_ready(preload: &Preload, media: MediaId) -> Arc<RenderImage> {
        for _ in 0..2000 {
            if let Ok(Some(image)) = preload.decoded(media) {
                return image;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the picture was not decoded in ten seconds");
    }

    /// #323: the still pictures of a document are in the shared picture cache: over its limit, one that no frame uses and nothing holds is dropped (and handed back to
    /// leave the atlas), and when it is asked for again it is decoded again from the compressed bytes: the same pixels, none black.
    #[test]
    fn a_still_picture_dropped_for_room_is_decoded_again_the_same() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let colours = [[200u8, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30]];
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = colours.iter().map(|c| presentation.add_media(MediaFormat::Png, solid_png(*c))).collect();
        let preload = Preload::start(&presentation);
        while !preload.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Each picture, as the first time (held, as an element on the screen holds it), with its pixels.
        let first: Vec<Vec<u8>> = ids
            .iter()
            .map(|id| {
                let image = decoded_when_ready(&preload, *id);
                let pixels = image.pixels(0).expect("pixels").to_vec();
                assert!(pixels.chunks_exact(4).all(|p| p[3] == 255) && pixels.chunks_exact(4).any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0), "not black, not clear");
                pixels
            })
            .collect();
        // A limit that holds nothing that is not in use; a new frame; then one picture is asked for, which makes the cache trim what no one holds.
        let old = crate::picture_cache::total_bytes();
        crate::picture_cache::set_limit(0);
        crate::picture_cache::begin_frame();
        let last = decoded_when_ready(&preload, ids[3]);
        crate::picture_cache::begin_frame();
        let _ = decoded_when_ready(&preload, ids[3]);
        let dropped = crate::picture_cache::take_dropped();
        assert!(!dropped.is_empty(), "pictures that no frame used and nothing held were dropped and handed back (the total was {old} bytes)");
        // Again, in turn, each the same as the first time.
        for (i, id) in ids.iter().enumerate() {
            let again = decoded_when_ready(&preload, *id);
            assert_eq!(again.pixels(0).expect("pixels").to_vec(), first[i], "picture {i} again");
            crate::picture_cache::begin_frame();
        }
        drop(last);
        crate::picture_cache::set_limit(crate::picture_cache::DEFAULT_LIMIT);
    }

    /// #323 C05: the pictures are decoded ahead only while the pixels held are under the budget; past it the rest are not decoded (`Deferred`) until they are asked for, and
    /// a picture asked for is decoded (the same pixels as ever). Here the budget leaves room for 2 of the 6 pictures of the document.
    #[test]
    fn decoding_ahead_stops_at_the_budget_and_a_picture_asked_for_is_decoded() {
        let _lock = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let colours = [[200u8, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30], [10, 10, 10], [250, 250, 250]];
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = colours.iter().map(|c| presentation.add_media(MediaFormat::Png, solid_png(*c))).collect();
        let one = 64 * 64 * 4;
        // The pixels held are counted from this preload's own pictures (a `meter`: the process's count moves with the pixels the other tests hold and let go of), so that the budget
        // of room for two stops the decoding ahead at two, whatever else the process holds.
        *TEST_METER.lock().unwrap_or_else(|e| e.into_inner()) = Some(|state: &State| state.pictures.values().filter(|p| matches!(p, Picture::Done | Picture::Decoding)).count() * 64 * 64 * 4);
        set_pixel_budget(2 * one);
        let preload = Preload::start(&presentation);
        *TEST_METER.lock().unwrap_or_else(|e| e.into_inner()) = None;
        while !preload.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let count = |f: fn(&Picture) -> bool| preload.lock().pictures.values().filter(|p| f(p)).count();
        let (done, deferred) = (count(|p| matches!(p, Picture::Done)), count(|p| matches!(p, Picture::Deferred)));
        assert!(done == 2 && deferred == 4, "decoded ahead up to the budget and no further: {done} decoded, {deferred} left");
        assert_eq!(done + deferred, 6, "and the rest are left: {deferred}");
        // Each, asked for, is decoded (the deferred ones when they are asked for) and is the same picture.
        for (id, colour) in ids.iter().zip(colours) {
            let image = decoded_when_ready(&preload, *id);
            assert_eq!((image.size(0).width.0, image.size(0).height.0), (64, 64));
            let pixels = image.pixels(0).expect("pixels").to_vec();
            assert!(pixels.chunks_exact(4).all(|p| p[2] == colour[0] && p[1] == colour[1] && p[0] == colour[2] || p[0] == colour[0] && p[1] == colour[1] && p[2] == colour[2]), "the same pixels");
            // (A picture asked for is not held once drawn: `release_pixels` after the atlas has them, as `paint_image` does.)
            image.release_pixels();
            assert!(!image.holds_pixels());
        }
        assert_eq!(count(|p| matches!(p, Picture::Deferred)), 0, "every one asked for was decoded");
        set_pixel_budget(128 << 20);
    }

    /// A presentation of 6 pictures with the budget at what is held now: none is decoded ahead, all are deferred, and the first pass is over (its workers have gone: the queue was empty).
    #[cfg(headless_export)]
    fn all_deferred_and_the_workers_gone() -> Arc<Preload> {
        let mut presentation = Presentation::new();
        for i in 0..6u8 {
            presentation.add_media(MediaFormat::Png, solid_png([i * 40, 30, 200 - i * 30]));
        }
        set_pixel_budget(gpui_kit::cpu_pixel_bytes());
        let preload = Arc::new(Preload::start(&presentation));
        while !preload.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(preload.lock().pictures.values().filter(|p| matches!(p, Picture::Deferred)).count(), 6, "all are deferred");
        preload
    }

    /// Runs `f` on a thread of its own and says whether it returned within 10 s (a wait that is for ever fails the test instead of stopping the run).
    #[cfg(headless_export)]
    fn returns(f: impl FnOnce() + Send + 'static) -> bool {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            f();
            let _ = sender.send(());
        });
        receiver.recv_timeout(std::time::Duration::from_secs(10)).is_ok()
    }

    /// #323 C05: `wait_all` (the scenarios' `settle`, the UI snapshot) does not wait for the pictures past the budget and does not decode them: they are decoded when they are drawn.
    #[cfg(headless_export)]
    #[test]
    fn wait_all_leaves_the_deferred_pictures_alone() {
        let _lock = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let preload = all_deferred_and_the_workers_gone();
        let waiting = preload.clone();
        let returned = returns(move || waiting.wait_all());
        let deferred = preload.lock().pictures.values().filter(|p| matches!(p, Picture::Deferred)).count();
        set_pixel_budget(128 << 20);
        assert!(returned, "wait_all returns");
        assert_eq!(deferred, 6, "and the pictures past the budget are still deferred, not decoded");
    }

    /// #323 C05 (X103): printing and the export draw each picture once, so `wait_every_picture` has every one decoded; the workers of the first pass are gone, so it puts one on them (it waited
    /// for ever without).
    #[cfg(headless_export)]
    #[test]
    fn wait_every_picture_decodes_the_pictures_that_were_deferred() {
        let _lock = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let preload = all_deferred_and_the_workers_gone();
        let waiting = preload.clone();
        let returned = returns(move || waiting.wait_every_picture());
        let deferred = preload.lock().pictures.values().filter(|p| matches!(p, Picture::Deferred)).count();
        set_pixel_budget(128 << 20);
        assert!(returned, "wait_every_picture returns (every picture is decoded)");
        assert_eq!(deferred, 0, "and none is left deferred");
    }

    /// #323 C05 (X103): a slide shown after the first pass asks for its deferred pictures (`prioritize`), and the workers of the first pass are gone: one is put on them, or the slide waited for ever
    /// (`wait_all` waits for what is queued).
    #[cfg(headless_export)]
    #[test]
    fn prioritize_decodes_the_deferred_pictures_of_a_slide_when_the_workers_are_gone() {
        use ibis_doc_model::{EmuRect, Picture as PictureShape, ShapeId};
        let _lock = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let preload = all_deferred_and_the_workers_gone();
        let media: Vec<MediaId> = preload.shared.media.iter().map(|m| m.id).collect();
        let mut slide = Presentation::new().slides.first().cloned().expect("a new presentation has a slide");
        for (n, id) in media.iter().take(2).enumerate() {
            let picture = PictureShape {
                media: *id,
                crop: Default::default(),
                stroke: None,
                corner: 0,
                duotone: None,
                clear: None,
                luminance: None,
                clip: None,
                alt_text: Default::default(),
                decorative: false,
                name: String::new(),
                shadow: None,
                reflection: None,
                soft_edge: None,
                geometry: None,
                effects: Default::default(),
                tile: None,
                fill_rect: None,
                artistic_effect: None,
            };
            slide.shapes.push(Shape::new(ShapeId(9000 + n as u64), EmuRect::new(0, 0, 100, 100), ShapeKind::Picture(picture)));
        }
        preload.prioritize(&slide);
        let waiting = preload.clone();
        let returned = returns(move || waiting.wait_all());
        let done = preload.lock().pictures.iter().filter(|(id, p)| media[..2].contains(id) && matches!(p, Picture::Done)).count();
        set_pixel_budget(128 << 20);
        assert!(returned, "wait_all returns");
        assert_eq!(done, 2, "the two pictures of the slide are decoded");
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod broken_picture_tests {
    use super::*;
    use ibis_doc_model::Presentation;

    /// #323 G03: a picture that cannot be decoded (not a picture, cut short) is left to GPUI as `Failed` (`decoded` is `Err`), never a panic and never a loop: the
    /// good picture next to it is decoded, and the whole is `finished`.
    #[test]
    fn a_picture_that_cannot_be_decoded_is_failed_and_the_others_are_decoded() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        use image::ImageEncoder as _;
        let mut good = Vec::new();
        image::codecs::png::PngEncoder::new(&mut good).write_image(&[1u8, 2, 3, 255].repeat(16), 4, 4, image::ExtendedColorType::Rgba8).unwrap();
        let mut presentation = Presentation::new();
        let junk = presentation.add_media(MediaFormat::Png, (0..200u32).map(|i| (i * 7) as u8).collect::<Vec<u8>>());
        let cut = presentation.add_media(MediaFormat::Png, good[..good.len() / 2].to_vec());
        let ok = presentation.add_media(MediaFormat::Png, good);
        let preload = Preload::start(&presentation);
        for _ in 0..2000 {
            if preload.finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(preload.finished(), "every picture is decoded or failed");
        assert!(preload.decoded(junk).is_err() && preload.decoded(cut).is_err(), "what cannot be decoded is left to GPUI");
        assert!(matches!(preload.decoded(ok), Ok(Some(_))), "the good picture is decoded");
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod svg_job_tests {
    use super::*;
    use ibis_doc_model::Presentation;

    /// #323: a picture made of an SVG is made on a thread of its own: the first ask answers `Pending` (a grey box is drawn), the preload is not `finished` while it is
    /// made, and when it is made the picture is given once; a broken SVG is `Failed`.
    #[test]
    fn a_picture_made_of_an_svg_is_made_on_its_own_thread() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let preload = Preload::start(&Presentation::new());
        let svg = Arc::new(Image::from_bytes(
            gpui_kit::ImageFormat::Svg,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30"><rect width="40" height="30" fill="#c83030"/></svg>"##.to_vec(),
        ));
        assert!(matches!(preload.svg_raster(&svg, None), SvgRaster::Pending), "the first ask is answered at once, with nothing yet");
        let mut made = None;
        for _ in 0..2000 {
            match preload.svg_raster(&svg, None) {
                SvgRaster::Ready(picture) => {
                    made = Some(picture);
                    break;
                }
                SvgRaster::Pending => std::thread::sleep(std::time::Duration::from_millis(5)),
                _ => panic!("the SVG is made"),
            }
        }
        let picture = made.expect("made in ten seconds");
        // (GPUI rasterizes an SVG at twice its size, for a sharp edge: the picture is 80 x 60, not 40 x 30; what the test holds to is that it is the SVG's shape, whole.)
        let (w, h) = (picture.size(0).width.0, picture.size(0).height.0);
        assert!(w >= 40 && h >= 30 && w * 3 == h * 4, "the picture is the SVG's 4 : 3 shape, made at its size or larger: {w} x {h}");
        assert!(preload.finished(), "nothing is being made now");
        // Asked for again (the picture cache dropped it): made again.
        assert!(matches!(preload.svg_raster(&svg, None), SvgRaster::Pending));
        let broken = Arc::new(Image::from_bytes(gpui_kit::ImageFormat::Svg, b"<not an svg".to_vec()));
        assert!(matches!(preload.svg_raster(&broken, None), SvgRaster::Pending));
        for _ in 0..2000 {
            if matches!(preload.svg_raster(&broken, None), SvgRaster::Failed) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("a broken SVG is Failed");
    }

    /// A photo-like picture (gradients with texture) of `w` x `h`, as a PNG or a JPEG.
    fn photo_bytes(w: u32, h: u32, jpeg: bool, seed: u32) -> Vec<u8> {
        use image::ImageEncoder as _;
        let image = image::RgbImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503) ^ seed.wrapping_mul(97)).wrapping_mul(2246822519) >> 27;
            image::Rgb([(x * 200 / w) as u8 + n as u8 / 2, (y * 200 / h) as u8, ((x + y) * 100 / (w + h)) as u8 + n as u8])
        });
        let mut out = Vec::new();
        if jpeg {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&image).unwrap();
        } else {
            image::codecs::png::PngEncoder::new(&mut out).write_image(image.as_raw(), w, h, image::ExtendedColorType::Rgb8).unwrap();
        }
        out
    }

    fn decoded_when_ready_here(preload: &Preload, media: MediaId) -> Arc<RenderImage> {
        for _ in 0..4000 {
            if let Ok(Some(image)) = preload.decoded(media) {
                return image;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the picture was not decoded in twenty seconds");
    }

    /// The size of the picture the preload gives for `media` now (waiting while it is made), asking again each time as a draw does.
    fn held_size(preload: &Preload, media: MediaId, until: impl Fn((u32, u32)) -> bool) -> (u32, u32) {
        let mut last = (0, 0);
        for _ in 0..4000 {
            if let Ok(Some(image)) = preload.decoded(media) {
                last = (image.size(0).width.0 as u32, image.size(0).height.0 as u32);
                if until(last) {
                    return last;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the picture was not made as asked in twenty seconds (last size {last:?})");
    }

    /// #323 (a) and (b): over the limit of the graphics memory, the pictures on the screen that are shown smaller than they are stored are made again at the size they are shown at, the
    /// memory is under the limit by it, and when the limit allows (zoomed in) they are made again at their own size; a picture shown at its own size is not shrunk, and a kind that is not
    /// shrunk while it is decoded (here none: the pictures are a PNG and a JPEG) keeps working.
    #[test]
    fn pictures_over_the_limit_are_made_smaller_and_bigger_again() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = (0..4).map(|i| presentation.add_media(if i % 2 == 0 { MediaFormat::Jpeg } else { MediaFormat::Png }, photo_bytes(1024, 768, i % 2 == 0, i))).collect();
        let preload = Preload::start(&presentation);
        while !preload.finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Each one is held as an element on the screen holds it, at its own size: 4 x 3 MB.
        let old_limit = crate::picture_cache::limit();
        crate::picture_cache::set_limit(usize::MAX / 2);
        let held: Vec<Arc<RenderImage>> = ids.iter().map(|id| { held_size(&preload, *id, |_| true); decoded_when_ready_here(&preload, *id) }).collect();
        assert!(held.iter().all(|i| (i.size(0).width.0, i.size(0).height.0) == (1024, 768)));
        // The limit is less than they take: they are over it, and shown at a quarter of the size in each direction (256 x 192 device pixels), except the first, shown at its own size.
        let before = crate::picture_cache::total_bytes();
        crate::picture_cache::set_limit(before - 1);
        crate::picture_cache::begin_frame();
        preload.note_shown(ids[0], 1024.0, 768.0);
        for id in &ids[1..] {
            preload.note_shown(*id, 256.0, 192.0);
        }
        for id in &ids[1..] {
            let size = held_size(&preload, *id, |s| s.0 < 1024);
            assert!(size.0 >= 256 && size.1 >= 192 && size.0 <= 258 && size.1 <= 194 && (size.0 * 3).abs_diff(size.1 * 4) <= 4, "{size:?}: as small as covers the draw, in the picture's shape");
        }
        assert_eq!(held_size(&preload, ids[0], |_| true), (1024, 768), "a picture shown at its own size is not shrunk");
        assert!(crate::picture_cache::total_bytes() < before, "the memory the pictures hold went down: {} from {before}", crate::picture_cache::total_bytes());
        // Zoomed in with room: the first of the small ones is shown at 1024 x 768 again, and made again at its own size.
        crate::picture_cache::set_limit(usize::MAX / 2);
        crate::picture_cache::begin_frame();
        preload.note_shown(ids[1], 1024.0, 768.0);
        assert_eq!(held_size(&preload, ids[1], |s| s.0 == 1024), (1024, 768));
        crate::picture_cache::set_limit(old_limit);
        drop(held);
    }

    /// The target of a picture shown smaller: its own shape, the least that covers the draw; nothing when the draw is as big as the picture or bigger.
    #[test]
    fn the_target_covers_the_draw_in_the_pictures_shape() {
        assert_eq!(cover_target((1000, 500), (500, 100)), Some((500, 250)));
        assert_eq!(cover_target((1000, 500), (100, 250)), Some((500, 250)));
        assert_eq!(cover_target((1000, 500), (1000, 100)), None);
        assert_eq!(cover_target((1000, 500), (4000, 4000)), None);
        assert_eq!(cover_target((1000, 500), (999, 499)), Some((999, 500)));
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod browser_picture_tests {
    use super::*;
    use ibis_doc_model::Presentation;

    fn gif_of(frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for n in 0..frames {
                let buffer = image::RgbaImage::from_pixel(20 + n as u32, 10, image::Rgba([n as u8 * 40, 90, 200, 255]));
                encoder.encode_frame(image::Frame::new(buffer)).unwrap();
            }
        }
        out
    }

    #[test]
    fn a_gif_is_counted_by_its_image_blocks() {
        assert_eq!(gif_frame_count(&gif_of(1)), 1);
        assert_eq!(gif_frame_count(&gif_of(3)), 3);
        assert_eq!(gif_frame_count(b"not a gif at all"), 0);
        let cut = gif_of(2);
        assert_eq!(gif_frame_count(&cut[..cut.len() - 5]), 0);
    }

    fn solid_png(colour: [u8; 3]) -> Vec<u8> {
        use image::ImageEncoder as _;
        let raw: Vec<u8> = (0..64 * 64).flat_map(|_| [colour[0], colour[1], colour[2], 255]).collect();
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&raw, 64, 64, image::ExtendedColorType::Rgba8).unwrap();
        png
    }

    /// #323 (b): the browser's preload (no threads, made here on any machine with `start_with(.., false)`) decodes a picture when it is asked for and keeps it in the shared picture
    /// cache: the cache counts its bytes, over its limit one that no frame uses and nothing holds is dropped and handed back for the atlas to let go of, and asked for again it is
    /// decoded again, the same pixels. Before, `decoded` was `Err` in the browser: the pictures of a document were in no cache and the graphics memory was not bounded.
    #[test]
    fn the_browsers_pictures_are_in_the_shared_cache_and_dropped_for_room() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let colours = [[200u8, 30, 30], [30, 200, 30], [30, 30, 200], [200, 200, 30]];
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = colours.iter().map(|c| presentation.add_media(MediaFormat::Png, solid_png(*c))).collect();
        let preload = Preload::start_with(&presentation, false);
        let one = 64 * 64 * 4;
        let before = crate::picture_cache::total_bytes();
        // Each, asked for, is decoded at once (no thread, no `Ok(None)`), is the colour it is, and is counted.
        let first: Vec<Vec<u8>> = ids
            .iter()
            .zip(colours)
            .map(|(id, colour)| {
                let image = preload.decoded(*id).expect("decodable").expect("decoded at once");
                let pixels = image.pixels(0).expect("pixels").to_vec();
                assert!(pixels.chunks_exact(4).all(|p| (p[2] == colour[0] && p[1] == colour[1] && p[0] == colour[2]) || (p[0] == colour[0] && p[1] == colour[1] && p[2] == colour[2])), "the colour of the picture");
                pixels
            })
            .collect();
        assert!(crate::picture_cache::total_bytes() >= before + 4 * one, "the pictures are counted in the shared cache ({} bytes over {before})", crate::picture_cache::total_bytes());
        // A limit with room for two pictures fewer than are held; a new frame; then a picture is asked for, which makes the cache trim what no one holds.
        crate::picture_cache::set_limit(crate::picture_cache::total_bytes().saturating_sub(2 * one));
        crate::picture_cache::begin_frame();
        let last = preload.decoded(ids[3]).expect("decodable").expect("decoded");
        crate::picture_cache::begin_frame();
        let _ = preload.decoded(ids[3]);
        let dropped = crate::picture_cache::take_dropped();
        assert!(!dropped.is_empty(), "pictures no frame used and nothing held were dropped and handed back");
        // Again, in turn: decoded again from the compressed bytes, the same pixels.
        for (i, id) in ids.iter().enumerate() {
            let again = preload.decoded(*id).expect("decodable").expect("decoded again");
            assert_eq!(again.pixels(0).expect("pixels").to_vec(), first[i], "picture {i} again");
            crate::picture_cache::begin_frame();
        }
        drop(last);
        crate::picture_cache::set_limit(crate::picture_cache::DEFAULT_LIMIT);
    }

    /// #323 T70: the browser's preload (no threads) decodes a picture the first time at the size it is shown at, as the threads do: a 2000 x 1500 picture shown in a frame of 100 x 75 logical pixels
    /// (the model's hint at the window's scale 2) is made at 200 x 150, not at its own size; and it is made again, bigger, when a draw says it is shown bigger.
    #[test]
    fn the_browsers_picture_is_first_decoded_at_the_size_shown() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let big = {
            use image::ImageEncoder as _;
            let raw: Vec<u8> = (0..2000 * 1500).flat_map(|_| [200u8, 30, 30, 255]).collect();
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png).write_image(&raw, 2000, 1500, image::ExtendedColorType::Rgba8).unwrap();
            png
        };
        let mut presentation = Presentation::new();
        let media = presentation.add_media(MediaFormat::Png, big);
        let mut slide = ibis_doc_model::Slide::new(ibis_doc_model::SlideId(1));
        slide.shapes.push(ibis_doc_model::Shape::new(ibis_doc_model::ShapeId(1), ibis_doc_model::EmuRect::new(0, 0, 9525 * 100, 9525 * 75), ibis_doc_model::ShapeKind::Picture(ibis_doc_model::Picture::new(media))));
        presentation.slides.push(slide);
        crate::picture_cache::set_display_scale(2.0);
        clear_decode_log();
        let preload = Preload::start_with(&presentation, false);
        let image = preload.decoded(media).expect("decodable").expect("decoded at once");
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (200, 150), "decoded at the size shown (100 x 75 at the scale 2), not at its own 2000 x 1500");
        let log = decode_log();
        assert_eq!(log.last().map(|d| (d.natural, d.target)), Some((Some((2000, 1500)), Some((200, 150)))));
        // A draw says it is shown at 800 x 600 now: asked for again, it is made again bigger (the browser has no thread to do it ahead).
        preload.note_shown(media, 800.0, 600.0);
        crate::picture_cache::begin_frame();
        let _ = preload.decoded(media);
        crate::picture_cache::begin_frame();
        let _ = preload.decoded(media);
        let bigger = preload.decoded(media).expect("decodable").expect("decoded");
        assert!(bigger.size(0).width.0 >= 200, "not smaller than before ({})", bigger.size(0).width.0);
    }

    /// Over the limit with every picture held (as the frame being built holds the pictures of a sheet), a picture is not decoded and kept (`Err`: left to GPUI, which decodes it when
    /// it is painted): the cache holds at most its limit and one picture. Asked for again with room, it is decoded.
    #[test]
    fn a_browser_picture_is_left_to_gpui_when_everything_held_is_over_the_limit() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = [[1u8, 2, 3], [4, 5, 6], [7, 8, 9]].iter().map(|c| presentation.add_media(MediaFormat::Png, solid_png(*c))).collect();
        let preload = Preload::start_with(&presentation, false);
        let one = 64 * 64 * 4;
        crate::picture_cache::set_limit(crate::picture_cache::total_bytes() + one + one / 2);
        crate::picture_cache::begin_frame();
        let held: Vec<_> = ids.iter().map(|id| preload.decoded(*id)).collect();
        assert!(held[0].as_ref().is_ok_and(|p| p.is_some()), "the first fits");
        assert!(held[1].as_ref().is_ok_and(|p| p.is_some()), "the second fits over the limit by itself (the limit is passed by one picture)");
        assert!(held[2].is_err(), "the third is left to GPUI: what is held is over the limit and all in use");
        drop(held);
        // With room (the limit raised, as when the pictures out of view have been let go of) it is decoded.
        crate::picture_cache::set_limit(crate::picture_cache::total_bytes() + 4 * one);
        assert!(matches!(preload.decoded(ids[2]), Ok(Some(_))), "asked for again with room, it is decoded");

        crate::picture_cache::set_limit(crate::picture_cache::DEFAULT_LIMIT);
    }

    /// The pictures of the frame before are still held by its elements while the next frame is built (the browser does not draw again by itself to retry, so the room has to be made
    /// in the frame that asks): held outside the cache but not asked for in the frame being built, they are dropped over the limit (`trim_stale`), and the new one is decoded.
    #[test]
    fn a_browser_picture_finds_room_in_the_frame_that_asks_for_it() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        let ids: Vec<MediaId> = (0..4u8).map(|i| presentation.add_media(MediaFormat::Png, solid_png([i * 40, 9, 9]))).collect();
        let preload = Preload::start_with(&presentation, false);
        let one = 64 * 64 * 4;
        crate::picture_cache::begin_frame();
        // The frame before: three pictures asked for, held by its elements.
        let held: Vec<_> = ids[..3].iter().map(|id| preload.decoded(*id).expect("decodable").expect("decoded")).collect();
        crate::picture_cache::set_limit(crate::picture_cache::total_bytes().saturating_sub(one));
        // The frame being built asks for the fourth only: the first three are still held (the frame before is not gone yet) but nothing in this frame uses them.
        crate::picture_cache::begin_frame();
        assert!(matches!(preload.decoded(ids[3]), Ok(Some(_))), "it finds room at once, by what the frame before held and this one does not ask for");
        assert!(!preload.is_reloading(ids[3]), "and is no grey box");
        assert!(!crate::picture_cache::take_dropped().is_empty(), "what went is handed back for the atlas to let go of");
        drop(held);
        crate::picture_cache::set_limit(crate::picture_cache::DEFAULT_LIMIT);
    }

    /// A workbook's pictures (its sheet builds them all at once and is not built again as it scrolls) are not decoded by the browser's preload: `Err`, left to GPUI.
    #[test]
    fn a_workbooks_pictures_stay_with_gpui_in_the_browser() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        let id = presentation.add_media(MediaFormat::Png, solid_png([3, 3, 3]));
        let mut preload = Preload::start_with(&presentation, false);
        assert!(preload.cache_in_browser, "a document without a sheet is cached in the browser");
        preload.cache_in_browser = false;
        assert!(preload.decoded(id).is_err(), "a workbook's picture is left to GPUI");
    }

    /// What cannot be decoded is `Err` in the browser too (left to GPUI), and does not stop the good picture next to it.
    #[test]
    fn a_browser_picture_that_cannot_be_decoded_is_left_to_gpui() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        let junk = presentation.add_media(MediaFormat::Png, (0..200u32).map(|i| (i * 7) as u8).collect::<Vec<u8>>());
        let ok = presentation.add_media(MediaFormat::Png, solid_png([9, 9, 9]));
        let preload = Preload::start_with(&presentation, false);
        assert!(preload.decoded(junk).is_err(), "what cannot be decoded is left to GPUI");
        assert!(preload.decoded(junk).is_err(), "and stays so");
        assert!(matches!(preload.decoded(ok), Ok(Some(_))), "the good picture is decoded");
    }
}

/// #323 T60: the size a picture is first decoded at follows the window's scale, not a fixed 2.
#[cfg(all(test, not(target_family = "wasm")))]
mod display_scale_tests {
    use super::*;
    use ibis_doc_model::{EmuRect, Picture as ModelPicture, Presentation, Shape, ShapeId, ShapeKind, Slide};

    fn with_one_picture() -> Presentation {
        let mut presentation = Presentation::default();
        let mut slide = Slide::new(ibis_doc_model::SlideId(1));
        slide.shapes.push(Shape::new(ShapeId(1), EmuRect::new(0, 0, 9525 * 100, 9525 * 50), ShapeKind::Picture(ModelPicture::new(MediaId(7)))));
        presentation.slides.push(slide);
        presentation
    }

    #[test]
    fn the_hint_is_the_size_shown_times_the_scale_of_the_window() {
        let presentation = with_one_picture();
        for scale in [1.0_f32, 1.5, 2.0, 3.0] {
            let hints = shown_hints_at(&presentation, scale);
            assert_eq!(hints, vec![(MediaId(7), ((100.0 * scale).ceil() as u32, (50.0 * scale).ceil() as u32))], "scale {scale}");
        }
    }

    #[test]
    fn a_scale_that_is_not_one_or_more_is_left_out() {
        let before = ibis_office_base::picture_cache::display_scale();
        assert!(!ibis_office_base::picture_cache::set_display_scale(0.0));
        assert!(!ibis_office_base::picture_cache::set_display_scale(f32::NAN));
        assert_eq!(ibis_office_base::picture_cache::display_scale(), before);
    }
}
