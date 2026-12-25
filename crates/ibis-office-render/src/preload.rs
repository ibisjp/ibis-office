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
    /// The media parts, those of the document when it was opened and those of the sheets read after (`Preload::add_media`, #418).
    media: Vec<Media>,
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
    /// `gpui_kit::svg_fonts_generation()` at the time cached SVG rasters in `done` were created.
    svg_font_generation: u64,
    /// What counts as the pixels held when a picture is decoded ahead (tests: the pictures of this preload only, `held_pixels`).
    #[cfg(test)]
    meter: Option<fn(&State) -> usize>,
    /// Embedded fonts by the address of their data.
    fonts: HashMap<usize, FontSlot>,
    /// Fonts whose data is the same as another's, to the other's address.
    aliases: HashMap<usize, usize>,
    /// Number of worker threads currently active inside `work` (guarded by `State` lock so `ensure_workers` never races with a worker exiting on an empty queue).
    #[cfg(not(target_family = "wasm"))]
    active_workers: usize,
}

pub(crate) struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    /// Counts decoded pictures, for the editor to redraw when it moves.
    generation: AtomicU64,
    /// Who waits for `generation` to move (`Preload::changed`): woken each time it does (#384: the editor's watching of the pictures, for as long as the document is open).
    watchers: Mutex<Vec<std::task::Waker>>,
    /// Upper bound on concurrent picture decode workers for this preload.
    #[cfg(not(target_family = "wasm"))]
    max_workers: usize,
}

/// Readiness of all pictures (raster media and SVG/EMF/processed rasters) referenced by a slide (K0217 / K0254).
#[derive(Clone, Debug, Default)]
pub struct SlidePictures {
    /// Media ids on the slide that are ready to draw right now (decoded in cache, or not managed by `Preload`).
    pub ready: std::collections::HashSet<MediaId>,
    /// SVG raster keys (`svg_key`) on the slide that are ready to draw right now.
    pub ready_svgs: std::collections::HashSet<u64>,
    /// Count of media ids and SVG rasters on the slide that are still queued, decoding, rasterizing, deferred, or reloading.
    pub pending: usize,
}

impl SlidePictures {
    /// True when every raster and SVG/processed picture of the slide is ready to draw without waiting.
    pub fn all_ready(&self) -> bool {
        self.pending == 0
    }

    /// Total number of ready pictures (raster + SVG/processed) on the slide.
    pub fn ready_count(&self) -> usize {
        self.ready.len() + self.ready_svgs.len()
    }

    /// True when at least one picture (raster or SVG/processed) is ready to draw.
    pub fn any_ready(&self) -> bool {
        !self.ready.is_empty() || !self.ready_svgs.is_empty()
    }
}

impl Shared {
    /// A picture was made (decoded, made again, made smaller, made of an SVG, left out for the budget): `generation` moves and whoever waits for it is woken.
    fn bump(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        let watchers = std::mem::take(&mut *self.watchers.lock().unwrap_or_else(|e| e.into_inner()));
        for waker in watchers {
            waker.wake();
        }
    }
}

/// The future of `Preload::changed`: ready with the generation when it is not `seen` any more.
pub struct Changed {
    shared: Arc<Shared>,
    seen: u64,
}

impl std::future::Future for Changed {
    type Output = u64;
    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<u64> {
        let now = self.shared.generation.load(Ordering::Acquire);
        if now != self.seen {
            return std::task::Poll::Ready(now);
        }
        {
            let mut watchers = self.shared.watchers.lock().unwrap_or_else(|e| e.into_inner());
            if !watchers.iter().any(|w| w.will_wake(cx.waker())) {
                watchers.push(cx.waker().clone());
            }
        }
        // Moved between the first look and the waker put down: not missed.
        let now = self.shared.generation.load(Ordering::Acquire);
        if now != self.seen { std::task::Poll::Ready(now) } else { std::task::Poll::Pending }
    }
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
        first.media = presentation.media.clone();
        #[cfg(not(target_family = "wasm"))]
        let max_workers = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(1).clamp(2, 8);
        let shared = Arc::new(Shared {
            state: Mutex::new(first),
            changed: Condvar::new(),
            generation: AtomicU64::new(0),
            watchers: Mutex::new(Vec::new()),
            #[cfg(not(target_family = "wasm"))]
            max_workers,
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
            for media in state.media.clone() {
                if let Some(prepared) = prepare(&media) {
                    state.prepared.insert(media.id, prepared);
                }
            }
            state.next_prepare = state.media.len();
            state.prepared_count = state.media.len();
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
            preload.ensure_workers_with(workers, Priority::Initiated);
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
        let media = self.lock().media.iter().find(|m| m.id == id)?.clone();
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
        self.lock().media.iter().find(|m| m.id == id).is_some_and(|m| image_format(m.format).is_some() || matches!(m.format, MediaFormat::Emf | MediaFormat::Wmf))
    }

    /// The pictures made from the media, waiting until all are.
    #[allow(dead_code)]
    pub fn prepared(&self) -> HashMap<MediaId, Prepared> {
        let mut state = self.lock();
        while state.prepared_count < state.media.len() {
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
            return if self.cache_in_browser || self.is_only_here(media) { self.decoded_here(media) } else { Err(()) };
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
                    drop(state);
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
                drop(state);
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
            // When newly registered fonts arrive (e.g. wasm32 boot/subset fonts), purge cached SVG rasters
            // so `<text>` inside SVGs is re-rasterized with the new font set without touching raster pictures.
            let svg_gen = gpui_kit::svg_fonts_generation();
            if state.svg_font_generation != svg_gen {
                state.svg_font_generation = svg_gen;
                let svg_ids: Vec<MediaId> = state
                    .prepared
                    .iter()
                    .filter_map(|(&id, (_, source))| matches!(source, Some((Encoding::Svg, _))).then_some(id))
                    .collect();
                for id in svg_ids {
                    state.done.remove(&id);
                    state.pictures.remove(&id);
                }
            }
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
            let only_here = matches!(state.prepared.get(&media), Some((image, _)) if only_here(&image.bytes));
            if !only_here && crate::picture_cache::total_bytes() > crate::picture_cache::limit() {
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
        if self.start_browser_shrink(media, target, source.as_ref()) {
            return Ok(None);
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
                shared.bump();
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

    /// Starts the browser's async `createImageBitmap` shrink decode for `media` when applicable. Returns `true` if started (status is now `Picture::Decoding`).
    #[cfg(target_family = "wasm")]
    fn start_browser_shrink(&self, media: MediaId, target: Option<(u32, u32)>, source: Option<&(Encoding, Arc<[u8]>)>) -> bool {
        // What the browser makes comes after the page is drawn: a page drawn once has its pictures decoded here (K0304).
        if crate::drawn_once::on() {
            return false;
        }
        let (Some(target), Some((encoding, bytes))) = (target, source) else {
            return false;
        };
        let Some(mime) = browser_shrink_mime(*encoding, bytes) else {
            return false;
        };
        {
            let mut state = self.lock();
            if state.shrink_failed.contains(&media) || matches!(state.pictures.get(&media), Some(Picture::Decoding | Picture::Failed)) {
                return false;
            }
            record_decode(state.natural_size(media), Some(target));
            state.pictures.insert(media, Picture::Decoding);
        }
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
            shared.bump();
            shared.changed.notify_all();
        });
        true
    }

    /// Whether all of `slide`'s pictures are decoded (or left to GPUI).
    pub fn slide_ready(&self, slide: &Slide) -> bool {
        self.slide_pictures(slide).all_ready()
    }

    /// Readiness of each picture on `slide` (K0217): distinguishes pictures currently in the cache from those still decoding, queued, deferred, or evicted.
    pub fn slide_pictures(&self, slide: &Slide) -> SlidePictures {
        let mut media = Vec::new();
        slide_media(slide, &mut media);
        media.sort_unstable();
        media.dedup();
        let mut status = SlidePictures::default();
        if !self.threaded {
            if !self.cache_in_browser {
                status.ready.extend(media);
                return status;
            }
            let state = self.lock();
            for m in media {
                if matches!(state.pictures.get(&m), Some(Picture::Decoding)) {
                    status.pending += 1;
                } else {
                    status.ready.insert(m);
                }
            }
            return status;
        }
        let state = self.lock();
        for m in media {
            match state.pictures.get(&m) {
                Some(Picture::Done) if !state.reloading.contains(&m) && state.done.peek(&m).is_some() => {
                    status.ready.insert(m);
                }
                Some(Picture::Done | Picture::Queued | Picture::Decoding | Picture::Deferred) => {
                    status.pending += 1;
                }
                Some(Picture::Failed) | None => {
                    // Not decoded by `Preload` (left to GPUI, or newly inserted into `Resources.images`): ready without waiting.
                    status.ready.insert(m);
                }
            }
        }
        status
    }

    /// Resets `slide`'s pictures back to `Deferred` (removing any cached decoded copy) so scenario tests can verify first-view decoding even when a thumbnail was visible on open.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn defer_slide_for_test(&self, slide: &Slide) {
        let mut media = Vec::new();
        slide_media(slide, &mut media);
        let mut state = self.lock();
        for m in media {
            state.done.remove(&m);
            state.reloading.remove(&m);
            state.demanded.remove(&m);
            state.queue.retain(|q| *q != m);
            if state.pictures.contains_key(&m) {
                state.pictures.insert(m, Picture::Deferred);
            }
        }
    }

    /// `slide_ready`, and the pictures of `slide` left out for the pixel budget asked for when it is not (#384): a thumbnail, a card of the slide sorter and the notes page draw their
    /// slide only when its pictures are all made, so nothing else would ask for them, and the slide would stay empty. Asked for in the order of the slide, after what is already waiting
    /// (the slide shown, `prioritize`, comes first); the editor draws again when they are made (`changed`).
    pub fn slide_ready_asking(&self, slide: &Slide) -> bool {
        if self.slide_ready(slide) {
            return true;
        }
        let mut media = Vec::new();
        slide_media(slide, &mut media);
        let mut asked = false;
        {
            let mut state = self.lock();
            state.note_slide(slide);
            for m in media {
                if matches!(state.pictures.get(&m), Some(Picture::Deferred)) {
                    state.pictures.insert(m, Picture::Queued);
                    state.demanded.insert(m);
                    state.queue.push_back(m);
                    asked = true;
                }
            }
        }
        if asked {
            trace("slide_ready_asking: a slide in view asks for its deferred pictures");
            self.shared.changed.notify_all();
            self.spawn_worker();
        }
        false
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
        let mut raw = Vec::new();
        slide_media(slide, &mut raw);
        let mut seen = std::collections::HashSet::with_capacity(raw.len());
        let media: Vec<MediaId> = raw.into_iter().filter(|m| seen.insert(*m)).collect();
        if !self.threaded {
            #[cfg(target_family = "wasm")]
            if self.cache_in_browser {
                for m in media {
                    let already_ready = {
                        let state = self.lock();
                        state.done.peek(&m).is_some() || matches!(state.pictures.get(&m), Some(Picture::Decoding | Picture::Failed))
                    };
                    if already_ready {
                        continue;
                    }
                    let Some((_, source)) = self.prepared_one(m) else { continue };
                    let target = self.lock().target_under_pressure(m);
                    let _ = self.start_browser_shrink(m, target, source.as_ref());
                }
            }
            return;
        }
        let mut state = self.lock();
        state.note_slide(slide);
        let mut queued = 0usize;
        for m in media.into_iter().rev() {
            match state.pictures.get(&m) {
                Some(Picture::Deferred) => {
                    state.pictures.insert(m, Picture::Queued);
                }
                // Evicted from the shared cache to make room: queue it again immediately so a held slide transition does not stall waiting for a draw to discover the miss.
                Some(Picture::Done) if state.done.peek(&m).is_none() => {
                    state.pictures.insert(m, Picture::Queued);
                    state.reloading.insert(m);
                }
                _ => {}
            }
            if matches!(state.pictures.get(&m), Some(Picture::Queued)) {
                state.demanded.insert(m);
                state.queue.push_front(m);
                queued += 1;
                trace("prioritize");
            }
        }
        drop(state);
        self.shared.changed.notify_all();
        // Wake enough workers (up to `max_workers`) so multiple pictures on the target slide decode in parallel instead of serially on a single worker.
        if queued > 0 {
            self.ensure_workers(queued);
        }
    }

    /// Ensures up to `want` workers (capped at `max_workers`) are running to drain queued pictures in parallel.
    fn ensure_workers(&self, want: usize) {
        #[cfg(not(target_family = "wasm"))]
        self.ensure_workers_with(want, Priority::Interactive);
        #[cfg(target_family = "wasm")]
        let _ = want;
    }

    #[cfg(not(target_family = "wasm"))]
    fn ensure_workers_with(&self, want: usize, priority: Priority) {
        if !self.threaded {
            return;
        }
        let cap = want.min(self.shared.max_workers);
        let to_spawn = {
            let mut state = self.lock();
            if state.active_workers >= cap {
                0
            } else {
                let n = cap - state.active_workers;
                state.active_workers += n;
                n
            }
        };
        for _ in 0..to_spawn {
            let shared = self.shared.clone();
            std::thread::spawn(move || {
                set_priority(priority);
                work(&shared)
            });
        }
    }

    /// The media of the sheets read after the workbook was opened (#418): `presentation`'s media not known yet are prepared and decoded like those the preload started with, so a picture of a sheet read later is
    /// shown when the sheet is (the sheet asks for them by `prioritize`/`decoded`). The one place a later piece of the document tells the preload of its pictures.
    pub fn add_media(&self, presentation: &Presentation) {
        let mut state = self.lock();
        let fresh: Vec<Media> = presentation.media.iter().filter(|m| !state.media.iter().any(|k| k.id == m.id)).cloned().collect();
        if fresh.is_empty() {
            return;
        }
        for (media, hint) in shown_hints(presentation) {
            if fresh.iter().any(|m| m.id == media) {
                let entry = state.shown.entry(media).or_insert((0, 0));
                *entry = (entry.0.max(hint.0), entry.1.max(hint.1));
            }
        }
        if !self.threaded {
            for media in &fresh {
                if let Some(prepared) = prepare(media) {
                    state.prepared.insert(media.id, prepared);
                }
            }
            state.media.extend(fresh);
            state.next_prepare = state.media.len();
            state.prepared_count = state.media.len();
            drop(state);
            self.shared.bump();
            return;
        }
        for media in &fresh {
            if let std::collections::hash_map::Entry::Vacant(e) = state.pictures.entry(media.id) {
                e.insert(Picture::Queued);
                state.queue.push_back(media.id);
            }
        }
        state.media.extend(fresh);
        drop(state);
        self.shared.changed.notify_all();
        self.spawn_worker();
    }

    /// Whether GPUI's own loading is not for `media` (`only_here`).
    fn is_only_here(&self, media: MediaId) -> bool {
        self.prepared_one(media).is_some_and(|(image, _)| only_here(&image.bytes))
    }

    /// A picture put in the document after it was opened (#450), decoded as those of the file are: on a worker, at the size it is shown at, when a draw asks for
    /// it (the draws say the size first, `note_shown`). Until then a grey box is drawn. `media` may be one that is known, with other bytes.
    pub(crate) fn add_inserted(&self, media: Media) {
        let Some(prepared) = prepare(&media) else { return };
        let id = media.id;
        let mut state = self.lock();
        match state.media.iter_mut().find(|m| m.id == id) {
            Some(known) => *known = media,
            None => state.media.push(media),
        }
        if state.prepared.insert(id, prepared).is_none() && !matches!(state.pictures.get(&id), Some(Picture::Failed)) {
            state.prepared_count += 1;
        }
        state.done.remove(&id);
        state.natural.remove(&id);
        if self.threaded {
            state.pictures.insert(id, Picture::Deferred);
            state.reloading.insert(id);
        } else {
            state.pictures.remove(&id);
        }
        drop(state);
        self.shared.bump();
    }

    /// One more worker for the pictures put in the queue again: the workers of the first pass are gone when the queue was empty.
    fn spawn_worker(&self) {
        self.ensure_workers(1);
    }

    /// How many hold this preload (its clones, the workers): a document replaced or closed leaves none but whom the caller knows of (#384, the scenarios).
    pub fn holders(&self) -> usize {
        Arc::strong_count(&self.shared)
    }

    /// Changes each time a picture is decoded.
    pub fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }

    /// Ready when `generation` is not `seen` any more (a picture was made, by the first pass or later: one left out for the budget and asked for, one dropped for room and made again,
    /// one made of an SVG, one the browser made smaller): the editor waits for it for as long as the document is open and draws again then, with no timer running meanwhile (#384).
    pub fn changed(&self, seen: u64) -> Changed {
        Changed { shared: self.shared.clone(), seen }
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
    #[cfg(any(headless_export, target_family = "wasm", target_os = "ios", target_os = "android"))]
    pub fn wait_all(&self) {
        let mut state = self.lock();
        while self.threaded
            && (state.prepared_count < state.media.len()
                || state.pictures.values().any(|p| matches!(p, Picture::Queued | Picture::Decoding))
                || state.svg_jobs.values().any(|j| matches!(j, SvgJob::Running)))
        {
            let (guard, timeout) = self.shared.changed.wait_timeout(state, std::time::Duration::from_secs(8)).unwrap_or_else(|e| e.into_inner());
            state = guard;
            if timeout.timed_out() {
                let count = |f: fn(&Picture) -> bool| state.pictures.values().filter(|p| f(p)).count();
                log::warn!("wait_all has waited 8 s: prepared {}/{} queued {} decoding {} deferred {} done {} failed {} queue {} svg_running {}", state.prepared_count, state.media.len(),
                    count(|p| matches!(p, Picture::Queued)), count(|p| matches!(p, Picture::Decoding)), count(|p| matches!(p, Picture::Deferred)), count(|p| matches!(p, Picture::Done)), count(|p| matches!(p, Picture::Failed)),
                    state.queue.len(), state.svg_jobs.values().filter(|j| matches!(j, SvgJob::Running)).count());
            }
        }
    }

    /// Wait until every picture is decoded, as for printing and the export (they draw each picture once, and cannot draw it again when it is decoded): the pictures left `Deferred`
    /// are asked for here and decoded, whatever pixels are held (they let their pixels go when drawn). The workers of the first pass are gone when the queue was empty (as in
    /// `decoded`): one more takes them.
    #[cfg(any(headless_export, target_family = "wasm", target_os = "ios", target_os = "android"))]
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
#[derive(Clone, Copy)]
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
    // Fallback decrement on panic; normal returns decrement while holding `shared.state` so `ensure_workers` never sees a dying worker as active.
    struct PanicWorkerGuard<'a>(&'a Shared);
    impl Drop for PanicWorkerGuard<'_> {
        fn drop(&mut self) {
            let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
            state.active_workers = state.active_workers.saturating_sub(1);
        }
    }
    let panic_guard = PanicWorkerGuard(shared);
    let renderer = gpui_kit::SvgRenderer::new(Arc::new(()));
    let lock = || shared.state.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let (media, already_done) = {
            let mut state = lock();
            if state.next_prepare >= state.media.len() {
                break;
            }
            let index = state.next_prepare;
            state.next_prepare += 1;
            let m = &state.media[index];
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
                    // (Left to GPUI: the slide's pictures may be all there is to wait for now.)
                    shared.bump();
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
                        shared.bump();
                        shared.changed.notify_all();
                        continue;
                    }
                    state.demanded.remove(&id);
                    state.pictures.insert(id, Picture::Decoding);
                    break (id, state.prepared[&id].0.clone());
                }
                let State { queue, pictures, .. } = &mut *state;
                queue.retain(|id| matches!(pictures.get(id), Some(Picture::Queued)));
                let preparing = state.prepared_count < state.media.len();
                if state.queue.is_empty() && !preparing {
                    state.active_workers = state.active_workers.saturating_sub(1);
                    std::mem::forget(panic_guard);
                    return;
                }
                if !preparing {
                    // Queued media that is not a picture.
                    let rest: Vec<MediaId> = state.queue.drain(..).collect();
                    for id in rest {
                        state.pictures.insert(id, Picture::Failed);
                    }
                    state.active_workers = state.active_workers.saturating_sub(1);
                    shared.bump();
                    shared.changed.notify_all();
                    std::mem::forget(panic_guard);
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
        shared.bump();
        shared.changed.notify_all();
    }
}

impl State {
    /// What asks for the pictures of `slide` before any draw of them (a thumbnail, the slide gone to) says how big they are shown, for those no one told of: a picture put in after the
    /// document was opened has no hint, and was decoded at its own size (8000 x 5000: 160 MB) when a thumbnail asked before the slide was drawn (#450).
    fn note_slide(&mut self, slide: &Slide) {
        let mut hints = Vec::new();
        slide_hints(slide, ibis_office_base::picture_cache::display_scale(), &mut hints);
        let told: std::collections::HashSet<MediaId> = hints.iter().map(|(id, _)| *id).filter(|id| self.shown.contains_key(id)).collect();
        for (id, hint) in hints.into_iter().filter(|(id, _)| !told.contains(id)) {
            let entry = self.shown.entry(id).or_insert((0, 0));
            *entry = (entry.0.max(hint.0), entry.1.max(hint.1));
        }
    }

    /// The size `id` is stored at, from its header (JPEG, PNG, GIF, bitmap and TIFF).
    fn natural_size(&mut self, id: MediaId) -> Option<(u32, u32)> {
        if let Some(known) = self.natural.get(&id) {
            return *known;
        }
        let size = self.prepared.get(&id).and_then(|(image, source)| match source {
            Some((encoding, bytes)) => header_size(*encoding, bytes),
            // A bitmap or a TIFF has no `Encoding` (`bitmap_kind`): its size is read from the header the `image` crate reads.
            None => bitmap_size(image.format, &image.bytes),
        });
        // K0298: a picture over the limit is never held bigger than the limit (it is read shrunk to `fit_within`): that is the size it has here, or a draw bigger than it would ask
        // for it again and again (`note_shown`).
        let size = size.map(|(w, h)| ibis_formats::image_limit::fit_within(w, h));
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

/// The format of a picture of IMAGE (`web_image`) as the preload knows it; `None` for the formats that are decoded via `bitmap_kind` or as they are (BMP, TIFF, ICO).
pub(crate) fn encoding_of(format: gpui_kit::ImageFormat) -> Option<Encoding> {
    match format {
        gpui_kit::ImageFormat::Png => Some(Encoding::Png),
        gpui_kit::ImageFormat::Jpeg => Some(Encoding::Jpeg),
        gpui_kit::ImageFormat::Gif => Some(Encoding::Gif),
        gpui_kit::ImageFormat::Webp => Some(Encoding::Webp),
        _ => None,
    }
}

/// The kinds the preload reads shrunk that are not an `Encoding` (a bitmap and a TIFF: they are not embedded in SVG, only decoded): `ibis-pixels` reads their rows one at a time.
fn bitmap_kind(format: gpui_kit::ImageFormat) -> Option<crate::shrink_decode::Kind> {
    match format {
        gpui_kit::ImageFormat::Bmp => Some(crate::shrink_decode::Kind::Bmp),
        gpui_kit::ImageFormat::Tiff => Some(crate::shrink_decode::Kind::Tiff),
        _ => None,
    }
}

/// The size of a bitmap or a TIFF from its header; `None` for any other format.
fn bitmap_size(format: gpui_kit::ImageFormat, bytes: &[u8]) -> Option<(u32, u32)> {
    bitmap_kind(format)?;
    let format = if format == gpui_kit::ImageFormat::Bmp { image::ImageFormat::Bmp } else { image::ImageFormat::Tiff };
    image::ImageReader::with_format(std::io::Cursor::new(bytes), format).into_dimensions().ok().filter(|&(w, h)| w > 0 && h > 0)
}

/// The size a picture of IMAGE is stored at, from its header (JPEG, PNG, GIF): what the cell lays it out by, whatever size it is decoded at.
pub(crate) fn stored_size(format: gpui_kit::ImageFormat, bytes: &[u8]) -> Option<(u32, u32)> {
    header_size(encoding_of(format)?, bytes)
}

/// The size a picture of IMAGE is made at to be shown at `shown`: `None` when it is not to be made smaller (not a kind that is, not smaller than it is, or the shrinking turned off).
pub(crate) fn shown_target(format: gpui_kit::ImageFormat, bytes: &[u8], shown: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let shown = shown?;
    if crate::picture_cache::downscale() != crate::picture_cache::Downscale::Cpu || !crate::picture_cache::shown_size_decode() {
        return None;
    }
    match encoding_of(format) {
        Some(encoding) => header_size(encoding, bytes),
        None => bitmap_size(format, bytes),
    }
    .and_then(|natural| cover_target(natural, shown))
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

/// The size of a JPEG, PNG, GIF or WebP from its header.
fn header_size(encoding: Encoding, bytes: &[u8]) -> Option<(u32, u32)> {
    let format = match encoding {
        Encoding::Jpeg => image::ImageFormat::Jpeg,
        Encoding::Png => image::ImageFormat::Png,
        Encoding::Gif => image::ImageFormat::Gif,
        Encoding::Webp => image::ImageFormat::WebP,
        _ => return None,
    };
    image::ImageReader::with_format(std::io::Cursor::new(bytes), format).into_dimensions().ok().filter(|&(w, h)| w > 0 && h > 0)
}

/// The size a picture of `natural` is made at to be drawn at `shown` (device pixels): `ibis_pixels::cover_target`, the one rule.
fn cover_target(natural: (u32, u32), shown: (u32, u32)) -> Option<(u32, u32)> {
    ibis_pixels::cover_target(natural, shown)
}

/// The key of the picture made of the SVG `id` for the size `shown` (the same SVG at another size is another picture; `None` is the SVG at its own size).
pub(crate) fn svg_key(id: u64, shown: Option<(u32, u32)>) -> u64 {
    let font_gen = gpui_kit::svg_fonts_generation();
    match (shown, font_gen) {
        (None, 0) => id,
        _ => {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (id, shown, font_gen).hash(&mut hasher);
            hasher.finish()
        }
    }
}

/// Whether GPUI's own loading is not for the picture in `bytes`: a JPEG of four components (it makes plain colours of the inks, #450), or one over the limit (it is only read shrunk, K0298, K0304).
fn only_here(bytes: &[u8]) -> bool {
    crate::cmyk_jpeg::is_cmyk(bytes) || !ibis_formats::image_limit::bytes_within(bytes)
}

/// Whether the first frame of the GIF in `bytes` can be read (a drawing that is done once says when a picture is not in it: `drawn_once`).
pub(crate) fn gif_opens(bytes: &[u8]) -> bool {
    use image::AnimationDecoder as _;
    image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).is_ok_and(|gif| gif.into_frames().next().is_some_and(|frame| frame.is_ok()))
}

/// `rasterize_svg` on the caller's thread: for an export, which draws each page once (`Resources::svg_picture_shown`).
pub(crate) fn rasterize_svg_now(image: &Arc<Image>, shown: Option<(u32, u32)>) -> Result<Arc<RenderImage>, String> {
    rasterize_svg(image, shown, gpui_kit::SvgRenderer::new(Arc::new(())))
}

/// An SVG rasterized: at the size it is shown at (`shown`, device pixels) in its own shape when that is known (its size is the SVG's own, `ParsedSvg::size`), else as GPUI does (at its own
/// size, twice). The raster is a picture of the body made here, in the one place that makes them.
fn rasterize_svg(image: &Arc<Image>, shown: Option<(u32, u32)>, renderer: gpui_kit::SvgRenderer) -> Result<Arc<RenderImage>, String> {
    // K0298: stays: an SVG declares no size of pixels, so it passes, and its raster is the size shown.
    if !ibis_formats::image_limit::bytes_within(&image.bytes) {
        return Err("the picture is larger than 16384 pixels on a side".to_string());
    }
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
    // The app's one gate, on the size the header declares, before anything is decoded (every way below, the shrinking ones and GPUI's whole decoding, comes after it). K0298: a PNG
    // or a JPEG over the limit passes when its data can fill its size, and is read shrunk to fit the limit (never decoded whole: the end of this function).
    if !ibis_formats::image_limit::bytes_readable(&image.bytes) {
        return Err("the picture is larger than 16384 pixels on a side".to_string());
    }
    let over = ibis_formats::image_limit::declared_size(&image.bytes).filter(|&(w, h)| !ibis_formats::image_limit::within(w, h));
    let target = match over {
        Some(own) => {
            // Asked for no size: the size it is shown at when that is known (`cover_target`, the one rule), else its own; never more than the limit.
            let (w, h) = target.or_else(|| shown.and_then(|shown| cover_target(own, shown))).unwrap_or(own);
            Some(ibis_formats::image_limit::fit_within(w, h))
        }
        None => target,
    };
    // A vector picture has no size of its own to shrink from: it is made at the size it is shown at (`rasterize_svg`).
    if matches!(source, Some((Encoding::Svg, _))) && shown.is_some() && crate::picture_cache::downscale() == crate::picture_cache::Downscale::Cpu && crate::picture_cache::shown_size_decode() {
        return rasterize_svg(image, shown, renderer);
    }
    // Four-component CMYK/YCCK JPEG: decode directly via `cmyk_jpeg` (DCT-scaled when `target` is given, preserving ICC/user CMYK converter without an intermediate full-size PNG, #369).
    if matches!(image.format, ImageFormat::Jpeg) && crate::cmyk_jpeg::is_cmyk(&image.bytes) {
        let bytes: Arc<[u8]> = Arc::from(&image.bytes[..]);
        if let Some(frames) = cmyk_jpeg_frames(&bytes, target) {
            let reload: Arc<dyn Fn() -> Option<smallvec::SmallVec<[image::Frame; 1]>> + Send + Sync> = Arc::new(move || cmyk_jpeg_frames(&bytes, target));
            return Ok(Arc::new(RenderImage::new_releasable(frames, reload)));
        }
    }
    // (In the browser's build the browser shrinks JPEG, PNG, WebP and single-frame GIF via `browser_shrink`: only animated GIF, and the JPEG and PNG of a page drawn once (K0304), are shrunk here.)
    if let (Some(target), Some((encoding, bytes))) = (target, source) {
        let kind = match encoding {
            Encoding::Jpeg => Some(crate::shrink_decode::Kind::Jpeg),
            Encoding::Png => Some(crate::shrink_decode::Kind::Png),
            #[cfg(not(target_family = "wasm"))]
            Encoding::Webp => Some(crate::shrink_decode::Kind::Webp),
            Encoding::Gif => Some(crate::shrink_decode::Kind::Gif),
            _ => None,
        };
        if let Some(kind) = kind {
            // A GIF that plays and is too big to hold in all its frames (over `STREAM_OVER_BYTES` of pixels) is read one frame at a time, when each is shown.
            if kind == crate::shrink_decode::Kind::Gif {
                if let Some(image) = streamed_gif(&bytes, target) {
                    return Ok(Arc::new(image));
                }
            }
            if let Some(frames) = shrunk_frames(&bytes, kind, target) {
                // Releasable as GPUI's own: the pixels go from the CPU once they are in the atlas and are made again, at this size, when they are asked for.
                let reload: Arc<dyn Fn() -> Option<smallvec::SmallVec<[image::Frame; 1]>> + Send + Sync> = Arc::new(move || shrunk_frames(&bytes, kind, target));
                return Ok(Arc::new(RenderImage::new_releasable(frames, reload)));
            }
        }
    }
    // A bitmap or a TIFF has no `Encoding`: its kind is the image's own format.
    if let (Some(target), Some(kind)) = (target, bitmap_kind(image.format)) {
        let bytes: Arc<[u8]> = Arc::from(&image.bytes[..]);
        if let Some(frames) = shrunk_frames(&bytes, kind, target) {
            let reload: Arc<dyn Fn() -> Option<smallvec::SmallVec<[image::Frame; 1]>> + Send + Sync> = Arc::new(move || shrunk_frames(&bytes, kind, target));
            return Ok(Arc::new(RenderImage::new_releasable(frames, reload)));
        }
    }
    let _ = target;
    if over.is_some() {
        // K0298: a picture over the limit is never decoded whole (GPUI's decoding): it was read shrunk above, or it is not read.
        return Err("the picture is larger than 16384 pixels on a side and could not be read shrunk".to_string());
    }
    image.to_releasable_image_data(renderer).map_err(|e| e.to_string())
}

/// MIME type for the browser's `createImageBitmap` shrink path (`preload` and `web_image` share this one table, #369).
#[cfg(any(target_family = "wasm", test))]
pub(crate) fn browser_shrink_mime(encoding: Encoding, bytes: &[u8]) -> Option<&'static str> {
    // K0304: one over the limit is never decoded whole, by the browser neither (it is read shrunk here, `decode_at`).
    if !ibis_formats::image_limit::bytes_within(bytes) {
        return None;
    }
    match encoding {
        // (The browser makes plain colours of the inks: a four-component JPEG is decoded here, #450.)
        Encoding::Jpeg if crate::cmyk_jpeg::is_cmyk(bytes) => None,
        Encoding::Jpeg => Some("image/jpeg"),
        Encoding::Png => Some("image/png"),
        Encoding::Webp => Some("image/webp"),
        // A GIF of one frame is one picture for the browser; a GIF that plays is shrunk frame by frame (`decode_at`).
        Encoding::Gif if gif_frame_count(bytes) == 1 => Some("image/gif"),
        _ => None,
    }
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

/// The pixels of all the frames of a GIF that plays, over which it is read one frame at a time (see `streamed_gif`): 1 MB.
const STREAM_OVER_BYTES: u64 = 1 << 20;

/// A GIF that plays whose frames at `target` together are over `STREAM_OVER_BYTES`: an image that keeps no frame and makes the one that is shown when it is asked for (`GifStream`). `None`
/// for a smaller one (all its frames are held, as before), a GIF of one frame, or one that cannot be walked.
fn streamed_gif(bytes: &Arc<[u8]>, target: (u32, u32)) -> Option<RenderImage> {
    let stream = ibis_pixels::GifStream::open(bytes.clone(), target).ok()?;
    let (w, h) = stream.size();
    if stream.len() < 2 || (stream.len() as u64) * (w as u64) * (h as u64) * 4 <= STREAM_OVER_BYTES {
        return None;
    }
    let sizes = (0..stream.len()).map(|_| (w, h)).collect();
    let delays = stream.delays().iter().copied().collect();
    Some(RenderImage::new_streamed(
        sizes,
        delays,
        Arc::new(move |index| {
            let frame = stream.frame(index)?;
            let (delay, mut rgba) = (frame.delay(), frame.into_buffer());
            for pixel in rgba.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            Some(image::Frame::from_parts(rgba, 0, 0, delay))
        }),
    ))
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
            shared.bump();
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

/// Decode a four-component CMYK/YCCK JPEG into a BGRA GPUI frame (DCT-scaled when `target` is `Some`, #369).
fn cmyk_jpeg_frames(bytes: &[u8], target: Option<(u32, u32)>) -> Option<smallvec::SmallVec<[image::Frame; 1]>> {
    let converter = ibis_office_base::cmyk::converter();
    let mut rgba = match target {
        // (Never whole when it is over the limit, K0298.)
        Some(t) => crate::cmyk_jpeg::decode_shrunk(bytes, &*converter, t)
            .or_else(|| if ibis_formats::image_limit::bytes_within(bytes) { crate::cmyk_jpeg::decode(bytes, &*converter) } else { None })?,
        None => crate::cmyk_jpeg::decode(bytes, &*converter)?,
    };
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(smallvec::smallvec![image::Frame::new(rgba)])
}

/// The picture GPUI draws for `media`, if it can draw one.
fn prepare(media: &Media) -> Option<Prepared> {
    // Keep four-component CMYK JPEGs as raw JPEG here so `decode_at` can DCT-downscale them at `target` size (#369);
    // SVG-wrapped callers convert on demand via `ensure_svg_compatible_source`.
    let (format, bytes) = if media.format == MediaFormat::Jpeg {
        (ImageFormat::Jpeg, ibis_formats::photo::as_stored(media.format, &media.data))
    } else {
        decode(media)?
    };
    // The one gate (K0298: a PNG or a JPEG over the limit is read shrunk, `decode_at`).
    if !ibis_formats::image_limit::bytes_readable(&bytes) {
        return None;
    }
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

/// `source` as what wraps the picture in SVG (to turn, cut or recolour it) takes it. The SVG renderer decodes it whole, so a picture over the limit is given as a PNG of itself read
/// shrunk to fit the limit (K0298); `None` for one the gate refuses.
pub(crate) fn svg_source(source: (Encoding, Arc<[u8]>)) -> Option<(Encoding, Arc<[u8]>)> {
    if ibis_formats::image_limit::bytes_within(&source.1) {
        return Some(ensure_svg_compatible_source(source));
    }
    use image::ImageEncoder as _;
    // The one reader (it asks the one gate: a bomb is refused), then a PNG of what it made.
    let small = ibis_pixels::read_at(&source.1, None).ok()?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(small.as_raw(), small.width(), small.height(), image::ExtendedColorType::Rgba8).ok()?;
    Some((Encoding::Png, png.into()))
}

/// Convert a four-component CMYK/YCCK JPEG source into an RGB PNG for SVG embedding (when wrapped in `<svg><image ...>`).
pub(crate) fn ensure_svg_compatible_source(source: (Encoding, Arc<[u8]>)) -> (Encoding, Arc<[u8]>) {
    if source.0 == Encoding::Jpeg {
        if let Some(png) = crate::cmyk_jpeg::as_png(&source.1) {
            return (Encoding::Png, Arc::from(png));
        }
    }
    source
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
        MediaFormat::Jpeg => match crate::cmyk_jpeg::as_png(&media.data) {
            Some(png) => Some((ImageFormat::Png, Arc::from(png))),
            None => Some((ImageFormat::Jpeg, media.data.clone())),
        },
        _ => Some((image_format(media.format)?, media.data.clone())),
    }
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
    /// The thread that decoded it (not the window's, but in the browser).
    pub thread: std::thread::ThreadId,
}

static DECODE_LOG: Mutex<Vec<DecodeRecord>> = Mutex::new(Vec::new());

fn record_decode(natural: Option<(u32, u32)>, target: Option<(u32, u32)>) {
    let mut log = DECODE_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if log.len() < 100_000 {
        log.push(DecodeRecord { natural, target, thread: std::thread::current().id() });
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
    // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
    fn blocks(out: &mut Vec<(MediaId, (u32, u32))>, list: &[Block], scale: f32) {
        for block in list {
            match block {
                Block::Paragraph(paragraph) => {
                    for run in &paragraph.runs {
                        match &run.kind {
                            FlowRunKind::Picture { media, size, look } => {
                                let mut p = ibis_doc_model::Picture::new(*media);
                                p.crop = look.crop;
                                picture_hint(out, &p, size.width, size.height, scale);
                            }
                            FlowRunKind::Shape(s) => shape_hint(out, s, scale),
                            _ => {}
                        }
                    }
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        blocks(out, &cell.blocks, scale);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for slide in &presentation.slides {
        slide_hints(slide, scale, &mut out);
    }
    if let Some(flow) = &presentation.flow {
        for list in [&flow.body, &flow.header, &flow.footer, &flow.header_first, &flow.footer_first, &flow.header_even, &flow.footer_even] {
            blocks(&mut out, list, scale);
        }
        for note in flow.footnotes.iter().chain(&flow.endnotes) {
            blocks(&mut out, &note.blocks, scale);
        }
    }
    out
}

fn picture_hint(out: &mut Vec<(MediaId, (u32, u32))>, picture: &ibis_doc_model::Picture, width: i64, height: i64, scale: f32) {
    let device = |emu: i64, visible: f64| ((emu.max(0) as f64 / 9525.0 * f64::from(scale) / visible).ceil().min(65535.0) as u32).max(1);
    let visible = |a: i32, b: i32| (1.0 - (a as f64 + b as f64) / 100_000.0).max(0.01);
    let (vw, vh) = (visible(picture.crop.left, picture.crop.right), visible(picture.crop.top, picture.crop.bottom));
    out.push((picture.media, (device(width, vw), device(height, vh))));
}

fn shape_hint(out: &mut Vec<(MediaId, (u32, u32))>, shape: &Shape, scale: f32) {
    if let ShapeKind::Picture(p) = &shape.kind {
        picture_hint(out, p, shape.frame.width, shape.frame.height, scale);
    }
}

/// How big each picture of `slide` is drawn at 100 % zoom, in device pixels.
fn slide_hints(slide: &Slide, scale: f32, out: &mut Vec<(MediaId, (u32, u32))>) {
    for shape in slide.backdrop.iter().chain(&slide.shapes) {
        shape_hint(out, shape, scale);
    }
}

pub fn slide_media(slide: &Slide, out: &mut Vec<MediaId>) {
    fill_media(&slide.background, out);
    for shape in slide.backdrop.iter().chain(&slide.shapes).chain(&slide.notes_shapes) {
        shape_media(shape, out);
    }
}

/// Fast check for whether `slide` references any media at all (avoids probing text/solid-shape slides; K0254).
pub(crate) fn slide_has_media(slide: &Slide) -> bool {
    let mut media = Vec::new();
    slide_media(slide, &mut media);
    !media.is_empty()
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
        let media: Vec<MediaId> = preload.lock().media.iter().map(|m| m.id).collect();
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

    /// A GIF that plays with frames over 1 MB together is read one frame at a time: the image keeps none, gives each frame (BGRA) when asked, and a small one keeps all of them.
    #[test]
    fn a_big_animation_is_streamed_and_a_small_one_is_held() {
        let gif = |n: usize| -> Arc<[u8]> {
            let mut out = Vec::new();
            {
                let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
                for k in 0..n {
                    let buffer = image::RgbaImage::from_pixel(200, 100, image::Rgba([k as u8 * 3, 0, 255 - k as u8 * 3, 255]));
                    encoder.encode_frame(image::Frame::new(buffer)).unwrap();
                }
            }
            Arc::from(out)
        };
        assert!(streamed_gif(&gif(10), (100, 50)).is_none(), "10 frames of 100 x 50 are 200 KB: held");
        let image = streamed_gif(&gif(60), (100, 50)).expect("60 frames of 100 x 50 are 1.2 MB: streamed");
        assert!(image.is_releasable() && !image.holds_pixels());
        assert_eq!(image.frame_count(), 60);
        for k in [0usize, 5, 59, 2] {
            let pixels = image.pixels(k).expect("a frame");
            assert_eq!(pixels.len(), 100 * 50 * 4);
            // BGRA: blue first, red third.
            assert_eq!((pixels[0], pixels[2]), (255 - k as u8 * 3, k as u8 * 3), "frame {k}");
        }
        assert!(image.pixels(60).is_none());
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

    /// A waker that counts its wakes.
    struct Count(std::sync::atomic::AtomicUsize);
    impl std::task::Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// #384 T16: the browser's preload (no threads: `start_with(.., false)`) is watched for as long as it lives, not until its first pictures are made (`finished`): what waits on
    /// `changed` is woken when a picture is made later (the browser's resizing, `browser_shrink`, ends with `bump`), and is not woken while nothing is made.
    #[test]
    fn issue384_the_browser_preload_is_watched_after_the_first_pictures() {
        use std::future::Future as _;
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = Presentation::new();
        presentation.add_media(MediaFormat::Png, solid_png([200, 30, 30]));
        let preload = Preload::start_with(&presentation, false);
        assert!(preload.finished(), "nothing being made: the first pictures are over");
        let count = Arc::new(Count(std::sync::atomic::AtomicUsize::new(0)));
        let waker = std::task::Waker::from(count.clone());
        let mut task = std::task::Context::from_waker(&waker);
        let seen = preload.generation();
        let mut changed = Box::pin(preload.changed(seen));
        assert!(changed.as_mut().poll(&mut task).is_pending(), "nothing made: still waiting");
        assert!(changed.as_mut().poll(&mut task).is_pending());
        assert_eq!(count.0.load(Ordering::SeqCst), 0, "not woken while nothing is made");
        // A picture made later (what the browser's resizing does when it ends).
        preload.shared.bump();
        assert_eq!(count.0.load(Ordering::SeqCst), 1, "woken once when a picture is made");
        assert_eq!(changed.as_mut().poll(&mut task), std::task::Poll::Ready(seen + 1), "and ready with the new generation");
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

    /// image-limit S2b: a bitmap (it has no `Encoding`) is also first decoded at the size it is shown at, its rows read one at a time (`ibis-pixels`): 2000 x 1500 shown in 100 x 75 at the scale 2 is made at 200 x 150.
    #[test]
    fn a_bitmap_is_first_decoded_at_the_size_shown() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let big = {
            let raw: Vec<u8> = (0..2000 * 1500).flat_map(|_| [200u8, 30, 30]).collect();
            let mut bmp = Vec::new();
            image::codecs::bmp::BmpEncoder::new(&mut bmp).encode(&raw, 2000, 1500, image::ExtendedColorType::Rgb8).unwrap();
            bmp
        };
        let mut presentation = Presentation::new();
        let media = presentation.add_media(MediaFormat::Bmp, big);
        let mut slide = ibis_doc_model::Slide::new(ibis_doc_model::SlideId(1));
        slide.shapes.push(ibis_doc_model::Shape::new(ibis_doc_model::ShapeId(1), ibis_doc_model::EmuRect::new(0, 0, 9525 * 100, 9525 * 75), ibis_doc_model::ShapeKind::Picture(ibis_doc_model::Picture::new(media))));
        presentation.slides.push(slide);
        crate::picture_cache::set_display_scale(2.0);
        clear_decode_log();
        let preload = Preload::start_with(&presentation, false);
        let image = preload.decoded(media).expect("decodable").expect("decoded at once");
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (200, 150), "a bitmap is decoded at the size shown, not at its own 2000 x 1500");
        assert_eq!(decode_log().last().map(|d| (d.natural, d.target)), Some((Some((2000, 1500)), Some((200, 150)))));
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

    /// #369 T218: a WebP is first decoded at the size it is shown at via `ibis-pixels` streaming shrink (`header_size` + `decode_at`),
    /// and `stored_size` / `shown_target` / `decode_shown` (`encoding_of`) also cover WebP.
    #[test]
    fn issue369_webp_is_first_decoded_at_the_size_shown() {
        let _turn = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let big = {
            use image::ImageEncoder as _;
            let raw: Vec<u8> = (0..2000 * 1500).flat_map(|_| [40u8, 120, 220, 255]).collect();
            let mut webp = Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut webp).write_image(&raw, 2000, 1500, image::ExtendedColorType::Rgba8).unwrap();
            webp
        };
        // `encoding_of` + `header_size` -> `stored_size` / `shown_target` / `decode_shown`.
        assert_eq!(encoding_of(gpui_kit::ImageFormat::Webp), Some(Encoding::Webp));
        assert_eq!(header_size(Encoding::Webp, &big), Some((2000, 1500)));
        assert_eq!(stored_size(gpui_kit::ImageFormat::Webp, &big), Some((2000, 1500)));
        assert_eq!(shown_target(gpui_kit::ImageFormat::Webp, &big, Some((200, 150))), Some((200, 150)));
        let shown = decode_shown(gpui_kit::ImageFormat::Webp, &big, Some((200, 150)), gpui_kit::SvgRenderer::new(Arc::new(()))).expect("decode_shown webp");
        assert_eq!((shown.size(0).width.0, shown.size(0).height.0), (200, 150), "decode_shown shrinks WebP to target");

        // Embedded presentation/document media preload path.
        let mut presentation = Presentation::new();
        let media = presentation.add_media(MediaFormat::Webp, big);
        let mut slide = ibis_doc_model::Slide::new(ibis_doc_model::SlideId(1));
        slide.shapes.push(ibis_doc_model::Shape::new(ibis_doc_model::ShapeId(1), ibis_doc_model::EmuRect::new(0, 0, 9525 * 100, 9525 * 75), ibis_doc_model::ShapeKind::Picture(ibis_doc_model::Picture::new(media))));
        presentation.slides.push(slide);
        let prev_scale = crate::picture_cache::display_scale();
        crate::picture_cache::set_display_scale(2.0);
        clear_decode_log();
        let preload = Preload::start_with(&presentation, false);
        let image = preload.decoded(media).expect("decodable").expect("decoded at once");
        crate::picture_cache::set_display_scale(prev_scale);
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (200, 150), "WebP is decoded at the size shown (200x150), not at its own 2000x1500");
        assert_eq!(decode_log().last().map(|d| (d.natural, d.target)), Some((Some((2000, 1500)), Some((200, 150)))));
    }

    /// #369 T218: Web `browser_shrink` MIME mapping includes WebP alongside JPEG, PNG, and single-frame GIF (and refuses SVG).
    #[test]
    fn issue369_webp_uses_browser_shrink_mime_on_web() {
        assert_eq!(browser_shrink_mime(Encoding::Webp, b"RIFF\x00\x00\x00\x00WEBPVP8L"), Some("image/webp"));
        assert_eq!(browser_shrink_mime(Encoding::Jpeg, &[]), Some("image/jpeg"));
        assert_eq!(browser_shrink_mime(Encoding::Png, &[]), Some("image/png"));
        assert_eq!(browser_shrink_mime(Encoding::Svg, b"<svg/>"), None);
    }

    /// K0298: a turned, cut or recoloured picture is wrapped in SVG, whose renderer decodes it whole: one over the limit is given as a PNG that fits the limit, with its pixels; a bomb is
    /// given as nothing; one inside the limit is given as it is.
    #[test]
    fn k0298_the_svg_road_gets_a_picture_over_the_limit_shrunk() {
        let sample = |name: &str| -> Arc<[u8]> { std::fs::read(format!("{}/../../test/fixtures/office-truth/k0298-big-pictures/{name}", env!("CARGO_MANIFEST_DIR"))).expect("the sample (make.py)").into() };
        let (encoding, bytes) = svg_source((Encoding::Jpeg, sample("wide-17000x120.jpg"))).expect("read shrunk");
        assert_eq!(encoding, Encoding::Png);
        let small = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(small.dimensions(), (16384, 116));
        let first = small.get_pixel(1024, 58).0;
        assert!((0..3).all(|c| first[c].abs_diff([230u8, 30, 30][c]) <= 8), "the first band's red: {first:?}");
        assert!(svg_source((Encoding::Png, sample("bomb-1000000-square.png"))).is_none());
        use image::ImageEncoder as _;
        let mut inside = Vec::new();
        image::codecs::png::PngEncoder::new(&mut inside).write_image(&[1u8, 2, 3], 1, 1, image::ExtendedColorType::Rgb8).unwrap();
        let inside: Arc<[u8]> = inside.into();
        assert!(svg_source((Encoding::Png, inside.clone())).is_some_and(|(e, b)| e == Encoding::Png && Arc::ptr_eq(&b, &inside)));
    }

    /// #369 T218: a WebP declaring > 16384 on a side is refused by `decode_at` before decoding.
    #[test]
    fn issue369_webp_over_limit_is_refused_before_decoding() {
        use image::ImageEncoder as _;
        // Valid 1x1 VP8L chunk wrapped after a VP8X header declaring 16385 x 16385 (width-1 = height-1 = 16384 = 0x004000).
        let mut tiny = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut tiny).write_image(&[1u8, 2, 3, 255], 1, 1, image::ExtendedColorType::Rgba8).unwrap();
        let vp8l_chunk = &tiny[12..]; // "VP8L" + size + payload (+ optional pad)
        let mut body = Vec::new();
        body.extend_from_slice(b"WEBP");
        body.extend_from_slice(b"VP8X");
        body.extend_from_slice(&10u32.to_le_bytes());
        body.extend_from_slice(&[0, 0, 0, 0]);
        body.extend_from_slice(&[0x00, 0x40, 0x00]); // width - 1 = 16384 -> 16385
        body.extend_from_slice(&[0x00, 0x40, 0x00]); // height - 1 = 16384 -> 16385
        body.extend_from_slice(vp8l_chunk);
        let mut hdr = Vec::new();
        hdr.extend_from_slice(b"RIFF");
        hdr.extend_from_slice(&(body.len() as u32).to_le_bytes());
        hdr.extend_from_slice(&body);
        assert_eq!(header_size(Encoding::Webp, &hdr), Some((16385, 16385)));
        let image = Arc::new(Image::from_bytes(ImageFormat::Webp, hdr.clone()));
        let err = decode_at(&image, Some((Encoding::Webp, Arc::from(hdr))), Some((200, 200)), Some((200, 200)), gpui_kit::SvgRenderer::new(Arc::new(()))).unwrap_err();
        assert!(err.contains("16384"), "expected 16384 limit error, got: {err}");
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

    #[cfg(headless_export)]
    #[test]
    fn issue450_a_picture_put_in_later_is_decoded_at_the_size_shown_when_a_thumbnail_asks_first() {
        let _lock = crate::preload::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut presentation = with_one_picture();
        let preload = Preload::for_presentation(&Presentation::default());
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2000, 1000).write_to(&mut png, image::ImageFormat::Png).expect("a png");
        let media = ibis_doc_model::Media { id: MediaId(7), format: MediaFormat::Png, data: png.into_inner().into() };
        presentation.media.push(media.clone());
        preload.add_inserted(media);
        assert!(!preload.slide_ready_asking(presentation.slides.last().expect("its slide")));
        preload.wait_all();
        let held = preload.decoded(MediaId(7)).expect("decoded here").expect("ready").size(0);
        assert!(held.width.0 >= 100 && held.width.0 < 2000, "{held:?}");
    }

    #[test]
    fn a_scale_that_is_not_one_or_more_is_left_out() {
        let before = ibis_office_base::picture_cache::display_scale();
        assert!(!ibis_office_base::picture_cache::set_display_scale(0.0));
        assert!(!ibis_office_base::picture_cache::set_display_scale(f32::NAN));
        assert_eq!(ibis_office_base::picture_cache::display_scale(), before);
    }
}
