// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one kind of cache for the pictures of every file format (GitHub issue #323, revision 3 of its test design): the rotated, cut, recoloured and scaled
//! ones, the rasterized SVG ones and the frames of a GIF of an Office document (docx, xlsx, pptx), and the pictures of the pages of a fixed layout document
//! (`ibis-office-pdf`, which adds its page and command keys, the grey box and the biggest texture over `reserve`).
//!
//! - All of them count in **one total** (`total_bytes`) under **one limit** (`set_limit`), so that what a document makes of its pictures is bounded together,
//!   not by cache (they were unbounded before).
//! - **In use is never dropped.** A picture is in use when the frame that is being built asks for it (`begin_frame`, called when a page, a slide or a sheet is
//!   built) **or when something outside the cache still holds it** (`Arc::strong_count` above 1: the element tree that is on the screen holds its pictures,
//!   so an element GPUI does not build again for a frame, and draws as it did, keeps its pictures). Over the limit, what is not in use is dropped, the least
//!   recently used first (`insert` does it), and made again when asked for.
//! - What is dropped and has pixels in GPUI's sprite atlas is **handed back** (`take_dropped`): the one that paints takes it out of the window's atlas with
//!   `Window::drop_image`, or the texture stays on the graphics card.
//! - The bytes of a picture are those of its pixels (width x height x 4) for a decoded picture, and the length of its compressed bytes for an SVG one (a
//!   picture of text, drawn when it is needed).
//!
//! The limit is **provisional**: it is decided after measuring on each kind of machine (`scripts/pdf-cache-bench`, #323 F01).

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gpui_kit::{Image, RenderImage};

static FRAME: AtomicU64 = AtomicU64::new(1);
/// The window's scale (device pixels to a logical pixel; the bits of an `f32`): what a picture is decoded for (the size shown times this). 2 until a window says (the retina's, the factor the
/// first decode counted on before a window was asked).
static DISPLAY_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x4000_0000);

/// The scale of the window the pictures are shown in.
pub fn display_scale() -> f32 {
    f32::from_bits(DISPLAY_SCALE.load(Ordering::Relaxed))
}

/// A window says its scale (the editor does at each frame and when it loads a file). A scale that is not a number of 1 or more is left out. Whether it changed.
pub fn set_display_scale(scale: f32) -> bool {
    if !(scale.is_finite() && scale >= 1.0) {
        return false;
    }
    DISPLAY_SCALE.swap(scale.to_bits(), Ordering::Relaxed) != scale.to_bits()
}
static TOTAL: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(DEFAULT_LIMIT);
static DROPPED: Mutex<Vec<Arc<RenderImage>>> = Mutex::new(Vec::new());

/// What kind of machine the application runs on, for the limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    Desktop,
    Phone,
    Web,
}

/// The kind of machine this build runs on.
pub const fn current_machine() -> Machine {
    if cfg!(target_family = "wasm") {
        Machine::Web
    } else if cfg!(any(target_os = "ios", target_os = "android")) {
        Machine::Phone
    } else {
        Machine::Desktop
    }
}

/// The least a limit is: an A4 scan at 600 dpi as a texture is 140 MB, so less would make a page of a scan grey. The most: more is not a use of the memory.
pub const FLOOR: usize = 192 << 20;
pub const CEILING: usize = 4 << 30;

/// The limit of bytes of the pictures (#323 F02): from the kind of machine, the graphics memory the device offers to the application (`gpu_budget`: Metal's
/// recommended working set, DXGI's budget; `None` when it is not known) and whether the graphics memory is the main memory (`integrated`). A share of the budget (a
/// discrete card's own memory: half; the main memory shared with everything else: a quarter; a phone, which the system ends for its memory: an eighth; the browser: a
/// quarter), between `FLOOR` and `CEILING`; without a budget, a figure for the kind of machine.
///
/// **Every figure here is provisional: they are decided after measuring on each kind of machine (`scripts/pdf-cache-bench`, #323 F01).**
pub const fn limit_for(machine: Machine, gpu_budget: Option<usize>, integrated: bool) -> usize {
    let Some(budget) = gpu_budget else {
        return match machine {
            Machine::Desktop => 1024 << 20,
            Machine::Phone | Machine::Web => 384 << 20,
        };
    };
    // The shares (a half, a quarter, an eighth) are PROVISIONAL ("仮"): they are decided from the measurements of each kind of machine on a Mac and the devices
    // (`scripts/pdf-cache-bench`, #323 F01), not before.
    let share = match machine {
        Machine::Desktop => {
            if integrated {
                budget / 4
            } else {
                budget / 2
            }
        }
        Machine::Phone => budget / 8,
        Machine::Web => budget / 4,
    };
    if share < FLOOR {
        FLOOR
    } else if share > CEILING {
        CEILING
    } else {
        share
    }
}

/// The limit of bytes of the pictures of every file format before a device says what it has (provisional, see `limit_for`).
pub const DEFAULT_LIMIT: usize = limit_for(current_machine(), None, false);

/// A platform layer says the graphics memory the device offers: the limit is the figure `limit_for` gives for this machine.
pub fn set_gpu_budget(gpu_budget: usize, integrated: bool) {
    set_limit(limit_for(current_machine(), Some(gpu_budget), integrated));
}

ibis_tls::thread_local! {
    /// The window's draw that is being built has begun its frame (`begin_draw`): the elements it builds do not begin one each.
    static DRAWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The frame of a window's draw: it begins here, once, and the elements built while the guard is held (a sheet, a page, a slide's backdrop) do not begin a frame of their own
/// (`begin_frame_for_element`). A frame is what is asked for by one draw: the pictures asked for in the draw before are not dropped to make room for the ones this draw asks
/// for later (a sheet and its backdrop made two frames of one draw, and the pictures asked for by the sheet were dropped at the next draw and made again, for ever, when what a
/// sheet asks for is over the limit).
pub fn begin_draw() -> DrawFrame {
    begin_frame();
    DrawFrame(DRAWING.with(|d| d.replace(true)))
}

/// A cached view (GPUI draws its elements when it is told to, later than the draw's `begin_draw` was held, in the layout of the same draw) builds its pictures in the frame the draw
/// began: the elements it builds do not begin a frame of their own, which would make the pictures the rest of the draw asked for no longer this frame's, to be dropped and made
/// again, for ever, when they are over the limit (#392).
pub fn continue_draw() -> DrawFrame {
    DrawFrame(DRAWING.with(|d| d.replace(true)))
}

/// Held while a window's draw is built (`begin_draw`, `continue_draw`): what `DRAWING` was before is put back when it goes.
pub struct DrawFrame(bool);

impl Drop for DrawFrame {
    fn drop(&mut self) {
        DRAWING.with(|d| d.set(self.0));
    }
}

/// An element that draws pictures (a sheet, a page, a slide's backdrop) begins a frame, unless the draw it is built in has (`begin_draw`): where nothing does (the export, which draws
/// each page of its own) it is the page that is a frame.
pub fn begin_frame_for_element() {
    if !DRAWING.with(|d| d.get()) {
        begin_frame();
    }
}

/// A frame begins: what is asked for from now on is not dropped until the next frame begins.
pub fn begin_frame() {
    // `IBIS_PICTURE_LIMIT_MB` sets the limit once (for the measurements and the tests of the executable; K2 of #323).
    static ENV_LIMIT: std::sync::Once = std::sync::Once::new();
    ENV_LIMIT.call_once(|| {
        if let Some(mb) = std::env::var("IBIS_PICTURE_LIMIT_MB").ok().and_then(|v| v.parse::<usize>().ok()) {
            set_limit(mb << 20);
        }
    });
    FRAME.fetch_add(1, Ordering::Relaxed);
    heed_memory_warning();
}

/// The warnings of the system about the memory that this cache has heeded, and how many times it has shed (a cache sheds once for each).
static HEEDED_WARNINGS: AtomicU64 = AtomicU64::new(0);
static SHEDS: AtomicU64 = AtomicU64::new(0);

/// The system warned that the memory is low (`gpui_kit::gpu_memory::warn_low_memory`: iOS `didReceiveMemoryWarning`, Android `onTrimMemory`) since this was last called: the limit
/// goes to 75 % (never under `FLOOR`), a new frame begins (nothing is this frame's) and every cache drops what nothing holds the next time it is trimmed, as the fixed layout
/// viewer's cache does (`ibis_office_pdf::cache::warn_memory`). (`take_low_memory_warning` gives a warning to one asker, the viewer's cache; this asks the count.)
fn heed_memory_warning() {
    let warned = gpui_kit::gpu_memory::low_memory_warnings();
    if HEEDED_WARNINGS.swap(warned, Ordering::Relaxed) != warned {
        let limit = LIMIT.load(Ordering::Relaxed);
        LIMIT.store((limit / 4 * 3).max(FLOOR), Ordering::Relaxed);
        FRAME.fetch_add(1, Ordering::Relaxed);
        SHEDS.fetch_add(1, Ordering::Relaxed);
    }
}

/// The number of the frame that is being drawn (it goes up at each `begin_frame`).
pub fn frame() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// The bytes the pictures of all the caches take now.
pub fn total_bytes() -> usize {
    TOTAL.load(Ordering::Relaxed)
}

/// Changes the limit (it takes effect at the next insert).
pub fn set_limit(bytes: usize) {
    LIMIT.store(bytes, Ordering::Relaxed);
}

/// How the pictures are made smaller when the graphics memory is over its limit and a picture is shown smaller than it is stored (#323 (a)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downscale {
    /// Not made smaller: a picture that does not fit is left grey.
    Off,
    /// Decoded again at the size it is shown at (the JPEG by DCT scaling, the PNG row by row, then an area average).
    Cpu,
}

/// 0 off, 1 cpu, 255 not read from the environment yet.
static DOWNSCALE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(255);

/// How the pictures are made smaller now: `set_downscale`, else `IBIS_PICTURE_DOWNSCALE` (`off`, `cpu`), else the default.
pub fn downscale() -> Downscale {
    match DOWNSCALE.load(Ordering::Relaxed) {
        0 => Downscale::Off,
        1 => Downscale::Cpu,
        _ => {
            let mode = match std::env::var("IBIS_PICTURE_DOWNSCALE").ok().as_deref() {
                Some("off") => Downscale::Off,
                Some("cpu") => Downscale::Cpu,
                _ => DEFAULT_DOWNSCALE,
            };
            set_downscale(mode);
            mode
        }
    }
}

/// The way that was faster in the measurement against drawing into smaller offscreen textures and reading them back (that one was dropped; branch `win-pptx-323g-fbo`) (`tasks/benchmark/323-downscale-cpu-vs-fbo-*.tsv`).
const DEFAULT_DOWNSCALE: Downscale = Downscale::Cpu;

/// Whether a picture is decoded the first time at the size it is shown at (the window's scale times its size on the slide, page or sheet), not at its own: on (the default), or off (`IBIS_PICTURE_SHOWN_SIZE=off`,
/// or `set_shown_size_decode(false)`: the old way, every picture at its own size, for the measurements that compare the two and the tests of the limit that need pictures too big to fit). 0: not
/// read yet, 1: on, 2: off.
static SHOWN_SIZE_DECODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whether pictures are first decoded at the size shown (see `SHOWN_SIZE_DECODE`).
pub fn shown_size_decode() -> bool {
    match SHOWN_SIZE_DECODE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let on = !std::env::var("IBIS_PICTURE_SHOWN_SIZE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off"));
            SHOWN_SIZE_DECODE.store(if on { 1 } else { 2 }, Ordering::Relaxed);
            on
        }
    }
}

/// Turns the first decode at the size shown on or off (the tests do; the program reads `IBIS_PICTURE_SHOWN_SIZE`).
pub fn set_shown_size_decode(on: bool) {
    SHOWN_SIZE_DECODE.store(if on { 1 } else { 2 }, Ordering::Relaxed);
}

/// Chooses how the pictures are made smaller (the tests turn it off to go over the limit in one frame).
pub fn set_downscale(mode: Downscale) {
    DOWNSCALE.store(
        match mode {
            Downscale::Off => 0,
            Downscale::Cpu => 1,
        },
        Ordering::Relaxed,
    );
}

/// How many exports are drawing now (`unlimited`).
static UNLIMITED: AtomicUsize = AtomicUsize::new(0);

/// Held while a document is drawn to be exported or printed: every picture is drawn, none is the grey box (#323 E07).
pub struct Unlimited(());

/// An export or a print begins: the pictures it draws are not held to the limit until the guard is dropped.
pub fn unlimited() -> Unlimited {
    UNLIMITED.fetch_add(1, Ordering::Relaxed);
    Unlimited(())
}

impl Drop for Unlimited {
    fn drop(&mut self) {
        UNLIMITED.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What the pictures asked for in the frame that is being built take (#323 T-B: the grey box of what does not fit): the frame, the bytes admitted, and which pictures.
static ADMITTED: Mutex<(u64, usize, Option<std::collections::HashSet<u64>>)> = Mutex::new((0, 0, None));
/// How many pictures were turned into grey boxes in the frame that is being built, and the frame they were counted in.
static GREY_FRAME: Mutex<(u64, usize)> = Mutex::new((0, 0));

/// Whether the picture `key` (any number the caller keeps for the picture, the same for the same one) of `need` bytes is admitted to the frame that is being built: the pictures asked for
/// in a frame are admitted one after the other, in the order they are asked for, while what they take, with the offscreen passes, the vertex buffers and the back buffer that count
/// against the same limit, stays under it. A picture that does not fit is left out (the caller draws the grey box, `grey_picture`); a later one that does fit is admitted (the
/// user's decision, #323). A picture asked for again in the frame is admitted as it was, and counted once. `limit` 0 (a test turning it off) admits nothing.
pub fn admit(key: u64, need: usize) -> bool {
    admit_leaving(key, need, 0)
}

/// `admit`, leaving `reserve` bytes of the room to the pictures asked for after this one (the thumbnails leave the room the body took in the frame before, #323).
pub fn admit_leaving(key: u64, need: usize, reserve: usize) -> bool {
    // An export or a print draws every picture: the limit is for what the screen holds (#323 E07).
    if UNLIMITED.load(Ordering::Relaxed) > 0 {
        return true;
    }
    use gpui_kit::gpu_memory::{Kind, bytes_of};
    let frame = FRAME.load(Ordering::Relaxed);
    let mut admitted = ADMITTED.lock().unwrap_or_else(|e| e.into_inner());
    if admitted.0 != frame {
        *admitted = (frame, 0, Some(std::collections::HashSet::new()));
    }
    if admitted.2.as_ref().is_some_and(|set| set.contains(&key)) {
        return true;
    }
    let room = limit().saturating_sub(bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer) + reserve);
    // `IBIS_PICTURE_TRACE` says what each picture asked for in a frame came to (for finding out why one is grey).
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *TRACE.get_or_init(|| std::env::var_os("IBIS_PICTURE_TRACE").is_some()) {
        eprintln!("picture admit: frame {frame}, key {key:x}, need {need}, admitted so far {}, room {room} (limit {}, left for others {reserve}), {}", admitted.1, limit(), if admitted.1.saturating_add(need) > room { "grey" } else { "drawn" });
    }
    if admitted.1.saturating_add(need) > room {
        let mut grey = GREY_FRAME.lock().unwrap_or_else(|e| e.into_inner());
        if grey.0 != frame {
            *grey = (frame, 0);
        }
        grey.1 += 1;
        return false;
    }
    admitted.1 += need;
    admitted.2.get_or_insert_with(Default::default).insert(key);
    true
}

/// The bytes the pictures admitted in the frame that is being built take (`admit`).
pub fn admitted_bytes() -> usize {
    let admitted = ADMITTED.lock().unwrap_or_else(|e| e.into_inner());
    if admitted.0 == FRAME.load(Ordering::Relaxed) { admitted.1 } else { 0 }
}

/// How many pictures were left out (`admit`) in the frame that is being built.
pub fn grey_in_frame() -> usize {
    let grey = GREY_FRAME.lock().unwrap_or_else(|e| e.into_inner());
    if grey.0 == FRAME.load(Ordering::Relaxed) { grey.1 } else { 0 }
}

/// The picture to draw for one that was left out: a grey box with "out of memory" in the language shown (the fork's `RenderImage::new_placeholder`, drawn by `Window::paint_image`). One for
/// each label, so that the atlas has no more than one.
pub fn grey_picture() -> Arc<RenderImage> {
    static PLACEHOLDERS: Mutex<Vec<(String, Arc<RenderImage>)>> = Mutex::new(Vec::new());
    let label = crate::i18n::text("image.out-of-memory");
    let mut list = PLACEHOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, image)) = list.iter().find(|(l, _)| l.as_str() == label.as_ref()) {
        return image.clone();
    }
    // picture-source-ok: one grey box for every picture left out, never in a picture cache (it counts nothing: it is one pixel).
    let image = Arc::new(RenderImage::new_placeholder(label.clone()));
    list.push((label.to_string(), image.clone()));
    image
}

/// The limit now (`set_limit`, `set_gpu_budget`).
pub fn limit() -> usize {
    LIMIT.load(Ordering::Relaxed)
}

/// Whether what the pictures hold, with the offscreen passes, the vertex buffers and the back buffer that count against the same limit, is over it: the pictures on the screen do not
/// fit and the ones that are not shown are gone already (#323 (a): the pictures are then shown smaller than they are stored, `preload`).
pub fn over_limit() -> bool {
    use gpui_kit::gpu_memory::{Kind, bytes_of};
    total_bytes() + bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer) > limit()
}

/// The pictures dropped since the last call that may have pixels in the window's sprite atlas: take each out with `Window::drop_image`.
pub fn take_dropped() -> Vec<Arc<RenderImage>> {
    std::mem::take(&mut *DROPPED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn hand_back(image: Arc<RenderImage>) {
    DROPPED.lock().unwrap_or_else(|e| e.into_inner()).push(image);
}

/// What a cached picture weighs, whether something outside the cache holds it, and the decoded picture it may hold in the atlas.
pub trait Picture {
    fn picture_bytes(&self) -> usize;
    /// Whether the picture is held outside the cache (by an element on the screen).
    fn held_elsewhere(&self) -> bool;
    fn atlas_image(&self) -> Option<Arc<RenderImage>> {
        None
    }
}

impl Picture for Arc<RenderImage> {
    fn picture_bytes(&self) -> usize {
        let size = self.size(0);
        (size.width.0.max(0) as usize).saturating_mul(size.height.0.max(0) as usize).saturating_mul(4).saturating_mul(self.frame_count().max(1))
    }
    fn held_elsewhere(&self) -> bool {
        Arc::strong_count(self) > 1
    }
    fn atlas_image(&self) -> Option<Arc<RenderImage>> {
        Some(self.clone())
    }
}

impl Picture for Arc<Image> {
    fn picture_bytes(&self) -> usize {
        self.bytes.len()
    }
    fn held_elsewhere(&self) -> bool {
        Arc::strong_count(self) > 1
    }
}

impl Picture for Option<Arc<RenderImage>> {
    fn picture_bytes(&self) -> usize {
        self.as_ref().map_or(0, |image| image.picture_bytes())
    }
    fn held_elsewhere(&self) -> bool {
        self.as_ref().is_some_and(|image| image.held_elsewhere())
    }
    fn atlas_image(&self) -> Option<Arc<RenderImage>> {
        self.clone()
    }
}

impl<P: Picture, T> Picture for (P, T) {
    fn picture_bytes(&self) -> usize {
        self.0.picture_bytes()
    }
    fn held_elsewhere(&self) -> bool {
        self.0.held_elsewhere()
    }
    fn atlas_image(&self) -> Option<Arc<RenderImage>> {
        self.0.atlas_image()
    }
}

struct Entry<V> {
    value: V,
    bytes: usize,
    used: Cell<u64>,
}

/// A map of pictures that counts its bytes in the one total, and is dropped from over the limit (see the module's comment). `get` marks what it finds as used in
/// the frame.
pub struct PictureCache<K, V: Picture> {
    map: HashMap<K, Entry<V>>,
    /// The number of sheds (`SHEDS`) this cache has made.
    shed: u64,
}

impl<K, V: Picture> Default for PictureCache<K, V> {
    fn default() -> Self {
        Self { map: HashMap::new(), shed: SHEDS.load(Ordering::Relaxed) }
    }
}

impl<K: Eq + Hash + Clone, V: Picture> PictureCache<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.map.get(key).map(|entry| {
            entry.used.set(FRAME.load(Ordering::Relaxed));
            &entry.value
        })
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        let frame = FRAME.load(Ordering::Relaxed);
        self.map.values().map(move |entry| {
            entry.used.set(frame);
            &entry.value
        })
    }

    /// The bytes the values of this cache take.
    pub fn bytes(&self) -> usize {
        self.map.values().map(|e| e.bytes).sum()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Keeps `value` (used in this frame), then drops what is not in use, the least recently used first, while the total is over the limit.
    pub fn insert(&mut self, key: K, value: V) {
        let bytes = value.picture_bytes();
        TOTAL.fetch_add(bytes, Ordering::Relaxed);
        gpui_kit::gpu_memory::adjust(gpui_kit::gpu_memory::Kind::Picture, bytes as isize);
        if let Some(old) = self.map.insert(key, Entry { value, bytes, used: Cell::new(FRAME.load(Ordering::Relaxed)) }) {
            Self::release(old);
        }
        self.trim();
    }

    /// The value of `key` (used in this frame), made by `make` and kept if it was not there.
    pub fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> V
    where
        V: Clone,
    {
        if let Some(found) = self.get(&key) {
            return found.clone();
        }
        let value = make();
        self.insert(key, value.clone());
        value
    }

    /// The value of `key` without marking it used (for a count or a look).
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.map.get(key).map(|entry| &entry.value)
    }

    /// What the cache holds: how many values, and how many of them `keep`.
    pub fn count(&self, keep: impl Fn(&V) -> bool) -> usize {
        self.map.values().filter(|e| keep(&e.value)).count()
    }

    /// Takes the value of `key` out (its bytes go from the total; a picture with pixels in the atlas is handed back).
    pub fn remove(&mut self, key: &K) {
        if let Some(entry) = self.map.remove(key) {
            Self::release(entry);
        }
    }

    /// Takes out every value whose key `gone` says so.
    pub fn remove_where(&mut self, gone: impl Fn(&K) -> bool) {
        let keys: Vec<K> = self.map.keys().filter(|k| gone(k)).cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }

    /// Takes everything out.
    pub fn clear(&mut self) {
        for (_, entry) in self.map.drain() {
            Self::release(entry);
        }
    }

    /// Makes room for `need` more bytes under `limit` (`extra` is what others hold against the same limit): drops what is not in use, the least recently used
    /// first. Whether they fit. A caller that gives up (a grey box) when they do not asks before it makes the picture.
    pub fn reserve(&mut self, need: usize, limit: usize, extra: usize) -> bool {
        let frame = FRAME.load(Ordering::Relaxed);
        while total_bytes().saturating_add(extra).saturating_add(need) > limit {
            let oldest = self
                .map
                .iter()
                .filter(|(_, e)| e.used.get() < frame && !e.value.held_elsewhere())
                .min_by_key(|(_, e)| (e.used.get(), std::cmp::Reverse(e.bytes)))
                .map(|(k, _)| k.clone());
            match oldest {
                Some(key) => self.remove(&key),
                None => return false,
            }
        }
        true
    }

    pub fn extend(&mut self, items: impl IntoIterator<Item = (K, V)>) {
        for (key, value) in items {
            self.insert(key, value);
        }
    }

    #[allow(deprecated)] // `fetch_update` is `try_update` on the newest toolchain; the stable one has only the old name.
    fn release(entry: Entry<V>) {
        gpui_kit::gpu_memory::adjust(gpui_kit::gpu_memory::Kind::Picture, -(entry.bytes as isize));
        let _ = TOTAL.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |t| Some(t.saturating_sub(entry.bytes)));
        if let Some(image) = entry.value.atlas_image() {
            hand_back(image);
        }
    }

    /// Drops what no frame uses and nothing holds, the least recently used first, while the total is over the limit (also when nothing was inserted: the limit was
    /// lowered, or the pictures of another cache grew the total).
    pub fn trim_to_limit(&mut self) {
        self.trim();
    }

    /// Over the limit still after `trim_to_limit`: drops, the least recently used first, what no frame has used since the frame began **even if something outside the cache holds
    /// it**. What holds it is the element tree of the frame before, which is gone when the frame being built is painted (the frame that is built asked for none of these), so
    /// that the pictures that came into view find room in the frame that asks for them and not one rebuild later (a browser that draws when something changes does not draw
    /// again by itself to retry): the pixels of what is dropped have gone to the atlas, and the picture is made again from its compressed bytes if it is asked for again.
    pub fn trim_stale(&mut self) {
        let frame = FRAME.load(Ordering::Relaxed);
        while total_bytes() > LIMIT.load(Ordering::Relaxed) {
            let oldest = self.map.iter().filter(|(_, e)| e.used.get() < frame).min_by_key(|(_, e)| e.used.get()).map(|(k, _)| k.clone());
            match oldest {
                Some(key) => {
                    if let Some(entry) = self.map.remove(&key) {
                        Self::release(entry);
                    }
                }
                None => return,
            }
        }
    }

    fn trim(&mut self) {
        heed_memory_warning();
        let frame = FRAME.load(Ordering::Relaxed);
        // After a warning of the system: what no frame uses and nothing holds goes, whatever the limit.
        let sheds = SHEDS.load(Ordering::Relaxed);
        if self.shed != sheds {
            self.shed = sheds;
            let dropped: Vec<K> = self.map.iter().filter(|(_, e)| e.used.get() < frame && !e.value.held_elsewhere()).map(|(k, _)| k.clone()).collect();
            for key in dropped {
                if let Some(entry) = self.map.remove(&key) {
                    Self::release(entry);
                }
            }
        }
        // The one limit covers what the platform layer records of the offscreen passes, the vertex buffers and the back buffer too (#324's pictures among them).
        let others = || {
            use gpui_kit::gpu_memory::{Kind, bytes_of};
            bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer)
        };
        while total_bytes() + others() > LIMIT.load(Ordering::Relaxed) {
            let oldest = self
                .map
                .iter()
                // What the draw before this one asked for is kept too: this draw asks for it later, and it is not marked used yet, so that a lookup earlier in this draw would drop it to make room
                // and it would be made again at once: for ever, when what is asked for in a draw is over the limit.
                .filter(|(_, e)| e.used.get() + 1 < frame && !e.value.held_elsewhere())
                .min_by_key(|(_, e)| e.used.get())
                .map(|(k, _)| k.clone());
            match oldest {
                Some(key) => {
                    if let Some(entry) = self.map.remove(&key) {
                        Self::release(entry);
                    }
                }
                None => return,
            }
        }
    }
}

impl<K, V: Picture> Drop for PictureCache<K, V> {
    #[allow(deprecated)] // `fetch_update` is `try_update` on the newest toolchain; the stable one has only the old name.
    fn drop(&mut self) {
        for (_, entry) in self.map.drain() {
            gpui_kit::gpu_memory::adjust(gpui_kit::gpu_memory::Kind::Picture, -(entry.bytes as isize));
            let _ = TOTAL.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |t| Some(t.saturating_sub(entry.bytes)));
            if let Some(image) = entry.value.atlas_image() {
                hand_back(image);
            }
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use std::sync::Mutex as TestLock;

    // The total, the frame and the limit are the application's, so the tests take turns.
    static TURN: TestLock<()> = TestLock::new(());

    // limit-ok: a test helper picture, `side` is passed by the test
    fn picture(side: u32) -> Arc<RenderImage> {
        let buffer = image::RgbaImage::from_raw(side, side, vec![0; (side * side * 4) as usize]).unwrap();
        Arc::new(RenderImage::new([image::Frame::new(buffer)]))
    }

    /// #323 A01: a picture weighs width x height x 4; the total is the sum of what the caches hold, and goes down when a cache is dropped.
    #[test]
    fn bytes_are_pixels_and_the_total_follows_the_caches() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        take_dropped();
        let base = total_bytes();
        let mut a: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        a.insert(1, picture(10));
        assert_eq!(total_bytes(), base + 400);
        let mut b: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        b.insert(1, picture(5));
        assert_eq!(total_bytes(), base + 500);
        drop(a);
        assert_eq!(total_bytes(), base + 100);
        drop(b);
        assert_eq!(total_bytes(), base);
        assert_eq!(take_dropped().len(), 2, "the pictures are handed back to leave the atlas");
    }

    /// #323 A03: over the limit what is not in use goes, the least recently used first, and is handed back.
    #[test]
    fn over_the_limit_the_least_recently_used_goes() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        take_dropped();
        let base = total_bytes();
        let mut cache: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        set_limit(base + 250);
        for key in 1..=3 {
            begin_frame();
            cache.insert(key, picture(5));
        }
        assert!(!cache.contains_key(&1) && cache.contains_key(&2) && cache.contains_key(&3));
        assert_eq!(take_dropped().len(), 1);
        set_limit(DEFAULT_LIMIT);
        drop(cache);
        take_dropped();
    }

    /// #323 E01: what the frame asked for is not dropped in it, even over the limit; and (frames with no build and no notice in between) a picture an element
    /// on the screen still holds is never dropped, so an image does not vanish from a screen drawn again as it was.
    #[test]
    fn what_is_in_use_stays() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        take_dropped();
        let base = total_bytes();
        let mut cache: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        set_limit(base + 150);
        begin_frame();
        cache.insert(1, picture(5));
        let on_screen = cache.get(&1).unwrap().clone();
        // Another view is built, frames after frames; the first is not built again but is drawn: it holds its picture.
        for key in 2..6 {
            begin_frame();
            cache.insert(key, picture(5));
        }
        assert!(cache.contains_key(&1), "held by the element on the screen");
        drop(on_screen);
        begin_frame();
        cache.insert(9, picture(5));
        assert!(!cache.contains_key(&1), "no one holds it now: it goes");
        // The frame's own: asked for in this frame, kept over the limit.
        begin_frame();
        let _ = cache.get(&9);
        cache.insert(10, picture(5));
        assert!(cache.contains_key(&9) && cache.contains_key(&10), "both are the frame's own");
        set_limit(DEFAULT_LIMIT);
        drop(cache);
        take_dropped();
    }

    fn png_of(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        use image::ImageEncoder as _;
        let mut raw = Vec::new();
        for y in 0..height {
            for x in 0..width {
                raw.extend_from_slice(&pixel(x, y));
            }
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&raw, width, height, image::ExtendedColorType::Rgba8).unwrap();
        png
    }

    /// #323 D01 / D02: an image over the biggest texture is made smaller by a power of two (the longest side fits); one that fits is not touched; the PNG read
    /// one row at a time gives the same pixels as decoding it whole and averaging.
    #[test]
    fn an_image_over_the_biggest_texture_is_reduced_by_a_power_of_two() {
        use gpui_kit::{ImageFormat, box_reduce, reduction_for};
        assert_eq!((reduction_for(100, 50, 100), reduction_for(101, 50, 100), reduction_for(900, 10, 100), reduction_for(5, 5, 0)), (1, 2, 16, 1));
        let renderer = || gpui_kit::SvgRenderer::new(Arc::new(()));
        let png = png_of(30, 13, |x, y| [(x * 8) as u8, (y * 19) as u8, (x * y) as u8, if (x + y) % 5 == 0 { 0 } else { 255 }]);
        let image = Image::from_bytes(ImageFormat::Png, png);
        let whole = image.to_image_data(renderer()).unwrap();
        assert_eq!((whole.size(0).width.0, whole.size(0).height.0), (30, 13));
        // Within 8: 30 / 4 = 7, so the reduction is 4 and the picture is 8 x 4.
        let streamed = image.to_image_data_within(renderer(), 8).unwrap();
        assert_eq!((streamed.size(0).width.0, streamed.size(0).height.0), (8, 4));
        let whole_buffer = image::RgbaImage::from_raw(30, 13, whole.as_bytes(0).unwrap().to_vec()).unwrap();
        let reference = box_reduce(&whole_buffer, 4);
        assert_eq!(streamed.as_bytes(0).unwrap(), reference.as_raw().as_slice(), "the rows read one by one are the whole picture averaged");
        // It fits: as it is.
        let same = image.to_image_data_within(renderer(), 64).unwrap();
        assert_eq!(same.as_bytes(0).unwrap(), whole.as_bytes(0).unwrap());
        // A JPEG over the limit is reduced too.
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode(&vec![128u8; 32 * 16 * 3], 32, 16, image::ExtendedColorType::Rgb8).unwrap();
        let reduced = Image::from_bytes(ImageFormat::Jpeg, jpeg).to_image_data_within(renderer(), 8).unwrap();
        assert_eq!((reduced.size(0).width.0, reduced.size(0).height.0), (8, 4));
    }

    /// #323 D (JPEG): a JPEG is reduced in the decoder (the inverse DCT at 1/2, 1/4, 1/8, then a box average for the rest): the size is the reduction's, and the
    /// colours are those of the picture decoded whole and averaged, within what the JPEG's own rounding allows.
    #[test]
    fn a_jpeg_is_reduced_in_the_decoder() {
        use gpui_kit::{ImageFormat, box_reduce};
        let renderer = || gpui_kit::SvgRenderer::new(Arc::new(()));
        let (w, h) = (128u32, 64u32);
        let mut raw = Vec::new();
        for y in 0..h {
            for x in 0..w {
                raw.extend_from_slice(&[(x * 2) as u8, (y * 4) as u8, (x + y) as u8]);
            }
        }
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95).encode(&raw, w, h, image::ExtendedColorType::Rgb8).unwrap();
        let image = Image::from_bytes(ImageFormat::Jpeg, jpeg);
        let whole = image.to_image_data(renderer()).unwrap();
        let whole = image::RgbaImage::from_raw(w, h, whole.as_bytes(0).unwrap().to_vec()).unwrap();
        // Limits 64, 16 and 8 are reductions 2, 8 and 16 (16 is 1/8 in the decoder and a box average of 2 after).
        for (limit, reduction) in [(64u32, 2u32), (16, 8), (8, 16)] {
            let reduced = image.to_image_data_within(renderer(), limit).unwrap();
            let (rw, rh) = (reduced.size(0).width.0 as u32, reduced.size(0).height.0 as u32);
            assert_eq!((rw, rh), (w / reduction, h / reduction), "limit {limit}");
            let reference = box_reduce(&whole, reduction);
            let (a, b) = (reduced.as_bytes(0).unwrap(), reference.as_raw());
            let worst = a.iter().zip(b.iter()).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
            assert!(worst <= 6, "limit {limit}: the reduction in the decoder is {worst} from the whole picture averaged");
        }
    }

    /// #323 G03: a broken picture (cut short, not a picture at all, one that claims a size its data does not have) is an error, never a panic, and a PNG that expands
    /// to a great size is read a row at a time (the memory is the reduced picture's, not the whole).
    #[test]
    fn a_broken_picture_is_an_error_not_a_panic() {
        use gpui_kit::ImageFormat;
        let renderer = || gpui_kit::SvgRenderer::new(Arc::new(()));
        let png = png_of(40, 30, |x, y| [x as u8, y as u8, 7, 255]);
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode(&vec![90u8; 64 * 64 * 3], 64, 64, image::ExtendedColorType::Rgb8).unwrap();
        for (format, data) in [(ImageFormat::Png, png.clone()), (ImageFormat::Jpeg, jpeg.clone())] {
            for keep in [0, 1, 8, data.len() / 3, data.len() / 2, data.len() - 1] {
                let broken = Image::from_bytes(format, data[..keep].to_vec());
                for max_side in [0u32, 8, 4096] {
                    // Cut short: an error, or (a JPEG cut after its picture) a picture; never a panic.
                    let _ = broken.to_image_data_within(renderer(), max_side);
                    let _ = broken.to_releasable_image_data(renderer());
                }
            }
        }
        // Not a picture at all, in every format that is decoded.
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Webp, ImageFormat::Bmp, ImageFormat::Tiff, ImageFormat::Gif, ImageFormat::Svg] {
            let junk = Image::from_bytes(format, (0..300u32).map(|i| (i * 31 % 251) as u8).collect());
            assert!(junk.to_image_data_within(renderer(), 8).is_err(), "{format:?}: junk is an error");
        }
        // Flipped bytes in the middle of the data (a bad compressed stream): an error or a picture, never a panic.
        let mut flipped = png.clone();
        let mid = flipped.len() / 2;
        flipped[mid] ^= 0xFF;
        flipped[mid + 1] ^= 0x5A;
        let _ = Image::from_bytes(ImageFormat::Png, flipped).to_image_data_within(renderer(), 8);
        // A PNG that expands to a great size (6000 x 6000, all one colour: 144 MB of rows) is read a row at a time and comes out reduced (512: reduction 16).
        let big = png_of(6_000, 6_000, |_, _| [10, 20, 30, 255]);
        assert!(big.len() < 4 << 20, "the file is small ({} bytes)", big.len());
        let reduced = Image::from_bytes(ImageFormat::Png, big).to_image_data_within(renderer(), 512).expect("read row by row");
        assert_eq!((reduced.size(0).width.0, reduced.size(0).height.0), (375, 375));
    }

    /// #323 F02: the limit from the kind of machine, the budget of the device and whether the memory is shared: a table, with the floor and the ceiling.
    #[test]
    fn the_limit_by_machine_and_budget() {
        let gb = 1usize << 30;
        let mb = 1usize << 20;
        // No budget known: a figure for the kind of machine.
        assert_eq!(limit_for(Machine::Desktop, None, false), 1024 * mb);
        assert_eq!(limit_for(Machine::Phone, None, true), 384 * mb);
        assert_eq!(limit_for(Machine::Web, None, false), 384 * mb);
        // A share of the budget.
        assert_eq!(limit_for(Machine::Desktop, Some(8 * gb), false), 4 * gb, "a discrete card of 8 GB: half, the ceiling");
        assert_eq!(limit_for(Machine::Desktop, Some(6 * gb), false), 3 * gb);
        assert_eq!(limit_for(Machine::Desktop, Some(6 * gb), true), gb + gb / 2, "the main memory shared: a quarter");
        assert_eq!(limit_for(Machine::Phone, Some(4 * gb), true), 512 * mb, "a phone: an eighth");
        assert_eq!(limit_for(Machine::Web, Some(2 * gb), false), 512 * mb);
        // The floor and the ceiling.
        assert_eq!(limit_for(Machine::Phone, Some(gb), true), FLOOR, "an eighth of 1 GB is under what a page of a scan needs");
        assert_eq!(limit_for(Machine::Desktop, Some(0), false), FLOOR);
        assert_eq!(limit_for(Machine::Desktop, Some(64 * gb), false), CEILING);
        // The default is the no-budget figure for this build's machine.
        assert_eq!(DEFAULT_LIMIT, limit_for(current_machine(), None, false));
    }

    /// #323 A07: ten thousand small pictures (16 x 16): counted at their pixels, dropped by the limit without the cost of the entries growing past what is
    /// reasonable (the limit keeps a hundred of them, and the work is bounded).
    #[test]
    fn ten_thousand_small_pictures_are_counted_and_dropped_in_bounded_time() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        take_dropped();
        let base = total_bytes();
        let one = 16 * 16 * 4;
        let mut cache: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        set_limit(base + one * 100);
        let started = crate::clock::Instant::now();
        for key in 0..10_000u32 {
            begin_frame();
            cache.insert(key, picture(16));
        }
        let took = started.elapsed();
        assert!(cache.len() <= 101 && cache.bytes() <= one * 101, "{} pictures, {} bytes kept", cache.len(), cache.bytes());
        assert_eq!(total_bytes() - base, cache.bytes(), "the total is what the cache holds");
        assert!(took < std::time::Duration::from_secs(20), "10 000 inserts took {took:?}");
        assert_eq!(take_dropped().len(), 10_000 - cache.len());
        set_limit(DEFAULT_LIMIT);
        drop(cache);
        take_dropped();
    }

    /// #323 C03: the compressed bytes of a picture are the model's own (one `Arc`), shared by every `Image` made from them; nothing copies them.
    #[test]
    fn the_compressed_bytes_are_shared_not_copied() {
        let data: Arc<[u8]> = Arc::from(vec![1u8, 2, 3, 4, 5]);
        let a = Image::from_shared(gpui_kit::ImageFormat::Png, data.clone());
        let b = Image::from_shared(gpui_kit::ImageFormat::Png, data.clone());
        assert!(Arc::ptr_eq(&a.bytes, &data) && Arc::ptr_eq(&b.bytes, &data));
        assert_eq!(Arc::strong_count(&data), 3, "one copy of the bytes, three owners");
        assert_eq!(a.id(), b.id(), "the same bytes are the same image to the atlas: one texture for all the places it is drawn");
    }

    /// #323 C3: a picture of one frame is let go once in the atlas; an animation (a GIF of several frames) keeps its pixels.
    #[test]
    fn an_animation_is_not_let_go_and_a_still_picture_is() {
        let renderer = || gpui_kit::SvgRenderer::new(Arc::new(()));
        let mut png = Vec::new();
        {
            use image::ImageEncoder as _;
            image::codecs::png::PngEncoder::new(&mut png).write_image(&[0u8; 2 * 2 * 4], 2, 2, image::ExtendedColorType::Rgba8).unwrap();
        }
        let still = Image::from_bytes(gpui_kit::ImageFormat::Png, png).to_releasable_image_data(renderer()).unwrap();
        assert!(still.is_releasable(), "one frame: let go");
        let mut gif = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
            for v in [0u8, 200] {
                encoder.encode_frame(image::Frame::new(image::RgbaImage::from_raw(2, 2, vec![v; 16]).unwrap())).unwrap();
            }
        }
        let animation = Image::from_bytes(gpui_kit::ImageFormat::Gif, gif).to_releasable_image_data(renderer()).unwrap();
        assert_eq!(animation.frame_count(), 2);
        assert!(!animation.is_releasable(), "several frames: kept");
        animation.release_pixels();
        assert!(animation.holds_pixels() && animation.pixels(1).is_some());
    }

    /// #323 C3 (revision 3): a releasable picture keeps its size and frame count when its decoded pixels are let go, and reads them again, the same, when they are
    /// asked for; one that is not releasable keeps them.
    #[test]
    fn a_releasable_picture_lets_its_pixels_go_and_reads_them_again() {
        let buffer = |v: u8| image::RgbaImage::from_raw(3, 2, vec![v; 3 * 2 * 4]).unwrap();
        let reads = Arc::new(AtomicUsize::new(0));
        let counted = reads.clone();
        let image = RenderImage::new_releasable(
            [image::Frame::new(buffer(7))],
            Arc::new(move || {
                counted.fetch_add(1, Ordering::Relaxed);
                Some([image::Frame::new(buffer(7))].into_iter().collect())
            }),
        );
        assert!(image.is_releasable() && image.holds_pixels());
        assert_eq!((image.frame_count(), image.size(0).width.0, image.size(0).height.0), (1, 3, 2));
        assert_eq!(&*image.pixels(0).unwrap(), &[7u8; 24][..]);
        assert_eq!(reads.load(Ordering::Relaxed), 0, "held: not read again");
        image.release_pixels();
        assert!(!image.holds_pixels());
        assert_eq!((image.frame_count(), image.size(0).width.0), (1, 3), "the size is kept");
        assert_eq!(&*image.pixels(0).unwrap(), &[7u8; 24][..]);
        assert_eq!(reads.load(Ordering::Relaxed), 1, "read again from the compressed bytes");
        assert!(image.pixels(1).is_none());
        let plain = picture(2);
        plain.release_pixels();
        assert!(plain.holds_pixels() && plain.pixels(0).is_some());
    }

    /// #323 F04: a warning of the system about the memory takes the limit to 75 % (never under `FLOOR`), and every cache of the document pictures drops what no frame uses and
    /// nothing holds, at its next trim, whatever the limit; what an element holds stays. The fixed layout viewer's cache hears the same warning (`take_low_memory_warning`).
    #[test]
    fn a_memory_warning_takes_the_limit_to_75_percent_and_every_cache_sheds() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        take_dropped();
        set_limit(1 << 30);
        heed_memory_warning(); // (what is pending from other tests is heeded)
        set_limit(1 << 30);
        let mut a: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        let mut b: PictureCache<u32, Arc<RenderImage>> = PictureCache::default();
        for i in 0..4 {
            a.insert(i, picture(32));
            b.insert(i, picture(32));
        }
        let held = a.get(&0).unwrap().clone();
        begin_frame();
        let (before_a, before_b) = (a.len(), b.len());
        assert_eq!((before_a, before_b), (4, 4));
        gpui_kit::gpu_memory::warn_low_memory();
        begin_frame();
        assert_eq!(LIMIT.load(Ordering::Relaxed), 3 << 28, "the limit is 75 %");
        a.trim_to_limit();
        b.trim_to_limit();
        assert_eq!(a.len(), 1, "a holds only what an element holds");
        assert!(a.get(&0).is_some());
        assert_eq!(b.len(), 0, "b sheds too (a warning is not given to one asker only)");
        assert!(gpui_kit::gpu_memory::take_low_memory_warning(), "and the viewer's cache still gets its own warning");
        // Another warning goes down again, never under the floor.
        for _ in 0..40 {
            gpui_kit::gpu_memory::warn_low_memory();
            begin_frame();
        }
        assert_eq!(LIMIT.load(Ordering::Relaxed), FLOOR);
        drop(held);
        set_limit(DEFAULT_LIMIT);
        drop((a, b));
        take_dropped();
    }

    /// A frame in which the pictures of `sizes` bytes are asked for in turn (the key of each is its place in the list unless `keys` says), with room for `limit` bytes of pictures: which of
    /// them are admitted.
    fn admitted_in_a_frame(limit: usize, sizes: &[usize], keys: Option<&[u64]>) -> Vec<bool> {
        set_limit(limit);
        begin_frame();
        // (What the graphics memory records of the offscreen passes, the vertex buffers and the back buffer is nothing in a unit test.)
        sizes.iter().enumerate().map(|(n, &need)| admit(keys.map_or(n as u64 + 1, |k| k[n]), need)).collect()
    }

    const KIB: usize = 1024;

    /// #323 T29 (1) to (4): the pictures A B C of 256 KiB and D of 16 KiB, in that order. Only what does not fit is grey (the user's decision: a later picture that fits is drawn).
    #[test]
    fn the_edges_of_what_fits_in_a_frame() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let sizes = [256 * KIB, 256 * KIB, 256 * KIB, 16 * KIB];
        // (1) room for A and B exactly: C does not fit, and D after them does not either.
        assert_eq!(admitted_in_a_frame(512 * KIB, &sizes, None), [true, true, false, false]);
        // (2) A, B and C exactly: D is the grey one; a KiB less than the four of them: D; the four exactly: none.
        assert_eq!(admitted_in_a_frame(768 * KIB, &sizes, None), [true, true, true, false]);
        assert_eq!(admitted_in_a_frame(784 * KIB, &sizes, None), [true, true, true, true]);
        assert_eq!(admitted_in_a_frame(783 * KIB, &sizes, None), [true, true, true, false]);
        // (3) no room: every one is grey.
        assert_eq!(admitted_in_a_frame(0, &sizes, None), [false, false, false, false]);
        // (4) not even A fits (100 KiB): A, B and C are grey, D fits by itself and is drawn.
        assert_eq!(admitted_in_a_frame(100 * KIB, &sizes, None), [false, false, false, true]);
        set_limit(DEFAULT_LIMIT);
    }

    /// #323 T29 (5) to (7): no picture at all is no grey box; the same picture asked for twice in a frame is one (drawn twice or grey twice); a limit changed in the middle of a frame is
    /// the next frame's.
    #[test]
    fn nothing_the_same_twice_and_a_limit_that_changes() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(admitted_in_a_frame(0, &[], None), Vec::<bool>::new());
        assert_eq!(grey_in_frame(), 0);
        // (6) the same key twice: it is counted once, so a room of one picture draws both asks; with no room for it, both are grey.
        assert_eq!(admitted_in_a_frame(256 * KIB, &[256 * KIB, 256 * KIB], Some(&[7, 7])), [true, true]);
        assert_eq!(admitted_in_a_frame(100 * KIB, &[256 * KIB, 256 * KIB], Some(&[7, 7])), [false, false]);
        assert_eq!(grey_in_frame(), 2);
        // (7) the limit goes down while a frame is built: what was admitted stays drawn in it; the next frame is held to the new limit.
        set_limit(768 * KIB);
        begin_frame();
        assert!(admit(1, 256 * KIB));
        set_limit(256 * KIB);
        assert!(admit(1, 256 * KIB), "the one asked for again in the frame is as it was");
        assert!(!admit(2, 256 * KIB), "a new one is held to the new limit at once");
        begin_frame();
        assert!(admit(1, 256 * KIB));
        assert!(!admit(2, 256 * KIB));
        set_limit(DEFAULT_LIMIT);
    }

    /// #323 E07: an export or a print draws every picture whatever the limit; the guard ends it.
    #[test]
    fn an_export_draws_every_picture() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_limit(0);
        begin_frame();
        {
            let _every = unlimited();
            assert!(admit(1, 1 << 30));
        }
        assert!(!admit(2, 1));
        set_limit(DEFAULT_LIMIT);
    }
}
