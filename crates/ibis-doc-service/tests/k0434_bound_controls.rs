// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0434 (design: tasks/doc/test-design/K0434.md): a content control bound (`w:dataBinding`) to a property of the document or to a custom XML part. Word shows what the property says, not the words in
//! the control, so an edit of the control goes to the property too, and all the controls bound to it say the same. With K0434_OUT=<folder> the saved files stay there, for
//! `test/fixtures/k0434/word.ps1 -Dirs <folder>`.

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowPos, FlowRunKind, Presentation};
use ibis_doc_service::{Limits, Service};
use ibis_formats::SaveOptions;
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

const CORE: &str = "docProps/core.xml";
/// (the fixture's name, the words it has, the part and the element they are in).
const BOUND: [(&str, &str, &str, &str); 7] = [
    ("title", "Title", CORE, "title"),
    ("creator", "Author", CORE, "creator"),
    ("subject", "Subject", CORE, "subject"),
    ("status", "Draft", CORE, "contentStatus"),
    ("keywords", "Words", CORE, "keywords"),
    ("company", "Company", "docProps/app.xml", "Company"),
    ("custom", "Item", "customXml/item1.xml", "item"),
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0434").join(format!("{name}.docx"))
}

fn read(file: &[u8], part: &str) -> Vec<u8> {
    Package::open(file.to_vec()).unwrap().read(part).unwrap()
}

fn elements(doc: &XmlDocument, local: &str) -> Vec<NodeId> {
    doc.descendants(doc.root_element().unwrap()).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == local).collect()
}

/// The words of the property (empty: the element is empty or not there).
fn property(file: &[u8], part: &str, element: &str) -> String {
    let doc = XmlDocument::parse(&read(file, part)).unwrap();
    elements(&doc, element).first().map(|&n| doc.text(n)).unwrap_or_default()
}

/// The words of each bound control, the body's then the header's; a prompt (`w:showingPlcHdr`) is no words.
fn words(file: &[u8]) -> Vec<String> {
    ["word/document.xml", "word/header1.xml"]
        .iter()
        .flat_map(|part| {
            let doc = XmlDocument::parse(&read(file, part)).unwrap();
            elements(&doc, "sdt")
                .into_iter()
                .filter(|&n| doc.child(n, "sdtPr").is_some_and(|pr| doc.child(pr, "dataBinding").is_some()))
                .map(|n| {
                    if doc.child(doc.child(n, "sdtPr").unwrap(), "showingPlcHdr").is_some() {
                        return String::new();
                    }
                    doc.descendants(n).into_iter().filter(|&t| doc.is_element(t) && doc.name(t) == "w:t").map(|t| doc.text(t)).collect()
                })
                .collect::<Vec<String>>()
        })
        .collect()
}

fn keep(name: &str, file: &[u8]) {
    if let Ok(folder) = std::env::var("K0434_OUT") {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(Path::new(&folder).join(format!("{name}.docx")), file).unwrap();
    }
}

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    /// One edit of `name`, saved: the file, and the paragraphs and the controls as they read before the save.
    fn edited(&mut self, name: &str, label: &str, tool: &str, mut args: Value) -> (Vec<u8>, String) {
        let from = self.dir.join(format!("{name}.docx"));
        std::fs::copy(fixture(name), &from).unwrap();
        let id = self.s.call("app_open_document", &json!({ "path": from.to_string_lossy() })).unwrap()["document_id"].clone();
        args["document_id"] = id.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{name} {label}: {e}"));
        let shown = format!("{} {}", self.s.call("docx_list_paragraphs", &json!({ "document_id": id })).unwrap()["paragraphs"], self.s.call("docx_list_content_controls", &json!({ "document_id": id })).unwrap()["controls"]);
        let to = self.dir.join("saved.docx");
        self.s.call("app_save_document", &json!({ "document_id": id, "path": to.to_string_lossy(), "overwrite": true })).unwrap();
        self.s.call("app_close_document", &json!({ "document_id": id, "discard": true })).unwrap();
        let file = std::fs::read(to).unwrap();
        keep(&format!("{name}-{label}"), &file);
        (file, shown)
    }
}

fn typed() -> Value {
    json!({ "at": { "paragraph": 0, "offset": 0 }, "text": "New " })
}

/// T01: the words of a control around a paragraph edited: the property says the same, and the other properties are as they were.
#[test]
fn k0434_t01_an_edit_goes_to_the_property() {
    let mut t = T::new("k0434-t01");
    let mut bad = Vec::new();
    for (name, was, _, element) in BOUND {
        let (file, _) = t.edited(&format!("block-{name}"), "edit", "docx_insert_text", typed());
        for (other, words, part, e) in BOUND {
            let expected = if e == element { format!("New {was}") } else { words.to_string() };
            let got = property(&file, part, e);
            if got != expected {
                bad.push(format!("{name} edited: {other} is {got:?}, not {expected:?}"));
            }
        }
        if words(&file) != [format!("New {was}")] {
            bad.push(format!("{name} edited: the control says {:?}", words(&file)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T02: two controls bound to one property (the cover page and a line, two paragraphs, the body and the header): one edited, both say the new words, as in Word.
#[test]
fn k0434_t02_the_controls_of_one_property_say_the_same() {
    let mut t = T::new("k0434-t02");
    for name in ["two", "two-block", "header"] {
        let (file, _) = t.edited(name, "edit", "docx_insert_text", typed());
        assert_eq!(words(&file), ["New Title", "New Title"], "{name}");
        assert_eq!(property(&file, CORE, "title"), "New Title", "{name}");
    }
}

/// T03: the words deleted: the property is empty (Word shows the prompt then, not the old words).
#[test]
fn k0434_t03_the_words_deleted() {
    let mut t = T::new("k0434-t03");
    for (name, was, part, element) in BOUND {
        let range = json!({ "from": { "paragraph": 0, "offset": 0 }, "to": { "paragraph": 0, "offset": was.len() } });
        let (file, _) = t.edited(&format!("block-{name}"), "empty", "docx_delete_text", json!({ "range": range }));
        assert_eq!((words(&file), property(&file, part, element)), (vec![String::new()], String::new()), "{name}");
    }
}

/// T04: the property set (the properties dialog, `docx_set_document_properties`): the controls say it, on the screen and in the file.
#[test]
fn k0434_t04_the_property_set_goes_to_the_controls() {
    let mut t = T::new("k0434-t04");
    let mut bad = Vec::new();
    for (name, key, controls) in [("block-title", "title", 1), ("run-title", "title", 1), ("two", "title", 2), ("two-block", "title", 2), ("header", "title", 2), ("block-creator", "author", 1), ("run-company", "company", 1), ("block-company", "company", 1)] {
        for new in ["From the property", ""] {
            let value = if new.is_empty() { Value::Null } else { json!(new) };
            let (file, shown) = t.edited(name, if new.is_empty() { "property-empty" } else { "property" }, "docx_set_document_properties", json!({ key: value }));
            if words(&file) != vec![new.to_string(); controls] {
                bad.push(format!("{name} {new:?}: the controls of the file say {:?}", words(&file)));
            }
            let on_screen = if name == "header" { 1 } else { controls };
            if !new.is_empty() && shown.matches(new).count() != on_screen {
                bad.push(format!("{name}: the screen says {shown}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T05: a property set leaves the ones it does not name (`cp:contentStatus` was lost).
#[test]
fn k0434_t05_the_other_properties_stay() {
    let mut t = T::new("k0434-t05");
    let (file, _) = t.edited("block-status", "title-set", "docx_set_document_properties", json!({ "title": "Another" }));
    for (name, was, part, element) in BOUND {
        assert_eq!(property(&file, part, element), if name == "title" { "Another" } else { was }, "{name}");
    }
}

fn control(p: &Presentation) -> Vec<(FlowPos, String)> {
    let flow = p.flow.as_deref().unwrap();
    let mut out = Vec::new();
    for b in flow.body.iter().chain(&flow.header) {
        let Block::Paragraph(q) = b else { continue };
        let mut offset = 0;
        for run in &q.runs {
            if let FlowRunKind::PlainText { text, .. } = &run.kind {
                out.push((FlowPos { para: q.id, offset }, text.clone()));
            }
            offset += run.len();
        }
    }
    out
}

/// T06: a control in a paragraph, its words set as the screen does. Undone, the save is the file that was opened.
#[test]
fn k0434_t06_a_control_in_a_paragraph() {
    let mut bad = Vec::new();
    for (name, was, part, element) in BOUND {
        let bytes = std::fs::read(fixture(&format!("run-{name}"))).unwrap();
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        for new in ["New words", ""] {
            let mut document = Document::new(opened.presentation.clone());
            let (at, text) = control(document.presentation()).remove(0);
            assert_eq!(text, was);
            document.execute(vec![Command::Flow(FlowCommand::SetContentControlText { at, text: new.into(), placeholder: false })]).unwrap();
            let file = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            keep(&format!("run-{name}-{}", if new.is_empty() { "empty" } else { "edit" }), &file);
            let got = (words(&file), property(&file, part, element));
            if got != (vec![new.to_string()], new.to_string()) {
                bad.push(format!("{name} {new:?}: {got:?}"));
            }
            while document.can_undo() {
                document.undo();
            }
            assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "{name}: undone, the file is the one opened");
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T07: two controls of one property on the screen: the other one follows at once, and one undo takes both back.
#[test]
fn k0434_t07_the_other_control_follows_at_once() {
    let opened = ibis_formats::open(std::fs::read(fixture("two")).unwrap()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let first = |p: &Presentation| {
        let Block::Paragraph(q) = &p.flow.as_deref().unwrap().body[0] else { panic!("a paragraph") };
        (q.id, q.runs.iter().filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None }).collect::<String>())
    };
    let (at, text) = control(document.presentation()).remove(0);
    assert_eq!((text.as_str(), first(document.presentation()).1.as_str()), ("Title", "Title"));
    document.execute(vec![Command::Flow(FlowCommand::SetContentControlText { at, text: "New".into(), placeholder: false })]).unwrap();
    assert_eq!((control(document.presentation())[0].1.as_str(), first(document.presentation()).1.as_str()), ("New", "New"));
    document.undo();
    assert_eq!((control(document.presentation())[0].1.as_str(), first(document.presentation()).1.as_str()), ("Title", "Title"));
    let start = FlowPos { para: first(document.presentation()).0, offset: 0 };
    document.execute(vec![Command::Flow(FlowCommand::InsertText { at: start, text: "New ".into(), format: None })]).unwrap();
    assert_eq!((control(document.presentation())[0].1.as_str(), first(document.presentation()).1.as_str()), ("New Title", "New Title"));
}

/// T08: a control whose own words are older than the property's: opened, it says the property's, as in Word.
#[test]
fn k0434_t08_the_property_wins_at_the_opening() {
    let mut t = T::new("k0434-t08");
    for name in ["block-older", "run-older"] {
        let from = t.dir.join(format!("{name}.docx"));
        std::fs::copy(fixture(name), &from).unwrap();
        let id = t.s.call("app_open_document", &json!({ "path": from.to_string_lossy() })).unwrap()["document_id"].clone();
        let shown = format!("{} {}", t.s.call("docx_list_paragraphs", &json!({ "document_id": id })).unwrap(), t.s.call("docx_list_content_controls", &json!({ "document_id": id })).unwrap());
        assert!(shown.contains("Title") && !shown.contains("Older"), "{name}: {shown}");
    }
}

/// T09: another paragraph edited: the parts of the properties and the bound control are not touched, whatever the control says.
#[test]
fn k0434_t09_an_edit_elsewhere_does_not_touch_the_properties() {
    let mut t = T::new("k0434-t09");
    for name in ["block-title", "run-title", "block-older", "run-older", "header", "block-custom", "run-company"] {
        let was = std::fs::read(fixture(name)).unwrap();
        let (file, _) = t.edited(name, "elsewhere", "docx_insert_text", json!({ "at": { "paragraph": 1, "offset": 4 }, "text": "!" }));
        for part in [CORE, "docProps/app.xml", "customXml/item1.xml"] {
            assert!(read(&file, part) == read(&was, part), "{name}: {part}");
        }
        assert_eq!(words(&file), words(&was), "{name}");
    }
}
