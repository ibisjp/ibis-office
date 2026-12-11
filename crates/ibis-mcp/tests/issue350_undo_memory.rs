// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350 U8, T31 to T35 (design `tasks/doc/test-design/issue-350-undo.md` 4.5, the way M3): thousands of commands through MCP, and the memory of the process
//! that holds the documents stops growing: about the documents, plus the undo history's limit (`UNDO_HISTORY_BYTES`, per document), plus a constant.
//!
//! The service is a child process (`ibisOffice-mcp`, standard input and output), with a memory limit the test sets (`CHILD_LIMIT`: on Windows a Job Object's process
//! memory limit, so the system ends it there; on every system the test reads its memory and ends it past the limit), so that a history without a limit does not take the
//! machine with it. The memory is read six times a run (the design: every 500 of 3,000 commands) (Windows: `PrivateUsage`; Linux: `VmRSS`; macOS: the resident size `ps` gives). Nothing is timed: the
//! counts and the bytes decide.
//!
//! They are heavy (thousands of commands of about 1 MB): `#[ignore]`, run in the morning's full run (04:00-11:00, docs/rule/testRule.md 7):
//! `cargo test --release -p ibis-mcp --test issue350_undo_memory -- --ignored --test-threads=1`. T35 runs on Windows (the design's (d)) against a window program
//! started by scripts/win-screen/start-ibis.ps1 (see the test).
//! `IBIS_ISSUE350_SMOKE=1` divides the counts by 10 (a check of the test itself, any time).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ibis_doc_model::command::UNDO_HISTORY_BYTES;
use serde_json::{Value, json};

const MIB: u64 = 1 << 20;
/// M3: the limit the test sets on the child (1 GiB): a history without a limit (about 1 MB a step, 3,000 steps) passes it, one with the limit stays far under it.
const CHILD_LIMIT: u64 = 1 << 30;
/// A test's number of commands: the design's, or with `IBIS_ISSUE350_SMOKE=1` a smaller one (a check of the test itself in a minute, outside the morning's run) that
/// still passes the 64 MiB limit several times over where the test's steps are large (300 of 1 MB, 1,500 of 100 KB), so the plateau is still what is checked.
fn count(design: usize, smoke: usize) -> usize {
    if std::env::var("IBIS_ISSUE350_SMOKE").is_ok_and(|v| v == "1") { smoke } else { design }
}

/// The commands of T31, T34 and T35 (the design: 3,000 of 1 MB).
fn edits() -> usize {
    count(3_000, 300)
}

/// How often the memory is read: six readings in a run (the design: every 500 of 3,000).
fn read_every(total: usize) -> usize {
    (total / 6).max(1)
}

/// The undo history's limit of one document, in bytes.
fn budget() -> u64 {
    UNDO_HISTORY_BYTES as u64
}

/// A folder of this test's own under target/ (emptied first).
fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests/issue350").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A blank file of the kind, written into `dir` as `name`.
fn blank(dir: &Path, name: &str, kind: ibis_formats::Kind) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, ibis_formats::blank_file(kind).unwrap()).unwrap();
    path
}

/// The memory of a process the way M3 reads it (bytes).
#[cfg(windows)]
fn memory_of(child: &Child) -> u64 {
    use std::os::windows::io::AsRawHandle;
    memory_of_handle(windows::Win32::Foundation::HANDLE(child.as_raw_handle()))
}

/// A process's private bytes (`PrivateUsage`), or 0 when it cannot be read (it has ended).
#[cfg(windows)]
fn memory_of_handle(process: windows::Win32::Foundation::HANDLE) -> u64 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: the handle is alive while the caller holds it; the counters are the size given.
    let read = unsafe { GetProcessMemoryInfo(process, &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS, counters.cb) };
    if read.is_err() {
        return 0;
    }
    counters.PrivateUsage as u64
}

#[cfg(target_os = "linux")]
fn memory_of(child: &Child) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", child.id())).unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        .map_or(0, |kb| kb * 1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn memory_of(child: &Child) -> u64 {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &child.id().to_string()])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    out.trim().parse::<u64>().map_or(0, |kb| kb * 1024)
}

/// The system's limit on a process (a Job Object that ends it past `limit` and when the test lets the job go). Windows only: elsewhere the test's own reading ends it.
#[cfg(windows)]
struct Limit(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Limit {
    fn on(child: &Child, limit: u64) -> Self {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        // SAFETY: a new unnamed job; the information is the extended limits' own struct and size; the process handle is the child's, alive while `child` is.
        unsafe {
            let job = CreateJobObjectW(None, windows::core::PCWSTR::null()).expect("a job object");
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            info.ProcessMemoryLimit = limit as usize;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .expect("the job's limit");
            AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).expect("the child in the job");
            Self(job)
        }
    }
}

#[cfg(windows)]
impl Drop for Limit {
    fn drop(&mut self) {
        // SAFETY: the job's own handle, closed once; KILL_ON_JOB_CLOSE ends what is still in it.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(not(windows))]
struct Limit;

#[cfg(not(windows))]
impl Limit {
    fn on(_child: &Child, _limit: u64) -> Self {
        Self
    }
}

/// The MCP service in a child process with a memory limit.
struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
    limit: u64,
    _limit: Limit,
}

impl Mcp {
    fn start(dir: &Path, limit: u64, extra: &[&str], env: &[(&str, &str)]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibisOffice-mcp"));
        command
            .arg("--allow-dir")
            .arg(dir)
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in env {
            command.env(k, v);
        }
        let mut child = command.spawn().unwrap();
        let system_limit = Limit::on(&child, limit);
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            id: 0,
            limit,
            _limit: system_limit,
        }
    }

    /// A tool's structured result; a tool error or a protocol error fails the test, and so does the child's end (the memory limit).
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.id += 1;
        writeln!(
            self.stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": self.id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
        )
        .unwrap_or_else(|_| self.ended(name));
        let mut line = String::new();
        if self.stdout.read_line(&mut line).unwrap_or(0) == 0 {
            self.ended(name);
        }
        let answer: Value = serde_json::from_str(&line).unwrap();
        let result = &answer["result"];
        assert!(result.is_object() && result["isError"] != true, "{name}: {}", &line[..line.len().min(400)]);
        result["structuredContent"].clone()
    }

    fn ended(&mut self, name: &str) -> ! {
        let status = self.child.try_wait().ok().flatten();
        panic!("{name}: the service ended (at the memory limit of {} MiB?): {status:?}", self.limit / MIB);
    }

    /// The child's memory now; past the limit the child is ended and the test fails (the system does it on Windows, this on the others).
    fn memory(&mut self) -> u64 {
        let bytes = memory_of(&self.child);
        if bytes > self.limit {
            let _ = self.child.kill();
            panic!("the service passed the memory limit of {} MiB: {} MiB", self.limit / MIB, bytes / MIB);
        }
        bytes
    }

    fn open(&mut self, path: &Path) -> String {
        self.call("app_open_document", json!({ "path": path.to_string_lossy() }))["document_id"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The readings of one run: (commands done, bytes).
struct Readings {
    what: String,
    after_open: u64,
    list: Vec<(usize, u64)>,
}

impl Readings {
    fn new(what: &str, after_open: u64) -> Self {
        eprintln!("{what}: after open {} MiB", after_open / MIB);
        Self {
            what: what.to_string(),
            after_open,
            list: Vec::new(),
        }
    }

    fn read(&mut self, done: usize, bytes: u64) {
        eprintln!("{}: {done} commands, {} MiB", self.what, bytes / MIB);
        self.list.push((done, bytes));
    }

    /// The design's pass of T31: (2) from half the commands on, the readings stay within a quarter of the limit (the growth has stopped); (3) the most is at most the
    /// memory after opening, twice the limit and 64 MiB. `histories`: how many documents keep a history (T34: every open document has its own limit, decision 5).
    fn check(&self, total: usize, histories: u64) {
        self.check_with_caches(total, histories, 0);
    }

    /// `check`, where the process also keeps caches that fill up to their bounds and are let go (`caches`: the sum of those bounds, T35's window): (2) is then a quarter of
    /// the limit and the caches' bounds.
    fn check_with_caches(&self, total: usize, histories: u64, caches: u64) {
        let limit = budget() * histories;
        let late: Vec<u64> = self.list.iter().filter(|(n, _)| *n >= total / 2).map(|(_, b)| *b).collect();
        assert!(!late.is_empty(), "{}: readings in the second half", self.what);
        let spread = late.iter().max().unwrap() - late.iter().min().unwrap();
        assert!(
            spread <= limit / 4 + caches,
            "{}: from {} commands on the memory still grows: {} MiB apart (at most {} MiB): {:?}",
            self.what,
            total / 2,
            spread / MIB,
            (limit / 4 + caches) / MIB,
            self.mib()
        );
        let most = self.list.iter().map(|(_, b)| *b).max().unwrap();
        let bound = self.after_open + 2 * limit + 64 * MIB;
        assert!(
            most <= bound,
            "{}: {} MiB at the most, more than {} MiB (after open) + 2 x {} MiB + 64 MiB: {:?}",
            self.what,
            most / MIB,
            self.after_open / MIB,
            limit / MIB,
            self.mib()
        );
    }

    fn mib(&self) -> Vec<(usize, u64)> {
        self.list.iter().map(|(n, b)| (*n, b / MIB)).collect()
    }
}

/// T31's command: A1:J100 (1,000 cells) each with 1 KB of text, different at each `i` (the step to undo is about 1 MB; the workbook does not grow).
fn thousand_cells(i: usize) -> Value {
    let text = format!("{i:07}{}", "x".repeat(1017));
    let row: Vec<&str> = vec![text.as_str(); 10];
    json!(vec![row; 100])
}

/// T32's 100 KB of text, different at each `i`, no line break.
fn hundred_kb(i: usize) -> String {
    format!("{i:07}{}", ["a", "b", "c"][i % 3].repeat(100 * 1024 - 7))
}

/// T31: a workbook, A1:J100 written 3,000 times with 1 KB in each cell (about 1 MB a step; without a limit some 3 GB).
#[test]
#[ignore = "heavy (3,000 commands of 1 MB, #350 T31): the morning's full run, --ignored"]
fn issue350_mcp_thousands_of_edits_plateau() {
    let dir = sandbox("t31");
    let path = blank(&dir, "t31.xlsx", ibis_formats::Kind::Workbook);
    let mut mcp = Mcp::start(&dir, CHILD_LIMIT, &[], &[]);
    let doc = mcp.open(&path);
    let sheet = mcp.call("xlsx_list_sheets", json!({ "document_id": doc }))["sheets"][0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    let mut readings = Readings::new("T31 xlsx", mcp.memory());
    let n = edits();
    for i in 1..=n {
        mcp.call(
            "xlsx_set_cells",
            json!({ "document_id": doc, "sheet": sheet, "range": "A1:J100", "values": thousand_cells(i) }),
        );
        if i % read_every(n) == 0 {
            let bytes = mcp.memory();
            readings.read(i, bytes);
        }
    }
    readings.check(n, 1);
}

/// T32: the same with a document (one paragraph of 100 KB replaced) and a presentation (a text box's 100 KB of text set), the document's size the same throughout.
#[test]
#[ignore = "heavy (2 x 3,000 commands of 100 KB, #350 T32): the morning's full run, --ignored"]
fn issue350_mcp_plateau_docx_pptx() {
    let dir = sandbox("t32");
    // The document: one paragraph of 100 KB, replaced by the next 100 KB each time.
    {
        let path = blank(&dir, "t32.docx", ibis_formats::Kind::Document);
        let mut mcp = Mcp::start(&dir, CHILD_LIMIT, &[], &[]);
        let doc = mcp.open(&path);
        mcp.call(
            "docx_insert_paragraph",
            json!({ "document_id": doc, "paragraph": 0, "position": "after", "text": hundred_kb(0) }),
        );
        let mut readings = Readings::new("T32 docx", mcp.memory());
        let n = count(3_000, 1_500);
        for i in 1..=n {
            mcp.call(
                "docx_replace_text",
                json!({ "document_id": doc, "find": hundred_kb(i - 1), "replace": hundred_kb(i), "match_case": true }),
            );
            if i % read_every(n) == 0 {
                let bytes = mcp.memory();
                readings.read(i, bytes);
            }
        }
        readings.check(n, 1);
    }
    // The presentation: a text box whose 100 KB of text is set each time.
    {
        let path = blank(&dir, "t32.pptx", ibis_formats::Kind::Presentation);
        let mut mcp = Mcp::start(&dir, CHILD_LIMIT, &[], &[]);
        let doc = mcp.open(&path);
        let frame = json!({ "x": 20, "y": 20, "width": 400, "height": 300 });
        let shape = mcp.call(
            "pptx_insert_shape",
            json!({ "document_id": doc, "slide": 1, "kind": "text_box", "frame": frame, "text": hundred_kb(0) }),
        )["shape"]
            .as_u64()
            .unwrap();
        let mut readings = Readings::new("T32 pptx", mcp.memory());
        let n = count(3_000, 1_500);
        for i in 1..=n {
            mcp.call("pptx_set_shape_text", json!({ "document_id": doc, "slide": 1, "shape": shape, "text": hundred_kb(i) }));
            if i % read_every(n) == 0 {
                let bytes = mcp.memory();
                readings.read(i, bytes);
            }
        }
        readings.check(n, 1);
    }
}

/// T33: many small commands, one cell 50,000 times. The memory stops at the limit and a constant; then everything is undone that the history kept: all 50,000 when
/// their sizes add up to the limit or less (the design's 要確認: it depends on what one step is counted at), the newest that fit otherwise, and the history never
/// keeps more than the limit's worth (the memory's bound).
#[test]
#[ignore = "heavy (50,000 commands, #350 T33): the morning's full run, --ignored"]
fn issue350_mcp_many_small_edits() {
    let small = count(50_000, 5_000);
    let dir = sandbox("t33");
    let path = blank(&dir, "t33.xlsx", ibis_formats::Kind::Workbook);
    let mut mcp = Mcp::start(&dir, CHILD_LIMIT, &[], &[]);
    let doc = mcp.open(&path);
    let sheet = mcp.call("xlsx_list_sheets", json!({ "document_id": doc }))["sheets"][0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    let mut readings = Readings::new("T33 xlsx one cell", mcp.memory());
    for i in 1..=small {
        mcp.call("xlsx_set_cells", json!({ "document_id": doc, "sheet": sheet, "range": "A1", "values": i }));
        if i % read_every(small) == 0 {
            let bytes = mcp.memory();
            readings.read(i, bytes);
        }
    }
    readings.check(small, 1);
    let undo = mcp.call("app_undo_document", json!({ "document_id": doc, "count": small + 1 }));
    let undone = undo["undone"].as_u64().unwrap() as usize;
    eprintln!("T33: {undone} of {small} steps undone");
    assert!(undone > 0 && undone <= small, "T33: the steps undone: {undo}");
    // What the oldest undone step leaves: the value before it (empty when all were undone).
    let a1 = mcp.call("xlsx_get_cells", json!({ "document_id": doc, "sheet": sheet, "range": "A1" }))["rows"][0][0].clone();
    if undone == small {
        assert!(a1.is_null(), "T33: everything undone, A1 empty: {a1}");
    } else {
        assert_eq!(
            a1.as_f64(),
            Some((small - undone) as f64),
            "T33: {undone} undone, A1 holds the value of the step before the oldest undone"
        );
    }
}

/// T34: as many documents as the service opens (`max_documents`, 8 by default), T31 on each in turn. Every document has its own limit (decision 5: per document,
/// fixed), so the total stops at 8 x the limit and a constant.
#[test]
#[ignore = "heavy (8 x 3,000 commands of 1 MB, #350 T34): the morning's full run, --ignored"]
fn issue350_mcp_all_documents() {
    const DOCUMENTS: usize = 8;
    let dir = sandbox("t34");
    // 8 histories at their limit (8 x 64 MiB) twice over and the documents: the child's limit is the bound of the pass and more (2 GiB).
    let limit = 2 * CHILD_LIMIT;
    let mut mcp = Mcp::start(&dir, limit, &[], &[]);
    let mut docs = Vec::new();
    for k in 0..DOCUMENTS {
        let path = blank(&dir, &format!("t34-{k}.xlsx"), ibis_formats::Kind::Workbook);
        let doc = mcp.open(&path);
        let sheet = mcp.call("xlsx_list_sheets", json!({ "document_id": doc }))["sheets"][0]["name"]
            .as_str()
            .unwrap()
            .to_string();
        docs.push((doc, sheet));
    }
    let mut readings = Readings::new("T34 8 workbooks", mcp.memory());
    let total = edits() * DOCUMENTS;
    for i in 1..=total {
        let (doc, sheet) = &docs[i % DOCUMENTS];
        mcp.call(
            "xlsx_set_cells",
            json!({ "document_id": doc, "sheet": sheet, "range": "A1:J100", "values": thousand_cells(i) }),
        );
        if i % read_every(total) == 0 {
            let bytes = mcp.memory();
            readings.read(i, bytes);
        }
    }
    readings.check(total, DOCUMENTS as u64);
}

/// T35 (Windows, the design's (d)): a window's document (`--running-app`) written 3,000 times as T31; the memory of the window program (ibisOffice) stops growing.
///
/// The window program is not started by the test: it is started the way every agent starts it (scripts/win-screen/start-ibis.ps1, with the dialog watch running), with a
/// link of its own so that neither the user's ibisOffice nor the user's link is touched, and the test is given its process and its link:
///
/// ```text
/// $env:IBIS_LIVE_LINK = '\\.\pipe\ibisOffice-live-issue350-t35'
/// scripts\win-screen\start-ibis.ps1 -Exe target\release\ibisOffice.exe -File target\mcp-tests\issue350-t35.xlsx   # prints the PID
/// $env:IBIS_ISSUE350_APP_PID = '<the PID>'
/// cargo test --release -p ibis-mcp --test issue350_undo_memory issue350_running_app_plateau -- --ignored
/// ```
///
/// The workbook is any xlsx (a blank one: `IBIS_ISSUE350_APP_FILE` names it when it is not `issue350-t35.xlsx`). The window program is ended by whoever started it.
#[cfg(windows)]
#[test]
#[ignore = "heavy, and the window program on the screen (#350 T35, Windows): the morning's full run, --ignored, with IBIS_ISSUE350_APP_PID and IBIS_LIVE_LINK"]
fn issue350_running_app_plateau() {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let pid: u32 = std::env::var("IBIS_ISSUE350_APP_PID")
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .expect("T35: IBIS_ISSUE350_APP_PID, the window program started by start-ibis.ps1");
    let link = std::env::var("IBIS_LIVE_LINK")
        .ok()
        .filter(|l| !l.is_empty())
        .expect("T35: IBIS_LIVE_LINK, the window program's own link (not the user's)");
    let file = std::env::var("IBIS_ISSUE350_APP_FILE").unwrap_or_else(|_| "issue350-t35.xlsx".into());
    // SAFETY: a handle to read the window program's memory counters only, closed at the end of the test.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.expect("T35: the window program is running");
    struct Close(windows::Win32::Foundation::HANDLE);
    impl Drop for Close {
        fn drop(&mut self) {
            // SAFETY: the handle opened above, closed once.
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
    let process = Close(process);
    // The window program's own bound (it draws: more than the service): 3 GiB. Past it the test fails (the program is not ended here: its starter ends it).
    let window_limit = 3 * CHILD_LIMIT;
    let window_memory = || {
        let bytes = memory_of_handle(process.0);
        assert!(bytes > 0, "T35: the window program {pid} has ended");
        assert!(bytes <= window_limit, "T35: the window program passed {} MiB: {} MiB", window_limit / MIB, bytes / MIB);
        bytes
    };
    let dir = sandbox("t35");
    let mut mcp = Mcp::start(&dir, CHILD_LIMIT, &["--running-app"], &[("IBIS_LIVE_LINK", &link)]);
    let listed = mcp.call("app_list_window_documents", json!({}));
    let doc = listed["documents"]
        .as_array()
        .and_then(|l| l.iter().find(|d| d.to_string().contains(&file)))
        .and_then(|d| d["document_id"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| panic!("T35: the window program has {file} open: {listed}"));
    let sheet = mcp.call("xlsx_list_sheets", json!({ "document_id": doc }))["sheets"][0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    let mut readings = Readings::new("T35 window", window_memory());
    let n = edits();
    for i in 1..=n {
        mcp.call(
            "xlsx_set_cells",
            json!({ "document_id": doc, "sheet": sheet, "range": "A1:J100", "values": thousand_cells(i) }),
        );
        if i % read_every(n) == 0 {
            let bytes = window_memory();
            readings.read(i, bytes);
        }
    }
    // The design's pass of T35 is that the window's memory stops. The window draws what it shows of the 1,000 cells of 1 KB, and what it keeps for drawing grows with
    // the first edits apart from the history (on 2026-12-08: 129 MiB after opening, 301 MiB after 50 commands); the bound (3) is measured from the first reading.
    readings.after_open = readings.list[0].1;
    // The window's caches of drawn text fill up to their bounds and are let go again (a saw, not a growth: 2026-12-09, 6,000 commands stayed between 380 and 422 MiB, 41 and 44 MiB
    // apart): the DirectWrite lines `layout_line` keeps (`LAYOUT_CACHE_BYTES` of the gpui-pre-windows fork, started again when full) and the sheet's two generations of shaped
    // lines (`SHAPED_TEXTS_BYTES` each). Their bounds are read from the sources, so that the test follows them.
    let caches = source_const("forks/gpui-pre-windows/src/direct_write.rs", "LAYOUT_CACHE_BYTES") + 2 * source_const("crates/ibis-office-xlsx/src/sheet_view.rs", "SHAPED_TEXTS_BYTES");
    readings.check_with_caches(n, 1, caches);
}

/// The value of `const <name>: usize = <a> << <b>;` or `= <a>;` in a source file of the workspace (T35: the bounds of the window's caches).
#[cfg(windows)]
fn source_const(file: &str, name: &str) -> u64 {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("T35: {}: {e}", path.display()));
    let line = text.lines().find(|l| l.trim_start().starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("T35: no const {name} in {file}"));
    let value = line.split('=').nth(1).and_then(|v| v.split(';').next()).map(str::trim).unwrap_or_else(|| panic!("T35: {line}"));
    let number = |t: &str| t.trim().replace('_', "").parse::<u64>().unwrap_or_else(|_| panic!("T35: {line}"));
    match value.split_once("<<") {
        Some((a, b)) => number(a) << number(b),
        None => number(value),
    }
}
