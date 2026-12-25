// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #465 (design: `tasks/doc/test-design/issue-465.md`): a new presentation whose slide master (a layout) has a JPEG put on it in the
//! master view ended the app when the slide was zoomed in with a pinch on the trackpad (macOS, 0.8.12). Zooming out, zooming in with a pinch after the
//! status bar's slider, and a shape or an SVG instead of the JPEG did not.
//!
//! Every test here runs the steps of the report (new file, master view, a picture on the layout or the master, the master view closed) and then zooms;
//! what it asks: no panic, the zoom gets where it was asked, the picture is drawn at the new zoom, and nothing of the file changes.
//!
//! - `all()`: every test: each passes before the fix in the headless drawing (Windows); the crash is seen on a Mac (T17, `tasks/doc/requests/issue-465-os-check.md`).

use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::xlsx::ext::*;
use crate::shell::editor::{MAX_ZOOM, MIN_ZOOM};
use crate::shell::scenario::{Scenario, button_probe};
use gpui_kit::{Modifiers, MouseMoveEvent, PlatformInput, ScrollDelta, ScrollWheelEvent, point, px};
use ibis_doc_model::{MediaFormat, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue465_t01_pinch_in_from_fit_with_a_jpeg_on_the_layout", t01_report_steps as fn()),
        ("shell::issue465_t02_pinch_in_with_a_jpeg_on_the_slide_master", t02_on_the_master),
        ("shell::issue465_t03_pinch_in_with_a_jpeg_on_the_slide_itself", t03_on_the_slide),
        ("shell::issue465_t04_every_size_of_jpeg_on_the_layout", t04_sizes),
        ("shell::issue465_t05_grey_cmyk_and_low_quality_jpegs", t05_kinds),
        ("shell::issue465_t06_png_svg_and_a_shape_on_the_layout", t06_not_jpeg),
        ("shell::issue465_t07_every_way_to_zoom_in_from_fit", t07_entries),
        ("shell::issue465_t08_the_slider_first_then_a_pinch", t08_slider_first),
        ("shell::issue465_t09_pinch_out_and_back_in", t09_out_and_in),
        ("shell::issue465_t10_saved_and_opened_again", t10_reopened),
        ("shell::issue465_t11_the_file_is_not_changed_by_zooming", t11_untouched),
        ("shell::issue465_t12_edges_of_the_pinch", t12_edges),
        ("shell::issue465_t13_the_picture_memory_stays_in_its_limit", t13_memory),
        ("shell::issue465_t14_pinch_in_the_master_view_itself", t14_in_the_master_view),
        ("shell::issue465_t15_the_second_slide_and_the_slide_show", t15_second_slide_and_show),
        ("shell::issue465_t16_a_big_jpeg_on_the_document_and_sheet_screens", t16_other_screens),
    ]
}

// #465: Windows の画面なしの描画では、直す前（main 0955310b06）も全部通る（設計書の 4 節）。落ちるのは macOS の実機（T17）。
// 実装する担当は、実機の落ち方（クラッシュの記録）が分かったら、その層で直す前に落ちる試験をここに足す。
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![]
}

// ----- Pictures -----

/// The colour of the pictures: a green that nothing else of the window has.
const GREEN: [u8; 3] = [40, 170, 80];

/// Noise that keeps a JPEG from compressing to almost nothing (the report thought the file's size may matter).
fn noise(x: u32, y: u32) -> i16 {
    let h = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503).rotate_left(7);
    ((h >> 13) % 9) as i16 - 4
}

fn channel(base: u8, x: u32, y: u32) -> u8 {
    (base as i16 + noise(x, y)).clamp(0, 255) as u8
}

/// A baseline RGB JPEG of `w` x `h` in `GREEN` with noise, at `quality`.
fn jpeg(w: u32, h: u32, quality: u8) -> Vec<u8> {
    let image = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([channel(GREEN[0], x, y), channel(GREEN[1], x, y), channel(GREEN[2], x, y)]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&image).expect("a JPEG");
    out
}

/// A one-channel (grey) JPEG.
fn grey_jpeg(w: u32, h: u32) -> Vec<u8> {
    let image = image::GrayImage::from_fn(w, h, |x, y| image::Luma([channel(120, x, y)]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&image).expect("a JPEG");
    out
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([channel(GREEN[0], x, y), channel(GREEN[1], x, y), channel(GREEN[2], x, y), 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

fn svg() -> Vec<u8> {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1600\" height=\"1200\" viewBox=\"0 0 1600 1200\"><rect width=\"1600\" height=\"1200\" fill=\"rgb({},{},{})\"/></svg>",
        GREEN[0], GREEN[1], GREEN[2]
    )
    .into_bytes()
}

fn fixture(name: &str) -> Vec<u8> {
    let path = crate::shell::scenario::repo_root().join("test/editing").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A phone's photo: 4032 x 3024 (12 million pixels), the size a JPEG put on a slide most often has.
fn photo() -> Vec<u8> {
    jpeg(4032, 3024, 90)
}

// ----- The steps of the report -----

/// Where on the master the picture goes.
#[derive(Clone, Copy, Debug)]
enum Page {
    /// The layout the slide follows (the page the master view opens on).
    Layout,
    /// The slide master (the first page).
    Master,
}

/// ファイル > 新規作成 of a presentation, as the app does it (the blank package opened as a file: the master view needs that).
fn new_presentation() -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.has_document && e.is_presentation()), "a new presentation");
    // A new file opens at the zoom last used (#237); the report's file was fitted. An earlier scenario's zoom is not this one's start.
    if s.with(|e, _| e.zoom.is_some()) {
        s.update(|e, w, cx| e.set_zoom(None, w, cx));
        s.settle();
    }
    s
}

/// The report's steps 2 to 4: the master view opened, `data` (named `name`) put on `page`, the master view closed. The slide is fitted (the zoom a new file opens at).
fn picture_on_master(s: &mut Scenario, page: Page, name: &str, data: Vec<u8>) {
    s.menu("pptx.master-view");
    assert!(s.with(|e, _| e.is_master_view()), "the master view opens on a new presentation");
    if let Page::Master = page {
        s.update(|e, w, cx| e.focus_master_grid(w, cx));
        s.key("home");
        assert_eq!(s.with(|e, _| e.master_view_grid()).map(|g| g.0), Some(0), "the slide master is shown");
    }
    let name = name.to_string();
    s.update(move |e, _, cx| e.insert_picture(&name, data, cx)).expect("the picture is put on the master page");
    s.settle();
    s.update(|e, w, cx| e.close_master_view(w, cx));
    s.settle();
    assert!(!s.with(|e, _| e.is_master_view()), "the master view is closed");
    assert!(pictures_behind(s) >= 1, "the slide shows the master's picture behind it ({page:?})");
    // The report's state: nothing is done between closing the master view and the pinch (no zoom set here: the slider set first is the report's
    // way that did not end the app, T08). The new file was fitted (`new_presentation`) and closing the master view keeps that.
    assert!(s.with(|e, _| e.zoom.is_none()), "the slide is still fitted after the master view ({:?})", s.with(|e, _| e.zoom));
}

/// The pictures of the slide's layout and master (what the slide draws behind its own shapes).
fn pictures_behind(s: &mut Scenario) -> usize {
    s.with(|e, _| e.slide().backdrop.iter().filter(|sh| matches!(sh.kind, ShapeKind::Picture(_))).count())
}

fn ws_center(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace bounds");
        (f32::from(ws.origin.x + ws.size.width / 2.0), f32::from(ws.origin.y + ws.size.height / 2.0))
    })
}

fn zoom(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.current_zoom())
}

/// A trackpad's pinch: `steps` events of `delta` each at `at`, a frame drawn after each (as the window does), the zoom checked to move the right
/// way after each one until it is at its limit.
fn pinch_steps(s: &mut Scenario, at: (f32, f32), delta: f32, steps: usize, what: &str) {
    for i in 0..steps {
        let before = zoom(s);
        s.pinch(at, delta);
        let after = zoom(s);
        assert!(after.is_finite(), "{what}: step {i}: the zoom is a number ({after})");
        if delta > 0.0 {
            assert!(after > before || (before - MAX_ZOOM).abs() < 1e-4, "{what}: step {i}: a pinch out zooms in ({before} -> {after})");
        } else {
            assert!(after < before || (before - MIN_ZOOM).abs() < 1e-4, "{what}: step {i}: a pinch in zooms out ({before} -> {after})");
        }
    }
}

/// From the fitted slide to the largest zoom by a pinch out as a trackpad sends it (5 % at a time), at the middle of the workspace.
fn pinch_to_max(s: &mut Scenario, what: &str) {
    let at = ws_center(s);
    pinch_steps(s, at, 0.05, 80, what);
    assert!((zoom(s) - MAX_ZOOM).abs() < 1e-4, "{what}: the pinch reaches the largest zoom ({})", zoom(s));
}

/// The window's pixels once the pictures are decoded at the zoom shown.
fn shown(s: &mut Scenario) -> (u32, Vec<u8>) {
    for _ in 0..12 {
        s.wait(100);
        s.settle();
    }
    s.picture()
}

/// How many pixels of the middle quarter of the workspace are the pictures' green.
fn green_in_the_middle(s: &mut Scenario) -> (usize, usize) {
    let (width, pixels) = shown(s);
    // The screenshot is in device pixels (the test platform draws at 2 unless a test sets another scale): its width over the window's.
    let window_width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let scale = width as f32 / window_width;
    let (l, t, r, b) = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace bounds");
        let f = |p: gpui_kit::Pixels| (f32::from(p) * scale) as u32;
        (f(ws.origin.x + ws.size.width * 0.375), f(ws.origin.y + ws.size.height * 0.375), f(ws.origin.x + ws.size.width * 0.625), f(ws.origin.y + ws.size.height * 0.625))
    });
    let height = pixels.len() as u32 / 4 / width.max(1);
    let (mut green, mut all) = (0, 0);
    for y in t..b.min(height) {
        for x in l..r.min(width) {
            let i = ((y * width + x) * 4) as usize;
            all += 1;
            if pixels[i..i + 3].iter().zip(GREEN).all(|(a, g)| a.abs_diff(g) <= 24) {
                green += 1;
            }
        }
    }
    (green, all)
}

/// The picture covers the middle of the workspace at the zoom shown (it covers the middle of the slide, which the pinch at the middle keeps there).
/// At least half of the middle is its green: a grey stand-in (a picture not decoded) or nothing drawn leaves almost none; what is not green is the
/// new slide's placeholders over it (their dashed frames and prompt texts, which at a low zoom fall in the middle).
fn assert_picture_drawn(s: &mut Scenario, what: &str) {
    let (green, all) = green_in_the_middle(s);
    assert!(all > 0 && green * 2 >= all, "{what}: the picture is drawn in the middle of the workspace at {:.0} % ({green} of {all} pixels green)", zoom(s) * 100.0);
}

/// The wheel with the zoom modifier as a trackpad sends it (pixels, not notches): Windows' precision touchpad sends a pinch so.
fn wheel_zoom_pixels(s: &mut Scenario, (x, y): (f32, f32), dy: f32) {
    let position = point(px(x), px(y));
    let modifiers = if cfg!(target_os = "macos") { Modifiers { platform: true, control: true, ..Default::default() } } else { Modifiers { control: true, ..Default::default() } };
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, ..Default::default() }),
        PlatformInput::ScrollWheel(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(dy))), modifiers, ..Default::default() }),
    ]);
}

// ----- The tests -----

/// T01 (R1): the report's steps as they are: a new presentation, a JPEG (a phone's photo) on the layout, the master view closed, the slide fitted,
/// pinched out to the largest zoom. The app does not end, the zoom gets there, and the picture is drawn there.
fn t01_report_steps() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    pinch_to_max(&mut s, "T01");
    assert_picture_drawn(&mut s, "T01");
}

/// T02 (R2): the same with the JPEG on the slide master (every layout shows it).
fn t02_on_the_master() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Master, "photo.jpg", photo());
    pinch_to_max(&mut s, "T02");
    assert_picture_drawn(&mut s, "T02");
}

/// T03 (R2): the JPEG put on the slide itself (not in the master view), then the same pinch.
fn t03_on_the_slide() {
    let mut s = new_presentation();
    s.update(|e, _, cx| e.insert_picture("photo.jpg", photo(), cx)).expect("a picture on the slide");
    s.key("escape");
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T03");
    assert_picture_drawn(&mut s, "T03");
}

/// T04 (R3): JPEGs of every kind of size on the layout: tiny (the 80 x 160 fixture), smaller than the slide at 400 %, sizes that are not multiples of
/// 8, 24 million pixels, a panorama and a tall one.
fn t04_sizes() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("80x160 (fixture)", fixture("picture-80x160.jpg")),
        ("640x480", jpeg(640, 480, 90)),
        ("1001x777", jpeg(1001, 777, 90)),
        ("1600x1200", jpeg(1600, 1200, 90)),
        ("6000x4000", jpeg(6000, 4000, 90)),
        ("8000x400", jpeg(8000, 400, 90)),
        ("400x8000", jpeg(400, 8000, 90)),
    ];
    for (what, data) in cases {
        let mut s = new_presentation();
        picture_on_master(&mut s, Page::Layout, "p.jpg", data);
        pinch_to_max(&mut s, &format!("T04 {what}"));
        // The panorama and the tall one do not cover the middle quarter; the others do.
        if !what.starts_with("8000x400") && !what.starts_with("400x8000") && !what.starts_with("80x160") {
            assert_picture_drawn(&mut s, &format!("T04 {what}"));
        } else {
            let _ = shown(&mut s);
        }
    }
}

/// T05 (R3): JPEGs of other kinds: one channel (grey), CMYK (the #450 fixture, 1600 x 1200 four inks), a heavily compressed one (quality 20)
/// and an uncompressed-looking one (quality 100).
fn t05_kinds() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("grey", grey_jpeg(3000, 2000)),
        ("cmyk", fixture("cmyk-450-large.jpg")),
        ("quality 20", jpeg(4032, 3024, 20)),
        ("quality 100", jpeg(4032, 3024, 100)),
    ];
    for (what, data) in cases {
        let mut s = new_presentation();
        picture_on_master(&mut s, Page::Layout, "p.jpg", data);
        pinch_to_max(&mut s, &format!("T05 {what}"));
        let _ = shown(&mut s);
        if what.starts_with("quality") {
            assert_picture_drawn(&mut s, &format!("T05 {what}"));
        }
    }
}

/// T06 (R4, the report's 補足): what did not end the app must keep working: a big PNG, an SVG, and a shape on the layout.
fn t06_not_jpeg() {
    for (what, name, data) in [("png", "p.png", png(4032, 3024)), ("svg", "p.svg", svg())] {
        let mut s = new_presentation();
        picture_on_master(&mut s, Page::Layout, name, data);
        pinch_to_max(&mut s, &format!("T06 {what}"));
        assert_picture_drawn(&mut s, &format!("T06 {what}"));
    }
    // A shape on the layout (made in the master view by the insert command of the shapes).
    let mut s = new_presentation();
    s.menu("pptx.master-view");
    s.update(|e, _, cx| {
        let auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, ibis_doc_model::Fill::Solid(ibis_doc_model::Color::BLACK), None);
        let shape = ibis_doc_model::Shape::new(e.document.ids().new_shape_id(), ibis_doc_model::EmuRect::new(500_000, 500_000, 6_000_000, 4_000_000), ShapeKind::Auto(auto));
        e.insert_shape(shape, cx);
    });
    s.settle();
    s.update(|e, w, cx| e.close_master_view(w, cx));
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T06 shape");
    let _ = shown(&mut s);
}

/// T07 (R5): every other way to zoom in from the fitted slide with the photo on the layout: the wheel with the zoom key in notches and as a trackpad
/// sends it, the menu's 拡大 step by step, 400 % from the menu, the shortcut, the status bar's slider (its change) and + button.
fn t07_entries() {
    type Way = (&'static str, fn(&mut Scenario));
    let ways: [Way; 7] = [
        ("ctrl+wheel notches", |s| {
            let at = ws_center(s);
            for _ in 0..30 {
                s.wheel_zoom_lines(at, 1.0);
            }
        }),
        ("ctrl+wheel pixels", |s| {
            let at = ws_center(s);
            for _ in 0..80 {
                wheel_zoom_pixels(s, at, 8.0);
            }
        }),
        ("menu zoom in", |s| {
            for _ in 0..20 {
                s.menu("view.zoom-in");
            }
        }),
        ("menu 400", |s| s.menu("view.zoom-400")),
        ("shortcut", |s| {
            for _ in 0..20 {
                s.key(if cfg!(target_os = "macos") { "cmd-=" } else { "ctrl-=" });
            }
        }),
        ("slider", |s| {
            // The slider's change event sets the zoom so (`zoom_slider`'s subscription); in small steps as a drag sends them.
            let mut z = s.with(|e, _| e.current_zoom());
            while z < MAX_ZOOM {
                z = (z * 1.05).min(MAX_ZOOM);
                s.update(move |e, w, cx| e.set_zoom(Some(z), w, cx));
            }
        }),
        ("status +", |s| {
            let _probe = button_probe::Probe::new();
            s.settle();
            for _ in 0..20 {
                let plus = button_probe::bounds("status-zoom-in").expect("the status bar's + button");
                s.click((f32::from(plus.origin.x + plus.size.width * 0.5), f32::from(plus.origin.y + plus.size.height * 0.5)));
            }
        }),
    ];
    for (what, way) in ways {
        let mut s = new_presentation();
        picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
        way(&mut s);
        s.settle();
        assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-3, "T07 {what}: the largest zoom ({})", zoom(&mut s));
        assert_picture_drawn(&mut s, &format!("T07 {what}"));
    }
}

/// T08 (R4, the report's 補足): the slider moved first (the zoom is a number, not "fit"), then the pinch: this did not end the app and must not.
fn t08_slider_first() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    s.update(|e, w, cx| e.set_zoom(Some(0.8), w, cx));
    s.settle();
    pinch_to_max(&mut s, "T08");
    assert_picture_drawn(&mut s, "T08");
}

/// T09 (R4, R6): a pinch in from the fitted slide to the smallest zoom (the report's 補足: it did not end the app), then out to the largest, then in and
/// out again around the fit.
fn t09_out_and_in() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    let at = ws_center(&mut s);
    pinch_steps(&mut s, at, -0.05, 80, "T09 out");
    assert!((zoom(&mut s) - MIN_ZOOM).abs() < 1e-4, "T09: the smallest zoom ({})", zoom(&mut s));
    let _ = shown(&mut s);
    pinch_steps(&mut s, at, 0.05, 120, "T09 in");
    assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-4, "T09: the largest zoom ({})", zoom(&mut s));
    assert_picture_drawn(&mut s, "T09 in");
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    for delta in [0.3, -0.2, 0.5, -0.4, 0.8, -0.1] {
        s.pinch(at, delta);
    }
    assert_picture_drawn(&mut s, "T09 back and forth");
}

/// T10 (R7): the presentation saved and opened again (the picture now read from the file's layout part), fitted, pinched to the largest zoom.
fn t10_reopened() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    let path = s.save_as("issue465-t10.pptx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 800.);
    assert!(pictures_behind(&mut s) >= 1, "T10: the reopened slide shows the layout's picture");
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T10");
    assert_picture_drawn(&mut s, "T10");
}

/// T11 (R8, 触っていない設定): zooming changes nothing of the file: not marked changed, no undo step, the slide shown, the slides, the layout's picture
/// (its frame and its bytes) all as before; the file saved after the zoom has the JPEG as it was put in.
fn t11_untouched() {
    let mut s = new_presentation();
    let data = photo();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", data.clone());
    let snapshot = |s: &mut Scenario| {
        s.with(|e, _| {
            let p = e.presentation();
            let pictures: Vec<_> = e.slide().backdrop.iter().filter_map(|sh| match &sh.kind { ShapeKind::Picture(pic) => Some((sh.frame, pic.media)), _ => None }).collect();
            (e.is_dirty(), e.document.undo_len(), e.slide().id, p.slides.len(), p.layouts.len(), pictures)
        })
    };
    let before = snapshot(&mut s);
    pinch_to_max(&mut s, "T11");
    let at = ws_center(&mut s);
    pinch_steps(&mut s, at, -0.05, 40, "T11 back");
    assert_eq!(snapshot(&mut s), before, "T11: the zoom changed nothing of the file");
    let path = s.save_as("issue465-t11.pptx");
    let saved = std::fs::read(&path).expect("the saved file");
    let opened = ibis_formats::open(saved).expect("the saved file opens");
    let jpegs: Vec<_> = opened.presentation.media.iter().filter(|m| m.format == MediaFormat::Jpeg).collect();
    assert!(jpegs.iter().any(|m| *m.data == *data), "T11: the saved file has the JPEG as it was put in ({} JPEGs)", jpegs.len());
}

/// T12 (R9, 端の場合): one pinch far past the largest zoom from the fit, 300 tiny steps, pinches at the largest zoom, a pinch at a corner of the
/// workspace, and a small window (640 x 480).
fn t12_edges() {
    // One big pinch from the fit.
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    let at = ws_center(&mut s);
    s.pinch(at, 10.0);
    assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-4, "T12 big: the largest zoom ({})", zoom(&mut s));
    assert_picture_drawn(&mut s, "T12 big");
    // At the largest zoom, more pinches out change nothing and end nothing.
    pinch_steps(&mut s, at, 0.05, 20, "T12 at the limit");
    drop(s);
    // Tiny steps (a slow pinch) from the fit.
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    let at = ws_center(&mut s);
    pinch_steps(&mut s, at, 0.005, 300, "T12 tiny");
    assert!(zoom(&mut s) > 1.0, "T12 tiny: zoomed in ({})", zoom(&mut s));
    let _ = shown(&mut s);
    drop(s);
    // At a corner of the workspace (the picture's edge goes past the window).
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    let corner = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace bounds");
        (f32::from(ws.origin.x) + 4.0, f32::from(ws.origin.y) + 4.0)
    });
    pinch_steps(&mut s, corner, 0.05, 80, "T12 corner");
    let _ = shown(&mut s);
    drop(s);
    // A small window.
    let mut s = new_presentation();
    s.size(640., 480.);
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    pinch_to_max(&mut s, "T12 small window");
    assert_picture_drawn(&mut s, "T12 small window");
}

/// T13 (R10): the pinch makes a picture for many zooms; the pictures kept stay within the picture memory's limit (the app must not run out of memory on
/// a phone's photo, 24 million pixels here), after each step of the pinch.
fn t13_memory() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", jpeg(6000, 4000, 90));
    let at = ws_center(&mut s);
    let limit = ibis_office_base::picture_cache::limit();
    let mut most = 0;
    for i in 0..80 {
        s.pinch(at, 0.05);
        s.wait(50);
        s.settle();
        let held = ibis_office_base::picture_cache::total_bytes();
        most = most.max(held);
        assert!(held <= limit, "T13: step {i} at {:.0} %: the pictures kept ({held} bytes) are within the limit ({limit})", zoom(&mut s) * 100.0);
    }
    assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-4);
    assert_picture_drawn(&mut s, "T13");
    eprintln!("T13: the most kept {most} of {limit} bytes");
}

/// T14 (R11): in the master view itself, the layout with the photo shown, the pinch to the largest zoom and back; then closed and pinched again.
fn t14_in_the_master_view() {
    let mut s = new_presentation();
    s.menu("pptx.master-view");
    assert!(s.with(|e, _| e.is_master_view()));
    s.update(|e, _, cx| e.insert_picture("photo.jpg", photo(), cx)).expect("a picture on the layout");
    s.key("escape");
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T14 in the master view");
    assert_picture_drawn(&mut s, "T14 in the master view");
    let at = ws_center(&mut s);
    pinch_steps(&mut s, at, -0.05, 40, "T14 back");
    s.update(|e, w, cx| e.close_master_view(w, cx));
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T14 after the master view");
    assert_picture_drawn(&mut s, "T14 after the master view");
}

/// T15 (R12): a second slide made after the picture was put on the layout (it follows the same layout) is pinched; then the slide show is started
/// and ended at the largest zoom.
fn t15_second_slide_and_show() {
    let mut s = new_presentation();
    picture_on_master(&mut s, Page::Layout, "photo.jpg", photo());
    s.update(|e, w, cx| e.add_slide(w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.slide().id)), Some(1), "T15: the second slide is shown");
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    pinch_to_max(&mut s, "T15 second slide");
    let _ = shown(&mut s);
    s.key("f5");
    s.settle();
    let _ = shown(&mut s);
    s.key("escape");
    s.settle();
    assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-3, "T15: the zoom stays after the slide show ({})", zoom(&mut s));
    let _ = shown(&mut s);
}

/// T16 (R13, 共通部品): the pictures of the document and sheet screens are drawn by the same picture code: a phone's photo in a document and on a sheet,
/// pinched from their opening zoom to the largest.
fn t16_other_screens() {
    for kind in [Kind::Document, Kind::Workbook] {
        let mut s = Scenario::start_view();
        s.size(1200., 800.);
        s.update(move |e, w, cx| e.new_file(kind, w, cx));
        s.settle();
        let data = photo();
        match kind {
            Kind::Document => s.update(move |e, _, cx| e.doc_insert_picture(data, MediaFormat::Jpeg, cx)),
            _ => {
                s.update(move |e, _, cx| e.insert_sheet_picture("photo.jpg", data, cx)).expect("a picture on the sheet");
            }
        }
        s.key("escape");
        s.settle();
        let at = ws_center(&mut s);
        pinch_steps(&mut s, at, 0.05, 80, &format!("T16 {kind:?}"));
        assert!((zoom(&mut s) - MAX_ZOOM).abs() < 1e-4, "T16 {kind:?}: the largest zoom ({})", zoom(&mut s));
        let _ = shown(&mut s);
    }
}
