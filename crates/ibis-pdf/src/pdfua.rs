// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust PDF/UA (ISO 14289-1) structural & metadata inspection (#417 Stage 2 / P1 / T27–T29).
//!
//! Shared single source of truth used by both CLI (`ibisOffice --check pdf-ua`) and
//! MCP (`app_get_pdf_ua_report`). Zero UI, OS, or clock dependencies so it works identically
//! across desktop and `wasm32-unknown-unknown`.

use std::collections::HashMap;

use crate::container::PdfContainer;
use crate::cos::{CosDict, CosObj, CosString, ObjectId};
use crate::redaction::content::parse_content_stream;
use crate::redaction::font::{ResolvedFont, resolve_font};
use crate::{Error, ErrorKind, Result};

/// Maximum decoded XMP metadata stream size inspected (4 MiB) to guard against decompression bombs.
const MAX_XMP_BYTES: usize = 4 * 1024 * 1024;
/// Maximum structure tree nesting depth walked by [`inspect_pdf_ua_structure`].
const MAX_STRUCT_DEPTH: usize = 64;
/// Maximum structure tree nodes walked by [`inspect_pdf_ua_structure`].
const MAX_STRUCT_NODES: usize = 100_000;
/// Maximum decoded page content stream bytes scanned for untagged operators (16 MiB).
const MAX_CONTENT_STREAM_BYTES: usize = 16 * 1024 * 1024;

/// Number of canonical PDF/UA inspection items defined in #417 P1.
pub const PDF_UA_CHECK_COUNT: usize = 8;

/// The 8 canonical PDF/UA metadata & structure checks (#417 P1 / T27).
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PdfUaCheckId {
    Lang = 0,
    MarkInfoMarked = 1,
    StructTreeRoot = 2,
    DisplayDocTitle = 3,
    Outlines = 4,
    InfoTitle = 5,
    XmpPdfUaIdPart = 6,
    XmpDcTitle = 7,
}

/// Static specification of one PDF/UA check item.
#[derive(Clone, Copy, Debug)]
pub struct PdfUaCheckSpec {
    pub id: PdfUaCheckId,
    pub code: &'static str,
    pub item: &'static str,
    pub matterhorn: &'static str,
    pub description: &'static str,
}

/// Single canonical specification table for all 8 PDF/UA inspection items.
pub const PDF_UA_CHECK_SPECS: &[PdfUaCheckSpec; PDF_UA_CHECK_COUNT] = &[
    PdfUaCheckSpec {
        id: PdfUaCheckId::Lang,
        code: "pdf-ua.lang",
        item: "/Lang",
        matterhorn: "11-001",
        description: "Catalog /Lang specifies the natural language of the document (e.g. ja-JP, en-US).",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::MarkInfoMarked,
        code: "pdf-ua.mark-info-marked",
        item: "/MarkInfo /Marked",
        matterhorn: "01-005",
        description: "Catalog /MarkInfo dictionary contains /Marked true.",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::StructTreeRoot,
        code: "pdf-ua.struct-tree-root",
        item: "/StructTreeRoot",
        matterhorn: "01-006",
        description: "Catalog contains a /StructTreeRoot structure tree dictionary.",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::DisplayDocTitle,
        code: "pdf-ua.display-doc-title",
        item: "/ViewerPreferences /DisplayDocTitle",
        matterhorn: "07-001",
        description: "Catalog /ViewerPreferences dictionary contains /DisplayDocTitle true.",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::Outlines,
        code: "pdf-ua.outlines",
        item: "/Outlines",
        matterhorn: "14-001",
        description: "Catalog contains a /Outlines document outline (bookmark) tree.",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::InfoTitle,
        code: "pdf-ua.info-title",
        item: "/Info /Title",
        matterhorn: "06-003",
        description: "Trailer /Info dictionary contains a non-empty /Title string.",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::XmpPdfUaIdPart,
        code: "pdf-ua.xmp-pdfuaid-part",
        item: "XMP pdfuaid:part",
        matterhorn: "06-002",
        description: "Catalog /Metadata XMP stream declares pdfuaid:part (ISO 14289 identifier).",
    },
    PdfUaCheckSpec {
        id: PdfUaCheckId::XmpDcTitle,
        code: "pdf-ua.xmp-dc-title",
        item: "XMP dc:title",
        matterhorn: "06-003",
        description: "Catalog /Metadata XMP stream contains a non-empty dc:title.",
    },
];

impl PdfUaCheckId {
    pub const fn spec(self) -> &'static PdfUaCheckSpec {
        &PDF_UA_CHECK_SPECS[self as usize]
    }

    pub const fn code(self) -> &'static str {
        self.spec().code
    }

    pub const fn item(self) -> &'static str {
        self.spec().item
    }

    pub const fn matterhorn(self) -> &'static str {
        self.spec().matterhorn
    }

    pub const fn description(self) -> &'static str {
        self.spec().description
    }
}

/// Outcome of one PDF/UA check item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfUaCheckItem {
    pub id: PdfUaCheckId,
    pub passed: bool,
    pub value: Option<String>,
}

/// Complete Pure-Rust PDF/UA structural & metadata inspection report (#417 P1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfUaReport {
    pub lang: Option<String>,
    pub marked: bool,
    pub has_struct_tree_root: bool,
    pub display_doc_title: bool,
    pub has_outlines: bool,
    pub info_title: Option<String>,
    pub xmp_pdfuaid_part: Option<String>,
    pub xmp_dc_title: Option<String>,
    pub checks: Vec<PdfUaCheckItem>,
}

impl PdfUaReport {
    /// Whether all 8 inspected PDF/UA items are present and satisfied.
    pub fn all_passed(&self) -> bool {
        self.checks.iter().all(|c| c.passed)
    }

    /// Number of passed checks out of 8.
    pub fn passed_count(&self) -> usize {
        self.checks.iter().filter(|c| c.passed).count()
    }

    /// Number of failed checks out of 8.
    pub fn failed_count(&self) -> usize {
        self.checks.iter().filter(|c| !c.passed).count()
    }

    /// Canonical codes of failed check items.
    pub fn missing_codes(&self) -> Vec<&'static str> {
        self.checks
            .iter()
            .filter(|c| !c.passed)
            .map(|c| c.id.code())
            .collect()
    }

    /// Look up one check item by ID.
    pub fn check(&self, id: PdfUaCheckId) -> Option<&PdfUaCheckItem> {
        self.checks.iter().find(|c| c.id == id)
    }
}

/// Inspect a PDF byte slice for the 8 PDF/UA (ISO 14289-1) structural and metadata items (#417 P1).
///
/// Never panics on 0-byte, truncated, corrupted, or encrypted inputs; returns a descriptive [`Error`].
pub fn inspect_pdf_ua(bytes: &[u8]) -> Result<PdfUaReport> {
    if bytes.is_empty() {
        return Err(Error::new("PDF input is empty (0 bytes)"));
    }
    let mut container = match PdfContainer::from_bytes(bytes.to_vec()) {
        Ok(c) => c,
        Err(err) if err.kind() == ErrorKind::NeedsPassword => {
            return Err(Error::with_kind(
                "PDF is encrypted and requires a password",
                ErrorKind::NeedsPassword,
            ));
        }
        Err(err) => return Err(err),
    };

    let (_, catalog) = container.catalog()?;

    // 1. Catalog /Lang
    let lang = read_dict_string(&mut container, &catalog, b"Lang");

    // 2. Catalog /MarkInfo /Marked == true
    let marked = resolve_dict(&mut container, &catalog, b"MarkInfo")
        .and_then(|d| resolve_opt(&mut container, d.get(b"Marked")))
        .is_some_and(|obj| matches!(obj, CosObj::Bool(true)));

    // 3. Catalog /StructTreeRoot (resolves to a dictionary)
    let has_struct_tree_root = resolve_dict(&mut container, &catalog, b"StructTreeRoot").is_some();

    // 4. Catalog /ViewerPreferences /DisplayDocTitle == true
    let display_doc_title = resolve_dict(&mut container, &catalog, b"ViewerPreferences")
        .and_then(|d| resolve_opt(&mut container, d.get(b"DisplayDocTitle")))
        .is_some_and(|obj| matches!(obj, CosObj::Bool(true)));

    // 5. Catalog /Outlines (resolves to a dictionary)
    let has_outlines = resolve_dict(&mut container, &catalog, b"Outlines").is_some();

    // 6. Trailer /Info /Title (latest revision trailer only so stripped /Info is never resurrected)
    let info_title = container
        .revisions()
        .last()
        .map(|rev| rev.trailer.clone())
        .and_then(|trailer| resolve_dict(&mut container, &trailer, b"Info"))
        .and_then(|info| read_dict_string(&mut container, &info, b"Title"));

    // 7 & 8. Catalog /Metadata XMP stream (pdfuaid:part & dc:title)
    let (xmp_pdfuaid_part, xmp_dc_title) = extract_catalog_xmp_fields(&mut container, &catalog);

    let checks = vec![
        PdfUaCheckItem {
            id: PdfUaCheckId::Lang,
            passed: lang.is_some(),
            value: lang.clone(),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::MarkInfoMarked,
            passed: marked,
            value: marked.then(|| "true".to_string()),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::StructTreeRoot,
            passed: has_struct_tree_root,
            value: has_struct_tree_root.then(|| "present".to_string()),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::DisplayDocTitle,
            passed: display_doc_title,
            value: display_doc_title.then(|| "true".to_string()),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::Outlines,
            passed: has_outlines,
            value: has_outlines.then(|| "present".to_string()),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::InfoTitle,
            passed: info_title.is_some(),
            value: info_title.clone(),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::XmpPdfUaIdPart,
            passed: xmp_pdfuaid_part.is_some(),
            value: xmp_pdfuaid_part.clone(),
        },
        PdfUaCheckItem {
            id: PdfUaCheckId::XmpDcTitle,
            passed: xmp_dc_title.is_some(),
            value: xmp_dc_title.clone(),
        },
    ];

    Ok(PdfUaReport {
        lang,
        marked,
        has_struct_tree_root,
        display_doc_title,
        has_outlines,
        info_title,
        xmp_pdfuaid_part,
        xmp_dc_title,
        checks,
    })
}

fn resolve_opt(container: &mut PdfContainer, obj: Option<&CosObj>) -> Option<CosObj> {
    let raw = obj?;
    container.deref(raw).ok()
}

fn resolve_dict(container: &mut PdfContainer, parent: &CosDict, key: &[u8]) -> Option<CosDict> {
    match resolve_opt(container, parent.get(key))? {
        CosObj::Dict(d) => Some(d),
        _ => None,
    }
}

fn read_dict_string(container: &mut PdfContainer, parent: &CosDict, key: &[u8]) -> Option<String> {
    match resolve_opt(container, parent.get(key))? {
        CosObj::Str(s) => decode_non_empty_pdf_string(&s),
        _ => None,
    }
}

/// Decode a PDF string (UTF-16BE/LE with BOM, UTF-8 with BOM, or PDFDocEncoding/UTF-8) and trim.
fn decode_non_empty_pdf_string(s: &CosString) -> Option<String> {
    let bytes = s.as_bytes();
    let decoded = if bytes.starts_with(&[0xFE, 0xFF]) {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        s.to_text_lossy()
    };
    let trimmed = decoded.trim().trim_matches('\0').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn extract_catalog_xmp_fields(
    container: &mut PdfContainer,
    catalog: &CosDict,
) -> (Option<String>, Option<String>) {
    let Some(CosObj::Stream { dict, data }) = resolve_opt(container, catalog.get(b"Metadata")) else {
        return (None, None);
    };
    let Ok(raw) = container.decode_stream(&dict, &data) else {
        return (None, None);
    };
    let bounded = if raw.len() > MAX_XMP_BYTES {
        &raw[..MAX_XMP_BYTES]
    } else {
        &raw[..]
    };
    let xml = decode_xmp_text(bounded);
    parse_xmp_pdfua_fields(&xml)
}

fn decode_xmp_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&utf16)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Extract `(pdfuaid:part, dc:title)` from an XMP XML packet, supporting standard prefixes,
/// custom namespace prefixes bound to the official PDF/UA-1 or Dublin Core URIs, element form,
/// and attribute form.
fn parse_xmp_pdfua_fields(xml: &str) -> (Option<String>, Option<String>) {
    let cleaned = strip_xml_comments(xml);
    let xml = cleaned.as_str();
    let pdfua_prefixes = collect_ns_prefixes(xml, "http://www.aiim.org/pdfua/ns/id/", "pdfuaid");
    let dc_prefixes = collect_ns_prefixes(xml, "http://purl.org/dc/elements/1.1/", "dc");

    let mut pdfuaid_part = None;
    for prefix in &pdfua_prefixes {
        let qname = format!("{prefix}:part");
        if let Some(v) = find_element_text(xml, &qname).or_else(|| find_attribute_value(xml, &qname)) {
            pdfuaid_part = Some(v);
            break;
        }
    }

    let mut dc_title = None;
    for prefix in &dc_prefixes {
        let qname = format!("{prefix}:title");
        if let Some(inner) = find_element_inner(xml, &qname) {
            if let Some(v) = extract_rdf_li_or_text(inner) {
                dc_title = Some(v);
                break;
            }
        }
        if let Some(v) = find_attribute_value(xml, &qname) {
            dc_title = Some(v);
            break;
        }
    }

    (pdfuaid_part, dc_title)
}

/// Collect namespace prefixes bound to `uri` via `xmlns:<prefix>="uri"`, always including `default_prefix`.
fn collect_ns_prefixes(xml: &str, uri: &str, default_prefix: &str) -> Vec<String> {
    let mut out = vec![default_prefix.to_string()];
    let mut rest = xml;
    while let Some(idx) = rest.find("xmlns:") {
        let after = &rest[idx + "xmlns:".len()..];
        let Some(eq) = after.find('=') else {
            break;
        };
        let prefix = after[..eq].trim();
        let val_start = after[eq + 1..].trim_start();
        let Some(quote) = val_start.chars().next().filter(|&c| c == '"' || c == '\'') else {
            rest = &after[eq + 1..];
            continue;
        };
        let inner = &val_start[quote.len_utf8()..];
        let Some(end_q) = inner.find(quote) else {
            break;
        };
        let ns_uri = inner[..end_q].trim();
        if ns_uri == uri
            && !prefix.is_empty()
            && prefix.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && !out.iter().any(|p| p == prefix)
        {
            out.push(prefix.to_string());
        }
        rest = &inner[end_q + quote.len_utf8()..];
    }
    out
}

/// Find the raw inner slice between `<qname ...>` and `</qname>` (ignoring self-closing `<qname .../>`).
fn find_element_inner<'a>(xml: &'a str, qname: &str) -> Option<&'a str> {
    let open_pat = format!("<{qname}");
    let close_pat = format!("</{qname}");
    let mut offset = 0usize;
    while let Some(rel) = xml[offset..].find(&open_pat) {
        let start = offset + rel;
        let after_name = start + open_pat.len();
        let next_byte = xml.as_bytes().get(after_name).copied();
        if !matches!(next_byte, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
            offset = after_name;
            continue;
        }
        let Some(gt_rel) = xml[after_name..].find('>') else {
            return None;
        };
        let gt_pos = after_name + gt_rel;
        let tag_tail = xml[after_name..gt_pos].trim_end();
        if tag_tail.ends_with('/') {
            offset = gt_pos + 1;
            continue;
        }
        let content_start = gt_pos + 1;
        let Some(close_rel) = xml[content_start..].find(&close_pat) else {
            return None;
        };
        return Some(&xml[content_start..content_start + close_rel]);
    }
    None
}

fn find_element_text(xml: &str, qname: &str) -> Option<String> {
    let inner = find_element_inner(xml, qname)?;
    let plain = strip_xml_tags(inner);
    let unescaped = unescape_xml(&plain);
    let trimmed = unescaped.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Extract text from the first non-empty `<rdf:li ...>...</rdf:li>` (or any `*:li`), falling back to direct text.
fn extract_rdf_li_or_text(inner: &str) -> Option<String> {
    let mut offset = 0usize;
    while let Some(rel) = inner[offset..].find(":li") {
        let colon = offset + rel;
        // Verify this is an opening tag `<prefix:li`
        let before = &inner[..colon];
        if let Some(lt) = before.rfind('<')
            && !before[lt + 1..].contains(['>', '/', ' ', '\t', '\r', '\n'])
        {
            let prefix = &before[lt + 1..];
            let qname = format!("{prefix}:li");
            if let Some(li_inner) = find_element_inner(&inner[lt..], &qname) {
                let text = unescape_xml(&strip_xml_tags(li_inner));
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        offset = colon + 3;
    }
    let direct = unescape_xml(&strip_xml_tags(inner));
    let trimmed = direct.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Strip XML comments (`<!-- ... -->`) before scanning XMP elements and attributes.
fn strip_xml_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len().min(MAX_XMP_BYTES));
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Find an XML attribute `qname="value"` or `qname='value'` inside an opening tag `<...>` only.
fn find_attribute_value(xml: &str, qname: &str) -> Option<String> {
    let mut offset = 0usize;
    while let Some(lt_rel) = xml[offset..].find('<') {
        let tag_start = offset + lt_rel;
        let Some(gt_rel) = xml[tag_start..].find('>') else {
            return None;
        };
        let tag_end = tag_start + gt_rel;
        let tag = &xml[tag_start + 1..tag_end];
        if !tag.starts_with('/') && !tag.starts_with('?') && !tag.starts_with('!') {
            let mut pos = 0usize;
            while let Some(rel) = tag[pos..].find(qname) {
                let start = pos + rel;
                let prev_ok = start > 0
                    && matches!(tag.as_bytes()[start - 1], b' ' | b'\t' | b'\r' | b'\n');
                let after = start + qname.len();
                if !prev_ok {
                    pos = after;
                    continue;
                }
                let rest = tag[after..].trim_start();
                let Some(after_eq) = rest.strip_prefix('=') else {
                    pos = after;
                    continue;
                };
                let val_start = after_eq.trim_start();
                let Some(quote) = val_start.chars().next().filter(|&c| c == '"' || c == '\'') else {
                    pos = after;
                    continue;
                };
                let inner = &val_start[quote.len_utf8()..];
                let Some(end_q) = inner.find(quote) else {
                    break;
                };
                let unescaped = unescape_xml(&inner[..end_q]);
                let trimmed = unescaped.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
                pos = after;
            }
        }
        offset = tag_end + 1;
    }
    None
}

fn strip_xml_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(MAX_XMP_BYTES));
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(MAX_XMP_BYTES));
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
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
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Decoded content painted inside one marked-content sequence (`MCID`) on a page (#417 W4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McidContent {
    /// Decoded Unicode text painted inside this MCID (via page font `/ToUnicode`).
    pub text: String,
    /// Number of `Do` (image/XObject) painting operators inside this MCID.
    pub do_ops: usize,
    /// Number of text-showing operators (`Tj`, `TJ`, `'`, `"`) inside this MCID.
    pub text_ops: usize,
    /// Number of path-painting operators (`S`, `s`, `f`, `F`, `f*`, `B`, `B*`, `b`, `b*`, `sh`) inside this MCID.
    pub path_ops: usize,
}

/// One structure element summary from `/StructTreeRoot` paired with its decoded page content (#417 V2 / W4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructNodeSummary {
    pub role: String,
    pub parent_role: Option<String>,
    pub alt: Option<String>,
    pub title: Option<String>,
    /// `(page_index, mcid)` pairs directly owned by this structure element.
    pub mcids: Vec<(usize, i64)>,
    /// Concatenated decoded Unicode text from all directly owned MCIDs.
    pub text: String,
    /// Total `Do` (image/XObject) operators across all directly owned MCIDs.
    pub do_ops: usize,
    /// Total text-showing operators across all directly owned MCIDs.
    pub text_ops: usize,
    /// Total path-painting operators across all directly owned MCIDs.
    pub path_ops: usize,
    /// Whether this structure element directly owns an `/OBJR` annotation reference.
    pub has_objr: bool,
    /// Whether this `/Figure` has a valid `/Layout /BBox` attribute.
    pub has_bbox: bool,
}

/// Deep PDF/UA-1 (Matterhorn Protocol 1.1) structure tree & content stream inspection report (#417 V2 / T30–T31 / W4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfUaStructureReport {
    /// Basic 8-item PDF/UA metadata & structure report (P1).
    pub basic: PdfUaReport,
    /// Ordered list of structure element roles (`/S`) encountered in pre-order traversal of `/StructTreeRoot`.
    pub roles: Vec<String>,
    /// Pre-order structure element summaries paired with their 1:1 decoded page MCID contents.
    pub struct_nodes: Vec<StructNodeSummary>,
    /// Number of `/Figure` structure elements missing non-empty `/Alt` (Matterhorn 13-004).
    pub figures_missing_alt: usize,
    /// Number of `/Figure` structure elements missing `/A << /O /Layout /BBox [...] >>` (Matterhorn 13-004 / PAC 2024).
    pub figures_missing_bbox: usize,
    /// Number of inline elements (`/Link` or inline `/Figure`) placed directly under `/Document` or `/Sect` (Matterhorn 09-001).
    pub inline_elems_under_document: usize,
    /// Number of `/Figure` structure elements whose owned MCIDs contain zero visual operations (`Do`/path/text).
    pub empty_figure_tags: usize,
    /// Number of text leaf roles (`H1..H6`/`TH`/`TD`/`Lbl`/`LBody`) whose owned MCIDs hold only `Do` image ops and 0 text ops.
    pub text_roles_with_image_only: usize,
    /// Number of headings (`H1..H6`) with `/T` whose directly owned MCID text does not match `/T`.
    pub heading_title_mismatches: usize,
    /// Number of `Do` (image/XObject) operators painted inside `/Artifact` (confirms decorative images are hidden).
    pub artifact_do_ops: usize,
    /// Number of `/TH` structure elements missing `/Scope` attribute (Matterhorn 15-003).
    pub th_missing_scope: usize,
    /// Number of heading level skips (e.g. `H1` -> `H3`; Matterhorn 14-003).
    pub heading_level_skips: usize,
    /// Number of `/Link` annotations missing non-empty `/Contents` (Matterhorn 28-001).
    pub links_missing_contents: usize,
    /// Number of visual painting operators outside `BMC`/`BDC`..`EMC` marked content (Matterhorn 01-001 / 01-002).
    pub untagged_content_ops: usize,
    /// Number of embedded font descriptors / non-embedded fonts lacking `/FontFile*` (Matterhorn 31-001).
    pub fonts_missing_embedding: usize,
    /// Number of fonts lacking `/ToUnicode` CMap (Matterhorn 31-027).
    pub fonts_missing_tounicode: usize,
    /// Matterhorn Protocol 1.1 violation codes (empty == V2 compliant).
    pub violations: Vec<String>,
}

impl PdfUaStructureReport {
    /// Whether all basic 8 checks AND deep Matterhorn V2 structural conditions passed (0 violations).
    pub fn is_compliant(&self) -> bool {
        self.basic.all_passed() && self.violations.is_empty()
    }
}

/// Deeply inspect a PDF's structure tree, marked content streams, annotations, and fonts
/// against machine-checkable Matterhorn Protocol 1.1 (PDF/UA-1) conditions (#417 V2 / T30–T31 / W4).
pub fn inspect_pdf_ua_structure(bytes: &[u8]) -> Result<PdfUaStructureReport> {
    let basic = inspect_pdf_ua(bytes)?;
    let mut container = PdfContainer::from_bytes(bytes.to_vec())?;
    let (_, catalog) = container.catalog()?;

    // 1. Walk pages first so we have page_id -> page_idx and per-(page, MCID) decoded content ready.
    let pages = collect_page_dicts(&mut container, &catalog);
    let mut page_id_to_index: HashMap<ObjectId, usize> = HashMap::new();
    for (idx, (oid, _)) in pages.iter().enumerate() {
        if let Some(id) = oid {
            page_id_to_index.insert(*id, idx);
        }
    }

    let mut links_missing_contents = 0usize;
    let mut untagged_content_ops = 0usize;
    let mut fonts_missing_embedding = 0usize;
    let mut fonts_missing_tounicode = 0usize;
    let mut artifact_do_ops = 0usize;
    let mut page_mcids: Vec<HashMap<i64, McidContent>> = Vec::with_capacity(pages.len());
    let mut checked_fonts: std::collections::HashSet<u32> = std::collections::HashSet::new();

    for (_, page) in &pages {
        // 1a. Link annotations (Matterhorn 28-001)
        if let Some(CosObj::Array(annots)) = resolve_opt(&mut container, page.get(b"Annots")) {
            for a_obj in annots {
                if let Ok(CosObj::Dict(annot)) = container.deref(&a_obj)
                    && annot.get_name(b"Subtype") == Some(b"Link")
                    && read_dict_string(&mut container, &annot, b"Contents").is_none()
                {
                    links_missing_contents += 1;
                }
            }
        }

        // 1b. Fonts on page resources (Matterhorn 31-001 / 31-027) + resolve ToUnicode for MCID decoding
        let mut page_fonts: HashMap<Vec<u8>, ResolvedFont> = HashMap::new();
        if let Some(resources) = resolve_dict(&mut container, page, b"Resources")
            && let Some(font_dict) = resolve_dict(&mut container, &resources, b"Font")
        {
            for (fname, f_val) in font_dict.entries() {
                let name_str = String::from_utf8_lossy(fname).into_owned();
                if let Ok(rf) = resolve_font(&mut container, &name_str, f_val) {
                    page_fonts.insert(fname.clone(), rf);
                }
                if let CosObj::Ref(fid) = f_val
                    && !checked_fonts.insert(fid.num)
                {
                    continue;
                }
                if let Ok(CosObj::Dict(font)) = container.deref(f_val) {
                    let (has_embed, has_tounicode) = inspect_font_dict(&mut container, &font);
                    if !has_embed {
                        fonts_missing_embedding += 1;
                    }
                    if !has_tounicode {
                        fonts_missing_tounicode += 1;
                    }
                }
            }
        }

        // 1c. Page content stream marked-content coverage (Matterhorn 01-001 / 01-002) & per-MCID content
        let mut mcids = HashMap::new();
        if let Some(stream_bytes) = collect_page_content_bytes(&mut container, page) {
            untagged_content_ops += count_untagged_paint_ops(&stream_bytes);
            let props_dict = resolve_dict(&mut container, page, b"Resources")
                .and_then(|res| resolve_dict(&mut container, &res, b"Properties"));
            artifact_do_ops += extract_page_mcid_contents(
                &mut container,
                &stream_bytes,
                &page_fonts,
                props_dict.as_ref(),
                &mut mcids,
            );
        }
        page_mcids.push(mcids);
    }

    // 2. Walk /StructTreeRoot in pre-order, validating attributes, nesting, and 1:1 MCID content.
    let mut roles = Vec::new();
    let mut struct_nodes = Vec::new();
    let mut figures_missing_alt = 0usize;
    let mut figures_missing_bbox = 0usize;
    let mut inline_elems_under_document = 0usize;
    let mut empty_figure_tags = 0usize;
    let mut text_roles_with_image_only = 0usize;
    let mut heading_title_mismatches = 0usize;
    let mut th_missing_scope = 0usize;
    let mut heading_level_skips = 0usize;
    let mut last_heading_level: Option<u32> = None;
    let mut visited_nodes = 0usize;

    if let Some(root) = resolve_dict(&mut container, &catalog, b"StructTreeRoot") {
        let mut stack: Vec<(CosObj, usize, Option<String>, Option<usize>)> = Vec::new();
        if let Some(k) = root.get(b"K").cloned() {
            stack.push((k, 0, None, None));
        }
        while let Some((obj, depth, parent_role, inherited_page)) = stack.pop() {
            if depth > MAX_STRUCT_DEPTH || visited_nodes >= MAX_STRUCT_NODES {
                break;
            }
            let resolved = match container.deref(&obj) {
                Ok(v) => v,
                Err(_) => continue,
            };
            match resolved {
                CosObj::Array(items) => {
                    for item in items.into_iter().rev() {
                        stack.push((item, depth + 1, parent_role.clone(), inherited_page));
                    }
                }
                CosObj::Dict(dict) => {
                    // Skip MCR / OBJR leaf dicts when pushed as generic children (handled by parent StructElem).
                    if matches!(dict.get_name(b"Type"), Some(b"MCR") | Some(b"OBJR")) {
                        continue;
                    }
                    visited_nodes += 1;
                    let elem_page = dict
                        .get(b"Pg")
                        .and_then(CosObj::as_ref)
                        .and_then(|oid| page_id_to_index.get(&oid).copied())
                        .or(inherited_page);

                    let mut next_parent_role = parent_role.clone();
                    if let Some(role_bytes) = dict.get_name(b"S") {
                        let role = String::from_utf8_lossy(role_bytes).into_owned();
                        let alt = read_dict_string(&mut container, &dict, b"Alt");
                        let title = read_dict_string(&mut container, &dict, b"T");
                        let has_bbox = struct_elem_has_layout_bbox(&mut container, &dict);
                        let has_block_placement = struct_elem_has_block_placement(&mut container, &dict);

                        if role == "Figure" {
                            if alt.is_none() {
                                figures_missing_alt += 1;
                            }
                            if !has_bbox {
                                figures_missing_bbox += 1;
                            }
                            if matches!(parent_role.as_deref(), Some("Document") | Some("Sect")) && !has_block_placement {
                                inline_elems_under_document += 1;
                            }
                        }
                        if role == "Link" && matches!(parent_role.as_deref(), Some("Document") | Some("Sect")) {
                            inline_elems_under_document += 1;
                        }
                        if role == "TH" && !struct_elem_has_table_scope(&mut container, &dict) {
                            th_missing_scope += 1;
                        }
                        if let Some(lvl) = parse_heading_role_level(&role) {
                            if let Some(prev) = last_heading_level
                                && lvl > prev + 1
                            {
                                heading_level_skips += 1;
                            }
                            last_heading_level = Some(lvl);
                        }

                        // Collect direct MCIDs & OBJR references owned by this StructElem.
                        let (mcids, has_objr, has_child_struct_elems) =
                            collect_direct_mcids(&mut container, &dict, elem_page, &page_id_to_index);
                        let mut text = String::new();
                        let mut do_ops = 0usize;
                        let mut text_ops = 0usize;
                        let mut path_ops = 0usize;
                        for &(pidx, mcid) in &mcids {
                            if let Some(content) = page_mcids.get(pidx).and_then(|m| m.get(&mcid)) {
                                text.push_str(&content.text);
                                do_ops += content.do_ops;
                                text_ops += content.text_ops;
                                path_ops += content.path_ops;
                            }
                        }

                        if role == "Figure" && !has_child_struct_elems && do_ops == 0 && path_ops == 0 && text_ops == 0 {
                            empty_figure_tags += 1;
                        }
                        if matches!(
                            role.as_str(),
                            "H1" | "H2" | "H3" | "H4" | "H5" | "H6" | "TH" | "TD" | "Lbl" | "LBody"
                        ) && !mcids.is_empty()
                            && do_ops > 0
                            && text_ops == 0
                        {
                            text_roles_with_image_only += 1;
                        }
                        if parse_heading_role_level(&role).is_some()
                            && !has_child_struct_elems
                            && !mcids.is_empty()
                            && let Some(t) = &title
                        {
                            let norm_t = normalize_ws_lower(t);
                            let norm_c = normalize_ws_lower(&text);
                            if !norm_t.is_empty() && norm_t != norm_c {
                                heading_title_mismatches += 1;
                            }
                        }

                        roles.push(role.clone());
                        struct_nodes.push(StructNodeSummary {
                            role: role.clone(),
                            parent_role: parent_role.clone(),
                            alt,
                            title,
                            mcids,
                            text,
                            do_ops,
                            text_ops,
                            path_ops,
                            has_objr,
                            has_bbox,
                        });
                        next_parent_role = Some(role);
                    }
                    if let Some(k) = dict.get(b"K").cloned() {
                        stack.push((k, depth + 1, next_parent_role, elem_page));
                    }
                }
                _ => {}
            }
        }
    }

    let mut violations = Vec::new();
    for check in &basic.checks {
        if !check.passed {
            violations.push(format!("MH-{}: missing {}", check.id.matterhorn(), check.id.item()));
        }
    }
    if figures_missing_alt > 0 {
        violations.push(format!("MH-13-004: {figures_missing_alt} Figure tag(s) missing /Alt"));
    }
    if figures_missing_bbox > 0 {
        violations.push(format!("MH-13-004: {figures_missing_bbox} Figure tag(s) missing /Layout /BBox"));
    }
    if inline_elems_under_document > 0 {
        violations.push(format!(
            "MH-09-001: {inline_elems_under_document} inline structure element(s) directly under Document/Sect"
        ));
    }
    if empty_figure_tags > 0 {
        violations.push(format!(
            "MH-13-004: {empty_figure_tags} Figure tag(s) bound to empty MCID with 0 painted ops"
        ));
    }
    if text_roles_with_image_only > 0 {
        violations.push(format!(
            "MH-01-006: {text_roles_with_image_only} text role(s) (Hn/TH/TD/Lbl/LBody) bound to image-only MCID"
        ));
    }
    if heading_title_mismatches > 0 {
        violations.push(format!(
            "MH-14-002: {heading_title_mismatches} heading tag(s) whose MCID text mismatches /T title"
        ));
    }
    if th_missing_scope > 0 {
        violations.push(format!("MH-15-003: {th_missing_scope} TH tag(s) missing /Scope"));
    }
    if heading_level_skips > 0 {
        violations.push(format!("MH-14-003: {heading_level_skips} heading level skip(s)"));
    }
    if links_missing_contents > 0 {
        violations.push(format!("MH-28-001: {links_missing_contents} Link annotation(s) missing /Contents"));
    }
    if untagged_content_ops > 0 {
        violations.push(format!("MH-01-001: {untagged_content_ops} untagged painting operator(s) outside BMC/BDC..EMC"));
    }
    if fonts_missing_embedding > 0 {
        violations.push(format!("MH-31-001: {fonts_missing_embedding} font(s) not embedded"));
    }
    if fonts_missing_tounicode > 0 {
        violations.push(format!("MH-31-027: {fonts_missing_tounicode} font(s) missing /ToUnicode"));
    }

    Ok(PdfUaStructureReport {
        basic,
        roles,
        struct_nodes,
        figures_missing_alt,
        figures_missing_bbox,
        inline_elems_under_document,
        empty_figure_tags,
        text_roles_with_image_only,
        heading_title_mismatches,
        artifact_do_ops,
        th_missing_scope,
        heading_level_skips,
        links_missing_contents,
        untagged_content_ops,
        fonts_missing_embedding,
        fonts_missing_tounicode,
        violations,
    })
}

fn normalize_ws_lower(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect()
}

fn parse_heading_role_level(role: &str) -> Option<u32> {
    let rest = role.strip_prefix('H')?;
    let n: u32 = rest.parse().ok()?;
    (1..=6).contains(&n).then_some(n)
}

fn struct_elem_attr_matches(
    container: &mut PdfContainer,
    elem: &CosDict,
    mut pred: impl FnMut(&mut PdfContainer, &CosDict) -> bool,
) -> bool {
    let Some(attr) = resolve_opt(container, elem.get(b"A")) else {
        return false;
    };
    match attr {
        CosObj::Dict(d) => pred(container, &d),
        CosObj::Array(arr) => arr.iter().any(|item| {
            matches!(container.deref(item), Ok(CosObj::Dict(d)) if pred(container, &d))
        }),
        _ => false,
    }
}

fn struct_elem_has_table_scope(container: &mut PdfContainer, elem: &CosDict) -> bool {
    struct_elem_attr_matches(container, elem, |_, d| d.get_name(b"Scope").is_some())
}

fn struct_elem_has_layout_bbox(container: &mut PdfContainer, elem: &CosDict) -> bool {
    struct_elem_attr_matches(container, elem, |c, d| {
        if d.get_name(b"O") != Some(b"Layout") {
            return false;
        }
        let Some(CosObj::Array(coords)) = resolve_opt(c, d.get(b"BBox")) else {
            return false;
        };
        if coords.len() != 4 {
            return false;
        }
        let nums: Option<[f64; 4]> = (|| {
            Some([
                coords[0].as_f64()?,
                coords[1].as_f64()?,
                coords[2].as_f64()?,
                coords[3].as_f64()?,
            ])
        })();
        nums.is_some_and(|[x0, y0, x1, y1]| {
            x0.is_finite()
                && y0.is_finite()
                && x1.is_finite()
                && y1.is_finite()
                && (x1 - x0).abs() > 0.0
                && (y1 - y0).abs() > 0.0
        })
    })
}

fn struct_elem_has_block_placement(container: &mut PdfContainer, elem: &CosDict) -> bool {
    struct_elem_attr_matches(container, elem, |_, d| {
        d.get_name(b"O") == Some(b"Layout") && d.get_name(b"Placement") == Some(b"Block")
    })
}

fn collect_direct_mcids(
    container: &mut PdfContainer,
    elem: &CosDict,
    elem_page: Option<usize>,
    page_id_to_index: &HashMap<ObjectId, usize>,
) -> (Vec<(usize, i64)>, bool, bool) {
    let mut mcids = Vec::new();
    let mut has_objr = false;
    let mut has_child_struct_elems = false;
    let Some(k_obj) = elem.get(b"K").cloned() else {
        return (mcids, has_objr, has_child_struct_elems);
    };
    let items = match container.deref(&k_obj) {
        Ok(CosObj::Array(arr)) => arr,
        Ok(single) => vec![single],
        Err(_) => return (mcids, has_objr, has_child_struct_elems),
    };
    for item in items {
        let resolved = match container.deref(&item) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match resolved {
            CosObj::Int(mcid) => {
                if let Some(pidx) = elem_page {
                    mcids.push((pidx, mcid));
                }
            }
            CosObj::Dict(d) => match d.get_name(b"Type") {
                Some(b"MCR") => {
                    let pidx = d
                        .get(b"Pg")
                        .and_then(CosObj::as_ref)
                        .and_then(|oid| page_id_to_index.get(&oid).copied())
                        .or(elem_page);
                    if let (Some(p), Some(mcid)) = (pidx, d.get_int(b"MCID")) {
                        mcids.push((p, mcid));
                    }
                }
                Some(b"OBJR") => {
                    has_objr = true;
                }
                _ => {
                    if d.get_name(b"S").is_some() {
                        has_child_struct_elems = true;
                    }
                }
            },
            _ => {}
        }
    }
    (mcids, has_objr, has_child_struct_elems)
}

#[derive(Clone, Copy, Debug)]
enum McFrame {
    Artifact,
    Mcid(i64),
    Other,
}

fn extract_page_mcid_contents(
    container: &mut PdfContainer,
    stream_bytes: &[u8],
    page_fonts: &HashMap<Vec<u8>, ResolvedFont>,
    props_dict: Option<&CosDict>,
    out_mcids: &mut HashMap<i64, McidContent>,
) -> usize {
    let Ok(ops) = parse_content_stream(stream_bytes) else {
        return 0;
    };
    let mut mc_stack: Vec<McFrame> = Vec::new();
    let mut current_font: Option<Vec<u8>> = None;
    let mut artifact_do_ops = 0usize;

    for op in &ops {
        match op.operator.as_slice() {
            b"BMC" => {
                let tag = op.operands.first().and_then(|o| match o {
                    CosObj::Name(n) => Some(n.as_slice()),
                    _ => None,
                });
                if tag == Some(b"Artifact") {
                    mc_stack.push(McFrame::Artifact);
                } else {
                    mc_stack.push(McFrame::Other);
                }
            }
            b"BDC" => {
                let tag = op.operands.first().and_then(|o| match o {
                    CosObj::Name(n) => Some(n.as_slice()),
                    _ => None,
                });
                if tag == Some(b"Artifact") {
                    mc_stack.push(McFrame::Artifact);
                } else {
                    let dict_opt = match op.operands.get(1) {
                        Some(CosObj::Dict(d)) => Some(d.clone()),
                        Some(CosObj::Name(prop_name)) => props_dict
                            .and_then(|pd| pd.get(prop_name))
                            .and_then(|o| container.deref(o).ok())
                            .and_then(|o| match o {
                                CosObj::Dict(d) => Some(d),
                                _ => None,
                            }),
                        _ => None,
                    };
                    if let Some(mcid) = dict_opt.and_then(|d| d.get_int(b"MCID")) {
                        out_mcids.entry(mcid).or_default();
                        mc_stack.push(McFrame::Mcid(mcid));
                    } else {
                        mc_stack.push(McFrame::Other);
                    }
                }
            }
            b"EMC" => {
                mc_stack.pop();
            }
            b"Tf" => {
                if let Some(CosObj::Name(fname)) = op.operands.first() {
                    current_font = Some(fname.clone());
                }
            }
            b"Tj" | b"'" | b"\"" => {
                if let Some(mcid) = active_mcid(&mc_stack) {
                    let entry = out_mcids.entry(mcid).or_default();
                    entry.text_ops += 1;
                    if let Some(CosObj::Str(s)) = op.operands.last() {
                        append_decoded_bytes(s.as_bytes(), current_font.as_deref(), page_fonts, &mut entry.text);
                    }
                }
            }
            b"TJ" => {
                if let Some(mcid) = active_mcid(&mc_stack) {
                    let entry = out_mcids.entry(mcid).or_default();
                    entry.text_ops += 1;
                    if let Some(CosObj::Array(arr)) = op.operands.first() {
                        for elem in arr {
                            if let CosObj::Str(s) = elem {
                                append_decoded_bytes(
                                    s.as_bytes(),
                                    current_font.as_deref(),
                                    page_fonts,
                                    &mut entry.text,
                                );
                            }
                        }
                    }
                }
            }
            b"Do" => {
                if let Some(mcid) = active_mcid(&mc_stack) {
                    out_mcids.entry(mcid).or_default().do_ops += 1;
                } else if mc_stack.iter().any(|f| matches!(f, McFrame::Artifact)) {
                    artifact_do_ops += 1;
                }
            }
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"sh" => {
                if let Some(mcid) = active_mcid(&mc_stack) {
                    out_mcids.entry(mcid).or_default().path_ops += 1;
                }
            }
            _ => {}
        }
    }
    artifact_do_ops
}

fn active_mcid(stack: &[McFrame]) -> Option<i64> {
    for frame in stack.iter().rev() {
        match *frame {
            McFrame::Mcid(id) => return Some(id),
            McFrame::Artifact => return None,
            McFrame::Other => {}
        }
    }
    None
}

fn append_decoded_bytes(
    bytes: &[u8],
    font_name: Option<&[u8]>,
    page_fonts: &HashMap<Vec<u8>, ResolvedFont>,
    out: &mut String,
) {
    if let Some(fname) = font_name
        && let Some(rf) = page_fonts.get(fname)
        && let Ok(glyphs) = rf.decode_glyphs(bytes)
    {
        for glyph in glyphs {
            out.push_str(&glyph.unicode);
        }
        return;
    }
    out.push_str(&String::from_utf8_lossy(bytes));
}

fn collect_page_dicts(container: &mut PdfContainer, catalog: &CosDict) -> Vec<(Option<ObjectId>, CosDict)> {
    let mut out = Vec::new();
    let Some(root_pages) = catalog.get(b"Pages").cloned() else {
        return out;
    };
    let mut stack = vec![(root_pages, 0usize)];
    while let Some((obj, depth)) = stack.pop() {
        if depth > MAX_STRUCT_DEPTH || out.len() >= 10_000 {
            break;
        }
        let oid = obj.as_ref();
        let Ok(CosObj::Dict(dict)) = container.deref(&obj) else {
            continue;
        };
        match dict.get_name(b"Type") {
            Some(b"Page") => out.push((oid, dict)),
            Some(b"Pages") => {
                if let Some(CosObj::Array(kids)) = resolve_opt(container, dict.get(b"Kids")) {
                    for kid in kids.into_iter().rev() {
                        stack.push((kid, depth + 1));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn collect_page_content_bytes(container: &mut PdfContainer, page: &CosDict) -> Option<Vec<u8>> {
    let contents = resolve_opt(container, page.get(b"Contents"))?;
    let mut buf = Vec::new();
    match contents {
        CosObj::Stream { dict, data } => {
            if let Ok(decoded) = container.decode_stream(&dict, &data) {
                let take = decoded.len().min(MAX_CONTENT_STREAM_BYTES);
                buf.extend_from_slice(&decoded[..take]);
            }
        }
        CosObj::Array(arr) => {
            for item in arr {
                if buf.len() >= MAX_CONTENT_STREAM_BYTES {
                    break;
                }
                if let Ok(CosObj::Stream { dict, data }) = container.deref(&item)
                    && let Ok(decoded) = container.decode_stream(&dict, &data)
                {
                    let rem = MAX_CONTENT_STREAM_BYTES.saturating_sub(buf.len());
                    buf.extend_from_slice(&decoded[..decoded.len().min(rem)]);
                    buf.push(b'\n');
                }
            }
        }
        _ => return None,
    }
    Some(buf)
}

/// Count visual painting operators (`Tj`, `TJ`, `'`, `"`, `S`, `s`, `f`, `F`, `f*`, `B`, `B*`, `b`, `b*`, `Do`, `sh`)
/// executed outside any `BMC`/`BDC`..`EMC` marked content sequence.
fn count_untagged_paint_ops(stream: &[u8]) -> usize {
    let mut mc_depth: usize = 0;
    let mut untagged = 0usize;
    let mut i = 0usize;
    let n = stream.len();
    while i < n {
        let b = stream[i];
        // Skip whitespace
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0C | 0x00) {
            i += 1;
            continue;
        }
        // Skip comments
        if b == b'%' {
            while i < n && stream[i] != b'\n' && stream[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        // Skip literal string (...)
        if b == b'(' {
            i += 1;
            let mut paren_depth = 1usize;
            while i < n && paren_depth > 0 {
                match stream[i] {
                    b'\\' => i = (i + 2).min(n),
                    b'(' => {
                        paren_depth += 1;
                        i += 1;
                    }
                    b')' => {
                        paren_depth -= 1;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            continue;
        }
        // Skip hex string <...> or dict <<...>>
        if b == b'<' {
            if i + 1 < n && stream[i + 1] == b'<' {
                i += 2;
                continue;
            }
            i += 1;
            while i < n && stream[i] != b'>' {
                i += 1;
            }
            i = (i + 1).min(n);
            continue;
        }
        if matches!(b, b'>' | b'[' | b']' | b')' | b'{' | b'}') {
            i += 1;
            continue;
        }
        // Skip name /...
        if b == b'/' {
            i += 1;
            while i < n && !is_pdf_delim_or_ws(stream[i]) {
                i += 1;
            }
            continue;
        }
        // Read token (number or operator)
        let start = i;
        while i < n && !is_pdf_delim_or_ws(stream[i]) {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        let tok = &stream[start..i];
        match tok {
            b"BMC" | b"BDC" => mc_depth += 1,
            b"EMC" => mc_depth = mc_depth.saturating_sub(1),
            b"Tj" | b"TJ" | b"'" | b"\"" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*"
            | b"b" | b"b*" | b"Do" | b"sh" => {
                if mc_depth == 0 {
                    untagged += 1;
                }
            }
            _ => {}
        }
    }
    untagged
}

fn is_pdf_delim_or_ws(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'\r' | b'\n' | 0x0C | 0x00 | b'(' | b')' | b'<' | b'>' | b'[' | b']'
            | b'{' | b'}' | b'/' | b'%'
    )
}

fn inspect_font_dict(container: &mut PdfContainer, font: &CosDict) -> (bool, bool) {
    let has_tounicode = font.get(b"ToUnicode").is_some();
    if font.get_name(b"Subtype") == Some(b"Type0") {
        let mut embedded = false;
        if let Some(CosObj::Array(desc)) = resolve_opt(container, font.get(b"DescendantFonts"))
            && let Some(first) = desc.first()
            && let Ok(CosObj::Dict(cid_font)) = container.deref(first)
            && let Some(fd) = resolve_dict(container, &cid_font, b"FontDescriptor")
        {
            embedded = fd.get(b"FontFile").is_some()
                || fd.get(b"FontFile2").is_some()
                || fd.get(b"FontFile3").is_some();
        }
        return (embedded, has_tounicode);
    }
    if font.get_name(b"Subtype") == Some(b"Type3") {
        return (true, has_tounicode || font.get(b"Encoding").is_some());
    }
    let embedded = resolve_dict(container, font, b"FontDescriptor").is_some_and(|fd| {
        fd.get(b"FontFile").is_some()
            || fd.get(b"FontFile2").is_some()
            || fd.get(b"FontFile3").is_some()
    });
    (embedded, has_tounicode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmp_parses_element_and_attribute_forms_and_custom_prefixes() {
        let xmp_elem = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
        xmlns:dc="http://purl.org/dc/elements/1.1/"
        xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/">
      <pdfuaid:part>1</pdfuaid:part>
      <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Accessibility &amp; Report</rdf:li></rdf:Alt></dc:title>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;
        assert_eq!(
            parse_xmp_pdfua_fields(xmp_elem),
            (Some("1".to_string()), Some("Accessibility & Report".to_string()))
        );

        let xmp_attr = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description xmlns:ua="http://www.aiim.org/pdfua/ns/id/" xmlns:d="http://purl.org/dc/elements/1.1/" ua:part="1" d:title="Quarterly Summary"/>
</rdf:RDF>"#;
        assert_eq!(
            parse_xmp_pdfua_fields(xmp_attr),
            (Some("1".to_string()), Some("Quarterly Summary".to_string()))
        );
    }

    #[test]
    fn spec_table_indices_match_enum_discriminants() {
        assert_eq!(PDF_UA_CHECK_SPECS.len(), PDF_UA_CHECK_COUNT);
        for (i, spec) in PDF_UA_CHECK_SPECS.iter().enumerate() {
            assert_eq!(spec.id as usize, i);
            assert_eq!(spec.id.spec().code, spec.code);
        }
    }

    #[test]
    fn malformed_content_stream_delimiters_never_loop() {
        assert_eq!(count_untagged_paint_ops(b"{ } ) (ok) Tj /P << /MCID 0 >> BDC (in) Tj EMC"), 1);
    }
}
