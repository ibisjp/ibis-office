// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0435: a typeface another is drawn for (書体の代替) is drawn in the window that is open, at once: on the slide and in the list of the slides, as the saved file is in a window that opens it, and
//! undone and done again, by the keys and by the link. (The same is looked at from the side of what a window keeps of a typeface by T11 and T12 of K0426.)
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Command, EmuRect, Shape, ShapeKind, TextBody, TextStyle};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0435_a_replaced_typeface_is_drawn_in_the_open_window", drawn as fn()),
        ("shell::k0435_what_one_window_replaced_is_not_drawn_in_the_next_whatever_came_before", after_the_others_twice),
        ("shell::k0435_a_charts_labels_are_measured_again_in_the_typeface_drawn", labels_measured_again),
    ]
}

/// The slide, and what is at its left (the list of the slides): the rest of the window says what was done.
fn slide_and_list(s: &mut Scenario) -> [Vec<u8>; 2] {
    let scale = s.update(|_, w, _| w.scale_factor());
    let at = s.with(|e, _| e.workspace_bounds).expect("the workspace is laid out");
    let (width, pixels) = s.picture();
    let width = width as usize;
    let px = |v: gpui_kit::Pixels| (f32::from(v) * scale).round().max(0.0) as usize;
    let (top, bottom) = (px(at.top()), px(at.bottom()).min(pixels.len() / (width * 4)));
    [px(at.left())..px(at.right()).min(width), 0..px(at.left())].map(|across| {
        assert!(!across.is_empty() && top < bottom, "it is on the screen: {at:?}");
        (top..bottom).flat_map(|y| pixels[(y * width + across.start) * 4..(y * width + across.end) * 4].iter().copied()).collect()
    })
}

/// Undoes the last step of the window's document as a tool of the link does (the document is taken out of the window, and put back changed).
fn undo_by_link(s: &mut Scenario) {
    use ibis_office_shell::live_access;
    s.with_app(|cx| {
        let id = live_access::list(cx).first().map(|w| w.id.clone()).expect("the window is listed");
        let mut taken = live_access::take(cx, &id).unwrap_or_else(|(code, why)| panic!("{code}: {why}"));
        assert!(taken.document.undo());
        live_access::give_back(cx, &id, taken.document, true);
    });
    s.settle();
}

fn drawn() {
    let folder = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&folder).expect("a folder");
    let blank = folder.join("k0435.pptx");
    std::fs::write(&blank, ibis_formats::blank_file(ibis_formats::Kind::Presentation).expect("a blank file")).expect("the file");
    let mut s = Scenario::open(blank.to_str().expect("a path"));
    s.update(|e, _, cx| {
        let id = e.document.ids().new_shape_id();
        let text = TextBody::plain("The quarter's figures", TextStyle { font: Some("Arial".into()), ..TextStyle::default() });
        let shape = Shape::new(id, EmuRect::new(914_400, 914_400, 7_315_200, 1_828_800), ShapeKind::TextBox(text));
        e.execute(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(0, shape)] }], cx);
    });
    let own = s.save_as("own.pptx");
    drop(s);

    let mut s = Scenario::open(own.to_str().expect("a path"));
    let before = slide_and_list(&mut s);
    s.update(|e, _, cx| e.set_font_substitution("Arial", Some("Courier New"), cx));
    let replaced = slide_and_list(&mut s);
    for (i, what) in ["the slide", "the list of the slides"].into_iter().enumerate() {
        assert!(replaced[i] != before[i], "{what} is drawn in the typeface chosen for Arial");
    }
    s.key("cmd-z");
    assert!(slide_and_list(&mut s) == before, "undone");
    s.key("cmd-shift-z");
    assert!(slide_and_list(&mut s) == replaced, "done again");
    undo_by_link(&mut s);
    assert!(slide_and_list(&mut s) == before, "undone by the link");
    s.key("cmd-shift-z");
    let saved = s.save_as("replaced.pptx");
    drop(s);
    assert!(slide_and_list(&mut Scenario::open(saved.to_str().expect("a path"))) == replaced, "the saved file, in a window that opens it");
}

/// T12 of K0426 (a name replaced in one window is itself in the next) in one process with other files whose typefaces were replaced, after them, and twice: on Windows it passed alone and failed after
/// the others. What is kept for the process (the shaped lines, the letters of a slide show) is as they left it.
fn after_the_others_twice() {
    super::k0435_replaced_fonts_are_drawn::t01_a_stand_in_is_drawn_at_once();
    super::k0435_replaced_fonts_are_drawn::t05_the_slide_show();
    super::k0426_answers_while_opening::t11();
    super::k0426_answers_while_opening::t12();
    super::k0426_answers_while_opening::t12();
}

/// How wide a chart's category labels are is kept with the document (`WidestLabels`), by the name of their typeface: measured again when another is drawn for it, and not when nothing changed.
fn labels_measured_again() {
    let mut s = Scenario::open("test/editing/pptx-menu-states.pptx");
    s.settle();
    let measured = |s: &mut Scenario| s.with(|e, _| e.resources.label_lists_measured());
    let at_first = measured(&mut s);
    assert!(at_first > 0, "setup: the slide shown has a chart with labels");
    s.update(|_, _, cx| cx.refresh_windows());
    s.settle();
    assert_eq!(measured(&mut s), at_first, "drawn again, not measured again");
    s.update(|e, _, cx| e.set_font_substitution("Arial", Some("Courier New"), cx));
    s.settle();
    let replaced = measured(&mut s);
    assert!(replaced > at_first, "measured in the typeface that is drawn");
    s.key("cmd-z");
    assert!(measured(&mut s) > replaced, "and in its own again");
}
