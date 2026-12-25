// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0340: the spaces of a defined name's formula stay in the file: those of a sheet's name, of a text, of a table's column, and the one that is the intersection operator. (0.8.13 wrote
//! `'New data'!$A$1` as `'Newdata'!$A$1`: #REF! when opened again.) Excel (16.0.20625) keeps the spaces of a name's formula, those around operators too.

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

#[test]
fn k0340_a_name_whose_formula_has_spaces_is_the_same_in_the_file() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0340");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    std::fs::write(dir.join("blank.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let path = |name: &str| dir.join(name).to_string_lossy().to_string();
    let mut call = |tool: &str, args: Value| s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"));
    let mut x = call("app_open_document", json!({ "path": path("blank.xlsx") }))["document_id"].clone();
    let first = call("xlsx_list_sheets", json!({ "document_id": x }))["sheets"][0]["name"].clone();
    call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": first, "name": "New  data" }));
    call("xlsx_add_sheet", json!({ "document_id": x, "name": "It's a sheet", "index": 1 }));
    call("xlsx_add_sheet", json!({ "document_id": x, "name": "Plain", "index": 2 }));
    call("xlsx_add_sheet", json!({ "document_id": x, "name": "Calc", "index": 3 }));
    // A full-width space too.
    call("xlsx_add_sheet", json!({ "document_id": x, "name": "売上　実績", "index": 4 }));
    for (sheet, by) in [("New  data", 1), ("It's a sheet", 100), ("Plain", 10000), ("売上　実績", 1000)] {
        call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "A1:C3", "values": [[by, 2 * by, 3 * by], [4 * by, 5 * by, 6 * by], [7 * by, 8 * by, 9 * by]] }));
    }
    let names = [
        ("One", "='New  data'!$A$1", json!(1)),
        ("Quote", "='It''s a sheet'!$B$2 + 1", json!(501)),
        ("Both", "=SUM('New  data'!$A$1:'New  data'!$B$2)", json!(12)),
        ("Cross", "='New  data'!$A:$A 'New  data'!$2:$2", json!(4)),
        ("Overlap", "=SUM('New  data'!$A$1:$B$2 'New  data'!$B$1:$C$3)", json!(7)),
        ("OneCell", "='New  data'!$A$1:$B$1 'New  data'!$B$1:$B$2", json!(2)),
        ("Wide", "=SUM('売上　実績'!$A$1:'売上　実績'!$B$1)", json!(3000)),
        ("Text", "=\"a  b\" & \" c\"", json!("a  b c")),
        ("Later", "=SUM(Plain!$A$1:$B$1)", json!(30000)),
        ("Changed", "=1", json!(600)),
    ];
    for (row, (name, formula, _)) in names.iter().enumerate() {
        call("xlsx_add_name", json!({ "document_id": x, "name": name, "refers_to": formula }));
        call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Calc", "range": format!("A{}", row + 1), "values": format!("={name}") }));
    }
    // Names Excel keeps for the printing, and those of a sheet that a copy of it gets.
    for sheet in ["New  data", "売上　実績"] {
        call("xlsx_set_page_setup", json!({ "document_id": x, "sheet": sheet, "print_area": "A1:B2", "print_titles": "1:1" }));
        call("xlsx_add_name", json!({ "document_id": x, "name": "Own", "refers_to": format!("=SUM('{sheet}'!$A$1:$B$1)"), "scope": sheet }));
    }
    call("xlsx_copy_sheet", json!({ "document_id": x, "sheet": "New  data", "name": "New  data (2)" }));
    call("xlsx_set_cells", json!({ "document_id": x, "sheet": "New  data (2)", "range": "E1", "values": "=Own*2" }));
    // A name changed, and a sheet given a name with spaces.
    call("xlsx_delete_name", json!({ "document_id": x, "name": "Changed" }));
    call("xlsx_add_name", json!({ "document_id": x, "name": "Changed", "refers_to": "= 'It''s a sheet'!$C$2" }));
    call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": "Plain", "name": "not plain" }));
    // Written, opened, and written from what was opened.
    for file in ["once.xlsx", "twice.xlsx"] {
        call("app_save_document", json!({ "document_id": x, "path": path(file) }));
        call("app_close_document", json!({ "document_id": x, "discard": true }));
        x = call("app_open_document", json!({ "path": path(file) }))["document_id"].clone();
        call("xlsx_calculate_workbook", json!({ "document_id": x }));
        let values = call("xlsx_get_cells", json!({ "document_id": x, "sheet": "Calc", "range": "A1:A10", "kind": "value" }))["rows"].clone();
        for (row, (name, formula, value)) in names.iter().enumerate() {
            let now = &values[row][0];
            assert!(now == value || now.as_f64().is_some() && now.as_f64() == value.as_f64(), "{file}: {name} {formula} is {now}, not {value}; {}", call("xlsx_list_names", json!({ "document_id": x })));
        }
        for sheet in ["New  data", "売上　実績", "New  data (2)"] {
            let page = call("xlsx_get_page_setup", json!({ "document_id": x, "sheet": sheet }));
            assert_eq!(page["print_area"].as_str().map(|a| a.replace('$', "")), Some("A1:B2".to_string()), "{file}: {sheet}: {page}");
            // (The rows, after the sheet's name if it is told.)
            assert!(page["print_titles"].as_str().is_some_and(|a| a.replace('$', "").ends_with("1:1") && !a.contains("#REF!")), "{file}: {sheet}: {page}");
        }
        let own = call("xlsx_get_cells", json!({ "document_id": x, "sheet": "New  data (2)", "range": "E1", "kind": "value" }))["rows"][0][0].clone();
        assert_eq!(own.as_f64(), Some(6.0), "{file}: the copy's own name; {}", call("xlsx_list_names", json!({ "document_id": x })));
        // A change to the names, for the second file to write them.
        call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": "not plain", "name": "not  so plain" }));
        call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": "not  so plain", "name": "not plain" }));
    }
}
