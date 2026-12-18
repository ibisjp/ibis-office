// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Found while checking #329: type `**test** test` (the Markdown typing makes `test` bold), select all, delete, then type "new": the new text is bold (the format of the deleted text; reproduced below). A
//! document whose only run is bold, red, 20 pt does not do it (the first test records that: the format is not taken there), so what carries the bold is the Markdown typing's pending format, not the deleted run. Word's way is not settled (the paragraph's own format, or the
//! first deleted run's format kept), so the scenario states both as separate tests: the one that records what ibisOffice does now, and the one that is `ignored` until Word's way is known (check it in
//! Word on Windows, then keep one and delete the other). To compare with Word: in Word type the same thing (Word has no Markdown typing; use Ctrl+B, type, Ctrl+B, type), select all, delete, type.
use super::Scenario;
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::delete_all_then_type_records_the_run_format_taken", records_what_is_taken as fn()), ("docx::delete_all_after_markdown_typing_records", markdown_then_delete_all as fn())]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("docx::delete_all_then_type_takes_the_paragraph_format", takes_paragraph_format as fn())]
}

fn make() -> String {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{w}"><w:body><w:p><w:r><w:rPr><w:b/><w:color w:val="FF0000"/><w:sz w:val="40"/></w:rPr><w:t>deleted text</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut z = Writer::new();
    for (n, d) in [("[Content_Types].xml", ct.to_string()), ("_rels/.rels", rels.to_string()), ("word/document.xml", document)] {
        z.add(n, EntryMeta::new(), d.as_bytes()).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join("delete-all-format.docx"), z.finish().unwrap()).unwrap();
    "target/scenario-input/delete-all-format.docx".to_string()
}

/// The XML of the run that holds the typed text, after: click in the text, select all, delete, type "new", save.
fn run_of_new_text() -> String {
    run_of_new_text_by("delete", true)
}

/// `how`: the key that removes the selection ("delete", "backspace", "secondary-x"); `click_first`: put the caret in the text with a click on the page before selecting.
fn run_of_new_text_by(how: &str, click_first: bool) -> String {
    let mut s = Scenario::open(&make());
    s.size(1200., 800.);
    if click_first {
        s.click((300., 150.));
    }
    s.key("secondary-a");
    s.key(how);
    s.type_text("new");
    let path = s.save_as("after.docx");
    let bytes = std::fs::read(&path).unwrap();
    let zip = ibis_formats::zip::Archive::new(&bytes).unwrap();
    let xml = String::from_utf8(zip.read("word/document.xml").unwrap().unwrap()).unwrap();
    let at = xml.find(">new<").unwrap_or_else(|| panic!("the typed text is in the saved file: {xml}"));
    let start = xml[..at].rfind("<w:r>").or_else(|| xml[..at].rfind("<w:r ")).unwrap_or(0);
    xml[start..at + 5].to_string()
}

fn records_what_is_taken() {
    for (how, click) in [("delete", false), ("delete", true), ("backspace", true), ("secondary-x", true)] {
        let run = run_of_new_text_by(how, click);
        let taken = run.contains("<w:b/>") || run.contains("FF0000") || run.contains("w:val=\"40\"");
        eprintln!("[{how}, click first: {click}] run of the typed text: {run}\n  takes the deleted run's format: {taken}");
    }
    // Recorded, not judged: the line above is what the next step (Word's way) is compared with.
}

/// The way #329 met it: the text came from the Markdown typing (`**test** `), then everything is selected, deleted, and "new" typed.
fn markdown_run() -> String {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.key("secondary-a");
    s.key("delete");
    s.type_text("**test** test");
    s.key("secondary-a");
    s.key("delete");
    s.type_text("new");
    let path = s.save_as("md.docx");
    let bytes = std::fs::read(&path).unwrap();
    let zip = ibis_formats::zip::Archive::new(&bytes).unwrap();
    let xml = String::from_utf8(zip.read("word/document.xml").unwrap().unwrap()).unwrap();
    let at = xml.find(">new<").unwrap_or_else(|| panic!("the typed text is in the saved file: {}", &xml[..xml.len().min(3000)]));
    let start = xml[..at].rfind("<w:r>").or_else(|| xml[..at].rfind("<w:r ")).unwrap_or(0);
    xml[start..at + 5].to_string()
}

fn markdown_then_delete_all() {
    let run = markdown_run();
    eprintln!("[markdown, then delete all] run of the typed text: {run}\n  bold taken: {}", run.contains("<w:b/>"));
}

fn takes_paragraph_format() {
    let run = markdown_run();
    assert!(!run.contains("<w:b/>"), "the typed text has the paragraph's format (not bold), not the format of the `**test**` that was deleted: {run}");
}
