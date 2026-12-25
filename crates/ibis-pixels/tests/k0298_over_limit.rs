// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0298 (`tasks/doc/test-design/K0298.md`): a picture with a side over 16384 px is not refused: it is read shrunk on the CPU (no side of what is made over the limit), with
//! the memory held while it is read bounded by what is made, not by the picture's own size; a picture bomb (a huge declared size in a small file whose data cannot fill it)
//! is still refused, with little memory and time. Every allocation of this program is counted (`Counting`, as `peak_memory.rs`); the tests take turns (`TURN`).
use ibis_pixels::{Kind, decode_shrunk, read_at};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TURN: Mutex<()> = Mutex::new(());

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = HELD.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
        PEAK.fetch_max(now, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size > layout.size() {
            let now = HELD.fetch_add(new_size - layout.size(), Ordering::SeqCst) + new_size - layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        } else {
            HELD.fetch_sub(layout.size() - new_size, Ordering::SeqCst);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const MIB: usize = 1 << 20;

/// The colours of the eight bands of the samples (`make.py`), left to right (top to bottom in the tall one).
const BANDS: [[u8; 3]; 8] = [[230, 30, 30], [30, 160, 40], [40, 60, 220], [240, 200, 20], [150, 40, 170], [20, 190, 200], [250, 130, 20], [90, 90, 90]];

fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let out = f();
    (out, PEAK.load(Ordering::SeqCst).saturating_sub(before))
}

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../test/fixtures/office-truth/k0298-big-pictures/{name}", env!("CARGO_MANIFEST_DIR"))).expect("the sample (make.py)")
}

/// The eight bands at their middles: each the colour it has in the file (within `tol`: a JPEG's).
fn assert_bands(img: &image::RgbaImage, vertical_bands: bool, tol: u8, what: &str) {
    let (w, h) = img.dimensions();
    for (n, rgb) in BANDS.iter().enumerate() {
        let (x, y) = if vertical_bands { ((w as usize * (2 * n + 1) / 16) as u32, h / 2) } else { (w / 2, (h as usize * (2 * n + 1) / 16) as u32) };
        let p = img.get_pixel(x, y).0;
        assert!((0..3).all(|c| p[c].abs_diff(rgb[c]) <= tol) && p[3] == 255, "{what}: band {n} at ({x}, {y}) is {p:?}, not {rgb:?}");
    }
}

/// X01: the 20000 x 64 PNG read shrunk to 2000 x 8 (a tenth): read, with its eight bands.
#[test]
fn x01_a_png_wider_than_the_limit_is_read_shrunk() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let img = decode_shrunk(&sample("wide-20000x64.png"), Kind::Png, (2000, 8)).expect("K0298: a 20000 px wide PNG is read shrunk, not refused");
    assert_eq!(img.dimensions(), (2000, 8));
    assert_bands(&img, true, 0, "X01 wide PNG");
}

/// X02: the 64 x 20000 PNG and the 17000 x 120 JPEG, read shrunk the same way.
#[test]
fn x02_a_tall_png_and_a_wide_jpeg_are_read_shrunk() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let img = decode_shrunk(&sample("tall-64x20000.png"), Kind::Png, (8, 2000)).expect("K0298: a 20000 px tall PNG is read shrunk");
    assert_eq!(img.dimensions(), (8, 2000));
    assert_bands(&img, false, 0, "X02 tall PNG");
    let img = decode_shrunk(&sample("wide-17000x120.jpg"), Kind::Jpeg, (1700, 12)).expect("K0298: a 17000 px wide JPEG is read shrunk");
    assert_eq!(img.dimensions(), (1700, 12));
    assert_bands(&img, true, 8, "X02 wide JPEG");
}

/// X03: asked for no size (`read_at(.., None)`: as it is), a picture over the limit comes shrunk to fit it, in its own shape: 20000 x 64 as 16384 x 52 (64 x 16384/20000 =
/// 52.4), within a pixel.
#[test]
fn x03_asked_for_its_own_size_it_comes_at_the_limit_in_its_shape() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let img = read_at(&sample("wide-20000x64.png"), None).expect("K0298: read, not refused");
    let (w, h) = img.dimensions();
    assert!(w <= ibis_ooxml::image_limit::MAX_SIDE && h <= ibis_ooxml::image_limit::MAX_SIDE, "{w} x {h}: no side over the limit");
    assert_eq!(w, ibis_ooxml::image_limit::MAX_SIDE, "the longer side is the limit");
    assert!(h.abs_diff(52) <= 1, "its shape: 16384 x {h}, not 16384 x 52");
    assert_bands(&img, true, 0, "X03");
    let img = read_at(&sample("wide-20000x64.png"), Some((2000, 8))).expect("K0298: read at a size, not refused");
    assert_eq!(img.dimensions(), (2000, 8));
}

/// X04: the memory: a 20000 x 20000 PNG (1526 MiB of RGBA if it were made whole) read shrunk to 1000 x 1000 holds under 32 MiB (what is made is 3.8 MiB; the rows of the source
/// and the sums of the shrinking are its width's).
#[test]
fn x04_a_huge_png_is_read_with_memory_bounded_by_what_is_made() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (20000u32, 20000u32);
    // (The encoder writes into a shared vector: its writer keeps what it writes to until it is dropped.)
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
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().unwrap().into_stream_writer().unwrap();
        let mut row = Vec::with_capacity(w as usize * 3);
        for x in 0..w as usize {
            row.extend_from_slice(&BANDS[x * 8 / w as usize]);
        }
        for _ in 0..h {
            std::io::Write::write_all(&mut writer, &row).unwrap();
        }
        writer.finish().unwrap();
    }
    let file = shared.borrow().clone();
    let (result, peak) = peak_of(|| decode_shrunk(&file, Kind::Png, (1000, 1000)));
    let img = result.expect("K0298: a 20000 x 20000 PNG is read shrunk");
    assert_eq!(img.dimensions(), (1000, 1000));
    assert_bands(&img, true, 0, "X04");
    assert!(peak < 32 * MIB, "X04: {} MiB held (the whole RGBA would be 1526 MiB)", peak / MIB);
}

/// X05: bombs: a PNG that says 1000000 x 1000000 or 20000 x 20000 and holds two rows (5.8 KB and 200 bytes), and a JPEG that says 65535 x 65535, are refused, holding under
/// 64 MiB, in under 5 s each.
#[test]
#[allow(clippy::disallowed_methods)] // A native test: the time a bomb takes (no wasm here).
fn x05_a_bomb_is_still_refused_with_little_memory_and_time() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for name in ["bomb-1000000-square.png", "bomb-20000-square.png"] {
        let bytes = sample(name);
        let start = std::time::Instant::now();
        let (shrunk, peak) = peak_of(|| decode_shrunk(&bytes, Kind::Png, (1000, 1000)));
        let (whole, peak_whole) = peak_of(|| read_at(&bytes, None));
        let took = start.elapsed();
        assert!(shrunk.is_err() && whole.is_err(), "{name}: refused ({:?}, {:?})", shrunk.is_ok(), whole.is_ok());
        assert!(peak.max(peak_whole) < 64 * MIB, "{name}: {} MiB held", peak.max(peak_whole) / MIB);
        assert!(took.as_secs_f32() < 5.0, "{name}: {took:?}");
    }
    let small = image::RgbImage::from_fn(8, 8, |x, y| image::Rgb([x as u8 * 30, y as u8 * 30, 7]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80).encode_image(&small).unwrap();
    let sof = jpeg.windows(2).position(|p| p == [0xff, 0xc0]).unwrap();
    jpeg[sof + 5..sof + 7].copy_from_slice(&u16::MAX.to_be_bytes());
    jpeg[sof + 7..sof + 9].copy_from_slice(&u16::MAX.to_be_bytes());
    let (result, peak) = peak_of(|| decode_shrunk(&jpeg, Kind::Jpeg, (1000, 1000)));
    assert!(result.is_err() && peak < 64 * MIB, "JPEG 65535 x 65535: {:?}, {} MiB", result.is_ok(), peak / MIB);
}
