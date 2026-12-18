// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The drag of a border between two columns or two rows (#355), for every screen: a spreadsheet's header line, a document's or a
//! slide's table. The screens find the lines; this module tests where the pointer is on one (the mouse's grip, a touch target's
//! size), keeps the state of the drag (where the line is, how far it may go) and gives the cursor. The cursor of a border is
//! chosen here and nowhere else (the rule test `border_drag_rule`).
use gpui_kit::CursorStyle;

/// Which way the border runs: a `Column` border is a vertical line between two columns (dragged left and right), a `Row` border
/// a horizontal line between two rows (dragged up and down).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderAxis {
    Column,
    Row,
}

impl BorderAxis {
    /// The cursor over a border of this axis.
    pub fn cursor(self) -> CursorStyle {
        match self {
            BorderAxis::Column => crate::cursor_place::CursorPlace::ColumnBorder.cursor(),
            BorderAxis::Row => crate::cursor_place::CursorPlace::RowBorder.cursor(),
        }
    }
}

/// How far from a line the mouse still grips it (pixels). Word 365 grips a column border over 4 pixels and a row border over 4 (the resize cursor shows on pixels -4..-1 of a column
/// border and -1..2 of a row border from where the text lies: `scripts/corpus/k0355_word_border_drag_win.ps1`, W1), that is within 2 pixels of the line.
pub const MOUSE_GRIP_PX: f32 = 2.0;
/// PowerPoint 365's grip on a table's border (`scripts/corpus/k0355_ppt_border_drag_win.ps1`, P1): its resize cursor shows over the 8 pixels
/// to the left of a column border and the 10 pixels from 1 above to 8 below a row border, and a press there begins the drag.
pub const SLIDE_COLUMN_GRIP_PX: (f32, f32) = (8.0, 0.0);
pub const SLIDE_ROW_GRIP_PX: (f32, f32) = (1.0, 8.0);
/// The pointer has to move this far (pixels) from where it went down before PowerPoint's border drag starts (P4: 1 or 2 pixels change nothing, 3 do).
pub const SLIDE_DRAG_START_PX: f32 = 3.0;
/// The pointer is within the grip `(before, after)` of `line` (along the axis).
pub fn within(line: f32, at: f32, grip: (f32, f32)) -> bool {
    at >= line - grip.0 && at <= line + grip.1
}
/// How near a spreadsheet's header line (in pixels) a press takes it (unchanged by #355; Excel's was not measured).
pub const HEADER_GRIP_PX: f32 = 4.0;
/// The size of a touch target: the smallest a finger or pen is given (7 mm, the least size of a target Microsoft and Apple
/// advise for touch), so a border is gripped within half of it either side.
pub const TOUCH_TARGET_MM: f32 = 7.0;
/// Logical pixels in a millimetre (96 per inch).
const PX_PER_MM: f32 = 96.0 / 25.4;

/// The grip's width either side of a line, for a mouse or for a finger or pen.
pub fn grip_px(touch: bool) -> f32 {
    if touch { TOUCH_TARGET_MM * PX_PER_MM / 2.0 } else { MOUSE_GRIP_PX }
}

/// The line of `lines` (positions along the axis) nearest to `at`, if one is within `grip`: its index. A tie goes to the earlier line.
pub fn nearest(lines: &[f32], at: f32, grip: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, line) in lines.iter().enumerate() {
        let d = (at - line).abs();
        if d <= grip && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// A border being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderDrag {
    pub axis: BorderAxis,
    /// Which line (the screen's own numbering).
    pub index: usize,
    /// Where the line was when the button went down, and where the pointer was.
    pub start: f32,
    pub grab: f32,
    /// Where the line is now: it follows the pointer, kept between `min` and `max`.
    pub current: f32,
    pub min: f32,
    pub max: f32,
    /// The pointer has moved since the button went down.
    pub moved: bool,
    /// Alt is held: the finer steps and the ruler's figures (#355 R4).
    pub fine: bool,
}

impl BorderDrag {
    pub fn new(axis: BorderAxis, index: usize, line: f32, pointer: f32, min: f32, max: f32) -> Self {
        let (min, max) = (min.min(max), max.max(min));
        BorderDrag { axis, index, start: line, grab: pointer, current: line.clamp(min, max), min, max, moved: false, fine: false }
    }

    /// The pointer is at `pointer`: the line follows. Returns whether the line moved.
    pub fn move_to(&mut self, pointer: f32, fine: bool) -> bool {
        let before = self.current;
        self.current = (self.start + pointer - self.grab).clamp(self.min, self.max);
        if (pointer - self.grab).abs() > 0.0 {
            self.moved = true;
        }
        self.fine = fine;
        self.current != before
    }

    /// How far the line is from where it was (positive: right or down).
    pub fn delta(&self) -> f32 {
        self.current - self.start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_line_within_the_grip() {
        let lines = [10.0, 50.0, 52.0];
        assert_eq!(nearest(&lines, 11.5, MOUSE_GRIP_PX), Some(0));
        assert_eq!(nearest(&lines, 13.0, MOUSE_GRIP_PX), None);
        assert_eq!(nearest(&lines, 51.5, MOUSE_GRIP_PX), Some(2));
        assert_eq!(nearest(&lines, 50.0, MOUSE_GRIP_PX), Some(1));
    }

    #[test]
    fn a_finger_grips_wider_than_a_mouse() {
        assert!(grip_px(true) > 3.0 * grip_px(false));
        assert!((grip_px(true) - 13.228).abs() < 0.01);
    }

    #[test]
    fn the_line_follows_the_pointer_within_its_range() {
        let mut d = BorderDrag::new(BorderAxis::Column, 2, 100.0, 101.0, 80.0, 140.0);
        assert!(d.move_to(121.0, false));
        assert_eq!(d.delta(), 20.0);
        d.move_to(500.0, false);
        assert_eq!(d.current, 140.0);
        d.move_to(-500.0, false);
        assert_eq!(d.current, 80.0);
    }

    #[test]
    fn the_cursor_of_each_axis() {
        assert_eq!(BorderAxis::Column.cursor(), gpui_kit::CursorStyle::ResizeLeftRight);
        assert_eq!(BorderAxis::Row.cursor(), gpui_kit::CursorStyle::ResizeUpDown);
    }
}
