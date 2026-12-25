// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0433 (design: tasks/doc/test-design/K0433.md): a content control that holds text only (`w:text`, `w:date`, `w:comboBox`, `w:dropDownList`) with a link, a field, a picture... put in it. Word does not
//! open such a file. The control is saved as a rich text one then: its kind and its binding go, its name and what it holds stay. A control that still holds only text is not touched.
//! With K0433_OUT=<folder> the saved files stay there, for Word to open (`test/fixtures/k0433/word.ps1`).

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowDocument, FlowPos, FlowRun, FlowRunKind, RubyAlign};
use ibis_doc_service::{Limits, Service};
use ibis_formats::SaveOptions;
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

/// The controls around a paragraph that hold text only.
const KINDS: [&str; 6] = ["plain", "multi", "date", "combo", "list", "bound"];
/// What makes a control one of text only (measured with Word: a checkbox, a group and a gallery hold anything).
const TEXT_ONLY: [&str; 5] = ["text", "date", "comboBox", "dropDownList", "picture"];
/// What Word refuses in one.
const REFUSED: [&str; 16] = [
    "hyperlink", "fldSimple", "fldChar", "sdt", "drawing", "pict", "object", "ruby", "sym", "bookmarkStart", "bookmarkEnd", "pgNum", "ptab", "commentReference", "footnoteReference", "endnoteReference",
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0433").join(format!("{name}.docx"))
}

fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(Package::open(file.to_vec()).unwrap().read(name).unwrap()).unwrap()
}

/// The controls of a part: (`w:id`, the element, its `w:sdtPr`, its `w:sdtContent`).
fn controls(doc: &XmlDocument) -> Vec<(String, NodeId, NodeId, NodeId)> {
    let all = doc.descendants(doc.root_element().unwrap()).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "sdt");
    all.map(|n| {
        let pr = doc.child(n, "sdtPr").unwrap();
        let id = doc.child(pr, "id").and_then(|i| doc.attr_local(i, "val")).unwrap_or_default().to_string();
        (id, n, pr, doc.child(n, "sdtContent").unwrap())
    })
    .collect()
}

fn text_only(doc: &XmlDocument, pr: NodeId) -> bool {
    doc.elements(pr).any(|n| TEXT_ONLY.contains(&doc.local_name(n)))
}

/// What Word would not open in `file`: a control of text only that holds something else or two paragraphs, and a rich one that is still bound.
fn refused_by_word(file: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for name in ["word/document.xml", "word/header1.xml"] {
        let doc = XmlDocument::parse(part(file, name).as_bytes()).unwrap();
        for (id, _, pr, content) in controls(&doc) {
            let held: Vec<&str> = doc.descendants(content).into_iter().filter(|&n| n != content && doc.is_element(n)).map(|n| doc.local_name(n)).filter(|n| REFUSED.contains(n)).collect();
            let paragraphs = doc.elements(content).filter(|&n| doc.local_name(n) == "p").count();
            let blocks = doc.elements(content).filter(|&n| ["p", "tbl"].contains(&doc.local_name(n))).count();
            if text_only(&doc, pr) {
                if !held.is_empty() {
                    out.push(format!("{name}: control {id} of text only holds {held:?}"));
                }
                if paragraphs > 1 || (paragraphs == 1 && blocks > 1) {
                    out.push(format!("{name}: control {id} of text only holds {blocks} paragraphs and tables"));
                }
            } else if doc.child(pr, "dataBinding").is_some() && (!held.is_empty() || blocks > 1) {
                out.push(format!("{name}: control {id} is bound and holds {held:?}"));
            }
        }
    }
    out
}

/// The names of the elements of the properties of control `id`, none when the file does not have the control.
fn properties(file: &[u8], id: &str) -> Option<Vec<String>> {
    ["word/document.xml", "word/header1.xml"].iter().find_map(|name| {
        let doc = XmlDocument::parse(part(file, name).as_bytes()).unwrap();
        controls(&doc).into_iter().find(|c| c.0 == id).map(|(_, _, pr, _)| doc.elements(pr).map(|n| doc.local_name(n).to_string()).collect())
    })
}

/// The control that no test edits, as the file has it.
fn other(file: &[u8]) -> String {
    let xml = part(file, "word/document.xml");
    let start = xml.find(r#"<w:sdt><w:sdtPr><w:alias w:val="other"/>"#).expect("the other control is as it was");
    xml[start..start + xml[start..].find("</w:sdt>").unwrap()].to_string()
}

fn keep(name: &str, file: &[u8]) {
    if let Ok(folder) = std::env::var("K0433_OUT") {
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
        // A PNG of one pixel.
        std::fs::write(
            dir.join("p.png"),
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82",
        )
        .unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    /// `edits` done in `name` and saved: the file, and the codes of the save's warnings.
    fn edited(&mut self, name: &str, label: &str, edits: &[(&str, Value)]) -> (Vec<u8>, Vec<String>) {
        let from = self.dir.join(format!("{name}.docx"));
        std::fs::copy(fixture(name), &from).unwrap();
        let id = self.s.call("app_open_document", &json!({ "path": from.to_string_lossy() })).unwrap()["document_id"].clone();
        for (tool, args) in edits {
            let mut args = args.clone();
            args["document_id"] = id.clone();
            self.s.call(tool, &args).unwrap_or_else(|e| panic!("{name} {label}: {tool}: {e}"));
        }
        let to = self.dir.join("saved.docx");
        let said = self.s.call("app_save_document", &json!({ "document_id": id, "path": to.to_string_lossy(), "overwrite": true })).unwrap_or_else(|e| panic!("{name} {label}: {e}"));
        self.s.call("app_close_document", &json!({ "document_id": id, "discard": true })).unwrap();
        let file = std::fs::read(to).unwrap();
        keep(&format!("{name}-{label}"), &file);
        (file, said["warnings"].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap().to_string()).collect())
    }

    /// (label, edit, the element it puts in the file) at offset `at` of the first paragraph; a range is from there to `to`.
    fn things(&self, at: usize, to: usize) -> Vec<(&'static str, (&'static str, Value), &'static str)> {
        let p = json!({ "paragraph": 0, "offset": at });
        let range = json!({ "from": p, "to": { "paragraph": 0, "offset": to } });
        vec![
            ("link", ("docx_set_hyperlink", json!({ "range": range, "url": "https://example.com/" })), "<w:hyperlink"),
            ("field", ("docx_insert_field", json!({ "at": p, "instruction": "DATE", "shown": "1" })), "DATE"),
            ("page-number", ("docx_insert_page_number", json!({ "at": p })), "PAGE"),
            ("checkbox", ("docx_insert_content_control", json!({ "at": p, "kind": "checkbox" })), "w14:checkbox"),
            ("control", ("docx_insert_content_control", json!({ "at": p, "kind": "text", "text": "new" })), ">new<"),
            ("table", ("docx_insert_table", json!({ "at": p, "rows": 2, "columns": 2 })), "<w:tbl>"),
            ("box", ("docx_insert_text_box", json!({ "at": p, "width": 80, "height": 40, "text": "box" })), ">box<"),
            ("shape", ("docx_insert_shape", json!({ "at": p, "kind": "ellipse", "width": 80, "height": 40 })), "ellipse"),
            ("picture", ("docx_insert_picture", json!({ "at": p, "path": self.dir.join("p.png").to_string_lossy(), "width": 30, "height": 30 })), "<pic:pic"),
            ("chart", ("docx_insert_chart", json!({ "at": p, "kind": "pie", "width": 200, "height": 100 })), "drawingml/2006/chart"),
            ("comment", ("docx_add_comment", json!({ "range": range, "text": "c" })), "<w:commentReference"),
        ]
    }
}

fn at(paragraph: usize, offset: usize) -> Value {
    json!({ "paragraph": paragraph, "offset": offset })
}

/// The letters of the body, in the order of the file.
fn letters(file: &[u8]) -> String {
    let doc = XmlDocument::parse(part(file, "word/document.xml").as_bytes()).unwrap();
    doc.descendants(doc.root_element().unwrap()).into_iter().filter(|&n| doc.is_element(n) && doc.name(n) == "w:t").map(|n| doc.text(n)).collect()
}

/// T01: each thing put at the start, in the middle and at the end of a control around a paragraph. Word opens it; the control, its name, its words and the thing are there; the other control is as it was.
#[test]
fn k0433_t01_a_thing_put_in_a_control_of_text_only() {
    let mut t = T::new("k0433-t01");
    let mut bad = Vec::new();
    for kind in KINDS {
        let name = format!("block-{kind}");
        let source = std::fs::read(fixture(&name)).unwrap();
        for (place, from, to) in [("start", 0, 5), ("middle", 5, 8), ("end", 10, 10)] {
            for (thing, edit, mark) in t.things(from, to) {
                if from == to && ["link", "comment"].contains(&thing) {
                    continue; // They are put on letters.
                }
                let label = format!("{thing}-{place}");
                let (file, _) = t.edited(&name, &label, &[edit]);
                bad.extend(refused_by_word(&file).into_iter().map(|r| format!("{name} {label}: {r}")));
                let xml = part(&file, "word/document.xml");
                if !xml.contains(mark) {
                    bad.push(format!("{name} {label}: the thing is not in the file"));
                }
                match properties(&file, "5") {
                    Some(p) if p.iter().any(|n| n == "alias") && p.iter().any(|n| n == "tag") => {}
                    p => bad.push(format!("{name} {label}: the control is {p:?}")),
                }
                let all: String = letters(&file).chars().filter(|c| "Firstlne".contains(*c)).collect();
                if !all.contains("Firstline") && !["field", "control", "box"].contains(&thing) {
                    bad.push(format!("{name} {label}: the words are {}", letters(&file)));
                }
                assert_eq!(other(&file), other(&source), "{name} {label}");
            }
        }
    }
    assert!(bad.is_empty(), "{} of the saved files:\n{}", bad.len(), bad.join("\n"));
}

/// T02: a control that holds anything (rich text) is saved as it was, with the thing in it.
#[test]
fn k0433_t02_a_rich_control_is_as_it_was() {
    let mut t = T::new("k0433-t02");
    let was = properties(&std::fs::read(fixture("block-rich")).unwrap(), "5");
    for (thing, edit, mark) in t.things(5, 8) {
        let (file, said) = t.edited("block-rich", thing, &[edit]);
        assert_eq!(refused_by_word(&file), [""; 0], "{thing}");
        assert_eq!(properties(&file, "5"), was, "{thing}");
        assert!(part(&file, "word/document.xml").contains(mark) && !said.iter().any(|c| c == "content_control_made_rich"), "{thing}: {said:?}");
    }
}

/// T03: the words of a control edited: it still holds text only, so its kind and its binding stay and nothing is said.
#[test]
fn k0433_t03_words_edited_keep_the_kind() {
    let mut t = T::new("k0433-t03");
    let range = json!({ "from": at(0, 2), "to": at(0, 5) });
    for kind in KINDS {
        let name = format!("block-{kind}");
        let was = properties(&std::fs::read(fixture(&name)).unwrap(), "5");
        for (label, edits) in [
            ("typed", vec![("docx_insert_text", json!({ "at": at(0, 5), "text": "new" }))]),
            ("bold", vec![("docx_set_run_format", json!({ "range": range, "bold": true }))]),
            ("deleted", vec![("docx_delete_text", json!({ "range": range }))]),
            ("replaced", vec![("docx_replace_text", json!({ "find": "First", "replace": "1st" }))]),
            ("recorded", vec![("docx_set_track_changes", json!({ "value": true })), ("docx_insert_text", json!({ "at": at(0, 5), "text": "new" })), ("docx_delete_text", json!({ "range": range }))]),
        ] {
            let (file, said) = t.edited(&name, label, &edits);
            assert_eq!(refused_by_word(&file), [""; 0], "{name} {label}");
            assert_eq!(properties(&file, "5"), was, "{name} {label}");
            assert_eq!(said, [""; 0], "{name} {label}");
        }
    }
}

/// T04: a paragraph put before or after the control's, and the next paragraph (with a control of its own) joined to it.
#[test]
fn k0433_t04_paragraphs_next_to_the_control() {
    let mut t = T::new("k0433-t04");
    let mut bad = Vec::new();
    for kind in KINDS {
        let name = format!("block-{kind}");
        for (label, edit, words) in [
            ("before", ("docx_insert_paragraph", json!({ "paragraph": 0, "position": "before", "text": "put" })), "putFirst linethen Second endOtherLast"),
            ("after", ("docx_insert_paragraph", json!({ "paragraph": 0, "position": "after", "text": "put" })), "First lineputthen Second endOtherLast"),
            ("joined", ("docx_delete_text", json!({ "range": { "from": at(0, 10), "to": at(1, 0) } })), "First linethen Second endOtherLast"),
            ("joined-deep", ("docx_delete_text", json!({ "range": { "from": at(0, 5), "to": at(1, 5) } })), "FirstSecond endOtherLast"),
        ] {
            let (file, _) = t.edited(&name, label, &[edit]);
            bad.extend(refused_by_word(&file).into_iter().map(|r| format!("{name} {label}: {r}")));
            if letters(&file) != words {
                bad.push(format!("{name} {label}: the words are {}", letters(&file)));
            }
            if properties(&file, "6").is_none() {
                bad.push(format!("{name} {label}: the second control is gone"));
            }
        }
    }
    assert!(bad.is_empty(), "{} of the saved files:\n{}", bad.len(), bad.join("\n"));
}

/// T05: the words of a text box replaced, a control around its first paragraph and one in its second (Word's cover page). Both writings of the box (`mc:Choice`, `mc:Fallback`).
#[test]
fn k0433_t05_the_words_of_a_text_box_replaced() {
    let mut t = T::new("k0433-t05");
    for words in ["Filled in", "one"] {
        let (file, _) = t.edited("box", words, &[("docx_set_shape_properties", json!({ "at": at(0, 0), "text": words }))]);
        assert_eq!(refused_by_word(&file), [""; 0], "{words}");
        let doc = XmlDocument::parse(part(&file, "word/document.xml").as_bytes()).unwrap();
        for n in doc.descendants(doc.root_element().unwrap()).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "txbxContent") {
            let held: String = doc.descendants(n).into_iter().filter(|&n| doc.is_element(n) && doc.name(n) == "w:t").map(|n| doc.text(n)).collect();
            assert_eq!(held, words);
        }
    }
}

/// T06: things put on both sides of a control in a paragraph, and the next paragraph joined to it: the control is not one that holds them, so it stays as it was.
#[test]
fn k0433_t06_beside_a_control_in_a_paragraph() {
    let mut t = T::new("k0433-t06");
    for kind in KINDS {
        let name = format!("run-{kind}");
        let was = properties(&std::fs::read(fixture(&name)).unwrap(), "5");
        for (side, from, to) in [("before", 3, 3), ("after", 4, 4)] {
            for (thing, edit, mark) in t.things(from, to) {
                if ["link", "comment"].contains(&thing) {
                    continue;
                }
                let (file, _) = t.edited(&name, &format!("{thing}-{side}"), &[edit]);
                assert_eq!(refused_by_word(&file), [""; 0], "{name} {thing} {side}");
                assert_eq!(properties(&file, "5"), was, "{name} {thing} {side}");
                assert!(part(&file, "word/document.xml").contains(mark), "{name} {thing} {side}");
            }
        }
        for (label, edit) in [
            ("link-over", ("docx_set_hyperlink", json!({ "range": { "from": at(0, 0), "to": at(0, 7) }, "url": "https://example.com/" }))),
            ("comment-over", ("docx_add_comment", json!({ "range": { "from": at(0, 0), "to": at(0, 7) }, "text": "c" }))),
            ("joined", ("docx_delete_text", json!({ "range": { "from": at(0, 7), "to": at(1, 5) } }))),
        ] {
            let (file, _) = t.edited(&name, label, &[edit]);
            assert_eq!(refused_by_word(&file), [""; 0], "{name} {label}");
            assert_eq!(properties(&file, "5"), was, "{name} {label}");
        }
    }
}

/// T07: the save says that the control was made a rich text one, once for a control.
#[test]
fn k0433_t07_the_save_says_so() {
    let mut t = T::new("k0433-t07");
    let link = |a: usize, b: usize| ("docx_set_hyperlink", json!({ "range": { "from": at(0, a), "to": at(0, b) }, "url": "https://example.com/" }));
    let said = |t: &mut T, name: &str, edits: &[(&str, Value)]| t.edited(name, "said", edits).1.iter().filter(|c| *c == "content_control_made_rich").count();
    assert_eq!(said(&mut t, "block-plain", &[link(0, 5)]), 1);
    assert_eq!(said(&mut t, "block-plain", &[link(0, 2), link(5, 8)]), 1);
    assert_eq!(said(&mut t, "block-bound", &[link(0, 5)]), 1);
    assert_eq!(said(&mut t, "run-plain", &[link(0, 2)]), 0);
}

fn first_of(blocks: &[Block]) -> u32 {
    match &blocks[0] {
        Block::Paragraph(p) => p.id,
        Block::Table(t) => first_of(&t.rows[0].cells[0].blocks),
    }
}

/// T08: what the tools do not reach: Enter, two paragraphs and a link pasted, a ruby, and a control of a table's cell and of a header. Undone, the save is the file that was opened.
#[test]
fn k0433_t08_enter_paste_ruby_cells_and_headers() {
    let mut bad = Vec::new();
    for name in ["block-plain", "block-date", "block-bound", "cell", "header"] {
        let bytes = std::fs::read(fixture(name)).unwrap();
        for label in ["enter", "two-paragraphs", "ruby", "tab-to-the-margin", "field"] {
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let mut document = Document::new(opened.presentation.clone());
            let flow: &FlowDocument = document.presentation().flow.as_deref().unwrap();
            let blocks = if name == "header" { &flow.header } else { &flow.body };
            let pos = FlowPos { para: first_of(blocks), offset: 5 };
            let style = match &blocks[0] {
                Block::Paragraph(p) => p.runs[0].style.clone(),
                Block::Table(t) => {
                    let Block::Paragraph(p) = &t.rows[0].cells[0].blocks[0] else { panic!("a paragraph") };
                    p.runs[0].style.clone()
                }
            };
            let text = |s: &str| FlowCommand::InsertText { at: pos, text: s.into(), format: None };
            let run = |kind: FlowRunKind| FlowCommand::InsertRun { at: pos, run: Box::new(FlowRun::new(kind, style.clone())) };
            let command = match label {
                "enter" => text("\n"),
                "two-paragraphs" => text("one\ntwo"),
                "ruby" => run(FlowRunKind::Ruby { base: "漢".into(), text: "かん".into(), size: 500, raise: 900, align: RubyAlign::Center, font: None }),
                "tab-to-the-margin" => run(FlowRunKind::PositionalTab { align: ibis_doc_model::TabAlign::Right, relative_to_margin: true, leader: false }),
                _ => FlowCommand::InsertPageNumber { at: pos },
            };
            document.execute(vec![Command::Flow(command)]).unwrap();
            let file = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            keep(&format!("{name}-{label}"), &file);
            bad.extend(refused_by_word(&file).into_iter().map(|r| format!("{name} {label}: {r}")));
            while document.can_undo() {
                document.undo();
            }
            assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "{name} {label}: undone, the file is the one opened");
        }
    }
    assert!(bad.is_empty(), "{} of the saved files:\n{}", bad.len(), bad.join("\n"));
}

/// T09: a bound control with a link in it, opened again: the words and the link are the edited ones, not the property's.
#[test]
fn k0433_t09_a_bound_control_keeps_the_edited_words() {
    let mut t = T::new("k0433-t09");
    let (file, _) = t.edited("block-bound", "link-and-words", &[
        ("docx_insert_text", json!({ "at": at(0, 5), "text": " new" })),
        ("docx_set_hyperlink", json!({ "range": { "from": at(0, 0), "to": at(0, 5) }, "url": "https://example.com/" })),
    ]);
    assert_eq!(refused_by_word(&file), [""; 0]);
    let p = properties(&file, "5").unwrap();
    assert!(!p.iter().any(|n| n == "dataBinding" || n == "text"), "{p:?}");
    assert!(letters(&file).starts_with("First new line"), "{}", letters(&file));
}
