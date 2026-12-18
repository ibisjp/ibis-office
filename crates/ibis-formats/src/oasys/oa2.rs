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

/// Parse an inline `0xEF` formatting control sequence at the start of `bytes` (K0255):
/// - `EF CC <2 ASCII hex digits><payload>`: length-prefixed formatting record (total length after `EF CC` includes the 2 hex length bytes, so `>= 2`).
/// - `EF C0 <1 byte>`: 3-byte formatting/style/symbol control (includes the previously special-cased `EF C0 32`/`33`/`A2`/`C1` wrappers).
/// - `EF AF <3 bytes>`: 5-byte control sequence (e.g. `EF AF B1 37 45` / `EF AF B1 37 46`).
/// - `EF A0` / `A1` / `A2` / `A3` / `A9` / `BF`: 2-byte control codes.
///
/// Returns `Some((consumed_bytes, emit_replacement))` whenever `bytes` starts with `0xEF`.
fn consume_ef_control(bytes: &[u8]) -> Option<(usize, bool)> {
    if bytes.first().copied() != Some(0xef) {
        return None;
    }
    let Some(&second) = bytes.get(1) else {
        // Truncated lone `0xEF` at end of line.
        return Some((1, true));
    };
    match second {
        0xcc => {
            if bytes.len() >= 4
                && let (Some(hi), Some(lo)) = (hex_nibble(bytes[2]), hex_nibble(bytes[3]))
            {
                let total = usize::from((hi << 4) | lo);
                if total >= 2 && 2 + total <= bytes.len() {
                    return Some((2 + total, false));
                }
                if total >= 2 {
                    // Declared length extends past end of line: consume remaining bytes safely with U+FFFD.
                    return Some((bytes.len(), true));
                }
            }
            // Truncated or malformed `EF CC` (non-hex or length < 2): consume `EF CC` safely with U+FFFD.
            Some((2, true))
        }
        0xc0 => {
            if bytes.len() >= 3 {
                Some((3, false))
            } else {
                Some((bytes.len(), true))
            }
        }
        0xaf => {
            if bytes.len() >= 5 {
                Some((5, false))
            } else {
                Some((bytes.len(), true))
            }
        }
        0xa0 | 0xa1 | 0xa2 | 0xa3 | 0xa9 | 0xbf => Some((2, false)),
        0x40..=0x7e | 0x80..=0xfc => Some((2, true)),
        _ => Some((1, true)),
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn decode_line(mut bytes: &[u8]) -> String {
    let mut text = String::new();
    while let [first, rest @ ..] = bytes {
        if let Some((consumed, replace)) = consume_ef_control(bytes) {
            if replace {
                text.push('\u{fffd}');
            }
            bytes = &bytes[consumed..];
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
