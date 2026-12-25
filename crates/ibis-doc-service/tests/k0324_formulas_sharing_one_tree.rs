// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0324 (design: tasks/doc/test-design/K0324.md, T01-T04, T06-T09): formulas copied down share one parsed tree, and calculate as each of them parsed alone did.
//!
//! `test/fixtures/k0324/filled.tsv` and `changed.tsv` are Excel's own cells (value and formula) of the same workbook with the same operations (`excel.ps1` and `answers.py` there). `circles.tsv` is the
//! program's before the trees were shared: `K0324_WRITE=1` writes it again (only when the answers themselves were wrong).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

/// The rows the formulas are filled down over.
const ROWS: usize = 12;

/// One formula of each way to refer to cells, written in row 2 of the sheet `F` and copied down (`D` has the numbers, `Jan` to `Mar` are the sheets of the 3-D references, `Items` is a table).
const FORMULAS: &[&str] = &[
    // Relative, absolute, mixed.
    "=D!A2+1",
    "=D!$A$2+D!A2",
    "=D!A$2*D!$B2",
    "=-D!A2%",
    "=SUM(D!A2:$B$13)",
    "=SUM(D!$A$2:A2)",
    "=SUM(D!A2:B6)",
    "=SUM(D!$A2:B$6)",
    // Whole columns, a text beside a reference that looks like one.
    "=SUMIFS(D!A:A,D!$C:$C,D!C2)",
    "=D!A2&\"A2 $A$2\"&D!C2",
    "=IF(D!A2>10,\"big\",D!A2&\"/\"&ROW())",
    "=IFERROR(1/(D!A2-8),\"none\")",
    // The sheet itself: the cell on the left, the one above (a running total), the row and the column.
    "=A2*2",
    "=N(N1)+D!A2",
    "=ROW()*100+COLUMN()",
    "=ROW(A2)+COLUMN($B2)",
    // Other sheets, 3-D.
    "=Jan!A2+Feb!$A$3",
    "=SUM(Jan:Mar!A2)",
    "=SUM(Jan:Mar!$A$2:A3)",
    // Names, a table.
    "=Rate*D!A2",
    "=SUM(Counts)+D!A2",
    "=Items[@Count]*2",
    "=SUM(Items[Count])-Items[@Count]",
    "=Items[@Count]/SUM(Items[[#Data],[Count]])",
    // Arrays.
    "=SUM(D!A2:A4*{1;2;3})",
    "=SUMPRODUCT((D!$A$2:$A$13>D!A2)*D!$B$2:$B$13)",
    "=INDEX(SORT(D!$A$2:$A$13),ROW()-1)",
    "=SUM(SEQUENCE(3,1,D!A2))",
    // References made while calculating.
    "=INDIRECT(\"D!A\"&ROW())",
    "=INDIRECT(\"D!R[0]C1\",FALSE)",
    "=OFFSET(D!A2,1,1)",
    "=SUM(OFFSET(D!$A$1,ROW()-1,0,2,2))",
    "=CELL(\"address\",D!A2)",
    "=ADDRESS(ROW(D!A2),COLUMN(D!B2))",
    "=INDEX(D!$A$2:$B$13,ROW()-1,2)",
    "=VLOOKUP(D!A2,D!$A$2:$B$13,2,FALSE)",
    "=SUM(D!A2:INDEX(D!A2:A13,3))",
    "=SUM((D!A2:A3,D!B2:B3))",
    "=SUM(D!A2:C2 D!B2:B4)",
    // Names of a formula's own.
    "=LET(x,D!A2,y,D!$B$2,x*y+ROW())",
    "=LAMBDA(v,v+D!A2)(D!B2)",
    "=SUM(MAP(D!A2:A4,LAMBDA(v,v*D!$A$2)))",
    "=REDUCE(0,D!A2:A5,LAMBDA(s,v,s+v))",
    "=Twice(D!A2)",
];

struct T {
    s: Service,
    dir: PathBuf,
    x: String,
}

type Cells = BTreeMap<String, (String, String)>;

fn column(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::write(dir.join("blank.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
        let mut s = Service::new(&[dir.clone()], false, Limits::default());
        let x = s.call("app_open_document", &json!({ "path": dir.join("blank.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        let mut t = Self { s, dir, x };
        let first = t.call("xlsx_list_sheets", json!({}))["sheets"][0]["name"].as_str().unwrap().to_string();
        t.call("xlsx_rename_sheet", json!({ "sheet": first, "name": "D" }));
        for name in ["F", "Jan", "Feb", "Mar"] {
            t.call("xlsx_add_sheet", json!({ "name": name }));
        }
        // A: numbers in no order, all different; B: others; C: a word of three; the table is E1:E13.
        let words = ["pear", "fig", "apple"];
        let rows: Vec<Value> = (0..30).map(|r| json!([(r * 7 + 1) % 31, r * r + 2, words[r % 3], null, r + 3])).collect();
        t.call("xlsx_set_cells", json!({ "sheet": "D", "range": "A1:E1", "values": [["num", "sq", "word", null, "Count"]] }));
        t.call("xlsx_set_cells", json!({ "sheet": "D", "range": "A2:E31", "values": rows }));
        t.call("xlsx_set_table", json!({ "sheet": "D", "range": "E1:E31", "name": "Items" }));
        for (n, name) in ["Jan", "Feb", "Mar"].into_iter().enumerate() {
            let rows: Vec<Value> = (0..30).map(|r| json!([(n + 1) * 100 + r])).collect();
            t.call("xlsx_set_cells", json!({ "sheet": name, "range": "A1:A30", "values": rows }));
        }
        t.call("xlsx_add_name", json!({ "name": "Rate", "refers_to": "=0.25" }));
        t.call("xlsx_add_name", json!({ "name": "Counts", "refers_to": "=D!$B$2:$B$13" }));
        t.call("xlsx_add_name", json!({ "name": "Twice", "refers_to": "=LAMBDA(v,v*2)" }));
        t
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = json!(self.x);
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    /// The formulas in row 2 of `F`, copied down.
    fn fill(&mut self) {
        let last = column(FORMULAS.len() - 1);
        self.call("xlsx_set_cells", json!({ "sheet": "F", "range": format!("A2:{last}2"), "values": [FORMULAS] }));
        self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": format!("A2:{last}2"), "to": "A3" }));
        for row in 4..=ROWS + 1 {
            self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": format!("A2:{last}2"), "to": format!("A{row}") }));
        }
        // Copied up and to the left past the edge of the sheet: #REF!.
        self.call("xlsx_set_cells", json!({ "sheet": "F", "range": "C40:D40", "values": [["=SUM(A38:B39)", "=$A38+B$38"]] }));
        self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "C40:D40", "to": "C20" }));
        self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "C40:D40", "to": "A30" }));
        self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "C40:D40", "to": "C1" }));
    }

    /// Every cell of `sheet` that has something: its value and its formula.
    fn cells(&mut self, sheet: &str) -> Cells {
        let mut both = Vec::new();
        for kind in ["value", "formula"] {
            both.push(self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": "A1:AZ42", "kind": kind }))["rows"].clone());
        }
        let mut out = Cells::new();
        for (r, row) in both[0].as_array().unwrap().iter().enumerate() {
            for (c, value) in row.as_array().unwrap().iter().enumerate() {
                let formula = &both[1][r][c];
                if !value.is_null() || !formula.is_null() {
                    // 15 digits, as Excel shows them: the last bit of a sum may differ from one processor to another.
                    let value = value.as_f64().map_or_else(|| value.to_string(), |n| format!("{}", format!("{n:.14e}").parse::<f64>().unwrap()));
                    out.insert(format!("{sheet}!{}{}", column(c), r + 1), (value, formula.as_str().unwrap_or("").to_string()));
                }
            }
        }
        out
    }
}

fn answers(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0324").join(name)
}

/// One test at a time: the name of the file being calculated, which CELL("address") says, is one for the whole program (`ibis_calc::eval::convert::set_workbook_file`).
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// `lines` are the answers of `file` (or are written there).
fn compare(file: &str, lines: &str) {
    let path = answers(file);
    if file == "circles.tsv" && std::env::var_os("K0324_WRITE").is_some() {
        std::fs::write(&path, lines).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n");
    let wrong: Vec<String> = expected.lines().zip(lines.lines()).filter(|(a, b)| a != b).map(|(a, b)| format!("{a}\n  now {b}")).collect();
    assert!(wrong.is_empty() && expected.lines().count() == lines.lines().count(), "{file}: {} lines of {} differ, {} lines now:\n{}", wrong.len(), expected.lines().count(), lines.lines().count(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// The cells of `now` that are not as in `before`, one a line.
fn changes(step: &str, before: &Cells, now: &Cells) -> String {
    let mut out = String::new();
    for (place, (value, formula)) in now {
        if before.get(place) != Some(&(value.clone(), formula.clone())) {
            out.push_str(&format!("{step}\t{place}\t{value}\t{formula}\n"));
        }
    }
    for place in before.keys().filter(|p| !now.contains_key(*p)) {
        out.push_str(&format!("{step}\t{place}\tgone\t\n"));
    }
    out
}

/// K0431: a formula read from a file has the row of a table it is not in as the file does (`[[#This Row],[Count]]`): here as it was typed (`[@Count]`).
fn as_typed(formula: &str) -> String {
    formula.replace("[[#This Row],[Count]]", "[@Count]")
}

/// T01: every way to refer, filled down, copied past the edges.
#[test]
fn k0324_t01_formulas_filled_down_calculate_as_before() {
    let _turn = turn();
    let mut t = T::new("k0324_t01");
    t.fill();
    let now = t.cells("F");
    let errors: Vec<_> = now.iter().filter(|c| c.1.0.contains("NAME?")).collect();
    assert!(errors.is_empty(), "a formula of the test is not understood: {errors:?}");
    compare("filled.tsv", &changes("filled", &Cells::new(), &now));
    let path = t.dir.join("filled.xlsx");
    t.call("app_save_document", json!({ "path": path.to_string_lossy() }));
}

/// T02: the cells the formulas read are changed, moved, sorted, deleted; sheets renamed, copied, deleted. After each the formulas that changed and all the values; undone they are the first again, done
/// again the last, and in the file opened again (everything calculated anew) too.
fn operations() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("number changed", "xlsx_set_cells", json!({ "sheet": "D", "range": "A5", "values": 1000 })),
        ("numbers cleared", "xlsx_clear_cells", json!({ "sheet": "D", "range": "A7:B8", "what": "contents" })),
        ("a formula of its own", "xlsx_set_cells", json!({ "sheet": "F", "range": "A5", "values": "=D!A5+100" })),
        ("filled over it again", "xlsx_copy_cells", json!({ "sheet": "F", "range": "A4", "to": "A5" })),
        ("row inserted", "xlsx_insert_rows", json!({ "sheet": "D", "at": 4 })),
        ("row inserted among the formulas", "xlsx_insert_rows", json!({ "sheet": "F", "at": 6 })),
        ("rows deleted", "xlsx_delete_rows", json!({ "sheet": "D", "at": 9, "count": 2 })),
        ("column inserted", "xlsx_insert_columns", json!({ "sheet": "D", "at": "B" })),
        ("column deleted", "xlsx_delete_columns", json!({ "sheet": "D", "at": "D" })),
        ("cells moved", "xlsx_move_cells", json!({ "sheet": "D", "range": "A3:A4", "to": "J3" })),
        ("numbers sorted", "xlsx_sort_range", json!({ "sheet": "Jan", "range": "A1:A30", "keys": [{ "column": "A", "order": "descending" }] })),
        ("formulas sorted", "xlsx_sort_range", json!({ "sheet": "F", "range": "A8:M13", "keys": [{ "column": "A", "order": "descending" }] })),
        ("sheet renamed", "xlsx_rename_sheet", json!({ "sheet": "D", "name": "New-data" })),
        ("sheet moved out of the 3-D range", "xlsx_move_sheet", json!({ "sheet": "Feb", "index": 0 })),
        ("sheet of formulas copied", "xlsx_copy_sheet", json!({ "sheet": "F", "name": "F2" })),
        ("sheet deleted", "xlsx_delete_sheet", json!({ "sheet": "Mar" })),
        ("name changed", "xlsx_add_name", json!({ "name": "More", "refers_to": "=3" })),
        ("number changed at the end", "xlsx_set_cells", json!({ "sheet": "New-data", "range": "A2", "values": 77 })),
    ]
}

/// K0429: rows put in or taken out, and a formula that names the row of a table on another sheet, or whole columns, is not calculated again at once.
fn k0429(step: &str, column: &str) -> bool {
    (step == "row inserted" && ["V", "W", "X"].contains(&column)) || (step == "rows deleted" && column == "I")
}

/// The operations done one by one from `first`: after each every cell is as in Excel (`changed.tsv`: the cells each operation changed there), but for those `skip` names. Gives the cells at the end.
fn against_excel(t: &mut T, first: &Cells, skip: fn(&str, &str) -> bool) -> Cells {
    let answers = std::fs::read_to_string(answers("changed.tsv")).unwrap().replace("\r\n", "\n");
    let (mut excel, mut now, mut wrong, mut looked) = (first.clone(), first.clone(), Vec::new(), 0);
    for (step, tool, args) in &operations() {
        for line in answers.lines().filter(|l| l.split('\t').next() == Some(*step)) {
            let c: Vec<&str> = line.split('\t').collect();
            if c[2] == "gone" {
                excel.remove(c[1]);
            } else {
                excel.insert(c[1].to_string(), (c[2].to_string(), c[3].to_string()));
            }
        }
        t.call(tool, args.clone());
        now = t.cells("F");
        if excel.keys().any(|k| k.starts_with("F2!")) {
            now.extend(t.cells("F2"));
        }
        for place in excel.keys().chain(now.keys().filter(|p| !excel.contains_key(*p))) {
            let cell = place.split_once('!').unwrap().1;
            let column = cell.trim_end_matches(|c: char| c.is_ascii_digit());
            if skip(step, column) {
                continue;
            }
            looked += 1;
            if excel.get(place) != now.get(place) {
                wrong.push(format!("{step}\t{place}\n  Excel {:?}\n  here  {:?}", excel.get(place), now.get(place)));
            }
        }
    }
    assert!(looked > 11_000, "every cell after every operation: {looked}");
    assert!(wrong.is_empty(), "{} of {looked} are not as in Excel:\n{}", wrong.len(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
    now
}

#[test]
fn k0324_t02_after_the_sheet_changes_the_formulas_follow_and_calculate_as_before() {
    let _turn = turn();
    let mut t = T::new("k0324_t02");
    t.fill();
    let first = t.cells("F");
    let before = against_excel(&mut t, &first, k0429);
    let n = operations().len();
    assert_eq!(t.call("app_undo_document", json!({ "count": n }))["undone"], n, "all undone");
    assert_eq!(changes("undone", &first, &t.cells("F")), "", "undone: as at first");
    t.call("app_redo_document", json!({ "count": n }));
    let mut now = t.cells("F");
    now.extend(t.cells("F2"));
    assert_eq!(changes("done again", &before, &now), "", "done again: as at the end");
    let path = t.dir.join("changed.xlsx");
    t.call("app_save_document", json!({ "path": path.to_string_lossy() }));
    t.x = t.s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    t.call("xlsx_calculate_workbook", json!({}));
    let mut read = t.cells("F");
    read.extend(t.cells("F2"));
    // CELL("address") says the file's name.
    for (value, formula) in read.values_mut() {
        *value = value.replace("[changed.xlsx]", "[blank.xlsx]");
        *formula = as_typed(formula);
    }
    assert_eq!(changes("opened again", &before, &read), "", "opened again and calculated: as before");
}

/// T09: after rows are put in or taken out the formulas of other sheets show what Excel does (K0429).
#[test]
fn k0324_t09_other_sheets_are_calculated_after_rows_come_and_go() {
    let _turn = turn();
    let mut t = T::new("k0324_t09");
    t.fill();
    let first = t.cells("F");
    against_excel(&mut t, &first, |_, _| false);
}

/// T03: a formula edited through every cell the formulas read: each edit alone gives what calculating the whole workbook gives.
#[test]
fn k0324_t03_what_an_edit_calculates_is_what_the_whole_workbook_does() {
    let _turn = turn();
    let mut t = T::new("k0324_t03");
    t.fill();
    let mut places: Vec<(&str, String)> = (2..=14).flat_map(|r| [("D", format!("A{r}")), ("D", format!("B{r}")), ("D", format!("E{r}"))]).collect();
    places.extend(["Jan", "Feb", "Mar"].into_iter().flat_map(|s| (1..=5).map(move |r| (s, format!("A{r}")))));
    for (n, (sheet, place)) in places.iter().enumerate() {
        t.call("xlsx_set_cells", json!({ "sheet": sheet, "range": place, "values": 5000 + n }));
        let edited = t.cells("F");
        t.call("xlsx_calculate_workbook", json!({}));
        let whole = t.cells("F");
        assert_eq!(changes(&format!("{sheet}!{place}"), &whole, &edited), "", "the edit of {sheet}!{place} left a cell behind");
    }
}

/// T04: circles of cells, each of them a formula filled down: with and without iteration; and a long chain filled down is calculated in order.
#[test]
fn k0324_t04_circles_and_chains_calculate_as_before() {
    let _turn = turn();
    let mut t = T::new("k0324_t04");
    let mut out = String::new();
    // Across: B = C + 1, C = B / 2, filled down; D reads the circle, E does not.
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "A1:E1", "values": [[4, "=C1+A1", "=B1/2", "=B1+C1", "=A1*3"]] }));
    for row in 2..=6 {
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "B1:E1", "to": format!("B{row}") }));
        t.call("xlsx_set_cells", json!({ "sheet": "F", "range": format!("A{row}"), "values": row }));
    }
    // A circle through ten rows: each the one above plus one, the first the last over two.
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "H1:H2", "values": [["=H10/2"], ["=H1+1"]] }));
    t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "H2", "to": "H3" }));
    for row in 4..=10 {
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "H2", "to": format!("H{row}") }));
    }
    out.push_str(&changes("no iteration", &Cells::new(), &t.cells("F")));
    for (iterations, change) in [(1, 0.001), (100, 0.001), (1000, 0.0)] {
        t.call("xlsx_set_calculation", json!({ "iterative": true, "max_iterations": iterations, "max_change": change }));
        t.call("xlsx_calculate_workbook", json!({}));
        out.push_str(&changes(&format!("{iterations} iterations"), &Cells::new(), &t.cells("F")));
    }
    compare("circles.tsv", &out);
    // The chain: each cell the one above plus the number beside it.
    let mut t = T::new("k0324_t04_chain");
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "A1:A40", "values": (1..=40).map(|n| json!([n])).collect::<Vec<_>>() }));
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "B1:B2", "values": [["=A1"], ["=B1+A2"]] }));
    for row in 3..=40 {
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "B2", "to": format!("B{row}") }));
    }
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "A1", "values": 101 }));
    let cells = t.cells("F");
    let last = &cells["F!B40"];
    assert_eq!((last.0.as_str(), last.1.as_str()), ("920", "=B39+A40"));
}

impl T {
    /// The file of `path` opened in another service, with nothing shared from before.
    fn other(dir: &Path, path: &Path) -> Self {
        let mut s = Service::new(&[dir.to_path_buf()], false, Limits::default());
        let x = s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        let mut t = Self { s, dir: dir.to_path_buf(), x };
        t.call("xlsx_calculate_workbook", json!({}));
        t
    }

    /// After `step`, what the cells of `F` show is what the saved file does when it is read and calculated anew.
    fn as_read_again(&mut self, step: &str) {
        let mut now = self.cells("F");
        let path = self.dir.join("again.xlsx");
        self.call("app_save_document", json!({ "path": path.to_string_lossy(), "overwrite": true }));
        let mut read = Self::other(&self.dir, &path).cells("F");
        // CELL("address") says the file's name, which a save changes.
        for (value, formula) in now.values_mut().chain(read.values_mut()) {
            *value = value.replace("[again.xlsx]", "[blank.xlsx]");
            *formula = as_typed(formula);
        }
        assert_eq!(changes(step, &read, &now), "", "{step}: not what the workbook calculates when it is read again");
    }
}

/// T06: copied to the right instead of down (another line of the reference moves), then columns and rows put in and taken out on both sheets, and the table made wider.
#[test]
fn k0324_t06_formulas_filled_to_the_right() {
    let _turn = turn();
    let mut t = T::new("k0324_t06");
    let last = FORMULAS.len() + 1;
    let formulas: Vec<Value> = FORMULAS.iter().map(|f| json!([f])).collect();
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": format!("C2:C{last}"), "values": formulas }));
    for to in ["D", "E", "F", "G", "H", "I"] {
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": format!("C2:C{last}"), "to": format!("{to}2") }));
    }
    let first = t.cells("F");
    assert!(first["F!D2"].1.contains("D!B2+1") && first["F!I3"].1.contains("$A$2+D!G2"), "the references moved to the right: {:?} {:?}", first["F!D2"], first["F!I3"]);
    t.as_read_again("filled to the right");
    let steps = [
        ("column inserted in the numbers", "xlsx_insert_columns", json!({ "sheet": "D", "at": "B" })),
        ("column inserted among the formulas", "xlsx_insert_columns", json!({ "sheet": "F", "at": "E" })),
        ("column of formulas deleted", "xlsx_delete_columns", json!({ "sheet": "F", "at": "G" })),
        ("column of numbers deleted", "xlsx_delete_columns", json!({ "sheet": "D", "at": "C" })),
        ("row inserted among the formulas", "xlsx_insert_rows", json!({ "sheet": "F", "at": 9 })),
        ("rows of numbers deleted", "xlsx_delete_rows", json!({ "sheet": "D", "at": 3, "count": 2 })),
        ("number changed", "xlsx_set_cells", json!({ "sheet": "D", "range": "A2", "values": 500 })),
    ];
    for (step, tool, args) in &steps {
        t.call(tool, args.clone());
        t.as_read_again(step);
    }
    assert_eq!(t.call("app_undo_document", json!({ "count": steps.len() }))["undone"], steps.len(), "all undone");
    assert_eq!(changes("undone", &first, &t.cells("F")), "", "undone: as at first");
}

/// T07: a file whose formulas are shared formulas (one text for a block of cells, down, across and both) and the same file with each cell's own text show the same, and go on showing the same.
#[test]
fn k0324_t07_shared_formulas_of_a_file() {
    let _turn = turn();
    let dir = T::new("k0324_t07").dir;
    // (The service opens only what is in its folder.)
    let [mut shared, mut alone] = ["shared.xlsx", "alone.xlsx"].map(|name| {
        std::fs::copy(answers(name), dir.join(name)).unwrap();
        T::other(&dir, &dir.join(name))
    });
    let steps = [
        ("opened", "xlsx_calculate_workbook", json!({})),
        ("number changed", "xlsx_set_cells", json!({ "sheet": "D", "range": "A5", "values": 1000 })),
        ("first cell of a block changed", "xlsx_set_cells", json!({ "sheet": "F", "range": "C4", "values": "=1+1" })),
        ("row inserted in a block", "xlsx_insert_rows", json!({ "sheet": "F", "at": 6 })),
        ("column inserted in a block", "xlsx_insert_columns", json!({ "sheet": "F", "at": "E" })),
        ("row of numbers deleted", "xlsx_delete_rows", json!({ "sheet": "D", "at": 8 })),
        ("column of numbers deleted", "xlsx_delete_columns", json!({ "sheet": "D", "at": "B" })),
        ("formulas sorted", "xlsx_sort_range", json!({ "sheet": "F", "range": "A2:M14", "keys": [{ "column": "A", "order": "descending" }] })),
        ("sheet renamed", "xlsx_rename_sheet", json!({ "sheet": "D", "name": "New-data" })),
        ("sheet deleted", "xlsx_delete_sheet", json!({ "sheet": "Jan" })),
    ];
    for (step, tool, args) in &steps {
        shared.call(tool, args.clone());
        alone.call(tool, args.clone());
        let (a, b) = (alone.cells("F"), shared.cells("F"));
        assert!(a.len() > 90, "{step}: the cells are there ({})", a.len());
        assert_eq!(changes(step, &a, &b), "", "{step}: a shared formula is not what the cell's own is");
    }
}

/// T08: formulas whose results spill, filled down: each has its own block, one in the way of another is an error, and it spills again when the way is free.
#[test]
fn k0324_t08_spilled_results() {
    let _turn = turn();
    let mut t = T::new("k0324_t08");
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "C2", "values": "=TRANSPOSE(D!$A$2:$A$4)+D!A2" }));
    t.call("xlsx_set_cells", json!({ "sheet": "F", "range": "H2", "values": "=SEQUENCE(1,3,D!A2,ROW())" }));
    for row in 3..=12 {
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "C2", "to": format!("C{row}") }));
        t.call("xlsx_copy_cells", json!({ "sheet": "F", "range": "H2", "to": format!("H{row}") }));
    }
    let cells = t.cells("F");
    assert!((2..=12).all(|r| ["C", "D", "E", "H", "I", "J"].iter().all(|c| cells.contains_key(&format!("F!{c}{r}")))), "every formula spilled over three cells: {:?}", cells.keys().collect::<Vec<_>>());
    t.as_read_again("filled down");
    let steps = [
        ("something in the way", "xlsx_set_cells", json!({ "sheet": "F", "range": "E5", "values": 9 })),
        ("number changed", "xlsx_set_cells", json!({ "sheet": "D", "range": "A3", "values": 300 })),
        ("the way free again", "xlsx_clear_cells", json!({ "sheet": "F", "range": "E5", "what": "contents" })),
        ("row inserted", "xlsx_insert_rows", json!({ "sheet": "F", "at": 7 })),
        ("rows of numbers deleted", "xlsx_delete_rows", json!({ "sheet": "D", "at": 6, "count": 2 })),
    ];
    for (step, tool, args) in &steps {
        t.call(tool, args.clone());
        t.as_read_again(step);
    }
}
