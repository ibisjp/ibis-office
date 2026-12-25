// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0369: docx_replace_text left the text of text boxes as it was and answered 0. The boxes are searched too, and saved with what else they have (a link, a picture, a table).

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::Package;
use serde_json::{Value, json};

fn paragraph(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn text_box(n: usize, content: &str) -> String {
    format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{n}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx="3000000" cy="900000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{n}" name="box {n}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent>{content}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape id="s{n}" style="width:200pt;height:60pt"><v:textbox><w:txbxContent>{content}</w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r>"#,
        n * 1_000_000
    )
}

fn docx(body: &str) -> Vec<u8> {
    let mut package = Package::open(std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0408/alone.docx")).unwrap()).unwrap();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    package.set_bytes("word/document.xml", xml.into_bytes());
    package.save(Default::default()).unwrap()
}

struct T {
    s: Service,
    dir: std::path::PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn open(&mut self, bytes: &[u8]) -> Value {
        let path = self.dir.join("in.docx");
        std::fs::write(&path, bytes).unwrap();
        self.s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].clone()
    }

    fn call(&mut self, tool: &str, d: &Value, mut args: Value) -> Value {
        args["document_id"] = d.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"))
    }

    /// The document's part as it is saved.
    fn saved(&mut self, d: &Value, name: &str) -> String {
        let path = self.dir.join(name);
        self.call("app_save_document", d, json!({ "path": path.to_string_lossy(), "overwrite": true }));
        String::from_utf8(Package::open(std::fs::read(path).unwrap()).unwrap().read("word/document.xml").unwrap()).unwrap()
    }
}

fn sample() -> Vec<u8> {
    let link = r#"<w:p><w:r><w:t xml:space="preserve">see </w:t></w:r><w:hyperlink w:anchor="top"><w:r><w:rPr><w:b/></w:rPr><w:t>cat page</w:t></w:r></w:hyperlink></w:p>"#;
    let cell = |text: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr>{}</w:tc>"#, paragraph(text));
    let table = format!(r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>"#, cell("cat"), cell("a cat"));
    docx(&format!(
        r#"<w:p><w:r><w:t xml:space="preserve">cat one </w:t></w:r>{}<w:r><w:t xml:space="preserve"> Cat two</w:t></w:r>{}</w:p>{}"#,
        text_box(1, &(paragraph("cat, cat") + link)),
        text_box(2, &(table + &paragraph("c") + &paragraph("at"))),
        paragraph("no such word")
    ))
}

#[test]
fn k0369_t01_every_place_in_the_text_and_the_boxes() {
    let mut t = T::new("k0369_t01");
    for (find, new) in [("cat", "dog"), ("cat", "tiger"), ("cat", "")] {
        for match_case in [false, true] {
            let d = t.open(&sample());
            let before = t.saved(&d, "same.docx");
            let r = t.call("docx_replace_text", &d, json!({ "find": find, "replace": new, "match_case": match_case }));
            // Two in the text ("Cat" is one of them), three in the first box, two in the table of the second; not "c" and "at" of two paragraphs.
            assert_eq!(r["replaced"], if match_case { 6 } else { 7 }, "{r}");
            assert_eq!(r["warnings"], json!([]));
            let after = t.saved(&d, "out.docx");
            // Only the letters are others: the link, the table, the two contents of each box (today's and the old one beside it).
            let mut want = before.replace("cat", new);
            if !match_case {
                want = want.replace("Cat", new);
            }
            // (Two runs with no properties of their own may be one, and the text's place at the top, the default, may be said.)
            let plain = |xml: &str| xml.replace(r#" xml:space="preserve""#, "").replace("<w:t/>", "<w:t></w:t>").replace("<w:r></w:r>", "").replace("</w:r><w:r><mc:", "<mc:").replace("</mc:AlternateContent></w:r><w:r><w:t>", "</mc:AlternateContent><w:t>").replace(r#"<wps:bodyPr anchor="t"/>"#, "<wps:bodyPr/>");
            if new.is_empty() {
                assert!(!after.contains("cat") && after.matches("<w:tbl>").count() == before.matches("<w:tbl>").count() && after.matches("<w:tc>").count() == before.matches("<w:tc>").count() && after.contains(" page"), "{after}");
            } else {
                assert_eq!(plain(&after), plain(&want), "{find} to {new}, match case {match_case}");
            }
            t.call("app_undo_document", &d, json!({}));
            assert_eq!(t.saved(&d, "undone.docx"), before, "one step of undo");
            t.call("app_close_document", &d, json!({ "discard": true }));
        }
    }
}

#[test]
fn k0369_t02_the_first_place_only() {
    let mut t = T::new("k0369_t02");
    for (body, want) in [
        (format!("<w:p>{}</w:p>{}", text_box(1, &paragraph("cat cat")), paragraph("cat")), ["dog cat", "cat"]),
        (format!(r#"<w:p><w:r><w:t>cat</w:t></w:r>{}</w:p>"#, text_box(1, &paragraph("cat cat"))), ["cat cat", "dog"]),
    ] {
        let d = t.open(&docx(&body));
        assert_eq!(t.call("docx_replace_text", &d, json!({ "find": "cat", "replace": "dog", "all": false }))["replaced"], 1);
        let xml = t.saved(&d, "out.docx");
        for text in want {
            assert!(xml.contains(&format!(">{text}</w:t>")), "{text}: {xml}");
        }
        assert_eq!(xml.matches("dog").count(), if want[0] == "dog cat" { 2 } else { 1 }, "{xml}");
    }
}

#[test]
fn k0369_t03_the_search_says_where_and_what_is_recorded_is_left() {
    let mut t = T::new("k0369_t03");
    let d = t.open(&sample());
    let found = t.call("docx_find_text", &d, json!({ "query": "cat" }));
    assert_eq!(found["matches"].as_array().unwrap().len(), 2, "{found}");
    let starts: Vec<_> = found["text_box_matches"].as_array().unwrap().iter().map(|m| (m["shape_offset"].as_u64().unwrap(), m["start"].as_u64().unwrap(), m["length"].as_u64().unwrap())).collect();
    assert_eq!(starts, [(8, 0, 3), (8, 5, 3), (8, 13, 3), (17, 0, 3), (17, 7, 3)], "{found}");
    // While changes are tracked a box is left as it is, and that is said.
    t.call("docx_set_track_changes", &d, json!({ "value": true }));
    let r = t.call("docx_replace_text", &d, json!({ "find": "cat", "replace": "dog" }));
    assert_eq!((r["replaced"].as_u64(), r["warnings"][0]["code"].as_str()), (Some(2), Some("text_box_not_recorded")), "{r}");
    let xml = t.saved(&d, "tracked.docx");
    assert!(xml.contains("cat, cat") && xml.contains("cat page"), "{xml}");
}

/// The shapes of a group, one in another: found by their texts.
#[test]
fn k0369_t04_the_shapes_of_a_group() {
    let mut t = T::new("k0369_t04");
    for file in ["floating", "inline", "nested"] {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0408/{file}.docx"))).unwrap();
        let d = t.open(&bytes);
        let r = t.call("docx_replace_text", &d, json!({ "find": "beta", "replace": "delta" }));
        assert_eq!(r["replaced"], 1, "{file}: {r}");
        let xml = t.saved(&d, "out.docx");
        assert!(xml.contains("Alpha delta") && !xml.contains("Alpha beta") && xml.contains("Gamma"), "{file}: {xml}");
        t.call("app_close_document", &d, json!({ "discard": true }));
    }
}
