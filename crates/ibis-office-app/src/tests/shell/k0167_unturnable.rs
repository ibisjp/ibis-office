// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0167 (design: `tasks/doc/test-design/K0167-no-rotation-handle-for-charts.md`; the numbers are that document's): what Office does not turn (measured on Windows, section 7) has no rotation
//! handle, no rotate menu and no group handle, and a mixed selection turns only what turns. D1, D2 and D3 are taken as the recommended A until the user decides.

use crate::shell::scenario::Scenario;
use crate::shell::shape_items::{can_turn, group_can_turn};
use ibis_doc_model::{ShapeKind, ShapeId};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0167_t4_t7_a_table_has_no_rotation_handle_and_a_group_with_it_does_not_turn", t4_t7),
        ("shell::k0167_t9_the_size_and_place_panels_rotation_does_not_turn_a_table", t9_panel),
        ("shell::k0167_t11_a_selection_of_a_shape_and_a_table_turns_only_the_shape", t11),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// A new slide with a table on it; returns the ids of (a shape that turns, the table).
fn slide_with_table(s: &mut Scenario) -> (ShapeId, ShapeId) {
    s.update(|e, window, cx| e.new_file(ibis_formats::Kind::Presentation, window, cx));
    s.settle();
    s.update(|e, window, cx| e.insert_slide_table_with(2, 2, None, window, cx));
    s.settle();
    s.with(|e, _| {
        let shapes = &e.slide().shapes;
        let table = shapes.iter().find(|x| matches!(x.kind, ShapeKind::Table(_))).map(|x| x.id).expect("the table");
        let other = shapes.iter().find(|x| can_turn(&x.kind)).map(|x| x.id).expect("a shape that turns on the slide");
        (other, table)
    })
}

/// T4, T7: a table of a slide has no rotation handle (Office: none, the menu grey); a group with it does not turn, a group of the shapes that turn does.
fn t4_t7() {
    let mut s = Scenario::start_view();
    let (other, table) = slide_with_table(&mut s);
    s.with(move |e, _| {
        let kind = |id: ShapeId| e.slide().shapes.iter().find(|x| x.id == id).map(|x| x.kind.clone()).unwrap();
        let (a, t) = (kind(other), kind(table));
        assert!(can_turn(&a), "the shape turns");
        assert!(!can_turn(&t), "a table has no rotation handle");
        assert!(t.is_unturnable() && !a.is_unturnable());
        assert!(group_can_turn([&a, &a]), "a group of shapes that turn turns");
        assert!(!group_can_turn([&a, &t]), "a group with a table in it does not turn (Office: PowerPoint cannot even group them; Excel and Word do not turn it)");
        assert!(!group_can_turn([&t, &t]));
    });
}

/// T11 (and T9's menu entry): shape and table selected together: the rotate menu is on, the shape turns 90 degrees and the table stays; the table alone: no menu, nothing turns.
fn t11() {
    let mut s = Scenario::start_view();
    let (other, table) = slide_with_table(&mut s);
    let rotation = |s: &mut Scenario, id: ShapeId| s.with(move |e, _| e.slide().shapes.iter().find(|x| x.id == id).map(|x| x.rotation).unwrap());
    s.update(move |e, _, _| e.set_selection(vec![table]));
    assert!(!s.with(|e, _| e.can_rotate_selection()), "a table alone: the rotate menu is grey");
    s.update(|e, _, cx| e.rotate_selected(90, cx));
    assert_eq!((rotation(&mut s, table), rotation(&mut s, other)), (0, 0), "a table alone: nothing turns");
    s.update(move |e, _, _| e.set_selection(vec![other, table]));
    assert!(s.with(|e, _| e.can_rotate_selection()), "with a shape that turns the menu is on");
    s.update(|e, _, cx| e.rotate_selected(90, cx));
    assert_eq!((rotation(&mut s, other), rotation(&mut s, table)), (5_400_000, 0), "only the shape turns");
}

/// T9 (the panel's rotation field, D1's A): the 図形の書式設定 panel's rotation, typed and applied, turns a shape and leaves a table at 0 (the field is grey for it).
fn t9_panel() {
    let mut s = Scenario::start_view();
    let (other, table) = slide_with_table(&mut s);
    let rotation = |s: &mut Scenario, id: ShapeId| s.with(move |e, _| e.slide().shapes.iter().find(|x| x.id == id).map(|x| x.rotation).unwrap());
    for (id, want) in [(table, 0), (other, 1_800_000)] {
        s.update(move |e, w, cx| { e.set_selection(vec![id]); e.open_frame_panel(w, cx); });
        let field = s.with(|e, _| e.shape_edit.frame_panel.as_ref().expect("the panel").fields[2].clone());
        s.update(move |_, w, cx| field.update(cx, |f, cx| f.set_value("30", w, cx)));
        s.update(|e, w, cx| e.apply_frame_panel(w, cx));
        assert_eq!(rotation(&mut s, id), want, "the rotation typed in the panel");
    }
}
