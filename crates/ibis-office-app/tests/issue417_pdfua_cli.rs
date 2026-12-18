// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 2 (D10 / D15 / T27 / T28 / T29):
//! End-to-end CLI (`ibisOffice --check pdf-ua <FILE>`) and MCP (`app_get_pdf_ua_report`)
//! parity tests, exit code verification, real ibisOffice plain PDF & PDF/A-2b inspection,
//! and bad input handling without launching any GUI window.

use std::path::PathBuf;
use std::process::Command;

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build_pdf_ua(compliant: bool) -> Vec<u8> {
    let mut objs: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut next_id = 3u32;
    objs.push((2, b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec()));
    let mut cat = String::from(
        "<< /Type /Catalog /Pages 2 0 R /Lang (ja-JP) /MarkInfo << /Marked true >> /ViewerPreferences << /DisplayDocTitle true >>",
    );
    let struct_id = next_id;
    next_id += 1;
    objs.push((struct_id, b"<< /Type /StructTreeRoot /K [] >>".to_vec()));
    cat.push_str(&format!(" /StructTreeRoot {struct_id} 0 R"));
    if compliant {
        let oid = next_id;
        next_id += 1;
        objs.push((oid, b"<< /Type /Outlines /Count 0 >>".to_vec()));
        cat.push_str(&format!(" /Outlines {oid} 0 R"));
    }
    let meta_id = next_id;
    next_id += 1;
    let part = if compliant { "<pdfuaid:part>1</pdfuaid:part>" } else { "" };
    let xmp = format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/">{part}<dc:title><rdf:Alt><rdf:li xml:lang="x-default">CLI Parity Test</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#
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
    objs.push((info_id, b"<< /Title (CLI Parity Test) >>".to_vec()));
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

/// T27 + T28 + T29: Headless CLI `ibisOffice --check pdf-ua <FILE>` matches MCP `app_get_pdf_ua_report`
/// identically, returns exit code 0 (all 8 pass) / 1 (missing items) / 2 (bad/encrypted/empty input),
/// and correctly inspects real ibisOffice-exported plain PDF and PDF/A-2b.
#[test]
fn issue417_t28_t29_cli_check_pdf_ua_and_mcp_parity() {
    let bin = env!("CARGO_BIN_EXE_ibisOffice");
    let root = repo_root();
    let dir = root.join("target/test-issue417-cli-pdfua");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test dir");

    let compliant_pdf = dir.join("compliant.pdf");
    let partial_pdf = dir.join("partial.pdf");
    let empty_pdf = dir.join("empty.pdf");
    let corrupt_pdf = dir.join("corrupt.pdf");
    let out_json = dir.join("report.json");

    std::fs::write(&compliant_pdf, build_pdf_ua(true)).unwrap();
    std::fs::write(&partial_pdf, build_pdf_ua(false)).unwrap();
    std::fs::write(&empty_pdf, b"").unwrap();
    std::fs::write(&corrupt_pdf, b"%PDF-1.7\ngarbage").unwrap();

    let mut service = Service::new(&[root.clone(), dir.clone()], false, Limits::default());

    // 1. Compliant 8/8 PDF: CLI exits 0, stdout JSON == MCP `app_get_pdf_ua_report` JSON
    let out_ok = Command::new(bin)
        .args(["--check", "pdf-ua", compliant_pdf.to_str().unwrap()])
        .output()
        .expect("run --check pdf-ua compliant");
    assert_eq!(
        out_ok.status.code(),
        Some(0),
        "compliant PDF must exit 0; stderr={}",
        String::from_utf8_lossy(&out_ok.stderr)
    );
    let cli_ok_json: serde_json::Value =
        serde_json::from_slice(&out_ok.stdout).expect("valid JSON on stdout");
    let mcp_ok_json = service
        .call("app_get_pdf_ua_report", &json!({ "path": compliant_pdf.to_string_lossy() }))
        .expect("mcp full");
    assert_eq!(cli_ok_json, mcp_ok_json, "T28: CLI and MCP JSON must be identical");
    assert_eq!(cli_ok_json["compliant"], json!(true));
    assert_eq!(cli_ok_json["passed"], json!(8));

    // 2. Partial PDF: CLI exits 1, --out-file writes exact same JSON as MCP
    let out_partial = Command::new(bin)
        .args([
            "--check",
            "pdf-ua",
            "--out-file",
            out_json.to_str().unwrap(),
            partial_pdf.to_str().unwrap(),
        ])
        .output()
        .expect("run --check pdf-ua partial");
    assert_eq!(out_partial.status.code(), Some(1), "partial PDF must exit 1");
    let file_json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&out_json).expect("read out_json")).expect("valid JSON");
    let mcp_partial_json = service
        .call("app_get_pdf_ua_report", &json!({ "path": partial_pdf.to_string_lossy() }))
        .expect("mcp partial");
    assert_eq!(file_json, mcp_partial_json, "T28: CLI --out-file and MCP JSON must match");
    assert_eq!(file_json["compliant"], json!(false));

    // 3. T27 real ibisOffice plain PDF & PDF/A-2b generated via `--export pdf` & `--export pdfa-2b`
    let sample_md = dir.join("sample.md");
    std::fs::write(&sample_md, "---\ntitle: PDF/UA Check Sample\nlang: en-US\n---\n\n# Sample\n\nBody text.\n")
        .unwrap();

    let exp_plain = Command::new(bin)
        .args([
            "--export",
            "pdf",
            "--out-dir",
            dir.to_str().unwrap(),
            sample_md.to_str().unwrap(),
        ])
        .output()
        .expect("export plain pdf");
    assert_eq!(
        exp_plain.status.code(),
        Some(0),
        "export plain pdf failed: {}",
        String::from_utf8_lossy(&exp_plain.stderr)
    );
    let plain_pdf = dir.join("sample.pdf");
    let chk_plain = Command::new(bin)
        .args(["--check", "pdf-ua", plain_pdf.to_str().unwrap()])
        .output()
        .expect("check plain pdf");
    assert_eq!(chk_plain.status.code(), Some(1), "plain untagged PDF must exit 1");
    let plain_json: serde_json::Value = serde_json::from_slice(&chk_plain.stdout).unwrap();
    let plain_mcp = service
        .call("app_get_pdf_ua_report", &json!({ "path": plain_pdf.to_string_lossy() }))
        .unwrap();
    assert_eq!(plain_json, plain_mcp);
    assert_eq!(plain_json["compliant"], json!(false));
    assert!(
        plain_json["missing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "pdf-ua.struct-tree-root")
    );

    let pdfa_dir = dir.join("pdfa");
    std::fs::create_dir_all(&pdfa_dir).unwrap();
    let exp_pdfa = Command::new(bin)
        .args([
            "--export",
            "pdfa-2b",
            "--out-dir",
            pdfa_dir.to_str().unwrap(),
            sample_md.to_str().unwrap(),
        ])
        .output()
        .expect("export pdfa-2b");
    assert_eq!(
        exp_pdfa.status.code(),
        Some(0),
        "export pdfa-2b failed: {}",
        String::from_utf8_lossy(&exp_pdfa.stderr)
    );
    let pdfa_pdf = pdfa_dir.join("sample.pdf");
    let chk_pdfa = Command::new(bin)
        .args(["--check", "pdf-ua", pdfa_pdf.to_str().unwrap()])
        .output()
        .expect("check pdfa-2b");
    assert_eq!(chk_pdfa.status.code(), Some(1), "PDF/A-2b without tags must exit 1");
    let pdfa_json: serde_json::Value = serde_json::from_slice(&chk_pdfa.stdout).unwrap();
    let checks = pdfa_json["checks"].as_array().unwrap();
    // PDF/A-2b carries XMP dc:title (from document properties) but lacks pdfuaid:part and /StructTreeRoot
    assert_eq!(
        checks.iter().find(|c| c["id"] == "pdf-ua.xmp-dc-title").unwrap()["passed"],
        json!(true),
        "PDF/A-2b must have XMP dc:title: {pdfa_json}"
    );
    assert_eq!(
        checks.iter().find(|c| c["id"] == "pdf-ua.xmp-pdfuaid-part").unwrap()["passed"],
        json!(false),
        "PDF/A-2b lacks pdfuaid:part"
    );
    assert_eq!(
        checks.iter().find(|c| c["id"] == "pdf-ua.struct-tree-root").unwrap()["passed"],
        json!(false),
        "PDF/A-2b lacks /StructTreeRoot"
    );

    // 4. T29 CLI bad inputs (0-byte, corrupt, encrypted) -> exit 2 with descriptive stderr, never panic
    let enc_pdf = root.join("crates/ibis-pdf/tests/fixtures/password/aes-256.pdf");
    for (label, path) in [
        ("empty", empty_pdf.as_path()),
        ("corrupt", corrupt_pdf.as_path()),
        ("encrypted", enc_pdf.as_path()),
    ] {
        let out = Command::new(bin)
            .args(["--check", "pdf-ua", path.to_str().unwrap()])
            .output()
            .unwrap_or_else(|e| panic!("spawn {label}: {e}"));
        assert_eq!(out.status.code(), Some(2), "{label}: expected exit code 2");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.trim().is_empty(), "{label}: stderr must contain reason");
    }

    let _ = std::fs::remove_dir_all(&dir);
}
