// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! What makes a character cluster, in the lowest crate that needs to ask (the readers of the files: the ids of Markdown headings keep a mark with its letter). It was in
//! `ibis-office-render/src/rich_text.rs` (which re-exports it: the part is still one, `cluster_rule.rs`); it moved down because the readers cannot depend on the render.

use std::cell::RefCell;

/// Whether `c` goes with the character before it into one glyph and takes no room of its own: what UAX #29 calls Extend (a variation selector, the zero width joiner and non-joiner,
/// an emoji modifier, a tag character, a combining mark of every script, the combining enclosing keycap) or SpacingMark (K0121: the kinds are the ones of the Unicode data
/// `unicode-segmentation` has, not a table of ours).
pub fn is_cluster_extender(c: char) -> bool {
    if (c as u32) < 0x300 {
        return false;
    }
    // The half width voiced and semi-voiced marks (ﾞ ﾟ, U+FF9E and U+FF9F) are Extend in UAX #29 but characters of their own in Word (this PC's Word 365, 2026-11-30, ｶﾞ and ﾊﾟ:
    // Delete takes the base alone, MoveRight goes one unit, Backspace takes the mark alone; and the quarter em of 和欧間 stands beside them: GitHub issue #304).
    if matches!(c as u32, 0xFF9E | 0xFF9F) {
        return false;
    }
    ibis_tls::thread_local! {
        static EXTENDS: RefCell<std::collections::HashMap<char, bool>> = RefCell::new(std::collections::HashMap::new());
    }
    EXTENDS.with(|cache| *cache.borrow_mut().entry(c).or_insert_with(|| one_cluster('a', c)))
}

/// Whether `a` and `b`, one after the other, are one extended grapheme cluster of UAX #29 (without the context of the characters before them).
pub fn one_cluster(a: char, b: char) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    let mut buffer = [0u8; 8];
    let mut at = a.encode_utf8(&mut buffer).len();
    at += b.encode_utf8(&mut buffer[at..]).len();
    std::str::from_utf8(&buffer[..at]).is_ok_and(|s| s.graphemes(true).count() == 1)
}

