// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #428 T10(c): MCP tools contract, path traversal protection, and end-to-end invocation for all 6 CBOM tools.

use ibis_doc_service::{Limits, Service, catalog};
use serde_json::json;

#[test]
fn issue428_t10_mcp_cbom_tools_contract_and_path_safety() {
    let expected_tools = [
        "app_export_tls_cbom",
        "app_export_cbom_plan",
        "app_export_cbom_check",
        "app_export_cbom_rollup",
        "app_export_cbom_dependency_paths",
        "app_export_signed_document_audit",
    ];
    for name in expected_tools {
        assert!(
            catalog().iter().any(|t| t.name == name),
            "MCP catalog missing {name}"
        );
        assert!(
            ibis_doc_service::categories::category_of(name).is_some(),
            "{name} must belong to a category"
        );
    }

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue428-mcp-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let scan_path = dir.join("scan.json");
    std::fs::write(
        &scan_path,
        r#"{"server_scan_results":[{"server_location":{"hostname":"pqc.example.test","port":443},"scan_result":{"tls_1_3_cipher_suites":{"result":{"accepted_cipher_suites":[{"cipher_suite":{"name":"TLS_AES_256_GCM_SHA384"},"ephemeral_key":{"group_name":"X25519MLKEM768"}}]}}}},{"server_location":{"hostname":"legacy.example.test","port":443},"scan_result":{"tls_1_0_cipher_suites":{"result":{"accepted_cipher_suites":[{"cipher_suite":{"name":"TLS_RSA_WITH_AES_128_CBC_SHA"}}]}}}}]}"#,
    )
    .unwrap();
    let hosts_path = dir.join("hosts.csv");
    std::fs::write(&hosts_path, "host,system_name,owner,group\npqc.example.test,Edge,sec,infra\n").unwrap();
    let cbom_out = dir.join("observed.json");
    let tls_xlsx = dir.join("tls.xlsx");

    let mut svc = Service::new(&[dir.clone()], false, Limits::default());

    // 1. app_export_tls_cbom
    let r1 = svc
        .call(
            "app_export_tls_cbom",
            &json!({
                "scan_path": scan_path.to_str().unwrap(),
                "hosts_csv_path": hosts_path.to_str().unwrap(),
                "output_cbom_path": cbom_out.to_str().unwrap(),
                "output_xlsx_path": tls_xlsx.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_tls_cbom");
    assert_eq!(r1["total_hosts"], 2);
    assert_eq!(r1["hybrid_pqc_hosts"], 1);
    assert!(cbom_out.exists() && tls_xlsx.exists());

    // Path traversal outside allow_dirs must be rejected safely!
    let outside = dir.parent().unwrap().join("escape-428.xlsx");
    let err = svc.call(
        "app_export_tls_cbom",
        &json!({
            "scan_path": scan_path.to_str().unwrap(),
            "output_xlsx_path": outside.to_str().unwrap()
        }),
    );
    assert!(err.is_err(), "path traversal outside allow_dirs must fail");

    // 2. app_export_cbom_plan
    let ledger_yaml = dir.join("ledger.yaml");
    std::fs::write(
        &ledger_yaml,
        include_str!("../../../publish/docs/templates/cbom/ledger-profile-default.yaml"),
    )
    .unwrap();
    let plan_xlsx = dir.join("plan.xlsx");
    let r2 = svc
        .call(
            "app_export_cbom_plan",
            &json!({
                "cbom_path": cbom_out.to_str().unwrap(),
                "profile_path": ledger_yaml.to_str().unwrap(),
                "output_path": plan_xlsx.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_cbom_plan");
    assert!(r2["total_assets"].as_u64().unwrap() >= 2);
    assert!(plan_xlsx.exists());

    // 3. app_export_cbom_check
    let comp_yaml = dir.join("comp.yaml");
    std::fs::write(
        &comp_yaml,
        include_str!("../../../publish/docs/templates/cbom/compliance-profile-default.yaml"),
    )
    .unwrap();
    let check_out = dir.join("check.json");
    let r3 = svc
        .call(
            "app_export_cbom_check",
            &json!({
                "cbom_path": cbom_out.to_str().unwrap(),
                "profile_path": comp_yaml.to_str().unwrap(),
                "output_path": check_out.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_cbom_check");
    assert_eq!(r3["passed"], false); // legacy TLS 1.0 triggers violation
    assert!(check_out.exists());

    // 4. app_export_cbom_rollup
    let rollup_xlsx = dir.join("rollup.xlsx");
    let rollup_csv = dir.join("rollup.csv");
    let r4 = svc
        .call(
            "app_export_cbom_rollup",
            &json!({
                "ledger_paths": [plan_xlsx.to_str().unwrap()],
                "as_of_date": "2028-01-01",
                "output_xlsx_path": rollup_xlsx.to_str().unwrap(),
                "output_csv_path": rollup_csv.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_cbom_rollup");
    assert_eq!(r4["systems"].as_array().unwrap().len(), 1);
    assert!(rollup_xlsx.exists() && rollup_csv.exists());

    // 5. app_export_cbom_dependency_paths
    let dep_xlsx = dir.join("deps.xlsx");
    let dep_mmd = dir.join("deps.mmd");
    let r5 = svc
        .call(
            "app_export_cbom_dependency_paths",
            &json!({
                "bom_paths": [cbom_out.to_str().unwrap()],
                "output_xlsx_path": dep_xlsx.to_str().unwrap(),
                "output_mermaid_path": dep_mmd.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_cbom_dependency_paths");
    assert!(r5["mermaid"].as_str().unwrap().starts_with("flowchart LR"));
    assert!(dep_xlsx.exists() && dep_mmd.exists());

    // 6. app_export_signed_document_audit
    let plain_docx = dir.join("plain.docx");
    std::fs::write(
        &plain_docx,
        ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap(),
    )
    .unwrap();
    let audit_xlsx = dir.join("audit.xlsx");
    let r6 = svc
        .call(
            "app_export_signed_document_audit",
            &json!({
                "document_paths": [plain_docx.to_str().unwrap()],
                "output_xlsx_path": audit_xlsx.to_str().unwrap(),
                "overwrite": true
            }),
        )
        .expect("app_export_signed_document_audit");
    assert_eq!(r6["audited_count"], 1);
    assert!(audit_xlsx.exists());

    let _ = std::fs::remove_dir_all(&dir);
}
