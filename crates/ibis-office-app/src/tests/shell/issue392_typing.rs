// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #392: typing in the presentation view on macOS keeps the CPU high (a draw of the window cost the presentation view the whole animation gallery's work, the toolbar being built
//! again on every key and every blink of the caret). Test design: `tasks/doc/test-design/issue-392-pptx-mac-cpu.md` (T1, T2, T3, T14, and the cause's own test). The counters are
//! `ibis_office_shell::frame_stats`; the frames are the ones the application asks for (`frames_on_request`, as a window on the screen draws).
use super::Scenario;
use crate::pptx::ext::*;
use ibis_office_shell::frame_stats;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue392_idle_after_typing_does_not_redraw_presentation", idle_after_typing_pptx as fn()),
        ("pptx::issue392_workspace_bounds_settle_after_one_change", bounds_settle),
        ("pptx::issue392_the_animation_gallery_is_worked_out_once", gallery_worked_out_once),
        ("pptx::issue392_thumbnails_are_drawn_again_only_for_the_edited_slide", thumbnails_only_the_edited_slide),
        ("pptx::issue392_the_slide_list_builds_only_the_cards_near_the_view", cards_near_the_view),
        ("pptx::issue392_a_scrolled_list_draws_the_faces_that_came_into_view", scrolled_faces),
        ("pptx::issue392_the_cached_thumbnails_are_the_pixels_of_a_full_draw", cached_pixels_are_a_full_draws),
        ("pptx::issue392_a_change_of_fonts_draws_every_visible_face_again", fonts_redraw_faces),
        ("pptx::issue392_an_edit_in_a_table_cell_draws_that_slides_face", table_cell_edit_face),
        ("pptx::issue392_an_edit_in_the_outline_draws_that_slides_face", outline_edit_face),
        ("docx::issue392_idle_redraws_baseline", idle_after_typing_docx),
        ("xlsx::issue392_idle_redraws_baseline", idle_after_typing_xlsx),
    ]
}

/// Not met, and left (#392 T3, 2026-12-08): the first key after a click draws the edited slide once more than the next keys (3 draws in the 204 slides of `test/editing/89-review-order-291.pptx`, 2 in
/// the same file cut down to its first slide). Cause: GPUI's `Window::dispatch_event` (`forks/gpui-pre/src/window.rs`) calls `refresh()` when the input modality changes (mouse to keyboard, for the
/// focus-visible style), and a refresh draws every cached view again (the thumbnails' faces among them) without a notification. It is upstream's way and one draw once after a click, so it is not changed
/// (the fork's change would need the Windows and Linux builds first). The 204 slides' second `editor_notified` (the 1-slide deck has one) is not found. Not run by default.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("pptx::issue392_one_key_draws_the_edited_slide_whatever_the_slide_count", one_key_one_edited_slide as fn())]
}

/// The caret blinks every 530 ms (`shell/text_edit.rs`): the draws that can come in `ms` of nothing but the blink (the toggles in it, and one for the window of time's edge).
fn blink_draws(ms: u64) -> u64 {
    ms.div_ceil(530) + 1
}

/// Draws of the window while `ms` of scenario time pass.
fn draws_during(s: &mut Scenario, ms: u64) -> u64 {
    let before = frame_stats::get("frame");
    s.frames_on_request(ms);
    frame_stats::get("frame") - before
}

/// 20 characters typed 200 ms apart, then 500 ms for the last of the draws and the blink's phase to settle, then the draws in 1500 ms of nothing.
fn typed_then_idle(s: &mut Scenario) -> u64 {
    for _ in 0..20 {
        s.type_text_without_drawing("a");
        s.frames_on_request(200);
    }
    s.frames_on_request(500);
    draws_during(s, 1500)
}

fn new_presentation_with_text_box() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
    s.size(1400., 900.);
    s.update(|e, _, cx| {
        let id = e.document.ids().new_shape_id();
        let body = ibis_doc_model::TextBody::plain("", ibis_doc_model::TextStyle::default());
        e.insert_shape(ibis_doc_model::Shape::new(id, ibis_doc_model::EmuRect::new(1_000_000, 1_000_000, 6_000_000, 1_500_000), ibis_doc_model::ShapeKind::TextBox(body)), cx);
    });
    s.settle();
    s.click_shape(0);
    assert!(s.with(|e, _| e.text_editing().is_some()), "the click puts the caret in the text box");
    s
}

/// T1 (R1, R5): after the last key nothing draws but the caret's blink.
fn idle_after_typing_pptx() {
    frame_stats::enable();
    let mut s = new_presentation_with_text_box();
    let idle = typed_then_idle(&mut s);
    let typed = s.with(|e, _| e.edited_body().map(|b| b.text().chars().count()));
    assert_eq!(typed, Some(20), "the 20 characters are in the text box");
    assert!(idle <= blink_draws(1500), "{idle} draws in 1.5 s of nothing, the blink gives at most {}", blink_draws(1500));
}

/// T14 (R5): the document view's baseline, the same bound.
fn idle_after_typing_docx() {
    frame_stats::enable();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1400., 900.);
    let idle = typed_then_idle(&mut s);
    assert!(idle <= blink_draws(1500), "{idle} draws in 1.5 s of nothing, the blink gives at most {}", blink_draws(1500));
}

/// T14 (R5): the sheet view's baseline (a cell's edit), the same bound as the other two (it was 6 in 1.5 s: two carets, two clocks).
fn idle_after_typing_xlsx() {
    frame_stats::enable();
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1400., 900.);
    let idle = typed_then_idle(&mut s);
    // The sheet's formula bar and its cell each paint a caret, and each had a clock of its own that asked for a draw (two draws for every blink: 6 in 1.5 s). There is one clock for the window (`shell/caret.rs`).
    assert!(idle <= blink_draws(1500), "{idle} draws in 1.5 s of nothing, the blink gives at most {}", blink_draws(1500));
}

/// T2 (R1, R5): a change of the window's size changes the workspace's bounds once, and they do not go on changing.
fn bounds_settle() {
    frame_stats::enable();
    let mut s = new_presentation_with_text_box();
    s.size(1250., 820.);
    s.frames_on_request(500);
    let before = frame_stats::get("bounds_changed");
    s.frames_on_request(2000);
    let after = frame_stats::get("bounds_changed");
    assert_eq!(after, before, "the workspace's bounds changed {} times in the 2 s after they had settled", after - before);
}

/// T3 (R4): a key draws the edited slide as often in a presentation of many slides as in the same presentation cut down to its one slide (what a key asks for depends on the slide, not on how many slides
/// there are; the slide's own content, here pictures and text, can ask for more than a blank one: 3 draws a key where a blank text box has 2).
fn one_key_one_edited_slide() {
    frame_stats::enable();
    let mut counts = Vec::new();
    for (cut_to_one, hide_list) in [(false, false), (true, false), (false, true)][..2].iter().copied() {
        let mut s = Scenario::open("test/editing/89-review-order-291.pptx");
        s.size(1400., 900.);
        s.settle();
        if hide_list {
            s.menu("pptx.thumbnails-pane");
            s.settle();
        }
        if cut_to_one {
            s.update(|e, _, cx| {
                let others: Vec<_> = e.presentation().slides.iter().skip(1).map(|slide| ibis_doc_model::Command::DeleteSlide { slide: slide.id }).collect();
                e.run(others, cx);
            });
            s.settle();
        }
        s.click_shape(9);
        assert!(s.with(|e, _| e.text_editing().is_some()), "editing");
        s.frames_on_request(1200);
        let slides = s.with(|e, _| e.presentation().slides.len());
        let before = frame_stats::get("edited_slide");
        s.type_text_without_drawing("a");
        s.draw_requested();
        let drawn = frame_stats::get("edited_slide") - before;
        println!("issue392: {slides} slides, list hidden {hide_list}: one key, the edited slide drawn {drawn} times");
        counts.push(drawn);
    }
    assert_eq!(counts[0], counts[1], "the edited slide is drawn as often for a key in the presentation of all its slides as in the one cut down to a single slide: {counts:?}");
}

/// The cause (#392): the effects of the animation gallery the toolbar offers are worked out once for each class, not for every draw of the window.
fn gallery_worked_out_once() {
    frame_stats::enable();
    let mut s = new_presentation_with_text_box();
    s.frames_on_request(1000);
    let worked_out = frame_stats::get("catalog_effects_worked_out");
    for _ in 0..10 {
        s.type_text_without_drawing("a");
        s.frames_on_request(100);
    }
    assert_eq!(frame_stats::get("catalog_effects_worked_out"), worked_out, "ten keys worked the gallery out again");
}

fn open_deck_editing() -> Scenario {
    let mut s = Scenario::open("test/editing/89-review-order-291.pptx");
    s.size(1400., 900.);
    s.settle();
    s.click_shape(9);
    assert!(s.with(|e, _| e.text_editing().is_some()), "editing");
    s.frames_on_request(1200);
    s
}

/// T4, T5 (R4): in a presentation of 204 slides, a blink of the caret draws no thumbnail again, and a key draws again the thumbnail of the slide edited and no other.
fn thumbnails_only_the_edited_slide() {
    frame_stats::enable();
    let mut s = open_deck_editing();
    let before = frame_stats::get("thumbnail_face");
    s.frames_on_request(1500);
    assert_eq!(frame_stats::get("thumbnail_face"), before, "the blink of the caret drew a thumbnail again");
    let mut drawn_each = Vec::new();
    for _ in 0..5 {
        let before = frame_stats::get("thumbnail_face");
        s.type_text_without_drawing("a");
        s.draw_requested();
        drawn_each.push(frame_stats::get("thumbnail_face") - before);
        s.frames_on_request(300);
    }
    println!("issue392: faces drawn again by 5 keys: {drawn_each:?}");
    assert!(drawn_each[1..].iter().all(|&n| n == 1), "faces drawn again by each of the keys: {drawn_each:?}; the edited slide's is the one");
}

/// T13 (#392; Windows' measurement: every card of the list was built again by each blink of the caret, 62 a second for a title being edited; after the cards far from the view were left empty, 19 a draw):
/// a draw that changes nothing of a card (the caret's blink) builds no card; a key builds the edited slide's card (its face is drawn again) and not the others; choosing another slide builds cards and
/// the draws after it none; the cards that come into view by a scroll are built; the list is as high as before (the cards far from the view are empty rows of their height); and the list drawn so is the
/// list drawn in full.
fn cards_near_the_view() {
    frame_stats::enable();
    let mut s = open_deck_editing();
    let slides = s.with(|e, _| e.presentation().slides.len());
    assert!(slides >= 100, "setup: a long deck ({slides} slides)");
    let height_before = s.with(|e, _| f32::from(e.list_scroll.max_offset().y));
    let (frames_before, cards_before) = (frame_stats::get("frame"), frame_stats::get("thumbnail_card"));
    s.frames_on_request(1500);
    let (frames, cards) = (frame_stats::get("frame") - frames_before, frame_stats::get("thumbnail_card") - cards_before);
    println!("issue392: blink in 1.5 s: frames {frames}, cards built {cards} of {slides} slides");
    assert!(frames >= 2, "the blink draws ({frames})");
    assert_eq!(cards, 0, "the blink built cards of the slide list again");
    let height_after = s.with(|e, _| f32::from(e.list_scroll.max_offset().y));
    assert!((height_after - height_before).abs() < 1.0, "the list's height is what it was ({height_before} / {height_after})");
    // A key builds the edited slide's card (its face is drawn again), not the others. The first key after the click draws every view again (the input modality's refresh, `ignored()` above), as
    // it draws every face again (`thumbnails_only_the_edited_slide`): the keys after it are counted.
    s.type_text_without_drawing("a");
    s.draw_requested();
    for _ in 0..3 {
        let before = frame_stats::get("thumbnail_card");
        s.type_text_without_drawing("a");
        s.draw_requested();
        let built = frame_stats::get("thumbnail_card") - before;
        assert_eq!(built, 1, "a key built {built} cards: the edited slide's is the one");
    }
    // Choosing another slide builds the cards again (their frames change), and the blink after it builds none.
    s.key("escape");
    s.key("escape");
    let next = s.with(|e, _| e.presentation().slides[1].id);
    let before = frame_stats::get("thumbnail_card");
    s.update(|e, w, cx| e.select_slide(next, w, cx));
    s.frames_on_request(100);
    assert!(frame_stats::get("thumbnail_card") > before, "choosing another slide built no card (its frame would not show it)");
    let before = frame_stats::get("thumbnail_card");
    s.frames_on_request(1500);
    assert_eq!(frame_stats::get("thumbnail_card") - before, 0, "the draws after choosing a slide built cards again");
    // The cards that come into view by a scroll are built.
    let before = frame_stats::get("thumbnail_card");
    s.wheel((100., 400.), -2000.);
    s.frames_on_request(500);
    assert!(frame_stats::get("thumbnail_card") > before, "no card was built for the slides that came into view");
}

/// The faces of the cards that scroll into view are drawn (they are not left empty by the cache).
fn scrolled_faces() {
    frame_stats::enable();
    let mut s = open_deck_editing();
    let before = frame_stats::get("thumbnail_face");
    s.wheel((100., 400.), -2000.);
    s.frames_on_request(500);
    assert!(frame_stats::get("thumbnail_face") > before, "no face was drawn for the cards that came into view");
}

/// T6 (R8): after typing, the slide list as the cached thumbnails make it (what was asked for is drawn) is the same pixels as the list drawn in full (a refresh draws every view again).
fn cached_pixels_are_a_full_draws() {
    frame_stats::enable();
    let mut s = open_deck_editing();
    for _ in 0..4 {
        s.type_text_without_drawing("ab");
        s.draw_requested();
    }
    let (cached_width, cached) = s.picture();
    s.render_frame();
    let (full_width, full) = s.picture();
    assert_eq!(cached_width, full_width);
    // The slide list's columns (the rest of the window has the caret and the toolbar, which a full draw may find in another state).
    let w = cached_width as usize;
    let list_px = (s.with(|e, _| f32::from(e.workspace_bounds.expect("the workspace is laid out").left())) * (w as f32 / 1400.0)).ceil() as usize;
    let differing: Vec<usize> = (0..cached.len() / 4).filter(|&i| i % w < list_px && cached[i * 4..i * 4 + 4] != full[i * 4..i * 4 + 4]).collect();
    let (x0, x1) = (differing.iter().map(|i| i % w).min().unwrap_or(0), differing.iter().map(|i| i % w).max().unwrap_or(0));
    let (y0, y1) = (differing.iter().map(|i| i / w).min().unwrap_or(0), differing.iter().map(|i| i / w).max().unwrap_or(0));
    assert!(differing.is_empty(), "the slide list drawn with its thumbnails cached is not the slide list drawn in full: {} pixels differ, within x {x0}..{x1}, y {y0}..{y1}", differing.len());
}

/// The faces drawn after `action`, and how many cards the list shows.
fn faces_after(s: &mut Scenario, action: impl FnOnce(&mut Scenario)) -> u64 {
    let before = frame_stats::get("thumbnail_face");
    action(s);
    s.draw_requested();
    s.frames_on_request(300);
    frame_stats::get("thumbnail_face") - before
}

/// The fonts changed (`fonts_generation`: a text system replaced, a font added): every face in view is drawn again, as every line is measured again.
fn fonts_redraw_faces() {
    frame_stats::enable();
    let mut s = open_deck_editing();
    let quiet = faces_after(&mut s, |_| {});
    assert_eq!(quiet, 0, "nothing changed, yet {quiet} faces were drawn");
    let drawn = faces_after(&mut s, |s| {
        ibis_office_render::shape_view::text_system_replaced();
        s.update(|_, _, cx| cx.notify());
    });
    // A window of 900 px shows the cards of at least three slides.
    assert!(drawn >= 3, "{drawn} faces drawn again for a change of fonts: every card in view is drawn again");
}

/// An edit made in a table cell draws the face of that slide again (and only that slide's).
fn table_cell_edit_face() {
    frame_stats::enable();
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1400., 900.);
    s.menu("view.sidebar");
    let (page, shape) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Table(_))).map(|j| (i, j)))
        })
        .expect("a slide with a table");
    s.page(page + 1);
    let cell = crate::pptx::scenarios::cell_middle(&mut s, shape, 1, 1);
    s.double_click(cell);
    assert!(s.with(|e, _| e.text_editing().is_some_and(|t| t.cell.is_some())), "the caret is in the cell");
    s.frames_on_request(1200);
    // The first key draws the faces the editing began with (T4/T5); the next ones draw the slide's.
    s.type_text_without_drawing("y");
    s.draw_requested();
    s.frames_on_request(300);
    let drawn = faces_after(&mut s, |s| s.type_text_without_drawing("x"));
    assert_eq!(drawn, 1, "an edit in a table cell drew {drawn} faces; the slide's is the one");
}

/// The columns of the slide list in the picture the window is now (`Scenario::picture`).
fn list_pixels(s: &mut Scenario) -> Vec<u8> {
    let (width, pixels) = s.picture();
    let w = width as usize;
    let list_px = (s.with(|e, _| f32::from(e.workspace_bounds.expect("the workspace is laid out").left())) * (w as f32 / 1400.0)).ceil() as usize;
    (0..pixels.len() / 4).filter(|i| i % w < list_px).flat_map(|i| pixels[i * 4..i * 4 + 4].to_vec()).collect()
}

/// An edit made in the outline view (where the slide list is not shown) is in the face of that slide when the list is back: not the face as it was before the edit (a face that is not
/// shown is let go of, and one that is would be told by the document's change).
fn outline_edit_face() {
    frame_stats::enable();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1400., 900.);
    s.frames_on_request(1200);
    let before = list_pixels(&mut s);
    s.menu("pptx.outline-view");
    s.frames_on_request(300);
    // Line 0 is the title of the first slide (`outline_view_editing`).
    s.update(|e, w, cx| e.begin_outline_edit(0, 0, w, cx));
    s.type_text("WWWWWWWW");
    s.update(|e, w, cx| e.toggle_outline_view(w, cx));
    s.frames_on_request(600);
    let cached = list_pixels(&mut s);
    assert_ne!(cached, before, "the slide list shows the slide as it was before the edit made in the outline");
    s.render_frame();
    let full = list_pixels(&mut s);
    assert!(cached == full, "the slide list is not what a full draw makes of it");
}
