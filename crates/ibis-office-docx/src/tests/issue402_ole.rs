// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #402 (design: `tasks/doc/test-design/issue-402-ole-object-preview.md`, T10–T12 and T14): an embedded OLE object of a document
//! (`w:object`, a MathType equation) is its preview picture on the page: drawn, picked by a click, deleted, copied, and made bigger. The document is made
//! here (synthetic: one `Equation.DSMT4` object with a red preview, 96 x 36 pt, in the middle of a line).
use crate::shell::scenario::Scenario;
use crate::ext::*;
use crate::scenarios::DocSteps;
use ibis_doc_model::{Block, EmuSize, FlowPos, FlowRunKind, Presentation};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue402_objects_are_drawn_on_screen", drawn_on_screen),
        ("docx::issue402_select_and_delete_an_object", select_and_delete),
        ("docx::issue402_copy_and_paste_an_object", copy_and_paste),
        ("docx::issue402_resize_an_object", resize),
        ("docx::issue402_t9_saved_for_word", saved_for_word),
    ]
}

const W: i64 = 96 * 12_700;
const H: i64 = 36 * 12_700;

fn preview_png() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(96, 36, image::Rgba([220, 20, 20, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// The `w:object` of the file, as written (one per object).
const OBJECT: &str = "<w:object w:dxaOrig=\"1920\" w:dyaOrig=\"720\"><v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\"/>\
<v:shape id=\"_x0000_i1025\" type=\"#_x0000_t75\" style=\"width:96pt;height:36pt\" o:ole=\"\"><v:imagedata r:id=\"rId1\" o:title=\"\"/></v:shape>\
<o:OLEObject Type=\"Embed\" ProgID=\"Equation.DSMT4\" ShapeID=\"_x0000_i1025\" DrawAspect=\"Content\" ObjectID=\"_1\" r:id=\"rId2\"/></w:object>";
const OLE: &[u8] = b"SYNTHETIC-MATHTYPE-OLE-STREAM-V1";

fn file() -> String {
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:v=\"urn:schemas-microsoft-com:vml\" \
         xmlns:o=\"urn:schemas-microsoft-com:office:office\"><w:body>\
         <w:p><w:r><w:t xml:space=\"preserve\">Euler: </w:t></w:r><w:r>{OBJECT}</w:r><w:r><w:t xml:space=\"preserve\"> holds.</w:t></w:r></w:p>\
         <w:p><w:r><w:t>Second paragraph.</w:t></w:r></w:p>\
         <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\
         </w:body></w:document>"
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
    let png = preview_png();
    let mut z = Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
        ("word/embeddings/oleObject1.bin", OLE),
    ] {
        z.add(name, EntryMeta::default(), bytes).expect("a part");
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue402-src");
    std::fs::create_dir_all(&dir).expect("the folder");
    std::fs::write(dir.join("ole-object.docx"), z.finish().expect("the zip")).expect("the file");
    "target/scenario/issue402-src/ole-object.docx".into()
}

/// The pictures of the body: where each is and its size.
fn pictures(p: &Presentation) -> Vec<(FlowPos, EmuSize)> {
    let mut out = Vec::new();
    for b in &p.flow.as_deref().expect("a document").body {
        if let Block::Paragraph(p) = b {
            let mut offset = 0;
            for r in &p.runs {
                if let FlowRunKind::Picture { size, .. } = r.kind {
                    out.push((FlowPos::new(p.id, offset), size));
                }
                offset += r.len();
            }
        }
    }
    out
}

fn saved_xml(s: &mut Scenario, name: &str) -> (String, ibis_formats::ibis_ooxml::Package) {
    let path = s.save_as(name);
    let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).expect("the saved file")).expect("a package");
    (String::from_utf8(package.read("word/document.xml").expect("document.xml")).expect("UTF-8"), package)
}

/// The share of the picture's box on screen that is red (the preview), from the frame the window draws.
fn red_share(s: &mut Scenario, at: FlowPos) -> f32 {
    let (page, (x, y, w, h), _) = s.with(|e, _| e.floating_text_box_frame_of(at)).expect("the picture is laid out");
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    let frame = s.first_frame();
    let scale = frame.width() as f32 / s.update(|_, window, _| f32::from(window.viewport_size().width));
    let (x0, y0) = ((f32::from(origin.x) + x * k) * scale, (f32::from(origin.y) + y * k) * scale);
    let (x1, y1) = (x0 + w * k * scale, y0 + h * k * scale);
    let (mut red, mut all) = (0u32, 0u32);
    // The inner part of the box (its edges are anti-aliased).
    for py in (y0 + 2.0) as u32..(y1 - 2.0).max(y0 + 3.0) as u32 {
        for px in (x0 + 2.0) as u32..(x1 - 2.0).max(x0 + 3.0) as u32 {
            if px < frame.width() && py < frame.height() {
                let p = frame.get_pixel(px, py).0;
                all += 1;
                if p[0] > 180 && p[1] < 80 && p[2] < 80 {
                    red += 1;
                }
            }
        }
    }
    if all == 0 { 0.0 } else { red as f32 / all as f32 }
}

/// T14: the preview is drawn on the page where the object is, at 100% and at 200%.
fn drawn_on_screen() {
    let mut s = Scenario::open(&file());
    let found = pictures(&s.with(|e, _| e.presentation().clone()));
    assert_eq!(found.iter().map(|(_, size)| *size).collect::<Vec<_>>(), vec![EmuSize::new(W, H)], "the object is a picture of its VML size");
    let at = found[0].0;
    for zoom in [1.0, 2.0] {
        s.update(|e, _, cx| {
            e.zoom = Some(zoom);
            cx.notify();
        });
        s.settle();
        s.update(|e, _, cx| {
            let lines = e.flow_lines();
            let (page, _, y, h) = e.caret_box(&lines, at).expect("laid out");
            e.scroll_into_view(page, y, h, cx);
        });
        s.settle();
        let share = red_share(&mut s, at);
        assert!(share > 0.9, "the preview is drawn at {zoom}: {share} of its box is its colour");
    }
    s.screenshot("issue402-object-200");
}

/// T10: a click on the object picks it, Delete takes it away (its w:object goes from the saved file), undo gives it back (saved as it was).
fn select_and_delete() {
    let mut s = Scenario::open(&file());
    let at = pictures(&s.with(|e, _| e.presentation().clone()))[0].0;
    s.click_text(at);
    assert!(s.with(|e, _| e.picture_at_caret()).is_some_and(|(pos, ..)| pos == at), "the click picks the object");
    s.key("delete");
    s.settle();
    assert!(pictures(&s.with(|e, _| e.presentation().clone())).is_empty(), "deleted");
    let (xml, _) = saved_xml(&mut s, "issue402-deleted.docx");
    assert!(!xml.contains("<w:object") && xml.contains("Euler: ") && xml.contains(" holds."), "the saved file has no object: {xml}");
    s.key("cmd-z");
    s.settle();
    assert_eq!(pictures(&s.with(|e, _| e.presentation().clone())).len(), 1, "undone");
    let (xml, package) = saved_xml(&mut s, "issue402-undone.docx");
    assert!(xml.contains(OBJECT), "undone, the object is written as it was: {xml}");
    assert_eq!(package.read("word/embeddings/oleObject1.bin").expect("the embedding"), OLE);
    // A double click on the object does not fail (there is no editor of the equation).
    s.double_click_text(at);
    s.settle();
    assert_eq!(pictures(&s.with(|e, _| e.presentation().clone())).len(), 1, "a double click keeps the object");
}

/// T11: the object's paragraph copied and pasted before another paragraph: two pictures; saved, the original is the OLE object as it was and the copy
/// a picture (R9 lets the copy be a picture; Word opening it is T11's check on Windows).
fn copy_and_paste() {
    let mut s = Scenario::open(&file());
    // The paragraph with the object, whole (a picture alone in a line of text is not copied by the document screen, whatever the picture: that is
    // not this issue's), pasted before the second paragraph.
    let (first, len, second) = s.with(|e, _| {
        let ps: Vec<_> = e.presentation().flow.as_deref().expect("a document").body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.id, p.len())) } else { None }).collect();
        (ps[0].0, ps[0].1, ps[1].0)
    });
    s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
    s.update(|e, _, cx| e.set_caret(FlowPos::new(first, len), true, cx));
    s.key("cmd-c");
    s.click_text(FlowPos::new(second, 0));
    s.key("cmd-v");
    s.settle();
    let found = pictures(&s.with(|e, _| e.presentation().clone()));
    assert_eq!(found.len(), 2, "pasted: {found:?}");
    assert!(found.iter().all(|(_, size)| *size == EmuSize::new(W, H)), "{found:?}");
    let (xml, _) = saved_xml(&mut s, "issue402-pasted.docx");
    // The original stays the OLE object as it was; the copy is saved as a picture (R9's second way: a pasted fragment is made again from the model,
    // which has the preview, not the embedding).
    assert!(xml.contains(OBJECT) && xml.matches("<w:object").count() == 1, "the original is the OLE object as it was: {xml}");
    assert_eq!(xml.matches("<w:drawing").count(), 1, "the copy is a picture: {xml}");
    let reread = s.reopen();
    assert_eq!(pictures(&reread).len(), 2, "read back");
}

/// T12 (R10: the size is written to the VML style): the picture's size set in 図のサイズ is saved in the object's style and read back; the object stays an
/// OLE object.
fn resize() {
    let mut s = Scenario::open(&file());
    let at = pictures(&s.with(|e, _| e.presentation().clone()))[0].0;
    s.click_text(at);
    s.menu("docx.picture.size");
    s.update(|e, window, cx| {
        let f = e.doc_state().expect("a document").picture_edit.as_ref().expect("the size panel").fields[0].clone();
        f.update(cx, |i, cx| i.focus(window, cx));
    });
    s.key("cmd-a");
    s.type_text("192");
    s.settle();
    assert_eq!(pictures(&s.with(|e, _| e.presentation().clone()))[0].1, EmuSize::new(2 * W, 2 * H), "twice as big, the ratio kept");
    let (xml, package) = saved_xml(&mut s, "issue402-resized.docx");
    assert!(xml.contains("style=\"width:192pt;height:72pt\"") && xml.contains("ProgID=\"Equation.DSMT4\""), "the new size in the VML style: {xml}");
    assert_eq!(package.read("word/embeddings/oleObject1.bin").expect("the embedding"), OLE);
    assert_eq!(pictures(&s.reopen())[0].1, EmuSize::new(2 * W, 2 * H), "read back");
}

/// T9 (R7): `thesis-euler.docx` (the issue's file, `test/github-issue/402`, not committed: skipped where it is not) saved with no edit and with a
/// letter typed before its first object's paragraph's text, for Word to open (`scripts/issue402/t9_word.ps1`: Word's PDFs of the two against its PDF of
/// the original, T0a). Each keeps its three objects.
fn saved_for_word() {
    let mut s = Scenario::open("test/github-issue/402/thesis-euler.docx");
    let (xml, _) = saved_xml(&mut s, "t9-unchanged.docx");
    assert_eq!(xml.matches("<w:object").count(), 3, "unchanged: the three objects");
    // The first paragraph with an object (they are in the table's cell).
    let doc = s.document();
    let first = ibis_doc_model::flow_command::all_paragraphs(&doc)
        .into_iter()
        .find(|p| p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. } | FlowRunKind::Math { ole: Some(_), .. })))
        .expect("an object's paragraph")
        .id;
    s.click_text(FlowPos::new(first, 0));
    s.type_text("X");
    s.settle();
    let (xml, _) = saved_xml(&mut s, "t9-edited.docx");
    assert_eq!(xml.matches("<w:object").count(), 3, "edited: the three objects");
}
