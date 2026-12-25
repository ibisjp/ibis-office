// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The shape a picture of a document is cut to (`pic:spPr`'s `prstGeom` or `custGeom`) stays in the file as it was, its adjust values and all, whatever else is edited; cut to another, the
//! picture has that one and no other. A picture in the line of text and a floating one.

use ibis_doc_model::{Block, Command, Document, EmuSize, FlowCommand, FlowPos, FlowRunKind, Geometry, PictureLook, Presentation, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{Package, XmlDocument};

/// A PNG of one pixel.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
/// A callout with its tail moved, a rounded rectangle with its corners changed, and a triangle drawn by hand, with a handle's guide and a connection site (which are not read).
const SHAPES: [(&str, &str); 3] = [
    ("callout", r#"<a:prstGeom prst="wedgeRectCallout"><a:avLst><a:gd name="adj1" fmla="val 90000"/><a:gd name="adj2" fmla="val 110000"/></a:avLst></a:prstGeom>"#),
    ("rounded", r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 31000"/></a:avLst></a:prstGeom>"#),
    (
        "drawn",
        r#"<a:custGeom><a:avLst/><a:gdLst><a:gd name="mid" fmla="*/ w 1 2"/></a:gdLst><a:ahLst/><a:cxnLst><a:cxn ang="0"><a:pos x="mid" y="0"/></a:cxn></a:cxnLst><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="50" y="0"/></a:moveTo><a:lnTo><a:pt x="100" y="100"/></a:lnTo><a:lnTo><a:pt x="0" y="100"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>"#,
    ),
];

/// "ab", a picture cut to `geometry` and "cd" in a paragraph, and a paragraph of text after it.
fn docx(geometry: &str, inline: bool) -> Vec<u8> {
    let (open, wrap, close) = if inline {
        (r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#, "", "</wp:inline>")
    } else {
        (
            r#"<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="5" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>900000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>900000</wp:posOffset></wp:positionV>"#,
            r#"<wp:wrapSquare wrapText="bothSides"/>"#,
            "</wp:anchor>",
        )
    };
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body><w:p><w:r><w:t>ab</w:t></w:r><w:r><w:drawing>{open}<wp:extent cx="800000" cy="600000"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="1" name="photo"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="photo"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId8"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="800000" cy="600000"/></a:xfrm>{geometry}</pic:spPr></pic:pic></a:graphicData></a:graphic>{close}</w:drawing></w:r><w:r><w:t>cd</w:t></w:r></w:p><w:p><w:r><w:t>body</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut zip = Writer::new();
    for (name, data) in [
        (
            "[Content_Types].xml",
            br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.as_slice(),
        ),
        ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#),
        ("word/media/image1.png", PNG),
    ] {
        zip.add(name, EntryMeta::new(), data).unwrap();
    }
    zip.finish().unwrap()
}

/// The place of the picture, that of the text after its paragraph, and what the picture is cut to.
fn read(p: &Presentation) -> (FlowPos, FlowPos, Option<Geometry>) {
    let body = &p.flow.as_deref().unwrap().body;
    let (Block::Paragraph(first), Block::Paragraph(second)) = (&body[0], &body[1]) else { panic!("two paragraphs") };
    let geometry = first
        .runs
        .iter()
        .find_map(|r| match &r.kind {
            FlowRunKind::Picture { look, .. } => Some(look.geometry.clone()),
            FlowRunKind::Shape(s) => match &s.kind {
                ShapeKind::Picture(p) => Some(p.geometry.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("the picture");
    (FlowPos { para: first.id, offset: 2 }, FlowPos { para: second.id, offset: 2 }, geometry)
}

/// The geometries in the picture's `pic:spPr`, as the XML says.
fn written(bytes: &[u8]) -> String {
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read("word/document.xml").unwrap()).unwrap();
    let sp_pr = doc.descendants(doc.root_element().unwrap()).into_iter().find(|&n| doc.is_element(n) && doc.name(n) == "pic:spPr").expect("the picture");
    let mut said = String::new();
    for g in doc.elements(sp_pr).filter(|&n| doc.local_name(n).ends_with("Geom")) {
        for n in doc.descendants(g).into_iter().filter(|&n| doc.is_element(n)) {
            said += doc.local_name(n);
            for a in doc.attributes(n) {
                said += &format!(" {}={}", a.name, a.value);
            }
            said += "; ";
        }
    }
    said
}

/// Every shape, inline and floating, with the commands `edit` gives (from the picture's place, the text's, whether it is inline, its geometry) done and saved: what its geometry is then is
/// `want` (of the one it had).
fn check(edit: impl Fn(FlowPos, FlowPos, bool, Option<Geometry>) -> Vec<FlowCommand>, want: impl Fn(&str) -> String) {
    let mut faults = Vec::new();
    for inline in [true, false] {
        for (name, geometry) in SHAPES {
            let bytes = docx(geometry, inline);
            let opened = ibis_formats::open(bytes.clone()).unwrap();
            let (picture, text, cut) = read(&opened.presentation);
            let commands = edit(picture, text, inline, cut);
            let edited = !commands.is_empty();
            let mut document = Document::new(opened.presentation.clone());
            for c in commands {
                document.execute(vec![Command::Flow(c)]).unwrap();
            }
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            assert_eq!(saved != bytes, edited, "{name}, inline {inline}: something was edited, or nothing");
            let (got, want) = (written(&saved), want(&written(&bytes)));
            if got != want {
                faults.push(format!("{name}, inline {inline}: {got}\n  and not {want}"));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

fn as_it_was(own: &str) -> String {
    own.to_string()
}

#[test]
fn the_shape_is_read() {
    for inline in [true, false] {
        for (name, geometry) in SHAPES {
            let opened = ibis_formats::open(docx(geometry, inline)).unwrap();
            let cut = read(&opened.presentation).2;
            let right = match name {
                "callout" => matches!(&cut, Some(Geometry::Formula(f)) if f.preset.as_deref() == Some("wedgeRectCallout") && f.adjust.len() == 2),
                "rounded" => cut == Some(Geometry::RoundRect { radius: 31_000 }),
                _ => matches!(&cut, Some(Geometry::Formula(f)) if f.preset.is_none() && f.def.paths.len() == 1),
            };
            assert!(right, "{name}, inline {inline}: {cut:?}");
        }
    }
}

#[test]
fn saved_with_nothing_edited_it_stays() {
    check(|_, _, _, _| vec![], as_it_was);
}

#[test]
fn saved_with_the_text_of_another_paragraph_edited_it_stays() {
    check(|_, text, _, _| vec![FlowCommand::InsertText { at: text, text: "Z".into(), format: None }], as_it_was);
}

#[test]
fn saved_with_the_text_of_its_paragraph_edited_it_stays() {
    check(|picture, _, _, _| vec![FlowCommand::InsertText { at: FlowPos { offset: 1, ..picture }, text: "Z".into(), format: None }], as_it_was);
}

#[test]
fn saved_with_the_picture_resized_it_stays() {
    check(
        |at, _, inline, _| {
            let size = EmuSize::new(900_000, 500_000);
            vec![if inline { FlowCommand::SetPictureSize { at, size } } else { FlowCommand::SetShapeGeometry { at, size: Some(size), offset: None } }]
        },
        as_it_was,
    );
}

/// (An inline picture has no place of its own to move to: its text moves.)
#[test]
fn saved_with_the_picture_moved_it_stays() {
    check(
        |at, _, inline, _| {
            vec![if inline { FlowCommand::InsertText { at: FlowPos { offset: 0, ..at }, text: "Z".into(), format: None } } else { FlowCommand::SetShapeGeometry { at, size: None, offset: Some((1_200_000, 700_000)) } }]
        },
        as_it_was,
    );
}

#[test]
fn saved_with_the_picture_renamed_it_stays() {
    check(|at, _, _, geometry| vec![FlowCommand::SetPictureLook { at, look: PictureLook { name: "renamed".into(), geometry, ..Default::default() } }], as_it_was);
}

#[test]
fn cut_to_another_shape_it_has_that_one_only() {
    check(|at, _, _, _| vec![FlowCommand::SetPictureLook { at, look: PictureLook { name: "photo".into(), geometry: Some(Geometry::Ellipse), ..Default::default() } }], |_| "prstGeom prst=ellipse; avLst; ".to_string());
}
