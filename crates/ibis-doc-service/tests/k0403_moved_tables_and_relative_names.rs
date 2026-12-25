// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0403 (cells of a table moved: the table goes with them when all of it moves) and K0404 (a name with relative references is read from the cell that uses it). Design:
//! tasks/doc/test-design/K0403.md. The answers are Excel's (`test/fixtures/k0403/*.tsv`, made by `excel.ps1` there); the workbooks hold no value of a formula.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0403").join(name)
}

struct T {
    s: Service,
    dir: PathBuf,
    d: Value,
}

impl T {
    fn new(test: &str, file: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(fixture(file), dir.join("in.xlsx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut t = Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, d: Value::Null };
        t.open("in.xlsx");
        t
    }

    fn open(&mut self, name: &str) {
        self.d = self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].clone();
        self.call("xlsx_calculate_workbook", json!({}));
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = self.d.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn cell(&mut self, sheet: &str, at: &str, kind: &str) -> String {
        let r = self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": at, "kind": kind }));
        let cells = ["cells", "values", "rows"].iter().find_map(|k| r.get(k)).unwrap_or_else(|| panic!("no cells: {r}")).clone();
        match &cells[0][0] {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            v => v.to_string(),
        }
    }

    fn tables(&mut self) -> Vec<String> {
        let r = self.call("xlsx_list_tables", json!({}));
        r["tables"].as_array().unwrap().iter().map(|t| format!("{}={}!{}", t["name"].as_str().unwrap(), t["sheet"].as_str().unwrap(), t["range"].as_str().unwrap())).collect()
    }

    fn reopened(&mut self) {
        let to = self.dir.join("out.xlsx");
        let _ = std::fs::remove_file(&to);
        self.call("app_save_document", json!({ "path": to.to_string_lossy() }));
        self.call("app_close_document", json!({ "discard": true }));
        self.open("out.xlsx");
    }
}

/// Excel's state: the table with its sheet and range, its headings, and (cell, formula, text shown).
struct State {
    table: String,
    heads: Vec<String>,
    formulas: Vec<(String, String, String, String)>,
}

fn state(text: &str) -> State {
    let mut parts = text.split(" | ");
    let first = parts.next().unwrap();
    let (table, rest) = first.split_once(" filter=").unwrap();
    let heads = rest.split_once("heads=").unwrap().1.split(',').map(String::from).collect();
    let formulas = parts
        .map(|p| {
            let (at, rest) = p.split_once(' ').unwrap();
            let (sheet, cell) = at.split_once('!').unwrap();
            let (formula, shown) = rest.rsplit_once(" -> ").unwrap();
            (sheet.to_string(), cell.to_string(), formula.to_string(), shown.to_string())
        })
        .collect();
    State { table: table.into(), heads, formulas }
}

/// `列1` is the Japanese Excel's name for a heading that was emptied: the English one is as good.
fn plain(text: &str) -> String {
    text.replace("Column", "列")
}

fn differences(t: &mut T, want: &State) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut check = |what: String, now: String, want: &str| {
        if plain(&now) != plain(want) {
            wrong.push(format!("{what}: {now}, not {want}"));
        }
    };
    check("table".into(), t.tables().join(" "), &want.table);
    let (_, range) = want.table.split_once('=').unwrap();
    let (sheet, range) = range.split_once('!').unwrap();
    let start = range.split(':').next().unwrap();
    let (column, row) = start.split_at(start.find(|c: char| c.is_ascii_digit()).unwrap());
    for (i, head) in want.heads.iter().enumerate() {
        let at = format!("{}{row}", (column.as_bytes()[0] + i as u8) as char);
        check(format!("heading {at}"), t.cell(sheet, &at, "text"), head);
    }
    for (sheet, cell, formula, shown) in &want.formulas {
        check(format!("{sheet}!{cell}"), t.cell(sheet, cell, "text"), shown);
        // (The two programs write a table's own row in two ways; the formulas beside the table are compared as written.)
        if !formula.contains('@') {
            check(format!("{sheet}!{cell} formula"), t.cell(sheet, cell, "formula"), formula);
        }
    }
    wrong
}

/// Each move within a sheet of `k0403.tsv` that `pick` takes: (its name, from, to, Excel's state after it).
fn moves(pick: impl Fn(&str) -> bool) -> Vec<(String, String, String, State)> {
    let text = std::fs::read_to_string(fixture("k0403.tsv")).unwrap();
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let [name, place, after] = l.split('\t').collect::<Vec<_>>()[..] else { panic!("{l}") };
            let (from, to) = place.split_once(" -> ").unwrap();
            let ((from_sheet, from), (to_sheet, to)) = (from.split_once('!').unwrap(), to.split_once('!').unwrap());
            (from_sheet == to_sheet && pick(name)).then(|| (name.to_string(), from.to_string(), to.to_string(), state(after)))
        })
        .collect()
}

fn check_moves(test: &str, count: usize, pick: impl Fn(&str) -> bool, then: impl Fn(&mut T)) {
    let start = state(std::fs::read_to_string(fixture("k0403.tsv")).unwrap().lines().next().unwrap().split('\t').nth(2).unwrap());
    let all = moves(pick);
    assert_eq!(all.len(), count);
    let (mut wrong, mut undone) = (Vec::new(), Vec::new());
    for (i, (name, from, to, want)) in all.iter().enumerate() {
        let mut t = T::new(&format!("{test}_{i}"), "k0403.xlsx");
        assert_eq!(differences(&mut t, &start), Vec::<String>::new(), "the workbook before");
        t.call("xlsx_move_cells", json!({ "sheet": "Data", "range": from, "to": to }));
        then(&mut t);
        wrong.extend(differences(&mut t, want).into_iter().map(|d| format!("{name}: {d}")));
        // (Another heading by the move or none: one step takes all of it back.)
        let mut t = T::new(&format!("{test}_{i}"), "k0403.xlsx");
        t.call("xlsx_move_cells", json!({ "sheet": "Data", "range": from, "to": to }));
        t.call("app_undo_document", json!({}));
        undone.extend(differences(&mut t, &start).into_iter().map(|d| format!("{name}, undone: {d}")));
    }
    wrong.extend(undone);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// T01 (K0403): all of the table moved, alone or with cells around it, also over a part of its old place.
#[test]
#[ignore = "K0403: 実装待ち"]
fn k0403_t01_a_table_moved_whole_takes_its_range_along() {
    check_moves("k0403_t01", 4, |n| n.starts_with("whole"), |_| {});
}

/// T02 (K0403): the same, saved and opened again.
#[test]
#[ignore = "K0403: 実装待ち"]
fn k0403_t02_a_moved_table_is_saved_at_its_new_place() {
    check_moves("k0403_t02", 4, |n| n.starts_with("whole"), T::reopened);
}

/// T03 (K0403): a part of the table moved, or cells put over a part of it: the table stays; a heading that was emptied gets a name.
#[test]
#[ignore = "K0403: 実装待ち"]
fn k0403_t03_a_part_moved_leaves_the_table_where_it_is() {
    check_moves("k0403_t03", 8, |n| !n.starts_with("whole"), |_| {});
}

/// Excel's formulas of `k0404.tsv` after `step` (none: as the file is), by (sheet, cell): (formula, text shown).
fn names(step: Option<&str>) -> BTreeMap<(String, String), (String, String)> {
    let text = std::fs::read_to_string(fixture("k0404.tsv")).unwrap();
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        let (at, rest) = match step {
            None if matches!(p[0], "Data" | "Other") => ((p[0], p[1]), &p[2..]),
            Some(s) if p[0] == s && p[1].contains('!') && !p[1].starts_with("name ") => (p[1].split_once('!').unwrap(), &p[2..]),
            _ => continue,
        };
        out.insert((at.0.to_string(), at.1.to_string()), (rest[0].to_string(), rest[1].to_string()));
    }
    out
}

fn check_names(t: &mut T, step: Option<&str>, count: usize) {
    let all = names(step);
    assert_eq!(all.len(), count, "{step:?}");
    let mut wrong = Vec::new();
    for ((sheet, cell), (formula, shown)) in &all {
        let now = t.cell(sheet, cell, "text");
        if now != *shown {
            wrong.push(format!("{sheet}!{cell} {formula}: {now}, not {shown}"));
        }
    }
    assert!(wrong.is_empty(), "{step:?}: {} of {count} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// T04 (K0404): 13 names of relative, mixed and absolute references, each used alone and within a formula, in four rows of two sheets; one name also as a sheet's own.
#[test]
#[ignore = "K0404: 実装待ち"]
fn k0404_t04_a_names_relative_references_are_read_from_the_cell() {
    let mut t = T::new("k0404_t04", "k0404.xlsx");
    check_names(&mut t, None, 105);
}

/// T05 (K0404): the same after a cell a name reaches is changed (the formula is calculated again), and after the file is saved and opened again.
#[test]
#[ignore = "K0404: 実装待ち"]
fn k0404_t05_a_name_follows_the_cell_it_reaches() {
    let mut t = T::new("k0404_t05", "k0404.xlsx");
    t.call("xlsx_set_cells", json!({ "sheet": "Data", "range": "G3", "values": 5000 }));
    for (cell, want) in [("H3", "5000"), ("H7", "707")] {
        assert_eq!(t.cell("Data", cell, "text"), want, "{cell} after G3 is 5000");
    }
    t.call("app_undo_document", json!({}));
    check_names(&mut t, None, 105);
    t.reopened();
    check_names(&mut t, None, 105);
}

/// T06 (K0404): a row put in above, a formula copied (its name is read from the new cell), a formula moved.
#[test]
#[ignore = "K0404: 実装待ち"]
fn k0404_t06_names_after_a_row_a_copy_and_a_move() {
    let mut t = T::new("k0404_t06", "k0404.xlsx");
    t.call("xlsx_insert_rows", json!({ "sheet": "Data", "at": 2, "count": 1 }));
    check_names(&mut t, Some("row inserted at 2"), 105);
    t.call("xlsx_copy_cells", json!({ "sheet": "Data", "range": "H4", "to": "H11" }));
    check_names(&mut t, Some("then H4 copied to H11"), 106);
    t.call("xlsx_move_cells", json!({ "sheet": "Data", "range": "H4", "to": "W11" }));
    check_names(&mut t, Some("then H4 moved to J11"), 106);
}
