// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #497: a playing video is drawn again and again with no input (no mouse button held, no pointer moved), in the editor
//! and in the slide show, and the drawing stops when it is paused, ends or is stopped (no CPU spent on a still picture). The window
//! draws only the frames the application asks for (`Scenario::count_frames`: no input, no refresh from the test), so a video that
//! asks for no frame is seen as the user saw it: still. The videos are made for the test (`test/editing/issue497-moving-*.mp4`,
//! ffmpeg's testsrc2 pattern, every frame different). Test design: `tasks/doc/test-design/issue-497.md` (T01 to T11).
use super::SlideSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{EmuPoint, ShapeId};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue497_t01_a_playing_video_in_the_editor_is_drawn_without_input", t01_editor),
        ("pptx::issue497_t02_a_playing_video_in_the_slide_show_is_drawn_without_input", t02_slideshow),
        ("pptx::issue497_t03_a_paused_video_asks_for_no_frame", t03_paused),
        ("pptx::issue497_t04_a_video_played_again_after_a_pause_is_drawn_again", t04_resumed),
        ("pptx::issue497_t05_a_video_that_ended_asks_for_no_frame", t05_ended),
        ("pptx::issue497_t06_two_playing_videos_are_both_drawn", t06_two_videos),
        ("pptx::issue497_t07_a_video_in_a_window_behind_others_is_still_drawn", t07_background),
        ("pptx::issue497_t08_the_slide_show_ended_with_escape_asks_for_no_frame", t08_show_escape),
        ("pptx::issue497_t09_another_slide_shown_stops_the_frames", t09_other_slide),
        ("pptx::issue497_t10_playing_changes_nothing_of_the_document", t10_document_untouched),
        ("pptx::issue497_t11_the_video_ended_in_the_slide_show_asks_for_no_frame", t11_show_ended),
    ]
}

const LONG: &str = "issue497-moving-4s.mp4";
const SHORT: &str = "issue497-moving-1s.mp4";
/// The measured span while playing, and the least frames drawn in it: 2 s at 25 frames a second are 50 frames of the video; 30 drawn
/// (15 a second) is far over what the fault draws (none without input) and under what a busy test PC draws.
const SPAN_MS: u64 = 2000;
const LEAST_FRAMES: usize = 30;
/// After a pause or the end: at most one frame (the one that shows the change) in a second.
const QUIET_MS: u64 = 1000;
const MOST_QUIET_FRAMES: usize = 1;

fn clip_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)
}

/// The plan deck at slide 2 with the video `name` put on it (several: side by side), as 挿入 > ビデオ does.
fn deck_with(names: &[&str]) -> (Scenario, Vec<ShapeId>) {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.page(2);
    let mut ids = Vec::new();
    for name in names {
        let path = clip_path(name);
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let id = s.update(|e, _, cx| e.insert_clip(&path, data, false, cx)).expect("the video is put on the slide");
        ids.push(id);
    }
    // Side by side, so that both can be seen.
    if ids.len() > 1 {
        let w = s.with(|e, _| e.slide().shape(ids[0]).unwrap().frame.width);
        for (i, id) in ids.iter().enumerate() {
            s.update(|e, _, cx| {
                let mut f = e.slide().shape(*id).unwrap().frame;
                f.x = 200_000 + i as i64 * (w + 100_000);
                f.y = 1_500_000;
                e.run(vec![ibis_doc_model::Command::SetFrame { slide: e.current_slide, frames: vec![(*id, f)], with_attached: true }], cx);
            });
        }
    }
    // The last video put in stays selected (its start is set on the selection).
    (s, ids)
}

fn playing(s: &mut Scenario) -> usize {
    s.with(|e, _| e.pptx().map_or(0, |p| p.clips.iter().filter(|c| c.player.is_playing()).count()))
}

/// The system's player opens the file on its own time (Windows): wait, settling, until `n` clips play.
fn wait_playing(s: &mut Scenario, n: usize, what: &str) {
    let begun = crate::clock::Instant::now();
    while playing(s) < n && begun.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.settle();
    }
    assert_eq!(playing(s), n, "{what}: the video plays");
}

fn position_ms(s: &mut Scenario, shape: ShapeId) -> u32 {
    s.with(|e, _| e.pptx().and_then(|p| p.clips.iter().find(|c| c.shape == shape).map(|c| c.player.current_time_ms())).unwrap_or(0))
}

/// The video's box in the window (editor), as (x0, y0, x1, y1) in device pixels of the screenshot.
fn video_box(s: &mut Scenario, shape: ShapeId, image: &image::RgbaImage) -> (u32, u32, u32, u32) {
    let f = s.with(|e, _| e.slide().shape(shape).unwrap().frame);
    let a = s.at(EmuPoint::new(f.x, f.y));
    let b = s.at(EmuPoint::new(f.x + f.width, f.y + f.height));
    let scale = image.width() as f32 / s.update(|_, w, _| f32::from(w.viewport_size().width));
    let c = |v: f32, max: u32| ((v * scale).max(0.0) as u32).min(max);
    (c(a.0 + 4.0, image.width()), c(a.1 + 4.0, image.height()), c(b.0 - 4.0, image.width()), c(b.1 - 4.0, image.height()))
}

/// The share of the pixels of the box that differ between two frames.
fn changed(a: &image::RgbaImage, b: &image::RgbaImage, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> f32 {
    let mut n = 0u32;
    let mut d = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            n += 1;
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            if (0..3).any(|i| p[i].abs_diff(q[i]) > 24) {
                d += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { d as f32 / n as f32 }
}

fn whole(image: &image::RgbaImage) -> (u32, u32, u32, u32) {
    (0, 0, image.width(), image.height())
}

/// `what` plays and is drawn with no input for `SPAN_MS`: enough frames, the position goes on, and the pixels of `area` change.
fn assert_drawn(s: &mut Scenario, shape: ShapeId, area: impl Fn(&mut Scenario, &image::RgbaImage) -> (u32, u32, u32, u32), what: &str) {
    let before = s.last_frame().expect("a frame");
    let at = position_ms(s, shape);
    let frames = s.count_frames(SPAN_MS);
    let after = s.last_frame().expect("a frame");
    let moved = position_ms(s, shape).saturating_sub(at);
    let area = area(s, &before);
    let share = changed(&before, &after, area);
    assert!(moved >= 1000, "{what}: the video goes on while it plays ({moved} ms in {SPAN_MS} ms)");
    assert!(frames.len() >= LEAST_FRAMES, "{what}: {} frames drawn in {SPAN_MS} ms with no input, not {LEAST_FRAMES} (at {:?})", frames.len(), frames);
    assert!(share > 0.05, "{what}: the picture of the video changes on the screen ({share:.3} of its pixels)");
}

/// Nothing is drawn (but the one frame of the change) for `QUIET_MS`.
fn assert_quiet(s: &mut Scenario, what: &str) {
    // The frame that shows the change.
    s.count_frames(100);
    let frames = s.count_frames(QUIET_MS);
    assert!(frames.len() <= MOST_QUIET_FRAMES, "{what}: {} frames drawn in {QUIET_MS} ms with nothing changing (at {:?})", frames.len(), frames);
}

fn play_in_editor(s: &mut Scenario, v: ShapeId) {
    s.update(|e, _, cx| e.toggle_clip(v, cx));
}

/// T01: the editor, the video played (its toggle), no input: drawn on and on.
fn t01_editor() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T01");
    assert_drawn(&mut s, v, |s, img| video_box(s, v, img), "T01 editor");
    s.update(|e, _, cx| e.stop_clips(cx));
}

fn start_show_with_automatic_video(s: &mut Scenario) {
    s.update(|e, _, cx| e.set_selected_clip_start(ibis_doc_model::MediaStart::Automatically, cx));
    s.update(|e, w, cx| e.start_slideshow(w, cx));
}

/// T02: the slide show (the video starts with the slide), no input: drawn on and on.
fn t02_slideshow() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    start_show_with_automatic_video(&mut s);
    wait_playing(&mut s, 1, "T02");
    assert_drawn(&mut s, v, |_, img| whole(img), "T02 slide show");
    s.key("escape");
}

/// T03: paused: no frame asked for (the CPU is not spent on a still picture), and the position stays.
fn t03_paused() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T03");
    s.count_frames(500);
    play_in_editor(&mut s, v);
    assert_eq!(playing(&mut s), 0, "T03: paused");
    let at = position_ms(&mut s, v);
    assert_quiet(&mut s, "T03 paused");
    assert!(position_ms(&mut s, v).abs_diff(at) < 100, "T03: the position stays while paused");
    s.update(|e, _, cx| e.stop_clips(cx));
}

/// T04: paused, then played again: drawn on and on again.
fn t04_resumed() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T04");
    s.count_frames(300);
    play_in_editor(&mut s, v);
    s.count_frames(300);
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T04 again");
    assert_drawn(&mut s, v, |s, img| video_box(s, v, img), "T04 played again");
    s.update(|e, _, cx| e.stop_clips(cx));
}

/// T05: a 1 s video played to its end: no frame asked for after it.
fn t05_ended() {
    let (mut s, ids) = deck_with(&[SHORT]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T05");
    let during = s.count_frames(800);
    assert!(during.len() >= LEAST_FRAMES * 800 / SPAN_MS as usize, "T05: {} frames while the short video plays", during.len());
    // The rest of it, and a moment more.
    s.count_frames(1500);
    assert_eq!(playing(&mut s), 0, "T05: the video ended");
    assert_quiet(&mut s, "T05 ended");
}

/// T06: two videos played at once: both drawn on and on.
fn t06_two_videos() {
    let (mut s, ids) = deck_with(&[LONG, LONG]);
    for v in &ids {
        play_in_editor(&mut s, *v);
    }
    wait_playing(&mut s, 2, "T06");
    let before = s.last_frame().expect("a frame");
    let frames = s.count_frames(SPAN_MS);
    let after = s.last_frame().expect("a frame");
    assert!(frames.len() >= LEAST_FRAMES, "T06: {} frames drawn in {SPAN_MS} ms with two videos playing", frames.len());
    for (i, v) in ids.iter().enumerate() {
        let area = video_box(&mut s, *v, &before);
        let share = changed(&before, &after, area);
        assert!(share > 0.05, "T06: video {} changes on the screen ({share:.3})", i + 1);
    }
    s.update(|e, _, cx| e.stop_clips(cx));
}

/// T07: the window is not the active one (another application is in front): the video is still drawn (PowerPoint plays on).
fn t07_background() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T07");
    s.simulate_window_active(false);
    assert_drawn(&mut s, v, |s, img| video_box(s, v, img), "T07 window behind");
    s.simulate_window_active(true);
    s.update(|e, _, cx| e.stop_clips(cx));
}

/// T08: the slide show ended with Esc while its video plays: no frame asked for after.
fn t08_show_escape() {
    let (mut s, _) = deck_with(&[LONG]);
    start_show_with_automatic_video(&mut s);
    wait_playing(&mut s, 1, "T08");
    s.count_frames(300);
    s.key("escape");
    assert_eq!(playing(&mut s), 0, "T08: the video stops with the show");
    assert_quiet(&mut s, "T08 show ended");
}

/// T09: another slide shown (Page Down) while the video plays: the video stops and no frame is asked for.
fn t09_other_slide() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T09");
    s.count_frames(300);
    s.page(3);
    s.count_frames(100);
    assert_eq!(playing(&mut s), 0, "T09: the video of the slide left stops");
    assert_quiet(&mut s, "T09 other slide");
}

/// T10: playing and pausing changes nothing of the document (the shapes, the clip's options, not edited).
fn t10_document_untouched() {
    let (mut s, ids) = deck_with(&[LONG]);
    let v = ids[0];
    let shapes = s.with(|e, _| format!("{:?}", e.slide().shapes));
    let dirty = s.with(|e, _| e.is_dirty());
    play_in_editor(&mut s, v);
    wait_playing(&mut s, 1, "T10");
    s.count_frames(500);
    play_in_editor(&mut s, v);
    s.update(|e, _, cx| e.stop_clips(cx));
    assert_eq!(s.with(|e, _| format!("{:?}", e.slide().shapes)), shapes, "T10: the slide's shapes are as before");
    assert_eq!(s.with(|e, _| e.is_dirty()), dirty, "T10: playing does not edit the document");
}

/// T11: in the slide show, the 1 s video played to its end: no frame asked for after it.
fn t11_show_ended() {
    let (mut s, _) = deck_with(&[SHORT]);
    start_show_with_automatic_video(&mut s);
    wait_playing(&mut s, 1, "T11");
    s.count_frames(2500);
    assert_eq!(playing(&mut s), 0, "T11: the video ended");
    assert_quiet(&mut s, "T11 show, ended");
    s.key("escape");
}
