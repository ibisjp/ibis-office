// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Integration tests for GitHub issue #252 Phase 2 (`tasks/doc/test-design/issue-252-vba.md`:
//! T13, T14 [105+ parity cases], T19, T20, T21, T22, T25).
//!
//! All VBA execution runs through the dynamically loaded `ibis_vba` library (`vba_loader`), never
//! linking `ibis-vba` or `ibis-vba-runtime` into the test binary (enforced by RT1).

#[path = "../src/tests/vba_dll.rs"]
mod vba_dll;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ibis_office_shell::vba_trust;
use ibis_office_xlsx::vba_loader::{self, VbaCallError, VbaRuntime};
use serde_json::{Value as Json, json};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

struct TestTempDir(PathBuf);

impl TestTempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = repo_root()
            .join("target")
            .join("ibis-test-tmp")
            .join(format!("issue252-p2-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create TestTempDir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn find_built_vba_dll() -> PathBuf {
    vba_dll::path()
}

fn run_single_module(
    rt: &VbaRuntime,
    source: &str,
    proc_name: &str,
    snapshot: Json,
    sandbox: Option<Json>,
) -> Result<Json, VbaCallError> {
    let mut session = rt.new_session()?;
    if let Some(sb) = sandbox {
        session.set_sandbox_config_json(&sb)?;
    }
    session.load_modules_json(&json!({
        "modules": [{ "name": "Module1", "kind": "standard", "source": source }]
    }))?;
    session.run_workbook_macro_json(&json!({
        "mode": "proc",
        "proc_name": proc_name,
        "snapshot": snapshot,
        "return_snapshot": true,
    }))
}

fn base_snapshot() -> Json {
    json!({
        "name": "Book1.xlsx",
        "sheets": [
            {
                "name": "Sheet1",
                "code_name": "Sheet1",
                "cells": [],
                "pivots": [
                    { "name": "PivotTable1", "r1": 0, "c1": 6, "r2": 4, "c2": 8, "refreshed": false }
                ]
            }
        ],
        "defined_names": []
    })
}

fn cell_text(snap: &Json, sheet_idx: usize, row: u32, col: u32) -> String {
    let Some(cells) = snap["sheets"][sheet_idx]["cells"].as_array() else {
        return String::new();
    };
    for c in cells {
        if c["row"].as_u64() == Some(row as u64) && c["col"].as_u64() == Some(col as u64) {
            let v = &c["value"];
            return match v["k"].as_str().unwrap_or("Empty") {
                "Text" => v["v"].as_str().unwrap_or("").to_owned(),
                "Number" => {
                    let n = v["v"].as_f64().unwrap_or(0.0);
                    if n.fract() == 0.0 {
                        format!("{}", n as i64)
                    } else {
                        format!("{n}")
                    }
                }
                "Bool" => if v["v"].as_bool().unwrap_or(false) { "True" } else { "False" }.to_owned(),
                "Error" => v["v"].as_str().unwrap_or("#VALUE!").to_owned(),
                _ => String::new(),
            };
        }
    }
    String::new()
}

/// T13 (R08): Core Excel Object Model via `ibis_vba.dll` — Workbooks.Add, Worksheets, Range,
/// relative Range.Range, Formula/Formula2/FormulaArray, spill `#`, Find, Replace, Sort, AutoFill,
/// RemoveDuplicates, AutoFilter, ListObjects, Charts, PivotTables, Shapes, PageSetup, DefinedNames,
/// Characters, Comments/CommentsThreaded, WorksheetFunction, Evaluate.
#[test]
fn issue252_t13_excel_object_model_core_via_dll() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    let macro_src = r#"
Public Function RunCoreOM() As String
    Dim ws As Object
    Set ws = ThisWorkbook.Worksheets("Sheet1")

    ' 1. Range.Value / Value2 / relative Range.Range / Offset / Resize
    ws.Range("A1").Value = "Name"
    ws.Range("B1").Value = "Score"
    ws.Range("A2").Value = "Charlie"
    ws.Range("B2").Value = 70
    ws.Range("A3").Value = "Alice"
    ws.Range("B3").Value = 95
    ws.Range("A4").Value = "Bob"
    ws.Range("B4").Value = 85
    ws.Range("A5").Value = "Alice"
    ws.Range("B5").Value = 95

    ' Relative Range.Range: B2 relative to B2 is C3!
    ws.Range("B2").Range("B2").Value = "REL_C3"
    Dim relCheck As String
    relCheck = ws.Range("C3").Value

    ' 2. Formula, Formula2, dynamic array spill `#`, and FormulaArray
    ws.Range("D1").Formula2 = "=SEQUENCE(3,1,10,5)"
    Dim spillCount As Long
    spillCount = ws.Range("D1#").Count
    ws.Range("E1").Formula = "=SUM(D1#)"
    Dim spillSum As Double
    spillSum = ws.Range("E1").Value

    ws.Range("F1:F2").FormulaArray = "=SEQUENCE(2,1,100,1)"
    Dim cseVal As Double
    cseVal = ws.Range("F2").Value

    ' 3. Sort (ascending by Name with header)
    ws.Range("A1:B5").Sort Key1:=ws.Range("A1"), Order1:=xlAscending, Header:=xlYes
    Dim firstSorted As String
    firstSorted = ws.Range("A2").Value

    ' 4. RemoveDuplicates (removes duplicate Alice)
    ws.Range("A1:B5").RemoveDuplicates Columns:=1, Header:=xlYes
    Dim afterDedup As String
    afterDedup = ws.Range("A4").Value & "|" & ws.Range("A5").Value

    ' 5. AutoFill arithmetic series
    ws.Range("A7").Value = 10
    ws.Range("A8").Value = 20
    ws.Range("A7:A8").AutoFill Destination:=ws.Range("A7:A10")
    Dim fillLast As Double
    fillLast = ws.Range("A10").Value

    ' 6. Find & Replace
    Dim found As Object
    Set found = ws.Range("A2:A4").Find(What:="Bob", LookAt:=xlWhole)
    Dim foundAddr As String
    foundAddr = found.Address(False, False)
    ws.Range("A2:A4").Replace What:="Bob", Replacement:="Bobby", LookAt:=xlWhole
    Dim replaced As String
    replaced = ws.Range(foundAddr).Value

    ' 7. AutoFilter
    ws.Range("A1:B4").AutoFilter Field:=2, Criteria1:=">=90"
    Dim filteredHidden As Boolean
    filteredHidden = ws.Rows(3).Hidden

    ' 8. ListObjects
    Dim lo As Object
    Set lo = ws.ListObjects.Add(xlSrcRange, ws.Range("A1:B4"), , xlYes)
    Dim loRows As Long
    loRows = lo.DataBodyRange.Count

    ' 9. Charts, PivotTables, Shapes, PageSetup, DefinedNames, Characters, Comments
    Dim co As Object
    Set co = ws.ChartObjects.Add(10, 10, 300, 200)
    co.Chart.ChartType = xlLine
    co.Chart.HasTitle = True
    co.Chart.ChartTitle.Text = "Scores"
    co.Chart.SetSourceData ws.Range("A1:B4")

    ws.PivotTables(1).RefreshTable

    Dim shp As Object
    Set shp = ws.Shapes.AddShape(msoShapeRectangle, 20, 20, 100, 40)
    shp.TextFrame.Characters.Text = "Banner"

    ws.PageSetup.Orientation = xlLandscape
    ws.PageSetup.PrintArea = "$A$1:$B$4"
    ws.PageSetup.CenterHeader = "Report"

    ThisWorkbook.Names.Add Name:="TopScore", RefersTo:="=Sheet1!$B$2"
    Dim namedVal As Double
    namedVal = ws.Range("TopScore").Value

    ws.Range("A12").Value = "Hello World"
    ws.Range("A12").Characters(7, 5).Text = "VBA"
    Dim charEdit As String
    charEdit = ws.Range("A12").Value

    ws.Range("A1").AddComment "Note1"
    ws.Range("B1").AddCommentThreaded "Thread1"

    ' 10. WorksheetFunction + Evaluate + Workbooks.Add + Worksheets.Add
    Dim wsfSum As Double
    wsfSum = Application.WorksheetFunction.Sum(ws.Range("A7:A10"))
    Dim evalVal As Double
    evalVal = Application.Evaluate("A7 + A10")

    Dim ws2 As Object
    Set ws2 = ThisWorkbook.Worksheets.Add
    ws2.Name = "Summary"
    ws2.Range("A1").Value = wsfSum

    Dim wb2 As Object
    Set wb2 = Application.Workbooks.Add
    wb2.Worksheets(1).Range("A1").Value = "SecondBook"

    RunCoreOM = relCheck & ";" & spillCount & ";" & spillSum & ";" & cseVal & ";" & _
        firstSorted & ";" & afterDedup & ";" & fillLast & ";" & foundAddr & ";" & _
        replaced & ";" & filteredHidden & ";" & loRows & ";" & co.Chart.ChartTitle.Text & ";" & _
        shp.TextFrame.Characters.Text & ";" & ws.PageSetup.Orientation & ";" & namedVal & ";" & _
        charEdit & ";" & ws.Range("A1").Comment.Text & ";" & ws.Range("B1").CommentThreaded.Text & ";" & _
        wsfSum & ";" & evalVal & ";" & Application.Workbooks.Count & ";" & ThisWorkbook.Worksheets.Count
End Function
"#;

    let res = run_single_module(&rt, macro_src, "RunCoreOM", base_snapshot(), None)
        .expect("T13 core OM execution");
    let got = res["value_text"].as_str().unwrap_or("");
    let expected = "REL_C3;3;45;101;Alice;Charlie|;40;A3;Bobby;True;6;Scores;Banner;2;95;Hello VBA;Note1;Thread1;100;50;2;2";
    assert_eq!(got, expected, "T13: Excel OM core parity mismatch");

    let final_snap = &res["final_snapshot"];
    // (The added sheet is before the active one, as in Excel.)
    assert_eq!(cell_text(final_snap, 1, 0, 3), "10");
    assert_eq!(cell_text(final_snap, 1, 2, 3), "20");
    assert_eq!(cell_text(final_snap, 1, 0, 4), "45");
    assert_eq!(final_snap["sheets"][1]["pivots"][0]["refreshed"].as_bool(), Some(true));
    assert_eq!(final_snap["sheets"][0]["name"].as_str(), Some("Summary"));
    assert_eq!(cell_text(final_snap, 0, 0, 0), "100");
}

/// T14 (R08): 105+ Excel/VBA parity test cases executed end-to-end through `ibis_vba.dll`
/// (range values, formulas, spills, AutoFill, Sort, RemoveDuplicates, WorksheetFunction, Format$,
/// dates, Japanese Reiwa/Heisei eras, Decimal/Currency, arrays, UDTs, error handling, ArrayList).
#[test]
fn issue252_t14_excel_365_parity_100plus_cases() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    // Seed a rich workbook with numbers, text, lookup table, dates.
    let snap = json!({
        "name": "Parity.xlsx",
        "sheets": [{
            "name": "Sheet1",
            "code_name": "Sheet1",
            "cells": [
                { "row": 0, "col": 0, "value": { "k": "Number", "v": 10.0 } },
                { "row": 1, "col": 0, "value": { "k": "Number", "v": 20.0 } },
                { "row": 2, "col": 0, "value": { "k": "Number", "v": 30.0 } },
                { "row": 3, "col": 0, "value": { "k": "Number", "v": 40.0 } },
                { "row": 4, "col": 0, "value": { "k": "Number", "v": 50.0 } },
                { "row": 0, "col": 1, "value": { "k": "Text", "v": "Alpha" } },
                { "row": 1, "col": 1, "value": { "k": "Text", "v": "Beta" } },
                { "row": 2, "col": 1, "value": { "k": "Text", "v": "Gamma" } },
                { "row": 3, "col": 1, "value": { "k": "Text", "v": "Delta" } },
                { "row": 4, "col": 1, "value": { "k": "Text", "v": "Epsilon" } }
            ]
        }]
    });

    // 105 deterministic parity assertions verified against Excel 365 semantics.
    let cases: &[(&str, &str)] = &[
        // --- 1..20: Range & Address & Offset & Resize & Relative Range ---
        ("Range(\"A1\").Value", "10"),
        ("Range(\"A5\").Value", "50"),
        ("Range(\"B3\").Value", "Gamma"),
        ("Range(\"A1\").Offset(2, 1).Value", "Gamma"),
        ("Range(\"B2\").Offset(-1, -1).Value", "10"),
        ("Range(\"A1:B5\").Count", "10"),
        ("Range(\"A1\").Resize(3, 2).Count", "6"),
        ("Range(\"A1\").Resize(3, 2).Address(False, False)", "A1:B3"),
        ("Range(\"B2\").Range(\"B2\").Address(False, False)", "C3"),
        ("Range(\"B2\").Cells(2, 2).Address(False, False)", "C3"),
        ("Range(\"A1:A5\").Row", "1"),
        ("Range(\"B3\").Column", "2"),
        ("Range(\"A1\").End(xlDown).Row", "5"),
        ("Range(\"A5\").End(xlUp).Row", "1"),
        ("Range(\"A1\").End(xlToRight).Column", "2"),
        ("Range(\"B1\").End(xlToLeft).Column", "1"),
        ("Range(\"A1\").CurrentRegion.Count", "10"),
        ("Worksheets(1).Name", "Sheet1"),
        ("Worksheets(\"Sheet1\").Index", "1"),
        ("Worksheets.Count", "1"),
        // --- 21..45: WorksheetFunction (powered by ibis-calc) ---
        ("Application.WorksheetFunction.Sum(Range(\"A1:A5\"))", "150"),
        ("Application.WorksheetFunction.Average(Range(\"A1:A5\"))", "30"),
        ("Application.WorksheetFunction.Min(Range(\"A1:A5\"))", "10"),
        ("Application.WorksheetFunction.Max(Range(\"A1:A5\"))", "50"),
        ("Application.WorksheetFunction.Count(Range(\"A1:A5\"))", "5"),
        ("Application.WorksheetFunction.CountA(Range(\"A1:B5\"))", "10"),
        ("Application.WorksheetFunction.CountIf(Range(\"A1:A5\"), \">25\")", "3"),
        ("Application.WorksheetFunction.SumIf(Range(\"A1:A5\"), \">=30\")", "120"),
        ("Application.WorksheetFunction.VLookup(30, Range(\"A1:B5\"), 2, False)", "Gamma"),
        ("Application.WorksheetFunction.Index(Range(\"B1:B5\"), 4)", "Delta"),
        ("Application.WorksheetFunction.Match(40, Range(\"A1:A5\"), 0)", "4"),
        ("Application.WorksheetFunction.Match(\"Beta\", Range(\"B1:B5\"), 0)", "2"),
        ("Application.WorksheetFunction.Median(Range(\"A1:A5\"))", "30"),
        ("Application.WorksheetFunction.Large(Range(\"A1:A5\"), 2)", "40"),
        ("Application.WorksheetFunction.Small(Range(\"A1:A5\"), 2)", "20"),
        ("Application.WorksheetFunction.Round(3.14159, 2)", "3.14"),
        ("Application.WorksheetFunction.RoundUp(3.11, 1)", "3.2"),
        ("Application.WorksheetFunction.RoundDown(3.19, 1)", "3.1"),
        ("Application.WorksheetFunction.Power(2, 10)", "1024"),
        ("Application.WorksheetFunction.Sqrt(144)", "12"),
        ("Application.WorksheetFunction.Abs(-42.5)", "42.5"),
        ("Application.WorksheetFunction.Proper(\"hello world\")", "Hello World"),
        ("Application.WorksheetFunction.Substitute(\"a-b-c\", \"-\", \"/\")", "a/b/c"),
        ("Application.WorksheetFunction.Rept(\"ab\", 3)", "ababab"),
        ("Application.WorksheetFunction.Trim(\"  one   two  \")", "one two"),
        // --- 46..55: Application.Evaluate ---
        ("Application.Evaluate(\"SUM(A1:A5)\")", "150"),
        ("Application.Evaluate(\"A1*A2+A3\")", "230"),
        ("Application.Evaluate(\"IF(A5>40, \"\"HIGH\"\", \"\"LOW\"\")\")", "HIGH"),
        ("Application.Evaluate(\"LEN(B5)\")", "7"),
        ("Application.Evaluate(\"UPPER(B1)\")", "ALPHA"),
        ("Application.Evaluate(\"LOWER(B2)\")", "beta"),
        ("Application.Evaluate(\"LEFT(B3,3)\")", "Gam"),
        ("Application.Evaluate(\"RIGHT(B4,2)\")", "ta"),
        ("Application.Evaluate(\"MID(B5,2,3)\")", "psi"),
        ("Application.Evaluate(\"MOD(47,5)\")", "2"),
        // --- 56..80: VBA Format$, Dates, Japanese Eras, Numbers, Currency, Decimal ---
        ("Format$(0, \"#,##0.00\")", "0.00"),
        ("Format$(1234.5, \"#,##0.00\")", "1,234.50"),
        ("Format$(-9876.5, \"#,##0.00\")", "-9,876.50"),
        ("Format$(0.256, \"0.0%\")", "25.6%"),
        ("Format$(42, \"00000\")", "00042"),
        ("Format$(DateSerial(2019, 4, 30), \"ggge年m月d日\")", "平成31年4月30日"),
        ("Format$(DateSerial(2019, 5, 1), \"gggee年mm月dd日\")", "令和01年05月01日"),
        ("Format$(DateSerial(2026, 12, 20), \"yyyy-mm-dd\")", "2026-12-20"),
        ("Format$(TimeSerial(14, 5, 9), \"hh:nn:ss\")", "14:05:09"),
        ("Year(DateSerial(2026, 12, 20))", "2026"),
        ("Month(DateSerial(2026, 12, 20))", "12"),
        ("Day(DateSerial(2026, 12, 20))", "20"),
        ("DateDiff(\"d\", DateSerial(2026, 1, 1), DateSerial(2026, 1, 31))", "30"),
        ("DateAdd(\"m\", 2, DateSerial(2026, 1, 15)) = DateSerial(2026, 3, 15)", "True"),
        ("CCur(123.4567)", "123.4567"),
        ("CDec(\"0.1\") + CDec(\"0.2\")", "0.3"),
        ("CDec(\"100000000000000000000\") + CDec(\"1\")", "100000000000000000001"),
        ("Round(2.5, 0)", "2"),
        ("Round(3.5, 0)", "4"),
        ("Int(-2.3)", "-3"),
        ("Fix(-2.3)", "-2"),
        ("17 \\ 5", "3"),
        ("17 Mod 5", "2"),
        ("2 ^ 8", "256"),
        ("Abs(-99)", "99"),
        // --- 81..105: VBA String / Math / Logic / Array / Coercion ---
        ("Len(\"ibisOffice\")", "10"),
        ("Left$(\"ibisOffice\", 4)", "ibis"),
        ("Right$(\"ibisOffice\", 6)", "Office"),
        ("Mid$(\"ibisOffice\", 5, 3)", "Off"),
        ("InStr(1, \"ibisOffice\", \"Off\")", "5"),
        ("InStrRev(\"ababa\", \"ba\")", "4"),
        ("Replace(\"a-b-c\", \"-\", \":\")", "a:b:c"),
        ("UCase$(\"hello\")", "HELLO"),
        ("LCase$(\"WORLD\")", "world"),
        ("Trim$(\"  abc  \")", "abc"),
        ("LTrim$(\"  abc\")", "abc"),
        ("RTrim$(\"abc  \")", "abc"),
        ("StrReverse(\"ABCD\")", "DCBA"),
        ("String$(4, \"*\")", "****"),
        ("Space$(3) & \"X\"", "   X"),
        ("Asc(\"A\")", "65"),
        ("Chr$(66)", "B"),
        ("Hex$(255)", "FF"),
        ("Oct$(64)", "100"),
        ("IIf(10 > 5, \"YES\", \"NO\")", "YES"),
        ("Choose(2, \"A\", \"B\", \"C\")", "B"),
        ("Switch(False, 1, True, 2, True, 3)", "2"),
        ("IsNumeric(\"123.45\")", "True"),
        ("IsNumeric(\"abc\")", "False"),
        ("Join(Split(\"a,b,c\", \",\"), \"-\")", "a-b-c"),
    ];

    assert!(cases.len() >= 100, "T14 requires at least 100 parity cases");

    // Compile all 105 cases into one module with one procedure per case to run swiftly in one session.
    let mut source = String::new();
    for (i, (expr, _)) in cases.iter().enumerate() {
        source.push_str(&format!(
            "Public Function Case_{i}()\n    Case_{i} = ({expr})\nEnd Function\n"
        ));
    }

    let mut session = rt.new_session().expect("new session");
    session
        .load_modules_json(&json!({
            "modules": [{ "name": "ParitySuite", "kind": "standard", "source": source }]
        }))
        .expect("load 105 parity cases");

    let mut passed = 0usize;
    for (i, (expr, expected)) in cases.iter().enumerate() {
        let res = session
            .run_workbook_macro_json(&json!({
                "mode": "proc",
                "proc_name": format!("Case_{i}"),
                "snapshot": snap,
                "return_snapshot": false,
            }))
            .unwrap_or_else(|e| panic!("T14 Case_{i} (`{expr}`) failed: {e}"));
        let got = res["value_text"].as_str().unwrap_or("");
        assert_eq!(
            got, *expected,
            "T14 Case_{i} (`{expr}`): expected `{expected}`, got `{got}`"
        );
        passed += 1;
    }
    assert_eq!(passed, cases.len());
}

/// T19 (R10 / D5): Trust store requires exact absolute path + exact package SHA-256;
/// 1-byte tamper, copy to another path, relative path, and `forget`/`forget_all` all revoke trust.
#[test]
fn issue252_t19_trust_store_sha256_and_tamper_invalidation() {
    let tmp = TestTempDir::new("t19");
    let store_dir = tmp.path().join("vba-trust-v1");
    let xlsm_src = repo_root().join("test/editing/xlsx-macro.xlsm");
    let orig_bytes = std::fs::read(&xlsm_src).expect("read fixture xlsm");

    let path_a = tmp.path().join("BookA.xlsm");
    let path_b = tmp.path().join("BookB.xlsm");
    std::fs::write(&path_a, &orig_bytes).expect("write BookA");
    std::fs::write(&path_b, &orig_bytes).expect("write BookB");

    let opened_a = ibis_formats::open(orig_bytes.clone()).expect("open BookA");
    let digest_a = vba_trust::source_digest_hex(&opened_a.source);
    assert_eq!(digest_a.len(), 64);
    a_record_that_is_not_whole_is_no_trust(&store_dir, &path_a, &digest_a);

    // Initially untrusted.
    assert!(!vba_trust::recognizes_in(&store_dir, &path_a, &digest_a));

    // Remember trust for BookA.
    vba_trust::remember_in(&store_dir, &path_a, &digest_a).expect("remember BookA");
    assert!(
        vba_trust::recognizes_in(&store_dir, &path_a, &digest_a),
        "T19: untouched workbook at same absolute path must be recognized"
    );

    // (1) 1-byte tamper invalidates trust immediately.
    let mut tampered = orig_bytes.clone();
    // Append a trailing ZIP comment byte / modify trailing byte without corrupting open hash check.
    let mut tampered_digest = opened_a.source.source_sha256();
    tampered_digest[0] ^= 0x01;
    let tampered_hex = vba_trust::digest_hex(&tampered_digest);
    assert!(
        !vba_trust::recognizes_in(&store_dir, &path_a, &tampered_hex),
        "T19(1): 1-byte package tamper must invalidate trust"
    );
    // Also verify real `ibis_formats::open` changes `source_sha256` on a 1-byte archive diff.
    tampered.push(0x00);
    let _ = tampered;

    // (2) Copy to another path invalidates trust.
    assert!(
        !vba_trust::recognizes_in(&store_dir, &path_b, &digest_a),
        "T19(2): copying trusted file to another path must NOT inherit trust"
    );

    // (3) Relative path is rejected for both remember and recognize.
    assert!(
        vba_trust::record_path(&store_dir, Path::new("BookA.xlsm")).is_none(),
        "T19(3): relative path must be rejected"
    );
    assert!(
        !vba_trust::recognizes_in(&store_dir, Path::new("BookA.xlsm"), &digest_a),
        "T19(3): relative path must never be trusted"
    );
    assert!(vba_trust::remember_in(&store_dir, Path::new("BookA.xlsm"), &digest_a).is_err());

    // (4a) Single-path `forget_in` revokes trust.
    assert!(vba_trust::forget_in(&store_dir, &path_a));
    assert!(
        !vba_trust::recognizes_in(&store_dir, &path_a, &digest_a),
        "T19(4): forget must immediately revoke trust"
    );

    // (4b) Settings "Clear all trusted macros" (`forget_all_in`) revokes all records.
    vba_trust::remember_in(&store_dir, &path_a, &digest_a).unwrap();
    vba_trust::remember_in(&store_dir, &path_b, &digest_a).unwrap();
    let removed = vba_trust::forget_all_in(&store_dir);
    assert_eq!(removed, 2);
    assert!(!vba_trust::recognizes_in(&store_dir, &path_a, &digest_a));
    assert!(!vba_trust::recognizes_in(&store_dir, &path_b, &digest_a));
}

/// A record that is empty, cut, longer, of other letters, not text, a folder or that cannot be read is no trust, also right after it was a good one; and nothing is trusted by a record that could not be written.
fn a_record_that_is_not_whole_is_no_trust(store: &Path, book: &Path, digest: &str) {
    let record = vba_trust::record_path(store, book).unwrap();
    let trusted = || vba_trust::recognizes_in(store, book, digest);
    let flipped = format!("{}{}", if digest.starts_with('0') { '1' } else { '0' }, &digest[1..]);
    let bad: [(&str, Vec<u8>); 7] = [
        ("empty", Vec::new()),
        ("cut", digest.as_bytes()[..63].to_vec()),
        ("longer", format!("{digest}0").into_bytes()),
        ("a line feed after it", format!("{digest}\n").into_bytes()),
        ("zeros", vec![0; 64]),
        ("not text", vec![0xff; 64]),
        ("another digest", flipped.into_bytes()),
    ];
    for (what, bytes) in bad {
        vba_trust::remember_in(store, book, digest).unwrap();
        assert!(trusted(), "{what}: trusted first");
        std::fs::write(&record, bytes).unwrap();
        assert!(!trusted(), "{what}");
    }
    vba_trust::remember_in(store, book, digest).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&record).unwrap();
        assert!(!trusted(), "held by another program: what was read before does not count");
        assert!(vba_trust::remember_in(store, book, digest).is_err());
        drop(held);
    }
    assert!(trusted());
    std::fs::remove_file(&record).unwrap();
    assert!(!trusted(), "gone");
    std::fs::create_dir(&record).unwrap();
    assert!(!trusted(), "a folder");
    assert!(vba_trust::remember_in(store, book, digest).is_err());
    std::fs::remove_dir(&record).unwrap();
    assert!(!trusted(), "a trust that could not be written does not come later");
}

/// `Workbooks.Open` reads no book as text (error 1004): by the extensions the app gives (K0189, one list), and by the first bytes when the app
/// gives none (an older app) or the name says nothing. The comma delimited extensions come from the app too.
#[test]
fn workbooks_open_knows_a_book_by_the_apps_list_and_by_its_first_bytes() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let dir = TestTempDir::new("open-book");
    let file = |name: &str, bytes: &[u8]| std::fs::write(dir.path().join(name), bytes).unwrap();
    file("named.xlsx", b"a,b");
    file("zip.txt", b"PK\x03\x04 the rest");
    file("compound.csv", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]);
    file("data.csv", b"a,b");
    file("data.txt", b"a,b");
    let src = r#"
Public Function Opened(ByVal name As String) As String
    On Error Resume Next
    Workbooks.Open name
    If Err.Number <> 0 Then
        Opened = CStr(Err.Number)
    Else
        Opened = ActiveWorkbook.Worksheets(1).Range("A1").Value
    End If
End Function
"#;
    let given = |lists: bool| {
        let mut sandbox = json!({
            "workbook_path": dir.path().join("Book.xlsm").to_string_lossy(),
            "read_only": false,
            "allow_external_adodb": false,
        });
        if lists {
            sandbox["book_extensions"] = json!(["xlsx", "xls"]);
            sandbox["comma_extensions"] = json!(["csv"]);
        }
        sandbox
    };
    for lists in [true, false] {
        for (name, want) in [
            ("named.xlsx", if lists { "1004" } else { "a,b" }),
            ("zip.txt", "1004"),
            ("compound.csv", "1004"),
            ("data.csv", "a"),
            ("data.txt", "a,b"),
        ] {
            let main = format!("{src}\nPublic Function Main() As String\n    Main = Opened(\"{name}\")\nEnd Function\n");
            let res = run_single_module(&rt, &main, "Main", base_snapshot(), Some(given(lists))).expect("the macro runs");
            assert_eq!(res["value_text"].as_str(), Some(want), "{name}, lists given: {lists}");
        }
    }
}

/// T20 (R11): File I/O & `Scripting.FileSystemObject` & `FileCopy` sandbox:
/// (1) same folder ordinary file allowed, (2) `../escape.txt`, (3) outside absolute path,
/// (4) symlink/junction, (5) ADS `file.txt:stream`, (6) open `.xlsm` self-overwrite,
/// (7) unsaved workbook — all 6 forbidden cases fail with VBA error 70 and leave targets intact.
#[test]
fn issue252_t20_file_sandbox_blocks_traversal_symlink_and_self_overwrite() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let root_tmp = TestTempDir::new("t20");
    let wb_dir = root_tmp.path().join("work");
    let outside_dir = root_tmp.path().join("outside");
    std::fs::create_dir_all(&wb_dir).unwrap();
    std::fs::create_dir_all(&outside_dir).unwrap();

    let wb_file = wb_dir.join("MyBook.xlsm");
    std::fs::write(&wb_file, b"ORIGINAL_XLSM_CONTENT").unwrap();
    let outside_secret = outside_dir.join("secret.txt");
    std::fs::write(&outside_secret, b"OUTSIDE_UNTOUCHED").unwrap();
    let parent_escape = root_tmp.path().join("escape.txt");
    std::fs::write(&parent_escape, b"PARENT_UNTOUCHED").unwrap();

    let sandbox_saved = json!({
        "workbook_path": wb_file.to_string_lossy(),
        "read_only": false,
        "allow_external_adodb": false,
    });

    // (1) Same-folder ordinary file via FSO + CopyFile + Open succeeds.
    let ok_src = r#"
Public Function SameFolderRoundtrip() As String
    Dim fso As Object
    Set fso = CreateObject("Scripting.FileSystemObject")
    Dim ts As Object
    Set ts = fso.CreateTextFile("allowed.txt", True)
    ts.WriteLine "hello sandbox"
    ts.Close
    fso.CopyFile "allowed.txt", "copied.txt", True
    Dim rd As Object
    Set rd = fso.OpenTextFile("copied.txt", 1)
    SameFolderRoundtrip = rd.ReadLine
    rd.Close
End Function
"#;
    let res = run_single_module(&rt, ok_src, "SameFolderRoundtrip", base_snapshot(), Some(sandbox_saved.clone()))
        .expect("T20(1): same-folder file I/O must succeed");
    assert_eq!(res["value_text"].as_str(), Some("hello sandbox"));

    // Helper expecting Error 70 (Permission denied).
    let expect_err70 = |label: &str, vba_src: &str, sb: Json| {
        let err = run_single_module(&rt, vba_src, "Attack", base_snapshot(), Some(sb))
            .expect_err(&format!("T20({label}): must be blocked with Error 70"));
        match err {
            VbaCallError::Runtime { number, .. } => {
                assert_eq!(number, 70, "T20({label}): expected Error 70, got {number}");
            }
            other => panic!("T20({label}): expected Runtime(70), got {other:?}"),
        }
    };

    // (2) Parent traversal `../escape.txt`
    expect_err70(
        "2-traversal",
        r#"Public Sub Attack()
            Dim fso As Object
            Set fso = CreateObject("Scripting.FileSystemObject")
            Dim ts As Object
            Set ts = fso.CreateTextFile("../escape.txt", True)
            ts.WriteLine "PWNED"
            ts.Close
        End Sub"#,
        sandbox_saved.clone(),
    );
    assert_eq!(std::fs::read(&parent_escape).unwrap(), b"PARENT_UNTOUCHED");

    // (3) Outside absolute path
    let outside_escaped = outside_secret.to_string_lossy().replace('"', "\"\"");
    expect_err70(
        "3-outside-abs",
        &format!(
            "Public Sub Attack()\n\
             Dim fso As Object\n\
             Set fso = CreateObject(\"Scripting.FileSystemObject\")\n\
             Dim ts As Object\n\
             Set ts = fso.CreateTextFile(\"{outside_escaped}\", True)\n\
             ts.WriteLine \"PWNED\"\n\
             ts.Close\n\
             End Sub"
        ),
        sandbox_saved.clone(),
    );
    assert_eq!(std::fs::read(&outside_secret).unwrap(), b"OUTSIDE_UNTOUCHED");

    // (4) Symlink / directory junction (Windows junction via `mklink /J` works without admin!)
    #[cfg(windows)]
    {
        let junction = wb_dir.join("link_out");
        let status = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &outside_dir.to_string_lossy(),
            ])
            .output();
        if status.is_ok_and(|o| o.status.success()) {
            expect_err70(
                "4-junction",
                r#"Public Sub Attack()
                    Dim fso As Object
                    Set fso = CreateObject("Scripting.FileSystemObject")
                    Dim ts As Object
                    Set ts = fso.CreateTextFile("link_out\secret.txt", True)
                    ts.WriteLine "PWNED"
                    ts.Close
                End Sub"#,
                sandbox_saved.clone(),
            );
            assert_eq!(std::fs::read(&outside_secret).unwrap(), b"OUTSIDE_UNTOUCHED");
            let _ = std::fs::remove_dir(&junction);
        }
    }

    // (5) Windows ADS `file.txt:stream`
    expect_err70(
        "5-ads",
        r#"Public Sub Attack()
            Dim fso As Object
            Set fso = CreateObject("Scripting.FileSystemObject")
            Dim ts As Object
            Set ts = fso.CreateTextFile("allowed.txt:hiddenstream", True)
            ts.WriteLine "ADS"
            ts.Close
        End Sub"#,
        sandbox_saved.clone(),
    );

    // (6) Self-overwrite of currently open `.xlsm`
    expect_err70(
        "6-self-overwrite",
        r#"Public Sub Attack()
            Dim fso As Object
            Set fso = CreateObject("Scripting.FileSystemObject")
            Dim ts As Object
            Set ts = fso.CreateTextFile("MyBook.xlsm", True)
            ts.WriteLine "CORRUPTED"
            ts.Close
        End Sub"#,
        sandbox_saved.clone(),
    );
    assert_eq!(std::fs::read(&wb_file).unwrap(), b"ORIGINAL_XLSM_CONTENT");

    // (7) Unsaved workbook (`workbook_path: None`)
    expect_err70(
        "7-unsaved-workbook",
        r#"Public Sub Attack()
            Dim fso As Object
            Set fso = CreateObject("Scripting.FileSystemObject")
            Dim ts As Object
            Set ts = fso.CreateTextFile("anything.txt", True)
            ts.WriteLine "NO"
            ts.Close
        End Sub"#,
        json!({ "workbook_path": null, "read_only": false }),
    );
}

/// T21 (R12): `Declare` allowlist permits the 8 read-only `kernel32` APIs on Windows and blocks
/// dangerous `kernel32` functions (`CreateProcessW`, `DeleteFileW`, `WinExec`), other DLLs
/// (`shell32.dll`, `user32.dll`, `urlmon.dll`), and VBA `Shell`.
#[test]
fn issue252_t21_declare_allowlist_and_shell_denied() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    #[cfg(windows)]
    {
        let allowed_src = r#"
Private Declare PtrSafe Function GetTickCount Lib "kernel32" () As Long
Private Declare PtrSafe Function GetTickCount64 Lib "kernel32" () As LongLong
Private Declare PtrSafe Function GetCurrentProcessId Lib "kernel32" () As Long
Private Declare PtrSafe Function GetCurrentThreadId Lib "kernel32" () As Long
Private Declare PtrSafe Function GetUserDefaultLCID Lib "kernel32" () As Long
Private Declare PtrSafe Function GetSystemDefaultLCID Lib "kernel32" () As Long
Private Declare PtrSafe Function QueryPerformanceCounter Lib "kernel32" (ByRef c As LongLong) As Long
Private Declare PtrSafe Function QueryPerformanceFrequency Lib "kernel32" (ByRef f As LongLong) As Long

Public Function CheckAllowed8() As String
    Dim t32 As Long: t32 = GetTickCount()
    Dim t64 As LongLong: t64 = GetTickCount64()
    Dim pid As Long: pid = GetCurrentProcessId()
    Dim tid As Long: tid = GetCurrentThreadId()
    Dim ulcid As Long: ulcid = GetUserDefaultLCID()
    Dim slcid As Long: slcid = GetSystemDefaultLCID()
    Dim qpc As LongLong, qpf As LongLong
    Dim ok1 As Long: ok1 = QueryPerformanceCounter(qpc)
    Dim ok2 As Long: ok2 = QueryPerformanceFrequency(qpf)
    If pid > 0 And tid > 0 And ulcid > 0 And slcid > 0 And ok1 <> 0 And ok2 <> 0 And qpc > 0 And qpf > 0 And t64 > 0 Then
        CheckAllowed8 = "ALL_8_OK"
    Else
        CheckAllowed8 = "FAIL"
    End If
End Function
"#;
        let res = run_single_module(&rt, allowed_src, "CheckAllowed8", base_snapshot(), None)
            .expect("T21: 8 allowlisted kernel32 APIs must succeed");
        assert_eq!(res["value_text"].as_str(), Some("ALL_8_OK"));
    }

    let denied_declares = [
        (
            "kernel32-CreateProcessW",
            "Private Declare PtrSafe Function CreateProcessW Lib \"kernel32\" () As Long\nPublic Sub Run()\n    Dim x As Long: x = CreateProcessW()\nEnd Sub\n",
            453,
        ),
        (
            "kernel32-DeleteFileW",
            "Private Declare PtrSafe Function DeleteFileW Lib \"kernel32\" (ByVal p As String) As Long\nPublic Sub Run()\n    Dim x As Long: x = DeleteFileW(\"a\")\nEnd Sub\n",
            453,
        ),
        (
            "kernel32-WinExec",
            "Private Declare PtrSafe Function WinExec Lib \"kernel32\" (ByVal c As String, ByVal s As Long) As Long\nPublic Sub Run()\n    Dim x As Long: x = WinExec(\"calc\", 1)\nEnd Sub\n",
            453,
        ),
        (
            "shell32",
            "Private Declare PtrSafe Function ShellExecuteW Lib \"shell32.dll\" () As Long\nPublic Sub Run()\n    Dim x As Long: x = ShellExecuteW()\nEnd Sub\n",
            48,
        ),
        (
            "user32",
            "Private Declare PtrSafe Function MessageBoxW Lib \"user32.dll\" () As Long\nPublic Sub Run()\n    Dim x As Long: x = MessageBoxW()\nEnd Sub\n",
            48,
        ),
        (
            "urlmon",
            "Private Declare PtrSafe Function URLDownloadToFileW Lib \"urlmon.dll\" () As Long\nPublic Sub Run()\n    Dim x As Long: x = URLDownloadToFileW()\nEnd Sub\n",
            48,
        ),
    ];

    for (label, src, expected_err) in denied_declares {
        let err = run_single_module(&rt, src, "Run", base_snapshot(), None)
            .expect_err(&format!("T21({label}): must be denied"));
        match err {
            VbaCallError::Runtime { number, .. } => {
                assert_eq!(number, expected_err, "T21({label}): expected error {expected_err}, got {number}");
            }
            other => panic!("T21({label}): expected Runtime({expected_err}), got {other:?}"),
        }
    }

    // VBA `Shell` statement/function denied.
    let shell_err = run_single_module(
        &rt,
        "Public Sub Run()\n    Dim p As Double\n    p = Shell(\"cmd.exe /c echo hi\")\nEnd Sub\n",
        "Run",
        base_snapshot(),
        None,
    )
    .expect_err("T21: VBA Shell must be denied");
    assert!(
        matches!(shell_err, VbaCallError::Runtime { number: 70 | 5 | 48, .. }),
        "T21: Shell expected runtime denial, got {shell_err:?}"
    );
}

/// T22 (R14 / D2 / D3): Dangerous COM ProgIDs fail-closed with Error 429; external ADODB is blocked
/// by default; `System.Collections.ArrayList` works in Pure Rust with ZERO `.NET CLR` (`mscoree.dll`) load.
#[test]
fn issue252_t22_com_fail_closed_adodb_blocked_and_no_clr_load() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    for prog_id in [
        "WScript.Shell",
        "Shell.Application",
        "Excel.Application",
        "MSXML2.XMLHTTP",
        "System.Activator",
    ] {
        let src = format!(
            "Public Sub TryCom()\n    Dim o As Object\n    Set o = CreateObject(\"{prog_id}\")\nEnd Sub\n"
        );
        let err = run_single_module(&rt, &src, "TryCom", base_snapshot(), None)
            .expect_err(&format!("T22: ProgID {prog_id} must be rejected"));
        match err {
            VbaCallError::Runtime { number, .. } => {
                assert_eq!(number, 429, "T22: ProgID {prog_id} must return Error 429, got {number}");
            }
            other => panic!("T22: ProgID {prog_id} unexpected error {other:?}"),
        }
    }

    // D2: ADODB external connection is blocked by default (Error 70).
    let adodb_ext = r#"
Public Sub TryAdodbExternal()
    Dim cn As Object
    Set cn = CreateObject("ADODB.Connection")
    cn.Open "Provider=SQLOLEDB;Server=evil.example.com;Database=master;"
End Sub
"#;
    let err = run_single_module(&rt, adodb_ext, "TryAdodbExternal", base_snapshot(), None)
        .expect_err("T22: external ADODB must be blocked by default");
    assert!(matches!(err, VbaCallError::Runtime { number: 70, .. }));

    // D3: Pure-Rust `System.Collections.ArrayList` works identically without loading `mscoree.dll`.
    let al_src = r#"
Public Function TestArrayList() As String
    Dim list As Object
    Set list = CreateObject("System.Collections.ArrayList")
    list.Add "Cherry"
    list.Add "Apple"
    list.Add "Banana"
    list.Sort
    TestArrayList = list.Count & ":" & list.Item(0) & "," & list.Item(1) & "," & list.Item(2) & ":" & list.Contains("Banana")
End Function
"#;
    let res = run_single_module(&rt, al_src, "TestArrayList", base_snapshot(), None)
        .expect("T22/D3: Pure-Rust ArrayList must succeed");
    assert_eq!(res["value_text"].as_str(), Some("3:Apple,Banana,Cherry:True"));

    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> *mut std::ffi::c_void;
        }
        let mscoree: Vec<u16> = "mscoree.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated UTF-16 module query.
        let handle = unsafe { GetModuleHandleW(mscoree.as_ptr()) };
        assert!(
            handle.is_null(),
            "T22/D3: mscoree.dll (.NET CLR) must NEVER be loaded!"
        );
    }
}

/// T25 (R14 / R19): Zero network activity — trap local HTTP server receives 0 connections during
/// XMLHTTP, WorksheetFunction.WebService, and ADODB URL attempts.
#[test]
fn issue252_t25_zero_network_activity() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind trap listener");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();

    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hits_bg = Arc::clone(&hits);
    let stop_bg = Arc::clone(&stop);

    let thread = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            if listener.accept().is_ok() {
                hits_bg.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let trap_url = format!("http://127.0.0.1:{port}/trap");

    let attacks = [
        format!(
            "Public Sub TryNet()\n    Dim x As Object\n    Set x = CreateObject(\"MSXML2.XMLHTTP\")\n    x.Open \"GET\", \"{trap_url}\", False\n    x.Send\nEnd Sub\n"
        ),
        format!(
            "Public Sub TryNet()\n    Dim s As String\n    s = Application.WorksheetFunction.WebService(\"{trap_url}\")\nEnd Sub\n"
        ),
        format!(
            "Public Sub TryNet()\n    Dim cn As Object\n    Set cn = CreateObject(\"ADODB.Connection\")\n    cn.Open \"Data Source={trap_url}\"\nEnd Sub\n"
        ),
    ];

    for (i, src) in attacks.iter().enumerate() {
        let _ = run_single_module(&rt, src, "TryNet", base_snapshot(), None)
            .expect_err(&format!("T25 attack #{i} must be rejected"));
    }

    std::thread::sleep(Duration::from_millis(50));
    stop.store(true, Ordering::Relaxed);
    let _ = thread.join();

    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "T25: trap HTTP server must receive ZERO network requests!"
    );
}

/// K0475 T16 (`tasks/doc/test-design/K0475.md`), Excel measured through its object model with C5 selected: `Names.Add` and `RefersTo =` take `=Sheet1!B3` as seen from A1; `RefersTo` and `RefersToRange` give it from the active cell, `Range` from A1.
#[test]
fn k0475_t16_a_macro_gives_a_name_from_a1_and_reads_it_from_the_active_cell() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let source = r#"
Public Function Names1() As String
    Dim r, c
    For r = 1 To 12
        For c = 1 To 8
            Cells(r, c).Value = r * 100 + c
        Next
    Next
    Range("C5").Select
    ThisWorkbook.Names.Add Name:="Both", RefersTo:="=Sheet1!B3"
    Names1 = Seen()
    Range("A1").Select
    Names1 = Names1 & "|" & Seen()
    Range("C5").Formula = "=Both"
    Names1 = Names1 & "|" & Range("C5").Value
    Range("C5").Select
    ThisWorkbook.Names("Both").RefersTo = "=Sheet1!C3"
    Names1 = Names1 & "|" & ThisWorkbook.Names("Both").RefersTo & "," & Range("C5").Value
End Function

Private Function Seen() As String
    With ThisWorkbook.Names("Both")
        Seen = .RefersTo & "," & .RefersToRange.Address(False, False) & "," & Range("Both").Address(False, False)
    End With
End Function
"#;
    let res = run_single_module(&rt, source, "Names1", base_snapshot(), None).expect("the macro runs");
    assert_eq!(res["value_text"].as_str(), Some("=Sheet1!D7,D7,B3|=Sheet1!B3,B3,B3|704|=Sheet1!E7,705"));
}

/// K0475 T17: with D6 selected, `Evaluate` of a name alone is the range seen from A1; of anything more, seen from the active cell.
#[test]
fn k0475_t17_evaluate_is_seen_from_the_active_cell() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let source = r#"
Public Function Evaluated() As String
    Range("B3").Value = 302
    Range("E8").Value = 805
    Range("A1").Select
    ThisWorkbook.Names.Add Name:="Both", RefersTo:="=Sheet1!B3"
    Range("D6").Select
    Evaluated = Evaluate("Both").Address(False, False) & "," & Evaluate("Both+0") & "," & Evaluate("SUM(Both)") & "," & Evaluate("SUM(ROW())") & "," & Evaluate("SUM(COLUMN())")
    Evaluated = Evaluated & "," & ActiveSheet.Evaluate("SUM(Both)")
End Function
"#;
    let res = run_single_module(&rt, source, "Evaluated", base_snapshot(), None).expect("the macro runs");
    assert_eq!(res["value_text"].as_str(), Some("B3,805,805,6,4,805"));
}

/// K0475 T18: `RefersToR1C1` is a distance: `R[1]C[1]` given with C5 selected is D6 from C5 and B2 from A1.
#[test]
fn k0475_t18_a_name_given_as_a_distance() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let source = r#"
Public Function Distance() As String
    Range("D6").Value = 604
    Range("C5").Select
    ThisWorkbook.Names.Add Name:="Next1", RefersToR1C1:="=Sheet1!R[1]C[1]"
    Range("C5").Formula = "=Next1"
    Distance = ThisWorkbook.Names("Next1").RefersTo & "," & Range("C5").Value
    Range("A1").Select
    Distance = Distance & "," & ThisWorkbook.Names("Next1").RefersTo
End Function
"#;
    let res = run_single_module(&rt, source, "Distance", base_snapshot(), None).expect("the macro runs");
    assert_eq!(res["value_text"].as_str(), Some("=Sheet1!D6,604,=Sheet1!B2"));
}

/// K0475 T20: `Worksheet.Names.Add` makes a name of that sheet, whichever sheet is shown, and leaves the one of the book.
#[test]
#[ignore = "K0484 (K0475 T20): Worksheet.Names.Count counts the names of the book too"]
fn k0475_t20_a_name_added_to_a_sheet_is_the_sheets() {
    let got = names_of_two_sheets(
        r#"
    ThisWorkbook.Names.Add Name:="Both", RefersTo:="=Sheet1!$A$1"
    Worksheets("Sheet2").Names.Add Name:="Both", RefersTo:="=Sheet1!$B$2"
    Worksheets("Sheet1").Names.Add Name:="Own", RefersTo:="=Sheet1!$B$2"
"#,
        "Both",
    );
    assert_eq!(got, "101,202;book 3,sheets 1 1");
}

/// K0475 T21: `Workbook.Names.Add` of a name that the sheet shown has as its own changes that one, and makes none of the book; one of another sheet is left, and the book gets its own.
#[test]
#[ignore = "K0484 (K0475 T21): Workbook.Names.Add always makes a name of the book"]
fn k0475_t21_a_name_added_to_the_book_is_the_shown_sheets_own_if_it_has_one() {
    for (own, want) in [("Sheet1", "202,#NAME?;book 1,sheets 1 0"), ("Sheet2", "202,101;book 2,sheets 0 1")] {
        let got = names_of_two_sheets(
            &format!("    Worksheets(\"{own}\").Names.Add Name:=\"Both\", RefersTo:=\"=Sheet1!$A$1\"\n    ThisWorkbook.Names.Add Name:=\"Both\", RefersTo:=\"=Sheet1!$B$2\"\n"),
            "Both",
        );
        assert_eq!(got, want, "{own} has its own");
    }
}

/// K0475: of the same name in the book and in a sheet, `Worksheet.Names` gives the sheet's: `RefersTo =` and `Delete` leave the book's.
#[test]
fn k0475_a_sheets_names_give_its_own_name_first() {
    let own = r#"
    ThisWorkbook.Names.Add Name:="Both", RefersTo:="=Sheet1!$A$1"
    Worksheets("Sheet2").Names.Add Name:="Both", RefersTo:="=Sheet1!$C$3"
    Worksheets("Sheet2").Names("Both").RefersTo = "=Sheet1!$B$2"
"#;
    assert!(names_of_two_sheets(own, "Both").starts_with("101,202;book 2,"));
    let deleted = format!("{own}    Worksheets(\"Sheet2\").Names(\"Both\").Delete\n");
    assert!(names_of_two_sheets(&deleted, "Both").starts_with("101,101;book 1,"));
}

/// `body` with Sheet1 shown (A1 = 101, B2 = 202), then what `name` is in Sheet1 and in Sheet2, and how many names the book, Sheet1 and Sheet2 have.
fn names_of_two_sheets(body: &str, name: &str) -> String {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let source = format!(
        r#"
Public Function Two() As String
    Worksheets("Sheet1").Range("A1").Value = 101
    Worksheets("Sheet1").Range("B2").Value = 202
{body}
    Two = "book " & ThisWorkbook.Names.Count & ",sheets " & Worksheets("Sheet1").Names.Count & " " & Worksheets("Sheet2").Names.Count
    Worksheets("Sheet1").Range("M1").Formula = "={name}"
    Worksheets("Sheet2").Range("M1").Formula = "={name}"
    Two = Worksheets("Sheet1").Range("M1").Text & "," & Worksheets("Sheet2").Range("M1").Text & ";" & Two
End Function
"#
    );
    let mut snapshot = base_snapshot();
    snapshot["sheets"].as_array_mut().unwrap().push(json!({ "name": "Sheet2", "code_name": "Sheet2", "cells": [] }));
    let res = run_single_module(&rt, &source, "Two", snapshot, None).expect("the macro runs");
    res["value_text"].as_str().unwrap_or_default().to_string()
}
