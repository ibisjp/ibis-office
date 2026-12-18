// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! MCP tools for irreversible PDF redaction (#405 Step B: R23 / T24 / D5).
//!
//! Tool names strictly follow `commandNamingRule.md` (`app_list_pdf_redaction_candidates` and
//! `app_export_redacted_pdf`). Both enforce `service.allow_dirs`, `service.limits`, original-file
//! immutability, fail-closed verification, and zero logging/echoing of secret phrases.

use std::path::Path;
use std::sync::Arc;

use ibis_formats::document_types;
use ibis_pdf::redaction::{
    AuditCertificate, CandidateSearchOptions, EncryptionPolicy, LabelFont, PiiPreset,
    RedactionOptions, RedactionRegion, find_pdf_redaction_candidates, redact_pdf_bytes,
};
use ibis_pdf::scene::PdfRect;
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, boolean, object, string};
use crate::error::ToolError;
use crate::paths;
use crate::service::{Args, Service, hex};
use crate::tools_app::{read_bounded_file, write_replacing};

const MAX_PRESETS: usize = 32;
const MAX_PHRASES: usize = 256;
const MAX_REGIONS: usize = 4096;
const JSON_EXTS: &[&str] = &[document_types::EXT_JSON];

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "app_list_pdf_redaction_candidates",
            description: "Scan a PDF (by path in an allowed folder, or an open PDF window's document_id) for PII preset matches and custom phrases, returning page numbers, PDF user-space rectangles, matched text, and suggested disclosure exemption reasons. Does not modify the PDF.",
            access: Access::Read,
            returns_content: true,
            schema: &|| {
                object(
                    &[
                        ("path", string("Path to a .pdf file inside an allowed folder (give path or document_id).")),
                        ("document_id", string("Window document_id (wN) of an open PDF in the running ibisOffice.")),
                        ("password", string("Optional password for an encrypted PDF.")),
                        (
                            "presets",
                            json!({
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "PII presets to scan: my_number, corporate_number, phone, email, postal_code, bank_account, name_address_field. Defaults to all presets when omitted."
                            }),
                        ),
                        (
                            "phrases",
                            json!({
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional custom phrases to locate (spans TJ splits and line wraps)."
                            }),
                        ),
                        ("locale", string("Locale for default exemption reason labels (default \"ja\").")),
                    ],
                    &[],
                )
            },
            run: list_pdf_redaction_candidates,
        },
        Tool {
            name: "app_export_redacted_pdf",
            description: "Irreversibly redact a PDF (glyph/image/form/vector/annotation/metadata removal, non-incremental GC rewrite, automated leak-0 verification) and write the verified redacted copy to output_path without modifying the original PDF. Optionally writes a secret-free audit certificate JSON.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("path", string("Path to the source .pdf file inside an allowed folder (give path or document_id).")),
                        ("document_id", string("Window document_id (wN) of an open PDF in the running ibisOffice.")),
                        ("output_path", string("Destination .pdf path for the redacted copy inside an allowed folder (must differ from path).")),
                        ("audit_path", string("Optional destination .json path for the secret-free audit certificate inside an allowed folder.")),
                        ("password", string("Optional password for an encrypted source PDF.")),
                        (
                            "regions",
                            json!({
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "page": { "type": "integer", "minimum": 1, "description": "1-based page number." },
                                        "rect": {
                                            "type": "array",
                                            "items": { "type": "number" },
                                            "minItems": 4,
                                            "maxItems": 4,
                                            "description": "[x0, y0, x1, y1] in PDF user-space points (bottom-left origin)."
                                        },
                                        "reason": { "type": "string", "description": "Optional non-sensitive exemption reason label stamped inside the box after leak-0 verification." }
                                    },
                                    "required": ["page", "rect"],
                                    "additionalProperties": false
                                },
                                "description": "Explicit rectangles to redact."
                            }),
                        ),
                        (
                            "presets",
                            json!({
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional PII presets to auto-detect and redact."
                            }),
                        ),
                        (
                            "phrases",
                            json!({
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional custom phrases to auto-detect, redact, and enforce in leak-0 verification."
                            }),
                        ),
                        (
                            "forbidden_phrases",
                            json!({
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Additional phrases that must be proven 0-leak across all 5 encodings before writing output_path."
                            }),
                        ),
                        ("locale", string("Locale for default exemption reason labels when using presets/phrases (default \"ja\").")),
                        ("preserve_encryption", boolean("Re-encrypt output with the source PDF encryption if encrypted (default false: output unencrypted).")),
                        ("overwrite", boolean("Allow replacing an existing output_path or audit_path (default false).")),
                    ],
                    &["output_path"],
                )
            },
            run: export_redacted_pdf,
        },
    ]
}

fn parse_presets(args: &Value, default_all: bool) -> Result<Vec<PiiPreset>, ToolError> {
    match args.get("presets") {
        None | Some(Value::Null) => Ok(if default_all {
            PiiPreset::ALL.to_vec()
        } else {
            Vec::new()
        }),
        Some(Value::Array(arr)) => {
            if arr.len() > MAX_PRESETS {
                return Err(ToolError::invalid("presets array has too many entries"));
            }
            let mut out = Vec::with_capacity(arr.len().min(MAX_PRESETS));
            for item in arr {
                let s = item
                    .as_str()
                    .ok_or_else(|| ToolError::invalid("presets entries must be strings"))?;
                let preset = PiiPreset::from_str_name(s).ok_or_else(|| {
                    ToolError::invalid(format!(
                        "unknown preset {s:?}: use my_number, corporate_number, phone, email, postal_code, bank_account, or name_address_field"
                    ))
                })?;
                if !out.contains(&preset) {
                    out.push(preset);
                }
            }
            Ok(out)
        }
        Some(_) => Err(ToolError::invalid("presets must be an array of strings")),
    }
}

fn parse_string_list(args: &Value, key: &str) -> Result<Vec<String>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(arr)) => {
            if arr.len() > MAX_PHRASES {
                return Err(ToolError::invalid(format!(
                    "{key} exceeds maximum of {MAX_PHRASES} entries"
                )));
            }
            let mut out = Vec::with_capacity(arr.len().min(MAX_PHRASES));
            for item in arr {
                let s = item
                    .as_str()
                    .ok_or_else(|| ToolError::invalid(format!("{key} entries must be strings")))?;
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
            Ok(out)
        }
        Some(_) => Err(ToolError::invalid(format!("{key} must be an array of strings"))),
    }
}

fn parse_explicit_regions(args: &Value) -> Result<Vec<RedactionRegion>, ToolError> {
    let Some(val) = args.get("regions") else {
        return Ok(Vec::new());
    };
    if val.is_null() {
        return Ok(Vec::new());
    }
    let arr = val
        .as_array()
        .ok_or_else(|| ToolError::invalid("regions must be an array of objects"))?;
    if arr.len() > MAX_REGIONS {
        return Err(ToolError::invalid(format!(
            "regions exceeds maximum of {MAX_REGIONS} entries"
        )));
    }
    let mut regions = Vec::with_capacity(arr.len().min(MAX_REGIONS));
    for (idx, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| ToolError::invalid(format!("regions[{idx}] must be an object")))?;
        let page = obj
            .get("page")
            .and_then(Value::as_u64)
            .filter(|&p| p >= 1)
            .ok_or_else(|| {
                ToolError::invalid(format!("regions[{idx}].page must be an integer >= 1"))
            })?;
        let rect_arr = obj
            .get("rect")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 4)
            .ok_or_else(|| {
                ToolError::invalid(format!(
                    "regions[{idx}].rect must be [x0, y0, x1, y1]"
                ))
            })?;
        let mut coords = [0.0f32; 4];
        for (c_i, v) in rect_arr.iter().enumerate() {
            let f = v.as_f64().filter(|f| f.is_finite()).ok_or_else(|| {
                ToolError::invalid(format!("regions[{idx}].rect[{c_i}] must be a finite number"))
            })?;
            coords[c_i] = f as f32;
        }
        let reason_label = match obj.get("reason") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => {
                let t = s.trim();
                (!t.is_empty()).then(|| t.to_string())
            }
            Some(_) => {
                return Err(ToolError::invalid(format!(
                    "regions[{idx}].reason must be a string"
                )));
            }
        };
        regions.push(RedactionRegion {
            page_index: (page - 1) as usize,
            rect: PdfRect {
                x0: coords[0],
                y0: coords[1],
                x1: coords[2],
                y1: coords[3],
            },
            reason_label,
        });
    }
    Ok(regions)
}

fn list_pdf_redaction_candidates(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    if args.get("document_id").is_some() {
        return Err(ToolError::new(
            "no_running_app",
            "a PDF of a window is read through the running ibisOffice (--running-app); give path for a file",
        ));
    }
    let path = args
        .opt_str("path")?
        .ok_or_else(|| ToolError::invalid("give a document_id or a path"))?;
    let real = paths::resolve(&service.allow_dirs, path, &[document_types::EXT_PDF], true)?;
    let bytes = read_bounded_file(&real, &service.limits, false)?;
    list_candidates_of_bytes(service, &bytes, args)
}

pub(crate) fn list_candidates_of_bytes(
    service: &Service,
    bytes: &[u8],
    args: &Value,
) -> Result<Value, ToolError> {
    if bytes.len() as u64 > service.limits.max_file_size {
        return Err(ToolError::new("file_too_large", "the PDF exceeds --max-file-size"));
    }
    let presets = parse_presets(args, true)?;
    let custom_phrases = parse_string_list(args, "phrases")?;
    let password = args.opt_str("password")?.map(ToString::to_string);
    let locale = args.opt_str("locale")?.unwrap_or("ja").to_string();

    let search_opts = CandidateSearchOptions {
        presets,
        custom_phrases,
        password,
        locale,
    };
    let candidates = find_pdf_redaction_candidates(bytes, &search_opts)
        .map_err(|e| ToolError::new("unsupported_format", e.to_string()))?;

    let items: Vec<Value> = candidates
        .into_iter()
        .map(|c| {
            let rects: Vec<Value> = c
                .rects
                .iter()
                .map(|r| json!([r.x0, r.y0, r.x1, r.y1]))
                .collect();
            json!({
                "id": c.id,
                "page": c.page_index + 1,
                "rects": rects,
                "matched_text": c.matched_text,
                "kind": c.kind.as_str(),
                "reason_label": c.reason_label,
                "enabled": c.enabled,
            })
        })
        .collect();
    let count = items.len();
    Ok(json!({
        "candidates": items,
        "count": count,
    }))
}

fn export_redacted_pdf(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    if args.get("document_id").is_some() {
        return Err(ToolError::new(
            "no_running_app",
            "a PDF of a window is redacted through the running ibisOffice (--running-app); give path for a file",
        ));
    }
    let path = args
        .opt_str("path")?
        .ok_or_else(|| ToolError::invalid("give a document_id or a path"))?;
    let source_path = paths::resolve(&service.allow_dirs, path, &[document_types::EXT_PDF], true)?;
    let bytes = read_bounded_file(&source_path, &service.limits, false)?;
    export_redacted_pdf_of_bytes(service, Some(&source_path), &bytes, args)
}

pub(crate) fn export_redacted_pdf_of_bytes(
    service: &Service,
    source_path: Option<&Path>,
    bytes: &[u8],
    args: &Value,
) -> Result<Value, ToolError> {
    if bytes.len() as u64 > service.limits.max_file_size {
        return Err(ToolError::new("file_too_large", "the PDF exceeds --max-file-size"));
    }
    let output_path = paths::resolve(
        &service.allow_dirs,
        args.str_arg("output_path")?,
        &[document_types::EXT_PDF],
        false,
    )?;
    if let Some(src) = source_path
        && same_path(src, &output_path)
    {
        return Err(ToolError::invalid(
            "output_path must differ from the source PDF path (original file must remain untouched)",
        ));
    }
    let audit_path = match args.opt_str("audit_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, JSON_EXTS, false)?),
        None => None,
    };
    // (Their extensions differ, so this holds already; said here too, for the record must never take a PDF's place.)
    if let Some(ap) = &audit_path
        && (same_path(ap, &output_path) || source_path.is_some_and(|src| same_path(src, ap)))
    {
        return Err(ToolError::invalid("audit_path must differ from the source PDF path and from output_path"));
    }
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if output_path.exists() && !overwrite {
        return Err(ToolError::new(
            "file_exists",
            format!("{} already exists (give overwrite: true)", output_path.display()),
        ));
    }
    if let Some(ap) = &audit_path
        && ap.exists()
        && !overwrite
    {
        return Err(ToolError::new(
            "file_exists",
            format!("{} already exists (give overwrite: true)", ap.display()),
        ));
    }

    let password = args.opt_str("password")?.map(ToString::to_string);
    let locale = args.opt_str("locale")?.unwrap_or("ja").to_string();
    let preserve_encryption = args.opt_bool("preserve_encryption")?.unwrap_or(false);
    let mut regions = parse_explicit_regions(args)?;
    let presets = parse_presets(args, false)?;
    let phrases = parse_string_list(args, "phrases")?;
    let mut forbidden_phrases = parse_string_list(args, "forbidden_phrases")?;

    if !presets.is_empty() || !phrases.is_empty() {
        let search_opts = CandidateSearchOptions {
            presets,
            custom_phrases: phrases.clone(),
            password: password.clone(),
            locale,
        };
        let detected = find_pdf_redaction_candidates(bytes, &search_opts)
            .map_err(|e| ToolError::new("unsupported_format", e.to_string()))?;
        for c in &detected {
            regions.extend(c.to_regions());
            if !c.matched_text.is_empty() && !forbidden_phrases.contains(&c.matched_text) {
                forbidden_phrases.push(c.matched_text.clone());
            }
        }
        for p in phrases {
            if !forbidden_phrases.contains(&p) {
                forbidden_phrases.push(p);
            }
        }
    }

    if regions.is_empty() {
        return Err(ToolError::invalid(
            "no redaction regions specified or detected; pass regions, presets, or phrases",
        ));
    }

    let needs_non_ascii_font = regions
        .iter()
        .any(|r| r.reason_label.as_deref().is_some_and(|s| !s.is_ascii()));
    let label_font = if needs_non_ascii_font {
        load_system_cjk_label_font()
    } else {
        None
    };
    if needs_non_ascii_font && label_font.is_none() {
        for r in &mut regions {
            if r.reason_label.as_deref().is_some_and(|s| !s.is_ascii()) {
                r.reason_label = Some("Redacted".to_string());
            }
        }
    }

    let redact_opts = RedactionOptions {
        regions,
        forbidden_phrases,
        password,
        encryption_policy: if preserve_encryption {
            EncryptionPolicy::PreserveSource
        } else {
            EncryptionPolicy::Clear
        },
        label_font,
        ..RedactionOptions::default()
    };

    // Fail-closed: redact_pdf_bytes verifies leak 0 before returning bytes; errors never echo secrets.
    let redacted = redact_pdf_bytes(bytes, &redact_opts)
        .map_err(|e| ToolError::new("redaction_failed", e.to_string()))?;

    // Whole or not at all, as a document is saved.
    write_replacing(&output_path, &redacted.bytes)?;

    // Optional secret-free audit certificate JSON.
    let audit_written = if let Some(ap) = &audit_path {
        let cert = AuditCertificate::from_redaction(&redact_opts, &redacted.report);
        write_replacing(ap, cert.to_json_string().as_bytes())?;
        Some(paths::shown(ap))
    } else {
        None
    };

    Ok(json!({
        "output_path": paths::shown(&output_path),
        "audit_path": audit_written,
        "input_sha256": hex(&redacted.report.input_sha256),
        "output_sha256": hex(&redacted.report.output_sha256),
        "pages_redacted": redacted.report.pages_redacted,
        "glyphs_removed": redacted.report.glyphs_removed,
        "images_redacted": redacted.report.images_redacted,
        "forms_redacted": redacted.report.forms_redacted,
        "vectors_redacted": redacted.report.vectors_redacted,
        "annotations_removed": redacted.report.annotations_removed,
        "form_fields_cleared": redacted.report.form_fields_cleared,
        "signatures_invalidated": redacted.report.signatures_invalidated,
        "leak_check_passed": redacted.report.leak_check.is_clean(),
        "streams_checked": redacted.report.leak_check.streams_checked,
        "pages_checked": redacted.report.leak_check.pages_checked,
    }))
}

fn load_system_cjk_label_font() -> Option<LabelFont> {
    let candidates: &[(&str, u32)] = &[
        (r"C:\Windows\Fonts\BIZ-UDGothicR.ttc", 0),
        (r"C:\Windows\Fonts\YuGothR.ttc", 0),
        (r"C:\Windows\Fonts\msgothic.ttc", 0),
        ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ];
    for &(path, index) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(LabelFont::new(Arc::new(bytes), index));
        }
    }
    None
}

fn same_path(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    ca == cb
}
