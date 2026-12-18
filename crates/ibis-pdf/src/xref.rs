// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! PDF cross-reference (`xref` table & XRef stream) and revision history parser.

use std::collections::{HashMap, HashSet};

use crate::cos::{
    CosDict, CosObj, Lexer, StreamData, Token, find_bytes, is_whitespace, parse_indirect_object,
};
use crate::{Error, Result};

/// A single entry in a PDF cross-reference section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrefEntry {
    InUse { offset: usize, generation: u16 },
    Compressed { obj_stm_num: u32, index: u16 },
    Free { next_free: u32, generation: u16 },
}

/// One revision (save / incremental update) in a PDF's history.
#[derive(Clone, Debug)]
pub struct Revision {
    /// 0 for initial save, 1.. for each incremental update.
    pub index: usize,
    pub xref_offset: usize,
    /// Byte offset right after this revision's `%%EOF` marker (plus optional single EOL).
    pub eof_offset: usize,
    pub trailer: CosDict,
    pub entries: HashMap<u32, XrefEntry>,
}

/// Parse all revisions from oldest (index 0) to newest (last) by walking `/Prev`.
pub(crate) fn parse_revisions(raw: &[u8]) -> Result<Vec<Revision>> {
    let (latest_xref, latest_eof) = find_last_startxref(raw)?;
    let mut visited = HashSet::new();
    let mut rev_chain: Vec<(usize, usize, CosDict, HashMap<u32, XrefEntry>)> = Vec::new();

    let mut next_xref = Some((latest_xref, Some(latest_eof)));
    while let Some((xref_offset, known_eof)) = next_xref {
        if !visited.insert(xref_offset) {
            return Err(Error::new("cyclic /Prev chain in PDF xref"));
        }
        let (trailer, mut entries, section_end) = parse_xref_section(raw, xref_offset)?;

        // If hybrid PDF specifies /XRefStm, merge its compressed entries too.
        if let Some(xref_stm_off) = trailer.get_int(b"XRefStm").filter(|&o| o >= 0) {
            let stm_off = xref_stm_off as usize;
            if visited.insert(stm_off)
                && let Ok((_, stm_entries, _)) = parse_xref_stream(raw, stm_off)
            {
                for (num, entry) in stm_entries {
                    entries.entry(num).or_insert(entry);
                }
            }
        }

        let eof_offset = match known_eof {
            Some(off) => off,
            None => find_next_eof(raw, section_end).unwrap_or(section_end),
        };

        let prev = trailer
            .get_int(b"Prev")
            .filter(|&p| p >= 0)
            .map(|p| (p as usize, None));

        rev_chain.push((xref_offset, eof_offset, trailer, entries));
        next_xref = prev;
    }

    rev_chain.reverse();
    Ok(rev_chain
        .into_iter()
        .enumerate()
        .map(
            |(index, (xref_offset, eof_offset, trailer, entries))| Revision {
                index,
                xref_offset,
                eof_offset,
                trailer,
                entries,
            },
        )
        .collect())
}

fn find_last_startxref(raw: &[u8]) -> Result<(usize, usize)> {
    let tail_start = raw.len().saturating_sub(2048);
    let tail = &raw[tail_start..];
    let rel_pos = tail
        .windows(b"startxref".len())
        .rposition(|w| w == b"startxref")
        .ok_or_else(|| Error::new("missing startxref near end of PDF"))?;
    let pos = tail_start + rel_pos + b"startxref".len();
    let mut lexer = Lexer::new(raw, pos);
    let Token::Obj(CosObj::Int(offset)) = lexer.next_token()? else {
        return Err(Error::new("invalid offset after startxref"));
    };
    if offset < 0 || (offset as usize) >= raw.len() {
        return Err(Error::new("startxref offset out of bounds"));
    }
    let eof_offset = find_next_eof(raw, lexer.pos).unwrap_or(raw.len());
    Ok((offset as usize, eof_offset))
}

fn find_next_eof(raw: &[u8], from: usize) -> Option<usize> {
    let p = find_bytes(raw, b"%%EOF", from)?;
    let mut end = p + b"%%EOF".len();
    if raw.get(end) == Some(&b'\r') {
        end += 1;
    }
    if raw.get(end) == Some(&b'\n') {
        end += 1;
    }
    Some(end)
}

fn parse_xref_section(
    raw: &[u8],
    offset: usize,
) -> Result<(CosDict, HashMap<u32, XrefEntry>, usize)> {
    let mut lexer = Lexer::new(raw, offset);
    lexer.skip_ws();
    if raw
        .get(lexer.pos..)
        .is_some_and(|s| s.starts_with(b"xref"))
    {
        parse_xref_table(raw, lexer.pos)
    } else {
        parse_xref_stream(raw, offset)
    }
}

fn parse_xref_table(
    raw: &[u8],
    xref_pos: usize,
) -> Result<(CosDict, HashMap<u32, XrefEntry>, usize)> {
    let mut lexer = Lexer::new(raw, xref_pos + 4);
    let mut entries = HashMap::new();

    loop {
        lexer.skip_ws();
        if raw
            .get(lexer.pos..)
            .is_some_and(|s| s.starts_with(b"trailer"))
        {
            lexer.pos += b"trailer".len();
            break;
        }
        let Token::Obj(CosObj::Int(start_num)) = lexer.next_token()? else {
            return Err(Error::new("expected subsection start object number in xref"));
        };
        let Token::Obj(CosObj::Int(count)) = lexer.next_token()? else {
            return Err(Error::new("expected subsection count in xref"));
        };
        if start_num < 0 || count < 0 {
            return Err(Error::new("negative xref subsection range"));
        }
        for i in 0..(count as u32) {
            let Token::Obj(CosObj::Int(field1)) = lexer.next_token()? else {
                return Err(Error::new("expected offset in xref entry"));
            };
            let Token::Obj(CosObj::Int(field2)) = lexer.next_token()? else {
                return Err(Error::new("expected generation in xref entry"));
            };
            let Token::Keyword(flag) = lexer.next_token()? else {
                return Err(Error::new("expected 'n' or 'f' in xref entry"));
            };
            let obj_num = start_num as u32 + i;
            let generation = (field2.clamp(0, u16::MAX as i64)) as u16;
            let entry = if flag == b"n" {
                XrefEntry::InUse {
                    offset: field1.max(0) as usize,
                    generation,
                }
            } else {
                XrefEntry::Free {
                    next_free: field1.max(0) as u32,
                    generation,
                }
            };
            entries.insert(obj_num, entry);
        }
    }

    let Token::Obj(CosObj::Dict(trailer)) = lexer.next_token()? else {
        return Err(Error::new("expected trailer dictionary after xref"));
    };
    Ok((trailer, entries, lexer.pos))
}

fn parse_xref_stream(
    raw: &[u8],
    offset: usize,
) -> Result<(CosDict, HashMap<u32, XrefEntry>, usize)> {
    let (_, obj) = parse_indirect_object(raw, offset, 0)?;
    let CosObj::Stream { dict, data } = obj else {
        return Err(Error::new("expected XRef stream object"));
    };
    if dict.get_name(b"Type") != Some(b"XRef") {
        return Err(Error::new("stream at xref offset is not /Type /XRef"));
    }

    let decoded = decode_stream_bytes(&dict, &data, raw)?;
    let w_arr = dict
        .get_array(b"W")
        .ok_or_else(|| Error::new("XRef stream missing /W array"))?;
    if w_arr.len() != 3 {
        return Err(Error::new("XRef stream /W must have 3 elements"));
    }
    let w: [usize; 3] = [
        w_arr[0].as_int().unwrap_or(0).max(0) as usize,
        w_arr[1].as_int().unwrap_or(0).max(0) as usize,
        w_arr[2].as_int().unwrap_or(0).max(0) as usize,
    ];
    if w.iter().any(|&x| x > 8) {
        return Err(Error::new("XRef stream /W field width exceeds 8 bytes"));
    }
    let entry_len = w[0] + w[1] + w[2];
    if entry_len == 0 {
        return Err(Error::new("XRef stream entry width is 0"));
    }

    let size = dict.get_int(b"Size").unwrap_or(0).max(0) as u32;
    let index_pairs: Vec<(u32, u32)> = match dict.get_array(b"Index") {
        Some(arr) => arr
            .chunks_exact(2)
            .map(|c| {
                (
                    c[0].as_int().unwrap_or(0).max(0) as u32,
                    c[1].as_int().unwrap_or(0).max(0) as u32,
                )
            })
            .collect(),
        None => vec![(0, size)],
    };

    let mut entries = HashMap::new();
    let mut cursor = 0usize;
    for (start_num, count) in index_pairs {
        for i in 0..count {
            if cursor + entry_len > decoded.len() {
                break;
            }
            let slice = &decoded[cursor..cursor + entry_len];
            cursor += entry_len;

            let f0 = if w[0] == 0 {
                1
            } else {
                read_be_uint(&slice[..w[0]])
            };
            let f1 = read_be_uint(&slice[w[0]..w[0] + w[1]]);
            let f2 = read_be_uint(&slice[w[0] + w[1]..]);

            let Some(obj_num) = start_num.checked_add(i) else {
                break;
            };
            let entry = match f0 {
                0 => XrefEntry::Free {
                    next_free: f1 as u32,
                    generation: f2 as u16,
                },
                1 => XrefEntry::InUse {
                    offset: f1 as usize,
                    generation: f2 as u16,
                },
                2 => XrefEntry::Compressed {
                    obj_stm_num: f1 as u32,
                    index: f2 as u16,
                },
                _ => continue,
            };
            entries.insert(obj_num, entry);
        }
    }

    let section_end = match data {
        StreamData::RawSlice { range, .. } => range.end,
        StreamData::Owned { .. } => offset,
    };
    let eof_search = find_bytes(raw, b"endobj", section_end).unwrap_or(section_end);
    // Skip whitespace just past endobj
    let mut end_pos = eof_search;
    while raw.get(end_pos).is_some_and(|&b| !is_whitespace(b)) {
        end_pos += 1;
    }
    Ok((dict, entries, end_pos))
}

fn read_be_uint(bytes: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in bytes {
        v = (v << 8) | u64::from(b);
    }
    v
}

/// Maximum bytes produced by a single stream decompression filter (128 MiB; guards against decompression bombs).
const MAX_DECODED_STREAM_BYTES: usize = 128 * 1024 * 1024;

/// Decode stream bytes for supported PDF filters (`/FlateDecode`, `/ASCIIHexDecode`, `/ASCII85Decode`,
/// `/LZWDecode`, `/RunLengthDecode`) and predictors (TIFF Predictor 2 and PNG predictors 10..=15).
pub(crate) fn decode_stream_bytes(
    dict: &CosDict,
    data: &StreamData,
    raw: &[u8],
) -> Result<Vec<u8>> {
    let encoded_flag = match data {
        StreamData::RawSlice { encoded, .. } | StreamData::Owned { encoded, .. } => *encoded,
    };
    let slice: &[u8] = match data {
        StreamData::RawSlice { range, .. } => raw
            .get(range.clone())
            .ok_or_else(|| Error::new("stream range out of bounds"))?,
        StreamData::Owned { bytes, .. } => bytes.as_slice(),
    };
    if !encoded_flag {
        return Ok(slice.to_vec());
    }

    let filters: Vec<&[u8]> = match dict.get(b"Filter") {
        None | Some(CosObj::Null) => return Ok(slice.to_vec()),
        Some(CosObj::Name(n)) => vec![n.as_slice()],
        Some(CosObj::Array(arr)) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                match item {
                    CosObj::Name(n) => out.push(n.as_slice()),
                    _ => return Err(Error::new("unsupported /Filter array entry")),
                }
            }
            out
        }
        _ => return Err(Error::new("unsupported /Filter type")),
    };

    let mut current = slice.to_vec();
    for (idx, filter) in filters.into_iter().enumerate() {
        let parms = decode_parms_for(dict, idx)?;
        match filter {
            b"FlateDecode" | b"Fl" => {
                current = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&current, MAX_DECODED_STREAM_BYTES)
                    .or_else(|_| miniz_oxide::inflate::decompress_to_vec_with_limit(&current, MAX_DECODED_STREAM_BYTES))
                    .map_err(|_| Error::new("FlateDecode decompression failed"))?;
                if let Some(parms) = parms {
                    current = apply_predictor(&current, parms)?;
                }
            }
            b"ASCIIHexDecode" | b"AHx" => {
                current = decode_ascii_hex(&current, MAX_DECODED_STREAM_BYTES)?;
            }
            b"ASCII85Decode" | b"A85" => {
                current = decode_ascii85(&current, MAX_DECODED_STREAM_BYTES)?;
            }
            b"LZWDecode" | b"LZW" => {
                let early_change = parms.and_then(|p| p.get_int(b"EarlyChange")).unwrap_or(1) != 0;
                current = decode_lzw(&current, early_change, MAX_DECODED_STREAM_BYTES)?;
                if let Some(parms) = parms {
                    current = apply_predictor(&current, parms)?;
                }
            }
            b"RunLengthDecode" | b"RL" => {
                current = decode_run_length(&current, MAX_DECODED_STREAM_BYTES)?;
            }
            other => {
                return Err(Error::new(format!(
                    "unsupported stream filter: {}",
                    String::from_utf8_lossy(other)
                )));
            }
        }
    }

    Ok(current)
}

fn decode_parms_for<'a>(dict: &'a CosDict, idx: usize) -> Result<Option<&'a CosDict>> {
    match dict.get(b"DecodeParms") {
        None | Some(CosObj::Null) => Ok(None),
        Some(CosObj::Dict(d)) => Ok(Some(d)),
        Some(CosObj::Array(arr)) => match arr.get(idx) {
            None | Some(CosObj::Null) => Ok(None),
            Some(CosObj::Dict(d)) => Ok(Some(d)),
            Some(_) => Err(Error::new("unsupported /DecodeParms array entry")),
        },
        Some(_) => Err(Error::new("unsupported /DecodeParms type")),
    }
}

fn decode_ascii_hex(data: &[u8], max_bytes: usize) -> Result<Vec<u8>> {
    // limit-ok: decoded output is at most half the input bytes (and capped at max_bytes)
    let mut out = Vec::with_capacity((data.len() / 2 + 1).min(max_bytes));
    let mut high: Option<u8> = None;
    for &b in data {
        if is_whitespace(b) {
            continue;
        }
        if b == b'>' {
            break;
        }
        let nibble = match b {
            b'0'..=b'9' => b - b'0',
            b'A'..=b'F' => b - b'A' + 10,
            b'a'..=b'f' => b - b'a' + 10,
            _ => return Err(Error::new(format!("invalid byte 0x{b:02X} in ASCIIHexDecode stream"))),
        };
        if let Some(hi) = high.take() {
            if out.len() >= max_bytes {
                return Err(Error::new("ASCIIHexDecode output exceeds size limit"));
            }
            out.push((hi << 4) | nibble);
        } else {
            high = Some(nibble);
        }
    }
    if let Some(hi) = high {
        if out.len() >= max_bytes {
            return Err(Error::new("ASCIIHexDecode output exceeds size limit"));
        }
        out.push(hi << 4);
    }
    Ok(out)
}

fn decode_ascii85(data: &[u8], max_bytes: usize) -> Result<Vec<u8>> {
    // limit-ok: bounded by input length and max_bytes
    let mut out = Vec::with_capacity((data.len() * 4 / 5 + 4).min(max_bytes));
    let mut group = [0u8; 5];
    let mut count = 0usize;
    let mut i = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if is_whitespace(b) {
            continue;
        }
        if b == b'~' {
            while i < data.len() && is_whitespace(data[i]) {
                i += 1;
            }
            if data.get(i) != Some(&b'>') {
                return Err(Error::new("malformed EOD in ASCII85Decode stream"));
            }
            break;
        }
        if b == b'z' {
            if count != 0 {
                return Err(Error::new("unexpected 'z' inside ASCII85Decode tuple"));
            }
            if out.len() + 4 > max_bytes {
                return Err(Error::new("ASCII85Decode output exceeds size limit"));
            }
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if !(b'!'..=b'u').contains(&b) {
            return Err(Error::new(format!("invalid byte 0x{b:02X} in ASCII85Decode stream")));
        }
        group[count] = b - b'!';
        count += 1;
        if count == 5 {
            let v = ascii85_tuple_value(&group)?;
            if out.len() + 4 > max_bytes {
                return Err(Error::new("ASCII85Decode output exceeds size limit"));
            }
            out.extend_from_slice(&v.to_be_bytes());
            count = 0;
        }
    }
    if count == 1 {
        return Err(Error::new("truncated 1-byte group in ASCII85Decode stream"));
    }
    if count > 1 {
        for slot in &mut group[count..] {
            *slot = 84;
        }
        let v = ascii85_tuple_value(&group)?;
        let emit = count - 1;
        if out.len() + emit > max_bytes {
            return Err(Error::new("ASCII85Decode output exceeds size limit"));
        }
        out.extend_from_slice(&v.to_be_bytes()[..emit]);
    }
    Ok(out)
}

fn ascii85_tuple_value(group: &[u8; 5]) -> Result<u32> {
    let mut acc = 0u64;
    for &d in group {
        acc = acc * 85 + u64::from(d);
    }
    u32::try_from(acc).map_err(|_| Error::new("ASCII85Decode tuple overflows 32 bits"))
}

fn decode_lzw(data: &[u8], early_change: bool, max_bytes: usize) -> Result<Vec<u8>> {
    const CLEAR: usize = 256;
    const EOD: usize = 257;
    const MAX_TABLE: usize = 4096;
    const NO_PREFIX: u16 = u16::MAX;

    let mut table = [(NO_PREFIX, 0u8); MAX_TABLE];
    for (i, slot) in table.iter_mut().take(256).enumerate() {
        *slot = (NO_PREFIX, i as u8);
    }
    let mut next_code = 258usize;
    let mut code_size = 9usize;
    let mut prev_code: Option<usize> = None;

    let mut bit_buf = 0u64;
    let mut bit_len = 0usize;
    let mut cursor = 0usize;
    let mut out = Vec::new();
    // limit-ok: constant 4096-byte scratch buffer matching LZW 12-bit table size
    let mut stack = Vec::with_capacity(MAX_TABLE);
    let early = usize::from(early_change);

    loop {
        while bit_len < code_size && cursor < data.len() {
            bit_buf = (bit_buf << 8) | u64::from(data[cursor]);
            cursor += 1;
            bit_len += 8;
        }
        if bit_len < code_size {
            break;
        }
        bit_len -= code_size;
        let code = ((bit_buf >> bit_len) & ((1u64 << code_size) - 1)) as usize;

        if code == CLEAR {
            next_code = 258;
            code_size = 9;
            prev_code = None;
            continue;
        }
        if code == EOD {
            break;
        }

        stack.clear();
        let first_byte = if code < next_code {
            let mut cur = code;
            while cur != NO_PREFIX as usize {
                let (prefix, byte) = table[cur];
                stack.push(byte);
                if stack.len() > MAX_TABLE {
                    return Err(Error::new("corrupt LZW dictionary chain"));
                }
                cur = usize::from(prefix);
            }
            stack.reverse();
            stack[0]
        } else if code == next_code
            && let Some(prev) = prev_code
        {
            let mut cur = prev;
            while cur != NO_PREFIX as usize {
                let (prefix, byte) = table[cur];
                stack.push(byte);
                if stack.len() > MAX_TABLE {
                    return Err(Error::new("corrupt LZW dictionary chain"));
                }
                cur = usize::from(prefix);
            }
            stack.reverse();
            let first = stack[0];
            stack.push(first);
            first
        } else {
            return Err(Error::new(format!("invalid LZW code {code} (table size {next_code})")));
        };

        if out.len().saturating_add(stack.len()) > max_bytes {
            return Err(Error::new("LZWDecode output exceeds size limit"));
        }
        out.extend_from_slice(&stack);

        if let Some(prev) = prev_code
            && next_code < MAX_TABLE
        {
            table[next_code] = (prev as u16, first_byte);
            next_code += 1;
            if code_size < 12 && next_code >= (1usize << code_size) - early {
                code_size += 1;
            }
        }
        prev_code = Some(code);
    }
    Ok(out)
}

fn decode_run_length(data: &[u8], max_bytes: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        let len_byte = data[i];
        i += 1;
        match len_byte {
            128 => break,
            0..=127 => {
                let n = usize::from(len_byte) + 1;
                let Some(slice) = data.get(i..i + n) else {
                    return Err(Error::new("truncated literal run in RunLengthDecode stream"));
                };
                if out.len().saturating_add(n) > max_bytes {
                    return Err(Error::new("RunLengthDecode output exceeds size limit"));
                }
                out.extend_from_slice(slice);
                i += n;
            }
            129..=255 => {
                let n = 257 - usize::from(len_byte);
                let Some(&val) = data.get(i) else {
                    return Err(Error::new("truncated repeat run in RunLengthDecode stream"));
                };
                if out.len().saturating_add(n) > max_bytes {
                    return Err(Error::new("RunLengthDecode output exceeds size limit"));
                }
                out.resize(out.len() + n, val);
                i += 1;
            }
        }
    }
    Ok(out)
}

fn apply_predictor(data: &[u8], parms: &CosDict) -> Result<Vec<u8>> {
    let predictor = parms.get_int(b"Predictor").unwrap_or(1);
    if predictor == 1 {
        return Ok(data.to_vec());
    }
    let columns = parms.get_int(b"Columns").unwrap_or(1).max(1) as usize;
    let colors = parms.get_int(b"Colors").unwrap_or(1).max(1) as usize;
    let bpc = parms.get_int(b"BitsPerComponent").unwrap_or(8);
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(Error::new(format!("unsupported /BitsPerComponent {bpc} in predictor")));
    }
    let bpc = bpc as usize;
    let Some(row_bits) = columns.checked_mul(colors).and_then(|v| v.checked_mul(bpc)) else {
        return Ok(Vec::new());
    };
    let row_bytes = row_bits.div_ceil(8);
    match predictor {
        2 => apply_tiff_predictor_2(data, columns, colors, bpc, row_bytes),
        10..=15 => {
            let bpp = colors.saturating_mul(bpc).div_ceil(8).max(1);
            apply_png_predictor(data, row_bytes, bpp)
        }
        other => Err(Error::new(format!("unsupported stream predictor {other}"))),
    }
}

/// TIFF Predictor 2 horizontal differencing (PDF 1.7 §7.4.4.4), supporting 1/2/4/8/16 bpc.
fn apply_tiff_predictor_2(data: &[u8], columns: usize, colors: usize, bpc: usize, row_bytes: usize) -> Result<Vec<u8>> {
    if row_bytes == 0 || row_bytes > data.len() {
        return Ok(Vec::new());
    }
    let rows = data.len() / row_bytes;
    // limit-ok: at most data.len() bytes (rows * row_bytes <= data.len())
    let mut out = Vec::with_capacity(rows * row_bytes);
    match bpc {
        8 => {
            for r in 0..rows {
                let row = &data[r * row_bytes..(r + 1) * row_bytes];
                let base = out.len();
                out.extend_from_slice(row);
                for i in colors..row_bytes {
                    out[base + i] = out[base + i].wrapping_add(out[base + i - colors]);
                }
            }
        }
        16 => {
            let stride_bytes = colors.saturating_mul(2);
            for r in 0..rows {
                let row = &data[r * row_bytes..(r + 1) * row_bytes];
                let base = out.len();
                out.extend_from_slice(row);
                for i in (stride_bytes..row_bytes).step_by(2) {
                    let prev = u16::from_be_bytes([out[base + i - stride_bytes], out[base + i - stride_bytes + 1]]);
                    let cur = u16::from_be_bytes([out[base + i], out[base + i + 1]]);
                    let sum = cur.wrapping_add(prev).to_be_bytes();
                    out[base + i] = sum[0];
                    out[base + i + 1] = sum[1];
                }
            }
        }
        1 | 2 | 4 => {
            let samples_per_row = columns * colors;
            let samples_per_byte = 8 / bpc;
            let mask = ((1u16 << bpc) - 1) as u8;
            // limit-ok: row_bytes <= data.len() so samples_per_row <= data.len() * 8
            let mut row_samples = vec![0u8; samples_per_row];
            for r in 0..rows {
                let row = &data[r * row_bytes..(r + 1) * row_bytes];
                for (s_idx, slot) in row_samples.iter_mut().enumerate() {
                    let byte = row[s_idx / samples_per_byte];
                    let shift = 8 - bpc - (s_idx % samples_per_byte) * bpc;
                    *slot = (byte >> shift) & mask;
                }
                for i in colors..samples_per_row {
                    row_samples[i] = row_samples[i].wrapping_add(row_samples[i - colors]) & mask;
                }
                for byte_idx in 0..row_bytes {
                    let mut acc = 0u8;
                    for sub in 0..samples_per_byte {
                        let s_idx = byte_idx * samples_per_byte + sub;
                        if s_idx < samples_per_row {
                            let shift = 8 - bpc - sub * bpc;
                            acc |= (row_samples[s_idx] & mask) << shift;
                        }
                    }
                    out.push(acc);
                }
            }
        }
        _ => return Err(Error::new(format!("unsupported /BitsPerComponent {bpc} in TIFF predictor 2"))),
    }
    Ok(out)
}

fn apply_png_predictor(data: &[u8], row_bytes: usize, bpp: usize) -> Result<Vec<u8>> {
    let stride = row_bytes.saturating_add(1);
    // A row longer than all the data (`/Columns` of a hostile file) holds no row: nothing is allocated for it.
    if stride == 0 || stride > data.len() {
        return Ok(Vec::new());
    }
    let rows = data.len() / stride;
    // limit-ok: at most the data (rows of the data's length / stride)
    let mut out = Vec::with_capacity(rows * row_bytes);
    // limit-ok: a row is no longer than the data (checked above)
    let mut prev = vec![0u8; row_bytes];
    // limit-ok: a row is no longer than the data (checked above)
    let mut curr = vec![0u8; row_bytes];

    for r in 0..rows {
        let row = &data[r * stride..(r + 1) * stride];
        let filter = row[0];
        let src = &row[1..];
        for i in 0..row_bytes {
            let left = if i >= bpp { curr[i - bpp] } else { 0 };
            let up = prev[i];
            let up_left = if i >= bpp { prev[i - bpp] } else { 0 };
            curr[i] = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(left),
                2 => src[i].wrapping_add(up),
                3 => src[i].wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => src[i].wrapping_add(paeth(left, up, up_left)),
                _ => {
                    return Err(Error::new(format!(
                        "unsupported PNG predictor filter {filter}"
                    )));
                }
            };
        }
        out.extend_from_slice(&curr);
        prev.copy_from_slice(&curr);
    }
    Ok(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (i32::from(a), i32::from(b), i32::from(c));
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}
