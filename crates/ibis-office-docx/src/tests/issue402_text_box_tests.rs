// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #402, A ① (board d-402-textbox-blocks, choice A; T13's text box of `tasks/doc/test-design/issue-402-ole-object-preview.md`): a Word text box's
//! content is read, laid out and drawn as the body's blocks are, so its tables, pictures and objects are there as in the body. The document is made here
//! (synthetic): a text box with a white fill holding a paragraph, a table of 2 x 2 cells with borders and a paragraph with a red picture of 40 x 20 pt.
use crate::ext::*;
use crate::flow_layout::Item;
use crate::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowRunKind, ShapeId};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue402_text_box_blocks_are_read", blocks_are_read),
        ("docx::issue402_text_box_laid_out_as_the_body", laid_out_as_the_body),
        ("docx::issue402_text_box_picture_drawn_on_screen", picture_drawn_on_screen),
        ("docx::issue402_text_box_edited_keeps_its_text", edited_keeps_its_text),
        ("docx::issue402_text_box_edited_stays_in_its_outline", edited_stays_in_its_outline),
        ("docx::k0409_text_typed_in_a_shape_without_a_style_is_seen_on_its_fill", typed_in_a_shape_without_a_style),
        ("docx::issue402_text_box_one_layout_rule", one_layout_rule),
        ("docx::issue402_text_box_has_its_own_text_in_any_order", has_its_own_text_in_any_order),
        ("docx::issue402_text_box_has_its_own_text_with_a_watermark", has_its_own_text_with_a_watermark),
        ("docx::issue402_text_box_has_its_own_text_while_another_is_edited", has_its_own_text_while_another_is_edited),
    ]
}

/// The box's place on the page and its size (points), its insets 0.
const BOX: (f32, f32, f32, f32) = (72.0, 144.0, 300.0, 200.0);
/// The picture in it (points).
const PICTURE: (f32, f32) = (40.0, 20.0);
const BOX_ID: u64 = 7;

fn red_png() -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(40, 20, image::Rgba([220, 20, 20, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

fn emu(points: f32) -> i64 {
    (points * 12_700.0).round() as i64
}

fn cell(text: &str) -> String {
    format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>")
}

fn file() -> String {
    file_of("text-box-blocks", "", "<w:r><w:t>上の段落</w:t></w:r>")
}

/// The test file with an outline of the box (`a:ln`) and its first paragraph's runs said.
fn file_of(name: &str, outline: &str, first: &str) -> String {
    let (x, y, w, h) = BOX;
    let (pw, ph) = PICTURE;
    let border = "w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"";
    let table = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"4000\" w:type=\"dxa\"/><w:tblBorders><w:top {border}/><w:left {border}/><w:bottom {border}/><w:right {border}/><w:insideH {border}/><w:insideV {border}/></w:tblBorders></w:tblPr>\
         <w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
        cell("A1"),
        cell("B1"),
        cell("A2"),
        cell("B2")
    );
    let picture = format!(
        "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{pcx}\" cy=\"{pcy}\"/><wp:docPr id=\"9\" name=\"red\"/>\
         <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"9\" name=\"red\"/><pic:cNvPicPr/></pic:nvPicPr>\
         <pic:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{pcx}\" cy=\"{pcy}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>",
        pcx = emu(pw),
        pcy = emu(ph)
    );
    let text_box = format!(
        "<w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"1\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">\
         <wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"page\"><wp:posOffset>{bx}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>{by}</wp:posOffset></wp:positionV>\
         <wp:extent cx=\"{bw}\" cy=\"{bh}\"/><wp:wrapNone/><wp:docPr id=\"{BOX_ID}\" name=\"box\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
         <wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{bw}\" cy=\"{bh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill>{outline}</wps:spPr><wps:txbx><w:txbxContent>\
         <w:p>{first}</w:p>{table}<w:p>{picture}</w:p></w:txbxContent></wps:txbx>\
         <wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"t\" anchorCtr=\"0\"><a:noAutofit/></wps:bodyPr></wps:wsp>\
         </a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>",
        bx = emu(x),
        by = emu(y),
        bw = emu(w),
        bh = emu(h)
    );
    let doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" \
         xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><w:body>\
         <w:p><w:r><w:t>本文</w:t></w:r>{text_box}</w:p><w:p><w:r><w:t>二つ目</w:t></w:r></w:p>\
         <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\
         </w:body></w:document>"
    );
    written(name, &doc)
}

/// The file `name` of the document `doc`.
fn written(name: &str, doc: &str) -> String {
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/></Relationships>";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Default Extension=\"png\" ContentType=\"image/png\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let root = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let png = red_png();
    let mut z = Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ] {
        z.add(name, EntryMeta::default(), bytes).expect("a part");
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue402-src");
    std::fs::create_dir_all(&dir).expect("the folder");
    std::fs::write(dir.join(format!("{name}.docx")), z.finish().expect("the zip")).expect("the file");
    format!("target/scenario/issue402-src/{name}.docx")
}

/// The text box's shape (a run of the first paragraph).
fn the_box(doc: &ibis_doc_model::FlowDocument) -> ibis_doc_model::Shape {
    let Some(Block::Paragraph(p)) = doc.body.first() else { panic!("a paragraph first") };
    p.runs
        .iter()
        .find_map(|r| if let FlowRunKind::Shape(s) = &r.kind { Some((**s).clone()) } else { None })
        .expect("the text box")
}

/// The box's place on its page (points) and its text's items as laid out (`Page::shape_texts`), from the top left of its text rectangle.
fn laid_out(s: &mut Scenario) -> (usize, (f32, f32, f32, f32), Vec<Item>) {
    s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        for (n, page) in pages.pages.iter().enumerate() {
            for (at, item) in page.items.iter().filter(|it| matches!(it, Item::Shape { .. })).enumerate() {
                if let Item::Shape { shape, x, y, w, h } = item
                    && shape.id == ShapeId(BOX_ID)
                {
                    let items = page.shape_texts.get(&at).map(|i| i.to_vec()).expect("the box's text is laid out as the body's");
                    return (n, (*x, *y, *w, *h), items);
                }
            }
        }
        panic!("the box is on no page")
    })
}

/// A ① reading: the box's content is the body's blocks, a paragraph, the table of 2 x 2 cells and a paragraph with the picture; the paragraphs the box
/// is saved from are as they were (the text of each, the table's rows on a line each).
fn blocks_are_read() {
    let mut s = Scenario::open(&file());
    let shape = the_box(&s.document());
    let body = shape.text_body().expect("its text");
    let blocks = body.flow_blocks().expect("read as blocks");
    assert_eq!(blocks.len(), 3, "a paragraph, a table, a paragraph: {blocks:?}");
    let Block::Table(t) = &blocks[1] else { panic!("the table second") };
    assert_eq!((t.rows.len(), t.rows[0].cells.len()), (2, 2), "2 x 2 cells");
    let Block::Paragraph(p) = &blocks[2] else { panic!("a paragraph last") };
    assert!(p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })), "the picture is a picture of the box's last paragraph");
    let texts: Vec<String> = body.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect()).collect();
    assert_eq!(texts[0], "上の段落", "the paragraphs it is saved from: {texts:?}");
}

/// A ① layout: the box's text is laid out as the body's, in the box: its first line, the table's 4 cells (as a table's cells are, `Item::Cell`) under it and
/// the picture under the table, all within the box's width; the picture is 40 x 20 pt.
fn laid_out_as_the_body() {
    let mut s = Scenario::open(&file());
    let (_, (_, _, w, h), items) = laid_out(&mut s);
    assert!((w - BOX.2).abs() < 0.1 && (h - BOX.3).abs() < 0.1, "the box is as the file says: {w} x {h}");
    let cells: Vec<(f32, f32, f32, f32)> = items.iter().filter_map(|i| if let Item::Cell { x, y, w, h, .. } = i { Some((*x, *y, *w, *h)) } else { None }).collect();
    assert_eq!(cells.len(), 4, "the table's cells: {cells:?}");
    let first_line = items.iter().find_map(|i| if let Item::Line { y, h, .. } = i { Some(y + h) } else { None }).expect("the first line");
    let table_top = cells.iter().map(|c| c.1).fold(f32::MAX, f32::min);
    let table_bottom = cells.iter().map(|c| c.1 + c.3).fold(0.0, f32::max);
    assert!(table_top >= first_line - 0.5, "the table under the first line: {table_top} against {first_line}");
    let (px, py, pw, ph) = items.iter().find_map(|i| if let Item::Picture { x, y, w, h, .. } = i { Some((*x, *y, *w, *h)) } else { None }).expect("the picture is laid out");
    assert!((pw - PICTURE.0).abs() < 0.1 && (ph - PICTURE.1).abs() < 0.1, "the picture's size: {pw} x {ph}");
    assert!(py >= table_bottom - 0.5, "the picture under the table: {py} against {table_bottom}");
    for (x, _, cw, _) in &cells {
        assert!(*x >= -0.5 && x + cw <= BOX.2 + 0.5, "a cell within the box's width: {x} + {cw}");
    }
    assert!(px >= -0.5 && px + pw <= BOX.2 + 0.5, "the picture within the box: {px}");
}

/// A ① drawing: the picture of the box is drawn on the screen, over the box's white fill, where the layout put it.
fn picture_drawn_on_screen() {
    let mut s = Scenario::open(&file());
    s.settle();
    let (page, (bx, by, _, _), items) = laid_out(&mut s);
    let (x, y, w, h) = items.iter().find_map(|i| if let Item::Picture { x, y, w, h, .. } = i { Some((bx + x, by + y, *w, *h)) } else { None }).expect("the picture");
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    let frame = s.first_frame();
    let scale = frame.width() as f32 / s.update(|_, window, _| f32::from(window.viewport_size().width));
    let (x0, y0) = ((f32::from(origin.x) + x * k) * scale, (f32::from(origin.y) + y * k) * scale);
    let (x1, y1) = (x0 + w * k * scale, y0 + h * k * scale);
    let (mut red, mut all) = (0u32, 0u32);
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
    s.screenshot("issue402-text-box-blocks");
    assert!(all > 0 && red as f32 / all as f32 > 0.9, "the picture in the text box is drawn: {red} of {all} red");
}

/// Until the editing moves to the blocks (A ②): a text box whose text is edited is drawn from its edited paragraphs (the blocks are of the text as read),
/// so what is typed shows.
fn edited_keeps_its_text() {
    let mut s = Scenario::open(&file());
    let mut shape = the_box(&s.document());
    let read = shape.text_body().expect("its text").clone();
    assert!(read.flow_blocks().is_some(), "read as blocks");
    if let ibis_doc_model::ShapeKind::TextBox(body) | ibis_doc_model::ShapeKind::Auto(ibis_doc_model::AutoShape { text: Some(body), .. }) = &mut shape.kind {
        body.paragraphs[0].runs[0].text.push('X');
        assert!(body.flow_blocks().is_none(), "the edited text is not the blocks' any more");
    } else {
        panic!("a text box");
    }
}

/// A box with an outline of 12 pt, whose inner half the text is beside (K0192 Phase H7): its letters stay where they are when it is edited, where the shape's own text is drawn.
fn edited_stays_in_its_outline() {
    let outline = format!("<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"00A000\"/></a:solidFill></a:ln>", emu(12.0));
    let first = "<w:r><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:color w:val=\"0000FF\"/><w:sz w:val=\"48\"/></w:rPr><w:t>HHH</w:t></w:r>";
    let mut s = Scenario::open(&file_of("text-box-outline", &outline, first));
    s.settle();
    // The left and the top of the blue letters (pixels of the window).
    let letters = |s: &mut Scenario| -> (u32, u32) {
        let frame = s.first_frame();
        let blue = frame.enumerate_pixels().filter(|(_, _, p)| p.0[2] > 200 && p.0[0] < 60 && p.0[1] < 60);
        blue.fold((u32::MAX, u32::MAX), |(x, y), (px, py, _)| (x.min(px), y.min(py)))
    };
    let (page, (bx, by, _, _), _) = laid_out(&mut s);
    let before = letters(&mut s);
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    s.double_click((f32::from(origin.x) + (bx + 30.0) * k, f32::from(origin.y) + (by + 20.0) * k));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits the box");
    let after = letters(&mut s);
    assert!(before.0 < u32::MAX && after.0 < u32::MAX, "the letters are drawn: {before:?}, {after:?}");
    assert!(before.0.abs_diff(after.0) <= 1 && before.1.abs_diff(after.1) <= 2, "the letters stay at {before:?} when the box is edited, not at {after:?}");
}

/// K0409: text typed into a shape the file has with no style and no text is of Word's automatic colour over the shape's fill, while it is composed, typed, left and read again: white on a dark
/// fill, black on a light one and on none (Windows Word, 2026-12-24).
fn typed_in_a_shape_without_a_style() {
    let place = |s: &mut Scenario| {
        s.with(|e, _| {
            let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
            let of = |page: &crate::flow_layout::Page| page.items.iter().find_map(|i| if let Item::Shape { x, y, w, h, .. } = i { Some((*x, *y, *w, *h)) } else { None });
            pages.pages.iter().enumerate().find_map(|(n, page)| Some((n, of(page)?))).expect("the shape")
        })
    };
    for (name, fill, light) in [("black", "fillcolor=\"#000000\"", true), ("navy", "fillcolor=\"#203040\"", true), ("white", "fillcolor=\"#ffffff\"", false), ("none", "filled=\"f\"", false)] {
        let doc = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:v=\"urn:schemas-microsoft-com:vml\"><w:body><w:p><w:r><w:pict>\
             <v:rect id=\"r\" style=\"position:absolute;margin-left:20pt;margin-top:40pt;width:200pt;height:90pt\" {fill}/></w:pict></w:r></w:p></w:body></w:document>"
        );
        let mut s = Scenario::open(&written(&format!("k0409-{name}"), &doc));
        s.settle();
        // The pixels inside the shape, 6 from its edges, that are light (on a dark fill) or dark.
        let ink = |s: &mut Scenario| -> usize {
            let (page, (x, y, w, h)) = place(s);
            let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
            let frame = s.first_frame();
            let scale = frame.width() as f32 / s.update(|_, window, _| f32::from(window.viewport_size().width));
            let (x0, y0) = ((f32::from(origin.x) + x * k) * scale + 6.0, (f32::from(origin.y) + y * k) * scale + 6.0);
            let (x1, y1) = (x0 + w * k * scale - 12.0, y0 + h * k * scale - 12.0);
            let inside = |v: u32, a: f32, b: f32| (a..b).contains(&(v as f32));
            frame.enumerate_pixels().filter(|(px, py, p)| inside(*px, x0, x1) && inside(*py, y0, y1) && p.0[..3].iter().all(|c| if light { *c > 200 } else { *c < 60 })).count()
        };
        let empty = ink(&mut s);
        let (page, (x, y, w, h)) = place(&mut s);
        let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
        s.double_click((f32::from(origin.x) + (x + w / 2.0) * k, f32::from(origin.y) + (y + h / 2.0) * k));
        assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "{name}: a double click edits the shape");
        let seen = |s: &mut Scenario, what: &str| {
            s.settle();
            s.screenshot(&format!("k0409-{name}-{what}"));
            let now = ink(s);
            assert!(now > empty + 300, "{name}, {what}: the letters are seen: {empty} pixels without them, {now} with them");
        };
        s.ime_compose("\u{65e5}\u{672c}\u{8a9e}"); // i18n-ok: Japanese IME composition fixture.
        seen(&mut s, "composed");
        s.ime_commit("\u{65e5}\u{672c}\u{8a9e}"); // i18n-ok: the same.
        seen(&mut s, "typed");
        s.key("escape");
        s.key("escape");
        seen(&mut s, "left");
        s.save_as("k0409.docx");
        s.reload_saved();
        seen(&mut s, "read-again");
    }
}

/// The one entry (implimentationRule.md 2): a text box's blocks are laid out by what lays out a cell's (`stack_blocks`) and painted by what paints a page's
/// (`paint_items`); whether a body is laid out so is said in one place (`flow_blocks_of`, over `TextBody::flow_blocks`).
fn one_layout_rule() {
    let layout = include_str!("../flow_layout.rs");
    let view = include_str!("../page_view.rs");
    let code = |source: &str| source.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let layout = code(layout);
    let view = code(view);
    assert_eq!(layout.matches(".flow_blocks()").count(), 1, "TextBody::flow_blocks is asked in flow_blocks_of only");
    assert_eq!(layout.matches("self.stack_blocks(").count(), 2, "blocks are stacked for a cell and a text box by the one stack_blocks");
    assert!(layout.contains("fn text_box_flow") && layout.split("fn text_box_flow").nth(1).is_some_and(|rest| rest.split("\n    fn ").next().is_some_and(|f| f.contains("self.stack_blocks("))), "a text box's blocks go through stack_blocks");
    assert_eq!(view.matches("paint_items(window").count(), 3, "a page's items and a text box's are painted by the one paint_items (its definition and two calls)");
    assert_eq!(view.matches("item_elements(").count(), 3, "a page's pictures and shapes and a text box's are made by the one item_elements (its definition and two calls)");
}

/// The boxes of each page in the order they are drawn, each as the text drawn in it, where each is held to its own text: the text laid out for a shape (`Page::shape_texts`) is the one
/// of the shape drawn there. (A box with none laid out is drawn with the shape's own text.)
fn boxes_with_their_own_text(name: &str, pages: &crate::flow_layout::Pagination) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for (number, page) in pages.pages.iter().enumerate() {
        let mut boxes = Vec::new();
        for (at, shape) in page.items.iter().filter_map(|it| if let Item::Shape { shape, .. } = it { Some(shape) } else { None }).enumerate() {
            let own = shape.text_body().map(|b| b.paragraphs.iter().flat_map(|p| &p.runs).map(|r| r.text.as_str()).collect::<String>());
            let drawn = page.shape_texts.get(&at).map(|items| items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_ref()) } else { None }).collect::<String>());
            assert!(drawn.is_none() || drawn == own, "{name}, page {}: shape {at} is drawn with {drawn:?}, its own text is {own:?}", number + 1);
            assert!(drawn.is_some() || shape.text_body().is_none_or(|b| b.flow_blocks().is_none()), "{name}, page {}: {own:?} is laid out", number + 1);
            boxes.extend(own.map(|text| (!shape.floating.as_ref().is_some_and(|f| f.behind_doc), text)));
        }
        // (The page draws the ones behind the text first: `page_view::item_elements`.)
        boxes.sort_by_key(|(front, _)| *front);
        out.push(boxes.into_iter().map(|(_, text)| text).collect());
    }
    out
}

/// The document of boxes whose `relativeHeight` is in another order than they come in (two, three, three of one docPr id, two behind the text between two before it, on three pages, and two
/// in the header and in the footer; apples round each page), as Windows Word's PDF has them (2026-12-17): the boxes of a page from the undermost.
const ORDER: &[&[&str]] = &[
    &[
        "behind second", "behind first", "front second", "front first", "three third", "footer second", "footer first", "three second", "header second", "header first", "three first", "two second",
        "two first", "id third", "id second", "id first",
    ],
    &["page two second", "page two first", "footer second", "footer first", "header second", "header first"],
    &["page three second", "page three first", "footer second", "footer first", "header second", "header first", "old box"],
];

fn held_to_the_order(name: &str, pages: &crate::flow_layout::Pagination) {
    let boxes: Vec<Vec<String>> = boxes_with_their_own_text(name, pages).into_iter().map(|p| p.into_iter().filter(|t| t.contains(' ')).collect()).collect();
    assert_eq!(boxes, ORDER, "{name}");
}

/// Each box is drawn with its own text whatever is put before it on the page: boxes in front of one another in another order than the document's, with a watermark, with the squares of
/// manuscript paper and with both under them; and again from the cache.
fn has_its_own_text_in_any_order() {
    use ibis_doc_model::flow::{GenkoPaper, GenkoStyle, Watermark};
    let mut s = Scenario::open("test/fixtures/issue402-box-order.docx");
    let plain = s.document();
    let watermark = Watermark { text: "社外秘".into(), font: "ＭＳ ゴシック".into(), color: ibis_doc_model::Rgb(0xC0C0C0), semitransparent: true, rotation: 315, size: None };
    let genko = GenkoPaper { style: GenkoStyle::Grid, chars: 20, lines: 20, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
    // The body's items, which the header's editing hides or makes faint: the same whatever is under the page.
    let body = |pages: &crate::flow_layout::Pagination| -> Vec<(usize, usize)> {
        pages.pages.iter().map(|p| &p.items[p.hf_behind_count..p.body_items_count]).map(|i| (i.len(), i.iter().filter(|i| matches!(i, Item::Line { .. })).count())).collect()
    };
    let mut plain_body = None;
    let mut wrong = Vec::new();
    for (name, marked, squared) in [("plain", false, false), ("watermark", true, false), ("manuscript paper", false, true), ("both", true, true)] {
        let mut doc = plain.clone();
        doc.watermark = marked.then(|| watermark.clone());
        doc.genko = squared.then(|| genko.clone());
        let doc = std::sync::Arc::new(doc);
        for time in ["", ", again"] {
            let pages = s.with(|e, _| crate::flow_layout::pages(&doc, &e.resources));
            let range = body(&pages);
            for para in pages.pages.iter().flat_map(|p| &p.items[p.hf_behind_count..p.body_items_count]).filter_map(|i| if let Item::Line { para, .. } = i { Some(*para) } else { None }) {
                if !matches!(ibis_doc_model::flow_command::locate(&doc, para), Some((ibis_doc_model::Container::Body, _))) {
                    wrong.push(format!("{name}{time}: a line of paragraph {para}, not of the body, is among the body's"));
                }
            }
            if *plain_body.get_or_insert(range.clone()) != range {
                wrong.push(format!("{name}{time}: the body's items and lines are {range:?}, not {plain_body:?}"));
            }
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| held_to_the_order(&format!("{name}{time}"), &pages))) {
                wrong.push(e.downcast_ref::<String>().cloned().unwrap_or_default());
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same with the watermark of a file (Word's, in the header).
fn has_its_own_text_with_a_watermark() {
    let mut s = Scenario::open("test/fixtures/issue402-box-order-watermark.docx");
    assert!(s.document().watermark.is_some(), "the file's watermark");
    let pages = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    held_to_the_order("the file's watermark", &pages);
}

/// While the text of one box is edited and after it, the others are drawn with theirs.
fn has_its_own_text_while_another_is_edited() {
    let mut s = Scenario::open("test/fixtures/issue402-box-order.docx");
    s.settle();
    let laid = |s: &mut Scenario| s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let pages = laid(&mut s);
    let (x, y) = pages.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Item::Shape { shape, x, y, .. } if shape.text_body().is_some_and(|b| b.text() == "three first") => Some((*x, *y)),
            _ => None,
        })
        .expect("the box");
    let (origin, k) = s.with(|e, _| e.page_origin(0)).expect("the page is placed");
    s.screenshot("issue402-text-box-order");
    s.double_click((f32::from(origin.x) + (x + 30.0) * k, f32::from(origin.y) + (y + 11.0) * k));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits the box");
    held_to_the_order("editing", &laid(&mut s));
    s.type_text("Q");
    s.settle();
    boxes_with_their_own_text("typed", &laid(&mut s));
    s.key("escape");
    s.key("escape");
    s.settle();
    let after = boxes_with_their_own_text("after", &laid(&mut s));
    assert!(after[0].iter().any(|t| t.contains('Q')), "what was typed is kept: {after:?}");
    assert_eq!(after[0].len(), ORDER[0].len(), "{after:?}");
}
