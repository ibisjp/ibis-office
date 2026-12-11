// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A kanji and its variation selector in a CJK CID font the PDF does not embed (#362).
//!
//! A PDF that does not embed a CJK CID font is drawn with a font of the PC, found by the Unicode of each CID: the interpreter reads it from the
//! Adobe-*-UCS2 map it carries. For a character Adobe's table keeps as a variant of another (Adobe-Japan1: 茨 葛 樋 辻 捗 ..., 225 of them in the
//! Shift_JIS range) that map gives two characters, the kanji and a variation selector (U+8F3B U+E0100). hayro-interpret 0.10 draws that CID with the
//! glyph the font has for the sequence (its `cmap` format 14; the kanji's own glyph where it has none): the variants need nothing of this crate.
//! The vertical font `ibis-office-pdf` makes again (`cjk_fallback::vertical_face`) keeps the sequences in a format 14 of its own, [`variant_sequences`].
//!
//! A selector in the text itself (UTF-16 `DB40 DD00` after a kanji, with a `UniJIS-UTF16-H` font) is in no Adobe UTF-16 CMap: the interpreter, finding no
//! CID for the four bytes, read them as four codes of one byte and drew four `.notdef`s. [`utf16_with_selectors`] gives the interpreter those CMaps with the
//! selectors as codes of the `.notdef` (ISO 32000-1 9.7.6.3: a code of the codespace with no CID is the `.notdef` character), and `interpret` draws nothing
//! for them: a variation selector has no glyph of its own (Unicode 16.0, 23.4: it is a default-ignorable character).

use hayro_interpret::hayro_cmap::{BfString, CMap, CMapName, CidFamily, load_embedded};
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Whether `c` is a variation selector (Unicode: Variation Selectors U+FE00..FE0F, the Supplement U+E0100..E01EF, the Mongolian U+180B..180D, 180F).
pub(crate) fn is_selector(c: char) -> bool {
    matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' | '\u{180b}'..='\u{180d}' | '\u{180f}')
}

/// The kanji and the first selector of a map's text for a CID, when the text is a character and selectors only.
fn sequence_in(text: &str) -> Option<(char, char)> {
    let mut chars = text.chars();
    let base = chars.next()?;
    let first = chars.next()?;
    (is_selector(first) && chars.all(is_selector)).then_some((base, first))
}

const MAPS: [CMapName<'static>; 4] = [CMapName::AdobeJapan1Ucs2, CMapName::AdobeGb1Ucs2, CMapName::AdobeCns1Ucs2, CMapName::AdobeKorea1Ucs2];

/// The sequences (a kanji and a variation selector) the Adobe-*-UCS2 maps have for a CID, in order.
pub fn variant_sequences() -> &'static [(char, char)] {
    static LIST: OnceLock<Vec<(char, char)>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut sequences: BTreeSet<(char, char)> = BTreeSet::new();
        for name in MAPS {
            let Some(data) = load_embedded(name) else { continue };
            let Some(map) = CMap::parse(data, load_embedded) else { continue };
            for cid in 0..=0xffff_u32 {
                if let Some(BfString::String(s)) = map.lookup_bf_string(cid) && let Some(sequence) = sequence_in(&s) {
                    sequences.insert(sequence);
                }
            }
        }
        sequences.into_iter().collect()
    })
}

/// The variation selector a code read with a UTF-16 CMap stands for: U+FE00..FE0F (two bytes) or U+E0100..E01EF (the surrogate pair DB40 DD00..DB40 DDEF).
pub(crate) fn selector_of_code(code: u32) -> Option<char> {
    match code {
        0xfe00..=0xfe0f => char::from_u32(code), // cluster-ok: decodes a code of a PDF's UTF-16 CMap to its selector; no boundary of a text cluster is decided here (ibis-pdf is below ibis-office-render's rich_text.rs)
        0xdb40_dd00..=0xdb40_ddef => char::from_u32(0xe0100 + (code - 0xdb40_dd00)), // cluster-ok: the same: the surrogate pair of the CMap's code, not a cluster boundary
        _ => None,
    }
}

/// The name a UTF-16 CMap of [`utf16_with_selectors`] uses for the CMap it is based on (`usecmap`): the resolver gives the interpreter's own for it.
pub(crate) const BASE_PREFIX: &[u8] = b"IbisBase-";

/// `name`'s CMap (one of Adobe's UTF-16 CMaps) with the variation selectors as codes of the `.notdef` (CID 0): the CMap of `default` under it (`usecmap`,
/// named [`BASE_PREFIX`] and the name), its character collection and writing mode. `None` for any other name. Made once per name.
pub(crate) fn utf16_with_selectors(name: CMapName<'_>, default: &(dyn Fn(CMapName<'_>) -> Option<&'static [u8]> + Send + Sync)) -> Option<&'static [u8]> {
    const NAMES: [(CMapName<'static>, &str, &str); 8] = [
        (CMapName::UniJisUtf16H, "UniJIS-UTF16-H", "Japan1"),
        (CMapName::UniJisUtf16V, "UniJIS-UTF16-V", "Japan1"),
        (CMapName::UniGbUtf16H, "UniGB-UTF16-H", "GB1"),
        (CMapName::UniGbUtf16V, "UniGB-UTF16-V", "GB1"),
        (CMapName::UniCnsUtf16H, "UniCNS-UTF16-H", "CNS1"),
        (CMapName::UniCnsUtf16V, "UniCNS-UTF16-V", "CNS1"),
        (CMapName::UniKsUtf16H, "UniKS-UTF16-H", "Korea1"),
        (CMapName::UniKsUtf16V, "UniKS-UTF16-V", "Korea1"),
    ];
    static MADE: [OnceLock<Option<Vec<u8>>>; 8] = [const { OnceLock::new() }; 8];
    let slot = NAMES.iter().position(|(n, ..)| *n == name)?;
    let (_, text_name, ordering) = NAMES[slot];
    MADE[slot]
        .get_or_init(|| {
            let base = CMap::parse(default(name)?, |n| default(n))?;
            let supplement = base.metadata().character_collection.as_ref().map_or(0, |c| c.supplement);
            let vertical = text_name.ends_with("-V");
            debug_assert!(base.metadata().character_collection.as_ref().is_none_or(|c| c.family == CidFamily::from_registry_ordering(b"Adobe", ordering.as_bytes())));
            Some(selector_cmap(text_name, ordering, supplement, vertical).into_bytes())
        })
        .as_deref()
}

/// The text of the CMap of [`utf16_with_selectors`].
fn selector_cmap(name: &str, ordering: &str, supplement: i32, vertical: bool) -> String {
    let base = String::from_utf8_lossy(BASE_PREFIX).into_owned() + name;
    format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo 3 dict dup begin\n  /Registry (Adobe) def\n  /Ordering ({ordering}) def\n  /Supplement {supplement} def\nend def\n\
         /CMapName /{name} def\n/CMapType 1 def\n/WMode {} def\n/{base} usecmap\n2 beginnotdefrange\n<FE00> <FE0F> 0\n<DB40DD00> <DB40DDEF> 0\nendnotdefrange\nendcmap\n\
         CMapName currentdict /CMap defineresource pop\nend\nend\n",
        u8::from(vertical)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sequences_are_listed_once_each() {
        let list = variant_sequences();
        assert!(list.len() >= 225, "the Adobe-Japan1 map alone has 225 in the Shift_JIS range: {}", list.len());
        assert!(list.iter().all(|(_, s)| is_selector(*s)));
        assert!(list.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_utf16_cmaps_read_a_selector_as_one_code_of_the_notdef() {
        let default = |n: CMapName<'_>| match n {
            CMapName::Custom(b) if b.starts_with(BASE_PREFIX) => load_embedded(CMapName::from_bytes(&b[BASE_PREFIX.len()..])),
            other => load_embedded(other),
        };
        for name in [CMapName::UniJisUtf16H, CMapName::UniJisUtf16V, CMapName::UniGbUtf16H, CMapName::UniKsUtf16V] {
            let data = utf16_with_selectors(name, &default).expect("made");
            let map = CMap::parse(data, default).expect("parses");
            let base = CMap::parse(load_embedded(name).unwrap(), load_embedded).unwrap();
            let vertical = |m: &CMap| m.metadata().writing_mode == Some(hayro_interpret::hayro_cmap::WritingMode::Vertical);
            assert_eq!(vertical(&map), vertical(&base), "{name:?}: the writing mode");
            assert_eq!(map.metadata().character_collection, base.metadata().character_collection, "{name:?}: the collection");
            assert_eq!(map.lookup_cid_code(0xdb40_dd00, 4), Some(0), "{name:?}: U+E0100 is one code");
            assert_eq!(map.lookup_cid_code(0xdb40_ddef, 4), Some(0));
            assert_eq!(map.lookup_cid_code(0x8fbb, 2), base.lookup_cid_code(0x8fbb, 2), "{name:?}: a kanji is the base's CID");
        }
        assert_eq!(utf16_with_selectors(CMapName::N90msRksjH, &default), None);
        assert_eq!(selector_of_code(0xdb40_dd00), Some('\u{e0100}'));
        assert_eq!(selector_of_code(0xfe0f), Some('\u{fe0f}')); // cluster-ok: a test of the CMap code above
        assert_eq!(selector_of_code(0x8fbb), None);
    }
}

/// For the tests (the design `tasks/doc/test-design/issue-362-vs.md`, 3): the kanji whose CID, in `90ms-RKSJ-H` (a Shift_JIS code of two bytes), has a kanji and a variation
/// selector in `Adobe-Japan1-UCS2`: (the Shift_JIS code, the CID, the kanji, the selector), by code (a CID with two codes, as the NEC and IBM extension rows have, is listed once for each).
#[doc(hidden)]
pub fn shift_jis_variants() -> Vec<(u16, u32, char, char)> {
    let (Some(rksj), Some(ucs2)) = (load_embedded(CMapName::N90msRksjH), load_embedded(CMapName::AdobeJapan1Ucs2)) else { return Vec::new() };
    let (Some(rksj), Some(ucs2)) = (CMap::parse(rksj, load_embedded), CMap::parse(ucs2, load_embedded)) else { return Vec::new() };
    let mut out: Vec<(u16, u32, char, char)> = Vec::new();
    for first in (0x81..=0x9fu16).chain(0xe0..=0xfc) {
        for second in (0x40..=0x7eu16).chain(0x80..=0xfc) {
            let code = first << 8 | second;
            let Some(cid) = rksj.lookup_cid_code(u32::from(code), 2) else { continue };
            if let Some(BfString::String(s)) = ucs2.lookup_bf_string(cid) && let Some((base, selector)) = sequence_in(&s) {
                out.push((code, cid, base, selector));
            }
        }
    }
    out
}

/// For the tests: the kanji and the selector the CID of `c` in `UniJIS-UTF16-H` has in `Adobe-Japan1-UCS2` (`None` when the CID has one character).
#[doc(hidden)]
pub fn utf16_cid_sequence(c: char) -> Option<(char, char)> {
    let utf16 = CMap::parse(load_embedded(CMapName::UniJisUtf16H)?, load_embedded)?;
    let ucs2 = CMap::parse(load_embedded(CMapName::AdobeJapan1Ucs2)?, load_embedded)?;
    let mut units = [0u16; 2];
    let encoded = c.encode_utf16(&mut units);
    let (code, len) = if encoded.len() == 1 { (u32::from(encoded[0]), 2) } else { (u32::from(encoded[0]) << 16 | u32::from(encoded[1]), 4) };
    let cid = utf16.lookup_cid_code(code, len)?;
    match ucs2.lookup_bf_string(cid)? {
        BfString::String(s) => sequence_in(&s),
        BfString::Char(_) => None,
    }
}
