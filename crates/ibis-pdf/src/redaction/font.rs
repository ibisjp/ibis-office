// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! PDF font metrics, encoding, CMap (`/ToUnicode` & `/Encoding`), and PDFDocEncoding
//! tables for glyph-level irreversible redaction and leak-0 verification (#405).

use std::collections::HashMap;

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, Lexer, Token};
use crate::redaction::content::Matrix;
use crate::{Error, Result};

/// Writing mode of a PDF font (ISO 32000-1 §9.7.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritingMode {
    Horizontal,
    Vertical,
}

/// A single decoded glyph token from a PDF string operand (`Tj` / `TJ` / `'` / `"`).
#[derive(Clone, Debug)]
pub struct DecodedGlyph {
    /// Raw byte slice of this character code in the content stream string.
    pub raw_bytes: Vec<u8>,
    /// Numeric character code (1-byte or 2-byte big-endian; up to 4 bytes for custom CMaps).
    pub code: u32,
    /// Horizontal advance in 1000-unit glyph space (or font-matrix units scaled by 1000 for Type3).
    pub width_1000: f64,
    /// Vertical displacement in 1000-unit glyph space (negative = downward, for `WritingMode::Vertical`).
    pub v_disp_1000: f64,
    /// Vertical origin vector `(vx, vy)` in 1000-unit glyph space (for `WritingMode::Vertical`).
    pub v_origin_1000: (f64, f64),
    /// Whether this glyph is the single-byte ASCII space (`0x20`) that receives `Tw` word spacing.
    pub is_word_space: bool,
    /// Decoded Unicode text (empty if `/ToUnicode` and encoding cannot map to Unicode).
    pub unicode: String,
}

/// Code-space range from a CMap (`begincodespacerange ... endcodespacerange`).
#[derive(Clone, Debug)]
pub struct CodeSpaceRange {
    pub len: usize,
    pub low: Vec<u8>,
    pub high: Vec<u8>,
}

/// Parsed `/ToUnicode` CMap (forward & reverse lookup).
#[derive(Clone, Debug, Default)]
pub struct ToUnicodeMap {
    pub code_spaces: Vec<CodeSpaceRange>,
    /// Map from raw character-code bytes to decoded Unicode string.
    pub forward: HashMap<Vec<u8>, String>,
    /// Reverse map from single Unicode char (or multi-char ligature) to raw byte sequences.
    pub reverse_single: HashMap<char, Vec<Vec<u8>>>,
    pub reverse_multi: Vec<(String, Vec<u8>)>,
}

impl ToUnicodeMap {
    pub fn parse(stream_bytes: &[u8]) -> Self {
        let mut map = Self::default();
        let mut lexer = Lexer::new(stream_bytes, 0);
        let mut tokens: Vec<Token> = Vec::new();
        while let Ok(tok) = lexer.next_token() {
            if matches!(tok, Token::End) {
                break;
            }
            tokens.push(tok);
        }

        let mut i = 0usize;
        while i < tokens.len() {
            match &tokens[i] {
                Token::Keyword(k) if k == b"begincodespacerange" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endcodespacerange") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(lo))),
                            Some(Token::Obj(CosObj::Str(hi))),
                        ) = (tokens.get(i), tokens.get(i + 1))
                        {
                            let lb = lo.as_bytes().to_vec();
                            let hb = hi.as_bytes().to_vec();
                            if !lb.is_empty() && lb.len() == hb.len() && lb.len() <= 4 {
                                map.code_spaces.push(CodeSpaceRange {
                                    len: lb.len(),
                                    low: lb,
                                    high: hb,
                                });
                            }
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                Token::Keyword(k) if k == b"beginbfchar" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endbfchar") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(src))),
                            Some(Token::Obj(CosObj::Str(dst))),
                        ) = (tokens.get(i), tokens.get(i + 1))
                        {
                            let s = decode_utf16be_raw(dst.as_bytes());
                            if !s.is_empty() {
                                map.insert(src.as_bytes().to_vec(), s);
                            }
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                Token::Keyword(k) if k == b"beginbfrange" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endbfrange") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(lo))),
                            Some(Token::Obj(CosObj::Str(hi))),
                            Some(Token::Obj(dst_obj)),
                        ) = (tokens.get(i), tokens.get(i + 1), tokens.get(i + 2))
                        {
                            let lo_bytes = lo.as_bytes();
                            let hi_bytes = hi.as_bytes();
                            if !lo_bytes.is_empty()
                                && lo_bytes.len() == hi_bytes.len()
                                && lo_bytes.len() <= 4
                            {
                                let start = bytes_to_u32(lo_bytes);
                                let end = bytes_to_u32(hi_bytes);
                                // Guard against hostile 4-byte ranges spanning millions of codes.
                                let count = end.saturating_sub(start).min(65_535);
                                match dst_obj {
                                    CosObj::Str(dst) => {
                                        let mut cur_dst = dst.as_bytes().to_vec();
                                        for offset in 0..=count {
                                            let code_bytes =
                                                u32_to_bytes(start + offset, lo_bytes.len());
                                            let text = decode_utf16be_raw(&cur_dst);
                                            if !text.is_empty() {
                                                map.insert(code_bytes, text);
                                            }
                                            increment_be_bytes(&mut cur_dst);
                                        }
                                    }
                                    CosObj::Array(arr) => {
                                        for (offset, item) in arr.iter().enumerate() {
                                            if offset as u32 > count {
                                                break;
                                            }
                                            if let CosObj::Str(dst) = item {
                                                let code_bytes = u32_to_bytes(
                                                    start + offset as u32,
                                                    lo_bytes.len(),
                                                );
                                                let text = decode_utf16be_raw(dst.as_bytes());
                                                if !text.is_empty() {
                                                    map.insert(code_bytes, text);
                                                }
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                }
                _ => {
                    i += 1;
                }
            }
        }
        map
    }

    fn insert(&mut self, code: Vec<u8>, text: String) {
        self.forward.insert(code.clone(), text.clone());
        let mut chars = text.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            let entry = self.reverse_single.entry(ch).or_default();
            if !entry.contains(&code) {
                entry.push(code);
            }
        } else if !text.is_empty() {
            self.reverse_multi.push((text, code));
        }
    }
}

/// Embedded encoding CMap (mapping character code bytes -> CID).
#[derive(Clone, Debug, Default)]
pub struct CidCMap {
    pub wmode: WritingMode,
    pub code_spaces: Vec<CodeSpaceRange>,
    pub cid_map: HashMap<Vec<u8>, u32>,
}

impl Default for WritingMode {
    fn default() -> Self {
        Self::Horizontal
    }
}

impl CidCMap {
    pub fn parse(stream_bytes: &[u8], dict_wmode: Option<i64>) -> Result<Self> {
        let mut cmap = Self {
            wmode: if dict_wmode == Some(1) {
                WritingMode::Vertical
            } else {
                WritingMode::Horizontal
            },
            ..Self::default()
        };
        let mut lexer = Lexer::new(stream_bytes, 0);
        let mut tokens: Vec<Token> = Vec::new();
        while let Ok(tok) = lexer.next_token() {
            if matches!(tok, Token::End) {
                break;
            }
            tokens.push(tok);
        }

        let mut i = 0usize;
        while i < tokens.len() {
            match &tokens[i] {
                Token::Obj(CosObj::Name(n)) if n == b"WMode" => {
                    if let Some(Token::Obj(CosObj::Int(w))) = tokens.get(i + 1) {
                        cmap.wmode = if *w == 1 {
                            WritingMode::Vertical
                        } else {
                            WritingMode::Horizontal
                        };
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                Token::Keyword(k) if k == b"begincodespacerange" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endcodespacerange") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(lo))),
                            Some(Token::Obj(CosObj::Str(hi))),
                        ) = (tokens.get(i), tokens.get(i + 1))
                        {
                            let lb = lo.as_bytes().to_vec();
                            let hb = hi.as_bytes().to_vec();
                            if !lb.is_empty() && lb.len() == hb.len() && lb.len() <= 4 {
                                cmap.code_spaces.push(CodeSpaceRange {
                                    len: lb.len(),
                                    low: lb,
                                    high: hb,
                                });
                            }
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                Token::Keyword(k) if k == b"begincidchar" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endcidchar") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(src))),
                            Some(Token::Obj(CosObj::Int(cid))),
                        ) = (tokens.get(i), tokens.get(i + 1))
                        {
                            if *cid >= 0 {
                                cmap.cid_map.insert(src.as_bytes().to_vec(), *cid as u32);
                            }
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                Token::Keyword(k) if k == b"begincidrange" => {
                    i += 1;
                    while i < tokens.len() {
                        if matches!(&tokens[i], Token::Keyword(k) if k == b"endcidrange") {
                            i += 1;
                            break;
                        }
                        if let (
                            Some(Token::Obj(CosObj::Str(lo))),
                            Some(Token::Obj(CosObj::Str(hi))),
                            Some(Token::Obj(CosObj::Int(cid_start))),
                        ) = (tokens.get(i), tokens.get(i + 1), tokens.get(i + 2))
                        {
                            let lb = lo.as_bytes();
                            let hb = hi.as_bytes();
                            if !lb.is_empty() && lb.len() == hb.len() && lb.len() <= 4 && *cid_start >= 0 {
                                let start = bytes_to_u32(lb);
                                let end = bytes_to_u32(hb);
                                let count = end.saturating_sub(start).min(65_535);
                                for off in 0..=count {
                                    let code_bytes = u32_to_bytes(start + off, lb.len());
                                    cmap.cid_map.insert(code_bytes, (*cid_start as u32) + off);
                                }
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                }
                _ => {
                    i += 1;
                }
            }
        }
        if cmap.code_spaces.is_empty() {
            return Err(Error::new("embedded CMap stream missing codespacerange"));
        }
        Ok(cmap)
    }

    fn next_code<'a>(&self, bytes: &'a [u8]) -> Option<(&'a [u8], u32)> {
        for cs in &self.code_spaces {
            if bytes.len() >= cs.len {
                let slice = &bytes[..cs.len];
                if slice >= cs.low.as_slice() && slice <= cs.high.as_slice() {
                    let cid = self.cid_map.get(slice).copied().unwrap_or_else(|| bytes_to_u32(slice));
                    return Some((slice, cid));
                }
            }
        }
        None
    }
}

/// Specific encoding/metrics model of a resolved PDF font.
#[derive(Clone, Debug)]
pub enum FontKind {
    /// Type0 composite font with Identity-H/V, UTF-16 CMap, or parsed embedded CMap stream.
    Type0 {
        wmode: WritingMode,
        encoding: Type0Encoding,
        default_width: f64,
        widths: HashMap<u32, f64>,
        default_v_disp: f64,
        default_v_origin_y: f64,
        v_metrics: HashMap<u32, (f64, f64, f64)>, // cid -> (w1y, vx, vy)
    },
    /// 1-byte simple font (`/Type1`, `/MMType1`, `/TrueType`).
    Simple {
        widths: [f64; 256],
        byte_to_unicode: [Option<char>; 256],
    },
    /// Type3 user-defined font (`/Subtype /Type3`).
    Type3 {
        font_matrix: Matrix,
        widths: [f64; 256],
        byte_to_unicode: [Option<char>; 256],
    },
    /// Font subtype or CMap that cannot be accurately measured or decoded (fail-closed per R3/R10).
    Unsupported(String),
}

#[derive(Clone, Debug)]
pub enum Type0Encoding {
    Identity2Byte,
    Utf16,
    Embedded(CidCMap),
}

/// Resolved PDF font ready for glyph layout, redaction, and leak verification.
#[derive(Clone, Debug)]
pub struct ResolvedFont {
    pub name: String,
    pub kind: FontKind,
    pub to_unicode: Option<ToUnicodeMap>,
    /// Ascent in 1000-unit glyph space (positive upward from baseline).
    pub ascent_1000: f64,
    /// Descent in 1000-unit glyph space (negative downward from baseline).
    pub descent_1000: f64,
}

impl ResolvedFont {
    pub fn is_unsupported(&self) -> Option<&str> {
        match &self.kind {
            FontKind::Unsupported(reason) => Some(reason.as_str()),
            _ => None,
        }
    }

    pub fn writing_mode(&self) -> WritingMode {
        match &self.kind {
            FontKind::Type0 { wmode, .. } => *wmode,
            _ => WritingMode::Horizontal,
        }
    }

    /// Decode a PDF content-stream string operand into individual glyphs with widths and Unicode.
    pub fn decode_glyphs(&self, bytes: &[u8]) -> Result<Vec<DecodedGlyph>> {
        match &self.kind {
            FontKind::Unsupported(reason) => Err(Error::new(reason.clone())),
            FontKind::Type0 {
                wmode,
                encoding,
                default_width,
                widths,
                default_v_disp,
                default_v_origin_y,
                v_metrics,
            } => {
                let mut out = Vec::new();
                let mut i = 0usize;
                while i < bytes.len() {
                    let (raw_slice, cid, code) = match encoding {
                        Type0Encoding::Identity2Byte => {
                            if i + 2 <= bytes.len() {
                                let sl = &bytes[i..i + 2];
                                let c = u32::from(u16::from_be_bytes([sl[0], sl[1]]));
                                i += 2;
                                (sl, c, c)
                            } else {
                                let sl = &bytes[i..i + 1];
                                let c = u32::from(sl[0]);
                                i += 1;
                                (sl, c, c)
                            }
                        }
                        Type0Encoding::Utf16 => {
                            if i + 2 <= bytes.len() {
                                let u1 = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
                                if (0xD800..=0xDBFF).contains(&u1) && i + 4 <= bytes.len() {
                                    let sl = &bytes[i..i + 4];
                                    let u2 = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]);
                                    let cp = 0x10000
                                        + ((u32::from(u1 - 0xD800) << 10) | u32::from(u2 - 0xDC00));
                                    i += 4;
                                    (sl, cp, cp)
                                } else {
                                    let sl = &bytes[i..i + 2];
                                    let c = u32::from(u1);
                                    i += 2;
                                    (sl, c, c)
                                }
                            } else {
                                let sl = &bytes[i..i + 1];
                                let c = u32::from(sl[0]);
                                i += 1;
                                (sl, c, c)
                            }
                        }
                        Type0Encoding::Embedded(cmap) => {
                            if let Some((sl, cid)) = cmap.next_code(&bytes[i..]) {
                                let c = bytes_to_u32(sl);
                                i += sl.len();
                                (sl, cid, c)
                            } else {
                                return Err(Error::new(format!(
                                    "font {} byte 0x{:02X} outside CMap codespace",
                                    self.name, bytes[i]
                                )));
                            }
                        }
                    };

                    let w0 = widths.get(&cid).copied().unwrap_or(*default_width);
                    let (v_disp, vx, vy) = match v_metrics.get(&cid).copied() {
                        Some((w1, vx, vy)) => (w1, vx, vy),
                        None => (*default_v_disp, w0 * 0.5, *default_v_origin_y),
                    };

                    let unicode = if let Some(tu) = &self.to_unicode
                        && let Some(s) = tu.forward.get(raw_slice)
                    {
                        s.clone()
                    } else if matches!(encoding, Type0Encoding::Utf16) {
                        char::from_u32(cid).map(|c| c.to_string()).unwrap_or_default()
                    } else {
                        String::new()
                    };

                    out.push(DecodedGlyph {
                        raw_bytes: raw_slice.to_vec(),
                        code,
                        width_1000: w0,
                        v_disp_1000: if *wmode == WritingMode::Vertical { v_disp } else { 0.0 },
                        v_origin_1000: (vx, vy),
                        is_word_space: raw_slice.len() == 1 && raw_slice[0] == 0x20,
                        unicode,
                    });
                }
                Ok(out)
            }
            FontKind::Simple {
                widths,
                byte_to_unicode,
            } => {
                // limit-ok: 1 glyph per byte of string slice already in memory
                let mut out = Vec::with_capacity(bytes.len());
                for &b in bytes {
                    let raw = vec![b];
                    let unicode = if let Some(tu) = &self.to_unicode
                        && let Some(s) = tu.forward.get(&raw)
                    {
                        s.clone()
                    } else {
                        byte_to_unicode[usize::from(b)]
                            .map(|c| c.to_string())
                            .unwrap_or_default()
                    };
                    out.push(DecodedGlyph {
                        raw_bytes: raw,
                        code: u32::from(b),
                        width_1000: widths[usize::from(b)],
                        v_disp_1000: 0.0,
                        v_origin_1000: (0.0, 0.0),
                        is_word_space: b == 0x20,
                        unicode,
                    });
                }
                Ok(out)
            }
            FontKind::Type3 {
                font_matrix,
                widths,
                byte_to_unicode,
            } => {
                // Convert Type3 glyph width from glyph space through FontMatrix into 1000-unit text space.
                let scale_x = font_matrix.0[0] * 1000.0;
                // limit-ok: 1 glyph per byte of string slice already in memory
                let mut out = Vec::with_capacity(bytes.len());
                for &b in bytes {
                    let raw = vec![b];
                    let unicode = if let Some(tu) = &self.to_unicode
                        && let Some(s) = tu.forward.get(&raw)
                    {
                        s.clone()
                    } else {
                        byte_to_unicode[usize::from(b)]
                            .map(|c| c.to_string())
                            .unwrap_or_default()
                    };
                    out.push(DecodedGlyph {
                        raw_bytes: raw,
                        code: u32::from(b),
                        width_1000: widths[usize::from(b)] * scale_x,
                        v_disp_1000: 0.0,
                        v_origin_1000: (0.0, 0.0),
                        is_word_space: b == 0x20,
                        unicode,
                    });
                }
                Ok(out)
            }
        }
    }

    /// Encode a forbidden phrase into possible raw byte sequences under this font's encoding
    /// (for R12 leak verification of font-encoded byte strings).
    pub fn encode_phrase_variants(&self, phrase: &str) -> Vec<Vec<u8>> {
        if phrase.is_empty() {
            return Vec::new();
        }
        let mut results: Vec<Vec<u8>> = Vec::new();

        // 1. Reverse via /ToUnicode CMap if present.
        if let Some(tu) = &self.to_unicode {
            let mut partials: Vec<Vec<u8>> = vec![Vec::new()];
            let mut ok = true;
            for ch in phrase.chars() {
                if let Some(codes) = tu.reverse_single.get(&ch) {
                    let mut next = Vec::new();
                    for prefix in &partials {
                        for code in codes {
                            if next.len() >= 16 {
                                break;
                            }
                            let mut combined = prefix.clone();
                            combined.extend_from_slice(code);
                            next.push(combined);
                        }
                    }
                    partials = next;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                for seq in partials {
                    if !seq.is_empty() && !results.contains(&seq) {
                        results.push(seq);
                    }
                }
            }
        }

        // 2. Reverse via 1-byte simple/Type3 encoding table.
        let byte_table = match &self.kind {
            FontKind::Simple { byte_to_unicode, .. } | FontKind::Type3 { byte_to_unicode, .. } => {
                Some(byte_to_unicode)
            }
            _ => None,
        };
        if let Some(table) = byte_table {
            let mut seq = Vec::new();
            let mut all_mapped = true;
            for ch in phrase.chars() {
                if let Some(byte) = table.iter().position(|c| *c == Some(ch)) {
                    seq.push(byte as u8);
                } else {
                    all_mapped = false;
                    break;
                }
            }
            if all_mapped && !seq.is_empty() && !results.contains(&seq) {
                results.push(seq);
            }
        }

        // 3. UTF-16 CMap direct encoding.
        if matches!(
            &self.kind,
            FontKind::Type0 {
                encoding: Type0Encoding::Utf16,
                ..
            }
        ) {
            let mut seq = Vec::new();
            for u in phrase.encode_utf16() {
                seq.extend_from_slice(&u.to_be_bytes());
            }
            if !seq.is_empty() && !results.contains(&seq) {
                results.push(seq);
            }
        }

        results
    }
}

/// Resolve a PDF `/Font` dictionary from `container`.
pub fn resolve_font(
    container: &mut PdfContainer,
    resource_name: &str,
    font_obj: &CosObj,
) -> Result<ResolvedFont> {
    let resolved = container.deref(font_obj)?;
    let Some(dict) = resolved.as_dict() else {
        return Ok(ResolvedFont {
            name: resource_name.to_string(),
            kind: FontKind::Unsupported(format!("font {resource_name} is not a dictionary")),
            to_unicode: None,
            ascent_1000: 850.0,
            descent_1000: -250.0,
        });
    };

    let to_unicode = match dict.get(b"ToUnicode") {
        Some(obj) => {
            if let Ok(CosObj::Stream { dict: sdict, data }) = container.deref(obj)
                && let Ok(decoded) = container.decode_stream(&sdict, &data)
            {
                Some(ToUnicodeMap::parse(&decoded))
            } else {
                None
            }
        }
        None => None,
    };

    let subtype = dict.get_name(b"Subtype").unwrap_or_default();
    match subtype {
        b"Type0" => resolve_type0_font(container, resource_name, dict, to_unicode),
        b"Type1" | b"MMType1" | b"TrueType" => {
            resolve_simple_font(container, resource_name, dict, to_unicode)
        }
        b"Type3" => resolve_type3_font(container, resource_name, dict, to_unicode),
        other => Ok(ResolvedFont {
            name: resource_name.to_string(),
            kind: FontKind::Unsupported(format!(
                "unsupported font subtype /{} for font {}",
                String::from_utf8_lossy(other),
                resource_name
            )),
            to_unicode,
            ascent_1000: 850.0,
            descent_1000: -250.0,
        }),
    }
}

fn resolve_type0_font(
    container: &mut PdfContainer,
    resource_name: &str,
    dict: &CosDict,
    to_unicode: Option<ToUnicodeMap>,
) -> Result<ResolvedFont> {
    let (wmode, encoding) = match dict.get(b"Encoding") {
        Some(CosObj::Name(name)) => match name.as_slice() {
            b"Identity-H" => (WritingMode::Horizontal, Type0Encoding::Identity2Byte),
            b"Identity-V" => (WritingMode::Vertical, Type0Encoding::Identity2Byte),
            b"UniJIS-UTF16-H"
            | b"UniJIS2004-UTF16-H"
            | b"UniGB-UTF16-H"
            | b"UniCNS-UTF16-H"
            | b"UniKS-UTF16-H" => (WritingMode::Horizontal, Type0Encoding::Utf16),
            b"UniJIS-UTF16-V"
            | b"UniJIS2004-UTF16-V"
            | b"UniGB-UTF16-V"
            | b"UniCNS-UTF16-V"
            | b"UniKS-UTF16-V" => (WritingMode::Vertical, Type0Encoding::Utf16),
            other => {
                return Ok(ResolvedFont {
                    name: resource_name.to_string(),
                    kind: FontKind::Unsupported(format!(
                        "unsupported Type0 CMap encoding /{} for font {}",
                        String::from_utf8_lossy(other),
                        resource_name
                    )),
                    to_unicode,
                    ascent_1000: 880.0,
                    descent_1000: -120.0,
                });
            }
        },
        Some(enc_obj) => {
            let resolved_enc = container.deref(enc_obj)?;
            if let CosObj::Stream { dict: sdict, data } = resolved_enc {
                let decoded = container.decode_stream(&sdict, &data)?;
                match CidCMap::parse(&decoded, sdict.get_int(b"WMode")) {
                    Ok(cmap) => {
                        let wm = cmap.wmode;
                        (wm, Type0Encoding::Embedded(cmap))
                    }
                    Err(e) => {
                        return Ok(ResolvedFont {
                            name: resource_name.to_string(),
                            kind: FontKind::Unsupported(format!(
                                "unparseable CMap for font {resource_name}: {e}"
                            )),
                            to_unicode,
                            ascent_1000: 880.0,
                            descent_1000: -120.0,
                        });
                    }
                }
            } else {
                return Ok(ResolvedFont {
                    name: resource_name.to_string(),
                    kind: FontKind::Unsupported(format!(
                        "invalid /Encoding for Type0 font {resource_name}"
                    )),
                    to_unicode,
                    ascent_1000: 880.0,
                    descent_1000: -120.0,
                });
            }
        }
        None => {
            return Ok(ResolvedFont {
                name: resource_name.to_string(),
                kind: FontKind::Unsupported(format!("Type0 font {resource_name} missing /Encoding")),
                to_unicode,
                ascent_1000: 880.0,
                descent_1000: -120.0,
            });
        }
    };

    let Some(desc_arr_obj) = dict.get(b"DescendantFonts") else {
        return Ok(ResolvedFont {
            name: resource_name.to_string(),
            kind: FontKind::Unsupported(format!(
                "Type0 font {resource_name} missing /DescendantFonts"
            )),
            to_unicode,
            ascent_1000: 880.0,
            descent_1000: -120.0,
        });
    };
    let desc_arr = container.deref(desc_arr_obj)?;
    let Some(first_desc) = desc_arr.as_array().and_then(|a| a.first()) else {
        return Ok(ResolvedFont {
            name: resource_name.to_string(),
            kind: FontKind::Unsupported(format!(
                "Type0 font {resource_name} has empty /DescendantFonts"
            )),
            to_unicode,
            ascent_1000: 880.0,
            descent_1000: -120.0,
        });
    };
    let desc_obj = container.deref(first_desc)?;
    let Some(desc_dict) = desc_obj.as_dict() else {
        return Ok(ResolvedFont {
            name: resource_name.to_string(),
            kind: FontKind::Unsupported(format!(
                "Type0 font {resource_name} descendant is not a dictionary"
            )),
            to_unicode,
            ascent_1000: 880.0,
            descent_1000: -120.0,
        });
    };

    let default_width = desc_dict.get_num(b"DW").unwrap_or(1000.0);
    let mut widths = HashMap::new();
    if let Some(w_obj) = desc_dict.get(b"W") {
        let resolved_w = container.deref(w_obj)?;
        if let Some(arr) = resolved_w.as_array() {
            parse_cid_widths(container, arr, &mut widths)?;
        }
    }

    let (mut default_v_origin_y, mut default_v_disp) = (880.0, -1000.0);
    if let Some(dw2_obj) = desc_dict.get(b"DW2") {
        let resolved_dw2 = container.deref(dw2_obj)?;
        if let Some(arr) = resolved_dw2.as_array()
            && arr.len() >= 2
            && let (Some(vy), Some(w1)) = (arr[0].as_f64(), arr[1].as_f64())
        {
            default_v_origin_y = vy;
            default_v_disp = w1;
        }
    }

    let mut v_metrics = HashMap::new();
    if let Some(w2_obj) = desc_dict.get(b"W2") {
        let resolved_w2 = container.deref(w2_obj)?;
        if let Some(arr) = resolved_w2.as_array() {
            parse_cid_v_metrics(container, arr, &mut v_metrics)?;
        }
    }

    let (ascent_1000, descent_1000) = read_font_descriptor_vertical(container, desc_dict, 880.0, -120.0)?;

    Ok(ResolvedFont {
        name: resource_name.to_string(),
        kind: FontKind::Type0 {
            wmode,
            encoding,
            default_width,
            widths,
            default_v_disp,
            default_v_origin_y,
            v_metrics,
        },
        to_unicode,
        ascent_1000,
        descent_1000,
    })
}

fn parse_cid_widths(
    container: &mut PdfContainer,
    arr: &[CosObj],
    widths: &mut HashMap<u32, f64>,
) -> Result<()> {
    let mut i = 0usize;
    while i < arr.len() {
        let Some(first_cid) = arr[i].as_int().filter(|&n| n >= 0) else {
            i += 1;
            continue;
        };
        i += 1;
        let Some(second) = arr.get(i) else {
            break;
        };
        let second_resolved = container.deref(second)?;
        match second_resolved {
            CosObj::Array(list) => {
                for (offset, item) in list.iter().enumerate() {
                    if let Some(w) = item.as_f64() {
                        widths.insert(first_cid as u32 + offset as u32, w);
                    }
                }
                i += 1;
            }
            _ => {
                if let (Some(last_cid), Some(w_obj)) = (second_resolved.as_int(), arr.get(i + 1))
                    && let Some(w) = w_obj.as_f64()
                    && last_cid >= first_cid
                {
                    let count = (last_cid - first_cid).min(65_535) as u32;
                    for off in 0..=count {
                        widths.insert(first_cid as u32 + off, w);
                    }
                }
                i += 2;
            }
        }
    }
    Ok(())
}

fn parse_cid_v_metrics(
    container: &mut PdfContainer,
    arr: &[CosObj],
    v_metrics: &mut HashMap<u32, (f64, f64, f64)>,
) -> Result<()> {
    let mut i = 0usize;
    while i < arr.len() {
        let Some(first_cid) = arr[i].as_int().filter(|&n| n >= 0) else {
            i += 1;
            continue;
        };
        i += 1;
        let Some(second) = arr.get(i) else {
            break;
        };
        let second_resolved = container.deref(second)?;
        match second_resolved {
            CosObj::Array(list) => {
                for (idx, chunk) in list.chunks_exact(3).enumerate() {
                    if let (Some(w1), Some(vx), Some(vy)) =
                        (chunk[0].as_f64(), chunk[1].as_f64(), chunk[2].as_f64())
                    {
                        v_metrics.insert(first_cid as u32 + idx as u32, (w1, vx, vy));
                    }
                }
                i += 1;
            }
            _ => {
                if let (Some(last_cid), Some(w1), Some(vx), Some(vy)) = (
                    second_resolved.as_int(),
                    arr.get(i + 1).and_then(CosObj::as_f64),
                    arr.get(i + 2).and_then(CosObj::as_f64),
                    arr.get(i + 3).and_then(CosObj::as_f64),
                ) && last_cid >= first_cid
                {
                    let count = (last_cid - first_cid).min(65_535) as u32;
                    for off in 0..=count {
                        v_metrics.insert(first_cid as u32 + off, (w1, vx, vy));
                    }
                }
                i += 4;
            }
        }
    }
    Ok(())
}

fn resolve_simple_font(
    container: &mut PdfContainer,
    resource_name: &str,
    dict: &CosDict,
    to_unicode: Option<ToUnicodeMap>,
) -> Result<ResolvedFont> {
    let base_font = dict
        .get_name(b"BaseFont")
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();

    let byte_to_unicode = resolve_simple_encoding(container, dict)?;

    let missing_width = read_missing_width(container, dict)?.unwrap_or(500.0);
    let mut widths = default_widths_for_standard_font(&base_font, missing_width);
    if let Some(w_obj) = dict.get(b"Widths") {
        let first_char = dict.get_int(b"FirstChar").unwrap_or(0).clamp(0, 255) as usize;
        let resolved_w = container.deref(w_obj)?;
        if let Some(arr) = resolved_w.as_array() {
            for (idx, item) in arr.iter().enumerate() {
                let code = first_char + idx;
                if code < 256
                    && let Some(w) = item.as_f64()
                {
                    widths[code] = w;
                }
            }
        }
    }

    let (ascent_1000, descent_1000) = read_font_descriptor_vertical(container, dict, 800.0, -200.0)?;

    Ok(ResolvedFont {
        name: resource_name.to_string(),
        kind: FontKind::Simple {
            widths,
            byte_to_unicode,
        },
        to_unicode,
        ascent_1000,
        descent_1000,
    })
}

fn resolve_type3_font(
    container: &mut PdfContainer,
    resource_name: &str,
    dict: &CosDict,
    to_unicode: Option<ToUnicodeMap>,
) -> Result<ResolvedFont> {
    let font_matrix = match dict.get(b"FontMatrix") {
        Some(obj) => {
            let resolved = container.deref(obj)?;
            resolved
                .as_array()
                .and_then(Matrix::from_array)
                .unwrap_or(Matrix([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]))
        }
        None => Matrix([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]),
    };

    let byte_to_unicode = resolve_simple_encoding(container, dict)?;
    let mut widths = [500.0; 256];
    if let Some(w_obj) = dict.get(b"Widths") {
        let first_char = dict.get_int(b"FirstChar").unwrap_or(0).clamp(0, 255) as usize;
        let resolved_w = container.deref(w_obj)?;
        if let Some(arr) = resolved_w.as_array() {
            for (idx, item) in arr.iter().enumerate() {
                let code = first_char + idx;
                if code < 256
                    && let Some(w) = item.as_f64()
                {
                    widths[code] = w;
                }
            }
        }
    }

    let (mut ascent_1000, mut descent_1000) = (850.0, -200.0);
    if let Some(bbox_obj) = dict.get(b"FontBBox") {
        let resolved_bbox = container.deref(bbox_obj)?;
        if let Some(arr) = resolved_bbox.as_array()
            && arr.len() == 4
            && let (Some(y0), Some(y1)) = (arr[1].as_f64(), arr[3].as_f64())
        {
            let scale_y = font_matrix.0[3].abs() * 1000.0;
            if scale_y > 0.0 && (y1 - y0).abs() > 1e-6 {
                ascent_1000 = (y1 * scale_y).max(100.0);
                descent_1000 = (y0 * scale_y).min(0.0);
            }
        }
    }

    Ok(ResolvedFont {
        name: resource_name.to_string(),
        kind: FontKind::Type3 {
            font_matrix,
            widths,
            byte_to_unicode,
        },
        to_unicode,
        ascent_1000,
        descent_1000,
    })
}

fn read_missing_width(container: &mut PdfContainer, font_dict: &CosDict) -> Result<Option<f64>> {
    let Some(fd_obj) = font_dict.get(b"FontDescriptor") else {
        return Ok(None);
    };
    let resolved = container.deref(fd_obj)?;
    Ok(resolved.as_dict().and_then(|d| d.get_num(b"MissingWidth")))
}

fn read_font_descriptor_vertical(
    container: &mut PdfContainer,
    font_dict: &CosDict,
    default_ascent: f64,
    default_descent: f64,
) -> Result<(f64, f64)> {
    let Some(fd_obj) = font_dict.get(b"FontDescriptor") else {
        return Ok((default_ascent, default_descent));
    };
    let resolved = container.deref(fd_obj)?;
    let Some(fd) = resolved.as_dict() else {
        return Ok((default_ascent, default_descent));
    };
    let mut ascent = fd.get_num(b"Ascent").unwrap_or(default_ascent);
    let mut descent = fd.get_num(b"Descent").unwrap_or(default_descent);
    if ascent <= 0.0 {
        ascent = default_ascent;
    }
    if descent > 0.0 {
        descent = -descent;
    }
    if descent == 0.0 {
        descent = default_descent;
    }
    Ok((ascent, descent))
}

fn resolve_simple_encoding(
    container: &mut PdfContainer,
    font_dict: &CosDict,
) -> Result<[Option<char>; 256]> {
    let mut table = win_ansi_table();

    let Some(enc_obj) = font_dict.get(b"Encoding") else {
        return Ok(table);
    };
    let resolved = container.deref(enc_obj)?;
    match resolved {
        CosObj::Name(name) => {
            table = base_encoding_table(&name);
        }
        CosObj::Dict(enc_dict) => {
            if let Some(base_name) = enc_dict.get_name(b"BaseEncoding") {
                table = base_encoding_table(base_name);
            }
            if let Some(diffs_obj) = enc_dict.get(b"Differences") {
                let resolved_diffs = container.deref(diffs_obj)?;
                if let Some(arr) = resolved_diffs.as_array() {
                    let mut code = 0usize;
                    for item in arr {
                        match item {
                            CosObj::Int(n) if *n >= 0 => {
                                code = *n as usize;
                            }
                            CosObj::Name(glyph_name) => {
                                if code < 256 {
                                    table[code] = glyph_name_to_char(glyph_name);
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        _ => {}
    }
    Ok(table)
}

fn base_encoding_table(name: &[u8]) -> [Option<char>; 256] {
    match name {
        b"MacRomanEncoding" => mac_roman_table(),
        b"StandardEncoding" => standard_encoding_table(),
        _ => win_ansi_table(),
    }
}

fn win_ansi_table() -> [Option<char>; 256] {
    let mut t = [None; 256];
    for b in 0x20..=0x7Eu8 {
        t[usize::from(b)] = Some(b as char);
    }
    for b in 0xA0..=0xFFu8 {
        t[usize::from(b)] = char::from_u32(u32::from(b));
    }
    let cp1252_high: [(u8, char); 27] = [
        (0x80, '\u{20AC}'),
        (0x82, '\u{201A}'),
        (0x83, '\u{0192}'),
        (0x84, '\u{201E}'),
        (0x85, '\u{2026}'),
        (0x86, '\u{2020}'),
        (0x87, '\u{2021}'),
        (0x88, '\u{02C6}'),
        (0x89, '\u{2030}'),
        (0x8A, '\u{0160}'),
        (0x8B, '\u{2039}'),
        (0x8C, '\u{0152}'),
        (0x8E, '\u{017D}'),
        (0x91, '\u{2018}'),
        (0x92, '\u{2019}'),
        (0x93, '\u{201C}'),
        (0x94, '\u{201D}'),
        (0x95, '\u{2022}'),
        (0x96, '\u{2013}'),
        (0x97, '\u{2014}'),
        (0x98, '\u{02DC}'),
        (0x99, '\u{2122}'),
        (0x9A, '\u{0161}'),
        (0x9B, '\u{203A}'),
        (0x9C, '\u{0153}'),
        (0x9E, '\u{017E}'),
        (0x9F, '\u{0178}'),
    ];
    for (b, ch) in cp1252_high {
        t[usize::from(b)] = Some(ch);
    }
    t
}

fn mac_roman_table() -> [Option<char>; 256] {
    let mut t = [None; 256];
    for b in 0x20..=0x7Eu8 {
        t[usize::from(b)] = Some(b as char);
    }
    let high: [char; 128] = [
        '\u{00C4}', '\u{00C5}', '\u{00C7}', '\u{00C9}', '\u{00D1}', '\u{00D6}', '\u{00DC}', '\u{00E1}',
        '\u{00E0}', '\u{00E2}', '\u{00E4}', '\u{00E3}', '\u{00E5}', '\u{00E7}', '\u{00E9}', '\u{00E8}',
        '\u{00EA}', '\u{00EB}', '\u{00ED}', '\u{00EC}', '\u{00EE}', '\u{00EF}', '\u{00F1}', '\u{00F3}',
        '\u{00F2}', '\u{00F4}', '\u{00F6}', '\u{00F5}', '\u{00FA}', '\u{00F9}', '\u{00FB}', '\u{00FC}',
        '\u{2020}', '\u{00B0}', '\u{00A2}', '\u{00A3}', '\u{00A7}', '\u{2022}', '\u{00B6}', '\u{00DF}',
        '\u{00AE}', '\u{00A9}', '\u{2122}', '\u{00B4}', '\u{00A8}', '\u{2260}', '\u{00C6}', '\u{00D8}',
        '\u{221E}', '\u{00B1}', '\u{2264}', '\u{2265}', '\u{00A5}', '\u{00B5}', '\u{2202}', '\u{2211}',
        '\u{220F}', '\u{03C0}', '\u{222B}', '\u{00AA}', '\u{00BA}', '\u{03A9}', '\u{00E6}', '\u{00F8}',
        '\u{00BF}', '\u{00A1}', '\u{00AC}', '\u{221A}', '\u{0192}', '\u{2248}', '\u{2206}', '\u{00AB}',
        '\u{00BB}', '\u{2026}', '\u{00A0}', '\u{00C0}', '\u{00C3}', '\u{00D5}', '\u{0152}', '\u{0153}',
        '\u{2013}', '\u{2014}', '\u{201C}', '\u{201D}', '\u{2018}', '\u{2019}', '\u{00F7}', '\u{25CA}',
        '\u{00FF}', '\u{0178}', '\u{2044}', '\u{20AC}', '\u{2039}', '\u{203A}', '\u{FB01}', '\u{FB02}',
        '\u{2021}', '\u{00B7}', '\u{201A}', '\u{201E}', '\u{2030}', '\u{00C2}', '\u{00CA}', '\u{00C1}',
        '\u{00CB}', '\u{00C8}', '\u{00CD}', '\u{00CE}', '\u{00CF}', '\u{00CC}', '\u{00D3}', '\u{00D4}',
        '\u{F8FF}', '\u{00D2}', '\u{00DA}', '\u{00DB}', '\u{00D9}', '\u{0131}', '\u{02C6}', '\u{02DC}',
        '\u{00AF}', '\u{02D8}', '\u{02D9}', '\u{02DA}', '\u{00B8}', '\u{02DD}', '\u{02DB}', '\u{02C7}',
    ];
    for (idx, ch) in high.into_iter().enumerate() {
        t[0x80 + idx] = Some(ch);
    }
    t
}

fn standard_encoding_table() -> [Option<char>; 256] {
    let mut t = [None; 256];
    for b in 0x20..=0x7Eu8 {
        t[usize::from(b)] = Some(b as char);
    }
    t[0x27] = Some('\u{2019}');
    t[0x60] = Some('\u{2018}');
    t[0xA1] = Some('\u{00A1}');
    t[0xA2] = Some('\u{00A2}');
    t[0xA3] = Some('\u{00A3}');
    t[0xA4] = Some('\u{2044}');
    t[0xA5] = Some('\u{00A5}');
    t[0xA6] = Some('\u{0192}');
    t[0xA7] = Some('\u{00A7}');
    t[0xA8] = Some('\u{00A4}');
    t[0xA9] = Some('\'');
    t[0xAA] = Some('\u{201C}');
    t[0xAB] = Some('\u{00AB}');
    t[0xAC] = Some('\u{2039}');
    t[0xAD] = Some('\u{203A}');
    t[0xAE] = Some('\u{FB01}');
    t[0xAF] = Some('\u{FB02}');
    t[0xB1] = Some('\u{2013}');
    t[0xB2] = Some('\u{2020}');
    t[0xB3] = Some('\u{2021}');
    t[0xB4] = Some('\u{00B7}');
    t[0xB6] = Some('\u{00B6}');
    t[0xB7] = Some('\u{2022}');
    t[0xB8] = Some('\u{201A}');
    t[0xB9] = Some('\u{201E}');
    t[0xBA] = Some('\u{201D}');
    t[0xBB] = Some('\u{00BB}');
    t[0xBC] = Some('\u{2026}');
    t[0xBD] = Some('\u{2030}');
    t[0xBF] = Some('\u{00BF}');
    t[0xD0] = Some('\u{2014}');
    t
}

/// Map Adobe Glyph List (AGL) glyph names used in `/Differences` arrays to Unicode `char`.
pub fn glyph_name_to_char(name: &[u8]) -> Option<char> {
    let s = std::str::from_utf8(name).ok()?;
    if s.len() == 1 {
        let ch = s.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch);
        }
    }
    if let Some(hex) = s.strip_prefix("uni")
        && hex.len() == 4
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return char::from_u32(v);
    }
    if let Some(hex) = s.strip_prefix('u')
        && (4..=6).contains(&hex.len())
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return char::from_u32(v);
    }
    match s {
        "space" | "nbspace" => Some(' '),
        "exclam" => Some('!'),
        "quotedbl" => Some('"'),
        "numbersign" => Some('#'),
        "dollar" => Some('$'),
        "percent" => Some('%'),
        "ampersand" => Some('&'),
        "quotesingle" => Some('\''),
        "parenleft" => Some('('),
        "parenright" => Some(')'),
        "asterisk" => Some('*'),
        "plus" => Some('+'),
        "comma" => Some(','),
        "hyphen" | "minus" | "sfthyphen" => Some('-'),
        "period" => Some('.'),
        "slash" => Some('/'),
        "zero" => Some('0'),
        "one" => Some('1'),
        "two" => Some('2'),
        "three" => Some('3'),
        "four" => Some('4'),
        "five" => Some('5'),
        "six" => Some('6'),
        "seven" => Some('7'),
        "eight" => Some('8'),
        "nine" => Some('9'),
        "colon" => Some(':'),
        "semicolon" => Some(';'),
        "less" => Some('<'),
        "equal" => Some('='),
        "greater" => Some('>'),
        "question" => Some('?'),
        "at" => Some('@'),
        "bracketleft" => Some('['),
        "backslash" => Some('\\'),
        "bracketright" => Some(']'),
        "asciicircum" => Some('^'),
        "underscore" => Some('_'),
        "grave" => Some('`'),
        "braceleft" => Some('{'),
        "bar" => Some('|'),
        "braceright" => Some('}'),
        "asciitilde" => Some('~'),
        "Euro" => Some('\u{20AC}'),
        "yen" => Some('\u{00A5}'),
        "sterling" => Some('\u{00A3}'),
        "cent" => Some('\u{00A2}'),
        "section" => Some('\u{00A7}'),
        "copyright" => Some('\u{00A9}'),
        "registered" => Some('\u{00AE}'),
        "trademark" => Some('\u{2122}'),
        "degree" => Some('\u{00B0}'),
        "plusminus" => Some('\u{00B1}'),
        "multiply" => Some('\u{00D7}'),
        "divide" => Some('\u{00F7}'),
        "endash" => Some('\u{2013}'),
        "emdash" => Some('\u{2014}'),
        "quoteleft" => Some('\u{2018}'),
        "quoteright" => Some('\u{2019}'),
        "quotedblleft" => Some('\u{201C}'),
        "quotedblright" => Some('\u{201D}'),
        "bullet" => Some('\u{2022}'),
        "ellipsis" => Some('\u{2026}'),
        "dagger" => Some('\u{2020}'),
        "daggerdbl" => Some('\u{2021}'),
        "Agrave" => Some('\u{00C0}'),
        "Aacute" => Some('\u{00C1}'),
        "Acircumflex" => Some('\u{00C2}'),
        "Atilde" => Some('\u{00C3}'),
        "Adieresis" => Some('\u{00C4}'),
        "Aring" => Some('\u{00C5}'),
        "AE" => Some('\u{00C6}'),
        "Ccedilla" => Some('\u{00C7}'),
        "Egrave" => Some('\u{00C8}'),
        "Eacute" => Some('\u{00C9}'),
        "Ecircumflex" => Some('\u{00CA}'),
        "Edieresis" => Some('\u{00CB}'),
        "Igrave" => Some('\u{00CC}'),
        "Iacute" => Some('\u{00CD}'),
        "Icircumflex" => Some('\u{00CE}'),
        "Idieresis" => Some('\u{00CF}'),
        "Ntilde" => Some('\u{00D1}'),
        "Ograve" => Some('\u{00D2}'),
        "Oacute" => Some('\u{00D3}'),
        "Ocircumflex" => Some('\u{00D4}'),
        "Otilde" => Some('\u{00D5}'),
        "Odieresis" => Some('\u{00D6}'),
        "Oslash" => Some('\u{00D8}'),
        "Ugrave" => Some('\u{00D9}'),
        "Uacute" => Some('\u{00DA}'),
        "Ucircumflex" => Some('\u{00DB}'),
        "Udieresis" => Some('\u{00DC}'),
        "germandbls" => Some('\u{00DF}'),
        "agrave" => Some('\u{00E0}'),
        "aacute" => Some('\u{00E1}'),
        "acircumflex" => Some('\u{00E2}'),
        "atilde" => Some('\u{00E3}'),
        "adieresis" => Some('\u{00E4}'),
        "aring" => Some('\u{00E5}'),
        "ae" => Some('\u{00E6}'),
        "ccedilla" => Some('\u{00E7}'),
        "egrave" => Some('\u{00E8}'),
        "eacute" => Some('\u{00E9}'),
        "ecircumflex" => Some('\u{00EA}'),
        "edieresis" => Some('\u{00EB}'),
        "igrave" => Some('\u{00EC}'),
        "iacute" => Some('\u{00ED}'),
        "icircumflex" => Some('\u{00EE}'),
        "idieresis" => Some('\u{00EF}'),
        "ntilde" => Some('\u{00F1}'),
        "ograve" => Some('\u{00F2}'),
        "oacute" => Some('\u{00F3}'),
        "ocircumflex" => Some('\u{00F4}'),
        "otilde" => Some('\u{00F5}'),
        "odieresis" => Some('\u{00F6}'),
        "oslash" => Some('\u{00F8}'),
        "ugrave" => Some('\u{00F9}'),
        "uacute" => Some('\u{00FA}'),
        "ucircumflex" => Some('\u{00FB}'),
        "udieresis" => Some('\u{00FC}'),
        _ => None,
    }
}

/// Default advance widths (in 1/1000 em) for the standard PDF Base-14 fonts when `/Widths` is omitted.
fn default_widths_for_standard_font(base_font: &str, missing_width: f64) -> [f64; 256] {
    let mut w = [missing_width; 256];
    let lower = base_font.to_ascii_lowercase();
    if lower.contains("courier") {
        w.fill(600.0);
        return w;
    }
    if lower.contains("helvetica") || lower.contains("arial") {
        // Standard Helvetica AFM widths for ASCII 0x20..=0x7E.
        const HELV: [u16; 95] = [
            278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
            556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
            1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
            667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
            333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
            556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
        ];
        for (idx, val) in HELV.into_iter().enumerate() {
            w[0x20 + idx] = f64::from(val);
        }
        return w;
    }
    if lower.contains("times") {
        const TIMES: [u16; 95] = [
            250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278,
            500, 500, 500, 500, 500, 500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444,
            921, 722, 667, 667, 722, 611, 556, 722, 722, 333, 389, 722, 611, 889, 722, 722,
            556, 722, 667, 556, 611, 722, 722, 944, 722, 722, 611, 333, 278, 333, 469, 500,
            333, 444, 500, 444, 500, 444, 333, 500, 500, 278, 278, 500, 278, 778, 500, 500,
            500, 500, 333, 389, 278, 500, 500, 722, 500, 500, 444, 480, 200, 480, 541,
        ];
        for (idx, val) in TIMES.into_iter().enumerate() {
            w[0x20 + idx] = f64::from(val);
        }
        return w;
    }
    w
}

/// Encode a string into PDFDocEncoding bytes (ISO 32000-1 Annex D.2). Returns `None` if any char is unrepresentable.
pub fn encode_pdf_doc_encoding(text: &str) -> Option<Vec<u8>> {
    // limit-ok: 1 byte per char of caller-provided phrase string in memory
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let byte = match ch {
            '\u{0000}'..='\u{007F}' => ch as u8,
            '\u{00A1}'..='\u{00FF}' if ch != '\u{00AD}' => ch as u8,
            '\u{2022}' => 0x80,
            '\u{2020}' => 0x81,
            '\u{2021}' => 0x82,
            '\u{2026}' => 0x83,
            '\u{2014}' => 0x84,
            '\u{2013}' => 0x85,
            '\u{0192}' => 0x86,
            '\u{2044}' => 0x87,
            '\u{2039}' => 0x88,
            '\u{203A}' => 0x89,
            '\u{2212}' => 0x8A,
            '\u{2030}' => 0x8B,
            '\u{201E}' => 0x8C,
            '\u{201C}' => 0x8D,
            '\u{201D}' => 0x8E,
            '\u{2018}' => 0x8F,
            '\u{2019}' => 0x90,
            '\u{201A}' => 0x91,
            '\u{2122}' => 0x92,
            '\u{FB01}' => 0x93,
            '\u{FB02}' => 0x94,
            '\u{0141}' => 0x95,
            '\u{0152}' => 0x96,
            '\u{0160}' => 0x97,
            '\u{0178}' => 0x98,
            '\u{017D}' => 0x99,
            '\u{0131}' => 0x9A,
            '\u{0142}' => 0x9B,
            '\u{0153}' => 0x9C,
            '\u{0161}' => 0x9D,
            '\u{017E}' => 0x9E,
            '\u{20AC}' => 0xA0,
            _ => return None,
        };
        out.push(byte);
    }
    Some(out)
}

/// Decode raw PDFDocEncoding bytes into a `String`.
pub fn decode_pdf_doc_encoding(bytes: &[u8]) -> String {
    // limit-ok: bounded by byte slice already in memory
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let ch = match b {
            0x00..=0x7F => b as char,
            0x80 => '\u{2022}',
            0x81 => '\u{2020}',
            0x82 => '\u{2021}',
            0x83 => '\u{2026}',
            0x84 => '\u{2014}',
            0x85 => '\u{2013}',
            0x86 => '\u{0192}',
            0x87 => '\u{2044}',
            0x88 => '\u{2039}',
            0x89 => '\u{203A}',
            0x8A => '\u{2212}',
            0x8B => '\u{2030}',
            0x8C => '\u{201E}',
            0x8D => '\u{201C}',
            0x8E => '\u{201D}',
            0x8F => '\u{2018}',
            0x90 => '\u{2019}',
            0x91 => '\u{201A}',
            0x92 => '\u{2122}',
            0x93 => '\u{FB01}',
            0x94 => '\u{FB02}',
            0x95 => '\u{0141}',
            0x96 => '\u{0152}',
            0x97 => '\u{0160}',
            0x98 => '\u{0178}',
            0x99 => '\u{017D}',
            0x9A => '\u{0131}',
            0x9B => '\u{0142}',
            0x9C => '\u{0153}',
            0x9D => '\u{0161}',
            0x9E => '\u{017E}',
            0xA0 => '\u{20AC}',
            0xA1..=0xFF => char::from_u32(u32::from(b)).unwrap_or('\u{FFFD}'),
            _ => continue,
        };
        out.push(ch);
    }
    out
}

/// Decode a PDF text string (UTF-16BE with BOM, UTF-8 with BOM, or PDFDocEncoding).
pub fn decode_pdf_text_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16be_raw(&bytes[2..])
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        decode_pdf_doc_encoding(bytes)
    }
}

fn decode_utf16be_raw(bytes: &[u8]) -> String {
    if bytes.len() == 1 {
        return char::from_u32(u32::from(bytes[0]))
            .map(|c| c.to_string())
            .unwrap_or_default();
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn bytes_to_u32(bytes: &[u8]) -> u32 {
    let mut v = 0u32;
    for &b in bytes {
        v = (v << 8) | u32::from(b);
    }
    v
}

fn u32_to_bytes(val: u32, len: usize) -> Vec<u8> {
    let full = val.to_be_bytes();
    full[4 - len.min(4)..].to_vec()
}

fn increment_be_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut().rev() {
        let (next, carry) = b.overflowing_add(1);
        *b = next;
        if !carry {
            break;
        }
    }
}
