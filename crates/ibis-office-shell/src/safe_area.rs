// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where an Android window's content goes inside the system's bars, and how tall the soft keyboard is, from ONE set of insets
//! (`tasks/doc/test-design/K-android-safe-area-kbd-enter.md`). The activity (`IbisActivity.java`) hands over the raw insets of the window and puts the margins this
//! returns on its native view; the keyboard's height is what covers the view **below those margins** (the keyboard's top edge less the margin the view was given),
//! so the margin the content keeps off the bottom bar and the part of the keyboard the toolbar must clear are never worked out from two different formulas (the
//! toolbar sat half under the keyboard when they were: the margin came from the stable inset, which is 0 on Android 16, and the keyboard's height had the
//! navigation bar taken off it anyway).
//!
//! The safe area of a side is the largest of the system bars (status and navigation bars), the display cutout and the mandatory system gestures (the grip at the
//! bottom of the gesture navigation), as iOS's safe area is: all four sides.

/// How many integers the activity passes: the system bars, the display cutout and the mandatory system gestures (each left, top, right, bottom, in pixels), then the
/// keyboard's top edge's inset (the IME's bottom inset, in pixels).
pub const RAW_LEN: usize = 13;

/// The margins to put on the view (left, top, right, bottom, pixels) and the soft keyboard's height (dp) from the raw insets (`RAW_LEN` pixels, see above) and the
/// screen's density (pixels per dp).
pub fn compute(raw: &[i32; RAW_LEN], density: f32) -> [f32; 5] {
    let side = |i: usize| raw[i].max(raw[4 + i]).max(raw[8 + i]).max(0);
    let margins = [side(0), side(1), side(2), side(3)];
    // The keyboard covers the view from its top edge down; the view stops `margins[3]` above the window's bottom, so that much of the keyboard's height is already
    // below the view.
    let covered = (raw[12] - margins[3]).max(0);
    let density = if density > 0.0 { density } else { 1.0 };
    [margins[0] as f32, margins[1] as f32, margins[2] as f32, margins[3] as f32, covered as f32 / density]
}

ibis_tls::thread_local! {
    static FORCED: std::cell::Cell<Option<[f32; 4]>> = const { std::cell::Cell::new(None) };
    static KEYBOARD_COVER: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// How much of the window's bottom the soft keyboard covers now (K0133 item 10), as the window was last drawn: what a menu or a list may not go under.
pub fn keyboard_cover() -> f32 {
    KEYBOARD_COVER.with(std::cell::Cell::get)
}

/// The window says how much of its bottom the keyboard covers.
pub fn set_keyboard_cover(cover: f32) {
    KEYBOARD_COVER.with(|c| c.set(cover.max(0.0)));
}

/// The bottom of the safe area with the soft keyboard's (K0133 item 10): the view's lower edge is the keyboard's upper edge, so a popup is kept above the keyboard as it is above the
/// gesture bar. The keyboard's height is what covers the view below its own margin (`compute`), so the two add.
pub fn bottom_with_keyboard(area_bottom: f32, keyboard_covered: f32) -> f32 {
    area_bottom + keyboard_covered.max(0.0)
}

/// The safe area of the window (left, top, right, bottom, in the app's pixels): what the root of the window keeps its content in from the edges. Android's window is the whole
/// screen (the activity cannot move the surface it draws to), so the app does it (`gpui_android::safe_area`); on every other system it is nothing (the OS places the window).
pub fn current() -> [f32; 4] {
    if let Some(forced) = FORCED.with(std::cell::Cell::get) {
        return forced;
    }
    #[cfg(target_os = "android")]
    {
        gpui_android::safe_area()
    }
    #[cfg(not(target_os = "android"))]
    {
        [0.0; 4]
    }
}

/// For the scenarios: the window has this safe area until the guard is dropped.
pub struct ForcedSafeArea(());

impl ForcedSafeArea {
    pub fn new(area: [f32; 4]) -> Self {
        FORCED.with(|f| f.set(Some(area)));
        Self(())
    }
}

impl Drop for ForcedSafeArea {
    fn drop(&mut self) {
        FORCED.with(|f| f.set(None));
    }
}

/// The row of the app's layout that is last at the bottom of the window (what the band under the safe area, the home indicator's, is the colour of).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottomRow {
    /// The soft keyboard covers the bottom: the band is not seen.
    Keyboard,
    /// A row with no colour of its own after the bars (the worksheet's formula bar): the window's background.
    Plain,
    /// The toolbar or the menu bar, the app's own colour (`chrome::APP_BG`).
    Bars,
    /// The status bar (the theme's title bar colour).
    Status,
}

/// The colours (0xRRGGBB) of the bands above and below the safe area on iOS (K0058): above, the title row's (`APP_BG`) when there is one, else the window's background; below, the
/// colour of the last row (`BottomRow`). `background` and `status` are the theme's colours of the window and of the status bar.
pub fn edge_colors(title_row: bool, bottom: BottomRow, app_bg: u32, background: u32, status: u32) -> (u32, u32) {
    let top = if title_row { app_bg } else { background };
    let bottom = match bottom {
        BottomRow::Keyboard | BottomRow::Bars => app_bg,
        BottomRow::Plain => background,
        BottomRow::Status => status,
    };
    (top, bottom)
}

/// A side of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// The bands the safe area is painted with (batch 2 item 6): one place that says which sides get a band, how thick and in what colour. The top is the title row's colour (`top`), the bottom the last
/// row's (`bottom`); the left and the right (a landscape phone's notch) are the title row's colour too, between the top and the bottom bands. A side with no margin has no band, so a window with no
/// safe area paints nothing and is laid out as it was. `area` is (left, top, right, bottom) in the app's pixels, as `current` returns it.
pub fn bands(area: [f32; 4], top: u32, bottom: u32) -> Vec<(Side, f32, u32)> {
    [(Side::Top, area[1], top), (Side::Bottom, area[3], bottom), (Side::Left, area[0], top), (Side::Right, area[2], top)].into_iter().filter(|(_, thickness, _)| *thickness > 0.0).collect()
}
