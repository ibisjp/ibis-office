// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0347: what a command takes is saved: a watermark in a document with no header, and a new chart after the theme's colours or its slide's layout changed.

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

/// The file `kind` with `commands` applied, saved and opened again.
fn saved(name: &str, kind: ibis_formats::Kind, file: &str, commands: &[(&str, Value)]) -> (Service, Value) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    std::fs::write(dir.join(file), ibis_formats::blank_file(kind).unwrap()).unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let path = |name: &str| dir.join(name).to_string_lossy().to_string();
    let id = s.call("app_open_document", &json!({ "path": path(file) })).unwrap()["document_id"].clone();
    for (tool, args) in commands {
        let mut args = args.clone();
        args["document_id"] = id.clone();
        s.call(tool, &args).unwrap_or_else(|e| panic!("{name}: {tool} {args}: {e}"));
    }
    let out = path(&format!("saved-{file}"));
    s.call("app_save_document", &json!({ "document_id": id, "path": out })).unwrap_or_else(|e| panic!("{name}: not saved: {e}"));
    let id = s.call("app_open_document", &json!({ "path": out })).unwrap()["document_id"].clone();
    (s, id)
}

fn chart() -> (&'static str, Value) {
    ("pptx_insert_chart", json!({ "slide": 1, "kind": "column", "data": [["店", "売上"], ["架空一号店", 10], ["架空二号店", 20]] }))
}

#[test]
fn k0347_a_watermark_in_a_document_with_no_header() {
    let (mut s, id) = saved("k0347-watermark", ibis_formats::Kind::Document, "a.docx", &[("docx_set_watermark", json!({ "text": "社外秘" }))]);
    assert_eq!(s.call("docx_get_page_setup", &json!({ "document_id": id })).unwrap()["watermark"]["text"], "社外秘");
}

#[test]
fn k0347_a_new_chart_after_the_theme_or_the_layout_changed() {
    for (name, then) in [("k0347-theme", ("pptx_set_theme", json!({ "colors": { "accent1": "#123456" } }))), ("k0347-layout", ("pptx_set_slide_properties", json!({ "slide": 1, "layout": "LAYOUT" })))] {
        let mut then = then;
        if name == "k0347-layout" {
            // Another layout of the file.
            let layout = other_layout();
            then.1["layout"] = json!(layout);
        }
        let (mut s, id) = saved(name, ibis_formats::Kind::Presentation, "a.pptx", &[chart(), then]);
        let charts = s.call("pptx_list_charts", &json!({ "document_id": id, "slide": 1 })).unwrap();
        assert!(charts.to_string().contains("架空一号店") || charts.to_string().contains("売上"), "{name}: {charts}");
    }
}

fn other_layout() -> String {
    let (mut s, id) = saved("k0347-layouts", ibis_formats::Kind::Presentation, "a.pptx", &[]);
    let layouts = s.call("pptx_list_layouts", &json!({ "document_id": id })).unwrap();
    layouts["layouts"].as_array().and_then(|l| l.get(1)).and_then(|l| l["name"].as_str()).unwrap_or_else(|| panic!("{layouts}")).to_string()
}
