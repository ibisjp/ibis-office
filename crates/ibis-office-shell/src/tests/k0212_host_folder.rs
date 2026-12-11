// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0212 (design `tasks/doc/test-design/K0212-K0213-web-ai-files.md` 5.1; the numbers are that document's): the AI Assistant's folder tools on a document the host gave read the host's
//! folder (`listFolder` with the purpose 'ai', `readFile`), not the disk, and leave the open document as it was. The host is a `MemoryHost` with its AI (`set_ai`): the browser's way, on the desktop build.
use std::rc::Rc;

use serde_json::Value;

use super::Scenario;
use crate::ai::host_chat::{HostEvent, HostRequest};
use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0212_a1_the_folder_tools_read_the_hosts_folder_and_leave_the_document", a1_reads_the_hosts_folder),
        ("shell::k0212_a2_without_the_folder_or_readfile_the_tools_say_the_folder_cannot_be_read", a2_unavailable),
    ]
}

/// The settings of this scenario only (a folder of its own; none of the user's).
struct Fresh;
impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the scenarios run one at a time on the main thread; nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Fresh
    }
}
impl Drop for Fresh {
    fn drop(&mut self) {
        host::uninstall();
        // SAFETY: as in `new`.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
    }
}

/// The fake AI: calls `calls` (name, JSON arguments), one a round, then answers 「了解」.
fn script(calls: Vec<(&'static str, &'static str)>) -> impl Fn(&HostRequest) -> Vec<HostEvent> + 'static {
    move |request: &HostRequest| {
        let last_user = request.messages.iter().rposition(|m| m.role == crate::ai::chat::Role::User).unwrap_or(0);
        let done = request.messages[last_user..].iter().filter(|m| m.role == crate::ai::chat::Role::Tool).count();
        match calls.get(done) {
            Some((name, args)) => vec![HostEvent::ToolCall { index: 0, id: Some(format!("c{done}")), name: Some(name.to_string()), args: args.to_string() }, HostEvent::Done],
            None => vec![HostEvent::Text("了解".into()), HostEvent::Done],
        }
    }
}

/// A host whose folder "ROOTNAME-7f3a" holds the OKF files of the desktop's tests and a workbook, opened from the host (`folder`: whether the host said which folder it is in).
fn start(name: &str, calls: Vec<(&'static str, &'static str)>, caps: HostCapabilities, folder: bool) -> (Fresh, Scenario, MemoryHost, String) {
    let fresh = Fresh::new(name);
    crate::ai::connection::replace_vault_for_scenarios();
    let mem = MemoryHost::new();
    let root = mem.add_folder(None, "ROOTNAME-7f3a", true);
    let metrics = mem.add_folder(Some(&root), "metrics", true);
    let notes = mem.add_folder(Some(&root), "notes", true);
    mem.add_file(Some(&metrics), "revenue.md", b"---\ntype: Metric\n---\nRevenue. See [[churn]] and [[notes/plan]].\n");
    mem.add_file(Some(&metrics), "churn.md", b"---\ntype: Metric\n---\nChurn.\n");
    mem.add_file(Some(&notes), "plan.md", b"---\ntype: Plan\n---\nThe plan.\n");
    mem.add_file(Some(&root), ".secret.md", b"---\ntype: Metric\n---\n");
    let bytes = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("a blank workbook");
    let file = mem.add_file(Some(&root), "book.xlsx", &bytes);
    mem.set_ai(AiStatus { enabled: true, label: Some("host AI".into()), destination: Some("works.example.jp".into()), max_chars: None }, script(calls));
    host::install(Rc::new(mem.clone()), caps, HostOptions::default());
    mem.set_current(Some(&file));
    let version = mem.version_of(&file).expect("version");
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    let folder_id = folder.then_some(root);
    s.update(|e, w, cx| e.host_load("book.xlsx".into(), bytes, version, folder_id, false, None, true, w, cx).expect("the host's document opens"));
    s.settle();
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if host::ai_status().is_some() {
            break;
        }
        s.wait(20);
    }
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    (fresh, s, mem, file)
}

fn send(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..600 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the work did not end");
}

/// The text of the last message of each request the host's AI was given (the result of the tool of the round before).
fn last_texts(mem: &MemoryHost) -> Vec<String> {
    mem.ai_requests().iter().map(|r| r["messages"].as_array().and_then(|m| m.last()).and_then(|m| m["text"].as_str()).unwrap_or_default().to_string()).collect()
}

fn caps() -> HostCapabilities {
    HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() }
}

/// K-A1 (R1, R5, R8): 「metrics の Metric を読んで」: the second send has the listing, the third the text; the document's name, dirty mark and version are as they were; no `openFile`.
fn a1_reads_the_hosts_folder() {
    let (_fresh, mut s, mem, file) = start("shell::k0212_a1", vec![("app_list_folder_files", r#"{"query":"type:metric"}"#), ("app_get_folder_file", r#"{"path":"[[churn]]","from":"metrics/revenue.md"}"#)], caps(), true);
    let version = mem.version_of(&file);
    let dirty = s.with(|e, _| e.is_dirty());
    send(&mut s, "metrics の Metric を読んで");
    let texts = last_texts(&mem);
    assert_eq!(texts.len(), 3, "three sends: the ask, the listing, the text: {texts:?}");
    let listing: Value = serde_json::from_str(&texts[1]).unwrap_or_default();
    assert_eq!(listing, serde_json::json!({"files": ["metrics/churn.md", "metrics/revenue.md"], "next": null}), "the listing: {}", texts[1]);
    let read: Value = serde_json::from_str(&texts[2]).unwrap_or_default();
    assert_eq!(read["path"], "metrics/churn.md", "the link from the file next to it: {}", texts[2]);
    assert!(read["text"].as_str().unwrap_or_default().contains("Churn."), "the text: {}", texts[2]);
    let calls = mem.calls();
    assert!(calls.iter().any(|c| c == "listFolder") && calls.iter().any(|c| c == "readFile"), "the host was asked: {calls:?}");
    assert!(!calls.iter().any(|c| c == "openFile"), "openFile is not used: {calls:?}");
    assert_eq!(mem.version_of(&file), version, "the document's version is the same");
    assert_eq!(s.with(|e, _| e.is_dirty()), dirty, "the dirty mark is the same");
    assert_eq!(s.with(|e, _| e.host.binding.as_ref().map(|b| b.version.clone())), version, "the editor's version is the same");
    let sent = serde_json::to_string(&mem.ai_requests()).unwrap();
    assert!(!sent.contains("ROOTNAME-7f3a") && !sent.contains("\"d1\"") && !sent.contains("2026-11-15T09:30"), "no folder name, id or time is sent");
    assert_eq!(s.with(|e, _| e.ai_chat.messages.last().map(|m| m.text.clone())), Some("了解".to_string()), "the answer goes on");
}

/// K-A2 (R6): a document the host gave without its folder, and a host without `readFile`: `folder_unavailable`, without the desktop's "save it first"; the panel goes on.
fn a2_unavailable() {
    for (case, caps, folder) in [("no folder", caps(), false), ("no readFile", HostCapabilities { read_file: false, ..caps() }, true)] {
        let (fresh, mut s, mem, _) = start("shell::k0212_a2", vec![("app_list_folder_files", "{}")], caps, folder);
        send(&mut s, "フォルダーを見て");
        let texts = last_texts(&mem);
        assert!(texts.get(1).is_some_and(|t| t.contains("folder_unavailable") && !t.contains("save it first")), "{case}: {texts:?}");
        assert!(!mem.calls().iter().any(|c| c == "listFolder" || c == "readFile"), "{case}: the host is not asked: {:?}", mem.calls());
        assert_eq!(s.with(|e, _| e.ai_chat.messages.last().map(|m| m.text.clone())), Some("了解".to_string()), "{case}: the answer goes on");
        drop(s);
        drop(fresh);
    }
}
