// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Redaction audit certificate (`*.audit.json`) generation (#405 R19 / T19 / D7).
//!
//! Records only verifiable non-sensitive facts:
//! - SHA-256 of the source PDF and the redacted output PDF
//! - Redacted page numbers, rectangles, and non-sensitive reason labels
//! - Counts of removed items and leak-0 verification summary
//!
//! Security invariant (R19): NEVER records original redacted phrases, substrings of secrets,
//! hashes of secret phrases, or raw signature field names that could contain personal names.
//!
//! This crate touches no file: the caller writes the JSON (`AuditCertificate::to_json_string`).

use std::fmt::Write as _;

use crate::redaction::{RedactionOptions, RedactionReport};

/// Schema identifier for the JSON audit certificate.
pub const AUDIT_SCHEMA_VERSION: &str = "ibis.pdf.redaction.audit.v1";

/// A single redacted region entry in the audit certificate (no original text).
#[derive(Clone, Debug, PartialEq)]
pub struct AuditRegionEntry {
    /// 1-based page number.
    pub page: usize,
    /// `[x0, y0, x1, y1]` in PDF user-space points (bottom-left origin).
    pub rect: [f64; 4],
    /// Optional non-sensitive exemption reason label (e.g. `"5条1号"`).
    pub reason: Option<String>,
}

/// Self-contained audit certificate proving what was redacted and that leak-0 verification passed.
#[derive(Clone, Debug, PartialEq)]
pub struct AuditCertificate {
    pub schema_version: String,
    pub input_sha256: String,
    pub output_sha256: String,
    pub pages_redacted: usize,
    pub glyphs_removed: usize,
    pub images_redacted: usize,
    pub forms_redacted: usize,
    pub vectors_redacted: usize,
    pub annotations_removed: usize,
    pub form_fields_cleared: usize,
    pub signatures_invalidated: bool,
    pub invalidated_signature_count: usize,
    pub leak_check_passed: bool,
    pub leak_findings_count: usize,
    pub streams_checked: usize,
    pub pages_checked: usize,
    pub regions: Vec<AuditRegionEntry>,
}

impl AuditCertificate {
    /// Build an audit certificate from the redaction options and verified report.
    ///
    /// Note: `options.forbidden_phrases` is deliberately never read or serialized into the output;
    /// only redacted page numbers, rectangles, reason labels, hashes, and verification counts are kept.
    pub fn from_redaction(options: &RedactionOptions, report: &RedactionReport) -> Self {
        // limit-ok: bounded by caller-supplied regions already processed in memory
        let mut regions = Vec::with_capacity(options.regions.len());
        for reg in &options.regions {
            let x0 = f64::from(reg.rect.x0.min(reg.rect.x1));
            let y0 = f64::from(reg.rect.y0.min(reg.rect.y1));
            let x1 = f64::from(reg.rect.x0.max(reg.rect.x1));
            let y1 = f64::from(reg.rect.y0.max(reg.rect.y1));
            if (x1 - x0) <= 0.0 || (y1 - y0) <= 0.0 {
                continue;
            }
            let reason = reg
                .reason_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            regions.push(AuditRegionEntry {
                page: reg.page_index + 1,
                rect: [round2(x0), round2(y0), round2(x1), round2(y1)],
                reason,
            });
        }
        Self {
            schema_version: AUDIT_SCHEMA_VERSION.to_string(),
            input_sha256: hex_lower(&report.input_sha256),
            output_sha256: hex_lower(&report.output_sha256),
            pages_redacted: report.pages_redacted,
            glyphs_removed: report.glyphs_removed,
            images_redacted: report.images_redacted,
            forms_redacted: report.forms_redacted,
            vectors_redacted: report.vectors_redacted,
            annotations_removed: report.annotations_removed,
            form_fields_cleared: report.form_fields_cleared,
            signatures_invalidated: report.signatures_invalidated,
            invalidated_signature_count: report.invalidated_signature_fields.len(),
            leak_check_passed: report.leak_check.is_clean(),
            leak_findings_count: report.leak_check.findings.len(),
            streams_checked: report.leak_check.streams_checked,
            pages_checked: report.leak_check.pages_checked,
            regions,
        }
    }

    /// Serialize this audit certificate to deterministic, pretty-printed RFC 8259 JSON.
    pub fn to_json_string(&self) -> String {
        // limit-ok: bounded by redacted regions already in memory
        let mut out = String::with_capacity(512 + self.regions.len().saturating_mul(96));
        out.push_str("{\n");
        let _ = writeln!(out, "  \"schema_version\": {},", json_str(&self.schema_version));
        let _ = writeln!(out, "  \"input_sha256\": {},", json_str(&self.input_sha256));
        let _ = writeln!(out, "  \"output_sha256\": {},", json_str(&self.output_sha256));
        let _ = writeln!(out, "  \"pages_redacted\": {},", self.pages_redacted);
        let _ = writeln!(out, "  \"glyphs_removed\": {},", self.glyphs_removed);
        let _ = writeln!(out, "  \"images_redacted\": {},", self.images_redacted);
        let _ = writeln!(out, "  \"forms_redacted\": {},", self.forms_redacted);
        let _ = writeln!(out, "  \"vectors_redacted\": {},", self.vectors_redacted);
        let _ = writeln!(out, "  \"annotations_removed\": {},", self.annotations_removed);
        let _ = writeln!(out, "  \"form_fields_cleared\": {},", self.form_fields_cleared);
        let _ = writeln!(
            out,
            "  \"signatures_invalidated\": {},",
            self.signatures_invalidated
        );
        let _ = writeln!(
            out,
            "  \"invalidated_signature_count\": {},",
            self.invalidated_signature_count
        );
        out.push_str("  \"verification\": {\n");
        let _ = writeln!(out, "    \"passed\": {},", self.leak_check_passed);
        let _ = writeln!(out, "    \"findings_count\": {},", self.leak_findings_count);
        let _ = writeln!(out, "    \"streams_checked\": {},", self.streams_checked);
        let _ = writeln!(out, "    \"pages_checked\": {}", self.pages_checked);
        out.push_str("  },\n");
        if self.regions.is_empty() {
            out.push_str("  \"regions\": []\n");
        } else {
            out.push_str("  \"regions\": [\n");
            for (i, reg) in self.regions.iter().enumerate() {
                out.push_str("    {\n");
                let _ = writeln!(out, "      \"page\": {},", reg.page);
                let _ = writeln!(
                    out,
                    "      \"rect\": [{:.2}, {:.2}, {:.2}, {:.2}],",
                    reg.rect[0], reg.rect[1], reg.rect[2], reg.rect[3]
                );
                match &reg.reason {
                    Some(reason) => {
                        let _ = writeln!(out, "      \"reason\": {}", json_str(reason));
                    }
                    None => {
                        out.push_str("      \"reason\": null\n");
                    }
                }
                if i + 1 < self.regions.len() {
                    out.push_str("    },\n");
                } else {
                    out.push_str("    }\n");
                }
            }
            out.push_str("  ]\n");
        }
        out.push_str("}\n");
        out
    }
}

/// Format a 32-byte SHA-256 digest as lowercase 64-character hex.
pub fn hex_lower(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn json_str(s: &str) -> String {
    // limit-ok: bounded by caller-supplied short label/hash string in memory
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
