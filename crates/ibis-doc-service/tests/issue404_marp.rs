// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 (`tasks/doc/test-design/issue-404-marp.md`) through the MCP server: a Marp deck opens as a presentation and other Markdown as a document
//! (A8), the deck is saved as a .pptx and as its Markdown (E5), and its theme read back is the data file's (T11).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404");
    for name in ["basic.md", "plain.md", "images.md", "issue404-blue.png"] {
        std::fs::copy(from.join(name), dir.join(name)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn open(s: &mut Service, dir: &Path, name: &str) -> String {
    s.call("app_open_document", &json!({ "path": dir.join(name).to_string_lossy() })).unwrap_or_else(|e| panic!("{name}: {}", e.code))["document_id"].as_str().unwrap().to_string()
}

#[test]
fn issue404_a8_e5_t11_a_deck_through_mcp() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("issue404_marp");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    // A8: the deck is a presentation of 5 slides whose text can be read.
    let id = open(&mut s, &dir, "basic.md");
    let slides = s.call("pptx_list_slides", &json!({ "document_id": id })).unwrap();
    let list = slides["slides"].as_array().unwrap();
    assert_eq!(list.len(), 5, "{slides}");
    let text = serde_json::to_string(&slides).unwrap();
    assert!(text.contains("架空の新製品の紹介"), "{text}");
    // Other Markdown is a document.
    let plain = open(&mut s, &dir, "plain.md");
    assert!(s.call("docx_get_text", &json!({ "document_id": plain })).is_ok());
    assert!(s.call("pptx_list_slides", &json!({ "document_id": plain })).is_err());
    // The pictures are read from the deck's folder.
    let images = open(&mut s, &dir, "images.md");
    let first = s.call("pptx_get_slide", &json!({ "document_id": images, "slide": 1 })).unwrap();
    assert!(serde_json::to_string(&first).unwrap().to_lowercase().contains("picture"), "{first}");
    // E5: saved as a .pptx, a presentation of 5 slides.
    s.call("app_save_document", &json!({ "document_id": id, "path": dir.join("basic.pptx").to_string_lossy() })).unwrap();
    let back = ibis_odf::read(&std::fs::read(dir.join("basic.pptx")).unwrap()).unwrap();
    assert_eq!(back.slides.len(), 5);
    // T11: the theme changed is the data file's; saved as Markdown, `theme:` says it.
    let gaia = ibis_formats::marp::themes::theme("gaia").unwrap();
    let colors: serde_json::Map<String, serde_json::Value> = gaia.colors.iter().map(|(slot, rgb)| (slot.clone(), json!(format!("#{:06X}", rgb.0)))).collect();
    let set = s.call("pptx_set_theme", &json!({ "document_id": id, "colors": colors }));
    if set.is_ok() {
        let theme = serde_json::to_string(&s.call("pptx_get_theme", &json!({ "document_id": id })).unwrap()).unwrap().to_uppercase();
        for (_, rgb) in &gaia.colors {
            assert!(theme.contains(&format!("{:06X}", rgb.0)), "{theme}");
        }
        s.call("app_save_document", &json!({ "document_id": id, "path": dir.join("saved.md").to_string_lossy() })).unwrap();
        let saved = std::fs::read_to_string(dir.join("saved.md")).unwrap();
        assert!(saved.contains("theme: gaia"), "{saved}");
    } else {
        panic!("pptx_set_theme: {:?}", set.err().map(|e| e.code));
    }
}

#[test]
fn issue404_s2_replace_slide_markdown_and_layout_loop() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("issue404_s2_replace");
    let original_md = std::fs::read_to_string(dir.join("basic.md")).unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let id = open(&mut s, &dir, "basic.md");

    // Replace slide 2 with a structured KPI slide and inspect immediately with `pptx_get_slide_layout` (#390 loop).
    for (layout, body) in [
        ("kpi", "## Q4 業績サマリー\n\n- **142%** 前年比売上\n- **4.9** 満足度\n- **99.9%** 稼働率"),
        ("comparison", "## 比較\n\n### 現行案\n手作業 4 時間\n\n### 新案\n自動 15 分"),
        ("timeline", "## 進行計画\n\n- **設計** 仕様確定\n- **実装** 自動レイアウト\n- **検証** 診断通過"),
        ("columns", "## 2 列整理\n\n左列の説明\n\n<!-- split -->\n\n右列の説明"),
        ("grid", "## 4 象限\n\n### A\n項目 1\n\n### B\n項目 2\n\n### C\n項目 3\n\n### D\n項目 4"),
    ] {
        let rep = s
            .call(
                "pptx_replace_slide_markdown",
                &json!({ "document_id": id, "slide": 2, "markdown": body, "layout": layout }),
            )
            .unwrap_or_else(|e| panic!("replace {layout}: {}", e.message));
        assert_eq!(rep["layout"], layout);
        assert_eq!(rep["slide"], 2);
        let diag = s.call("pptx_get_slide_layout", &json!({ "document_id": id, "slide": 2 })).unwrap();
        assert_eq!(diag["summary"]["out_of_bounds_shapes"], 0, "{layout}: {diag}");
        assert_eq!(diag["summary"]["overlap_candidates"], 0, "{layout}: {diag}");
        assert_eq!(diag["summary"]["occluding_overlaps"], 0, "{layout}: {diag}");
    }

    // Saving as Markdown keeps every untouched slide byte-for-byte identical while writing the replaced slide 2.
    let saved_path = dir.join("after-replace.md");
    s.call("app_save_document", &json!({ "document_id": id, "path": saved_path.to_string_lossy(), "overwrite": true })).unwrap();
    let saved_md = std::fs::read_to_string(&saved_path).unwrap();
    assert!(saved_md.contains("<!-- _layout: grid -->"), "{saved_md}");
    let orig_parts: Vec<&str> = original_md.split("\n---\n").collect();
    let saved_parts: Vec<&str> = saved_md.split("\n---\n").collect();
    assert_eq!(orig_parts.len(), saved_parts.len());
    for unchanged in [0, 1, 3, 4, 5] {
        assert_eq!(orig_parts[unchanged], saved_parts[unchanged], "part {unchanged} untouched");
    }

    // Undo all 5 replacements: restores original slide 2 and MarpOrigin byte-for-byte.
    s.call("app_undo_document", &json!({ "document_id": id, "count": 5 })).unwrap();
    let undone_path = dir.join("undone.md");
    s.call("app_save_document", &json!({ "document_id": id, "path": undone_path.to_string_lossy(), "overwrite": true })).unwrap();
    assert_eq!(std::fs::read_to_string(&undone_path).unwrap(), original_md);

    // Validation errors: multi-slide markdown, out-of-range slide, unknown arg.
    let e_multi = s
        .call("pptx_replace_slide_markdown", &json!({ "document_id": id, "slide": 2, "markdown": "# A\n\n---\n\n# B" }))
        .unwrap_err();
    assert_eq!(e_multi.code, "invalid_argument");
    let e_range = s
        .call("pptx_replace_slide_markdown", &json!({ "document_id": id, "slide": 99, "markdown": "# A" }))
        .unwrap_err();
    assert_eq!(e_range.code, "out_of_range");
    let e_unk = s
        .call("pptx_replace_slide_markdown", &json!({ "document_id": id, "slide": 1, "markdown": "# A", "extra": 1 }))
        .unwrap_err();
    assert_eq!(e_unk.code, "invalid_argument");

    // Plain `.pptx` (non-Marp) also accepts `pptx_replace_slide_markdown` and supports undo.
    let pptx_path = dir.join("plain.pptx");
    s.call("app_save_document", &json!({ "document_id": id, "path": pptx_path.to_string_lossy(), "overwrite": true })).unwrap();
    let pid = open(&mut s, &dir, "plain.pptx");
    let r = s
        .call("pptx_replace_slide_markdown", &json!({ "document_id": pid, "slide": 1, "markdown": "## 新規差し替え\n\n- **99%** 完了", "layout": "kpi" }))
        .unwrap();
    assert_eq!(r["layout"], "kpi");
    let diag = s.call("pptx_get_slide_layout", &json!({ "document_id": pid, "slide": 1 })).unwrap();
    assert_eq!(diag["summary"]["out_of_bounds_shapes"], 0, "{diag}");
    assert_eq!(diag["summary"]["overlap_candidates"], 0, "{diag}");
    assert_eq!(diag["summary"]["occluding_overlaps"], 0, "{diag}");
}

