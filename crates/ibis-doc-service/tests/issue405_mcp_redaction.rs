// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Integration test for #405 Step B / T24 (`issue405_mcp_tools`):
//! `app_list_pdf_redaction_candidates` and `app_export_redacted_pdf`.

use std::path::PathBuf;

use ibis_doc_service::{Access, Limits, Service, catalog};
use ibis_pdf::redaction::{LeakCheckSpec, verify_no_leaks};
use serde_json::json;
use sha2::{Digest, Sha256};

fn build_test_pdf(stream: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut offsets = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-tmp")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test temp dir");
    dir
}

#[test]
fn issue405_mcp_tools() {
    // 1. Verify catalog metadata and access classes.
    let list_tool = catalog()
        .iter()
        .find(|t| t.name == "app_list_pdf_redaction_candidates")
        .expect("app_list_pdf_redaction_candidates registered");
    assert_eq!(list_tool.access, Access::Read);
    assert!(list_tool.returns_content);

    let export_tool = catalog()
        .iter()
        .find(|t| t.name == "app_export_redacted_pdf")
        .expect("app_export_redacted_pdf registered");
    assert_eq!(export_tool.access, Access::File);
    assert!(!export_tool.returns_content);

    // 2. Prepare synthetic PDF in an allowed folder.
    let dir = temp_dir("issue405-mcp");
    let src_path = dir.join("source.pdf");
    let out_path = dir.join("source-redacted.pdf");
    let audit_path = dir.join("source-redacted.audit.json");
    let secret = "SECRET-CLIENT-9981";
    let pdf_bytes = build_test_pdf(&format!(
        "BT /F1 12 Tf 72 720 Td (Tel: 090-1234-5678) Tj ET\n\
         BT /F1 12 Tf 72 695 Td (Code: {secret}) Tj ET\n\
         BT /F1 12 Tf 72 665 Td (Public Notice 2026) Tj ET"
    ));
    std::fs::write(&src_path, &pdf_bytes).expect("write source pdf");
    let original_sha = format!("{:x}", Sha256::digest(&pdf_bytes));

    // 3. Read-only service allows listing candidates and refuses exporting redacted PDF.
    let mut ro_service = Service::new(std::slice::from_ref(&dir), true, Limits::default());
    let listed = ro_service
        .call(
            "app_list_pdf_redaction_candidates",
            &json!({
                "path": src_path.to_str().unwrap(),
                "presets": ["phone"],
                "phrases": [secret],
                "locale": "ja"
            }),
        )
        .expect("list candidates in read-only mode");
    assert_eq!(listed["count"].as_u64(), Some(2), "listed={listed}");
    let ro_err = ro_service
        .call(
            "app_export_redacted_pdf",
            &json!({
                "path": src_path.to_str().unwrap(),
                "output_path": out_path.to_str().unwrap(),
                "phrases": [secret]
            }),
        )
        .expect_err("read-only service must reject file write");
    assert_eq!(ro_err.code, "read_only");

    // 4. Writable service refuses overwriting source file directly (R14).
    let mut rw_service = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let same_err = rw_service
        .call(
            "app_export_redacted_pdf",
            &json!({
                "path": src_path.to_str().unwrap(),
                "output_path": src_path.to_str().unwrap(),
                "phrases": [secret],
                "overwrite": true
            }),
        )
        .expect_err("must refuse overwriting original PDF");
    assert_eq!(same_err.code, "invalid_argument");

    // 5. Export redacted copy + audit certificate JSON.
    let result = rw_service
        .call(
            "app_export_redacted_pdf",
            &json!({
                "path": src_path.to_str().unwrap(),
                "output_path": out_path.to_str().unwrap(),
                "audit_path": audit_path.to_str().unwrap(),
                "presets": ["phone"],
                "phrases": [secret],
                "locale": "ja"
            }),
        )
        .expect("export redacted pdf");

    assert_eq!(result["input_sha256"].as_str(), Some(original_sha.as_str()));
    assert_eq!(result["leak_check_passed"].as_bool(), Some(true));
    assert!(result["glyphs_removed"].as_u64().unwrap_or(0) > 0);
    // Response JSON itself must never echo the redacted secret phrase.
    let result_text = result.to_string();
    assert!(!result_text.contains(secret));
    assert!(!result_text.contains("090-1234-5678"));

    // 6. Original file SHA-256 is completely untouched (T24 / R14).
    let src_after = std::fs::read(&src_path).expect("re-read source");
    assert_eq!(format!("{:x}", Sha256::digest(&src_after)), original_sha);

    // 7. Output PDF passes independent leak-0 verification.
    let out_bytes = std::fs::read(&out_path).expect("read redacted output");
    let leak_report = verify_no_leaks(
        &out_bytes,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec![secret.to_string(), "090-1234-5678".to_string()],
            redacted_regions: Vec::new(),
            require_metadata_stripped: true,
            require_no_incremental_update: true,
        },
    )
    .expect("verify_no_leaks");
    assert!(leak_report.is_clean(), "findings={:?}", leak_report.findings);

    // 8. Audit JSON contains hashes & verification result and ZERO secrets.
    let audit_text = std::fs::read_to_string(&audit_path).expect("read audit json");
    assert!(audit_text.contains(&original_sha));
    assert!(!audit_text.contains(secret));
    assert!(!audit_text.contains("090-1234-5678"));

    // 9. Second export to same output_path without overwrite fails with file_exists.
    let exists_err = rw_service
        .call(
            "app_export_redacted_pdf",
            &json!({
                "path": src_path.to_str().unwrap(),
                "output_path": out_path.to_str().unwrap(),
                "phrases": [secret]
            }),
        )
        .expect_err("must refuse overwriting existing file without overwrite: true");
    assert_eq!(exists_err.code, "file_exists");

    let _ = std::fs::remove_dir_all(&dir);
}

/// T10, T14, T19 where the files are written: the audit record never takes the place of a PDF or of a file that is there, what it holds is not the text that was
/// taken out, and a redaction that fails leaves no file behind.
#[test]
fn issue405_the_audit_record_and_a_failure_touch_no_other_file() {
    let dir = temp_dir("issue405-audit");
    let file = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (src, out, audit) = (file("source.pdf"), file("out.pdf"), file("out.audit.json"));
    let secret = "SECRET-CLIENT-9981";
    let original = build_test_pdf(&format!("BT /F1 12 Tf 72 695 Td (Code: {secret}) Tj ET\nBT /F1 12 Tf 72 665 Td (Public Notice) Tj ET"));
    std::fs::write(&src, &original).unwrap();
    let mut service = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let mut export = |more: serde_json::Value| {
        let mut args = json!({ "path": &src, "output_path": &out, "phrases": [secret], "locale": "ja" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        service.call("app_export_redacted_pdf", &args)
    };
    let names = || {
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };

    // The record in place of the original or of the redacted PDF: refused, with and without `overwrite`, before anything is written.
    for overwrite in [false, true] {
        for place in [&src, &out] {
            assert!(export(json!({ "audit_path": place, "overwrite": overwrite })).is_err(), "{place}");
        }
    }
    assert_eq!(names(), ["source.pdf"]);
    // A text left in the page that must not be there: no file, no temporary file, and the message does not say the text.
    let left = export(json!({ "phrases": [], "regions": [{ "page": 1, "rect": [10, 10, 40, 30] }], "forbidden_phrases": [secret], "audit_path": &audit })).expect_err("the text is still there");
    assert_eq!(left.code, "redaction_failed");
    assert!(!format!("{left:?}").contains(secret), "{left:?}");
    assert_eq!(names(), ["source.pdf"]);

    // A record that is there stays without `overwrite`, and the PDF is not written either.
    std::fs::write(&audit, "mine").unwrap();
    assert_eq!(export(json!({ "audit_path": &audit })).expect_err("the record is there").code, "file_exists");
    assert_eq!(names(), ["out.audit.json", "source.pdf"]);
    assert_eq!(std::fs::read_to_string(&audit).unwrap(), "mine");
    export(json!({ "audit_path": &audit, "overwrite": true })).expect("overwrites when asked");
    assert_eq!(names(), ["out.audit.json", "out.pdf", "source.pdf"], "no temporary file is left");
    let record = std::fs::read_to_string(&audit).unwrap();
    serde_json::from_str::<serde_json::Value>(&record).expect("JSON");
    for part in [secret, "SECRET", "CLIENT", "9981"] {
        // (The hashes are hexadecimal: the digits alone could be in one by chance.)
        let text = if part == "9981" { record.lines().filter(|l| !l.contains("sha256")).collect::<String>() } else { record.clone() };
        assert!(!text.contains(part), "{part} in {record}");
    }
    // A reason that says the text itself is refused, whether its label would fit the rectangle or not: no record has it.
    for (n, rect) in [[60, 680, 400, 715], [60, 680, 62, 715]].into_iter().enumerate() {
        let audit = file(&format!("reason-{n}.audit.json"));
        let refused = export(json!({ "overwrite": true, "audit_path": &audit, "regions": [{ "page": 1, "rect": rect, "reason": format!("about {secret}") }] }));
        assert_eq!(refused.expect_err("the reason says the text").code, "redaction_failed", "reason {n}");
        assert!(!std::path::Path::new(&audit).exists(), "reason {n}");
    }
    assert_eq!(std::fs::read(&src).unwrap(), original, "the original is as it was");

    let _ = std::fs::remove_dir_all(&dir);
}
