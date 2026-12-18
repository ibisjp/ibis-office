// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0220: PowerPoint slideshow cumulative timing, automatic animation waiting, manual interaction
//! regression, and origami transition pixel/duration checks (design: `tasks/doc/test-design/K0220-pptx-slideshow-timing.md`,
//! PowerPoint 365 truth: `tasks/doc/test-design/K0220-powerpoint-truth.md`).
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{
    Animation, AnimationAfterEffect, AnimationClass, AnimationLook, AnimationRepeat, AnimationStart, AnimationTrigger,
    Color, Command, EmuRect, Fill, Rgb, Shape, ShapeId, Slide, SlideId, Transition,
};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::k0220_t04_twelve_slide_auto_advance_has_zero_cumulative_drift", t04_twelve_slides_no_drift),
        ("pptx::k0220_t05_auto_advance_waits_for_automatic_animations_longer_than_advtm", t05_advtm_waits_for_auto_anim),
        ("pptx::k0220_t08_manual_click_blank_and_back_during_auto_advance", t08_manual_click_blank_back),
        ("pptx::k0220_t11_origami_pixels_and_invx_across_durations", t11_origami_pixels_and_invx),
    ]
}

fn solid(r: u8, g: u8, b: u8) -> Fill {
    Fill::Solid(Color::opaque(Rgb::from_rgb(r, g, b)))
}

fn auto_anim(shape: ShapeId, start: AnimationStart, delay: u32, duration: u32) -> Animation {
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

fn make_slide(id: SlideId, shape_id: ShapeId, transition: Transition, animations: Vec<Animation>, bg: (u8, u8, u8)) -> Slide {
    let mut slide = Slide::new(id);
    slide.background = solid(bg.0, bg.1, bg.2);
    slide.shapes.push(Shape::text_box(shape_id, EmuRect::new(914_400, 914_400, 1_828_800, 914_400), "box"));
    slide.transition = Some(transition);
    slide.animations = animations;
    slide
}

fn enable_timings(s: &mut Scenario) {
    s.update(|e, _, cx| {
        let mut props = e.presentation().show_properties.clone();
        props.use_timings = true;
        props.show_animation = true;
        e.run(vec![Command::SetShowProperties { properties: props }], cx);
    });
}

fn replace_slides(s: &mut Scenario, slides: Vec<Slide>) {
    s.update(|e, _, cx| {
        let mut pres = e.presentation().clone();
        pres.slides = slides;
        e.current_slide = pres.slides[0].id;
        e.document.presentation_mut().slides = pres.slides;
        cx.notify();
    });
}

/// K0220 T04: 12-slide deck matching T01 PowerPoint truth (`S1(none, 1500) -> S2(fade 500, 1500) ->
/// S3(push 700, 1500, anim 1000)` x 4 cycles, theoretical sum 22,800 ms) advances on schedule at every
/// slide boundary without negative cumulative drift and reaches the end screen after slide 12.
fn t04_twelve_slides_no_drift() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(960., 540.);
    let mut slides = Vec::new();
    let mut expected_ends: Vec<u64> = Vec::new();
    let mut sum = 0u64;
    for i in 0..12u64 {
        let sid = SlideId(1000 + i);
        let shid = ShapeId(2000 + i);
        let (tr, anims, dur) = match i % 3 {
            0 => {
                let anims = if i == 0 { Vec::new() } else { vec![auto_anim(shid, AnimationStart::WithPrevious, 0, 800)] };
                (Transition { effect: String::new(), duration: 0, after: Some(1500), on_click: true, direction: None, sound: None }, anims, 1500u64)
            }
            1 => (Transition { effect: "fade".into(), duration: 500, after: Some(1500), on_click: true, direction: None, sound: None }, Vec::new(), 2000u64),
            _ => (
                Transition { effect: "push".into(), duration: 700, after: Some(1500), on_click: true, direction: Some("l".into()), sound: None },
                vec![auto_anim(shid, AnimationStart::WithPrevious, 0, 1000)],
                2200u64,
            ),
        };
        sum += dur;
        expected_ends.push(sum);
        slides.push(make_slide(sid, shid, tr, anims, (240, 240, 240)));
    }
    assert_eq!(sum, 22_800);
    replace_slides(&mut s, slides);
    enable_timings(&mut s);

    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();

    let mut elapsed = 0u64;
    for (idx, &end_ms) in expected_ends.iter().enumerate() {
        let before_ms = end_ms - 50;
        s.wait(before_ms - elapsed);
        elapsed = before_ms;
        let cur = s.with(|e, _| e.presentation().slide_index(e.current_slide));
        assert_eq!(cur, Some(idx), "slide {} should still be active at {elapsed} ms (expected end {end_ms} ms)", idx + 1);

        let after_ms = end_ms + 20;
        s.wait(after_ms - elapsed);
        elapsed = after_ms;
        if idx + 1 < 12 {
            let next = s.with(|e, _| e.presentation().slide_index(e.current_slide));
            assert_eq!(next, Some(idx + 1), "slide {} should advance to {} by {elapsed} ms (expected {end_ms} ms)", idx + 1, idx + 2);
        } else {
            let at_end = s.with(|e, _| e.slideshow().is_some_and(|sh| sh.is_at_end()));
            assert!(at_end, "slide 12 should reach end screen by {elapsed} ms (expected {end_ms} ms)");
        }
    }
}

/// K0220 T05: Matches T03 PowerPoint 365 truth (`played_ms + max(advTm, auto_anim_ms)`):
/// `AfterPrevious` 3000 ms, `WithPrevious` 3000 ms, and `fade 500 + WithPrevious 2000 ms` all wait for
/// the automatic animation to finish even when `advTm` is 1000 ms, while `show_animation = false` uses `advTm` alone.
fn t05_advtm_waits_for_auto_anim() {
    // Unit-level verification of `auto_advance_delay_ms`.
    let s_after = make_slide(
        SlideId(1),
        ShapeId(1),
        Transition { effect: String::new(), duration: 0, after: Some(1000), on_click: true, direction: None, sound: None },
        vec![auto_anim(ShapeId(1), AnimationStart::AfterPrevious, 0, 3000)],
        (255, 255, 255),
    );
    assert_eq!(crate::slideshow::auto_advance_delay_ms(&s_after, true), Some(3000));
    assert_eq!(crate::slideshow::auto_advance_delay_ms(&s_after, false), Some(1000));

    let s_fade_with = make_slide(
        SlideId(2),
        ShapeId(2),
        Transition { effect: "fade".into(), duration: 500, after: Some(1000), on_click: true, direction: None, sound: None },
        vec![auto_anim(ShapeId(2), AnimationStart::WithPrevious, 200, 1800)],
        (255, 255, 255),
    );
    assert_eq!(crate::slideshow::auto_advance_delay_ms(&s_fade_with, true), Some(2500));
    assert_eq!(crate::slideshow::auto_advance_delay_ms(&s_fade_with, false), Some(1500));

    // Click-triggered animations do not block auto-advance.
    let s_click = make_slide(
        SlideId(3),
        ShapeId(3),
        Transition { effect: String::new(), duration: 0, after: Some(1000), on_click: true, direction: None, sound: None },
        vec![auto_anim(ShapeId(3), AnimationStart::OnClick, 0, 5000)],
        (255, 255, 255),
    );
    assert_eq!(crate::slideshow::auto_advance_delay_ms(&s_click, true), Some(1000));

    // Scenario verification matching T03 slides S1..S6.
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(960., 540.);
    let slides = vec![
        // S1: none / advTm=1000 / afterEffect 3000ms -> 3000ms
        make_slide(
            SlideId(201),
            ShapeId(301),
            Transition { effect: String::new(), duration: 0, after: Some(1000), on_click: true, direction: None, sound: None },
            vec![auto_anim(ShapeId(301), AnimationStart::AfterPrevious, 0, 3000)],
            (255, 255, 255),
        ),
        // S2: none / advTm=1000 / no anim -> 1000ms (cumulative 4000ms)
        make_slide(
            SlideId(202),
            ShapeId(302),
            Transition { effect: String::new(), duration: 0, after: Some(1000), on_click: true, direction: None, sound: None },
            Vec::new(),
            (245, 245, 245),
        ),
        // S3: none / advTm=1000 / withEffect 3000ms -> 3000ms (cumulative 7000ms)
        make_slide(
            SlideId(203),
            ShapeId(303),
            Transition { effect: String::new(), duration: 0, after: Some(1000), on_click: true, direction: None, sound: None },
            vec![auto_anim(ShapeId(303), AnimationStart::WithPrevious, 0, 3000)],
            (255, 255, 255),
        ),
        // S4: fade 500ms / advTm=1000 / withEffect 2000ms -> 2500ms (cumulative 9500ms)
        make_slide(
            SlideId(204),
            ShapeId(304),
            Transition { effect: "fade".into(), duration: 500, after: Some(1000), on_click: true, direction: None, sound: None },
            vec![auto_anim(ShapeId(304), AnimationStart::WithPrevious, 0, 2000)],
            (245, 245, 245),
        ),
        // S5: end target
        make_slide(
            SlideId(205),
            ShapeId(305),
            Transition { effect: String::new(), duration: 0, after: None, on_click: true, direction: None, sound: None },
            Vec::new(),
            (255, 255, 255),
        ),
    ];
    replace_slides(&mut s, slides);
    enable_timings(&mut s);

    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();

    // S1: still on S1 at 1500 ms (past advTm=1000 ms) and 2900 ms, advances to S2 by 3100 ms.
    s.wait(1500);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(0), "S1 waits for 3000 ms afterEffect");
    s.wait(1400);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(0), "S1 still playing at 2900 ms");
    s.wait(200);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(1), "S1 advanced at 3000 ms");

    // S2 (no anim, advTm=1000): advances by 4100 ms total (+1000 ms from 3100 ms).
    s.wait(1000);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(2), "S2 advanced after 1000 ms");

    // S3 (withEffect 3000ms, advTm=1000): still on S3 at +1500 ms, advances at +3000 ms.
    s.wait(1500);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(2), "S3 waits for 3000 ms withEffect");
    s.wait(1600);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(3), "S3 advanced at 3000 ms");

    // S4 (fade 500 + withEffect 2000ms, advTm=1000): still on S4 at +2000 ms, advances by +2600 ms.
    s.wait(2000);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(3), "S4 waits for fade 500 + anim 2000");
    s.wait(600);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(4), "S4 advanced after 2500 ms");
}

/// K0220 T08: Manual advance during an auto-advancing slide cancels the old timer (no double advance),
/// blank screen (B) suppresses auto-advance while active, and stepping back moves to the previous slide.
fn t08_manual_click_blank_back() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(960., 540.);
    let slides = vec![
        make_slide(SlideId(401), ShapeId(501), Transition { effect: String::new(), duration: 0, after: Some(2000), on_click: true, direction: None, sound: None }, Vec::new(), (255, 255, 255)),
        make_slide(SlideId(402), ShapeId(502), Transition { effect: String::new(), duration: 0, after: Some(2000), on_click: true, direction: None, sound: None }, Vec::new(), (240, 240, 240)),
        make_slide(SlideId(403), ShapeId(503), Transition { effect: String::new(), duration: 0, after: Some(2000), on_click: true, direction: None, sound: None }, Vec::new(), (225, 225, 225)),
    ];
    replace_slides(&mut s, slides);
    enable_timings(&mut s);

    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();

    // Advance manually at 1000 ms (before slide 1's 2000 ms timer fires).
    s.wait(1000);
    s.update(|e, w, cx| e.step_slideshow(true, w, cx));
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(1), "manual advance to slide 2");

    // 1500 ms later (2500 ms since start, 1500 ms on slide 2): slide 1's old timer must NOT double-advance slide 2.
    s.wait(1500);
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(1), "old slide 1 timer did not fire on slide 2");

    // Blank screen (B) prevents slide 2's timer from advancing.
    s.update(|e, _, cx| e.blank_slideshow(0x000000, cx));
    s.wait(1000);
    assert_eq!(s.with(|e, _| e.slideshow_blank()), Some(0x000000), "still blank");
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(1), "blank screen suppressed auto-advance");

    // Unblank, then step back to slide 1.
    s.update(|e, _, cx| e.blank_slideshow(0x000000, cx));
    s.update(|e, w, cx| e.step_slideshow(false, w, cx));
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(0), "step back returned to slide 1");
}

/// K0220 T11: Origami pixel check across durations (1000, 2000, 3000 ms) and both normal and `invX="1"`
/// directions: crane pixels remain visible through 85% of `dur` and are completely gone by 95% (`frame >= 68`).
fn t11_origami_pixels_and_invx() {
    let not_blue = |img: &image::RgbaImage| -> f64 {
        let keep = img.height() * 9 / 10;
        let mut other = 0usize;
        for y in 0..keep {
            for x in 0..img.width() {
                let p = img.get_pixel(x, y);
                if !(p[2] > 240 && p[0] < 15 && p[1] < 15) {
                    other += 1;
                }
            }
        }
        other as f64 / (img.width() * keep) as f64
    };

    for (duration, direction) in [(1000u32, None), (2000, None), (3000, None), (2000, Some("invX".to_string()))] {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1280., 720.);
        let mut s1 = Slide::new(SlideId(601));
        s1.background = solid(255, 0, 0);
        let mut s2 = Slide::new(SlideId(602));
        s2.background = solid(0, 0, 255);
        s2.transition = Some(Transition { effect: "origami".into(), direction: direction.clone(), duration, on_click: true, after: None, sound: None });
        replace_slides(&mut s, vec![s1, s2]);

        s.update(|e, w, cx| e.start_slideshow(w, cx));
        s.settle();
        s.key("space");

        let sample = |s: &mut Scenario, frac: f32| -> f64 {
            let ms = duration as f32 * frac;
            s.update(|e, _, cx| {
                if let Some(show) = e.slideshow_mut() {
                    show.transition_at = Some(ms);
                }
                cx.notify();
            });
            s.settle();
            let img = image::open(s.screenshot(&format!("k0220-origami-{duration}-{frac:.2}"))).unwrap().to_rgba8();
            not_blue(&img)
        };

        let mid = sample(&mut s, 0.50);
        let tail = sample(&mut s, 0.85);
        let end = sample(&mut s, 0.95);
        assert!(mid > 0.05, "origami {duration} ms dir={direction:?}: crane visible at 50% ({mid:.4})");
        assert!(tail > 0.002, "origami {duration} ms dir={direction:?}: crane tail still visible at 85% ({tail:.4})");
        assert!(end < 0.001, "origami {duration} ms dir={direction:?}: crane gone by 95% ({end:.4})");
    }
}
