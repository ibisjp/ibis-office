// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #428 integration tests (tasks/doc/test-design/issue-428.md: T1-T5, T7-T10, T12).

use base64::Engine as _;
use ibis_formats::sbom_review::cbom::{
    audit_signed_documents_xlsx, check_cbom, check_cbom_xlsx, crypto_agility_xlsx,
    export_cbom_plan_xlsx, parse_tls_scan, rollup_ledgers, tls_scan_to_cdx16_json,
    tls_scan_to_summary_xlsx,
};
use serde_json::Value;

fn read_sheets(xlsx: &[u8]) -> Vec<(String, Vec<String>, Vec<Vec<String>>)> {
    let opened = ibis_formats::open(xlsx.to_vec()).expect("open generated xlsx");
    let book = &opened.presentation;
    let wb = book.workbook.as_ref().expect("workbook");
    let mut out = Vec::new();
    for sh in &wb.sheets {
        let sid = sh.slide.expect("sheet slide");
        let sheet = book
            .slides
            .iter()
            .find(|s| s.id == sid)
            .and_then(ibis_doc_model::sheet_calc::sheet_of_slide)
            .expect("sheet");
        let max_col = sheet.cells.iter().map(|c| c.column).max().unwrap_or(0) as usize;
        let max_row = sheet.cells.iter().map(|c| c.row).max().unwrap_or(0);
        if sheet.cells.is_empty() {
            out.push((sh.name.clone(), Vec::new(), Vec::new()));
            continue;
        }
        let get = |r: u32, c: u32| {
            sheet
                .cell(r, c)
                .map(|cell| cell.text.clone())
                .unwrap_or_default()
        };
        let headers: Vec<String> = (0..=max_col as u32).map(|c| get(0, c)).collect();
        let mut rows = Vec::new();
        for r in 1..=max_row {
            let row: Vec<String> = (0..=max_col as u32).map(|c| get(r, c)).collect();
            if row.iter().any(|s| !s.is_empty()) {
                rows.push(row);
            }
        }
        out.push((sh.name.clone(), headers, rows));
    }
    out
}

fn synthetic_sslyze_json() -> &'static str {
    r#"{
  "server_scan_results": [
    {
      "server_location": { "hostname": "legacy.example.test", "port": 443 },
      "scan_result": {
        "tls_1_0_cipher_suites": { "result": { "accepted_cipher_suites": [ { "cipher_suite": { "name": "TLS_RSA_WITH_AES_128_CBC_SHA" } } ] } },
        "tls_1_1_cipher_suites": { "result": { "accepted_cipher_suites": [ { "cipher_suite": { "name": "TLS_RSA_WITH_AES_256_CBC_SHA" } } ] } },
        "tls_1_2_cipher_suites": { "result": { "accepted_cipher_suites": [ { "cipher_suite": { "name": "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256" } } ] } },
        "tls_1_3_cipher_suites": { "result": { "accepted_cipher_suites": [] } },
        "certificate_info": { "result": { "certificate_deployments": [ { "received_certificate_chain": [ {
          "subject": { "rfc4514_string": "CN=legacy.example.test" },
          "issuer": { "rfc4514_string": "CN=Test CA" },
          "not_valid_after_utc": "2027-06-01T00:00:00Z",
          "signature_algorithm_oid": { "name": "sha256WithRSAEncryption" },
          "public_key": { "algorithm": "RSA", "key_size": 2048 }
        } ] } ] } }
      }
    },
    {
      "server_location": { "hostname": "api.example.test", "port": 443 },
      "scan_result": {
        "tls_1_2_cipher_suites": { "result": { "accepted_cipher_suites": [ { "cipher_suite": { "name": "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384" } } ] } },
        "tls_1_3_cipher_suites": { "result": { "accepted_cipher_suites": [] } },
        "certificate_info": { "result": { "certificate_deployments": [ { "received_certificate_chain": [ {
          "subject": { "rfc4514_string": "CN=api.example.test" },
          "issuer": { "rfc4514_string": "CN=Test CA" },
          "not_valid_after_utc": "2027-09-01T00:00:00Z",
          "signature_algorithm_oid": { "name": "sha256WithRSAEncryption" },
          "public_key": { "algorithm": "RSA", "key_size": 2048 }
        } ] } ] } }
      }
    },
    {
      "server_location": { "hostname": "pqc.example.test", "port": 443 },
      "scan_result": {
        "tls_1_2_cipher_suites": { "result": { "accepted_cipher_suites": [] } },
        "tls_1_3_cipher_suites": { "result": { "accepted_cipher_suites": [ { "cipher_suite": { "name": "TLS_AES_256_GCM_SHA384" }, "ephemeral_key": { "group_name": "X25519MLKEM768" } } ] } },
        "elliptic_curves": { "result": { "supported_curves": [ { "name": "X25519MLKEM768", "id": "0x11EC" }, { "name": "SecP256r1MLKEM768", "id": "0x11EB" }, { "name": "SecP384r1MLKEM1024", "id": "0x11ED" } ] } },
        "certificate_info": { "result": { "certificate_deployments": [ { "received_certificate_chain": [ {
          "subject": { "rfc4514_string": "CN=pqc.example.test" },
          "issuer": { "rfc4514_string": "CN=Test CA" },
          "not_valid_after_utc": "2028-01-15T00:00:00Z",
          "signature_algorithm_oid": { "name": "ecdsa-with-SHA256" },
          "public_key": { "algorithm": "EC", "key_size": 256 }
        } ] } ] } }
      }
    }
  ]
}"#
}

fn synthetic_testssl_json() -> &'static str {
    r#"[
  { "id": "TLS1", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "offered" },
  { "id": "TLS1_1", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "offered" },
  { "id": "TLS1_2", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "offered" },
  { "id": "TLS1_3", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "not offered" },
  { "id": "cert_commonName", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "CN=legacy.example.test" },
  { "id": "cert_notAfter", "ip": "legacy.example.test/192.0.2.10", "port": "443", "finding": "2027-06-01T00:00:00Z" },
  { "id": "TLS1_2", "ip": "api.example.test/192.0.2.11", "port": "443", "finding": "offered" },
  { "id": "TLS1_3", "ip": "api.example.test/192.0.2.11", "port": "443", "finding": "not offered" },
  { "id": "cert_commonName", "ip": "api.example.test/192.0.2.11", "port": "443", "finding": "CN=api.example.test" },
  { "id": "cert_notAfter", "ip": "api.example.test/192.0.2.11", "port": "443", "finding": "2027-09-01T00:00:00Z" },
  { "id": "TLS1_3", "ip": "pqc.example.test/192.0.2.12", "port": "443", "finding": "offered with final" },
  { "id": "PFS_curves", "ip": "pqc.example.test/192.0.2.12", "port": "443", "finding": "X25519 X25519MLKEM768 (0x11EC) 0x11EB 0x11ED" },
  { "id": "cert_commonName", "ip": "pqc.example.test/192.0.2.12", "port": "443", "finding": "CN=pqc.example.test" },
  { "id": "cert_notAfter", "ip": "pqc.example.test/192.0.2.12", "port": "443", "finding": "2028-01-15T00:00:00Z" }
]"#
}

fn synthetic_sslscan_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<document title="SSLScan Results">
  <ssltest host="legacy.example.test" port="443">
    <protocol type="tls" version="1.0" enabled="1" />
    <protocol type="tls" version="1.1" enabled="1" />
    <protocol type="tls" version="1.2" enabled="1" />
    <protocol type="tls" version="1.3" enabled="0" />
    <certificates><certificate><subject>CN=legacy.example.test</subject><issuer>CN=Test CA</issuer><not-valid-after>2027-06-01T00:00:00Z</not-valid-after><signature-algorithm>sha256WithRSAEncryption</signature-algorithm><pk type="RSA" bits="2048" /></certificate></certificates>
  </ssltest>
  <ssltest host="api.example.test" port="443">
    <protocol type="tls" version="1.2" enabled="1" />
    <protocol type="tls" version="1.3" enabled="0" />
    <certificates><certificate><subject>CN=api.example.test</subject><issuer>CN=Test CA</issuer><not-valid-after>2027-09-01T00:00:00Z</not-valid-after><signature-algorithm>sha256WithRSAEncryption</signature-algorithm><pk type="RSA" bits="2048" /></certificate></certificates>
  </ssltest>
  <ssltest host="pqc.example.test" port="443">
    <protocol type="tls" version="1.3" enabled="1" />
    <group sslversion="TLSv1.3" name="X25519MLKEM768" id="0x11EC" />
    <group sslversion="TLSv1.3" name="SecP256r1MLKEM768" id="0x11EB" />
    <group sslversion="TLSv1.3" name="SecP384r1MLKEM1024" id="0x11ED" />
    <certificates><certificate><subject>CN=pqc.example.test</subject><issuer>CN=Test CA</issuer><not-valid-after>2028-01-15T00:00:00Z</not-valid-after><signature-algorithm>ecdsa-with-SHA256</signature-algorithm><pk type="EC" bits="256" /></certificate></certificates>
  </ssltest>
</document>"#
}

#[test]
fn issue428_t01_tls_scan_three_formats_to_cdx16_cbom() {
    let inputs = [
        ("sslyze.json", synthetic_sslyze_json().as_bytes()),
        ("testssl.json", synthetic_testssl_json().as_bytes()),
        ("sslscan.xml", synthetic_sslscan_xml().as_bytes()),
    ];
    for (name, bytes) in inputs {
        let obs = parse_tls_scan(name, bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(obs.len(), 3, "{name}: 3 scanned hosts");
        let pqc = obs.iter().find(|o| o.host == "pqc.example.test").expect("pqc host");
        assert!(pqc.supports_tls13(), "{name}: pqc supports TLS 1.3");
        assert!(pqc.supports_hybrid_pqc(), "{name}: pqc supports hybrid PQC");
        assert!(pqc.hybrid_pqc_groups.iter().any(|g| g.contains("0x11EC")));
        assert!(pqc.hybrid_pqc_groups.iter().any(|g| g.contains("0x11EB")));
        assert!(pqc.hybrid_pqc_groups.iter().any(|g| g.contains("0x11ED")));
        assert_eq!(pqc.cert_not_valid_after, "2028-01-15T00:00:00Z");

        let legacy = obs.iter().find(|o| o.host == "legacy.example.test").expect("legacy host");
        assert!(legacy.has_legacy_tls(), "{name}: legacy TLS detected");
        assert!(!legacy.supports_tls13(), "{name}: legacy has no TLS 1.3");

        let json_bytes = tls_scan_to_cdx16_json((name, bytes)).expect("to cdx16");
        let val: Value = serde_json::from_slice(&json_bytes).expect("valid json");
        assert_eq!(val["bomFormat"], "CycloneDX");
        assert_eq!(val["specVersion"], "1.6");
        let comps = val["components"].as_array().expect("components");
        assert!(comps.iter().any(|c| c["cryptoProperties"]["assetType"] == "certificate" && c["cryptoProperties"]["certificateProperties"]["notValidAfter"] == "2028-01-15T00:00:00Z"));
        assert!(comps.iter().any(|c| c["cryptoProperties"]["assetType"] == "algorithm" && c["name"].as_str().unwrap_or("").contains("X25519MLKEM768")));
    }
}

#[test]
fn issue428_t02_tls_cbom_host_csv_join_summary_xlsx() {
    let hosts_csv = b"host,system_name,owner,group\nlegacy.example.test,Legacy Portal,alice,ops\napi.example.test,Core API,bob,eng\npqc.example.test,Edge Gateway,carol,sec\n";
    let (xlsx, stats) = tls_scan_to_summary_xlsx(
        &[("sslyze.json", synthetic_sslyze_json().as_bytes())],
        Some(("hosts.csv", hosts_csv)),
    )
    .expect("summary xlsx");
    assert_eq!(stats.total_hosts, 3);
    assert_eq!(stats.legacy_tls_hosts, 1);
    assert_eq!(stats.no_tls13_hosts, 2);
    assert_eq!(stats.hybrid_pqc_hosts, 1);
    assert_eq!(stats.unmatched_hosts, 0);

    let sheets = read_sheets(&xlsx);
    let summary = sheets.iter().find(|s| s.0 == "Summary").expect("Summary sheet");
    let find_metric = |m: &str| summary.2.iter().find(|r| r[0] == m).map(|r| r[1].as_str());
    assert_eq!(find_metric("Total hosts"), Some("3"));
    assert_eq!(find_metric("TLS 1.1 or older"), Some("1"));
    assert_eq!(find_metric("No TLS 1.3"), Some("2"));
    assert_eq!(find_metric("Hybrid PQC enabled"), Some("1"));

    let hosts = sheets.iter().find(|s| s.0 == "Hosts").expect("Hosts sheet");
    let pqc_row = hosts.2.iter().find(|r| r[0] == "pqc.example.test").expect("pqc row");
    assert_eq!(pqc_row[2], "Edge Gateway");
    assert_eq!(pqc_row[3], "carol");
    assert_eq!(pqc_row[8], "Yes");
}

fn sample_cbom_v1() -> &'static str {
    r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "crypto-rsa-2048",
      "name": "RSA-2048",
      "cryptoProperties": {
        "assetType": "algorithm",
        "algorithmProperties": { "primitive": "pke", "parameterSetIdentifier": "2048", "classicalSecurityLevel": 112 }
      },
      "properties": [ { "name": "cbom:system", "value": "payments" } ]
    },
    {
      "type": "cryptographic-asset",
      "bom-ref": "crypto-mlkem-768",
      "name": "ML-KEM-768",
      "cryptoProperties": {
        "assetType": "algorithm",
        "algorithmProperties": { "primitive": "kem", "parameterSetIdentifier": "768", "nistQuantumSecurityLevel": 3 }
      },
      "properties": [ { "name": "cbom:system", "value": "payments" } ]
    }
  ]
}"#
}

#[test]
fn issue428_t03_plan_ledger_driven_strictly_by_external_yaml() {
    let profile_a = r#"
schema: ibis.cbom.ledger.v1
locale: ja
sheet_name_ja: 移行計画A
columns:
  - id: bom_ref
    header_ja: 参照ID
    source: bom_ref
  - id: name
    header_ja: 暗号名
    source: name
  - id: quantum_status
    header_ja: 判定A
    source: quantum_status
  - id: target_date
    header_ja: 期限A
    source: target_date
algorithms:
  - match_name: RSA
    quantum_status: custom-risk-a
    hndl_risk: High
deadline_rules:
  - when: { quantum_status: custom-risk-a }
    target_date: "2028-03-31"
    priority: P1
"#;
    let profile_b = r#"
schema: sorane.cbom.ledger.v1
locale: en
sheet_name_en: Migration Plan B
columns:
  - id: bom_ref
    header_en: BOM Ref B
    source: bom_ref
  - id: name
    header_en: Asset B
    source: name
  - id: quantum_status
    header_en: Classification B
    source: quantum_status
  - id: target_date
    header_en: Deadline B
    source: target_date
  - id: custom_extra
    header_en: Extra Tag
    source: property:cbom:system
algorithms:
  - match_name: RSA
    quantum_status: custom-risk-b
    hndl_risk: Medium
deadline_rules:
  - when: { quantum_status: custom-risk-b }
    target_date: "2030-12-31"
    priority: P2
"#;

    let plan_a = export_cbom_plan_xlsx(("bom.json", sample_cbom_v1().as_bytes()), ("a.yaml", profile_a.as_bytes()), None).expect("plan A");
    let plan_b = export_cbom_plan_xlsx(("bom.json", sample_cbom_v1().as_bytes()), ("b.yaml", profile_b.as_bytes()), None).expect("plan B");

    assert_eq!(plan_a.sheet_name, "移行計画A");
    assert_eq!(plan_b.sheet_name, "Migration Plan B");

    let sheets_a = read_sheets(&plan_a.xlsx);
    let main_a = sheets_a.iter().find(|s| s.0 == "移行計画A").expect("sheet A");
    assert_eq!(main_a.1, vec!["参照ID", "暗号名", "判定A", "期限A"]);
    let rsa_a = main_a.2.iter().find(|r| r[0] == "crypto-rsa-2048").expect("rsa A");
    assert_eq!(rsa_a[2], "custom-risk-a");
    assert_eq!(rsa_a[3], "2028-03-31");

    let sheets_b = read_sheets(&plan_b.xlsx);
    let main_b = sheets_b.iter().find(|s| s.0 == "Migration Plan B").expect("sheet B");
    assert_eq!(main_b.1, vec!["BOM Ref B", "Asset B", "Classification B", "Deadline B", "Extra Tag"]);
    let rsa_b = main_b.2.iter().find(|r| r[0] == "crypto-rsa-2048").expect("rsa B");
    assert_eq!(rsa_b[2], "custom-risk-b");
    assert_eq!(rsa_b[3], "2030-12-31");
    assert_eq!(rsa_b[4], "payments");
}

#[test]
fn issue428_t04_plan_ledger_carryover_by_bom_ref() {
    let profile = include_str!("../../../publish/docs/templates/cbom/ledger-profile-default.yaml");
    let v1 = export_cbom_plan_xlsx(("v1.json", sample_cbom_v1().as_bytes()), ("profile.yaml", profile.as_bytes()), None).expect("v1 plan");

    // Simulate human editing Owner, Status, and Exception rationale on crypto-rsa-2048 in v1.xlsx.
    let mut opened = ibis_formats::open(v1.xlsx.clone()).expect("open v1");
    let sheet_arc = opened.presentation.slides[0]
        .shapes
        .iter_mut()
        .find_map(|sh| match &mut sh.kind {
            ibis_doc_model::ShapeKind::Sheet(s) => Some(s),
            _ => None,
        })
        .expect("sheet");
    let sheet = std::sync::Arc::make_mut(sheet_arc);
    let owner_col = sheet.cells_in_rows(0, 0).iter().find(|c| c.text == "Owner").unwrap().column;
    let status_col = sheet.cells_in_rows(0, 0).iter().find(|c| c.text == "Status").unwrap().column;
    let exc_col = sheet.cells_in_rows(0, 0).iter().find(|c| c.text == "Exception rationale").unwrap().column;
    let rsa_row = sheet.cells.iter().find(|c| c.text == "crypto-rsa-2048").unwrap().row;
    let put_text = |sh: &mut ibis_doc_model::sheet::Sheet, r: u32, c: u32, txt: &str| {
        let v = ibis_doc_model::CellValue::Text(txt.into());
        sh.put_cell(r, c, Some(ibis_doc_model::sheet::SheetCell {
            row: r, column: c, kind: ibis_doc_model::sheet::CellKind::of(&v), value: v, text: txt.into(),
            style: 0, formula: None, phonetic: None, runs: None,
        }));
    };
    put_text(sheet, rsa_row, owner_col, "crypto-owner-1");
    put_text(sheet, rsa_row, status_col, "In Progress");
    put_text(sheet, rsa_row, exc_col, "HSM firmware pending");
    let v1_edited = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save v1 edited");

    // v2 CBOM: keeps crypto-rsa-2048, removes crypto-mlkem-768, adds crypto-ecdsa-p256.
    let cbom_v2 = r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "crypto-rsa-2048",
      "name": "RSA-2048",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "pke", "parameterSetIdentifier": "2048" } }
    },
    {
      "type": "cryptographic-asset",
      "bom-ref": "crypto-ecdsa-p256",
      "name": "ECDSA-P256",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "signature", "curve": "P-256" } }
    }
  ]
}"#;

    let v2 = export_cbom_plan_xlsx(
        ("v2.json", cbom_v2.as_bytes()),
        ("profile.yaml", profile.as_bytes()),
        Some(("v1.xlsx", &v1_edited)),
    )
    .expect("v2 plan");
    assert_eq!(v2.carried_over, 1);
    assert_eq!(v2.added, 1);
    assert_eq!(v2.removed, 1);

    let sheets = read_sheets(&v2.xlsx);
    let main = sheets.iter().find(|s| s.0 == "Migration Plan").expect("main");
    let o_idx = main.1.iter().position(|h| h == "Owner").unwrap();
    let s_idx = main.1.iter().position(|h| h == "Status").unwrap();
    let e_idx = main.1.iter().position(|h| h == "Exception rationale").unwrap();

    let rsa = main.2.iter().find(|r| r[0] == "crypto-rsa-2048").expect("rsa carried");
    assert_eq!(rsa[o_idx], "crypto-owner-1");
    assert_eq!(rsa[s_idx], "In Progress");
    assert_eq!(rsa[e_idx], "HSM firmware pending");

    let ecdsa = main.2.iter().find(|r| r[0] == "crypto-ecdsa-p256").expect("ecdsa added");
    assert_eq!(ecdsa[s_idx], "Open");

    let removed = sheets.iter().find(|s| s.0 == "Removed assets").expect("Removed assets sheet");
    assert_eq!(removed.2.len(), 1);
    assert_eq!(removed.2[0][0], "crypto-mlkem-768");
}

#[test]
fn issue428_t05_compliance_check_pass_and_four_violation_kinds() {
    let profile = include_str!("../../../publish/docs/templates/cbom/compliance-profile-default.yaml");
    let compliant = r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "kem-mlkem768",
      "name": "ML-KEM-768",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "kem", "parameterSetIdentifier": "768", "nistQuantumSecurityLevel": 3 } },
      "properties": [ { "name": "cbom:owner", "value": "sec" } ]
    }
  ]
}"#;
    let pass_rep = check_cbom(("ok.json", compliant.as_bytes()), ("c.yaml", profile.as_bytes())).expect("check ok");
    assert!(pass_rep.passed, "compliant CBOM must pass: {:?}", pass_rep.violations);
    assert_eq!(pass_rep.violation_count, 0);

    // Non-compliant CBOM triggering all 4 violation kinds:
    // 1) specVersion != 1.6, 2) missing algorithm parameters, 3) missing cbom: namespace, 4) quantum-vulnerable / deprecated.
    let failing = r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.5",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "alg-rsa-bare",
      "name": "RSA",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "pke" } }
    },
    {
      "type": "cryptographic-asset",
      "bom-ref": "alg-md5",
      "name": "MD5",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "hash", "parameterSetIdentifier": "128" } },
      "properties": [ { "name": "cbom:owner", "value": "ops" } ]
    }
  ]
}"#;
    let fail_rep = check_cbom(("bad.json", failing.as_bytes()), ("c.yaml", profile.as_bytes())).expect("check bad");
    assert!(!fail_rep.passed);
    let rules: Vec<&str> = fail_rep.violations.iter().map(|v| v.rule.as_str()).collect();
    assert!(rules.contains(&"require_spec_version"), "rules={rules:?}");
    assert!(rules.contains(&"require_algorithm_parameters"), "rules={rules:?}");
    assert!(rules.contains(&"required_property_namespaces"), "rules={rules:?}");
    assert!(rules.contains(&"forbid_quantum_vulnerable"), "rules={rules:?}");
    assert!(rules.contains(&"forbid_deprecated"), "rules={rules:?}");
    assert!(fail_rep.violations.iter().any(|v| v.bom_ref == "alg-rsa-bare"));

    let xlsx = check_cbom_xlsx(&fail_rep).expect("check xlsx");
    let sheets = read_sheets(&xlsx);
    assert!(sheets.iter().any(|s| s.0 == "Violations" && s.2.len() == fail_rep.violation_count));
}

#[test]
fn issue428_t07_multi_ledger_pqc_kpi_rollup_and_diff() {
    let make_ledger = |sys: &str, bom_json: &str, due_date: &str, status_default: &str, exc_default: &str| {
        let prof = format!(
            r#"
schema: ibis.cbom.ledger.v1
locale: en
sheet_name: Migration Plan
system_name: {sys}
columns:
  - id: bom_ref
    header: BOM reference
    source: bom_ref
  - id: name
    header: Asset name
    source: name
  - id: quantum_status
    header: Quantum status
    source: quantum_status
  - id: hndl_risk
    header: HNDL risk
    source: hndl_risk
  - id: target_date
    header: Target date
    source: target_date
  - id: status
    header: Status
    source: manual
    default: "{status_default}"
  - id: exception_reason
    header: Exception rationale
    source: manual
    default: "{exc_default}"
deadline_rules:
  - when: {{ quantum_status: quantum-vulnerable }}
    target_date: "{due_date}"
"#
        );
        export_cbom_plan_xlsx(("b.json", bom_json.as_bytes()), ("p.yaml", prof.as_bytes()), None)
            .expect("plan")
            .xlsx
    };

    // System A: 1 RSA-2048 (qv=1, hndl=High, overdue as of 2026-06-01, no exception) + 1 ML-KEM-768 (safe)
    let sys_a = make_ledger("sys-a", sample_cbom_v1(), "2026-01-01", "Open", "");
    // System B: 1 RSA-2048 (qv=1, hndl=High, not overdue, has exception) + 1 ML-KEM-768
    let sys_b = make_ledger("sys-b", sample_cbom_v1(), "2029-01-01", "Open", "Legacy HSM");
    // System C: 1 RSA-2048 already Completed (qv=0, hndl=0, overdue=0) + 1 ML-KEM-768
    let sys_c = make_ledger("sys-c", sample_cbom_v1(), "2025-01-01", "Completed", "");

    let prev_csv = b"system,quantum_vulnerable,hndl_high,overdue,exception_candidates\nsys-a,2,2,1,0\nsys-b,1,1,0,1\nsys-c,1,1,1,0\nALL,4,4,2,1\n";
    let out = rollup_ledgers(
        &[
            ("sys-a.xlsx", &sys_a),
            ("sys-b.xlsx", &sys_b),
            ("sys-c.xlsx", &sys_c),
        ],
        "2026-06-01",
        Some(prev_csv),
    )
    .expect("rollup");

    assert_eq!(out.overall.total_assets, 6);
    assert_eq!(out.overall.quantum_vulnerable, 2);
    assert_eq!(out.overall.hndl_high, 2);
    assert_eq!(out.overall.overdue, 1);
    assert_eq!(out.overall.exception_candidates, 2); // sys-b has default exception on both rows
    assert_eq!(out.overall.delta_quantum_vulnerable, -2);
    assert_eq!(out.overall.delta_hndl_high, -2);
    assert_eq!(out.overall.delta_overdue, -1);
    assert_eq!(out.overall.delta_exception_candidates, 1);
    assert!(out.csv.contains("ALL,6,2,2,1,2,-2,-2,-1,1"));

    let sheets = read_sheets(&out.xlsx);
    assert!(sheets.iter().any(|s| s.0 == "Overall KPI"));
    assert!(sheets.iter().any(|s| s.0 == "By system" && s.2.len() == 4));
}

#[test]
fn issue428_t08_cbom_sbom_dependency_paths_and_cycle_safety() {
    let sbom_cbom = r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "metadata": { "component": { "type": "application", "bom-ref": "app-root", "name": "billing-app" } },
  "components": [
    { "type": "library", "bom-ref": "lib-a", "name": "auth-sdk" },
    { "type": "library", "bom-ref": "lib-b", "name": "crypto-wrapper" },
    {
      "type": "cryptographic-asset",
      "bom-ref": "alg-rsa-2048",
      "name": "RSA-2048",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "pke", "parameterSetIdentifier": "2048" } }
    }
  ],
  "dependencies": [
    { "ref": "app-root", "dependsOn": ["lib-a"] },
    { "ref": "lib-a", "dependsOn": ["lib-b"] },
    { "ref": "lib-b", "dependsOn": ["lib-a", "alg-rsa-2048"] }
  ]
}"#;
    let (xlsx, res) = crypto_agility_xlsx(&[("combined.json", sbom_cbom.as_bytes())]).expect("agility");
    assert_eq!(res.vulnerable_assets, vec!["alg-rsa-2048"]);
    assert!(res.cycles_detected >= 1, "cycle lib-a <-> lib-b must be detected and skipped");
    assert_eq!(res.paths, vec![vec!["app-root", "lib-a", "lib-b", "alg-rsa-2048"]]);
    assert!(res.mermaid.starts_with("flowchart LR"));
    assert!(res.mermaid.contains("billing-app"));
    assert!(res.mermaid.contains("RSA-2048 (vulnerable)"));

    let sheets = read_sheets(&xlsx);
    let dp = sheets.iter().find(|s| s.0 == "Dependency paths").expect("Dependency paths");
    assert_eq!(dp.2.len(), 1);
    assert_eq!(dp.2[0][4], "app-root -> lib-a -> lib-b -> alg-rsa-2048");
}

// --- Minimal synthetic DER helpers for T9 (X.509 + CMS SignedData + PDF /Sig + OOXML XML-DSig) ---

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    if content.len() < 0x80 {
        out.push(content.len() as u8);
    } else if content.len() <= 0xff {
        out.push(0x81);
        out.push(content.len() as u8);
    } else {
        out.push(0x82);
        out.push((content.len() >> 8) as u8);
        out.push((content.len() & 0xff) as u8);
    }
    out.extend_from_slice(content);
    out
}

fn der_seq(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = Vec::new();
    for p in parts {
        buf.extend_from_slice(p);
    }
    der_tlv(0x30, &buf)
}

fn der_set(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = Vec::new();
    for p in parts {
        buf.extend_from_slice(p);
    }
    der_tlv(0x31, &buf)
}

fn der_oid(oid: &[u8]) -> Vec<u8> {
    der_tlv(0x06, oid)
}

fn der_dn(cn: &str) -> Vec<u8> {
    // 2.5.4.3 = 55 04 03
    let atv = der_seq(&[der_oid(&[0x55, 0x04, 0x03]), der_tlv(0x0c, cn.as_bytes())]);
    der_seq(&[der_set(&[atv])])
}

fn build_synthetic_x509_der(cn: &str, issuer_cn: &str, sig_oid: &[u8], pk_oid: &[u8]) -> Vec<u8> {
    let version = der_tlv(0xa0, &der_tlv(0x02, &[2]));
    let serial = der_tlv(0x02, &[1]);
    let sig_alg = der_seq(&[der_oid(sig_oid), der_tlv(0x05, &[])]);
    let issuer = der_dn(issuer_cn);
    let validity = der_seq(&[
        der_tlv(0x17, b"260101000000Z"),
        der_tlv(0x17, b"280101000000Z"),
    ]);
    let subject = der_dn(cn);
    let spki = der_seq(&[
        der_seq(&[der_oid(pk_oid), der_tlv(0x05, &[])]),
        der_tlv(0x03, &[0x00, 0x01, 0x02, 0x03]),
    ]);
    let tbs = der_seq(&[version, serial, sig_alg.clone(), issuer, validity, subject, spki]);
    der_seq(&[tbs, sig_alg, der_tlv(0x03, &[0x00, 0xaa, 0xbb])])
}

fn build_synthetic_cms_der(sig_oid: &[u8], dig_oid: &[u8], cert_der: &[u8]) -> Vec<u8> {
    // 1.2.840.113549.1.7.2 = SignedData
    let signed_data_oid = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    let data_oid = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
    let dig_alg = der_seq(&[der_oid(dig_oid), der_tlv(0x05, &[])]);
    let sig_alg = der_seq(&[der_oid(sig_oid), der_tlv(0x05, &[])]);
    let signer_info = der_seq(&[
        der_tlv(0x02, &[1]),
        der_seq(&[der_dn("Test CA"), der_tlv(0x02, &[1])]),
        dig_alg.clone(),
        sig_alg,
        der_tlv(0x04, &[0xde, 0xad, 0xbe, 0xef]),
    ]);
    let signed_data = der_seq(&[
        der_tlv(0x02, &[1]),
        der_set(&[dig_alg]),
        der_seq(&[der_oid(data_oid)]),
        der_tlv(0xa0, cert_der),
        der_set(&[signer_info]),
    ]);
    der_seq(&[der_oid(signed_data_oid), der_tlv(0xa0, &signed_data)])
}

fn build_synthetic_signed_pdf(cms_der: &[u8]) -> Vec<u8> {
    let hex_cms: String = cms_der.iter().map(|b| format!("{b:02X}")).collect();
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.7\n");
    let mut offsets = Vec::new();
    let objs = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R] >> >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n".to_string(),
        "3 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Sig /T (Sig1) /V 4 0 R >>\nendobj\n".to_string(),
        format!("4 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Name (PDF Signer) /ByteRange [0 10 20 10] /Contents <{hex_cms}> >>\nendobj\n"),
    ];
    for o in &objs {
        offsets.push(pdf.len());
        pdf.extend_from_slice(o.as_bytes());
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n", objs.len() + 1).as_bytes(),
    );
    pdf
}

fn build_synthetic_signed_docx(cert_der: &[u8]) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = ibis_formats::ibis_ooxml::package::Package::open(blank).expect("open pkg");
    let cert_b64 = base64::engine::general_purpose::STANDARD.encode(cert_der);
    let sig_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Signature xmlns="http://www.w3.org/2000/09/xmldsig#">
  <SignedInfo>
    <CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/>
    <SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"/>
    <Reference URI="/word/document.xml">
      <DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"/>
      <DigestValue>AAAA</DigestValue>
    </Reference>
  </SignedInfo>
  <SignatureValue>BBBB</SignatureValue>
  <KeyInfo><X509Data><X509Certificate>{cert_b64}</X509Certificate></X509Data></KeyInfo>
</Signature>"#
    );
    let origin_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature" Target="sig1.xml"/>
</Relationships>"#;
    pkg.set_bytes("_xmlsignatures/origin.sigs", Vec::new());
    pkg.set_bytes("_xmlsignatures/_rels/origin.sigs.rels", origin_rels.as_bytes().to_vec());
    pkg.set_bytes("_xmlsignatures/sig1.xml", sig_xml.into_bytes());
    let existing_rels = pkg
        .read("_rels/.rels")
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let updated_rels = existing_rels.replace(
        "</Relationships>",
        r#"<Relationship Id="rIdSigOrigin" Type="http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin" Target="_xmlsignatures/origin.sigs"/></Relationships>"#,
    );
    pkg.set_bytes("_rels/.rels", updated_rels.into_bytes());
    pkg.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("write signed docx")
}

#[test]
fn issue428_t09_signed_documents_pqc_resign_audit_xlsx() {
    // OIDs: SHA256withRSA = 1.2.840.113549.1.1.11, RSA = 1.2.840.113549.1.1.1, SHA-256 = 2.16.840.1.101.3.4.2.1
    let rsa_sha256 = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    let rsa_pk = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let sha256 = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
    // ML-DSA-65 = 2.16.840.1.101.3.4.3.18
    let mldsa65 = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12];

    let rsa_cert = build_synthetic_x509_der("doc-signer@example.test", "Test CA", rsa_sha256, rsa_pk);
    let rsa_cms = build_synthetic_cms_der(rsa_sha256, sha256, &rsa_cert);
    let signed_pdf = build_synthetic_signed_pdf(&rsa_cms);
    let signed_docx = build_synthetic_signed_docx(&rsa_cert);
    let pqc_cert = build_synthetic_x509_der("pqc-signer@example.test", "PQC CA", mldsa65, mldsa65);
    let pqc_cms = build_synthetic_cms_der(mldsa65, sha256, &pqc_cert);
    let unsigned_docx = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("unsigned docx");

    let (xlsx, rows) = audit_signed_documents_xlsx(&[
        ("contract.pdf", &signed_pdf),
        ("report.docx", &signed_docx),
        ("detached.p7s", &pqc_cms),
        ("plain.docx", &unsigned_docx),
    ])
    .expect("audit xlsx");

    assert_eq!(rows.len(), 4);
    let pdf_row = rows.iter().find(|r| r.file_name == "contract.pdf").unwrap();
    assert_eq!(pdf_row.signed_status, "Signed");
    assert_eq!(pdf_row.signature_algorithm, "SHA256withRSA");
    assert_eq!(pdf_row.cert_subject, "CN=doc-signer@example.test");
    assert!(pdf_row.resign_required.starts_with("Required"));

    let docx_row = rows.iter().find(|r| r.file_name == "report.docx").unwrap();
    assert_eq!(docx_row.signed_status, "Signed");
    assert_eq!(docx_row.signature_algorithm, "SHA256withRSA");
    assert!(docx_row.resign_required.starts_with("Required"));

    let pqc_row = rows.iter().find(|r| r.file_name == "detached.p7s").unwrap();
    assert_eq!(pqc_row.signed_status, "Signed");
    assert_eq!(pqc_row.signature_algorithm, "ML-DSA-65");
    assert!(pqc_row.resign_required.contains("PQC compliant"));

    let uns_row = rows.iter().find(|r| r.file_name == "plain.docx").unwrap();
    assert_eq!(uns_row.signed_status, "Unsigned");
    assert_eq!(uns_row.resign_required, "No (unsigned)");

    let sheets = read_sheets(&xlsx);
    assert!(sheets.iter().any(|s| s.0 == "Signed documents" && s.2.len() == 4));
}

#[test]
fn issue428_t10_no_secret_leak_and_malformed_inputs() {
    let secret = "SUPER_SECRET_PRIVATE_KEY_DO_NOT_LEAK_987654321";
    let cbom_with_secret = format!(
        r#"{{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "components": [
    {{
      "type": "cryptographic-asset",
      "bom-ref": "key-1",
      "name": "RSA-2048-Private-Key",
      "cryptoProperties": {{
        "assetType": "related-crypto-material",
        "relatedCryptoMaterialProperties": {{ "type": "private-key", "value": "{secret}" }}
      }}
    }}
  ]
}}"#
    );
    let profile = include_str!("../../../publish/docs/templates/cbom/ledger-profile-default.yaml");
    let plan = export_cbom_plan_xlsx(("sec.json", cbom_with_secret.as_bytes()), ("p.yaml", profile.as_bytes()), None).expect("plan");
    let sheets = read_sheets(&plan.xlsx);
    for (_, headers, rows) in &sheets {
        for h in headers {
            assert!(!h.contains(secret));
        }
        for r in rows {
            for cell in r {
                assert!(!cell.contains(secret), "secret leaked into XLSX cell");
            }
        }
    }
    let (_, agility) = crypto_agility_xlsx(&[("sec.json", cbom_with_secret.as_bytes())]).expect("agility");
    assert!(!agility.mermaid.contains(secret));

    // Malformed inputs return Err cleanly without panicking.
    assert!(parse_tls_scan("bad.json", b"{not json").is_err());
    assert!(parse_tls_scan("bad.xml", b"<unclosed").is_err());
    assert!(export_cbom_plan_xlsx(("ok.json", sample_cbom_v1().as_bytes()), ("bad.yaml", b":::bad: [\nyaml"), None).is_err());
    assert!(check_cbom(("ok.json", sample_cbom_v1().as_bytes()), ("unknown.yaml", b"schema: unknown.v99\n")).is_err());
}

#[test]
fn issue428_t11_edge_empty_missing_bom_ref_and_unmatched_hosts() {
    // 0-host scan + unmatched host CSV
    let empty_scan = br#"{ "server_scan_results": [] }"#;
    let (_, stats) = tls_scan_to_summary_xlsx(&[("empty.json", empty_scan)], Some(("h.csv", b"host,system_name,owner,group\n"))).expect("empty scan");
    assert_eq!(stats.total_hosts, 0);

    let (_, unmatched_stats) = tls_scan_to_summary_xlsx(
        &[("scan.json", synthetic_sslyze_json().as_bytes())],
        Some(("h.csv", b"host,system_name,owner,group\nother.example.test,Other,x,y\n")),
    )
    .expect("unmatched");
    assert_eq!(unmatched_stats.unmatched_hosts, 3);

    // Empty CBOM & missing bom-ref
    let missing_ref = br#"{ "bomFormat": "CycloneDX", "specVersion": "1.6", "components": [ { "type": "cryptographic-asset", "name": "RSA-2048", "cryptoProperties": { "assetType": "algorithm" } } ] }"#;
    let ledger_tpl = include_str!("../../../publish/docs/templates/cbom/ledger-profile-default.yaml");
    let comp_tpl = include_str!("../../../publish/docs/templates/cbom/compliance-profile-default.yaml");
    let hosts_tpl = include_bytes!("../../../publish/docs/templates/cbom/hosts-sample.csv");

    let plan = export_cbom_plan_xlsx(("m.json", missing_ref), ("tpl.yaml", ledger_tpl.as_bytes()), None).expect("plan missing ref");
    assert_eq!(plan.total_assets, 1);

    let empty_rules = b"schema: ibis.cbom.compliance.v1\nrules: {}\n";
    let rep = check_cbom(("m.json", missing_ref), ("empty.yaml", empty_rules)).expect("empty rules");
    assert!(rep.passed);

    // Rollup with 0 ledgers & no previous snapshot
    let empty_rollup = rollup_ledgers(&[], "2026-06-01", None).expect("0 rollup");
    assert_eq!(empty_rollup.overall.total_assets, 0);
    assert!(!empty_rollup.has_previous_snapshot);

    // Non-ASCII target date text in ledger must never panic UTF-8 slicing during overdue check.
    let jp_date_prof = r#"
schema: ibis.cbom.ledger.v1
locale: ja
sheet_name_ja: 移行計画
columns:
  - id: bom_ref
    header_ja: BOM参照
    source: bom_ref
  - id: quantum_status
    header_ja: 量子耐性分類
    source: quantum_status
  - id: target_date
    header_ja: 目標期限
    source: target_date
deadline_rules:
  - when: { quantum_status: quantum-vulnerable }
    target_date: "未定（2028年予定）"
"#;
    let jp_plan = export_cbom_plan_xlsx(("v1.json", sample_cbom_v1().as_bytes()), ("jp.yaml", jp_date_prof.as_bytes()), None).expect("jp plan");
    let jp_roll = rollup_ledgers(&[("jp.xlsx", &jp_plan.xlsx)], "2029-01-01", None).expect("jp rollup");
    assert_eq!(jp_roll.overall.overdue, 0);

    // Numeric substring "4588" inside ordinary cipher text must not falsely trigger X25519MLKEM768.
    let false_pos_scan = br#"[{"id":"TLS1_3","ip":"plain.example.test","port":"4588","finding":"offered"},{"id":"PFS_curves","ip":"plain.example.test","port":"4588","finding":"X25519 prime256v1 (port 4588)"}]"#;
    let fp_obs = parse_tls_scan("fp.json", false_pos_scan).expect("fp scan");
    assert_eq!(fp_obs.len(), 1);
    assert!(!fp_obs[0].supports_hybrid_pqc(), "port 4588 must not false-positive as hybrid PQC");

    // Verify shipped templates under publish/docs/templates/cbom/ all parse and work cleanly.
    let (_, tpl_stats) = tls_scan_to_summary_xlsx(&[("s.json", synthetic_sslyze_json().as_bytes())], Some(("hosts-sample.csv", hosts_tpl))).expect("hosts template");
    assert_eq!(tpl_stats.unmatched_hosts, 0);
    let _ = check_cbom(("v1.json", sample_cbom_v1().as_bytes()), ("compliance-profile-default.yaml", comp_tpl.as_bytes())).expect("compliance template");
}
