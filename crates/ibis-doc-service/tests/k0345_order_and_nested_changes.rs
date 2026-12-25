// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What is in a paragraph stays in its order and in its tracked changes when the paragraph is edited and saved: fields and content controls beside new text (K0341, K0342, K0348), symbols (K0336),
//! text one inserted and another deleted (K0345), fields and controls deleted with the changes recorded (K0346), deleted text and the search (K0350), the changes of the headers, footers and notes (K0351).

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

const DATE: &str = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> DATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>12/24</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#;
const PAGE: &str = r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>12</w:t></w:r></w:fldSimple>"#;
const GUIDE: &str = r#"<w:sdt><w:sdtPr><w:showingPlcHdr/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>案内</w:t></w:r></w:sdtContent></w:sdt>"#;
const CONTROL: &str = r#"<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>担当</w:t></w:r></w:sdtContent></w:sdt>"#;
const CHECK: &str = r#"<w:sdt><w:sdtPr><w14:checkbox xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w14:checked w14:val="0"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>☐</w:t></w:r></w:sdtContent></w:sdt>"#;
const SYMBOL: &str = r#"<w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#;

fn r(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn change(tag: &str, id: u32, author: &str, inside: &str) -> String {
    format!(r#"<w:{tag} w:id="{id}" w:author="{author}" w:date="2026-01-01T00:00:00Z">{inside}</w:{tag}>"#)
}

fn deleted(id: u32, author: &str, text: &str) -> String {
    change("del", id, author, &format!(r#"<w:r><w:delText xml:space="preserve">{text}</w:delText></w:r>"#))
}

/// 納期は{甲 added: 来月{乙 deleted: 以降}}とする
fn nested(second: &str) -> String {
    format!("{}{}{}", r("納期は"), change("ins", 902, "甲", &format!("{}{}", r("来月"), deleted(901, second, "以降"))), r("とする"))
}

/// The paragraph opened, `calls` made, saved: what the first paragraph holds then. `[+甲]` and `[-甲]` are around a change's text, `{…}` a field, `(…)` a control, `<…>` a symbol, `《…》` a link.
fn after(name: &str, paragraph: &str, calls: &[(&str, Value)]) -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0345").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0333/tracked-none.docx");
    let mut package = Package::open(std::fs::read(source).unwrap()).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let (head, _) = xml.split_once("<w:body>").unwrap();
    package.set_bytes("word/document.xml", format!("{head}<w:body><w:p>{paragraph}</w:p></w:body></w:document>").into_bytes());
    std::fs::write(dir.join("in.docx"), package.save(Default::default()).unwrap()).unwrap();
    let dir = dir.canonicalize().unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let d = s.call("app_open_document", &json!({ "path": dir.join("in.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    for (tool, args) in calls {
        let mut args = args.clone();
        args["document_id"] = json!(d);
        s.call(tool, &args).unwrap_or_else(|e| panic!("{name}: {tool}: {e}"));
    }
    let out = dir.join("out.docx");
    s.call("app_save_document", &json!({ "document_id": d, "path": out.to_string_lossy() })).unwrap_or_else(|e| panic!("{name}: the save: {e}"));
    let xml = Package::open(std::fs::read(&out).unwrap()).unwrap().read("word/document.xml").unwrap();
    let doc = XmlDocument::parse(&xml).unwrap();
    let body = doc.child(doc.root_element().unwrap(), "body").unwrap();
    let mut said = String::new();
    say(&doc, doc.children_named(body, "p").next().unwrap(), &mut said);
    said
}

fn say(doc: &XmlDocument, node: NodeId, out: &mut String) {
    for n in doc.elements(node).collect::<Vec<_>>() {
        let attr = |name: &str| doc.attr_local(n, name).unwrap_or("").to_string();
        match doc.local_name(n) {
            "pPr" | "rPr" | "sdtPr" => {}
            name @ ("ins" | "del") => {
                out.push_str(&format!("[{}{} ", if name == "ins" { "+" } else { "-" }, attr("author")));
                say(doc, n, out);
                out.push(']');
            }
            "t" | "delText" => out.push_str(&doc.text(n)),
            "instrText" | "delInstrText" => out.push_str(&format!("{}:", doc.text(n).trim())),
            "fldChar" => out.push_str(match attr("fldCharType").as_str() {
                "begin" => "{",
                "end" => "}",
                _ => "",
            }),
            "fldSimple" => {
                out.push_str(&format!("{{{}:", attr("instr").trim()));
                say(doc, n, out);
                out.push('}');
            }
            "sdt" => {
                out.push('(');
                say(doc, n, out);
                out.push(')');
            }
            "hyperlink" => {
                out.push('《');
                say(doc, n, out);
                out.push('》');
            }
            "sym" => out.push_str(&format!("<{}>", attr("font"))),
            _ => say(doc, n, out),
        }
    }
}

fn range(from: usize, to: usize) -> Value {
    json!({ "from": { "paragraph": 0, "offset": from }, "to": { "paragraph": 0, "offset": to } })
}

fn replace(find: &str, with: &str) -> (&'static str, Value) {
    ("docx_replace_text", json!({ "find": find, "replace": with }))
}

fn record() -> (&'static str, Value) {
    ("docx_set_track_changes", json!({ "value": true }))
}

#[test]
fn k0341_a_link_over_a_control_or_a_field_keeps_it_in_its_place() {
    for (name, thing, said) in [("check", CHECK, "(☐)"), ("date", DATE, "{DATE:12/24}"), ("page", PAGE, "{PAGE:12}")] {
        let got = after(&format!("k0341-{name}"), &format!("{}{thing}{}", r("同意"), r("する")), &[("docx_set_hyperlink", json!({ "range": range(0, 5), "url": "https://example.com/" }))]);
        assert_eq!(got.replace(['《', '》'], ""), format!("同意{said}する"), "{name}: {got}");
        assert!(got.starts_with('《') && got.ends_with('》'), "{name}: all of it is the link: {got}");
    }
}

#[test]
fn k0342_a_thing_put_in_after_a_field_stays_there_when_the_text_between_goes() {
    let field = DATE.replace("DATE", "SEQ 図").replace("12/24", "1");
    for (name, call, said) in [
        ("field", ("docx_insert_field", json!({ "at": { "paragraph": 0, "offset": 4 }, "instruction": "DATE" })), "{DATE"),
        ("check", ("docx_insert_content_control", json!({ "at": { "paragraph": 0, "offset": 4 }, "kind": "checkbox" })), "(☐)"),
    ] {
        let got = after(&format!("k0342-{name}"), &format!("{}{field}{}", r("図"), r("削る")), &[call, ("docx_delete_text", json!({ "range": range(2, 4) }))]);
        assert!(got.starts_with("図{SEQ 図:") && got.find(said) > got.find('}'), "{name}: {got}");
        assert!(!got.contains('削'), "{name}: {got}");
    }
}

#[test]
fn k0348_text_replaced_beside_a_field_a_control_or_a_symbol_stays_on_its_side() {
    let cases = [
        ("before", format!("{}{DATE}{}", r("前"), r("旧")), "前{DATE:12/24}新"),
        ("after", format!("{}{DATE}{}", r("旧"), r("後")), "新{DATE:12/24}後"),
        ("alone", format!("{}{DATE}", r("旧")), "新{DATE:12/24}"),
        ("page", format!("{PAGE}{}", r("旧")), "{PAGE:12}新"),
        ("guide-before", format!("{}{}{GUIDE}{}", r("前"), r("旧"), r("後")), "前新(案内)後"),
        ("guide-after", format!("{}{GUIDE}{}", r("前"), r("旧")), "前(案内)新"),
        ("symbol", format!("{}{SYMBOL}{}", r("旧"), r("後")), "新<Wingdings>後"),
    ];
    for (name, paragraph, want) in cases {
        assert_eq!(after(&format!("k0348-{name}"), &paragraph, &[replace("旧", "新")]), want, "{name}");
    }
}

#[test]
fn k0348_text_replaced_inside_a_control_stays_in_it() {
    let got = after("k0348-inside", &format!("{}{CONTROL}{}", r("係"), r("印")), &[("docx_delete_text", json!({ "range": range(1, 2) })), ("docx_insert_text", json!({ "at": { "paragraph": 0, "offset": 2 }, "text": "新" }))]);
    assert!(got.starts_with("係(") && got.ends_with(")印"), "{got}");
}

#[test]
fn k0345_text_inserted_and_deleted_keeps_both() {
    for second in ["乙", "甲"] {
        let kept = format!("納期は[+甲 来月[-{second} 以降]]とする");
        let edits = [
            ("type", ("docx_insert_text", json!({ "at": { "paragraph": 0, "offset": 0 }, "text": "新" })), format!("新{kept}")),
            ("bold", ("docx_set_run_format", json!({ "range": range(0, 1), "bold": true })), kept.clone()),
            ("bold-all", ("docx_set_run_format", json!({ "range": range(0, 10), "bold": true })), kept.clone()),
            ("bold-nested", ("docx_set_run_format", json!({ "range": range(5, 6), "bold": true })), kept.clone()),
            ("replace", replace("納期", "期限"), kept.replace("納期", "期限")),
        ];
        for (name, call, want) in edits {
            assert_eq!(after(&format!("k0345-{name}-{second}"), &nested(second), &[call]), want, "{name}, {second}");
        }
        let settle = |accept: bool| after(&format!("k0345-settle-{accept}-{second}"), &nested(second), &[("docx_apply_revisions", json!({ "accept": accept }))]);
        assert_eq!(settle(true), "納期は来月とする");
        assert_eq!(settle(false), "納期はとする", "what was added goes, deleted by another or not");
    }
}

#[test]
fn k0346_a_field_or_a_control_deleted_with_the_changes_recorded_is_marked() {
    for (name, thing, length, want) in [("date", DATE, 1, "{DATE:12/24}"), ("page", PAGE, 1, "{PAGE:12}"), ("control", CONTROL, 2, "(担当)")] {
        let paragraph = format!("{}{thing}{}", r("全"), r("枚"));
        let delete = ("docx_delete_text", json!({ "range": range(0, 2 + length) }));
        assert_eq!(after(&format!("k0346-{name}"), &paragraph, &[record(), delete.clone()]), format!("[-Assistant 全{want}枚]"), "{name}");
        let settled = |accept: bool| after(&format!("k0346-{name}-{accept}"), &paragraph, &[record(), delete.clone(), ("docx_apply_revisions", json!({ "accept": accept }))]);
        assert_eq!(settled(true), "", "{name}");
        assert_eq!(settled(false), format!("全{want}枚"), "{name}");
    }
}

#[test]
fn k0350_deleted_text_is_not_found_nor_replaced() {
    let paragraph = format!("{}{}{}", r("納期は"), deleted(1, "甲", "来月"), r("とする"));
    let same = "納期は[-甲 来月]とする";
    assert_eq!(after("k0350", &paragraph, &[replace("来月", "今月")]), same);
    assert_eq!(after("k0350-tracked", &paragraph, &[record(), replace("来月", "今月")]), same);
    assert_eq!(after("k0350-over", &paragraph, &[replace("はと", "x")]), same, "nor what is on both sides of it as one");
}

#[test]
fn k0351_the_changes_of_the_headers_footers_and_notes_are_listed_and_settled() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0351");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0351/outside.docx");
    std::fs::copy(source, dir.join("in.docx")).unwrap();
    let dir = dir.canonicalize().unwrap();
    for accept in [true, false] {
        let mut s = Service::new(&[dir.clone()], false, Limits::default());
        let d = s.call("app_open_document", &json!({ "path": dir.join("in.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        let listed = s.call("docx_list_revisions", &json!({ "document_id": d })).unwrap();
        assert_eq!(listed["total"], 8, "{listed}");
        s.call("docx_apply_revisions", &json!({ "document_id": d, "accept": accept })).unwrap();
        assert_eq!(s.call("docx_list_revisions", &json!({ "document_id": d })).unwrap()["total"], 0);
        let out = dir.join(format!("out-{accept}.docx"));
        s.call("app_save_document", &json!({ "document_id": d, "path": out.to_string_lossy() })).unwrap();
        let package = Package::open(std::fs::read(&out).unwrap()).unwrap();
        for part in ["word/document.xml", "word/header1.xml", "word/footer1.xml", "word/footnotes.xml"] {
            let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
            assert!(!xml.contains("<w:ins ") && !xml.contains("<w:del "), "{part}: {xml}");
            assert_eq!((xml.contains('足'), xml.contains('消')), (accept || part.contains("footer"), !accept), "{part}: {xml}");
        }
    }
}

/// A table in a first page's header and in a footnote: its cells' text, and its rows, one inserted and one deleted.
#[test]
fn k0351_the_rows_and_cells_of_a_table_outside_the_body_are_settled() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0351-tables");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0351/outside.docx");
    let mut package = Package::open(std::fs::read(source).unwrap()).unwrap();
    let row = |change: &str, inside: &str| {
        let change = if change.is_empty() { String::new() } else { format!(r#"<w:trPr><w:{change} w:id="50" w:author="甲" w:date="2026-01-01T00:00:00Z"/></w:trPr>"#) };
        format!(r#"<w:tr>{change}<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p>{inside}</w:p></w:tc></w:tr>"#)
    };
    let table = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>{}{}{}</w:tbl>"#,
        row("", &format!("{}{}{}", r("表"), change("ins", 51, "甲", &r("増")), deleted(52, "甲", "減"))),
        row("ins", &change("ins", 53, "甲", &r("新行"))),
        row("del", &deleted(54, "甲", "旧行"))
    );
    for (part, before) in [("word/header1.xml", "<w:p>"), ("word/footnotes.xml", r#"<w:footnote w:id="2"><w:p>"#)] {
        let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
        let at = xml.find(before).unwrap() + before.len() - "<w:p>".len();
        package.set_bytes(part, format!("{}{table}{}", &xml[..at], &xml[at..]).into_bytes());
    }
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let xml = xml.replace(r#"<w:headerReference w:type="default""#, r#"<w:headerReference w:type="first""#).replace("</w:sectPr>", "<w:titlePg/></w:sectPr>");
    package.set_bytes("word/document.xml", xml.into_bytes());
    std::fs::write(dir.join("in.docx"), package.save(Default::default()).unwrap()).unwrap();
    let dir = dir.canonicalize().unwrap();
    for accept in [true, false] {
        let mut s = Service::new(&[dir.clone()], false, Limits::default());
        let d = s.call("app_open_document", &json!({ "path": dir.join("in.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        s.call("docx_apply_revisions", &json!({ "document_id": d, "accept": accept })).unwrap();
        let out = dir.join(format!("out-{accept}.docx"));
        s.call("app_save_document", &json!({ "document_id": d, "path": out.to_string_lossy() })).unwrap();
        let package = Package::open(std::fs::read(&out).unwrap()).unwrap();
        for part in ["word/header1.xml", "word/footnotes.xml"] {
            let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
            assert!(!xml.contains("<w:ins ") && !xml.contains("<w:del "), "{part}: {xml}");
            assert_eq!(["増", "減", "新行", "旧行"].map(|text| xml.contains(text)), [accept, !accept, accept, !accept], "{part}: {xml}");
        }
    }
}

/// The offsets of what is found are the positions the other tools take: a field is one.
#[test]
fn k0350_what_is_found_after_a_field_is_at_its_position() {
    after("k0350-found", &format!("{}{PAGE}{}{}", r("全"), deleted(1, "甲", "約"), r("Page 頁")), &[]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0345/k0350-found").canonicalize().unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let d = s.call("app_open_document", &json!({ "path": dir.join("out.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let found = s.call("docx_find_text", &json!({ "document_id": d, "query": "page" })).unwrap();
    assert_eq!(found["matches"], json!([{ "paragraph": 0, "offset": 3, "length": 4 }]), "{found}");
}
