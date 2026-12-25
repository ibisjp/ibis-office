// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #327 (design: `tasks/doc/test-design/issue-327.md`): a shape selected with the mouse is deleted, cut and pasted like any other.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::flow_layout::Item;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{FlowPos, FlowRunKind, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue327_t1_t11_delete_removes_the_selected_shape", t1_delete_removes_the_selected_shape as fn()),
        ("docx::issue327_t3_delete_removes_the_one_selected_not_another", t3_delete_removes_the_one_selected_not_another),
        ("docx::issue327_t14_an_arrow_key_moves_the_selected_shape_by_the_measured_amount", t14_arrow_moves_the_shape as fn()),
        ("docx::issue327_t16_several_shapes_one_selected_only_that_one_moves", t16_only_the_selected_one_moves),
        ("docx::issue327_t20_single_presses_undo_one_by_one", t20_arrow_undo),
        ("docx::issue327_t21_arrow_keys_edit_text_or_move_the_shape_never_both", t21_arrow_edit_or_move),
        ("docx::issue327_t23_arrows_without_a_selected_shape_move_the_caret", t23_arrow_without_selection),
        ("docx::issue327_t14b_ctrl_and_shift_with_an_arrow", t14b_ctrl_shift),
        ("docx::k0132_t32_the_frame_is_solid_when_selected_and_dashed_when_the_text_is_edited", k0132_t32_solid_and_dashed),
        ("docx::issue327_t2_cut_removes_the_selected_shape", t2_cut_removes_the_selected_shape),
        ("docx::issue327_t12_a_click_inside_an_empty_shape_selects_it_and_the_keys_act_on_the_shape", t12_click_inside_empty_shape as fn()),
        ("docx::k0132_typing_goes_in_only_while_the_text_is_edited", k0132_typing_goes_in_only_while_the_text_is_edited),
        ("docx::k0132_t1_t2_the_eight_handles_are_light_blue_when_editing_and_white_when_selected", k0132_handle_pixels),
        ("docx::k0132_t6_t12b_the_states_of_a_shape", k0132_states),
        ("docx::k0132_t27_the_rotation_handle_turns_the_shape", k0132_rotation_handle),
        ("docx::k0132_t11_t12_a_drag_leaves_the_shape_selected_and_several_shapes_take_no_typing", k0132_drag_and_several),
        ("docx::k0132_t26_t29_a_shape_without_a_body_takes_letters_and_input_method_text", k0132_no_body_and_ime),
        ("docx::k0132_t26_a_shape_with_no_text_body_at_all_is_edited_by_a_double_click", k0132_no_body_at_all),
        ("docx::k0132_t28_a_line_is_selected_and_not_edited", k0132_line),
        ("docx::k0132_t22b_the_shapes_word_made_are_edited_by_a_double_click", k0132_office_shapes),
        ("docx::k0132_t31_pictures_of_the_two_states", k0132_pictures),
        ("docx::issue327_t13_arrow_keys_move_the_selected_shape", t13_arrow_keys_move_the_selected_shape),
        ("docx::k0141_delete_takes_the_shape_that_is_selected_to_the_eye", k0141_delete_takes_the_visible_selection),
        ("docx::k0142_t18_the_rotation_handle_turns_a_shape_while_its_text_is_edited", k0142_rotation_handle_while_edited),
        ("docx::k0142_t01_a_text_box_is_a_cross_a_drag_and_a_release", k0142_text_box_is_dragged),
        ("docx::k0142_t02_a_plain_click_places_a_text_box_at_its_usual_size", k0142_text_box_click),
        ("docx::k0142_t02_a_click_puts_the_text_box_of_word_that_fits_its_text", k0142_text_box_click_size),
        ("docx::k0141_t06_shift_click_selects_two_and_the_keys_take_both", k0141_multi_selection),
        ("docx::k0142_t03_esc_ends_the_mode_and_places_nothing", k0142_esc_ends_the_mode),
        ("docx::k0142_front_and_back_act_on_the_selected_shape", k0142_front_and_back),
        ("docx::k0142_t04_enter_places_nothing_and_a_click_puts_72pt", k0142_enter_places),
        ("docx::k0141_t01b_the_same_default_place_and_entered_by_the_insertion", k0141_same_place_entered_by_insertion),
        ("docx::k0141_t23_text_put_before_the_selected_shape_keeps_view_and_target_equal", k0141_t23_text_before),
        ("docx::k0141_t24_deleting_an_earlier_shape_keeps_view_and_target_equal", k0141_t24_earlier_shape_deleted),
        ("docx::k0141_t25_splitting_the_paragraph_keeps_view_and_target_equal", k0141_t25_split),
        ("docx::k0141_t26_undo_and_redo_of_another_shape_keep_view_and_target_equal", k0141_t26_undo_redo),
        ("docx::k0141_t27_paragraph_ids_are_unique_across_containers", k0141_t27_unique_paragraph_ids),
        ("docx::k0141_t02_every_operation_acts_on_the_drawn_selection_after_click", k0141_t02),
        ("docx::k0141_t03_every_operation_after_edge_click", k0141_t03),
        ("docx::k0141_t04_escape_stages_keep_view_and_target_equal", k0141_t04),
        ("docx::k0141_t05_tab_keeps_view_and_target_equal", k0141_t05),
        ("docx::k0141_t07_a_drag_over_shapes_keeps_view_and_target_equal", k0141_t07),
        ("docx::k0141_t08_undo_redo_keep_view_and_target_equal", k0141_t08),
        ("docx::k0141_t09_add_and_delete_update_the_one_selection", k0141_t09),
        ("docx::k0141_t10_entering_another_shape_moves_selection", k0141_t10),
        ("docx::k0141_t11_clicking_the_body_clears_the_selection", k0141_t11),
        ("docx::k0141_t12_ime_commit_then_selection_moves", k0141_t12),
        ("docx::k0141_t13_touch_keeps_view_and_target_equal", k0141_t13),
        ("docx::k0141_t14_saving_and_reading_again_clear_the_selection", k0141_t14),
        ("docx::k0141_t15_escape_from_a_text_range_selects_the_shape", k0141_t15),
        ("docx::k0141_t16_overlapping_shapes", k0141_t16),
        ("docx::k0141_t17_rotated_shapes", k0141_t17),
        ("docx::k0141_t21_user_steps_for_more_kinds", k0141_t21),
        ("docx::k0141_t28_every_shape_of_a_word_document_deletes_only_itself", k0141_t28),
        ("docx::k0141_t29_every_delete_entry_takes_the_drawn_selection", k0141_t29),
        ("docx::k0141_t30_read_only_never_deletes_a_selected_shape", k0141_t30),
        ("docx::issue327_t4_a_pasted_shape_is_selectable_movable_and_deletable", t4_a_pasted_shape_is_selectable_movable_and_deletable),
        ("docx::k0132_t33_a_shape_cut_or_copied_and_pasted_in_its_document_keeps_its_colours_and_letters", t33_paste_keeps_the_look),
        ("docx::k0132_t33b_a_shape_pasted_in_another_file_keeps_the_theme_font_reference", t33b_other_file_theme_font),
        ("docx::k0132_t33c_a_shape_pasted_in_another_file_takes_its_theme_colours", t33c_other_file_theme_colours),
        ("docx::k0140_d8_a_shape_with_no_text_body_shows_what_is_composed_and_gives_the_candidates_its_line", d8_no_body_composing),
        ("docx::k0408_v08_a_shape_or_a_picture_deleted_while_recording_is_recorded", k0408_no_group),
    ]
}

const SAMPLE: &str = "test/editing/genko-sample.docx";

/// The shapes of the body with their places in the text, in the order of the text.
pub(crate) fn shape_ats(s: &mut Scenario) -> Vec<(u64, FlowPos)> {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut out = Vec::new();
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                let mut offset = 0;
                for r in &p.runs {
                    if let FlowRunKind::Shape(sh) = &r.kind {
                        out.push((sh.id.0, FlowPos::new(p.id, offset)));
                    }
                    offset += r.len();
                }
            }
        }
        out
    })
}

fn ids(s: &mut Scenario) -> Vec<u64> {
    shape_ats(s).into_iter().map(|(i, _)| i).collect()
}

/// The floating offset of shape `shape` (EMU).
fn shape_offsets(s: &mut Scenario, shape: u64) -> (i64, i64) {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut found = (0, 0);
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Shape(sh) = &r.kind
                        && sh.id.0 == shape
                    {
                        found = sh.floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
                    }
                }
            }
        }
        found
    })
}

/// A shape of the menu put at the click, as the user does (the menu arms it, a click puts it at its usual size); a shape after the first is moved 150 pt to the right of the one before it, as a
/// hand would put it, so that each can be picked by its frame.
fn add_shape(s: &mut Scenario, menu: &str) {
    let (id, _) = s.paragraph(0);
    s.menu(menu);
    s.click_text(FlowPos::new(id, 3));
    let all = shape_ats(s);
    let (this, at) = *all.iter().max_by_key(|(sid, _)| *sid).expect("the shape");
    let n = all.len() as i64 - 1;
    let before = shape_offsets(s, this);
    s.update(|e, _, cx| {
        e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeGeometry { at, size: None, offset: Some((before.0 + n * 150 * 12_700, before.1)) }], cx);
    });
}

/// The point on the left edge of the shape with id `shape` (a click on the frame selects it; on the body a click edits the shape's text), in the window.
fn edge_of(s: &mut Scenario, shape: u64) -> (f32, f32) {
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, h, .. } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x, *y + *h / 2.0));
                }
            }
        }
        None
    });
    let (page, x, y) = found.unwrap_or_else(|| panic!("shape {shape} is not drawn"));
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    // 1 px inside the frame's line: on the line itself a shape that was resized by a hair is missed by the hit test of its body (a frame is a pixel wide, the border takes the press as the frame's).
    (f32::from(origin.x) + x * k + 1.0, f32::from(origin.y) + y * k)
}

/// The centre of the shape with id `shape`, in the window (a click there is a click on the shape's body, as a hand makes it).
fn centre_of(s: &mut Scenario, shape: u64) -> (f32, f32) {
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, h } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x + *w / 2.0, *y + *h / 2.0));
                }
            }
        }
        None
    });
    let (page, x, y) = found.unwrap_or_else(|| panic!("shape {shape} is not drawn"));
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
}

/// A point of the shape `shape` that no shape drawn over it reaches, not even with its edge: its centre where that is bare, else a quarter of the way in.
/// (The centre of the green square of group-nested-probe.docx is the corner of the red one over it: which of the two a click there takes is the rounding's.)
fn bare_point_of(s: &mut Scenario, shape: u64) -> (f32, f32) {
    let (page, x, y) = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            let shapes: Vec<_> = page.items.iter().filter_map(|it| if let Item::Shape { shape: sh, x, y, w, h } = it { Some((sh.id.0, *x, *y, *w, *h)) } else { None }).collect();
            let Some(at) = shapes.iter().position(|sh| sh.0 == shape) else { continue };
            let (_, x, y, w, h) = shapes[at];
            let bare = |px: f32, py: f32| !shapes[at + 1..].iter().any(|(_, ox, oy, ow, oh)| (ox - 1.0..=ox + ow + 1.0).contains(&px) && (oy - 1.0..=oy + oh + 1.0).contains(&py));
            let (px, py) = [0.5, 0.25].into_iter().map(|f| (x + w * f, y + h * f)).find(|&(px, py)| bare(px, py)).unwrap_or((x + w / 2.0, y + h / 2.0));
            return (pi, px, py);
        }
        panic!("shape {shape} is not drawn")
    });
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
}

/// Select shape `shape` as a user does: a click in the text (nothing selected), then a click on the shape's frame.
fn select(s: &mut Scenario, shape: u64) {
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
    assert!(!s.with(|e, _| e.shape_is_selected()), "nothing selected");
    let at = edge_of(s, shape);
    s.click(at);
    assert!(s.with(|e, _| e.shape_is_selected() && e.doc_state().is_some_and(|d| d.box_edit.is_none())), "shape {shape} is selected by a click on its frame");
}

fn text_of_first(s: &mut Scenario) -> String {
    s.paragraph(0).1
}

/// T1 (R1) and T11: a shape selected by a click is deleted by Backspace (⌫ on a Mac) and by Delete, for the shapes of the menu; the text stays as it was (Backspace took the letter before the
/// shape's place and left the shape).
fn t1_delete_removes_the_selected_shape() {
    for menu in ["shape.rect", "shape.ellipse", "shape.rightArrow"] {
        for key in ["backspace", "delete"] {
            let mut s = Scenario::open(SAMPLE);
            s.size(1200.0, 900.0);
            let text = text_of_first(&mut s);
            add_shape(&mut s, menu);
            let shape = ids(&mut s)[0];
            select(&mut s, shape);
            s.key(key);
            assert!(ids(&mut s).is_empty(), "{menu} {key}: the shape is gone");
            assert_eq!(text_of_first(&mut s), text, "{menu} {key}: the text is as it was");
            // One step of undo brings it back.
            s.menu("edit.undo");
            assert_eq!(ids(&mut s), vec![shape], "{menu} {key}: undone");
            s.menu("edit.redo");
            assert!(ids(&mut s).is_empty(), "{menu} {key}: redone");
        }
    }
}

/// T3 (R3): three shapes, each picked in turn: the picked one goes and the others stay in their order.
fn t3_delete_removes_the_one_selected_not_another() {
    for key in ["backspace", "delete"] {
        for pick in 0..3usize {
            let mut s = Scenario::open(SAMPLE);
            s.size(1200.0, 900.0);
            for _ in 0..3 {
                add_shape(&mut s, "shape.rect");
            }
            let all = ids(&mut s);
            assert_eq!(all.len(), 3);
            let mut distinct = all.clone();
            distinct.sort();
            distinct.dedup();
            assert_eq!(distinct.len(), 3, "each shape has an id of its own: {all:?}");
            let target = all[pick];
            select(&mut s, target);
            s.key(key);
            let rest = ids(&mut s);
            let want: Vec<u64> = all.iter().copied().filter(|i| *i != target).collect();
            assert_eq!(rest, want, "{key}: shape {pick} ({target}) is the one that went, the others stay in their order");
        }
    }
}

/// T2 (R2): Cut (the shortcut and the menu) takes the selected shape away, and Paste brings one back.
fn t2_cut_removes_the_selected_shape() {
    for how in ["key", "menu"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, "shape.rect");
        let shape = ids(&mut s)[0];
        select(&mut s, shape);
        if how == "key" {
            s.key("cmd-x");
        } else {
            s.menu("edit.cut");
        }
        assert!(ids(&mut s).is_empty(), "{how}: cut took the shape away");
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 3));
        s.menu("edit.paste");
        assert_eq!(ids(&mut s).len(), 1, "{how}: pasted back");
    }
}

/// T4, T5, T6, T7 (R4, R5): a pasted shape is a shape of its own (an id the document does not have, floating, in front), is the selection after the paste, can be picked again by its frame after
/// the selection is cleared, moved and deleted; its look is the copied one's; pasting again adds one each time.
fn t4_a_pasted_shape_is_selectable_movable_and_deletable() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let original = ids(&mut s)[0];
    select(&mut s, original);
    s.key("cmd-c");
    let (id, _) = s.paragraph(0);
    for round in 1..=3usize {
        s.click_text(FlowPos::new(id, 3));
        s.key("cmd-v");
        let all = ids(&mut s);
        assert_eq!(all.len(), 1 + round, "round {round}: a shape more");
        let mut distinct = all.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), all.len(), "round {round}: every shape has an id of its own: {all:?}");
        assert!(s.with(|e, _| e.shape_is_selected()), "round {round}: the pasted shape is the selection");
    }
    // Look: the same kind, size, fill and line as the original.
    let looks = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut out = Vec::new();
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Shape(sh) = &r.kind {
                        let ShapeKind::Auto(a) = &sh.kind else { panic!("an auto shape") };
                        out.push((a.geometry.preset_name().map(str::to_string), sh.frame.width, sh.frame.height, format!("{:?}", a.fill), a.stroke.as_ref().map(|st| format!("{:?} {}", st.color, st.width)), sh.floating.is_some()));
                    }
                }
            }
        }
        out
    });
    assert!(looks.iter().all(|l| *l == looks[0]), "the pasted shapes look as the copied one: {looks:?}");
    assert!(looks.iter().all(|l| l.5), "every shape floats");
    // The last pasted is the topmost: picked by its frame it is the one selected, moved by a drag, and deleted.
    let all = ids(&mut s);
    let newest = *all.iter().max().unwrap();
    let before = shape_offsets(&mut s, newest);
    select(&mut s, newest);
    let selected_now = s.with(|e, _| e.selected_text_box_frame().map(|(_, _, at, _)| at)).expect("a selected shape");
    assert_eq!(shape_ats(&mut s).iter().find(|(i, _)| *i == newest).map(|(_, at)| *at), Some(selected_now), "the click on the frame picked the newest shape, the one in front");
    let (ex, ey) = edge_of(&mut s, newest);
    s.drag_through(&[(ex, ey), (ex + 20.0, ey + 10.0), (ex + 60.0, ey + 30.0)]);
    let after = shape_offsets(&mut s, newest);
    assert!(after.0 > before.0, "the pasted shape moved to the right with the drag: {before:?} -> {after:?}");
    select(&mut s, newest);
    s.key("backspace");
    let rest = ids(&mut s);
    assert_eq!(rest.len(), all.len() - 1);
    assert!(!rest.contains(&newest), "the pasted shape was deleted, not another: {rest:?}");
    // Saved and read again: the shapes are there.
    let saved = s.save_as("issue327-pasted.docx");
    drop(s);
    let mut again = Scenario::open(saved.to_str().expect("a path"));
    assert_eq!(ids(&mut again).len(), rest.len());
}

/// The Mac's report of #327, as K0132 settles it (the same on the three screens): a click on the body of a shape that holds no text edits its text (the handles light blue); Esc leaves the
/// shape selected (white), and the keys then act on the shape, through the window's key events as the OS sends them: Backspace and Delete delete it and Cut takes it.
fn t12_click_inside_empty_shape() {
    for key in ["backspace", "delete", "cmd-x"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, "shape.rect");
        let shape = ids(&mut s)[0];
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 1));
        let at = centre_of(&mut s, shape);
        s.click(at);
        assert!(s.with(|e, _| e.shape_is_selected() && e.doc_state().is_some_and(|d| d.box_edit.is_none())), "{key}: one click on an empty shape's body selects it and does not edit it (#366)");
        s.key(key);
        assert!(ids(&mut s).is_empty(), "{key}: the shape is gone");
    }
}

/// K0132 (T4, T5): one click on the body of an empty shape edits it and the letters typed go into the shape; selected only (after Esc) the shape takes no typing and the text of the page
/// does not change either.
fn k0132_typing_goes_in_only_while_the_text_is_edited() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    let (id, body) = s.paragraph(0);
    let shape_text = |s: &mut Scenario| s.with(|e, _| e.shape_text_body_at(at).map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("
")).unwrap_or_default());
    s.click_text(FlowPos::new(id, 1));
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits the shape's text (#366)");
    s.type_text("ab");
    assert_eq!(shape_text(&mut s), "ab", "the letters went into the shape");
    assert_eq!(s.paragraph(0).1, body, "and not into the page's text");
    s.key("escape");
    s.type_text("zz");
    assert_eq!(shape_text(&mut s), "ab", "a selected shape takes no typing");
    assert_eq!(s.paragraph(0).1, body, "and the page's text is as it was");
    // Cut and paste: the pasted shape is edited by one click and takes the letters.
    s.key("cmd-x");
    assert!(ids(&mut s).is_empty(), "cut");
    s.click_text(FlowPos::new(id, 3));
    s.key("cmd-v");
    let pasted = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    s.click_text(FlowPos::new(id, 1));
    let c = centre_of(&mut s, pasted);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "one click edits the pasted shape");
    s.type_text("c");
    let pasted_text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("
")).unwrap_or_default());
    assert!(pasted_text.contains('c'), "the letter went into the pasted shape: {pasted_text:?}");
}

/// For each of the eight handles of shape `shape` (4 corners, 4 middles of the sides), the numbers of pixels of the handle's fill colour and of the frame's blue in the 11 x 11 pixels around
/// its place, as drawn in the window (the frame's own line and the page's white are there too, so the handle is found by its 4 x 4 pixels of fill and its ring of blue).
fn handle_counts(s: &mut Scenario, shape: u64, fill: [u8; 3]) -> Vec<(usize, usize)> {
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, h } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x, *y, *w, *h));
                }
            }
        }
        None
    });
    let (page, x, y, w, h) = found.expect("the shape is drawn");
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    let at = |fx: f32, fy: f32| (f32::from(origin.x) + (x + w * fx) * k, f32::from(origin.y) + (y + h * fy) * k);
    let points = [at(0., 0.), at(0.5, 0.), at(1., 0.), at(0., 0.5), at(1., 0.5), at(0., 1.), at(0.5, 1.), at(1., 1.)];
    let (iw, img) = s.picture();
    let scale = iw as f32 / width;
    points.iter().map(|&(px, py)| {
        let (cx, cy) = ((px * scale).round() as i64, (py * scale).round() as i64);
        let (mut fills, mut blues) = (0, 0);
        for dy in -5..=5 {
            for dx in -5..=5 {
                let i = (((cy + dy) as u32 * iw + (cx + dx) as u32) * 4) as usize;
                let p = [img[i], img[i + 1], img[i + 2]];
                fills += (p == fill) as usize;
                blues += (p == [0x1a, 0x73, 0xe8]) as usize;
            }
        }
        (fills, blues)
    }).collect()
}

/// K0132 T1, T2: the document's handles are light blue (80D4FF) while the shape's text is edited and white while it is only selected (no light blue, a ring of the frame's blue round white), in the
/// light and the dark appearance.
fn k0132_handle_pixels() {
    for dark in [false, true] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        let a = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
        s.with_app(|app| crate::shell::palette::follow(a, None, app));
        add_shape(&mut s, "shape.rect");
        let shape = ids(&mut s)[0];
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 1));
        let c = centre_of(&mut s, shape);
        s.double_click(c);
        let edited = handle_counts(&mut s, shape, [0x80, 0xd4, 0xff]);
        assert!(edited.iter().all(|(fills, blues)| *fills >= 12 && *blues >= 8), "dark={dark}: editing: {edited:?}");
        s.key("escape");
        let selected = handle_counts(&mut s, shape, [0x80, 0xd4, 0xff]);
        assert!(selected.iter().all(|(fills, blues)| *fills == 0 && *blues >= 8), "dark={dark}: selected: {selected:?}");
    }
}

/// K0132 T6, T9, T10, T12b on the document: a click on the body of a selected shape edits it; Esc leaves it selected and the second Esc selects nothing; a click on another shape leaves the first
/// with its text and edits the other; the caret blinks only while editing.
fn k0132_states() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    add_shape(&mut s, "shape.rect");
    let all = ids(&mut s);
    let (a, b) = (all[0], all[1]);
    let (id, _) = s.paragraph(0);
    let editing = |s: &mut Scenario| s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some()));
    let selected = |s: &mut Scenario| s.with(|e, _| e.shape_is_selected());
    s.click_text(FlowPos::new(id, 1));
    // The frame selects (white), then the body edits.
    select(&mut s, a);
    assert!(!editing(&mut s) && selected(&mut s), "white");
    let c = centre_of(&mut s, a);
    s.double_click(c);
    assert!(editing(&mut s), "T6: a double click on the body of a selected shape edits it (#366)");
    s.use_test_clock();
    s.type_text("x");
    let phases: Vec<bool> = (0..4).map(|_| { s.advance_ms(530); crate::shell::text_edit::caret_blink_visible() }).collect();
    assert!(phases.windows(2).all(|w| w[0] != w[1]), "T12b: the caret blinks: {phases:?}");
    s.key("escape");
    assert!(!editing(&mut s) && selected(&mut s), "T9: one Esc leaves the shape selected");
    assert!(s.with(|e, _| e.caret_marks().is_none()), "T12b: no caret while only selected");
    s.key("escape");
    assert!(!selected(&mut s) && !editing(&mut s), "T9: the second Esc selects nothing");
    // T10: edit A, click on B: B is edited and A keeps its text.
    let c = centre_of(&mut s, a);
    s.double_click(c);
    s.type_text("y");
    let c = centre_of(&mut s, b);
    s.double_click(c);
    assert!(editing(&mut s), "T10: B is edited");
    let at_a = shape_ats(&mut s).iter().find(|(i, _)| *i == a).map(|(_, at)| *at).unwrap();
    let text_a = s.with(|e, _| e.shape_text_body_at(at_a).map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("
")).unwrap_or_default());
    assert!(text_a.contains('y') && text_a.contains('x'), "T10: A keeps what was typed: {text_a:?}");
}

/// The middle of the top edge of the shape with id `shape`, in the window.
fn top_of(s: &mut Scenario, shape: u64) -> (f32, f32) {
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, .. } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x + *w / 2.0, *y));
                }
            }
        }
        None
    });
    let (page, x, y) = found.expect("the shape is drawn");
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
}

/// K0132: the document turns a selected shape with the rotation handle (22 px over the middle of its top edge) as the sheet and the slide do: a drag round the shape's centre turns it by the
/// angle swept, in whole degrees, as one undoable edit.
fn k0132_rotation_handle() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let at = shape_ats(&mut s)[0].1;
    let rotation = |s: &mut Scenario| s.with(|e, _| e.shape_at(at).map_or(-1, |sh| sh.rotation));
    assert_eq!(rotation(&mut s), 0);
    let (c, top) = (centre_of(&mut s, shape), top_of(&mut s, shape));
    let handle = (top.0, top.1 - 22.0);
    let radius = (c.1 - handle.1).abs();
    s.drag_through(&[handle, (c.0 + radius * 0.7, c.1 - radius * 0.7), (c.0 + radius, c.1)]);
    let turned = rotation(&mut s);
    assert!((turned - 5_400_000).abs() <= 2 * 60_000, "a quarter turn: {turned}");
    s.key("cmd-z");
    assert_eq!(rotation(&mut s), 0, "undone in one step");
}

/// K0132 T11, T12 on the document: a drag of the body moves the shape and leaves it selected (not edited); two shapes selected together are selected (no edit) and take no typing.
fn k0132_drag_and_several() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    add_shape(&mut s, "shape.rect");
    let all = ids(&mut s);
    let (a, b) = (all[0], all[1]);
    let (id, body) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
    let before = shape_offsets(&mut s, a);
    let c = centre_of(&mut s, a);
    s.drag_through(&[c, (c.0 + 20.0, c.1 + 10.0), (c.0 + 60.0, c.1 + 30.0)]);
    let after = shape_offsets(&mut s, a);
    assert!(after.0 > before.0 && after.1 > before.1, "T11: the drag moved the shape: {before:?} -> {after:?}");
    assert!(s.with(|e, _| e.shape_is_selected() && e.doc_state().is_some_and(|d| d.box_edit.is_none())), "T11: and left it selected, not edited");
    // T12: select both (the frame of one, Shift on the other).
    select(&mut s, a);
    let eb = edge_of(&mut s, b);
    s.shift_click(eb);
    let several = s.with(|e, _| e.all_selected_shapes().len());
    assert_eq!(several, 2, "T12: two shapes are selected");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_none())), "T12: none is edited");
    s.type_text("q");
    assert_eq!(s.paragraph(0).1, body, "T12: nothing is typed into the page");
    let texts_empty = shape_ats(&mut s).iter().all(|(_, at)| s.with(|e, _| e.shape_text_body_at(*at).is_none_or(|b| b.paragraphs.iter().all(|p| p.runs.iter().all(|r| r.text.is_empty())))));
    assert!(texts_empty, "T12: nor into the shapes");
}

/// K0132 T26 and T29 on the document: a shape whose text body is not there at all (made by another program) is edited by one click and takes the typed letters, and the text of an input method (composing, then
/// committed) goes into the edited shape.
fn k0132_no_body_and_ime() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    // Take the body away: the shape as a program that writes none leaves it.
    s.update(|e, _, cx| {
        let doc = e.flow().expect("a document").clone();
        let _ = doc;
        e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeText { at, text: String::new() }], cx);
    });
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits it (#366)");
    s.ime_compose("にほ");
    s.ime_commit("日本");
    let text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
    assert!(text.contains("日本"), "the input method's text went into the shape: {text:?}");
    s.type_text("x");
    let text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
    assert!(text.contains('x'), "{text:?}");
}

/// A document with one floating shape of the preset `prst`, written by hand as a program that gives no text body would: `body` is the `wps:txbx` of it or nothing.
fn shape_docx(name: &str, prst: &str, line: bool, body: &str) -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let cnv = if line { "<wps:cNvCnPr/>" } else { "<wps:cNvSpPr/>" };
    let fill = if line { "<a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"2F528F\"/></a:solidFill></a:ln>" } else { "<a:solidFill><a:srgbClr val=\"4472C4\"/></a:solidFill>" };
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><w:body><w:p><w:r><w:t>text of the page</w:t></w:r><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>1182180</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>600000</wp:posOffset></wp:positionV><wp:extent cx="1828800" cy="914400"/><wp:wrapNone/><wp:docPr id="1" name="t"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp>{cnv}<wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="914400"/></a:xfrm><a:prstGeom prst="{prst}"><a:avLst/></a:prstGeom>{fill}</wps:spPr>{body}<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1701" w:right="1701" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join(format!("k0132-{name}.docx")), z.finish().unwrap()).unwrap();
    format!("target/scenario-input/k0132-{name}.docx")
}

/// K0132 T26 on the document, the shape a program made with no text body at all (no `wps:txbx`): one click edits it, the typed letters and the input method's text go in, and the body is there to save.
fn k0132_no_body_at_all() {
    let path = shape_docx("no-body", "rect", false, "");
    let mut s = Scenario::open(&path);
    s.size(1200.0, 900.0);
    let shape = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    assert!(s.with(|e, _| e.shape_text_body_at(at).is_none_or(|b| b.is_empty())), "the shape has no text");
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits a shape that has no text body (#366)");
    s.type_text("ab");
    s.ime_compose("にほ");
    s.ime_commit("日本");
    let text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
    assert!(text.contains("ab") && text.contains("日本"), "the letters went in: {text:?}");
    let saved = s.save_as("k0132-no-body-saved.docx");
    drop(s);
    let mut again = Scenario::open(&saved.to_string_lossy());
    let at = shape_ats(&mut again)[0].1;
    let text = again.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
    assert!(text.contains("ab") && text.contains("日本"), "the text is in the saved file: {text:?}");
}

/// K0132 T28 on the document: a line cannot hold text; a click on it selects it (white), no edit begins, and the letters typed change neither the line nor the page's text.
fn k0132_line() {
    let path = shape_docx("line", "line", true, "");
    let mut s = Scenario::open(&path);
    s.size(1200.0, 900.0);
    let (_, body) = s.paragraph(0);
    let shape = ids(&mut s)[0];
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_none())), "a line is not edited");
    s.type_text("zz");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_none())), "typing starts no edit");
    assert_eq!(s.paragraph(0).1, body, "and puts nothing in the page");
}

/// K0132 T22b on the document: the five shapes Word itself made (`scripts/corpus/k0132_office_shapes_win.ps1`, `test/k0132/office-shapes.docx`, not committed) are each edited by one click on their middle and take a
/// typed letter, keeping the "abc" two of them have. Where the file is not there nothing is checked.
fn k0132_office_shapes() {
    let path = "test/k0132/office-shapes.docx";
    if !crate::shell::scenario::repo_root().join(path).exists() {
        eprintln!("{path} is not there: Word's shapes are not checked");
        return;
    }
    let mut s = Scenario::open(path);
    s.size(1200.0, 900.0);
    let all = shape_ats(&mut s);
    assert!(all.len() >= 5, "the five shapes of Word are read ({} found)", all.len());
    let mut failures = Vec::new();
    for (shape, at) in all {
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 1));
        let c = centre_of(&mut s, shape);
        s.double_click(c);
        if !s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())) {
            failures.push(format!("shape {shape}: one click did not edit it"));
            continue;
        }
        let had = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
        s.type_text("z");
        let now = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
        if !now.contains('z') || !had.chars().all(|c| now.contains(c)) {
            failures.push(format!("shape {shape}: {had:?} -> {now:?}"));
        }
        s.key("escape");
        s.key("escape");
    }
    assert!(failures.is_empty(), "{}", failures.join("
"));
}

/// K0132 T31 on the document: the shape with its handles light blue (the text edited) and white (selected), as pictures (`target/scenario/…/k0132-docx-<state>.png`).
fn k0132_pictures() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    s.type_text("abc");
    s.screenshot("k0132-docx-editing");
    s.key("escape");
    s.screenshot("k0132-docx-selected");
}

/// The Mac's report of #327: a shape selected (the handles) and an arrow key moves the shape, as Word does (by one screen pixel: `shell::shape_nudge`, measured with `snap to grid` off, which Word starts with), not the caret in the text.
fn t13_arrow_keys_move_the_selected_shape() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let caret = s.with(|e, _| e.text_selection());
    let (x0, y0) = shape_offsets(&mut s, shape);
    s.key("right");
    s.key("down");
    let (x1, y1) = shape_offsets(&mut s, shape);
    let step = arrow_step(&mut s);
    assert_eq!((x1 - x0, y1 - y0), (step, step), "an arrow moves the shape by the measured step (a pixel over the zoom)");
    s.key("left");
    s.key("up");
    assert_eq!(shape_offsets(&mut s, shape), (x0, y0), "and back");
    assert_eq!(s.with(|e, _| e.text_selection()), caret, "the caret stayed where it was");
    assert!(s.with(|e, _| e.shape_is_selected()), "the shape is still selected");
}

/// The step of one press (EMU) that T13 measured for a document: what `shell::shape_nudge::step_emu` must give, computed from `px_per_inch_at_100()`.
/// One screen pixel over the zoom (9 525 EMU at 100% on Windows/Linux/Web, 12 700 EMU on macOS/iOS/Android; #431); the document scenarios are at the zoom the window opens with.
fn arrow_step(s: &mut Scenario) -> i64 {
    s.with(|e, _| (ibis_doc_model::EMU_PER_INCH as f64 / (f64::from(e.px_per_inch_at_100()) * f64::from(e.current_zoom()))).round() as i64)
}

/// T14 (R8, R9): an arrow key moves the selected floating shape by the step in the key's direction, and only that shape.
fn t14_arrow_moves_the_shape() {
    for (key, dx, dy) in [("right", 1, 0), ("down", 0, 1), ("left", -1, 0), ("up", 0, -1)] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, "shape.rect");
        add_shape(&mut s, "shape.ellipse");
        let all = ids(&mut s);
        let (first, second) = (all[0], all[1]);
        select(&mut s, second);
        let (b1, b2) = (shape_offsets(&mut s, first), shape_offsets(&mut s, second));
        s.key(key);
        let (a1, a2) = (shape_offsets(&mut s, first), shape_offsets(&mut s, second));
        assert_eq!((a2.0 - b2.0, a2.1 - b2.1), (dx * arrow_step(&mut s), dy * arrow_step(&mut s)), "{key}: the selected shape moves by the measured step");
        assert_eq!(a1, b1, "{key}: the other shape stays");
    }
}

/// T16: with one shape selected of several, only it moves (and not the shape that is first in the document).
fn t16_only_the_selected_one_moves() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    for _ in 0..3 {
        add_shape(&mut s, "shape.rect");
    }
    let all = ids(&mut s);
    let before: Vec<(i64, i64)> = all.iter().map(|i| shape_offsets(&mut s, *i)).collect();
    select(&mut s, all[1]);
    s.key("right");
    let after: Vec<(i64, i64)> = all.iter().map(|i| shape_offsets(&mut s, *i)).collect();
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].0 - before[1].0, arrow_step(&mut s));
    assert_eq!(after[2], before[2]);
}

/// T20: three single presses are three steps of undo.
fn t20_arrow_undo() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let start = shape_offsets(&mut s, shape);
    for _ in 0..3 {
        s.key("right");
    }
    assert_eq!(shape_offsets(&mut s, shape).0 - start.0, 3 * arrow_step(&mut s));
    s.menu("edit.undo");
    assert_eq!(shape_offsets(&mut s, shape).0 - start.0, 2 * arrow_step(&mut s), "one undo takes one press back");
    s.menu("edit.redo");
    assert_eq!(shape_offsets(&mut s, shape).0 - start.0, 3 * arrow_step(&mut s));
}

/// T21: while the shape's text is edited an arrow key moves the caret and the shape stays; when it is only selected the shape moves and the text caret does not.
fn t21_arrow_edit_or_move() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let start = shape_offsets(&mut s, shape);
    let caret = s.with(|e, _| e.caret_marks().is_some());
    s.key("right");
    assert_eq!(shape_offsets(&mut s, shape).0 - start.0, arrow_step(&mut s), "selected: it moves");
    assert_eq!(s.with(|e, _| e.caret_marks().is_some()), caret, "the text caret is not moved by it");
    let (cx, cy) = centre_of(&mut s, shape);
    s.double_click((cx, cy));
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click on the body edits the text (#366)");
    let edited = shape_offsets(&mut s, shape);
    s.key("right");
    assert_eq!(shape_offsets(&mut s, shape), edited, "edited: the arrow key does not move the shape");
}

/// T23: with no shape selected an arrow key moves the caret in the text, as it did.
fn t23_arrow_without_selection() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 1));
    let start = shape_offsets(&mut s, shape);
    let before = s.with(|e, _| e.text_selection());
    s.key("right");
    assert_eq!(shape_offsets(&mut s, shape), start, "no shape moves");
    assert_ne!(s.with(|e, _| e.text_selection()), before, "the caret moves");
}

/// T14 (Ctrl and Shift): Ctrl and an arrow moves the selected shape by the same pixel (Word); Shift and an arrow changes its size about the centre.
fn t14b_ctrl_shift() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let start = shape_offsets(&mut s, shape);
    // Ctrl and an arrow, the text's move by a word, is Option and an arrow on a Mac.
    s.key(if cfg!(target_os = "macos") { "alt-right" } else { "ctrl-right" });
    let step = arrow_step(&mut s);
    assert_eq!(shape_offsets(&mut s, shape).0 - start.0, step, "Ctrl and Right moves the shape by a pixel");
    let before = s.with(|e, _| e.flow().map(|d| d.clone()));
    let _ = before;
    s.key("shift-right");
    let moved = shape_offsets(&mut s, shape);
    assert!(moved.0 < start.0 + step, "Shift and Right widens the shape about its centre, so its left edge goes left of where it was: {moved:?}");
}

/// The share of the pixels along the top side of the shape's frame (between its corners) that are the frame's blue (1A73E8), a row above and below counted (the line is a pixel wide).
fn top_side_blue_share(s: &mut Scenario, shape: u64) -> f32 {
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, .. } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x, *y, *w));
                }
            }
        }
        None
    });
    let (page, x, y, w) = found.unwrap_or_else(|| panic!("shape {shape} is not drawn"));
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    let width = s.update(|_, win, _| f32::from(win.viewport_size().width));
    let (img_w, img) = s.picture();
    let scale = img_w as f32 / width;
    let (x0, x1, row) = ((f32::from(origin.x) + x * k + 12.) * scale, (f32::from(origin.x) + (x + w) * k - 12.) * scale, ((f32::from(origin.y) + y * k) * scale).round() as i32);
    let blue = |px_x: u32, py: i32| -> bool {
        let i = ((py.max(0) as u32 * img_w + px_x) * 4) as usize;
        i + 2 < img.len() && (img[i] as i32 - 0x1a).abs() < 24 && (img[i + 1] as i32 - 0x73).abs() < 24 && (img[i + 2] as i32 - 0xe8).abs() < 24
    };
    let xs: Vec<u32> = (x0.round() as u32..x1.round() as u32).collect();
    let hits = xs.iter().filter(|px_x| (row - 1..=row + 1).any(|r| blue(**px_x, r))).count();
    hits as f32 / xs.len().max(1) as f32
}

/// K0132 T32 on the document: the frame of a shape is a solid line while it is only selected and a dashed one while its text is edited (the same as the sheet's and the slide's).
fn k0132_t32_solid_and_dashed() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    select(&mut s, shape);
    let solid = top_side_blue_share(&mut s, shape);
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text is edited");
    let dashed = top_side_blue_share(&mut s, shape);
    assert!(solid > 0.9, "selected: a solid frame ({solid})");
    assert!(dashed > 0.2 && dashed < 0.85, "edited: a dashed frame ({dashed})");
}

/// K0141: two text boxes A and B; B is entered and typed in, A is clicked (A's text is edited: light blue handles), Esc (A is selected: white handles), then Delete / Backspace / cut / an arrow act on
/// A, the one drawn selected, and never on B, the one that was edited before.
fn k0141_delete_takes_the_visible_selection() {
    for (kind, key) in ["shape.rect", "insert.text-box"].into_iter().flat_map(|k| ["delete", "backspace", "cut", "right"].into_iter().map(move |key| (k, key))) {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, kind);
        add_shape(&mut s, kind);
        let all = ids(&mut s);
        let (a, b) = (all[0], all[1]);
        let editing = |s: &mut Scenario| s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some()));
        // B: entered, typed in.
        let c = centre_of(&mut s, b);
        s.double_click(c);
        assert!(editing(&mut s), "{kind} {key}: B is edited");
        // The report: 「あ」 left composing (not entered).
        s.ime_compose("あ");
        // A: clicked (its text is edited), then Esc (it is selected).
        let c = centre_of(&mut s, a);
        s.double_click(c);
        assert!(editing(&mut s), "{kind} {key}: A is edited");
        s.key("escape");
        assert!(s.with(|e, _| e.shape_is_selected() && e.doc_state().is_some_and(|d| d.box_edit.is_none())), "{kind} {key}: A is selected");
        let seen: Vec<u64> = s.with(|e, _| e.all_selected_shapes().into_iter().filter_map(|(_, _, at, _)| e.shape_at(at).map(|sh| sh.id.0)).collect());
        assert_eq!(seen, vec![a], "{kind} {key}: the shape drawn selected is A");
        let before_b = shape_offsets(&mut s, b);
        match key {
            "cut" => s.key("cmd-x"),
            other => s.key(other),
        }
        let after = ids(&mut s);
        if key == "right" {
            assert_eq!(after, vec![a, b], "{kind} {key}: nothing is deleted");
            assert_eq!(shape_offsets(&mut s, b), before_b, "{kind} {key}: B did not move");
        } else {
            assert_eq!(after, vec![b], "{kind} {key}: A, the shape drawn selected, is the one that went (B stays)");
        }
    }
}

/// K0141 (T01, the cases the report may be in): the two shapes are inserted at the same default place (A is moved away by a drag-sized offset afterwards only so that it can be clicked),
/// and B is edited from the insertion itself (no click on it). A is clicked, Esc, Delete: A goes, B stays.
fn k0141_same_place_entered_by_insertion() {
    for kind in ["shape.rect", "insert.text-box"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1600.0, 1200.0); // (1200 x 900 at 72 px/in; a page is 4/3 larger since #431, and A must stay in sight.)
        add_shape(&mut s, kind);
        let (a, at_a) = shape_ats(&mut s)[0];
        let off = shape_offsets(&mut s, a);
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeGeometry { at: at_a, size: None, offset: Some((off.0 + 300 * 12_700, off.1 + 200 * 12_700)) }], cx);
        });
        // B: inserted at the same default place, edited as it is after the insertion.
        let (id, _) = s.paragraph(0);
        s.menu(kind);
        s.click_text(FlowPos::new(id, 3));
        let b = *ids(&mut s).iter().max().expect("B");
        s.ime_compose("あ");
        let c = centre_of(&mut s, a);
        s.double_click(c);
        s.key("escape");
        let seen: Vec<u64> = s.with(|e, _| e.all_selected_shapes().into_iter().filter_map(|(_, _, at, _)| e.shape_at(at).map(|sh| sh.id.0)).collect());
        assert_eq!(seen, vec![a], "{kind}: the shape drawn selected is A");
        s.key("delete");
        assert!(!ids(&mut s).contains(&a) && ids(&mut s).contains(&b), "{kind}: A went and B stayed: {:?}", ids(&mut s));
    }
}

/// K0142 T18 (the document): the light blue state shows the rotation handle as the white one does, and it turns the shape.
fn k0142_rotation_handle_while_edited() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    add_shape(&mut s, "shape.rect");
    let shape = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    let c = centre_of(&mut s, shape);
    s.double_click(c);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "setup: the text is edited");
    let rotation = |s: &mut Scenario| s.with(|e, _| e.shape_at(at).map_or(-1, |sh| sh.rotation));
    assert_eq!(rotation(&mut s), 0);
    let top = top_of(&mut s, shape);
    let handle = (top.0, top.1 - 22.0);
    let radius = (c.1 - handle.1).abs();
    s.drag_through(&[handle, (c.0 + radius * 0.7, c.1 - radius * 0.7), (c.0 + radius, c.1)]);
    let turned = rotation(&mut s);
    assert!((turned - 5_400_000).abs() <= 2 * 60_000, "a quarter turn from the light blue state: {turned}");
}

/// K0142 T01 (the document): 挿入 > テキスト ボックス waits for the drag (the mode is on, nothing is placed yet); the drag and the release place a box of the dragged size and its text is edited.
fn k0142_text_box_is_dragged() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = ids(&mut s).len();
    s.menu("insert.text-box");
    assert!(s.with(|e, _| e.armed_kind().is_some()), "the mode is on");
    assert_eq!(ids(&mut s).len(), before, "nothing is placed by the menu");
    let from = s.with(|e, _| e.page_origin(0)).map(|(o, _)| (f32::from(o.x) + 120.0, f32::from(o.y) + 200.0)).expect("page");
    s.drag_through(&[from, (from.0 + 60.0, from.1 + 30.0), (from.0 + 200.0, from.1 + 100.0)]);
    let all = shape_ats(&mut s);
    assert_eq!(all.len(), before + 1, "the release placed the box");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some()) && e.armed_kind().is_none()), "its text is edited and the mode is over");
    let (_, k) = s.with(|e, _| e.page_origin(0)).expect("page");
    let new = all.iter().max_by_key(|(i, _)| *i).unwrap().0;
    let (w, h) = s.with(|e, _| {
        let at = shape_ats_by_id(e, new);
        e.shape_at(at).map(|sh| (sh.frame.width, sh.frame.height)).unwrap_or((0, 0))
    });
    let _ = k;
    assert!((w as f32 / 12_700.0 - 200.0 / k).abs() < 3.0 && (h as f32 / 12_700.0 - 100.0 / k).abs() < 3.0, "the size is the dragged one: {w} x {h}");
}

fn shape_ats_by_id(e: &crate::shell::editor::BaseEditor, id: u64) -> FlowPos {
    let doc = e.flow().expect("a document");
    for b in &doc.body {
        if let ibis_doc_model::Block::Paragraph(p) = b {
            let mut offset = 0;
            for r in &p.runs {
                if let FlowRunKind::Shape(sh) = &r.kind
                    && sh.id.0 == id
                {
                    return FlowPos::new(p.id, offset);
                }
                offset += r.len();
            }
        }
    }
    panic!("no shape {id}")
}

/// K0142 T02 (the document): a click with the mode on places the text box at its usual size and its text is edited.
fn k0142_text_box_click() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = ids(&mut s).len();
    s.menu("insert.text-box");
    s.click_text(FlowPos::new(id, 0));
    assert_eq!(ids(&mut s).len(), before + 1, "the click placed the box");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some()) && e.armed_kind().is_none()), "its text is edited and the mode is over");
}

/// K0142 T02 (the document): the box a click puts is Word's, 23.95 x 72 pt, not wrapped and fitting itself to its text (measured in Word 365, 2026-12-01).
fn k0142_text_box_click_size() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = ids(&mut s);
    s.menu("insert.text-box");
    s.click_text(FlowPos::new(id, 0));
    let after = ids(&mut s);
    let new = after.iter().find(|i| !before.contains(i)).expect("the box");
    let (frame, wrap, fit) = s.with(|e, _| {
        let at = shape_ats_by_id(e, *new);
        let shape = e.shape_at(at).expect("the shape");
        let body = match &shape.kind {
            ShapeKind::Auto(a) => a.text.clone(),
            ShapeKind::TextBox(b) => Some(b.clone()),
            _ => None,
        }
        .expect("a body");
        (shape.frame, body.wrap, body.autofit)
    });
    assert_eq!((frame.width, frame.height), (304_165, 914_400), "Word's 23.95 x 72 pt");
    assert!(!wrap && fit == ibis_doc_model::TextAutofit::ResizeShape, "not wrapped, fitting itself");
}

/// K0142 T03 (the document): Esc during the drag drops the box and the mode stays; Esc with the mode on and nothing pressed ends it; no shape is placed.
fn k0142_esc_ends_the_mode() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = ids(&mut s).len();
    s.menu("insert.text-box");
    s.key("escape");
    assert!(s.with(|e, _| e.armed_kind().is_none() && e.doc_state().is_some_and(|d| d.draw_box.is_none())), "Esc ended the mode");
    assert_eq!(ids(&mut s).len(), before, "nothing was placed");
    s.menu("insert.text-box");
    let from = s.with(|e, _| e.page_origin(0)).map(|(o, _)| (f32::from(o.x) + 120.0, f32::from(o.y) + 200.0)).expect("page");
    s.key("escape");
    s.drag_through(&[from, (from.0 + 60.0, from.1 + 30.0), (from.0 + 200.0, from.1 + 100.0)]);
    assert_eq!(ids(&mut s).len(), before, "the mode was over, the drag placed nothing");
}

/// K0142 T04 (the document): Enter with the mode on places nothing and the mode stays (Word, Excel and PowerPoint measured on Windows 2026-12-01: the key does not place the object; a click afterwards does).
fn k0142_enter_places() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = ids(&mut s).len();
    s.menu("shape.rect");
    s.key("enter");
    assert_eq!(ids(&mut s).len(), before, "Enter placed nothing");
    assert!(s.with(|e, _| e.armed_kind().is_some()), "the mode stays on");
    s.click_text(FlowPos::new(id, 0));
    let all = shape_ats(&mut s);
    assert_eq!(all.len(), before + 1, "the click placed the shape");
    let (w, h) = s.with(|e, _| e.shape_at(all.last().unwrap().1).map(|sh| (sh.frame.width, sh.frame.height)).unwrap_or((0, 0)));
    assert_eq!((w, h), (914_400, 914_400), "a click puts a shape of 72 pt square, as Word does");
}


/// K0141 T06 (the document): A selected, B added with Shift+click: both are drawn selected and both are the target of Delete; a second Shift+click on B lets it go and Delete takes A only.
fn k0141_multi_selection() {
    for kind in ["shape.rect", "insert.text-box"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, kind);
        add_shape(&mut s, kind);
        let all = ids(&mut s);
        let (a, b) = (all[0], all[1]);
        let c = centre_of(&mut s, a);
        s.double_click(c);
        s.key("escape");
        let c = centre_of(&mut s, b);
        s.shift_click(c);
        let seen: Vec<u64> = s.with(|e, _| e.all_selected_shapes().into_iter().filter_map(|(_, _, at, _)| e.shape_at(at).map(|sh| sh.id.0)).collect());
        assert_eq!(seen.len(), 2, "{kind}: two shapes are drawn selected: {seen:?}");
        s.shift_click(c);
        let seen: Vec<u64> = s.with(|e, _| e.all_selected_shapes().into_iter().filter_map(|(_, _, at, _)| e.shape_at(at).map(|sh| sh.id.0)).collect());
        assert_eq!(seen, vec![a], "{kind}: Shift+click again lets B go");
        s.shift_click(c);
        s.key("delete");
        assert!(ids(&mut s).is_empty(), "{kind}: Delete took both selected shapes: {:?}", ids(&mut s));
    }
}

/// K0140 D8 (the user's video: a rectangle of a program that writes no text body, text in the middle): while the input method composes, the composing text is drawn in the shape (it was not: no body to draw it in) and the
/// rectangle given to the input method is the line of the text, in the middle of the shape (it fell to the shape's top-left corner, over the shape's own text line, because no place of the text was known).
fn d8_no_body_composing() {
    let path = shape_docx("no-body-d8", "rect", false, "");
    let mut s = Scenario::open(&path);
    s.size(1200.0, 900.0);
    let shape = ids(&mut s)[0];
    let at = shape_ats(&mut s)[0].1;
    assert!(s.with(|e, _| e.shape_text_body_at(at).is_none_or(|b| b.is_empty())), "the shape has no text body");
    let (cx_, cy) = centre_of(&mut s, shape);
    let frame = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        for (pi, page) in pages.pages.iter().enumerate() {
            for it in &page.items {
                if let Item::Shape { shape: sh, x, y, w, h } = it
                    && sh.id.0 == shape
                {
                    return Some((pi, *x, *y, *w, *h));
                }
            }
        }
        None
    });
    let (page, _, _, _, shape_h) = frame.expect("the shape is drawn");
    let k = s.with(|e, _| e.page_origin(page)).expect("placed").1;
    s.double_click((cx_, cy));
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "a double click edits the empty shape (#366)");
    let text = "\u{3042}\u{3044}\u{3046}\u{3048}\u{304a}"; // i18n-ok: Japanese IME composition fixture.
    let n = text.encode_utf16().count();
    // As the platform asks: in the call that marks, before any frame has painted the composing text (the painted positions are those of the frame before: none of this text), the places of the first and the last character.
    let ask_at_once = |s: &mut Scenario| {
        s.update(|e, w, cx| {
            e.doc_replace_and_mark_text_in_range(None, text, Some(n..n), w, cx);
            (e.doc_bounds_for_range(0..1, Default::default(), w, cx), e.doc_bounds_for_range(n - 1..n, Default::default(), w, cx))
        })
    };
    let (first_once, last_once) = ask_at_once(&mut s);
    s.settle();
    let first_painted = s.update(|e, w, cx| e.doc_bounds_for_range(0..1, Default::default(), w, cx));
    let last_painted = s.update(|e, w, cx| e.doc_bounds_for_range(n - 1..n, Default::default(), w, cx));
    for (when, first, last) in [("at once", first_once, last_once), ("after the paint", first_painted, last_painted)] {
        let (first, last) = (first.unwrap_or_else(|| panic!("{when}: no rectangle")), last.expect("a rectangle"));
        let (top, height) = (f32::from(first.origin.y), f32::from(first.size.height));
        // The shape's middle is the line's: the rectangle is across it, and not at the shape's top.
        assert!(top < cy && top + height > cy, "{when}: the line of the text is at the middle of the shape ({cy}): {first:?}");
        assert!(cy - top > shape_h * k / 4.0 || height > shape_h * k / 8.0, "{when}: not the top corner of the shape: {first:?}");
        assert!(f32::from(first.origin.x) < f32::from(last.origin.x), "{when}: the rectangle follows the asked character: {first:?} {last:?}");
    }
    // The place worked out before the paint is the place the paint gives, the line exactly and the column to a few pixels (it is worked out from the font's widths; the platform asks again after the frame, `ime_replace_and_mark`).
    for (a, b, what) in [(first_once, first_painted, "first"), (last_once, last_painted, "last")] {
        let (a, b) = (a.expect("once"), b.expect("painted"));
        assert!((f32::from(a.origin.x) - f32::from(b.origin.x)).abs() < 12.0 && (f32::from(a.origin.y) - f32::from(b.origin.y)).abs() < 3.0, "the {what} character: before the paint {a:?}, painted {b:?}");
    }
    // What is composed is drawn in the shape.
    let drawn = s.with(|e, _| e.composing_body(ibis_doc_model::ShapeId(shape)).map(|b| b.text()));
    assert_eq!(drawn.as_deref(), Some(text), "the composing text is drawn in the shape");
    assert!(s.with(|e, _| e.caret_bounds()).is_some(), "the caret is known while composing");
    // It goes in when the composition ends, and the body is there.
    s.ime_commit(text);
    let body = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
    assert_eq!(body, text, "committed once");
}

/// K0141 T23-T27 (`tasks/doc/test-design/K0141-continued.md`): the shapes are named where they are anchored, so an edit that moves the anchor (text or a shape
/// before it, an undo, a split) must not leave the name on another shape or on text. After the edit the shape drawn selected and the one the keys act on are
/// the same: either the shape selected before (it is followed) or none.
fn k0141_selected(s: &mut Scenario) -> Vec<u64> {
    s.with(|e, _| e.all_selected_shapes().into_iter().filter_map(|(_, _, at, _)| e.shape_at(at).map(|sh| sh.id.0)).collect())
}

fn k0141_body_text(s: &mut Scenario) -> String {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        doc.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join("\n")
    })
}

/// `n` rectangles in the first paragraph (the newest first in the text), and the one `pick` (by insertion order) clicked and Esc'd so it is selected.
fn k0141_setup(n: usize, pick: usize) -> (Scenario, Vec<u64>) {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    for _ in 0..n {
        add_shape(&mut s, "shape.rect");
    }
    let mut all = ids(&mut s);
    all.sort();
    let c = centre_of(&mut s, all[pick]);
    s.double_click(c);
    s.key("escape");
    assert_eq!(k0141_selected(&mut s), vec![all[pick]], "setup: the shape {pick} is selected");
    (s, all)
}

/// After an edit: what is drawn selected is `chosen` or nothing; Delete then removes exactly that and no text.
fn k0141_view_and_target_agree(s: &mut Scenario, chosen: u64, label: &str) {
    let seen = k0141_selected(s);
    assert!(seen.is_empty() || seen == vec![chosen], "{label}: drawn selected {seen:?}, not the shape selected ({chosen}) or none");
    let operated = s.with(|e, _| e.selected_flow_shapes().into_iter().filter_map(|at| e.shape_at(at).map(|sh| sh.id.0)).collect::<Vec<_>>());
    let named = s.with(|e, _| e.selected_flow_shapes().len());
    assert_eq!(named, operated.len(), "{label}: every name of the selection is a shape (none names text or nothing)");
    assert_eq!(operated, seen, "{label}: the keys act on what is drawn");
    let (before_ids, before_text) = (ids(s), k0141_body_text(s));
    s.key("delete");
    let after = ids(s);
    if seen.is_empty() {
        assert_eq!(after, before_ids, "{label}: nothing selected, Delete removes no shape");
    } else {
        let expect: Vec<u64> = before_ids.iter().copied().filter(|i| *i != chosen).collect();
        assert_eq!(after, expect, "{label}: Delete removes the selected shape only");
        assert_eq!(k0141_body_text(s).replace('\u{fffc}', ""), before_text.replace('\u{fffc}', ""), "{label}: Delete removes no text");
    }
}

/// T23: text put before the selected shape in its paragraph (as `docx_insert_text` does, not typed).
fn k0141_t23_text_before() {
    let (mut s, all) = k0141_setup(2, 0);
    let (para, _) = s.paragraph(0);
    s.update(|e, _, cx| {
        e.run_flow(vec![ibis_doc_model::FlowCommand::InsertText { at: FlowPos::new(para, 0), text: "xy".into(), format: None }], cx);
    });
    k0141_view_and_target_agree(&mut s, all[0], "T23");
}

/// T24: a shape before the selected one deleted (not through the selection).
fn k0141_t24_earlier_shape_deleted() {
    let (mut s, all) = k0141_setup(3, 1);
    let earlier = all[2];
    let at = shape_ats(&mut s).into_iter().find(|(i, _)| *i == earlier).expect("the earlier shape").1;
    assert!(shape_ats(&mut s).iter().position(|(i, _)| *i == earlier) < shape_ats(&mut s).iter().position(|(i, _)| *i == all[1]), "setup: it is before the selected one");
    s.update(|e, _, cx| {
        e.run_flow(vec![ibis_doc_model::FlowCommand::Delete { from: at, to: FlowPos::new(at.para, at.offset + 1) }], cx);
    });
    k0141_view_and_target_agree(&mut s, all[1], "T24");
}

/// T25: the paragraph split before the selected shape.
fn k0141_t25_split() {
    let (mut s, all) = k0141_setup(2, 0);
    let (para, _) = s.paragraph(0);
    s.update(|e, _, cx| {
        e.run_flow(vec![ibis_doc_model::FlowCommand::InsertText { at: FlowPos::new(para, 1), text: "\n".into(), format: None }], cx);
    });
    k0141_view_and_target_agree(&mut s, all[0], "T25");
}

/// T26: another shape (before the selected one) deleted, then the deletion undone and redone, the selection kept throughout.
fn k0141_t26_undo_redo() {
    for redo in [false, true] {
        let (mut s, all) = k0141_setup(2, 0);
        let other = all[1];
        let at = shape_ats(&mut s).into_iter().find(|(i, _)| *i == other).expect("B").1;
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::Delete { from: at, to: FlowPos::new(at.para, at.offset + 1) }], cx);
        });
        s.key("cmd-z");
        assert_eq!(ids(&mut s).len(), 2, "setup: B is back");
        if redo {
            s.key("cmd-shift-z");
            assert_eq!(ids(&mut s).len(), 1, "setup: B went again");
        }
        k0141_view_and_target_agree(&mut s, all[0], if redo { "T26 redo" } else { "T26 undo" });
    }
}

/// T27: the paragraphs of every container (body, header, footer, cells, text boxes, notes) have ids no other paragraph has, so a shape's name
/// (paragraph, offset) is one shape of the document.
fn k0141_t27_unique_paragraph_ids() {
    for file in [SAMPLE, "test/editing/docx-report.docx", "test/benchmark/securities-registration-statement.docx"] {
        let mut s = Scenario::open(file);
        let dup = s.with(|e, _| {
            let doc = e.flow().expect("a document");
            let mut seen = std::collections::HashSet::new();
            ibis_doc_model::flow_command::all_paragraphs_everywhere(doc).into_iter().filter(|p| !seen.insert(p.id)).map(|p| p.id).collect::<Vec<_>>()
        });
        assert!(dup.is_empty(), "{file}: paragraph ids used twice: {dup:?}");
    }
}

// ---- K0141 (tasks/doc/test-design/K0141-shape-selection-single-state.md 4-6, K0141-continued.md 2): every way the selection changes (P), every operation that uses it (O) ----

/// What an operation can change on a shape: where it is, its size, its turn, its stacking and its text.
#[derive(Clone, PartialEq, Debug)]
struct K0141Look {
    offset: (i64, i64),
    size: (i64, i64),
    rotation: i32,
    z: u32,
    behind: bool,
    text: String,
    anchor: String,
}

fn k0141_looks(s: &mut Scenario) -> std::collections::BTreeMap<u64, K0141Look> {
    let ats = shape_ats(s);
    s.with(|e, _| {
        ats.iter()
            .filter_map(|(id, at)| {
                let sh = e.shape_at(*at)?;
                let fl = sh.floating.as_ref();
                Some((*id, K0141Look {
                    offset: fl.map_or((0, 0), |f| (f.offset_x, f.offset_y)),
                    size: (sh.frame.width, sh.frame.height),
                    rotation: sh.rotation,
                    z: fl.map_or(0, |f| f.relative_height),
                    behind: fl.is_some_and(|f| f.behind_doc),
                    text: e.shape_text_body_at(*at).map(|b| b.text()).unwrap_or_default(),
                    anchor: e.text_box_near(*at).map(|i| format!("{:?}", i.anchor)).unwrap_or_default(),
                }))
            })
            .collect()
    })
}

/// The shapes drawn selected, read from the window's pixels (not from the selection): the eight handles of each have their ring of the frame's blue (K0132 T1). With each, whether the
/// handles are light blue (its text edited) rather than white.
fn k0141_drawn(s: &mut Scenario) -> Vec<(u64, bool)> {
    let shown: Vec<u64> = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        pages.pages.iter().take(1).flat_map(|p| p.items.iter().filter_map(|it| if let Item::Shape { shape, .. } = it { Some(shape.id.0) } else { None })).collect()
    });
    let mut out = Vec::new();
    for id in shown {
        let h = k0141_handle_counts(s, id);
        if h.iter().all(|(_, blues)| *blues >= 8) {
            out.push((id, h.iter().all(|(fills, _)| *fills >= 12)));
        }
    }
    out
}

/// `handle_counts` for a shape that may be turned: the eight handles are where the turned frame puts them (the drawing turns them with the shape).
fn k0141_handle_counts(s: &mut Scenario, shape: u64) -> Vec<(usize, usize)> {
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let found = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pages = crate::flow_layout::pages(doc, &e.resources);
        pages.pages.iter().enumerate().find_map(|(pi, page)| {
            page.items.iter().find_map(|it| match it {
                Item::Shape { shape: sh, x, y, w, h } if sh.id.0 == shape => Some((pi, *x, *y, *w, *h, sh.rotation)),
                _ => None,
            })
        })
    });
    let (page, x, y, w, h, rotation) = found.expect("the shape is drawn");
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page is placed");
    let (sin, cos) = (rotation as f32 / 60_000.0).to_radians().sin_cos();
    let at = |fx: f32, fy: f32| {
        let (dx, dy) = (w * (fx - 0.5), h * (fy - 0.5));
        let (px_, py_) = (x + w / 2.0 + dx * cos - dy * sin, y + h / 2.0 + dx * sin + dy * cos);
        (f32::from(origin.x) + px_ * k, f32::from(origin.y) + py_ * k)
    };
    let points = [at(0., 0.), at(0.5, 0.), at(1., 0.), at(0., 0.5), at(1., 0.5), at(0., 1.), at(0.5, 1.), at(1., 1.)];
    let (iw, img) = s.picture();
    let ih = img.len() as u32 / 4 / iw;
    let scale = iw as f32 / width;
    points
        .iter()
        .map(|&(px_, py_)| {
            let (cx, cy) = ((px_ * scale).round() as i64, (py_ * scale).round() as i64);
            let (mut fills, mut blues) = (0, 0);
            for dy in -5..=5 {
                for dx in -5..=5 {
                    let (xx, yy) = (cx + dx, cy + dy);
                    if xx < 0 || yy < 0 || xx >= iw as i64 || yy >= ih as i64 {
                        continue;
                    }
                    let i = ((yy as u32 * iw + xx as u32) * 4) as usize;
                    let p = [img[i], img[i + 1], img[i + 2]];
                    fills += (p == [0x80, 0xd4, 0xff]) as usize;
                    blues += (p == [0x1a, 0x73, 0xe8]) as usize;
                }
            }
            (fills, blues)
        })
        .collect()
}

/// Three rectangles A, B, C (by the order they were put in) of three widths (so that a pasted copy says which was copied), B holding "bb" and C "cc", nothing selected.
fn k0141_abc() -> (Scenario, [u64; 3]) {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    for _ in 0..3 {
        add_shape(&mut s, "shape.rect");
    }
    let mut all = ids(&mut s);
    all.sort();
    let abc = [all[0], all[1], all[2]];
    for (i, id) in abc.iter().enumerate() {
        let at = shape_ats(&mut s).into_iter().find(|(x, _)| x == id).expect("the shape").1;
        let h = s.with(|e, _| e.shape_at(at).map(|sh| sh.frame.height)).expect("the shape");
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeGeometry { at, size: Some(ibis_doc_model::EmuSize::new((100 + 20 * i as i64) * 12_700, h)), offset: None }], cx);
        });
    }
    for (id, text) in [(abc[1], "bb"), (abc[2], "cc")] {
        let c = centre_of(&mut s, id);
        s.double_click(c);
        s.type_text(text);
        s.key("escape");
        s.key("escape");
    }
    let (para, _) = s.paragraph(0);
    s.click_text(FlowPos::new(para, 1));
    assert!(k0141_selected(&mut s).is_empty(), "setup: nothing selected");
    (s, abc)
}

/// Runs operation `op` (the O of the design) and gives the shapes it changed: gone, moved, resized, turned, restacked, their text changed; for a copy and a paste, the shapes copied (the
/// ones of the pasted copy's size). `None`: this screen has no such entry.
fn k0141_operate(s: &mut Scenario, op: &str, drawn: &[u64]) -> Option<Vec<u64>> {
    let before = k0141_looks(s);
    match op {
        "delete" | "backspace" | "right" => s.key(op),
        "cut" => s.key("cmd-x"),
        "copy-paste" => {
            // (The clipboard holds a letter first, not what an earlier test copied: a copy of nothing then pastes the letter, never a shape.)
            s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("z".to_string())));
            s.key("cmd-c");
            s.key("cmd-v");
        }
        "type" => s.type_text("q"),
        "front" | "valign" | "menu-delete" | "menu-cut" => {
            let id = match op {
                "front" => "arrange.bring-to-front",
                "valign" => "docx.shape.align-text.bottom",
                "menu-delete" => "edit.delete",
                _ => "edit.cut",
            };
            if !k0141_menu_enabled(s, id) {
                return None;
            }
            s.menu(id);
        }
        "popup-cut" => {
            let at = match drawn.first() {
                Some(id) => centre_of(s, *id),
                None => {
                    let (para, _) = s.paragraph(0);
                    let p = s.with(|e, _| e.flow_lines_arc().iter().find(|l| l.para == para).map(|l| (l.page, l.x + 2.0, l.y + l.h / 2.0))).expect("the first line");
                    let (origin, k) = s.with(|e, _| e.page_origin(p.0)).expect("the page");
                    (f32::from(origin.x) + p.1 * k, f32::from(origin.y) + p.2 * k)
                }
            };
            s.right_click(at);
            let entries = s.with(|e, _| e.doc_popup_entries());
            let handler = entries.iter().find_map(|en| match en {
                crate::shell::chrome::MenuEntry::Item(i) if i.id == "edit.cut" => i.handler.clone(),
                _ => None,
            })?;
            s.update(|e, w, cx| {
                e.link_popup = None;
                handler(e, w, cx);
            });
        }
        other => panic!("no operation {other}"),
    }
    s.settle();
    let after = k0141_looks(s);
    let mut changed: Vec<u64> = before.iter().filter(|(id, look)| after.get(id) != Some(look)).map(|(id, _)| *id).collect();
    if op == "copy-paste" {
        let new: Vec<&K0141Look> = after.iter().filter(|(id, _)| !before.contains_key(id)).map(|(_, l)| l).collect();
        changed.extend(before.iter().filter(|(_, l)| new.iter().any(|n| n.size == l.size)).map(|(id, _)| *id));
    }
    changed.sort();
    changed.dedup();
    Some(changed)
}

/// The shapes the keys read, by their ids: the selection (`shape_edit.selection`, white), or the shape whose text is edited (light blue).
fn k0141_named(s: &mut Scenario) -> Vec<u64> {
    s.with(|e, _| {
        let mut out: Vec<u64> = e.selected_flow_shapes().into_iter().filter_map(|at| e.shape_at(at).map(|sh| sh.id.0)).collect();
        if let Some(at) = e.doc_state().and_then(|d| d.box_edit.as_ref().map(|b| b.at))
            && let Some(sh) = e.shape_at(at)
            && !out.contains(&sh.id.0)
        {
            out.push(sh.id.0);
        }
        out
    })
}

/// A point on the left side of the frame of shape `shape`, a quarter of its height from the top (away from the handles, which resize it).
fn k0141_frame_point(s: &mut Scenario, shape: u64) -> (f32, f32) {
    let e = edge_of(s, shape);
    let top = top_of(s, shape);
    (e.0, top.1 + (e.1 - top.1) / 2.0)
}

fn k0141_named_of(e: &crate::shell::editor::BaseEditor) -> Vec<u64> {
    e.selected_flow_shapes().into_iter().filter_map(|at| e.shape_at(at).map(|sh| sh.id.0)).collect()
}

/// Whether the menu bar has item `id` and it can be chosen now.
fn k0141_menu_enabled(s: &mut Scenario, id: &str) -> bool {
    s.with(|e, _| e.menus().find_mut(id).is_some_and(|i| i.enabled()))
}

const K0141_ALL_OPS: [&str; 11] = ["delete", "backspace", "cut", "copy-paste", "right", "front", "valign", "type", "menu-delete", "menu-cut", "popup-cut"];
const K0141_SOME_OPS: [&str; 6] = ["delete", "cut", "copy-paste", "right", "valign", "type"];

/// S2 after a path: the drawing and the selection agree; an operation changes only shapes drawn selected; with the handles white it takes every shape drawn selected (and typing changes no
/// shape); with them light blue the typing goes into the shape drawn so.
fn k0141_check(s: &mut Scenario, op: &str, label: &str) {
    let drawn = k0141_drawn(s);
    let mut ids_drawn: Vec<u64> = drawn.iter().map(|d| d.0).collect();
    ids_drawn.sort();
    let mut named = k0141_named(s);
    named.sort();
    if named != ids_drawn {
        let shot = s.screenshot(&format!("k0141-{}-{op}", label.replace(' ', "-")));
        panic!("{label} {op}: the selection the keys read ({named:?}) is not the one drawn ({drawn:?}); picture {}", shot.display());
    }
    // A range of the text selected takes the shapes anchored in it with its letters (as Word does): those may change too.
    let in_range: Vec<u64> = match s.selection() {
        Some((a, b)) if a != b => {
            let order = |s: &mut Scenario, p: FlowPos| {
                s.with(|e, _| {
                    let doc = e.flow().expect("a document");
                    (doc.body.iter().position(|bl| matches!(bl, ibis_doc_model::Block::Paragraph(q) if q.id == p.para)).unwrap_or(usize::MAX), p.offset)
                })
            };
            let (ka, kb) = (order(s, a), order(s, b));
            let (lo, hi) = (ka.min(kb), ka.max(kb));
            let ats = shape_ats(s);
            ats.into_iter().filter(|(_, at)| { let k = order(s, *at); lo <= k && k < hi }).map(|(i, _)| i).collect()
        }
        _ => Vec::new(),
    };
    let editing = drawn.iter().any(|d| d.1);
    // With nothing selected a copy copies no shape, and the paste reads the system's clipboard, where Office's shapes of an earlier copy can still be (the scenario's write of a letter
    // does not clear them): what it pastes then is not a shape of this selection.
    if op == "copy-paste" && ids_drawn.is_empty() {
        println!("{label} {op}: nothing selected, not checked (the system clipboard)");
        return;
    }
    let Some(changed) = k0141_operate(s, op, &ids_drawn) else {
        println!("{label} {op}: this screen has no such entry");
        return;
    };
    assert!(changed.iter().all(|c| ids_drawn.contains(c) || in_range.contains(c)), "{label} {op}: shapes not drawn selected were changed: {changed:?} (drawn {drawn:?}, anchored in the text selected {in_range:?})");
    if !editing && op != "type" && !ids_drawn.is_empty() {
        assert_eq!(changed, ids_drawn, "{label} {op}: the operation takes every shape drawn selected (white)");
    }
    if !editing && op == "type" {
        assert!(changed.iter().all(|c| in_range.contains(c)), "{label} {op}: a white selection takes no typing: {changed:?}");
    }
    if editing && op == "type" && changed != ids_drawn {
        let shot = s.screenshot(&format!("k0141-{}-{op}", label.replace(' ', "-")));
        let edited = s.with(|e, _| e.doc_state().and_then(|d| d.box_edit.as_ref().map(|b| b.at)));
        panic!("{label} {op}: the letter went into {changed:?}, not the shape drawn light blue {ids_drawn:?} (the box edited: {edited:?}, body: {:?}); picture {}", k0141_body_text(s).chars().take(40).collect::<String>(), shot.display());
    }
}

/// Runs `path` (from A, B, C put in, nothing selected) and then each of `ops`, each on a document of its own.
fn k0141_paths(paths: &[(&str, fn(&mut Scenario, [u64; 3]))], ops: &[&str]) {
    for (name, path) in paths {
        for op in ops {
            let (mut s, abc) = k0141_abc();
            path(&mut s, abc);
            k0141_check(&mut s, op, name);
        }
    }
}

/// P1: B edited with 「あ」 composing, then a click on A's body (A light blue).
fn k0141_p1(s: &mut Scenario, abc: [u64; 3]) {
    let c = centre_of(s, abc[1]);
    s.double_click(c);
    s.ime_compose("あ"); // i18n-ok: Japanese IME composition fixture (K0141).
    let c = centre_of(s, abc[0]);
    s.double_click(c);
}

/// P2: P1, then a click on A's frame (A white).
fn k0141_p2(s: &mut Scenario, abc: [u64; 3]) {
    k0141_p1(s, abc);
    let e = k0141_frame_point(s, abc[0]);
    s.click(e);
}

/// T02: after P1, every operation acts on what is drawn.
fn k0141_t02() {
    k0141_paths(&[("T02 P1", k0141_p1)], &K0141_ALL_OPS);
}

/// T03: after P2 (the frame), every operation.
fn k0141_t03() {
    k0141_paths(&[("T03 P2", k0141_p2)], &K0141_ALL_OPS);
}

/// T04: Esc from light blue (white), and again (nothing): every operation at each stage; with nothing drawn, no shape is changed.
fn k0141_t04() {
    k0141_paths(
        &[
            ("T04 Esc once", |s, abc| {
                k0141_p1(s, abc);
                s.key("escape");
            }),
            ("T04 Esc twice", |s, abc| {
                k0141_p1(s, abc);
                s.key("escape");
                s.key("escape");
            }),
        ],
        &K0141_ALL_OPS,
    );
}

/// T05 (P4): Tab on a white shape. The document's Tab is recorded, not decided (design 8.1): whatever it does, the drawing and the operations agree.
fn k0141_t05() {
    k0141_paths(
        &[
            ("T05 Tab", |s, abc| {
                k0141_p2(s, abc);
                s.key("tab");
            }),
            ("T05 Tab while editing", |s, abc| {
                k0141_p1(s, abc);
                s.key("tab");
                let at = shape_ats(s).into_iter().find(|(i, _)| *i == abc[0]).expect("A").1;
                let text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
                assert!(text.contains('\t'), "T05: Tab in A's text puts a tab there, as Word does: {text:?}");
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T07 (P6): a drag from the page's empty margin over A and B (the document has no rubber band, design 8.2): what it leaves drawn is what the operations take.
fn k0141_t07() {
    k0141_paths(&[("T07 drag", |s, abc| {
        let (a, b) = (edge_of(s, abc[0]), centre_of(s, abc[1]));
        s.drag((a.0 - 30.0, a.1 - 60.0), (b.0 + 80.0, b.1 + 60.0));
    })], &K0141_SOME_OPS);
}

/// T08 (P7): delete, cut, paste and a new shape, each undone (and the new shape redone): what is drawn after is what the operations take.
fn k0141_t08() {
    k0141_paths(
        &[
            ("T08 delete undone", |s, abc| {
                k0141_p2(s, abc);
                s.key("delete");
                s.key("cmd-z");
            }),
            ("T08 cut undone", |s, abc| {
                k0141_p2(s, abc);
                s.key("cmd-x");
                s.key("cmd-z");
            }),
            ("T08 paste undone", |s, abc| {
                k0141_p2(s, abc);
                s.key("cmd-c");
                s.key("cmd-v");
                s.key("cmd-z");
            }),
            ("T08 a new shape undone and redone", |s, abc| {
                k0141_p2(s, abc);
                add_shape(s, "shape.ellipse");
                s.key("cmd-z");
                s.key("cmd-shift-z");
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T09 (P8, P9): a shape put in while A is selected (A's handles do not stay); A deleted (nothing selected, B and C untouched by the next keys).
fn k0141_t09() {
    k0141_paths(
        &[
            ("T09 a shape put in", |s, abc| {
                k0141_p2(s, abc);
                add_shape(s, "shape.ellipse");
                let drawn: Vec<u64> = k0141_drawn(s).into_iter().map(|d| d.0).collect();
                assert!(!drawn.contains(&abc[0]), "T09: A's handles do not stay after a new shape: {drawn:?}");
            }),
            ("T09 A deleted", |s, abc| {
                k0141_p2(s, abc);
                s.key("delete");
                let drawn = k0141_drawn(s);
                if !drawn.is_empty() {
                    let shot = s.screenshot("k0141-t09-after-delete");
                    panic!("T09: nothing is drawn selected after A is deleted: {drawn:?} (named {:?}); picture {}", k0141_selected(s), shot.display());
                }
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T10 (P10): B edited, then a click or a double click on C's body: C alone is drawn, A and B keep their text.
fn k0141_t10() {
    k0141_paths(
        &[
            ("T10 click on C", |s, abc| {
                let c = centre_of(s, abc[1]);
                s.double_click(c);
                let c = centre_of(s, abc[2]);
                s.double_click(c);
                let drawn: Vec<u64> = k0141_drawn(s).into_iter().map(|d| d.0).collect();
                assert_eq!(drawn, vec![abc[2]], "T10: C alone is drawn selected");
            }),
            ("T10 double click on C", |s, abc| {
                let c = centre_of(s, abc[1]);
                s.double_click(c);
                let c = centre_of(s, abc[2]);
                s.double_click(c);
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T11 (P11): A selected, then a click in the text: nothing drawn, and Delete takes a letter of the text, never a shape.
fn k0141_t11() {
    k0141_paths(&[("T11 a click in the text", |s, abc| {
        k0141_p2(s, abc);
        let (para, _) = s.paragraph(0);
        s.click_text(FlowPos::new(para, 1));
        assert!(k0141_drawn(s).is_empty(), "T11: no handles after a click in the text");
    })], &K0141_SOME_OPS);
}

/// T12 (P12): 「あ」 composing in B, then a click in the text: it is committed into B, nothing is selected, and the keys take no shape.
fn k0141_t12() {
    k0141_paths(&[("T12 composing, then the text", |s, abc| {
        let c = centre_of(s, abc[1]);
        s.double_click(c);
        s.ime_compose("あ"); // i18n-ok: Japanese IME composition fixture (K0141).
        let (para, _) = s.paragraph(0);
        s.click_text(FlowPos::new(para, 1));
        let at = shape_ats(s).into_iter().find(|(i, _)| *i == abc[1]).expect("B").1;
        let text = s.with(|e, _| e.shape_text_body_at(at).map(|b| b.text()).unwrap_or_default());
        assert!(text.contains('あ'), "T12: 「あ」 is committed into B: {text:?}"); // i18n-ok
    })], &K0141_SOME_OPS);
}

/// T13 (P13): a finger's tap and long press on A.
fn k0141_t13() {
    k0141_paths(
        &[
            ("T13 tap", |s, abc| {
                let c = centre_of(s, abc[0]);
                s.finger_tap(c);
            }),
            ("T13 long press", |s, abc| {
                let c = centre_of(s, abc[0]);
                s.finger_long_press(c, 800);
                s.key("escape");
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T14 (P14, P15): A selected, the document saved and read again: nothing is selected (an old name never meets a shape of the file read).
fn k0141_t14() {
    k0141_paths(&[("T14 saved and read again", |s, abc| {
        k0141_p2(s, abc);
        s.save_as("k0141-t14.docx");
        s.reload_saved();
        assert!(k0141_drawn(s).is_empty(), "T14: nothing is drawn selected in the file read again");
    })], &K0141_SOME_OPS);
}

/// T15 (P16): the letters of B selected inside it, then Esc: B white, and Delete takes B, not its letters.
fn k0141_t15() {
    k0141_paths(&[("T15 letters then Esc", |s, abc| {
        let c = centre_of(s, abc[1]);
        s.double_click(c);
        s.key("cmd-a");
        s.key("escape");
        let drawn = k0141_drawn(s);
        assert_eq!(drawn, vec![(abc[1], false)], "T15: B is drawn white");
    })], &K0141_SOME_OPS);
}

/// T16: B moved over half of A: a click where both are takes the one on top, a click on A alone takes A; the operations take what is drawn.
fn k0141_t16() {
    fn overlap(s: &mut Scenario, abc: [u64; 3]) {
        let ats = shape_ats(s);
        let (a, b) = (ats.iter().find(|(i, _)| *i == abc[0]).unwrap().1, ats.iter().find(|(i, _)| *i == abc[1]).unwrap().1);
        let (ao, asz) = s.with(|e, _| e.shape_at(a).map(|sh| (sh.floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y)), (sh.frame.width, sh.frame.height)))).unwrap();
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeGeometry { at: b, size: None, offset: Some((ao.0 + asz.0 / 2, ao.1 + asz.1 / 2)) }], cx);
        });
    }
    k0141_paths(
        &[
            ("T16 where both are", |s, abc| {
                overlap(s, abc);
                let c = centre_of(s, abc[0]);
                let e = edge_of(s, abc[0]);
                let w = c.0 - e.0;
                s.click((c.0 + w / 2.0, c.1 + 4.0));
                s.key("escape");
            }),
            ("T16 A alone", |s, abc| {
                overlap(s, abc);
                let e = edge_of(s, abc[0]);
                s.click(e);
            }),
        ],
        &K0141_SOME_OPS,
    );
}

/// T17: A turned 30 degrees, then clicked and Esc'd: the handles are where it is drawn and the operations take it.
fn k0141_t17() {
    k0141_paths(&[("T17 turned", |s, abc| {
        let at = shape_ats(s).into_iter().find(|(i, _)| *i == abc[0]).unwrap().1;
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeRotation { at, rotation: 30 * 60_000 }], cx);
        });
        let c = centre_of(s, abc[0]);
        s.double_click(c);
        s.key("escape");
        assert_eq!(k0141_selected(s), vec![abc[0]], "T17: the turned A is selected");
    })], &["delete", "cut", "right", "type"]);
}

/// T20, T29: every entry that removes a shape (Delete, Backspace, 切り取り by key, by the menu bar and by the right-click menu, 削除 of the menu bar) takes the shape drawn selected and nothing
/// else; undone, the shape comes back and the next Delete again takes only what is drawn. The MCP tools of the document name what they change themselves (no tool reads the window's
/// selection), so they are the edits of T23 to T26.
fn k0141_t29() {
    for op in ["delete", "backspace", "cut", "menu-delete", "menu-cut", "popup-cut"] {
        let (mut s, abc) = k0141_abc();
        k0141_p2(&mut s, abc);
        for id in ["edit.delete", "edit.cut"] {
            assert!(k0141_menu_enabled(&mut s, id), "T29: {id} of the menu bar can be chosen with a shape selected");
        }
        k0141_check(&mut s, op, "T29");
        s.menu("edit.undo");
        let after_one = ids(&mut s).len();
        if after_one != 3 {
            let undo = s.with(|e, _| e.menus().find_mut("edit.undo").map(|i| i.label.to_string()));
            s.key("cmd-z");
            panic!("T29 {op}: one undo left {after_one} shapes (a second: {}); the undo item said {undo:?}", ids(&mut s).len());
        }
        let drawn: Vec<u64> = k0141_drawn(&mut s).into_iter().map(|d| d.0).collect();
        k0141_check(&mut s, "delete", &format!("T29 {op} undone (drawn {drawn:?})"));
    }
}

/// T21: the user's steps (B edited with 「あ」 composing, A clicked, Esc, Delete) for more kinds of shape: A goes, B stays.
fn k0141_t21() {
    for kind in ["shape.ellipse", "shape.rightArrow", "shape.star5"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        add_shape(&mut s, kind);
        add_shape(&mut s, kind);
        let mut all = ids(&mut s);
        all.sort();
        let (a, b) = (all[0], all[1]);
        let c = centre_of(&mut s, b);
        s.double_click(c);
        s.ime_compose("あ"); // i18n-ok: Japanese IME composition fixture (K0141).
        let c = centre_of(&mut s, a);
        s.double_click(c);
        s.key("escape");
        let drawn = k0141_drawn(&mut s);
        assert_eq!(drawn, vec![(a, false)], "{kind}: A is drawn white");
        s.key("delete");
        assert_eq!(ids(&mut s), vec![b], "{kind}: A went, B stayed");
    }
}

/// Every shape of the document, wherever it is (body, header, cells, text boxes).
fn k0141_every_shape(s: &mut Scenario) -> Vec<u64> {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut out: Vec<u64> = ibis_doc_model::flow_command::all_paragraphs_everywhere(doc)
            .into_iter()
            .flat_map(|p| p.runs.iter().filter_map(|r| if let FlowRunKind::Shape(sh) = &r.kind { Some(sh.id.0) } else { None }))
            .collect();
        out.sort();
        out
    })
}

/// T28: documents Word made (`scripts/corpus/k0141_word_shapes_win.ps1`: three shapes and a text box on one paragraph, one on a later paragraph, one in a table cell, one in the header;
/// `k0132_office_shapes_win.ps1`; a group): each shape drawn on a page is clicked (and Esc'd if its text is edited) and Deleted, on the document as opened: only that shape goes. A shape a click
/// does not select (the header's, while the body is edited) is listed, and the Delete after it takes no shape.
fn k0141_t28() {
    let files = ["test/k0141/word-shapes.docx", "test/k0132/office-shapes.docx", "test/corpus-report/docx/group-nested-probe.docx", "test/corpus-report/docx/shapes-1-lnref-outline.docx"];
    let mut seen = 0;
    for file in files {
        if !crate::shell::scenario::repo_root().join(file).exists() {
            println!("T28: {file} is not in this tree");
            continue;
        }
        seen += 1;
        let mut s = Scenario::open(file);
        s.size(1200.0, 900.0);
        let every = k0141_every_shape(&mut s);
        drop(s);
        for id in every.clone() {
            let mut s = Scenario::open(file);
            s.size(1200.0, 2000.0);
            let on_page = s.with(|e, _| {
                let doc = e.flow().expect("a document");
                crate::flow_layout::pages(doc, &e.resources).pages.iter().any(|p| p.items.iter().any(|it| matches!(it, Item::Shape { shape, .. } if shape.id.0 == id)))
            });
            if !on_page {
                println!("T28 {file}: shape {id} is not drawn on a page of the body (inside another or in a header)");
                continue;
            }
            let c = bare_point_of(&mut s, id);
            s.click(c);
            if s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())) {
                s.key("escape");
            }
            // A shape of a group: the first click selects the group, a second the shape (Word's, K0142).
            if k0141_named(&mut s).len() > 1 {
                s.settle();
                s.click(c);
            }
            let selected = k0141_named(&mut s);
            let before = k0141_every_shape(&mut s);
            s.key("delete");
            let after = k0141_every_shape(&mut s);
            match selected.as_slice() {
                [] => {
                    println!("T28 {file}: shape {id} is not selected by a click");
                    assert_eq!(after, before, "T28 {file}: nothing selected, Delete took no shape");
                }
                [one] if *one == id => {
                    let expect: Vec<u64> = before.iter().copied().filter(|i| *i != id).collect();
                    assert_eq!(after, expect, "T28 {file}: Delete took shape {id} only");
                }
                other => {
                    let shot = s.screenshot("k0141-t28-wrong");
                    let kinds = s.with(|e, _| {
                        let doc = e.flow().expect("a document");
                        let pages = crate::flow_layout::pages(doc, &e.resources);
                        pages.pages[0].items.iter().filter_map(|it| match it { Item::Shape { shape, x, y, w, h } => Some(format!("{} {:?} at {x},{y} {w}x{h}", shape.id.0, std::mem::discriminant(&shape.kind))), _ => None }).collect::<Vec<_>>()
                    });
                    panic!("T28 {file}: a click on shape {id} ({c:?}) selected {other:?}; shapes {kinds:#?}; picture {}", shot.display())
                }
            }
        }
    }
    if seen == 0 {
        println!("T28: none of the documents Word made is in this tree (scripts/corpus/k0141_word_shapes_win.ps1 makes one)");
    }
}

/// T30: in the reading mode, read only (`--read-only`) and a window only for viewing (`?view=1`), a shape clicked and Esc'd is not removed by Delete, Backspace or 切り取り; back to editing, Delete
/// removes the shape drawn selected.
fn k0141_t30() {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            crate::shell::embed::set_embed_options(false, false, false, true, true);
        }
    }
    // (A window only for viewing, `?view=1`, is the browser's: there the editor is made read-only from it (`BaseEditor::new`), which is the first way.)
    for way in ["read-only", "reading mode"] {
        let _back = Back;
        // A window only for viewing is one from its start (`?view=1`): it is opened so, on a document that has shapes already.
        let mut s = if way == "view only" {
            let file = "test/k0132/office-shapes.docx";
            if !crate::shell::scenario::repo_root().join(file).exists() {
                println!("T30 view only: {file} is not in this tree");
                continue;
            }
            crate::shell::embed::set_embed_options(false, false, true, true, true);
            Scenario::open(file)
        } else {
            Scenario::open(SAMPLE)
        };
        s.size(1200.0, 900.0);
        if way != "view only" {
            add_shape(&mut s, "shape.rect");
            add_shape(&mut s, "shape.rect");
        }
        let mut all = ids(&mut s);
        all.sort();
        let a = all[0];
        let n = all.len();
        let c = centre_of(&mut s, a);
        let set = |s: &mut Scenario, on: bool| match way {
            "read-only" => s.update(|e, _, cx| {
                e.read_only = on;
                cx.notify();
            }),
            "reading mode" => s.update(|e, w, cx| e.set_document_view_mode(if on { ibis_doc_model::DocumentViewMode::Reading } else { ibis_doc_model::DocumentViewMode::Print }, w, cx)),
            _ => crate::shell::embed::set_embed_options(false, false, on, true, true),
        };
        set(&mut s, true);
        s.settle();
        for key in ["delete", "backspace", "cmd-x"] {
            s.click(c);
            if s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())) {
                s.key("escape");
            }
            s.key(key);
            let state = s.with(|e, _| (e.is_read_only(), e.is_uneditable(), crate::shell::embed::is_view_only(), k0141_named_of(e)));
            assert_eq!(ids(&mut s).len(), n, "T30 {way} {key}: no shape is removed (read only {}, uneditable {}, view only {}, named {:?})", state.0, state.1, state.2, state.3);
        }
        if way == "view only" {
            continue;
        }
        set(&mut s, false);
        s.settle();
        let c = centre_of(&mut s, a);
        s.click(c);
        if s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())) {
            s.key("escape");
        }
        assert_eq!(k0141_selected(&mut s), vec![a], "T30 {way}: back to editing, A is selected");
        s.key("delete");
        let mut left = ids(&mut s);
        left.sort();
        assert_eq!(left, all[1..].to_vec(), "T30 {way}: back to editing, Delete removes A");
    }
}

/// K0142 (commander 12-05): 前面へ・背面へ・1 つ前へ・1 つ後ろへ act on the shape that is selected (white handles), of every kind, as on the sheet and the slide; nothing else changes, one undo
/// puts it back, and with nothing selected (a caret beside a shape, or after Esc, Esc) they change nothing. (They acted on a floating picture at the caret only: a shape was never restacked.)
fn k0142_front_and_back() {
    let (mut s, abc) = k0141_abc();
    let z = |s: &mut Scenario| -> Vec<u32> {
        let looks = k0141_looks(s);
        abc.iter().map(|id| looks[id].z).collect()
    };
    let rank = |z: &[u32]| -> Vec<usize> {
        let mut order: Vec<usize> = (0..3).collect();
        order.sort_by_key(|&i| z[i]);
        order
    };
    let start = z(&mut s);
    assert_eq!(rank(&start), vec![0, 1, 2], "setup: A under B under C ({start:?})");
    let others_same = |s: &mut Scenario, before: &std::collections::BTreeMap<u64, K0141Look>, label: &str| {
        let after = k0141_looks(s);
        for (id, look) in before {
            let a = &after[id];
            assert!(a.offset == look.offset && a.size == look.size && a.rotation == look.rotation && a.text == look.text && a.anchor == look.anchor, "{label}: shape {id} changed other than its order");
        }
    };
    let cases: [(&str, usize, [usize; 3]); 4] = [
        ("arrange.bring-to-front", 0, [1, 2, 0]),
        ("arrange.send-to-back", 2, [2, 0, 1]),
        ("arrange.bring-forward", 0, [1, 0, 2]),
        ("arrange.send-backward", 2, [0, 2, 1]),
    ];
    for (id, who, want) in cases {
        let c = centre_of(&mut s, abc[who]);
        s.double_click(c);
        s.key("escape");
        assert_eq!(k0141_named(&mut s), vec![abc[who]], "{id}: the shape is selected (white)");
        assert!(k0141_menu_enabled(&mut s, id), "{id}: on with a shape selected");
        let before = k0141_looks(&mut s);
        s.menu(id);
        s.settle();
        let now = z(&mut s);
        assert_eq!(rank(&now), want.to_vec(), "{id} on {}: the order from bottom ({now:?})", ["A", "B", "C"][who]);
        others_same(&mut s, &before, id);
        s.menu("edit.undo");
        s.settle();
        assert_eq!(z(&mut s), start, "{id}: one undo puts the order back");
    }
    // Nothing selected: a caret beside A's anchor, and Esc, Esc after selecting A.
    let (para, _) = s.paragraph(0);
    s.click_text(FlowPos::new(para, 1));
    for id in ["arrange.bring-to-front", "arrange.send-to-back"] {
        if k0141_menu_enabled(&mut s, id) {
            s.menu(id);
            s.settle();
        }
        assert_eq!(z(&mut s), start, "{id} with a caret in the text: nothing changes");
    }
    let c = centre_of(&mut s, abc[0]);
    s.double_click(c);
    s.key("escape");
    s.key("escape");
    if k0141_menu_enabled(&mut s, "arrange.bring-to-front") {
        s.menu("arrange.bring-to-front");
        s.settle();
    }
    assert_eq!(z(&mut s), start, "bring-to-front after Esc, Esc: nothing changes");
}

/// K0132 T33 (Windows, the real window, 2026-12-06): a rectangle of a document of the Office 2013 theme (accent 1 4472C4), given "ab", cut or copied and pasted in the same
/// document, is the same shape: the same fill and line (they came back as the clipboard's blank theme's, 156082) and the same letters (they came back in Aptos).
fn t33_paste_keeps_the_look() {
    for cut in [true, false] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200.0, 900.0);
        add_shape(&mut s, "shape.rect");
        let shape = ids(&mut s)[0];
        let c = centre_of(&mut s, shape);
        s.double_click(c);
        s.type_text("ab");
        s.key("escape");
        let kinds = |s: &mut Scenario| s.with(|e, _| {
            let doc = e.flow().expect("a document");
            let mut out = Vec::new();
            for b in &doc.body {
                if let ibis_doc_model::Block::Paragraph(p) = b {
                    for r in &p.runs {
                        if let FlowRunKind::Shape(sh) = &r.kind {
                            out.push(format!("{:?}", sh.kind));
                        }
                    }
                }
            }
            out
        });
        let before = kinds(&mut s);
        assert_eq!(before.len(), 1);
        assert!(before[0].contains("Rgb(4485828)"), "the fill is the document's accent 1 (4472C4): {}", before[0]);
        s.key(if cut { "cmd-x" } else { "cmd-c" });
        let (id, _) = s.paragraph(0);
        s.click_text(FlowPos::new(id, 3));
        s.key("cmd-v");
        let after = kinds(&mut s);
        assert_eq!(after.len(), if cut { 1 } else { 2 }, "cut={cut}: the shapes");
        for k in &after {
            assert_eq!(k, &before[0], "cut={cut}: the pasted shape is the one copied (fill, line, letters)");
        }
    }
}

/// T33 (the coordinator, 2026-12-06): a shape whose letters are in the theme's font (runs with no typeface of their own, `+mn-lt` on the clipboard), copied in a
/// document of the Office 2013 theme and pasted in a new document, sheet or slide (another theme), keeps no typeface of its own: its letters follow the theme of the file
/// pasted in (Office's paste, Use Destination Theme), not Aptos written in the runs (the clipboard read back as a blank presentation's).
fn t33b_other_file_theme_font() {
    for to in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200.0, 900.0);
        add_shape(&mut s, "shape.rect");
        let shape = ids(&mut s)[0];
        let c = centre_of(&mut s, shape);
        s.double_click(c);
        s.type_text("ab");
        s.key("escape");
        let fonts = |body: &ibis_doc_model::TextBody| {
            let mut out = vec![("body".to_string(), body.style.font.clone(), body.style.fallback_font.clone())];
            for p in &body.paragraphs {
                for r in &p.runs {
                    out.push((r.text.clone(), r.style.font.clone(), r.style.fallback_font.clone()));
                }
            }
            out
        };
        let at = shape_ats(&mut s)[0].1;
        let before = s.with(|e, _| fonts(&e.shape_text_body_at(at).expect("the shape's text")));
        assert!(before.iter().all(|(_, f, b)| f.is_none() && b.is_none()), "the letters are in the theme's font: {before:?}");
        s.key("cmd-c");
        s.update(|e, w, cx| {
            e.new_file(to, w, cx);
            e.zoom = Some(1.);
        });
        s.settle();
        if to == ibis_formats::Kind::Document {
            let (id, _) = s.paragraph(0);
            s.click_text(FlowPos::new(id, 0));
        }
        s.key("cmd-v");
        let after = s.with(|e, _| {
            if e.flow().is_some() {
                let doc = e.flow().expect("a document");
                let mut found = None;
                for b in &doc.body {
                    if let ibis_doc_model::Block::Paragraph(p) = b {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(sh) = &r.kind {
                                found = sh.text_body().map(fonts);
                            }
                        }
                    }
                }
                found.expect("a pasted shape")
            } else {
                fonts(e.slide().shapes.last().and_then(|sh| sh.text_body()).expect("a pasted shape"))
            }
        });
        assert_eq!(after, before, "to {to:?}: the pasted letters follow the theme of the file pasted in (no typeface of their own)");
    }
}

/// T33 (the coordinator, 2026-12-06): a shape filled with the theme's accent 1 (`a:schemeClr` on the clipboard), copied on a sheet of the Office 2023 theme (accent 1
/// 156082) and pasted in a document of the Office 2013 theme (accent 1 4472C4), is filled with the document's accent 1, as Office pastes by default (Use Destination
/// Theme); its line (accent 1, shade 15 %) follows too.
fn t33c_other_file_theme_colours() {
    use crate::shell::shape_items::new_shape;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.update(|e, _, cx| {
        e.zoom = Some(1.);
        let shape = new_shape(e.document.ids().new_shape_id(), "rect", ibis_doc_model::EmuRect::new(1_000_000, 1_000_000, 2_400_000, 800_000), &crate::shell::format::theme_ten(e));
        let at = e.slide().shapes.len();
        e.run(vec![ibis_doc_model::Command::InsertShape { slide: e.current_slide, shapes: vec![(at, shape)] }], cx);
        e.set_selection(vec![e.slide().shapes[at].id]);
    });
    s.settle();
    let fill = |kind: &ShapeKind| match kind {
        ShapeKind::Auto(a) => match &a.fill {
            ibis_doc_model::Fill::Solid(c) => (c.rgb, a.stroke.as_ref().map(|st| st.color.rgb)),
            other => panic!("a solid fill: {other:?}"),
        },
        other => panic!("an auto shape: {other:?}"),
    };
    let copied = s.with(|e, _| fill(&e.slide().shapes.last().expect("the shape").kind));
    assert_eq!(copied.0, ibis_doc_model::Rgb(0x156082), "the sheet's accent 1");
    s.key("cmd-c");
    let path = crate::shell::scenario::repo_root().join("test/editing/docx-report.docx");
    let loaded = crate::shell::read_file::read_file(&path).expect("the document");
    s.update(|e, w, cx| e.load(loaded.presentation, "docx-report.docx".into(), w, cx));
    s.settle();
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.key("cmd-v");
    let pasted = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut found = None;
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Shape(sh) = &r.kind {
                        found = Some(fill(&sh.kind));
                    }
                }
            }
        }
        found.expect("a pasted shape")
    });
    assert_eq!(pasted.0, ibis_doc_model::Rgb(0x4472c4), "the pasted shape is filled with the document's accent 1");
    assert_ne!(pasted.1, copied.1, "its line follows the document's theme too");
}

/// K0408 V08: a floating shape selected, and a picture in the line of text, deleted while the changes are recorded: each stays, marked deleted, in the file and read again; accepted it goes,
/// rejected it is back. Deleted again it stays so. (Not recorded, it goes at once: `t1_delete_removes_the_selected_shape`.)
fn k0408_no_group() {
    // Of each shape and picture: is it marked deleted.
    fn state(s: &mut Scenario) -> Vec<bool> {
        let doc = s.document();
        let runs = ibis_doc_model::flow_command::all_paragraphs(&doc).into_iter().flat_map(|p| &p.runs);
        runs.filter(|r| matches!(r.kind, FlowRunKind::Shape(_) | FlowRunKind::Picture { .. })).map(|r| r.revision.as_ref().is_some_and(|v| v.kind.is_delete())).collect()
    }
    for picture in [false, true] {
        for key in ["delete", "backspace", "cmd-x"] {
            for accept in [true, false] {
                let what = format!("picture {picture} {key} accept {accept}");
                let mut s = Scenario::open(SAMPLE);
                s.size(1200.0, 900.0);
                let (id, _) = s.paragraph(0);
                let before = state(&mut s);
                assert!(before.is_empty(), "{what}: {before:?}");
                let mut pick: Box<dyn FnMut(&mut Scenario)> = if picture {
                    let png = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/editing/picture-120x60.png")).unwrap();
                    s.click_text(FlowPos::new(id, 2));
                    s.update(|e, _, cx| e.doc_insert_picture(png, ibis_doc_model::MediaFormat::Png, cx));
                    Box::new(move |s| {
                        s.update(|e, _, cx| {
                            e.set_caret(FlowPos::new(id, 2), false, cx);
                            e.set_caret(FlowPos::new(id, 3), true, cx);
                        })
                    })
                } else {
                    add_shape(&mut s, "shape.rect");
                    let shape = ids(&mut s)[0];
                    Box::new(move |s| select(s, shape))
                };
                assert_eq!(state(&mut s), [false], "{what}");
                s.menu("docx.track.record");
                pick(&mut s);
                s.key(key);
                assert_eq!(state(&mut s), [true], "{what}: marked");
                pick(&mut s);
                s.key("delete");
                assert_eq!(state(&mut s), [true], "{what}: deleted again");
                s.save_as("k0408-alone.docx");
                s.reload_saved();
                assert_eq!(state(&mut s), [true], "{what}: read again");
                s.menu(if accept { "docx.track.accept-all" } else { "docx.track.reject-all" });
                assert_eq!(state(&mut s), if accept { vec![] } else { vec![false] }, "{what}");
            }
        }
    }
}
