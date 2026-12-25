// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0411 on the screen (design: tasks/doc/test-design/K0411.md; W01... are its numbers): the shapes and pictures deleted while changes are recorded, in the four displays of the changes, as Word shows
//! them (`tasks/doc/requests/K0411-word-deleted-shape-look.md`). `test/fixtures/k0411/` is one page three times: `kept`, `deleted` (each object recorded as deleted) and `gone`.
use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use image::RgbaImage;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0411_w01_all_markup_shows_the_deleted_objects_as_they_were", w01_all as fn()),
        ("docx::k0411_w02_simple_markup_leaves_them_out_and_marks_the_lines", w02_simple),
        ("docx::k0411_w03_no_markup_is_the_page_without_them", w03_none),
        ("docx::k0411_w04_the_original_is_the_page_before", w04_original),
        ("docx::k0411_w05_an_object_deleted_now_is_marked_at_once", w05_deleted_now),
        ("docx::k0411_w06_only_the_picture_in_the_line_is_struck_through", w06_struck),
        ("docx::k0411_w07_an_anchor_stands_beside_an_object_that_is_shown", w07_anchors),
    ]
}

const TEAL: [u8; 3] = [0, 150, 150];

/// The page of `file` in the display `mode`, cut out of the window: the picture and the pixels a point.
fn page(s: &mut Scenario) -> (RgbaImage, f32) {
    s.settle();
    let (o, k) = s.with(|e, _| e.page_origin(0)).expect("the page");
    let path = s.screenshot("page");
    let window = image::open(path).unwrap().to_rgba8();
    let scale = window.width() as f32 / 1200.0;
    let at = |v: f32| (v * scale).round() as u32;
    let (x, y) = (at(f32::from(o.x)), at(f32::from(o.y)));
    let (w, h) = (at(612.0 * k), at(590.0 * k).min(window.height() - y));
    (image::imageops::crop_imm(&window, x, y, w, h).to_image(), k * scale)
}

fn open(file: &str) -> Scenario {
    // The pages are compared pixel by pixel: no blinking caret on one of them.
    crate::shell::caret::hold(Some(false));
    let mut s = Scenario::open(&format!("test/fixtures/k0411/{file}.docx"));
    s.size(1200., 1000.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    // Without the editing marks, which are shown in Japanese (issue #438), the language of a scenario: an anchor stands in the margin too, and how far it reaches there is its typeface's.
    for mark in ["paragraph", "anchors"] {
        show_mark(&mut s, mark, false);
    }
    s
}

fn show_mark(s: &mut Scenario, mark: &str, on: bool) {
    let id = format!("docx.view.marks.{mark}");
    if s.menu_state(&id).expect("the mark's menu item").1 != on {
        s.menu(&id);
    }
    assert_eq!(s.menu_state(&id), Some((true, on)), "{id}");
}

fn shown(file: &str, mode: &str) -> (RgbaImage, f32) {
    let mut s = open(file);
    s.menu(&format!("docx.track.display.{mode}"));
    page(&mut s)
}

fn far(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> bool {
    (0..3).any(|i| a[i].abs_diff(b[i]) > 40)
}

fn box_of(image: &RgbaImage, colour: [u8; 3]) -> Option<(u32, u32, u32, u32)> {
    let near = |p: &image::Rgba<u8>| (0..3).all(|i| p[i].abs_diff(colour[i]) < 24);
    image.enumerate_pixels().filter(|(_, _, p)| near(p)).fold(None, |b, (x, y, _)| Some(b.map_or((x, y, x, y), |(l, t, r, m): (u32, u32, u32, u32)| (l.min(x), t.min(y), r.max(x), m.max(y)))))
}

/// The differences of two pages from the text's left edge on, out of `but`.
fn differences(a: &(RgbaImage, f32), b: &(RgbaImage, f32), but: Option<(u32, u32, u32, u32)>) -> usize {
    assert_eq!(a.0.dimensions(), b.0.dimensions(), "the pages are drawn at one size");
    a.0.enumerate_pixels()
        .zip(b.0.pixels())
        .filter(|((x, y, p), q)| *x as f32 > 64.0 * a.1 && !but.is_some_and(|(l, t, r, m)| (l..=r).contains(x) && (t..=m).contains(y)) && far(p, q))
        .count()
}

/// For each line of text, whether the margin beside it has a mark (anything that is not the paper).
fn margin_marks(page: &(RgbaImage, f32)) -> Vec<bool> {
    beside_the_lines(page, |image, k, (top, bottom)| {
        let y = (top + bottom) / 2;
        ((6.0 * k) as u32..(64.0 * k) as u32).any(|x| image.get_pixel(x, y).0[..3].iter().any(|c| *c < 215))
    })
}

/// For each line of text, whether an anchor stands before it: something `without`, the same page with the anchors put away, has not. (Its colour is not looked at: a typeface of
/// colour emoji has its own.)
fn anchors(page: &(RgbaImage, f32), without: &(RgbaImage, f32)) -> Vec<bool> {
    beside_the_lines(page, |image, k, (top, bottom)| {
        ((40.0 * k) as u32..(71.0 * k) as u32).any(|x| (top..bottom).any(|y| far(image.get_pixel(x, y), without.0.get_pixel(x, y))))
    })
}

/// What `seen` says of each line of text (the picture, the pixels a point, the line's top and bottom).
fn beside_the_lines(page: &(RgbaImage, f32), seen: impl Fn(&RgbaImage, f32, (u32, u32)) -> bool) -> Vec<bool> {
    let (image, k) = page;
    let columns = |a: f32, b: f32| (a * k) as u32..(b * k) as u32;
    let dark = |y: u32| columns(72.0, 100.0).any(|x| image.get_pixel(x, y).0[..3].iter().all(|c| *c < 128));
    let mut out = Vec::new();
    let mut start = None;
    for y in 0..image.height() {
        match (dark(y), start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                out.push(seen(image, *k, (s, y)));
                start = None;
            }
            _ => {}
        }
    }
    out
}

const CHANGED: [bool; 6] = [true, true, true, true, true, false];

/// W01: 「すべての変更履歴/コメント」: the five objects and the text are as without the changes; the margin has a line beside each of the five lines, the floating shapes' too.
fn w01_all() {
    let (kept, deleted) = (shown("kept", "all"), shown("deleted", "all"));
    let teal = box_of(&kept.0, TEAL).expect("the picture in the line");
    assert_eq!(differences(&kept, &deleted, Some(teal)), 0, "the page as it was");
    assert!(box_of(&deleted.0, TEAL).is_some(), "the picture in the line is there");
    assert_eq!(margin_marks(&deleted), CHANGED, "the margin");
}

/// W02: 「シンプルな変更履歴/コメント」: the page without the objects, and a line in the margin beside each of the five lines.
fn w02_simple() {
    let (gone, deleted) = (shown("gone", "simple"), shown("deleted", "simple"));
    assert!(differences(&gone, &deleted, None) <= 400, "the page without the objects: {}", differences(&gone, &deleted, None));
    assert_eq!(margin_marks(&deleted), CHANGED, "the margin");
}

/// W03: 「変更履歴/コメントなし」: the page without the objects, and no mark.
fn w03_none() {
    let (gone, deleted) = (shown("gone", "none"), shown("deleted", "none"));
    assert!(differences(&gone, &deleted, None) <= 400, "the page without the objects: {}", differences(&gone, &deleted, None));
    assert_eq!(margin_marks(&deleted), [false; 6], "no mark in the margin");
}

/// W04: 「初版」: the page before the changes, and no mark (no red line either).
fn w04_original() {
    let (kept, deleted) = (shown("kept", "original"), shown("deleted", "original"));
    assert_eq!(differences(&kept, &deleted, None), 0, "the page as it was");
    assert_eq!(margin_marks(&deleted), [false; 6], "no mark in the margin");
}

/// W05: an object deleted on the screen while the changes are recorded looks at once as one read from a file does; undone, the page is as before. (The first floating shape and the picture in the line.)
fn w05_deleted_now() {
    let kept = shown("kept", "all");
    for (colour, line) in [([0xc0, 0x50, 0x00], 0), (TEAL, 4)] {
        let mut s = open("kept");
        s.menu("docx.track.display.all");
        s.menu("docx.track.record");
        let (before, k) = page(&mut s);
        let (l, t, r, b) = box_of(&before, colour).expect("the object");
        let o = s.with(|e, _| e.page_origin(0)).expect("the page");
        let point = |v: u32| v as f32 / k * o.1;
        s.click((f32::from(o.0.x) + point(r - (r - l) / 8), f32::from(o.0.y) + point(b - (b - t) / 8)));
        s.key("delete");
        // The selection's own frame is not of this request.
        s.key("escape");
        let now = page(&mut s);
        let mut marks = [false; 6];
        marks[line] = true;
        assert_eq!(margin_marks(&now), marks, "{colour:?}: the margin");
        let there = box_of(&now.0, colour).expect("the object is still there");
        assert!(there.0.abs_diff(l) <= 2 && there.1.abs_diff(t) <= 2 && there.2.abs_diff(r) <= 2 && there.3.abs_diff(b) <= 2, "{colour:?}: {there:?}, it was at {:?}", (l, t, r, b));
        s.key("cmd-z");
        s.key("escape");
        assert_eq!(margin_marks(&page(&mut s)), [false; 6], "{colour:?}: undone");
    }
    assert_eq!(margin_marks(&kept), [false; 6], "nothing recorded, nothing marked");
}

/// W06: in 「すべて」 a red line goes over the middle of the picture in the line, from edge to edge; nothing is over the floating ones (W01 compares them).
fn w06_struck() {
    let (kept, deleted) = (shown("kept", "all"), shown("deleted", "all"));
    let (l, t, r, b) = box_of(&kept.0, TEAL).expect("the picture in the line");
    let red = |x: u32, y: u32| {
        let p = deleted.0.get_pixel(x, y);
        i32::from(p[0]) - i32::from(p[1]) > 80
    };
    let rows: Vec<u32> = (t..=b).filter(|y| (l + 2..r - 1).all(|x| red(x, *y))).collect();
    assert!(!rows.is_empty(), "a red line from edge to edge");
    assert!(rows.len() as f32 <= 3.0 * deleted.1 && rows[rows.len() - 1] - rows[0] < rows.len() as u32, "one thin line: {rows:?}");
    let middle = (rows[0] + rows[rows.len() - 1]) as f32 / 2.0;
    assert!((middle - (t + b) as f32 / 2.0).abs() <= (b - t) as f32 * 0.1, "at the middle: {middle} of {t}..{b}");
}

/// W07: with the anchors shown, one stands beside each floating object that is shown, and none beside one that is not.
fn w07_anchors() {
    for (mode, beside) in [("original", [true, true, true, true, false, false]), ("none", [false; 6])] {
        let mut s = open("deleted");
        s.menu(&format!("docx.track.display.{mode}"));
        let without = page(&mut s);
        show_mark(&mut s, "anchors", true);
        assert_eq!(anchors(&page(&mut s), &without), beside, "{mode}");
    }
}
