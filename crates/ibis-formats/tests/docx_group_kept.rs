// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A group of drawings (`wpg:wgp`) with one of them changed was written anew from what is read of it: its pictures were lost, a group in the line of text floated, one
//! centred or with its size in percent was no longer so, and what is not read (here a `wpg:graphicFrame`) was gone. The file's group stays, and what changed is written in it.

use ibis_doc_model::{Block, Color, Command, Crop, Document, EmuSize, FlowCommand, FlowDocument, FlowPos, FlowRunKind, GroupMember, PictureLook, PictureWrapType, Presentation, Rgb, Shape, ShapeGroup, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{NodeId, Package, XmlDocument};

const DOCUMENT: &str = "word/document.xml";
const HEADER: &str = "word/header1.xml";
/// Two pictures (PNGs of one pixel, told apart by a byte after their end).
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
const RED: Option<Option<Color>> = Some(Some(Color::opaque(Rgb(0xFF0000))));

/// The offsets of the members in their paragraph ("ab" is before them).
const FIRST_PICTURE: usize = 2;
const RECTANGLE: usize = 3;
const INNER_PICTURE: usize = 4;
const INNER_RECTANGLE: usize = 5;

fn picture(id: u32, rel: &str, x: i64, y: i64) -> String {
    format!(
        r#"<pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{id}" name="photo {id}" descr="alt {id}"/><pic:cNvPicPr><a:picLocks noChangeAspect="1"/></pic:cNvPicPr></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rel}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="200000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#
    )
}

fn rectangle(id: u32, x: i64, y: i64) -> String {
    format!(
        r#"<wps:wsp><wps:cNvPr id="{id}" name="box {id}" descr="alt {id}"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="200000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="4472C4"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>old</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#
    )
}

/// A group of a picture, a rectangle, a group (a picture and a rectangle) and a part that is not read. Its child space is half its size: a member 200000 long is 400000 here.
fn group(id: u32, inline: bool) -> String {
    let (open, close, tail) = if inline {
        (r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#, "</wp:inline>", "")
    } else {
        (
            r#"<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>center</wp:align></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>900000</wp:posOffset></wp:positionV>"#,
            "</wp:anchor>",
            r#"<wp14:sizeRelH relativeFrom="margin"><wp14:pctWidth>40000</wp14:pctWidth></wp14:sizeRelH>"#,
        )
    };
    let wrap = if inline { "" } else { r#"<wp:wrapSquare wrapText="bothSides"/>"# };
    let inner = format!(
        r#"<wpg:grpSp><wpg:cNvPr id="{0}" name="inner"/><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="600000" y="0"/><a:ext cx="400000" cy="400000"/><a:chOff x="0" y="0"/><a:chExt cx="400000" cy="400000"/></a:xfrm></wpg:grpSpPr>{1}{2}</wpg:grpSp>"#,
        id + 3,
        picture(id + 4, "rId9", 0, 0),
        rectangle(id + 5, 200000, 200000)
    );
    let unread = format!(r#"<wpg:graphicFrame><wpg:cNvPr id="{}" name="unread"/><wpg:cNvFrPr/><wpg:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/></wpg:xfrm><a:graphic><a:graphicData uri="urn:unread"/></a:graphic></wpg:graphicFrame>"#, id + 6);
    format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="wpg"><w:drawing>{open}<wp:extent cx="2000000" cy="800000"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{id}" name="the group" descr="all of it"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2000000" cy="800000"/><a:chOff x="0" y="0"/><a:chExt cx="1000000" cy="400000"/></a:xfrm></wpg:grpSpPr>{}{}{inner}{unread}</wpg:wgp></a:graphicData></a:graphic>{tail}{close}</w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>"#,
        picture(id + 1, "rId8", 0, 0),
        rectangle(id + 2, 300000, 100000),
    )
}

/// A document of a paragraph, "ab" and each of `drawings`; `in_header`: in the header, the body has only a text.
fn docx(drawings: &[String], in_header: bool) -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" mc:Ignorable="wp14""#;
    let paragraphs: String = drawings.iter().map(|d| format!("<w:p><w:r><w:t>ab</w:t></w:r>{d}</w:p>")).collect();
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

fn flow(p: &Presentation) -> &FlowDocument {
    p.flow.as_deref().unwrap()
}

/// The shapes of the paragraph `nth` of those with some, in the body or the header, with their positions.
fn shapes(p: &Presentation, nth: usize) -> Vec<(FlowPos, Shape)> {
    let f = flow(p);
    f.body
        .iter()
        .chain(&f.header)
        .filter_map(|b| {
            let Block::Paragraph(q) = b else { return None };
            let mut offset = 0;
            let mut found = Vec::new();
            for run in &q.runs {
                if let FlowRunKind::Shape(s) = &run.kind {
                    found.push((FlowPos { para: q.id, offset }, (**s).clone()));
                }
                offset += run.len();
            }
            (!found.is_empty()).then_some(found)
        })
        .nth(nth)
        .expect("a paragraph with shapes")
}

/// `bytes` with `commands` (given the shapes of paragraph `nth`) done, saved. Undone, the save is `bytes`.
fn edited_in(bytes: &[u8], nth: usize, commands: impl Fn(&[(FlowPos, Shape)], &[ShapeGroup]) -> Vec<FlowCommand>) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let commands = commands(&shapes(document.presentation(), nth), &flow(document.presentation()).shape_groups);
    document.execute(commands.into_iter().map(Command::Flow).collect()).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    while document.can_undo() {
        document.undo();
    }
    assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "undone, the file is the one opened");
    // What was saved is read as what was edited, member by member.
    let again = ibis_formats::open(saved.clone()).unwrap();
    assert!(again.presentation.flow.is_some());
    saved
}

/// One command at the member at `offset`.
fn edited(bytes: &[u8], offset: usize, command: impl Fn(FlowPos, &Shape) -> FlowCommand) -> Vec<u8> {
    edited_in(bytes, 0, |all, _| {
        let (at, shape) = all.iter().find(|(at, _)| at.offset == offset).expect("a shape there");
        vec![command(*at, shape)]
    })
}

/// What a drawing of a part is, as the XML says.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    holder: String,
    /// (relativeFrom, the element in it, its text).
    places: Vec<(String, String, String)>,
    extent: (i64, i64),
    wrap: Option<String>,
    percent: Option<String>,
    alt: String,
    /// The last byte of each picture's file (1 or 2), in order.
    pictures: Vec<u8>,
    /// The names of the members (`cNvPr`), in order.
    names: Vec<String>,
    fallback: bool,
}

fn drawings(bytes: &[u8], part: &str) -> Vec<Drawn> {
    let package = Package::open(bytes.to_vec()).unwrap();
    let doc = XmlDocument::parse(&package.read(part).unwrap()).unwrap();
    let rels = package.relationships(part).unwrap();
    let root = doc.root_element().unwrap();
    let below = |n: NodeId, name: &str| -> Vec<NodeId> { doc.descendants(n).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == name).collect() };
    // Every prefix is declared where it is used, or Word does not open the file.
    for n in doc.descendants(root) {
        if doc.is_element(n) {
            for name in std::iter::once(doc.name(n)).chain(doc.attributes(n).iter().map(|a| a.name.as_str())) {
                if let Some((prefix, _)) = name.split_once(':')
                    && !matches!(prefix, "xml" | "xmlns")
                {
                    assert!(doc.resolve_prefix(n, Some(prefix)).is_some(), "{name} has no namespace");
                }
            }
        }
    }
    let mut out = Vec::new();
    for drawing in below(root, "drawing") {
        let holder = doc.elements(drawing).next().unwrap();
        let extent = doc.child(holder, "extent").unwrap();
        let number = |n: NodeId, name: &str| doc.attr(n, name).unwrap().parse::<i64>().unwrap();
        out.push(Drawn {
            holder: doc.local_name(holder).into(),
            places: ["positionH", "positionV"]
                .iter()
                .filter_map(|name| doc.child(holder, name))
                .map(|n| {
                    let inner = doc.elements(n).next().unwrap();
                    (doc.attr(n, "relativeFrom").unwrap().into(), doc.local_name(inner).into(), doc.text(inner))
                })
                .collect(),
            extent: (number(extent, "cx"), number(extent, "cy")),
            wrap: doc.elements(holder).map(|n| doc.local_name(n)).find(|n| n.starts_with("wrap")).map(str::to_string),
            percent: doc.child(holder, "sizeRelH").map(|n| doc.text(n)),
            alt: doc.child(holder, "docPr").and_then(|n| doc.attr(n, "descr")).unwrap_or("").into(),
            pictures: below(drawing, "blip")
                .into_iter()
                .map(|n| {
                    let rel = rels.iter().find(|r| Some(r.id.as_str()) == doc.attr(n, "r:embed")).expect("the picture's relationship");
                    let target = package.read(&format!("word/{}", rel.target)).or_else(|_| package.read(&rel.target)).expect("the picture's file");
                    *target.last().unwrap() - b'0'
                })
                .collect(),
            names: below(drawing, "cNvPr").into_iter().map(|n| doc.attr(n, "name").unwrap().to_string()).collect(),
            fallback: doc.parent(drawing).and_then(|p| doc.parent(p)).is_some_and(|p| doc.child(p, "Fallback").is_some()),
        });
    }
    out
}

/// The drawing of `bytes`, edited: the fallback, an old picture of the group, is no longer so.
fn as_made(bytes: &[u8], part: &str) -> Drawn {
    let made = drawings(bytes, part).remove(0);
    assert_eq!(made.pictures, [1, 2]);
    assert_eq!(made.names, ["photo 11", "box 12", "inner", "photo 14", "box 15", "unread"]);
    Drawn { fallback: false, ..made }
}

fn cases() -> impl Iterator<Item = (Vec<u8>, &'static str)> {
    [(false, false), (true, false), (false, true), (true, true)].into_iter().map(|(inline, in_header)| (docx(&[group(10, inline)], in_header), if in_header { HEADER } else { DOCUMENT }))
}

#[test]
fn a_changed_member_leaves_the_group_as_it_was() {
    let looks: [fn(FlowPos, &Shape) -> FlowCommand; 4] = [
        |at, _| FlowCommand::SetShapeStyle { at, fill: RED, line: None },
        |at, _| FlowCommand::SetShapeText { at, text: "new\nlines".into() },
        |at, _| FlowCommand::SetShapeRotation { at, rotation: 5_400_000 },
        // Smaller, inside the group: its box is the other members'.
        |at, _| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(300_000, 300_000)), offset: None },
    ];
    for (bytes, part) in cases() {
        let made = as_made(&bytes, part);
        for (look, at) in looks.iter().flat_map(|l| [(l, RECTANGLE), (l, INNER_RECTANGLE)]) {
            if at == INNER_RECTANGLE && std::ptr::fn_addr_eq(*look, looks[3]) {
                continue;
            }
            let saved = edited(&bytes, at, look);
            assert_eq!(drawings(&saved, part), [made.clone()]);
            let (was, now) = (ibis_formats::open(bytes.clone()).unwrap(), ibis_formats::open(saved).unwrap());
            for ((at_was, was), (_, now)) in shapes(&was.presentation, 0).into_iter().zip(shapes(&now.presentation, 0)) {
                // The numbers of the paragraphs in a box follow those before it, so the boxes are compared by what they show.
                let shown = |s: &Shape| {
                    let fill = if let ShapeKind::Auto(a) = &s.kind { Some(a.fill.clone()) } else { None };
                    (s.id, s.frame, s.rotation, s.text_body().map(|b| b.text()), fill)
                };
                assert_eq!(shown(&was) == shown(&now), at_was.offset != at, "only the member at {at} is another: {:?} {:?}", shown(&was), shown(&now));
            }
        }
    }
}

#[test]
fn a_text_typed_by_a_group_leaves_it_alone() {
    for (bytes, part) in cases() {
        let made = drawings(&bytes, part);
        for offset in [1, 2] {
            let saved = edited_in(&bytes, 0, |all, _| vec![FlowCommand::InsertText { at: FlowPos { para: all[0].0.para, offset }, text: "Z".into(), format: None }]);
            assert_eq!(drawings(&saved, part), made);
        }
    }
}

#[test]
fn a_picture_of_a_group_is_cut_sized_and_replaced_in_its_place() {
    for (bytes, part) in cases() {
        let made = as_made(&bytes, part);
        for at in [FIRST_PICTURE, INNER_PICTURE] {
            let crop = Crop { left: 10_000, top: 0, right: 0, bottom: 20_000 };
            let saved = edited(&bytes, at, |at, _| FlowCommand::SetPictureLook { at, look: PictureLook { crop, ..Default::default() } });
            let now = drawings(&saved, part);
            assert_eq!((&now[0].pictures, &now[0].places, now[0].extent, &now[0].holder), (&made.pictures, &made.places, made.extent, &made.holder));
            let read = shapes(&ibis_formats::open(saved).unwrap().presentation, 0);
            assert!(read.iter().any(|(p, s)| p.offset == at && matches!(&s.kind, ShapeKind::Picture(p) if p.crop == crop)));

            let saved = edited(&bytes, at, |at, _| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(300_000, 200_000)), offset: None });
            assert_eq!(drawings(&saved, part)[0].pictures, [1, 2]);
            let read = shapes(&ibis_formats::open(saved).unwrap().presentation, 0);
            assert!(read.iter().any(|(p, s)| p.offset == at && (s.frame.width, s.frame.height) == (300_000, 200_000)));
        }
        // The first picture becomes the second.
        let saved = edited_in(&bytes, 0, |all, _| {
            let ShapeKind::Picture(second) = &all[2].1.kind else { panic!("a picture") };
            vec![FlowCommand::ReplacePicture { at: all[0].0, media: second.media, size: None }]
        });
        assert_eq!(drawings(&saved, part), [Drawn { pictures: vec![2, 2], ..made }]);
    }
}

#[test]
fn the_groups_box_follows_its_members() {
    let bytes = docx(&[group(10, false)], false);
    let made = as_made(&bytes, DOCUMENT);
    // The rectangle (600000..1000000 across, 1100000..1500000 down the page) goes 100000 below the others.
    let saved = edited(&bytes, RECTANGLE, |at, s| {
        let f = s.floating.as_ref().unwrap();
        FlowCommand::SetShapeGeometry { at, size: None, offset: Some((f.offset_x, f.offset_y + 300_000)) }
    });
    assert_eq!(drawings(&saved, DOCUMENT), [Drawn { extent: (2_000_000, 900_000), ..made.clone() }]);
    let (was, now) = (ibis_formats::open(bytes.clone()).unwrap(), ibis_formats::open(saved).unwrap());
    for ((at, was), (_, now)) in shapes(&was.presentation, 0).into_iter().zip(shapes(&now.presentation, 0)) {
        assert_eq!((was.frame.x, was.frame.width, was.frame.height), (now.frame.x, now.frame.width, now.frame.height));
        assert_eq!(now.frame.y - was.frame.y, if at.offset == RECTANGLE { 300_000 } else { 0 });
    }
    // All of it moved: only its anchor says so.
    let saved = edited_in(&bytes, 0, |all, _| {
        all.iter()
            .map(|(at, s)| {
                let f = s.floating.as_ref().unwrap();
                FlowCommand::SetShapeGeometry { at: *at, size: None, offset: Some((f.offset_x + 5, f.offset_y + 7)) }
            })
            .collect()
    });
    let place = |axis: &str, value: &str| (axis.to_string(), "posOffset".to_string(), value.to_string());
    assert_eq!(drawings(&saved, DOCUMENT), [Drawn { places: vec![place("margin", "5"), place("page", "900007")], ..made }]);
}

#[test]
fn a_member_deleted_takes_only_itself() {
    for (bytes, part) in cases() {
        let without = |offsets: &[usize]| {
            let saved = edited_in(&bytes, 0, |all, _| offsets.iter().rev().map(|&offset| FlowCommand::Delete { from: FlowPos { para: all[0].0.para, offset }, to: FlowPos { para: all[0].0.para, offset: offset + 1 } }).collect());
            let mut left = drawings(&saved, part);
            assert_eq!(left.len(), 1);
            left.remove(0)
        };
        let made = as_made(&bytes, part);
        let left = without(&[FIRST_PICTURE]);
        assert_eq!((left.pictures, &left.holder), (vec![2], &made.holder));
        assert_eq!(left.names, ["box 12", "inner", "photo 14", "box 15", "unread"]);
        assert_eq!(without(&[RECTANGLE]).names, ["photo 11", "inner", "photo 14", "box 15", "unread"]);
        // The group in the group goes with the last of its members.
        assert_eq!(without(&[INNER_PICTURE, INNER_RECTANGLE]).names, ["photo 11", "box 12", "unread"]);
    }
}

#[test]
fn a_group_taken_apart_and_made_again_keeps_its_pictures() {
    let bytes = docx(&[group(10, false)], false);
    let apart = drawings(&edited_in(&bytes, 0, |_, _| vec![FlowCommand::SetShapeGroups(Vec::new())]), DOCUMENT);
    assert_eq!(apart.len(), 4, "each member has a drawing of its own");
    assert_eq!(apart.iter().map(|d| d.pictures.clone()).collect::<Vec<_>>(), [vec![1], vec![], vec![2], vec![]]);
    assert!(apart.iter().all(|d| d.extent == (400_000, 400_000)));

    // The picture and the rectangle of the inner group, and the two others, in a group each.
    let regrouped = drawings(
        &edited_in(&bytes, 0, |all, _| {
            let id = |i: usize| all[i].1.id;
            vec![FlowCommand::SetShapeGroups(vec![ShapeGroup::from_shape_ids("900", "one", &[id(0), id(1)]), ShapeGroup::from_shape_ids("901", "two", &[id(2), id(3)])])]
        }),
        DOCUMENT,
    );
    assert_eq!(regrouped.iter().map(|d| (d.pictures.clone(), d.names.clone())).collect::<Vec<_>>(), [(vec![1], vec!["photo 11".to_string(), "box 12".into()]), (vec![2], vec!["photo 14".to_string(), "box 15".into()])]);

    // The order of the members changed, the rectangle over all.
    let reordered = drawings(
        &edited_in(&bytes, 0, |_, groups| {
            let mut group = groups[0].clone();
            let rectangle = group.children.remove(1);
            assert!(matches!(rectangle, GroupMember::Shape(_)));
            group.children.push(rectangle);
            vec![FlowCommand::SetShapeGroups(vec![group])]
        }),
        DOCUMENT,
    );
    assert_eq!((reordered.len(), &reordered[0].pictures), (1, &vec![1, 2]));
    assert_eq!(reordered[0].names, ["photo 11", "inner", "photo 14", "box 15", "box 12"]);
}

/// The front and the way the text goes round it are the group's: given to a member, all of it has them.
#[test]
fn a_wrap_given_to_a_member_is_the_groups() {
    let bytes = docx(&[group(10, false)], false);
    let made = as_made(&bytes, DOCUMENT);
    let saved = edited(&bytes, RECTANGLE, |at, s| {
        let mut anchor = s.floating.clone().unwrap();
        (anchor.wrap, anchor.relative_height) = ("none".into(), 99);
        FlowCommand::SetPictureFloating { at, anchor: Some(anchor) }
    });
    assert_eq!(drawings(&saved, DOCUMENT), [Drawn { wrap: Some("wrapNone".into()), ..made }]);
    let xml = String::from_utf8(Package::open(saved).unwrap().read(DOCUMENT).unwrap()).unwrap();
    assert!(xml.contains(r#"relativeHeight="99""#));
}

/// Two groups whose members have the same numbers, as a copied paragraph has: a change of one is not one of the other.
#[test]
fn groups_with_the_same_numbers_are_told_apart() {
    let bytes = docx(&[group(10, false), group(10, true)], false);
    let made = drawings(&bytes, DOCUMENT);
    for nth in [0, 1] {
        let saved = edited_in(&bytes, nth, |all, _| vec![FlowCommand::SetShapeStyle { at: all[1].0, fill: RED, line: None }]);
        let mut expected = made.clone();
        expected[nth].fallback = false;
        assert_eq!(drawings(&saved, DOCUMENT), expected);
        let read = ibis_formats::open(saved).unwrap();
        let red = |nth: usize| shapes(&read.presentation, nth).iter().filter(|(_, s)| matches!(&s.kind, ShapeKind::Auto(a) if a.fill == ibis_doc_model::Fill::Solid(Color::opaque(Rgb(0xFF0000))))).count();
        assert_eq!([red(0), red(1)], if nth == 0 { [1, 0] } else { [0, 1] });
    }
}

/// A canvas and a text box have drawings in them: a change of the outer one leaves the sizes of the inner ones.
#[test]
fn the_drawings_in_a_drawing_keep_their_sizes() {
    let holder = |inner: &str| {
        format!(
            r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="2000000" cy="800000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="50" name="outer"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="{inner}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
        )
    };
    let canvas = holder(&format!(
        r#"http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"><wpc:wpc xmlns:wpc="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"><wpc:bg/><wpc:whole/>{}{}</wpc:wpc>"#,
        rectangle(51, 0, 0),
        rectangle(52, 300_000, 100_000)
    ));
    let photo = holder(&format!(r#"http://schemas.openxmlformats.org/drawingml/2006/picture">{}"#, picture(53, "rId8", 0, 0))).replace("2000000", "200000").replace("800000", "200000");
    let text_box = holder(&format!(
        r#"http://schemas.microsoft.com/office/word/2010/wordprocessingShape">{}"#,
        rectangle(54, 0, 0).replace(r#"<a:ext cx="200000" cy="200000"/>"#, r#"<a:ext cx="2000000" cy="800000"/>"#).replace("<w:r><w:t>old</w:t></w:r>", &format!("{photo}<w:r><w:t>old</w:t></w:r>"))
    ));
    let inner_sizes = |bytes: &[u8]| {
        let xml = String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(DOCUMENT).unwrap()).unwrap();
        (xml.matches(r#"cx="200000" cy="200000""#).count(), xml.matches(r#"cx="1000000" cy="800000""#).count())
    };
    // Of the canvas one shape's size is changed, not the canvas's (K0395); of the box that of the drawing and that of its shape.
    for (drawing, inner, left, outer) in [(canvas, 2, 1, 1), (text_box, 2, 2, 2)] {
        let bytes = docx(&[drawing], false);
        assert_eq!(inner_sizes(&bytes), (inner, 0));
        let filled = edited(&bytes, 2, |at, _| FlowCommand::SetShapeStyle { at, fill: RED, line: None });
        assert_eq!(inner_sizes(&filled), (inner, 0));
        let sized = edited(&bytes, 2, |at, _| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(1_000_000, 800_000)), offset: None });
        assert_eq!(inner_sizes(&sized), (left, outer));
    }
}

/// The pictures in a text box, one or two, in the line of text or floating, whatever is done to the box: its fill, line, size, turn, place and wrap.
#[test]
fn the_pictures_in_a_text_box_are_left_alone() {
    let inline = r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#;
    let holder = |id: u32, open: &str, size: (i64, i64), wrap: &str, inner: &str, close: &str| {
        format!(
            r#"<w:r><w:drawing>{open}<wp:extent cx="{}" cy="{}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{id}" name="of {id}"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="{inner}</a:graphicData></a:graphic>{close}</w:drawing></w:r>"#,
            size.0, size.1
        )
    };
    let photo = |id: u32, rel: &str| holder(id, inline, (200_000, 200_000), "", &format!(r#"http://schemas.openxmlformats.org/drawingml/2006/picture">{}"#, picture(id, rel, 0, 0)), "</wp:inline>");
    let photos = [photo(61, "rId8"), photo(62, "rId9")];
    let anchor = r#"<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>500000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>900000</wp:posOffset></wp:positionV>"#;
    let mut tried = 0;
    for count in [1, 2] {
        let inner = photos[..count].concat();
        let shape = rectangle(60, 0, 0).replace(r#"<a:ext cx="200000" cy="200000"/>"#, r#"<a:ext cx="2000000" cy="800000"/>"#).replace("<w:r><w:t>old</w:t></w:r>", &format!("{inner}<w:r><w:t>old</w:t></w:r>"));
        let shape = format!(r#"http://schemas.microsoft.com/office/word/2010/wordprocessingShape">{shape}"#);
        for floating in [false, true] {
            let (open, wrap, close) = if floating { (anchor, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "</wp:anchor>") } else { (inline, "", "</wp:inline>") };
            let bytes = docx(&[holder(60, open, (2_000_000, 800_000), wrap, &shape, close)], false);
            let mut commands: Vec<Box<dyn Fn(FlowPos) -> FlowCommand>> = vec![
                Box::new(|at| FlowCommand::SetShapeStyle { at, fill: RED, line: None }),
                Box::new(|at| FlowCommand::SetShapeStyle { at, fill: None, line: Some(None) }),
                Box::new(|at| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(1_000_000, 500_000)), offset: None }),
                Box::new(|at| FlowCommand::SetShapeRotation { at, rotation: 2_700_000 }),
            ];
            if floating {
                commands.push(Box::new(|at| FlowCommand::SetShapeGeometry { at, size: None, offset: Some((700_000, 1_000_000)) }));
                // (A box in the line of text is given no wrap: the command is for one that floats.)
                commands.push(Box::new(|at| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::TopAndBottom }));
                commands.push(Box::new(|at| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::BehindText }));
            }
            for (i, command) in commands.iter().enumerate() {
                let saved = edited(&bytes, 2, |at, _| command(at));
                let xml = String::from_utf8(Package::open(saved).unwrap().read(DOCUMENT).unwrap()).unwrap();
                // Each picture as it was, its drawing whole.
                for photo in &photos[..count] {
                    assert_eq!(xml.matches(photo.as_str()).count(), 1, "command {i}, {count} pictures, floating {floating}");
                }
                assert_eq!(xml.matches("<w:drawing").count(), 1 + count);
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 22);
}

/// A chart in a group cannot be saved: the command is refused, so there is no document that cannot be kept.
#[test]
fn a_chart_is_not_put_in_a_group() {
    let bytes = docx(&[own_photo(20, "rId8", "a", false), own_photo(30, "rId9", "b", false)], false);
    let opened = ibis_formats::open(bytes).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let ids = [0, 1].map(|i| shapes(document.presentation(), i)[0].1.id);
    let at = shapes(document.presentation(), 0)[0].0;
    let chart = Shape::new(ibis_doc_model::ShapeId(9001), ibis_doc_model::EmuRect::new(0, 0, 300_000, 200_000), ibis_doc_model::ShapeKind::Chart(Box::new(ibis_doc_model::Chart::empty())));
    document.execute(vec![Command::Flow(FlowCommand::InsertField { at: FlowPos { offset: 0, ..at }, kind: FlowRunKind::Shape(Box::new(chart.clone())) })]).unwrap();
    let group = |ids: &[ibis_doc_model::ShapeId]| vec![Command::Flow(FlowCommand::SetShapeGroups(vec![ShapeGroup::from_shape_ids("900", "one", ids)]))];
    assert!(document.execute(group(&[ids[0], chart.id])).is_err());
    assert!(flow(document.presentation()).shape_groups.is_empty());
    document.execute(group(&ids)).unwrap();
    assert_eq!(flow(document.presentation()).shape_groups.len(), 1);
}

/// A shape filled with a picture, put in from elsewhere: the picture is of the part it is written in.
#[test]
fn a_new_shapes_picture_fill_is_saved() {
    use ibis_doc_model::{AutoShape, Fill, Geometry, MediaFormat, ShapeId};
    let bytes = docx(&[own_photo(20, "rId8", "a", false)], false);
    let opened = ibis_formats::open(bytes).unwrap();
    // Of any kind: one that is not known is not a reason to refuse the save.
    for (format, data) in [(MediaFormat::Png, None), (MediaFormat::Other, Some(b"not known".as_slice())), (MediaFormat::Webp, Some(b"RIFF1234WEBP but no more".as_slice()))] {
        let mut presentation = opened.presentation.clone();
        let mut file = presentation.media[0].clone();
        file.id = ibis_doc_model::MediaId(presentation.media.iter().map(|m| m.id.0).max().unwrap() + 1);
        (file.format, file.data) = (format, data.map_or(file.data.clone(), |d| d.into()));
        presentation.media.push(file.clone());
        let mut document = Document::new(presentation);
        let (at, photo) = shapes(document.presentation(), 0).remove(0);
        let auto = AutoShape::new(Geometry::Rect, Fill::Image(file.id), None);
        let shape = Shape { floating: photo.floating.clone(), ..Shape::new(ShapeId(9001), photo.frame, ShapeKind::Auto(auto)) };
        document.execute(vec![Command::Flow(FlowCommand::InsertField { at: FlowPos { offset: 0, ..at }, kind: FlowRunKind::Shape(Box::new(shape)) })]).unwrap();
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
        let xml = String::from_utf8(Package::open(saved.clone()).unwrap().read(DOCUMENT).unwrap()).unwrap();
        assert!(xml.split("</wps:wsp>").next().unwrap().contains("<a:blipFill>"), "{format:?}");
        // (A shape filled with a picture that is a drawing of its own is read as the picture.)
        let again = ibis_formats::open(saved).unwrap();
        let ShapeKind::Picture(ibis_doc_model::Picture { media: id, .. }) = shapes(&again.presentation, 0).remove(0).1.kind else { panic!("{format:?}: a picture") };
        assert_eq!(again.presentation.media.iter().find(|m| m.id == id).expect("its file").data, file.data, "{format:?}");
    }
}

/// A canvas with a shape, a picture and a group in it (a shape and a picture), its number 1, as small as the ones the reader gives.
fn canvas_with_a_group() -> String {
    group(1, false)
        .replacen("<wpg:wgp>", &format!(r#"<wpc:wpc xmlns:wpc="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"><wpc:bg/><wpc:whole/>{}{}<wpg:wgp>"#, rectangle(61, 0, 0), picture(62, "rId8", 0, 0)), 1)
        .replacen("</wpg:wgp>", "</wpg:wgp></wpc:wpc>", 1)
        .replace("wordprocessingGroup\"", "wordprocessingCanvas\"")
}

#[test]
fn a_canvas_keeps_what_is_beside_its_changed_group() {
    for in_header in [false, true] {
        let part = if in_header { HEADER } else { DOCUMENT };
        let bytes = docx(&[canvas_with_a_group()], in_header);
        let made = Drawn { fallback: false, ..drawings(&bytes, part).remove(0) };
        assert_eq!(made.pictures, [1, 1, 2]);
        let of_all = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation, 0);
        // K0395: what is beside the group is read too, each where the canvas has it (from its corner, no scale); the group is one of its members.
        let placed: Vec<[i64; 4]> = of_all.iter().map(|(_, s)| [s.frame.x - of_all[0].1.frame.x, s.frame.y - of_all[0].1.frame.y, s.frame.width, s.frame.height]).collect();
        assert_eq!(placed[..2], [[0, 0, 200_000, 200_000]; 2]);
        assert_eq!(of_all.len(), 6, "all the members of the canvas are read: {placed:?}");
        assert_eq!(placed[3], [600_000, 200_000, 400_000, 400_000], "those of the group in the group's scale");
        let (box_beside, picture_beside) = (2, 3);
        for offset in [box_beside, RECTANGLE + 2, INNER_RECTANGLE + 2] {
            let filled = edited(&bytes, offset, |at, _| FlowCommand::SetShapeStyle { at, fill: RED, line: None });
            assert_eq!(drawings(&filled, part), [made.clone()]);
            // The canvas is as large, however large a shape in it is.
            let sized = edited(&bytes, offset, |at, _| FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(3_000_000, 300_000)), offset: None });
            assert_eq!(drawings(&sized, part), [made.clone()]);
        }
        // One deleted takes only itself: the rest of the canvas is there, and is read again.
        for (offset, pictures) in [(picture_beside, vec![1, 2]), (FIRST_PICTURE + 2, vec![1, 2]), (box_beside, vec![1, 1, 2])] {
            let saved = edited(&bytes, offset, |at, _| FlowCommand::Delete { from: at, to: FlowPos { offset: at.offset + 1, ..at } });
            let now = drawings(&saved, part);
            assert_eq!((now.len(), &now[0].pictures, now[0].extent), (1, &pictures, made.extent));
            assert_eq!(shapes(&ibis_formats::open(saved).unwrap().presentation, 0).len(), 5);
        }
    }
}

/// K0395: a canvas with no group in it: its shapes and pictures are all read, a change of one is saved in its own element, and a picture put in the line of text leaves the
/// rest where it was.
#[test]
fn a_canvas_without_a_group_is_read_whole() {
    let mut canvas = canvas_with_a_group();
    let (from, to) = (canvas.find("<wpg:wgp>").unwrap(), canvas.find("</wpg:wgp>").unwrap() + "</wpg:wgp>".len());
    canvas.replace_range(from..to, &picture(63, "rId9", 300_000, 100_000));
    for in_header in [false, true] {
        let part = if in_header { HEADER } else { DOCUMENT };
        let bytes = docx(&[canvas.clone()], in_header);
        let made = Drawn { fallback: false, ..drawings(&bytes, part).remove(0) };
        let kinds = |bytes: &[u8]| shapes(&ibis_formats::open(bytes.to_vec()).unwrap().presentation, 0).into_iter().map(|(_, s)| matches!(s.kind, ShapeKind::Picture(_))).collect::<Vec<_>>();
        assert_eq!(kinds(&bytes), [false, true, true]);
        let text = edited(&bytes, 2, |at, _| FlowCommand::SetShapeText { at, text: "new".into() });
        assert_eq!(drawings(&text, part), [made.clone()]);
        let read = shapes(&ibis_formats::open(text).unwrap().presentation, 0);
        assert_eq!(read[0].1.text_body().unwrap().text(), "new");
        // The wrap of one is the canvas's.
        let square = drawings(&edited(&bytes, 4, |at, _| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::TopAndBottom }), part);
        assert_eq!(square, [Drawn { wrap: Some("wrapTopAndBottom".into()), ..made.clone() }]);
        let inline = edited(&bytes, 4, |at, _| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline });
        let mut now = drawings(&inline, part);
        now.sort_by_key(|d| d.holder.clone());
        assert_eq!(now.iter().map(|d| (d.holder.as_str(), d.pictures.clone())).collect::<Vec<_>>(), [("anchor", vec![1]), ("inline", vec![2])]);
        assert_eq!(kinds(&inline), [false, true], "the two that float");
        let again = ibis_formats::open(inline).unwrap();
        let f = flow(&again.presentation);
        let in_line = |b: &Block| matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })));
        assert_eq!(f.body.iter().chain(&f.header).filter(|b| in_line(b)).count(), 1, "the one in the line of text");
    }
}

/// K0391: a canvas of ink alone (its old form is a picture of the ink) is read as the first of those pictures. Put in the line of text, wrapped another way and made to float again, it is the canvas that is, with
/// all that is in it.
#[test]
fn a_canvas_read_as_a_picture_is_put_in_the_line_of_text_whole() {
    let mut canvas = canvas_with_a_group();
    let (from, to) = (canvas.find("<wpg:wgp>").unwrap(), canvas.find("</wpg:wgp>").unwrap() + "</wpg:wgp>".len());
    let ink = |picture: &str| {
        format!(r#"<mc:AlternateContent><mc:Choice Requires="wpi"><w14:contentPart xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:wpi="http://schemas.microsoft.com/office/word/2010/wordprocessingInk" bwMode="auto"/></mc:Choice><mc:Fallback>{picture}</mc:Fallback></mc:AlternateContent>"#)
    };
    canvas.replace_range(from..to, &(ink(&picture(62, "rId8", 0, 0)) + &ink(&picture(63, "rId9", 0, 0))));
    canvas = canvas.replacen(&(rectangle(61, 0, 0) + &picture(62, "rId8", 0, 0)), "", 1);
    for in_header in [false, true] {
        let part = if in_header { HEADER } else { DOCUMENT };
        let bytes = docx(&[canvas.clone()], in_header);
        let made = drawings(&bytes, part).remove(0);
        assert_eq!((made.holder.as_str(), &made.pictures, made.names.len()), ("anchor", &vec![1, 2], 2));
        let read = shapes(&ibis_formats::open(bytes.clone()).unwrap().presentation, 0);
        assert!(matches!(&read[..], [(_, shape)] if matches!(shape.kind, ShapeKind::Picture(_))), "it is read as a picture");
        let at = read[0].0;
        let inside = |d: &Drawn| (d.extent, d.pictures.clone(), d.names.clone(), d.alt.clone());

        let above = drawings(&edited(&bytes, at.offset, |at, _| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::TopAndBottom }), part);
        assert_eq!((above.len(), above[0].holder.as_str(), above[0].wrap.as_deref(), above[0].fallback), (1, "anchor", Some("wrapTopAndBottom"), false));
        assert_eq!((inside(&above[0]), &above[0].places), (inside(&made), &made.places));

        let inline = edited(&bytes, at.offset, |at, _| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline });
        let now = drawings(&inline, part);
        assert_eq!((now.len(), now[0].holder.as_str(), &now[0].wrap, now[0].places.len(), now[0].fallback), (1, "inline", &None, 0, false));
        assert_eq!(inside(&now[0]), inside(&made));

        // Read again it is in the line, and floats again where it is told to.
        let again = ibis_formats::open(inline).unwrap();
        let mut document = Document::new(again.presentation.clone());
        document.execute(vec![Command::Flow(FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::TopAndBottom })]).unwrap();
        let floating = drawings(&again.source.save(document.presentation(), SaveOptions::default()).unwrap(), part);
        assert_eq!((floating.len(), floating[0].holder.as_str(), floating[0].wrap.as_deref()), (1, "anchor", Some("wrapTopAndBottom")));
        assert_eq!(inside(&floating[0]), inside(&made));

        // Only the text beside it changed: the canvas is as it was, its old form too.
        let typed = edited_in(&bytes, 0, |all, _| vec![FlowCommand::Delete { from: FlowPos { offset: 0, ..all[0].0 }, to: FlowPos { offset: 1, ..all[0].0 } }]);
        assert_eq!(drawings(&typed, part), [made.clone()]);
    }
}

/// A picture of a group put in the line of text leaves the group; a shape of one takes the group with it.
#[test]
fn a_member_put_in_the_line_of_text() {
    use ibis_doc_model::PictureWrapType;
    let bytes = docx(&[group(10, false)], false);
    let made = as_made(&bytes, DOCUMENT);
    for (at, left) in [(FIRST_PICTURE, 2), (INNER_PICTURE, 1)] {
        let mut now = drawings(&edited(&bytes, at, |at, _| FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline }), DOCUMENT);
        now.sort_by_key(|d| d.holder.clone());
        assert_eq!(now.iter().map(|d| (d.holder.as_str(), d.pictures.clone())).collect::<Vec<_>>(), [("anchor", vec![left]), ("inline", vec![3 - left])]);
        assert_eq!(now[1].extent, (400_000, 400_000));
    }
    let saved = edited(&bytes, RECTANGLE, |at, _| FlowCommand::SetPictureFloating { at, anchor: None });
    let now = drawings(&saved, DOCUMENT);
    assert_eq!((now.len(), now[0].holder.as_str(), &now[0].pictures, &now[0].names), (1, "inline", &made.pictures, &made.names));
}

/// A picture of `file` in a drawing of its own; `mark` (`bwMode`, not read) tells it from the others of the same file.
fn own_photo(id: u32, rel: &str, mark: &str, inline: bool) -> String {
    let element = picture(id, rel, 0, 0).replacen("<pic:spPr>", &format!(r#"<pic:spPr bwMode="{mark}">"#), 1);
    let whole = group(id, inline);
    let (head, tail) = (whole.find("<w:drawing>").unwrap(), whole.find("</w:drawing>").unwrap());
    let drawing = &whole[head..tail];
    let (from, to) = (drawing.find("<wpg:wgp>").unwrap(), drawing.find("</wpg:wgp>").unwrap() + "</wpg:wgp>".len());
    format!("<w:r>{}{element}{}</w:drawing></w:r>", &drawing[..from], &drawing[to..])
        .replace("http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", "http://schemas.openxmlformats.org/drawingml/2006/picture")
        .replace(r#"cx="2000000" cy="800000""#, r#"cx="200000" cy="200000""#)
}

/// The marks of the pictures of `part`, in order.
fn marks(bytes: &[u8], part: &str) -> Vec<String> {
    let xml = String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(part).unwrap()).unwrap();
    xml.split("bwMode=\"").skip(1).map(|s| s.split('"').next().unwrap().to_string()).collect()
}

/// A picture whose file is in the document elsewhere too (a logo; one in a group): what is changed is written in its own element, not in a copy of another of that file, and
/// the file saved is the same every time.
#[test]
fn a_picture_is_written_from_its_own_element() {
    use ibis_doc_model::PictureWrapType;
    let mixed = |inline: bool| {
        vec![
            group(10, false),
            own_photo(30, "rId8", "gray", inline),
            group(40, false),
            // Two of one file in one paragraph.
            own_photo(50, "rId8", "ltGray", inline) + &own_photo(51, "rId8", "invGray", inline),
            own_photo(60, "rId8", "black", !inline),
        ]
    };
    for (inline, in_header) in [(false, false), (true, false), (false, true), (true, true)] {
        let part = if in_header { HEADER } else { DOCUMENT };
        let bytes = docx(&mixed(inline), in_header);
        let before = drawings(&bytes, part);
        let order = marks(&bytes, part);
        assert_eq!(order, ["gray", "ltGray", "invGray", "black"]);
        // The paragraph of the first picture, and each of the two of the other paragraph (their offsets).
        for (text, offset, nth) in [(1, 2, 1), (3, 2, 3), (3, 3, 4)] {
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let f = flow(&opened.presentation);
            let para = f.body.iter().chain(&f.header).filter_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Shape(_) | FlowRunKind::Picture { .. })).then_some(p.id) } else { None }).nth(text).unwrap();
            let at = FlowPos { para, offset };
            let sized = if inline { FlowCommand::SetPictureSize { at, size: EmuSize::new(300_000, 300_000) } } else { FlowCommand::SetShapeGeometry { at, size: Some(EmuSize::new(300_000, 300_000)), offset: None } };
            for (command, wrap, side) in [
                (FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::TopAndBottom }, Some("wrapTopAndBottom"), 200_000),
                (FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline }, None, 200_000),
                (sized, before[nth].wrap.as_deref(), 300_000),
            ] {
                let mut document = Document::new(opened.presentation.clone());
                document.execute(vec![Command::Flow(command)]).unwrap();
                let save = || opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
                let saved = save();
                for _ in 0..12 {
                    assert!(save() == saved, "the same every time");
                }
                assert_eq!(marks(&saved, part), order, "each picture from its own element");
                let now = drawings(&saved, part);
                assert_eq!(now.len(), before.len());
                assert_eq!((now[nth].wrap.as_deref(), now[nth].extent, &now[nth].pictures), (wrap, (side, side), &vec![1]));
                for (i, (was, now)) in before.iter().zip(&now).enumerate() {
                    if i != nth {
                        assert_eq!(was, now, "the others are as they were");
                    }
                }
            }
        }
    }
}

/// A document with a picture in its body ("gray", image1) and one in its header ("black", of the relationship `header`: "rId8" is the same file, "rId9" another).
fn in_body_and_header(header: &str) -> Vec<u8> {
    let mut package = Package::open(docx(&[own_photo(30, "rId8", "gray", true)], false)).unwrap();
    let header = Package::open(docx(&[own_photo(31, header, "black", true)], true)).unwrap().read(HEADER).unwrap();
    package.set_bytes(HEADER, header);
    package.save(ibis_ooxml::SaveOptions::default()).unwrap()
}

/// A picture whose file is in the header and in the body, given a wrap: about half of the saves were refused ("a picture of another part").
#[test]
fn the_wrap_of_a_picture_in_the_header_too_is_saved_every_time() {
    wrapped_every_time(&in_body_and_header("rId8"), 1);
}

/// The same with a picture of its own in each: these were always saved.
#[test]
fn the_wrap_of_a_picture_with_another_in_the_header_is_saved_every_time() {
    wrapped_every_time(&in_body_and_header("rId9"), 2);
}

/// Each picture of `bytes` given a wrap and saved, over and over: from its own element, of its own file (`header`: which one the header's is), with the other part as it was.
fn wrapped_every_time(bytes: &[u8], header: u8) {
    for (part, mark, other, file) in [(DOCUMENT, "gray", HEADER, 1), (HEADER, "black", DOCUMENT, header)] {
        let mut first: Option<Vec<u8>> = None;
        for _ in 0..24 {
            let opened = ibis_formats::open(bytes.to_vec()).unwrap();
            let f = flow(&opened.presentation);
            let at = (if part == HEADER { &f.header } else { &f.body })
                .iter()
                .find_map(|b| {
                    let Block::Paragraph(p) = b else { return None };
                    let i = p.runs.iter().position(|r| matches!(r.kind, FlowRunKind::Picture { .. }))?;
                    Some(FlowPos { para: p.id, offset: p.runs[..i].iter().map(|r| r.len()).sum() })
                })
                .unwrap();
            let mut document = Document::new(opened.presentation.clone());
            document.execute(vec![Command::Flow(FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Square })]).unwrap();
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            assert_eq!(marks(&saved, part), [mark]);
            let now = drawings(&saved, part).remove(0);
            assert_eq!((now.wrap.as_deref(), &now.pictures), (Some("wrapSquare"), &vec![file]));
            assert_eq!(drawings(&saved, other), drawings(bytes, other), "the other part is as it was");
            assert!(*first.get_or_insert_with(|| saved.clone()) == saved, "the same every time");
        }
    }
}

/// A picture whose file is in the header and in the body: a copy of it is made from the one of the same part.
#[test]
fn a_copy_of_a_picture_is_made_in_its_part() {
    let bytes = in_body_and_header("rId8");
    for (part, mark) in [(DOCUMENT, "gray"), (HEADER, "black")] {
        for _ in 0..12 {
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let f = flow(&opened.presentation);
            let blocks = if part == HEADER { &f.header } else { &f.body };
            let (para, media, size) = blocks
                .iter()
                .find_map(|b| {
                    let Block::Paragraph(p) = b else { return None };
                    p.runs.iter().find_map(|r| if let FlowRunKind::Picture { media, size, .. } = &r.kind { Some((p.id, *media, *size)) } else { None })
                })
                .unwrap();
            let mut document = Document::new(opened.presentation.clone());
            document.execute(vec![Command::Flow(FlowCommand::InsertPicture { at: FlowPos { para, offset: 0 }, media, size })]).unwrap();
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            assert_eq!(marks(&saved, part), [mark, mark]);
        }
    }
}

/// The `w:del` of a part, each as the names of the members of the drawings in it and its text.
fn deleted(bytes: &[u8], part: &str) -> Vec<(Vec<String>, String)> {
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read(part).unwrap()).unwrap();
    let is = |n: NodeId, name: &str| doc.is_element(n) && doc.local_name(n) == name;
    let all = doc.descendants(doc.root_element().unwrap());
    all.into_iter()
        .filter(|&n| is(n, "del"))
        .map(|n| {
            let below = doc.descendants(n);
            (below.iter().filter(|&&n| is(n, "cNvPr")).map(|&n| doc.attr(n, "name").unwrap().to_string()).collect(), below.iter().filter(|&&n| is(n, "delText")).map(|&n| doc.text(n)).collect())
        })
        .collect()
}

fn track_delete(from: FlowPos, to: usize) -> FlowCommand {
    FlowCommand::TrackDelete { from, to: FlowPos { offset: to, ..from }, author: "A".into(), date: "2026-12-24T00:00:00Z".into() }
}

/// K0408: a group is one run of the file, so a tracked deletion is of all of it or of none. (With the first shape deleted the whole group was in the `w:del`; with another, nothing was.)
#[test]
fn a_tracked_deletion_takes_a_group_whole_or_not_at_all() {
    for (bytes, part) in cases() {
        let made = drawings(&bytes, part);
        let names = made[0].names.clone();
        // All of it.
        let saved = edited_in(&bytes, 0, |all, _| vec![track_delete(all[0].0, INNER_RECTANGLE + 1)]);
        assert_eq!(deleted(&saved, part), [(names.clone(), String::new())]);
        assert_eq!(drawings(&saved, part), made, "the group itself is as it was");
        // Some of it, with the text before it: the text only.
        for to in [FIRST_PICTURE + 1, INNER_RECTANGLE] {
            let saved = edited_in(&bytes, 0, |all, _| vec![track_delete(FlowPos { offset: 1, ..all[0].0 }, to)]);
            assert_eq!(deleted(&saved, part), [(vec![], "b".to_string())], "to {to}");
            assert_eq!(drawings(&saved, part), made);
        }
        // One of it only: nothing.
        for offset in FIRST_PICTURE..=INNER_RECTANGLE {
            let saved = edited(&bytes, offset, |at, _| track_delete(at, at.offset + 1));
            assert_eq!(deleted(&saved, part), [], "offset {offset}");
            assert_eq!(drawings(&saved, part), made);
        }
    }
}

/// K0408: accepting or rejecting the deletion of a group by a range with one of its shapes is of the whole group.
#[test]
fn the_change_of_a_group_is_settled_whole() {
    let bytes = docx(&[group(10, false)], false);
    let tracked = edited_in(&bytes, 0, |all, _| vec![track_delete(all[0].0, INNER_RECTANGLE + 1)]);
    for accept in [true, false] {
        for offset in FIRST_PICTURE..=INNER_RECTANGLE {
            let opened = ibis_formats::open(tracked.clone()).unwrap();
            let mut document = Document::new(opened.presentation.clone());
            let at = shapes(document.presentation(), 0)[0].0;
            let range = (FlowPos { offset, ..at }, FlowPos { offset: offset + 1, ..at });
            let commands = ibis_doc_model::flow_command::resolve_revisions(flow(document.presentation()), Some(range), accept);
            document.execute(commands.into_iter().map(Command::Flow).collect()).unwrap();
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            assert_eq!(deleted(&saved, DOCUMENT), [], "accept {accept}, offset {offset}");
            assert_eq!(drawings(&saved, DOCUMENT), if accept { vec![] } else { drawings(&bytes, DOCUMENT) }, "accept {accept}, offset {offset}");
        }
    }
}
