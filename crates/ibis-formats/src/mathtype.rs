// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! MathType OLE equation (`w:object`, `ProgID="Equation.DSMT4"` / `"Equation.3"`) conversion (#403).
//!
//! Reads the `Equation Native` stream from an embedded OLE compound file via `mt-mtef` + `mt-omml`
//! (with a built-in MTEF v3 fallback for legacy `Equation.3` objects) into [`ibis_doc_model::math::Math`],
//! and writes edited formulas back into the existing compound file while keeping every other stream
//! (`\1Ole`, `\1CompObj`, `\3ObjInfo`, ...) intact.

use ibis_doc_model::math::{FracKind, Math};

use crate::Error;

/// Upper bound on an embedded MathType OLE compound file (`oleObject*.bin`) read into the decoder (R10).
const MAX_MATHTYPE_OLE_BYTES: usize = 16 * 1024 * 1024;
/// Upper bound on an `Equation Native` stream payload decoded as MTEF (R10).
const MAX_EQUATION_NATIVE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum template / slot nesting depth in the built-in MTEF v3 decoder (R10).
const MAX_MTEF_V3_DEPTH: usize = 48;
/// Maximum total records processed by the built-in MTEF v3 decoder (R10).
const MAX_MTEF_V3_RECORDS: usize = 50_000;

/// Whether an `o:OLEObject/@ProgID` names a MathType / Equation Editor formula object.
pub fn is_mathtype_prog_id(prog_id: &str) -> bool {
    let p = prog_id.trim();
    p.eq_ignore_ascii_case("Equation.DSMT4")
        || p.eq_ignore_ascii_case("Equation.3")
        || p.starts_with("Equation.DSMT")
        || p.starts_with("equation.dsmt")
}

/// Decode a MathType OLE compound file (`word/embeddings/oleObject*.bin`) into [`Math`].
///
/// Returns `None` if the OLE data is oversized, lacks `Equation Native`, or contains malformed /
/// unsupported MTEF so the caller can fall back to the #402 preview picture without failing open.
pub fn read_mathtype_ole(ole_bytes: &[u8]) -> Option<Math> {
    if ole_bytes.is_empty() || ole_bytes.len() > MAX_MATHTYPE_OLE_BYTES {
        return None;
    }
    let stream = mt_mtef::read_from_ole(ole_bytes).ok()??;
    if stream.is_empty() || stream.len() > MAX_EQUATION_NATIVE_BYTES {
        return None;
    }
    read_equation_native_stream(&stream)
}

/// Decode a raw `Equation Native` stream (28-byte `EQNOLEFILEHDR` + MTEF v5 or v3 payload) into [`Math`].
pub fn read_equation_native_stream(stream: &[u8]) -> Option<Math> {
    if stream.is_empty() || stream.len() > MAX_EQUATION_NATIVE_BYTES {
        return None;
    }
    match mt_mtef::read(stream) {
        Ok(parsed) => {
            let omml = mt_omml::write(&parsed.math).value;
            let doc = roxmltree::Document::parse(&omml).ok()?;
            let math = crate::math_xml::read_math(doc.root_element());
            if math_has_content(&math) { Some(math) } else { None }
        }
        Err(mt_mtef::MtefError::Version(3) | mt_mtef::MtefError::Header) => {
            parse_mtef_v3_stream(stream).filter(math_has_content)
        }
        Err(_) => None,
    }
}

fn math_has_content(math: &Math) -> bool {
    match math {
        Math::Text(t) => !t.is_empty(),
        Math::Row(items) => items.iter().any(math_has_content),
        _ => true,
    }
}

/// Encode an edited [`Math`] back into an existing MathType OLE compound file (`oleObject*.bin`),
/// replacing only the `Equation Native` stream and preserving all other compound-file streams
/// (`\1Ole`, `\1CompObj`, `\3ObjInfo`, ...) verbatim (R4).
pub fn write_mathtype_ole(orig_ole_bytes: &[u8], math: &Math) -> Result<Vec<u8>, Error> {
    if orig_ole_bytes.is_empty() || orig_ole_bytes.len() > MAX_MATHTYPE_OLE_BYTES {
        return Err(Error::new("MathType OLE データが不正または上限を超えています"));
    }
    let omml = crate::math_xml::write_math_inline(math);
    let mt_math = mt_omml::parse(&omml).map_err(|e| Error::new(format!("MathType OMML 変換に失敗しました: {e}")))?;

    // Preserve the original equation's MTEF preferences (font sizes, style definitions) when readable.
    let prefs = mt_mtef::read_from_ole(orig_ole_bytes)
        .ok()
        .flatten()
        .filter(|s| s.len() <= MAX_EQUATION_NATIVE_BYTES)
        .and_then(|s| mt_mtef::read(&s).ok())
        .map(|p| p.header.preferences);

    let stream = match prefs {
        Some(p) => mt_mtef::write_with_preferences(&mt_math, &p).value,
        None => mt_mtef::write(&mt_math).value,
    };
    mt_mtef::write_into_ole(orig_ole_bytes, &stream)
        .map_err(|e| Error::new(format!("MathType OLE 書き戻しに失敗しました: {e}")))
}

/// Create a fresh MathType OLE compound file (`Equation Native` + `\1CompObj`) from [`Math`].
pub fn create_mathtype_ole(math: &Math) -> Result<Vec<u8>, Error> {
    let omml = crate::math_xml::write_math_inline(math);
    let mt_math = mt_omml::parse(&omml).map_err(|e| Error::new(format!("MathType OMML 変換に失敗しました: {e}")))?;
    let stream = mt_mtef::write(&mt_math).value;
    mt_mtef::create_ole(&stream).map_err(|e| Error::new(format!("MathType OLE 生成に失敗しました: {e}")))
}

// ============================================================================
// Built-in MTEF v3 fallback decoder for legacy Word `Equation.3` (R2, T2).
// Based on the public Design Science MTEF 3.0 binary specification:
// - 28-byte EQNOLEFILEHDR (`cbHdr`, `version`, `cf`, `cbObject`, ...), followed by
// - 5-byte MTEF v3 header (`version=3`, `platform`, `product`, `prod_ver`, `prod_subver`),
// - record sequence terminated by END (0x00).
// ============================================================================

/// Strip the 28-byte `EQNOLEFILEHDR` prefix from an `Equation Native` stream, if present, and parse MTEF v3.
fn parse_mtef_v3_stream(stream: &[u8]) -> Option<Math> {
    let body = if stream.len() >= 28 {
        let cb_hdr = u16::from_le_bytes([stream[0], stream[1]]) as usize;
        let cb_obj = u32::from_le_bytes([stream[8], stream[9], stream[10], stream[11]]) as usize;
        if cb_hdr == 28 && cb_hdr <= stream.len() {
            let end = cb_hdr.saturating_add(cb_obj).min(stream.len());
            if cb_obj > 0 && cb_hdr < end {
                &stream[cb_hdr..end]
            } else {
                &stream[cb_hdr..]
            }
        } else {
            stream
        }
    } else {
        stream
    };
    parse_mtef_v3_bare(body)
}

struct V3Reader<'a> {
    data: &'a [u8],
    pos: usize,
    depth: usize,
    records: usize,
}

impl<'a> V3Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, depth: 0, records: 0 }
    }

    fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn u16_le(&mut self) -> Option<u16> {
        let lo = self.u8()?;
        let hi = self.u8()?;
        Some(u16::from_le_bytes([lo, hi]))
    }

    fn skip_nudge(&mut self) -> Option<()> {
        let dx = self.u8()?;
        let dy = self.u8()?;
        if dx == 128 && dy == 128 {
            let _ = self.u16_le()?;
            let _ = self.u16_le()?;
        }
        Some(())
    }

    fn skip_cstring(&mut self) -> Option<()> {
        while self.u8()? != 0 {}
        Some(())
    }

    fn read_list(&mut self) -> Option<Vec<Math>> {
        self.depth += 1;
        if self.depth > MAX_MTEF_V3_DEPTH {
            return None;
        }
        let mut items = Vec::new();
        loop {
            if self.pos >= self.data.len() {
                break;
            }
            self.records += 1;
            if self.records > MAX_MTEF_V3_RECORDS {
                return None;
            }
            let raw_tag = self.u8()?;
            let tag = raw_tag & 0x0F;
            let opt = raw_tag & 0xF0;
            // MTEF v3 flags in upper nibble:
            // 0x08 (not in tag mask; wait: tags are 0..14 so low 4 bits = 0..14,
            // upper 4 bits: 0x10 = XF_LMOVE (nudge), 0x20 = XF_LSPACE/XF_RSPACE, 0x40 = XF_EMBELL, 0x80 = XF_NULL/XF_LINE).
            // Note: in MTEF v3 spec, tag is in bits 0..3 and flags are:
            //   0x08? No: tags 0..14 use bits 0..3; bit 4 (0x10) = XF_LMOVE (nudge),
            //   bit 5 (0x20) = XF_LSPACE/etc, bit 6 (0x40) = XF_EMBELL, bit 7 (0x80) = XF_NULL.
            // Wait: in MTEF v3, tag 0x00 = END, 0x01 = LINE, 0x02 = CHAR, 0x03 = TMPL,
            // 0x04 = PILE, 0x05 = MATRIX, 0x06 = EMBELL, 0x07 = RULER, 0x08 = FONT,
            // 0x09 = SIZE, 0x0A..0x0E = FULL/SUB/SUB2/SYM/SUBSYM.
            match tag {
                0x00 => break, // END
                0x01 => {
                    // LINE: optional nudge (0x08 in v5, 0x10 in v3), optional line spacing (0x20),
                    // optional ruler (0x40), null line (0x80 -> no object list).
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    if opt & 0x20 != 0 {
                        let _ = self.u16_le()?; // line spacing
                    }
                    if opt & 0x40 != 0 {
                        // inline ruler record follows
                        let n_stops = self.u8()? as usize;
                        for _ in 0..n_stops {
                            let _ = self.u8()?;
                            let _ = self.u16_le()?;
                        }
                    }
                    if opt & 0x80 == 0 {
                        let sub = self.read_list()?;
                        items.extend(sub);
                    }
                }
                0x02 => {
                    // CHAR: optional nudge (0x10), typeface (1 byte, biased +128), char (u16 LE),
                    // optional embellishments list if 0x40 (or 0x20 in some encoders -> guarded).
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let typeface = self.u8()?;
                    let code = self.u16_le()?;
                    let mut node = v3_char_to_math(typeface, code);
                    if opt & 0x40 != 0 {
                        // Read embellishment list terminated by END (0x00).
                        let embells = self.read_embell_list()?;
                        for mark in embells {
                            node = Math::Mark { base: Box::new(node), mark, over: true };
                        }
                    }
                    items.push(node);
                }
                0x03 => {
                    // TMPL: optional nudge (0x10), selector (1 byte), variation (1 or 2 bytes),
                    // options (1 byte), then subobject list (slots) until END.
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let selector = self.u8()?;
                    let var_lo = self.u8()?;
                    let variation = if var_lo & 0x80 != 0 {
                        let var_hi = self.u8()?;
                        u16::from(var_lo & 0x7F) | (u16::from(var_hi) << 8)
                    } else {
                        u16::from(var_lo)
                    };
                    let _tmpl_opts = self.u8()?;
                    let slots = self.read_slot_list()?;
                    let node = v3_template_to_math(selector, variation, slots);
                    // Attach trailing scripts template (27=sub, 28=sup, 29=subsup) to the preceding node.
                    match (selector, node) {
                        (27..=29, Math::Script { sub, sup, .. }) => {
                            let base = items.pop().unwrap_or_else(|| Math::Text(String::new()));
                            items.push(Math::Script { base: Box::new(base), sub, sup });
                        }
                        (_, n) => items.push(n),
                    }
                }
                0x04 => {
                    // PILE: optional nudge (0x10), halign (1B), valign (1B), optional ruler (0x40), lines until END.
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let _halign = self.u8()?;
                    let _valign = self.u8()?;
                    if opt & 0x40 != 0 {
                        let n_stops = self.u8()? as usize;
                        for _ in 0..n_stops {
                            let _ = self.u8()?;
                            let _ = self.u16_le()?;
                        }
                    }
                    let rows = self.read_slot_list()?;
                    items.push(Math::EqArray(rows));
                }
                0x05 => {
                    // MATRIX: optional nudge (0x10), valign (1B), h_just (1B), v_just (1B), rows (1B), cols (1B),
                    // row_parts, col_parts, then slots until END.
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let _valign = self.u8()?;
                    let _h_just = self.u8()?;
                    let _v_just = self.u8()?;
                    let rows = self.u8()? as usize;
                    let cols = self.u8()? as usize;
                    let row_part_bytes = (rows + 1 + 3) / 4;
                    let col_part_bytes = (cols + 1 + 3) / 4;
                    for _ in 0..(row_part_bytes + col_part_bytes) {
                        let _ = self.u8()?;
                    }
                    let cells = self.read_slot_list()?;
                    let mut matrix = Vec::new();
                    if cols > 0 {
                        for chunk in cells.chunks(cols) {
                            matrix.push(chunk.to_vec());
                        }
                    }
                    items.push(Math::Matrix(matrix));
                }
                0x06 => {
                    // Standalone EMBELL: optional nudge (0x10), embell type (1B).
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let emb = self.u8()?;
                    if let (Some(base), Some(mark)) = (items.pop(), v3_embell_mark(emb)) {
                        items.push(Math::Mark { base: Box::new(base), mark, over: true });
                    }
                }
                0x07 => {
                    // RULER: n_stops (1B), then (type 1B, offset 2B) * n_stops.
                    let n_stops = self.u8()? as usize;
                    for _ in 0..n_stops {
                        let _ = self.u8()?;
                        let _ = self.u16_le()?;
                    }
                }
                0x08 => {
                    // FONT: tface (1B), style (1B), name (cstring).
                    let _tface = self.u8()?;
                    let _style = self.u8()?;
                    self.skip_cstring()?;
                }
                0x09 => {
                    // SIZE: 1 byte selector + optional 2 bytes.
                    let s = self.u8()?;
                    if s == 100 || s == 101 {
                        let _ = self.u16_le()?;
                    } else {
                        let _ = self.u8()?;
                    }
                }
                0x0A..=0x0E => {
                    // FULL, SUB, SUB2, SYM, SUBSYM: no payload.
                }
                _ => return None,
            }
        }
        self.depth -= 1;
        Some(items)
    }

    fn read_embell_list(&mut self) -> Option<Vec<String>> {
        let mut marks = Vec::new();
        loop {
            let raw = self.u8()?;
            let tag = raw & 0x0F;
            if tag == 0x00 {
                break;
            }
            if tag != 0x06 {
                return None;
            }
            if raw & 0x10 != 0 {
                self.skip_nudge()?;
            }
            let emb = self.u8()?;
            if let Some(m) = v3_embell_mark(emb) {
                marks.push(m);
            }
        }
        Some(marks)
    }

    fn read_slot_list(&mut self) -> Option<Vec<Math>> {
        self.depth += 1;
        if self.depth > MAX_MTEF_V3_DEPTH {
            return None;
        }
        let mut slots = Vec::new();
        loop {
            if self.pos >= self.data.len() {
                break;
            }
            self.records += 1;
            if self.records > MAX_MTEF_V3_RECORDS {
                return None;
            }
            let raw = self.u8()?;
            let tag = raw & 0x0F;
            let opt = raw & 0xF0;
            match tag {
                0x00 => break,
                0x01 => {
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    if opt & 0x20 != 0 {
                        let _ = self.u16_le()?;
                    }
                    if opt & 0x40 != 0 {
                        let n_stops = self.u8()? as usize;
                        for _ in 0..n_stops {
                            let _ = self.u8()?;
                            let _ = self.u16_le()?;
                        }
                    }
                    if opt & 0x80 != 0 {
                        slots.push(Math::Text(String::new()));
                    } else {
                        let list = self.read_list()?;
                        slots.push(flatten_math(list));
                    }
                }
                0x02 => {
                    // Some templates (e.g. delimiters) include a literal CHAR inside the slot list; skip it.
                    if opt & 0x10 != 0 {
                        self.skip_nudge()?;
                    }
                    let _ = self.u8()?;
                    let _ = self.u16_le()?;
                    if opt & 0x40 != 0 {
                        let _ = self.read_embell_list()?;
                    }
                }
                _ => return None,
            }
        }
        self.depth -= 1;
        Some(slots)
    }
}

fn parse_mtef_v3_bare(body: &[u8]) -> Option<Math> {
    if body.len() < 5 || body[0] != 3 {
        return None;
    }
    let mut r = V3Reader::new(&body[5..]);
    let list = r.read_list()?;
    if list.is_empty() {
        return None;
    }
    Some(flatten_math(list))
}

fn flatten_math(mut items: Vec<Math>) -> Math {
    // Merge adjacent plain Text nodes for canonical comparison with OMML.
    let mut merged: Vec<Math> = Vec::new();
    for item in items.drain(..) {
        match (merged.last_mut(), item) {
            (Some(Math::Text(prev)), Math::Text(next)) => prev.push_str(&next),
            (_, other) => merged.push(other),
        }
    }
    match merged.len() {
        0 => Math::Text(String::new()),
        1 => merged.pop().unwrap(),
        _ => Math::Row(merged),
    }
}

fn v3_char_to_math(typeface: u8, code: u16) -> Math {
    // MTEF v3 typeface is biased by 128; style 6 = Symbol (Greek / math ops).
    let style = typeface.wrapping_sub(128);
    let ch = if style == 6 {
        symbol_byte_to_unicode(code).or_else(|| char::from_u32(u32::from(code)))
    } else {
        char::from_u32(u32::from(code))
    };
    let s = match ch {
        Some('-') => "−".to_string(),
        Some(c) => c.to_string(),
        None => String::new(),
    };
    Math::Text(s)
}

fn symbol_byte_to_unicode(code: u16) -> Option<char> {
    Some(match code {
        0x2B => '+',
        0x2D => '−',
        0x3D => '=',
        0x61 => 'α',
        0x62 => 'β',
        0x67 => 'γ',
        0x64 => 'δ',
        0x65 => 'ε',
        0x71 => 'θ',
        0x6C => 'λ',
        0x6D => 'μ',
        0x70 => 'π',
        0x72 => 'ρ',
        0x73 => 'σ',
        0x74 => 'τ',
        0x66 => 'φ',
        0x77 => 'ω',
        0x44 => 'Δ',
        0x50 => 'Π',
        0x53 => 'Σ',
        0x57 => 'Ω',
        0xA5 => '∞',
        0xB1 => '±',
        0xB4 => '×',
        0xB8 => '÷',
        0xB9 => '≠',
        0xA3 => '≤',
        0xB3 => '≥',
        0xD7 => '⋅',
        _ => return None,
    })
}

fn v3_embell_mark(emb: u8) -> Option<String> {
    Some(match emb {
        2 => "\u{0307}".into(), // dot
        3 => "\u{0308}".into(), // ddot
        5 => "′".into(),
        6 => "″".into(),
        8 => "\u{0303}".into(), // tilde
        9 => "\u{0302}".into(), // hat
        11 => "\u{20D7}".into(), // vec (right arrow)
        17 => "\u{0304}".into(), // bar
        _ => return None,
    })
}

fn v3_template_to_math(selector: u8, variation: u16, mut slots: Vec<Math>) -> Math {
    let take = |slots: &mut Vec<Math>, idx: usize| -> Math {
        if idx < slots.len() {
            std::mem::replace(&mut slots[idx], Math::Text(String::new()))
        } else {
            Math::Text(String::new())
        }
    };
    match selector {
        // 0..=4: parentheses, brackets, braces, bars, angle brackets
        0 => Math::Delimited { open: "(".into(), close: ")".into(), sep: String::new(), items: vec![take(&mut slots, 0)] },
        1 => Math::Delimited { open: "[".into(), close: "]".into(), sep: String::new(), items: vec![take(&mut slots, 0)] },
        2 => Math::Delimited { open: "{".into(), close: "}".into(), sep: String::new(), items: vec![take(&mut slots, 0)] },
        3 => Math::Delimited { open: "|".into(), close: "|".into(), sep: String::new(), items: vec![take(&mut slots, 0)] },
        4 => Math::Delimited { open: "⟨".into(), close: "⟩".into(), sep: String::new(), items: vec![take(&mut slots, 0)] },
        // 10: radical (slot 0 = radicand, slot 1 = optional degree)
        10 => {
            let body = take(&mut slots, 0);
            let deg = if variation != 0 { Some(Box::new(take(&mut slots, 1))) } else { None };
            Math::Radical { degree: deg, body: Box::new(body) }
        }
        // 11: fraction (slot 0 = numerator, slot 1 = denominator)
        11 => {
            let num = take(&mut slots, 0);
            let den = take(&mut slots, 1);
            let kind = if variation & 0x02 != 0 { FracKind::Skew } else { FracKind::Bar };
            Math::Frac { num: Box::new(num), den: Box::new(den), kind }
        }
        // 12..=13: underbar / overbar
        12 => Math::Mark { base: Box::new(take(&mut slots, 0)), mark: "\u{0332}".into(), over: false },
        13 => Math::Mark { base: Box::new(take(&mut slots, 0)), mark: "\u{0304}".into(), over: true },
        // 15..=22: big operators (int, sum, prod, coprod, union, intersect)
        15..=22 => {
            let op = match selector {
                15 => "∫",
                16 => "∑",
                17 => "∏",
                18 => "∐",
                19 => "⋃",
                20 => "⋂",
                _ => "∑",
            };
            let body = take(&mut slots, 0);
            let sub = slots.get(1).filter(|m| !matches!(m, Math::Text(s) if s.is_empty())).cloned().map(Box::new);
            let sup = slots.get(2).filter(|m| !matches!(m, Math::Text(s) if s.is_empty())).cloned().map(Box::new);
            Math::Nary { op: op.into(), sub, sup, body: Box::new(body), stacked: ibis_doc_model::math::stacked_by_default(op) }
        }
        // 27: subscript, 28: superscript, 29: sub+sup
        27 => Math::Script { base: Box::new(Math::Text(String::new())), sub: Some(Box::new(take(&mut slots, 0))), sup: None },
        28 => Math::Script { base: Box::new(Math::Text(String::new())), sub: None, sup: Some(Box::new(take(&mut slots, 0))) },
        29 => Math::Script {
            base: Box::new(Math::Text(String::new())),
            sub: Some(Box::new(take(&mut slots, 0))),
            sup: Some(Box::new(take(&mut slots, 1))),
        },
        // 31..=33: vector / tilde / hat
        31 => Math::Mark { base: Box::new(take(&mut slots, 0)), mark: "\u{2192}".into(), over: true },
        32 => Math::Mark { base: Box::new(take(&mut slots, 0)), mark: "\u{0303}".into(), over: true },
        33 => Math::Mark { base: Box::new(take(&mut slots, 0)), mark: "\u{0302}".into(), over: true },
        _ => flatten_math(slots),
    }
}
