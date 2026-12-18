// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Standalone leak-0 verification engine (#405 R12 / T12 / D8).
//!
//! Designed as an independent, reusable function so both PDF redaction (Step A2–C) and
//! future DOCX/XLSX/PPTX PDF export checks (D8) call the exact same verifier.
//!
//! Checks all 5 encodings (UTF-8, UTF-16BE, PDFDocEncoding, Hex strings, and Font glyph codes)
//! across raw bytes, every COS object, and every decoded stream, plus geometric glyph presence
//! inside redacted rectangles, metadata stripping, and non-incremental structure.
//! Error/finding messages NEVER include secret phrases (R10).

use std::collections::{HashMap, HashSet};

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, CosString, MAX_OBJECT_DEPTH, ObjectId};
use crate::redaction::content::{
    Matrix, RectF64, collect_page_content_bytes, parse_content_stream, resolve_inherited_resources,
};
use crate::redaction::font::{
    ResolvedFont, WritingMode, encode_pdf_doc_encoding, resolve_font,
};
use crate::scene::{PdfRect, collect_pages};
use crate::xref::XrefEntry;
use crate::Result;

/// Category of a leak detected by [`verify_no_leaks`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LeakKind {
    Utf8,
    Utf16Be,
    PdfDocEncoding,
    HexString,
    FontCode,
    TextInsideRedactedRect,
    MetadataRemaining,
    IncrementalUpdateRemaining,
}

/// A single leak finding (deliberately omits the secret phrase text per R10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeakFinding {
    pub kind: LeakKind,
    pub location: String,
    pub phrase_index: Option<usize>,
}

/// Specification of what [`verify_no_leaks`] must verify on a PDF byte stream.
#[derive(Clone, Debug, Default)]
pub struct LeakCheckSpec {
    /// Forbidden phrases that must not appear in any encoding anywhere in the PDF.
    pub forbidden_phrases: Vec<String>,
    /// `(page_index_0based, rect_in_pdf_user_space)` regions where re-extracted text must be 0.
    pub redacted_regions: Vec<(usize, PdfRect)>,
    /// Require `/Info`, XMP `/Metadata`, `/StructTreeRoot`, `/Outlines`, `/PieceInfo`, `/Thumb`,
    /// `/PageLabels`, `/EmbeddedFiles`, `/JavaScript`, `/OCProperties`, `/ActualText` to be absent.
    pub require_metadata_stripped: bool,
    /// Require single revision (`%%EOF` == 1, `startxref` == 1, no `/Prev`).
    pub require_no_incremental_update: bool,
}

/// Result of [`verify_no_leaks`].
#[derive(Clone, Debug, Default)]
pub struct LeakCheckReport {
    pub findings: Vec<LeakFinding>,
    pub streams_checked: usize,
    pub pages_checked: usize,
}

impl LeakCheckReport {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Precomputed byte representations of a forbidden phrase across encodings.
struct EncodedPhrase {
    index: usize,
    text: String,
    utf8: Vec<u8>,
    utf16be: Vec<u8>,
    utf16be_bom: Vec<u8>,
    pdf_doc: Option<Vec<u8>>,
    hex_variants: Vec<Vec<u8>>,
}

impl EncodedPhrase {
    fn new(index: usize, text: &str) -> Self {
        let utf8 = text.as_bytes().to_vec();
        // limit-ok: bounded by caller-supplied forbidden phrase string in memory
        let mut utf16be = Vec::with_capacity(text.len() * 2);
        for u in text.encode_utf16() {
            utf16be.extend_from_slice(&u.to_be_bytes());
        }
        // limit-ok: bounded by utf16be buffer length plus 2-byte BOM
        let mut utf16be_bom = Vec::with_capacity(utf16be.len() + 2);
        utf16be_bom.extend_from_slice(&[0xFE, 0xFF]);
        utf16be_bom.extend_from_slice(&utf16be);

        let pdf_doc = encode_pdf_doc_encoding(text);

        let mut hex_variants = Vec::new();
        if !utf8.is_empty() {
            hex_variants.push(to_upper_hex(&utf8));
        }
        if !utf16be.is_empty() {
            hex_variants.push(to_upper_hex(&utf16be));
            hex_variants.push(to_upper_hex(&utf16be_bom));
        }
        if let Some(pd) = &pdf_doc
            && pd != &utf8
            && !pd.is_empty()
        {
            hex_variants.push(to_upper_hex(pd));
        }

        Self {
            index,
            text: text.to_string(),
            utf8,
            utf16be,
            utf16be_bom,
            pdf_doc,
            hex_variants,
        }
    }
}

/// Run comprehensive leak-0 verification on `pdf_bytes` (R12 / T12 / D8).
///
/// Always run this on the redacted PDF *before* stamping reason labels.
pub fn verify_no_leaks(
    pdf_bytes: &[u8],
    password: Option<&str>,
    spec: &LeakCheckSpec,
) -> Result<LeakCheckReport> {
    let mut report = LeakCheckReport::default();
    let encoded_phrases: Vec<EncodedPhrase> = spec
        .forbidden_phrases
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_empty())
        .map(|(idx, p)| EncodedPhrase::new(idx, p))
        .collect();

    // 1. Non-incremental check on raw bytes.
    if spec.require_no_incremental_update {
        let eof_count = count_subslice(pdf_bytes, b"%%EOF");
        let startxref_count = count_subslice(pdf_bytes, b"startxref");
        if eof_count != 1 || startxref_count != 1 {
            report.findings.push(LeakFinding {
                kind: LeakKind::IncrementalUpdateRemaining,
                location: format!("raw PDF (%%EOF={eof_count}, startxref={startxref_count})"),
                phrase_index: None,
            });
        }
    }

    // 2. Open PDF container (supporting encrypted output when password is given).
    let mut container = match password {
        Some(pw) => PdfContainer::from_bytes_with_password(pdf_bytes.to_vec(), pw)?,
        None => PdfContainer::from_bytes(pdf_bytes.to_vec())?,
    };

    if spec.require_no_incremental_update {
        if container.revisions().len() != 1 {
            report.findings.push(LeakFinding {
                kind: LeakKind::IncrementalUpdateRemaining,
                location: format!("xref revisions={}", container.revisions().len()),
                phrase_index: None,
            });
        }
        let trailer = &container.revisions()[container.latest_revision_index()].trailer;
        if trailer.get(b"Prev").is_some() || trailer.get(b"XRefStm").is_some() {
            report.findings.push(LeakFinding {
                kind: LeakKind::IncrementalUpdateRemaining,
                location: "trailer /Prev or /XRefStm".to_string(),
                phrase_index: None,
            });
        }
    }

    // 3. Raw byte scan across entire file for UTF-8, UTF-16BE, PDFDocEncoding, and Hex strings.
    scan_bytes_for_phrases(pdf_bytes, "raw PDF", &encoded_phrases, &mut report.findings);

    // 4. Scan EVERY indirect object across ALL revisions (COS strings, names, decoded streams, metadata).
    let mut obj_ids: Vec<ObjectId> = Vec::new();
    let mut seen_nums: HashSet<u32> = HashSet::new();
    for rev in container.revisions().iter().rev() {
        for (&num, entry) in &rev.entries {
            if num == 0 || !seen_nums.insert(num) {
                continue;
            }
            match entry {
                XrefEntry::InUse { generation, .. } => {
                    obj_ids.push(ObjectId::new(num, *generation));
                }
                XrefEntry::Compressed { .. } => {
                    obj_ids.push(ObjectId::new(num, 0));
                }
                XrefEntry::Free { .. } => {}
            }
        }
    }
    obj_ids.sort();

    for id in obj_ids {
        let obj = container.resolve(id)?;
        let loc = format!("object {} {}", id.num, id.generation);
        scan_cos_object(&obj, &loc, &encoded_phrases, spec.require_metadata_stripped, &mut report.findings);

        if let CosObj::Stream { dict, data } = &obj {
            // Skip image-codec binary streams (DCT/JPX/CCITTFax/JBIG2) for raw text substring scans;
            // all general-purpose streams (Flate/LZW/RunLength/ASCIIHex/ASCII85/uncompressed) MUST decode cleanly (fail closed).
            if is_image_codec_stream(dict) {
                continue;
            }
            let decoded = container.decode_stream(dict, data)?;
            report.streams_checked += 1;
            let stm_loc = format!("decoded stream {} {}", id.num, id.generation);
            scan_bytes_for_phrases(&decoded, &stm_loc, &encoded_phrases, &mut report.findings);
            if spec.require_metadata_stripped
                && (contains_subslice(&decoded, b"/ActualText")
                    || contains_subslice(&decoded, b"/Alt ")
                    || contains_subslice(&decoded, b"/Alt("))
            {
                report.findings.push(LeakFinding {
                    kind: LeakKind::MetadataRemaining,
                    location: format!("{stm_loc} /ActualText or /Alt"),
                    phrase_index: None,
                });
            }
        }
    }

    // 5. Metadata check on trailer & catalog.
    if spec.require_metadata_stripped {
        let trailer = container.revisions()[container.latest_revision_index()].trailer.clone();
        if trailer.get(b"Info").is_some() {
            report.findings.push(LeakFinding {
                kind: LeakKind::MetadataRemaining,
                location: "trailer /Info".to_string(),
                phrase_index: None,
            });
        }
        if let Ok((_, cat)) = container.catalog() {
            for key in [
                b"Metadata".as_slice(),
                b"StructTreeRoot",
                b"MarkInfo",
                b"Outlines",
                b"PieceInfo",
                b"PageLabels",
                b"OCProperties",
                b"AF",
                b"Perms",
            ] {
                if cat.get(key).is_some() {
                    report.findings.push(LeakFinding {
                        kind: LeakKind::MetadataRemaining,
                        location: format!("catalog /{}", String::from_utf8_lossy(key)),
                        phrase_index: None,
                    });
                }
            }
            if let Some(names_val) = cat.get(b"Names").cloned()
                && let Ok(names_obj) = container.deref(&names_val)
                && let Some(names_dict) = names_obj.as_dict()
            {
                for key in [b"EmbeddedFiles".as_slice(), b"JavaScript"] {
                    if names_dict.get(key).is_some() {
                        report.findings.push(LeakFinding {
                            kind: LeakKind::MetadataRemaining,
                            location: format!("catalog /Names /{}", String::from_utf8_lossy(key)),
                            phrase_index: None,
                        });
                    }
                }
            }
        }
    }

    // 6. Per-page content stream + Form XObject verification:
    //    - Font-code decoding & reverse-encoded byte check (Encoding #5: CID & 1-byte)
    //    - Geometric text-inside-redacted-rect check (R1 / R12)
    let pages = collect_pages(&mut container)?;
    let mut regions_by_page: HashMap<usize, Vec<RectF64>> = HashMap::new();
    for &(page_idx, rect) in &spec.redacted_regions {
        regions_by_page
            .entry(page_idx)
            .or_default()
            .push(RectF64::from_pdf_rect(rect));
    }

    for page in &pages {
        report.pages_checked += 1;
        let page_obj = container.resolve(page.object_id)?;
        let Some(page_dict) = page_obj.as_dict().cloned() else {
            continue;
        };
        if spec.require_metadata_stripped && page_dict.get(b"Thumb").is_some() {
            report.findings.push(LeakFinding {
                kind: LeakKind::MetadataRemaining,
                location: format!("page {} /Thumb", page.index + 1),
                phrase_index: None,
            });
        }

        let resources = resolve_inherited_resources(&mut container, &page_dict)?;
        let stream_bytes = collect_page_content_bytes(&mut container, &page_dict)?;
        let page_rects = regions_by_page
            .get(&page.index)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let mut extracted_text = String::new();
        verify_stream_fonts_and_rects(
            &mut container,
            &stream_bytes,
            &resources,
            Matrix::IDENTITY,
            page.index,
            page_rects,
            &encoded_phrases,
            &mut extracted_text,
            &mut report.findings,
            0,
        )?;

        // Check concatenated Unicode text extracted via fonts on this page (catches split TJ / multi-Tj).
        let compact_text: String = extracted_text.chars().filter(|c| !c.is_whitespace()).collect();
        for ep in &encoded_phrases {
            let compact_phrase: String = ep.text.chars().filter(|c| !c.is_whitespace()).collect();
            if extracted_text.contains(&ep.text)
                || (!compact_phrase.is_empty() && compact_text.contains(&compact_phrase))
            {
                push_unique_finding(
                    &mut report.findings,
                    LeakFinding {
                        kind: LeakKind::FontCode,
                        location: format!("page {} extracted text", page.index + 1),
                        phrase_index: Some(ep.index),
                    },
                );
            }
        }
    }

    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn verify_stream_fonts_and_rects(
    container: &mut PdfContainer,
    stream_bytes: &[u8],
    resources: &CosDict,
    initial_ctm: Matrix,
    page_index: usize,
    rects: &[RectF64],
    phrases: &[EncodedPhrase],
    extracted_out: &mut String,
    findings: &mut Vec<LeakFinding>,
    depth: usize,
) -> Result<()> {
    if depth > 32 || stream_bytes.is_empty() {
        return Ok(());
    }
    let ops = parse_content_stream(stream_bytes)?;

    // Resolve all fonts in `/Resources /Font`.
    let mut fonts: HashMap<Vec<u8>, ResolvedFont> = HashMap::new();
    let mut font_phrase_bytes: HashMap<Vec<u8>, Vec<(usize, Vec<u8>)>> = HashMap::new();
    if let Some(font_res_val) = resources.get(b"Font").cloned()
        && let Ok(font_res_obj) = container.deref(&font_res_val)
        && let Some(font_dict) = font_res_obj.as_dict()
    {
        for (name, val) in font_dict.entries() {
            let name_str = String::from_utf8_lossy(name).into_owned();
            if let Ok(rf) = resolve_font(container, &name_str, val) {
                let mut encoded_list = Vec::new();
                for ep in phrases {
                    for seq in rf.encode_phrase_variants(&ep.text) {
                        encoded_list.push((ep.index, seq));
                    }
                }
                if !encoded_list.is_empty() {
                    font_phrase_bytes.insert(name.clone(), encoded_list);
                }
                fonts.insert(name.clone(), rf);
            }
        }
    }

    let mut ctm = initial_ctm;
    let mut gstack: Vec<(Matrix, Vec<u8>, f64, f64, f64, f64, f64, f64)> = Vec::new();
    let mut cur_font: Vec<u8> = Vec::new();
    let mut tfs = 12.0f64;
    let mut tc = 0.0f64;
    let mut tw = 0.0f64;
    let mut tz = 100.0f64;
    let mut tl = 0.0f64;
    let mut ts = 0.0f64;
    let mut tm = Matrix::IDENTITY;
    let mut tlm = Matrix::IDENTITY;
    let mut rect_hit_recorded = false;

    for op in &ops {
        match op.operator.as_slice() {
            b"q" => gstack.push((ctm, cur_font.clone(), tfs, tc, tw, tz, tl, ts)),
            b"Q" => {
                if let Some(s) = gstack.pop() {
                    ctm = s.0;
                    cur_font = s.1;
                    tfs = s.2;
                    tc = s.3;
                    tw = s.4;
                    tz = s.5;
                    tl = s.6;
                    ts = s.7;
                }
            }
            b"cm" if op.operands.len() >= 6 => {
                if let Some(m) = Matrix::from_array(&op.operands[..6]) {
                    ctm = m.concat(ctm);
                }
            }
            b"BT" => {
                tm = Matrix::IDENTITY;
                tlm = Matrix::IDENTITY;
            }
            b"Tf" if op.operands.len() >= 2 => {
                if let CosObj::Name(n) = &op.operands[0] {
                    cur_font = n.clone();
                }
                if let Some(sz) = op.operands[1].as_f64() {
                    tfs = sz;
                }
            }
            b"Tc" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tc = v;
                }
            }
            b"Tw" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tw = v;
                }
            }
            b"Tz" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tz = v;
                }
            }
            b"TL" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    tl = v;
                }
            }
            b"Ts" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    ts = v;
                }
            }
            b"Td" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    tlm = Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
            }
            b"TD" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    tl = -ty;
                    tlm = Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
            }
            b"Tm" if op.operands.len() >= 6 => {
                if let Some(m) = Matrix::from_array(&op.operands[..6]) {
                    tm = m;
                    tlm = m;
                }
            }
            b"T*" => {
                tlm = Matrix::translate(0.0, -tl).concat(tlm);
                tm = tlm;
            }
            b"Tj" | b"'" | b"\"" | b"TJ" => {
                if op.operator.as_slice() == b"'" {
                    tlm = Matrix::translate(0.0, -tl).concat(tlm);
                    tm = tlm;
                } else if op.operator.as_slice() == b"\"" && op.operands.len() >= 3 {
                    if let Some(v) = op.operands[0].as_f64() {
                        tw = v;
                    }
                    if let Some(v) = op.operands[1].as_f64() {
                        tc = v;
                    }
                    tlm = Matrix::translate(0.0, -tl).concat(tlm);
                    tm = tlm;
                }

                // Collect string/number items for this text op.
                let mut items: Vec<std::result::Result<(&[u8], bool), f64>> = Vec::new();
                match op.operator.as_slice() {
                    b"Tj" | b"'" => {
                        if let Some(CosObj::Str(s)) = op.operands.first() {
                            items.push(Ok((s.as_bytes(), matches!(s, CosString::Hex(_)))));
                        }
                    }
                    b"\"" => {
                        if let Some(CosObj::Str(s)) = op.operands.get(2) {
                            items.push(Ok((s.as_bytes(), matches!(s, CosString::Hex(_)))));
                        }
                    }
                    b"TJ" => {
                        if let Some(CosObj::Array(arr)) = op.operands.first() {
                            for el in arr {
                                match el {
                                    CosObj::Str(s) => {
                                        items.push(Ok((
                                            s.as_bytes(),
                                            matches!(s, CosString::Hex(_)),
                                        )));
                                    }
                                    other => {
                                        if let Some(adj) = other.as_f64() {
                                            items.push(Err(adj));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }

                let font = fonts.get(&cur_font);
                let encoded_patterns = font_phrase_bytes.get(&cur_font);
                let mut combined_raw = Vec::new();
                for item in &items {
                    if let Ok((bytes, is_hex)) = item {
                        combined_raw.extend_from_slice(bytes);
                        if *is_hex {
                            scan_bytes_for_phrases(
                                bytes,
                                &format!("page {} hex text string", page_index + 1),
                                phrases,
                                findings,
                            );
                        }
                    }
                }
                if let Some(patterns) = encoded_patterns {
                    for (p_idx, seq) in patterns {
                        if contains_subslice(&combined_raw, seq) {
                            push_unique_finding(
                                findings,
                                LeakFinding {
                                    kind: LeakKind::FontCode,
                                    location: format!(
                                        "page {} font /{} code bytes",
                                        page_index + 1,
                                        String::from_utf8_lossy(&cur_font)
                                    ),
                                    phrase_index: Some(*p_idx),
                                },
                            );
                        }
                    }
                }

                if let Some(rf) = font
                    && rf.is_unsupported().is_none()
                {
                    let th = tz / 100.0;
                    let wmode = rf.writing_mode();
                    for item in items {
                        match item {
                            Err(adj) => {
                                if wmode == WritingMode::Vertical {
                                    let dy = (-adj / 1000.0) * tfs;
                                    tm = Matrix::translate(0.0, dy).concat(tm);
                                } else {
                                    let dx = (-adj / 1000.0) * tfs * th;
                                    tm = Matrix::translate(dx, 0.0).concat(tm);
                                }
                            }
                            Ok((bytes, _)) => {
                                if let Ok(glyphs) = rf.decode_glyphs(bytes) {
                                    for g in glyphs {
                                        extracted_out.push_str(&g.unicode);
                                        let gbox = glyph_page_bbox(
                                            rf, &g, tm, ctm, tfs, th, ts, wmode,
                                        );
                                        if !rect_hit_recorded
                                            && rects.iter().any(|r| gbox.intersects(*r))
                                        {
                                            rect_hit_recorded = true;
                                            findings.push(LeakFinding {
                                                kind: LeakKind::TextInsideRedactedRect,
                                                location: format!("page {}", page_index + 1),
                                                phrase_index: None,
                                            });
                                        }
                                        let space_extra = if g.is_word_space { tw } else { 0.0 };
                                        if wmode == WritingMode::Vertical {
                                            let dy = (g.v_disp_1000 / 1000.0) * tfs + tc + space_extra;
                                            tm = Matrix::translate(0.0, dy).concat(tm);
                                        } else {
                                            let dx = ((g.width_1000 / 1000.0) * tfs + tc + space_extra) * th;
                                            tm = Matrix::translate(dx, 0.0).concat(tm);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            b"Do" if !op.operands.is_empty() => {
                if let CosObj::Name(xname) = &op.operands[0]
                    && let Some(xobjs_val) = resources.get(b"XObject").cloned()
                    && let Ok(xobjs_obj) = container.deref(&xobjs_val)
                    && let Some(xobjs_dict) = xobjs_obj.as_dict()
                    && let Some(target_val) = xobjs_dict.get(xname).cloned()
                    && let Ok(CosObj::Stream { dict: fdict, data: fdata }) = container.deref(&target_val)
                    && fdict.get_name(b"Subtype") == Some(b"Form")
                    && let Ok(form_bytes) = container.decode_stream(&fdict, &fdata)
                {
                    let form_matrix = fdict
                        .get_array(b"Matrix")
                        .and_then(Matrix::from_array)
                        .unwrap_or(Matrix::IDENTITY);
                    let child_ctm = form_matrix.concat(ctm);
                    let child_res = match fdict.get(b"Resources").cloned() {
                        Some(r) => container
                            .deref(&r)
                            .ok()
                            .and_then(|o| o.as_dict().cloned())
                            .unwrap_or_else(|| resources.clone()),
                        None => resources.clone(),
                    };
                    verify_stream_fonts_and_rects(
                        container,
                        &form_bytes,
                        &child_res,
                        child_ctm,
                        page_index,
                        rects,
                        phrases,
                        extracted_out,
                        findings,
                        depth + 1,
                    )?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Compute a glyph's page-space bounding box given current text rendering state.
#[allow(clippy::too_many_arguments)]
pub(crate) fn glyph_page_bbox(
    font: &ResolvedFont,
    g: &crate::redaction::font::DecodedGlyph,
    tm: Matrix,
    ctm: Matrix,
    tfs: f64,
    th: f64,
    ts: f64,
    wmode: WritingMode,
) -> RectF64 {
    let trm = Matrix([tfs * th, 0.0, 0.0, tfs, 0.0, ts]).concat(tm).concat(ctm);
    let local = if wmode == WritingMode::Vertical {
        let half_w = (g.width_1000.abs().max(500.0) / 1000.0) * 0.5;
        let vx = g.v_origin_1000.0 / 1000.0;
        let vy = g.v_origin_1000.1 / 1000.0;
        let disp = g.v_disp_1000 / 1000.0;
        let y_top = (vy - 0.88).max(0.0).min(0.2);
        let (ya, yb) = if disp < 0.0 {
            (y_top + disp, y_top)
        } else {
            (y_top, y_top + disp.max(0.8))
        };
        let cx = if vx.abs() > 0.01 { 0.0 } else { half_w };
        RectF64::normalized(cx - half_w, ya, cx + half_w, yb)
    } else {
        let w = (g.width_1000 / 1000.0).max(0.1);
        let asc = (font.ascent_1000 / 1000.0).max(0.5);
        let desc = (font.descent_1000 / 1000.0).min(-0.1);
        RectF64::normalized(0.0, desc, w, asc)
    };
    trm.transform_rect_bbox(local)
}

fn scan_cos_object(
    obj: &CosObj,
    loc: &str,
    phrases: &[EncodedPhrase],
    check_metadata: bool,
    findings: &mut Vec<LeakFinding>,
) {
    let mut stack: Vec<(&CosObj, usize)> = vec![(obj, 0)];
    while let Some((cur, depth)) = stack.pop() {
        if depth > MAX_OBJECT_DEPTH {
            continue;
        }
        match cur {
            CosObj::Str(s) => {
                let is_hex = matches!(s, CosString::Hex(_));
                let bytes = s.as_bytes();
                for ep in phrases {
                    if !ep.utf8.is_empty() && contains_subslice(bytes, &ep.utf8) {
                        push_unique_finding(
                            findings,
                            LeakFinding {
                                kind: if is_hex { LeakKind::HexString } else { LeakKind::Utf8 },
                                location: loc.to_string(),
                                phrase_index: Some(ep.index),
                            },
                        );
                    }
                    if !ep.utf16be.is_empty()
                        && (contains_subslice(bytes, &ep.utf16be_bom)
                            || contains_subslice(bytes, &ep.utf16be))
                    {
                        push_unique_finding(
                            findings,
                            LeakFinding {
                                kind: if is_hex {
                                    LeakKind::HexString
                                } else {
                                    LeakKind::Utf16Be
                                },
                                location: loc.to_string(),
                                phrase_index: Some(ep.index),
                            },
                        );
                    }
                    if let Some(pd) = &ep.pdf_doc
                        && !pd.is_empty()
                        && contains_subslice(bytes, pd)
                    {
                        let kind = if is_hex {
                            LeakKind::HexString
                        } else if pd == &ep.utf8 {
                            LeakKind::Utf8
                        } else {
                            LeakKind::PdfDocEncoding
                        };
                        push_unique_finding(
                            findings,
                            LeakFinding {
                                kind,
                                location: loc.to_string(),
                                phrase_index: Some(ep.index),
                            },
                        );
                    }
                }
            }
            CosObj::Name(name) => {
                for ep in phrases {
                    if !ep.utf8.is_empty() && contains_subslice(name, &ep.utf8) {
                        push_unique_finding(
                            findings,
                            LeakFinding {
                                kind: LeakKind::Utf8,
                                location: format!("{loc} name"),
                                phrase_index: Some(ep.index),
                            },
                        );
                    }
                }
            }
            CosObj::Array(arr) => {
                for item in arr {
                    stack.push((item, depth + 1));
                }
            }
            CosObj::Dict(d) | CosObj::Stream { dict: d, .. } => {
                if check_metadata {
                    for forbidden_key in [
                        b"Metadata".as_slice(),
                        b"PieceInfo",
                        b"StructParents",
                        b"StructParent",
                        b"ActualText",
                    ] {
                        if d.get(forbidden_key).is_some() {
                            push_unique_finding(
                                findings,
                                LeakFinding {
                                    kind: LeakKind::MetadataRemaining,
                                    location: format!(
                                        "{loc} /{}",
                                        String::from_utf8_lossy(forbidden_key)
                                    ),
                                    phrase_index: None,
                                },
                            );
                        }
                    }
                }
                for (_, val) in d.entries() {
                    stack.push((val, depth + 1));
                }
            }
            _ => {}
        }
    }
}

fn scan_bytes_for_phrases(
    haystack: &[u8],
    loc: &str,
    phrases: &[EncodedPhrase],
    findings: &mut Vec<LeakFinding>,
) {
    if haystack.is_empty() || phrases.is_empty() {
        return;
    }
    let hex_only = extract_hex_stream_upper(haystack);

    for ep in phrases {
        if !ep.utf8.is_empty() && contains_subslice(haystack, &ep.utf8) {
            push_unique_finding(
                findings,
                LeakFinding {
                    kind: LeakKind::Utf8,
                    location: loc.to_string(),
                    phrase_index: Some(ep.index),
                },
            );
        }
        if !ep.utf16be.is_empty()
            && (contains_subslice(haystack, &ep.utf16be_bom)
                || contains_subslice(haystack, &ep.utf16be))
        {
            push_unique_finding(
                findings,
                LeakFinding {
                    kind: LeakKind::Utf16Be,
                    location: loc.to_string(),
                    phrase_index: Some(ep.index),
                },
            );
        }
        if let Some(pd) = &ep.pdf_doc
            && !pd.is_empty()
            && pd != &ep.utf8
            && contains_subslice(haystack, pd)
        {
            push_unique_finding(
                findings,
                LeakFinding {
                    kind: LeakKind::PdfDocEncoding,
                    location: loc.to_string(),
                    phrase_index: Some(ep.index),
                },
            );
        }
        if !hex_only.is_empty() {
            for hex_needle in &ep.hex_variants {
                if !hex_needle.is_empty() && contains_subslice(&hex_only, hex_needle) {
                    push_unique_finding(
                        findings,
                        LeakFinding {
                            kind: LeakKind::HexString,
                            location: loc.to_string(),
                            phrase_index: Some(ep.index),
                        },
                    );
                    break;
                }
            }
        }
    }
}

/// Extract concatenated uppercase hex characters from `<...>` PDF hex literals inside `data`,
/// separated by `\0` so matches cannot span across unrelated hex strings.
fn extract_hex_stream_upper(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        if data[i] == b'<' && data.get(i + 1) != Some(&b'<') {
            i += 1;
            let start_len = out.len();
            while i < data.len() && data[i] != b'>' {
                let b = data[i];
                if b.is_ascii_hexdigit() {
                    out.push(b.to_ascii_uppercase());
                } else if !matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0C) {
                    // Not a clean hex literal: rewind.
                    out.truncate(start_len);
                    break;
                }
                i += 1;
            }
            if out.len() > start_len {
                out.push(0);
            }
        }
        i += 1;
    }
    out
}

fn is_image_codec_stream(dict: &CosDict) -> bool {
    let is_codec_name = |name: &[u8]| {
        matches!(
            name,
            b"DCTDecode" | b"DCT" | b"JPXDecode" | b"CCITTFaxDecode" | b"CCF" | b"JBIG2Decode"
        )
    };
    match dict.get(b"Filter") {
        Some(CosObj::Name(n)) => is_codec_name(n),
        Some(CosObj::Array(arr)) => arr.iter().any(|item| match item {
            CosObj::Name(n) => is_codec_name(n),
            _ => false,
        }),
        _ => false,
    }
}

fn to_upper_hex(bytes: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    // limit-ok: 2 hex ASCII bytes per input byte of caller-supplied phrase
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[usize::from(b >> 4)]);
        out.push(HEX[usize::from(b & 0x0F)]);
    }
    out
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn count_subslice(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

fn push_unique_finding(findings: &mut Vec<LeakFinding>, f: LeakFinding) {
    if !findings.contains(&f) {
        findings.push(f);
    }
}
