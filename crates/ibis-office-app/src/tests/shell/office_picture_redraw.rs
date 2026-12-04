// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 c3: the pictures of a presentation (the Office documents' `PictureCache`, one limit for all of them: `picture_cache::set_limit`; it holds the pictures made from a
//! picture: rotated, cut, recoloured, rasterized from an SVG; the plain pictures stay in the document's own `Resources`) that were let go of
//! (taken out of the window's sprite atlas, their pixels handed back) are drawn again, right, when their slide is shown again: the same screenshot as the first time,
//! nothing black, nothing of another slide's picture. The pictures are made by the test (one coloured picture a slide, turned by 20 degrees: left half one colour, right half its
//! complement) and the limit is made small, so that only two stay. A document (docx) has no such picture to make through the editor: its plain pictures are not in this cache.
use crate::shell::scenario::Scenario;
use ibis_office_base::picture_cache::{set_limit, total_bytes};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0323_pictures_of_a_presentation_dropped_from_the_atlas_are_drawn_again_right", pptx as fn()),
        ("shell::k0323_a_presentation_of_many_big_pictures_opens_and_exports", many_pictures as fn()),
        ("shell::k0323_a_draw_is_one_frame_of_the_picture_cache", one_frame_a_draw as fn()),
        ("shell::k0323_a_sheet_a_document_and_a_presentation_begin_a_picture_cache_frame_when_drawn", every_format_begins_frames as fn()),
    ]
}

// More slides than the thumbnail list shows at once: a picture an element on the screen holds (a visible thumbnail, the slide) is in use and is never let go of, so
// the pictures that can be let go of are those of the slides out of view (the picture each thumbnail holds is the picture's own size: #323).
const PICTURES: usize = 30;
const SIDE: u32 = 1200;

fn colour(i: usize) -> [u8; 3] {
    [(40 + i * 40) as u8, (230 - i * 35) as u8, ((i * 83) % 200 + 30) as u8]
}

/// The PNG of picture `i` (big, so that it is drawn smaller than it is and the picture the cache keeps is the one made for the size it is drawn at, `downscaled`): SIDE x SIDE, the left half colour(i), the right half its complement.
fn png(i: usize) -> Vec<u8> {
    let c = colour(i);
    let image = image::RgbaImage::from_fn(SIDE, SIDE, |x, _| {
        if x < SIDE / 2 { image::Rgba([c[0], c[1], c[2], 255]) } else { image::Rgba([255 - c[0], 255 - c[1], 255 - c[2], 255]) }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

fn share(image: &image::RgbaImage, want: [u8; 3]) -> f32 {
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    image.pixels().filter(|p| near(p)).count() as f32 / (image.width() * image.height()) as f32
}

/// What a screenshot of the slide or page of picture `i` has to show, and not.
fn check(screenshot: &image::RgbaImage, i: usize, when: &str) {
    // The slide itself: the thumbnails of the neighbouring slides beside it show their own pictures.
    let slide = slide_area(screenshot);
    let image = &slide;
    let c = colour(i);
    let complement = [255 - c[0], 255 - c[1], 255 - c[2]];
    assert!(share(image, c) > 0.01, "picture {i} {when}: its left half is there ({:.4})", share(image, c));
    assert!(share(image, complement) > 0.01, "picture {i} {when}: its right half is there ({:.4})", share(image, complement));
    assert!(share(image, [0, 0, 0]) < 0.015, "picture {i} {when}: nothing is black ({:.4})", share(image, [0, 0, 0]));
    for other in (0..PICTURES).filter(|o| *o != i) {
        let o = colour(other);
        if (0..3).all(|k| (i32::from(o[k]) - i32::from(c[k])).abs() > 60 && (i32::from(o[k]) - i32::from(complement[k])).abs() > 60) {
            assert!(share(image, o) < 0.002, "picture {i} {when}: the picture of {other} is not on it ({:.4})", share(image, o));
        }
    }
}

/// The part of a screenshot that is the slide: not the thumbnail list at the left, not the edges.
fn slide_area(image: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    image::imageops::crop_imm(image, w * 3 / 10, h / 10, w * 6 / 10, h * 8 / 10).to_image()
}

/// Each picture is shown (`show(s, i)`), then every one again in reverse and in order: each is the screenshot it was the first time.
fn visit(s: &mut Scenario, show: &dyn Fn(&mut Scenario, usize), base: usize, texture: usize) {
    let look = |s: &mut Scenario, i: usize, label: &str| -> image::RgbaImage {
        show(s, i);
        s.settle();
        let mut shot = image::open(s.screenshot(label)).expect("the screenshot").to_rgba8();
        // Only for finding out why a picture is sometimes not there on a revisit (`IBIS_REDRAW_DIAG`): whether it comes if the frames go on (`settle` did not wait for it) or never does (the application does not
        // bring it back). The test itself does not retry.
        if std::env::var_os("IBIS_REDRAW_DIAG").is_some() {
            let present = |image: &image::RgbaImage| share(&slide_area(image), colour(i)) > 0.01;
            if !present(&shot) {
                let mut waited = 0;
                while !present(&shot) && waited < 40 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    s.settle();
                    shot = image::open(s.screenshot(label)).expect("the screenshot").to_rgba8();
                    waited += 1;
                }
                eprintln!("REDRAWDIAG {label}: not there after settle; {} after {waited} more settles ({} ms)", if present(&shot) { "it came" } else { "it never came" }, waited * 100);
            }
        }
        shot
    };
    let first: Vec<image::RgbaImage> = (0..PICTURES).map(|i| look(s, i, &format!("first-{i}"))).collect();
    for (i, image) in first.iter().enumerate() {
        check(image, i, "the first time");
    }
    let held = total_bytes();
    assert!(held >= base + texture / 2 && held < base + 20 * texture, "the pictures of the others were let go of: {held} bytes held, {PICTURES} pictures of {texture} bytes over {base}");
    for i in (0..PICTURES).rev().chain(0..PICTURES) {
        let again = look(s, i, &format!("again-{i}"));
        check(&again, i, "again");
        // The slide itself (the thumbnail list at the left scrolls to the slide shown, so it is not the same screen each time).
        assert!(slide_area(&again).as_raw() == slide_area(&first[i]).as_raw(), "picture {i} again is the slide it was the first time");
    }
}

fn pptx() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let base = total_bytes();
    // Slides: as many as there are pictures.
    let count = s.with(|e, _| e.presentation().slides.len());
    for _ in count..PICTURES {
        s.update(|e, window, cx| e.add_slide(window, cx));
    }
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    assert!(ids.len() >= PICTURES);
    // The first picture is made under the limit it is given, so that the size of one is known; then the limit leaves room for two.
    s.update({ let id = ids[0]; move |e, window, cx| e.select_slide(id, window, cx) });
    s.update(|e, _, cx| { e.insert_picture("p0.png", png(0), cx); e.rotate_selected(20, cx); });
    s.settle();
    let texture = total_bytes().saturating_sub(base);
    assert!(texture > 0, "the picture is in the cache's bytes");
    // (What the offscreen passes, the vertex buffers and the back buffer take is against the same limit, and a frame's pictures that do not fit it are grey boxes: the room is over them.)
    use gpui_kit::gpu_memory::{Kind, bytes_of};
    let others = bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer);
    set_limit(base + others + 2 * texture + texture / 2);
    for i in 1..PICTURES {
        let id = ids[i];
        s.update(move |e, window, cx| e.select_slide(id, window, cx));
        s.update(move |e, _, cx| { e.insert_picture(&format!("p{i}.png"), png(i), cx); e.rotate_selected(20, cx); });
        s.settle();
    }
    let show = move |s: &mut Scenario, i: usize| s.update(move |e, window, cx| e.show_slide_number(i + 1, window, cx));
    visit(&mut s, &show, base, texture);
    set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
}

/// #323 (begin_frame): what the screen draws of a spreadsheet (a sheet), a document (a page) and a presentation (a slide) begins a frame of the picture cache, so that the
/// pictures a frame asks for are kept in it and the unused ones past the limit can go. Each is opened and drawn again after the window's size changed: the frame number is
/// higher each time.
fn every_format_begins_frames() {
    for path in ["test/editing/active-tab-excel-style.xlsx", "test/editing/autospace-letters.docx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(path);
        s.size(1000., 800.);
        s.settle();
        let before = ibis_office_base::picture_cache::frame();
        s.size(1100., 820.);
        s.settle();
        assert!(ibis_office_base::picture_cache::frame() > before, "{path}: drawing it begins a frame of the picture cache");
    }
}

/// #323 (X103): a window's draw is one frame of the picture cache, whatever it builds: a sheet and its backdrop, the pages in view of a document, a slide and its backdrop. (A sheet and its
/// backdrop made two frames of one draw, and the pictures the sheet asked for were dropped at the next draw and made again, for ever, when they were over the limit.)
fn one_frame_a_draw() {
    let (mut results, mut wrong) = (Vec::new(), false);
    for path in ["test/editing/active-tab-excel-style.xlsx", "test/editing/docx-report.docx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(path);
        s.size(1000., 800.);
        // A document zoomed out shows several pages at once (each is a page element of the same draw).
        if path.ends_with(".docx") {
            s.update(|e, window, cx| e.set_zoom(Some(0.25), window, cx));
        }
        s.settle();
        s.draw_once();
        let before = ibis_office_base::picture_cache::frame();
        for _ in 0..3 {
            s.draw_once();
        }
        let advanced = ibis_office_base::picture_cache::frame() - before;
        let pages = if path.ends_with(".docx") { s.with(|e, _| e.presentation().slides.len()) } else { 0 };
        results.push(format!("{path}: {advanced} frames for 3 draws ({pages} pages in the document)"));
        if advanced != 3 {
            wrong = true;
        }
    }
    eprintln!("FRAMES {results:?}");
    assert!(!wrong, "three draws are three frames of the picture cache: {results:?}");
}

/// #323 C05 (found by measuring in X103): a presentation of more big pictures than the pixel budget (128 MB of decoded pixels held) is opened, shown slide by slide and exported to a PDF
/// without waiting for ever: `settle` and the opening do not wait for the pictures that were not decoded ahead (they are decoded when drawn), and the export, which draws each picture once,
/// has every one decoded for it. The pixels held while opened stay under the budget (a picture's own decode, a thread or two, over it at most).
fn many_pictures() {
    const SLIDES: usize = 40;
    let dir = crate::shell::scenario::scenario_dir("k0323-many-pictures");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("many.pptx");
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        let count = s.with(|e, _| e.presentation().slides.len());
        for _ in count..SLIDES {
            s.update(|e, window, cx| e.add_slide(window, cx));
        }
        let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
        for (i, id) in ids.iter().take(SLIDES).enumerate() {
            let id = *id;
            s.update(move |e, window, cx| e.select_slide(id, window, cx));
            // 1600 x 1000, each its own (the bytes differ), ~6 MB of pixels: 40 of them are over the 128 MB budget.
            let image = image::RgbaImage::from_fn(1600, 1000, |x, y| image::Rgba([((x / 8 + i as u32 * 7) % 256) as u8, ((y / 8 + i as u32 * 13) % 256) as u8, ((x / 16 + y / 16 + i as u32 * 29) % 256) as u8, 255]));
            let mut png = std::io::Cursor::new(Vec::new());
            image.write_to(&mut png, image::ImageFormat::Png).expect("a PNG");
            let data = png.into_inner();
            s.update(move |e, _, cx| {
                e.insert_picture(&format!("m{i}.png"), data.clone(), cx);
            });
        }
        let to = path.clone();
        s.update(move |e, window, _| {
            e.save_to(to.clone(), window).expect("saved");
        });
    }
    // Opened: the settling that opening does returns, whatever was not decoded ahead.
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.0);
    s.size(1200., 900.);
    let held = gpui_kit::cpu_pixel_bytes();
    assert!(held < (128 << 20) + 4 * (1600 * 1000 * 4), "the decoded pixels held after opening stay near the budget ({} MB held)", held >> 20);
    let slides = s.with(|e, _| e.presentation().slides.len());
    assert!(slides >= SLIDES);
    // Each slide shown: the pictures are decoded as they are drawn, the pixels held do not pile up.
    for n in 1..=slides {
        s.update(move |e, window, cx| e.show_slide_number(n, window, cx));
        assert!(gpui_kit::cpu_pixel_bytes() < (128 << 20) + 8 * (1600 * 1000 * 4), "slide {n}: pixels held {} MB", gpui_kit::cpu_pixel_bytes() >> 20);
        // The picture of the slide is drawn (not grey, not nothing): a slide that is shown has its deferred pictures decoded (`prioritize`), whatever the workers of the first pass did.
        if n % 7 == 1 {
            let shot = image::open(s.screenshot(&format!("many-{n}"))).expect("the screenshot").to_rgba8();
            let area = slide_area(&shot);
            let mut counts = std::collections::HashMap::new();
            for p in area.pixels() {
                *counts.entry([p[0] / 16, p[1] / 16, p[2] / 16]).or_insert(0usize) += 1;
            }
            let colours = counts.len();
            assert!(colours > 20, "slide {n}: the picture is drawn ({colours} colours in the slide)");
        }
    }
    drop(s);
    // Exported to a PDF: every picture is decoded for it, and it returns.
    let bytes = std::fs::read(&path).unwrap();
    let args = crate::Args { ..Default::default() };
    let options = crate::export_options(&args, crate::export::Format::Pdf, dir.clone(), "many".to_string(), Some("many.pptx".to_string()), &bytes).unwrap();
    crate::export::export(crate::read_file(&path).unwrap().presentation, &options).unwrap();
    let pdf = std::fs::metadata(dir.join("many.pdf")).expect("the PDF").len();
    assert!(pdf > 100_000, "the PDF has the pictures ({pdf} bytes)");
    let _ = std::fs::remove_dir_all(&dir);
}
