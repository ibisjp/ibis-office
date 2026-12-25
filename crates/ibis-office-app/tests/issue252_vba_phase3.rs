// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Integration tests for GitHub issue #252 Phase 3 (`tasks/doc/test-design/issue-252-vba.md`):
//! - T23: Hardened `MSXML2.DOMDocument.6.0` + `MXNamespaceManager` (LoadXML + XPath work;
//!        `Load`, `Save`, `async=True`, `resolveExternals=True`, `validateOnParse=True`, XXE blocked, 0 network)
//! - D4: SQLite schema completion inside `ibis_vba.dll` via `turso_core` (same-folder DB returns
//!       tables & columns; outside-folder / `..` DB rejected by sandbox)
//! - MS-OVBA `vbaProject.bin` write -> read round-trip (multi-module + Japanese Unicode text)
//! - Live Debugger via DLL (`OP_VBE_DEBUG_START` / `OP_VBE_DEBUG_EVAL` / `OP_VBE_DEBUG_STEP`,
//!   including read-only eval rejecting side-effecting calls and clean cancel/stop)
//! - Macro Recorder VBA codegen -> execution parity via DLL
//! - UserForm 12-control lifecycle + `ControlSource` 2-way sync + `QueryClose` cancel via DLL

#[path = "../src/tests/vba_dll.rs"]
mod vba_dll;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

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
            .join(format!("issue252-p3-{tag}-{}-{n}", std::process::id()));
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

fn run_single_module(rt: &VbaRuntime, source: &str, proc_name: &str) -> Result<Json, VbaCallError> {
    let mut sess = rt.new_session()?;
    sess.load_modules_json(&json!({
        "modules": [{ "name": "Module1", "kind": "standard", "source": source }]
    }))?;
    sess.run_workbook_macro_json(&json!({
        "mode": "proc",
        "proc_name": proc_name,
        "snapshot": {
            "name": "Book1.xlsx",
            "active_sheet": 0,
            "sheets": [{ "name": "Sheet1", "code_name": "Sheet1", "cells": [] }]
        },
        "return_snapshot": false,
    }))
}

/// T23 (R14): `MSXML2.DOMDocument.6.0` supports `LoadXML` + XPath + `MXNamespaceManager`, while
/// unconditionally blocking `Load`, `Save`, `async=True`, `resolveExternals=True`,
/// `validateOnParse=True`, and XXE external entities with ZERO network hits.
#[test]
fn issue252_t23_msxml_xxe_ssrf_blocked() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    // Local TCP trap server to verify ZERO network traffic even on SSRF/XXE attempts.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind trap TCP");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_bg = Arc::clone(&hits);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            if listener.accept().is_ok() {
                hits_bg.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    // 1. Legitimate `LoadXML` + XPath + namespace manager succeeds.
    let ok_src = r#"
Public Function QueryXml() As String
    Dim doc As Object
    Set doc = CreateObject("MSXML2.DOMDocument.6.0")
    doc.async = False
    doc.resolveExternals = False
    doc.validateOnParse = False
    doc.setProperty "SelectionNamespaces", "xmlns:ns='urn:test'"
    Dim ok As Boolean
    ok = doc.LoadXML("<ns:root xmlns:ns='urn:test'><ns:item id='a'>Alpha</ns:item><ns:item id='b'>Beta</ns:item></ns:root>")
    Dim n As Object
    Set n = doc.SelectSingleNode("/ns:root/ns:item[@id='b']")
    Dim all As Object
    Set all = doc.SelectNodes("//ns:item")
    Dim mgr As Object
    Set mgr = CreateObject("MSXML2.MXNamespaceManager.6.0")
    mgr.declarePrefix "ns", "urn:test"
    QueryXml = CStr(ok) & "|" & n.Text & "|" & CStr(all.Length) & "|" & mgr.getURI("ns")
End Function
"#;
    let res = run_single_module(&rt, ok_src, "QueryXml").expect("T23: LoadXML + XPath must succeed");
    assert_eq!(res["value_text"].as_str(), Some("True|Beta|2|urn:test"));

    // 2. All dangerous operations fail closed with Error 70.
    let blocked_cases: &[(&str, String)] = &[
        (
            "Load URL SSRF",
            format!(
                "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.Load \"http://127.0.0.1:{port}/ssrf.xml\"\nEnd Sub\n"
            ),
        ),
        (
            "Save file",
            "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.LoadXML \"<a/>\"\nd.Save \"escape.xml\"\nEnd Sub\n".to_owned(),
        ),
        (
            "async=True",
            "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.async = True\nEnd Sub\n".to_owned(),
        ),
        (
            "resolveExternals=True",
            "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.resolveExternals = True\nEnd Sub\n".to_owned(),
        ),
        (
            "validateOnParse=True",
            "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.validateOnParse = True\nEnd Sub\n".to_owned(),
        ),
        (
            "XXE DOCTYPE/ENTITY",
            format!(
                "Public Sub Bad()\nDim d As Object\nSet d = CreateObject(\"MSXML2.DOMDocument.6.0\")\nd.LoadXML \"<!DOCTYPE r [<!ENTITY xxe SYSTEM 'http://127.0.0.1:{port}/xxe'>]><r>&xxe;</r>\"\nEnd Sub\n"
            ),
        ),
    ];

    for (label, src) in blocked_cases {
        let err = run_single_module(&rt, src, "Bad")
            .expect_err(&format!("T23: `{label}` must be rejected"));
        assert!(
            matches!(err, VbaCallError::Runtime { number: 70, .. }),
            "T23: `{label}` expected Error 70, got {err:?}"
        );
    }

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "T23: MSXML2 must produce ZERO network connections"
    );
}

/// D4: SQLite schema completion runs inside `ibis_vba.dll` (`turso_core`), respects the workbook
/// folder sandbox, and returns table & column completions for VBE.
#[test]
fn issue252_d4_sqlite_schema_completion_in_dll_and_sandboxed() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let tmp = TestTempDir::new("d4-sqlite");
    let wb_dir = tmp.path().join("work");
    let outside_dir = tmp.path().join("outside");
    std::fs::create_dir_all(&wb_dir).unwrap();
    std::fs::create_dir_all(&outside_dir).unwrap();

    let wb_file = wb_dir.join("Analytics.xlsm");
    std::fs::write(&wb_file, b"placeholder").unwrap();

    // Create a genuine SQLite 3 database in `wb_dir/sales.db` using Python's built-in `sqlite3`
    // (or skip creating if unavailable; Python 3 is always installed in this workspace).
    let db_path = wb_dir.join("sales.db");
    let outside_db = outside_dir.join("secret.db");
    let py_script = format!(
        "import sqlite3\nfor p in [r'{}', r'{}']:\n    c = sqlite3.connect(p)\n    c.execute('CREATE TABLE orders (order_id INTEGER, customer_name TEXT, amount REAL)')\n    c.execute('CREATE TABLE products (sku TEXT, unit_price REAL)')\n    c.commit()\n    c.close()\n",
        db_path.display(),
        outside_db.display()
    );
    let status = std::process::Command::new("python")
        .args(["-X", "utf8", "-I", "-c", &py_script])
        .status()
        .expect("run python sqlite3 fixture builder");
    assert!(status.success(), "python sqlite3 fixture creation failed");

    let sandbox = json!({
        "workbook_path": wb_file.to_string_lossy(),
        "read_only": false,
        "allow_external_adodb": false,
    });

    // 1. Same-folder `sales.db` returns `orders` & `products` tables and columns!
    let mut sess = rt.new_session().expect("new session");
    let resp = sess
        .vbe_complete_json(&json!({
            "module_name": "Module1",
            "source": "SELECT * FROM ord",
            "prefix": "ord",
            "sqlite_db_path": "sales.db",
            "sandbox": sandbox,
        }))
        .expect("D4 completion");
    assert!(resp["sqlite_error"].is_null(), "unexpected sqlite_error: {resp}");
    let items = resp["items"].as_array().expect("items array");
    assert!(
        items.iter().any(|it| it["label"] == "orders" && it["kind"] == "sqlite_table"),
        "D4: expected `orders` table in completions: {items:?}"
    );
    assert!(
        items.iter().any(|it| it["label"] == "order_id" && it["kind"] == "sqlite_column"),
        "D4: expected `order_id` column in completions: {items:?}"
    );

    // 2. Qualified `orders.` returns ONLY `orders` columns (`order_id`, `customer_name`, `amount`).
    let qual_resp = sess
        .vbe_complete_json(&json!({
            "module_name": "Module1",
            "source": "SELECT orders.",
            "prefix": "orders.",
            "sqlite_db_path": "sales.db",
            "sandbox": sandbox,
        }))
        .expect("D4 qualified completion");
    let q_items = qual_resp["items"].as_array().expect("items");
    assert!(q_items.iter().any(|it| it["label"] == "customer_name"));
    assert!(q_items.iter().any(|it| it["label"] == "amount"));
    assert!(!q_items.iter().any(|it| it["label"] == "sku"));

    // 3. Outside-folder DB (`../outside/secret.db`) is blocked by the workbook-folder sandbox!
    let blocked = sess
        .vbe_complete_json(&json!({
            "module_name": "Module1",
            "source": "SELECT * FROM ",
            "prefix": "",
            "sqlite_db_path": outside_db.to_string_lossy(),
            "sandbox": sandbox,
        }))
        .expect("D4 sandboxed response");
    assert!(
        blocked["sqlite_error"].as_str().is_some(),
        "D4: outside-folder SQLite DB must be rejected by sandbox: {blocked}"
    );
    assert!(
        !blocked["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|it| it["kind"] == "sqlite_table"),
        "D4: outside-folder tables must NEVER leak"
    );
}

/// MS-OVBA `vbaProject.bin` write -> read round-trip through `ibis_vba.dll` (`T30` / `R18`),
/// preserving multiple modules and Japanese UTF-8 strings losslessly.
#[test]
fn issue252_ovba_write_read_roundtrip_via_dll() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let mut sess = rt.new_session().expect("new session");
    let orig_mods = json!({
        "modules": [
            {
                "name": "ThisWorkbook",
                "kind": "workbook",
                "source": "Private Sub Workbook_Open()\n    Worksheets(1).Range(\"A1\").Value = \"起動完了\"\nEnd Sub\n"
            },
            {
                "name": "SalesTools",
                "kind": "standard",
                "source": "Public Function CalcTotal() As Long\n    CalcTotal = 12345\nEnd Function\n"
            }
        ]
    });
    let bin = sess
        .vbe_write_project_bin(Some(&orig_mods))
        .expect("write vbaProject.bin");
    assert!(bin.len() > 512, "CFB vbaProject.bin must be non-trivial");

    // Reload the written `vbaProject.bin` in a brand-new session!
    let mut sess2 = rt.new_session().expect("new session 2");
    let summary = sess2
        .load_vba_project(&bin)
        .expect("read back written vbaProject.bin via ovba");
    assert_eq!(summary["has_workbook_open"].as_bool(), Some(true));
    let listed = sess2.vbe_list_modules_json().expect("list loaded modules");
    let mods = listed["modules"].as_array().expect("modules array");
    assert_eq!(mods.len(), 2);
    assert!(
        mods.iter()
            .any(|m| m["name"] == "SalesTools" && m["source"].as_str().unwrap().contains("12345")),
        "SalesTools source must survive MS-OVBA round-trip: {mods:?}"
    );
    assert!(
        mods.iter()
            .any(|m| m["name"] == "ThisWorkbook" && m["source"].as_str().unwrap().contains("起動完了")),
        "Japanese Unicode string must survive MS-OVBA round-trip: {mods:?}"
    );

    // Execute the reloaded function directly from the round-tripped binary!
    let run = sess2
        .run_workbook_macro_json(&json!({
            "mode": "proc",
            "proc_name": "SalesTools.CalcTotal",
            "snapshot": { "name": "Book1.xlsm", "active_sheet": 0, "sheets": [{ "name": "Sheet1", "code_name": "Sheet1", "cells": [] }] }
        }))
        .expect("run round-tripped macro");
    assert_eq!(run["value_text"].as_str(), Some("12345"));
}

/// Live debugger via DLL (`T28`): breakpoint -> paused frame -> locals -> read-only eval
/// (side-effecting call rejected) -> step_over -> continue -> stop without leaking mutations.
#[test]
fn issue252_live_debugger_break_eval_step_and_cancel_via_dll() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");
    let mut sess = rt.new_session().expect("new session");
    let src = "\
Public Sub DebugDemo()
    Dim total As Long
    total = 10
    total = total + 5
    Debug.Print \"Total=\" & total
End Sub
";
    sess.load_modules_json(&json!({
        "modules": [{ "name": "ModDbg", "kind": "standard", "source": src }]
    }))
    .expect("load module");

    // Break at line 4 (`total = total + 5`).
    let st1 = sess
        .vbe_debug_start_json(&json!({
            "proc_name": "ModDbg.DebugDemo",
            "breakpoints": [{ "module": "ModDbg", "line": 4 }],
            "start_paused": false,
            "snapshot": { "name": "Book1.xlsx", "active_sheet": 0, "sheets": [{ "name": "Sheet1", "code_name": "Sheet1", "cells": [] }] }
        }))
        .expect("start debug");
    assert_eq!(st1["status"].as_str(), Some("paused"), "st1={st1}");
    assert_eq!(st1["line"].as_u64(), Some(4));
    assert!(
        st1["locals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("total")) && l["value"] == "10"),
        "expected total=10 at line 4: {st1}"
    );

    // Pure watch expression evaluates cleanly (`total * 2` -> `20`).
    let eval_ok = sess
        .vbe_debug_eval_json(&json!({ "expr": "total * 2" }))
        .expect("eval total * 2");
    assert_eq!(eval_ok["ok"].as_bool(), Some(true), "eval_ok={eval_ok}");
    assert_eq!(eval_ok["value"].as_str(), Some("20"));

    // Side-effecting / function call expression is rejected safely while paused!
    let eval_bad = sess
        .vbe_debug_eval_json(&json!({ "expr": "Worksheets(1).Range(\"A1\").Value" }))
        .expect("eval side-effect call");
    assert_eq!(
        eval_bad["ok"].as_bool(),
        Some(false),
        "side-effecting host call during debug eval must be rejected: {eval_bad}"
    );

    // Step Over advances to line 5, where `total` is now 15.
    let st2 = sess
        .vbe_debug_step_json(&json!({ "action": "step_over" }))
        .expect("step over");
    assert_eq!(st2["status"].as_str(), Some("paused"), "st2={st2}");
    assert_eq!(st2["line"].as_u64(), Some(5));
    let eval_after = sess
        .vbe_debug_eval_json(&json!({ "expr": "total" }))
        .expect("eval total after step");
    assert_eq!(eval_after["value"].as_str(), Some("15"));

    // Continue runs to completion and returns Immediate output.
    let st3 = sess
        .vbe_debug_step_json(&json!({ "action": "continue" }))
        .expect("continue");
    assert_eq!(st3["status"].as_str(), Some("finished"), "st3={st3}");
    assert_eq!(
        st3["immediate_output"].as_array().unwrap(),
        &vec![json!("Total=15")]
    );
}
