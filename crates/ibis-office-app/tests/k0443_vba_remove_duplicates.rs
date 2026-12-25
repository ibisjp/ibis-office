// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0443: `Range.RemoveDuplicates` of a macro keeps the formulas of the rows it moves up, and moves their references as the command does (it wrote the values back in their place). The answers
//! are Excel's (`test/fixtures/k0443/excel.tsv`). Design: tasks/doc/test-design/K0443.md.

#[path = "../src/tests/vba_dll.rs"]
mod vba_dll;

use std::collections::BTreeMap;
use std::path::Path;

use ibis_office_xlsx::vba_loader;
use serde_json::{Value, json};

const PRICE: &str = "単価"; // i18n-ok (test data: a sheet's name that is not ASCII)

/// (row, column) from 0 of the sheet T: the formula or the text typed, and the text shown.
fn excel(when: &str) -> BTreeMap<(u64, u64), (String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0443/excel.tsv");
    let out: BTreeMap<_, _> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [case, w, sheet, row, column, formula, text] = f[..] else { return None };
            let (row, column) = (row.parse::<u64>().unwrap() - 1, column.parse::<u64>().unwrap() - 1);
            let formula = formula.replace("P!", &format!("{PRICE}!")).replace("'P:", &format!("'{PRICE}:"));
            ((case, w, sheet) == ("header", when, "T") && row < 10).then(|| ((row, column), (formula, text.to_string())))
        })
        .collect();
    assert_eq!(out.len(), 470);
    out
}

fn value(text: &str) -> Value {
    match text.parse::<f64>() {
        _ if text.is_empty() => json!({ "k": "Empty" }),
        Ok(n) => json!({ "k": "Number", "v": n }),
        Err(_) if text.starts_with('#') => json!({ "k": "Error", "v": text }),
        Err(_) => json!({ "k": "Text", "v": text }),
    }
}

#[test]
fn k0443_t09_a_macro_keeps_the_formulas_of_the_rows_it_moves() {
    let rt = vba_loader::load_from_path(&vba_dll::path()).expect("the ibis_vba library");
    let cells: Vec<Value> = excel("before")
        .into_iter()
        .map(|((row, col), (formula, text))| json!({ "row": row, "col": col, "value": value(&text), "formula": formula.starts_with('=').then_some(formula) }))
        .collect();
    let snapshot = json!({
        "name": "Book1.xlsx",
        "sheets": [
            { "name": "T", "code_name": "Sheet1", "cells": cells },
            { "name": PRICE, "code_name": "Sheet2", "cells": [] },
            { "name": "Unit price", "code_name": "Sheet3", "cells": [] }
        ],
        "defined_names": [{ "name": "OneCell", "refers_to": format!("={PRICE}!$B$5") }, { "name": "InRange", "refers_to": "=T!$B$7" }]
    });
    let mut session = rt.new_session().unwrap();
    let source = "Public Sub Go()\n    ThisWorkbook.Worksheets(\"T\").Range(\"A1:AU10\").RemoveDuplicates Columns:=1, Header:=xlYes\nEnd Sub\n";
    session.load_modules_json(&json!({ "modules": [{ "name": "Module1", "kind": "standard", "source": source }] })).unwrap();
    let result = session.run_workbook_macro_json(&json!({ "mode": "proc", "proc_name": "Go", "snapshot": snapshot, "return_snapshot": true })).unwrap();

    // What the macro sees after it, and what the window is told to do.
    let mut seen: BTreeMap<(u64, u64), String> = BTreeMap::new();
    let at = |c: &Value| (c["row"].as_u64().unwrap(), c["col"].as_u64().unwrap());
    for c in result["final_snapshot"]["sheets"][0]["cells"].as_array().unwrap() {
        seen.insert(at(c), c["formula"].as_str().unwrap_or_default().to_string());
    }
    let mut told: BTreeMap<(u64, u64), String> = excel("before").into_iter().map(|(k, (f, _))| (k, if f.starts_with('=') { f } else { String::new() })).collect();
    for m in result["mutations"].as_array().unwrap() {
        match m["op"].as_str().unwrap() {
            "SetCellFormula" => drop(told.insert(at(m), m["formula"].as_str().unwrap().to_string())),
            "SetCellValue" => drop(told.insert(at(m), String::new())),
            "ClearCells" => {
                let n = |k: &str| m[k].as_u64().unwrap();
                told.retain(|(r, c), _| !((n("r1")..=n("r2")).contains(r) && (n("c1")..=n("c2")).contains(c)));
            }
            other => panic!("K0443: {other} is not followed by this test"),
        };
    }
    for (what, now) in [("the macro sees", seen), ("the window is told", told)] {
        let wrong: Vec<String> = excel("after")
            .into_iter()
            .filter_map(|(k, (want, _))| {
                let want = if want.starts_with('=') { want } else { String::new() };
                let f = now.get(&k).cloned().unwrap_or_default();
                (f != want).then(|| format!("R{}C{}: {f:?}, Excel {want:?}", k.0 + 1, k.1 + 1))
            })
            .collect();
        assert!(wrong.is_empty(), "{what}: {} formulas differ\n{}", wrong.len(), wrong.join("\n"));
    }
}
