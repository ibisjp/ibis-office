// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Primitive 1 (#428): Offline TLS scanner normalization (`sslyze` JSON, `testssl.sh` JSON, `sslscan` XML)
//! to CycloneDX 1.6 observed CBOM JSON and host-attribute CSV joined summary XLSX.

use super::{check_input_size, parse_csv, parse_json_bounded, scalar_str, strip_secret_material};
use crate::sbom_review::write_dynamic_workbook;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Normalized TLS observation for one scanned endpoint (`host:port`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TlsObservation {
    pub scanner: String,
    pub host: String,
    pub port: u16,
    pub tls_versions: BTreeSet<String>,
    pub hybrid_pqc_groups: BTreeSet<String>,
    pub cipher_suites: BTreeSet<String>,
    pub cert_subject: String,
    pub cert_issuer: String,
    pub cert_not_valid_after: String,
    pub cert_signature_algorithm: String,
    pub cert_public_key_algorithm: String,
    pub cert_public_key_bits: Option<u32>,
}

impl TlsObservation {
    pub fn has_legacy_tls(&self) -> bool {
        self.tls_versions.iter().any(|v| {
            matches!(
                v.as_str(),
                "SSL 2.0" | "SSL 3.0" | "TLS 1.0" | "TLS 1.1"
            )
        })
    }

    pub fn supports_tls13(&self) -> bool {
        self.tls_versions.contains("TLS 1.3")
    }

    pub fn supports_hybrid_pqc(&self) -> bool {
        !self.hybrid_pqc_groups.is_empty()
    }
}

/// Summary statistics returned alongside the TLS summary XLSX.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TlsSummaryStats {
    pub total_hosts: usize,
    pub legacy_tls_hosts: usize,
    pub no_tls13_hosts: usize,
    pub hybrid_pqc_hosts: usize,
    pub unmatched_hosts: usize,
}

/// Normalize well-known hybrid PQC key-exchange group names / IANA codepoints (RFC / IETF TLS hybrid drafts).
pub(crate) fn detect_hybrid_groups_in_text(text: &str, out: &mut BTreeSet<String>) {
    let lower = text.to_ascii_lowercase();
    let trimmed = lower.trim();
    if lower.contains("x25519mlkem768")
        || lower.contains("x25519_mlkem768")
        || lower.contains("0x11ec")
        || trimmed == "4588"
    {
        out.insert("X25519MLKEM768 (0x11EC)".into());
    }
    if lower.contains("secp256r1mlkem768")
        || lower.contains("p256_mlkem768")
        || lower.contains("0x11eb")
        || trimmed == "4587"
    {
        out.insert("SecP256r1MLKEM768 (0x11EB)".into());
    }
    if lower.contains("secp384r1mlkem1024")
        || lower.contains("p384_mlkem1024")
        || lower.contains("0x11ed")
        || trimmed == "4589"
    {
        out.insert("SecP384r1MLKEM1024 (0x11ED)".into());
    }
    if lower.contains("x25519kyber768") || lower.contains("0x6399") {
        out.insert("X25519Kyber768Draft00 (0x6399)".into());
    }
}

fn normalize_tls_version(raw: &str) -> Option<&'static str> {
    let clean = raw
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "");
    if clean.contains("ssl2") || clean == "sslv2" {
        Some("SSL 2.0")
    } else if clean.contains("ssl3") || clean == "sslv3" {
        Some("SSL 3.0")
    } else if clean == "tls1" || clean == "tls10" || clean == "tls1.0" || clean == "tlsv1" || clean == "tlsv1.0" || clean == "tls1.0" {
        Some("TLS 1.0")
    } else if clean == "tls11" || clean == "tls1.1" || clean == "tlsv1.1" {
        Some("TLS 1.1")
    } else if clean == "tls12" || clean == "tls1.2" || clean == "tlsv1.2" {
        Some("TLS 1.2")
    } else if clean == "tls13" || clean == "tls1.3" || clean == "tlsv1.3" {
        Some("TLS 1.3")
    } else {
        None
    }
}

/// Auto-detect and parse a `sslyze` JSON, `testssl.sh` JSON, or `sslscan` XML scan file.
pub fn parse_tls_scan(name: &str, bytes: &[u8]) -> Result<Vec<TlsObservation>, String> {
    check_input_size(name, bytes)?;
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("{name}: TLS scan input is not valid UTF-8"))?;
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text).trim_start();
    if trimmed.is_empty() {
        return Err(format!("{name}: empty TLS scan input"));
    }
    if trimmed.starts_with('<') {
        return parse_sslscan_xml(name, trimmed);
    }
    let val = parse_json_bounded(name, bytes)?;
    if val.get("server_scan_results").is_some() {
        parse_sslyze_json(&val)
    } else if val.is_array() || val.get("scanResult").is_some() || val.get("findings").is_some() {
        parse_testssl_json(&val)
    } else {
        Err(format!(
            "{name}: unrecognized TLS scan JSON (expected sslyze or testssl.sh format)"
        ))
    }
}

fn parse_sslyze_json(doc: &Value) -> Result<Vec<TlsObservation>, String> {
    let Some(results) = doc.get("server_scan_results").and_then(Value::as_array) else {
        return Err("sslyze JSON missing server_scan_results array".into());
    };
    let mut out = Vec::new();
    for entry in results {
        let loc = &entry["server_location"];
        let host = scalar_str(&loc["hostname"]);
        if host.is_empty() {
            continue;
        }
        let port = loc["port"].as_u64().unwrap_or(443).min(65535) as u16;
        let scan = &entry["scan_result"];
        let mut obs = TlsObservation {
            scanner: "sslyze".into(),
            host,
            port,
            ..Default::default()
        };
        let proto_keys = [
            ("ssl_2_0_cipher_suites", "SSL 2.0"),
            ("ssl_3_0_cipher_suites", "SSL 3.0"),
            ("tls_1_0_cipher_suites", "TLS 1.0"),
            ("tls_1_1_cipher_suites", "TLS 1.1"),
            ("tls_1_2_cipher_suites", "TLS 1.2"),
            ("tls_1_3_cipher_suites", "TLS 1.3"),
        ];
        for (key, ver_label) in proto_keys {
            let suite_res = &scan[key]["result"];
            if let Some(accepted) = suite_res
                .get("accepted_cipher_suites")
                .and_then(Value::as_array)
                && !accepted.is_empty()
            {
                obs.tls_versions.insert(ver_label.into());
                for item in accepted {
                    let cname = scalar_str(&item["cipher_suite"]["name"]);
                    if !cname.is_empty() {
                        detect_hybrid_groups_in_text(&cname, &mut obs.hybrid_pqc_groups);
                        obs.cipher_suites.insert(cname);
                    }
                    if let Some(ephem) = item.get("ephemeral_key") {
                        let curve = scalar_str(&ephem["curve_name"]);
                        let group = scalar_str(&ephem["group_name"]);
                        let ktype = scalar_str(&ephem["type_name"]);
                        for s in [&curve, &group, &ktype] {
                            detect_hybrid_groups_in_text(s, &mut obs.hybrid_pqc_groups);
                        }
                    }
                }
            }
        }
        // Elliptic curves / supported groups plugin (sslyze >= 6 or custom hybrid group outputs)
        for curves_key in ["elliptic_curves", "supported_groups", "tls_1_3_groups"] {
            let res = &scan[curves_key]["result"];
            for list_key in ["supported_curves", "supported_groups", "accepted_groups"] {
                if let Some(list) = res.get(list_key).and_then(Value::as_array) {
                    for g in list {
                        let name = scalar_str(&g["name"]);
                        let code = scalar_str(&g["openssl_nid"]);
                        let id = scalar_str(&g["id"]);
                        let raw = if name.is_empty() { scalar_str(g) } else { name };
                        for s in [&raw, &code, &id] {
                            detect_hybrid_groups_in_text(s, &mut obs.hybrid_pqc_groups);
                        }
                    }
                }
            }
        }
        // Certificate info
        if let Some(deployments) = scan["certificate_info"]["result"]["certificate_deployments"].as_array()
            && let Some(first) = deployments.first()
            && let Some(chain) = first["received_certificate_chain"].as_array()
            && let Some(leaf) = chain.first()
        {
            obs.cert_subject = extract_sslyze_dn(&leaf["subject"]);
            obs.cert_issuer = extract_sslyze_dn(&leaf["issuer"]);
            obs.cert_not_valid_after = scalar_str(&leaf["not_valid_after_utc"]);
            if obs.cert_not_valid_after.is_empty() {
                obs.cert_not_valid_after = scalar_str(&leaf["not_valid_after"]);
            }
            obs.cert_signature_algorithm = scalar_str(&leaf["signature_algorithm_oid"]["name"]);
            if obs.cert_signature_algorithm.is_empty() {
                obs.cert_signature_algorithm = scalar_str(&leaf["signature_hash_algorithm"]["name"]);
            }
            let pk = &leaf["public_key"];
            obs.cert_public_key_algorithm = scalar_str(&pk["algorithm"]);
            obs.cert_public_key_bits = pk["key_size"].as_u64().map(|n| n as u32);
        }
        out.push(obs);
    }
    Ok(out)
}

fn extract_sslyze_dn(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    let rfc = scalar_str(&val["rfc4514_string"]);
    if !rfc.is_empty() {
        return rfc;
    }
    if let Some(attrs) = val.get("attributes").and_then(Value::as_array) {
        let parts: Vec<String> = attrs
            .iter()
            .filter_map(|a| {
                let k = a["oid"]["name"].as_str()?;
                let v = a["value"].as_str()?;
                Some(format!("{k}={v}"))
            })
            .collect();
        return parts.join(", ");
    }
    String::new()
}

fn parse_testssl_json(doc: &Value) -> Result<Vec<TlsObservation>, String> {
    let mut flat_items: Vec<&Value> = Vec::new();
    if let Some(arr) = doc.as_array() {
        flat_items.extend(arr.iter());
    } else if let Some(results) = doc.get("scanResult").and_then(Value::as_array) {
        for sr in results {
            for section in ["protocols", "ciphers", "pfs", "serverDefaults", "vulnerabilities", "findings"] {
                if let Some(list) = sr.get(section).and_then(Value::as_array) {
                    flat_items.extend(list.iter());
                }
            }
        }
    } else if let Some(findings) = doc.get("findings").and_then(Value::as_array) {
        flat_items.extend(findings.iter());
    }

    let mut by_endpoint: BTreeMap<(String, u16), TlsObservation> = BTreeMap::new();
    for item in flat_items {
        if !item.is_object() {
            continue;
        }
        let id = scalar_str(&item["id"]);
        let finding = scalar_str(&item["finding"]);
        let ip_or_host = {
            let ip = scalar_str(&item["ip"]);
            let fqdn = scalar_str(&item["fqdn/ip"]);
            let host = scalar_str(&item["host"]);
            if !host.is_empty() {
                host
            } else if !fqdn.is_empty() {
                fqdn.split('/').next().unwrap_or(&fqdn).to_string()
            } else {
                ip.split('/').next().unwrap_or(&ip).to_string()
            }
        };
        if ip_or_host.is_empty() {
            continue;
        }
        let port = scalar_str(&item["port"]).parse::<u16>().unwrap_or(443);
        let obs = by_endpoint
            .entry((ip_or_host.clone(), port))
            .or_insert_with(|| TlsObservation {
                scanner: "testssl.sh".into(),
                host: ip_or_host,
                port,
                ..Default::default()
            });

        let finding_lower = finding.to_ascii_lowercase();
        let offered = finding_lower.contains("offered") && !finding_lower.contains("not offered");
        if let Some(ver) = normalize_tls_version(&id)
            && offered
        {
            obs.tls_versions.insert(ver.into());
        }
        if id.to_ascii_lowercase().contains("curve")
            || id.to_ascii_lowercase().contains("pfs")
            || id.to_ascii_lowercase().contains("pqc")
            || id.to_ascii_lowercase().contains("kem")
            || id.to_ascii_lowercase().contains("group")
            || id.to_ascii_lowercase().contains("cipher")
        {
            detect_hybrid_groups_in_text(&finding, &mut obs.hybrid_pqc_groups);
        }
        if id.starts_with("cipher") && !finding.is_empty() && !finding_lower.contains("not offered") {
            obs.cipher_suites.insert(finding.clone());
        }
        match id.as_str() {
            "cert_commonName" | "cert_subject" if obs.cert_subject.is_empty() => {
                obs.cert_subject = finding;
            }
            "cert_caIssuers" | "cert_issuer" if obs.cert_issuer.is_empty() => {
                obs.cert_issuer = finding;
            }
            "cert_notAfter" => {
                obs.cert_not_valid_after = finding;
            }
            "cert_signatureAlgorithm" => {
                obs.cert_signature_algorithm = finding;
            }
            "cert_keySize" => {
                let parts: Vec<&str> = finding.split_whitespace().collect();
                if let Some(first) = parts.first() {
                    obs.cert_public_key_algorithm = (*first).to_string();
                }
                for p in parts {
                    if let Ok(bits) = p.parse::<u32>() {
                        obs.cert_public_key_bits = Some(bits);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(by_endpoint.into_values().collect())
}

fn parse_sslscan_xml(name: &str, text: &str) -> Result<Vec<TlsObservation>, String> {
    let doc = roxmltree::Document::parse(text)
        .map_err(|e| format!("{name}: invalid sslscan XML ({e})"))?;
    let mut out = Vec::new();
    for node in doc.descendants().filter(|n| n.has_tag_name("ssltest")) {
        let host = node.attribute("host").unwrap_or_default().trim().to_string();
        if host.is_empty() {
            continue;
        }
        let port = node
            .attribute("port")
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(443);
        let mut obs = TlsObservation {
            scanner: "sslscan".into(),
            host,
            port,
            ..Default::default()
        };
        for child in node.descendants() {
            match child.tag_name().name() {
                "protocol" => {
                    let enabled = child.attribute("enabled").unwrap_or("0") == "1";
                    let ptype = child.attribute("type").unwrap_or_default();
                    let pver = child.attribute("version").unwrap_or_default();
                    if enabled
                        && let Some(ver) = normalize_tls_version(&format!("{ptype}{pver}"))
                    {
                        obs.tls_versions.insert(ver.into());
                    }
                }
                "cipher" => {
                    let status = child.attribute("status").unwrap_or_default();
                    if status.eq_ignore_ascii_case("accepted")
                        || status.eq_ignore_ascii_case("preferred")
                    {
                        if let Some(sv) = child.attribute("sslversion")
                            && let Some(ver) = normalize_tls_version(sv)
                        {
                            obs.tls_versions.insert(ver.into());
                        }
                        if let Some(c) = child.attribute("cipher") {
                            detect_hybrid_groups_in_text(c, &mut obs.hybrid_pqc_groups);
                            obs.cipher_suites.insert(c.to_string());
                        }
                        for attr in ["curve", "keyexchange", "group", "ecdhebits"] {
                            if let Some(v) = child.attribute(attr) {
                                detect_hybrid_groups_in_text(v, &mut obs.hybrid_pqc_groups);
                            }
                        }
                    }
                }
                "group" => {
                    if let Some(sv) = child.attribute("sslversion")
                        && let Some(ver) = normalize_tls_version(sv)
                    {
                        obs.tls_versions.insert(ver.into());
                    }
                    for attr in ["name", "id"] {
                        if let Some(v) = child.attribute(attr) {
                            detect_hybrid_groups_in_text(v, &mut obs.hybrid_pqc_groups);
                        }
                    }
                }
                "certificate" if obs.cert_subject.is_empty() => {
                    for cnode in child.children().filter(|n| n.is_element()) {
                        let txt = cnode.text().unwrap_or_default().trim().to_string();
                        match cnode.tag_name().name() {
                            "subject" => obs.cert_subject = txt,
                            "issuer" => obs.cert_issuer = txt,
                            "not-valid-after" => obs.cert_not_valid_after = txt,
                            "signature-algorithm" => obs.cert_signature_algorithm = txt,
                            "pk" => {
                                obs.cert_public_key_algorithm =
                                    cnode.attribute("type").unwrap_or_default().to_string();
                                obs.cert_public_key_bits = cnode
                                    .attribute("bits")
                                    .and_then(|b| b.parse::<u32>().ok());
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(obs);
    }
    Ok(out)
}

/// Convert normalized TLS observations into a CycloneDX 1.6 observed CBOM JSON document.
pub fn tls_observations_to_cdx16_json(
    source_name: &str,
    observations: &[TlsObservation],
) -> Result<Value, String> {
    let mut components = Vec::new();
    let mut dependencies = Vec::new();

    for obs in observations {
        let host_ref = format!("host:{}:{}", obs.host, obs.port);
        let mut host_deps = Vec::new();
        components.push(json!({
            "type": "service",
            "bom-ref": host_ref,
            "name": format!("{}:{}", obs.host, obs.port),
            "properties": [
                { "name": "cbom:tls:host", "value": obs.host },
                { "name": "cbom:tls:port", "value": obs.port.to_string() },
                { "name": "cbom:tls:scanner", "value": obs.scanner },
                { "name": "cbom:tls:legacy", "value": obs.has_legacy_tls().to_string() },
                { "name": "cbom:tls:tls13", "value": obs.supports_tls13().to_string() },
                { "name": "cbom:tls:hybrid_pqc", "value": obs.supports_hybrid_pqc().to_string() },
            ]
        }));

        for ver in &obs.tls_versions {
            let slug = ver.to_ascii_lowercase().replace([' ', '.'], "-");
            let proto_ref = format!("tls:{}:{}:{}", obs.host, obs.port, slug);
            host_deps.push(proto_ref.clone());
            let mut props = vec![
                json!({ "name": "cbom:tls:host", "value": obs.host }),
                json!({ "name": "cbom:tls:port", "value": obs.port.to_string() }),
            ];
            if ver == "TLS 1.3" && !obs.hybrid_pqc_groups.is_empty() {
                props.push(json!({
                    "name": "cbom:tls:hybrid_groups",
                    "value": obs.hybrid_pqc_groups.iter().cloned().collect::<Vec<_>>().join(", ")
                }));
            }
            components.push(json!({
                "type": "cryptographic-asset",
                "bom-ref": proto_ref,
                "name": ver,
                "cryptoProperties": {
                    "assetType": "protocol",
                    "protocolProperties": {
                        "type": "tls",
                        "version": ver.strip_prefix("TLS ").or_else(|| ver.strip_prefix("SSL ")).unwrap_or(ver),
                    }
                },
                "properties": props
            }));
        }

        for grp in &obs.hybrid_pqc_groups {
            let slug = grp
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>();
            let grp_ref = format!("kex:{}:{}:{}", obs.host, obs.port, slug);
            host_deps.push(grp_ref.clone());
            components.push(json!({
                "type": "cryptographic-asset",
                "bom-ref": grp_ref,
                "name": grp,
                "cryptoProperties": {
                    "assetType": "algorithm",
                    "algorithmProperties": {
                        "primitive": "kem",
                        "parameterSetIdentifier": grp,
                        "nistQuantumSecurityLevel": if grp.contains("1024") { 5 } else { 3 }
                    }
                },
                "properties": [
                    { "name": "cbom:tls:host", "value": obs.host },
                    { "name": "cbom:tls:hybrid_pqc", "value": "true" }
                ]
            }));
        }

        if !obs.cert_subject.is_empty()
            || !obs.cert_issuer.is_empty()
            || !obs.cert_not_valid_after.is_empty()
        {
            let cert_ref = format!("cert:{}:{}", obs.host, obs.port);
            host_deps.push(cert_ref.clone());
            let mut cert_props = serde_json::Map::new();
            if !obs.cert_subject.is_empty() {
                cert_props.insert("subjectName".into(), json!(obs.cert_subject));
            }
            if !obs.cert_issuer.is_empty() {
                cert_props.insert("issuerName".into(), json!(obs.cert_issuer));
            }
            if !obs.cert_not_valid_after.is_empty() {
                cert_props.insert("notValidAfter".into(), json!(obs.cert_not_valid_after));
            }
            let mut extra_props = vec![
                json!({ "name": "cbom:tls:host", "value": obs.host }),
            ];
            if !obs.cert_signature_algorithm.is_empty() {
                extra_props.push(json!({
                    "name": "cbom:cert:signature_algorithm",
                    "value": obs.cert_signature_algorithm
                }));
            }
            if !obs.cert_public_key_algorithm.is_empty() {
                extra_props.push(json!({
                    "name": "cbom:cert:public_key_algorithm",
                    "value": obs.cert_public_key_algorithm
                }));
            }
            if let Some(bits) = obs.cert_public_key_bits {
                extra_props.push(json!({
                    "name": "cbom:cert:public_key_bits",
                    "value": bits.to_string()
                }));
            }
            components.push(json!({
                "type": "cryptographic-asset",
                "bom-ref": cert_ref,
                "name": if obs.cert_subject.is_empty() {
                    format!("TLS certificate ({}:{})", obs.host, obs.port)
                } else {
                    obs.cert_subject.clone()
                },
                "cryptoProperties": {
                    "assetType": "certificate",
                    "certificateProperties": Value::Object(cert_props)
                },
                "properties": extra_props
            }));
        }

        dependencies.push(json!({
            "ref": host_ref,
            "dependsOn": host_deps
        }));
    }

    let mut bom = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "bom-ref": "tls-observation-root",
                "name": source_name
            }
        },
        "components": components,
        "dependencies": dependencies
    });
    strip_secret_material(&mut bom);
    Ok(bom)
}

/// Parse a TLS scan file and return CycloneDX 1.6 CBOM JSON bytes (pretty-printed UTF-8).
pub fn tls_scan_to_cdx16_json(input: (&str, &[u8])) -> Result<Vec<u8>, String> {
    let observations = parse_tls_scan(input.0, input.1)?;
    let bom = tls_observations_to_cdx16_json(input.0, &observations)?;
    serde_json::to_vec_pretty(&bom).map_err(|e| format!("failed to serialize CBOM JSON: {e}"))
}

#[derive(Clone, Debug, Default)]
struct HostMeta {
    system_name: String,
    owner: String,
    group: String,
}

fn parse_host_csv(bytes: &[u8]) -> Result<BTreeMap<String, HostMeta>, String> {
    let rows = parse_csv(bytes)?;
    let mut map = BTreeMap::new();
    let Some(header) = rows.first() else {
        return Ok(map);
    };
    let find_col = |names: &[&str]| -> Option<usize> {
        header.iter().position(|h| {
            let k = h.trim().to_ascii_lowercase();
            names.iter().any(|n| k == *n)
        })
    };
    let host_col = find_col(&["host", "hostname", "fqdn"])
        .ok_or_else(|| "host CSV is missing required 'host' column".to_string())?;
    let sys_col = find_col(&["system_name", "system", "service"]);
    let owner_col = find_col(&["owner", "assignee"]);
    let group_col = find_col(&["group", "team", "department"]);

    for row in rows.iter().skip(1) {
        let host = row
            .get(host_col)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if host.is_empty() {
            continue;
        }
        map.insert(
            host,
            HostMeta {
                system_name: sys_col
                    .and_then(|i| row.get(i))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default(),
                owner: owner_col
                    .and_then(|i| row.get(i))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default(),
                group: group_col
                    .and_then(|i| row.get(i))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default(),
            },
        );
    }
    Ok(map)
}

/// Parse one or more TLS scan files, join optional host attribute CSV (`host,system_name,owner,group`),
/// and generate the TLS PQC readiness summary XLSX workbook.
pub fn tls_scan_to_summary_xlsx(
    scans: &[(&str, &[u8])],
    hosts_csv: Option<(&str, &[u8])>,
) -> Result<(Vec<u8>, TlsSummaryStats), String> {
    let mut observations = Vec::new();
    let mut artifacts = Vec::new();
    for &(name, bytes) in scans {
        observations.extend(parse_tls_scan(name, bytes)?);
        artifacts.push(vec![
            "TLS scan".into(),
            name.into(),
            format!("{:x}", Sha256::digest(bytes)),
        ]);
    }
    let host_map = match hosts_csv {
        Some((name, bytes)) => {
            artifacts.push(vec![
                "Host attributes CSV".into(),
                name.into(),
                format!("{:x}", Sha256::digest(bytes)),
            ]);
            parse_host_csv(bytes)?
        }
        None => BTreeMap::new(),
    };

    let mut stats = TlsSummaryStats::default();
    let mut per_system: BTreeMap<(String, String, String), [usize; 4]> = BTreeMap::new();
    let mut host_rows = Vec::new();

    for obs in &observations {
        stats.total_hosts += 1;
        let legacy = obs.has_legacy_tls();
        let no_tls13 = !obs.supports_tls13();
        let hybrid = obs.supports_hybrid_pqc();
        if legacy {
            stats.legacy_tls_hosts += 1;
        }
        if no_tls13 {
            stats.no_tls13_hosts += 1;
        }
        if hybrid {
            stats.hybrid_pqc_hosts += 1;
        }

        let key = obs.host.to_ascii_lowercase();
        let meta = host_map.get(&key);
        if meta.is_none() && hosts_csv.is_some() {
            stats.unmatched_hosts += 1;
        }
        let sys_name = meta
            .map(|m| m.system_name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Unassigned")
            .to_string();
        let owner = meta.map(|m| m.owner.clone()).unwrap_or_default();
        let group = meta.map(|m| m.group.clone()).unwrap_or_default();

        let counts = per_system
            .entry((sys_name.clone(), owner.clone(), group.clone()))
            .or_insert([0; 4]);
        counts[0] += 1;
        if legacy {
            counts[1] += 1;
        }
        if no_tls13 {
            counts[2] += 1;
        }
        if hybrid {
            counts[3] += 1;
        }

        host_rows.push(vec![
            obs.host.clone(),
            obs.port.to_string(),
            sys_name,
            owner,
            group,
            obs.tls_versions.iter().cloned().collect::<Vec<_>>().join(", "),
            if legacy { "Yes" } else { "No" }.into(),
            if !no_tls13 { "Yes" } else { "No" }.into(),
            if hybrid { "Yes" } else { "No" }.into(),
            obs.hybrid_pqc_groups.iter().cloned().collect::<Vec<_>>().join(", "),
            obs.cert_subject.clone(),
            obs.cert_issuer.clone(),
            obs.cert_not_valid_after.clone(),
            obs.cert_signature_algorithm.clone(),
            obs.scanner.clone(),
        ]);
    }

    let summary_rows = vec![
        vec!["Total hosts".into(), stats.total_hosts.to_string()],
        vec!["TLS 1.1 or older".into(), stats.legacy_tls_hosts.to_string()],
        vec!["No TLS 1.3".into(), stats.no_tls13_hosts.to_string()],
        vec!["Hybrid PQC enabled".into(), stats.hybrid_pqc_hosts.to_string()],
        vec!["Unmatched hosts (CSV)".into(), stats.unmatched_hosts.to_string()],
    ];

    let system_rows: Vec<Vec<String>> = per_system
        .into_iter()
        .map(|((sys, owner, group), c)| {
            vec![
                sys,
                owner,
                group,
                c[0].to_string(),
                c[1].to_string(),
                c[2].to_string(),
                c[3].to_string(),
            ]
        })
        .collect();

    let xlsx = write_dynamic_workbook(vec![
        (
            "Summary".into(),
            vec!["Metric".into(), "Count".into()],
            summary_rows,
        ),
        (
            "System summary".into(),
            vec![
                "System name".into(),
                "Owner".into(),
                "Group".into(),
                "Hosts".into(),
                "TLS 1.1 or older".into(),
                "No TLS 1.3".into(),
                "Hybrid PQC enabled".into(),
            ],
            system_rows,
        ),
        (
            "Hosts".into(),
            vec![
                "Host".into(),
                "Port".into(),
                "System name".into(),
                "Owner".into(),
                "Group".into(),
                "TLS versions".into(),
                "TLS 1.1 or older".into(),
                "TLS 1.3 supported".into(),
                "Hybrid PQC".into(),
                "Hybrid PQC groups".into(),
                "Certificate subject".into(),
                "Certificate issuer".into(),
                "Certificate expiry".into(),
                "Signature algorithm".into(),
                "Scanner".into(),
            ],
            host_rows,
        ),
        (
            "Input artifacts".into(),
            vec!["Role".into(), "File".into(), "SHA-256".into()],
            artifacts,
        ),
    ])?;

    Ok((xlsx, stats))
}
