// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #428 T6 (CLI exit code gate) & CLI `--export tls-cbom` / `cbom-plan` / `cbom-check` verification.

use std::path::PathBuf;
use std::process::Command;

fn app_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ibisOffice"))
}

#[test]
fn issue428_t06_cli_cbom_check_exit_code_gate() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/issue428-cli-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let comp_yaml = dir.join("compliance.yaml");
    std::fs::write(
        &comp_yaml,
        include_str!("../../../publish/docs/templates/cbom/compliance-profile-default.yaml"),
    )
    .unwrap();
    let ledger_yaml = dir.join("ledger.yaml");
    std::fs::write(
        &ledger_yaml,
        include_str!("../../../publish/docs/templates/cbom/ledger-profile-default.yaml"),
    )
    .unwrap();

    let ok_cbom = dir.join("ok.cdx.json");
    std::fs::write(
        &ok_cbom,
        r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.6",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "mlkem-768",
      "name": "ML-KEM-768",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "kem", "parameterSetIdentifier": "768", "nistQuantumSecurityLevel": 3 } },
      "properties": [ { "name": "cbom:owner", "value": "sec" } ]
    }
  ]
}"#,
    )
    .unwrap();

    let bad_cbom = dir.join("bad.cdx.json");
    std::fs::write(
        &bad_cbom,
        r#"{
  "bomFormat": "CycloneDX",
  "specVersion": "1.5",
  "components": [
    {
      "type": "cryptographic-asset",
      "bom-ref": "rsa-2048",
      "name": "RSA-2048",
      "cryptoProperties": { "assetType": "algorithm", "algorithmProperties": { "primitive": "pke" } }
    }
  ]
}"#,
    )
    .unwrap();

    // T6 (compliant -> exit code 0)
    let ok_report = dir.join("ok-report.json");
    let ok_out = Command::new(app_exe())
        .args(["--export", "cbom-check", "--profile"])
        .arg(&comp_yaml)
        .arg("--out-file")
        .arg(&ok_report)
        .arg(&ok_cbom)
        .output()
        .expect("run cbom-check ok");
    assert!(
        ok_out.status.success(),
        "compliant cbom-check must exit 0: stderr={}",
        String::from_utf8_lossy(&ok_out.stderr)
    );
    assert!(ok_report.exists());

    // T6 (non-compliant -> non-zero exit code for CI gate!)
    let bad_report = dir.join("bad-report.xlsx");
    let bad_out = Command::new(app_exe())
        .args(["--export", "cbom-check", "--profile"])
        .arg(&comp_yaml)
        .arg("--out-file")
        .arg(&bad_report)
        .arg(&bad_cbom)
        .output()
        .expect("run cbom-check bad");
    assert!(
        !bad_out.status.success(),
        "non-compliant cbom-check must exit non-zero (CI gate)"
    );
    assert!(bad_report.exists(), "violation report xlsx still written before failing exit");

    // Also smoke-test --export cbom-plan and --export tls-cbom via CLI.
    let plan_out = dir.join("plan.xlsx");
    let p_status = Command::new(app_exe())
        .args(["--export", "cbom-plan", "--profile"])
        .arg(&ledger_yaml)
        .arg("--out-file")
        .arg(&plan_out)
        .arg(&ok_cbom)
        .status()
        .expect("run cbom-plan");
    assert!(p_status.success() && plan_out.exists());

    let scan_json = dir.join("scan.json");
    std::fs::write(&scan_json, r#"{"server_scan_results":[]}"#).unwrap();
    let tls_out = dir.join("tls.cdx.json");
    let t_status = Command::new(app_exe())
        .args(["--export", "tls-cbom", "--out-file"])
        .arg(&tls_out)
        .arg(&scan_json)
        .status()
        .expect("run tls-cbom");
    assert!(t_status.success() && tls_out.exists());

    let _ = std::fs::remove_dir_all(&dir);
}
