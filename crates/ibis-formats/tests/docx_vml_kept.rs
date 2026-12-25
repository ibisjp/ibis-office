// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The old drawings of a document (`w:pict`, VML): a group was saved once for each of its shapes when anything of its paragraph changed, and a fill, a line or a size given to a
//! shape was not saved at all, without a word. What changed is written in the shape's own element; what VML does not say makes it a drawing of today's kind.

use ibis_doc_model::{Block, Color, Command, Document, EmuSize, FlowCommand, FlowPos, FlowRunKind, PictureWrapType, Presentation, Rgb, Shape, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;
use ibis_ooxml::zip::{EntryMeta, Writer};

const DOCUMENT: &str = "word/document.xml";
const GREEN: Option<Option<Color>> = Some(Some(Color::opaque(Rgb(0x00FF00))));

fn group() -> String {
    r##"<w:pict><v:group id="g" style="position:absolute;margin-left:20pt;margin-top:10pt;width:180pt;height:90pt;z-index:1" coordsize="1800,900"><v:rect id="r" style="position:absolute;left:0;top:0;width:400;height:400" fillcolor="red"/><v:group style="position:absolute;left:900;top:0;width:900;height:900" coordsize="90,90"><v:oval id="s" style="position:absolute;left:45;top:0;width:40;height:40" fillcolor="red" strokecolor="blue" strokeweight="2pt"><v:textbox><w:txbxContent><w:p><w:r><w:t>old</w:t></w:r></w:p></w:txbxContent></v:textbox></v:oval></v:group><o:unread/></v:group></w:pict>"##.into()
}

fn single(place: &str) -> String {
    format!(r#"<w:pict><v:rect id="r" style="{place}width:40pt;height:40pt;mso-unread:7" fillcolor="red"><v:fill opacity="32768f"/><v:unread/></v:rect></w:pict>"#)
}

/// "ab", the drawing and "cd" in a paragraph, and a paragraph.
fn docx(pict: &str) -> Vec<u8> {
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office"><w:body><w:p><w:r><w:t>ab</w:t></w:r><w:r>{pict}</w:r><w:r><w:t>cd</w:t></w:r></w:p><w:p><w:r><w:t>other</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut zip = Writer::new();
    for (name, data) in [("[Content_Types].xml", types.to_string()), ("_rels/.rels", rels.to_string()), (DOCUMENT, document)] {
        zip.add(name, EntryMeta::new(), data.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

fn shapes(p: &Presentation) -> Vec<(FlowPos, Shape)> {
    let Some(Block::Paragraph(q)) = p.flow.as_deref().unwrap().body.first() else { panic!("a paragraph") };
    let mut offset = 0;
    let mut found = Vec::new();
    for run in &q.runs {
        if let FlowRunKind::Shape(s) = &run.kind {
            found.push((FlowPos { para: q.id, offset }, (**s).clone()));
        }
        offset += run.len();
    }
    found
}

fn xml(bytes: &[u8]) -> String {
    let xml = String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(DOCUMENT).unwrap()).unwrap();
    ibis_ooxml::XmlDocument::parse(xml.as_bytes()).expect("the part is read");
    xml
}

/// `bytes` with `commands` done: the document edited and the file saved. Undone, the save is `bytes`; read again, the shapes are the edited ones.
fn edited(bytes: &[u8], commands: Vec<FlowCommand>) -> Result<Vec<u8>, ibis_formats::Error> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let what = format!("{commands:?}");
    document.execute(commands.into_iter().map(Command::Flow).collect()).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default());
    if let Ok(saved) = &saved {
        let again = ibis_formats::open(saved.clone()).unwrap();
        let (edited, read) = (shapes(document.presentation()), shapes(&again.presentation));
        assert_eq!(edited.len(), read.len(), "no shape more, none less: {what}");
        for ((_, edited), (_, read)) in edited.iter().zip(&read) {
            // A group's unit is rounded to.
            let place = |s: &Shape| {
                let (x, y) = s.floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
                [x, y, s.frame.width, s.frame.height]
            };
            assert!(place(edited).iter().zip(place(read)).all(|(a, b)| (a - b).abs() <= 12_700), "{what}: {:?} {:?}", place(edited), place(read));
            let look = |s: &Shape| (s.rotation, s.flip_h, s.floating.as_ref().map(|f| (f.wrap.clone(), f.behind_doc, f.align_h.clone())));
            assert_eq!(look(edited), look(read), "{what}");
            let (ShapeKind::Auto(a), ShapeKind::Auto(b)) = (&edited.kind, &read.kind) else { panic!("drawn shapes") };
            assert_eq!((&a.fill, &a.stroke), (&b.fill, &b.stroke), "{what}");
        }
    }
    while document.can_undo() {
        document.undo();
    }
    assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "undone, the file is the one opened");
    saved
}

#[test]
fn a_text_by_an_old_group_leaves_it_alone() {
    let pict = group();
    let bytes = docx(&pict);
    let all = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation);
    assert_eq!(all.len(), 2);
    let para = all[0].0.para;
    for offset in 0..=6 {
        let saved = xml(&edited(&bytes, vec![FlowCommand::InsertText { at: FlowPos { para, offset }, text: "Z".into(), format: None }]).unwrap());
        assert_eq!((saved.matches("<w:pict").count(), saved.contains(&pict)), (1, true), "typed at {offset}");
    }
    let bold = FlowCommand::SetRunFormat { from: FlowPos { para, offset: 0 }, to: FlowPos { para, offset: 6 }, change: ibis_doc_model::RunChange::Bold(true) };
    assert!(xml(&edited(&bytes, vec![bold]).unwrap()).contains(&pict));
}

#[test]
fn a_shape_of_an_old_group_is_changed_in_its_element() {
    let bytes = docx(&group());
    let all = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation);
    for (i, (at, shape)) in all.iter().enumerate() {
        let at = *at;
        let f = shape.floating.as_ref().unwrap();
        for command in [
            FlowCommand::SetShapeStyle { at, fill: GREEN, line: None },
            FlowCommand::SetShapeStyle { at, fill: Some(None), line: None },
            FlowCommand::SetShapeRotation { at, rotation: 5_400_000 },
            FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(127_000 * 6, 127_000 * 2)), offset: None },
            FlowCommand::SetShapeGeometry { at, size: None, offset: Some((f.offset_x + 254_000, f.offset_y + 127_000)) },
        ] {
            let saved = xml(&edited(&bytes, vec![command.clone()]).unwrap_or_else(|e| panic!("{command:?} {e:?}")));
            assert_eq!((saved.matches("<w:pict").count(), saved.matches("<v:group").count(), saved.matches("<o:unread/>").count()), (1, 2, 1), "{command:?}");
            if matches!(command, FlowCommand::SetShapeStyle { fill: Some(Some(_)), .. }) {
                assert_eq!((saved.matches("fillcolor=\"#00ff00\"").count(), saved.matches("fillcolor=\"red\"").count()), (1, 1));
                assert_eq!(saved.find("#00ff00").unwrap() < saved.find("fillcolor=\"red\"").unwrap(), i == 0, "the shape meant");
            }
        }
    }
    let typed = xml(&edited(&bytes, vec![FlowCommand::SetShapeText { at: all[1].0, text: "new".into() }]).unwrap());
    assert!(typed.contains(">new<") && !typed.contains(">old<"));
    // One deleted; the group in the group goes with its last.
    let delete = |i: usize| FlowCommand::Delete { from: all[i].0, to: FlowPos { offset: all[i].0.offset + 1, ..all[i].0 } };
    let left = |i: usize| {
        let saved = xml(&edited(&bytes, vec![delete(i)]).unwrap());
        ["<v:rect", "<v:oval", "<v:group"].map(|tag| saved.matches(tag).count())
    };
    assert_eq!((left(0), left(1)), ([0, 1, 2], [1, 0, 1]));
}

#[test]
fn an_old_shape_alone_is_changed() {
    for place in ["", "position:absolute;margin-left:12pt;margin-top:3pt;z-index:4;", "position:absolute;margin-left:0;margin-top:0;mso-position-horizontal:center;"] {
        let bytes = docx(&single(place));
        let (at, shape) = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation).remove(0);
        let mut commands = vec![
            FlowCommand::SetShapeStyle { at, fill: GREEN, line: None },
            FlowCommand::SetShapeStyle { at, fill: None, line: Some(None) },
            FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(1_270_000, 635_000)), offset: None },
            FlowCommand::SetShapeRotation { at, rotation: 2_700_000 },
        ];
        if let Some(f) = &shape.floating {
            commands.push(FlowCommand::SetShapeGeometry { at, size: None, offset: Some((f.offset_x + 254_000, f.offset_y + 127_000)) });
            commands.extend([PictureWrapType::Square, PictureWrapType::BehindText, PictureWrapType::TopAndBottom].map(|wrap| FlowCommand::SetPictureWrap { at, wrap }));
        }
        for command in commands {
            let saved = xml(&edited(&bytes, vec![command.clone()]).unwrap_or_else(|e| panic!("{place} {command:?} {e:?}")));
            assert_eq!((saved.matches("<w:pict").count(), saved.matches("mso-unread:7").count(), saved.matches("<v:unread/>").count()), (1, 1, 1), "{place} {command:?}");
        }
    }
}

/// What VML does not say here makes the shape a drawing of today's kind, with all it holds; the others of its group stay as they are. Nothing is refused.
#[test]
fn a_change_vml_does_not_say_makes_a_drawing_of_the_shape() {
    use ibis_doc_model::{Alpha, Fill, GradientStop, Shadow};
    let colour = |rgb: u32| Color::opaque(Rgb(rgb));
    let gradient = Fill::Linear { angle: 0, scaled: false, stops: vec![GradientStop { position: 0, color: colour(0xFF0000) }, GradientStop { position: 100_000, color: colour(0x0000FF) }] };
    let effects = |at, fill: Option<Fill>, shadow| FlowCommand::SetShapeEffects { at, fill, shadow, glow: None, soft_edge: None, reflection: None };
    let shadow = Shadow::simple(Color { alpha: Alpha::from_ooxml(50_000), ..colour(0) }, 0, 25_400, 0);
    let boxed = |inner: &str| single("").replace("<v:unread/>", &format!("<v:textbox><w:txbxContent>{inner}</w:txbxContent></v:textbox>"));
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"500\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>old</w:t></w:r></w:p>";
    for (pict, i) in [(group(), 0), (group(), 1), (single(""), 0), (boxed(table), 0)] {
        let bytes = docx(&pict);
        let all = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation);
        let at = all[i].0;
        for command in [effects(at, Some(gradient.clone()), None), effects(at, None, Some(Some(shadow.clone())))] {
            let saved = xml(&edited(&bytes, vec![command]).expect("saved"));
            assert_eq!((saved.matches("<wps:wsp>").count(), saved.matches("<w:pict").count()), (1, all.len() - 1));
            if all.len() == 2 {
                assert_eq!((saved.matches("<v:rect").count(), saved.matches("<v:oval").count()), (i, 1 - i));
            }
            if pict.contains(">cell<") {
                assert!(saved.contains(table), "the table in the box");
            }
        }
    }
    // One that is not read (it has no way to be drawn) beside two that are, a table in the box of the second: which is which is known.
    let unread = r#"<v:shape id="odd" style="width:10pt;height:10pt" path="m@1,@2e"/>"#;
    let two = boxed(table).replace("<w:pict>", &format!("<w:pict>{unread}{}", single("").replace("<w:pict>", "").replace("</w:pict>", "")));
    let bytes = docx(&two);
    let all = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation);
    assert_eq!(all.len(), 2);
    for (i, picts) in [(vec![1], 1), (vec![0, 1], 1)] {
        let saved = xml(&edited(&bytes, i.iter().map(|&i| effects(all[i].0, None, Some(Some(shadow.clone())))).collect()).expect("saved"));
        assert_eq!((saved.matches("<wps:wsp>").count(), saved.matches("<w:pict").count(), saved.matches(unread).count(), saved.matches(table).count()), (i.len(), picts, 1, 1));
    }
}

/// The marks of deleted text in a box are the box's paragraphs': the paragraph the box is in, written again, left them out and Word did not open the file.
#[test]
fn the_deleted_text_in_a_box_is_left_marked() {
    let del = |id: u32, inner: &str| format!(r#"<w:del w:id="{id}" w:author="A" w:date="2026-01-01T00:00:00Z">{inner}</w:del>"#);
    let text = del(7, "<w:r><w:delText>gone</w:delText></w:r>");
    let old = format!(r#"<w:pict><v:rect id="r" style="position:absolute;margin-left:20pt;margin-top:10pt;width:90pt;height:40pt;z-index:1" fillcolor="red"><v:textbox><w:txbxContent><w:p>{text}</w:p></w:txbxContent></v:textbox></v:rect></w:pict>"#);
    let new = format!(
        r#"<w:drawing xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wp:inline><wp:extent cx="1270000" cy="635000"/><wp:docPr id="1" name="b"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p>{text}</w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    );
    for drawing in [old, new] {
        // The box in a deleted run, and beside one.
        for run in [format!("</w:r>{}<w:r>", del(5, &format!("<w:r>{drawing}</w:r>"))), format!("{drawing}</w:r>{}<w:r>", del(5, "<w:r><w:delText>out</w:delText></w:r>"))] {
            let bytes = docx(&run);
            let at = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation)[0].0;
            for command in [FlowCommand::SetShapeStyle { at, fill: GREEN, line: None }, FlowCommand::InsertText { at: FlowPos { offset: 1, ..at }, text: "Z".into(), format: None }] {
                let saved = xml(&edited(&bytes, vec![command.clone()]).unwrap());
                assert_eq!((saved.matches("<w:del ").count(), saved.matches("</w:del>").count()), (2, 2), "{command:?} {saved}");
                assert!(saved.contains(&text), "{command:?} {saved}");
            }
        }
    }
}

/// A fill and a line whose colours the shape's `v:fill` and `v:stroke` say.
#[test]
fn the_colours_of_the_fill_and_the_line_are_read_and_changed() {
    let place = "position:absolute;margin-left:20pt;margin-top:10pt;";
    let bytes = docx(&single(place).replace(r#" fillcolor="red"><v:fill opacity="32768f"/>"#, r##"><v:fill color="#434242"/><v:stroke color="#112233" weight="2pt"/>"##));
    let (at, shape) = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation).remove(0);
    let ShapeKind::Auto(auto) = &shape.kind else { panic!("a drawn shape") };
    assert_eq!(auto.fill, ibis_doc_model::Fill::Solid(Color::opaque(Rgb(0x434242))));
    let stroke = auto.stroke.clone().unwrap();
    assert_eq!((stroke.color.rgb, stroke.width), (Rgb(0x112233), 25_400));
    edited(&bytes, vec![FlowCommand::SetShapeStyle { at, fill: GREEN, line: Some(Some((Color::opaque(Rgb(0x0000FF)), 12_700))) }]).unwrap();
}

/// Text typed in an old shape that has none was not saved, without a word (K0392), where it has a `v:textbox` with nothing in it.
#[test]
fn a_text_typed_in_an_old_shape_without_one_is_saved() {
    let style = "position:absolute;margin-left:12pt;margin-top:3pt;width:80pt;height:40pt";
    let alone = |inside: &str| format!(r#"<w:pict><v:rect id="r" style="{style}">{inside}</v:rect></w:pict>"#);
    let grouped = format!(
        r#"<w:pict><v:group id="g" style="{style}" coordsize="1000,1000"><v:rect id="a" style="position:absolute;left:0;top:0;width:500;height:500"/><v:oval id="b" style="position:absolute;left:500;top:0;width:500;height:500"><v:textbox/></v:oval></v:group></w:pict>"#
    );
    // (the drawing, the shape typed in, whether the old drawing is what has it)
    for (pict, nth, old) in [(alone(r#"<v:textbox inset="1pt,2pt,3pt,4pt"/>"#), 0, true), (alone("<v:textbox> </v:textbox>"), 0, true), (alone("<v:textbox><w:txbxContent><w:p/></w:txbxContent></v:textbox>"), 0, true), (grouped, 1, true), (alone(""), 0, false)] {
        let bytes = docx(&pict);
        let at = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation)[nth].0;
        for text in ["new", "new\nlines"] {
            let saved = edited(&bytes, vec![FlowCommand::SetShapeText { at, text: text.into() }]).unwrap();
            let read = shapes(&ibis_formats::open(saved.clone()).unwrap().presentation);
            assert_eq!(read.iter().filter_map(|(_, s)| s.text_body()).filter(|b| b.text() == text).count(), 1, "{pict}");
            let saved = xml(&saved);
            assert_eq!((saved.matches("<w:pict").count(), saved.contains("<w:drawing")), (usize::from(old), !old), "{pict}");
            assert_eq!(saved.contains(r#"inset="1pt,2pt,3pt,4pt""#), pict.contains("inset"), "the margins stay");
        }
    }
}

/// K0409: a text typed in a shape the file has with none was white on every shape: not seen on the white fill of an old rectangle, in Word as here. It has the colour the shape's style gives its
/// text (`wps:style/a:fontRef`), and Word's automatic one, no colour in the model and none in the file, where the shape has no style (VML has none): Windows Word wrote none in 16 such shapes.
#[test]
fn a_text_typed_in_a_shape_without_one_has_the_colour_of_the_shapes_style() {
    let style = "position:absolute;margin-left:12pt;margin-top:3pt;width:80pt;height:40pt";
    let old = format!(r#"<w:pict><v:rect id="r" style="{style}" fillcolor="white"/></w:pict>"#);
    let grouped = format!(r#"<w:pict><v:group id="g" style="{style}" coordsize="1000,1000"><v:rect id="a" style="position:absolute;left:0;top:0;width:500;height:500" fillcolor="white"/></v:group></w:pict>"#);
    let drawing = |style: &str| {
        format!(
            r#"<w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="1016000" cy="508000"/><wp:docPr id="7" name="r"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1016000" cy="508000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></wps:spPr>{style}<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>"#
        )
    };
    let own = |rgb: &str| drawing(&format!(r#"<wps:style><a:lnRef idx="0"/><a:fillRef idx="0"/><a:effectRef idx="0"/><a:fontRef idx="minor"><a:srgbClr val="{rgb}"/></a:fontRef></wps:style>"#));
    for (pict, colour) in [(old, None), (grouped, None), (drawing(""), None), (own("FFFFFF"), Some(Rgb::WHITE)), (own("123456"), Some(Rgb(0x123456))), (own("000000"), Some(Rgb::BLACK))] {
        let bytes = docx(&pict);
        let at = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation)[0].0;
        for command in [FlowCommand::SetShapeText { at, text: "new".into() }, FlowCommand::ReplaceShapeTextRange { at, start: 0, remove: 0, insert: "new".into() }] {
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let mut document = Document::new(opened.presentation.clone());
            document.execute(vec![Command::Flow(command)]).unwrap();
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            assert_eq!(xml(&saved).contains("<w:color"), colour.is_some(), "a colour in the file: {pict}");
            for (what, shown) in [("shown", document.presentation().clone()), ("saved", ibis_formats::open(saved).unwrap().presentation)] {
                let all = shapes(&shown);
                let body = all.iter().filter_map(|(_, s)| s.text_body()).find(|b| b.text() == "new").unwrap_or_else(|| panic!("{what}: {pict}"));
                let run = &body.paragraphs[0].runs[0].style;
                assert_eq!((run.color, body.color_is_automatic(run)), (colour, colour.is_none()), "{what}: {pict}");
            }
        }
    }
}

/// K0411: the change that takes away (or puts in) a shape is the shape's: the text in it, laid out as the body's blocks, has none; a change of the text itself is kept.
#[test]
fn the_text_of_a_deleted_shape_is_not_deleted_itself() {
    let rect = |inside: &str| format!(r#"</w:r><w:del w:id="1" w:author="A" w:date="2026-12-24T00:00:00Z"><w:r><w:pict><v:rect id="r" style="position:absolute;width:80pt;height:40pt"><v:textbox><w:txbxContent><w:p>{inside}</w:p></w:txbxContent></v:textbox></v:rect></w:pict></w:r></w:del><w:r>"#);
    for (inside, changed) in [("<w:r><w:t>in</w:t></w:r>", false), (r#"<w:ins w:id="2" w:author="B" w:date="2026-12-24T00:00:00Z"><w:r><w:t>in</w:t></w:r></w:ins>"#, true)] {
        let opened = ibis_formats::open(docx(&rect(inside))).unwrap();
        let Some(Block::Paragraph(q)) = opened.presentation.flow.as_deref().unwrap().body.first() else { panic!("a paragraph") };
        let run = q.runs.iter().find(|r| matches!(r.kind, FlowRunKind::Shape(_))).expect("the shape");
        assert!(run.revision.as_ref().is_some_and(|r| r.kind.is_delete()), "the shape is deleted");
        let inner: Vec<bool> = q.text_box_blocks().flatten().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).flat_map(|p| &p.runs).map(|r| r.revision.is_some()).collect();
        assert_eq!(inner, [changed], "{inside}");
    }
}
