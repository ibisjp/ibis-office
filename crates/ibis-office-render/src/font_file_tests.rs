// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0068 (the resident memory of the downloaded fonts): `shape_view::fonts_of_file` gives the text system a font file without reading the whole file into the heap (the file is
//! mapped, not copied), and keeps giving a collection split into its fonts. The tests make their own font: Carlito with one more table of zeros, as long as the test wants
//! (a real downloaded font is 26 MB; nothing of it is in the repository).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::{Path, PathBuf};

/// Counts, for the thread that asks, the bytes of the allocations of 1 MB or more (a font file read into the heap is one such allocation). Only this crate's test binary has it,
/// and the count is one `Cell` in a thread-local: the other tests are not slowed.
struct CountingAllocator;

ibis_tls::thread_local! {
    static BIG_BYTES: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() >= 1 << 20 {
            BIG_BYTES.with(|c| c.set(c.get() + layout.size() as u64));
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size >= 1 << 20 && new_size > layout.size() {
            BIG_BYTES.with(|c| c.set(c.get() + new_size as u64));
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The bytes of the big allocations (1 MB or more) `f` made on this thread.
fn big_allocations_of<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = BIG_BYTES.with(Cell::get);
    let value = f();
    (value, BIG_BYTES.with(Cell::get) - before)
}

fn carlito() -> &'static [u8] {
    include_bytes!("../fonts/carlito/Carlito-Regular.ttf")
}

/// Carlito with one table more (`zzzz`, `extra` bytes of zeros): still a valid font, and as big as the test wants.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn padded_font(extra: usize) -> Vec<u8> {
    let font = carlito();
    let be16 = |at: usize| u16::from_be_bytes([font[at], font[at + 1]]) as usize;
    let be32 = |at: usize| u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]]) as usize;
    let count = be16(4);
    let new_count = count + 1;
    let directory_end = 12 + 16 * new_count;
    let mut records: Vec<(Vec<u8>, usize, usize, usize)> = (0..count).map(|i| (font[12 + 16 * i..12 + 16 * i + 4].to_vec(), be32(12 + 16 * i + 4), be32(12 + 16 * i + 8), be32(12 + 16 * i + 12))).collect();
    let mut body = Vec::new();
    let mut placed = Vec::new();
    for (tag, checksum, offset, length) in &records {
        while (directory_end + body.len()) % 4 != 0 {
            body.push(0);
        }
        placed.push((tag.clone(), *checksum, directory_end + body.len(), *length));
        body.extend_from_slice(&font[*offset..*offset + *length]);
    }
    while (directory_end + body.len()) % 4 != 0 {
        body.push(0);
    }
    placed.push((b"zzzz".to_vec(), 0, directory_end + body.len(), extra));
    body.resize(body.len() + extra, 0);
    records.clear();
    let mut out = Vec::with_capacity(directory_end + body.len());
    out.extend_from_slice(&font[..4]);
    out.extend_from_slice(&(new_count as u16).to_be_bytes());
    let entry_selector = (usize::BITS - 1 - new_count.leading_zeros()) as u16;
    let search_range = (1u16 << entry_selector) * 16;
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&((new_count as u16) * 16 - search_range).to_be_bytes());
    for (tag, checksum, offset, length) in &placed {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(*checksum as u32).to_be_bytes());
        out.extend_from_slice(&(*offset as u32).to_be_bytes());
        out.extend_from_slice(&(*length as u32).to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

/// A collection of the fonts (each font's table offsets are from the start of the file).
fn collection_of(fonts: &[Vec<u8>]) -> Vec<u8> {
    let header = 12 + 4 * fonts.len();
    let mut offsets = Vec::new();
    let mut body = Vec::new();
    for font in fonts {
        while (header + body.len()) % 4 != 0 {
            body.push(0);
        }
        let base = header + body.len();
        offsets.push(base as u32);
        let mut copy = font.clone();
        let count = u16::from_be_bytes([copy[4], copy[5]]) as usize;
        for i in 0..count {
            let at = 12 + 16 * i + 8;
            let offset = u32::from_be_bytes([copy[at], copy[at + 1], copy[at + 2], copy[at + 3]]) + base as u32;
            copy[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }
        body.extend_from_slice(&copy);
    }
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
    for offset in offsets {
        out.extend_from_slice(&offset.to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

/// A folder of the test's own under `target/`, removed at the end.
struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("k0068-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const PADDING: usize = 48 << 20;

/// P1: a 48 MB font file is not read into the heap: the allocations of 1 MB or more that giving it to the text system makes add up to less than 4 MB.
#[test]
fn k0068_a_downloaded_font_is_not_read_into_the_heap() {
    let folder = Folder::new("heap");
    let path = folder.0.join("big.ttf");
    let font = padded_font(PADDING);
    std::fs::write(&path, &font).unwrap();
    drop(font);
    let (fonts, big) = big_allocations_of(|| crate::shape_view::fonts_of_file(&path));
    assert_eq!(fonts.len(), 1);
    assert_eq!(fonts[0].len() as u64, std::fs::metadata(&path).unwrap().len(), "the whole file is what the text system gets");
    assert!(big < 4 << 20, "{big} bytes of big allocations: the file was copied into the heap");
}

/// P5: a mapped font file that is replaced (written to another name and renamed over it, as セットアップ does with its `.part`) keeps what was given: the bytes do not change.
#[cfg(unix)]
#[test]
fn k0068_a_replaced_font_file_keeps_the_mapping() {
    let folder = Folder::new("replace");
    let path = folder.0.join("a.ttf");
    let first = padded_font(1 << 20);
    std::fs::write(&path, &first).unwrap();
    let fonts = crate::shape_view::fonts_of_file(&path);
    let given: Vec<u8> = fonts[0].to_vec();
    assert_eq!(given, first);
    let part = folder.0.join("a.ttf.part");
    std::fs::write(&part, carlito()).unwrap();
    std::fs::rename(&part, &path).unwrap();
    assert_eq!(fonts[0].as_ref(), &first[..], "the font that was given is the old file's");
    let again = crate::shape_view::fonts_of_file(&path);
    assert_eq!(again[0].as_ref(), carlito(), "a new look at the file gives the new one");
}

/// P6: a collection is split into one font file each (the text system reads the first font of a collection only), as before.
#[test]
fn k0068_collection_is_still_split() {
    let folder = Folder::new("collection");
    let path = folder.0.join("two.ttc");
    let two = [padded_font(1000), carlito().to_vec()];
    std::fs::write(&path, collection_of(&two)).unwrap();
    let fonts = crate::shape_view::fonts_of_file(&path);
    assert_eq!(fonts.len(), 2, "one font file for each font of the collection");
    for font in &fonts {
        assert!(matches!(&font[..4], [0, 1, 0, 0] | b"OTTO" | b"true"), "a font file, not the collection");
        let count = u16::from_be_bytes([font[4], font[5]]) as usize;
        assert!(count >= 10, "its tables are there: {count}");
        let face = ttf_parser::Face::parse(font, 0).expect("it parses as a font");
        assert!(face.number_of_glyphs() > 100);
    }
}
