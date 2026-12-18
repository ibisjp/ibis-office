// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400: the shapes of a Strict file (ISO/IEC 29500 Strict: the namespaces of purl.oclc.org, percentages with a sign) are read as those of the same file in the
//! Transitional form, in a document, a presentation and a workbook: fills, lines, gradients, pictures in a fill, patterns, shadows, the look the theme's styles give, and a
//! SmartArt graphic. Each file is written twice from one text: `{p:90000}` is `90000` in the Transitional file and `90%` in the Strict one.

use ibis_doc_model::{Block, Fill, FlowRunKind, Rgb, ShapeKind};
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

/// A 1x1 red PNG.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C,
    0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// `xml` in the Transitional or the Strict form.
fn form(xml: &str, strict: bool) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find("{p:") {
        let end = at + rest[at..].find('}').expect("a closed percentage");
        out.push_str(&rest[..at]);
        let thousandths: f64 = rest[at + 3..end].parse().expect("a number");
        if strict {
            out.push_str(&format!("{}%", thousandths / 1000.0));
        } else {
            out.push_str(&rest[at + 3..end]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    if strict {
        for family in ["drawingml", "officeDocument", "wordprocessingml", "presentationml", "spreadsheetml"] {
            out = out.replace(&format!("http://schemas.openxmlformats.org/{family}/2006/"), &format!("http://purl.oclc.org/ooxml/{family}/"));
        }
    }
    out
}

fn package(parts: &[(&str, String)], strict: bool) -> Vec<u8> {
    let mut w = ZipWriter::new();
    for (name, xml) in parts {
        w.add(name, EntryMeta::new(), form(xml, strict).as_bytes()).expect("add a part");
    }
    let media = if parts.iter().any(|(n, _)| n.starts_with("word/")) { "word/media/a.png" } else if parts.iter().any(|(n, _)| n.starts_with("ppt/")) { "ppt/media/a.png" } else { "xl/media/a.png" };
    w.add(media, EntryMeta::new(), TINY_PNG).expect("add the picture");
    w.finish().expect("finish the package")
}

fn rels(list: &[(&str, &str, &str)]) -> String {
    let each: String = list.iter().map(|(id, kind, target)| format!(r#"<Relationship Id="{id}" Type="{}" Target="{target}"/>"#, if kind.starts_with("http") { kind.to_string() } else { format!("{REL}/{kind}") })).collect();
    format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{each}</Relationships>"#)
}

fn content_types(list: &[(&str, &str)]) -> String {
    let each: String = list.iter().map(|(part, kind)| format!(r#"<Override PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#)).collect();
    format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>{each}</Types>"#)
}

const A: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const R: &str = r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn theme() -> String {
    let colors: String = [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "44546A"), ("lt2", "E7E6E6"), ("accent1", "5B9BD5"), ("accent2", "ED7D31"), ("accent3", "A5A5A5"), ("accent4", "FFC000"), ("accent5", "4472C4"), ("accent6", "70AD47"), ("hlink", "0563C1"), ("folHlink", "954F72")]
        .iter()
        .map(|(n, v)| format!(r#"<a:{n}><a:srgbClr val="{v}"/></a:{n}>"#))
        .collect();
    let fonts = r#"<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let solid = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let grad = r#"<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="{p:0}"><a:schemeClr val="phClr"><a:lumMod val="{p:110000}"/><a:satMod val="{p:105000}"/><a:tint val="{p:67000}"/></a:schemeClr></a:gs><a:gs pos="{p:100000}"><a:schemeClr val="phClr"><a:shade val="{p:78000}"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>"#;
    let line = |w: u32| format!(r#"<a:ln w="{w}" cap="flat" cmpd="sng" algn="ctr">{solid}<a:prstDash val="solid"/><a:miter lim="{{p:800000}}"/></a:ln>"#);
    let shadow = r#"<a:effectStyle><a:effectLst><a:outerShdw blurRad="57150" dist="19050" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="{p:63000}"/></a:srgbClr></a:outerShdw></a:effectLst></a:effectStyle>"#;
    format!(
        r#"<a:theme {A} name="T"><a:themeElements><a:clrScheme name="C">{colors}</a:clrScheme><a:fontScheme name="F"><a:majorFont>{fonts}</a:majorFont><a:minorFont>{fonts}</a:minorFont></a:fontScheme><a:fmtScheme name="S"><a:fillStyleLst>{solid}{grad}{grad}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle>{shadow}</a:effectStyleLst><a:bgFillStyleLst>{solid}{solid}{solid}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        line(6350),
        line(12700),
        line(19050)
    )
}

/// The looks of the shapes: (what is tried, the content of `spPr` after the geometry, the style's `lnRef`, `fillRef` and `effectRef` index).
fn looks() -> Vec<(&'static str, String, [u8; 3])> {
    let line = r#"<a:ln w="12700" cap="rnd" cmpd="sng"><a:solidFill><a:schemeClr val="accent2"><a:lumMod val="{p:75000}"/></a:schemeClr></a:solidFill><a:prstDash val="dash"/><a:round/><a:headEnd type="triangle" w="lg" len="med"/></a:ln>"#;
    let black = [2, 1, 0];
    vec![
        ("a solid fill and a line", format!(r#"<a:solidFill><a:schemeClr val="accent1"><a:hueOff val="0"/><a:satOff val="{{p:0}}"/><a:lumOff val="{{p:0}}"/><a:alphaOff val="{{p:0}}"/></a:schemeClr></a:solidFill>{line}"#), black),
        ("a fill that is seen through", r#"<a:solidFill><a:schemeClr val="lt1"><a:alpha val="{p:90000}"/></a:schemeClr></a:solidFill><a:ln><a:noFill/></a:ln>"#.to_string(), black),
        ("the colours by their numbers", r#"<a:solidFill><a:scrgbClr r="{p:50000}" g="{p:25000}" b="{p:12500}"/></a:solidFill><a:ln w="9525"><a:solidFill><a:hslClr hue="7200000" sat="{p:50000}" lum="{p:40000}"/></a:solidFill></a:ln>"#.to_string(), black),
        ("no fill", r#"<a:noFill/>"#.to_string(), black),
        ("a gradient", r#"<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="{p:0}"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="{p:33500}"><a:schemeClr val="accent4"/></a:gs><a:gs pos="{p:100000}"><a:srgbClr val="0000FF"><a:alpha val="{p:40000}"/></a:srgbClr></a:gs></a:gsLst><a:lin ang="2700000" scaled="1"/></a:gradFill>"#.to_string(), black),
        ("a gradient from a point", r#"<a:gradFill><a:gsLst><a:gs pos="{p:0}"><a:srgbClr val="FFFFFF"/></a:gs><a:gs pos="{p:100000}"><a:srgbClr val="336699"/></a:gs></a:gsLst><a:path path="circle"><a:fillToRect l="{p:20000}" t="{p:30000}" r="{p:80000}" b="{p:70000}"/></a:path></a:gradFill>"#.to_string(), black),
        ("a picture", r#"<a:blipFill dpi="0" rotWithShape="1"><a:blip r:embed="rIdPic"><a:lum bright="{p:20000}" contrast="{p:-10000}"/><a:alphaModFix amt="{p:60000}"/></a:blip><a:srcRect l="{p:10000}" t="{p:5000}"/><a:stretch><a:fillRect l="{p:-15000}" b="{p:25000}"/></a:stretch></a:blipFill>"#.to_string(), black),
        ("a picture in tiles", r#"<a:blipFill><a:blip r:embed="rIdPic"/><a:srcRect/><a:tile tx="12700" ty="0" sx="{p:50000}" sy="{p:75000}" flip="x" algn="ctr"/></a:blipFill>"#.to_string(), black),
        ("a pattern", r#"<a:pattFill prst="wdUpDiag"><a:fgClr><a:schemeClr val="accent6"/></a:fgClr><a:bgClr><a:srgbClr val="FFFF99"/></a:bgClr></a:pattFill>"#.to_string(), black),
        ("a shadow and the other effects", r#"<a:solidFill><a:srgbClr val="FFCC00"/></a:solidFill><a:effectLst><a:glow rad="63500"><a:schemeClr val="accent5"><a:alpha val="{p:40000}"/></a:schemeClr></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" sx="{p:102000}" sy="{p:98000}" algn="tl"><a:prstClr val="black"><a:alpha val="{p:40000}"/></a:prstClr></a:outerShdw><a:reflection stA="{p:45000}" endPos="{p:65000}" dist="12700" dir="5400000" sy="{p:-100000}"/><a:softEdge rad="31750"/></a:effectLst>"#.to_string(), black),
        ("the look of the theme's styles", String::new(), [3, 2, 3]),
    ]
}

/// `style`'s colours: black where the shape has its own look (what it must not be drawn in), accent 1 for the look of the theme's styles.
fn style(prefix: &str, refs: [u8; 3]) -> String {
    let color = if refs == [2, 1, 0] { r#"<a:scrgbClr r="{p:0}" g="{p:0}" b="{p:0}"/>"# } else { r#"<a:schemeClr val="accent1"><a:shade val="{p:50000}"/></a:schemeClr>"# };
    format!(
        r#"<{prefix}:style><a:lnRef idx="{}">{color}</a:lnRef><a:fillRef idx="{}">{color}</a:fillRef><a:effectRef idx="{}">{color}</a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></{prefix}:style>"#,
        refs[0], refs[1], refs[2]
    )
}

const BOX: &str = r#"<a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="914400"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>"#;
const TEXT: &str = r#"<a:bodyPr wrap="square"><a:normAutofit fontScale="{p:92500}" lnSpcReduction="{p:10000}"/></a:bodyPr><a:lstStyle/><a:p><a:pPr><a:lnSpc><a:spcPct val="{p:90000}"/></a:lnSpc><a:spcAft><a:spcPct val="{p:35000}"/></a:spcAft><a:buSzPct val="{p:80000}"/><a:buChar char="-"/></a:pPr><a:r><a:rPr lang="en-US" sz="1800" baseline="{p:30000}"><a:solidFill><a:schemeClr val="accent2"><a:lumMod val="{p:50000}"/></a:schemeClr></a:solidFill></a:rPr><a:t>Shape</a:t></a:r></a:p>"#;

fn docx(strict: bool) -> Vec<u8> {
    let body: String = looks()
        .iter()
        .enumerate()
        .map(|(i, (_, look, refs))| {
            format!(
                r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="1828800" cy="914400"/><wp:docPr id="{}" name="S"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr>{BOX}{look}</wps:spPr>{}<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
                i + 1,
                style("wps", *refs)
            )
        })
        .collect();
    document(&body, &[], strict)
}

/// A document of `body`, with the parts `more` (each with its relationship's id and kind).
fn document(body: &str, more: &[(&str, &str, &str, String)], strict: bool) -> Vec<u8> {
    let mut list = vec![("rIdTheme", "theme", "theme/theme1.xml"), ("rIdPic", "image", "media/a.png")];
    list.extend(more.iter().map(|(id, kind, target, _)| (*id, *kind, *target)));
    let mut parts = vec![
        ("[Content_Types].xml", content_types(&[("word/document.xml", "wordprocessingml.document.main"), ("word/theme/theme1.xml", "theme")])),
        ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml")])),
        ("word/_rels/document.xml.rels", rels(&list)),
        ("word/theme/theme1.xml", theme()),
        (
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" {R} {A} xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#
            ),
        ),
    ];
    let names: Vec<String> = more.iter().map(|(_, _, target, _)| format!("word/{target}")).collect();
    parts.extend(names.iter().zip(more).map(|(name, (.., xml))| (name.as_str(), xml.clone())));
    package(&parts, strict)
}

fn pptx(strict: bool) -> Vec<u8> {
    const P: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
    let shapes: String = looks()
        .iter()
        .enumerate()
        .map(|(i, (_, look, refs))| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="S"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{BOX}{look}</p:spPr>{}<p:txBody>{TEXT}</p:txBody></p:sp>"#, i + 2, style("p", *refs)))
        .collect();
    let tree = |shapes: &str| format!(r#"<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld>"#);
    let map = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;
    package(
        &[
            ("[Content_Types].xml", content_types(&[("ppt/presentation.xml", "presentationml.presentation.main"), ("ppt/slides/slide1.xml", "presentationml.slide"), ("ppt/slideLayouts/slideLayout1.xml", "presentationml.slideLayout"), ("ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster"), ("ppt/theme/theme1.xml", "theme")])),
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "ppt/presentation.xml")])),
            ("ppt/_rels/presentation.xml.rels", rels(&[("rId1", "slideMaster", "slideMasters/slideMaster1.xml"), ("rId2", "slide", "slides/slide1.xml"), ("rId3", "theme", "theme/theme1.xml")])),
            ("ppt/presentation.xml", format!(r#"<p:presentation {P} {R} {A}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#)),
            ("ppt/slides/_rels/slide1.xml.rels", rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rIdPic", "image", "../media/a.png")])),
            ("ppt/slides/slide1.xml", format!(r#"<p:sld {P} {R} {A}>{}</p:sld>"#, tree(&shapes))),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])),
            ("ppt/slideLayouts/slideLayout1.xml", format!(r#"<p:sldLayout {P} {R} {A} type="blank">{}</p:sldLayout>"#, tree(""))),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")])),
            ("ppt/slideMasters/slideMaster1.xml", format!(r#"<p:sldMaster {P} {R} {A}>{}{map}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#, tree(""))),
            ("ppt/theme/theme1.xml", theme()),
        ],
        strict,
    )
}

fn xlsx(strict: bool) -> Vec<u8> {
    const S: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
    let anchors: String = looks()
        .iter()
        .enumerate()
        .map(|(i, (_, look, refs))| {
            format!(
                r#"<xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{}" name="S"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{BOX}{look}</xdr:spPr>{}<xdr:txBody>{TEXT}</xdr:txBody></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#,
                i * 5,
                i * 5 + 4,
                i + 2,
                style("xdr", *refs)
            )
        })
        .collect();
    package(
        &[
            ("[Content_Types].xml", content_types(&[("xl/workbook.xml", "spreadsheetml.sheet.main"), ("xl/worksheets/sheet1.xml", "spreadsheetml.worksheet"), ("xl/drawings/drawing1.xml", "drawing"), ("xl/theme/theme1.xml", "theme")])),
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "xl/workbook.xml")])),
            ("xl/_rels/workbook.xml.rels", rels(&[("rId1", "worksheet", "worksheets/sheet1.xml"), ("rId2", "theme", "theme/theme1.xml")])),
            ("xl/workbook.xml", format!(r#"<workbook {S} {R}><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
            ("xl/worksheets/_rels/sheet1.xml.rels", rels(&[("rId1", "drawing", "../drawings/drawing1.xml")])),
            ("xl/worksheets/sheet1.xml", format!(r#"<worksheet {S} {R}><sheetData/><drawing r:id="rId1"/></worksheet>"#)),
            ("xl/drawings/_rels/drawing1.xml.rels", rels(&[("rIdPic", "image", "../media/a.png")])),
            ("xl/drawings/drawing1.xml", format!(r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" {A} {R}>{anchors}</xdr:wsDr>"#)),
            ("xl/theme/theme1.xml", theme()),
        ],
        strict,
    )
}

/// What is read of each drawing of a file, in its order: of its first slide or sheet (not the sheet's own cells, a shape of the slide that shows it), or of a document's body.
/// A document's shape filled with a picture is read as that picture (`FlowRunKind::Picture`), not as a shape: a gap of the document's reader in both forms, so it is compared as it is.
fn drawings(bytes: Vec<u8>) -> Vec<FlowRunKind> {
    let opened = ibis_formats::open(bytes).expect("the file opens");
    match &opened.presentation.flow {
        Some(flow) => flow
            .body
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
            .flat_map(|p| p.runs.iter())
            .filter(|r| matches!(r.kind, FlowRunKind::Shape(_) | FlowRunKind::Picture { .. }))
            .map(|r| r.kind.clone())
            .collect(),
        None => opened.presentation.slides[0].shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))).map(|s| FlowRunKind::Shape(Box::new(s.clone()))).collect(),
    }
}

/// The colour of a shape's solid fill and its opacity in 1/100 000.
fn solid(drawing: &FlowRunKind) -> Option<(Rgb, i64)> {
    let FlowRunKind::Shape(shape) = drawing else { return None };
    match &shape.kind {
        ShapeKind::Auto(a) => match &a.fill {
            Fill::Solid(c) => Some((c.rgb, c.alpha.ooxml() as i64)),
            _ => None,
        },
        _ => None,
    }
}

fn the_same_in_both_forms(name: &str, file: fn(bool) -> Vec<u8>) {
    let (transitional, strict) = (drawings(file(false)), drawings(file(true)));
    let looks = looks();
    assert_eq!(transitional.len(), looks.len(), "{name}: every shape of the Transitional file is read");
    assert_eq!(strict.len(), looks.len(), "{name}: every shape of the Strict file is read");
    assert_eq!(solid(&transitional[0]), Some((Rgb(0x5B9BD5), 100_000)), "{name}: the first shape has accent 1, not its style's black");
    assert_eq!(solid(&transitional[1]), Some((Rgb(0xFFFFFF), 90_000)), "{name}: the second shape is white at 90 %");
    let wrong: Vec<String> = looks
        .iter()
        .zip(transitional.iter().zip(&strict))
        .filter_map(|((look, ..), (t, s))| {
            let (t, s) = (format!("{t:?}"), format!("{s:?}"));
            (t != s).then(|| format!("{look}:\n  Transitional {t}\n  Strict       {s}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{name}: {} of {} shapes are read otherwise in the Strict form:\n{}", wrong.len(), looks.len(), wrong.join("\n"));
}

#[test]
fn the_shapes_of_a_strict_document_are_those_of_the_transitional_one() {
    the_same_in_both_forms("docx", docx);
}

#[test]
fn the_shapes_of_a_strict_presentation_are_those_of_the_transitional_one() {
    the_same_in_both_forms("pptx", pptx);
}

#[test]
fn the_shapes_of_a_strict_workbook_are_those_of_the_transitional_one() {
    the_same_in_both_forms("xlsx", xlsx);
}

/// A SmartArt graphic of a Strict document was drawn all black: its shapes' own fills and lines were not found, so they took the black of their styles (`a:scrgbClr` of 0 %).
#[test]
fn the_smartart_of_a_strict_document_has_its_own_colours() {
    let none = r#"<a:hueOff val="0"/><a:satOff val="{p:0}"/><a:lumOff val="{p:0}"/><a:alphaOff val="{p:0}"/>"#;
    let shape = |y: u32, fill: &str, line: &str| {
        format!(
            r#"<dsp:sp modelId="{{E69C432B-90BC-4ABD-87CA-31144D9DEE3F}}"><dsp:nvSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="0" y="{y}"/><a:ext cx="2000000" cy="600000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill>{fill}</a:solidFill><a:ln w="12700"><a:solidFill>{line}</a:solidFill></a:ln><a:effectLst/></dsp:spPr>{}</dsp:sp>"#,
            style("dsp", [2, 1, 0])
        )
    };
    let (white, blue) = (format!(r#"<a:schemeClr val="lt1"><a:alpha val="{{p:90000}}"/>{none}</a:schemeClr>"#), format!(r#"<a:schemeClr val="accent1">{none}</a:schemeClr>"#));
    let drawing = format!(
        r#"<dsp:drawing xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" {A}><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>{}{}</dsp:spTree></dsp:drawing>"#,
        shape(0, &white, &blue),
        shape(700_000, &blue, &white)
    );
    let data = format!(r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" {A}><dgm:ptLst/><dgm:cxnLst/><dgm:bg/><dgm:whole/><dgm:extLst><a:ext uri="http://schemas.microsoft.com/office/drawing/2008/diagram"><dsp:dataModelExt xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" relId="rIdDrawing" minVer="http://schemas.openxmlformats.org/drawingml/2006/diagram"/></a:ext></dgm:extLst></dgm:dataModel>"#);
    let body = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="2000000" cy="1300000"/><wp:docPr id="17" name="D"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:relIds r:dm="rIdData" r:lo="rIdData" r:qs="rIdData" r:cs="rIdData"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let more = [
        ("rIdData", "diagramData", "diagrams/data1.xml", data),
        ("rIdDrawing", "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "diagrams/drawing1.xml", drawing),
    ];
    for strict in [false, true] {
        let found: Vec<_> = drawings(document(body, &more, strict)).iter().filter_map(solid).collect();
        assert_eq!(found, [(Rgb(0xFFFFFF), 90_000), (Rgb(0x5B9BD5), 100_000)], "strict {strict}: the box is white at 90 % and the bar is accent 1");
    }
}
