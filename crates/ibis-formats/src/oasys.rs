// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The text of Fujitsu OASYS documents, read only (GitHub issue #375, design `tasks/doc/test-design/issue-375-oasys.md`): OASYS online (`.oas`, and the
//! same bytes named `.bin`) and OASYS/Win's combined file (`.oa2`). Formatting, drawings and the page's layout are left out (the caller says so).
//!
//! No specification is published. The layout is what was observed in real files: the record structure follows the prototype of masanork (who agreed to
//! the ibisOffice CLA, #80 2026-11-14; sorane-dev/docs commit ebd4442c, 2026-12-01), checked again against the two OASYS/Win files of TONAMI Software
//! Group (prty001.oa2, prty002.oa2) for `.oa2`. No code of other projects is used.
//! - JIS X 0208 codes map through Unicode's own table (`data/oasys/JIS0208.TXT`, Unicode License V3), not a converter's.
//! - Fujitsu's own codes map only where real files show what they are (`data/oasys/observed.tsv`, each with where it was seen); others are U+FFFD and
//!   counted, never dropped.

use ibis_doc_model::{Block, FlowParagraph, FlowRun, FlowRunKind, FlowRunStyle, ParaFormat};
use std::sync::OnceLock;

use crate::{Kind, Opened};

mod oa2;
#[doc(hidden)]
pub mod sample;

/// The largest file read: the same as 一太郎's (`ibis_jtd`'s `MAX_FILE`, the design's D9).
const MAX_FILE: usize = 64 * 1024 * 1024;
/// The most lines kept (a 64 MiB OASYS online file holds about 1.1 million lines of 40 columns; the design's D9 caps the records at a million).
const MAX_LINES: usize = 1_000_000;
/// The most characters of the text (the design's D9).
const MAX_CHARS: usize = 16_000_000;

/// OASYS online: the body starts here, in blocks of 1024 bytes, each a run of records of one line (two bytes a column, then five bytes of the line's
/// attributes: `81 00 00 00 00` ends a page); the number of columns is at 0x274 (twice).
const BODY_OFFSET: usize = 0x300;
const COLUMNS_OFFSET: usize = 0x274;
const BLOCK_BYTES: usize = 1024;
const LINE_ATTRIBUTES: usize = 5;

/// Why a file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OasysError {
    /// Not an OASYS document this reads (another kind of file, or a form or version not known: OASYS V10's `.oa3`).
    NotOasys,
    /// An OASYS document whose records do not hold together.
    Damaged,
    /// Larger than the limits.
    TooLarge,
}

/// Which form the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OasysForm {
    Online,
    Win,
}

/// The text of a document: pages of lines, and the number of characters shown as U+FFFD.
#[derive(Debug, Clone, PartialEq)]
pub struct OasysText {
    pub form: OasysForm,
    pub pages: Vec<Vec<String>>,
    pub unsupported: usize,
}

/// Whether `data` starts as an OASYS document this reads (the signature, whatever the file's name).
pub fn is_oasys(data: &[u8]) -> bool {
    has_online_signature(data) || oa2::matches_header(data)
}

/// Whether a file name's extension is one of OASYS's (`oas`, `oa2`); `.bin` is OASYS only by its bytes.
pub fn is_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("oas") || extension.eq_ignore_ascii_case("oa2")
}

/// OASYS online's first bytes (also in the files exported with a `.BIN` name).
fn has_online_signature(data: &[u8]) -> bool {
    matches!(data.get(..5), Some([0xf0, 0xf2, _, 0xd6, 0xc1]))
}

/// The text of `data`.
pub fn read(data: &[u8]) -> Result<OasysText, OasysError> {
    if data.len() > MAX_FILE {
        return Err(OasysError::TooLarge);
    }
    let mut count = Counter::default();
    let (form, pages) = if oa2::matches_header(data) {
        (OasysForm::Win, vec![oa2::lines(data, &mut count)?])
    } else if has_online_signature(data) {
        (OasysForm::Online, online_pages(data, &mut count)?)
    } else {
        return Err(OasysError::NotOasys);
    };
    if pages.iter().flatten().all(|line| line.trim_matches([' ', '\u{3000}', '\u{fffd}']).is_empty()) {
        return Err(OasysError::Damaged);
    }
    Ok(OasysText { form, pages, unsupported: count.unsupported })
}

/// A document of the text: a paragraph a line in a fixed-width font (the lines keep their columns: frames and spaces line up), a page break where the
/// document has one.
pub fn open(text: &OasysText) -> Result<Opened, String> {
    let bytes = crate::blank_file(Kind::Document).map_err(|error| error.to_string())?;
    let mut opened = crate::open(bytes).map_err(|error| error.to_string())?;
    let flow = opened.presentation.flow.as_mut().ok_or("no document")?;
    let mut body = Vec::new();
    for (page_index, page) in text.pages.iter().enumerate() {
        for (line_index, line) in page.iter().enumerate() {
            body.push(paragraph(body.len() as u32 + 1, line.clone(), page_index > 0 && line_index == 0));
        }
    }
    std::sync::Arc::make_mut(flow).body = body;
    Ok(opened)
}

fn paragraph(id: u32, text: String, page_break: bool) -> Block {
    let style = FlowRunStyle { font: Some("MS Gothic".into()), east_asian_font: Some("MS Gothic".into()), h_ansi_font: Some("MS Gothic".into()), ..Default::default() };
    Block::Paragraph(FlowParagraph {
        id,
        runs: vec![FlowRun::new(FlowRunKind::Text(text), style)],
        page_break_before: page_break,
        direct: ParaFormat { page_break_before: page_break.then_some(true), before: Some(0), after: Some(0), auto_space_letters: Some(false), auto_space_digits: Some(false), ..Default::default() },
        ..Default::default()
    })
}

/// The lines and characters so far, and the characters shown as U+FFFD; the limits are checked as they grow.
#[derive(Default)]
struct Counter {
    lines: usize,
    chars: usize,
    unsupported: usize,
}

impl Counter {
    fn line(&mut self, line: &str) -> Result<(), OasysError> {
        self.lines += 1;
        self.chars += line.chars().count();
        if self.lines > MAX_LINES || self.chars > MAX_CHARS {
            return Err(OasysError::TooLarge);
        }
        self.unsupported += line.chars().filter(|&c| c == '\u{fffd}').count();
        Ok(())
    }
}

fn online_pages(data: &[u8], count: &mut Counter) -> Result<Vec<Vec<String>>, OasysError> {
    let body = data.get(BODY_OFFSET..).ok_or(OasysError::Damaged)?;
    if body.is_empty() || body.len() % BLOCK_BYTES != 0 {
        return Err(OasysError::Damaged);
    }
    let columns = usize::from(data[COLUMNS_OFFSET]);
    if !(10..=200).contains(&columns) || data[COLUMNS_OFFSET + 1] != data[COLUMNS_OFFSET] {
        return Err(OasysError::Damaged);
    }
    let text_bytes = columns * 2;
    let mut pages = Vec::new();
    let mut page = Vec::new();
    for block in body.chunks_exact(BLOCK_BYTES) {
        let records = block.chunks_exact(text_bytes + LINE_ATTRIBUTES);
        if records.remainder().iter().any(|&byte| byte != 0) {
            return Err(OasysError::Damaged);
        }
        for record in records {
            if record.iter().all(|&byte| byte == 0) {
                continue;
            }
            let (text, attributes) = record.split_at(text_bytes);
            let page_break = match attributes {
                [0, 0, 0, 0, 0] => false,
                [0x81, 0, 0, 0, 0] => true,
                _ => return Err(OasysError::Damaged),
            };
            let line = online_line(text);
            count.line(&line)?;
            page.push(line);
            if page_break {
                pages.push(std::mem::take(&mut page));
            }
        }
    }
    if !page.is_empty() {
        pages.push(page);
    }
    Ok(pages)
}

/// A line of OASYS online: two bytes a column. Both high bits clear: a JIS X 0208 code (`2F22` ends the line, `2F24` and `2F25` are a full-width
/// space); the second's set and the first's clear: two half-width ASCII characters (`_` second fills the column).
fn online_line(bytes: &[u8]) -> String {
    let mut text = String::new();
    for pair in bytes.chunks_exact(2) {
        let (high, low) = (pair[0] & 0x7f, pair[1] & 0x7f);
        match (pair[0] & 0x80, pair[1] & 0x80, high, low) {
            (0, 0, 0x2f, 0x22) | (0, 0, 0, 0) => break,
            (0, 0, 0x2f, 0x24 | 0x25) => text.push('\u{3000}'),
            (0, 0x80, 0x20..=0x7e, 0x20..=0x7e) => {
                text.push(char::from(high));
                if low != b'_' {
                    text.push(char::from(low));
                }
            }
            (_, 0, 0x21..=0x7e, 0x21..=0x7e) => text.push(jis0208(high, low).unwrap_or('\u{fffd}')),
            _ => text.push('\u{fffd}'),
        }
    }
    text.truncate(text.trim_end_matches([' ', '\u{3000}']).len());
    text
}

/// The character of a JIS X 0208 code (row and cell bytes 0x21..0x7e), from Unicode's table; `None` for a code the table has not.
fn jis0208(high: u8, low: u8) -> Option<char> {
    static TABLE: OnceLock<Vec<u32>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = vec![0u32; 94 * 94];
        for line in include_str!("../data/oasys/JIS0208.TXT").lines().filter(|l| l.starts_with("0x")) {
            let mut columns = line.split('\t');
            let (_sjis, Some(jis), Some(unicode)) = (columns.next(), columns.next(), columns.next()) else { continue };
            let (Ok(jis), Ok(unicode)) = (u32::from_str_radix(jis.trim_start_matches("0x"), 16), u32::from_str_radix(unicode.trim_start_matches("0x"), 16)) else { continue };
            let (row, cell) = ((jis >> 8) as usize, (jis & 0xff) as usize);
            if (0x21..=0x7e).contains(&row) && (0x21..=0x7e).contains(&cell) {
                table[(row - 0x21) * 94 + (cell - 0x21)] = unicode;
            }
        }
        table
    });
    let code = table[(usize::from(high) - 0x21) * 94 + (usize::from(low) - 0x21)];
    (code != 0).then(|| char::from_u32(code)).flatten()
}

/// Fujitsu's own codes of `form` that real files show (`data/oasys/observed.tsv`).
fn observed(form: &str, code: u16) -> Option<char> {
    static TABLE: OnceLock<Vec<(String, u16, char)>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            include_str!("../data/oasys/observed.tsv")
                .lines()
                .skip(1)
                .filter_map(|line| {
                    let mut columns = line.split('\t');
                    let (Some(form), Some(code), Some(ch)) = (columns.next(), columns.next(), columns.next()) else { return None };
                    Some((form.to_string(), u16::from_str_radix(code, 16).ok()?, ch.chars().next()?))
                })
                .collect()
        })
        .iter()
        .find(|(f, c, _)| f == form && *c == code)
        .map(|(_, _, ch)| *ch)
}

#[cfg(test)]
mod tests;
