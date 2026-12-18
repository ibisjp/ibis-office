// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust RFC 5322 / MIME (`.eml`) email importer producing editable DOCX (K0260 R1–R17).
//!
//! Security & privacy invariants:
//! - Default ZERO external network requests on open, Quick Look, Explorer preview, and CLI export (R9).
//! - Only `cid:` inline MIME parts and `data:image/...;base64,...` URIs are decoded on open (R6).
//! - Any external URL (`http://`, `https://`, protocol-relative `//...`, CSS `url(...)`, `<link rel="stylesheet">`,
//!   `background="..."`) is recorded in `Presentation::external_resources` with a lightweight PNG placeholder
//!   (D5 Option A) so the UI InfoBar offers "Load Resources" (R10–R11).
//! - Dangerous HTML elements (`<script>`, `<iframe>`, `<object>`, `<embed>`, `<form>`, `on*`, `javascript:`,
//!   `<meta http-equiv="refresh">`) are stripped/neutralized (R8).
//! - Strict MIME bomb limits (`MAX_MIME_DEPTH`, `MAX_MIME_PARTS`, `MAX_HEADER_BYTES`, `MAX_FILE_BYTES`,
//!   `image_limit::within`) prevent panics, OOM, and hangs on malformed or adversarial inputs (R17).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use base64::Engine as _;
use ibis_doc_model::{
    Block, ParaFormat, BorderStyle, EmuSize, ExternalResourceRef, FlowAlign, FlowBorder, FlowCell,
    FlowDocument, FlowParagraph, FlowRow, FlowRun, FlowRunKind, FlowTable, Link, Media, MediaFormat,
    MediaId, PictureLook, Presentation, Rgb, RunFormat,
};

use crate::eml_fetch::sniff_raster_media_format;
use crate::{Error, Opened};

/// Maximum accepted `.eml` file size (256 MiB, matching macOS Quick Look binary bound).
pub const MAX_FILE_BYTES: usize = 256 * 1024 * 1024;
/// Maximum MIME nesting depth (caps 80-deep MIME bombs safely; K0260 T17).
pub const MAX_MIME_DEPTH: usize = 32;
/// Maximum MIME parts processed per message (caps 300+ part MIME bombs safely; K0260 T17).
pub const MAX_MIME_PARTS: usize = 256;
/// Maximum bytes scanned for a single header block (caps 10 MB header bombs; K0260 T17).
pub const MAX_HEADER_BYTES: usize = 512 * 1024;
/// Maximum length of a single unfolded header value.
const MAX_SINGLE_HEADER_LEN: usize = 64 * 1024;
/// Maximum external resource references recorded per message.
const MAX_EXTERNAL_RESOURCES: usize = 128;
/// Maximum decoded byte size of a single inline/text MIME part (32 MiB).
const MAX_PART_DECODED_BYTES: usize = 32 * 1024 * 1024;
/// Maximum inline image width in EMU (approx 6.0 inches = 5,486,400 EMU, fits inside A4 margins).
pub const MAX_INLINE_IMAGE_WIDTH_EMU: i64 = 5_486_400;
/// PNG `tEXt` chunk keyword tagging placeholder PNGs with their `ExternalResourceRef` index.
const PLACEHOLDER_TAG_PREFIX: &[u8] = b"ibisExt\0";

/// Whether `extension` (with or without leading dot) is `.eml`.
pub fn is_extension(extension: &str) -> bool {
    ibis_doc_model::document_types::is_eml(extension)
}

/// Route a file to the `.eml` importer when its extension is `.eml` (case-insensitive) and its bytes
/// are not another binary container (ZIP/OOXML, PDF, RTF, CFB).
pub fn detect(extension: Option<&str>, data: &[u8]) -> bool {
    if !extension.is_some_and(is_extension) {
        return false;
    }
    let other_container = data.starts_with(b"PK\x03\x04")
        || data.starts_with(b"%PDF-")
        || data.starts_with(b"{\\rtf")
        || data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    !other_container
}

/// Content-based RFC 5322 header sniffing for extensionless streams (e.g. Windows ShellExt IStream).
pub fn sniff(data: &[u8]) -> bool {
    let probe = &data[..data.len().min(4096)];
    if probe.is_empty() || probe.contains(&0) {
        return false;
    }
    let text = String::from_utf8_lossy(probe);
    let mut hits = 0usize;
    for line in text.lines().take(32) {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            break;
        }
        if trimmed.starts_with(' ') || trimmed.starts_with('\t') {
            continue;
        }
        let Some((name, _)) = trimmed.split_once(':') else {
            return false;
        };
        if name.is_empty() || !name.bytes().all(|b| (33..=126).contains(&b)) {
            return false;
        }
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "from" | "to" | "cc" | "subject" | "date" | "mime-version" | "message-id" | "received" | "return-path" | "content-type"
        ) {
            hits += 1;
        }
    }
    hits >= 2
}

/// Decoded attachment summary displayed in the document's attachment section (R7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmlAttachment {
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: usize,
}

/// Parsed intermediate email structure (also useful for unit inspection).
#[derive(Clone, Debug, Default)]
pub struct ParsedEmail {
    pub subject: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub date: Option<String>,
    pub html_body: Option<String>,
    pub plain_body: Option<String>,
    pub inline_cid_media: HashMap<String, (MediaFormat, Vec<u8>)>,
    pub attachments: Vec<EmlAttachment>,
    pub forwarded_messages: Vec<ParsedEmail>,
}

/// Open an `.eml` byte buffer as an editable DOCX-backed [`Opened`] document with zero network access (R9).
pub fn open(data: &[u8]) -> Result<Opened, Error> {
    let (docx, ext_refs) = to_docx_with_external_resources(data)?;
    let mut opened = crate::open(docx)?;
    attach_placeholder_media_ids(&mut opened.presentation, ext_refs);
    crate::apply_pageless_default_view(&mut opened);
    Ok(opened)
}

/// Convert `.eml` bytes into `.docx` bytes (offline, zero network requests).
pub fn to_docx(data: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(to_docx_with_external_resources(data)?.0)
}

/// Convert `.eml` bytes into `.docx` bytes plus detected [`ExternalResourceRef`] entries.
pub fn to_docx_with_external_resources(
    data: &[u8],
) -> Result<(Vec<u8>, Vec<ExternalResourceRef>), Error> {
    if data.len() > MAX_FILE_BYTES {
        return Err(Error::new(format!(
            "email file exceeds maximum size of {} MiB",
            MAX_FILE_BYTES / (1024 * 1024)
        )));
    }
    if data.len() > MAX_HEADER_BYTES {
        let prefix = &data[..MAX_HEADER_BYTES];
        let has_header_end = prefix.windows(4).any(|w| w == b"\r\n\r\n")
            || prefix.windows(2).any(|w| w == b"\n\n");
        if !has_header_end && looks_like_header_block(prefix) {
            return Err(Error::new(format!(
                "email header exceeds maximum size of {} KiB",
                MAX_HEADER_BYTES / 1024
            )));
        }
    }
    let parsed = parse_eml(data);
    let mut ext_refs: Vec<ExternalResourceRef> = Vec::new();
    let docx = crate::hwpx::document_to_docx(|presentation| {
        let doc = build_flow_document(&parsed, presentation, &mut ext_refs);
        Ok(doc)
    })?;
    Ok((docx, ext_refs))
}

/// After `crate::open(docx)` re-reads the generated DOCX package, resolve each placeholder PNG's
/// `ibisExt\0<idx>` chunk back to its newly assigned [`ibis_doc_model::MediaId`].
fn attach_placeholder_media_ids(
    presentation: &mut Presentation,
    mut ext_refs: Vec<ExternalResourceRef>,
) {
    if ext_refs.is_empty() {
        return;
    }
    for media in &presentation.media {
        if let Some(idx) = extract_placeholder_index(&media.data)
            && let Some(entry) = ext_refs.get_mut(idx)
        {
            entry.placeholder_media = Some(media.id);
        }
    }
    presentation.external_resources = ext_refs;
}

/// Parse raw `.eml` bytes into a [`ParsedEmail`] without panicking on any input (R1–R7, R17).
pub fn parse_eml(data: &[u8]) -> ParsedEmail {
    let mut part_count = 0usize;
    parse_message(data, 0, &mut part_count)
}

fn parse_message(data: &[u8], depth: usize, part_count: &mut usize) -> ParsedEmail {
    if data.is_empty() || depth > MAX_MIME_DEPTH || *part_count >= MAX_MIME_PARTS {
        return ParsedEmail::default();
    }
    // Strip NUL bytes from header inspection without mutating binary payloads unnecessarily.
    let (raw_headers, raw_body) = split_headers_and_body(data);
    let headers = parse_headers(raw_headers);

    let mut email = ParsedEmail {
        subject: headers.get("subject").map(|v| decode_rfc2047(v)).filter(|s| !s.trim().is_empty()),
        from: headers.get("from").map(|v| decode_rfc2047(v)).filter(|s| !s.trim().is_empty()),
        to: headers.get("to").map(|v| decode_rfc2047(v)).filter(|s| !s.trim().is_empty()),
        cc: headers.get("cc").map(|v| decode_rfc2047(v)).filter(|s| !s.trim().is_empty()),
        date: headers.get("date").map(|v| decode_rfc2047(v)).filter(|s| !s.trim().is_empty()),
        ..ParsedEmail::default()
    };

    // If no standard headers were present at all (body-only raw text), treat the entire input as text/plain (T16).
    if headers.is_empty() {
        let cleaned = strip_nuls(data);
        let text = decode_charset(&cleaned, Some("utf-8"));
        if !text.trim().is_empty() {
            email.plain_body = Some(text);
        }
        return email;
    }

    collect_entity(&headers, raw_body, depth, part_count, &mut email, false);
    email
}

/// Split RFC 5322 message into `(header_bytes, body_bytes)`.
/// Only treats the top block as headers if it looks like `Header-Name: value` lines.
fn split_headers_and_body(data: &[u8]) -> (&[u8], &[u8]) {
    let scan_limit = data.len().min(MAX_HEADER_BYTES);
    let prefix = &data[..scan_limit];
    // Find first blank line (`\r\n\r\n` or `\n\n`).
    let mut split_at: Option<(usize, usize)> = None;
    for i in 0..prefix.len() {
        if i + 3 < prefix.len() && &prefix[i..i + 4] == b"\r\n\r\n" {
            split_at = Some((i, i + 4));
            break;
        }
        if i + 1 < prefix.len() && &prefix[i..i + 2] == b"\n\n" {
            split_at = Some((i, i + 2));
            break;
        }
    }
    let (hdr_candidate, body_candidate) = match split_at {
        Some((h_end, b_start)) => (&data[..h_end], &data[b_start..]),
        None => {
            // Header-only message (no blank line) vs body-only message.
            if looks_like_header_block(prefix) {
                (prefix, &[][..])
            } else {
                (&[][..], data)
            }
        }
    };
    if looks_like_header_block(hdr_candidate) {
        (hdr_candidate, body_candidate)
    } else {
        (&[][..], data)
    }
}

fn looks_like_header_block(bytes: &[u8]) -> bool {
    let first_line_end = bytes
        .iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .unwrap_or(bytes.len());
    let first = &bytes[..first_line_end];
    let Some(colon) = first.iter().position(|&b| b == b':') else {
        return false;
    };
    if colon == 0 || colon > 64 {
        return false;
    }
    first[..colon]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Unfold and parse RFC 5322 headers into a lowercase-keyed map.
fn parse_headers(raw: &[u8]) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = HashMap::new();
    if raw.is_empty() {
        return map;
    }
    let bounded = &raw[..raw.len().min(MAX_HEADER_BYTES)];
    let text = String::from_utf8_lossy(bounded);
    let mut current_name: Option<String> = None;
    let mut current_val = String::new();

    let flush = |name: &mut Option<String>, val: &mut String, map: &mut HashMap<String, String>| {
        if let Some(k) = name.take() {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                map.entry(k).or_insert(trimmed);
            }
        }
        val.clear();
    };

    for raw_line in text.split('\n') {
        let line = raw_line.trim_end_matches('\r').replace('\0', "");
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if current_name.is_some() && current_val.len() < MAX_SINGLE_HEADER_LEN {
                current_val.push(' ');
                let trimmed = line.trim();
                let remain = MAX_SINGLE_HEADER_LEN.saturating_sub(current_val.len());
                if trimmed.len() <= remain {
                    current_val.push_str(trimmed);
                } else {
                    let cut = floor_char_boundary(trimmed, remain);
                    current_val.push_str(&trimmed[..cut]);
                }
            }
        } else if let Some((name, val)) = line.split_once(':') {
            let key = name.trim();
            if !key.is_empty()
                && key.len() <= 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                flush(&mut current_name, &mut current_val, &mut map);
                current_name = Some(key.to_ascii_lowercase());
                let v = val.trim();
                if v.len() <= MAX_SINGLE_HEADER_LEN {
                    current_val.push_str(v);
                } else {
                    let cut = floor_char_boundary(v, MAX_SINGLE_HEADER_LEN);
                    current_val.push_str(&v[..cut]);
                }
            }
        }
    }
    flush(&mut current_name, &mut current_val, &mut map);
    map
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut i = max_bytes;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Parsed MIME `Content-Type` or `Content-Disposition` header value and parameters (including RFC 2231).
#[derive(Clone, Debug, Default)]
struct MimeHeaderParams {
    main_value: String,
    params: HashMap<String, String>,
}

fn parse_mime_header_params(raw: &str) -> MimeHeaderParams {
    let mut parts = split_header_semicolons(raw);
    let main_value = parts
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if !parts.is_empty() {
        parts.remove(0);
    }

    let mut plain_params: HashMap<String, String> = HashMap::new();
    // RFC 2231 continuation buckets: base_name -> Vec<(section_index, is_extended, value)>
    let mut continuations: HashMap<String, Vec<(usize, bool, String)>> = HashMap::new();
    // Single extended params: `filename*=UTF-8''...`
    let mut extended_single: HashMap<String, String> = HashMap::new();

    for part in parts {
        let Some((k_raw, v_raw)) = part.split_once('=') else {
            continue;
        };
        let key = k_raw.trim().to_ascii_lowercase();
        let val = unquote_header_value(v_raw.trim());
        if let Some(base) = key.strip_suffix('*') {
            if let Some((real_base, idx_str)) = base.rsplit_once('*')
                && let Ok(idx) = idx_str.parse::<usize>()
            {
                continuations
                    .entry(real_base.to_string())
                    .or_default()
                    .push((idx, true, val));
            } else {
                extended_single.insert(base.to_string(), val);
            }
        } else if let Some((real_base, idx_str)) = key.rsplit_once('*')
            && let Ok(idx) = idx_str.parse::<usize>()
        {
            continuations
                .entry(real_base.to_string())
                .or_default()
                .push((idx, false, val));
        } else {
            plain_params.insert(key, decode_rfc2047(&val));
        }
    }

    let mut params = plain_params;
    for (base, val) in extended_single {
        params.insert(base, decode_rfc2231_value(&val));
    }
    for (base, mut segs) in continuations {
        segs.sort_by_key(|(idx, _, _)| *idx);
        let any_ext = segs.iter().any(|(_, ext, _)| *ext);
        let joined: String = segs.into_iter().map(|(_, _, v)| v).collect();
        let decoded = if any_ext {
            decode_rfc2231_value(&joined)
        } else {
            decode_rfc2047(&joined)
        };
        params.insert(base, decoded);
    }

    MimeHeaderParams { main_value, params }
}

fn split_header_semicolons(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escape = false;
    for ch in raw.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            cur.push(ch);
            escape = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            cur.push(ch);
            continue;
        }
        if ch == ';' && !in_quotes {
            out.push(std::mem::take(&mut cur));
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// limit-ok: unquoted header value is at most input length, bounded by MAX_SINGLE_HEADER_LEN (64 KiB)
fn unquote_header_value(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut esc = false;
        for ch in inner.chars() {
            if esc {
                out.push(ch);
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        s.to_string()
    }
}

/// Decode RFC 2231 extended parameter value `charset'lang'percent-encoded`.
pub fn decode_rfc2231_value(raw: &str) -> String {
    if let Some((charset, rest)) = raw.split_once('\'')
        && let Some((_lang, encoded)) = rest.split_once('\'')
    {
        let decoded_bytes = percent_decode_bytes(encoded.as_bytes());
        return decode_charset(&decoded_bytes, Some(charset));
    }
    let decoded_bytes = percent_decode_bytes(raw.as_bytes());
    decode_charset(&decoded_bytes, Some("utf-8"))
}

fn percent_decode_bytes(input: &[u8]) -> Vec<u8> {
    // limit-ok: bounded by header parameter string length (<= MAX_SINGLE_HEADER_LEN)
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%'
            && i + 2 < input.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(input[i + 1]), hex_nibble(input[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

#[inline]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Decode RFC 2047 encoded-words (`=?charset?B?...?=` / `=?charset?Q?...?=`), collapsing linear
/// whitespace between adjacent encoded-words per RFC 2047 §6.2 (R4 / T04).
// limit-ok: header input is bounded by MAX_SINGLE_HEADER_LEN (64 KiB)
pub fn decode_rfc2047(input: &str) -> String {
    if !input.contains("=?") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    let mut prev_was_encoded = false;

    while pos < input.len() {
        let Some(rel_start) = input[pos..].find("=?") else {
            out.push_str(&input[pos..]);
            break;
        };
        let start = pos + rel_start;
        let between = &input[pos..start];
        if let Some((decoded, end)) = parse_one_encoded_word(&input[start..]) {
            // RFC 2047 §6.2: linear whitespace solely separating two encoded-words is ignored.
            if !(prev_was_encoded && between.chars().all(|c| c == ' ' || c == '\t')) {
                out.push_str(between);
            }
            out.push_str(&decoded);
            pos = start + end;
            prev_was_encoded = true;
        } else {
            out.push_str(between);
            out.push_str("=?");
            pos = start + 2;
            prev_was_encoded = false;
        }
    }
    out
}

fn parse_one_encoded_word(s: &str) -> Option<(String, usize)> {
    let rest = s.strip_prefix("=?")?;
    let q1 = rest.find('?')?;
    let charset_full = &rest[..q1];
    // RFC 2231 §5 allows optional `*language` suffix on charset.
    let charset = charset_full.split('*').next().unwrap_or(charset_full);
    let after_q1 = &rest[q1 + 1..];
    let q2 = after_q1.find('?')?;
    let encoding = &after_q1[..q2];
    if encoding.len() != 1 {
        return None;
    }
    let after_q2 = &after_q1[q2 + 1..];
    let end_rel = after_q2.find("?=")?;
    let payload = &after_q2[..end_rel];
    let bytes = match encoding.as_bytes()[0].to_ascii_uppercase() {
        b'B' => decode_base64_lenient(payload.as_bytes()),
        b'Q' => decode_rfc2047_q(payload.as_bytes()),
        _ => return None,
    };
    let text = decode_charset(&bytes, Some(charset));
    let total_len = 2 + q1 + 1 + q2 + 1 + end_rel + 2;
    Some((text, total_len))
}

fn decode_rfc2047_q(input: &[u8]) -> Vec<u8> {
    // limit-ok: bounded by single RFC 2047 encoded-word payload
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'_' {
            out.push(b' ');
            i += 1;
        } else if input[i] == b'='
            && i + 2 < input.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(input[i + 1]), hex_nibble(input[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    out
}

/// Decode Quoted-Printable transfer encoding (soft line breaks `=\r\n` / `=\n` + `=XX` hex escapes; R3 / T03).
pub fn decode_quoted_printable(input: &[u8]) -> Vec<u8> {
    let cap = input.len().min(MAX_PART_DECODED_BYTES);
    // limit-ok: capped by MAX_PART_DECODED_BYTES
    let mut out = Vec::with_capacity(cap);
    let mut i = 0usize;
    while i < input.len() && out.len() < MAX_PART_DECODED_BYTES {
        if input[i] == b'=' {
            // Soft line break: `=` followed by optional spaces/tabs then `\r\n` or `\n`.
            let mut j = i + 1;
            while j < input.len() && (input[j] == b' ' || input[j] == b'\t') {
                j += 1;
            }
            if j < input.len() && input[j] == b'\r' {
                if j + 1 < input.len() && input[j + 1] == b'\n' {
                    i = j + 2;
                } else {
                    i = j + 1;
                }
                continue;
            }
            if j < input.len() && input[j] == b'\n' {
                i = j + 1;
                continue;
            }
            if i + 2 < input.len()
                && let (Some(hi), Some(lo)) = (hex_nibble(input[i + 1]), hex_nibble(input[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

/// Lenient Base64 decoder ignoring whitespace/line breaks and tolerating missing `=` padding (R3 / T03 / T17).
pub fn decode_base64_lenient(input: &[u8]) -> Vec<u8> {
    let cap = input.len().min(MAX_PART_DECODED_BYTES);
    // limit-ok: capped by MAX_PART_DECODED_BYTES
    let mut clean = Vec::with_capacity(cap);
    for &b in input {
        if b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'-' || b == b'_' {
            clean.push(match b {
                b'-' => b'+',
                b'_' => b'/',
                other => other,
            });
            if clean.len() >= MAX_PART_DECODED_BYTES {
                break;
            }
        }
    }
    // Drop stray trailing 1-char quantum that can never represent a full byte.
    if clean.len() % 4 == 1 {
        clean.pop();
    }
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(&clean)
        .unwrap_or_default()
}

fn decode_transfer_encoding(body: &[u8], encoding: Option<&str>) -> Vec<u8> {
    let enc = encoding.unwrap_or("7bit").trim().to_ascii_lowercase();
    match enc.as_str() {
        "quoted-printable" => decode_quoted_printable(body),
        "base64" => decode_base64_lenient(body),
        _ => body[..body.len().min(MAX_PART_DECODED_BYTES)].to_vec(),
    }
}

/// Decode text bytes according to MIME charset (UTF-8, ISO-2022-JP, Shift_JIS/CP932, EUC-JP,
/// ISO-8859-1, Windows-1252, and safe fallback when omitted; R2 / T02).
pub fn decode_charset(bytes: &[u8], charset: Option<&str>) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Some(label) = charset {
        let norm = label.trim().trim_matches('"').to_ascii_lowercase();
        if norm == "cp932" || norm == "windows-31j" || norm == "ms932" || norm == "sjis" {
            let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(bytes);
            return cow.into_owned();
        }
        if let Some(enc) = encoding_rs::Encoding::for_label(norm.as_bytes()) {
            let (cow, _, _) = enc.decode(bytes);
            return cow.into_owned();
        }
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    // Auto-detect ISO-2022-JP escape sequence `ESC $ B` / `ESC $ @`.
    if bytes.windows(3).any(|w| w == b"\x1b$B" || w == b"\x1b$@") {
        let (cow, _, _) = encoding_rs::ISO_2022_JP.decode(bytes);
        return cow.into_owned();
    }
    // Try Shift_JIS vs Windows-1252 fallback.
    let (sjis, _, sjis_err) = encoding_rs::SHIFT_JIS.decode(bytes);
    if !sjis_err {
        return sjis.into_owned();
    }
    let (w1252, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    w1252.into_owned()
}

fn strip_nuls(bytes: &[u8]) -> Vec<u8> {
    if !bytes.contains(&0) {
        return bytes.to_vec();
    }
    bytes.iter().copied().filter(|&b| b != 0).collect()
}

/// Recursively walk one MIME entity (bounded by `MAX_MIME_DEPTH` and `MAX_MIME_PARTS`).
fn collect_entity(
    headers: &HashMap<String, String>,
    raw_body: &[u8],
    depth: usize,
    part_count: &mut usize,
    out: &mut ParsedEmail,
    in_alternative: bool,
) {
    if depth > MAX_MIME_DEPTH || *part_count >= MAX_MIME_PARTS {
        return;
    }
    *part_count += 1;

    let ct_raw = headers
        .get("content-type")
        .map(String::as_str)
        .unwrap_or("text/plain; charset=utf-8");
    let ct = parse_mime_header_params(ct_raw);
    let mime_type = if ct.main_value.is_empty() {
        "text/plain".to_string()
    } else {
        ct.main_value.clone()
    };
    let cd = headers
        .get("content-disposition")
        .map(|v| parse_mime_header_params(v))
        .unwrap_or_default();
    let transfer_enc = headers.get("content-transfer-encoding").map(String::as_str);
    let content_id = headers.get("content-id").map(|v| normalize_cid(v));

    if mime_type.starts_with("multipart/") {
        let Some(boundary) = ct.params.get("boundary").filter(|b| !b.is_empty()) else {
            return;
        };
        let is_alt = mime_type == "multipart/alternative";
        let parts = split_multipart_parts(raw_body, boundary);
        for part_bytes in parts {
            if *part_count >= MAX_MIME_PARTS {
                break;
            }
            let (p_hdr_bytes, p_body_bytes) = split_headers_and_body(part_bytes);
            let p_hdrs = parse_headers(p_hdr_bytes);
            collect_entity(&p_hdrs, p_body_bytes, depth + 1, part_count, out, in_alternative || is_alt);
        }
        return;
    }

    if mime_type == "message/rfc822" {
        let decoded = decode_transfer_encoding(raw_body, transfer_enc);
        if depth + 1 <= MAX_MIME_DEPTH {
            let nested = parse_message(&decoded, depth + 1, part_count);
            out.forwarded_messages.push(nested);
        } else {
            let filename = cd
                .params
                .get("filename")
                .or_else(|| ct.params.get("name"))
                .cloned()
                .unwrap_or_else(|| "forwarded.eml".to_string());
            out.attachments.push(EmlAttachment {
                filename,
                mime_type,
                size_bytes: decoded.len(),
            });
        }
        return;
    }

    let decoded = decode_transfer_encoding(raw_body, transfer_enc);
    let is_attachment = cd.main_value == "attachment";
    let filename = cd
        .params
        .get("filename")
        .or_else(|| ct.params.get("name"))
        .cloned();

    // Inline image with Content-ID (`cid:` target)
    if let Some(cid) = content_id
        && !cid.is_empty()
        && mime_type.starts_with("image/")
    {
        if let Some(fmt) = sniff_raster_media_format(&decoded)
            && crate::image_limit::declared_size(&decoded)
                .is_some_and(|(w, h)| crate::image_limit::within(w, h))
        {
            out.inline_cid_media.insert(cid, (fmt, decoded));
            return;
        }
    }

    if is_attachment || (!matches!(mime_type.as_str(), "text/plain" | "text/html") && filename.is_some()) {
        let name = filename.unwrap_or_else(|| "attachment.bin".to_string());
        out.attachments.push(EmlAttachment {
            filename: name,
            mime_type,
            size_bytes: decoded.len(),
        });
        return;
    }

    let charset = ct.params.get("charset").map(String::as_str);
    match mime_type.as_str() {
        "text/html" => {
            let cleaned = strip_nuls(&decoded);
            let html = decode_charset(&cleaned, charset);
            if !html_visible_text_is_empty(&html) {
                match &mut out.html_body {
                    Some(existing) if !in_alternative => {
                        existing.push_str("<br/>");
                        existing.push_str(&html);
                    }
                    None => out.html_body = Some(html),
                    _ => {}
                }
            }
        }
        "text/plain" => {
            let cleaned = strip_nuls(&decoded);
            let text = decode_charset(&cleaned, charset);
            if !text.trim().is_empty() {
                match &mut out.plain_body {
                    Some(existing) if !in_alternative => {
                        existing.push('\n');
                        existing.push_str(&text);
                    }
                    None => out.plain_body = Some(text),
                    _ => {}
                }
            }
        }
        _ => {
            // Non-text non-inline part without explicit disposition (e.g. application/pdf, application/pkcs7-signature)
            let name = filename.unwrap_or_else(|| {
                let ext = mime_type.split('/').nth(1).unwrap_or("bin");
                format!("part.{ext}")
            });
            out.attachments.push(EmlAttachment {
                filename: name,
                mime_type,
                size_bytes: decoded.len(),
            });
        }
    }
}

/// Split a multipart body by `--boundary` (handling missing closing `--boundary--` safely; R17 / T17).
fn split_multipart_parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let delim = format!("--{boundary}");
    let delim_bytes = delim.as_bytes();
    if delim_bytes.len() < 3 || body.len() < delim_bytes.len() {
        return Vec::new();
    }
    let mut positions: Vec<(usize, usize, bool)> = Vec::new();
    let mut i = 0usize;
    while i + delim_bytes.len() <= body.len() {
        let at_line_start = i == 0 || body[i - 1] == b'\n';
        if at_line_start && &body[i..i + delim_bytes.len()] == delim_bytes {
            let after = i + delim_bytes.len();
            let is_close = after + 1 < body.len() && &body[after..after + 2] == b"--";
            let mut line_end = after;
            while line_end < body.len() && body[line_end] != b'\n' {
                line_end += 1;
            }
            if line_end < body.len() && body[line_end] == b'\n' {
                line_end += 1;
            }
            positions.push((i, line_end, is_close));
            i = line_end;
            if is_close || positions.len() > MAX_MIME_PARTS + 2 {
                break;
            }
        } else {
            // Advance to next newline in linear time.
            match body[i..].iter().position(|&b| b == b'\n') {
                Some(rel) => i += rel + 1,
                None => break,
            }
        }
    }

    let mut parts = Vec::new();
    for idx in 0..positions.len() {
        let (_, start, is_close) = positions[idx];
        if is_close {
            break;
        }
        let end = if idx + 1 < positions.len() {
            let mut e = positions[idx + 1].0;
            if e > start && body[e - 1] == b'\n' {
                e -= 1;
            }
            if e > start && body[e - 1] == b'\r' {
                e -= 1;
            }
            e
        } else {
            // Missing closing boundary: consume safely up to EOF.
            body.len()
        };
        if start < end {
            parts.push(&body[start..end]);
        }
        if parts.len() >= MAX_MIME_PARTS {
            break;
        }
    }
    parts
}

/// Normalize a `Content-ID` or `cid:` reference (strip `cid:`, `< >`, percent-decode, lowercase; R6 / T06).
pub fn normalize_cid(raw: &str) -> String {
    let trimmed = raw.trim();
    let no_scheme = if trimmed.len() >= 4 && trimmed[..4].eq_ignore_ascii_case("cid:") {
        &trimmed[4..]
    } else {
        trimmed
    };
    let unwrapped = no_scheme
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim();
    let decoded = percent_decode_bytes(unwrapped.as_bytes());
    String::from_utf8_lossy(&decoded).trim().to_ascii_lowercase()
}

fn html_visible_text_is_empty(html: &str) -> bool {
    let mut in_tag = false;
    let mut has_img = false;
    let lower = html.to_ascii_lowercase();
    if lower.contains("<img") {
        has_img = true;
    }
    if has_img {
        return false;
    }
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag && !c.is_whitespace() => return false,
            _ => {}
        }
    }
    true
}

/// Build the editable `FlowDocument` from [`ParsedEmail`], registering `cid:`/`data:` images and
/// placeholder PNGs for external URLs in `presentation` and `ext_refs`.
fn build_flow_document(
    email: &ParsedEmail,
    presentation: &mut Presentation,
    ext_refs: &mut Vec<ExternalResourceRef>,
) -> FlowDocument {
    let mut doc = FlowDocument::default();
    if let Some(ref subj) = email.subject {
        doc.properties.title = Some(subj.clone());
    }
    if let Some(ref from) = email.from {
        doc.properties.creator = Some(from.clone());
    }
    let mut seen_non_image_urls: HashSet<String> = HashSet::new();
    append_email_blocks(email, &mut doc, presentation, ext_refs, &mut seen_non_image_urls, 0);
    if doc.body.is_empty() {
        doc.body.push(Block::Paragraph(FlowParagraph::default()));
    }
    doc
}

// limit-ok: forwarded message recursion is capped at nest_level <= MAX_FORWARDED_DEPTH (4)
const MAX_FORWARDED_DEPTH: usize = 4;

fn append_email_blocks(
    email: &ParsedEmail,
    doc: &mut FlowDocument,
    presentation: &mut Presentation,
    ext_refs: &mut Vec<ExternalResourceRef>,
    seen_non_image_urls: &mut HashSet<String>,
    nest_level: usize,
) {
    if nest_level > MAX_FORWARDED_DEPTH {
        return;
    }

    // 1. Header block table (Subject / From / To / Cc / Date; R1).
    let header_rows: Vec<(&str, &str)> = [
        ("Subject", email.subject.as_deref()),
        ("From", email.from.as_deref()),
        ("To", email.to.as_deref()),
        ("Cc", email.cc.as_deref()),
        ("Date", email.date.as_deref()),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.map(|val| (k, val)))
    .collect();

    if !header_rows.is_empty() {
        let border = FlowBorder {
            style: BorderStyle::Single,
            color: Rgb::from_rgb(0xD0, 0xD7, 0xDE),
            width: 6350,
            space: 0,
            art: None,
            auto: false,
            theme: None,
        };
        // The width of the text, whatever it is (A4 or Letter, the margins, the window of the Web layout): a fixed table of 100 % of the
        // text's width (`w:tblW` pct 5000, `w:tblLayout` fixed), its grid's columns cut or stretched to it in proportion (as Word lays it
        // out, GitHub issue #178). Without it the table was written without a width and read back as an automatically fitted one.
        let mut table = FlowTable {
            columns: vec![1_371_600, 4_800_600],
            fixed_percent: Some(5000),
            ..FlowTable::default()
        };
        // Left aligned: the blank document's Normal style (the Japanese one) justifies, which spread the letters of a value over its line.
        let left = ParaFormat { align: Some(FlowAlign::Left), ..ParaFormat::default() };
        // The cells' own lines (`w:tcBorders`), which the file is written with: `borders` alone (what is drawn) is not written, and the
        // table read back had none (its grid lines were shown dashed in their place).
        let own_borders = [Some(Some(border.clone())), Some(Some(border.clone())), Some(Some(border.clone())), Some(Some(border.clone()))];
        for (label, value) in header_rows {
            let is_subject = label == "Subject";
            let label_para = FlowParagraph {
                runs: vec![FlowRun {
                    kind: FlowRunKind::Text(label.to_string()),
                    format: RunFormat {
                        bold: Some(true),
                        size: Some(1000),
                        color: Some(Rgb::from_rgb(0x4B, 0x55, 0x63)),
                        ..RunFormat::default()
                    },
                    ..FlowRun::default()
                }],
                align: FlowAlign::Left,
                direct: left.clone(),
                ..FlowParagraph::default()
            };
            let val_para = FlowParagraph {
                runs: vec![FlowRun {
                    kind: FlowRunKind::Text(value.to_string()),
                    format: RunFormat {
                        bold: Some(is_subject),
                        size: Some(if is_subject { 1150 } else { 1000 }),
                        ..RunFormat::default()
                    },
                    ..FlowRun::default()
                }],
                align: FlowAlign::Left,
                direct: left.clone(),
                ..FlowParagraph::default()
            };
            let label_cell = FlowCell {
                blocks: vec![Block::Paragraph(label_para)],
                shading: Some(Rgb::from_rgb(0xF3, 0xF4, 0xF6)),
                borders: [Some(border.clone()), Some(border.clone()), Some(border.clone()), Some(border.clone())],
                own_borders: own_borders.clone(),
                ..FlowCell::default()
            };
            let val_cell = FlowCell {
                blocks: vec![Block::Paragraph(val_para)],
                shading: Some(Rgb::from_rgb(0xFF, 0xFF, 0xFF)),
                borders: [Some(border.clone()), Some(border.clone()), Some(border.clone()), Some(border.clone())],
                own_borders: own_borders.clone(),
                ..FlowCell::default()
            };
            table.rows.push(FlowRow {
                cells: vec![label_cell, val_cell],
                ..FlowRow::default()
            });
        }
        doc.body.push(Block::Table(table));
        doc.body.push(Block::Paragraph(FlowParagraph::default()));
    }

    // 2. Body: HTML preferred (R5 / T05), fallback to plain text.
    if let Some(ref html) = email.html_body {
        append_sanitized_html(
            html,
            &email.inline_cid_media,
            doc,
            presentation,
            ext_refs,
            seen_non_image_urls,
        );
    } else if let Some(ref plain) = email.plain_body {
        append_plain_text(plain, doc);
    }

    // 3. Forwarded `message/rfc822` messages (R5 / T08).
    for fwd in &email.forwarded_messages {
        doc.body.push(Block::Paragraph(FlowParagraph {
            space_before: 152_400,
            space_after: 76_200,
            runs: vec![FlowRun {
                kind: FlowRunKind::Text("--- Forwarded Message ---".to_string()),
                format: RunFormat {
                    bold: Some(true),
                    size: Some(1000),
                    color: Some(Rgb::from_rgb(0x4B, 0x55, 0x63)),
                    ..RunFormat::default()
                },
                ..FlowRun::default()
            }],
            ..FlowParagraph::default()
        }));
        append_email_blocks(fwd, doc, presentation, ext_refs, seen_non_image_urls, nest_level + 1);
    }

    // 4. Attachments section (R7 / T07).
    if !email.attachments.is_empty() {
        doc.body.push(Block::Paragraph(FlowParagraph {
            space_before: 152_400,
            space_after: 76_200,
            runs: vec![FlowRun {
                kind: FlowRunKind::Text(format!("Attachments ({})", email.attachments.len())),
                format: RunFormat {
                    bold: Some(true),
                    size: Some(1050),
                    color: Some(Rgb::from_rgb(0x1F, 0x29, 0x37)),
                    ..RunFormat::default()
                },
                ..FlowRun::default()
            }],
            ..FlowParagraph::default()
        }));
        for att in &email.attachments {
            let line = format!(
                "• {}  ({}, {})",
                att.filename,
                att.mime_type,
                format_byte_size(att.size_bytes)
            );
            doc.body.push(Block::Paragraph(FlowParagraph {
                runs: vec![FlowRun {
                    kind: FlowRunKind::Text(line),
                    format: RunFormat {
                        size: Some(950),
                        color: Some(Rgb::from_rgb(0x37, 0x41, 0x51)),
                        ..RunFormat::default()
                    },
                    ..FlowRun::default()
                }],
                ..FlowParagraph::default()
            }));
        }
    }
}

fn format_byte_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn append_plain_text(plain: &str, doc: &mut FlowDocument) {
    for line in plain.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let mut p = FlowParagraph::default();
        if !line.is_empty() {
            p.runs.push(FlowRun {
                kind: FlowRunKind::Text(line.to_string()),
                ..FlowRun::default()
            });
        }
        doc.body.push(Block::Paragraph(p));
    }
}

/// Sanitize HTML body, resolve `cid:` / `data:` images immediately, detect ALL external URL references
/// without making network calls, and emit structured `FlowDocument` blocks (R6, R8, R9, R10).
fn append_sanitized_html(
    html: &str,
    cid_media: &HashMap<String, (MediaFormat, Vec<u8>)>,
    doc: &mut FlowDocument,
    presentation: &mut Presentation,
    ext_refs: &mut Vec<ExternalResourceRef>,
    seen_non_image_urls: &mut HashSet<String>,
) {
    let mut cur_para = FlowParagraph::default();
    let mut in_para = false;
    let mut skip_depth: usize = 0;
    let mut in_style = false;
    let mut style_buf = String::new();
    let mut bold = false;
    let mut italic = false;
    let mut underline = false;
    let mut strike = false;
    let mut color_stack: Vec<Option<Rgb>> = Vec::new();
    let mut link_stack: Vec<Option<String>> = Vec::new();

    // Table state (single-level cleanly handled; nested tables fall back to paragraphs safely).
    let mut table_depth: usize = 0;
    let mut table_rows: Vec<FlowRow> = Vec::new();
    let mut cur_row_cells: Vec<FlowCell> = Vec::new();
    let mut cur_cell_blocks: Vec<Block> = Vec::new();
    let mut in_cell = false;

    let flush_para = |cur_para: &mut FlowParagraph,
                      in_para: &mut bool,
                      in_cell: bool,
                      cur_cell_blocks: &mut Vec<Block>,
                      doc: &mut FlowDocument| {
        if *in_para || !cur_para.runs.is_empty() {
            let p = std::mem::take(cur_para);
            if in_cell {
                cur_cell_blocks.push(Block::Paragraph(p));
            } else {
                doc.body.push(Block::Paragraph(p));
            }
            *in_para = false;
        }
    };

    let mut pos = 0usize;
    while pos < html.len() {
        let Some(lt_rel) = html[pos..].find('<') else {
            if skip_depth == 0 && !in_style {
                push_html_text(
                    &html[pos..],
                    &mut cur_para,
                    in_para,
                    bold,
                    italic,
                    underline,
                    strike,
                    color_stack.last().copied().flatten(),
                    link_stack.last().cloned().flatten(),
                );
            }
            break;
        };
        let text_chunk = &html[pos..pos + lt_rel];
        if in_style {
            style_buf.push_str(text_chunk);
        } else if skip_depth == 0 {
            push_html_text(
                text_chunk,
                &mut cur_para,
                in_para,
                bold,
                italic,
                underline,
                strike,
                color_stack.last().copied().flatten(),
                link_stack.last().cloned().flatten(),
            );
        }
        pos += lt_rel;
        let Some(gt_rel) = html[pos..].find('>') else {
            break;
        };
        let raw_tag = html[pos + 1..pos + gt_rel].trim();
        pos += gt_rel + 1;

        if raw_tag.starts_with('!') || raw_tag.starts_with('?') {
            continue;
        }
        let is_closing = raw_tag.starts_with('/');
        let tag_body = if is_closing {
            raw_tag[1..].trim()
        } else {
            raw_tag
        };
        let tag_name = tag_body
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        // Scan <style> blocks for external CSS url(http...) before discarding their text (T10).
        if tag_name == "style" {
            if is_closing {
                in_style = false;
                for ext_url in extract_css_external_urls(&style_buf) {
                    record_non_image_external_url(&ext_url, ext_refs, seen_non_image_urls);
                }
                style_buf.clear();
            } else if !tag_body.ends_with('/') {
                in_style = true;
                style_buf.clear();
            }
            continue;
        }

        // Scan <link rel="stylesheet" href="http..."> even inside <head> (T10).
        if tag_name == "link" && !is_closing {
            let rel = extract_html_attr(tag_body, "rel")
                .unwrap_or_default()
                .to_ascii_lowercase();
            if rel.contains("stylesheet")
                && let Some(href) = extract_html_attr(tag_body, "href")
                && let Some(ext_url) = normalize_external_url(&href)
            {
                record_non_image_external_url(&ext_url, ext_refs, seen_non_image_urls);
            }
            continue;
        }

        // Strip active/dangerous elements completely (R8 / T09).
        if matches!(
            tag_name.as_str(),
            "script" | "iframe" | "object" | "embed" | "applet" | "noscript" | "head" | "title"
        ) {
            if is_closing {
                skip_depth = skip_depth.saturating_sub(1);
            } else if !tag_body.ends_with('/') && tag_name != "embed" {
                skip_depth += 1;
            }
            continue;
        }
        if skip_depth > 0 || in_style {
            continue;
        }

        // Ignore <meta> (including http-equiv="refresh") and form elements (R8).
        if matches!(tag_name.as_str(), "meta" | "form" | "input" | "button" | "select" | "textarea") {
            continue;
        }

        // Check inline `style="...url(http...)..."` and `background="http..."` on ANY visible tag (T10).
        if !is_closing {
            if let Some(style_attr) = extract_html_attr(tag_body, "style") {
                for ext_url in extract_css_external_urls(&style_attr) {
                    record_non_image_external_url(&ext_url, ext_refs, seen_non_image_urls);
                }
            }
            if let Some(bg_attr) = extract_html_attr(tag_body, "background")
                && let Some(ext_url) = normalize_external_url(&bg_attr)
            {
                record_non_image_external_url(&ext_url, ext_refs, seen_non_image_urls);
            }
        }

        match tag_name.as_str() {
            "p" | "div" | "li" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
                if !is_closing {
                    in_para = true;
                    if let Some(lvl_ch) = tag_name.strip_prefix('h')
                        && let Ok(lvl) = lvl_ch.parse::<u8>()
                    {
                        cur_para.style = Some(format!("Heading{lvl}"));
                    }
                    if let Some(style) = extract_html_attr(tag_body, "style") {
                        let sl = style.to_ascii_lowercase();
                        if sl.contains("text-align:center") || sl.contains("text-align: center") {
                            cur_para.align = FlowAlign::Center;
                        } else if sl.contains("text-align:right") || sl.contains("text-align: right") {
                            cur_para.align = FlowAlign::Right;
                        } else if sl.contains("text-align:justify") || sl.contains("text-align: justify") {
                            cur_para.align = FlowAlign::Justify;
                        }
                    }
                    if tag_name == "li" {
                        cur_para.runs.push(FlowRun {
                            kind: FlowRunKind::Text("• ".to_string()),
                            ..FlowRun::default()
                        });
                    }
                }
            }
            "br" => {
                cur_para.runs.push(FlowRun {
                    kind: FlowRunKind::LineBreak,
                    ..FlowRun::default()
                });
            }
            "b" | "strong" => bold = !is_closing,
            "i" | "em" => italic = !is_closing,
            "u" => underline = !is_closing,
            "s" | "strike" | "del" => strike = !is_closing,
            "span" | "font" => {
                if is_closing {
                    color_stack.pop();
                } else {
                    let color = extract_html_attr(tag_body, "style")
                        .and_then(|st| extract_css_color(&st))
                        .or_else(|| {
                            extract_html_attr(tag_body, "color").and_then(|c| parse_hex_rgb(&c))
                        });
                    color_stack.push(color);
                }
            }
            "a" => {
                if is_closing {
                    link_stack.pop();
                } else {
                    // Sanitize href: only allow safe schemes (`http://`, `https://`, `mailto:`), NEVER `javascript:` (R8 / T09).
                    let safe_href = extract_html_attr(tag_body, "href").and_then(|h| {
                        let t = h.trim();
                        let low = t.to_ascii_lowercase();
                        if low.starts_with("http://")
                            || low.starts_with("https://")
                            || low.starts_with("mailto:")
                        {
                            Some(t.to_string())
                        } else {
                            None
                        }
                    });
                    link_stack.push(safe_href);
                }
            }
            "img" if !is_closing => {
                let src = extract_html_attr(tag_body, "src").unwrap_or_default();
                let alt = extract_html_attr(tag_body, "alt").unwrap_or_default();
                handle_html_img(
                    &src,
                    &alt,
                    cid_media,
                    &mut cur_para,
                    presentation,
                    ext_refs,
                );
            }
            "table" => {
                if is_closing {
                    if table_depth == 1 {
                        flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
                        if in_cell {
                            cur_row_cells.push(FlowCell {
                                blocks: std::mem::take(&mut cur_cell_blocks),
                                ..FlowCell::default()
                            });
                            in_cell = false;
                        }
                        if !cur_row_cells.is_empty() {
                            table_rows.push(FlowRow {
                                cells: std::mem::take(&mut cur_row_cells),
                                ..FlowRow::default()
                            });
                        }
                        if !table_rows.is_empty() {
                            doc.body.push(Block::Table(FlowTable {
                                rows: std::mem::take(&mut table_rows),
                                ..FlowTable::default()
                            }));
                        }
                    }
                    table_depth = table_depth.saturating_sub(1);
                } else {
                    flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
                    table_depth += 1;
                }
            }
            "tr" if table_depth == 1 => {
                if is_closing {
                    flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
                    if in_cell {
                        cur_row_cells.push(FlowCell {
                            blocks: std::mem::take(&mut cur_cell_blocks),
                            ..FlowCell::default()
                        });
                        in_cell = false;
                    }
                    if !cur_row_cells.is_empty() {
                        table_rows.push(FlowRow {
                            cells: std::mem::take(&mut cur_row_cells),
                            ..FlowRow::default()
                        });
                    }
                }
            }
            "td" | "th" if table_depth == 1 => {
                if is_closing {
                    flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
                    if in_cell {
                        if cur_cell_blocks.is_empty() {
                            cur_cell_blocks.push(Block::Paragraph(FlowParagraph::default()));
                        }
                        cur_row_cells.push(FlowCell {
                            blocks: std::mem::take(&mut cur_cell_blocks),
                            ..FlowCell::default()
                        });
                        in_cell = false;
                    }
                } else {
                    in_cell = true;
                    cur_cell_blocks.clear();
                }
            }
            _ => {}
        }
    }
    flush_para(&mut cur_para, &mut in_para, in_cell, &mut cur_cell_blocks, doc);
}

#[allow(clippy::too_many_arguments)]
fn push_html_text(
    chunk: &str,
    cur_para: &mut FlowParagraph,
    in_para: bool,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: Option<Rgb>,
    link_url: Option<String>,
) {
    let decoded = html_unescape(chunk);
    let normalized = decoded.replace(['\r', '\n', '\t'], " ");
    if normalized.trim().is_empty() && (!in_para || cur_para.runs.is_empty()) {
        return;
    }
    let mut format = RunFormat::default();
    if bold {
        format.bold = Some(true);
    }
    if italic {
        format.italic = Some(true);
    }
    if underline {
        format.underline = Some(true);
    }
    if strike {
        format.strike = Some(true);
    }
    if let Some(c) = color {
        format.color = Some(c);
    }
    let link = link_url.map(Link::Url);
    cur_para.runs.push(FlowRun {
        kind: FlowRunKind::Text(normalized),
        format,
        link,
        ..FlowRun::default()
    });
}

fn handle_html_img(
    src: &str,
    alt: &str,
    cid_media: &HashMap<String, (MediaFormat, Vec<u8>)>,
    cur_para: &mut FlowParagraph,
    presentation: &mut Presentation,
    ext_refs: &mut Vec<ExternalResourceRef>,
) {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return;
    }
    let low = trimmed.to_ascii_lowercase();

    // 1. `cid:` inline MIME image (R6 / T06)
    if low.starts_with("cid:") {
        let key = normalize_cid(trimmed);
        if let Some((fmt, bytes)) = cid_media.get(&key) {
            embed_picture_run(cur_para, presentation, *fmt, bytes.clone(), alt);
        }
        return;
    }

    // 2. `data:image/...;base64,...` inline image (R6 / T06)
    if low.starts_with("data:image/") {
        if let Some((meta, payload)) = trimmed.split_once(',')
            && meta.to_ascii_lowercase().contains(";base64")
        {
            let bytes = decode_base64_lenient(payload.as_bytes());
            if let Some(fmt) = sniff_raster_media_format(&bytes)
                && crate::image_limit::declared_size(&bytes)
                    .is_some_and(|(w, h)| crate::image_limit::within(w, h))
            {
                embed_picture_run(cur_para, presentation, fmt, bytes, alt);
            }
        }
        return;
    }

    // 3. External HTTP(S) / protocol-relative `//...` image: DO NOT FETCH!
    // Emit a lightweight placeholder PNG + record ExternalResourceRef (R9, R10, D5 Option A).
    if let Some(ext_url) = normalize_external_url(trimmed)
        && ext_refs.len() < MAX_EXTERNAL_RESOURCES
    {
        let idx = ext_refs.len();
        let placeholder_png = build_placeholder_png(idx);
        let media_id = push_media(presentation, MediaFormat::Png, placeholder_png);
        // Lightweight placeholder box (~120x36 pt = 1,524,000 x 457,200 EMU).
        cur_para.runs.push(FlowRun {
            kind: FlowRunKind::Picture {
                media: media_id,
                size: EmuSize::new(1_524_000, 457_200),
                look: PictureLook::default(),
            },
            ..FlowRun::default()
        });
        if !alt.trim().is_empty() {
            cur_para.runs.push(FlowRun {
                kind: FlowRunKind::Text(format!(" [{alt}]")),
                format: RunFormat {
                    italic: Some(true),
                    size: Some(900),
                    color: Some(Rgb::from_rgb(0x6B, 0x72, 0x80)),
                    ..RunFormat::default()
                },
                ..FlowRun::default()
            });
        }
        ext_refs.push(ExternalResourceRef {
            url: ext_url,
            placeholder_media: Some(media_id),
            alt: alt.to_string(),
            loaded: false,
            auto_load: false,
            explicit_width: None,
            explicit_height: None,
        });
    }
}

fn push_media(presentation: &mut Presentation, format: MediaFormat, bytes: Vec<u8>) -> MediaId {
    let next = presentation.media.iter().map(|m| m.id.0).max().unwrap_or(0).saturating_add(1);
    let id = MediaId(next);
    presentation.media.push(Media { id, format, data: Arc::from(bytes) });
    id
}

fn embed_picture_run(
    cur_para: &mut FlowParagraph,
    presentation: &mut Presentation,
    format: MediaFormat,
    bytes: Vec<u8>,
    _alt: &str,
) {
    let size = image_emu_size(&bytes);
    let media_id = push_media(presentation, format, bytes);
    cur_para.runs.push(FlowRun {
        kind: FlowRunKind::Picture {
            media: media_id,
            size,
            look: PictureLook::default(),
        },
        ..FlowRun::default()
    });
}

/// Compute display EMU size from raster image pixel dimensions at 96 dpi, capped to body width.
pub fn image_emu_size(bytes: &[u8]) -> EmuSize {
    let (w_px, h_px) = crate::image_limit::declared_size(bytes).unwrap_or((160, 120));
    let mut w_emu = i64::from(w_px.max(1)) * 9525; // 914400 / 96 = 9525 EMU/px
    let mut h_emu = i64::from(h_px.max(1)) * 9525;
    if w_emu > MAX_INLINE_IMAGE_WIDTH_EMU {
        h_emu = ((h_emu as f64) * (MAX_INLINE_IMAGE_WIDTH_EMU as f64 / w_emu as f64))
            .round()
            .max(9525.0) as i64;
        w_emu = MAX_INLINE_IMAGE_WIDTH_EMU;
    }
    EmuSize::new(w_emu, h_emu)
}

fn normalize_external_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        Some(t.to_string())
    } else if let Some(rest) = t.strip_prefix("//") {
        if rest.is_empty() || rest.starts_with('/') {
            None
        } else {
            Some(format!("https://{rest}"))
        }
    } else {
        None
    }
}

fn record_non_image_external_url(
    url: &str,
    ext_refs: &mut Vec<ExternalResourceRef>,
    seen: &mut HashSet<String>,
) {
    if ext_refs.len() >= MAX_EXTERNAL_RESOURCES {
        return;
    }
    if seen.insert(url.to_string()) {
        ext_refs.push(ExternalResourceRef {
            url: url.to_string(),
            placeholder_media: None,
            alt: String::new(),
            loaded: false,
            auto_load: false,
            explicit_width: None,
            explicit_height: None,
        });
    }
}

/// Extract external URLs inside CSS `url(...)` declarations (e.g. `background-image: url(https://...)`).
fn extract_css_external_urls(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = css.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("url(") {
        let start = pos + rel + 4;
        let Some(end_rel) = css[start..].find(')') else {
            break;
        };
        let raw = css[start..start + end_rel]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'');
        if let Some(ext) = normalize_external_url(raw) {
            out.push(ext);
        }
        pos = start + end_rel + 1;
    }
    out
}

fn extract_html_attr(tag_body: &str, attr_name: &str) -> Option<String> {
    let bytes = tag_body.as_bytes();
    let target = attr_name.as_bytes();
    let mut i = 0usize;
    // Skip tag name.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &bytes[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let v = &tag_body[v_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                Some(v)
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                Some(&tag_body[v_start..i])
            }
        } else {
            None
        };
        if name.eq_ignore_ascii_case(target) {
            return val.map(html_unescape);
        }
    }
    None
}

fn extract_css_color(style: &str) -> Option<Rgb> {
    let lower = style.to_ascii_lowercase();
    let idx = lower.find("color:")?;
    let after = style[idx + 6..].trim_start();
    let tok = after.split([';', ' ', '\t']).next().unwrap_or("");
    parse_hex_rgb(tok)
}

fn parse_hex_rgb(s: &str) -> Option<Rgb> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() == 6 {
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Rgb::from_rgb(((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8))
    } else if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
        Some(Rgb::from_rgb(r * 17, g * 17, b * 17))
    } else {
        None
    }
}

// limit-ok: unescaped HTML string is at most input length, bounded by MAX_FILE_BYTES
fn html_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi_rel) = s[i + 1..].find(';').filter(|&r| r <= 12)
        {
            let entity = &s[i + 1..i + 1 + semi_rel];
            let decoded: Option<char> = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                i += semi_rel + 2;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Build a valid 32x16 light-gray bordered placeholder PNG tagged with a PNG `tEXt` chunk
/// `ibisExt\0<idx>` so we can match it cleanly to `ExternalResourceRef[idx]` after DOCX roundtrip.
// limit-ok: constant 32x16 placeholder PNG (under 512 bytes)
pub(crate) fn build_placeholder_png(idx: usize) -> Vec<u8> {
    const W: u32 = 32;
    const H: u32 = 16;
    let mut img = image::RgbaImage::from_pixel(W, H, image::Rgba([0xF3, 0xF4, 0xF6, 0xFF]));
    let border = image::Rgba([0xD1, 0xD5, 0xDB, 0xFF]);
    for x in 0..W {
        img.put_pixel(x, 0, border);
        img.put_pixel(x, H - 1, border);
    }
    for y in 0..H {
        img.put_pixel(0, y, border);
        img.put_pixel(W - 1, y, border);
    }
    let mut png = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    // Insert a PNG `tEXt` chunk right before `IEND` (last 12 bytes).
    if png.len() >= 12 {
        let mut payload = Vec::with_capacity(PLACEHOLDER_TAG_PREFIX.len() + 12);
        payload.extend_from_slice(PLACEHOLDER_TAG_PREFIX);
        payload.extend_from_slice(idx.to_string().as_bytes());
        let mut chunk = Vec::with_capacity(12 + payload.len());
        chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        chunk.extend_from_slice(b"tEXt");
        chunk.extend_from_slice(&payload);
        let crc = crc32_ieee(&chunk[4..]);
        chunk.extend_from_slice(&crc.to_be_bytes());
        let iend_pos = png.len() - 12;
        png.splice(iend_pos..iend_pos, chunk);
    }
    png
}

/// Extract the `ExternalResourceRef` index from a placeholder PNG generated by [`build_placeholder_png`].
pub fn extract_placeholder_index(png: &[u8]) -> Option<usize> {
    if png.len() < 32 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8usize;
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let kind = &png[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len)?;
        if data_end + 4 > png.len() {
            break;
        }
        if kind == b"tEXt" {
            let chunk_data = &png[data_start..data_end];
            if let Some(rest) = chunk_data.strip_prefix(PLACEHOLDER_TAG_PREFIX) {
                return std::str::from_utf8(rest).ok()?.parse::<usize>().ok();
            }
        }
        pos = data_end + 4;
    }
    None
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
