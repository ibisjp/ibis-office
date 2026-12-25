// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0414: a picture is made again larger while a presentation of big pictures is zoomed (ibisOffice 0.8.13 for macOS ended there): the one before leaves the cache, and the window's sprite atlas with it, while a
//! view that is drawn as it was (`cached`: the slide list's faces, the edited slide) has it in its display list still. What is on the screen stays in the atlas until nothing draws it.
use crate::shell::scenario::Scenario;
use gpui_kit::gpu_memory::{self, Kind};
use ibis_office_base::picture_cache::{self, Picture, PictureCache};
use gpui_kit::RenderImage;
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::picture_atlas_p1_a_picture_let_go_of_is_drawn_until_its_views_are_built_again", let_go_of as fn()),
        ("shell::picture_atlas_p2_zoomed_while_the_pictures_are_made_again", zoomed),
        ("shell::picture_atlas_p3_every_way_a_cache_lets_go_of_a_picture", every_way),
        ("shell::picture_atlas_p4_opened_larger_than_the_pictures_were_first_made", opened_large),
        ("shell::picture_atlas_p5_a_picture_missing_from_the_atlas_does_not_end_the_application", missing),
        ("shell::picture_atlas_p6_zoomed_and_opened_larger_with_the_pictures_out_of_the_atlas_at_once", renderers_alone),
    ]
}

/// 2400 x 1800, of picture `i`'s own colours: a texture of its own in the atlas, freed when the picture leaves it.
fn png(i: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(2400, 1800, |x, y| image::Rgba([((x / 9 + i * 40) % 256) as u8, ((y / 7 + i * 70) % 256) as u8, (i * 50 % 256) as u8, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// A presentation of three slides with a big picture each, opened from its file (the pictures are first decoded at the size shown).
fn open(name: &str) -> Scenario {
    let dir = crate::shell::scenario::scenario_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pictures.pptx");
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    for _ in s.with(|e, _| e.presentation().slides.len())..3 {
        s.update(|e, window, cx| e.add_slide(window, cx));
    }
    for (i, id) in s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect::<Vec<_>>()).into_iter().enumerate() {
        s.update(move |e, window, cx| e.select_slide(id, window, cx));
        s.update(move |e, _, cx| {
            e.insert_picture(&format!("p{i}.png"), png(i as u32), cx);
        });
    }
    let to = path.clone();
    s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200., 900.);
    s.settle();
    s
}

/// The frame the renderer gets, as it is (nothing asks for the views to be built again).
fn frame(s: &mut Scenario) -> image::RgbaImage {
    s.record_frames_of(16, |s| s.update_without_settle(|_, _, cx| cx.notify())).pop().expect("a frame was drawn").1
}

/// The pictures of the slides, decoded.
fn pictures(s: &mut Scenario) -> Vec<Arc<RenderImage>> {
    let pictures: Vec<_> = s.with(|e, _| {
        let mut media = Vec::new();
        for slide in &e.presentation().slides {
            ibis_office_render::preload::slide_media(slide, &mut media);
        }
        media.into_iter().filter_map(|m| e.resources.preload.decoded(m).ok().flatten()).collect()
    });
    assert!(pictures.len() >= 3, "setup: the pictures are decoded");
    pictures
}

/// Every picture of the slides is let go of, as `insert` over the same key does.
fn let_go_of_all(s: &mut Scenario) {
    let mut cache = PictureCache::default();
    for (i, picture) in pictures(s).into_iter().enumerate() {
        cache.insert(i, picture);
        cache.remove(&i);
    }
}

/// The renderer is never asked for a texture that is not there while `f` runs (the renderers leave such a picture out: that alone would hide the fault).
fn none_missing(f: impl FnOnce()) {
    let before = gpu_memory::missing_textures();
    f();
    assert_eq!(gpu_memory::missing_textures(), before, "a texture was not in the atlas");
}

/// P1: let go of as `insert` over the same key does; the frames after are the frame before.
fn let_go_of() {
    let mut s = open("picture-atlas-p1");
    let before = frame(&mut s);
    let_go_of_all(&mut s);
    none_missing(|| {
        for n in 0..3 {
            assert!(frame(&mut s) == before, "frame {n} after the pictures were let go of is the one before");
        }
    });
}

/// The graphics memory of the pictures that have a texture of their own.
fn textures() -> usize {
    gpu_memory::bytes_of(Kind::Dedicated)
}

/// Zoomed in three times as the slider does, frame after frame, on each slide; `each` is run after a step.
fn zoom_in(s: &mut Scenario, each: impl Fn(&mut Scenario, &str)) {
    for round in 0..3 {
        for step in 1..=30 {
            let zoom = 0.4 + 0.12 * step as f32;
            let frames = s.record_frames_of(16, |s| s.update_without_settle(|e, window, cx| e.set_zoom(Some(zoom), window, cx)));
            assert!(!frames.is_empty(), "round {round}, zoom {zoom}: drawn");
            each(s, &format!("round {round}, zoom {zoom}"));
        }
        s.update_without_settle(|e, window, cx| e.show_slide_number(round + 1, window, cx));
    }
}

/// P2: zoomed as the slider does, frame after frame. A picture takes its old and its new texture at most while it is made again, and one when all is drawn: nothing let go of piles up.
fn zoomed() {
    const WHOLE: usize = 2400 * 1800 * 4;
    // (The three and the smaller ones of the file they are put in.)
    const PICTURES: usize = 4;
    let base = textures();
    let mut s = open("picture-atlas-p2");
    none_missing(|| {
        zoom_in(&mut s, |_, at| assert!(textures() <= base + 2 * PICTURES * WHOLE, "{at}: {} bytes of textures", textures() - base));
        s.settle();
        frame(&mut s);
        let held = gpu_memory::bytes_of(Kind::Picture);
        assert!(textures() <= base + held + (1 << 20), "at rest: {} bytes of textures for {held} bytes of pictures", textures() - base);
    });
}

/// A picture nothing holds as far as the cache can tell (a cached view keeps only what it painted).
struct Loose(Arc<RenderImage>);

impl Picture for Loose {
    fn picture_bytes(&self) -> usize {
        self.0.picture_bytes()
    }
    fn held_elsewhere(&self) -> bool {
        false
    }
    fn atlas_image(&self) -> Option<Arc<RenderImage>> {
        Some(self.0.clone())
    }
}

/// P3: the eight ways out of a `PictureCache`: whichever a picture on the screen goes by, it is drawn as before.
fn every_way() {
    struct Limit(usize);
    impl Drop for Limit {
        fn drop(&mut self) {
            picture_cache::set_limit(self.0);
        }
    }
    let mut s = open("picture-atlas-p3");
    let before = frame(&mut s);
    let limit = Limit(picture_cache::limit());
    type Way = (&'static str, fn(PictureCache<usize, Loose>, &Arc<RenderImage>));
    let ways: [Way; 8] = [
        ("insert over the same key", |mut c, _| c.insert(0, Loose(Arc::new(RenderImage::new([image::Frame::new(image::RgbaImage::new(4, 4))]))))),
        ("remove", |mut c, _| c.remove(&0)),
        ("remove_where", |mut c, _| c.remove_where(|_| true)),
        ("clear", |mut c, _| c.clear()),
        ("dropped", |c, _| drop(c)),
        ("reserve", |mut c, _| {
            picture_cache::begin_frame();
            c.reserve(1, 0, 0);
            assert!(c.is_empty(), "reserve let go of it");
        }),
        ("trim", |mut c, _| {
            picture_cache::begin_frame();
            picture_cache::begin_frame();
            picture_cache::set_limit(0);
            c.trim_to_limit();
            assert!(c.is_empty(), "trim let go of it");
        }),
        ("trim_stale", |mut c, _| {
            picture_cache::begin_frame();
            picture_cache::set_limit(0);
            c.trim_stale();
            assert!(c.is_empty(), "trim_stale let go of it");
        }),
    ];
    for (name, way) in ways {
        for picture in pictures(&mut s) {
            let mut cache = PictureCache::default();
            cache.insert(0, Loose(picture.clone()));
            way(cache, &picture);
            picture_cache::set_limit(limit.0);
        }
        none_missing(|| assert!(frame(&mut s) == before, "{name}: the frame after is the frame before"));
    }
}

/// Opened in a window where the slide is shown larger than 100 % (what the pictures are first made for), with no zoom of the user's: the last frame drawn.
fn open_large(name: &str) -> (Scenario, image::RgbaImage) {
    drop(open(name));
    let path = crate::shell::scenario::scenario_dir(name).join("pictures.pptx");
    let mut s = Scenario::start_view();
    s.size(2600., 1700.);
    let presentation = crate::read_file(&path).expect("read").presentation;
    s.update_without_settle(move |e, window, cx| {
        e.load(presentation, "pictures.pptx".into(), window, cx);
        e.set_zoom(Some(1.8), window, cx);
    });
    for _ in 0..60 {
        frame(&mut s);
    }
    let last = frame(&mut s);
    (s, last)
}

/// P4: the pictures are made again larger by the opening alone.
fn opened_large() {
    none_missing(|| {
        open_large("picture-atlas-p4");
    });
}

/// The pictures let go of leave the atlas though the screen draws them (as before K0414), until this is dropped: what is left is what the renderers do then.
struct AtOnce;

impl AtOnce {
    fn new() -> Self {
        gpu_memory::drop_tiles_at_once(true);
        Self
    }
}

impl Drop for AtOnce {
    fn drop(&mut self) {
        gpu_memory::drop_tiles_at_once(false);
    }
}

/// P5: a picture taken out of the atlas though the screen draws it (as before K0414): the frame is drawn again and shows it.
fn missing() {
    let mut s = open("picture-atlas-p5");
    let before = frame(&mut s);
    let _at_once = AtOnce::new();
    let seen = gpu_memory::missing_textures();
    let_go_of_all(&mut s);
    assert!(frame(&mut s) == before, "the frame drawn again has the pictures");
    assert!(gpu_memory::missing_textures() > seen, "setup: a texture was missing");
    none_missing_again(&mut s);
}

/// A picture that was missing is put in the atlas by the frame drawn again: the frames after it ask for nothing that is not there (no frame after frame drawn again).
fn none_missing_again(s: &mut Scenario) {
    none_missing(|| {
        for _ in 0..10 {
            frame(s);
        }
    });
}

/// P6: P2 and P4 with the renderers alone (nothing keeps a picture in the atlas): no end of the application, and the frame at rest has every picture.
fn renderers_alone() {
    let (whole, wanted) = open_large("picture-atlas-p6");
    drop(whole);
    let at_once = AtOnce::new();
    let (large, last) = open_large("picture-atlas-p6");
    assert!(last == wanted, "opened larger: the pictures are all there at rest");
    drop(large);
    let mut s = open("picture-atlas-p6");
    let before = frame(&mut s);
    let zoom = s.with(|e, _| e.zoom);
    zoom_in(&mut s, |s, at| {
        // (Whether the worker's new pictures come between two frames is a matter of time: these are let go of at each step.)
        let seen = gpu_memory::missing_textures();
        let_go_of_all(s);
        frame(s);
        assert!(gpu_memory::missing_textures() > seen, "setup: {at}: a texture was missing");
    });
    s.settle();
    frame(&mut s);
    none_missing_again(&mut s);
    drop(at_once);
    s.update(|e, window, cx| e.show_slide_number(1, window, cx));
    s.update(move |e, window, cx| e.set_zoom(zoom, window, cx));
    frame(&mut s);
    let after = frame(&mut s);
    // (The pictures are larger now, drawn smaller: the same frame but for the smoothing.)
    let far = before.as_raw().iter().zip(after.as_raw()).filter(|(a, b)| a.abs_diff(**b) > 40).count();
    assert!(far < before.as_raw().len() / 100, "back at the first zoom: {far} bytes are far from the first frame");
}
