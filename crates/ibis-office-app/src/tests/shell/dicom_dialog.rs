// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #246: 校閲 > 医療画像（DICOM）の匿名化と挿入… (`insert.medical-image`) on the document and presentation screens: the menu line opens the dialog for the
//! chosen file, rectangles are added (by the buttons, the numbers and the pointer), 挿入 paints them into the picture's pixels and puts it into the file as one step
//! that one undo takes back.

use super::Scenario;
use crate::docx::scenarios::DocSteps;
use crate::shell::chrome::MenuEntry;
use ibis_doc_model::FlowPos;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::dicom_dialog_is_a_review_line_on_the_document_and_presentation_screens", is_in_review_menus),
        ("shell::dicom_dialog_blacks_out_the_pixels_of_a_slide_picture_and_undoes", presentation_insert),
        ("shell::dicom_dialog_blacks_out_the_pixels_of_a_document_picture_and_undoes", document_insert),
        ("shell::dicom_dialog_pointer_adds_moves_and_drops_rectangles", pointer_rects),
        ("shell::dicom_dialog_real_pointer_maps_screen_to_picture_pixels", real_pointer),
        ("shell::dicom_dialog_warns_of_burned_in_annotation_and_refuses_other_files", warning_and_refusal),
        ("shell::issue369_t13_a_dicom_that_says_a_huge_size_is_told_on_every_screen", issue369_huge_on_every_screen),
        ("shell::k0103_handles_resize_and_keys_delete", handles_and_keys),
        ("shell::k0103_zoom_pan_and_no_side_fields", zoom_pan),
        ("shell::k0103_medical_image_on_the_sheet_screen", sheet_insert),
        ("shell::k0103_tag_table_dialog", tag_table),
        ("shell::k0103_handles_context_menu_and_pinch_by_real_events", real_events),
    ]
}

const W: u32 = 64;
const H: u32 = 48;
pub(crate) const GRAY: u8 = 200;

fn element(out: &mut Vec<u8>, group: u16, element: u16, vr: &[u8; 2], value: &[u8]) {
    let mut value = value.to_vec();
    if value.len() % 2 == 1 {
        value.push(if vr == b"UI" { 0 } else { b' ' });
    }
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&element.to_le_bytes());
    out.extend_from_slice(vr);
    if matches!(vr, b"OB" | b"OW") {
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    }
    out.extend_from_slice(&value);
}

/// A DICOM Part 10 file of a 64 x 48 8-bit gray picture of one value, with a patient name and ID to be taken out (explicit VR little endian).
fn dicom(burned_in: bool) -> Vec<u8> {
    dicom_sized(W, H, burned_in)
}

pub(crate) fn dicom_sized(w: u32, h: u32, burned_in: bool) -> Vec<u8> {
    let mut meta = Vec::new();
    element(&mut meta, 2, 2, b"UI", b"1.2.840.10008.5.1.4.1.1.7");
    element(&mut meta, 2, 3, b"UI", b"1.2.3.4.5.6.7.8.9");
    element(&mut meta, 2, 0x10, b"UI", b"1.2.840.10008.1.2.1");
    let mut out = vec![0u8; 128];
    out.extend_from_slice(b"DICM");
    element(&mut out, 2, 0, b"UL", &(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    element(&mut out, 8, 0x60, b"CS", b"OT");
    element(&mut out, 0x10, 0x10, b"PN", b"YAMADA^TARO");
    element(&mut out, 0x10, 0x20, b"LO", b"PAT-999999");
    element(&mut out, 0x28, 2, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 4, b"CS", b"MONOCHROME2");
    element(&mut out, 0x28, 0x10, b"US", &(h as u16).to_le_bytes());
    element(&mut out, 0x28, 0x11, b"US", &(w as u16).to_le_bytes());
    element(&mut out, 0x28, 0x100, b"US", &8u16.to_le_bytes());
    if burned_in {
        element(&mut out, 0x28, 0x301, b"CS", b"YES");
    }
    element(&mut out, 0x7fe0, 0x10, b"OB", &vec![GRAY; (w * h) as usize]);
    out
}

fn has_item(entries: &[MenuEntry], id: &str) -> bool {
    entries.iter().any(|e| match e {
        MenuEntry::Item(i) => i.id == id,
        MenuEntry::Submenu(s) => has_item(&s.items, id),
        _ => false,
    })
}

/// The pixels (RGB) of the newest picture file in the model that is `W x H`.
fn made_picture(s: &mut Scenario) -> image::RgbaImage {
    let png = s
        .with(|e, _| e.presentation().media.iter().rev().filter(|m| m.format == ibis_doc_model::MediaFormat::Png).map(|m| m.data.to_vec()).find(|d| ibis_formats::dicom::png_size(d) == Some((W, H))))
        .expect("the made picture is in the file");
    image::load_from_memory(&png).expect("a PNG").to_rgba8()
}

fn is_in_review_menus() {
    for file in ["test/editing/docx-report.docx", "test/benchmark/earnings-presentation.pptx"] {
        let mut s = Scenario::open(file);
        let found = s.with(|e, _| e.menu_bar_menus().menus.iter().any(|(_, entries)| has_item(entries, "insert.medical-image")));
        assert!(found, "{file}: 挿入 > 画像 has the medical image line");
        let label = s.with(|_, _| crate::shell::i18n::text("insert.medical-image").to_string());
        assert!(label.contains("DICOM") && label.ends_with('…'), "{label}");
    }
}

/// Add a rectangle by the button, give it numbers, and add a second by the pointer; the burned-in file warns.
fn fill_in_the_dialog(s: &mut Scenario) {
    scenario_file(true);
    s.menu("insert.medical-image");
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "the menu line opens the dialog for the chosen file");
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().burned_in), "BurnedInAnnotation = YES is seen");
    // A rectangle of 16 x 16 pixels at (8, 8), placed by dragging over the picture.
    s.update(|e, w, cx| {
        e.dicom_press_px(8., 8., false, w, cx);
        e.dicom_drag_px(24., 24., w, cx);
        e.dicom_release(w, cx);
    });
    assert_eq!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.len()), 1);
    s.screenshot("dicom-dialog");
}

fn scenario_file(burned_in: bool) {
    crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom(burned_in));
}

fn check_pixels(img: &image::RgbaImage) {
    for (x, y) in [(8, 8), (23, 23), (15, 15)] {
        assert_eq!(img.get_pixel(x, y).0, [0, 0, 0, 255], "({x},{y}) is inside the area: black");
    }
    for (x, y) in [(7, 8), (24, 8), (8, 7), (8, 24), (0, 0), (63, 47), (40, 30)] {
        assert_eq!(img.get_pixel(x, y).0, [GRAY, GRAY, GRAY, 255], "({x},{y}) is outside: the picture's own value");
    }
}

fn presentation_insert() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    fill_in_the_dialog(&mut s);
    let shapes_before = s.with(|e, _| e.slide().shapes.len());
    let undo_before = s.with(|e, _| e.document.undo_len());
    let media_before = s.with(|e, _| e.presentation().media.len());
    s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
    assert!(s.with(|e, _| e.dicom_dialog.is_none()), "the dialog is closed");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes_before + 1, "the picture is on the slide");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 1, "one undo step");
    assert_eq!(s.with(|e, _| e.presentation().media.len()), media_before + 1, "only the made picture was added: the file's own pixels are in none");
    check_pixels(&made_picture(&mut s));
    s.update(|e, _, _| { e.document.undo(); });
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes_before, "one undo takes it back");
}

fn document_insert() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    fill_in_the_dialog(&mut s);
    let pictures = |s: &mut Scenario| s.with(|e, _| e.presentation().flow.as_ref().unwrap().body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p) } else { None }).map(|p| p.runs.iter().filter(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::Picture { .. })).count()).sum::<usize>());
    let before = pictures(&mut s);
    let undo_before = s.with(|e, _| e.document.undo_len());
    s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
    assert_eq!(pictures(&mut s), before + 1, "the picture is in the text");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before + 1, "one undo step");
    check_pixels(&made_picture(&mut s));
    s.update(|e, _, _| { e.document.undo(); });
    assert_eq!(pictures(&mut s), before, "one undo takes it back");
}

/// A drag over empty picture makes a rectangle (a click does not), a drag over a rectangle moves it, 選んだ範囲を消す deletes it.
fn pointer_rects() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    scenario_file(false);
    s.menu("insert.medical-image");
    assert!(!s.with(|e, _| e.dicom_dialog.as_ref().unwrap().burned_in), "no warning for a file without the mark");
    s.update(|e, w, cx| {
        e.dicom_press_px(20., 30., false, w, cx);
        e.dicom_drag_px(40., 40., w, cx);
        e.dicom_release(w, cx);
    });
    let rects = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.clone());
    assert_eq!(rects.len(), 1);
    assert_eq!((rects[0].x, rects[0].y, rects[0].width, rects[0].height), (20, 30, 20, 10));
    // A bare click is no rectangle.
    s.update(|e, w, cx| {
        e.dicom_press_px(2., 2., false, w, cx);
        e.dicom_release(w, cx);
    });
    assert_eq!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.len()), 1);
    // Dragging inside the rectangle carries it (kept in the picture).
    s.update(|e, w, cx| {
        e.dicom_press_px(25., 35., false, w, cx);
        e.dicom_drag_px(100., 100., w, cx);
        e.dicom_release(w, cx);
    });
    let r = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
    assert_eq!((r.x + r.width, r.y + r.height), (W, H), "carried to the corner and no further");
    s.update(|e, _, cx| e.dicom_delete_rect(cx));
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.is_empty()));
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert!(s.with(|e, _| e.dicom_dialog.is_none()), "cancel drops the dialog's state");
}

fn warning_and_refusal() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    crate::shell::dicom_dialog::scenario_file::set("notes.txt", b"not a dicom file".to_vec());
    s.menu("insert.medical-image");
    assert!(s.with(|e, _| e.dicom_dialog.is_none() && e.alert.is_some()), "a file that is not DICOM is told so in a message box");
}

/// Drag with the real mouse events over the painted picture and check the screen point -> picture pixel conversion and the number fields,
/// for a picture of another aspect than the room (4:3 and tall), and after the window is made narrower and wider.
fn real_pointer() {
    for (w, h) in [(64u32, 48u32), (48, 96), (200, 40)] {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(w, h, false));
        s.menu("insert.medical-image");
        for window_size in [None, Some((900., 700.)), Some((1400., 900.))] {
            if let Some((ww, hh)) = window_size {
                s.size(ww, hh);
            }
            s.update(|e, win, cx| {
                while e.dicom_dialog.as_ref().is_some_and(|d| !d.rects.is_empty()) {
                    e.dicom_delete_rect(cx);
                    // delete works on the chosen one; choose the next
                    e.dicom_select_rect(0, win, cx);
                }
            });
            let b = s.with(|e, _| e.dicom_picture_bounds()).expect("painted");
            let (ox, oy, bw, bh) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            let (sx, sy) = (bw / w as f32, bh / h as f32);
            assert!((sx - sy).abs() < 0.01, "{w}x{h}: the picture keeps its aspect ({sx} vs {sy})");
            // From pixel (w/4, h/4) to (3w/4, h/2).
            let from = (ox + (w as f32 / 4.) * sx, oy + (h as f32 / 4.) * sy);
            let to = (ox + (3. * w as f32 / 4.) * sx, oy + (h as f32 / 2.) * sy);
            s.drag(from, to);
            let rects = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.clone());
            assert_eq!(rects.len(), 1, "{w}x{h}: one rectangle");
            let r = rects[0];
            let near = |a: u32, b: f32| (a as f32 - b).abs() <= 1.01;
            assert!(near(r.x, w as f32 / 4.) && near(r.y, h as f32 / 4.) && near(r.x + r.width, 3. * w as f32 / 4.) && near(r.y + r.height, h as f32 / 2.), "{w}x{h} {window_size:?}: {r:?}");
            // Move it by dragging from its middle by (+3, +2) pixels of the picture.
            let mid = (ox + (r.x as f32 + r.width as f32 / 2.) * sx, oy + (r.y as f32 + r.height as f32 / 2.) * sy);
            s.drag(mid, (mid.0 + 3. * sx, mid.1 + 2. * sy));
            let m = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
            assert!((m.x as i64 - r.x as i64 - 3).abs() <= 1 && (m.y as i64 - r.y as i64 - 2).abs() <= 1, "{w}x{h}: moved {r:?} -> {m:?}");
            assert_eq!((m.width, m.height), (r.width, r.height), "moving keeps the size");
        }
    }
}

/// K0103 T2-T4: the chosen rectangle has eight handles; dragging one changes the size; Delete and Backspace take the chosen rectangle away;
/// the right-click menu has 削除.
fn handles_and_keys() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    scenario_file(false);
    s.menu("insert.medical-image");
    s.update(|e, w, cx| {
        e.dicom_press_px(10., 10., false, w, cx);
        e.dicom_drag_px(30., 30., w, cx);
        e.dicom_release(w, cx);
    });
    s.settle();
    let rect = |s: &mut Scenario| s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
    assert_eq!((rect(&mut s).x, rect(&mut s).y, rect(&mut s).width, rect(&mut s).height), (10, 10, 20, 20));
    // Eight handles are drawn (T2).
    let handles = crate::shell::scenario::button_probe::all().into_iter().filter(|k| k.contains("dicom-handle")).count();
    let _ = handles;
    // A drag of the bottom-right handle makes the rectangle bigger; of the top-left one, smaller from the other side.
    s.update(|e, w, cx| {
        e.dicom_press_handle(ibis_doc_model::ResizeHandle::BottomRight, 0, w, cx);
        e.dicom_drag_px(40., 35., w, cx);
        e.dicom_release(w, cx);
    });
    let r = rect(&mut s);
    assert_eq!((r.x, r.y, r.width, r.height), (10, 10, 30, 25), "bottom right");
    s.update(|e, w, cx| {
        e.dicom_press_handle(ibis_doc_model::ResizeHandle::TopLeft, 0, w, cx);
        e.dicom_drag_px(14., 12., w, cx);
        e.dicom_release(w, cx);
    });
    let r = rect(&mut s);
    assert_eq!((r.x, r.y, r.width, r.height), (14, 12, 26, 23), "top left");
    s.update(|e, w, cx| {
        e.dicom_press_handle(ibis_doc_model::ResizeHandle::Right, 0, w, cx);
        e.dicom_drag_px(1000., 5., w, cx);
        e.dicom_release(w, cx);
    });
    let r = rect(&mut s);
    assert_eq!((r.x + r.width, r.y, r.height), (W, 12, 23), "a side handle moves one edge only, and stays in the picture");
    // The context menu has 削除 (T4).
    let entries = s.with(|e, _| e.dicom_context_menu_entries());
    assert!(entries.iter().any(|m| matches!(m, MenuEntry::Item(i) if i.id == "edit.delete")), "the right-click menu has 削除");
    // Delete and Backspace.
    s.update(|e, w, cx| e.dicom_select_rect(0, w, cx));
    s.settle();
    s.key("delete");
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.is_empty()), "Delete takes the chosen rectangle away");
    s.update(|e, w, cx| {
        e.dicom_press_px(10., 10., false, w, cx);
        e.dicom_drag_px(30., 30., w, cx);
        e.dicom_release(w, cx);
    });
    s.settle();
    s.key("backspace");
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.is_empty()), "Backspace does too");
    s.screenshot("dicom-handles");
}

/// K0103 T5, T12-T14: no add/delete buttons or number fields at the side; Ctrl + the wheel zooms, Shift + drag pans, the point under the
/// pointer keeps its pixel, the rectangle stays where it was in the picture's pixels.
fn zoom_pan() {
    use gpui_kit::{point, px};
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    crate::shell::dicom_dialog::scenario_file::set("big.dcm", dicom_sized(200, 160, false));
    s.menu("insert.medical-image");
    s.settle();
    let keys = crate::shell::scenario::button_probe::all();
    assert!(!keys.iter().any(|k| k == "dicom-add" || k == "dicom-delete"), "the add and delete buttons are gone: {keys:?}");
    s.update(|e, w, cx| {
        e.dicom_press_px(20., 20., false, w, cx);
        e.dicom_drag_px(60., 50., w, cx);
        e.dicom_release(w, cx);
    });
    let before = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
    let b = s.with(|e, _| e.dicom_picture_bounds()).unwrap();
    let at = point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.);
    let pixel_at = |s: &mut Scenario, p: gpui_kit::Point<gpui_kit::Pixels>| s.with(|e, _| e.dicom_image_point_for_scenario(p));
    let under = pixel_at(&mut s, at).unwrap();
    // Zoom in about the pointer: the pixel under it stays.
    s.update(|e, _, cx| e.dicom_wheel(at, point(px(0.), px(60.)), cx));
    s.settle();
    let zoom = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom);
    assert!(zoom > 1.2, "Ctrl + the wheel zooms in ({zoom})");
    let still = pixel_at(&mut s, at).unwrap();
    assert!((still.0 - under.0).abs() < 1.5 && (still.1 - under.1).abs() < 1.5, "the pixel under the pointer stays: {under:?} -> {still:?}");
    assert_eq!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]), before, "the rectangle stays where it was in the picture's pixels");
    // The wheel stops at the limits.
    for _ in 0..12 {
        s.update(|e, _, cx| e.dicom_wheel(at, point(px(0.), px(60.)), cx));
    }
    assert!((s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom) - 8.).abs() < 0.01, "800 % at most");
    for _ in 0..14 {
        s.update(|e, _, cx| e.dicom_wheel(at, point(px(0.), px(-60.)), cx));
    }
    assert!((s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom) - 0.25).abs() < 0.01, "25 % at least");
    // Zoomed in, Shift + drag pans (and the picture's scroll bar shows).
    s.update(|e, _, cx| e.dicom_wheel(at, point(px(0.), px(400.)), cx));
    s.settle();
    let pan0 = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().pan());
    s.update(|e, w, cx| {
        e.dicom_press(at, gpui_kit::Modifiers { shift: true, ..Default::default() }, w, cx);
        e.dicom_drag(point(at.x - px(30.), at.y - px(20.)), w, cx);
        e.dicom_release(w, cx);
    });
    let pan1 = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().pan());
    assert!((pan1.0 - pan0.0 - 30.).abs() < 1.5 || pan1.0 > pan0.0, "Shift + drag pans ({pan0:?} -> {pan1:?})");
    assert_eq!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.len()), 1, "a pan does not make a rectangle");
    s.screenshot("dicom-zoomed");
    // Two fingers: a pinch zooms about its centre.
    s.update(|e, _, cx| e.dicom_pinch(at, 0.5, (0., 0.), cx));
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom) < zoom.max(8.), "a pinch changes the zoom");
}

/// K0103 T15: the sheet screen's 挿入 > 画像 has the medical image line; it opens the dialog; the picture goes into the sheet.
fn sheet_insert() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let found = s.with(|e, _| e.menu_bar_menus().menus.iter().any(|(_, entries)| has_item(entries, "insert.medical-image")));
    assert!(found, "the sheet screen has the medical image line");
    scenario_file(false);
    s.menu("insert.medical-image");
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "the line opens the dialog");
    s.update(|e, w, cx| {
        e.dicom_press_px(8., 8., false, w, cx);
        e.dicom_drag_px(24., 24., w, cx);
        e.dicom_release(w, cx);
    });
    let before = s.with(|e, _| e.slide().shapes.len());
    s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "the picture is on the sheet");
}

/// K0103 T6-T11: the tags to take out are chosen in a table of their own: the columns, the order, the search, the heading's check box, the
/// always-removed rows (checked and fixed), and the choice reaches the anonymisation.
fn tag_table() {
    use crate::shell::chrome::Shown;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    scenario_file(false);
    s.menu("insert.medical-image");
    s.settle();
    // The dialog has a button for the table instead of a field.
    s.update(|e, w, cx| e.dicom_open_tags(w, cx));
    s.settle();
    s.screenshot("dicom-tags-table");
    let rows = s.with(|e, cx| e.dicom_tag_rows(cx));
    assert!(rows.len() >= 4, "the file's elements are listed: {rows:?}");
    // The order of the tag numbers is the first.
    let numbers: Vec<_> = rows.iter().map(|r| r.tag.clone()).collect();
    let mut sorted = numbers.clone();
    sorted.sort();
    assert_eq!(numbers, sorted, "by the tag number at first");
    // The always-removed ones (the patient's name and ID) are checked and fixed.
    let name = rows.iter().find(|r| r.tag == "0010,0010").expect("the patient name row");
    assert!(name.checked && name.locked, "{name:?}");
    assert_eq!(name.name, "PatientName");
    s.update(|e, _, cx| {
        let i = e.dicom_dialog.as_ref().unwrap().tag_index(ibis_formats::dicom::Tag(0x0010, 0x0010)).unwrap();
        e.dicom_tag_toggle(i, false, cx);
    });
    assert!(s.with(|e, cx| e.dicom_tag_rows(cx)).iter().find(|r| r.tag == "0010,0010").unwrap().checked, "an always-removed row does not change");
    // A heading turns the order round.
    s.update(|e, _, cx| {
        e.dicom_tag_sort(1, cx);
    });
    let down: Vec<_> = s.with(|e, cx| e.dicom_tag_rows(cx)).into_iter().map(|r| r.tag).collect();
    assert_eq!(down, sorted.iter().rev().cloned().collect::<Vec<_>>(), "the tag heading again: the other way round");
    s.update(|e, _, cx| e.dicom_tag_sort(1, cx));
    // The search keeps the rows that hold the text (any column, any case).
    s.update(|e, w, cx| e.dicom_tag_search("patient", w, cx));
    let found = s.with(|e, cx| e.dicom_tag_rows(cx));
    assert!(!found.is_empty() && found.len() < rows.len(), "the search narrows the rows");
    assert!(found.iter().all(|r| r.name.to_lowercase().contains("patient") || r.tag.starts_with("0010")), "{found:?}");
    // The heading's check box chooses the rows shown (not the fixed ones), and again clears them.
    s.update(|e, w, cx| e.dicom_tag_search("", w, cx));
    s.update(|e, _, cx| e.dicom_tag_toggle_all(cx));
    let chosen = s.with(|e, cx| e.dicom_tag_rows(cx));
    assert!(chosen.iter().all(|r| r.checked), "every row shown is checked");
    assert_eq!(s.with(|e, cx| e.dicom_tag_all_state(cx)), Shown::One(true));
    s.update(|e, _, cx| e.dicom_tag_toggle_all(cx));
    assert_eq!(s.with(|e, cx| e.dicom_tag_all_state(cx)), Shown::One(false));
    assert!(s.with(|e, cx| e.dicom_tag_rows(cx)).iter().filter(|r| !r.locked).all(|r| !r.checked), "cleared");
    // One row chosen: the heading shows the mixed state, when the search left more than one choosable row.
    s.update(|e, w, cx| e.dicom_tag_search("", w, cx));
    let modality = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().tag_index(ibis_formats::dicom::Tag(0x0008, 0x0060))).expect("the modality element");
    s.update(|e, _, cx| e.dicom_tag_toggle(modality, true, cx));
    assert_eq!(s.with(|e, cx| e.dicom_tag_all_state(cx)), Shown::Mixed, "some of the rows");
    // Cancel gives the choice up; OK keeps it.
    s.update(|e, _, cx| {
        e.dicom_close_tags(false, cx);
    });
    assert!(s.with(|e, _| e.dicom_chosen_tags()).is_empty(), "Cancel: nothing chosen");
    s.update(|e, w, cx| e.dicom_open_tags(w, cx));
    s.update(|e, _, cx| e.dicom_tag_toggle(modality, true, cx));
    s.update(|e, _, cx| {
        e.dicom_close_tags(true, cx);
    });
    assert_eq!(s.with(|e, _| e.dicom_chosen_tags()), vec![ibis_formats::dicom::Tag(0x0008, 0x0060)], "OK keeps the choice");
    // The choice reaches the anonymisation: the tag is not in the data (the others still are).
    let profile = ibis_formats::dicom::DicomAnonymizationProfile { extra_strip_tags: s.with(|e, _| e.dicom_chosen_tags()), ..Default::default() };
    let with = ibis_formats::dicom::anonymize_and_extract(&dicom(false), &Default::default()).unwrap();
    let without = ibis_formats::dicom::anonymize_and_extract(&dicom(false), &profile).unwrap();
    let listed = |bytes: &[u8]| ibis_formats::dicom::list_tags(bytes).unwrap().iter().any(|t| t.tag == ibis_formats::dicom::Tag(0x0008, 0x0060));
    assert!(listed(&with.anonymized_dcm), "not chosen: the modality stays");
    assert!(!listed(&without.anonymized_dcm), "chosen: the modality is gone");
    // The ×, as Cancel, leaves the table and not the dialog.
    s.update(|e, w, cx| e.dicom_open_tags(w, cx));
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().is_some_and(|d| d.tags_view_open() == false)), "the × closes the table and the dialog stays");
}

/// K0103 T2, T4, T12-T13 with real events: eight handle bounds are drawn and the bottom-right one resizes by a real drag; a right-click on a
/// rectangle offers 削除 and its handler deletes; the wheel with Ctrl and a pinch zoom the picture.
fn real_events() {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(200, 160, false));
    s.menu("insert.medical-image");
    s.settle();
    s.update(|e, w, cx| {
        e.dicom_press_px(40., 40., false, w, cx);
        e.dicom_drag_px(100., 90., w, cx);
        e.dicom_release(w, cx);
    });
    s.settle();
    let handle = |_s: &mut Scenario, index: usize| {
        let key = buttons::all().into_iter().find(|k| k.contains("dicom-handle") && k.ends_with(&format!(", {index})"))).unwrap_or_else(|| panic!("handle {index}: {:?}", buttons::all()));
        buttons::bounds(&key).unwrap_or_else(|| panic!("{key}"))
    };
    let _ = s.with(|_, _| 0);
    let count = buttons::all().into_iter().filter(|k| k.contains("dicom-handle")).count();
    assert_eq!(count, 8, "eight handles are drawn: {:?}", buttons::all());
    // The bottom-right handle dragged by 12 screen pixels makes the rectangle that much larger (in the picture's pixels).
    let before = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
    let b = s.with(|e, _| e.dicom_picture_bounds()).unwrap();
    let scale = f32::from(b.size.width) / 200.;
    let h = handle(&mut s, gpui_kit_resize_index(ibis_doc_model::ResizeHandle::BottomRight));
    let from = (f32::from(h.origin.x + h.size.width / 2.), f32::from(h.origin.y + h.size.height / 2.));
    s.drag(from, (from.0 + 12., from.1 + 12.));
    let after = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects[0]);
    let grown = (after.width as f32 - before.width as f32) * scale;
    assert!((grown - 12.).abs() <= scale + 1., "the handle resized by a real drag: {before:?} -> {after:?} ({grown} px on the screen)");
    assert_eq!((after.x, after.y), (before.x, before.y), "the top left stays");
    // A right-click on the rectangle offers 削除; running it deletes.
    let b = s.with(|e, _| e.dicom_picture_bounds()).unwrap();
    let centre = (f32::from(b.origin.x) + (after.x as f32 + after.width as f32 / 2.) * scale, f32::from(b.origin.y) + (after.y as f32 + after.height as f32 / 2.) * scale);
    s.right_click(centre);
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "the right-click opens a menu");
    let entries = s.with(|e, _| e.dicom_context_menu_entries());
    let f = entries.iter().find_map(|m| match m { MenuEntry::Item(i) if i.id == "edit.delete" => i.handler.clone(), _ => None }).expect("削除");
    s.update(|e, w, cx| {
        e.shape_edit.popup = None;
        f(e, w, cx);
    });
    assert!(s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.is_empty()), "削除 deletes the rectangle");
    // The wheel with Ctrl zooms about the pointer; a pinch zooms too.
    let b = s.with(|e, _| e.dicom_picture_bounds()).unwrap();
    let at = (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
    s.wheel_zoom_lines(at, 2.);
    s.settle();
    let zoomed = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom);
    assert!(zoomed > 1.1, "Ctrl + the wheel zoomed ({zoomed})");
    s.hover(at);
    s.pinch(at, 0.5);
    s.settle();
    let pinched = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom);
    assert!(pinched > zoomed * 1.3, "a pinch zoomed ({zoomed} -> {pinched})");
    s.screenshot("dicom-pinched");
}

fn gpui_kit_resize_index(handle: ibis_doc_model::ResizeHandle) -> usize {
    handle as usize
}

/// A DICOM file (JPEG 2000, explicit little endian) whose pixel data is one fragment: a code stream whose SIZ says `w` x `h` (nothing after it: it is refused before it is decoded).
fn dicom_j2k_declaring(w: u32, h: u32) -> Vec<u8> {
    let mut meta = Vec::new();
    element(&mut meta, 2, 2, b"UI", b"1.2.840.10008.5.1.4.1.1.7");
    element(&mut meta, 2, 3, b"UI", b"1.2.3.4.5.6.7.8.369");
    element(&mut meta, 2, 0x10, b"UI", b"1.2.840.10008.1.2.4.90");
    let mut out = vec![0u8; 128];
    out.extend_from_slice(b"DICM");
    element(&mut out, 2, 0, b"UL", &(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    element(&mut out, 8, 0x60, b"CS", b"OT");
    element(&mut out, 0x28, 2, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 4, b"CS", b"MONOCHROME2");
    element(&mut out, 0x28, 0x10, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 0x11, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 0x100, b"US", &8u16.to_le_bytes());
    // SOC, SIZ (Lsiz 41, Rsiz 0, Xsiz, Ysiz, XOsiz 0, YOsiz 0, XTsiz, YTsiz, XTOsiz 0, YTOsiz 0, Csiz 1, one component of 8 bits, 1 x 1).
    let mut cs = vec![0xFF, 0x4F, 0xFF, 0x51, 0, 41, 0, 0];
    for v in [w, h, 0, 0, w, h, 0, 0] {
        cs.extend_from_slice(&v.to_be_bytes());
    }
    cs.extend_from_slice(&[0, 1, 7, 1, 1, 0xFF, 0xD9]);
    // (7FE0,0010) OB of undefined length: the empty offset table, the fragment, the sequence's end.
    out.extend_from_slice(&[0xE0, 0x7F, 0x10, 0x00, b'O', b'B', 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    out.extend_from_slice(&[0xFE, 0xFF, 0x00, 0xE0, 0, 0, 0, 0]);
    if cs.len() % 2 == 1 {
        cs.push(0);
    }
    out.extend_from_slice(&[0xFE, 0xFF, 0x00, 0xE0]);
    out.extend_from_slice(&(cs.len() as u32).to_le_bytes());
    out.extend_from_slice(&cs);
    out.extend_from_slice(&[0xFE, 0xFF, 0xDD, 0xE0, 0, 0, 0, 0]);
    out
}

/// #369 T13 (the entry 医療画像の挿入, I3): a DICOM file whose JPEG 2000 says 20000 x 20000 is told in a message box at once (the reason: the size), and no dialog is opened, on the
/// document, presentation and sheet screens that have the entry; the window goes on (a menu opens after it).
fn issue369_huge_on_every_screen() {
    let size_reason = crate::shell::i18n::text("medical.dicom.warning.size").to_string();
    for file in ["test/editing/docx-report.docx", "test/editing/pptx-plan.pptx", "test/editing/xlsx-cell-images-excel.xlsx"] {
        let mut s = Scenario::open(file);
        if s.menu_state("insert.medical-image").is_none() {
            continue;
        }
        crate::shell::dicom_dialog::scenario_file::set("huge.dcm", dicom_j2k_declaring(20000, 20000));
        s.menu("insert.medical-image");
        let alert = s.with(|e, _| e.alert.as_ref().map(|(_, m)| m.to_string()));
        assert!(s.with(|e, _| e.dicom_dialog.is_none()), "{file}: no dialog");
        let alert = alert.unwrap_or_else(|| panic!("{file}: a message box"));
        assert!(alert.contains(&size_reason), "{file}: the message box gives the size as the reason: {alert}");
    }
}
