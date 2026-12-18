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

/// #369: 4000 x 4000 RGBA8 TIFF (61 MiB full RGBA) and 32-bit BMP (61 MiB full RGBA) shrink to 200 x 200 with < 20 MiB peak heap delta.
#[test]
fn issue369_large_tiff_rgba8_and_bmp32_shrink_with_bounded_peak() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (4000u32, 4000u32);

    // 1. 4000x4000 RGBA8 stripped TIFF (64 rows/strip, 61 MiB full RGBA).
    let tiff_bytes = {
        let mut buf = Vec::new();
        let mut enc = tiff::encoder::TiffEncoder::new(std::io::Cursor::new(&mut buf)).unwrap();
        let mut img = enc.new_image::<tiff::encoder::colortype::RGBA8>(w, h).unwrap();
        let strip_h = 64u32;
        img.rows_per_strip(strip_h).unwrap();
        let strip = [100u8, 150, 200, 220].repeat((w * strip_h) as usize);
        let mut y = 0u32;
        while y < h {
            let take = strip_h.min(h - y);
            img.write_strip(&strip[..(w * take * 4) as usize]).unwrap();
            y += take;
        }
        img.finish().unwrap();
        buf
    };
    let (res, peak_tiff) = peak_of(|| decode_shrunk(&tiff_bytes, Kind::Tiff, (200, 200)));
    let shrunk = res.expect("4000x4000 RGBA8 TIFF shrunk");
    assert_eq!(shrunk.dimensions(), (200, 200));
    assert_eq!(shrunk.get_pixel(100, 100).0, [100, 150, 200, 220]);
    eprintln!("issue369 4000x4000 TIFF-RGBA8 shrunk peak: {:.2} MiB (full RGBA 61.0 MiB)", peak_tiff as f64 / MIB as f64);
    assert!(peak_tiff < 20 * MIB, "TIFF-RGBA8 peak {:.2} MiB exceeded 20 MiB", peak_tiff as f64 / MIB as f64);
    drop(tiff_bytes);

    // 2. 4000x4000 32-bit BI_RGB BMP (61 MiB file; row-by-row reader never allocates a full RGBA buffer).
    let bmp_bytes = {
        let header_size = 40u32;
        let offset = 14 + header_size;
        let data_len = w * h * 4;
        let mut out = Vec::with_capacity(offset as usize + data_len as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(offset + data_len).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&header_size.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(h as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        let row = [50u8, 120, 210, 0].repeat(w as usize);
        for _ in 0..h {
            out.extend_from_slice(&row);
        }
        out
    };
    let (res, peak_bmp) = peak_of(|| decode_shrunk(&bmp_bytes, Kind::Bmp, (200, 200)));
    let shrunk = res.expect("4000x4000 BMP32 shrunk");
    assert_eq!(shrunk.dimensions(), (200, 200));
    assert_eq!(shrunk.get_pixel(100, 100).0, [210, 120, 50, 255]);
    eprintln!("issue369 4000x4000 BMP-32bit shrunk peak: {:.2} MiB (full RGBA 61.0 MiB)", peak_bmp as f64 / MIB as f64);
    assert!(peak_bmp < 20 * MIB, "BMP-32bit peak {:.2} MiB exceeded 20 MiB", peak_bmp as f64 / MIB as f64);
}

// ============================================================================
// #369 Stage 2: Desktop WebP Streaming Tests (T208, T209, T210, T213, T214)
// ============================================================================

struct LsbBitWriter {
    out: Vec<u8>,
    buf: u64,
    bits: u32,
}

impl LsbBitWriter {
    fn new() -> Self {
        Self { out: Vec::new(), buf: 0, bits: 0 }
    }
    fn put(&mut self, val: u32, n: u32) {
        self.buf |= u64::from(val) << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

fn write_vp8l_single(bw: &mut LsbBitWriter, sym: u8) {
    bw.put(1, 1); // is_simple
    bw.put(0, 1); // 1 symbol
    bw.put(1, 1); // 8-bit first symbol
    bw.put(u32::from(sym), 8);
}

/// Write a 4-symbol balanced (length-2) normal VP8L Huffman tree for sorted symbols `syms`.
/// Canonical LSB-reversed codes: syms[0]=0b00, syms[1]=0b10, syms[2]=0b01, syms[3]=0b11.
fn write_vp8l_4sym(bw: &mut LsbBitWriter, alphabet: usize, syms: [usize; 4]) {
    bw.put(0, 1); // normal code
    bw.put(1, 4); // num_code_lengths = 5: slots [17, 18, 0, 1, 2]
    bw.put(0, 3); // len[17] = 0
    bw.put(0, 3); // len[18] = 0
    bw.put(1, 3); // len[0]  = 1 -> code 0
    bw.put(0, 3); // len[1]  = 0
    bw.put(1, 3); // len[2]  = 1 -> code 1
    bw.put(0, 1); // no max_symbol
    for s in 0..alphabet {
        bw.put(u32::from(syms.contains(&s)), 1);
    }
}

fn pad_4_distinct(vals: &[usize]) -> [usize; 4] {
    let mut uniq = Vec::with_capacity(4);
    for &v in vals {
        if !uniq.contains(&v) {
            uniq.push(v);
        }
    }
    let mut filler = 0usize;
    while uniq.len() < 4 {
        if !uniq.contains(&filler) {
            uniq.push(filler);
        }
        filler += 1;
    }
    uniq.sort_unstable();
    [uniq[0], uniq[1], uniq[2], uniq[3]]
}

/// Build a raw headerless VP8L stream (no 0x2F+dims prefix) encoding `h` rows of width `w`
/// split vertically into 3 equal bands with RGBA values `bands = [[r,g,b,a]; 3]`
/// (using LZ77 RLE so even 8000x8000 takes < 40 KiB and < 1 ms to synthesize).
fn build_3band_vp8l_raw(w: u32, h: u32, bands: [[u8; 4]; 3]) -> Vec<u8> {
    let g_syms = pad_4_distinct(&[usize::from(bands[0][1]), usize::from(bands[1][1]), usize::from(bands[2][1]), 256 + 22]);
    let r_syms = pad_4_distinct(&[usize::from(bands[0][0]), usize::from(bands[1][0]), usize::from(bands[2][0])]);
    let b_syms = pad_4_distinct(&[usize::from(bands[0][2]), usize::from(bands[1][2]), usize::from(bands[2][2])]);
    let a_syms = pad_4_distinct(&[usize::from(bands[0][3]), usize::from(bands[1][3]), usize::from(bands[2][3])]);
    let code_of = |syms: &[usize; 4], s: usize| -> u32 {
        match syms.iter().position(|&v| v == s).unwrap() {
            0 => 0b00,
            1 => 0b10,
            2 => 0b01,
            _ => 0b11,
        }
    };

    let mut bw = LsbBitWriter::new();
    bw.put(0, 1); // no transforms
    bw.put(0, 1); // no color cache
    bw.put(0, 1); // no meta-prefix
    write_vp8l_4sym(&mut bw, 256 + 24, g_syms);
    write_vp8l_4sym(&mut bw, 256, r_syms);
    write_vp8l_4sym(&mut bw, 256, b_syms);
    write_vp8l_4sym(&mut bw, 256, a_syms);
    write_vp8l_single(&mut bw, 1); // dist code 2 -> DIST_MAP[1] = (1, 0) = 1 pixel left

    let lz_sym = code_of(&g_syms, 256 + 22);
    let band_h = h / 3;
    let total = u64::from(w) * u64::from(h);
    let band_pixels = [
        u64::from(w) * u64::from(band_h),
        u64::from(w) * u64::from(band_h),
        total - 2 * u64::from(w) * u64::from(band_h),
    ];
    for (bi, &count) in band_pixels.iter().enumerate() {
        let [r, g, b, a] = bands[bi];
        // Emit 1 literal pixel for this band
        bw.put(code_of(&g_syms, usize::from(g)), 2);
        bw.put(code_of(&r_syms, usize::from(r)), 2);
        bw.put(code_of(&b_syms, usize::from(b)), 2);
        bw.put(code_of(&a_syms, usize::from(a)), 2);
        let mut rem = count - 1;
        while rem > 0 {
            if rem >= 2049 {
                let take = rem.min(3072) as u32;
                bw.put(lz_sym, 2);
                bw.put(take - 2049, 10); // extra bits for prefix 22 (offset=2048, extra=10 -> 2049..=3072)
                rem -= u64::from(take);
            } else {
                bw.put(code_of(&g_syms, usize::from(g)), 2);
                bw.put(code_of(&r_syms, usize::from(r)), 2);
                bw.put(code_of(&b_syms, usize::from(b)), 2);
                bw.put(code_of(&a_syms, usize::from(a)), 2);
                rem -= 1;
            }
        }
    }
    bw.finish()
}

fn wrap_riff_webp(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut body = b"WEBP".to_vec();
    for &(id, payload) in chunks {
        body.extend_from_slice(id);
        body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        body.extend_from_slice(payload);
        if (payload.len() & 1) != 0 {
            body.push(0);
        }
    }
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn build_3band_vp8l_webp(w: u32, h: u32, bands: [[u8; 4]; 3]) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.push(0x2F);
    let hdr = (w - 1) | ((h - 1) << 14) | (1u32 << 28); // alpha_is_used = 1
    payload.extend_from_slice(&hdr.to_le_bytes());
    payload.extend_from_slice(&build_3band_vp8l_raw(w, h, bands));
    wrap_riff_webp(&[(b"VP8L", &payload)])
}

/// Minimal RFC 6386 boolean encoder for generating valid large VP8 lossy WebP files in milliseconds.
struct Vp8BoolEnc {
    out: Vec<u8>,
    bottom: u32,
    range: u32,
    count: i32,
}

impl Vp8BoolEnc {
    fn new() -> Self {
        Self { out: Vec::new(), bottom: 0, range: 255, count: -24 }
    }
    fn put_bool(&mut self, bit: bool, prob: u8) {
        let split = 1 + (((self.range - 1) * u32::from(prob)) >> 8);
        if bit {
            self.bottom += split;
            self.range -= split;
        } else {
            self.range = split;
        }
        while self.range < 128 {
            self.range <<= 1;
            if (self.bottom & (1 << 31)) != 0 {
                let mut i = self.out.len();
                while i > 0 {
                    i -= 1;
                    self.out[i] = self.out[i].wrapping_add(1);
                    if self.out[i] != 0 {
                        break;
                    }
                }
            }
            self.bottom <<= 1;
            self.count += 1;
            if self.count == 0 {
                self.out.push((self.bottom >> 24) as u8);
                self.bottom &= 0x00FF_FFFF;
                self.count = -8;
            }
        }
    }
    fn put_flag(&mut self, b: bool) {
        self.put_bool(b, 128);
    }
    fn put_lit(&mut self, v: u32, bits: u32) {
        for i in (0..bits).rev() {
            self.put_flag(((v >> i) & 1) != 0);
        }
    }
    fn finish(mut self) -> Vec<u8> {
        for _ in 0..32 {
            self.put_flag(false);
        }
        self.out
    }
}

/// Non-255 entries of RFC 6386 `COEFF_UPDATE_PROBS` (1056 entries total) so the test encoder
/// emits valid RFC 6386 headers without adding any public API to `ibis-pixels`.
const SPARSE_COEFF_UPDATE_PROBS: &[(usize, u8)] = &[
    (33, 176), (34, 246), (44, 223), (45, 241), (46, 252), (55, 249), (56, 253), (57, 253), (67, 244), (68, 252), (77, 234), (78, 254),
    (79, 254), (88, 253), (100, 246), (101, 254), (110, 239), (111, 253), (112, 254), (121, 254), (123, 254), (133, 248), (134, 254), (143, 251),
    (145, 254), (166, 253), (167, 254), (176, 251), (177, 254), (178, 254), (187, 254), (189, 254), (199, 254), (200, 253), (202, 254), (209, 250),
    (211, 254), (213, 254), (220, 254), (264, 217), (275, 225), (276, 252), (277, 241), (278, 253), (281, 254), (286, 234), (287, 250), (288, 241),
    (289, 250), (290, 253), (292, 253), (293, 254), (298, 254), (308, 223), (309, 254), (310, 254), (319, 238), (320, 253), (321, 254), (322, 254),
    (331, 248), (332, 254), (341, 249), (342, 254), (364, 253), (374, 247), (375, 254), (397, 253), (398, 254), (407, 252), (430, 254), (431, 254),
    (440, 253), (463, 254), (464, 253), (473, 250), (484, 254), (528, 186), (529, 251), (530, 250), (539, 234), (540, 251), (541, 244), (542, 254),
    (550, 251), (551, 251), (552, 243), (553, 253), (554, 254), (556, 254), (562, 253), (563, 254), (572, 236), (573, 253), (574, 254), (583, 251),
    (584, 253), (585, 253), (586, 254), (587, 254), (595, 254), (596, 254), (605, 254), (606, 254), (607, 254), (628, 254), (638, 254), (639, 254),
    (649, 254), (671, 254), (792, 248), (803, 250), (804, 254), (805, 252), (806, 254), (814, 248), (815, 254), (816, 249), (817, 253), (826, 253),
    (827, 253), (836, 246), (837, 253), (838, 253), (847, 252), (848, 254), (849, 251), (850, 254), (851, 254), (859, 254), (860, 252), (869, 248),
    (870, 254), (871, 253), (880, 253), (882, 254), (883, 254), (892, 251), (893, 254), (902, 245), (903, 251), (904, 254), (913, 253), (914, 253),
    (915, 254), (925, 251), (926, 253), (935, 252), (936, 253), (937, 254), (947, 254), (958, 252), (968, 249), (970, 254), (981, 254), (992, 253),
    (1001, 250), (1034, 254),
];

/// Build a valid RFC 6386 VP8 lossy chunk of size `w x h` with active loop filtering and
/// alternating Y2 DC residuals on column 0 (`skip_coeff=false`) propagated across each row.
fn build_large_vp8_chunk(w: u32, h: u32) -> Vec<u8> {
    let mb_w = (w as usize).div_ceil(16);
    let mb_h = (h as usize).div_ceil(16);
    let mut bd = Vp8BoolEnc::new();
    bd.put_flag(false); // color_space
    bd.put_flag(false); // clamping
    bd.put_flag(false); // seg_enabled
    bd.put_flag(false); // normal loop filter
    bd.put_lit(16, 6); // loop filter level = 16
    bd.put_lit(0, 3); // sharpness
    bd.put_flag(false); // lf_delta_enabled
    bd.put_lit(0, 2); // 1 token partition
    bd.put_lit(30, 7); // y_ac_qi
    for _ in 0..5 {
        bd.put_flag(false);
    }
    bd.put_flag(false); // refresh_entropy
    let mut sp_idx = 0usize;
    for i in 0..1056usize {
        let p = if sp_idx < SPARSE_COEFF_UPDATE_PROBS.len() && SPARSE_COEFF_UPDATE_PROBS[sp_idx].0 == i {
            let v = SPARSE_COEFF_UPDATE_PROBS[sp_idx].1;
            sp_idx += 1;
            v
        } else {
            255
        };
        bd.put_bool(false, p);
    }
    bd.put_flag(true); // mb_no_skip_coeff = true
    bd.put_lit(128, 8); // prob_skip_false = 128

    let mut part = Vp8BoolEnc::new();
    for mby in 0..mb_h {
        for mbx in 0..mb_w {
            let skip = mbx > 0;
            bd.put_bool(skip, 128);
            // Y mode = DC_PRED
            bd.put_bool(true, 145);
            bd.put_bool(false, 156);
            bd.put_bool(false, 163);
            // UV mode = DC_PRED
            bd.put_bool(false, 142);

            if !skip {
                // Y2 block (plane 1, band 0): ctx=0 on mby==0, ctx=1 on mby>0.
                let (p0, p1, p2) = if mby == 0 { (198, 35, 237) } else { (131, 45, 198) };
                part.put_bool(true, p0); // not EOB
                part.put_bool(true, p1); // not 0
                part.put_bool(false, p2); // token = 1
                part.put_flag((mby & 1) != 0); // alternate +/-1 across MB rows
                part.put_bool(false, 184); // EOB at idx=1 (plane 1, band 1, ctx=1)
                // 16 Y1 blocks (plane 0, start_idx=1, band=1, ctx=0): all EOB (prob 253)
                for _ in 0..16 {
                    part.put_bool(false, 253);
                }
                // 4 U + 4 V blocks (plane 2, start_idx=0, band=0, ctx=0): all EOB (prob 253)
                for _ in 0..8 {
                    part.put_bool(false, 253);
                }
            }
        }
    }
    let part0 = bd.finish();
    let part1 = part.finish();
    let tag = (part0.len() as u32) << 5;
    let mut chunk = Vec::with_capacity(10 + part0.len() + part1.len());
    chunk.push((tag & 0xFF) as u8);
    chunk.push(((tag >> 8) & 0xFF) as u8);
    chunk.push(((tag >> 16) & 0xFF) as u8);
    chunk.extend_from_slice(&[0x9D, 0x01, 0x2A]);
    chunk.extend_from_slice(&(w as u16).to_le_bytes());
    chunk.extend_from_slice(&(h as u16).to_le_bytes());
    chunk.extend_from_slice(&part0);
    chunk.extend_from_slice(&part1);
    chunk
}

fn oracle_webp_shrink(webp: &[u8], target: (u32, u32)) -> image::RgbaImage {
    let mut dec = image_webp::WebPDecoder::new(std::io::Cursor::new(webp)).expect("oracle open");
    let (w, h) = dec.dimensions();
    let has_alpha = dec.has_alpha();
    let mut buf = vec![0u8; w as usize * h as usize * if has_alpha { 4 } else { 3 }];
    dec.read_image(&mut buf).expect("oracle decode");
    let mut sh = ibis_pixels::Shrinker::new(w as usize, h as usize, target.0.min(w) as usize, target.1.min(h) as usize);
    if has_alpha {
        for row in buf.chunks_exact(w as usize * 4) {
            sh.push_row(row);
        }
    } else {
        let mut rgba = vec![255u8; w as usize * 4];
        for row in buf.chunks_exact(w as usize * 3) {
            for (i, rgb) in row.chunks_exact(3).enumerate() {
                rgba[i * 4..i * 4 + 3].copy_from_slice(rgb);
            }
            sh.push_row(&rgba);
        }
    }
    sh.finish()
}

/// T208: Desktop WebP (VP8L lossless) 4000x4000 -> 200x200 (raw RGBA 61 MiB) stays < 20 MiB peak.
#[test]
fn issue369_t208_webp_vp8l_4000_bounded_peak() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let bands = [[220u8, 40, 60, 255], [40, 200, 80, 180], [30, 90, 230, 255]];
    let webp = build_3band_vp8l_webp(4000, 4000, bands);
    let (res, peak) = peak_of(|| decode_shrunk(&webp, Kind::Webp, (200, 200)));
    let shrunk = res.expect("T208 4000x4000 VP8L shrunk");
    assert_eq!(shrunk.dimensions(), (200, 200));
    assert_eq!(shrunk.get_pixel(100, 30).0, bands[0]);
    assert_eq!(shrunk.get_pixel(100, 100).0, bands[1]);
    assert_eq!(shrunk.get_pixel(100, 170).0, bands[2]);
    eprintln!("T208 4000x4000 VP8L shrunk peak: {:.2} MiB (full RGBA 61.0 MiB)", peak as f64 / MIB as f64);
    assert!(peak < 20 * MIB, "T208 VP8L peak {:.2} MiB exceeded 20 MiB", peak as f64 / MIB as f64);
}

/// T209: Desktop WebP (VP8 lossy) 4000x4000 -> 200x200 stays < 20 MiB peak and matches `image-webp` oracle within <= 2.
#[test]
fn issue369_t209_webp_vp8_lossy_4000_bounded_peak() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let chunk = build_large_vp8_chunk(4000, 4000);
    let webp = wrap_riff_webp(&[(b"VP8 ", &chunk)]);
    let (res, peak) = peak_of(|| decode_shrunk(&webp, Kind::Webp, (200, 200)));
    let shrunk = res.expect("T209 4000x4000 VP8 lossy shrunk");
    assert_eq!(shrunk.dimensions(), (200, 200));
    eprintln!("T209 4000x4000 VP8 lossy shrunk peak: {:.2} MiB (full RGBA 61.0 MiB)", peak as f64 / MIB as f64);
    assert!(peak < 20 * MIB, "T209 VP8 lossy peak {:.2} MiB exceeded 20 MiB", peak as f64 / MIB as f64);
    // Cross-check against reference oracle (outside `peak_of`)
    let exp = oracle_webp_shrink(&webp, (200, 200));
    let diff = shrunk.as_raw().iter().zip(exp.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
    assert!(diff <= 2, "T209 VP8 lossy max diff vs image-webp oracle = {diff}");
}

/// T210: Desktop WebP (VP8X + ALPH, both uncompressed raw and VP8L-compressed alpha with A=0, 128, 255)
/// 4000x4000 -> 200x200 stays < 20 MiB peak and preserves all 3 alpha regions.
#[test]
fn issue369_t210_webp_vp8x_alph_4000_bounded_peak() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (4000u32, 4000u32);
    let vp8 = build_large_vp8_chunk(w, h);
    let mut vp8x = vec![0u8; 10];
    vp8x[0] = 0x10; // ALPH flag
    let u24 = |v: u32| [v as u8, (v >> 8) as u8, (v >> 16) as u8];
    vp8x[4..7].copy_from_slice(&u24(w - 1));
    vp8x[7..10].copy_from_slice(&u24(h - 1));

    // 1. Lossless VP8L-compressed ALPH (green channel holds alpha: 0 / 128 / 255)
    let mut alph_vp8l = vec![0x01u8]; // compression=1 (VP8L), filter=0
    alph_vp8l.extend_from_slice(&build_3band_vp8l_raw(w, h, [[0, 0, 0, 255], [0, 128, 0, 255], [0, 255, 0, 255]]));
    let webp_lossless_a = wrap_riff_webp(&[(b"VP8X", &vp8x), (b"ALPH", &alph_vp8l), (b"VP8 ", &vp8)]);
    let (res, peak_la) = peak_of(|| decode_shrunk(&webp_lossless_a, Kind::Webp, (200, 200)));
    let shrunk_la = res.expect("T210 VP8X+ALPH(VP8L)");
    assert_eq!(shrunk_la.dimensions(), (200, 200));
    assert_eq!(shrunk_la.get_pixel(100, 30).0[3], 0);
    assert_eq!(shrunk_la.get_pixel(100, 100).0[3], 128);
    assert_eq!(shrunk_la.get_pixel(100, 170).0[3], 255);
    eprintln!("T210 4000x4000 VP8X+ALPH(VP8L) peak: {:.2} MiB", peak_la as f64 / MIB as f64);
    assert!(peak_la < 20 * MIB, "T210 VP8X+ALPH(VP8L) peak {:.2} MiB exceeded 20 MiB", peak_la as f64 / MIB as f64);
    drop(webp_lossless_a);
    drop(alph_vp8l);

    // 2. Uncompressed raw ALPH (compression=0, filter=0; 16 MB input slice is already in memory before peak_of)
    let mut alph_raw = Vec::with_capacity(1 + (w * h) as usize);
    alph_raw.push(0x00u8);
    let band_h = h / 3;
    alph_raw.resize(1 + (w * band_h) as usize, 0);
    alph_raw.resize(1 + (2 * w * band_h) as usize, 128);
    alph_raw.resize(1 + (w * h) as usize, 255);
    let webp_raw_a = wrap_riff_webp(&[(b"VP8X", &vp8x), (b"ALPH", &alph_raw), (b"VP8 ", &vp8)]);
    drop(alph_raw);
    let (res, peak_ra) = peak_of(|| decode_shrunk(&webp_raw_a, Kind::Webp, (200, 200)));
    let shrunk_ra = res.expect("T210 VP8X+ALPH(raw)");
    assert_eq!(shrunk_ra.dimensions(), (200, 200));
    assert_eq!(shrunk_ra.get_pixel(100, 30).0[3], 0);
    assert_eq!(shrunk_ra.get_pixel(100, 100).0[3], 128);
    assert_eq!(shrunk_ra.get_pixel(100, 170).0[3], 255);
    eprintln!("T210 4000x4000 VP8X+ALPH(raw) peak: {:.2} MiB", peak_ra as f64 / MIB as f64);
    assert!(peak_ra < 20 * MIB, "T210 VP8X+ALPH(raw) peak {:.2} MiB exceeded 20 MiB", peak_ra as f64 / MIB as f64);
}

/// T213: Malformed and boundary WebP inputs return `Err` with 0 panics, 0 hangs, and < 16 MiB peak.
#[test]
fn issue369_t213_webp_malformed_and_boundary_inputs() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let u24 = |v: u32| [v as u8, (v >> 8) as u8, (v >> 16) as u8];
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();

    // 1. 0 bytes
    cases.push(("empty_0_bytes", Vec::new()));
    // 2. VP8X 16385x16385
    let mut vp8x_big = vec![0u8; 10];
    vp8x_big[4..7].copy_from_slice(&u24(16385 - 1));
    vp8x_big[7..10].copy_from_slice(&u24(16385 - 1));
    cases.push(("vp8x_16385x16385", wrap_riff_webp(&[(b"VP8X", &vp8x_big)])));
    // 3. VP8 16385x1 (14-bit max is 16383 in VP8; use VP8X 16385x1 AND VP8 0x0!)
    let mut vp8x_wide = vec![0u8; 10];
    vp8x_wide[4..7].copy_from_slice(&u24(16385 - 1));
    vp8x_wide[7..10].copy_from_slice(&u24(0));
    cases.push(("vp8_16385x1_via_vp8x", wrap_riff_webp(&[(b"VP8X", &vp8x_wide)])));
    // 4. VP8L 1x16385 (via VP8X canvas)
    let mut vp8x_tall = vec![0u8; 10];
    vp8x_tall[4..7].copy_from_slice(&u24(0));
    vp8x_tall[7..10].copy_from_slice(&u24(16385 - 1));
    cases.push(("vp8l_1x16385_via_vp8x", wrap_riff_webp(&[(b"VP8X", &vp8x_tall)])));
    // 5. VP8 0x0
    let vp8_zero = vec![0x10, 0x00, 0x00, 0x9D, 0x01, 0x2A, 0x00, 0x00, 0x00, 0x00, 0x00];
    cases.push(("vp8_0x0", wrap_riff_webp(&[(b"VP8 ", &vp8_zero)])));
    // 6. Truncated RIFF (header claims 1000 bytes, actual 20)
    let mut trunc_riff = b"RIFF".to_vec();
    trunc_riff.extend_from_slice(&1000u32.to_le_bytes());
    trunc_riff.extend_from_slice(b"WEBPVP8L\x04\x00\x00\x00");
    cases.push(("truncated_riff", trunc_riff));
    // 7. Bad chunk length (chunk claims 0x7FFF_FFFF bytes inside valid RIFF)
    let mut bad_chunk = b"RIFF".to_vec();
    bad_chunk.extend_from_slice(&16u32.to_le_bytes());
    bad_chunk.extend_from_slice(b"WEBPVP8L");
    bad_chunk.extend_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
    bad_chunk.extend_from_slice(&[0u8; 4]);
    cases.push(("bad_chunk_len", bad_chunk));
    // 8. Broken VP8L Huffman tree (incomplete prefix code)
    let mut bad_huff = vec![0x2F];
    bad_huff.extend_from_slice(&(63u32 | (63u32 << 14)).to_le_bytes());
    bad_huff.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // invalid empty normal Huffman
    cases.push(("broken_vp8l_huffman", wrap_riff_webp(&[(b"VP8L", &bad_huff)])));
    // 9. Broken VP8L LZ77 back-reference distance before pixel 0
    let mut bw = LsbBitWriter::new();
    bw.put(0, 1); // no transforms
    bw.put(0, 1); // no color cache
    bw.put(0, 1); // no meta
    // green: simple 1-symbol with symbol 256 (LZ77 len=1) — 256 cannot fit in 8 bits, use normal 4-sym or pair;
    // put symbol 256 at the very first pixel using normal 4-sym tree!
    write_vp8l_4sym(&mut bw, 256 + 24, [0, 1, 2, 256]);
    write_vp8l_single(&mut bw, 0);
    write_vp8l_single(&mut bw, 0);
    write_vp8l_single(&mut bw, 0);
    write_vp8l_single(&mut bw, 1); // dist=1
    bw.put(0b11, 2); // symbol 256 (LZ77 copy at emitted==0 -> before start of image!)
    let mut bad_lz = vec![0x2F];
    bad_lz.extend_from_slice(&(63u32 | (63u32 << 14)).to_le_bytes());
    bad_lz.extend_from_slice(&bw.finish());
    cases.push(("broken_vp8l_lz77_dist", wrap_riff_webp(&[(b"VP8L", &bad_lz)])));
    // 10. Broken VP8 arithmetic stream (part0 truncated to 1 byte)
    let vp8_trunc = vec![0x20, 0x00, 0x00, 0x9D, 0x01, 0x2A, 64, 0, 64, 0, 0xFF];
    cases.push(("broken_vp8_arith", wrap_riff_webp(&[(b"VP8 ", &vp8_trunc)])));
    // 11. Broken ALPH chunk (invalid compression=3 and truncated raw payload)
    let vp8_ok = build_large_vp8_chunk(64, 64);
    let mut vp8x_64 = vec![0u8; 10];
    vp8x_64[0] = 0x10;
    vp8x_64[4..7].copy_from_slice(&u24(63));
    vp8x_64[7..10].copy_from_slice(&u24(63));
    cases.push(("broken_alph_bad_comp", wrap_riff_webp(&[(b"VP8X", &vp8x_64), (b"ALPH", &[0x03, 0x00]), (b"VP8 ", &vp8_ok)])));
    cases.push(("broken_alph_truncated", wrap_riff_webp(&[(b"VP8X", &vp8x_64), (b"ALPH", &[0x00, 0xAA, 0xBB]), (b"VP8 ", &vp8_ok)])));

    for (name, bytes) in cases {
        let (res, peak) = peak_of(|| decode_shrunk(&bytes, Kind::Webp, (16, 16)));
        assert!(res.is_err(), "T213 case {name} must return Err, got Ok");
        assert!(peak < 16 * MIB, "T213 case {name} held {:.2} MiB (>= 16 MiB)", peak as f64 / MIB as f64);
    }
}

/// T214 (heavy): 8000x8000 WebP (VP8L and VP8, raw RGBA 244.1 MiB) -> 200x200
/// Before (`image-webp` full RGBA) vs After (`decode_shrunk` streaming) peak heap & wall time.
#[test]
#[ignore = "heavy: 8000x8000 WebP VP8L and VP8 before/after peak comparison"]
fn issue369_t214_8000_webp_before_after_peak() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = (8000u32, 8000u32);

    // 1. 8000x8000 VP8L
    let bands = [[210u8, 50, 70, 255], [40, 190, 90, 200], [30, 80, 220, 255]];
    let vp8l = build_3band_vp8l_webp(w, h, bands);
    let t0 = std::time::Instant::now();
    let (after_l, peak_after_l) = peak_of(|| decode_shrunk(&vp8l, Kind::Webp, (200, 200)).expect("8000 VP8L after"));
    let ms_after_l = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(after_l.dimensions(), (200, 200));
    assert_eq!(after_l.get_pixel(100, 100).0, bands[1]);
    let t1 = std::time::Instant::now();
    let (before_l, peak_before_l) = peak_of(|| oracle_webp_shrink(&vp8l, (200, 200)));
    let ms_before_l = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(before_l.get_pixel(100, 100).0, bands[1]);
    eprintln!(
        "T214 8000x8000 VP8L -> 200x200: BEFORE {:.1} ms / {:.2} MiB peak -> AFTER {:.1} ms / {:.2} MiB peak ({:.1}x lower peak)",
        ms_before_l,
        peak_before_l as f64 / MIB as f64,
        ms_after_l,
        peak_after_l as f64 / MIB as f64,
        peak_before_l as f64 / peak_after_l.max(1) as f64,
    );
    assert!(peak_after_l < 32 * MIB, "T214 VP8L after peak {:.2} MiB >= 32 MiB", peak_after_l as f64 / MIB as f64);
    assert!(peak_before_l > peak_after_l * 15, "T214 VP8L peak reduction < 15x");
    drop((vp8l, after_l, before_l));

    // 2. 8000x8000 VP8 lossy
    let vp8_chunk = build_large_vp8_chunk(w, h);
    let vp8 = wrap_riff_webp(&[(b"VP8 ", &vp8_chunk)]);
    drop(vp8_chunk);
    let t2 = std::time::Instant::now();
    let (after_v, peak_after_v) = peak_of(|| decode_shrunk(&vp8, Kind::Webp, (200, 200)).expect("8000 VP8 after"));
    let ms_after_v = t2.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(after_v.dimensions(), (200, 200));
    let t3 = std::time::Instant::now();
    let (before_v, peak_before_v) = peak_of(|| oracle_webp_shrink(&vp8, (200, 200)));
    let ms_before_v = t3.elapsed().as_secs_f64() * 1000.0;
    let diff = after_v.as_raw().iter().zip(before_v.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
    assert!(diff <= 2, "T214 8000x8000 VP8 diff={diff}");
    eprintln!(
        "T214 8000x8000 VP8  -> 200x200: BEFORE {:.1} ms / {:.2} MiB peak -> AFTER {:.1} ms / {:.2} MiB peak ({:.1}x lower peak)",
        ms_before_v,
        peak_before_v as f64 / MIB as f64,
        ms_after_v,
        peak_after_v as f64 / MIB as f64,
        peak_before_v as f64 / peak_after_v.max(1) as f64,
    );
    assert!(peak_after_v < 32 * MIB, "T214 VP8 after peak {:.2} MiB >= 32 MiB", peak_after_v as f64 / MIB as f64);
    assert!(peak_before_v > peak_after_v * 15, "T214 VP8 peak reduction < 15x");
}
