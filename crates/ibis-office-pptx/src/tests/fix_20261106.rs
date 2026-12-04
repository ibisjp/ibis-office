// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 2026-11-06: fixes found by eye before the release: the placeholder's buttons (the toolbar's size), cropping a picture
//! from the menu or the panel (the part that stays is not stretched), turning a picture with its handle, and the format
//! pane's changes to a picture. Pictures are in `target/scenario/<name>/`.
use crate::shell::scenario::Scenario;
use crate::scenarios::SlideSteps;
use ibis_doc_model::{Crop, EmuPoint, ShapeId, ShapeKind};
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::fix_20261106_placeholder_buttons_are_the_toolbars_size", placeholder_buttons),
        ("pptx::fix_20261106_menu_crop_keeps_the_part_that_stays", menu_crop),
        ("pptx::fix_20261106_picture_turns_with_its_handle", picture_turns),
        ("pptx::fix_20261106_format_pane_changes_a_picture", pane_changes_picture),
        ("pptx::k0119_a_plain_turned_picture_is_drawn_by_the_gpu_from_its_one_texture", turned_picture_is_drawn_by_the_gpu),
        ("pptx::k0119t_13_a_negative_crop_turned_is_drawn_by_the_gpu_with_its_margin", negative_crop_turned_is_drawn_by_the_gpu),
        ("pptx::k0119_a_duotone_picture_is_drawn_by_the_gpu_from_its_one_texture", duotone_picture_is_drawn_by_the_gpu),
        ("pptx::k0119_a_picture_with_one_color_effect_is_drawn_by_the_gpu_from_its_one_texture", one_color_effect_is_drawn_by_the_gpu),
        ("pptx::k0119_a06_writes_the_picture_files_for_the_office_comparison", a06_files),
        ("pptx::k0119_a_picture_with_rounded_corners_is_drawn_by_the_gpu_from_its_one_texture", rounded_picture_is_drawn_by_the_gpu),
        ("pptx::k0119_an_elliptical_picture_is_drawn_by_the_gpu_from_its_one_texture", elliptical_picture_is_drawn_by_the_gpu),
        ("pptx::k0119_a_picture_cut_to_a_triangle_is_drawn_by_the_gpu_from_its_one_texture", triangle_picture_is_drawn_by_the_gpu),
    ]
}

/// The plan's slide 3 with a 120 x 60 picture dropped on it (selected).
pub(super) fn with_picture() -> (Scenario, ShapeId) {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.page(3);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-drop");
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("fix-20261106.png");
    let mut out = Vec::new();
    // Left half red, right half blue: a stretch shows as a changed boundary.
    let image = image::RgbaImage::from_fn(120, 60, |x, y| if x < 60 { image::Rgba([220, 40, 40, 255]) } else if y < 30 { image::Rgba([40, 40, 220, 255]) } else { image::Rgba([40, 180, 220, 255]) });
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    std::fs::write(&png, out).unwrap();
    let target = s.at(EmuPoint::new(6_000_000, 3_000_000));
    s.drop_files(target, vec![png]);
    let id = s.with(|e, _| e.selected_shapes().first().map(|sh| (matches!(sh.kind, ShapeKind::Picture(_)), sh.id))).expect("selected");
    assert!(id.0, "the picture is selected");
    (s, id.1)
}

fn placeholder_buttons() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    // A new slide in the layout with a content placeholder: its four buttons (table, chart, picture, video).
    let layout = s.with(|e, _| e.presentation().layouts.iter().find(|l| l.name.contains("コンテンツ") || l.name.contains("Content")).or(e.presentation().layouts.get(1)).or(e.presentation().layouts.first()).map(|l| l.id)).expect("a layout"); // i18n-ok（試験・ファイルの中の日本語のデータ）
    s.update(move |e, w, cx| e.add_slide_with_layout(layout, w, cx));
    s.screenshot("placeholder-buttons");
}

fn menu_crop() {
    use crate::shell::crop_mode::full_extent;
    let (mut s, id) = with_picture();
    let state = |s: &mut Scenario| s.with(|e, _| { let sh = e.slide().shape(id).unwrap(); let ShapeKind::Picture(p) = &sh.kind else { panic!() }; (sh.frame, p.crop) });
    let (frame0, crop0) = state(&mut s);
    let whole = full_extent(frame0, crop0).unwrap();
    s.screenshot("crop-before");
    for crop in [Crop { left: 20_000, ..Default::default() }, Crop { left: 10_000, top: 10_000, right: 10_000, bottom: 10_000 }, Crop { right: 30_000, bottom: 25_000, ..Default::default() }] {
        s.update(move |e, _, cx| e.crop_selected_pictures(crop, cx));
        let (frame, c) = state(&mut s);
        assert_eq!(c, crop);
        let now = full_extent(frame, c).unwrap();
        let near = |a: i64, b: i64| (a - b).abs() <= 2;
        assert!(near(now.x, whole.x) && near(now.y, whole.y) && near(now.width, whole.width) && near(now.height, whole.height), "the whole picture stays: {whole:?} -> {now:?} ({crop:?}, frame {frame:?})");
    }
    s.screenshot("crop-after");
    // Reset gives the whole picture back at its place.
    s.update(|e, _, cx| e.crop_selected_pictures(Crop::default(), cx));
    let (frame, _) = state(&mut s);
    assert_eq!(frame, frame0);
    // An aspect ratio, from the menu's own entry.
    s.update(|e, _, cx| e.crop_selected_pictures_aspect(1, 1, cx));
    let (frame, c) = state(&mut s);
    let now = full_extent(frame, c).unwrap();
    assert!((now.width - whole.width).abs() <= 2 && (now.height - whole.height).abs() <= 2 && (frame.width - frame.height).abs() <= 2, "{frame:?} {c:?}");
    s.screenshot("crop-aspect");
}

fn picture_turns() {
    let (mut s, id) = with_picture();
    s.screenshot("turn-before");
    let handle = |s: &mut Scenario| {
        let (f, r) = s.with(|e, _| { let sh = e.slide().shape(id).unwrap(); (sh.frame, sh.rotation) });
        let scale = s.with(|e, _| e.slide_layout().unwrap().scale) as f64;
        let p = crate::interaction::rotation_handle_point(f, r, crate::interaction::ROTATE_HANDLE_PX as f64 / scale);
        s.at(EmuPoint::new(p.x.round() as i64, p.y.round() as i64))
    };
    let from = handle(&mut s);
    s.drag(from, (from.0 + 80.0, from.1 + 40.0));
    let r = s.with(|e, _| e.slide().shape(id).unwrap().rotation);
    s.wait(300);
    s.screenshot("turn-after");
    assert_ne!(r, 0, "the picture turned");
    // It is drawn turned: the picture put in after the file was opened has its data to wrap in SVG (as a file's picture has).
    let drawn = s.with(|e, _| { let ShapeKind::Picture(p) = &e.slide().shape(id).unwrap().kind else { panic!() }; e.resources.source(p.media).is_some() });
    assert!(drawn, "the inserted picture can be drawn turned");
}

fn pane_changes_picture() {
    use gpui_kit::component::input::InputEvent;
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    s.update(|e, _, cx| { e.sidebar_open = true; cx.notify(); });
    s.screenshot("pane-before");
    let set = |s: &mut Scenario, index: usize, value: &str| {
        let field = s.with(|e, _| e.pptx().unwrap().sidebar_settings.as_ref().expect("the settings").fields[index].clone());
        let value = value.to_string();
        s.update(move |_, w, cx| field.update(cx, |f, cx| { f.set_value(value, w, cx); cx.emit(InputEvent::Change); }));
    };
    let before = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    set(&mut s, 0, "9");
    let after = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    assert_eq!(after.width, 3_240_000, "the width typed in the pane: {before:?} -> {after:?}");
    set(&mut s, 2, "30");
    assert_eq!(s.with(|e, _| e.slide().shape(id).unwrap().rotation), 1_800_000, "the rotation typed in the pane");
    set(&mut s, 3, "5");
    assert_eq!(s.with(|e, _| e.slide().shape(id).unwrap().frame.x), 1_800_000, "x typed in the pane");
    s.screenshot("pane-after");
}

/// K0119: a plain picture turned by a quarter is drawn by the GPU from the picture's own texture (no SVG made for the angle: `Resources::rotated` stays empty), and
/// the colors are where the turn puts them: the left half (red) goes up, the right half's upper part (blue) to the lower right, its lower part (cyan) to the lower left.
fn turned_picture_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    s.update(|e, _, cx| { e.sidebar_open = true; cx.notify(); });
    let field = s.with(|e, _| e.pptx().unwrap().sidebar_settings.as_ref().expect("the settings").fields[2].clone());
    s.update(move |_, w, cx| field.update(cx, |f, cx| { f.set_value("90".to_string(), w, cx); cx.emit(gpui_kit::component::input::InputEvent::Change); }));
    s.wait(300);
    let path = s.screenshot("turned-90");
    let (frame, rotation) = s.with(|e, _| { let sh = e.slide().shape(id).unwrap(); (sh.frame, sh.rotation) });
    assert_eq!(rotation, 5_400_000);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let (cx_emu, cy_emu) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    let mut color_at = |dx: i64, dy: i64| {
        let (x, y) = s.at(EmuPoint::new(cx_emu + dx, cy_emu + dy));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let near = |a: (i32, i32, i32), b: (i32, i32, i32)| (a.0 - b.0).abs() <= 12 && (a.1 - b.1).abs() <= 12 && (a.2 - b.2).abs() <= 12;
    let (long, short) = (frame.width.max(frame.height), frame.width.min(frame.height));
    let up = color_at(0, -long / 4);
    let lower_right = color_at(short / 4, long / 4);
    let lower_left = color_at(-short / 4, long / 4);
    assert!(near(up, (220, 40, 40)), "red above the middle: {up:?}");
    assert!(near(lower_right, (40, 40, 220)), "blue at the lower right: {lower_right:?}");
    assert!(near(lower_left, (40, 180, 220)), "cyan at the lower left: {lower_left:?}");
    let derived = s.with(|e, _| e.resources.rotated_count());
    assert_eq!(derived, 0, "no picture was made for the angle");
}

/// K0119: a picture with a duotone alone is drawn by the GPU from its own texture with a color transform, and no picture is made for the colors. The picture is red
/// on the left (luminance 0.29 by Rec. 709 of (220, 40, 40)); a duotone from blue (dark) to yellow (light): out = dark + (light - dark) * luminance.
fn duotone_picture_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    let (dark, light) = (ibis_doc_model::Rgb(0x0000ff), ibis_doc_model::Rgb(0xffff00));
    s.update(move |e, _, cx| e.set_selected_pictures_duotone(Some((dark, light)), cx));
    s.wait(300);
    let path = s.screenshot("duotone");
    let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let mut color_at = |dx: i64, dy: i64| {
        let (x, y) = s.at(EmuPoint::new(frame.x + frame.width / 2 + dx, frame.y + frame.height / 2 + dy));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (f32::from(px[0]), f32::from(px[1]), f32::from(px[2]))
    };
    let luminance = |r: f32, g: f32, b: f32| (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
    let expect = |l: f32| (l * 255.0, l * 255.0, (1.0 - l) * 255.0);
    let near = |a: (f32, f32, f32), b: (f32, f32, f32)| (a.0 - b.0).abs() <= 14.0 && (a.1 - b.1).abs() <= 14.0 && (a.2 - b.2).abs() <= 14.0;
    let left = color_at(-frame.width / 4, 0);
    let right_top = color_at(frame.width / 4, -frame.height / 4);
    assert!(near(left, expect(luminance(220.0, 40.0, 40.0))), "the red half as a duotone: {left:?}");
    assert!(near(right_top, expect(luminance(40.0, 40.0, 220.0))), "the blue part as a duotone: {right_top:?}");
    assert_eq!(s.with(|e, _| e.resources.recoloured_count()), 0, "no picture was made for the colors");
}

/// K0119 step 3: one color effect that a matrix tells (here brightness +20 %: out = in + 0.2, then contrast +50 %: out = 2 * in - 0.5) is the GPU's: the red (220, 40, 40)
/// is (255, 91, 91), then (255, 0, 0); no picture is made for the colors.
fn one_color_effect_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    let sample = |s: &mut Scenario, label: &str| {
        let path = s.screenshot(label);
        let picture = image::open(&path).unwrap().to_rgba8();
        let scale = picture.width() as f32 / 1200.0;
        let (x, y) = s.at(EmuPoint::new(frame.x + frame.width / 4, frame.y + frame.height / 2));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let near = |a: (i32, i32, i32), b: (i32, i32, i32)| (a.0 - b.0).abs() <= 6 && (a.1 - b.1).abs() <= 6 && (a.2 - b.2).abs() <= 6;
    s.update(|e, _, cx| e.set_selected_pictures_luminance(Some((20_000, 0)), cx));
    s.wait(200);
    let bright = sample(&mut s, "bright");
    assert!(near(bright, (255, 91, 91)), "brightness +20 %: {bright:?}");
    s.update(|e, _, cx| e.set_selected_pictures_luminance(Some((0, 50_000)), cx));
    s.wait(200);
    let contrast = sample(&mut s, "contrast");
    assert!(near(contrast, (255, 0, 0)), "contrast +50 %: {contrast:?}");
    assert_eq!(s.with(|e, _| e.resources.recoloured_count()), 0, "no picture was made for the colors");
}

/// K0119 A06: the files Office draws to give the reference PDFs (`scripts/corpus/office_truth_win.ps1`) for the picture comparison (`target/a06/*.pptx`): the slide's picture is 400 x 200
/// pixels of a gradient with a grid, and each file turns, crops or colors it one way.
fn a06_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/a06");
    std::fs::create_dir_all(&dir).unwrap();
    let image = image::RgbaImage::from_fn(400, 200, |x, y| {
        let grid = x % 50 == 0 || y % 50 == 0;
        if grid { image::Rgba([20, 20, 20, 255]) } else { image::Rgba([(x * 255 / 400) as u8, (y * 255 / 200) as u8, (255 - x * 255 / 400) as u8, 255]) }
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    std::fs::write(dir.join("a06.png"), bytes).unwrap();
    // (name, rotation in degrees, crop, duotone, luminance)
    type Case = (&'static str, i32, Crop, Option<(ibis_doc_model::Rgb, ibis_doc_model::Rgb)>, Option<(i32, i32)>);
    let cases: Vec<Case> = vec![
        ("rot30", 30, Crop::default(), None, None),
        ("rot90", 90, Crop::default(), None, None),
        ("crop-rot30", 30, Crop { left: 20_000, top: 10_000, right: 10_000, bottom: 25_000 }, None, None),
        ("duotone", 0, Crop::default(), Some((ibis_doc_model::Rgb(0x0000ff), ibis_doc_model::Rgb(0xffff00))), None),
        ("duotone-rot45", 45, Crop::default(), Some((ibis_doc_model::Rgb(0x0000ff), ibis_doc_model::Rgb(0xffff00))), None),
        ("bright", 15, Crop::default(), None, Some((20_000, 0))),
        ("contrast", 0, Crop::default(), None, Some((0, 40_000))),
    ];
    for (name, degrees, crop, duotone, luminance) in cases {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.page(3);
        s.size(1200., 900.);
        let target = s.at(EmuPoint::new(6_000_000, 3_000_000));
        s.drop_files(target, vec![dir.join("a06.png")]);
        s.update(|e, w, cx| { e.sidebar_open = true; let _ = w; cx.notify(); });
        if degrees != 0 {
            let field = s.with(|e, _| e.pptx().unwrap().sidebar_settings.as_ref().expect("the settings").fields[2].clone());
            let value = degrees.to_string();
            s.update(move |_, w, cx| field.update(cx, |f, cx| { f.set_value(value, w, cx); cx.emit(gpui_kit::component::input::InputEvent::Change); }));
        }
        if crop != Crop::default() {
            s.update(move |e, _, cx| e.crop_selected_pictures(crop, cx));
        }
        if duotone.is_some() {
            s.update(move |e, _, cx| e.set_selected_pictures_duotone(duotone, cx));
        }
        if luminance.is_some() {
            s.update(move |e, _, cx| e.set_selected_pictures_luminance(luminance, cx));
        }
        s.save_as(&dir.join(format!("{name}.pptx")).display().to_string());
    }
}

/// K0119: a picture cut to a rounded rectangle (corner 50 % of the shorter side: a pill) is drawn by the GPU from its own texture with the sprite's corner radii, no SVG made:
/// the corner of its frame shows what is behind it, the middle shows the picture.
fn rounded_picture_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    s.update(|e, _, cx| e.crop_selected_pictures_corner(50_000, cx));
    s.wait(300);
    let path = s.screenshot("rounded");
    let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let mut at = |dx: i64, dy: i64| {
        let (x, y) = s.at(EmuPoint::new(frame.x + dx, frame.y + dy));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let corner = at(frame.width / 100, frame.height / 100);
    let middle = at(frame.width / 4, frame.height / 2);
    let is_red = |c: (i32, i32, i32)| (c.0 - 220).abs() <= 12 && (c.1 - 40).abs() <= 12 && (c.2 - 40).abs() <= 12;
    assert!(is_red(middle), "the picture's red in the middle: {middle:?}");
    assert!(!is_red(corner), "the corner is cut away: {corner:?}");
    assert_eq!(s.with(|e, _| e.resources.recoloured_count()), 0, "no picture was made for the corners");
}

/// K0119: a picture cut to an ellipse is drawn by the GPU from its own texture: the corner of the frame is cut away (what is behind shows), the middle and the middle of the
/// long sides show the picture, no picture is made.
fn elliptical_picture_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    s.update(|e, _, cx| e.crop_selected_pictures_to_geometry(Some(ibis_doc_model::Geometry::Ellipse), cx));
    s.wait(300);
    let path = s.screenshot("ellipse");
    let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let mut at = |fx: f32, fy: f32| {
        let (x, y) = s.at(EmuPoint::new(frame.x + (frame.width as f32 * fx) as i64, frame.y + (frame.height as f32 * fy) as i64));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let is_red = |c: (i32, i32, i32)| (c.0 - 220).abs() <= 12 && (c.1 - 40).abs() <= 12 && (c.2 - 40).abs() <= 12;
    // (0.25, 0.5) is inside the ellipse; (0.03, 0.03) is outside it; (0.15, 0.5) is inside (the left end is at 0).
    assert!(is_red(at(0.25, 0.5)), "inside: {:?}", at(0.25, 0.5));
    assert!(is_red(at(0.12, 0.5)), "near the left end, inside: {:?}", at(0.12, 0.5));
    assert!(!is_red(at(0.03, 0.03)), "the corner is cut away: {:?}", at(0.03, 0.03));
    assert!(!is_red(at(0.03, 0.97)), "the corner is cut away: {:?}", at(0.03, 0.97));
    assert_eq!(s.with(|e, _| e.resources.recoloured_count()), 0, "no picture was made for the shape");
}

/// K0119 B3: a picture cut to a triangle (a preset shape, its outline a few points) is drawn by the GPU from its own texture with the outline cut: the apex's side corners are
/// cut away, the middle and the lower corners show the picture, and no picture is made for the shape.
fn triangle_picture_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    let triangle = ibis_formats::preset_geometry("triangle");
    assert!(triangle.is_some(), "the preset");
    s.update(move |e, _, cx| e.crop_selected_pictures_to_geometry(triangle, cx));
    s.wait(300);
    let path = s.screenshot("triangle");
    let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let mut at = |fx: f32, fy: f32| {
        let (x, y) = s.at(EmuPoint::new(frame.x + (frame.width as f32 * fx) as i64, frame.y + (frame.height as f32 * fy) as i64));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let is_red = |c: (i32, i32, i32)| (c.0 - 220).abs() <= 12 && (c.1 - 40).abs() <= 12 && (c.2 - 40).abs() <= 12;
    assert!(is_red(at(0.25, 0.7)), "inside, left of the middle: {:?}", at(0.25, 0.7));
    assert!(is_red(at(0.1, 0.95)), "the lower left corner, inside: {:?}", at(0.1, 0.95));
    assert!(!is_red(at(0.05, 0.1)), "the upper left corner is cut: {:?}", at(0.05, 0.1));
    assert!(!is_red(at(0.2, 0.3)), "above the left side is cut: {:?}", at(0.2, 0.3));
    assert_eq!(s.with(|e, _| e.resources.recoloured_count()), 0, "no picture was made for the shape");
}

/// K0119 T13/T14: a picture with a negative crop (a transparent margin around the picture inside its frame), turned by a quarter, is drawn by the GPU from its own texture: no
/// picture is made for the angle or the margin (`derived_count` 0), the margin is the slide's own (white), and the picture is where the turn puts it.
fn negative_crop_turned_is_drawn_by_the_gpu() {
    let (mut s, id) = with_picture();
    s.size(1200., 900.);
    s.update(|e, _, cx| { e.sidebar_open = true; cx.notify(); });
    // A quarter of the picture's size added on every side: it is two thirds of the frame, in the middle.
    s.update(|e, _, cx| e.crop_selected_pictures(ibis_doc_model::Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 }, cx));
    let field = s.with(|e, _| e.pptx().unwrap().sidebar_settings.as_ref().expect("the settings").fields[2].clone());
    s.update(move |_, w, cx| field.update(cx, |f, cx| { f.set_value("90".to_string(), w, cx); cx.emit(gpui_kit::component::input::InputEvent::Change); }));
    s.wait(300);
    let path = s.screenshot("negative-crop-turned-90");
    let (frame, rotation) = s.with(|e, _| { let sh = e.slide().shape(id).unwrap(); (sh.frame, sh.rotation) });
    assert_eq!(rotation, 5_400_000);
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = picture.width() as f32 / 1200.0;
    let (cx_emu, cy_emu) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    let mut color_at = |dx: i64, dy: i64| {
        let (x, y) = s.at(EmuPoint::new(cx_emu + dx, cy_emu + dy));
        let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
        (i32::from(px[0]), i32::from(px[1]), i32::from(px[2]))
    };
    let white = |c: (i32, i32, i32)| c.0 > 240 && c.1 > 240 && c.2 > 240;
    // The turned frame is `frame.height` wide and `frame.width` high about the middle; the picture is two thirds of it, so the last sixth on each side is the margin.
    let (turned_w, turned_h) = (frame.height, frame.width);
    let inside = color_at(0, -turned_h / 4);
    assert!(!white(inside), "the picture is in the middle: {inside:?}");
    let top_margin = color_at(0, -(turned_h / 2 - turned_h / 12));
    let _ = turned_w;
    let left_margin = color_at(0, turned_h / 2 - turned_h / 12);
    assert!(white(top_margin), "the margin above is the slide's own: {top_margin:?}");
    assert!(white(left_margin), "the margin below is the slide's own: {left_margin:?}");
    let derived = s.with(|e, _| e.resources.derived_count());
    assert_eq!(derived, 0, "no picture was made for the angle or the margin");
}
