// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! What a Markdown text holds that is not drawn (K0188): a comment `<!-- ... -->` and a `<style>...</style>` element, with what is between their tags.
//! They are kept as written (the text of a hidden run, `w:vanish`, which a save writes back as it was) and are not shown, as a browser or GitHub does not show them.
//! CommonMark (0.31.2, 4.6 HTML blocks, start conditions 1 and 2; 6.6 raw HTML) decides where one ends: a comment at the first `-->`, a style element at the first `</style>`,
//! and one that is not closed runs to the end of the text (the user's decision, K0188 U3).
//! The one place that knows where such a span ends: the guard (a block of the text) and the reader of the inlines (a span in a line) both ask [`span_len`].

/// The length in bytes of the comment or the style element that `text` starts with, 0 when it starts with neither. A span that is not closed runs to the end.
pub(super) fn span_len(text: &str) -> usize {
    if text.starts_with("<!--") {
        // `<!-->` and `<!--->` are comments of their own in CommonMark (the `-->` may overlap the opening).
        return match text[2..].find("-->") {
            Some(at) => 2 + at + 3,
            None => text.len(),
        };
    }
    let head = text.get(..6).unwrap_or("");
    if head.eq_ignore_ascii_case("<style") && text[6..].chars().next().is_none_or(|c| c == '>' || c.is_whitespace() || c == '/') {
        let lower = text.to_ascii_lowercase();
        return match lower.find("</style") {
            Some(at) => match lower[at..].find('>') {
                Some(close) => at + close + 1,
                None => text.len(),
            },
            None => text.len(),
        };
    }
    0
}

/// Whether a block of the text (the lines of a top-level HTML block) is only comments and style elements: a block that is not drawn at all.
pub(super) fn is_hidden_block(unit: &str) -> bool {
    // (Indented four spaces or by a tab it is a code block: shown as it is.)
    if unit.trim_start_matches('\n').starts_with("    ") || unit.trim_start_matches('\n').starts_with('\t') {
        return false;
    }
    let mut rest = unit.trim();
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let n = span_len(rest);
        if n == 0 {
            return false;
        }
        rest = rest[n..].trim_start();
    }
    true
}

/// An anchor tag `<a name="x">` or `<a id="x">` (no `href`) at the start of `text`: the length of the tag and the name it gives. Its `</a>` is [`closing_anchor_len`].
/// The tag is kept as written in a hidden run (not drawn, written back as it was); the name is a bookmark of the paragraph, which `[..](#x)` and `<a href="#x">` go to (K0188 A3).
pub(super) fn anchor_tag(text: &str) -> Option<(usize, String)> {
    let head = text.get(..2)?;
    if !head.eq_ignore_ascii_case("<a") || !text[2..].chars().next().is_some_and(|c| c.is_whitespace()) {
        return None;
    }
    // The tag ends at the first `>` outside a quoted value.
    let mut quote = None::<char>;
    let mut end = None;
    for (at, c) in text.char_indices().skip(2) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => {
                end = Some(at + 1);
                break;
            }
            (None, '<') => return None,
            _ => {}
        }
    }
    let end = end?;
    let attributes = &text[2..end - 1];
    let mut name = None;
    let mut rest = attributes;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().rsplit(|c: char| c.is_whitespace()).next().unwrap_or("").to_ascii_lowercase();
        let after = rest[eq + 1..].trim_start();
        let (value, tail) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => match after[1..].find(q) {
                Some(close) => (&after[1..1 + close], &after[2 + close..]),
                None => return None,
            },
            _ => {
                let stop = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..stop], &after[stop..])
            }
        };
        match key.as_str() {
            "href" => return None,
            "name" | "id" if name.is_none() && !value.is_empty() => name = Some(value.to_string()),
            _ => {}
        }
        rest = tail;
    }
    Some((end, name?))
}

/// The length of `</a>` (any case) at the start of `text`, 0 when it is not there.
pub(super) fn closing_anchor_len(text: &str) -> usize {
    if text.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("</a>")) { 4 } else { 0 }
}
