// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0068 (the resident memory of the downloaded fonts) on the Mac text system: a downloaded font file given to it (`shape_view::fonts_of_file`) does not stay in the heap (P2), is
//! drawn as the copied one is (P3), and the PDF export still gets the whole file from `font_data` (P4). The tests make their own fonts (Carlito under another family name, with a
//! table of zeros to make it big); a scenario, not a `#[test]`: the Mac text system needs the main thread. The render crate has the tests of the file side (`font_file_tests.rs`).
#![allow(dead_code)]
use crate::shell::scenario::Scenario;
use gpui_kit::*;

const FAMILY: &str = "Carlitk";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    #[allow(unused_mut)]
    let mut all: Vec<(&'static str, fn())> = Vec::new();
    // Fonts added from a mapped file: the Mac text system (the others copy what `add_fonts` is given).
    #[cfg(target_os = "macos")]
    all.extend([
        ("shell::k0068_mac_font_footprint", font_footprint as fn()),
        ("shell::k0068_mapped_font_draws_like_the_copied_one", mapped_font_draws_like_the_copied_one as fn()),
        ("shell::k0068_font_data_for_pdf_is_the_file", font_data_for_pdf_is_the_file as fn()),
        ("shell::k0068_font_tables_of_an_added_mapped_font", font_tables_of_an_added_mapped_font as fn()),
    ]);
    // The installed fonts' files are not read into the heap: macOS (CoreText) and Linux (and iOS, the same text system: gpui-pre-wgpu).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    all.extend([
        ("shell::k0068_laying_out_a_latin_heading_reads_no_big_file", laying_out_a_latin_heading_reads_no_big_file as fn()),
        ("shell::k0068_font_tables_match_the_whole_file", font_tables_match_the_whole_file as fn()),
        ("shell::k0068_font_tables_do_not_keep_the_whole_file", font_tables_do_not_keep_the_whole_file as fn()),
        ("shell::k0068_pair_kerning_from_tables_is_the_same", pair_kerning_from_tables_is_the_same as fn()),
        ("shell::k0068_pdf_export_reads_no_big_font_file", pdf_export_reads_no_big_font_file as fn()),
        ("shell::k0068_pdf_with_mapped_fonts_is_byte_for_byte_the_same", pdf_with_mapped_fonts_is_byte_for_byte_the_same as fn()),
        ("shell::k0068_descriptor_patch_equals_the_copy", descriptor_patch_equals_the_copy as fn()),
        ("shell::k0068_font_file_is_the_installed_files_path_and_index", font_file_is_the_installed_files_path_and_index as fn()),
    ]);
    all
}

/// Carlito (the render crate's bundled font) under the family name `Carlitk`, with one more table (`zzzz`, `extra` bytes of zeros).
fn padded_font(extra: usize) -> Vec<u8> {
    let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).unwrap();
    let be16 = |at: usize| u16::from_be_bytes([font[at], font[at + 1]]) as usize;
    let be32 = |at: usize| u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]]) as usize;
    let count = be16(4);
    let new_count = count + 1;
    let directory_end = 12 + 16 * new_count;
    let mut body = Vec::new();
    let mut placed = Vec::new();
    for i in 0..count {
        while (directory_end + body.len()) % 4 != 0 {
            body.push(0);
        }
        let (offset, length) = (be32(12 + 16 * i + 8), be32(12 + 16 * i + 12));
        placed.push((font[12 + 16 * i..12 + 16 * i + 4].to_vec(), be32(12 + 16 * i + 4), directory_end + body.len(), length));
        body.extend_from_slice(&font[offset..offset + length]);
    }
    while (directory_end + body.len()) % 4 != 0 {
        body.push(0);
    }
    placed.push((b"zzzz".to_vec(), 0, directory_end + body.len(), extra));
    body.resize(body.len() + extra, 0);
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
    // The family name: "Carlito" → "Carlitk" in the name table (both encodings, same length).
    for (from, to) in [(&b"Carlito"[..], &b"Carlitk"[..]), (&b"\0C\0a\0r\0l\0i\0t\0o"[..], &b"\0C\0a\0r\0l\0i\0t\0k"[..])] {
        let mut at = 0;
        while let Some(found) = out[at..].windows(from.len()).position(|w| w == from) {
            out[at + found..at + found + from.len()].copy_from_slice(to);
            at += found + from.len();
        }
    }
    out
}

/// A font file of the test's own under `target/`.
struct FontFile(std::path::PathBuf);
impl FontFile {
    fn new(name: &str, extra: usize) -> Self {
        let dir = crate::shell::scenario::repo_root().join("target").join(format!("k0068-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("carlitk.ttf");
        std::fs::write(&path, padded_font(extra)).unwrap();
        Self(path)
    }
}
impl Drop for FontFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

/// The resident set of this process, in bytes (`ps`, the same on macOS and Linux).
fn resident_bytes() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().unwrap() * 1024
}

/// P2: a 48 MB downloaded font given to the text system adds less than 12 MB to the resident set (it was 90 MB and more: the file read into the heap, and the text system's own
/// copy of it).
fn font_footprint() {
    let file = FontFile::new("footprint", 48 << 20);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    // Warm up: the text system's first font and the allocator's first pages are not what is measured.
    s.update(|_, _, cx| {
        let warm = FontFile::new("warm", 1 << 20);
        cx.text_system().add_fonts(ibis_office_render::shape_view::fonts_of_file(&warm.0)).expect("a font is added");
    });
    let before = resident_bytes();
    let path = file.0.clone();
    s.update(move |_, _, cx| {
        let fonts = ibis_office_render::shape_view::fonts_of_file(&path);
        assert_eq!(fonts.len(), 1);
        cx.text_system().add_fonts(fonts).expect("the font is added");
    });
    let grown = resident_bytes().saturating_sub(before);
    assert!(grown < 12 << 20, "the resident set grew by {} MB for a 48 MB font file", grown >> 20);
}

/// P3: the font given from a file is drawn: its family is found and a letter's advance is the font file's own (`hmtx`).
fn mapped_font_draws_like_the_copied_one() {
    let file = FontFile::new("draws", 1 << 20);
    let bytes = std::fs::read(&file.0).unwrap();
    let face = ttf_parser::Face::parse(&bytes, 0).unwrap();
    let units = face.units_per_em() as f32;
    let expected = |c: char| face.glyph_hor_advance(face.glyph_index(c).unwrap()).unwrap() as f32 * 20.0 / units;
    let path = file.0.clone();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(move |_, window, cx| {
        cx.text_system().add_fonts(ibis_office_render::shape_view::fonts_of_file(&path)).expect("the font is added");
        let system = window.text_system();
        let font = gpui_kit::font(FAMILY);
        let id = system.resolve_font(&font);
        for c in ['H', 'e', 'W'] {
            let got: f32 = system.advance(id, px(20.0), c).expect("an advance").width.into();
            assert!((got - expected(c)).abs() < 0.05, "{c}: {got} against {}", expected(c));
        }
        let text = "Hello";
        let run = TextRun { len: text.len(), font: font.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
        let line = system.shape_line(SharedString::from(text), px(20.0), &[run], None);
        assert!(line.runs.iter().all(|r| r.font_id == id), "the whole line is in the added font");
    });
}

/// P4: `font_data` (what the PDF export embeds) gives the whole font file, the same each time.
fn font_data_for_pdf_is_the_file() {
    let file = FontFile::new("pdf", 1 << 20);
    let bytes = std::fs::read(&file.0).unwrap();
    let path = file.0.clone();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(move |_, window, cx| {
        cx.text_system().add_fonts(ibis_office_render::shape_view::fonts_of_file(&path)).expect("the font is added");
        let system = window.text_system();
        let id = system.resolve_font(&gpui_kit::font(FAMILY));
        let (first, index) = system.font_data(id).expect("the font's data");
        assert_eq!(index, 0);
        assert!(first.as_slice() == bytes.as_slice(), "the data is the file's ({} bytes against {})", first.len(), bytes.len());
        let (second, _) = system.font_data(id).expect("the font's data again");
        assert!(second.as_slice() == bytes.as_slice(), "the same the second time");
    });
}

// ---- the metrics of a font are read from its tables, not from the whole file (`TextSystem::font_tables`; a Japanese typeface's file is 25 MB)

/// The tables the metrics are read from (`ibis_office_render::shape_view`'s `METRIC_TABLES`).
const TABLES: [[u8; 4]; 5] = [*b"head", *b"hhea", *b"OS/2", *b"post", *b"VDMX"];

/// Counts the allocations of 20 MB or more of the whole process (a font file read into the heap is one such allocation): the scenario build only, never the app's own build. Every
/// other allocation costs one comparison. It is the allocator of the scenario program (`tests/scenarios.rs` declares it), not of this library: a library that declares one takes
/// the place of every other program's that links it with the scenarios on (the Quick Look process has its own, K0276).
pub struct BigAllocations;
static BIG_ALLOCATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const BIG: usize = 20 << 20;

unsafe impl std::alloc::GlobalAlloc for BigAllocations {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        if layout.size() >= BIG {
            BIG_ALLOCATIONS.fetch_add(layout.size() as u64, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        if new_size >= BIG && new_size > layout.size() {
            BIG_ALLOCATIONS.fetch_add(new_size as u64, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}


/// The bytes of table `tag` of font `index` of the font file (or collection) `data`.
fn table_of(data: &[u8], index: u32, tag: &[u8; 4]) -> Option<Vec<u8>> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let face = if data.starts_with(b"ttcf") { u32_at(12 + 4 * index as usize)? } else { 0 };
    (0..u16_at(face + 4)?).find_map(|i| {
        let record = face + 12 + 16 * i;
        (data.get(record..record + 4)? == tag).then(|| data.get(u32_at(record + 8)?..u32_at(record + 8)? + u32_at(record + 12)?).map(<[u8]>::to_vec))?
    })
}

/// Q1: laying out a document whose text is a Latin heading and Japanese does not read a font file into the heap: no allocation of 20 MB or more (the 25 MB of the typeface's file
/// were read for its Windows ascent and descent, and again for its code pages, and kept). Run on its own (`-- k0068_laying_out`): a font read by an earlier scenario is in the
/// text system's cache and is not read again.
fn laying_out_a_latin_heading_reads_no_big_file() {
    let dir = crate::shell::scenario::repo_root().join("target").join(format!("k0068-md-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("heading.md");
    std::fs::write(&path, "# Hello\n\n日本語の本文です。English text follows.\n\n- one\n- two\n").unwrap();
    let before = BIG_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.settle();
    let big = BIG_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed) - before;
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(big == 0, "{} MB of allocations of 20 MB or more while the document was laid out", big >> 20);
}

/// The typefaces of the system the tests read, as long as the machine has them (a collection and single files).
#[cfg(target_os = "macos")]
const SYSTEM_TYPEFACES: [&str; 5] = ["Hiragino Sans", "Hiragino Mincho ProN", "Arial", "Times New Roman", "Menlo"];
#[cfg(not(target_os = "macos"))]
const SYSTEM_TYPEFACES: [&str; 4] = ["Noto Sans CJK JP", "Noto Serif CJK JP", "DejaVu Sans", "Takao P明朝"];

/// A typeface whose file is 20 MB and more, on the machines the tests run on (the collections of Hiragino; Noto CJK).
#[cfg(target_os = "macos")]
const BIG_TYPEFACE: &str = "Hiragino Mincho ProN";
#[cfg(not(target_os = "macos"))]
const BIG_TYPEFACE: &str = "Noto Serif CJK JP";

/// Q2: the tables `font_tables` gives are the file's own, byte for byte, in an sfnt that holds only them: for installed typefaces (collections and single files).
fn font_tables_match_the_whole_file() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(|_, window, _| {
        let system = window.text_system();
        let mut checked = 0;
        for family in SYSTEM_TYPEFACES {
            let id = system.resolve_font(&gpui_kit::font(family));
            let (Some((whole, index)), Some((light, light_index))) = (system.font_data(id), system.font_tables(id, &TABLES)) else { continue };
            assert!(light.len() < 8 << 20, "{family}: the reduced font is {} bytes", light.len());
            // The directory is in the order of the tags: readers (skrifa, harfrust) look a table up by binary search.
            let tags: Vec<&[u8]> = (0..u16::from_be_bytes([light[4], light[5]]) as usize).map(|i| &light[12 + 16 * i..16 + 16 * i]).collect();
            assert!(tags.windows(2).all(|w| w[0] < w[1]), "{family}: the table directory is not sorted");
            for tag in &TABLES {
                assert_eq!(table_of(&light, light_index, tag), table_of(&whole, index, tag), "{family}: table {}", String::from_utf8_lossy(tag));
            }
            checked += 1;
        }
        assert!(checked >= 1, "the machine has none of the typefaces");
    });
}

/// Q3: the tables of a 25 MB typeface file are read without keeping the file: the resident set grows by less than 8 MB. Run on its own (`-- k0068_font_tables_do_not`) as Q1.
fn font_tables_do_not_keep_the_whole_file() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(|_, window, _| {
        let system = window.text_system();
        // The largest of the typefaces that are on the machine, by the size of the file (the collections of Hiragino are 20 MB and more).
        let id = system.resolve_font(&gpui_kit::font(BIG_TYPEFACE));
        let before = resident_bytes();
        let Some((light, _)) = system.font_tables(id, &TABLES) else { return };
        let grown = resident_bytes().saturating_sub(before);
        assert!(light.len() < 1 << 20);
        assert!(grown < 8 << 20, "the resident set grew by {} MB for the tables of a typeface", grown >> 20);
    });
}

/// Q4: the tables of a font added from a mapped file (K0068) are the file's own and are read from the mapping: no copy of the 48 MB.
fn font_tables_of_an_added_mapped_font() {
    let file = FontFile::new("tables", 48 << 20);
    let bytes = std::fs::read(&file.0).unwrap();
    let path = file.0.clone();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(move |_, window, cx| {
        cx.text_system().add_fonts(ibis_office_render::shape_view::fonts_of_file(&path)).expect("the font is added");
        let system = window.text_system();
        let id = system.resolve_font(&gpui_kit::font(FAMILY));
        let before = resident_bytes();
        let (light, index) = system.font_tables(id, &TABLES).expect("the tables");
        let grown = resident_bytes().saturating_sub(before);
        assert!(grown < 8 << 20, "the resident set grew by {} MB for the tables of a mapped font", grown >> 20);
        assert!(light.len() < 1 << 20, "the reduced font is {} bytes", light.len());
        for tag in &TABLES {
            assert_eq!(table_of(&light, index, tag), table_of(&bytes, 0, tag), "table {}", String::from_utf8_lossy(tag));
        }
    });
}

/// Q5: the shaping of a pair of characters (what `Resources::pair_kerning` does with harfrust) comes out the same from the shaping tables as from the whole file: the advances of
/// the pairs of Latin and Japanese letters, with and without the `kern` feature, in the typefaces of the machine.
fn pair_kerning_from_tables_is_the_same() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(|_, window, _| {
        let system = window.text_system();
        let advance = |data: &[u8], index: u32, pair: &str, kern: u32| -> Option<i32> {
            let font = harfrust::FontRef::from_index(data, index).ok()?;
            let shaper_data = harfrust::ShaperData::new(&font);
            let shaper = shaper_data.shaper(&font).build();
            let mut buffer = harfrust::UnicodeBuffer::new();
            buffer.push_str(pair);
            buffer.guess_segment_properties();
            let features = [harfrust::Feature::new(harfrust::Tag::new(b"kern"), kern, ..)];
            Some(shaper.shape(buffer, &features).glyph_positions().iter().map(|p| p.x_advance).sum())
        };
        let mut compared = 0;
        for family in SYSTEM_TYPEFACES {
            let id = system.resolve_font(&gpui_kit::font(family));
            let (Some((whole, index)), Some((light, light_index))) = (system.font_data(id), system.font_tables(id, &ibis_office_render::shape_view::SHAPING_TABLES)) else { continue };
            for pair in ["AV", "To", "Ty", "fi", "Wa", "日本", "ー々", "（あ"] {
                for kern in [0, 1] {
                    assert_eq!(advance(&light, light_index, pair, kern), advance(&whole, index, pair, kern), "{family}: {pair} kern={kern}");
                    compared += 1;
                }
            }
        }
        assert!(compared > 0, "no typeface to compare");
    });
}

// ---- the PDF export holds an installed font's file mapped, not copied (`PdfWriter::register_fonts`, `TextSystem::font_file`)

/// Export `file` (a document of `test/editing`) as a vector PDF into a folder of the test's own and return the PDF's bytes.
fn export_pdf(file: &str, tag: &str) -> Vec<u8> {
    use crate::export::{Format, Options, export};
    let root = crate::shell::scenario::repo_root();
    let data = std::fs::read(root.join("test/editing").join(file)).expect("the file");
    let presentation = ibis_formats::read(&data).expect("a document");
    let out_dir = root.join("target").join(format!("k0068-pdf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let name = std::path::Path::new(file).file_stem().unwrap().to_string_lossy().into_owned();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.clone(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(file.into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let bytes = std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF");
    let _ = std::fs::remove_dir_all(&out_dir);
    bytes
}

/// F1: writing a PDF of a document in a system typeface does not read a font file into the heap: no allocation of 20 MB or more (the 25 MB of the typeface's file, and the copy
/// krilla patches, were two of them). Run on its own (`-- k0068_pdf_export_reads`): a font read earlier is in the text system's cache.
fn pdf_export_reads_no_big_font_file() {
    let before = BIG_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed);
    let pdf = export_pdf("docx-report.docx", "heap");
    let big = BIG_ALLOCATIONS.load(std::sync::atomic::Ordering::Relaxed) - before;
    assert!(pdf.starts_with(b"%PDF"), "a PDF");
    assert!(big == 0, "{} MB of allocations of 20 MB or more while the PDF was written", big >> 20);
}

/// F2: the PDF with the fonts mapped is the PDF with the fonts copied, byte for byte (the same document twice with the same way gives the same bytes first, so that a
/// difference is the fonts' way and nothing else).
fn pdf_with_mapped_fonts_is_byte_for_byte_the_same() {
    for file in ["docx-report.docx", "pptx-plan.pptx"] {
        crate::pdf_vector::copy_fonts_for_tests(false);
        let mapped = export_pdf(file, "mapped");
        let mapped_again = export_pdf(file, "mapped2");
        assert!(mapped == mapped_again, "{file}: two exports the same way differ ({} and {} bytes): the comparison would not mean anything", mapped.len(), mapped_again.len());
        crate::pdf_vector::copy_fonts_for_tests(true);
        let copied = export_pdf(file, "copied");
        crate::pdf_vector::copy_fonts_for_tests(false);
        assert!(mapped == copied, "{file}: the PDF with mapped fonts differs from the one with copied fonts ({} and {} bytes)", mapped.len(), copied.len());
    }
}

/// F3: the patch of the descriptor (a position and two bytes each) applied to a copy is the copy `descriptor_metrics_font` made (Carlito and the machine's typefaces).
fn descriptor_patch_equals_the_copy() {
    let carlito = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).unwrap();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(move |_, window, _| {
        let system = window.text_system();
        let mut fonts: Vec<(String, std::sync::Arc<Vec<u8>>, u32)> = vec![("Carlito".into(), std::sync::Arc::new(carlito), 0)];
        for family in SYSTEM_TYPEFACES {
            if let Some((data, index)) = system.font_data(system.resolve_font(&gpui_kit::font(family))) {
                fonts.push((family.into(), data, index));
            }
        }
        let mut patched_some = false;
        for (name, data, index) in &fonts {
            let copy = crate::pdf_vector::descriptor_metrics_font(data, *index);
            let patches = crate::pdf_vector::descriptor_metrics_patches(data, *index);
            assert_eq!(copy.is_some(), patches.is_some(), "{name}: patched or left as it is");
            if let (Some(copy), Some(patches)) = (copy, patches) {
                let mut by_patches = data.to_vec();
                for (at, bytes) in &patches {
                    by_patches[*at..*at + 2].copy_from_slice(bytes);
                }
                assert!(by_patches == copy, "{name}: the patched copy differs");
                patched_some = true;
            }
        }
        assert!(patched_some || fonts.len() > 1, "nothing compared");
    });
}

/// F4: `font_file` of an installed typeface is the path and the index of its file: the tables read at that place are the ones `font_data` has (a collection's face included).
fn font_file_is_the_installed_files_path_and_index() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.update(|_, window, _| {
        let system = window.text_system();
        let mut checked = 0;
        for family in SYSTEM_TYPEFACES {
            let id = system.resolve_font(&gpui_kit::font(family));
            let (Some((whole, index)), Some((path, file_index))) = (system.font_data(id), system.font_file(id)) else { continue };
            assert_eq!(file_index, index, "{family}: the index in the file");
            let mapped = ibis_office_render::shape_view::mapped_font_file(&path).expect("the file maps");
            assert!(mapped == whole.as_slice(), "{family}: the file at {} is not the font_data", path.display());
            checked += 1;
        }
        assert!(checked >= 1, "the machine has none of the typefaces");
    });
}
