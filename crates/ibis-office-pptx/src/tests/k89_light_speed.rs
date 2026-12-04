// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #89 (2026-12-04, 開始 ライト スピード entr/75 "the box is cut straight at its left and right, and its text is not drawn"): while the shape leans (`xshear`) and is
//! squeezed (`animScale`) it is painted into a picture of its own and the picture is what is drawn resized. The picture was the frame's size (and a margin for the line), so the
//! corners that the lean takes out of the frame were cut off straight, and the text of the leaning box was not in the frame's picture. The frame at the top of the lean shows the
//! box as a parallelogram (its left and its right side slanted, not upright) with its text on it, as PowerPoint's video of it does (`anim291d2.pptx`, slide 75).
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("pptx::k89_light_speed_is_a_parallelogram_with_its_text_at_the_top_of_the_lean", light_speed_leans_whole)]
}

/// The blue pixels of the screenshot as rows: for each row with blue in it, `(y, leftmost x, rightmost x)`; and how many white pixels (the text) lie among them.
fn read(path: std::path::PathBuf) -> (Vec<(i32, i32, i32)>, usize) {
    let img = image::open(path).unwrap().to_rgba8();
    let blue = |p: &image::Rgba<u8>| p[0] < 40 && p[1] > 50 && p[1] < 120 && p[2] > 150;
    let mut rows = Vec::new();
    let mut white = 0;
    // (The bar of the slide show's buttons at the bottom is not part of the slide.)
    for y in 0..img.height().saturating_sub(120) {
        let xs: Vec<u32> = (0..img.width()).filter(|&x| blue(img.get_pixel(x, y))).collect();
        if let (Some(&l), Some(&r)) = (xs.first(), xs.last()) {
            rows.push((y as i32, l as i32, r as i32));
            white += (l..=r).filter(|&x| img.get_pixel(x, y).0[..3].iter().all(|&c| c > 200)).count();
        }
    }
    (rows, white)
}

/// The frame of `test/editing/k89-light-speed.pptx` (slide 75 of the audit deck `anim291d2.pptx`: a blue box with "Abc あいう えお", ライト スピード after 1.5 s: it flies in from the left in
/// 1.2 s, then leans (`xshear` 0 to -1 and back), is squeezed to 80 % of its width and moved right by a third of its height and a tenth of its width, 0.4 s each way) at `ms`.
fn frame(s: &mut Scenario, ms: f32, name: &str) -> (Vec<(i32, i32, i32)>, usize) {
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.anim_at = Some(ms);
        }
        cx.notify();
    });
    s.settle();
    read(s.screenshot(name))
}

fn light_speed_leans_whole() {
    let mut s = Scenario::open("test/editing/k89-light-speed.pptx");
    s.size(960., 540.);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    // Before the lean (the box has come in and stands still, 1.5 s + 1.2 s): upright, with its text.
    let (rows, white) = frame(&mut s, 2700.0, "k89-light-speed-upright");
    assert!(rows.len() > 40, "the box is drawn before the lean: {} rows", rows.len());
    assert!(white > 100, "the text is drawn before the lean: {white} white pixels");
    // The top of the lean (1.5 s + 1.2 s + 0.4 s): the box is a parallelogram with its text on it.
    for (ms, name) in [(3100.0, "k89-light-speed-lean-top"), (3000.0, "k89-light-speed-lean-0"), (3200.0, "k89-light-speed-lean-1")] {
        let (rows, white) = frame(&mut s, ms, name);
        assert!(rows.len() > 40, "{ms}: the box is drawn: {} rows", rows.len());
        let (top, bottom) = (rows[2], rows[rows.len() - 3]);
        let height = (bottom.0 - top.0) as f32;
        // Leaning: each side runs from the top's x to the bottom's x, a slant of a good part of the box's height, not upright (not cut straight).
        let left = (top.1 - bottom.1).abs() as f32;
        let right = (top.2 - bottom.2).abs() as f32;
        assert!(left > 0.3 * height, "{ms}: the left side is slanted, not upright: top {top:?}, bottom {bottom:?}");
        assert!(right > 0.3 * height, "{ms}: the right side is slanted too: top {top:?}, bottom {bottom:?}");
        // Each side is one straight slant (no step where a cut was): the edge at the middle is where the straight line from the top to the bottom puts it.
        let mid = rows[rows.len() / 2];
        let (el, er) = ((top.1 + bottom.1) as f32 / 2.0, (top.2 + bottom.2) as f32 / 2.0);
        assert!((mid.1 as f32 - el).abs() < 0.05 * height + 3.0, "{ms}: the left side is one straight slant: {mid:?}, {top:?}, {bottom:?}");
        assert!((mid.2 as f32 - er).abs() < 0.05 * height + 3.0, "{ms}: the right side is one straight slant: {mid:?}, {top:?}, {bottom:?}");
        // The text is on the leaning box.
        assert!(white > 100, "{ms}: the text is drawn on the leaning box: {white} white pixels");
    }
}
