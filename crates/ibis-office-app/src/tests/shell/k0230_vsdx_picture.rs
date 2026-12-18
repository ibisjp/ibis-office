// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0230 Phase 2A/2B (`tasks/doc/test-design/K0230.md` §V1〜V6):
//! Picture shapes in editable `.vsdx` diagrams (insert from file, menu integration, drag-and-drop
//! wiring and placement/clamp/zoom/scroll/multi/guards, editing, aspect-locked corner resize,
//! connectors, undo/redo with `Arc<[u8]>` sharing, deterministic `.vsdx` roundtrip with media
//! deduplication, PDF export fidelity, non-PNG/JPEG conversion and invalid input rejection,
//! Visio-authored read-only fallback, and item/byte budget limits).
//!
//! Covers T13a, T13b, T13c, T13d, T13e, T13f, T13g, T13h, T13i, T13k.
//! (T13j 4-screen rule lives in `crates/ibis-office-app/tests/k0230_drop_image_rule.rs`.)

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{point, px};
use ibis_doc_model::diagram::{Diagram, DiagramPictureFormat, DiagramShapeKind, DiagramSide};
use ibis_formats::Kind;
use ibis_office_pdf::ibis_pdf;
use ibis_office_vsdx::editor::{self as vsdx_editor, Corner, Tool};
use ibis_office_vsdx::ibis_vsdx;
use ibis_office_vsdx::picture::{fit_picture_size, insert_picture_bytes};

use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::i18n::text;
use crate::shell::scenario::{Scenario, repo_root};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0230_t13a_vsdx_insert_picture_from_file_and_sizing", t13a_insert_from_file_and_sizing),
        ("shell::k0230_t13b_vsdx_menu_insert_image_file", t13b_menu_insert_image_file),
        ("shell::k0230_t13c_vsdx_drop_center_clamp_zoom_scroll_multi_and_guards", t13c_vsdx_drop_wiring),
        ("shell::k0230_t13d_vsdx_picture_edit_resize_connector_undo_arc_sharing", t13d_edit_resize_connector_undo),
        ("shell::k0230_t13e_vsdx_save_zip_parts_and_reopen_deterministic", t13e_save_reopen_deterministic),
        ("shell::k0230_t13f_vsdx_pdf_export_position_size_and_color", t13f_pdf_export_fidelity),
        ("shell::k0230_t13g_vsdx_formats_convert_to_png_and_invalid_rejected", t13g_formats_and_invalid),
        ("shell::k0230_t13h_vsdx_untouched_parts_and_picture_only_diagram", t13h_untouched_and_picture_only),
        ("shell::k0230_t13i_visio_authored_picture_vsdx_stays_readonly_preview", t13i_visio_authored_readonly),
        ("shell::k0230_t13k_vsdx_limits_20_pictures_2000_items_and_16mb_budget", t13k_limits_and_budgets),
    ]
}

fn fixture(name: &str) -> PathBuf {
    repo_root().join("test/editing/k0230").join(name)
}

fn new_drawing() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.size(1200., 800.);
    s.settle();
    s
}

fn diagram_of(s: &mut Scenario) -> Arc<Diagram> {
    s.with(|e, _| vsdx_editor::diagram_of(e))
}

fn find_insert_image_submenu(s: &mut Scenario) -> Option<(String, Vec<(String, String)>)> {
    s.with(|e, _| {
        let (_, entries) = e.menu_bar_menus().menus.into_iter().find(|(id, _)| *id == MenuId::Insert)?;
        for entry in entries {
            if let MenuEntry::Submenu(sub) = entry {
                if sub.id == "insert.image" {
                    let items = sub
                        .items
                        .into_iter()
                        .filter_map(|child| match child {
                            MenuEntry::Item(item) => Some((item.id.to_string(), item.label.to_string())),
                            _ => None,
                        })
                        .collect();
                    return Some((sub.label.to_string(), items));
                }
            }
        }
        None
    })
}

fn center_rgb_in_screenshot(s: &mut Scenario, shape_x: f64, shape_y: f64, shape_w: f64, shape_h: f64, tag: &str) -> [u8; 3] {
    let (cx_pt, cy_pt) = (shape_x + shape_w * 0.5, shape_y + shape_h * 0.5);
    let (wx, wy) = s.with(|e, _| vsdx_editor::window_point(e, cx_pt, cy_pt)).expect("page is drawn");
    let path = s.screenshot(tag);
    let img = image::open(&path).expect("screenshot opens").to_rgba8();
    let k = img.width() as f32 / 1200.0;
    let px = ((wx * k).round() as u32).min(img.width().saturating_sub(1));
    let py = ((wy * k).round() as u32).min(img.height().saturating_sub(1));
    let p = img.get_pixel(px, py);
    [p[0], p[1], p[2]]
}

fn rgb_close(actual: [u8; 3], expected: [u8; 3], tol: i32) -> bool {
    (0..3).all(|c| (i32::from(actual[c]) - i32::from(expected[c])).abs() <= tol)
}

/// T13a: 挿入 > 画像 > ファイルから… picks via `BaseEditor::pick_image_paths`, inserts PNG/JPEG at 96 dpi
/// (0.75 pt/px) shrunk proportionally to fit the page without expanding it, marks dirty, selects the
/// new picture shape, and renders the picture pixels on screen.
fn t13a_insert_from_file_and_sizing() {
    let cases: &[(&str, (u32, u32), DiagramPictureFormat)] = &[
        ("small.png", (160, 120), DiagramPictureFormat::Png),
        ("photo.jpg", (120, 90), DiagramPictureFormat::Jpeg),
        ("wide.png", (1600, 400), DiagramPictureFormat::Png),
        ("tall.png", (10, 1000), DiagramPictureFormat::Png),
        ("oversize.png", (3200, 2400), DiagramPictureFormat::Png),
        ("one-by-one.png", (1, 1), DiagramPictureFormat::Png),
    ];

    for &(file, expected_px, expected_fmt) in cases {
        let mut s = new_drawing();
        let page_before = diagram_of(&mut s).page;
        assert!(!s.with(|e, _| e.is_dirty()), "{file}: starts clean");

        // Trigger through the menu command (`vsdx.picture.file`) -> `pick_image_paths`.
        s.menu("vsdx.picture.file");
        assert!(s.did_prompt_for_paths(), "{file}: vsdx.picture.file prompts via pick_image_paths");
        let path = fixture(file);
        s.respond_path_prompt(move |opts| {
            assert!(opts.files && !opts.directories && !opts.multiple, "{file}: single-file picker");
            Some(vec![path])
        });
        // Wait for async spawn_in task to finish reading and committing.
        for _ in 0..10 {
            s.wait(20);
            s.settle();
            if diagram_of(&mut s).shapes.len() == 1 {
                break;
            }
        }

        let d = diagram_of(&mut s);
        assert_eq!(d.shapes.len(), 1, "{file}: one picture shape inserted");
        assert_eq!(d.page, page_before, "{file}: page size does not grow on insert");
        assert!(s.with(|e, _| e.is_dirty()), "{file}: document marked dirty");

        let shape = &d.shapes[0];
        let pic = shape.picture.as_ref().expect("shape carries DiagramPicture");
        assert_eq!(pic.format, expected_fmt, "{file}: stored format");
        assert_eq!(pic.pixels, expected_px, "{file}: stored pixel dimensions");

        // Compare against the exact 3-screen 96 dpi formula (72/96 pt/px, fit within page).
        let (exp_w, exp_h) = fit_picture_size(expected_px, page_before);
        let raw_w = f64::from(expected_px.0) * 0.75;
        let raw_h = f64::from(expected_px.1) * 0.75;
        let scale = (page_before.0 / raw_w).min(page_before.1 / raw_h).min(1.0);
        let ref_w = (raw_w * scale).max(ibis_doc_model::diagram::MIN_SHAPE);
        let ref_h = (raw_h * scale).max(ibis_doc_model::diagram::MIN_SHAPE);
        assert!((exp_w - ref_w).abs() < 0.01 && (exp_h - ref_h).abs() < 0.01);
        assert!(
            (shape.width - exp_w).abs() < 0.5 && (shape.height - exp_h).abs() < 0.5,
            "{file}: size ({}, {}) != expected ({exp_w}, {exp_h})",
            shape.width,
            shape.height
        );
        assert!(
            shape.x >= 0.0 && shape.y >= 0.0 && shape.right() <= page_before.0 + 0.01 && shape.bottom() <= page_before.1 + 0.01,
            "{file}: fits inside page {page_before:?}: ({}, {}, {}, {})",
            shape.x,
            shape.y,
            shape.width,
            shape.height
        );

        let selected = s.with(|e, _| e.format_state::<vsdx_editor::State>().and_then(|st| st.selection));
        assert_eq!(selected, Some(shape.id), "{file}: newly inserted picture is selected");

        if file == "small.png" {
            let rgb = center_rgb_in_screenshot(&mut s, shape.x, shape.y, shape.width, shape.height, "k0230-t13a-small");
            assert!(rgb_close(rgb, [220, 40, 40], 25), "T13a: small.png draws red center pixel, got {rgb:?}");
        }
    }
}

/// T13b: 挿入 > 画像 > ファイルから… on the drawing screen matches DOCX/XLSX/PPTX submenu and item labels,
/// invokes the picker, and leaves the diagram untouched when cancelled.
fn t13b_menu_insert_image_file() {
    let mut ref_labels = Vec::new();
    for (file, expected_id, check_item_label) in [
        ("test/editing/docx-report.docx", "docx.picture.file", true),
        ("test/editing/xlsx-sales.xlsx", "xlsx.insert-picture-over-cells", false),
        ("test/editing/pptx-plan.pptx", "image.file", true),
    ] {
        let mut s = Scenario::open(file);
        let (sub_label, items) = find_insert_image_submenu(&mut s).unwrap_or_else(|| panic!("{file}: missing insert.image submenu"));
        let item_label = items
            .into_iter()
            .find(|(id, _)| id == expected_id)
            .map(|(_, label)| label)
            .unwrap_or_else(|| panic!("{file}: missing {expected_id}"));
        ref_labels.push((sub_label, item_label, check_item_label));
    }

    let mut s = new_drawing();
    let (vsdx_sub_label, vsdx_items) = find_insert_image_submenu(&mut s).expect("T13b: VSDX has insert.image submenu");
    assert_eq!(vsdx_items.len(), 1, "T13b: VSDX insert.image has only vsdx.picture.file: {vsdx_items:?}");
    assert_eq!(vsdx_items[0].0, "vsdx.picture.file");

    for (sub_label, item_label, check_item_label) in &ref_labels {
        assert_eq!(&vsdx_sub_label, sub_label, "T13b: submenu label matches other screens");
        if *check_item_label {
            let resolved = if item_label.starts_with("menu.") { text(item_label).to_string() } else { item_label.clone() };
            assert_eq!(vsdx_items[0].1, resolved, "T13b: file item label matches DOCX/PPTX");
        }
    }

    // Cancel picker -> no change, remains clean.
    s.menu("vsdx.picture.file");
    assert!(s.did_prompt_for_paths(), "T13b: menu opens native image picker");
    s.respond_path_prompt(|_| None);
    s.wait(30);
    s.settle();
    assert!(diagram_of(&mut s).shapes.is_empty(), "T13b: cancel leaves diagram empty");
    assert!(!s.with(|e, _| e.is_dirty()), "T13b: cancel does not mark dirty");
}

/// T13d: Select, nudge with arrow keys, aspect-locked corner resize (RV5), connector attachment,
/// delete (removing attached connector), 1-step Undo/Redo, label-edit/quick-color guard, and
/// `Arc<[u8]>` sharing across 50 undo snapshots.
fn t13d_edit_resize_connector_undo() {
    let mut s = new_drawing();
    let png = std::fs::read(fixture("small.png")).unwrap();

    // Place a normal shape first, then a picture shape.
    s.update(|e, _, cx| vsdx_editor::place_stencil(e, "vsdx-stencil-process", cx));
    let rect_id = diagram_of(&mut s).shapes[0].id;
    let pic_id = s
        .update(|e, _, cx| insert_picture_bytes(e, "small.png", png.clone(), Some((460.0, 220.0)), cx))
        .expect("picture inserted");

    let initial = diagram_of(&mut s).shape(pic_id).unwrap().clone();
    let initial_aspect = initial.width / initial.height;

    // Label edit must not turn a picture shape into a labelled box.
    s.update(|e, _, cx| {
        vsdx_editor::begin_label_edit(e, pic_id, cx);
    });
    assert!(s.with(|e, _| e.format_state::<vsdx_editor::State>().is_some_and(|st| st.label_edit.is_none())), "picture refuses label edit");

    // Arrow key move (Right +1, Shift+Right +10).
    s.key("right");
    assert!((diagram_of(&mut s).shape(pic_id).unwrap().x - (initial.x + 1.0)).abs() < 0.01, "Right moves +1 pt");
    s.key("shift-right");
    assert!((diagram_of(&mut s).shape(pic_id).unwrap().x - (initial.x + 11.0)).abs() < 0.01, "Shift+Right moves +10 pt");

    // Corner resize (SE corner dragged unevenly dx=+60, dy=+5): aspect ratio must remain locked (RV5).
    let before_resize = diagram_of(&mut s).shape(pic_id).unwrap().clone();
    let se = vsdx_editor::handles(&before_resize)
        .into_iter()
        .find(|(c, _, _)| *c == Corner::SouthEast)
        .unwrap();
    s.update(|e, _, cx| {
        vsdx_editor::press(e, se.1, se.2, cx);
        vsdx_editor::drag_to(e, se.1 + 60.0, se.2 + 5.0, cx);
        vsdx_editor::release(e, cx);
    });
    let after_resize = diagram_of(&mut s).shape(pic_id).unwrap().clone();
    assert!(after_resize.width > before_resize.width + 40.0, "SE resize grew width");
    assert!(
        ((after_resize.width / after_resize.height) - initial_aspect).abs() < 0.02,
        "RV5: aspect ratio preserved on corner resize: before={initial_aspect}, after={}",
        after_resize.width / after_resize.height
    );

    // Connect rect -> picture using the connector tool.
    let rect_shape = diagram_of(&mut s).shape(rect_id).unwrap().clone();
    s.update(|e, _, cx| {
        vsdx_editor::set_tool(e, Tool::Connect((false, true)), cx);
        vsdx_editor::press(e, rect_shape.right() - 2.0, rect_shape.y + rect_shape.height * 0.5, cx);
        vsdx_editor::drag_to(e, after_resize.x + 2.0, after_resize.y + after_resize.height * 0.5, cx);
        vsdx_editor::release(e, cx);
        vsdx_editor::set_tool(e, Tool::Select, cx);
    });
    assert_eq!(diagram_of(&mut s).connectors.len(), 1, "connector attached to picture");
    assert_eq!(diagram_of(&mut s).connectors[0].end.0, pic_id);

    // Select picture and delete -> both picture and its connector are removed in 1 step.
    s.update(|e, _, cx| {
        vsdx_editor::press(e, after_resize.x + 10.0, after_resize.y + 10.0, cx);
        vsdx_editor::release(e, cx);
    });
    s.key("delete");
    assert!(diagram_of(&mut s).shape(pic_id).is_none(), "Delete removes picture");
    assert!(diagram_of(&mut s).connectors.is_empty(), "Delete removes connector attached to picture");

    // Undo restores picture + connector in 1 step; Redo deletes again; Undo brings back.
    s.key("cmd-z");
    assert!(diagram_of(&mut s).shape(pic_id).is_some() && diagram_of(&mut s).connectors.len() == 1, "Undo restores picture and connector");
    s.key("cmd-shift-z");
    assert!(diagram_of(&mut s).shape(pic_id).is_none(), "Redo deletes picture again");
    s.key("cmd-z");
    assert!(diagram_of(&mut s).shape(pic_id).is_some(), "Undo brings picture back");

    // 50 undo steps of moving the picture: every snapshot shares the exact same Arc<[u8]> allocation.
    let orig_ptr = diagram_of(&mut s).shape(pic_id).unwrap().picture.as_ref().unwrap().bytes.as_ptr();
    s.update(|e, _, cx| {
        vsdx_editor::press(e, after_resize.x + 10.0, after_resize.y + 10.0, cx);
        vsdx_editor::release(e, cx);
    });
    for _ in 0..50 {
        s.key("right");
    }
    let after_50 = diagram_of(&mut s);
    let pic_arc = &after_50.shape(pic_id).unwrap().picture.as_ref().unwrap().bytes;
    assert_eq!(pic_arc.as_ptr(), orig_ptr, "T13d: 50 snapshots keep the exact same Arc<[u8]> pointer");
    assert!(
        Arc::strong_count(pic_arc) >= 50,
        "T13d: Arc<[u8]> is shared across 50 undo snapshots (strong_count={})",
        Arc::strong_count(pic_arc)
    );
}

/// T13e: Saving `.vsdx` writes `ForeignData` (Bitmap) + `visio/media/imageN.*` + `page1.xml.rels` +
/// `[Content_Types].xml` defaults, deduplicates identical image bytes, reopens as editable `Kind::Diagram`
/// with identical placement/Z-order/connectors, and re-saves byte-identically (T65).
fn t13e_save_reopen_deterministic() {
    let mut s = new_drawing();
    let png = std::fs::read(fixture("small.png")).unwrap();
    let jpg = std::fs::read(fixture("photo.jpg")).unwrap();

    s.update(|e, _, cx| {
        vsdx_editor::place_stencil(e, "vsdx-stencil-process", cx);
        let p1 = insert_picture_bytes(e, "small.png", png.clone(), Some((300.0, 200.0)), cx).unwrap();
        let _p2 = insert_picture_bytes(e, "small-copy.png", png.clone(), Some((460.0, 200.0)), cx).unwrap();
        let p3 = insert_picture_bytes(e, "photo.jpg", jpg.clone(), Some((300.0, 360.0)), cx).unwrap();
        let mut d = (*vsdx_editor::diagram_of(e)).clone();
        let rect_id = d.shapes[0].id;
        d.connect((rect_id, DiagramSide::Right), (p1, DiagramSide::Left), (false, true)).unwrap();
        d.connect((p1, DiagramSide::Bottom), (p3, DiagramSide::Top), (true, false)).unwrap();
        vsdx_editor::commit(e, d, cx);
    });

    let before = diagram_of(&mut s).renumbered();
    let path1 = s.save_as("k0230_t13e.vsdx");
    let bytes1 = std::fs::read(&path1).unwrap();

    // Inspect ZIP structure.
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(Arc::from(bytes1.clone())).unwrap();
    let read_zip_str = |name: &str| {
        let entry = zip.entries().iter().find(|e| e.name == name).unwrap();
        String::from_utf8(zip.read(entry).unwrap()).unwrap()
    };
    let media: Vec<&str> = zip.entries().iter().map(|e| e.name.as_str()).filter(|n| n.starts_with("visio/media/")).collect();
    assert_eq!(media, vec!["visio/media/image1.png", "visio/media/image2.jpg"], "T13e: duplicate PNG shares image1.png");
    let page_xml = read_zip_str("visio/pages/page1.xml");
    assert!(page_xml.contains(r#"Type="Foreign""#) && page_xml.contains(r#"ForeignType="Bitmap""#), "T13e: page1.xml has ForeignData Bitmap");
    let rels = read_zip_str("visio/pages/_rels/page1.xml.rels");
    assert!(rels.contains("../media/image1.png") && rels.contains("../media/image2.jpg"), "T13e: page1.xml.rels links media");
    let ct = read_zip_str("[Content_Types].xml");
    assert!(ct.contains(r#"Extension="png""#) && ct.contains(r#"Extension="jpg""#), "T13e: [Content_Types].xml declares png/jpg");

    // Reopen as editable diagram and verify complete equality (allowing f32 roundtrip tolerance) + T65 byte determinism.
    s.reload_saved();
    assert_eq!(s.with(|e, _| e.format.kind()), Kind::Diagram, "T13e: reopens as editable diagram");
    let after = diagram_of(&mut s);
    assert_eq!(after.page, before.page, "T13e: page matches");
    assert_eq!(after.connectors, before.connectors, "T13e: connectors match");
    assert_eq!(after.shapes.len(), before.shapes.len(), "T13e: shape count matches");
    for (a, b) in after.shapes.iter().zip(before.shapes.iter()) {
        assert_eq!((a.id, a.kind, a.fill, a.text_color, &a.label, &a.picture), (b.id, b.kind, b.fill, b.text_color, &b.label, &b.picture), "T13e: shape {} attributes match", b.id);
        assert!(
            (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3 && (a.width - b.width).abs() < 1e-3 && (a.height - b.height).abs() < 1e-3,
            "T13e: shape {} frame ({}, {}, {}, {}) != ({}, {}, {}, {})",
            b.id, a.x, a.y, a.width, a.height, b.x, b.y, b.width, b.height
        );
    }

    let path2 = s.save_as("k0230_t13e_again.vsdx");
    let bytes2 = std::fs::read(&path2).unwrap();
    assert_eq!(bytes1, bytes2, "T13e / T65: saving again produces byte-identical .vsdx");
}

/// T13f: PDF export (`write_pdf` -> `--export pdf`) places every picture at the exact screen position
/// and size, with matching center colors for opaque PNG, JPEG, and alpha PNG.
fn t13f_pdf_export_fidelity() {
    let mut s = new_drawing();
    let png = std::fs::read(fixture("small.png")).unwrap();
    let jpg = std::fs::read(fixture("photo.jpg")).unwrap();
    let alpha = std::fs::read(fixture("alpha.png")).unwrap();

    let (id_png, id_jpg, id_alpha) = s.update(|e, _, cx| {
        vsdx_editor::place_stencil(e, "vsdx-stencil-process", cx);
        let a = insert_picture_bytes(e, "small.png", png, Some((260.0, 180.0)), cx).unwrap();
        let b = insert_picture_bytes(e, "photo.jpg", jpg, Some((460.0, 180.0)), cx).unwrap();
        let c = insert_picture_bytes(e, "alpha.png", alpha, Some((260.0, 340.0)), cx).unwrap();
        (a, b, c)
    });
    s.settle();

    let d = diagram_of(&mut s);
    let sp = d.shape(id_png).unwrap().clone();
    let sj = d.shape(id_jpg).unwrap().clone();
    let sa = d.shape(id_alpha).unwrap().clone();

    // Screen center colors match source images.
    let scr_red = center_rgb_in_screenshot(&mut s, sp.x, sp.y, sp.width, sp.height, "k0230-t13f-screen-red");
    let scr_blue = center_rgb_in_screenshot(&mut s, sj.x, sj.y, sj.width, sj.height, "k0230-t13f-screen-blue");
    assert!(rgb_close(scr_red, [220, 40, 40], 25), "T13f: screen red center {scr_red:?}");
    assert!(rgb_close(scr_blue, [30, 90, 210], 25), "T13f: screen blue center {scr_blue:?}");

    // Export to real PDF via `BaseEditor::write_pdf` (`--export pdf` path).
    let dir = repo_root().join("target/scenario/k0230-t13f");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("diagram-pictures.pdf");
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("T13f: write_pdf job created");
    job().expect("T13f: PDF exported");
    let pdf_bytes = std::fs::read(&out).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF"), "T13f: output is a PDF");

    // Parse exported PDF with `ibis_pdf` and inspect all image commands (bounds + center pixel color).
    let mut pdf = ibis_pdf::PdfContainer::from_bytes(pdf_bytes).expect("T13f: PdfContainer opens exported PDF");
    let scene = ibis_pdf::interpret::interpret_page_scene(&mut pdf, 0).expect("T13f: interpret_page_scene(0)");
    let mut drawn: Vec<(ibis_pdf::PdfRect, [u8; 3])> = Vec::new();
    for cmd in &scene.display_list {
        match cmd {
            ibis_pdf::DisplayCmd::DrawImage { bounds, width, height, rgba } => {
                let cx = (*width / 2) as usize;
                let cy = (*height / 2) as usize;
                let idx = (cy * (*width as usize) + cx) * 4;
                drawn.push((*bounds, [rgba[idx], rgba[idx + 1], rgba[idx + 2]]));
            }
            ibis_pdf::DisplayCmd::DrawPicture { bounds, bytes, .. } => {
                let img = image::load_from_memory(bytes).expect("PDF DrawPicture decodes").to_rgba8();
                let p = img.get_pixel(img.width() / 2, img.height() / 2);
                drawn.push((*bounds, [p[0], p[1], p[2]]));
            }
            _ => {}
        }
    }
    assert_eq!(drawn.len(), 3, "T13f: exported PDF contains all 3 pictures: {drawn:?}");

    for (label, shape, expected_rgb) in [
        ("small.png", &sp, Some([220u8, 40, 40])),
        ("photo.jpg", &sj, Some([30u8, 90, 210])),
        ("alpha.png", &sa, None),
    ] {
        let hit = drawn
            .iter()
            .find(|(b, _)| {
                (f64::from(b.x0) - shape.x).abs() < 1.5
                    && (f64::from(b.y0) - shape.y).abs() < 1.5
                    && (f64::from(b.x1) - shape.right()).abs() < 1.5
                    && (f64::from(b.y1) - shape.bottom()).abs() < 1.5
            })
            .unwrap_or_else(|| panic!("T13f: PDF missing {label} at ({}, {}, {}, {}); got {drawn:?}", shape.x, shape.y, shape.right(), shape.bottom()));
        if let Some(exp) = expected_rgb {
            assert!(rgb_close(hit.1, exp, 30), "T13f: PDF center color for {label} {:?} != {exp:?}", hit.1);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T13g: Non-PNG/JPEG formats (GIF, BMP, SVG, TIFF, EMF, WMF, CMYK JPEG, EXIF-rotated JPEG) convert
/// cleanly to PNG with user notification, save as PNG parts, and render; broken / 0-byte / over-limit
/// pixel inputs are refused with notification and leave `dirty` false.
fn t13g_formats_and_invalid() {
    let convertible = [
        "sample.gif",
        "sample.bmp",
        "sample.svg",
        "sample.tif",
        "sample.emf",
        "sample.wmf",
        "cmyk.jpg",
        "exif-rot90.jpg",
    ];
    let converted_notice = text("vsdx.picture.converted-to-png");
    let failed_notice = text("vsdx.picture.insert-failed");

    for file in convertible {
        let mut s = new_drawing();
        let data = std::fs::read(fixture(file)).unwrap();
        let id = s
            .update(|e, _, cx| insert_picture_bytes(e, file, data, None, cx))
            .unwrap_or_else(|| panic!("T13g: {file} should convert and insert"));
        let status = s.with(|e, _| e.status.clone());
        assert_eq!(status.as_deref(), Some(converted_notice.as_str()), "T13g: {file} reports PNG conversion notice");

        let d = diagram_of(&mut s);
        let pic = d.shape(id).unwrap().picture.as_ref().unwrap();
        assert_eq!(pic.format, DiagramPictureFormat::Png, "T13g: {file} stored as PNG");
        assert!(pic.bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "T13g: {file} bytes have PNG signature");
        if file == "exif-rot90.jpg" {
            // Original 120x60 with EXIF orientation 6 (90° CW) becomes 60x120 after baking orientation.
            assert_eq!(pic.pixels, (60, 120), "T13g: exif-rot90.jpg orientation baked into pixels");
        }

        // Roundtrip save + VsdxContainer scene check.
        let saved = ibis_vsdx::diagram::to_vsdx(&d).unwrap();
        let zip = ibis_formats::ibis_ooxml::zip::Archive::new(Arc::from(saved.clone())).unwrap();
        assert!(zip.entries().iter().any(|e| e.name == "visio/media/image1.png"), "T13g: {file} saved as image1.png");
        let reopened = ibis_vsdx::diagram::from_vsdx(&saved).unwrap();
        assert_eq!(reopened.shapes.len(), 1);
        let container = ibis_vsdx::VsdxContainer::from_bytes(Arc::from(saved)).unwrap();
        let scene = container.interpret_page_scene(0).unwrap();
        assert!(
            scene.display_list.iter().any(|c| matches!(c, ibis_pdf::DisplayCmd::DrawPicture { .. })),
            "T13g: {file} renders via VsdxContainer"
        );
    }

    // Invalid inputs: corrupted, 0-byte, and over-pixel-limit PNG.
    for bad in ["broken.png", "empty.png", "too-large-pixels.png"] {
        let mut s = new_drawing();
        let data = std::fs::read(fixture(bad)).unwrap();
        let res = s.update(|e, _, cx| insert_picture_bytes(e, bad, data, None, cx));
        assert!(res.is_none(), "T13g: {bad} must be rejected");
        assert!(diagram_of(&mut s).shapes.is_empty(), "T13g: {bad} adds no shape");
        assert!(!s.with(|e, _| e.is_dirty()), "T13g: {bad} does not mark document dirty");
        let status = s.with(|e, _| e.status.clone());
        assert_eq!(status.as_deref(), Some(failed_notice.as_str()), "T13g: {bad} notifies user");
    }
}

/// T13h: Existing shapes/connectors/colors/labels/page size are untouched when a picture is added,
/// and a diagram containing only picture shapes (zero regular shapes) saves, reopens, and exports to PDF.
fn t13h_untouched_and_picture_only() {
    // Part 1: existing diagram parts remain untouched.
    let mut s = new_drawing();
    let mut d = Diagram::new();
    let a = d.place(DiagramShapeKind::RoundedRectangle, 40.0, 40.0, 120.0, 60.0, [0x44, 0x72, 0xc4], "開始").unwrap();
    let b = d.place(DiagramShapeKind::Diamond, 220.0, 35.0, 110.0, 70.0, [0xed, 0x7d, 0x31], "分岐").unwrap();
    d.set_text_color(b, [0xff, 0xff, 0xff]).unwrap();
    d.connect((a, DiagramSide::Right), (b, DiagramSide::Left), (false, true)).unwrap();
    let snapshot_before = d.clone();
    s.update(|e, _, cx| vsdx_editor::commit(e, d, cx));

    let png = std::fs::read(fixture("small.png")).unwrap();
    s.update(|e, _, cx| insert_picture_bytes(e, "small.png", png.clone(), Some((460.0, 260.0)), cx).unwrap());
    s.save_as("k0230_t13h_mixed.vsdx");
    s.reload_saved();
    let after = diagram_of(&mut s);
    assert_eq!(after.page, snapshot_before.page, "T13h: page unchanged");
    assert_eq!(after.shapes[0], snapshot_before.shapes[0], "T13h: shape 0 untouched");
    assert_eq!(after.shapes[1], snapshot_before.shapes[1], "T13h: shape 1 untouched");
    assert_eq!(after.connectors, snapshot_before.connectors, "T13h: connectors untouched");
    assert!(after.shapes[2].is_picture(), "T13h: picture shape preserved");
    drop(s);

    // Part 2: picture-only diagram (0 regular shapes) saves, reopens, and exports to PDF.
    let mut s2 = new_drawing();
    s2.update(|e, _, cx| insert_picture_bytes(e, "small.png", png, None, cx).unwrap());
    s2.save_as("k0230_t13h_only_pic.vsdx");
    s2.reload_saved();
    assert_eq!(s2.with(|e, _| e.format.kind()), Kind::Diagram);
    assert_eq!(diagram_of(&mut s2).shapes.len(), 1);
    assert!(diagram_of(&mut s2).shapes[0].is_picture());

    let dir = repo_root().join("target/scenario/k0230-t13h");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pdf_path = dir.join("only-pic.pdf");
    let job = s2.with(|e, _| e.write_pdf(pdf_path.clone())).expect("T13h: picture-only PDF job");
    job().expect("T13h: picture-only PDF written");
    assert!(std::fs::read(&pdf_path).unwrap().starts_with(b"%PDF"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T13i: A Visio-authored `.vsdx` containing a bitmap picture still opens in read-only preview (`Kind::Pdf`)
/// with the 4 read-only drawing menus and does not crash.
fn t13i_visio_authored_readonly() {
    let mut s = Scenario::open("test/editing/k0230/visio-authored-picture.vsdx");
    assert_eq!(s.with(|e, _| e.format.kind()), Kind::Pdf, "T13i: Visio-authored picture vsdx opens in preview");
    let menus: Vec<MenuId> = s.with(|e, _| e.menu_bar_menus().menus.iter().map(|(id, _)| *id).collect());
    assert_eq!(menus, vec![MenuId::File, MenuId::Edit, MenuId::Window, MenuId::Help], "T13i: read-only preview keeps 4 menus");
}

/// Generate a valid opaque PNG whose encoded size is at least ~`min_bytes` using pseudo-random RGB noise
/// (low zlib compressibility) seeded by `seed`, while staying well within pixel limits.
fn noisy_png(width: u32, height: u32, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for chunk in rgb.chunks_exact_mut(3) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        chunk[0] = (state & 0xff) as u8;
        chunk[1] = ((state >> 8) & 0xff) as u8;
        chunk[2] = ((state >> 16) & 0xff) as u8;
    }
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(enc, &rgb, width, height, image::ExtendedColorType::Rgb8).unwrap();
    out
}

/// T13k: 20 pictures roundtrip; 2,000 total item boundary rejects item 2,001 with notice;
/// `MAX_PAGE_ENCODED` (16 MiB) budget admits pictures up to the limit, refuses the overflowing one with notice,
/// and the saved `.vsdx` reopens cleanly.
fn t13k_limits_and_budgets() {
    let limit_notice = text("vsdx.picture.limit-exceeded");

    // 1. 20 pictures roundtrip.
    {
        let mut s = new_drawing();
        let png = std::fs::read(fixture("small.png")).unwrap();
        for i in 0..20 {
            let x = 60.0 + (i % 5) as f64 * 120.0;
            let y = 60.0 + (i / 5) as f64 * 100.0;
            let id = s.update(|e, _, cx| insert_picture_bytes(e, "small.png", png.clone(), Some((x, y)), cx));
            assert!(id.is_some(), "T13k: picture #{i} inserted");
        }
        assert_eq!(diagram_of(&mut s).shapes.len(), 20);
        let bytes = ibis_vsdx::diagram::to_vsdx(&diagram_of(&mut s)).unwrap();
        let reopened = ibis_vsdx::diagram::from_vsdx(&bytes).unwrap();
        assert_eq!(reopened.shapes.len(), 20, "T13k: all 20 pictures reopen");
    }

    // 2. 2,000 item limit boundary: 1,999 shapes -> 1 picture succeeds (2,000), next is refused.
    {
        let mut s = new_drawing();
        let mut d = Diagram::new();
        for i in 0..(ibis_vsdx::write::MAX_DRAWING_ITEMS - 1) {
            let x = 20.0 + (i % 40) as f64 * 20.0;
            let y = 20.0 + (i / 40) as f64 * 12.0;
            d.place(DiagramShapeKind::Rectangle, x, y, 16.0, 10.0, [0x44, 0x72, 0xc4], "").unwrap();
        }
        s.update(|e, _, cx| vsdx_editor::commit(e, d, cx));

        let png = std::fs::read(fixture("small.png")).unwrap();
        let ok_2000 = s.update(|e, _, cx| insert_picture_bytes(e, "small.png", png.clone(), None, cx));
        assert!(ok_2000.is_some(), "T13k: 2000th item succeeds");
        assert_eq!(diagram_of(&mut s).shapes.len(), ibis_vsdx::write::MAX_DRAWING_ITEMS);

        let rej_2001 = s.update(|e, _, cx| insert_picture_bytes(e, "small.png", png, None, cx));
        assert!(rej_2001.is_none(), "T13k: 2001st item rejected");
        assert_eq!(s.with(|e, _| e.status.clone()).as_deref(), Some(limit_notice.as_str()), "T13k: 2001st item notifies limit");
        assert_eq!(diagram_of(&mut s).shapes.len(), ibis_vsdx::write::MAX_DRAWING_ITEMS);
        let bytes = ibis_vsdx::diagram::to_vsdx(&diagram_of(&mut s)).unwrap();
        assert_eq!(ibis_vsdx::diagram::from_vsdx(&bytes).unwrap().shapes.len(), ibis_vsdx::write::MAX_DRAWING_ITEMS);
    }

    // 3. 16 MiB total encoded media budget (`MAX_PAGE_ENCODED`): ~3.6 MiB noisy PNGs fit 4 times (~14.4 MiB),
    //    5th (~18 MiB) is rejected with notice, and the 4-picture diagram saves and reopens cleanly.
    {
        let mut s = new_drawing();
        let chunk = noisy_png(1100, 1100, 42);
        assert!(
            chunk.len() > 3_000_000 && chunk.len() < 4_500_000,
            "setup: noisy PNG is ~3.6 MiB, got {} bytes",
            chunk.len()
        );
        let max_fit = ibis_vsdx::write::MAX_PAGE_ENCODED / chunk.len();
        assert!(max_fit >= 3 && max_fit <= 5, "setup: expected 3..=5 chunks to fit in 16 MiB, got {max_fit}");

        for i in 0..max_fit {
            let id = s.update(|e, _, cx| insert_picture_bytes(e, "big.png", chunk.clone(), None, cx));
            assert!(id.is_some(), "T13k: chunk #{i} within 16 MiB budget succeeds");
        }
        let overflow = s.update(|e, _, cx| insert_picture_bytes(e, "big-overflow.png", chunk.clone(), None, cx));
        assert!(overflow.is_none(), "T13k: overflowing 16 MiB budget is rejected");
        assert_eq!(s.with(|e, _| e.status.clone()).as_deref(), Some(limit_notice.as_str()), "T13k: 16 MiB overflow notifies limit");
        assert_eq!(diagram_of(&mut s).shapes.len(), max_fit);

        let bytes = ibis_vsdx::diagram::to_vsdx(&diagram_of(&mut s)).unwrap();
        let reopened = ibis_vsdx::diagram::from_vsdx(&bytes).unwrap();
        assert_eq!(reopened.shapes.len(), max_fit, "T13k: saved diagram at budget limit reopens cleanly");
    }
}

/// T13c (RV3 / R10): VSDX drag-and-drop through the unified shell `handle_external_drop` and
/// `handle_web_drop` entrypoints: drop-centered placement, edge/outside clamping, oversized shrink,
/// multi-image `PASTE_OFFSET` (14.4 pt) cascade with undo, 50%/200% zoom + scroll accuracy, empty
/// diagram drop, and guards (invalid/0-byte, modal dialog open, read-only, Visio preview `Kind::Pdf`).
fn t13c_vsdx_drop_wiring() {
    // 1. Empty diagram: center drop places 160x120 px (120x90 pt) centered at drop point.
    {
        let mut s = new_drawing();
        assert!(diagram_of(&mut s).shapes.is_empty(), "T13c: starts empty");
        let (wx, wy) = s.with(|e, _| vsdx_editor::window_point(e, 360.0, 280.0)).expect("window_point");
        let path = fixture("small.png");
        s.update(|e, w, cx| e.handle_external_drop(&[path], point(px(wx), px(wy)), w, cx));
        s.settle();

        let d = diagram_of(&mut s);
        assert_eq!(d.shapes.len(), 1, "T13c: 1 picture inserted on empty diagram");
        let sh = &d.shapes[0];
        assert!(sh.is_picture());
        assert!((sh.width - 120.0).abs() < 0.5 && (sh.height - 90.0).abs() < 0.5, "T13c: 96dpi size got ({}, {})", sh.width, sh.height);
        let cx_pt = sh.x + sh.width / 2.0;
        let cy_pt = sh.y + sh.height / 2.0;
        assert!((cx_pt - 360.0).abs() < 1.5 && (cy_pt - 280.0).abs() < 1.5, "T13c: center ({cx_pt}, {cy_pt}) != (360, 280)");

        // Web drop path (R10): same bytes & position produce the same placement.
        let png_bytes = std::fs::read(fixture("small.png")).unwrap();
        let (wx2, wy2) = s.with(|e, _| vsdx_editor::window_point(e, 240.0, 200.0)).expect("window_point");
        s.update(|e, w, cx| e.handle_web_drop(vec![("small.png".into(), png_bytes)], point(px(wx2), px(wy2)), w, cx));
        s.settle();
        let d2 = diagram_of(&mut s);
        assert_eq!(d2.shapes.len(), 2, "T13c: handle_web_drop inserts 2nd picture");
        let sh2 = &d2.shapes[1];
        assert!(((sh2.x + sh2.width / 2.0) - 240.0).abs() < 1.5 && ((sh2.y + sh2.height / 2.0) - 200.0).abs() < 1.5);
    }

    // 2. Outside-page clamping (top-left & bottom-right) and oversized image shrink inside visible area.
    {
        let mut s = new_drawing();
        let page = diagram_of(&mut s).page;
        let (ox, oy) = s.with(|e, _| vsdx_editor::window_point(e, 0.0, 0.0)).expect("origin");
        let small = fixture("small.png");
        s.update(|e, w, cx| e.handle_external_drop(&[small.clone()], point(px(ox - 50.0), px(oy - 50.0)), w, cx));
        let (bx, by) = s.with(|e, _| vsdx_editor::window_point(e, page.0 + 40.0, page.1 + 40.0)).expect("bottom-right");
        s.update(|e, w, cx| e.handle_external_drop(&[small], point(px(bx), px(by)), w, cx));
        let big = fixture("oversize.png");
        let (mx, my) = s.with(|e, _| vsdx_editor::window_point(e, page.0 / 2.0, page.1 / 2.0)).expect("mid");
        s.update(|e, w, cx| e.handle_external_drop(&[big], point(px(mx), px(my)), w, cx));
        s.settle();

        let d = diagram_of(&mut s);
        assert_eq!(d.shapes.len(), 3, "T13c: clamp + oversized inserted 3 pictures");
        for (idx, sh) in d.shapes.iter().enumerate() {
            assert!(sh.x >= -0.01 && sh.y >= -0.01, "T13c shape #{idx} top-left inside page: ({}, {})", sh.x, sh.y);
            assert!(sh.right() <= page.0 + 0.5 && sh.bottom() <= page.1 + 0.5, "T13c shape #{idx} bottom-right inside page: ({}, {}) vs {page:?}", sh.right(), sh.bottom());
        }
        // Oversized 3200x2400 (4:3 aspect) shrunk within visible area, keeping 4:3 ratio.
        let big_sh = &d.shapes[2];
        let aspect = big_sh.width / big_sh.height;
        assert!((aspect - 4.0 / 3.0).abs() < 0.05, "T13c: oversized aspect preserved: {aspect}");
    }

    // 3. Multi-image drop: 3 files cascade by PASTE_OFFSET (14.4 pt) and undo step-by-step.
    {
        let mut s = new_drawing();
        let (wx, wy) = s.with(|e, _| vsdx_editor::window_point(e, 300.0, 220.0)).expect("window_point");
        let paths = vec![fixture("small.png"), fixture("photo.jpg"), fixture("alpha.png")];
        s.update(|e, w, cx| e.handle_external_drop(&paths, point(px(wx), px(wy)), w, cx));
        s.settle();

        let d = diagram_of(&mut s);
        assert_eq!(d.shapes.len(), 3, "T13c: 3 pictures dropped at once");
        let paste_pt = crate::shell::shape_items::PASTE_OFFSET as f64 / (ibis_doc_model::EMU_PER_INCH as f64 / 72.0);
        let c0 = (d.shapes[0].x + d.shapes[0].width / 2.0, d.shapes[0].y + d.shapes[0].height / 2.0);
        let c1 = (d.shapes[1].x + d.shapes[1].width / 2.0, d.shapes[1].y + d.shapes[1].height / 2.0);
        let c2 = (d.shapes[2].x + d.shapes[2].width / 2.0, d.shapes[2].y + d.shapes[2].height / 2.0);
        assert!(((c1.0 - c0.0) - paste_pt).abs() < 0.5 && ((c1.1 - c0.1) - paste_pt).abs() < 0.5, "T13c: 2nd cascaded by {paste_pt}pt: {c0:?} -> {c1:?}");
        assert!(((c2.0 - c1.0) - paste_pt).abs() < 0.5 && ((c2.1 - c1.1) - paste_pt).abs() < 0.5, "T13c: 3rd cascaded by {paste_pt}pt: {c1:?} -> {c2:?}");

        s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
        assert_eq!(diagram_of(&mut s).shapes.len(), 2, "T13c: undo removes 3rd");
        s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
        assert_eq!(diagram_of(&mut s).shapes.len(), 1, "T13c: undo removes 2nd");
        s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
        assert_eq!(diagram_of(&mut s).shapes.len(), 0, "T13c: undo removes 1st");
    }

    // 4. Zoom 200% + scroll, and zoom 50%: dropped picture centers accurately at page coordinate.
    {
        let mut s = new_drawing();
        s.update(|e, _, cx| {
            e.zoom = Some(2.0);
            cx.notify();
        });
        s.settle();
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(-180.0), px(-120.0)));
            cx.notify();
        });
        s.settle();
        let (wx, wy) = s.with(|e, _| vsdx_editor::window_point(e, 340.0, 160.0)).expect("200% window_point");
        let small = fixture("small.png");
        s.update(|e, w, cx| e.handle_external_drop(&[small.clone()], point(px(wx), px(wy)), w, cx));
        s.settle();
        let sh = &diagram_of(&mut s).shapes[0];
        let (cx_pt, cy_pt) = (sh.x + sh.width / 2.0, sh.y + sh.height / 2.0);
        assert!((cx_pt - 340.0).abs() < 2.0 && (cy_pt - 160.0).abs() < 2.0, "T13c 200%+scroll: ({cx_pt}, {cy_pt}) != (340, 160)");

        // 50% zoom
        s.update(|e, _, cx| {
            e.zoom = Some(0.5);
            e.workspace_scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        });
        s.settle();
        let (wx50, wy50) = s.with(|e, _| vsdx_editor::window_point(e, 500.0, 360.0)).expect("50% window_point");
        s.update(|e, w, cx| e.handle_external_drop(&[small], point(px(wx50), px(wy50)), w, cx));
        s.settle();
        let d50 = diagram_of(&mut s);
        let sh50 = &d50.shapes[1];
        let (cx50, cy50) = (sh50.x + sh50.width / 2.0, sh50.y + sh50.height / 2.0);
        assert!((cx50 - 500.0).abs() < 2.0 && (cy50 - 360.0).abs() < 2.0, "T13c 50%: ({cx50}, {cy50}) != (500, 360)");
    }

    // 5. Guards: invalid/0-byte, modal dialog open, read-only, and Visio-authored preview (Kind::Pdf).
    {
        let mut s = new_drawing();
        let (wx, wy) = s.with(|e, _| vsdx_editor::window_point(e, 300.0, 200.0)).expect("window_point");
        let pos = point(px(wx), px(wy));

        // Broken & empty files leave diagram empty and clean.
        s.update(|e, w, cx| e.handle_external_drop(&[fixture("broken.png"), fixture("empty.png")], pos, w, cx));
        s.settle();
        assert!(diagram_of(&mut s).shapes.is_empty(), "T13c guard: broken/empty adds nothing");
        assert!(!s.with(|e, _| e.is_dirty()), "T13c guard: broken/empty leaves clean");

        // Modal dialog open (page setup) blocks drop.
        s.update(|e, _, cx| vsdx_editor::open_page_setup(e, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal()), "T13c setup: page setup dialog is modal");
        s.update(|e, w, cx| e.handle_external_drop(&[fixture("small.png")], pos, w, cx));
        s.settle();
        assert!(diagram_of(&mut s).shapes.is_empty(), "T13c guard: modal dialog blocks drop");
        assert!(!s.with(|e, _| e.is_dirty()), "T13c guard: modal dialog leaves clean");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // Read-only blocks drop.
        s.update(|e, _, cx| {
            e.read_only = true;
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| e.handle_external_drop(&[fixture("small.png")], pos, w, cx));
        s.settle();
        assert!(diagram_of(&mut s).shapes.is_empty(), "T13c guard: read-only blocks drop");
        assert!(!s.with(|e, _| e.is_dirty()), "T13c guard: read-only leaves clean");
    }

    // Visio-authored preview (`Kind::Pdf`) rejects drop cleanly without modifying or crashing.
    {
        let mut s = Scenario::open("test/editing/k0230/visio-authored-picture.vsdx");
        assert_eq!(s.with(|e, _| e.format.kind()), Kind::Pdf);
        s.update(|e, w, cx| e.handle_external_drop(&[fixture("small.png")], point(px(400.0), px(300.0)), w, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.format.kind()), Kind::Pdf, "T13c guard: Visio preview stays Kind::Pdf");
        assert!(!s.with(|e, _| e.is_dirty()), "T13c guard: Visio preview stays clean");
    }
}
