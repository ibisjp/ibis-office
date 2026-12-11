// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0119 T5 (`tasks/doc/test-design/K0119-gpu-image-ops.md` 6.1): the same picture given the same thing (a turn, a mirror, a crop, a colour, a shape, an effect) on the three screens
//! (the document, the sheet, the slide) makes the same number of pictures of it (`Resources::derived_count`): the three draw a picture through the same path. The table is written to
//! `target/k0119/t05.tsv`.
use super::Scenario;
use crate::docx::ext::*;
use ibis_doc_model::{Command, Crop, EmuRect, Geometry, PictureLook, Reflection, Rgb, Shadow, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0119t_05_three_screens_agree_on_the_derived_count", three_screens_agree as fn()),
        ("shell::k0119t_15_cropping_by_hand_makes_nothing_while_dragging", cropping_by_hand),
        ("shell::k0119t_10_turn_is_about_the_frame_centre_with_crop", turn_about_the_frame_centre),
        ("shell::k0119t_11_pixels_at_every_zoom", pixels_at_every_zoom),
        ("shell::k0119t_16_crop_with_a_cut_shape", crop_with_a_cut_shape),
        ("shell::k0119t_22_cut_shape_turns_and_mirrors_with_the_picture", cut_shape_turned_and_mirrored),
        // A negative crop: the GPU's sprite (the frame's part the picture covers) is placed where the frame's turn about its centre puts it and cut by the frame's shape
        // (`margin_sprite`); it was turned about its own centre and cut by the shape fitted to the picture.
        ("shell::k0119t_10b_a_negative_crop_turns_about_the_frame_centre", turn_about_the_frame_centre_negative),
        ("shell::k0119t_11b_pixels_at_every_zoom_with_a_negative_crop", pixels_at_every_zoom_negative),
        ("shell::k0119t_16b_a_negative_crop_with_a_cut_shape", crop_with_a_cut_shape_negative),
        ("shell::k0119t_21_every_preset_geometry_cut_on_the_gpu", every_preset_geometry),
        ("shell::k0119t_18_crop_is_a_share_of_the_picture_not_of_its_pixels", crop_is_a_share),
        // The document's picture had no file in its resources (`Resources::source` now falls back on the picture put in `images`): it cast its frame's shadow.
        ("shell::k0119t_05b_a_shadow_is_drawn_the_same_way_on_the_three_screens", shadow_on_three_screens),
        // Crop mode let a handle go no further than the picture's edge; dragged out, it now makes a negative crop (a transparent margin), as PowerPoint does.
        ("shell::k0119t_15b_a_crop_handle_dragged_out_makes_a_negative_crop", cropping_out_by_hand),
        // The SVG way flipped a cut shape's outline twice (in `rotated_image` and in the SVG's turn), back upright.
        ("shell::k0119t_22b_svg_way_turns_an_upside_down_cut_shape", cut_shape_upside_down_and_turned),
        // The window's one table of the outlines pictures are cut to (the fork's scene.rs) kept every outline it was given and was full after some 60 different shapes
        // (65,536 points): a picture given a new outline after that was not cut. Each frame now has a table of the outlines it draws (`ShapeTable`), from the window's `ShapeCache`.
        ("shell::k0119t_23b_a_window_keeps_cutting_after_many_shapes", many_shapes_in_one_window),
    ]
}

/// What is not right yet (K0119): run with `--ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const KINDS: [(ibis_formats::Kind, &str); 3] = [(ibis_formats::Kind::Document, "docx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Presentation, "pptx")];

fn png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(120, 60, |x, y| if x < 60 { image::Rgba([220, 40, 40, 255]) } else if y < 30 { image::Rgba([40, 40, 220, 255]) } else { image::Rgba([255, 255, 255, 255]) });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// The look given (as a document's picture has it; a slide's and a sheet's picture are given the same).
type Edit = fn(&mut PictureLook);

fn cases() -> Vec<(&'static str, Edit)> {
    vec![
        ("plain", |_| {}),
        ("turned 45", |l| l.rotation = 45 * 60_000),
        ("mirrored", |l| l.flip_h = true),
        ("upside down and turned 30", |l| (l.flip_v, l.rotation) = (true, 30 * 60_000)),
        ("crop 4 sides", |l| l.crop = Crop { left: 10_000, top: 20_000, right: 30_000, bottom: 5_000 }),
        ("negative crop", |l| l.crop = Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 }),
        ("mixed crop, turned 45", |l| (l.crop, l.rotation) = (Crop { left: -20_000, top: 10_000, right: 15_000, bottom: -5_000 }, 45 * 60_000)),
        ("duotone", |l| l.duotone = Some((Rgb(0x203060), Rgb(0xf0e0c0)))),
        ("grayscale", |l| l.effects.grayscale = true),
        ("luminance", |l| l.luminance = Some((20_000, 10_000))),
        ("transparent colour", |l| l.clear = Some(Rgb(0xffffff))),
        ("saturation", |l| l.effects.saturation = Some(150_000)),
        ("ellipse", |l| l.geometry = Some(Geometry::Ellipse)),
        ("rounded rectangle, turned 30", |l| (l.geometry, l.rotation) = (Some(Geometry::RoundRect { radius: 20_000 }), 30 * 60_000)),
        ("soft edge", |l| l.soft_edge = Some(63_500)),
        ("reflection", |l| l.reflection = Some(Reflection::standard(0, 90_000))),
        ("duotone, crop and turn", |l| {
            l.duotone = Some((Rgb(0x203060), Rgb(0xf0e0c0)));
            l.crop = Crop { left: 10_000, top: 0, right: 0, bottom: 0 };
            l.rotation = 60 * 60_000;
        }),
    ]
}

/// A new file of `kind` with the picture put in as the screen puts one in, given `edit`, drawn; how many pictures were made of it.
fn made(kind: ibis_formats::Kind, edit: Edit) -> usize {
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    let mut look = PictureLook::default();
    edit(&mut look);
    if kind == ibis_formats::Kind::Document {
        use crate::docx::scenarios::DocSteps;
        use ibis_doc_model::{FlowCommand, FlowPos};
        let p = s.paragraph(0).0;
        let at = FlowPos::new(p, 0);
        s.update(move |e, _, cx| {
            e.set_caret(at, false, cx);
            e.doc_insert_picture(png(), ibis_doc_model::MediaFormat::Png, cx);
            e.run_flow(vec![FlowCommand::SetPictureSize { at, size: ibis_doc_model::EmuSize::new(2_400_000, 1_200_000) }, FlowCommand::SetPictureLook { at, look }], cx);
            e.set_selection(Vec::new());
        });
    } else {
        s.update(move |e, _, cx| {
            let id = e.insert_picture("k0119-t05.png", png(), cx).expect("the picture goes in");
            let slide = e.current_slide;
            let mut shape = e.slide().shape(id).unwrap().clone();
            shape.frame = EmuRect::new(1_000_000, 1_000_000, 2_400_000, 1_200_000);
            (shape.rotation, shape.flip_h, shape.flip_v) = (look.rotation, look.flip_h, look.flip_v);
            if let ShapeKind::Picture(p) = &mut shape.kind {
                p.crop = look.crop;
                p.luminance = look.luminance;
                p.duotone = look.duotone;
                p.effects = look.effects.clone();
                p.soft_edge = look.soft_edge;
                p.shadow = look.shadow;
                p.reflection = look.reflection;
                p.clear = look.clear;
                p.geometry = look.geometry.clone();
            }
            let index = e.slide().shapes.len() - 1;
            e.run(vec![Command::DeleteShape { slide, shapes: vec![id], with_attached: false }, Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
            e.set_selection(Vec::new());
        });
    }
    s.settle();
    s.wait(300);
    s.with(|e, _| e.resources.derived_count())
}

/// The shadow (K4 of the design: a picture may be made for it): made on the three screens alike, or on none.
fn shadow_on_three_screens() {
    agree(vec![("shadow", |l| l.shadow = Some(Shadow { blur: 38_100, distance: 38_100, direction: 2_700_000, ..Shadow::default() }))], "t05b.tsv");
}

fn three_screens_agree() {
    agree(cases(), "t05.tsv");
}

/// Whether a picture is made for each change, the same on the three screens (the slide's count is the slide's and its thumbnail's, so whether, not how many, is compared).
fn agree(cases: Vec<(&'static str, Edit)>, table: &str) {
    let mut report = String::from("change\tdocx\txlsx\tpptx\n");
    let mut bad = Vec::new();
    for (name, edit) in cases {
        let counts: Vec<usize> = KINDS.iter().map(|(kind, _)| made(*kind, edit)).collect();
        report.push_str(&format!("{name}\t{}\t{}\t{}\n", counts[0], counts[1], counts[2]));
        if counts.iter().any(|c| (*c > 0) != (counts[0] > 0)) {
            bad.push(format!("{name}: docx {}, xlsx {}, pptx {}", counts[0], counts[1], counts[2]));
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(table), &report);
    assert!(bad.is_empty(), "the three screens make a different number of pictures:\n{}\n{report}", bad.join("\n"));
}

/// K0119 T15 (the presentation screen): a picture cropped by hand (crop mode: its left handle dragged in by a tenth in 10 moves; T15b: out past the picture's edge by a tenth, a negative crop, in 10
/// moves each) makes no picture of it at any move of the drag (`derived_count` 0 after each frame drawn: a picture made at every frame of a drag was the hole), nor when the crop is kept
/// (Enter), nor by the crop's other ways in (`crop_selected_pictures`, a shape, round corners; the aspect ratio is the presentation crate's `menu_crop`). The crop kept is the one dragged.
fn cropping_by_hand() {
    crop_by_hand(&[("dragged in", 1.0f32)], "t15-pptx.tsv");
}

fn cropping_out_by_hand() {
    crop_by_hand(&[("dragged out (negative)", -1.0f32)], "t15b-pptx.tsv");
}

fn crop_by_hand(drags: &[(&str, f32)], table: &str) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
    let mut bad = Vec::new();
    let mut report = String::from("way\tcrop\tderived\n");
    for &(name, tenths) in drags {
        let mut s = Scenario::start_view();
        s.size(1200., 900.);
        s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
        s.settle();
        s.update(|e, _, cx| { e.insert_picture("k0119-t15.png", png(), cx).expect("the picture goes in"); });
        s.update(|e, w, cx| e.begin_crop_mode(w, cx));
        s.settle();
        let (from, step) = s.with(|e, _| {
            let layout = e.slide_layout().expect("laid out");
            let kept = e.crop_mode_kept().expect("crop mode");
            let at = |x: i64, y: i64| (f32::from(layout.origin.x + layout.to_px(x)), f32::from(layout.origin.y + layout.to_px(y)));
            let from = at(kept.x, kept.y + kept.height / 2);
            let to = at(kept.x + kept.width / 10, kept.y + kept.height / 2);
            (from, (to.0 - from.0) / 10.0)
        });
        s.dispatch(vec![
            PlatformInput::MouseMove(MouseMoveEvent { position: point(px(from.0), px(from.1)), ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: point(px(from.0), px(from.1)), click_count: 1, ..Default::default() }),
        ]);
        let mut at = from;
        for n in 0..10 {
            at = (from.0 + step * tenths * (n + 1) as f32, from.1);
            s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: point(px(at.0), px(at.1)), pressed_button: Some(MouseButton::Left), ..Default::default() })]);
            s.wait(60);
            let derived = s.with(|e, _| e.resources.derived_count());
            if derived != 0 {
                bad.push(format!("{name}: {derived} pictures made at move {}", n + 1));
                break;
            }
        }
        s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(px(at.0), px(at.1)), click_count: 1, ..Default::default() })]);
        let crop = s.with(|e, _| e.crop_mode_crop().expect("crop mode"));
        if (crop.left - (10_000.0 * tenths) as i32).abs() > 600 || crop.top != 0 || crop.right != 0 || crop.bottom != 0 {
            bad.push(format!("{name}: the crop dragged is {crop:?}"));
        }
        s.key("enter");
        s.wait(200);
        let derived = s.with(|e, _| e.resources.derived_count());
        report.push_str(&format!("{name}\t{crop:?}\t{derived}\n"));
        if derived != 0 {
            bad.push(format!("{name}: {derived} pictures made once kept"));
        }
        // The other ways in, on the cropped picture.
        let others: [(&str, fn(&mut Scenario)); 3] = [
            ("crop typed", |s| s.update(|e, _, cx| e.crop_selected_pictures(Crop { left: 10_000, top: 10_000, right: 10_000, bottom: 10_000 }, cx))),
            ("to an ellipse", |s| s.update(|e, _, cx| e.crop_selected_pictures_to_geometry(Some(Geometry::Ellipse), cx))),
            ("round corners", |s| s.update(|e, _, cx| e.crop_selected_pictures_corner(20_000, cx))),
        ];
        for (way, f) in others {
            f(&mut s);
            s.wait(200);
            let derived = s.with(|e, _| e.resources.derived_count());
            report.push_str(&format!("{name}, then {way}\t-\t{derived}\n"));
            if derived != 0 {
                bad.push(format!("{name}, then {way}: {derived} pictures made"));
            }
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(table), &report);
    assert!(bad.is_empty(), "cropping by hand:\n{}\n{report}", bad.join("\n"));
}

/// A 120 x 60 picture with no white in it (red on the left, blue and cyan on the right), so its pixels are told from the white slide.
fn saturated_png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(120, 60, |x, y| if x < 60 { image::Rgba([220, 40, 40, 255]) } else if y < 30 { image::Rgba([40, 40, 220, 255]) } else { image::Rgba([40, 180, 220, 255]) });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// K0119 T10 (the presentation screen): a picture is turned about its frame's centre, with a crop too: where the picture is seen (its coloured pixels' box on the screen) is the frame's
/// part the picture covers (all of it for a positive crop; for a negative one, the picture without the transparent margin) turned about the frame's centre (not about the picture's own
/// centre nor the seen part's), for crops none, positive, negative and mixed, at 0, 30, 90 and 135 degrees, to 2 pixels.
fn turn_about_the_frame_centre() {
    turned_about_the_frame_centre(&[("none", Crop::default()), ("left 20%", Crop { left: 20_000, top: 0, right: 0, bottom: 0 }), ("4 sides", Crop { left: 10_000, top: 20_000, right: 5_000, bottom: 15_000 })], "t10-pptx.tsv");
}

fn turn_about_the_frame_centre_negative() {
    turned_about_the_frame_centre(&[("negative left 25%", Crop { left: -25_000, top: 0, right: 0, bottom: 0 }), ("mixed", Crop { left: -20_000, top: 10_000, right: 15_000, bottom: -30_000 })], "t10b-pptx.tsv");
}

fn turned_about_the_frame_centre(crops: &[(&str, Crop)], table: &str) {
    let mut bad = Vec::new();
    let mut report = String::from("crop\tangle\texpected centre\tseen centre\n");
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s.settle();
    let id = s.update(|e, _, cx| e.insert_picture("k0119-t10.png", saturated_png(), cx)).expect("the picture goes in");
    let frame = EmuRect::new(3_000_000, 2_000_000, 2_400_000, 1_200_000);
    for &(name, crop) in crops {
        for angle in [0, 30, 90, 135] {
            s.update(move |e, _, cx| {
                let slide = e.current_slide;
                let mut shape = e.slide().shape(id).unwrap().clone();
                shape.frame = frame;
                if let ShapeKind::Picture(p) = &mut shape.kind {
                    p.crop = crop;
                }
                e.run(vec![Command::SetShapeKind { slide, shape: id, kind: Box::new(shape.kind.clone()) }, Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: false }, Command::SetTransform { slide, shape: id, rotation: angle * 60_000, flip_h: false, flip_v: false }], cx);
                e.set_selection(Vec::new());
                cx.notify();
            });
            s.settle();
            s.wait(150);
            // The part of the frame (0 to 1 across and down) the picture covers: the picture is the frame widened by the crop's shares.
            let frac = |v: i32| v as f64 / 100_000.0;
            let covered = |a: i32, b: i32| {
                let whole = 1.0 / (1.0 - frac(a) - frac(b));
                let start = -frac(a) * whole;
                (start.max(0.0) + (start + whole).min(1.0)) / 2.0
            };
            let (u, v) = (covered(crop.left, crop.right), covered(crop.top, crop.bottom));
            let (ox, oy, k) = s.with(|e, _| {
                let layout = e.slide_layout().expect("laid out");
                (f32::from(layout.origin.x), f32::from(layout.origin.y), f32::from(layout.to_px(1_000_000)) / 1_000_000.0)
            });
            let (w, h) = (frame.width as f64 * k as f64, frame.height as f64 * k as f64);
            let (cx0, cy0) = (ox as f64 + (frame.x as f64 + frame.width as f64 / 2.0) * k as f64, oy as f64 + (frame.y as f64 + frame.height as f64 / 2.0) * k as f64);
            let (dx, dy) = ((u - 0.5) * w, (v - 0.5) * h);
            let t = (angle as f64).to_radians();
            let expected = (cx0 + dx * t.cos() - dy * t.sin(), cy0 + dx * t.sin() + dy * t.cos());
            let path = s.screenshot(&format!("k0119-t10-{}-{angle}", name.replace([' ', '%'], "")));
            let picture = image::open(&path).unwrap().to_rgba8();
            let ps = picture.width() as f64 / 1200.0;
            let reach = (w * w + h * h).sqrt();
            let (x0, x1) = (((cx0 - reach) * ps).max(0.0) as u32, (((cx0 + reach) * ps) as u32).min(picture.width() - 1));
            let (y0, y1) = (((cy0 - reach) * ps).max(0.0) as u32, (((cy0 + reach) * ps) as u32).min(picture.height() - 1));
            let (mut l, mut t_, mut r, mut b) = (u32::MAX, u32::MAX, 0, 0);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let p = picture.get_pixel(x, y).0;
                    let (mx, mn) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
                    if mx as i32 - mn as i32 > 120 {
                        (l, t_, r, b) = (l.min(x), t_.min(y), r.max(x), b.max(y));
                    }
                }
            }
            if l == u32::MAX {
                bad.push(format!("{name} at {angle}: the picture is not seen"));
                continue;
            }
            let seen = ((l + r + 1) as f64 / 2.0 / ps, (t_ + b + 1) as f64 / 2.0 / ps);
            report.push_str(&format!("{name}\t{angle}\t{:.1},{:.1}\t{:.1},{:.1}\n", expected.0, expected.1, seen.0, seen.1));
            if (seen.0 - expected.0).abs() > 2.0 || (seen.1 - expected.1).abs() > 2.0 {
                bad.push(format!("{name} at {angle}: seen about {seen:?}, the frame's turn puts it about {expected:?}"));
            }
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(table), &report);
    assert!(bad.is_empty(), "turned about the frame's centre:\n{}\n{report}", bad.join("\n"));
}

/// One picture of the slide drawn by the GPU and by the SVG way (M6, `Resources::force_derived`).
struct Look {
    crop: Crop,
    geometry: Option<Geometry>,
    rotation: i32,
    flip: (bool, bool),
    zoom: f32,
}

/// The pixels of the slide's picture (`look`) drawn by the GPU and by the SVG way: how many differ by more than 48 in a channel, how many may (a band of 2 pixels each side of the
/// outline, as many more as the zoom is over 100 %: where the two ways' edges are smoothed differently, the SVG's picture made at the picture's own size and enlarged), and how many
/// pictures the GPU made of it.
fn gpu_and_svg(name: &str, look: &Look) -> (usize, usize, usize) {
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s.settle();
    let id = s.update(|e, _, cx| e.insert_picture("k0119-m6.png", saturated_png(), cx)).expect("the picture goes in");
    let frame = EmuRect::new(3_000_000, 2_000_000, 2_400_000, 1_200_000);
    let (crop, geometry, rotation, (flip_h, flip_v), zoom) = (look.crop, look.geometry.clone(), look.rotation, look.flip, look.zoom);
    s.update(move |e, w, cx| {
        let slide = e.current_slide;
        let mut kind = e.slide().shape(id).unwrap().kind.clone();
        if let ShapeKind::Picture(p) = &mut kind {
            p.crop = crop;
            p.geometry = geometry;
        }
        e.run(vec![Command::SetShapeKind { slide, shape: id, kind: Box::new(kind) }, Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: false }, Command::SetTransform { slide, shape: id, rotation: rotation * 60_000, flip_h, flip_v }], cx);
        e.set_selection(Vec::new());
        e.set_zoom(Some(zoom), w, cx);
        cx.notify();
    });
    s.settle();
    s.wait(200);
    let derived = s.with(|e, _| e.resources.derived_count());
    let tag = name.replace([' ', '%', ',', '.'], "-");
    let gpu = image::open(s.screenshot(&format!("k0119-m6-{tag}-gpu"))).unwrap().to_rgba8();
    s.update(|e, _, cx| {
        e.resources.force_derived(true);
        cx.notify();
    });
    s.settle();
    s.wait(300);
    let svg = image::open(s.screenshot(&format!("k0119-m6-{tag}-svg"))).unwrap().to_rgba8();
    s.update(|e, _, cx| {
        e.resources.force_derived(false);
        cx.notify();
    });
    let k = s.with(|e, _| f32::from(e.slide_layout().expect("laid out").to_px(1_000_000)) / 1_000_000.0) as f64;
    let ps = gpu.width() as f64 / 1200.0;
    let differ = if gpu.dimensions() != svg.dimensions() {
        usize::MAX
    } else {
        gpu.pixels().zip(svg.pixels()).filter(|(p, q)| p.0.iter().zip(q.0.iter()).any(|(x, y)| x.abs_diff(*y) > 48)).count()
    };
    let perimeter = 2.0 * (frame.width + frame.height) as f64 * k * ps;
    (differ, (perimeter * 4.0 * look.zoom.max(1.0) as f64) as usize, derived)
}

fn compare_all(cases: Vec<(String, Look)>, table: &str) {
    let mut bad = Vec::new();
    let mut report = String::from("look\tdiffering\tallowed\tderived by the GPU\n");
    for (name, look) in cases {
        let (differ, allowed, derived) = gpu_and_svg(&name, &look);
        report.push_str(&format!("{name}\t{differ}\t{allowed}\t{derived}\n"));
        if differ > allowed {
            bad.push(format!("{name}: {differ} pixels differ from the SVG way's (at most {allowed})"));
        }
        if derived != 0 {
            bad.push(format!("{name}: the GPU made {derived} pictures"));
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(table), &report);
    assert!(bad.is_empty(), "the GPU's drawing and the SVG way's:\n{}\n{report}", bad.join("\n"));
}

fn shapes() -> Vec<(&'static str, Option<Geometry>)> {
    vec![
        ("rectangle", None),
        ("ellipse", Some(Geometry::Ellipse)),
        ("rounded rectangle", Some(Geometry::RoundRect { radius: 20_000 })),
        ("triangle", ibis_formats::preset_geometry("triangle")),
        ("star", ibis_formats::preset_geometry("star5")),
    ]
}

/// K0119 T16: a picture cropped (positive, negative, mixed) and cut to a shape is cut by its frame's outline (not the picture's edge), the same by the GPU as by the SVG way.
fn crop_with_a_cut_shape() {
    cut_shapes_cropped(&[("crop 4 sides", Crop { left: 10_000, top: 20_000, right: 30_000, bottom: 5_000 }), ("crop left 40%", Crop { left: 40_000, top: 0, right: 0, bottom: 0 })], "t16-pptx.tsv");
}

fn crop_with_a_cut_shape_negative() {
    cut_shapes_cropped(&[("negative crop", Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 }), ("mixed crop", Crop { left: -20_000, top: 10_000, right: 15_000, bottom: -30_000 })], "t16b-pptx.tsv");
}

fn cut_shapes_cropped(crops: &[(&str, Crop)], table: &str) {
    let mut cases = Vec::new();
    for (shape, geometry) in shapes() {
        for &(crop_name, crop) in crops {
            cases.push((format!("{shape}, {crop_name}"), Look { crop, geometry: geometry.clone(), rotation: 0, flip: (false, false), zoom: 1.0 }));
        }
    }
    compare_all(cases, table);
}

/// K0119 T22: a picture cut to a shape and turned or mirrored: the outline turns and mirrors with the picture, the same by the GPU as by the SVG way.
fn cut_shape_turned_and_mirrored() {
    let symmetric = |name: &str| !matches!(name, "triangle" | "star");
    let ways = [("turned 30", 30, (false, false)), ("mirrored", 0, (true, false)), ("upside down", 0, (false, true)), ("upside down, turned 120", 120, (false, true)), ("mirrored, turned 45", 45, (true, false)), ("both, turned 200", 200, (true, true))];
    turned_cut_shapes(&ways, |shape, (_, (_, (_, flip_v)))| symmetric(shape) || !flip_v, "t22-pptx.tsv");
}

fn cut_shape_upside_down_and_turned() {
    let ways = [("upside down", 0, (false, true)), ("upside down, turned 120", 120, (false, true)), ("both, turned 200", 200, (true, true))];
    turned_cut_shapes(&ways, |shape, _| matches!(shape, "triangle" | "star"), "t22b-pptx.tsv");
}

fn turned_cut_shapes(ways: &[(&str, i32, (bool, bool))], take: impl Fn(&str, (&str, (i32, (bool, bool)))) -> bool, table: &str) {
    let mut cases = Vec::new();
    for (shape, geometry) in shapes() {
        for &(way, rotation, flip) in ways {
            if !take(shape, (way, (rotation, flip))) {
                continue;
            }
            cases.push((format!("{shape}, {way}"), Look { crop: Crop { left: 10_000, top: 0, right: 0, bottom: 0 }, geometry: geometry.clone(), rotation, flip, zoom: 1.0 }));
        }
    }
    compare_all(cases, table);
}

/// K0119 T11 (the zoom; the display's scale factor is the platform's, not set by a test): a picture turned, cropped and cut to an ellipse is drawn by the GPU as by the SVG way at 25 to
/// 400 % zoom.
fn pixels_at_every_zoom() {
    at_every_zoom(Crop { left: 10_000, top: 10_000, right: 0, bottom: 0 }, "t11-pptx.tsv");
}

fn pixels_at_every_zoom_negative() {
    at_every_zoom(Crop { left: 10_000, top: -10_000, right: 0, bottom: 0 }, "t11b-pptx.tsv");
}

fn at_every_zoom(crop: Crop, table: &str) {
    let mut cases = Vec::new();
    for zoom in [0.25f32, 0.5, 1.0, 2.0, 4.0] {
        cases.push((format!("zoom {zoom}"), Look { crop, geometry: Some(Geometry::Ellipse), rotation: 30, flip: (true, false), zoom }));
    }
    compare_all(cases, table);
}

/// The presets with no outline to fill (lines and connectors: their paths are not filled, `contours_of` takes none): the GPU has nothing to cut the picture to and the SVG way draws it.
const NOT_FILLED: &[&str] = &["bentConnector2", "bentConnector3", "bentConnector4", "bentConnector5", "curvedConnector2", "curvedConnector3", "curvedConnector4", "curvedConnector5", "line", "lineInv", "straightConnector1"];

/// K0119 T21: a picture cut to each preset shape of ECMA-376 (`presetShapeDefinitions.xml`, every one), turned 30 degrees and cropped by a tenth, is cut by the GPU from its own texture
/// (no picture made, but for `NOT_FILLED`), and its pixels are the SVG way's but on the edges (as `gpu_and_svg`). The table is `target/k0119/t21-pptx.tsv`.
fn every_preset_geometry() {
    presets_cut(true, "t21-pptx.tsv");
}

/// K0119 T23b: the presets of T21 one after another in one window.
fn many_shapes_in_one_window() {
    presets_cut(false, "t23b-pptx.tsv");
}

/// A new slide's picture in a new window.
fn picture_scene() -> (Scenario, ibis_doc_model::ShapeId) {
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s.settle();
    let id = s.update(|e, _, cx| e.insert_picture("k0119-t21.png", saturated_png(), cx)).expect("the picture goes in");
    (s, id)
}

fn presets_cut(fresh: bool, table: &str) {
    let mut scene = Some(picture_scene());
    let frame = EmuRect::new(3_000_000, 2_000_000, 2_400_000, 1_200_000);
    let k = scene.as_mut().expect("the scene").0.with(|e, _| f32::from(e.slide_layout().expect("laid out").to_px(1_000_000)) / 1_000_000.0) as f64;
    let mut bad = Vec::new();
    let mut report = String::from("preset\tdiffering\tallowed\tderived by the GPU\n");
    let names = ibis_formats::preset_names();
    assert!(names.len() > 150, "the presets: {}", names.len());
    for name in names {
        let Some(geometry) = ibis_formats::preset_geometry(&name) else {
            bad.push(format!("{name}: not read"));
            continue;
        };
        if fresh {
            drop(scene.take()); // one scenario alive at a time
            scene = Some(picture_scene());
        }
        let (s, id) = scene.as_mut().expect("the scene");
        let id = *id;
        s.update(move |e, _, cx| {
            let slide = e.current_slide;
            let mut kind = e.slide().shape(id).unwrap().kind.clone();
            if let ShapeKind::Picture(p) = &mut kind {
                p.crop = Crop { left: 10_000, top: 0, right: 0, bottom: 0 };
                p.geometry = Some(geometry);
            }
            e.run(vec![Command::SetShapeKind { slide, shape: id, kind: Box::new(kind) }, Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: false }, Command::SetTransform { slide, shape: id, rotation: 30 * 60_000, flip_h: false, flip_v: false }], cx);
            e.set_selection(Vec::new());
            cx.notify();
        });
        s.settle();
        s.wait(100);
        // The pictures the previous shape made are let go (in one window, the slide's thumbnail of a line or a connector before it, drawn the SVG way, was counted here):
        // only those this shape makes are counted.
        s.update(|e, _, cx| {
            e.resources.force_derived(false);
            cx.notify();
        });
        s.settle();
        s.wait(100);
        let derived = s.with(|e, _| e.resources.derived_count());
        let gpu = image::open(s.screenshot("k0119-t21-gpu")).unwrap().to_rgba8();
        s.update(|e, _, cx| {
            e.resources.force_derived(true);
            cx.notify();
        });
        s.settle();
        s.wait(150);
        let svg = image::open(s.screenshot("k0119-t21-svg")).unwrap().to_rgba8();
        s.update(|e, _, cx| {
            e.resources.force_derived(false);
            cx.notify();
        });
        let ps = gpu.width() as f64 / 1200.0;
        let differ = if gpu.dimensions() != svg.dimensions() {
            usize::MAX
        } else {
            gpu.pixels().zip(svg.pixels()).filter(|(p, q)| p.0.iter().zip(q.0.iter()).any(|(x, y)| x.abs_diff(*y) > 48)).count()
        };
        // 2 pixels each side of the outline: 4 for each pixel of the picture's edge in the SVG way's drawing (a star's or a gear's edge is longer than its frame's).
        let allowed = 4 * edge_pixels(&svg).max((2.0 * (frame.width + frame.height) as f64 * k * ps) as usize);
        report.push_str(&format!("{name}\t{differ}\t{allowed}\t{derived}\n"));
        let over = NOT_FILLED.contains(&name.as_str());
        if derived != 0 && !over {
            bad.push(format!("{name}: {derived} pictures made"));
        }
        if derived == 0 && over {
            bad.push(format!("{name}: in NOT_FILLED but cut by the GPU (take it out)"));
        }
        if differ > allowed {
            bad.push(format!("{name}: {differ} pixels differ from the SVG way's (at most {allowed})"));
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(table), &report);
    assert!(bad.is_empty(), "every preset shape:\n{}\n(table: target/k0119/{table})", bad.join("\n"));
}

/// How many pixels of the picture's colours (saturated: the slide and the text are not) have a neighbour that is not: the length of its edge, in pixels.
fn edge_pixels(image: &image::RgbaImage) -> usize {
    let coloured = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        p[0].max(p[1]).max(p[2]) as i32 - p[0].min(p[1]).min(p[2]) as i32 > 120
    };
    let (w, h) = image.dimensions();
    (1..h.saturating_sub(1)).flat_map(|y| (1..w.saturating_sub(1)).map(move |x| (x, y))).filter(|&(x, y)| coloured(x, y) && !(coloured(x - 1, y) && coloured(x + 1, y) && coloured(x, y - 1) && coloured(x, y + 1))).count()
}

/// A picture `w` x `h` in three bands across (red to 0.3 of the width, blue to 0.6, cyan after), two bands down (dark in the lower half), whatever its size.
fn banded_png(w: u32, h: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(w, h, |x, y| {
        let u = x as f32 / w as f32;
        let dark = y * 2 >= h;
        let [r, g, b] = if u < 0.3 { [220, 40, 40] } else if u < 0.6 { [40, 40, 220] } else { [40, 180, 220] };
        if dark { image::Rgba([r / 2, g / 2, b / 2, 255]) } else { image::Rgba([r, g, b, 255]) }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// K0119 T18: the crop is a share of the picture, not of its pixels: the same picture 16,000 pixels wide (the largest the app reads; made smaller on the CPU to the size it is shown
/// at first, K1) and 1,600 wide, given the same crop and turn, show the same part at the same place (the pixels differ only on the edges and the bands' borders, as `edge_pixels` counts).
fn crop_is_a_share() {
    let draw = |w: u32, h: u32, name: &str| {
        let mut s = Scenario::start_view();
        s.size(1200., 900.);
        s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
        s.settle();
        let data = banded_png(w, h);
        let id = s.update(move |e, _, cx| e.insert_picture("k0119-t18.png", data, cx)).expect("the picture goes in");
        let frame = EmuRect::new(3_000_000, 2_000_000, 2_400_000, 1_200_000);
        s.update(move |e, _, cx| {
            let slide = e.current_slide;
            let mut kind = e.slide().shape(id).unwrap().kind.clone();
            if let ShapeKind::Picture(p) = &mut kind {
                p.crop = Crop { left: 35_000, top: 10_000, right: 10_000, bottom: 0 };
            }
            e.run(vec![Command::SetShapeKind { slide, shape: id, kind: Box::new(kind) }, Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: false }, Command::SetTransform { slide, shape: id, rotation: 30 * 60_000, flip_h: false, flip_v: false }], cx);
            e.set_selection(Vec::new());
            cx.notify();
        });
        s.settle();
        s.wait(1500);
        let derived = s.with(|e, _| e.resources.derived_count());
        (image::open(s.screenshot(name)).unwrap().to_rgba8(), derived)
    };
    let (large, large_derived) = draw(16_000, 160, "k0119-t18-large");
    let (small, small_derived) = draw(1_600, 16, "k0119-t18-small");
    let differ = if large.dimensions() != small.dimensions() {
        usize::MAX
    } else {
        large.pixels().zip(small.pixels()).filter(|(p, q)| p.0.iter().zip(q.0.iter()).any(|(x, y)| x.abs_diff(*y) > 48)).count()
    };
    // The edges, and the borders between the bands (the picture's own edges in its colours), 2 pixels each side.
    let allowed = 4 * edge_pixels(&small);
    let report = format!("large derived\tsmall derived\tdiffering\tallowed\n{large_derived}\t{small_derived}\t{differ}\t{allowed}\n");
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t18-pptx.tsv"), &report);
    assert_eq!((large_derived, small_derived), (0, 0), "no picture made:\n{report}");
    assert!(differ <= allowed, "the same crop of the large picture and the small one differ:\n{report}");
}
