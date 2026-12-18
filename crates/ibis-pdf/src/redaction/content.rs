// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! PDF content stream tokenizer, serializer, inline image parser (`BI ... ID ... EI`),
//! and 2D affine matrix / rectangle geometry helpers for irreversible redaction (#405).

use crate::container::PdfContainer;
use crate::cos::{
    CosDict, CosObj, CosString, Lexer, MAX_OBJECT_DEPTH, Token, is_delimiter, is_whitespace,
    write_cos,
};
use crate::scene::{PageInfo, PdfRect};
use crate::{Error, Result};

/// Maximum nesting/operand guard for malformed content streams.
pub(crate) const MAX_CONTENT_OPS: usize = 4_000_000;

/// Small geometric tolerance (in PDF points) so strictly touching edges do not falsely overlap.
pub(crate) const INTERSECT_EPS: f64 = 1e-4;

/// 2D affine matrix in PDF row-vector convention `[a, b, c, d, e, f]`:
/// `x' = a*x + c*y + e`, `y' = b*x + d*y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Matrix {
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn from_array(arr: &[CosObj]) -> Option<Self> {
        if arr.len() != 6 {
            return None;
        }
        Some(Self([
            arr[0].as_f64()?,
            arr[1].as_f64()?,
            arr[2].as_f64()?,
            arr[3].as_f64()?,
            arr[4].as_f64()?,
            arr[5].as_f64()?,
        ]))
    }

    pub fn translate(tx: f64, ty: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    /// Compose `self` followed by `other` (in PDF row-vector order: `p' = (p * self) * other`).
    /// For `cm`, `new_ctm = cm.concat(old_ctm)`.
    pub fn concat(self, other: Self) -> Self {
        let [a1, b1, c1, d1, e1, f1] = self.0;
        let [a2, b2, c2, d2, e2, f2] = other.0;
        Self([
            a1 * a2 + b1 * c2,
            a1 * b2 + b1 * d2,
            c1 * a2 + d1 * c2,
            c1 * b2 + d1 * d2,
            e1 * a2 + f1 * c2 + e2,
            e1 * b2 + f1 * d2 + f2,
        ])
    }

    pub fn transform_point(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    pub fn invert(self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-18 {
            return None;
        }
        let inv = 1.0 / det;
        let na = d * inv;
        let nb = -b * inv;
        let nc = -c * inv;
        let nd = a * inv;
        let ne = -(na * e + nc * f);
        let nf = -(nb * e + nd * f);
        Some(Self([na, nb, nc, nd, ne, nf]))
    }

    pub fn transform_rect_bbox(self, rect: RectF64) -> RectF64 {
        let corners = [
            self.transform_point(rect.x0, rect.y0),
            self.transform_point(rect.x1, rect.y0),
            self.transform_point(rect.x0, rect.y1),
            self.transform_point(rect.x1, rect.y1),
        ];
        let mut x0 = f64::INFINITY;
        let mut y0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        for (px, py) in corners {
            x0 = x0.min(px);
            y0 = y0.min(py);
            x1 = x1.max(px);
            y1 = y1.max(py);
        }
        RectF64 { x0, y0, x1, y1 }
    }
}

/// Double-precision axis-aligned rectangle in PDF user-space points (y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectF64 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl RectF64 {
    pub fn from_pdf_rect(r: PdfRect) -> Self {
        Self {
            x0: f64::from(r.x0.min(r.x1)),
            y0: f64::from(r.y0.min(r.y1)),
            x1: f64::from(r.x0.max(r.x1)),
            y1: f64::from(r.y0.max(r.y1)),
        }
    }

    pub fn normalized(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    pub fn to_pdf_rect(self) -> PdfRect {
        PdfRect {
            x0: self.x0 as f32,
            y0: self.y0 as f32,
            x1: self.x1 as f32,
            y1: self.y1 as f32,
        }
    }

    pub fn width(self) -> f64 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn height(self) -> f64 {
        (self.y1 - self.y0).max(0.0)
    }

    pub fn is_empty(self) -> bool {
        self.width() <= 0.0 || self.height() <= 0.0
    }

    /// Strict interior overlap with small tolerance so touching edges do not falsely trigger.
    pub fn intersects(self, other: Self) -> bool {
        self.x1 > other.x0 + INTERSECT_EPS
            && self.x0 < other.x1 - INTERSECT_EPS
            && self.y1 > other.y0 + INTERSECT_EPS
            && self.y0 < other.y1 - INTERSECT_EPS
    }

    /// Whether `self` is completely contained inside `outer` (within small tolerance).
    pub fn contained_in(self, outer: Self) -> bool {
        self.x0 >= outer.x0 - INTERSECT_EPS
            && self.x1 <= outer.x1 + INTERSECT_EPS
            && self.y0 >= outer.y0 - INTERSECT_EPS
            && self.y1 <= outer.y1 + INTERSECT_EPS
    }

    pub fn contains_point(self, x: f64, y: f64) -> bool {
        x >= self.x0 - INTERSECT_EPS
            && x <= self.x1 + INTERSECT_EPS
            && y >= self.y0 - INTERSECT_EPS
            && y <= self.y1 + INTERSECT_EPS
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        let x1 = self.x1.min(other.x1);
        let y1 = self.y1.min(other.y1);
        if x1 > x0 && y1 > y0 {
            Some(Self { x0, y0, x1, y1 })
        } else {
            None
        }
    }
}

/// Convert a top-down viewport rectangle (as returned in `PageScene` / `CharBox::rect_pt`)
/// into PDF page user-space coordinates (bottom-left origin, y up).
pub fn top_down_rect_to_pdf_user_space(rect: PdfRect, info: &PageInfo) -> PdfRect {
    let cb = RectF64::from_pdf_rect(info.crop_box);
    let r = RectF64::from_pdf_rect(rect);
    let map_pt = |tx: f64, ty: f64| -> (f64, f64) {
        match info.rotate % 360 {
            90 => (cb.x0 + ty, cb.y0 + tx),
            180 => (cb.x1 - tx, cb.y0 + ty),
            270 => (cb.x1 - ty, cb.y1 - tx),
            _ => (cb.x0 + tx, cb.y1 - ty),
        }
    };
    let (ax, ay) = map_pt(r.x0, r.y0);
    let (bx, by) = map_pt(r.x1, r.y1);
    RectF64::normalized(ax, ay, bx, by).to_pdf_rect()
}

/// Convert a PDF page user-space rectangle (y up) into top-down viewport coordinates
/// matching `PageScene` / `CharBox::rect_pt`.
pub fn pdf_user_space_to_top_down_rect(rect: PdfRect, info: &PageInfo) -> PdfRect {
    let cb = RectF64::from_pdf_rect(info.crop_box);
    let r = RectF64::from_pdf_rect(rect);
    let map_pt = |ux: f64, uy: f64| -> (f64, f64) {
        match info.rotate % 360 {
            90 => (uy - cb.y0, ux - cb.x0),
            180 => (cb.x1 - ux, uy - cb.y0),
            270 => (cb.y1 - uy, cb.x1 - ux),
            _ => (ux - cb.x0, cb.y1 - uy),
        }
    };
    let (ax, ay) = map_pt(r.x0, r.y0);
    let (bx, by) = map_pt(r.x1, r.y1);
    RectF64::normalized(ax, ay, bx, by).to_pdf_rect()
}

/// Inline image parsed from `BI <dict entries> ID <bytes> EI`.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineImage {
    pub dict: CosDict,
    pub data: Vec<u8>,
}

/// A single operator in a PDF content stream.
#[derive(Clone, Debug, PartialEq)]
pub struct ContentOp {
    pub operands: Vec<CosObj>,
    pub operator: Vec<u8>,
    pub inline_image: Option<InlineImage>,
}

impl ContentOp {
    pub fn new(operator: &[u8], operands: Vec<CosObj>) -> Self {
        Self {
            operands,
            operator: operator.to_vec(),
            inline_image: None,
        }
    }

    pub fn inline_image(dict: CosDict, data: Vec<u8>) -> Self {
        Self {
            operands: Vec::new(),
            operator: b"BI".to_vec(),
            inline_image: Some(InlineImage { dict, data }),
        }
    }
}

/// Parse a decoded PDF content stream into a sequence of operators (including `BI ... ID ... EI`).
pub fn parse_content_stream(data: &[u8]) -> Result<Vec<ContentOp>> {
    let mut lexer = Lexer::new(data, 0);
    let mut ops = Vec::new();
    let mut operands: Vec<CosObj> = Vec::new();

    loop {
        if ops.len() >= MAX_CONTENT_OPS {
            return Err(Error::new("PDF content stream exceeds operator limit"));
        }
        match lexer.next_token()? {
            Token::End => break,
            Token::Obj(obj) => operands.push(obj),
            Token::Keyword(kw) => {
                if kw == b"BI" {
                    let img = parse_inline_image(&mut lexer)?;
                    operands.clear();
                    ops.push(ContentOp::inline_image(img.dict, img.data));
                } else {
                    ops.push(ContentOp {
                        operands: std::mem::take(&mut operands),
                        operator: kw,
                        inline_image: None,
                    });
                }
            }
        }
    }
    Ok(ops)
}

fn parse_inline_image(lexer: &mut Lexer<'_>) -> Result<InlineImage> {
    let mut dict = CosDict::new();
    loop {
        match lexer.next_token()? {
            Token::Keyword(kw) if kw == b"ID" => break,
            Token::Obj(CosObj::Name(key)) => match lexer.next_token()? {
                Token::Obj(val) => dict.set(key, val),
                Token::Keyword(kw) if kw == b"ID" => break,
                Token::End => return Err(Error::new("unterminated inline image dictionary")),
                _ => {}
            },
            Token::End => return Err(Error::new("unterminated inline image dictionary")),
            _ => {}
        }
    }

    // Per ISO 32000-1 §8.9.7, `ID` is followed by a single whitespace byte (or CRLF) before raw data.
    let bytes = lexer.data;
    let mut start = lexer.pos;
    if bytes.get(start) == Some(&b'\r') && bytes.get(start + 1) == Some(&b'\n') {
        start += 2;
    } else if bytes.get(start).is_some_and(|&b| is_whitespace(b)) {
        start += 1;
    }

    // If the inline image is uncompressed, compute exact payload length to avoid false `EI` matches.
    let min_raw_len = inline_uncompressed_len(&dict);
    let search_from = start.saturating_add(min_raw_len.unwrap_or(0)).min(bytes.len());

    let mut ei_pos = None;
    let mut scan = search_from;
    while scan + 2 <= bytes.len() {
        if &bytes[scan..scan + 2] == b"EI" {
            let before_ok = scan == start || is_whitespace(bytes[scan - 1]);
            let after_ok = scan + 2 == bytes.len()
                || is_whitespace(bytes[scan + 2])
                || is_delimiter(bytes[scan + 2]);
            if before_ok && after_ok {
                ei_pos = Some(scan);
                break;
            }
        }
        scan += 1;
    }
    let Some(end_ei) = ei_pos else {
        return Err(Error::new("inline image missing closing EI operator"));
    };

    // Strip the single whitespace separator immediately preceding `EI` if present.
    let mut data_end = end_ei;
    if let Some(exact) = min_raw_len {
        let exact_end = start.saturating_add(exact);
        if exact_end <= end_ei {
            data_end = exact_end;
        }
    } else if data_end > start {
        if data_end >= start + 2 && &bytes[data_end - 2..data_end] == b"\r\n" {
            data_end -= 2;
        } else if is_whitespace(bytes[data_end - 1]) {
            data_end -= 1;
        }
    }

    lexer.pos = end_ei + 2;
    Ok(InlineImage {
        dict,
        data: bytes[start..data_end].to_vec(),
    })
}

fn inline_uncompressed_len(dict: &CosDict) -> Option<usize> {
    if dict.get(b"F").is_some() || dict.get(b"Filter").is_some() {
        return None;
    }
    let w = dict.get_int(b"W").or_else(|| dict.get_int(b"Width"))?.max(0) as usize;
    let h = dict.get_int(b"H").or_else(|| dict.get_int(b"Height"))?.max(0) as usize;
    let bpc = dict
        .get_int(b"BPC")
        .or_else(|| dict.get_int(b"BitsPerComponent"))
        .unwrap_or(if matches!(dict.get(b"IM").or_else(|| dict.get(b"ImageMask")), Some(CosObj::Bool(true))) {
            1
        } else {
            8
        })
        .max(1) as usize;
    let comps = if matches!(dict.get(b"IM").or_else(|| dict.get(b"ImageMask")), Some(CosObj::Bool(true))) {
        1usize
    } else {
        match dict.get(b"CS").or_else(|| dict.get(b"ColorSpace")) {
            Some(CosObj::Name(n)) => match n.as_slice() {
                b"G" | b"DeviceGray" | b"I" | b"Indexed" => 1,
                b"RGB" | b"DeviceRGB" => 3,
                b"CMYK" | b"DeviceCMYK" => 4,
                _ => return None,
            },
            Some(CosObj::Array(arr)) => match arr.first() {
                Some(CosObj::Name(n)) if n.as_slice() == b"I" || n.as_slice() == b"Indexed" => 1,
                _ => return None,
            },
            _ => return None,
        }
    };
    let row_bytes = w.checked_mul(comps)?.checked_mul(bpc)?.div_ceil(8);
    row_bytes.checked_mul(h)
}

/// Serialize a list of content stream operators back into valid PDF content stream bytes.
pub fn serialize_content_stream(ops: &[ContentOp]) -> Vec<u8> {
    let mut out = Vec::new();
    for op in ops {
        if let Some(img) = &op.inline_image {
            out.extend_from_slice(b"BI\n");
            for (k, v) in img.dict.entries() {
                write_cos(&CosObj::Name(k.clone()), &[], &mut out);
                out.push(b' ');
                write_cos(v, &[], &mut out);
                out.push(b'\n');
            }
            out.extend_from_slice(b"ID ");
            out.extend_from_slice(&img.data);
            out.extend_from_slice(b"\nEI\n");
            continue;
        }
        for operand in &op.operands {
            write_cos(operand, &[], &mut out);
            out.push(b' ');
        }
        out.extend_from_slice(&op.operator);
        out.push(b'\n');
    }
    out
}

/// Format a floating-point coordinate concisely for PDF content streams.
pub fn cos_num(v: f64) -> CosObj {
    if !v.is_finite() {
        return CosObj::Int(0);
    }
    let rounded = (v * 1_000_000.0).round() / 1_000_000.0;
    if (rounded - rounded.round()).abs() < 1e-6 && rounded.abs() < 1e12 {
        CosObj::Int(rounded.round() as i64)
    } else {
        CosObj::Real(rounded)
    }
}

/// Helper to create a `CosObj::Str` preserving literal vs hex style cleanly.
pub fn cos_bytes_str(bytes: Vec<u8>, prefer_hex: bool) -> CosObj {
    if prefer_hex || bytes.iter().any(|&b| b < 0x20 || b >= 0x7F) {
        CosObj::Str(CosString::Hex(bytes))
    } else {
        CosObj::Str(CosString::Literal(bytes))
    }
}

/// Resolve a page's `/Resources` dictionary, walking inherited `/Parent` nodes up to `MAX_OBJECT_DEPTH`.
pub(crate) fn resolve_inherited_resources(
    container: &mut PdfContainer,
    page_dict: &CosDict,
) -> Result<CosDict> {
    if let Some(res_val) = page_dict.get(b"Resources").cloned()
        && let Some(d) = container.deref(&res_val)?.as_dict().cloned()
    {
        return Ok(d);
    }
    let mut parent = page_dict.get_ref(b"Parent");
    let mut depth = 0usize;
    while let Some(pid) = parent {
        if depth > MAX_OBJECT_DEPTH {
            break;
        }
        depth += 1;
        let pobj = container.resolve(pid)?;
        let Some(pdict) = pobj.as_dict() else {
            break;
        };
        if let Some(res_val) = pdict.get(b"Resources").cloned()
            && let Some(d) = container.deref(&res_val)?.as_dict().cloned()
        {
            return Ok(d);
        }
        parent = pdict.get_ref(b"Parent");
    }
    Ok(CosDict::new())
}

/// Decode and concatenate a page's `/Contents` stream (or array of streams).
pub(crate) fn collect_page_content_bytes(
    container: &mut PdfContainer,
    page_dict: &CosDict,
) -> Result<Vec<u8>> {
    let Some(contents_val) = page_dict.get(b"Contents").cloned() else {
        return Ok(Vec::new());
    };
    let resolved = container.deref(&contents_val)?;
    match resolved {
        CosObj::Stream { dict, data } => container.decode_stream(&dict, &data),
        CosObj::Array(arr) => {
            let mut out = Vec::new();
            for item in arr {
                if let CosObj::Stream { dict, data } = container.deref(&item)? {
                    if !out.is_empty() {
                        out.push(b'\n');
                    }
                    out.extend_from_slice(&container.decode_stream(&dict, &data)?);
                }
            }
            Ok(out)
        }
        _ => Ok(Vec::new()),
    }
}
