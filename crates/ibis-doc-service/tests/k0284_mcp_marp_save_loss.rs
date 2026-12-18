// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0284 T24-T25 (`tasks/doc/test-design/K0284-marp-save-loss.md`): `app_save_document` of a Marp deck to its Markdown after an edit the Markdown
//! cannot say is refused (`marp_edits_lost`, the slide and what named, the file as it was), written with `allow_loss: true` (the losses in
//! `warnings`); a .pptx keeps it; a text only is written as before.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404");
    std::fs::copy(from.join("basic.md"), dir.join("basic.md")).unwrap();
    dir.canonicalize().unwrap()
}

fn open(s: &mut Service, dir: &Path) -> String {
    s.call("app_open_document", &json!({ "path": dir.join("basic.md").to_string_lossy() })).unwrap_or_else(|e| panic!("{}", e.code))["document_id"].as_str().unwrap().to_string()
}

/// The first shape with a text on slide `slide` (1-based): its id.
fn titled(s: &mut Service, id: &str, slide: u64) -> u64 {
    let got = s.call("pptx_get_slide", &json!({ "document_id": id, "slide": slide })).unwrap();
    got["shapes"].as_array().unwrap().iter().find(|sh| sh["text"].is_string()).expect("a shape with text")["shape_id"].as_u64().unwrap()
}

#[test]
fn k0284_t24_a_move_is_refused_then_allowed_and_a_pptx_keeps_it() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("k0284_t24");
    let before = std::fs::read(dir.join("basic.md")).unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let id = open(&mut s, &dir);
    let shape = titled(&mut s, &id, 2);
    s.call("pptx_set_frame", &json!({ "document_id": id, "slide": 2, "frames": [{ "shape": shape, "x": 100, "y": 100, "width": 400, "height": 60 }] })).unwrap();
    let path = dir.join("basic.md");
    let refused = s.call("app_save_document", &json!({ "document_id": id, "path": path.to_string_lossy(), "overwrite": true })).expect_err("T24: refused");
    assert_eq!(refused.code, "marp_edits_lost", "T24: {}", refused.message);
    assert!(refused.message.contains("slide 2") && refused.message.contains("position"), "T24: names the slide and what: {}", refused.message);
    assert_eq!(std::fs::read(&path).unwrap(), before, "T24: the file as it was");
    // A .pptx keeps it.
    let pptx = dir.join("basic.pptx");
    s.call("app_save_document", &json!({ "document_id": id, "path": pptx.to_string_lossy() })).expect("T24: a .pptx is written");
    assert!(pptx.exists());
    // allow_loss: written, the losses in warnings.
    let done = s.call("app_save_document", &json!({ "document_id": id, "path": path.to_string_lossy(), "overwrite": true, "allow_loss": true })).expect("T24: allowed");
    let warnings = serde_json::to_string(&done["warnings"]).unwrap();
    assert!(warnings.contains("marp_edits_lost") && warnings.contains("slide 2"), "T24: {warnings}");
    assert_eq!(done["saved"], json!(true), "T24: written");
    // (A move is all the Markdown would lose here: what is written is the Markdown as it was.)
    assert_eq!(std::fs::read(&path).unwrap(), before, "T24: the move is not in the Markdown");
}

#[test]
fn k0284_t25_a_text_only_is_written_without_a_warning() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = sandbox("k0284_t25");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let id = open(&mut s, &dir);
    s.call("pptx_replace_text", &json!({ "document_id": id, "find": "なぜ作ったか", "replace": "なぜ作ったのか" })).unwrap();
    let path = dir.join("saved.md");
    let done = s.call("app_save_document", &json!({ "document_id": id, "path": path.to_string_lossy() })).expect("T25: written");
    assert_eq!(done["warnings"], json!([]), "T25: {done}");
    assert!(std::fs::read_to_string(&path).unwrap().contains("なぜ作ったのか"));
}
