// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0407: whether the values kept in a workbook are shown as they are, or calculated when it is opened. Design: tasks/doc/test-design/K0407.md. The answers are Excel's
//! (`test/fixtures/k0407/excel.tsv`, made by `excel.ps1` there); the kept values are wrong on purpose.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0407")
}

const CELLS: [(&str, &str); 8] =
    [("Data", "B1"), ("Data", "B2"), ("Data", "B3"), ("Data", "B4"), ("Data", "B5"), ("Data", "B6"), ("Data", "B7"), ("Other", "B3")];
/// What the file keeps.
const KEPT: [&str; 8] = ["999", "888", "stale", "FALSE", "777", "stale", "555", "666"];

/// (the workbook, what Excel shows in [`CELLS`], its calculation mode).
fn answers() -> Vec<(String, Vec<String>, String)> {
    let text = std::fs::read_to_string(fixtures().join("excel.tsv")).unwrap();
    let rows: Vec<_> = text
        .lines()
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].to_owned(), f[1..9].iter().map(|s| s.to_string()).collect(), f[9].to_owned())
        })
        .collect();
    assert_eq!(rows.len(), 37, "the workbooks measured with Excel");
    rows
}

struct Book {
    s: Service,
    dir: PathBuf,
    d: Value,
}

impl Book {
    fn new(test: &str, name: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(fixtures().join(format!("{name}.xlsx")), dir.join("in.xlsx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut b = Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, d: Value::Null };
        b.open("in.xlsx");
        b
    }

    fn open(&mut self, name: &str) {
        self.d = self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].clone();
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = self.d.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn save_and_open_again(&mut self, name: &str) {
        let path = self.dir.join(name).to_string_lossy().into_owned();
        self.call("app_save_document", json!({ "path": path }));
        self.open(name);
    }

    fn shown(&mut self) -> Vec<String> {
        CELLS
            .iter()
            .map(|(sheet, at)| {
                let r = self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": at, "kind": "text" }));
                let cells = ["cells", "values", "rows"].iter().find_map(|k| r.get(k)).unwrap_or_else(|| panic!("no cells: {r}")).clone();
                cells[0][0].as_str().map_or_else(|| cells[0][0].to_string(), str::to_owned)
            })
            .collect()
    }
}

/// The cells that differ from Excel. A formula whose function ibisOffice cannot calculate (B6 and B7) may keep the value of the file instead.
fn wrong(got: &[String], excel: &[String]) -> Vec<String> {
    (0..CELLS.len())
        .filter(|&i| got[i] != excel[i] && !(matches!(CELLS[i].1, "B6" | "B7") && got[i] == KEPT[i]))
        .map(|i| format!("{}!{} {} (Excel {})", CELLS[i].0, CELLS[i].1, got[i], excel[i]))
        .collect()
}

fn run(test: &str, only: impl Fn(&str, &str) -> bool, count: usize, step: impl Fn(&mut Book, &[String]) -> Vec<String>) {
    let (mut n, mut bad) = (0, Vec::new());
    for (name, excel, mode) in answers() {
        if !only(&name, &mode) {
            continue;
        }
        n += 1;
        let w = step(&mut Book::new(test, &name), &excel);
        if !w.is_empty() {
            bad.push(format!("{name}: {}", w.join(", ")));
        }
    }
    assert_eq!(n, count, "the workbooks looked at");
    assert!(bad.is_empty(), "{} of {n} workbooks are not as in Excel:\n{}", bad.len(), bad.join("\n"));
}

/// Stage 1: the file itself asks for a full calculation (`fullCalcOnLoad`, `forceFullCalc`) and is not calculated by hand.
fn asks(name: &str, mode: &str) -> bool {
    mode == "Automatic" && ["-full", "-full-no-id", "-force"].iter().any(|e| name.ends_with(e))
}

/// The automatic ones Excel leaves alone: saved by this Excel.
fn trusted(name: &str) -> bool {
    matches!(name, "kept-dirty" | "kept-full-0" | "kept-id-new" | "kept-id-now")
}

/// Stage 2: Excel calculates it for another reason (who saved it, with which calculation, the volatile formulas not marked).
fn older(name: &str, mode: &str) -> bool {
    mode == "Automatic" && !asks(name, mode) && !trusted(name)
}

fn saved_and_read_again(b: &mut Book, excel: &[String]) -> Vec<String> {
    b.save_and_open_again("out.xlsx");
    wrong(&b.shown(), excel)
}

/// A cell changed after the load: what hangs on it follows, from the values shown.
fn changed_after_the_load(b: &mut Book) -> Vec<String> {
    b.call("xlsx_set_cells", json!({ "sheet": "Data", "range": "A1", "values": [[5]] }));
    let want = ["15", "16", "other!", "TRUE", "6", "no cube", "#NAME?", "3"].map(str::to_owned);
    wrong(&b.shown(), &want)
}

/// T01 (stage 1): the workbooks that ask for a full calculation.
#[test]
#[ignore = "K0407 stage 1: the kept values are shown as they are"]
fn k0407_t01_a_workbook_that_asks_for_it_is_calculated_at_the_load() {
    run("k0407_t01", asks, 9, |b, excel| wrong(&b.shown(), excel));
}

/// T02 (stages 1 and 2): the ones Excel leaves alone: saved by this Excel, or calculated by hand only, even if they ask for it.
#[test]
fn k0407_t02_a_workbook_excel_trusts_keeps_its_values() {
    run("k0407_t02", |n, mode| mode == "Manual" || trusted(n), 13, |b, excel| wrong(&b.shown(), excel));
}

/// T03 (stage 1): the values calculated at the load are the ones saved, and read again.
#[test]
#[ignore = "K0407 stage 1: the kept values are shown as they are"]
fn k0407_t03_the_calculated_values_are_saved() {
    run("k0407_t03", asks, 9, saved_and_read_again);
}

/// T04 (stage 1): a cell changed after the load.
#[test]
#[ignore = "K0407 stage 1: the kept values are shown as they are"]
fn k0407_t04_a_change_after_the_load_goes_on_from_the_shown_values() {
    run("k0407_t04", asks, 9, |b, _| changed_after_the_load(b));
}

/// T05 (stage 2): the workbooks Excel calculates though they do not ask for it.
#[test]
#[ignore = "K0407 stage 2: the kept values are shown as they are"]
fn k0407_t05_a_workbook_excel_does_not_trust_is_calculated_at_the_load() {
    run("k0407_t05", older, 15, |b, excel| wrong(&b.shown(), excel));
}

/// T06 (stage 2): they are saved, and read again.
#[test]
#[ignore = "K0407 stage 2: the kept values are shown as they are"]
fn k0407_t06_their_calculated_values_are_saved() {
    run("k0407_t06", older, 15, saved_and_read_again);
}

/// T07 (stage 2): a cell of them changed after the load.
#[test]
#[ignore = "K0407 stage 2: the kept values are shown as they are"]
fn k0407_t07_a_change_after_their_load_goes_on_from_the_shown_values() {
    run("k0407_t07", older, 15, |b, _| changed_after_the_load(b));
}
