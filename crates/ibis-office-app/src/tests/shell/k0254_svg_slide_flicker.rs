// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0254: PPTX slide switches containing SVG, EMF, WMF, or processed pictures (crop/rotation/effects/shadow-silhouette/picture-fill rasterized via SVG) must participate in the K0217 200 ms hold
//! so that every shape appears together in one frame when ready within 200 ms, without 1-frame-late shapes or grey placeholder boxes. Test design: `tasks/doc/test-design/K0254.md` (S01 to S14, O01 to O03).
use crate::pptx::ext::*;
use crate::shell::scenario::{Scenario, scenario_dir};
use gpui_kit::*;
use ibis_doc_model::{ArtisticEffect, AutoShape, BlipFill, Color, Command, Crop, EmuRect, Fill, Geometry, MediaFormat, Picture, Rgb, Shadow, Shape, ShapeKind, TileAlign, TileFlip};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0254_s01_svg_picture_first_view_no_unfinished_frame", s01_svg_first_view),
        ("shell::k0254_s02_emf_and_wmf_vector_first_view_no_unfinished_frame", s02_emf_and_wmf_first_view),
        ("shell::k0254_s03_processed_pictures_crop_rotate_effects_no_unfinished_frame", s03_processed_pictures_first_view),
        ("shell::k0254_s04_mixed_raster_and_svg_appear_together_in_one_frame", s04_mixed_raster_and_svg),
        ("shell::k0254_s05_playground_earnings_pptx_no_delayed_shape_frames", s05_playground_earnings_pptx),
        ("shell::k0254_s06_navigation_entries_pagedown_and_thumbnail_click", s06_pagedown_and_thumbnail_click),
        ("shell::k0254_s07_slideshow_next_slide_with_svg_and_processed_pictures", s07_slideshow_next_slide),
        ("shell::k0254_s08_notes_page_view_move_with_svg_and_processed_pictures", s08_notes_page_view),
        ("shell::k0254_s09_second_view_cached_svg_immediate_whole_and_stable", s09_second_view_cached_and_stable),
        ("shell::k0254_s10_slow_svg_exceeding_200ms_paces_steps_and_no_blank", s10_slow_svg_over_200ms),
        ("shell::k0254_s11_edge_zero_svg_text_and_vector_shape_slide_fast", s11_edge_zero_svg_fast),
        ("shell::k0254_s12_edge_broken_svg_and_broken_emf_do_not_hang_slide_switch", s12_edge_broken_svg_emf),
        ("shell::k0254_s13_rapid_move_during_svg_hold_ends_on_last_slide", s13_rapid_move_during_hold),
        ("shell::k0254_s14_unchanged_k0217_raster_contract_and_non_image_shapes", s14_unchanged_k0217_and_shapes),
    ]
}

const RED: [u8; 3] = [230, 20, 20];
const BLUE: [u8; 3] = [20, 40, 220];
const GREEN: [u8; 3] = [20, 170, 60];
const YELLOW: [u8; 3] = [230, 200, 20];
const MAGENTA: [u8; 3] = [210, 30, 190];
const CYAN: [u8; 3] = [20, 185, 210];
const ORANGE: [u8; 3] = [235, 115, 20];
const OLD_GOLD: [u8; 3] = [180, 175, 25];

const SIDE_SMALL: u32 = 400;
/// Size for processed raster pictures wrapped as SVG: fast enough to finish well within 200 ms (~16-100 ms), yet still asynchronous so a 1-frame grey placeholder is reliably caught at 0 ms.
const SIDE_PROCESSED: u32 = 320;
/// Size for S10 (> 200 ms progressive steps): eight heavy artistic-blur pictures exceed 200 ms total rasterization time.
const SIDE_SLOW_PROCESSED: u32 = 2400;
const STEP_MS: u64 = 200;
const FRAME_MS: u64 = 16;
const FAR: usize = 12;

fn repo_path(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)
}

struct NoBudget;
impl NoBudget {
    fn new() -> Self {
        ibis_office_render::preload::set_pixel_budget(0);
        NoBudget
    }
}
impl Drop for NoBudget {
    fn drop(&mut self) {
        ibis_office_render::preload::set_pixel_budget(128 << 20);
        ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    }
}

#[derive(Clone)]
enum ItemKind {
    PlainPng([u8; 3], u32),
    SvgSolid([u8; 3], u32),
    /// SVG inside a shape blip fill (or cropped/styled SVG): exercises SVG-wrapped vector rasterization on slide switch.
    SvgInBlipShape([u8; 3], u32),
    EmfFixture(&'static str),
    /// Real EMF with an outer shadow (`outerShdw`), as found throughout `earnings-presentation.pptx`.
    EmfWithShadow(&'static str),
    WmfFixture(&'static str),
    /// PNG with artistic blur effect (radius in SVG px): goes through SVG rasterization.
    ProcessedArtistic([u8; 3], u32, i32),
    /// Rotated PNG with artistic blur effect (`TurnedPicture::Svg`).
    ProcessedRotatedArtistic([u8; 3], u32, i32),
    /// PNG with outer shadow silhouette (`styled_image_blurred` -> SVG rasterization).
    ProcessedShadow([u8; 3], u32),
    /// AutoShape filled with tiled picture (`Fill::TileImage` -> SVG rasterization).
    TileFillShape([u8; 3], u32),
    /// AutoShape with rounded rectangle clipped blip fill (`Fill::Blip` -> SVG rasterization).
    BlipFillShape([u8; 3], u32),
    BrokenSvg,
    BrokenEmf,
    SolidShape([u8; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Old,
    Blank,
    BackgroundOnly,
    Partial,
    Whole,
}

#[derive(Clone, Copy, Debug)]
enum DiffState {
    Old,
    Intermediate(f32),
    Final,
}

fn png(colour: [u8; 3], side: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([colour[0], colour[1], colour[2], 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

fn solid_svg(colour: [u8; 3], side: u32) -> Vec<u8> {
    let [r, g, b] = colour;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 {side} {side}"><rect width="{side}" height="{side}" fill="#{r:02x}{g:02x}{b:02x}"/></svg>"##
    )
    .into_bytes()
}

fn grid_frame(size: ibis_doc_model::EmuSize, k: usize, total: usize, background: bool) -> EmuRect {
    if background && k == 0 {
        return EmuRect::new(0, 0, size.width, size.height);
    }
    let front = total - usize::from(background && total > 0);
    let n = front.max(1) as i64;
    let j = (k - usize::from(background)) as i64;
    let cols = n.min(3);
    let rows = (n + cols - 1) / cols;
    let col = j % cols;
    let row = j / cols;
    let area_w = size.width * 7 / 10;
    let area_h = size.height * 7 / 10;
    let cell_w = area_w / cols;
    let cell_h = area_h / rows;
    let side = (cell_w * 4 / 5).min(cell_h * 4 / 5);
    let x0 = (size.width - area_w) / 2 + col * cell_w + (cell_w - side) / 2;
    let y0 = (size.height - area_h) / 2 + row * cell_h + (cell_h - side) / 2;
    EmuRect::new(x0, y0, side, side)
}

fn build_deck(name: &str, slides: &[Vec<ItemKind>], background: bool) -> std::path::PathBuf {
    let dir = scenario_dir("k0254-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let own: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    let last = *own.last().unwrap();
    s.update(move |e, window, cx| e.select_slide(last, window, cx));
    for _ in 0..slides.len() {
        s.update(|e, window, cx| e.add_slide(window, cx));
    }
    s.update(move |e, _, cx| e.run(own.iter().map(|slide| Command::DeleteSlide { slide: *slide }).collect(), cx));
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    assert_eq!(ids.len(), slides.len(), "deck slide count");

    for (i, items) in slides.iter().enumerate() {
        if items.is_empty() {
            continue;
        }
        let slide_id = ids[i];
        s.update(move |e, window, cx| e.select_slide(slide_id, window, cx));
        let total = items.len();
        for (k, item) in items.iter().enumerate() {
            let item = item.clone();
            s.update(move |e, _, cx| {
                let size = e.presentation().size_of(e.slide());
                let frame = grid_frame(size, k, total, background && i > 0);
                let slide = e.current_slide;
                let idx = e.slide().shapes.len();
                match item {
                    ItemKind::PlainPng(c, side) => {
                        let data = png(c, side);
                        let id = e.insert_picture(&format!("p{i}-{k}.png"), data, cx).expect("plain png");
                        e.run(vec![Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: true }], cx);
                    }
                    ItemKind::SvgSolid(c, side) => {
                        let data = solid_svg(c, side);
                        let id = e.insert_picture(&format!("s{i}-{k}.svg"), data, cx).expect("solid svg");
                        e.run(vec![Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: true }], cx);
                    }
                    ItemKind::SvgInBlipShape(c, side) => {
                        let data = solid_svg(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Svg, data.clone());
                        e.resources.add_picture(media, MediaFormat::Svg, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut blip = BlipFill::new(media);
                        blip.crop = Crop { left: 5_000, top: 5_000, right: 5_000, bottom: 5_000 };
                        let fill = Fill::Blip(Box::new(blip));
                        let shape = Shape::new(id, frame, ShapeKind::Auto(AutoShape::new(Geometry::RoundRect { radius: 12_000 }, fill, None)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::EmfFixture(fixture) => {
                        let full = repo_path(fixture);
                        let data = std::fs::read(&full).unwrap_or_else(|err| panic!("read {}: {err}", full.display()));
                        let media = e.document.ids().add_media(MediaFormat::Emf, data.clone());
                        e.resources.add_picture(media, MediaFormat::Emf, &data);
                        let id = e.document.ids().new_shape_id();
                        let shape = Shape::new(id, frame, ShapeKind::Picture(Picture::new(media)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::EmfWithShadow(fixture) => {
                        let full = repo_path(fixture);
                        let data = std::fs::read(&full).unwrap_or_else(|err| panic!("read {}: {err}", full.display()));
                        let media = e.document.ids().add_media(MediaFormat::Emf, data.clone());
                        e.resources.add_picture(media, MediaFormat::Emf, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut pic = Picture::new(media);
                        pic.shadow = Some(Shadow::simple(Color::opaque(Rgb(0x101010)), 38_100, 63_500, 2_700_000));
                        let shape = Shape::new(id, frame, ShapeKind::Picture(pic));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::WmfFixture(fixture) => {
                        let full = repo_path(fixture);
                        let data = std::fs::read(&full).unwrap_or_else(|err| panic!("read {}: {err}", full.display()));
                        let media = e.document.ids().add_media(MediaFormat::Wmf, data.clone());
                        e.resources.add_picture(media, MediaFormat::Wmf, &data);
                        let id = e.document.ids().new_shape_id();
                        let shape = Shape::new(id, frame, ShapeKind::Picture(Picture::new(media)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::ProcessedArtistic(c, side, radius) => {
                        let data = png(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Png, data.clone());
                        e.resources.add_picture(media, MediaFormat::Png, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut pic = Picture::new(media);
                        pic.artistic_effect = Some(ArtisticEffect::Blur { radius });
                        let shape = Shape::new(id, frame, ShapeKind::Picture(pic));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::ProcessedRotatedArtistic(c, side, radius) => {
                        let data = png(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Png, data.clone());
                        e.resources.add_picture(media, MediaFormat::Png, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut pic = Picture::new(media);
                        pic.artistic_effect = Some(ArtisticEffect::Blur { radius });
                        let mut shape = Shape::new(id, frame, ShapeKind::Picture(pic));
                        shape.rotation = 20 * 60_000;
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::ProcessedShadow(c, side) => {
                        let data = png(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Png, data.clone());
                        e.resources.add_picture(media, MediaFormat::Png, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut pic = Picture::new(media);
                        pic.shadow = Some(Shadow::simple(Color::opaque(Rgb(0x101010)), 38_100, 63_500, 2_700_000));
                        let shape = Shape::new(id, frame, ShapeKind::Picture(pic));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::TileFillShape(c, side) => {
                        let data = png(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Png, data.clone());
                        e.resources.add_picture(media, MediaFormat::Png, &data);
                        let id = e.document.ids().new_shape_id();
                        let fill = Fill::TileImage {
                            media,
                            tx: 0,
                            ty: 0,
                            sx: 100_000,
                            sy: 100_000,
                            flip: TileFlip::None,
                            align: TileAlign::TopLeft,
                        };
                        let shape = Shape::new(id, frame, ShapeKind::Auto(AutoShape::new(Geometry::Rect, fill, None)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::BlipFillShape(c, side) => {
                        let data = png(c, side);
                        let media = e.document.ids().add_media(MediaFormat::Png, data.clone());
                        e.resources.add_picture(media, MediaFormat::Png, &data);
                        let id = e.document.ids().new_shape_id();
                        let mut blip = BlipFill::new(media);
                        blip.crop = Crop { left: 10_000, top: 10_000, right: 10_000, bottom: 10_000 };
                        let fill = Fill::Blip(Box::new(blip));
                        let shape = Shape::new(id, frame, ShapeKind::Auto(AutoShape::new(Geometry::RoundRect { radius: 15_000 }, fill, None)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::BrokenSvg => {
                        let data = b"<not an svg".to_vec();
                        let media = e.document.ids().add_media(MediaFormat::Svg, data.clone());
                        e.resources.add_picture(media, MediaFormat::Svg, &data);
                        let id = e.document.ids().new_shape_id();
                        let shape = Shape::new(id, frame, ShapeKind::Picture(Picture::new(media)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::BrokenEmf => {
                        let data = b"NOT_A_VALID_EMF_HEADER_BYTES".to_vec();
                        let media = e.document.ids().add_media(MediaFormat::Emf, data.clone());
                        e.resources.add_picture(media, MediaFormat::Emf, &data);
                        let id = e.document.ids().new_shape_id();
                        let shape = Shape::new(id, frame, ShapeKind::Picture(Picture::new(media)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                    ItemKind::SolidShape(c) => {
                        let id = e.document.ids().new_shape_id();
                        let fill = Fill::Solid(Color::opaque(Rgb::from_rgb(c[0], c[1], c[2])));
                        let shape = Shape::new(id, frame, ShapeKind::Auto(AutoShape::new(Geometry::Rect, fill, None)));
                        e.run(vec![Command::InsertShape { slide, shapes: vec![(idx, shape)] }], cx);
                    }
                }
            });
        }
    }
    let to = path.clone();
    s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    path
}

fn with_far_gap(first: Vec<ItemKind>, second: Vec<ItemKind>) -> Vec<Vec<ItemKind>> {
    let mut slides = vec![first];
    slides.extend(vec![Vec::new(); FAR]);
    slides.push(second);
    slides
}

fn open(path: &std::path::Path) -> Scenario {
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.settle();
    s
}

/// Opens a deck with the normal preload budget and waits for raw media preloading to finish on slide 1 (matching a real user who reads slide 1 before moving to later slides).
fn open_warm(path: &std::path::Path) -> Scenario {
    let mut s = open(path);
    s.frames_on_request(500);
    s
}

fn slide_crop(image: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    image::imageops::crop_imm(image, w * 3 / 10, h / 10, w * 6 / 10, h * 8 / 10).to_image()
}

fn share(image: &image::RgbaImage, want: [u8; 3]) -> f32 {
    let area = slide_crop(image);
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    area.pixels().filter(|p| near(p)).count() as f32 / (area.width() * area.height()).max(1) as f32
}

fn share_in_rect(image: &image::RgbaImage, x0: u32, y0: u32, cw: u32, ch: u32, want: [u8; 3]) -> f32 {
    let area = image::imageops::crop_imm(image, x0, y0, cw, ch).to_image();
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    area.pixels().filter(|p| near(p)).count() as f32 / (area.width() * area.height()).max(1) as f32
}

fn diff_pixels(a: &image::RgbaImage, b: &image::RgbaImage) -> (usize, f32) {
    let ca = slide_crop(a);
    let cb = slide_crop(b);
    let total = (ca.width() * ca.height()).max(1) as f32;
    let diff = ca
        .pixels()
        .zip(cb.pixels())
        .filter(|(pa, pb)| (0..3).any(|c| (i32::from(pa[c]) - i32::from(pb[c])).abs() > 16))
        .count();
    (diff, diff as f32 / total)
}

fn diff_ratio(a: &image::RgbaImage, b: &image::RgbaImage) -> f32 {
    diff_pixels(a, b).1
}

fn look(image: &image::RgbaImage, old: [u8; 3], new: &[[u8; 3]], background: bool) -> Look {
    let present: Vec<bool> = new.iter().map(|c| share(image, *c) > 0.004).collect();
    let front_present = present.iter().skip(usize::from(background)).filter(|p| **p).count();
    let front_all = new.len() - usize::from(background);
    let background_present = background && present[0];
    if front_present == front_all && (front_all > 0 || background_present) {
        Look::Whole
    } else if front_present > 0 {
        Look::Partial
    } else if background_present {
        Look::BackgroundOnly
    } else if share(image, old) > 0.004 {
        Look::Old
    } else {
        Look::Blank
    }
}

fn frames_after(s: &mut Scenario, act: impl FnOnce(&mut Scenario), ms: u64, old: [u8; 3], new: &[[u8; 3]], background: bool) -> Vec<(u64, Look)> {
    s.record_frames_of(ms, act).into_iter().map(|(t, img)| (t, look(&img, old, new, background))).collect()
}

fn describe(frames: &[(u64, Look)]) -> String {
    frames.iter().map(|(t, l)| format!("{t}ms:{l:?}")).collect::<Vec<_>>().join(" ")
}

fn assert_no_unfinished_frame(frames: &[(u64, Look)], what: &str) {
    assert!(frames.iter().any(|(_, l)| *l == Look::Whole), "{what}: the whole slide is shown at last: {}", describe(frames));
    let bad: Vec<_> = frames.iter().filter(|(_, l)| matches!(l, Look::Blank | Look::BackgroundOnly | Look::Partial)).collect();
    assert!(bad.is_empty(), "{what}: unfinished/delayed frames were drawn ({} of {}): {}", bad.len(), frames.len(), describe(frames));
    let first_whole = frames.iter().position(|(_, l)| *l == Look::Whole).unwrap();
    assert!(frames[first_whole..].iter().all(|(_, l)| *l == Look::Whole), "{what}: regressed after whole slide: {}", describe(frames));
}

fn describe_diffs(states: &[(u64, DiffState)]) -> String {
    states
        .iter()
        .map(|(t, st)| match st {
            DiffState::Old => format!("{t}ms:Old"),
            DiffState::Final => format!("{t}ms:Final"),
            DiffState::Intermediate(r) => format!("{t}ms:Intermediate(diff={r:.4})"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn assert_direct_transition_to_final(s: &mut Scenario, act: impl FnOnce(&mut Scenario), ms: u64, what: &str) {
    let states = transition_states(s, act, ms, what);
    assert_direct(&states, what);
}

/// `assert_direct_transition_to_final` in a deck opened by `open`. The slide is to come whole when its pictures are made within 200 ms (R1; after that it comes in steps, R5), and how long that takes
/// is the machine's: a move whose only unfinished frames come after the 200 ms is tried again in a deck opened anew, three times at most.
fn assert_direct_transition_within_hold(open: impl Fn() -> Scenario, act: impl Fn(&mut Scenario) + Copy, ms: u64, what: &str) {
    for left in (0..3).rev() {
        let mut s = open();
        let states = transition_states(&mut s, act, ms, what);
        let unfinished: Vec<u64> = states.iter().filter(|(_, st)| matches!(st, DiffState::Intermediate(_))).map(|(t, _)| *t).collect();
        let slow = !unfinished.is_empty() && unfinished.iter().all(|t| *t >= 200);
        if slow && left > 0 {
            continue;
        }
        return assert_direct(&states, what);
    }
}

fn transition_states(s: &mut Scenario, act: impl FnOnce(&mut Scenario), ms: u64, what: &str) -> Vec<(u64, DiffState)> {
    let old_img = image::open(s.screenshot(&format!("{what}-before"))).expect("before shot").to_rgba8();
    let recorded = s.record_frames_of(ms, act);
    s.frames_on_request(500);
    let final_img = image::open(s.screenshot(&format!("{what}-final"))).expect("final shot").to_rgba8();
    let slide_change = diff_ratio(&old_img, &final_img);
    assert!(slide_change > 0.01, "{what}: target slide must differ visually from previous slide (diff={slide_change:.4})");
    let states: Vec<(u64, DiffState)> = recorded
        .iter()
        .map(|(t, img)| {
            let (px_final, d_final) = diff_pixels(img, &final_img);
            let (px_old, _) = diff_pixels(img, &old_img);
            let st = if px_final <= 10 {
                DiffState::Final
            } else if px_old <= 10 {
                DiffState::Old
            } else {
                DiffState::Intermediate(d_final)
            };
            (*t, st)
        })
        .collect();
    eprintln!("{what} diffs: {}", describe_diffs(&states));
    states
}

fn assert_direct(states: &[(u64, DiffState)], what: &str) {
    assert!(states.iter().any(|(_, st)| matches!(st, DiffState::Final)), "{what}: final slide was never reached: {}", describe_diffs(states));
    let bad: Vec<_> = states.iter().filter(|(_, st)| matches!(st, DiffState::Intermediate(_))).collect();
    assert!(bad.is_empty(), "{what}: intermediate/delayed-shape frames were drawn ({} of {}): {}", bad.len(), states.len(), describe_diffs(states));
    let first_final = states.iter().position(|(_, st)| matches!(st, DiffState::Final)).unwrap();
    assert!(states[first_final..].iter().all(|(_, st)| matches!(st, DiffState::Final)), "{what}: regressed after final frame: {}", describe_diffs(states));
}

fn move_to_far(s: &mut Scenario) {
    s.update_without_settling(move |e, window, cx| e.show_slide_number(FAR + 2, window, cx));
}

fn menu_without_drawing(s: &mut Scenario, id: &'static str) {
    let handler = s.with(|e, _| e.menus().find_mut(id).and_then(|i| i.handler.clone())).unwrap_or_else(|| panic!("no menu item {id}"));
    s.update_without_settling(move |e, window, cx| handler(e, window, cx));
}

/// S01 (R1): SVG vector pictures (plain SVG + cropped/clipped SVG in a shape fill) appear together in one frame on first view without grey placeholder or blank frames.
fn s01_svg_first_view() {
    let path = build_deck(
        "s01.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![ItemKind::SvgSolid(RED, SIDE_SMALL), ItemKind::SvgInBlipShape(GREEN, SIDE_PROCESSED)],
        ),
        false,
    );
    // Warm preload (real-world user reading slide 1 before advancing): raw media is already decoded, yet SVG-wrapped shape fill must still be held for 1-frame output.
    let mut s = open_warm(&path);
    let frames = frames_after(&mut s, move_to_far, 1500, BLUE, &[RED, GREEN], false);
    eprintln!("S01 warm: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S01 (SVG warm first view)");
    drop(s);

    // Cold preload (`NoBudget`): raw SVG and SVG-wrapped shape fill both start cold and must finish together in 1 frame.
    let _budget = NoBudget::new();
    let mut s2 = open(&path);
    let frames2 = frames_after(&mut s2, move_to_far, 1500, BLUE, &[RED, GREEN], false);
    eprintln!("S01 cold: {}", describe(&frames2));
    assert_no_unfinished_frame(&frames2, "S01 (SVG cold first view)");
}

/// S02 (R1): Real EMF (including EMF with outer shadow as in `earnings-presentation.pptx`) and WMF vector pictures switch directly from old slide to final slide with zero delayed/grey-box frames.
fn s02_emf_and_wmf_first_view() {
    let path = build_deck(
        "s02.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![
                ItemKind::EmfWithShadow("crates/ibis-emf/tests/fixtures/shapes.emf"),
                ItemKind::WmfFixture("crates/ibis-emf/tests/fixtures/shapes.wmf"),
            ],
        ),
        false,
    );
    assert_direct_transition_within_hold(|| open_warm(&path), move_to_far, 1500, "S02-warm-EMF-WMF");

    let _budget = NoBudget::new();
    assert_direct_transition_within_hold(|| open(&path), move_to_far, 1500, "S02-cold-EMF-WMF");
}

/// S03 (R2): Processed raster pictures (artistic blur, rotated artistic blur, PNG outer shadow silhouette, tiled picture fill, rounded-rect cropped blip fill) appear together in one frame.
fn s03_processed_pictures_first_view() {
    let path = build_deck(
        "s03.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![
                ItemKind::ProcessedArtistic(RED, SIDE_PROCESSED, 2),
                ItemKind::ProcessedRotatedArtistic(GREEN, SIDE_PROCESSED, 2),
                ItemKind::ProcessedShadow(YELLOW, SIDE_PROCESSED),
                ItemKind::TileFillShape(MAGENTA, SIDE_PROCESSED),
                ItemKind::BlipFillShape(CYAN, SIDE_PROCESSED),
            ],
        ),
        false,
    );
    let mut s = open_warm(&path);
    let frames = frames_after(&mut s, move_to_far, 1500, BLUE, &[RED, GREEN, YELLOW, MAGENTA, CYAN], false);
    eprintln!("S03 warm: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S03 (processed pictures warm colour presence)");
    drop(s);

    let mut s2 = open_warm(&path);
    assert_direct_transition_to_final(&mut s2, move_to_far, 1500, "S03-warm-pixel-exact");
}

/// S04 (R3): Mixed slide with plain raster PNG background + plain PNG + SVG + tiled/artistic processed pictures renders all elements together in one frame (never plain PNG first and processed shapes 1 frame later).
fn s04_mixed_raster_and_svg() {
    let path = build_deck(
        "s04.pptx",
        &with_far_gap(
            vec![ItemKind::PlainPng(BLUE, SIDE_SMALL)],
            vec![
                ItemKind::PlainPng(GREEN, SIDE_SMALL),
                ItemKind::PlainPng(YELLOW, SIDE_SMALL),
                ItemKind::SvgSolid(RED, SIDE_SMALL),
                ItemKind::ProcessedArtistic(MAGENTA, SIDE_PROCESSED, 2),
                ItemKind::TileFillShape(CYAN, SIDE_PROCESSED),
            ],
        ),
        true,
    );
    let mut s = open_warm(&path);
    let frames = frames_after(&mut s, move_to_far, 1500, BLUE, &[GREEN, YELLOW, RED, MAGENTA, CYAN], true);
    eprintln!("S04 warm: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S04 (mixed raster + SVG + processed warm)");
    drop(s);

    let _budget = NoBudget::new();
    let mut s2 = open(&path);
    let frames2 = frames_after(&mut s2, move_to_far, 1500, BLUE, &[GREEN, YELLOW, RED, MAGENTA, CYAN], true);
    eprintln!("S04 cold: {}", describe(&frames2));
    assert_no_unfinished_frame(&frames2, "S04 (mixed raster + SVG + processed cold)");
}

/// S05 (R4): Real Playground sample `test/benchmark/earnings-presentation.pptx` switches cleanly without 1-frame-late shapes on slides with EMF/SVG (12, 19) and shape blip fills (17, 18, 24),
/// both warm and cold (`NoBudget`), and on sequential `PageDown` stepping. (Web single-threaded Playground is covered separately by O03.)
fn s05_playground_earnings_pptx() {
    let sample = repo_path("test/benchmark/earnings-presentation.pptx");
    assert!(sample.exists(), "S05: {} must exist", sample.display());
    for target in [12usize, 18, 19, 24] {
        let mut s = open_warm(&sample);
        assert_direct_transition_to_final(&mut s, move |s| s.update_without_settling(move |e, window, cx| e.show_slide_number(target, window, cx)), 1500, &format!("S05-warm-slide-{target}"));
        drop(s);
    }
    {
        let _budget = NoBudget::new();
        let mut s = open(&sample);
        assert_direct_transition_to_final(&mut s, |s| s.update_without_settling(|e, window, cx| e.show_slide_number(19, window, cx)), 1500, "S05-cold-slide-19");
    }
    // Sequential next-page stepping (17 -> 18) with thumbnail pane hidden so slide 18 is cold.
    let mut s = open_warm(&sample);
    s.menu("pptx.thumbnails-pane");
    s.update(|e, window, cx| e.show_slide_number(17, window, cx));
    s.frames_on_request(500);
    assert_direct_transition_to_final(&mut s, |s| s.key_without_drawing("pagedown"), 1500, "S05-step-17-to-18");
}

/// S06 (R6): Navigation via PageDown and via thumbnail click both hold SVG/processed pictures for a clean 1-frame switch.
fn s06_pagedown_and_thumbnail_click() {
    let mut slides = vec![vec![ItemKind::SolidShape(BLUE)]];
    slides.extend(vec![Vec::new(); FAR - 1]);
    slides.push(vec![ItemKind::SolidShape(BLUE)]); // slide FAR+1 (pre-target)
    slides.push(vec![ItemKind::SvgSolid(RED, SIDE_SMALL), ItemKind::TileFillShape(GREEN, SIDE_PROCESSED), ItemKind::ProcessedArtistic(MAGENTA, SIDE_PROCESSED, 2)]); // slide FAR+2 (cold target)
    let path = build_deck("s06.pptx", &slides, false);

    // (a) PageDown with thumbnail pane hidden so target slide FAR+2 has never been rasterized.
    let mut s = open_warm(&path);
    s.menu("pptx.thumbnails-pane");
    s.update(move |e, window, cx| e.show_slide_number(FAR + 1, window, cx));
    s.frames_on_request(400);
    let frames = frames_after(&mut s, |s| s.key_without_drawing("pagedown"), 1500, BLUE, &[RED, GREEN, MAGENTA], false);
    eprintln!("S06a PageDown: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S06a (PageDown)");
    drop(s);

    // (b) Thumbnail click: slide 2 has a deferred plain PNG so its thumbnail has not painted before the click, plus SVG and processed pictures.
    let _budget = NoBudget::new();
    let path2 = build_deck(
        "s06-thumb.pptx",
        &[
            vec![ItemKind::SolidShape(BLUE)],
            vec![ItemKind::PlainPng(YELLOW, SIDE_SMALL), ItemKind::TileFillShape(GREEN, SIDE_PROCESSED), ItemKind::ProcessedArtistic(RED, SIDE_PROCESSED, 2)],
        ],
        false,
    );
    let mut s2 = open(&path2);
    let second = s2.with(|e, _| e.presentation().slides[1].id);
    s2.with(|e, _| e.resources.preload.defer_slide_for_test(&e.presentation().slides[1]));
    let frames2 = frames_after(
        &mut s2,
        |s| {
            for y in (60..700).step_by(12) {
                s.dispatch_without_drawing(Scenario::click_events(point(px(100.), px(y as f32))));
                if s.with(|e, _| e.current_slide) == second {
                    break;
                }
            }
        },
        1500,
        BLUE,
        &[YELLOW, GREEN, RED],
        false,
    );
    eprintln!("S06b thumb click: {}", describe(&frames2));
    assert_no_unfinished_frame(&frames2, "S06b (thumbnail click)");
}

/// S07 (R6): Slideshow next slide (`Right` key) with cold SVG + EMF + processed pictures renders whole in one frame.
fn s07_slideshow_next_slide() {
    let mut slides = vec![vec![ItemKind::SolidShape(BLUE)]];
    slides.extend(vec![Vec::new(); FAR - 1]);
    slides.push(vec![ItemKind::SolidShape(BLUE)]); // slide FAR+1
    slides.push(vec![
        ItemKind::SvgSolid(RED, SIDE_SMALL),
        ItemKind::TileFillShape(GREEN, SIDE_PROCESSED),
        ItemKind::ProcessedArtistic(MAGENTA, SIDE_PROCESSED, 4),
        ItemKind::EmfWithShadow("crates/ibis-emf/tests/fixtures/shapes.emf"),
    ]); // slide FAR+2
    let path = build_deck("s07.pptx", &slides, false);
    let mut s = open_warm(&path);
    s.menu("pptx.thumbnails-pane");
    s.update(move |e, window, cx| e.show_slide_number(FAR + 1, window, cx));
    s.frames_on_request(400);
    s.update_without_settling(|e, window, cx| e.start_slideshow(window, cx));
    s.frames_on_request(400);
    assert_direct_transition_to_final(&mut s, |s| s.key_without_drawing("right"), 1500, "S07-slideshow-next");
}

/// S08 (R6): Notes Page view (`pptx.notes-page-view`) moving to a cold slide with processed/SVG pictures shows no grey box / partial intermediate frame.
fn s08_notes_page_view() {
    let path = build_deck(
        "s08.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![ItemKind::SvgSolid(RED, SIDE_SMALL), ItemKind::TileFillShape(GREEN, SIDE_PROCESSED), ItemKind::ProcessedArtistic(MAGENTA, SIDE_PROCESSED, 2)],
        ),
        false,
    );
    let mut s = open_warm(&path);
    menu_without_drawing(&mut s, "pptx.notes-page-view");
    s.frames_on_request(400);
    let recorded = s.record_frames_of(1500, move_to_far);
    // Notes page places the slide preview in the upper-centre portion of the window.
    let frames: Vec<(u64, Look)> = recorded
        .into_iter()
        .map(|(t, img)| {
            let (w, h) = (img.width(), img.height());
            let has_red = share_in_rect(&img, w / 5, h / 12, w * 3 / 5, h / 2, RED) > 0.002;
            let has_green = share_in_rect(&img, w / 5, h / 12, w * 3 / 5, h / 2, GREEN) > 0.002;
            let has_magenta = share_in_rect(&img, w / 5, h / 12, w * 3 / 5, h / 2, MAGENTA) > 0.002;
            let has_blue = share_in_rect(&img, w / 5, h / 12, w * 3 / 5, h / 2, BLUE) > 0.002;
            let l = if has_red && has_green && has_magenta {
                Look::Whole
            } else if has_red || has_green || has_magenta {
                Look::Partial
            } else if has_blue {
                Look::Old
            } else {
                Look::Blank
            };
            (t, l)
        })
        .collect();
    eprintln!("S08 notes page: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S08 (notes page view)");
}

/// S09 (R7): Returning to a previously viewed SVG + processed picture slide renders Whole on the very first frame, draws zero extra idle frames afterwards, and leaves non-image shapes unchanged.
fn s09_second_view_cached_and_stable() {
    let path = build_deck(
        "s09.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![ItemKind::SolidShape(ORANGE), ItemKind::TileFillShape(GREEN, SIDE_PROCESSED), ItemKind::ProcessedArtistic(RED, SIDE_PROCESSED, 2)],
        ),
        false,
    );
    let mut s = open_warm(&path);
    let colours = [ORANGE, GREEN, RED];
    let first = frames_after(&mut s, move_to_far, 1500, BLUE, &colours, false);
    eprintln!("S09 first: {}", describe(&first));
    assert_no_unfinished_frame(&first, "S09 (first view)");
    s.update_without_settling(|e, window, cx| e.show_slide_number(1, window, cx));
    s.frames_on_request(500);
    let second = frames_after(&mut s, move_to_far, 600, BLUE, &colours, false);
    eprintln!("S09 second: {}", describe(&second));
    assert_eq!(second.first().map(|(_, l)| *l), Some(Look::Whole), "S09: cached second view must draw Whole on the very first frame: {}", describe(&second));
    assert_no_unfinished_frame(&second, "S09 (second view)");
    let later = s.record_frames(600);
    assert!(later.is_empty(), "S09: {} extra frames were drawn after cached slide settled", later.len());
}

/// S10 (R5): Heavy processed/SVG pictures taking > 200 ms to rasterize reveal progress no faster than every 200 ms (minus 1 frame tolerance), never draw a blank white page, and finish on Whole.
fn s10_slow_svg_over_200ms() {
    let colours = [GREEN, RED, BLUE, ORANGE, MAGENTA, CYAN, [140, 60, 20], [120, 20, 240]];
    let items: Vec<ItemKind> = colours.iter().map(|c| ItemKind::ProcessedArtistic(*c, SIDE_SLOW_PROCESSED, 30)).collect();
    let path = build_deck("s10-slow.pptx", &with_far_gap(vec![ItemKind::SolidShape(OLD_GOLD)], items), true);
    let mut s = open_warm(&path);
    let frames = frames_after(&mut s, move_to_far, 6000, OLD_GOLD, &colours, true);
    eprintln!("S10 slow: {}", describe(&frames));
    assert!(frames.last().is_some_and(|(_, l)| *l == Look::Whole), "S10: must finish on Whole: {}", describe(&frames));
    let blank: Vec<_> = frames.iter().filter(|(_, l)| *l == Look::Blank).collect();
    assert!(blank.is_empty(), "S10: blank page drawn ({} frames): {}", blank.len(), describe(&frames));
    let mut last_change: Option<u64> = None;
    let mut previous = Look::Old;
    for (t, l) in &frames {
        if *l != previous {
            if let Some(at) = last_change {
                assert!(
                    *t >= at + STEP_MS - FRAME_MS,
                    "S10: visual state changed at {t} ms, {} ms after previous change (must be >= {STEP_MS} ms): {}",
                    t - at,
                    describe(&frames)
                );
            }
            last_change = Some(*t);
            previous = *l;
        }
    }
}

/// S11 (R8 edge: 0 SVG/EMF/processed pictures): A slide with only vector AutoShapes switches immediately without waiting 200 ms.
fn s11_edge_zero_svg_fast() {
    let _budget = NoBudget::new();
    let path = build_deck("s11.pptx", &with_far_gap(vec![ItemKind::SolidShape(BLUE)], vec![ItemKind::SolidShape(RED), ItemKind::SolidShape(GREEN)]), false);
    let mut s = open(&path);
    let frames = frames_after(&mut s, move_to_far, 600, BLUE, &[RED, GREEN], false);
    assert_no_unfinished_frame(&frames, "S11 (zero SVG slide)");
    let (first_t, _) = frames.iter().find(|(_, l)| *l == Look::Whole).expect("Whole frame");
    assert!(*first_t < 100, "S11: zero-SVG slide must switch immediately without 200 ms hold (switched at {first_t} ms): {}", describe(&frames));
}

/// S12 (R8 edge: broken SVG & broken EMF): A slide containing malformed SVG and malformed EMF alongside a valid shape must NOT stay stuck on the previous slide; it switches to the new slide and renders the valid shape.
fn s12_edge_broken_svg_emf() {
    let _budget = NoBudget::new();
    let path = build_deck(
        "s12.pptx",
        &with_far_gap(
            vec![ItemKind::SolidShape(BLUE)],
            vec![ItemKind::BrokenSvg, ItemKind::BrokenEmf, ItemKind::SolidShape(RED)],
        ),
        false,
    );
    let mut s = open(&path);
    let frames = frames_after(&mut s, move_to_far, 1500, BLUE, &[RED], false);
    assert!(frames.iter().any(|(_, l)| *l == Look::Whole), "S12: broken SVG/EMF must not hang the slide switch (never reached new slide's valid shape): {}", describe(&frames));
    assert!(frames.last().is_some_and(|(_, l)| *l == Look::Whole), "S12: must stay on the new slide: {}", describe(&frames));
}

/// S13 (R8 rapid navigation): Moving to a third slide with SVG/processed pictures while the second slide's SVGs are still pending ends cleanly on the last slide without unfinished frames.
fn s13_rapid_move_during_hold() {
    const FIRST: [u8; 3] = [15, 15, 15];
    let mut slides = with_far_gap(
        vec![ItemKind::SolidShape(FIRST)],
        vec![ItemKind::TileFillShape(GREEN, SIDE_PROCESSED), ItemKind::ProcessedArtistic(RED, SIDE_PROCESSED, 2)],
    );
    slides.extend(vec![Vec::new(); FAR]);
    slides.push(vec![ItemKind::TileFillShape(BLUE, SIDE_PROCESSED), ItemKind::ProcessedArtistic(YELLOW, SIDE_PROCESSED, 2)]);
    let path = build_deck("s13.pptx", &slides, false);
    let mut s = open_warm(&path);
    move_to_far(&mut s);
    let _ = s.record_frames(2 * FRAME_MS);
    // What stands on the screen when the second move begins: the first slide while the second is held back, or the second slide.
    let standing = image::open(s.screenshot("S13-standing")).expect("standing shot").to_rgba8();
    let old = if share(&standing, FIRST) > 0.004 { FIRST } else { GREEN };
    let frames = frames_after(
        &mut s,
        |s| s.update_without_settling(|e, window, cx| e.show_slide_number(2 * FAR + 3, window, cx)),
        1500,
        old,
        &[BLUE, YELLOW],
        false,
    );
    eprintln!("S13 rapid: {}", describe(&frames));
    assert_no_unfinished_frame(&frames, "S13 (rapid move during SVG hold)");
}

/// S14 (R7 unchanged): Plain raster background + front PNG + plain AutoShape slide keeps exact K0217 1-frame contract and leaves non-image shape colour/layout unchanged.
fn s14_unchanged_k0217_and_shapes() {
    let _budget = NoBudget::new();
    let path = build_deck(
        "s14.pptx",
        &with_far_gap(
            vec![ItemKind::PlainPng(BLUE, SIDE_SMALL)],
            vec![ItemKind::PlainPng(GREEN, SIDE_SMALL), ItemKind::PlainPng(RED, SIDE_SMALL), ItemKind::SolidShape(ORANGE)],
        ),
        true,
    );
    let mut s = open(&path);
    let frames = frames_after(&mut s, move_to_far, 1500, BLUE, &[GREEN, RED, ORANGE], true);
    assert_no_unfinished_frame(&frames, "S14 (unchanged K0217 raster + AutoShape)");
}
