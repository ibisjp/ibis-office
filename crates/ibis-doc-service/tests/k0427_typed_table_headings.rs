// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0427: what is typed in a heading of a table names its column. The answers are Excel's (`test/fixtures/k0403/headings.tsv`, made by `headings.ps1` there).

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

    fn reopened(&mut self) {
        let to = self.dir.join("out.xlsx");
        let _ = std::fs::remove_file(&to);
        self.call("app_save_document", json!({ "path": to.to_string_lossy() }));
        self.call("app_close_document", json!({ "discard": true }));
        self.open("out.xlsx");
    }
}

/// What is typed in a heading of a table names its column, the formulas follow, and the saved file has the same name in the table (a file in which the two differ is
/// not opened by Excel). Excel's answers: `headings.tsv` (typed, then formula | text | the column's name | C2 | H1 | the text of H1).
#[test]
fn k0427_a_typed_heading_names_its_column() {
    let text = std::fs::read_to_string(fixture("headings.tsv")).unwrap();
    let mut wrong = Vec::new();
    let cases: Vec<(&str, Vec<&str>)> = text.lines().map(|l| l.split_once('\t').unwrap()).map(|(typed, r)| (typed, r.split('|').collect())).chain([("two\nlines", vec!["", "two\nlines", "", "", "=SUM(Table1[two\nlines])", "100"])]).collect();
    assert_eq!(cases.len(), 12);
    for (typed, want) in cases {
        let mut t = T::new("k0427_headings", "k0403.xlsx");
        t.call("xlsx_set_cells", json!({ "sheet": "Data", "range": "B1", "values": typed }));
        for saved in [false, true] {
            if saved {
                t.reopened();
            }
            let now = [t.cell("Data", "B1", "text"), format!("={}", t.cell("Data", "H1", "formula").trim_start_matches('=')), t.cell("Data", "H1", "text")];
            let same = [want[1], want[4], want[5]];
            let columns = t.call("xlsx_list_tables", json!({}))["tables"][0]["columns"].clone();
            if columns[1] != json!(want[1]) {
                wrong.push(format!("{typed:?} saved {saved}: the columns are {columns}"));
            }
            if now != same {
                wrong.push(format!("{typed:?} saved {saved}: {now:?}, not {same:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
