// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! issue #89: every effect of PowerPoint's gallery, played as the behaviours of the file PowerPoint wrote say
//! (`test/github-issue/89/shape-animation-check.pptx`, 291 slides, one effect each; not published: the scenarios return without it).
use crate::slideshow::{ShapeMotion, motion_at, preset_reveal};
use crate::shell::scenario::Scenario;
use ibis_doc_model::{AnimationClass, AnimationLook};
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue89_every_effect_of_the_check_file_changes_what_is_drawn", every_effect_is_drawn),
        ("pptx::issue89_frames_of_the_check_file_at_set_times", frames),
        ("pptx::issue89_looks_of_the_effects_of_a_file", looks),
        ("pptx::issue89_probe_of_an_effect_of_a_file", probe),
        ("pptx::issue89_bounce_begins_from_the_last_picture_at_the_shows_own_rate", bounce_continues),
        ("pptx::issue89_gallery_effects_are_in_the_menu_and_kept_through_a_save", gallery_in_menu),
    ]
}

const FILE: &str = "test/github-issue/89/shape-animation-check.pptx";

fn present() -> bool {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(FILE).exists()
}

/// What an effect leaves drawn at `p` of its time: opacity, offset, turn, size, and the area of what a filter shows.
fn signature(a: &ibis_doc_model::Animation, p: f32) -> [i64; 8] {
    let frame = (300.0, 200.0, 360.0, 200.0);
    let slide = (960.0, 540.0);
    let from = ShapeMotion::at_rest(if a.class == AnimationClass::Entrance { 0.0 } else { 1.0 });
    let m = motion_at(a, from, p, frame, slide);
    let area = preset_reveal(a, p, frame, (f64::from(frame.2), f64::from(frame.3))).map_or(1.0, |r| r.iter().map(|(r, o)| (r[2] - r[0]) * (r[3] - r[1]) * o).sum::<f64>());
    let q = |v: f32| (v * 100.0).round() as i64;
    [q(m.opacity), q(m.dx), q(m.dy), q(m.turn), q(m.grow.0), q(m.grow.1), (area * 100.0).round() as i64, 0]
}

/// An entrance, exit or emphasis effect that is not Appear/Disappear draws something different along its way; one that does not is
/// an effect the player plays as nothing (listed in the failure). Effects the player does not draw yet are named in `UNDRAWN`.
fn every_effect_is_drawn() {
    if !present() {
        return;
    }
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(FILE)).unwrap();
    let p = ibis_formats::read(&data).unwrap();
    let mut nothing = Vec::new();
    for (i, slide) in p.slides.iter().enumerate() {
        for a in &slide.animations {
            if a.look != AnimationLook::Preset || a.class == AnimationClass::Path {
                continue;
            }
            let steps: Vec<[i64; 8]> = (0..=19).map(|k| signature(a, k as f32 / 20.0 * 0.999)).collect();
            if steps.iter().all(|s| *s == steps[0]) && a.preset.0 != 1 {
                nothing.push(format!("slide {} {:?} preset {}/{}", i + 1, a.class, a.preset.0, a.preset.1));
            }
        }
    }
    println!("effects drawn as nothing: {}", nothing.len());
    for n in &nothing {
        println!("  {n}");
    }
    assert!(nothing.len() <= UNDRAWN, "{} effects are drawn as nothing: {nothing:?}", nothing.len());
}

/// The effects that change nothing the player draws: 29 of the file's 291, found by running the check file (it was 28 and the test did not run where the
/// file is not: the file is not in the repository, `present()`). 24 emphasis effects (a colour, a font, a 3D turn or a skew only), the entrance and the
/// exit of カラー表示 (preset 27, a colour) and of ランダム効果 (24: the file holds an empty `p:anim`, PowerPoint picks an effect at each play), and the
/// entrance フラッシュ（1 回） (11), which PowerPoint saves as a lone `p:set` of `style.visibility` (an Appear: the exit of the same name does draw). See the
/// report of #89.
const UNDRAWN: usize = 29;

/// A picture of the show at set times after the click for the slides in `ANIM89_PAGES` (comma separated, 1-based; `all` for the
/// whole file), as `target/scenario/<test name>/<nn>-p<slide>-<ms>.png`.
fn frames() {
    // `ANIM89_FILE` names another file (a path under the repository, or an absolute one).
    let file = std::env::var("ANIM89_FILE").unwrap_or_else(|_| FILE.to_string());
    if file == FILE && !present() {
        return;
    }
    let pages = match std::env::var("ANIM89_PAGES") {
        Ok(p) => p,
        Err(_) if std::env::var("ANIM89_TIMES").is_ok() => String::new(),
        Err(_) => return,
    };
    let mut s = Scenario::open(&file);
    s.size(960., 540.);
    let count = s.with(|e, _| e.presentation().slides.len());
    let pages: Vec<usize> = if pages == "all" { (1..=count).collect() } else { pages.split(',').filter_map(|p| p.trim().parse().ok()).collect() };
    let times: Vec<f32> = std::env::var("ANIM89_MS").map(|v| v.split(',').filter_map(|t| t.trim().parse().ok()).collect()).unwrap_or_else(|_| vec![0.0, 150.0, 300.0, 450.0, 600.0, 900.0, 3000.0]);
    // `ANIM89_TIMES` names a file of lines `<page> <ms>,<ms>…`: the pages to play and the times of each (instead of `ANIM89_PAGES` and
    // `ANIM89_MS`).
    let per_page: Option<Vec<(usize, Vec<f32>)>> = std::env::var("ANIM89_TIMES").ok().map(|f| {
        std::fs::read_to_string(f)
            .unwrap()
            .lines()
            .filter_map(|l| {
                let (p, t) = l.split_once(' ')?;
                Some((p.parse().ok()?, t.split(',').filter_map(|t| t.trim().parse().ok()).collect()))
            })
            .collect()
    });
    let plan: Vec<(usize, Vec<f32>)> = per_page.unwrap_or_else(|| pages.into_iter().map(|p| (p, times.clone())).collect());
    for (page, times) in plan {
        // A page of 1000 and more is the slide of that number less 1000 (counted from 1) played from the start of the show as it is (its
        // effects begin by themselves); any other page is the one before the slide shown, which the space key then moves on to.
        let from_start = page >= 1000;
        s.page(if from_start { page - 1000 } else { page });
        s.update(|e, w, cx| e.start_slideshow(w, cx));
        s.settle();
        if !from_start {
            s.key("space");
        }
        let mut shots = Vec::new();
        for &ms in &times {
            s.update(|e, _, cx| {
                if let Some(show) = e.slideshow_mut() {
                    show.anim_at = Some(ms);
                    show.picture_ms = Some(crate::slideshow::COMPARE_VIDEO_PICTURE_MS);
                }
                cx.notify();
            });
            s.settle();
            shots.push(s.screenshot(&format!("p{page}-{ms:.0}")));
        }
        // One row of the frames, a third of their size: the effect at a glance.
        let tiles: Vec<image::RgbaImage> = shots.iter().map(|p| image::imageops::resize(&image::open(p).unwrap().to_rgba8(), 320, 180, image::imageops::FilterType::Triangle)).collect();
        let mut sheet = image::RgbaImage::from_pixel(tiles.len() as u32 * 324, 184, image::Rgba([90, 90, 90, 255]));
        for (i, t) in tiles.iter().enumerate() {
            image::imageops::replace(&mut sheet, t, i as i64 * 324 + 2, 2);
        }
        sheet.save(s.screenshot_path(&format!("sheet-p{page}"))).unwrap();
        s.update(|e, w, cx| e.end_slideshow(w, cx));
    }
}

/// An effect of PowerPoint's gallery that the menu had no item for (開始 and 強調 each) is put on a shape from その他の効果, has its
/// behaviours, and is saved and read back as it was.
fn gallery_in_menu() {
    for (class, key_class) in [(AnimationClass::Entrance, "entr"), (AnimationClass::Emphasis, "emph")] {
        let effect = ibis_formats::animation_catalog::effects_of(class)
            .filter(|e| !(class == AnimationClass::Entrance && ibis_doc_model::animation_preset::preset_def(e.id).is_some()))
            .find(|e| ibis_formats::animation_catalog::make(ibis_doc_model::ShapeId(0), class, e.id, e.options[0].0).is_some_and(|a| a.look == AnimationLook::Preset))
            .expect("a gallery effect");
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.select_shape(0);
        s.toolbar_menu("motion", &format!("pptx.animation.cat.{key_class}.{}", effect.id));
        let a = s.with(|e, _| e.slide().animations.first().cloned()).expect("an effect");
        assert_eq!((a.class, a.look, a.preset.0), (class, AnimationLook::Preset, effect.id));
        assert!(!a.behaviors.is_empty());
        s.save_as(&format!("test-issue89-gallery-{key_class}.pptx"));
        let back = s.reopen().slides[0].animations[0].clone();
        assert_eq!((back.look, back.preset, &back.behaviors), (AnimationLook::Preset, a.preset, &a.behaviors));
    }
}

/// `ANIM89_LOOKS=<out.tsv>` (with `ANIM89_FILE`): one line for each effect of the file, `slide class preset subtype look behaviours`,
/// to see which effects the player draws as a fade or by hand (not by their behaviours).
fn looks() {
    let Ok(out) = std::env::var("ANIM89_LOOKS") else { return };
    let file = std::env::var("ANIM89_FILE").unwrap_or_else(|_| FILE.to_string());
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(&file)).unwrap();
    let p = ibis_formats::read(&data).unwrap();
    let mut lines = Vec::new();
    for (i, slide) in p.slides.iter().enumerate() {
        for a in &slide.animations {
            lines.push(format!("{}\t{:?}\t{}\t{}\t{:?}\t{}", i + 1, a.class, a.preset.0, a.preset.1, a.look, a.behaviors.len()));
        }
    }
    std::fs::write(out, lines.join("\n")).unwrap();
}

/// `ANIM89_PROBE=<slide>` (with `ANIM89_FILE`): opacity, offset, turn and size of the first effect of that slide at 25 steps of its
/// time (a shape of 480 x 180 at (240, 180) on a slide of 960 x 540), to compare with what PowerPoint's video shows.
fn probe() {
    let Ok(slide_no) = std::env::var("ANIM89_PROBE") else { return };
    let file = std::env::var("ANIM89_FILE").unwrap_or_else(|_| FILE.to_string());
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(&file)).unwrap();
    let p = ibis_formats::read(&data).unwrap();
    let a = &p.slides[slide_no.parse::<usize>().unwrap() - 1].animations[0];
    let frame = (240.0, 180.0, 480.0, 180.0);
    let from = ShapeMotion::at_rest(if a.class == AnimationClass::Entrance { 0.0 } else { 1.0 });
    for k in 0..=24 {
        let m = motion_at(a, from, k as f32 / 24.0 * 0.9999, frame, (960.0, 540.0));
        println!("probe {k:2} op {:.3} dx {:.1} dy {:.1} turn {:.1} grow {:.3} {:.3}", m.opacity, m.dx, m.dy, m.turn, m.grow.0, m.grow.1);
    }
}

/// バウンス（終了） (slide 8 of the check file): the second and the third bounce begin from what the picture before them drew, at the rate the show draws
/// at (75 Hz, 120 Hz), not at 30 frames a second (PowerPoint's video), so that the shape does not jump where a bounce begins.
///
/// The reference is the fastest the shape moves between two pictures 1 ms apart (the same sampler, pictures 1 ms apart); a picture `P` ms apart may move it `P` times that, with some room
/// for the rounding of the effect's time to a picture (`ROOM`). The step at each begin of a behaviour (the first picture at or after it, from the picture before) is held to the same line.
/// Before the show's own rate was given (the pictures taken as 30 frames a second whatever the show drew at) the step at a begin was a picture of 33.3 ms off the last picture drawn
/// at 8.3 or 13.3 ms apart, and went over the line (the numbers are printed).
fn bounce_continues() {
    use ibis_doc_model::animation_preset::PictureInterval;
    if !present() {
        return;
    }
    const ROOM: f64 = 1.5;
    // The effect is バウンス（終了） (preset 26, an exit) of the check file: the first one in it, or the slide `ANIM89_SLIDE` of the file `ANIM89_FILE` names.
    let file = std::env::var("ANIM89_FILE").unwrap_or_else(|_| FILE.to_string());
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(&file)).unwrap();
    let p = ibis_formats::read(&data).unwrap();
    let wanted: Option<usize> = std::env::var("ANIM89_SLIDE").ok().and_then(|v| v.parse().ok());
    let (slide_no, a) = p
        .slides
        .iter()
        .enumerate()
        .filter(|(i, _)| wanted.is_none_or(|w| w == *i + 1))
        .find_map(|(i, sl)| sl.animations.iter().find(|a| a.class == AnimationClass::Exit && a.preset.0 == 26 && a.behaviors.iter().any(|b| b.begin > 0)).map(|a| (i + 1, a)))
        .expect("a bounce exit with behaviours that begin after the effect's start");
    println!("bounce: slide {slide_no} of {file}");
    let frame = (300.0, 200.0, 360.0, 200.0);
    let slide = (960.0, 540.0);
    let from = ShapeMotion::at_rest(1.0);
    let dur = f64::from(a.duration);
    let y_at = |t: f64| f64::from(motion_at(a, from, (t / dur).clamp(0.0, 1.0) as f32, frame, slide).dy);
    // The fastest step between pictures 1 ms apart, away from the begins (where the picture before is what a behaviour starts from).
    let begins: Vec<f64> = a.behaviors.iter().map(|b| f64::from(b.begin)).filter(|b| *b > 0.0).collect();
    println!("bounce: {} ms, begins {:?}", dur, begins);
    let fastest = {
        let _one = PictureInterval::set(1.0);
        (1..dur as usize)
            .filter(|t| begins.iter().all(|b| (*t as f64 - b).abs() > 2.0))
            .map(|t| (y_at(t as f64) - y_at(t as f64 - 1.0)).abs())
            .fold(0.0f64, f64::max)
    };
    assert!(fastest > 0.0, "the bounce does not move the shape");
    // The steps between pictures `step` ms apart when the behaviours see the pictures as `interval` ms apart, and the begins that jump: where the step at a begin (from the picture before it to
    // the first picture at or after it) is over `JUMP` times the bigger of the steps either side of it (a shape that goes on from the last picture drawn moves as it was moving: no step of a
    // begin is much bigger than its neighbours; one that starts from a picture 33.3 ms off jumps by the motion of the difference).
    const JUMP: f64 = 1.5;
    // A step under a fifth of the fastest motion of a picture is not a jump whatever its neighbours (the bounces at rest move by fractions of a pixel, so that a few pixels there is a multiple of them).
    const SMALL: f64 = 0.2;
    let steps = |step: f64, interval: f64| -> (f64, Vec<String>) {
        let _picture = PictureInterval::set(interval);
        let frames = (dur / step).ceil() as usize;
        let ys: Vec<f64> = (0..=frames).map(|k| y_at(k as f64 * step)).collect();
        let step_at = |k: usize| (ys[k] - ys[k - 1]).abs();
        let jumps = begins
            .iter()
            .map(|b| ((b / step).ceil() as usize).clamp(2, frames - 2))
            .filter(|&k| step_at(k) > JUMP * step_at(k - 1).max(step_at(k + 1)) + SMALL * fastest * step)
            .map(|k| format!("picture {k}: step {:.2} px, the steps either side {:.2} and {:.2} px", step_at(k), step_at(k - 1), step_at(k + 1)))
            .collect();
        ((1..ys.len()).map(step_at).fold(0.0f64, f64::max), jumps)
    };
    for hz in [75.0f64, 120.0] {
        let step = 1000.0 / hz;
        let line = fastest * step * ROOM;
        let (biggest, jumps) = steps(step, step);
        println!("bounce at {hz} Hz ({step:.2} ms): fastest {fastest:.3} px/ms, line {line:.2} px, biggest step {biggest:.2} px, begins checked {}, jumps {}", begins.len(), jumps.len());
        assert!(jumps.is_empty() && biggest <= line, "a bounce jumps at {hz} Hz: {jumps:?}; the biggest step between two pictures is {biggest:.2} px against the line {line:.2} px");
        // The test tells the old way from this one: the pictures taken as PowerPoint's video's 30 frames a second whatever the show draws at (`COMPARE_VIDEO_PICTURE_MS`) put the begin of a
        // behaviour up to a picture of 33.3 ms off what the picture before drew, and a step at a begin is over its neighbours.
        let (_, old) = steps(step, f64::from(crate::slideshow::COMPARE_VIDEO_PICTURE_MS));
        println!("bounce at {hz} Hz with the pictures taken as 30 frames a second: {} jumps, {:?}", old.len(), old.first());
        // At 75 Hz a picture is 13.3 ms and the old way's begin was off by up to 20 ms of a motion that was fast there, so its step stays near its neighbours; at 120 Hz it is off by up to 25 ms of the same motion (3 pictures) and jumps.
        if hz > 100.0 {
            assert!(!old.is_empty(), "the test does not tell the show's own pictures from the video's at {hz} Hz");
        }
    }
}
