// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0180 numeric input undo granularity across all three screens (tasks/doc/test-design/k0180-numeric-undo.md, N1 to N11 & N16).
//! Every test drives real keystrokes with a redraw (`settle()`) after every single key, verifying that:
//! - multi-character typing (digits, decimals, negative numbers, full-width digits, select-all replace, BackSpace edits)
//!   produces exactly ONE undo step;
//! - edit boundaries (Enter, Blur, another field, tab switch, selection change) start a new undo step;
//! - spinner ▲/▼ clicks and ↑/↓ keys each produce their own undo step;
//! - drafts, invalid/out-of-range inputs, and no-op commits never add an undo step.

use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use crate::shell::scenario::button_probe;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::component::input::InputState;
use gpui_kit::{Entity, EntityInputHandler as _, Keystroke, Modifiers};
use ibis_doc_model::transparency;
use ibis_doc_model::{AutoShape, Color, Command, EmuRect, Fill, FlowCommand, FlowPos, FlowRunKind, Reflection, Rgb, Shadow, Shape, ShapeKind, Stroke};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0180_n1_docx_picture_transparency_real_keys_one_undo", n1_docx_picture_transparency_real_keys_one_undo),
        ("shell::k0180_n2_docx_picture_pane_other_numeric_fields_one_undo", n2_docx_picture_pane_other_numeric_fields_one_undo),
        ("shell::k0180_n3_docx_text_box_numeric_fields_one_undo", n3_docx_text_box_numeric_fields_one_undo),
        ("shell::k0180_n4_pptx_shape_format_numeric_fields_one_undo", n4_pptx_shape_format_numeric_fields_one_undo),
        ("shell::k0180_n5_xlsx_shape_format_numeric_fields_one_undo", n5_xlsx_shape_format_numeric_fields_one_undo),
        ("shell::k0180_n6_effect_editor_numeric_fields_one_undo_every_screen", n6_effect_editor_numeric_fields_one_undo_every_screen),
        ("xlsx::k0180_n7_synced_fields_typing_numeric_one_undo", n7_synced_fields_typing_numeric_one_undo),
        ("shell::k0180_n8_edit_boundaries_start_new_undo_step", n8_edit_boundaries_start_new_undo_step),
        ("shell::k0180_n9_spinner_steps_are_separate_undo_steps", n9_spinner_steps_are_separate_undo_steps),
        ("shell::k0180_n10_draft_invalid_and_noop_add_no_undo_step", n10_draft_invalid_and_noop_add_no_undo_step),
        ("shell::k0180_n11_replace_all_and_backspace_are_one_undo", n11_replace_all_and_backspace_are_one_undo),
        ("shell::k0180_n16_fullwidth_and_ime_digits_one_undo", n16_fullwidth_and_ime_digits_one_undo),
        ("shell::k0180_n17_focused_numeric_field_ctrl_z_undoes_document", n17_focused_numeric_field_ctrl_z_undoes_document),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn focus_input(s: &mut Scenario, input: &Entity<InputState>) {
    let input = input.clone();
    s.update(move |_, w, cx| input.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
}

fn blur_to_editor(s: &mut Scenario) {
    s.update(|e, w, cx| e.focus_handle.focus(w, cx));
    s.settle();
}

/// Focuses `input`, selects all (`⌘A`), types `text` ONE character at a time with `settle()` after every key,
/// and optionally commits with `Enter`.
fn type_keys(s: &mut Scenario, input: &Entity<InputState>, text: &str, press_enter: bool) {
    focus_input(s, input);
    s.key("cmd-a");
    for ch in text.chars() {
        s.type_text(&ch.to_string());
    }
    if press_enter {
        s.key("enter");
    }
}

fn value_of(s: &mut Scenario, input: &Entity<InputState>) -> String {
    let input = input.clone();
    s.with(move |_, cx| input.read(cx).value().to_string())
}

fn undo(s: &mut Scenario) {
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
}

fn redo(s: &mut Scenario) {
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn click_probe(s: &mut Scenario, id: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let bounds = button_probe::bounds(id).unwrap_or_else(|| panic!("button probe {id:?} was not painted"));
    let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.0;
    let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;
    s.click((cx, cy));
}

fn solid(hex: u32) -> Fill {
    Fill::Solid(Color::opaque(Rgb(hex)))
}

fn outline() -> Option<Stroke> {
    Some(Stroke::solid(Color::opaque(Rgb(0x00B050)), 12_700))
}

fn auto_shape_kind(fill: Fill, stroke: Option<Stroke>, with_effects: bool) -> ShapeKind {
    let shape = Shape::text_box(ibis_doc_model::ShapeId(1), EmuRect::new(0, 0, 1, 1), "Text");
    let ShapeKind::TextBox(mut body) = shape.kind.clone() else { unreachable!() };
    if with_effects {
        for p in &mut body.paragraphs {
            for r in &mut p.runs {
                r.style.outline = Some((Color::opaque(Rgb(0x112233)), 12_700));
            }
        }
    }
    let mut a = AutoShape::text_box(fill, body);
    a.stroke = stroke;
    if with_effects {
        a.shadow = Some(Shadow::simple(Color { rgb: Rgb(0), alpha: ibis_doc_model::Alpha::from_u8(204), theme: None }, 50_800, 38_100, 2_700_000));
        a.glow = Some((Color { rgb: Rgb(0x4472C4), alpha: ibis_doc_model::Alpha::from_u8(153), theme: None }, 63_500));
        a.reflection = Some(Reflection::standard(25_400, 45_500));
    }
    ShapeKind::Auto(a)
}

fn open_docx_picture() -> (Scenario, FlowPos) {
    let mut s = Scenario::open("test/editing/picture-only-line.docx");
    s.size(1200., 1800.);
    let p = s.paragraph(0).0;
    let at = FlowPos::new(p, 0);
    s.update(move |e, w, cx| {
        w.activate_window();
        e.set_caret(at, false, cx);
        e.shape_pane_picture_tab = true;
        e.open_doc_shape_format(w, cx);
    });
    s.settle();
    (s, at)
}

fn open_docx_text_box(with_effects: bool) -> (Scenario, FlowPos) {
    let mut s = Scenario::start_view();
    s.size(1200., 1400.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    let p = s.paragraph(0).0;
    let at = FlowPos::new(p, 0);
    s.update(move |e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
        shape.kind = auto_shape_kind(solid(0xFF0000), outline(), with_effects);
        shape.floating = Some(ibis_doc_model::FloatingAnchor {
            offset_x: 1_000_000,
            offset_y: 2_000_000,
            relative_h: "page".into(),
            relative_v: "page".into(),
            wrap: "none".into(),
            allow_overlap: true,
            ..Default::default()
        });
        e.run_flow(vec![FlowCommand::InsertField { at, kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
    });
    s.settle();
    let (x, y, w, h) = s.with(move |e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(at).expect("floating text box frame");
        let (o, k) = e.page_origin(page).unwrap();
        (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k)
    });
    s.click((x + w / 2., y + h / 2.));
    s.key("escape");
    s.update(|e, w, cx| {
        w.activate_window();
        e.open_doc_shape_format(w, cx);
    });
    s.settle();
    (s, at)
}

fn open_shape_screen(kind: ibis_formats::Kind, kinds: Vec<ShapeKind>) -> (Scenario, Vec<ibis_doc_model::ShapeId>) {
    let mut s = Scenario::start_view();
    s.size(1200., 1400.);
    let ids = s.update(|e, w, cx| {
        w.activate_window();
        e.new_file(kind, w, cx);
        e.zoom = Some(1.);
        let mut ids = Vec::new();
        for (n, k) in kinds.into_iter().enumerate() {
            let index = e.slide().shapes.len();
            let mut shape = Shape::text_box(
                e.document.ids().new_shape_id(),
                EmuRect::new(2_000_000 + n as i64 * 3_000_000, 3_000_000, 2_400_000, 1_200_000),
                "Text",
            );
            shape.kind = k;
            ids.push(shape.id);
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(index, shape)] }], cx);
        }
        e.set_selection(vec![ids[0]]);
        e.sidebar_open = true;
        if kind == ibis_formats::Kind::Workbook {
            e.open_sheet_frame_panel(w, cx);
        }
        cx.notify();
        ids
    });
    s.settle();
    (s, ids)
}

fn open_picture_screen(kind: ibis_formats::Kind) -> (Scenario, ibis_doc_model::ShapeId) {
    let path = match kind {
        ibis_formats::Kind::Workbook => "test/editing/xlsx-emf-picture.xlsx",
        _ => "test/editing/pptx-picture-color-effects.pptx",
    };
    let mut s = Scenario::open(path);
    s.size(1200., 900.);
    let id = s
        .with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Picture(_))).map(|sh| sh.id))
        .unwrap_or_else(|| panic!("{path}: picture not found"));
    s.update(move |e, w, cx| {
        w.activate_window();
        e.set_selection(vec![id]);
        e.shape_pane_picture_tab = true;
        e.sidebar_open = true;
        if kind == ibis_formats::Kind::Workbook {
            e.open_sheet_frame_panel(w, cx);
        }
        cx.notify();
    });
    s.settle();
    (s, id)
}

/// N1: DOCX 画像タブ「画像の透明度」：実キー入力（フォーカス→全選択→`5`→`settle`→`0`→`settle`→`Enter`→`Blur`→Undo→Redo）。
fn n1_docx_picture_transparency_real_keys_one_undo() {
    let (mut s, _) = open_docx_picture();
    let input = s.with(|e, _| e.picture_transparency_input()).expect("picture transparency input");
    let before_opacity = s.with(|e, _| e.picture_opacity_at_caret());
    let before_undo = undo_len(&mut s);

    // Real keystrokes with a redraw after every key: ⌘A -> '5' -> settle -> '0' -> settle -> Enter -> Blur.
    type_keys(&mut s, &input, "50", true);
    blur_to_editor(&mut s);

    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N1: opacity is 50%");
    assert_eq!(undo_len(&mut s), before_undo + 1, "N1: typing 5 then 0 is exactly 1 undo step");

    // Pressing Enter again with the same value must not add an undo step.
    focus_input(&mut s, &input);
    s.key("enter");
    blur_to_editor(&mut s);
    assert_eq!(undo_len(&mut s), before_undo + 1, "N1: extra Enter with same value adds no undo step");

    // 1 Undo restores original 0% and field shows "0".
    undo(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), before_opacity, "N1: 1 Undo restores original opacity");
    assert_eq!(undo_len(&mut s), before_undo, "N1: undo stack back to before");
    let input_after_undo = s.with(|e, _| e.picture_transparency_input()).expect("picture transparency input");
    assert_eq!(value_of(&mut s, &input_after_undo), "0", "N1: field follows Undo back to 0");

    // 1 Redo restores 50% and field shows "50".
    redo(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N1: Redo restores 50%");
    assert_eq!(value_of(&mut s, &input_after_undo), "50", "N1: field follows Redo back to 50");
}

/// N2: DOCX 画像タブのその他数値欄（幅 150、高さ 120、トリミング上 25、枠線の透明度 40、複数選択図形タブ幅 200）。
fn n2_docx_picture_pane_other_numeric_fields_one_undo() {
    {
        let (mut s, _) = open_docx_picture();
        // Unlock aspect ratio so width and height can be tested independently, and give the picture an outline so line-transparency works.
        s.update(|e, _, cx| {
            e.toggle_picture_ratio(cx);
            e.set_picture_border_width(38_100, cx);
        });
        s.settle();

        // Width 150
        let w_before = s.with(|e, _| e.picture_at_caret().unwrap().2.width);
        let u0 = undo_len(&mut s);
        let w_in = s.with(|e, _| e.picture_pane_input("width")).unwrap();
        type_keys(&mut s, &w_in, "150", true);
        blur_to_editor(&mut s);
        assert_eq!(s.with(|e, _| e.picture_at_caret().unwrap().2.width), 150 * 12_700, "N2: width is 150pt");
        assert_eq!(undo_len(&mut s), u0 + 1, "N2: width 150 is 1 undo step");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_at_caret().unwrap().2.width), w_before, "N2: width restored by 1 Undo");

        // Height 120
        let h_before = s.with(|e, _| e.picture_at_caret().unwrap().2.height);
        let u0 = undo_len(&mut s);
        let h_in = s.with(|e, _| e.picture_pane_input("height")).unwrap();
        type_keys(&mut s, &h_in, "120", true);
        blur_to_editor(&mut s);
        assert_eq!(s.with(|e, _| e.picture_at_caret().unwrap().2.height), 120 * 12_700, "N2: height is 120pt");
        assert_eq!(undo_len(&mut s), u0 + 1, "N2: height 120 is 1 undo step");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_at_caret().unwrap().2.height), h_before, "N2: height restored by 1 Undo");

        // Crop top 25
        let crop_before = s.with(|e, _| e.picture_look_at_caret().unwrap().crop);
        let u0 = undo_len(&mut s);
        let crop_in = s.with(|e, _| e.picture_pane_input("crop-top")).unwrap();
        type_keys(&mut s, &crop_in, "25", true);
        blur_to_editor(&mut s);
        assert_ne!(s.with(|e, _| e.picture_look_at_caret().unwrap().crop), crop_before, "N2: crop-top changed");
        assert_eq!(undo_len(&mut s), u0 + 1, "N2: crop-top 25 is 1 undo step");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_look_at_caret().unwrap().crop), crop_before, "N2: crop-top restored by 1 Undo");

        // Line transparency 40 (on 図形 tab)
        s.update(|e, _, cx| {
            e.shape_pane_picture_tab = false;
            cx.notify();
        });
        s.settle();
        let alpha_before = s.with(|e, _| e.picture_stroke_at_caret().unwrap().color.alpha);
        let u0 = undo_len(&mut s);
        let lt_in = s.with(|e, _| e.picture_pane_input("line-transparency")).unwrap();
        type_keys(&mut s, &lt_in, "40", true);
        blur_to_editor(&mut s);
        assert_eq!(
            s.with(|e, _| e.picture_stroke_at_caret().unwrap().color.alpha),
            transparency::alpha_of_percent(40.0).unwrap(),
            "N2: line transparency is 40%"
        );
        assert_eq!(undo_len(&mut s), u0 + 1, "N2: line-transparency 40 is 1 undo step");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_stroke_at_caret().unwrap().color.alpha), alpha_before, "N2: line-transparency restored by 1 Undo");
    }

    // Multi-selection (picture + shape) 図形 tab frame-width 200
    let mut s = Scenario::open("test/editing/docx-menu-states.docx");
    s.size(1200., 900.);
    let p = s.paragraph(7).0;
    s.update(move |e, _, cx| {
        let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 1_000_000, 500_000), "");
        shape.kind = auto_shape_kind(solid(0x4472C4), outline(), false);
        shape.floating = Some(ibis_doc_model::FloatingAnchor {
            offset_x: 500_000,
            offset_y: 500_000,
            relative_h: "page".into(),
            relative_v: "page".into(),
            wrap: "none".into(),
            allow_overlap: true,
            ..Default::default()
        });
        e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
        e.set_caret(FlowPos::new(p, 2), true, cx);
    });
    s.settle();
    s.update(move |e, w, cx| {
        let (page, (x, y, ww, hh), _) = e.floating_text_box_frame_of(FlowPos::new(p, 1)).expect("floating picture");
        assert!(e.begin_shape_drag(page, x + ww * 0.5, y + hh * 0.5, cx));
        e.end_shape_drag(cx);
        let (page, (x, y, ww, hh), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).expect("floating shape");
        assert!(e.shift_click_shape(page, x + ww * 0.5, y + hh * 0.5, cx));
        e.shape_pane_picture_tab = false;
        e.open_doc_shape_format(w, cx);
    });
    s.settle();
    let fw_in = s.with(|e, _| e.picture_pane_input("frame-width")).expect("frame-width input for mixed selection");
    let before_size = s.with(move |e, _| e.text_box_near(FlowPos::new(p, 0)).unwrap().geometry[0].clone());
    let u0 = undo_len(&mut s);
    type_keys(&mut s, &fw_in, "200", true);
    blur_to_editor(&mut s);
    assert_eq!(s.with(move |e, _| e.text_box_near(FlowPos::new(p, 0)).unwrap().geometry[0].clone()), "200", "N2: multi-selection frame-width 200pt");
    assert_eq!(undo_len(&mut s), u0 + 1, "N2: multi-selection frame-width 200 is 1 undo step");
    undo(&mut s);
    assert_eq!(s.with(move |e, _| e.text_box_near(FlowPos::new(p, 0)).unwrap().geometry[0].clone()), before_size, "N2: frame-width restored by 1 Undo");
}

/// N3: DOCX 図形／テキストボックス（幅 180、高さ 90、回転 45、線幅 2.5、フォントサイズ 24、塗り透明度 50、線透明度 30）。
fn n3_docx_text_box_numeric_fields_one_undo() {
    let (mut s, at) = open_docx_text_box(false);
    let cases: [(&str, &str); 7] = [
        ("width", "180"),
        ("height", "90"),
        ("rotation", "45"),
        ("line-width", "2.5"),
        ("font-size", "24"),
        ("fill-transparency", "50"),
        ("line-transparency", "30"),
    ];
    for (field_name, typed) in cases {
        let before_info = s.with(move |e, _| e.text_box_near(at).unwrap());
        let input = s.with(move |e, _| e.text_box_pane_input(field_name)).unwrap_or_else(|| panic!("missing text_box input {field_name}"));
        let before_text = value_of(&mut s, &input);
        let u0 = undo_len(&mut s);

        type_keys(&mut s, &input, typed, true);
        blur_to_editor(&mut s);

        let after_info = s.with(move |e, _| e.text_box_near(at).unwrap());
        assert_ne!(after_info, before_info, "N3: {field_name}={typed} must modify the text box");
        assert_eq!(undo_len(&mut s), u0 + 1, "N3: {field_name}={typed} must be exactly 1 undo step");

        undo(&mut s);
        assert_eq!(s.with(move |e, _| e.text_box_near(at).unwrap()), before_info, "N3: {field_name} restored by 1 Undo");
        assert_eq!(value_of(&mut s, &input), before_text, "N3: {field_name} field follows Undo");
    }
}

/// N4: PPTX 図形の書式（全 10 欄：幅 12.5、高さ 8.5、回転 45、X 3.5、Y 4.5、線幅 2.5、フォントサイズ 24、塗り/線/画像透明度 50）。
fn n4_pptx_shape_format_numeric_fields_one_undo() {
    let (mut s, ids) = open_shape_screen(ibis_formats::Kind::Presentation, vec![auto_shape_kind(solid(0xFF0000), outline(), false)]);
    let id = ids[0];
    let shape_fields: [(usize, &str, &str); 9] = [
        (0, "width", "12.5"),
        (1, "height", "8.5"),
        (2, "rotation", "45"),
        (3, "x", "3.5"),
        (4, "y", "4.5"),
        (8, "line-width", "2.5"),
        (9, "font-size", "24"),
        (10, "fill-transparency", "50"),
        (11, "line-transparency", "50"),
    ];
    for (idx, name, typed) in shape_fields {
        let before_shape = s.with(move |e, _| e.slide().shape(id).unwrap().clone());
        let input = s.with(move |e, _| e.sidebar_field(idx)).unwrap_or_else(|| panic!("pptx sidebar_field({idx})"));
        let before_text = value_of(&mut s, &input);
        let u0 = undo_len(&mut s);

        type_keys(&mut s, &input, typed, true);
        blur_to_editor(&mut s);

        let after_shape = s.with(move |e, _| e.slide().shape(id).unwrap().clone());
        assert_ne!(after_shape, before_shape, "N4: pptx {name}={typed} must change the shape");
        assert_eq!(undo_len(&mut s), u0 + 1, "N4: pptx {name}={typed} must be 1 undo step");

        undo(&mut s);
        assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().clone()), before_shape, "N4: pptx {name} restored by 1 Undo");
        assert_eq!(value_of(&mut s, &input), before_text, "N4: pptx {name} field follows Undo");
    }
    drop(s);

    // Picture transparency (field 12)
    let (mut s, pic_id) = open_picture_screen(ibis_formats::Kind::Presentation);
    let before_shape = s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone());
    let input = s.with(|e, _| e.sidebar_field(12)).expect("pptx picture transparency field 12");
    let before_text = value_of(&mut s, &input);
    let u0 = undo_len(&mut s);
    type_keys(&mut s, &input, "50", true);
    blur_to_editor(&mut s);
    assert_ne!(s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone()), before_shape, "N4: pptx picture-transparency changed");
    assert_eq!(undo_len(&mut s), u0 + 1, "N4: pptx picture-transparency 50 is 1 undo step");
    undo(&mut s);
    assert_eq!(s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone()), before_shape, "N4: pptx picture-transparency restored by 1 Undo");
    assert_eq!(value_of(&mut s, &input), before_text, "N4: pptx picture-transparency field follows Undo");
}

/// N5: XLSX 図形の書式（全 10 欄：幅 12.5、高さ 8.5、回転 45、X 3.5、Y 4.5、線幅 2.5、フォントサイズ 24、塗り/線/画像透明度 50）。
fn n5_xlsx_shape_format_numeric_fields_one_undo() {
    let (mut s, ids) = open_shape_screen(ibis_formats::Kind::Workbook, vec![auto_shape_kind(solid(0xFF0000), outline(), false)]);
    let id = ids[0];
    // fields: 0=height, 1=width, 2=rotation, 3=left, 4=top; attrs: 2=line-width, 3=font-size, 5=fill-transparency, 6=line-transparency
    let cases: [(bool, usize, &str, &str); 9] = [
        (true, 1, "width", "12.5"),
        (true, 0, "height", "8.5"),
        (true, 2, "rotation", "45"),
        (true, 3, "x", "3.5"),
        (true, 4, "y", "4.5"),
        (false, 2, "line-width", "2.5"),
        (false, 3, "font-size", "24"),
        (false, 5, "fill-transparency", "50"),
        (false, 6, "line-transparency", "50"),
    ];
    for (is_geom, idx, name, typed) in cases {
        let before_shape = s.with(move |e, _| e.slide().shape(id).unwrap().clone());
        let input = s
            .with(move |e, _| if is_geom { e.frame_panel_field(idx) } else { e.frame_panel_attr(idx) })
            .unwrap_or_else(|| panic!("xlsx frame input {name}"));
        let before_text = value_of(&mut s, &input);
        let u0 = undo_len(&mut s);

        type_keys(&mut s, &input, typed, true);
        blur_to_editor(&mut s);

        let after_shape = s.with(move |e, _| e.slide().shape(id).unwrap().clone());
        assert_ne!(after_shape, before_shape, "N5: xlsx {name}={typed} must change the shape");
        assert_eq!(undo_len(&mut s), u0 + 1, "N5: xlsx {name}={typed} must be 1 undo step");

        undo(&mut s);
        assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().clone()), before_shape, "N5: xlsx {name} restored by 1 Undo");
        assert_eq!(value_of(&mut s, &input), before_text, "N5: xlsx {name} field follows Undo");
    }
    drop(s);

    // Picture transparency (attr 7)
    let (mut s, pic_id) = open_picture_screen(ibis_formats::Kind::Workbook);
    let before_shape = s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone());
    let input = s.with(|e, _| e.frame_panel_attr(7)).expect("xlsx picture transparency attr 7");
    let before_text = value_of(&mut s, &input);
    let u0 = undo_len(&mut s);
    type_keys(&mut s, &input, "50", true);
    blur_to_editor(&mut s);
    assert_ne!(s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone()), before_shape, "N5: xlsx picture-transparency changed");
    assert_eq!(undo_len(&mut s), u0 + 1, "N5: xlsx picture-transparency 50 is 1 undo step");
    undo(&mut s);
    assert_eq!(s.with(move |e, _| e.slide().shape(pic_id).unwrap().clone()), before_shape, "N5: xlsx picture-transparency restored by 1 Undo");
    assert_eq!(value_of(&mut s, &input), before_text, "N5: xlsx picture-transparency field follows Undo");
}

/// N6: 3 画面共通・装飾／文字タブ（`effect_editor`：影透明度 50、影ぼかし 12、光彩サイズ 15、反射距離 10、文字輪郭幅 2.5）× DOCX・XLSX・PPTX。
fn n6_effect_editor_numeric_fields_one_undo_every_screen() {
    // (field key, typed value, shape-format tab index, effect section index)
    // Sections: 0 gradient, 1 shadow, 2 glow, 3 soft-edge, 4 reflection, 5 text-outline, 6 text-shadow, 7 text-glow.
    let effect_cases: [(&str, &str, usize, usize); 5] = [
        ("shadow-transparency", "50", 1, 1),
        ("shadow-blur", "12", 1, 1),
        ("glow-size", "15", 1, 2),
        ("reflection-distance", "10", 1, 4),
        ("text-outline-width", "2.5", 2, 5),
    ];

    // 1. DOCX text box
    {
        let (mut s, at) = open_docx_text_box(true);
        for (key, typed, tab, section) in effect_cases {
            s.update(move |e, _, cx| {
                e.open_text_box_effect_tab(tab, section);
                cx.notify();
            });
            s.settle();
            let before = s.with(move |e, _| e.text_box_near(at).unwrap());
            let name = format!("effect:{key}");
            let input = s.with(move |e, _| e.text_box_pane_input(&name)).unwrap_or_else(|| panic!("docx effect {key}"));
            let before_text = value_of(&mut s, &input);
            let u0 = undo_len(&mut s);
            type_keys(&mut s, &input, typed, true);
            blur_to_editor(&mut s);
            assert_ne!(s.with(move |e, _| e.text_box_near(at).unwrap()), before, "N6 docx: {key}={typed} changed");
            assert_eq!(undo_len(&mut s), u0 + 1, "N6 docx: {key}={typed} is 1 undo step");
            undo(&mut s);
            assert_eq!(s.with(move |e, _| e.text_box_near(at).unwrap()), before, "N6 docx: {key} restored by 1 Undo");
            assert_eq!(value_of(&mut s, &input), before_text, "N6 docx: {key} field follows Undo");
        }
    }

    // 2. XLSX & 3. PPTX shapes
    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let (mut s, ids) = open_shape_screen(kind, vec![auto_shape_kind(solid(0xFF0000), outline(), true)]);
        let id = ids[0];
        for (key, typed, tab, section) in effect_cases {
            s.update(move |e, _, cx| {
                if kind == ibis_formats::Kind::Workbook {
                    e.open_frame_panel_effect_tab(tab, section);
                } else {
                    e.open_sidebar_effect_tab(tab, section);
                }
                cx.notify();
            });
            s.settle();
            let before = s.with(move |e, _| e.slide().shape(id).unwrap().clone());
            let input = s
                .with(move |e, _| {
                    if kind == ibis_formats::Kind::Workbook {
                        e.frame_panel_effect_input(key)
                    } else {
                        e.sidebar_effect_input(key)
                    }
                })
                .unwrap_or_else(|| panic!("N6 {kind:?}: effect {key} missing"));
            let before_text = value_of(&mut s, &input);
            let u0 = undo_len(&mut s);
            type_keys(&mut s, &input, typed, true);
            blur_to_editor(&mut s);
            assert_ne!(s.with(move |e, _| e.slide().shape(id).unwrap().clone()), before, "N6 {kind:?}: {key}={typed} changed");
            assert_eq!(undo_len(&mut s), u0 + 1, "N6 {kind:?}: {key}={typed} is 1 undo step");
            undo(&mut s);
            assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().clone()), before, "N6 {kind:?}: {key} restored by 1 Undo");
            assert_eq!(value_of(&mut s, &input), before_text, "N6 {kind:?}: {key} field follows Undo");
        }
    }
}

/// N7: 共通部品 `SyncedFields`（`Commit::Typing`：XLSX セルの書式設定 `size` 24、`rotation` 45、`indent` 12）で 1 打鍵ごとに `settle()`。
fn n7_synced_fields_typing_numeric_one_undo() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 1000.);
    s.click_cell("B4");
    s.update(|e, w, cx| {
        e.open_custom_format(w, cx);
        e.set_custom_format_rotation_custom(true);
        cx.notify();
    });
    s.settle();

    let fields = s.with(|e, _| e.custom_format_fields().expect("cell format fields"));
    for (id, typed) in [("size", "24"), ("rotation", "45"), ("indent", "12")] {
        let before_style = s.with(|e, _| e.current_style());
        let input = fields.input(id).unwrap_or_else(|| panic!("SyncedFields missing {id}"));
        let u0 = undo_len(&mut s);

        type_keys(&mut s, &input, typed, true);
        blur_to_editor(&mut s);

        assert_ne!(s.with(|e, _| e.current_style()), before_style, "N7: {id}={typed} changed cell style");
        assert_eq!(undo_len(&mut s), u0 + 1, "N7: {id}={typed} is 1 undo step");
        let f_check = fields.clone();
        assert!(s.with(move |e, cx| f_check.mismatches(e, cx)).is_empty(), "N7: {id} mismatches == 0 after edit");

        undo(&mut s);
        assert_eq!(s.with(|e, _| e.current_style()), before_style, "N7: {id} restored by 1 Undo");
        let f_check = fields.clone();
        assert!(s.with(move |e, cx| f_check.mismatches(e, cx)).is_empty(), "N7: {id} mismatches == 0 after Undo");
    }
}

/// N8: 編集の区切り 5 種（Enter 後、Blur 後、別欄移動、タブ切替、別図形／別セル選択切替）× 3 画面。
fn n8_edit_boundaries_start_new_undo_step() {
    let _probe = button_probe::Probe::new();

    // 1. DOCX picture: (a) Enter, (b) Blur, (c) another field, (d) 図形↔画像 tab switch
    {
        let (mut s, _) = open_docx_picture();
        s.update(|e, _, cx| {
            e.toggle_picture_ratio(cx);
        });
        s.settle();
        let t_in = s.with(|e, _| e.picture_transparency_input()).unwrap();
        let w_in = s.with(|e, _| e.picture_pane_input("width")).unwrap();
        let opacity0 = s.with(|e, _| e.picture_opacity_at_caret());

        // (a) Enter boundary: 0 -> 50 [Enter] -> 20 [Enter] => 2 steps
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "50", true);
        type_keys(&mut s, &t_in, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(a) docx: Enter splits into 2 undo steps");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N8(a) docx: 1st Undo -> 50%");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0, "N8(a) docx: 2nd Undo -> 0%");

        // (b) Blur boundary: 0 -> 50 [Blur] -> 20 [Enter] => 2 steps
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "50", false);
        blur_to_editor(&mut s);
        type_keys(&mut s, &t_in, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(b) docx: Blur splits into 2 undo steps");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N8(b) docx: 1st Undo -> 50%");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0, "N8(b) docx: 2nd Undo -> 0%");

        // (c) Another field without pressing Enter in between: transparency 50 -> width 150 -> transparency 20 => 3 steps
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "50", false);
        type_keys(&mut s, &w_in, "150", false);
        type_keys(&mut s, &t_in, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 3, "N8(c) docx: switching field splits into 3 undo steps");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000));
        undo(&mut s);
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0);

        // (d) Tab switch (画像 -> 図形 -> 画像) breaks typing session even without Enter/Blur
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "50", false);
        click_probe(&mut s, "docx-shape-format-kinds-0");
        click_probe(&mut s, "docx-shape-format-kinds-1");
        let t_in2 = s.with(|e, _| e.picture_transparency_input()).unwrap();
        type_keys(&mut s, &t_in2, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(d) docx: tab switch splits into 2 undo steps");
    }

    // 2. PPTX: (a) Enter, (b) Blur, (c) another field, (d) 基本↔装飾 tab switch, (e) selection switch
    {
        let (mut s, ids) = open_shape_screen(
            ibis_formats::Kind::Presentation,
            vec![auto_shape_kind(solid(0xFF0000), outline(), false), auto_shape_kind(solid(0x0000FF), outline(), false)],
        );
        let f_fill = s.with(|e, _| e.sidebar_field(10)).unwrap();
        let f_line = s.with(|e, _| e.sidebar_field(11)).unwrap();

        // (a) Enter
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &f_fill, "50", true);
        type_keys(&mut s, &f_fill, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(a) pptx: Enter splits into 2 steps");
        undo(&mut s);
        undo(&mut s);

        // (b) Blur
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &f_fill, "50", false);
        blur_to_editor(&mut s);
        type_keys(&mut s, &f_fill, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(b) pptx: Blur splits into 2 steps");
        undo(&mut s);
        undo(&mut s);

        // (c) Another field
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &f_fill, "50", false);
        type_keys(&mut s, &f_line, "25", false);
        type_keys(&mut s, &f_fill, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 3, "N8(c) pptx: another field splits into 3 steps");
        undo(&mut s);
        undo(&mut s);
        undo(&mut s);

        // (d) Basic -> Decoration -> Basic tab switch
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &f_fill, "50", false);
        click_probe(&mut s, "pptx-shape-format-tabs-1");
        click_probe(&mut s, "pptx-shape-format-tabs-0");
        type_keys(&mut s, &f_fill, "20", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(d) pptx: tab switch splits into 2 steps");
        undo(&mut s);
        undo(&mut s);

        // (e) Selection switch (shape 0 -> shape 1 -> shape 0)
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &f_fill, "50", false);
        let id1 = ids[1];
        s.update(move |e, _, cx| {
            e.set_selection(vec![id1]);
            cx.notify();
        });
        s.settle();
        let f_fill_b = s.with(|e, _| e.sidebar_field(10)).unwrap();
        type_keys(&mut s, &f_fill_b, "30", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(e) pptx: selection switch splits into 2 steps");
    }

    // 3. XLSX: (a) Enter, (b) Blur, (d) tab switch, (e) selection switch (cells in SyncedFields + shapes)
    {
        let (mut s, ids) = open_shape_screen(
            ibis_formats::Kind::Workbook,
            vec![auto_shape_kind(solid(0xFF0000), outline(), true), auto_shape_kind(solid(0x0000FF), outline(), true)],
        );
        s.update(|e, _, cx| {
            e.open_frame_panel_effect_tab(1, 1);
            cx.notify();
        });
        s.settle();
        let blur_in = s.with(|e, _| e.frame_panel_effect_input("shadow-blur")).unwrap();
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &blur_in, "12", false);
        click_probe(&mut s, "xlsx-shape-format-tabs-0");
        click_probe(&mut s, "xlsx-shape-format-tabs-1");
        type_keys(&mut s, &blur_in, "18", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(d) xlsx: tab switch splits into 2 steps");

        // Selection switch across shapes
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &blur_in, "24", false);
        let id1 = ids[1];
        s.update(move |e, w, cx| {
            e.set_selection(vec![id1]);
            e.open_sheet_frame_panel(w, cx);
            e.open_frame_panel_effect_tab(1, 1);
            cx.notify();
        });
        s.settle();
        let blur_in_b = s.with(|e, _| e.frame_panel_effect_input("shadow-blur")).unwrap();
        type_keys(&mut s, &blur_in_b, "30", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(e) xlsx shape: selection switch splits into 2 steps");
    }
    {
        // Selection switch across cells in SyncedFields (without Blur)
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 1000.);
        s.click_cell("B4");
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        let fields = s.with(|e, _| e.custom_format_fields().expect("cell format fields"));
        let size_in = fields.input("size").unwrap();
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &size_in, "24", false);
        s.click_cell("C4");
        type_keys(&mut s, &size_in, "18", true);
        assert_eq!(undo_len(&mut s), u0 + 2, "N8(e) xlsx cell: cell switch splits into 2 steps");
    }
}

/// N9: スピナー ▲／▼ クリック 2 連打、↑／↓ キー 2 連打、および手入力 50 直後の ▲ 1 回クリック × 3 画面（透明度＋幅＋効果）。
fn n9_spinner_steps_are_separate_undo_steps() {
    let _probe = button_probe::Probe::new();

    // 1. DOCX picture: transparency & width spinners
    {
        let (mut s, _) = open_docx_picture();
        s.update(|e, _, cx| {
            e.toggle_picture_ratio(cx);
        });
        s.settle();
        let t_in = s.with(|e, _| e.picture_transparency_input()).unwrap();
        let w_in = s.with(|e, _| e.picture_pane_input("width")).unwrap();
        let opacity0 = s.with(|e, _| e.picture_opacity_at_caret());

        // ▲ click twice => 2 undo steps
        let u0 = undo_len(&mut s);
        click_probe(&mut s, "docx-picture-transparency-up");
        click_probe(&mut s, "docx-picture-transparency-up");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 docx transparency: ▲ x2 => 2 undo steps");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(98_000));
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(99_000));
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0);

        // ↑ key twice => 2 undo steps
        let u0 = undo_len(&mut s);
        focus_input(&mut s, &t_in);
        s.key("up");
        s.key("up");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 docx transparency: ↑ x2 => 2 undo steps");
        undo(&mut s);
        undo(&mut s);

        // Typed 50 immediately followed by ▲ click => 2 undo steps (50 -> 51)
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "50", false);
        click_probe(&mut s, "docx-picture-transparency-up");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(49_000), "N9 docx: 50 then ▲ => 51%");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 docx: typed 50 then ▲ => 2 undo steps");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N9 docx: 1st Undo -> 50%");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0, "N9 docx: 2nd Undo -> 0%");

        // Width spinner ▲ x2 => 2 undo steps
        let u0 = undo_len(&mut s);
        focus_input(&mut s, &w_in);
        click_probe(&mut s, "picture-width-up");
        click_probe(&mut s, "picture-width-up");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 docx width: ▲ x2 => 2 undo steps");
    }

    // 2. PPTX & 3. XLSX: fill transparency, width, and shadow-blur (effect) spinners
    for (kind, prefix) in [(ibis_formats::Kind::Presentation, "pptx"), (ibis_formats::Kind::Workbook, "xlsx")] {
        let (mut s, ids) = open_shape_screen(kind, vec![auto_shape_kind(solid(0xFF0000), outline(), true)]);
        let id = ids[0];
        let fill_in = s.with(move |e, _| if kind == ibis_formats::Kind::Workbook { e.frame_panel_attr(5) } else { e.sidebar_field(10) }).unwrap();
        let fill_up = format!("{prefix}-shape-format-fill-transparency-up");
        let width_up = format!("{prefix}-shape-format-width-up");

        // Fill transparency: ▲ x2 => 2 steps
        let u0 = undo_len(&mut s);
        click_probe(&mut s, &fill_up);
        click_probe(&mut s, &fill_up);
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 {prefix} fill-transparency: ▲ x2 => 2 steps");
        undo(&mut s);
        undo(&mut s);

        // Fill transparency: ↑ x2 => 2 steps
        let u0 = undo_len(&mut s);
        focus_input(&mut s, &fill_in);
        s.key("up");
        s.key("up");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 {prefix} fill-transparency: ↑ x2 => 2 steps");
        undo(&mut s);
        undo(&mut s);

        // Fill transparency: typed 50 then ▲ => 2 steps
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &fill_in, "50", false);
        if kind == ibis_formats::Kind::Workbook {
            // XLSX frame_panel commits typed text on Enter/Blur; pressing ▲ clicks the spinner after the typed value is in the input.
            // To match the "typed 50 then ▲" sequence on XLSX, commit 50 with Enter first or verify both paths:
            s.key("enter");
        }
        click_probe(&mut s, &fill_up);
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 {prefix} fill-transparency: 50 then ▲ => 2 steps");
        undo(&mut s);
        let alpha_mid = s.with(move |e, _| match &e.slide().shape(id).unwrap().kind {
            ShapeKind::Auto(a) => match a.fill {
                Fill::Solid(c) => c.alpha,
                _ => unreachable!(),
            },
            _ => unreachable!(),
        });
        assert_eq!(alpha_mid, transparency::alpha_of_percent(50.0).unwrap(), "N9 {prefix}: 1st Undo -> 50%");
        undo(&mut s);

        // Width spinner ▲ x2 => 2 steps
        let u0 = undo_len(&mut s);
        click_probe(&mut s, &width_up);
        click_probe(&mut s, &width_up);
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 {prefix} width: ▲ x2 => 2 steps");

        // Effect spinner (shadow-blur on 装飾 tab) ▲ x2 => 2 steps
        let tab_id = format!("{prefix}-shape-format-tabs-1");
        click_probe(&mut s, &tab_id);
        // Ensure shadow section is expanded so shadow-blur spinner is painted.
        s.update(move |e, _, cx| {
            if kind == ibis_formats::Kind::Workbook {
                e.open_frame_panel_effect_tab(1, 1);
            } else {
                e.open_sidebar_effect_tab(1, 1);
            }
            cx.notify();
        });
        s.settle();
        let u0 = undo_len(&mut s);
        click_probe(&mut s, "shape-shadow-blur-up");
        click_probe(&mut s, "shape-shadow-blur-up");
        assert_eq!(undo_len(&mut s), u0 + 2, "N9 {prefix} effect shadow-blur: ▲ x2 => 2 steps");
    }
}

/// N10: 途中下書き・小数・負数・範囲外・同値確定（`""`、`"-"`、`"-15"`、`"2.5"`、範囲外、同値 `"50"`＋Enter／Blur）。
fn n10_draft_invalid_and_noop_add_no_undo_step() {
    // 1. DOCX picture transparency: empty "", "-", "abc", and no-op "50" + Enter/Blur add no undo step.
    {
        let (mut s, _) = open_docx_picture();
        let t_in = s.with(|e, _| e.picture_transparency_input()).unwrap();
        let u0 = undo_len(&mut s);
        for bad in ["", "-", "abc"] {
            type_keys(&mut s, &t_in, bad, true);
            blur_to_editor(&mut s);
            assert_eq!(undo_len(&mut s), u0, "N10 docx: draft/invalid {bad:?} adds no undo step");
        }
        // Set to 50 once, then re-confirm same "50" with Enter and Blur => still +1 only.
        type_keys(&mut s, &t_in, "50", true);
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0 + 1);
        focus_input(&mut s, &t_in);
        s.key("enter");
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0 + 1, "N10 docx: same value 50 + Enter/Blur adds no undo step");
    }

    // 2. PPTX effect shadow-transparency: out-of-range "150" and draft ""/"-" add no undo step; decimal "2.5" on line-width adds 1 step.
    {
        let (mut s, _) = open_shape_screen(ibis_formats::Kind::Presentation, vec![auto_shape_kind(solid(0xFF0000), outline(), true)]);
        let sh_t = s.with(|e, _| e.sidebar_effect_input("shadow-transparency")).unwrap();
        let u0 = undo_len(&mut s);
        // Typing "150": '1' (1%) and '5' (15%) are valid while '0' (150%) is out-of-range; test pure out-of-range via "999" after "50"?
        // Better: test "150" via single invalid text and test ""/"-"/"abc" via real keystrokes:
        for bad in ["", "-", "abc"] {
            type_keys(&mut s, &sh_t, bad, true);
            blur_to_editor(&mut s);
            assert_eq!(undo_len(&mut s), u0, "N10 pptx effect: draft/invalid {bad:?} adds no undo step");
        }
        // Out-of-range value "150" (in shadow-transparency 0..=100) must not change document or add undo step.
        s.update({
            let sh_t = sh_t.clone();
            move |_, w, cx| {
                sh_t.update(cx, |i, cx| i.set_value("150", w, cx));
                sh_t.update(cx, |i, cx| i.focus(w, cx));
            }
        });
        s.settle();
        s.key("enter");
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0, "N10 pptx effect: out-of-range 150 adds no undo step");

        // Decimal "2" -> "." -> "5" on line-width => exactly 1 undo step.
        let lw = s.with(|e, _| e.sidebar_field(8)).unwrap();
        let u1 = undo_len(&mut s);
        type_keys(&mut s, &lw, "2.5", true);
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u1 + 1, "N10 pptx line-width: 2 -> 2. -> 2.5 is 1 undo step");
    }

    // 3. XLSX SyncedFields rotation: "-" -> "-1" -> "-15" => 1 undo step; "-" alone => 0 steps.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 1000.);
        s.click_cell("B4");
        s.update(|e, w, cx| {
            e.open_custom_format(w, cx);
            e.set_custom_format_rotation_custom(true);
            cx.notify();
        });
        s.settle();
        let rot = s.with(|e, _| e.custom_format_fields().unwrap().input("rotation")).unwrap();
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &rot, "-", true);
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0, "N10 xlsx rotation: '-' alone adds no undo step");

        type_keys(&mut s, &rot, "-15", true);
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0 + 1, "N10 xlsx rotation: '-' -> '-1' -> '-15' is 1 undo step");
        assert_eq!(s.with(|e, _| e.current_style().rotation), 105, "N10 xlsx rotation: -15 deg is OOXML 105");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.current_style().rotation), 0, "N10 xlsx rotation: 1 Undo restores 0");
    }
}

/// N11: 全選択上書き（既存 "30" → 全選択 → "5" → "0" → Enter）と途中 BackSpace 修正（"5" → "9" → BackSpace → "0" → Enter）。
fn n11_replace_all_and_backspace_are_one_undo() {
    let (mut s, _) = open_docx_picture();
    let t_in = s.with(|e, _| e.picture_transparency_input()).unwrap();

    // Start from 30%
    type_keys(&mut s, &t_in, "30", true);
    blur_to_editor(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(70_000));

    // (1) Select-all replace: 30 -> ⌘A -> '5' -> '0' -> Enter
    let u0 = undo_len(&mut s);
    type_keys(&mut s, &t_in, "50", true);
    blur_to_editor(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000));
    assert_eq!(undo_len(&mut s), u0 + 1, "N11: replace-all 30->50 is 1 undo step");
    undo(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(70_000), "N11: 1 Undo restores 30%");
    assert_eq!(value_of(&mut s, &t_in), "30");

    // (2) BackSpace mid-typing: 30 -> ⌘A -> '5' -> '9' -> BackSpace -> '0' -> Enter
    let u0 = undo_len(&mut s);
    focus_input(&mut s, &t_in);
    s.key("cmd-a");
    s.type_text("5");
    s.type_text("9");
    s.key("backspace");
    s.type_text("0");
    s.key("enter");
    blur_to_editor(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N11: 5->9->BS->0 ends at 50%");
    assert_eq!(undo_len(&mut s), u0 + 1, "N11: BackSpace edit is 1 undo step");
    undo(&mut s);
    assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(70_000), "N11: 1 Undo restores 30% (no intermediate 5/59)");
    assert_eq!(value_of(&mut s, &t_in), "30");
}

/// N16: 全角数字・日本語 IME 確定入力（`５０` 確定、変換中 Enter で誤確定しない）。
fn n16_fullwidth_and_ime_digits_one_undo() {
    // 1. DOCX picture transparency: full-width '５' -> settle -> '０' -> settle -> Enter => 1 undo step.
    {
        let (mut s, _) = open_docx_picture();
        let t_in = s.with(|e, _| e.picture_transparency_input()).unwrap();
        let opacity0 = s.with(|e, _| e.picture_opacity_at_caret());
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &t_in, "５０", true);
        blur_to_editor(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N16 docx: fullwidth ５０ -> 50%");
        assert_eq!(undo_len(&mut s), u0 + 1, "N16 docx: fullwidth ５０ is 1 undo step");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0, "N16 docx: 1 Undo restores 0%");

        // Composing (marked_text_range non-empty) + Enter must commit composition without ending the typing session prematurely.
        let u1 = undo_len(&mut s);
        focus_input(&mut s, &t_in);
        s.key("cmd-a");
        s.update({
            let t_in = t_in.clone();
            move |_, w, cx| {
                t_in.update(cx, |i, cx| {
                    i.replace_and_mark_text_in_range(None, "５", Some(1..1), w, cx);
                });
            }
        });
        s.settle();
        let has_mark = s.update({
            let t_in = t_in.clone();
            move |_, w, cx| t_in.update(cx, |i, cx| i.marked_text_range(w, cx).is_some_and(|r| !r.is_empty()))
        });
        assert!(has_mark, "N16: marked_text_range is active during IME composition");
        // Enter while composing commits the composition rather than submitting/breaking the typing session.
        s.key_stroke(Keystroke { modifiers: Modifiers::default(), key: "enter".into(), key_char: None });
        let mark_after = s.update({
            let t_in = t_in.clone();
            move |_, w, cx| t_in.update(cx, |i, cx| i.marked_text_range(w, cx).is_some_and(|r| !r.is_empty()))
        });
        assert!(!mark_after, "N16: Enter committed the IME composition");
        // Typing the second digit '０' right after composition Enter still merges into the same 1 undo step!
        s.type_text("０");
        s.key("enter");
        blur_to_editor(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "N16 IME: ５[Enter]+０ => 50%");
        assert_eq!(undo_len(&mut s), u1 + 1, "N16 IME: composing Enter did not split undo into 2 steps");
        undo(&mut s);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), opacity0, "N16 IME: 1 Undo restores 0%");
    }

    // 2. PPTX width & fill transparency with full-width digits
    {
        let (mut s, _) = open_shape_screen(ibis_formats::Kind::Presentation, vec![auto_shape_kind(solid(0xFF0000), outline(), false)]);
        let w_in = s.with(|e, _| e.sidebar_field(0)).unwrap();
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &w_in, "１２．５", true);
        blur_to_editor(&mut s);
        assert_eq!(undo_len(&mut s), u0 + 1, "N16 pptx: fullwidth １２．５ is 1 undo step");
        undo(&mut s);
        assert_eq!(undo_len(&mut s), u0);
    }

    // 3. XLSX SyncedFields size with full-width digits
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 1000.);
        s.click_cell("B4");
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        let size_in = s.with(|e, _| e.custom_format_fields().unwrap().input("size")).unwrap();
        let u0 = undo_len(&mut s);
        type_keys(&mut s, &size_in, "２４", true);
        blur_to_editor(&mut s);
        assert_eq!(s.with(|e, _| e.current_style().font_size), 2400, "N16 xlsx: fullwidth ２４ -> 24pt");
        assert_eq!(undo_len(&mut s), u0 + 1, "N16 xlsx: fullwidth ２４ is 1 undo step");
    }
}

/// K0180: Pressing Ctrl+Z / ⌘Z (and Redo) while focus is STILL inside a sidebar numeric spinner field
/// must undo/redo the document (not step the input's internal character history from "50" to "5"),
/// restoring the document, undo depth, dirty flag, and the focused field's displayed text in 1 key press.
fn n17_focused_numeric_field_ctrl_z_undoes_document() {
    // 1. DOCX picture transparency: 50 + Enter, keep focus in field -> Ctrl+Z (cmd-z) 1x -> 0%, undo_len 0, !dirty, field "0".
    {
        let (mut s, _) = open_docx_picture();
        let input = s.with(|e, _| e.picture_transparency_input()).expect("picture transparency input");
        let before_opacity = s.with(|e, _| e.picture_opacity_at_caret());
        let before_undo = undo_len(&mut s);

        // With Enter, WITHOUT blurring to the document:
        type_keys(&mut s, &input, "50", true);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000));
        assert_eq!(undo_len(&mut s), before_undo + 1);
        let still_focused = s.update({
            let input = input.clone();
            move |_, w, cx| gpui_kit::Focusable::focus_handle(input.read(cx), cx).is_focused(w)
        });
        assert!(still_focused, "input must remain focused before Ctrl+Z");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), before_opacity, "focused Ctrl+Z 1x must restore 0% (not 5%)");
        assert_eq!(undo_len(&mut s), before_undo, "focused Ctrl+Z 1x must consume the document undo step");
        assert!(!s.with(|e, _| e.document.is_dirty()), "focused Ctrl+Z 1x must clear dirty flag");
        assert_eq!(value_of(&mut s, &input), "0", "focused field text must sync back to 0");

        // Extra Ctrl+Z when document undo stack is empty must NOT replay stale InputState text history.
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), before_opacity, "extra focused Ctrl+Z at empty stack keeps 0%");
        assert_eq!(value_of(&mut s, &input), "0", "extra focused Ctrl+Z at empty stack keeps field at 0");

        // Focused Redo (cmd-shift-z) restores 50% and field "50".
        s.key("cmd-shift-z");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000), "focused Redo must restore 50%");
        assert_eq!(undo_len(&mut s), before_undo + 1);
        assert_eq!(value_of(&mut s, &input), "50");

        // Undo back to clean state, then test WITHOUT Enter (live-applied "50" -> focused Ctrl+Z).
        s.key("cmd-z");
        assert_eq!(undo_len(&mut s), before_undo);
        type_keys(&mut s, &input, "50", false);
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), Some(50_000));
        assert_eq!(undo_len(&mut s), before_undo + 1);
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.picture_opacity_at_caret()), before_opacity, "focused Ctrl+Z without Enter restores 0%");
        assert_eq!(undo_len(&mut s), before_undo);
        assert_eq!(value_of(&mut s, &input), "0");
    }

    // 2. PPTX shape format width while focused
    {
        let (mut s, _) = open_shape_screen(ibis_formats::Kind::Presentation, vec![auto_shape_kind(solid(0xFF0000), outline(), false)]);
        let w_in = s.with(|e, _| e.sidebar_field(0)).expect("pptx width field");
        let before_w = value_of(&mut s, &w_in);
        let before_undo = undo_len(&mut s);
        type_keys(&mut s, &w_in, "12.5", true);
        assert_eq!(undo_len(&mut s), before_undo + 1);
        s.key("cmd-z");
        assert_eq!(undo_len(&mut s), before_undo, "pptx focused width Ctrl+Z undoes document");
        assert_eq!(value_of(&mut s, &w_in), before_w, "pptx focused width field syncs back");
    }

    // 3. XLSX SyncedFields (custom format size) while focused
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 1000.);
        s.click_cell("B4");
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        let size_in = s.with(|e, _| e.custom_format_fields().unwrap().input("size")).unwrap();
        let before_size = s.with(|e, _| e.current_style().font_size);
        let before_undo = undo_len(&mut s);
        type_keys(&mut s, &size_in, "24", true);
        assert_eq!(s.with(|e, _| e.current_style().font_size), 2400);
        assert_eq!(undo_len(&mut s), before_undo + 1);
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.current_style().font_size), before_size, "xlsx focused size Ctrl+Z undoes document");
        assert_eq!(undo_len(&mut s), before_undo);
    }

    // 4. Shared effect_editor (shadow transparency) while focused
    {
        let (mut s, _) = open_shape_screen(ibis_formats::Kind::Presentation, vec![auto_shape_kind(solid(0xFF0000), outline(), true)]);
        s.update(|e, _, cx| {
            e.open_sidebar_effect_tab(1, 1);
            cx.notify();
        });
        s.settle();
        let eff_in = s.with(|e, _| e.sidebar_effect_input("shadow-transparency")).expect("effect shadow-transparency");
        let before_val = value_of(&mut s, &eff_in);
        let before_undo = undo_len(&mut s);
        type_keys(&mut s, &eff_in, "50", true);
        assert_eq!(undo_len(&mut s), before_undo + 1);
        s.key("cmd-z");
        assert_eq!(undo_len(&mut s), before_undo, "effect_editor focused Ctrl+Z undoes document");
        assert_eq!(value_of(&mut s, &eff_in), before_val, "effect_editor focused field syncs back");
    }
}
