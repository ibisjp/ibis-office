// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one cache of the pictures a fixed layout document (PDF, XPS, OFD, DocuWorks, Visio, the Markdown and text views) puts on the graphics card, under a limit
//! of the bytes the textures take (GitHub issue #323, revision 3 of its test design: the limit is the graphics memory, the unit is an image, not a page).
//!
//! - **The bytes** are those of the textures: width x height x 4 of each picture as it is sent (`gpu_bytes`). A page's scene is not counted: the pages kept are
//!   bounded by their number (`scene_limit`).
//! - **The size** of a texture is the image's own; only an image bigger than the biggest texture the graphics card takes (`max_texture`) is made smaller, by a
//!   power of two (`texture_reduction`): the pictures are never made for the size they are shown at.
//! - **Used in the frame**: what a frame (between `begin_frame` and `end_frame`) asked for is not given up in that frame.
//! - **Over the limit**: what no frame uses is dropped, the least recently used first, and **handed back** (`take_dropped`) to be taken out of the window's
//!   sprite atlas (`Window::drop_image`): a picture dropped here and not there stays on the card (measured on a Mac: a 200 page scan kept 3.4 GB in the graphics
//!   memory with 232 MB held). If an image a frame asks for does not fit even then, it is not made: the frame draws a grey box (`ImageSlot::Gray`) and tries
//!   again in the next frame.
//! - **A picture over the limit by itself** is never made. The limit is never under `MIN_LIMIT`, so a page of a scan fits.
//! - **A warning of the system about the memory** (`warn_memory`, from a phone) drops everything not in use and takes a quarter off the limit (to 75%).
//! - **One limit for the application**: other users of the graphics memory (the slide show's retained offscreens, #324) count their bytes with
//!   `set_external_bytes`, which this limit includes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::RenderImage;
use ibis_office_base::picture_cache::PictureCache;
use ibis_pdf::scene::PageScene;

// All the values below (the floor, the limits by the kind of machine, the number of pages kept, the biggest texture) are PROVISIONAL: they are decided after
// measuring on each kind of machine (`scripts/pdf-cache-bench`, #323 F01), not before.
/// The least a limit is: an A4 scan at 600 dpi as a texture is 140 MB, so a limit under 192 MB would make a page of a scan grey.
pub const MIN_LIMIT: usize = 192 << 20;

/// Bytes of the graphics memory others hold, for a platform layer that does not record its memory (`gpui_kit::gpu_memory`): counted against the limit with the
/// pictures. Where the layer records (DirectX so far), the record is used and this stays 0.
static EXTERNAL_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Tells the cache how many bytes of the graphics memory others hold (the offscreens a slide show retains), so that the one limit covers them too.
pub fn set_external_bytes(bytes: usize) {
    EXTERNAL_BYTES.store(bytes, Ordering::Relaxed);
}

/// The system warns that the memory is low (iOS `didReceiveMemoryWarning`, Android `onTrimMemory`): at the next frame the cache drops what is not in use and
/// takes a quarter off its limit (to 75%).
pub fn warn_memory() {
    gpui_kit::gpu_memory::warn_low_memory();
}

/// The limit of bytes of the graphics memory by the kind of machine. **Provisional: the values are to come from measuring where each kind of machine falls over
/// (#323 F01); until then they are a conservative guess.**
pub fn default_limit() -> usize {
    // The system's own recommendation for the graphics memory, where the platform layer says it (Metal's `recommendedMaxWorkingSetSize`): an eighth of it. **Provisional (#323 F02, decided
    // 2026-11-29): measured on a 16 GB Mac (budget 12124 MB), where an eighth is the most that leaves room while the decoded pixels are still kept on the CPU too (about 4.5 times the limit
    // is the real memory then); to be measured again when they are not kept (C05).**
    if let Some(budget) = gpui_kit::gpu_memory::budget() {
        return limit_from_budget(budget);
    }
    if cfg!(any(target_os = "ios", target_os = "android", target_family = "wasm")) {
        384 << 20
    } else {
        1024 << 20
    }
}

/// The limit for a system budget of `budget` bytes: an eighth of it, and not below [`MIN_LIMIT`].
pub fn limit_from_budget(budget: usize) -> usize {
    (budget / 8).max(MIN_LIMIT)
}

/// How many pages' scenes are kept: fewer on a phone and in a browser. (Provisional with the limit.)
pub fn default_scene_limit() -> usize {
    if cfg!(any(target_os = "ios", target_os = "android", target_family = "wasm")) {
        4
    } else {
        8
    }
}

/// The biggest texture the graphics card takes, in pixels along a side. **Provisional: it should be asked of the device (Metal 16384 on a Mac and 8192 on a
/// phone, DirectX 11 16384, WebGPU 8192 by default); these are the least those give.**
pub fn default_max_texture() -> u32 {
    // What the platform layer said it has (the device is asked); the numbers below are for a layer that has not said (Metal is not asked yet).
    if let Some(side) = gpui_kit::gpu_memory::max_texture_size() {
        return side;
    }
    if cfg!(any(target_os = "ios", target_os = "android", target_family = "wasm")) {
        4096
    } else {
        8192
    }
}

/// What the cache gave for an image asked for in a frame.
pub enum ImageSlot {
    /// The picture, to paint.
    Ready(Arc<RenderImage>),
    /// The image cannot be a picture (the pixels do not fit its size).
    Broken,
    /// Not made, because it would not fit the limit: paint a grey box where the image is (and ask again next frame).
    Gray,
}

/// What the cache holds and has done (for the tests and the benchmarks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub scenes: usize,
    pub images: usize,
    /// The bytes the textures of the pictures take.
    pub bytes: usize,
    pub limit: usize,
    /// How many pictures and scenes were dropped to make room.
    pub evictions: usize,
    /// How many pictures were made (the first time and again after being dropped).
    pub loads: usize,
    /// How many images were left grey, in the last frame and in all.
    pub gray_last_frame: usize,
    pub gray_total: usize,
}

struct SceneEntry {
    scene: Arc<PageScene>,
    used: u64,
}

/// See the module's comment.
pub struct FixedLayoutCache {
    limit: usize,
    scene_limit: usize,
    /// A biggest texture set by a test; otherwise the device's, asked when an image comes (`default_max_texture`).
    max_texture: Option<u32>,
    frame: u64,
    in_frame: bool,
    scenes: HashMap<usize, SceneEntry>,
    /// The pictures of the images, in the shared picture cache (`ibis_office_base::picture_cache`: one total for every file format, the frame protection, the
    /// pictures handed back for the atlas); this adds the page and command keys, the grey box and the biggest texture. `None` is an image that is broken.
    images: PictureCache<(usize, usize), Option<Arc<RenderImage>>>,
    evictions: usize,
    loads: usize,
    gray_last_frame: usize,
    gray_total: usize,
    /// A writing out (`unlimit_cache`): the scene of a page is made once and painted, so its images become pictures when the scene is kept and the scene lets go of the pixels
    /// (`release_pixels`), instead of holding them next to the pictures made of them (the same pixels twice in the heap).
    release_pixels: bool,
    /// The size (pixels) each picture made from a `DrawPicture` was read at, by page and command: it is read again when it is shown at a size it does not cover (zoomed in) or at
    /// much less than it holds (zoomed back), and the cache never holds two sizes of one picture.
    picture_sizes: HashMap<(usize, usize), (u32, u32)>,
}

/// By how much (a power of two) an image of `width` x `height` pixels is made smaller to be a texture the graphics card takes (`max_texture` along a side): 1
/// when it is not over.
pub fn texture_reduction(width: u32, height: u32, max_texture: u32) -> u32 {
    let longest = width.max(height).max(1);
    let max_texture = max_texture.max(1);
    let mut reduction = 1u32;
    while longest / reduction > max_texture && reduction < (1 << 16) {
        reduction *= 2;
    }
    reduction
}

/// The bytes the texture of an image of `width` x `height` pixels takes, made `reduction` times smaller in each direction (4 bytes a pixel).
pub fn gpu_bytes(width: u32, height: u32, reduction: u32) -> usize {
    let (w, h) = ((width / reduction.max(1)).max(1) as usize, (height / reduction.max(1)).max(1) as usize);
    w.saturating_mul(h).saturating_mul(4)
}

impl FixedLayoutCache {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            scene_limit: default_scene_limit(),
            max_texture: None,
            frame: 0,
            in_frame: false,
            scenes: HashMap::new(),
            images: PictureCache::default(),
            evictions: 0,
            loads: 0,
            gray_last_frame: 0,
            gray_total: 0,
            release_pixels: false,
            picture_sizes: HashMap::new(),
        }
    }

    /// The scenes of the pages kept from now on let go of the pixels of their images once the pictures are made (a writing out: see the field).
    pub fn set_release_pixels(&mut self, on: bool) {
        self.release_pixels = on;
    }

    /// The limit now (a change takes effect at once: what is over it and not in use is dropped; the limit is never under `MIN_LIMIT`).
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.max(MIN_LIMIT);
        self.make_room(0);
    }

    /// A limit as it is given, with no floor (for the tests of the edges).
    pub fn set_limit_exact(&mut self, limit: usize) {
        self.limit = limit;
        self.make_room(0);
    }

    pub fn set_scene_limit(&mut self, pages: usize) {
        self.scene_limit = pages.max(1);
        self.trim_scenes();
    }

    pub fn set_max_texture(&mut self, side: u32) {
        self.max_texture = Some(side.max(1));
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            scenes: self.scenes.len(),
            images: self.images.count(|image| image.is_some()),
            bytes: self.images_bytes(),
            limit: self.limit,
            evictions: self.evictions,
            loads: self.loads,
            gray_last_frame: self.gray_last_frame,
            gray_total: self.gray_total,
        }
    }

    /// The pictures that were dropped since the last call: the caller takes each out of the window's sprite atlas (`Window::drop_image`), or the texture stays on the
    /// graphics card.
    pub fn take_dropped(&mut self) -> Vec<Arc<RenderImage>> {
        ibis_office_base::picture_cache::take_dropped()
    }

    /// The bytes this cache's pictures take (what the shared cache counted for them).
    fn images_bytes(&self) -> usize {
        self.images.bytes()
    }

    /// A frame begins: what it asks for from now on is its own and is not given up until `end_frame`.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.in_frame = true;
        ibis_office_base::picture_cache::begin_frame();
        self.gray_last_frame = 0;
        if gpui_kit::gpu_memory::take_low_memory_warning() {
            self.shed_for_memory_warning();
        }
    }

    /// The system is short of memory: nothing that is not in use stays (this frame's asks are not made yet), and the limit goes to 75%.
    pub fn shed_for_memory_warning(&mut self) {
        self.limit = (self.limit / 4 * 3).max(MIN_LIMIT);
        self.make_room(usize::MAX / 2);
    }

    /// The frame is painted: what is over the limit and was not used in it is dropped.
    pub fn end_frame(&mut self) {
        self.make_room(0);
        self.trim_scenes();
        self.in_frame = false;
        // The frame is over: nothing is its own any more (a change of the limit, a warning of the system, drops what is not held outside).
        ibis_office_base::picture_cache::begin_frame();
    }

    fn protected(&self, used: u64) -> bool {
        self.in_frame && used == self.frame
    }

    /// What the others hold of the graphics memory against the one limit: what the platform layer records of the offscreen passes, the vertex buffers and the
    /// back buffer (#324's retained pictures among them), what the picture caches of the Office documents hold (the pictures of this cache are in the same
    /// shared total, so they are not counted again here), and what a layer that does not record gave with `set_external_bytes`.
    fn others(&self) -> usize {
        use gpui_kit::gpu_memory::{Kind, bytes_of};
        bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer) + EXTERNAL_BYTES.load(Ordering::Relaxed)
    }

    /// Drops what no frame is using, the least recently used first, until `need` more bytes fit; whether they do.
    fn make_room(&mut self, need: usize) -> bool {
        let others = self.others();
        self.images.reserve(need, self.limit, others)
    }

    /// Drops the scenes over the number kept: the least recently used first, not the ones a frame uses; their pictures with them.
    fn trim_scenes(&mut self) {
        while self.scenes.len() > self.scene_limit {
            let candidate = self.scenes.iter().filter(|(_, e)| !self.protected(e.used)).map(|(k, e)| (e.used, *k)).min();
            match candidate {
                Some((_, page)) => {
                    self.remove_scene(page);
                    self.evictions += 1;
                }
                None => return,
            }
        }
    }

    /// The scene kept for `page`, as used now.
    pub fn scene(&mut self, page: usize) -> Option<Arc<PageScene>> {
        let frame = self.frame;
        self.scenes.get_mut(&page).map(|entry| {
            entry.used = frame;
            entry.scene.clone()
        })
    }

    /// Keeps the scene of `page` (made now, so it is used now); gives it back (the scene as it is kept: with no pixels in its images when a writing out lets go of them, see
    /// `release_pixels`).
    pub fn insert_scene(&mut self, page: usize, scene: Arc<PageScene>) -> Arc<PageScene> {
        self.remove_scene(page);
        self.scenes.insert(page, SceneEntry { scene, used: self.frame });
        if self.release_pixels {
            self.make_pictures_and_release_pixels(page);
        }
        let kept = self.scenes.get(&page).map(|e| e.scene.clone()).expect("the scene was just kept");
        self.trim_scenes();
        kept
    }

    /// Makes the picture of each image of the scene of `page` as the first painting would (`image`), one at a time, and empties the image's pixels as soon as its picture is
    /// kept, so the pixels are never in the heap twice at once (one image's, at the most, besides the pictures). An image whose picture is not made (grey: no room) keeps its pixels.
    /// The painting finds the picture in the cache; an image with no pixels and no picture is broken (a writing out has no limit and keeps every picture between its frames).
    fn make_pictures_and_release_pixels(&mut self, page: usize) {
        let Some(mut entry) = self.scenes.remove(&page) else { return };
        if let Some(scene) = Arc::get_mut(&mut entry.scene) {
            for (cmd, command) in scene.display_list.iter_mut().enumerate() {
                if let ibis_pdf::scene::DisplayCmd::DrawImage { width, height, rgba, .. } = command {
                    if rgba.is_empty() {
                        continue;
                    }
                    let (w, h) = (*width, *height);
                    let pixels: &[u8] = rgba;
                    let slot = self.image(page, cmd, w, h, |reduction| ibis_office_base::body_picture::picture_from_rgba(w, h, pixels, reduction));
                    if !matches!(slot, ImageSlot::Gray) {
                        *rgba = Vec::new();
                    }
                }
            }
        }
        self.scenes.insert(page, entry);
    }

    /// Forgets the scene of `page` and the pictures made of it (its text was found out, or its source changed).
    pub fn remove_scene(&mut self, page: usize) {
        self.scenes.remove(&page);
        self.images.remove_where(|(p, _)| *p == page);
    }

    /// Forgets everything (the document is closed or another one is opened); the pictures are handed back (`take_dropped`).
    pub fn clear(&mut self) {
        self.scenes.clear();
        self.images.clear();
    }

    /// The picture of the file-held picture `cmd` of page `page` (`DrawPicture`), `natural` pixels as it was made, to be shown at `shown` device pixels (`None`: at its own size). It is
    /// read at the size to be shown (`ibis_pixels::cover_target`: never over its own size), by `make(target, reduction)` (`target` `None`: its own size). The one picture kept is used again
    /// while it covers the size asked and holds at most 4 times its area; otherwise it is dropped and read again (so zoomed in, it is read again from the file, never
    /// stretched from a smaller one). A writing out (`release_pixels`) asks for the own size and keeps what it made.
    pub fn picture(&mut self, page: usize, cmd: usize, natural: (u32, u32), shown: Option<(u32, u32)>, make: impl FnOnce(Option<(u32, u32)>, u32) -> Option<Arc<RenderImage>>) -> ImageSlot {
        let shown = if self.release_pixels { None } else { shown };
        let target = shown.and_then(|shown| ibis_pixels::cover_target(natural, shown));
        let need = target.unwrap_or(natural);
        let key = (page, cmd);
        if let (Some(&held), true) = (self.picture_sizes.get(&key), self.images.contains_key(&key)) {
            let area = |size: (u32, u32)| u64::from(size.0) * u64::from(size.1);
            let covers = held.0 >= need.0 && held.1 >= need.1;
            if covers && (self.release_pixels || area(held) <= area(need).saturating_mul(4)) {
                return self.image(page, cmd, held.0, held.1, |_| None);
            }
            self.images.remove(&key);
            self.picture_sizes.remove(&key);
        }
        self.picture_sizes.insert(key, need);
        self.image(page, cmd, need.0, need.1, |reduction| make(target, reduction))
    }

    /// The picture of the image `cmd` of page `page` (`width` x `height` pixels): the one kept, or made by `make(reduction)` when it fits (`reduction` is 1 unless
    /// the image is over the biggest texture).
    pub fn image(&mut self, page: usize, cmd: usize, width: u32, height: u32, make: impl FnOnce(u32) -> Option<Arc<RenderImage>>) -> ImageSlot {
        if let Some(found) = self.images.get(&(page, cmd)) {
            return match found {
                Some(image) => ImageSlot::Ready(image.clone()),
                None => ImageSlot::Broken,
            };
        }
        let mut reduction = texture_reduction(width, height, self.max_texture.unwrap_or_else(default_max_texture));
        // A picture within the biggest side is shown, never grey for its size: over the limit it is made smaller by a power of two until it fits (the user's decision, "within 16384 per side is shown").
        while gpu_bytes(width, height, reduction) > self.limit && width.max(height) / reduction > 1 {
            reduction *= 2;
        }
        let need = gpu_bytes(width, height, reduction);
        // (Grey only when even one pixel does not fit, or the rest of the application holds what leaves no room.)
        if need > self.limit || !self.make_room(need) {
            self.gray_last_frame += 1;
            self.gray_total += 1;
            return ImageSlot::Gray;
        }
        let image = make(reduction);
        self.loads += 1;
        self.images.insert((page, cmd), image.clone());
        match image {
            Some(image) => ImageSlot::Ready(image),
            None => ImageSlot::Broken,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_pdf::scene::{DisplayCmd, PageInfo, PdfRect};
    use ibis_pdf::ObjectId;

    // The frame, the total and what was dropped are the application's (the shared picture cache), so the tests take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub(super) fn turn() -> std::sync::MutexGuard<'static, ()> {
        let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
        ibis_office_base::picture_cache::take_dropped();
        guard
    }

    fn info(index: usize) -> PageInfo {
        let bounds = PdfRect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 100.0 };
        PageInfo { index, object_id: ObjectId::new(index as u32 + 1, 0), media_box: bounds, crop_box: bounds, rotate: 0 }
    }

    fn scene_of(index: usize) -> Arc<PageScene> {
        let bounds = PdfRect { x0: 0.0, y0: 0.0, x1: 10.0, y1: 10.0 };
        Arc::new(PageScene { info: info(index), display_list: vec![DisplayCmd::DrawImage { bounds, width: 2, height: 2, rgba: vec![255; 16] }], text_index: Default::default() })
    }

    fn picture(side: u32) -> Option<Arc<RenderImage>> {
        let buffer = image::RgbaImage::from_raw(side, side, vec![0; (side * side * 4) as usize])?;
        Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
    }

    fn is_ready(slot: &ImageSlot) -> bool {
        matches!(slot, ImageSlot::Ready(_))
    }

    fn small_cache(limit: usize) -> FixedLayoutCache {
        let mut cache = FixedLayoutCache::new(limit);
        cache.set_limit_exact(limit);
        cache
    }

    /// #323 A01: the bytes are those of the texture of the image as it is (width x height x 4), not the picture held and its texture twice.
    #[test]
    fn the_bytes_are_those_of_the_texture() {
        let _turn = turn();
        assert_eq!(gpu_bytes(64, 64, 1), 64 * 64 * 4);
        assert_eq!(gpu_bytes(2048, 1536, 1), 2048 * 1536 * 4);
        assert_eq!(gpu_bytes(4096, 4096, 2), 2048 * 2048 * 4);
        let mut cache = small_cache(10_000_000);
        cache.begin_frame();
        assert!(is_ready(&cache.image(0, 0, 100, 100, |_| picture(100))));
        cache.end_frame();
        assert_eq!(cache.stats().bytes, 100 * 100 * 4);
    }

    /// #323 D01 / G3: the texture is the image's own size; only an image over the biggest texture is made smaller, by a power of two.
    #[test]
    fn only_an_image_over_the_biggest_texture_is_made_smaller() {
        let _turn = turn();
        assert_eq!(texture_reduction(1000, 750, 8192), 1, "a picture is never made for the size it is shown at, and never grown");
        assert_eq!(texture_reduction(8192, 100, 8192), 1);
        assert_eq!(texture_reduction(8193, 100, 8192), 2);
        assert_eq!(texture_reduction(20_000, 100, 8192), 4);
        assert_eq!(texture_reduction(100, 40_000, 4096), 16);
        assert_eq!(texture_reduction(0, 0, 8192), 1);
        let mut cache = small_cache(100_000_000);
        cache.set_max_texture(64);
        cache.begin_frame();
        let mut made_for = 0;
        assert!(is_ready(&cache.image(0, 0, 200, 100, |r| { made_for = r; picture(50) })));
        assert_eq!(made_for, 4);
        assert_eq!(cache.stats().bytes, 50 * 50 * 4, "the bytes are those of the picture made (the test's picture is square)");
    }

    /// L07 (image limit): a picture of 16000 x 16000 shown at its own size or over it is read whole (no target: nothing to shrink to, no CPU budget) and made the size the graphics card takes:
    /// whole when the card takes 16384, half when it takes 8192 (`texture_reduction`); and when even that does not fit the cache's limit it is the grey box, never made.
    #[test]
    fn l07_a_picture_shown_over_its_own_size_is_read_whole_and_made_to_the_biggest_texture() {
        let _turn = turn();
        for (max_texture, reduction) in [(8192u32, 2u32), (16384, 1)] {
            let mut cache = small_cache(gpu_bytes(16000, 16000, reduction));
            cache.set_max_texture(max_texture);
            cache.begin_frame();
            let mut made = None;
            // Shown at 20000 x 20000 device pixels (zoomed in): over its own size.
            let slot = cache.picture(0, 0, (16000, 16000), Some((20_000, 20_000)), |target, reduction| {
                made = Some((target, reduction));
                picture(8)
            });
            assert!(is_ready(&slot), "{max_texture}");
            assert_eq!(made, Some((None, reduction)), "no target (read at its own size), the reduction the card needs: {max_texture}");
            assert_eq!(gpu_bytes(16000, 16000, reduction), (16000 / reduction as usize) * (16000 / reduction as usize) * 4);
            cache.end_frame();
        }
        // The whole texture one byte over the cache's limit: not grey (a side within 16384 is shown): made half the size.
        let mut cache = small_cache(gpu_bytes(16000, 16000, 1) - 1);
        cache.set_max_texture(16384);
        cache.begin_frame();
        let mut got = 0;
        let slot = cache.picture(0, 0, (16000, 16000), Some((16000, 16000)), |_, reduction| {
            got = reduction;
            picture(8)
        });
        assert!(is_ready(&slot));
        assert_eq!(got, 2);
        // At 8192 the half of it (a quarter of the bytes) fits the same limit.
        let mut cache = small_cache(gpu_bytes(16000, 16000, 1) - 1);
        cache.set_max_texture(8192);
        cache.begin_frame();
        assert!(is_ready(&cache.picture(0, 0, (16000, 16000), Some((16000, 16000)), |_, reduction| {
            assert_eq!(reduction, 2);
            picture(8)
        })));
    }

    /// L07: what the limit is for such a picture, from the definitions (`limit_for`, `limit_from_budget`): the one picture of 16000 x 16000 whole is `gpu_bytes(.., 1)`; whether a kind of
    /// machine takes it in a cache of its own is what its limit says (a desktop with the graphics memory a Mac of 16 GB offers does; a phone or a browser does not: grey there).
    #[test]
    fn l07_every_machine_shows_a_whole_16000_square_picture_smaller_where_its_limit_says() {
        let _turn = turn();
        use ibis_office_base::picture_cache::{Machine, limit_for};
        let whole = gpu_bytes(16000, 16000, 1);
        let half = gpu_bytes(16000, 16000, 2);
        // A desktop with an integrated GPU (a Mac: Metal's recommended working set of a Mac of 16 GB is about 12 GB).
        let mac = limit_for(Machine::Desktop, Some(12_124 << 20), true);
        let no_budget = limit_for(Machine::Desktop, None, false);
        let phone = limit_for(Machine::Phone, Some(3 << 30), true);
        let web = limit_for(Machine::Web, None, false);
        println!("whole {whole}, half {half}; limits: Mac of 16 GB {mac}, desktop with no budget {no_budget}, phone {phone}, web {web}");
        // Every machine shows it (a side within 16384 is never grey); how much smaller is the machine's own (its limit).
        let mut reductions = Vec::new();
        for (name, limit) in [("mac", mac), ("no budget", no_budget), ("phone", phone), ("web", web)] {
            let mut cache = small_cache(limit);
            cache.set_max_texture(16384);
            cache.begin_frame();
            let mut got = 0;
            let slot = cache.picture(0, 0, (16000, 16000), Some((16000, 16000)), |_, reduction| {
                got = reduction;
                picture(8)
            });
            assert!(is_ready(&slot), "{name}");
            assert!(gpu_bytes(16000, 16000, got) <= limit.max(MIN_LIMIT), "{name}: {got}");
            assert!(got == 1 || gpu_bytes(16000, 16000, got / 2) > limit, "{name}: not smaller than it has to be ({got})");
            reductions.push((name, got));
        }
        println!("reductions {reductions:?}");
        assert_eq!(reductions[0].1, 1, "a Mac of 16 GB shows it whole");
        assert!(reductions[2].1 > 1 && reductions[3].1 > 1, "a phone and a browser show it smaller");
    }

    /// L07: a side of 16385 is over the app's one limit: the picture is not read (an error, so the slot is a broken picture and no pixels are made); 16384 is read.
    #[test]
    fn l07_a_side_of_16385_is_shrunk_or_refused_and_not_read() {
        use image::ImageEncoder as _;
        let _turn = turn();
        let png_of = |width: u32| {
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new(&mut out).write_image(&vec![200u8; width as usize], width, 1, image::ExtendedColorType::L8).unwrap();
            out
        };
        let (over, at) = (png_of(16385), png_of(16384));
        // A kind read shrunk is made to fit the limit (K0298); one that is not (a GIF, here a page of that width with one dot) is refused before anything is made of it.
        assert_eq!(ibis_pixels::read_at(&over, None).map(|image| image.dimensions()), Ok((16384, 1)));
        assert_eq!(ibis_pixels::read_at(&at, None).map(|image| image.dimensions()), Ok((16384, 1)));
        let dot: &[u8] = &[0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, 0, 0, 0, 255, 255, 255, 2, 2, 0x44, 0x01, 0, 0x3b];
        let gif_of = |width: u16| [b"GIF89a".as_slice(), &width.to_le_bytes(), &1u16.to_le_bytes(), &[0, 0, 0], dot].concat();
        assert_eq!(ibis_pixels::read_at(&gif_of(16384), None).map(|image| image.dimensions()), Ok((16384, 1)), "the GIF itself is sound");
        let refused = gif_of(16385);
        assert_eq!(ibis_pixels::read_at(&refused, None), Err(ibis_pixels::Error::TooLarge));
        let mut cache = small_cache(100_000_000);
        cache.begin_frame();
        let slot = cache.picture(0, 0, (16385, 1), None, |target, _| {
            ibis_pixels::read_at(&refused, target).ok()?;
            picture(8)
        });
        assert!(matches!(slot, ImageSlot::Broken), "a refused picture is not a grey box that is asked for again and again");
    }

    /// #323 A03: over the limit, what no frame uses is dropped, the least recently used first, and handed back to be taken out of the atlas.
    #[test]
    fn the_least_recently_used_is_dropped_and_handed_back() {
        let _turn = turn();
        // A picture of 5 x 5 costs 100 bytes; the limit holds two.
        let mut cache = small_cache(250);
        for page in 0..3 {
            cache.begin_frame();
            assert!(is_ready(&cache.image(page, 0, 5, 5, |_| picture(5))));
            cache.end_frame();
        }
        let stats = cache.stats();
        assert!(stats.bytes <= 250 && stats.images == 2, "{stats:?}");
        assert_eq!(cache.take_dropped().len(), 1, "the picture dropped is handed back, to be taken out of the sprite atlas");
        assert!(cache.take_dropped().is_empty());
        cache.begin_frame();
        assert!(is_ready(&cache.image(0, 0, 5, 5, |_| picture(5))));
        cache.end_frame();
        assert_eq!(cache.stats().loads, 4);
        assert_eq!(cache.take_dropped().len(), 1);
        cache.begin_frame();
        assert!(is_ready(&cache.image(2, 0, 5, 5, |_| panic!("a hit does not load"))));
        cache.end_frame();
    }

    /// #323 E01 / E03: what a frame uses is not dropped in it: the picture that does not fit is grey, the others are kept, the frame after is the same, and when the
    /// frame asks for fewer the grey one is made.
    #[test]
    fn a_frame_keeps_what_it_uses_and_leaves_the_one_that_does_not_fit_grey() {
        let _turn = turn();
        let mut cache = small_cache(250);
        for _ in 0..3 {
            cache.begin_frame();
            assert!(is_ready(&cache.image(0, 0, 5, 5, |_| picture(5))));
            assert!(is_ready(&cache.image(0, 1, 5, 5, |_| picture(5))));
            assert!(matches!(cache.image(0, 2, 5, 5, |_| picture(5)), ImageSlot::Gray));
            cache.end_frame();
            assert_eq!(cache.stats().gray_last_frame, 1);
        }
        assert_eq!(cache.stats().loads, 2, "the two that fit are made once, not again every frame");
        assert!(cache.take_dropped().is_empty(), "nothing in use is dropped");
        cache.begin_frame();
        assert!(is_ready(&cache.image(0, 0, 5, 5, |_| picture(5))));
        assert!(is_ready(&cache.image(0, 2, 5, 5, |_| picture(5))));
        cache.end_frame();
        assert_eq!(cache.stats().gray_last_frame, 0);
        assert_eq!(cache.take_dropped().len(), 1, "the one not asked for went, and is handed back");
    }

    /// #323 E07: a cache with its limit taken off (a writing out) leaves no picture grey, however many and however big.
    #[test]
    fn a_cache_without_a_limit_leaves_nothing_grey() {
        let _turn = turn();
        let mut cache = small_cache(100);
        cache.set_limit_exact(usize::MAX / 4);
        cache.begin_frame();
        for cmd in 0..50 {
            assert!(is_ready(&cache.image(0, cmd, 20, 20, |_| picture(20))), "picture {cmd}");
        }
        cache.end_frame();
        assert_eq!(cache.stats().gray_total, 0);
    }

    /// #323 A06: an image over the limit by itself is never made; a limit of 0 keeps nothing; a change of the limit takes effect at once and hands the pictures back;
    /// a limit asked for is never under the floor.
    #[test]
    fn the_edges_of_the_limit() {
        let _turn = turn();
        let mut cache = small_cache(100);
        cache.begin_frame();
        // An image over the limit by itself is shown made smaller (a power of two, until it fits), not grey.
        let mut shown = 0;
        assert!(is_ready(&cache.image(0, 0, 100, 100, |reduction| {
            shown = reduction;
            picture(1)
        })));
        assert!(shown > 1 && gpu_bytes(100, 100, shown) <= 100 && gpu_bytes(100, 100, shown / 2) > 100, "{shown}");
        cache.end_frame();
        let mut none = small_cache(0);
        none.begin_frame();
        assert!(matches!(none.image(0, 0, 1, 1, |_| panic!("not made")), ImageSlot::Gray));
        none.end_frame();
        let mut cache = small_cache(10_000);
        cache.begin_frame();
        assert!(is_ready(&cache.image(0, 0, 5, 5, |_| picture(5))));
        cache.end_frame();
        assert_eq!(cache.stats().images, 1);
        cache.set_limit_exact(50);
        assert_eq!(cache.stats().images, 0, "nothing in use: dropped at once");
        assert_eq!(cache.take_dropped().len(), 1);
        let mut cache = FixedLayoutCache::new(1);
        cache.set_limit(1);
        assert_eq!(cache.stats().limit, MIN_LIMIT);
        let mut cache = small_cache(10_000);
        cache.begin_frame();
        assert!(matches!(cache.image(0, 0, 5, 5, |_| None), ImageSlot::Broken));
        assert!(matches!(cache.image(0, 0, 5, 5, |_| panic!("not decoded again")), ImageSlot::Broken));
        cache.end_frame();
    }

    /// #323 B04 / C6: the scenes are kept up to a number of pages (not by bytes), the least recently used going first; the page a frame shows stays; a scene dropped
    /// takes the pictures of its images with it and hands them back.
    #[test]
    fn scenes_are_kept_by_their_number_and_take_their_pictures() {
        let _turn = turn();
        let mut cache = small_cache(10_000_000);
        cache.set_scene_limit(2);
        for page in 0..2 {
            cache.begin_frame();
            cache.insert_scene(page, scene_of(page));
            assert!(is_ready(&cache.image(page, 0, 10, 10, |_| picture(10))));
            cache.end_frame();
        }
        assert_eq!(cache.stats().scenes, 2);
        cache.begin_frame();
        cache.insert_scene(2, scene_of(2));
        assert!(is_ready(&cache.image(2, 0, 10, 10, |_| picture(10))));
        cache.end_frame();
        let stats = cache.stats();
        assert_eq!((stats.scenes, stats.images), (2, 2), "{stats:?}");
        assert!(cache.scene(0).is_none() && cache.scene(1).is_some() && cache.scene(2).is_some());
        assert_eq!(cache.take_dropped().len(), 1);
        let mut cache = small_cache(10_000_000);
        cache.set_scene_limit(1);
        cache.begin_frame();
        for page in 0..3 {
            cache.insert_scene(page, scene_of(page));
        }
        assert_eq!(cache.stats().scenes, 3);
        cache.end_frame();
        assert_eq!(cache.stats().scenes, 3, "what the frame showed stays");
        cache.begin_frame();
        cache.end_frame();
        assert_eq!(cache.stats().scenes, 1);
    }

    /// #323 A02: what a scene holds is not counted: a scene with pixels costs no graphics bytes.
    #[test]
    fn a_scene_costs_no_graphics_bytes() {
        let _turn = turn();
        let mut cache = small_cache(1000);
        cache.begin_frame();
        cache.insert_scene(0, scene_of(0));
        cache.end_frame();
        assert_eq!(cache.stats().bytes, 0);
    }

    /// #323: a warning of the system about the memory drops what is not in use at the next frame and takes the limit to 75% (never under the floor).
    #[test]
    fn the_limit_by_the_budget_is_an_eighth_and_not_under_the_least() {
        assert_eq!(limit_from_budget(12288 << 20), 1536 << 20, "a 16 GB Mac: 12 GB recommended, an eighth is 1.5 GB");
        assert_eq!(limit_from_budget(1 << 30), MIN_LIMIT, "a small budget is not below the least");
        assert_eq!(limit_from_budget(0), MIN_LIMIT);
        assert!(limit_from_budget(24 << 30) > limit_from_budget(12 << 30), "more memory, a bigger limit");
    }

    #[test]
    fn a_memory_warning_drops_what_is_not_in_use() {
        let _turn = turn();
        let mut cache = FixedLayoutCache::new(MIN_LIMIT * 4);
        cache.begin_frame();
        assert!(is_ready(&cache.image(0, 0, 5, 5, |_| picture(5))));
        cache.end_frame();
        cache.begin_frame();
        cache.shed_for_memory_warning();
        assert_eq!(cache.stats().images, 0);
        assert_eq!(cache.stats().limit, MIN_LIMIT * 3);
        assert_eq!(cache.take_dropped().len(), 1);
        cache.end_frame();
    }

    /// #323 B08: everything is forgotten when the document goes, and the pictures are handed back.
    #[test]
    fn clear_forgets_everything_and_hands_the_pictures_back() {
        let _turn = turn();
        let mut cache = small_cache(10_000);
        cache.begin_frame();
        cache.insert_scene(0, scene_of(0));
        assert!(is_ready(&cache.image(0, 0, 10, 10, |_| picture(10))));
        cache.clear();
        let stats = cache.stats();
        assert_eq!((stats.scenes, stats.images, stats.bytes), (0, 0, 0));
        assert_eq!(cache.take_dropped().len(), 1);
    }

    /// A writing out (K0068: the DocuWorks scans of 125 to 144 MB): the scene kept lets go of the pixels of its images once their pictures are made, so the pixels are not twice in the
    /// heap; the painting finds the pictures, which are the pixels (in the order of a picture: BGRA). A cache that is not writing out keeps the pixels as before.
    #[test]
    fn a_writing_out_lets_go_of_the_pixels_once_the_pictures_are_made() {
        let _turn = turn();
        let image_scene = || {
            let rect = PdfRect { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0 };
            let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| i as u8).collect();
            let info = PageInfo { index: 0, object_id: ibis_pdf::ObjectId::new(1, 0), media_box: rect, crop_box: rect, rotate: 0 };
            Arc::new(PageScene { info, display_list: vec![DisplayCmd::DrawImage { bounds: rect, width: 4, height: 4, rgba }], text_index: Default::default() })
        };
        let pixels_left = |scene: &PageScene| match &scene.display_list[0] {
            DisplayCmd::DrawImage { rgba, .. } => rgba.len(),
            _ => unreachable!(),
        };
        let mut keeping = small_cache(10_000_000);
        keeping.begin_frame();
        let scene = keeping.insert_scene(0, image_scene());
        assert_eq!(pixels_left(&scene), 64, "a cache that is not writing out keeps the pixels");
        keeping.end_frame();

        let mut writing = small_cache(10_000_000);
        writing.set_release_pixels(true);
        writing.begin_frame();
        let scene = writing.insert_scene(0, image_scene());
        assert_eq!(pixels_left(&scene), 0, "the pixels went to the picture");
        let made = writing.stats().loads;
        // The painting asks for the picture: the one kept (made again would be a load, and the pixels are gone).
        assert!(is_ready(&writing.image(0, 0, 4, 4, |_| panic!("not made again"))));
        assert_eq!(writing.stats().loads, made);
        writing.end_frame();
    }
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    fn fake(side: u32) -> Option<Arc<RenderImage>> {
        let pixels = vec![255u8; (side * side * 4) as usize];
        ibis_office_base::body_picture::picture_from_rgba(side, side, &pixels, 1)
    }

    #[test]
    fn a_picture_is_read_again_at_the_size_it_is_shown_and_never_kept_in_two_sizes() {
        let _turn = super::tests::turn();
        let mut cache = FixedLayoutCache::new(1 << 30);
        let natural = (4000, 4000);
        let mut asked = Vec::new();
        // Small first: read at the size shown, not its own.
        cache.picture(0, 0, natural, Some((500, 500)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked, vec![Some((500, 500))]);
        // The same size again: kept.
        cache.picture(0, 0, natural, Some((500, 500)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked.len(), 1);
        // Zoomed in: read again from the file at the bigger size, one picture held.
        cache.picture(0, 0, natural, Some((2000, 2000)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked.last(), Some(&Some((2000, 2000))));
        assert_eq!(cache.stats().images, 1);
        // Zoomed back to far less than it holds: read again smaller, still one picture.
        cache.picture(0, 0, natural, Some((500, 500)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked.last(), Some(&Some((500, 500))));
        assert_eq!(cache.stats().images, 1);
        // Shown bigger than its own size: its own size (None), never upscaled.
        cache.picture(0, 1, natural, Some((9000, 9000)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked.last(), Some(&None));
    }

    #[test]
    fn a_writing_out_reads_the_picture_at_its_own_size() {
        let _turn = super::tests::turn();
        let mut cache = FixedLayoutCache::new(1 << 30);
        cache.set_release_pixels(true);
        let mut asked = Vec::new();
        cache.picture(0, 0, (4000, 4000), Some((100, 100)), |t, _| { asked.push(t); fake(8) });
        assert_eq!(asked, vec![None]);
    }
}
