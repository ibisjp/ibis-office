// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #402 (design: `tasks/doc/test-design/issue-402-ole-object-preview.md`): an embedded OLE object of a document (`w:object`: a MathType equation,
//! `Equation.3`, an embedded sheet) is drawn by its preview picture (`v:imagedata`), inline, and kept as it was on save. The synthetic document is
//! after masanork's test in sorane-dev/docs 7d5de83 (CLA agreed 2026-11-13); the reporter's `thesis-euler.docx` is read when it is in
//! `test/github-issue/402/` (not committed).

use std::sync::Arc;

use ibis_doc_model::{Block, EmuSize, FlowDocument, FlowRunKind, Presentation};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

const EMU_PER_TWIP: i64 = 635;
const EMU_PER_PT: i64 = 12_700;

/// A 1 x 1 PNG.
const PNG: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
    0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6,
    0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const OLE: &[u8] = b"SYNTHETIC-MATHTYPE-OLE-STREAM-V1";

fn object(style: Option<&str>, prog_id: &str, image: Option<&str>, n: u32) -> String {
    let style = style.map(|s| format!(" style=\"{s}\"")).unwrap_or_default();
    let image = image.map(|rid| format!("<v:imagedata r:id=\"{rid}\" o:title=\"\"/>")).unwrap_or_default();
    format!(
        "<w:object w:dxaOrig=\"1440\" w:dyaOrig=\"480\"><v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\"/>\
         <v:shape id=\"_x0000_i10{n}\" type=\"#_x0000_t75\"{style} o:ole=\"\">{image}</v:shape>\
         <o:OLEObject Type=\"Embed\" ProgID=\"{prog_id}\" ShapeID=\"_x0000_i10{n}\" DrawAspect=\"Content\" ObjectID=\"_{n}\" r:id=\"rId2\"/></w:object>"
    )
}

/// Paragraph 1: "Inline: " + an object with a VML size + "."; paragraph 2: one with no style (its dxaOrig / dyaOrig); paragraph 3: one with no preview and
/// one whose preview's relationship is not there.
fn synthetic() -> Vec<u8> {
    let body = format!(
        "<w:p><w:r><w:t xml:space=\"preserve\">Inline: </w:t></w:r><w:r>{}</w:r><w:r><w:t>.</w:t></w:r></w:p>\
         <w:p><w:r>{}</w:r></w:p>\
         <w:p><w:r><w:t>none</w:t></w:r><w:r>{}</w:r><w:r>{}</w:r></w:p>",
        object(Some("width:48pt;height:18pt"), "Equation.DSMT4", Some("rId1"), 1),
        object(None, "Equation.3", Some("rId1"), 2),
        object(Some("width:10pt;height:10pt"), "Excel.Sheet.12", None, 3),
        object(Some("width:10pt;height:10pt"), "Equation.3", Some("rId9"), 4),
    );
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:v=\"urn:schemas-microsoft-com:vml\" \
         xmlns:o=\"urn:schemas-microsoft-com:office:office\"><w:body>{body}</w:body></w:document>"
    );
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/></Relationships>";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"bin\" ContentType=\"application/vnd.openxmlformats-officedocument.oleObject\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let root = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let mut z = ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", &PNG[..]),
        ("word/embeddings/oleObject1.bin", OLE),
    ] {
        z.add(name, ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    z.finish().unwrap()
}

fn flow(p: &Presentation) -> &FlowDocument {
    p.flow.as_deref().expect("a document")
}

/// The pictures of each paragraph of the body.
fn pictures(p: &Presentation) -> Vec<Vec<EmuSize>> {
    flow(p)
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.runs.iter().filter_map(|r| if let FlowRunKind::Picture { size, .. } = r.kind { Some(size) } else { None }).collect()),
            _ => None,
        })
        .collect()
}

/// The `w:object` elements of a document.xml, as written.
fn objects(xml: &str) -> Vec<String> {
    xml.match_indices("<w:object").map(|(i, _)| xml[i..i + xml[i..].find("</w:object>").unwrap() + "</w:object>".len()].to_string()).collect()
}

/// T1, T2 (the synthetic file), T7: the preview is an inline picture at the VML size, else dxaOrig / dyaOrig; one with no preview or a broken one is skipped.
#[test]
fn issue402_object_previews_are_inline_pictures() {
    let opened = ibis_formats::open(synthetic()).unwrap();
    assert_eq!(
        pictures(&opened.presentation),
        vec![vec![EmuSize::new(48 * EMU_PER_PT, 18 * EMU_PER_PT)], vec![EmuSize::new(1440 * EMU_PER_TWIP, 480 * EMU_PER_TWIP)], vec![]],
    );
}

/// T7, T8: saved with no edit, and with a letter of the paragraph changed, the w:object elements and the embedding are the same bytes (the ones with no preview too).
#[test]
fn issue402_objects_survive_save_byte_for_byte() {
    let data = synthetic();
    let original = String::from_utf8(Package::open(data.clone()).unwrap().read("word/document.xml").unwrap()).unwrap();
    let opened = ibis_formats::open(data).unwrap();
    let unchanged = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    let mut edited = opened.presentation.clone();
    {
        let flow = Arc::make_mut(edited.flow.as_mut().unwrap());
        let Block::Paragraph(p) = &mut flow.body[0] else { panic!("a paragraph") };
        let FlowRunKind::Text(t) = &mut p.runs[0].kind else { panic!("text") };
        *t = "Edited: ".into();
    }
    let edited_bytes = opened.source.save(&edited, SaveOptions::default()).unwrap();
    for (what, bytes) in [("unchanged", unchanged), ("edited", edited_bytes)] {
        let package = Package::open(bytes).unwrap();
        let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
        assert_eq!(objects(&xml), objects(&original), "{what}: the w:object elements");
        assert_eq!(package.read("word/embeddings/oleObject1.bin").unwrap(), OLE, "{what}: the embedding");
        assert_eq!(package.read("word/media/image1.png").unwrap(), PNG, "{what}: the preview");
        if what == "edited" {
            assert!(xml.contains("Edited: "), "the edit is saved");
        }
    }
}

/// T12 (R10, the file side): a picture made bigger is saved with the new size in the VML shape's style (Word reads its size there); its other keys stay.
#[test]
fn issue402_resized_object_writes_its_vml_size() {
    let opened = ibis_formats::open(synthetic()).unwrap();
    let mut edited = opened.presentation.clone();
    {
        let flow = Arc::make_mut(edited.flow.as_mut().unwrap());
        let Block::Paragraph(p) = &mut flow.body[0] else { panic!("a paragraph") };
        let FlowRunKind::Picture { size, .. } = &mut p.runs[1].kind else { panic!("the picture") };
        *size = EmuSize::new(96 * EMU_PER_PT, 36 * EMU_PER_PT);
    }
    let bytes = opened.source.save(&edited, SaveOptions::default()).unwrap();
    let xml = String::from_utf8(Package::open(bytes.clone()).unwrap().read("word/document.xml").unwrap()).unwrap();
    let first = &objects(&xml)[0];
    assert!(first.contains("style=\"width:96pt;height:36pt\""), "{first}");
    assert!(first.contains("ProgID=\"Equation.DSMT4\""), "still the OLE object: {first}");
    assert_eq!(pictures(&ibis_formats::open(bytes).unwrap().presentation)[0], vec![EmuSize::new(96 * EMU_PER_PT, 36 * EMU_PER_PT)], "read back");
}

/// T1 on the reporter's file (when it is here): three MathType equations, three pictures at their VML sizes.
#[test]
fn issue402_mathtype_objects_are_inline_pictures() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402/thesis-euler.docx");
    let Ok(data) = std::fs::read(&path) else {
        eprintln!("skipped: {} is not here", path.display());
        return;
    };
    let package = Package::open(data.clone()).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let expected: Vec<EmuSize> = objects(&xml)
        .iter()
        .map(|o| {
            let shape = &o[o.find("<v:shape ").unwrap()..];
            let style = &shape[shape.find(" style=\"").unwrap() + 8..];
            let style = &style[..style.find('"').unwrap()];
            let len = |key: &str| -> i64 {
                let v = style.split(';').find_map(|p| p.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string())).unwrap();
                (v.trim_end_matches("pt").parse::<f64>().unwrap() * EMU_PER_PT as f64).round() as i64
            };
            EmuSize::new(len("width"), len("height"))
        })
        .collect();
    assert_eq!(expected.len(), 3, "three equations in the file");
    let opened = ibis_formats::open(data).unwrap();
    // The equations are in tables' cells too: every picture of the body, in document order.
    fn walk(blocks: &[Block], out: &mut Vec<EmuSize>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => out.extend(p.runs.iter().filter_map(|r| match &r.kind {
                FlowRunKind::Picture { size, .. } => Some(*size),
                FlowRunKind::Math { ole: Some(ole), .. } => ole.preview.map(|(_, size)| size),
                _ => None,
            })),
                Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, out)),
            }
        }
    }
    let mut got = Vec::new();
    walk(&flow(&opened.presentation).body, &mut got);
    assert_eq!(got, expected);
    // T8 on the reporter's file: saved, the three w:object elements, the embeddings and the previews are as they were.
    let saved = Package::open(opened.source.save(&opened.presentation, SaveOptions::default()).unwrap()).unwrap();
    assert_eq!(objects(&String::from_utf8(saved.read("word/document.xml").unwrap()).unwrap()), objects(&xml));
    for n in 1..=3 {
        for part in [format!("word/embeddings/oleObject{n}.bin"), format!("word/media/image{n}.png")] {
            assert_eq!(saved.read(&part).unwrap(), package.read(&part).unwrap(), "{part}");
        }
    }
}

/// T3 (the issue's `thesis-euler.docx`): a `w:pPr` after the paragraph's first run is not read, as Word reads it (its heading's pPr — centred, space
/// before — after a run: Word's 標準, left, no space before; `scripts/issue402/ppr_word.ps1`). The one in its place is.
#[test]
fn issue402_paragraph_properties_after_a_run_are_not_read() {
    let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>\
        <w:p><w:r><w:t>late</w:t></w:r><w:pPr><w:spacing w:before=\"240\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:t> heading</w:t></w:r></w:p>\
        <w:p><w:pPr><w:spacing w:before=\"240\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>in its place</w:t></w:r></w:p></w:body></w:document>";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let root = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let mut z = ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        z.add(name, ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    let opened = ibis_formats::open(z.finish().unwrap()).unwrap();
    let paragraphs: Vec<_> = flow(&opened.presentation).body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect();
    assert_eq!(paragraphs.len(), 2);
    assert_eq!((paragraphs[0].space_before, format!("{:?}", paragraphs[0].align)), (0, "Left".to_string()), "after a run: not read, {:?}", paragraphs[0].text());
    assert_eq!(paragraphs[1].space_before, 240 * 635, "in its place: read");
    assert_eq!(format!("{:?}", paragraphs[1].align), "Center");
}
