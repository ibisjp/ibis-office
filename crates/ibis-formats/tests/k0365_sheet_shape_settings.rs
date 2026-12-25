// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0365: every setting of a picture, a drawn shape, a text box and a line on a sheet (alone and in a group), changed, saved and
//! opened again. Each line of the table is "ok", "refused" (the save says it cannot) or "lost" (saved, but not there when opened).
use ibis_doc_model::{
    AltText, Alpha, ArtisticEffect, Bevel, BevelPreset, Color, Command, Crop, Document, Fill, Geometry, LineDash, MediaId, Reflection, Rgb, Shadow, Shape, ShapeId, ShapeKind, SlideId, Stroke, Tilt,
};
use ibis_ooxml::{Package, SaveOptions};

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn xfrm(x: i64) -> String {
    format!(r#"<a:xfrm><a:off x="{x}" y="1000000"/><a:ext cx="800000" cy="600000"/></a:xfrm>"#)
}
fn pic(id: u32, x: i64, rel: &str) -> String {
    format!(r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="n{id}"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{rel}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#, xfrm(x))
}
fn sp(id: u32, x: i64, text_box: bool) -> String {
    let tb = if text_box { r#" txBox="1""# } else { "" };
    format!(r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="n{id}"/><xdr:cNvSpPr{tb}/></xdr:nvSpPr><xdr:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1100"/><a:t>word</a:t></a:r></a:p></xdr:txBody></xdr:sp>"#, xfrm(x))
}
fn line(id: u32, x: i64) -> String {
    format!(r#"<xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="{id}" name="n{id}"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{}<a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="12700"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></xdr:spPr></xdr:cxnSp>"#, xfrm(x))
}

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0380-shapes/shapes.xlsx");

/// The book of the screen's test (`k0380_shapes_screen.rs`) is the one of this file: `K0380_WRITE=1` writes it again.
#[test]
fn the_screens_book_is_this_one() {
    let drawing = |d: Vec<u8>| Package::open(d).unwrap().read("xl/drawings/drawing1.xml").unwrap();
    if std::env::var_os("K0380_WRITE").is_some() {
        std::fs::create_dir_all(std::path::Path::new(FIXTURE).parent().unwrap()).unwrap();
        std::fs::write(FIXTURE, book()).unwrap();
    }
    assert_eq!(drawing(std::fs::read(FIXTURE).unwrap()), drawing(book()));
}

/// n2 a picture, n3 a shape, n4 a text box, n5 a line; n12, n13, n15 a picture, a shape and a line in a group; n9 the picture put in another's place.
fn book() -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0328-names/counts.xlsx");
    let mut package = Package::open(std::fs::read(root).unwrap()).unwrap();
    let sheet = "xl/worksheets/sheet1.xml";
    let mut rels = Vec::new();
    let anchor = |x: i64, body: String| format!(r#"<xdr:absoluteAnchor><xdr:pos x="{x}" y="1000000"/><xdr:ext cx="800000" cy="600000"/>{body}<xdr:clientData/></xdr:absoluteAnchor>"#);
    package.set_bytes("xl/drawings/drawing1.xml", b"<x/>".to_vec());
    package.set_override("xl/drawings/drawing1.xml", "application/vnd.openxmlformats-officedocument.drawing+xml").unwrap();
    for i in 1..=2u8 {
        let mut png = PNG.to_vec();
        png.extend(std::iter::repeat_n(0, usize::from(i)));
        let part = format!("xl/media/image{i}.png");
        package.set_bytes(&part, png);
        package.set_override(&part, "image/png").unwrap();
        rels.push(package.add_relationship("xl/drawings/drawing1.xml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image", &format!("../media/image{i}.png"), false).unwrap());
    }
    let group = format!(
        r#"<xdr:absoluteAnchor><xdr:pos x="5000000" y="1000000"/><xdr:ext cx="3000000" cy="600000"/><xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="10" name="n10"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="5000000" y="1000000"/><a:ext cx="3000000" cy="600000"/><a:chOff x="5000000" y="1000000"/><a:chExt cx="3000000" cy="600000"/></a:xfrm></xdr:grpSpPr>{}{}{}</xdr:grpSp><xdr:clientData/></xdr:absoluteAnchor>"#,
        pic(12, 5_000_000, &rels[0]),
        sp(13, 6_100_000, false),
        line(15, 7_200_000)
    );
    let drawing = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{}{}{}{}{group}{}</xdr:wsDr>"#,
        anchor(0, pic(2, 0, &rels[0])),
        anchor(1_000_000, sp(3, 1_000_000, false)),
        anchor(2_000_000, sp(4, 2_000_000, true)),
        anchor(3_000_000, line(5, 3_000_000)),
        anchor(9_000_000, pic(9, 9_000_000, &rels[1])),
    );
    package.set_bytes("xl/drawings/drawing1.xml", drawing.into_bytes());
    let rid = package.add_relationship(sheet, "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing", "../drawings/drawing1.xml", false).unwrap();
    let xml = String::from_utf8(package.read(sheet).unwrap()).unwrap();
    package.set_bytes(sheet, xml.replacen("</worksheet>", &format!(r#"<drawing xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="{rid}"/></worksheet>"#), 1).into_bytes());
    package.save(SaveOptions::default()).unwrap()
}

type Change = Box<dyn Fn(&mut Shape)>;

/// The settings kept in the shape itself.
fn changes(shape: &Shape, other: MediaId) -> Vec<(&'static str, Change)> {
    let red = Color::opaque(Rgb(0x123456));
    let shadow = Shadow::simple(red, 50_800, 38_100, 2_700_000);
    let stroke = Stroke { dash: LineDash::Dash, dashed: true, ..Stroke::solid(red, 25_400) };
    let mut out: Vec<(&'static str, Change)> = vec![
        ("rotation", Box::new(|s| s.rotation = 1_800_000)),
        ("flip_h", Box::new(|s| s.flip_h = true)),
        ("flip_v", Box::new(|s| s.flip_v = true)),
    ];
    macro_rules! of {
        ($kind:ident, $name:expr, $x:ident, $e:expr) => {
            out.push(($name, Box::new(move |s: &mut Shape| if let ShapeKind::$kind($x) = &mut s.kind { $e } else { panic!("another kind") })))
        };
    }
    match &shape.kind {
        ShapeKind::Picture(_) => {
            of!(Picture, "replaced", p, p.media = other);
            of!(Picture, "crop", p, p.crop = Crop { left: 10_000, top: 20_000, right: 5_000, bottom: 0 });
            of!(Picture, "outline", p, p.stroke = Some(stroke.clone()));
            of!(Picture, "corner", p, p.corner = 20_000);
            of!(Picture, "duotone", p, p.duotone = Some((Rgb(0x101010), Rgb(0xF0F0F0))));
            of!(Picture, "clear", p, p.clear = Some(Rgb(0xFFFFFF)));
            of!(Picture, "luminance", p, p.luminance = Some((20_000, -10_000)));
            of!(Picture, "transparency", p, p.effects.opacity = Some(50_000));
            of!(Picture, "saturation", p, p.effects.saturation = Some(50_000));
            of!(Picture, "grayscale", p, p.effects.grayscale = true);
            of!(Picture, "black and white", p, p.effects.bilevel = Some(50_000));
            of!(Picture, "one colour", p, p.effects.replace = Some(Rgb(0x336699)));
            of!(Picture, "gray, transparent and sharp", p, { p.effects.grayscale = true; p.effects.opacity = Some(40_000); p.luminance = Some((10_000, 0)); });
            of!(Picture, "shadow", p, p.shadow = Some(shadow));
            of!(Picture, "reflection", p, p.reflection = Some(Reflection::standard(0, 50_000)));
            of!(Picture, "soft edge", p, p.soft_edge = Some(63_500));
            of!(Picture, "artistic", p, p.artistic_effect = Some(ArtisticEffect::Blur { radius: 10 }));
        }
        ShapeKind::Auto(_) => {
            of!(Auto, "fill", a, a.fill = Fill::Solid(Color { rgb: Rgb(0x00FF00), alpha: Alpha::from_ooxml(50_000), theme: None }));
            of!(Auto, "gradient", a, a.fill = Fill::Linear { angle: 5_400_000, scaled: false, stops: [(0, 0xFF0000), (100_000, 0x0000FF)].map(|(position, rgb)| ibis_doc_model::GradientStop { position, color: Color::opaque(Rgb(rgb)) }).to_vec() });
            of!(Auto, "text taken out", a, a.text = None);
            of!(Auto, "no fill", a, a.fill = Fill::None);
            of!(Auto, "outline", a, a.stroke = Some(stroke.clone()));
            of!(Auto, "shape", a, a.geometry = Geometry::Ellipse);
            of!(Auto, "round corners", a, a.geometry = Geometry::RoundRect { radius: 30_000 });
            of!(Auto, "shadow", a, a.shadow = Some(shadow));
            of!(Auto, "glow", a, a.glow = Some((red, 63_500)));
            of!(Auto, "reflection", a, a.reflection = Some(Reflection::standard(0, 50_000)));
            of!(Auto, "soft edge", a, a.soft_edge = Some(63_500));
            of!(Auto, "bevel", a, a.bevel = Some(Bevel::standard(BevelPreset::Circle)));
            of!(Auto, "3-D turn", a, a.tilt = Some(Tilt { camera_preset: Some(ibis_doc_model::CameraPreset::OrthographicFront), ..Tilt::new(1_200_000, 1_200_000, 0) }));
        }
        ShapeKind::Line(_) => of!(Line, "line", l, *l = stroke.clone()),
        _ => {}
    }
    if shape.text_body().is_some() {
        out.push(("text", Box::new(|s| s.text_body_mut().unwrap().paragraphs[0].runs[0].text = "other words".into())));
        out.push(("text bold", Box::new(|s| s.text_body_mut().unwrap().paragraphs[0].runs[0].style.bold = Some(true))));
        out.push(("text size", Box::new(|s| s.text_body_mut().unwrap().paragraphs[0].runs[0].style.font_size = Some(2_000))));
        out.push(("text middle", Box::new(|s| s.text_body_mut().unwrap().anchor = ibis_doc_model::VerticalAnchor::Middle)));
        out.push(("text inset", Box::new(|s| s.text_body_mut().unwrap().insets.left = 0)));
        out.push(("text columns", Box::new(|s| s.text_body_mut().unwrap().columns = 2)));
    }
    out
}

thread_local! {
    /// The line of the table being made.
    static LINE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Save after `commands`, open again and compare the shape `name`: "ok", or what went wrong.
fn round(data: &[u8], name: &str, commands: &dyn Fn(SlideId, &Shape) -> Vec<Command>) -> String {
    LINE.with(|l| l.set(l.get() + 1));
    let opened = ibis_formats::open(data.to_vec()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let (slide, id) = find(d.presentation(), name);
    let before = d.presentation().slide(slide).unwrap().shape(id).unwrap().clone();
    if let Err(e) = d.execute(commands(slide, &before)) {
        return format!("not done: {e:?}");
    }
    let p = d.presentation();
    let want = state(p, slide, id);
    let saved = match opened.source.save(p, SaveOptions::default()) {
        Ok(s) => s,
        Err(e) => return format!("refused: {e}"),
    };
    // `K0380_OUT=<folder>`: the files saved, for Excel (`scripts/corpus/excel_open_check_win.ps1`), by the lines of the table.
    if let Some(dir) = std::env::var_os("K0380_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(format!("{:03}.xlsx", LINE.with(|l| l.get()))), &saved).unwrap();
    }
    let again = ibis_formats::read(&saved).unwrap();
    let Some(s) = again.slides.iter().find(|s| s.id == slide) else { return "no sheet".into() };
    let Some(shape) = s.shapes.iter().filter(|x| !matches!(x.kind, ShapeKind::Sheet(_))).nth(place(p, slide, id)) else { return "no shape".into() };
    let got = state(&again, slide, shape.id);
    if got == want { "ok".into() } else { format!("lost: {}", difference(&got, &want)) }
}

/// The frames of n12, n13 and n15 after `commands`, saved and opened again, and what they should be.
fn group_round(data: &[u8], commands: &dyn Fn(SlideId, Vec<(ShapeId, ibis_doc_model::EmuRect)>) -> Vec<Command>) -> (Vec<ibis_doc_model::EmuRect>, Vec<ibis_doc_model::EmuRect>, String) {
    let opened = ibis_formats::open(data.to_vec()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let frames = |p: &ibis_doc_model::Presentation| ["n12", "n13", "n15"].map(|n| { let (s, id) = find(p, n); (id, p.slide(s).unwrap().shape(id).unwrap().frame) }).to_vec();
    let (slide, _) = find(d.presentation(), "n12");
    let before = frames(d.presentation());
    d.execute(commands(slide, before)).unwrap();
    let want = frames(d.presentation()).into_iter().map(|f| f.1).collect();
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
    let xml = String::from_utf8(Package::open(saved.clone()).unwrap().read("xl/drawings/drawing1.xml").unwrap()).unwrap();
    (frames(&ibis_formats::read(&saved).unwrap()).into_iter().map(|f| f.1).collect(), want, xml)
}

/// A group moved, and made larger, as a whole: only its anchor and its own place are written, not its shapes'.
#[test]
fn a_group_moved_or_sized_as_a_whole_keeps_its_inside() {
    let data = book();
    let inside = r#"<a:off x="6100000" y="1000000"/><a:ext cx="800000" cy="600000"/>"#;
    let (got, want, xml) = group_round(&data, &|slide, all| vec![Command::SetFrame { slide, frames: all.into_iter().map(|(id, mut f)| { f.x += 127_000; f.y += 254_000; (id, f) }).collect(), with_attached: false }]);
    assert_eq!(got, want);
    assert!(xml.contains(inside) && xml.contains(r#"<xdr:pos x="5127000" y="1254000"/><xdr:ext cx="3000000" cy="600000"/><xdr:grpSp>"#), "{xml}");
    let (got, want, xml) = group_round(&data, &|slide, all| vec![Command::SetFrame { slide, frames: all.into_iter().map(|(id, f)| (id, ibis_doc_model::EmuRect::new(5_000_000 + (f.x - 5_000_000) * 2, f.y, f.width * 2, f.height * 3))).collect(), with_attached: false }]);
    assert_eq!(got, want);
    assert!(xml.contains(inside), "{xml}");
}

/// 前面へ移動, 背面へ移動: the order is kept, a shape of a group in its group; and a shape added and put behind the others.
#[test]
fn the_order_of_the_shapes_is_saved() {
    let data = book();
    let opened = ibis_formats::open(data).unwrap();
    let names = |p: &ibis_doc_model::Presentation| { let (s, _) = find(p, "n3"); let s = p.slide(s).unwrap(); s.shapes.iter().filter_map(|x| s.shape_names.get(&x.id).cloned()).collect::<Vec<_>>() };
    let mut p = opened.presentation.clone();
    let (slide, first) = find(&p, "n3");
    let (_, member) = find(&p, "n15");
    let (_, behind) = find(&p, "n13");
    let s = p.slides.iter_mut().find(|s| s.id == slide).unwrap();
    let at = s.shapes.iter().position(|x| x.id == first).unwrap();
    let shape = s.shapes.remove(at);
    s.shapes.push(shape);
    let (a, b) = (s.shapes.iter().position(|x| x.id == member).unwrap(), s.shapes.iter().position(|x| x.id == behind).unwrap());
    s.shapes.swap(a, b);
    let want = names(&p);
    assert_ne!(want, names(&opened.presentation));
    let saved = opened.source.save(&p, SaveOptions::default()).unwrap();
    assert_eq!(names(&ibis_formats::read(&saved).unwrap()), want);
}

/// A shape not touched keeps its bytes, whatever is done to the others; a book saved as it is keeps its drawing.
#[test]
fn the_other_shapes_keep_their_bytes() {
    let data = book();
    let drawing = |d: &[u8]| String::from_utf8(Package::open(d.to_vec()).unwrap().read("xl/drawings/drawing1.xml").unwrap()).unwrap();
    let opened = ibis_formats::open(data.clone()).unwrap();
    assert_eq!(drawing(&opened.source.save(&opened.presentation, SaveOptions::default()).unwrap()), drawing(&data));
    let (slide, id) = find(&opened.presentation, "n3");
    let mut p = opened.presentation.clone();
    let s = p.slides.iter_mut().find(|s| s.id == slide).unwrap();
    s.shapes.iter_mut().find(|x| x.id == id).unwrap().text_body_mut().unwrap().paragraphs[0].runs[0].text = "other".into();
    let after = drawing(&opened.source.save(&p, SaveOptions::default()).unwrap());
    let want = drawing(&data).replacen("<a:t>word</a:t>", "<a:t>other</a:t>", 1);
    assert_eq!(after, want);
}

fn difference(got: &str, want: &str) -> String {
    let at = got.bytes().zip(want.bytes()).take_while(|(a, b)| a == b).count();
    let part = |s: &str| s.chars().skip(at.saturating_sub(30)).take(110).collect::<String>();
    format!("[{}] not [{}]", part(got), part(want))
}

fn find(p: &ibis_doc_model::Presentation, name: &str) -> (SlideId, ShapeId) {
    p.slides.iter().find_map(|s| s.shape_names.iter().find(|(_, n)| *n == name).map(|(id, _)| (s.id, *id))).unwrap()
}

fn place(p: &ibis_doc_model::Presentation, slide: SlideId, id: ShapeId) -> usize {
    p.slide(slide).unwrap().shapes.iter().filter(|x| !matches!(x.kind, ShapeKind::Sheet(_))).position(|x| x.id == id).unwrap()
}

/// The shape and what the sheet keeps of it, without its id; a picture by its bytes.
fn state(p: &ibis_doc_model::Presentation, slide: SlideId, id: ShapeId) -> String {
    let s = p.slide(slide).unwrap();
    let mut shape = s.shape(id).unwrap().clone();
    shape.id = ShapeId(0);
    let mut media = 0;
    if let ShapeKind::Picture(x) = &mut shape.kind {
        media = p.media(x.media).map_or(0, |m| m.data.len());
        x.media = MediaId(0);
        // (Kept with the sheet's names, texts and marks, compared below.)
        (x.name, x.alt_text, x.decorative) = (String::new(), AltText::default(), false);
    }
    // The least width a line is drawn with is the reader's, not a setting.
    let stroke = match &mut shape.kind {
        ShapeKind::Picture(x) => x.stroke.as_mut(),
        ShapeKind::Auto(x) => x.stroke.as_mut(),
        ShapeKind::Line(x) => Some(x),
        _ => None,
    };
    if let Some(stroke) = stroke {
        stroke.min_drawn_width = 0;
    }
    // A paragraph mark the writer makes says its size, which was the styles' (the same size).
    if let Some(body) = shape.text_body_mut() {
        body.paragraphs.iter_mut().for_each(|p| p.end_style.size_inherited = false);
    }
    // The body's own look is what the reader makes of the first run, whose own size and weight (compared) say how it is drawn.
    if let Some(body) = shape.text_body_mut()
        && let Some(run) = body.paragraphs.first().and_then(|p| p.runs.first())
    {
        let (size, bold) = (run.style.font_size, run.style.bold);
        body.style.font_size = size.unwrap_or(body.style.font_size);
        body.style.bold = bold.unwrap_or(body.style.bold);
    }
    format!("{shape:?} media {media} {:?} {:?} {:?} {:?}", s.shape_names.get(&id), s.shape_alt_texts.get(&id), s.shape_prints.get(&id).copied().unwrap_or(true), s.decorative_shapes.contains(&id)) + &format!(" hidden {} locked {}", s.hidden_shapes.contains(&id), s.aspect_locked.contains(&id))
}

#[test]
fn every_setting_of_a_sheets_shapes_is_saved() {
    let data = book();
    let opened = ibis_formats::open(data.clone()).unwrap();
    let mut table = Vec::new();
    for name in ["n2", "n12", "n3", "n13", "n4", "n5", "n15"] {
        let (slide, id) = find(&opened.presentation, name);
        let shape = opened.presentation.slide(slide).unwrap().shape(id).unwrap().clone();
        let (_, nine) = find(&opened.presentation, "n9");
        let ShapeKind::Picture(other) = &opened.presentation.slide(slide).unwrap().shape(nine).unwrap().kind else { panic!() };
        let kind = match &shape.kind { ShapeKind::Picture(_) => "picture", ShapeKind::Auto(a) if a.text_box => "text box (drawn)", ShapeKind::Auto(_) => "shape", ShapeKind::TextBox(_) => "text box", ShapeKind::Line(_) => "line", _ => "?" };
        let kind = if matches!(name, "n12" | "n13" | "n15") { format!("{kind} in a group") } else { kind.to_string() };
        table.push((kind.clone(), "as it is", round(&data, name, &|_, _| Vec::new())));
        for (what, change) in changes(&shape, other.media) {
            let result = round(&data, name, &|slide, shape| {
                let mut s = shape.clone();
                change(&mut s);
                let (rotation, flip_h, flip_v) = (s.rotation, s.flip_h, s.flip_v);
                if s.kind == shape.kind { vec![Command::SetTransform { slide, shape: s.id, rotation, flip_h, flip_v }] } else { vec![Command::SetShapeKind { slide, shape: s.id, kind: Box::new(s.kind) }] }
            });
            table.push((kind.clone(), what, result));
        }
        let kept: Vec<(&str, Box<dyn Fn(SlideId, ShapeId) -> Command>)> = vec![
            ("name", Box::new(|slide, shape| Command::SetShapeName { slide, shape, name: "new name".into() })),
            ("alt text", Box::new(|slide, shape| Command::SetShapeAltText { slide, shape, alt_text: AltText { title: "t".into(), description: "d".into() } })),
            ("decorative", Box::new(|slide, shape| Command::SetShapeDecorative { slide, shape, decorative: true })),
            ("hidden", Box::new(|slide, shape| Command::SetShapeHidden { slide, shape, hidden: true })),
            ("aspect locked", Box::new(|slide, shape| Command::SetAspectLocked { slide, shape, locked: true })),
            ("print", Box::new(|slide, shape| Command::SetShapePrint { slide, shape, print: false })),
        ];
        for (what, command) in kept {
            table.push((kind.clone(), what, round(&data, name, &|slide, s| vec![command(slide, s.id)])));
        }
        table.push((kind.clone(), "moved and sized", round(&data, name, &|slide, s| {
            let mut f = s.frame;
            (f.x, f.y, f.width) = (f.x + 127_000, f.y + 254_000, f.width + 100_000);
            vec![Command::SetFrame { slide, frames: vec![(s.id, f)], with_attached: false }]
        })));
        // Two settings at once: neither is written over the other.
        table.push((kind.clone(), "turned and named", round(&data, name, &|slide, s| vec![Command::SetTransform { slide, shape: s.id, rotation: 1_800_000, flip_h: true, flip_v: false }, Command::SetShapeName { slide, shape: s.id, name: "both".into() }])));
    }
    let text: Vec<String> = table.iter().enumerate().map(|(i, (k, w, r))| format!("{:03} | {k} | {w} | {r}", i + 1)).collect();
    println!("K0365\n{}", text.join("\n"));
    let bad: Vec<&String> = text.iter().filter(|t| !t.ends_with("| ok")).collect();
    assert!(bad.is_empty(), "{} of {} are not saved:\n{}", bad.len(), text.len(), bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
}
