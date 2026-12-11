// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The stand-in for a CJK CID font a PDF does not embed (#362): the font files of the PC (or the ones the app downloaded), chosen by the
//! character collection, mincho or gothic, bold. `ibis-pdf` has no file access (it runs in the browser too), so the function that finds the
//! font is set here, once, for the desktop app.
use ibis_pdf::cjk_font::{CjkCollection, CjkFontQuery};

/// A font file by its file name and the index of the font in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub file: &'static str,
    pub index: u32,
}

const fn c(file: &'static str, index: u32) -> Candidate {
    Candidate { file, index }
}

/// The candidates for `query`, the best first: the fonts of the app (BIZ UD, downloaded), 游, MS (Windows), Hiragino and the other fonts of macOS,
/// Noto CJK (Linux; in a .ttc the order is JP, KR, SC, TC, HK). A bold face first where the family has one.
pub fn candidates(q: &CjkFontQuery) -> Vec<Candidate> {
    use CjkCollection::*;
    let mut v: Vec<Candidate> = Vec::new();
    match (q.collection, q.serif) {
        (Japan1, true) => {
            if q.bold {
                v.extend([c("yumindb.ttf", 0), c("NotoSerifCJK-Bold.ttc", 0)]);
            }
            v.extend([
                c("BIZ-UDMinchoM.ttc", 0), c("BIZUDMincho-Regular.ttf", 0), c("yumin.ttf", 0), c("msmincho.ttc", 0),
                c("\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{660e}\u{671d} ProN.ttc", 0), c("HiraMinProN-W3.ttc", 0),
                c("NotoSerifCJK-Regular.ttc", 0), c("NotoSerifCJKjp-Regular.otf", 0),
            ]);
        }
        (Japan1, false) => {
            if q.bold {
                v.extend([c("BIZ-UDGothicB.ttc", 0), c("YuGothB.ttc", 0), c("\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af} W6.ttc", 0), c("NotoSansCJK-Bold.ttc", 0)]);
            }
            v.extend([
                c("BIZ-UDGothicR.ttc", 0), c("BIZUDGothic-Regular.ttf", 0), c("YuGothR.ttc", 0), c("msgothic.ttc", 0),
                c("\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af} W3.ttc", 0), c("HiraginoSans-W3.ttc", 0),
                c("NotoSansCJK-Regular.ttc", 0), c("NotoSansCJKjp-Regular.otf", 0),
            ]);
        }
        (GB1, true) => v.extend([c("simsun.ttc", 0), c("Songti.ttc", 0), c("NotoSerifCJK-Regular.ttc", 2), c("NotoSerifCJKsc-Regular.otf", 0)]),
        (GB1, false) => {
            if q.bold {
                v.push(c("msyhbd.ttc", 0));
            }
            v.extend([c("msyh.ttc", 0), c("PingFang.ttc", 0), c("NotoSansCJK-Regular.ttc", 2), c("NotoSansCJKsc-Regular.otf", 0)]);
        }
        (CNS1, true) => v.extend([c("mingliu.ttc", 0), c("Songti.ttc", 0), c("NotoSerifCJK-Regular.ttc", 3), c("NotoSerifCJKtc-Regular.otf", 0)]),
        (CNS1, false) => {
            if q.bold {
                v.push(c("msjhbd.ttc", 0));
            }
            v.extend([c("msjh.ttc", 0), c("PingFang.ttc", 0), c("NotoSansCJK-Regular.ttc", 3), c("NotoSansCJKtc-Regular.otf", 0)]);
        }
        (Korea1, true) => v.extend([c("batang.ttc", 0), c("AppleMyungjo.ttf", 0), c("NotoSerifCJK-Regular.ttc", 1), c("NotoSerifCJKkr-Regular.otf", 0)]),
        (Korea1, false) => {
            if q.bold {
                v.push(c("malgunbd.ttf", 0));
            }
            v.extend([c("malgun.ttf", 0), c("AppleSDGothicNeo.ttc", 0), c("NotoSansCJK-Regular.ttc", 1), c("NotoSansCJKkr-Regular.otf", 0)]);
        }
    }
    v
}

/// The first of `candidates` that `exists` accepts (the PC's fonts are looked up one by one: the first that is there is the one).
pub fn pick(candidates: &[Candidate], exists: &dyn Fn(&str) -> bool) -> Option<Candidate> {
    candidates.iter().copied().find(|cand| exists(cand.file))
}

/// The font `index` of `data` with its vertical glyphs in place of the horizontal ones (d-362-vert B): every character the font maps (`cmap`) goes to
/// the glyph its `vert` feature (OpenType's vertical alternates; `vrt2` where a font has no `vert`) substitutes, as a writer of vertical text does
/// (OpenType feature registry: "vert" is applied to all text set vertically). The interpreter finds a stand-in font's glyph by the character, so the
/// font it is given for a vertical CMap maps the characters to the vertical glyphs. `None` when the font has no vertical glyphs.
pub fn vertical_face(data: &[u8], index: u32) -> Option<Vec<u8>> {
    build_face(data, index, true).filter(|(_, vertical)| *vertical).map(|(font, _)| font)
}

/// The font with a `cmap` of its own: a format 12 subtable with the characters of the font's Unicode `cmap`s, the vertical glyphs in place of the horizontal ones
/// when `vertical`, and a format 14 subtable with the sequences of a kanji and a variation selector the Adobe-*-UCS2 maps have (#362,
/// `ibis_pdf::ucs2_base::variant_sequences`), each to the glyph the font has for it (its own format 14, as `ttf_parser::Face::glyph_variation_index` reads it),
/// made vertical too: hayro-interpret 0.10 draws such a CID with the format 14's glyph. The second value says whether any glyph was replaced by a vertical one.
fn build_face(data: &[u8], index: u32, vertical: bool) -> Option<(Vec<u8>, bool)> {
    use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
    use ttf_parser::{GlyphId, Tag};
    let face = ttf_parser::Face::parse(data, index).ok()?;
    let gsub = face.tables().gsub;
    let lookups_of = |tag: &[u8; 4]| {
        let mut v: Vec<u16> = gsub.map(|g| g.features.into_iter().filter(|f| f.tag == Tag::from_bytes(tag)).flat_map(|f| f.lookup_indices.into_iter()).collect()).unwrap_or_default();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut lookups = if vertical { lookups_of(b"vert") } else { Vec::new() };
    if vertical && lookups.is_empty() {
        lookups = lookups_of(b"vrt2");
    }
    let substitute = |mut glyph: GlyphId| {
        for &i in &lookups {
            let Some(lookup) = gsub.and_then(|g| g.lookups.get(i)) else { continue };
            for subtable in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::Single(single) = subtable else { continue };
                let Some(at) = single.coverage().get(glyph) else { continue };
                glyph = match single {
                    SingleSubstitution::Format1 { delta, .. } => GlyphId((i32::from(glyph.0) + i32::from(delta)) as u16),
                    SingleSubstitution::Format2 { substitutes, .. } => substitutes.get(at).unwrap_or(glyph),
                };
                break;
            }
        }
        glyph
    };
    let mut map = std::collections::BTreeMap::new();
    for subtable in face.tables().cmap?.subtables {
        if subtable.is_unicode() {
            subtable.codepoints(|cp| {
                if let Some(g) = subtable.glyph_index(cp) {
                    map.entry(cp).or_insert(g);
                }
            });
        }
    }
    let mut vertical_changed = false;
    for g in map.values_mut() {
        let v = substitute(*g);
        vertical_changed |= v != *g;
        *g = v;
    }
    // The variants the font has (a format 14's non-default UVS: a glyph of their own), made vertical: by selector, then by kanji.
    let mut variants: std::collections::BTreeMap<u32, Vec<(u32, u16)>> = std::collections::BTreeMap::new();
    for &(base, selector) in ibis_pdf::ucs2_base::variant_sequences() {
        if let Some(g) = face.glyph_variation_index(base, selector) {
            variants.entry(selector as u32).or_default().push((base as u32, substitute(g).0));
        }
    }
    if !vertical_changed && variants.is_empty() {
        return None;
    }
    // cmap with one format 12 subtable (Windows, Unicode full repertoire): runs of characters whose glyphs follow on.
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (&cp, &g) in &map {
        match groups.last_mut() {
            Some((start, end, gid)) if *end + 1 == cp && *gid + (cp - *start) == u32::from(g.0) => *end = cp,
            _ => groups.push((cp, cp, u32::from(g.0))),
        }
    }
    // limit-ok: one group per run of the font's own cmap (at most the 0x110000 code points), and the font is one of the PC's or the app's (`candidates`), not data of the PDF
    let mut cmap = Vec::with_capacity(36 + groups.len() * 12);
    // Two encoding records (OpenType cmap: platform 0 encoding 5 is format 14's, sorted before 3/10): format 14 after the format 12.
    let format12_len = 16 + groups.len() as u32 * 12;
    cmap.extend_from_slice(&[0, 0, 0, 2]);
    cmap.extend_from_slice(&[0, 0, 0, 5]);
    cmap.extend_from_slice(&(20 + format12_len).to_be_bytes());
    cmap.extend_from_slice(&[0, 3, 0, 10]);
    cmap.extend_from_slice(&20u32.to_be_bytes());
    cmap.extend_from_slice(&12u16.to_be_bytes());
    cmap.extend_from_slice(&0u16.to_be_bytes());
    cmap.extend_from_slice(&(16 + groups.len() as u32 * 12).to_be_bytes());
    cmap.extend_from_slice(&0u32.to_be_bytes());
    cmap.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (start, end, gid) in groups {
        for v in [start, end, gid] {
            cmap.extend_from_slice(&v.to_be_bytes());
        }
    }
    // Format 14 (OpenType cmap, "Format 14: Unicode Variation Sequences"): a VariationSelector record per selector, its non-default UVS table only
    // (uint24 unicode value, uint16 glyph ID; no default UVS: a kanji without a variant glyph goes to its own glyph by the format 12).
    let header = 10 + 11 * variants.len() as u32;
    let mut records = Vec::new();
    let mut tables = Vec::new();
    for (selector, mappings) in &variants {
        records.extend_from_slice(&selector.to_be_bytes()[1..]);
        records.extend_from_slice(&0u32.to_be_bytes());
        records.extend_from_slice(&(header + tables.len() as u32).to_be_bytes());
        tables.extend_from_slice(&(mappings.len() as u32).to_be_bytes());
        for (base, glyph) in mappings {
            tables.extend_from_slice(&base.to_be_bytes()[1..]);
            tables.extend_from_slice(&glyph.to_be_bytes());
        }
    }
    cmap.extend_from_slice(&14u16.to_be_bytes());
    cmap.extend_from_slice(&(header + tables.len() as u32).to_be_bytes());
    cmap.extend_from_slice(&(variants.len() as u32).to_be_bytes());
    cmap.extend_from_slice(&records);
    cmap.extend_from_slice(&tables);
    // The face's tables as they are, the cmap replaced, in a font of its own (a .ttc's face is taken out of the collection).
    let raw = ttf_parser::RawFace::parse(data, index).ok()?;
    let header_at = if data.starts_with(b"ttcf") {
        let at = 12 + 4 * index as usize;
        u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize
    } else {
        0
    };
    let version: [u8; 4] = data.get(header_at..header_at + 4)?.try_into().ok()?;
    let mut tables: Vec<([u8; 4], &[u8])> = Vec::new();
    for record in raw.table_records {
        let tag = record.tag.to_bytes();
        let body = if &tag == b"cmap" { &cmap[..] } else { data.get(record.offset as usize..(record.offset as usize).checked_add(record.length as usize)?)? };
        tables.push((tag, body));
    }
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let n = tables.len() as u16;
    let entry_selector = 15 - n.leading_zeros() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    // limit-ok: the size of the font file read (the PC's or the app's font, not data of the PDF), with the new cmap in place of the old
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&version);
    for v in [n, search_range, entry_selector, n * 16 - search_range] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    for (tag, body) in &tables {
        let mut sum = 0u32;
        for chunk in body.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum = sum.wrapping_add(u32::from_be_bytes(word));
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&sum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        offset += body.len().div_ceil(4) * 4;
    }
    for (_, body) in &tables {
        out.extend_from_slice(body);
        out.resize(out.len().div_ceil(4) * 4, 0);
    }
    Some((out, vertical_changed))
}

/// Whether one of `queries` (the CJK fonts a PDF draws and does not embed) has none of its candidates where `exists` looks: its characters would not be drawn
/// (#362, the board's d-362-linux-nofont A: a Linux PC without Noto CJK; the viewer says so in its bar and offers the fonts' download).
pub fn any_missing(queries: &[CjkFontQuery], exists: &dyn Fn(&str) -> bool) -> bool {
    queries.iter().any(|q| pick(&candidates(q), exists).is_none())
}

#[cfg(not(target_family = "wasm"))]
mod desktop {
    use super::*;
    use ibis_pdf::cjk_font::CjkFontFile;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, OnceLock};

    /// The folders that hold fonts, by OS (the first that has the file wins).
    fn font_folders() -> Vec<PathBuf> {
        let mut v = Vec::new();
        if cfg!(windows) {
            if let Some(w) = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")) {
                v.push(PathBuf::from(w).join("Fonts"));
            }
            if let Some(l) = std::env::var_os("LOCALAPPDATA") {
                v.push(PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
            }
        } else if cfg!(target_os = "macos") {
            v.push("/System/Library/Fonts".into());
            v.push("/System/Library/Fonts/Supplemental".into());
            v.push("/Library/Fonts".into());
            if let Some(h) = std::env::var_os("HOME") {
                v.push(PathBuf::from(h).join("Library").join("Fonts"));
            }
        } else {
            v.push("/usr/share/fonts".into());
            v.push("/usr/local/share/fonts".into());
            if let Some(h) = std::env::var_os("HOME") {
                v.push(PathBuf::from(h).join(".local").join("share").join("fonts"));
            }
        }
        v
    }

    /// `file` in `dir`, or in a folder under it (Linux keeps fonts in a folder per package), at most 3 levels down.
    fn find_in(dir: &Path, file: &str, depth: u32) -> Option<PathBuf> {
        let direct = dir.join(file);
        if direct.is_file() {
            return Some(direct);
        }
        if depth == 0 || cfg!(windows) {
            return None;
        }
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let p = entry.path();
            if p.is_dir() && let Some(found) = find_in(&p, file, depth - 1) {
                return Some(found);
            }
        }
        None
    }

    fn locate(file: &str) -> Option<PathBuf> {
        // The fonts the app downloaded (BIZ UD) come first for their own file names.
        if let Some(p) = ibis_office_base::app_data::downloaded_font_files().into_iter().find(|p| p.file_name().and_then(|n| n.to_str()) == Some(file)) {
            return Some(p);
        }
        font_folders().iter().find_map(|d| find_in(d, file, 3))
    }

    static FOUND: OnceLock<Mutex<(u64, HashMap<String, Option<PathBuf>>)>> = OnceLock::new();
    static DATA: OnceLock<Mutex<HashMap<PathBuf, Arc<Vec<u8>>>>> = OnceLock::new();
    /// The vertical fonts made (`vertical_face`), by the file and the index of the font in it (`None`: the font has no vertical glyphs).
    static VERTICAL: OnceLock<Mutex<HashMap<(PathBuf, u32), Option<Arc<Vec<u8>>>>>> = OnceLock::new();

    fn locate_cached(file: &str) -> Option<PathBuf> {
        let mut m = FOUND.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        // A font the app downloaded since (`fonts_generation` moves) is looked for again where it was not found.
        let generation = ibis_office_render::shape_view::fonts_generation();
        if m.0 != generation {
            m.0 = generation;
            m.1.retain(|_, found| found.is_some());
        }
        m.1.entry(file.to_string()).or_insert_with(|| locate(file)).clone()
    }

    /// The stand-in font's file as it is on the PC (its data, the index of the font in it, and where the file is).
    fn original(q: &CjkFontQuery) -> Option<(Arc<Vec<u8>>, u32, PathBuf)> {
        // The scenarios' PC with no CJK font draws none (`pretend_no_fonts`).
        if NO_FONTS.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let cands = candidates(q);
        let cand = pick(&cands, &|f| locate_cached(f).is_some())?;
        let path = locate_cached(cand.file)?;
        let mut m = DATA.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        let data = match m.get(&path) {
            Some(d) => d.clone(),
            None => {
                let d = Arc::new(std::fs::read(&path).ok()?);
                m.insert(path.clone(), d.clone());
                d
            }
        };
        Some((data, cand.index, path))
    }

    /// The font the interpreter draws with: the stand-in font as it is (its `cmap` format 14 has the kanji variants' glyphs), the vertical one for a vertical CMap.
    fn provide(q: &CjkFontQuery) -> Option<CjkFontFile> {
        let (data, index, path) = original(q)?;
        if q.vertical {
            let mut v = VERTICAL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
            if let Some(vertical) = v.entry((path.clone(), index)).or_insert_with(|| super::vertical_face(&data, index).map(Arc::new)) {
                return Some((vertical.clone(), 0));
            }
        }
        Some((data, index))
    }

    /// The scenarios' PC with none of the CJK fonts (`pretend_no_fonts`): the information bar is shown whatever fonts the PC running them has.
    static NO_FONTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// For the scenarios: the PC is taken to have none of the CJK fonts of `candidates` (`file_is_installed` says no and none stands in), or the fonts it
    /// has again.
    #[doc(hidden)]
    pub fn pretend_no_fonts(on: bool) {
        NO_FONTS.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// For the tests: the font file data (and the index of the font in it) the viewer draws a CID font of `q` with.
    #[doc(hidden)]
    pub fn provided(q: &CjkFontQuery) -> Option<CjkFontFile> {
        provide(q)
    }

    /// For the tests: the stand-in font's file as it is on the PC, without the `cmap` made for the interpreter (the oracle of the glyphs it draws).
    #[doc(hidden)]
    pub fn provided_original(q: &CjkFontQuery) -> Option<(Arc<Vec<u8>>, u32)> {
        original(q).map(|(data, index, _)| (data, index))
    }

    /// Whether the PC has the font file `file` (a file name in the list of `candidates`).
    pub fn file_is_installed(file: &str) -> bool {
        !NO_FONTS.load(std::sync::atomic::Ordering::Relaxed) && locate_cached(file).is_some()
    }

    /// Sets the function that finds the stand-in CJK font of `ibis-pdf` (the same every time: calling it again is harmless).
    pub fn install() {
        ibis_pdf::cjk_font::set_cjk_font_provider(Some(Arc::new(provide)));
    }
}

#[cfg(not(target_family = "wasm"))]
pub use desktop::{file_is_installed, install, pretend_no_fonts, provided, provided_original};

/// The browser version has no font files to read: the fonts it downloaded (BIZ UD, `set_web_fonts`) stand in for a Japanese font.
#[cfg(target_family = "wasm")]
mod web {
    use ibis_pdf::cjk_font::{CjkCollection, CjkFontFile, CjkFontQuery};
    use std::sync::{Arc, RwLock};

    static FONTS: RwLock<Option<(Arc<Vec<u8>>, Arc<Vec<u8>>)>> = RwLock::new(None);
    /// Their vertical fonts (`vertical_face`), made when a vertical font asks: mincho, gothic.
    static VERTICAL: RwLock<[Option<Option<Arc<Vec<u8>>>>; 2]> = RwLock::new([None, None]);

    /// The mincho and the gothic font file (BIZ UDMincho, BIZ UDGothic) the browser version got.
    pub fn set_web_fonts(mincho: Arc<Vec<u8>>, gothic: Arc<Vec<u8>>) {
        *FONTS.write().unwrap_or_else(|e| e.into_inner()) = Some((mincho, gothic));
        *VERTICAL.write().unwrap_or_else(|e| e.into_inner()) = [None, None];
    }

    pub fn web_fonts_ready() -> bool {
        FONTS.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    fn provide(q: &CjkFontQuery) -> Option<CjkFontFile> {
        if q.collection != CjkCollection::Japan1 {
            return None;
        }
        let fonts = FONTS.read().unwrap_or_else(|e| e.into_inner());
        let (mincho, gothic) = fonts.as_ref()?;
        let data = if q.serif { mincho.clone() } else { gothic.clone() };
        if q.vertical {
            let mut v = VERTICAL.write().unwrap_or_else(|e| e.into_inner());
            if let Some(vertical) = v[usize::from(!q.serif)].get_or_insert_with(|| super::vertical_face(&data, 0).map(Arc::new)) {
                return Some((vertical.clone(), 0));
            }
        }
        Some((data, 0))
    }

    pub fn install() {
        ibis_pdf::cjk_font::set_cjk_font_provider(Some(Arc::new(provide)));
    }
}

#[cfg(target_family = "wasm")]
pub use web::{install, set_web_fonts, web_fonts_ready};

#[cfg(target_family = "wasm")]
pub fn file_is_installed(_file: &str) -> bool {
    false
}

/// Whether the PDF draws a CJK CID font it does not embed and the PC has no font for it (the desktop app's files and the ones it downloaded; the browser
/// version fetches BIZ UD for itself and says nothing).
pub fn missing_font(bytes: &[u8]) -> bool {
    if cfg!(target_family = "wasm") {
        return false;
    }
    let Ok(container) = ibis_pdf::PdfContainer::from_bytes(bytes.to_vec()) else { return false };
    any_missing(&ibis_pdf::cjk_font::FontScan::of(&container).queries(), &file_is_installed)
}

/// Whether the PDF draws a Japanese CID font it does not embed (the browser version fetches BIZ UD for it before the page is drawn).
pub fn needs_japanese_font(bytes: &[u8]) -> bool {
    let Ok(container) = ibis_pdf::PdfContainer::from_bytes(bytes.to_vec()) else { return false };
    ibis_pdf::cjk_font::FontScan::of(&container).queries().iter().any(|q| q.collection == CjkCollection::Japan1)
}
