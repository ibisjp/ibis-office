// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0102 (Android): the margins of the safe area (the system bars' and the grip's places, `safe_area::current`) were the window's background; now the band above
//! is the colour of the title row and the band below is the colour of the last row (the status bar's, the toolbar's and the menu bar's, a worksheet's formula bar's:
//! `safe_area::edge_colors`, the same as the iOS bands of K0058). The safe area is forced here (`ForcedSafeArea`), so a Mac draws what Android does; the colours are
//! read from the pixels of the window.
use crate::shell::safe_area::ForcedSafeArea;
use crate::shell::scenario::Scenario;
use gpui_kit::component::ActiveTheme as _;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0102_wide_document_bands_are_title_row_and_status_bar", wide_document),
        ("shell::k0102_narrow_touch_document_bottom_band_is_the_bars_colour", narrow_document),
        ("shell::k0102_narrow_touch_worksheet_bottom_band_is_the_bars_colour", narrow_worksheet),
    ]
}

const TOP: f32 = 40.;
const BOTTOM: f32 = 30.;

fn rgb_of(c: gpui_kit::Hsla) -> u32 {
    let c: gpui_kit::Rgba = c.into();
    ((c.r * 255.0).round() as u32) << 16 | ((c.g * 255.0).round() as u32) << 8 | (c.b * 255.0).round() as u32
}

/// The colour (0xRRGGBB) of the pixel at the window's point (x, y) in points.
fn pixel(s: &mut Scenario, width: f32, x: f32, y: f32) -> u32 {
    let (w, raw) = s.picture();
    let scale = w as f32 / width;
    let (px, py) = ((x * scale) as usize, (y * scale) as usize);
    let i = (py * w as usize + px) * 4;
    (raw[i] as u32) << 16 | (raw[i + 1] as u32) << 8 | raw[i + 2] as u32
}

fn close(a: u32, b: u32) -> bool {
    [16, 8, 0].iter().all(|sh| ((a >> sh) & 255).abs_diff((b >> sh) & 255) <= 2)
}

fn assert_bands(s: &mut Scenario, width: f32, height: f32, top: u32, bottom: u32, what: &str) {
    let got_top = pixel(s, width, width / 2., TOP / 2.);
    let got_bottom = pixel(s, width, width / 2., height - BOTTOM / 2.);
    assert!(close(got_top, top), "{what}: the band above is {top:06x}, drawn {got_top:06x}");
    assert!(close(got_bottom, bottom), "{what}: the band below is {bottom:06x}, drawn {got_bottom:06x}");
}

/// A wide window (no bars at the bottom): above, the title row's colour (the app's); below, the status bar's (the theme's title bar).
fn wide_document() {
    let _area = ForcedSafeArea::new([0., TOP, 0., BOTTOM]);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.settle();
    let (background, status) = s.with(|_, cx| (rgb_of(cx.theme().background), rgb_of(cx.theme().title_bar)));
    assert_ne!(status, background, "the test needs the two colours apart");
    assert_ne!(crate::shell::chrome::APP_BG, background);
    assert_bands(&mut s, 1200., 900., crate::shell::chrome::APP_BG, status, "a wide document");
}

/// A narrow window of a touch device: the bars are at the bottom (K0061), so the band below is the app's colour.
fn narrow_document() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _area = ForcedSafeArea::new([0., TOP, 0., BOTTOM]);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(390., 844.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    assert_bands(&mut s, 390., 844., crate::shell::chrome::APP_BG, crate::shell::chrome::APP_BG, "a narrow touch document");
}

/// A narrow touch window of a worksheet: the toolbar is the last row, as on every screen (K0164 moved the formula bar above the sheet tabs), so the band below is the app's colour.
fn narrow_worksheet() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _area = ForcedSafeArea::new([0., TOP, 0., BOTTOM]);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(390., 844.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    assert_bands(&mut s, 390., 844., crate::shell::chrome::APP_BG, crate::shell::chrome::APP_BG, "a narrow touch worksheet");
}
