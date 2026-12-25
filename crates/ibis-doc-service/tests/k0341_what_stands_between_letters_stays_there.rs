// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0341, K0342, K0348 (design: tasks/doc/test-design/K0341.md): what stands between the letters of a paragraph (a field, a content control, a picture, a symbol…) stays at its place when the
//! letters beside it are linked, replaced, deleted or made bold, and saved. No answer of Word is needed: the letters change as said and nothing else moves, goes or comes.

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, FlowRunKind};
use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

fn t(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn control(properties: &str, shown: &str) -> String {
    format!("<w:sdt><w:sdtPr>{properties}</w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", t(shown))
}

/// What stands between the letters: its name, its XML, and what `order` says of it.
fn things() -> Vec<(&'static str, String, &'static str)> {
    let field = |code: &str| format!(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#, t("1"));
    let picture = r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="200000" cy="200000"/><wp:docPr id="9" name="photo"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="9" name="photo"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId8"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="200000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#;
    vec![
        ("field", field("DATE"), "{DATE}"),
        ("simple field", format!(r#"<w:fldSimple w:instr=" PAGE ">{}</w:fldSimple>"#, t("1")), "{PAGE}"),
        ("two fields", field("SEQ x") + &field("DATE"), "{SEQ x}{DATE}"),
        ("check box", control(r#"<w14:checkbox><w14:checked w14:val="0"/></w14:checkbox>"#, "☐"), "[☐]"),
        ("drop-down list", control(r#"<w:dropDownList><w:listItem w:displayText="あい" w:value="1"/></w:dropDownList>"#, "あい"), "[あい]"),
        ("date", control("<w:date/>", "12/24"), "[12/24]"),
        ("text control", control("<w:text/>", "欄"), "[欄]"),
        ("control with its guide", control("<w:showingPlcHdr/><w:text/>", "案内"), "[案内]"),
        ("picture", picture.into(), "<pic>"),
        ("symbol", r#"<w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#.into(), "<sym>"),
        ("page break", r#"<w:r><w:br w:type="page"/></w:r>"#.into(), "<page>"),
        ("line break", "<w:r><w:br/></w:r>".into(), "<br>"),
        ("tab", "<w:r><w:tab/></w:r>".into(), "<tab>"),
        ("equation", r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>x</m:t></m:r></m:oMath>"#.into(), "<math>"),
        ("ruby", r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="center"/><w:hps w:val="10"/><w:hpsRaise w:val="18"/><w:hpsBaseText w:val="21"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:t>かん</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>漢</w:t></w:r></w:rubyBase></w:ruby></w:r>"#.into(), "<ruby>"),
        ("field and check box", field("DATE") + &control(r#"<w14:checkbox><w14:checked w14:val="0"/></w14:checkbox>"#, "☐"), "{DATE}[☐]"),
    ]
}

/// Where the thing is: the letters before it and after it, which are found again in the text by these letters. In capitals: bold, so that the letters are more runs than one.
const PLACES: [(&str, &str); 5] = [("いろ", "はに"), ("いろ", ""), ("", "はに"), ("Aいろ", "はにB"), ("い", "は")];

fn letters(text: &str) -> String {
    let bold = |c: &char| c.is_ascii_uppercase();
    let letters: Vec<char> = text.chars().collect();
    letters.chunk_by(|a, b| !bold(a) && !bold(b)).map(|run| if bold(&run[0]) { format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{}</w:t></w:r>", run[0]) } else { t(&run.iter().collect::<String>()) }).collect()
}

fn docx(paragraph: &str, in_table: bool) -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" mc:Ignorable="w14""#;
    let paragraph = format!("<w:p>{paragraph}</w:p>");
    let body = if in_table { format!(r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>{paragraph}</w:tc></w:tr></w:tbl><w:p/>"#) } else { paragraph };
    let rels = |list: &str| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{list}</Relationships>"#);
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#);
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let mut zip = Writer::new();
    for (name, data) in [
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        ("_rels/.rels", rels(&rel("rId1", "officeDocument", "word/document.xml")).into_bytes()),
        ("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes()),
        ("word/_rels/document.xml.rels", rels(&rel("rId8", "image", "media/image1.png")).into_bytes()),
        ("word/media/image1.png", PNG.to_vec()),
    ] {
        zip.add(name, EntryMeta::new(), &data).unwrap();
    }
    zip.finish().unwrap()
}

/// The first paragraph of the file in a line: the letters (`*` before a bold one, `_` before one of a link), `{…}` a field, `[…]` a content control, `<…>` another thing.
fn order(bytes: &[u8]) -> String {
    fn walk(doc: &XmlDocument, node: NodeId, link: bool, bold: bool, result: &mut Vec<bool>, out: &mut String) {
        for c in doc.elements(node) {
            match doc.local_name(c) {
                "sdt" => {
                    out.push('[');
                    let mut inside = String::new();
                    if let Some(content) = doc.child(c, "sdtContent") {
                        walk(doc, content, false, false, result, &mut inside);
                    }
                    out.push_str(&inside);
                    out.push(']');
                }
                "fldSimple" => out.push_str(&format!("{{{}}}", doc.attr_local(c, "instr").unwrap().trim())),
                "instrText" => out.push_str(&format!("{{{}}}", doc.text(c).trim())),
                "fldChar" => match doc.attr_local(c, "fldCharType") {
                    Some("separate") => result.push(true),
                    Some("end") => drop(result.pop()),
                    _ => {}
                },
                "drawing" | "pict" => out.push_str("<pic>"),
                "sym" => out.push_str("<sym>"),
                "tab" => out.push_str("<tab>"),
                "br" => out.push_str(if doc.attr_local(c, "type") == Some("page") { "<page>" } else { "<br>" }),
                "oMath" | "oMathPara" => out.push_str("<math>"),
                "ruby" => out.push_str("<ruby>"),
                "hyperlink" => walk(doc, c, true, bold, result, out),
                // (In the order they are in the run: a tab and the letters after it may be in one.)
                "r" => {
                    let bold = doc.child(c, "rPr").and_then(|p| doc.child(p, "b")).is_some_and(|b| !matches!(doc.attr_local(b, "val"), Some("0" | "false")));
                    walk(doc, c, link, bold, result, out);
                }
                "t" if result.is_empty() => {
                    for ch in doc.text(c).chars() {
                        out.push_str(if link { "_" } else { "" });
                        out.push_str(if bold { "*" } else { "" });
                        out.push(ch);
                    }
                }
                "rPr" | "pPr" | "t" | "sectPr" => {}
                _ => walk(doc, c, link, bold, result, out),
            }
        }
    }
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read("word/document.xml").unwrap()).unwrap();
    let p = doc.descendants(XmlDocument::ROOT).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "p").unwrap();
    let mut out = String::new();
    walk(&doc, p, false, false, &mut Vec::new(), &mut out);
    out
}

/// Where the thing begins and ends, and how long the paragraph is, as the commands count.
fn offsets(bytes: &[u8], before: &str, after: &str) -> (usize, usize, usize) {
    let p = ibis_formats::read(bytes).unwrap();
    let Block::Paragraph(q) = &p.flow.as_deref().unwrap().body[0] else { panic!("a paragraph") };
    let len: usize = q.runs.iter().map(|r| r.len()).sum();
    assert!(!q.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.is_empty())));
    (before.chars().count(), len - after.chars().count(), len)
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

    /// The file `commands` make of `bytes`, in a line.
    fn after(&mut self, bytes: &[u8], commands: &[(&str, Value)]) -> Result<String, String> {
        let (from, to) = (self.dir.join("in.docx"), self.dir.join("out.docx"));
        std::fs::write(&from, bytes).unwrap();
        let _ = std::fs::remove_file(&to);
        let d = self.s.call("app_open_document", &json!({ "path": from.to_string_lossy() })).unwrap()["document_id"].clone();
        let mut run = || -> Result<(), String> {
            for (tool, args) in commands {
                let mut args = args.clone();
                args["document_id"] = d.clone();
                self.s.call(tool, &args).map_err(|e| format!("{tool}: {e}"))?;
            }
            self.s.call("app_save_document", &json!({ "document_id": d, "path": to.to_string_lossy() })).map_err(|e| format!("save: {e}"))?;
            Ok(())
        };
        let done = run();
        self.s.call("app_close_document", &json!({ "document_id": d, "discard": true })).unwrap();
        done.map(|()| order(&std::fs::read(&to).unwrap()))
    }
}

fn range(from: usize, to: usize) -> Value {
    json!({ "from": { "paragraph": 0, "offset": from }, "to": { "paragraph": 0, "offset": to } })
}

/// The letters as `order` has them, each with `mark`.
fn marked(text: &str, mark: &str) -> String {
    text.chars().map(|c| format!("{mark}{}{c}", if c.is_ascii_uppercase() { "*" } else { "" })).collect()
}

/// Each thing in each place: `commands` gives (the name, the commands, what the file must be then).
type Case = (String, Vec<(&'static str, Value)>, Vec<String>);

fn all(test: &str, in_table: bool, commands: impl Fn(&str, &str, &str, (usize, usize, usize)) -> Vec<Case>) {
    let mut t = T::new(test);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (name, xml, said) in things() {
        for (before, after) in PLACES {
            let paragraph = letters(before) + &xml + &letters(after);
            let bytes = docx(&paragraph, in_table);
            let was = marked(before, "") + said + &marked(after, "");
            assert_eq!(order(&bytes), was, "{name}: the sample");
            // (The offsets are the paragraph's own, in a cell or not.)
            let at = offsets(&docx(&paragraph, false), before, after);
            for (what, commands, wants) in commands(before, said, after, at) {
                n += 1;
                match t.after(&bytes, &commands) {
                    Ok(now) if wants.contains(&now) => {}
                    Ok(now) => wrong.push(format!("{name}, {was}, {what}: {now}, not {}", wants[0])),
                    Err(e) => wrong.push(format!("{name}, {was}, {what}: {e}")),
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {n} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The letters, plain, replaced or deleted a place at a time.
fn replacing(before: &str, said: &str, after: &str) -> Vec<Case> {
    let mut out = Vec::new();
    let mut finds: Vec<String> = Vec::new();
    for side in [before, after] {
        finds.push(side.into());
        finds.extend(side.chars().map(String::from));
    }
    finds.retain(|f| !f.is_empty());
    finds.sort();
    finds.dedup();
    for find in finds {
        for new in ["新", "新しい", ""] {
            // The new letters are as the first of the old ones.
            let bold = find.starts_with(|c: char| c.is_ascii_uppercase());
            let side = |s: &str| match s.split_once(find.as_str()) {
                Some((a, b)) => marked(a, "") + &new.chars().map(|c| format!("{}{c}", if bold { "*" } else { "" })).collect::<String>() + &marked(b, ""),
                None => marked(s, ""),
            };
            out.push((format!("「{find}」 to 「{new}」"), vec![("docx_replace_text", json!({ "find": find, "replace": new, "match_case": true }))], vec![side(before) + said + &side(after)]));
        }
    }
    out
}

/// T01 (K0348): the letters beside a thing replaced.
#[test]
fn k0348_t01_replaced_letters_stay_on_their_side() {
    all("k0348_t01", false, |before, said, after, _| replacing(before, said, after));
}

/// T02 (K0348): the same in the cell of a table.
#[test]
fn k0348_t02_replaced_letters_stay_on_their_side_in_a_cell() {
    all("k0348_t02", true, |before, said, after, _| replacing(before, said, after));
}

/// T03 (K0341): a link over the letters on both sides, on one side, and taken off again. What is in a control or a field may be of the link or not: its place counts.
#[test]
fn k0341_t03_a_link_moves_nothing() {
    all("k0341_t03", false, |before, said, after, (start, end, len)| {
        let link = |from: usize, to: usize| ("docx_set_hyperlink", json!({ "range": range(from, to), "url": "https://example.com/" }));
        let (b, a) = (before.chars().count(), after.chars().count());
        let first = |s: &str| s.chars().take(1).collect::<String>();
        let rest = |s: &str| s.chars().skip(1).collect::<String>();
        let mut out = Vec::new();
        if b > 0 && a > 0 {
            out.push(("a link over all".to_string(), vec![link(0, len)], vec![marked(before, "_") + said + &marked(after, "_")]));
            out.push(("a link from the 2nd letter to the first after".to_string(), vec![link(1, end + 1)], vec![marked(&first(before), "") + &marked(&rest(before), "_") + said + &marked(&first(after), "_") + &marked(&rest(after), "")]));
            out.push(("a link over all, taken off".to_string(), vec![link(0, len), ("docx_set_hyperlink", json!({ "range": range(0, len), "url": null }))], vec![marked(before, "") + said + &marked(after, "")]));
        }
        if b > 0 {
            out.push(("a link before it".to_string(), vec![link(0, start)], vec![marked(before, "_") + said + &marked(after, "")]));
        }
        if a > 0 {
            out.push(("a link after it".to_string(), vec![link(end, len)], vec![marked(before, "") + said + &marked(after, "_")]));
        }
        out
    });
}

/// T04 (K0342): something put at the end of the paragraph, then the letters between the thing and it deleted; or put at its start, and those between deleted.
#[test]
fn k0342_t04_letters_deleted_between_two_things() {
    all("k0342_t04", false, |before, said, after, (start, end, len)| {
        let at = |offset: usize| json!({ "paragraph": 0, "offset": offset });
        let puts: Vec<(&'static str, Value, &str)> = vec![
            ("docx_insert_field", json!({ "instruction": "AUTHOR" }), "{AUTHOR}"),
            ("docx_insert_page_number", json!({}), "{PAGE}"),
            ("docx_insert_content_control", json!({ "kind": "checkbox" }), "[☐]"),
            ("docx_insert_shape", json!({ "kind": "rectangle", "width": 50, "height": 20 }), "<pic>"),
            ("docx_insert_page_break", json!({}), "<page>"),
        ];
        let mut out = Vec::new();
        for (tool, args, new) in puts {
            let put = |offset: usize| {
                let mut args = args.clone();
                args["at"] = at(offset);
                (tool, args)
            };
            // A content control beside a bold letter is bold, as in Word (16.0.20625, 2026-12-24: a check box put after a bold B at the end, and before a bold A at the start).
            let beside = |bold: bool| if bold && new == "[☐]" { "[*☐]".to_string() } else { new.to_string() };
            if !after.is_empty() {
                let new = beside(after.ends_with(|c: char| c.is_ascii_uppercase()));
                out.push((format!("{tool} at the end, the letters before it deleted"), vec![put(len), ("docx_delete_text", json!({ "range": range(end, len) }))], vec![marked(before, "") + said + &new]));
            }
            if !before.is_empty() {
                let new = beside(before.starts_with(|c: char| c.is_ascii_uppercase()));
                // What is put at the start is 1 long (a field, a shape, a break, a box with one letter).
                out.push((format!("{tool} at the start, the letters after it deleted"), vec![put(0), ("docx_delete_text", json!({ "range": range(1, start + 1) }))], vec![new + said + &marked(after, "")]));
            }
        }
        out
    });
}

/// T05: letters deleted on each side, on both, and what is there made bold: nothing moves.
#[test]
fn k0342_t05_letters_deleted_or_made_bold_beside_a_thing() {
    all("k0342_t05", false, |before, said, after, (start, end, len)| {
        let delete = |from: usize, to: usize| ("docx_delete_text", json!({ "range": range(from, to) }));
        let mut out = Vec::new();
        if start > 0 {
            out.push(("the letters before it deleted".to_string(), vec![delete(0, start)], vec![said.to_string() + &marked(after, "")]));
            let bold = before.chars().map(|c| format!("*{c}")).collect::<String>();
            out.push(("the letters before it bold".to_string(), vec![("docx_set_run_format", json!({ "range": range(0, start), "bold": true }))], vec![bold + said + &marked(after, "")]));
        }
        if len > end {
            out.push(("the letters after it deleted".to_string(), vec![delete(end, len)], vec![marked(before, "") + said]));
            let bold = after.chars().map(|c| format!("*{c}")).collect::<String>();
            out.push(("the letters after it bold".to_string(), vec![("docx_set_run_format", json!({ "range": range(end, len), "bold": true }))], vec![marked(before, "") + said + &bold]));
        }
        if start > 0 && len > end {
            out.push(("all letters deleted, the last first".to_string(), vec![delete(end, len), delete(0, start)], vec![said.to_string()]));
        }
        out
    });
}

/// T06 (K0348): letters of a link replaced: the new ones are the link's, wherever in it the old ones were, and the link stays as long as it has a letter (Word's own, measured 2026-12-24).
#[test]
fn k0348_t06_replaced_letters_of_a_link_stay_in_it() {
    let mut t = T::new("k0348_t06");
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (before, after) in [("いろ", "はに"), ("", "はに"), ("いろ", ""), ("", "")] {
        for find in ["cdef", "cd", "de", "ef", "c", "f"] {
            for new in ["新", "新しい", ""] {
                for in_table in [false, true] {
                    let bytes = docx(&(letters(before) + &t_link("cdef") + &letters(after)), in_table);
                    assert_eq!(order(&bytes), marked(before, "") + "_c_d_e_f" + &marked(after, ""), "the sample");
                    let want = marked(before, "") + &marked(&"cdef".replace(find, new), "_") + &marked(after, "");
                    n += 1;
                    match t.after(&bytes, &[("docx_replace_text", json!({ "find": find, "replace": new, "match_case": true }))]) {
                        Ok(now) if now == want => {}
                        other => wrong.push(format!("{before}_{after}, 「{find}」 to 「{new}」, in a cell {in_table}: {other:?}, not {want}")),
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {n} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

fn t_link(text: &str) -> String {
    format!(r#"<w:hyperlink w:anchor="here">{}</w:hyperlink>"#, t(text))
}
