// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #89 (2026-12-02, 開始 スライドイン entr/7 "was not drawn at all"): a shape that comes in from outside the slide, from any of the 8 sides, is drawn whole at every
//! moment (`p:anim` of `ppt_x` and `ppt_y`, linear, as PowerPoint writes them in `anim291d2.pptx`; PowerPoint's video of it was compared by pixels
//! in `scripts/transition-fit/k89_review.py`). The paint of the moving shape was replayed from a cache whose primitives' content masks moved with the
//! shape, so a shape coming in from outside showed only the strip it had moved since the picture before (or nothing).
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::animation_preset::BehaviorTime;
use ibis_doc_model::{AnimBehavior, AnimationLook, BehaviorKind, Color, Command, Fill, Rgb};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("pptx::k89_slide_in_from_every_side_is_drawn_whole_at_every_moment", slide_in_is_whole)]
}

fn anim(attr: &str, from: &str, to: &str) -> AnimBehavior {
    AnimBehavior {
        kind: BehaviorKind::Anim { attr: attr.into(), keys: vec![(0, from.into()), (100_000, to.into())], formula: None, discrete: false },
        begin: 0,
        dur: 2000,
        time: BehaviorTime::default(),
    }
}

/// The bounding box of the red pixels of the screenshot, (left, top, right, bottom), or None.
fn red_box(path: std::path::PathBuf) -> (Option<(i32, i32, i32, i32)>, (i32, i32)) {
    let img = image::open(path).unwrap().to_rgba8();
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for (x, y, p) in img.enumerate_pixels() {
        if p[0] > 200 && p[1] < 60 && p[2] < 60 {
            let (x, y) = (x as i32, y as i32);
            b = Some(b.map_or((x, y, x, y), |(l, t, r, bo)| (l.min(x), t.min(y), r.max(x), bo.max(y))));
        }
    }
    (b, (img.width() as i32, img.height() as i32))
}

fn frame_at(s: &mut Scenario, ms: f32, name: &str) -> (Option<(i32, i32, i32, i32)>, (i32, i32)) {
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.anim_at = Some(ms);
        }
        cx.notify();
    });
    s.settle();
    red_box(s.screenshot(name))
}

/// The eight directions as the starting values of (`ppt_x`, `ppt_y`): the shape's own place, or a side of the slide with the shape just outside.
fn slide_in_is_whole() {
    let sides: [(&str, &str, &str); 8] = [
        ("top", "#ppt_x", "0-#ppt_h/2"),
        ("right", "1+#ppt_w/2", "#ppt_y"),
        ("bottom", "#ppt_x", "1+#ppt_h/2"),
        ("left", "0-#ppt_w/2", "#ppt_y"),
        ("top-left", "0-#ppt_w/2", "0-#ppt_h/2"),
        ("top-right", "1+#ppt_w/2", "0-#ppt_h/2"),
        ("bottom-left", "0-#ppt_w/2", "1+#ppt_h/2"),
        ("bottom-right", "1+#ppt_w/2", "1+#ppt_h/2"),
    ];
    for (name, fx, fy) in sides {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(960., 540.);
        let (slide, shape) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[0].shapes[0].id));
        s.update(|e, _, cx| {
            e.run(
                vec![
                    Command::SetBackground { slide, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(255, 255, 255))) },
                    Command::SetFill { slide, shape, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(255, 0, 0))) },
                ],
                cx,
            )
        });
        s.select_shape(0);
        s.toolbar_menu("motion", "pptx.animation.in.appear");
        s.update(|e, _, cx| {
            let mut all = e.slide().animations.clone();
            let a = &mut all[0];
            a.look = AnimationLook::Preset;
            a.preset = (2, 0);
            a.duration = 2000;
            a.delay = 0;
            a.accel = 0;
            a.decel = 0;
            a.behaviors = vec![
                AnimBehavior { kind: BehaviorKind::Set { attr: "style.visibility".into(), value: "visible".into() }, begin: 0, dur: 1, time: BehaviorTime::default() },
                anim("ppt_x", fx, "#ppt_x"),
                anim("ppt_y", fy, "#ppt_y"),
            ];
            e.run(vec![Command::SetAnimations { slide, animations: all }], cx);
        });
        s.update(|e, w, cx| e.start_slideshow(w, cx));
        s.settle();
        s.key("space");
        let (rest, (w, h)) = frame_at(&mut s, 2500.0, &format!("k89-slide-in-{name}-end"));
        let (l, t, r, b) = rest.unwrap_or_else(|| panic!("{name}: no red box at the end"));
        let (bw, bh) = (r - l + 1, b - t + 1);
        // Where the box is after `p` of the time: its own place plus what is left of the way from the start (centre fractions of the slide).
        let (cx0, cy0) = ((l + r) as f64 / 2.0 / w as f64, (t + b) as f64 / 2.0 / h as f64);
        let (fw, fh) = (bw as f64 / w as f64, bh as f64 / h as f64);
        let start = |f: &str, own: f64, size: f64| match f {
            "#ppt_x" | "#ppt_y" => own,
            "1+#ppt_w/2" | "1+#ppt_h/2" => 1.0 + size / 2.0,
            _ => 0.0 - size / 2.0,
        };
        let (sx, sy) = (start(fx, cx0, fw), start(fy, cy0, fh));
        for p in [0.25_f64, 0.5, 0.75] {
            let (cx, cy) = (cx0 + (sx - cx0) * (1.0 - p), cy0 + (sy - cy0) * (1.0 - p));
            // The part of the box inside the slide.
            let exp = (
                ((cx - fw / 2.0) * w as f64).max(0.0),
                ((cy - fh / 2.0) * h as f64).max(0.0),
                ((cx + fw / 2.0) * w as f64).min(w as f64),
                ((cy + fh / 2.0) * h as f64).min(h as f64),
            );
            let seen = frame_at(&mut s, (2000.0 * p) as f32, &format!("k89-slide-in-{name}-{}", (p * 100.0) as i32)).0;
            if exp.2 - exp.0 < 4.0 || exp.3 - exp.1 < 4.0 {
                continue;
            }
            let (sl, st, sr, sb) = seen.unwrap_or_else(|| panic!("{name} at {p}: nothing drawn, expected {exp:?}"));
            let near = |a: i32, e: f64| (a as f64 - e).abs() <= 4.0;
            assert!(near(sl, exp.0) && near(st, exp.1) && near(sr + 1, exp.2) && near(sb + 1, exp.3), "{name} at {p}: drawn {:?}, expected {exp:?}", (sl, st, sr + 1, sb + 1));
        }
    }
}
