// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0181 (`tasks/doc/test-design/image-limit-per-side.md` §11 & `K0181-sec11-baseline.md`):
//! measures peak heap memory with a `Counting` global allocator when rendering an entire fixed-layout page holding many large `DisplayCmd::DrawPicture` images
//! (quarter turns, arbitrary-angle rotation, and skew) through `FixedLayoutCache` and `cache_draw_picture`.
use ibis_office_pdf::cache::{FixedLayoutCache, ImageSlot};
use ibis_office_pdf::render::cache_draw_picture;
use ibis_pdf::{DisplayCmd, PdfRect};
use image::ImageEncoder as _;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TURN: Mutex<()> = Mutex::new(());

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let now = LIVE.fetch_add(layout.size(), SeqCst) + layout.size();
            PEAK.fetch_max(now, SeqCst);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), SeqCst);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            let now = if new_size >= layout.size() {
                LIVE.fetch_add(new_size - layout.size(), SeqCst) + (new_size - layout.size())
            } else {
                LIVE.fetch_sub(layout.size() - new_size, SeqCst) - (layout.size() - new_size)
            };
            PEAK.fetch_max(now, SeqCst);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MIB: usize = 1 << 20;

fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = LIVE.load(SeqCst);
    PEAK.store(before, SeqCst);
    let out = f();
    (out, PEAK.load(SeqCst).saturating_sub(before))
}

/// Build a distinct `side x side` PNG with a per-picture stripe pattern, then drop the raw buffer before returning the encoded bytes.
fn make_distinct_png(side: u32, index: usize) -> Arc<[u8]> {
    let mut png = Vec::new();
    {
        let mut pixels = vec![((index * 19 + 31) % 251) as u8; (side as usize) * (side as usize)];
        // Give each picture distinct top/bottom bands so every encoded stream is unique.
        let band = (side as usize) * 16;
        let accent = ((index * 37 + 97) % 251) as u8;
        for px in &mut pixels[..band] {
            *px = accent;
        }
        image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter)
            .write_image(&pixels, side, side, image::ExtendedColorType::L8)
            .unwrap();
    }
    Arc::from(png)
}

/// Build `count` distinct `DisplayCmd::DrawPicture` commands laid out on one page, exercising quarter turns (0/90/180/270 + flips), an arbitrary angle (`Frame`), and a skew (`Skew`).
fn build_page_pictures(side: u32, count: usize) -> Vec<DisplayCmd> {
    assert!(count >= 3);
    let cell = 144.0f32;
    let mut cmds = Vec::with_capacity(count);
    for i in 0..count {
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        let bounds = PdfRect { x0: col * cell, y0: row * cell, x1: (col + 1.0) * cell, y1: (row + 1.0) * cell };
        let bytes = make_distinct_png(side, i);
        let cmd = if i == count - 2 {
            // 30-degree rotated square (`PictureTurn::Frame`, GPU-rotated path).
            let theta = 30.0f32.to_radians();
            let (c, s) = (theta.cos() * 100.0, theta.sin() * 100.0);
            DisplayCmd::DrawPicture { bounds, width: side, height: side, matrix: [c, s, -s, c, bounds.x0 + 40.0, bounds.y0 + 10.0], bytes }
        } else if i == count - 1 {
            // Sheared parallelogram (`PictureTurn::Skew`, CPU `read_placed` path at shown density).
            DisplayCmd::DrawPicture { bounds, width: side, height: side, matrix: [100.0, 0.0, 25.0, 100.0, bounds.x0, bounds.y0], bytes }
        } else {
            let rotation = ((i % 4) * 90) as u16;
            let flip_h = (i / 4) % 2 == 1;
            let flip_v = i % 3 == 2;
            DisplayCmd::picture(bounds, side, side, rotation, flip_h, flip_v, bytes)
        };
        cmds.push(cmd);
    }
    cmds
}

fn shown_size_for(bounds: PdfRect, matrix: [f32; 6], scale: f32, device: f32) -> (u32, u32) {
    let (w, h) = match ibis_pixels::picture_turn(matrix) {
        ibis_pixels::PictureTurn::Frame { size, .. } => (size.0 * scale, size.1 * scale),
        _ => ((bounds.x1 - bounds.x0) * scale, (bounds.y1 - bounds.y0) * scale),
    };
    ((w * device).ceil().max(1.0) as u32, (h * device).ceil().max(1.0) as u32)
}

fn render_all(cache: &mut FixedLayoutCache, cmds: &[DisplayCmd], scale: f32, device: f32) -> usize {
    cache.begin_frame();
    let mut ready = 0usize;
    for (idx, cmd) in cmds.iter().enumerate() {
        let DisplayCmd::DrawPicture { bounds, width, height, matrix, bytes } = cmd else {
            continue;
        };
        let shown = shown_size_for(*bounds, *matrix, scale, device);
        let slot = cache_draw_picture(cache, 0, idx, *bounds, (*width, *height), *matrix, bytes, shown, scale, device);
        match slot {
            ImageSlot::Ready(img) => {
                let sz = img.size(0);
                // Must be shrunk near shown size, never decoded at full native side.
                assert!(sz.width.0 > 0 && sz.height.0 > 0);
                assert!((sz.width.0 as u32) < *width && (sz.height.0 as u32) < *height, "picture {idx} was not shrunk: {:?} vs {}x{}", sz, width, height);
                ready += 1;
            }
            ImageSlot::Gray => panic!("picture {idx} returned Gray under generous cache"),
            ImageSlot::Broken => panic!("picture {idx} failed to decode"),
        }
    }
    cache.end_frame();
    ready
}

/// K0181 §11: 12 distinct 2500 x 2500 PNGs on one fixed-layout page (286.1 MiB full RGBA if materialized whole)
/// decode through `cache_draw_picture` into `FixedLayoutCache` with peak allocation delta < 32 MiB, and zoom in/out keeps 1 size per picture.
#[test]
fn k0181_multi_picture_page_peak_stays_far_below_full_rgba() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let side = 2500u32;
    let count = 12usize;
    let cmds = build_page_pictures(side, count);
    let mut cache = FixedLayoutCache::new(64 * MIB);

    let (ready, peak_render) = peak_of(|| render_all(&mut cache, &cmds, 1.0, 1.0));
    assert_eq!(ready, count);
    assert_eq!(cache.stats().images, count);
    assert!(cache.stats().bytes < 4 * MIB, "cached thumbnail bytes too high: {} MiB", cache.stats().bytes as f64 / MIB as f64);
    assert!(
        peak_render < 32 * MIB,
        "12 x {side}x{side} page peak {:.2} MiB exceeded 32 MiB (full RGBA sum = {:.1} MiB)",
        peak_render as f64 / MIB as f64,
        (count * side as usize * side as usize * 4) as f64 / MIB as f64
    );

    // Zoom in on picture 0 (4x) and then zoom back out (1x): cache keeps exactly one size per picture and peak stays bounded.
    let (_, peak_zoom) = peak_of(|| {
        for zoom in [4.0f32, 1.0f32] {
            let DisplayCmd::DrawPicture { bounds, width, height, matrix, bytes } = &cmds[0] else {
                unreachable!();
            };
            cache.begin_frame();
            let shown = shown_size_for(*bounds, *matrix, zoom, 1.0);
            let slot = cache_draw_picture(&mut cache, 0, 0, *bounds, (*width, *height), *matrix, bytes, shown, zoom, 1.0);
            assert!(matches!(slot, ImageSlot::Ready(_)));
            cache.end_frame();
        }
    });
    assert_eq!(cache.stats().images, count, "zoom in/out must not retain two sizes of the same picture");
    assert!(peak_zoom < 32 * MIB, "zoom in/out peak {:.2} MiB exceeded 32 MiB", peak_zoom as f64 / MIB as f64);
    eprintln!(
        "K0181 12x{side}x{side}: render peak {:.2} MiB, zoom peak {:.2} MiB, cache {:.2} MiB (full RGBA {:.1} MiB)",
        peak_render as f64 / MIB as f64,
        peak_zoom as f64 / MIB as f64,
        cache.stats().bytes as f64 / MIB as f64,
        (count * side as usize * side as usize * 4) as f64 / MIB as f64,
    );
}

/// K0181 §11 heavy baseline: 12 distinct 6000 x 6000 PNGs on one page (1,647.9 MiB = 1.61 GiB full RGBA)
/// stay under 64 MiB peak heap delta (< 4% of uncompressed RGBA).
#[test]
#[ignore = "heavy: 12 x 6000x6000 (1.61 GiB full RGBA); run alone with --ignored --nocapture"]
fn k0181_12x6000_page_peak_stays_far_below_full_rgba() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let side = 6000u32;
    let count = 12usize;
    let cmds = build_page_pictures(side, count);
    let mut cache = FixedLayoutCache::new(64 * MIB);

    let started = std::time::Instant::now();
    let (ready, peak_render) = peak_of(|| render_all(&mut cache, &cmds, 1.0, 1.0));
    let elapsed = started.elapsed();
    assert_eq!(ready, count);
    assert_eq!(cache.stats().images, count);
    assert!(cache.stats().bytes < 4 * MIB);
    let full_mib = (count * side as usize * side as usize * 4) as f64 / MIB as f64;
    let peak_mib = peak_render as f64 / MIB as f64;
    println!("K0181 12x{side}x{side}: render peak {peak_mib:.2} MiB ({:.2}% of {full_mib:.1} MiB full RGBA), cache {:.2} MiB, elapsed {:.2}s", peak_mib / full_mib * 100.0, cache.stats().bytes as f64 / MIB as f64, elapsed.as_secs_f64());
    assert!(peak_render < 64 * MIB, "12 x {side}x{side} page peak {peak_mib:.2} MiB exceeded 64 MiB");
}
