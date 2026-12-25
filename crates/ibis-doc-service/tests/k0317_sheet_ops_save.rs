// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0317 (design: tasks/doc/test-design/K0317.md): whatever is done to the sheets, in whatever order, the workbook is saved and is the same when it is opened again. Every two and every three of the
//! eight operations, by the commands.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Add,
    Delete,
    Rename,
    Move,
    Copy,
    Cell,
    Hide,
    Show,
}

const OPS: [Op; 8] = [Op::Add, Op::Delete, Op::Rename, Op::Move, Op::Copy, Op::Cell, Op::Hide, Op::Show];

/// Which shown sheet an operation is done to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Aim {
    /// The same sheet of the file, as long as it is shown (the reported order: a sheet added, a cell of an old sheet changed, that sheet hidden).
    Old,
    /// The sheet made last (added, copied or shown again), else the sheet of the file.
    New,
    /// Another sheet each time.
    Turn,
}

struct T {
    s: Service,
    dir: PathBuf,
}

/// A workbook as the commands read it: the sheets in order with their states, and the cells of the sheets (`None`: hidden, not read).
type Book = Vec<(String, String, Option<Value>)>;

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets/hidden.xlsx"), dir.join("base.xlsx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        self.s.call(tool, &args).map_err(|e| format!("{tool} {args}: {e}"))
    }

    fn open(&mut self, name: &str) -> Result<String, String> {
        Ok(self.call("app_open_document", json!({ "path": self.dir.join(name).to_string_lossy() }))?["document_id"].as_str().unwrap().to_string())
    }

    fn close(&mut self, x: &str) {
        let _ = self.call("app_close_document", json!({ "document_id": x, "discard": true }));
    }

    fn sheets(&mut self, x: &str) -> Result<Vec<(String, String)>, String> {
        let list = self.call("xlsx_list_sheets", json!({ "document_id": x }))?;
        Ok(list["sheets"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap().to_string(), s["state"].as_str().unwrap().to_string())).collect())
    }

    fn cells(&mut self, x: &str, sheet: &str) -> Result<Value, String> {
        let mut both = Vec::new();
        for kind in ["value", "formula"] {
            both.push(self.call("xlsx_get_cells", json!({ "document_id": x, "sheet": sheet, "range": "A1:G12", "kind": kind }))?["rows"].clone());
        }
        Ok(Value::Array(both))
    }

    fn book(&mut self, x: &str) -> Result<Book, String> {
        let sheets = self.sheets(x)?;
        sheets.into_iter().map(|(name, state)| Ok((name.clone(), state.clone(), if state == "visible" { Some(self.cells(x, &name)?) } else { None }))).collect()
    }

    /// Saves, opens the file again: its sheets are `book`, and what is on a sheet hidden meanwhile is `hidden` (read after it is shown again in the opened file).
    fn saved_is(&mut self, x: &str, file: &str, book: &Book, hidden: &BTreeMap<String, Value>) -> Result<(), String> {
        self.call("app_save_document", json!({ "document_id": x, "path": self.dir.join(file).to_string_lossy(), "overwrite": "force" }))?;
        let y = self.open(file)?;
        let result = (|| {
            let read = self.book(&y)?;
            if &read != book {
                return Err(format!("opened again:\n  {read:?}\nnot\n  {book:?}"));
            }
            for (name, cells) in hidden {
                self.call("xlsx_show_sheet", json!({ "document_id": y, "sheet": name }))?;
                let read = self.cells(&y, name)?;
                if &read != cells {
                    return Err(format!("the hidden sheet {name} opened again: {read} not {cells}"));
                }
            }
            Ok(())
        })();
        self.close(&y);
        result
    }

    fn aim(&mut self, x: &str, aim: Aim, step: usize, newest: &Option<String>) -> Result<String, String> {
        // `Front` (its formulas and its chart look at the others) is left to itself while another sheet is shown.
        let shown: Vec<String> = self.sheets(x)?.into_iter().filter(|s| s.1 == "visible").map(|s| s.0).collect();
        let others: Vec<String> = shown.iter().filter(|n| *n != "Front").cloned().collect();
        if aim == Aim::New && let Some(n) = newest.as_ref().filter(|n| others.contains(n)) {
            return Ok(n.clone());
        }
        Ok(match (others.is_empty(), aim) {
            (true, _) => shown[0].clone(),
            (_, Aim::Turn) => others[step % others.len()].clone(),
            _ => others[0].clone(),
        })
    }

    /// Does `op` as step `step` (`false`: there is nothing to do, no sheet is hidden); the cells of the sheets hidden are kept in `hidden`.
    fn step(&mut self, x: &str, op: Op, aim: Aim, step: usize, newest: &mut Option<String>, hidden: &mut BTreeMap<String, Value>) -> Result<bool, String> {
        let sheet = self.aim(x, aim, step, newest)?;
        let before = self.sheets(x)?;
        let at = |list: &[(String, String)], n: &str| list.iter().position(|s| s.0 == n);
        // The last shown sheet is not deleted or hidden (the rule as it is, design 3 "端の場合"; xlsx_b.rs sees the refusal): nothing to do.
        if matches!(op, Op::Delete | Op::Hide) && before.iter().filter(|s| s.1 == "visible").count() <= 1 {
            return Ok(false);
        }
        match op {
            Op::Add => {
                let name = format!("Added{step}");
                self.call("xlsx_add_sheet", json!({ "document_id": x, "name": name }))?;
                let ok = at(&self.sheets(x)?, &name).is_some();
                self.expect(ok, "the sheet is added")?;
                *newest = Some(name);
            }
            Op::Delete => {
                self.call("xlsx_delete_sheet", json!({ "document_id": x, "sheet": sheet }))?;
                let after = self.sheets(x)?;
                self.expect(at(&after, &sheet).is_none() && after.len() + 1 == before.len(), "the sheet is deleted")?;
            }
            Op::Rename => {
                let name = format!("Named {step}");
                self.call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": sheet, "name": name }))?;
                let after = self.sheets(x)?;
                self.expect(at(&after, &name) == at(&before, &sheet), "the sheet has the new name in its place")?;
                if newest.as_ref() == Some(&sheet) {
                    *newest = Some(name);
                }
            }
            Op::Move => {
                // To the other end of the shown sheets.
                let shown: Vec<_> = before.iter().filter(|s| s.1 == "visible").collect();
                let to = if shown[0].0 == sheet { shown.len() - 1 } else { 0 };
                self.call("xlsx_move_sheet", json!({ "document_id": x, "sheet": sheet, "index": to }))?;
                let after = self.sheets(x)?;
                let shown: Vec<_> = after.iter().filter(|s| s.1 == "visible").collect();
                self.expect(shown[to].0 == sheet, "the sheet is where it is moved to")?;
            }
            Op::Copy => {
                let name = format!("Copied{step}");
                let cells = self.cells(x, &sheet)?;
                self.call("xlsx_copy_sheet", json!({ "document_id": x, "sheet": sheet, "name": name }))?;
                let copy = self.cells(x, &name)?;
                self.expect(copy == cells, "the copy has the cells")?;
                *newest = Some(name);
            }
            Op::Cell => {
                // A number changed (E1 is its sum), a new cell, and a formula to another sheet.
                self.call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "B2:B2", "values": [[1000 + step]] }))?;
                let read = self.call("xlsx_get_cells", json!({ "document_id": x, "sheet": sheet, "range": "B2" }))?["rows"][0][0].as_f64();
                self.expect(read == Some((1000 + step) as f64), "the cell is changed")?;
            }
            Op::Hide => {
                let cells = self.cells(x, &sheet)?;
                self.call("xlsx_hide_sheet", json!({ "document_id": x, "sheet": sheet }))?;
                let after = self.sheets(x)?;
                self.expect(after[at(&before, &sheet).unwrap()] == (sheet.clone(), "hidden".to_string()), "the sheet is hidden in its place")?;
                hidden.insert(sheet, cells);
            }
            Op::Show => {
                // The sheet hidden last, else the one the file has hidden.
                let name = before.iter().rev().find(|s| s.1 == "hidden" && hidden.contains_key(&s.0)).or_else(|| before.iter().find(|s| s.1 == "hidden")).map(|s| s.0.clone());
                let Some(name) = name else { return Ok(false) };
                self.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": name }))?;
                if let Some(cells) = hidden.remove(&name) {
                    // A cell of a formula to a sheet changed or deleted meanwhile may have another value; its own are the same.
                    let read = self.cells(x, &name)?;
                    self.expect(read == cells, "the sheet shown again has its cells")?;
                }
                *newest = Some(name);
            }
        }
        Ok(true)
    }

    fn expect(&mut self, ok: bool, what: &str) -> Result<(), String> {
        if ok { Ok(()) } else { Err(what.to_string()) }
    }

    /// The operations one after another, saved and read again. `every`: saved after each of them too, and after undoing and doing again all of them.
    fn run(&mut self, ops: &[Op], aim: Aim, every: bool) -> Result<(), String> {
        let file = format!("{ops:?}-{aim:?}.xlsx").replace(['[', ']', ',', ' '], "-");
        let x = self.open("base.xlsx")?;
        let result = (|| {
            let base = self.book(&x)?;
            let (mut newest, mut hidden, mut steps) = (None, BTreeMap::new(), 0u64);
            for (i, op) in ops.iter().enumerate() {
                steps += u64::from(self.step(&x, *op, aim, i, &mut newest, &mut hidden).map_err(|e| format!("step {}: {e}", i + 1))?);
                if every {
                    let book = self.book(&x)?;
                    self.saved_is(&x, &format!("part{i}-{file}"), &book, &hidden).map_err(|e| format!("saved after step {}: {e}", i + 1))?;
                }
            }
            let done = self.book(&x)?;
            self.saved_is(&x, &file, &done, &hidden).map_err(|e| format!("saved: {e}"))?;
            if every && steps > 0 {
                let n = self.call("app_undo_document", json!({ "document_id": x, "count": steps }))?["undone"].as_u64();
                let ok = n == Some(steps) && self.book(&x)? == base;
                self.expect(ok, "undone: the workbook of the file")?;
                self.saved_is(&x, &format!("undone-{file}"), &base, &BTreeMap::new()).map_err(|e| format!("saved after undo: {e}"))?;
                self.call("app_redo_document", json!({ "document_id": x, "count": steps }))?;
                let ok = self.book(&x)? == done;
                self.expect(ok, "done again: as before the undo")?;
                self.saved_is(&x, &format!("redone-{file}"), &done, &hidden).map_err(|e| format!("saved after redo: {e}"))?;
            }
            Ok(())
        })();
        self.close(&x);
        if std::env::var_os("K0317_KEEP").is_none() {
            for part in ["", "part0-", "part1-", "part2-", "undone-", "redone-"] {
                let _ = std::fs::remove_file(self.dir.join(format!("{part}{file}")));
            }
        }
        result
    }
}

/// The orders that meet a fault found by these tests that is not K0317's, each run by its own test (ignored with the fault's name), and left out of T02 and T03:
/// a sheet moved twice (K0318: the place a command takes counts the shown sheets only), a sheet shown and then deleted (K0328: a formula that sees the deleted
/// sheet through a name is not calculated again; the 12-18 build does the same).
fn known(ops: &[Op]) -> Option<&'static str> {
    if ops.iter().filter(|o| matches!(o, Op::Move)).count() >= 2 {
        return Some("K0318");
    }
    let shown = ops.iter().position(|o| matches!(o, Op::Show));
    if shown.is_some_and(|i| ops[i..].iter().any(|o| matches!(o, Op::Delete))) {
        return Some("K0328");
    }
    None
}

fn all_of(test: &str, sequences: Vec<Vec<Op>>, every: bool) {
    let mut t = T::new(test);
    let (mut run, mut failed) = (0, Vec::new());
    for ops in &sequences {
        for aim in [Aim::Old, Aim::New, Aim::Turn] {
            run += 1;
            if let Err(e) = t.run(ops, aim, every) {
                failed.push(format!("{ops:?} ({aim:?}): {}", e.chars().take(500).collect::<String>()));
            }
        }
    }
    assert!(failed.is_empty(), "{} of {run} failed:\n{}", failed.len(), failed.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// T01: the reported order.
#[test]
fn k0317_t01_a_sheet_added_a_cell_of_an_old_sheet_changed_and_that_sheet_hidden_is_saved() {
    let mut t = T::new("k0317_t01");
    t.run(&[Op::Add, Op::Cell, Op::Hide], Aim::Old, true).unwrap();
}

/// T02: each operation alone (8) and every two (64), saved after each, undone and done again.
#[test]
fn k0317_t02_every_two_operations_are_saved_undone_and_done_again() {
    let mut all: Vec<Vec<Op>> = OPS.iter().map(|a| vec![*a]).collect();
    all.extend(OPS.iter().flat_map(|a| OPS.iter().map(move |b| vec![*a, *b])));
    all_of("k0317_t02", all.into_iter().filter(|o| known(o).is_none()).collect(), true);
}

/// T03: every three (512), saved at the end.
#[test]
fn k0317_t03_every_three_operations_are_saved() {
    all_of("k0317_t03", three().into_iter().filter(|o| known(o).is_none()).collect(), false);
}

fn three() -> Vec<Vec<Op>> {
    OPS.iter().flat_map(|a| OPS.iter().flat_map(move |b| OPS.iter().map(move |c| vec![*a, *b, *c]))).collect()
}

/// The orders of T02 and T03 left out for K0318 (a sheet moved twice).
#[test]
#[ignore = "K0318: the place xlsx_move_sheet takes counts the shown sheets only"]
fn k0317_known_k0318_a_sheet_moved_twice() {
    let two: Vec<Vec<Op>> = OPS.iter().flat_map(|a| OPS.iter().map(move |b| vec![*a, *b])).collect();
    all_of("k0317_known_k0318", two.into_iter().chain(three()).filter(|o| known(o) == Some("K0318")).collect(), false);
}

/// The orders of T02 and T03 left out for the formula through a name that is not calculated again after its sheet is deleted.
#[test]
fn k0317_known_k0328_a_sheet_shown_then_deleted() {
    let two: Vec<Vec<Op>> = OPS.iter().flat_map(|a| OPS.iter().map(move |b| vec![*a, *b])).collect();
    all_of("k0317_known_k0328", two.into_iter().chain(three()).filter(|o| known(o) == Some("K0328")).collect(), false);
}

/// What is changed on the old sheet besides its cells, before it is hidden (the arguments besides the sheet).
fn other_changes() -> Vec<(&'static str, Value)> {
    vec![
        ("xlsx_set_size", json!({ "axis": "column", "at": "B", "size": 90 })),
        ("xlsx_set_size", json!({ "axis": "row", "at": 2, "size": 40 })),
        ("xlsx_hide_rows", json!({ "at": 3 })),
        ("xlsx_hide_columns", json!({ "at": "C" })),
        ("xlsx_insert_rows", json!({ "at": 2 })),
        ("xlsx_delete_columns", json!({ "at": "A" })),
        ("xlsx_set_format", json!({ "range": "A1:C1", "bold": true, "fill": "#FFFF00", "number_format": "0.00" })),
        ("xlsx_set_borders", json!({ "range": "A1:C5", "edges": ["outline"], "style": "thin" })),
        ("xlsx_merge_cells", json!({ "range": "A7:B8" })),
        ("xlsx_add_conditional_format", json!({ "range": "B2:B5", "rule": { "type": "duplicate" }, "format": { "fill": "#FF0000" } })),
        ("xlsx_set_validation", json!({ "range": "A7", "kind": "list", "items": ["a", "b"] })),
        ("xlsx_add_comment", json!({ "cell": "A4", "text": "new" })),
        ("xlsx_set_hyperlink", json!({ "range": "A3", "url": "https://example.org/" })),
        ("xlsx_insert_shape", json!({ "kind": "rect", "frame": { "x": 10, "y": 100, "width": 60, "height": 30 } })),
        ("xlsx_insert_chart", json!({ "kind": "column", "data_range": "A1:B5" })),
        ("xlsx_set_auto_filter", json!({ "range": "A1:B5" })),
        ("xlsx_set_table", json!({ "range": "A1:B5", "name": "Fruit" })),
        ("xlsx_set_page_setup", json!({ "orientation": "landscape" })),
        ("xlsx_set_sheet_view", json!({ "tab_color": "#00AA00" })),
        ("xlsx_set_sheet_view", json!({ "zoom": 150, "gridlines": false })),
        ("xlsx_set_freeze_panes", json!({ "cell": "B2" })),
        ("xlsx_set_protection", json!({ "value": true })),
    ]
}

/// `value` without the ids, which differ from document to document, and `state`, the mark of the version that every save and opening gives anew (K0317 T04).
fn plain(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(k, _)| !matches!(k.as_str(), "document_id" | "revision" | "state" | "shape" | "shape_id" | "chart" | "id"))
                // What the file has for what is not given (K0331): a validation's operator is `between` (ECMA-376 18.18.20, the default), and a
                // comment with no author is written with the author "Author" (an author is required, save/xlsx.rs).
                .map(|(k, v)| match (k.as_str(), &v) {
                    ("operator", Value::Null) => (k, json!("between")),
                    ("author", Value::String(a)) if a.is_empty() => (k, json!("Author")),
                    _ => (k, plain(v)),
                })
                .collect(),
        ),
        Value::Array(list) => Value::Array(list.into_iter().map(plain).collect()),
        v => v,
    }
}

impl T {
    /// All that is read of one shown sheet.
    fn dump(&mut self, x: &str, sheet: &str) -> Result<Vec<(String, Value)>, String> {
        let list = self.call("xlsx_list_sheets", json!({ "document_id": x }))?;
        let entry = list["sheets"].as_array().unwrap().iter().find(|s| s["name"] == sheet).cloned().unwrap_or_default();
        let mut out = vec![("xlsx_list_sheets".to_string(), plain(entry))];
        for tool in
            ["xlsx_get_used_range", "xlsx_get_page_setup", "xlsx_get_sheet_view", "xlsx_list_charts", "xlsx_list_comments", "xlsx_list_conditional_formats", "xlsx_list_hyperlinks", "xlsx_list_tables", "xlsx_list_validations"]
        {
            out.push((tool.to_string(), plain(self.call(tool, json!({ "document_id": x, "sheet": sheet }))?)));
        }
        for kind in ["value", "formula", "format"] {
            out.push((format!("cells: {kind}"), plain(self.call("xlsx_get_cells", json!({ "document_id": x, "sheet": sheet, "range": "A1:J14", "kind": kind }))?)));
        }
        Ok(out)
    }

    /// A sheet added or not (`add`), `tool` done to the old sheet `Two`, that sheet hidden, saved. `Ok(None)`: the change is in the file. `Ok(Some(code))`: a command or the save refused, and said so.
    /// `Err`: the file was written without the change.
    fn other_change(&mut self, add: bool, tool: &str, args: &Value, file: &str) -> Result<Option<String>, String> {
        let x = self.open("base.xlsx")?;
        let result = (|| {
            if add {
                self.call("xlsx_add_sheet", json!({ "document_id": x, "name": "Added" }))?;
            }
            let base = self.dump(&x, "Two")?;
            let mut args = args.clone();
            args["document_id"] = json!(x);
            args["sheet"] = json!("Two");
            self.call(tool, args)?;
            let changed = self.dump(&x, "Two")?;
            // (No read of the service gives a shape: its change is looked for in the saved file.)
            if tool != "xlsx_insert_shape" {
                self.expect(changed != base, "the change is read")?;
            }
            for (tool, args) in [("xlsx_hide_sheet", json!({ "document_id": x, "sheet": "Two" })), ("app_save_document", json!({ "document_id": x, "path": self.dir.join(file).to_string_lossy(), "overwrite": "force" }))] {
                if let Err(e) = self.s.call(tool, &args) {
                    if e.message.trim().is_empty() || self.dir.join(file).exists() {
                        return Err(format!("{tool} refused without saying why, or left a file: {e}"));
                    }
                    return Ok(Some(format!("{tool}: {e}")));
                }
            }
            let y = self.open(file)?;
            let read = (|| {
                self.call("xlsx_show_sheet", json!({ "document_id": y, "sheet": "Two" }))?;
                self.dump(&y, "Two")
            })();
            self.close(&y);
            if let Some((a, b)) = read?.iter().zip(&changed).find(|(a, b)| a != b) {
                return Err(format!("lost without a word: {}: {}, not {}", a.0, a.1, b.1).chars().take(500).collect());
            }
            if tool == "xlsx_insert_shape" {
                self.expect(self.drawings(file) > self.drawings("base.xlsx"), "the shape is in the file")?;
            }
            Ok(None)
        })();
        self.close(&x);
        result
    }

    /// How often the package names a drawing part (`xl/drawings/drawing…`; the names of the parts are not packed).
    fn drawings(&self, file: &str) -> usize {
        let name = b"xl/drawings/drawing";
        std::fs::read(self.dir.join(file)).unwrap().windows(name.len()).filter(|w| w == name).count()
    }
}

/// T04: anything else changed on the old sheet before it is hidden (sizes, formats, merged cells, conditional formats, validation, comments, shapes, charts, the page, the colour, the protection), with a sheet
/// added before and without: it is in the saved file, or the command or the save refuses and says so. Never a file without the change.
#[test]
fn k0317_t04_other_changes_before_the_sheet_is_hidden_are_saved_or_refused() {
    t04(None);
}

/// The changes of T04 that meet a known fault, each run by its own ignored test: no read of the service gives a column's width, a row's height or a merged range
/// (K0316); a sheet hidden in the file is read with its cells and comments only, so its validations, links, tables, tab colour and comment authors are not read
/// again (K0331: written to the file, not read back).
fn known_t04(tool: &str, args: &Value) -> Option<&'static str> {
    match tool {
        "xlsx_set_size" | "xlsx_merge_cells" => Some("K0316"),
        "xlsx_set_validation" | "xlsx_add_comment" | "xlsx_set_hyperlink" | "xlsx_set_table" => Some("K0331"),
        "xlsx_set_sheet_view" if args.get("tab_color").is_some() => Some("K0331"),
        _ => None,
    }
}

#[test]
#[ignore = "K0316: no read gives a column's width, a row's height or a merged range"]
fn k0317_t04_known_k0316_sizes_and_merges() {
    t04(Some("K0316"));
}

#[test]
fn k0317_t04_known_k0331_what_a_hidden_sheet_is_not_read_with() {
    t04(Some("K0331"));
}

/// T04 with the changes `known_t04` gives `known` (`None`: the others).
fn t04(known: Option<&str>) {
    let mut t = T::new(&format!("k0317_t04{}", known.map_or(String::new(), |k| format!("_{k}"))));
    let (mut failed, mut refused) = (Vec::new(), Vec::new());
    for add in [true, false] {
        for (i, (tool, args)) in other_changes().into_iter().enumerate() {
            if known_t04(tool, &args) != known {
                continue;
            }
            match t.other_change(add, tool, &args, &format!("t04-{add}-{i}.xlsx")) {
                Ok(None) => {}
                Ok(Some(e)) => refused.push(format!("{tool} {args} (added: {add}): {e}")),
                Err(e) => failed.push(format!("{tool} {args} (added: {add}): {e}")),
            }
        }
    }
    // For the report: what is refused is listed there (a refusal is allowed, a loss is not).
    println!("refused {}:\n{}", refused.len(), refused.join("\n"));
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}
