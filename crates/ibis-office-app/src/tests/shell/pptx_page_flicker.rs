// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The user's report of 2026-12-09 (a presentation with many pictures: opening the next page, the white of the page is painted, then the pictures' background, and that is seen as a flicker; the same in
//! the Playground): a half-made slide is not one of the frames the window shows. Test design: `tasks/doc/test-design/pptx-page-flicker.md` (F1 to F16). Each test records the frames the window
//! draws after the move (`Scenario::record_frames`: one entry for each frame that was drawn, with its time and its pixels) and sorts each one: the old slide, a blank slide (white and no
//! picture), the background alone, some of the pictures, all of them. They are not run by default: they wait for the work (`#[ignore]`).
use crate::shell::scenario::Scenario;
use crate::pptx::ext::*;
use crate::shell::scenario::scenario_dir;
use gpui_kit::*;
use ibis_doc_model::{Command, EmuRect};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::pptx_flicker_f01_edit_screen_move_few_pictures_first_view", f01_edit_few_first),
        ("shell::pptx_flicker_f02_edit_screen_move_many_pictures_first_view", f02_edit_many_first),
        ("shell::pptx_flicker_f03_edit_screen_move_large_pictures_first_view", f03_edit_large_first),
        ("shell::pptx_flicker_f04_edit_screen_move_with_a_background_picture", f04_edit_with_background),
        ("shell::pptx_flicker_f05_second_view_of_the_same_slide_has_no_unfinished_frame", f05_second_view),
        ("shell::pptx_flicker_f06_page_down", f06_page_down),
        ("shell::pptx_flicker_f07_thumbnail_click", f07_thumbnail_click),
        ("shell::pptx_flicker_f08_slide_show_next_slide", f08_slide_show),
        ("shell::pptx_flicker_f09_slow_decode_shows_whole_steps_not_faster_than_every_200_ms", f09_slow_steps),
        ("shell::pptx_flicker_f10_slow_decode_never_shows_a_blank_slide_while_the_old_one_could_stay", f10_slow_no_blank),
        ("shell::pptx_flicker_f11_the_end_state_is_the_whole_slide_and_stays", f11_end_state),
        ("shell::pptx_flicker_f12_a_move_during_a_move_ends_on_the_last_slide_without_unfinished_frames", f12_move_during_move),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const RED: [u8; 3] = [230, 20, 20];
const BLUE: [u8; 3] = [20, 40, 220];
const GREEN: [u8; 3] = [20, 170, 60];
const YELLOW: [u8; 3] = [230, 200, 20];
/// What the pictures of a few, many and large slides are made of: the side of the PNG in pixels (a flat colour: it is small as a file and takes time to decode by its pixels).
const SIDE_SMALL: u32 = 600;
const SIDE_LARGE: u32 = 6000;
/// Larger side for F9/F10 so eight parallel-decoded PNGs still exceed 200 ms on this Mac (test design §5).
const SIDE_SLOW: u32 = 10000;
/// The step the progress of a slow slide may be shown at (the user's request: every 200 ms), and the room one frame of the recorder (16 ms) needs.
const STEP_MS: u64 = 200;
const FRAME_MS: u64 = 16;

/// What one recorded frame shows of the slide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// The slide that was there before the move.
    Old,
    /// The new slide with no picture and nothing of its background: its white page.
    Blank,
    /// The new slide's background picture only (none of the pictures in front of it).
    BackgroundOnly,
    /// Some, not all, of the new slide's pictures.
    Partial,
    /// Every picture of the new slide.
    Whole,
}

/// A deck made by the editor: slide `i` has the pictures `slides[i]`; with `background`, the first of them fills the slide and the others are put side by side in front of it.
fn deck(name: &str, slides: &[Vec<[u8; 3]>], side: u32, background: bool) -> std::path::PathBuf {
    let dir = scenario_dir("pptx-flicker-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let own: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    let last = *own.last().unwrap();
    s.update(move |e, window, cx| e.select_slide(last, window, cx));
    for _ in 0..slides.len() {
        s.update(|e, window, cx| e.add_slide(window, cx));
    }
    s.update(move |e, _, cx| e.run(own.iter().map(|slide| Command::DeleteSlide { slide: *slide }).collect(), cx));
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    for (i, pictures) in slides.iter().enumerate() {
        let id = ids[i];
        s.update(move |e, window, cx| e.select_slide(id, window, cx));
        let front = pictures.len() - usize::from(background && !pictures.is_empty());
        for (k, colour) in pictures.iter().enumerate() {
            let data = png(*colour, side);
            let is_background = background && k == 0;
            s.update(move |e, _, cx| {
                let shape = e.insert_picture(&format!("p{i}-{k}.png"), data, cx).expect("the picture");
                let size = e.presentation().size_of(e.slide());
                let slide = e.current_slide;
                let frame = if is_background {
                    EmuRect::new(0, 0, size.width, size.height)
                } else {
                    // Place front pictures in a centred grid inside the middle 70% of the slide so every picture stays inside `share`'s crop and covers well over 0.4% of it even for 9 pictures.
                    let n = front.max(1) as i64;
                    let j = (k - usize::from(background)) as i64;
                    let cols = n.min(3);
                    let rows = (n + cols - 1) / cols;
                    let col = j % cols;
                    let row = j / cols;
                    let area_w = size.width * 7 / 10;
                    let area_h = size.height * 7 / 10;
                    let cell_w = area_w / cols;
                    let cell_h = area_h / rows;
                    let side = (cell_w * 4 / 5).min(cell_h * 4 / 5);
                    let x0 = (size.width - area_w) / 2 + col * cell_w + (cell_w - side) / 2;
                    let y0 = (size.height - area_h) / 2 + row * cell_h + (cell_h - side) / 2;
                    EmuRect::new(x0, y0, side, side)
                };
                e.run(vec![Command::SetFrame { slide, frames: vec![(shape, frame)], with_attached: true }], cx);
            });
        }
    }
    let to = path.clone();
    s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    path
}

fn png(colour: [u8; 3], side: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([colour[0], colour[1], colour[2], 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// The share of the slide's area (not the thumbnail list, not the bars) that is `want`.
fn share(image: &image::RgbaImage, want: [u8; 3]) -> f32 {
    let (w, h) = (image.width(), image.height());
    let area = image::imageops::crop_imm(image, w * 3 / 10, h / 10, w * 6 / 10, h * 8 / 10).to_image();
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    area.pixels().filter(|p| near(p)).count() as f32 / (area.width() * area.height()).max(1) as f32
}

/// Sorts a frame: `old` is the colour of the slide that was there (its share is the mark of the old slide), `new` the colours of the new one (background first when there is one).
fn look(image: &image::RgbaImage, old: [u8; 3], new: &[[u8; 3]], background: bool) -> Look {
    let present: Vec<bool> = new.iter().map(|c| share(image, *c) > 0.004).collect();
    let front_present = present.iter().skip(usize::from(background)).filter(|p| **p).count();
    let front_all = new.len() - usize::from(background);
    let background_present = background && present[0];
    if front_present == front_all && (front_all > 0 || background_present) {
        Look::Whole
    } else if front_present > 0 {
        Look::Partial
    } else if background_present {
        Look::BackgroundOnly
    } else if share(image, old) > 0.004 {
        Look::Old
    } else {
        Look::Blank
    }
}

/// A deck opened with nothing decoded ahead (so that the first view of a slide decodes its pictures when it is asked for), settled on its first slide.
fn open(path: &std::path::Path) -> Scenario {
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.settle();
    s
}

/// Blank slides put between slide 1 and the target slide so that the target slide is outside the thumbnail list's viewport when opened (just as `issue384_picture_redraw::FAR` does: a visible
/// thumbnail asks for its slide's pictures during `open`'s `settle`, which would pre-decode the target before the move).
const FAR: usize = 12;

fn with_far_gap(first: Vec<[u8; 3]>, second: Vec<[u8; 3]>) -> Vec<Vec<[u8; 3]>> {
    let mut slides = vec![first];
    slides.extend(vec![Vec::new(); FAR]);
    slides.push(second);
    slides
}

/// The frames of `ms` after `act`, as (time in ms from the move, what they show).
fn frames_after(s: &mut Scenario, act: impl FnOnce(&mut Scenario), ms: u64, old: [u8; 3], new: &[[u8; 3]], background: bool) -> Vec<(u64, Look)> {
    s.record_frames_of(ms, act).into_iter().map(|(t, image)| (t, look(&image, old, new, background))).collect()
}

fn describe(frames: &[(u64, Look)]) -> String {
    frames.iter().map(|(t, l)| format!("{t}ms:{l:?}")).collect::<Vec<_>>().join(" ")
}

/// The one rule of a quick slide (its pictures are ready within 200 ms): the frames are the old slide, then the whole new one; no frame between (not blank, not the background alone, not some pictures).
fn assert_no_unfinished_frame(frames: &[(u64, Look)], what: &str) {
    assert!(frames.iter().any(|(_, l)| *l == Look::Whole), "{what}: the whole slide is shown at last: {}", describe(frames));
    let bad: Vec<_> = frames.iter().filter(|(_, l)| matches!(l, Look::Blank | Look::BackgroundOnly | Look::Partial)).collect();
    assert!(bad.is_empty(), "{what}: frames of a half-made slide were drawn ({} of {}): {}", bad.len(), frames.len(), describe(frames));
    // Once the whole slide is shown the old one does not come back.
    let first_whole = frames.iter().position(|(_, l)| *l == Look::Whole).unwrap();
    assert!(frames[first_whole..].iter().all(|(_, l)| *l == Look::Whole), "{what}: the old slide came back after the new one was whole: {}", describe(frames));
}

fn move_to_far_second(s: &mut Scenario) {
    s.update_without_settling(move |e, window, cx| e.show_slide_number(FAR + 2, window, cx));
}

fn edit_case(name: &str, pictures: Vec<[u8; 3]>, side: u32, background: bool, what: &str) {
    let _budget = NoBudget::new();
    let path = deck(name, &with_far_gap(vec![BLUE], pictures.clone()), side, background);
    let mut s = open(&path);
    let frames = frames_after(&mut s, move_to_far_second, 1500, BLUE, &pictures, background);
    assert_no_unfinished_frame(&frames, what);
}

/// F1: few pictures (one), first view, the edit screen's move to the next slide.
fn f01_edit_few_first() {
    edit_case("f01.pptx", vec![RED], SIDE_SMALL, false, "F1");
}

/// F2: many pictures (nine), first view.
fn f02_edit_many_first() {
    let colours: Vec<[u8; 3]> = [RED, GREEN, [230, 200, 20], [200, 20, 200], [20, 200, 200], [240, 120, 20], [120, 20, 240], [20, 120, 60], [160, 80, 40]].to_vec();
    edit_case("f02.pptx", colours, SIDE_SMALL, false, "F2");
}

/// F3: large pictures (6000 x 6000 each), first view.
fn f03_edit_large_first() {
    edit_case("f03.pptx", vec![RED, GREEN], SIDE_LARGE, false, "F3");
}

/// F4: the user's own case: a picture that is the slide's background and pictures in front of it. The frames are the old slide and then the whole one, never the white page, never the background alone.
fn f04_edit_with_background() {
    edit_case("f04.pptx", vec![GREEN, RED, YELLOW], SIDE_SMALL, true, "F4");
}

/// F5: the second view of a slide (its pictures are in the cache): the move shows the whole slide in the first frame that is drawn.
fn f05_second_view() {
    let path = deck("f05.pptx", &with_far_gap(vec![BLUE], vec![GREEN, RED]), SIDE_SMALL, true);
    let _budget = NoBudget::new();
    let mut s = open(&path);
    let colours = [GREEN, RED];
    let first = frames_after(&mut s, move_to_far_second, 1500, BLUE, &colours, true);
    assert_no_unfinished_frame(&first, "F5 (first view)");
    s.update_without_settling(|e, window, cx| e.show_slide_number(1, window, cx));
    s.frames_on_request(500);
    let second = frames_after(&mut s, move_to_far_second, 600, BLUE, &colours, true);
    assert_eq!(second.first().map(|(_, l)| *l), Some(Look::Whole), "F5: the first frame drawn after a move to a slide seen before is the whole slide: {}", describe(&second));
    assert_no_unfinished_frame(&second, "F5 (second view)");
}

/// F6: PageDown from the list.
fn f06_page_down() {
    let _budget = NoBudget::new();
    let colours = vec![GREEN, RED, YELLOW];
    let path = deck("f06.pptx", &[vec![BLUE], colours.clone()], SIDE_SMALL, true);
    let mut s = open(&path);
    s.with(|e, _| e.resources.preload.defer_slide_for_test(&e.presentation().slides[1]));
    let frames = frames_after(
        &mut s,
        |s| {
            s.update_without_settling(|e, window, cx| e.list_focus.focus(window, cx));
            s.key_without_drawing("pagedown");
        },
        1500,
        BLUE,
        &colours,
        true,
    );
    assert_no_unfinished_frame(&frames, "F6");
}

/// F7: a click on the second thumbnail.
fn f07_thumbnail_click() {
    let _budget = NoBudget::new();
    let colours = vec![GREEN, RED, YELLOW];
    let path = deck("f07.pptx", &[vec![BLUE], colours.clone()], SIDE_SMALL, true);
    let mut s = open(&path);
    let second = s.with(|e, _| e.presentation().slides[1].id);
    s.with(|e, _| e.resources.preload.defer_slide_for_test(&e.presentation().slides[1]));
    let frames = frames_after(
        &mut s,
        |s| {
            for y in (60..700).step_by(12) {
                s.dispatch_without_drawing(Scenario::click_events(point(px(100.), px(y as f32))));
                if s.with(|e, _| e.current_slide) == second {
                    break;
                }
            }
        },
        1500,
        BLUE,
        &colours,
        true,
    );
    assert_no_unfinished_frame(&frames, "F7");
}

/// F8: the slide show's next slide (a click or the right key). The same rule, in the show's own window.
fn f08_slide_show() {
    let _budget = NoBudget::new();
    let colours = vec![GREEN, RED, YELLOW];
    let path = deck("f08.pptx", &[vec![BLUE], colours.clone()], SIDE_SMALL, true);
    let mut s = open(&path);
    s.update_without_settling(|e, window, cx| e.start_slideshow(window, cx));
    s.frames_on_request(300);
    s.with(|e, _| e.resources.preload.defer_slide_for_test(&e.presentation().slides[1]));
    let frames = frames_after(&mut s, |s| s.key_without_drawing("right"), 1500, BLUE, &colours, true);
    assert_no_unfinished_frame(&frames, "F8");
}

/// The frames of a slide whose pictures take longer than 200 ms (large ones, many): the first view with 10000 x 10000 pictures, eight of them.
fn slow_frames() -> (Vec<(u64, Look)>, Vec<[u8; 3]>) {
    // Distinct warm colour for slide 1 so dark chrome/borders are never mistaken for `Look::Old`.
    const OLD_YELLOW: [u8; 3] = [180, 180, 20];
    let colours: Vec<[u8; 3]> = [GREEN, RED, BLUE, [230, 120, 20], [200, 20, 200], [20, 200, 200], [140, 60, 20], [120, 20, 240]].to_vec();
    let path = deck("slow.pptx", &with_far_gap(vec![OLD_YELLOW], colours.clone()), SIDE_SLOW, true);
    let mut s = open(&path);
    let frames = frames_after(&mut s, move_to_far_second, 6000, OLD_YELLOW, &colours, true);
    (frames, colours)
}

/// F9: a slide that takes longer than 200 ms is shown in steps: a frame that shows more than the one before is drawn at least 200 ms (less one frame) after the one before it; the steps are
/// whole pictures (the pictures are drawn when decoded, never a picture of a part of its pixels); the end is the whole slide.
fn f09_slow_steps() {
    let _budget = NoBudget::new();
    let (frames, _) = slow_frames();
    eprintln!("F9 frames: {}", describe(&frames));
    assert!(frames.last().is_some_and(|(_, l)| *l == Look::Whole), "F9: the whole slide at last: {}", describe(&frames));
    let mut last_change: Option<u64> = None;
    let mut previous = Look::Old;
    for (t, l) in &frames {
        if *l != previous {
            if let Some(at) = last_change {
                assert!(*t >= at + STEP_MS - FRAME_MS, "F9: the picture changed at {t} ms, {} ms after the one before it (at least {STEP_MS} ms apart): {}", t - at, describe(&frames));
            }
            last_change = Some(*t);
            previous = *l;
        }
    }
}

/// F10: in a slow slide there is never a frame of the blank white page: the old slide stays until something of the new one is to be shown.
fn f10_slow_no_blank() {
    let _budget = NoBudget::new();
    let (frames, _) = slow_frames();
    assert!(frames.iter().any(|(_, l)| *l == Look::Whole), "F10: the whole slide at last: {}", describe(&frames));
    let blank: Vec<_> = frames.iter().filter(|(_, l)| *l == Look::Blank).collect();
    assert!(blank.is_empty(), "F10: a blank page was drawn ({} frames): {}", blank.len(), describe(&frames));
    let background_only = frames.iter().filter(|(_, l)| *l == Look::BackgroundOnly).count();
    // (A step with the background alone is allowed only as one of the 200 ms steps; F9 checks the spacing.)
    eprintln!("F10: {background_only} frames with the background alone, of {}: {}", frames.len(), describe(&frames));
}

/// F11: after the whole slide is shown no more frames are drawn that change it (a frame with the whole slide, then none: the window is not redrawn for nothing).
fn f11_end_state() {
    let _budget = NoBudget::new();
    let colours = vec![GREEN, RED];
    let path = deck("f11.pptx", &[vec![BLUE], colours.clone()], SIDE_SMALL, true);
    let mut s = open(&path);
    s.with(|e, _| e.resources.preload.defer_slide_for_test(&e.presentation().slides[1]));
    let frames = frames_after(&mut s, |s| s.update_without_settling(|e, window, cx| e.show_slide_number(2, window, cx)), 1500, BLUE, &colours, true);
    assert_no_unfinished_frame(&frames, "F11");
    let later = s.record_frames(600);
    assert!(later.is_empty(), "F11: {} frames were drawn after the slide was whole and nothing changed", later.len());
}

/// F12: a second move while the first slide's pictures are still being made: the frames end on the last slide, and none of the frames is a half-made slide of either.
fn f12_move_during_move() {
    let _budget = NoBudget::new();
    const FIRST: [u8; 3] = [10, 10, 10];
    let colours2 = vec![GREEN, RED];
    let colours3 = vec![BLUE, [230, 200, 20]];
    let mut slides = with_far_gap(vec![FIRST], colours2.clone());
    slides.extend(vec![Vec::new(); FAR]);
    slides.push(colours3.clone());
    let path = deck("f12.pptx", &slides, SIDE_SMALL, true);
    let mut s = open(&path);
    move_to_far_second(&mut s);
    let _ = s.record_frames(2 * FRAME_MS);
    // What stands on the screen when the second move begins: the first slide while the second is held back (a busy machine), or the second.
    let standing = image::open(s.screenshot("F12-standing")).expect("standing shot").to_rgba8();
    let old = if share(&standing, FIRST) > 0.004 { FIRST } else { GREEN };
    let frames = frames_after(
        &mut s,
        |s| s.update_without_settling(|e, window, cx| e.show_slide_number(2 * FAR + 3, window, cx)),
        1500,
        old,
        &colours3,
        true,
    );
    assert_no_unfinished_frame(&frames, "F12");
}

/// The pixel budget of the decoding ahead made 0 (nothing is decoded before it is drawn), and back to its default when the test ends, failed or not.
struct NoBudget;
impl NoBudget {
    fn new() -> Self {
        ibis_office_render::preload::set_pixel_budget(0);
        NoBudget
    }
}
impl Drop for NoBudget {
    fn drop(&mut self) {
        ibis_office_render::preload::set_pixel_budget(128 << 20);
        ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    }
}
