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
        ("shell::issue365_the_pictures_field_follows_the_opacity_docx", docx_picture_field_follows_preset),
        ("shell::issue365_t16_saved_xml_is_offices_xlsx_pptx", t16_saved_xml_xlsx_pptx),
        ("shell::issue365_t16_saved_xml_is_offices_docx", t16_saved_xml_docx),
        ("shell::issue365_t17_reads_offices_values_and_keeps_them", t17_reads_offices_values),
        ("shell::issue365_t9_no_picture_transparency_presets", t9_no_presets_every_screen),
        ("shell::issue365_t13_mixed_selection_is_blank", t13_mixed_selection_is_blank),
        ("shell::issue365_t14_group", t14_group),
        ("shell::issue365_t15_some_without_fill", t15_some_without_fill),
        ("shell::issue365_t5_picture_outline", t5_picture_outline),
        ("shell::issue365_t24_gradient_stops", t24_gradient_stops),
        ("shell::issue365_t6_fields_show_the_values", t6_fields_show_the_values),
        ("shell::issue365_t8_every_entry_every_screen", t8_every_entry_every_screen),
        ("shell::issue365_t12_undo_redo_every_screen", t12_undo_redo_every_screen),
        ("shell::k0180_t1_t2_entries_open_the_shared_pane_for_a_picture", k0180_t1_t2_entries_open_the_shared_pane),
        ("shell::k0180_t3_t6_picture_size_and_alt_text_open_the_picture_tab", k0180_t3_picture_size_opens_the_picture_tab),
        ("shell::k0180_t8_shapes_have_no_picture_tab", k0180_t8_shapes_have_no_picture_tab),
        ("shell::k0180_t12_every_picture_input_is_on_the_picture_tab", k0180_t12_every_picture_input_is_on_the_picture_tab),
        ("shell::k0180_t15_t16_tabs_keep_values_and_the_last_tab", k0180_t15_t16_tabs_keep_values_and_the_last_tab),
        ("shell::k0180_t26_picture_tabs_on_the_sheet_and_the_slide", k0180_t26_picture_tabs_on_the_sheet_and_the_slide),
        ("shell::k0180_t4_command_search", k0180_t4_command_search),
        ("shell::k0180_t5_double_click_a_picture_does_not_open_the_pane", k0180_t5_double_click_a_picture),
        ("shell::k0180_t7_a_floating_picture", k0180_t7_a_floating_picture),
        ("shell::k0180_t10_selection_change_updates_the_pane", k0180_t10_selection_change_updates_the_pane),
        ("shell::k0180_t13_t18_t19_inputs_undo_redo", k0180_t13_t18_t19_inputs_undo_redo),
        ("shell::k0180_t14_transparency_spinner", k0180_t14_transparency_spinner),
        ("shell::k0180_t17_shape_tab_on_a_picture", k0180_t17_shape_tab_on_a_picture),
        ("shell::k0180_t20_mcp_change_shows_in_the_pane", k0180_t20_mcp_change_shows_in_the_pane),
        ("shell::k0180_t21_save_and_reopen", k0180_t21_save_and_reopen),
        ("shell::k0180_t7_picture_in_a_cell_and_in_the_header", k0180_t7_picture_in_a_cell_and_in_the_header),
        ("shell::k0180_t27_narrow_and_english", k0180_t27_narrow_and_english),
        ("shell::k0180_t9_a_picture_and_a_shape_selected", k0180_t9_mixed_selection),
        ("shell::issue365_t21_t22_drawn_like_office", t21_t22_drawn_like_office),
        ("shell::issue365_t23_pdf_uses_alpha_states", t23_pdf_uses_alpha_states),
        ("shell::issue365_t26_other_views", t26_other_views),
        ("shell::issue365_t25_picture_combinations", t25_picture_combinations),
        ("shell::issue365_t25b_gray_clear_and_transparency", t25b_gray_clear_and_transparency),
        ("shell::issue365_t25c_new_picture_colour_effects_are_saved", t25c_new_picture_colour_effects_are_saved),
        ("shell::issue365_t24_combinations", t24_combinations),
        ("shell::issue365_t24d_turned_text_is_cut_by_the_turned_box", t24d_turned_text_is_cut_by_the_turned_box),
        ("shell::issue365_t24e_turned_shape_anchor_on_the_sheet", t24e_turned_shape_anchor_on_the_sheet),
    ]
}

/// Not run with the others: the files of the Office check (W1).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::issue365_w1_make_files", w1_make_files as fn())]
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

fn fill_alpha(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> ibis_doc_model::Alpha {
    match shape_kind(s, id) {
        ShapeKind::Auto(a) => match a.fill {
            Fill::Solid(c) => c.alpha,
            other => panic!("a solid fill: {other:?}"),
        },
        other => panic!("a drawn shape: {other:?}"),
    }
}

fn line_alpha(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> ibis_doc_model::Alpha {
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
        assert_eq!(fill_alpha(&mut s, ids[0]), ibis_doc_model::Alpha::OPAQUE, "{kind:?}: below 0 is opaque");
        put(&mut s, kind, Target::Fill, "150");
        assert_eq!(fill_alpha(&mut s, ids[0]), ibis_doc_model::Alpha::CLEAR, "{kind:?}: over 100 is clear");
        put(&mut s, kind, Target::Fill, "abc");
        assert_eq!(fill_alpha(&mut s, ids[0]), ibis_doc_model::Alpha::CLEAR, "{kind:?}: no number, no change");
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
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (ibis_doc_model::Alpha::from_ooxml(50_000), ibis_doc_model::Alpha::from_ooxml(50_000)), "{kind:?}: both selected shapes take the transparency");
        s.update(|e, w, cx| {
            e.undo(&crate::Undo, w, cx)
        });
        s.settle();
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (ibis_doc_model::Alpha::OPAQUE, ibis_doc_model::Alpha::OPAQUE), "{kind:?}: one Undo takes it back for both");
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
        assert!(matches!(shape_kind(&mut s, ids[0]), ShapeKind::Auto(AutoShape { fill: Fill::Solid(c), .. }) if c.rgb == Rgb(0x0000FF) && c.alpha == ibis_doc_model::Alpha::from_ooxml(50_000)), "{kind:?}: the new fill colour keeps 50 %");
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
        // 50 % is 50000 in 100 000ths, 25 % is 75000, as Office writes them.
        assert!(xml.contains("<a:alpha val=\"50000\"/>"), "{file}: the fill's a:alpha: {xml}");
        assert!(xml.contains("<a:alpha val=\"75000\"/>"), "{file}: the outline's a:alpha");
        let shape = saved.slides.iter().flat_map(|sl| &sl.shapes).find_map(|sh| if let ShapeKind::Auto(a) = &sh.kind && matches!(a.fill, Fill::Solid(_)) { Some(a.clone()) } else { None }).unwrap_or_else(|| panic!("{file}: a drawn shape with a solid fill"));
        assert!(matches!(&shape.fill, Fill::Solid(c) if c.alpha == ibis_doc_model::Alpha::from_ooxml(50_000) && c.rgb == Rgb(0xFF0000)), "{file}: the fill read again: {:?}", shape.fill);
        assert_eq!(shape.stroke.map(|st| (st.color.alpha, st.color.rgb)), Some((ibis_doc_model::Alpha::from_ooxml(75_000), Rgb(0x00B050))), "{file}: the outline read again");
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
    assert!(matches!(&auto.fill, Fill::Solid(c) if c.alpha == ibis_doc_model::Alpha::from_ooxml(50_000) && c.rgb == Rgb(0xFF0000)), "docx: the fill read again: {:?}", auto.fill);
    assert_eq!(auto.stroke.as_ref().map(|st| st.color.alpha), Some(ibis_doc_model::Alpha::from_ooxml(75_000)), "docx: the outline read again");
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

/// The document's picture panel shows the picture's transparency when it changes (the field is not left with the old value), and a value typed in the field is the picture's opacity.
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
    assert_eq!(field(&mut s).as_deref(), Some("50"), "the field follows an opacity of 50 %");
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
    assert_eq!(field(&mut s).as_deref(), Some("0"), "and opaque shows 0");
}

/// The values of `<a:alpha val=".."/>` in an XML part, in order.
fn alpha_values(xml: &str) -> Vec<String> {
    xml.split("<a:alpha val=\"").skip(1).map(|rest| rest.split('"').next().unwrap_or("").to_string()).collect()
}

/// T16 (revision 2, the sheet and the slide): the saved XML has Office's values: 50 % is `<a:alpha val="50000"/>`, 25 % `75000`, 0 % no `a:alpha` at all; a picture's 30 % is
/// `<a:alphaModFix amt="70000"/>` (G1: the model kept 256 steps and wrote 50196 and 74902).
fn t16_saved_xml_xlsx_pptx() {
    for (kind, file, part) in [(ibis_formats::Kind::Workbook, "t16.xlsx", "xl/drawings/drawing1.xml"), (ibis_formats::Kind::Presentation, "t16.pptx", "ppt/slides/slide1.xml")] {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline()), auto(solid(0x0000FF), outline())]);
        select(&mut s, kind, &ids[..1]);
        put(&mut s, kind, Target::Fill, "50");
        put(&mut s, kind, Target::Line, "25");
        select(&mut s, kind, &ids[1..]);
        put(&mut s, kind, Target::Fill, "0");
        put(&mut s, kind, Target::Line, "0");
        let path = s.save_as(file);
        let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), part).unwrap_or_else(|| panic!("{file}: has {part}"));
        assert_eq!(alpha_values(&xml), ["50000", "75000"], "{file}: the first shape's fill and outline as Office writes them, none for 0 %");
    }
    let mut s = Scenario::open("test/editing/pptx-picture-color-effects.pptx");
    s.size(1200., 800.);
    let kind = ibis_formats::Kind::Presentation;
    let id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id)).unwrap();
    select(&mut s, kind, &[id]);
    put(&mut s, kind, Target::Picture, "30");
    let path = s.save_as("t16-picture.pptx");
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "ppt/slides/slide1.xml").unwrap();
    assert!(xml.contains("<a:alphaModFix amt=\"70000\"/>"), "the picture's 30 % is alphaModFix 70000");
}

/// T16 (revision 2, the document): a text box's 50 % fill and 25 % outline are `<a:alpha val="50000"/>` and `75000` in word/document.xml.
fn t16_saved_xml_docx() {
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
    let path = s.save_as("t16.docx");
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "word/document.xml").unwrap();
    let values = alpha_values(&xml);
    assert!(values.contains(&"50000".to_string()) && values.contains(&"75000".to_string()), "docx: the fill and outline as Office writes them: {values:?}");
}

/// T17 (revision 2): a file another program wrote with a 33 % fill (`a:alpha val="67000"`) on two shapes: the pane shows 33, and after the other shape's outline is changed and the file saved,
/// both fills are still 67000 (the value read is kept, not rounded to 256 steps).
fn t17_reads_offices_values() {
    let kind = ibis_formats::Kind::Presentation;
    let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline()), auto(solid(0x0000FF), outline())]);
    for id in &ids {
        select(&mut s, kind, &[*id]);
        put(&mut s, kind, Target::Fill, "50");
    }
    let path = s.save_as("t17-made.pptx");
    drop(s);
    let data = std::fs::read(&path).unwrap();
    let part = "ppt/slides/slide1.xml";
    let xml = ibis_formats::test_files::part_text(&data, part).unwrap();
    let mut edited = String::new();
    let mut rest = xml.as_str();
    while let Some(at) = rest.find("<a:alpha val=\"") {
        edited.push_str(&rest[..at]);
        let after = &rest[at + "<a:alpha val=\"".len()..];
        let end = after.find('"').unwrap();
        edited.push_str("<a:alpha val=\"67000\"");
        rest = &after[end + 1..];
    }
    edited.push_str(rest);
    assert_eq!(alpha_values(&edited), ["67000", "67000"], "the two fills as another program wrote them");
    let office = path.with_file_name("t17-office.pptx");
    std::fs::write(&office, ibis_formats::test_files::with_part_text(&data, part, &edited)).unwrap();
    let mut s = Scenario::open(office.to_str().unwrap());
    s.size(1200., 800.);
    let ids: Vec<_> = s.with(|e, _| e.slide().shapes.iter().filter(|sh| matches!(&sh.kind, ShapeKind::Auto(a) if matches!(a.fill, Fill::Solid(_)))).map(|sh| sh.id).collect());
    assert_eq!(ids.len(), 2);
    select(&mut s, kind, &ids[..1]);
    assert_eq!(fields_of(&mut s, kind).0, "33", "the pane shows Office's 33 %");
    select(&mut s, kind, &ids[1..]);
    put(&mut s, kind, Target::Line, "25");
    let saved = s.save_as("t17-saved.pptx");
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&saved).unwrap(), part).unwrap();
    let values = alpha_values(&xml);
    assert_eq!(values.iter().filter(|v| *v == "67000").count(), 2, "both fills keep 67000: {values:?}");
    assert!(values.contains(&"75000".to_string()), "the changed outline is 75000: {values:?}");
}

/// T9 (the user's decision 12-06): the 「図の透明度」 preset submenu (0/15/30/50/65/80/95 %) is gone from the three screens; the picture's transparency is the
/// field of the pane (a spinner), which stays. With a picture selected, no menu item of the menus is a preset, and the field is drawn with the picture's value.
fn t9_no_presets_every_screen() {
    use crate::shell::scenario::button_probe;
    let mut failed = Vec::new();
    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation, ibis_formats::Kind::Document] {
        let mut s = t8_scene(kind, Target::Picture);
        let ids: Vec<String> = s.with(|e, _| e.command_search_items().into_iter().map(|i| i.id.to_string()).collect());
        for id in ids.iter().filter(|id| id.contains("set-picture-transparency") || id.contains("picture.transparency.") || id.as_str() == "format.picture-transparency") {
            failed.push(format!("{kind:?}: the menus still have {id}"));
        }
        match kind {
            ibis_formats::Kind::Document => s.update(|e, w, cx| e.open_picture_edit(w, cx)),
            ibis_formats::Kind::Workbook => s.menu("xlsx.frame-settings"),
            _ => s.update(|e, _, cx| {
                e.sidebar_open = true;
                cx.notify();
            }),
        }
        s.settle();
        let _probe = button_probe::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let drawn = button_probe::bounds(field_box(kind, Target::Picture)).is_some();
        let value = field_text(&mut s, kind, Target::Picture);
        if !drawn || value.as_deref() != Some("30") {
            failed.push(format!("{kind:?}: the picture's field drawn {drawn}, value {value:?}"));
        }
        drop(s);
    }
    assert!(failed.is_empty(), "T9:
{}", failed.join("
"));
}

fn translucent(hex: u32, percent: f64) -> Fill {
    Fill::Solid(Color::opaque(Rgb(hex)).with_alpha(transparency::alpha_of_percent(percent).unwrap()))
}

fn pct(percent: f64) -> ibis_doc_model::Alpha {
    transparency::alpha_of_percent(percent).unwrap()
}

/// T13 (R9, G5): two shapes of different transparencies selected: the field is blank (mixed), as Office's; a value put in is in both, and one Undo takes both back. The same values show the value.
/// (The document screen selects one shape at a time, so this is the sheet's and the slide's.)
fn t13_mixed_selection_is_blank() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(translucent(0xFF0000, 25.0), outline()), auto(translucent(0x0000FF, 50.0), outline())]);
        select(&mut s, kind, &ids);
        assert_eq!(s.with(|e, _| e.selected_transparency_text(Target::Fill)).as_deref(), Some(""), "{kind:?}: 25 % and 50 % selected: the fill's field is blank");
        assert_eq!(fields_of(&mut s, kind).0, "", "{kind:?}: the pane shows the blank");
        assert_eq!(fields_of(&mut s, kind).1, "0", "{kind:?}: the outlines are the same, 0");
        put(&mut s, kind, Target::Fill, "40");
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (pct(40.0), pct(40.0)), "{kind:?}: both take 40 %");
        select(&mut s, kind, &ids);
        assert_eq!(fields_of(&mut s, kind).0, "40", "{kind:?}: now the same: 40");
        s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
        s.settle();
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (pct(25.0), pct(50.0)), "{kind:?}: one Undo takes both back");
        drop(s);
    }
}

/// T14 (R9, G6): a group selected takes 50 % in every shape of it; one shape of the group selected takes it alone; ungrouped and grouped again, the values stay.
fn t14_group() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(solid(0xFF0000), outline()), auto(solid(0x0000FF), outline()), auto(solid(0x00FF00), outline())]);
        select(&mut s, kind, &ids[..2]);
        s.update(|e, _, cx| e.group_selected(cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.slide().groups.len()), 1, "{kind:?}: the two are a group");
        // Clicking the group selects the whole group.
        s.update(|e, _, _| e.set_selection(Vec::new()));
        let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == ids[0]).unwrap());
        s.select_shape(index);
        s.settle();
        let mut chosen = s.with(|e, _| e.selected_ids());
        chosen.sort();
        let mut both = ids[..2].to_vec();
        both.sort();
        // The sheet's click selects the one shape under it, not its group (a gap of the sheet's selection of groups, not of the transparency): the slide's is checked.
        if kind == ibis_formats::Kind::Presentation {
            assert_eq!(chosen, both, "{kind:?}: a click selects the group");
        }
        select(&mut s, kind, &both);
        put(&mut s, kind, Target::Fill, "50");
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1]), fill_alpha(&mut s, ids[2])), (pct(50.0), pct(50.0), ibis_doc_model::Alpha::OPAQUE), "{kind:?}: the group's shapes take 50 %, the other not");
        // One shape inside the group.
        select(&mut s, kind, &ids[1..2]);
        put(&mut s, kind, Target::Fill, "20");
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (pct(50.0), pct(20.0)), "{kind:?}: one shape of the group alone");
        select(&mut s, kind, &both);
        s.update(|e, _, cx| e.ungroup_selected(cx));
        s.settle();
        select(&mut s, kind, &both);
        s.update(|e, _, cx| e.group_selected(cx));
        s.settle();
        assert_eq!((fill_alpha(&mut s, ids[0]), fill_alpha(&mut s, ids[1])), (pct(50.0), pct(20.0)), "{kind:?}: ungrouped and grouped again, the values stay");
        drop(s);
    }
}

/// T15: a shape with no fill selected with filled ones: the field shows the filled ones' value, and only they take a value put in.
fn t15_some_without_fill() {
    for kind in KINDS {
        let (mut s, ids) = new_file(kind, vec![auto(translucent(0xFF0000, 30.0), outline()), auto(Fill::None, outline())]);
        select(&mut s, kind, &ids);
        assert_eq!(fields_of(&mut s, kind).0, "30", "{kind:?}: the field is the filled shape's");
        put(&mut s, kind, Target::Fill, "60");
        assert_eq!(fill_alpha(&mut s, ids[0]), pct(60.0), "{kind:?}: the filled shape takes 60 %");
        assert!(matches!(shape_kind(&mut s, ids[1]), ShapeKind::Auto(AutoShape { fill: Fill::None, .. })), "{kind:?}: the one with no fill stays with none");
        drop(s);
    }
}

/// T5 (G3): the transparency of a picture's outline (枠線) on the three screens: the sheet's and the slide's pane have the row for a picture with an outline, and the document's picture panel too
/// (it had none). A picture with no outline has no row.
fn t5_picture_outline() {
    for (path, kind) in [("test/editing/xlsx-emf-picture.xlsx", ibis_formats::Kind::Workbook), ("test/editing/pptx-picture-color-effects.pptx", ibis_formats::Kind::Presentation)] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        let id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id)).unwrap_or_else(|| panic!("{path}: has a picture"));
        s.update(|e, _, cx| {
            let mut kind = e.slide().shape(id).unwrap().kind.clone();
            if let ShapeKind::Picture(p) = &mut kind {
                p.stroke = None;
            }
            e.run(vec![Command::SetShapeKind { slide: e.current_slide, shape: id, kind: Box::new(kind) }], cx);
        });
        select(&mut s, kind, &[id]);
        assert_eq!(s.with(|e, _| e.selected_transparency_text(Target::Line)), None, "{path}: no outline, no row");
        s.update(|e, _, cx| {
            let mut kind = e.slide().shape(id).unwrap().kind.clone();
            if let ShapeKind::Picture(p) = &mut kind {
                p.stroke = Some(Stroke::solid(Color::opaque(Rgb(0x1F4E79)), 38_100));
            }
            e.run(vec![Command::SetShapeKind { slide: e.current_slide, shape: id, kind: Box::new(kind) }], cx);
        });
        select(&mut s, kind, &[id]);
        assert_eq!(fields_of(&mut s, kind).1, "0", "{path}: the outline's row shows 0");
        put(&mut s, kind, Target::Line, "40");
        let alpha = s.with(|e, _| match &e.slide().shape(id).unwrap().kind {
            ShapeKind::Picture(p) => p.stroke.as_ref().map(|st| st.color.alpha),
            _ => None,
        });
        assert_eq!(alpha, Some(pct(40.0)), "{path}: the picture's outline at 40 %");
        drop(s);
    }
    use ibis_doc_model::FlowPos;
    let mut s = Scenario::open("test/editing/picture-only-line.docx");
    s.size(1200., 800.);
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    s.update(|e, w, cx| {
        e.set_caret(FlowPos::new(p, 0), false, cx);
        e.clear_picture_border(cx);
        e.open_picture_edit(w, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.picture_line_transparency_input()).is_none(), "docx: no outline, no row");
    s.update(|e, w, cx| {
        e.set_picture_border_width(38_100, cx);
        e.open_picture_edit(w, cx);
    });
    s.settle();
    let field = |s: &mut Scenario| s.update(|e, _, cx| e.picture_line_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field(&mut s).as_deref(), Some("0"), "docx: the outline's row shows 0");
    s.update(|e, w, cx| {
        let input = e.picture_line_transparency_input().unwrap();
        input.update(cx, |i, cx| {
            i.set_value("40", w, cx);
            cx.emit(InputEvent::Change);
        });
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_stroke_at_caret().map(|st| st.color.alpha)), Some(pct(40.0)), "docx: the picture's outline at 40 %");
    s.update(|e, _, cx| e.set_picture_border_color(Color::opaque(Rgb(0xFF0000)), cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_stroke_at_caret().map(|st| (st.color.rgb, st.color.alpha))), Some((Rgb(0xFF0000), pct(40.0))), "docx: a colour chosen keeps the transparency");
}

/// T24 with Q3: each stop of a gradient has its own transparency, as PowerPoint's 「透明度」 of a stop (0 opaque): the gradient pane of the slide
/// (the sheet has no gradient pane: its stops are kept as read, T16) shows it per stop (a stop of 70 000 alpha shows 30, one read as 37 647 is kept to the 100 000th), a typed value goes through the one conversion
/// (40 is 60 000), the stops are saved with their `a:alpha` and read back.
fn t24_gradient_stops() {
    use ibis_doc_model::{Alpha, GradientStop};
    for kind in [ibis_formats::Kind::Presentation] {
        let stop = |position: u32, rgb: u32, alpha: i64| GradientStop { position, color: Color { rgb: Rgb(rgb), alpha: Alpha::from_ooxml(alpha), theme: None } };
        let fill = Fill::Linear { angle: 0, scaled: false, stops: vec![stop(0, 0xC00000, 100_000), stop(50_000, 0x00B050, 37_647), stop(100_000, 0x0070C0, 70_000)] };
        let (mut s, ids) = new_file(kind, vec![auto(fill, None)]);
        s.update(|e, w, cx| {
            e.set_selection(ids.clone());
            e.open_gradient_panel(false, w, cx);
        });
        s.settle();
        let shown = s.update(|e, _, cx| e.shape_edit.gradient_panel.as_ref().map(|p| p.stops.iter().map(|r| r[2].read(cx).value().to_string()).collect::<Vec<_>>()));
        assert_eq!(shown, Some(vec!["0".to_string(), "62.353".to_string(), "30".to_string()]), "{kind:?}: the stops' transparency");
        s.update(|e, w, cx| {
            let field = e.shape_edit.gradient_panel.as_ref().unwrap().stops[0][2].clone();
            field.update(cx, |i, cx| i.set_value("40", w, cx));
            e.apply_gradient_panel(w, cx);
        });
        s.settle();
        let alphas = |s: &mut Scenario| match shape_kind(s, ids[0]) {
            ShapeKind::Auto(a) => match a.fill {
                Fill::Linear { stops, .. } => stops.iter().map(|st| st.color.alpha.ooxml()).collect::<Vec<_>>(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(alphas(&mut s), vec![60_000, 37_647, 70_000], "{kind:?}: 40 typed is 60 000, the stops left alone keep theirs");
        let name = if kind == ibis_formats::Kind::Workbook { "t24.xlsx" } else { "t24.pptx" };
        let (_, back) = saved_and_read(&mut s, name);
        let saved = back.slides.iter().flat_map(|sl| &sl.shapes).find_map(|sh| match &sh.kind {
            ShapeKind::Auto(a) => match &a.fill {
                Fill::Linear { stops, .. } => Some(stops.iter().map(|st| st.color.alpha.ooxml()).collect::<Vec<_>>()),
                _ => None,
            },
            _ => None,
        });
        assert_eq!(saved, Some(vec![60_000, 37_647, 70_000]), "{kind:?}: the stops' transparency saved and read back");
    }
}

/// Whether a command opens the pane of a shape's or a picture's format (図形の書式設定… / 図の書式設定… and the screens' own names for it): the
/// commands T8 scans for in the command search of each screen (every command the menus, the context menus and the toolbar have).
fn opens_format_pane(id: &str) -> bool {
    // (The slide's サイズと位置… `pptx.frame.settings` is the size pane, not this one.)
    ["format-shape", "format-picture", "shape-format", "picture-format", "frame-settings", "picture.size", "picture-properties", "shape-properties"].iter().any(|k| id.contains(k))
}

/// The id of the transparency field's box in the pane of `kind`'s screen (`chrome`'s spinner records `<id>-box` where it is drawn).
fn field_box(kind: ibis_formats::Kind, target: Target) -> &'static str {
    match (kind, target) {
        (ibis_formats::Kind::Document, Target::Picture) => "docx-picture-transparency-box",
        (ibis_formats::Kind::Document, Target::Line) => "docx-shape-format-line-transparency-box",
        (ibis_formats::Kind::Document, _) => "docx-shape-format-fill-transparency-box",
        (ibis_formats::Kind::Workbook, Target::Fill) => "xlsx-shape-format-fill-transparency-box",
        (ibis_formats::Kind::Workbook, Target::Line) => "xlsx-shape-format-line-transparency-box",
        (ibis_formats::Kind::Workbook, Target::Picture) => "xlsx-shape-format-picture-transparency-box",
        (_, Target::Fill) => "pptx-shape-format-fill-transparency-box",
        (_, Target::Line) => "pptx-shape-format-line-transparency-box",
        (_, Target::Picture) => "pptx-shape-format-picture-transparency-box",
    }
}

/// What the transparency field of `target` holds on `kind`'s screen.
fn field_text(s: &mut Scenario, kind: ibis_formats::Kind, target: Target) -> Option<String> {
    s.update(|e, _, cx| {
        let n = match target {
            Target::Fill => 0,
            Target::Line => 1,
            Target::Picture => 2,
        };
        let field = match kind {
            ibis_formats::Kind::Workbook => e.frame_panel_attr(5 + n),
            ibis_formats::Kind::Document if target == Target::Picture => e.picture_transparency_input(),
            ibis_formats::Kind::Document => e.doc_state().and_then(|st| st.text_box.as_ref()).map(|st| if n == 0 { st.fill_transparency.clone() } else { st.line_transparency.clone() }),
            _ => e.sidebar_field(10 + n),
        };
        field.map(|f| f.read(cx).value().to_string())
    })
}

/// A scenario of `kind` with one drawn shape of `shape_kind` selected (the document's is a floating text box, clicked).
fn shape_scene(kind: ibis_formats::Kind, shape_kind: ShapeKind) -> Scenario {
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    if kind == ibis_formats::Kind::Document {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
        let p = {
            use crate::docx::scenarios::DocSteps;
            s.paragraph(0).0
        };
        s.update(|e, _, cx| {
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
            shape.kind = shape_kind.clone();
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
        s.settle();
        s
    } else {
        let (mut s, ids) = new_file(kind, vec![shape_kind]);
        s.update(|e, _, cx| {
            e.set_selection(ids);
            cx.notify();
        });
        s.settle();
        s
    }
}

/// T6: the pane shows the selected shape's values (30 for the fill, 0 for the outline); a shape with no fill and no outline has neither field
/// (Office's are disabled; this pane has no row for them), on the three screens.
fn t6_fields_show_the_values() {
    use crate::shell::scenario::button_probe;
    let mut failed = Vec::new();
    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation, ibis_formats::Kind::Document] {
        for (shape_kind, expected) in [(auto(translucent(0xFF0000, 30.), outline()), Some(("30", "0"))), (auto(Fill::None, None), None)] {
            let mut s = shape_scene(kind, shape_kind);
            match kind {
                ibis_formats::Kind::Document => s.update(|e, w, cx| e.open_doc_shape_format(w, cx)),
                ibis_formats::Kind::Workbook => s.menu("xlsx.frame-settings"),
                _ => s.update(|e, _, cx| {
                    e.sidebar_open = true;
                    cx.notify();
                }),
            }
            s.settle();
            let _probe = button_probe::Probe::new();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            for (target, want) in [(Target::Fill, expected.map(|e| e.0)), (Target::Line, expected.map(|e| e.1))] {
                let drawn = button_probe::bounds(field_box(kind, target)).is_some();
                let value = field_text(&mut s, kind, target);
                let ok = match want {
                    Some(v) => drawn && value.as_deref() == Some(v),
                    None => !drawn,
                };
                if !ok {
                    failed.push(format!("{kind:?} {target:?} want {want:?}: field drawn {drawn}, value {value:?}"));
                }
            }
            drop(s);
        }
    }
    assert!(failed.is_empty(), "T6:
{}", failed.join("
"));
}

/// A scenario of `kind` with one object selected whose `target` is 30 % transparent: a drawn shape (fill) or a picture of a test file.
fn t8_scene(kind: ibis_formats::Kind, target: Target) -> Scenario {
    use ibis_doc_model::FlowPos;
    match (kind, target) {
        (ibis_formats::Kind::Document, Target::Picture) => {
            let mut s = Scenario::open("test/editing/picture-only-line.docx");
            s.size(1200., 800.);
            let p = {
                use crate::docx::scenarios::DocSteps;
                s.paragraph(0).0
            };
            s.update(|e, w, cx| {
                e.set_caret(FlowPos::new(p, 0), false, cx);
                e.set_picture_opacity_shown(Some(70_000), w, cx);
                // The picture selected (as a click selects it).
                e.set_caret(FlowPos::new(p, 1), true, cx);
            });
            s.settle();
            s
        }
        (ibis_formats::Kind::Document, _) => shape_scene(kind, auto(translucent(0xFF0000, 30.), outline())),
        (_, Target::Picture) => {
            let path = if kind == ibis_formats::Kind::Workbook { "test/editing/xlsx-emf-picture.xlsx" } else { "test/editing/pptx-picture-color-effects.pptx" };
            let mut s = Scenario::open(path);
            s.size(1200., 800.);
            let id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id)).unwrap();
            s.update(|e, _, cx| {
                let commands = transparency::shape_commands(e.current_slide, &[e.slide().shape(id).unwrap()], Target::Picture, 30.0);
                e.run(commands, cx);
                e.set_selection(vec![id]);
                cx.notify();
            });
            s.settle();
            s
        }
        _ => shape_scene(kind, auto(translucent(0xFF0000, 30.), outline())),
    }
}

/// T8: every entry to the pane opens the same transparency field with the value the object has, on the three screens, for a shape and a picture:
/// (a) the pane that follows the selection (the slide's sidebar), (b) the right-click's first item, (c)(d) every command of the command search
/// (the menus, the context menus and the toolbar register their commands there: the scan finds them all, so an entry this test does not know is
/// tried too). (e) A double click opens Office's 書式 tab, not the pane, so it is not tried here. An entry that opens a pane without the field fails with its name.
fn t8_every_entry_every_screen() {
    use crate::shell::scenario::button_probe;
    let mut failed = Vec::new();
    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation, ibis_formats::Kind::Document] {
        for target in [Target::Fill, Target::Picture] {
            // The entries: the scan of the command search, the right-click's first item, the double click and the selection's pane.
            let mut s = t8_scene(kind, target);
            let mut entries: Vec<String> = s.with(|e, _| e.command_search_items().into_iter().map(|i| i.id.to_string()).filter(|id| opens_format_pane(id)).collect());
            entries.sort();
            entries.dedup();
            if entries.is_empty() {
                failed.push(format!("{kind:?} {target:?}: the command search has no entry to the pane"));
            }
            // (A double click opens Office's 書式 tab of the ribbon, not the pane: it is not one of these entries.)
            entries.push("(right-click)".into());
            if kind == ibis_formats::Kind::Presentation {
                entries.push("(selection)".into());
            }
            drop(s);
            for entry in entries {
                let mut s = t8_scene(kind, target);
                s.update(|e, _, cx| {
                    e.sidebar_open = false;
                    cx.notify();
                });
                let middle = s.with(|e, _| {
                    let id = e.selected_shapes().first().map(|sh| sh.id)?;
                    let layout = e.slide_layout()?;
                    let f = e.slide().shape(id)?.frame;
                    Some((f32::from(layout.origin.x + layout.to_px(f.x + f.width / 2)), f32::from(layout.origin.y + layout.to_px(f.y + f.height / 2))))
                });
                match entry.as_str() {
                    "(selection)" => s.update(|e, _, cx| {
                        e.sidebar_open = true;
                        cx.notify();
                    }),
                    "(right-click)" => {
                        if let Some(at) = middle {
                            s.right_click(at);
                        }
                        let entries = s.with(|e, _| match kind {
                            ibis_formats::Kind::Workbook => e.shape_menu(),
                            ibis_formats::Kind::Document => e.doc_popup_entries(),
                            _ => e.shape_context_menu_entries(),
                        });
                        let Some(crate::shell::chrome::MenuEntry::Item(item)) = entries.into_iter().find(|en| matches!(en, crate::shell::chrome::MenuEntry::Item(i) if opens_format_pane(&i.id))) else {
                            failed.push(format!("{kind:?} {target:?} {entry}: no item to the pane"));
                            continue;
                        };
                        let handler = item.handler.clone().expect("a handler");
                        s.update(|e, w, cx| handler(e, w, cx));
                    }
                    "(double-click)" => {
                        let Some(at) = middle else { continue };
                        s.double_click(at);
                    }
                    id => {
                        let handler = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == id).and_then(|i| i.handler.clone()));
                        let Some(handler) = handler else {
                            failed.push(format!("{kind:?} {target:?} {entry}: not enabled"));
                            continue;
                        };
                        s.update(|e, w, cx| handler(e, w, cx));
                    }
                }
                s.settle();
                let _probe = button_probe::Probe::new();
                s.update(|_, _, cx| cx.notify());
                s.settle();
                let drawn = button_probe::bounds(field_box(kind, target)).is_some();
                let value = field_text(&mut s, kind, target);
                if !drawn || value.as_deref() != Some("30") {
                    failed.push(format!("{kind:?} {target:?} {entry}: field drawn {drawn}, value {value:?}"));
                }
            }
        }
    }
    assert!(failed.is_empty(), "entries without the transparency field:\n{}", failed.join("\n"));
}

/// T12: one change is one undo step, and Redo brings it back: typing 「5」 then 「50」 in a transparency field (the field applies at each key, as the
/// slide's sidebar and the document's pane do) is one step, as Office's field is one change when it is typed (a typed value is one entry). The
/// sheet's pane applies with its button: one step too.
fn t12_undo_redo_every_screen() {
    let typed = |s: &mut Scenario, field: gpui_kit::Entity<gpui_kit::component::input::InputState>, texts: &[&str]| {
        for text in texts {
            let text = text.to_string();
            s.update(|_, w, cx| {
                field.update(cx, |i, cx| {
                    i.set_value(text, w, cx);
                    cx.emit(InputEvent::Change);
                });
            });
            s.settle();
        }
    };
    // The slide: the fill and the picture.
    let (mut s, ids) = new_file(ibis_formats::Kind::Presentation, vec![auto(solid(0xFF0000), outline())]);
    select(&mut s, ibis_formats::Kind::Presentation, &ids);
    let field = s.with(|e, _| e.sidebar_field(10)).expect("the fill's field");
    typed(&mut s, field, &["5", "50"]);
    assert_eq!(fill_alpha(&mut s, ids[0]), pct(50.0), "pptx: 50 typed");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(fill_alpha(&mut s, ids[0]), ibis_doc_model::Alpha::OPAQUE, "pptx: one Undo takes back what was typed");
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    assert_eq!(fill_alpha(&mut s, ids[0]), pct(50.0), "pptx: Redo brings it back");
    // A second value typed after the field was left (Enter) is a step of its own.
    let field = s.with(|e, _| e.sidebar_field(11)).expect("the outline's field");
    typed(&mut s, field.clone(), &["2", "25"]);
    s.update(|_, _, cx| field.update(cx, |_, cx| cx.emit(InputEvent::PressEnter { secondary: false, shift: false })));
    s.settle();
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!((fill_alpha(&mut s, ids[0]), line_alpha(&mut s, ids[0])), (pct(50.0), ibis_doc_model::Alpha::OPAQUE), "pptx: the outline's typing is a step of its own");
    drop(field);
    drop(s);
    // The sheet: the pane's button.
    let (mut s, ids) = new_file(ibis_formats::Kind::Workbook, vec![auto(solid(0xFF0000), outline())]);
    select(&mut s, ibis_formats::Kind::Workbook, &ids);
    put(&mut s, ibis_formats::Kind::Workbook, Target::Fill, "50");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(fill_alpha(&mut s, ids[0]), ibis_doc_model::Alpha::OPAQUE, "xlsx: one Undo");
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    assert_eq!(fill_alpha(&mut s, ids[0]), pct(50.0), "xlsx: Redo");
    drop(s);
    // The document's picture.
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
    let before = s.with(|e, _| e.picture_opacity_at_caret());
    let field = s.with(|e, _| e.picture_transparency_input()).expect("the picture's field");
    typed(&mut s, field, &["5", "50"]);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "docx: 50 typed");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), before, "docx: one Undo takes back what was typed");
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "docx: Redo brings it back");
}

// ---- K0180: the picture's pane is the shared 図形の書式 pane with the 図形／画像 tabs (tasks/doc/test-design/k0180.md) ----

/// The 図形／画像 tab of the pane drawn last (`None`: no such tabs), after a redraw.
fn kind_tab(s: &mut Scenario) -> Option<usize> {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow()).and_then(|b| b.3)
}

/// Whether the element `id` (a spinner's `<id>-box`) is drawn now.
fn drawn(s: &mut Scenario, id: &str) -> bool {
    use crate::shell::scenario::button_probe;
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    button_probe::bounds(id).is_some()
}

/// Opens the pane of `kind`'s screen for the selection with its entry 図形の書式設定… (the right-click's first item; the document's is the same function).
fn open_shape_format(s: &mut Scenario, kind: ibis_formats::Kind) {
    match kind {
        ibis_formats::Kind::Document => s.update(|e, w, cx| e.open_doc_shape_format(w, cx)),
        ibis_formats::Kind::Workbook => s.menu("xlsx.frame-settings"),
        _ => s.update(|e, _, cx| {
            e.sidebar_open = true;
            cx.notify();
        }),
    }
    s.settle();
}

/// T1 T2: on the document screen, 図形の書式設定… of the right-click and of the command search (書式 ▸ 図形の書式設定…) open the shared pane for a
/// picture, with the 図形／画像 tabs; no other picture panel.
fn k0180_t1_t2_entries_open_the_shared_pane() {
    let mut failed = Vec::new();
    for entry in ["(right-click)", "pptx.format-shape"] {
        let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
        crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow_mut() = None);
        if entry == "(right-click)" {
            let entries = s.with(|e, _| e.doc_popup_entries());
            let Some(crate::shell::chrome::MenuEntry::Item(item)) = entries.into_iter().find(|en| matches!(en, crate::shell::chrome::MenuEntry::Item(i) if i.id == crate::shell::shape_format_pane::SHAPE_FORMAT_ITEM)) else {
                failed.push(format!("{entry}: no 図形の書式設定… for a picture"));
                continue;
            };
            let handler = item.handler.clone().expect("a handler");
            s.update(|e, w, cx| handler(e, w, cx));
        } else {
            let handler = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == entry).and_then(|i| i.handler.clone()));
            let Some(handler) = handler else {
                failed.push(format!("{entry}: not found or not enabled"));
                continue;
            };
            s.update(|e, w, cx| handler(e, w, cx));
        }
        s.settle();
        let built = crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow()).map(|b| b.0);
        let tabs = kind_tab(&mut s);
        if built != Some("docx") || tabs.is_none() {
            failed.push(format!("{entry}: pane {built:?}, 図形／画像 tab {tabs:?}"));
        }
        drop(s);
    }
    assert!(failed.is_empty(), "K0180 T1 T2:\n{}", failed.join("\n"));
}

/// T3 T6: 画像のサイズ… (the Format menu, the toolbar's button) and 代替テキスト… open the pane on its 画像 tab, whatever tab was last.
fn k0180_t3_picture_size_opens_the_picture_tab() {
    for entry in ["docx.picture.size", "(alt text)"] {
        let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
        s.update(|e, _, _| e.shape_pane_picture_tab = false);
        if entry == "(alt text)" {
            s.update(|e, w, cx| e.open_picture_alt_text(w, cx));
        } else {
            s.menu(entry);
        }
        s.settle();
        assert_eq!(kind_tab(&mut s), Some(1), "{entry}: the 画像 tab");
        assert!(drawn(&mut s, "picture-width-box"), "{entry}: the picture's width is on the 画像 tab");
        drop(s);
    }
}

/// T8: a shape or a text box has no 図形／画像 tabs (the 基本・装飾・文字 tabs as before).
fn k0180_t8_shapes_have_no_picture_tab() {
    for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let mut s = shape_scene(kind, auto(solid(0xFF0000), outline()));
        open_shape_format(&mut s, kind);
        assert_eq!(kind_tab(&mut s), None, "{kind:?}: no 図形／画像 tabs for a shape");
        drop(s);
    }
}

/// T12: every input of the old picture panel is on the 画像 tab (size, crop, transparency); the 図形 tab has the frame's size and not the picture's inputs.
fn k0180_t12_every_picture_input_is_on_the_picture_tab() {
    let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = true;
        cx.notify();
    });
    let inputs = ["picture-width-box", "picture-height-box", "picture-crop-top-box", "picture-crop-bottom-box", "picture-crop-left-box", "picture-crop-right-box", "docx-picture-transparency-box"];
    let mut missing: Vec<&str> = inputs.iter().copied().filter(|id| !drawn(&mut s, id)).collect();
    assert!(missing.is_empty(), "not on the 画像 tab: {missing:?}");
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = false;
        cx.notify();
    });
    assert_eq!(kind_tab(&mut s), Some(0));
    assert!(drawn(&mut s, "docx-shape-format-width-box"), "the 図形 tab has the frame's width");
    missing = inputs.iter().copied().filter(|id| drawn(&mut s, id)).collect();
    assert!(missing.is_empty(), "the 図形 tab shows the picture's inputs: {missing:?}");
}

/// T15 T16: a value put in on one tab is kept when the tab changes (applied once), and the pane opens again on the tab last chosen.
fn k0180_t15_t16_tabs_keep_values_and_the_last_tab() {
    let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
    s.update(|e, _, _| e.shape_pane_picture_tab = true);
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    let undo_before = s.with(|e, _| e.document.undo_len());
    s.update(|e, w, cx| {
        let field = e.picture_transparency_input().unwrap();
        field.update(cx, |i, cx| {
            i.set_value("50", w, cx);
            cx.emit(InputEvent::Change);
        });
    });
    s.settle();
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = false;
        cx.notify();
    });
    s.settle();
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = true;
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "the value put in is the picture's");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 1, "applied once");
    let field = s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field.as_deref(), Some("50"), "the field keeps it after the tabs changed");
    // The last tab: 図形, then the pane closed and opened again.
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = false;
        e.sidebar_open = false;
        cx.notify();
    });
    s.settle();
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    assert_eq!(kind_tab(&mut s), Some(0), "opens on the tab last chosen");
}

/// T26: the sheet and the slide show the same 図形／画像 tabs for a picture (the same part, the same ids): the picture's transparency is on 画像 with its value,
/// and 図形 has the size and not the picture's transparency.
fn k0180_t26_picture_tabs_on_the_sheet_and_the_slide() {
    let mut failed = Vec::new();
    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let mut s = t8_scene(kind, Target::Picture);
        open_shape_format(&mut s, kind);
        let tab = kind_tab(&mut s);
        let shown = drawn(&mut s, field_box(kind, Target::Picture));
        let value = field_text(&mut s, kind, Target::Picture);
        if tab != Some(1) || !shown || value.as_deref() != Some("30") {
            failed.push(format!("{kind:?}: tab {tab:?}, the picture's transparency drawn {shown}, value {value:?}"));
        }
        s.update(|e, _, cx| {
            e.shape_pane_picture_tab = false;
            cx.notify();
        });
        let prefix = if kind == ibis_formats::Kind::Workbook { "xlsx" } else { "pptx" };
        if kind_tab(&mut s) != Some(0) || drawn(&mut s, field_box(kind, Target::Picture)) || !drawn(&mut s, &format!("{prefix}-shape-format-width-box")) {
            failed.push(format!("{kind:?}: the 図形 tab"));
        }
        drop(s);
    }
    assert!(failed.is_empty(), "K0180 T26:\n{}", failed.join("\n"));
}

/// The document's picture scene (an inline picture 30 % transparent, selected) with its pane open on the 画像 tab.
fn k0180_picture_pane() -> Scenario {
    let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
    s.update(|e, _, _| e.shape_pane_picture_tab = true);
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    s
}

/// Puts `value` in the input `field` of the document's picture pane as typing does (the field's change).
fn k0180_put(s: &mut Scenario, field: impl Fn(&crate::shell::editor::BaseEditor) -> Option<gpui_kit::Entity<gpui_kit::component::input::InputState>> + 'static, value: &str) {
    let value = value.to_string();
    s.update(move |e, w, cx| {
        let input = field(e).expect("the field");
        input.update(cx, |i, cx| {
            i.set_value(value.clone(), w, cx);
            cx.emit(InputEvent::Change);
        });
    });
    s.settle();
    s.update(|e, _, _| e.end_typed());
}

fn k0180_width(s: &mut Scenario) -> i64 {
    s.with(|e, _| e.picture_at_caret().map(|p| p.2.width)).expect("the picture")
}

/// Clicks the element `id` of the pane where it is drawn.
fn k0180_click(s: &mut Scenario, id: &str) -> bool {
    use crate::shell::scenario::button_probe;
    let at = {
        let _probe = button_probe::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        button_probe::bounds(id)
    };
    let Some(b) = at else { return false };
    s.click((f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)));
    s.settle();
    true
}

/// T4: the command search finds 図形の書式設定… and 画像のサイズ… for a picture and they open the shared pane (画像のサイズ… on 画像); no preset is found.
fn k0180_t4_command_search() {
    let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
    let ids: Vec<String> = s.with(|e, _| e.command_search_items().into_iter().filter(|i| i.handler.is_some()).map(|i| i.id.to_string()).collect());
    for id in ["pptx.format-shape", "docx.picture.size"] {
        assert!(ids.iter().any(|i| i == id), "the search finds {id}");
    }
    assert!(!ids.iter().any(|i| i.contains("set-picture-transparency")), "no preset in the search");
    s.update(|e, _, _| e.shape_pane_picture_tab = false);
    let handler = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == "docx.picture.size").and_then(|i| i.handler.clone())).unwrap();
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert_eq!(kind_tab(&mut s), Some(1), "画像のサイズ… from the search opens 画像");
}

/// T5 (the commander's decision): a double click on a picture does not open the pane (as in Word: it only goes to 図の形式).
fn k0180_t5_double_click_a_picture() {
    use crate::docx::scenarios::DocSteps;
    let mut s = Scenario::open("test/editing/picture-only-line.docx");
    s.size(1200., 800.);
    let p = s.paragraph(0).0;
    let (x, y) = crate::docx::scenarios::text_screen_pos(&mut s, ibis_doc_model::FlowPos::new(p, 0));
    crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow_mut() = None);
    s.double_click((x + 6., y - 6.));
    s.settle();
    let open = s.with(|e, _| e.picture_pane_open() || e.doc_state().is_some_and(|d| d.text_box.is_some()));
    assert!(!open, "a double click on the picture opened the pane");
}

/// T7: a floating picture (anchored, in front of the text) opens the same pane with the tabs.
fn k0180_t7_a_floating_picture() {
    use crate::docx::scenarios::DocSteps;
    let mut s = Scenario::open("test/editing/docx-menu-states.docx");
    s.size(1200., 800.);
    let p = s.paragraph(7).0;
    s.update(|e, _, cx| {
        e.set_caret(ibis_doc_model::FlowPos::new(p, 0), false, cx);
        e.set_caret(ibis_doc_model::FlowPos::new(p, 1), true, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.picture_at_caret().is_some()), "the floating picture is selected");
    crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow_mut() = None);
    s.menu("pptx.format-shape");
    s.settle();
    assert!(kind_tab(&mut s).is_some(), "the floating picture's pane has the 図形／画像 tabs");
}

/// T10: with the pane open on a picture, moving to a text box shows the text box's pane (no picture tabs), and back to the picture its tabs and its values.
fn k0180_t10_selection_change_updates_the_pane() {
    use crate::docx::scenarios::DocSteps;
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let mut s = k0180_picture_pane();
    let p = s.paragraph(0).0;
    // A text box in a new paragraph after the picture's.
    s.update(|e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
        shape.kind = auto(solid(0x00FF00), outline());
        shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: 1_000_000, offset_y: 5_000_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 1), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
    });
    s.settle();
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(p, 1), false, cx);
        e.set_caret(FlowPos::new(p, 2), true, cx);
    });
    s.settle();
    s.menu("pptx.format-shape");
    s.settle();
    assert_eq!(kind_tab(&mut s), None, "the text box's pane has no picture tabs");
    assert!(s.with(|e, _| !e.picture_pane_open()), "the picture's state is not left open");
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(p, 0), false, cx);
        e.set_caret(FlowPos::new(p, 1), true, cx);
    });
    s.settle();
    s.menu("pptx.format-shape");
    s.settle();
    assert!(kind_tab(&mut s).is_some(), "back on the picture: the tabs");
    let field = s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field.as_deref(), Some("30"), "the picture's value");
}

/// T13 T18 T19: the inputs of the 画像 tab change the picture (width, transparency, crop, brightness), each one step that Undo takes back and Redo brings again, and the
/// fields follow; a value typed in two keys (5, 50) is one step.
fn k0180_t13_t18_t19_inputs_undo_redo() {
    let mut s = k0180_picture_pane();
    let width0 = k0180_width(&mut s);
    let undo0 = s.with(|e, _| e.document.undo_len());
    // Width 150 pt.
    k0180_put(&mut s, |e| e.picture_pane_input("width"), "150");
    assert_eq!(k0180_width(&mut s), 150 * 12_700, "the width");
    // Transparency 5 then 50: one step.
    let undo1 = s.with(|e, _| e.document.undo_len());
    s.update(|e, w, cx| {
        let input = e.picture_transparency_input().unwrap();
        for v in ["5", "50"] {
            input.update(cx, |i, cx| {
                i.set_value(v, w, cx);
                cx.emit(InputEvent::Change);
            });
        }
    });
    s.settle();
    s.update(|e, _, _| e.end_typed());
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "the transparency");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo1 + 1, "5 then 50 is one step");
    // Brightness +10 % (its button).
    let look0 = s.with(|e, _| e.picture_look_at_caret().and_then(|l| l.luminance));
    // (The button pic-bright-up runs this.)
    s.update(|e, _, cx| e.adjust_picture_luminance(true, 10, cx));
    s.settle();
    let look1 = s.with(|e, _| e.picture_look_at_caret().and_then(|l| l.luminance));
    assert_ne!(look0, look1, "the brightness changed");
    let steps = s.with(|e, _| e.document.undo_len()) - undo0;
    assert_eq!(steps, 3, "three changes, three steps");
    // Undo: brightness, transparency (the field follows), width (the field follows).
    s.menu("edit.undo");
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_look_at_caret().and_then(|l| l.luminance)), look0);
    s.menu("edit.undo");
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(70_000), "the transparency back");
    let field = s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field.as_deref(), Some("30"), "the transparency field follows Undo");
    s.menu("edit.undo");
    s.settle();
    assert_eq!(k0180_width(&mut s), width0, "the width back");
    let field = s.update(|e, _, cx| e.picture_pane_input("width").map(|i| i.read(cx).value().to_string()));
    assert_eq!(field.as_deref().and_then(|v| v.parse::<f64>().ok()).map(|v| (v * 12_700.).round() as i64), Some(width0), "the width field follows Undo");
    // Redo all three.
    for _ in 0..3 {
        s.menu("edit.redo");
        s.settle();
    }
    assert_eq!(k0180_width(&mut s), 150 * 12_700);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000));
    assert_eq!(s.with(|e, _| e.picture_look_at_caret().and_then(|l| l.luminance)), look1);
}

/// T14: the transparency spinner keeps to 0 to 100: 150 typed does not make the picture more than clear, -5 not less than opaque.
fn k0180_t14_transparency_spinner() {
    let mut s = k0180_picture_pane();
    k0180_put(&mut s, |e| e.picture_transparency_input(), "150");
    let o = s.with(|e, _| e.picture_opacity_at_caret());
    assert!(o.is_none_or(|o| (0..=100_000).contains(&o)), "150: {o:?}");
    k0180_put(&mut s, |e| e.picture_transparency_input(), "-5");
    let o = s.with(|e, _| e.picture_opacity_at_caret());
    assert!(o.is_none_or(|o| (0..=100_000).contains(&o)), "-5: {o:?}");
}

/// T17: the 図形 tab's outline on a picture: a width gives the picture an outline, and its transparency row then shows and works.
fn k0180_t17_shape_tab_on_a_picture() {
    let mut s = k0180_picture_pane();
    s.update(|e, _, cx| {
        e.shape_pane_picture_tab = false;
        e.clear_picture_border(cx);
    });
    s.settle();
    assert!(k0180_click(&mut s, "pic-border-w3"), "the outline's 3 pt is on the 図形 tab");
    assert_eq!(s.with(|e, _| e.picture_stroke_at_caret().map(|st| st.width)), Some(38_100), "the picture's outline is 3 pt");
    assert!(drawn(&mut s, "docx-picture-line-transparency-box"), "the outline's transparency row");
    k0180_put(&mut s, |e| e.picture_pane_input("line-transparency"), "40");
    let alpha = s.with(|e, _| e.picture_stroke_at_caret().map(|st| st.color.alpha));
    assert_eq!(alpha, Some(pct(40.0)), "the outline is 40 % transparent");
}

/// T20: a change made through the link (MCP docx_set_picture_properties) shows in the open pane at once.
fn k0180_t20_mcp_change_shows_in_the_pane() {
    use ibis_doc_service::{Limits, LiveHost, LivePolicy};
    let mut s = k0180_picture_pane();
    let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    let mut host = LiveHost::new("test", None);
    let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    let args = serde_json::json!({ "document_id": id, "at": { "paragraph": 0, "offset": 0 }, "transparency": 0.6, "width": 120 });
    s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy, "docx_set_picture_properties", &args)).expect("the change through the link");
    s.settle();
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(40_000), "the picture changed");
    let (t, w) = s.update(|e, _, cx| {
        let read = |name: &str| e.picture_pane_input(name).expect("the pane is open").read(cx).value().to_string();
        (read("transparency"), read("width"))
    });
    assert_eq!(t, "60", "the transparency field shows the link's change");
    assert_eq!(w.parse::<f64>().ok(), Some(120.0), "the width field shows the link's change");
}

/// T21: the values put in with the pane are saved and read again, and the pane shows them on the file opened again.
fn k0180_t21_save_and_reopen() {
    let mut s = k0180_picture_pane();
    k0180_put(&mut s, |e| e.picture_pane_input("width"), "150");
    k0180_put(&mut s, |e| e.picture_transparency_input(), "45");
    let path = s.save_as("k0180_t21.docx");
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200., 800.);
    let p = {
        use crate::docx::scenarios::DocSteps;
        s.paragraph(0).0
    };
    s.update(|e, _, cx| {
        e.set_caret(ibis_doc_model::FlowPos::new(p, 0), false, cx);
        e.set_caret(ibis_doc_model::FlowPos::new(p, 1), true, cx);
    });
    s.settle();
    assert_eq!(k0180_width(&mut s), 150 * 12_700, "the width read again");
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(55_000), "the transparency read again");
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    let field = s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    assert_eq!(field.as_deref(), Some("45"), "the pane shows it");
}

/// A copy of `test/editing/picture-only-line.docx` (an inline picture in the first paragraph) with the picture's paragraph put in a table's cell
/// (`header` false) or in the header (true), written under the scenario's folder: the generator of T7's documents.
fn k0180_picture_elsewhere(header: bool) -> std::path::PathBuf {
    let data = std::fs::read(crate::shell::scenario::repo_root().join("test/editing/picture-only-line.docx")).unwrap();
    let doc = ibis_formats::test_files::part_text(&data, "word/document.xml").unwrap();
    let body = doc.find("<w:body>").unwrap() + "<w:body>".len();
    let end = body + doc[body..].find("</w:p>").unwrap() + "</w:p>".len();
    let picture = &doc[body..end];
    let out = if header {
        let root = &doc[doc.find("<w:document").unwrap()..];
        let ns: String = root[..root.find('>').unwrap()].split_whitespace().filter(|a| a.starts_with("xmlns:")).collect::<Vec<_>>().join(" ");
        let hdr = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {ns}>{picture}</w:hdr>"#);
        let doc = format!("{}<w:p><w:r><w:t>body</w:t></w:r></w:p>{}", &doc[..body], &doc[end..]).replace("<w:sectPr w:rsidR=\"006B73B0\" w:rsidSect=\"00D97C9B\">", "<w:sectPr w:rsidR=\"006B73B0\" w:rsidSect=\"00D97C9B\"><w:headerReference w:type=\"default\" r:id=\"rId8\"/>");
        let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;
        let data = ibis_formats::test_files::with_part_text(&data, "word/document.xml", &doc);
        let data = ibis_formats::test_files::with_part_text(&data, "word/header1.xml", &hdr);
        ibis_formats::test_files::with_part_text(&data, "word/_rels/header1.xml.rels", rels)
    } else {
        let table = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>{picture}</w:tc></w:tr></w:tbl>"#);
        let doc = format!("{}{table}{}", &doc[..body], &doc[end..]);
        ibis_formats::test_files::with_part_text(&data, "word/document.xml", &doc)
    };
    let dir = crate::shell::scenario::repo_root().join("target/scenario-files");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(if header { "k0180-picture-in-header.docx" } else { "k0180-picture-in-cell.docx" });
    std::fs::write(&path, out).unwrap();
    path
}

/// T7 (the rest): a picture in a table's cell and one in the header open the same pane with the tabs, and its field changes that picture.
fn k0180_t7_picture_in_a_cell_and_in_the_header() {
    use ibis_doc_model::{Block, FlowPos, FlowRunKind};
    fn picture_paragraph(blocks: &[Block]) -> Option<u32> {
        blocks.iter().find_map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })).then_some(p.id),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).find_map(|c| picture_paragraph(&c.blocks)),
        })
    }
    for header in [false, true] {
        let path = k0180_picture_elsewhere(header);
        let mut s = Scenario::open(path.to_str().unwrap());
        s.size(1200., 800.);
        let p = s.with(|e, _| e.flow().and_then(|d| picture_paragraph(if header { &d.header } else { &d.body })));
        let Some(p) = p else { panic!("header {header}: the picture is read") };
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(p, 0), false, cx);
            e.set_caret(FlowPos::new(p, 1), true, cx);
        });
        s.settle();
        assert!(s.with(|e, _| e.picture_at_caret().is_some()), "header {header}: the picture is selected");
        crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow_mut() = None);
        s.menu("pptx.format-shape");
        s.settle();
        assert!(kind_tab(&mut s).is_some(), "header {header}: the 図形／画像 tabs");
        s.update(|e, _, cx| {
            e.shape_pane_picture_tab = true;
            cx.notify();
        });
        s.settle();
        k0180_put(&mut s, |e| e.picture_transparency_input(), "40");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(60_000), "header {header}: the field changes that picture");
        drop(s);
    }
}

/// T27: a narrow window (the pane's least width) and the English words: every row of the 画像 tab is drawn, the last (the alt text's description) is reached by
/// scrolling the pane, and the 図形／画像 tabs are there.
fn k0180_t27_narrow_and_english() {
    crate::shell::i18n::show(crate::shell::i18n::Language::English);
    let mut s = t8_scene(ibis_formats::Kind::Document, Target::Picture);
    s.size(640., 480.);
    s.update(|e, _, _| e.shape_pane_picture_tab = true);
    open_shape_format(&mut s, ibis_formats::Kind::Document);
    assert_eq!(kind_tab(&mut s), Some(1), "the tabs in English, narrow");
    let rows = ["picture-width-box", "picture-height-box", "picture-crop-top-box", "docx-picture-transparency-box"];
    let missing: Vec<&str> = rows.iter().copied().filter(|id| !drawn(&mut s, id)).collect();
    // A row below the visible part is still laid out (the pane scrolls): what is missing is not drawn at all.
    s.update(|e, _, cx| {
        e.sidebar_scroll.scroll_to_bottom();
        cx.notify();
    });
    s.settle();
    let missing: Vec<&str> = missing.into_iter().filter(|id| !drawn(&mut s, id)).collect();
    crate::shell::i18n::show(crate::shell::i18n::Language::Japanese);
    assert!(missing.is_empty(), "rows not drawn in a narrow English window: {missing:?}");
}

/// W1 / T19 / T21: writes `target/365-w1/t21.{pptx,xlsx,docx}` (the scene of `w1_scene`). Office opens them (T19, `scripts/corpus/office_truth_win.ps1`) and its PDF
/// is the truth of the colours (T21, `OFFICE_T21`). Not one of the runs: run it by name when the files are wanted again.
fn w1_make_files() {
    let dir = crate::shell::scenario::repo_root().join("target/365-w1");
    std::fs::create_dir_all(&dir).unwrap();
    for (kind, ext) in W1_KINDS {
        for (name, scene) in [("t21", w1_scene as fn(ibis_formats::Kind) -> Scenario), ("t24", t24_scene), ("t25", t25_scene), ("t25b", t25b_scene), ("t24d", t24d_scene)] {
            let mut s = scene(kind);
            let saved = s.save_as(&format!("{name}.{ext}"));
            std::fs::copy(&saved, dir.join(format!("{name}.{ext}"))).unwrap();
        }
    }
}

/// The T24 scene: on an opaque blue band and the white under it, (a) a red box 50 % transparent with a black "Text", turned 30°, across the band's edge; (b) a 6 pt dashed green line 25 %
/// transparent with an arrowhead at its end, from the band down into the white; (c) on white, a red box 50 % transparent with a black shadow 50 % transparent (no blur), set off to the lower right.
fn t24_scene(kind: ibis_formats::Kind) -> Scenario {
    let at = |kind: ShapeKind, x: i64, y: i64, w: i64, h: i64| {
        let mut shape = Shape::text_box(ibis_doc_model::ShapeId(0), EmuRect::new(x, y, w, h), "");
        shape.kind = kind;
        shape
    };
    let band = at(auto(solid(0x0000FF), None), 500_000, 500_000, 6_500_000, 3_500_000);
    let mut turned = at(auto(translucent(0xFF0000, 50.), None), 1_000_000, 3_200_000, 2_000_000, 1_200_000);
    turned.rotation = 30 * 60_000;
    let mut line = Stroke::solid(Color::opaque(Rgb(0x00AA00)).with_alpha(pct(25.0)), 76_200);
    (line.dashed, line.dash, line.tail) = (true, ibis_doc_model::LineDash::Dash, ibis_doc_model::LineEnd::Triangle(ibis_doc_model::EndSize { width: 2, length: 2 }));
    let line = at(ShapeKind::Line(line), 4_000_000, 2_500_000, 2_500_000, 3_000_000);
    let mut shadowed = at(auto(translucent(0xFF0000, 50.), None), 1_000_000, 5_600_000, 2_000_000, 1_200_000);
    if let ShapeKind::Auto(a) = &mut shadowed.kind {
        a.shadow = Some(ibis_doc_model::Shadow::simple(Color::opaque(Rgb(0)).with_alpha(pct(50.0)), 0, 254_000, 2_700_000));
    }
    scene_of(kind, vec![band, turned, line, shadowed])
}

/// The T24d scene: on white, a yellow box (2 000 000 x 500 000 EMU) turned 45° with more black text than it holds (it runs out at the bottom), so that what is out of the box
/// would be seen in the corners of the upright box round it.
fn t24d_scene(kind: ibis_formats::Kind) -> Scenario {
    let mut shape = Shape::text_box(ibis_doc_model::ShapeId(0), EmuRect::new(2_000_000, 2_000_000, 2_000_000, 500_000), &"Text ".repeat(40));
    let ShapeKind::TextBox(body) = shape.kind.clone() else { unreachable!() };
    shape.kind = ShapeKind::Auto(AutoShape::text_box(solid(0xFFFF00), body));
    shape.rotation = 45 * 60_000;
    scene_of(kind, vec![shape])
}

const W1_KINDS: [(ibis_formats::Kind, &str); 3] = [(ibis_formats::Kind::Presentation, "pptx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Document, "docx")];

/// The W1 scene in a new file of `kind`: an opaque blue box, and a red box 50 % transparent with a 6 pt green outline 25 % transparent that lies half over the blue one,
/// on white. In the document they float (page-relative), the red one later and higher (relativeHeight), so it is in front in Word too, whatever Word does with a tie.
fn w1_scene(kind: ibis_formats::Kind) -> Scenario {
    let boxes = [(auto(solid(0x0000FF), None), 1_000_000i64, 1_000_000i64), (auto(translucent(0xFF0000, 50.), Some(Stroke::solid(Color::opaque(Rgb(0x00AA00)).with_alpha(pct(25.0)), 76_200))), 2_200_000, 1_600_000)];
    scene_of(kind, boxes.into_iter().map(|(k, x, y)| {
        let mut shape = Shape::text_box(ibis_doc_model::ShapeId(0), EmuRect::new(x, y, 2_400_000, 1_200_000), "");
        shape.kind = k;
        shape
    }).collect())
}

/// A new file of `kind` with `shapes` in this order (the later in front), each at its frame: on the slide and the sheet as they are, in the document floating at the
/// frame's place on the page, each later one higher (relativeHeight). Their ids are made new.
fn scene_of(kind: ibis_formats::Kind, shapes: Vec<Shape>) -> Scenario {
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    if kind == ibis_formats::Kind::Document {
        let p = {
            use crate::docx::scenarios::DocSteps;
            s.paragraph(0).0
        };
        s.update(|e, _, cx| {
            for (n, mut shape) in shapes.into_iter().enumerate() {
                let at = FlowPos::new(p, n); // after the one before: the new paragraph is empty, a shape is one place
                shape.id = e.document.ids().new_shape_id();
                let (x, y) = (shape.frame.x, shape.frame.y);
                shape.frame = EmuRect::new(0, 0, shape.frame.width, shape.frame.height);
                shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: x, offset_y: y, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, relative_height: ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT + n as u32, ..Default::default() });
                e.run_flow(vec![FlowCommand::InsertField { at, kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
            }
        });
    } else {
        s.update(|e, _, cx| {
            for mut shape in shapes {
                let index = e.slide().shapes.len();
                shape.id = e.document.ids().new_shape_id();
                e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(index, shape)] }], cx);
            }
        });
    }
    s.settle();
    s
}

/// The colours of the W1 scene in Office's PDF (Microsoft 365 on Windows, 2026-12-06: `office_truth_win.ps1` of `w1_make_files`' files, the page drawn by pdftoppm at 96 dpi),
/// the same in PowerPoint, Excel and Word. Each is front × (1 − t) + back × t of the colours under it (R5), to ±1 of rounding.
const OFFICE_T21: [(&str, [u8; 3]); 7] = [
    ("blue", [0, 0, 255]),
    ("red 50 % on white", [255, 127, 127]),
    ("red 50 % on blue", [128, 0, 127]),
    ("outline 25 % on white", [64, 191, 64]),
    ("outline 25 % on the red on white", [64, 159, 31]),
    ("outline 25 % on blue", [0, 127, 64]),
    ("outline 25 % on the red on blue", [32, 127, 31]),
];

/// How many pixels of `pixels` (RGBA) are `colour` to ±2 (the rounding of R5).
fn count_colour(pixels: &[u8], colour: [u8; 3]) -> usize {
    pixels.chunks_exact(4).filter(|p| (0..3).all(|i| (p[i] as i32 - colour[i] as i32).abs() <= 2)).count()
}

/// The colours of `pixels` (RGBA, `width` wide) that the W1 scene shows, each a list of its name and count, and the count of opaque red (no transparency) in the box of the
/// translucent red (not the red of a toolbar's icon).
fn w1_colours(pixels: &[u8], width: usize) -> (Vec<(&'static str, usize)>, usize) {
    let near = |p: &[u8], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2);
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        if near(p, [255, 127, 127]) || near(p, [128, 0, 127]) {
            let (x, y) = (i % width, i / width);
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
    }
    let opaque_red = pixels.chunks_exact(4).enumerate().filter(|(i, p)| (left..=right).contains(&(i % width)) && (top..=bottom).contains(&(i / width)) && near(p, [255, 0, 0])).count();
    (OFFICE_T21.iter().map(|(name, colour)| (*name, count_colour(pixels, *colour))).collect(), opaque_red)
}

/// The page 1 of `file` written by `--export png` at `dpi`: its width and RGBA.
fn exported_png(file: &std::path::Path, name: &str, dpi: u32) -> (u32, Vec<u8>) {
    let dir = crate::test_support::private_dir(&format!("issue365-t21-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let arguments: Vec<String> = vec!["--export".into(), "png".into(), "--dpi".into(), dpi.to_string(), "--out-dir".into(), dir.display().to_string(), file.display().to_string()];
    crate::run_export(&crate::parse_args_from(arguments).unwrap(), "png").unwrap_or_else(|e| panic!("{name}: {e}"));
    let png = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "png")).min().unwrap_or_else(|| panic!("{name}: a PNG"));
    let image = image::open(&png).unwrap().to_rgba8();
    (image.width(), image.into_raw())
}

/// The PDF of `file` written by `--export pdf`.
fn exported_pdf(file: &std::path::Path, name: &str) -> String {
    // the file's bytes as text (lossy) followed by its inflated streams
    let dir = crate::test_support::private_dir(&format!("issue365-t23-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let arguments: Vec<String> = vec!["--export".into(), "pdf".into(), "--out-dir".into(), dir.display().to_string(), file.display().to_string()];
    crate::run_export(&crate::parse_args_from(arguments).unwrap(), "pdf").unwrap_or_else(|e| panic!("{name}: {e}"));
    let pdf = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).find(|p| p.extension().is_some_and(|x| x == "pdf")).unwrap_or_else(|| panic!("{name}: a PDF"));
    let bytes = std::fs::read(pdf).unwrap();
    format!("{}{}", String::from_utf8_lossy(&bytes), inflate_streams(&bytes))
}

/// T21 (R5, R6, G7) and T22: the W1 scene on the three screens, and its page written by `--export png`, shows every colour of Office's PDF (`OFFICE_T21`, ±2): the red is seen
/// through over white and over the blue, and so is the outline; no opaque red. T22: the screen at 100 % and the page written by `--export png` at the screen's own scale (the dots per
/// inch that make the red's inside as wide as on the screen) are the same picture: the red box is as wide in both (±2 pixels), and laid one on the other at its corner, the pixels of the scene are the same colour (±2) but for its
/// rim and the cells' grid lines and the text seen on the screen only.
fn t21_t22_drawn_like_office() {
    for (kind, ext) in W1_KINDS {
        let mut s = w1_scene(kind);
        if kind == ibis_formats::Kind::Presentation {
            // The whole slide at 100 % is in the window (1 280 px wide at 96 px/in, #431): in the default window its left edge was scrolled under the list of slides.
            s.size(1700., 1100.);
        }
        let scale = s.update(|e, w, cx| {
            e.set_zoom(Some(1.0), w, cx);
            w.scale_factor()
        });
        s.settle();
        let (screen_width, screen) = s.picture();
        s.screenshot(&format!("t22-{ext}"));
        let saved = s.save_as(&format!("t21.{ext}"));
        // the page written at the screen's own scale: the pixels of an inch at 100 % times the window's scale
        let on_screen = red_box(&screen, screen_width as usize);
        let mut dpi = (f64::from(s.with(|e, _| e.px_per_inch_at_100())) * f64::from(scale)).round() as u32;
        let (mut page_width, mut page) = exported_png(&saved, ext, dpi);
        if kind == ibis_formats::Kind::Workbook {
            // A sheet's columns are as wide in print as Excel prints them, not as on the screen: once more at the dots per inch that the first page's red shows to give the
            // screen's width. (A slide and a page are the same at the screen's own dots per inch: reckoned from the red's width, whose outline is put on whole pixels, it was 193 for 192.)
            let first = red_box(&page, page_width as usize);
            dpi = (dpi as f64 * (on_screen.2 - on_screen.0 + 1) as f64 / (first.2 - first.0 + 1) as f64).round() as u32;
            (page_width, page) = exported_png(&saved, ext, dpi);
        }
        for (what, pixels, width) in [("screen", &screen, screen_width), ("png", &page, page_width)] {
            let (colours, opaque_red) = w1_colours(pixels, width as usize);
            for (name, count) in &colours {
                // the thinnest is the outline over the blue under the red: 6 pt × the overlap's side, some 40 pixels at the smallest zoom
                assert!(*count >= 20, "{ext} {what}: {name} is drawn as Office draws it ({count} pixels of it; all: {colours:?})");
            }
            assert!(opaque_red < 20, "{ext} {what}: no opaque red ({opaque_red} pixels): the 50 % is seen through");
        }
        let a = red_box(&screen, screen_width as usize);
        let b = red_box(&page, page_width as usize);
        // On Windows Excel, a workbook's screen floors `defaultRowHeight="20"` to whole 96 dpi pixels (`19.50 pt`) while
        // printing uses the declared height scaled to 600 dpi (`20.16 pt`, K0231 M1/M2), so a `twoCellAnchor` shape spans
        // ~4 % taller in the printed page than on the screen at the same column-matched dpi.
        let tall = if kind == ibis_formats::Kind::Workbook { 2.max((b.3 - b.1) / 20) } else { 2 };
        assert!((a.2 - a.0).abs_diff(b.2 - b.0) <= 2 && (a.3 - a.1).abs_diff(b.3 - b.1) <= tall, "{ext}: the red box is as large on the screen ({a:?}) as in the page at {dpi} dpi ({b:?})");
        // the scene: from the blue's corner (1.2 in left of and 0.6 in above the red's) to the red's far corner.
        // On a workbook, twoCellAnchor shapes print with Excel's 600 dpi row height (`20.16 pt` vs screen `19.50 pt`, K0231),
        // so map vertical coordinates by the red box's screen-to-page height ratio (already bounded above) while keeping
        // the strict 98 % colour-match check.
        let (left, up) = ((1.2 * dpi as f64) as usize + 2, (0.6 * dpi as f64) as usize + 2);
        let y_scale = if kind == ibis_formats::Kind::Workbook { (a.3 - a.1) as f64 / (b.3 - b.1).max(1) as f64 } else { 1.0 };
        let up_a = (up as f64 * y_scale).round() as usize;
        let (mut same, mut compared) = (0usize, 0usize);
        let reference = |p: &[u8]| OFFICE_T21.iter().any(|(_, c)| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2)) || p[..3].iter().all(|v| *v >= 253);
        for dy in 0..(b.3 - b.1 + up) {
            let dy_a = (dy as f64 * y_scale).round() as usize;
            for dx in 0..(b.2 - b.0 + left) {
                let (Some(ax), Some(ay), Some(bx), Some(by)) = ((a.0 + dx).checked_sub(left), (a.1 + dy_a).checked_sub(up_a), (b.0 + dx).checked_sub(left), (b.1 + dy).checked_sub(up)) else { continue };
                let p = &screen[(ay * screen_width as usize + ax) * 4..][..4];
                let q = &page[(by * page_width as usize + bx) * 4..][..4];
                if !reference(p) || !reference(q) {
                    continue; // text, grid lines (the sheet's screen only), the antialiased rims
                }
                compared += 1;
                same += usize::from((0..3).all(|i| (p[i] as i32 - q[i] as i32).abs() <= 2));
            }
        }
        assert!(compared > 10_000, "{ext}: the scene is compared ({compared} pixels)");
        assert!(same * 100 >= compared * 98, "{ext}: the screen and the page at {dpi} dpi are the same pixels ({same} of {compared})");
    }
}

/// The box (left, top, right, bottom) of the translucent red in `pixels` (RGBA, `width` wide): the largest patch of reddish pixels (the red on white and on blue, and the grid lines
/// seen through it), not a thumbnail's smaller red.
fn red_box(pixels: &[u8], width: usize) -> (usize, usize, usize, usize) {
    let height = pixels.len() / 4 / width;
    let reddish = |i: usize| {
        let p = &pixels[i * 4..i * 4 + 3];
        p[0] >= 120 && p[0] as i32 - p[1] as i32 >= 100 && p[2] <= 140
    };
    let mut seen = vec![false; width * height];
    let mut best = (0usize, (0, 0, 0, 0));
    for start in 0..width * height {
        if seen[start] || !reddish(start) {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut count, mut b) = (vec![start], 0usize, (usize::MAX, usize::MAX, 0, 0));
        while let Some(i) = stack.pop() {
            count += 1;
            let (x, y) = (i % width, i / width);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            let mut near = Vec::with_capacity(4);
            if x > 0 { near.push(i - 1) }
            if x + 1 < width { near.push(i + 1) }
            if y > 0 { near.push(i - width) }
            if y + 1 < height { near.push(i + width) }
            for n in near {
                if !seen[n] && reddish(n) {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        if count > best.0 {
            best = (count, b);
        }
    }
    best.1
}

/// The colours of the T24 scene in Office's PDF (Microsoft 365 on Windows, 2026-12-06, `office_truth_win.ps1` of `w1_make_files`' `t24.*`, pdftoppm at 96 dpi), the same in
/// PowerPoint, Excel and Word: the turned red over blue and white, the dashed line and its arrowhead 25 % over white and blue, the shadow of a red 50 % (its 50 % taken with the
/// fill's: 25 % grey) and the red over it, and the black text (not made see-through).
const OFFICE_T24: [(&str, [u8; 3]); 7] = [
    ("turned red 50 % on blue", [128, 0, 127]),
    ("turned red 50 % on white", [255, 127, 127]),
    ("line 25 % on white", [64, 191, 64]),
    ("line 25 % on blue", [0, 127, 64]),
    ("shadow 50 % of a fill 50 % on white", [191, 191, 191]),
    ("red 50 % on its shadow", [223, 95, 95]),
    ("the text, opaque", [0, 0, 0]),
];

/// T24: a turned shape, a dashed line with an arrowhead, a shadow and a shape's text, with their transparencies, on the three screens and in `--export png`, are Office's colours
/// (`OFFICE_T24`, ±2); the shadow is not the full 50 % grey (127, 127, 127). (The gradient's stops are `issue365_t24_gradient_stops`.)
fn t24_combinations() {
    for (kind, ext) in W1_KINDS {
        let mut s = t24_scene(kind);
        // the whole scene on the screen (the document's page is taller than the window)
        s.update(|e, w, cx| { e.set_selection(Vec::new()); e.set_zoom(Some(0.5), w, cx); });
        s.settle();
        let (_, screen) = s.picture();
        let saved = s.save_as(&format!("t24.{ext}"));
        let (page_width, page) = exported_png(&saved, &format!("t24-{ext}"), 96);
        // The turned box's "Text" is all there (Office at 96 dpi: 188 to 210 dark pixels over 36 to 41 pixels; the document's was cut to "xt" by the upright frame, 58 over 19),
        // and the letters throw their shadow under the translucent box (Office: 58 to 86 pixels of (175, 47, 47), the red 50 % over the letters' 50 % black over the box's 25 %).
        let (dark, extent) = turned_text(&page, page_width as usize);
        assert!(dark >= 120 && extent >= 28, "{ext} png: the turned box's text is all drawn ({dark} dark pixels over {extent})");
        let letters_shadow = count_colour(&page, [175, 47, 47]);
        assert!(letters_shadow >= 20, "{ext} png: the letters' shadow under the translucent box ({letters_shadow} pixels of (175, 47, 47))");
        for (what, pixels) in [("screen", &screen), ("png", &page)] {
            for (name, c) in OFFICE_T24 {
                let n = count_colour(pixels, c);
                assert!(n >= 20, "{ext} {what}: {name} {c:?} ({n} pixels)");
            }
            // (on the png only: the screen's text and the empty placeholders' prompts have greys of their own)
            let full = count_colour(pixels, [127, 127, 127]);
            assert!(what == "screen" || full < 20, "{ext} {what}: the shadow is not the full 50 % ({full} pixels)");
        }
    }
}

/// T24d (#365): the text of a box turned 45° (the T24d scene) on the three screens (the file read back) and in `--export png`. The document's text box cuts its text
/// at its own turned edges (a Word text box: what does not fit is not seen), so nothing of the lines that run out of it is seen in the corners of the upright box
/// round it (they were, cut only by that upright box: 430 dark pixels at 96 dpi). The slide's and the sheet's shapes do not cut their text (PowerPoint's PDF of the
/// scene: 1448 dark pixels out of the box at 96 dpi, the lines running on below it; Excel's too), so theirs are seen.
fn t24d_turned_text_is_cut_by_the_turned_box() {
    for (kind, ext) in W1_KINDS {
        let mut made = t24d_scene(kind);
        let saved = made.save_as(&format!("t24d.{ext}"));
        drop(made);
        let (page_width, page) = exported_png(&saved, &format!("t24d-{ext}"), 96);
        let mut s = Scenario::open(saved.to_str().unwrap());
        s.update(|e, w, cx| { e.set_selection(Vec::new()); e.set_zoom(Some(1.0), w, cx); });
        s.settle();
        let (screen_width, screen) = s.picture();
        for (what, width, pixels) in [("png", page_width, &page), ("screen", screen_width, &screen)] {
            let (inside, outside) = text_by_the_turned_box(pixels, width as usize);
            assert!(inside >= 100, "{ext} {what}: the text in the box is drawn ({inside} dark pixels)");
            if kind == ibis_formats::Kind::Document {
                assert!(outside <= 20, "{ext} {what}: nothing of the text is seen out of the turned box ({outside} dark pixels out of it, {inside} in it)");
            } else {
                assert!(outside >= 300, "{ext} {what}: the text that runs out of the shape is seen, as Office shows it ({outside} dark pixels out of it)");
            }
        }
    }
}

/// T24e (#365, found with T24d): a shape on the sheet turned nearer a quarter turn than not (45° to 135°, 225° to 315°) is anchored by its box turned a quarter, its width and
/// height swapped about the same middle, as Excel writes it (Excel 365 by COM, 2026-12-07: a 200 x 50 pt rectangle turned 0°, 30°, 135° and 180° has the anchor B3:F6, turned
/// 45°, 60°, 90°, 225° and 300° the anchor D1:E10, `a:xfrm` the same in both) and reads it (the sheet's reader takes it so). A shape saved with the anchor of its unturned box was
/// read back as a narrow box (2 000 000 x 500 000 EMU turned 45°: Excel drew it 500 000 wide). Each turn, saved and read back, keeps its frame and its turn.
fn t24e_turned_shape_anchor_on_the_sheet() {
    let turns = [0, 30, 45, 90, 135, 225, 300];
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| {
        e.new_file(ibis_formats::Kind::Workbook, w, cx);
        for (n, degrees) in turns.into_iter().enumerate() {
            let index = e.slide().shapes.len();
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(1_000_000 + n as i64 * 2_500_000, 3_000_000, 2_000_000, 500_000), "Text");
            shape.kind = auto(solid(0xFFFF00), None);
            shape.rotation = degrees * 60_000;
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(index, shape)] }], cx);
        }
        e.set_selection(Vec::new());
    });
    let (_, read) = saved_and_read(&mut s, "t24e.xlsx");
    let mut shapes: Vec<&Shape> = read.slides[0].shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Auto(_))).collect();
    shapes.sort_by_key(|sh| sh.frame.x + sh.frame.width / 2);
    assert_eq!(shapes.len(), turns.len(), "the shapes are read back");
    let bad: Vec<String> = shapes
        .iter()
        .zip(turns)
        .enumerate()
        .filter_map(|(n, (sh, degrees))| {
            let want = EmuRect::new(1_000_000 + n as i64 * 2_500_000, 3_000_000, 2_000_000, 500_000);
            let near = |a: i64, b: i64| (a - b).abs() <= 2;
            let same = near(sh.frame.x, want.x) && near(sh.frame.y, want.y) && near(sh.frame.width, want.width) && near(sh.frame.height, want.height) && sh.rotation == degrees * 60_000;
            (!same).then(|| format!("{degrees}°: read back {:?} turned {}, set {want:?}", sh.frame, sh.rotation / 60_000))
        })
        .collect();
    assert!(bad.is_empty(), "turned shapes on the sheet keep their frames through a save: {bad:#?}");
}

/// The dark pixels in the upright box round the T24d scene's yellow box: (those in the yellow box, those out of it). The yellow box's row spans give its inside
/// (it is convex); a row with no yellow is all out of it.
fn text_by_the_turned_box(pixels: &[u8], width: usize) -> (usize, usize) {
    let at = |x: usize, y: usize| &pixels[(y * width + x) * 4..(y * width + x) * 4 + 4];
    let yellow = |p: &[u8]| p[0] > 240 && p[1] > 240 && p[2] < 40;
    let rows_count = pixels.len() / 4 / width;
    let spans: Vec<Option<(usize, usize)>> = (0..rows_count)
        .map(|y| {
            let xs: Vec<usize> = (0..width).filter(|&x| yellow(at(x, y))).collect();
            Some((*xs.first()?, *xs.last()?))
        })
        .collect();
    let rows: Vec<usize> = (0..rows_count).filter(|&y| spans[y].is_some()).collect();
    let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else { return (0, 0) };
    let left = rows.iter().filter_map(|&y| spans[y].map(|s| s.0)).min().unwrap_or(0);
    let right = rows.iter().filter_map(|&y| spans[y].map(|s| s.1)).max().unwrap_or(0);
    let (mut inside, mut outside) = (0, 0);
    for y in top..=bottom {
        for x in left..=right {
            if at(x, y)[..3].iter().all(|v| *v < 100) {
                match spans[y] {
                    Some((a, b)) if (a..=b).contains(&x) => inside += 1,
                    _ => outside += 1,
                }
            }
        }
    }
    (inside, outside)
}

/// The near-black pixels in the box of the T24 scene's turned red (the rows of its translucent red from the top down to the first gap, between the leftmost and the rightmost of
/// them): their count and how far apart the leftmost and the rightmost are.
fn turned_text(pixels: &[u8], width: usize) -> (usize, usize) {
    let near = |p: &[u8], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2);
    let at = |x: usize, y: usize| &pixels[(y * width + x) * 4..(y * width + x) * 4 + 4];
    let rows = pixels.len() / 4 / width;
    let (mut left, mut right, mut top, mut bottom) = (usize::MAX, 0, None, 0);
    for y in 0..rows {
        let xs: Vec<usize> = (0..width).filter(|&x| near(at(x, y), [128, 0, 127]) || near(at(x, y), [255, 127, 127])).collect();
        if let (Some(first), Some(last)) = (xs.first(), xs.last()) {
            top.get_or_insert(y);
            (bottom, left, right) = (y, left.min(*first), right.max(*last));
        } else if top.is_some() && y > bottom + 3 {
            break;
        }
    }
    let Some(top) = top else { return (0, 0) };
    let dark: Vec<usize> = (top..=bottom).flat_map(|y| (left..=right).map(move |x| (x, y))).filter(|&(x, y)| at(x, y)[..3].iter().all(|v| *v < 70)).map(|(x, _)| x).collect();
    (dark.len(), dark.iter().max().map_or(0, |m| m - dark.iter().min().unwrap()))
}

/// The T25 picture: 60 × 20 pixels, a third opaque red, a third red with an alpha of 128 (its own transparency), a third green (the colour made clear).
fn t25_png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(60, 20, |x, _| match x / 20 {
        0 => image::Rgba([255, 0, 0, 255]),
        1 => image::Rgba([255, 0, 0, 128]),
        _ => image::Rgba([0, 255, 0, 255]),
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The T25 scene (the three screens): on an opaque blue band, the T25 picture at 50 % transparency, its green made clear, with a black outline 50 % transparent, (a) as it is and
/// (b) turned 30° and cropped by a tenth on the left. In the document the pictures are put in as the document screen puts a picture in, given their look, and made floating
/// in front of the band (page-relative).
fn t25_scene(kind: ibis_formats::Kind) -> Scenario {
    t25_scene_with(kind, false)
}

/// The T25 scene with the pictures made gray too (`gray`: a duotone from black to white, `a:duotone`, a colour matrix on top of the colour made clear and the transparency: T25b;
/// a duotone, as the three formats' writers all write it).
fn t25_scene_with(kind: ibis_formats::Kind, gray: bool) -> Scenario {
    let duotone = gray.then_some((Rgb(0x000000), Rgb(0xFFFFFF)));
    let mut band = Shape::text_box(ibis_doc_model::ShapeId(0), EmuRect::new(500_000, 500_000, 7_000_000, 4_000_000), "");
    band.kind = auto(solid(0x0000FF), None);
    let mut s = scene_of(kind, vec![band]);
    if kind == ibis_formats::Kind::Document {
        use crate::docx::scenarios::DocSteps;
        use ibis_doc_model::{FlowCommand, FlowPos};
        let p = s.paragraph(0).0;
        for (n, (x, y)) in [(1_000_000i64, 1_000_000i64), (1_500_000, 2_800_000)].into_iter().enumerate() {
            let at = FlowPos::new(p, 1 + n);
            s.update(|e, w, cx| {
                e.set_caret(at, false, cx);
                e.doc_insert_picture(t25_png(), ibis_doc_model::MediaFormat::Png, cx);
                let mut look = ibis_doc_model::PictureLook { clear: Some(Rgb(0x00FF00)), stroke: Some(Stroke::solid(Color::opaque(Rgb(0)).with_alpha(pct(50.0)), 76_200)), ..Default::default() };
                look.effects.opacity = transparency::opacity_of_percent(50.0).unwrap();
                look.duotone = duotone;
                if n == 1 {
                    (look.crop.left, look.rotation) = (10_000, 30 * 60_000);
                }
                let anchor = ibis_doc_model::FloatingAnchor { offset_x: x, offset_y: y, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, relative_height: ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT + 1 + n as u32, ..Default::default() };
                e.run_flow(vec![FlowCommand::SetPictureSize { at, size: ibis_doc_model::EmuSize::new(3_600_000, 1_200_000) }, FlowCommand::SetPictureLook { at, look }, FlowCommand::SetPictureFloating { at, anchor: Some(anchor) }], cx);
                e.set_selection(Vec::new());
                e.set_zoom(Some(0.5), w, cx);
            });
        }
        s.settle();
        return s;
    }
    for (n, (x, y)) in [(1_000_000i64, 1_000_000i64), (1_500_000, 2_800_000)].into_iter().enumerate() {
        s.update(|e, _, cx| {
            let id = e.insert_picture("t25.png", t25_png(), cx).expect("the picture goes in");
            let slide = e.current_slide;
            let mut shape = e.slide().shape(id).unwrap().clone();
            shape.frame = EmuRect::new(x, y, 3_600_000, 1_200_000);
            if let ShapeKind::Picture(p) = &mut shape.kind {
                p.effects.opacity = transparency::opacity_of_percent(50.0).unwrap();
                p.clear = Some(Rgb(0x00FF00));
                p.duotone = duotone;
                p.stroke = Some(Stroke::solid(Color::opaque(Rgb(0)).with_alpha(pct(50.0)), 76_200));
                if n == 1 {
                    p.crop.left = 10_000;
                }
            }
            if n == 1 {
                shape.rotation = 30 * 60_000;
            }
            let index = e.slide().shapes.len() - 1;
            e.run(vec![Command::DeleteShape { slide, shapes: vec![id], with_attached: false }, Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
        });
    }
    s.update(|e, _, cx| { e.set_selection(Vec::new()); cx.notify(); });
    s.settle();
    s
}

/// T25: a picture's transparency multiplies its own alpha, and goes with the colour made clear, the outline, the crop and the turn: over the blue, the opaque red third is
/// red 50 % (128, 0, 127), the half-clear third red 25 % (64, 0, 191), the green third is not seen (no green on the blue), and the outline is black 50 % (0, 0, 128); on the screen and
/// in `--export png` of the three screens. No opaque red, and no colour of the green with the red: the colour is made clear on the picture's own pixels before they are blended
/// (Office's PNG has none in the pictures' box; blended first, the green next to the red was a band of greens and browns, 1397 pixels).
fn t25_picture_combinations() {
    for (kind, ext) in &W1_KINDS {
        let mut s = t25_scene(*kind);
        let (screen_width, screen) = s.picture();
        s.screenshot(&format!("t25-{ext}"));
        let saved = s.save_as(&format!("t25.{ext}"));
        let (page_width, page) = exported_png(&saved, ext, 96);
        for (what, pixels, width) in [("screen", &screen, screen_width), ("png", &page, page_width)] {
            // in the box of the pictures' red (not the red of a toolbar's icon)
            let (left, top, right, bottom) = red_box(pixels, width as usize);
            let inside: Vec<u8> = pixels.chunks_exact(4).enumerate().filter(|(i, _)| (left..=right).contains(&(i % width as usize)) && (top..=bottom).contains(&(i / width as usize))).flat_map(|(_, p)| p.to_vec()).collect();
            let count = |c: [u8; 3]| count_colour(pixels, c);
            for (name, c) in [("the opaque third at 50 %", [128, 0, 127]), ("the half-clear third at 50 %", [64, 0, 191]), ("the outline at 50 %", [0, 0, 128])] {
                assert!(count(c) >= 20, "{ext} {what}: {name} {c:?} ({} pixels)", count(c));
            }
            for (name, c) in [("the clear green", [0, 255, 0]), ("the clear green at 50 %", [0, 128, 128])] {
                assert!(count(c) < 5, "{ext} {what}: no {name} ({} pixels)", count(c));
            }
            let opaque = count_colour(&inside, [255, 0, 0]);
            assert!(opaque < 5, "{ext} {what}: no opaque red ({opaque} pixels)");
            // In the box of both pictures' translucent thirds and 4 pixels round it, green that is neither grey (g = r = b), nor of the blue band's edge (g = r), nor of the red over
            // white (g = b).
            // (On the screen, the pictures on the slide or the sheet, not the slide's thumbnail: the largest group of those pixels, each within 3 pixels of another.)
            let w = width as usize;
            let all: std::collections::HashSet<usize> = pixels.chunks_exact(4).enumerate().filter(|(_, p)| [[128, 0, 127], [64, 0, 191]].iter().any(|c| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2))).map(|(i, _)| i).collect();
            let mut seen = std::collections::HashSet::new();
            let mut thirds: Vec<usize> = Vec::new();
            for &start in &all {
                if !seen.insert(start) {
                    continue;
                }
                let (mut group, mut stack) = (vec![start], vec![start]);
                while let Some(i) = stack.pop() {
                    let (x, y) = ((i % w) as i64, (i / w) as i64);
                    for (dx, dy) in (-3i64..=3).flat_map(|dx| (-3i64..=3).map(move |dy| (dx, dy))) {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= w as i64 {
                            continue;
                        }
                        let j = ny as usize * w + nx as usize;
                        if all.contains(&j) && seen.insert(j) {
                            group.push(j);
                            stack.push(j);
                        }
                    }
                }
                if group.len() > thirds.len() {
                    thirds = group;
                }
            }
            let (x0, x1) = (thirds.iter().map(|i| i % w).min().unwrap_or(0).saturating_sub(4), thirds.iter().map(|i| i % w).max().unwrap_or(0) + 4);
            let (y0, y1) = (thirds.iter().map(|i| i / w).min().unwrap_or(0).saturating_sub(4), thirds.iter().map(|i| i / w).max().unwrap_or(0) + 4);
            let fringe = pixels.chunks_exact(4).enumerate().filter(|(i, p)| (x0..=x1).contains(&(i % w)) && (y0..=y1).contains(&(i / w)) && p[1] > 12 && (p[1] as i32 - p[0] as i32).abs() > 12 && (p[1] as i32 - p[2] as i32).abs() > 12).count();
            assert!(fringe < 5, "{ext} {what}: no green blended into the picture's colours ({fringe} pixels)");
        }
    }
}

/// The counts of the translucent red on white, on blue, and of opaque red among the pixels of `after` that are not as in `before` (RGBA, the same size): what a view put on the screen.
fn new_colours(before: &[u8], after: &[u8]) -> [usize; 3] {
    let near = |p: &[u8], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2);
    let mut counts = [0; 3];
    for (p, q) in before.chunks_exact(4).zip(after.chunks_exact(4)) {
        if p[..3] == q[..3] {
            continue;
        }
        for (n, c) in [[255, 127, 127], [128, 0, 127], [255, 0, 0]].into_iter().enumerate() {
            counts[n] += usize::from(near(q, c));
        }
    }
    counts
}

/// T26: the other views draw the transparency as the editing view does: the print pane's preview on the three screens, the slide show and the slide's thumbnail of the
/// presentation screen show the red 50 % over white and over the blue (no opaque red).
fn t26_other_views() {
    for (kind, _) in W1_KINDS {
        let mut s = w1_scene(kind);
        s.update(|e, _, cx| { e.set_selection(Vec::new()); cx.notify(); });
        let (width, before) = s.picture();
        if kind == ibis_formats::Kind::Presentation {
            // the thumbnail: the slide list on the left, left of the slide's own red
            let main_left = red_box(&before, width as usize).0;
            let near = |p: &[u8], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2);
            let thumb = |c: [u8; 3]| before.chunks_exact(4).enumerate().filter(|(i, p)| i % width as usize + 200 < main_left && near(p, c)).count();
            assert!(thumb([255, 127, 127]) >= 20 && thumb([128, 0, 127]) >= 5, "pptx thumbnail: the red is seen through ({} on white, {} on blue)", thumb([255, 127, 127]), thumb([128, 0, 127]));
        }
        // the print dialogs have no preview; the sheet's page break preview (改ページ プレビュー) is the sheet's other view of the pages (the document screen is its pages already)
        if kind == ibis_formats::Kind::Workbook {
            s.menu("xlsx.page-break-preview");
            let (width, after) = s.picture();
            s.screenshot("t26-page-break-preview");
            let (colours, opaque) = w1_colours(&after, width as usize);
            assert!(colours.iter().take(3).all(|(_, n)| *n >= 20) && opaque < 5, "xlsx page break preview: the red is seen through ({colours:?}, {opaque} opaque)");
        }
        if kind == ibis_formats::Kind::Presentation {
            drop(s);
            let mut s = w1_scene(kind);
            s.update(|e, _, cx| { e.set_selection(Vec::new()); cx.notify(); });
            let (_, before) = s.picture();
            s.update(|e, w, cx| e.start_slideshow(w, cx));
            s.settle();
            let (_, show) = s.picture();
            let [on_white, on_blue, opaque] = new_colours(&before, &show);
            assert!(on_white >= 20 && on_blue >= 5 && opaque < 5, "slide show: the red is seen through ({on_white} on white, {on_blue} on blue, {opaque} opaque)");
        }
    }
}

/// T23: the PDF draws the fill and the outline with an ExtGState's `ca` (0.5, the fill's 50 %) and `CA` (0.75, the outline's 25 %), as vectors: no picture of the page.
fn t23_pdf_uses_alpha_states() {
    for (kind, ext) in W1_KINDS {
        let mut s = w1_scene(kind);
        let saved = s.save_as(&format!("t23.{ext}"));
        let all = exported_pdf(&saved, ext);
        assert!(all.contains("/ca 0.5"), "{ext}: the fill's 50 % is an ExtGState /ca 0.5");
        assert!(all.contains("/CA 0.75"), "{ext}: the outline's 25 % is an ExtGState /CA 0.75");
        assert!(!all.contains("/Subtype /Image") && !all.contains("/Subtype/Image"), "{ext}: the page is not drawn as a picture");
    }
}

/// The text of `pdf`'s Flate streams, inflated (the ExtGStates may be in an object stream).
fn inflate_streams(pdf: &[u8]) -> String {
    let find = |from: usize, what: &[u8]| pdf[from..].windows(what.len()).position(|w| w == what).map(|i| from + i);
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = find(at, b"stream") {
        let start = i + b"stream".len();
        let body = start + if pdf.get(start) == Some(&b'\r') { 2 } else { 1 };
        let Some(end) = find(body, b"endstream") else { break };
        if let Ok(text) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[body..end]) {
            out.push_str(&String::from_utf8_lossy(&text));
        }
        at = end + b"endstream".len();
    }
    out
}

/// The T25b scene: T25's, the pictures gray too.
fn t25b_scene(kind: ibis_formats::Kind) -> Scenario {
    t25_scene_with(kind, true)
}

/// T25b (#365, what was left): a picture with a colour made clear, a transparency and a colour matrix (gray) on top of them is drawn as T25's, in one pass on the picture's own pixels (the GPU's
/// colour transform, not the SVG it was drawn with): over the blue, the opaque red third is its gray at 50 %, the half-clear third its gray at 25 %, the green third is not seen, and there is no
/// light gray of the green blended into the red where the two thirds meet (the SVG cleared the colour after the picture was enlarged: the green next to the red was a fringe). The colours are
/// PowerPoint's screen (its PDF is 2 darker from how a picture with a transparency is written in it): see `T25B_GRAY`.
fn t25b_gray_clear_and_transparency() {
    for (kind, ext) in &W1_KINDS {
        let mut s = t25b_scene(*kind);
        let (screen_width, screen) = s.picture();
        s.screenshot(&format!("t25b-{ext}"));
        let saved = s.save_as(&format!("t25b.{ext}"));
        let (page_width, page) = exported_png(&saved, ext, 96);
        for (what, pixels, width) in [("screen", &screen, screen_width), ("png", &page, page_width)] {
            let near = |p: &[u8], c: [u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 2);
            let count = |c: [u8; 3]| pixels.chunks_exact(4).filter(|p| near(p, c)).count();
            let [opaque, half] = T25B_GRAY;
            for (name, c) in [("the opaque third, gray, at 50 %", opaque), ("the half-clear third, gray, at 25 %", half)] {
                assert!(count(c) >= 20, "{ext} {what}: {name} {c:?} ({} pixels)", count(c));
            }
            // In the box of the gray thirds and 4 pixels round it: a light gray over the blue (the green blended into the red, made gray, at the transparency over the band: (40..100, the
            // same, above 180)). Office's PDFs have none of it in the page (the thirds' and the outline's colours and their edges are darker or bluer).
            let w = width as usize;
            let thirds: Vec<usize> = pixels.chunks_exact(4).enumerate().filter(|(_, p)| near(p, opaque) || near(p, half)).map(|(i, _)| i).collect();
            assert!(!thirds.is_empty(), "{ext} {what}: the thirds are drawn");
            let (x0, x1) = (thirds.iter().map(|i| i % w).min().unwrap().saturating_sub(4), thirds.iter().map(|i| i % w).max().unwrap() + 4);
            let (y0, y1) = (thirds.iter().map(|i| i / w).min().unwrap().saturating_sub(4), thirds.iter().map(|i| i / w).max().unwrap() + 4);
            let fringe = pixels
                .chunks_exact(4)
                .enumerate()
                .filter(|(i, _)| (x0..=x1).contains(&(i % w)) && (y0..=y1).contains(&(i / w)))
                .filter(|(_, p)| (p[0] as i32 - p[1] as i32).abs() <= 3 && (38..=100).contains(&p[0]) && p[2] > 180)
                .count();
            assert!(fringe < 5, "{ext} {what}: no gray of the green blended into the picture's colours ({fringe} pixels)");
        }
    }
}

/// Office's colours of T25b over the blue: the opaque red third made gray at 50 %, the half-clear red third made gray at 25 %. They are PowerPoint's screen (Microsoft 365 on
/// Windows, 2026-12-07: t25b.pptx shown at 100 %, its window taken by `scripts/win-screen/capture.ps1`): gray × a + blue × (1 − a), the gray of red 54 (0.2126 × 255, as Office's
/// own gray of red with no transparency). Office's PDFs (`office_truth_win.ps1`) are 2 darker, (25, 25, 152) and (12, 12, 203), from how the PDF is written, not drawn: a picture
/// with a transparency goes into the PDF with its colours multiplied by the alpha first (`/Matte [0 0 0]`), rounded down at about 127/256 (128 becomes 63), and the viewer
/// divides and blends again; a plain picture's 128 gray at 50 % is 62 there, 64 on the screen.
const T25B_GRAY: [[u8; 3]; 2] = [[27, 27, 154], [14, 14, 205]];

/// The colour effects of a picture (what `a:blip` holds): the effects, the colour made clear, the duotone and the brightness and contrast.
type PictureColour = (ibis_doc_model::BlipEffects, Option<Rgb>, Option<(Rgb, Rgb)>, Option<(i32, i32)>);

/// T25c: each colour effect alone, set on a picture put in on each screen.
fn t25c_cases() -> Vec<(&'static str, PictureColour)> {
    use ibis_doc_model::BlipEffects;
    let e = BlipEffects::default;
    vec![
        ("gray (a:grayscl)", (BlipEffects { grayscale: true, ..e() }, None, None, None)),
        ("black and white (a:biLevel)", (BlipEffects { bilevel: Some(50_000), ..e() }, None, None, None)),
        ("one colour for all (a:clrRepl)", (BlipEffects { replace: Some(Rgb(0x123456)), ..e() }, None, None, None)),
        ("a colour changed (a:clrChange)", (BlipEffects { change: Some((Rgb(0xFF0000), Rgb(0x0000FF))), ..e() }, None, None, None)),
        ("the saturation (a:satMod)", (BlipEffects { saturation: Some(150_000), ..e() }, None, None, None)),
        ("the transparency (a:alphaModFix)", (BlipEffects { opacity: Some(50_000), ..e() }, None, None, None)),
        ("a colour made clear (a:clrChange to no alpha)", (e(), Some(Rgb(0x00FF00)), None, None)),
        ("a duotone (a:duotone)", (e(), None, Some((Rgb(0x000000), Rgb(0xFFFFFF))), None)),
        ("brightness and contrast (a:lum)", (e(), None, None, Some((20_000, -10_000)))),
    ]
}

/// T25c (#365, found with T25b): a picture put in on each screen and given a colour effect keeps it in the saved file: each effect alone (`t25c_cases`), on the slide, the sheet and the
/// document, read back as it was set (the new picture's writer of the slide and the sheet wrote the transparency, the duotone, the colour made clear and the brightness only).
fn t25c_new_picture_colour_effects_are_saved() {
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let cases = t25c_cases();
    let mut bad = Vec::new();
    for (kind, ext) in W1_KINDS {
        let mut s = scene_of(kind, Vec::new());
        for (n, (_, (effects, clear, duotone, luminance))) in cases.iter().enumerate() {
            let (effects, clear, duotone, luminance) = (*effects, *clear, *duotone, *luminance);
            if kind == ibis_formats::Kind::Document {
                use crate::docx::scenarios::DocSteps;
                let p = s.paragraph(0).0;
                let at = FlowPos::new(p, n);
                s.update(|e, _, cx| {
                    e.set_caret(at, false, cx);
                    e.doc_insert_picture(t25_png(), ibis_doc_model::MediaFormat::Png, cx);
                    let look = ibis_doc_model::PictureLook { effects, clear, duotone, luminance, ..Default::default() };
                    e.run_flow(vec![FlowCommand::SetPictureSize { at, size: ibis_doc_model::EmuSize::new(600_000, 200_000) }, FlowCommand::SetPictureLook { at, look }], cx);
                });
            } else {
                s.update(|e, _, cx| {
                    let id = e.insert_picture("t25c.png", t25_png(), cx).expect("the picture goes in");
                    let slide = e.current_slide;
                    let mut shape = e.slide().shape(id).unwrap().clone();
                    shape.frame = EmuRect::new(500_000 + 700_000 * (n as i64 % 4), 500_000 + 300_000 * (n as i64 / 4), 600_000, 200_000);
                    if let ShapeKind::Picture(p) = &mut shape.kind {
                        (p.effects, p.clear, p.duotone, p.luminance) = (effects, clear, duotone, luminance);
                    }
                    let index = e.slide().shapes.len() - 1;
                    e.run(vec![Command::DeleteShape { slide, shapes: vec![id], with_attached: false }, Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
                });
            }
        }
        s.settle();
        let (_, saved) = saved_and_read(&mut s, &format!("t25c.{ext}"));
        let read: Vec<PictureColour> = if kind == ibis_formats::Kind::Document {
            saved
                .flow
                .as_ref()
                .expect("a document")
                .body
                .iter()
                .flat_map(|b| match b {
                    ibis_doc_model::Block::Paragraph(par) => par.runs.clone(),
                    _ => Vec::new(),
                })
                .filter_map(|r| match r.kind {
                    FlowRunKind::Picture { look, .. } => Some((look.effects, look.clear, look.duotone, look.luminance)),
                    _ => None,
                })
                .collect()
        } else {
            saved.slides.iter().flat_map(|sl| &sl.shapes).filter_map(|sh| if let ShapeKind::Picture(p) = &sh.kind { Some((p.effects, p.clear, p.duotone, p.luminance)) } else { None }).collect()
        };
        if read.len() != cases.len() {
            bad.push(format!("{ext}: {} pictures read back, not {}", read.len(), cases.len()));
            continue;
        }
        for ((name, want), got) in cases.iter().zip(&read) {
            let got = (ibis_doc_model::BlipEffects { background: None, ..got.0 }, got.1, got.2, got.3);
            if got != *want {
                bad.push(format!("{ext}: {name}: read back {got:?}, set {want:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "colour effects of a new picture lost in the saved file:
{}", bad.join("
"));
}

/// The document's floating picture (paragraph 7 of `docx-menu-states.docx`, 30 % transparent) and a red rectangle put before it in its paragraph, both selected
/// (the picture first, as a click on it and a Shift+click on the rectangle select them): the scene of T9. Returns the paragraph.
fn k0180_mixed_scene() -> (Scenario, u32) {
    use crate::docx::scenarios::DocSteps;
    use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind};
    let mut s = Scenario::open("test/editing/docx-menu-states.docx");
    s.size(1200., 800.);
    let p = s.paragraph(7).0;
    s.update(|e, w, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 1_000_000, 500_000), "");
        shape.kind = auto(solid(0xFF0000), outline());
        shape.floating = Some(ibis_doc_model::FloatingAnchor { offset_x: 500_000, offset_y: 500_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
        e.set_caret(FlowPos::new(p, 1), false, cx);
        e.set_picture_opacity_shown(Some(70_000), w, cx);
        e.set_caret(FlowPos::new(p, 2), true, cx);
    });
    s.settle();
    // A press on the picture selects it; a Shift+click on the rectangle adds it.
    s.update(move |e, _, cx| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 1)).expect("the floating picture");
        assert!(e.begin_shape_drag(page, x + w * 0.5, y + h * 0.5, cx));
        e.end_shape_drag(cx);
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).expect("the rectangle");
        assert!(e.shift_click_shape(page, x + w * 0.5, y + h * 0.5, cx));
    });
    s.settle();
    (s, p)
}

/// T9: a picture and a shape selected together: 図形の書式設定… shows the 図形／画像 tabs; 画像 has the picture's values (its transparency, 30) and changes the
/// picture only; 図形 has what the two share (their widths differ: blank) and a width put there goes to both.
fn k0180_t9_mixed_selection() {
    use ibis_doc_model::FlowPos;
    let (mut s, p) = k0180_mixed_scene();
    assert_eq!(s.with(|e, _| e.all_selected_shapes().len()), 2, "the picture and the rectangle are selected");
    crate::shell::shape_format_pane::LAST_BUILT.with(|l| *l.borrow_mut() = None);
    s.menu("pptx.format-shape");
    s.settle();
    let mut failed = Vec::new();
    let tab = kind_tab(&mut s);
    if tab.is_none() {
        failed.push("no 図形／画像 tabs for a selection with a picture".to_string());
    }
    let picture = s.update(|e, _, cx| e.picture_transparency_input().map(|i| i.read(cx).value().to_string()));
    if picture.as_deref() != Some("30") {
        failed.push(format!("画像's transparency {picture:?}, the picture's is 30"));
    }
    let width = s.update(|e, _, cx| e.picture_pane_input("frame-width").map(|i| i.read(cx).value().to_string()));
    if width.as_deref() != Some("") {
        failed.push(format!("図形's width {width:?}: the two widths differ, so blank"));
    }
    let own = s.update(|e, _, cx| e.picture_pane_input("width").map(|i| i.read(cx).value().parse::<f64>().ok()));
    let picture_width = s.with(|e, _| e.object_size_at(FlowPos::new(p, 1)).map(|z| z.width as f64 / 12_700.));
    if own.flatten().zip(picture_width).is_none_or(|(a, b)| (a - b).abs() > 0.01) {
        failed.push(format!("画像's width {own:?}, the picture's is {picture_width:?}"));
    }
    assert!(failed.is_empty(), "K0180 T9:
{}", failed.join("
"));
    // 画像's transparency changes the picture, not the rectangle.
    k0180_put(&mut s, |e| e.picture_transparency_input(), "50");
    let rect_fill = |s: &mut Scenario| s.with(|e, _| e.shape_at(FlowPos::new(p, 0)).and_then(|sh| match &sh.kind { ShapeKind::Auto(a) => match &a.fill { Fill::Solid(c) => Some(c.alpha), _ => None }, _ => None }));
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "the picture takes 50 %");
    assert_eq!(rect_fill(&mut s), Some(Color::opaque(Rgb(0)).alpha), "the rectangle keeps its fill (opaque)");
    // 図形's width goes to both.
    k0180_put(&mut s, |e| e.picture_pane_input("frame-width"), "100");
    let widths = s.with(|e, _| [0, 1].map(|o| e.object_size_at(FlowPos::new(p, o)).map(|z| z.width)));
    assert_eq!(widths, [Some(100 * 12_700), Some(100 * 12_700)], "the width of 図形 goes to the rectangle and the picture");
    let shown = s.update(|e, _, cx| e.picture_pane_input("frame-width").map(|i| i.read(cx).value().to_string()));
    assert_eq!(shown.as_deref().and_then(|t| t.parse::<f64>().ok()), Some(100.0), "now the same: 図形 shows 100");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    let widths = s.with(|e, _| [0, 1].map(|o| e.object_size_at(FlowPos::new(p, o)).map(|z| z.width)));
    assert_ne!(widths[0], widths[1], "one Undo takes both widths back");
    let shown = s.update(|e, _, cx| e.picture_pane_input("frame-width").map(|i| i.read(cx).value().to_string()));
    assert_eq!(shown.as_deref(), Some(""), "after Undo 図形 is blank again");
    // The rectangle taken from the selection (Shift+click again): the pane is the picture's alone, with no 図形 size of a selection.
    s.update(move |e, _, cx| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).expect("the rectangle");
        assert!(e.shift_click_shape(page, x + w * 0.5, y + h * 0.5, cx));
    });
    s.settle();
    kind_tab(&mut s);
    assert!(s.with(|e, _| e.picture_pane_input("frame-width")).is_none(), "the picture alone: no 図形 size of a selection");
}
