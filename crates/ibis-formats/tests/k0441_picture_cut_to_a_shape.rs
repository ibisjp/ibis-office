// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0441: a picture cut to a shape (図形に合わせてトリミング) keeps the shape, its adjustments and its crop through reading, every edit and saving, wherever the picture is. Word does not open a file
//! whose picture has two shapes (`a:custGeom` and `a:prstGeom`; measured, `test/fixtures/k0441/`). Design: tasks/doc/test-design/K0441.md.
//! What is saved is left in `target/k0441/`, for `test/fixtures/k0441/word.ps1`.

use ibis_doc_model::{AltText, Block, Color, Command, Crop, Document, EmuSize, FlowCommand, FlowPos, FlowRunKind, Geometry, MediaId, PictureLook, PictureWrapType, Presentation, Rgb, ShapeKind, Stroke};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;
use ibis_ooxml::zip::{EntryMeta, Writer};

const DOCUMENT: &str = "word/document.xml";
const HEADER: &str = "word/header1.xml";
/// A picture of one pixel (two of them, told apart by a byte after the end).
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
const CROP: Crop = Crop { left: 10_000, top: 5_000, right: 20_000, bottom: 0 };
/// A triangle whose top follows its own adjustment.
const CUSTOM: &str = r#"<a:custGeom><a:avLst><a:gd name="adj" fmla="val 30000"/></a:avLst><a:gdLst><a:gd name="x1" fmla="*/ w adj 100000"/></a:gdLst><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path><a:moveTo><a:pt x="x1" y="t"/></a:moveTo><a:lnTo><a:pt x="r" y="b"/></a:lnTo><a:lnTo><a:pt x="l" y="b"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>"#;

#[derive(Clone, Debug, PartialEq)]
struct Cut {
    /// Empty: a shape of the file's own (`CUSTOM`).
    preset: String,
    adjust: Vec<(String, i64)>,
}

fn cut(preset: &str, adjust: &[(&str, i64)]) -> Cut {
    Cut { preset: preset.into(), adjust: adjust.iter().map(|(n, v)| (n.to_string(), *v)).collect() }
}

impl Cut {
    fn xml(&self) -> String {
        if self.preset.is_empty() {
            return CUSTOM.into();
        }
        let guides: String = self.adjust.iter().map(|(n, v)| format!(r#"<a:gd name="{n}" fmla="val {v}"/>"#)).collect();
        format!(r#"<a:prstGeom prst="{}"><a:avLst>{guides}</a:avLst></a:prstGeom>"#, self.preset)
    }
}

/// None, one, two and three adjustments; one past what the shape uses (a round corner of more than half a side); a shape of the file's own; the two that have a kind of their own in the model.
fn cuts() -> Vec<Cut> {
    vec![
        cut("rect", &[]),
        cut("ellipse", &[]),
        cut("snip2DiagRect", &[]),
        cut("roundRect", &[]),
        cut("roundRect", &[("adj", 40_000)]),
        cut("roundRect", &[("adj", 70_000)]),
        cut("trapezoid", &[("adj", 10_000)]),
        cut("hexagon", &[("adj", 10_000), ("vf", 115_470)]),
        cut("wedgeRectCallout", &[("adj1", -60_000), ("adj2", 90_000)]),
        cut("star5", &[("adj", 30_000), ("hf", 105_146), ("vf", 110_557)]),
        cut("", &[]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Inline,
    Floating,
    Cell,
    Header,
    Group,
}
const PLACES: [Place; 5] = [Place::Inline, Place::Floating, Place::Cell, Place::Header, Place::Group];

fn picture(id: usize, cut: &Cut, place: Place) -> String {
    let pic = format!(
        r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="photo {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{}"/><a:srcRect l="10000" t="5000" r="20000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1200000" cy="800000"/></a:xfrm>{}</pic:spPr></pic:pic>"#,
        if id % 2 == 1 { "rId8" } else { "rId9" },
        cut.xml()
    );
    let (uri, data) = if place == Place::Group {
        let rectangle = r#"<wps:wsp><wps:cNvPr id="900" name="box"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="1300000" y="0"/><a:ext cx="200000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp>"#;
        let group = format!(r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1500000" cy="800000"/><a:chOff x="0" y="0"/><a:chExt cx="1500000" cy="800000"/></a:xfrm></wpg:grpSpPr>{pic}{rectangle}</wpg:wgp>"#);
        ("http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", group)
    } else {
        ("http://schemas.openxmlformats.org/drawingml/2006/picture", pic)
    };
    let width = if place == Place::Group { 1_500_000 } else { 1_200_000 };
    let holder = |attributes: &str, before: &str, after: &str| {
        format!(r#"{attributes}>{before}<wp:extent cx="{width}" cy="800000"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{after}<wp:docPr id="{}" name="photo {id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{data}</a:graphicData></a:graphic>"#, id + 1000)
    };
    let drawing = if matches!(place, Place::Inline | Place::Cell) {
        format!("<wp:inline {}</wp:inline>", holder(r#"distT="0" distB="0" distL="0" distR="0""#, "", ""))
    } else {
        let at = r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>1000000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#;
        let attributes = format!(r#"distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{id}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1""#);
        format!("<wp:anchor {}</wp:anchor>", holder(&attributes, at, r#"<wp:wrapSquare wrapText="bothSides"/>"#))
    };
    let run = format!("<w:drawing>{drawing}</w:drawing>");
    if place == Place::Group { format!(r#"<w:r><mc:AlternateContent><mc:Choice Requires="wpg">{run}</mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>"#) } else { format!("<w:r>{run}</w:r>") }
}

/// A document of a paragraph "ab", picture, "cd" for each of `cuts`, and one with no picture.
fn docx(cuts: &[Cut], place: Place) -> Vec<u8> {
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup""#;
    let paragraphs: String = cuts.iter().enumerate().map(|(i, c)| format!("<w:p><w:r><w:t>ab</w:t></w:r>{}<w:r><w:t>cd</w:t></w:r></w:p>", picture(i + 1, c, place))).collect();
    let plain = "<w:p><w:r><w:t>plain</w:t></w:r></w:p>";
    let body = match place {
        Place::Header => plain.to_string(),
        Place::Cell => format!(r#"<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9000" w:type="dxa"/></w:tcPr>{paragraphs}</w:tc></w:tr></w:tbl>{plain}"#),
        _ => format!("{paragraphs}{plain}"),
    };
    let header = if place == Place::Header { paragraphs.as_str() } else { plain };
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

/// A picture as it is read: where, what it shows, and its look.
#[derive(Clone)]
struct Read {
    at: FlowPos,
    media: MediaId,
    look: PictureLook,
}

/// The pictures of the header and the body, in the order they are in.
fn pictures(p: &Presentation) -> Vec<Read> {
    fn walk(blocks: &[Block], out: &mut Vec<Read>) {
        for b in blocks {
            match b {
                Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, out)),
                Block::Paragraph(q) => {
                    let mut offset = 0;
                    for run in &q.runs {
                        let at = FlowPos::new(q.id, offset);
                        match &run.kind {
                            FlowRunKind::Picture { media, look, .. } => out.push(Read { at, media: *media, look: look.clone() }),
                            FlowRunKind::Shape(s) => {
                                if let ShapeKind::Picture(p) = &s.kind {
                                    let look = PictureLook {
                                        rotation: s.rotation,
                                        flip_h: s.flip_h,
                                        flip_v: s.flip_v,
                                        crop: p.crop,
                                        stroke: p.stroke.clone(),
                                        luminance: p.luminance,
                                        alt_text: p.alt_text.clone(),
                                        name: p.name.clone(),
                                        geometry: p.geometry.clone(),
                                        ..Default::default()
                                    };
                                    out.push(Read { at, media: p.media, look });
                                }
                            }
                            _ => {}
                        }
                        offset += run.len();
                    }
                }
            }
        }
    }
    let f = p.flow.as_deref().unwrap();
    let mut out = Vec::new();
    walk(&f.header, &mut out);
    walk(&f.body, &mut out);
    out
}

/// An element as text: its name, attributes and children (without the lists that hold nothing).
fn shown(n: roxmltree::Node) -> String {
    let attributes: Vec<String> = n.attributes().map(|a| format!("{}={}", a.name(), a.value())).collect();
    let inner: Vec<String> = n.children().filter(|c| c.is_element()).map(shown).filter(|c| !matches!(c.as_str(), "avLst()[]" | "gdLst()[]" | "ahLst()[]" | "cxnLst()[]")).collect();
    format!("{}({})[{}]", n.tag_name().name(), attributes.join(" "), inner.join(""))
}

/// The shape and the crop of each picture of the file. A picture has one shape, and what is in its `pic:spPr` is in the order of the schema, or Word does not open the file.
fn in_file(bytes: &[u8]) -> Vec<(String, String)> {
    const ORDER: [&[&str]; 8] = [&["xfrm"], &["custGeom", "prstGeom"], &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"], &["ln"], &["effectLst", "effectDag"], &["scene3d"], &["sp3d"], &["extLst"]];
    let package = Package::open(bytes.to_vec()).unwrap();
    let mut out = Vec::new();
    for part in [HEADER, DOCUMENT] {
        let xml = String::from_utf8(package.read(part).unwrap().to_vec()).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        for pic in doc.descendants().filter(|n| n.tag_name().name() == "pic") {
            let child = |n: roxmltree::Node<'_, '_>, name: &str| n.children().find(|c| c.tag_name().name() == name).map(|c| c.id());
            let properties = doc.get_node(child(pic, "spPr").unwrap()).unwrap();
            let places: Vec<usize> = properties.children().filter(|n| n.is_element()).map(|n| ORDER.iter().position(|o| o.contains(&n.tag_name().name())).unwrap()).collect();
            assert!(places.windows(2).all(|w| w[0] < w[1]), "picture {} of {part}: one of each, in the schema's order: {}", out.len() + 1, shown(properties));
            let shape = properties.children().find(|n| matches!(n.tag_name().name(), "custGeom" | "prstGeom")).map_or(String::new(), shown);
            let fill = doc.get_node(child(pic, "blipFill").unwrap()).unwrap();
            let crop = child(fill, "srcRect").map_or(String::new(), |n| shown(doc.get_node(n).unwrap()));
            out.push((shape, crop));
        }
    }
    out
}

/// The edit of a picture, given all of them.
type Edit = fn(&Read, &[Read]) -> FlowCommand;

fn changed(p: &Read, change: impl Fn(&mut PictureLook)) -> FlowCommand {
    let mut look = p.look.clone();
    change(&mut look);
    FlowCommand::SetPictureLook { at: p.at, look }
}

/// The edits of the picture itself, none of its shape: (name, the places it is for, the edit).
fn edits() -> Vec<(&'static str, &'static [Place], Edit)> {
    use Place::*;
    let all: [(&'static str, &'static [Place], Edit); 12] = [
        ("alt", &PLACES, |p, _| changed(p, |l| l.alt_text = AltText { title: String::new(), description: "a photo".into() })),
        ("turned", &PLACES, |p, _| changed(p, |l| l.rotation = 5_400_000)),
        ("flipped", &PLACES, |p, _| changed(p, |l| l.flip_h = true)),
        ("outlined", &PLACES, |p, _| changed(p, |l| l.stroke = Some(Stroke::solid(Color::opaque(Rgb(0xFF0000)), 25_400)))),
        ("brighter", &PLACES, |p, _| changed(p, |l| l.luminance = Some((20_000, 0)))),
        ("sized", &[Inline, Cell], |p, _| FlowCommand::SetPictureSize { at: p.at, size: EmuSize::new(600_000, 400_000) }),
        ("sized", &[Floating, Header, Group], |p, _| FlowCommand::SetShapeGeometry { at: p.at, size: Some(EmuSize::new(600_000, 400_000)), offset: None }),
        ("moved", &[Floating, Header], |p, _| FlowCommand::SetShapeGeometry { at: p.at, size: None, offset: Some((500_000, 100_000)) }),
        ("replaced", &PLACES, |p, all| FlowCommand::ReplacePicture { at: p.at, media: all.iter().find(|o| o.media != p.media).expect("another picture").media, size: None }),
        ("made-floating", &[Inline, Cell], |p, _| FlowCommand::SetPictureWrap { at: p.at, wrap: PictureWrapType::Square }),
        ("made-inline", &[Floating, Header], |p, _| FlowCommand::SetPictureWrap { at: p.at, wrap: PictureWrapType::Inline }),
        ("behind", &[Floating, Header], |p, _| FlowCommand::SetPictureWrap { at: p.at, wrap: PictureWrapType::BehindText }),
    ];
    all.to_vec()
}

/// `bytes` with `commands` done, saved (and left in `target/k0441/` as `name`). Undone, the save is `bytes`.
fn saved(bytes: &[u8], name: &str, commands: impl Fn(&[Read]) -> Vec<FlowCommand>) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let commands = commands(&pictures(document.presentation()));
    document.execute(commands.into_iter().map(Command::Flow).collect()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let out = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k0441");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.docx")), &out).unwrap();
    while document.can_undo() {
        document.undo();
    }
    assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "{name}: undone, the file is the one opened");
    out
}

fn name(place: Place, what: &str) -> String {
    format!("{place:?}-{what}").to_lowercase()
}

/// `geometry` is what `cut` says.
fn is_cut(geometry: Option<&Geometry>, cut: &Cut) -> bool {
    let value = |name: &str| cut.adjust.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
    match (geometry, cut.preset.as_str()) {
        (None | Some(Geometry::Rect), "rect") | (Some(Geometry::Ellipse), "ellipse") => true,
        // (Drawn at most half a side round; the number in the file is checked in what is saved.)
        (Some(Geometry::RoundRect { radius }), "roundRect") => i64::from(*radius).min(50_000) == value("adj").unwrap_or(16_667).min(50_000),
        (Some(Geometry::Formula(f)), preset) => {
            let adjust: Vec<(String, String)> = f.adjust.iter().map(|g| (g.name.clone(), g.formula.clone())).collect();
            let want: Vec<(String, String)> = cut.adjust.iter().map(|(n, v)| (n.clone(), format!("val {v}"))).collect();
            f.preset.as_deref().unwrap_or("") == preset && adjust == want && !f.def.paths.is_empty()
        }
        _ => false,
    }
}

#[test]
fn k0441_t01_the_shape_is_read_wherever_the_picture_is() {
    let mut wrong = Vec::new();
    for place in PLACES {
        let read = pictures(&ibis_formats::open(docx(&cuts(), place)).unwrap().presentation);
        assert_eq!(read.len(), cuts().len(), "{place:?}");
        for (r, c) in read.iter().zip(cuts()) {
            assert_eq!(r.look.crop, CROP, "{place:?} {c:?}");
            if !is_cut(r.look.geometry.as_ref(), &c) {
                wrong.push(format!("{place:?} {c:?}: {:?}", r.look.geometry.as_ref().map(|g| g.preset_name().unwrap_or("own").to_string())));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Nothing changed: the bytes of the file. (So before the fix too.)
#[test]
fn k0441_t02_saved_untouched_the_file_is_the_same() {
    for place in PLACES {
        let bytes = docx(&cuts(), place);
        assert!(saved(&bytes, &name(place, "untouched"), |_| Vec::new()) == bytes, "{place:?}");
    }
}

/// A text typed in the picture's own paragraph (before it), and in the plain one (the pictures' paragraphs are not touched): shape and crop as they were. (So before the fix too.)
#[test]
fn k0441_t03_a_text_typed_leaves_the_pictures_alone() {
    for place in PLACES {
        let bytes = docx(&cuts(), place);
        let made = in_file(&bytes);
        let text = |at| FlowCommand::InsertText { at, text: "Z".into(), format: None };
        let beside = saved(&bytes, &name(place, "typed-beside"), |all| all.iter().map(|p| text(FlowPos::new(p.at.para, 1))).collect());
        assert_eq!(in_file(&beside), made, "{place:?}: beside the picture");
        let plain = {
            let p = ibis_formats::open(bytes.clone()).unwrap().presentation;
            let Some(Block::Paragraph(q)) = p.flow.as_deref().unwrap().body.last().cloned() else { panic!("the plain paragraph") };
            q.id
        };
        let elsewhere = saved(&bytes, &name(place, "typed-elsewhere"), |_| vec![text(FlowPos::new(plain, 1))]);
        assert_eq!(in_file(&elsewhere), made, "{place:?}: in another paragraph");
    }
}

/// Every edit of the picture but the one of its shape: the shape with its adjustments, and the crop, as they were in the file, and read again as they were read.
#[test]
fn k0441_t04_an_edit_of_the_picture_keeps_its_shape() {
    let mut wrong = Vec::new();
    for place in PLACES {
        let bytes = docx(&cuts(), place);
        let made = in_file(&bytes);
        for (what, _, edit) in edits().into_iter().filter(|(_, places, _)| places.contains(&place)) {
            let out = saved(&bytes, &name(place, what), |all| all.iter().map(|p| edit(p, all)).collect());
            assert!(out != bytes, "{place:?} {what}: the edit is saved");
            let now = match std::panic::catch_unwind(|| in_file(&out)) {
                Ok(now) => now,
                Err(e) => {
                    wrong.push(format!("{place:?} {what}: {}", e.downcast_ref::<String>().cloned().unwrap_or_default()));
                    continue;
                }
            };
            for ((now, made), c) in now.iter().zip(&made).zip(cuts()) {
                if now != made {
                    wrong.push(format!("{place:?} {what} {c:?}:\n  {now:?}\n  was {made:?}"));
                }
            }
            for (r, c) in pictures(&ibis_formats::open(out).unwrap().presentation).iter().zip(cuts()) {
                if !is_cut(r.look.geometry.as_ref(), &c) || r.look.crop != CROP {
                    wrong.push(format!("{place:?} {what} {c:?}: read again as another"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

/// The crop changed: only the crop is another.
#[test]
fn k0441_t05_another_crop_keeps_the_shape() {
    for place in PLACES {
        let bytes = docx(&cuts(), place);
        let out = saved(&bytes, &name(place, "cropped"), |all| all.iter().map(|p| changed(p, |l| l.crop = Crop { left: 0, top: 0, right: 0, bottom: 30_000 })).collect());
        let want: Vec<_> = in_file(&bytes).into_iter().map(|(shape, _)| (shape, "srcRect(b=30000)[]".to_string())).collect();
        assert_eq!(in_file(&out), want, "{place:?}");
    }
}

/// The shape changed (図形に合わせてトリミング): that shape, one, with none of the old one's adjustments; to a rectangle too. The crop stays.
#[test]
fn k0441_t06_another_shape_takes_the_place_of_the_old_one() {
    for place in PLACES {
        let bytes = docx(&cuts(), place);
        for preset in ["heart", "rect"] {
            let out = saved(&bytes, &name(place, preset), |all| all.iter().map(|p| changed(p, |l| l.geometry = ibis_formats::geometry::preset(preset).filter(|g| *g != Geometry::Rect))).collect());
            let want: Vec<_> = in_file(&bytes).into_iter().map(|(_, crop)| (format!("prstGeom(prst={preset})[]"), crop)).collect();
            assert_eq!(in_file(&out), want, "{place:?} {preset}");
        }
    }
}

/// A shape of the file's own, its picture changed in place: one shape in the file (two, and Word does not open it).
#[test]
fn k0441_t07_a_shape_of_the_files_own_is_the_only_one() {
    for place in PLACES {
        let out = saved(&docx(&[cut("", &[])], place), &name(place, "own-shape"), |all| all.iter().map(|p| changed(p, |l| l.rotation = 60_000)).collect());
        let package = Package::open(out).unwrap();
        let xml = String::from_utf8(package.read(if place == Place::Header { HEADER } else { DOCUMENT }).unwrap().to_vec()).unwrap();
        let picture = &xml[xml.find("<pic:spPr").unwrap()..xml.find("</pic:spPr>").unwrap()];
        assert_eq!((picture.matches("<a:custGeom").count(), picture.matches("<a:prstGeom").count()), (1, 0), "{place:?}: {picture}");
    }
}

/// Every preset of ECMA-376, each of its adjustments another than the default: read, and kept through an edit of the picture.
#[test]
fn k0441_t08_every_preset_with_its_adjustments() {
    let xml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/data/presetShapeDefinitions.xml")).unwrap();
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}')).unwrap();
    let mut all: Vec<Cut> = Vec::new();
    for shape in doc.root_element().children().filter(|n| n.is_element()) {
        let guides = shape.children().find(|n| n.tag_name().name() == "avLst");
        let adjust = guides.iter().flat_map(|l| l.children().filter(|n| n.is_element())).map(|g| {
            let value: i64 = g.attribute("fmla").unwrap().trim_start_matches("val").trim().parse().unwrap();
            (g.attribute("name").unwrap().to_string(), value + 123)
        });
        let c = Cut { preset: shape.tag_name().name().into(), adjust: adjust.collect() };
        // (The definitions have one shape twice.)
        if !all.iter().any(|o| o.preset == c.preset) {
            all.push(c);
        }
    }
    assert!(all.len() > 180, "{}", all.len());
    for place in [Place::Inline, Place::Floating] {
        let bytes = docx(&all, place);
        let made = in_file(&bytes);
        let read = pictures(&ibis_formats::open(bytes.clone()).unwrap().presentation);
        let wrong: Vec<&str> = read.iter().zip(&all).filter(|(r, c)| !is_cut(r.look.geometry.as_ref(), c)).map(|(_, c)| c.preset.as_str()).collect();
        assert!(wrong.is_empty() && read.len() == all.len(), "{place:?}: read as another shape: {wrong:?}");
        let out = saved(&bytes, &name(place, "every-preset"), |all| all.iter().map(|p| changed(p, |l| l.rotation = 60_000)).collect());
        let wrong: Vec<String> = in_file(&out).into_iter().zip(made).filter(|(now, made)| now != made).map(|(now, made)| format!("{now:?} was {made:?}")).collect();
        assert!(wrong.is_empty(), "{place:?}: {} of {}\n{}", wrong.len(), all.len(), wrong.join("\n"));
    }
}
