// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0119 T1-T3 (`tasks/doc/test-design/K0119-gpu-image-ops.md` 6.1) for the presentation screen: a picture is given one thing at a time (a crop, a negative crop, a colour effect, a shape, a border...),
//! unturned and turned by 45 degrees, and drawn; the number of pictures made of the picture for it (`Resources::derived_count`: a picture made for an angle, a cut or colours) is what the allowed
//! table (4 of the design) says: none, except the rows of `ALLOWED` (each with the reason). A row that makes one and is not in the table fails; a row of the table that makes none fails too (the
//! table is made shorter as the GPU takes each path). The table of what each row made is written to `target/k0119/t03-pptx.tsv`.
use crate::scenarios::SlideSteps;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{ArtisticEffect, Crop, EmuPoint, Geometry, Picture, Rgb, ShapeId, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::k0119t_03_the_pictures_made_for_one_change_are_the_allowed_table", the_table as fn()),
        ("pptx::k0119t_24_a_picture_fill_is_cut_and_turned_by_the_gpu", picture_fills),
        ("pptx::k0119t_07_turning_36_times_makes_nothing", turning_36_times),
        ("pptx::k0119t_77_hundred_changes_keep_one_texture", a_hundred_changes),
    ]
}

type Edit = fn(&mut Picture);

fn crop(l: i32, t: i32, r: i32, b: i32) -> Crop {
    Crop { left: l, top: t, right: r, bottom: b }
}

/// (name, what is given to the picture).
fn cases() -> Vec<(&'static str, Edit)> {
    vec![
        ("plain", |_| {}),
        ("crop left 20%", |p| p.crop = crop(20_000, 0, 0, 0)),
        ("crop 4 sides", |p| p.crop = crop(10_000, 20_000, 30_000, 5_000)),
        ("crop 99% of the width", |p| p.crop = crop(99_000, 0, 0, 0)),
        // T20: crops that leave nothing (or less than nothing) to show: no panic, no division by zero, no picture made.
        ("crop 100% of the width", |p| p.crop = crop(60_000, 0, 40_000, 0)),
        ("crop over 100% of the width", |p| p.crop = crop(70_000, 0, 60_000, 0)),
        ("crop over 100% of both", |p| p.crop = crop(80_000, 90_000, 80_000, 90_000)),
        ("crop of 100% and a negative on the other side", |p| p.crop = crop(100_000, -50_000, 0, -50_000)),
        ("negative crop left", |p| p.crop = crop(-25_000, 0, 0, 0)),
        ("negative crop 4 sides", |p| p.crop = crop(-25_000, -25_000, -25_000, -25_000)),
        ("mixed crop", |p| p.crop = crop(-20_000, 10_000, 15_000, -5_000)),
        ("grayscale", |p| p.effects.grayscale = true),
        ("black and white", |p| p.effects.bilevel = Some(50_000)),
        ("saturation", |p| p.effects.saturation = Some(150_000)),
        ("opacity", |p| p.effects.opacity = Some(50_000)),
        ("luminance", |p| p.luminance = Some((20_000, 30_000))),
        ("duotone", |p| p.duotone = Some((Rgb(0x0000ff), Rgb(0xffff00)))),
        ("transparent colour", |p| p.clear = Some(Rgb(0xdc2828))),
        ("replaced colour", |p| p.effects.replace = Some(Rgb(0x00aa00))),
        ("changed colour", |p| p.effects.change = Some((Rgb(0xdc2828), Rgb(0x00aa00)))),
        ("grayscale and saturation", |p| {
            p.effects.grayscale = true;
            p.effects.saturation = Some(150_000);
        }),
        ("grayscale and luminance", |p| {
            p.effects.grayscale = true;
            p.luminance = Some((10_000, 10_000));
        }),
        ("duotone and transparent colour", |p| {
            p.duotone = Some((Rgb(0x0000ff), Rgb(0xffff00)));
            p.clear = Some(Rgb(0xdc2828));
        }),
        ("ellipse", |p| p.geometry = Some(Geometry::Ellipse)),
        ("rounded corners", |p| p.corner = 20_000),
        ("rounded rectangle", |p| p.geometry = Some(Geometry::RoundRect { radius: 20_000 })),
        ("ellipse and grayscale", |p| {
            p.geometry = Some(Geometry::Ellipse);
            p.effects.grayscale = true;
        }),
        ("ellipse and negative crop", |p| {
            p.geometry = Some(Geometry::Ellipse);
            p.crop = crop(-25_000, -25_000, -25_000, -25_000);
        }),
        ("soft edge", |p| p.soft_edge = Some(95_250)),
        ("artistic effect", |p| p.artistic_effect = Some(ArtisticEffect::Blur { radius: 10 })),
    ]
}

/// The rows that make a picture for the change, with the reason (the numbers of the allowed table, 4 of the design). To be made shorter as the GPU takes each path.
const ALLOWED: &[(&str, &str)] = &[
    ("artistic effect", "K3: a convolution or noise, not one colour matrix"),
    // What the GPU does not take yet (K0119): each is to go.
];

fn made(s: &mut Scenario) -> usize {
    s.wait(300);
    s.with(|e, _| e.resources.derived_count())
}

fn set(s: &mut Scenario, id: ShapeId, edit: Edit, rotation: i32) {
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        let Some(shape) = e.slide().shape(id) else { return };
        let ShapeKind::Picture(picture) = &shape.kind else { return };
        let mut picture = picture.clone();
        edit(&mut picture);
        let (flip_h, flip_v) = (shape.flip_h, shape.flip_v);
        e.run(
            vec![
                ibis_doc_model::Command::SetShapeKind { slide, shape: id, kind: Box::new(ShapeKind::Picture(picture)) },
                ibis_doc_model::Command::SetTransform { slide, shape: id, rotation: rotation * 60_000, flip_h, flip_v },
            ],
            cx,
        );
    });
}

fn the_table() {
    let mut unexpected: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    let mut report = String::from("change\tturned\tmade\n");
    for (name, edit) in cases() {
        for rotation in [0, 45] {
            let (mut s, id) = super::fix_20261106::with_picture();
            s.size(1200., 900.);
            set(&mut s, id, edit, rotation);
            let count = made(&mut s);
            report.push_str(&format!("{name}\t{rotation}\t{count}\n"));
            let allowed = ALLOWED.iter().any(|(n, _)| *n == name);
            if count > 0 && !allowed {
                unexpected.push(format!("{name} (turned {rotation}): {count}"));
            }
            if count == 0 && allowed && rotation == 45 {
                stale.push(name.to_string());
            }
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t03-pptx.tsv"), &report);
    assert!(unexpected.is_empty(), "pictures made for a change that is not in the allowed table:\n{}\n(table: target/k0119/t03-pptx.tsv)", unexpected.join("\n"));
    stale.sort();
    stale.dedup();
    assert!(stale.is_empty(), "rows of the allowed table that make no picture now (take them out): {stale:?}");
}

/// K0119 T24 (a picture fill of a shape, Q2 of the design): a shape filled with the picture (`Fill::Image`), cut to its outline, mirrored and turned with it, is drawn by the GPU from the
/// picture's own texture: no picture is made for the outline (`derived_count` 0), and the mirrored picture is where the mirror puts it (the red left half goes to the right).
fn picture_fills() {
    use ibis_doc_model::{AutoShape, Command, EmuPoint, Fill};
    let cases: [(&str, Geometry, i32, bool); 5] = [
        ("rectangle", Geometry::Rect, 0, false),
        ("ellipse", Geometry::Ellipse, 0, false),
        ("rounded rectangle, mirrored", Geometry::RoundRect { radius: 20_000 }, 0, true),
        ("ellipse, turned 30", Geometry::Ellipse, 30, false),
        ("ellipse, mirrored and turned 30", Geometry::Ellipse, 30, true),
    ];
    let mut report = String::from("fill\tmade\n");
    let mut bad = Vec::new();
    for (name, geometry, rotation, mirrored) in cases {
        let (mut s, id) = super::fix_20261106::with_picture();
        s.size(1200., 900.);
        let media = s.with(|e, _| match &e.slide().shape(id).unwrap().kind {
            ShapeKind::Picture(p) => p.media,
            _ => panic!("a picture"),
        });
        let geometry_for = geometry.clone();
        s.update(move |e, _, cx| {
            let slide = e.current_slide;
            let frame = e.slide().shape(id).unwrap().frame;
            let _ = frame;
            e.run(
                vec![
                    Command::SetShapeKind { slide, shape: id, kind: Box::new(ShapeKind::Auto(AutoShape::new(geometry_for, Fill::Image(media), None))) },
                    Command::SetTransform { slide, shape: id, rotation: rotation * 60_000, flip_h: mirrored, flip_v: false },
                ],
                cx,
            );
        });
        s.wait(300);
        let made = s.with(|e, _| e.resources.derived_count());
        report.push_str(&format!("{name}\t{made}\n"));
        if made != 0 {
            bad.push(format!("{name}: {made}"));
        }
        if name == "rounded rectangle, mirrored" {
            // The picture is red on the left, blue and cyan on the right: mirrored, the red is on the right.
            let path = s.screenshot("picture-fill-mirrored");
            let frame = s.with(|e, _| e.slide().shape(id).unwrap().frame);
            let picture = image::open(&path).unwrap().to_rgba8();
            let scale = picture.width() as f32 / 1200.0;
            let (x, y) = s.at(EmuPoint::new(frame.x + frame.width * 3 / 4, frame.y + frame.height / 2));
            let px = picture.get_pixel((x * scale) as u32, (y * scale) as u32);
            assert!(px[0] > 180 && px[1] < 90 && px[2] < 90, "the red half is on the right when mirrored: {px:?}");
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t24-pptx.tsv"), &report);
    assert!(bad.is_empty(), "pictures made for a picture fill: {bad:?}");
}

/// K0119 T7 and T9 (the presentation screen): a picture turned 36 times (every 10 degrees) makes no picture of it for an angle (`derived_count` stays 0, so the graphics memory does not grow by
/// one picture an angle), for a PNG and for an SVG that is the picture itself (4000 x 3000: its rasterizing is not done again at every angle). The SVG is dropped as a file.
fn turning_36_times() {
    let mut bad = Vec::new();
    let mut report = String::from("source	derived	svg rasters
");
    for source in ["png", "svg"] {
        let (mut s, id) = if source == "png" {
            super::fix_20261106::with_picture()
        } else {
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            s.page(3);
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-drop");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("k0119-t07.svg");
            std::fs::write(&path, r##"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="3000" viewBox="0 0 4000 3000"><rect width="2000" height="3000" fill="#dc2828"/><rect x="2000" width="2000" height="3000" fill="#2828dc"/><circle cx="2000" cy="1500" r="800" fill="#ffd000"/></svg>"##).unwrap();
            let target = s.at(EmuPoint::new(6_000_000, 3_000_000));
            s.drop_files(target, vec![path]);
            let id = s.with(|e, _| e.selected_shapes().first().map(|sh| (matches!(sh.kind, ShapeKind::Picture(_)), sh.id))).expect("selected");
            assert!(id.0, "the picture is selected");
            (s, id.1)
        };
        s.size(1200., 900.);
        s.wait(500);
        ibis_office_render::preload::clear_decode_log();
        for step in 0..36 {
            let rotation = step * 10;
            s.update(move |e, _, cx| {
                let slide = e.current_slide;
                let Some(shape) = e.slide().shape(id) else { return };
                let (flip_h, flip_v) = (shape.flip_h, shape.flip_v);
                e.run(vec![ibis_doc_model::Command::SetTransform { slide, shape: id, rotation: rotation * 60_000, flip_h, flip_v }], cx);
            });
            s.wait(120);
        }
        let derived = s.with(|e, _| e.resources.derived_count());
        let rasters = ibis_office_render::preload::decode_log().len();
        report.push_str(&format!("{source}	{derived}	{rasters}
"));
        if derived != 0 {
            bad.push(format!("{source}: {derived} pictures made for the angles"));
        }
        if rasters > 2 {
            bad.push(format!("{source}: {rasters} decodes or rasterizings over the 36 angles (the picture is made once, at the size it is shown)"));
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t07-pptx.tsv"), &report);
    assert!(bad.is_empty(), "turning 36 times:
{}
{report}", bad.join("
"));
}

/// K0119 T77 (the presentation screen): a 4000 x 3000 picture (a PNG, and an SVG dropped as a file) is given 100 changes of its angle, crop and colours one after the other (each drawn): no picture is
/// made for any of them (`derived_count` 0), the picture is decoded or rasterized at most twice (at the size it is shown), the graphics memory the pictures take (`gpu_memory::bytes_of(Kind::Picture)`)
/// stays within one picture of the original's size (48,000,000 bytes) and the total does not grow between the 10th change and the 100th. The process's own memory is measured by the
/// bench (`office_image_bench`), not here.
fn a_hundred_changes() {
    use gpui_kit::gpu_memory::{Kind, bytes_of, total};
    let mut bad = Vec::new();
    let mut report = String::from("source	derived	decodes	picture bytes	total at 10	total at 100
");
    for source in ["png", "svg"] {
        let (mut s, id) = if source == "png" {
            // A 4000 x 3000 PNG dropped as a file (the scenario's own picture is a small one).
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            s.page(3);
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-drop");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("k0119-t77.png");
            image::RgbaImage::from_fn(4000, 3000, |x, y| image::Rgba([(x / 16) as u8, (y / 12) as u8, ((x + y) / 28) as u8, 255])).save(&path).unwrap();
            let target = s.at(EmuPoint::new(6_000_000, 3_000_000));
            s.drop_files(target, vec![path]);
            let id = s.with(|e, _| e.selected_shapes().first().map(|sh| (matches!(sh.kind, ShapeKind::Picture(_)), sh.id))).expect("selected");
            assert!(id.0, "the picture is selected");
            (s, id.1)
        } else {
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            s.page(3);
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-drop");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("k0119-t77.svg");
            std::fs::write(&path, r##"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="3000" viewBox="0 0 4000 3000"><rect width="2000" height="3000" fill="#dc2828"/><rect x="2000" width="2000" height="3000" fill="#2828dc"/></svg>"##).unwrap();
            let target = s.at(EmuPoint::new(6_000_000, 3_000_000));
            s.drop_files(target, vec![path]);
            let id = s.with(|e, _| e.selected_shapes().first().map(|sh| (matches!(sh.kind, ShapeKind::Picture(_)), sh.id))).expect("selected");
            assert!(id.0, "the picture is selected");
            (s, id.1)
        };
        s.size(1200., 900.);
        s.wait(500);
        ibis_office_render::preload::clear_decode_log();
        let (mut at_10, mut at_100) = (0, 0);
        for step in 0..100i32 {
            // The angle every step, the crop (about a fifth, negative on some steps), and the colours (none, a duotone, a luminance, a cleared colour) in turn.
            let edit: Edit = match step % 4 {
                0 => |p| { p.duotone = None; p.luminance = None; p.clear = None; },
                1 => |p| p.duotone = Some((Rgb(0x203060), Rgb(0xf0e0c0))),
                2 => |p| { p.duotone = None; p.luminance = Some((20, -10)); },
                _ => |p| { p.luminance = None; p.clear = Some(Rgb(0xffffff)); },
            };
            let side = (step % 5) * 4_000 - if step % 7 == 0 { 10_000 } else { 0 };
            s.update(move |e, _, cx| {
                let slide = e.current_slide;
                let Some(shape) = e.slide().shape(id) else { return };
                let ShapeKind::Picture(picture) = &shape.kind else { return };
                let mut picture = picture.clone();
                edit(&mut picture);
                picture.crop = crop(side, side / 2, 0, -side / 4);
                let (flip_h, flip_v) = (shape.flip_h, shape.flip_v);
                e.run(
                    vec![
                        ibis_doc_model::Command::SetShapeKind { slide, shape: id, kind: Box::new(ShapeKind::Picture(picture)) },
                        ibis_doc_model::Command::SetTransform { slide, shape: id, rotation: (step * 37 % 360) * 60_000, flip_h, flip_v },
                    ],
                    cx,
                );
            });
            s.wait(60);
            if step == 9 { at_10 = total(); }
            if step == 99 { at_100 = total(); }
        }
        let derived = s.with(|e, _| e.resources.derived_count());
        let decodes = ibis_office_render::preload::decode_log().len();
        let picture_bytes = bytes_of(Kind::Picture);
        report.push_str(&format!("{source}	{derived}	{decodes}	{picture_bytes}	{at_10}	{at_100}
"));
        if derived != 0 {
            bad.push(format!("{source}: {derived} pictures made for the changes"));
        }
        if decodes > 2 {
            bad.push(format!("{source}: {decodes} decodes or rasterizings over the 100 changes"));
        }
        // The slide's other pictures are small (64,000 bytes on this page): one picture's bytes and a megabyte.
        if picture_bytes > 48_000_000 + 1_000_000 {
            bad.push(format!("{source}: the pictures take {picture_bytes} bytes of graphics memory, over one picture's 48,000,000 and a megabyte"));
        }
        if at_100 > at_10 {
            bad.push(format!("{source}: the graphics memory grew from {at_10} to {at_100} between the 10th change and the 100th"));
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t77-pptx.tsv"), &report);
    assert!(bad.is_empty(), "a hundred changes:
{}
{report}", bad.join("
"));
}
