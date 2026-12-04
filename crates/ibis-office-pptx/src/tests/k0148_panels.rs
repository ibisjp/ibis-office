// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17, the sidebar panes of the presentation screen on `DocumentValue`s (`document_values.rs`): for each pane (a) changing the value changes the document, (b) one undo gives it back (one
//! operation, one step), (c) the value read follows the document (after the undo, a redo, another selection). One test for each value; R21 of `tests/binding_item17_rule.rs` counts the panes that
//! still edit the document by themselves.
use crate::document_values::*;
use crate::shell::document_values::*;
use crate::ext::*;
use crate::shell::scenario::Scenario;

const PLAN: &str = "test/editing/pptx-plan.pptx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::k0148_properties_pane_value", properties),
        ("pptx::k0148_size_pane_first_slide_number", first_slide_number),
        ("pptx::k0148_accessibility_pane_decorative", decorative),
        ("pptx::k0148_compatibility_pane_mending", compatibility),
        ("pptx::k0148_reading_order_pane_position", reading_order),
        ("pptx::k0148_show_pane_properties", show_properties),
        ("pptx::k0148_timing_pane_transition", transition),
        ("pptx::k0148_math_pane_inline_formula", math_inline),
        ("pptx::k0148_inspect_pane_removals", inspect_removals),
        ("pptx::k0148_chart_pane_shape_kind", shape_kind),
        ("pptx::k0148_selection_pane_hidden_name_position", selection_pane),
    ]
}

/// The 文書のプロパティ pane: the properties and the embedded fonts.
fn properties() {
    let mut s = Scenario::open(PLAN);
    let before = s.with(|e, _| DOCUMENT_PROPERTIES.get(e));
    let steps = s.with(|e, _| e.document.undo_len());
    // (a) a change changes the document, in one step.
    s.update(|e, _, cx| {
        let mut properties = before.clone();
        properties.title = Some("K0148 title".into());
        properties.company = Some("ibis".into());
        DOCUMENT_PROPERTIES.set(e, properties, cx);
    });
    assert_eq!(s.with(|e, _| e.presentation().properties.title.clone()), Some("K0148 title".into()), "(a) the document has the title");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) two fields changed together are one step");
    // (b) one undo gives it back.
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| DOCUMENT_PROPERTIES.get(e)), before, "(b) one undo gives the properties back");
    // (c) the value read follows the document: the redo brings the title back.
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| DOCUMENT_PROPERTIES.get(e).title), Some("K0148 title".into()), "(c) the value follows a redo");
    // The same through a binding (what a field is given).
    let weak = s.update(|_, _, cx| cx.weak_entity());
    let binding = DOCUMENT_PROPERTIES.binding(&weak);
    s.with_app(|app| {
        let mut properties = binding.get(app);
        assert_eq!(properties.title.as_deref(), Some("K0148 title"));
        properties.title = Some("by binding".into());
        binding.set(properties, app);
    });
    assert_eq!(s.with(|e, _| e.presentation().properties.title.clone()), Some("by binding".into()), "(a) a change through the binding changes the document");
    // The embedded fonts.
    let none = s.with(|e, _| EMBEDDED_FONTS.get(e));
    s.update(|e, _, cx| EMBEDDED_FONTS.set(e, Vec::new(), cx));
    assert_eq!(s.with(|e, _| EMBEDDED_FONTS.get(e)), none, "no fonts embedded stays so");
}

/// The スライドのサイズ pane's first slide number.
fn first_slide_number() {
    use crate::shell::document_values::FIRST_SLIDE_NUMBER;
    let mut s = Scenario::open(PLAN);
    let before = s.with(|e, _| FIRST_SLIDE_NUMBER.get(e));
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| FIRST_SLIDE_NUMBER.set(e, before + 6, cx));
    assert_eq!(s.with(|e, _| e.presentation().first_slide_number), before + 6, "(a) the document has the number");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| FIRST_SLIDE_NUMBER.get(e)), before, "(b) one undo gives it back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| FIRST_SLIDE_NUMBER.get(e)), before + 6, "(c) the value follows a redo");
}

/// The アクセシビリティ and 読み上げ順序 panes' decorative mark of a shape: a value of its own for each shape.
fn decorative() {
    let mut s = Scenario::open(PLAN);
    let (slide, first, second) = s.with(|e, _| {
        let slide = e.slide();
        (slide.id, slide.shapes[0].id, slide.shapes[1].id)
    });
    let steps = s.with(|e, _| e.document.undo_len());
    assert!(!s.with(|e, _| SHAPE_DECORATIVE.get(e, &(slide, first))), "not decorative at first");
    s.update(|e, _, cx| SHAPE_DECORATIVE.set(e, &(slide, first), true, cx));
    assert!(s.with(|e, _| e.slide().decorative_shapes.contains(&first)), "(a) the slide has the mark");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    // (c) another shape's value is its own.
    assert!(!s.with(|e, _| SHAPE_DECORATIVE.get(e, &(slide, second))), "(c) the other shape is not marked");
    s.key("cmd-z");
    assert!(!s.with(|e, _| SHAPE_DECORATIVE.get(e, &(slide, first))), "(b) one undo takes the mark off");
    s.key("cmd-shift-z");
    assert!(s.with(|e, _| SHAPE_DECORATIVE.get(e, &(slide, first))), "(c) the value follows a redo");
}

/// The 互換性 and 検査 panes' mending: a slide put in place of the one it was, and shapes taken out.
fn compatibility() {
    let mut s = Scenario::open(PLAN);
    let (slide_id, count) = s.with(|e, _| (e.slide().id, e.slide().shapes.len()));
    let steps = s.with(|e, _| e.document.undo_len());
    // (a) a slide put in place: its hidden flag changes in the document, in one step.
    s.update(|e, _, cx| {
        let mut slide = e.slide().clone();
        slide.hidden = true;
        REPLACE_SLIDE.run(e, slide, cx);
    });
    assert!(s.with(|e, _| e.presentation().slide(slide_id).is_some_and(|slide| slide.hidden)), "(a) the slide is hidden");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert!(s.with(|e, _| e.presentation().slide(slide_id).is_some_and(|slide| !slide.hidden)), "(b) one undo shows it again");
    // A shape taken out, and given back by one undo.
    let shape = s.with(|e, _| e.slide().shapes[0].id);
    s.update(|e, _, cx| DELETE_SHAPES.run(e, (slide_id, vec![shape]), cx));
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), count - 1, "(a) the shape is gone");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), count, "(b) one undo gives it back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), count - 1, "(c) the slide follows a redo");
}

/// The 読み上げ順序 pane: where a shape is in the slide's order (the order it is read in and stacked in). A move is one step, one undo gives the order back, and the order is what the file keeps (the
/// z order, the `spTree` order) after a save and an open.
fn reading_order() {
    let mut s = Scenario::open(PLAN);
    // A slide with at least three shapes.
    let page = s.with(|e, _| e.presentation().slides.iter().position(|slide| slide.shapes.len() >= 3)).expect("a slide with three shapes") + 1;
    s.page(page);
    let (slide, shapes) = s.with(|e, _| (e.slide().id, e.slide().shapes.iter().map(|sh| sh.id).collect::<Vec<_>>()));
    assert!(shapes.len() >= 3, "the slide has shapes to order");
    let (first, last) = (shapes[0], *shapes.last().unwrap());
    let steps = s.with(|e, _| e.document.undo_len());
    assert_eq!(s.with(|e, _| SHAPE_POSITION.get(e, &(slide, first))), Some(0));
    // (a) the first shape goes to the end, in one step.
    s.update(|e, _, cx| SHAPE_POSITION.set(e, &(slide, first), Some(shapes.len() - 1), cx));
    let order = |s: &mut Scenario| s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect::<Vec<_>>());
    let moved = order(&mut s);
    assert_eq!(*moved.last().unwrap(), first, "(a) the shape is last");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    // (c) the others read one place earlier: a value follows the document.
    assert_eq!(s.with(|e, _| SHAPE_POSITION.get(e, &(slide, last))), Some(shapes.len() - 2), "(c) the shape that was last is one place earlier");
    // The order is kept by a save and an open (the z order of the file).
    // (The ids are numbered again when a file is opened, so the order is compared by the shapes' frames.)
    let names = |shapes: &[ibis_doc_model::Shape]| shapes.iter().map(|sh| format!("{:?}", sh.frame)).collect::<Vec<_>>();
    let moved_names = s.with(|e, _| names(&e.slide().shapes));
    let path = s.save_as("k0148-order.pptx");
    let reopened = ibis_formats::read(&std::fs::read(&path).unwrap()).unwrap();
    let kept = names(&reopened.slides[page - 1].shapes);
    assert_eq!(kept, moved_names, "the order is the same after a save and an open");
    // (b) one undo gives the order back.
    s.key("cmd-z");
    assert_eq!(order(&mut s), shapes, "(b) one undo gives the order back");
    let original_names = s.with(|e, _| names(&e.slide().shapes));
    let path = s.save_as("k0148-order-back.pptx");
    let reopened = ibis_formats::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(names(&reopened.slides[page - 1].shapes), original_names, "and so does the file");
    assert_ne!(original_names, moved_names, "(the moved order was not the original one)");
    // 自動整列: all moves are one step.
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| REORDER_SHAPES.run(e, (slide, vec![(last, 0), (first, 1)]), cx));
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) the moves of an automatic order are one step");
    s.key("cmd-z");
    assert_eq!(order(&mut s), shapes, "(b) one undo gives the whole order back");
}

/// The スライド ショー pane: how the show runs.
fn show_properties() {
    let mut s = Scenario::open(PLAN);
    let before = s.with(|e, _| SHOW_PROPERTIES.get(e));
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| {
        let mut properties = before.clone();
        properties.show_narration = !properties.show_narration;
        properties.use_timings = !properties.use_timings;
        SHOW_PROPERTIES.set(e, properties, cx);
    });
    assert_eq!(s.with(|e, _| e.presentation().show_properties.show_narration), !before.show_narration, "(a) the document has it");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) two fields are one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| SHOW_PROPERTIES.get(e)), before, "(b) one undo gives it back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| SHOW_PROPERTIES.get(e).show_narration), !before.show_narration, "(c) the value follows a redo");
}

/// The 画面切り替えのタイミング pane: a slide's transition, the value of its own for each slide.
fn transition() {
    let mut s = Scenario::open(PLAN);
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|slide| slide.id).collect());
    assert!(ids.len() >= 2, "the plan has two slides");
    let (one, two) = (ids[0], ids[1]);
    let before_two = s.with(|e, _| SLIDE_TRANSITION.get(e, &two));
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| {
        let mut transition = SLIDE_TRANSITION.get(e, &one).unwrap_or_else(|| ibis_doc_model::Transition::new(""));
        transition.duration = 2500;
        SLIDE_TRANSITION.set(e, &one, Some(transition), cx);
    });
    assert_eq!(s.with(|e, _| SLIDE_TRANSITION.get(e, &one).map(|t| t.duration)), Some(2500), "(a) the slide has the time");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    assert_eq!(s.with(|e, _| SLIDE_TRANSITION.get(e, &two)), before_two, "(c) another slide's transition is its own");
    s.key("cmd-z");
    assert_ne!(s.with(|e, _| SLIDE_TRANSITION.get(e, &one).map(|t| t.duration)), Some(2500), "(b) one undo takes it away");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| SLIDE_TRANSITION.get(e, &one).map(|t| t.duration)), Some(2500), "(c) the value follows a redo");
}

/// The 数式 pane's formula in the line of the selected shape's text: the text body is the value; one step, one undo gives the text back, the value follows.
fn math_inline() {
    let mut s = Scenario::open(PLAN);
    let (slide, shape) = s.with(|e, _| {
        let found = e.slide().shapes.iter().find(|sh| sh.text_body().is_some()).map(|sh| sh.id).expect("a shape with text");
        (e.slide().id, found)
    });
    let key = (slide, shape);
    let before = s.with(|e, _| SHAPE_TEXT_BODY.get(e, &key)).expect("the text");
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| {
        e.set_selection(vec![shape]);
        assert_eq!(e.insert_pptx_math_inline("x^2", cx), Some(shape));
    });
    let after = s.with(|e, _| SHAPE_TEXT_BODY.get(e, &key)).expect("the text");
    assert_ne!(after, before, "(a) the shape's text has the formula");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| SHAPE_TEXT_BODY.get(e, &key)), Some(before), "(b) one undo gives the text back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| SHAPE_TEXT_BODY.get(e, &key)), Some(after), "(c) the value follows a redo");
}

/// The 検査 pane's removals: each is one step, one undo gives everything back, and what the pane inspects afterwards is what the document is.
fn inspect_removals() {
    use crate::shell::editor::BaseEditor;
    let mut s = Scenario::open(PLAN);
    // Notes on two slides to remove.
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|slide| slide.id).collect());
    s.update(|e, _, cx| {
        e.run(vec![ibis_doc_model::Command::SetNotes { slide: ids[0], notes: "a note".into() }, ibis_doc_model::Command::SetNotes { slide: ids[1], notes: "another".into() }], cx);
    });
    let notes = |e: &BaseEditor| e.presentation().slides.iter().filter(|slide| !slide.notes.trim().is_empty()).count();
    assert_eq!(s.with(|e, _| notes(e)), 2);
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| e.inspect_remove_all_notes(cx));
    assert_eq!(s.with(|e, _| notes(e)), 0, "(a) the notes are gone");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) the notes of two slides are one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| notes(e)), 2, "(b) one undo gives all the notes back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| notes(e)), 0, "(c) the document follows a redo");
    // The properties.
    s.update(|e, _, cx| {
        let mut properties = DOCUMENT_PROPERTIES.get(e);
        properties.title = Some("to remove".into());
        DOCUMENT_PROPERTIES.set(e, properties, cx);
    });
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| e.inspect_remove_all_properties(cx));
    assert_eq!(s.with(|e, _| DOCUMENT_PROPERTIES.get(e)), Default::default(), "(a) the properties are gone");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| DOCUMENT_PROPERTIES.get(e).title), Some("to remove".into()), "(b) one undo gives them back");
    // Hidden slides: with one hidden, the other slides stay and the hidden one goes, in one step.
    s.update(|e, _, cx| {
        let mut slide = e.presentation().slides[1].clone();
        slide.hidden = true;
        REPLACE_SLIDE.run(e, slide, cx);
    });
    let count = s.with(|e, _| e.presentation().slides.len());
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|e, _, cx| e.inspect_remove_all_hidden_slides(cx));
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), count - 1, "(a) the hidden slide is gone");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), count, "(b) one undo gives the slide back");
}

/// The グラフ pane changes what a shape is (its kind): a value for each shape; one step, one undo, another shape's own.
fn shape_kind() {
    let mut s = Scenario::open(PLAN);
    let page = s.with(|e, _| e.presentation().slides.iter().position(|slide| slide.shapes.len() >= 2)).expect("a slide with two shapes") + 1;
    s.page(page);
    let (slide, first, second) = s.with(|e, _| (e.slide().id, e.slide().shapes[0].id, e.slide().shapes[1].id));
    let (kind_first, kind_second) = s.with(|e, _| (SHAPE_KIND.get(e, &(slide, first)), SHAPE_KIND.get(e, &(slide, second))));
    let steps = s.with(|e, _| e.document.undo_len());
    // The first shape takes the kind of the second.
    s.update(|e, _, cx| SHAPE_KIND.set(e, &(slide, first), kind_second.clone(), cx));
    assert_eq!(s.with(|e, _| SHAPE_KIND.get(e, &(slide, first))), kind_second, "(a) the shape has the kind");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    assert_eq!(s.with(|e, _| SHAPE_KIND.get(e, &(slide, second))), kind_second, "(c) the other shape is as it was");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| SHAPE_KIND.get(e, &(slide, first))), kind_first, "(b) one undo gives the kind back");
}

/// The 選択 pane: the eye, the name and the place of a shape, each a value of its own for each shape.
fn selection_pane() {
    let mut s = Scenario::open(PLAN);
    let page = s.with(|e, _| e.presentation().slides.iter().position(|slide| slide.shapes.len() >= 3)).expect("a slide with three shapes") + 1;
    s.page(page);
    let (slide, first, second) = s.with(|e, _| (e.slide().id, e.slide().shapes[0].id, e.slide().shapes[1].id));
    let steps = s.with(|e, _| e.document.undo_len());
    // The eye.
    assert!(!s.with(|e, _| SHAPE_HIDDEN.get(e, &(slide, first))));
    s.update(|e, _, cx| e.set_shape_hidden(first, true, cx));
    assert!(s.with(|e, _| SHAPE_HIDDEN.get(e, &(slide, first))), "(a) the shape is hidden");
    assert!(!s.with(|e, _| SHAPE_HIDDEN.get(e, &(slide, second))), "(c) the other shape is shown");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "(a) one step");
    s.key("cmd-z");
    assert!(!s.with(|e, _| SHAPE_HIDDEN.get(e, &(slide, first))), "(b) one undo shows it");
    // The name.
    let (first_name, second_name) = s.with(|e, _| (SHAPE_NAME.get(e, &(slide, first)), SHAPE_NAME.get(e, &(slide, second))));
    s.update(|e, _, cx| SHAPE_NAME.set(e, &(slide, first), Some("renamed".into()), cx));
    assert_eq!(s.with(|e, _| SHAPE_NAME.get(e, &(slide, first))), Some("renamed".into()), "(a) the name");
    assert_eq!(s.with(|e, _| SHAPE_NAME.get(e, &(slide, second))), second_name, "(c) the other shape's name is as it was");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| SHAPE_NAME.get(e, &(slide, first))), first_name, "(b) one undo gives the name back");
    // The place: the same value the 読み上げ順序 pane uses.
    s.update(|e, _, cx| SHAPE_POSITION.set(e, &(slide, first), Some(2), cx));
    assert_eq!(s.with(|e, _| SHAPE_POSITION.get(e, &(slide, first))), Some(2), "(a) the place");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| SHAPE_POSITION.get(e, &(slide, first))), Some(0), "(b) one undo gives the place back");
}
