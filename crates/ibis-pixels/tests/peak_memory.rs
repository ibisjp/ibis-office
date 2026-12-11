// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! image-limit L05 and L06 (`tasks/doc/test-design/image-limit-per-side.md`), with the memory counted: every allocation of this test program is counted (`Counting`), and the most held at once
//! while a picture is read is compared with what the design allows. A header that lies about its size is refused before anything of that size is made (at most 64 MiB held), and a picture
//! shrunk while it is read never holds its own whole RGBA. The tests take turns (`TURN`) so that the counts are their own.
use ibis_pixels::{Kind, decode_shrunk};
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

/// The most held at once (beyond what was held before) while `f` runs.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let out = f();
    (out, PEAK.load(Ordering::SeqCst).saturating_sub(before))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A PNG whose IHDR says `w` x `h` (8-bit RGB) and whose data is one empty IDAT: all there is of it is the header.
fn png_lying(w: u32, h: u32) -> Vec<u8> {
    let chunk = |kind: &[u8; 4], data: &[u8]| {
        let mut c = (data.len() as u32).to_be_bytes().to_vec();
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        c.extend_from_slice(&body);
        c.extend_from_slice(&crc32(&body).to_be_bytes());
        c
    };
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    file.extend_from_slice(&chunk(b"IHDR", &ihdr));
    file.extend_from_slice(&chunk(b"IDAT", &[]));
    file
}

const MIB: usize = 1 << 20;

/// L05: a header that says 20000 x 1 or 16385 x 16385 is refused before any allocation of that size, in every format that is read shrunk: at most 64 MiB held.
#[test]
fn l05_a_lying_header_is_refused_with_little_memory() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for (w, h) in [(20000u32, 1u32), (16385, 16385)] {
        let (result, peak) = peak_of(|| decode_shrunk(&png_lying(w, h), Kind::Png, (10, 10)));
        assert!(result.is_err(), "PNG {w}x{h} is refused");
        assert!(peak < 64 * MIB, "PNG {w}x{h}: {} MiB held", peak / MIB);
    }
    // A JPEG (SOF0: height then width), a bitmap (width at 18, height at 22) and a GIF (the logical screen at 6 and 8) made small, then made to lie.
    let small = image::RgbImage::from_fn(8, 8, |x, y| image::Rgb([x as u8 * 30, y as u8 * 30, 7]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80).encode_image(&small).unwrap();
    let sof = jpeg.windows(2).position(|p| p == [0xff, 0xc0]).unwrap();
    jpeg[sof + 5..sof + 7].copy_from_slice(&1u16.to_be_bytes());
    jpeg[sof + 7..sof + 9].copy_from_slice(&u16::MAX.to_be_bytes());
    let (result, peak) = peak_of(|| decode_shrunk(&jpeg, Kind::Jpeg, (10, 10)));
    assert!(result.is_err() && peak < 64 * MIB, "JPEG 65535 x 1: {:?}, {} MiB", result.is_ok(), peak / MIB);
    let mut bmp = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut bmp).encode(small.as_raw(), 8, 8, image::ExtendedColorType::Rgb8).unwrap();
    bmp[18..22].copy_from_slice(&20000u32.to_le_bytes());
    let (result, peak) = peak_of(|| decode_shrunk(&bmp, Kind::Bmp, (10, 10)));
    assert!(result.is_err() && peak < 64 * MIB, "BMP 20000 x 8: {:?}, {} MiB", result.is_ok(), peak / MIB);
}

/// L05 for the rest of the formats (a GIF, a TIFF, a WebP): a header that says 20000 x 8 or 16385 x 16385 is refused, with little held.
#[test]
fn l05_a_lying_header_of_a_gif_a_tiff_and_a_webp_is_refused_with_little_memory() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let small = image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([x as u8 * 30, y as u8 * 30, 7, 255]));
    // A GIF: the logical screen (width at 6, height at 8, little endian u16).
    let mut gif = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut gif).encode(small.as_raw(), 8, 8, image::ExtendedColorType::Rgba8).unwrap();
    gif[6..8].copy_from_slice(&20000u16.to_le_bytes());
    let (result, peak) = peak_of(|| ibis_pixels::read_at(&gif, Some((10, 10))));
    assert!(result.is_err() && peak < 64 * MIB, "GIF 20000 x 8: {:?}, {} MiB", result.is_ok(), peak / MIB);
    // A TIFF: the ImageWidth entry (tag 256) of the first directory.
    let mut tiff = Vec::new();
    image::ImageEncoder::write_image(image::codecs::tiff::TiffEncoder::new(std::io::Cursor::new(&mut tiff)), small.as_raw(), 8, 8, image::ExtendedColorType::Rgba8).unwrap();
    let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(tiff[ifd..ifd + 2].try_into().unwrap()) as usize;
    let entry = (0..count).map(|n| ifd + 2 + n * 12).find(|&at| u16::from_le_bytes(tiff[at..at + 2].try_into().unwrap()) == 256).expect("ImageWidth");
    tiff[entry + 8..entry + 12].copy_from_slice(&20000u32.to_le_bytes());
    let (result, peak) = peak_of(|| ibis_pixels::read_at(&tiff, Some((10, 10))));
    assert!(result.is_err() && peak < 64 * MIB, "TIFF 20000 x 8: {:?}, {} MiB", result.is_ok(), peak / MIB);
    // A WebP (extended format: the canvas is width - 1 and height - 1 in three bytes each): 16385 x 16385.
    let canvas = |v: u32| (v - 1).to_le_bytes()[..3].to_vec();
    let mut chunk = vec![0u8; 4];
    chunk.extend(canvas(16385));
    chunk.extend(canvas(16385));
    let mut webp = b"RIFF".to_vec();
    webp.extend(((4 + 8 + chunk.len()) as u32).to_le_bytes());
    webp.extend(b"WEBPVP8X");
    webp.extend((chunk.len() as u32).to_le_bytes());
    webp.extend(chunk);
    let (result, peak) = peak_of(|| ibis_pixels::read_at(&webp, Some((10, 10))));
    assert!(result.is_err() && peak < 64 * MIB, "WebP 16385 x 16385: {:?}, {} MiB", result.is_ok(), peak / MIB);
}

/// L06 (a smaller one, in every run): a 4000 x 4000 PNG (64 MB of RGBA if it were made whole) shrunk to 200 x 200 holds well under that: under 20 MiB.
#[test]
fn l06_a_big_png_is_shrunk_without_its_whole_rgba() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (4000u32, 4000u32);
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
    let (result, peak) = peak_of(|| decode_shrunk(&file, Kind::Png, (200, 200)));
    let shrunk = result.expect("shrunk");
    assert_eq!((shrunk.width(), shrunk.height()), (200, 200));
    assert_eq!(shrunk.get_pixel(100, 100).0, [10, 120, 200, 255]);
    assert!(peak < 20 * MIB, "{} MiB held (the whole RGBA would be 61 MiB)", peak / MIB);
}
