// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 1 (D15 / L3 / T19): MCP accessibility issue listing tools across DOCX, XLSX, and PPTX.

use std::path::PathBuf;

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn issue417_t19_mcp_list_accessibility_issues_three_formats() {
    let root = repo_root();
    let mut service = Service::new(&[root.clone()], false, Limits::default());

    let cases = [
        ("test/editing/docx-report.docx", "docx_list_accessibility_issues", "xlsx_list_accessibility_issues"),
        ("test/editing/xlsx-sales.xlsx", "xlsx_list_accessibility_issues", "pptx_list_accessibility_issues"),
        ("test/editing/pptx-plan.pptx", "pptx_list_accessibility_issues", "docx_list_accessibility_issues"),
    ];

    for (rel, tool_name, wrong_tool) in cases {
        let path = root.join(rel).to_string_lossy().into_owned();
        let opened = service
            .call("app_open_document", &json!({ "path": path }))
            .unwrap_or_else(|e| panic!("open {rel}: {e:?}"));
        let doc_id = opened["document_id"].as_str().expect("document_id");

        let res = service
            .call(tool_name, &json!({ "document_id": doc_id, "limit": 50 }))
            .unwrap_or_else(|e| panic!("{tool_name} on {rel}: {e:?}"));
        let total = res["total"].as_u64().expect("total");
        assert!(res["counts"]["error"].is_u64(), "{tool_name}: counts.error");
        assert!(res["counts"]["warning"].is_u64(), "{tool_name}: counts.warning");
        assert!(res["counts"]["notice"].is_u64(), "{tool_name}: counts.notice");
        assert!(res["truncated"].is_boolean(), "{tool_name}: truncated");
        let issues = res["issues"].as_array().expect("issues array");
        assert!(total as usize >= issues.len());
        assert!(!issues.is_empty(), "{tool_name} on {rel} expected at least metadata/document issues");

        for item in issues {
            let rule_id = item["rule_id"].as_str().expect("rule_id");
            assert!(rule_id.starts_with("a11y."), "unified rule_id prefix: {rule_id}");
            let sev = item["severity"].as_str().expect("severity");
            assert!(matches!(sev, "error" | "warning" | "notice"), "valid severity: {sev}");
            assert!(!item["wcag"].as_str().unwrap_or("").is_empty(), "wcag present");
            assert!(!item["title"].as_str().unwrap_or("").is_empty(), "english title present");
            assert!(!item["message"].as_str().unwrap_or("").is_empty(), "english message present");
            assert!(item["location"]["kind"].is_string(), "location.kind present");
        }

        // Cross-format tool mismatch must return an explicit error
        assert!(
            service.call(wrong_tool, &json!({ "document_id": doc_id })).is_err(),
            "{wrong_tool} must reject {rel}"
        );

        service
            .call("app_close_document", &json!({ "document_id": doc_id }))
            .expect("close document");
    }

    // All four #417 tools are registered in catalog & categorized for AI Assistant
    for name in [
        "docx_list_accessibility_issues",
        "xlsx_list_accessibility_issues",
        "pptx_list_accessibility_issues",
        "app_get_pdf_ua_report",
    ] {
        assert!(
            ibis_doc_service::catalog().iter().any(|t| t.name == name),
            "catalog must contain {name}"
        );
        assert!(
            ibis_doc_service::categories::category_of(name).is_some(),
            "categories must include {name}"
        );
    }
}

fn minimal_pdf_ua_bytes(include_outlines: bool, include_pdfuaid: bool) -> Vec<u8> {
    let mut objs: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut next_id = 3u32;
    objs.push((2, b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec()));
    let mut cat = String::from(
        "<< /Type /Catalog /Pages 2 0 R /Lang (en-US) /MarkInfo << /Marked true >> /ViewerPreferences << /DisplayDocTitle true >>",
    );
    let struct_id = next_id;
    next_id += 1;
    objs.push((struct_id, b"<< /Type /StructTreeRoot /K [] >>".to_vec()));
    cat.push_str(&format!(" /StructTreeRoot {struct_id} 0 R"));
    if include_outlines {
        let oid = next_id;
        next_id += 1;
        objs.push((oid, b"<< /Type /Outlines /Count 0 >>".to_vec()));
        cat.push_str(&format!(" /Outlines {oid} 0 R"));
    }
    let meta_id = next_id;
    next_id += 1;
    let part_tag = if include_pdfuaid {
        "<pdfuaid:part>1</pdfuaid:part>"
    } else {
        ""
    };
    let xmp = format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/">{part_tag}<dc:title><rdf:Alt><rdf:li xml:lang="x-default">MCP PDF/UA Report</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#
    );
    let stream = format!(
        "<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream",
        xmp.len()
    );
    objs.push((meta_id, stream.into_bytes()));
    cat.push_str(&format!(" /Metadata {meta_id} 0 R >>"));
    objs.insert(0, (1, cat.into_bytes()));

    let info_id = next_id;
    next_id += 1;
    objs.push((info_id, b"<< /Title (MCP PDF/UA Report) >>".to_vec()));
    objs.sort_by_key(|(id, _)| *id);

    let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0usize; next_id as usize];
    for (id, body) in &objs {
        offsets[*id as usize] = pdf.len();
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {next_id}\n0000000000 65535 f \n").as_bytes());
    for id in 1..next_id {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offsets[id as usize]).as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {next_id} /Root 1 0 R /Info {info_id} 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n")
            .as_bytes(),
    );
    pdf
}

/// #417 Stage 2 (D15 / P1 / T28 / T29): MCP `app_get_pdf_ua_report` matches `ibis_pdf::inspect_pdf_ua`,
/// works for compliant & partial PDFs, and returns descriptive errors on bad/encrypted/empty inputs.
#[test]
fn issue417_t28_t29_mcp_app_get_pdf_ua_report() {
    let root = repo_root();
    let dir = root.join("target/test-issue417-mcp-pdfua");
    std::fs::create_dir_all(&dir).expect("create test dir");

    let full_path = dir.join("full.pdf");
    let partial_path = dir.join("partial.pdf");
    let empty_path = dir.join("empty.pdf");
    let corrupt_path = dir.join("corrupt.pdf");

    let full_bytes = minimal_pdf_ua_bytes(true, true);
    let partial_bytes = minimal_pdf_ua_bytes(false, false);
    std::fs::write(&full_path, &full_bytes).unwrap();
    std::fs::write(&partial_path, &partial_bytes).unwrap();
    std::fs::write(&empty_path, b"").unwrap();
    std::fs::write(&corrupt_path, b"not a valid pdf").unwrap();

    let mut service = Service::new(&[root.clone(), dir.clone()], false, Limits::default());

    // 1. Full 8/8 compliant PDF
    let full_res = service
        .call("app_get_pdf_ua_report", &json!({ "path": full_path.to_string_lossy() }))
        .expect("full pdf report");
    assert_eq!(full_res["compliant"], json!(true));
    assert_eq!(full_res["passed"], json!(8));
    assert_eq!(full_res["failed"], json!(0));
    assert_eq!(full_res["total"], json!(8));
    assert_eq!(full_res["missing"], json!([]));
    let expected_full = ibis_doc_service::tools_accessibility::pdf_ua_report_json(
        &ibis_pdf::inspect_pdf_ua(&full_bytes).unwrap(),
    );
    assert_eq!(full_res, expected_full);

    // 2. Partial PDF (missing Outlines + pdfuaid:part)
    let partial_res = service
        .call("app_get_pdf_ua_report", &json!({ "path": partial_path.to_string_lossy() }))
        .expect("partial pdf report");
    assert_eq!(partial_res["compliant"], json!(false));
    assert_eq!(partial_res["passed"], json!(6));
    assert_eq!(partial_res["failed"], json!(2));
    assert_eq!(
        partial_res["missing"],
        json!(["pdf-ua.outlines", "pdf-ua.xmp-pdfuaid-part"])
    );

    // 3. T29 bad inputs: 0-byte, corrupt, password-encrypted -> clean ToolError, never panic
    let err_empty = service
        .call("app_get_pdf_ua_report", &json!({ "path": empty_path.to_string_lossy() }))
        .expect_err("empty pdf must error");
    assert!(!err_empty.message.is_empty());

    let err_corrupt = service
        .call("app_get_pdf_ua_report", &json!({ "path": corrupt_path.to_string_lossy() }))
        .expect_err("corrupt pdf must error");
    assert!(!err_corrupt.message.is_empty());

    let enc_path = root.join("crates/ibis-pdf/tests/fixtures/password/aes-256.pdf");
    let err_enc = service
        .call("app_get_pdf_ua_report", &json!({ "path": enc_path.to_string_lossy() }))
        .expect_err("encrypted pdf must error");
    assert_eq!(err_enc.code, "encrypted_pdf");
    assert!(err_enc.message.to_lowercase().contains("password"));

    // 4. Missing both path and document_id -> invalid argument error
    let err_missing = service
        .call("app_get_pdf_ua_report", &json!({}))
        .expect_err("missing args must error");
    assert_eq!(err_missing.code, "invalid_argument");

    let _ = std::fs::remove_dir_all(&dir);
}
