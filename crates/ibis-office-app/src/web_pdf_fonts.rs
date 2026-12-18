// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Fonts and Canvas raster XObjects for the text the browser drew itself (K0037 / K0155, the browser version's PDF).
//!
//! Resolution order for browser-drawn glyphs without a native font file:
//! 1. Color emoji (`glyph.color == true`): marked directly for high-DPI Canvas Image XObject embedding (`K0155` §3 ②).
//! 2. Viewer's local font file matching the requested family (`queryLocalFonts`, Chrome only when allowed).
//! 3. Fonts already held by the text system (`PdfWriter::held_fonts`: IBM Plex Sans, Carlito, Noto scripts, Setup fonts; K0154).
//! 4. On-demand OFL-1.1 downloads from `font-list.txt` (cached in IndexedDB, skipped with zero network calls when `fontDownload` is off):
//!    BIZ UDGothic / BIZ UDMincho, Noto Sans/Serif CJK KR (Hangul), Noto Sans/Serif CJK SC (Simplified Chinese),
//!    Noto Sans/Serif CJK TC, and optional Noto Sans Symbols 2 (`K0155` §3 ①②).
//! 5. When `fontDownload` is enabled, any remaining unresolved Dingbats/symbols (`U+2190..=2BFF` etc.) are marked for high-DPI Canvas
//!    Image XObject fallback (`K0155` §3 ②). When `fontDownload` is off (complete offline, `K0155` §3 ③), unresolved CJK/Dingbats remain
//!    unsubstituted so `PdfWriter::missing_glyphs` accurately warns the user (`K55-U3`).

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{FontId, GlyphId};

use crate::pdf_vector::PdfWriter;

/// Fonts given to the writer have ids of their own, apart from the text system's (which has a bit set for the browser's drawn ones).
const GIVEN_FONT_BIT: usize = 1 << (usize::BITS - 2);

/// A font file whose characters are looked up.
struct Face {
    data: Arc<Vec<u8>>,
    index: u32,
    variations: Vec<([u8; 4], f32)>,
    id: FontId,
}

/// Weight variation coordinate for a variable font loaded from local files when its `fvar` declares `wght` (K0192 R11).
fn variable_weight_for(data: &[u8], index: u32, weight: u32) -> Vec<([u8; 4], f32)> {
    use skrifa::MetadataProvider as _;
    let Ok(font) = skrifa::FontRef::from_index(data, index) else { return Vec::new() };
    let Some(axis) = font.axes().get_by_tag(skrifa::Tag::new(b"wght")) else { return Vec::new() };
    let clamped = (weight as f32).clamp(axis.min_value(), axis.max_value());
    vec![(*b"wght", clamped)]
}

impl Face {
    /// The glyph for `c`, if the font has it.
    fn glyph(&self, c: char) -> Option<u16> {
        use skrifa::MetadataProvider as _;
        let font = skrifa::FontRef::from_index(&self.data, self.index).ok()?;
        let glyph = font.charmap().map(c)?.to_u32();
        (glyph != 0 && glyph <= u16::MAX as u32).then_some(glyph as u16)
    }
}

/// What the browser was asked to draw: the families, first to last, the weight and style.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Request {
    families: Vec<String>,
    weight: u32,
    italic: bool,
}

/// Give `writer` a font (or Canvas raster XObject mark for color emoji / online Dingbats) for each glyph the browser drew.
pub(crate) async fn give_fonts(writer: &mut PdfWriter) {
    let drawn = writer.drawn_glyphs();
    if drawn.is_empty() {
        return;
    }
    // Separate color emoji (always embedded as high-DPI Canvas Image XObjects) from text/symbol glyphs.
    let mut needed: HashMap<Request, BTreeSet<char>> = HashMap::new();
    let mut of_glyph: HashMap<(FontId, GlyphId), (Request, char)> = HashMap::new();
    for (font_id, glyph_id, glyph) in drawn {
        if glyph.color {
            writer.mark_raster_glyph(font_id, glyph_id);
            continue;
        }
        let Some(c) = glyph.text.chars().next() else { continue };
        let request = Request { families: glyph.families, weight: glyph.weight.round() as u32, italic: glyph.italic };
        needed.entry(request.clone()).or_default().insert(c);
        of_glyph.insert((font_id, glyph_id), (request, c));
    }
    if needed.is_empty() {
        return;
    }
    // The faces of each request, in the order of its families, as many as its characters need. A face is loaded once.
    let mut loaded: HashMap<(String, u32, bool), Option<Rc<Face>>> = HashMap::new();
    let mut next_id = 0usize;
    let mut faces_of: HashMap<Request, Vec<Rc<Face>>> = HashMap::new();
    let mut fallback: HashMap<&'static str, Option<Rc<Face>>> = HashMap::new();
    // The faces the text system holds, by weight and italic, and every one given to the writer (a file given once).
    let mut held: HashMap<(u32, bool), Vec<Rc<Face>>> = HashMap::new();
    let mut given: Vec<Rc<Face>> = Vec::new();
    for (request, characters) in &needed {
        let mut uncovered = characters.clone();
        let mut faces = Vec::new();

        // 1. Viewer's own local fonts matching requested families (`queryLocalFonts`, Chrome when permitted).
        for family in &request.families {
            if uncovered.is_empty() {
                break;
            }
            let key = (family.to_lowercase(), request.weight, request.italic);
            if !loaded.contains_key(&key) {
                let face = load_face(family, request.weight, request.italic).await.map(|(data, index)| {
                    let id = FontId(GIVEN_FONT_BIT | next_id);
                    next_id += 1;
                    let variations = variable_weight_for(&data, index, request.weight);
                    writer.give_font_with_variations(id, data.clone(), index, variations.clone());
                    Rc::new(Face { data, index, variations, id })
                });
                loaded.insert(key.clone(), face);
            }
            if let Some(Some(face)) = loaded.get(&key) {
                let covered: Vec<char> = uncovered.iter().copied().filter(|c| face.glyph(*c).is_some()).collect();
                if !covered.is_empty() {
                    for c in covered {
                        uncovered.remove(&c);
                    }
                    faces.push(face.clone());
                }
            }
        }

        // 2. On-demand OFL-1.1 CJK/symbol downloads (BIZ UD -> Noto CJK KR -> Noto CJK SC -> Noto CJK TC -> Noto Sans Symbols 2).
        // Checked before `held_fonts` so serif requests (e.g. Mincho DOCX) get serif CJK even if a gothic font was cached earlier,
        // while non-CJK scripts (Latin/Arabic/Devanagari/Thai/Hebrew) produce an empty chain and go straight to `held_fonts`.
        if uncovered.iter().any(|c| !c.is_ascii()) {
            let candidates = ibis_office_shell::font_setup::pdf_fallback_chain_for(&request.families, &uncovered);
            for (id, file) in candidates {
                if uncovered.is_empty() {
                    break;
                }
                if let Some(face) = fallback_face_by_id(id, file, &mut fallback, &mut next_id, writer).await {
                    let before = uncovered.len();
                    uncovered.retain(|c| face.glyph(*c).is_none());
                    if uncovered.len() < before {
                        faces.push(face);
                    }
                }
            }
        }

        // 3. Fonts already held by the text system (IBM Plex Sans, Carlito, Noto scripts, Setup fonts; K0154).
        if !uncovered.is_empty() {
            let key = (request.weight, request.italic);
            if !held.contains_key(&key) {
                let found = writer.held_fonts(request.weight, request.italic);
                let held_faces: Vec<Rc<Face>> = found
                    .into_iter()
                    .map(|(data, index, variations)| {
                        let known = given
                            .iter()
                            .find(|f: &&Rc<Face>| Arc::ptr_eq(&f.data, &data) && f.index == index && f.variations == variations)
                            .cloned();
                        known.unwrap_or_else(|| {
                            let id = FontId(GIVEN_FONT_BIT | next_id);
                            next_id += 1;
                            writer.give_font_with_variations(id, data.clone(), index, variations.clone());
                            let face = Rc::new(Face { data, index, variations, id });
                            given.push(face.clone());
                            face
                        })
                    })
                    .collect();
                held.insert(key, held_faces);
            }
            for face in &held[&key] {
                if uncovered.is_empty() {
                    break;
                }
                let before = uncovered.len();
                uncovered.retain(|c| face.glyph(*c).is_none());
                if uncovered.len() < before {
                    faces.push(face.clone());
                }
            }
        }

        faces_of.insert(request.clone(), faces);
    }

    writer.substitute_drawn(&mut |font_id, glyph_id| {
        let (request, c) = of_glyph.get(&(font_id, glyph_id))?;
        faces_of.get(request)?.iter().find_map(|face| face.glyph(*c).map(|glyph| (face.id, GlyphId(glyph as u32))))
    });

    // 4. Online fallback for unresolved Dingbats / symbols (K0155 §3 ②): embed via Canvas Image XObject.
    // Offline (`fontDownload == false`, K0155 §3 ③) leaves them unsubstituted so `missing_glyphs` warns the user (K55-U3).
    if ibis_office_shell::web::pdf_font_download_enabled() {
        for (&(font_id, glyph_id), (request, c)) in &of_glyph {
            if !ibis_office_shell::font_setup::is_pdf_symbol_or_dingbat(*c) {
                continue;
            }
            let covered = faces_of.get(request).is_some_and(|fs| fs.iter().any(|f| f.glyph(*c).is_some()));
            if !covered {
                writer.mark_raster_glyph(font_id, glyph_id);
            }
        }
    }
}

/// Fetch or reuse a named OFL fallback font (`id`, `file`) once per PDF export.
async fn fallback_face_by_id(
    id: &'static str,
    file: &'static str,
    fallback: &mut HashMap<&'static str, Option<Rc<Face>>>,
    next_id: &mut usize,
    writer: &mut PdfWriter,
) -> Option<Rc<Face>> {
    if let Some(known) = fallback.get(id) {
        return known.clone();
    }
    let face = match ibis_office_shell::web::pdf_font_by_id(id, file).await {
        Some((_, bytes)) => {
            let data = Arc::new(bytes);
            let font_id = FontId(GIVEN_FONT_BIT | *next_id);
            *next_id += 1;
            writer.give_font(font_id, data.clone(), 0);
            Some(Rc::new(Face { data, index: 0, variations: Vec::new(), id: font_id }))
        }
        None => None,
    };
    fallback.insert(id, face.clone());
    face
}

/// The viewer's font file for `family` at `weight` and `italic`, and the face's index in it (a collection holds several).
async fn load_face(family: &str, weight: u32, italic: bool) -> Option<(Arc<Vec<u8>>, u32)> {
    let (bytes, postscript_name) = ibis_office_shell::web::local_font_face(family, weight as f32, italic).await?;
    let index = collection_index(&bytes, &postscript_name);
    Some((Arc::new(bytes), index))
}

/// The index of the face called `postscript_name` in a font collection (0 for a file that is not one, or when no face has the name).
fn collection_index(data: &[u8], postscript_name: &str) -> u32 {
    let Ok(skrifa::raw::FileRef::Collection(collection)) = skrifa::raw::FileRef::new(data) else { return 0 };
    (0..collection.len()).find(|&i| crate::pdf_vector::font_name(data, i) == postscript_name).unwrap_or(0)
}
