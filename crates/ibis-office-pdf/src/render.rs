// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GPUI drawing pass for [`ibis_pdf::PageScene`].

use std::sync::Arc;

use gpui_kit::{
    App, Bounds, ContentMask, Font, FontStyle, FontWeight, Hsla, PathBuilder, Pixels, Point,
    Radians, RenderImage, Rgba, ScaledPixels, SharedString, TextAlign, TextRun,
    TransformationMatrix, Window, fill, point, px, size,
};
use ibis_pdf::scene::{DisplayCmd, PageScene, PathCmd, PdfRect};

fn rgba_to_hsla([r, g, b, a]: [u8; 4]) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: f32::from(a) / 255.0,
    }
    .into()
}

fn map_pt(origin: Point<Pixels>, scale: f32, x: f32, y: f32) -> Point<Pixels> {
    point(origin.x + px(x * scale), origin.y + px(y * scale))
}

fn map_rect(origin: Point<Pixels>, scale: f32, r: PdfRect) -> Bounds<Pixels> {
    let x0 = r.x0.min(r.x1);
    let y0 = r.y0.min(r.y1);
    Bounds::new(
        map_pt(origin, scale, x0, y0),
        size(px(r.width() * scale), px(r.height() * scale)),
    )
}

fn build_gpui_path(
    commands: &[PathCmd],
    origin: Point<Pixels>,
    scale: f32,
    stroke_width: Option<f32>,
) -> Option<gpui_kit::Path<Pixels>> {
    let mut builder = match stroke_width {
        Some(w) => PathBuilder::stroke(px((w * scale).max(0.5))),
        None => PathBuilder::fill(),
    };
    let mut has_point = false;
    for &cmd in commands {
        match cmd {
            PathCmd::MoveTo(x, y) => {
                builder.move_to(map_pt(origin, scale, x, y));
                has_point = true;
            }
            PathCmd::LineTo(x, y) => {
                builder.line_to(map_pt(origin, scale, x, y));
                has_point = true;
            }
            PathCmd::QuadTo(cx, cy, x, y) => {
                builder.curve_to(map_pt(origin, scale, x, y), map_pt(origin, scale, cx, cy));
                has_point = true;
            }
            PathCmd::CubicTo(cx1, cy1, cx2, cy2, x, y) => {
                builder.cubic_bezier_to(
                    map_pt(origin, scale, x, y),
                    map_pt(origin, scale, cx1, cy1),
                    map_pt(origin, scale, cx2, cy2),
                );
                has_point = true;
            }
            PathCmd::Close => builder.close(),
        }
    }
    if !has_point {
        return None;
    }
    builder.build().ok()
}

/// The picture of an image, `reduction` times smaller in each direction (1: as it is): made by the part that makes the pictures of the body (`ibis_office_base::body_picture`).
fn rgba_to_render_image(width: u32, height: u32, rgba: &[u8], reduction: u32) -> Option<Arc<RenderImage>> {
    ibis_office_base::body_picture::picture_from_rgba(width, height, rgba, reduction)
}

/// Resolve one `DisplayCmd::DrawPicture` into `cache` at its shown device size (or its native size when `shown_size_decode` is off or `cache` is releasing pixels for export).
#[allow(clippy::too_many_arguments)]
pub fn cache_draw_picture(
    cache: &mut crate::cache::FixedLayoutCache,
    page_index: usize,
    cmd_idx: usize,
    bounds: PdfRect,
    natural_file: (u32, u32),
    matrix: [f32; 6],
    bytes: &[u8],
    shown_px: (u32, u32),
    scale: f32,
    device: f32,
) -> crate::cache::ImageSlot {
    use ibis_pixels::PictureTurn;
    let turn = ibis_pixels::picture_turn(matrix);
    let turned = matches!(turn, PictureTurn::Quarter { rotation: 90 | 270, .. });
    let natural = if turned { (natural_file.1, natural_file.0) } else { natural_file };
    let shown = ibis_office_base::picture_cache::shown_size_decode().then_some(shown_px);
    cache.picture(page_index, cmd_idx, natural, shown, |target, reduction| {
        let read = match turn {
            PictureTurn::Quarter { rotation, flip_h, flip_v } => {
                let read = ibis_pixels::read_at(bytes, target.map(|t| if turned { (t.1, t.0) } else { t })).ok()?;
                ibis_pixels::orient(read, flip_h, flip_v, rotation)
            }
            // A mirror is the file's own frame mirrored left to right first; the GPU turns the rest.
            PictureTurn::Frame { mirrored, .. } => ibis_pixels::orient(ibis_pixels::read_at(bytes, target).ok()?, mirrored, false, 0),
            PictureTurn::Skew => {
                // At the size shown (device pixels to a unit of the page), or its own when the picture is not read at the size shown.
                let density = target.map(|_| f64::from(device) * f64::from(scale));
                ibis_pixels::read_placed(bytes, natural_file, matrix, [bounds.x0, bounds.y0, bounds.x1, bounds.y1], density).ok()?
            }
        };
        ibis_office_base::body_picture::picture_from_rgba(read.width(), read.height(), read.as_raw(), reduction)
    })
}

/// Takes the pictures the cache dropped out of the windows' sprite atlases (`shape_view::release_dropped_pictures`).
pub fn release_dropped(cache: &mut crate::cache::FixedLayoutCache, window: &mut Window, cx: &mut App) {
    for image in cache.take_dropped() {
        cx.drop_image(image, Some(&mut *window));
    }
}

/// Whether an image drawn in `dest` can show inside `visible` (the clip of the page and of the window): it does if the two have any area in common. An image that
/// does not is not "used" (it is neither made nor kept alive for the frame). #323 E05.
pub fn image_is_used(dest: Bounds<Pixels>, visible: Bounds<Pixels>) -> bool {
    let overlap = dest.intersect(&visible);
    overlap.size.width > px(0.0) && overlap.size.height > px(0.0)
}

#[cfg(test)]
mod used_tests {
    use super::*;

    /// The matrix `DisplayCmd::picture` makes for a turn by a quarter and a mirror is read back by `picture_turn` as one that places the picture the same (the 16 ways).
    #[test]
    fn a_picture_made_by_a_quarter_turn_is_read_back_as_the_same_placing() {
        let bounds = ibis_pdf::PdfRect { x0: 10.0, y0: 20.0, x1: 110.0, y1: 70.0 };
        let make = |rotation, flip_h, flip_v| match DisplayCmd::picture(bounds, 4, 2, rotation, flip_h, flip_v, Arc::from([] as [u8; 0])) {
            DisplayCmd::DrawPicture { matrix, .. } => matrix,
            _ => unreachable!(),
        };
        for rotation in [0u16, 90, 180, 270] {
            for flip_h in [false, true] {
                for flip_v in [false, true] {
                    let matrix = make(rotation, flip_h, flip_v);
                    let ibis_pixels::PictureTurn::Quarter { rotation: r, flip_h: h, flip_v: v } = ibis_pixels::picture_turn(matrix) else { panic!("a quarter turn: {matrix:?}") };
                    assert_eq!(make(r, h, v), matrix, "{rotation} {flip_h} {flip_v} is read back as {r} {h} {v}");
                }
            }
        }
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) }
    }

    /// #323 E05: only an image that can show is "used": inside the clip, partly inside; not one outside it, one with no area, or one in a clip with no area.
    #[test]
    fn only_an_image_that_can_show_is_used() {
        let view = rect(0.0, 0.0, 100.0, 100.0);
        assert!(image_is_used(rect(10.0, 10.0, 20.0, 20.0), view));
        assert!(image_is_used(rect(90.0, 90.0, 50.0, 50.0), view), "partly inside");
        assert!(!image_is_used(rect(200.0, 10.0, 20.0, 20.0), view), "scrolled out of the view");
        assert!(!image_is_used(rect(0.0, 100.0, 20.0, 20.0), view), "touching the edge only");
        assert!(!image_is_used(rect(10.0, 10.0, 0.0, 20.0), view), "no width");
        assert!(!image_is_used(rect(10.0, 10.0, 20.0, 20.0), rect(50.0, 50.0, 0.0, 0.0)), "a clip with no area");
    }
}

/// Paint a [`PageScene`] onto the GPUI `window` within `page_bounds`.
pub fn paint_page_scene(
    page_index: usize,
    scene: &PageScene,
    page_bounds: Bounds<Pixels>,
    scale: f32,
    cache: &mut crate::cache::FixedLayoutCache,
    window: &mut Window,
    cx: &mut App,
) {
    // White page paper background.
    window.paint_quad(fill(page_bounds, gpui_kit::white()));

    let origin = page_bounds.origin;
    let mut mask = None;
    let mut font_names = None;
    for (cmd_idx, cmd) in scene.display_list.iter().enumerate() {
        if let DisplayCmd::SetClipRect(rect) = cmd {
            mask = rect.map(|rect| ContentMask {
                bounds: map_rect(origin, scale, rect).intersect(&page_bounds),
            });
            continue;
        }
        window.with_content_mask(mask, |window| match cmd {
            DisplayCmd::DrawRect { rect, fill_rgba } => {
                if let Some(rgba) = fill_rgba {
                    window.paint_quad(fill(map_rect(origin, scale, *rect), rgba_to_hsla(*rgba)));
                }
            }
            DisplayCmd::DrawPath {
                commands,
                fill_rgba,
                stroke_rgba,
                stroke_width,
                ..
            } => {
                if let Some(rgba) = fill_rgba
                    && let Some(path) = build_gpui_path(commands, origin, scale, None)
                {
                    window.paint_path(path, rgba_to_hsla(*rgba));
                }
                if let Some(rgba) = stroke_rgba
                    && let Some(path) =
                        build_gpui_path(commands, origin, scale, Some(*stroke_width))
                {
                    window.paint_path(path, rgba_to_hsla(*rgba));
                }
            }
            DisplayCmd::DrawImage {
                bounds,
                width,
                height,
                rgba,
            } => {
                let dest = map_rect(origin, scale, *bounds);
                // An image is "used" in a frame only if its drawing is run and it can show: one outside the clip of the page and of the window (a page scrolled
                // out of the view, a clip that leaves it out; the mask of the window already holds the page's clip) is not asked for, so it is not made, and what holds the room it needs may go (#323 E05).
                let visible = window.content_mask().bounds;
                if !image_is_used(dest, visible) {
                    return;
                }
                // The picture is the image's own size (made smaller only past the biggest texture), never made for the size it is shown at.
                let slot = cache.image(page_index, cmd_idx, *width, *height, |reduction| rgba_to_render_image(*width, *height, rgba, reduction));
                // What the cache dropped to make room goes out of the window's sprite atlas too (or its texture stays on the graphics card).
                release_dropped(cache, window, cx);
                match slot {
                    crate::cache::ImageSlot::Ready(img) => {
                        let _ = ibis_office_base::body_picture::paint(window, dest, dest, gpui_kit::Corners::default(), img, 0, false);
                    }
                    // Not made, for the cache is full of what this frame shows: a grey box where the image is, "out of memory" in grey at its middle when the box is
                    // big enough for it (it is tried again in the next frame, when what is shown, by the zoom or the scroll, may need less).
                    crate::cache::ImageSlot::Gray => {
                        let _ = ibis_office_base::body_picture::paint(window, dest, dest, gpui_kit::Corners::default(), ibis_office_base::picture_cache::grey_picture(), 0, false);
                    }
                    crate::cache::ImageSlot::Broken => {}
                }
            }
            DisplayCmd::DrawPicture { bounds, width, height, matrix, bytes } => {
                use ibis_pixels::PictureTurn;
                let dest = map_rect(origin, scale, *bounds);
                let visible = window.content_mask().bounds;
                if !image_is_used(dest, visible) {
                    return;
                }
                let device = window.scale_factor();
                let turn = ibis_pixels::picture_turn(*matrix);
                // The frame the picture is read for, in the page's unit: a quarter turn fills its box, a turn by an angle is the frame about its middle (the GPU turns it, so `frame` is the
                // frame before the turn), a skew is read at the size of its two sides and put on the page's pixels (`read_placed`).
                let (frame, angle, mirrored) = match turn {
                    PictureTurn::Frame { centre, size, angle, mirrored } => {
                        let (w, h) = (px(size.0 * scale), px(size.1 * scale));
                        (Bounds { origin: point(origin.x + px(centre.0 * scale) - w / 2.0, origin.y + px(centre.1 * scale) - h / 2.0), size: gpui_kit::size(w, h) }, angle, mirrored)
                    }
                    _ => (dest, 0.0, false),
                };
                // Read at the size shown (the device pixels of the frame, seen from the way the picture is turned): a scan seen small is a small picture, never its own size.
                let (shown_w, shown_h) = ((f32::from(frame.size.width) * device).ceil().max(1.0) as u32, (f32::from(frame.size.height) * device).ceil().max(1.0) as u32);
                let slot = cache_draw_picture(cache, page_index, cmd_idx, *bounds, (*width, *height), *matrix, bytes, (shown_w, shown_h), scale, device);
                release_dropped(cache, window, cx);
                match slot {
                    crate::cache::ImageSlot::Ready(img) if angle != 0.0 || mirrored => {
                        let _ = ibis_office_base::body_picture::paint_soft(window, frame, frame, gpui_kit::Corners::default(), false, None, None, img, 0, false, angle, false, false, Default::default());
                    }
                    crate::cache::ImageSlot::Ready(img) => {
                        let _ = ibis_office_base::body_picture::paint(window, dest, dest, gpui_kit::Corners::default(), img, 0, false);
                    }
                    crate::cache::ImageSlot::Gray => {
                        let _ = ibis_office_base::body_picture::paint(window, dest, dest, gpui_kit::Corners::default(), ibis_office_base::picture_cache::grey_picture(), 0, false);
                    }
                    crate::cache::ImageSlot::Broken => {}
                }
            }
            DisplayCmd::DrawGlyphRun {
                text,
                origin: (gx, gy),
                font_size,
                rgba,
            } => {
                if !text.is_empty() {
                    let size_px = (*font_size * scale).max(1.0);
                    let run = TextRun {
                        len: text.len(),
                        font: Font {
                            family: SharedString::from(".SystemUIFont"),
                            ..Default::default()
                        },
                        color: rgba_to_hsla(*rgba),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped = window.text_system().shape_line(
                        SharedString::from(text.clone()),
                        px(size_px),
                        &[run],
                        None,
                    );
                    let pos = point(
                        origin.x + px(*gx * scale),
                        origin.y + px(*gy * scale) - shaped.ascent,
                    );
                    let _ = shaped.paint(
                        pos,
                        shaped.ascent + shaped.descent,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
            DisplayCmd::DrawStyledGlyphRun {
                text,
                origin: (x, y),
                font_size,
                family,
                weight,
                italic,
                angle,
                horizontal_scale,
                anchor,
                continues_text: _,
                max_width,
                rgba,
            } => {
                if text.is_empty() || *font_size <= 0.0 {
                    return;
                }
                let names = font_names.get_or_insert_with(|| window.text_system().all_font_names());
                let family = names
                    .iter()
                    .find(|name| name.eq_ignore_ascii_case(family))
                    .map(String::as_str)
                    .unwrap_or(".SystemUIFont");
                let color = rgba_to_hsla(*rgba);
                let font_size = px(*font_size * scale);
                let run = TextRun {
                    len: text.len(),
                    font: Font {
                        family: SharedString::from(family.to_owned()),
                        weight: FontWeight(f32::from(*weight).clamp(100.0, 900.0)),
                        style: if *italic {
                            FontStyle::Italic
                        } else {
                            FontStyle::Normal
                        },
                        ..Default::default()
                    },
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window.text_system().shape_line(
                    SharedString::from(text.clone()),
                    font_size,
                    &[run],
                    None,
                );
                let mut sx = *horizontal_scale;
                if let Some(width) = max_width
                    && shaped.width > px(0.0)
                {
                    sx = sx.min(width * scale / f32::from(shaped.width));
                }
                let baseline = map_pt(origin, scale, *x, *y);
                let (sin, cos) = angle.sin_cos();
                let anchor_fraction = match anchor {
                    ibis_pdf::scene::TextAnchor::Start => 0.0,
                    ibis_pdf::scene::TextAnchor::Center => 0.5,
                    ibis_pdf::scene::TextAnchor::End => 1.0,
                };
                let shift = f32::from(shaped.width) * sx * anchor_fraction;
                let device_scale = window.scale_factor();
                for run in &shaped.runs {
                    for glyph in &run.glyphs {
                        let dx = f32::from(glyph.position.x) * sx - shift;
                        let dy = f32::from(glyph.position.y);
                        let at = point(
                            baseline.x + px(dx * cos - dy * sin),
                            baseline.y + px(dx * sin + dy * cos),
                        );
                        if glyph.is_emoji {
                            let _ = window.paint_emoji(at, run.font_id, glyph.id, font_size);
                        } else if *angle == 0.0 && sx == 1.0 {
                            let _ = window.paint_glyph(at, run.font_id, glyph.id, font_size, color);
                        } else {
                            let pivot = point(
                                ScaledPixels(f32::from(at.x) * device_scale),
                                ScaledPixels(f32::from(at.y) * device_scale),
                            );
                            let transform = TransformationMatrix::unit()
                                .translate(pivot)
                                .rotate(Radians(*angle))
                                .scale(size(sx, 1.0))
                                .translate(point(
                                    ScaledPixels(-pivot.x.0),
                                    ScaledPixels(-pivot.y.0),
                                ));
                            let _ = window.paint_glyph_transformed(
                                at,
                                run.font_id,
                                glyph.id,
                                font_size,
                                color,
                                transform,
                            );
                        }
                    }
                }
            }
            DisplayCmd::SetClipRect(_)
            | DisplayCmd::PushClip(_)
            | DisplayCmd::PopClip
            | DisplayCmd::PushTransparencyGroup { .. }
            | DisplayCmd::PopTransparencyGroup => {}
        });
    }
}
