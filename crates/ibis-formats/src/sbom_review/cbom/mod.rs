// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Generic, policy-independent CBOM primitives for post-quantum cryptography (PQC) migration (#428):
//! - TLS scan normalization (`sslyze` JSON, `testssl.sh` JSON, `sslscan` XML) -> CycloneDX 1.6 CBOM JSON + host CSV summary XLSX
//! - External YAML-driven CBOM migration plan ledger (`ibis.cbom.ledger.v1` / compat `sorane.cbom.ledger.v1`) with `bom-ref` carryover
//! - External YAML-driven CBOM compliance checker (`ibis.cbom.compliance.v1` / compat `sorane.cbom.compliance.v1`)
//! - Multi-ledger PQC KPI rollup with snapshot diff (XLSX + CSV)
//! - CBOM x SBOM dependency path analysis (Mermaid + XLSX) and signed document PQC re-signing audit (PDF / OOXML / CMS -> XLSX)

pub mod compliance_and_rollups;
pub mod ledger_profile;
pub mod pqc_insights;
pub mod tls_scan;

pub use compliance_and_rollups::{
    ComplianceReport, ComplianceViolation, RollupOutput, RollupRow, check_cbom, check_cbom_xlsx,
    rollup_ledgers,
};
pub use ledger_profile::{PlanLedgerResult, export_cbom_plan_xlsx};
pub use pqc_insights::{
    CryptoAgilityResult, SignedDocAuditRow, audit_signed_documents, audit_signed_documents_xlsx,
    crypto_agility_analysis, crypto_agility_xlsx,
};
pub use tls_scan::{
    TlsObservation, TlsSummaryStats, parse_tls_scan, tls_observations_to_cdx16_json,
    tls_scan_to_cdx16_json, tls_scan_to_summary_xlsx,
};

use ibis_doc_model::{CellValue, Presentation, sheet::Sheet, sheet_calc::sheet_of_slide};
use serde_json::Value;
use std::collections::BTreeMap;

/// Maximum CBOM / scan / YAML / CSV input size accepted by pure-Rust parsers (64 MiB).
pub const MAX_CBOM_INPUT_BYTES: usize = 64 * 1024 * 1024;
/// Maximum component tree nesting depth when flattening CycloneDX components.
pub(crate) const MAX_COMPONENT_DEPTH: usize = 64;
/// Maximum CSV rows parsed for host attributes or snapshots.
pub(crate) const MAX_CSV_ROWS: usize = 200_000;

/// Canonical and compatibility-alias YAML schema identifiers for ledger profiles.
pub const LEDGER_SCHEMA_CANONICAL: &str = "ibis.cbom.ledger.v1";
pub const LEDGER_SCHEMA_COMPAT: &str = "sorane.cbom.ledger.v1";

/// Canonical and compatibility-alias YAML schema identifiers for compliance profiles.
pub const COMPLIANCE_SCHEMA_CANONICAL: &str = "ibis.cbom.compliance.v1";
pub const COMPLIANCE_SCHEMA_COMPAT: &str = "sorane.cbom.compliance.v1";

pub(crate) fn check_input_size(label: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_CBOM_INPUT_BYTES {
        return Err(format!(
            "{label} exceeds the maximum size of {MAX_CBOM_INPUT_BYTES} bytes"
        ));
    }
    Ok(())
}

pub(crate) fn parse_json_bounded(label: &str, bytes: &[u8]) -> Result<Value, String> {
    check_input_size(label, bytes)?;
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("{label} is not valid UTF-8"))?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(trimmed).map_err(|e| format!("{label}: invalid JSON ({e})"))
}

pub(crate) fn parse_yaml_bounded(label: &str, bytes: &[u8]) -> Result<Value, String> {
    check_input_size(label, bytes)?;
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("{label} is not valid UTF-8"))?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text);
    if trimmed.trim().is_empty() {
        return Err(format!("{label}: empty YAML document"));
    }
    serde_saphyr::from_str::<Value>(trimmed).map_err(|e| format!("{label}: invalid YAML ({e})"))
}

pub(crate) fn scalar_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Remove any raw secret / credential material fields (such as `relatedCryptoMaterialProperties.value`)
/// from a CycloneDX JSON document so secrets are never emitted to output JSON/XLSX/CSV/Mermaid (R7).
pub(crate) fn strip_secret_material(value: &mut Value) {
    strip_secret_material_bounded(value, 0);
}

fn strip_secret_material_bounded(value: &mut Value, depth: usize) {
    if depth > MAX_COMPONENT_DEPTH {
        return;
    }
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(mat)) = map.get_mut("relatedCryptoMaterialProperties") {
                mat.remove("value");
                mat.remove("securedBy");
            }
            map.remove("privateKey");
            map.remove("secretKey");
            for v in map.values_mut() {
                strip_secret_material_bounded(v, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_secret_material_bounded(item, depth + 1);
            }
        }
        _ => {}
    }
}

/// Extracted cryptographic-asset inventory item from a CycloneDX JSON document (never includes secret material values).
#[derive(Clone, Debug, Default)]
pub(crate) struct CryptoAsset {
    pub bom_ref: String,
    pub name: String,
    pub parent: String,
    pub asset_type: String,
    pub oid: String,
    pub primitive: String,
    pub parameter_set: String,
    pub curve: String,
    pub classical_security_level: Option<u64>,
    pub nist_quantum_security_level: Option<u64>,
    pub protocol_type: String,
    pub protocol_version: String,
    pub cert_subject: String,
    pub cert_issuer: String,
    pub cert_not_valid_after: String,
    pub properties: BTreeMap<String, String>,
}

/// Flatten all `cryptographic-asset` components in a CycloneDX BOM (bounded recursion depth).
pub(crate) fn extract_crypto_assets(doc: &Value) -> Result<Vec<CryptoAsset>, String> {
    let mut out = Vec::new();
    if let Some(meta) = doc.get("metadata").and_then(|m| m.get("component")) {
        collect_crypto_components(meta, "", 0, &mut out)?;
    }
    if let Some(components) = doc.get("components").and_then(Value::as_array) {
        for c in components {
            collect_crypto_components(c, "", 0, &mut out)?;
        }
    }
    Ok(out)
}

fn collect_crypto_components(
    component: &Value,
    parent: &str,
    depth: usize,
    out: &mut Vec<CryptoAsset>,
) -> Result<(), String> {
    if depth > MAX_COMPONENT_DEPTH {
        return Err("CycloneDX component nesting exceeds maximum depth".into());
    }
    if !component.is_object() {
        return Err("expected a CycloneDX component object".into());
    }
    let name = scalar_str(&component["name"]);
    let bom_ref = scalar_str(&component["bom-ref"]);
    if component["type"].as_str() == Some("cryptographic-asset") {
        let crypto = &component["cryptoProperties"];
        let algo = &crypto["algorithmProperties"];
        let proto = &crypto["protocolProperties"];
        let cert = &crypto["certificateProperties"];
        let mut properties = BTreeMap::new();
        if let Some(props) = component.get("properties").and_then(Value::as_array) {
            for p in props {
                let k = scalar_str(&p["name"]);
                let v = scalar_str(&p["value"]);
                if !k.is_empty() {
                    // Never copy keys that look like raw secret values.
                    let lower = k.to_ascii_lowercase();
                    if !lower.contains("private_key") && !lower.contains("secret_value") {
                        properties.insert(k, v);
                    }
                }
            }
        }
        out.push(CryptoAsset {
            bom_ref: bom_ref.clone(),
            name: name.clone(),
            parent: parent.to_string(),
            asset_type: scalar_str(&crypto["assetType"]),
            oid: scalar_str(&crypto["oid"]),
            primitive: scalar_str(&algo["primitive"]),
            parameter_set: scalar_str(&algo["parameterSetIdentifier"]),
            curve: scalar_str(&algo["curve"]),
            classical_security_level: algo["classicalSecurityLevel"].as_u64(),
            nist_quantum_security_level: algo["nistQuantumSecurityLevel"].as_u64(),
            protocol_type: scalar_str(&proto["type"]),
            protocol_version: scalar_str(&proto["version"]),
            cert_subject: scalar_str(&cert["subjectName"]),
            cert_issuer: scalar_str(&cert["issuerName"]),
            cert_not_valid_after: scalar_str(&cert["notValidAfter"]),
            properties,
        });
    }
    let next_parent = if !bom_ref.is_empty() {
        bom_ref.as_str()
    } else {
        name.as_str()
    };
    if let Some(children) = component.get("components").and_then(Value::as_array) {
        for child in children {
            collect_crypto_components(child, next_parent, depth + 1, out)?;
        }
    }
    Ok(())
}

/// Built-in technical (non-organizational) quantum-vulnerability classification for well-known
/// cryptographic primitives/algorithms. External YAML profiles can override any entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuantumClass {
    QuantumVulnerable,
    Deprecated,
    QuantumSafe,
    HybridPqc,
    Unknown,
}

impl QuantumClass {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::QuantumVulnerable => "quantum-vulnerable",
            Self::Deprecated => "deprecated",
            Self::QuantumSafe => "quantum-safe",
            Self::HybridPqc => "hybrid-pqc",
            Self::Unknown => "unknown",
        }
    }
}

pub(crate) fn classify_algorithm_default(
    name: &str,
    primitive: &str,
    curve: &str,
    param_set: &str,
    nist_quantum_level: Option<u64>,
) -> QuantumClass {
    let combined = format!(
        "{} {} {} {}",
        name.to_ascii_lowercase(),
        primitive.to_ascii_lowercase(),
        curve.to_ascii_lowercase(),
        param_set.to_ascii_lowercase()
    );
    // Deprecated / broken classical primitives
    if combined.contains("md5")
        || combined.contains("sha-1")
        || combined.contains("sha1")
        || combined.contains("3des")
        || combined.contains("des-ede")
        || combined.contains("rc4")
        || combined.contains("tls 1.0")
        || combined.contains("tls 1.1")
        || combined.contains("tls1.0")
        || combined.contains("tls1.1")
        || combined.contains("sslv")
    {
        return QuantumClass::Deprecated;
    }
    // Hybrid PQC key exchange / composite signatures
    if combined.contains("x25519mlkem")
        || combined.contains("secp256r1mlkem")
        || combined.contains("secp384r1mlkem")
        || combined.contains("mlkem768") && (combined.contains("x25519") || combined.contains("p256"))
        || combined.contains("mlkem1024") && combined.contains("p384")
        || combined.contains("kyber") && combined.contains("x25519")
        || combined.contains("0x11eb")
        || combined.contains("0x11ec")
        || combined.contains("0x11ed")
    {
        return QuantumClass::HybridPqc;
    }
    // Standardized PQC primitives (FIPS 203 / 204 / 205, stateful hash-based)
    if combined.contains("ml-kem")
        || combined.contains("mlkem")
        || combined.contains("ml-dsa")
        || combined.contains("mldsa")
        || combined.contains("slh-dsa")
        || combined.contains("slhdsa")
        || combined.contains("falcon")
        || combined.contains("fn-dsa")
        || combined.contains("xmss")
        || combined.contains("lms")
        || nist_quantum_level.is_some_and(|lvl| lvl >= 1)
    {
        return QuantumClass::QuantumSafe;
    }
    // Asymmetric primitives broken by Shor's algorithm
    if combined.contains("rsa")
        || combined.contains("ecdsa")
        || combined.contains("ecdh")
        || combined.contains("x25519")
        || combined.contains("x448")
        || combined.contains("ed25519")
        || combined.contains("ed448")
        || combined.contains("dsa")
        || combined.contains("dh-")
        || combined.contains("dhe")
        || combined.contains("secp256r1")
        || combined.contains("secp384r1")
        || combined.contains("secp521r1")
        || combined.contains("prime256v1")
        || combined.contains("p-256")
        || combined.contains("p-384")
        || combined.contains("p-521")
        || primitive.eq_ignore_ascii_case("key-agree")
        || primitive.eq_ignore_ascii_case("pke")
    {
        return QuantumClass::QuantumVulnerable;
    }
    // Strong symmetric / hash primitives (Grover-resistant at >= 256-bit)
    if combined.contains("aes-256")
        || combined.contains("aes256")
        || combined.contains("chacha20")
        || combined.contains("sha-256")
        || combined.contains("sha256")
        || combined.contains("sha-384")
        || combined.contains("sha384")
        || combined.contains("sha-512")
        || combined.contains("sha512")
        || combined.contains("sha3-")
    {
        return QuantumClass::QuantumSafe;
    }
    QuantumClass::Unknown
}

/// Minimal RFC 4180 CSV parser (handles quotes, escaped `""`, CRLF/LF, and UTF-8 BOM).
pub(crate) fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    check_input_size("CSV input", bytes)?;
    let text = std::str::from_utf8(bytes).map_err(|_| "CSV input is not valid UTF-8".to_string())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    let mut field_started = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if !field_started => {
                    in_quotes = true;
                    field_started = true;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                        if rows.len() > MAX_CSV_ROWS {
                            return Err(format!("CSV exceeds maximum row limit ({MAX_CSV_ROWS})"));
                        }
                    } else {
                        row.clear();
                    }
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                    if !(row.len() == 1 && row[0].is_empty()) {
                        rows.push(std::mem::take(&mut row));
                        if rows.len() > MAX_CSV_ROWS {
                            return Err(format!("CSV exceeds maximum row limit ({MAX_CSV_ROWS})"));
                        }
                    } else {
                        row.clear();
                    }
                }
                _ => {
                    field.push(ch);
                    field_started = true;
                }
            }
        }
    }
    if in_quotes {
        return Err("CSV has an unclosed quoted field".into());
    }
    if field_started || !row.is_empty() {
        row.push(field);
        if !(row.len() == 1 && row[0].is_empty()) {
            rows.push(row);
        }
    }
    Ok(rows)
}

/// Format rows as RFC 4180 CSV (LF line endings, quotes fields containing `,`, `"`, `\r`, `\n`).
pub(crate) fn format_csv(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    write_csv_row(&mut out, headers);
    for row in rows {
        write_csv_row(&mut out, row);
    }
    out
}

fn write_csv_row(out: &mut String, fields: &[String]) {
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        if field.contains([',', '"', '\r', '\n']) {
            out.push('"');
            for ch in field.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push('\n');
}

/// Read all sheets of an XLSX workbook as `(sheet_name, headers, rows)` using `crate::open`.
pub(crate) fn read_xlsx_tables(
    bytes: &[u8],
) -> Result<Vec<(String, Vec<String>, Vec<Vec<String>>)>, String> {
    check_input_size("XLSX input", bytes)?;
    let opened = crate::open(bytes.to_vec()).map_err(|e| format!("failed to open XLSX: {e}"))?;
    Ok(extract_presentation_tables(&opened.presentation))
}

pub(crate) fn extract_presentation_tables(
    book: &Presentation,
) -> Vec<(String, Vec<String>, Vec<Vec<String>>)> {
    let mut out = Vec::new();
    let Some(wb) = book.workbook.as_ref() else {
        return out;
    };
    for sh_info in &wb.sheets {
        let Some(slide_id) = sh_info.slide else {
            continue;
        };
        let Some(sheet) = book
            .slides
            .iter()
            .find(|s| s.id == slide_id)
            .and_then(sheet_of_slide)
        else {
            continue;
        };
        let (headers, rows) = read_sheet_grid(sheet);
        out.push((sh_info.name.clone(), headers, rows));
    }
    out
}

fn read_sheet_grid(sheet: &Sheet) -> (Vec<String>, Vec<Vec<String>>) {
    let max_col = sheet.cells.iter().map(|c| c.column).max().unwrap_or(0) as usize;
    let max_row = sheet.cells.iter().map(|c| c.row).max().unwrap_or(0);
    if sheet.cells.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let width = max_col + 1;
    let cell_text = |row: u32, col: u32| -> String {
        sheet
            .cell(row, col)
            .map(|c| match &c.value {
                CellValue::Text(s) if c.formula.is_none() => s.clone(),
                CellValue::Number(n) if c.text.is_empty() => n.to_string(),
                CellValue::Bool(b) if c.text.is_empty() => b.to_string(),
                _ => c.text.clone(),
            })
            .unwrap_or_default()
    };
    let headers: Vec<String> = (0..width as u32).map(|c| cell_text(0, c)).collect();
    let mut rows = Vec::new();
    for r in 1..=max_row {
        let row: Vec<String> = (0..width as u32).map(|c| cell_text(r, c)).collect();
        if row.iter().any(|s| !s.is_empty()) {
            rows.push(row);
        }
    }
    (headers, rows)
}
