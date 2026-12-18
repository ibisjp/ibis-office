// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Black redaction fill boxes and white centered reason labels with `krilla` subsetted font
//! embedding (#405 R13, R16 / D7).
//!
//! Black fill boxes are stamped before leak-0 verification; white reason labels are stamped
//! strictly *after* leak-0 verification succeeds so labels never mask or pollute leak checks.

use std::collections::HashMap;
use std::sync::Arc;

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::Point;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::text::{Font as KrillaFont, GlyphId as KrillaGlyphId, KrillaGlyph};
use skrifa::MetadataProvider as _;
use skrifa::raw::TableProvider as _;

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, CosString, ObjectId, StreamData};
use crate::redaction::content::{ContentOp, RectF64, cos_num, serialize_content_stream};
use crate::scene::collect_pages;
use crate::{Error, Result};

/// TrueType / OpenType / TTC font bytes used by `krilla` to subset-embed white reason labels (R16 / D7).
#[derive(Clone, Debug)]
pub struct LabelFont {
    pub data: Arc<Vec<u8>>,
    pub face_index: u32,
}

impl LabelFont {
    pub fn new(data: impl Into<Arc<Vec<u8>>>, face_index: u32) -> Self {
        Self {
            data: data.into(),
            face_index,
        }
    }
}

/// A reason label to stamp onto a specific page rectangle after leak verification passes.
#[derive(Clone, Debug)]
pub struct LabelStamp {
    pub page_index: usize,
    pub rect: RectF64,
    pub text: String,
}

/// Build content stream operators that paint solid opaque redaction rectangles in page user space.
pub fn build_redaction_fill_ops(rects: &[RectF64], fill_rgb: [f64; 3]) -> Vec<ContentOp> {
    // limit-ok: bounded by caller-supplied redaction rectangles in memory
    let mut ops = Vec::with_capacity(rects.len() * 4 + 3);
    if rects.is_empty() {
        return ops;
    }
    ops.push(ContentOp::new(b"q", Vec::new()));
    ops.push(ContentOp::new(
        b"rg",
        vec![
            cos_num(fill_rgb[0].clamp(0.0, 1.0)),
            cos_num(fill_rgb[1].clamp(0.0, 1.0)),
            cos_num(fill_rgb[2].clamp(0.0, 1.0)),
        ],
    ));
    for r in rects {
        if r.is_empty() {
            continue;
        }
        ops.push(ContentOp::new(
            b"re",
            vec![
                cos_num(r.x0),
                cos_num(r.y0),
                cos_num(r.width()),
                cos_num(r.height()),
            ],
        ));
        ops.push(ContentOp::new(b"f", Vec::new()));
    }
    ops.push(ContentOp::new(b"Q", Vec::new()));
    ops
}

/// Stamp white reason labels onto an already-verified PDF container (after `verify_no_leaks` passes).
///
/// Uses `krilla` to produce a subset-embedded font Form XObject when `font` is provided,
/// automatically shrinking and centering the label so every glyph box fits strictly inside `rect`.
pub fn stamp_reason_labels(
    container: &mut PdfContainer,
    stamps: &[LabelStamp],
    font: Option<&LabelFont>,
    forbidden_phrases: &[String],
) -> Result<()> {
    let active: Vec<&LabelStamp> = stamps
        .iter()
        .filter(|s| !s.text.trim().is_empty() && !s.rect.is_empty())
        .collect();
    if active.is_empty() {
        return Ok(());
    }

    // R16 safety guard: ensure no reason label leaks any forbidden phrase.
    for s in &active {
        for phrase in forbidden_phrases {
            if !phrase.is_empty() && s.text.contains(phrase.as_str()) {
                return Err(Error::new(format!(
                    "page {}: reason label must not contain a redacted phrase",
                    s.page_index + 1
                )));
            }
        }
    }

    let pages = collect_pages(container)?;

    // Group stamps by page index.
    let mut by_page: HashMap<usize, Vec<&LabelStamp>> = HashMap::new();
    for s in active {
        by_page.entry(s.page_index).or_default().push(s);
    }

    let mut label_counter = 0usize;
    for (page_idx, page_stamps) in by_page {
        let Some(page_info) = pages.get(page_idx) else {
            continue;
        };
        let page_obj = container.resolve(page_info.object_id)?;
        let Some(mut page_dict) = page_obj.as_dict().cloned() else {
            continue;
        };

        // Clone page `/Resources` so we do not mutate a shared resource dictionary across pages.
        let mut resources = match page_dict.get(b"Resources").cloned() {
            Some(r) => container.deref(&r)?.as_dict().cloned().unwrap_or_default(),
            None => CosDict::new(),
        };
        let mut xobjects = match resources.get(b"XObject").cloned() {
            Some(x) => container.deref(&x)?.as_dict().cloned().unwrap_or_default(),
            None => CosDict::new(),
        };
        let mut fonts_dict = match resources.get(b"Font").cloned() {
            Some(f) => container.deref(&f)?.as_dict().cloned().unwrap_or_default(),
            None => CosDict::new(),
        };

        let mut overlay_ops: Vec<ContentOp> = Vec::new();
        let mut used_xobj = false;
        let mut used_fallback_font = false;

        for stamp in page_stamps {
            label_counter += 1;
            if let Some(label_font) = font {
                let form_id =
                    build_krilla_label_form_xobject(container, stamp.rect, &stamp.text, label_font)?;
                let res_name = format!("IbisRedLbl{label_counter}").into_bytes();
                xobjects.set(res_name.clone(), CosObj::Ref(form_id));
                used_xobj = true;

                overlay_ops.push(ContentOp::new(b"q", Vec::new()));
                overlay_ops.push(ContentOp::new(
                    b"cm",
                    vec![
                        cos_num(1.0),
                        cos_num(0.0),
                        cos_num(0.0),
                        cos_num(1.0),
                        cos_num(stamp.rect.x0),
                        cos_num(stamp.rect.y0),
                    ],
                ));
                overlay_ops.push(ContentOp::new(b"Do", vec![CosObj::Name(res_name)]));
                overlay_ops.push(ContentOp::new(b"Q", Vec::new()));
            } else {
                if !stamp.text.is_ascii() {
                    return Err(Error::new(format!(
                        "page {}: non-ASCII reason label requires a LabelFont for subset embedding",
                        page_idx + 1
                    )));
                }
                let font_name = b"IbisRedLblHelv".to_vec();
                if !used_fallback_font {
                    let mut helv = CosDict::new();
                    helv.set(b"Type".to_vec(), CosObj::Name(b"Font".to_vec()));
                    helv.set(b"Subtype".to_vec(), CosObj::Name(b"Type1".to_vec()));
                    helv.set(b"BaseFont".to_vec(), CosObj::Name(b"Helvetica".to_vec()));
                    helv.set(
                        b"Encoding".to_vec(),
                        CosObj::Name(b"WinAnsiEncoding".to_vec()),
                    );
                    let helv_id = container.alloc_object(CosObj::Dict(helv));
                    fonts_dict.set(font_name.clone(), CosObj::Ref(helv_id));
                    used_fallback_font = true;
                }
                emit_ascii_fallback_label(stamp.rect, &stamp.text, &font_name, &mut overlay_ops);
            }
        }

        if used_xobj {
            let xobj_id = container.alloc_object(CosObj::Dict(xobjects));
            resources.set(b"XObject".to_vec(), CosObj::Ref(xobj_id));
        }
        if used_fallback_font {
            let font_id = container.alloc_object(CosObj::Dict(fonts_dict));
            resources.set(b"Font".to_vec(), CosObj::Ref(font_id));
        }
        let res_id = container.alloc_object(CosObj::Dict(resources));
        page_dict.set(b"Resources".to_vec(), CosObj::Ref(res_id));

        // Append overlay content stream cleanly after existing page contents.
        let overlay_bytes = serialize_content_stream(&overlay_ops);
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&overlay_bytes, 6);
        let mut stm_dict = CosDict::new();
        stm_dict.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
        let overlay_stm_id = container.alloc_object(CosObj::Stream {
            dict: stm_dict,
            data: StreamData::Owned {
                bytes: compressed,
                encoded: true,
            },
        });

        let new_contents = match page_dict.get(b"Contents").cloned() {
            None => CosObj::Ref(overlay_stm_id),
            Some(CosObj::Ref(existing_id)) => {
                // Check if existing_id points to an array or a single stream.
                match container.resolve(existing_id)? {
                    CosObj::Array(mut arr) => {
                        arr.push(CosObj::Ref(overlay_stm_id));
                        CosObj::Array(arr)
                    }
                    _ => CosObj::Array(vec![
                        CosObj::Ref(existing_id),
                        CosObj::Ref(overlay_stm_id),
                    ]),
                }
            }
            Some(CosObj::Array(mut arr)) => {
                arr.push(CosObj::Ref(overlay_stm_id));
                CosObj::Array(arr)
            }
            Some(other) => CosObj::Array(vec![other, CosObj::Ref(overlay_stm_id)]),
        };
        page_dict.set(b"Contents".to_vec(), new_contents);
        container.set_object(page_info.object_id, CosObj::Dict(page_dict));
    }

    Ok(())
}

/// Render a centered white reason label inside `[0, w] x [0, h]` using `krilla` (subset-embedded font)
/// and import the resulting page as a Form XObject into `target`.
fn build_krilla_label_form_xobject(
    target: &mut PdfContainer,
    rect: RectF64,
    text: &str,
    label_font: &LabelFont,
) -> Result<ObjectId> {
    let rect_w = rect.width().max(1.0);
    let rect_h = rect.height().max(1.0);

    let font_ref = skrifa::FontRef::from_index(&label_font.data, label_font.face_index)
        .map_err(|e| Error::new(format!("label font parse failed: {e}")))?;
    let upem = f64::from(
        font_ref
            .head()
            .map_err(|e| Error::new(format!("label font missing head table: {e}")))?
            .units_per_em(),
    )
    .max(1.0);
    let (ascent_em, descent_em) = match font_ref.hhea() {
        Ok(hhea) => {
            let asc = (f64::from(hhea.ascender().to_i16()) / upem).max(0.5);
            let desc = (f64::from(-hhea.descender().to_i16()) / upem).max(0.1);
            (asc, desc)
        }
        Err(_) => (0.85, 0.2),
    };
    let line_height_em = (ascent_em + descent_em).max(1.0);

    let charmap = font_ref.charmap();
    let hmtx = font_ref.hmtx().ok();

    // limit-ok: bounded by caller-supplied reason label text in memory
    let mut glyphs: Vec<KrillaGlyph> = Vec::with_capacity(text.chars().count());
    let mut total_width_em = 0.0f64;
    for (byte_idx, ch) in text.char_indices() {
        let gid = charmap.map(ch).ok_or_else(|| {
            Error::new(format!(
                "label font lacks glyph for U+{:04X}",
                u32::from(ch)
            ))
        })?;
        let adv_units = hmtx
            .as_ref()
            .and_then(|m| m.advance(gid))
            .map(f64::from)
            .unwrap_or(upem);
        let adv_em = (adv_units / upem).max(0.0);
        total_width_em += adv_em;
        glyphs.push(KrillaGlyph::new(
            KrillaGlyphId::new(gid.to_u32()),
            adv_em as f32,
            0.0,
            0.0,
            0.0,
            byte_idx..(byte_idx + ch.len_utf8()),
            None,
        ));
    }

    // Fit strictly inside `rect` with symmetric margins so no glyph box extends past `rect`.
    let pad_x = (rect_w * 0.08).clamp(0.4, 3.0);
    let pad_y = (rect_h * 0.12).clamp(0.4, 2.5);
    let avail_w = (rect_w - 2.0 * pad_x).max(rect_w * 0.6);
    let avail_h = (rect_h - 2.0 * pad_y).max(rect_h * 0.6);
    let size_w = if total_width_em > 0.0 {
        avail_w / total_width_em
    } else {
        avail_h
    };
    let size_h = avail_h / line_height_em;
    let font_size = size_w.min(size_h).min(12.0).max(0.5);

    let drawn_w = total_width_em * font_size;
    let drawn_h = line_height_em * font_size;
    let x_start = ((rect_w - drawn_w) * 0.5).max(0.0);
    // In krilla's top-down coordinates, baseline is `top_margin + ascent`.
    let baseline_y = ((rect_h - drawn_h) * 0.5 + ascent_em * font_size).clamp(0.0, rect_h);

    let krilla_font = KrillaFont::new(label_font.data.clone().into(), label_font.face_index)
        .ok_or_else(|| Error::new("krilla failed to load label font"))?;
    let mut doc = Document::new();
    let settings = PageSettings::from_wh(rect_w as f32, rect_h as f32)
        .ok_or_else(|| Error::new("invalid label rectangle dimensions"))?;
    let mut page = doc.start_page_with(settings);
    let mut surface = page.surface();
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(255, 255, 255).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    surface.draw_glyphs(
        Point::from_xy(x_start as f32, baseline_y as f32),
        &glyphs,
        krilla_font,
        text,
        font_size as f32,
        false,
    );
    surface.finish();
    page.finish();
    let mini_pdf = doc
        .finish()
        .map_err(|e| Error::new(format!("krilla label serialization failed: {e:?}")))?;

    import_first_page_as_form_xobject(&mini_pdf, rect_w, rect_h, target)
}

/// Extract page 0 from a `krilla`-generated mini-PDF and import its `/Contents` and `/Resources`
/// subgraph into `target` as a Form XObject (`/BBox [0 0 w h]`).
fn import_first_page_as_form_xobject(
    mini_pdf: &[u8],
    rect_w: f64,
    rect_h: f64,
    target: &mut PdfContainer,
) -> Result<ObjectId> {
    let mut src = PdfContainer::from_bytes(mini_pdf.to_vec())?;
    let src_pages = collect_pages(&mut src)?;
    let src_page = src_pages
        .first()
        .ok_or_else(|| Error::new("krilla label PDF has no page"))?;
    let page_obj = src.resolve(src_page.object_id)?;
    let page_dict = page_obj
        .as_dict()
        .ok_or_else(|| Error::new("krilla label page is not a dict"))?;

    // Collect decoded content stream bytes from krilla's page 0.
    let mut content_bytes = Vec::new();
    if let Some(contents_val) = page_dict.get(b"Contents").cloned() {
        let resolved = src.deref(&contents_val)?;
        match resolved {
            CosObj::Stream { dict, data } => {
                content_bytes = src.decode_stream(&dict, &data)?;
            }
            CosObj::Array(arr) => {
                for item in arr {
                    if let CosObj::Stream { dict, data } = src.deref(&item)? {
                        if !content_bytes.is_empty() {
                            content_bytes.push(b'\n');
                        }
                        content_bytes.extend_from_slice(&src.decode_stream(&dict, &data)?);
                    }
                }
            }
            _ => {}
        }
    }

    // Clone `/Resources` and all transitively referenced indirect objects into `target`.
    let mut id_map: HashMap<ObjectId, ObjectId> = HashMap::new();
    let imported_resources = match page_dict.get(b"Resources").cloned() {
        Some(res_obj) => import_cos_object(&mut src, &res_obj, target, &mut id_map, 0)?,
        None => CosObj::Dict(CosDict::new()),
    };

    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&content_bytes, 6);
    let mut form_dict = CosDict::new();
    form_dict.set(b"Type".to_vec(), CosObj::Name(b"XObject".to_vec()));
    form_dict.set(b"Subtype".to_vec(), CosObj::Name(b"Form".to_vec()));
    form_dict.set(
        b"BBox".to_vec(),
        CosObj::Array(vec![
            cos_num(0.0),
            cos_num(0.0),
            cos_num(rect_w),
            cos_num(rect_h),
        ]),
    );
    form_dict.set(b"Resources".to_vec(), imported_resources);
    form_dict.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));

    Ok(target.alloc_object(CosObj::Stream {
        dict: form_dict,
        data: StreamData::Owned {
            bytes: compressed,
            encoded: true,
        },
    }))
}

const MAX_IMPORT_DEPTH: usize = 32;

fn import_cos_object(
    src: &mut PdfContainer,
    obj: &CosObj,
    dst: &mut PdfContainer,
    id_map: &mut HashMap<ObjectId, ObjectId>,
    depth: usize,
) -> Result<CosObj> {
    if depth > MAX_IMPORT_DEPTH {
        return Err(Error::new("object import exceeded maximum depth"));
    }
    match obj {
        CosObj::Ref(old_id) => {
            if let Some(&mapped) = id_map.get(old_id) {
                return Ok(CosObj::Ref(mapped));
            }
            // Reserve target ID first to handle any cycles cleanly.
            let placeholder_id = dst.alloc_object(CosObj::Null);
            id_map.insert(*old_id, placeholder_id);
            let resolved = src.resolve(*old_id)?;
            let cloned = import_cos_object(src, &resolved, dst, id_map, depth + 1)?;
            dst.set_object(placeholder_id, cloned);
            Ok(CosObj::Ref(placeholder_id))
        }
        CosObj::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(import_cos_object(src, item, dst, id_map, depth + 1)?);
            }
            Ok(CosObj::Array(out))
        }
        CosObj::Dict(d) => {
            let mut out = CosDict::new();
            for (k, v) in d.entries() {
                out.set(k.clone(), import_cos_object(src, v, dst, id_map, depth + 1)?);
            }
            Ok(CosObj::Dict(out))
        }
        CosObj::Stream { dict, data } => {
            let mut new_dict = CosDict::new();
            for (k, v) in dict.entries() {
                if k.as_slice() == b"Length" {
                    continue;
                }
                new_dict.set(k.clone(), import_cos_object(src, v, dst, id_map, depth + 1)?);
            }
            let raw_bytes = match data {
                StreamData::RawSlice { range, encoded } => (
                    src.raw_bytes()
                        .get(range.clone())
                        .ok_or_else(|| Error::new("label stream slice out of bounds"))?
                        .to_vec(),
                    *encoded,
                ),
                StreamData::Owned { bytes, encoded } => (bytes.clone(), *encoded),
            };
            Ok(CosObj::Stream {
                dict: new_dict,
                data: StreamData::Owned {
                    bytes: raw_bytes.0,
                    encoded: raw_bytes.1,
                },
            })
        }
        other => Ok(other.clone()),
    }
}

fn emit_ascii_fallback_label(
    rect: RectF64,
    text: &str,
    font_name: &[u8],
    out: &mut Vec<ContentOp>,
) {
    let rect_w = rect.width().max(1.0);
    let rect_h = rect.height().max(1.0);
    let est_width_em = (text.len() as f64) * 0.6;
    let avail_w = (rect_w * 0.84).max(1.0);
    let avail_h = (rect_h * 0.76).max(1.0);
    let font_size = (avail_w / est_width_em.max(0.5))
        .min(avail_h)
        .min(12.0)
        .max(0.5);
    let drawn_w = est_width_em * font_size;
    let x = rect.x0 + ((rect_w - drawn_w) * 0.5).max(0.0);
    let y = rect.y0 + ((rect_h - font_size * 0.72) * 0.5).max(0.0);

    out.push(ContentOp::new(b"q", Vec::new()));
    out.push(ContentOp::new(
        b"rg",
        vec![cos_num(1.0), cos_num(1.0), cos_num(1.0)],
    ));
    out.push(ContentOp::new(b"BT", Vec::new()));
    out.push(ContentOp::new(
        b"Tf",
        vec![CosObj::Name(font_name.to_vec()), cos_num(font_size)],
    ));
    out.push(ContentOp::new(
        b"Tm",
        vec![
            cos_num(1.0),
            cos_num(0.0),
            cos_num(0.0),
            cos_num(1.0),
            cos_num(x),
            cos_num(y),
        ],
    ));
    out.push(ContentOp::new(
        b"Tj",
        vec![CosObj::Str(CosString::Literal(text.as_bytes().to_vec()))],
    ));
    out.push(ContentOp::new(b"ET", Vec::new()));
    out.push(ContentOp::new(b"Q", Vec::new()));
}
