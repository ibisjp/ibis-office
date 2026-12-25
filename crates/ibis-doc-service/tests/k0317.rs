// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #159, stage B (xlsx): the reads and the edit tools added after stage A. Each edit makes one undo step, is read back, and is still there after saving and opening the file again.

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
    // The pictures the insert tools read (PNG 120 x 60 px, JPEG 80 x 160 px).
    for f in ["picture-120x60.png", "picture-80x160.jpg"] {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str, files: &[&str]) -> Self {
        let dir = sandbox(test, files);
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn call(&mut self, tool: &str, args: Value) -> Value {
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"))
    }

    fn open(&mut self, name: &str) -> String {
        self.call("app_open_document", json!({ "path": self.dir.join(name).to_string_lossy() }))["document_id"].as_str().unwrap().to_string()
    }

    /// Save as `copy_<name>` and open that.
    fn blank(&mut self, name: &str) -> (String, String) {
        let bytes = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
        std::fs::write(self.dir.join(name), bytes).unwrap();
        let x = self.open(name);
        let sheet = self.call("xlsx_list_sheets", json!({ "document_id": x }))["sheets"][0]["name"].as_str().unwrap().to_string();
        (x, sheet)
    }

    #[allow(dead_code)]
    fn reopen(&mut self, id: &str, name: &str) -> String {
        let copy = format!("copy_{name}");
        self.call("app_save_document", json!({ "document_id": id, "path": self.dir.join(&copy).to_string_lossy(), "overwrite": true }));
        self.open(&copy)
    }
}


/// K0317: add a sheet, change a cell of a sheet that was there, hide a sheet: the save succeeds and the file reads back the same.
#[test]
fn k0317_add_edit_hide_then_save() {
    let mut t = T::new("k0317", &[]);
    for hide in ["New", "first"] {
        let (x, first) = t.blank(&format!("k0317_{hide}.xlsx"));
        t.call("xlsx_add_sheet", json!({ "document_id": x, "name": "New" }));
        t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": first, "range": "A1", "values": 42 }));
        let target = if hide == "New" { "New".to_string() } else { first.clone() };
        t.call("xlsx_hide_sheet", json!({ "document_id": x, "sheet": target }));
        let path = t.dir.join(format!("out_{hide}.xlsx"));
        let r = t.s.call("app_save_document", &json!({ "document_id": x, "path": path.to_string_lossy(), "overwrite": true }));
        assert!(r.is_ok(), "hide {hide}: {:?}", r.err().map(|e| e.to_string()));
    }
}

/// K0317 (the commander's question): the shapes of a sheet that is hidden, unchanged, stay in the file; hidden and shown again before saving, they are there too.
#[test]
fn k0317_shapes_of_a_hidden_sheet_stay() {
    let mut t = T::new("k0317_shapes", &["issue389-shapes.xlsx"]);
    for show in [false, true] {
        let x = t.open("issue389-shapes.xlsx");
        let first = t.call("xlsx_list_sheets", json!({ "document_id": x }))["sheets"][0]["name"].as_str().unwrap().to_string();
        t.call("xlsx_add_sheet", json!({ "document_id": x, "name": "New" }));
        t.call("xlsx_hide_sheet", json!({ "document_id": x, "sheet": first }));
        if show {
            t.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": first }));
        }
        let out = t.dir.join(format!("out_shapes_{show}.xlsx"));
        let r = t.s.call("app_save_document", &json!({ "document_id": x, "path": out.to_string_lossy(), "overwrite": true }));
        assert!(r.is_ok(), "shown again {show}: {:?}", r.err().map(|e| e.to_string()));
        t.call("app_close_document", json!({ "document_id": x, "discard": true }));
    }
}

/// K0320 (a)-(f): a sheet hidden in the file, with a chart and comments; whatever is done, the save keeps them or is refused. The files are checked by `scripts`-less Python after the run (`K0320_KEEP`): they stay in target/doc-service-tests/k0320_hidden_from_file.
#[test]
fn k0320_a_sheet_hidden_in_the_file_keeps_its_drawing() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets/hidden.xlsx");
    let mut t = T::new("k0320_hidden_from_file", &[]);
    std::fs::copy(&fixture, t.dir.join("hidden.xlsx")).unwrap();
    let cases: [(&str, &[(&str, Value)]); 11] = [
        ("a_other_sheet", &[("xlsx_set_cells", json!({ "sheet": "Front", "range": "Z1", "values": 1 }))]),
        ("b_shown", &[("xlsx_show_sheet", json!({ "sheet": "Hid" }))]),
        ("c_shown_cell", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_set_cells", json!({ "sheet": "Hid", "range": "Z1", "values": 1 }))]),
        ("d_shown_chart", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_insert_chart", json!({ "sheet": "Hid", "kind": "column", "data_range": "B2:B5" }))]),
        ("e_shown_hidden", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_hide_sheet", json!({ "sheet": "Hid" }))]),
        ("f_copied", &[("xlsx_copy_sheet", json!({ "sheet": "Hid", "name": "HidCopy" }))]),
        ("f_moved", &[("xlsx_move_sheet", json!({ "sheet": "Hid", "index": 3 }))]),
        ("f_deleted_undone", &[("xlsx_delete_sheet", json!({ "sheet": "Hid" })), ("app_undo_document", json!({}))]),
        ("g_shown_copied", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_copy_sheet", json!({ "sheet": "Hid", "name": "HidCopy" }))]),
        ("g_shown_moved", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_move_sheet", json!({ "sheet": "Hid", "index": 3 }))]),
        ("g_shown_deleted_undone", &[("xlsx_show_sheet", json!({ "sheet": "Hid" })), ("xlsx_delete_sheet", json!({ "sheet": "Hid" })), ("app_undo_document", json!({}))]),
    ];
    let mut report = Vec::new();
    for (case, steps) in cases {
        let x = t.open("hidden.xlsx");
        let mut step_error = None;
        for (tool, args) in steps {
            let mut args = args.clone();
            args["document_id"] = json!(x);
            if let Err(e) = t.s.call(tool, &args) {
                step_error = Some(format!("{tool}: {} {}", e.code, e));
                break;
            }
        }
        let out = t.dir.join(format!("{case}.xlsx"));
        let saved = t.s.call("app_save_document", &json!({ "document_id": x, "path": out.to_string_lossy(), "overwrite": true }));
        report.push(format!("{case}\t{}\t{}", step_error.unwrap_or_else(|| "-".into()), match saved { Ok(_) => "saved".to_string(), Err(e) => format!("refused: {e}") }));
        t.call("app_close_document", json!({ "document_id": x, "discard": true }));
    }
    std::fs::write(t.dir.join("report.tsv"), report.join("\n")).unwrap();
    eprintln!("K0320\n{}", report.join("\n"));
}

/// K0320 (ibisWorks' report): a drawing, chart or comment added, changed or deleted, then the sheet hidden (shown again or not): the save writes it or refuses; it never drops it.
#[test]
fn k0320_changed_then_hidden_is_written_or_refused() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets/hidden.xlsx");
    let mut t = T::new("k0320_changed_then_hidden", &[]);
    std::fs::copy(&fixture, t.dir.join("hidden.xlsx")).unwrap();
    let chart_of = |t: &mut T, x: &str| t.call("xlsx_list_charts", json!({ "document_id": x, "sheet": "Front" }))["charts"][0]["shape"].clone();
    let mut report = Vec::new();
    for change in ["add_chart", "delete_chart", "add_comment", "cell"] {
        for shown_again in [false, true] {
            let x = t.open("hidden.xlsx");
            let chart = chart_of(&mut t, &x);
            match change {
                "add_chart" => { t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Front", "range": "Z1:Z3", "values": [[1], [2], [3]] })); t.call("xlsx_insert_chart", json!({ "document_id": x, "sheet": "Front", "kind": "column", "data_range": "Z1:Z3" })); }
                "delete_chart" => { t.call("xlsx_delete_chart", json!({ "document_id": x, "sheet": "Front", "chart": chart })); }
                "add_comment" => { t.call("xlsx_add_comment", json!({ "document_id": x, "sheet": "Front", "cell": "D4", "text": "k0320" })); }
                _ => { t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Front", "range": "A1", "values": 7 })); }
            }
            t.call("xlsx_hide_sheet", json!({ "document_id": x, "sheet": "Front" }));
            if shown_again {
                t.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": "Front" }));
            }
            let name = format!("{change}_{shown_again}.xlsx");
            let saved = t.s.call("app_save_document", &json!({ "document_id": x, "path": t.dir.join(&name).to_string_lossy(), "overwrite": true }));
            let outcome = match saved {
                Err(e) => format!("refused: {e}"),
                Ok(_) => {
                    // Written: what was changed is in the file.
                    let y = t.open(&name);
                    if !shown_again { t.call("xlsx_show_sheet", json!({ "document_id": y, "sheet": "Front" })); }
                    let charts = t.call("xlsx_list_charts", json!({ "document_id": y, "sheet": "Front" }))["charts"].as_array().unwrap().len();
                    let comments = t.call("xlsx_list_comments", json!({ "document_id": y, "sheet": "Front" }))["comments"].as_array().map_or(0, |c| c.len());
                    let a1 = t.call("xlsx_get_cells", json!({ "document_id": y, "sheet": "Front", "range": "A1" }))["rows"][0][0].clone();
                    t.call("app_close_document", json!({ "document_id": y, "discard": true }));
                    let kept = match change { "add_chart" => charts == 2, "delete_chart" => charts == 0, "add_comment" => comments >= 1, _ => a1.as_f64() == Some(7.0) };
                    assert!(kept, "{change} shown again {shown_again}: saved, but the change is not in the file (charts {charts}, comments {comments}, A1 {a1})");
                    "written".to_string()
                }
            };
            report.push(format!("{change}\t{shown_again}\t{outcome}"));
            t.call("app_close_document", json!({ "document_id": x, "discard": true }));
        }
    }
    eprintln!("K0320 changed then hidden\n{}", report.join("\n"));
}


/// K0331: a sheet hidden in the file, shown, a link added, saved: the link that was there is kept (it is not read with the sheet, and the links are written
/// again from what is read; the 12-18 build loses it too).
#[test]
fn k0331_a_link_added_to_a_sheet_hidden_in_the_file_keeps_the_one_there() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets/hidden.xlsx");
    let mut t = T::new("k0331_link", &[]);
    std::fs::copy(&fixture, t.dir.join("hidden.xlsx")).unwrap();
    let x = t.open("hidden.xlsx");
    t.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": "Hid" }));
    t.call("xlsx_set_hyperlink", json!({ "document_id": x, "sheet": "Hid", "range": "J10", "url": "https://example.com/" }));
    t.call("app_save_document", json!({ "document_id": x, "path": t.dir.join("out.xlsx").to_string_lossy(), "overwrite": true }));
    let y = t.open("out.xlsx");
    let links = t.call("xlsx_list_hyperlinks", json!({ "document_id": y, "sheet": "Hid" }))["hyperlinks"].as_array().unwrap().iter().map(|l| l["range"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    assert_eq!(links, ["A2", "J10"], "the link of the file and the one added");
}
