// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0157 and K0158 (design `tasks/doc/test-design/K0157-K0158-mcp-table-tools.md`; the numbers are that document's): the tools of a table's rows, columns, borders and fill and of
//! links, for a document and a slide alike, as the service runs them (the MCP server and the AI Assistant share them).
//!
//! The slide's tables are compared with what PowerPoint itself made (O3: `scripts/corpus/k0158_powerpoint_table_rows_win.ps1` wrote `test/editing/k0158-powerpoint-rows-base.pptx`, the
//! tables each case starts from, and `k0158-powerpoint-rows.pptx`, a slide for each case after PowerPoint's `Rows.Add`, `Rows(i).Delete`, `Columns.Add` or `Columns(i).Delete`).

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

fn service(dir: &Path) -> Service {
    Service::new(std::slice::from_ref(&dir.to_path_buf()), false, Limits::default())
}

fn open(s: &mut Service, path: &Path) -> String {
    let r = s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap_or_else(|e| panic!("open {path:?}: {e:?}"));
    r["document_id"].as_str().unwrap().to_string()
}

fn call(s: &mut Service, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn error(s: &mut Service, name: &str, args: Value) -> (String, String) {
    let e = s.call(name, &args).expect_err(&format!("{name} {args} is refused"));
    (e.code.to_string(), e.message.clone())
}

/// The shape_id of the (first) table on slide `slide`.
fn table_on(s: &mut Service, d: &str, slide: usize) -> u64 {
    let got = call(s, "pptx_get_slide", json!({ "document_id": d, "slide": slide }));
    got["shapes"].as_array().unwrap().iter().find(|x| x["kind"] == "table").unwrap_or_else(|| panic!("a table on slide {slide}: {got}"))["shape_id"].as_u64().unwrap()
}

fn frame(s: &mut Service, d: &str, slide: usize, shape: u64) -> (f64, f64) {
    let got = call(s, "pptx_get_slide", json!({ "document_id": d, "slide": slide }));
    let x = got["shapes"].as_array().unwrap().iter().find(|x| x["shape_id"] == shape).unwrap().clone();
    (x["width"].as_f64().unwrap(), x["height"].as_f64().unwrap())
}

/// A slide's table as what PowerPoint's own result is compared on: its column widths and row heights (points, to 0.01), and each cell's text, span and whether it is
/// covered, and the fill of a cell that is not covered (a covered cell is not drawn).
fn pptx_table(s: &mut Service, d: &str, slide: usize, shape: u64) -> Value {
    let t = call(s, "pptx_get_table", json!({ "document_id": d, "slide": slide, "shape": shape }));
    let round = |v: &Value| json!((v.as_f64().unwrap() * 100.0).round() / 100.0);
    let rows: Vec<Value> = t["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let cells: Vec<Value> = r["cells"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| {
                    let merged = c["merged"].as_bool().unwrap();
                    json!({ "text": c["text"], "column_span": c["column_span"], "row_span": c["row_span"], "merged": merged, "fill": if merged { Value::Null } else { c["fill"].clone() } })
                })
                .collect();
            json!({ "height": round(&r["height"]), "cells": cells })
        })
        .collect();
    json!({ "columns": t["columns"].as_array().unwrap().iter().map(round).collect::<Vec<_>>(), "rows": rows })
}

/// The texts of a slide's table, row by row.
fn pptx_texts(s: &mut Service, d: &str, slide: usize, shape: u64) -> Vec<Vec<String>> {
    let t = call(s, "pptx_get_table", json!({ "document_id": d, "slide": slide, "shape": shape }));
    t["rows"].as_array().unwrap().iter().map(|r| r["cells"].as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap().to_string()).collect()).collect()
}

/// The texts of a document's table, row by row.
fn docx_texts(s: &mut Service, d: &str, table: usize) -> Vec<Vec<String>> {
    let t = call(s, "docx_get_table", json!({ "document_id": d, "table": table }));
    t["rows"].as_array().unwrap_or_else(|| panic!("rows: {t}")).iter().map(|r| r.as_array().unwrap().iter().map(|c| c.as_str().unwrap_or_default().to_string()).collect()).collect()
}

/// The cases of O3 (`test/editing/k0158-powerpoint-rows.log`, which PowerPoint's script wrote): name, PowerPoint's slide, the base slide (1 plain, 2 merged across, 3 merged down, 4
/// columns of 50, 100 and 150 pt), the tool and its arguments (`at`, `position` from `Rows.Add(BeforeRow)`: before BeforeRow; with no argument: after the last).
fn o3_cases() -> Vec<(String, usize, usize, &'static str, Value)> {
    let log = std::fs::read_to_string(editing("k0158-powerpoint-rows.log")).unwrap();
    let mut cases = Vec::new();
    for line in log.lines().map(|l| l.trim_start_matches('\u{feff}')).filter(|l| !l.is_empty() && !l.starts_with("d-")) {
        let fields: Vec<&str> = line.split('\t').collect();
        let name = fields[0];
        assert_eq!(fields[2], "ok", "{line}");
        let slide: usize = fields[1].trim_start_matches("slide ").parse().unwrap();
        let base = match &name[..1] {
            "a" => 1,
            "b" => 2,
            "c" => 3,
            _ => 4,
        };
        let (tool, args) = if let Some(k) = name.split("-add-before-").nth(1) {
            let at = k.parse::<usize>().unwrap() - 1;
            let tool = if name.contains("-row-") { "insert_table_rows" } else { "insert_table_columns" };
            (tool, json!({ "at": at, "position": "before" }))
        } else if name.ends_with("-add-end") {
            let tool = if name.contains("-row-") { "insert_table_rows" } else { "insert_table_columns" };
            (tool, json!({ "at": 2, "position": "after" }))
        } else {
            let k: usize = name.rsplit('-').next().unwrap().parse().unwrap();
            let tool = if name.contains("-row-") { "delete_table_rows" } else { "delete_table_columns" };
            (tool, json!({ "at": k - 1 }))
        };
        cases.push((name.to_string(), slide, base, tool, args));
    }
    cases
}

fn with(mut args: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        args[k] = v.clone();
    }
    args
}

/// T1: the five tools of a slide's table are in the catalog (so the MCP server and the AI Assistant have them), as tools that edit, named by commandNamingRule.
#[test]
fn k0158_t1_catalog_has_the_tools() {
    for name in ["pptx_insert_table_rows", "pptx_delete_table_rows", "pptx_insert_table_columns", "pptx_delete_table_columns", "pptx_delete_table"] {
        let tool = catalog().iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{name} is in the catalog"));
        assert_eq!(tool.access, ibis_doc_service::Access::Edit, "{name}");
        assert!(name.len() <= 64 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{name}");
    }
}

/// T30: no tool is defined outside the catalog (`crates/ibis-doc-service/src`): the code of the other crates (not their tests: a `tests` folder, or what follows
/// `#[cfg(test)]` in a file) gives no tool a name with a description or a schema (`"name": "docx_…"`, `name: "app_…"` next to `description` or a schema), so the AI
/// Assistant and the MCP server take every tool, and its schema, from `catalog()`. Code that only asks which tool was called (`name == "app_save_document"`) is not a definition.
#[test]
fn k0158_t30_one_catalog() {
    let tool_like = |q: &str| {
        ["app_", "docx_", "xlsx_", "pptx_"].iter().any(|p| q.starts_with(p)) && q.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    let defines = |line: &str| ["\"name\"", "name:", "\"description\"", "description:", "schema", "\"parameters\""].iter().any(|k| line.contains(k));
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut found = Vec::new();
    let mut stack = vec![crates.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !(name == "tests" || name == "target" || name.starts_with('.') || path == crates.join("ibis-doc-service")) {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for (i, line) in code.lines().enumerate() {
                if line.trim_start().starts_with("//") || !defines(line) {
                    continue;
                }
                // Every text between two quotes (also the text between two strings, which is never a name).
                let quotes: Vec<usize> = line.match_indices('"').map(|(at, _)| at).collect();
                if quotes.windows(2).any(|pair| tool_like(&line[pair[0] + 1..pair[1]])) {
                    found.push(format!("{}:{}: {}", path.strip_prefix(&crates).unwrap().display(), i + 1, line.trim()));
                }
            }
        }
    }
    assert!(found.is_empty(), "tools defined outside the catalog:
{}", found.join("
"));
}

/// T2: a document's and a slide's twin tools take the same arguments (names, types, enums, defaults, which are required, how they are described) but for how the table is named
/// (`table`; `slide` and `shape`).
#[test]
fn k0158_t2_same_arguments() {
    let schema = |name: &str| {
        let tool = catalog().iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{name}"));
        let mut s = (tool.schema)();
        for naming in ["document_id", "table", "slide", "shape", "expected_revision"] {
            s["properties"].as_object_mut().unwrap().remove(naming);
        }
        let required: Vec<Value> = s["required"].as_array().unwrap().iter().filter(|r| !["document_id", "table", "slide", "shape"].contains(&r.as_str().unwrap())).cloned().collect();
        s["required"] = json!(required);
        s
    };
    for verb in ["insert_table_rows", "delete_table_rows", "insert_table_columns", "delete_table_columns", "delete_table"] {
        assert_eq!(schema(&format!("docx_{verb}")), schema(&format!("pptx_{verb}")), "{verb}");
    }
}

/// T3: the same mistakes are refused with the same codes, and deleting every row or column points to the screen's own `delete_table`.
#[test]
fn k0158_t3_same_errors() {
    let dir = sandbox("k0158_t3", &["autospace-letters.docx", "pptx-plan.pptx"]);
    let mut s = service(&dir);
    let w = open(&mut s, &dir.join("autospace-letters.docx"));
    call(&mut s, "docx_insert_table", json!({ "document_id": w, "at": { "paragraph": 0, "offset": 0 }, "rows": 3, "columns": 3 }));
    let p = open(&mut s, &dir.join("pptx-plan.pptx"));
    let shape = call(&mut s, "pptx_insert_table", json!({ "document_id": p, "slide": 1, "rows": 3, "columns": 3 }))["shape"].as_u64().unwrap();
    let docx = json!({ "document_id": w, "table": 0 });
    let pptx = json!({ "document_id": p, "slide": 1, "shape": shape });
    for (verb, args, code) in [
        ("insert_table_rows", json!({ "at": 3 }), "out_of_range"),
        ("insert_table_columns", json!({ "at": 3, "position": "before" }), "out_of_range"),
        ("insert_table_rows", json!({ "at": 0, "position": "above" }), "invalid_argument"),
        ("insert_table_rows", json!({ "at": 0, "count": 0 }), "invalid_argument"),
        ("insert_table_rows", json!({ "at": -1 }), "invalid_argument"),
        ("insert_table_rows", json!({ "at": "1" }), "invalid_argument"),
        ("delete_table_rows", json!({ "at": 2, "count": 2 }), "out_of_range"),
        ("delete_table_columns", json!({ "at": 3 }), "out_of_range"),
        ("delete_table_rows", json!({ "at": 0, "count": 3 }), "invalid_argument"),
        ("delete_table_columns", json!({ "at": 0, "count": 3 }), "invalid_argument"),
    ] {
        let a = error(&mut s, &format!("docx_{verb}"), with(docx.clone(), args.clone()));
        let b = error(&mut s, &format!("pptx_{verb}"), with(pptx.clone(), args.clone()));
        assert_eq!((a.0.as_str(), b.0.as_str()), (code, code), "{verb} {args}: {a:?} {b:?}");
        assert_eq!(a.1.replace("docx_", "pptx_"), b.1, "{verb} {args}: the same message");
        if a.1.contains("delete_table") {
            assert!(a.1.contains("docx_delete_table") && b.1.contains("pptx_delete_table"), "{a:?} {b:?}");
        }
    }
    assert_eq!(error(&mut s, "pptx_insert_table_rows", json!({ "document_id": p, "slide": 1, "shape": 999_999, "at": 0 })).0, "no_such_shape");
}

/// T17, T18, T19 (O3): every case PowerPoint did, done by the tool to the same table, gives PowerPoint's table: the texts, merges, fills, row heights and column widths (a new
/// column narrows the others in proportion; the table keeps its width).
#[test]
fn k0158_t17_t18_t19_pptx_rows_and_columns_as_powerpoint() {
    let dir = sandbox("k0158_o3", &["k0158-powerpoint-rows-base.pptx", "k0158-powerpoint-rows.pptx"]);
    let mut s = service(&dir);
    let office = open(&mut s, &dir.join("k0158-powerpoint-rows.pptx"));
    let cases = o3_cases();
    assert_eq!(cases.len(), 23, "every case of O3");
    let mut failed = Vec::new();
    for (name, slide, base, tool, args) in cases {
        let d = open(&mut s, &dir.join("k0158-powerpoint-rows-base.pptx"));
        let shape = table_on(&mut s, &d, base);
        let before = pptx_table(&mut s, &d, base, shape);
        call(&mut s, &format!("pptx_{tool}"), with(json!({ "document_id": d, "slide": base, "shape": shape }), args.clone()));
        let ours = pptx_table(&mut s, &d, base, shape);
        let theirs_shape = table_on(&mut s, &office, slide);
        let theirs = pptx_table(&mut s, &office, slide, theirs_shape);
        if ours != theirs {
            failed.push(format!("{name} ({tool} {args}):\n  ours   {ours}\n  theirs {theirs}"));
        }
        // T24: one undo gives the table back; a redo, the change.
        call(&mut s, "app_undo_document", json!({ "document_id": d }));
        assert_eq!(pptx_table(&mut s, &d, base, shape), before, "{name}: one undo");
        call(&mut s, "app_redo_document", json!({ "document_id": d }));
        assert_eq!(pptx_table(&mut s, &d, base, shape), ours, "{name}: redo");
        // T26: the saved file reads back the same.
        let path = dir.join(format!("{name}.pptx"));
        call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
        let again = open(&mut s, &path);
        let again_shape = table_on(&mut s, &again, base);
        assert_eq!(pptx_table(&mut s, &again, base, again_shape), ours, "{name}: saved and opened again");
        call(&mut s, "app_close_document", json!({ "document_id": again, "discard": true }));
        call(&mut s, "app_close_document", json!({ "document_id": d, "discard": true }));
    }
    assert!(failed.is_empty(), "not as PowerPoint:\n{}", failed.join("\n"));
}

/// T17: `count` rows at once and the frame: three rows below row 1 are like it and the table grows by three rows; deleting them takes it back; columns keep the width.
#[test]
fn k0158_t17_counts_and_the_frame() {
    let dir = sandbox("k0158_t17", &["k0158-powerpoint-rows-base.pptx"]);
    let mut s = service(&dir);
    let d = open(&mut s, &dir.join("k0158-powerpoint-rows-base.pptx"));
    let shape = table_on(&mut s, &d, 1);
    let (w, h) = frame(&mut s, &d, 1, shape);
    let fill = |s: &mut Service, row: usize| call(s, "pptx_get_table", json!({ "document_id": d, "slide": 1, "shape": shape }))["rows"][row]["cells"][0]["fill"].clone();
    let red = fill(&mut s, 1);
    call(&mut s, "pptx_insert_table_rows", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 1, "count": 3 }));
    assert_eq!(pptx_texts(&mut s, &d, 1, shape).iter().map(|r| r[0].clone()).collect::<Vec<_>>(), ["0,0", "1,0", "", "", "", "2,0"]);
    assert!((2..5).all(|r| fill(&mut s, r) == red), "the new rows are like row 1");
    let (w2, h2) = frame(&mut s, &d, 1, shape);
    assert!((w2 - w).abs() < 0.01 && (h2 - h - 90.0).abs() < 0.01, "the table grows by three rows of 30 pt: {w} x {h} to {w2} x {h2}");
    call(&mut s, "pptx_insert_table_rows", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 0, "count": 2, "position": "before" }));
    assert_eq!(pptx_texts(&mut s, &d, 1, shape).iter().map(|r| r[0].clone()).collect::<Vec<_>>(), ["", "", "0,0", "1,0", "", "", "", "2,0"]);
    call(&mut s, "pptx_delete_table_rows", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 0, "count": 2 }));
    call(&mut s, "pptx_delete_table_rows", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 2, "count": 3 }));
    assert_eq!(frame(&mut s, &d, 1, shape), (w, h), "back to the frame it had");
    call(&mut s, "pptx_insert_table_columns", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 1, "count": 2 }));
    assert_eq!(pptx_texts(&mut s, &d, 1, shape)[0], ["0,0", "0,1", "", "", "0,2"]);
    assert!((frame(&mut s, &d, 1, shape).0 - w).abs() < 0.01, "the table keeps its width");
    let columns = call(&mut s, "pptx_get_table", json!({ "document_id": d, "slide": 1, "shape": shape }))["columns"].clone();
    assert_eq!(columns, json!([60.0, 60.0, 60.0, 60.0, 60.0]), "five columns of 300 pt");
    call(&mut s, "pptx_delete_table_columns", json!({ "document_id": d, "slide": 1, "shape": shape, "at": 2, "count": 2 }));
    assert!((frame(&mut s, &d, 1, shape).0 - 180.0).abs() < 0.01, "the table narrows by the columns deleted");
}

/// T21: `pptx_delete_table` deletes the table and nothing else (the other shapes keep their shape_id); a shape that is not a table is refused.
#[test]
fn k0158_t21_pptx_delete_table() {
    let dir = sandbox("k0158_t21", &["pptx-plan.pptx"]);
    let mut s = service(&dir);
    let d = open(&mut s, &dir.join("pptx-plan.pptx"));
    let ids = |s: &mut Service| -> Vec<u64> { call(s, "pptx_get_slide", json!({ "document_id": d, "slide": 1 }))["shapes"].as_array().unwrap().iter().map(|x| x["shape_id"].as_u64().unwrap()).collect() };
    let first = call(&mut s, "pptx_insert_table", json!({ "document_id": d, "slide": 1, "rows": 2, "columns": 2 }))["shape"].as_u64().unwrap();
    let second = call(&mut s, "pptx_insert_table", json!({ "document_id": d, "slide": 1, "rows": 2, "columns": 2, "frame": { "x": 40, "y": 300, "width": 200, "height": 60 } }))["shape"].as_u64().unwrap();
    let before = ids(&mut s);
    call(&mut s, "pptx_delete_table", json!({ "document_id": d, "slide": 1, "shape": first }));
    let after = ids(&mut s);
    assert_eq!(after, before.iter().copied().filter(|&i| i != first).collect::<Vec<_>>(), "only the table goes");
    assert!(after.contains(&second));
    let other = *after.iter().find(|&&i| i != second).expect("a shape that is not a table");
    assert_eq!(error(&mut s, "pptx_delete_table", json!({ "document_id": d, "slide": 1, "shape": other })).0, "unsupported_operation");
    assert_eq!(ids(&mut s), after, "refused: nothing changes");
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    assert_eq!(ids(&mut s), before, "one undo brings the table back");
}

/// T27 for a document (O4): rows and columns inserted and deleted by the tools, saved for Word to open and to do the same to the document they started from
/// (scripts/corpus/k0157_k0158_office_pdf_win.ps1: Rows.Add(BeforeRow), Rows.Add(), Rows(i).Delete, and the same for the columns), and for the PDFs to be compared.
#[test]
fn k0158_t27_docx_rows_for_word() {
    // A document in Word 2013's mode (compatibilityMode 15): Word lays out an older document's table again when it opens it (autospace-letters.docx: 2832 twips
    // a column read as 2830), where Word's own Tables.Add on this page keeps the grid.
    let dir = sandbox("k0158_t27", &["autospace-sizes.docx"]);
    let mut s = service(&dir);
    let w = open(&mut s, &dir.join("autospace-sizes.docx"));
    call(&mut s, "docx_insert_table", json!({ "document_id": w, "at": { "paragraph": 0, "offset": 0 }, "rows": 3, "columns": 3, "cells": [["0,0", "0,1", "0,2"], ["1,0", "1,1", "1,2"], ["2,0", "2,1", "2,2"]] }));
    call(&mut s, "app_save_document", json!({ "document_id": w, "path": dir.join("w-base.docx").to_string_lossy() }));
    call(&mut s, "app_close_document", json!({ "document_id": w, "discard": true }));
    for (name, tool, args) in [
        ("w-row-add-before-2", "docx_insert_table_rows", json!({ "at": 1, "position": "before" })),
        ("w-row-add-end", "docx_insert_table_rows", json!({ "at": 2, "position": "after" })),
        ("w-row-delete-2", "docx_delete_table_rows", json!({ "at": 1 })),
        ("w-column-add-before-2", "docx_insert_table_columns", json!({ "at": 1, "position": "before" })),
        ("w-column-add-end", "docx_insert_table_columns", json!({ "at": 2, "position": "after" })),
        ("w-column-delete-2", "docx_delete_table_columns", json!({ "at": 1 })),
    ] {
        let w = open(&mut s, &dir.join("w-base.docx"));
        call(&mut s, tool, with(json!({ "document_id": w, "table": 0 }), args));
        call(&mut s, "app_save_document", json!({ "document_id": w, "path": dir.join(format!("{name}.docx")).to_string_lossy() }));
        call(&mut s, "app_close_document", json!({ "document_id": w, "discard": true }));
    }
}

/// T23: the same table (3 x 3, the same texts) in a document and on a slide, the same four calls: the same grid of texts.
#[test]
fn k0158_t23_same_result_both_formats() {
    let dir = sandbox("k0158_t23", &["autospace-letters.docx", "pptx-plan.pptx"]);
    let mut s = service(&dir);
    let cells = json!([["a", "b", "c"], ["d", "e", "f"], ["g", "h", "i"]]);
    let w = open(&mut s, &dir.join("autospace-letters.docx"));
    call(&mut s, "docx_insert_table", json!({ "document_id": w, "at": { "paragraph": 0, "offset": 0 }, "rows": 3, "columns": 3, "cells": cells }));
    let p = open(&mut s, &dir.join("pptx-plan.pptx"));
    let shape = call(&mut s, "pptx_insert_table", json!({ "document_id": p, "slide": 1, "rows": 3, "columns": 3, "cells": cells }))["shape"].as_u64().unwrap();
    assert_eq!(docx_texts(&mut s, &w, 0), pptx_texts(&mut s, &p, 1, shape), "the same table to start with");
    for (verb, args) in [
        ("insert_table_rows", json!({ "at": 1, "count": 2 })),
        ("insert_table_rows", json!({ "at": 0, "position": "before" })),
        ("delete_table_rows", json!({ "at": 3, "count": 2 })),
        ("insert_table_columns", json!({ "at": 0, "position": "before", "count": 2 })),
        ("insert_table_columns", json!({ "at": 4 })),
        ("delete_table_columns", json!({ "at": 1, "count": 2 })),
    ] {
        call(&mut s, &format!("docx_{verb}"), with(json!({ "document_id": w, "table": 0 }), args.clone()));
        call(&mut s, &format!("pptx_{verb}"), with(json!({ "document_id": p, "slide": 1, "shape": shape }), args.clone()));
        assert_eq!(docx_texts(&mut s, &w, 0), pptx_texts(&mut s, &p, 1, shape), "after {verb} {args}");
    }
}

/// T24 for a document's five tools: one call (also of `count` 3) is one undo step, and a redo does it again.
#[test]
fn k0158_t24_one_call_one_undo_docx() {
    let dir = sandbox("k0158_t24", &["autospace-letters.docx"]);
    let mut s = service(&dir);
    let w = open(&mut s, &dir.join("autospace-letters.docx"));
    call(&mut s, "docx_insert_table", json!({ "document_id": w, "at": { "paragraph": 0, "offset": 0 }, "rows": 4, "columns": 4, "cells": [["a", "b", "c", "d"], ["e", "f", "g", "h"], ["i", "j", "k", "l"], ["m", "n", "o", "p"]] }));
    let tables = |s: &mut Service| call(s, "docx_list_tables", json!({ "document_id": w }))["tables"].as_array().unwrap().len();
    for (tool, args) in [
        ("docx_insert_table_rows", json!({ "at": 1, "count": 3 })),
        ("docx_delete_table_rows", json!({ "at": 0, "count": 3 })),
        ("docx_insert_table_columns", json!({ "at": 1, "count": 3, "position": "before" })),
        ("docx_delete_table_columns", json!({ "at": 1, "count": 3 })),
    ] {
        let before = docx_texts(&mut s, &w, 0);
        call(&mut s, tool, with(json!({ "document_id": w, "table": 0 }), args.clone()));
        let after = docx_texts(&mut s, &w, 0);
        assert_ne!(after, before, "{tool} {args}");
        call(&mut s, "app_undo_document", json!({ "document_id": w }));
        assert_eq!(docx_texts(&mut s, &w, 0), before, "{tool} {args}: one undo");
        call(&mut s, "app_redo_document", json!({ "document_id": w }));
        assert_eq!(docx_texts(&mut s, &w, 0), after, "{tool} {args}: redo");
    }
    let count = tables(&mut s);
    call(&mut s, "docx_delete_table", json!({ "document_id": w, "table": 0 }));
    assert_eq!(tables(&mut s), count - 1);
    call(&mut s, "app_undo_document", json!({ "document_id": w }));
    assert_eq!(tables(&mut s), count, "docx_delete_table: one undo");
}

/// A part of a saved file.
fn part(path: &Path, name: &str) -> String {
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(std::fs::read(path).unwrap().into()).unwrap();
    let entry = zip.entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name} in {path:?}")).clone();
    String::from_utf8(zip.read(&entry).unwrap()).unwrap()
}

/// The first element `<{tag}` ... (its close or `/>`) in `xml` from `from`, and where it ends.
fn element<'a>(xml: &'a str, tag: &str, from: usize) -> Option<(&'a str, usize)> {
    let start = from + xml[from..].find(&format!("<{tag}"))?;
    let after = &xml[start..];
    let open_end = after.find('>')?;
    if after[..open_end].ends_with('/') {
        return Some((&after[..=open_end], start + open_end + 1));
    }
    let close = format!("</{}>", tag.trim_end_matches(['>', ' ']));
    let end = after.find(&close)? + close.len();
    Some((&after[..end], start + end))
}

fn attr<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let at = xml.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(&xml[at..at + xml[at..].find('"')?])
}

/// The cells of the first table (`w:tbl`) of a saved document: for each, its own borders as `side val sz color` (in the order written).
fn word_cell_borders(path: &Path) -> (Vec<String>, Vec<Vec<Vec<String>>>) {
    let xml = part(path, "word/document.xml");
    let (tbl, _) = element(&xml, "w:tbl>", 0).or_else(|| element(&xml, "w:tbl", 0)).expect("a table");
    let line = |e: &str| {
        let name = e[1..].split([' ', '/', '>']).next().unwrap().trim_start_matches("w:").to_string();
        format!("{name} {} {} {}", attr(e, "w:val").unwrap_or("-"), attr(e, "w:sz").unwrap_or("-"), attr(e, "w:color").unwrap_or("-"))
    };
    let lines_of = |block: Option<&str>| -> Vec<String> {
        let Some(block) = block else { return Vec::new() };
        let inner = &block[block.find('>').unwrap() + 1..block.rfind("</").unwrap()];
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(i) = inner[at..].find('<') {
            let start = at + i;
            let end = start + inner[start..].find('>').unwrap() + 1;
            if !inner[start..].starts_with("</") {
                out.push(line(&inner[start..end]));
            }
            at = end;
        }
        out
    };
    let table = lines_of(element(tbl, "w:tblBorders", 0).map(|(e, _)| e));
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some((tr, next)) = element(tbl, "w:tr", at) {
        let mut cells = Vec::new();
        let mut c = 0;
        while let Some((tc, n)) = element(tr, "w:tc>", c) {
            let mut lines = lines_of(element(tc, "w:tcBorders", 0).map(|(e, _)| e));
            if let Some((shd, _)) = element(tc, "w:shd", 0) {
                lines.push(format!("shd {}", attr(shd, "w:fill").unwrap_or("-")));
            }
            cells.push(lines);
            c = n;
        }
        rows.push(cells);
        at = next;
    }
    (table, rows)
}

/// A 3 x 3 table first in the body of a document of its own.
fn docx_with_table(s: &mut Service, dir: &Path) -> String {
    let w = open(s, &dir.join("autospace-letters.docx"));
    call(s, "docx_insert_table", json!({ "document_id": w, "at": { "paragraph": 0, "offset": 0 }, "rows": 3, "columns": 3, "cells": [["0,0", "0,1", "0,2"], ["1,0", "1,1", "1,2"], ["2,0", "2,1", "2,2"]] }));
    w
}

/// T5, T6, T7, T9 (O1, `scripts/corpus/k0157_office_table_borders_win.ps1`): `docx_set_table_borders` writes what Word writes for the same edges, styles, widths and colours:
/// the table's own borders for the whole table, the cells' (with the cell across an outer edge) for some of them; and `docx_get_table` reads them back.
#[test]
fn k0157_t5_t6_t7_t9_docx_borders_as_word() {
    let dir = sandbox("k0157_docx_borders", &["autospace-letters.docx"]);
    let mut s = service(&dir);
    let cells = |list: &[(usize, usize, &[&str])]| -> Vec<Vec<Vec<String>>> {
        let mut rows = vec![vec![Vec::<String>::new(); 3]; 3];
        for (r, c, lines) in list {
            rows[*r][*c] = lines.iter().map(|l| l.to_string()).collect();
        }
        rows
    };
    let inner = json!({ "first_row": 1, "last_row": 2, "first_column": 1, "last_column": 2 });
    let one = json!({ "first_row": 1, "last_row": 1, "first_column": 1, "last_column": 1 });
    // Word's document.xml for each (O1: w-table-outline, w-table-inside, w-range-outline, w-range-inside, w-cell-top, w-cell-diagonal and the styles and widths).
    let mut cases: Vec<(String, Value, Vec<&str>, Vec<Vec<Vec<String>>>)> = vec![
        ("w-table-outline".into(), json!({ "edges": ["outline"], "color": "#000000" }), vec!["top single 4 000000", "left single 4 000000", "bottom single 4 000000", "right single 4 000000"], cells(&[])),
        ("w-table-inside".into(), json!({ "edges": ["inside_horizontal", "inside_vertical"], "color": "#000000" }), vec!["insideH single 4 000000", "insideV single 4 000000"], cells(&[])),
        (
            "w-range-outline".into(),
            json!({ "range": inner, "edges": ["outline"], "width": 1.5, "color": "#C00000" }),
            vec![],
            cells(&[
                (0, 1, &["bottom single 12 C00000"]),
                (0, 2, &["bottom single 12 C00000"]),
                (1, 0, &["right single 12 C00000"]),
                (1, 1, &["top single 12 C00000", "left single 12 C00000"]),
                (1, 2, &["top single 12 C00000", "right single 12 C00000"]),
                (2, 0, &["right single 12 C00000"]),
                (2, 1, &["left single 12 C00000", "bottom single 12 C00000"]),
                (2, 2, &["bottom single 12 C00000", "right single 12 C00000"]),
            ]),
        ),
        (
            "w-range-inside".into(),
            json!({ "range": inner, "edges": ["inside_horizontal", "inside_vertical"], "style": "dashed", "color": "#000000" }),
            vec![],
            cells(&[
                (1, 1, &["bottom dashed 4 000000", "right dashed 4 000000"]),
                (1, 2, &["left dashed 4 000000", "bottom dashed 4 000000"]),
                (2, 1, &["top dashed 4 000000", "right dashed 4 000000"]),
                (2, 2, &["top dashed 4 000000", "left dashed 4 000000"]),
            ]),
        ),
        ("w-cell-diagonal".into(), json!({ "range": one, "edges": ["diagonal_down"], "color": "#000000" }), vec![], cells(&[(1, 1, &["tl2br single 4 000000"])])),
    ];
    for (name, style, width, val, sz) in [
        ("w-cell-top", "double", 0.75, "double", "6"),
        ("w-cell-dot", "dotted", 0.5, "dotted", "4"),
        ("w-cell-dash-dot", "dash_dot", 0.5, "dotDash", "4"),
        ("w-cell-dash-dot-dot", "dash_dot_dot", 0.5, "dotDotDash", "4"),
        ("w-cell-triple", "triple", 0.75, "triple", "6"),
        ("w-cell-wave", "wave", 0.75, "wave", "6"),
        ("w-cell-width-2", "single", 0.25, "single", "2"),
        ("w-cell-width-48", "single", 6.0, "single", "48"),
    ] {
        let below: &[&str] = &[Box::leak(format!("bottom {val} {sz} 000000").into_boxed_str())];
        let top: &[&str] = &[Box::leak(format!("top {val} {sz} 000000").into_boxed_str())];
        cases.push((name.into(), json!({ "range": one, "edges": ["top"], "style": style, "width": width, "color": "#000000" }), vec![], cells(&[(0, 1, below), (1, 1, top)])));
    }
    // The document every case starts from, for Word to do the same to (T11, scripts/corpus/k0157_k0158_office_pdf_win.ps1).
    let w = docx_with_table(&mut s, &dir);
    call(&mut s, "app_save_document", json!({ "document_id": w, "path": dir.join("w-base.docx").to_string_lossy() }));
    call(&mut s, "app_close_document", json!({ "document_id": w, "discard": true }));
    let mut failed = Vec::new();
    for (name, args, table, rows) in cases {
        let w = docx_with_table(&mut s, &dir);
        call(&mut s, "docx_set_table_borders", with(json!({ "document_id": w, "table": 0 }), args.clone()));
        let path = dir.join(format!("{name}.docx"));
        call(&mut s, "app_save_document", json!({ "document_id": w, "path": path.to_string_lossy() }));
        let ours = word_cell_borders(&path);
        // Word's table had no borders of its own; ours is docx_insert_table's (Table Grid: every side single 4 000000). The sides Word wrote replace those of the same name.
        let mut whole: Vec<String> = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|side| format!("{side} single 4 000000")).collect();
        for line in &table {
            let side = line.split(' ').next().unwrap();
            whole.retain(|l| l.split(' ').next() != Some(side));
            whole.push(line.to_string());
        }
        let want = (whole, rows);
        let sorted = |(t, r): &(Vec<String>, Vec<Vec<Vec<String>>>)| {
            let mut t = t.clone();
            t.sort();
            (t, r.iter().map(|row| row.iter().map(|c| { let mut c = c.clone(); c.sort(); c }).collect::<Vec<_>>()).collect::<Vec<_>>())
        };
        if sorted(&ours) != sorted(&want) {
            failed.push(format!("{name} {args}:\n  ours {ours:?}\n  word {want:?}"));
        }
        // T9: read back.
        let got = call(&mut s, "docx_get_table", json!({ "document_id": w, "table": 0 }));
        if name == "w-range-outline" {
            assert_eq!(got["cells"][1][1]["borders"]["top"], json!({ "style": "single", "width": 1.5, "color": "#C00000" }), "{got}");
            assert_eq!(got["cells"][0][1]["borders"]["bottom"], json!({ "style": "single", "width": 1.5, "color": "#C00000" }), "{got}");
            assert!(got["cells"][1][1]["borders"]["bottom"].is_null(), "an edge not set has none of its own: {got}");
        }
        if name == "w-table-outline" {
            assert_eq!(got["borders"]["left"], json!({ "style": "single", "width": 0.5, "color": "#000000" }), "{got}");
        }
        if name == "w-cell-wave" {
            assert_eq!(got["cells"][1][1]["borders"]["top"]["style"], "wave");
        }
        call(&mut s, "app_close_document", json!({ "document_id": w, "discard": true }));
    }
    assert!(failed.is_empty(), "not as Word:\n{}", failed.join("\n"));
    // T7: the line taken away (style none) on the edges set, and only those.
    let w = docx_with_table(&mut s, &dir);
    call(&mut s, "docx_set_table_borders", json!({ "document_id": w, "table": 0, "range": inner, "style": "double", "width": 0.75 }));
    call(&mut s, "docx_set_table_borders", json!({ "document_id": w, "table": 0, "range": inner, "edges": ["outline"], "style": "none" }));
    let got = call(&mut s, "docx_get_table", json!({ "document_id": w, "table": 0 }));
    assert_eq!(got["cells"][1][1]["borders"]["top"], json!({ "style": "none" }), "{got}");
    assert_eq!(got["cells"][0][1]["borders"]["bottom"], json!({ "style": "none" }), "the cell across too: {got}");
    assert_eq!(got["cells"][1][1]["borders"]["right"]["style"], "double", "an inside edge stays: {got}");
    // Refused: a range outside the table, a style that is not one, a width out of Word's.
    for (args, code) in [
        (json!({ "range": { "last_row": 3 } }), "out_of_range"),
        (json!({ "range": { "first_column": 2, "last_column": 1 } }), "invalid_argument"),
        (json!({ "style": "zigzag" }), "invalid_argument"),
        (json!({ "width": 7 }), "invalid_argument"),
        (json!({ "edges": ["middle"] }), "invalid_argument"),
        (json!({ "style": "none", "color": "#FF0000" }), "invalid_argument"),
    ] {
        assert_eq!(error(&mut s, "docx_set_table_borders", with(json!({ "document_id": w, "table": 0 }), args.clone())).0, code, "{args}");
        assert_eq!(error(&mut s, "docx_set_table_borders", with(json!({ "document_id": w, "table": 0 }), args.clone())).0, code, "{args}");
    }
}

/// T8 (O1, `w-shading`): `table_fill` fills every cell as Word's Table.Shading does; `cell_fill` one cell; null takes it away.
#[test]
fn k0157_t8_docx_shading() {
    let dir = sandbox("k0157_t8", &["autospace-letters.docx"]);
    let mut s = service(&dir);
    let w = docx_with_table(&mut s, &dir);
    call(&mut s, "docx_set_table_format", json!({ "document_id": w, "table": 0, "table_fill": "#99CCFF" }));
    let path = dir.join("filled.docx");
    call(&mut s, "app_save_document", json!({ "document_id": w, "path": path.to_string_lossy() }));
    let (_, rows) = word_cell_borders(&path);
    assert!(rows.iter().flatten().all(|c| c.contains(&"shd 99CCFF".to_string())), "every cell's w:shd: {rows:?}");
    call(&mut s, "docx_set_table_format", json!({ "document_id": w, "table": 0, "cell_fill": { "cells": [{ "row": 0, "cell": 0 }], "color": "#FFFF00" } }));
    let got = call(&mut s, "docx_get_table", json!({ "document_id": w, "table": 0 }));
    assert_eq!((got["cells"][0][0]["fill"].clone(), got["cells"][1][1]["fill"].clone()), (json!("#FFFF00"), json!("#99CCFF")));
    call(&mut s, "docx_set_table_format", json!({ "document_id": w, "table": 0, "table_fill": null }));
    let got = call(&mut s, "docx_get_table", json!({ "document_id": w, "table": 0 }));
    assert!(got["cells"].as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap()).all(|c| c["fill"].is_null()), "{got}");
    call(&mut s, "app_undo_document", json!({ "document_id": w }));
    assert_eq!(call(&mut s, "docx_get_table", json!({ "document_id": w, "table": 0 }))["cells"][1][1]["fill"], "#99CCFF", "one undo");
}

/// The borders of the cells of the first table of slide `slide` of a saved presentation: for each cell, its `a:lnX` as `name w cmpd dash colour` (none: `noFill`).
fn powerpoint_cell_borders(path: &Path, slide: usize) -> Vec<Vec<Vec<String>>> {
    let xml = part(path, &format!("ppt/slides/slide{slide}.xml"));
    let (tbl, _) = element(&xml, "a:tbl>", 0).expect("a table");
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some((tr, next)) = element(tbl, "a:tr", at) {
        let mut cells = Vec::new();
        let mut c = 0;
        while let Some((tc, n)) = element(tr, "a:tc", c) {
            let mut lines = Vec::new();
            if let Some((pr, _)) = element(tc, "a:tcPr", 0) {
                for name in ["a:lnL", "a:lnR", "a:lnT", "a:lnB", "a:lnTlToBr", "a:lnBlToTr"] {
                    if let Some((ln, _)) = element(pr, &format!("{name} "), 0).or_else(|| element(pr, &format!("{name}>"), 0)) {
                        let colour = if ln.contains("<a:noFill") { "none".to_string() } else { element(ln, "a:srgbClr", 0).and_then(|(e, _)| attr(e, "val")).unwrap_or("-").to_string() };
                        let dash = element(ln, "a:prstDash", 0).and_then(|(e, _)| attr(e, "val")).unwrap_or("solid");
                        lines.push(format!("{} {} {} {dash} {colour}", &name[2..], attr(ln, "w").unwrap_or("-"), attr(ln, "cmpd").unwrap_or("sng")));
                    }
                }
            }
            cells.push(lines);
            c = n;
        }
        rows.push(cells);
        at = next;
    }
    rows
}

/// T10 (O2): `pptx_set_table_borders` writes what PowerPoint writes (`a:lnT` of the cell and `a:lnB` of the cell above for a top edge; the dash, the compound line, the width,
/// the colour; `a:noFill` for none), with the same arguments as `docx_set_table_borders`; `pptx_get_table` reads them back.
#[test]
fn k0157_t10_pptx_borders_as_powerpoint() {
    let dir = sandbox("k0157_pptx_borders", &["k0158-powerpoint-rows-base.pptx"]);
    let mut s = service(&dir);
    let one = json!({ "first_row": 1, "last_row": 1, "first_column": 1, "last_column": 1 });
    // PowerPoint's slide XML (O2: p-cell-top, p-cell-sys-dot, p-cell-dash, p-cell-dash-dot, p-cell-dash-dot-dot, p-cell-double, p-cell-triple, p-cell-width-quarter,
    // p-cell-width-6, p-cell-diagonal).
    let cases = [
        ("p-cell-top", json!({ "style": "single", "width": 1.5, "color": "#C00000" }), "19050 sng solid C00000"),
        ("p-cell-sys-dot", json!({ "style": "dotted", "width": 1, "color": "#000000" }), "12700 sng sysDot 000000"),
        ("p-cell-dash", json!({ "style": "dashed", "width": 1, "color": "#000000" }), "12700 sng dash 000000"),
        ("p-cell-dash-dot", json!({ "style": "dash_dot", "width": 1, "color": "#000000" }), "12700 sng dashDot 000000"),
        ("p-cell-dash-dot-dot", json!({ "style": "dash_dot_dot", "width": 1, "color": "#000000" }), "12700 sng sysDashDotDot 000000"),
        ("p-cell-double", json!({ "style": "double", "width": 3, "color": "#000000" }), "38100 dbl solid 000000"),
        ("p-cell-triple", json!({ "style": "triple", "width": 6, "color": "#000000" }), "76200 tri solid 000000"),
        ("p-cell-width-quarter", json!({ "style": "single", "width": 0.25, "color": "#000000" }), "3175 sng solid 000000"),
        ("p-cell-width-6", json!({ "style": "single", "width": 6, "color": "#000000" }), "76200 sng solid 000000"),
    ];
    let mut failed = Vec::new();
    for (name, args, line) in cases {
        let d = open(&mut s, &dir.join("k0158-powerpoint-rows-base.pptx"));
        let shape = table_on(&mut s, &d, 1);
        call(&mut s, "pptx_set_table_borders", with(json!({ "document_id": d, "slide": 1, "shape": shape, "range": one, "edges": ["top"] }), args.clone()));
        let path = dir.join(format!("{name}.pptx"));
        call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
        let rows = powerpoint_cell_borders(&path, 1);
        let has = |r: usize, c: usize, want: &str| rows[r][c].iter().any(|l| l == want);
        if !(has(1, 1, &format!("lnT {line}")) && has(0, 1, &format!("lnB {line}"))) {
            failed.push(format!("{name}: want lnT/lnB {line}; (1,1) {:?} (0,1) {:?}", rows[1][1], rows[0][1]));
        }
        let got = call(&mut s, "pptx_get_table", json!({ "document_id": d, "slide": 1, "shape": shape }));
        let top = &got["rows"][1]["cells"][1]["borders"]["top"];
        assert_eq!((top["style"].clone(), top["width"].clone(), top["color"].clone()), (args["style"].clone(), json!(args["width"].as_f64().unwrap()), args["color"].clone()), "{name}: read back {top}");
        call(&mut s, "app_close_document", json!({ "document_id": d, "discard": true }));
    }
    assert!(failed.is_empty(), "not as PowerPoint:\n{}", failed.join("\n"));
    // A diagonal, an outline of a range, and none (`a:noFill`, read back as null).
    let d = open(&mut s, &dir.join("k0158-powerpoint-rows-base.pptx"));
    let shape = table_on(&mut s, &d, 1);
    call(&mut s, "pptx_set_table_borders", json!({ "document_id": d, "slide": 1, "shape": shape, "range": one, "edges": ["diagonal_down"], "width": 1, "color": "#000000" }));
    call(&mut s, "pptx_set_table_borders", json!({ "document_id": d, "slide": 1, "shape": shape, "range": { "first_row": 1, "first_column": 1 }, "edges": ["outline"], "style": "none" }));
    let path = dir.join("p-mixed.pptx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
    let rows = powerpoint_cell_borders(&path, 1);
    assert!(rows[1][1].iter().any(|l| l == "lnTlToBr 12700 sng solid 000000"), "{:?}", rows[1][1]);
    assert!(rows[1][1].iter().any(|l| l.starts_with("lnT ") && l.ends_with(" none")) && rows[0][1].iter().any(|l| l.starts_with("lnB ") && l.ends_with(" none")), "{rows:?}");
    let got = call(&mut s, "pptx_get_table", json!({ "document_id": d, "slide": 1, "shape": shape }));
    assert!(got["rows"][1]["cells"][1]["borders"]["top"].is_null() && got["rows"][1]["cells"][1]["borders"]["diagonal_down"]["style"] == "single", "{got}");
    // T24: one undo for each.
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    let got = call(&mut s, "pptx_get_table", json!({ "document_id": d, "slide": 1, "shape": shape }));
    assert!(!got["rows"][1]["cells"][1]["borders"]["top"].is_null(), "one undo brings the line back: {got}");
    // Refused: wave is a document's only.
    assert_eq!(error(&mut s, "pptx_set_table_borders", json!({ "document_id": d, "slide": 1, "shape": shape, "style": "wave" })).0, "invalid_argument");
}

/// T2 for the borders: `docx_set_table_borders` and `pptx_set_table_borders` take the same arguments, and their edges are `xlsx_set_borders`'.
#[test]
fn k0157_t2_border_arguments() {
    let schema = |name: &str| {
        let mut s = (catalog().iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{name}")).schema)();
        for naming in ["document_id", "table", "slide", "shape", "sheet", "expected_revision"] {
            s["properties"].as_object_mut().unwrap().remove(naming);
        }
        s
    };
    let (docx, pptx, xlsx) = (schema("docx_set_table_borders"), schema("pptx_set_table_borders"), schema("xlsx_set_borders"));
    assert_eq!(docx["properties"], pptx["properties"]);
    assert_eq!(docx["properties"]["edges"]["items"], xlsx["properties"]["edges"]["items"], "the same edges as xlsx_set_borders");
}

/// Every part of a saved file whose name ends with `suffix`, joined.
fn parts(path: &Path, suffix: &str) -> String {
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(std::fs::read(path).unwrap().into()).unwrap();
    zip.entries().iter().filter(|e| e.name.ends_with(suffix)).map(|e| String::from_utf8(zip.read(e).unwrap()).unwrap()).collect::<Vec<_>>().join("\n")
}

const LINK: &str = "https://example.com/k0157";

/// T12 (O5): a document's link put on a range and taken away (url and bookmark null): `docx_list_hyperlinks` no longer has it, the text stays, and the saved file has no
/// `w:hyperlink` and no relationship to the address.
#[test]
fn k0157_t12_docx_link_unlink() {
    let dir = sandbox("k0157_t12", &["autospace-letters.docx"]);
    let mut s = service(&dir);
    let d = open(&mut s, &dir.join("autospace-letters.docx"));
    let text = |s: &mut Service| call(s, "docx_get_paragraph", json!({ "document_id": d, "paragraph": 0 }))["text"].clone();
    let before = text(&mut s);
    let range = json!({ "from": { "paragraph": 0, "offset": 0 }, "to": { "paragraph": 0, "offset": 3 } });
    call(&mut s, "docx_set_hyperlink", json!({ "document_id": d, "range": range, "url": LINK }));
    assert!(call(&mut s, "docx_list_hyperlinks", json!({ "document_id": d })).to_string().contains(LINK));
    call(&mut s, "docx_set_hyperlink", json!({ "document_id": d, "range": range, "url": null, "bookmark": null }));
    assert!(!call(&mut s, "docx_list_hyperlinks", json!({ "document_id": d })).to_string().contains(LINK), "taken away");
    assert_eq!(text(&mut s), before, "the text stays");
    let path = dir.join("unlinked.docx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
    assert!(!parts(&path, "document.xml").contains("<w:hyperlink"), "no w:hyperlink");
    assert!(!parts(&path, ".rels").contains(LINK), "no relationship to the address");
}

/// T13 (O5): a sheet's link put on a range and taken away (no url and location): gone from `xlsx_list_hyperlinks` and the saved file (no `hyperlinks`, no relationship).
#[test]
fn k0157_t13_xlsx_link_unlink() {
    let dir = sandbox("k0157_t13", &["active-tab-excel-style.xlsx"]);
    let mut s = service(&dir);
    let x = open(&mut s, &dir.join("active-tab-excel-style.xlsx"));
    let sheet = call(&mut s, "xlsx_list_sheets", json!({ "document_id": x }))["sheets"][0]["name"].as_str().unwrap().to_string();
    call(&mut s, "xlsx_set_hyperlink", json!({ "document_id": x, "sheet": sheet, "range": "B2:C3", "url": LINK }));
    assert!(call(&mut s, "xlsx_list_hyperlinks", json!({ "document_id": x })).to_string().contains(LINK));
    call(&mut s, "xlsx_set_hyperlink", json!({ "document_id": x, "sheet": sheet, "range": "B2:C3", "url": null, "location": null }));
    assert!(!call(&mut s, "xlsx_list_hyperlinks", json!({ "document_id": x })).to_string().contains(LINK), "taken away");
    let path = dir.join("unlinked.xlsx");
    call(&mut s, "app_save_document", json!({ "document_id": x, "path": path.to_string_lossy() }));
    assert!(!parts(&path, ".xml").contains("<hyperlink "), "no hyperlink in the sheet");
    assert!(!parts(&path, ".rels").contains(LINK), "no relationship to the address");
}

/// T14 (D4, O5): a slide's links: a shape's to an address and to a slide, and characters of its text (range, as `pptx_set_run_format` names them); each taken away
/// (url and target_slide null); `pptx_list_hyperlinks` lists the characters' link with its range; the saved file keeps what is put and nothing of what is taken away.
#[test]
fn k0157_t14_pptx_link_unlink() {
    let dir = sandbox("k0157_t14", &["pptx-plan.pptx"]);
    let mut s = service(&dir);
    let d = open(&mut s, &dir.join("pptx-plan.pptx"));
    let made = call(&mut s, "pptx_insert_shape", json!({ "document_id": d, "slide": 1, "kind": "text_box", "frame": { "x": 50, "y": 50, "width": 300, "height": 40 }, "text": "abc リンク def" }));
    let shape = made["shape"].as_u64().or(made["shape_id"].as_u64()).unwrap();
    let links = |s: &mut Service| call(s, "pptx_list_hyperlinks", json!({ "document_id": d }))["hyperlinks"].as_array().unwrap().iter().filter(|l| l["shape"] == shape).cloned().collect::<Vec<_>>();
    // Characters 4..7 (リンク).
    let range = json!({ "paragraph": 0, "from": 4, "to": 7 });
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "range": range, "url": LINK }));
    let listed = links(&mut s);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!((listed[0]["range"].clone(), listed[0]["url"].clone(), listed[0]["text"].clone()), (range.clone(), json!(LINK), json!("リンク")));
    let path = dir.join("linked.pptx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
    assert!(parts(&path, "slide1.xml").contains("hlinkClick") && parts(&path, ".rels").contains(LINK), "the run's link is saved");
    let again = open(&mut s, &path);
    assert!(call(&mut s, "pptx_list_hyperlinks", json!({ "document_id": again })).to_string().contains(LINK), "and read back");
    // Taken away: the characters', one undo step.
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "range": range, "url": null }));
    assert!(links(&mut s).is_empty());
    call(&mut s, "app_undo_document", json!({ "document_id": d }));
    assert_eq!(links(&mut s).len(), 1, "one undo");
    call(&mut s, "app_redo_document", json!({ "document_id": d }));
    // The shape's: to a slide, then away.
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "target_slide": 1 }));
    assert_eq!(links(&mut s)[0]["target"], json!({ "slide": 1 }));
    call(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "target_slide": null }));
    assert!(links(&mut s).is_empty());
    let path = dir.join("unlinked.pptx");
    call(&mut s, "app_save_document", json!({ "document_id": d, "path": path.to_string_lossy() }));
    assert!(!parts(&path, "slide1.xml").contains("hlinkClick") || !parts(&path, "slide1.xml").contains("abc"), "no link left on the shape");
    assert!(!parts(&path, "slide1.xml.rels").contains(LINK), "no relationship to the address");
    assert_eq!(error(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "url": LINK, "target_slide": 1 })).0, "invalid_argument");
    assert_eq!(error(&mut s, "pptx_set_hyperlink", json!({ "document_id": d, "slide": 1, "shape": shape, "range": { "paragraph": 0, "from": 4, "to": 99 }, "url": LINK })).0, "out_of_range");
}

/// T15 (D5): the three screens' links are put by `*_set_hyperlink` and taken away by giving no target (null), as each tool's description says.
#[test]
fn k0157_t15_link_arguments() {
    for (name, targets) in [("docx_set_hyperlink", ["url", "bookmark"]), ("xlsx_set_hyperlink", ["url", "location"]), ("pptx_set_hyperlink", ["url", "target_slide"])] {
        let tool = catalog().iter().find(|t| t.name == name).unwrap();
        let schema = (tool.schema)();
        for t in targets {
            assert!(schema["properties"][t]["type"].as_array().is_some_and(|ty| ty.contains(&json!("null"))), "{name}.{t} may be null");
        }
        assert!(tool.description.contains("take") && (tool.description.contains("null") || tool.description.contains("Without")), "{name} says how to take a link away: {}", tool.description);
    }
}

/// The grid of a document's table is whole: each row's cells span the table's grid columns.
fn docx_grid_whole(s: &mut Service, d: &str) -> Result<(), String> {
    let t = call(s, "docx_get_table", json!({ "document_id": d, "table": 0 }));
    let columns = t["column_widths"].as_array().unwrap().len() as u64;
    for (r, row) in t["cells"].as_array().unwrap().iter().enumerate() {
        let spans: u64 = row.as_array().unwrap().iter().map(|c| c["span"].as_u64().unwrap_or(1)).sum();
        if spans != columns {
            return Err(format!("row {r} spans {spans} of {columns} grid columns: {t}"));
        }
    }
    Ok(())
}

/// T22 (D7): what a document's five tools do with a table of merged cells and while changes are tracked (measured; the report lists what they cannot do). A table in a
/// table, or in a header, is not one of `docx_list_tables` (the body's): the tools do not name it (D7 A).
#[test]
fn k0158_t22_docx_sufficiency() {
    let dir = sandbox("k0158_t22", &["autospace-letters.docx"]);
    let mut s = service(&dir);
    // Merged across: (1,0)-(1,1), as O3's b; each change keeps the grid whole.
    let mut results = Vec::new();
    for (verb, args) in [
        ("insert_table_rows", json!({ "at": 1 })),
        ("insert_table_rows", json!({ "at": 1, "position": "before" })),
        ("delete_table_rows", json!({ "at": 1 })),
        ("insert_table_columns", json!({ "at": 0 })),
        ("insert_table_columns", json!({ "at": 1, "position": "before" })),
        ("delete_table_columns", json!({ "at": 0 })),
        ("delete_table_columns", json!({ "at": 1 })),
    ] {
        let w = docx_with_table(&mut s, &dir);
        call(&mut s, "docx_merge_table_cells", json!({ "document_id": w, "table": 0, "row": 1, "cell": 0 }));
        let r = s.call(&format!("docx_{verb}"), &with(json!({ "document_id": w, "table": 0 }), args.clone()));
        let outcome = match r {
            Ok(_) => docx_grid_whole(&mut s, &w).map(|_| format!("ok {:?}", docx_texts(&mut s, &w, 0))),
            Err(e) => Ok(format!("refused {}: {}", e.code, e.message)),
        };
        results.push(format!("{verb} {args}: {outcome:?}"));
        assert!(outcome.is_ok(), "{verb} {args} leaves the grid whole: {outcome:?}");
        call(&mut s, "app_close_document", json!({ "document_id": w, "discard": true }));
    }
    // Tracked: the rows inserted and deleted are tracked changes (docx_list_revisions), as Word records them.
    let w = docx_with_table(&mut s, &dir);
    call(&mut s, "docx_set_track_changes", json!({ "document_id": w, "value": true }));
    let count = |s: &mut Service| call(s, "docx_list_revisions", json!({ "document_id": w }))["revisions"].as_array().map_or(0, |r| r.len());
    let before = count(&mut s);
    call(&mut s, "docx_insert_table_rows", json!({ "document_id": w, "table": 0, "at": 0 }));
    let inserted = count(&mut s);
    call(&mut s, "docx_delete_table_rows", json!({ "document_id": w, "table": 0, "at": 2 }));
    let deleted = count(&mut s);
    results.push(format!("tracked: revisions {before} -> insert row {inserted} -> delete row {deleted}"));
    eprintln!("K0158 T22:\n{}", results.join("\n"));
}
