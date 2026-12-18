// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 2-D (`tasks/doc/test-design/issue-404-stage2d-handout.md`):
//! CLI `--export docx` & `--export pptx` from a single Marp source (T13),
//! CLI vs MCP vs direct API identical `word/document.xml` (T17), and plain `.md --export docx` non-regression (T20).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/issue404-handout-cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404-handout");
    for f in ["single-source.md", "handout-diagram.png"] {
        std::fs::copy(from.join(f), dir.join(f)).unwrap();
    }
    let plain = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404/plain.md");
    std::fs::copy(plain, dir.join("plain.md")).unwrap();
    dir.canonicalize().unwrap()
}

fn run_cli(args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(args)
        .output()
        .expect("run ibisOffice CLI");
    assert!(
        out.status.success(),
        "ibisOffice {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

fn read_part(zip_path: &Path, part: &str) -> Vec<u8> {
    let pkg = ibis_ooxml::Package::open(std::fs::read(zip_path).unwrap()).expect("valid ooxml");
    pkg.read(part).unwrap_or_else(|e| panic!("{}: {part}: {e}", zip_path.display()))
}

// T13: single-source.md -> CLI `--export pptx` + `--export docx` + `--range` + `--include-notes` + `--no-slide-summary`.
#[test]
fn issue404_t13_cli_single_source_export_docx_and_pptx() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = work_dir("t13");
    let src = dir.join("single-source.md");
    let src_s = src.to_string_lossy().into_owned();
    let dir_s = dir.to_string_lossy().into_owned();

    // 1. Export PPTX from the same source.
    run_cli(&["--export", "pptx", "--out-dir", &dir_s, &src_s]);
    let pptx = dir.join("single-source.pptx");
    assert!(pptx.is_file());
    let back_pptx = ibis_odf::read(&std::fs::read(&pptx).unwrap()).unwrap();
    assert_eq!(back_pptx.slides.len(), 4);

    // 2. Export default handout DOCX.
    run_cli(&["--export", "docx", "--out-dir", &dir_s, &src_s]);
    let docx = dir.join("single-source.docx");
    assert!(docx.is_file());
    let xml = String::from_utf8(read_part(&docx, "word/document.xml")).unwrap();
    assert_eq!(xml.matches("w:val=\"Heading1\"").count(), 4);
    assert!(xml.contains("render_pipeline"));
    assert!(xml.contains("計測条件と補足表"));
    assert!(!xml.contains("発表者メモ：時間配分3分"));

    // 3. Export range 2-3 with --include-notes and --no-slide-summary to explicit --out-file.
    let subset = dir.join("subset.docx");
    let subset_s = subset.to_string_lossy().into_owned();
    run_cli(&[
        "--export",
        "docx",
        "--range",
        "2-3",
        "--include-notes",
        "--no-slide-summary",
        "--out-file",
        &subset_s,
        &src_s,
    ]);
    let sub_xml = String::from_utf8(read_part(&subset, "word/document.xml")).unwrap();
    assert_eq!(sub_xml.matches("w:val=\"Heading1\"").count(), 2);
    assert!(sub_xml.contains("発表者メモ：時間配分3分"));
    assert!(!sub_xml.contains("処理速度を 3.2 倍改善"));
}

// T17: CLI `--export docx`, MCP `pptx_export_handout`, and direct `export_handout_docx` produce identical `word/document.xml`.
#[test]
fn issue404_t17_cli_mcp_and_direct_produce_identical_handout_xml() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = work_dir("t17");
    let src = dir.join("single-source.md");
    let cli_out = dir.join("cli.docx");
    let mcp_out = dir.join("mcp.docx");

    run_cli(&[
        "--export",
        "docx",
        "--out-file",
        &cli_out.to_string_lossy(),
        &src.to_string_lossy(),
    ]);

    let mut svc = ibis_doc_service::Service::new(&[dir.clone()], false, ibis_doc_service::Limits::default());
    let id = svc
        .call("app_open_document", &json!({ "path": src.to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    svc.call(
        "pptx_export_handout",
        &json!({ "document_id": id, "path": mcp_out.to_string_lossy() }),
    )
    .expect("mcp handout export");

    let opened = ibis_formats::markdown::open_markdown_file(std::fs::read(&src).unwrap(), Some(&dir)).unwrap();
    let direct = ibis_formats::marp::handout::export_handout_docx(
        &opened.presentation,
        &ibis_formats::marp::handout::HandoutOptions {
            base_dir: Some(&dir),
            ..Default::default()
        },
    )
    .unwrap();
    let direct_pkg = ibis_ooxml::Package::open(direct.docx_bytes).unwrap();
    let direct_xml = direct_pkg.read("word/document.xml").unwrap();

    let cli_xml = read_part(&cli_out, "word/document.xml");
    let mcp_xml = read_part(&mcp_out, "word/document.xml");

    assert_eq!(cli_xml, direct_xml, "CLI --export docx must match direct export_handout_docx");
    assert_eq!(mcp_xml, direct_xml, "MCP pptx_export_handout must match direct export_handout_docx");
}

// T20: plain Markdown (not Marp) with `--export docx` still exports cleanly as a normal flow document.
#[test]
fn issue404_t20_cli_plain_markdown_exports_as_normal_docx() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = work_dir("t20");
    let plain = dir.join("plain.md");
    let out = dir.join("plain.docx");
    run_cli(&[
        "--export",
        "docx",
        "--out-file",
        &out.to_string_lossy(),
        &plain.to_string_lossy(),
    ]);
    assert!(out.is_file());
    let reopened = ibis_odf::read(&std::fs::read(&out).unwrap()).expect("valid docx from plain.md");
    assert!(reopened.flow.is_some());
}
