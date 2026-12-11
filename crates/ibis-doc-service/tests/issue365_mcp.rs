// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #365 T10 (`tasks/doc/test-design/issue-365.md`): the transparency of a fill, an outline and a picture through MCP on the three screens. Each is set and read back with the
//! reading tool, one Undo takes it back, it is in the saved file as Office writes it, and a value out of 0 to 1 is refused (the commander's decision: not rounded). The tools are listed from
//! the catalog (T31): every format has a tool for each of the fill, the outline and the picture.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn open(s: &mut Service, dir: &Path, name: &str) -> String {
    s.call("app_open_document", &json!({ "path": dir.join(name).to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string()
}

fn call(s: &mut Service, tool: &str, args: Value) -> Value {
    s.call(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn refused(s: &mut Service, tool: &str, args: Value) {
    let error = s.call(tool, &args).expect_err(tool);
    assert_eq!(error.code.to_string(), "invalid_argument", "{tool} {args}: out of range is refused");
}

/// The text of a part of a saved package.
fn part(path: &Path, name: &str) -> String {
    ibis_formats::test_files::part_text(&std::fs::read(path).unwrap(), name).unwrap_or_else(|| panic!("{name} in {}", path.display()))
}

/// T31: the tools that take a transparency, from the catalog: each format has one for the fill, the outline and the picture.
#[test]
fn every_format_has_a_transparency_tool_for_the_fill_the_outline_and_the_picture() {
    let s = Service::new(&[], false, Limits::default());
    let mut found: Vec<String> = Vec::new();
    for tool in s.tools() {
        let schema = (tool.schema)();
        for key in ["transparency", "fill_transparency", "line_transparency"] {
            if schema["properties"].get(key).is_some() {
                found.push(format!("{} {key}", tool.name));
            }
        }
    }
    found.sort();
    for needed in [
        "docx_set_shape_properties fill_transparency",
        "docx_set_shape_properties line_transparency",
        "docx_set_picture_properties transparency",
        "pptx_set_fill transparency",
        "pptx_set_line transparency",
        "pptx_set_picture_properties transparency",
        "xlsx_set_fill transparency",
        "xlsx_set_line transparency",
        "xlsx_set_picture_properties transparency",
    ] {
        assert!(found.iter().any(|f| f == needed), "{needed} is a tool: {found:?}");
    }
}

/// T10 on the slide: a picture's transparency (new: pptx_set_picture_properties) and a shape's fill and outline (pptx_set_fill, pptx_set_line), read back with pptx_get_slide.
#[test]
fn pptx_transparency_is_set_read_back_undone_and_saved() {
    let dir = sandbox("issue365_pptx", &["pptx-picture-color-effects.pptx"]);
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let d = open(&mut s, &dir, "pptx-picture-color-effects.pptx");
    let shapes = |s: &mut Service| call(s, "pptx_get_slide", json!({ "document_id": d, "slide": 1 }))["shapes"].as_array().unwrap().clone();
    let picture = shapes(&mut s).into_iter().find(|v| v["kind"] == "picture").expect("a picture")["shape_id"].clone();
    let of = |s: &mut Service, id: &Value| shapes(s).into_iter().find(|v| v["shape_id"] == *id).unwrap();
    assert_eq!(of(&mut s, &picture)["picture_transparency"], json!(0.0));
    call(&mut s, "pptx_set_picture_properties", json!({ "document_id": d, "slide": 1, "shapes": [picture], "transparency": 0.3 }));
    assert_eq!(of(&mut s, &picture)["picture_transparency"], json!(0.3));
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    assert_eq!(of(&mut s, &picture)["picture_transparency"], json!(0.0), "one Undo takes it back");
    call(&mut s, "app_redo_document", json!({ "document_id": d }));
    let inserted = call(&mut s, "pptx_insert_shape", json!({ "document_id": d, "slide": 1, "kind": "rect", "frame": { "x": 10, "y": 10, "width": 100, "height": 50 } }));
    let rect = inserted["shape"].clone();
    call(&mut s, "pptx_set_fill", json!({ "document_id": d, "slide": 1, "shapes": [rect], "color": "#FF0000", "transparency": 0.5 }));
    call(&mut s, "pptx_set_line", json!({ "document_id": d, "slide": 1, "shapes": [rect], "transparency": 0.25 }));
    let v = of(&mut s, &rect);
    assert_eq!((v["fill_transparency"].clone(), v["line_transparency"].clone(), v["picture_transparency"].clone()), (json!(0.5), json!(0.25), Value::Null), "{v}");
    for (tool, args) in [
        ("pptx_set_picture_properties", json!({ "document_id": d, "slide": 1, "shapes": [picture], "transparency": 1.2 })),
        ("pptx_set_fill", json!({ "document_id": d, "slide": 1, "shapes": [rect], "color": "#FF0000", "transparency": -0.1 })),
        ("pptx_set_line", json!({ "document_id": d, "slide": 1, "shapes": [rect], "transparency": 2 })),
    ] {
        refused(&mut s, tool, args);
    }
    let out = dir.join("saved.pptx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": out.to_string_lossy() }));
    let xml = part(&out, "ppt/slides/slide1.xml");
    assert!(xml.contains(r#"<a:alphaModFix amt="70000"/>"#), "the picture as Office writes it");
    assert!(xml.contains(r#"<a:alpha val="50000"/>"#) && xml.contains(r#"<a:alpha val="75000"/>"#), "the fill and the outline as Office writes them");
}

/// T10 on the sheet (new tools): xlsx_list_shapes reads the drawn shapes and pictures; xlsx_set_fill, xlsx_set_line and xlsx_set_picture_properties set them.
#[test]
fn xlsx_transparency_is_set_read_back_undone_and_saved() {
    let dir = sandbox("issue365_xlsx", &["xlsx-menu-states.xlsx", "xlsx-emf-picture.xlsx"]);
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let d = open(&mut s, &dir, "xlsx-menu-states.xlsx");
    let sheet = call(&mut s, "xlsx_list_sheets", json!({ "document_id": d }))["sheets"][0]["name"].clone();
    let list = |s: &mut Service, d: &str, sheet: &Value| call(s, "xlsx_list_shapes", json!({ "document_id": d, "sheet": sheet }))["shapes"].as_array().unwrap().clone();
    let shapes = list(&mut s, &d, &sheet);
    let boxes: Vec<Value> = shapes.iter().filter(|v| v["kind"] == "shape").map(|v| v["shape_id"].clone()).collect();
    assert_eq!(boxes.len(), 2, "{shapes:?}");
    assert_eq!(shapes.iter().find(|v| v["shape_id"] == boxes[0]).unwrap()["fill_transparency"], json!(0.0));
    call(&mut s, "xlsx_set_fill", json!({ "document_id": d, "sheet": sheet, "shapes": boxes, "transparency": 0.5 }));
    call(&mut s, "xlsx_set_line", json!({ "document_id": d, "sheet": sheet, "shapes": [boxes[0]], "color": "#00B050", "transparency": 0.25 }));
    let shapes = list(&mut s, &d, &sheet);
    let first = shapes.iter().find(|v| v["shape_id"] == boxes[0]).unwrap();
    let second = shapes.iter().find(|v| v["shape_id"] == boxes[1]).unwrap();
    assert_eq!((first["fill_transparency"].clone(), first["line_transparency"].clone(), second["fill_transparency"].clone()), (json!(0.5), json!(0.25), json!(0.5)), "{shapes:?}");
    assert_eq!(second["line_transparency"], Value::Null, "no outline, none");
    // A colour alone keeps the transparency.
    call(&mut s, "xlsx_set_fill", json!({ "document_id": d, "sheet": sheet, "shapes": [boxes[1]], "color": "#FFC000" }));
    assert_eq!(list(&mut s, &d, &sheet).iter().find(|v| v["shape_id"] == boxes[1]).unwrap()["fill_transparency"], json!(0.5));
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    let shapes = list(&mut s, &d, &sheet);
    assert_eq!(shapes.iter().find(|v| v["shape_id"] == boxes[0]).unwrap()["line_transparency"], Value::Null, "Undo takes the outline back");
    assert_eq!(shapes.iter().find(|v| v["shape_id"] == boxes[1]).unwrap()["fill_transparency"], json!(0.5), "and one step each");
    for (tool, args) in [
        ("xlsx_set_fill", json!({ "document_id": d, "sheet": sheet, "shapes": boxes, "transparency": 1.5 })),
        ("xlsx_set_line", json!({ "document_id": d, "sheet": sheet, "shapes": boxes, "transparency": -1 })),
    ] {
        refused(&mut s, tool, args);
    }
    let out = dir.join("saved.xlsx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": out.to_string_lossy() }));
    let xml = part(&out, "xl/drawings/drawing1.xml");
    assert_eq!(xml.matches(r#"<a:alpha val="50000"/>"#).count(), 2, "both fills as Office writes them: {xml}");

    let p = open(&mut s, &dir, "xlsx-emf-picture.xlsx");
    let sheet = call(&mut s, "xlsx_list_sheets", json!({ "document_id": p }))["sheets"][0]["name"].clone();
    let picture = list(&mut s, &p, &sheet).into_iter().find(|v| v["kind"] == "picture").expect("a picture")["shape_id"].clone();
    call(&mut s, "xlsx_set_picture_properties", json!({ "document_id": p, "sheet": sheet, "shapes": [picture], "transparency": 0.3 }));
    assert_eq!(list(&mut s, &p, &sheet).into_iter().find(|v| v["shape_id"] == picture).unwrap()["picture_transparency"], json!(0.3));
    refused(&mut s, "xlsx_set_picture_properties", json!({ "document_id": p, "sheet": sheet, "shapes": [picture], "transparency": 1.01 }));
}
