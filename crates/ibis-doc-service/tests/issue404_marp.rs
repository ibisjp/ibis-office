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
