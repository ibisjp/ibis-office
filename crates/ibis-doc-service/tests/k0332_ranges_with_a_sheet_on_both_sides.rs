// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0332 (design: tasks/doc/test-design/K0332.md, T01-T03, T07): `Data!A2:Data!B4`, a range with a sheet on both sides, and its neighbours (on one side, two different sheets, 3-D, quoted, a range operator between a
//! reference and a function or a name): each entered, copied, sorted, moved, and the sheets it names changed. The answers are Excel's (`test/fixtures/k0332/excel.tsv`, made by `excel.ps1` there).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

const FIRST: usize = 5;
const SHEETS: [&str; 6] = ["Data", "My Data", "Other", "売上", "S1", "Calc"];

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0332").join(name)).unwrap().replace("\r\n", "\n")
}

fn formulas() -> Vec<(String, String)> {
    fixture("formulas.tsv").lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Excel's: by operation, the cells (place, the formula's name, formula, value) and the names' formulas.
#[derive(Default)]
struct Answer {
    cells: Vec<(String, String, String, String)>,
    names: Vec<(String, String)>,
}

fn answers() -> HashMap<String, Answer> {
    let mut out: HashMap<String, Answer> = HashMap::new();
    for line in fixture("excel.tsv").lines() {
        let p: Vec<&str> = line.split('\t').collect();
        let answer = out.entry(p[0].to_string()).or_default();
        if let Some(name) = p[1].strip_prefix("name:") {
            answer.names.push((name.to_string(), p[3].to_string()));
        } else if !p[1].starts_with("held:") && !p[3].is_empty() {
            // Without a formula: Excel does not take the text at all.
            answer.cells.push((p[2].to_string(), p[1].to_string(), p[3].to_string(), p[4].to_string()));
        }
    }
    out
}

struct T {
    s: Service,
    dir: PathBuf,
    x: String,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::write(dir.join("blank.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, x: String::new() }
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Result<Value, String> {
        args["document_id"] = json!(self.x);
        self.s.call(tool, &args).map_err(|e| format!("{tool} {args}: {e}"))
    }

    fn open(&mut self, name: &str) {
        let opened = self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap();
        self.x = opened["document_id"].as_str().unwrap().to_string();
    }

    /// The workbook `excel.ps1` makes, with the formulas in F5 and down. Returns those not taken.
    fn book(&mut self) -> Vec<String> {
        if !self.x.is_empty() {
            let _ = self.call("app_close_document", json!({ "discard": true }));
        }
        self.open("blank.xlsx");
        let first = self.call("xlsx_list_sheets", json!({})).unwrap()["sheets"][0]["name"].as_str().unwrap().to_string();
        self.call("xlsx_rename_sheet", json!({ "sheet": first, "name": SHEETS[0] })).unwrap();
        for (i, sheet) in SHEETS.iter().enumerate() {
            if i > 0 {
                self.call("xlsx_add_sheet", json!({ "name": sheet, "index": i })).unwrap();
            }
            let (range, rows, columns) = if i < 5 { ("A1:D12", 1..=12, 1..=4) } else { ("B1:D4", 1..=4, 2..=4) };
            let values: Vec<Vec<usize>> = rows.map(|r| columns.clone().map(|c| (i + 1) * 1000 + r * 10 + c).collect()).collect();
            self.call("xlsx_set_cells", json!({ "sheet": sheet, "range": range, "values": values })).unwrap();
        }
        for (name, refers_to) in [("Begin", "=Data!$A$2"), ("Finish", "=Data!$B$4"), ("Both", "=Data!$A$2:Data!$B$4")] {
            self.call("xlsx_add_name", json!({ "name": name, "refers_to": refers_to })).unwrap();
        }
        let mut refused = Vec::new();
        for (i, (name, formula)) in formulas().iter().enumerate() {
            let row = FIRST + i;
            self.call("xlsx_set_cells", json!({ "sheet": "Calc", "range": format!("A{row}"), "values": i + 1 })).unwrap();
            if let Err(e) = self.call("xlsx_set_cells", json!({ "sheet": "Calc", "range": format!("F{row}"), "values": formula })) {
                refused.push(format!("{name}: {e}"));
            }
        }
        refused
    }

    /// (formula, value) of every cell that has a formula.
    fn cells(&mut self) -> BTreeMap<String, (String, String)> {
        let sheets: Vec<String> = self.call("xlsx_list_sheets", json!({})).unwrap()["sheets"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect();
        let mut out = BTreeMap::new();
        for sheet in sheets {
            let mut read = |kind: &str| self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": "F1:J90", "kind": kind })).unwrap()["rows"].clone();
            let (formulas, values) = (read("formula"), read("value"));
            for (r, row) in formulas.as_array().unwrap().iter().enumerate() {
                for (c, formula) in row.as_array().unwrap().iter().enumerate() {
                    if let Some(formula) = formula.as_str().filter(|f| f.starts_with('=')) {
                        out.insert(format!("{sheet}!{}{}", (b'F' + c as u8) as char, r + 1), (formula.to_string(), shown(&values[r][c])));
                    }
                }
            }
        }
        out
    }
}

/// A value as `excel.ps1` writes it.
fn shown(value: &Value) -> String {
    match value {
        Value::Number(n) => format!("{}", n.as_f64().unwrap()),
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("error").and_then(Value::as_str) {
            Some("Ref") => "#REF!",
            Some("Name") => "#NAME?",
            Some("Value") => "#VALUE!",
            Some("Null") => "#NULL!",
            Some("Num") => "#NUM!",
            Some("NA") => "#N/A",
            Some("Div0") => "#DIV/0!",
            _ => "?",
        }
        .to_string(),
        other => other.to_string(),
    }
}

/// The formula without what does not count: the spaces outside texts and quoted names, the quotes of a name that has no `$`, `:`, `!` or space, and upper and lower case.
fn plain(formula: &str) -> String {
    let (mut out, mut chars) = (String::new(), formula.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' => {
                let mut word = String::new();
                while let Some(d) = chars.next() {
                    if d == c {
                        if chars.peek() != Some(&c) {
                            break;
                        }
                        chars.next();
                    }
                    word.push(d);
                }
                if c == '\'' && !word.contains(['$', ':', '!', ' ', '\'']) { out.push_str(&word.to_lowercase()) } else { out.push_str(&format!("{c}{word}{c}")) }
            }
            // The space of an intersection stays: `C4 Data!B3`.
            ' ' if out.ends_with(|p: char| p.is_ascii_alphanumeric()) && chars.peek().is_some_and(|n| n.is_alphabetic()) => out.push(' '),
            ' ' => {}
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// The operations of `excel.ps1`. (Filling is the window's, `ibis-office-xlsx` fill.rs: it writes `formula::shift` of the source as copying does, so a copy one column to the right stands for it.)
fn operations(last: usize) -> Vec<(&'static str, &'static str, Value)> {
    let block = format!("F{FIRST}:F{last}");
    vec![
        ("copied", "xlsx_copy_cells", json!({ "sheet": "Calc", "range": block, "to": "G6" })),
        ("filled", "xlsx_copy_cells", json!({ "sheet": "Calc", "range": block, "to": format!("G{FIRST}") })),
        ("copied-to-another-sheet", "xlsx_copy_cells", json!({ "sheet": "Calc", "range": block, "to": "J9", "to_sheet": "Other" })),
        ("copied-past-the-edge", "xlsx_copy_cells", json!({ "sheet": "Calc", "range": block, "to": "H2" })),
        ("sorted", "xlsx_sort_range", json!({ "sheet": "Calc", "range": format!("A{FIRST}:F{last}"), "keys": [{ "column": "A", "order": "descending" }] })),
        ("row-inserted", "xlsx_insert_rows", json!({ "sheet": "Data", "at": 3 })),
        ("column-inserted", "xlsx_insert_columns", json!({ "sheet": "Data", "at": "B" })),
        ("row-deleted", "xlsx_delete_rows", json!({ "sheet": "Data", "at": 3 })),
        ("rows-deleted", "xlsx_delete_rows", json!({ "sheet": "Data", "at": 2, "count": 3 })),
        ("column-deleted", "xlsx_delete_columns", json!({ "sheet": "Data", "at": "A" })),
        ("row-inserted-in-own-sheet", "xlsx_insert_rows", json!({ "sheet": "Calc", "at": 3 })),
        ("cells-moved", "xlsx_move_cells", json!({ "sheet": "Data", "range": "A2:B4", "to": "H2" })),
        ("formulas-moved", "xlsx_move_cells", json!({ "sheet": "Calc", "range": block, "to": "J20" })),
        ("sheet-renamed", "xlsx_rename_sheet", json!({ "sheet": "Data", "name": "New Data" })),
        ("quoted-sheet-renamed", "xlsx_rename_sheet", json!({ "sheet": "My Data", "name": "Plain" })),
        ("sheet-renamed-like-a-cell", "xlsx_rename_sheet", json!({ "sheet": "Data", "name": "AB12" })),
        ("own-sheet-renamed", "xlsx_rename_sheet", json!({ "sheet": "Calc", "name": "Calc 2" })),
        ("sheet-deleted", "xlsx_delete_sheet", json!({ "sheet": "Data" })),
        ("end-sheet-deleted", "xlsx_delete_sheet", json!({ "sheet": "Other" })),
    ]
}

/// What differs from Excel: the values, and the formulas.
fn against_excel(t: &mut T, op: &str, answer: &Answer) -> Vec<String> {
    let cells = t.cells();
    let mut wrong = Vec::new();
    for (place, name, formula, value) in &answer.cells {
        let (now, calculated) = cells.get(place).cloned().unwrap_or_default();
        // A deleted sheet: `#REF!A2`, `#REF!` and `Data!#REF!` say the same.
        let same = if op.ends_with("sheet-deleted") && formula.contains("#REF!") { now.contains("#REF!") } else { plain(&now) == plain(formula) };
        // `Data!A:Data!B` (two names, #NAME?) of a sheet that is gone: Excel shows a sheet name it made up (`Sheet20!A`). The value counts.
        let same = same || op == "sheet-deleted" && name == "same-columns";
        // The other book is open in Excel only: the formula counts.
        if !same || (&calculated != value && !name.starts_with("other-book")) {
            wrong.push(format!("{op} / {name} at {place}: {now} is {calculated}; Excel's {formula} is {value}"));
        }
    }
    let names = t.call("xlsx_list_names", json!({})).unwrap()["names"].clone();
    for (name, refers_to) in &answer.names {
        let now = names.as_array().unwrap().iter().find(|n| n["name"] == *name).and_then(|n| n["refers_to"].as_str()).unwrap_or("").to_string();
        let same = if op == "sheet-deleted" { now.contains("#REF!") } else { plain(now.trim_start_matches('=')) == plain(refers_to.trim_start_matches('=')) };
        if !same {
            wrong.push(format!("{op} / the name {name}: {now}; Excel's {refers_to}"));
        }
    }
    wrong
}

/// T01: every formula as entered.
#[test]
fn k0332_t01_a_range_with_a_sheet_on_both_sides_calculates_as_in_excel() {
    let mut t = T::new("k0332_t01");
    let refused = t.book();
    let wrong = against_excel(&mut t, "entered", &answers()["entered"]);
    // Those Excel refuses typed; a file with them does not open in Excel.
    let names: Vec<&str> = refused.iter().filter_map(|r| r.split_once(':').map(|(name, _)| name)).collect();
    assert_eq!(names, ["same-columns-fixed", "same-rows"], "not taken: {refused:#?}");
    assert!(wrong.is_empty(), "{} differ from Excel:\n{}", wrong.len(), wrong.join("\n"));
}

/// What fails for reasons of its own (T07): sorting moves the references to other sheets, and a 3-D reference loses its end sheet.
fn apart(op: &str, name: &str) -> bool {
    op == "sorted" || (op.ends_with("sheet-deleted") && name.starts_with("three-d"))
}

/// After each operation; undone it is as entered. Only what `of` says.
fn after_operations(test: &str, of: fn(&str, &str) -> bool) {
    let mut t = T::new(test);
    let (mut answers, last) = (answers(), FIRST + formulas().len() - 1);
    let (mut wrong, mut compared) = (Vec::new(), 0);
    for (op, tool, args) in operations(last) {
        let answer = answers.get_mut(op).unwrap();
        answer.cells.retain(|c| of(op, &c.1));
        if answer.cells.is_empty() {
            continue;
        }
        compared += answer.cells.len();
        t.book();
        let entered = t.cells();
        t.call(tool, args).unwrap();
        wrong.extend(against_excel(&mut t, op, answer));
        t.call("app_undo_document", json!({})).unwrap();
        if t.cells() != entered {
            wrong.push(format!("{op}: undone, the formulas are not as entered"));
        }
    }
    assert!(wrong.is_empty(), "{} of {compared} differ from Excel:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02.
#[test]
fn k0332_t02_after_an_operation_the_formulas_are_excels_and_undone_they_are_as_entered() {
    after_operations("k0332_t02", |op, name| !apart(op, name));
}

/// T07.
#[test]
fn k0332_t07_sorted_or_the_end_sheet_of_a_3d_reference_deleted_the_formulas_are_excels() {
    after_operations("k0332_t07", apart);
}

/// T03: saved after each operation and opened again: the formulas and the values are the same. (The files, `target/doc-service-tests/k0332_t03/*.xlsx`, are those Excel opens in E01.)
#[test]
fn k0332_t03_saved_and_opened_again_the_formulas_are_the_same() {
    let mut t = T::new("k0332_t03");
    let last = FIRST + formulas().len() - 1;
    let mut wrong = Vec::new();
    for (op, tool, args) in std::iter::once(("entered", "xlsx_calculate_workbook", json!({}))).chain(operations(last)) {
        t.book();
        // A new link to another book is not saved (its own message): without those formulas.
        for (i, (name, _)) in formulas().iter().enumerate().filter(|(_, (name, _))| name.starts_with("other-book")) {
            let place = format!("F{}", FIRST + i);
            t.call("xlsx_clear_cells", json!({ "sheet": "Calc", "range": place, "what": "contents" })).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        t.call(tool, args).unwrap();
        let before = t.cells();
        let file = format!("{op}.xlsx");
        let path = t.dir.join(&file);
        t.call("app_save_document", json!({ "path": path.to_string_lossy() })).unwrap();
        t.call("app_close_document", json!({ "discard": true })).unwrap();
        t.open(&file);
        t.call("xlsx_calculate_workbook", json!({})).unwrap();
        let after = t.cells();
        for (place, was) in &before {
            if after.get(place) != Some(was) {
                wrong.push(format!("{op} {place}: {was:?} is {:?} in the file", after.get(place)));
            }
        }
        if after.len() != before.len() {
            wrong.push(format!("{op}: {} formulas, {} in the file", before.len(), after.len()));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}
