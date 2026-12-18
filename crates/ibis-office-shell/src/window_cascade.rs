// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a new document window opens when another is in front (GitHub issue #353): a little right of and below the window in front, as Word does, and again and again down a staircase.
//! Word for Windows (measured 2026-12-01, `tasks/doc/test-design/issue-353-word-values.md`): each new window is the front window's size (ibisOffice takes the size from the settings instead, K0191: the user's decision), `SM_CYCAPTION` (23 pixels at 96 dpi) right and down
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

/// Where and how the new window opens (never fullscreen: K0233 Q2=(a), R9, T11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Placement {
    Windowed(Rect),
    Maximized(Rect),
}

/// The new window's place from the window in front (`base`, shown as `state`), `size` large (the settings' size: K0191, not the front window's), on the display whose usable area is `work`, `step`
/// logical pixels right and down. A maximised or full screen window in front gives a maximised (macOS zoomed) window — never fullscreen (K0233 Q2=(a), R9) — whose place to return to is the front window's origin (not stepped).
pub(crate) fn cascaded(base: Rect, size: (f32, f32), state: BaseState, work: Rect, step: f32) -> Placement {
    let (x, y, _, _) = base;
    let (wx, wy, ww, wh) = work;
    let (w, h) = (size.0, size.1);
    match state {
        BaseState::Maximized | BaseState::Fullscreen => return Placement::Maximized(crate::app::fit_to_display((x, y, w, h), work)),
        BaseState::Windowed => {}
    }
    // As large as asked, as far as the display holds it: the wrap is judged by that size.
    let fitted = crate::app::fit_to_display((x, y, w, h), work);
    let (w, h) = (fitted.2, fitted.3);
    let (nx, ny) = (x + step, y + step);
    let past = nx + w > wx + ww + 0.5 || ny + h > wy + wh + 0.5 || nx < wx || ny < wy;
    let (nx, ny) = if past { (wx, wy) } else { (nx, ny) };
    Placement::Windowed(crate::app::fit_to_display((nx, ny, w, h), work))
}

/// The start window in the work area `work`: `wanted` (the start view's width and height) as far as the work area holds it, centred in it (K0190 R3: a display narrower than the view gets the display's width).
pub(crate) fn start_window_in(work: Rect, wanted: (f32, f32)) -> Rect {
    let (wx, wy, ww, wh) = work;
    let (w, h) = (wanted.0.min(ww), wanted.1.min(wh));
    (wx + (ww - w) / 2.0, wy + (wh - h) / 2.0, w, h)
}

/// The step in logical pixels: the height of a window's title bar, which is what Word steps by. On Windows it is the system's `SM_CYCAPTION` for the display's dpi, as logical pixels
/// (23 at 96 dpi: 29 physical pixels at 125 %, 34 at 150 %, 46 at 200 %, which is 23 pixels of the window as it is laid out); on Linux the same 23 (not measured); on macOS the same 23 (K0191 D4: a step as on Windows; the Mac agent's T49 measures NSWindow's own cascade).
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
    23.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = (0.0, 0.0, 1920.0, 1032.0);
    const STEP: f32 = 23.0;
    const SIZE: (f32, f32) = (933.0, 667.0);

    fn windowed(p: Placement) -> Rect {
        match p {
            Placement::Windowed(r) => r,
            other => panic!("{other:?}"),
        }
    }

    /// T02 (Word's staircase, measured): from (133, 107) each next window 23 pixels right and down, in the settings' size (K0191).
    #[test]
    fn each_window_is_one_step_right_and_down_in_the_settings_size() {
        let mut at: Rect = (133.0, 107.0, 400.0, 300.0);
        for n in 1..=11 {
            at = windowed(cascaded(at, SIZE, BaseState::Windowed, WORK, STEP));
            assert_eq!(at, (133.0 + 23.0 * n as f32, 107.0 + 23.0 * n as f32, 933.0, 667.0), "window {n}");
        }
    }

    /// T04 (Word, measured): (386, 360) is followed by the work area's top left, since (409, 383) would pass the bottom (383 + 667 = 1050 over 1032); from there on the steps go on, and wrap again.
    #[test]
    fn the_next_window_that_passes_the_work_area_opens_at_its_top_left() {
        let mut at: Rect = (386.0, 360.0, 933.0, 667.0);
        at = windowed(cascaded(at, SIZE, BaseState::Windowed, WORK, STEP));
        assert_eq!(at, (0.0, 0.0, 933.0, 667.0));
        for n in 1..=15 {
            at = windowed(cascaded(at, SIZE, BaseState::Windowed, WORK, STEP));
            assert_eq!((at.0, at.1), (23.0 * n as f32, 23.0 * n as f32));
        }
        // 345 + 667 = 1012 fits, the next (368 + 667 = 1035) does not.
        let at = windowed(cascaded((345.0, 345.0, 933.0, 667.0), SIZE, BaseState::Windowed, WORK, STEP));
        assert_eq!((at.0, at.1), (0.0, 0.0));
    }

    /// The right edge goes the same way as the bottom.
    #[test]
    fn the_right_edge_wraps_too() {
        let at = windowed(cascaded((1000.0, 100.0, 900.0, 400.0), (900.0, 400.0), BaseState::Windowed, WORK, STEP));
        assert_eq!((at.0, at.1), (0.0, 0.0));
    }

    /// K0191 T34: the wrap is judged by the NEW window's size, and a new window larger than the work area is made to fit.
    #[test]
    fn the_wrap_is_judged_by_the_new_windows_size() {
        let base: Rect = (300.0, 200.0, 600.0, 400.0);
        // 223 + 900 = 1123 does not fit down (1032): wraps to the top left.
        assert_eq!(windowed(cascaded(base, (1400.0, 900.0), BaseState::Windowed, WORK, STEP)), (0.0, 0.0, 1400.0, 900.0));
        assert_eq!(windowed(cascaded(base, (600.0, 400.0), BaseState::Windowed, WORK, STEP)), (323.0, 223.0, 600.0, 400.0));
        assert_eq!(windowed(cascaded(base, (4000.0, 3000.0), BaseState::Windowed, WORK, STEP)), (0.0, 0.0, 1920.0, 1032.0));
    }

    /// T06 (Word, measured) + K0233 Q2=(a) (R9): a maximised or full screen window in front gives a maximised (macOS zoomed, never fullscreen) window; the place it returns to is the front window's, in the settings' size (K0191).
    #[test]
    fn a_maximised_window_in_front_gives_a_maximised_one() {
        let base = (-8.0, -8.0, 1936.0, 1048.0);
        assert_eq!(cascaded(base, SIZE, BaseState::Maximized, WORK, STEP), Placement::Maximized((0.0, 0.0, 933.0, 667.0)));
        assert_eq!(cascaded(base, SIZE, BaseState::Fullscreen, WORK, STEP), Placement::Maximized((0.0, 0.0, 933.0, 667.0)));
    }

    /// K0233 T11 (R9, Q2=(a)): a fullscreen front window opens the new window maximized (zoomed on macOS),
    /// never fullscreen, with restore bounds at the front origin fitted to the display work area.
    #[test]
    fn k0233_fullscreen_front_gives_zoomed_window() {
        let mac_work: Rect = (0.0, 30.0, 1920.0, 1050.0);
        assert_eq!(
            cascaded((400.0, 180.0, 1000.0, 700.0), (1000.0, 700.0), BaseState::Fullscreen, mac_work, STEP),
            Placement::Maximized((400.0, 180.0, 1000.0, 700.0)),
        );
        // Fullscreen restore origin outside work area (e.g. (0, 0) from display origin) is fitted inside work area.
        assert_eq!(
            cascaded((0.0, 0.0, 1920.0, 1080.0), (1280.0, 800.0), BaseState::Fullscreen, mac_work, STEP),
            Placement::Maximized((0.0, 30.0, 1280.0, 800.0)),
        );
        // Secondary display with negative/shifted origin and oversized settings size clamps into that display's work area.
        let second_work: Rect = (1920.0, 25.0, 1280.0, 720.0);
        assert_eq!(
            cascaded((2000.0, 100.0, 1000.0, 700.0), (1400.0, 900.0), BaseState::Fullscreen, second_work, STEP),
            Placement::Maximized((1920.0, 25.0, 1280.0, 720.0)),
        );
    }

    /// T05: a window larger than the work area is made to fit; a work area that does not start at the origin is kept to; a tiny screen does not break it.
    #[test]
    fn odd_work_areas_and_windows_stay_on_the_screen() {
        assert_eq!(windowed(cascaded((10.0, 10.0, 4000.0, 3000.0), (4000.0, 3000.0), BaseState::Windowed, WORK, STEP)), (0.0, 0.0, 1920.0, 1032.0));
        let work = (48.0, 25.0, 1872.0, 1007.0);
        let at = windowed(cascaded((60.0, 40.0, 800.0, 600.0), (800.0, 600.0), BaseState::Windowed, work, STEP));
        assert_eq!(at, (83.0, 63.0, 800.0, 600.0));
        let wrapped = windowed(cascaded((60.0, 430.0, 800.0, 600.0), (800.0, 600.0), BaseState::Windowed, work, STEP));
        assert_eq!((wrapped.0, wrapped.1), (48.0, 25.0));
        let small = windowed(cascaded((0.0, 0.0, 800.0, 600.0), (800.0, 600.0), BaseState::Windowed, (0.0, 0.0, 320.0, 240.0), STEP));
        assert!(small.0 >= 0.0 && small.1 >= 0.0 && small.2 <= 320.0 && small.3 <= 240.0, "{small:?}");
        let back = windowed(cascaded((5000.0, 4000.0, 900.0, 600.0), (900.0, 600.0), BaseState::Windowed, WORK, STEP));
        assert!(back.0 >= 0.0 && back.1 >= 0.0 && back.0 + back.2 <= 1920.0 && back.1 + back.3 <= 1032.0, "{back:?}");
    }

    /// K0190 T7, T10: the start window is the view's size centred in the work area, and no larger than it (1024, 960 = 1920 at 200 %, and 640 wide).
    #[test]
    fn the_start_window_is_the_views_size_as_far_as_the_work_area_holds_it() {
        let wanted = (1088.0, 800.0);
        assert_eq!(start_window_in((0.0, 0.0, 1920.0, 1032.0), wanted), (416.0, 116.0, 1088.0, 800.0));
        for (w, h) in [(1024.0, 700.0), (960.0, 520.0), (640.0, 480.0)] {
            let r = start_window_in((10.0, 25.0, w, h), wanted);
            assert_eq!((r.2, r.3), (wanted.0.min(w), wanted.1.min(h)), "{w}x{h}");
            assert!(r.0 >= 10.0 && r.1 >= 25.0 && r.0 + r.2 <= 10.0 + w + 0.01 && r.1 + r.3 <= 25.0 + h + 0.01, "{r:?} is inside the work area");
        }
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
