// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Counting words and characters of a text as Word's 文字カウント does (GitHub issue 295): the one rule the document's count panel, its
//! selection, the `NUMWORDS` field and the workbook's word-count panel all count by (`ibis-office-shell` re-exports it as `word_count`).
//!
//! Word's numbers are Word 365's `ComputeStatistics` on Windows (`tasks/doc/test-design/issue-295.md` 9.2: `probe.tsv`, `probe2.tsv`, `probe3.tsv`).

/// How Word takes one character when it counts words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Ends a word and is no character of `no_spaces`: the space, the tab, the no-break space and the ideographic space (`a\u{a0}b` and
    /// `a\u{3000}b` are 2 words, `abc\u{3000}日本語` 4 words of 6 characters, 7 with spaces). Other white space as Unicode has it is taken so too (not measured).
    Space,
    /// Joins the characters on either side into one word and is no character of `no_spaces`: the en space, the em space, the thin space and the
    /// zero-width space (`a\u{2002}b`, `a\u{2003}b`, `a\u{2009}b`, `a\u{200b}b` are 1 word each).
    Joiner,
    /// A character that ends a word and is never a word: the en dash, the em dash and the bullet (`a – b`, `a—b`, `1–2`, `a•b` are 2 words each, `—` alone
    /// 0, `a␣—␣b` with no-break spaces 3 characters).
    Break,
    /// A word of its own (全角文字 + 半角カタカナ): the CJK characters, full-width forms, half-width katakana and U+2027 (`a‧b` is 3 words; `a‧日本語` 5 of
    /// which 4 are East Asian).
    FarEast,
    /// Part of a word: a run of these between spaces is one word (`e-mail`, `3.14`, `U.S.A.`, `don't` 1 each; `a & b` 3, `a ― b` 3).
    Word,
}

fn kind(c: char) -> Kind {
    match c {
        ' ' | '\t' | '\u{a0}' | '\u{3000}' => Kind::Space,
        '\u{2002}' | '\u{2003}' | '\u{2009}' | '\u{200b}' => Kind::Joiner,
        '\u{2013}' | '\u{2014}' | '\u{2022}' => Kind::Break,
        '\u{2027}' => Kind::FarEast,
        _ if c.is_whitespace() => Kind::Space,
        _ if is_cjk_char(c) => Kind::FarEast,
        _ => Kind::Word,
    }
}

/// Word counts each CJK character as one word (the ideographic space U+3000 is a space: [`Kind::Space`]).
pub fn is_cjk_char(c: char) -> bool {
    matches!(c,
        '\u{3001}'..='\u{303F}' // CJK Symbols and Punctuation
        | '\u{3040}'..='\u{309F}' // Hiragana
        | '\u{30A0}'..='\u{30FF}' // Katakana
        | '\u{3400}'..='\u{4DBF}' // CJK Unified Ideographs Extension A
        | '\u{4E00}'..='\u{9FFF}' // CJK Unified Ideographs
        | '\u{F900}'..='\u{FAFF}' // CJK Compatibility Ideographs
        | '\u{AC00}'..='\u{D7AF}' // Hangul Syllables
        | '\u{FF01}'..='\u{FF60}' // Fullwidth Forms
        | '\u{FF61}'..='\u{FF9F}' // Halfwidth Katakana
    )
}

/// What Word's 文字カウント counts in one paragraph (GitHub issue 295; Word's numbers: `tasks/doc/requests/2026-11-25-295-word-count-result.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParagraphCounts {
    /// 単語数: a run of word characters between spaces, tabs, line breaks and dashes is one word (`well-known,` and `3.14` are one each); each full-width
    /// character and each half-width katakana is one word of its own.
    pub words: usize,
    /// 全角文字 + 半角カタカナの数 (the characters that count as a word each); 半角英数の単語数 is `words - far_east`.
    pub far_east: usize,
    /// 文字数 (スペースを含めない).
    pub no_spaces: usize,
    /// 文字数 (スペースを含める): the above and the spaces, tabs, full-width spaces and line breaks (a page break and a column break are not characters here).
    pub with_spaces: usize,
}

impl ParagraphCounts {
    /// Word counts a paragraph (数 段落数) only if it has a character that is not a space, a tab or a line break: an empty paragraph, one of a page break only and
    /// one of spaces only are not counted.
    pub fn counts_as_paragraph(&self) -> bool {
        self.no_spaces > 0
    }

    pub fn add(&mut self, other: ParagraphCounts) {
        self.words += other.words;
        self.far_east += other.far_east;
        self.no_spaces += other.no_spaces;
        self.with_spaces += other.with_spaces;
    }
}

/// Count one paragraph's `text` as Word's 文字カウント does. In `text` a note's mark is U+0002 (one character, never a word of its own: `test` and the mark
/// after it are one word), a picture or object (and a field ibisOffice shows) is U+FFFC (no character), a line break U+000B (a character with spaces, ends a
/// word), a page break U+000C and a column break U+000E (no character, end a word); `\r` and `\n` end a word and are no character.
pub fn count_paragraph(text: &str) -> ParagraphCounts {
    let mut c = ParagraphCounts::default();
    let mut in_word = false;
    for ch in text.chars() {
        match ch {
            '\u{2}' => {
                c.no_spaces += 1;
                c.with_spaces += 1;
            }
            '\u{b}' => {
                c.with_spaces += 1;
                in_word = false;
            }
            '\u{fffc}' | '\u{c}' | '\u{e}' | '\r' | '\n' => in_word = false,
            _ => match kind(ch) {
                Kind::Space => {
                    c.with_spaces += 1;
                    in_word = false;
                }
                Kind::Joiner => c.with_spaces += 1,
                Kind::Break => {
                    c.no_spaces += 1;
                    c.with_spaces += 1;
                    in_word = false;
                }
                Kind::FarEast => {
                    c.no_spaces += 1;
                    c.with_spaces += 1;
                    c.words += 1;
                    c.far_east += 1;
                    in_word = false;
                }
                Kind::Word => {
                    c.no_spaces += 1;
                    c.with_spaces += 1;
                    if !in_word {
                        c.words += 1;
                        in_word = true;
                    }
                }
            },
        }
    }
    c
}

/// (words, characters without spaces, characters with spaces) of `text` by [`count_paragraph`] (a selection, a cell's text).
pub fn count_words_and_chars(text: &str) -> (usize, usize, usize) {
    let c = count_paragraph(text);
    (c.words, c.no_spaces, c.with_spaces)
}

/// What Word counts before each list item's text, by paragraph id: the item's number or bullet and what follows it (a tab or a space, `w:suff`). Word 365
/// counts them as text (`tasks/doc/test-design/issue-295.md` 9.2 (E): "apple pie" and "banana split", 4 words, 19 characters, 21 with spaces, are 6, 21 and 25
/// with the default bullets and 6, 23 and 27 with "1." and "2."): a bullet of a symbol typeface is its character there (U+F0B7 of Symbol, a word of one
/// character), not the Unicode character drawn for it (•, which ends a word).
pub fn list_label_prefixes(doc: &crate::flow::FlowDocument) -> std::collections::HashMap<u32, String> {
    // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one
    fn walk(blocks: &[crate::Block], numbering: &crate::flow::Numbering, labels: &std::collections::HashMap<u32, String>, out: &mut std::collections::HashMap<u32, String>) {
        for b in blocks {
            match b {
                crate::Block::Paragraph(p) => {
                    let (Some(list), Some(label)) = (p.list, labels.get(&p.id)) else { continue };
                    let level = numbering.nums.get(&list.num_id).and_then(|n| numbering.abstracts.get(&n.abstract_id)).and_then(|a| a.levels.get((list.level as usize).min(8)));
                    let mut text: String = match level.and_then(|l| l.symbol.as_ref()) {
                        Some((_, c)) => c.to_string(),
                        None => label.chars().filter(|c| *c != '\u{fe0e}').collect(),
                    };
                    if text.is_empty() {
                        continue;
                    }
                    match level.map_or(crate::flow::ListSuffix::Tab, |l| l.suffix) {
                        crate::flow::ListSuffix::Tab => text.push('\t'),
                        crate::flow::ListSuffix::Space => text.push(' '),
                        crate::flow::ListSuffix::Nothing => {}
                    }
                    out.insert(p.id, text);
                }
                crate::Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, numbering, labels, out);
                        }
                    }
                }
            }
        }
    }
    let labels = crate::flow::list_labels(doc);
    let mut out = std::collections::HashMap::new();
    walk(&doc.body, &doc.styles.numbering, &labels, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> usize {
        count_paragraph(s).words
    }

    /// Word 365's counts of one-paragraph documents (`tasks/doc/test-design/issue-295.md` 9.2 (A), (B), (D)).
    #[test]
    fn dashes_bullets_and_spaces_count_as_words_does() {
        for (n, s) in [
            (2, "a — b"),
            (2, "a – b"),
            (2, "a • b"),
            (2, "a —— b"),
            (2, "a—b"),
            (2, "a —b"),
            (0, "—"),
            (3, "a - b"),
            (3, "a & b"),
            (3, "a ― b"),
            (3, "a − b"),
            (3, "a … b"),
            (3, "a · b"),
            (3, "a ‐ b"),
            (2, "a–b"),
            (2, "a•b"),
            (1, "a—"),
            (1, "—a"),
            (2, "a\u{a0}b"),
            (1, "a\u{2002}b"),
            (1, "a\u{2003}b"),
            (1, "a\u{2009}b"),
            (1, "a\u{200b}b"),
            (2, "a\u{3000}b"),
            (2, "1–2"),
            (2, "2019—2020"),
            (1, "a‒b"),
            (1, "a―b"),
            (1, "a●b"),
            (1, "a·b"),
            (1, "a‣b"),
            (1, "a⁃b"),
            (3, "a‧b"),
            (2, "a\tb"),
            (2, "a\u{b}b"),
            (1, "123,456"),
            (1, "3.14"),
            (1, "e-mail"),
            (1, "U.S.A."),
            (1, "don't"),
            (1, "• item"),
            (2, "- item"),
        ] {
            assert_eq!(words(s), n, "{s:?}");
        }
        // A dash between no-break spaces is a character, the spaces are not (3 characters, 5 with spaces).
        let c = count_paragraph("a\u{a0}—\u{a0}b");
        assert_eq!((c.words, c.no_spaces, c.with_spaces), (2, 3, 5));
    }

    /// (C): words, characters, characters with spaces, East Asian characters.
    #[test]
    fn cjk_and_mixed_text_count_as_words_does() {
        for (s, w, n, ws, fe) in [
            ("日本語", 3, 3, 3, 3),
            ("日本語テスト", 6, 6, 6, 6),
            ("ｶﾀｶﾅ", 4, 4, 4, 4),
            ("abc日本語", 4, 6, 6, 3),
            ("日本語abc", 4, 6, 6, 3),
            ("テスト test", 4, 7, 8, 3),
            ("１２３", 3, 3, 3, 3),
            ("ＡＢＣ", 3, 3, 3, 3),
            ("日本語、日本語。", 8, 8, 8, 8),
            ("「日本語」", 5, 5, 5, 5),
            ("a。b", 3, 3, 3, 1),
            ("한국어 한국어", 6, 6, 7, 6),
            ("テストー", 4, 4, 4, 4),
            ("時々", 2, 2, 2, 2),
            ("abc\u{3000}日本語", 4, 6, 7, 3),
            ("abc 123 日本語", 5, 9, 11, 3),
            ("a‧日本語", 5, 5, 5, 4),
            ("• item", 1, 5, 6, 0),
            ("- item", 2, 5, 6, 0),
            ("——", 0, 2, 2, 0),
            ("a\tb", 2, 2, 3, 0),
            ("a\u{b}b", 2, 2, 3, 0),
        ] {
            let c = count_paragraph(s);
            assert_eq!((c.words, c.no_spaces, c.with_spaces, c.far_east), (w, n, ws, fe), "{s:?}");
        }
    }
}
