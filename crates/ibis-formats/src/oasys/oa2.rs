// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OASYS/Win's combined file (`.oa2`), as prty001.oa2 and prty002.oa2 have it: a 4-byte header (`F1 10 80 00`), then sections, each `F7 7E 80 00`, a
//! descriptor record (`F1 11` and a big-endian 16-bit length) whose first field (`F4 00`) names the section (`1OAS2FMT` formats, `1OAS2GRP` drawings,
//! `5DOSTXT` the text: a digit and EBCDIC letters), `F1 04 80 00`, the payload in records (`F0 04` and a length) and padding (`F0 00 00 00`). The text is
//! CP932 with CRLF and DOS's end of file (`1A`); a character may be split between two records.

use super::{observed, Counter, OasysError};

const HEADER: &[u8] = &[0xf1, 0x10, 0x80, 0x00];
const SECTION: &[u8] = &[0xf7, 0x7e, 0x80, 0x00];
const PAYLOAD: &[u8] = &[0xf1, 0x04, 0x80, 0x00];
const DOS_TEXT: &[u8] = &[0x35, 0xc4, 0xd6, 0xe2, 0xe3, 0xe7, 0xe3, 0x40, 0x40];
/// The most sections (the design's D9 caps the records at a million).
const MAX_SECTIONS: usize = 1_000_000;

pub(super) fn matches_header(data: &[u8]) -> bool {
    data.strip_prefix(HEADER).is_some_and(|body| body.starts_with(SECTION))
}

pub(super) fn lines(data: &[u8], count: &mut Counter) -> Result<Vec<String>, OasysError> {
    let mut remaining = data.strip_prefix(HEADER).ok_or(OasysError::NotOasys)?;
    let mut text = None;
    let mut sections = 0;
    while !remaining.is_empty() {
        sections += 1;
        if sections > MAX_SECTIONS {
            return Err(OasysError::TooLarge);
        }
        remaining = remaining.strip_prefix(SECTION).ok_or(OasysError::Damaged)?;
        let mut descriptor = record(&mut remaining, [0xf1, 0x11])?;
        let is_text = record(&mut descriptor, [0xf4, 0x00])? == DOS_TEXT;
        remaining = remaining.strip_prefix(PAYLOAD).ok_or(OasysError::Damaged)?;
        if !remaining.starts_with(&[0xf0, 0x04]) || (is_text && text.is_some()) {
            return Err(OasysError::Damaged);
        }
        let mut payload = Vec::new();
        while remaining.starts_with(&[0xf0, 0x04]) {
            let chunk = record(&mut remaining, [0xf0, 0x04])?;
            if is_text {
                payload.extend_from_slice(chunk);
            }
        }
        if is_text {
            text = Some(payload);
        }
        while let Some(rest) = remaining.strip_prefix(&[0xf0, 0x00, 0x00, 0x00]) {
            remaining = rest;
        }
    }
    let text = text.ok_or(OasysError::Damaged)?;
    let body = text.strip_suffix(&[0x1a]).ok_or(OasysError::Damaged)?;
    if body.contains(&0x1a) {
        return Err(OasysError::Damaged);
    }
    let body = body.strip_suffix(b"\r\n").unwrap_or(body);
    let mut lines = Vec::new();
    for line in body.split(|&byte| byte == b'\n') {
        let line = decode_line(line.strip_suffix(b"\r").unwrap_or(line));
        count.line(&line)?;
        lines.push(line);
    }
    Ok(lines)
}

/// A record `tag`, a big-endian 16-bit length and that many bytes.
fn record<'a>(remaining: &mut &'a [u8], tag: [u8; 2]) -> Result<&'a [u8], OasysError> {
    let [high, low, rest @ ..] = remaining.strip_prefix(&tag).ok_or(OasysError::Damaged)? else {
        return Err(OasysError::Damaged);
    };
    let (record, tail) = rest.split_at_checked(usize::from(u16::from_be_bytes([*high, *low]))).ok_or(OasysError::Damaged)?;
    *remaining = tail;
    Ok(record)
}

// Two wrappers around text in both files (their properties are not known): `EF C0 32` .. `EF C0 33` around a star, and `EF C0 A2` with three `EF CC`
// properties .. `EF C0 C1` around words. The text inside stays; only these exact bytes are taken as wrappers.
const STYLED_START: &[u8] = b"\xef\xc0\xa2\xef\xcc05\x27\x22 \xef\xcc05b\x22 \xef\xcc05b\x24 ";
const STYLED_END: &[u8] = b"\xef\xc0\xc1";
const SYMBOL_START: &[u8] = b"\xef\xc02";
const SYMBOL_END: &[u8] = b"\xef\xc03";

fn decode_line(mut bytes: &[u8]) -> String {
    let last_style_end = bytes.windows(STYLED_END.len()).rposition(|window| window == STYLED_END).map_or(usize::MAX, |offset| bytes.len() - offset);
    let mut styled = false;
    let mut text = String::new();
    while let [first, rest @ ..] = bytes {
        if !styled && bytes.len() > last_style_end && let Some(body) = bytes.strip_prefix(STYLED_START) {
            styled = true;
            bytes = body;
            continue;
        }
        if styled && let Some(tail) = bytes.strip_prefix(STYLED_END) {
            styled = false;
            bytes = tail;
            continue;
        }
        if let Some(body) = bytes.strip_prefix(SYMBOL_START)
            && let [0x81, symbol @ (0x99 | 0x9a), tail @ ..] = body
            && let Some(tail) = tail.strip_prefix(SYMBOL_END)
        {
            text.push(if *symbol == 0x99 { '☆' } else { '★' });
            bytes = tail;
            continue;
        }
        let double = matches!((*first, rest.first()), (0x81..=0x9f | 0xe0..=0xfc, Some(0x40..=0x7e | 0x80..=0xfc)));
        let end = if double { 2 } else { 1 };
        if let Some(ch) = double.then(|| observed("oa2", u16::from_be_bytes([bytes[0], bytes[1]]))).flatten() {
            text.push(ch);
        } else if first.is_ascii_control() && *first != b'\t' {
            text.push('\u{fffd}');
        } else if let Some(decoded) = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(&bytes[..end]) {
            text.push_str(&decoded);
        } else {
            text.push('\u{fffd}');
        }
        bytes = &bytes[end..];
    }
    text.truncate(text.trim_end_matches([' ', '\u{3000}']).len());
    text
}
