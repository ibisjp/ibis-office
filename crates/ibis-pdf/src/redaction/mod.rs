// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Irreversible PDF redaction engine (#405 Step A2).
//!
//! Performs physical glyph-level text removal (Type0 horizontal/vertical, 1-byte simple fonts,
//! Type3, invisible/white/clipped text), recursive Form XObject redaction with per-use cloning
//! for shared XObjects, raster & inline image pixel destruction (+ `/SMask`), vector path/shading
//! removal, annotation & `/AcroForm` value removal, digital signature invalidation/stripping,
//! hidden document metadata & OCG OFF removal, non-incremental GC rewrite, automated leak-0
//! verification before reason-label stamping, and `krilla` subset-embedded reason labels.

pub mod annots_and_hidden;
pub mod audit;
pub mod content;
pub mod font;
pub mod image;
pub mod label;
pub mod pii;
pub mod vector;
pub mod verify;

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

use crate::container::{PdfContainer, RewriteOptions, StripMetadataOptions};
use crate::cos::{CosDict, CosObj, CosString, ObjectId, StreamData};
use crate::scene::{PageInfo, PdfRect, collect_pages};
use crate::{Error, Result};

pub use audit::{AUDIT_SCHEMA_VERSION, AuditCertificate, AuditRegionEntry};
pub use content::{pdf_user_space_to_top_down_rect, top_down_rect_to_pdf_user_space};
pub use image::{DecodedRaster, ImageDecoderFn, RasterColorSpace};
pub use label::LabelFont;
pub use pii::{
    CandidateKind, CandidateSearchOptions, PiiPreset, RedactionCandidate, TextMatch,
    default_reason_label, find_pdf_redaction_candidates, is_valid_corporate_number,
    is_valid_my_number, scan_text_for_candidates,
};
pub use verify::{LeakCheckReport, LeakCheckSpec, LeakFinding, LeakKind, verify_no_leaks};

const MAX_FORM_DEPTH: usize = 32;

/// How to encrypt (or clear) the redacted output PDF (R15 / D6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncryptionPolicy {
    /// Emit an unencrypted redacted PDF (default per #405 D6).
    #[default]
    Clear,
    /// Re-encrypt the redacted PDF with the source PDF's encryption key and permissions (when encrypted).
    PreserveSource,
}

/// A single rectangular region to irreversibly redact on a specific page.
#[derive(Clone, Debug)]
pub struct RedactionRegion {
    /// 0-based page index.
    pub page_index: usize,
    /// Rectangle in PDF page user-space points (bottom-left origin, y up, matching `/MediaBox`).
    /// Use [`top_down_rect_to_pdf_user_space`] if converting from `PageScene` / `CharBox::rect_pt`.
    pub rect: PdfRect,
    /// Optional white reason label stamped centered inside the box *after* leak-0 verification passes (R16).
    pub reason_label: Option<String>,
}

/// Configuration for [`redact_pdf_bytes`].
#[derive(Clone)]
pub struct RedactionOptions {
    /// Regions to physically remove and cover with opaque redaction boxes.
    pub regions: Vec<RedactionRegion>,
    /// Phrases that must be proven absent across all 5 encodings in [`verify_no_leaks`] (R12).
    pub forbidden_phrases: Vec<String>,
    /// Password used to open an encrypted source PDF, if required (R15).
    pub password: Option<String>,
    /// Whether the redacted output should be unencrypted (default) or re-encrypted (D6).
    pub encryption_policy: EncryptionPolicy,
    /// Fill color for redacted rectangles in RGB `[0.0..=1.0]` (default solid black `[0, 0, 0]`).
    pub fill_rgb: [f64; 3],
    /// Strip all hidden document data (`/Info`, XMP, StructTreeRoot, Outlines, PieceInfo, Thumb,
    /// PageLabels, EmbeddedFiles, JavaScript, OCG OFF, `/ActualText`) (R9). Default: `true`.
    pub strip_hidden_data: bool,
    /// Optional font bytes for `krilla` subset-embedded reason labels (R16 / D7).
    pub label_font: Option<LabelFont>,
    /// Optional custom raster image decoder callback (R6).
    pub custom_image_decoder: Option<ImageDecoderFn>,
}

impl Default for RedactionOptions {
    fn default() -> Self {
        Self {
            regions: Vec::new(),
            forbidden_phrases: Vec::new(),
            password: None,
            encryption_policy: EncryptionPolicy::Clear,
            fill_rgb: [0.0, 0.0, 0.0],
            strip_hidden_data: true,
            label_font: None,
            custom_image_decoder: None,
        }
    }
}

/// Statistics and verification summary returned by [`redact_pdf_bytes`].
#[derive(Clone, Debug, Default)]
pub struct RedactionReport {
    pub input_sha256: [u8; 32],
    pub output_sha256: [u8; 32],
    pub pages_redacted: usize,
    pub glyphs_removed: usize,
    pub images_redacted: usize,
    pub forms_redacted: usize,
    pub vectors_redacted: usize,
    pub annotations_removed: usize,
    pub form_fields_cleared: usize,
    pub signatures_invalidated: bool,
    pub invalidated_signature_fields: Vec<String>,
    pub leak_check: LeakCheckReport,
}

/// Output of [`redact_pdf_bytes`].
#[derive(Clone, Debug)]
pub struct RedactedPdf {
    pub bytes: Vec<u8>,
    pub report: RedactionReport,
}

/// Redact `input_pdf` bytes in memory and return the verified, non-incremental, GC'd redacted PDF.
///
/// Fails closed (`Err`) without producing output if any intersecting font/image/encryption cannot
/// be handled or if [`verify_no_leaks`] detects any residual leak (R10, R12).
pub fn redact_pdf_bytes(input_pdf: &[u8], options: &RedactionOptions) -> Result<RedactedPdf> {
    let input_sha256: [u8; 32] = Sha256::digest(input_pdf).into();

    // Validate reason labels contain no forbidden phrases before doing heavy work (R16).
    for reg in &options.regions {
        if let Some(lbl) = &reg.reason_label {
            for phrase in &options.forbidden_phrases {
                if !phrase.is_empty() && lbl.contains(phrase.as_str()) {
                    return Err(Error::new(format!(
                        "page {}: reason label must not contain a redacted phrase",
                        reg.page_index + 1
                    )));
                }
            }
        }
    }

    let mut container = match options.password.as_deref() {
        Some(pw) => PdfContainer::from_bytes_with_password(input_pdf.to_vec(), pw)?,
        None => PdfContainer::from_bytes(input_pdf.to_vec())?,
    };

    let output_encryption = match options.encryption_policy {
        EncryptionPolicy::Clear => None,
        EncryptionPolicy::PreserveSource => container.encryption().cloned(),
    };

    let pages = collect_pages(&mut container)?;
    if pages.is_empty() {
        return Err(Error::new("PDF contains no pages"));
    }

    // Group redaction rects per page and validate page bounds.
    // limit-ok: bounded by resolved pages already collected in memory
    let mut page_rects: Vec<Vec<content::RectF64>> = vec![Vec::new(); pages.len()];
    let mut label_stamps: Vec<label::LabelStamp> = Vec::new();
    for reg in &options.regions {
        if reg.page_index >= pages.len() {
            return Err(Error::new(format!(
                "redaction page index {} out of range (document has {} pages)",
                reg.page_index + 1,
                pages.len()
            )));
        }
        let r = content::RectF64::from_pdf_rect(reg.rect);
        if r.is_empty() {
            continue;
        }
        page_rects[reg.page_index].push(r);
        if let Some(lbl) = &reg.reason_label
            && !lbl.trim().is_empty()
        {
            label_stamps.push(label::LabelStamp {
                page_index: reg.page_index,
                rect: r,
                text: lbl.clone(),
            });
        }
    }

    let off_ocgs = if options.strip_hidden_data {
        annots_and_hidden::collect_off_ocgs(&mut container)?
    } else {
        HashSet::new()
    };

    let mut report = RedactionReport {
        input_sha256,
        ..RedactionReport::default()
    };

    // Pass 1: Content streams (text, Form XObjects, images, vectors, OCG OFF, /ActualText) per page.
    let mut unique_counter = 0usize;
    for page in &pages {
        let rects = &page_rects[page.index];
        if !rects.is_empty() {
            report.pages_redacted += 1;
        }
        redact_page_contents(
            &mut container,
            page,
            rects,
            &off_ocgs,
            options,
            &mut unique_counter,
            &mut report,
        )?;
    }

    // Pass 2: Intersecting annotations, `/AcroForm` values, digital signatures, Catalog hidden dicts.
    let cleanup = annots_and_hidden::cleanup_annotations_forms_signatures_and_catalog(
        &mut container,
        &pages,
        &page_rects,
        &off_ocgs,
        options.strip_hidden_data,
    )?;
    report.annotations_removed = cleanup.removed_annotations;
    report.form_fields_cleared = cleanup.cleared_form_fields;
    report.signatures_invalidated = cleanup.signatures_invalidated;
    report.invalidated_signature_fields = cleanup.invalidated_signature_fields;

    // Pass 3: Non-incremental full GC rewrite + metadata strip (BEFORE stamping reason labels!).
    let rewrite_opts = RewriteOptions {
        garbage_collect: true,
        strip: if options.strip_hidden_data {
            StripMetadataOptions::all()
        } else {
            StripMetadataOptions::default()
        },
    };
    let pre_label_pdf =
        container.save_full_rewrite_with_options(output_encryption.as_ref(), rewrite_opts)?;

    // Pass 4: Automated leak-0 verification strictly BEFORE stamping reason labels (R12 / R10).
    let verify_password = if output_encryption.is_some() {
        options.password.as_deref()
    } else {
        None
    };
    let leak_spec = LeakCheckSpec {
        forbidden_phrases: options.forbidden_phrases.clone(),
        redacted_regions: options
            .regions
            .iter()
            .map(|r| (r.page_index, r.rect))
            .collect(),
        require_metadata_stripped: options.strip_hidden_data,
        require_no_incremental_update: true,
    };
    let leak_report = verify_no_leaks(&pre_label_pdf, verify_password, &leak_spec)?;
    if !leak_report.is_clean() {
        let summary: Vec<String> = leak_report
            .findings
            .iter()
            .take(8)
            .map(|f| format!("{:?}@{}", f.kind, f.location))
            .collect();
        return Err(Error::new(format!(
            "redaction verification failed with {} leak finding(s): {}",
            leak_report.findings.len(),
            summary.join(", ")
        )));
    }
    report.leak_check = leak_report;

    // Pass 5: Stamp white reason labels (if any) onto the verified PDF and re-emit clean single-rev PDF.
    let final_pdf = if label_stamps.is_empty() {
        pre_label_pdf
    } else {
        let mut verified_container = match verify_password {
            Some(pw) => PdfContainer::from_bytes_with_password(pre_label_pdf, pw)?,
            None => PdfContainer::from_bytes(pre_label_pdf)?,
        };
        label::stamp_reason_labels(
            &mut verified_container,
            &label_stamps,
            options.label_font.as_ref(),
            &options.forbidden_phrases,
        )?;
        let stamped = verified_container
            .save_full_rewrite_with_options(output_encryption.as_ref(), rewrite_opts)?;

        // Re-verify forbidden phrases & non-incremental structure after label stamping (without checking
        // text-in-rect since the reason label itself intentionally sits inside the box per R16).
        let post_spec = LeakCheckSpec {
            forbidden_phrases: options.forbidden_phrases.clone(),
            redacted_regions: Vec::new(),
            require_metadata_stripped: options.strip_hidden_data,
            require_no_incremental_update: true,
        };
        let post_report = verify_no_leaks(&stamped, verify_password, &post_spec)?;
        if !post_report.is_clean() {
            return Err(Error::new(format!(
                "post-label verification failed with {} finding(s)",
                post_report.findings.len()
            )));
        }
        stamped
    };

    report.output_sha256 = Sha256::digest(&final_pdf).into();
    Ok(RedactedPdf {
        bytes: final_pdf,
        report,
    })
}

fn redact_page_contents(
    container: &mut PdfContainer,
    page: &PageInfo,
    rects: &[content::RectF64],
    off_ocgs: &HashSet<ObjectId>,
    options: &RedactionOptions,
    unique_counter: &mut usize,
    report: &mut RedactionReport,
) -> Result<()> {
    let page_obj = container.resolve(page.object_id)?;
    let Some(mut page_dict) = page_obj.as_dict().cloned() else {
        return Ok(());
    };

    let mut resources = content::resolve_inherited_resources(container, &page_dict)?;
    let mut resources_changed = false;

    if options.strip_hidden_data
        && annots_and_hidden::sanitize_properties_in_resources(container, &mut resources)?
    {
        resources_changed = true;
    }

    let raw_stream = content::collect_page_content_bytes(container, &page_dict)?;
    let page_box = content::RectF64::from_pdf_rect(page.media_box);

    let (rewritten_bytes, stream_changed) = if !raw_stream.is_empty()
        && (!rects.is_empty() || options.strip_hidden_data)
    {
        let (ops, changed, res_dirty) = redact_stream_ops(
            container,
            &raw_stream,
            &mut resources,
            content::Matrix::IDENTITY,
            page.index,
            page_box,
            rects,
            off_ocgs,
            options,
            unique_counter,
            report,
            0,
        )?;
        if res_dirty {
            resources_changed = true;
        }
        if changed || !rects.is_empty() {
            // limit-ok: bounded by ops already in memory plus caller-supplied rects
            let mut final_ops = Vec::with_capacity(ops.len() + rects.len() * 4 + 6);
            if !rects.is_empty() && !ops.is_empty() {
                final_ops.push(content::ContentOp::new(b"q", Vec::new()));
                final_ops.extend(ops);
                final_ops.push(content::ContentOp::new(b"Q", Vec::new()));
            } else {
                final_ops.extend(ops);
            }
            if !rects.is_empty() {
                final_ops.extend(label::build_redaction_fill_ops(rects, options.fill_rgb));
            }
            (Some(content::serialize_content_stream(&final_ops)), true)
        } else {
            (None, false)
        }
    } else if !rects.is_empty() {
        let fill_ops = label::build_redaction_fill_ops(rects, options.fill_rgb);
        (Some(content::serialize_content_stream(&fill_ops)), true)
    } else {
        (None, false)
    };

    if resources_changed {
        let res_id = container.alloc_object(CosObj::Dict(resources));
        page_dict.set(b"Resources".to_vec(), CosObj::Ref(res_id));
    }
    if let Some(new_bytes) = rewritten_bytes {
        let comp = miniz_oxide::deflate::compress_to_vec_zlib(&new_bytes, 6);
        let mut stm_dict = CosDict::new();
        stm_dict.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
        let stm_id = container.alloc_object(CosObj::Stream {
            dict: stm_dict,
            data: StreamData::Owned {
                bytes: comp,
                encoded: true,
            },
        });
        page_dict.set(b"Contents".to_vec(), CosObj::Ref(stm_id));
    }

    if resources_changed || stream_changed {
        container.set_object(page.object_id, CosObj::Dict(page_dict));
    }
    Ok(())
}

#[derive(Clone)]
struct GState {
    ctm: content::Matrix,
    clip_bbox: content::RectF64,
    font_name: Vec<u8>,
    tfs: f64,
    tc: f64,
    tw: f64,
    tz: f64,
    tl: f64,
    ts: f64,
}

#[allow(clippy::too_many_arguments)]
fn redact_stream_ops(
    container: &mut PdfContainer,
    stream_bytes: &[u8],
    resources: &mut CosDict,
    initial_ctm: content::Matrix,
    page_index: usize,
    page_box: content::RectF64,
    rects: &[content::RectF64],
    off_ocgs: &HashSet<ObjectId>,
    options: &RedactionOptions,
    unique_counter: &mut usize,
    report: &mut RedactionReport,
    depth: usize,
) -> Result<(Vec<content::ContentOp>, bool, bool)> {
    if depth > MAX_FORM_DEPTH {
        return Err(Error::new(format!(
            "page {}: Form XObject nesting exceeded maximum depth ({MAX_FORM_DEPTH})",
            page_index + 1
        )));
    }

    let raw_ops = content::parse_content_stream(stream_bytes)?;

    // Strip hidden OCG OFF blocks and inline `/ActualText`/`/Alt`/`/E` first.
    let props_dict = match resources.get(b"Properties").cloned() {
        Some(p) => container.deref(&p)?.as_dict().cloned(),
        None => None,
    };
    let (ops, mut modified) = if options.strip_hidden_data {
        annots_and_hidden::strip_hidden_marked_content(
            container,
            raw_ops,
            props_dict.as_ref(),
            off_ocgs,
            true,
        )?
    } else {
        (raw_ops, false)
    };

    // Fast path: if no redaction rects on this page and no hidden Form XObjects need inspection.
    if rects.is_empty() && !options.strip_hidden_data {
        return Ok((ops, modified, false));
    }

    // Resolve fonts lazily on demand (caching per resource name).
    let font_res_map: CosDict = match resources.get(b"Font").cloned() {
        Some(f) => container.deref(&f)?.as_dict().cloned().unwrap_or_default(),
        None => CosDict::new(),
    };
    let mut font_cache: HashMap<Vec<u8>, font::ResolvedFont> = HashMap::new();

    // Keep mutable copy of `/XObject` dict so cloned Form/Image XObjects get unique resource names.
    let mut xobj_dict: CosDict = match resources.get(b"XObject").cloned() {
        Some(x) => container.deref(&x)?.as_dict().cloned().unwrap_or_default(),
        None => CosDict::new(),
    };
    let mut xobj_dict_dirty = false;
    let mut replaced_xobj_names: HashSet<Vec<u8>> = HashSet::new();

    let shading_dict: CosDict = match resources.get(b"Shading").cloned() {
        Some(s) => container.deref(&s)?.as_dict().cloned().unwrap_or_default(),
        None => CosDict::new(),
    };

    let mut state = GState {
        ctm: initial_ctm,
        clip_bbox: page_box,
        font_name: Vec::new(),
        tfs: 12.0,
        tc: 0.0,
        tw: 0.0,
        tz: 100.0,
        tl: 0.0,
        ts: 0.0,
    };
    let mut gstack: Vec<GState> = Vec::new();
    let mut tm = content::Matrix::IDENTITY;
    let mut tlm = content::Matrix::IDENTITY;
    let mut path_builder = vector::PathBuilder::default();
    let mut out: Vec<content::ContentOp> = Vec::with_capacity(ops.len());

    for mut op in ops {
        // Inline image `BI ... ID ... EI` (R6).
        if let Some(ref mut inline) = op.inline_image {
            if !rects.is_empty() {
                let img_mod = image::redact_inline_image(
                    container,
                    inline,
                    page_index,
                    state.ctm,
                    rects,
                    options.custom_image_decoder.as_ref(),
                )?;
                if img_mod {
                    modified = true;
                    report.images_redacted += 1;
                }
            }
            out.push(op);
            continue;
        }

        // Path construction operators.
        if matches!(
            op.operator.as_slice(),
            b"m" | b"l" | b"c" | b"v" | b"y" | b"h" | b"re"
        ) {
            if path_builder.push_op(op.clone(), state.ctm) {
                continue;
            }
            out.push(op);
            continue;
        }

        match op.operator.as_slice() {
            b"W" | b"W*" => {
                path_builder.set_clip(&op.operator);
            }
            b"n" => {
                if path_builder.pending_clip().is_some()
                    && let Some(pb) = path_builder.page_bbox()
                    && let Some(inter) = state.clip_bbox.intersect(pb)
                {
                    state.clip_bbox = inter;
                }
                path_builder.flush_raw(op, &mut out);
            }
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                if path_builder.pending_clip().is_some()
                    && let Some(pb) = path_builder.page_bbox()
                    && let Some(inter) = state.clip_bbox.intersect(pb)
                {
                    state.clip_bbox = inter;
                }
                if rects.is_empty() {
                    path_builder.flush_raw(op, &mut out);
                } else {
                    let count = path_builder.flush_painted(op, state.ctm, rects, &mut out);
                    if count > 0 {
                        modified = true;
                        report.vectors_redacted += count;
                    }
                }
            }
            b"sh" if !op.operands.is_empty() => {
                if rects.is_empty() {
                    out.push(op);
                } else {
                    let mut sh_bbox = state.clip_bbox;
                    if let CosObj::Name(sh_name) = &op.operands[0]
                        && let Some(sh_val) = shading_dict.get(sh_name).cloned()
                        && let Ok(sh_obj) = container.deref(&sh_val)
                        && let Some(sd) = sh_obj.as_dict()
                        && let Some(arr) = sd.get_array(b"BBox")
                        && arr.len() == 4
                        && let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                            arr[0].as_f64(),
                            arr[1].as_f64(),
                            arr[2].as_f64(),
                            arr[3].as_f64(),
                        )
                    {
                        let local = content::RectF64::normalized(x0, y0, x1, y1);
                        let transformed = state.ctm.transform_rect_bbox(local);
                        sh_bbox = sh_bbox.intersect(transformed).unwrap_or(transformed);
                    }
                    let count = vector::emit_redacted_shading(
                        op,
                        sh_bbox,
                        page_box,
                        state.ctm,
                        rects,
                        &mut out,
                    );
                    if count > 0 {
                        modified = true;
                        report.vectors_redacted += count;
                    }
                }
            }
            b"q" => {
                gstack.push(state.clone());
                out.push(op);
            }
            b"Q" => {
                if let Some(prev) = gstack.pop() {
                    state = prev;
                }
                out.push(op);
            }
            b"cm" if op.operands.len() >= 6 => {
                if let Some(m) = content::Matrix::from_array(&op.operands[..6]) {
                    state.ctm = m.concat(state.ctm);
                }
                out.push(op);
            }
            b"BT" => {
                tm = content::Matrix::IDENTITY;
                tlm = content::Matrix::IDENTITY;
                out.push(op);
            }
            b"ET" => {
                out.push(op);
            }
            b"Tf" if op.operands.len() >= 2 => {
                if let CosObj::Name(n) = &op.operands[0] {
                    state.font_name = n.clone();
                }
                if let Some(sz) = op.operands[1].as_f64() {
                    state.tfs = sz;
                }
                out.push(op);
            }
            b"Tc" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    state.tc = v;
                }
                out.push(op);
            }
            b"Tw" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    state.tw = v;
                }
                out.push(op);
            }
            b"Tz" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    state.tz = v;
                }
                out.push(op);
            }
            b"TL" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    state.tl = v;
                }
                out.push(op);
            }
            b"Ts" if !op.operands.is_empty() => {
                if let Some(v) = op.operands[0].as_f64() {
                    state.ts = v;
                }
                out.push(op);
            }
            b"Td" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    tlm = content::Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
                out.push(op);
            }
            b"TD" if op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) = (op.operands[0].as_f64(), op.operands[1].as_f64()) {
                    state.tl = -ty;
                    tlm = content::Matrix::translate(tx, ty).concat(tlm);
                    tm = tlm;
                }
                out.push(op);
            }
            b"Tm" if op.operands.len() >= 6 => {
                if let Some(m) = content::Matrix::from_array(&op.operands[..6]) {
                    tm = m;
                    tlm = m;
                }
                out.push(op);
            }
            b"T*" => {
                tlm = content::Matrix::translate(0.0, -state.tl).concat(tlm);
                tm = tlm;
                out.push(op);
            }
            b"Tj" | b"'" | b"\"" | b"TJ" => {
                if rects.is_empty() {
                    // Still advance text matrices minimally if needed, emit op verbatim.
                    if op.operator.as_slice() == b"'" {
                        tlm = content::Matrix::translate(0.0, -state.tl).concat(tlm);
                        tm = tlm;
                    } else if op.operator.as_slice() == b"\"" && op.operands.len() >= 3 {
                        if let Some(v) = op.operands[0].as_f64() {
                            state.tw = v;
                        }
                        if let Some(v) = op.operands[1].as_f64() {
                            state.tc = v;
                        }
                        tlm = content::Matrix::translate(0.0, -state.tl).concat(tlm);
                        tm = tlm;
                    }
                    out.push(op);
                    continue;
                }

                // Resolve active font (fail closed per R3/R10 if missing or unsupported on a redacted page!).
                let font_key = state.font_name.clone();
                if !font_cache.contains_key(&font_key) {
                    let name_str = String::from_utf8_lossy(&font_key).into_owned();
                    let Some(font_val) = font_res_map.get(&font_key) else {
                        return Err(Error::new(format!(
                            "page {} font /{name_str}: missing from /Resources /Font",
                            page_index + 1
                        )));
                    };
                    let rf = font::resolve_font(container, &name_str, font_val)?;
                    font_cache.insert(font_key.clone(), rf);
                }
                let rf = &font_cache[&font_key];
                if let Some(reason) = rf.is_unsupported() {
                    return Err(Error::new(format!(
                        "page {} font /{}: {reason}",
                        page_index + 1,
                        rf.name
                    )));
                }

                let removed = redact_text_op(
                    &op,
                    rf,
                    &mut state,
                    &mut tm,
                    &mut tlm,
                    rects,
                    &mut out,
                )?;
                if removed > 0 {
                    modified = true;
                    report.glyphs_removed += removed;
                }
            }
            b"Do" if !op.operands.is_empty() => {
                let CosObj::Name(xname) = &op.operands[0] else {
                    out.push(op);
                    continue;
                };
                let Some(xobj_val) = xobj_dict.get(xname).cloned() else {
                    out.push(op);
                    continue;
                };
                let xobj_id = xobj_val.as_ref();
                let resolved_xobj = container.deref(&xobj_val)?;
                let CosObj::Stream {
                    dict: xdict,
                    data: xdata,
                } = resolved_xobj
                else {
                    out.push(op);
                    continue;
                };

                // Drop XObject if its `/OC` references an OFF layer (R9).
                if options.strip_hidden_data
                    && let Some(oc_val) = xdict.get(b"OC")
                    && annots_and_hidden::is_oc_obj_hidden(container, oc_val, off_ocgs)?
                {
                    replaced_xobj_names.insert(xname.clone());
                    xobj_dict_dirty = true;
                    modified = true;
                    continue;
                }

                match xdict.get_name(b"Subtype") {
                    Some(b"Form") => {
                        let form_matrix = xdict
                            .get_array(b"Matrix")
                            .and_then(content::Matrix::from_array)
                            .unwrap_or(content::Matrix::IDENTITY);
                        let child_ctm = form_matrix.concat(state.ctm);
                        let bbox_hits = match xdict.get_array(b"BBox") {
                            Some(arr) if arr.len() == 4 => {
                                if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                                    arr[0].as_f64(),
                                    arr[1].as_f64(),
                                    arr[2].as_f64(),
                                    arr[3].as_f64(),
                                ) {
                                    let fb = child_ctm.transform_rect_bbox(
                                        content::RectF64::normalized(x0, y0, x1, y1),
                                    );
                                    rects.iter().any(|r| fb.intersects(*r))
                                } else {
                                    true
                                }
                            }
                            _ => true,
                        };
                        let child_rects: &[content::RectF64] = if bbox_hits { rects } else { &[] };
                        if !child_rects.is_empty() || options.strip_hidden_data {
                            let form_stream_bytes = container.decode_stream(&xdict, &xdata)?;
                            let mut child_res = match xdict.get(b"Resources").cloned() {
                                Some(r) => container
                                    .deref(&r)?
                                    .as_dict()
                                    .cloned()
                                    .unwrap_or_else(|| resources.clone()),
                                None => resources.clone(),
                            };
                            let mut child_res_dirty = false;
                            if options.strip_hidden_data
                                && annots_and_hidden::sanitize_properties_in_resources(
                                    container,
                                    &mut child_res,
                                )?
                            {
                                child_res_dirty = true;
                            }
                            let (child_ops, child_mod, inner_res_dirty) = redact_stream_ops(
                                container,
                                &form_stream_bytes,
                                &mut child_res,
                                child_ctm,
                                page_index,
                                page_box,
                                child_rects,
                                off_ocgs,
                                options,
                                unique_counter,
                                report,
                                depth + 1,
                            )?;
                            if child_mod || child_res_dirty || inner_res_dirty {
                                // Always clone into a fresh Form XObject so shared placements stay untouched (R5)!
                                let mut new_form_dict = xdict.clone();
                                new_form_dict.remove(b"Length");
                                new_form_dict.remove(b"DecodeParms");
                                new_form_dict.remove(b"Metadata");
                                new_form_dict.remove(b"PieceInfo");
                                new_form_dict.set(
                                    b"Filter".to_vec(),
                                    CosObj::Name(b"FlateDecode".to_vec()),
                                );
                                let res_id = container.alloc_object(CosObj::Dict(child_res));
                                new_form_dict.set(b"Resources".to_vec(), CosObj::Ref(res_id));
                                let new_form_bytes = content::serialize_content_stream(&child_ops);
                                let comp =
                                    miniz_oxide::deflate::compress_to_vec_zlib(&new_form_bytes, 6);
                                let new_form_id = container.alloc_object(CosObj::Stream {
                                    dict: new_form_dict,
                                    data: StreamData::Owned {
                                        bytes: comp,
                                        encoded: true,
                                    },
                                });
                                *unique_counter += 1;
                                let fresh_name = format!("IbisRedForm{unique_counter}").into_bytes();
                                xobj_dict.set(fresh_name.clone(), CosObj::Ref(new_form_id));
                                replaced_xobj_names.insert(xname.clone());
                                xobj_dict_dirty = true;
                                modified = true;
                                if !child_rects.is_empty() {
                                    report.forms_redacted += 1;
                                }
                                out.push(content::ContentOp::new(
                                    b"Do",
                                    vec![CosObj::Name(fresh_name)],
                                ));
                                continue;
                            }
                        }
                        out.push(op);
                    }
                    Some(b"Image") => {
                        if !rects.is_empty()
                            && let Some(img_id) = xobj_id
                        {
                            let name_str = String::from_utf8_lossy(xname).into_owned();
                            if let Some(new_img_id) = image::redact_image_xobject(
                                container,
                                img_id,
                                &name_str,
                                page_index,
                                state.ctm,
                                rects,
                                options.custom_image_decoder.as_ref(),
                            )? {
                                *unique_counter += 1;
                                let fresh_name = format!("IbisRedImg{unique_counter}").into_bytes();
                                xobj_dict.set(fresh_name.clone(), CosObj::Ref(new_img_id));
                                replaced_xobj_names.insert(xname.clone());
                                xobj_dict_dirty = true;
                                modified = true;
                                report.images_redacted += 1;
                                out.push(content::ContentOp::new(
                                    b"Do",
                                    vec![CosObj::Name(fresh_name)],
                                ));
                                continue;
                            }
                        }
                        out.push(op);
                    }
                    _ => out.push(op),
                }
            }
            _ => {
                out.push(op);
            }
        }
    }

    if xobj_dict_dirty {
        // Prune replaced/dropped XObject resource names that are no longer invoked by any `Do`
        // in this stream so GC completely removes the unredacted original Form/Image objects!
        if !replaced_xobj_names.is_empty() {
            let still_used: HashSet<&[u8]> = out
                .iter()
                .filter(|op| op.operator.as_slice() == b"Do")
                .filter_map(|op| match op.operands.first() {
                    Some(CosObj::Name(n)) => Some(n.as_slice()),
                    _ => None,
                })
                .collect();
            for old_name in &replaced_xobj_names {
                if !still_used.contains(old_name.as_slice()) {
                    xobj_dict.remove(old_name);
                }
            }
        }
        let new_xobj_id = container.alloc_object(CosObj::Dict(xobj_dict));
        resources.set(b"XObject".to_vec(), CosObj::Ref(new_xobj_id));
    }

    Ok((out, modified, xobj_dict_dirty))
}

/// Redact a single text-showing operator (`Tj`, `TJ`, `'`, `"`) at glyph granularity,
/// compensating removed glyph advances with exact `TJ` numeric adjustments (<= 0.01 pt, R1/R2).
fn redact_text_op(
    op: &content::ContentOp,
    rf: &font::ResolvedFont,
    state: &mut GState,
    tm: &mut content::Matrix,
    tlm: &mut content::Matrix,
    rects: &[content::RectF64],
    out: &mut Vec<content::ContentOp>,
) -> Result<usize> {
    let op_name = op.operator.as_slice();
    if op_name == b"'" {
        *tlm = content::Matrix::translate(0.0, -state.tl).concat(*tlm);
        *tm = *tlm;
    } else if op_name == b"\"" && op.operands.len() >= 3 {
        if let Some(v) = op.operands[0].as_f64() {
            state.tw = v;
        }
        if let Some(v) = op.operands[1].as_f64() {
            state.tc = v;
        }
        *tlm = content::Matrix::translate(0.0, -state.tl).concat(*tlm);
        *tm = *tlm;
    }

    enum TjPiece<'a> {
        Str(&'a [u8], bool),
        Adj(f64),
    }

    let mut pieces: Vec<TjPiece<'_>> = Vec::new();
    match op_name {
        b"Tj" | b"'" => {
            if let Some(CosObj::Str(s)) = op.operands.first() {
                pieces.push(TjPiece::Str(s.as_bytes(), matches!(s, CosString::Hex(_))));
            }
        }
        b"\"" => {
            if let Some(CosObj::Str(s)) = op.operands.get(2) {
                pieces.push(TjPiece::Str(s.as_bytes(), matches!(s, CosString::Hex(_))));
            }
        }
        b"TJ" => {
            if let Some(CosObj::Array(arr)) = op.operands.first() {
                for el in arr {
                    match el {
                        CosObj::Str(s) => {
                            pieces.push(TjPiece::Str(s.as_bytes(), matches!(s, CosString::Hex(_))));
                        }
                        other => {
                            if let Some(adj) = other.as_f64() {
                                pieces.push(TjPiece::Adj(adj));
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    let th = state.tz / 100.0;
    let wmode = rf.writing_mode();
    let is_type0 = matches!(rf.kind, font::FontKind::Type0 { .. });

    let mut any_removed = 0usize;
    let mut tj_out: Vec<CosObj> = Vec::new();
    let mut pending_bytes: Vec<u8> = Vec::new();
    let mut pending_hex = is_type0;
    let mut pending_adj = 0.0f64;

    let flush_bytes = |tj_out: &mut Vec<CosObj>, buf: &mut Vec<u8>, hex: bool| {
        if !buf.is_empty() {
            let bytes = std::mem::take(buf);
            tj_out.push(content::cos_bytes_str(bytes, hex));
        }
    };
    let flush_adj = |tj_out: &mut Vec<CosObj>, adj: &mut f64| {
        if adj.abs() > 1e-6 {
            tj_out.push(content::cos_num(*adj));
        }
        *adj = 0.0;
    };

    for piece in pieces {
        match piece {
            TjPiece::Adj(adj) => {
                flush_bytes(&mut tj_out, &mut pending_bytes, pending_hex);
                pending_adj += adj;
                if wmode == font::WritingMode::Vertical {
                    let dy = (-adj / 1000.0) * state.tfs;
                    *tm = content::Matrix::translate(0.0, dy).concat(*tm);
                } else {
                    let dx = (-adj / 1000.0) * state.tfs * th;
                    *tm = content::Matrix::translate(dx, 0.0).concat(*tm);
                }
            }
            TjPiece::Str(raw, was_hex) => {
                let glyphs = rf.decode_glyphs(raw)?;
                for g in glyphs {
                    let gbox = verify::glyph_page_bbox(
                        rf, &g, *tm, state.ctm, state.tfs, th, state.ts, wmode,
                    );
                    let space_extra = if g.is_word_space { state.tw } else { 0.0 };
                    let hit = rects.iter().any(|r| gbox.intersects(*r));
                    if hit {
                        any_removed += 1;
                        flush_bytes(&mut tj_out, &mut pending_bytes, pending_hex);
                        if state.tfs.abs() > 1e-9 {
                            let spacing_1000 = (state.tc + space_extra) * 1000.0 / state.tfs;
                            let adv_1000 = if wmode == font::WritingMode::Vertical {
                                g.v_disp_1000
                            } else {
                                g.width_1000
                            };
                            // TJ shift = (-adj / 1000) * Tfs (* Th), so adj = -(adv_1000 + spacing_1000).
                            pending_adj += -(adv_1000 + spacing_1000);
                        }
                    } else {
                        flush_adj(&mut tj_out, &mut pending_adj);
                        if pending_bytes.is_empty() {
                            pending_hex = is_type0 || was_hex;
                        }
                        pending_bytes.extend_from_slice(&g.raw_bytes);
                    }

                    // Advance `tm` identically regardless of keep/remove.
                    if wmode == font::WritingMode::Vertical {
                        let dy = (g.v_disp_1000 / 1000.0) * state.tfs + state.tc + space_extra;
                        *tm = content::Matrix::translate(0.0, dy).concat(*tm);
                    } else {
                        let dx =
                            ((g.width_1000 / 1000.0) * state.tfs + state.tc + space_extra) * th;
                        *tm = content::Matrix::translate(dx, 0.0).concat(*tm);
                    }
                }
            }
        }
    }

    if any_removed == 0 {
        out.push(op.clone());
        return Ok(0);
    }

    flush_bytes(&mut tj_out, &mut pending_bytes, pending_hex);
    flush_adj(&mut tj_out, &mut pending_adj);

    // Emit desugared leading/spacing prefix if original op was `'` or `"`.
    if op_name == b"'" {
        out.push(content::ContentOp::new(b"T*", Vec::new()));
    } else if op_name == b"\"" && op.operands.len() >= 2 {
        out.push(content::ContentOp::new(b"Tw", vec![op.operands[0].clone()]));
        out.push(content::ContentOp::new(b"Tc", vec![op.operands[1].clone()]));
        out.push(content::ContentOp::new(b"T*", Vec::new()));
    }

    if !tj_out.is_empty() {
        out.push(content::ContentOp::new(b"TJ", vec![CosObj::Array(tj_out)]));
    }
    Ok(any_removed)
}
