// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The wgpu renderer's side of `Window::read_back_offscreen` (the fork's `read_back_pass`). On macOS the app draws with Metal, so this is the only place
//! the wgpu renderer (Linux, Android, iOS, the browser) runs on the Mac.

use gpui_kit::{BorderStyle, Bounds, ContentMask, Corners, DevicePixels, Edges, Hsla, OffscreenId, PlatformHeadlessRenderer as _, Quad, ScaledPixels, Scene, point, size, solid_background};

/// `Window::read_back_offscreen`'s renderer side (`gpui_wgpu`'s `read_back_pass`): a pass of 40x24 pixels with a red quad over its left half comes back as
/// straight (not premultiplied) opaque red there and transparent beside it, read through the future that does not block. Needs a graphics device.
#[test]
fn offscreen_pass_reads_back_without_blocking() {
    use std::future::Future;
    let mut renderer = match gpui_wgpu::WgpuHeadlessRenderer::new() {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("no graphics device: skipped ({error:#})");
            return;
        }
    };
    let mut scene = Scene::default();
    let id = OffscreenId(7);
    let origin = point(ScaledPixels(10.0), ScaledPixels(10.0));
    scene.begin_offscreen(id, size(DevicePixels(40), DevicePixels(24)), origin);
    // Primitives are given in window coordinates: the pass's origin (10, 10) is its top left.
    let moved = Bounds { origin, size: size(ScaledPixels(20.0), ScaledPixels(24.0)) };
    scene.insert_primitive(Quad {
        order: 0,
        border_style: BorderStyle::default(),
        bounds: moved,
        content_mask: ContentMask { bounds: moved },
        background: solid_background(Hsla { h: 0.0, s: 1.0, l: 0.5, a: 1.0 }),
        border_color: Hsla::default(),
        corner_radii: Corners::default(),
        border_widths: Edges::default(),
    });
    scene.end_offscreen();
    let readback = scene.request_offscreen_readback(id);
    scene.finish();
    renderer.render_scene(&scene, size(DevicePixels(128), DevicePixels(128))).expect("drawing");
    let mut readback = Box::pin(readback);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let std::task::Poll::Ready(Some(pixels)) = readback.as_mut().poll(&mut cx) else {
        panic!("the pass was not read back");
    };
    assert_eq!((pixels.width, pixels.height), (40, 24));
    let at = |x: usize, y: usize| pixels.rgba[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4].to_vec();
    assert_eq!(at(5, 5), vec![255, 0, 0, 255], "the quad is opaque red");
    assert_eq!(at(30, 5)[3], 0, "beside the quad it is transparent");
    assert_eq!(at(30, 20)[3], 0);
}

/// GitHub issue #401 U1 (test design tasks/doc/test-design/issue-401-web-scroll-memory.md T11): the wgpu renderer destroys (`destroy()`) every buffer and texture a frame
/// stops using (the meshes' buffers made for one frame, an offscreen pass's texture let go or made again at a new size, the read-back buffers), not only drops them: the
/// browser's WebGPU does nothing when one is dropped and keeps it until its garbage collection, and a page drawing many frames grew the graphics memory by gigabytes.
/// 600 frames with a mesh, offscreen passes that come and go and change size, and read-backs: the buffers and textures alive (made less destroyed, by the renderer's
/// count) are as many after the last frame as after the second. Needs a graphics device.
#[test]
fn frames_do_not_leave_gpu_buffers_alive() {
    use gpui_kit::{MeshVertex, TexturedMesh};
    let mut renderer = match gpui_wgpu::WgpuHeadlessRenderer::new() {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("no graphics device: skipped ({error:#})");
            return;
        }
    };
    let labels = ["mesh", "offscreen_pass", "offscreen_read_back", "instance_buffer", "instance_texture", "shape_points_buffer", "shape_points_texture", "atlas"];
    let alive = || -> Vec<(&'static str, i64)> {
        let objects = gpui_kit::gpu_memory::objects();
        labels.iter().map(|l| (*l, objects.iter().find(|(o, _)| o == l).map_or(0, |(_, c)| c.made as i64 - c.destroyed as i64))).collect()
    };
    let frame = |renderer: &mut gpui_wgpu::WgpuHeadlessRenderer, n: u32| {
        let mut scene = Scene::default();
        // A pass whose id changes every other frame (the other's texture is let go), at a size that changes every 50 frames.
        let id = OffscreenId(100 + n % 2);
        let side = 32 + (n / 50) % 3 * 16;
        let origin = point(ScaledPixels(4.0), ScaledPixels(4.0));
        scene.begin_offscreen(id, size(DevicePixels(side as i32), DevicePixels(side as i32)), origin);
        let shown = Bounds { origin, size: size(ScaledPixels(side as f32), ScaledPixels(side as f32)) };
        scene.insert_primitive(Quad {
            order: 0,
            border_style: BorderStyle::default(),
            bounds: shown,
            content_mask: ContentMask { bounds: shown },
            background: solid_background(Hsla { h: (n % 360) as f32 / 360.0, s: 1.0, l: 0.5, a: 1.0 }),
            border_color: Hsla::default(),
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
        });
        scene.end_offscreen();
        let readback = (n % 10 == 0).then(|| scene.request_offscreen_readback(id));
        // The pass drawn on a mesh of two triangles (its buffers are made for this frame).
        let quad = [[0.0, 0.0, 0.0], [64.0, 0.0, 0.0], [0.0, 64.0, 0.0], [64.0, 64.0, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let whole = Bounds { origin: point(ScaledPixels(0.0), ScaledPixels(0.0)), size: size(ScaledPixels(128.0), ScaledPixels(128.0)) };
        let mut transform = [0.0f32; 16];
        for i in 0..4 {
            transform[i * 5] = 1.0;
        }
        scene.insert_primitive(TexturedMesh {
            order: 1,
            texture: id,
            opacity: 1.0,
            flags: 0,
            shade: 1.0,
            content_mask: ContentMask { bounds: whole },
            transform,
            screen_bounds: whole,
            vertices: std::sync::Arc::new((0..4).map(|i| MeshVertex::new(quad[i], uv[i])).collect()),
            indices: std::sync::Arc::new(vec![0, 1, 2, 2, 1, 3]),
        });
        scene.finish();
        renderer.render_scene(&scene, size(DevicePixels(128), DevicePixels(128))).expect("drawing");
        drop(readback);
    };
    frame(&mut renderer, 0);
    frame(&mut renderer, 1);
    let second = alive();
    for n in 2..600 {
        frame(&mut renderer, n);
    }
    let last = alive();
    eprintln!("U1 alive after the second frame {second:?}, after the last {last:?}");
    let made = |label: &str| gpui_kit::gpu_memory::objects().iter().find(|(o, _)| *o == label).map_or(0, |(_, c)| c.made);
    assert!(made("mesh") >= 1200, "the meshes' buffers were made every frame ({})", made("mesh"));
    // Another test drawing at the same time adds a few of its own: a growth of more than that is one for every frame or so.
    for ((label, a), (_, b)) in second.iter().zip(&last) {
        assert!(b - a <= 4, "{label}: {} alive after the second frame, {} after the 600th: some are let go without destroy()", a, b);
    }
}

/// K0192: the wgpu renderer's cropped picture (the sprite's `uv_*`) has no colour from outside the part that shows, however much larger it is drawn than its pixels: the middle
/// 2 x 2 of a picture of 4 x 4, red in a border of blue, drawn 40 x 40. (Direct3D and Metal: `shell::k0192_crop_the_screen_has_no_colour_from_outside_the_crop` on Windows and the Mac.)
#[test]
fn a_cropped_picture_is_not_mixed_with_what_is_cut_away() {
    use gpui_kit::{PolychromeSprite, RenderImageParams};
    let mut renderer = match gpui_wgpu::WgpuHeadlessRenderer::new() {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("no graphics device: skipped ({error:#})");
            return;
        }
    };
    // Blue, green, red, alpha.
    let pixels = image::RgbaImage::from_fn(4, 4, |x, y| if (1..3).contains(&x) && (1..3).contains(&y) { image::Rgba([0, 0, 255, 255]) } else { image::Rgba([255, 0, 0, 255]) });
    let picture = gpui_kit::RenderImage::new([image::Frame::new(pixels)]);
    let key = RenderImageParams { image_id: picture.id, frame_index: 0 };
    let bytes = picture.as_bytes(0).expect("the pixels");
    let tile = renderer
        .sprite_atlas()
        .get_or_insert_with(key.into(), &mut || Ok(Some((picture.size(0), std::borrow::Cow::Borrowed(bytes)))))
        .expect("the atlas")
        .expect("a tile");
    let bounds = Bounds { origin: point(ScaledPixels(8.0), ScaledPixels(8.0)), size: size(ScaledPixels(40.0), ScaledPixels(40.0)) };
    let mut scene = Scene::default();
    scene.insert_primitive(PolychromeSprite {
        order: 0,
        flip: 0,
        grayscale: false.into(),
        opacity: 1.0,
        rotation: 0.0,
        rotation_pad: 0,
        uv_left: 0.25,
        uv_top: 0.25,
        uv_width: 0.5,
        uv_height: 0.5,
        color_kind: 0,
        color_params: [0.0; 16],
        shape_handle: 0,
        shape_start: 0,
        shape_count: 0,
        soft_shift: 0.0,
        soft_sigma: 0.0,
        bounds,
        content_mask: ContentMask { bounds },
        corner_radii: Corners::default(),
        tile,
    });
    scene.finish();
    let drawn = renderer.render_scene_to_image(&scene, size(DevicePixels(64), DevicePixels(64))).expect("drawing");
    let reds = drawn.enumerate_pixels().filter(|(_, _, p)| p.0 == [255, 0, 0, 255]).count();
    assert_eq!(reds, 1600, "the corner is {:?}", drawn.get_pixel(8, 8));
}
