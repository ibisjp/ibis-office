// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Primitive 5 (#428):
//! - CBOM x SBOM dependency path analysis (`crypto_agility_analysis` / `crypto_agility_xlsx`, Mermaid + XLSX, cycle-safe)
//! - Signed document PQC re-signing audit (`audit_signed_documents` / `audit_signed_documents_xlsx`, PDF / OOXML / CMS -> XLSX)

use super::{
    MAX_COMPONENT_DEPTH, QuantumClass, check_input_size, classify_algorithm_default,
    extract_crypto_assets, parse_json_bounded, scalar_str, strip_secret_material,
};
use crate::sbom_review::write_dynamic_workbook;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_PATH_DEPTH: usize = 32;
const MAX_PATHS: usize = 2000;
const MAX_ASN1_DEPTH: usize = 32;

/// Structured result of CBOM x SBOM dependency path analysis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CryptoAgilityResult {
    pub vulnerable_assets: Vec<String>,
    pub paths: Vec<Vec<String>>,
    pub cycles_detected: usize,
    pub mermaid: String,
}

fn collect_all_component_names(
    component: &Value,
    depth: usize,
    names: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    if depth > MAX_COMPONENT_DEPTH {
        return Err("CycloneDX component nesting exceeds maximum depth".into());
    }
    if !component.is_object() {
        return Ok(());
    }
    let bom_ref = scalar_str(&component["bom-ref"]);
    let name = scalar_str(&component["name"]);
    if !bom_ref.is_empty() {
        names.insert(
            bom_ref.clone(),
            if name.is_empty() { bom_ref } else { name },
        );
    }
    if let Some(children) = component.get("components").and_then(Value::as_array) {
        for child in children {
            collect_all_component_names(child, depth + 1, names)?;
        }
    }
    Ok(())
}

/// Analyze one or more CycloneDX JSON documents (combined SBOM+CBOM or separate SBOM + CBOM)
/// to find dependency paths from roots to quantum-vulnerable or deprecated cryptographic assets.
pub fn crypto_agility_analysis(inputs: &[(&str, &[u8])]) -> Result<CryptoAgilityResult, String> {
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut explicit_roots: BTreeSet<String> = BTreeSet::new();
    let mut vulnerable: BTreeMap<String, (String, QuantumClass)> = BTreeMap::new();

    for &(label, bytes) in inputs {
        let mut doc = parse_json_bounded(label, bytes)?;
        strip_secret_material(&mut doc);
        if doc["bomFormat"].as_str() != Some("CycloneDX") {
            return Err(format!("{label}: expected CycloneDX JSON"));
        }
        if let Some(meta) = doc.get("metadata").and_then(|m| m.get("component")) {
            let r = scalar_str(&meta["bom-ref"]);
            if !r.is_empty() {
                explicit_roots.insert(r);
            }
            collect_all_component_names(meta, 0, &mut names)?;
        }
        if let Some(comps) = doc.get("components").and_then(Value::as_array) {
            for c in comps {
                collect_all_component_names(c, 0, &mut names)?;
            }
        }
        for asset in extract_crypto_assets(&doc)? {
            if asset.bom_ref.is_empty() {
                continue;
            }
            let class = classify_algorithm_default(
                &asset.name,
                &asset.primitive,
                &asset.curve,
                &asset.parameter_set,
                asset.nist_quantum_security_level,
            );
            if matches!(class, QuantumClass::QuantumVulnerable | QuantumClass::Deprecated) {
                vulnerable.insert(asset.bom_ref.clone(), (asset.name.clone(), class));
            }
        }
        if let Some(deps) = doc.get("dependencies").and_then(Value::as_array) {
            for d in deps {
                let src = scalar_str(&d["ref"]);
                if src.is_empty() {
                    continue;
                }
                in_degree.entry(src.clone()).or_insert(0);
                for key in ["dependsOn", "provides"] {
                    if let Some(targets) = d.get(key).and_then(Value::as_array) {
                        for t in targets.iter().filter_map(Value::as_str) {
                            if t.is_empty() {
                                continue;
                            }
                            if adj.entry(src.clone()).or_default().insert(t.to_string()) {
                                *in_degree.entry(t.to_string()).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut roots: BTreeSet<String> = explicit_roots;
    for (node, &deg) in &in_degree {
        if deg == 0 && !vulnerable.contains_key(node) {
            roots.insert(node.clone());
        }
    }
    // If every node sits inside a cycle (no in-degree 0 node), start from every non-target node with outgoing edges.
    if roots.is_empty() {
        for node in adj.keys() {
            if !vulnerable.contains_key(node) {
                roots.insert(node.clone());
            }
        }
    }

    let mut paths: Vec<Vec<String>> = Vec::new();
    let mut cycles_detected = 0usize;

    for root in &roots {
        let mut stack = vec![root.clone()];
        let mut visited = BTreeSet::new();
        visited.insert(root.clone());
        dfs_vulnerable_paths(
            root,
            &adj,
            &vulnerable,
            &mut stack,
            &mut visited,
            &mut paths,
            &mut cycles_detected,
        );
        if paths.len() >= MAX_PATHS {
            break;
        }
    }

    // Direct standalone vulnerable assets with no incoming path from any root.
    let reached: BTreeSet<String> = paths
        .iter()
        .filter_map(|p| p.last().cloned())
        .collect();
    for vref in vulnerable.keys() {
        if !reached.contains(vref) && paths.len() < MAX_PATHS {
            paths.push(vec![vref.clone()]);
        }
    }

    let mermaid = build_mermaid(&paths, &names, &vulnerable);
    Ok(CryptoAgilityResult {
        vulnerable_assets: vulnerable.keys().cloned().collect(),
        paths,
        cycles_detected,
        mermaid,
    })
}

fn dfs_vulnerable_paths(
    current: &str,
    adj: &BTreeMap<String, BTreeSet<String>>,
    vulnerable: &BTreeMap<String, (String, QuantumClass)>,
    stack: &mut Vec<String>,
    visited: &mut BTreeSet<String>,
    out: &mut Vec<Vec<String>>,
    cycles_detected: &mut usize,
) {
    if out.len() >= MAX_PATHS {
        return;
    }
    if stack.len() > 1 && vulnerable.contains_key(current) {
        out.push(stack.clone());
        return;
    }
    if stack.len() >= MAX_PATH_DEPTH {
        return;
    }
    let Some(neighbors) = adj.get(current) else {
        return;
    };
    for next in neighbors {
        if out.len() >= MAX_PATHS {
            break;
        }
        if visited.contains(next) {
            *cycles_detected += 1;
            continue;
        }
        visited.insert(next.clone());
        stack.push(next.clone());
        dfs_vulnerable_paths(next, adj, vulnerable, stack, visited, out, cycles_detected);
        stack.pop();
        visited.remove(next);
    }
}

fn mermaid_node_id(index: usize) -> String {
    format!("n{index}")
}

fn escape_mermaid_label(raw: &str) -> String {
    raw.replace('"', "'").replace(['\r', '\n'], " ")
}

fn build_mermaid(
    paths: &[Vec<String>],
    names: &BTreeMap<String, String>,
    vulnerable: &BTreeMap<String, (String, QuantumClass)>,
) -> String {
    let mut node_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String)> = BTreeSet::new();
    for path in paths {
        for r in path {
            let next_idx = node_ids.len();
            node_ids
                .entry(r.clone())
                .or_insert_with(|| mermaid_node_id(next_idx));
        }
        for pair in path.windows(2) {
            edges.insert((pair[0].clone(), pair[1].clone()));
        }
    }
    let mut out = String::from("flowchart LR\n");
    for (r, id) in &node_ids {
        let label = names.get(r).map(String::as_str).unwrap_or(r);
        let safe = escape_mermaid_label(label);
        if vulnerable.contains_key(r) {
            out.push_str(&format!("    {id}[\"{safe} (vulnerable)\"]\n"));
        } else {
            out.push_str(&format!("    {id}[\"{safe}\"]\n"));
        }
    }
    for (a, b) in &edges {
        if let (Some(ia), Some(ib)) = (node_ids.get(a), node_ids.get(b)) {
            out.push_str(&format!("    {ia} --> {ib}\n"));
        }
    }
    out
}

/// Export CBOM x SBOM dependency path analysis as an XLSX workbook (plus structured [`CryptoAgilityResult`]).
pub fn crypto_agility_xlsx(inputs: &[(&str, &[u8])]) -> Result<(Vec<u8>, CryptoAgilityResult), String> {
    let result = crypto_agility_analysis(inputs)?;
    let path_rows: Vec<Vec<String>> = result
        .paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            vec![
                (i + 1).to_string(),
                p.first().cloned().unwrap_or_default(),
                p.last().cloned().unwrap_or_default(),
                p.len().saturating_sub(1).to_string(),
                p.join(" -> "),
            ]
        })
        .collect();
    let vuln_rows: Vec<Vec<String>> = result
        .vulnerable_assets
        .iter()
        .map(|v| {
            let count = result
                .paths
                .iter()
                .filter(|p| p.last().map(String::as_str) == Some(v.as_str()))
                .count();
            vec![v.clone(), count.to_string()]
        })
        .collect();
    let mermaid_rows: Vec<Vec<String>> = result
        .mermaid
        .lines()
        .map(|line| vec![line.to_string()])
        .collect();
    let note_rows = vec![
        vec!["Vulnerable assets".into(), result.vulnerable_assets.len().to_string()],
        vec!["Dependency paths".into(), result.paths.len().to_string()],
        vec!["Cycles safely skipped".into(), result.cycles_detected.to_string()],
    ];

    let xlsx = write_dynamic_workbook(vec![
        (
            "Dependency paths".into(),
            vec![
                "Path #".into(),
                "Root".into(),
                "Target asset".into(),
                "Hops".into(),
                "Path".into(),
            ],
            path_rows,
        ),
        (
            "Vulnerable assets".into(),
            vec!["BOM reference".into(), "Reaching paths".into()],
            vuln_rows,
        ),
        (
            "Mermaid".into(),
            vec!["Mermaid diagram".into()],
            mermaid_rows,
        ),
        (
            "Summary".into(),
            vec!["Metric".into(), "Value".into()],
            note_rows,
        ),
    ])?;

    Ok((xlsx, result))
}

// ---------------------------------------------------------------------------
// Signed document PQC re-signing audit (PDF / OOXML / CMS)
// ---------------------------------------------------------------------------

/// One row in the signed document PQC re-signing audit ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedDocAuditRow {
    pub file_name: String,
    pub format: String,
    pub signed_status: String,
    pub signature_algorithm: String,
    pub digest_algorithm: String,
    pub public_key_algorithm: String,
    pub cert_subject: String,
    pub cert_issuer: String,
    pub cert_not_valid_after: String,
    pub quantum_status: String,
    pub resign_required: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default)]
struct CertInfo {
    subject: String,
    issuer: String,
    not_after: String,
    sig_alg: String,
    pub_key_alg: String,
}

#[derive(Clone, Debug, Default)]
struct CmsInfo {
    digest_alg: String,
    sig_alg: String,
    cert: Option<CertInfo>,
}

struct DerTlv<'a> {
    tag: u8,
    content: &'a [u8],
}

fn der_read(data: &[u8]) -> Option<(DerTlv<'_>, &[u8])> {
    let tag = *data.first()?;
    let first = *data.get(1)?;
    let (len, header) = if first < 0x80 {
        (first as usize, 2)
    } else if first == 0x80 {
        // Indefinite length (BER): locate EOC 0x00 0x00 at matching nesting if needed; reject safely here.
        return None;
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | (*data.get(2 + i)? as usize);
        }
        (len, 2 + n)
    };
    let end = header.checked_add(len)?;
    if end > data.len() {
        return None;
    }
    Some((
        DerTlv {
            tag,
            content: &data[header..end],
        },
        &data[end..],
    ))
}

fn der_items(mut data: &[u8]) -> Vec<DerTlv<'_>> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let Some((tlv, rest)) = der_read(data) else {
            break;
        };
        out.push(tlv);
        data = rest;
    }
    out
}

fn decode_oid(content: &[u8]) -> String {
    let mut parts = Vec::new();
    let mut value = 0u64;
    for &b in content {
        value = (value << 7) | (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            if parts.is_empty() {
                let (first, second) = if value < 40 {
                    (0, value)
                } else if value < 80 {
                    (1, value - 40)
                } else {
                    (2, value - 80)
                };
                parts.push(first.to_string());
                parts.push(second.to_string());
            } else {
                parts.push(value.to_string());
            }
            value = 0;
        }
    }
    parts.join(".")
}

fn oid_to_name(oid: &str) -> String {
    match oid {
        "1.2.840.113549.1.1.1" => "RSA".into(),
        "1.2.840.113549.1.1.4" => "MD5withRSA".into(),
        "1.2.840.113549.1.1.5" => "SHA1withRSA".into(),
        "1.2.840.113549.1.1.10" => "RSASSA-PSS".into(),
        "1.2.840.113549.1.1.11" => "SHA256withRSA".into(),
        "1.2.840.113549.1.1.12" => "SHA384withRSA".into(),
        "1.2.840.113549.1.1.13" => "SHA512withRSA".into(),
        "1.2.840.10045.2.1" => "EC".into(),
        "1.2.840.10045.3.1.7" => "P-256".into(),
        "1.3.132.0.34" => "P-384".into(),
        "1.3.132.0.35" => "P-521".into(),
        "1.2.840.10045.4.1" => "SHA1withECDSA".into(),
        "1.2.840.10045.4.3.2" => "SHA256withECDSA".into(),
        "1.2.840.10045.4.3.3" => "SHA384withECDSA".into(),
        "1.2.840.10045.4.3.4" => "SHA512withECDSA".into(),
        "1.3.101.112" => "Ed25519".into(),
        "1.3.101.113" => "Ed448".into(),
        "1.2.840.10040.4.1" => "DSA".into(),
        "1.2.840.10040.4.3" => "SHA1withDSA".into(),
        "2.16.840.1.101.3.4.3.17" => "ML-DSA-44".into(),
        "2.16.840.1.101.3.4.3.18" => "ML-DSA-65".into(),
        "2.16.840.1.101.3.4.3.19" => "ML-DSA-87".into(),
        "2.16.840.1.101.3.4.3.20" => "SLH-DSA-SHA2-128s".into(),
        "2.16.840.1.101.3.4.3.21" => "SLH-DSA-SHA2-128f".into(),
        "1.3.14.3.2.26" => "SHA-1".into(),
        "2.16.840.1.101.3.4.2.1" => "SHA-256".into(),
        "2.16.840.1.101.3.4.2.2" => "SHA-384".into(),
        "2.16.840.1.101.3.4.2.3" => "SHA-512".into(),
        "1.2.840.113549.2.5" => "MD5".into(),
        other => other.to_string(),
    }
}

fn parse_alg_id(tlv: &DerTlv<'_>) -> String {
    if tlv.tag != 0x30 {
        return String::new();
    }
    let items = der_items(tlv.content);
    let Some(first) = items.first().filter(|t| t.tag == 0x06) else {
        return String::new();
    };
    let main = oid_to_name(&decode_oid(first.content));
    if main == "EC"
        && let Some(param) = items.get(1).filter(|t| t.tag == 0x06)
    {
        return format!("EC ({})", oid_to_name(&decode_oid(param.content)));
    }
    main
}

fn parse_x509_dn(data: &[u8]) -> String {
    let mut parts = Vec::new();
    for rdn in der_items(data) {
        if rdn.tag != 0x31 {
            continue;
        }
        for atv in der_items(rdn.content) {
            if atv.tag != 0x30 {
                continue;
            }
            let pair = der_items(atv.content);
            if pair.len() < 2 || pair[0].tag != 0x06 {
                continue;
            }
            let attr = match decode_oid(pair[0].content).as_str() {
                "2.5.4.3" => "CN",
                "2.5.4.6" => "C",
                "2.5.4.10" => "O",
                "2.5.4.11" => "OU",
                _ => continue,
            };
            let val = String::from_utf8_lossy(pair[1].content).to_string();
            parts.push(format!("{attr}={val}"));
        }
    }
    parts.join(", ")
}

fn parse_asn1_time(tlv: &DerTlv<'_>) -> String {
    if !tlv.content.is_ascii() {
        return String::from_utf8_lossy(tlv.content).into_owned();
    }
    let s = std::str::from_utf8(tlv.content).unwrap_or("");
    let b = s.as_bytes();
    if tlv.tag == 0x17 && b.len() >= 12 && b[..12].iter().all(u8::is_ascii_digit) {
        // UTCTime: YYMMDDHHMMSSZ
        let yy: u32 = s[0..2].parse().unwrap_or(0);
        let yyyy = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        return format!("{yyyy:04}-{}-{}T{}:{}:{}Z", &s[2..4], &s[4..6], &s[6..8], &s[8..10], &s[10..12]);
    }
    if tlv.tag == 0x18 && b.len() >= 14 && b[..14].iter().all(u8::is_ascii_digit) {
        // GeneralizedTime: YYYYMMDDHHMMSSZ
        return format!("{}-{}-{}T{}:{}:{}Z", &s[0..4], &s[4..6], &s[6..8], &s[8..10], &s[10..12], &s[12..14]);
    }
    s.to_string()
}

fn parse_x509_cert_der(der: &[u8]) -> Option<CertInfo> {
    let (cert_seq, _) = der_read(der)?;
    if cert_seq.tag != 0x30 {
        return None;
    }
    let outer = der_items(cert_seq.content);
    let tbs = outer.first().filter(|t| t.tag == 0x30)?;
    let sig_alg = outer.get(1).map(parse_alg_id).unwrap_or_default();

    let tbs_items = der_items(tbs.content);
    // Optional [0] version tag at index 0
    let mut idx = 0;
    if tbs_items.first().is_some_and(|t| t.tag == 0xa0) {
        idx = 1;
    }
    // serialNumber (idx), signature (idx+1), issuer (idx+2), validity (idx+3), subject (idx+4), subjectPublicKeyInfo (idx+5)
    let issuer = tbs_items
        .get(idx + 2)
        .filter(|t| t.tag == 0x30)
        .map(|t| parse_x509_dn(t.content))
        .unwrap_or_default();
    let not_after = tbs_items
        .get(idx + 3)
        .filter(|t| t.tag == 0x30)
        .and_then(|v| der_items(v.content).into_iter().nth(1))
        .map(|t| parse_asn1_time(&t))
        .unwrap_or_default();
    let subject = tbs_items
        .get(idx + 4)
        .filter(|t| t.tag == 0x30)
        .map(|t| parse_x509_dn(t.content))
        .unwrap_or_default();
    let pub_key_alg = tbs_items
        .get(idx + 5)
        .filter(|t| t.tag == 0x30)
        .and_then(|spki| der_items(spki.content).into_iter().next())
        .map(|alg| parse_alg_id(&alg))
        .unwrap_or_default();

    Some(CertInfo {
        subject,
        issuer,
        not_after,
        sig_alg,
        pub_key_alg,
    })
}

fn parse_cms_signed_data(der: &[u8]) -> Option<CmsInfo> {
    parse_cms_bounded(der, 0)
}

fn parse_cms_bounded(der: &[u8], depth: usize) -> Option<CmsInfo> {
    if depth > MAX_ASN1_DEPTH {
        return None;
    }
    let (ci_seq, _) = der_read(der)?;
    if ci_seq.tag != 0x30 {
        return None;
    }
    let ci_items = der_items(ci_seq.content);
    // ContentInfo: [contentType OID (1.2.840.113549.1.7.2), [0] EXPLICIT SignedData]
    let content_oid = ci_items.first().filter(|t| t.tag == 0x06)?;
    if decode_oid(content_oid.content) != "1.2.840.113549.1.7.2" {
        return None;
    }
    let explicit_0 = ci_items.get(1).filter(|t| t.tag == 0xa0)?;
    let (sd_seq, _) = der_read(explicit_0.content)?;
    if sd_seq.tag != 0x30 {
        return None;
    }
    let sd_items = der_items(sd_seq.content);
    // SignedData: version (0), digestAlgorithms SET (1), encapContentInfo (2), optional [0] certificates, optional [1] crls, signerInfos SET (last)
    let mut info = CmsInfo::default();
    if let Some(dig_set) = sd_items.get(1).filter(|t| t.tag == 0x31)
        && let Some(first_alg) = der_items(dig_set.content).first()
    {
        info.digest_alg = parse_alg_id(first_alg);
    }
    for item in sd_items.iter().skip(3) {
        if item.tag == 0xa0 && info.cert.is_none() {
            // [0] IMPLICIT CertificateSet
            if let Some((first_cert, _)) = der_read(item.content)
                && first_cert.tag == 0x30
            {
                // Reconstruct full DER slice for first cert
                let cert_len = item.content.len()
                    - der_read(item.content).map(|(_, rest)| rest.len()).unwrap_or(0);
                info.cert = parse_x509_cert_der(&item.content[..cert_len]);
            }
        } else if item.tag == 0x31 {
            // SignerInfos SET
            for si in der_items(item.content) {
                if si.tag != 0x30 {
                    continue;
                }
                let si_items = der_items(si.content);
                // SignerInfo: version (0), sid (1), digestAlgorithm (2), [0] signedAttrs (opt), signatureAlgorithm, signature
                if info.digest_alg.is_empty()
                    && let Some(da) = si_items.get(2)
                {
                    info.digest_alg = parse_alg_id(da);
                }
                let mut pos = 3;
                if si_items.get(pos).is_some_and(|t| t.tag == 0xa0) {
                    pos += 1;
                }
                if let Some(sa) = si_items.get(pos) {
                    info.sig_alg = parse_alg_id(sa);
                }
                break;
            }
        }
    }
    if info.sig_alg.is_empty()
        && let Some(cert) = &info.cert
    {
        info.sig_alg = cert.sig_alg.clone();
    }
    Some(info)
}

fn xml_dsig_uri_to_name(uri: &str) -> String {
    let lower = uri.to_ascii_lowercase();
    if lower.ends_with("#rsa-sha256") {
        "SHA256withRSA".into()
    } else if lower.ends_with("#rsa-sha384") {
        "SHA384withRSA".into()
    } else if lower.ends_with("#rsa-sha512") {
        "SHA512withRSA".into()
    } else if lower.ends_with("#rsa-sha1") {
        "SHA1withRSA".into()
    } else if lower.ends_with("#ecdsa-sha256") {
        "SHA256withECDSA".into()
    } else if lower.ends_with("#ecdsa-sha384") {
        "SHA384withECDSA".into()
    } else if lower.ends_with("#ecdsa-sha512") {
        "SHA512withECDSA".into()
    } else if lower.contains("ml-dsa") {
        "ML-DSA".into()
    } else {
        uri.to_string()
    }
}

fn resign_verdict(sig_alg: &str, pub_key_alg: &str) -> (String, String) {
    let class = classify_algorithm_default(sig_alg, pub_key_alg, "", "", None);
    let resign = match class {
        QuantumClass::QuantumVulnerable => "Required (quantum-vulnerable)",
        QuantumClass::Deprecated => "Required (deprecated)",
        QuantumClass::QuantumSafe | QuantumClass::HybridPqc => "No (PQC compliant)",
        QuantumClass::Unknown => "Review required",
    };
    (class.as_str().into(), resign.into())
}

fn decode_pem_if_present(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.contains("-----BEGIN ") {
        return None;
    }
    let mut b64 = String::new();
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("-----BEGIN ") {
            inside = true;
            continue;
        }
        if t.starts_with("-----END ") {
            break;
        }
        if inside {
            b64.push_str(t);
        }
    }
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

/// Inspect a list of documents (`(file_name, bytes)`) covering PDF, OOXML (`.docx`/`.xlsx`/`.pptx`),
/// detached CMS (`.p7s`/`.p7m`/`.cms`), and unsigned documents for PQC re-signing audit (R6, T9, T12).
pub fn audit_signed_documents(inputs: &[(&str, &[u8])]) -> Result<Vec<SignedDocAuditRow>, String> {
    let mut rows = Vec::new();
    for &(name, bytes) in inputs {
        check_input_size(name, bytes)?;
        let lower = name.to_ascii_lowercase();

        // 1. PDF
        if bytes.starts_with(b"%PDF-") || ibis_doc_model::document_types::name_has_ext(&lower, ibis_doc_model::document_types::EXT_PDF) {
            match ibis_pdf::container::PdfContainer::from_bytes(bytes.to_vec()) {
                Ok(mut container) => match ibis_pdf::signature::inspect_signatures(&mut container) {
                    Ok(sigs) if !sigs.is_empty() => {
                        for sig in sigs {
                            let cms = parse_cms_signed_data(&sig.cms_bytes);
                            let (sig_alg, dig_alg, pk_alg, subj, iss, exp) = match cms {
                                Some(c) => {
                                    let cert = c.cert.unwrap_or_default();
                                    let sa = if !c.sig_alg.is_empty() {
                                        c.sig_alg
                                    } else {
                                        cert.sig_alg
                                    };
                                    (sa, c.digest_alg, cert.pub_key_alg, cert.subject, cert.issuer, cert.not_after)
                                }
                                None => (
                                    sig.sub_filter
                                        .as_ref()
                                        .map(|sf| format!("{sf:?}"))
                                        .unwrap_or_default(),
                                    String::new(),
                                    String::new(),
                                    sig.signer_name.clone().unwrap_or_default(),
                                    String::new(),
                                    String::new(),
                                ),
                            };
                            let (qstatus, resign) = resign_verdict(&sig_alg, &pk_alg);
                            rows.push(SignedDocAuditRow {
                                file_name: name.into(),
                                format: "PDF".into(),
                                signed_status: "Signed".into(),
                                signature_algorithm: sig_alg,
                                digest_algorithm: dig_alg,
                                public_key_algorithm: pk_alg,
                                cert_subject: if subj.is_empty() {
                                    sig.signer_name.unwrap_or_default()
                                } else {
                                    subj
                                },
                                cert_issuer: iss,
                                cert_not_valid_after: exp,
                                quantum_status: qstatus,
                                resign_required: resign,
                                notes: format!("field={} status={:?}", sig.field_name, sig.status),
                            });
                        }
                    }
                    Ok(_) => rows.push(unsigned_row(name, "PDF", "No PDF signature fields found")),
                    Err(e) => rows.push(SignedDocAuditRow {
                        file_name: name.into(),
                        format: "PDF".into(),
                        signed_status: "Unreadable".into(),
                        quantum_status: "unknown".into(),
                        resign_required: "Review required".into(),
                        notes: format!("signature inspection error: {e}"),
                        ..Default::default()
                    }),
                },
                Err(e) => rows.push(SignedDocAuditRow {
                    file_name: name.into(),
                    format: "PDF".into(),
                    signed_status: "Unreadable".into(),
                    quantum_status: "unknown".into(),
                    resign_required: "Review required".into(),
                    notes: format!("PDF parse error: {e}"),
                    ..Default::default()
                }),
            }
            continue;
        }

        // 2. OOXML (.docx / .xlsx / .pptx ZIP package)
        if bytes.starts_with(b"PK\x03\x04")
            && ibis_doc_model::document_types::name_extension(&lower).is_some_and(ibis_doc_model::document_types::is_audit_office_extension)
        {
            match ibis_ooxml::package::Package::open(bytes.to_vec()) {
                Ok(pkg) => match ibis_ooxml::signature::inspect(&pkg) {
                    ibis_ooxml::signature::Inspection::Signed(reports) => {
                        for rep in reports {
                            let xml_sig_alg = pkg
                                .read(&rep.part)
                                .ok()
                                .and_then(|raw| String::from_utf8(raw).ok())
                                .and_then(|xml| {
                                    let doc = roxmltree::Document::parse(&xml).ok()?;
                                    doc.descendants()
                                        .find(|n| n.tag_name().name() == "SignatureMethod")
                                        .and_then(|n| n.attribute("Algorithm"))
                                        .map(xml_dsig_uri_to_name)
                                })
                                .unwrap_or_default();
                            let cert = rep
                                .certificates
                                .first()
                                .and_then(|der| parse_x509_cert_der(der))
                                .unwrap_or_default();
                            let sig_alg = if !xml_sig_alg.is_empty() {
                                xml_sig_alg
                            } else {
                                cert.sig_alg.clone()
                            };
                            let (qstatus, resign) = resign_verdict(&sig_alg, &cert.pub_key_alg);
                            rows.push(SignedDocAuditRow {
                                file_name: name.into(),
                                format: "OOXML".into(),
                                signed_status: "Signed".into(),
                                signature_algorithm: sig_alg,
                                digest_algorithm: String::new(),
                                public_key_algorithm: cert.pub_key_alg,
                                cert_subject: if !cert.subject.is_empty() {
                                    cert.subject
                                } else {
                                    rep.signer.unwrap_or_default()
                                },
                                cert_issuer: cert.issuer,
                                cert_not_valid_after: cert.not_after,
                                quantum_status: qstatus,
                                resign_required: resign,
                                notes: format!("part={} status={:?}", rep.part, rep.status),
                            });
                        }
                    }
                    ibis_ooxml::signature::Inspection::Unsigned => {
                        rows.push(unsigned_row(name, "OOXML", "No XML-DSig signatures found"));
                    }
                    ibis_ooxml::signature::Inspection::Malformed(m) => rows.push(SignedDocAuditRow {
                        file_name: name.into(),
                        format: "OOXML".into(),
                        signed_status: "Malformed".into(),
                        quantum_status: "unknown".into(),
                        resign_required: "Review required".into(),
                        notes: format!("malformed OOXML signature: {m:?}"),
                        ..Default::default()
                    }),
                },
                Err(e) => rows.push(SignedDocAuditRow {
                    file_name: name.into(),
                    format: "OOXML".into(),
                    signed_status: "Unreadable".into(),
                    quantum_status: "unknown".into(),
                    resign_required: "Review required".into(),
                    notes: format!("OOXML package error: {e}"),
                    ..Default::default()
                }),
            }
            continue;
        }

        // 3. Detached / raw CMS (.p7s / .p7m / .cms / PEM / DER SignedData)
        let decoded_pem = decode_pem_if_present(bytes);
        let cms_slice = decoded_pem.as_deref().unwrap_or(bytes);
        if let Some(cms) = parse_cms_signed_data(cms_slice) {
            let cert = cms.cert.unwrap_or_default();
            let sig_alg = if !cms.sig_alg.is_empty() {
                cms.sig_alg
            } else {
                cert.sig_alg
            };
            let (qstatus, resign) = resign_verdict(&sig_alg, &cert.pub_key_alg);
            rows.push(SignedDocAuditRow {
                file_name: name.into(),
                format: "CMS".into(),
                signed_status: "Signed".into(),
                signature_algorithm: sig_alg,
                digest_algorithm: cms.digest_alg,
                public_key_algorithm: cert.pub_key_alg,
                cert_subject: cert.subject,
                cert_issuer: cert.issuer,
                cert_not_valid_after: cert.not_after,
                quantum_status: qstatus,
                resign_required: resign,
                notes: "CMS SignedData".into(),
            });
            continue;
        }

        // 4. Fallback: unsigned or unsupported non-signed document
        let fmt = if lower.ends_with(".p7s") || lower.ends_with(".p7m") || lower.ends_with(".cms") {
            "CMS"
        } else {
            "Other"
        };
        rows.push(unsigned_row(name, fmt, "No digital signature detected"));
    }
    Ok(rows)
}

fn unsigned_row(name: &str, format: &str, note: &str) -> SignedDocAuditRow {
    SignedDocAuditRow {
        file_name: name.into(),
        format: format.into(),
        signed_status: "Unsigned".into(),
        quantum_status: "not-applicable".into(),
        resign_required: "No (unsigned)".into(),
        notes: note.into(),
        ..Default::default()
    }
}

/// Generate the signed document PQC re-signing audit XLSX workbook (`Signed documents`, `Summary`).
pub fn audit_signed_documents_xlsx(
    inputs: &[(&str, &[u8])],
) -> Result<(Vec<u8>, Vec<SignedDocAuditRow>), String> {
    let rows = audit_signed_documents(inputs)?;
    let total = rows.len();
    let signed = rows.iter().filter(|r| r.signed_status == "Signed").count();
    let unsigned = rows.iter().filter(|r| r.signed_status == "Unsigned").count();
    let resign_needed = rows
        .iter()
        .filter(|r| r.resign_required.starts_with("Required"))
        .count();
    let pqc_compliant = rows
        .iter()
        .filter(|r| r.resign_required.contains("PQC compliant"))
        .count();

    let table_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                r.file_name.clone(),
                r.format.clone(),
                r.signed_status.clone(),
                r.signature_algorithm.clone(),
                r.digest_algorithm.clone(),
                r.public_key_algorithm.clone(),
                r.cert_subject.clone(),
                r.cert_issuer.clone(),
                r.cert_not_valid_after.clone(),
                r.quantum_status.clone(),
                r.resign_required.clone(),
                r.notes.clone(),
            ]
        })
        .collect();

    let summary_rows = vec![
        vec!["Total audited entries".into(), total.to_string()],
        vec!["Signed".into(), signed.to_string()],
        vec!["Unsigned".into(), unsigned.to_string()],
        vec!["Re-signing required".into(), resign_needed.to_string()],
        vec!["PQC compliant".into(), pqc_compliant.to_string()],
    ];

    let xlsx = write_dynamic_workbook(vec![
        (
            "Signed documents".into(),
            vec![
                "File".into(),
                "Format".into(),
                "Signed status".into(),
                "Signature algorithm".into(),
                "Digest algorithm".into(),
                "Public key algorithm".into(),
                "Certificate subject".into(),
                "Certificate issuer".into(),
                "Certificate expiry".into(),
                "Quantum status".into(),
                "Re-signing required".into(),
                "Notes".into(),
            ],
            table_rows,
        ),
        (
            "Summary".into(),
            vec!["Metric".into(), "Count".into()],
            summary_rows,
        ),
    ])?;

    Ok((xlsx, rows))
}
