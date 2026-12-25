// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Embedded image XObject and inline image (`BI ... ID ... EI`) pixel-level redaction (#405 R6).
//!
//! Supports Raw, Flate (+ PNG/TIFF predictors), LZW, ASCIIHex, ASCII85, RunLength,
//! DCT (JPEG), JPX (JPEG 2000), CCITTFax, JBIG2, Indexed, CMYK/RGB/Gray, rotated CTM,
//! `/SMask` soft masks, and optional caller-supplied image decoder callbacks.
//! Any unsupported image format or color space intersecting a redaction box fails closed (R10).

use std::sync::Arc;

use hayro_syntax::object::stream::{ImageColorSpace, ImageDecodeParams};
use hayro_syntax::object::{ObjectIdentifier, Stream as HayroStream};
use hayro_syntax::Pdf as HayroPdf;

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, ObjectId, StreamData, write_cos};
use crate::redaction::content::{InlineImage, Matrix, RectF64};
use crate::{Error, Result};

/// Per-side image dimension limit matching `ibis-ooxml::image_limit::MAX_SIDE` (#350 / #369).
const MAX_IMAGE_SIDE: u32 = 16384;

/// Enforce the workspace per-side image size limit before decoding any raster image.
/// K0298: stays: a redaction paints over the picture's own pixels and writes them back at its own size, so the picture is made whole; one over the limit is not shrunk here.
fn check_image_limit(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(Error::new(format!(
            "image dimensions {width}x{height} exceed image_limit ({MAX_IMAGE_SIDE})"
        )));
    }
    Ok(())
}

/// Decoded image pixels returned by an optional custom [`ImageDecoderFn`].
#[derive(Clone, Debug)]
pub struct DecodedRaster {
    pub width: u32,
    pub height: u32,
    pub color_space: RasterColorSpace,
    /// Interleaved 8-bit-per-component pixels (`width * height * color_space.components()`).
    pub pixels: Vec<u8>,
}

/// Optional callback allowing callers to decode custom or exotic compressed image streams.
pub type ImageDecoderFn =
    Arc<dyn Fn(&CosDict, &[u8]) -> Result<Option<DecodedRaster>> + Send + Sync>;

/// Canonical 8-bit raster color space after decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterColorSpace {
    Gray,
    Rgb,
    Cmyk,
    /// 1-bit `/ImageMask true` stencil (expanded to 1 byte per pixel: 0 or 255).
    ImageMask,
}

impl RasterColorSpace {
    pub fn components(self) -> usize {
        match self {
            Self::Gray | Self::ImageMask => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
        }
    }

    pub fn pdf_name(self) -> &'static [u8] {
        match self {
            Self::Gray | Self::ImageMask => b"DeviceGray",
            Self::Rgb => b"DeviceRGB",
            Self::Cmyk => b"DeviceCMYK",
        }
    }
}

/// Resolved color-space descriptor for a PDF image dictionary.
#[derive(Clone, Debug)]
enum PdfColorSpace {
    Direct(RasterColorSpace),
    Indexed {
        base: RasterColorSpace,
        hival: u8,
        lookup: Vec<u8>,
    },
    /// JPXDecode streams may omit `/ColorSpace` and carry it inside the codestream.
    FromJpx,
}

/// Redact an Image XObject referenced by `image_id` at placement `ctm` if it intersects `rects`.
///
/// Returns `Ok(Some(new_image_id))` when pixels were modified (always cloned into a new indirect
/// object so shared placements outside the redaction rectangles remain untouched), or `Ok(None)`
/// when the image placement is disjoint from all `rects`.
pub fn redact_image_xobject(
    container: &mut PdfContainer,
    image_id: ObjectId,
    image_name: &str,
    page_index: usize,
    ctm: Matrix,
    rects: &[RectF64],
    custom_decoder: Option<&ImageDecoderFn>,
) -> Result<Option<ObjectId>> {
    let unit = RectF64 {
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 1.0,
    };
    let img_bbox = ctm.transform_rect_bbox(unit);
    if !rects.iter().any(|r| img_bbox.intersects(*r)) {
        return Ok(None);
    }

    let obj = container.resolve(image_id)?;
    let CosObj::Stream { dict, data } = obj else {
        return Err(Error::new(format!(
            "page {} image /{}: object is not a stream",
            page_index + 1,
            image_name
        )));
    };

    let (mut new_dict, new_encoded_bytes, changed) = redact_image_stream(
        container,
        &dict,
        &data,
        image_name,
        page_index,
        ctm,
        rects,
        custom_decoder,
        false,
    )?;

    // Also redact `/SMask` (soft mask) if present so alpha silhouettes cannot leak original shapes (R6).
    let mut smask_changed = false;
    if let Some(smask_ref) = dict.get(b"SMask").cloned() {
        let smask_resolved = container.deref(&smask_ref)?;
        let CosObj::Stream {
            dict: sm_dict,
            data: sm_data,
        } = smask_resolved
        else {
            return Err(Error::new(format!(
                "page {} image /{}: /SMask is not a stream",
                page_index + 1,
                image_name
            )));
        };
        let (new_sm_dict, new_sm_bytes, sm_mod) = redact_image_stream(
            container,
            &sm_dict,
            &sm_data,
            &format!("{image_name}/SMask"),
            page_index,
            ctm,
            rects,
            custom_decoder,
            true,
        )?;
        if sm_mod || changed {
            let sm_id = container.alloc_object(CosObj::Stream {
                dict: new_sm_dict,
                data: StreamData::Owned {
                    bytes: new_sm_bytes,
                    encoded: true,
                },
            });
            new_dict.set(b"SMask".to_vec(), CosObj::Ref(sm_id));
            smask_changed = true;
        }
    }

    // If an explicit image `/Mask` stream is present, redact it as a 1-bit mask too.
    if let Some(mask_val) = dict.get(b"Mask").cloned() {
        let mask_resolved = container.deref(&mask_val)?;
        if let CosObj::Stream {
            dict: m_dict,
            data: m_data,
        } = mask_resolved
        {
            let (new_m_dict, new_m_bytes, m_mod) = redact_image_stream(
                container,
                &m_dict,
                &m_data,
                &format!("{image_name}/Mask"),
                page_index,
                ctm,
                rects,
                custom_decoder,
                false,
            )?;
            if m_mod || changed {
                let m_id = container.alloc_object(CosObj::Stream {
                    dict: new_m_dict,
                    data: StreamData::Owned {
                        bytes: new_m_bytes,
                        encoded: true,
                    },
                });
                new_dict.set(b"Mask".to_vec(), CosObj::Ref(m_id));
            }
        }
    }

    if !changed && !smask_changed {
        return Ok(None);
    }

    let new_id = container.alloc_object(CosObj::Stream {
        dict: new_dict,
        data: StreamData::Owned {
            bytes: new_encoded_bytes,
            encoded: true,
        },
    });
    Ok(Some(new_id))
}

/// Redact an inline image (`BI ... ID ... EI`) in-place if it intersects `rects`.
pub fn redact_inline_image(
    container: &mut PdfContainer,
    inline: &mut InlineImage,
    page_index: usize,
    ctm: Matrix,
    rects: &[RectF64],
    custom_decoder: Option<&ImageDecoderFn>,
) -> Result<bool> {
    let unit = RectF64 {
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 1.0,
    };
    if !rects.iter().any(|r| ctm.transform_rect_bbox(unit).intersects(*r)) {
        return Ok(false);
    }

    let full_dict = expand_inline_dict(&inline.dict);
    let data = StreamData::Owned {
        bytes: inline.data.clone(),
        encoded: true,
    };
    let (new_dict, new_encoded, changed) = redact_image_stream(
        container,
        &full_dict,
        &data,
        "InlineImage",
        page_index,
        ctm,
        rects,
        custom_decoder,
        false,
    )?;
    if !changed {
        return Ok(false);
    }

    // Write clean abbreviated inline image dictionary with FlateDecode.
    let mut out_dict = CosDict::new();
    if let Some(v) = new_dict.get(b"Width") {
        out_dict.set(b"W".to_vec(), v.clone());
    }
    if let Some(v) = new_dict.get(b"Height") {
        out_dict.set(b"H".to_vec(), v.clone());
    }
    if let Some(v) = new_dict.get(b"BitsPerComponent") {
        out_dict.set(b"BPC".to_vec(), v.clone());
    }
    if let Some(v) = new_dict.get(b"ImageMask") {
        out_dict.set(b"IM".to_vec(), v.clone());
    } else if let Some(CosObj::Name(cs)) = new_dict.get(b"ColorSpace") {
        let short_cs = match cs.as_slice() {
            b"DeviceGray" => b"G".as_slice(),
            b"DeviceRGB" => b"RGB".as_slice(),
            b"DeviceCMYK" => b"CMYK".as_slice(),
            other => other,
        };
        out_dict.set(b"CS".to_vec(), CosObj::Name(short_cs.to_vec()));
    }
    if let Some(v) = new_dict.get(b"Decode") {
        out_dict.set(b"D".to_vec(), v.clone());
    }
    out_dict.set(b"F".to_vec(), CosObj::Name(b"Fl".to_vec()));

    inline.dict = out_dict;
    inline.data = new_encoded;
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
fn redact_image_stream(
    container: &mut PdfContainer,
    dict: &CosDict,
    data: &StreamData,
    image_name: &str,
    page_index: usize,
    ctm: Matrix,
    rects: &[RectF64],
    custom_decoder: Option<&ImageDecoderFn>,
    is_smask: bool,
) -> Result<(CosDict, Vec<u8>, bool)> {
    let width = dict
        .get_int(b"Width")
        .filter(|&v| v > 0)
        .ok_or_else(|| {
            Error::new(format!(
                "page {} image /{}: missing or invalid /Width",
                page_index + 1,
                image_name
            ))
        })? as u32;
    let height = dict
        .get_int(b"Height")
        .filter(|&v| v > 0)
        .ok_or_else(|| {
            Error::new(format!(
                "page {} image /{}: missing or invalid /Height",
                page_index + 1,
                image_name
            ))
        })? as u32;
    check_image_limit(width, height)?;

    let is_image_mask = matches!(dict.get(b"ImageMask"), Some(CosObj::Bool(true)));
    let bpc = dict
        .get_int(b"BitsPerComponent")
        .unwrap_or(if is_image_mask { 1 } else { 8 });
    let filters = extract_filter_names(dict)?;
    let has_jpx = filters.iter().any(|f| f.as_slice() == b"JPXDecode");

    let pdf_cs = if is_image_mask {
        PdfColorSpace::Direct(RasterColorSpace::ImageMask)
    } else if is_smask {
        PdfColorSpace::Direct(RasterColorSpace::Gray)
    } else {
        resolve_color_space(container, dict, has_jpx, page_index, image_name)?
    };

    // Decode raw image stream into canonical 8-bit interleaved pixels.
    let (mut pixels, final_cs, final_w, final_h) = decode_image_to_u8(
        container,
        dict,
        data,
        width,
        height,
        bpc,
        &filters,
        &pdf_cs,
        custom_decoder,
        page_index,
        image_name,
    )?;

    let comps = final_cs.components();
    let expected_len = (final_w as usize)
        .checked_mul(final_h as usize)
        .and_then(|n| n.checked_mul(comps))
        .ok_or_else(|| Error::new("image buffer size overflow"))?;
    if pixels.len() < expected_len {
        return Err(Error::new(format!(
            "page {} image /{}: decoded pixel buffer shorter than expected ({} < {})",
            page_index + 1,
            image_name,
            pixels.len(),
            expected_len
        )));
    }
    pixels.truncate(expected_len);

    // Determine the exact pixel bytes representing solid black (or transparent for ImageMask / opaque for SMask)
    // taking into account any `/Decode` array on the original image!
    let decode_arr = read_decode_array(dict);
    let fill_bytes = redacted_pixel_bytes(final_cs, is_smask, decode_arr.as_deref());

    let any_pixel_modified = paint_intersecting_pixels(
        &mut pixels,
        final_w,
        final_h,
        comps,
        ctm,
        rects,
        &fill_bytes,
    );

    if !any_pixel_modified {
        // Check if any pixel actually overlapped (for rotated rects whose AABB touched but rotated quad missed).
        return Ok((dict.clone(), Vec::new(), false));
    }

    // Recompress into clean FlateDecode so ZERO original compressed bytes survive anywhere.
    let mut new_dict = CosDict::new();
    new_dict.set(b"Type".to_vec(), CosObj::Name(b"XObject".to_vec()));
    new_dict.set(b"Subtype".to_vec(), CosObj::Name(b"Image".to_vec()));
    new_dict.set(b"Width".to_vec(), CosObj::Int(i64::from(final_w)));
    new_dict.set(b"Height".to_vec(), CosObj::Int(i64::from(final_h)));

    let encoded_payload = if final_cs == RasterColorSpace::ImageMask {
        new_dict.set(b"ImageMask".to_vec(), CosObj::Bool(true));
        new_dict.set(b"BitsPerComponent".to_vec(), CosObj::Int(1));
        if let Some(d) = dict.get(b"Decode") {
            new_dict.set(b"Decode".to_vec(), d.clone());
        }
        let packed = pack_1bit(&pixels, final_w as usize, final_h as usize);
        miniz_oxide::deflate::compress_to_vec_zlib(&packed, 6)
    } else {
        new_dict.set(
            b"ColorSpace".to_vec(),
            CosObj::Name(final_cs.pdf_name().to_vec()),
        );
        new_dict.set(b"BitsPerComponent".to_vec(), CosObj::Int(8));
        // Preserve `/Decode` only if we kept the direct color space and original decode matched its component count.
        if !matches!(pdf_cs, PdfColorSpace::Indexed { .. })
            && let Some(d) = dict.get(b"Decode")
            && decode_arr.as_ref().is_some_and(|v| v.len() == comps * 2)
        {
            new_dict.set(b"Decode".to_vec(), d.clone());
        }
        miniz_oxide::deflate::compress_to_vec_zlib(&pixels, 6)
    };
    if let Some(interp) = dict.get(b"Interpolate") {
        new_dict.set(b"Interpolate".to_vec(), interp.clone());
    }
    new_dict.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));

    Ok((new_dict, encoded_payload, true))
}

#[allow(clippy::too_many_arguments)]
fn decode_image_to_u8(
    container: &mut PdfContainer,
    dict: &CosDict,
    data: &StreamData,
    width: u32,
    height: u32,
    bpc: i64,
    filters: &[Vec<u8>],
    pdf_cs: &PdfColorSpace,
    custom_decoder: Option<&ImageDecoderFn>,
    page_index: usize,
    image_name: &str,
) -> Result<(Vec<u8>, RasterColorSpace, u32, u32)> {
    // 1. Try optional custom decoder callback first when present.
    if let Some(decoder_fn) = custom_decoder {
        let raw_bytes = stream_raw_slice(container, data)?;
        if let Some(decoded) = decoder_fn(dict, raw_bytes)? {
            check_image_limit(decoded.width, decoded.height)?;
            return Ok((
                decoded.pixels,
                decoded.color_space,
                decoded.width,
                decoded.height,
            ));
        }
    }

    // 2. Determine whether all filters are general-purpose lossless PDF filters or include image codecs.
    let uses_image_codec = filters.iter().any(|f| {
        matches!(
            f.as_slice(),
            b"DCTDecode"
                | b"DCT"
                | b"JPXDecode"
                | b"CCITTFaxDecode"
                | b"CCF"
                | b"JBIG2Decode"
        )
    });
    let has_unsupported_filter = filters.iter().any(|f| {
        !matches!(
            f.as_slice(),
            b"FlateDecode"
                | b"Fl"
                | b"LZWDecode"
                | b"LZW"
                | b"ASCIIHexDecode"
                | b"AHx"
                | b"ASCII85Decode"
                | b"A85"
                | b"RunLengthDecode"
                | b"RL"
                | b"DCTDecode"
                | b"DCT"
                | b"JPXDecode"
                | b"CCITTFaxDecode"
                | b"CCF"
                | b"JBIG2Decode"
        )
    });
    if has_unsupported_filter {
        let names: Vec<String> = filters
            .iter()
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .collect();
        return Err(Error::new(format!(
            "page {} image /{}: unsupported image filter(s) [{}]",
            page_index + 1,
            image_name,
            names.join(", ")
        )));
    }

    if !uses_image_codec {
        let raw = container.decode_stream(dict, data).map_err(|e| {
            Error::new(format!(
                "page {} image /{}: stream decode failed: {e}",
                page_index + 1,
                image_name
            ))
        })?;
        return unpack_samples_to_u8(&raw, width, height, bpc, pdf_cs, page_index, image_name)
            .map(|(px, cs)| (px, cs, width, height));
    }

    // 3. Image codec path (DCT / JPX / CCITTFax / JBIG2, including chained filters):
    // Build a minimal self-contained PDF containing this stream (and `/JBIG2Globals` if any)
    // and decode via `hayro_syntax::object::Stream::decoded_image`.
    decode_via_hayro_syntax(
        container,
        dict,
        data,
        width,
        height,
        bpc,
        pdf_cs,
        page_index,
        image_name,
    )
}

#[allow(clippy::too_many_arguments)]
fn decode_via_hayro_syntax(
    container: &mut PdfContainer,
    dict: &CosDict,
    data: &StreamData,
    width: u32,
    height: u32,
    bpc: i64,
    pdf_cs: &PdfColorSpace,
    page_index: usize,
    image_name: &str,
) -> Result<(Vec<u8>, RasterColorSpace, u32, u32)> {
    let raw_bytes = stream_raw_slice(container, data)?.to_vec();

    // Clone stream dict, resolving any indirect `/DecodeParms` (and `/JBIG2Globals` stream inside it).
    let mut clean_dict = CosDict::new();
    for key in [
        b"Width".as_slice(),
        b"Height",
        b"BitsPerComponent",
        b"ImageMask",
        b"Filter",
        b"ColorTransform",
    ] {
        if let Some(v) = dict.get(key) {
            let resolved = container.deref(v)?;
            clean_dict.set(key.to_vec(), resolved);
        }
    }

    let mut extra_objects: Vec<(u32, CosObj)> = Vec::new();
    let mut next_extra_num = 4u32;

    if let Some(dp_val) = dict.get(b"DecodeParms") {
        let dp_resolved = inline_decode_parms(container, dp_val, &mut extra_objects, &mut next_extra_num, 0)?;
        clean_dict.set(b"DecodeParms".to_vec(), dp_resolved);
    }
    clean_dict.set(b"Length".to_vec(), CosObj::Int(raw_bytes.len() as i64));

    let img_obj = CosObj::Stream {
        dict: clean_dict,
        data: StreamData::Owned {
            bytes: raw_bytes,
            encoded: true,
        },
    };
    let mini_pdf = build_mini_stream_pdf(img_obj, &extra_objects, container.raw_bytes());
    let hayro_pdf = HayroPdf::new(Arc::new(mini_pdf)).map_err(|e| {
        Error::new(format!(
            "page {} image /{}: codec container parse failed: {e:?}",
            page_index + 1,
            image_name
        ))
    })?;
    let stream = hayro_pdf
        .xref()
        .get::<HayroStream<'_>>(ObjectIdentifier::new(1, 0))
        .ok_or_else(|| {
            Error::new(format!(
                "page {} image /{}: codec stream missing",
                page_index + 1,
                image_name
            ))
        })?;

    let (is_indexed, num_components) = match pdf_cs {
        PdfColorSpace::Direct(cs) => (false, Some(cs.components() as u8)),
        PdfColorSpace::Indexed { .. } => (true, Some(1)),
        PdfColorSpace::FromJpx => (false, None),
    };
    let params = ImageDecodeParams {
        is_indexed,
        bpc: u8::try_from(bpc).ok(),
        num_components,
        target_dimension: None,
        width,
        height,
    };
    let decoded = stream.decoded_image(&params).map_err(|e| {
        Error::new(format!(
            "page {} image /{}: image codec decode failed: {e:?}",
            page_index + 1,
            image_name
        ))
    })?;

    let decoded_bpc = decoded
        .image_data
        .as_ref()
        .map(|d| i64::from(d.bits_per_component))
        .unwrap_or(bpc);
    let effective_cs = match pdf_cs {
        PdfColorSpace::FromJpx => match decoded.image_data.as_ref().and_then(|d| d.color_space) {
            Some(ImageColorSpace::Gray) | Some(ImageColorSpace::Unknown(1)) => {
                PdfColorSpace::Direct(RasterColorSpace::Gray)
            }
            Some(ImageColorSpace::Rgb) | Some(ImageColorSpace::Unknown(3)) => {
                PdfColorSpace::Direct(RasterColorSpace::Rgb)
            }
            Some(ImageColorSpace::Cmyk) | Some(ImageColorSpace::Unknown(4)) => {
                PdfColorSpace::Direct(RasterColorSpace::Cmyk)
            }
            Some(ImageColorSpace::Unknown(n)) => {
                return Err(Error::new(format!(
                    "page {} image /{}: unsupported JPX channel count {n}",
                    page_index + 1,
                    image_name
                )));
            }
            None => {
                // Infer from decoded byte size if JPX did not declare color space.
                let px_count = (width as usize).saturating_mul(height as usize);
                if px_count > 0 && decoded.data.len() == px_count * 4 {
                    PdfColorSpace::Direct(RasterColorSpace::Cmyk)
                } else if px_count > 0 && decoded.data.len() == px_count * 3 {
                    PdfColorSpace::Direct(RasterColorSpace::Rgb)
                } else {
                    PdfColorSpace::Direct(RasterColorSpace::Gray)
                }
            }
        },
        other => other.clone(),
    };

    let (pixels, final_cs) = unpack_samples_to_u8(
        &decoded.data,
        width,
        height,
        decoded_bpc,
        &effective_cs,
        page_index,
        image_name,
    )?;
    Ok((pixels, final_cs, width, height))
}

const MAX_DECODE_PARMS_DEPTH: usize = 4;

fn inline_decode_parms(
    container: &mut PdfContainer,
    val: &CosObj,
    extra_objects: &mut Vec<(u32, CosObj)>,
    next_num: &mut u32,
    depth: usize,
) -> Result<CosObj> {
    if depth > MAX_DECODE_PARMS_DEPTH {
        return Err(Error::new("/DecodeParms nesting too deep"));
    }
    let resolved = container.deref(val)?;
    match resolved {
        CosObj::Dict(d) => {
            let mut out = CosDict::new();
            for (k, v) in d.entries() {
                if k.as_slice() == b"JBIG2Globals" {
                    let glob = container.deref(v)?;
                    let num = *next_num;
                    *next_num += 1;
                    extra_objects.push((num, glob));
                    out.set(k.clone(), CosObj::Ref(ObjectId::new(num, 0)));
                } else {
                    out.set(k.clone(), container.deref(v)?);
                }
            }
            Ok(CosObj::Dict(out))
        }
        CosObj::Array(arr) => {
            // limit-ok: bounded by /DecodeParms array already parsed in memory
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(inline_decode_parms(
                    container,
                    &item,
                    extra_objects,
                    next_num,
                    depth + 1,
                )?);
            }
            Ok(CosObj::Array(out))
        }
        other => Ok(other),
    }
}

fn build_mini_stream_pdf(
    obj1: CosObj,
    extras: &[(u32, CosObj)],
    raw_backing: &[u8],
) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = b"%PDF-1.7\n".to_vec();
    // limit-ok: at most 3 fixed objects plus /JBIG2Globals extras from one image dict
    let mut offsets: Vec<(u32, usize)> = Vec::with_capacity(3 + extras.len());

    offsets.push((1, out.len()));
    out.extend_from_slice(b"1 0 obj\n");
    write_cos(&obj1, raw_backing, &mut out);
    out.extend_from_slice(b"\nendobj\n");

    offsets.push((2, out.len()));
    out.extend_from_slice(b"2 0 obj\n<< /Type /Catalog /Pages 3 0 R >>\nendobj\n");

    offsets.push((3, out.len()));
    out.extend_from_slice(b"3 0 obj\n<< /Type /Pages /Count 0 /Kids [] >>\nendobj\n");

    for (num, obj) in extras {
        offsets.push((*num, out.len()));
        let _ = writeln!(out, "{num} 0 obj");
        write_cos(obj, raw_backing, &mut out);
        out.extend_from_slice(b"\nendobj\n");
    }

    let max_num = offsets.iter().map(|(n, _)| *n).max().unwrap_or(3) + 1;
    let xref_off = out.len();
    let _ = writeln!(out, "xref\n0 {max_num}");
    out.extend_from_slice(b"0000000000 65535 f \n");
    for num in 1..max_num {
        if let Some(&(_, off)) = offsets.iter().find(|(n, _)| *n == num) {
            let _ = writeln!(out, "{off:010} 00000 n ");
        } else {
            out.extend_from_slice(b"0000000000 00000 f \n");
        }
    }
    let _ = writeln!(
        out,
        "trailer\n<< /Size {max_num} /Root 2 0 R >>\nstartxref\n{xref_off}\n%%EOF"
    );
    out
}

fn unpack_samples_to_u8(
    raw: &[u8],
    width: u32,
    height: u32,
    bpc: i64,
    pdf_cs: &PdfColorSpace,
    page_index: usize,
    image_name: &str,
) -> Result<(Vec<u8>, RasterColorSpace)> {
    let w = width as usize;
    let h = height as usize;
    let (raw_comps, is_indexed) = match pdf_cs {
        PdfColorSpace::Direct(cs) => (cs.components(), false),
        PdfColorSpace::Indexed { .. } => (1, true),
        PdfColorSpace::FromJpx => {
            return Err(Error::new(format!(
                "page {} image /{}: unresolved JPX color space",
                page_index + 1,
                image_name
            )));
        }
    };

    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(Error::new(format!(
            "page {} image /{}: unsupported /BitsPerComponent {bpc}",
            page_index + 1,
            image_name
        )));
    }
    let bpc_u = bpc as usize;
    let samples_per_row = w
        .checked_mul(raw_comps)
        .ok_or_else(|| Error::new("image row size overflow"))?;
    let row_bytes = samples_per_row
        .checked_mul(bpc_u)
        .ok_or_else(|| Error::new("image row bytes overflow"))?
        .div_ceil(8);
    let needed = row_bytes
        .checked_mul(h)
        .ok_or_else(|| Error::new("image total bytes overflow"))?;
    if raw.len() < needed {
        return Err(Error::new(format!(
            "page {} image /{}: image data truncated ({} < {} bytes)",
            page_index + 1,
            image_name,
            raw.len(),
            needed
        )));
    }

    // limit-ok: width and height passed check_image_limit (<= 16384 per side)
    let mut unpacked = Vec::with_capacity(samples_per_row * h);
    match bpc_u {
        8 => {
            for y in 0..h {
                unpacked.extend_from_slice(&raw[y * row_bytes..y * row_bytes + samples_per_row]);
            }
        }
        16 => {
            for y in 0..h {
                let row = &raw[y * row_bytes..y * row_bytes + samples_per_row * 2];
                for chunk in row.chunks_exact(2) {
                    unpacked.push(chunk[0]);
                }
            }
        }
        1 | 2 | 4 => {
            let per_byte = 8 / bpc_u;
            let mask = ((1u16 << bpc_u) - 1) as u8;
            let scale = if is_indexed { 1u8 } else { 255 / mask };
            for y in 0..h {
                let row = &raw[y * row_bytes..(y + 1) * row_bytes];
                for s in 0..samples_per_row {
                    let byte = row[s / per_byte];
                    let shift = 8 - bpc_u - (s % per_byte) * bpc_u;
                    let val = (byte >> shift) & mask;
                    unpacked.push(val.saturating_mul(scale));
                }
            }
        }
        _ => unreachable!(),
    }

    match pdf_cs {
        PdfColorSpace::Direct(cs) => Ok((unpacked, *cs)),
        PdfColorSpace::Indexed {
            base,
            hival,
            lookup,
        } => {
            let base_comps = base.components();
            // limit-ok: width and height passed check_image_limit (<= 16384 per side)
            let mut expanded = Vec::with_capacity(w * h * base_comps);
            for &idx in &unpacked {
                let clamped = usize::from(idx.min(*hival));
                let off = clamped * base_comps;
                if off + base_comps <= lookup.len() {
                    expanded.extend_from_slice(&lookup[off..off + base_comps]);
                } else {
                    expanded.extend(std::iter::repeat_n(0u8, base_comps));
                }
            }
            Ok((expanded, *base))
        }
        PdfColorSpace::FromJpx => unreachable!(),
    }
}

fn resolve_color_space(
    container: &mut PdfContainer,
    dict: &CosDict,
    allow_jpx_omit: bool,
    page_index: usize,
    image_name: &str,
) -> Result<PdfColorSpace> {
    let Some(cs_obj) = dict.get(b"ColorSpace") else {
        if allow_jpx_omit {
            return Ok(PdfColorSpace::FromJpx);
        }
        return Err(Error::new(format!(
            "page {} image /{}: missing /ColorSpace",
            page_index + 1,
            image_name
        )));
    };
    resolve_color_space_obj(container, cs_obj, page_index, image_name, 0)
}

const MAX_COLOR_SPACE_DEPTH: usize = 4;

fn resolve_color_space_obj(
    container: &mut PdfContainer,
    cs_obj: &CosObj,
    page_index: usize,
    image_name: &str,
    depth: usize,
) -> Result<PdfColorSpace> {
    if depth > MAX_COLOR_SPACE_DEPTH {
        return Err(Error::new(format!(
            "page {} image /{}: /ColorSpace nesting too deep",
            page_index + 1,
            image_name
        )));
    }
    let resolved = container.deref(cs_obj)?;
    match resolved {
        CosObj::Name(name) => match name.as_slice() {
            b"DeviceGray" | b"G" | b"CalGray" => Ok(PdfColorSpace::Direct(RasterColorSpace::Gray)),
            b"DeviceRGB" | b"RGB" | b"CalRGB" => Ok(PdfColorSpace::Direct(RasterColorSpace::Rgb)),
            b"DeviceCMYK" | b"CMYK" => Ok(PdfColorSpace::Direct(RasterColorSpace::Cmyk)),
            other => Err(Error::new(format!(
                "page {} image /{}: unsupported /ColorSpace /{}",
                page_index + 1,
                image_name,
                String::from_utf8_lossy(other)
            ))),
        },
        CosObj::Array(arr) => {
            let Some(CosObj::Name(family)) = arr.first() else {
                return Err(Error::new(format!(
                    "page {} image /{}: malformed /ColorSpace array",
                    page_index + 1,
                    image_name
                )));
            };
            match family.as_slice() {
                b"DeviceGray" | b"CalGray" => Ok(PdfColorSpace::Direct(RasterColorSpace::Gray)),
                b"DeviceRGB" | b"CalRGB" => Ok(PdfColorSpace::Direct(RasterColorSpace::Rgb)),
                b"DeviceCMYK" => Ok(PdfColorSpace::Direct(RasterColorSpace::Cmyk)),
                b"ICCBased" => {
                    let Some(icc_ref) = arr.get(1) else {
                        return Err(Error::new(format!(
                            "page {} image /{}: ICCBased missing stream",
                            page_index + 1,
                            image_name
                        )));
                    };
                    let icc_obj = container.deref(icc_ref)?;
                    let n = icc_obj.as_dict().and_then(|d| d.get_int(b"N")).unwrap_or(0);
                    match n {
                        1 => Ok(PdfColorSpace::Direct(RasterColorSpace::Gray)),
                        3 => Ok(PdfColorSpace::Direct(RasterColorSpace::Rgb)),
                        4 => Ok(PdfColorSpace::Direct(RasterColorSpace::Cmyk)),
                        _ => Err(Error::new(format!(
                            "page {} image /{}: unsupported ICCBased /N {n}",
                            page_index + 1,
                            image_name
                        ))),
                    }
                }
                b"Indexed" | b"I" => {
                    if arr.len() < 4 {
                        return Err(Error::new(format!(
                            "page {} image /{}: malformed /Indexed color space",
                            page_index + 1,
                            image_name
                        )));
                    }
                    let PdfColorSpace::Direct(base) = resolve_color_space_obj(
                        container,
                        &arr[1],
                        page_index,
                        image_name,
                        depth + 1,
                    )?
                    else {
                        return Err(Error::new(format!(
                            "page {} image /{}: unsupported /Indexed base color space",
                            page_index + 1,
                            image_name
                        )));
                    };
                    let hival = arr[2].as_int().unwrap_or(255).clamp(0, 255) as u8;
                    let lookup_obj = container.deref(&arr[3])?;
                    let lookup = match lookup_obj {
                        CosObj::Str(s) => s.as_bytes().to_vec(),
                        CosObj::Stream { dict: ld, data: ldata } => {
                            container.decode_stream(&ld, &ldata)?
                        }
                        _ => {
                            return Err(Error::new(format!(
                                "page {} image /{}: invalid /Indexed lookup table",
                                page_index + 1,
                                image_name
                            )));
                        }
                    };
                    Ok(PdfColorSpace::Indexed {
                        base,
                        hival,
                        lookup,
                    })
                }
                other => Err(Error::new(format!(
                    "page {} image /{}: unsupported /ColorSpace family /{}",
                    page_index + 1,
                    image_name,
                    String::from_utf8_lossy(other)
                ))),
            }
        }
        _ => Err(Error::new(format!(
            "page {} image /{}: invalid /ColorSpace object",
            page_index + 1,
            image_name
        ))),
    }
}

fn redacted_pixel_bytes(
    cs: RasterColorSpace,
    is_smask: bool,
    decode: Option<&[f64]>,
) -> Vec<u8> {
    if is_smask {
        // Make soft mask fully opaque in the redacted region so original alpha silhouette is destroyed
        // and the black pixel shows cleanly.
        let inverted = decode.is_some_and(|d| d.len() >= 2 && d[0] > d[1]);
        return vec![if inverted { 0x00 } else { 0xFF }];
    }
    match cs {
        RasterColorSpace::ImageMask => {
            // Paint nothing in the stencil mask (default Decode [0 1]: 1 = unmasked; inverted [1 0]: 0 = unmasked).
            let inverted = decode.is_some_and(|d| d.len() >= 2 && d[0] > d[1]);
            vec![if inverted { 0x00 } else { 0xFF }]
        }
        RasterColorSpace::Gray => {
            let inverted = decode.is_some_and(|d| d.len() >= 2 && d[0] > d[1]);
            vec![if inverted { 0xFF } else { 0x00 }]
        }
        RasterColorSpace::Rgb => {
            let mut out = vec![0x00, 0x00, 0x00];
            if let Some(d) = decode
                && d.len() >= 6
            {
                for c in 0..3 {
                    if d[c * 2] > d[c * 2 + 1] {
                        out[c] = 0xFF;
                    }
                }
            }
            out
        }
        RasterColorSpace::Cmyk => {
            // Normal CMYK black: [0, 0, 0, 255]. Inverted Adobe CMYK Decode [1 0 1 0 1 0 1 0]: [255, 255, 255, 0].
            let mut out = vec![0x00, 0x00, 0x00, 0xFF];
            if let Some(d) = decode
                && d.len() >= 8
            {
                for c in 0..4 {
                    if d[c * 2] > d[c * 2 + 1] {
                        out[c] = 255 - out[c];
                    }
                }
            }
            out
        }
    }
}

/// Overwrite every pixel whose page-space footprint intersects any rect in `rects`.
fn paint_intersecting_pixels(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    comps: usize,
    ctm: Matrix,
    rects: &[RectF64],
    fill: &[u8],
) -> bool {
    let Some(inv_ctm) = ctm.invert() else {
        // Degenerate transform: conservatively zero the entire image.
        for chunk in pixels.chunks_exact_mut(comps) {
            chunk.copy_from_slice(fill);
        }
        return true;
    };

    let w_f = f64::from(width);
    let h_f = f64::from(height);
    let w_usize = width as usize;
    let mut modified = false;

    for &r in rects {
        // Map rect's 4 corners into image unit square `[0, 1] x [0, 1]` to get tight pixel bounds.
        let unit_bbox = inv_ctm.transform_rect_bbox(r);
        if unit_bbox.x1 < 0.0 || unit_bbox.x0 > 1.0 || unit_bbox.y1 < 0.0 || unit_bbox.y0 > 1.0 {
            continue;
        }
        let px_min = ((unit_bbox.x0 * w_f).floor() as i64 - 1).clamp(0, width as i64 - 1) as u32;
        let px_max = ((unit_bbox.x1 * w_f).ceil() as i64 + 1).clamp(0, width as i64 - 1) as u32;
        // Image row 0 is at v = 1.0 (top), row height-1 is at v = 0.0 (bottom).
        let py_min =
            (((1.0 - unit_bbox.y1) * h_f).floor() as i64 - 1).clamp(0, height as i64 - 1) as u32;
        let py_max =
            (((1.0 - unit_bbox.y0) * h_f).ceil() as i64 + 1).clamp(0, height as i64 - 1) as u32;

        for py in py_min..=py_max {
            let v1 = 1.0 - f64::from(py) / h_f;
            let v0 = 1.0 - f64::from(py + 1) / h_f;
            let vc = 0.5 * (v0 + v1);
            for px in px_min..=px_max {
                let u0 = f64::from(px) / w_f;
                let u1 = f64::from(px + 1) / w_f;
                let uc = 0.5 * (u0 + u1);

                // Check pixel center or pixel page-space quad intersection with `r`.
                let center = ctm.transform_point(uc, vc);
                let hit = if r.contains_point(center.0, center.1) {
                    true
                } else {
                    let px_box = ctm.transform_rect_bbox(RectF64 {
                        x0: u0,
                        y0: v0,
                        x1: u1,
                        y1: v1,
                    });
                    if !px_box.intersects(r) {
                        false
                    } else {
                        // Exact check: any of the 4 pixel corners inside `r` or any rect corner inside pixel cell.
                        let corners = [
                            ctm.transform_point(u0, v0),
                            ctm.transform_point(u1, v0),
                            ctm.transform_point(u1, v1),
                            ctm.transform_point(u0, v1),
                        ];
                        corners.iter().any(|&(cx, cy)| r.contains_point(cx, cy))
                            || [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]
                                .iter()
                                .any(|&(rx, ry)| {
                                    let (ru, rv) = inv_ctm.transform_point(rx, ry);
                                    ru >= u0 && ru <= u1 && rv >= v0 && rv <= v1
                                })
                    }
                };
                if hit {
                    let off = (py as usize * w_usize + px as usize) * comps;
                    pixels[off..off + comps].copy_from_slice(fill);
                    modified = true;
                }
            }
        }
    }
    modified
}

fn pack_1bit(bytes: &[u8], width: usize, height: usize) -> Vec<u8> {
    let row_bytes = width.div_ceil(8);
    // limit-ok: width and height passed check_image_limit
    let mut out = vec![0u8; row_bytes * height];
    for y in 0..height {
        for x in 0..width {
            if bytes[y * width + x] >= 128 {
                out[y * row_bytes + x / 8] |= 1u8 << (7 - (x % 8));
            }
        }
    }
    out
}

fn read_decode_array(dict: &CosDict) -> Option<Vec<f64>> {
    let arr = dict.get_array(b"Decode")?;
    arr.iter().map(CosObj::as_f64).collect()
}

fn extract_filter_names(dict: &CosDict) -> Result<Vec<Vec<u8>>> {
    match dict.get(b"Filter") {
        None | Some(CosObj::Null) => Ok(Vec::new()),
        Some(CosObj::Name(n)) => Ok(vec![n.clone()]),
        Some(CosObj::Array(arr)) => {
            // limit-ok: bounded by /Filter array already parsed in memory
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                match item {
                    CosObj::Name(n) => out.push(n.clone()),
                    _ => return Err(Error::new("non-name entry in image /Filter array")),
                }
            }
            Ok(out)
        }
        _ => Err(Error::new("invalid /Filter type on image stream")),
    }
}

fn stream_raw_slice<'a>(container: &'a PdfContainer, data: &'a StreamData) -> Result<&'a [u8]> {
    match data {
        StreamData::RawSlice { range, .. } => container
            .raw_bytes()
            .get(range.clone())
            .ok_or_else(|| Error::new("image stream slice out of bounds")),
        StreamData::Owned { bytes, .. } => Ok(bytes.as_slice()),
    }
}

/// Expand inline-image abbreviated keys/values (ISO 32000-1 Table 93 & 94) to full XObject keys.
fn expand_inline_dict(inline: &CosDict) -> CosDict {
    let mut out = CosDict::new();
    for (k, v) in inline.entries() {
        let full_key: &[u8] = match k.as_slice() {
            b"BPC" => b"BitsPerComponent",
            b"CS" => b"ColorSpace",
            b"D" => b"Decode",
            b"DP" => b"DecodeParms",
            b"F" => b"Filter",
            b"H" => b"Height",
            b"IM" => b"ImageMask",
            b"I" => b"Interpolate",
            b"W" => b"Width",
            other => other,
        };
        let full_val = expand_inline_val(full_key, v);
        out.set(full_key.to_vec(), full_val);
    }
    out
}

fn expand_inline_val(key: &[u8], val: &CosObj) -> CosObj {
    match (key, val) {
        (b"ColorSpace", CosObj::Name(n)) => {
            let expanded: &[u8] = match n.as_slice() {
                b"G" => b"DeviceGray",
                b"RGB" => b"DeviceRGB",
                b"CMYK" => b"DeviceCMYK",
                b"I" => b"Indexed",
                other => other,
            };
            CosObj::Name(expanded.to_vec())
        }
        (b"ColorSpace", CosObj::Array(arr)) => {
            let mut out = arr.clone();
            if let Some(CosObj::Name(n)) = out.first_mut()
                && n.as_slice() == b"I"
            {
                *n = b"Indexed".to_vec();
            }
            if let Some(CosObj::Name(n)) = out.get_mut(1) {
                let expanded: &[u8] = match n.as_slice() {
                    b"G" => b"DeviceGray",
                    b"RGB" => b"DeviceRGB",
                    b"CMYK" => b"DeviceCMYK",
                    other => other,
                };
                *n = expanded.to_vec();
            }
            CosObj::Array(out)
        }
        (b"Filter", CosObj::Name(n)) => CosObj::Name(expand_filter_abbrev(n).to_vec()),
        (b"Filter", CosObj::Array(arr)) => CosObj::Array(
            arr.iter()
                .map(|item| match item {
                    CosObj::Name(n) => CosObj::Name(expand_filter_abbrev(n).to_vec()),
                    other => other.clone(),
                })
                .collect(),
        ),
        _ => val.clone(),
    }
}

fn expand_filter_abbrev(name: &[u8]) -> &[u8] {
    match name {
        b"AHx" => b"ASCIIHexDecode",
        b"A85" => b"ASCII85Decode",
        b"LZW" => b"LZWDecode",
        b"Fl" => b"FlateDecode",
        b"RL" => b"RunLengthDecode",
        b"CCF" => b"CCITTFaxDecode",
        b"DCT" => b"DCTDecode",
        other => other,
    }
}
