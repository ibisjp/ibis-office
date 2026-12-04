// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The stand-in font for a CJK CID font the PDF does not embed (#362).
//!
//! ISO 32000-1 9.7.4 / 9.6.2.2: a font that is not embedded is drawn with a font the viewer chooses, one that has the characters of the
//! font's character collection (Adobe-Japan1, GB1, CNS1, Korea1; 9.7.3 CIDSystemInfo). The crate reads no file and names no folder of
//! an OS (the browser version cannot read files): the app sets the function that finds the font (`set_cjk_font_provider`).
use std::sync::{Arc, RwLock};

use hayro_interpret::font::FallbackFontQuery;

/// A font file's bytes and the index of the font in it (a .ttc holds several).
pub type CjkFontFile = (Arc<dyn AsRef<[u8]> + Send + Sync>, u32);

/// The character collection of the CID font (its CIDSystemInfo `Ordering`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CjkCollection {
    Japan1,
    GB1,
    CNS1,
    Korea1,
}

/// What the PDF asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CjkFontQuery {
    pub collection: CjkCollection,
    /// A mincho / song / ming / batang (serif) face; else a gothic (sans) face.
    pub serif: bool,
    pub bold: bool,
    pub italic: bool,
    /// The font's name in the PDF (`BaseFont`).
    pub name: String,
}

/// Finds the font for a query; `None` when there is none.
pub type CjkFontProvider = Arc<dyn Fn(&CjkFontQuery) -> Option<CjkFontFile> + Send + Sync>;

static PROVIDER: RwLock<Option<CjkFontProvider>> = RwLock::new(None);

/// Sets (or, with `None`, clears) the function that finds the stand-in CJK font.
pub fn set_cjk_font_provider(provider: Option<CjkFontProvider>) {
    *PROVIDER.write().unwrap_or_else(|e| e.into_inner()) = provider;
}

pub(crate) fn provider() -> Option<CjkFontProvider> {
    PROVIDER.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether the name says mincho (serif) or gothic (sans): `Some(true)` serif, `Some(false)` sans, `None` it does not say. The name wins over
/// the FontDescriptor's Serif flag (the name is what the author chose; the flag is often left at its default).
pub fn name_style(name: &str) -> Option<bool> {
    let n = name.to_ascii_lowercase();
    const SERIF: [&str; 9] = ["ryumin", "mincho", "min-", "ming", "song", "serif", "batang", "myeongjo", "myungjo"];
    const SANS: [&str; 9] = ["gothic", "kakugo", "kaku", "hei", "sans", "gulim", "dotum", "kai-", "maru"];
    if SERIF.iter().any(|k| n.contains(k)) || n.starts_with("heiseimin") {
        Some(true)
    } else if SANS.iter().any(|k| n.contains(k)) {
        Some(false)
    } else {
        None
    }
}

/// The CJK query a fallback query is, or `None` when it is not a CJK collection.
pub(crate) fn classify(q: &FallbackFontQuery) -> Option<CjkFontQuery> {
    use hayro_interpret::hayro_cmap::CidFamily;
    let collection = match q.character_collection.as_ref()?.family {
        CidFamily::AdobeJapan1 => CjkCollection::Japan1,
        CidFamily::AdobeGB1 => CjkCollection::GB1,
        CidFamily::AdobeCNS1 => CjkCollection::CNS1,
        CidFamily::AdobeKorea1 => CjkCollection::Korea1,
        _ => return None,
    };
    let name = q.post_script_name.clone().or_else(|| q.font_name.clone()).unwrap_or_default();
    let serif = name_style(&name).unwrap_or(q.is_serif);
    Some(CjkFontQuery { collection, serif, bold: q.is_bold || q.font_weight >= 700, italic: q.is_italic, name })
}

/// What a CID font's descendant font (the CIDFont dictionary and its FontDescriptor) says about the font, which the query of the interpreter
/// lacks (it reads the FontDescriptor of the Type0 dictionary, where a CID font has none).
#[derive(Clone, Debug)]
pub(crate) struct Descendant {
    pub flags: u32,
    pub weight: u32,
    pub italic_angle: f32,
}

/// The PDF's CID fonts that carry no font file and name a CJK collection, found when asked (only a page that draws one asks), once.
pub struct FontScan {
    raw: Arc<Vec<u8>>,
    ids: Vec<u32>,
    found: std::sync::OnceLock<Vec<(CjkFontQuery, Descendant)>>,
}

const FLAG_SERIF: u32 = 1 << 1;
const FLAG_ITALIC: u32 = 1 << 6;
const FLAG_FORCE_BOLD: u32 = 1 << 18;

impl FontScan {
    pub fn of(container: &crate::PdfContainer) -> Arc<Self> {
        let ids = container.revisions().last().map(|r| r.entries.keys().copied().collect()).unwrap_or_default();
        Arc::new(Self { raw: Arc::new(container.raw_bytes().to_vec()), ids, found: std::sync::OnceLock::new() })
    }

    fn found(&self) -> &Vec<(CjkFontQuery, Descendant)> {
        self.found.get_or_init(|| scan(&self.raw, &self.ids))
    }

    /// The unembedded CJK fonts the PDF uses (what a viewer must have a stand-in font for).
    pub fn queries(&self) -> Vec<CjkFontQuery> {
        self.found().iter().map(|(q, _)| q.clone()).collect()
    }

    /// `query` completed with what the descendant font says (the Serif flag when the name does not say, ForceBold or a weight of 700 and over, Italic).
    pub(crate) fn complete(&self, mut query: CjkFontQuery) -> CjkFontQuery {
        let base = strip_subset(&query.name);
        if let Some((_, d)) = self.found().iter().find(|(q, _)| strip_subset(&q.name) == base && q.collection == query.collection) {
            if name_style(&query.name).is_none() {
                query.serif = d.flags & FLAG_SERIF != 0;
            }
            query.bold |= d.flags & FLAG_FORCE_BOLD != 0 || d.weight >= 700;
            query.italic |= d.flags & FLAG_ITALIC != 0 || d.italic_angle != 0.0;
        }
        query
    }
}

fn strip_subset(name: &str) -> &str {
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => name,
    }
}

fn scan(raw: &Arc<Vec<u8>>, ids: &[u32]) -> Vec<(CjkFontQuery, Descendant)> {
    use hayro_interpret::hayro_syntax::object::{Dict, Name, String as PdfString};
    let Ok(pdf) = hayro_interpret::hayro_syntax::Pdf::new(raw.clone()) else { return Vec::new() };
    let mut out = Vec::new();
    for &id in ids {
        let Some(dict) = pdf.xref().get::<Dict<'_>>(hayro_interpret::hayro_syntax::object::ObjectIdentifier::new(id as i32, 0)) else { continue };
        let (Some(base), Some(info), Some(desc)) = (dict.get::<Name<'_>>("BaseFont"), dict.get::<Dict<'_>>("CIDSystemInfo"), dict.get::<Dict<'_>>("FontDescriptor")) else { continue };
        if desc.contains_key("FontFile") || desc.contains_key("FontFile2") || desc.contains_key("FontFile3") {
            continue;
        }
        let collection = match info.get::<PdfString<'_>>("Ordering").map(|s| s.as_bytes().to_vec()).as_deref() {
            Some(b"Japan1") => CjkCollection::Japan1,
            Some(b"GB1") => CjkCollection::GB1,
            Some(b"CNS1") => CjkCollection::CNS1,
            Some(b"Korea1") => CjkCollection::Korea1,
            _ => continue,
        };
        let name = base.as_str().to_string();
        let flags = desc.get::<u32>("Flags").unwrap_or(0);
        let weight = desc.get::<u32>("FontWeight").unwrap_or(400);
        let italic_angle = desc.get::<f32>("ItalicAngle").unwrap_or(0.0);
        let serif = name_style(&name).unwrap_or(flags & FLAG_SERIF != 0);
        let bold = flags & FLAG_FORCE_BOLD != 0 || weight >= 700 || name.contains("Bold");
        let italic = flags & FLAG_ITALIC != 0 || italic_angle != 0.0;
        out.push((CjkFontQuery { collection, serif, bold, italic, name }, Descendant { flags, weight, italic_angle }));
    }
    out
}
