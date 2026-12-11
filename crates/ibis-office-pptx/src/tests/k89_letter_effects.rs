// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #89 (2026-12-05, the user's five letter effects スウィッシュ・フリップ・ホイップ・展開・カラー表示, issues.xlsx row 4 H): an entrance by letters
//! (`p:iterate type="lt"`) of a shape with a box (fill and outline) plays the effect on the box first, the whole of it, and the letters after the
//! effect's delay once more, a gap (`tmPct` of the effect's time) apart. PowerPoint's video of `test/editing/k89-letter-effects.pptx` (a copy of
//! `89-five-effectsh.pptx`: delay 1.5 s, effect 2 s, tmPct 2.632 %, 16 letters in 2 lines) and of copies with the delay 0, 500 and 3000 ms: the
//! first letter ends at delay + 2000 + delay + 2000 ms, the last 15 gaps (15 × 52.6 ms) later. ibisOffice began the letters with the box (a gap
//! after it), so the text stood whole when PowerPoint's had not begun. Each letter plays in its own box (moved by its own size, turned about its own
//! middle), and the colours of カラー表示 (slide 5) are gone at their end: the box and the letters are back to their own colours.
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::k89_letter_effects_play_the_box_then_the_letters", letters_after_the_box),
        ("pptx::k89_a_letter_plays_its_effect_in_powerpoints_box_for_a_letter", letter_box),
    ]
}

/// The blue box's rows and the white (text) pixels inside it.
fn read(path: std::path::PathBuf) -> (usize, usize) {
    let img = image::open(path).unwrap().to_rgba8();
    let blue = |p: &image::Rgba<u8>| p[0] < 40 && p[1] > 50 && p[1] < 120 && p[2] > 150;
    let (mut rows, mut white) = (0, 0);
    for y in 0..img.height() {
        let xs: Vec<u32> = (0..img.width()).filter(|&x| blue(img.get_pixel(x, y))).collect();
        if let (Some(&l), Some(&r)) = (xs.first(), xs.last()) {
            rows += 1;
            white += (l..=r).filter(|&x| img.get_pixel(x, y).0[..3].iter().all(|&c| c > 200)).count();
        }
    }
    (rows, white)
}

fn frame(s: &mut Scenario, ms: f32, name: &str) -> (usize, usize) {
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.anim_at = Some(ms);
        }
        cx.notify();
    });
    s.settle();
    read(s.screenshot(name))
}

fn letters_after_the_box() {
    // The show's clock (`anim_at`) counts from the slide's start: the effect begins after its delay of 1500 ms.
    const DELAY: f32 = 1500.0;
    const D: f32 = 2000.0;
    let gap = D * 0.026_32;
    let text_begins = DELAY + D + DELAY;
    let last_ends = text_begins + 15.0 * gap + D;
    for slide in 1..=5usize {
        let mut s = Scenario::open("test/editing/k89-letter-effects.pptx");
        s.size(960., 540.);
        s.update(|e, w, cx| {
            e.show_slide_number(slide, w, cx);
            e.start_slideshow(w, cx);
        });
        s.settle();
        let (rows_end, white_end) = frame(&mut s, last_ends + 300.0, &format!("k89-letter-effects-{slide}-end"));
        assert!(rows_end > 40 && white_end > 200, "slide {slide}: the box and its text at the end: {rows_end} rows, {white_end} white pixels");
        // The box has ended its effect and the letters have not begun (PowerPoint shows the bare box here).
        let (rows, white) = frame(&mut s, text_begins - 150.0, &format!("k89-letter-effects-{slide}-bare-box"));
        assert!(rows.abs_diff(rows_end) <= 2, "slide {slide}: the box stands as at the end before the letters: {rows} rows, {rows_end} at the end");
        assert!(white * 20 < white_end, "slide {slide}: no letter before {text_begins} ms: {white} white pixels ({white_end} at the end)");
        // While the box plays its effect the text is not there either.
        let (_, white) = frame(&mut s, DELAY + D * 0.5, &format!("k89-letter-effects-{slide}-box-moving"));
        assert!(white * 20 < white_end, "slide {slide}: no letter while the box moves: {white} white pixels");
        // Half way through the letters: some are drawn, not all are where they end.
        let (_, white) = frame(&mut s, text_begins + D + 7.0 * gap, &format!("k89-letter-effects-{slide}-letters"));
        assert!(white > 0, "slide {slide}: letters drawn half way through: {white} white pixels");
        if slide == 1 {
            // スウィッシュ moves each letter by its own size about its own middle, so the letters come over the box a few at a time: of the text's
            // white inside the box, PowerPoint's video has 0.28 at text_begins + 1000 ms and 0.50 at + 1200 ms (0.75 at + 1400, all at + 1600).
            // Moved by the shape's size the letters swung above the box, out of it.
            let (_, white) = frame(&mut s, text_begins + 1100.0, "k89-letter-effects-1-swing");
            let part = white as f32 / white_end as f32;
            assert!((0.2..0.6).contains(&part), "slide 1: part of the letters over the box half way through their swing: {part} ({white} of {white_end} white pixels; PowerPoint about 0.39)");
        }
    }
}

/// The blue box (left, top, width, height) and the middle of the red letter's ink, in the picture's pixels.
fn red_letter(path: std::path::PathBuf) -> ((f32, f32, f32, f32), Option<(f32, f32)>) {
    let img = image::open(path).unwrap().to_rgba8();
    let blue = |p: &image::Rgba<u8>| p[0] < 40 && p[1] > 50 && p[1] < 120 && p[2] > 150;
    let red = |p: &image::Rgba<u8>| p[0] > 140 && p[1] < 110 && i32::from(p[0]) - i32::from(p[2]) > 60;
    let (mut bl, mut bt, mut br, mut bb) = (u32::MAX, u32::MAX, 0, 0);
    let (mut sx, mut sy, mut n) = (0.0f64, 0.0f64, 0u32);
    for (x, y, p) in img.enumerate_pixels() {
        if blue(p) {
            (bl, bt, br, bb) = (bl.min(x), bt.min(y), br.max(x), bb.max(y));
        }
        if red(p) {
            sx += f64::from(x);
            sy += f64::from(y);
            n += 1;
        }
    }
    let ink = (n >= 10).then(|| ((sx / f64::from(n)) as f32, (sy / f64::from(n)) as f32));
    ((bl as f32, bt as f32, (br - bl + 1) as f32, (bb - bt + 1) as f32), ink)
}

/// #89 (2026-12-07, F4 of issues row 4): PowerPoint plays a letter's effect in a square box, its side the diagonal of the letter's advance and
/// twice its size (`with_unit_frames`), not in the letter's cell. `test/editing/k89-letter-box.pptx` is `k89-letter-effects.pptx` with one red
/// "A" (游ゴシック 40 pt) in place of the text. PowerPoint's video of it (`CreateVideo`, 720p): スウィッシュ's bounce lifts the letter's ink
/// 58 px of 720 above where it ends at 6237 ms (0.24 of the box's height; the cell's box lifted it 28 px, 0.12), and フリップ's shift of
/// `#ppt_w*0.5` has it 56 px of 1280 right of where it ends at 5841 ms (0.088 of the box's width; the cell's box 17 px, 0.027).
fn letter_box() {
    for (slide, ms, name) in [(1usize, 6237.0f32, "swish"), (2, 5841.0, "flip")] {
        let mut s = Scenario::open("test/editing/k89-letter-box.pptx");
        s.size(960., 540.);
        s.update(|e, w, cx| {
            e.show_slide_number(slide, w, cx);
            e.start_slideshow(w, cx);
        });
        s.settle();
        let at = |s: &mut Scenario, ms: f32, tag: &str| {
            s.update(|e, _, cx| {
                if let Some(show) = e.slideshow_mut() {
                    show.anim_at = Some(ms);
                }
                cx.notify();
            });
            s.settle();
            red_letter(s.screenshot(&format!("k89-letter-box-{name}-{tag}")))
        };
        let (bx, end) = at(&mut s, 8000.0, "end");
        let (_, mid) = at(&mut s, ms, "moving");
        let (end, mid) = (end.expect("the letter at the end"), mid.expect("the letter while it moves"));
        if slide == 1 {
            let lift = (end.1 - mid.1) / bx.3;
            assert!((0.2..0.29).contains(&lift), "swish: the letter's bounce lifts it {lift} of the box's height (PowerPoint 0.24, the cell's box 0.12)");
        } else {
            let shift = (mid.0 - end.0) / bx.2;
            assert!((0.07..0.11).contains(&shift), "flip: the letter is {shift} of the box's width right of its end (PowerPoint 0.088, the cell's box 0.027)");
        }
    }
}
