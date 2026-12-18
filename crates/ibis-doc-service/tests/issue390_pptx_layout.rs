// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #390 headless service tests (T01..T09, T16, T19, T20):
//! `pptx_get_slide_layout` and `pptx_get_slide_image` geometry, rotation AABB,
//! overlap vs visual occlusion, hidden/grouped shapes, unsaved draft & zero side effects,
//! headless text_measurement honesty, error handling, and image guardrails.

use std::path::PathBuf;

use ibis_doc_model::{
    AutoShape, Color, Document, EmuRect, EmuSize, Fill, Geometry, GroupMember, Presentation, Rgb, Shape, ShapeGroup,
    ShapeId, ShapeKind, Slide, SlideId,
};
use ibis_doc_service::{
    Limits, LiveDocument, LiveDocuments, LiveHost, LiveInfo, LivePolicy, Service, SlideTextMeasurements, ToolError,
};
use ibis_formats::Kind;
use serde_json::{Value, json};

const EMU_PER_PT: i64 = 12_700;

fn pt(v: f64) -> i64 {
    (v * EMU_PER_PT as f64).round() as i64
}

fn rect_pt(x: f64, y: f64, w: f64, h: f64) -> EmuRect {
    EmuRect::new(pt(x), pt(y), pt(w), pt(h))
}

fn solid_auto(id: u64, x: f64, y: f64, w: f64, h: f64, rotation_deg: f64, fill: Fill) -> Shape {
    let auto = AutoShape::new(Geometry::Rect, fill, None);
    let mut s = Shape::new(ShapeId(id), rect_pt(x, y, w, h), ShapeKind::Auto(auto));
    s.rotation = (rotation_deg * 60_000.0).round() as i32;
    s
}

struct MemWindow {
    id: String,
    kind: Kind,
    doc: Option<Document>,
}

impl MemWindow {
    fn pptx(pres: Presentation) -> Self {
        Self { id: "w1".into(), kind: Kind::Presentation, doc: Some(Document::new(pres)) }
    }
    fn docx() -> Self {
        let mut pres = Presentation::default();
        pres.flow = Some(std::sync::Arc::new(ibis_doc_model::flow::FlowDocument::default()));
        Self { id: "w1".into(), kind: Kind::Document, doc: Some(Document::new(pres)) }
    }
}

impl LiveDocuments for MemWindow {
    fn list(&mut self) -> Vec<LiveInfo> {
        vec![LiveInfo {
            id: self.id.clone(),
            name: "test.pptx".into(),
            path: None,
            kind: self.kind,
            dirty: self.doc.as_ref().is_some_and(|d| d.is_dirty()),
            usable: true,
            window: "win1".into(),
            active: true,
        }]
    }
    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError> {
        if id != self.id {
            return Err(ToolError::new("no_such_document", "missing"));
        }
        let doc = self.doc.take().ok_or_else(|| ToolError::new("no_such_document", "taken"))?;
        let source = ibis_formats::open(ibis_formats::new_presentation().expect("blank pptx")).expect("open").source;
        Ok(LiveDocument { document: doc, source, path: None, name: "test.pptx".into(), kind: self.kind })
    }
    fn give_back(&mut self, _id: &str, document: Document, _changed: bool) {
        self.doc = Some(document);
    }
    fn measure_slide_texts(&mut self, _p: &Presentation, _i: usize) -> Option<SlideTextMeasurements> {
        None
    }
}

fn call_mem(host: &mut LiveHost, win: &mut MemWindow, name: &str, args: Value) -> Result<Value, ToolError> {
    let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    host.call(win, policy, name, &args)
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// T01: 16:9 (960x540 pt) and 4:3 (720x540 pt) slides with contained shapes have 0 overflow and no overlaps.
#[test]
fn t01_slide_dimensions_and_contained_shapes() {
    for (w_pt, h_pt) in [(960.0, 540.0), (720.0, 540.0)] {
        let mut pres = Presentation::default();
        pres.slides.clear();
        pres.slide_size = EmuSize::new(pt(w_pt), pt(h_pt));
        let mut slide = Slide::new(SlideId(1));
        slide.shapes.push(Shape::text_box(ShapeId(10), rect_pt(40.0, 40.0, 200.0, 80.0), "Hello"));
        slide.shapes.push(solid_auto(20, 300.0, 200.0, 150.0, 100.0, 0.0, Fill::Solid(Color::opaque(Rgb::from_rgb(0, 128, 255)))));
        pres.slides.push(slide);

        let mut host = LiveHost::new("0.8.12", None);
        let mut win = MemWindow::pptx(pres);
        let res = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).expect("layout");
        assert_eq!(res["width"], json!(w_pt));
        assert_eq!(res["height"], json!(h_pt));
        assert_eq!(res["overlaps"].as_array().unwrap().len(), 0);
        for sh in res["shapes"].as_array().unwrap() {
            assert_eq!(sh["out_of_bounds"], json!(false));
            assert_eq!(sh["overflow"]["left"], json!(0.0));
            assert_eq!(sh["overflow"]["right"], json!(0.0));
            assert_eq!(sh["overflow"]["top"], json!(0.0));
            assert_eq!(sh["overflow"]["bottom"], json!(0.0));
        }
        // T16: layout call never includes image payloads.
        assert!(res.get("data_base64").is_none() && res.get("mime_type").is_none());
    }
}

/// T02: 5 edge overflow patterns (right, bottom, left negative, top negative, bottom-right) within ±0.05 pt.
#[test]
fn t02_edge_overflow_five_patterns() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slide_size = EmuSize::new(pt(960.0), pt(540.0));
    let mut slide = Slide::new(SlideId(1));
    // 1: right +30, 2: bottom +25, 3: left -15, 4: top -20, 5: bottom-right (+40, +35)
    slide.shapes.push(Shape::text_box(ShapeId(1), rect_pt(890.0, 100.0, 100.0, 50.0), "R"));
    slide.shapes.push(Shape::text_box(ShapeId(2), rect_pt(100.0, 515.0, 100.0, 50.0), "B"));
    slide.shapes.push(Shape::text_box(ShapeId(3), rect_pt(-15.0, 100.0, 100.0, 50.0), "L"));
    slide.shapes.push(Shape::text_box(ShapeId(4), rect_pt(100.0, -20.0, 100.0, 50.0), "T"));
    slide.shapes.push(Shape::text_box(ShapeId(5), rect_pt(900.0, 525.0, 100.0, 50.0), "BR"));
    pres.slides.push(slide);

    let mut host = LiveHost::new("0.8.12", None);
    let mut win = MemWindow::pptx(pres);
    let res = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).expect("layout");
    let expected = [
        (1u64, (0.0, 30.0, 0.0, 0.0)),
        (2, (0.0, 0.0, 0.0, 25.0)),
        (3, (15.0, 0.0, 0.0, 0.0)),
        (4, (0.0, 0.0, 20.0, 0.0)),
        (5, (0.0, 40.0, 0.0, 35.0)),
    ];
    for (id, (l, r, t, b)) in expected {
        let sh = res["shapes"].as_array().unwrap().iter().find(|s| s["shape_id"] == id).unwrap();
        assert_eq!(sh["out_of_bounds"], json!(true));
        let ov = &sh["overflow"];
        assert!((ov["left"].as_f64().unwrap() - l).abs() <= 0.05, "id {id} left");
        assert!((ov["right"].as_f64().unwrap() - r).abs() <= 0.05, "id {id} right");
        assert!((ov["top"].as_f64().unwrap() - t).abs() <= 0.05, "id {id} top");
        assert!((ov["bottom"].as_f64().unwrap() - b).abs() <= 0.05, "id {id} bottom");
    }
}

/// T03: Rotated shapes (30°, 45°, 90°, 135°, -45°) AABB and overflow within ±0.05 pt of analytical values.
#[test]
fn t03_rotated_shape_aabb_and_overflow() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slide_size = EmuSize::new(pt(960.0), pt(540.0));
    let mut slide = Slide::new(SlideId(1));
    // Place a 200x100 shape near right edge (x=760, y=200) so unrotated it fits exactly (right=960),
    // but rotating 30°, 45°, 90°, 135°, -45° extends beyond right or top/bottom predictably.
    let angles = [30.0f64, 45.0, 90.0, 135.0, -45.0];
    for (idx, &deg) in angles.iter().enumerate() {
        // Place each near bottom-right corner: cx=860, cy=490 -> x=760, y=440, w=200, h=100 (fits unrotated).
        slide.shapes.push(solid_auto((idx + 1) as u64, 760.0, 440.0, 200.0, 100.0, deg, Fill::None));
    }
    pres.slides.push(slide);

    let mut host = LiveHost::new("0.8.12", None);
    let mut win = MemWindow::pptx(pres);
    let res = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).expect("layout");
    for (idx, &deg) in angles.iter().enumerate() {
        let rad = deg.to_radians();
        let half_w = (200.0 * rad.cos().abs() + 100.0 * rad.sin().abs()) * 0.5;
        let half_h = (200.0 * rad.sin().abs() + 100.0 * rad.cos().abs()) * 0.5;
        let exp_right = (860.0 + half_w - 960.0).max(0.0);
        let exp_bottom = (490.0 + half_h - 540.0).max(0.0);
        let sh = res["shapes"].as_array().unwrap().iter().find(|s| s["shape_id"] == (idx + 1) as u64).unwrap();
        let got_r = sh["overflow"]["right"].as_f64().unwrap();
        let got_b = sh["overflow"]["bottom"].as_f64().unwrap();
        assert!((got_r - exp_right).abs() <= 0.05, "deg={deg}: right got={got_r} exp={exp_right}");
        assert!((got_b - exp_bottom).abs() <= 0.05, "deg={deg}: bottom got={got_b} exp={exp_bottom}");
    }
}

/// T04: Overlap candidates vs visual occlusion:
/// (1) overlapping pair area, (2) touching edges area=0 not reported, (3) A-B & B-C only (not A-C),
/// (4) full-slide background + transparent textbox front vs opaque shape front distinguishes `occludes` & `back_is_background`.
#[test]
fn t04_overlaps_and_visual_occlusion_distinction() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slide_size = EmuSize::new(pt(960.0), pt(540.0));
    let mut slide = Slide::new(SlideId(1));
    // Full-slide background rectangle (z=0, id=1)
    slide.shapes.push(solid_auto(1, 0.0, 0.0, 960.0, 540.0, 0.0, Fill::Solid(Color::opaque(Rgb::from_rgb(240, 240, 240)))));
    // Shape A (z=1, id=2): 50..150, 50..150 (opaque)
    slide.shapes.push(solid_auto(2, 50.0, 50.0, 100.0, 100.0, 0.0, Fill::Solid(Color::opaque(Rgb::from_rgb(255, 0, 0)))));
    // Shape B (z=2, id=3): 120..220, 50..150 (opaque -> overlaps A by 30x100=3000, occludes=true)
    slide.shapes.push(solid_auto(3, 120.0, 50.0, 100.0, 100.0, 0.0, Fill::Solid(Color::opaque(Rgb::from_rgb(0, 255, 0)))));
    // Shape C (z=3, id=4): 200..300, 50..150 (transparent TextBox -> overlaps B by 20x100=2000, occludes=false, does not overlap A)
    slide.shapes.push(Shape::text_box(ShapeId(4), rect_pt(200.0, 50.0, 100.0, 100.0), "Overlay"));
    // Shape D (z=4, id=5): 300..400, 50..150 (touches C at x=300 with area=0 -> must NOT overlap C)
    slide.shapes.push(solid_auto(5, 300.0, 50.0, 100.0, 100.0, 0.0, Fill::Solid(Color::opaque(Rgb::from_rgb(0, 0, 255)))));
    pres.slides.push(slide);

    let mut host = LiveHost::new("0.8.12", None);
    let mut win = MemWindow::pptx(pres);
    let res = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).expect("layout");
    let overlaps = res["overlaps"].as_array().unwrap();
    let find_pair = |a: u64, b: u64| overlaps.iter().find(|o| o["back_shape_id"] == a && o["front_shape_id"] == b);

    // (1) A-B overlap: area 3000, opaque front -> occludes: true
    let ab = find_pair(2, 3).expect("A-B overlaps");
    assert!((ab["intersection"]["area"].as_f64().unwrap() - 3000.0).abs() <= 0.1);
    assert_eq!(ab["occludes"], json!(true));
    assert_eq!(ab["back_is_background"], json!(false));

    // (2) C-D touching edge only -> NOT in overlaps
    assert!(find_pair(4, 5).is_none(), "touching edge must not be flagged as overlap");

    // (3) A-C disjoint -> NOT in overlaps; B-C overlaps with transparent TextBox front -> occludes: false
    assert!(find_pair(2, 4).is_none(), "A and C are disjoint");
    let bc = find_pair(3, 4).expect("B-C overlaps");
    assert!((bc["intersection"]["area"].as_f64().unwrap() - 2000.0).abs() <= 0.1);
    assert_eq!(bc["occludes"], json!(false), "transparent textbox front does not visually occlude");

    // (4) Background (1) overlapped by transparent textbox (4) -> back_is_background: true, occludes: false
    let bg_c = find_pair(1, 4).expect("bg-C overlap candidate");
    assert_eq!(bg_c["back_is_background"], json!(true));
    assert_eq!(bg_c["occludes"], json!(false));
}

/// T05: Hidden shapes are separated from visible overflow/overlap; grouped child shapes are evaluated in slide coords.
#[test]
fn t05_hidden_and_grouped_shapes() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slide_size = EmuSize::new(pt(960.0), pt(540.0));
    let mut slide = Slide::new(SlideId(1));
    slide.shapes.push(Shape::text_box(ShapeId(10), rect_pt(900.0, 100.0, 120.0, 50.0), "Hidden overflow"));
    slide.hidden_shapes.insert(ShapeId(10));
    // Grouped child shapes in slide coordinates: child 21 overflows right by 20 pt, child 22 is inside.
    slide.shapes.push(solid_auto(21, 900.0, 200.0, 80.0, 40.0, 0.0, Fill::None));
    slide.shapes.push(solid_auto(22, 100.0, 200.0, 80.0, 40.0, 0.0, Fill::None));
    slide.groups.push(ShapeGroup {
        native_id: "50".into(),
        name: "Group 1".into(),
        has_unmodelled_children: false,
        soft_edge: None,
        children: vec![GroupMember::Shape(ShapeId(21)), GroupMember::Shape(ShapeId(22))],
    });
    pres.slides.push(slide);

    let mut host = LiveHost::new("0.8.12", None);
    let mut win = MemWindow::pptx(pres);
    let res = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).expect("layout");
    assert_eq!(res["hidden_shape_ids"], json!([10]));
    assert_eq!(res["shapes"].as_array().unwrap().len(), 2);
    let s21 = res["shapes"].as_array().unwrap().iter().find(|s| s["shape_id"] == 21).unwrap();
    assert!((s21["overflow"]["right"].as_f64().unwrap() - 20.0).abs() <= 0.05);
}

/// T06, T07, T08: Unsaved draft reflection, zero side effects (revision/dirty/undo unchanged),
/// inspect -> fix with `pptx_set_frame` -> re-inspect -> undo loop, and headless `text_measurement: "unavailable"`.
#[test]
fn t06_t07_t08_unsaved_draft_fix_loop_and_headless_honesty() {
    let sample = repo_root().join("test/editing/pptx-plan.pptx");
    let mut svc = Service::new(&[sample.parent().unwrap().to_path_buf()], false, Limits::default());
    let opened = svc.call("app_open_document", &json!({ "path": sample.to_string_lossy() })).expect("open");
    let doc_id = opened["document_id"].as_str().unwrap().to_string();

    let s1 = svc.call("pptx_get_slide", &json!({ "document_id": doc_id, "slide": 1 })).expect("get slide");
    let shape0 = s1["shapes"][0]["shape_id"].as_u64().unwrap();
    let shape1 = s1["shapes"][1]["shape_id"].as_u64().unwrap();

    // Move shape0 out of bottom-right bounds AND overlap shape1 (unsaved draft).
    svc.call("pptx_set_frame", &json!({ "document_id": doc_id, "slide": 1, "frames": [{ "shape": shape0, "x": 900.0, "y": 500.0, "width": 120.0, "height": 80.0 }] })).expect("move out");
    svc.call("pptx_set_frame", &json!({ "document_id": doc_id, "slide": 1, "frames": [{ "shape": shape1, "x": 880.0, "y": 490.0, "width": 100.0, "height": 60.0 }] })).expect("overlap");

    let info_before = svc.call("app_get_document_info", &json!({ "document_id": doc_id })).expect("info before");
    let layout1 = svc.call("pptx_get_slide_layout", &json!({ "document_id": doc_id, "slide": 1 })).expect("layout 1");
    let info_after = svc.call("app_get_document_info", &json!({ "document_id": doc_id })).expect("info after");

    // T06: zero side effects
    assert_eq!(info_before["revision"], info_after["revision"]);
    assert_eq!(info_before["dirty"], info_after["dirty"]);
    assert_eq!(info_before["can_undo"], info_after["can_undo"]);
    assert_eq!(info_before["undo_count"], info_after["undo_count"]);

    // T08: headless text_measurement is honestly "unavailable" (never false OK)
    assert_eq!(layout1["text_measurement"], json!("unavailable"));
    let sh0 = layout1["shapes"].as_array().unwrap().iter().find(|s| s["shape_id"] == shape0).unwrap();
    assert_eq!(sh0["out_of_bounds"], json!(true));
    assert_eq!(sh0["text_fit"]["status"], json!("unavailable"));
    assert!(layout1["overlaps"].as_array().unwrap().iter().any(|o| {
        (o["back_shape_id"] == shape0 && o["front_shape_id"] == shape1)
            || (o["back_shape_id"] == shape1 && o["front_shape_id"] == shape0)
    }));

    // T07: fix both frames -> re-inspect shows 0 overflow and 0 overlap -> undo restores issue.
    svc.call("pptx_set_frame", &json!({ "document_id": doc_id, "slide": 1, "frames": [{ "shape": shape0, "x": 40.0, "y": 40.0, "width": 200.0, "height": 80.0 }] })).expect("fix 0");
    svc.call("pptx_set_frame", &json!({ "document_id": doc_id, "slide": 1, "frames": [{ "shape": shape1, "x": 40.0, "y": 200.0, "width": 200.0, "height": 80.0 }] })).expect("fix 1");
    let layout2 = svc.call("pptx_get_slide_layout", &json!({ "document_id": doc_id, "slide": 1 })).expect("layout 2");
    assert_eq!(layout2["summary"]["out_of_bounds_shapes"], json!(0));
    assert_eq!(layout2["summary"]["overlap_candidates"], json!(0));

    svc.call("app_undo_document", &json!({ "document_id": doc_id })).expect("undo 1");
    svc.call("app_undo_document", &json!({ "document_id": doc_id })).expect("undo 2");
    let layout3 = svc.call("pptx_get_slide_layout", &json!({ "document_id": doc_id, "slide": 1 })).expect("layout 3");
    assert!(layout3["summary"]["out_of_bounds_shapes"].as_u64().unwrap() >= 1);
    assert!(layout3["summary"]["overlap_candidates"].as_u64().unwrap() >= 1);
}

/// T09 & T19: Error cases for `pptx_get_slide_layout` and `pptx_get_slide_image`.
#[test]
fn t09_t19_error_handling_and_image_guardrails() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.slides.push(Slide::new(SlideId(1)));
    let mut host = LiveHost::new("0.8.12", None);
    let mut win = MemWindow::pptx(pres);

    // slide=0 and out-of-range slide
    let e0 = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 0 })).unwrap_err();
    assert_eq!(e0.code, "out_of_range");
    let e2 = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 2 })).unwrap_err();
    assert_eq!(e2.code, "out_of_range");
    // unknown argument
    let e_unk = call_mem(&mut host, &mut win, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1, "bogus": true })).unwrap_err();
    assert_eq!(e_unk.code, "invalid_argument");

    // 0-slide presentation -> out_of_range
    let mut pres0 = Presentation::default();
    pres0.slides.clear();
    let mut win0 = MemWindow::pptx(pres0);
    let e_empty = call_mem(&mut host, &mut win0, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).unwrap_err();
    assert_eq!(e_empty.code, "out_of_range");

    // non-pptx document (docx) -> unsupported_operation
    let mut win_docx = MemWindow::docx();
    let e_docx = call_mem(&mut host, &mut win_docx, "pptx_get_slide_layout", json!({ "document_id": "w1", "slide": 1 })).unwrap_err();
    assert_eq!(e_docx.code, "unsupported_operation");

    // T19: width out of range -> invalid_argument; no renderer/exporter -> unsupported_operation
    let e_w_small = call_mem(&mut host, &mut win, "pptx_get_slide_image", json!({ "document_id": "w1", "slide": 1, "width": 8 })).unwrap_err();
    assert_eq!(e_w_small.code, "invalid_argument");
    let e_w_big = call_mem(&mut host, &mut win, "pptx_get_slide_image", json!({ "document_id": "w1", "slide": 1, "width": 8192 })).unwrap_err();
    assert_eq!(e_w_big.code, "invalid_argument");
    let e_img_unk = call_mem(&mut host, &mut win, "pptx_get_slide_image", json!({ "document_id": "w1", "slide": 1, "extra": 1 })).unwrap_err();
    assert_eq!(e_img_unk.code, "invalid_argument");
    let e_no_exp = call_mem(&mut host, &mut win, "pptx_get_slide_image", json!({ "document_id": "w1", "slide": 1, "width": 640 })).unwrap_err();
    assert_eq!(e_no_exp.code, "unsupported_operation");
}
