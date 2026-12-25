// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #461 Item D1: Deleting or cutting a PPTX slide must prune unreferenced media and
//! slide-owned parts (`ppt/media/*`, `ppt/charts/*`, `ppt/embeddings/*`, etc.) on save
//! so the saved `.pptx` file size actually decreases, while preserving media shared by
//! surviving slides or slide layouts/masters (`tasks/doc/test-design/issue-461.md`, T15–T19).

use std::sync::Arc;

use ibis_doc_model::{Command, Document};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{Archive, EntryMeta, Writer as ZipWriter};

/// Minimal valid 1x1 red PNG.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// Deterministic pseudo-random payload (incompressible under Deflate so zip size reflects removal).
fn pseudo_random_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push((x >> 24) as u8);
    }
    out
}

fn add_part(zw: &mut ZipWriter, path: &str, bytes: &[u8]) {
    zw.add(path, EntryMeta::new(), bytes).unwrap();
}

fn zip_part_names(bytes: &[u8]) -> Vec<String> {
    let zr = Archive::new(Arc::from(bytes)).unwrap();
    zr.entries().iter().map(|e| e.name.clone()).collect()
}

fn zip_part_text(bytes: &[u8], name: &str) -> String {
    let zr = Archive::new(Arc::from(bytes)).unwrap();
    let entry = zr.entries().iter().find(|e| e.name == name).unwrap();
    String::from_utf8(zr.read(entry).unwrap()).unwrap()
}

/// Builds a synthetic 2-slide `.pptx` with configurable per-slide media, shared media,
/// layout media, and chart/embedding parts.
struct FixtureSpec {
    with_shared_image: bool,
    with_unique_media_on_slide2: bool,
    with_layout_media: bool,
    with_chart_and_ole_on_slide2: bool,
}

fn build_two_slide_pptx(spec: &FixtureSpec) -> Vec<u8> {
    let mut zw = ZipWriter::new();

    let mut overrides = String::from(
        r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#,
    );
    if spec.with_chart_and_ole_on_slide2 {
        overrides.push_str(
            r#"
  <Override PartName="/ppt/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#,
        );
    }

    let content_types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Default Extension="mp4" ContentType="video/mp4"/>
  <Default Extension="bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/>
  {overrides}
</Types>"#
    );
    add_part(&mut zw, "[Content_Types].xml", content_types.as_bytes());

    add_part(
        &mut zw,
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#,
    );

    add_part(
        &mut zw,
        "ppt/presentation.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId2"/>
    <p:sldId id="257" r:id="rId3"/>
  </p:sldIdLst>
  <p:sldSz cx="9144000" cy="6858000"/>
  <p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>"#,
    );

    add_part(
        &mut zw,
        "ppt/_rels/presentation.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
</Relationships>"#,
    );

    add_part(
        &mut zw,
        "ppt/theme/theme1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office">
  <a:themeElements>
    <a:clrScheme name="Office">
      <a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2>
      <a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2>
      <a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4>
      <a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="Office">
      <a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Office">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#,
    );

    add_part(
        &mut zw,
        "ppt/slideMasters/slideMaster1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"#,
    );

    add_part(
        &mut zw,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#,
    );

    let layout_bg = if spec.with_layout_media {
        r#"<p:bg><p:bgPr><a:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></a:blipFill><a:effectLst/></p:bgPr></p:bg>"#
    } else {
        ""
    };
    let layout_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank">
  <p:cSld>{layout_bg}<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
</p:sldLayout>"#
    );
    add_part(&mut zw, "ppt/slideLayouts/slideLayout1.xml", layout_xml.as_bytes());

    let layout_rels = if spec.with_layout_media {
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/layout_bg.png"/>
</Relationships>"#
    } else {
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#
    };
    add_part(&mut zw, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", layout_rels.as_bytes());

    if spec.with_layout_media {
        add_part(&mut zw, "ppt/media/layout_bg.png", TINY_PNG);
    }

    // Slide 1
    let mut s1_shapes = String::new();
    let mut s1_rels = String::from(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    );
    if spec.with_shared_image {
        s1_shapes.push_str(
            r#"<p:pic>
      <p:nvPicPr><p:cNvPr id="2" name="SharedImg"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr><a:xfrm><a:off x="457200" y="457200"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
    </p:pic>"#,
        );
        s1_rels.push_str(
            r#"
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/shared.png"/>"#,
        );
        add_part(&mut zw, "ppt/media/shared.png", TINY_PNG);
    }
    let s1_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{s1_shapes}</p:spTree></p:cSld>
</p:sld>"#
    );
    add_part(&mut zw, "ppt/slides/slide1.xml", s1_xml.as_bytes());
    add_part(
        &mut zw,
        "ppt/slides/_rels/slide1.xml.rels",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  {s1_rels}
</Relationships>"#
        )
        .as_bytes(),
    );

    // Slide 2 (the slide to be deleted)
    let mut s2_shapes = String::new();
    let mut s2_rels = String::from(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    );
    if spec.with_shared_image {
        s2_shapes.push_str(
            r#"<p:pic>
      <p:nvPicPr><p:cNvPr id="2" name="SharedImg2"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr><a:xfrm><a:off x="457200" y="457200"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
    </p:pic>"#,
        );
        s2_rels.push_str(
            r#"
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/shared.png"/>"#,
        );
    }
    if spec.with_unique_media_on_slide2 {
        s2_shapes.push_str(
            r#"<p:pic>
      <p:nvPicPr><p:cNvPr id="3" name="UniqueVideo"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId3"/></p:nvPr></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId4"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr><a:xfrm><a:off x="1828800" y="457200"/><a:ext cx="1828800" cy="1371600"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
    </p:pic>"#,
        );
        s2_rels.push_str(
            r#"
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/video" Target="../media/unique_video.mp4"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/unique_poster.png"/>"#,
        );
        // 220 KiB incompressible video payload + 40 KiB unique image payload
        let mut poster = TINY_PNG.to_vec();
        poster.extend_from_slice(&pseudo_random_bytes(461_2, 40 * 1024));
        add_part(&mut zw, "ppt/media/unique_video.mp4", &pseudo_random_bytes(461_1, 220 * 1024));
        add_part(&mut zw, "ppt/media/unique_poster.png", &poster);
    }
    if spec.with_chart_and_ole_on_slide2 {
        s2_shapes.push_str(
            r#"<p:graphicFrame>
      <p:nvGraphicFramePr><p:cNvPr id="4" name="Chart 1"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>
      <p:xfrm><a:off x="457200" y="2000000"/><a:ext cx="3657600" cy="2286000"/></p:xfrm>
      <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId5"/></a:graphicData></a:graphic>
    </p:graphicFrame>"#,
        );
        s2_rels.push_str(
            r#"
  <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/>
  <Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject" Target="../embeddings/oleObject1.bin"/>"#,
        );
        add_part(
            &mut zw,
            "ppt/charts/chart1.xml",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>10</c:v></c:pt></c:numLit></c:val></c:ser></c:barChart></c:plotArea></c:chart>
</c:chartSpace>"#,
        );
        add_part(&mut zw, "ppt/embeddings/oleObject1.bin", &pseudo_random_bytes(461_3, 96 * 1024));
    }

    let s2_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{s2_shapes}</p:spTree></p:cSld>
</p:sld>"#
    );
    add_part(&mut zw, "ppt/slides/slide2.xml", s2_xml.as_bytes());
    add_part(
        &mut zw,
        "ppt/slides/_rels/slide2.xml.rels",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  {s2_rels}
</Relationships>"#
        )
        .as_bytes(),
    );

    zw.finish().unwrap()
}

fn delete_slide2_and_save(original: Vec<u8>) -> Vec<u8> {
    let opened = ibis_formats::open(original).expect("open synthetic pptx");
    assert_eq!(opened.presentation.slides.len(), 2, "fixture must have 2 slides");
    let slide2 = opened.presentation.slides[1].id;
    let mut doc = Document::new(opened.presentation.clone());
    doc.execute(vec![Command::DeleteSlide { slide: slide2 }]).unwrap();
    assert_eq!(doc.presentation().slides.len(), 1);
    opened
        .source
        .save(doc.presentation(), SaveOptions::default())
        .expect("save pptx after deleting slide 2")
}

/// T15: Deleting a slide with unique video + image media prunes those `ppt/media/*` parts
/// and shrinks the saved `.pptx` file size by the removed payload.
#[test]
fn issue461_t15_delete_slide_prunes_unreferenced_video_and_image_media() {
    let original = build_two_slide_pptx(&FixtureSpec {
        with_shared_image: true,
        with_unique_media_on_slide2: true,
        with_layout_media: false,
        with_chart_and_ole_on_slide2: false,
    });
    let orig_size = original.len();
    assert!(orig_size > 250 * 1024, "fixture should contain >250 KiB media, got {orig_size}");

    let saved = delete_slide2_and_save(original);
    let parts = zip_part_names(&saved);

    assert!(
        !parts.iter().any(|p| p == "ppt/media/unique_video.mp4"),
        "orphaned video part must be pruned on save; parts={parts:?}"
    );
    assert!(
        !parts.iter().any(|p| p == "ppt/media/unique_poster.png"),
        "orphaned poster image part must be pruned on save; parts={parts:?}"
    );
    assert!(
        saved.len() + 200 * 1024 < orig_size,
        "saved .pptx size ({} B) must drop by >200 KiB from original ({orig_size} B)",
        saved.len()
    );
    // Surviving slide must still reopen cleanly.
    let reopened = ibis_formats::open(saved).expect("reopen saved pptx");
    assert_eq!(reopened.presentation.slides.len(), 1);
}

/// T16 (Guard): Media shared by both Slide 1 and Slide 2 MUST NOT be deleted when Slide 2 is removed.
#[test]
fn issue461_t16_delete_slide_keeps_shared_media_referenced_by_other_slide() {
    let original = build_two_slide_pptx(&FixtureSpec {
        with_shared_image: true,
        with_unique_media_on_slide2: true,
        with_layout_media: false,
        with_chart_and_ole_on_slide2: false,
    });
    let saved = delete_slide2_and_save(original);
    let parts = zip_part_names(&saved);
    assert!(
        parts.iter().any(|p| p == "ppt/media/shared.png"),
        "shared media still referenced by slide 1 must be preserved; parts={parts:?}"
    );
    let reopened = ibis_formats::open(saved).expect("reopen saved pptx");
    assert_eq!(reopened.presentation.slides.len(), 1);
    assert!(
        !reopened.presentation.media.is_empty(),
        "slide 1's shared picture media must remain loadable"
    );
}

/// T17 (Guard): Media referenced by `slideLayout1` (or `slideMaster1`) MUST NOT be deleted
/// when a slide is removed.
#[test]
fn issue461_t17_delete_slide_keeps_layout_and_master_media() {
    let original = build_two_slide_pptx(&FixtureSpec {
        with_shared_image: false,
        with_unique_media_on_slide2: true,
        with_layout_media: true,
        with_chart_and_ole_on_slide2: false,
    });
    let saved = delete_slide2_and_save(original);
    let parts = zip_part_names(&saved);
    assert!(
        parts.iter().any(|p| p == "ppt/media/layout_bg.png"),
        "layout background media must never be pruned; parts={parts:?}"
    );
}

/// T18: Deleting a slide with unique chart and OLE embedding parts prunes those parts
/// and removes their `[Content_Types].xml` overrides.
#[test]
fn issue461_t18_delete_slide_prunes_orphan_chart_and_embedding_parts() {
    let original = build_two_slide_pptx(&FixtureSpec {
        with_shared_image: false,
        with_unique_media_on_slide2: false,
        with_layout_media: false,
        with_chart_and_ole_on_slide2: true,
    });
    let orig_size = original.len();
    let saved = delete_slide2_and_save(original);
    let parts = zip_part_names(&saved);

    assert!(
        !parts.iter().any(|p| p == "ppt/charts/chart1.xml"),
        "orphaned chart part must be pruned; parts={parts:?}"
    );
    assert!(
        !parts.iter().any(|p| p == "ppt/embeddings/oleObject1.bin"),
        "orphaned OLE embedding part must be pruned; parts={parts:?}"
    );
    let ct = zip_part_text(&saved, "[Content_Types].xml");
    assert!(
        !ct.contains("/ppt/charts/chart1.xml"),
        "stale Content_Types override for deleted chart must be removed"
    );
    assert!(
        saved.len() + 80 * 1024 < orig_size,
        "saved .pptx size ({} B) must drop by >80 KiB from original ({orig_size} B)",
        saved.len()
    );
}

/// T19 (Guard): Deleting a plain slide with no media saves a valid 1-slide `.pptx`.
#[test]
fn issue461_t19_delete_plain_slide_without_media_saves_valid_pptx() {
    let original = build_two_slide_pptx(&FixtureSpec {
        with_shared_image: false,
        with_unique_media_on_slide2: false,
        with_layout_media: false,
        with_chart_and_ole_on_slide2: false,
    });
    let saved = delete_slide2_and_save(original);
    let parts = zip_part_names(&saved);
    assert!(parts.iter().any(|p| p == "ppt/slides/slide1.xml"));
    assert!(!parts.iter().any(|p| p == "ppt/slides/slide2.xml"));
    let reopened = ibis_formats::open(saved).expect("reopen plain saved pptx");
    assert_eq!(reopened.presentation.slides.len(), 1);
}
