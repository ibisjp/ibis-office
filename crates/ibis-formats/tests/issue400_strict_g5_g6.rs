// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 — Strict OOXML, G5 paragraph autospacing inheritance, and G6 hidden text (`w:vanish`, `w:specVanish`, `w:webHidden`)
//! format-layer read & save tests (`tasks/doc/test-design/issue-400-g5-g6-strict-baseline.md`).

use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowPos, FlowRunKind, Link, Rgb};
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new();
    for (name, bytes) in entries {
        w.add(name, EntryMeta::new(), bytes).expect("add zip entry");
    }
    w.finish().expect("finish zip")
}

/// 1x1 red PNG for Strict OOXML embedded picture testing.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn strict_docx_bytes() -> Vec<u8> {
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>
  <Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>
  <Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
</Types>"#;

    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdStyles" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rIdComments" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/comments" Target="comments.xml"/>
  <Relationship Id="rIdHeader" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdTheme" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/theme" Target="theme/theme1.xml"/>
  <Relationship Id="rIdImg" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/image" Target="media/pixel.png"/>
  <Relationship Id="rIdLink" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/hyperlink" Target="https://example.com/strict" TargetMode="External"/>
</Relationships>"#;

    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="1F4E79"/></w:rPr>
  </w:style>
</w:styles>"#;

    const COMMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main">
  <w:comment w:id="1" w:author="Reviewer" w:initials="RV" w:date="2026-12-13T00:00:00Z">
    <w:p><w:r><w:t>Strict comment note</w:t></w:r></w:p>
  </w:comment>
</w:comments>"#;

    const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main">
  <w:p><w:r><w:t>Strict Header</w:t></w:r></w:p>
</w:hdr>"#;

    const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://purl.oclc.org/ooxml/drawingml/main" name="StrictTheme">
  <a:themeElements>
    <a:clrScheme name="StrictColors">
      <a:dk1><a:srgbClr val="111111"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="222222"/></a:dk2>
      <a:lt2><a:srgbClr val="EEEEEE"/></a:lt2>
      <a:accent1><a:srgbClr val="CC3300"/></a:accent1>
      <a:accent2><a:srgbClr val="0066CC"/></a:accent2>
      <a:accent3><a:srgbClr val="339933"/></a:accent3>
      <a:accent4><a:srgbClr val="9933CC"/></a:accent4>
      <a:accent5><a:srgbClr val="009999"/></a:accent5>
      <a:accent6><a:srgbClr val="CC9900"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink>
      <a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="StrictFonts">
      <a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="StrictFmt"><a:fillStyleLst/><a:lnStyleLst/><a:effectStyleLst/><a:bgFillStyleLst/></a:fmtScheme>
  </a:themeElements>
</a:theme>"#;

    const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document
  xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main"
  xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships"
  xmlns:wp="http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing"
  xmlns:a="http://purl.oclc.org/ooxml/drawingml/main"
  xmlns:pic="http://purl.oclc.org/ooxml/drawingml/picture"
  xmlns:m="http://purl.oclc.org/ooxml/officeDocument/math">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:commentRangeStart w:id="1"/>
      <w:r><w:t>Strict Heading</w:t></w:r>
      <w:commentRangeEnd w:id="1"/>
      <w:r><w:commentReference w:id="1"/></w:r>
    </w:p>
    <w:p>
      <w:hyperlink r:id="rIdLink"><w:r><w:t>Strict Link</w:t></w:r></w:hyperlink>
    </w:p>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:inline>
            <wp:extent cx="914400" cy="914400"/>
            <wp:docPr id="1" name="Pixel"/>
            <a:graphic>
              <a:graphicData uri="http://purl.oclc.org/ooxml/drawingml/picture">
                <pic:pic>
                  <pic:nvPicPr><pic:cNvPr id="1" name="pixel.png"/><pic:cNvPicPr/></pic:nvPicPr>
                  <pic:blipFill><a:blip r:embed="rIdImg"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
                  <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
                </pic:pic>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:p>
      <m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>
    </w:p>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdHeader"/>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", DOCUMENT.as_bytes()),
        ("word/styles.xml", STYLES.as_bytes()),
        ("word/comments.xml", COMMENTS.as_bytes()),
        ("word/header1.xml", HEADER.as_bytes()),
        ("word/theme/theme1.xml", THEME.as_bytes()),
        ("word/media/pixel.png", TINY_PNG),
    ])
}

#[test]
fn strict_ooxml_docx_reads_all_parts_and_survives_edit_save_roundtrip() {
    let bytes = strict_docx_bytes();
    let opened = ibis_formats::open(bytes).expect("Strict OOXML .docx must open");
    let flow = opened.presentation.flow.as_ref().expect("Strict OOXML .docx must open as FlowDocument");

    // 1. Heading style + comment markers (commentRangeStart + text + commentRangeEnd + commentReference)
    let paras: Vec<_> = flow.body.iter().filter_map(|b| match b {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }).collect();
    assert_eq!(paras.len(), 4);
    let heading_run = paras[0]
        .runs
        .iter()
        .find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "Strict Heading"))
        .expect("Strict Heading text run");
    assert_eq!(paras[0].style.as_deref(), Some("Heading1"));
    assert!(heading_run.style.bold, "Heading1 bold resolved from Strict styles.xml");
    assert_eq!(heading_run.style.color, Rgb(0x1F4E79), "Heading1 color resolved");
    assert!(
        paras[0].runs.iter().any(|r| matches!(r.kind, FlowRunKind::CommentStart(1)))
            && paras[0].runs.iter().any(|r| matches!(r.kind, FlowRunKind::CommentEnd(1)))
            && paras[0].runs.iter().any(|r| matches!(r.kind, FlowRunKind::CommentRef(1))),
        "Strict comment markers must be read"
    );
    assert_eq!(flow.comments.len(), 1);
    assert_eq!(flow.comments[0].author, "Reviewer");
    let comment_text = match &flow.comments[0].blocks[0] {
        Block::Paragraph(p) => p.text(),
        _ => String::new(),
    };
    assert_eq!(comment_text, "Strict comment note");

    // 2. Hyperlink (Strict r:id)
    assert_eq!(paras[1].text(), "Strict Link");
    assert_eq!(paras[1].runs[0].link, Some(Link::Url("https://example.com/strict".into())));

    // 3. Embedded picture (Strict r:embed)
    assert!(
        paras[2].runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })),
        "Strict picture run must be read"
    );
    assert!(opened.presentation.media.iter().any(|m| m.data.as_ref() == TINY_PNG), "Strict PNG bytes loaded");

    // 4. Math (Strict OMML)
    assert!(
        paras[3].runs.iter().any(|r| matches!(r.kind, FlowRunKind::Math { .. })),
        "Strict OMML math must be read"
    );

    // 5. Header (Strict headerReference)
    let hdr_text = match &flow.header[0] {
        Block::Paragraph(p) => p.text(),
        _ => String::new(),
    };
    assert_eq!(hdr_text, "Strict Header");

    // 6. Theme colors resolved from Strict theme1.xml
    assert_eq!(
        opened.presentation.theme_colors.iter().find(|(k, _)| k == "accent1").map(|(_, c)| *c),
        Some(Rgb(0xCC3300))
    );

    // 7. Edit -> save -> reopen roundtrip keeps all Strict parts intact.
    let mut doc = Document::new(opened.presentation.clone());
    let first_id = paras[0].id;
    let insert_at = 1 + "Strict Heading".chars().count();
    doc.execute(vec![Command::Flow(FlowCommand::InsertText {
        at: FlowPos::new(first_id, insert_at),
        text: " Edited".into(),
        format: None,
    })])
    .expect("edit Strict doc");
    let saved = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).expect("save Strict doc");
    let reopened = ibis_formats::open(saved).expect("reopen saved Strict doc");
    let rflow = reopened.presentation.flow.as_ref().expect("reopened Strict doc is FlowDocument");
    let rparas: Vec<_> = rflow.body.iter().filter_map(|b| match b {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }).collect();
    assert!(
        rparas[0].runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "Strict Heading Edited")),
        "edited Strict text must survive save/reopen (got {:?})",
        rparas[0].text()
    );
    assert_eq!(rparas[1].runs[0].link, Some(Link::Url("https://example.com/strict".into())));
    assert!(rparas[2].runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })));
    assert!(rparas[3].runs.iter().any(|r| matches!(r.kind, FlowRunKind::Math { .. })));
    assert_eq!(rflow.comments.len(), 1);
    assert!(!rflow.header.is_empty());
}

#[test]
fn g5_explicit_autospacing_zero_overrides_inherited_style_and_restores_before_after() {
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;
    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="AutoStyle">
    <w:name w:val="AutoStyle"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1"/></w:pPr>
  </w:style>
</w:styles>"#;
    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
  <w:p><w:pPr><w:pStyle w:val="AutoStyle"/></w:pPr><w:r><w:t>Inherited</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="AutoStyle"/><w:spacing w:beforeAutospacing="0" w:afterAutospacing="0"/></w:pPr><w:r><w:t>ExplicitOffNoAttr</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="AutoStyle"/><w:spacing w:beforeAutospacing="0" w:before="120" w:afterAutospacing="false" w:after="0"/></w:pPr><w:r><w:t>ExplicitOff120</w:t></w:r></w:p>
  <w:sectPr/>
</w:body></w:document>"#;

    let bytes = make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", DOC.as_bytes()),
        ("word/styles.xml", STYLES.as_bytes()),
    ]);
    let opened = ibis_formats::open(bytes).expect("open g5 style override");
    let flow = opened.presentation.flow.as_ref().unwrap();
    let paras: Vec<_> = flow.body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p), _ => None }).collect();
    // P0: inherits auto_before/after = true, base before/after = 100 twips
    assert!(paras[0].auto_before && paras[0].auto_after);
    assert_eq!(paras[0].space_before, 100 * 635);
    assert_eq!(paras[0].space_after, 100 * 635);
    // P1: explicit beforeAutospacing="0" / afterAutospacing="0" turns auto off and restores inherited 100 twips (5 pt)
    assert!(!paras[1].auto_before && !paras[1].auto_after);
    assert_eq!(paras[1].space_before, 100 * 635);
    assert_eq!(paras[1].space_after, 100 * 635);
    // P2: explicit beforeAutospacing="0" before="120" -> 6 pt, after="0" -> 0 pt
    assert!(!paras[2].auto_before && !paras[2].auto_after);
    assert_eq!(paras[2].space_before, 120 * 635);
    assert_eq!(paras[2].space_after, 0);
}

#[test]
fn g6_vanish_spec_vanish_and_web_hidden_roundtrip_without_loss() {
    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
  <w:p><w:r><w:t>Editable</w:t></w:r></w:p>
  <w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:rPr><w:vanish/></w:rPr><w:t>HiddenRun</w:t></w:r></w:p>
  <w:p><w:pPr><w:rPr><w:specVanish/></w:rPr></w:pPr></w:p>
  <w:p><w:r><w:rPr><w:webHidden/></w:rPr><w:t>WebOnlyHidden</w:t></w:r></w:p>
  <w:sectPr/>
</w:body></w:document>"#;

    let bytes = make_zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/document.xml", DOC.as_bytes()),
    ]);
    let opened = ibis_formats::open(bytes).expect("open g6");
    let flow = opened.presentation.flow.as_ref().unwrap();
    let paras: Vec<_> = flow.body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p), _ => None }).collect();
    assert!(paras[1].mark.hidden && paras[1].runs[0].style.hidden);
    assert!(paras[2].mark.spec_vanish && !paras[2].mark.hidden);
    assert!(!paras[3].runs[0].style.hidden && paras[3].runs[0].style.web_hidden);

    // Edit P0, save, reopen -> vanish / specVanish / webHidden survive.
    let mut doc = Document::new(opened.presentation.clone());
    doc.execute(vec![Command::Flow(FlowCommand::InsertText {
        at: FlowPos::new(paras[0].id, 8),
        text: "!".into(),
        format: None,
    })])
    .unwrap();
    let saved = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).expect("save g6");
    let reopened = ibis_formats::open(saved).expect("reopen g6");
    let rflow = reopened.presentation.flow.as_ref().unwrap();
    let rparas: Vec<_> = rflow.body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p), _ => None }).collect();
    assert_eq!(rparas[0].text(), "Editable!");
    assert!(rparas[1].mark.hidden && rparas[1].runs[0].style.hidden);
    assert!(rparas[2].mark.spec_vanish);
    assert!(!rparas[3].runs[0].style.hidden && rparas[3].runs[0].style.web_hidden);
}
