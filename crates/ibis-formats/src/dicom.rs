// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/246)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust non-diagnostic DICOM (`.dcm`) in-memory anonymizer and Office
//! asset extractor for ibisOffice.
//!
//! Non-SaMD boundary:
//! - Intended strictly for academic presentations, case reports, and research
//!   documentation. Never provides primary diagnostic viewing or clinical
//!   decision support.
//! - Strips patient-identifying DICOM tags in memory before generating an
//!   anonymized `.dcm` copy, metadata summary, or uncompressed PNG preview.

use std::fmt::Write as _;
use std::io::Cursor;

use base64::Engine as _;
use dicom_object::from_reader;
pub use dicom_object::Tag;

use crate::Error;

/// Default patient-identifying DICOM tags stripped during in-memory anonymization.
pub const DEFAULT_PII_TAGS: &[(Tag, &str)] = &[
    (Tag(0x0010, 0x0010), "PatientName"),
    (Tag(0x0010, 0x0020), "PatientID"),
    (Tag(0x0010, 0x0030), "PatientBirthDate"),
    (Tag(0x0010, 0x0040), "PatientSex"),
    (Tag(0x0010, 0x1000), "OtherPatientIDs"),
    (Tag(0x0010, 0x1001), "OtherPatientNames"),
    (Tag(0x0010, 0x1040), "PatientAddress"),
    (Tag(0x0010, 0x2154), "PatientTelephoneNumbers"),
    (Tag(0x0008, 0x0050), "AccessionNumber"),
    (Tag(0x0008, 0x0080), "InstitutionName"),
    (Tag(0x0008, 0x0081), "InstitutionAddress"),
    (Tag(0x0008, 0x0090), "ReferringPhysicianName"),
    (Tag(0x0008, 0x1048), "PhysiciansOfRecord"),
    (Tag(0x0008, 0x1050), "PerformingPhysicianName"),
    (Tag(0x0008, 0x1070), "OperatorsName"),
];

/// Rectangular region of interest (in pixels) to black out in-memory before PNG embedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedactionRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Configurable anonymization profile (can be populated from declarative JSON).
#[derive(Debug, Clone)]
pub struct DicomAnonymizationProfile {
    /// Additional `(group, element)` tags to strip alongside [`DEFAULT_PII_TAGS`].
    pub extra_strip_tags: Vec<Tag>,
    /// Strip study/series/acquisition/content dates (`(0008,0020..0023)`).
    pub strip_dates: bool,
    /// Optional pixel-space rectangles to mask out burned-in annotations.
    pub roi_masks: Vec<RedactionRect>,
}

impl Default for DicomAnonymizationProfile {
    fn default() -> Self {
        Self {
            extra_strip_tags: Vec::new(),
            strip_dates: true,
            roi_masks: Vec::new(),
        }
    }
}

impl DicomAnonymizationProfile {
    /// Parse a declarative JSON anonymization profile:
    /// `{"strip_dates": true, "extra_strip_tags": ["0008,1040"], "roi_masks": [{"x":0,"y":0,"width":100,"height":20}]}`.
    /// (The tags that cannot be read are left out; [`Self::from_json_bytes`] names them.)
    pub fn from_json_str(json: &str) -> Result<Self, Error> {
        Self::from_json_bytes(json.as_bytes()).map(|read| read.profile)
    }

    /// Read a profile file (UTF-8 JSON, a byte order mark allowed): the profile, which of its settings the file names, and the tags it
    /// names that are no tag (the screen tells the user about those: they would not be taken out). An error when the file is no text,
    /// no JSON, or JSON that is not an object (a profile is one object).
    pub fn from_json_bytes(data: &[u8]) -> Result<ProfileRead, Error> {
        let text = std::str::from_utf8(data).map_err(|e| Error::new(format!("DICOM anonymization profile is not UTF-8 text: {e}")))?;
        let text = text.trim_start_matches('\u{FEFF}');
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| Error::new(format!("DICOM anonymization profile is not JSON: {e}")))?;
        let Some(object) = v.as_object() else {
            return Err(Error::new("DICOM anonymization profile is not a JSON object"));
        };
        let mut read = ProfileRead { profile: Self::default(), names_dates: false, unreadable_tags: Vec::new() };
        if let Some(b) = object.get("strip_dates").and_then(serde_json::Value::as_bool) {
            read.profile.strip_dates = b;
            read.names_dates = true;
        }
        if let Some(tags) = object.get("extra_strip_tags").and_then(serde_json::Value::as_array) {
            for item in tags {
                match item.as_str().and_then(parse_hex_tag) {
                    Some(tag) if !read.profile.extra_strip_tags.contains(&tag) => read.profile.extra_strip_tags.push(tag),
                    Some(_) => {}
                    None => read.unreadable_tags.push(item.as_str().map_or_else(|| item.to_string(), str::to_string)),
                }
            }
        }
        if let Some(masks) = object.get("roi_masks").and_then(serde_json::Value::as_array) {
            let number = |m: &serde_json::Value, key: &str| m.get(key).and_then(serde_json::Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32);
            for m in masks {
                if let (Some(x), Some(y), Some(width), Some(height)) = (number(m, "x"), number(m, "y"), number(m, "width"), number(m, "height"))
                    && width > 0
                    && height > 0
                {
                    read.profile.roi_masks.push(RedactionRect { x, y, width, height });
                }
            }
        }
        Ok(read)
    }
}

/// What a profile file said ([`DicomAnonymizationProfile::from_json_bytes`]).
#[derive(Debug, Clone)]
pub struct ProfileRead {
    /// The profile (the settings the file does not name are the defaults).
    pub profile: DicomAnonymizationProfile,
    /// The file names `strip_dates` (a screen changes its own setting only then).
    pub names_dates: bool,
    /// The entries of `extra_strip_tags` that are no tag, as written.
    pub unreadable_tags: Vec<String>,
}

impl RedactionRect {
    /// This rectangle cut to a picture of `size` (width, height); `None` when no pixel of it is in the picture.
    pub fn clipped_to(self, size: (u32, u32)) -> Option<Self> {
        let (w, h) = size;
        if self.x >= w || self.y >= h || self.width == 0 || self.height == 0 {
            return None;
        }
        let right = (self.x as u64 + self.width as u64).min(w as u64) as u32;
        let bottom = (self.y as u64 + self.height as u64).min(h as u64) as u32;
        Some(Self { x: self.x, y: self.y, width: right - self.x, height: bottom - self.y })
    }
}

fn parse_hex_tag(s: &str) -> Option<Tag> {
    let cleaned = s.trim().trim_start_matches('(').trim_end_matches(')');
    if let Some((g, e)) = cleaned.split_once(',') {
        let group = u16::from_str_radix(g.trim().trim_start_matches("0x"), 16).ok()?;
        let elem = u16::from_str_radix(e.trim().trim_start_matches("0x"), 16).ok()?;
        return Some(Tag(group, elem));
    }
    // Eight hex digits in one run (`00081040`).
    if cleaned.len() == 8 && cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        let group = u16::from_str_radix(&cleaned[..4], 16).ok()?;
        let elem = u16::from_str_radix(&cleaned[4..], 16).ok()?;
        return Some(Tag(group, elem));
    }
    None
}

/// The tags written in `text` (`0008,1040`, `(0008,1040)` or `00081040`, separated by spaces, semicolons or new lines): the tags
/// read, and the pieces that are not a tag (the screen tells the user about those and strips only the ones read).
pub fn parse_tag_list(text: &str) -> (Vec<Tag>, Vec<String>) {
    let mut tags = Vec::new();
    let mut unreadable = Vec::new();
    for piece in text.split(|c: char| c.is_whitespace() || c == ';') {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        match parse_hex_tag(piece) {
            Some(tag) if !tags.contains(&tag) => tags.push(tag),
            Some(_) => {}
            None => unreadable.push(piece.to_string()),
        }
    }
    (tags, unreadable)
}

/// The width and height in the header of the PNG in `png`.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    Some((u32::from_be_bytes(png[16..20].try_into().ok()?), u32::from_be_bytes(png[20..24].try_into().ok()?)))
}

/// Extracted non-diagnostic DICOM asset ready for Office document embedding.
#[derive(Debug, Clone)]
pub struct DicomNonDiagnosticAsset {
    /// Re-serialized DICOM Part 10 bytes with PII tags removed.
    pub anonymized_dcm: Vec<u8>,
    /// Names of tags that were present and stripped.
    pub stripped_tags: Vec<String>,
    /// Non-identifying imaging parameters `(label, value)`.
    pub metadata_rows: Vec<(String, String)>,
    /// Uncompressed 8-bit/16-bit grayscale or 8-bit RGB PNG preview, if decodable.
    pub png_bytes: Option<Vec<u8>>,
    /// Non-fatal warnings (e.g. compressed transfer syntax fallback notice).
    pub warnings: Vec<String>,
    /// `BurnedInAnnotation (0028,0301)` says `YES`: patient information may be written into the picture's own pixels, which
    /// only a blacked-out rectangle removes (the screen asks the user to draw them).
    pub burned_in: bool,
}

/// Returns `true` if `data` has a DICOM Part 10 preamble (`"DICM"` at byte 128..132).
pub fn is_dicom(data: &[u8]) -> bool {
    data.len() >= 132 && &data[128..132] == b"DICM"
}

/// Anonymize DICOM Part 10 bytes in memory and extract non-diagnostic metadata
/// and an uncompressed PNG preview when supported.
pub fn anonymize_and_extract(
    data: &[u8],
    profile: &DicomAnonymizationProfile,
) -> Result<DicomNonDiagnosticAsset, Error> {
    if !is_dicom(data) {
        return Err(Error::new("DICOM Part 10 ヘッダ (DICM) が見つかりません"));
    }
    let mut obj = from_reader(Cursor::new(data))
        .map_err(|e| Error::new(format!("DICOM の読み込みに失敗しました: {e}")))?;

    let mut stripped_tags = Vec::new();
    for &(tag, name) in DEFAULT_PII_TAGS {
        if obj.remove_element(tag) {
            stripped_tags.push(name.to_string());
        }
    }
    if profile.strip_dates {
        for &(tag, name) in &[
            (Tag(0x0008, 0x0020), "StudyDate"),
            (Tag(0x0008, 0x0021), "SeriesDate"),
            (Tag(0x0008, 0x0022), "AcquisitionDate"),
            (Tag(0x0008, 0x0023), "ContentDate"),
        ] {
            if obj.remove_element(tag) {
                stripped_tags.push(name.to_string());
            }
        }
    }
    for &tag in &profile.extra_strip_tags {
        if obj.remove_element(tag) {
            stripped_tags.push(format!("{tag}"));
        }
    }

    let ts_uid = obj.meta().transfer_syntax().trim().to_string();
    let mut metadata_rows = Vec::new();
    for &(tag, label) in &[
        (Tag(0x0008, 0x0060), "modality"),
        (Tag(0x0008, 0x1030), "study-description"),
        (Tag(0x0008, 0x103E), "series-description"),
        (Tag(0x0018, 0x0050), "slice-thickness"),
        (Tag(0x0018, 0x0060), "kvp"),
        (Tag(0x0028, 0x0004), "photometric"),
        (Tag(0x0028, 0x0010), "rows"),
        (Tag(0x0028, 0x0011), "columns"),
        (Tag(0x0028, 0x0100), "bits-allocated"),
    ] {
        if let Ok(elem) = obj.element(tag)
            && let Ok(val) = elem.to_str()
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                metadata_rows.push((crate::words::text(&format!("medical.dicom.tag.{label}")), trimmed.to_string()));
            }
        }
    }
    metadata_rows.push(("TransferSyntaxUID".to_string(), ts_uid.clone()));

    let mut warnings = Vec::new();
    let mut burned_in = false;
    if let Ok(elem) = obj.element(Tag(0x0028, 0x0301))
        && let Ok(val) = elem.to_str()
        && val.trim().eq_ignore_ascii_case("YES")
    {
        burned_in = true;
        warnings.push(crate::words::text("medical.dicom.warning.burned-in"));
    }
    let png_bytes = extract_uncompressed_png(&obj, &ts_uid, &profile.roi_masks, &mut warnings);

    let mut anonymized_dcm = Vec::new();
    obj.write_all(&mut anonymized_dcm)
        .map_err(|e| Error::new(format!("匿名化 DICOM の書き出しに失敗しました: {e}")))?;

    Ok(DicomNonDiagnosticAsset {
        anonymized_dcm,
        stripped_tags,
        metadata_rows,
        png_bytes,
        warnings,
        burned_in,
    })
}

/// What kind of information a tag holds, for the table in the medical image dialog (K0103).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagCategory {
    Patient,
    Institution,
    Date,
    Device,
    Other,
}

/// One element of a DICOM file as the tag table shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TagInfo {
    pub tag: Tag,
    /// The standard keyword (`PatientName`), or empty for a private or unknown tag.
    pub name: String,
    /// The value representation (`PN`, `DA`, ...).
    pub vr: String,
    /// The value as text, cut at 40 characters (`(binary)` for pixel data and the like).
    pub value: String,
    pub category: TagCategory,
    /// The tag may identify a person or a place (patient, institution, dates, names of people).
    pub may_identify: bool,
    /// The tag is always taken out ([`DEFAULT_PII_TAGS`]; the dates when asked).
    pub always_stripped: bool,
}

/// The category of `tag` (by its place in the standard).
pub fn tag_category(tag: Tag, vr: &str) -> TagCategory {
    match (tag.0, tag.1) {
        (0x0010, _) => TagCategory::Patient,
        (0x0008, 0x0080 | 0x0081 | 0x0090 | 0x0092 | 0x0094 | 0x1040 | 0x1048 | 0x1050 | 0x1060 | 0x1070) => TagCategory::Institution,
        (0x0008, 0x0070 | 0x1010 | 0x1090) | (0x0018, _) | (0x0050, _) => TagCategory::Device,
        _ if matches!(vr, "DA" | "TM" | "DT") => TagCategory::Date,
        _ => TagCategory::Other,
    }
}

/// The elements of the file's data set (not the file meta group), in tag order, for the table of tags to take out. Pixel data and other
/// long binary values are listed without their bytes.
pub fn list_tags(data: &[u8]) -> Result<Vec<TagInfo>, Error> {
    use dicom_core::dictionary::DataDictionary as _;
    if !is_dicom(data) {
        return Err(Error::new("DICOM Part 10 ヘッダ (DICM) が見つかりません"));
    }
    let obj = from_reader(Cursor::new(data)).map_err(|e| Error::new(format!("DICOM の読み込みに失敗しました: {e}")))?;
    let always: Vec<Tag> = DEFAULT_PII_TAGS.iter().map(|(t, _)| *t).collect();
    let mut out = Vec::new();
    for element in obj.iter() {
        let tag = element.header().tag;
        let vr = element.header().vr().to_string().to_string();
        let name = dicom_dictionary_std::StandardDataDictionary.by_tag(tag).map(|e| e.alias.to_string()).unwrap_or_default();
        let binary = matches!(vr.as_str(), "OB" | "OW" | "OF" | "OD" | "OL" | "UN" | "SQ");
        let value = if binary {
            "(binary)".to_string()
        } else {
            let text = element.to_str().map(|v| v.trim().to_string()).unwrap_or_default();
            text.chars().take(40).collect()
        };
        let category = tag_category(tag, &vr);
        let may_identify = matches!(category, TagCategory::Patient | TagCategory::Institution | TagCategory::Date) || vr == "PN";
        out.push(TagInfo { tag, name, vr, value, category, may_identify, always_stripped: always.contains(&tag) });
    }
    out.sort_by_key(|t| (t.tag.0, t.tag.1));
    Ok(out)
}

/// Convert `.dcm` bytes into a non-diagnostic, anonymized Markdown document
/// suitable for opening in ibisOffice as a Word/DOCX case-report draft.
pub fn input_to_markdown(data: &[u8]) -> Result<Option<String>, Error> {
    if !is_dicom(data) {
        return Ok(None);
    }
    let asset = anonymize_and_extract(data, &DicomAnonymizationProfile::default())?;
    Ok(Some(format_asset_markdown(&asset)))
}

/// Format an extracted [`DicomNonDiagnosticAsset`] into Markdown blocks.
pub fn format_asset_markdown(asset: &DicomNonDiagnosticAsset) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "---");
    let _ = writeln!(md, "title: \"{}\"", crate::words::text("medical.dicom.title"));
    let _ = writeln!(md, "---\n");
    let _ = writeln!(md, "# {}\n", crate::words::text("medical.dicom.heading"));
    let _ = writeln!(md, "> {}\n", crate::words::text("medical.dicom.notice"));

    if !asset.stripped_tags.is_empty() {
        let _ = writeln!(
            md,
            "- {}",
            crate::words::format("medical.dicom.stripped-tags", &[("count", &asset.stripped_tags.len()), ("tags", &asset.stripped_tags.join("`, `"))])
        );
    } else {
        let _ = writeln!(md, "- {}", crate::words::text("medical.dicom.no-stripped-tags"));
    }
    for w in &asset.warnings {
        let _ = writeln!(md, "- {}", crate::words::format("medical.dicom.note", &[("text", w)]));
    }
    md.push('\n');

    if let Some(png) = &asset.png_bytes {
        let b64 = base64::engine::general_purpose::STANDARD.encode(png);
        let _ = writeln!(md, "## {}\n", crate::words::text("medical.dicom.preview-heading"));
        let _ = writeln!(md, "![DICOM Anonymized Preview](data:image/png;base64,{b64})\n");
    }

    let _ = writeln!(md, "## {}\n", crate::words::text("medical.dicom.params-heading"));
    let _ = writeln!(md, "{}", crate::words::text("medical.dicom.params-head"));
    let _ = writeln!(md, "| --- | --- |");
    for (k, v) in &asset.metadata_rows {
        let _ = writeln!(
            md,
            "| {} | {} |",
            k.replace('|', "\\|"),
            v.replace('|', "\\|")
        );
    }
    md
}

fn is_uncompressed_le_ts(ts_uid: &str) -> bool {
    matches!(
        ts_uid,
        "1.2.840.10008.1.2" | "1.2.840.10008.1.2.1" | "1.2.840.10008.1.2.1.99"
    )
}

fn is_jpeg2000_ts(ts_uid: &str) -> bool {
    matches!(
        ts_uid,
        "1.2.840.10008.1.2.4.90"
            | "1.2.840.10008.1.2.4.91"
            | "1.2.840.10008.1.2.4.92"
            | "1.2.840.10008.1.2.4.93"
    )
}

fn is_jpegls_ts(ts_uid: &str) -> bool {
    matches!(ts_uid, "1.2.840.10008.1.2.4.80" | "1.2.840.10008.1.2.4.81")
}

fn is_jxl_ts(ts_uid: &str) -> bool {
    matches!(
        ts_uid,
        "1.2.840.10008.1.2.4.110" | "1.2.840.10008.1.2.4.111" | "1.2.840.10008.1.2.4.112"
    )
}

fn extract_uncompressed_png(
    obj: &dicom_object::DefaultDicomObject,
    ts_uid: &str,
    roi_masks: &[RedactionRect],
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    if is_jpeg2000_ts(ts_uid) {
        return extract_jpeg2000_png(obj, roi_masks, warnings);
    }
    if is_jpegls_ts(ts_uid) {
        return extract_jpegls_png(obj, roi_masks, warnings);
    }
    if is_jxl_ts(ts_uid) {
        return extract_jxl_png(obj, roi_masks, warnings);
    }
    if !is_uncompressed_le_ts(ts_uid) {
        warnings.push(crate::words::format("medical.dicom.warning.compressed", &[("ts_uid", &ts_uid)]));
        return None;
    }

    let rows = obj.element(Tag(0x0028, 0x0010)).ok()?.to_int::<u32>().ok()?;
    let cols = obj.element(Tag(0x0028, 0x0011)).ok()?.to_int::<u32>().ok()?;
    let bits = obj
        .element(Tag(0x0028, 0x0100))
        .ok()
        .and_then(|e| e.to_int::<u32>().ok())
        .unwrap_or(8);
    let samples = obj
        .element(Tag(0x0028, 0x0002))
        .ok()
        .and_then(|e| e.to_int::<u32>().ok())
        .unwrap_or(1);
    let photometric = obj
        .element(Tag(0x0028, 0x0004))
        .ok()
        .and_then(|e| e.to_str().ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "MONOCHROME2".to_string());

    // The one limit of the four paths (`pixels_within`; it was a limit of its own here, a side of 8 Ki, before #369 put the paths under one).
    if !pixels_within(cols, rows, warnings) {
        return None;
    }

    let pixel_elem = obj.element(Tag(0x7FE0, 0x0010)).ok()?;
    let raw = pixel_elem.to_bytes().ok()?;
    let px_count = (rows as usize).checked_mul(cols as usize)?;
    let invert = photometric == "MONOCHROME1";

    let format = if samples == 3 && bits == 8 {
        if raw.len() < px_count.checked_mul(3)? {
            return None;
        }
        RowFormat::Rgb8
    } else if samples == 1 && bits == 8 {
        if raw.len() < px_count {
            return None;
        }
        RowFormat::Gray8 { invert }
    } else if samples == 1 && bits == 16 {
        let needed = px_count.checked_mul(2)?;
        if raw.len() < needed {
            return None;
        }
        let (mut min_v, mut max_v) = (u16::MAX, 0u16);
        for c in raw[..needed].chunks_exact(2) {
            let v = u16::from_le_bytes([c[0], c[1]]);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        RowFormat::Gray16 { min: min_v, span: (max_v.saturating_sub(min_v)).max(1) as f32, invert }
    } else {
        warnings.push(crate::words::format("medical.dicom.warning.pixel-format", &[("samples", &samples), ("bits", &bits)]));
        return None;
    };

    // The picture is written a row at a time, at its own size (a DICOM's pixels are kept whole in the document as a PNG; the one way the app shows a picture, shrunk while it is read at the size
    // shown, does the rest): the rows are made into RGBA, the redactions are painted on them, and each goes to the PNG at once, so the picture is never held whole as RGBA nor as the PNG's raw rows.
    let width = cols as usize;
    Some(encode_png_rows(cols, rows, |y, line| {
        format.fill_row(&raw, y, width, line);
        apply_roi_masks_row(&mut line[1..], y as u32, cols, roi_masks);
    }))
}

/// How the pixels of an uncompressed DICOM become the RGBA of a row.
enum RowFormat {
    Rgb8,
    Gray8 { invert: bool },
    Gray16 { min: u16, span: f32, invert: bool },
}

impl RowFormat {
    /// Row `y` (`width` pixels) as RGBA, appended to `out` (after the PNG filter byte the caller put there).
    fn fill_row(&self, raw: &[u8], y: usize, width: usize, out: &mut Vec<u8>) {
        match *self {
            RowFormat::Rgb8 => {
                for c in raw[y * width * 3..(y + 1) * width * 3].chunks_exact(3) {
                    out.extend_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            RowFormat::Gray8 { invert } => {
                for &v in &raw[y * width..(y + 1) * width] {
                    let g = if invert { 255 - v } else { v };
                    out.extend_from_slice(&[g, g, g, 255]);
                }
            }
            RowFormat::Gray16 { min, span, invert } => {
                for c in raw[y * width * 2..(y + 1) * width * 2].chunks_exact(2) {
                    let v = u16::from_le_bytes([c[0], c[1]]);
                    let norm = (((v - min) as f32 / span) * 255.0).round().clamp(0.0, 255.0) as u8;
                    let g = if invert { 255 - norm } else { norm };
                    out.extend_from_slice(&[g, g, g, 255]);
                }
            }
        }
    }
}

/// The redactions on row `y` of a picture `width` pixels wide (black, opaque).
fn apply_roi_masks_row(row: &mut [u8], y: u32, width: u32, masks: &[RedactionRect]) {
    for mask in masks {
        if y < mask.y || y >= mask.y.saturating_add(mask.height) {
            continue;
        }
        let x0 = mask.x.min(width);
        let x1 = mask.x.saturating_add(mask.width).min(width);
        for x in x0..x1 {
            row[x as usize * 4..x as usize * 4 + 4].copy_from_slice(&[0, 0, 0, 255]);
        }
    }
}

/// Maximum preview side for compressed DICOM syntaxes (JPEG 2000 / JPEG-LS / JPEG XL, #369):
/// standard clinical slices (`<= 2048`, e.g. 512x512 CT/MRI) stay at native resolution, while huge
/// scans (e.g. 8000x8000 / 16000x16000) decode downscaled so peak memory stays bounded even on wasm32 (4 GiB).
const DICOM_COMPRESSED_PREVIEW_MAX_SIDE: u32 = 2048;

/// Memory cap passed to `jxl-oxide`'s `AllocTracker` while rendering horizontal bands (512 MiB, #369).
const JXL_ALLOC_LIMIT: usize = 512 << 20;

/// Horizontal band height (rows) for `jxl-oxide` cropped band rendering (#369).
const JXL_BAND_HEIGHT: u32 = 256;

fn compressed_preview_target(w: u32, h: u32) -> (u32, u32) {
    if w <= DICOM_COMPRESSED_PREVIEW_MAX_SIDE && h <= DICOM_COMPRESSED_PREVIEW_MAX_SIDE {
        return (w, h);
    }
    let long = f64::from(w.max(h));
    let scale = f64::from(DICOM_COMPRESSED_PREVIEW_MAX_SIDE) / long;
    (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1))
}

/// Scale redaction rectangles from `(from_w, from_h)` to `(to_w, to_h)`, rounding outward so redacted PII is never uncovered.
fn scale_roi_masks(masks: &[RedactionRect], from: (u32, u32), to: (u32, u32)) -> Vec<RedactionRect> {
    if from == to || masks.is_empty() || from.0 == 0 || from.1 == 0 {
        return masks.to_vec();
    }
    masks
        .iter()
        .map(|m| {
            let x0 = ((u64::from(m.x) * u64::from(to.0)) / u64::from(from.0)) as u32;
            let x1 = ((u64::from(m.x.saturating_add(m.width)) * u64::from(to.0)).div_ceil(u64::from(from.0))) as u32;
            let y0 = ((u64::from(m.y) * u64::from(to.1)) / u64::from(from.1)) as u32;
            let y1 = ((u64::from(m.y.saturating_add(m.height)) * u64::from(to.1)).div_ceil(u64::from(from.1))) as u32;
            RedactionRect {
                x: x0.min(to.0),
                y: y0.min(to.1),
                width: x1.min(to.0).saturating_sub(x0.min(to.0)),
                height: y1.min(to.1).saturating_sub(y0.min(to.1)),
            }
        })
        .collect()
}

fn fill_j2k_rgba_row(data: &[u8], channels: usize, y: usize, width: usize, out: &mut Vec<u8>) {
    let base = y * width * channels;
    match channels {
        1 => {
            for &g in &data[base..base + width] {
                out.extend_from_slice(&[g, g, g, 255]);
            }
        }
        3 => {
            for chunk in data[base..base + width * 3].chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
        }
        _ => {
            out.extend_from_slice(&data[base..base + width * 4]);
        }
    }
}

fn extract_jpeg2000_png(
    obj: &dicom_object::DefaultDicomObject,
    roi_masks: &[RedactionRect],
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    let Some(j2k_bytes) = read_encapsulated_or_raw_pixel_bytes(obj) else {
        warnings.push(crate::words::text("medical.dicom.warning.j2k-unreadable"));
        return None;
    };

    // The size the code stream declares (its SIZ), checked before anything is decoded.
    let Some((w, h)) = j2k_declared_size(&j2k_bytes) else {
        warnings.push(crate::words::text("medical.dicom.warning.j2k-unreadable"));
        return None;
    };
    if !pixels_within(w, h, warnings) {
        return None;
    }
    // Hint `hayro-jpeg2000` to skip high-frequency DWT levels before IDWT when larger than `DICOM_COMPRESSED_PREVIEW_MAX_SIDE` (#369).
    let dwt_hint = (w > DICOM_COMPRESSED_PREVIEW_MAX_SIDE || h > DICOM_COMPRESSED_PREVIEW_MAX_SIDE)
        .then_some((DICOM_COMPRESSED_PREVIEW_MAX_SIDE / 2 + 1, DICOM_COMPRESSED_PREVIEW_MAX_SIDE / 2 + 1));
    let decoded = match j2k_rs::decode_to_fit(&j2k_bytes, dwt_hint) {
        Ok(d) => d,
        Err(e) => {
            warnings.push(crate::words::format("medical.dicom.warning.j2k-decode", &[("error", &e)]));
            return None;
        }
    };
    if !matches!(decoded.channels, 1 | 3 | 4) {
        warnings.push(crate::words::plural("medical.dicom.warning.j2k-channels", decoded.channels as u64, &[("count", &decoded.channels)]));
        return None;
    }
    let ch = usize::from(decoded.channels);
    let px_count = (decoded.width as usize).checked_mul(decoded.height as usize)?;
    let needed = px_count.checked_mul(ch)?;
    if decoded.data.len() < needed {
        warnings.push(crate::words::text("medical.dicom.warning.pixels-short"));
        return None;
    }
    let dec_w = decoded.width;
    let dec_h = decoded.height;
    let (out_w, out_h) = compressed_preview_target(dec_w, dec_h);
    let masks = scale_roi_masks(roi_masks, (w, h), (out_w, out_h));
    if out_w < dec_w || out_h < dec_h {
        // Fallback shrink when the codestream had 0 DWT decomposition levels and could not skip levels.
        let mut shrinker = ibis_pixels::Shrinker::new(dec_w as usize, dec_h as usize, out_w as usize, out_h as usize);
        // limit-ok: one scanline of width passed `pixels_within` (image_limit::within) above
        let mut row = Vec::with_capacity(dec_w as usize * 4);
        for y in 0..dec_h as usize {
            row.clear();
            fill_j2k_rgba_row(&decoded.data, ch, y, dec_w as usize, &mut row);
            shrinker.push_row(&row);
        }
        let shrunk = shrinker.finish();
        let stride = out_w as usize * 4;
        let raw = shrunk.as_raw();
        return Some(encode_png_rows(out_w, out_h, |y, line| {
            line.extend_from_slice(&raw[y * stride..(y + 1) * stride]);
            apply_roi_masks_row(&mut line[1..], y as u32, out_w, &masks);
        }));
    }
    // Stream directly from decoded samples into PNG rows without allocating a second full-image RGBA buffer.
    Some(encode_png_rows(dec_w, dec_h, |y, line| {
        fill_j2k_rgba_row(&decoded.data, ch, y, dec_w as usize, line);
        apply_roi_masks_row(&mut line[1..], y as u32, dec_w, &masks);
    }))
}

fn read_encapsulated_or_raw_pixel_bytes(obj: &dicom_object::DefaultDicomObject) -> Option<Vec<u8>> {
    let pixel_elem = obj.element(Tag(0x7FE0, 0x0010)).ok()?;
    if let Some(frags) = pixel_elem.fragments() {
        let mut combined = Vec::new();
        for frag in frags {
            combined.extend_from_slice(frag);
        }
        Some(combined)
    } else if let Ok(raw) = pixel_elem.to_bytes() {
        Some(raw.into_owned())
    } else {
        None
    }
}

fn extract_jpegls_png(
    obj: &dicom_object::DefaultDicomObject,
    roi_masks: &[RedactionRect],
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    let Some(jls_bytes) = read_encapsulated_or_raw_pixel_bytes(obj) else {
        warnings.push(crate::words::text("medical.dicom.warning.jls-unreadable"));
        return None;
    };
    // The size the code stream declares (its SOF55), checked before anything is decoded.
    let Some((orig_w, orig_h)) = jls_declared_size(&jls_bytes) else {
        warnings.push(crate::words::text("medical.dicom.warning.jls-unreadable"));
        return None;
    };
    if !pixels_within(orig_w, orig_h, warnings) {
        return None;
    }
    let (out_w, out_h) = compressed_preview_target(orig_w, orig_h);
    let masks = scale_roi_masks(roi_masks, (orig_w, orig_h), (out_w, out_h));
    let shrink = out_w < orig_w || out_h < orig_h;
    let mut shrinker = shrink.then(|| ibis_pixels::Shrinker::new(orig_w as usize, orig_h as usize, out_w as usize, out_h as usize));
    let mut png_writer = (!shrink).then(|| PngRowWriter::new(orig_w, orig_h));
    // limit-ok: one filtered PNG scanline of width passed `pixels_within` (image_limit::within) above
    let mut filtered_row = (!shrink).then(|| Vec::with_capacity(orig_w as usize * 4 + 1));

    // Stream 2-row JPEG-LS scanlines straight into `Shrinker` (or `PngRowWriter` when <= 2048) without full-image sample/RGBA allocation (#369 Stage 2).
    if let Err(e) = crate::jpegls_stream::decode_jpegls_rows(&jls_bytes, |_hdr, y, rgba_row| {
        if let Some(sh) = shrinker.as_mut() {
            sh.push_row(rgba_row);
        } else if let (Some(writer), Some(buf)) = (png_writer.as_mut(), filtered_row.as_mut()) {
            buf.clear();
            buf.push(0);
            buf.extend_from_slice(rgba_row);
            apply_roi_masks_row(&mut buf[1..], y, orig_w, &masks);
            writer.push_filtered_row(buf);
        }
    }) {
        warnings.push(crate::words::format("medical.dicom.warning.jls-decode", &[("error", &e)]));
        return None;
    }

    if let Some(sh) = shrinker {
        let shrunk = sh.finish();
        let stride = out_w as usize * 4;
        let raw = shrunk.as_raw();
        return Some(encode_png_rows(out_w, out_h, |y, line| {
            line.extend_from_slice(&raw[y * stride..(y + 1) * stride]);
            apply_roi_masks_row(&mut line[1..], y as u32, out_w, &masks);
        }));
    }
    Some(png_writer.expect("native JPEG-LS writer").finish())
}

fn fill_jxl_rgba_row(buf: &[f32], ch: usize, y: usize, width: usize, out: &mut Vec<u8>) {
    let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
    let base = y * width * ch;
    match ch {
        1 => {
            for &v in &buf[base..base + width] {
                let g = to_u8(v);
                out.extend_from_slice(&[g, g, g, 255]);
            }
        }
        3 => {
            for px in buf[base..base + width * 3].chunks_exact(3) {
                out.extend_from_slice(&[to_u8(px[0]), to_u8(px[1]), to_u8(px[2]), 255]);
            }
        }
        _ => {
            for px in buf[base..base + width * 4].chunks_exact(4) {
                out.extend_from_slice(&[to_u8(px[0]), to_u8(px[1]), to_u8(px[2]), to_u8(px[3])]);
            }
        }
    }
}

fn extract_jxl_png(
    obj: &dicom_object::DefaultDicomObject,
    roi_masks: &[RedactionRect],
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    let Some(jxl_bytes) = read_encapsulated_or_raw_pixel_bytes(obj) else {
        warnings.push(crate::words::text("medical.dicom.warning.jxl-unreadable"));
        return None;
    };
    let tracker = jxl_oxide::AllocTracker::with_limit(JXL_ALLOC_LIMIT);
    let mut image = match jxl_oxide::JxlImage::builder().alloc_tracker(tracker).read(Cursor::new(&jxl_bytes)) {
        Ok(img) => img,
        Err(e) => {
            warnings.push(crate::words::format("medical.dicom.warning.jxl-header", &[("error", &e)]));
            return None;
        }
    };
    let (orig_w, orig_h) = (image.width(), image.height());
    // The size the header declares, checked before a frame is rendered.
    if !pixels_within(orig_w, orig_h, warnings) {
        return None;
    }
    let (out_w, out_h) = compressed_preview_target(orig_w, orig_h);
    let masks = scale_roi_masks(roi_masks, (orig_w, orig_h), (out_w, out_h));
    let shrink = out_w < orig_w || out_h < orig_h;
    let mut shrinker = shrink.then(|| ibis_pixels::Shrinker::new(orig_w as usize, orig_h as usize, out_w as usize, out_h as usize));
    let mut png_writer = (!shrink).then(|| PngRowWriter::new(orig_w, orig_h));
    // limit-ok: one scanline of width passed `pixels_within` (image_limit::within) above
    let mut row = Vec::with_capacity(orig_w as usize * 4 + 1);

    // Render in horizontal bands via `CropInfo` so we never hold a full-frame `f32` or RGBA buffer (#369).
    let mut y0 = 0u32;
    while y0 < orig_h {
        let band_h = JXL_BAND_HEIGHT.min(orig_h - y0);
        image.set_image_region(jxl_oxide::CropInfo { left: 0, top: y0, width: orig_w, height: band_h });
        let render = match image.render_frame_cropped(0) {
            Ok(r) => r,
            Err(e) => {
                warnings.push(crate::words::format("medical.dicom.warning.jxl-frame", &[("error", &e)]));
                return None;
            }
        };
        let fb = render.image_all_channels();
        let ch = fb.channels();
        if !matches!(ch, 1 | 3 | 4) {
            warnings.push(crate::words::plural("medical.dicom.warning.jxl-channels", ch as u64, &[("count", &ch)]));
            return None;
        }
        let bw = fb.width();
        let bh = fb.height();
        let buf = fb.buf();
        if bw != orig_w as usize || bh != band_h as usize || buf.len() < bw * bh * ch {
            warnings.push(crate::words::text("medical.dicom.warning.pixels-short"));
            return None;
        }
        for ly in 0..band_h as usize {
            if let Some(sh) = shrinker.as_mut() {
                row.clear();
                fill_jxl_rgba_row(buf, ch, ly, bw, &mut row);
                sh.push_row(&row);
            } else if let Some(writer) = png_writer.as_mut() {
                row.clear();
                row.push(0);
                fill_jxl_rgba_row(buf, ch, ly, bw, &mut row);
                apply_roi_masks_row(&mut row[1..], y0 + ly as u32, orig_w, &masks);
                writer.push_filtered_row(&row);
            }
        }
        y0 += band_h;
    }

    if let Some(sh) = shrinker {
        let shrunk = sh.finish();
        let stride = out_w as usize * 4;
        let raw = shrunk.as_raw();
        return Some(encode_png_rows(out_w, out_h, |y, line| {
            line.extend_from_slice(&raw[y * stride..(y + 1) * stride]);
            apply_roi_masks_row(&mut line[1..], y as u32, out_w, &masks);
        }));
    }
    Some(png_writer.expect("native JXL writer").finish())
}

/// Anonymize a DICOM file in memory and embed its PNG preview directly onto a
/// PowerPoint slide (`slide_idx`) as a [`ShapeKind::Picture`] shape, returning
/// the extracted [`DicomNonDiagnosticAsset`].
pub fn embed_dicom_into_pptx_slide(
    presentation: &mut ibis_doc_model::Presentation,
    slide_idx: usize,
    dcm_bytes: &[u8],
    profile: &DicomAnonymizationProfile,
) -> Result<DicomNonDiagnosticAsset, Error> {
    use ibis_doc_model::{EMU_PER_POINT, EmuRect, MediaFormat, Picture, Shape, ShapeKind};

    let asset = anonymize_and_extract(dcm_bytes, profile)?;
    let Some(png) = asset.png_bytes.clone() else {
        return Err(Error::new(
            "この DICOM ファイルからはプレビュー PNG を生成できないため、スライドへ埋め込めませんでした",
        ));
    };
    if slide_idx >= presentation.slides.len() {
        return Err(Error::new(format!(
            "スライド番号 {slide_idx} が範囲外です（総スライド数: {}）",
            presentation.slides.len()
        )));
    }
    let media_id = presentation.add_media(MediaFormat::Png, png);
    let shape_id = presentation.new_shape_id();
    let mut pic = Picture::new(media_id);
    pic.name = "DICOM Anonymized Asset".to_string();
    pic.alt_text.description =
        "Non-diagnostic anonymized DICOM asset (PII tags stripped in memory)".to_string();

    let frame = EmuRect::new(
        72 * EMU_PER_POINT,
        72 * EMU_PER_POINT,
        360 * EMU_PER_POINT,
        360 * EMU_PER_POINT,
    );
    presentation.slides[slide_idx]
        .shapes
        .push(Shape::new(shape_id, frame, ShapeKind::Picture(pic)));
    Ok(asset)
}

/// Anonymize a DICOM file in memory and append its non-diagnostic Markdown
/// blocks (disclaimer, anonymized PNG preview, imaging parameter table) into an
/// existing Word (`FlowDocument`) presentation.
pub fn embed_dicom_into_docx_flow(
    presentation: &mut ibis_doc_model::Presentation,
    dcm_bytes: &[u8],
    profile: &DicomAnonymizationProfile,
) -> Result<DicomNonDiagnosticAsset, Error> {
    let asset = anonymize_and_extract(dcm_bytes, profile)?;
    let md = format_asset_markdown(&asset);
    let parsed = crate::markdown::open_markdown(md.into_bytes())?;
    let Some(new_flow) = parsed.presentation.flow else {
        return Err(Error::new("DICOM ブロックの DOCX 変換に失敗しました"));
    };
    if let Some(existing_flow) = presentation.flow.as_mut() {
        std::sync::Arc::make_mut(existing_flow)
            .body
            .extend(new_flow.body.iter().cloned());
    } else {
        presentation.flow = Some(new_flow);
    }
    Ok(asset)
}

/// Whether a picture of `width` x `height` is inside the app's one limit of pixels (`image_limit`, #350): the check of the four paths, made on the size the code stream declares
/// before it is decoded (#369). Outside it, the reason goes into `warnings`.
fn pixels_within(width: u32, height: u32, warnings: &mut Vec<String>) -> bool {
    // K0298: stays: the DICOM previews are made by their own decoders, and a code stream (or pixels) that says a size over the limit cannot be told from a bomb before it is decoded;
    // the medical tests (limits_dicom T06) keep this one check on the four paths.
    let ok = crate::image_limit::within(width, height);
    if !ok {
        warnings.push(crate::words::text("medical.dicom.warning.size"));
    }
    ok
}

/// The size a JPEG 2000 code stream declares (bare or in a JP2 file): its SIZ marker segment (ISO/IEC 15444-1 A.5.1: Lsiz, Rsiz, Xsiz, Ysiz, XOsiz, YOsiz as 16- and 32-bit
/// big-endian numbers after the marker FF51, which follows the start of the code stream FF4F), the image area Xsiz - XOsiz by Ysiz - YOsiz.
pub(crate) fn j2k_declared_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let soc = bytes.windows(4).position(|w| w == [0xFF, 0x4F, 0xFF, 0x51])?;
    let siz = soc + 2;
    let be32 = |at: usize| -> Option<u32> { Some(u32::from_be_bytes(bytes.get(siz + at..siz + at + 4)?.try_into().ok()?)) };
    Some((be32(6)?.checked_sub(be32(14)?)?, be32(10)?.checked_sub(be32(18)?)?))
}

/// The size a JPEG-LS code stream declares: its SOF55 marker segment (FFF7, ISO/IEC 14495-1 C.2.2: Lf, P, Y, X as 16- and 8-bit big-endian numbers), X by Y. A side of 0 (left to a
/// later segment) is given as 0, which the limit refuses.
pub(crate) fn jls_declared_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let sof = bytes.windows(2).position(|w| w == [0xFF, 0xF7])?;
    let be16 = |at: usize| -> Option<u32> { Some(u32::from(u16::from_be_bytes(bytes.get(sof + at..sof + at + 2)?.try_into().ok()?))) };
    Some((be16(7)?, be16(5)?))
}

#[cfg(test)]
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8], warnings: &mut Vec<String>) -> Option<Vec<u8>> {
    let needed = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
    if !needed.is_some_and(|n| rgba.len() >= n) {
        warnings.push(crate::words::text("medical.dicom.warning.pixels-short"));
        return None;
    }
    Some(encode_rgba_png_whole(width, height, rgba))
}

#[cfg(test)]
fn encode_rgba_png_whole(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = width as usize * 4;
    encode_png_rows(width, height, |y, line| line.extend_from_slice(&rgba[y * stride..(y + 1) * stride]))
}

/// Streaming RGBA PNG writer: compresses scanlines on the fly in 64 KiB IDAT chunks without holding raw scanlines.
struct PngRowWriter {
    png: Vec<u8>,
    compressor: miniz_oxide::deflate::core::CompressorOxide,
    out: Vec<u8>,
    pending: Vec<u8>,
}

impl PngRowWriter {
    const CHUNK: usize = 64 * 1024;

    fn new(width: u32, height: u32) -> Self {
        use miniz_oxide::deflate::core::{CompressorOxide, create_comp_flags_from_zip_params};
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&height.to_be_bytes());
        ihdr[8] = 8; // bit depth
        ihdr[9] = 6; // color type RGBA
        write_png_chunk(&mut png, b"IHDR", &ihdr);
        Self {
            png,
            compressor: CompressorOxide::new(create_comp_flags_from_zip_params(6, 15, 0)),
            out: vec![0u8; Self::CHUNK],
            pending: Vec::new(),
        }
    }

    fn feed(&mut self, input: &[u8], flush: miniz_oxide::deflate::core::TDEFLFlush) {
        use miniz_oxide::deflate::core::{TDEFLFlush, TDEFLStatus, compress};
        let mut at = 0;
        loop {
            let (status, used, made) = compress(&mut self.compressor, &input[at..], &mut self.out, flush);
            at += used;
            self.pending.extend_from_slice(&self.out[..made]);
            if self.pending.len() >= Self::CHUNK {
                write_png_chunk(&mut self.png, b"IDAT", &self.pending);
                self.pending.clear();
            }
            let done = if flush == TDEFLFlush::Finish {
                status == TDEFLStatus::Done
            } else {
                at >= input.len() && made < self.out.len()
            };
            if done || matches!(status, TDEFLStatus::BadParam | TDEFLStatus::PutBufFailed) {
                break;
            }
        }
    }

    fn push_filtered_row(&mut self, filtered_row: &[u8]) {
        self.feed(filtered_row, miniz_oxide::deflate::core::TDEFLFlush::None);
    }

    fn finish(mut self) -> Vec<u8> {
        self.feed(&[], miniz_oxide::deflate::core::TDEFLFlush::Finish);
        if !self.pending.is_empty() {
            write_png_chunk(&mut self.png, b"IDAT", &self.pending);
        }
        write_png_chunk(&mut self.png, b"IEND", &[]);
        self.png
    }
}

/// An RGBA PNG written a row at a time: `row(y, line)` appends the RGBA of row `y` (`width` x 4 bytes) to `line`, which starts with the filter byte (0, none). The rows are compressed as they
/// come (miniz's streaming compressor) and written in IDAT chunks of 64 KiB, so what is held is the row, the compressor and the PNG itself, never the picture's raw scanlines.
fn encode_png_rows(width: u32, height: u32, mut row: impl FnMut(usize, &mut Vec<u8>)) -> Vec<u8> {
    let mut writer = PngRowWriter::new(width, height);
    // limit-ok: one scanline of width passed `pixels_within` (image_limit::within) above
    let mut line = Vec::with_capacity(width as usize * 4 + 1);
    for y in 0..height as usize {
        line.clear();
        line.push(0); // filter type 0 (None)
        row(y, &mut line);
        writer.push_filtered_row(&line);
    }
    writer.finish()
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    // limit-ok: no more than the pixels `pixels_within` (image_limit::within) let through before the decoding
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(tag);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use dicom_core::{PrimitiveValue, VR};
    use dicom_object::StandardDataDictionary;
    use dicom_object::mem::{InMemDicomObject, InMemElement};
    use dicom_object::meta::FileMetaTableBuilder;

    fn build_synthetic_dicom(ts_uid: &str, with_pixels: bool) -> Vec<u8> {
        let mut obj = InMemDicomObject::new_empty_with_dict(StandardDataDictionary);
        // Patient-identifying tags (should be stripped)
        obj.put(InMemElement::new(
            Tag(0x0010, 0x0010),
            VR::PN,
            "YAMADA^TARO",
        ));
        obj.put(InMemElement::new(
            Tag(0x0010, 0x0020),
            VR::LO,
            "PAT-999999",
        ));
        obj.put(InMemElement::new(
            Tag(0x0008, 0x0080),
            VR::LO,
            "SYNTHETIC TEST HOSPITAL",
        ));
        // Non-identifying imaging parameters (should be kept)
        obj.put(InMemElement::new(Tag(0x0008, 0x0060), VR::CS, "CT"));
        obj.put(InMemElement::new(Tag(0x0018, 0x0060), VR::DS, "120"));
        obj.put(InMemElement::new(
            Tag(0x0028, 0x0002),
            VR::US,
            PrimitiveValue::from(1u16),
        ));
        obj.put(InMemElement::new(
            Tag(0x0028, 0x0004),
            VR::CS,
            "MONOCHROME2",
        ));
        obj.put(InMemElement::new(
            Tag(0x0028, 0x0010),
            VR::US,
            PrimitiveValue::from(4u16),
        ));
        obj.put(InMemElement::new(
            Tag(0x0028, 0x0011),
            VR::US,
            PrimitiveValue::from(4u16),
        ));
        obj.put(InMemElement::new(
            Tag(0x0028, 0x0100),
            VR::US,
            PrimitiveValue::from(8u16),
        ));
        if with_pixels {
            let pixels: Vec<u8> = (0u8..16).map(|i| i * 16).collect();
            obj.put(InMemElement::new(
                Tag(0x7FE0, 0x0010),
                VR::OB,
                PrimitiveValue::U8(pixels.into()),
            ));
        }

        let file_obj = obj
            .with_meta(
                FileMetaTableBuilder::new()
                    .transfer_syntax(ts_uid)
                    .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
                    .media_storage_sop_instance_uid("1.2.3.4.5.6.7.8.9"),
            )
            .expect("with_meta");
        let mut out = Vec::new();
        file_obj.write_all(&mut out).expect("write_all");
        out
    }

    /// #369 T08: the pixels made into a PNG may be fewer or more than the size says (a decoder that gave less than it declared): no panic; fewer give no PNG and a reason, more
    /// are cut to the size.
    #[test]
    fn a_png_written_row_by_row_decodes_to_the_rows_given() {
        // 300 x 70: a row of every kind of byte.
        let (w, h) = (300u32, 70u32);
        let rgba: Vec<u8> = (0..(w * h * 4) as usize).map(|i| ((i * 7 + i / 300) % 256) as u8).collect();
        let png = encode_rgba_png_whole(w, h, &rgba);
        let back = image::load_from_memory(&png).expect("a PNG").to_rgba8();
        assert_eq!((back.width(), back.height()), (w, h));
        assert_eq!(back.as_raw(), &rgba);
        // Pixels that do not compress (the compressor's output is bigger than one chunk): IDAT chunks of 64 KiB, still one PNG.
        let (w, h) = (900u32, 300u32);
        let mut state = 12345u32;
        let noise: Vec<u8> = (0..(w * h * 4) as usize).map(|_| { state = state.wrapping_mul(1664525).wrapping_add(1013904223); (state >> 24) as u8 }).collect();
        let png = encode_rgba_png_whole(w, h, &noise);
        assert!(png.len() > 128 * 1024);
        assert_eq!(image::load_from_memory(&png).expect("a PNG").to_rgba8().as_raw(), &noise);
    }

    #[test]
    fn issue369_t08_short_or_long_pixels_never_panic() {
        for (w, h) in [(3u32, 2u32), (1, 1), (5, 4)] {
            let exact = (w * h * 4) as usize;
            for len in [exact, exact - 1, exact / 2, 0, exact + 1, exact + 4] {
                let mut warnings = Vec::new();
                let png = encode_rgba_png(w, h, &vec![7u8; len], &mut warnings);
                if len >= exact {
                    let png = png.unwrap_or_else(|| panic!("{w} x {h}, {len} bytes: a PNG"));
                    assert_eq!(png_size(&png), Some((w, h)), "{w} x {h}, {len} bytes: the declared size");
                } else {
                    assert!(png.is_none() && !warnings.is_empty(), "{w} x {h}, {len} bytes: no PNG, a reason");
                }
            }
        }
        // The declared sizes of the two code streams' headers.
        assert_eq!(j2k_declared_size(&[0xFF, 0x4F, 0xFF, 0x51, 0, 41, 0, 0, 0, 0, 0, 9, 0, 0, 0, 7, 0, 0, 0, 1, 0, 0, 0, 2]), Some((8, 5)));
        assert_eq!(j2k_declared_size(&[0xFF, 0x4F, 0xFF, 0x51, 0, 41]), None, "a cut SIZ");
        assert_eq!(jls_declared_size(&[0xFF, 0xD8, 0xFF, 0xF7, 0, 11, 8, 0x01, 0x00, 0x02, 0x00]), Some((512, 256)));
    }

    #[test]
    fn anonymizes_pii_and_extracts_png_and_markdown() {
        let dcm = build_synthetic_dicom("1.2.840.10008.1.2.1", true);
        assert!(is_dicom(&dcm));
        assert!(!is_dicom(b"NOT A DICOM"));

        let asset = anonymize_and_extract(&dcm, &DicomAnonymizationProfile::default())
            .expect("anonymize_and_extract");
        assert!(asset.stripped_tags.contains(&"PatientName".to_string()));
        assert!(asset.stripped_tags.contains(&"PatientID".to_string()));
        assert!(asset.stripped_tags.contains(&"InstitutionName".to_string()));

        // Re-read anonymized_dcm and verify PII is completely absent.
        let reloaded = from_reader(Cursor::new(&asset.anonymized_dcm)).expect("reload");
        assert!(reloaded.element(Tag(0x0010, 0x0010)).is_err());
        assert!(reloaded.element(Tag(0x0010, 0x0020)).is_err());
        assert!(reloaded.element(Tag(0x0008, 0x0080)).is_err());
        assert_eq!(
            reloaded
                .element(Tag(0x0008, 0x0060))
                .unwrap()
                .to_str()
                .unwrap()
                .trim(),
            "CT"
        );

        let png = asset.png_bytes.expect("should decode uncompressed 8-bit PNG");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        let md = input_to_markdown(&dcm).unwrap().unwrap();
        assert!(!md.contains("YAMADA"));
        assert!(!md.contains("PAT-999999"));
        assert!(!md.contains("SYNTHETIC TEST HOSPITAL"));
        assert!(md.contains("data:image/png;base64,"));
        assert!(md.contains("CT"));

        let opened = crate::markdown::open_markdown(md.into_bytes()).expect("open_markdown");
        assert!(opened.presentation.flow.is_some());
    }

    #[test]
    fn decodes_jpeg2000_dicom_in_pure_rust_and_falls_back_for_unsupported_ts() {
        // 1. JPEG 2000 Lossless (1.2.840.10008.1.2.4.90) encoded with j2k_rs
        let pixels: Vec<u8> = (0u8..16).map(|i| i * 16).collect();
        let j2k = j2k_rs::encode_j2k(
            &pixels,
            4,
            4,
            j2k_rs::PixelFormat::Gray8,
            &j2k_rs::EncodeOptions::default(),
        )
        .expect("encode_j2k");

        let mut obj = InMemDicomObject::new_empty_with_dict(StandardDataDictionary);
        obj.put(InMemElement::new(Tag(0x0010, 0x0010), VR::PN, "J2K^PATIENT"));
        obj.put(InMemElement::new(Tag(0x0008, 0x0060), VR::CS, "CT"));
        obj.put(InMemElement::new(Tag(0x0028, 0x0002), VR::US, PrimitiveValue::from(1u16)));
        obj.put(InMemElement::new(Tag(0x0028, 0x0010), VR::US, PrimitiveValue::from(4u16)));
        obj.put(InMemElement::new(Tag(0x0028, 0x0011), VR::US, PrimitiveValue::from(4u16)));
        obj.put(InMemElement::new(Tag(0x0028, 0x0100), VR::US, PrimitiveValue::from(8u16)));
        obj.put(InMemElement::new(
            Tag(0x7FE0, 0x0010),
            VR::OB,
            dicom_core::value::PixelFragmentSequence::new(vec![], vec![j2k]),
        ));
        let file_obj = obj
            .with_meta(
                FileMetaTableBuilder::new()
                    .transfer_syntax("1.2.840.10008.1.2.4.90")
                    .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
                    .media_storage_sop_instance_uid("1.2.3.4.5.6.7.8.90"),
            )
            .unwrap();
        let mut j2k_dcm = Vec::new();
        file_obj.write_all(&mut j2k_dcm).unwrap();

        let asset = anonymize_and_extract(&j2k_dcm, &DicomAnonymizationProfile::default())
            .expect("should decode JPEG 2000 DICOM");
        assert!(asset.stripped_tags.contains(&"PatientName".to_string()));
        let png = asset.png_bytes.expect("should produce PNG from JPEG 2000 DICOM");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. JPEG-LS Lossless (1.2.840.10008.1.2.4.80) encoded with pure_jpegls
        let jls_samples: Vec<u16> = (0u16..16).map(|i| i * 16).collect();
        let mut jls = Vec::new();
        jpegls::encode_image(&jls_samples, 4, 4, 1, &jpegls::EncodeOptions::default(), &mut jls)
            .expect("encode jpegls");
        let mut obj_jls = InMemDicomObject::new_empty_with_dict(StandardDataDictionary);
        obj_jls.put(InMemElement::new(Tag(0x0010, 0x0010), VR::PN, "JLS^PATIENT"));
        obj_jls.put(InMemElement::new(Tag(0x0008, 0x0060), VR::CS, "CT"));
        obj_jls.put(InMemElement::new(
            Tag(0x7FE0, 0x0010),
            VR::OB,
            dicom_core::value::PixelFragmentSequence::new(Vec::<u32>::new(), vec![jls]),
        ));
        let mut jls_dcm = Vec::new();
        obj_jls
            .with_meta(
                FileMetaTableBuilder::new()
                    .transfer_syntax("1.2.840.10008.1.2.4.80")
                    .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.2")
                    .media_storage_sop_instance_uid("1.2.3.4.5.6.7.8.80"),
            )
            .unwrap()
            .write_all(&mut jls_dcm)
            .unwrap();
        let asset_jls = anonymize_and_extract(&jls_dcm, &DicomAnonymizationProfile::default())
            .expect("should decode JPEG-LS DICOM");
        assert!(asset_jls.stripped_tags.contains(&"PatientName".to_string()));
        assert!(asset_jls.png_bytes.expect("JPEG-LS PNG").starts_with(b"\x89PNG\r\n\x1a\n"));

        // 3. JPEG-XL Lossless (1.2.840.10008.1.2.4.110) decoded with jxl-oxide
        let minimal_jxl: Vec<u8> = vec![
            0xff, 0x0a, 0x30, 0x54, 0x10, 0x09, 0x08, 0x06, 0x01, 0x00, 0x78, 0x00,
            0x4b, 0x38, 0x41, 0x3c, 0xb6, 0x3a, 0x51, 0xfe, 0x00, 0x47, 0x1e, 0xa0,
            0x85, 0xb8, 0x27, 0x1a, 0x48, 0x45, 0x84, 0x1b, 0x71, 0x4f, 0xa8, 0x3e,
            0x8e, 0x30, 0x03, 0x92, 0x84, 0x01,
        ];
        let mut obj_jxl = InMemDicomObject::new_empty_with_dict(StandardDataDictionary);
        obj_jxl.put(InMemElement::new(Tag(0x0010, 0x0010), VR::PN, "JXL^PATIENT"));
        obj_jxl.put(InMemElement::new(Tag(0x0008, 0x0060), VR::CS, "MR"));
        obj_jxl.put(InMemElement::new(
            Tag(0x7FE0, 0x0010),
            VR::OB,
            dicom_core::value::PixelFragmentSequence::new(Vec::<u32>::new(), vec![minimal_jxl]),
        ));
        let mut jxl_dcm = Vec::new();
        obj_jxl
            .with_meta(
                FileMetaTableBuilder::new()
                    .transfer_syntax("1.2.840.10008.1.2.4.110")
                    .media_storage_sop_class_uid("1.2.840.10008.5.1.4.1.1.4")
                    .media_storage_sop_instance_uid("1.2.3.4.5.6.7.8.110"),
            )
            .unwrap()
            .write_all(&mut jxl_dcm)
            .unwrap();
        let asset_jxl = anonymize_and_extract(&jxl_dcm, &DicomAnonymizationProfile::default())
            .expect("should decode JPEG-XL DICOM");
        assert!(asset_jxl.stripped_tags.contains(&"PatientName".to_string()));
        assert!(asset_jxl.png_bytes.expect("JPEG-XL PNG").starts_with(b"\x89PNG\r\n\x1a\n"));

        // 4. Unsupported compressed syntax (MPEG2 1.2.840.10008.1.2.4.100)
        let dcm = build_synthetic_dicom("1.2.840.10008.1.2.4.100", false);
        let asset = anonymize_and_extract(&dcm, &DicomAnonymizationProfile::default())
            .expect("should succeed with metadata fallback");
        assert!(asset.png_bytes.is_none());
        assert!(!asset.warnings.is_empty());
        assert!(asset.stripped_tags.contains(&"PatientName".to_string()));
    }

    #[test]
    fn json_profile_roi_mask_and_direct_pptx_docx_embedding() {
        let profile = DicomAnonymizationProfile::from_json_str(
            r#"{"strip_dates": true, "extra_strip_tags": ["0008,1030"], "roi_masks": [{"x": 0, "y": 0, "width": 2, "height": 2}]}"#,
        )
        .expect("from_json_str");
        assert!(profile.extra_strip_tags.contains(&Tag(0x0008, 0x1030)));
        assert_eq!(profile.roi_masks.len(), 1);

        let dcm = build_synthetic_dicom("1.2.840.10008.1.2.1", true);

        // Embed directly into a blank PPTX slide
        let blank_pptx = crate::blank::blank_file(crate::Kind::Presentation).unwrap();
        let mut pptx = crate::save::open(blank_pptx).unwrap();
        let before_shapes = pptx.presentation.slides[0].shapes.len();
        embed_dicom_into_pptx_slide(&mut pptx.presentation, 0, &dcm, &profile)
            .expect("embed into pptx");
        assert_eq!(pptx.presentation.slides[0].shapes.len(), before_shapes + 1);
        assert!(matches!(
            pptx.presentation.slides[0].shapes.last().unwrap().kind,
            ibis_doc_model::ShapeKind::Picture(_)
        ));

        // Embed directly into a blank DOCX flow
        let blank_docx = crate::blank::blank_file(crate::Kind::Document).unwrap();
        let mut docx = crate::save::open(blank_docx).unwrap();
        embed_dicom_into_docx_flow(&mut docx.presentation, &dcm, &profile)
            .expect("embed into docx");
        assert!(docx.presentation.flow.as_ref().unwrap().body.len() > 2);
    }
}

#[cfg(test)]
mod profile_file_tests {
    use super::*;

    /// A profile file names only what it sets; the three ways of writing a tag are read; what is no tag is named; a file that is no
    /// object, no JSON or no text is refused (GitHub issue #246, the dialog's 読み込む…).
    #[test]
    fn a_profile_file_says_what_it_names_and_refuses_what_is_no_profile() {
        let read = DicomAnonymizationProfile::from_json_bytes(b"{}").expect("{}");
        assert!(!read.names_dates && read.profile.extra_strip_tags.is_empty() && read.profile.roi_masks.is_empty());
        let read = DicomAnonymizationProfile::from_json_bytes(
            "\u{FEFF}{\"strip_dates\": false, \"extra_strip_tags\": [\"0008,0060\", \"(0008,1030)\", \"00081040\", \"zzzz\", 7], \"roi_masks\": [{\"x\": 1, \"y\": 2, \"width\": 3, \"height\": 4}, {\"x\": 0, \"y\": 0, \"width\": 0, \"height\": 5}, {\"x\": -10, \"y\": 0, \"width\": 10, \"height\": 10}, {\"x\": \"bad\", \"y\": 0, \"width\": 10, \"height\": 10}]}"
                .as_bytes(),
        )
        .expect("a profile with a byte order mark");
        assert!(read.names_dates && !read.profile.strip_dates);
        assert_eq!(read.profile.extra_strip_tags, vec![Tag(0x0008, 0x0060), Tag(0x0008, 0x1030), Tag(0x0008, 0x1040)]);
        assert_eq!(read.unreadable_tags, vec!["zzzz".to_string(), "7".to_string()]);
        assert_eq!(read.profile.roi_masks, vec![RedactionRect { x: 1, y: 2, width: 3, height: 4 }]);
        for bad in [&b"[1, 2]"[..], b"{\"strip_dates\": tru", &[0x89, b'P', b'N', b'G', 0, 0xff, 0xfe, 1], b"\"text\""] {
            assert!(DicomAnonymizationProfile::from_json_bytes(bad).is_err(), "{bad:?} is no profile");
        }
    }

    #[test]
    fn an_area_is_cut_to_the_picture() {
        let size = (64, 48);
        assert_eq!(RedactionRect { x: 60, y: 40, width: 20, height: 20 }.clipped_to(size), Some(RedactionRect { x: 60, y: 40, width: 4, height: 8 }));
        assert_eq!(RedactionRect { x: 100, y: 100, width: 5, height: 5 }.clipped_to(size), None);
        assert_eq!(RedactionRect { x: 0, y: 0, width: 0, height: 5 }.clipped_to(size), None);
        assert_eq!(RedactionRect { x: 0, y: 0, width: u32::MAX, height: u32::MAX }.clipped_to(size), Some(RedactionRect { x: 0, y: 0, width: 64, height: 48 }));
    }
}
