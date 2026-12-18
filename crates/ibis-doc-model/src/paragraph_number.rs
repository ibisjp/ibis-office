// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The number of a paragraph as a cross-reference writes it (`REF` and `STYLEREF` with `\n`, `\r`, `\w`, `\t`: ECMA-376 Part 1 §17.16.5.50, .56; K0278). The rules are Word 365's
//! (16.0.20625), measured on 28 lists: `test/fixtures/office-truth/k0278/numbers-*.tsv` and `more-*.tsv`, looked at by `crates/ibis-formats/tests/k0278_ref_numbers.rs`.

use crate::flow::{FlowDocument, ListNumber};

/// How much of the number is written. With more than one of the switches Word goes by `\r`, then `\n`, then `\w`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberExtent {
    /// `\n`: the paragraph's own number.
    Own,
    /// `\r`: from the level at which the paragraph and the place of the field part.
    Relative,
    /// `\w`: from the first level.
    Full,
}

/// The switches of a `REF`, `STYLEREF` or `NOTEREF` field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReferenceSwitches {
    /// What the field names: a bookmark or a style.
    pub target: String,
    pub number: Option<NumberExtent>,
    /// `\t`: the number without the words around it.
    pub plain: bool,
    /// `\p`: above or below the field.
    pub position: bool,
    /// `\l`: from the end of the page (`STYLEREF`).
    pub last: bool,
    /// A switch this does not know: the field's value cannot be worked out.
    pub unknown: bool,
}

impl ReferenceSwitches {
    /// The switches of `instruction`, in capitals or not, with or without a space before each (`REF a\n\t`), as Word reads them.
    pub fn read(instruction: &str) -> Self {
        let mut words: Vec<String> = Vec::new();
        let mut chars = instruction.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => words.push(chars.by_ref().take_while(|&c| c != '"').collect()),
                c if c.is_whitespace() => {}
                c => {
                    let mut word = c.to_string();
                    while let Some(next) = chars.next_if(|&n| !n.is_whitespace() && n != '"' && n != '\\') {
                        word.push(next);
                    }
                    words.push(word);
                }
            }
        }
        let mut out = Self::default();
        let kind = words.first().map(|w| w.to_ascii_uppercase()).unwrap_or_default();
        let (mut relative, mut own, mut full) = (false, false, false);
        let mut rest = words.into_iter().skip(1);
        while let Some(word) = rest.next() {
            let Some(switch) = word.strip_prefix('\\') else {
                if out.target.is_empty() {
                    out.target = word;
                }
                continue;
            };
            match (switch.to_ascii_lowercase().as_str(), kind.as_str()) {
                ("r", "REF" | "STYLEREF") => relative = true,
                ("n", "REF" | "STYLEREF") | ("s", "STYLEREF") => own = true,
                ("w", "REF" | "STYLEREF") => full = true,
                ("t", "REF" | "STYLEREF") => out.plain = true,
                ("l", "STYLEREF") => out.last = true,
                ("p", _) => out.position = true,
                ("h", _) | ("f", "REF" | "NOTEREF") | ("!", _) => {}
                // The general switches and what they take (`\* MERGEFORMAT`).
                ("*" | "#" | "@", _) => {
                    rest.next();
                }
                _ => out.unknown = true,
            }
        }
        out.number = match (relative, own, full) {
            (true, _, _) => Some(NumberExtent::Relative),
            (_, true, _) => Some(NumberExtent::Own),
            (_, _, true) => Some(NumberExtent::Full),
            _ => None,
        };
        out
    }
}

/// The characters of a level's text that `\t` leaves in the number ("non-delimiter or non-numerical text" is what it takes away). Every mark of ASCII and fifteen others were looked at:
/// these are all that stay; a full-width bracket or full stop does not.
fn is_delimiter(c: char) -> bool {
    matches!(c, '(' | ')' | ',' | '-' | '.' | '/' | ':' | ';' | '[' | ']' | '{' | '|' | '}' | '–' | '—')
}

/// The numbers of a document's paragraphs, for its references.
pub struct ParagraphNumbers<'a> {
    doc: &'a FlowDocument,
    /// Every paragraph in the order the lists are counted, with its number if it has one.
    paragraphs: Vec<(u32, Option<ListNumber>)>,
}

impl<'a> ParagraphNumbers<'a> {
    pub fn of(doc: &'a FlowDocument) -> Self {
        Self { doc, paragraphs: crate::flow::list_numbers(doc) }
    }

    /// The number of paragraph `target` as a field in paragraph `from` writes it. A paragraph with no number is `0`, and so is one of which `\t` leaves nothing (a bullet).
    /// `None` for a paragraph whose list is not counted here (in a note): the field keeps what it shows.
    pub fn text(&self, target: u32, from: Option<u32>, form: NumberExtent, plain: bool) -> Option<String> {
        let (_, number) = self.paragraphs.iter().find(|(id, _)| *id == target)?;
        let text = number.as_ref().map(|n| self.number_text(n, from, form, plain)).unwrap_or_default();
        Some(if text.is_empty() { "0".to_string() } else { text })
    }

    fn number_text(&self, number: &ListNumber, from: Option<u32>, form: NumberExtent, plain: bool) -> String {
        let numbering = &self.doc.styles.numbering;
        let first = match form {
            NumberExtent::Own => number.level,
            NumberExtent::Full => 0,
            NumberExtent::Relative if number.is_bullet(numbering) => 0,
            NumberExtent::Relative => self.parting_level(number, from),
        };
        // From the paragraph's own level up. A level whose text has a higher one in it (`%1.%2.`) goes on from that one: no number is written twice.
        let mut pieces = Vec::new();
        let mut level = number.level;
        loop {
            let mut piece = String::new();
            let mut highest = level;
            number.level_text(numbering, level, &mut |text, of| match of {
                Some(l) => {
                    highest = highest.min(l);
                    piece.push_str(text);
                }
                None => piece.extend(text.chars().filter(|c| !plain || is_delimiter(*c))),
            });
            pieces.push(piece);
            if highest <= first {
                break;
            }
            level = highest - 1;
        }
        let mut out = String::new();
        for piece in pieces.iter().rev() {
            // 2. and (b) are 2(b), but 2. and b are 2.b.
            if piece.starts_with('(') && out.ends_with('.') {
                out.pop();
            }
            out.push_str(piece);
        }
        if out.ends_with('.') {
            out.pop();
        }
        out
    }

    /// The first level at which `number` is not where its list has come to at paragraph `from` (the last paragraph of the list up to there, whether or not `from` is in it).
    fn parting_level(&self, number: &ListNumber, from: Option<u32>) -> usize {
        let Some(at) = from.and_then(|from| self.paragraphs.iter().position(|(id, _)| *id == from)) else { return 0 };
        let Some(here) = self.paragraphs[..=at].iter().rev().filter_map(|(_, n)| n.as_ref()).find(|n| n.list == number.list) else { return 0 };
        (0..number.level).find(|&l| here.counters[l] != number.counters[l]).unwrap_or(number.level)
    }
}
