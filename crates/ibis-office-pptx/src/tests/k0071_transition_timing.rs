// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0071: the times of a slide's transition and its animations (design: `tasks/doc/test-design/K0071.md`; the numbers P1... are that document's).
//! A reviewer's video of 0.8.9 on Windows (YouTube, Q0nNx3pDl_M) found: the animations began with the transition instead of after it, a slide with
//! no transition effect but a leftover `p14:dur` waited that long before moving on, and page curl and origami ended earlier than PowerPoint's.
//! The tests were `#[ignore]`d until the fix (K0071); now they are all regular scenarios (`ignored()` here lists them for `scenarios::all`); the ones that already passed were
//! regression tests, the others were fixed (P1-P3).
//!
//! The scenarios' clock is simulated (`Scenario::wait`); the animations' own clock reads real time, so a test that depends on it lets both pass (`elapse`).
use crate::shell::scenario::Scenario;
use crate::ext::*;
use ibis_doc_model::{Animation, AnimationStart, Color, Command, Fill, Rgb, Transition};

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    let mut all: Vec<(&'static str, fn())> = vec![
        ("pptx::k0071_p1_an_after_previous_effect_begins_when_the_transition_has_ended", p1_after_previous_after_transition),
        ("pptx::k0071_p2_a_with_previous_first_effect_also_begins_when_the_transition_has_ended", p2_with_previous_after_transition),
        ("pptx::k0071_p3_a_slide_with_no_effect_and_a_leftover_dur_moves_on_after_advtm_alone", p3_no_effect_ignores_dur),
        ("pptx::k0071_p4_a_slide_with_an_effect_moves_on_advtm_after_the_transition_has_ended", p4_effect_then_advtm),
        ("pptx::k0071_p5_the_effects_of_a_group_are_timed_by_their_starts_and_delays", p5_group_times),
        ("pptx::k0071_p6_page_curl_has_a_curling_surface_and_a_shadow_not_a_slide_shrinking", p6_page_curl_shadow),
        ("pptx::k0071_p7_origami_is_still_moving_at_1_7_s_of_a_2_s_transition", p7_origami_end),
    ];
    all.extend(tools());
    all
}

/// Not a test: the measuring tool of P6 and P7 (`K0071_OUT=<folder> scenarios --ignored k0071_frames`). For each of the three effects of the W3 videos (the red slide gives way to the blue one, 1280 x 720
/// as the videos) and each length, the picture at every 33 ms of the transition (the video's frame step) is saved as `<folder>/<effect>-<length>/<n>.png`, to be compared with the video's frames.
pub(crate) fn tools() -> Vec<(&'static str, fn())> {
    vec![("pptx::k0071_frames_dump", frames_dump)]
}

/// An entrance effect (fade in) of `shape`.
fn fade_in(shape: ibis_doc_model::ShapeId, start: AnimationStart, delay: u32, duration: u32) -> Animation {
    use ibis_doc_model::{AnimationAfterEffect, AnimationClass, AnimationLook, AnimationRepeat, AnimationTrigger};
    Animation {
        shape,
        class: AnimationClass::Entrance,
        start,
        look: AnimationLook::Fade,
        delay,
        duration,
        preset: (10, 0),
        repeat_count: AnimationRepeat::None,
        auto_reverse: false,
        rewind: false,
        accel: 0,
        decel: 0,
        after_effect: AnimationAfterEffect::Hold,
        trigger: AnimationTrigger::None,
        paragraph: None,
        chars: None,
        text_unit: None,
        path: Vec::new(),
        chart_element: None,
        chart_build: None,
        dgm_element: None,
        dgm_build: None,
        behaviors: Vec::new(),
    }
}

fn solid(r: u8, g: u8, b: u8) -> Fill {
    Fill::Solid(Color::opaque(Rgb::from_rgb(r, g, b)))
}

/// Both clocks: the simulated one (timers) and real time (the animations' clock).
fn elapse(s: &mut Scenario, ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
    s.wait(ms);
}

/// How red the pictured slide is (0 white, 1 full red), over the whole picture: the red box fading in or out is measured as the drop of the green
/// channel from the white paper.
fn redness(path: std::path::PathBuf) -> f64 {
    let img = image::open(path).unwrap().to_rgba8();
    let total: u64 = img.pixels().filter(|p| p[0] > 200).map(|p| (255 - p[1]) as u64).sum();
    total as f64
}

/// Slide 2 of the sample as a white slide with its first shape a red box with one entrance fade (`start`, no delay, 1 s) and a transition `effect`
/// of 1.5 s; the show started on slide 1 and moved to slide 2. The picture is taken `ms` after that.
fn picture_after_the_move(start: AnimationStart, ms: u64) -> f64 {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(960., 540.);
    let (first, second, shape) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[1].id, e.presentation().slides[1].shapes[0].id));
    s.update(|e, _, cx| {
        e.run(
            vec![
                Command::SetBackground { slide: first, fill: solid(255, 255, 255) },
                Command::SetBackground { slide: second, fill: solid(255, 255, 255) },
                Command::SetFill { slide: second, shape, fill: solid(255, 0, 0) },
                Command::SetTransition { slide: second, transition: Some(Transition { duration: 1500, ..Transition::new("push") }) },
            ],
            cx,
        )
    });
    s.update(|e, _, cx| e.run(vec![Command::SetAnimations { slide: second, animations: vec![fade_in(shape, start, 0, 1000)] }], cx));
    s.page(1);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    s.key("space");
    elapse(&mut s, ms);
    redness(s.screenshot(&format!("k0071-{ms}")))
}

/// P1: the slide comes in by a 1.5 s transition and its first effect (fade in, 直前の動作の後, 1 s) begins when the transition has ended
/// (PowerPoint's order, measured in the video: 2.04-2.22 s apart with a 2 s transition). 250 ms after the transition: the fade is a quarter through; it
/// is not yet complete, which it would be if it had begun with the transition.
fn p1_after_previous_after_transition() {
    let full = picture_after_the_move(AnimationStart::AfterPrevious, 3500);
    assert!(full > 0.0, "the red box shows at the end");
    let early = picture_after_the_move(AnimationStart::AfterPrevious, 1750);
    let share = early / full;
    assert!(share > 0.02 && share < 0.8, "250 ms after the transition the fade has just begun: {share:.2} of the finished box");
}

/// P2: the same for an effect started 直前の動作と同時 (the first of the slide).
fn p2_with_previous_after_transition() {
    let full = picture_after_the_move(AnimationStart::WithPrevious, 3500);
    let early = picture_after_the_move(AnimationStart::WithPrevious, 1750);
    let share = early / full;
    assert!(share > 0.02 && share < 0.8, "250 ms after the transition the fade has just begun: {share:.2} of the finished box");
}

/// The page the show is on (0-based) of a show started on slide 1 of `file`, `ms` of the scenario's clock after the start.
fn page_after(file: &str, ms: &[u64]) -> Vec<Option<usize>> {
    page_after_with(file, false, ms)
}

/// `page_after`; with `quick_first` slide 1 is made to move on at once and take no time (so that slide 2's own times can be read alone).
fn page_after_with(file: &str, quick_first: bool, ms: &[u64]) -> Vec<Option<usize>> {
    let mut s = Scenario::open(file);
    s.size(960., 540.);
    if quick_first {
        let first = s.with(|e, _| e.presentation().slides[0].id);
        s.update(|e, _, cx| e.run(vec![Command::SetTransition { slide: first, transition: Some(Transition { effect: String::new(), duration: 0, after: Some(0), on_click: false, ..Transition::new("") }) }], cx));
    }
    s.update(|e, _, cx| {
        let mut properties = e.presentation().show_properties.clone();
        properties.use_timings = true;
        e.run(vec![Command::SetShowProperties { properties }], cx);
    });
    s.page(1);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    let mut out = Vec::new();
    let mut done = 0;
    for &at in ms {
        s.wait(at - done);
        done = at;
        out.push(s.with(|e, _| e.presentation().slide_index(e.current_slide)));
    }
    out
}

/// P3: the file of the video's kind: slide 1 has no effect, `advTm="500"` and a leftover `p14:dur="2000"` (PowerPoint writes it even for none). The show
/// moves on after 0.5 s (a transition of no effect takes no time), not after 2.5 s.
fn p3_no_effect_ignores_dur() {
    let pages = page_after("test/editing/k0071-no-effect-with-dur.pptx", &[400, 700]);
    assert_eq!(pages[0], Some(0), "not before the advance time");
    assert_eq!(pages[1], Some(1), "moved on 0.7 s after the start: the leftover p14:dur is not waited for");
}

/// P4: slide 2 of the same file has a fade of 1 s and `advTm="500"`: it moves on 0.5 s after its transition has ended (1.5 s after it came in; slide 1 is
/// made to move on at once so that only slide 2's times are read), as PowerPoint counts it from the end of the transition (measured: the 2026-11-15 video result).
fn p4_effect_then_advtm() {
    let pages = page_after_with("test/editing/k0071-no-effect-with-dur.pptx", true, &[100, 1400, 1700]);
    assert_eq!(pages[0], Some(1), "on slide 2 (slide 1 moved on at once)");
    assert_eq!(pages[1], Some(1), "still on slide 2 before the transition (1 s) and the advance time (0.5 s) are over");
    assert_eq!(pages[2], Some(2), "moved on to slide 3 after them (1.5 s)");
}

/// P5: the group of effects begins when the slide is on (the group's own times, not the transition's): 直前の動作の後 follows the effect before
/// it, 直前の動作と同時 begins with it, delays add. (The times in the video's deck: 8 effects within 0.12 s of PowerPoint's once the transition was
/// taken away.)
fn p5_group_times() {
    use ibis_doc_model::{AnimationAfterEffect, AnimationClass, AnimationLook, AnimationRepeat, AnimationTrigger, ShapeId};
    let anim = |start, delay, duration| Animation {
        shape: ShapeId(1),
        class: AnimationClass::Entrance,
        start,
        look: AnimationLook::Fade,
        delay,
        duration,
        preset: (10, 0),
        repeat_count: AnimationRepeat::None,
        auto_reverse: false,
        rewind: false,
        accel: 0,
        decel: 0,
        after_effect: AnimationAfterEffect::Hold,
        trigger: AnimationTrigger::None,
        paragraph: None,
        chars: None,
        text_unit: None,
        path: Vec::new(),
        chart_element: None,
        chart_build: None,
        dgm_element: None,
        dgm_build: None,
        behaviors: Vec::new(),
    };
    let animations = [
        anim(AnimationStart::AfterPrevious, 0, 1000),
        anim(AnimationStart::WithPrevious, 250, 500),
        anim(AnimationStart::AfterPrevious, 100, 400),
        anim(AnimationStart::OnClick, 0, 300),
    ];
    let groups = crate::slideshow::animation_groups(&animations);
    assert_eq!(groups.len(), 2, "the click starts a second group");
    assert!(groups[0].auto && !groups[1].auto);
    assert_eq!(groups[0].effects, [(0, 0, 1000), (1, 250, 750), (2, 1100, 1500)], "begin and end after the group starts");
    assert_eq!(groups[1].effects, [(3, 0, 300)]);
}

/// A red slide that gives way to a blue one by `effect` over `duration` ms, in a 1280 x 720 show (as the videos of K0071's W3 are).
fn red_to_blue(effect: &str, duration: u32) -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1280., 720.);
    let (first, second) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[1].id));
    let shapes = s.with(|e, _| (e.presentation().slides[0].shapes.iter().map(|x| x.id).collect::<Vec<_>>(), e.presentation().slides[1].shapes.iter().map(|x| x.id).collect::<Vec<_>>()));
    s.update(|e, _, cx| {
        e.run(
            vec![
                Command::DeleteShape { slide: first, shapes: shapes.0.clone(), with_attached: true },
                Command::DeleteShape { slide: second, shapes: shapes.1.clone(), with_attached: true },
                Command::SetBackground { slide: first, fill: solid(255, 0, 0) },
                Command::SetBackground { slide: second, fill: solid(0, 0, 255) },
                Command::SetTransition { slide: second, transition: Some(Transition { duration, ..Transition::new(effect) }) },
            ],
            cx,
        )
    });
    s.page(1);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    s.key("space");
    s
}

/// The picture of the show `ms` into the transition (the slide show's toolbar at the bottom is cut off).
fn show_at(s: &mut Scenario, ms: f32) -> image::RgbaImage {
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.transition_at = Some(ms);
        }
        cx.notify();
    });
    s.settle();
    let img = image::open(s.screenshot(&format!("k0071-{ms:.0}"))).unwrap().to_rgba8();
    let keep = img.height() * 9 / 10;
    image::imageops::crop_imm(&img, 0, 0, img.width(), keep).to_image()
}

/// The share of the picture that is a red or a blue slide made darker (a shaded surface: 150 to 244 of 255 in its own channel, the others almost none), the share that is white, and the darkest
/// of the shaded.
fn shading(img: &image::RgbaImage) -> (f64, f64, u8) {
    let (mut shaded, mut white, mut darkest) = (0usize, 0usize, 255u8);
    for p in img.pixels() {
        let (r, g, b) = (p[0], p[1], p[2]);
        if (g < 40 && b < 40 && (150..=244).contains(&r)) || (r < 40 && g < 40 && (150..=244).contains(&b)) {
            shaded += 1;
            darkest = darkest.min(r.max(b));
        } else if r > 200 && g > 200 && b > 200 {
            white += 1;
        }
    }
    let all = (img.width() * img.height()) as f64;
    (shaded as f64 / all, white as f64 / all, darkest)
}

/// P6: page curl (ページカール) of a red slide giving way to a blue one: PowerPoint's page that rises is shaded (a curling surface and its shadow). Over a 2 s transition, sampled every 250 ms, the most of
/// the picture that is a darker red or blue (150 to 244 of 255 in its own channel) is, in PowerPoint's videos of W3 (`w3_pageCurlDouble`, `w3_pageCurlSingle`, 1280 x 720), 0.33 for the double and
/// 0.44 for the single, and the darkest pixel 150 (0.59 of the flat page's). What 0.8.9 drew (a page that shows no shading: 0.003, the darkest 223) is far from that.
fn p6_page_curl_shadow() {
    let most = |effect: &str| {
        let mut s = red_to_blue(effect, 2000);
        (1..=7).map(|n| shading(&show_at(&mut s, n as f32 * 250.0))).fold((0.0_f64, 255u8), |m, (share, _, darkest)| (m.0.max(share), m.1.min(darkest)))
    };
    let (share, darkest) = most("pageCurlDouble");
    assert!(share > 0.10, "pageCurlDouble: at most {share:.4} of the picture is a shaded surface (PowerPoint's 0.33)");
    assert!(darkest < 215, "pageCurlDouble: the darkest shaded pixel is {darkest} (PowerPoint's 150)");
    let (share, _) = most("pageCurlSingle");
    assert!(share > 0.20, "pageCurlSingle: at most {share:.4} of the picture is a shaded surface (PowerPoint's 0.44)");
}

/// P7: origami of a 2 s transition, a red old slide and a blue new one. PowerPoint's crane (W3, `w3_origami.mp4`): the motion is 1.68 s long by the video (pure blue at 1.65 s from the first change; the
/// author's 1.88 s counts from the first frame), every face of the crane is the old slide's red made darker (no white: the white share is 0; the shaded red is up to 0.37 of the picture, 0.17 to 0.23 in the
/// middle of the motion), and the new slide is whole at the end. What 0.8.9 drew had white backs (0.057 of the picture) and almost no shading (0.004).
fn p7_origami_end() {
    let mut s = red_to_blue("origami", 2000);
    let (mut share, mut white) = (0.0_f64, 0.0_f64);
    for n in 1..=7 {
        let (sh, wh, _) = shading(&show_at(&mut s, n as f32 * 250.0));
        share = share.max(sh);
        white = white.max(wh);
    }
    assert!(white < 0.003, "the crane has white faces: {white:.4} of the picture is white (PowerPoint's crane of a red slide is red: 0)");
    assert!(share > 0.10, "only {share:.4} of the picture is the crane's shaded red at most (PowerPoint's 0.23 in the middle, 0.37 at most)");
    // What is not the new slide's blue: the crane (shaded red or not).
    let not_blue = |img: &image::RgbaImage| img.pixels().filter(|p| !(p[2] > 240 && p[0] < 15 && p[1] < 15)).count() as f64 / (img.width() * img.height()) as f64;
    assert!(not_blue(&show_at(&mut s, 1500.0)) > 0.005, "origami has already ended at 1.5 s: PowerPoint's crane is still on the screen (0.04 of it)");
    assert!(not_blue(&show_at(&mut s, 2000.0)) < 0.005, "the new slide is whole at the end");
    // The crane's tail: the crane leaves through the picture's corner, and what is left of it goes as PowerPoint's does, to a frame. PowerPoint's videos of W3 (`w3_origami.mp4`, 1280 x 720, the frames 33 ms
    // apart, a transition of 2 s; the first change of the picture at the table's row 14, as `ORIGAMI_POSE` has it): the picture's pixels that are not the new slide's blue (320 x 180 of them) fall
    // below 580 at row 63 (582 pixels at 63, 859 at 62) and the last is gone at row 68 (49 at 66, 6 at 67). The row is (12 + 60 t) of the transition's fraction t: 0.85 and 0.933 of its time. 0.8.9's
    // table left 365 pixels at 60 (PowerPoint's 1390): below 580 at row 59, 0.783 of the time, and the last pixel went at row 66, 0.9.
    drop(s);
    for duration in [1000u32, 2000] {
        let mut s = red_to_blue("origami", duration);
        let (mut below, mut gone) = (None, None);
        for n in 0.. {
            let ms = n as f32 * 33.0;
            if ms > duration as f32 + 300.0 || gone.is_some() {
                break;
            }
            if ms < 0.5 * duration as f32 {
                continue;
            }
            let pixels = crane_pixels(&show_at(&mut s, ms));
            if below.is_none() && pixels < 580 {
                below = Some(ms);
            }
            if pixels == 0 {
                gone = Some(ms);
            }
        }
        let (below, gone) = (below.expect("the crane thins out"), gone.expect("the crane leaves"));
        let d = duration as f32;
        let row = |ms: f32| 12.0 + 60.0 * ms / d;
        assert!((row(below) - 63.0).abs() <= 1.5, "{duration} ms: the crane is down to 580 pixels at {below} ms, row {:.1} (PowerPoint's row 63)", row(below));
        assert!((67.0..=69.0).contains(&row(gone)), "{duration} ms: the crane's last pixel goes at {gone} ms, row {:.1} (PowerPoint's 67 to 68)", row(gone));
    }
}

/// How many of the video's pixels (the screenshot cut into cells, 320 across) the crane is on: a cell is the crane's when 10 of its 64 pixels are not the new slide's blue (a sixth of a video pixel).
fn crane_pixels(img: &image::RgbaImage) -> usize {
    let cell = (img.width() / 320).max(1);
    let per_cell = ((cell * cell) as f32 * 10.0 / 64.0).ceil() as u32;
    let mut count = 0;
    for cy in 0..img.height() / cell {
        for cx in 0..img.width() / cell {
            let mut other = 0;
            for y in cy * cell..(cy + 1) * cell {
                for x in cx * cell..(cx + 1) * cell {
                    let p = img.get_pixel(x, y);
                    if !(p[2] > 240 && p[0] < 15 && p[1] < 15) {
                        other += 1;
                    }
                }
            }
            if other >= per_cell {
                count += 1;
            }
        }
    }
    count
}

fn frames_dump() {
    let Some(out) = std::env::var_os("K0071_OUT").map(std::path::PathBuf::from) else { return };
    for effect in ["pageCurlDouble", "pageCurlSingle", "origami"] {
        for duration in [1000u32, 2000] {
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            s.size(1280., 720.);
            let (first, second) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[1].id));
            let shapes = s.with(|e, _| (e.presentation().slides[0].shapes.iter().map(|x| x.id).collect::<Vec<_>>(), e.presentation().slides[1].shapes.iter().map(|x| x.id).collect::<Vec<_>>()));
            s.update(|e, _, cx| {
                e.run(
                    vec![
                        Command::DeleteShape { slide: first, shapes: shapes.0.clone(), with_attached: true },
                        Command::DeleteShape { slide: second, shapes: shapes.1.clone(), with_attached: true },
                        Command::SetBackground { slide: first, fill: solid(255, 0, 0) },
                        Command::SetBackground { slide: second, fill: solid(0, 0, 255) },
                        Command::SetTransition { slide: second, transition: Some(Transition { duration, ..Transition::new(effect) }) },
                    ],
                    cx,
                )
            });
            s.page(1);
            s.update(|e, w, cx| e.start_slideshow(w, cx));
            s.settle();
            s.key("space");
            let dir = out.join(format!("{effect}-{duration}"));
            std::fs::create_dir_all(&dir).unwrap();
            let steps = (duration + 400) / 33;
            for n in 0..=steps {
                let ms = (n * 33) as f32;
                s.update(|e, _, cx| {
                    if let Some(show) = e.slideshow_mut() {
                        show.transition_at = Some(ms);
                    }
                    cx.notify();
                });
                s.settle();
                let shot = s.screenshot(&format!("k0071-dump-{n:03}"));
                std::fs::copy(&shot, dir.join(format!("{n:03}.png"))).unwrap();
                let _ = std::fs::remove_file(&shot);
            }
        }
    }
}
