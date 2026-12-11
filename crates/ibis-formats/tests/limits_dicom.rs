// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #369 (design: `tasks/doc/test-design/issue-369.md`; the T numbers are that document's): the pixels of a DICOM file are held to one limit, the picture limit of the app
//! (`ibis_formats::image_limit`, #350; per side, 16384, from 2026-12-06), on all four paths (uncompressed, JPEG 2000, JPEG-LS, JPEG XL), and the size that is checked is the one the code stream itself
//! declares, before anything is decoded: a file of a few hundred bytes that says 20000 x 20000 is refused at once, with a reason, and allocates nothing of that size.
//!
//! Every allocation of this test program is counted (`Counting`): one larger than 2 GiB in all fails (it is refused, and the process ends with the test failed, as a child process held to
//! 2 GiB would) instead of taking the machine's memory, and the most held at once is read for T02. The tests of the file take turns (`ONE_AT_A_TIME`) so that the counts are their own.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use dicom_core::value::PixelFragmentSequence;
use dicom_core::{PrimitiveValue, Tag, VR};
use dicom_object::StandardDataDictionary;
use dicom_object::mem::{InMemDicomObject, InMemElement};
use dicom_object::meta::FileMetaTableBuilder;
use ibis_formats::dicom::{DicomAnonymizationProfile, DicomNonDiagnosticAsset, anonymize_and_extract};

/// The most the test program may hold at once: 2 GiB (the commander's decision A of 2026-12-05: a picture inside the one limit, 16384 x 16384, may take 1 GiB as RGBA).
const CAP: usize = 2 << 30;

struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = HELD.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
        if now > CAP {
            HELD.fetch_sub(layout.size(), Ordering::SeqCst);
            return std::ptr::null_mut();
        }
        PEAK.fetch_max(now, Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const J2K: [&str; 4] = ["1.2.840.10008.1.2.4.90", "1.2.840.10008.1.2.4.91", "1.2.840.10008.1.2.4.92", "1.2.840.10008.1.2.4.93"];
const JLS: [&str; 2] = ["1.2.840.10008.1.2.4.80", "1.2.840.10008.1.2.4.81"];
const UNCOMPRESSED: &str = "1.2.840.10008.1.2.1";

/// A DICOM file of transfer syntax `ts` whose tags say `rows` x `cols` (8-bit, `samples` per pixel) and whose pixel data is `pixels` (a fragment of a code stream for a compressed syntax).
fn dicom_with_pixels(ts: &str, rows: u16, cols: u16, samples: u16, pixels: Vec<u8>) -> Vec<u8> {
    let mut obj = InMemDicomObject::new_empty_with_dict(StandardDataDictionary);
    obj.put(InMemElement::new(Tag(0x0010, 0x0010), VR::PN, "LIMIT^TEST"));
    obj.put(InMemElement::new(Tag(0x0008, 0x0060), VR::CS, "CT"));
    obj.put(InMemElement::new(Tag(0x0028, 0x0002), VR::US, PrimitiveValue::from(samples)));
    obj.put(InMemElement::new(Tag(0x0028, 0x0004), VR::CS, if samples == 3 { "RGB" } else { "MONOCHROME2" }));
    obj.put(InMemElement::new(Tag(0x0028, 0x0010), VR::US, PrimitiveValue::from(rows)));
    obj.put(InMemElement::new(Tag(0x0028, 0x0011), VR::US, PrimitiveValue::from(cols)));
    obj.put(InMemElement::new(Tag(0x0028, 0x0100), VR::US, PrimitiveValue::from(8u16)));
    if ts == UNCOMPRESSED {
        obj.put(InMemElement::new(Tag(0x7FE0, 0x0010), VR::OB, PrimitiveValue::U8(pixels.into())));
    } else {
        obj.put(InMemElement::new(Tag(0x7FE0, 0x0010), VR::OB, PixelFragmentSequence::new(Vec::<u32>::new(), vec![pixels])));
    }
    let mut out = Vec::new();
    obj.with_meta(
        FileMetaTableBuilder::new()
            .transfer_syntax(ts)
            .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
            .media_storage_sop_instance_uid("1.2.3.4.5.6.7.8.369"),
    )
    .unwrap()
    .write_all(&mut out)
    .unwrap();
    out
}

/// A JPEG 2000 code stream of one grey pixel whose SIZ says `w` x `h` (the image and its one tile).
fn j2k_declaring(w: u32, h: u32) -> Vec<u8> {
    let mut cs = j2k_rs::encode_j2k(&[128u8], 1, 1, j2k_rs::PixelFormat::Gray8, &j2k_rs::EncodeOptions::default()).unwrap();
    let siz = cs.windows(2).position(|p| p == [0xFF, 0x51]).expect("SIZ");
    for (off, v) in [(6, w), (10, h), (22, w), (26, h)] {
        cs[siz + off..siz + off + 4].copy_from_slice(&v.to_be_bytes());
    }
    cs
}

/// The code stream in a JP2 file (the signature, `ftyp`, `jp2h` with `ihdr` and `colr`, and `jp2c`), which the decoder reads as well.
fn in_jp2(cs: &[u8], w: u32, h: u32) -> Vec<u8> {
    let boxed = |kind: &[u8; 4], body: &[u8]| -> Vec<u8> { [&((body.len() + 8) as u32).to_be_bytes()[..], kind, body].concat() };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&[0, 1, 7, 7, 0, 0]);
    let colr = [1u8, 0, 0, 0, 0, 0, 17];
    let jp2h = [boxed(b"ihdr", &ihdr), boxed(b"colr", &colr)].concat();
    [boxed(b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]), boxed(b"ftyp", b"jp2 \0\0\0\0jp2 "), boxed(b"jp2h", &jp2h), boxed(b"jp2c", cs)].concat()
}

/// A JPEG-LS code stream of one grey pixel whose SOF55 says `w` x `h`.
fn jls_declaring(w: u16, h: u16) -> Vec<u8> {
    let mut cs = Vec::new();
    jpegls::encode_image(&[128u16], 1, 1, 1, &jpegls::EncodeOptions::default(), &mut cs).unwrap();
    let sof = cs.windows(2).position(|p| p == [0xFF, 0xF7]).expect("SOF55");
    cs[sof + 5..sof + 7].copy_from_slice(&h.to_be_bytes());
    cs[sof + 7..sof + 9].copy_from_slice(&w.to_be_bytes());
    cs
}

/// `anonymize_and_extract` of `dcm` in a thread of its own, waited for `seconds` (a read that does not end fails the test); with the most held at once while it ran.
fn extract_within(dcm: Vec<u8>, seconds: u64, what: &str) -> (Result<DicomNonDiagnosticAsset, String>, usize) {
    let before = HELD.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(anonymize_and_extract(&dcm, &DicomAnonymizationProfile::default()).map_err(|e| e.to_string()));
    });
    match receive.recv_timeout(Duration::from_secs(seconds)) {
        Ok(result) => (result, PEAK.load(Ordering::SeqCst).saturating_sub(before)),
        Err(_) => panic!("{what}: no result in {seconds} s"),
    }
}

/// Refused: no preview, a reason among the warnings, nothing of the declared size held.
fn assert_refused(result: &Result<DicomNonDiagnosticAsset, String>, peak: usize, what: &str) {
    let asset = result.as_ref().unwrap_or_else(|e| panic!("{what}: the metadata is still read ({e})"));
    assert!(asset.png_bytes.is_none(), "{what}: no preview");
    assert!(!asset.warnings.is_empty(), "{what}: a reason among the warnings");
    assert!(peak < 64 << 20, "{what}: {} MiB held at once (the declared size was not allocated)", peak >> 20);
}

/// T01: a JPEG 2000 code stream (the four syntaxes, bare and in a JP2 file) that says 20000 x 20000 is refused at once, before it is decoded.
#[test]
fn t01_a_jpeg2000_stream_that_says_20000_square_is_refused_before_it_is_decoded() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for ts in J2K {
        for jp2 in [false, true] {
            let cs = j2k_declaring(20000, 20000);
            let cs = if jp2 { in_jp2(&cs, 20000, 20000) } else { cs };
            let what = format!("{ts} {}", if jp2 { "JP2" } else { "code stream" });
            let (result, peak) = extract_within(dicom_with_pixels(ts, 1, 1, 1, cs), 10, &what);
            assert_refused(&result, peak, &what);
        }
    }
}

/// T02: one pixel past the limit (16384 x 16385) is refused as quickly as a file of one pixel is read, and holds no more than 64 MiB at once.
#[test]
fn t02_one_pixel_past_the_limit_is_refused_without_decoding() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (small, _) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(1, 1)), 10, "1 x 1");
    assert!(small.unwrap().png_bytes.is_some(), "a code stream of one pixel gives a preview");
    // (The time: `extract_within` waits 10 s; the refusal before decoding holds no more than 64 MiB, which a decoding of 268 million pixels cannot.)
    let (result, peak) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(16384, 16385)), 10, "16384 x 16385");
    assert_refused(&result, peak, "16384 x 16385");
}

/// T03: the size that is checked is the code stream's, not the tags': tags of 1 x 1 over a stream of 20000 x 20000 is refused; tags of 20000 x 20000 over a stream of one pixel neither
/// panics nor allocates the tags' size.
#[test]
fn t03_the_code_streams_size_is_checked_not_the_tags() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (result, peak) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(20000, 20000)), 10, "tags 1 x 1, stream 20000 x 20000");
    assert_refused(&result, peak, "tags 1 x 1, stream 20000 x 20000");
    let (result, peak) = extract_within(dicom_with_pixels(J2K[0], 20000, 20000, 1, j2k_declaring(1, 1)), 10, "tags 20000 x 20000, stream 1 x 1");
    assert!(result.is_ok(), "tags 20000 x 20000 over a stream of one pixel: read");
    assert!(peak < 64 << 20, "tags 20000 x 20000 over a stream of one pixel: {} MiB held", peak >> 20);
}

/// T04: a JPEG-LS code stream (both syntaxes) that says 20000 x 20000 or 65535 x 65535 is refused at once.
#[test]
fn t04_a_jpegls_stream_that_says_a_huge_size_is_refused_before_it_is_decoded() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for ts in JLS {
        for side in [20000u16, 65535] {
            let what = format!("{ts} {side} x {side}");
            let (result, peak) = extract_within(dicom_with_pixels(ts, 1, 1, 1, jls_declaring(side, side)), 10, &what);
            assert_refused(&result, peak, &what);
        }
    }
}

/// T06: the one limit on every path: inside it a preview is made (a stream of one pixel; an uncompressed 1 x 8193 row, which the old 8192 per side refused), outside it (and a side of 0,
/// and a width of 2^31 - 1 whose product overflows 32 bits) it is refused, alike on the uncompressed, JPEG 2000 and JPEG-LS paths.
#[test]
fn t06_one_limit_on_every_path() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // Inside.
    let (r, _) = extract_within(dicom_with_pixels(UNCOMPRESSED, 1, 8193, 1, vec![100; 8193]), 10, "uncompressed 1 x 8193");
    assert!(r.unwrap().png_bytes.is_some(), "uncompressed 1 x 8193 is inside the one limit");
    let (r, _) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(1, 1)), 10, "JPEG 2000 1 x 1");
    assert!(r.unwrap().png_bytes.is_some(), "JPEG 2000 1 x 1");
    let (r, _) = extract_within(dicom_with_pixels(JLS[0], 1, 1, 1, jls_declaring(1, 1)), 10, "JPEG-LS 1 x 1");
    assert!(r.unwrap().png_bytes.is_some(), "JPEG-LS 1 x 1");
    // Outside.
    for (w, h) in [(16385u32, 16384u32), (16384, 16385), (20000, 1), (1, 20000), (u32::MAX >> 1, 1), (65535, 65535)] {
        let what = format!("JPEG 2000 {w} x {h}");
        let (r, peak) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(w, h)), 10, &what);
        assert_refused(&r, peak, &what);
    }
    for (w, h) in [(65535u16, 4097u16), (4097, 65535)] {
        let what = format!("JPEG-LS {w} x {h}");
        let (r, peak) = extract_within(dicom_with_pixels(JLS[0], 1, 1, 1, jls_declaring(w, h)), 10, &what);
        assert_refused(&r, peak, &what);
    }
    let (r, peak) = extract_within(dicom_with_pixels(UNCOMPRESSED, 65535, 65535, 1, vec![0; 16]), 10, "uncompressed 65535 x 65535");
    assert_refused(&r, peak, "uncompressed 65535 x 65535");
    for (w, h) in [(0u32, 16u32), (16, 0)] {
        let what = format!("JPEG 2000 {w} x {h}");
        let (r, _) = extract_within(dicom_with_pixels(J2K[0], 1, 1, 1, j2k_declaring(w, h)), 10, &what);
        assert!(r.is_ok_and(|a| a.png_bytes.is_none()), "{what}: no preview");
    }
}

/// T07 and T17: the limit is one constant: `dicom.rs` has no number of its own for it, the four paths go through the one check (`pixels_within`) before they decode, and every `limit-ok`
/// of the file gives that check as its reason (none is "the decoder's image is in memory", an excuse after the allocation).
#[test]
fn t07_t17_the_pixel_limit_is_one_constant() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(root.join("src/dicom.rs")).unwrap();
    let code: String = src.split("#[cfg(test)]").next().unwrap().lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    assert!(!code.contains("8192"), "dicom.rs has no limit of its own (8192)");
    for path in ["fn extract_uncompressed_png", "fn extract_jpeg2000_png", "fn extract_jpegls_png", "fn extract_jxl_png"] {
        let body = code.split(path).nth(1).unwrap_or_else(|| panic!("{path}"));
        let body = body.split("\nfn ").next().unwrap();
        assert!(body.contains("pixels_within("), "{path} goes through the one check");
    }
    for l in src.lines().filter(|l| l.contains("limit-ok")) {
        assert!(l.contains("image_limit::within") || l.contains("pixels_within"), "a limit-ok of dicom.rs gives the one limit as its reason: {}", l.trim());
    }
    // The constant is defined once in the workspace; the picture decoding of the render crate reads it.
    let limit = std::fs::read_to_string(root.join("../ibis-ooxml/src/image_limit.rs")).unwrap();
    assert!(limit.contains("pub const MAX_SIDE"));
    let shrink = std::fs::read_to_string(root.join("../ibis-pixels/src/lib.rs")).unwrap();
    assert!(shrink.contains("ibis_ooxml::image_limit"), "the shrinking crate's limit is the same constant");
}

/// T10: black-out rectangles out of the picture, or of a width of u32::MAX, on a refused stream and on a read one: no panic, no huge allocation.
#[test]
fn t10_masks_out_of_the_picture() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let profile = DicomAnonymizationProfile::from_json_str(r#"{"roi_masks":[{"x":0,"y":0,"width":4294967295,"height":4294967295},{"x":100000,"y":5,"width":3,"height":3}]}"#).expect("the profile");
    for cs in [j2k_declaring(20000, 20000), j2k_declaring(1, 1)] {
        let dcm = dicom_with_pixels(J2K[0], 1, 1, 1, cs);
        let r = anonymize_and_extract(&dcm, &profile);
        assert!(r.is_ok(), "read with masks");
    }
}

/// T11 and T12 (the entries that read a file: the window's 開く, the CLI's export, the MCP's open, the thumbnails, all through `ibis_formats::open`, which tells a DICOM file by its content): a file whose stream says
/// 20000 x 20000 is read in time, as a document with the reason and no preview, holding no more than 64 MiB.
#[test]
fn t11_t12_reading_the_file_ends_in_time() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for cs in [j2k_declaring(20000, 20000), jls_declaring(20000, 20000)] {
        let ts = if cs.windows(2).any(|w| w == [0xFF, 0xF7]) { JLS[0] } else { J2K[0] };
        let dcm = dicom_with_pixels(ts, 1, 1, 1, cs);
        let before = HELD.load(Ordering::SeqCst);
        PEAK.store(before, Ordering::SeqCst);
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(ibis_formats::open(dcm).map(|_| ()).map_err(|e| e.to_string()));
        });
        let read = receive.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("{ts}: not read in 10 s"));
        assert!(read.is_ok(), "{ts}: the file is read (its metadata): {read:?}");
        let peak = PEAK.load(Ordering::SeqCst).saturating_sub(before);
        assert!(peak < 64 << 20, "{ts}: {} MiB held at once", peak >> 20);
    }
}

/// A JPEG XL code stream that says `side` x `side`: the one of 240 x 135 in `dicom.rs`'s own test, its size header written again (not small; the height in 18 bits; the ratio 1:1) and
/// the rest of its bits after it unchanged. Its frame is then not where the header says, which does not matter: the size is checked before a frame is read (and a frame that cannot be
/// read is refused too).
fn jxl_declaring(side: u32) -> Vec<u8> {
    const SMALL: [u8; 42] = [
        0xff, 0x0a, 0x30, 0x54, 0x10, 0x09, 0x08, 0x06, 0x01, 0x00, 0x78, 0x00, 0x4b, 0x38, 0x41, 0x3c, 0xb6, 0x3a, 0x51, 0xfe, 0x00, 0x47, 0x1e, 0xa0, 0x85, 0xb8, 0x27, 0x1a, 0x48, 0x45,
        0x84, 0x1b, 0x71, 0x4f, 0xa8, 0x3e, 0x8e, 0x30, 0x03, 0x92, 0x84, 0x01,
    ];
    let bits: Vec<bool> = SMALL[2..].iter().flat_map(|b| (0..8).map(move |i| b >> i & 1 == 1)).collect();
    // The old size header: not small (1 bit), the height in 9 bits (a selector of 2 bits), a ratio of 3 bits that is not 0: 15 bits.
    assert!(!bits[0] && !bits[1] && !bits[2], "the stream's height is in 9 bits");
    let mut out: Vec<bool> = vec![false];
    let put = |v: u32, n: u32, out: &mut Vec<bool>| (0..n).for_each(|i| out.push(v >> i & 1 == 1));
    put(2, 2, &mut out);
    put(side - 1, 18, &mut out);
    put(1, 3, &mut out);
    out.extend_from_slice(&bits[15..]);
    let mut stream = vec![0xff, 0x0a];
    stream.extend(out.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, &b)| a | ((b as u8) << i))));
    stream
}

/// T05: a JPEG XL code stream (the three syntaxes) that says 20000 x 20000 is refused at once, before a frame is rendered, with the reason "the size".
#[test]
fn t05_a_jpegxl_stream_that_says_20000_square_is_refused_before_it_is_rendered() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for ts in ["1.2.840.10008.1.2.4.110", "1.2.840.10008.1.2.4.111", "1.2.840.10008.1.2.4.112"] {
        let what = format!("{ts} 20000 x 20000");
        let (result, peak) = extract_within(dicom_with_pixels(ts, 1, 1, 1, jxl_declaring(20000)), 10, &what);
        assert_refused(&result, peak, &what);
        let reason = ibis_formats::words::text("medical.dicom.warning.size");
        let warnings = &result.as_ref().unwrap().warnings;
        assert!(warnings.contains(&reason), "{what}: the reason is the size ({warnings:?})");
    }
}

/// T09: what a decoder gives short or broken, from real streams: a JPEG 2000 RGB stream and JPEG-LS streams of one and of three components, each cut at every length and with a byte
/// changed at every place: a preview or a warning, never a panic. (A JPEG 2000 stream of four channels cannot be made here: the encoder writes grey and RGB only; the four-channel
/// arm is the one T08 tries with a short buffer.)
#[test]
fn t09_short_or_broken_streams_never_panic() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let rgb: Vec<u8> = (0..4 * 4 * 3).map(|i| (i * 17) as u8).collect();
    let j2k = j2k_rs::encode_j2k(&rgb, 4, 4, j2k_rs::PixelFormat::Rgb8, &j2k_rs::EncodeOptions::default()).unwrap();
    let mut jls1 = Vec::new();
    jpegls::encode_image(&(0..16u16).map(|i| i * 9).collect::<Vec<_>>(), 4, 4, 1, &jpegls::EncodeOptions::default(), &mut jls1).unwrap();
    let mut jls3 = Vec::new();
    jpegls::encode_image(&(0..48u16).map(|i| i * 5).collect::<Vec<_>>(), 4, 4, 3, &jpegls::EncodeOptions::default(), &mut jls3).unwrap();
    for (name, ts, samples, stream) in [("JPEG 2000 RGB", J2K[0], 3u16, j2k), ("JPEG-LS 1", JLS[0], 1, jls1), ("JPEG-LS 3", JLS[0], 3, jls3)] {
        let mut variants: Vec<Vec<u8>> = (1..stream.len()).map(|n| stream[..n].to_vec()).collect();
        for at in 0..stream.len() {
            let mut v = stream.clone();
            v[at] ^= 0x5a;
            variants.push(v);
        }
        for (i, v) in variants.into_iter().enumerate() {
            let what = format!("{name} variant {i}");
            let r = std::panic::catch_unwind(|| extract_within(dicom_with_pixels(ts, 4, 4, samples, v), 10, &what));
            assert!(r.is_ok(), "{what}: a panic");
        }
    }
}

/// L10 (design `image-limit-per-side.md`, the user's decision of 2026-12-06): a DICOM has no preview side of its own: its pixels are kept whole (inside the one limit) as a PNG, which the
/// app's one way of showing a picture (shrunk while it is read, at the size shown) shows. The PNG is written a row at a time, so what is held at once is the file's own pixels and the file
/// written again and the PNG, never the picture as RGBA (4 bytes a pixel) or as the PNG's raw rows besides.
#[test]
fn l10_an_uncompressed_picture_is_written_whole_as_a_png_row_by_row() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (cols, rows) = (8000u16, 6000u16);
    let pixels: Vec<u8> = (0..cols as usize * rows as usize).map(|i| (i % 251) as u8).collect();
    let raw = pixels.len();
    let dcm = dicom_with_pixels(UNCOMPRESSED, rows, cols, 1, pixels);
    let (result, peak) = extract_within(dcm, 60, "8000 x 6000 uncompressed");
    let asset = result.expect("read");
    let png = asset.png_bytes.expect("a preview");
    assert_eq!(ibis_formats::dicom::png_size(&png), Some((8000, 6000)), "the picture is kept at its own size");
    // The file (held by the test and read in the thread), the pixels the reader takes out of it, and the file written again: copies of the raw pixels, and the PNG; not the RGBA (4 x raw) nor the
    // PNG's raw rows (4 x raw) besides.
    eprintln!("8000 x 6000: peak {} MiB, raw pixels {} MiB, png {} MiB", peak >> 20, raw >> 20, png.len() >> 20);
    assert!(peak < raw * 4, "{} MiB held at once for {} MiB of pixels", peak >> 20, raw >> 20);
}
