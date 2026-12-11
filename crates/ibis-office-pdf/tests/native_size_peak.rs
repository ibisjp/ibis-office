// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! L07 (image limit, `tasks/doc/test-design/image-limit-per-side.md`): the memory of a 16000 x 16000 picture shown at its own size or over it (read whole, no CPU budget), made a texture the
//! graphics card takes: whole (card of 16384) or by half (8192). Heavy (1 GiB of pixels), so it is `#[ignore]`; run it alone: `cargo test --release -p ibis-office-pdf --test
//! native_size_peak -- --ignored --nocapture` (its own peak is printed and asserted).
use image::ImageEncoder as _;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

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
            let now = if new_size >= layout.size() { LIVE.fetch_add(new_size - layout.size(), SeqCst) + new_size - layout.size() } else { LIVE.fetch_sub(layout.size() - new_size, SeqCst) - (layout.size() - new_size) };
            PEAK.fetch_max(now, SeqCst);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
#[ignore = "heavy: 1 GiB of pixels; run alone with --ignored --nocapture"]
fn l07_a_16000_square_picture_at_its_own_size_stays_inside_the_memory_it_needs() {
    // A grey PNG of 16000 x 16000 (the file is small).
    let mut png = Vec::new();
    {
        let grey = vec![128u8; 16000 * 16000];
        image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter)
            .write_image(&grey, 16000, 16000, image::ExtendedColorType::L8)
            .unwrap();
    }
    for reduction in [2u32, 1] {
        let before = LIVE.load(SeqCst);
        PEAK.store(before, SeqCst);
        let read = ibis_pixels::read_at(&png, None).expect("a picture inside the limit is read whole");
        assert_eq!(read.dimensions(), (16000, 16000));
        let texture = ibis_office_base::body_picture::picture_from_rgba(read.width(), read.height(), read.as_raw(), reduction).expect("a texture");
        let peak = PEAK.load(SeqCst) - before;
        let gib = |bytes: usize| bytes as f64 / (1u64 << 30) as f64;
        println!("reduction {reduction}: peak {:.2} GiB over what was held (the pixels {:.2} GiB, the texture {:.2} GiB)", gib(peak), gib(16000 * 16000 * 4), gib(16000 / reduction as usize * (16000 / reduction as usize) * 4));
        // The pixels read whole, and the texture made from them: no third copy.
        let expected = 16000 * 16000 * 4 + 16000 / reduction as usize * (16000 / reduction as usize) * 4;
        assert!(peak <= expected + (64 << 20), "peak {peak} over {expected} + 64 MiB");
        drop(texture);
        drop(read);
    }
}
