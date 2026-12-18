// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 2-D (`tasks/doc/test-design/issue-404-stage2d-handout.md`):
//! MCP `pptx_export_handout` (T15) and `pptx_replace_slide_markdown` -> `pptx_export_handout` integration (T19).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn sandbox(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/doc-service-tests")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404-handout");
    for f in ["single-source.md", "handout-diagram.png", "no-handout.md"] {
        std::fs::copy(from.join(f), dir.join(f)).unwrap();
    }
    let pptx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/pptx-plan.pptx");
    std::fs::copy(&pptx, dir.join("pptx-plan.pptx")).unwrap();
    dir.canonicalize().unwrap()
}

fn docx_text(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let pres = ibis_odf::read(&bytes).expect("valid docx");
    let doc = pres.flow.as_ref().expect("flow document");
    let mut out = Vec::new();
    for block in &doc.body {
        match block {
            ibis_doc_model::Block::Paragraph(p) => {
                let s: String = p
                    .runs
                    .iter()
                    .filter_map(|r| match &r.kind {
                        ibis_doc_model::FlowRunKind::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                out.push(s);
            }
            ibis_doc_model::Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        for b in &cell.blocks {
                            if let ibis_doc_model::Block::Paragraph(p) = b {
                                let s: String = p
                                    .runs
                                    .iter()
                                    .filter_map(|r| match &r.kind {
                                        ibis_doc_model::FlowRunKind::Text(t) => Some(t.as_str()),
                                        _ => None,
                                    })
                                    .collect();
                                out.push(s);
                            }
                        }
                    }
                }
            }
        }
    }
    out.join("\n")
}

// T15: MCP `pptx_export_handout` on Marp deck (default / include_notes / no summary / range / overwrite / allow_dirs) and plain .pptx.
#[test]
fn issue404_t15_mcp_pptx_export_handout() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("issue404_handout_t15");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());

    let doc_id = s
        .call("app_open_document", &json!({ "path": dir.join("single-source.md").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();

    let out_default = dir.join("handout-default.docx");
    let res = s
        .call(
            "pptx_export_handout",
            &json!({
                "document_id": doc_id,
                "path": out_default.to_string_lossy(),
            }),
        )
        .expect("pptx_export_handout default");
    assert_eq!(res["slide_count"], 4, "{res}");
    assert_eq!(res["handout_block_count"], 4, "{res}");
    assert!(res["bytes"].as_u64().unwrap_or(0) > 1000, "{res}");

    let xml = docx_text(&out_default);
    assert!(xml.contains("render_pipeline"));
    assert!(xml.contains("計測条件と補足表"));
    assert!(!xml.contains("発表者メモ：時間配分3分"), "notes must be excluded by default");

    // Existing file without overwrite=true is rejected; overwrite=true succeeds.
    let err = s
        .call(
            "pptx_export_handout",
            &json!({
                "document_id": doc_id,
                "path": out_default.to_string_lossy(),
            }),
        )
        .expect_err("must reject overwrite without flag");
    assert_eq!(err.code, "already_exists");

    let res_notes = s
        .call(
            "pptx_export_handout",
            &json!({
                "document_id": doc_id,
                "path": out_default.to_string_lossy(),
                "include_notes": true,
                "include_slide_summary": false,
                "range": "2-3",
                "overwrite": true,
            }),
        )
        .expect("pptx_export_handout with notes and range");
    assert_eq!(res_notes["slide_count"], 2, "{res_notes}");
    assert_eq!(res_notes["handout_block_count"], 2, "{res_notes}");
    let xml_notes = docx_text(&out_default);
    assert!(xml_notes.contains("発表者メモ：時間配分3分"));
    assert!(!xml_notes.contains("処理速度を 3.2 倍改善"), "slide summary omitted");

    // Path outside allow_dirs is rejected.
    let outside = dir.parent().unwrap().join("outside-handout.docx");
    assert!(
        s.call(
            "pptx_export_handout",
            &json!({ "document_id": doc_id, "path": outside.to_string_lossy() }),
        )
        .is_err(),
        "path outside allow_dirs must be rejected"
    );

    // Plain .pptx (non-Marp) also succeeds through `pptx_export_handout`.
    let pptx_id = s
        .call("app_open_document", &json!({ "path": dir.join("pptx-plan.pptx").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let out_pptx = dir.join("plain-handout.docx");
    let res_pptx = s
        .call(
            "pptx_export_handout",
            &json!({ "document_id": pptx_id, "path": out_pptx.to_string_lossy() }),
        )
        .expect("plain pptx handout");
    assert!(res_pptx["slide_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(res_pptx["handout_block_count"], 0);
    assert!(out_pptx.is_file());
}

// T19: `pptx_replace_slide_markdown` (stage 2-B) updates `:::handout` and immediately reflects in `pptx_export_handout` and saved `.md`.
#[test]
fn issue404_t19_replace_slide_markdown_reflects_in_handout_and_save() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("issue404_handout_t19");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let doc_id = s
        .call("app_open_document", &json!({ "path": dir.join("single-source.md").to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Replace slide 2 with a new slide AND updated :::handout block.
    let new_slide_md = "\
## 更新されたアーキテクチャ

- 改訂済み要点

:::handout
UPDATED_HANDOUT_SLIDE2_FROM_MCP
:::";
    s.call(
        "pptx_replace_slide_markdown",
        &json!({
            "document_id": doc_id,
            "slide": 2,
            "markdown": new_slide_md,
        }),
    )
    .expect("replace slide 2");

    let out_docx = dir.join("after-replace.docx");
    let res = s
        .call(
            "pptx_export_handout",
            &json!({ "document_id": doc_id, "path": out_docx.to_string_lossy() }),
        )
        .expect("export handout after replace");
    assert_eq!(res["slide_count"], 4);
    let xml = docx_text(&out_docx);
    assert!(xml.contains("UPDATED_HANDOUT_SLIDE2_FROM_MCP"), "updated handout must appear in exported DOCX");
    assert!(!xml.contains("render_pipeline"), "old slide 2 handout must be replaced");
    assert!(xml.contains("計測条件と補足表"), "other slides' handouts must remain intact");

    // Saving back as Markdown also preserves the updated handout and untouched slides.
    let saved_md = dir.join("after-replace.md");
    s.call(
        "app_save_document",
        &json!({ "document_id": doc_id, "path": saved_md.to_string_lossy() }),
    )
    .expect("save updated md");
    let text = std::fs::read_to_string(&saved_md).unwrap();
    assert!(text.contains("UPDATED_HANDOUT_SLIDE2_FROM_MCP"));
    assert!(text.contains("計測条件と補足表"));
}
