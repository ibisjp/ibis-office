// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0194 (design `tasks/doc/test-design/K0194.md`; the numbers are that document's), the AI Assistant end to end with a fake AI on this computer that calls the tools a real one would:
//! - E1, E2: asked for a chart and a shape on the sheet, the AI finds the tool through the categories and the window has the chart and the shape (the user's own ask: 「ツールがないと言っています」);
//! - F1 to F5: a local file by its full path: the first read in a folder outside the document's asks the person (allow, deny), the file's words go to the AI only when allowed, a second file of that
//!   folder is not asked again, the document's own folder is never asked; a .docx at a full path is opened and read; F6, F7: the answers (allow and deny) are kept while the app runs, not after;
//! - G1 to G3: a file dropped on the panel is attached (its words go with the message, nothing is asked); the panel has an attach button;
//! - H1: the documents of the other windows (a .docx and a PDF in the same process) are listed and read.
//!
//! The marks they read (the implementer draws them): `ai-file-access-allow`, `ai-file-access-deny` (the question about a folder), `ai-panel-attach` (the button), `ai-attachment-{i}` (an attached file),
//! `ai-panel-input` (the input's bounds, where a file is dropped). The tools' names are the design's section 3.
use super::{Scenario, button_probe as buttons};
use crate::ai::client::fake::{FakeAi, Recorded};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0194_e1_e2_asked_for_a_chart_and_a_shape_the_ai_finds_the_tools_and_makes_them", e1_e2_chart_and_shape),
        ("shell::k0194_f1_f2_a_file_outside_the_folder_is_read_only_when_the_person_allows", f1_f2_allow),
        ("shell::k0194_f3_a_denied_file_is_not_read", f3_deny),
        ("shell::k0194_f4_the_documents_own_folder_is_not_asked", f4_own_folder),
        ("shell::k0194_f5_a_docx_at_a_full_path_is_opened_and_read", f5_docx_full_path),
        ("shell::k0194_f6_a_denied_folder_is_not_asked_again_while_the_app_runs", f6_deny_remembered),
        ("shell::k0194_f7_the_answers_are_forgotten_when_the_app_ends", f7_forgotten_on_restart),
        ("shell::k0194_g1_g2_a_file_dropped_on_the_panel_goes_with_the_message", g1_g2_drop),
        ("shell::k0194_g3_the_panel_has_an_attach_button", g3_attach_button),
        ("shell::k0194_h1_the_other_windows_documents_and_a_pdf_are_read", h1_other_windows),
        ("shell::k0194_i1_a_simple_read_takes_two_round_trips", i1_read_two_trips),
        ("shell::k0194_i2_a_chart_takes_three_round_trips_at_most", i2_chart_three_trips),
        ("shell::k0194_i3_ten_asks_in_one_window_do_not_reach_the_limit", i3_ten_asks),
        ("shell::k0194_i4_two_windows_send_alternately_each_with_its_own_screens_tools", i4_two_windows),
    ]
}

pub fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const WORD: &str = "K0194-UNIQUE-WORD-7f3a";

/// What the fake AI does next, from the user's last words and the results of the tools so far (the `tool` messages of the conversation since that message): a tool to call, or `None` to answer in words.
type Brain = Arc<dyn Fn(&str, &[String]) -> Option<(String, Value)> + Send + Sync>;

fn fake_with(brain: Brain) -> FakeAi {
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let words = messages.get(last_user).and_then(|m| m["content"].as_str()).unwrap_or("").to_string();
        let results: Vec<String> = messages[last_user..].iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().map(str::to_string).unwrap_or_else(|| m["content"].to_string())).collect();
        let chunk = match brain(&words, &results) {
            Some((name, args)) => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":format!("c{}", results.len()),"function":{"name": name, "arguments": args.to_string()}}]}}]}),
            None => json!({"choices":[{"delta":{"content": "了解"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }))
}

fn open_with(fake: &FakeAi, file: &Path) -> Scenario {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k194".into(), name: "k194".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k194");
    connection::set_apply_mode(ApplyMode::Auto);
    let mut s = Scenario::open(&file.to_string_lossy());
    // `Scenario::open` works on a copy in the scenario's own folder; the document's own folder, for the folder the tests name (`doc/`), is the file's place.
    let place = file.to_path_buf();
    s.update(move |e, _, _| e.set_file_path(Some(place)));
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn fresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn send(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
}

/// Wait until the work ends, or until `mark` is drawn (a question that waits for the person). `true`: the mark is there.
fn wait_idle_or(s: &mut Scenario, mark: Option<&str>) -> bool {
    for _ in 0..300 {
        if let Some(mark) = mark {
            fresh(s);
            if buttons::bounds(mark).is_some() {
                return true;
            }
        }
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            return false;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the work did not end");
}

/// The bodies of the questions the fake was sent (POST), in order.
fn posts(fake: &FakeAi) -> Vec<String> {
    fake.all().into_iter().filter(|r| r.method == "POST").map(|r| r.body).collect()
}

/// The results of the tools in the last question (what the AI was given back), as the brain sees them.
fn last_results(fake: &FakeAi) -> Vec<String> {
    let Some(body) = posts(fake).pop() else { return Vec::new() };
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
    messages[last_user..].iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().map(str::to_string).unwrap_or_else(|| m["content"].to_string())).collect()
}

/// A folder of its own under the scenarios' folder, with `files` copied from `test/editing` and text files of its own.
fn sandbox(name: &str) -> PathBuf {
    let dir = crate::scenario::scenario_dir(name).join("k0194");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("doc")).unwrap();
    std::fs::create_dir_all(dir.join("outside")).unwrap();
    std::fs::create_dir_all(dir.join("outside2")).unwrap();
    let root = crate::scenario::repo_root();
    std::fs::copy(root.join("test/editing/xlsx-sales.xlsx"), dir.join("doc/xlsx-sales.xlsx")).unwrap();
    std::fs::copy(root.join("test/editing/docx-report.docx"), dir.join("outside2/report.docx")).unwrap();
    std::fs::write(dir.join("outside/note.txt"), format!("メモ {WORD} おわり")).unwrap();
    std::fs::write(dir.join("outside/second.md"), format!("# 二つめ\n\n{WORD}-2\n")).unwrap();
    std::fs::write(dir.join("doc/inside.txt"), format!("同じフォルダー {WORD}-in")).unwrap();
    dir.canonicalize().unwrap()
}

/// The fake that finds `target` through the categories (the categories, then each category's tools until one lists it) and calls it with `args`.
fn finder(target: &'static str, args: Value) -> impl Fn(&[String]) -> Option<(String, Value)> {
    move |results: &[String]| {
        if results.is_empty() {
            return Some(("app_list_tool_categories".into(), json!({})));
        }
        let cats: Value = serde_json::from_str(&results[0]).unwrap_or_default();
        let ids: Vec<String> = cats["categories"].as_array().cloned().unwrap_or_default().iter().filter_map(|c| c["id"].as_str().map(str::to_string)).collect();
        if let Some(j) = results.iter().skip(1).position(|r| r.contains(&format!("\"{target}\""))) {
            let found_at = j + 1;
            return (results.len() == found_at + 1).then(|| (target.to_string(), args.clone()));
        }
        let tried = results.len() - 1;
        ids.get(tried).map(|id| ("app_list_category_tools".to_string(), json!({ "category": id })))
    }
}

fn tool(s: &mut Scenario, name: &str, args: Value) -> String {
    let id = s.update(|e, _, cx| e.ai_window_id(cx));
    let name = name.to_string();
    s.with_app(move |app| crate::ai::tools::call(app, &id, &name, &args).map(|v| v.to_string()).unwrap_or_else(|e| format!("error: {e}")))
}

/// E1, E2: 「グラフを作って」 and 「図形を入れて」: the fake AI finds `xlsx_insert_chart` and `xlsx_insert_shape` through the categories; the chart and the shape are on the sheet of the window.
fn e1_e2_chart_and_shape() {
    let _probe = buttons::Probe::new();
    let chart = finder("xlsx_insert_chart", json!({ "sheet": "月次売上", "kind": "column", "data_range": "A1:C6", "title": "K0194 グラフ" }));
    let shape = finder("xlsx_insert_shape", json!({ "sheet": "月次売上", "kind": "rect", "frame": { "x": 300, "y": 40, "width": 120, "height": 60 }, "text": "K0194 図形" }));
    let fake = fake_with(Arc::new(move |words, results| if words.contains("グラフ") { chart(results) } else { shape(results) }));
    let dir = sandbox("shell::k0194_e1_e2");
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "売上のグラフを作って");
    wait_idle_or(&mut s, None);
    let results = last_results(&fake);
    assert!(results.iter().all(|r| !r.starts_with("error:")), "no tool failed: {results:?}");
    let charts = tool(&mut s, "xlsx_list_charts", json!({ "sheet": "月次売上" }));
    assert!(charts.contains("K0194 グラフ"), "the chart is on the sheet: {charts}; the AI was given {} results: {:?}; the error: {:?}", results.len(), results.iter().map(|r| r.chars().take(80).collect::<String>()).collect::<Vec<_>>(), s.with(|e, _| e.ai_chat.error().map(|x| (x.summary, x.detail.clone()))));
    send(&mut s, "図形を入れて");
    wait_idle_or(&mut s, None);
    assert!(tool(&mut s, "xlsx_list_shapes", json!({ "sheet": "月次売上" })).contains("K0194 図形"), "the shape is on the sheet");
}

fn read_brain(path: PathBuf) -> Brain {
    Arc::new(move |_, results| results.is_empty().then(|| ("app_get_folder_file".to_string(), json!({ "path": path.to_string_lossy() }))))
}

/// F1, F2: a text file by its full path, in a folder outside the document's: the person is asked first; until then nothing of it went to the AI; allowed, its words go; a second file of that folder is not
/// asked again.
fn f1_f2_allow() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f1_f2");
    let paths = [dir.join("outside/note.txt"), dir.join("outside/second.md")];
    let p2 = paths.clone();
    let fake = fake_with(Arc::new(move |words, results| {
        let path = if words.contains("二つめ") { &p2[1] } else { &p2[0] };
        results.is_empty().then(|| ("app_get_folder_file".to_string(), json!({ "path": path.to_string_lossy() })))
    }));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, &format!("{} を読んで", paths[0].display()));
    assert!(wait_idle_or(&mut s, Some("ai-file-access-allow")), "the person is asked about the folder");
    assert!(posts(&fake).iter().all(|b| !b.contains(WORD)), "nothing of the file went to the AI before the answer");
    buttons::click(&mut s, "ai-file-access-allow");
    wait_idle_or(&mut s, None);
    assert!(last_results(&fake).iter().any(|r| r.contains(WORD)), "allowed: the file's words went to the AI: {:?}", last_results(&fake));
    send(&mut s, &format!("{} の二つめも読んで", paths[1].display()));
    assert!(!wait_idle_or(&mut s, Some("ai-file-access-allow")), "the same folder is not asked again");
    assert!(last_results(&fake).iter().any(|r| r.contains(&format!("{WORD}-2"))), "the second file's words went: {:?}", last_results(&fake));
}

/// F3: denied: the AI is told the file cannot be read (an error), and nothing of it went.
fn f3_deny() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f3");
    let fake = fake_with(read_brain(dir.join("outside/note.txt")));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "読んで");
    assert!(wait_idle_or(&mut s, Some("ai-file-access-deny")), "the person is asked");
    buttons::click(&mut s, "ai-file-access-deny");
    wait_idle_or(&mut s, None);
    let results = last_results(&fake);
    assert!(results.iter().any(|r| r.starts_with("error:")), "the AI is told it was refused: {results:?}");
    assert!(posts(&fake).iter().all(|b| !b.contains(WORD)), "nothing of the file went");
}

/// F4: a file of the document's own folder, by its full path, is read without a question.
fn f4_own_folder() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f4");
    let fake = fake_with(read_brain(dir.join("doc/inside.txt")));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "読んで");
    assert!(!wait_idle_or(&mut s, Some("ai-file-access-allow")), "no question for the document's own folder");
    assert!(last_results(&fake).iter().any(|r| r.contains(&format!("{WORD}-in"))), "{:?}", last_results(&fake));
}

/// F5: a .docx at a full path (another folder): asked, allowed, opened (`app_open_document`) and its text read (`docx_get_text` with the `document_id` the opening gave).
fn f5_docx_full_path() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f5");
    let path = dir.join("outside2/report.docx");
    let fake = fake_with(Arc::new(move |_, results| match results.len() {
        0 => Some(("app_open_document".to_string(), json!({ "path": path.to_string_lossy() }))),
        1 => {
            let opened: Value = serde_json::from_str(&results[0]).unwrap_or_default();
            Some(("docx_get_text".to_string(), json!({ "document_id": opened["document_id"] })))
        }
        _ => None,
    }));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "report.docx を読んで");
    if wait_idle_or(&mut s, Some("ai-file-access-allow")) {
        buttons::click(&mut s, "ai-file-access-allow");
        wait_idle_or(&mut s, None);
    } else {
        panic!("the person is asked about the folder outside");
    }
    let results = last_results(&fake);
    assert_eq!(results.len(), 2, "opened and read: {results:?}");
    assert!(results.iter().all(|r| !r.starts_with("error:")), "{results:?}");
    assert!(results[1].chars().filter(|c| !c.is_whitespace()).count() > 20, "the document's text: {}", results[1]);
}

/// G1, G2: a text file dropped on the panel is attached (it is shown in the panel; nothing is asked though it is outside the document's folder) and its words go with the next message.
fn g1_g2_drop() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_g1_g2");
    let fake = fake_with(Arc::new(|_, _| None));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    fresh(&mut s);
    let at = buttons::bounds("ai-panel-input").unwrap_or_else(|| panic!("the input is marked `ai-panel-input` (drawn: {:?})", buttons::all())).center();
    s.drop_files((f32::from(at.x), f32::from(at.y)), vec![dir.join("outside/note.txt")]);
    fresh(&mut s);
    assert!(buttons::bounds("ai-attachment-0").is_some(), "the file is shown as attached");
    assert!(buttons::bounds("ai-file-access-allow").is_none(), "a dropped file is not asked about");
    assert_eq!(s.with(|e, _| e.file_path().map(|p| p.extension().map(|x| x.to_string_lossy().into_owned()))), Some(Some("xlsx".to_string())), "the drop did not open the file in the window");
    send(&mut s, "添付を読んで");
    wait_idle_or(&mut s, None);
    let first = posts(&fake).first().cloned().unwrap_or_default();
    assert!(first.contains(WORD), "the attached words went with the message");
}

/// G3: the panel has the attach button (what it opens is the system's file chooser: the OS check, `tasks/doc/requests/K0194-os-check.md`).
fn g3_attach_button() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_g3");
    let fake = fake_with(Arc::new(|_, _| None));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    fresh(&mut s);
    assert!(buttons::bounds("ai-panel-attach").is_some(), "the attach button is drawn: {:?}", buttons::all());
}

/// H1: a .docx and a PDF open in other windows of the same process: `app_list_window_documents` lists them, and the AI reads each by its `document_id` (`docx_get_text`, `app_get_pdf_text`).
fn h1_other_windows() {
    // K0214 D43 / Q25: this scenario verifies separate windows opened via `open_path_or_raise`.
    struct ModeGuard(crate::settings::MultipleFilesMode);
    impl Drop for ModeGuard {
        fn drop(&mut self) {
            crate::settings::set_multiple_files_mode(self.0);
        }
    }
    let _mode = ModeGuard(crate::settings::multiple_files_mode());
    crate::settings::set_multiple_files_mode(crate::settings::MultipleFilesMode::Window);
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_h1");
    let root = crate::scenario::repo_root();
    let pdf = dir.join("outside2/xlsb-sales.pdf");
    std::fs::copy(root.join("test/editing/xlsb-sales.pdf"), &pdf).unwrap();
    let fake = fake_with(Arc::new(|_, results| {
        let id_of = |ext: &str| -> Option<Value> {
            let listed: Value = serde_json::from_str(results.first()?).ok()?;
            let docs = listed.get("documents").or(listed.get("windows"))?.as_array()?.clone();
            docs.into_iter().find(|d| d.to_string().contains(ext)).map(|d| d["document_id"].clone())
        };
        match results.len() {
            0 => Some(("app_list_window_documents".to_string(), json!({}))),
            1 => id_of(".docx").map(|id| ("docx_get_text".to_string(), json!({ "document_id": id }))),
            2 => id_of(".pdf").map(|id| ("app_get_pdf_text".to_string(), json!({ "document_id": id }))),
            _ => None,
        }
    }));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    for path in [dir.join("outside2/report.docx"), pdf] {
        s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx));
        s.wait(1500);
        s.settle();
    }
    assert_eq!(s.window_count(), 3, "setup: three windows");
    send(&mut s, "ほかの窓の文書を読んで");
    wait_idle_or(&mut s, None);
    let results = last_results(&fake);
    assert_eq!(results.len(), 3, "listed, then the two read: {results:?}");
    assert!(results[0].contains("report.docx") && results[0].contains("xlsb-sales.pdf"), "the other windows are listed: {}", results[0]);
    for r in &results[1..] {
        assert!(!r.starts_with("error:") && r.chars().filter(|c| !c.is_whitespace()).count() > 20, "read: {r}");
    }
}

/// F6 (the commander's answer 3, 2026-12-08): a folder denied once is not asked about again while the app runs: the next read there is refused at once (an error to the AI, nothing of the file sent).
fn f6_deny_remembered() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f6");
    let fake = fake_with(read_brain(dir.join("outside/note.txt")));
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "読んで");
    assert!(wait_idle_or(&mut s, Some("ai-file-access-deny")), "asked the first time");
    buttons::click(&mut s, "ai-file-access-deny");
    wait_idle_or(&mut s, None);
    send(&mut s, "もう一度読んで");
    assert!(!wait_idle_or(&mut s, Some("ai-file-access-allow")), "the denied folder is not asked again");
    let results = last_results(&fake);
    assert!(results.iter().any(|r| r.starts_with("error:")), "refused at once: {results:?}");
    assert!(posts(&fake).iter().all(|b| !b.contains(WORD)), "nothing of the file went");
}

/// F7 (the commander's answer 3): the answers live as long as the app: after the app ends (here: the window and the app of the scenario go, and a new one starts with the same settings folder), the
/// allowed folder and the denied folder are asked about again; nothing of them is written to the settings.
fn f7_forgotten_on_restart() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("shell::k0194_f7");
    let allowed = dir.join("outside/note.txt");
    let denied = dir.join("outside2/report.docx");
    let (a, d) = (allowed.clone(), denied.clone());
    let fake = fake_with(Arc::new(move |words, results| {
        let path = if words.contains("二") { &d } else { &a };
        results.is_empty().then(|| ("app_get_folder_file".to_string(), json!({ "path": path.to_string_lossy() })))
    }));
    {
        let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
        send(&mut s, "一つめを読んで");
        assert!(wait_idle_or(&mut s, Some("ai-file-access-allow")), "asked (1)");
        buttons::click(&mut s, "ai-file-access-allow");
        wait_idle_or(&mut s, None);
        send(&mut s, "二つめを読んで");
        assert!(wait_idle_or(&mut s, Some("ai-file-access-deny")), "asked (2)");
        buttons::click(&mut s, "ai-file-access-deny");
        wait_idle_or(&mut s, None);
    }
    // Nothing of the answers in the settings folder.
    if let Some(settings) = std::env::var_os("IBIS_SETTINGS_DIR") {
        for entry in std::fs::read_dir(&settings).into_iter().flatten().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            assert!(!text.contains("outside"), "the answer about a folder is not kept in {:?}", entry.path());
        }
    }
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    send(&mut s, "一つめを読んで");
    assert!(wait_idle_or(&mut s, Some("ai-file-access-allow")), "after the app ends, the allowed folder is asked again");
    buttons::click(&mut s, "ai-file-access-deny");
    wait_idle_or(&mut s, None);
    send(&mut s, "二つめを読んで");
    assert!(wait_idle_or(&mut s, Some("ai-file-access-allow")), "and the denied one too");
    buttons::click(&mut s, "ai-file-access-deny");
    wait_idle_or(&mut s, None);
}


// ---- The cost of the tools: round trips and the characters sent (K0194, the commander's request of 2026-12-08). ----

/// A fake AI whose brain sees the whole body of the question (the tools it was told, the system words) too.
fn fake_seeing(brain: Arc<dyn Fn(&Value, &str, &[String]) -> Option<(String, Value)> + Send + Sync>) -> FakeAi {
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let words = messages.get(last_user).and_then(|m| m["content"].as_str()).unwrap_or("").to_string();
        let results: Vec<String> = messages[last_user..].iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().map(str::to_string).unwrap_or_else(|| m["content"].to_string())).collect();
        let chunk = match brain(&body, &words, &results) {
            Some((name, args)) => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":format!("c{}", results.len()),"function":{"name": name, "arguments": args.to_string()}}]}}]}),
            None => json!({"choices":[{"delta":{"content": "了解"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }))
}

/// How an AI goes to `target` (a tool of the spreadsheet screen with `args`): at once when it was told the tool; else by the category the system words name it in (the list of that category, then the call);
/// else by looking through the categories one after the other. The tool to call next, from the results of this ask so far.
fn route(body: &Value, results: &[String], target: &str, args: &Value) -> Option<(String, Value)> {
    let told = body["tools"].as_array().is_some_and(|t| t.iter().any(|t| t["function"]["name"] == target));
    if told {
        return results.is_empty().then(|| (target.to_string(), args.clone()));
    }
    let system = body["messages"][0]["content"].as_str().unwrap_or("");
    let named = system.lines().find(|l| l.contains(&format!(" {target}:"))).and_then(|l| l.strip_prefix('[')).and_then(|l| l.split(']').next()).map(str::to_string);
    if let Some(category) = named {
        return match results.len() {
            0 => Some(("app_list_category_tools".to_string(), json!({ "category": category }))),
            1 => Some((target.to_string(), args.clone())),
            _ => None,
        };
    }
    finder(Box::leak(target.to_string().into_boxed_str()), args.clone())(results)
}

fn economy_window(fake: &FakeAi) -> Scenario {
    let dir = sandbox("shell::k0194_economy");
    open_with(fake, &dir.join("doc/xlsx-sales.xlsx"))
}

/// What a send cost: the questions the fake got in this ask, and the size of the first.
fn trips_since(fake: &FakeAi, before: usize) -> (usize, usize) {
    let all = posts(fake);
    (all.len() - before, all.get(before).map_or(0, |b| b.chars().count()))
}

/// I1: 「A1を読んで」: the tool is told at once: the question, then the question with what was read: two round trips.
fn i1_read_two_trips() {
    let fake = fake_seeing(Arc::new(|body, _, results| route(body, results, "xlsx_get_cells", &json!({ "sheet": "月次売上", "range": "A1" }))));
    let mut s = economy_window(&fake);
    send(&mut s, "A1を読んで");
    wait_idle_or(&mut s, None);
    let (trips, first) = trips_since(&fake, 0);
    println!("K0194-METRIC i1 trips={trips} first_send_chars={first}");
    assert_eq!(trips, 2, "a simple read: the question, and the question with the result");
}

/// I2: 「グラフを作って」: three round trips at most (the category's tools, the call, the answer) and the chart is on the sheet.
fn i2_chart_three_trips() {
    let args = json!({ "sheet": "月次売上", "kind": "column", "data_range": "A1:C6", "title": "K0194 グラフ" });
    let fake = fake_seeing(Arc::new(move |body, _, results| route(body, results, "xlsx_insert_chart", &args)));
    let mut s = economy_window(&fake);
    send(&mut s, "売上のグラフを作って");
    wait_idle_or(&mut s, None);
    let (trips, first) = trips_since(&fake, 0);
    println!("K0194-METRIC i2 trips={trips} first_send_chars={first}");
    assert!(trips <= 3, "a chart: {trips} round trips");
    assert!(tool(&mut s, "xlsx_list_charts", json!({ "sheet": "月次売上" })).contains("K0194 グラフ"), "the chart is on the sheet");
}

/// I3: ten asks one after the other in one window (a shape each): no send is refused for its length, and what the history holds stays short.
fn i3_ten_asks() {
    let fake = fake_seeing(Arc::new(|body, words, results| {
        let n: usize = words.rsplit('#').next().and_then(|d| d.trim().parse().ok()).unwrap_or(0);
        route(body, results, "xlsx_insert_shape", &json!({ "sheet": "月次売上", "kind": "rect", "frame": { "x": 10 + n * 20, "y": 40, "width": 100, "height": 40 }, "text": format!("K0194 図形 {n}") }))
    }));
    let mut s = economy_window(&fake);
    let mut refused_at = None;
    for n in 1..=10 {
        let before = posts(&fake).len();
        send(&mut s, &format!("図形を入れて #{n}"));
        wait_idle_or(&mut s, None);
        let (trips, first) = trips_since(&fake, before);
        let history = s.with(|e, _| crate::ai::chat::sent_characters(&e.ai_chat.messages));
        println!("K0194-METRIC i3 ask={n} trips={trips} first_send_chars={first} history_chars={history}");
        if s.with(|e, _| e.ai_chat.error().is_some()) && refused_at.is_none() {
            refused_at = Some(n);
            break;
        }
    }
    assert_eq!(refused_at, None, "no ask is refused for its length");
    let shapes = tool(&mut s, "xlsx_list_shapes", json!({ "sheet": "月次売上" }));
    assert!(shapes.contains("K0194 図形 10"), "the last shape is on the sheet");
}

/// I4: a spreadsheet window and a document window send in turn: the system words of each send name the tools of its own screen only (the guide is the target's, not a variable the other window set last).
fn i4_two_windows() {
    // K0214 D43 / Q25: this scenario verifies two separate windows sending alternately.
    struct ModeGuard(crate::settings::MultipleFilesMode);
    impl Drop for ModeGuard {
        fn drop(&mut self) {
            crate::settings::set_multiple_files_mode(self.0);
        }
    }
    let _mode = ModeGuard(crate::settings::multiple_files_mode());
    crate::settings::set_multiple_files_mode(crate::settings::MultipleFilesMode::Window);
    let fake = fake_seeing(Arc::new(|_, _, _| None));
    let dir = sandbox("shell::k0194_i4");
    let mut s = open_with(&fake, &dir.join("doc/xlsx-sales.xlsx"));
    let docx = dir.join("outside2/report.docx");
    s.update(move |e, w, cx| e.open_path_or_raise(docx, w, cx));
    s.wait(1500);
    s.settle();
    assert_eq!(s.window_count(), 2, "setup: two windows");
    assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Document), "the document window");
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    let docx_window = s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Workbook);
    assert!(docx_window, "the spreadsheet window");
    for round in 0..3 {
        for screen in ["xlsx", "docx"] {
            assert!(s.use_window_showing(|e| e.kind() == if screen == "xlsx" { ibis_formats::Kind::Workbook } else { ibis_formats::Kind::Document }), "{screen} window");
            send(&mut s, &format!("{screen} から {round}"));
            wait_idle_or(&mut s, None);
        }
    }
    let all = posts(&fake);
    assert_eq!(all.len(), 6, "six sends");
    for body in all {
        let v: Value = serde_json::from_str(&body).unwrap();
        let messages = v["messages"].as_array().unwrap();
        let words = messages.iter().rev().find(|m| m["role"] == "user").and_then(|m| m["content"].as_str()).unwrap_or("");
        let (own, other) = if words.starts_with("xlsx") { ("xlsx_", "docx_") } else { ("docx_", "xlsx_") };
        let system = messages[0]["content"].as_str().unwrap_or("");
        let tool_names: Vec<&str> = v["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.pointer("/function/name").and_then(Value::as_str))
            .collect();
        // K0263: each window declares its own screen's tools directly in `tools` (and NOT the other screen's),
        // while `system` guide lists only other screens' categories without duplicating own screen's tools.
        assert!(
            tool_names.iter().any(|n| n.starts_with(own)) && !tool_names.iter().any(|n| n.starts_with(other)),
            "the tools declared from the {own} window are its own screen's only: {tool_names:?}"
        );
        assert!(!system.contains(own), "the system guide does not duplicate own screen's declared tools: {}", system.chars().take(400).collect::<String>());
    }
}
