// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0194 (design `tasks/doc/test-design/K0194.md`; the numbers are that document's): the tools the AI Assistant and the MCP server share, as the service runs them.
//! - B1 to B5: the tools that were missing (pptx hyperlinks: put, take away, list; docx hyperlinks: list; xlsx: insert a shape), each one undo step, kept in the saved file.
//! - C1 to C4: the two tools that find tools (`app_list_tool_categories`, `app_list_category_tools`): about ten categories, every tool of the catalog in exactly one, each with what a client needs to call it.
//!
//! The names and arguments these tests use are the design's (section 3: 試験が前提にする名前); a change of a name is the commander's to agree and changes the tests with it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service, catalog};
use serde_json::{Value, json};

fn editing(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)
}

/// A folder of its own under `target/` with `files` from `test/editing`.
fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(editing(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn open(s: &mut Service, path: &Path) -> String {
    let r = s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap_or_else(|e| panic!("open {path:?}: {e:?}"));
    r["document_id"].as_str().unwrap().to_string()
}

fn call(s: &mut Service, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

/// Save a copy and open it again: what the file keeps.
fn reopened(s: &mut Service, dir: &Path, id: &str, name: &str) -> String {
    let path = dir.join(name);
    call(s, "app_save_document", json!({ "document_id": id, "path": path.to_string_lossy() }));
    open(s, &path)
}

const URL: &str = "https://example.com/k0194";

/// B0: the new tools are in the catalog (the four that were missing; the PDF's text; the folder's two, renamed from the AI's own `folder_list` and `folder_read`) (so the MCP server and the AI Assistant have them).
#[test]
fn k0194_b0_the_missing_tools_are_in_the_catalog() {
    let names: Vec<&str> = catalog().iter().map(|t| t.name).collect();
    for want in ["pptx_set_hyperlink", "pptx_list_hyperlinks", "docx_list_hyperlinks", "xlsx_insert_shape", "app_get_pdf_text", "app_list_folder_files", "app_get_folder_file"] {
        assert!(names.contains(&want), "{want} is in the catalog");
    }
}

/// B1, B2, B5: a pptx shape gets a link (`pptx_set_hyperlink` with `url`), `pptx_list_hyperlinks` lists it (slide, shape, url), the saved file keeps it, one undo takes it away, and `url: null` takes
/// it away.
#[test]
fn k0194_b1_b2_b5_pptx_links_are_put_listed_kept_and_taken_away() {
    let dir = sandbox("k0194_pptx_links", &["pptx-plan.pptx"]);
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let d = open(&mut s, &dir.join("pptx-plan.pptx"));
    let made = call(&mut s, "pptx_insert_shape", json!({ "document_id": d, "slide": 1, "kind": "text_box", "frame": { "x": 50, "y": 50, "width": 200, "height": 40 }, "text": "リンクの文字" }));
    let shape = made["shape"].as_u64().or(made["shape_id"].as_u64()).unwrap_or_else(|| panic!("setup: the shape's id: {made}"));
    let before = call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": d })).to_string();
    assert!(!before.contains(URL));
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "url": URL }));
    let listed = call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": d }));
    let text = listed.to_string();
    assert!(text.contains(URL) && text.contains(&shape.to_string()), "the link is listed with its shape: {listed}");
    // Kept in the file.
    let again = reopened(&mut s, &dir, &d, "pptx-plan-linked.pptx");
    assert!(call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": again })).to_string().contains(URL), "the saved file keeps the link");
    // One undo step.
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    assert!(!call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": d })).to_string().contains(URL), "one undo takes the link away");
    call(&mut s, "app_redo_document", json!({ "document_id": d }));
    // Taken away.
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "url": null }));
    assert!(!call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": d })).to_string().contains(URL), "url null takes it away");
}

/// B3: `docx_list_hyperlinks` lists the links of the document (the text and the url), the one `docx_set_hyperlink` put and none after it is taken off.
#[test]
fn k0194_b3_docx_links_are_listed() {
    let dir = sandbox("k0194_docx_links", &["docx-report.docx"]);
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let d = open(&mut s, &dir.join("docx-report.docx"));
    call(&mut s, "docx_insert_text", json!({ "document_id": d, "at": { "paragraph": 0, "offset": 0 }, "text": "LINKWORD " }));
    let range = json!({ "from": { "paragraph": 0, "offset": 0 }, "to": { "paragraph": 0, "offset": 8 } });
    call(&mut s, "docx_set_hyperlink", json!({ "document_id": d, "range": range, "url": URL }));
    let listed = call(&mut s, "docx_list_hyperlinks", json!({ "document_id": d })).to_string();
    assert!(listed.contains(URL) && listed.contains("LINKWORD"), "the link with its text: {listed}");
    let again = reopened(&mut s, &dir, &d, "docx-report-linked.docx");
    assert!(call(&mut s, "docx_list_hyperlinks", json!({ "document_id": again })).to_string().contains(URL), "and in the saved file");
    call(&mut s, "docx_set_hyperlink", json!({ "document_id": d, "range": range, "url": null, "bookmark": null }));
    assert!(!call(&mut s, "docx_list_hyperlinks", json!({ "document_id": d })).to_string().contains(URL), "none after it is taken off");
}

/// B4, B5: `xlsx_insert_shape` puts a shape on a sheet (the kinds `pptx_insert_shape` takes, a frame in points, text); `xlsx_list_shapes` has one more, with its text; the saved file keeps it; one undo
/// takes it away.
#[test]
fn k0194_b4_b5_xlsx_insert_shape() {
    let dir = sandbox("k0194_xlsx_shape", &["xlsx-sales.xlsx"]);
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let d = open(&mut s, &dir.join("xlsx-sales.xlsx"));
    let count = |s: &mut Service, d: &str| -> (usize, String) {
        let v = call(s, "xlsx_list_shapes", json!({ "document_id": d, "sheet": "月次売上" }));
        let n = v["shapes"].as_array().map_or(0, Vec::len);
        (n, v.to_string())
    };
    let (before, _) = count(&mut s, &d);
    for kind in ["rect", "ellipse", "rightArrow", "text_box"] {
        call(&mut s, "xlsx_insert_shape", json!({ "document_id": d, "sheet": "月次売上", "kind": kind, "frame": { "x": 300, "y": 40, "width": 120, "height": 60 }, "text": format!("図形 {kind}") }));
    }
    let (after, listed) = count(&mut s, &d);
    assert_eq!(after, before + 4, "four shapes more: {listed}");
    assert!(listed.contains("図形 rect") && listed.contains("図形 text_box"), "with their text: {listed}");
    let again = reopened(&mut s, &dir, &d, "xlsx-sales-shapes.xlsx");
    assert_eq!(count(&mut s, &again).0, before + 4, "the saved file keeps them");
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    assert_eq!(count(&mut s, &d).0, before + 3, "one undo takes one shape away");
}

/// C1, C2: `app_list_tool_categories` gives about ten categories (8 to 12), each with an id, a title and a description; `app_list_category_tools` gives a category's tools with the name, the description
/// and the arguments' schema as the catalog has them; every tool of the catalog is in exactly one category.
#[test]
fn k0194_c1_c2_about_ten_categories_hold_every_tool_once() {
    let dir = sandbox("k0194_categories", &[]);
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let cats = call(&mut s, "app_list_tool_categories", json!({}));
    let list = cats["categories"].as_array().unwrap_or_else(|| panic!("categories: {cats}"));
    assert!((8..=12).contains(&list.len()), "about ten categories: {}", list.len());
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for c in list {
        let id = c["id"].as_str().unwrap_or_else(|| panic!("an id: {c}")).to_string();
        assert!(c["title"].as_str().is_some_and(|t| !t.is_empty()) && c["description"].as_str().is_some_and(|t| !t.is_empty()), "a title and a description: {c}");
        let tools = call(&mut s, "app_list_category_tools", json!({ "category": id }));
        let tools = tools["tools"].as_array().unwrap_or_else(|| panic!("the tools of {id}: {tools}")).clone();
        assert!(!tools.is_empty(), "{id} has tools");
        for t in tools {
            let name = t["name"].as_str().unwrap().to_string();
            let tool = catalog().iter().find(|c| c.name == name).unwrap_or_else(|| panic!("{name} is a tool of the catalog"));
            assert_eq!(t["description"].as_str(), Some(tool.description), "{name}: the catalog's description");
            let schema = t.get("inputSchema").or_else(|| t.get("parameters")).unwrap_or_else(|| panic!("{name}: its schema"));
            assert_eq!(schema["type"], "object", "{name}: a schema of an object");
            if let Some(other) = seen.insert(name.clone(), id.clone()) {
                panic!("{name} is in two categories: {other} and {id}");
            }
        }
    }
    let finders = ["app_list_tool_categories", "app_list_category_tools"];
    let missing: Vec<&str> = catalog().iter().map(|t| t.name).filter(|n| !seen.contains_key(*n) && !finders.contains(n)).collect();
    assert!(missing.is_empty(), "every tool is in a category; not: {missing:?}");
    // A category that is not there: an error that says so, not an empty list.
    assert!(s.call("app_list_category_tools", &json!({ "category": "no-such-category" })).is_err(), "an unknown category is an error");
}

/// C3: with `--read-only` (`Service::new(.., true, ..)`) the categories list only the reading tools.
#[test]
fn k0194_c3_read_only_lists_only_the_reading_tools() {
    let dir = sandbox("k0194_categories_ro", &[]);
    let mut s = Service::new(std::slice::from_ref(&dir), true, Limits::default());
    let cats = call(&mut s, "app_list_tool_categories", json!({}));
    for c in cats["categories"].as_array().cloned().unwrap_or_default() {
        let tools = call(&mut s, "app_list_category_tools", json!({ "category": c["id"] }));
        for t in tools["tools"].as_array().cloned().unwrap_or_default() {
            let name = t["name"].as_str().unwrap();
            let tool = catalog().iter().find(|c| c.name == name).unwrap();
            assert_eq!(tool.access, ibis_doc_service::Access::Read, "read-only: {name} changes nothing");
        }
    }
}
