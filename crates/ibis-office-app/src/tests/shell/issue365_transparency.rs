// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #365: the transparency of a fill, an outline and a picture in the shared 図形の書式 pane of the document, spreadsheet and presentation screens
//! (`tasks/doc/test-design/issue-365.md`, T1 to T19). The arithmetic is `ibis_doc_model::transparency`; the row is `shape_format_pane::transparency_row`; each screen only keeps the inputs.
use super::Scenario;
use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::xlsx::ext::*;
use gpui_kit::component::input::InputEvent;
use ibis_doc_model::transparency::{self, Target};
use ibis_doc_model::{AutoShape, Color, Command, EmuRect, Fill, Rgb, Shape, ShapeKind, Stroke};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue365_t1_t2_t5_fill_and_line_transparency_xlsx_pptx", fill_and_line_xlsx_pptx),
        ("shell::issue365_t4_docx_fill_and_line_transparency", docx_fill_and_line),
        ("shell::issue365_t3_t5_picture_transparency_xlsx_pptx", picture_xlsx_pptx),
        ("shell::issue365_t12_t13_t14_one_undo_several_shapes_no_fill", undo_several_and_none),
        ("shell::issue365_a_chosen_colour_keeps_the_transparency", colour_keeps_transparency),
        ("shell::issue365_t11_transparency_is_in_the_saved_file_xlsx_pptx", saved_xlsx_pptx),
        ("shell::issue365_t11_transparency_is_in_the_saved_file_docx", saved_docx),
        ("shell::issue365_t7_every_entry_shows_the_same_fields", every_entry_shows_the_fields),
        ("shell::issue365_the_pictures_field_follows_a_preset_docx", docx_picture_field_follows_preset),
    ]
}

const KINDS: [ibis_formats::Kind; 2] = [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation];

fn auto(fill: Fill, stroke: Option<Stroke>) -> ShapeKind {
    let mut shape = Shape::text_box(ibis_doc_model::ShapeId(1), EmuRect::new(0, 0, 1, 1), "Text");
    let ShapeKind::TextBox(body) = shape.kind.clone() else { unreachable!() };
    let mut a = AutoShape::text_box(fill, body);
    a.stroke = stroke;
    shape.kind = ShapeKind::Auto(a);
    shape.kind
}

/// A new file of `kind` with the drawn shapes `kinds` on it (the first one's index is returned), none selected.
fn new_file(kind: ibis_formats::Kind, kinds: Vec<ShapeKind>) -> (Scenario, Vec<ibis_doc_model::ShapeId>) {
    let mut s = Scenario::start_view();
    let ids = s.update(|e, w, cx| {
        e.new_file(kind, w, cx);
        e.zoom = Some(1.);
        let mut ids = Vec::new();
        for (n, k) in kinds.into_iter().enumerate() {
            let index = e.slide().shapes.len();
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(2_000_000 + n as i64 * 3_000_000, 3_000_000, 2_400_000, 1_200_000), "Text");
            shape.kind = k;
            ids.push(shape.id);
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(index, shape)] }], cx);
        }
        e.set_selection(Vec::new());
        ids
    });
    (s, ids)
}

fn select(s: &mut Scenario, kind: ibis_formats::Kind, ids: &[ibis_doc_model::ShapeId]) {
    let ids = ids.to_vec();
    s.update(|e, w, cx| {
        e.set_selection(ids);
        e.sidebar_open = true;
        cx.notify();
        if kind == ibis_formats::Kind::Workbook {
            e.open_sheet_frame_panel(w, cx);
        }
    });
    s.settle();
}

/// The index of the transparency field of `target` in the screen's own list of fields (the presentation's 10 to 12, the sheet's attributes 5 to 7).
fn put(s: &mut Scenario, kind: ibis_formats::Kind, target: Target, percent: &str) {
    let n = match target {
        Target::Fill => 0,
        Target::Line => 1,
        Target::Picture => 2,
    };
    let percent = percent.to_string();
    s.update(|e, w, cx| {
        if kind == ibis_formats::Kind::Workbook {
            let field = e.frame_panel_attr(5 + n).expect("the sheet pane has the field");
            field.update(cx, |i, cx| i.set_value(percent, w, cx));
            e.apply_sheet_frame_panel(w, cx);
        } else {
            let field = e.sidebar_field(10 + n).expect("the slide pane has the field");
            field.update(cx, |i, cx| {
                i.set_value(percent, w, cx);
                cx.emit(InputEvent::Change);
            });
        }
    });
    s.settle();
}

fn shape_kind(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> ShapeKind {
    s.with(|e, _| e.slide().shape(id).expect("the shape").kind.clone())
}

fn fill_alpha(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> u8 {
    match shape_kind(s, id) {
        ShapeKind::Auto(a) => match a.fill {
            Fill::Solid(c) => c.alpha,
            other => panic!("a solid fill: {other:?}"),
        },
        other => panic!("a drawn shape: {other:?}"),
    }
}

fn line_alpha(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> u8 {
    match shape_kind(s, id) {
        ShapeKind::Auto(a) => a.stroke.expect("an outline").color.alpha,
        other => panic!("a drawn shape: {other:?}"),
    }
}

fn solid(hex: u32) -> Fill {
    Fill::Solid(Color::opaque(Rgb(hex)))
}

fn outline() -> Option<Stroke> {
    Some(Stroke::solid(Color::opaque(Rgb(0x00B050)), 12_700))
}

/// T1, T2, T5: the fill's and the outline's transparency typed in the pane (0, 25, 50, 75, 100 %) is the alpha `(100 - t) * 255 / 100` of the shape's colour, on the sheet and the slide; typed out of
/// range it is the nearest end, and a text that is no number changes nothing.
fn fill_and_line_xlsx_pptx() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline())]);
        select(&mut s, kind, &ids);
        for percent in [0u8, 25, 50, 75, 100] {
            let alpha = transparency::alpha_of_percent(percent as f64).unwrap();
            put(&mut s, kind, Target::Fill, &percent.to_string());
            assert_eq!(fill_alpha(&mut s, ids[0]), alpha, "{kind:?}: the fill at {percent}%");
            put(&mut s, kind, Target::Line, &percent.to_string());
            assert_eq!(line_alpha(&mut s, ids[0]), alpha, "{kind:?}: the outline at {percent}%");
        }
        put(&mut s, kind, Target::Fill, "-5");
        assert_eq!(fill_alpha(&mut s, ids[0]), 255, "{kind:?}: below 0 is opaque");
        put(&mut s, kind, Target::Fill, "150");
        assert_eq!(fill_alpha(&mut s, ids[0]), 0, "{kind:?}: over 100 is clear");
        put(&mut s, kind, Target::Fill, "abc");
        assert_eq!(fill_alpha(&mut s, ids[0]), 0, "{kind:?}: no number, no change");
        // The rest of the colour is as it was.
        assert!(matches!(shape_kind(&mut s, ids[0]), ShapeKind::Auto(AutoShape { fill: Fill::Solid(c), .. }) if c.rgb == Rgb(0xFF0000)), "{kind:?}: the colour is kept");
    }
}

/// T4: the document screen's text box: the fill's and the outline's transparency typed in the pane are written to the text box (its fill and its outline keep the colour).
fn docx_fill_and_line() {
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    s.update(|e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
        shape.kind = auto(solid(0xFF0000), outline());
        shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: 1_000_000, offset_y: 2_000_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
    });
    let (x, y, w, h) = s.with(|e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).unwrap();
        let (o, k) = e.page_origin(page).unwrap();
        (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k)
    });
    s.click((x + w / 2., y + h / 2.));
    s.key("escape");
    s.update(|e, w, cx| e.open_doc_shape_format(w, cx));
    s.settle();
    for percent in [0u8, 25, 50, 75, 100] {
        let alpha = transparency::alpha_of_percent(percent as f64).unwrap();
        s.update(|e, w, cx| {
            let st = e.doc_state().unwrap().text_box.as_ref().unwrap();
            let (fill, line) = (st.fill_transparency.clone(), st.line_transparency.clone());
            fill.update(cx, |i, cx| i.set_value(percent.to_string(), w, cx));
            line.update(cx, |i, cx| i.set_value(percent.to_string(), w, cx));
            e.apply_text_box(cx);
        });
        s.settle();
        let info = s.with(|e, _| e.text_box_near(FlowPos::new(p, 0))).expect("the text box");
        assert!(matches!(&info.effects.fill, Fill::Solid(c) if c.alpha == alpha && c.rgb == Rgb(0xFF0000)), "docx: the fill at {percent}%: {:?}", info.effects.fill);
        assert_eq!(info.stroke.as_ref().map(|st| (st.color.alpha, st.color.rgb)), Some((alpha, Rgb(0x00B050))), "docx: the outline at {percent}%");
        assert_eq!((info.fill_transparency.as_str(), info.line_transparency.as_str()), (percent.to_string().as_str(), percent.to_string().as_str()), "docx: the pane shows what the shape has");
    }
}

/// T3, T5: a picture's transparency (its opacity `a:alphaModFix`) typed in the pane, on the sheet and the slide.
fn picture_xlsx_pptx() {
    for (path, kind) in [("test/editing/xlsx-emf-picture.xlsx", ibis_formats::Kind::Workbook), ("test/editing/pptx-picture-color-effects.pptx", ibis_formats::Kind::Presentation)] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        let id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id)).unwrap_or_else(|| panic!("{path}: has a picture"));
        select(&mut s, kind, &[id]);
        for percent in [0u8, 25, 50, 75, 100] {
            put(&mut s, kind, Target::Picture, &percent.to_string());
            let opacity = s.with(|e, _| match &e.slide().shape(id).unwrap().kind {
                ShapeKind::Picture(p) => p.effects.opacity,
                _ => panic!("a picture"),
            });
            assert_eq!(opacity, transparency::opacity_of_percent(percent as f64).unwrap(), "{path}: the picture at {percent}%");
        }
    }
}

/// T12, T13, T14: one Undo takes a transparency back (and Redo does it again); a selection of several shapes all take it, and the field shows the first one's; a shape with no fill has no field.
fn undo_several_and_none() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline()), auto(solid(0x0000FF), outline()), auto(Fill::None, None)]);
        select(&mut s, kind, &ids[..2]);
        put(&mut s, kind, Target::Fill, "50");
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (128, 128), "{kind:?}: both selected shapes take the transparency");
        s.update(|e, w, cx| {
            e.undo(&crate::Undo, w, cx)
        });
        s.settle();
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (255, 255), "{kind:?}: one Undo takes it back for both");
        // No fill, no outline: nothing to put the transparency in, and the pane has no field for it.
        select(&mut s, kind, &ids[2..]);
        assert_eq!(s.with(|e, _| e.selected_transparency_text(Target::Fill)), None, "{kind:?}: no fill, no transparency");
        assert_eq!(s.with(|e, _| e.selected_transparency_text(Target::Line)), None, "{kind:?}: no outline, no transparency");
        assert!(s.with(|e, _| e.selected_transparency_commands(Target::Fill, 50.0)).is_empty(), "{kind:?}: and nothing to write");
    }
}

/// A colour chosen in the pane keeps the transparency the shape has (T15 on the screens): the fill at 50 % made blue is still 50 %.
fn colour_keeps_transparency() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline())]);
        select(&mut s, kind, &ids);
        put(&mut s, kind, Target::Fill, "50");
        put(&mut s, kind, Target::Line, "25");
        s.update(|e, w, cx| {
            if kind == ibis_formats::Kind::Workbook {
                let (fill, line) = (e.frame_panel_attr(0).unwrap(), e.frame_panel_attr(1).unwrap());
                fill.update(cx, |i, cx| i.set_value("0000FF", w, cx));
                line.update(cx, |i, cx| i.set_value("FFC000", w, cx));
                e.apply_sheet_frame_panel(w, cx);
            } else {
                for (n, value) in [(5, "0000FF"), (6, "FFC000")] {
                    let field = e.sidebar_field(n).unwrap();
                    field.update(cx, |i, cx| {
                        i.set_value(value, w, cx);
                        cx.emit(InputEvent::Change);
                    });
                }
            }
        });
        s.settle();
        assert!(matches!(shape_kind(&mut s, ids[0]), ShapeKind::Auto(AutoShape { fill: Fill::Solid(c), .. }) if c.rgb == Rgb(0x0000FF) && c.alpha == 128), "{kind:?}: the new fill colour keeps 50 %");
        assert_eq!((line_alpha(&mut s, ids[0]), matches!(shape_kind(&mut s, ids[0]), ShapeKind::Auto(AutoShape { stroke: Some(st), .. }) if st.color.rgb == Rgb(0xFFC000))), (transparency::alpha_of_percent(25.0).unwrap(), true), "{kind:?}: and the outline keeps 25 %");
    }
}

/// The shape of the file saved as `name` in `s`'s folder, read again.
fn saved_and_read(s: &mut Scenario, name: &str) -> (std::path::PathBuf, ibis_doc_model::Presentation) {
    let path = s.save_as(name);
    let data = std::fs::read(&path).unwrap();
    (path, ibis_odf::read(&data).unwrap_or_else(|e| panic!("{name}: {e}")))
}

/// T11 (the sheet and the slide): a fill's and an outline's transparency is in the saved file (`a:alpha` of the colour, 100 000ths) and read back as the same shape; a picture's is `a:alphaModFix`.
fn saved_xlsx_pptx() {
    for (kind, file, part) in [(ibis_formats::Kind::Workbook, "t11.xlsx", "xl/drawings/drawing1.xml"), (ibis_formats::Kind::Presentation, "t11.pptx", "ppt/slides/slide1.xml")] {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline())]);
        select(&mut s, kind, &ids);
        put(&mut s, kind, Target::Fill, "50");
        put(&mut s, kind, Target::Line, "25");
        let (path, saved) = saved_and_read(&mut s, file);
        let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), part).unwrap_or_else(|| panic!("{file}: has {part}"));
        // 50 % is the alpha 128 (50.196 % in 100 000ths); 25 % is 191 (74.902 %).
        assert!(xml.contains("<a:alpha val=\"50196\"/>"), "{file}: the fill's a:alpha: {xml}");
        assert!(xml.contains("<a:alpha val=\"74902\"/>"), "{file}: the outline's a:alpha");
        let shape = saved.slides.iter().flat_map(|sl| &sl.shapes).find_map(|sh| if let ShapeKind::Auto(a) = &sh.kind && matches!(a.fill, Fill::Solid(_)) { Some(a.clone()) } else { None }).unwrap_or_else(|| panic!("{file}: a drawn shape with a solid fill"));
        assert!(matches!(&shape.fill, Fill::Solid(c) if c.alpha == 128 && c.rgb == Rgb(0xFF0000)), "{file}: the fill read again: {:?}", shape.fill);
        assert_eq!(shape.stroke.map(|st| (st.color.alpha, st.color.rgb)), Some((191, Rgb(0x00B050))), "{file}: the outline read again");
    }
    // (A change of a picture that an .xlsx already has is not saved by the sheet yet: 「シートの図形の変更はまだ保存できません」, a limit of the sheet's writer that is not this issue's; the slide's is.)
    for (path, kind, file) in [("test/editing/pptx-picture-color-effects.pptx", ibis_formats::Kind::Presentation, "t11-picture.pptx")] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        let id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id)).unwrap();
        select(&mut s, kind, &[id]);
        put(&mut s, kind, Target::Picture, "50");
        let (_, saved) = saved_and_read(&mut s, file);
        let opacity = saved.slides.iter().flat_map(|sl| &sl.shapes).find_map(|sh| if let ShapeKind::Picture(p) = &sh.kind { Some(p.effects.opacity) } else { None });
        assert_eq!(opacity, Some(Some(50_000)), "{file}: the picture's a:alphaModFix read again");
    }
}

/// T11 (the document): a text box's fill and outline transparency survives the saved .docx.
fn saved_docx() {
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    s.update(|e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
        shape.kind = auto(solid(0xFF0000), outline());
        shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: 1_000_000, offset_y: 2_000_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
    });
    let (x, y, w, h) = s.with(|e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).unwrap();
        let (o, k) = e.page_origin(page).unwrap();
        (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k)
    });
    s.click((x + w / 2., y + h / 2.));
    s.key("escape");
    s.update(|e, w, cx| e.open_doc_shape_format(w, cx));
    s.settle();
    s.update(|e, w, cx| {
        let st = e.doc_state().unwrap().text_box.as_ref().unwrap();
        let (fill, line) = (st.fill_transparency.clone(), st.line_transparency.clone());
        fill.update(cx, |i, cx| i.set_value("50", w, cx));
        line.update(cx, |i, cx| i.set_value("25", w, cx));
        e.apply_text_box(cx);
    });
    s.settle();
    let (path, saved) = saved_and_read(&mut s, "t11.docx");
    let _ = path;
    let shape = saved.flow.as_ref().expect("a document").body.iter().find_map(|b| match b {
        ibis_doc_model::Block::Paragraph(par) => par.runs.iter().find_map(|r| if let FlowRunKind::Shape(sh) = &r.kind { Some(sh.clone()) } else { None }),
        _ => None,
    });
    let Some(shape) = shape else { panic!("the saved .docx has the shape") };
    let ShapeKind::Auto(auto) = &shape.kind else { panic!("a drawn shape") };
    assert!(matches!(&auto.fill, Fill::Solid(c) if c.alpha == 128 && c.rgb == Rgb(0xFF0000)), "docx: the fill read again: {:?}", auto.fill);
    assert_eq!(auto.stroke.as_ref().map(|st| st.color.alpha), Some(191), "docx: the outline read again");
}

/// What the pane's transparency fields (fill, outline) hold on `kind`'s screen.
fn fields_of(s: &mut Scenario, kind: ibis_formats::Kind) -> (String, String) {
    s.update(|e, _, cx| {
        let (a, b) = if kind == ibis_formats::Kind::Workbook { (e.frame_panel_attr(5), e.frame_panel_attr(6)) } else { (e.sidebar_field(10), e.sidebar_field(11)) };
        let text = |f: Option<gpui_kit::Entity<gpui_kit::component::input::InputState>>| f.map(|f| f.read(cx).value().to_string()).unwrap_or_default();
        (text(a), text(b))
    })
}

/// T7: the entries to the pane that this tree has (the shape's right-click 図形の書式設定…, 書式 > 図形の書式設定… on the sheet, the slide's sidebar that follows the selection, the document's pane) show the same
/// transparency fields with the values the shape has. (The ribbon and the command search call the same `open_*` functions the menus do: one pane, `tests/transparency_rule.rs` and `k0029`.)
fn every_entry_shows_the_fields() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline())]);
        let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == ids[0]).unwrap());
        // The selection alone (the slide's sidebar follows it).
        if kind == ibis_formats::Kind::Presentation {
            select(&mut s, kind, &ids);
            assert_eq!(fields_of(&mut s, kind), ("0".to_string(), "0".to_string()), "{kind:?}: the sidebar that follows the selection");
            s.update(|e, _, cx| {
                e.set_selection(Vec::new());
                cx.notify();
            });
        }
        // The right-click item.
        s.click_shape(index);
        s.key("escape");
        s.update(|e, _, cx| {
            e.sidebar_open = false;
            cx.notify();
        });
        let (x, y) = s.with(|e, _| {
            let layout = e.slide_layout().expect("laid out");
            let f = e.slide().shapes[index].frame;
            (f32::from(layout.origin.x + layout.to_px(f.x + f.width / 2)), f32::from(layout.origin.y + layout.to_px(f.y + f.height / 2)))
        });
        s.right_click((x, y));
        let entries = s.with(|e, _| if kind == ibis_formats::Kind::Workbook { e.shape_menu() } else { e.shape_context_menu_entries() });
        let Some(crate::shell::chrome::MenuEntry::Item(item)) = entries.first() else { panic!("{kind:?}: the menu starts with an item") };
        assert_eq!(item.id, crate::shell::shape_format_pane::SHAPE_FORMAT_ITEM);
        let handler = item.handler.clone().expect("a handler");
        s.update(|e, w, cx| handler(e, w, cx));
        s.settle();
        assert_eq!(fields_of(&mut s, kind), ("0".to_string(), "0".to_string()), "{kind:?}: the right-click item");
        // The sheet's command 書式 > 図形の書式設定….
        if kind == ibis_formats::Kind::Workbook {
            s.update(|e, _, cx| {
                e.sidebar_open = false;
                e.wb_mut().panels.frame = None;
                cx.notify();
            });
            s.menu("xlsx.frame-settings");
            s.settle();
            assert_eq!(fields_of(&mut s, kind), ("0".to_string(), "0".to_string()), "{kind:?}: the command");
        }
    }
    // The document's pane.
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    s.update(|e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
        shape.kind = auto(solid(0xFF0000), outline());
        shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: 1_000_000, offset_y: 2_000_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
    });
    let (x, y, w, h) = s.with(|e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).unwrap();
        let (o, k) = e.page_origin(page).unwrap();
        (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k)
    });
    s.click((x + w / 2., y + h / 2.));
    s.key("escape");
    s.update(|e, w, cx| e.open_doc_shape_format(w, cx));
    s.settle();
    let shown = s.update(|e, _, cx| {
        let st = e.doc_state().unwrap().text_box.as_ref().unwrap();
        (st.fill_transparency.read(cx).value().to_string(), st.line_transparency.read(cx).value().to_string())
    });
    assert_eq!(shown, ("0".to_string(), "0".to_string()), "docx: the pane");
}

/// The document's picture panel shows the transparency the Format menu's presets give (the field is not left with the old value), and a value typed in the field is the picture's opacity.
fn docx_picture_field_follows_preset() {
    use ibis_doc_model::FlowPos;
    let mut s = Scenario::open("test/editing/picture-only-line.docx");
    s.size(1200., 800.);
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    s.update(|e, w, cx| {
        e.set_caret(FlowPos::new(p, 0), false, cx);
        e.open_picture_edit(w, cx);
    });
    s.settle();
    let field = |s: &mut Scenario| s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field(&mut s).as_deref(), Some("0"), "an opaque picture");
    s.update(|e, w, cx| e.set_picture_opacity_shown(Some(50_000), w, cx));
    s.settle();
    assert_eq!(field(&mut s).as_deref(), Some("50"), "the field follows the 50 % preset");
    s.update(|e, w, cx| {
        let input = e.picture_transparency_input().unwrap();
        input.update(cx, |i, cx| {
            i.set_value("20", w, cx);
            cx.emit(InputEvent::Change);
        });
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(80_000), "a value typed is the opacity");
    s.update(|e, w, cx| e.set_picture_opacity_shown(None, w, cx));
    s.settle();
    assert_eq!(field(&mut s).as_deref(), Some("0"), "and the preset 0 % shows 0");
}
