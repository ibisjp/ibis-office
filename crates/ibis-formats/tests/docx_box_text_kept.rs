// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The text of a text box changed (K0370): its paragraphs were written anew from the text alone, so the pictures, the links, the fields and the deletions of the box were gone.
//! Only the characters that are others are written now. A chart has no turn in the file (K0387): turning one is refused.

use ibis_doc_model::{Block, Command, Document, EditError, EmuSize, FlowCommand, FlowDocument, FlowPos, FlowRunKind, PictureLook, Presentation, Shape, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{NodeId, Package, XmlDocument};

const DOCUMENT: &str = "word/document.xml";
const HEADER: &str = "word/header1.xml";
/// A PNG of one pixel.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

/// A document whose only paragraph with a shape, "ab" and `drawing`, is in the body or in the header.
fn docx(drawing: &str, in_header: bool) -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" mc:Ignorable="wp14""#;
    let paragraphs = format!("<w:p><w:r><w:t>ab</w:t></w:r>{drawing}</w:p>");
    let text = "<w:p><w:r><w:t>body</w:t></w:r></w:p>";
    let (body, header) = if in_header { (text, paragraphs.as_str()) } else { (paragraphs.as_str(), text) };
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#);
    let rels = |list: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{list}</Relationships>"#);
    let images = rel("rId8", "image", "media/image1.png") + &rel("rId9", "image", "media/image2.png");
    let main = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let types = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="{main}.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="{main}.header+xml"/></Types>"#
    );
    let mut zip = Writer::new();
    for (name, data) in [
        ("[Content_Types].xml", types.into_bytes()),
        ("_rels/.rels", rels(rel("rId1", "officeDocument", "word/document.xml")).into_bytes()),
        (DOCUMENT, format!("<w:document {NS}><w:body>{body}{section}</w:body></w:document>").into_bytes()),
        (HEADER, format!("<w:hdr {NS}>{header}</w:hdr>").into_bytes()),
        ("word/_rels/document.xml.rels", rels(rel("rId1", "header", "header1.xml") + &images).into_bytes()),
        ("word/_rels/header1.xml.rels", rels(images).into_bytes()),
        ("word/media/image1.png", [PNG, b"1"].concat()),
        ("word/media/image2.png", [PNG, b"2"].concat()),
    ] {
        zip.add(name, EntryMeta::new(), &data).unwrap();
    }
    zip.finish().unwrap()
}

fn t(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn p(content: &str) -> String {
    format!(r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>{content}</w:p>"#)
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

/// What `command` makes of the file.
fn edited(bytes: &[u8], command: impl FnOnce(FlowPos) -> FlowCommand) -> Result<(Vec<u8>, String), EditError> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let at = the_shape(document.presentation()).0;
    document.execute(vec![Command::Flow(command(at))])?;
    let text = text_of(document.presentation());
    Ok((opened.source.save(document.presentation(), SaveOptions::default()).unwrap(), text))
}

/// Each `w:txbxContent` of the part in a line: its text, `[8]` a picture, `<…>` a link, `(…)` a deletion, `{…}` a field, `«…»` a content control, `|` a line break and `¶` between paragraphs.
fn contents(bytes: &[u8], part: &str) -> Vec<String> {
    fn walk(doc: &XmlDocument, node: NodeId, out: &mut String) {
        for c in doc.elements(node) {
            let (open, close) = match doc.local_name(c) {
                "hyperlink" => ("<", ">"),
                "del" => ("(", ")"),
                "fldSimple" => ("{", "}"),
                "sdt" => ("«", "»"),
                "tc" => ("‹", "›"),
                "br" => ("|", ""),
                "tab" => ("\t", ""),
                "t" | "delText" => {
                    out.push_str(&doc.text(c));
                    continue;
                }
                "blip" => {
                    out.push_str(&format!("[{}]", doc.attr_local(c, "embed").unwrap().trim_start_matches("rId")));
                    continue;
                }
                "p" if !matches!(out.chars().last(), None | Some('‹' | '«')) => ("¶", ""),
                _ => ("", ""),
            };
            out.push_str(open);
            walk(doc, c, out);
            out.push_str(close);
        }
    }
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read(part).unwrap()).unwrap();
    doc.descendants(XmlDocument::ROOT)
        .into_iter()
        .filter(|&n| doc.is_element(n) && doc.local_name(n) == "txbxContent")
        .map(|n| {
            let mut out = String::new();
            walk(&doc, n, &mut out);
            out
        })
        .collect()
}

/// (what the box has, the text it is given, what it has then)
fn cases() -> Vec<(String, &'static str, &'static str)> {
    let mixed = p(&(t("ab") + &pic(8) + &t("cd")));
    let link = r#"<w:hyperlink w:anchor="x"><w:r><w:t>cd</w:t></w:r></w:hyperlink>"#;
    let del = r#"<w:del w:id="1" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>zz</w:delText></w:r></w:del>"#;
    vec![
        (mixed.clone(), "aXcd", "aX[8]cd"),
        (mixed.clone(), "abXcd", "abX[8]cd"),
        (mixed.clone(), "abcdX", "ab[8]cdX"),
        (mixed.clone(), "new", "new[8]"),
        (mixed.clone(), "", "[8]"),
        (mixed.clone(), "a\nbcd", "a¶b[8]cd"),
        (mixed.clone(), "abc\nd", "ab[8]c¶d"),
        // All in one run.
        (p(&format!("<w:r><w:t>ab</w:t>{}<w:tab/><w:t>cd</w:t></w:r>", picture(8))), "abc\td", "ab[8]c\td"),
        (p(&(pic(8) + &t("cd"))), "Xcd", "[8]Xcd"),
        (p(&(t("ab") + &pic(8))), "abX", "abX[8]"),
        (p(&(t("ab") + &pic(8) + &pic(9) + &t("cd"))), "Xabcd", "Xab[8][9]cd"),
        // A paragraph of a picture alone, typed in; one taken into the one before it.
        (p(&pic(8)) + &p(&t("x")), "a\nx", "[8]a¶x"),
        (p(&t("ab")) + &p(&pic(8)) + &p(&t("cd")), "abcd", "ab[8]cd"),
        (p(&(t("ab") + &pic(8))) + &p(&(pic(9) + &t("cd"))), "ab\ncXd", "ab[8]¶[9]cXd"),
        // A comment in the text, which was read up to it.
        (p(&(r#"<w:r><w:t>a<!--k-->b</w:t></w:r>"#.to_string() + &pic(8) + &t("cd"))), "abXcd", "abX[8]cd"),
        // What else a paragraph has.
        (p(&(t("ab") + del + link)), "abcXd", "ab(zz)<cXd>"),
        (p(&(t("a") + r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t>3</w:t></w:r></w:fldSimple>"# + &t("b"))), "a3bc", "a{3}bc"),
        (p(&format!("{}<w:r><w:br/></w:r>{}", t("a"), t("b"))), "aX\nb", "aX|b"),
        (p(&t("ab")) + &format!("<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt>", p(&(t("cd") + &pic(8)))), "ab\ncXd", "ab«cXd[8]»"),
        (p(&t("ab")) + &format!("<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt>", p(&(t("cd") + &pic(8)))), "abcd", "abcd[8]"),
    ]
}

#[test]
fn the_pictures_of_a_box_stay_when_its_text_is_changed() {
    for (content, text, expected) in cases() {
        for (form, in_header) in [(Form::Both, false), (Form::Both, true), (Form::Drawing, false), (Form::Vml, false), (Form::Vml, true)] {
            let part = if in_header { HEADER } else { DOCUMENT };
            let bytes = docx(&text_box(&content, form), in_header);
            let (saved, now) = edited(&bytes, |at| FlowCommand::SetShapeText { at, text: text.into() }).unwrap();
            assert_eq!(now, text);
            let copies = if form == Form::Both { 2 } else { 1 };
            assert_eq!(contents(&saved, part), vec![expected; copies], "{form:?}, in the header: {in_header}, {text:?}");
            assert_eq!(text_of(&ibis_formats::read(&saved).unwrap()), text, "{form:?}, in the header: {in_header}");
            let xml = String::from_utf8(Package::open(saved).unwrap().read(part).unwrap()).unwrap();
            assert_eq!(xml.matches("<w:jc ").count(), xml.matches("<w:p>").count().saturating_sub(1), "each paragraph of the box is centred: {xml}");
        }
    }
}

/// Bold for a part of the text: the runs are cut, what is between them stays where it is.
#[test]
fn the_pictures_of_a_box_stay_when_a_part_of_its_text_is_bold() {
    let mixed = [p(&(t("ab") + &pic(8) + &t("cd"))), p(&format!("<w:r><w:rPr><w:caps/></w:rPr><w:t>ab</w:t>{}<w:t>cd</w:t></w:r>", picture(8)))];
    for content in mixed {
        for form in [Form::Both, Form::Vml] {
            let bytes = docx(&text_box(&content, form), false);
            let bold = |at| FlowCommand::SetShapeTextRangeBasicFormat { at, from: 1, to: 3, bold: Some(true), italic: None, size: None, color: None };
            let (saved, _) = edited(&bytes, bold).unwrap();
            assert!(contents(&saved, DOCUMENT).iter().all(|c| c == "ab[8]cd"));
            let runs: Vec<(String, bool)> = the_shape(&ibis_formats::read(&saved).unwrap()).1.text_body().unwrap().paragraphs[0].runs.iter().map(|r| (r.text.clone(), r.style.bold == Some(true))).collect();
            assert_eq!(runs, [("a".to_string(), false), ("b".into(), true), ("c".into(), true), ("d".into(), false)]);
            // A property the model does not have stays with each piece.
            let xml = String::from_utf8(Package::open(saved).unwrap().read(DOCUMENT).unwrap()).unwrap();
            // ("a" and "b", the picture with nothing before it, "c" and "d".)
            assert!(!content.contains("caps") || xml.matches("<w:caps/>").count() >= 4, "{xml}");
            assert_eq!(xml.contains("<w:caps/>"), content.contains("caps"));
        }
    }
}

/// A table in a box: the text of a cell is changed with all else kept; what would join, cut or take away its rows and cells is refused, and the document stays as it was.
#[test]
fn the_table_of_a_box_stays_or_the_change_is_refused() {
    let cell = |content: String| format!("<w:tc><w:tcPr><w:tcW w:w=\"900\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p(&content));
    let row = |a: String, b: String| format!("<w:tr>{}{}</w:tr>", cell(a), cell(b));
    let table = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/><w:gridCol w:w=\"900\"/></w:tblGrid>{}{}</w:tbl>", row(t("a") + &pic(8), t("b")), row(String::new(), t("d")));
    let content = p(&t("top")) + &table + &p(&t("end"));
    for form in [Form::Both, Form::Vml] {
        let bytes = docx(&text_box(&content, form), false);
        assert_eq!(text_of(&ibis_formats::read(&bytes).unwrap()), "top\na  b\n  d\nend");
        for (text, expected) in [
            ("top\nax  b\n  d\nend", "top‹ax[8]›‹b›‹›‹d›¶end"),
            ("top\na  bx\n  d\nend", "top‹a[8]›‹bx›‹›‹d›¶end"),
            ("tip\na  b\n  d\nend", "tip‹a[8]›‹b›‹›‹d›¶end"),
            ("top\na  b\n  d\nend\nmore", "top‹a[8]›‹b›‹›‹d›¶end¶more"),
            ("one\ntop\na  b\n  d\nend", "one¶top‹a[8]›‹b›‹›‹d›¶end"),
        ] {
            let (saved, _) = edited(&bytes, |at| FlowCommand::SetShapeText { at, text: text.into() }).unwrap();
            assert!(contents(&saved, DOCUMENT).iter().all(|c| c == expected), "{text:?}: {:?}", contents(&saved, DOCUMENT));
            assert_eq!(text_of(&ibis_formats::read(&saved).unwrap()), text);
        }
        // Typed inside the space between two cells: the start of the second cell, not after its text.
        let (saved, _) = edited(&bytes, |at| FlowCommand::ReplaceShapeTextRange { at, start: 6, remove: 0, insert: "X".into() }).unwrap();
        assert!(contents(&saved, DOCUMENT).iter().all(|c| c == "top‹a[8]›‹Xb›‹›‹d›¶end"), "{:?}", contents(&saved, DOCUMENT));
        for text in ["", "new", "topa  b\n  d\nend", "top\na  b  d\nend", "top\na  b\n  dend", "top\na b\n  d\nend", "top\na\nx  b\n  d\nend"] {
            assert_eq!(edited(&bytes, |at| FlowCommand::SetShapeText { at, text: text.into() }).unwrap_err(), EditError::TextBoxTable, "{text:?}");
        }
        // As typed in the box: the end of a row, half of the space between two cells.
        for (start, remove, insert) in [(3, 1, ""), (8, 1, ""), (6, 1, ""), (5, 0, "\n")] {
            assert_eq!(edited(&bytes, |at| FlowCommand::ReplaceShapeTextRange { at, start, remove, insert: insert.into() }).unwrap_err(), EditError::TextBoxTable, "{start} {remove} {insert:?}");
        }
    }
}

/// Should the text of the file not be the model's (made so here: no file is known to be), a box with a picture is not written from the text alone, which would lose the picture: the save
/// stops, naming the box, and the change undone it goes on. A box of text alone is written.
#[test]
fn a_box_whose_text_is_not_the_models_is_not_emptied() {
    for (content, stops) in [(p(&(t("The words of the box begin so") + &pic(8))), true), (p(&t("The words of the box begin so")), false)] {
        for form in [Form::Both, Form::Drawing, Form::Vml] {
            let bytes = docx(&text_box(&content, form), false);
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            // The model as if it had been read with another text, both what the file is compared with and what is edited.
            let mut shifted = Document::new(opened.presentation.clone());
            let at = the_shape(shifted.presentation()).0;
            shifted.execute(vec![Command::Flow(FlowCommand::ReplaceShapeTextRange { at, start: 0, remove: 0, insert: "Not ".into() })]).unwrap();
            let read = shifted.presentation().clone();
            let source = std::sync::Arc::new(opened.source).rebased(&read);
            let mut document = Document::new(read);
            document.execute(vec![Command::Flow(FlowCommand::SetShapeText { at, text: "new".into() })]).unwrap();
            let saved = source.save(document.presentation(), SaveOptions::default());
            if stops {
                let message = saved.unwrap_err().to_string();
                assert!(message.contains("「Not The words of the…」") && message.contains("元に戻すと"), "{form:?}: {message}");
                document.undo();
                assert!(source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "{form:?}: undone, it is saved as it was");
            } else {
                assert_eq!(text_of(&ibis_formats::read(&saved.unwrap()).unwrap()), "new", "{form:?}");
            }
        }
    }
}

/// A chart, in the line of text or floating, is saved in its new size; turned or turned over it could not be saved, which is refused.
#[test]
fn a_chart_is_sized_and_not_turned() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-chart.docx");
    let inline = std::fs::read(file).unwrap();
    let floating = with_part(&inline, |xml| {
        let start = xml.find("<wp:inline").unwrap();
        let end = start + xml[start..].find('>').unwrap() + 1;
        let anchor = r#"<wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>300000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>200000</wp:posOffset></wp:positionV>"#;
        format!("{}{anchor}{}", &xml[..start], &xml[end..]).replacen("<wp:docPr ", r#"<wp:wrapSquare wrapText="bothSides"/><wp:docPr "#, 1).replacen("</wp:inline>", "</wp:anchor>", 1)
    });
    for bytes in [inline, floating] {
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        let (at, chart) = the_shape(document.presentation());
        assert!(matches!(chart.kind, ShapeKind::Chart(_)));
        for command in [
            FlowCommand::SetShapeRotation { at, rotation: 1_800_000 },
            FlowCommand::SetPictureLook { at, look: PictureLook { rotation: 5_400_000, ..Default::default() } },
            FlowCommand::SetPictureLook { at, look: PictureLook { flip_h: true, ..Default::default() } },
        ] {
            assert_eq!(document.execute(vec![Command::Flow(command)]).unwrap_err(), EditError::NotApplicable(chart.id));
            assert!(*document.presentation() == opened.presentation);
        }
        document.execute(vec![Command::Flow(FlowCommand::SetShapeRotation { at, rotation: 21_600_000 })]).unwrap();
        let (saved, _) = edited(&bytes, |at| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(3_000_000, 1_500_000)), offset: None }).unwrap();
        let read = the_shape(&ibis_formats::read(&saved).unwrap()).1;
        assert_eq!((read.frame.width, read.frame.height), (3_000_000, 1_500_000));
        assert_eq!(read.floating.map(|f| (f.offset_x, f.offset_y)), chart.floating.map(|f| (f.offset_x, f.offset_y)));
    }
}

/// The file with its `word/document.xml` changed.
fn with_part(bytes: &[u8], change: impl FnOnce(&str) -> String) -> Vec<u8> {
    let package = Package::open(bytes.to_vec()).unwrap();
    let mut change = Some(change);
    let mut zip = Writer::new();
    for name in package.names() {
        let data = package.read(name).unwrap();
        let data = if name == DOCUMENT { change.take().unwrap()(std::str::from_utf8(&data).unwrap()).into_bytes() } else { data };
        zip.add(name, EntryMeta::new(), &data).unwrap();
    }
    zip.finish().unwrap()
}

/// The alignment of a paragraph of a box changed (K0455): it was not written, so the change was gone when the file was opened again.
#[test]
fn the_alignment_of_the_paragraphs_of_a_box_is_written() {
    use ibis_doc_model::TextAlign;
    let content = format!("<w:p>{}</w:p>{}<w:p>{}</w:p>", t("one"), p(&t("two")), t("three"));
    for form in [Form::Both, Form::Drawing, Form::Vml] {
        let bytes = docx(&text_box(&content, form), false);
        let (saved, _) = edited_body(&bytes, |b| {
            b.paragraphs[0].align = Some(TextAlign::Right);
            b.paragraphs[1].align = Some(TextAlign::Left);
        });
        let aligns = |bytes: &[u8]| {
            let read = ibis_formats::read(bytes).unwrap();
            the_shape(&read).1.text_body().unwrap().paragraphs.iter().map(|p| p.align.unwrap_or_default()).collect::<Vec<_>>()
        };
        assert_eq!(aligns(&bytes), [TextAlign::Left, TextAlign::Center, TextAlign::Left], "{form:?}: before");
        assert_eq!(aligns(&saved), [TextAlign::Right, TextAlign::Left, TextAlign::Left], "{form:?}");
        // In each copy of the text, and only where it is another.
        let xml = String::from_utf8(Package::open(saved).unwrap().read(DOCUMENT).unwrap().to_vec()).unwrap();
        for copy in xml.split("<w:txbxContent>").skip(1).map(|x| x.split("</w:txbxContent>").next().unwrap()) {
            assert_eq!((copy.matches("<w:jc ").count(), copy.matches(r#"<w:jc w:val="right"/>"#).count(), copy.matches(r#"<w:jc w:val="left"/>"#).count()), (2, 1, 1), "{form:?}: {copy}");
        }
        // A paragraph split in two, the second one centred.
        let (saved, _) = edited_body(&bytes, |b| {
            b.splice(1, 0, "\n");
            b.paragraphs[1].align = Some(TextAlign::Center);
        });
        assert_eq!(aligns(&saved), [TextAlign::Left, TextAlign::Center, TextAlign::Center, TextAlign::Left], "{form:?}: split");
    }
}

/// `edited`, the text of the box changed by `f`.
fn edited_body(bytes: &[u8], f: impl Fn(&mut ibis_doc_model::TextBody)) -> (Vec<u8>, String) {
    let read = ibis_formats::read(bytes).unwrap();
    edited(bytes, |at| ibis_doc_model::flow_command::mutate_shape_text_body(flow(&read), at, |body| f(body)).expect("a change")).unwrap()
}

/// Text typed for the first time in a shape that had none, and its alignment (K0455): in a shape of a file with no place for text (`wps:txbx`, or an old one's empty `v:textbox`), in one put in by us,
/// saved before and after, and in one with its text and its alignment in one save.
#[test]
fn the_alignment_of_the_first_text_of_a_shape_is_written() {
    use ibis_doc_model::{ParagraphFormat, TextAlign};
    let lines = |bytes: &[u8]| {
        let read = ibis_formats::read(bytes).unwrap();
        let shape = the_shape(&read).1;
        let body = shape.text_body().expect("the text");
        body.paragraphs.iter().map(|p| (p.text(), p.align.unwrap_or(body.style.align))).collect::<Vec<_>>()
    };
    // Typed (two paragraphs), then the first of them, or each, aligned.
    let typed = |bytes: &[u8], at: FlowPos, both: bool, align: TextAlign, insert: Option<&FlowCommand>| {
        let opened = ibis_formats::open(bytes.to_vec()).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        if let Some(insert) = insert {
            document.execute(vec![Command::Flow(insert.clone())]).unwrap();
        }
        document.execute(vec![Command::Flow(FlowCommand::SetShapeText { at, text: "one\ntwo".into() })]).unwrap();
        let change = ibis_doc_model::flow_command::mutate_shape_text_body(flow(document.presentation()), at, |body| {
            body.format_paragraphs(0, if both { 7 } else { 1 }, &ParagraphFormat { align: Some(align), ..Default::default() });
        });
        document.execute(vec![Command::Flow(change.expect("the shape's text"))]).unwrap();
        let body = the_shape(document.presentation()).1.text_body().unwrap().clone();
        let expected = body.paragraphs.iter().map(|p| (p.text(), p.align.unwrap_or(body.style.align))).collect::<Vec<_>>();
        assert_eq!(expected[0], ("one".to_string(), align), "setup");
        (opened.source.save(document.presentation(), SaveOptions::default()).unwrap(), expected)
    };
    let cut = |xml: String, from: &str, to: &str, with: &str| {
        let (a, b) = (xml.find(from).unwrap(), xml.find(to).unwrap() + to.len());
        format!("{}{with}{}", &xml[..a], &xml[b..])
    };
    let drawing = cut(text_box("<w:p/>", Form::Drawing), "<wps:txbx>", "</wps:txbx>", "");
    let vml = cut(text_box("<w:p/>", Form::Vml), "<w:txbxContent>", "</w:txbxContent>", "");
    let blank = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    let para = flow(&blank.presentation).body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
    let new_at = FlowPos::new(para, 0);
    let insert = FlowCommand::InsertShape { at: new_at, size: EmuSize::new(1_270_000, 635_000), geometry: ibis_formats::preset_geometry("ellipse").unwrap(), fill: None, line: None };
    let blank_bytes = ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap();
    let mut with_shape = Document::new(blank.presentation.clone());
    with_shape.execute(vec![Command::Flow(insert.clone())]).unwrap();
    let ours = blank.source.save(with_shape.presentation(), SaveOptions::default()).unwrap();
    for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right, TextAlign::Justify, TextAlign::Distributed] {
        for both in [false, true] {
            for (name, bytes, insert) in [("wps", docx(&drawing, false), None), ("vml", docx(&vml, false), None), ("ours", ours.clone(), None), ("in one save", blank_bytes.clone(), Some(&insert))] {
                let at = if insert.is_some() { new_at } else { the_shape(&ibis_formats::read(&bytes).unwrap()).0 };
                let (saved, expected) = typed(&bytes, at, both, align, insert);
                assert_eq!(lines(&saved), expected, "{name}, {align:?}, both: {both}");
            }
        }
    }
}
