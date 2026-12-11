// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0159 and K0216 (GitHub issue #246): the medical image (DICOM) dialog. The wheel over the picture zooms; the table of the areas on the
//! right is gone; Ctrl (⌘) + a click adds a rectangle to the choice or takes it out; the right-click (and a finger's long press) menu's
//! 削除 (`edit.delete`) and the Delete key take every chosen rectangle away; the dialog's own undo and redo take the steps back (not the
//! document's); cut, copy and paste are not made. The test design: `tasks/doc/test-design/K0159-K0216-dicom-dialog.md` (T1-T43).

use super::Scenario;
use super::dicom_dialog::{GRAY, dicom_sized};
use crate::docx::scenarios::DocSteps;
use crate::shell::chrome::MenuEntry;
use crate::shell::scenario::button_probe as buttons;
use gpui_kit::{Modifiers, PlatformInput, ScrollDelta, ScrollWheelEvent, MouseMoveEvent, point, px};
use ibis_formats::dicom::RedactionRect;

/// The whole document behind the dialog (compared before and after).
fn doc(s: &mut Scenario) -> ibis_doc_model::Presentation {
    s.with(|e, _| e.presentation().clone())
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0159_t1_t3_the_wheel_zooms_about_the_pointer", t1_t3_wheel),
        ("shell::k0159_t6_the_wheel_off_the_picture_does_not_zoom", t6_wheel_elsewhere),
        ("shell::k0216_t7_t9_the_table_of_areas_is_gone", t7_t9_no_table),
        ("shell::k0216_t11_t14_ctrl_click_chooses_several", t11_t14_ctrl_click),
        ("shell::k0216_t15_t17_the_chosen_ones_move_and_go_together", t15_t17_move_and_delete),
        ("shell::k0216_t19_t23_the_right_click_menu_deletes_the_chosen", t19_t23_context_menu),
        ("shell::k0216_t24_t25_a_long_press_opens_the_menu", t24_t25_long_press),
        ("shell::k0216_t26_t27_no_cut_copy_paste", t26_t27_no_clipboard),
        ("shell::k0216_t28_t31_the_dialogs_own_undo_and_redo", t28_t31_undo),
        ("shell::k0216_t32_t33_the_made_picture_and_the_saved_files", t32_t33_pixels),
        ("shell::k0216_t34_t40_zoom_and_window_scale", t34_t40_scale),
        ("shell::k0216_t35_the_real_files", t35_real_files),
        ("shell::k0216_t36_on_the_three_screens", t36_three_screens),
        ("shell::k0216_t39_t43_dark_and_screenshots", t39_t43_dark),
    ]
}

/// The test picture: 640 x 512 of one gray; the rectangles A, B and C do not overlap.
const W: u32 = 640;
const H: u32 = 512;
const A: RedactionRect = RedactionRect { x: 40, y: 40, width: 100, height: 80 };
const B: RedactionRect = RedactionRect { x: 260, y: 40, width: 100, height: 80 };
const C: RedactionRect = RedactionRect { x: 480, y: 300, width: 100, height: 80 };

fn ctrl() -> Modifiers {
    Modifiers { control: true, ..Default::default() }
}

fn cmd() -> Modifiers {
    Modifiers { platform: true, ..Default::default() }
}

/// The dialog open on `file` for a `w` x `h` picture.
fn open_on(file: &str, w: u32, h: u32) -> Scenario {
    let mut s = Scenario::open(file);
    crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(w, h, false));
    s.menu("insert.medical-image");
    s.settle();
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "{file}: the dialog is open");
    s
}

fn open() -> Scenario {
    open_on("test/editing/pptx-plan.pptx", W, H)
}

/// Place `r` by dragging over the empty picture (in the picture's pixels).
fn place(s: &mut Scenario, r: RedactionRect) {
    s.update(|e, w, cx| {
        e.dicom_press_px(r.x as f32, r.y as f32, false, w, cx);
        e.dicom_drag_px((r.x + r.width) as f32, (r.y + r.height) as f32, w, cx);
        e.dicom_release(w, cx);
    });
}

fn place_abc(s: &mut Scenario) {
    for r in [A, B, C] {
        place(s, r);
    }
    assert_eq!(rects(s), vec![A, B, C]);
}

fn rects(s: &mut Scenario) -> Vec<RedactionRect> {
    s.with(|e, _| e.dicom_dialog.as_ref().unwrap().rects.clone())
}

/// The chosen rectangles, in their order in `rects`.
fn chosen(s: &mut Scenario) -> Vec<usize> {
    let mut v = s.with(|e, _| e.dicom_dialog.as_ref().unwrap().selected.clone());
    v.sort_unstable();
    v
}

fn zoom(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.dicom_dialog.as_ref().unwrap().zoom)
}

/// The window point of the picture's pixel (`x`, `y`), from where the picture is painted.
fn screen(s: &mut Scenario, x: f32, y: f32) -> (f32, f32) {
    let b = s.with(|e, _| e.dicom_picture_bounds()).expect("painted");
    let sx = f32::from(b.size.width) / s.with(|e, _| e.dicom_dialog.as_ref().unwrap().size.0) as f32;
    let sy = f32::from(b.size.height) / s.with(|e, _| e.dicom_dialog.as_ref().unwrap().size.1) as f32;
    (f32::from(b.origin.x) + x * sx, f32::from(b.origin.y) + y * sy)
}

fn middle(s: &mut Scenario, r: RedactionRect) -> (f32, f32) {
    screen(s, r.x as f32 + r.width as f32 / 2., r.y as f32 + r.height as f32 / 2.)
}

fn pixel_under(s: &mut Scenario, at: (f32, f32)) -> (f32, f32) {
    s.with(|e, _| e.dicom_image_point_for_scenario(point(px(at.0), px(at.1)))).expect("over the picture")
}

/// The mouse wheel (no modifier) of `notches` notches at `at` (positive: up, zooming in).
fn wheel_lines(s: &mut Scenario, at: (f32, f32), notches: f32) {
    let position = point(px(at.0), px(at.1));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
        PlatformInput::ScrollWheel(ScrollWheelEvent { position, delta: ScrollDelta::Lines(point(0., notches)), ..Default::default() }),
    ]);
}

fn popup_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.shape_edit.popup.is_some())
}

/// Press the 削除 of the open context menu where it is painted, as a person does. (Its handler called from here said nothing of a menu that
/// was open and painted nowhere: so it was on the document's and the worksheet's screens until 2026-12-11.)
fn run_delete(s: &mut Scenario) {
    s.settle();
    let at = s.with(|e, _| e.shape_edit.popup.as_ref().map(|p| p.position)).expect("the menu is open");
    s.click((f32::from(at.x) + 60., f32::from(at.y) + 18.));
    s.settle();
    assert!(!popup_open(s), "the press on the menu's line closes the menu");
}

/// T1-T3 (R1): the wheel over the picture zooms (no modifier, notches or a trackpad's pixels), about the pointer; it stops at 800 % and 25 %.
/// T4 and T5 (R2) are K0103's `real_events` (Ctrl + the wheel) and `zoom_pan` (Shift + a drag), which pass as they did.
fn t1_t3_wheel() {
    for (name, ix, iy) in [("the middle", 320., 256.), ("a quarter from the top left", 160., 128.)] {
        let mut s = open();
        let at = screen(&mut s, ix, iy);
        let under = pixel_under(&mut s, at);
        wheel_lines(&mut s, at, 2.);
        let z = zoom(&mut s);
        assert!((z - 1.21).abs() < 0.01, "T1 {name}: two notches up zoom in by 1.1 each ({z})");
        let still = pixel_under(&mut s, at);
        assert!((still.0 - under.0).abs() <= 1. && (still.1 - under.1).abs() <= 1., "T1 {name}: the pixel under the pointer stays: {under:?} -> {still:?}");
        wheel_lines(&mut s, at, -2.);
        let z = zoom(&mut s);
        assert!((z - 1.).abs() < 0.01, "T1 {name}: two notches down zoom back ({z})");
        let back = pixel_under(&mut s, at);
        assert!((back.0 - under.0).abs() <= 1. && (back.1 - under.1).abs() <= 1., "T1 {name}: and the pixel stays: {under:?} -> {back:?}");
    }
    let mut s = open();
    let at = screen(&mut s, 320., 256.);
    for _ in 0..30 {
        wheel_lines(&mut s, at, 2.);
    }
    assert!((zoom(&mut s) - 8.).abs() < 0.01, "T2: 800 % at most");
    for _ in 0..30 {
        wheel_lines(&mut s, at, -2.);
    }
    assert!((zoom(&mut s) - 0.25).abs() < 0.01, "T2: 25 % at least");
    drop(s);
    let mut s = open();
    let at = screen(&mut s, 320., 256.);
    s.wheel(at, 40.);
    assert!(zoom(&mut s) > 1.1, "T3: a trackpad's pixels zoom too ({})", zoom(&mut s));
    s.wheel(at, -40.);
    assert!((zoom(&mut s) - 1.).abs() < 0.02, "T3: and back ({})", zoom(&mut s));
}

/// T6 (R3): the wheel over the check box and the button on the right does not zoom.
fn t6_wheel_elsewhere() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.settle();
    for id in ["dicom-strip-dates", "dicom-extra-tags"] {
        let key = buttons::all().into_iter().find(|k| k.contains(id)).unwrap_or_else(|| panic!("{id}: {:?}", buttons::all()));
        let b = buttons::bounds(&key).unwrap();
        let at = (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
        wheel_lines(&mut s, at, 3.);
        s.wheel(at, 60.);
        assert!((zoom(&mut s) - 1.).abs() < 1e-4, "T6: the wheel over {id} does not zoom ({})", zoom(&mut s));
    }
}

/// T7-T9 (R4-R6): the table of the areas (its rows, the line for none) is not drawn, with no areas and with three, in Japanese, English
/// and German, with the warning and without; the words that are left are not cut.
fn t7_t9_no_table() {
    use crate::shell::i18n::{self, Language};
    let _probe = buttons::Probe::new();
    for language in [Language::Japanese, Language::English, Language::German] {
        i18n::show(language);
        for burned in [false, true] {
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(W, H, burned));
            // The lines laid out once are kept by the text system's cache: the record starts before the dialog opens, so its first frame is in it.
            crate::shell::scenario::forget_drawn_texts();
            s.menu("insert.medical-image");
            for count in [0usize, 3] {
                if count == 3 {
                    place_abc(&mut s);
                    crate::shell::scenario::forget_drawn_texts();
                }
                buttons::clear();
                s.update(|_, _, cx| cx.notify());
                s.settle();
                let keys = buttons::all();
                assert!(!keys.iter().any(|k| k.contains("dicom-range")), "T7 {}: no rows of areas: {keys:?}", language.code());
                let drawn = crate::shell::scenario::drawn_texts();
                for gone in ["範囲 1", "範囲はまだありません", "Area 1", "There are no areas yet", "黒く塗る範囲", "Areas to black out"] {
                    assert!(!drawn.iter().any(|t| t.trim() == gone || (gone.starts_with("範囲 ") || gone.starts_with("Area ")) && t.contains(gone)), "T7 {}: {gone:?} is not drawn", language.code());
                }
                let hint: String = i18n::text("dicom.insert.hint").chars().take(6).collect();
                assert!(count == 3 || drawn.iter().any(|t| t.contains(&hint)), "D2 {}: the hint stays ({hint}): {drawn:?}", language.code());
                let candidates: String = ["dicom.insert.title", "dicom.insert.hint", "dicom.insert.hint-select", "dicom.insert.strip-dates", "dicom.insert.extra-tags", "dicom.tags.open", "dicom.tags.chosen", "dicom.insert.note", "dicom.insert.size", "dicom.insert.burned-in", "dicom.insert.apply", "_shell.cancel"]
                    .iter()
                    // dicom.insert.size is counted (by the height): every form's letters.
                    .map(|k| if *k == "dicom.insert.size" { (0..=200).map(|n| i18n::plural(k, Some(n), &[])).collect() } else { i18n::text(k).to_string() })
                    .collect::<String>()
                    + "0123456789×⌘Ctrl+ ";
                let cut: Vec<_> = s.ui_text_findings(&candidates).into_iter().filter(|f| f.kind == "cut" && f.at.1 > 0.).filter(|f| candidates.chars().any(|c| f.text.contains(c))).collect();
                let dialog_cut: Vec<_> = cut.iter().filter(|f| f.text.contains(&i18n::text("dicom.insert.hint").to_string()[..6.min(i18n::text("dicom.insert.hint").len())])).collect();
                assert!(dialog_cut.is_empty(), "T9 {}: the dialog's words are not cut: {dialog_cut:?}", language.code());
                s.screenshot(&format!("k0216-t9-{}-{}-{count}", language.code(), if burned { "warn" } else { "plain" }));
            }
        }
    }
    i18n::show(Language::Japanese);
}

/// T11-T14 (R8, R9): Ctrl + a click adds a rectangle to the choice and takes it out again (⌘ too); a plain click chooses the one alone;
/// Ctrl on the empty picture makes nothing; every chosen one has its handles.
fn t11_t14_ctrl_click() {
    let _probe = buttons::Probe::new();
    for (name, add) in [("Ctrl", ctrl()), ("⌘", cmd())] {
        let mut s = open();
        place_abc(&mut s);
        let (a, b, c) = (middle(&mut s, A), middle(&mut s, B), middle(&mut s, C));
        s.click(a);
        assert_eq!(chosen(&mut s), vec![0], "T11 {name}: A");
        s.dispatch_click_with(b, add);
        assert_eq!(chosen(&mut s), vec![0, 1], "T11 {name}: A and B");
        s.dispatch_click_with(c, add);
        assert_eq!(chosen(&mut s), vec![0, 1, 2], "T11 {name}: A, B and C");
        s.dispatch_click_with(b, add);
        assert_eq!(chosen(&mut s), vec![0, 2], "T11 {name}: B taken out");
        assert_eq!(rects(&mut s), vec![A, B, C], "T11 {name}: the clicks moved nothing");
        // T14: A and C have their eight handles, B none.
        buttons::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let keys = buttons::all();
        let count = |i: usize| keys.iter().filter(|k| k.contains(&format!("dicom-handle-{i}"))).count();
        assert_eq!((count(0), count(1), count(2)), (8, 0, 8), "T14 {name}: {keys:?}");
        if name == "Ctrl" {
            s.screenshot("k0216-t14-a-and-c-chosen");
        }
        // T13: Ctrl on the empty picture, a click and a drag: no rectangle, the choice stays.
        let empty = screen(&mut s, 320., 450.);
        s.dispatch_click_with(empty, add);
        s.drag_with(empty, (empty.0 + 40., empty.1 + 30.), add);
        assert_eq!(rects(&mut s).len(), 3, "T13 {name}: no new rectangle");
        assert_eq!(chosen(&mut s), vec![0, 2], "T13 {name}: the choice stays");
        // T12: a plain click on C chooses C alone.
        s.click(c);
        assert_eq!(chosen(&mut s), vec![2], "T12 {name}: a plain click chooses one");
    }
}

/// T15-T17 (R10, R11): the chosen ones move together, stop together at the picture's edge, and go together by Delete or Backspace.
fn t15_t17_move_and_delete() {
    let mut s = open();
    place_abc(&mut s);
    let (a, c) = (middle(&mut s, A), middle(&mut s, C));
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    let scale = screen(&mut s, 1., 0.).0 - screen(&mut s, 0., 0.).0;
    s.drag(a, (a.0 + 20., a.1));
    let moved = rects(&mut s);
    let dx = moved[0].x as i64 - A.x as i64;
    assert!((dx as f32 - 20. / scale).abs() <= 1.5, "T15: A moved by 20 px of the screen ({dx} pixels of the picture)");
    assert_eq!(moved[2].x as i64 - C.x as i64, dx, "T15: C moved as much");
    assert_eq!((moved[0].y, moved[2].y), (A.y, C.y));
    assert_eq!(moved[1], B, "T15: B stayed");
    assert_eq!(chosen(&mut s), vec![0, 2], "T15: the drag kept the choice");
    s.key("cmd-z");
    assert_eq!(rects(&mut s), vec![A, B, C], "T15: one undo takes both back");
    // T16: to the right edge and 50 px further: C stops at the edge, A stops with it.
    let room = (W - (C.x + C.width)) as f32 * scale;
    let a = middle(&mut s, A);
    s.drag(a, (a.0 + room + 50., a.1));
    let r = rects(&mut s);
    assert_eq!(r[2].x + r[2].width, W, "T16: C stops at the right edge");
    assert_eq!(r[0].x - A.x, r[2].x - C.x, "T16: A stops with it ({:?})", r);
    // T17: Delete takes A and C, B stays; Backspace likewise.
    drop(s);
    for key in ["delete", "backspace"] {
        let mut s = open();
        place_abc(&mut s);
        let (a, c) = (middle(&mut s, A), middle(&mut s, C));
        s.click(a);
        s.dispatch_click_with(c, ctrl());
        s.key(key);
        assert_eq!(rects(&mut s), vec![B], "T17 {key}: A and C are gone, B stays");
    }
}

/// T19-T23 (R12): the right-click menu's 削除 takes the chosen ones; a right-click outside the choice chooses that one alone; on the
/// empty picture no menu; Esc closes the menu and not the dialog.
fn t19_t23_context_menu() {
    // T19: one chosen.
    let mut s = open();
    place_abc(&mut s);
    let b = middle(&mut s, B);
    s.click(b);
    s.right_click(b);
    assert!(popup_open(&mut s), "T19: the right-click opens a menu");
    let entries = s.with(|e, _| e.dicom_context_menu_entries());
    let ids: Vec<&str> = entries.iter().filter_map(|m| if let MenuEntry::Item(i) = m { Some(i.id.as_ref()) } else { None }).collect();
    assert_eq!(ids, vec!["edit.delete"], "T19 (D8): one line, the shared 削除");
    run_delete(&mut s);
    assert_eq!(rects(&mut s), vec![A, C], "T19: B is gone");
    drop(s);
    // T20: A and C chosen, the right-click on A keeps both, 削除 takes both.
    let mut s = open();
    place_abc(&mut s);
    let (a, b, c) = (middle(&mut s, A), middle(&mut s, B), middle(&mut s, C));
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    s.right_click(a);
    assert!(popup_open(&mut s));
    assert_eq!(chosen(&mut s), vec![0, 2], "T20: the right-click on a chosen one keeps the choice");
    run_delete(&mut s);
    assert_eq!(rects(&mut s), vec![B], "T20: A and C are gone");
    drop(s);
    // T21: A and C chosen, the right-click on B chooses B alone, 削除 takes B.
    let mut s = open();
    place_abc(&mut s);
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    s.right_click(b);
    assert_eq!(chosen(&mut s), vec![1], "T21: B alone");
    run_delete(&mut s);
    assert_eq!(rects(&mut s), vec![A, C], "T21: only B is gone");
    // T22: the empty picture: no menu, no rectangle.
    let empty = screen(&mut s, 320., 450.);
    s.right_click(empty);
    assert!(!popup_open(&mut s), "T22: no menu on the empty picture");
    assert_eq!(rects(&mut s), vec![A, C], "T22: no rectangle");
    // T23: Esc closes the menu only; a press outside closes it and makes no rectangle.
    let p = middle(&mut s, A);
    s.right_click(p);
    assert!(popup_open(&mut s));
    s.key("escape");
    assert!(!popup_open(&mut s), "T23: Esc closes the menu");
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "T23: the dialog stays");
    let p = middle(&mut s, A);
    s.right_click(p);
    assert!(popup_open(&mut s));
    s.click(empty);
    assert!(!popup_open(&mut s), "T23: a press outside closes the menu");
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "T23: the dialog stays");
    assert_eq!(rects(&mut s), vec![A, C], "T23: the press that closed the menu made no rectangle");
}

/// T24-T25 (R13): a finger held still (600 ms) opens the same menu as the right-click; on the empty picture nothing; a short touch (300 ms)
/// is no long press. No rectangle of no size is left, the zoom and the scroll stay.
fn t24_t25_long_press() {
    let mut s = open();
    place_abc(&mut s);
    let (a, c) = (middle(&mut s, A), middle(&mut s, C));
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    let (z, pan) = (zoom(&mut s), s.with(|e, _| e.dicom_dialog.as_ref().unwrap().pan()));
    hold(&mut s, a, 600);
    s.settle();
    assert!(popup_open(&mut s), "T24: the long press on a chosen one opens the menu");
    assert_eq!(chosen(&mut s), vec![0, 2], "T24: and keeps the choice");
    assert_eq!(rects(&mut s), vec![A, B, C], "T24: no rectangle was made or moved");
    s.key("escape");
    let empty = screen(&mut s, 320., 450.);
    hold(&mut s, empty, 600);
    s.settle();
    assert!(!popup_open(&mut s), "T24: on the empty picture no menu");
    assert_eq!(rects(&mut s), vec![A, B, C], "T24: and no rectangle of no size");
    assert_eq!((zoom(&mut s), s.with(|e, _| e.dicom_dialog.as_ref().unwrap().pan())), (z, pan), "T24: the zoom and the scroll stay");
    let p = middle(&mut s, B);
    hold(&mut s, p, 300);
    s.settle();
    assert!(!popup_open(&mut s), "T25: 300 ms is no long press");
    assert_eq!(rects(&mut s), vec![A, B, C], "T25: nothing moved");
}

/// A finger held still at `at` for `ms` (the clock runs in steps of 10 ms, as the long press's timer needs), then lifted.
fn hold(s: &mut Scenario, at: (f32, f32), ms: u64) {
    use gpui_kit::{TouchEvent, TouchId, TouchPhase};
    let touch = |phase| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(px(at.0), px(at.1)), predicted_position: None, force: None });
    s.dispatch(vec![touch(TouchPhase::Started)]);
    for _ in 0..ms / 10 {
        s.advance_ms(10);
    }
    s.settle();
    s.dispatch(vec![touch(TouchPhase::Ended)]);
    s.advance_ms(60);
}

/// T26-T27 (R15): with something chosen behind the dialog on each screen, Ctrl+X, Ctrl+C and Ctrl+V in the dialog change neither the
/// rectangles nor the document; the menu has no cut, copy or paste.
fn t26_t27_no_clipboard() {
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        if file.ends_with(".pptx") {
            s.select_shape(0);
        } else if file.ends_with(".docx") {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.key("shift-right");
            s.key("shift-right");
        }
        crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(W, H, false));
        s.menu("insert.medical-image");
        s.settle();
        place_abc(&mut s);
        let before = doc(&mut s);
        let undo_before = s.with(|e, _| e.document.undo_len());
        let p = middle(&mut s, A);
        s.click(p);
        for key in ["cmd-x", "cmd-c", "cmd-v"] {
            s.key(key);
            assert_eq!(rects(&mut s), vec![A, B, C], "T26 {file} {key}: the rectangles stay");
            assert!(doc(&mut s) == before, "T26 {file} {key}: the document behind is not changed");
            assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "T26 {file} {key}: no step in the document's history");
        }
    }
    let mut s = open();
    let entries = s.with(|e, _| e.dicom_context_menu_entries());
    for id in ["edit.cut", "edit.copy", "edit.paste"] {
        assert!(!entries.iter().any(|m| matches!(m, MenuEntry::Item(i) if i.id == id)), "T27: no {id}");
    }
}

/// T28-T31 (R16, D3): the dialog's own history. Add, move, resize, delete two, delete by the menu: one step each, taken back by Ctrl+Z and
/// redone by Ctrl+Y and Ctrl+Shift+Z. The document behind is not undone (T29); 編集 > 元に戻す undoes the dialog's step (T31).
fn t28_t31_undo() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    // T29: a change to the document first.
    let shapes = s.with(|e, _| e.slide().shapes.len());
    s.select_shape(0);
    s.key("delete");
    let changed = doc(&mut s);
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes - 1);
    crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(W, H, false));
    s.menu("insert.medical-image");
    s.settle();
    for _ in 0..3 {
        s.key("cmd-z");
    }
    assert!(doc(&mut s) == changed, "T29: Ctrl+Z in the dialog does not undo the document behind");
    // T28.
    let mut states = vec![rects(&mut s)];
    place(&mut s, A);
    states.push(rects(&mut s));
    let a = middle(&mut s, A);
    s.drag(a, (a.0 + 15., a.1 + 10.));
    states.push(rects(&mut s));
    s.update(|e, w, cx| {
        e.dicom_press_handle(ibis_doc_model::ResizeHandle::BottomRight, 0, w, cx);
        e.dicom_drag_px(300., 250., w, cx);
        e.dicom_release(w, cx);
    });
    states.push(rects(&mut s));
    place(&mut s, C);
    states.push(rects(&mut s));
    let first = rects(&mut s)[0];
    let (a, c) = (middle(&mut s, first), middle(&mut s, C));
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    s.key("delete");
    states.push(rects(&mut s));
    assert!(rects(&mut s).is_empty(), "T28: the two went in one press");
    place(&mut s, B);
    states.push(rects(&mut s));
    let p = middle(&mut s, B);
    s.right_click(p);
    run_delete(&mut s);
    states.push(rects(&mut s));
    let n = states.len();
    for i in (0..n - 1).rev() {
        s.key("cmd-z");
        assert_eq!(rects(&mut s), states[i], "T28: undo step {i}");
    }
    s.key("cmd-z");
    assert_eq!(rects(&mut s), states[0], "T28: nothing more to undo");
    assert!(doc(&mut s) == changed, "T28: the document behind is as it was");
    for (j, i) in (1..n).enumerate() {
        s.key(if j % 2 == 0 { "cmd-y" } else { "cmd-shift-z" });
        assert_eq!(rects(&mut s), states[i], "T28: redo step {i}");
    }
    // T31 (D3: the menu bar's 編集 > 元に戻す works in the dialog or is off; it never undoes the document behind): a modal dialog turns the
    // menu bar off, 元に戻す and やり直し with it.
    assert_eq!(s.menu_state("edit.undo").map(|(on, _)| on), Some(false), "T31: 元に戻す of the menu bar is off while the dialog is open");
    assert_eq!(s.menu_state("edit.redo").map(|(on, _)| on), Some(false), "T31: やり直し too");
    assert_eq!(rects(&mut s), states[n - 1], "T31: the rectangles stay");
    assert!(doc(&mut s) == changed, "T31: the document behind is as it was");
    // T30: after 挿入 the document's undo takes the picture away in one step (with several rectangles deleted before).
    let before = s.with(|e, _| e.slide().shapes.len());
    s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "T30: inserted");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), before, "T30: one undo takes the picture away");
    s.key("cmd-y");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "T30: and redo puts it back");
}

/// Every `W` x `H` PNG among the file's pictures.
fn pictures_sized(p: &ibis_doc_model::Presentation, w: u32, h: u32) -> Vec<image::RgbaImage> {
    p.media.iter().filter(|m| m.format == ibis_doc_model::MediaFormat::Png).filter(|m| ibis_formats::dicom::png_size(&m.data) == Some((w, h))).map(|m| image::load_from_memory(&m.data).unwrap().to_rgba8()).collect()
}

/// The made picture's pixels: black inside `black`, the picture's gray at the places in `gray` and one pixel outside each black one.
fn check_black(img: &image::RgbaImage, black: &[RedactionRect], gray: &[RedactionRect], what: &str) {
    let inside = |p: (u32, u32)| black.iter().any(|r| p.0 >= r.x && p.0 < r.x + r.width && p.1 >= r.y && p.1 < r.y + r.height);
    for r in black {
        for p in [(r.x, r.y), (r.x + r.width - 1, r.y), (r.x, r.y + r.height - 1), (r.x + r.width - 1, r.y + r.height - 1), (r.x + r.width / 2, r.y + r.height / 2)] {
            assert_eq!(img.get_pixel(p.0, p.1).0, [0, 0, 0, 255], "{what}: {p:?} in {r:?} is black");
        }
        for p in [(r.x.wrapping_sub(1), r.y), (r.x + r.width, r.y), (r.x, r.y.wrapping_sub(1)), (r.x, r.y + r.height)] {
            if p.0 < img.width() && p.1 < img.height() && !inside(p) {
                assert_eq!(img.get_pixel(p.0, p.1).0, [GRAY, GRAY, GRAY, 255], "{what}: {p:?} just outside {r:?} is the picture's own");
            }
        }
    }
    for r in gray {
        for p in [(r.x, r.y), (r.x + r.width - 1, r.y + r.height - 1), (r.x + r.width / 2, r.y + r.height / 2)] {
            if !inside(p) {
                assert_eq!(img.get_pixel(p.0, p.1).0, [GRAY, GRAY, GRAY, 255], "{what}: {p:?} (where {r:?} was) is the picture's own");
            }
        }
    }
}

/// T32-T33 (R17): A, B and C; A and C moved; B deleted by the menu, undone, deleted by Delete; 挿入. The made picture is black where A and
/// C are now and gray where they were and where B was; on the three screens, and in the saved file opened again (no picture in it keeps
/// the original pixels).
fn t32_t33_pixels() {
    for (file, saved) in [("test/editing/pptx-plan.pptx", "k0216.pptx"), ("test/editing/docx-report.docx", "k0216.docx"), ("test/editing/xlsx-sales.xlsx", "k0216.xlsx")] {
        let mut s = Scenario::open(file);
        if file.ends_with(".docx") {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
        }
        crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_sized(W, H, false));
        s.menu("insert.medical-image");
        s.settle();
        place_abc(&mut s);
        let (a, b, c) = (middle(&mut s, A), middle(&mut s, B), middle(&mut s, C));
        s.click(a);
        s.dispatch_click_with(c, ctrl());
        s.drag(a, (a.0 + 30., a.1 + 20.));
        s.right_click(b);
        run_delete(&mut s);
        s.key("cmd-z");
        assert_eq!(rects(&mut s).len(), 3, "{file}: B is back");
        let p = middle(&mut s, B);
        s.click(p);
        s.key("delete");
        let left = rects(&mut s);
        assert_eq!(left.len(), 2, "{file}: {left:?}");
        assert!(left[0].x > A.x && left[1].x > C.x, "{file}: A and C moved: {left:?}");
        s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
        let made = pictures_sized(&s.with(|e, _| e.presentation().clone()), W, H);
        assert_eq!(made.len(), 1, "{file}: one picture of the size");
        check_black(&made[0], &left, &[A, B, C], &format!("T32 {file}"));
        s.save_as(saved);
        let again = s.reopen();
        let kept = pictures_sized(&again, W, H);
        assert!(!kept.is_empty(), "T33 {file}: the saved file has the picture");
        for img in &kept {
            check_black(img, &left, &[A, B, C], &format!("T33 {file}"));
        }
    }
}

/// T34, T40 (R17, R20): at the zoom 2.5, scrolled, and at the window scales 1 and 2: the wheel keeps the pixel under the pointer, a drag
/// places the rectangle at the pixels under the pointer, Ctrl + a click and the right-click hit it, and the made picture is black there.
fn t34_t40_scale() {
    for scale in [1.0f32, 2.0] {
        crate::shell::scenario::with_window_scale(scale, || {
            let mut s = open();
            let at = screen(&mut s, 320., 256.);
            let under = pixel_under(&mut s, at);
            s.update(|e, _, cx| e.dicom_wheel(point(px(at.0), px(at.1)), point(px(0.), px(20. * 2.5f32.ln() / 1.1f32.ln())), cx));
            s.settle();
            assert!((zoom(&mut s) - 2.5).abs() < 0.02, "T34 ×{scale}: zoom 2.5 ({})", zoom(&mut s));
            let still = pixel_under(&mut s, at);
            assert!((still.0 - under.0).abs() <= 1. && (still.1 - under.1).abs() <= 1., "T40 ×{scale}: the pixel under the pointer stays: {under:?} -> {still:?}");
            // A drag from (300, 240) to (360, 290) in the picture's pixels, by the screen.
            let (from, to) = (screen(&mut s, 300., 240.), screen(&mut s, 360., 290.));
            s.drag(from, to);
            let r = rects(&mut s);
            assert_eq!(r.len(), 1, "T34 ×{scale}");
            let near = |a: u32, b: u32| (a as i64 - b as i64).abs() <= 1;
            assert!(near(r[0].x, 300) && near(r[0].y, 240) && near(r[0].x + r[0].width, 360) && near(r[0].y + r[0].height, 290), "T34 ×{scale}: {r:?}");
            // A second one beside it; Ctrl + a click hits each, the right-click hits it.
            place(&mut s, RedactionRect { x: 380, y: 240, width: 30, height: 30 });
            let first = middle(&mut s, r[0]);
            let second = screen(&mut s, 395., 255.);
            s.click(first);
            s.dispatch_click_with(second, ctrl());
            assert_eq!(chosen(&mut s), vec![0, 1], "T40 ×{scale}: Ctrl + a click hits");
            s.click(second);
            s.right_click(first);
            assert_eq!(chosen(&mut s), vec![0], "T40 ×{scale}: the right-click hits");
            s.key("escape");
            let left = rects(&mut s);
            s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
            let made = pictures_sized(&s.with(|e, _| e.presentation().clone()), W, H);
            check_black(&made[0], &left, &[], &format!("T34 ×{scale}"));
        });
    }
}

/// T35 (R17): the real files of #246 (not in the repository: skipped with the reason when they are not there): the made picture is
/// black exactly in the rectangle and the file's own picture elsewhere.
fn t35_real_files() {
    let root = crate::shell::scenario::repo_root();
    for name in ["sample.dcm", "sample-burned-in.dcm"] {
        let path = root.join("test/github-issue/246").join(name);
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("T35: {} is not here; skipped", path.display());
            continue;
        };
        let plain = ibis_formats::dicom::anonymize_and_extract(&bytes, &Default::default()).unwrap().png_bytes.unwrap();
        let plain = image::load_from_memory(&plain).unwrap().to_rgba8();
        let (w, h) = plain.dimensions();
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        crate::shell::dicom_dialog::scenario_file::set(name, bytes);
        s.menu("insert.medical-image");
        s.settle();
        let (from, to) = (screen(&mut s, w as f32 * 0.2, h as f32 * 0.1), screen(&mut s, w as f32 * 0.6, h as f32 * 0.3));
        s.drag(from, to);
        let r = rects(&mut s);
        assert_eq!(r.len(), 1, "T35 {name}");
        let r = r[0];
        s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
        let made = pictures_sized(&s.with(|e, _| e.presentation().clone()), w, h);
        assert_eq!(made.len(), 1, "T35 {name}: the made picture");
        let img = &made[0];
        let mut wrong = 0usize;
        for y in 0..h {
            for x in 0..w {
                let inside = x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
                let want = if inside { [0, 0, 0, 255] } else { plain.get_pixel(x, y).0 };
                if img.get_pixel(x, y).0 != want {
                    wrong += 1;
                }
            }
        }
        assert_eq!(wrong, 0, "T35 {name}: black exactly in {r:?}, the file's own pixels elsewhere");
    }
}

/// T36 (R18): on the document, sheet and presentation screens: the wheel zooms, no table, Ctrl + a click, the menu's 削除 of two.
fn t36_three_screens() {
    let _probe = buttons::Probe::new();
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = open_on(file, W, H);
        let at = screen(&mut s, 320., 256.);
        wheel_lines(&mut s, at, 1.);
        assert!(zoom(&mut s) > 1.05, "T36 {file}: the wheel zooms");
        wheel_lines(&mut s, at, -1.);
        buttons::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(!buttons::all().iter().any(|k| k.contains("dicom-range")), "T36 {file}: no table");
        place_abc(&mut s);
        let (a, c) = (middle(&mut s, A), middle(&mut s, C));
        s.click(a);
        s.dispatch_click_with(c, ctrl());
        assert_eq!(chosen(&mut s), vec![0, 2], "T36 {file}: Ctrl + a click");
        s.right_click(a);
        run_delete(&mut s);
        assert_eq!(rects(&mut s), vec![B], "T36 {file}: the menu's 削除 takes both");
    }
}

/// T39, T43 (R19): in the dark appearance the picture's background and the rectangles stay black (what the made picture's pixels are);
/// the screenshots for the eye: A and C chosen, the menu, zoomed, dark.
fn t39_t43_dark() {
    let mut s = open();
    place_abc(&mut s);
    let (a, c) = (middle(&mut s, A), middle(&mut s, C));
    s.click(a);
    s.dispatch_click_with(c, ctrl());
    s.screenshot("k0216-t43-light-chosen");
    s.right_click(a);
    s.screenshot("k0216-t43-menu");
    s.key("escape");
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (w, img) = s.picture();
    let k = w as f32 / width;
    let at = |p: (f32, f32)| {
        let i = (((p.1 * k) as u32 * w + (p.0 * k) as u32) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    };
    let inside = at(middle(&mut s, B));
    assert!(inside.iter().all(|&v| v < 24), "T39: a rectangle is black in the dark appearance ({inside:?})");
    s.screenshot("k0216-t39-dark");
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    let at = screen(&mut s, 320., 256.);
    wheel_lines(&mut s, at, 6.);
    s.screenshot("k0216-t43-zoomed");
}
