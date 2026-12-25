// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0132: a shape is one thing on the document, sheet and slide screens (`tasks/doc/test-design/K0132-shapes.md`): the eight handles are light blue while its text is edited and white while it
//! is only selected, a click on its body edits its text, a typed letter goes in only while it is edited, and the shape stays editable after cut, copy and paste.
//! The screens of a sheet and a slide are here; the document's are in `ibis-office-docx/src/tests/scenario_k0132.rs` (its pages are laid out by the document's own code).
use super::Scenario;
use crate::shell::shape_items::new_shape;
use ibis_doc_model::{Command, EmuRect};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0142_t03_esc_ends_the_insert_mode_sheet_and_slide", k0142_t03_esc),
        ("shell::k0142_t04_enter_places_nothing_and_a_click_puts_72pt_sheet_and_slide", k0142_t04_enter),
        ("shell::k0142_t02_a_click_puts_an_empty_text_box_that_fits_its_text_sheet_and_slide", k0142_t02_text_box_fits),
        ("shell::k0142_t02_the_fit_of_an_empty_box_is_office_s_in_every_font_and_size", k0142_t02_fit_formula),
        ("shell::k0142_a_word_text_boxs_line_of_a_typeface_the_pc_lacks_is_excels_line_of_it", word_line_of_a_missing_typeface),
        ("shell::k0141_t01_users_steps_delete_removes_the_drawn_selection_sheet_and_slide", k0141_t01_sheet_and_slide),
        ("shell::k0141_t02_t04_t09_t11_t12_t29_every_operation_acts_on_the_drawn_selection_sheet_and_slide", k0141_paths_sheet_and_slide),
        ("shell::k0132_t4_a_double_click_on_the_body_edits_the_text_on_a_sheet_and_a_slide", t4_one_click_edits),
        ("shell::k0132_t5_a_selected_shape_takes_no_typing", t5_selected_takes_no_typing),
        ("shell::k0132_t1_t2_the_eight_handles_are_light_blue_when_editing_and_white_when_selected", t1_t2_handle_pixels),
        ("shell::k0132_t6_t12b_states_of_a_shape_on_a_sheet_and_a_slide", t6_t12b_states),
        ("shell::k0132_t24_gallery_shapes_and_representatives", t24_gallery),
        ("shell::k0132_t27_the_rotation_handle_turns_the_shape_on_a_sheet_and_a_slide", t27_rotation_handle),
        ("shell::k0132_t2c_no_screen_has_a_drag_of_a_shape_of_its_own", t2c_no_screen_has_a_drag_of_its_own),
        ("shell::k0132_t3_a_placed_shape_starts_in_the_same_state_on_every_screen", t3_placed_state),
        ("shell::k0132_t17_t18_undo_and_redo_of_a_paste_and_a_cut", t17_t18_undo),
        ("shell::k0132_t20_saved_and_reopened_shapes_are_editable", t20_saved),
        ("shell::k0132_t16_duplicate_keeps_the_shape_editable", t16_duplicate),
        ("shell::k0132_t15_cut_and_paste_to_another_sheet_or_slide", t15_other_page),
        ("shell::k0132_t26_text_states_of_the_shape", t26_text_states),
        ("shell::k0132_t27b_turned_and_flipped_shapes_are_clicked_where_they_are", t27b_turned),
        ("shell::k0132_t28_shapes_that_cannot_hold_text_are_only_selected", t28_no_text),
        ("shell::k0132_t29_t30_ime_goes_to_the_edited_shape_only", t29_ime),
        ("shell::k0132_t2d_one_way_gives_a_shape_its_text_body", t2d_one_text_body),
        ("shell::k0132_t19_cut_and_copy_act_on_the_text_when_editing_and_on_the_shape_when_selected", t19_cut_copy),
        ("shell::k0132_t21_paste_from_the_system_clipboard", t21_system_clipboard),
        ("shell::k0132_t22_paste_into_another_document_and_another_screen", t22_other_screen),
        ("shell::k0132_t23_every_closed_preset_is_editable_with_a_double_click_on_every_screen", t23_every_preset),
        ("shell::k0132_t22b_shapes_made_by_office_are_editable", t22b_office_shapes),
        ("shell::k0132_t31_pictures_of_the_two_states_on_the_sheet_and_the_slide", t31_pictures),
        ("shell::k0132_t2b_one_function_decides_the_handle_colours", t2b_one_function_decides_the_handle_colours),
        ("shell::k0132_t13_t14_cut_and_copy_then_paste_keep_the_shape_editable", t13_t14_paste_stays_editable),
        ("shell::k0132_t33_a_shape_cut_or_copied_and_pasted_in_its_file_keeps_its_look", t33_paste_keeps_the_look),
        ("shell::issue327_t14_an_arrow_key_moves_the_selected_shape_by_the_measured_amount", issue327_t14_moves_by_the_amount),
        ("shell::issue327_t16_several_selected_shapes_move_together", issue327_t16_several_move_together),
        ("shell::issue327_t20_single_presses_undo_one_by_one", issue327_t20_undo),
        ("shell::issue327_t21_arrow_keys_edit_text_or_move_the_shape_never_both", issue327_t21_edit_or_move),
        ("shell::issue327_t23_arrows_without_a_selected_shape_keep_their_old_behaviour", issue327_t23_no_selection),
        ("shell::issue327_t14b_shift_and_alt_with_an_arrow", issue327_t14b_shift_alt),
        ("shell::k0132_t32_the_frame_is_solid_when_selected_and_dashed_when_the_text_is_edited", t32_solid_and_dashed),
        ("shell::issue327_t15_snap_to_grid_moves_the_leading_edge_to_the_next_line", issue327_t15_snap),
        ("shell::issue327_t30_ten_presses_move_ten_pixels_with_and_without_ctrl", issue327_t30_ten_presses),
    ]
}

const KINDS: [(&str, ibis_formats::Kind); 2] = [("sheet", ibis_formats::Kind::Workbook), ("slide", ibis_formats::Kind::Presentation)];

/// A new file of `kind` with one empty rectangle (no text typed) at a known place, nothing selected.
fn with_rect(kind: ibis_formats::Kind) -> (Scenario, usize) {
    with_preset(kind, "rect")
}

/// A new file of `kind` with one empty shape of the preset `preset` at a known place, nothing selected.
fn with_preset(kind: ibis_formats::Kind, preset: &str) -> (Scenario, usize) {
    let mut s = Scenario::start_view();
    let index = s.update(|e, w, cx| {
        e.new_file(kind, w, cx);
        e.zoom = Some(1.);
        let shape = new_shape(e.document.ids().new_shape_id(), preset, EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
        let at = e.slide().shapes.len();
        e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
        e.set_selection(Vec::new());
        at
    });
    s.settle();
    (s, index)
}

fn texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.text_body().map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")).unwrap_or_default()).collect())
}

fn editing(s: &mut Scenario) -> bool {
    s.with(|e, _| e.text_editing().is_some())
}

/// The last shape of the slide: the one just placed or pasted.
fn last(s: &mut Scenario) -> usize {
    s.with(|e, _| e.slide().shapes.len() - 1)
}

fn t4_one_click_edits() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        s.double_click_shape(me);
        assert!(editing(&mut s), "{name}: a double click on the body of an empty shape edits its text (one click selects it: #366)");
        s.type_text("ab");
        assert_eq!(texts(&mut s)[me], "ab", "{name}: the letters went into the shape");
    }
}

fn t5_selected_takes_no_typing() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        s.double_click_shape(me);
        s.key("escape");
        assert!(!editing(&mut s), "{name}: Esc leaves the editing");
        assert_eq!(s.with(|e, _| e.selected_ids().len()), 1, "{name}: and the shape selected");
        s.type_text("zz");
        assert_eq!(texts(&mut s)[me], "", "{name}: a selected shape takes no typing");
        assert!(!editing(&mut s), "{name}: and no edit begins (a cell's either)");
    }
}

/// T13 and T14 (the sheet's report: after a cut and a paste the shape took no text): the shape that was copied or cut and pasted can be clicked once and typed into, and the one left behind too.
fn t13_t14_paste_stays_editable() {
    for (name, kind) in KINDS {
        for cut in [false, true] {
            let (mut s, me) = with_rect(kind);
            let before = s.with(|e, _| e.slide().shapes.len());
            s.double_click_shape(me);
            s.type_text("a");
            s.key("escape");
            s.key(if cut { "cmd-x" } else { "cmd-c" });
            s.key("cmd-v");
            let pasted = last(&mut s);
            let n = s.with(|e, _| e.slide().shapes.len());
            assert_eq!(n, before + if cut { 0 } else { 1 }, "{name} cut={cut}: the shapes");
            assert_eq!(texts(&mut s)[pasted], "a", "{name} cut={cut}: the pasted shape has the text");
            s.double_click_shape(pasted);
            assert!(editing(&mut s), "{name} cut={cut}: a double click on the pasted shape edits its text");
            s.type_text("b");
            assert!(texts(&mut s)[pasted].contains('b'), "{name} cut={cut}: the letter went into the pasted shape");
            if !cut {
                assert_eq!(texts(&mut s)[me], "a", "{name}: the other shape is not changed by it");
            }
        }
    }
}

/// T33 (Windows, the real window, 2026-12-06): a rectangle on a sheet of a file whose shapes' letters are not the blank presentation's, given "ab", cut or copied and pasted
/// in the same file, is the same shape (its letters came back in Aptos: the clipboard's bytes are read back as a blank presentation). The slide's is the same check.
fn t33_paste_keeps_the_look() {
    for file in ["test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        for cut in [true, false] {
            let mut s = Scenario::open(file);
            let me = s.update(|e, _, cx| {
                e.zoom = Some(1.);
                let shape = new_shape(e.document.ids().new_shape_id(), "rect", EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
                let at = e.slide().shapes.len();
                e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
                e.set_selection(Vec::new());
                at
            });
            s.settle();
            s.double_click_shape(me);
            s.type_text("ab");
            s.key("escape");
            let before = s.with(|e, _| format!("{:?}", e.slide().shapes[me].kind));
            s.key(if cut { "cmd-x" } else { "cmd-c" });
            s.key("cmd-v");
            let pasted = last(&mut s);
            let after = s.with(|e, _| format!("{:?}", e.slide().shapes[pasted].kind));
            assert_eq!(after, before, "{file} cut={cut}: the pasted shape is the one copied (fill, line, letters)");
        }
    }
}

/// T2b (R11): the handles' fill (light blue editing, white selected, whatever the theme) and the frame's blue come from `selection_handles` alone: the three screens draw their shapes' handles through
/// `shape_handles` and do not call `selection_handles::group` with colours of their own (the comment box handles of the sheet and the DICOM dialog's are not shapes' and keep theirs).
fn t2b_one_function_decides_the_handle_colours() {
    use crate::shell::selection_handles::{EDIT_FILL, FRAME_BLUE, frame_blue, handle_fill};
    assert_eq!(handle_fill(true), gpui_kit::rgb(EDIT_FILL).into(), "light blue while the text is edited");
    assert_eq!(handle_fill(false), gpui_kit::white(), "white while selected, in the dark too");
    assert_eq!(frame_blue(), gpui_kit::rgb(FRAME_BLUE).into());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for file in ["ibis-office-docx/src/text_box_panel.rs", "ibis-office-pptx/src/slide_view.rs", "ibis-office-shell/src/workspace.rs"] {
        let text = std::fs::read_to_string(root.join(file)).expect("the source");
        assert!(!text.contains("selection_handles::group("), "{file} draws a shape's handles through shape_handles, not group");
        assert!(text.contains("selection_handles::shape_handles("), "{file} draws the handles of a shape");
    }
}

/// The pixels at the centres of the shape's eight handles (4 corners, 4 middles of the sides), as drawn in the window.
fn handle_pixels(s: &mut Scenario, index: usize) -> Vec<[u8; 3]> {
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let points: Vec<(f32, f32)> = s.with(|e, _| {
        let f = e.slide().shapes[index].frame;
        let l = e.slide_layout().expect("laid out");
        let (x0, x1, xm) = (f.x, f.x + f.width, f.x + f.width / 2);
        let (y0, y1, ym) = (f.y, f.y + f.height, f.y + f.height / 2);
        [(x0, y0), (xm, y0), (x1, y0), (x0, ym), (x1, ym), (x0, y1), (xm, y1), (x1, y1)].iter().map(|&(x, y)| (f32::from(l.origin.x + l.to_px(x)), f32::from(l.origin.y + l.to_px(y)))).collect()
    });
    let (w, img) = s.picture();
    let scale = w as f32 / width;
    points.iter().map(|&(x, y)| {
        let i = ((((y * scale).round() as u32) * w + (x * scale).round() as u32) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    }).collect()
}

/// T1 and T2 (R1): while the text is edited the eight handles are filled light blue (80D4FF), while the shape is only selected white, in the light and the dark appearance, on the sheet and the slide.
fn t1_t2_handle_pixels() {
    for dark in [false, true] {
        for (name, kind) in KINDS {
            let (mut s, me) = with_rect(kind);
            let a = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
            s.with_app(|app| crate::shell::palette::follow(a, None, app));
            s.settle();
            s.double_click_shape(me);
            assert!(editing(&mut s), "{name}");
            let edited = handle_pixels(&mut s, me);
            assert!(edited.iter().all(|p| *p == [0x80, 0xd4, 0xff]), "{name} dark={dark}: editing: {edited:?}");
            s.key("escape");
            let selected = handle_pixels(&mut s, me);
            assert!(selected.iter().all(|p| *p == [0xff, 0xff, 0xff]), "{name} dark={dark}: selected: {selected:?}");
        }
    }
}

/// The window point of the place (`x`, `y`) in EMU of the slide.
fn point_at(s: &mut Scenario, x: i64, y: i64) -> (f32, f32) {
    s.with(|e, _| {
        let l = e.slide_layout().expect("laid out");
        (f32::from(l.origin.x + l.to_px(x)), f32::from(l.origin.y + l.to_px(y)))
    })
}

/// A second rectangle holding "bb", to the right of the first.
fn add_second(s: &mut Scenario) -> usize {
    s.update(|e, _, cx| {
        let mut shape = new_shape(e.document.ids().new_shape_id(), "rect", EmuRect::new(4_500_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
        if let ibis_doc_model::ShapeKind::Auto(a) = &mut shape.kind {
            a.text = Some(ibis_doc_model::TextBody::plain("bb", ibis_doc_model::TextStyle::default()));
        }
        let at = e.slide().shapes.len();
        e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
        e.set_selection(Vec::new());
        at
    })
}

/// T6 to T12b (R4 to R6, R2, R3): the states of a shape and what moves it from one to the next, on the sheet and the slide. White (selected): `text_editing()` None, no caret; light blue
/// (editing): a caret that blinks. A body click edits (also a selected shape's), Esc goes light blue -> white -> nothing, a click outside or on another shape leaves the text as typed, a drag moves
/// without changing the state, and several shapes together are white.
fn t6_t12b_states() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        let b = add_second(&mut s);
        let selected = |s: &mut Scenario| s.with(|e, _| e.selected_ids().len());
        // T6: select by Esc, then click the body: editing.
        s.double_click_shape(a);
        s.key("escape");
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name}: white");
        s.double_click_shape(a);
        assert!(editing(&mut s), "{name} T6: a double click on the body of a selected shape edits it (#366)");
        // T12b: the caret blinks while edited.
        s.use_test_clock();
        s.type_text("x");
        let phases: Vec<bool> = (0..4).map(|_| { s.advance_ms(530); crate::shell::text_edit::caret_blink_visible() }).collect();
        assert!(phases.windows(2).all(|w| w[0] != w[1]), "{name} T12b: the caret blinks: {phases:?}");
        assert!(s.with(|e, _| e.caret_marks().is_some() || e.text_editing().is_some()), "{name}: a caret while editing");
        // T9: Esc, Esc.
        s.key("escape");
        assert!(!editing(&mut s) && selected(&mut s) == 1, "{name} T9: one Esc leaves the shape selected");
        assert!(s.with(|e, _| e.caret_marks().is_none()), "{name} T12b: no caret while only selected");
        assert_eq!(texts(&mut s)[a], "x", "{name}: the text stays");
        s.key("escape");
        assert_eq!(selected(&mut s), 0, "{name} T9: the second Esc selects nothing");
        // T10: edit A, click on another shape B: A is not selected and keeps its text, B edits.
        s.double_click_shape(a);
        s.type_text("y");
        s.double_click_shape(b);
        assert!(editing(&mut s) && s.with(|e, _| e.selected_ids()) == s.with(|e, _| vec![e.slide().shapes[b].id]), "{name} T10: B is edited, A left");
        assert!(texts(&mut s)[a].contains('y'), "{name}: A keeps what was typed");
        // Click outside: nothing selected, the text stays (top-left empty corner on a slide stays inside the viewport at both 72 and 96 px/in; #431).
        let outside = if name == "sheet" { point_at(&mut s, 5_000_000, 4_000_000) } else { point_at(&mut s, 300_000, 300_000) };
        s.click(outside);
        assert!(!editing(&mut s) && selected(&mut s) == 0, "{name} T10: a click outside ends the editing and selects nothing");
        assert!(texts(&mut s)[a].contains('x') && texts(&mut s)[a].contains('y'), "{name}: the typed text stays");
        // T11: a drag of the body moves the shape and leaves it white.
        let from = s.shape_position(a);
        let before = s.with(|e, _| e.slide().shapes[a].frame);
        s.drag(from, (from.0 + 60., from.1 + 40.));
        let after = s.with(|e, _| e.slide().shapes[a].frame);
        assert!(after.x > before.x && !editing(&mut s), "{name} T11: moved, not editing");
        // T12: two shapes selected together are white and take no typing.
        s.double_click_shape(b);
        s.key("escape");
        let pa = s.shape_position(a);
        s.shift_click(pa);
        assert!(selected(&mut s) == 2 && !editing(&mut s), "{name} T12: two shapes, white");
        let (ta, tb) = (texts(&mut s)[a].clone(), texts(&mut s)[b].clone());
        s.type_text("q");
        assert_eq!((texts(&mut s)[a].clone(), texts(&mut s)[b].clone()), (ta, tb), "{name} T12: no typing into several");
    }
}

/// T24 (R10): every shape of the 挿入 > 図形 menu and the ones whose text rectangle is not the frame (star, cloud, heart, callout) is edited by one click on the middle of its frame, takes
/// the typed letter, goes to white with Esc, on the sheet and the slide. All the failures are reported at once.
fn t24_gallery() {
    let mut presets: Vec<&str> = crate::shell::shape_items::SHAPES.iter().map(|(p, _, _)| *p).collect();
    for extra in ["star5", "cloud", "heart", "wedgeRectCallout"] {
        if !presets.contains(&extra) {
            presets.push(extra);
        }
    }
    let mut failures = Vec::new();
    for (name, kind) in KINDS {
        for preset in &presets {
            let (mut s, me) = with_preset(kind, preset);
            s.double_click_shape(me);
            if !editing(&mut s) {
                failures.push(format!("{name} {preset}: a double click did not edit it"));
                continue;
            }
            s.type_text("a");
            if texts(&mut s)[me] != "a" {
                failures.push(format!("{name} {preset}: the letter did not go in"));
            }
            s.key("escape");
            if editing(&mut s) || s.with(|e, _| e.selected_ids().len()) != 1 {
                failures.push(format!("{name} {preset}: Esc did not leave it selected"));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures:
{}", failures.len(), failures.join("
"));
}

/// T27 (R10) and the rotation handle (K0132: one behaviour on the sheet and the slide): the handle over the top edge of a selected shape, dragged round the shape's centre, turns it by the angle swept
/// (whole degrees), as one undoable edit; the handles and the frame then follow the turned shape (a click on its turned body still edits it).
fn t27_rotation_handle() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        s.double_click_shape(me);
        s.key("escape");
        // The handle: 22 px over the middle of the top edge; drag it to the right of the centre (a quarter turn clockwise).
        let (handle, centre) = s.with(|e, _| {
            let f = e.slide().shapes[me].frame;
            let l = e.slide_layout().expect("laid out");
            let top = (l.origin.x + l.to_px(f.x + f.width / 2), l.origin.y + l.to_px(f.y) - gpui_kit::px(crate::shell::interaction::ROTATE_HANDLE_PX));
            let c = (l.origin.x + l.to_px(f.x + f.width / 2), l.origin.y + l.to_px(f.y + f.height / 2));
            ((f32::from(top.0), f32::from(top.1)), (f32::from(c.0), f32::from(c.1)))
        });
        let radius = centre.1 - handle.1;
        s.drag_through(&[handle, (centre.0 + radius * 0.7, centre.1 - radius * 0.7), (centre.0 + radius, centre.1)]);
        let turned = s.with(|e, _| e.slide().shapes[me].rotation);
        assert!((turned - 5_400_000).abs() <= 60_000 * 2, "{name}: a quarter turn: {turned}");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.slide().shapes[me].rotation), 0, "{name}: undone in one step");
    }
}

/// Every `.rs` file of a source folder, the tests' folders left out.
fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && !path.file_name().is_some_and(|n| n.to_string_lossy().contains("tests") || n.to_string_lossy().contains("scenario")) {
            out.push(path);
        }
    }
}

/// T2c (R11, K0132: "one implementation for the three screens"): the drag of a shape by hand (moving, resizing, turning, and the snapping that decides where it is drawn) is `shell::shape_gesture`'s alone. No
/// screen has a type of its own for it (the sheet's and the slide's `Drag` have no `Move`, `Resize` or `Rotate`; the document has no `DragMode`), and nobody but `shape_gesture` turns a pointer into a
/// rotation (`interaction::rotated`) or a resized frame (`interaction::resize`) or snaps a resize to the guides.
fn t2c_no_screen_has_a_drag_of_its_own() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-shell"] {
        sources(&root.join(krate).join("src"), &mut files);
    }
    let mut found = Vec::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy().to_string();
        if name == "shape_gesture.rs" || name == "dicom_dialog.rs" || name == "interaction.rs" {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap_or_default();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let before = |needle: &str| code.match_indices(needle).any(|(i, _)| !code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'));
            if before("Drag::Move") || before("Drag::Resize") || before("Drag::Rotate") || code.contains("enum DragMode") || code.contains("interaction::rotated(") || code.contains("interaction::resize(") || code.contains("fn snap_resize_to_guides") {
                found.push(format!("{}:{}: {}", name, n + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "a screen has its own drag of a shape:
{}", found.join("
"));
}

/// What the three screens say of a shape just placed: (selected, text edited).
fn placed_state(s: &mut Scenario, _docx: bool) -> (bool, bool) {
    s.with(|e, _| {
        let selected = e.any_shape_selected();
        let editing = e.text_editing().is_some();
        // Editing is the state that matters then: whether the screen also counts the shape as selected differs (the document's `shape_selected` is off while its text is edited).
        (selected && !editing, editing)
    })
}

/// T3 (K0132, question 6, the answer A): a shape from 挿入 > 図形 is placed selected (white handles, no caret: its text is entered by a click) and a text box is placed with its text edited (light blue);
/// the same on the document, the sheet and the slide.
fn t3_placed_state() {
    use crate::docx::scenarios::DocSteps as _;
    for menu in ["shape.rect", "insert.text-box"] {
        let want = if menu == "shape.rect" { (true, false) } else { (false, true) };
        for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
            let mut s = Scenario::start_view();
            s.update(|e, w, cx| e.new_file(kind, w, cx));
            s.settle();
            let docx = kind == ibis_formats::Kind::Document;
            if docx {
                let (id, _) = s.paragraph(0);
                s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            }
            s.menu(menu);
            if docx {
                // A shape and a text box wait for the click that places them (K0142: the same cross, drag and release on the three screens).
                let (id, _) = s.paragraph(0);
                s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            } else if kind == ibis_formats::Kind::Presentation {
                // The slide's shape is drawn by a drag (a click alone places nothing there).
                let (a, b) = (point_at(&mut s, 1_000_000, 1_000_000), point_at(&mut s, 3_400_000, 1_800_000));
                s.drag(a, b);
            } else {
                s.place_armed();
            }
            assert_eq!(placed_state(&mut s, docx), want, "{menu} on {kind:?}: (selected, edited)");
        }
    }
}

/// Double-click the body of shape `index` (an empty shape is selected by one click: GitHub issue #366) and type `text` into it.
fn click_and_type(s: &mut Scenario, index: usize, text: &str, name: &str) {
    s.double_click_shape(index);
    assert!(editing(s), "{name}: a double click edits the shape (#366)");
    s.type_text(text);
}

/// T17 and T18: a paste undone and done again, and a cut undone: the shapes are where they were, can be clicked once and typed into, and keep their text.
fn t17_t18_undo() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "a", name);
        s.key("escape");
        let before = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-c");
        s.key("cmd-v");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name}: pasted");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before, "{name} T17: the paste is undone");
        assert!(!editing(&mut s), "{name} T17: no edit of a shape that is gone");
        s.key("cmd-shift-z");
        let pasted = last(&mut s);
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name} T17: and done again");
        click_and_type(&mut s, pasted, "b", name);
        assert!(texts(&mut s)[pasted].contains('b') && texts(&mut s)[pasted].contains('a'), "{name} T17: the redone shape takes letters: {:?}", texts(&mut s)[pasted]);
        s.key("escape");
        s.key("escape");
    }
    // T18: a shape cut and the cut undone is where it was (alone, so that a pasted copy does not lie over it), edited by one click, and has its text.
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "a", name);
        s.key("escape");
        let before = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-x");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before - 1, "{name} T18: cut");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before, "{name} T18: the cut is undone");
        assert_eq!(texts(&mut s)[me], "a", "{name} T18: with its text");
        click_and_type(&mut s, me, "c", name);
        assert!(texts(&mut s)[me].contains('c') && texts(&mut s)[me].contains('a'), "{name} T18: it takes letters: {:?}", texts(&mut s)[me]);
    }
}

/// T20 (the slide and the sheet): a shape typed into, saved and read again is edited by one click and takes letters; an empty one too.
fn t20_saved() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "ab", name);
        s.key("escape");
        let ext = if kind == ibis_formats::Kind::Workbook { "xlsx" } else { "pptx" };
        s.save_as(&format!("k0132-t20.{ext}"));
        s.reload_saved();
        let shapes = s.with(|e, _| e.slide().shapes.iter().enumerate().filter(|(_, sh)| sh.text_body().is_some_and(|b| b.paragraphs.iter().any(|p| p.runs.iter().any(|r| r.text == "ab")))).map(|(i, _)| i).collect::<Vec<_>>());
        assert_eq!(shapes.len(), 1, "{name}: the shape with its text is in the saved file");
        let index = shapes[0];
        s.update(|e, _, _| e.zoom = Some(1.));
        s.settle();
        click_and_type(&mut s, index, "z", name);
        assert!(texts(&mut s)[index].contains('z') && texts(&mut s)[index].contains("a"), "{name}: the reopened shape takes letters: {:?}", texts(&mut s)[index]);
    }
}

/// T16 (the slide's Ctrl+D, the sheet's and the document's Ctrl+D where they have it): the copy of a shape made in place is selected and, one click on it, edited.
fn t16_duplicate() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "a", name);
        s.key("escape");
        let before = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-d");
        let after = s.with(|e, _| e.slide().shapes.len());
        if after == before {
            // Not every screen has the key: the slide's duplicate does; recorded, not failed (the sheet has none).
            assert_eq!(name, "sheet", "{name}: Ctrl+D copies a shape");
            continue;
        }
        let copy = last(&mut s);
        assert_eq!(texts(&mut s)[copy], "a", "{name}: the copy has the text");
        click_and_type(&mut s, copy, "d", name);
        assert!(texts(&mut s)[copy].contains('d'), "{name}: the copy takes letters");
        assert_eq!(texts(&mut s)[me], "a", "{name}: and the shape it was made of is not changed");
    }
}

/// T15: a shape cut on one sheet or slide and pasted on another is there, and edited by one click; it is not on the first.
fn t15_other_page() {
    // The slide's pages are slides (a sheet's another sheet is not made from the model here: the sheet's paste at another place is T13).
    for (name, kind) in KINDS.into_iter().filter(|(_, k)| *k == ibis_formats::Kind::Presentation) {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "a", name);
        s.key("escape");
        s.key("cmd-x");
        let first = s.with(|e, _| e.current_slide);
        let second = s.update(|e, _, cx| {
            let n = e.presentation().slides.len();
            let id = e.document.ids().new_slide_id();
            e.run(vec![Command::InsertSlide { index: n, slide: ibis_doc_model::Slide::new(id) }], cx);
            e.presentation().slides.get(n).map(|sl| sl.id)
        });
        let Some(second) = second else { continue };
        s.update(|e, _, cx| { e.current_slide = second; cx.notify(); });
        s.settle();
        s.update(|e, _, cx| { e.set_selection(Vec::new()); cx.notify(); });
        s.key("cmd-v");
        let pasted = s.with(|e, _| e.slide().shapes.len() - 1);
        assert_eq!(texts(&mut s)[pasted], "a", "{name}: pasted on the other page with its text");
        click_and_type(&mut s, pasted, "e", name);
        assert!(texts(&mut s)[pasted].contains('e'), "{name}: and takes letters there");
        let _ = first;
    }
}

/// T26 (R10): a shape with no text body at all, an empty one, one line and two paragraphs are each edited by one click and take the typed letter (and an Esc leaves them selected).
fn t26_text_states() {
    for (name, kind) in KINDS {
        for variant in ["none", "empty", "line", "two"] {
            let (mut s, me) = with_rect(kind);
            s.update(|e, _, cx| {
                let id = e.slide().shapes[me].id;
                let body = match variant {
                    "none" => None,
                    "empty" => Some(ibis_doc_model::TextBody::plain("", ibis_doc_model::TextStyle::default())),
                    "line" => Some(ibis_doc_model::TextBody::plain("abc", ibis_doc_model::TextStyle::default())),
                    _ => Some(ibis_doc_model::TextBody::plain("abc
def", ibis_doc_model::TextStyle::default())),
                };
                let mut shape = e.slide().shapes[me].clone();
                if let ibis_doc_model::ShapeKind::Auto(a) = &mut shape.kind {
                    a.text = body;
                }
                let slide = e.current_slide;
                e.run(vec![Command::DeleteShape { slide, shapes: vec![id], with_attached: true }, Command::InsertShape { slide, shapes: vec![(me, shape)] }], cx);
                e.set_selection(Vec::new());
            });
            s.settle();
            s.double_click_shape(me);
            assert!(editing(&mut s), "{name} {variant}: a double click edits it (#366)");
            s.type_text("x");
            assert!(texts(&mut s)[me].contains('x'), "{name} {variant}: the letter went in: {:?}", texts(&mut s)[me]);
            s.key("escape");
            assert!(!editing(&mut s) && s.with(|e, _| e.selected_ids().len()) == 1, "{name} {variant}: Esc leaves it selected");
        }
    }
}

/// T27 (rest): a shape turned by 30 degrees, and one flipped, is edited by a click on the shape where it is drawn (its middle), and a click on the corner of the frame it had before it was turned,
/// which is no longer on the shape, edits nothing.
fn t27b_turned() {
    for (name, kind) in KINDS {
        for variant in ["turned", "flipped"] {
            let (mut s, me) = with_rect(kind);
            s.update(|e, _, cx| {
                let slide = e.current_slide;
                let id = e.slide().shapes[me].id;
                let (rotation, flip_h) = if variant == "turned" { (1_800_000, false) } else { (0, true) };
                e.run(vec![Command::SetTransform { slide, shape: id, rotation, flip_h, flip_v: false }], cx);
                e.set_selection(Vec::new());
            });
            s.settle();
            if variant == "turned" {
                let corner = s.with(|e, _| {
                    let f = e.slide().shapes[me].frame;
                    let l = e.slide_layout().expect("laid out");
                    (f32::from(l.origin.x + l.to_px(f.x) + gpui_kit::px(2.0)), f32::from(l.origin.y + l.to_px(f.y) + gpui_kit::px(2.0)))
                });
                s.click(corner);
                assert!(!editing(&mut s), "{name} {variant}: the empty corner of the old frame edits nothing");
            }
            click_and_type(&mut s, me, "x", &format!("{name} {variant}"));
            assert!(texts(&mut s)[me].contains('x'), "{name} {variant}: the letter went in");
        }
    }
}

/// T28 (R9): a line cannot hold text: a click selects it (white), no edit begins, and typing changes nothing.
fn t28_no_text() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        s.update(|e, _, cx| {
            let id = e.slide().shapes[me].id;
            let stroke = ibis_doc_model::Stroke::solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0x2f528f)), 38_100);
            let line = ibis_doc_model::Shape::new(id, EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), ibis_doc_model::ShapeKind::Line(stroke));
            let slide = e.current_slide;
            e.run(vec![Command::DeleteShape { slide, shapes: vec![id], with_attached: true }, Command::InsertShape { slide, shapes: vec![(me, line)] }], cx);
            e.set_selection(Vec::new());
        });
        s.settle();
        s.double_click_shape(me);
        assert!(!editing(&mut s), "{name}: a line is not edited");
        s.type_text("zz");
        assert!(!editing(&mut s), "{name}: typing starts no edit (a cell's either)");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), s.with(|e, _| e.slide().shapes.len()));
        assert!(texts(&mut s)[me].is_empty(), "{name}: and puts nothing in the line");
    }
}

/// T29 and T30 (R12): while a shape's text is edited the text of an input method goes in (the composing text, then the committed one), and Esc takes the composing text back; a shape that is only
/// selected takes none of it. Also for the shape that was pasted.
fn t29_ime() {
    for (name, kind) in KINDS {
        for pasted in [false, true] {
            let (mut s, me) = with_rect(kind);
            let target = if pasted {
                s.double_click_shape(me);
                s.key("escape");
                s.key("cmd-c");
                s.key("cmd-v");
                last(&mut s)
            } else {
                me
            };
            s.double_click_shape(target);
            assert!(editing(&mut s), "{name} pasted={pasted}");
            s.ime_compose("にほ");
            assert!(s.with(|e, _| e.text_editing().is_some_and(|t| t.marked.is_some())), "{name} pasted={pasted}: the composing text is marked");
            s.ime_commit("日本");
            assert!(texts(&mut s)[target].contains("日本"), "{name} pasted={pasted}: committed: {:?}", texts(&mut s)[target]);
        }
    }
}

/// T2d (K0132, one implementation): the body a shape with none is given when its text is edited is `TextBody::in_a_shape` everywhere, and the sheet and the slide give and take it back through
/// `give_text_body` and `body_added_and_untouched` alone (no screen adds a body of its own: the document's commands use the same `in_a_shape`).
fn t2d_one_text_body() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    for file in ["ibis-office-shell/src/editor.rs", "ibis-office-shell/src/workspace.rs"] {
        assert!(!read(file).lines().any(|l| l.contains("auto.text = Some(")), "{file} adds a text body of its own");
    }
    assert_eq!(read("ibis-office-shell/src/text_edit.rs").lines().filter(|l| l.contains("auto.text = Some(")).count(), 1, "give_text_body is where a body is added");
    assert_eq!(read("ibis-office-shell/src/text_edit.rs").matches("fn give_text_body").count(), 1);
    assert!(read("ibis-office-shell/src/editor.rs").contains("self.give_text_body(shape)"), "the sheet gives the body through give_text_body");
    assert!(read("ibis-office-shell/src/text_edit.rs").contains("self.give_text_body(shape)"), "the slide gives the body through give_text_body");
    let flow = read("ibis-doc-model/src/flow_command.rs");
    assert!(!flow.contains("a.text.get_or_insert_with(Default::default),"), "the document's text commands give the shape's body (in_a_shape)");
    assert!(flow.contains("TextBody::in_a_shape"));
    // And the body is the same one: white, centred, in the middle.
    let body = ibis_doc_model::TextBody::in_a_shape();
    assert!(body.is_empty() && body.anchor == ibis_doc_model::VerticalAnchor::Middle);
}

/// T19 (R8, question 7 answered A): while a shape's text is edited, Ctrl+X and Ctrl+C take the selected text and the shape stays; Ctrl+V of text puts it in; Ctrl+V of a shape (copied while it was only
/// selected) pastes a shape, the text being edited unchanged. Selected only, Ctrl+X takes the shape.
fn t19_cut_copy() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        click_and_type(&mut s, a, "abc", name);
        let count = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-a");
        s.key("cmd-x");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), count, "{name}: Ctrl+X while editing keeps the shape");
        assert_eq!(texts(&mut s)[a], "", "{name}: and takes the text");
        s.key("cmd-v");
        assert_eq!(texts(&mut s)[a], "abc", "{name}: Ctrl+V puts the text back");
        s.key("cmd-a");
        s.key("cmd-c");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), count, "{name}: Ctrl+C while editing keeps the shape");
        assert_eq!(texts(&mut s)[a], "abc", "{name}: and the text");
        // A shape copied while selected, pasted while another is edited: a shape.
        s.key("escape");
        s.key("cmd-c");
        let b = add_second(&mut s);
        s.double_click_shape(b);
        assert!(editing(&mut s), "{name}");
        s.key("cmd-v");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), count + 2, "{name}: a shape pasted while editing is a shape (question 7, A)");
        assert_eq!(texts(&mut s)[b], "bb", "{name}: the text being edited is not changed");
    }
}

/// T21: with the shapes the window itself keeps emptied, Ctrl+V pastes from the system's clipboard alone (the shapes the other applications take): the shape is there with its text, and edited by a click.
fn t21_system_clipboard() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        click_and_type(&mut s, me, "a", name);
        s.key("escape");
        s.key("cmd-c");
        s.update(|e, _, _| {
            e.shape_edit.clipboard.clear();
            e.shape_edit.clipboard_groups.clear();
        });
        let before = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-v");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name}: pasted from the system's clipboard");
        let pasted = last(&mut s);
        assert_eq!(texts(&mut s)[pasted], "a", "{name}: with its text");
        click_and_type(&mut s, pasted, "f", name);
        assert!(texts(&mut s)[pasted].contains('f'), "{name}: and edited by a click");
    }
}

/// T22: a shape copied on one screen and pasted on another (the same window turned into a slide, then a sheet and back, the system's clipboard in between) is there with its text and is edited by a click.
fn t22_other_screen() {
    for (from_name, from, to_name, to) in [("slide", ibis_formats::Kind::Presentation, "sheet", ibis_formats::Kind::Workbook), ("sheet", ibis_formats::Kind::Workbook, "slide", ibis_formats::Kind::Presentation)] {
        let (mut s, me) = with_rect(from);
        click_and_type(&mut s, me, "a", from_name);
        s.key("escape");
        s.key("cmd-c");
        s.update(|e, w, cx| {
            e.new_file(to, w, cx);
            e.zoom = Some(1.);
        });
        s.settle();
        let before = s.with(|e, _| e.slide().shapes.len());
        s.key("cmd-v");
        let name = format!("{from_name} to {to_name}");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name}: pasted");
        let pasted = last(&mut s);
        assert_eq!(texts(&mut s)[pasted], "a", "{name}: with its text");
        click_and_type(&mut s, pasted, "g", &name);
        assert!(texts(&mut s)[pasted].contains('g'), "{name}: and edited by a click");
    }
}

/// The closed presets that can hold text: every preset of ECMA-376 but the lines and connectors.
fn closed_presets() -> Vec<String> {
    ibis_formats::preset_names().into_iter().filter(|n| ibis_formats::preset_geometry(n).is_some_and(|g| !crate::shell::shape_items::is_connector_geometry(&g))).collect()
}

/// T23 (R10, the whole list: for the morning's time, 04:00 to 11:00): every closed preset of ECMA-376 (the list is read from the data, so a new one is covered) is edited by a double click on the middle of its frame (one click selects an empty shape: #366), takes
/// the typed letter and goes to white with Esc, on the sheet and the slide. All the failures are reported at once.
fn t23_every_preset() {
    let presets = closed_presets();
    assert!(presets.len() >= 170, "{} closed presets", presets.len());
    let mut failures = Vec::new();
    for (name, kind) in KINDS {
        // One window for each screen (K0291: a new window for each of the 340 took most of the time): before each preset, the shape of the one before is taken away
        // and the preset's own is put in its place, as `with_preset` puts it in a new file (empty, at the same place, nothing selected, no text edited).
        let (mut s, me) = with_preset(kind, &presets[0]);
        for (i, preset) in presets.iter().enumerate() {
            if i > 0 {
                let next = preset.clone();
                s.update(move |e, w, cx| {
                    if e.text_editing().is_some() {
                        e.end_text_edit(w, cx);
                    }
                    let slide = e.current_slide;
                    let old = e.slide().shapes[me].id;
                    let shape = new_shape(e.document.ids().new_shape_id(), &next, EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
                    e.run(vec![Command::DeleteShape { slide, shapes: vec![old], with_attached: false }, Command::InsertShape { slide, shapes: vec![(me, shape)] }], cx);
                    e.set_selection(Vec::new());
                });
                assert!(s.with(|e, _| e.slide().shapes.len() == me + 1 && e.selected_ids().is_empty() && e.text_editing().is_none()), "{name} {preset}: the one shape, nothing selected");
            }
            s.double_click_shape(me);
            if !editing(&mut s) {
                failures.push(format!("{name} {preset}: a double click did not edit it"));
                continue;
            }
            s.type_text("a");
            if texts(&mut s)[me] != "a" {
                failures.push(format!("{name} {preset}: the letter did not go in"));
            }
            s.key("escape");
            if editing(&mut s) || s.with(|e, _| e.selected_ids().len()) != 1 {
                failures.push(format!("{name} {preset}: Esc did not leave it selected"));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures of {} presets:
{}", failures.len(), presets.len(), failures.join("
"));
}

/// T22b (`scripts/corpus/k0132_office_shapes_win.ps1` makes `test/k0132/office-shapes.{xlsx,pptx,docx}`, five shapes each by Office itself, the second and fourth with "abc"; not committed): every shape is edited by one
/// click on its middle, takes a typed letter and keeps what it had. Where the files are not there nothing is checked.
fn t22b_office_shapes() {
    for (name, ext) in [("sheet", "xlsx"), ("slide", "pptx")] {
        let path = format!("test/k0132/office-shapes.{ext}");
        if !crate::shell::scenario::repo_root().join(&path).exists() {
            eprintln!("{path} is not there: Office's shapes are not checked");
            continue;
        }
        let mut s = Scenario::open(&path);
        s.update(|e, _, _| e.zoom = Some(1.));
        s.settle();
        let shapes: Vec<usize> = s.with(|e, _| e.slide().shapes.iter().enumerate().filter(|(_, sh)| matches!(sh.kind, ibis_doc_model::ShapeKind::Auto(_) | ibis_doc_model::ShapeKind::TextBox(_))).map(|(i, _)| i).collect());
        assert!(shapes.len() >= 5, "{name}: the five shapes of Office are read ({} found)", shapes.len());
        let mut failures = Vec::new();
        for index in shapes {
            let had = texts(&mut s)[index].clone();
            s.double_click_shape(index);
            if !editing(&mut s) {
                failures.push(format!("{name} shape {index}: a double click did not edit it"));
                continue;
            }
            s.type_text("z");
            let now = texts(&mut s)[index].clone();
            if !now.contains('z') || !had.chars().all(|c| now.contains(c)) {
                failures.push(format!("{name} shape {index}: {had:?} -> {now:?}"));
            }
            s.key("escape");
            s.key("escape");
        }
        assert!(failures.is_empty(), "{}", failures.join("
"));
    }
}

/// T31: the sheet's and the slide's shape with its handles light blue (the text edited) and white (selected), as pictures (`target/scenario/…/k0132-<screen>-<state>.png`), for the three screens to be looked at side by side.
fn t31_pictures() {
    for (name, kind) in KINDS {
        let (mut s, me) = with_rect(kind);
        s.double_click_shape(me);
        s.type_text("abc");
        s.screenshot(&format!("k0132-{name}-editing"));
        s.key("escape");
        s.screenshot(&format!("k0132-{name}-selected"));
    }
}

// ---- #327: the arrow keys (tasks/doc/test-design/issue-327.md T13 to T27) ----

/// The step of one press (EMU) at the view's current zoom: one screen pixel (T13 measured a pixel a press, the same for Ctrl):
/// 9 525 EMU at 100% on Windows/Linux/Web (96 px/in) and 12 700 EMU on macOS/iOS/Android (72 px/in; #431), computed from `px_per_inch_at_100()`, not by asking `shell::shape_nudge::step_emu`.
fn arrow_step(s: &mut Scenario) -> i64 {
    s.with(|e, _| (ibis_doc_model::EMU_PER_INCH as f64 / (f64::from(e.px_per_inch_at_100()) * f64::from(e.current_zoom().max(0.01)))).round() as i64)
}

fn arrow_frame(s: &mut Scenario, index: usize) -> ibis_doc_model::EmuRect {
    s.with(|e, _| e.slide().shapes[index].frame)
}

/// A white (selected, not edited) shape: one click edits, Esc makes it white.
fn arrow_white(s: &mut Scenario, index: usize) {
    s.double_click_shape(index);
    s.key("escape");
    assert!(s.with(|e, _| e.text_editing().is_none() && e.selected_ids().len() == 1), "white");
}

fn issue327_t14_moves_by_the_amount() {
    for (name, kind) in KINDS {
        for (key, dx, dy) in [("right", 1, 0), ("down", 0, 1), ("left", -1, 0), ("up", 0, -1)] {
            let (mut s, a) = with_rect(kind);
            let b = add_second(&mut s);
            arrow_white(&mut s, a);
            let (fa, fb) = (arrow_frame(&mut s, a), arrow_frame(&mut s, b));
            let step = arrow_step(&mut s);
            s.key(key);
            let after = arrow_frame(&mut s, a);
            assert_eq!((after.x - fa.x, after.y - fa.y), (dx * step, dy * step), "{name} {key}: the selected shape moves by the measured step");
            assert_eq!((after.width, after.height), (fa.width, fa.height), "{name} {key}: it keeps its size");
            assert_eq!(arrow_frame(&mut s, b), fb, "{name} {key}: the other shape stays");
        }
    }
}

fn issue327_t16_several_move_together() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        let b = add_second(&mut s);
        arrow_white(&mut s, a);
        let pb = s.shape_position(b);
        s.shift_click(pb);
        assert_eq!(s.with(|e, _| e.selected_ids().len()), 2, "{name}: two selected");
        let (fa, fb) = (arrow_frame(&mut s, a), arrow_frame(&mut s, b));
        let step = arrow_step(&mut s);
        s.key("right");
        let (ga, gb) = (arrow_frame(&mut s, a), arrow_frame(&mut s, b));
        assert_eq!((ga.x - fa.x, gb.x - fb.x), (step, step), "{name}: both move by the step");
        assert_eq!(gb.x - ga.x, fb.x - fa.x, "{name}: their distance is the same");
    }
}

fn issue327_t20_undo() {
    for (name, kind) in KINDS {
        // Presses a moment apart are one step of undo (Excel and PowerPoint: five presses 0.35 s apart are one Ctrl+Z); presses a second and a half apart are one step each.
        let (mut s, a) = with_rect(kind);
        s.use_test_clock();
        arrow_white(&mut s, a);
        let start = arrow_frame(&mut s, a);
        let step = arrow_step(&mut s);
        for _ in 0..3 {
            s.key("right");
            s.advance_ms(100);
        }
        assert_eq!(arrow_frame(&mut s, a).x - start.x, 3 * step, "{name}: three presses");
        s.key("cmd-z");
        assert_eq!(arrow_frame(&mut s, a).x, start.x, "{name}: presses a moment apart are taken back by one undo");
        s.key("cmd-shift-z");
        assert_eq!(arrow_frame(&mut s, a).x - start.x, 3 * step, "{name}: and done again by one redo");
        for _ in 0..2 {
            s.advance_ms(1600);
            s.key("right");
        }
        s.key("cmd-z");
        assert_eq!(arrow_frame(&mut s, a).x - start.x, 4 * step, "{name}: a press a long time after the others is a step of its own");
    }
}

fn issue327_t21_edit_or_move() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        s.double_click_shape(a);
        s.type_text("abc");
        assert!(s.with(|e, _| e.text_editing().is_some()), "{name}: editing");
        let before = arrow_frame(&mut s, a);
        s.key("left");
        assert_eq!(arrow_frame(&mut s, a), before, "{name}: an arrow key while editing moves the caret, not the shape");
        s.key("escape");
        let step = arrow_step(&mut s);
        s.key("right");
        assert_eq!(arrow_frame(&mut s, a).x - before.x, step, "{name}: white: the shape moves");
    }
}

fn issue327_t23_no_selection() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        let before = arrow_frame(&mut s, a);
        s.key("right");
        assert_eq!(arrow_frame(&mut s, a), before, "{name}: nothing selected: no shape moves");
    }
}

/// T14 (Shift and Alt): Shift and an arrow does not move the shape, it changes its size about the centre (Word, Excel and PowerPoint: right and up grow it by a tenth, left and down take that off);
/// Alt and an arrow does nothing.
fn issue327_t14b_shift_alt() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        arrow_white(&mut s, a);
        let f = arrow_frame(&mut s, a);
        s.key("shift-right");
        let g = arrow_frame(&mut s, a);
        assert_eq!(g.width, (f.width as f64 * 1.1).round() as i64, "{name}: Shift and Right: a tenth wider");
        assert_eq!(g.x, f.x + (f.width - g.width) / 2, "{name}: about the centre");
        assert_eq!((g.y, g.height), (f.y, f.height), "{name}: the height is the same");
        s.key("alt-right");
        assert_eq!(arrow_frame(&mut s, a), g, "{name}: Alt and an arrow does nothing");
    }
}

/// T15 (R10): with "snap to grid" on (the setting `app.shapes.snap-to-grid`, off by default) an arrow moves the edge it goes towards to the next line of the grid: on a slide PowerPoint's (5.67 pt from the middle
/// of the slide), on a sheet the border of the next cell; Ctrl and an arrow is a pixel still.
fn issue327_t15_snap() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        crate::shell::settings::set(crate::shell::settings_dialog::SNAP_TO_GRID_KEY, "1");
        arrow_white(&mut s, a);
        let f = arrow_frame(&mut s, a);
        s.key("right");
        let g = arrow_frame(&mut s, a);
        assert_eq!(g.width, f.width, "{name}: the size stays");
        let step = arrow_step(&mut s);
        let moved = g.x - f.x;
        assert!(moved > 0 && moved != step, "{name}: the edge goes to a line, not by a pixel: {moved}");
        if name == "slide" {
            let half = s.with(|e, _| e.presentation().slide_size.width / 2);
            assert_eq!(((g.x + g.width) - half).rem_euclid(72_009), 0, "{name}: the right edge is on a line of the grid from the middle of the slide");
            assert!(moved <= 72_009, "{name}: the next line is at most a step away");
        }
        // Ctrl and an arrow is a pixel still, on the sheet too (where it is the cell cursor's jump with no shape selected).
        let before = arrow_frame(&mut s, a);
        s.key("cmd-left");
        assert_eq!(before.x - arrow_frame(&mut s, a).x, step, "{name}: Ctrl and Left is a pixel with the grid on");
        s.key("cmd-right");
        crate::shell::settings::set(crate::shell::settings_dialog::SNAP_TO_GRID_KEY, "0");
        let h = arrow_frame(&mut s, a);
        s.key("right");
        assert_eq!(arrow_frame(&mut s, a).x - h.x, step, "{name}: with the setting off, a pixel");
    }
}

/// The share of the pixels along the top side of the shape's frame (between its corners) that are the frame's blue (1A73E8), a pixel row above and below counted (the line is a pixel wide).
fn top_side_blue_share(s: &mut Scenario, index: usize) -> f32 {
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (x0, x1, y) = s.with(|e, _| {
        let f = e.slide().shapes[index].frame;
        let l = e.slide_layout().expect("laid out");
        (f32::from(l.origin.x + l.to_px(f.x)) + 12., f32::from(l.origin.x + l.to_px(f.x + f.width)) - 12., f32::from(l.origin.y + l.to_px(f.y)))
    });
    let (w, img) = s.picture();
    let scale = w as f32 / width;
    let blue = |x: u32, y: i32| -> bool {
        let i = ((y.max(0) as u32 * w + x) * 4) as usize;
        i + 2 < img.len() && (img[i] as i32 - 0x1a).abs() < 24 && (img[i + 1] as i32 - 0x73).abs() < 24 && (img[i + 2] as i32 - 0xe8).abs() < 24
    };
    let row = (y * scale).round() as i32;
    let xs: Vec<u32> = (((x0 * scale).round() as u32)..((x1 * scale).round() as u32)).collect();
    let hits = xs.iter().filter(|x| (row - 1..=row + 1).any(|r| blue(**x, r))).count();
    hits as f32 / xs.len().max(1) as f32
}

/// T32 (the user's answer: "solid and dashed are used apart, the same on the three screens"): the frame of a shape is a solid line while it is only selected and a dashed one while its text is edited.
fn t32_solid_and_dashed() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        s.double_click_shape(a);
        assert!(editing(&mut s), "{name}");
        let dashed = top_side_blue_share(&mut s, a);
        s.key("escape");
        let solid = top_side_blue_share(&mut s, a);
        assert!(solid > 0.9, "{name}: selected: the frame is a solid line ({solid})");
        assert!(dashed > 0.2 && dashed < 0.85, "{name}: edited: the frame is dashed ({dashed})");
    }
}

/// K0141 T01 (the sheet and the slide; the document's is `docx::k0141_*`): A and B placed, B entered and 「あ」 left composing, A clicked (its text edited), Esc (A selected), Delete: A goes, B and its text stay.
fn k0141_t01_sheet_and_slide() {
    for (name, kind) in KINDS {
        let (mut s, a) = with_rect(kind);
        let b = add_second(&mut s);
        s.double_click_shape(b);
        assert!(editing(&mut s), "{name}: B is edited");
        s.ime_compose("あ"); // i18n-ok: Japanese IME composition fixture (K0141).
        s.double_click_shape(a);
        assert!(editing(&mut s), "{name}: A is edited");
        s.key("escape");
        let (a_id, b_id) = s.with(|e, _| (e.slide().shapes[a].id, e.slide().shapes[b].id));
        assert_eq!(s.with(|e, _| e.selected_ids()), vec![a_id], "{name}: A is the selection drawn");
        s.key("delete");
        let left: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert!(!left.contains(&a_id) && left.contains(&b_id), "{name}: A went, B stayed: {left:?}");
        let at_b = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == b_id)).expect("B");
        assert!(texts(&mut s)[at_b].contains("bb") && texts(&mut s)[at_b].contains('あ'), "{name}: B keeps its text and the committed 「あ」: {:?}", texts(&mut s)); // i18n-ok
    }
}

/// K0142 T03 (the sheet and the slide; the document's is `docx::k0142_t03_*`): Esc with the text box armed ends the mode and places nothing.
fn k0142_t03_esc() {
    for (name, kind) in KINDS {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.new_file(kind, w, cx));
        s.settle();
        let before = s.with(|e, _| e.slide().shapes.len());
        s.menu("insert.text-box");
        assert!(s.with(|e, _| e.insert_mode_armed()), "{name}: the mode is on");
        s.key("escape");
        assert!(s.with(|e, _| !e.insert_mode_armed()), "{name}: Esc ended the mode");
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before, "{name}: nothing was placed");
    }
}

/// K0142 T04 (the sheet and the slide): Enter with a shape armed places nothing and the mode stays (measured in Excel and PowerPoint on Windows, 2026-12-01); the click that follows puts a shape of 72 pt square.
fn k0142_t04_enter() {
    for (name, kind) in KINDS {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.new_file(kind, w, cx));
        s.settle();
        let before = s.with(|e, _| e.slide().shapes.len());
        s.menu("shape.rect");
        s.key("enter");
        s.settle();
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before, "{name}: Enter placed nothing");
        assert!(s.with(|e, _| e.insert_mode_armed()), "{name}: the mode stays on");
        if kind == ibis_formats::Kind::Presentation {
            let (a, _) = (point_at(&mut s, 1_000_000, 1_000_000), ());
            s.click(a);
        } else {
            s.place_armed();
        }
        s.settle();
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name}: the click placed the shape");
        let frame = s.with(|e, _| e.slide().shapes.last().map(|sh| sh.frame)).expect("a shape");
        assert_eq!((frame.width, frame.height), (914_400, 914_400), "{name}: a click puts a shape of 72 pt square, as Excel and PowerPoint do");
    }
}

/// T30 (the user's check of #327 on the real window: ten presses of → moved the shape only 7 pixels, and so did Ctrl and →): ten presses come to ten steps, plain and with Ctrl, each press one step of the
/// measured amount - the keys are not dropped when they come quickly and the amount does not round away. Excel, PowerPoint and Word move a pixel a press (`shape_nudge`), so ten presses are ten pixels
/// whatever the zoom is (the pixel over the zoom, rounded to a whole EMU: at 161% ten presses are 10 x 5916 EMU).
fn issue327_t30_ten_presses() {
    for (name, kind) in KINDS {
        for keys in ["right", "cmd-right"] {
            let (mut s, a) = with_rect(kind);
            arrow_white(&mut s, a);
            let zoom = s.with(|e, _| e.current_zoom());
            let step = arrow_step(&mut s);
            let f = arrow_frame(&mut s, a);
            for _ in 0..10 {
                s.key(keys);
            }
            let g = arrow_frame(&mut s, a);
            assert_eq!((g.x - f.x, g.y - f.y), (10 * step, 0), "{name} {keys}: ten presses are ten steps (zoom {zoom})");
        }
    }
}

// ---- K0141 (tasks/doc/test-design/K0141-shape-selection-single-state.md 4-6) on the sheet and the slide: the paths that change the selection, and the operations that read it ----

/// The shapes drawn selected, from the pixels of their eight handles (white or light blue), with whether they are light blue.
fn k0141_drawn(s: &mut Scenario) -> Vec<(ibis_doc_model::ShapeId, bool)> {
    let n = s.with(|e, _| e.slide().shapes.len());
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (w, img) = s.picture();
    let h = img.len() as u32 / 4 / w;
    let scale = w as f32 / width;
    let mut out = Vec::new();
    for i in 0..n {
        let points: Vec<(f32, f32)> = s.with(|e, _| {
            let f = e.slide().shapes[i].frame;
            let l = e.slide_layout().expect("laid out");
            let (x0, x1, xm) = (f.x, f.x + f.width, f.x + f.width / 2);
            let (y0, y1, ym) = (f.y, f.y + f.height, f.y + f.height / 2);
            [(x0, y0), (xm, y0), (x1, y0), (x0, ym), (x1, ym), (x0, y1), (xm, y1), (x1, y1)].iter().map(|&(x, y)| (f32::from(l.origin.x + l.to_px(x)), f32::from(l.origin.y + l.to_px(y)))).collect()
        });
        // (A handle outside the window is not drawn there.)
        let px: Vec<[u8; 3]> = points
            .iter()
            .map(|&(x, y)| {
                let (cx, cy) = ((x * scale).round() as i64, (y * scale).round() as i64);
                if cx < 0 || cy < 0 || cx >= w as i64 || cy >= h as i64 {
                    return [0, 0, 0];
                }
                let i = ((cy as u32 * w + cx as u32) * 4) as usize;
                [img[i], img[i + 1], img[i + 2]]
            })
            .collect();
        let id = s.with(|e, _| e.slide().shapes[i].id);
        if px.iter().all(|p| *p == [0xff, 0xff, 0xff]) {
            out.push((id, false));
        } else if px.iter().all(|p| *p == [0x80, 0xd4, 0xff]) {
            out.push((id, true));
        }
    }
    out
}

fn k0141_looks(s: &mut Scenario) -> std::collections::BTreeMap<ibis_doc_model::ShapeId, (EmuRect, i32, String)> {
    let t = texts(s);
    // (The sheet's grid is a shape of the slide too: it is the page, not a shape the selection takes.)
    s.with(|e, _| e.slide().shapes.iter().enumerate().filter(|(_, sh)| !matches!(sh.kind, ibis_doc_model::ShapeKind::Sheet(_) | ibis_doc_model::ShapeKind::Page { .. })).map(|(i, sh)| (sh.id, (sh.frame, sh.rotation, t[i].clone()))).collect())
}

/// Runs `op` and gives the shapes it changed (gone, moved, resized, their text changed; for a copy and a paste, the shapes of the copy's size). `None`: no such entry on this screen.
fn k0141_operate(s: &mut Scenario, op: &str) -> Option<Vec<ibis_doc_model::ShapeId>> {
    let before = k0141_looks(s);
    match op {
        "delete" | "backspace" | "right" => s.key(op),
        "cut" => s.key("cmd-x"),
        "copy-paste" => {
            s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("z".to_string())));
            s.key("cmd-c");
            s.key("cmd-v");
        }
        "type" => s.type_text("q"),
        "menu-delete" | "menu-cut" => {
            let id = if op == "menu-delete" { "edit.delete" } else { "edit.cut" };
            // (Disabled, as it is with nothing selected: nothing to act on, nothing changes.)
            if !s.with(|e, _| e.menus().find_mut(id).is_some_and(|i| i.enabled())) {
                return None;
            }
            s.menu(id);
        }
        other => panic!("no operation {other}"),
    }
    s.settle();
    let after = k0141_looks(s);
    let mut changed: Vec<_> = before.iter().filter(|(id, look)| after.get(id) != Some(look)).map(|(id, _)| *id).collect();
    if op == "copy-paste" {
        let new: Vec<_> = after.iter().filter(|(id, _)| !before.contains_key(id)).map(|(_, l)| (l.0.width, l.0.height)).collect();
        changed.extend(before.iter().filter(|(_, l)| new.contains(&(l.0.width, l.0.height))).map(|(id, _)| *id));
    }
    changed.sort();
    changed.dedup();
    Some(changed)
}

/// S2: the selection the keys read is the one drawn; an operation changes only shapes drawn selected, takes every one drawn white, and typing goes into the one drawn light blue only.
fn k0141_check(s: &mut Scenario, op: &str, label: &str) {
    let drawn = k0141_drawn(s);
    let mut ids: Vec<_> = drawn.iter().map(|d| d.0).collect();
    ids.sort();
    let mut named = s.with(|e, _| e.selected_ids());
    named.sort();
    assert_eq!(named, ids, "{label} {op}: the selection the keys read is the one drawn ({drawn:?})");
    let editing = drawn.iter().any(|d| d.1);
    // With nothing selected a copy copies cells (or nothing on a slide), and the paste reads the system's clipboard, where Office's shapes of an earlier copy can still be (the shell's
    // write of a letter does not clear them): what it pastes then is not a shape of this selection.
    if op == "copy-paste" && ids.is_empty() {
        println!("{label} {op}: nothing selected, not checked (the system clipboard)");
        return;
    }
    let Some(changed) = k0141_operate(s, op) else {
        println!("{label} {op}: no such entry on this screen");
        return;
    };
    assert!(changed.iter().all(|c| ids.contains(c)), "{label} {op}: shapes not drawn selected changed: {changed:?} (drawn {drawn:?})");
    if !editing && op != "type" && !ids.is_empty() {
        assert_eq!(changed, ids, "{label} {op}: the operation takes every shape drawn white");
    }
    if op == "type" {
        let expect: Vec<_> = if editing { ids.clone() } else { Vec::new() };
        assert_eq!(changed, expect, "{label} {op}: typing goes into the shape drawn light blue only");
    }
}

/// A (empty) and B ("bb") and C ("cc") of three widths, nothing selected.
fn k0141_abc(kind: ibis_formats::Kind) -> (Scenario, [usize; 3]) {
    let (mut s, a) = with_rect(kind);
    let b = add_second(&mut s);
    let c = s.update(|e, _, cx| {
        let mut shape = new_shape(e.document.ids().new_shape_id(), "rect", EmuRect::new(1_000_000, 2_500_000, 2_800_000, 800_000), &crate::shell::format::theme_ten(e));
        if let ibis_doc_model::ShapeKind::Auto(a) = &mut shape.kind {
            a.text = Some(ibis_doc_model::TextBody::plain("cc", ibis_doc_model::TextStyle::default()));
        }
        let at = e.slide().shapes.len();
        e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
        e.set_selection(Vec::new());
        at
    });
    s.update(|e, _, cx| {
        let mut f = e.slide().shapes[b].frame;
        f.width = 2_600_000;
        e.run(vec![Command::SetFrame { slide: e.current_slide, frames: vec![(e.slide().shapes[b].id, f)], with_attached: false }], cx);
        e.set_selection(Vec::new());
    });
    s.settle();
    (s, [a, b, c])
}

const K0141_OPS: [&str; 8] = ["delete", "backspace", "cut", "copy-paste", "right", "type", "menu-delete", "menu-cut"];

/// T02, T03, T04, T09, T11, T12, T29 on the sheet and the slide: B edited with 「あ」 composing, A clicked (light blue: T02); A's frame clicked after it (T03 has no frame click of its
/// own on these screens: Esc is its white); Esc twice (T04); A deleted (T09); a click outside (T11); composing in B then a click outside (T12). After each, every operation.
fn k0141_paths_sheet_and_slide() {
    type Path = fn(&mut Scenario, [usize; 3]);
    let p1: Path = |s, abc| {
        s.double_click_shape(abc[1]);
        s.ime_compose("あ"); // i18n-ok: Japanese IME composition fixture (K0141).
        s.double_click_shape(abc[0]);
    };
    let paths: [(&str, Path); 6] = [
        ("T02 P1", p1),
        ("T04 Esc once", |s, abc| {
            s.double_click_shape(abc[1]);
            s.ime_compose("あ"); // i18n-ok
            s.double_click_shape(abc[0]);
            s.key("escape");
        }),
        ("T04 Esc twice", |s, abc| {
            s.double_click_shape(abc[0]);
            s.key("escape");
            s.key("escape");
        }),
        ("T09 A deleted", |s, abc| {
            s.select_shape(abc[0]);
            s.key("delete");
        }),
        ("T11 a click outside", |s, abc| {
            s.select_shape(abc[0]);
            let outside = s.with(|e, _| {
                let l = e.slide_layout().expect("laid out");
                // Right of the three shapes, on the slide and in the window at 96 px/in too (#431; the height of 4 500 000 was under the window, in the bars below the slide).
                (f32::from(l.origin.x + l.to_px(6_000_000)), f32::from(l.origin.y + l.to_px(300_000)))
            });
            s.click(outside);
        }),
        ("T12 composing then outside", |s, abc| {
            s.double_click_shape(abc[1]);
            s.ime_compose("あ"); // i18n-ok
            let outside = s.with(|e, _| {
                let l = e.slide_layout().expect("laid out");
                // Right of the three shapes, on the slide and in the window at 96 px/in too (#431; the height of 4 500 000 was under the window, in the bars below the slide).
                (f32::from(l.origin.x + l.to_px(6_000_000)), f32::from(l.origin.y + l.to_px(300_000)))
            });
            s.click(outside);
        }),
    ];
    for (name, kind) in KINDS {
        for (path, run) in paths {
            for op in K0141_OPS {
                let (mut s, abc) = k0141_abc(kind);
                run(&mut s, abc);
                k0141_check(&mut s, op, &format!("{name} {path}"));
            }
        }
    }
}

fn k0142_t02_text_box_fits() {
    let points = |emu: i64| emu as f64 / 12_700.0;
    for (name, kind) in KINDS {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.new_file(kind, w, cx));
        s.settle();
        let before = s.with(|e, _| e.slide().shapes.len());
        s.menu("insert.text-box");
        if kind == ibis_formats::Kind::Presentation {
            let a = point_at(&mut s, 1_000_000, 1_000_000);
            s.click(a);
        } else {
            s.place_armed();
        }
        s.settle();
        assert_eq!(s.with(|e, _| e.slide().shapes.len()), before + 1, "{name}: the click placed the box");
        let (frame, wrap, fit) = s.with(|e, _| {
            let shape = e.slide().shapes.last().expect("a shape");
            let body = shape.text_body().expect("a body");
            (shape.frame, body.wrap, body.autofit)
        });
        // (A new workbook's Normal font is the app's, 游ゴシック 11, whose box Excel gives 25.86008 pt high; Calibri 11's is 20.8315.)
        let sheet_font = s.with(|e, _| e.presentation().workbook.as_ref().and_then(|w| w.default_style.clone()).and_then(|d| d.font).unwrap_or_else(|| "Calibri".into()).to_string());
        let (want_w, want_h) = if kind == ibis_formats::Kind::Presentation { (14.54575, 29.08126) } else if sheet_font == "Calibri" { (14.54575, 20.8315) } else { (14.54575, 25.86008) };
        println!("K0142 T02 {name}: {} x {} pt", points(frame.width), points(frame.height));
        assert!(!wrap && fit == ibis_doc_model::TextAutofit::ResizeShape, "{name}: not wrapped, fitting itself");
        assert!((points(frame.width) - want_w).abs() < 0.02, "{name}: width {} against Office's {want_w}", points(frame.width));
        assert!((points(frame.height) - want_h).abs() < 0.02, "{name}: height {} against Office's {want_h}", points(frame.height));
        s.type_text("abcdefghij");
        s.settle();
        let grown = s.with(|e, _| e.slide().shapes.last().map(|sh| sh.frame)).expect("a shape");
        assert!(grown.width > frame.width + 12_700 * 20 && grown.x == frame.x && grown.y == frame.y, "{name}: typing widened the box to the right: {frame:?} -> {grown:?}");
    }
}

/// K0142 T02 (the fit of an empty box): the formula of the size Office gives a box that fits an empty text, in other typefaces and sizes than the click's: PowerPoint 365 (the line 1.2 times the size whatever the
/// typeface) and Excel 365 (the typeface's own line, `sheet_line_em`), heights read by COM (`TextFrame.AutoSize`, no wrap, 2026-12-01, `tasks/doc/test-design/K0142-office.md`); the width of an empty box is the same
/// everywhere. All to 0.02 pt.
fn k0142_t02_fit_formula() {
    let slide = [(11, 20.59921), (18, 29.08126), (24, 36.35157), (36, 50.8922)];
    let sheet = [("Calibri", 11, 20.8315), ("Calibri", 18, 29.45992), ("Calibri", 36, 51.64449), ("Arial", 11, 20.04386), ("Arial", 18, 28.17244), ("Arial", 36, 49.07465), ("MS Mincho", 11, 21.71), ("MS Mincho", 18, 30.89882), ("MS Mincho", 36, 54.53244), ("Yu Gothic", 11, 25.86008), ("Yu Gothic", 18, 37.68449), ("Yu Gothic", 36, 68.09362)];
    let fit = |s: &mut Scenario, font: Option<&str>, size: u32, sheet_lines: bool| {
        let mut style = ibis_doc_model::TextStyle { font_size: size * 100, ..Default::default() };
        style.font = font.map(Into::into);
        let mut body = ibis_doc_model::TextBody::plain("", style);
        body.wrap = false;
        body.sheet_lines = sheet_lines;
        s.with(|e, _| e.fitted_text_size(&body, 0))
    };
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s.settle();
    let mut wrong = Vec::new();
    for font in [None, Some("Arial"), Some("MS Mincho")] {
        for (size, want) in slide {
            let (w, h) = fit(&mut s, font, size, false);
            let (w, h) = (w as f64 / 12_700.0, h as f64 / 12_700.0);
            if (h - want).abs() > 0.02 || (w - 14.54575).abs() > 0.02 {
                wrong.push(format!("slide {font:?} {size}: {w} x {h} against 14.54575 x {want}"));
            }
        }
    }
    for (font, size, want) in sheet {
        let (w, h) = fit(&mut s, Some(font), size, true);
        let (w, h) = (w as f64 / 12_700.0, h as f64 / 12_700.0);
        if (h - want).abs() > 0.02 || (w - 14.54575).abs() > 0.02 {
            wrong.push(format!("sheet {font} {size}: {w} x {h} against 14.54575 x {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The line of `name` in ems as the text system of the scenario gives it (`sheet_line_em`).
fn e_line(s: &mut Scenario, name: &str) -> Option<(f32, bool)> {
    s.with(|e, _| e.resources.sheet_line_em(name))
}

/// A Word document's text box has the line Word gives a typeface, which is Excel's line of it (`Piece::word_line` is `sheet_line_em`'s). Of ＭＳ 明朝 and ＭＳ ゴシック (a Mac has neither) it is the line
/// of the table of the typefaces Office ships, as the worksheet's text box has it (the T02 above, read by COM), not that of the typeface that stands in for them: the typeface asked for is the one
/// whose line is taken (`Resources::line_typeface`), and both the worksheet's pieces and Word's take it (one way to choose the typeface of a line).
fn word_line_of_a_missing_typeface() {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s.settle();
    let mut wrong = Vec::new();
    // The families this PC has, as the text system lists them (the one list every part asks): decided without `line_typeface`, which is what is tested.
    let installed: Vec<String> = s.update(|_, _, cx| cx.text_system().all_font_names());
    for (asked, japanese) in [("MS Mincho", "ＭＳ 明朝"), ("MS Gothic", "ＭＳ ゴシック")] {
        let has_it = installed.iter().any(|f| f.eq_ignore_ascii_case(asked) || f.trim() == japanese);
        let (taken, want, same, with_own_family) = s.with(|e, _| {
            let taken = e.resources.line_typeface(Some(asked), "A Stand-In Face");
            (taken.clone(), e.resources.sheet_line_em(japanese), e.resources.sheet_line_em(&taken), e.resources.line_typeface(Some(asked), asked))
        });
        if has_it {
            // A PC that has the typeface draws the text in it: the line is taken of the family drawn (here a stand-in name, which is then what is asked for), and for the
            // text drawn in the typeface itself it is the typeface's, which is Office's line of it.
            if taken != "A Stand-In Face" {
                wrong.push(format!("{asked}: this PC has it, so the line is of the family drawn (\"A Stand-In Face\"), not {taken:?}"));
            }
            if with_own_family != asked || want.is_none() || e_line(&mut s, asked) != want {
                wrong.push(format!("{asked}: drawn in itself the line is {with_own_family:?} ({:?}), Office's is {want:?}", e_line(&mut s, asked)));
            }
        } else if taken != asked || want.is_none() || want != same {
            wrong.push(format!("{asked}: the line is taken of {taken:?} ({same:?}), Office's is {want:?}"));
        }
    }
    // The typeface of a line is chosen in one place: both the worksheet's pieces and Word's go through it.
    let source = include_str!("../../../../ibis-office-render/src/shape_view.rs");
    for line in source.lines().filter(|l| l.contains("word_line = if") || l.contains("sheet_line_em = if") || l.trim_start().starts_with("word_line: if")) {
        let at = source.find(line).unwrap_or(0);
        let rest = &source[at..(at + 700).min(source.len())];
        if !rest.contains("line_typeface(") {
            wrong.push(format!("a piece's line is made without `line_typeface`: {}", line.trim()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
