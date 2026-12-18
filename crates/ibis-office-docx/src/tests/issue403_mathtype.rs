// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #403 real-window scenarios (design: `tasks/doc/test-design/issue-403-mathtype.md`):
//! - T4: editing equation 2 keeps equations 1 and 3 byte-for-byte intact (`w:object`, `oleObject*.bin`, `image*.png`).
//! - T9: screen frame renders equations before and after editing at 100% and 200% zoom.
//! - T11: MathType equation edited via the math editor produces the same model as OMML.
//! - T12: edit -> Undo -> save restores the exact original bytes; Redo -> save writes the edited MTEF & preview.
//! - T16: Ctrl+F finds `π` inside MathType equations; Select All + Copy includes the equations' text.
//! - T18: Delete removes `<w:object>`; Copy + Paste produces an editable OMML math formula that saves cleanly.

use ibis_doc_model::math::Math;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, Presentation};

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue403_editing_one_equation_keeps_the_others", t4_editing_one_keeps_others),
        ("docx::issue403_equations_are_drawn_after_editing", t9_drawn_after_editing),
        ("docx::issue403_a_mathtype_equation_is_edited_like_omml", t11_edited_like_omml),
        ("docx::issue403_undo_restores_the_original_bytes", t12_undo_restores_original_bytes),
        ("docx::issue403_mathtype_equations_are_text", t16_find_and_copy_text),
        ("docx::issue403_copy_and_delete_an_equation", t18_copy_and_delete),
    ]
}

const PNG_1X1: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
    0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6,
    0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// Build a 3-equation synthetic MathType `.docx` (used when `test/github-issue/402/thesis-euler.docx` is absent,
/// and for deterministic self-contained testing).
fn ensure_fixture() -> String {
    let real = crate::shell::scenario::repo_root().join("test/github-issue/402/thesis-euler.docx");
    if real.exists() {
        return "test/github-issue/402/thesis-euler.docx".into();
    }
    let eqs = [
        ibis_doc_model::math::parse_latex(r"e^{i\pi}=-1"),
        ibis_doc_model::math::parse_latex(r"e^{i(\theta+2\pi)}=e^{i\theta}"),
        ibis_doc_model::math::parse_latex(r"e^{i\theta}=\cos\theta+i\sin\theta"),
    ];
    let mut body = String::new();
    let mut rels = String::new();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for (idx, eq) in eqs.iter().enumerate() {
        let n = idx + 1;
        let img_rid = format!("rId{}", n * 2 - 1);
        let ole_rid = format!("rId{}", n * 2);
        let ole = ibis_formats::mathtype::create_mathtype_ole(eq).expect("ole");
        parts.push((format!("word/media/image{n}.png"), PNG_1X1.to_vec()));
        parts.push((format!("word/embeddings/oleObject{n}.bin"), ole));
        rels.push_str(&format!(
            "<Relationship Id=\"{img_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{n}.png\"/>\
             <Relationship Id=\"{ole_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject\" Target=\"embeddings/oleObject{n}.bin\"/>"
        ));
        body.push_str(&format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">Eq {n}: </w:t></w:r><w:r>\
             <w:object w:dxaOrig=\"960\" w:dyaOrig=\"360\"><v:shape id=\"_mt_shape_{n}\" type=\"#_x0000_t75\" style=\"width:48pt;height:18pt\" o:ole=\"\">\
             <v:imagedata r:id=\"{img_rid}\" o:title=\"\"/></v:shape>\
             <o:OLEObject Type=\"Embed\" ProgID=\"Equation.DSMT4\" ShapeID=\"_mt_shape_{n}\" DrawAspect=\"Content\" ObjectID=\"_mt_obj_{n}\" r:id=\"{ole_rid}\"/></w:object>\
             </w:r></w:p>"
        ));
    }
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\"><w:body>{body}</w:body></w:document>"
    );
    let rels_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    );
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Default Extension=\"png\" ContentType=\"image/png\"/>\
        <Default Extension=\"bin\" ContentType=\"application/vnd.openxmlformats-officedocument.oleObject\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let root = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let mut z = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels_xml.as_bytes()),
    ] {
        z.add(name, ibis_formats::ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    for (name, bytes) in &parts {
        z.add(name, ibis_formats::ibis_ooxml::zip::EntryMeta::default(), bytes).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue403-src");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mathtype-3eq.docx"), z.finish().unwrap()).unwrap();
    "target/scenario/issue403-src/mathtype-3eq.docx".into()
}

fn math_positions(p: &Presentation) -> Vec<(FlowPos, Math)> {
    fn walk(blocks: &[Block], out: &mut Vec<(FlowPos, Math)>) {
        for b in blocks {
            match b {
                Block::Paragraph(para) => {
                    let mut offset = 0usize;
                    for r in &para.runs {
                        if let FlowRunKind::Math { math, .. } = &r.kind {
                            out.push((FlowPos::new(para.id, offset), math.clone()));
                        }
                        offset += r.len();
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(&p.flow.as_deref().expect("a document").body, &mut out);
    out
}

fn objects(xml: &str) -> Vec<String> {
    xml.match_indices("<w:object")
        .map(|(i, _)| xml[i..i + xml[i..].find("</w:object>").unwrap() + "</w:object>".len()].to_string())
        .collect()
}

/// T4: Edit equation 2 -> equations 1 & 3 keep exact original `<w:object>`, `oleObject*.bin`, and `image*.png`.
fn t4_editing_one_keeps_others() {
    let src_rel = ensure_fixture();
    let orig_bytes = std::fs::read(crate::shell::scenario::repo_root().join(&src_rel)).unwrap();
    let orig_pkg = ibis_formats::ibis_ooxml::Package::open(orig_bytes).unwrap();
    let orig_xml = String::from_utf8(orig_pkg.read("word/document.xml").unwrap()).unwrap();
    let orig_objs = objects(&orig_xml);
    assert_eq!(orig_objs.len(), 3);

    let mut s = Scenario::open(&src_rel);
    s.size(1200., 900.);
    s.settle();

    let positions = s.with(|e, _| math_positions(e.presentation()));
    assert_eq!(positions.len(), 3);
    let (eq2_pos, eq2_math) = positions[1].clone();
    let edited_math = Math::Row(vec![eq2_math, Math::Text("+1".into())]);

    s.update(move |e, _, cx| {
        e.set_caret(eq2_pos, false, cx);
        assert!(e.edit_docx_math_at_caret(edited_math, false, cx), "edit_docx_math_at_caret");
    });
    s.settle();

    let saved = s.save_as("issue403_t4_eq2_edited.docx");
    let pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&saved).unwrap()).unwrap();
    let xml = String::from_utf8(pkg.read("word/document.xml").unwrap()).unwrap();
    let saved_objs = objects(&xml);
    assert_eq!(saved_objs.len(), 3);
    assert_eq!(saved_objs[0], orig_objs[0], "equation 1 w:object must stay byte-for-byte");
    assert_eq!(saved_objs[2], orig_objs[2], "equation 3 w:object must stay byte-for-byte");

    // Identify which OLE/image parts belong to equation 1 & 3 (order in thesis-euler.docx is rId14/15, rId12/13, rId10/11).
    let rels = pkg.relationships("word/document.xml").unwrap();
    let part_of_obj = |obj_xml: &str, tag: &str| -> String {
        let start = obj_xml.find(tag).unwrap();
        let rest = &obj_xml[start..];
        let rid_pos = rest.find("r:id=\"").unwrap() + 6;
        let rid = &rest[rid_pos..rid_pos + rest[rid_pos..].find('"').unwrap()];
        rels.iter().find(|r| r.id == rid).unwrap().target_part("word/document.xml").unwrap()
    };
    for untouched_idx in [0usize, 2usize] {
        let ole_part = part_of_obj(&orig_objs[untouched_idx], "<o:OLEObject");
        let img_part = part_of_obj(&orig_objs[untouched_idx], "<v:imagedata");
        assert_eq!(pkg.read(&ole_part).unwrap(), orig_pkg.read(&ole_part).unwrap(), "eq {} {ole_part}", untouched_idx + 1);
        assert_eq!(pkg.read(&img_part).unwrap(), orig_pkg.read(&img_part).unwrap(), "eq {} {img_part}", untouched_idx + 1);
    }
    let eq2_ole = part_of_obj(&orig_objs[1], "<o:OLEObject");
    let eq2_img = part_of_obj(&orig_objs[1], "<v:imagedata");
    assert_ne!(pkg.read(&eq2_ole).unwrap(), orig_pkg.read(&eq2_ole).unwrap(), "eq 2 OLE updated");
    assert_ne!(pkg.read(&eq2_img).unwrap(), orig_pkg.read(&eq2_img).unwrap(), "eq 2 preview updated");
}

/// T9: Screen renders the equations at 100% and 200% zoom before and after editing.
fn t9_drawn_after_editing() {
    let src_rel = ensure_fixture();
    let mut s = Scenario::open(&src_rel);
    s.size(1200., 900.);
    s.settle();

    let count_dark = |frame: &image::RgbaImage| -> usize {
        frame.pixels().filter(|p| p[0] < 100 && p[1] < 100 && p[2] < 100).count()
    };
    let before_100 = count_dark(&s.first_frame());
    assert!(before_100 > 500, "initial 100% render must draw page content & equations");

    let (eq1_pos, eq1_math) = s.with(|e, _| math_positions(e.presentation())[0].clone());
    let edited = Math::Row(vec![eq1_math, Math::Text("+999".into())]);
    s.update(move |e, _, cx| {
        e.set_caret(eq1_pos, false, cx);
        assert!(e.edit_docx_math_at_caret(edited, false, cx));
    });
    s.settle();
    let after_100 = count_dark(&s.first_frame());
    assert!(after_100 > 500, "edited 100% render must draw updated equation");

    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.settle();
    let after_200 = count_dark(&s.first_frame());
    assert!(after_200 > 500, "edited 200% render must draw updated equation");
}

/// T11: Editing a MathType equation via the math editor panel matches editing a native OMML equation.
fn t11_edited_like_omml() {
    let src_rel = ensure_fixture();
    let mut s_mt = Scenario::open(&src_rel);
    s_mt.size(1200., 900.);
    s_mt.settle();
    let (eq1_pos, _) = s_mt.with(|e, _| math_positions(e.presentation())[0].clone());
    let frac_edit = ibis_doc_model::math::parse_latex(r"\frac{x+1}{y}");
    let frac_clone = frac_edit.clone();
    s_mt.update(move |e, w, cx| {
        e.set_caret(eq1_pos, false, cx);
        e.open_docx_math_panel(w, cx);
        assert!(e.edit_docx_math_at_caret(frac_clone, false, cx));
    });
    s_mt.settle();
    let mt_after = s_mt.with(|e, _| math_positions(e.presentation())[0].1.clone());
    drop(s_mt);

    // Same edit on native OMML (`thesis-euler-pandoc.docx` if present, else a new document).
    let pandoc_rel = "test/github-issue/402/thesis-euler-pandoc.docx";
    let mut s_omml = if crate::shell::scenario::repo_root().join(pandoc_rel).exists() {
        Scenario::open(pandoc_rel)
    } else {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
        s.settle();
        s.update(|e, _, cx| {
            e.insert_docx_math_structure("script", cx);
        });
        s
    };
    s_omml.size(1200., 900.);
    s_omml.settle();
    let (omml_pos, _) = s_omml.with(|e, _| math_positions(e.presentation())[0].clone());
    s_omml.update(move |e, w, cx| {
        e.set_caret(omml_pos, false, cx);
        e.open_docx_math_panel(w, cx);
        assert!(e.edit_docx_math_at_caret(frac_edit, false, cx));
    });
    s_omml.settle();
    let omml_after = s_omml.with(|e, _| math_positions(e.presentation())[0].1.clone());
    assert_eq!(mt_after, omml_after, "MathType edit model must match OMML edit model");
}

/// T12: Edit -> Undo -> save restores exact original bytes; Redo -> save writes updated MTEF & preview.
fn t12_undo_restores_original_bytes() {
    let src_rel = ensure_fixture();
    let orig_bytes = std::fs::read(crate::shell::scenario::repo_root().join(&src_rel)).unwrap();
    let orig_pkg = ibis_formats::ibis_ooxml::Package::open(orig_bytes).unwrap();
    let orig_xml = String::from_utf8(orig_pkg.read("word/document.xml").unwrap()).unwrap();

    let mut s = Scenario::open(&src_rel);
    s.size(1200., 900.);
    s.settle();
    let (eq1_pos, eq1_math) = s.with(|e, _| math_positions(e.presentation())[0].clone());
    let edited = Math::Row(vec![eq1_math, Math::Text("+7".into())]);

    s.update(move |e, _, cx| {
        e.set_caret(eq1_pos, false, cx);
        assert!(e.edit_docx_math_at_caret(edited, false, cx));
    });
    s.settle();

    // Undo -> save -> exact original bytes restored.
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    s.settle();
    let undone_path = s.save_as("issue403_t12_undone.docx");
    let undone_pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&undone_path).unwrap()).unwrap();
    assert_eq!(
        objects(&String::from_utf8(undone_pkg.read("word/document.xml").unwrap()).unwrap()),
        objects(&orig_xml),
        "Undo must restore exact original w:object XML"
    );
    for n in 1..=3 {
        for part in [format!("word/embeddings/oleObject{n}.bin"), format!("word/media/image{n}.png")] {
            assert_eq!(undone_pkg.read(&part).unwrap(), orig_pkg.read(&part).unwrap(), "Undo {part}");
        }
    }

    // Redo -> save -> updated MTEF & preview written.
    s.update(|e, w, cx| e.redo(&crate::shell::actions::Redo, w, cx));
    s.settle();
    let redone_path = s.save_as("issue403_t12_redone.docx");
    let redone_opened = ibis_formats::open(std::fs::read(&redone_path).unwrap()).unwrap();
    let maths = math_positions(&redone_opened.presentation);
    assert!(maths[0].1.linear().contains("+7"), "Redo must save edited math: {:?}", maths[0].1);
}

/// T16: Ctrl+F finds `π` inside MathType equations; Select All + Copy includes equation text.
fn t16_find_and_copy_text() {
    let src_rel = ensure_fixture();
    let mut s = Scenario::open(&src_rel);
    s.size(1200., 900.);
    s.settle();

    let hits = s.update(|e, _, cx| e.find_text("π", cx));
    assert!(hits >= 2, "Ctrl+F for π must find MathType equations containing π, got {hits}");

    s.update(|e, _, cx| {
        e.select_all(cx);
        e.copy_text(cx);
    });
    s.settle();
    let copied = s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default());
    assert!(copied.contains('π'), "Select All + Copy must include π from MathType equations: {copied:?}");
    assert!(copied.contains("cos") && copied.contains("sin"), "Select All + Copy must include cos/sin: {copied:?}");
}

/// T18: Delete removes `<w:object>`; Copy + Paste produces an editable OMML math run that saves cleanly.
fn t18_copy_and_delete() {
    let src_rel = ensure_fixture();
    // Part A: Select & Delete equation 1 -> `<w:object>` count drops from 3 to 2.
    {
        let mut s = Scenario::open(&src_rel);
        s.size(1200., 900.);
        s.settle();
        let (eq1_pos, _) = s.with(|e, _| math_positions(e.presentation())[0].clone());
        s.update(move |e, _, cx| {
            e.set_caret(eq1_pos, false, cx);
            e.set_caret(FlowPos::new(eq1_pos.para, eq1_pos.offset + 1), true, cx);
        });
        s.key("delete");
        s.settle();
        let saved = s.save_as("issue403_t18_deleted.docx");
        let xml = String::from_utf8(
            ibis_formats::ibis_ooxml::Package::open(std::fs::read(&saved).unwrap())
                .unwrap()
                .read("word/document.xml")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(objects(&xml).len(), 2, "Delete must remove 1 w:object");
    }

    // Part B: Select equation 1 -> Copy -> move after it -> Paste -> 4th Math run (OMML) exists and saves cleanly.
    {
        let mut s = Scenario::open(&src_rel);
        s.size(1200., 900.);
        s.settle();
        let (eq1_pos, eq1_math) = s.with(|e, _| math_positions(e.presentation())[0].clone());
        s.update(move |e, _, cx| {
            e.set_caret(eq1_pos, false, cx);
            e.set_caret(FlowPos::new(eq1_pos.para, eq1_pos.offset + 1), true, cx);
            e.copy_text(cx);
            e.set_caret(FlowPos::new(eq1_pos.para, eq1_pos.offset + 1), false, cx);
            e.paste_text(cx);
        });
        s.settle();
        let after_maths = s.with(|e, _| math_positions(e.presentation()));
        assert_eq!(after_maths.len(), 4, "Copy+Paste must yield 4 equations");
        assert_eq!(after_maths[1].1, eq1_math, "Pasted equation matches copied math");

        let saved = s.save_as("issue403_t18_pasted.docx");
        let saved_bytes = std::fs::read(&saved).unwrap();
        let xml = String::from_utf8(
            ibis_formats::ibis_ooxml::Package::open(saved_bytes.clone())
                .unwrap()
                .read("word/document.xml")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(objects(&xml).len(), 3, "Original 3 w:objects stay");
        assert!(xml.contains("oMath"), "Pasted copy saves as OMML (D4)");

        // Copy to target/issue403-word for Word 365 COM verification (T7/T18).
        let out_dir = crate::shell::scenario::repo_root().join("target/issue403-word");
        let _ = std::fs::create_dir_all(&out_dir);
        let _ = std::fs::write(out_dir.join("t18_pasted.docx"), &saved_bytes);

        let reopened = ibis_formats::open(saved_bytes).unwrap();
        assert_eq!(math_positions(&reopened.presentation).len(), 4, "Reopened pasted file has 4 equations");
    }
}
