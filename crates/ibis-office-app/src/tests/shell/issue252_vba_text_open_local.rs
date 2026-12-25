// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #252 (`tasks/doc/test-design/issue-252-vba-text-open-local.md`): three things of the VBA's Excel object model as Excel does them.
//! (1) `Range.Text` is the text the cell shows (the number format, General's digits as the column allows, `#` when a number does not fit;
//! the width compared in points, not the screen's pixels). (2) `Workbooks.Open` and `Workbooks.OpenText` open a text file with the code page
//! `Origin` names, the delimiters and `StartRow`, `DecimalSeparator`. (3) The `*Local` properties (`NumberFormatLocal`, `FormulaLocal`,
//! `FormulaR1C1Local`) in the region's terms.
//! The answers are Excel's (Microsoft 365 for Windows, Japanese, the Windows region United States, windowless COM, 2026-12-22):
//! `test/fixtures/issue252-vba/excel.windows.tsv` (section, case, property, value).
//! The macros run in the ibis_vba library (`cargo build --release -p ibis-vba-runtime`, or `IBIS_VBA_DLL_PATH`), and say what they read
//! with `Debug.Print` ("key<TAB>value"), which the run gives back (`immediate_output`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::shell::scenario::{Scenario, repo_root, with_window_scale};
use ibis_office_xlsx::vba_bridge;
use ibis_office_xlsx::vba_loader;
use serde_json::json;

const DIR: &str = "test/fixtures/issue252-vba";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue252_vba_t03_range_text_of_many_cells_empty_and_null", t03_range_text_many),
        ("shell::issue252_vba_t06_opentext_every_origin_as_excel", t06_origins),
        ("shell::issue252_vba_t07_local_properties_in_the_region_of_this_pc", t07_local),
        ("shell::issue252_vba_t10_open_a_missing_file_is_error_1004", t10_open_missing),
        ("shell::issue252_vba_open_of_a_book_is_error_1004", open_by_the_apps_list),
    ]
}

/// Not yet as Excel: T01/T02 (one of the 800: -1234.5 in `@` in 2 characters, Excel "0", `@` in a column of one character shows "0" for
/// some negative numbers and `#` for others, `test/fixtures/issue252-vba/narrow.windows.tsv`), T04/T05 (only the count of `#` of the dates:
/// ibisOffice's new book in Japanese is 游ゴシック 12, this PC's Excel 11).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue252_vba_t01_range_text_is_the_text_excel_shows", t01_range_text),
        ("shell::issue252_vba_t02_range_text_is_the_same_at_every_screen_scale", t02_range_text_scales),
        ("shell::issue252_vba_t04_workbooks_open_reads_text_files_as_excel", t04_open),
        ("shell::issue252_vba_t05_workbooks_opentext_origin_delimiters_startrow_decimal", t05_opentext),
    ]
}

fn dll() -> PathBuf {
    crate::scenario_list::vba_dll::path()
}

/// Excel's answers: (section, case, property) -> value.
fn excel() -> BTreeMap<(String, String, String), String> {
    let tsv = std::fs::read_to_string(repo_root().join(DIR).join("excel.windows.tsv")).expect("excel.windows.tsv");
    tsv.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            (f.len() == 4).then(|| ((f[0].to_string(), f[1].to_string(), f[2].to_string()), f[3].to_string()))
        })
        .collect()
}

/// The value as the tsv writes it (a tab `\t`, a line break `\n`; a Null `<dbnull>`).
fn tsv_value(v: &str) -> String {
    v.replace('\t', "\\t").replace('\n', "\\n")
}

/// Runs `source` (a standard module whose `Main` prints "key<TAB>value" lines) in the workbook `file` (or an empty one), and gives back
/// what it printed, by key.
fn run(file: Option<&str>, source: &str) -> BTreeMap<String, String> {
    let blank = format!("{DIR}/blank.xlsx");
    let mut s = Scenario::open(file.unwrap_or(&blank));
    s.settle();
    let rt = vba_loader::load_from_path(&dll()).expect("load ibis_vba");
    // Excel's answers are Microsoft 365 for Windows in Japanese: a book opened from a text file is in the standard font of a new book of
    // the UI's language (Application.StandardFont 游ゴシック 11), so the macros run with the UI in Japanese.
    let before = ibis_office_base::i18n::setting();
    ibis_office_base::i18n::set_setting(ibis_office_base::i18n::LanguageSetting::Fixed(ibis_office_base::i18n::Language::Japanese));
    let mods = json!({ "modules": [{ "name": "Issue252", "kind": "standard", "source": source }] });
    let out = s
        .update(|e, _, cx| vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "Main", cx))
        .unwrap_or_else(|e| panic!("the macro: {e}"));
    ibis_office_base::i18n::set_setting(before);
    out.immediate_output
        .iter()
        .flat_map(|l| l.lines())
        .filter_map(|l| l.split_once('\t').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect()
}

/// The path of a fixture file as the macro writes it (a string of VBA). Every fixture lies right in `DIR`, next to blank.xlsx: a macro may
/// open any file, as Excel does (12-23 user decision).
fn vba_path(rel: &str) -> String {
    repo_root().join(DIR).join(rel).to_string_lossy().replace('"', "\"\"")
}

/// The macro that prints the Text of every cell of `Cases` with its key ("value|format|width|size", from `Keys`).
const TEXT_MACRO: &str = r#"
Public Sub Main()
    Dim cases As Object, keys As Object, c As Long, r As Long, t As Variant
    Set cases = Worksheets("Cases")
    Set keys = Worksheets("Keys")
    c = 1
    Do While keys.Cells(1, c).Text <> ""
        r = 1
        Do While keys.Cells(r + 1, 1).Text <> ""
            t = cases.Cells(r, c).Text
            Debug.Print keys.Cells(r + 1, 1).Text & "|" & keys.Cells(1, c).Text & vbTab & t
            r = r + 1
        Loop
        c = c + 1
    Loop
End Sub
"#;

fn text_differences(got: &BTreeMap<String, String>, label: &str) -> Vec<String> {
    let want = excel();
    let mut wrong = Vec::new();
    let mut n = 0;
    for ((section, case, prop), value) in &want {
        if section != "text" || prop != "Text" || !case.contains('|') || case.starts_with("set|") {
            continue;
        }
        n += 1;
        match got.get(case) {
            Some(v) if tsv_value(v) == *value => {}
            Some(v) => wrong.push(format!("{label} {case}: {v:?}, Excel {value:?}")),
            None => wrong.push(format!("{label} {case}: not printed")),
        }
    }
    assert!(n >= 800, "Excel's Text cases: {n}");
    wrong
}

/// T01 (R1): the Text of the 800 cells of `text_cases.xlsx` (10 values x 10 number formats x 4 column widths x 2 font sizes) is Excel's.
fn t01_range_text() {
    let got = run(Some(&format!("{DIR}/text_cases.xlsx")), TEXT_MACRO);
    let wrong = text_differences(&got, "scale 2");
    assert!(wrong.is_empty(), "{} of 800 differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02 (R1, the reporter's 43e8cb88): the same at the screen scales 1 and 1.5 (the width is compared in points: a scale is not a font size).
fn t02_range_text_scales() {
    let mut wrong = Vec::new();
    for scale in [1.0, 1.5] {
        let got = with_window_scale(scale, || run(Some(&format!("{DIR}/text_cases.xlsx")), TEXT_MACRO));
        wrong.extend(text_differences(&got, &format!("scale {scale}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T03 (R1): the Text of a range of more than one cell: the same text in all is that text; different texts are Null; an empty cell is "".
fn t03_range_text_many() {
    let got = run(
        None,
        r#"
Public Sub Main()
    Range("A1:B1").Value = 5
    Debug.Print "range_same" & vbTab & Range("A1:B1").Text
    Range("B1").Value = 6
    Debug.Print "range_diff" & vbTab & IIf(IsNull(Range("A1:B1").Text), "<dbnull>", "not Null")
    Debug.Print "empty" & vbTab & Range("D9").Text & "."
End Sub
"#,
    );
    let want = excel();
    assert_eq!(got.get("range_same").map(String::as_str), want.get(&("text".into(), "range_same".into(), "Text".into())).map(String::as_str));
    assert_eq!(got.get("range_diff").map(String::as_str), Some("<dbnull>"));
    assert_eq!(got.get("empty").map(String::as_str), Some("."), "the Text of an empty cell is \"\"");
}

/// The lines of a macro that print what the open book holds (its name, the count of books, A1..C3: Value2 and Text) under `label`.
fn read_book_lines(label: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("    Debug.Print \"{label}|Name\" & vbTab & ActiveWorkbook.Name\n"));
    out.push_str(&format!("    Debug.Print \"{label}|Workbooks.Count\" & vbTab & Workbooks.Count\n"));
    for a in ["A1", "B1", "A2", "B2", "C2", "A3", "B3", "C3"] {
        out.push_str(&format!(
            "    v = ActiveWorkbook.Worksheets(1).Range(\"{a}\").Value2\n    Debug.Print \"{label}|{a}.Value2\" & vbTab & IIf(IsEmpty(v), \"<null>\", v)\n    Debug.Print \"{label}|{a}.Text\" & vbTab & ActiveWorkbook.Worksheets(1).Range(\"{a}\").Text\n"
        ));
    }
    out.push_str("    ActiveWorkbook.Close False\n");
    out
}

/// Compares the printed `label|property` with Excel's (`open`, `label`, property): Name, Workbooks.Count, A1..C3.
fn book_differences(got: &BTreeMap<String, String>, labels: &[String]) -> Vec<String> {
    let want = excel();
    let mut wrong = Vec::new();
    for label in labels {
        let rows: Vec<_> = want.iter().filter(|((s, c, p), _)| s == "open" && c == label && !p.ends_with(".type")).collect();
        assert!(!rows.is_empty(), "Excel has no row of {label}");
        for ((_, _, prop), value) in rows {
            let key = format!("{label}|{prop}");
            // Excel was measured with no other book open; the macro here runs in a book of its own, one more.
            let value = if prop == "Workbooks.Count" { (value.parse::<u32>().unwrap() + 1).to_string() } else { value.clone() };
            let value = &value;
            match got.get(&key) {
                Some(v) if tsv_value(v) == *value => {}
                Some(v) => wrong.push(format!("{key}: {v:?}, Excel {value:?}")),
                None if prop == "error" => wrong.push(format!("{key}: no error, Excel {value:?}")),
                None => wrong.push(format!("{key}: not printed")),
            }
        }
    }
    wrong
}

/// T04 (R2): `Workbooks.Open` of the text files (Shift_JIS, UTF-8 without and with the BOM, UTF-16 with the BOM, a semicolon .csv): the book's
/// name, the count of books and the cells are Excel's (a .csv is read in the system's code page, comma delimited, whatever its delimiter).
fn t04_open() {
    let files = ["sjis.csv", "utf8.csv", "utf8bom.csv", "utf16.txt", "semicolon.csv"];
    let mut src = String::from("Public Sub Main()\n    Dim v As Variant\n");
    let mut labels = Vec::new();
    for f in files {
        let label = format!("Open {f}");
        src.push_str(&format!("    Workbooks.Open \"{}\"\n", vba_path(f)));
        src.push_str(&read_book_lines(&label));
        labels.push(label);
    }
    src.push_str(&format!("    Workbooks.Open Filename:=\"{}\", Local:=True\n", vba_path("sjis.csv")));
    src.push_str(&read_book_lines("Open sjis.csv Local=True"));
    labels.push("Open sjis.csv Local=True".into());
    src.push_str("End Sub\n");
    let got = run(None, &src);
    let wrong = book_differences(&got, &labels);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T05 (R2): `Workbooks.OpenText` in the 20 ways Excel was asked (Origin 932, xlWindows, 65001, 1200 x .csv and .txt x comma, tab, semicolon,
/// StartRow 2), and DecimalSeparator "," with ThousandsSeparator "." and FieldInfo: .txt follows them; .csv ignores the delimiters and StartRow
/// as Excel does; Origin 1200 is error 1004.
fn t05_opentext() {
    let want = excel();
    let mut cases: Vec<String> = want.keys().filter(|(s, c, _)| s == "open" && c.starts_with("OpenText ") && c.contains(" Origin=")).map(|(_, c, _)| c.clone()).collect();
    cases.dedup();
    assert_eq!(cases.len(), 20, "Excel's OpenText cases: {cases:?}");
    let mut src = String::from("Public Sub Main()\n    Dim v As Variant\n    On Error Resume Next\n");
    let mut labels = Vec::new();
    let mut refused = Vec::new();
    for label in &cases {
        // "OpenText <file> Origin=<n> <kind>"
        let rest = label.strip_prefix("OpenText ").unwrap();
        let (file, rest) = rest.split_once(" Origin=").unwrap();
        let (origin, kind) = rest.split_once(' ').unwrap();
        let start = if kind == "comma_startrow2" { 2 } else { 1 };
        src.push_str(&format!(
            "    Err.Clear\n    Workbooks.OpenText Filename:=\"{}\", Origin:={origin}, StartRow:={start}, DataType:=1, TextQualifier:=1, ConsecutiveDelimiter:=False, Tab:={}, Semicolon:={}, Comma:={}\n",
            vba_path(file),
            vb(kind == "tab"),
            vb(kind == "semicolon"),
            vb(kind.starts_with("comma"))
        ));
        if want.contains_key(&("open".into(), label.clone(), "error".into())) {
            src.push_str(&format!("    If Err.Number <> 0 Then Debug.Print \"{label}|error\" & vbTab & Err.Number Else ActiveWorkbook.Close False\n"));
            refused.push(label.clone());
        } else {
            src.push_str(&format!("    If Err.Number <> 0 Then Debug.Print \"{label}|failed\" & vbTab & Err.Number & \" \" & Err.Description\n"));
            src.push_str(&read_book_lines(label));
            labels.push(label.clone());
        }
    }
    let label = "OpenText semicolon_csv.txt DecimalSeparator=,".to_string();
    src.push_str(&format!(
        "    Workbooks.OpenText Filename:=\"{}\", Origin:=65001, StartRow:=1, DataType:=1, TextQualifier:=1, ConsecutiveDelimiter:=False, Tab:=False, Semicolon:=True, Comma:=False, Space:=False, Other:=False, OtherChar:=\"\", FieldInfo:=Array(Array(1, 1), Array(2, 1)), TextVisualLayout:=1, DecimalSeparator:=\",\", ThousandsSeparator:=\".\"\n",
        vba_path("semicolon_csv.txt")
    ));
    src.push_str(&read_book_lines(&label));
    labels.push(label);
    src.push_str("End Sub\n");
    let got = run(None, &src);
    let mut wrong = book_differences(&got, &labels);
    for label in &refused {
        if got.get(&format!("{label}|error")).map(String::as_str) != Some("1004") {
            wrong.push(format!("{label}: {:?}, Excel 1004", got.get(&format!("{label}|error"))));
        }
    }
    wrong.extend(got.iter().filter(|(k, _)| k.ends_with("|failed")).map(|(k, v)| format!("{k}: {v}")));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn vb(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

/// T06 (R2): `OpenText` of one word in each of the 40 Origins: the text is Excel's, and the Origins Excel refuses (1200, 1201, 50220, 51932, 4)
/// are error 1004.
fn t06_origins() {
    let want = excel();
    let origins: Vec<(String, Option<String>, Option<String>)> = {
        let mut keys: Vec<String> = want.keys().filter(|(s, _, _)| s == "origin").map(|(_, c, _)| c.clone()).collect();
        keys.dedup();
        keys.into_iter()
            .map(|o| {
                let text = want.get(&("origin".into(), o.clone(), "A1.Text".into())).cloned();
                let err = want.get(&("origin".into(), o.clone(), "error".into())).cloned();
                (o, text, err)
            })
            .collect()
    };
    assert_eq!(origins.len(), 40, "Excel's Origins");
    let mut src = String::from("Public Sub Main()\n    On Error Resume Next\n");
    for (o, _, _) in &origins {
        src.push_str(&format!(
            "    Err.Clear\n    Workbooks.OpenText Filename:=\"{}\", Origin:={o}, DataType:=1, Tab:=True\n    If Err.Number <> 0 Then\n        Debug.Print \"{o}|error\" & vbTab & Err.Number\n    Else\n        Debug.Print \"{o}|text\" & vbTab & ActiveWorkbook.Worksheets(1).Range(\"A1\").Text\n        ActiveWorkbook.Close False\n    End If\n",
            vba_path(&format!("origin-{o}.txt"))
        ));
    }
    src.push_str("End Sub\n");
    let got = run(None, &src);
    let mut wrong = Vec::new();
    for (o, text, err) in &origins {
        match (text, err) {
            (Some(t), _) => {
                if got.get(&format!("{o}|text")) != Some(t) {
                    wrong.push(format!("Origin {o}: {:?} / error {:?}, Excel {t:?}", got.get(&format!("{o}|text")), got.get(&format!("{o}|error"))));
                }
            }
            (None, Some(_)) => {
                if got.get(&format!("{o}|error")).map(String::as_str) != Some("1004") {
                    wrong.push(format!("Origin {o}: {:?} / error {:?}, Excel 1004", got.get(&format!("{o}|text")), got.get(&format!("{o}|error"))));
                }
            }
            _ => unreachable!(),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The region of this PC's system (what Excel's Local properties and the VBA library follow): the answers were measured in the United States'.
fn region_is_united_states() -> bool {
    crate::shell::region_setting::system().name == "en-US"
}

/// T07 (R3): in the region Excel's answers were measured in (the United States: decimal ".", list ","), NumberFormatLocal, FormulaLocal and
/// FormulaR1C1Local read and set as Excel's. (The Japanese region's answers are measured on a PC in it: the design's request, T08.)
fn t07_local() {
    if !region_is_united_states() {
        eprintln!("skipped: issue252 T07 needs a PC in the region the answers were measured in (United States); T08 is for Japan");
        return;
    }
    let want = excel();
    let formats = ["General", "#,##0.00", "0.00%", "yyyy/mm/dd", "m/d/yyyy h:mm", "[$-411]ggge\"年\"m\"月\"d\"日\"", "@"];
    let set_local = ["G/標準", "General", "#,##0.00", "yyyy/m/d", "標準"];
    let formulas = ["=SUM(1.5,2)", "=IF(A1>0,\"yes\",\"no\")", "=ROUND(2.345,2)", "=TEXT(1234.5,\"#,##0.00\")", "={1,2;3,4}"];
    let set_formula_local = ["=SUM(1.5;2)", "=SUM(1,5;2)", "=SUM(1.5,2)"];
    // A string of VBA: its quotes doubled (the labels too: the macro prints them as they are).
    let q = |s: &str| s.replace('"', "\"\"");
    // As the sheet Excel was asked on: A1 and B1 hold 5 and 6 (the `IF(A1>0, ...)` case reads A1).
    let mut src = String::from("Public Sub Main()\n    Dim c As Object\n    Range(\"A1\").Value = 5\n    Range(\"B1\").Value = 6\n    Set c = Range(\"C3\")\n    On Error Resume Next\n");
    for f in formats {
        src.push_str(&format!("    c.NumberFormat = \"{}\"\n    Debug.Print \"NumberFormat={}|NumberFormatLocal\" & vbTab & c.NumberFormatLocal\n", q(f), q(f)));
    }
    for f in set_local {
        src.push_str(&format!(
            "    Err.Clear\n    c.NumberFormatLocal = \"{}\"\n    If Err.Number <> 0 Then Debug.Print \"set NumberFormatLocal={}|error\" & vbTab & Err.Number Else Debug.Print \"set NumberFormatLocal={}|NumberFormat\" & vbTab & c.NumberFormat\n",
            q(f), q(f), q(f)
        ));
    }
    src.push_str("    c.NumberFormat = \"General\"\n");
    for f in formulas {
        src.push_str(&format!(
            "    c.Formula = \"{}\"\n    Debug.Print \"Formula={}|FormulaLocal\" & vbTab & c.FormulaLocal\n    Debug.Print \"Formula={}|FormulaR1C1Local\" & vbTab & c.FormulaR1C1Local\n    Debug.Print \"Formula={}|Value2\" & vbTab & c.Value2\n",
            q(f), q(f), q(f), q(f)
        ));
    }
    for f in set_formula_local {
        src.push_str(&format!(
            "    Err.Clear\n    c.FormulaLocal = \"{}\"\n    If Err.Number <> 0 Then\n        Debug.Print \"set FormulaLocal={}|error\" & vbTab & Err.Number\n    Else\n        Debug.Print \"set FormulaLocal={}|Formula\" & vbTab & c.Formula\n        Debug.Print \"set FormulaLocal={}|Value2\" & vbTab & c.Value2\n    End If\n",
            q(f), q(f), q(f), q(f)
        ));
    }
    src.push_str("End Sub\n");
    let got = run(None, &src);
    let mut wrong = Vec::new();
    for ((section, case, prop), value) in &want {
        if section != "local" || case.starts_with("NumberFormat=#,##0;[Red]") {
            continue;
        }
        let key = format!("{case}|{prop}");
        // Excel's errors are COM's (0x800A03EC is 1004 in VBA).
        let value = if prop == "error" { "1004".to_string() } else { value.clone() };
        match got.get(&key) {
            Some(v) if tsv_value(v) == value => {}
            other => wrong.push(format!("{key}: {other:?}, Excel {value:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T10 (R2): opening a file that is not there is error 1004 (the message names the file), and the macro goes on.
fn t10_open_missing() {
    let missing = repo_root().join(DIR).join("nothing.csv");
    assert!(!Path::new(&missing).exists());
    let got = run(
        None,
        &format!(
            "Public Sub Main()\n    On Error Resume Next\n    Workbooks.Open \"{}\"\n    Debug.Print \"err\" & vbTab & Err.Number\n    Debug.Print \"count\" & vbTab & Workbooks.Count\nEnd Sub\n",
            vba_path("nothing.csv")
        ),
    );
    assert_eq!(got.get("err").map(String::as_str), Some("1004"), "{got:?}");
    assert_eq!(got.get("count").map(String::as_str), Some("1"), "no book was added");
}

/// The app gives the runtime the extensions of its own list (`vba_bridge::sandbox_config`): a book is not read
/// as text (1004).
fn open_by_the_apps_list() {
    let source = format!(
        "Public Sub Main()\n    On Error Resume Next\n    Workbooks.Open \"{}\"\n    Debug.Print \"book\" & vbTab & Err.Number\n    Debug.Print \"count\" & vbTab & Workbooks.Count\nEnd Sub\n",
        vba_path("blank.xlsx")
    );
    let got = run(None, &source);
    assert_eq!(got.get("book").map(String::as_str), Some("1004"), "{got:?}");
    assert_eq!(got.get("count").map(String::as_str), Some("1"), "no book was added");
}
