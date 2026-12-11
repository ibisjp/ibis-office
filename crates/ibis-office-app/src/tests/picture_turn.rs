// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A picture drawn turned and mirrored by the GPU (`Window::paint_image_transformed`, K0119 stage 1), drawn headless:
//! a picture of a red left half and a green right half, 120 x 60 logical pixels at (100, 100) on a black window (400 x 300).
use std::sync::Arc;

use gpui_kit::{AppContext, Bounds, ColorTransform, Corners, ShapeOutline, IntoElement, ParentElement, RenderImage, Styled};
use gpui_kit::{canvas, div, point, px, rgb, size};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("gpui::picture_turn_not_turned_is_as_before", not_turned_is_as_before),
        ("gpui::picture_turn_mirrored_swaps_the_halves", mirrored_swaps_the_halves),
        ("gpui::picture_turn_a_quarter_turn_puts_the_left_on_top", a_quarter_turn_puts_the_left_on_top),
        ("gpui::picture_turn_a_half_turn_swaps_the_halves", a_half_turn_swaps_the_halves),
        ("gpui::picture_turn_an_eighth_turn_reaches_outside_the_unturned_rectangle", an_eighth_turn_reaches_outside_the_unturned_rectangle),
        ("gpui::picture_turn_is_cut_by_the_content_mask", is_cut_by_the_content_mask),
        ("gpui::picture_turn_a_crop_shows_the_part_of_the_picture", a_crop_shows_the_part_of_the_picture),
        ("gpui::picture_turn_a_crop_is_mirrored_as_it_shows", a_crop_is_mirrored_as_it_shows),
        ("gpui::picture_turn_a_crop_is_turned_about_its_middle", a_crop_is_turned_about_its_middle),
        ("gpui::picture_color_gray_is_the_luminance", gray_is_the_luminance),
        ("gpui::picture_color_duotone_maps_the_luminance_between_two_colors", duotone_maps_the_luminance_between_two_colors),
        ("gpui::picture_color_an_unknown_kind_leaves_the_colors", an_unknown_kind_leaves_the_colors),
        ("gpui::picture_color_goes_with_the_turn", color_goes_with_the_turn),
        ("gpui::picture_color_a_transparent_color_lets_the_window_through", a_transparent_color_lets_the_window_through),
        ("gpui::picture_color_an_opacity_mixes_with_the_window", an_opacity_mixes_with_the_window),
        ("gpui::picture_color_the_duotone_is_the_pixels_the_svg_path_made", the_duotone_is_the_pixels_the_svg_path_made),
        ("gpui::picture_shape_an_ellipse_cuts_the_corners", an_ellipse_cuts_the_corners),
        ("gpui::picture_shape_a_turned_ellipse_turns_with_the_picture", a_turned_ellipse_turns_with_the_picture),
        ("gpui::picture_outline_a_polygon_of_an_ellipse_cuts_as_the_ellipse_does", a_polygon_of_an_ellipse_cuts_as_the_ellipse_does),
        ("gpui::picture_outline_a_triangle_cuts_the_picture_to_it", a_triangle_cuts_the_picture_to_it),
        ("gpui::picture_outline_a_hole_is_cut_out_by_the_even_odd_rule", a_hole_is_cut_out_by_the_even_odd_rule),
        ("gpui::picture_outline_turns_with_the_picture", an_outline_turns_with_the_picture),
        ("gpui::picture_color_the_gpu_gives_what_the_cpu_reference_gives", the_gpu_gives_what_the_cpu_reference_gives),
        ("gpui::picture_soft_edge_of_a_rectangle_is_the_error_function_and_its_corner_the_product", a_soft_edge_of_a_rectangle_is_the_error_function),
        ("gpui::picture_soft_edge_turns_with_the_picture", a_soft_edge_turns_with_the_picture),
        ("gpui::picture_color_cmyk_keeps_grays_and_limits_the_ink", cmyk_keeps_grays_and_limits_the_ink),
        ("gpui::picture_turn_k0119t13_a_negative_crop_is_a_transparent_margin", a_negative_crop_is_a_transparent_margin),
        ("gpui::picture_turn_k0119t14_a_negative_crop_turns_and_mirrors_with_its_margin", a_negative_crop_turns_and_mirrors_with_its_margin),
        ("gpui::picture_color_k0119_a_replaced_colour_is_flat_and_keeps_the_shape", a_replaced_colour_is_flat),
        ("gpui::picture_color_k0119t17_a_colour_does_not_touch_the_transparent_margin", a_colour_does_not_touch_the_margin),
        ("gpui::picture_outline_cost_of_a_4k_picture_cut_to_256_edges", the_cost_of_a_4k_picture_cut_to_256_edges),
    ]
}

const AREA: Bounds<gpui_kit::Pixels> = Bounds { origin: point(px(100.), px(100.)), size: size(px(120.), px(60.)) };

fn picture() -> Arc<RenderImage> {
    let mut bytes = Vec::new();
    for _ in 0..20 {
        for x in 0..40 {
            // B, G, R, A
            bytes.extend_from_slice(if x < 20 { &[0, 0, 255, 255] } else { &[0, 255, 0, 255] });
        }
    }
    let buffer = image::RgbaImage::from_raw(40, 20, bytes).unwrap();
    Arc::new(RenderImage::new([image::Frame::new(buffer)]))
}

struct Scene {
    rotation: f32,
    flip_h: bool,
    flip_v: bool,
    cut: bool,
    crop: bool,
    color: ColorTransform,
    elliptical: bool,
    outline: Option<ShapeOutline>,
    soft: Option<(f32, f32)>,
    /// A negative crop (K0119 T13): the picture sits inside the frame, with a transparent margin of 20 x 10 around it.
    margin: bool,
}

impl gpui_kit::Render for Scene {
    fn render(&mut self, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        let (rotation, flip_h, flip_v, cut, crop, color, elliptical) = (self.rotation, self.flip_h, self.flip_v, self.cut, self.crop, self.color, self.elliptical);
        let outline = self.outline.clone();
        let soft = self.soft;
        let margin = self.margin;
        let image = picture();
        div().relative().size_full().bg(rgb(0x000000)).child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let mask = Bounds { origin: point(px(0.), px(0.)), size: size(px(400.), px(if cut { 130. } else { 300. })) };
                    window.with_content_mask(Some(gpui_kit::ContentMask { bounds: mask }), |window| {
                        let shown = if crop { Bounds { origin: AREA.origin, size: size(px(80.), px(60.)) } } else { AREA };
                        let placed = if margin { Bounds { origin: point(AREA.origin.x + px(20.), AREA.origin.y + px(10.)), size: size(px(80.), px(40.)) } } else { AREA };
                        let _ = window.paint_image_soft(shown, placed, Corners::default(), elliptical, outline.as_ref(), soft.map(|(a, b)| (px(a), px(b))), image.clone(), 0, false, rotation, flip_h, flip_v, color);
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

/// The picture of the window as (width, height, RGBA).
fn draw(rotation: f32, flip_h: bool, flip_v: bool, cut: bool) -> (u32, u32, Vec<u8>) {
    draw_with(rotation, flip_h, flip_v, cut, false)
}

/// The same; `crop`: only the left 80 x 60 of the picture shows.
fn draw_with(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool) -> (u32, u32, Vec<u8>) {
    draw_colored(rotation, flip_h, flip_v, cut, crop, ColorTransform::default())
}

/// The same, with a color transform.
fn draw_colored(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool, color: ColorTransform) -> (u32, u32, Vec<u8>) {
    draw_shaped(rotation, flip_h, flip_v, cut, crop, color, false)
}

/// The same, cut to the ellipse inscribed in the picture's frame when `elliptical`.
fn draw_shaped(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool, color: ColorTransform, elliptical: bool) -> (u32, u32, Vec<u8>) {
    draw_outlined(rotation, flip_h, flip_v, cut, crop, color, elliptical, None)
}

/// The same, cut to `outline` (contours in 0..1 of the picture's frame).
fn draw_outlined(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool, color: ColorTransform, elliptical: bool, outline: Option<ShapeOutline>) -> (u32, u32, Vec<u8>) {
    draw_softened(rotation, flip_h, flip_v, cut, crop, color, elliptical, outline, None)
}

/// The same, with a soft edge (where the opacity is half, the spread of its rise: pixels inside the edge).
fn draw_softened(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool, color: ColorTransform, elliptical: bool, outline: Option<ShapeOutline>, soft: Option<(f32, f32)>) -> (u32, u32, Vec<u8>) {
    draw_margined(rotation, flip_h, flip_v, cut, crop, color, elliptical, outline, soft, false)
}

#[allow(clippy::too_many_arguments)]
fn draw_margined(rotation: f32, flip_h: bool, flip_v: bool, cut: bool, crop: bool, color: ColorTransform, elliptical: bool, outline: Option<ShapeOutline>, soft: Option<(f32, f32)>, margin: bool) -> (u32, u32, Vec<u8>) {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let window = cx
        .open_window(size(px(400.), px(300.)), move |_, app| app.new(|_| Scene { rotation, flip_h, flip_v, cut, crop, color, elliptical, outline: outline.clone(), soft, margin }))
        .unwrap();
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, _| window.refresh()).ok();
    }
    let image = cx.capture_screenshot(window.into()).unwrap();
    (image.width(), image.height(), image.into_raw())
}

#[derive(Debug, PartialEq)]
enum Paint {
    Red,
    Green,
    Black,
    Other,
}

fn at(picture: &(u32, u32, Vec<u8>), x: f32, y: f32) -> Paint {
    let scale = picture.0 as f32 / 400.0;
    let i = (((y * scale) as usize) * picture.0 as usize + (x * scale) as usize) * 4;
    let (r, g, b) = (picture.2[i], picture.2[i + 1], picture.2[i + 2]);
    if r > 200 && g < 60 && b < 60 {
        Paint::Red
    } else if g > 200 && r < 60 && b < 60 {
        Paint::Green
    } else if r < 20 && g < 20 && b < 20 {
        Paint::Black
    } else {
        Paint::Other
    }
}

fn not_turned_is_as_before() {
    let p = draw(0.0, false, false, false);
    assert_eq!(at(&p, 120.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 200.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 160.0, 90.0), Paint::Black);
}

fn mirrored_swaps_the_halves() {
    let p = draw(0.0, true, false, false);
    assert_eq!(at(&p, 120.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 200.0, 130.0), Paint::Red);
    // Top-bottom changes nothing for halves side by side.
    let p = draw(0.0, false, true, false);
    assert_eq!(at(&p, 120.0, 130.0), Paint::Red);
}

fn a_quarter_turn_puts_the_left_on_top() {
    // Clockwise about the middle (160, 130): the 120 x 60 rectangle becomes 60 wide and 120 tall; its left (red) goes up.
    let p = draw(std::f32::consts::FRAC_PI_2, false, false, false);
    assert_eq!(at(&p, 160.0, 80.0), Paint::Red);
    assert_eq!(at(&p, 160.0, 180.0), Paint::Green);
    assert_eq!(at(&p, 120.0, 130.0), Paint::Black);
    assert_eq!(at(&p, 200.0, 130.0), Paint::Black);
}

fn a_half_turn_swaps_the_halves() {
    let p = draw(std::f32::consts::PI, false, false, false);
    assert_eq!(at(&p, 120.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 200.0, 130.0), Paint::Red);
}

fn an_eighth_turn_reaches_outside_the_unturned_rectangle() {
    let p = draw(std::f32::consts::FRAC_PI_4, false, false, false);
    // The right end of the long side, 50 px from the middle along the turned axis: below the unturned rectangle (y > 160).
    assert_eq!(at(&p, 160.0 + 50.0 * 0.7071, 130.0 + 50.0 * 0.7071), Paint::Green);
    assert_eq!(at(&p, 160.0 - 50.0 * 0.7071, 130.0 - 50.0 * 0.7071), Paint::Red);
    // A place inside the unturned rectangle (near its bottom left corner) is outside the turned one.
    assert_eq!(at(&p, 104.0, 158.0), Paint::Black);
}

fn is_cut_by_the_content_mask() {
    let p = draw(std::f32::consts::FRAC_PI_2, false, false, true);
    assert_eq!(at(&p, 160.0, 80.0), Paint::Red);
    assert_eq!(at(&p, 160.0, 180.0), Paint::Black);
}

/// 80 x 60 of the picture shows (x 100..180: red until 160, then green).
fn a_crop_shows_the_part_of_the_picture() {
    let p = draw_with(0.0, false, false, false, true);
    assert_eq!(at(&p, 150.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 170.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Black);
}

/// The shown part is mirrored as it is, not the whole picture: green (20 px) then red (60 px).
fn a_crop_is_mirrored_as_it_shows() {
    let p = draw_with(0.0, true, false, false, true);
    assert_eq!(at(&p, 110.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 150.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Black);
}

/// A quarter turn about (140, 130): the left of the shown part goes up: red on the upper 60 of 80, green below.
fn a_crop_is_turned_about_its_middle() {
    let p = draw_with(std::f32::consts::FRAC_PI_2, false, false, false, true);
    assert_eq!(at(&p, 140.0, 100.0), Paint::Red);
    assert_eq!(at(&p, 140.0, 145.0), Paint::Red);
    assert_eq!(at(&p, 140.0, 160.0), Paint::Green);
    assert_eq!(at(&p, 100.0, 130.0), Paint::Black);
}

fn rgb_at(picture: &(u32, u32, Vec<u8>), x: f32, y: f32) -> (i32, i32, i32) {
    let scale = picture.0 as f32 / 400.0;
    let i = (((y * scale) as usize) * picture.0 as usize + (x * scale) as usize) * 4;
    (i32::from(picture.2[i]), i32::from(picture.2[i + 1]), i32::from(picture.2[i + 2]))
}

fn near(a: (i32, i32, i32), b: (i32, i32, i32)) -> bool {
    (a.0 - b.0).abs() <= 3 && (a.1 - b.1).abs() <= 3 && (a.2 - b.2).abs() <= 3
}

/// Red (255, 0, 0) has the luminance 0.2126 (54), green (0, 255, 0) 0.7152 (182).
fn gray_is_the_luminance() {
    let p = draw_colored(0.0, false, false, false, false, ColorTransform::grayscale());
    assert!(near(rgb_at(&p, 120.0, 130.0), (54, 54, 54)), "{:?}", rgb_at(&p, 120.0, 130.0));
    assert!(near(rgb_at(&p, 200.0, 130.0), (182, 182, 182)), "{:?}", rgb_at(&p, 200.0, 130.0));
    assert!(near(rgb_at(&p, 160.0, 90.0), (0, 0, 0)));
}

/// A duotone from blue (dark) to yellow (light): out = dark + (light - dark) * luminance.
fn duotone_maps_the_luminance_between_two_colors() {
    let p = draw_colored(0.0, false, false, false, false, ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]));
    assert!(near(rgb_at(&p, 120.0, 130.0), (54, 54, 200)), "{:?}", rgb_at(&p, 120.0, 130.0));
    assert!(near(rgb_at(&p, 200.0, 130.0), (182, 182, 73)), "{:?}", rgb_at(&p, 200.0, 130.0));
}

fn an_unknown_kind_leaves_the_colors() {
    let p = draw_colored(0.0, false, false, false, false, ColorTransform { kind: 99, params: [1.0; 16], transparency: 0.0 });
    assert_eq!(at(&p, 120.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 200.0, 130.0), Paint::Green);
}

/// Mirrored, turned a quarter and made gray: the turn and the mirroring are as without the color.
fn color_goes_with_the_turn() {
    let p = draw_colored(std::f32::consts::FRAC_PI_2, true, false, false, false, ColorTransform::grayscale());
    // Mirrored: green on the left, then a quarter turn: the left goes up, so green (182) is up and red (54) down.
    assert!(near(rgb_at(&p, 160.0, 80.0), (182, 182, 182)), "{:?}", rgb_at(&p, 160.0, 80.0));
    assert!(near(rgb_at(&p, 160.0, 180.0), (54, 54, 54)), "{:?}", rgb_at(&p, 160.0, 180.0));
}

/// Kind 2: red made transparent (the left half goes to the black window), green stays.
fn a_transparent_color_lets_the_window_through() {
    let p = draw_colored(0.0, false, false, false, false, ColorTransform::transparent_color([1.0, 0.0, 0.0], 85.0));
    assert!(near(rgb_at(&p, 120.0, 130.0), (0, 0, 0)), "{:?}", rgb_at(&p, 120.0, 130.0));
    assert!(near(rgb_at(&p, 200.0, 130.0), (0, 255, 0)), "{:?}", rgb_at(&p, 200.0, 130.0));
    // Turned a quarter: the transparent half is where the turn puts it (up), so the lower half stays.
    let p = draw_colored(std::f32::consts::FRAC_PI_2, false, false, false, false, ColorTransform::transparent_color([1.0, 0.0, 0.0], 85.0));
    assert!(near(rgb_at(&p, 160.0, 80.0), (0, 0, 0)), "{:?}", rgb_at(&p, 160.0, 80.0));
    assert!(near(rgb_at(&p, 160.0, 180.0), (0, 255, 0)), "{:?}", rgb_at(&p, 160.0, 180.0));
}

/// Kind 2 as an opacity: half of the red over the black window.
fn an_opacity_mixes_with_the_window() {
    let p = draw_colored(0.0, false, false, false, false, ColorTransform::opacity(0.5));
    assert!(near(rgb_at(&p, 120.0, 130.0), (128, 0, 0)), "{:?}", rgb_at(&p, 120.0, 130.0));
    assert!(near(rgb_at(&p, 200.0, 130.0), (0, 128, 0)), "{:?}", rgb_at(&p, 200.0, 130.0));
}

/// A picture cut to the ellipse inscribed in its frame (120 x 60 at (100, 100), the middle (160, 130)): the ends of the axes are the picture, the corners are the window.
fn an_ellipse_cuts_the_corners() {
    let p = draw_shaped(0.0, false, false, false, false, ColorTransform::default(), true);
    assert_eq!(at(&p, 130.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Green);
    // Near the ends of the axes (inside): left, right, top (red side), bottom (green side).
    assert_eq!(at(&p, 104.0, 130.0), Paint::Red, "near the left end");
    assert_eq!(at(&p, 216.0, 130.0), Paint::Green, "near the right end");
    assert_eq!(at(&p, 155.0, 104.0), Paint::Red, "near the top end");
    assert_eq!(at(&p, 165.0, 156.0), Paint::Green, "near the bottom end");
    // The four corners of the frame are cut away.
    for (x, y) in [(102.0, 102.0), (218.0, 102.0), (102.0, 158.0), (218.0, 158.0)] {
        assert_eq!(at(&p, x, y), Paint::Black, "the corner ({x}, {y}) is cut");
    }
}

/// The ellipse turns with the picture: a quarter turn about (160, 130) makes it 60 wide and 120 tall, so a place that was inside it (left of the middle) is outside, and one
/// above the middle (outside before) is inside; the red half goes up.
fn a_turned_ellipse_turns_with_the_picture() {
    let p = draw_shaped(std::f32::consts::FRAC_PI_2, false, false, false, false, ColorTransform::default(), true);
    assert_eq!(at(&p, 160.0, 85.0), Paint::Red, "inside, above the middle (the red half went up)");
    assert_eq!(at(&p, 160.0, 175.0), Paint::Green, "inside, below the middle");
    assert_eq!(at(&p, 120.0, 130.0), Paint::Black, "outside now (it was inside before the turn)");
    assert_eq!(at(&p, 200.0, 130.0), Paint::Black, "outside now");
    assert_eq!(at(&p, 133.0, 73.0), Paint::Black, "a corner of the turned frame is cut");
}

fn polygon_of_an_ellipse() -> ShapeOutline {
    let n = 96;
    ShapeOutline { contours: vec![(0..n).map(|i| { let a = i as f32 / n as f32 * std::f32::consts::TAU; [0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()] }).collect()] }
}

/// K0119 B1: an outline of 96 points on the ellipse cuts as the ellipse flag does (the ends of the axes are the picture, the corners are the window).
fn a_polygon_of_an_ellipse_cuts_as_the_ellipse_does() {
    let p = draw_outlined(0.0, false, false, false, false, ColorTransform::default(), false, Some(polygon_of_an_ellipse()));
    assert_eq!(at(&p, 130.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 104.0, 130.0), Paint::Red, "near the left end");
    assert_eq!(at(&p, 216.0, 130.0), Paint::Green, "near the right end");
    assert_eq!(at(&p, 155.0, 104.0), Paint::Red, "near the top end");
    assert_eq!(at(&p, 165.0, 156.0), Paint::Green, "near the bottom end");
    for (x, y) in [(102.0, 102.0), (218.0, 102.0), (102.0, 158.0), (218.0, 158.0)] {
        assert_eq!(at(&p, x, y), Paint::Black, "the corner ({x}, {y}) is cut");
    }
}

/// A triangle (the top middle, the bottom right, the bottom left of the frame): the bottom row is the picture, the top corners and the upper sides are not.
fn a_triangle_cuts_the_picture_to_it() {
    let triangle = ShapeOutline { contours: vec![vec![[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]] };
    let p = draw_outlined(0.0, false, false, false, false, ColorTransform::default(), false, Some(triangle));
    assert_eq!(at(&p, 130.0, 156.0), Paint::Red, "the bottom left, inside");
    assert_eq!(at(&p, 190.0, 156.0), Paint::Green, "the bottom right, inside");
    assert_eq!(at(&p, 165.0, 120.0), Paint::Green, "near the apex, inside");
    assert_eq!(at(&p, 105.0, 105.0), Paint::Black, "the top left corner is outside");
    assert_eq!(at(&p, 215.0, 105.0), Paint::Black, "the top right corner is outside");
    assert_eq!(at(&p, 120.0, 130.0), Paint::Black, "the left side, above the diagonal, is outside");
}

/// Two contours, the second inside the first: the inside of the second is a hole (the even-odd rule): a frame of picture around a hole.
fn a_hole_is_cut_out_by_the_even_odd_rule() {
    let outline = ShapeOutline { contours: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], vec![[0.3, 0.25], [0.7, 0.25], [0.7, 0.75], [0.3, 0.75]]] };
    let p = draw_outlined(0.0, false, false, false, false, ColorTransform::default(), false, Some(outline));
    assert_eq!(at(&p, 108.0, 130.0), Paint::Red, "the ring, left");
    assert_eq!(at(&p, 212.0, 130.0), Paint::Green, "the ring, right");
    assert_eq!(at(&p, 165.0, 105.0), Paint::Green, "the ring, top");
    assert_eq!(at(&p, 150.0, 130.0), Paint::Black, "the hole");
    assert_eq!(at(&p, 170.0, 130.0), Paint::Black, "the hole");
}

/// The outline turns with the picture: a triangle with its apex up, turned a quarter, has its apex to the right.
fn an_outline_turns_with_the_picture() {
    let triangle = ShapeOutline { contours: vec![vec![[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]] };
    let p = draw_outlined(std::f32::consts::FRAC_PI_2, false, false, false, false, ColorTransform::default(), false, Some(triangle));
    // Frame 120 x 60 about (160, 130) turned a quarter: 60 wide, 120 tall (x 130..190, y 70..190); the base (the frame's bottom) is on the left, the apex on the right...
    // clockwise: the frame's bottom goes to the left, its top to the right.
    assert_eq!(at(&p, 135.0, 150.0), Paint::Green, "the base (left after the turn), inside, on the green half (the lower half after the turn)");
    assert_eq!(at(&p, 135.0, 110.0), Paint::Red, "the base, inside, on the red half (the upper half after the turn)");
    assert_eq!(at(&p, 185.0, 80.0), Paint::Black, "the top right corner of the turned frame is outside the triangle");
}

/// How long a picture as large as a 4K window (3840 x 2160) takes to draw and read back when it is cut to nothing, to the ellipse flag and to a polygon of 256 edges (K0119 B2): the
/// frame times are printed (the read back is the same for all three, so the differences are the shader's), and the polygon may not cost more than 0.5 s over the uncut one.
fn the_cost_of_a_4k_picture_cut_to_256_edges() {
    use ibis_office_base::clock::Instant;
    struct Big {
        mode: u8,
        image: Arc<RenderImage>,
    }
    impl gpui_kit::Render for Big {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            let (mode, image) = (self.mode, self.image.clone());
            div().relative().size_full().bg(rgb(0x000000)).child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let area = Bounds { origin: point(px(0.), px(0.)), size: size(px(3840.), px(2160.)) };
                        let n = 256;
                        let outline = ShapeOutline { contours: vec![(0..n).map(|i| { let a = i as f32 / n as f32 * std::f32::consts::TAU; [0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()] }).collect()] };
                        let _ = window.paint_image_cut(area, area, Corners::default(), mode == 1, (mode == 2).then_some(&outline), image.clone(), 0, false, 0.0, false, false, ColorTransform::default());
                    },
                )
                .absolute()
                .size_full(),
            )
        }
    }
    let buffer = image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255]));
    let image = Arc::new(RenderImage::new([image::Frame::new(buffer)]));
    let mut times = Vec::new();
    for mode in 0..3u8 {
        let (_platform, mut cx) = crate::export::headless_app();
        cx.allow_parking();
        let image = image.clone();
        let window = cx.open_window(size(px(3840.), px(2160.)), move |_, app| app.new(|_| Big { mode, image })).unwrap();
        let mut best = f64::MAX;
        for _ in 0..6 {
            cx.run_until_parked();
            cx.update_window(window.into(), |_, w, _| w.refresh()).ok();
            let start = Instant::now();
            let _ = cx.capture_screenshot(window.into()).unwrap();
            best = best.min(start.elapsed().as_secs_f64());
        }
        times.push(best);
    }
    println!("k0119 B2 (a 4K picture drawn and read back, best of 6): uncut {:.3} s, ellipse flag {:.3} s, polygon of 256 edges {:.3} s", times[0], times[1], times[2]);
    assert!(times[2] - times[0] < 0.5, "the polygon of 256 edges costs {:.3} s over the uncut picture", times[2] - times[0]);
}

const STRIP_COLORS: [[u8; 4]; 16] = [
    [255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [0, 255, 255, 255], [255, 0, 255, 255], [255, 255, 0, 255], [255, 255, 255, 255], [0, 0, 0, 255],
    [128, 128, 128, 255], [60, 60, 60, 255], [200, 200, 200, 255], [255, 140, 0, 255], [240, 200, 170, 255], [120, 40, 160, 255], [110, 70, 30, 255], [255, 0, 0, 128],
];

/// The 16 colors as a strip (each a column of 10 x 20 pixels at (100, 100)) with `color` put on it, as the window's pixels.
fn draw_strip(color: ColorTransform) -> (u32, u32, Vec<u8>) {
    struct Strip {
        image: Arc<RenderImage>,
        color: ColorTransform,
    }
    impl gpui_kit::Render for Strip {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            let (image, color) = (self.image.clone(), self.color);
            div().relative().size_full().bg(rgb(0x000000)).child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let area = Bounds { origin: point(px(100.), px(100.)), size: size(px(160.), px(20.)) };
                        let _ = window.paint_image_effect(area, area, Corners::default(), image.clone(), 0, false, 0.0, false, false, color);
                    },
                )
                .absolute()
                .size_full(),
            )
        }
    }
    let mut bytes = Vec::new();
    for c in STRIP_COLORS {
        // Eight texels of each color (the middle of a column is then far from the others'), B, G, R, A (the atlas' order).
        for _ in 0..8 {
            bytes.extend_from_slice(&[c[2], c[1], c[0], c[3]]);
        }
    }
    let image = Arc::new(RenderImage::new([image::Frame::new(image::RgbaImage::from_raw(128, 1, bytes).unwrap())]));
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let window = cx.open_window(size(px(400.), px(300.)), move |_, app| app.new(|_| Strip { image, color })).unwrap();
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, w, _| w.refresh()).ok();
    }
    let image = cx.capture_screenshot(window.into()).unwrap();
    (image.width(), image.height(), image.into_raw())
}

/// K0124: for each kind of color transform and 16 colors (the primaries, white, black, grays, an orange, a skin color, a half transparent red) what the GPU puts in the window is what
/// the CPU reference (`ColorTransform::apply_rgba`, which the PDF export uses) gives, within 3 of 255, the colors made over the black window as the straight alpha blend does.
fn the_gpu_gives_what_the_cpu_reference_gives() {
    let transforms = [
        ("gray", ColorTransform::grayscale()),
        ("duotone", ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0])),
        ("sepia matrix", ColorTransform::matrix([[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]], [0.0; 3])),
        ("transparent color", ColorTransform::transparent_color([1.0, 1.0, 1.0], 85.0)),
        ("opacity", ColorTransform::opacity(0.5)),
        ("duotone with a transparent color", {
            // blue to yellow, and the opacity from the distance to a dark red (as `transparent_color`, slope 85)
            let t = ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]);
            let clear = ColorTransform::transparent_color([0.86, 0.16, 0.16], 85.0);
            ColorTransform::matrix_with_opacity([[t.params[0], t.params[1], t.params[2]], [t.params[3], t.params[4], t.params[5]], [t.params[6], t.params[7], t.params[8]]], [t.params[9], t.params[10], t.params[11]], [clear.params[0], clear.params[1], clear.params[2]], clear.params[3])
        }),
        ("gray with an opacity", ColorTransform::matrix_with_opacity([[0.2126, 0.7152, 0.0722]; 3], [0.0; 3], [0.0; 3], 0.5)),
        ("color change red to blue", ColorTransform::color_change([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 255.0 / 4.0)),
        ("color change white to green", ColorTransform::color_change([1.0, 1.0, 1.0], [0.0, 0.6, 0.0], 255.0 / 4.0)),
        ("color change a grey (near and far)", ColorTransform::color_change([0.5, 0.5, 0.5], [1.0, 0.5, 0.0], 255.0 / 4.0)),
        ("cmyk", ColorTransform::cmyk(1.0, 2.6, [0.97, 0.96, 0.92], 0.12)),
    ];
    for (name, transform) in transforms {
        let (width, _, pixels) = draw_strip(transform);
        let scale = width as f32 / 400.0;
        for (i, c) in STRIP_COLORS.iter().enumerate() {
            let mut expected = [c[0], c[1], c[2], c[3]];
            transform.apply_rgba(&mut expected);
            // Over the black window: the straight blend (what the DirectX pipeline does).
            let alpha = f32::from(expected[3]) / 255.0;
            let over = |v: u8| (f32::from(v) * alpha).round() as i32;
            let x = ((100.0 + 10.0 * i as f32 + 5.0) * scale) as usize;
            let y = (110.0 * scale) as usize;
            let at = (y * width as usize + x) * 4;
            let got = [i32::from(pixels[at]), i32::from(pixels[at + 1]), i32::from(pixels[at + 2])];
            let want = [over(expected[0]), over(expected[1]), over(expected[2])];
            for k in 0..3 {
                assert!((got[k] - want[k]).abs() <= 3, "{name}, color {i} {c:?}: the GPU gave {got:?}, the CPU reference {want:?}");
            }
        }
    }
}

/// K0124 (CMYK): a gray stays (with the black fully generated and a roomy ink limit), a primary loses its saturation when the ink limit is low (the inks are scaled down), the
/// paper tints white, the black is no darker than the lightest black.
fn cmyk_keeps_grays_and_limits_the_ink() {
    let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 0.01);
    let roomy = ColorTransform::cmyk(1.0, 4.0, [1.0; 3], 0.0);
    assert!(close(roomy.apply_unit([0.5, 0.5, 0.5, 1.0]), [0.5, 0.5, 0.5, 1.0]), "a gray stays");
    assert!(close(roomy.apply_unit([1.0, 0.0, 0.0, 1.0]), [1.0, 0.0, 0.0, 1.0]), "a primary stays when the ink has room");
    let tight = ColorTransform::cmyk(1.0, 1.5, [1.0; 3], 0.0);
    // Red is magenta and yellow at 100 %: 200 % of ink, kept to 150 %: each 75 %, so green and blue are 0.25.
    assert!(close(tight.apply_unit([1.0, 0.0, 0.0, 1.0]), [1.0, 0.25, 0.25, 1.0]), "a primary is desaturated by the ink limit");
    let paper = ColorTransform::cmyk(1.0, 4.0, [0.9, 0.9, 0.8], 0.0);
    assert!(close(paper.apply_unit([1.0, 1.0, 1.0, 1.0]), [0.9, 0.9, 0.8, 1.0]), "white is the paper");
    let lifted = ColorTransform::cmyk(1.0, 4.0, [1.0; 3], 0.2);
    assert!(close(lifted.apply_unit([0.0, 0.0, 0.0, 1.0]), [0.2, 0.2, 0.2, 1.0]), "the black is no darker than the lightest black");
    assert!(close(roomy.apply_unit([0.2, 0.4, 0.6, 0.5]), roomy.apply_unit([0.2, 0.4, 0.6, 0.5])) && roomy.apply_unit([0.2, 0.4, 0.6, 0.5])[3] == 0.5, "the alpha is kept");
}

/// K0119: a soft edge (half way 10 pixels inside the edge, spread 3 pixels) on the 120 x 60 picture at (100, 100): the red half at the left shows the rise from the black window. On a
/// middle row (y 130) the opacity at depth d from the left edge is Phi((d - 10) / 3): 0.5 at 10, nothing at 2, all at 18; at a corner it is the product of the two sides' rises.
fn a_soft_edge_of_a_rectangle_is_the_error_function() {
    let p = draw_softened(0.0, false, false, false, false, ColorTransform::default(), false, None, Some((10.0, 3.0)));
    let red = |x: f32, y: f32| rgb_at(&p, x, y).0;
    // (the picture's red is 255 where opaque; the window is black)
    assert!((red(110.0, 130.0) - 128).abs() <= 12, "half way at depth 10: {}", red(110.0, 130.0));
    assert!(red(102.0, 130.0) <= 8, "almost nothing at depth 2: {}", red(102.0, 130.0));
    assert!(red(118.0, 130.0) >= 245, "all but nothing is lost at depth 18: {}", red(118.0, 130.0));
    // The corner at depth (10, 10) is 0.5 x 0.5.
    assert!((red(110.0, 110.0) - 64).abs() <= 12, "the corner is the product: {}", red(110.0, 110.0));
    // The right (green) end fades the same way: green is the channel.
    let green = rgb_at(&p, 210.0, 130.0).1;
    assert!((green - 128).abs() <= 12, "the right edge, half way: {green}");
}

/// The soft edge turns with the picture: a quarter turn makes the frame 60 wide and 120 tall about (160, 130), so the fade is now 10 pixels in from x 130 and from y 70.
fn a_soft_edge_turns_with_the_picture() {
    let p = draw_softened(std::f32::consts::FRAC_PI_2, false, false, false, false, ColorTransform::default(), false, None, Some((10.0, 3.0)));
    // The middle of the top edge of the turned frame (y 70): half way at y 80 (red half goes up: the upper half is red).
    assert!((rgb_at(&p, 160.0, 80.0).0 - 128).abs() <= 12, "half way at depth 10 from the top: {:?}", rgb_at(&p, 160.0, 80.0));
    assert!(rgb_at(&p, 160.0, 72.0).0 <= 8, "almost nothing at depth 2");
    assert!(rgb_at(&p, 160.0, 90.0).0 >= 245, "all at depth 20");
    // Where the frame was before the turn (left of x 130) there is nothing.
    assert_eq!(at(&p, 110.0, 130.0), Paint::Black);
}

/// K0124: the pixels the GPU's duotone (and gray, which is a duotone from black to white) gives are what the path it replaces gave: the picture wrapped in an SVG with `feColorMatrix` (the luminance,
/// 0.2126 0.7152 0.0722, the same as the matrix of `ColorTransform::grayscale`) and `feComponentTransfer` tables, rasterized on the CPU by resvg (`picture_svg::duotone_picture`). The 16 colors as
/// a 16 x 1 PNG, each pixel of that raster against `ColorTransform::duotone(..).apply_rgba` of the color (both straight, not multiplied by the alpha), within 3 of 255.
fn the_duotone_is_the_pixels_the_svg_path_made() {
    use gpui_kit::{Image, ImageFormat};
    // The 16 colors and some more half transparent ones (a white, a pale one, a dark one, a middle one): the colors of a picture are straight, and so is the SVG path's raster.
    let mut colors = STRIP_COLORS.to_vec();
    colors.extend_from_slice(&[[255, 255, 255, 128], [255, 255, 255, 64], [10, 20, 30, 200], [200, 100, 50, 100]]);
    let mut straight = Vec::new();
    for c in &colors {
        straight.extend_from_slice(c);
    }
    let mut png = Vec::new();
    image::RgbaImage::from_raw(colors.len() as u32, 1, straight).unwrap().write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let (_platform, mut cx) = crate::export::headless_app();
    for (name, dark, light) in [("gray", (0u8, 0u8, 0u8), (255u8, 255u8, 255u8)), ("blue to yellow", (0, 0, 255), (255, 255, 0)), ("brown to cream", (60, 30, 10), (250, 235, 200))] {
        let svg = crate::render::picture_svg::duotone_picture(&png, crate::render::picture_svg::Encoding::Png, dark, light);
        let raster = cx.update(|app| Image::from_bytes(ImageFormat::Svg, svg).to_image_data(app.svg_renderer())).expect("the SVG is rasterized");
        let size = raster.size(0);
        assert_eq!((size.width.0, size.height.0), (colors.len() as i32, 1), "{name}: the raster has the picture's own size");
        let bytes = raster.as_bytes(0).expect("the pixels").to_vec();
        let unit = |v: u8| f32::from(v) / 255.0;
        let transform = ColorTransform::duotone([unit(dark.0), unit(dark.1), unit(dark.2)], [unit(light.0), unit(light.1), unit(light.2)]);
        for (i, c) in colors.iter().enumerate() {
            let mut expected = [c[0], c[1], c[2], c[3]];
            transform.apply_rgba(&mut expected);
            // (the raster is B, G, R, A, the colors straight, as a decoded picture's are)
            let got = [i32::from(bytes[i * 4 + 2]), i32::from(bytes[i * 4 + 1]), i32::from(bytes[i * 4])];
            let want = [i32::from(expected[0]), i32::from(expected[1]), i32::from(expected[2])];
            // The SVG path's filters work on 8 bit colors multiplied by the alpha (resvg), so a color of alpha a comes back from them with a step of up to 255 / a: that much more is allowed.
            let step = (255.0 / f32::from(c[3].max(1))).ceil() as i32;
            let tolerance = if c[3] < 255 { 3 + 2 * step } else { 3 };
            for k in 0..3 {
                assert!((got[k] - want[k]).abs() <= tolerance, "{name}, color {i} {c:?}: the SVG path gave {got:?}, the transform {want:?}");
            }
            assert!((i32::from(bytes[i * 4 + 3]) - i32::from(expected[3])).abs() <= 1, "{name}, color {i}: the alpha is kept");
        }
    }
}

/// K0119 T13: a picture smaller than its frame (a negative crop) is drawn whole inside it, the margin around it the window's own (black), not the picture's edge stretched.
/// The frame is (100..220, 100..160); the picture is (120..200, 110..150): red until 160, then green.
fn a_negative_crop_is_a_transparent_margin() {
    let p = draw_margined(0.0, false, false, false, false, ColorTransform::default(), false, None, None, true);
    assert_eq!(at(&p, 150.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 170.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 105.0, 130.0), Paint::Black, "the left margin");
    assert_eq!(at(&p, 150.0, 105.0), Paint::Black, "the top margin");
    assert_eq!(at(&p, 210.0, 130.0), Paint::Black, "the right margin");
    assert_eq!(at(&p, 150.0, 155.0), Paint::Black, "the bottom margin");
}

/// K0119 T14: the margin turns about the frame's middle (160, 130) and mirrors with the picture. A quarter turn: the left (red) goes up.
fn a_negative_crop_turns_and_mirrors_with_its_margin() {
    let p = draw_margined(std::f32::consts::FRAC_PI_2, false, false, false, false, ColorTransform::default(), false, None, None, true);
    assert_eq!(at(&p, 160.0, 115.0), Paint::Red);
    assert_eq!(at(&p, 160.0, 145.0), Paint::Green);
    // The margin is on the sides of the turned picture: the frame's turned middle is 40 wide, 80 high.
    assert_eq!(at(&p, 130.0, 130.0), Paint::Black);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Black);
    let p = draw_margined(0.0, true, false, false, false, ColorTransform::default(), false, None, None, true);
    assert_eq!(at(&p, 130.0, 130.0), Paint::Green);
    assert_eq!(at(&p, 190.0, 130.0), Paint::Red);
    assert_eq!(at(&p, 105.0, 130.0), Paint::Black);
}

/// K0119: every colour replaced by one (`a:clrRepl`: the matrix with nothing of the colour in it and the colour as the offset): both halves of the picture are that colour, and the
/// window shows through where the picture ends (the opacity is kept).
fn a_replaced_colour_is_flat() {
    let blue = ColorTransform::matrix([[0.0; 3]; 3], [0.0, 0.0, 1.0]);
    let p = draw_colored(0.0, false, false, false, false, blue);
    assert!(near(rgb_at(&p, 130.0, 130.0), (0, 0, 255)), "the red half: {:?}", rgb_at(&p, 130.0, 130.0));
    assert!(near(rgb_at(&p, 190.0, 130.0), (0, 0, 255)), "the green half: {:?}", rgb_at(&p, 190.0, 130.0));
    assert!(near(rgb_at(&p, 230.0, 130.0), (0, 0, 0)), "outside the picture");
}

/// K0119 T17: a colour on a picture smaller than its frame (a negative crop) is on the picture's pixels, not on the transparent margin: the margin stays the window's (black) whatever the colour is -
/// a colour put in place of every colour, an opacity, a transparent colour, a changed colour, the one with an opacity from the colour - and the pixels inside have the colour. The frame is
/// (100..220, 100..160), the picture (120..200, 110..150): red until 160, then green.
fn a_colour_does_not_touch_the_margin() {
    let transforms = [
        ("replaced by blue", ColorTransform::matrix([[0.0; 3]; 3], [0.0, 0.0, 1.0]), Some((0, 0, 255))),
        ("opacity 100 %", ColorTransform::opacity(1.0), None),
        ("a changed colour: red to blue", ColorTransform::color_change([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 255.0 / 4.0), Some((0, 0, 255))),
        ("a matrix with an opacity", ColorTransform::matrix_with_opacity([[0.0; 3]; 3], [0.0, 0.0, 1.0], [0.0; 3], 1.0), Some((0, 0, 255))),
    ];
    for (name, transform, inside) in transforms {
        let p = draw_margined(0.0, false, false, false, false, transform, false, None, None, true);
        for (x, y, what) in [(105.0, 130.0, "left margin"), (150.0, 105.0, "top margin"), (210.0, 130.0, "right margin"), (150.0, 155.0, "bottom margin")] {
            assert!(near(rgb_at(&p, x, y), (0, 0, 0)), "{name}: the {what} is the window's: {:?}", rgb_at(&p, x, y));
        }
        if let Some(colour) = inside {
            assert!(near(rgb_at(&p, 140.0, 130.0), colour), "{name}: the picture has the colour: {:?}", rgb_at(&p, 140.0, 130.0));
        }
    }
}
