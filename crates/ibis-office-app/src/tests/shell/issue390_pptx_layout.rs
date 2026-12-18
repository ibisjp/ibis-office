// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #390 GUI scenarios (T10..T15, T17, T21):
//! rendered Japanese/English text fit via `ibis-office-render`, insets/font-size/spacing/bullet
//! sensitivity, fix -> re-inspect loop, honest unsupported/no_text reporting, glyph-metric
//! unification (`iiii` vs `漢字`), AI Assistant read-only exposure, explicit live-draft PNG image
//! rendering with zero leftover temp files, and full inspect -> edit -> re-inspect assistant flow.

use super::Scenario;
use ibis_doc_model::text::{Insets, TextBody, TextStyle};
use ibis_doc_model::{Color, EmuRect, Shape, ShapeId, ShapeKind, Stroke};
use serde_json::{Value, json};

const EMU_PER_PT: i64 = 12_700;

fn pt(v: f64) -> i64 {
    (v * EMU_PER_PT as f64).round() as i64
}

fn rect_pt(x: f64, y: f64, w: f64, h: f64) -> EmuRect {
    EmuRect::new(pt(x), pt(y), pt(w), pt(h))
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue390_t10_t12_rendered_cjk_latin_text_fit_and_fix_loop", t10_t12_rendered_text_fit_and_fix),
        ("shell::issue390_t11_t13_t14_insets_unsupported_and_real_font_metrics", t11_t13_t14_insets_unsupported_metrics),
        ("shell::issue390_t15_t21_assistant_exposure_and_inspect_fix_flow", t15_t21_assistant_exposure_and_flow),
        ("shell::issue390_t17_slide_image_reflects_unsaved_edits_without_leftover_files", t17_slide_image_live_draft),
    ]
}

fn window_id(s: &mut Scenario) -> String {
    s.update(|_, _, cx| format!("w{}", cx.entity_id().as_u64()))
}

fn tool(s: &mut Scenario, id: &str, name: &str, args: Value) -> Result<Value, String> {
    let (id, name) = (id.to_string(), name.to_string());
    s.with_app(move |app| ibis_office_shell::ai::tools::call(app, &id, &name, &args))
}

fn find_shape<'a>(layout: &'a Value, id: u64) -> &'a Value {
    layout["shapes"].as_array().unwrap().iter().find(|s| s["shape_id"] == id).expect("shape in layout")
}

/// T10 & T12: Short CJK/Latin text fits inside a bottom-right box; long multi-line CJK/Latin text
/// overflows vertically; expanding the box via `pptx_set_frame` resolves the overflow immediately
/// on the unsaved draft.
fn t10_t12_rendered_text_fit_and_fix() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = window_id(&mut s);

    // Replace slide 1 shapes with two bottom-right text boxes: short (fits) and long (overflows).
    let (short_id, long_id) = (9001u64, 9002u64);
    s.update(|e, _, cx| {
        let slide = &mut e.document.presentation_mut().slides[0];
        slide.shapes.clear();
        let mut style = TextStyle::default();
        style.font_size = 1800; // 18 pt
        let short_body = TextBody::plain("短い見出し Short", style.clone());
        let long_body = TextBody::plain(
            "スライド右下のテキスト枠に日英混在の複数行テキストを配置したとき、枠の高さを超えて下端から溢れることを実描画の文字組みで検出します。\nThis second paragraph adds more English and 日本語 lines so vertical overflow is unambiguous.",
            style,
        );
        slide.shapes.push(Shape::new(ShapeId(short_id), rect_pt(640.0, 320.0, 260.0, 60.0), ShapeKind::TextBox(short_body)));
        slide.shapes.push(Shape::new(ShapeId(long_id), rect_pt(640.0, 410.0, 260.0, 60.0), ShapeKind::TextBox(long_body)));
        cx.notify();
    });

    let layout = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("layout");
    assert_eq!(layout["text_measurement"], json!("rendered"));

    let sh_short = find_shape(&layout, short_id);
    assert_eq!(sh_short["text_fit"]["status"], json!("checked"));
    assert_eq!(sh_short["text_fit"]["overflows"], json!(false), "short CJK/Latin text fits: {sh_short}");
    assert_eq!(sh_short["text_fit"]["overflow_y"], json!(0.0));

    let sh_long = find_shape(&layout, long_id);
    assert_eq!(sh_long["text_fit"]["status"], json!("checked"));
    assert_eq!(sh_long["text_fit"]["overflows"], json!(true), "long CJK/Latin text overflows: {sh_long}");
    let need_h = sh_long["text_fit"]["measured_height"].as_f64().unwrap();
    assert!(sh_long["text_fit"]["overflow_y"].as_f64().unwrap() > 10.0, "significant vertical overflow: {sh_long}");

    // T12: enlarge frame height on unsaved draft -> re-inspect shows overflow resolved.
    let new_h = (need_h + 40.0).ceil();
    tool(&mut s, &id, "pptx_set_frame", json!({ "slide": 1, "frames": [{ "shape": long_id, "x": 640.0, "y": 540.0 - new_h - 10.0, "width": 260.0, "height": new_h }] })).expect("resize");
    let layout_after = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("layout after");
    let sh_long_after = find_shape(&layout_after, long_id);
    assert_eq!(sh_long_after["text_fit"]["status"], json!("checked"));
    assert_eq!(sh_long_after["text_fit"]["overflows"], json!(false), "expanded box fits: {sh_long_after}");
    assert_eq!(sh_long_after["text_fit"]["overflow_y"], json!(0.0));
}

/// T11, T13, T14: Insets/spacing/font-size sensitivity, honest `unsupported`/`no_text` reporting for
/// vertical text / multi-column / table / line, and real font-metric distinction between narrow `iiii`
/// and full-width `漢字` of the exact same character count.
fn t11_t13_t14_insets_unsupported_metrics() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = window_id(&mut s);

    let (inset_id, vert_id, col_id, line_id, narrow_id, wide_id) = (9101u64, 9102, 9103, 9104, 9105, 9106);
    s.update(|e, _, cx| {
        let slide = &mut e.document.presentation_mut().slides[0];
        slide.shapes.clear();
        let mut st = TextStyle::default();
        st.font_size = 1600;

        // T11: small inset fits, large inset will overflow after we increase insets.
        let mut inset_body = TextBody::plain("Line one\nLine two", st.clone());
        inset_body.insets = Insets { left: pt(4.0), right: pt(4.0), top: pt(4.0), bottom: pt(4.0) };
        slide.shapes.push(Shape::new(ShapeId(inset_id), rect_pt(40.0, 40.0, 200.0, 64.0), ShapeKind::TextBox(inset_body)));

        // T13: vertical text -> unsupported("vertical_text")
        let mut vert_body = TextBody::plain("縦書きテスト", st.clone());
        vert_body.vertical = true;
        slide.shapes.push(Shape::new(ShapeId(vert_id), rect_pt(260.0, 40.0, 120.0, 200.0), ShapeKind::TextBox(vert_body)));

        // T13: multi-column text -> unsupported("multi_column")
        let mut col_body = TextBody::plain("Column one text", st.clone());
        col_body.columns = 2;
        slide.shapes.push(Shape::new(ShapeId(col_id), rect_pt(400.0, 40.0, 200.0, 100.0), ShapeKind::TextBox(col_body)));

        // T13: line shape -> no_text
        slide.shapes.push(Shape::new(ShapeId(line_id), rect_pt(40.0, 260.0, 200.0, 2.0), ShapeKind::Line(Stroke::solid(Color::BLACK, pt(1.0)))));

        // T14: same character count (18 chars), narrow Latin vs full-width CJK in a 140 pt box.
        let make_single = |txt: &str| {
            let mut b = TextBody::plain(txt, st.clone());
            b.wrap = true;
            b
        };
        slide.shapes.push(Shape::new(ShapeId(narrow_id), rect_pt(40.0, 300.0, 140.0, 80.0), ShapeKind::TextBox(make_single("iiiiiiiiiiiiiiiiii"))));
        slide.shapes.push(Shape::new(ShapeId(wide_id), rect_pt(220.0, 300.0, 140.0, 80.0), ShapeKind::TextBox(make_single("漢字漢字漢字漢字漢字漢字漢字漢字漢字"))));
        cx.notify();
    });

    // Insert a table via tool to also check T13 table_cells unsupported status.
    let made_tbl = tool(&mut s, &id, "pptx_insert_table", json!({ "slide": 1, "rows": 2, "columns": 2, "cells": [["A", "B"], ["C", "D"]] })).expect("table");
    let tbl_id = made_tbl["shape"].as_u64().unwrap();

    let l1 = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("layout 1");
    assert_eq!(find_shape(&l1, inset_id)["text_fit"]["overflows"], json!(false), "T11 small inset fits");
    assert_eq!(find_shape(&l1, vert_id)["text_fit"]["status"], json!("unsupported"));
    assert_eq!(find_shape(&l1, vert_id)["text_fit"]["reason"], json!("vertical_text"));
    assert_eq!(find_shape(&l1, col_id)["text_fit"]["status"], json!("unsupported"));
    assert_eq!(find_shape(&l1, col_id)["text_fit"]["reason"], json!("multi_column"));
    assert_eq!(find_shape(&l1, tbl_id)["text_fit"]["status"], json!("unsupported"));
    assert_eq!(find_shape(&l1, tbl_id)["text_fit"]["reason"], json!("table_cells"));
    assert_eq!(find_shape(&l1, line_id)["text_fit"]["status"], json!("no_text"));

    // T14: real glyph metrics give much larger height/width for 18 CJK chars than 18 narrow 'i' chars.
    let w_narrow = find_shape(&l1, narrow_id)["text_fit"]["measured_width"].as_f64().unwrap();
    let h_narrow = find_shape(&l1, narrow_id)["text_fit"]["measured_height"].as_f64().unwrap();
    let w_wide = find_shape(&l1, wide_id)["text_fit"]["measured_width"].as_f64().unwrap();
    let h_wide = find_shape(&l1, wide_id)["text_fit"]["measured_height"].as_f64().unwrap();
    assert!(w_wide > w_narrow * 1.5 || h_wide > h_narrow * 1.5, "real font metrics distinguish narrow 'i' ({w_narrow}x{h_narrow}) from CJK ({w_wide}x{h_wide})");

    // T11: increase top/bottom insets and paragraph spacing -> now overflows.
    s.update(|e, _, cx| {
        let sh = e.document.presentation_mut().slides[0].shapes.iter_mut().find(|s| s.id == ShapeId(inset_id)).unwrap();
        if let ShapeKind::TextBox(body) = &mut sh.kind {
            body.insets = Insets { left: pt(4.0), right: pt(4.0), top: pt(24.0), bottom: pt(24.0) };
            body.paragraphs[1].space_before = 1200;
        }
        cx.notify();
    });
    let l2 = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("layout 2");
    assert_eq!(find_shape(&l2, inset_id)["text_fit"]["overflows"], json!(true), "T11 large inset + spacing overflows");
}

/// T15 & T21: AI Assistant exposes `pptx_get_slide_layout` and `pptx_get_slide_image` as read-only
/// (`edits: false`, no `document_id`/`expected_revision`), and runs the full inspect -> fix -> re-inspect -> undo loop.
fn t15_t21_assistant_exposure_and_flow() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = window_id(&mut s);

    // T15: tool definitions for pptx screen include both read tools with edits=false and stripped schema.
    let defs = ibis_office_shell::ai::tools::definitions("pptx");
    for name in ["pptx_get_slide_layout", "pptx_get_slide_image"] {
        let def = defs.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("pptx definitions missing {name}"));
        assert!(!def.edits, "{name} must be read-only (edits: false)");
        let props = def.parameters["properties"].as_object().unwrap();
        let req: Vec<&str> = def.parameters["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        assert!(props.contains_key("document_id") && !req.contains(&"document_id"), "{name} keeps optional document_id for AI (K0263 R3)");
        assert!(!props.contains_key("expected_revision"), "{name} strips expected_revision for AI");
    }

    // T21: Assistant inspect -> propose/apply `pptx_set_frame` -> re-inspect -> verify 0 overflow -> undo.
    let s1 = tool(&mut s, &id, "pptx_get_slide", json!({ "slide": 1 })).expect("slide");
    let shape0 = s1["shapes"][0]["shape_id"].as_u64().unwrap();
    tool(&mut s, &id, "pptx_set_frame", json!({ "slide": 1, "frames": [{ "shape": shape0, "x": 880.0, "y": 480.0, "width": 160.0, "height": 100.0 }] })).expect("create overflow");
    let before = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("inspect before");
    assert!(before["summary"]["out_of_bounds_shapes"].as_u64().unwrap() >= 1);

    // Fix inside bounds
    tool(&mut s, &id, "pptx_set_frame", json!({ "slide": 1, "frames": [{ "shape": shape0, "x": 60.0, "y": 60.0, "width": 400.0, "height": 120.0 }] })).expect("apply fix");
    let after = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("inspect after");
    assert_eq!(find_shape(&after, shape0)["out_of_bounds"], json!(false));

    // Undo in window restores previous out-of-bounds state
    s.update(|e, window, cx| e.undo(&crate::shell::actions::Undo, window, cx));
    let undone = tool(&mut s, &id, "pptx_get_slide_layout", json!({ "slide": 1 })).expect("inspect undone");
    assert_eq!(find_shape(&undone, shape0)["out_of_bounds"], json!(true));
}

/// T17: `pptx_get_slide_image` renders only the requested slide from the unsaved live draft as PNG,
/// reflects immediate edits, and leaves no temporary directories behind.
fn t17_slide_image_live_draft() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = window_id(&mut s);

    let temp_root = ibis_doc_model::app_temp::app_temp_dir();
    let count_slide_tmp = || {
        std::fs::read_dir(&temp_root)
            .map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("ibisoffice-slide-image")).count())
            .unwrap_or(0)
    };
    let tmp_before = count_slide_tmp();

    let img1 = tool(&mut s, &id, "pptx_get_slide_image", json!({ "slide": 1, "width": 480 })).expect("slide image 1");
    assert_eq!(img1["mime_type"], json!("image/png"));
    assert_eq!(img1["width"], json!(480));
    let b64_1 = img1["data_base64"].as_str().expect("base64 1");
    assert!(b64_1.starts_with("iVBORw0KGgo"), "valid PNG base64 header");

    // Mutate slide 1 on unsaved draft (move title shape far down) -> rendered PNG must change.
    let s1 = tool(&mut s, &id, "pptx_get_slide", json!({ "slide": 1 })).expect("slide");
    let shape0 = s1["shapes"][0]["shape_id"].as_u64().unwrap();
    tool(&mut s, &id, "pptx_set_frame", json!({ "slide": 1, "frames": [{ "shape": shape0, "x": 40.0, "y": 380.0, "width": 500.0, "height": 100.0 }] })).expect("move title");

    let img2 = tool(&mut s, &id, "pptx_get_slide_image", json!({ "slide": 1, "width": 480 })).expect("slide image 2");
    let b64_2 = img2["data_base64"].as_str().expect("base64 2");
    assert!(b64_2.starts_with("iVBORw0KGgo"));
    assert_ne!(b64_1, b64_2, "rendered PNG must reflect unsaved live draft edit");

    assert_eq!(count_slide_tmp(), tmp_before, "no temporary slide-image directories left behind");
}
