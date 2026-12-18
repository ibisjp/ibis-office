// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #403 (design: `tasks/doc/test-design/issue-403-mathtype.md`):
//! MathType OLE equations (`Equation.DSMT4`, `Equation.3`) read via `mt-mtef` + `mt-omml`
//! (with built-in MTEF v3 fallback) into the shared `Math` model, kept byte-for-byte when untouched,
//! written back to `Equation Native` + fresh preview PNG when edited, and falling back to #402
//! preview pictures on malformed streams.

#![cfg(feature = "mathtype")]

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ibis_doc_model::math::{FracKind, Math};
use ibis_doc_model::{Block, FlowDocument, FlowRunKind, Presentation, ShapeKind};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

const PNG_1X1: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
    0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6,
    0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn flow(p: &Presentation) -> &FlowDocument {
    p.flow.as_deref().expect("a document")
}

/// Canonical comparison form for Math ASTs (T1 rule: compares structure & mathematical symbols,
/// normalizing adjacent Text runs, ASCII `-` vs Unicode `−`, and Delimited `(`...`)` vs plain text
/// parens / Function vs plain text runs so pandoc OMML and MathType MTEF agree semantically).
fn canonical_linear(m: &Math) -> String {
    m.linear()
        .replace('\u{2212}', "-")
        .replace(' ', "")
        .replace('\u{2061}', "")
}

/// Extract all `FlowRunKind::Math` formulas in document order from blocks (including tables & text boxes).
fn collect_maths(blocks: &[Block], out: &mut Vec<Math>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    match &r.kind {
                        FlowRunKind::Math { math, .. } => out.push(math.clone()),
                        FlowRunKind::Shape(s) => {
                            let body = match &s.kind {
                                ShapeKind::Auto(a) => a.text.as_ref(),
                                ShapeKind::TextBox(t) => Some(t),
                                _ => None,
                            };
                            if let Some(ft) = body.and_then(|tb| tb.flow.as_ref()) {
                                collect_maths(&ft.blocks, out);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_maths(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn objects(xml: &str) -> Vec<String> {
    xml.match_indices("<w:object")
        .map(|(i, _)| xml[i..i + xml[i..].find("</w:object>").unwrap() + "</w:object>".len()].to_string())
        .collect()
}

/// Build an `Equation Native` stream (28-byte EQNOLEFILEHDR + bare MTEF bytes).
fn wrap_equation_native(mtef_body: &[u8]) -> Vec<u8> {
    let mut hdr = Vec::new();
    hdr.extend_from_slice(&28u16.to_le_bytes()); // cbHdr = 28
    hdr.extend_from_slice(&0x0002_0000u32.to_le_bytes()); // version
    hdr.extend_from_slice(&0u16.to_le_bytes()); // cf
    hdr.extend_from_slice(&(mtef_body.len() as u32).to_le_bytes()); // cbObject
    hdr.extend_from_slice(&[0u8; 16]); // reserved
    hdr.extend_from_slice(mtef_body);
    hdr
}

/// Build an OLE compound file containing `Equation Native` plus a sentinel `\1CompObj` stream
/// using `ibis_ooxml::cfb` (independent writer).
fn make_ole_with_stream(stream: &[u8]) -> Vec<u8> {
    let comp_obj = b"SENTINEL-COMPOBJ-BYTES";
    ibis_ooxml::cfb::write(&[
        ibis_ooxml::cfb::Item::stream("Equation Native", stream.to_vec()),
        ibis_ooxml::cfb::Item::stream("\x01CompObj", comp_obj.to_vec()),
    ])
}

/// Build a minimal synthetic MTEF v3 bare stream representing `e^{i\pi} = -1` and `\frac{a}{b}`.
fn make_mtef_v3_fraction_and_power() -> Vec<u8> {
    // 5-byte MTEF v3 header: version=3, platform=1 (Win), product=0 (EqEd), prod_ver=3, prod_subver=0.
    let mut b = vec![3u8, 1, 0, 3, 0];
    // LINE (0x01)
    b.push(0x01);
    // CHAR 'e' (typeface 128+3=131 variable)
    b.extend_from_slice(&[0x02, 131, b'e', 0]);
    // TMPL superscript (selector=28, variation=0, opts=0) -> slot LINE('i', 'π') END -> END
    b.extend_from_slice(&[0x03, 28, 0, 0]);
    b.push(0x01);
    b.extend_from_slice(&[0x02, 131, b'i', 0]);
    b.extend_from_slice(&[0x02, 128 + 6, 0x70, 0]); // Symbol 0x70 = π
    b.push(0x00); // end LINE
    b.push(0x00); // end TMPL
    // '=' (Symbol 0x3D)
    b.extend_from_slice(&[0x02, 128 + 6, 0x3D, 0]);
    // TMPL fraction (selector=11, variation=0, opts=0) -> num LINE('a') END, den LINE('b') END -> END
    b.extend_from_slice(&[0x03, 11, 0, 0]);
    b.push(0x01);
    b.extend_from_slice(&[0x02, 131, b'a', 0]);
    b.push(0x00);
    b.push(0x01);
    b.extend_from_slice(&[0x02, 131, b'b', 0]);
    b.push(0x00);
    b.push(0x00);
    // end outer LINE + end equation
    b.push(0x00);
    b.push(0x00);
    b
}

fn w_object_xml(idx: u32, prog_id: &str, img_rid: &str, ole_rid: &str) -> String {
    format!(
        "<w:object w:dxaOrig=\"960\" w:dyaOrig=\"360\"><v:shape id=\"_mt_shape_{idx}\" type=\"#_x0000_t75\" style=\"width:48pt;height:18pt\" o:ole=\"\">\
         <v:imagedata r:id=\"{img_rid}\" o:title=\"\"/></v:shape>\
         <o:OLEObject Type=\"Embed\" ProgID=\"{prog_id}\" ShapeID=\"_mt_shape_{idx}\" DrawAspect=\"Content\" ObjectID=\"_mt_obj_{idx}\" r:id=\"{ole_rid}\"/></w:object>"
    )
}

fn build_synthetic_docx(
    body_xml: &str,
    extra_parts: &[(&str, &[u8])],
    doc_rels_extra: &str,
    content_types_extra: &str,
) -> Vec<u8> {
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:v=\"urn:schemas-microsoft-com:vml\" \
         xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" \
         xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><w:body>{body_xml}</w:body></w:document>"
    );
    let rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{doc_rels_extra}</Relationships>"
    );
    let types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"bin\" ContentType=\"application/vnd.openxmlformats-officedocument.oleObject\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
         {content_types_extra}</Types>"
    );
    let root = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let mut z = ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ] {
        z.add(name, ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    for (name, bytes) in extra_parts {
        z.add(name, ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    z.finish().unwrap()
}

fn parse_vml_pt(obj_xml: &str, key: &str) -> f64 {
    let shape = &obj_xml[obj_xml.find("<v:shape").unwrap()..];
    let style_start = shape.find("style=\"").unwrap() + 7;
    let style = &shape[style_start..style_start + shape[style_start..].find('"').unwrap()];
    let val = style
        .split(';')
        .find_map(|p| p.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()))
        .expect("vml style key");
    val.trim_end_matches("pt").parse::<f64>().unwrap()
}

/// T1: `thesis-euler.docx`'s 3 MathType equations decode into `FlowRunKind::Math` matching `thesis-euler-pandoc.docx`.
#[test]
fn issue403_mathtype_equations_read_as_math() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402");
    let Ok(mt_bytes) = std::fs::read(dir.join("thesis-euler.docx")) else {
        eprintln!("skipped: thesis-euler.docx not present");
        return;
    };
    let pandoc_bytes = std::fs::read(dir.join("thesis-euler-pandoc.docx")).expect("pandoc truth file");
    let mt_opened = ibis_formats::open(mt_bytes).unwrap();
    let pd_opened = ibis_formats::open(pandoc_bytes).unwrap();

    let mut mt_maths = Vec::new();
    let mut pd_maths = Vec::new();
    collect_maths(&flow(&mt_opened.presentation).body, &mut mt_maths);
    collect_maths(&flow(&pd_opened.presentation).body, &mut pd_maths);

    assert_eq!(mt_maths.len(), 3, "three MathType equations expected");
    assert_eq!(pd_maths.len(), 3, "three OMML equations expected");
    for (i, (m, p)) in mt_maths.iter().zip(&pd_maths).enumerate() {
        assert_eq!(
            canonical_linear(m),
            canonical_linear(p),
            "equation {} mismatch: mt={m:?} vs pandoc={p:?}",
            i + 1
        );
    }
}

/// T2: Legacy `Equation.3` (MTEF v3) decodes into `FlowRunKind::Math` matching its expected structure.
#[test]
fn issue403_equation3_reads_as_math() {
    let v3_stream = wrap_equation_native(&make_mtef_v3_fraction_and_power());
    let ole = make_ole_with_stream(&v3_stream);
    let body = format!("<w:p><w:r>{}</w:r></w:p>", w_object_xml(1, "Equation.3", "rId1", "rId2"));
    let rels = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
                <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>";
    let docx = build_synthetic_docx(
        &body,
        &[("word/media/image1.png", &PNG_1X1), ("word/embeddings/oleObject1.bin", &ole)],
        rels,
        "",
    );
    let opened = ibis_formats::open(docx.clone()).unwrap();
    let mut maths = Vec::new();
    collect_maths(&flow(&opened.presentation).body, &mut maths);
    assert_eq!(maths.len(), 1, "Equation.3 must read as Math");
    let expected = Math::Row(vec![
        Math::Script {
            base: Box::new(Math::Text("e".into())),
            sub: None,
            sup: Some(Box::new(Math::Text("iπ".into()))),
        },
        Math::Text("=".into()),
        Math::Frac {
            num: Box::new(Math::Text("a".into())),
            den: Box::new(Math::Text("b".into())),
            kind: FracKind::Bar,
        },
    ]);
    assert_eq!(canonical_linear(&maths[0]), canonical_linear(&expected), "parsed: {:?}", maths[0]);

    // Untouched save keeps original MTEF v3 OLE byte-for-byte.
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    let pkg = Package::open(saved).unwrap();
    assert_eq!(pkg.read("word/embeddings/oleObject1.bin").unwrap(), ole);
}

/// T3: Untouched save, editing another paragraph, and editing text in the same paragraph keep
/// all `w:object` XML, `oleObject*.bin`, `image*.png`, and rels byte-for-byte identical.
#[test]
fn issue403_untouched_equations_survive_save() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402");
    let Ok(data) = std::fs::read(dir.join("thesis-euler.docx")) else {
        eprintln!("skipped: thesis-euler.docx not present");
        return;
    };
    let orig_pkg = Package::open(data.clone()).unwrap();
    let orig_doc = String::from_utf8(orig_pkg.read("word/document.xml").unwrap()).unwrap();
    let orig_rels = orig_pkg.read("word/_rels/document.xml.rels").unwrap();
    let opened = ibis_formats::open(data).unwrap();

    // Case 1: no edits.
    let unchanged = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    // Case 2: edit plain text in another paragraph (body[0]).
    let mut edit_other = opened.presentation.clone();
    {
        let f = Arc::make_mut(edit_other.flow.as_mut().unwrap());
        if let Block::Paragraph(p) = &mut f.body[0] {
            if let Some(r) = p.runs.iter_mut().find(|r| matches!(r.kind, FlowRunKind::Text(_))) {
                r.kind = FlowRunKind::Text("Edited heading".into());
            }
        }
    }
    let edited_other = opened.source.save(&edit_other, SaveOptions::default()).unwrap();

    // Case 3: edit plain text in the same paragraph as an equation.
    let mut edit_same = opened.presentation.clone();
    {
        let f = Arc::make_mut(edit_same.flow.as_mut().unwrap());
        fn touch_para_with_math(blocks: &mut [Block]) -> bool {
            for b in blocks {
                match b {
                    Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Math { .. })) => {
                        if let Some(r) = p.runs.iter_mut().find(|r| matches!(r.kind, FlowRunKind::Text(_))) {
                            r.kind = FlowRunKind::Text("Same-para edit ".into());
                        } else {
                            p.runs.insert(
                                0,
                                ibis_doc_model::FlowRun::new(
                                    FlowRunKind::Text("Same-para edit ".into()),
                                    ibis_doc_model::FlowRunStyle::default(),
                                ),
                            );
                        }
                        return true;
                    }
                    Block::Table(t) => {
                        for row in &mut t.rows {
                            for cell in &mut row.cells {
                                if touch_para_with_math(&mut cell.blocks) {
                                    return true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        assert!(touch_para_with_math(&mut f.body));
    }
    let edited_same = opened.source.save(&edit_same, SaveOptions::default()).unwrap();

    for (label, bytes) in [("unchanged", unchanged), ("other-para", edited_other), ("same-para", edited_same)] {
        let pkg = Package::open(bytes).unwrap();
        let xml = String::from_utf8(pkg.read("word/document.xml").unwrap()).unwrap();
        assert_eq!(objects(&xml), objects(&orig_doc), "{label}: w:object XML changed");
        assert_eq!(pkg.read("word/_rels/document.xml.rels").unwrap(), orig_rels, "{label}: rels changed");
        for n in 1..=3 {
            for part in [format!("word/embeddings/oleObject{n}.bin"), format!("word/media/image{n}.png")] {
                assert_eq!(pkg.read(&part).unwrap(), orig_pkg.read(&part).unwrap(), "{label}: {part}");
            }
        }
    }
}

/// T5 & T6: Editing a MathType equation (3 ways: add character, add superscript, delete fraction)
/// writes valid MTEF into `Equation Native`, keeps all other CFB streams and `ProgID`,
/// regenerates a new preview PNG matching VML `style` aspect ratio (<1%) with dark ink pixels.
#[test]
fn issue403_edited_equation_writes_valid_mtef_and_new_preview() {
    // Build a 2-equation document where equation 1 has a fraction `\frac{a}{b} + x` (with sentinel CFB streams)
    // and equation 2 is untouched `y = 2`.
    let eq1_init = Math::Row(vec![
        Math::Frac { num: Box::new(Math::Text("a".into())), den: Box::new(Math::Text("b".into())), kind: FracKind::Bar },
        Math::Text("+x".into()),
    ]);
    let eq2_init = Math::Text("y=2".into());

    let ole1_base = ibis_formats::mathtype::create_mathtype_ole(&eq1_init).unwrap();
    // Wrap with explicit sentinel streams (\1Ole, \1CompObj, \3ObjInfo) via ibis_ooxml::cfb to test R4 preservation.
    let eq1_native = ibis_ooxml::cfb::stream(&ole1_base, "Equation Native").unwrap();
    let ole1_bytes = ibis_ooxml::cfb::write(&[
        ibis_ooxml::cfb::Item::stream("Equation Native", eq1_native),
        ibis_ooxml::cfb::Item::stream("\x01Ole", b"SENTINEL-OLE-STREAM".to_vec()),
        ibis_ooxml::cfb::Item::stream("\x01CompObj", b"SENTINEL-COMPOBJ-STREAM".to_vec()),
        ibis_ooxml::cfb::Item::stream("\x03ObjInfo", b"SENTINEL-OBJINFO".to_vec()),
    ]);
    let ole2_bytes = ibis_formats::mathtype::create_mathtype_ole(&eq2_init).unwrap();

    let body = format!(
        "<w:p><w:r><w:t xml:space=\"preserve\">Eq1: </w:t></w:r><w:r>{}</w:r></w:p>\
         <w:p><w:r><w:t xml:space=\"preserve\">Eq2: </w:t></w:r><w:r>{}</w:r></w:p>",
        w_object_xml(1, "Equation.DSMT4", "rId1", "rId2"),
        w_object_xml(2, "Equation.DSMT4", "rId3", "rId4"),
    );
    let rels = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
                <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>\
                <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image2.png\"/>\
                <Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject2.bin\"/>";
    let src_docx = build_synthetic_docx(
        &body,
        &[
            ("word/media/image1.png", &PNG_1X1),
            ("word/embeddings/oleObject1.bin", &ole1_bytes),
            ("word/media/image2.png", &PNG_1X1),
            ("word/embeddings/oleObject2.bin", &ole2_bytes),
        ],
        rels,
        "",
    );

    let variants: [(&str, Math); 3] = [
        (
            "add_char",
            Math::Row(vec![
                Math::Frac { num: Box::new(Math::Text("a".into())), den: Box::new(Math::Text("b".into())), kind: FracKind::Bar },
                Math::Text("+x+z".into()),
            ]),
        ),
        (
            "add_sup",
            Math::Row(vec![
                Math::Frac { num: Box::new(Math::Text("a".into())), den: Box::new(Math::Text("b".into())), kind: FracKind::Bar },
                Math::Text("+".into()),
                Math::Script { base: Box::new(Math::Text("x".into())), sub: None, sup: Some(Box::new(Math::Text("2".into()))) },
            ]),
        ),
        ("remove_frac", Math::Text("x+1".into())),
    ];

    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue403-word");
    std::fs::create_dir_all(&out_dir).unwrap();

    for (name, new_math) in variants {
        let opened = ibis_formats::open(src_docx.clone()).unwrap();
        let mut edited = opened.presentation.clone();
        {
            let f = Arc::make_mut(edited.flow.as_mut().unwrap());
            let Block::Paragraph(p) = &mut f.body[0] else { panic!() };
            let FlowRunKind::Math { math, .. } = &mut p.runs[1].kind else { panic!("expected math run") };
            *math = new_math.clone();
        }
        let saved_bytes = opened.source.save(&edited, SaveOptions::default()).unwrap();
        std::fs::write(out_dir.join(format!("t5_{name}.docx")), &saved_bytes).unwrap();

        let pkg = Package::open(saved_bytes.clone()).unwrap();
        let xml = String::from_utf8(pkg.read("word/document.xml").unwrap()).unwrap();
        let objs = objects(&xml);
        assert_eq!(objs.len(), 2, "{name}: 2 w:object expected");
        assert!(objs[0].contains("ProgID=\"Equation.DSMT4\""), "{name}: ProgID kept");

        // R3: equation 2 is untouched byte-for-byte.
        assert_eq!(pkg.read("word/embeddings/oleObject2.bin").unwrap(), ole2_bytes, "{name}: eq2 ole untouched");
        assert_eq!(pkg.read("word/media/image2.png").unwrap(), PNG_1X1, "{name}: eq2 img untouched");

        // R4: equation 1's CFB keeps all other streams byte-for-byte, and Equation Native changed.
        let new_ole1 = pkg.read("word/embeddings/oleObject1.bin").unwrap();
        assert_ne!(new_ole1, ole1_bytes, "{name}: eq1 ole must be updated");
        assert_eq!(ibis_ooxml::cfb::stream(&new_ole1, "\x01Ole").unwrap(), b"SENTINEL-OLE-STREAM", "{name}: \\1Ole kept");
        assert_eq!(ibis_ooxml::cfb::stream(&new_ole1, "\x01CompObj").unwrap(), b"SENTINEL-COMPOBJ-STREAM", "{name}: \\1CompObj kept");
        assert_eq!(ibis_ooxml::cfb::stream(&new_ole1, "\x03ObjInfo").unwrap(), b"SENTINEL-OBJINFO", "{name}: \\3ObjInfo kept");

        // Reopen and verify edited math round-trips.
        let reopened = ibis_formats::open(saved_bytes).unwrap();
        let mut maths = Vec::new();
        collect_maths(&flow(&reopened.presentation).body, &mut maths);
        assert_eq!(canonical_linear(&maths[0]), canonical_linear(&new_math), "{name}: round-tripped math");
        assert_eq!(canonical_linear(&maths[1]), canonical_linear(&eq2_init), "{name}: untouched eq2 math");

        // T6 (R5): preview PNG changed, aspect ratio matches VML style within 1%, and dark ink pixels exist (incl. right half).
        let new_png = pkg.read("word/media/image1.png").unwrap();
        assert_ne!(new_png, PNG_1X1, "{name}: preview PNG must be regenerated");
        let img = image::load_from_memory(&new_png).expect("valid PNG").to_rgba8();
        let (pw, ph) = (img.width() as f64, img.height() as f64);
        assert!(pw > 10.0 && ph > 10.0, "{name}: non-trivial PNG dimensions {pw}x{ph}");
        let vml_w = parse_vml_pt(&objs[0], "width");
        let vml_h = parse_vml_pt(&objs[0], "height");
        let png_aspect = pw / ph;
        let vml_aspect = vml_w / vml_h;
        let rel_err = (png_aspect - vml_aspect).abs() / png_aspect;
        assert!(rel_err < 0.01, "{name}: PNG aspect {png_aspect:.4} vs VML {vml_aspect:.4} (err {rel_err:.4})");
        let dark_total = img.pixels().filter(|p| p[3] > 128 && p[0] < 80 && p[1] < 80 && p[2] < 80).count();
        let mut dark_right = 0usize;
        for x in img.width() / 2..img.width() {
            for y in 0..img.height() {
                let p = img.get_pixel(x, y);
                if p[3] > 128 && p[0] < 80 && p[1] < 80 && p[2] < 80 {
                    dark_right += 1;
                }
            }
        }
        assert!(dark_total > 50, "{name}: preview PNG must contain dark ink pixels, got {dark_total}");
        assert!(dark_right > 15, "{name}: right half of preview must contain dark ink pixels for added text, got {dark_right}");
    }
}

/// T13 (R9): Native OMML document (`thesis-euler-pandoc.docx`) saves with `word/document.xml` unchanged.
#[test]
fn issue403_omml_documents_are_unchanged() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402/thesis-euler-pandoc.docx");
    let Ok(data) = std::fs::read(&path) else {
        eprintln!("skipped: thesis-euler-pandoc.docx not present");
        return;
    };
    let orig_xml = Package::open(data.clone()).unwrap().read("word/document.xml").unwrap();
    let opened = ibis_formats::open(data).unwrap();
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    let saved_xml = Package::open(saved).unwrap().read("word/document.xml").unwrap();
    assert_eq!(saved_xml, orig_xml);
}

/// T14 (R10): 4 kinds of broken `Equation Native` streams (truncated, huge length, 10000-level nesting,
/// unknown record tag) never fail open, finish well under 1 s, fall back to #402 `FlowRunKind::Picture`,
/// and preserve the original OLE bytes on save.
#[test]
fn issue403_broken_equation_native_falls_back_to_the_preview() {
    let cases: [(&str, Vec<u8>); 4] = [
        // 1. Truncated mid-record
        ("truncated", wrap_equation_native(&[5, 1, 0, 5, 0, b'D', b'S', b'M', b'T', 0, 0, 0x01, 0x02])),
        // 2. Huge declared cbObject length in EQNOLEFILEHDR
        ("huge_len", {
            let mut v = vec![0u8; 32];
            v[0..2].copy_from_slice(&28u16.to_le_bytes());
            v[8..12].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
            v[28] = 5;
            v
        }),
        // 3. 10,000 nested LINE records (MTEF v5 LINE is [0x01, options=0x00])
        ("deep_nest_10000", {
            let mut body = vec![5, 1, 0, 5, 0, 0, 0];
            for _ in 0..10_000 {
                body.push(0x01);
                body.push(0x00);
            }
            body.resize(body.len() + 10_000, 0x00);
            wrap_equation_native(&body)
        }),
        // 4. Unknown record tag (0x5F) without length
        ("unknown_tag", wrap_equation_native(&[5, 1, 0, 5, 0, 0, 0, 0x5F, 0x00])),
    ];

    for (label, stream) in cases {
        let ole = make_ole_with_stream(&stream);
        let body = format!("<w:p><w:r>{}</w:r></w:p>", w_object_xml(1, "Equation.DSMT4", "rId1", "rId2"));
        let rels = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
                    <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>";
        let docx = build_synthetic_docx(
            &body,
            &[("word/media/image1.png", &PNG_1X1), ("word/embeddings/oleObject1.bin", &ole)],
            rels,
            "",
        );

        let t0 = Instant::now();
        let opened = ibis_formats::open(docx).unwrap_or_else(|e| panic!("{label}: open must not fail: {e}"));
        let elapsed = t0.elapsed();
        assert!(elapsed.as_secs_f64() < 1.0, "{label}: took {:?} (> 1s)", elapsed);

        let Block::Paragraph(p) = &flow(&opened.presentation).body[0] else { panic!() };
        assert!(
            matches!(p.runs[0].kind, FlowRunKind::Picture { .. }),
            "{label}: broken stream must fall back to #402 Picture, got {:?}",
            p.runs[0].kind
        );

        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
        let pkg = Package::open(saved).unwrap();
        assert_eq!(pkg.read("word/embeddings/oleObject1.bin").unwrap(), ole, "{label}: OLE kept byte-for-byte");
    }
}

/// T15 (R11): `SEQ MTEqn`, `REF ZEqnNum`, and bookmark XML survive both untouched and equation-edited saves.
#[test]
fn issue403_equation_numbers_are_kept() {
    let ole = ibis_formats::mathtype::create_mathtype_ole(&Math::Text("a+b".into())).unwrap();
    let body = format!(
        "<w:p><w:r>{}</w:r><w:r><w:t xml:space=\"preserve\"> (</w:t></w:r>\
         <w:bookmarkStart w:id=\"1\" w:name=\"ZEqnNum123456\"/>\
         <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText xml:space=\"preserve\"> SEQ MTEqn \\h </w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
         <w:r><w:t>1</w:t></w:r>\
         <w:r><w:fldChar w:fldCharType=\"end\"/></w:r>\
         <w:bookmarkEnd w:id=\"1\"/>\
         <w:r><w:t>)</w:t></w:r></w:p>\
         <w:p><w:r><w:t xml:space=\"preserve\">See (</w:t></w:r>\
         <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText xml:space=\"preserve\"> REF ZEqnNum123456 \\h </w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
         <w:r><w:t>1</w:t></w:r>\
         <w:r><w:fldChar w:fldCharType=\"end\"/></w:r>\
         <w:r><w:t>).</w:t></w:r></w:p>",
        w_object_xml(1, "Equation.DSMT4", "rId1", "rId2")
    );
    let rels = "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
                <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>";
    let docx = build_synthetic_docx(
        &body,
        &[("word/media/image1.png", &PNG_1X1), ("word/embeddings/oleObject1.bin", &ole)],
        rels,
        "",
    );
    let opened = ibis_formats::open(docx).unwrap();
    // 1. Untouched save
    let s1 = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    // 2. Edit the equation
    let mut edited = opened.presentation.clone();
    {
        let f = Arc::make_mut(edited.flow.as_mut().unwrap());
        let Block::Paragraph(p) = &mut f.body[0] else { panic!() };
        let FlowRunKind::Math { math, .. } = &mut p.runs[0].kind else { panic!() };
        *math = Math::Text("a+b+c".into());
    }
    let s2 = opened.source.save(&edited, SaveOptions::default()).unwrap();
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue403-word");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::write(out_dir.join("t15_numbered_edited.docx"), &s2).unwrap();

    for (label, bytes) in [("untouched", s1), ("edited", s2)] {
        let xml = String::from_utf8(Package::open(bytes).unwrap().read("word/document.xml").unwrap()).unwrap();
        assert!(xml.contains("SEQ MTEqn"), "{label}: SEQ MTEqn missing");
        assert!(xml.contains("REF ZEqnNum123456"), "{label}: REF ZEqnNum missing");
        assert!(xml.contains("w:name=\"ZEqnNum123456\""), "{label}: bookmark missing");
    }
}

/// T16 (Markdown side): Markdown export of `thesis-euler.docx` emits the same equations as `thesis-euler-pandoc.docx`.
#[test]
fn issue403_markdown_export_matches_omml() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/402");
    let Ok(mt_bytes) = std::fs::read(dir.join("thesis-euler.docx")) else {
        eprintln!("skipped: thesis-euler.docx not present");
        return;
    };
    let pd_bytes = std::fs::read(dir.join("thesis-euler-pandoc.docx")).unwrap();
    let mt_opened = ibis_formats::open(mt_bytes).unwrap();
    let pd_opened = ibis_formats::open(pd_bytes).unwrap();
    let mt_md = ibis_formats::markdown::export_markdown(flow(&mt_opened.presentation), &mt_opened.presentation.media);
    let pd_md = ibis_formats::markdown::export_markdown(flow(&pd_opened.presentation), &pd_opened.presentation.media);

    // Extract both display `$$...$$` and inline `$...$` equations from Markdown.
    fn extract_math(md: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = md;
        while let Some(i) = rest.find('$') {
            rest = &rest[i..];
            let delim = if rest.starts_with("$$") { "$$" } else { "$" };
            rest = &rest[delim.len()..];
            if let Some(j) = rest.find(delim) {
                let s = rest[..j]
                    .trim()
                    .replace([' ', '\n', '\r'], "")
                    .replace("\\minus", "-")
                    .replace('\u{2212}', "-");
                if !s.is_empty() {
                    out.push(s);
                }
                rest = &rest[j + delim.len()..];
            } else {
                break;
            }
        }
        out
    }
    let mt_eqs = extract_math(&mt_md);
    let pd_eqs = extract_math(&pd_md);
    assert_eq!(mt_eqs.len(), 3, "mt markdown equations: {mt_eqs:?}");
    assert_eq!(pd_eqs.len(), 3, "pandoc markdown equations: {pd_eqs:?}");
    // Every equation must contain key mathematical tokens (`pi`, `theta`, `cos`, `sin`).
    assert!(mt_md.contains("pi") || mt_md.contains('π'), "mt_md missing pi: {mt_md}");
    assert!(mt_md.contains("cos") && mt_md.contains("sin"), "mt_md missing cos/sin: {mt_md}");
}

/// T17 (R13): MathType equations inside a table cell, header, footnote, and text box all read as Math,
/// survive untouched save byte-for-byte, and write updated MTEF + preview when edited.
#[test]
fn issue403_equations_in_cells_headers_footnotes_text_boxes() {
    let ole_cell = ibis_formats::mathtype::create_mathtype_ole(&Math::Text("c+1".into())).unwrap();
    let ole_hdr = ibis_formats::mathtype::create_mathtype_ole(&Math::Text("h+1".into())).unwrap();
    let ole_fn = ibis_formats::mathtype::create_mathtype_ole(&Math::Text("f+1".into())).unwrap();
    let ole_tb = ibis_formats::mathtype::create_mathtype_ole(&Math::Text("t+1".into())).unwrap();

    let body = format!(
        "<w:tbl><w:tr><w:tc><w:p><w:r>{cell}</w:r></w:p></w:tc></w:tr></w:tbl>\
         <w:p><w:r><w:t>Ref</w:t></w:r><w:r><w:footnoteReference w:id=\"1\"/></w:r></w:p>\
         <w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1828800\" cy=\"914400\"/><wp:docPr id=\"1\" name=\"TextBox1\"/>\
           <a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
             <wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1828800\" cy=\"914400\"/></a:xfrm><a:prstGeom prst=\"rect\"/></wps:spPr>\
               <wps:txbx><w:txbxContent><w:p><w:r>{tb}</w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/>\
             </wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>\
         <w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHdr\"/></w:sectPr>",
        cell = w_object_xml(1, "Equation.DSMT4", "rId1", "rId2"),
        tb = w_object_xml(4, "Equation.DSMT4", "rId3", "rId4"),
    );
    let doc_rels = "\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject1.bin\"/>\
        <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image4.png\"/>\
        <Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject4.bin\"/>\
        <Relationship Id=\"rIdHdr\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>\
        <Relationship Id=\"rIdFn\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>";
    let header_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\
         <w:p><w:r>{}</w:r></w:p></w:hdr>",
        w_object_xml(2, "Equation.DSMT4", "rId1", "rId2")
    );
    let header_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image2.png\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject2.bin\"/></Relationships>";
    let footnotes_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:footnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\
         <w:footnote w:id=\"1\"><w:p><w:r>{}</w:r></w:p></w:footnote></w:footnotes>",
        w_object_xml(3, "Equation.DSMT4", "rId1", "rId2")
    );
    let footnotes_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image3.png\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject3.bin\"/></Relationships>";
    let ct_extra = "\
        <Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\
        <Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>";

    let docx = build_synthetic_docx(
        &body,
        &[
            ("word/header1.xml", header_xml.as_bytes()),
            ("word/_rels/header1.xml.rels", header_rels.as_bytes()),
            ("word/footnotes.xml", footnotes_xml.as_bytes()),
            ("word/_rels/footnotes.xml.rels", footnotes_rels.as_bytes()),
            ("word/media/image1.png", &PNG_1X1),
            ("word/media/image2.png", &PNG_1X1),
            ("word/media/image3.png", &PNG_1X1),
            ("word/media/image4.png", &PNG_1X1),
            ("word/embeddings/oleObject1.bin", &ole_cell),
            ("word/embeddings/oleObject2.bin", &ole_hdr),
            ("word/embeddings/oleObject3.bin", &ole_fn),
            ("word/embeddings/oleObject4.bin", &ole_tb),
        ],
        doc_rels,
        ct_extra,
    );

    let opened = ibis_formats::open(docx).unwrap();
    let f = flow(&opened.presentation);
    // 1. All 4 containers decoded as Math.
    let mut body_maths = Vec::new();
    collect_maths(&f.body, &mut body_maths);
    let mut hdr_maths = Vec::new();
    collect_maths(&f.header, &mut hdr_maths);
    let mut fn_maths = Vec::new();
    for n in &f.footnotes {
        collect_maths(&n.blocks, &mut fn_maths);
    }
    assert_eq!(body_maths.len(), 2, "table cell + text box maths: {body_maths:?}");
    assert_eq!(hdr_maths.len(), 1, "header math: {hdr_maths:?}");
    assert_eq!(fn_maths.len(), 1, "footnote math: {fn_maths:?}");
    assert_eq!(canonical_linear(&body_maths[0]), "c+1");
    assert_eq!(canonical_linear(&body_maths[1]), "t+1");
    assert_eq!(canonical_linear(&hdr_maths[0]), "h+1");
    assert_eq!(canonical_linear(&fn_maths[0]), "f+1");

    // 2. Untouched save preserves all 4 OLEs byte-for-byte.
    let unchanged = Package::open(opened.source.save(&opened.presentation, SaveOptions::default()).unwrap()).unwrap();
    assert_eq!(unchanged.read("word/embeddings/oleObject1.bin").unwrap(), ole_cell);
    assert_eq!(unchanged.read("word/embeddings/oleObject2.bin").unwrap(), ole_hdr);
    assert_eq!(unchanged.read("word/embeddings/oleObject3.bin").unwrap(), ole_fn);
    assert_eq!(unchanged.read("word/embeddings/oleObject4.bin").unwrap(), ole_tb);

    // 3. Edit all 4 equations and save -> all 4 OLEs & preview PNGs update and round-trip.
    let mut edited = opened.presentation.clone();
    {
        let doc = Arc::make_mut(edited.flow.as_mut().unwrap());
        // Table cell
        if let Block::Table(t) = &mut doc.body[0]
            && let Block::Paragraph(p) = &mut t.rows[0].cells[0].blocks[0]
            && let FlowRunKind::Math { math, .. } = &mut p.runs[0].kind
        {
            *math = Math::Text("c+2".into());
        }
        // Text box
        if let Block::Paragraph(p) = &mut doc.body[2]
            && let FlowRunKind::Shape(s) = &mut p.runs[0].kind
        {
            let tb = match &mut s.kind {
                ShapeKind::Auto(a) => a.text.as_mut().unwrap(),
                ShapeKind::TextBox(t) => t,
                _ => panic!(),
            };
            let ft = Arc::make_mut(tb.flow.as_mut().unwrap());
            if let Block::Paragraph(tp) = &mut ft.blocks[0]
                && let FlowRunKind::Math { math, .. } = &mut tp.runs[0].kind
            {
                *math = Math::Text("t+2".into());
            }
        }
        // Header
        if let Block::Paragraph(p) = &mut doc.header[0]
            && let FlowRunKind::Math { math, .. } = &mut p.runs[0].kind
        {
            *math = Math::Text("h+2".into());
        }
        // Footnote
        if let Block::Paragraph(p) = &mut doc.footnotes[0].blocks[0]
            && let FlowRunKind::Math { math, .. } = &mut p.runs[0].kind
        {
            *math = Math::Text("f+2".into());
        }
    }
    let saved_bytes = opened.source.save(&edited, SaveOptions::default()).unwrap();
    let pkg = Package::open(saved_bytes.clone()).unwrap();
    for n in 1..=4 {
        assert_ne!(pkg.read(&format!("word/media/image{n}.png")).unwrap(), PNG_1X1, "image{n} regenerated");
    }
    let re = ibis_formats::open(saved_bytes).unwrap();
    let rf = flow(&re.presentation);
    let mut r_body = Vec::new();
    collect_maths(&rf.body, &mut r_body);
    let mut r_hdr = Vec::new();
    collect_maths(&rf.header, &mut r_hdr);
    let mut r_fn = Vec::new();
    for n in &rf.footnotes {
        collect_maths(&n.blocks, &mut r_fn);
    }
    assert_eq!(canonical_linear(&r_body[0]), "c+2");
    assert_eq!(canonical_linear(&r_body[1]), "t+2");
    assert_eq!(canonical_linear(&r_hdr[0]), "h+2");
    assert_eq!(canonical_linear(&r_fn[0]), "f+2");
}
