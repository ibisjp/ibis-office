// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a new document window opens when another is in front (GitHub issue #353): a little right of and below the window in front, as Word does, and again and again down a staircase.
//! Word for Windows (measured 2026-12-01, `tasks/doc/test-design/issue-353-word-values.md`): each new window is the front window's size, `SM_CYCAPTION` (23 pixels at 96 dpi) right and down
//! from it, from the window in front (not the last one made); when the next window's bottom (or right edge) would pass the work area it opens at the work area's top left and goes on from there;
//! when the window in front is maximised the new one is maximised too. A file opened (Word's `Documents.Open`) is not moved by it.

/// A window's `(x, y, width, height)` in logical pixels.
pub(crate) type Rect = (f32, f32, f32, f32);

/// How the window in front is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaseState {
    Windowed,
    Maximized,
    Fullscreen,
}

/// Where and how the new window opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Placement {
    Windowed(Rect),
    Maximized(Rect),
    Fullscreen(Rect),
}

/// The new window's place from the window in front (`base`, shown as `state`), on the display whose usable area is `work`, `step` logical pixels right and down.
/// A maximised or full screen window in front gives a window shown the same way at the same place, and is not moved.
pub(crate) fn cascaded(base: Rect, state: BaseState, work: Rect, step: f32) -> Placement {
    match state {
        BaseState::Maximized => return Placement::Maximized(base),
        BaseState::Fullscreen => return Placement::Fullscreen(base),
        BaseState::Windowed => {}
    }
    let (x, y, w, h) = base;
    let (wx, wy, ww, wh) = work;
    // As large as the window in front, as far as the display holds it.
    let fitted = crate::app::fit_to_display((x, y, w, h), work);
    let (w, h) = (fitted.2, fitted.3);
    let (nx, ny) = (x + step, y + step);
    let past = nx + w > wx + ww + 0.5 || ny + h > wy + wh + 0.5 || nx < wx || ny < wy;
    let (nx, ny) = if past { (wx, wy) } else { (nx, ny) };
    Placement::Windowed(crate::app::fit_to_display((nx, ny, w, h), work))
}

/// How a new document window is placed from the window in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cascade {
    /// A step right of and below the window in front (`cascaded`): Word for Windows.
    Staircase,
    /// The whole work area, whatever the window in front is: Word for Mac. Measured 2026-12-01 11:02 on a Mac (macOS 26.7.3, 1920 x 1080 display) with Microsoft Word for Mac 16.115.2 (build 26112215): Word was driven
    /// with ⌘N sent by IbisOfficeWatch (`--do`) and each window's `bounds` read by Word's own AppleScript. Fourteen ⌘N in a row gave fourteen windows, all (0, 30, 1920, 1018) (left, top, right, bottom): no step, no wrap.
    /// With the window in front moved by AppleScript to (200,150,1000,750), (0,30,800,630), (700,300,1500,900) and (100,60,1100,760) the next window was (0, 30, 1920, 1018) every time: the size and place of the window in
    /// front are not carried over. (A window dragged by hand was not measured; `tasks/doc/requests/2026-12-01-353-mac-word.md`.)
    FillWorkArea,
}

/// The way a new window is placed on this OS: Word's on Windows (measured on Windows, `tasks/doc/test-design/issue-353-word-values.md`) and Linux (not measured: the same), Word for Mac's on macOS.
pub(crate) fn cascade_style() -> Cascade {
    if cfg!(target_os = "macos") { Cascade::FillWorkArea } else { Cascade::Staircase }
}

/// The new window's place by `style`: `cascaded` for the staircase; for `FillWorkArea` the whole work area `work` (a maximised or full screen window in front still gives one shown the same way).
pub(crate) fn placed(style: Cascade, base: Rect, state: BaseState, work: Rect, step: f32) -> Placement {
    match style {
        Cascade::Staircase => cascaded(base, state, work, step),
        Cascade::FillWorkArea => match state {
            BaseState::Maximized => Placement::Maximized(base),
            BaseState::Fullscreen => Placement::Fullscreen(base),
            BaseState::Windowed => Placement::Windowed(work),
        },
    }
}

/// The step in logical pixels: the height of a window's title bar, which is what Word steps by. On Windows it is the system's `SM_CYCAPTION` for the display's dpi, as logical pixels
/// (23 at 96 dpi: 29 physical pixels at 125 %, 34 at 150 %, 46 at 200 %, which is 23 pixels of the window as it is laid out); on Linux the same 23 (not measured); on macOS 0: Word for Mac does not step (`Cascade::FillWorkArea`).
pub fn step_logical(scale_factor: f32) -> f32 {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
        use windows::Win32::UI::WindowsAndMessaging::SM_CYCAPTION;
        if scale_factor > 0.0 {
            let dpi = (96.0 * scale_factor).round() as u32;
            // SAFETY: a plain query of a system metric.
            let physical = unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, dpi) };
            if physical > 0 {
                return (physical as f32 / scale_factor).round();
            }
        }
    }
    let _ = scale_factor;
    if cfg!(target_os = "macos") { 0.0 } else { 23.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = (0.0, 0.0, 1920.0, 1032.0);
    const STEP: f32 = 23.0;

    fn windowed(p: Placement) -> Rect {
        match p {
            Placement::Windowed(r) => r,
            other => panic!("{other:?}"),
        }
    }

    /// T02 (Word's staircase, measured): 933 x 667 from (133, 107): each next window 23 pixels right and down, the same size.
    #[test]
    fn each_window_is_one_step_right_and_down_in_the_size_of_the_one_in_front() {
        let mut at: Rect = (133.0, 107.0, 933.0, 667.0);
        for n in 1..=11 {
            at = windowed(cascaded(at, BaseState::Windowed, WORK, STEP));
            assert_eq!(at, (133.0 + 23.0 * n as f32, 107.0 + 23.0 * n as f32, 933.0, 667.0), "window {n}");
        }
    }

    /// T04 (Word, measured): (386, 360) is followed by the work area's top left, since (409, 383) would pass the bottom (383 + 667 = 1050 over 1032); from there on the steps go on, and wrap again.
    #[test]
    fn the_next_window_that_passes_the_work_area_opens_at_its_top_left() {
        let mut at: Rect = (386.0, 360.0, 933.0, 667.0);
        at = windowed(cascaded(at, BaseState::Windowed, WORK, STEP));
        assert_eq!(at, (0.0, 0.0, 933.0, 667.0));
        for n in 1..=15 {
            at = windowed(cascaded(at, BaseState::Windowed, WORK, STEP));
            assert_eq!((at.0, at.1), (23.0 * n as f32, 23.0 * n as f32));
        }
        // 345 + 667 = 1012 fits, the next (368 + 667 = 1035) does not.
        let at = windowed(cascaded((345.0, 345.0, 933.0, 667.0), BaseState::Windowed, WORK, STEP));
        assert_eq!((at.0, at.1), (0.0, 0.0));
    }

    /// The right edge goes the same way as the bottom.
    #[test]
    fn the_right_edge_wraps_too() {
        let at = windowed(cascaded((1000.0, 100.0, 900.0, 400.0), BaseState::Windowed, WORK, STEP));
        assert_eq!((at.0, at.1), (0.0, 0.0));
    }

    /// T06 (Word, measured): a maximised or full screen window in front gives a window shown the same way, at the same place.
    #[test]
    fn a_maximised_window_in_front_gives_a_maximised_one() {
        let base = (-8.0, -8.0, 1936.0, 1048.0);
        assert_eq!(cascaded(base, BaseState::Maximized, WORK, STEP), Placement::Maximized(base));
        assert_eq!(cascaded(base, BaseState::Fullscreen, WORK, STEP), Placement::Fullscreen(base));
    }

    /// T05: a window larger than the work area is made to fit; a work area that does not start at the origin (a menu bar above, a Dock at the left) is kept to; a tiny screen does not break it.
    #[test]
    fn odd_work_areas_and_windows_stay_on_the_screen() {
        // Larger than the display: as large as the display, at its top left.
        assert_eq!(windowed(cascaded((10.0, 10.0, 4000.0, 3000.0), BaseState::Windowed, WORK, STEP)), (0.0, 0.0, 1920.0, 1032.0));
        // A menu bar of 25 above, a Dock of 48 at the left.
        let work = (48.0, 25.0, 1872.0, 1007.0);
        let at = windowed(cascaded((60.0, 40.0, 800.0, 600.0), BaseState::Windowed, work, STEP));
        assert_eq!(at, (83.0, 63.0, 800.0, 600.0));
        let wrapped = windowed(cascaded((60.0, 430.0, 800.0, 600.0), BaseState::Windowed, work, STEP));
        assert_eq!((wrapped.0, wrapped.1), (48.0, 25.0));
        // 320 x 240: the window is no smaller than a usable window, the display is smaller still: it is not outside the display.
        let small = windowed(cascaded((0.0, 0.0, 800.0, 600.0), BaseState::Windowed, (0.0, 0.0, 320.0, 240.0), STEP));
        assert!(small.0 >= 0.0 && small.1 >= 0.0 && small.2 <= 320.0 && small.3 <= 240.0, "{small:?}");
        // A window that started outside the display (a monitor taken away) comes back in.
        let back = windowed(cascaded((5000.0, 4000.0, 900.0, 600.0), BaseState::Windowed, WORK, STEP));
        assert!(back.0 >= 0.0 && back.1 >= 0.0 && back.0 + back.2 <= 1920.0 && back.1 + back.3 <= 1032.0, "{back:?}");
    }

    /// T3: Windows and Linux keep the staircase (`cascaded`, 23 pixels and the wrap); only macOS fills the work area.
    #[test]
    fn only_macos_fills_the_work_area() {
        assert_eq!(cascade_style(), if cfg!(target_os = "macos") { Cascade::FillWorkArea } else { Cascade::Staircase });
        let base: Rect = (133.0, 107.0, 933.0, 667.0);
        assert_eq!(placed(Cascade::Staircase, base, BaseState::Windowed, WORK, STEP), cascaded(base, BaseState::Windowed, WORK, STEP));
        assert_eq!(placed(Cascade::Staircase, (386.0, 360.0, 933.0, 667.0), BaseState::Windowed, WORK, STEP), Placement::Windowed((0.0, 0.0, 933.0, 667.0)));
    }

    /// T1, T2 (as a calculation): Word for Mac's new window is the whole work area, wherever and however large the window in front is; a maximised one in front still gives a maximised one.
    #[test]
    fn the_work_area_is_the_new_window_on_a_mac() {
        let work: Rect = (0.0, 30.0, 1920.0, 988.0);
        for base in [(200.0, 150.0, 800.0, 600.0), (0.0, 30.0, 800.0, 600.0), (700.0, 300.0, 800.0, 600.0), (100.0, 60.0, 1000.0, 700.0), work] {
            assert_eq!(placed(Cascade::FillWorkArea, base, BaseState::Windowed, work, 0.0), Placement::Windowed(work), "{base:?}");
        }
        assert_eq!(placed(Cascade::FillWorkArea, work, BaseState::Maximized, work, 0.0), Placement::Maximized(work));
    }

    /// The step is the title bar's height at the display's dpi, in logical pixels (the same 23 at 96, 120, 144 and 192 dpi: Windows' own caption heights).
    #[cfg(windows)]
    #[test]
    fn the_step_is_the_captions_height_at_each_dpi() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let step = step_logical(scale);
            assert!((step - 23.0).abs() <= 1.0, "{scale}: {step}");
        }
    }
}
