// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0333 (design: tasks/doc/test-design/K0333.md): a paragraph with a tracked change (`w:ins`, `w:del`, a move) that holds more than text (a line break, a tab, a field, a link, a ruby...): edited and
//! saved. The save was refused, or left the thing out of its change. The answers are Word's (`test/fixtures/k0333/word.tsv`, made by `word.ps1` and `answers.py` there; the words are explained in
//! `answers.py`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

const KINDS: [&str; 6] = ["none", "ins", "del", "from", "to", "two"];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0333").join(name)
}

/// The things of a kind, in the order of its file's paragraphs.
fn things(kind: &str) -> Vec<String> {
    std::fs::read_to_string(fixture("cases.tsv")).unwrap().lines().filter_map(|l| l.split_once('/')).filter(|(k, _)| *k == kind).map(|(_, t)| t.to_string()).collect()
}

/// Word's paragraph by (operation, kind/thing).
fn word() -> HashMap<(String, String), String> {
    let text = std::fs::read_to_string(fixture("word.tsv")).unwrap();
    text.lines().map(|l| l.splitn(3, '\t').collect::<Vec<_>>()).map(|p| ((p[0].to_string(), p[1].to_string()), p[2].to_string())).collect()
}

struct T {
    s: Service,
    dir: PathBuf,
    d: String,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for kind in KINDS {
            std::fs::copy(fixture(&format!("tracked-{kind}.docx")), dir.join(format!("{kind}.docx"))).unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir, d: String::new() }
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Result<Value, String> {
        args["document_id"] = json!(self.d);
        self.s.call(tool, &args).map_err(|e| format!("{tool}: {e}"))
    }

    fn open(&mut self, kind: &str) {
        let path = self.dir.join(format!("{kind}.docx"));
        self.d = self.s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    }

    fn close(&mut self) {
        let _ = self.call("app_close_document", json!({ "discard": true }));
    }

    /// `word/document.xml` as saved.
    fn saved(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let path = self.dir.join(name);
        self.call("app_save_document", json!({ "path": path.to_string_lossy(), "overwrite": true }))?;
        Ok(document_xml(&path))
    }

    fn texts(&mut self) -> Vec<String> {
        let list = self.call("docx_list_paragraphs", json!({ "limit": 500 })).unwrap();
        list["paragraphs"].as_array().unwrap().iter().map(|p| p["text"].as_str().unwrap().to_string()).collect()
    }
}

fn document_xml(path: &Path) -> Vec<u8> {
    Package::open(std::fs::read(path).unwrap()).unwrap().read("word/document.xml").unwrap()
}

/// The operations of `word.ps1` as commands: `letter` finds the letters of `abcd...efgh`. None: the paragraph has no place for it.
fn operation(op: &str, paragraph: usize, thing: &str, text: &str) -> Option<Vec<(&'static str, Value)>> {
    // The things the text does not show count in a position all the same.
    let shown = ["text", "tab", "tab-alone", "no-break-hyphen", "soft-hyphen", "symbol", "rendered-page-break", "two-formats", "hyperlink", "bookmark", "equation", "proofing-mark"].contains(&thing);
    let hidden = if thing == "comment" { 3 } else { usize::from(!shown) };
    let at = |letter: char| text.chars().collect::<Vec<_>>().iter().rposition(|c| *c == letter).map(|i| i + if "efgh".contains(letter) { hidden } else { 0 });
    let place = |offset: usize| json!({ "paragraph": paragraph, "offset": offset });
    let range = |a: char, b: char| Some(json!({ "from": place(at(a)?), "to": place(at(b)? + 1) }));
    let bold = |r: Option<Value>| Some(("docx_set_run_format", json!({ "range": r?, "bold": true })));
    let delete = |r: Option<Value>| Some(("docx_delete_text", json!({ "range": r? })));
    let insert = |letter: char| Some(("docx_insert_text", json!({ "at": place(at(letter)?), "text": "Q" })));
    let apply = |accept: bool| Some(("docx_apply_revisions", json!({ "range": range('a', 'h')?, "accept": accept })));
    let one = match op {
        "unchanged" => return Some(Vec::new()),
        "bold-all" => bold(range('a', 'h')),
        "bold-outside" => bold(range('a', 'b')),
        "bold-one" => bold(range('c', 'c')),
        "bold-result" => bold(range('y', 'y')),
        "type-outside" => insert('b'),
        "type-inside" => insert('d'),
        "type-result" => insert('y'),
        "delete-outside" => delete(range('a', 'a')),
        "delete-inside" => delete(range('c', 'c')),
        "delete-thing" => delete(range('d', 'e')),
        "center" => Some(("docx_set_paragraph_format", json!({ "paragraphs": [paragraph], "alignment": "center" }))),
        "heading" => Some(("docx_set_paragraph_style", json!({ "paragraphs": [paragraph], "style": "Heading1" }))),
        "accept" => apply(true),
        "reject" => apply(false),
        "bold-accept" => return Some(vec![bold(range('a', 'h'))?, apply(true)?]),
        _ => panic!("{op}"),
    };
    Some(vec![one?])
}

/// The body's paragraphs in the words of `answers.py`.
fn said(xml: &[u8], things: &[String]) -> Vec<String> {
    let doc = XmlDocument::parse(xml).unwrap();
    let body = doc.child(doc.root_element().unwrap(), "body").unwrap();
    doc.children_named(body, "p").zip(things).map(|(p, thing)| paragraph(&doc, p, thing == "simple-field")).collect()
}

fn paragraph(doc: &XmlDocument, p: NodeId, simple: bool) -> String {
    let mut out: Vec<(String, String)> = Vec::new();
    walk(doc, p, "", simple, &mut out);
    let value = |name: &str| doc.path(p, &["pPr", name]).and_then(|n| doc.attr_local(n, "val")).unwrap_or("").to_string();
    let mut line = String::new();
    if value("jc") == "center" {
        line.push_str("{center}");
    }
    if value("pStyle") == "Heading1" {
        line.push_str("{heading}");
    }
    let mut last = None;
    for (marks, text) in out.iter().filter(|(_, t)| !t.is_empty()) {
        if last != Some(marks) {
            if last.is_some() {
                line.push(' ');
            }
            if !marks.is_empty() {
                line.push_str(&format!("[{marks}]"));
            }
        }
        line.push_str(text);
        last = Some(marks);
    }
    line
}

fn walk(doc: &XmlDocument, node: NodeId, marks: &str, simple: bool, out: &mut Vec<(String, String)>) {
    for n in doc.elements(node).collect::<Vec<_>>() {
        let mut add = |text: String| {
            let beside = ["<control", "</control", "<bookmark", "<commentRange", "<math"].iter().any(|b| text.starts_with(b)) || (simple && (text.starts_with('{') || ["<begin>", "<separate>", "<end>"].contains(&text.as_str())));
            out.push((if beside { String::new() } else { marks.to_string() }, text.replace('\u{2011}', "<noBreakHyphen>")));
        };
        let attr = |name: &str| doc.attr_local(n, name).unwrap_or("").to_string();
        let code = |text: &str| format!("{{{}}}", text.replace("\\* MERGEFORMAT", "").trim());
        let texts = |n: NodeId| doc.descendants(n).into_iter().filter(|&t| doc.is_element(t) && ["t", "delText"].contains(&doc.local_name(t))).map(|t| doc.text(t)).collect::<String>();
        match doc.local_name(n) {
            "rPr" | "pPr" | "proofErr" | "lastRenderedPageBreak" | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd" => {}
            "customXmlInsRangeStart" | "customXmlInsRangeEnd" | "customXmlDelRangeStart" | "customXmlDelRangeEnd" => {}
            name @ ("ins" | "del" | "moveFrom" | "moveTo") => {
                let sign = if matches!(name, "ins" | "moveTo") { "+" } else { "-" };
                let whose = if attr("author") == "Tester" { "" } else { "?" };
                walk(doc, n, &format!("{marks}{sign}{whose}"), simple, out);
            }
            "r" => {
                let props = doc.child(n, "rPr");
                let bold = props.and_then(|p| doc.child(p, "b")).is_some_and(|b| !matches!(doc.attr_local(b, "val"), Some("0" | "false")));
                let recorded = props.is_some_and(|p| doc.child(p, "rPrChange").is_some());
                walk(doc, n, &format!("{marks}{}{}", if bold { "*" } else { "" }, if recorded { "~" } else { "" }), simple, out);
            }
            "t" | "delText" => add(doc.text(n)),
            "instrText" | "delInstrText" => add(code(&doc.text(n))),
            "fldChar" => add(format!("<{}>", attr("fldCharType"))),
            "fldSimple" => {
                add("<begin>".into());
                add(code(&attr("instr")));
                add("<separate>".into());
                walk(doc, n, marks, simple, out);
                out.push((if simple { String::new() } else { marks.to_string() }, "<end>".into()));
            }
            "ruby" => {
                let part = |name: &str| doc.child(n, name).map(texts).unwrap_or_default();
                add(format!("<ruby:{}/{}>", part("rubyBase"), part("rt")));
            }
            "br" => add(if matches!(doc.attr_local(n, "type"), None | Some("textWrapping")) { "<br>".into() } else { format!("<br:{}>", attr("type")) }),
            "cr" => add("<br>".into()),
            "hyperlink" => {
                let start = out.len();
                walk(doc, n, marks, simple, out);
                out[start..].iter_mut().for_each(|(m, _)| m.push('L'));
            }
            "sdt" => {
                add("<control>".into());
                if let Some(content) = doc.child(n, "sdtContent") {
                    walk(doc, content, marks, simple, out);
                }
                out.push((String::new(), "</control>".into()));
            }
            "oMath" => add(format!("<math:{}>", texts(n))),
            "drawing" | "pict" => add("<picture>".into()),
            name => add(format!("<{name}>")),
        }
    }
}

/// Each operation on each paragraph of each kind that `of` takes, against Word.
fn against_word(test: &str, operations: &[&str], tracking: &[bool], of: fn(&str, &str, &str) -> bool) {
    let (mut t, word) = (T::new(test), word());
    let (mut refused, mut differ, mut compared) = (BTreeMap::<String, BTreeSet<String>>::new(), Vec::new(), 0);
    for kind in KINDS {
        let things = things(kind);
        t.open(kind);
        let texts = t.texts();
        t.close();
        assert_eq!(texts.len(), things.len(), "{kind}");
        for (i, thing) in things.iter().enumerate() {
            for op in operations {
                for &track in tracking {
                    let name = format!("{op}{}", if track { "+track" } else { "" });
                    if !of(op, kind, thing) {
                        continue;
                    }
                    let Some(calls) = operation(op, i, thing, &texts[i]) else { continue };
                    // A move without its other half is an insertion or a deletion to Word, but it does not reject it as one: the answers of those.
                    let of_kind = match (kind, *op) {
                        ("to", "accept" | "reject" | "bold-accept") => "ins",
                        ("from", "accept" | "reject" | "bold-accept") => "del",
                        _ => kind,
                    };
                    let want = &word[&(name.clone(), format!("{of_kind}/{thing}"))];
                    compared += 1;
                    t.open(kind);
                    let mut result = if track { t.call("docx_set_track_changes", json!({ "value": true })).map(drop) } else { Ok(()) };
                    for (tool, args) in calls {
                        result = result.and_then(|()| t.call(tool, args).map(drop));
                    }
                    match result.and_then(|()| t.saved("saved.docx")) {
                        Err(e) => {
                            refused.entry(e).or_default().insert(format!("{name} {kind}/{thing}"));
                        }
                        Ok(xml) => {
                            let now = said(&xml, &things);
                            if now.get(i) != Some(want) {
                                differ.push(format!("{name} {kind}/{thing}: {}\n    Word: {want}", now.get(i).map_or("", String::as_str)));
                            }
                        }
                    }
                    t.close();
                }
            }
        }
    }
    let number: usize = refused.values().map(BTreeSet::len).sum();
    let reasons: Vec<String> = refused.iter().map(|(e, l)| format!("{} times {e}\n    {}", l.len(), l.iter().cloned().collect::<Vec<_>>().join(", "))).collect();
    assert!(number + differ.len() == 0, "of {compared}: {number} refused, {} not as in Word\n{}\n{}", differ.len(), reasons.join("\n"), differ.join("\n"));
}

/// T01: not recording.
#[test]
fn k0333_t01_an_edit_beside_or_in_a_tracked_change_is_saved_as_in_word() {
    let operations = ["unchanged", "bold-all", "bold-outside", "bold-one", "bold-result", "type-outside", "type-inside", "type-result", "delete-outside", "delete-inside", "delete-thing", "center", "heading"];
    // The bookmark whose text is gone may stay, empty.
    against_word("k0333_t01", &operations, &[false], |op, _, thing| !(op == "delete-thing" && thing == "bookmark"));
}

/// T02: recording: what is typed, and what is changed outside the change.
#[test]
fn k0333_t02_the_same_while_changes_are_recorded() {
    against_word("k0333_t02", &["unchanged", "bold-outside", "type-outside", "type-inside", "delete-outside", "center", "heading"], &[true], |_, _, _| true);
}

/// T03: the changes accepted, rejected, and accepted after a format.
#[test]
fn k0333_t03_accepted_or_rejected_and_saved_it_is_as_in_word() {
    // Word leaves an empty simple field, and its own way with an empty bookmark.
    against_word("k0333_t03", &["accept", "reject", "bold-accept"], &[false], |_, _, thing| !["simple-field", "bookmark"].contains(&thing));
}

/// T04: whatever is done, the other paragraphs are byte for byte the file's, no two changes have one id, and undone it is saved as it was. All paragraphs made bold in one go are saved too
/// (`target/doc-service-tests/k0333_t04/all-*.docx`: Word opens them, E01).
#[test]
fn k0333_t04_nothing_else_changes_no_id_is_used_twice_and_undone_it_is_as_it_was() {
    fn raw(xml: &[u8]) -> Vec<String> {
        let text = String::from_utf8(xml.to_vec()).unwrap();
        let body = &text[text.find("<w:body>").unwrap() + 8..text.rfind("<w:sectPr").unwrap()];
        body.split_inclusive("</w:p>").map(str::to_string).collect()
    }
    fn doubles(xml: &[u8]) -> Vec<String> {
        let doc = XmlDocument::parse(xml).unwrap();
        let mut seen = BTreeSet::new();
        let changes = ["ins", "del", "moveFrom", "moveTo", "rPrChange", "pPrChange"];
        doc.descendants(doc.root_element().unwrap()).into_iter().filter(|&n| doc.is_element(n) && changes.contains(&doc.local_name(n))).filter_map(|n| doc.attr_local(n, "id").map(str::to_string)).filter(|id| !seen.insert(id.clone())).collect()
    }
    let mut t = T::new("k0333_t04");
    let (mut bad, mut refused, mut compared) = (Vec::new(), 0, 0);
    for kind in KINDS {
        let things = things(kind);
        let before = document_xml(&t.dir.join(format!("{kind}.docx")));
        t.open(kind);
        let texts = t.texts();
        t.close();
        for (i, thing) in things.iter().enumerate() {
            for op in ["bold-all", "bold-one", "bold-result", "type-inside", "type-result", "delete-inside", "delete-thing", "heading", "accept", "reject"] {
                for track in [false, true] {
                    let Some(calls) = operation(op, i, thing, &texts[i]) else { continue };
                    let name = format!("{op}{} {kind}/{thing}", if track { "+track" } else { "" });
                    compared += 1;
                    t.open(kind);
                    if track {
                        t.call("docx_set_track_changes", json!({ "value": true })).unwrap();
                    }
                    let mut done = 0;
                    for (tool, args) in calls {
                        match t.call(tool, args) {
                            Ok(_) => done += 1,
                            Err(e) => bad.push(format!("{name}: {e}")),
                        }
                    }
                    match t.saved("saved.docx") {
                        Err(_) => refused += 1,
                        Ok(xml) => {
                            let (was, now) = (raw(&before), raw(&xml));
                            let others: Vec<usize> = (0..was.len()).filter(|&n| n != i && was.get(n) != now.get(n)).collect();
                            if !others.is_empty() {
                                bad.push(format!("{name}: the paragraphs {others:?} changed too"));
                            }
                            let doubles = doubles(&xml);
                            if !doubles.is_empty() {
                                bad.push(format!("{name}: the ids {doubles:?} twice"));
                            }
                        }
                    }
                    for _ in 0..done {
                        t.call("app_undo_document", json!({})).unwrap();
                    }
                    match t.saved("undone.docx") {
                        Err(e) => bad.push(format!("{name}: undone, {e}")),
                        Ok(xml) if raw(&xml) != raw(&before) => bad.push(format!("{name}: undone, the paragraphs are not as they were")),
                        Ok(_) => {}
                    }
                    t.close();
                }
            }
        }
        t.open(kind);
        for (i, thing) in things.iter().enumerate() {
            for (tool, args) in operation("bold-all", i, thing, &texts[i]).unwrap() {
                if let Err(e) = t.call(tool, args) {
                    bad.push(format!("all of {kind} bold, {thing}: {e}"));
                }
            }
        }
        if let Err(e) = t.saved(&format!("all-{kind}.docx")) {
            bad.push(format!("all of {kind} bold: {e}"));
        }
        t.close();
    }
    assert!(refused == 0 && bad.is_empty(), "of {compared}: {refused} refused, {} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// T05: recording, a format or a deletion inside a change of another author: Word records it inside that change (`w:ins` around `w:del`; `w:rPrChange`).
#[test]
fn k0333_t05_a_change_in_another_authors_change_is_recorded_as_in_word() {
    against_word("k0333_t05", &["bold-all", "bold-one", "bold-result", "delete-inside", "delete-thing"], &[true], |op, _, thing| !(op == "delete-thing" && thing == "bookmark"));
}
