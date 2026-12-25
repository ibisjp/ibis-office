// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Unicode character that shows what a glyph of a symbol typeface (`Symbol`, `Wingdings`, `Wingdings 2`, `Wingdings 3`) shows.
//!
//! A bullet or a character in these typefaces is written as a code (0x20..=0xFF), or as U+F000 plus the code (the private use area, where
//! Word and PowerPoint write it). Where the typeface is not installed (and where it is, for the room measure of a bullet), the character
//! below stands in for the glyph. The data are files, not code: `data/adobe-symbol.txt` (Adobe's Symbol encoding, Unicode, Inc.) and
//! `data/symbol-fonts.tsv` (the Wingdings typefaces).

use std::collections::HashMap;
use std::sync::OnceLock;

const ADOBE_SYMBOL: &str = include_str!("../data/adobe-symbol.txt");
const WINGDINGS: &str = include_str!("../data/symbol-fonts.tsv");

type Table = HashMap<(u8, u8), char>;

/// The number of a typeface this module knows.
fn font_id(font: &str) -> Option<u8> {
    match font {
        "Symbol" => Some(0),
        "Wingdings" => Some(1),
        "Wingdings 2" => Some(2),
        "Wingdings 3" => Some(3),
        _ => None,
    }
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut out = Table::new();
        // Adobe's file: `Unicode<TAB>code<TAB># name`. The first character of a code stands (U+00A0 follows U+0020 for 0x20); the
        // private use ones (Adobe's corporate use area) are no characters.
        for line in ADOBE_SYMBOL.lines().filter(|l| !l.starts_with('#')) {
            let mut cols = line.split('\t');
            let (Some(u), Some(code)) = (cols.next(), cols.next()) else { continue };
            let (Ok(u), Ok(code)) = (u32::from_str_radix(u.trim(), 16), u8::from_str_radix(code.trim(), 16)) else { continue };
            if let Some(c) = char::from_u32(u).filter(|_| !(0xe000..=0xf8ff).contains(&u)) {
                out.entry((0, code)).or_insert(c);
            }
        }
        for line in WINGDINGS.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut cols = line.split('\t');
            let (Some(font), Some(code), Some(u)) = (cols.next(), cols.next(), cols.next()) else { continue };
            let (Some(font), Ok(code), Some(c)) = (font_id(font), u8::from_str_radix(code, 16), u32::from_str_radix(u, 16).ok().and_then(char::from_u32)) else { continue };
            out.insert((font, code), c);
        }
        out
    })
}

/// Reverse table: Unicode stand-in character -> original symbol-font byte code `(0x20..=0xFF)`.
/// For `Symbol`, every Unicode alias in Adobe's table (e.g. both `µ` U+00B5 and `μ` U+03BC -> `0x6D`) is indexed.
/// For `Wingdings` / `Wingdings 2` / `Wingdings 3`, the first code in `symbol-fonts.tsv` for each Unicode character stands.
fn reverse_table() -> &'static HashMap<(u8, char), u8> {
    static REVERSE: OnceLock<HashMap<(u8, char), u8>> = OnceLock::new();
    REVERSE.get_or_init(|| {
        let mut out = HashMap::new();
        for line in ADOBE_SYMBOL.lines().filter(|l| !l.starts_with('#')) {
            let mut cols = line.split('\t');
            let (Some(u), Some(code)) = (cols.next(), cols.next()) else { continue };
            let (Ok(u), Ok(code)) = (u32::from_str_radix(u.trim(), 16), u8::from_str_radix(code.trim(), 16)) else { continue };
            if let Some(c) = char::from_u32(u).filter(|_| !(0xe000..=0xf8ff).contains(&u)) {
                out.entry((0, c)).or_insert(code);
            }
        }
        for line in WINGDINGS.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut cols = line.split('\t');
            let (Some(font), Some(code), Some(u)) = (cols.next(), cols.next(), cols.next()) else { continue };
            let (Some(font), Ok(code), Some(c)) = (font_id(font), u8::from_str_radix(code, 16), u32::from_str_radix(u, 16).ok().and_then(char::from_u32)) else { continue };
            out.entry((font, c)).or_insert(code);
        }
        out
    })
}

/// The symbol-font byte code (`0x20..=0xFF`) that stands behind the Unicode character `c` in `font`, if any.
pub fn code_for(font: &str, c: char) -> Option<u8> {
    reverse_table().get(&(font_id(font)?, c)).copied()
}
/// The other characters of Adobe's table for the glyph `c` stands for in Symbol (the same code: µ U+00B5 and μ U+03BC are 0x6D, Ω U+2126 and U+03A9 are 0x57,
/// ∆ U+2206 and Δ U+0394 are 0x44, U+00A0 and the space are 0x20), in the table's order; none for another typeface or a character of no code.
pub fn alternates(font: &str, c: char) -> Vec<char> {
    static CODES: OnceLock<HashMap<char, Vec<char>>> = OnceLock::new();
    if font_id(font) != Some(0) {
        return Vec::new();
    }
    let codes = CODES.get_or_init(|| {
        let mut by_code: HashMap<u8, Vec<char>> = HashMap::new();
        for line in ADOBE_SYMBOL.lines().filter(|l| !l.starts_with('#')) {
            let mut cols = line.split('\t');
            let (Some(u), Some(code)) = (cols.next(), cols.next()) else { continue };
            let (Ok(u), Ok(code)) = (u32::from_str_radix(u.trim(), 16), u8::from_str_radix(code.trim(), 16)) else { continue };
            if let Some(c) = char::from_u32(u).filter(|_| !(0xe000..=0xf8ff).contains(&u)) {
                by_code.entry(code).or_default().push(c);
            }
        }
        let mut out: HashMap<char, Vec<char>> = HashMap::new();
        for chars in by_code.values().filter(|chars| chars.len() > 1) {
            for &c in chars {
                out.insert(c, chars.iter().copied().filter(|&o| o != c).collect());
            }
        }
        out
    });
    codes.get(&c).cloned().unwrap_or_default()
}

/// The character `c` of a run in a known symbol typeface (`Symbol`, `Wingdings`, `Wingdings 2`, `Wingdings 3`) is drawn as,
/// given `has` reporting whether the installed font file has a glyph for a code point (#400):
/// - Whitespace is kept as-is (a no-break space U+00A0 stays non-breaking and draws nothing).
/// - Where the installed font has a Microsoft `(3,0)` symbol cmap glyph at `U+F000 | code` for `c` (Windows `symbol.ttf`,
///   `wingding.ttf`, `WINGDNG2.TTF`, `WINGDNG3.TTF`), draw `U+F000 | code` directly. This check runs before `has(c)` because
///   Windows DirectWrite maps `0x0020..=0x00FF` directly to `0xF020..=0xF0FF` (which would turn Symbol `µ` U+00B5 into `0xF0B5` `∝`
///   instead of `0xF06D` `μ`, `×` U+00D7 into `⋅`, `÷` U+00F7 into `⎟`, `¬` U+00AC into `←`).
/// - Otherwise (e.g. macOS's Unicode `Symbol.ttf` which has no `(3,0)` cmap), keep `c` when `has(c)` is true, else use the first
///   non-whitespace character in [`alternates`] that `has` accepts (e.g. `µ` U+00B5 -> `μ` U+03BC on macOS).
pub fn drawn_as(font: &str, c: char, has: impl Fn(char) -> bool) -> char {
    if c.is_whitespace() {
        return c;
    }
    if let Some(code) = code_for(font, c)
        && let Some(pua) = char::from_u32(0xF000 | u32::from(code))
        && has(pua)
    {
        return pua;
    }
    if has(c) {
        return c;
    }
    alternates(font, c).into_iter().find(|&a| !a.is_whitespace() && has(a)).unwrap_or(c)
}

/// Whether `font` is one of the typefaces this module knows.
pub fn is_known(font: &str) -> bool {
    font_id(font).is_some()
}

/// The code of the typeface `c` is: itself (0x20..=0xFF) or U+F000 plus the code.
pub fn code_of(c: char) -> Option<u8> {
    let u = c as u32;
    match u {
        0x20..=0xff => Some(u as u8),
        0xf020..=0xf0ff => Some((u - 0xf000) as u8),
        _ => None,
    }
}

/// Whether Unicode draws `c` as a colour emoji unless it has the text presentation selector (U+FE0E) after it (`Emoji_Presentation` in
/// emoji-data.txt): of the stand-ins of the tables, the hourglass and the signs of the zodiac. A glyph of these typefaces is a plain
/// black shape.
pub fn emoji_by_default(c: char) -> bool {
    matches!(c as u32, 0x231B | 0x2648..=0x2653)
}

/// The Unicode character that stands in for the glyph `c` (a code or U+F000 plus it) of `font`, if there is one.
pub fn stand_in(font: &str, c: char) -> Option<char> {
    let code = code_of(c)?;
    table().get(&(font_id(font)?, code)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #400: the characters of one glyph of Symbol in Adobe's table.
    #[test]
    fn the_characters_of_one_symbol_glyph() {
        assert_eq!(alternates("Symbol", '\u{b5}'), ['\u{3bc}']);
        assert_eq!(alternates("Symbol", '\u{3bc}'), ['\u{b5}']);
        assert_eq!(alternates("Symbol", '\u{2126}'), ['\u{3a9}']);
        assert_eq!(alternates("Symbol", '\u{2206}'), ['\u{394}']);
        assert_eq!(alternates("Symbol", '\u{a0}'), [' ']);
        assert!(alternates("Symbol", 'α').is_empty());
        assert!(alternates("Wingdings", '\u{b5}').is_empty());
    }

    /// #400 Wave 6a: `drawn_as` maps Unicode stand-ins to `(3,0)` `U+F000 | code` on Windows symbol fonts
    /// (preventing Symbol `µ` U+00B5 -> `0xF0B5` `∝` and Wingdings `.notdef` tofu), while preserving macOS's
    /// Unicode `Symbol.ttf` (`µ` -> `μ`) and uninstalled fallback behaviour.
    #[test]
    fn a_symbol_character_is_drawn_as_the_one_the_face_has() {
        // Windows (3,0) symbol cmap: has U+F020..=U+F0FF and DirectWrite also reports 0x0020..=0x00FF as present!
        let win_30 = |c: char| matches!(c as u32, 0x0020..=0x00ff | 0xf020..=0xf0ff);
        // Symbol 0x6D (`µ` / `μ`), 0x74 (`τ`), 0x62 (`β`), 0xB4 (`×`), 0xB8 (`÷`), 0xD8 (`¬`), 0xB7 (`•`).
        assert_eq!(drawn_as("Symbol", '\u{b5}', win_30), '\u{f06d}');
        assert_eq!(drawn_as("Symbol", '\u{3bc}', win_30), '\u{f06d}');
        assert_eq!(drawn_as("Symbol", '\u{3c4}', win_30), '\u{f074}');
        assert_eq!(drawn_as("Symbol", '\u{3b2}', win_30), '\u{f062}');
        assert_eq!(drawn_as("Symbol", '\u{d7}', win_30), '\u{f0b4}');
        assert_eq!(drawn_as("Symbol", '\u{f7}', win_30), '\u{f0b8}');
        assert_eq!(drawn_as("Symbol", '\u{ac}', win_30), '\u{f0d8}');
        assert_eq!(drawn_as("Symbol", '\u{2022}', win_30), '\u{f0b7}');
        // Plain ASCII code in Symbol / Wingdings stays itself (not overridden to wrong code).
        assert_eq!(drawn_as("Symbol", 'm', win_30), 'm');
        assert_eq!(drawn_as("Wingdings", 'J', win_30), 'J');
        // Existing PUA code (list bullet) stays itself.
        assert_eq!(drawn_as("Symbol", '\u{f0b7}', win_30), '\u{f0b7}');
        // Wingdings & Wingdings 2 & Wingdings 3 stand-ins map back to their (3,0) glyphs.
        assert_eq!(drawn_as("Wingdings", '\u{25fb}', win_30), '\u{f0a8}');
        assert_eq!(drawn_as("Wingdings", '\u{2751}', win_30), '\u{f071}');
        assert_eq!(drawn_as("Wingdings", '\u{25a1}', win_30), '\u{f06f}');
        assert_eq!(drawn_as("Wingdings", '\u{2713}', win_30), '\u{f0fc}');
        assert_eq!(drawn_as("Wingdings", '\u{263a}', win_30), '\u{f04a}');
        assert_eq!(drawn_as("Wingdings", '\u{2192}', win_30), '\u{f0e0}');
        assert_eq!(drawn_as("Wingdings 2", '\u{2611}', win_30), '\u{f052}');
        assert_eq!(drawn_as("Wingdings 2", '\u{2713}', win_30), '\u{f050}');
        assert_eq!(drawn_as("Wingdings 2", '\u{2715}', win_30), '\u{f0cd}');
        assert_eq!(drawn_as("Wingdings 3", '\u{25b6}', win_30), '\u{f075}');
        // macOS's Unicode Symbol.ttf: no (3,0) PUA cmap, has μ (U+03BC) and not µ (U+00B5).
        let mac = |c: char| !(0xf000..=0xf0ff).contains(&(c as u32)) && c != '\u{b5}' && c != '\u{a0}';
        assert_eq!(drawn_as("Symbol", '\u{b5}', mac), '\u{3bc}');
        assert_eq!(drawn_as("Symbol", '\u{3bc}', mac), '\u{3bc}');
        // A no-break space stays one, a character the face and the table lack stays itself.
        assert_eq!(drawn_as("Symbol", '\u{a0}', win_30), '\u{a0}');
        assert_eq!(drawn_as("Symbol", '\u{a0}', mac), '\u{a0}');
        assert_eq!(drawn_as("Symbol", '\u{2603}', |_| false), '\u{2603}');
        assert_eq!(drawn_as("Wingdings", '\u{b5}', mac), '\u{b5}');
    }

    /// Issue 142: the bullet of Word's library, ✧ (Wingdings 0xB2, written U+F0B2), was left as the private use character: no typeface
    /// has a glyph for it, and it was drawn as a box.
    #[test]
    fn the_four_pointed_star_bullet_has_a_character() {
        assert_eq!(stand_in("Wingdings", '\u{f0b2}'), Some('\u{2727}'));
        assert_eq!(stand_in("Wingdings", '\u{b2}'), Some('\u{2727}'));
    }

    #[test]
    fn the_bullets_of_the_library_have_characters() {
        for (c, want) in [('\u{f06c}', '●'), ('\u{f0d8}', '➢'), ('\u{f06e}', '■'), ('\u{f075}', '◆'), ('\u{f0fc}', '✓'), ('\u{f0a7}', '▪'), ('\u{f076}', '❖')] {
            assert_eq!(stand_in("Wingdings", c), Some(want), "{c:?}");
        }
        assert_eq!(stand_in("Symbol", '\u{f0b7}'), Some('•'));
        assert_eq!(stand_in("Symbol", 'a'), Some('α'));
        assert_eq!(stand_in("Wingdings 3", '\u{f075}'), Some('▶'));
        assert_eq!(stand_in("Arial", '\u{f0b7}'), None);
    }

    /// No character of the tables is in the private use area (it would be a box again) or a control character.
    #[test]
    fn no_stand_in_is_a_private_use_character() {
        for ((_, code), c) in table() {
            assert!(!(0xe000..=0xf8ff).contains(&(*c as u32)) && !c.is_control(), "code {code:#x} -> {c:?}");
        }
        for id in 0..4u8 {
            assert!(table().keys().filter(|(f, _)| *f == id).count() > 40, "typeface {id}");
        }
    }
}
