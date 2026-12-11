// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #385: a bullet of a symbol typeface (Symbol, Wingdings, Wingdings 2, Wingdings 3) is drawn in that typeface only where the
//! typeface has the glyph: a symbol font maps its glyphs at U+F000 and the code (the (3,0) table of its cmap), and macOS's Symbol.ttf has
//! no such table (its U+F0B7 is .notdef). Elsewhere the character that stands in for the glyph is drawn (`symbol_font::stand_in`: • for
//! U+F0B7). The one question every bullet asks (documents, shapes of a document, sheet and slide; their widths and their drawing).

/// What a bullet of a symbol typeface is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolBullet {
    /// The typeface's own glyph: this character (U+F000 and the code) in the typeface.
    Own(char),
    /// The character that stands in for it, in the paragraph's typeface.
    StandIn(char),
}

/// The bullet of the typeface `face` and its glyph `code` (a code, or U+F000 and it): its own glyph where `has_glyph(face, U+F000 + code)`
/// says the typeface here has it, else the character that stands in for it (• where the tables have none).
pub fn symbol_bullet(face: &str, code: char, has_glyph: impl Fn(&str, char) -> bool) -> SymbolBullet {
    let own = if (code as u32) < 0x100 { char::from_u32(0xF000 + code as u32).unwrap_or(code) } else { code };
    if has_glyph(face, own) { SymbolBullet::Own(own) } else { SymbolBullet::StandIn(ibis_formats::symbol_font::stand_in(face, own).unwrap_or('•')) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T1: the typeface's glyph only where it has it; with the typeface but not the glyph (macOS's Symbol), or without the typeface, the
    /// character that stands in for it.
    #[test]
    fn issue385_t1_symbol_glyph_is_used_only_where_the_typeface_has_it() {
        let has = |_: &str, _: char| true;
        let installed_without_glyphs = |_: &str, _: char| false;
        for (face, code, stand_in) in [("Symbol", '\u{f0b7}', '•'), ("Wingdings", '\u{f0a7}', '▪'), ("Wingdings", '\u{a7}', '▪'), ("Wingdings 2", '\u{f097}', '\u{25aa}'), ("Wingdings 3", '\u{f075}', '\u{25bc}')] {
            let own = char::from_u32(0xF000 | (code as u32 & 0xFF)).unwrap();
            assert_eq!(symbol_bullet(face, code, has), SymbolBullet::Own(own), "{face} U+{:X} where it has the glyph", code as u32);
            let want = ibis_formats::symbol_font::stand_in(face, code).unwrap_or('•');
            assert_eq!(symbol_bullet(face, code, installed_without_glyphs), SymbolBullet::StandIn(want), "{face} U+{:X} without the glyph", code as u32);
            if face == "Symbol" || face == "Wingdings" {
                assert_eq!(want, stand_in, "{face} U+{:X}", code as u32);
            }
        }
        // The question is asked of the glyph of the typeface, not of the code: Symbol has U+F0B7, not U+00B7.
        let only_f0b7 = |f: &str, c: char| f == "Symbol" && c == '\u{f0b7}';
        assert_eq!(symbol_bullet("Symbol", '\u{b7}', only_f0b7), SymbolBullet::Own('\u{f0b7}'));
    }
}
