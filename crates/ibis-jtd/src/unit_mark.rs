// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290 A11, A12: the characters of Ichitaro's symbol typeface JustUnitMark (JSUNIT_M.TTF, and JustUnitMarkG, JSUNIT_G.TTF, the same characters in
//! a sans serif) as Unicode characters. The typeface has its own glyphs at the codes of single-byte characters (its cmap is a symbol one, 0xF020 to
//! 0xF0EF): a document stores the code (`,` for the seal 印 in a circle; the codes 0x80 to 0x9F as the characters Windows-1252 has there, `‰` for
//! 0x89), and Ichitaro draws the typeface's glyph. ibisOffice does not have the typeface, so it puts the Unicode character of the same symbol in
//! its place, drawn in the text's Japanese face (2026-12-20 user decision, plan A).
//!
//! The table is by code; each line says what the glyph at that code looks like in JustUnitMark (as Windows draws the installed JSUNIT_M.TTF and
//! JSUNIT_G.TTF, 2026-12-20) and the character chosen. Nothing of the typeface (no glyph, no outline) is here: only which code is which symbol.
//! The codes with no Unicode character of the same symbol are not in the table and keep their typeface (`None`):
//! 0x22 増, 0x24 標, 0x25 減, 0x28 基, 0x2B 調, 0x2D 禁, 0x2F 済, 0x30 出, 0x31 欠 in a circle (Unicode has no circled ideograph for them);
//! 0x3D an italic `!` and 0x3E an italic `!!`; 0x80 to 0x86 the words sin, cos, tan, log, lim, min, max in one character; 0x8A a script g;
//! 0x8F t/h, 0x90 m³/h, 0x91 ℓ/h, 0x9A H₂O, 0x9B Hg, 0x9C m/m and 0x9D c/c as one character; 0xA3 =| (a turnstile with two bars, ⫤ is a
//! different form); 0xBE and 0xBF a < and a > with a stroke through them.

/// The Unicode character of the JustUnitMark glyph at `code` (the byte the document stores), or `None` where Unicode has none.
fn symbol(code: u8) -> Option<char> {
    let c = match code {
        0x21 => '㊜', // 適 in a circle
        0x23 => '㊝', // 優 in a circle
        0x26 => '㊖', // 財 in a circle
        0x27 => '㊠', // 項 in a circle
        0x29 => '㊙', // 秘 in a circle
        0x2A => '㊕', // 特 in a circle
        0x2C => '㊞', // 印 in a circle (the seal after a name: tokushima 510969's 委任者)
        0x2E => '㊟', // 注 in a circle
        0x32 => '〶', // the postal mark 〒 in a circle
        0x33 => '™', // TM, small and raised
        0x34 => '℡', // TEL, small and raised
        0x35 => '☎', // a black telephone
        0x36 => '㏂', // AM in one character
        0x37 => '㏘', // PM in one character
        0x38 => '®', // R in a circle
        0x39 => '©', // C in a circle
        0x3A => '☒', // a square with a cross in it
        0x3B => '⚜', // a fleur-de-lis
        0x3C => '‼', // two exclamation marks
        0x3F => '⁉', // an exclamation mark and a question mark
        0x40 => '⓪', // 0 in a circle
        0x41..=0x54 => char::from_u32(0x2460 + u32::from(code - 0x41))?, // 1 to 20 in a circle (①..⑳)
        0x60 => '⓿', // 0 in a black circle
        0x61..=0x6A => char::from_u32(0x2776 + u32::from(code - 0x61))?, // 1 to 10 in a black circle (❶..❿)
        0x6B..=0x74 => char::from_u32(0x24EB + u32::from(code - 0x6B))?, // 11 to 20 in a black circle (⓫..⓴)
        0x87 => '㎠', // cm with a raised 2
        0x88 => '㎤', // cm with a raised 3
        0x89 => '㎥', // m with a raised 3
        0x8B => '㎖', // mℓ
        0x8C => '㎗', // dℓ
        0x8D => 'ℓ', // a script small l (litre)
        0x8E => '㎈', // cal
        0x92 => '㎃', // mA
        0x93 => '㎷', // mV
        0x94 => '㎸', // kV
        0x95 => '㏝', // Wb
        0x96 => '㎑', // kHz
        0x97 => '㏗', // pH
        0x98 => '㏙', // ppm
        0x99 => '℉', // °F
        0x9E => '㏋', // HP
        0x9F => '℅', // c/o
        0xA1 => '⊣', // a turnstile facing left
        0xA2 => '⊢', // a turnstile facing right
        0xA4 => '⊨', // a turnstile with two bars, facing right
        0xA5 => '⌊', // an L: a vertical stroke and a foot to the right
        0xA6 => '⌋', // a reversed L: a vertical stroke and a foot to the left
        0xA7 => '♣', // a black club
        0xA8 => '♦', // a black diamond
        0xA9 => '♥', // a black heart
        0xAA => '♠', // a black spade
        0xAB => '↔', // a left right arrow
        0xAC => '↙', // an arrow down to the left
        0xAD => '↖', // an arrow up to the left
        0xAE => '↗', // an arrow up to the right
        0xAF => '↘', // an arrow down to the right
        0xB0 => '⤳', // a wave arrow to the right
        0xB1 => 'ℝ', // a double-struck R
        0xB2 => 'ℂ', // a double-struck C
        0xB3 => 'ℕ', // a double-struck N
        0xB4 => 'ℏ', // h with a stroke (h-bar)
        0xB5 => 'μ', // mu
        0xB6 => '¶', // a pilcrow
        0xB7 => '¦', // a broken bar
        0xB8 => '∤', // a bar with a stroke through it (does not divide)
        0xB9 => '∦', // two bars with a stroke through them (not parallel)
        0xBA => '≃', // a tilde over a bar
        0xBB => '≈', // two tildes
        0xBC => '≑', // = with a dot over and under it
        0xBD => '≟', // = with a ? over it
        0xC0 => 'ℵ', // aleph
        0xC1 => '∓', // a minus over a plus
        0xC2 => '⊖', // a minus in a circle
        0xC3 => '⊘', // a slash in a circle
        0xC4 => '⊗', // a cross in a circle
        0xC5 => '⊕', // a plus in a circle
        0xC6 => '∅', // the empty set
        0xC7 => '⊅', // a superset with a stroke through it
        0xC8 => '⊉', // a superset or equal with a stroke through it
        0xC9 => '⊋', // a superset with a stroke through its bar
        0xCA => '⊄', // a subset with a stroke through it
        0xCB => '⊈', // a subset or equal with a stroke through it
        0xCC => '⊊', // a subset with a stroke through its bar
        0xCD => '∍', // a small reversed member of
        0xCE => '∊', // a small member of
        0xCF => '∉', // a small member of with a stroke through it
        0xD0 => '∡', // a measured angle
        0xD1 => '½', // 1/2
        0xD2 => '⅓', // 1/3
        0xD3 => '⅔', // 2/3
        0xD4 => '¼', // 1/4
        0xD5 => '¾', // 3/4
        0xD6 => '√', // a square root
        0xD8 => '¬', // not
        0xD9 => '∧', // and
        0xDA => '∨', // or
        0xDB => '⇔', // a left right double arrow
        0xDC => '⇐', // a left double arrow
        0xDD => '⇒', // a right double arrow
        0xE0 => '⬅', // a thick black arrow to the left
        0xE1 => '➡', // a thick black arrow to the right
        0xE2 => '⬆', // a thick black arrow up
        0xE3 => '⬇', // a thick black arrow down
        0xE4 => '⇄', // a thick arrow to the right over one to the left
        0xE5 => '⇵', // a thick arrow down beside one up
        0xE6 => '⇄', // an arrow to the right over one to the left
        0xE7 => '⇵', // an arrow down beside one up
        0xE8 => '⇌', // a harpoon to the right over one to the left
        0xE9 => '⇆', // an arrow to the left over one to the right
        0xEA => '○', // a white circle
        0xEB => '◌', // a dotted circle
        0xEC => '◀', // a black triangle to the left
        0xED => '▶', // a black triangle to the right
        0xEE => '▲', // a black triangle up
        0xEF => '▼', // a black triangle down
        _ => return None,
    };
    Some(c)
}

/// The byte a document stores for a character of the typeface: a character below U+0100 is its own code, one of the symbol area (U+F020 to
/// U+F0FF) the low byte, and one Windows-1252 puts at 0x80 to 0x9F that code (the corpus has `‰` for 0x89 and `‹` for 0x8B).
fn code_of(c: char) -> Option<u8> {
    const CP1252: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™',
        'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match u32::from(c) {
        n @ 0..=0xFF => Some(n as u8),
        n @ 0xF020..=0xF0FF => Some((n & 0xFF) as u8),
        _ => CP1252.iter().position(|x| *x == c).map(|i| 0x80 + i as u8),
    }
}

/// Whether `face` is JustUnitMark (or its sans serif, JustUnitMarkG).
pub(crate) fn is_unit_mark_face(face: &str) -> bool {
    face.trim().starts_with("JustUnitMark")
}

/// The Unicode character of a character of `text` set in JustUnitMark, or `None` where the table has none.
pub(crate) fn unit_mark(c: char) -> Option<char> {
    code_of(c).and_then(symbol)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0290 A11: the seal of tokushima 510969's 委任者 line (`,` in JustUnitMark) is ㊞, and the codes the corpus has are their symbols.
    #[test]
    fn k0290_a11_the_seal_is_the_circled_ideograph() {
        assert_eq!(unit_mark(','), Some('\u{329E}'));
        assert_eq!(unit_mark('\u{F02C}'), Some('\u{329E}'));
        // The corpus's other characters of the typeface: ℓ (0x8D), √ (0xD6), m³ (0x89, stored as ‰), mℓ (0x8B, stored as ‹).
        assert_eq!(unit_mark('\u{8D}'), Some('ℓ'));
        assert_eq!(unit_mark('Ö'), Some('√'));
        assert_eq!(unit_mark('‰'), Some('㎥'));
        assert_eq!(unit_mark('‹'), Some('㎖'));
        // Circled numbers, and a code with no Unicode character (増 in a circle).
        assert_eq!(unit_mark('A'), Some('①'));
        assert_eq!(unit_mark('T'), Some('⑳'));
        assert_eq!(unit_mark('t'), Some('⓴'));
        assert_eq!(unit_mark('"'), None);
        assert!(is_unit_mark_face("JustUnitMarkG") && !is_unit_mark_face("ＭＳ 明朝"));
    }
}
