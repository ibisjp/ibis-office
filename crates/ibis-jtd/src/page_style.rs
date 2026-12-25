// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290: Ichitaro's page styles (ページスタイル), the `PageLayoutStyle` stream, and the one the body is set with.
//!
//! Ichitaro sets the body's pages with a page style where the body's text opens with the record of class 0x20 `[0, 16, N, 0, 1]`: the
//! N-th page style (counted from 1). Its paper, margins, lines a page, characters a line and size of the text take the place of the document
//! style's (書式→文書スタイル): 法務局 001188748 shows 12.0 pt, 36 lines and margins of 25 mm left and right in its 文書スタイル, and its
//! body is set (in Ichitaro's PDF) with 10.44 pt text, 48 lines and a 20 mm left margin, its page style 3's values.
//!
//! The stream: "SsmgV.01" and a header, then at 0x100·k + 0x14 a style: `44 44`, a u16 length L of what follows, a u16 count n and n UTF-16
//! units of its name (ﾍﾟｰｼﾞｽﾀｲﾙ1 and a 0), then records (a u16 tag, a u16 length, the value) to a tag 0xffff. The records 0x40xx are the
//! counterparts of the document style's 0x10xx (`DocumentViewStyles`), read the same way: a mask, and a field for each bit set, in the order
//! of the bits. What the corpus shows of them (`tasks/doc/test-design/K0290-page-style.md` P2):
//! - 0x4001 (0x1001, the paper): bit 0 two bytes, bits 1 and 2 the width and height (u32, 1/100 mm). Style 1 of 001188748, named "A4 横方向"
//!   in the record, is 29700 × 21000; its style 2, "A4 縦方向", 21000 × 29700; okhotsk's Letter 21587 × 27936.
//! - 0x4002 (0x1002, the margins): bit 0 two bytes, bits 1 and 2 one byte each, bits 3 to 7 a u16 each (1/100 mm): top, bottom, left, right
//!   and a value not read (30 mm in all the styles of the form fe; 0x1002 has it at its bit 7 too). The masks met are fe (法務局, iburimoderu,
//!   fukushima, …: `fe 80 00 | 03e8 0258 07d0 07d0 0bb8`, margins 10, 6, 20, 20 mm, the PDF's text starting 56.7 pt = 20 mm from the left)
//!   and ff (saitama: `ff 00 00 80 00 | 07d0 04b0 0578 03e8 03e8`). Bits 1 and 2 are only met together, so how their two bytes part is not
//!   known; the u16s after them do not depend on it.
//! - 0x4006 (0x1006, the text): two bytes (00 00, 01 01 and 03 00 are met), then the mask of 0x1006, its bit 0 the size (u32, 1/100 mm):
//!   3.70 mm = 10.49 pt (Ichitaro's PDF: 10.44, in its 0.12 pt steps).
//! - 0x4008 (0x100d, the lines): bit 0 one byte, bit 1 the lines a page (u16): 48 for 001188748's style 3, its PDF's lines being
//!   (297 − 10 − 6 mm) / 48 = 16.59 pt apart.
//! - 0x400a (0x100b, the characters): bit 0 one byte, bit 1 two bytes, bit 2 one byte, bit 3 two bytes, bit 4 one byte, bit 5 two bytes,
//!   bit 6 one byte, bit 7 the characters a line (u16), as 0x100b (K0290 `K0290-0x400a-and-prop18.md` R1: copies b01..b05 of saitama 11800
//!   PLS#4 confirm `mask = 0xff` skips 2 bytes each for bits 3 and 5 and reads `columns = 0x009a = 154` at bit 7).
//!
//! A field not read leaves the document style's value.

use crate::decode::{DecodedText, RecordKind};

/// What a page style sets; `None` leaves the document style's value.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PageStyle {
    /// Width and height, in 1/100 mm.
    pub paper: Option<(u32, u32)>,
    /// Top, bottom, left and right, in 1/100 mm.
    pub margins: [Option<u16>; 4],
    pub lines: Option<u16>,
    pub columns: Option<u16>,
    /// The size of the text, in 1/100 mm.
    pub size: Option<u32>,
    /// K0290 (`K0290-overlap-cell-and-0x4006-font.md` R2, copy `ib03`): default kana/kanji font
    /// table index from `0x4006` (`inner & 2 != 0`, matching `DocumentViewStyles 0x1006`).
    pub font: Option<u16>,
    /// Line-gap mode from `0x400a` (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R2):
    /// `None` = `0x400a` absent (inherit document), `Some(None)` = `0x400a` present with `b6 != 1` or unknown `b0` (equal division),
    /// `Some(Some(gap))` = `b6 == 1` line gap (`Mm100` for `b0 == 1`, `Permille` for `b0 == 0` / absent).
    pub line_gap: Option<Option<crate::LineGap>>,
    /// Footer/page-number setting from `0x3106` (`K0290-footer-page-number.md` R1):
    /// `None` = `0x3106` absent (inherit document), `Some(None)` = explicitly OFF, `Some(Some(dist_mm100))` = ON with bottom distance in 1/100 mm.
    pub footer: Option<Option<u16>>,
    /// Explicit footer font size from `0x3104` in 1/100 mm (`None` = inherit document).
    pub footer_size: Option<u32>,
}

/// The number (from 1) of the page style the text opens with: its first record, before any text, being of class 0x20 and `[0, 16, N, 0, 1]`.
///
/// The same record later in the text (police 01 and 09 of Hokkaido, after their first page's text; saitama 11758, 11790 and 11800, after
/// their cover) does not set the first page: Ichitaro's PDFs of those draw it with the document style (police 09: lines 14.7 pt apart, its
/// document style's, not the 16.7 pt of its style 11). Where that record starts pages of its own is not read.
pub(crate) fn body_page_style(text: &DecodedText) -> Option<usize> {
    let record = match &text.records.first()?.kind {
        RecordKind::Record { class: 0x20, payload } => payload.clone(),
        _ => return None,
    };
    match text.units.get(record)? {
        [0, 16, n, 0, 1] if *n > 0 => Some(usize::from(*n)),
        _ => None,
    }
}

/// The records of each page style of the stream, in order.
fn styles(data: &[u8]) -> Vec<Vec<(u16, &[u8])>> {
    let mut found = Vec::new();
    if !data.starts_with(b"SsmgV.01") {
        return found;
    }
    let mut slot = 0x114;
    while slot + 4 <= data.len() {
        if data[slot..slot + 2] != [0x44, 0x44] {
            slot += 0x100;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([data[slot + 2], data[slot + 3]]));
        let end = (slot + 4 + length).min(data.len());
        found.push(style_records(&data[slot + 4..end]).unwrap_or_default());
        // The next style starts at the next 0x100·k + 0x14 past this one.
        slot = (end + 0xff - 0x14) / 0x100 * 0x100 + 0x14;
    }
    found
}

fn style_records(data: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let units = usize::from(u16::from_be_bytes(data.get(..2)?.try_into().ok()?));
    let mut at = 2 + 2 * units;
    let mut records = Vec::new();
    while at + 2 <= data.len() {
        let tag = u16::from_be_bytes([data[at], data[at + 1]]);
        if tag == 0xffff {
            return Some(records);
        }
        let len = usize::from(u16::from_be_bytes(data.get(at + 2..at + 4)?.try_into().ok()?));
        records.push((tag, data.get(at + 4..at + 4 + len)?));
        at += 4 + len;
    }
    None
}

/// The fields of `mask` in `value` from `at`: for each bit set, from bit 0, the field's bytes (`sizes[bit]`). `None` where a bit set has no
/// known size (0) or the value ends first.
fn fields<'a>(value: &'a [u8], mut at: usize, mask: u8, sizes: [usize; 8]) -> Option<[Option<&'a [u8]>; 8]> {
    let mut out = [None; 8];
    for (bit, size) in sizes.iter().enumerate() {
        if mask & (1 << bit) == 0 {
            continue;
        }
        if *size == 0 {
            return None;
        }
        out[bit] = Some(value.get(at..at + size)?);
        at += size;
    }
    Some(out)
}

fn be(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |n, b| n << 8 | u32::from(*b))
}

/// The page style's fields, from its records.
pub(crate) fn read_style(records: &[(u16, &[u8])]) -> PageStyle {
    let mut style = PageStyle::default();
    for (tag, value) in records {
        let Some(&mask) = value.first() else { continue };
        match tag {
            0x4001 => {
                // Only the first three bits are known; the fields after them are not read.
                if let Some(f) = fields(value, 1, mask & 0x07, [2, 4, 4, 0, 0, 0, 0, 0]) {
                    if let (Some(w), Some(h)) = (f[1], f[2]) {
                        let (w, h) = (be(w), be(h));
                        if (1_000..=200_000).contains(&w) && (1_000..=200_000).contains(&h) {
                            style.paper = Some((w, h));
                        }
                    }
                }
            }
            0x4002 => {
                if let Some(f) = fields(value, 1, mask, [2, 1, 1, 2, 2, 2, 2, 2]) {
                    for (side, bit) in [3, 4, 5, 6].into_iter().enumerate() {
                        style.margins[side] = f[bit].map(|v| be(v) as u16);
                    }
                }
            }
            0x4006 => {
                if let Some(&inner) = value.get(2) {
                    if let Some(size) = fields(value, 3, inner & 1, [4, 0, 0, 0, 0, 0, 0, 0]).and_then(|f| f[0]) {
                        let size = be(size);
                        if (35..=35_278).contains(&size) {
                            style.size = Some(size);
                        }
                    }
                    if let Some(body) = value.get(3..) {
                        style.font = crate::parse_0x1006_font_index(inner, body);
                    }
                }
            }
            0x4008 => {
                if let Some(lines) = fields(value, 1, mask & 0x03, [1, 2, 0, 0, 0, 0, 0, 0]).and_then(|f| f[1]) {
                    let lines = be(lines) as u16;
                    if (2..=500).contains(&lines) {
                        style.lines = Some(lines);
                    }
                }
            }
            0x400a => {
                style.line_gap = Some(crate::parse_line_gap(value));
                if let Some(columns) = fields(value, 1, mask, [1, 2, 1, 2, 1, 2, 1, 2]).and_then(|f| f[7]) {
                    let columns = be(columns) as u16;
                    if (2..=2000).contains(&columns) {
                        style.columns = Some(columns);
                    }
                }
            }
            0x3104 => {
                if let Some(size) = crate::parse_footer_size_mm100(value) {
                    style.footer_size = Some(size);
                }
            }
            0x3106 => {
                if let Some(spec) = crate::parse_footer_3106(value) {
                    style.footer = Some(spec);
                }
            }
            _ => {}
        }
    }
    style
}

/// The N-th (from 1) page style of the `PageLayoutStyle` stream.
pub(crate) fn page_style(data: &[u8], n: usize) -> Option<PageStyle> {
    let all = styles(data);
    Some(read_style(all.get(n.checked_sub(1)?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn page_style_fields_follow_their_masks() {
        // 法務局 001188748's style 3 (the form fe of 0x4002, Ichitaro's PDF: 10.44 pt text, 48 lines, 20 mm left margin).
        let margins = hex("fe 80 00 03 e8 02 58 07 d0 07 d0 0b b8 00 3d 00 00 00 02 bc");
        let paper = hex("3f 00 00 00 00 52 08 00 00 74 04 00 00 01 00 00 00 b0");
        let size = hex("00 00 c1 00 00 01 72 80 00 00 3f 00 00 53 00 64");
        let lines = hex("03 01 00 30");
        let columns = hex("c3 00 03 74 00 00 50 40 01 00");
        let style = read_style(&[(0x4001, &paper), (0x4002, &margins), (0x4006, &size), (0x4008, &lines), (0x400a, &columns)]);
        assert_eq!(
            style,
            PageStyle {
                paper: Some((21000, 29700)),
                margins: [Some(1000), Some(600), Some(2000), Some(2000)],
                lines: Some(48),
                columns: Some(80),
                size: Some(370),
                font: None,
                line_gap: Some(None),
                footer: None,
                footer_size: None,
            }
        );
        // saitama 11758's (the form ff: two more bytes for bit 0 before the same margins), its 0x4006 with 03 00 and the mask e5, its 0x4001
        // landscape (Letter of okhotsk: 2f).
        let margins = hex("ff 00 00 80 00 07 d0 04 b0 05 78 03 e8 03 e8 00 ff 00 00");
        let size = hex("03 00 e5 00 00 01 72 ff fe 00 00");
        let paper = hex("2f 00 00 00 00 54 53 00 00 6d 20 01 01");
        let columns = hex("ff 01 00 6e 01 00 00 01 00 00 00 00 63");
        let style = read_style(&[(0x4001, &paper), (0x4002, &margins), (0x4006, &size), (0x400a, &columns)]);
        assert_eq!(
            style,
            PageStyle {
                paper: Some((21587, 27936)),
                margins: [Some(2000), Some(1200), Some(1400), Some(1000)],
                lines: None,
                // K0290 (`K0290-0x400a-and-prop18.md` R1): bits 3 and 5 are 2 bytes each; bit 7 is 0x0063 = 99.
                columns: Some(99),
                size: Some(370),
                font: None,
                line_gap: Some(None),
                footer: None,
                footer_size: None,
            }
        );
        // K0290 P2: pref_saitama_lg_jp_11800 PLS#4 (`mask = 0xff`, `columns = 0x009a = 154`) and truncated 0x400a -> None.
        let pls4_11800 = hex("ff 01 00 72 01 00 00 01 00 00 00 00 9a ff 01");
        assert_eq!(read_style(&[(0x400a, &pls4_11800)]).columns, Some(154));
        let truncated_ff = hex("ff 01 00 72 01 00 00 01 00 00 00 00");
        assert_eq!(read_style(&[(0x400a, &truncated_ff)]).columns, None);
        // A mask without a field leaves the value; a value cut short is not read.
        let style = read_style(&[(0x4002, &hex("f8 03 e8 02 58")), (0x4008, &hex("02 00"))]);
        assert_eq!(style, PageStyle::default());
        let style = read_style(&[(0x4002, &hex("e0 07 d0 07 d0 0b b8"))]);
        assert_eq!(style.margins, [None, None, Some(2000), Some(2000)]);
    }

    #[test]
    fn only_a_page_style_record_before_the_text_sets_the_body() {
        use crate::decode::Record;
        let text = |records: Vec<Record>| DecodedText {
            block_size: 0,
            // the record's payload, then a character
            units: vec![0, 16, 3, 0, 1, 0x3042],
            pieces: Vec::new(),
            styles: Vec::new(),
            records,
            diagnostics: Vec::new(),
            undecoded_styles: Vec::new(),
            piece_list_trailer: None,
        };
        let style = || Record { units: 0..5, kind: RecordKind::Record { class: 0x20, payload: 0..5 } };
        let character = || Record { units: 5..6, kind: RecordKind::Text };
        // 法務局 001188748: the record opens the text.
        assert_eq!(body_page_style(&text(vec![style(), character()])), Some(3));
        // police 09: after the first page's text.
        assert_eq!(body_page_style(&text(vec![character(), style()])), None);
        // N = 0 and other payloads are not a page style.
        let mut other = text(vec![style()]);
        other.units[2] = 0;
        assert_eq!(body_page_style(&other), None);
        other.units[2] = 3;
        other.units[4] = 0;
        assert_eq!(body_page_style(&other), None);
    }

    #[test]
    fn page_styles_are_found_by_their_slots_and_the_body_names_one() {
        let name: Vec<u8> = [0x0b_u16, 0xff8d, 0xff9f, 0xff70, 0xff7c, 0xff9e, 0xff7d, 0xff80, 0xff72, 0xff99, 0x31, 0]
            .iter()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        let slot = |lines: u8| {
            let mut body = name.clone();
            body.extend([0x40, 0x08, 0, 4, 3, 1, 0, lines, 0xff, 0xff]);
            let mut out = vec![0x44, 0x44];
            out.extend((body.len() as u16).to_be_bytes());
            out.extend(body);
            out
        };
        let mut data = b"SsmgV.01".to_vec();
        data.resize(0x114, 0);
        data.extend(slot(48));
        data.resize(0x614, 0);
        data.extend(slot(50));
        data.resize(0x900, 0);
        assert_eq!(page_style(&data, 1).unwrap().lines, Some(48));
        assert_eq!(page_style(&data, 2).unwrap().lines, Some(50));
        assert_eq!(page_style(&data, 3), None);
        assert_eq!(page_style(&data, 0), None);
    }
}
