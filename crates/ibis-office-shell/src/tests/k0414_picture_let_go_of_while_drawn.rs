// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0414: a picture that is on the screen is not taken out of the window's atlas while a frame that shows it is drawn, whatever let go of it
//! (`tasks/doc/test-design/K0414.md`). On the Mac 0.8.13 stopped (`metal_atlas.rs`, a texture that is not there) when a presentation of many pictures was zoomed.
//!
//! The list of slides is made of views that are drawn again from the frame before (`cached`) when only another view asked for the frame (the zoom slider under the pointer). What a cache let go of
//! since that frame leaves the atlas first (`release_dropped_pictures`), and the frame still shows it.
use std::sync::Arc;

use gpui_kit::RenderImage;
use ibis_doc_model::ShapeKind;
use ibis_office_base::picture_cache::{self, PictureCache};
use image::RgbaImage;

use crate::scenario::Scenario;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0414_t01_a_bigger_picture_made_while_zooming_leaves_the_slide_list_as_it_was", t01),
        ("shell::k0414_t02_every_way_a_cache_lets_go_of_a_picture_on_the_screen", t02),
        ("shell::k0414_t03_a_texture_that_is_not_there_is_left_out", t03),
        ("shell::k0414_t04_what_is_not_shown_any_more_leaves_the_atlas", t04),
        ("shell::k0414_t05_zooming_in_and_out_pptx", t05_pptx),
        ("shell::k0414_t05_zooming_in_and_out_docx", t05_docx),
        ("shell::k0414_t05_zooming_in_and_out_xlsx", t05_xlsx),
    ]
}

/// The slide list's part of a frame, as the averages of squares of 8 pixels.
fn list(frame: &RgbaImage) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    for y in (160..frame.height().min(700) - 8).step_by(8) {
        for x in (48..200).step_by(8) {
            let mut sum = [0i32; 3];
            for dy in 0..8 {
                for dx in 0..8 {
                    let p = frame.get_pixel(x + dx, y + dy).0;
                    (0..3).for_each(|c| sum[c] += i32::from(p[c]));
                }
            }
            out.push(sum.map(|v| v / 64));
        }
    }
    out
}

/// How many of the squares of the two lists differ by more than `24` in a channel (a picture made at another size has other edges, not other colours).
fn unlike(a: &[[i32; 3]], b: &[[i32; 3]]) -> usize {
    a.iter().zip(b).filter(|(a, b)| (0..3).any(|c| (a[c] - b[c]).abs() > 24)).count()
}

/// One frame that only the zoom slider asked for (the pointer moved over it), as the window draws it: nothing else is told, and what was made on other threads is not known yet.
fn frame_of_the_slider(s: &mut Scenario) -> RgbaImage {
    s.update_without_settling(|e, _, cx| e.zoom_slider.update(cx, |_, cx| cx.notify()));
    s.last_frame().expect("a frame")
}

fn open_pptx() -> Scenario {
    let mut s = Scenario::open("test/fixtures/k0414/many.pptx");
    s.settle();
    // A frame with nothing new, so the views of the list are the ones the next frame takes over.
    frame_of_the_slider(&mut s);
    s
}

/// The pictures of slide `slide` as the document's cache holds them.
fn pictures(s: &mut Scenario, slide: usize) -> Vec<Arc<RenderImage>> {
    s.with(|e, _| {
        let shapes = &e.presentation().slides[slide].shapes;
        shapes.iter().filter_map(|shape| if let ShapeKind::Picture(p) = &shape.kind { e.resources.preload.decoded(p.media).ok().flatten() } else { None }).collect()
    })
}

/// The slide is zoomed, its pictures are made again bigger on another thread and take the places of the ones the list still shows; then the slider asks for a frame before the editor is told.
fn t01() {
    let mut s = open_pptx();
    let before = list(&s.last_frame().expect("a frame"));
    let mut bigger = 0;
    for zoom in [1.5, 2.5, 4.0] {
        let sizes: Vec<_> = pictures(&mut s, 0).iter().map(|p| p.size(0)).collect();
        s.update_without_settling(|e, window, cx| e.set_zoom(Some(zoom), window, cx));
        let preload = s.with(|e, _| e.resources.preload.clone());
        // (The worker that makes it again is started by the frame just drawn.)
        std::thread::sleep(std::time::Duration::from_millis(50));
        preload.wait_all();
        std::thread::sleep(std::time::Duration::from_millis(300));
        bigger += pictures(&mut s, 0).iter().zip(&sizes).filter(|(p, was)| p.size(0) != **was).count();
        let after = list(&frame_of_the_slider(&mut s));
        let wrong = unlike(&before, &after);
        assert!(wrong < before.len() / 50, "zoom {zoom}: {wrong} of {} squares of the slide list show something else", before.len());
        s.settle();
    }
    assert!(bigger > 0, "no picture was made again at another size: the test drew nothing it is about");
}

/// Each way of `PictureCache` to let go of a picture, with one that the list shows.
fn t02() {
    type Way = (&'static str, fn(&mut PictureCache<u32, Arc<RenderImage>>, Arc<RenderImage>));
    let ways: [Way; 7] = [
        ("remove", |c, _| c.remove(&1)),
        ("remove_where", |c, _| c.remove_where(|k| *k == 1)),
        ("clear", |c, _| c.clear()),
        ("insert over it", |c, other| c.insert(1, other)),
        ("trim_stale", |c, _| {
            let limit = picture_cache::limit();
            picture_cache::begin_frame();
            picture_cache::set_limit(1);
            c.trim_stale();
            picture_cache::set_limit(limit);
        }),
        ("trim_to_limit", |c, _| {
            let limit = picture_cache::limit();
            (0..3).for_each(|_| picture_cache::begin_frame());
            picture_cache::set_limit(1);
            c.trim_to_limit();
            picture_cache::set_limit(limit);
        }),
        ("the cache goes", |c, _| *c = PictureCache::default()),
    ];
    for (name, way) in ways {
        let mut s = open_pptx();
        let before = list(&s.last_frame().expect("a frame"));
        // The third slide's pictures are in the list only: the frame does not make their textures again.
        let shown = pictures(&mut s, 2);
        let other = pictures(&mut s, 0).remove(0);
        assert_eq!(shown.len(), 4, "{name}: the pictures of the third slide are decoded");
        for picture in shown {
            let mut cache = PictureCache::default();
            cache.insert(1, picture);
            way(&mut cache, other.clone());
        }
        let after = list(&frame_of_the_slider(&mut s));
        let wrong = unlike(&before, &after);
        assert!(wrong < before.len() / 50, "{name}: {wrong} of {} squares of the slide list show something else", before.len());
    }
}

/// The texture of a picture on the screen is gone (as a fault elsewhere would leave it): the frame is drawn without that picture, and the application goes on.
fn t03() {
    let mut s = open_pptx();
    let before = list(&s.last_frame().expect("a frame"));
    let gone = pictures(&mut s, 2).remove(0);
    // (`drop_image` keeps what the screen draws: this takes it out though it is drawn.)
    let seen = gpui_kit::gpu_memory::missing_textures();
    gpui_kit::gpu_memory::drop_tiles_at_once(true);
    s.update_without_settling(|e, window, cx| {
        window.drop_image(gone).expect("the picture is an atlas entry");
        gpui_kit::gpu_memory::drop_tiles_at_once(false);
        e.zoom_slider.update(cx, |_, cx| cx.notify());
    });
    let after = list(&s.last_frame().expect("a frame"));
    let wrong = unlike(&before, &after);
    assert!(gpui_kit::gpu_memory::missing_textures() > seen, "setup: the texture was missing");
    assert!(wrong < before.len() / 6, "only that picture is left out, not {wrong} of {} squares", before.len());
    s.settle();
    let again = list(&s.last_frame().expect("a frame"));
    assert!(unlike(&before, &again) < before.len() / 50, "and the next frame that builds the list has it again");
}

/// Kept while it is shown, not for ever (#323): a picture nothing shows leaves the atlas within a few frames.
fn t04() {
    let mut s = open_pptx();
    let old = pictures(&mut s, 0);
    assert!(!old.is_empty() && s.update_without_settling(|_, window, _| old.iter().all(|p| window.has_image_atlas_entry(p))), "the pictures are in the atlas");
    let sizes: Vec<_> = old.iter().map(|p| p.size(0)).collect();
    s.update(|e, window, cx| e.set_zoom(Some(4.0), window, cx));
    let new = pictures(&mut s, 0);
    assert!(new.iter().zip(&sizes).any(|(p, was)| p.size(0) != *was), "the pictures were made again bigger");
    for _ in 0..4 {
        s.draw_once();
    }
    let left = s.update_without_settling(|_, window, _| old.iter().zip(&new).filter(|(p, now)| p.id != now.id && window.has_image_atlas_entry(p)).count());
    assert_eq!(left, 0, "pictures that nothing shows are still in the atlas");
}

/// The slider, Ctrl + the wheel and the pinch, in and out, over a small limit, with the frames as they come.
fn sweep(file: &str) {
    let limit = picture_cache::limit();
    for mb in [512usize, 48] {
        let mut s = Scenario::open(file);
        s.settle();
        picture_cache::set_limit(mb << 20);
        for round in 0..3 {
            for zoom in [0.5f32, 0.9, 1.4, 2.2, 3.5, 2.0, 1.0, 0.4] {
                s.update_without_settling(|e, window, cx| e.set_zoom(Some(zoom), window, cx));
                s.last_frame().expect("a frame");
                std::thread::sleep(std::time::Duration::from_millis(15 * round));
                frame_of_the_slider(&mut s);
            }
            for lines in [1.0f32, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0] {
                s.wheel_zoom_lines((700.0, 400.0), lines);
                frame_of_the_slider(&mut s);
            }
            for delta in [0.3f32, 0.3, 0.3, -0.3, -0.3, -0.3] {
                s.pinch((700.0, 400.0), delta);
                frame_of_the_slider(&mut s);
            }
        }
        s.settle();
        s.last_frame().expect("a frame");
        picture_cache::set_limit(limit);
    }
}

fn t05_pptx() {
    sweep("test/fixtures/k0414/many.pptx");
}

fn t05_docx() {
    sweep("test/fixtures/k0414/many.docx");
}

fn t05_xlsx() {
    sweep("test/fixtures/k0414/many.xlsx");
}
