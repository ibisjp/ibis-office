// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tests of K0370 by someone other than who built it (`tasks/doc/test-design/K0370.md`): whatever a text box holds, any change of its text keeps it, in every form of the box, and
//! the change undone gives the file back byte for byte. The sample's builders are those of `docx_box_text_kept.rs`, written again here so that the two do not lean on each other.

use std::collections::BTreeMap;

use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowDocument, FlowPos, FlowRunKind, Presentation, Shape};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{Package, XmlDocument};

const DOCUMENT: &str = "word/document.xml";
const HEADER: &str = "word/header1.xml";
/// A PNG of one pixel.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

/// A document whose only paragraph with a shape, "ab" and `drawing`, is in the body or in the header.
fn docx(drawing: &str, in_header: bool) -> Vec<u8> {
    docx_with_note(drawing, in_header, "")
}

/// [`docx`], with a footnote (1) of the paragraphs `note`, if there are any.
fn docx_with_note(drawing: &str, in_header: bool, note: &str) -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" mc:Ignorable="wp14""#;
    let paragraphs = format!("<w:p><w:r><w:t>ab</w:t></w:r>{drawing}</w:p>");
    let text = "<w:p><w:r><w:t>body</w:t></w:r></w:p>";
    let (body, header) = if in_header { (text, paragraphs.as_str()) } else { (paragraphs.as_str(), text) };
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#);
    let rels = |list: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{list}</Relationships>"#);
    let images = rel("rId8", "image", "media/image1.png") + &rel("rId9", "image", "media/image2.png");
    let main = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let note_type = if note.is_empty() { String::new() } else { format!(r#"<Override PartName="/word/footnotes.xml" ContentType="{main}.footnotes+xml"/>"#) };
    let note_rel = if note.is_empty() { String::new() } else { rel("rId2", "footnotes", "footnotes.xml") };
    let types = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="{main}.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="{main}.header+xml"/>{note_type}</Types>"#
    );
    let mut zip = Writer::new();
    for (name, data) in [
        ("[Content_Types].xml", types.into_bytes()),
        ("_rels/.rels", rels(rel("rId1", "officeDocument", "word/document.xml")).into_bytes()),
        (DOCUMENT, format!("<w:document {NS}><w:body>{body}{section}</w:body></w:document>").into_bytes()),
        (HEADER, format!("<w:hdr {NS}>{header}</w:hdr>").into_bytes()),
        ("word/_rels/document.xml.rels", rels(rel("rId1", "header", "header1.xml") + &images + &note_rel).into_bytes()),
        ("word/_rels/header1.xml.rels", rels(images).into_bytes()),
        ("word/media/image1.png", [PNG, b"1"].concat()),
        ("word/media/image2.png", [PNG, b"2"].concat()),
    ] {
        zip.add(name, EntryMeta::new(), &data).unwrap();
    }
    if !note.is_empty() {
        let notes = format!(r#"<w:footnotes {NS}><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote><w:footnote w:id="1">{note}</w:footnote></w:footnotes>"#);
        zip.add("word/footnotes.xml", EntryMeta::new(), notes.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

/// A paragraph.
fn p(runs: &str) -> String {
    format!("<w:p>{runs}</w:p>")
}

fn t(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

/// A picture in the line of text, without its run.
fn picture(rel: u32) -> String {
    format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="200000" cy="200000"/><wp:docPr id="{rel}0" name="photo {rel}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{rel}0" name="photo {rel}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{rel}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="200000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

fn pic(rel: u32) -> String {
    format!("<w:r>{}</w:r>", picture(rel))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    /// Today's shape, the old one beside it.
    Both,
    Drawing,
    Vml,
}

fn text_box(content: &str, form: Form) -> String {
    let content = format!("<w:txbxContent>{content}</w:txbxContent>");
    let vml = format!(r##"<w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml" id="box" type="#_x0000_t202" style="position:absolute;margin-left:10pt;margin-top:10pt;width:200pt;height:100pt"><v:textbox>{content}</v:textbox></v:shape></w:pict>"##);
    let drawing = format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="2000000" cy="800000"/><wp:docPr id="50" name="the box"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvPr id="50" name="the box"/><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2000000" cy="800000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx>{content}</wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    );
    match form {
        Form::Both => format!(r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps">{drawing}</mc:Choice><mc:Fallback>{vml}</mc:Fallback></mc:AlternateContent></w:r>"#),
        Form::Drawing => format!("<w:r>{drawing}</w:r>"),
        Form::Vml => format!("<w:r>{vml}</w:r>"),
    }
}

fn flow(p: &Presentation) -> &FlowDocument {
    p.flow.as_deref().unwrap()
}

/// The shape of the document and where it is.
fn the_shape(p: &Presentation) -> (FlowPos, Shape) {
    let f = flow(p);
    f.body
        .iter()
        .chain(&f.header)
        .find_map(|b| {
            let Block::Paragraph(q) = b else { return None };
            let mut offset = 0;
            for run in &q.runs {
                if let FlowRunKind::Shape(s) = &run.kind {
                    return Some((FlowPos { para: q.id, offset }, (**s).clone()));
                }
                offset += run.len();
            }
            None
        })
        .expect("a shape")
}

fn text_of(p: &Presentation) -> String {
    the_shape(p).1.text_body().map(|b| b.text()).unwrap_or_default()
}

/// What stands between "ab" and "cd" in the box: its name, its XML, and the elements that must be there as often after the change.
fn kinds() -> Vec<(&'static str, String, &'static [&'static str])> {
    let field = |code: &str, shown: &str| {
        format!(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#)
    };
    vec![
        ("picture", pic(8), &["drawing", "blip"]),
        ("two pictures in one run", format!("<w:r>{}{}</w:r>", picture(8), picture(9)), &["drawing", "blip"]),
        ("complex field", field("PAGE", "7"), &["fldChar", "instrText"]),
        ("field in a field", format!("{}{}", field("DATE", "1/2"), field("NUMPAGES", "9")), &["fldChar", "instrText"]),
        ("simple field", r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>7</w:t></w:r></w:fldSimple>"#.into(), &["fldSimple"]),
        ("link", r#"<w:hyperlink w:anchor="x"><w:r><w:t>go</w:t></w:r></w:hyperlink>"#.into(), &["hyperlink"]),
        ("insertion", r#"<w:ins w:id="7" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:t>in</w:t></w:r></w:ins>"#.into(), &["ins"]),
        ("deletion", r#"<w:del w:id="7" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>out</w:delText></w:r></w:del>"#.into(), &["del", "delText"]),
        ("moved away", r#"<w:moveFrom w:id="7" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:t>out</w:t></w:r></w:moveFrom>"#.into(), &["moveFrom"]),
        ("content control", r#"<w:sdt><w:sdtPr><w:tag w:val="k"/></w:sdtPr><w:sdtContent><w:r><w:t>cc</w:t></w:r></w:sdtContent></w:sdt>"#.into(), &["sdt", "tag"]),
        ("check box", r#"<w:sdt><w:sdtPr><w14:checkbox xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w14:checked w14:val="1"/></w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>☒</w:t></w:r></w:sdtContent></w:sdt>"#.into(), &["sdt", "checkbox"]),
        ("equation", r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>x+1</m:t></m:r></m:oMath>"#.into(), &["oMath"]),
        ("ruby", r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="center"/><w:hps w:val="10"/><w:hpsRaise w:val="18"/><w:hpsBaseText w:val="21"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:t>かん</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>漢</w:t></w:r></w:rubyBase></w:ruby></w:r>"#.into(), &["ruby", "rubyBase"]),
        ("symbol", r#"<w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#.into(), &["sym"]),
        ("hyphens", "<w:r><w:noBreakHyphen/><w:softHyphen/></w:r>".into(), &["noBreakHyphen", "softHyphen"]),
        ("tab", "<w:r><w:tab/></w:r>".into(), &["tab"]),
        ("tab to a margin", r#"<w:r><w:ptab w:relativeTo="margin" w:alignment="right" w:leader="none"/></w:r>"#.into(), &["ptab"]),
        ("bookmark", r#"<w:bookmarkStart w:id="3" w:name="here"/><w:r><w:t>bm</w:t></w:r><w:bookmarkEnd w:id="3"/>"#.into(), &["bookmarkStart", "bookmarkEnd"]),
        ("embedded object", r##"<w:r><w:object w:dxaOrig="1000" w:dyaOrig="1000"><v:shape xmlns:v="urn:schemas-microsoft-com:vml" id="ole" style="width:50pt;height:50pt"><v:imagedata r:id="rId8"/></v:shape><o:OLEObject xmlns:o="urn:schemas-microsoft-com:office:office" Type="Embed" ProgID="Package" ShapeID="ole" DrawAspect="Icon" ObjectID="_1" r:id="rId9"/></w:object></w:r>"##.into(), &["object", "OLEObject", "imagedata"]),
        ("smart tag", r#"<w:smartTag w:uri="u" w:element="e"><w:r><w:t>st</w:t></w:r></w:smartTag>"#.into(), &["smartTag"]),
        ("right-to-left run", r#"<w:r><w:rPr><w:rtl/></w:rPr><w:t>שלום</w:t></w:r>"#.into(), &["rtl"]),
        ("letters outside the BMP", "<w:r><w:rPr><w:vanish w:val=\"0\"/></w:rPr><w:t>𠮷😀</w:t></w:r>".into(), &["vanish"]),
    ]
}

/// How often each element is in each `w:txbxContent` of the document.
fn counts(bytes: &[u8]) -> Vec<BTreeMap<String, usize>> {
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read(DOCUMENT).unwrap()).unwrap();
    doc.descendants(XmlDocument::ROOT)
        .into_iter()
        .filter(|&n| doc.is_element(n) && doc.local_name(n) == "txbxContent")
        .map(|n| {
            let mut out = BTreeMap::new();
            for e in doc.descendants(n).into_iter().filter(|&e| doc.is_element(e)) {
                *out.entry(doc.local_name(e).to_string()).or_default() += 1;
            }
            out
        })
        .collect()
}

type Change = (&'static str, usize, usize, &'static str);

/// Each change (its name, where, how many characters are taken, what is put) that does not touch what is between "ab" and "cd".
fn changes(len: usize) -> Vec<Change> {
    vec![
        ("typed at the start", 0, 0, "X"),
        ("typed in the first word", 1, 0, "日本"),
        ("typed in the last word", len - 1, 0, "😀"),
        ("typed at the end", len, 0, "X"),
        ("the first letter deleted", 0, 1, ""),
        ("the last letter deleted", len - 1, 1, ""),
        ("the first word cut in two paragraphs", 1, 0, "\n"),
        ("the last word cut in two paragraphs", len - 1, 0, "\n"),
        ("a tab typed", 1, 0, "\t"),
    ]
}

/// D1: each kind of content × each change × each form of the box.
#[test]
fn k0370_d1_whatever_is_in_a_box_stays_when_its_text_is_changed() {
    let mut wrong = Vec::new();
    let mut n = 0;
    for (kind, xml, marks) in kinds() {
        for form in [Form::Both, Form::Drawing, Form::Vml] {
            let bytes = docx(&text_box(&p(&(t("ab") + &xml + &t("cd"))), form), false);
            let before = counts(&bytes);
            assert!(before.iter().all(|c| marks.iter().all(|m| c.contains_key(*m))), "{kind}: the sample has it");
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let (at, shape) = the_shape(&opened.presentation);
            let text = shape.text_body().unwrap().text();
            assert!(text.starts_with("ab") && text.ends_with("cd"), "{kind}, {form:?}: {text:?}");
            for (change, start, remove, insert) in changes(text.chars().count()) {
                n += 1;
                let name = format!("{kind}, {form:?}, {change}");
                let mut document = Document::new(opened.presentation.clone());
                document.execute(vec![Command::Flow(FlowCommand::ReplaceShapeTextRange { at, start, remove, insert: insert.into() })]).unwrap();
                let want = text_of(document.presentation());
                let saved = match opened.source.save(document.presentation(), SaveOptions::default()) {
                    Ok(saved) => saved,
                    Err(e) => {
                        wrong.push(format!("{name}: not saved: {e}"));
                        continue;
                    }
                };
                for (copy, (was, now)) in before.iter().zip(counts(&saved)).enumerate() {
                    for m in marks {
                        // (A tab typed is one more.)
                        let of = |c: &BTreeMap<String, usize>| c.get(*m).copied().unwrap_or(0);
                        if of(&now) < of(was) {
                            wrong.push(format!("{name}, copy {copy}: {} {m} of {}", of(&now), of(was)));
                        }
                    }
                }
                let read = text_of(&ibis_formats::read(&saved).unwrap());
                if read != want {
                    wrong.push(format!("{name}: read again {read:?}, edited to {want:?}"));
                }
                document.undo();
                if opened.source.save(document.presentation(), SaveOptions::default()).unwrap() != bytes {
                    wrong.push(format!("{name}: undone, the file is another"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} faults in {n} changes:\n{}", wrong.len(), wrong.join("\n"));
}

/// D2: all the letters of the box typed over, or deleted: what is not letters stays.
#[test]
fn k0370_d2_what_is_not_letters_stays_when_all_letters_go() {
    let mut wrong = Vec::new();
    let mut n = 0;
    for (kind, xml, marks) in kinds().into_iter().filter(|k| ["picture", "two pictures in one run", "deletion", "moved away", "equation", "embedded object"].contains(&k.0)) {
        for form in [Form::Both, Form::Drawing, Form::Vml] {
            let bytes = docx(&text_box(&(p(&(t("ab") + &xml + &t("cd"))) + &p(&t("more"))), form), false);
            let before = counts(&bytes);
            let opened = ibis_formats::open(bytes).unwrap();
            let at = the_shape(&opened.presentation).0;
            for text in ["", "new", "x\ny\nz"] {
                n += 1;
                let mut document = Document::new(opened.presentation.clone());
                document.execute(vec![Command::Flow(FlowCommand::SetShapeText { at, text: text.into() })]).unwrap();
                match opened.source.save(document.presentation(), SaveOptions::default()) {
                    Err(e) => wrong.push(format!("{kind}, {form:?}, {text:?}: not saved: {e}")),
                    Ok(saved) => {
                        if before.iter().zip(counts(&saved)).any(|(was, now)| marks.iter().any(|m| was.get(*m) > now.get(*m))) {
                            wrong.push(format!("{kind}, {form:?}, {text:?}: lost"));
                        }
                        let read = text_of(&ibis_formats::read(&saved).unwrap());
                        if read != text {
                            wrong.push(format!("{kind}, {form:?}: read again {read:?}, not {text:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} faults in {n} changes:\n{}", wrong.len(), wrong.join("\n"));
}

/// D3: ten changes one after another, saved after each from the file saved before (as a person does), keep all that the box holds.
#[test]
fn k0370_d3_ten_saves_one_after_another() {
    let all: String = kinds().iter().map(|k| k.1.clone()).collect();
    let marks: Vec<&str> = kinds().iter().flat_map(|k| k.2.iter().copied()).collect();
    for form in [Form::Both, Form::Drawing, Form::Vml] {
        let mut bytes = docx(&text_box(&p(&(t("ab") + &all + &t("cd"))), form), false);
        let before = counts(&bytes);
        for i in 0..10usize {
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let (at, shape) = the_shape(&opened.presentation);
            let len = shape.text_body().unwrap().text().chars().count();
            let mut document = Document::new(opened.presentation.clone());
            let start = if i % 2 == 0 { 1 } else { len - 1 };
            document.execute(vec![Command::Flow(FlowCommand::ReplaceShapeTextRange { at, start, remove: 0, insert: format!("{i}") })]).unwrap();
            let want = text_of(document.presentation());
            bytes = opened.source.save(document.presentation(), SaveOptions::default()).unwrap_or_else(|e| panic!("{form:?}, save {i}: {e}"));
            assert_eq!(text_of(&ibis_formats::read(&bytes).unwrap()), want, "{form:?}, save {i}");
            for (was, now) in before.iter().zip(counts(&bytes)) {
                for m in &marks {
                    assert!(now.get(*m) >= was.get(*m), "{form:?}, save {i}: {m} {:?} of {:?}", now.get(*m), was.get(*m));
                }
            }
        }
    }
}

/// D5: a letter typed in a paragraph whose end is recorded as deleted, inserted or moved is not recorded so itself: that record is of the paragraph's end (`w:pPr/w:rPr`), and a run's own
/// properties have no such element. In a text box of each form, in the body, in a cell, in a footnote and in the header. `K0370_OUT=<folder>` keeps the files for Word, in its folder `d5`.
#[test]
fn k0370_d5_the_record_of_a_paragraphs_end_is_not_the_typed_letters() {
    const RECORDS: [&str; 4] = ["ins", "del", "moveFrom", "moveTo"];
    const PLACES: [&str; 7] = ["box", "box-drawing", "box-vml", "body", "cell", "footnote", "header"];
    let keep = std::env::var_os("K0370_OUT").map(|d| std::path::PathBuf::from(d).join("d5"));
    let (mut wrong, mut n) = (Vec::new(), 0);
    for record in RECORDS {
        for (what, runs) in [("text", t("abcd")), ("gone", r#"<w:del w:id="8" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>gone</w:delText></w:r></w:del>"#.to_string()), ("nothing", String::new())] {
            for place in PLACES {
                n += 1;
                let two = format!(r#"<w:p><w:pPr><w:rPr><w:{record} w:id="7" w:author="a" w:date="2026-01-01T00:00:00Z"/></w:rPr></w:pPr>{runs}</w:p>"#) + &p(&t("more"));
                let beside = format!("</w:p>{two}<w:p>");
                let bytes = match place {
                    "box" => docx(&text_box(&two, Form::Both), false),
                    "box-drawing" => docx(&text_box(&two, Form::Drawing), false),
                    "box-vml" => docx(&text_box(&two, Form::Vml), false),
                    "body" => docx(&beside, false),
                    "header" => docx(&beside, true),
                    "cell" => docx(&format!(r#"</w:p><w:tbl><w:tblPr><w:tblW w:w="3000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{two}</w:tc></w:tr></w:tbl><w:p>"#), false),
                    _ => docx_with_note(r#"<w:r><w:footnoteReference w:id="1"/></w:r>"#, false, &two),
                };
                let part = match place {
                    "footnote" => "word/footnotes.xml",
                    "header" => HEADER,
                    _ => DOCUMENT,
                };
                let opened = ibis_formats::open(bytes).unwrap();
                let command = if place.starts_with("box") {
                    FlowCommand::ReplaceShapeTextRange { at: the_shape(&opened.presentation).0, start: 0, remove: 0, insert: "Ж".into() }
                } else {
                    // The paragraph is the one before "more".
                    let all = ibis_doc_model::flow_command::all_paragraphs_everywhere(flow(&opened.presentation));
                    let more = all.iter().position(|q| q.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "more"))).unwrap();
                    FlowCommand::InsertText { at: FlowPos::new(all[more - 1].id, 0), text: "Ж".into(), format: None }
                };
                let mut document = Document::new(opened.presentation.clone());
                document.execute(vec![Command::Flow(command)]).unwrap();
                let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
                if let Some(dir) = &keep {
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(dir.join(format!("{place}-{record}-{what}.docx")), &saved).unwrap();
                }
                let doc = XmlDocument::parse(&Package::open(saved).unwrap().read(part).unwrap()).unwrap();
                let named = |n, name: &str| doc.is_element(n) && doc.local_name(n) == name;
                let all = doc.descendants(XmlDocument::ROOT);
                let marked = all.iter().any(|&n| RECORDS.iter().any(|r| named(n, r)) && doc.parent(n).is_some_and(|q| named(q, "rPr") && doc.parent(q).is_some_and(|run| named(run, "r"))));
                if marked {
                    wrong.push(format!("{place}, {record}, {what}"));
                }
                // (The end's own record is still there.)
                let end = all.iter().any(|&n| named(n, record) && doc.parent(n).is_some_and(|q| named(q, "rPr") && doc.parent(q).is_some_and(|q| named(q, "pPr"))));
                if !end {
                    wrong.push(format!("{place}, {record}, {what}: the record of the end is lost"));
                }
            }
        }
    }
    assert_eq!(n, 84);
    assert!(wrong.is_empty(), "{} faults of {n} typed letters:\n{}", wrong.len(), wrong.join("\n"));
}

/// D4: every document of `test/` that has text boxes: a letter typed in the middle of each box that has text, saved. No part has fewer elements of any kind than before, but for the marks of
/// spelling, of the last layout and of where the text was edited, and each box read again has the text it was given. `K0370_OUT=<folder>` keeps the saved files for Word.
#[test]
fn k0370_d4_the_boxes_of_every_document_of_the_tests() {
    const NOT_CONTENT: &[&str] = &["proofErr", "lastRenderedPageBreak", "lang", "noProof", "r", "t", "rPr", "rFonts", "AlternateContent", "Fallback", "Choice", "p", "pPr"];
    fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                files(&path, out);
            } else if path.extension().is_some_and(|x| x == "docx") {
                out.push(path);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test");
    let mut all = Vec::new();
    for dir in ["editing", "fixtures", "corpus-report", "benchmark"] {
        files(&root.join(dir), &mut all);
    }
    all.sort();
    let count = |package: &Package, part: &str| -> BTreeMap<String, usize> {
        let doc = XmlDocument::parse(&package.read(part).unwrap()).unwrap();
        let mut out = BTreeMap::new();
        for n in doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && !NOT_CONTENT.contains(&doc.local_name(n))) {
            // (What an old copy of a box holds goes with the copy, when the copy's text was another one.)
            let old = std::iter::successors(Some(n), |&q| doc.parent(q)).any(|q| doc.is_element(q) && doc.local_name(q) == "Fallback");
            if !old {
                *out.entry(doc.local_name(n).to_string()).or_default() += 1;
            }
        }
        out
    };
    let keep = std::env::var_os("K0370_OUT").map(std::path::PathBuf::from);
    let (mut documents, mut boxes, mut refused, mut wrong) = (0, 0, Vec::new(), Vec::new());
    for path in all {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let Ok(opened) = ibis_formats::open(bytes.clone()) else { continue };
        let Some(f) = opened.presentation.flow.as_deref() else { continue };
        let mut places = Vec::new();
        for q in ibis_doc_model::flow_command::all_paragraphs_everywhere(f) {
            let mut offset = 0;
            for run in &q.runs {
                if let FlowRunKind::Shape(s) = &run.kind
                    && let Some(text) = s.text_body().map(|b| b.text()).filter(|t| !t.is_empty())
                {
                    places.push((FlowPos { para: q.id, offset }, text));
                }
                offset += run.len();
            }
        }
        let mut document = Document::new(opened.presentation.clone());
        let mut edited = 0;
        for (at, text) in &places {
            let middle = text.chars().count() / 2;
            match document.execute(vec![Command::Flow(FlowCommand::ReplaceShapeTextRange { at: *at, start: middle, remove: 0, insert: "Ж".into() })]) {
                Ok(_) => edited += 1,
                Err(e) => refused.push(format!("{name}: {e:?}: {text:.40?}")),
            }
        }
        if edited == 0 {
            continue;
        }
        documents += 1;
        boxes += edited;
        let texts = |p: &Presentation| -> Vec<String> {
            ibis_doc_model::flow_command::all_paragraphs_everywhere(p.flow.as_deref().unwrap())
                .iter()
                .flat_map(|q| &q.runs)
                .filter_map(|r| if let FlowRunKind::Shape(s) = &r.kind { s.text_body().map(|b| b.text()) } else { None })
                .filter(|t| t.contains('Ж'))
                .collect()
        };
        let want = texts(document.presentation());
        let saved = match opened.source.save(document.presentation(), SaveOptions::default()) {
            Ok(saved) => saved,
            Err(e) => {
                refused.push(format!("{name}: not saved: {e}"));
                continue;
            }
        };
        let (was, now) = (Package::open(bytes).unwrap(), Package::open(saved.clone()).unwrap());
        for part in was.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml") && (n.contains("document") || n.contains("header") || n.contains("footer"))) {
            let (a, b) = (count(&was, part), count(&now, part));
            // (A SmartArt graphic with a changed text is saved as a group of its shapes, by design: `a_changed_smartart_graphic_keeps_its_place`. Its text is read again below.)
            let of = |c: &BTreeMap<String, usize>, k: &str| c.get(k).copied().unwrap_or(0);
            let made_groups = of(&a, "relIds") + of(&a, "wgp") <= of(&b, "relIds") + of(&b, "wgp");
            let lost: Vec<String> = a.iter().filter(|(k, n)| of(&b, k) < **n && !(*k == "relIds" && made_groups)).map(|(k, n)| format!("{k} {n}->{}", b.get(k).copied().unwrap_or(0))).collect();
            if !lost.is_empty() {
                wrong.push(format!("{name} {part}: {}", lost.join(", ")));
            }
        }
        let read = ibis_formats::read(&saved).unwrap();
        if texts(&read) != want {
            wrong.push(format!("{name}: a box read again has another text"));
        }
        if let Some(dir) = &keep {
            std::fs::create_dir_all(dir).unwrap();
            let flat = name.replace('/', "~");
            std::fs::copy(&path, dir.join(format!("{flat}.before.docx"))).unwrap();
            std::fs::write(dir.join(format!("{flat}.after.docx")), saved).unwrap();
        }
    }
    println!("{documents} documents, {boxes} boxes; refused {}:\n{}", refused.len(), refused.join("\n"));
    assert!(documents >= 50, "only {documents} documents have boxes");
    assert!(wrong.is_empty(), "{} faults:\n{}", wrong.len(), wrong.join("\n"));
}
