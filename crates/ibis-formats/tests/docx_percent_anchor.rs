// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0352: drawings whose place or size is in percent of the page or the margins (Word's 相対位置 and 相対). The place is `wp14:pctPosHOffset` in an `mc:AlternateContent` child of
//! `wp:anchor`, the size `wp14:sizeRelH`. Word does not open a file whose anchor has a second `wp:positionH`, or a `wp:simplePos` after the places: an edit of such a
//! drawing, or of the text next to such a picture, made one. The percent of what an edit does not change is kept.

use ibis_doc_model::{Block, Color, Command, Document, EmuSize, FlowCommand, FlowDocument, FlowPos, FlowRunKind, PictureWrapType, Presentation, Rgb, RunChange};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{NodeId, Package, XmlDocument};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" mc:Ignorable="wp14""#;
const DOCUMENT: &str = "word/document.xml";
const HEADER: &str = "word/header1.xml";
/// The place of the fallback, which Word worked out from the percent.
const X: i64 = 1_554_480;
const Y: i64 = 4_023_360;
const CX: i64 = 1_143_000;
const CY: i64 = 762_000;

/// An anchor's places in percent, as Word writes them.
fn percent_places() -> String {
    [("H", 20000, X), ("V", 40000, Y)]
        .map(|(axis, percent, emu)| {
            format!(
                r#"<mc:AlternateContent><mc:Choice Requires="wp14"><wp:position{axis} relativeFrom="page"><wp14:pctPos{axis}Offset>{percent}</wp14:pctPos{axis}Offset></wp:position{axis}></mc:Choice><mc:Fallback><wp:position{axis} relativeFrom="page"><wp:posOffset>{emu}</wp:posOffset></wp:position{axis}></mc:Fallback></mc:AlternateContent>"#
            )
        })
        .concat()
}

const PERCENT_SIZE: &str = r#"<wp14:sizeRelH relativeFrom="page"><wp14:pctWidth>40000</wp14:pctWidth></wp14:sizeRelH><wp14:sizeRelV relativeFrom="page"><wp14:pctHeight>30000</wp14:pctHeight></wp14:sizeRelV>"#;

/// `graphic` in an anchor with its places and its size in percent.
fn anchor(graphic: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/>{}<wp:extent cx="{CX}" cy="{CY}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="7" name="s"/><wp:cNvGraphicFramePr/>{graphic}{PERCENT_SIZE}</wp:anchor></w:drawing></w:r>"#,
        percent_places()
    )
}

fn rectangle(name: &str) -> String {
    format!(
        r#"<wps:wsp>{name}<wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{CX}" cy="{CY}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>old</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#
    )
}

fn shape() -> String {
    anchor(&format!(r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">{}</a:graphicData></a:graphic>"#, rectangle("")))
}

fn group() -> String {
    anchor(&format!(
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{CX}" cy="{CY}"/><a:chOff x="0" y="0"/><a:chExt cx="{CX}" cy="{CY}"/></a:xfrm></wpg:grpSpPr>{}</wpg:wgp></a:graphicData></a:graphic>"#,
        rectangle(r#"<wps:cNvPr id="8" name="in"/>"#)
    ))
}

fn picture() -> String {
    anchor(&format!(
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="7" name="s"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId9"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{CX}" cy="{CY}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>"#
    ))
}

/// A document of one paragraph, "ab" and `drawing`; with `in_header`, the header has it and the body only a text.
fn docx(drawing: &str, in_header: bool) -> Vec<u8> {
    // A PNG of one pixel.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
    let paragraph = format!("<w:p><w:r><w:t>ab</w:t></w:r>{drawing}</w:p>");
    let body = if in_header { "<w:p><w:r><w:t>body</w:t></w:r></w:p>" } else { &paragraph };
    let header = if in_header { &paragraph } else { "<w:p/>" };
    let section = r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#);
    let rels = |list: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{list}</Relationships>"#);
    let image = rel("rId9", "image", "media/image1.png");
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
        ("word/_rels/document.xml.rels", rels(rel("rId1", "header", "header1.xml") + &image).into_bytes()),
        ("word/_rels/header1.xml.rels", rels(image).into_bytes()),
        ("word/media/image1.png", PNG.to_vec()),
    ] {
        zip.add(name, EntryMeta::new(), &data).unwrap();
    }
    zip.finish().unwrap()
}

fn flow(p: &Presentation) -> &FlowDocument {
    p.flow.as_deref().unwrap()
}

/// The position of the first drawing of the body, or of the header.
fn drawing_at(p: &Presentation) -> FlowPos {
    let f = flow(p);
    f.body
        .iter()
        .chain(&f.header)
        .find_map(|b| {
            let Block::Paragraph(q) = b else { return None };
            let mut offset = 0;
            for run in &q.runs {
                if matches!(run.kind, FlowRunKind::Shape(_)) {
                    return Some(FlowPos { para: q.id, offset });
                }
                offset += run.len();
            }
            None
        })
        .expect("a floating drawing")
}

/// `bytes` with what `commands` gives for the drawing's position done, saved; undone, the save is `bytes`.
fn edited(bytes: &[u8], commands: impl Fn(FlowPos) -> Vec<FlowCommand>) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let at = drawing_at(document.presentation());
    document.execute(commands(at).into_iter().map(Command::Flow).collect()).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    while document.can_undo() {
        document.undo();
    }
    assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "undone, the file is the one opened");
    saved
}

/// What the first anchor of `part` says. Its children are in CT_Anchor's order, none twice (as Word asks for).
#[derive(Debug, PartialEq)]
struct Anchored {
    /// (relativeFrom, the element in it, its text) across and down; a place in percent is the one of the choice.
    places: [(String, String, String); 2],
    extent: (String, String),
    /// Of `wp14:sizeRelH`, `wp14:sizeRelV`.
    percent_size: [Option<String>; 2],
}

fn anchored(bytes: &[u8], part: &str) -> Anchored {
    const ORDER: [&str; 11] = ["simplePos", "positionH", "positionV", "extent", "effectExtent", "wrap", "docPr", "cNvGraphicFramePr", "graphic", "sizeRelH", "sizeRelV"];
    let xml = Package::open(bytes.to_vec()).unwrap().read(part).unwrap();
    let doc = XmlDocument::parse(&xml).unwrap();
    let root = doc.root_element().unwrap();
    let anchors: Vec<NodeId> = doc.descendants(root).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "anchor").collect();
    // The elements as an application that knows `wp14` takes them.
    let children: Vec<NodeId> = doc.elements(anchors[0]).map(|n| if doc.local_name(n) == "AlternateContent" { doc.elements(doc.child(n, "Choice").unwrap()).next().unwrap() } else { n }).collect();
    let ranks: Vec<usize> = children
        .iter()
        .map(|&n| {
            let name = doc.local_name(n);
            ORDER.iter().position(|o| *o == name || (*o == "wrap" && name.starts_with("wrap"))).unwrap_or_else(|| panic!("{name} in an anchor"))
        })
        .collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]) && ranks[..4] == [0, 1, 2, 3], "{:?}", children.iter().map(|&n| doc.local_name(n)).collect::<Vec<_>>());
    let place = |n: NodeId| {
        let inner: Vec<NodeId> = doc.elements(n).collect();
        assert_eq!(inner.len(), 1);
        (doc.attr(n, "relativeFrom").unwrap().to_string(), doc.local_name(inner[0]).to_string(), doc.text(inner[0]))
    };
    let percent = |name: &str| children.iter().find(|&&n| doc.local_name(n) == name).map(|&n| doc.text(n));
    let size = |side: &str| doc.attr(children[3], side).unwrap().to_string();
    Anchored { places: [place(children[1]), place(children[2])], extent: (size("cx"), size("cy")), percent_size: [percent("sizeRelH"), percent("sizeRelV")] }
}

fn place(axis: &str, inner: &str, value: impl ToString) -> (String, String, String) {
    (axis.to_string(), inner.to_string(), value.to_string())
}

/// The anchor of the files here before an edit.
fn as_made() -> Anchored {
    Anchored {
        places: [place("page", "pctPosHOffset", 20000), place("page", "pctPosVOffset", 40000)],
        extent: (CX.to_string(), CY.to_string()),
        percent_size: [Some("40000".into()), Some("30000".into())],
    }
}

fn parts() -> [(bool, &'static str); 2] {
    [(false, DOCUMENT), (true, HEADER)]
}

/// `bytes` with `part` changed.
fn changed(bytes: &[u8], part: &str, change: impl Fn(String) -> String) -> Vec<u8> {
    let mut package = Package::open(bytes.to_vec()).unwrap();
    let old = String::from_utf8(package.read(part).unwrap()).unwrap();
    let new = change(old.clone());
    assert_ne!(old, new);
    package.set_bytes(part, new.into_bytes());
    package.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

/// `bytes` with the drawing of `part` in the run of the text before it: a change of the text writes the run, and so the drawing, anew.
fn in_the_texts_run(bytes: &[u8], part: &str) -> Vec<u8> {
    changed(bytes, part, |xml| xml.replacen("ab</w:t></w:r><w:r><w:drawing>", "ab</w:t><w:drawing>", 1))
}

const TEXT_EDITS: usize = 6;

/// Edits of the text by a drawing at `at`, after "ab": a letter before, right before and right after it, a format over it, the text before it replaced, a page number.
fn text_edit(i: usize, at: FlowPos) -> Vec<FlowCommand> {
    let pos = |offset| FlowPos { offset, ..at };
    let insert = |offset, text: &str| FlowCommand::InsertText { at: pos(offset), text: text.into(), format: None };
    let edits: [Vec<FlowCommand>; TEXT_EDITS] = [
        vec![insert(at.offset - 1, "Z")],
        vec![insert(at.offset, "Z")],
        vec![insert(at.offset + 1, "Z")],
        vec![FlowCommand::SetRunFormat { from: pos(0), to: pos(at.offset + 1), change: RunChange::Bold(true) }],
        vec![FlowCommand::Delete { from: pos(0), to: at }, insert(0, "xyz")],
        vec![FlowCommand::InsertPageNumber { at: pos(at.offset + 1) }],
    ];
    edits[i].clone()
}

#[test]
fn an_edit_of_the_text_by_a_drawing_leaves_its_percents() {
    for drawing in [shape(), picture(), group()] {
        for (in_header, part) in parts() {
            let own_run = docx(&drawing, in_header);
            for bytes in [in_the_texts_run(&own_run, part), own_run] {
                for i in 0..TEXT_EDITS {
                    assert_eq!(anchored(&edited(&bytes, |at| text_edit(i, at)), part), as_made(), "edit {i} in {part}");
                }
            }
        }
    }
}

/// The places in percent without an `mc:AlternateContent` (not Word's own way): the reader reads no offset, and the saver keeps them until the drawing is moved.
#[test]
fn a_place_in_percent_without_a_fallback_is_kept_until_it_is_moved() {
    let direct = |xml: String| {
        let end = "</mc:AlternateContent>";
        let (start, end) = (xml.find("<mc:AlternateContent>").unwrap(), xml.rfind(end).unwrap() + end.len());
        let places = [("H", 20000), ("V", 40000)].map(|(axis, percent)| format!(r#"<wp:position{axis} relativeFrom="page"><wp14:pctPos{axis}Offset>{percent}</wp14:pctPos{axis}Offset></wp:position{axis}>"#)).concat();
        format!("{}{places}{}", &xml[..start], &xml[end..])
    };
    for drawing in [shape(), picture()] {
        let bytes = changed(&docx(&drawing, false), DOCUMENT, direct);
        for i in 0..TEXT_EDITS {
            assert_eq!(anchored(&edited(&bytes, |at| text_edit(i, at)), DOCUMENT), as_made(), "edit {i}");
        }
        let moved = edited(&bytes, |at| vec![FlowCommand::SetShapeGeometry { at, size: None, offset: Some((1, 2)) }]);
        assert_eq!(anchored(&moved, DOCUMENT).places, [place("page", "posOffset", 1), place("page", "posOffset", 2)]);
    }
}

#[test]
fn a_look_or_a_text_of_a_shape_leaves_its_percents() {
    let edits: [fn(FlowPos) -> FlowCommand; 3] = [
        |at| FlowCommand::SetShapeStyle { at, fill: Some(Some(Color::opaque(Rgb(0xFF0000)))), line: None },
        |at| FlowCommand::SetShapeText { at, text: "new".into() },
        |at| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Square },
    ];
    // The order and the distance to the text are set by giving the whole anchor back, as the panels do.
    let given_back = |bytes: &[u8]| {
        let mut anchor = ibis_formats::open(bytes.to_vec()).unwrap().presentation.flow.unwrap().body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().find_map(|r| if let FlowRunKind::Shape(s) = &r.kind { s.floating.clone() } else { None }) } else { None }).unwrap();
        (anchor.relative_height, anchor.dist_l) = (9, 12_700);
        edited(bytes, |at| vec![FlowCommand::SetPictureFloating { at, anchor: Some(anchor.clone()) }])
    };
    for drawing in [shape(), picture()] {
        assert_eq!(anchored(&given_back(&docx(&drawing, false)), DOCUMENT), as_made());
    }
    for (in_header, part) in parts() {
        for edit in edits {
            assert_eq!(anchored(&edited(&docx(&shape(), in_header), |at| vec![edit(at)]), part), as_made());
        }
    }
}

#[test]
fn a_side_given_another_length_is_no_longer_in_percent() {
    let size = |width, height| move |at| vec![FlowCommand::SetShapeGeometry { at, size: Some(EmuSize { width, height }), offset: None }];
    for drawing in [shape(), picture()] {
        for (in_header, part) in parts() {
            let bytes = docx(&drawing, in_header);
            assert_eq!(anchored(&edited(&bytes, size(CX * 2, CY)), part), Anchored { extent: ((CX * 2).to_string(), CY.to_string()), percent_size: [None, Some("30000".into())], ..as_made() });
            assert_eq!(anchored(&edited(&bytes, size(CX, CY * 2)), part), Anchored { extent: (CX.to_string(), (CY * 2).to_string()), percent_size: [Some("40000".into()), None], ..as_made() });
        }
    }
}

#[test]
fn a_drawing_moved_is_saved_where_it_is_drawn() {
    for drawing in [shape(), picture()] {
        for (in_header, part) in parts() {
            let bytes = docx(&drawing, in_header);
            let moved = |x, y| anchored(&edited(&bytes, |at| vec![FlowCommand::SetShapeGeometry { at, size: None, offset: Some((x, y)) }]), part).places;
            // It is drawn at the start of the column and of the paragraph, and moved from there: the axis it was not moved on is saved as drawn too.
            assert_eq!(moved(0, 0), as_made().places);
            assert_eq!(moved(12_700, 0), [place("column", "posOffset", 12_700), place("paragraph", "posOffset", 0)]);
            assert_eq!(moved(0, 12_700), [place("column", "posOffset", 0), place("paragraph", "posOffset", 12_700)]);
            assert_eq!(moved(1, 2), [place("column", "posOffset", 1), place("paragraph", "posOffset", 2)]);
        }
    }
}

/// A group with a shape of it changed keeps its place and its size in percent.
#[test]
fn a_changed_group_stays_where_it_is() {
    for (in_header, part) in parts() {
        let saved = edited(&docx(&group(), in_header), |at| vec![FlowCommand::SetShapeStyle { at, fill: Some(Some(Color::opaque(Rgb(0xFF0000)))), line: None }]);
        assert_eq!(anchored(&saved, part), as_made());
    }
}

/// A picture put in the line keeps nothing of the anchor (`wp:inline` has no place and no size in percent).
#[test]
fn a_picture_made_inline_has_no_place_and_no_percent() {
    let saved = edited(&docx(&picture(), false), |at| vec![FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline }]);
    let xml = String::from_utf8(Package::open(saved).unwrap().read(DOCUMENT).unwrap()).unwrap();
    assert!(xml.contains("<wp:inline"));
    for gone in ["wp:anchor", "simplePos", "positionH", "positionV", "AlternateContent", "sizeRel"] {
        assert!(!xml.contains(gone), "{gone}");
    }
}

/// A chart (Word's own file, its frame made one with percents).
#[test]
fn a_letter_next_to_a_chart_and_its_new_size_and_place() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-chart.docx");
    let mut package = Package::open(std::fs::read(file).unwrap()).unwrap();
    let xml = String::from_utf8(package.read(DOCUMENT).unwrap()).unwrap();
    let (start, end) = (xml.find("<w:drawing").unwrap(), xml.find("</w:drawing>").unwrap());
    let graphic = &xml[xml.find("<a:graphic ").or(xml.find("<a:graphic>")).unwrap()..xml.find("</a:graphic>").unwrap() + "</a:graphic>".len()];
    let made = anchor(graphic).replacen("<w:drawing>", &format!("<w:drawing {}>", NS.replace(r#" mc:Ignorable="wp14""#, "")), 1);
    let made = &made[made.find("<w:drawing").unwrap()..made.find("</w:drawing>").unwrap()];
    package.set_bytes(DOCUMENT, format!("{}{made}{}", &xml[..start], &xml[end..]).into_bytes());
    let bytes = package.save(ibis_ooxml::SaveOptions::default()).unwrap();

    let insert = |at: FlowPos| vec![FlowCommand::InsertText { at, text: "Z".into(), format: None }];
    assert_eq!(anchored(&edited(&bytes, insert), DOCUMENT), as_made());
    let resize = |at| vec![FlowCommand::SetShapeGeometry { at, size: Some(EmuSize { width: CX * 2, height: CY }), offset: None }];
    assert_eq!(anchored(&edited(&bytes, resize), DOCUMENT), Anchored { extent: ((CX * 2).to_string(), CY.to_string()), percent_size: [None, Some("30000".into())], ..as_made() });
    let moved = edited(&bytes, |at| vec![FlowCommand::SetShapeGeometry { at, size: None, offset: Some((1, 2)) }]);
    assert_eq!(anchored(&moved, DOCUMENT).places, [place("column", "posOffset", 1), place("paragraph", "posOffset", 2)]);
}

/// A shape without text that gets one, in a Strict document: its elements have the prefix of the drawing's own namespace, and no other is declared.
#[test]
fn a_text_put_in_a_shape_of_a_strict_document_has_the_shapes_prefix() {
    let bytes = changed(&docx(&shape(), false), DOCUMENT, |xml| {
        let end = "</wps:txbx>";
        let (from, to) = (xml.find("<wps:txbx>").unwrap(), xml.find(end).unwrap() + end.len());
        format!("{}{}", &xml[..from], &xml[to..])
            .replace(r#" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#, "")
            .replace("wps:", "wp:")
            .replace("http://schemas.openxmlformats.org/drawingml/2006/", "http://purl.oclc.org/ooxml/drawingml/")
            .replace("http://schemas.openxmlformats.org/wordprocessingml/2006/", "http://purl.oclc.org/ooxml/wordprocessingml/")
    });
    let xml = String::from_utf8(Package::open(edited(&bytes, |at| vec![FlowCommand::SetShapeText { at, text: "new".into() }])).unwrap().read(DOCUMENT).unwrap()).unwrap();
    assert!(xml.contains("<wp:txbx><w:txbxContent>") && xml.contains("new</w:t>"));
    assert!(!xml.contains("wps:"));
}
