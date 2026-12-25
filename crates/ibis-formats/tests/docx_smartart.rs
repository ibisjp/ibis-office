// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #208: a document's SmartArt (図表) is read from the drawing Word keeps of it (`word/diagrams/drawing*.xml`), as a presentation's is: a frame and the shapes over it.

use ibis_doc_model::{Block, FlowRunKind, GroupMember, Placeholder, Shape, ShapeKind};

fn base() -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-report.docx")).unwrap()
}

fn shapes_of(doc: &ibis_doc_model::FlowDocument) -> Vec<Shape> {
    doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).flat_map(|p| p.runs.iter()).filter_map(|r| if let FlowRunKind::Shape(s) = &r.kind { Some((**s).clone()) } else { None }).collect()
}

#[test]
fn a_smartart_graphic_is_a_frame_with_the_shapes_of_its_drawing() {
    if !fixtures_present() { return; }
    let opened = ibis_formats::open(ibis_formats::test_files::docx_with_smartart(&base())).unwrap();
    let doc = opened.presentation.flow.clone().expect("a document");
    let shapes = shapes_of(&doc);
    let frame = shapes.iter().find(|s| matches!(s.kind, ShapeKind::Placeholder(Placeholder::Diagram))).expect("the graphic's frame");
    assert_eq!((frame.frame.width, frame.frame.height), (4_320_000, 2_160_000));
    assert!(frame.floating.is_none(), "an inline graphic");
    let group = doc.shape_groups.iter().find(|g| g.children.first() == Some(&GroupMember::Shape(frame.id))).expect("the frame and its shapes are a group");
    let members = ibis_formats::docx_convert::shapes_needing_pictures(&doc);
    assert_eq!(members.len(), 1, "the frame is the one shape that is drawn as a picture");
    let texts: Vec<String> = group
        .children
        .iter()
        .skip(1)
        .map(|m| {
            let GroupMember::Shape(id) = m else { panic!("a shape") };
            let shape = shapes.iter().find(|s| s.id == *id).expect("the shape is in the body");
            let at = shape.floating.as_ref().expect("floating over the frame");
            assert_eq!((at.offset_x, at.offset_y), (shape.frame.x, shape.frame.y));
            assert!(shape.frame.x >= frame.frame.x && shape.frame.right() <= frame.frame.right() && shape.frame.bottom() <= frame.frame.bottom(), "{:?} inside {:?}", shape.frame, frame.frame);
            shape.text_body().expect("a text").text()
        })
        .collect();
    assert_eq!(texts, vec!["計画", "設計", "実装"]);
}

#[test]
fn a_document_without_a_drawing_part_reads_as_before() {
    if !fixtures_present() { return; }
    let opened = ibis_formats::open(base()).unwrap();
    let doc = opened.presentation.flow.clone().unwrap();
    assert!(shapes_of(&doc).iter().all(|s| !matches!(s.kind, ShapeKind::Placeholder(Placeholder::Diagram))));
}

#[test]
fn the_pages_picture_of_a_smartart_graphic_has_its_texts_as_alt_and_is_made_from_its_shapes() {
    if !fixtures_present() { return; }
    let opened = ibis_formats::open(ibis_formats::test_files::docx_with_smartart(&base())).unwrap();
    let doc = opened.presentation.flow.clone().unwrap();
    let html = ibis_formats::docx_convert::export_html_with(&doc, &|shape, members| {
        assert!(matches!(shape.kind, ShapeKind::Placeholder(Placeholder::Diagram)));
        assert_eq!(members.len(), 3, "the shapes of the drawing are given to the picture");
        Some(vec![0x89, b'P', b'N', b'G'])
    });
    assert!(html.contains("<img alt=\"計画, 設計, 実装\" src=\"data:image/png;base64,iVBORw==\">"), "{}", &html[html.len().saturating_sub(600)..]);
    assert!(!html.contains(">計画<"), "the page does not write the shapes' texts again");
}

#[test]
fn a_chart_picture_has_the_charts_title_as_alt() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{EmuRect, ShapeId};
    let opened = ibis_formats::open(base()).unwrap();
    let mut doc = opened.presentation.flow.clone().unwrap();
    let doc = std::sync::Arc::make_mut(&mut doc);
    let mut chart = ibis_doc_model::Chart::empty();
    chart.title = Some(ibis_doc_model::chart::ChartTitle { text: "売上の推移".into(), style: Default::default(), at: None });
    let shape = Shape::new(ShapeId(9002), EmuRect::new(0, 0, 3_000_000, 2_000_000), ShapeKind::Chart(Box::new(chart)));
    let Some(Block::Paragraph(p)) = doc.body.iter_mut().find(|b| matches!(b, Block::Paragraph(p) if !p.runs.is_empty())) else { panic!("a paragraph") };
    let mut run = p.runs[0].clone();
    run.kind = FlowRunKind::Shape(Box::new(shape));
    p.runs.insert(0, run);
    let html = ibis_formats::docx_convert::export_html_with(doc, &|_, _| Some(vec![0x89, b'P', b'N', b'G']));
    assert!(html.contains("<img alt=\"売上の推移\" src="), "{}", &html[..html.len().min(1200)]);
}

/// Writes `test/editing/docx-smartart.docx` (the file the app's tests open): `cargo test --release -p ibis-formats --test docx_smartart -- --ignored`.
#[test]
#[ignore = "writes test/editing/docx-smartart.docx"]
fn write_the_sample_file() {
    if !fixtures_present() { return; }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-smartart.docx");
    std::fs::write(path, ibis_formats::test_files::docx_with_smartart(&base())).unwrap();
}

/// Editing another paragraph and saving keeps the SmartArt as it was in the file (its `dgm:relIds` and its parts), writes no shape for the drawing's shapes, and reads back as the same group.
#[test]
fn saving_after_an_edit_keeps_the_smartart_and_writes_no_shapes_for_it() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{Command, Document, FlowCommand, FlowPos};
    let data = ibis_formats::test_files::docx_with_smartart(&base());
    let opened = ibis_formats::open(data.clone()).unwrap();
    let before = opened.presentation.flow.clone().unwrap();
    let p = before.body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Text(_))).then_some(p) } else { None }).expect("a text paragraph");
    let mut document = Document::new(opened.presentation.clone());
    document.execute(vec![Command::Flow(FlowCommand::InsertText { at: FlowPos::new(p.id, 1), text: "追加".into(), format: None })]).unwrap();
    let saved = opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    let package = ibis_ooxml::Package::open(saved.clone()).unwrap();
    assert!(package.contains("word/diagrams/data1.xml") && package.contains("word/diagrams/drawing1.xml"), "the diagram parts are kept");
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    assert!(xml.contains("drawingml/2006/diagram\"") && xml.contains("dgm:relIds"), "the graphic frame is kept");
    let original = String::from_utf8(ibis_ooxml::Package::open(data).unwrap().read("word/document.xml").unwrap()).unwrap();
    for tag in ["<wp:anchor", "<wp:inline", "<wps:wsp", "<w:drawing"] {
        assert_eq!(xml.matches(tag).count(), original.matches(tag).count(), "{tag}: no drawing is added (the drawing's shapes are not written) or lost");
    }
    assert!(!xml.contains("計画"), "their texts are not written");
    let again = ibis_formats::open(saved).unwrap().presentation.flow.clone().unwrap();
    assert_eq!(again.shape_groups.len(), before.shape_groups.len());
    assert_eq!(again.shape_groups[0].children.len(), 4, "the frame and its three shapes");
}

/// Typing in the SmartArt's own paragraph, before it, saves it still once.
#[test]
fn saving_after_typing_in_the_smartart_paragraph_keeps_it_once() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{Command, Document, FlowCommand, FlowPos};
    let data = ibis_formats::test_files::docx_with_smartart(&base());
    let opened = ibis_formats::open(data.clone()).unwrap();
    let flow = opened.presentation.flow.clone().unwrap();
    let p = flow.body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Shape(s) if matches!(s.kind, ShapeKind::Placeholder(Placeholder::Diagram)))).then_some(p) } else { None }).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    document.execute(vec![Command::Flow(FlowCommand::InsertText { at: FlowPos::new(p.id, 0), text: "前".into(), format: None })]).unwrap();
    let saved = opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    let package = ibis_ooxml::Package::open(saved.clone()).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    assert_eq!(xml.matches("dgm:relIds").count(), 1, "the graphic frame once");
    assert!(package.contains("word/diagrams/drawing1.xml"));
    assert!(!xml.contains("計画"), "the drawing's shapes are not written");
    let again = ibis_formats::open(saved).unwrap().presentation.flow.clone().unwrap();
    assert_eq!(again.shape_groups.len(), 1);
    assert_eq!(again.shape_groups[0].children.len(), 4);
}

/// #208: a SmartArt shape's text has no typeface of its own; its `fontRef idx="minor"` is the theme's minor font (Yu Mincho in this document's theme, its Jpan font for Japanese text).
#[test]
fn a_smartart_shapes_text_is_in_the_themes_minor_font() {
    if !fixtures_present() { return; }
    let opened = ibis_formats::open(ibis_formats::test_files::docx_with_smartart(&base())).unwrap();
    let doc = opened.presentation.flow.clone().unwrap();
    let shapes = shapes_of(&doc);
    let member = shapes.iter().find(|s| s.text_body().is_some_and(|t| t.text() == "計画")).expect("a shape of the drawing");
    let run = &member.text_body().unwrap().paragraphs[0].runs[0];
    assert_eq!(run.style.font.as_deref(), Some("Yu Mincho"));
}

/// K0399: a shape's text changed, the shapes are written as shapes, each text in the typefaces of its scripts: the theme's Latin and East Asian ones, told apart here. (Every Latin text was
/// written in the East Asian typeface, those not touched too, and a text made Latin was shown in it.)
#[test]
fn a_changed_smartart_text_keeps_its_typefaces() {
    if !fixtures_present() { return; }
    let mut package = ibis_ooxml::Package::open(ibis_formats::test_files::docx_with_smartart(&base())).unwrap();
    let theme = String::from_utf8(package.read("word/theme/theme1.xml").unwrap()).unwrap();
    package.set_bytes("word/theme/theme1.xml", theme.replace(r#"<a:latin typeface="Yu Mincho""#, r#"<a:latin typeface="Century""#).into_bytes());
    let drawing = String::from_utf8(package.read("word/diagrams/drawing1.xml").unwrap()).unwrap();
    package.set_bytes("word/diagrams/drawing1.xml", drawing.replace("設計", "Plan").into_bytes());
    let opened = ibis_formats::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
    // The text of each shape with its typefaces, the Latin one first.
    let read = |p: &ibis_doc_model::Presentation| -> Vec<(String, [Option<String>; 2])> {
        let runs: Vec<_> = shapes_of(p.flow.as_ref().unwrap()).iter().filter_map(|s| s.text_body()).flat_map(|t| &t.paragraphs).flat_map(|p| p.runs.clone()).filter(|r| r.style.fallback_font.is_some()).collect();
        runs.into_iter()
            .map(|r| {
                let (font, other) = (r.style.font, r.style.fallback_font);
                (r.text.clone(), if r.text.chars().any(ibis_doc_model::is_east_asian) { [other, font] } else { [font, other] })
            })
            .collect()
    };
    let fonts = [Some("Century".to_string()), Some("Yu Mincho".to_string())];
    let expected = |texts: [&str; 3]| texts.map(|t| (t.to_string(), fonts.clone())).to_vec();
    assert_eq!(read(&opened.presentation), expected(["計画", "Plan", "実装"]));
    for (nth, text) in [(0, "企画"), (0, "Goal"), (0, "企画A"), (0, "計画 2"), (1, "企画"), (1, "Plans"), (1, "")] {
        let mut document = ibis_doc_model::Document::new(opened.presentation.clone());
        let at = {
            let mut found = Vec::new();
            for b in &document.presentation().flow.as_ref().unwrap().body {
                let Block::Paragraph(p) = b else { continue };
                let mut offset = 0;
                for r in &p.runs {
                    if let FlowRunKind::Shape(s) = &r.kind && s.text_body().is_some_and(|t| t.paragraphs.iter().flat_map(|p| &p.runs).any(|r| r.style.fallback_font.is_some())) {
                        found.push(ibis_doc_model::FlowPos::new(p.id, offset));
                    }
                    offset += r.len();
                }
            }
            found[nth]
        };
        document.execute(vec![ibis_doc_model::Command::Flow(ibis_doc_model::FlowCommand::SetShapeText { at, text: text.into() })]).unwrap();
        let mut texts = ["計画", "Plan", "実装"];
        texts[nth] = text;
        if text.is_empty() {
            // Emptied and written in again.
            document.execute(vec![ibis_doc_model::Command::Flow(ibis_doc_model::FlowCommand::ReplaceShapeTextRange { at, start: 0, remove: 0, insert: "再び".into() })]).unwrap();
            texts[nth] = "再び";
        }
        assert_eq!(read(document.presentation()), expected(texts), "{text:?}: shown");
        let saved = opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap();
        let xml = String::from_utf8(ibis_ooxml::Package::open(saved).unwrap().read("word/document.xml").unwrap()).unwrap();
        for t in texts {
            let run = xml.split("<w:r>").find(|r| r.contains(&format!(">{t}</w:t>"))).unwrap_or_else(|| panic!("{t} is saved"));
            assert!(run.contains(r#"<w:rFonts w:ascii="Century" w:hAnsi="Century" w:eastAsia="Yu Mincho"/>"#), "{text:?}, {t}: {run}");
        }
    }
}

/// #208: a graphic placed by `wp:align` (centred on the page's column, from the paragraph's top) has its shapes follow it: they keep the frame's alignment and size and their
/// offsets are from its corner.
#[test]
fn the_shapes_of_a_smartart_graphic_placed_by_an_alignment_follow_its_frame() {
    if !fixtures_present() { return; }
    let data = ibis_formats::test_files::docx_with_smartart(&base());
    let mut package = ibis_ooxml::Package::open(data).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let from = xml.rfind("<wp:inline").unwrap();
    let head_end = xml[from..].find('>').unwrap() + from + 1;
    let anchor_head = r#"<wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>center</wp:align></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#;
    let rest = &xml[head_end..];
    let rest = rest.replacen("<wp:docPr", "<wp:wrapNone/><wp:docPr", 1).replacen("</wp:inline>", "</wp:anchor>", 1);
    let xml = format!("{}{}{}", &xml[..from], anchor_head, rest);
    package.set_bytes("word/document.xml", xml.into_bytes());
    let opened = ibis_formats::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
    let doc = opened.presentation.flow.clone().unwrap();
    let shapes = shapes_of(&doc);
    let frame = shapes.iter().find(|s| matches!(s.kind, ShapeKind::Placeholder(Placeholder::Diagram))).expect("the frame");
    assert_eq!(frame.floating.as_ref().and_then(|f| f.align_h.as_deref()), Some("center"));
    let member = shapes.iter().find(|s| s.text_body().is_some_and(|t| t.text() == "設計")).unwrap();
    let at = member.floating.as_ref().unwrap();
    assert_eq!(at.align_h.as_deref(), Some("center"));
    assert_eq!(at.frame_size, Some((4_320_000, 2_160_000)));
    assert_eq!(at.offset_x, 1_584_000, "from the frame's corner");
    assert_eq!(at.align_v, None);
}

/// What the first drawing of a document is: its holder and all the holder says before the graphic, and what the graphic is.
fn first_drawing(bytes: &[u8]) -> (String, &'static str) {
    let xml = String::from_utf8(ibis_ooxml::Package::open(bytes.to_vec()).unwrap().read("word/document.xml").unwrap()).unwrap();
    ibis_ooxml::XmlDocument::parse(xml.as_bytes()).expect("the part is read");
    let drawing = &xml[xml.find("<w:drawing").unwrap()..xml.find("</w:drawing>").unwrap()];
    let head = &drawing[drawing.find("<wp:").unwrap()..drawing.find("<a:graphic").unwrap()];
    (head.to_string(), if drawing.contains("relIds") { "a graphic" } else if drawing.contains("<wpg:wgp") { "a group" } else { "nothing" })
}

/// A SmartArt graphic of Word (in the line, square, centred) with an edit: it stays where it is and as large. It is SmartArt until a shape of it is changed; then its shapes are
/// a group, where they were.
#[test]
fn a_changed_smartart_graphic_keeps_its_place() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{Color, Command, Document, EmuSize, FlowCommand, FlowPos, Rgb};
    for name in ["inline", "square", "align"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/editing/docx-smartart-word-{name}.docx"));
        let bytes = std::fs::read(path).unwrap();
        let (head, _) = first_drawing(&bytes);
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        let doc = opened.presentation.flow.clone().unwrap();
        // The positions of the first graphic's frame and shapes.
        let (para, count) = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { let n = p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::Shape(_))).count(); (n > 0).then_some((p, n)) } else { None }).unwrap();
        let first = para.runs.iter().take_while(|r| !matches!(r.kind, FlowRunKind::Shape(_))).map(|r| r.len()).sum::<usize>();
        let at = |i: usize| FlowPos { para: para.id, offset: first + i };
        let saved = |commands: Vec<FlowCommand>| {
            let mut document = Document::new(opened.presentation.clone());
            document.execute(commands.into_iter().map(Command::Flow).collect()).unwrap();
            let saved = opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap();
            while document.can_undo() {
                document.undo();
            }
            assert!(opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap() == bytes);
            saved
        };
        let was = shapes_of(&doc);
        let frame = was[0].frame;
        // The frame another size: SmartArt still.
        let sized = saved(vec![FlowCommand::SetShapeGeometry { at: at(0), size: Some(EmuSize::new(frame.width / 2, frame.height)), offset: None }]);
        assert_eq!(first_drawing(&sized), (head.replace(&format!(r#"cx="{}""#, frame.width), &format!(r#"cx="{}""#, frame.width / 2)), "a graphic"), "{name}");
        // A shape filled, or its text another: a group in the same place.
        for command in [FlowCommand::SetShapeStyle { at: at(1), fill: Some(Some(Color::opaque(Rgb(0xFF0000)))), line: None }, FlowCommand::SetShapeText { at: at(1), text: "new".into() }] {
            let changed = saved(vec![command]);
            assert_eq!(first_drawing(&changed), (head.clone(), "a group"), "{name}");
            let now = shapes_of(&ibis_formats::open(changed).unwrap().presentation.flow.clone().unwrap());
            for (was, now) in was[1..count].iter().zip(&now) {
                assert_eq!((was.frame.width, was.frame.height), (now.frame.width, now.frame.height));
                let place = |s: &Shape| s.floating.as_ref().map_or((s.frame.x, s.frame.y), |f| (f.offset_x, f.offset_y));
                assert_eq!(place(was), place(now), "{name}");
            }
        }
        // All of it moved, as a drag does.
        if name == "square" {
            let moves = (0..count)
                .map(|i| {
                    let f = was[i].floating.as_ref().unwrap();
                    FlowCommand::SetShapeGeometry { at: at(i), size: None, offset: Some((f.offset_x + 11, f.offset_y + 13)) }
                })
                .collect();
            let f = was[0].floating.as_ref().unwrap();
            let place = |n: i64| format!("<wp:posOffset>{n}</wp:posOffset>");
            let expected = head.replace(&place(f.offset_x), &place(f.offset_x + 11)).replace(&place(f.offset_y), &place(f.offset_y + 13));
            assert_eq!(first_drawing(&saved(moves)), (expected, "a graphic"));
        }
    }
}

/// A SmartArt graphic with a picture (its drawing part has a relationship of its own to it): another of its shapes changed, it is a group with the picture. Moved only, nothing is
/// put in the file.
#[test]
fn the_picture_of_a_changed_smartart_graphic_is_kept() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{Color, Command, Document, EmuSize, Fill, FlowCommand, FlowPos, Rgb, ShapeKind};
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-smartart-word-inline.docx");
    let mut package = ibis_ooxml::Package::open(std::fs::read(path).unwrap()).unwrap();
    let part = "word/diagrams/drawing1.xml";
    let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
    let start = xml.find("<a:solidFill>").unwrap();
    let end = start + xml[start..].find("</a:solidFill>").unwrap() + "</a:solidFill>".len();
    let blip = r#"<a:blipFill><a:blip xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#;
    package.set_bytes(part, format!("{}{blip}{}", &xml[..start], &xml[end..]).into_bytes());
    package.set_bytes("word/media/photo.png", PNG.to_vec());
    package.set_override("word/media/photo.png", "image/png").unwrap();
    package.add_relationship(part, "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image", "../media/photo.png", false).unwrap();
    let bytes = package.save(ibis_ooxml::SaveOptions::default()).unwrap();

    let opened = ibis_formats::open(bytes.clone()).unwrap();
    let doc = opened.presentation.flow.clone().unwrap();
    let was = shapes_of(&doc);
    let filled = |s: &Shape| matches!(&s.kind, ShapeKind::Auto(a) if matches!(a.fill, Fill::Image(_) | Fill::Blip(_)));
    assert!(filled(&was[1]) && !filled(&was[2]), "the first shape has the picture");
    let para = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Shape(_))).then_some(p) } else { None }).unwrap();
    let first = para.runs.iter().take_while(|r| !matches!(r.kind, FlowRunKind::Shape(_))).map(|r| r.len()).sum::<usize>();
    let at = |i: usize| FlowPos { para: para.id, offset: first + i };
    let saved = |command: FlowCommand| {
        let mut document = Document::new(opened.presentation.clone());
        document.execute(vec![Command::Flow(command)]).unwrap();
        opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap()
    };
    let media = |bytes: &[u8]| ibis_ooxml::Package::open(bytes.to_vec()).unwrap().names().into_iter().filter(|n| n.starts_with("word/media/")).count();
    for command in [
        FlowCommand::SetShapeStyle { at: at(2), fill: Some(Some(Color::opaque(Rgb(0xFF0000)))), line: None },
        FlowCommand::SetShapeText { at: at(2), text: "new".into() },
        FlowCommand::SetShapeText { at: at(1), text: "new".into() },
    ] {
        let changed = saved(command);
        assert_eq!(first_drawing(&changed).1, "a group");
        let again = ibis_formats::open(changed).unwrap().presentation;
        let now = shapes_of(again.flow.as_deref().unwrap());
        let ShapeKind::Auto(auto) = &now[0].kind else { panic!("the shape") };
        let id = match &auto.fill { Fill::Image(m) => *m, Fill::Blip(b) => b.media, other => panic!("no picture: {other:?}") };
        assert_eq!(&again.media.iter().find(|m| m.id == id).unwrap().data[..], PNG);
    }
    // The picture's own shape filled, or the frame sized: no file of a picture is added.
    let red = saved(FlowCommand::SetShapeStyle { at: at(1), fill: Some(Some(Color::opaque(Rgb(0xFF0000)))), line: None });
    assert_eq!(media(&red), media(&bytes));
    let sized = saved(FlowCommand::SetShapeGeometry { at: at(0), size: Some(EmuSize::new(was[0].frame.width / 2, was[0].frame.height)), offset: None });
    assert_eq!((first_drawing(&sized).1, media(&sized)), ("a graphic", media(&bytes)));
}

/// A graphic whose number is one the reader gives its shapes (a document's first drawings are 1, 2, 3...) was saved twice when something was typed by it: its first shape was taken
/// for its frame. The same with two graphics of one number.
#[test]
fn a_smartart_graphic_with_a_small_number_is_saved_once() {
    if !fixtures_present() { return; }
    use ibis_doc_model::{Command, Document, FlowCommand, FlowPos, RunChange};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-smartart-word-inline.docx");
    let made = std::fs::read(path).unwrap();
    let part = "word/document.xml";
    let xml = String::from_utf8(ibis_ooxml::Package::open(made.clone()).unwrap().read(part).unwrap()).unwrap();
    let numbered = |ids: [u32; 3]| {
        let mut xml = xml.clone();
        for (was, id) in ["401521969", "143780139", "219422149"].iter().zip(ids) {
            assert!(xml.contains(was));
            xml = xml.replace(was, &id.to_string());
        }
        let mut package = ibis_ooxml::Package::open(made.clone()).unwrap();
        package.set_bytes(part, xml.into_bytes());
        package.save(ibis_ooxml::SaveOptions::default()).unwrap()
    };
    let cases = (1..=24).map(|id| [id, id + 100, id + 200]).chain([[1, 2, 3], [7, 7, 7]]);
    for ids in cases {
        let bytes = numbered(ids);
        let opened = ibis_formats::open(bytes).unwrap();
        let flow = opened.presentation.flow.clone().unwrap();
        let shapes = shapes_of(&flow);
        assert_eq!(shapes.iter().map(|s| s.id).collect::<std::collections::HashSet<_>>().len(), shapes.len(), "{ids:?}: every shape has a number of its own");
        for b in &flow.body {
            let Block::Paragraph(p) = b else { continue };
            let count = p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::Shape(_))).count();
            if count == 0 { continue; }
            let bold = RunChange::Bold(true);
            for command in [
                FlowCommand::InsertText { at: FlowPos::new(p.id, count), text: "Z".into(), format: None },
                FlowCommand::SetRunFormat { from: FlowPos::new(p.id, 0), to: FlowPos::new(p.id, count), change: bold },
            ] {
                let mut document = Document::new(opened.presentation.clone());
                document.execute(vec![Command::Flow(command)]).unwrap();
                let saved = opened.source.save(document.presentation(), ibis_formats::SaveOptions::default()).unwrap();
                let xml = String::from_utf8(ibis_ooxml::Package::open(saved).unwrap().read(part).unwrap()).unwrap();
                assert_eq!((xml.matches("relIds").count(), xml.matches("<w:drawing").count()), (3, 3), "{ids:?}");
            }
        }
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
