// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #293 (design `tasks/doc/design/293-xml-view.md`): an XML file opens as a read-only list of its fields; a display definition (`*.view.json`) next to it, or in the
//! shared folder, names the fields; shared definitions that conflict stop the open with a message box that opens the folder; 設定 > 一般 opens the folder.
//! The shared folder of a scenario is under `target/scenario-user-data` (never the user's own).

use super::Scenario;
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0293_an_xml_file_opens_as_a_read_only_list_saved_as_a_new_document", plain_list),
        ("shell::k0293_a_shared_definition_names_the_fields_and_a_sibling_one_comes_first", shared_and_sibling),
        ("shell::k0293_conflicting_shared_definitions_stop_the_open_and_offer_the_folder", conflict),
        ("shell::k0293_settings_general_has_the_button_to_open_the_definitions_folder", settings_button),
    ]
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/structured-preview").join(name)
}

/// A folder of the scenario's own under `target/scenario/k0293`, emptied.
fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/k0293").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The shared definitions folder (emptied) and a guard that empties it again.
struct Shared(PathBuf);

impl Shared {
    fn new() -> Self {
        let dir = ibis_office_base::app_data::base().expect("the scenario's data folder").join("ibisOffice").join("xml-views");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn paragraphs(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        e.presentation()
            .flow
            .as_ref()
            .map(|flow| flow.body.iter().filter_map(|b| if let ibis_doc_model::flow::Block::Paragraph(p) = b { Some(p.text().to_string()) } else { None }).collect())
            .unwrap_or_default()
    })
}

/// A window with a document in it; the XML is opened into it by the window's own open (the harness's `Scenario::open` copies the file away from its definition).
fn window() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s
}

fn open_xml(s: &mut Scenario, xml: &Path) {
    s.update(|e, w, cx| e.open_path(xml.to_path_buf(), None, w, cx));
    s.settle();
    s.wait(300);
    s.settle();
}

fn plain_list() {
    let _shared = Shared::new();
    let dir = work_dir("plain");
    let xml = dir.join("training.xml");
    std::fs::copy(fixture("training.xml"), &xml).unwrap();
    let mut s = window();
    open_xml(&mut s, &xml);
    s.screenshot("plain-list");
    let lines = paragraphs(&mut s);
    assert!(lines[0].contains("XML"), "the title says what it is: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("研修名") && l.contains("安全研修（サンプル）")), "an element and its text: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("管理番号") && l.contains("00123")), "{lines:?}");
    // The XML is not the document's file: saving asks where (a new .docx), the XML stays as it is.
    let path = s.with(|e, _| e.file_path());
    assert!(path.is_none(), "the XML is not the file the window saves to: {path:?}");
    // The window's name is a .docx's.
    let name = s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default());
    assert!(name.ends_with(".docx"), "{name}");
}

fn shared_and_sibling() {
    let shared = Shared::new();
    let dir = work_dir("shared");
    let xml = dir.join("sample.xml");
    std::fs::copy(fixture("etax/life-insurance.xml"), &xml).unwrap();
    let mut s = window();
    // Without a definition: the plain list (no Japanese names).
    open_xml(&mut s, &xml);
    assert!(!paragraphs(&mut s).iter().any(|l| l.contains("保険会社名")), "no definition yet");
    // A shared definition names the fields and keeps the repeated details.
    std::fs::copy(fixture("etax/life-insurance.view.json"), shared.0.join("life.view.json")).unwrap();
    std::fs::copy(fixture("etax/earthquake-insurance.view.json"), shared.0.join("earthquake.view.json")).unwrap();
    open_xml(&mut s, &xml);
    s.screenshot("shared-definition");
    let lines = paragraphs(&mut s);
    assert!(lines.iter().any(|l| l.contains("保険会社名") && l.contains("架空保険株式会社")), "{lines:?}");
    for amount in ["48,000 円", "126,000 円"] {
        assert!(lines.iter().any(|l| l.contains("保険料") && l.contains(amount)), "{amount}: {lines:?}");
    }
    assert!(lines.iter().any(|l| l.contains("明細 2")), "the repeated details stay separate: {lines:?}");
    // A definition next to the XML comes before the shared ones.
    let own = std::fs::read_to_string(fixture("etax/life-insurance.view.json")).unwrap().replace("合成サンプル", "個別定義");
    std::fs::write(dir.join("sample.view.json"), own).unwrap();
    open_xml(&mut s, &xml);
    assert!(paragraphs(&mut s)[2].contains("個別定義"), "the sibling definition wins: {:?}", paragraphs(&mut s));
}

fn conflict() {
    let shared = Shared::new();
    let dir = work_dir("conflict");
    let xml = dir.join("sample.xml");
    std::fs::copy(fixture("etax/life-insurance.xml"), &xml).unwrap();
    for name in ["profile-a.view.json", "duplicate.view.json"] {
        std::fs::copy(fixture("etax/life-insurance.view.json"), shared.0.join(name)).unwrap();
    }
    let mut s = window();
    open_xml(&mut s, &xml);
    s.screenshot("conflict");
    let (message, labels) = s.with(|e, _| e.ask.as_ref().map(|a| (a.message.to_string(), a.labels.clone().map(|(a, b)| (a.to_string(), b.to_string()))))).expect("the open stops with a question");
    assert!(message.contains("duplicate.view.json") && message.contains("profile-a.view.json"), "the conflicting files are named: {message}");
    assert!(message.contains("sample.xml"), "{message}");
    assert!(!message.contains('\u{1}'), "the mark of the conflict is not shown: {message}");
    let (open, close) = labels.expect("the buttons are named");
    assert!(open.contains("表示定義フォルダー") || open.contains("View Definitions"), "{open}");
    assert!(!close.is_empty());
    // Taking the extra one out lets the file open.
    std::fs::remove_file(shared.0.join("duplicate.view.json")).unwrap();
    s.update(|e, _, cx| e.answer_ask(false, cx));
    open_xml(&mut s, &xml);
    assert!(paragraphs(&mut s).iter().any(|l| l.contains("保険会社名")), "opens with the remaining definition");
}

fn settings_button() {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    s.screenshot("settings-general");
    assert!(buttons::bounds("settings-xml-views-open").is_some(), "the button that opens the definitions folder: {:?}", buttons::all());
}
