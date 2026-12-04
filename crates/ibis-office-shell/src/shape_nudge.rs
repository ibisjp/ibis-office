// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How far an arrow key moves a selected shape (GitHub issue #327: the arrow keys moved the caret or the cell, not the shape).
//!
//! The rule is here and only here: the amount of one press (by the zoom and the modifier keys), what Shift and an arrow do, the part of the move a screen's own edge allows, and when presses are
//! one step of undo. A screen asks for them and applies the move with its own commands (a document moves the offset of a floating shape, a worksheet and a slide the frame): it keeps no amount of
//! its own. The numbers are those measured in Word, Excel and PowerPoint 365 on one PC at 96 dpi (`tasks/doc/test-design/issue-327.md` T13; the script is
//! `scripts/corpus/k0327_office_arrow_keys_win.ps1`): with "snap to grid" off, which it is in all three when they start, an arrow moves a shape by one screen pixel (0.75 pt at 100% in Office, 0.375 pt at
//! 200%: the pixel over the zoom; in ibisOffice a point is a pixel at 100%, so 1 pt: see `EMU_PER_INCH`), and so does Ctrl and an arrow; Alt and an arrow does nothing; Shift and an arrow does not move the shape, it changes its size about its centre. Snap to grid (a
//! setting ibisOffice does not have yet) moves the edge the shape is going towards to the next grid line. `crates/ibis-office-app/tests/arrow_rule.rs` fails when a screen's source has an amount
//! of its own.

use ibis_doc_model::EmuRect;

/// The screens that have shapes to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Document,
    Workbook,
    Presentation,
}

/// The modifier keys held with an arrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrowKeys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// EMU in an inch. One screen pixel is that over the pixels an inch has on this screen at the zoom shown: ibisOffice draws 100% at 72 pixels an inch (a point is a pixel: `px_per_inch_at_100`
/// of the format, `PX_PER_INCH_AT_100`), where Word, Excel and PowerPoint draw it at 96, so a pixel here is 12 700 EMU at 100%, not Office's 9 525 (the user's check of #327 on the real window: ten
/// presses moved a shape 7 pixels, because the step was Office's pixel, 0.75 pt, in a view where a point is a pixel). What T13 measured is *a pixel a press*, not a length.
const EMU_PER_INCH: f64 = 914_400.0;

/// How much Shift and an arrow changes a size by (measured: a width of 100 becomes 110 with Right and 90.9 with Left, a height of 60 becomes 66 with Up and 54.5 with Down).
const SHIFT_SCALE: f64 = 1.1;

/// The EMU one press of an arrow moves the selected shapes by (the same with Ctrl: that is a pixel too), or `None` where the key does not move them (Alt, and Shift, which changes the size:
/// [`shift_frame`]). `zoom` is 1.0 at 100% and `px_per_inch_at_100` is the view's (`BaseEditor::px_per_inch_at_100`). With "snap to grid" on the amount is the distance to the next grid line
/// (`snap_delta`), not this.
pub fn step_emu(_screen: Screen, keys: ArrowKeys, _snap_to_grid: bool, zoom: f32, px_per_inch_at_100: f32) -> Option<i64> {
    if keys.alt || keys.shift {
        return None;
    }
    let pixels_per_inch = f64::from(px_per_inch_at_100.max(1.0)) * f64::from(zoom.max(0.01));
    Some((EMU_PER_INCH / pixels_per_inch).round().max(1.0) as i64)
}

/// The frame a shape has after Shift and an arrow (`dx`, `dy` the direction, one of them 0): the width grows to 1.1 times (Right) or shrinks by that (Left), the height the same with Up and Down,
/// about the centre of the frame.
pub fn shift_frame(frame: EmuRect, dx: i64, dy: i64) -> EmuRect {
    let scale = |v: i64, grow: bool| -> i64 { (if grow { v as f64 * SHIFT_SCALE } else { v as f64 / SHIFT_SCALE }).round() as i64 };
    let mut out = frame;
    if dx != 0 {
        out.width = scale(frame.width, dx > 0);
        out.x = frame.x + (frame.width - out.width) / 2;
    }
    if dy != 0 {
        out.height = scale(frame.height, dy < 0);
        out.y = frame.y + (frame.height - out.height) / 2;
    }
    out
}

/// The lines of a grid along one axis (EMU): evenly spaced from an origin (a slide, a document), or listed (the borders of a sheet's cells).
#[derive(Clone, Debug, PartialEq)]
pub enum GridLines {
    Even { origin: i64, spacing: i64 },
    Listed(Vec<i64>),
}

impl GridLines {
    /// The first line beyond `from` in the direction asked (`forward`: towards larger values), or `None` where there is none.
    pub fn next(&self, from: i64, forward: bool) -> Option<i64> {
        match self {
            GridLines::Even { origin, spacing } if *spacing > 0 => {
                let k = (from - origin).div_euclid(*spacing);
                let on_line = (from - origin).rem_euclid(*spacing) == 0;
                Some(if forward { origin + (k + 1) * spacing } else if on_line { origin + (k - 1) * spacing } else { origin + k * spacing })
            }
            GridLines::Even { .. } => None,
            GridLines::Listed(lines) => {
                if forward {
                    lines.iter().copied().find(|l| *l > from)
                } else {
                    lines.iter().copied().rev().find(|l| *l < from)
                }
            }
        }
    }
}

/// How far `bounds` (the frame of a shape, or the box round the selected shapes) moves with an arrow when "snap to grid" is on (measured in Word, Excel and PowerPoint): the edge it is going towards
/// goes to the next grid line beyond where it is; the other axis stays. `(dx, dy)` is the direction.
pub fn snap_delta(bounds: EmuRect, dx: i64, dy: i64, xs: &GridLines, ys: &GridLines) -> (i64, i64) {
    let along = |from: i64, forward: bool, lines: &GridLines| lines.next(from, forward).map_or(0, |to| to - from);
    let mx = match dx.signum() {
        1 => along(bounds.x + bounds.width, true, xs),
        -1 => along(bounds.x, false, xs),
        _ => 0,
    };
    let my = match dy.signum() {
        1 => along(bounds.y + bounds.height, true, ys),
        -1 => along(bounds.y, false, ys),
        _ => 0,
    };
    (mx, my)
}

/// The box round `frames`.
pub fn bounding_box(frames: &[EmuRect]) -> Option<EmuRect> {
    let first = *frames.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.width, first.y + first.height);
    for f in &frames[1..] {
        x0 = x0.min(f.x);
        y0 = y0.min(f.y);
        x1 = x1.max(f.x + f.width);
        y1 = y1.max(f.y + f.height);
    }
    Some(EmuRect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The grid of a slide: PowerPoint's 5.67 pt (72009 EMU) from the middle of the slide.
pub fn slide_grid(slide_width: i64, slide_height: i64) -> (GridLines, GridLines) {
    (GridLines::Even { origin: slide_width / 2, spacing: 72_009 }, GridLines::Even { origin: slide_height / 2, spacing: 72_009 })
}

/// The extent of an Excel sheet in points (measured: a shape cannot be put or moved past them): 16384 columns of 54 pt, 1048576 rows of 18.75 pt.
const SHEET_WIDTH_PT: i64 = 884_736;
const SHEET_HEIGHT_PT: i64 = 19_660_800;

/// The frame of a worksheet's shape, kept inside the sheet (Excel stops a shape at the sheet's top and left, and at its far right and bottom; Word and PowerPoint let it go off the page and the slide).
pub fn keep_on_the_sheet(screen: Screen, mut frame: EmuRect) -> EmuRect {
    if screen == Screen::Workbook {
        let (max_x, max_y) = (SHEET_WIDTH_PT * ibis_doc_model::EMU_PER_POINT, SHEET_HEIGHT_PT * ibis_doc_model::EMU_PER_POINT);
        frame.x = frame.x.min(max_x - frame.width).max(0);
        frame.y = frame.y.min(max_y - frame.height).max(0);
    }
    frame
}

/// Presses of an arrow within this many milliseconds of the one before, with no other edit between, are one step of undo in Excel and PowerPoint (measured: five presses 0.35 s apart are one
/// Ctrl+Z, presses 1.6 s apart are one each); Word takes one step for each press.
pub const GROUP_MS: u128 = 350;

/// Whether presses of an arrow on `screen` are joined into one step of undo.
pub fn presses_are_joined(screen: Screen) -> bool {
    screen != Screen::Document
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_a_pixel_over_the_zoom() {
        // ibisOffice draws 100% at 72 pixels an inch (a point a pixel): a pixel is 12 700 EMU. A view at 96 pixels an inch (a PDF) has Office's 9 525.
        assert_eq!(step_emu(Screen::Document, ArrowKeys::default(), false, 1.0, 72.0), Some(12_700));
        assert_eq!(step_emu(Screen::Presentation, ArrowKeys { ctrl: true, ..Default::default() }, false, 2.0, 72.0), Some(6_350));
        assert_eq!(step_emu(Screen::Workbook, ArrowKeys::default(), false, 1.0, 96.0), Some(9_525));
        assert_eq!(step_emu(Screen::Workbook, ArrowKeys { alt: true, ..Default::default() }, false, 1.0, 72.0), None);
        assert_eq!(step_emu(Screen::Workbook, ArrowKeys { shift: true, ..Default::default() }, false, 1.0, 72.0), None);
    }

    #[test]
    fn snapping_goes_to_the_next_line_of_the_edge_it_is_going_towards() {
        let even = GridLines::Even { origin: 0, spacing: 100 };
        let f = EmuRect::new(130, 50, 100, 60);
        // Right: the right edge (230) goes to 300; Left: the left edge (130) to 100; Down: the bottom (110) to 200; Up: the top (50) to 0.
        assert_eq!(snap_delta(f, 1, 0, &even, &even), (70, 0));
        assert_eq!(snap_delta(f, -1, 0, &even, &even), (-30, 0));
        assert_eq!(snap_delta(f, 0, 1, &even, &even), (0, 90));
        assert_eq!(snap_delta(f, 0, -1, &even, &even), (0, -50));
        // On a line, the next one beyond it.
        let on = EmuRect::new(100, 0, 100, 100);
        assert_eq!(snap_delta(on, 1, 0, &even, &even), (100, 0));
        assert_eq!(snap_delta(on, -1, 0, &even, &even), (-100, 0));
        let listed = GridLines::Listed(vec![0, 40, 90, 200]);
        assert_eq!(snap_delta(EmuRect::new(10, 0, 20, 10), 1, 0, &listed, &listed), (10, 0));
    }

    #[test]
    fn shift_and_an_arrow_changes_the_size_about_the_centre() {
        let f = EmuRect::new(1_000_000, 1_000_000, 1_000_000, 600_000);
        let right = shift_frame(f, 1, 0);
        assert_eq!((right.width, right.x), (1_100_000, 950_000));
        let down = shift_frame(f, 0, 1);
        assert_eq!(down.height, 545_455);
        assert_eq!(down.y, 1_027_272);
    }
}
