// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0413 (design `tasks/doc/test-design/K0413.md`): the objects inserted while changes are recorded are recorded as inserted, as Word does.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

struct Doc {
    service: Service,
    id: String,
    dir: PathBuf,
}

/// The four objects of a run: (name, tool, its arguments, what the run has in the file).
fn objects(dir: &Path) -> Vec<(&'static str, &'static str, Value, &'static str)> {
    vec![
        (
            "picture",
            "docx_insert_picture",
            json!({ "path": dir.join("picture.png").to_string_lossy() }),
            "<pic:pic",
        ),
        (
            "shape",
            "docx_insert_shape",
            json!({ "kind": "rectangle", "width": 50, "height": 50 }),
            "<wps:wsp",
        ),
        (
            "text box",
            "docx_insert_text_box",
            json!({ "width": 80, "height": 40, "text": "boxed" }),
            "<wps:wsp",
        ),
        (
            "chart",
            "docx_insert_chart",
            json!({ "kind": "column", "data": [["", "S"], ["a", 1], ["b", 2]] }),
            "<c:chart",
        ),
    ]
}

impl Doc {
    fn new(test: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["base.docx", "picture.png"] {
            std::fs::copy(root.join("test/fixtures/k0413").join(f), dir.join(f)).unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        let service = Service::new(std::slice::from_ref(&dir), false, Limits::default());
        let mut doc = Self {
            service,
            id: String::new(),
            dir,
        };
        doc.open("base.docx");
        doc
    }

    /// Opens `name` in place of the document before it (no more than 8 may be open).
    fn open(&mut self, name: &str) {
        if !self.id.is_empty() {
            self.call("app_close_document", json!({ "discard": true }));
        }
        let path = self.dir.join(name);
        self.id = self
            .service
            .call(
                "app_open_document",
                &json!({ "path": path.to_string_lossy() }),
            )
            .unwrap()["document_id"]
            .as_str()
            .unwrap()
            .to_string();
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = json!(self.id);
        self.service
            .call(tool, &args)
            .unwrap_or_else(|e| panic!("{tool} {args}: {e:?}"))
    }

    fn track(&mut self, value: bool) {
        self.call("docx_set_track_changes", json!({ "value": value }));
    }

    fn insert(&mut self, tool: &str, args: &Value, offset: usize) {
        let mut args = args.clone();
        args["at"] = json!({ "paragraph": 0, "offset": offset });
        self.call(tool, args);
    }

    /// Save a copy, go on with it, and give its body.
    fn saved(&mut self, name: &str) -> String {
        let path = self.dir.join(name);
        self.call(
            "app_save_document",
            json!({ "path": path.to_string_lossy() }),
        );
        self.open(name);
        ibis_formats::test_files::part_text(&std::fs::read(path).unwrap(), "word/document.xml")
            .unwrap()
    }

    /// The kinds of the recorded changes, in order.
    fn kinds(&mut self) -> Vec<String> {
        self.call("docx_list_revisions", json!({}))["revisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["kind"].as_str().unwrap().to_string())
            .collect()
    }
}

/// Whether `what` stands inside a `w:ins` that holds runs.
fn inside_ins(xml: &str, what: &str) -> bool {
    let at = xml
        .find(what)
        .unwrap_or_else(|| panic!("no {what} in {xml}"));
    let before = &xml[..at];
    before.rfind("<w:ins ").is_some_and(|open| {
        before.rfind("</w:ins>").is_none_or(|close| close < open)
            && !before[open..].split('>').next().unwrap().ends_with('/')
    })
}

/// T01: a picture, a shape, a text box and a chart are one insertion each, in the list and in the file.
#[test]
#[ignore = "K0413: nothing is recorded"]
fn k0413_t01_an_inserted_object_is_recorded() {
    let mut wrong = Vec::new();
    let mut doc = Doc::new("k0413_t01");
    for (name, tool, args, tag) in objects(&doc.dir.clone()) {
        doc.open("base.docx");
        doc.track(true);
        doc.insert(tool, &args, 7);
        let now = doc.kinds();
        let xml = doc.saved(&format!("{name}.docx"));
        let again = doc.kinds();
        if now != ["insert"] || again != ["insert"] || !inside_ins(&xml, tag) {
            wrong.push(format!(
                "{name}: {now:?}, reopened {again:?}, in w:ins: {}",
                inside_ins(&xml, tag)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T02: accepting keeps the object and takes the mark away; rejecting takes the object away and leaves the text as it was. At once and from the saved file.
#[test]
#[ignore = "K0413: nothing is recorded"]
fn k0413_t02_accept_and_reject() {
    let mut wrong = Vec::new();
    let mut doc = Doc::new("k0413_t02");
    for (name, tool, args, tag) in objects(&doc.dir.clone()) {
        for reopen in [false, true] {
            for accept in [true, false] {
                doc.open("base.docx");
                doc.track(true);
                doc.insert(tool, &args, 7);
                if reopen {
                    doc.saved(&format!("{name}-{accept}-before.docx"));
                }
                doc.call("docx_apply_revisions", json!({ "accept": accept }));
                let left = doc.kinds();
                let xml = doc.saved(&format!("{name}-{accept}-{reopen}.docx"));
                let there = xml.contains(tag);
                if there != accept || !left.is_empty() || xml.contains("<w:ins ") {
                    wrong.push(format!(
                        "{name}, accept {accept}, reopened {reopen}: there {there}, left {left:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T03: a table inserted while recording: every row is an inserted row and the paragraphs of its cells are inserted ones; rejecting leaves no table and the text, accepting keeps it without marks.
#[test]
#[ignore = "K0413: nothing is recorded"]
fn k0413_t03_an_inserted_table() {
    let mut doc = Doc::new("k0413_t03");
    for accept in [true, false] {
        doc.open("base.docx");
        doc.track(true);
        doc.insert(
            "docx_insert_table",
            &json!({ "rows": 2, "columns": 2, "cells": [["a", "b"], ["c", "d"]] }),
            12,
        );
        assert_eq!(
            doc.kinds().iter().filter(|k| *k == "insert_row").count(),
            2,
            "two rows inserted"
        );
        let xml = doc.saved(&format!("table-{accept}.docx"));
        let rows: Vec<&str> = xml
            .split("<w:tr>")
            .flat_map(|s| s.split("<w:tr "))
            .skip(1)
            .collect();
        assert_eq!(rows.len(), 2);
        for row in rows {
            let properties =
                &row[row.find("<w:trPr>").expect("w:trPr")..row.find("</w:trPr>").expect("w:trPr")];
            assert!(properties.contains("<w:ins "), "the row is marked: {row}");
        }
        doc.call("docx_apply_revisions", json!({ "accept": accept }));
        let xml = doc.saved(&format!("table-{accept}-done.docx"));
        assert_eq!(xml.contains("<w:tbl>"), accept, "accept {accept}");
        assert!(
            !xml.contains("<w:ins ") && doc.kinds().is_empty(),
            "no mark is left"
        );
        assert!(xml.contains("Before after") && xml.contains("last"));
    }
}

/// T04: an object the recording person inserted and deletes again goes at once, without a mark. One undo of the insertion leaves no mark either.
#[test]
#[ignore = "K0413: a deleted object that is not marked inserted stays as a deletion"]
fn k0413_t04_inserted_and_deleted_again() {
    let mut wrong = Vec::new();
    let mut doc = Doc::new("k0413_t04");
    for (name, tool, args, tag) in objects(&doc.dir.clone()) {
        for undo in [false, true] {
            doc.open("base.docx");
            doc.track(true);
            doc.insert(tool, &args, 7);
            if undo {
                doc.call("app_undo_document", json!({}));
            } else {
                doc.call("docx_delete_text", json!({ "range": { "from": { "paragraph": 0, "offset": 7 }, "to": { "paragraph": 0, "offset": 8 } } }));
            }
            let left = doc.kinds();
            if !left.is_empty() || doc.saved(&format!("{name}-{undo}.docx")).contains(tag) {
                wrong.push(format!("{name}, undo {undo}: {left:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T05: text and an object inserted side by side are one insertion, as Word makes of them.
#[test]
#[ignore = "K0413: only the text is recorded"]
fn k0413_t05_text_and_objects_side_by_side() {
    let mut doc = Doc::new("k0413_t05");
    let picture = objects(&doc.dir.clone()).remove(0);
    doc.track(true);
    doc.insert("docx_insert_text", &json!({ "text": "xy" }), 7);
    doc.insert(picture.1, &picture.2, 8);
    let xml = doc.saved("side.docx");
    assert!(inside_ins(&xml, "<pic:pic"));
    doc.call("docx_apply_revisions", json!({ "accept": false }));
    let xml = doc.saved("side-rejected.docx");
    assert!(
        !xml.contains("<pic:pic") && !xml.contains("<w:ins ") && !xml.contains("xy"),
        "nothing of it is left"
    );
}

/// T06: what changes without a mark in Word stays so: the size, the fill and the wrap of an object that was there. And with the recording off, an insertion has no mark.
#[test]
fn k0413_t06_what_is_not_recorded() {
    let mut doc = Doc::new("k0413_t06");
    for (name, tool, args, _) in objects(&doc.dir.clone()) {
        doc.open("base.docx");
        doc.insert(tool, &args, 7);
        doc.track(true);
        let at = json!({ "paragraph": 0, "offset": 7 });
        match name {
            "shape" | "text box" => {
                doc.call(
                    "docx_set_shape_properties",
                    json!({ "at": at, "width": 90, "fill": "#FF0000" }),
                );
            }
            "picture" => {
                doc.call(
                    "docx_set_picture_wrap",
                    json!({ "at": at, "wrap": "square" }),
                );
            }
            _ => {}
        }
        assert!(doc.kinds().is_empty(), "{name}");
        assert!(
            !doc.saved(&format!("{name}.docx")).contains("<w:ins "),
            "{name}"
        );
    }
}
