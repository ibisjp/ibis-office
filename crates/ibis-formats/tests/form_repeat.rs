// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #270: a table row of a DOCX form that repeats once for each item of a list (the lines of a statement that grow).
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_formats::{form_template, read_docx};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn field(id: &str, placeholder: &str) -> String {
    format!(r#"<w:sdt><w:sdtPr><w:tag w:val="ibis.form.{id}"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>{placeholder}</w:t></w:r></w:sdtContent></w:sdt>"#)
}

/// A template: the customer's name, then a table of a header row and one row of `items.name` and `items.price`, then a closing line.
fn template() -> Vec<u8> {
    let cell = |inner: &str| format!("<w:tc><w:p>{inner}</w:p></w:tc>");
    let body = format!(
        r#"<w:p>{}</w:p><w:tbl><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl><w:p><w:r><w:t>end</w:t></w:r></w:p>"#,
        field("customer", "CUSTOMER"),
        cell("<w:r><w:t>Item</w:t></w:r>"),
        cell("<w:r><w:t>Price</w:t></w:r>"),
        cell(&field("items.name", "NAME")),
        cell(&field("items.price", "PRICE")),
    );
    let document = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}"><w:body>{body}<w:sectPr/></w:body></w:document>"#);
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    z.finish().unwrap()
}

fn definition(template: &[u8]) -> Value {
    json!({
        "form": {"id": "statement", "version": 1},
        "fields": {"customer": "text"},
        "repeats": {"items": {"fields": {"name": "text", "price": {"type": "number", "format": "#,##0"}}, "maxItems": 3}},
        "templateSha256": format!("{:x}", Sha256::digest(template)),
    })
}

fn record(items: Value) -> Value {
    json!({"form": {"id": "statement", "version": 1}, "data": {"customer": "Sora Co.", "items": items}})
}

fn rows(bytes: &[u8]) -> Vec<Vec<String>> {
    let doc = read_docx(bytes).unwrap().flow.unwrap();
    for b in &doc.body {
        if let ibis_doc_model::Block::Table(t) = b {
            return t.rows.iter().map(|r| r.cells.iter().map(|c| c.blocks.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<String>()).collect()).collect();
        }
    }
    panic!("no table");
}

/// R1: the row is written once for each item, in order, with the number format of the field; the fields outside the table are filled as before.
#[test]
fn a_row_repeats_for_each_item() {
    let template = template();
    let out = form_template::fill(&template, &definition(&template), &record(json!([{"name": "Pen", "price": "1200"}, {"name": "Ink", "price": "3400"}]))).unwrap();
    let table = rows(&out);
    assert_eq!(table, vec![vec!["Item".to_owned(), "Price".to_owned()], vec!["Pen".into(), "1,200".into()], vec!["Ink".into(), "3,400".into()]]);
}

/// R2: no item removes the row (the header stays); one item is the template row filled.
#[test]
fn no_item_removes_the_row() {
    let template = template();
    let out = form_template::fill(&template, &definition(&template), &record(json!([]))).unwrap();
    assert_eq!(rows(&out).len(), 1);
    let out = form_template::fill(&template, &definition(&template), &record(json!([{"name": "Pen", "price": "5"}]))).unwrap();
    assert_eq!(rows(&out)[1], vec!["Pen".to_owned(), "5".into()]);
}

/// R3: more items than `maxItems`, an item with a missing or an extra field, a value that breaks its field's type, and a record with no list are refused.
#[test]
fn a_record_that_does_not_fit_the_repeat_is_refused() {
    let template = template();
    let def = definition(&template);
    let item = || json!({"name": "x", "price": "1"});
    assert!(form_template::fill(&template, &def, &record(json!([item(), item(), item(), item()]))).is_err(), "maxItems 3");
    assert!(form_template::fill(&template, &def, &record(json!([{"name": "x"}]))).is_err(), "a missing field");
    assert!(form_template::fill(&template, &def, &record(json!([{"name": "x", "price": "1", "memo": "y"}]))).is_err(), "an extra field");
    assert!(form_template::fill(&template, &def, &record(json!([{"name": "x", "price": "abc"}]))).is_err(), "not a number");
    let mut no_list = record(json!([]));
    no_list["data"].as_object_mut().unwrap().remove("items");
    assert!(form_template::fill(&template, &def, &no_list).is_err(), "no list");
}

/// R4: a repeat whose fields are not in one table row is refused.
#[test]
fn a_repeat_outside_a_row_is_refused() {
    let template = template();
    let mut def = definition(&template);
    def["repeats"] = json!({"nowhere": {"fields": {"a": "text"}}});
    let rec = json!({"form": {"id": "statement", "version": 1}, "data": {"customer": "c", "nowhere": [{"a": "1"}]}});
    assert!(form_template::fill(&template, &def, &rec).is_err());
}

/// D1: the definition made for a template takes a record of its fields (every field text), carries the digest of the template, and refuses a bad form ID.
#[test]
fn a_definition_is_made_for_a_template() {
    let template = template();
    let definition = form_template::make_definition(&template, "statement").unwrap();
    assert_eq!(definition["fields"], json!({"customer": "text", "items.name": "text", "items.price": "text"}));
    assert_eq!(definition["templateSha256"], format!("{:x}", Sha256::digest(&template)));
    assert!(form_template::make_definition(&template, "bad id").is_err());
    // A form of no repeat: the made definition and a record of its three fields fill it as text.
    let record = json!({"form": {"id": "statement", "version": 1}, "data": {"customer": "c", "items.name": "n", "items.price": "p"}});
    assert!(form_template::fill(&template, &definition, &record).is_ok());
}
