// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one place where left to right and right to left are told apart (K0129 Q2, tasks/doc/test-design/K0129-rtl-drawing.md, T88).
//!
//! A sheet that runs right to left (`sheetView/@rightToLeft`: column A at the right edge, ECMA-376 18.3.1.87), a paragraph that does
//! (`a:pPr/@rtl`, 21.1.2.2.7) and a Word paragraph with `w:bidi` all ask this module, and nothing else, to turn a position, a side or
//! an arrow key over. The screens do not write `width - x` or swap `Left` and `Right` of their own for a direction
//! (`crates/ibis-office-app/tests/rtl_rule.rs` looks for that).

/// The direction a sheet, a paragraph or a table runs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    LeftToRight,
    RightToLeft,
}

/// A side of the page, the sheet or the box, as the screen has it (not the start or the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Direction {
    pub fn from_right_to_left(right_to_left: bool) -> Self {
        if right_to_left { Direction::RightToLeft } else { Direction::LeftToRight }
    }

    pub fn is_right_to_left(self) -> bool {
        self == Direction::RightToLeft
    }

    /// The x of a point that is `x` from the start of a box `width` wide, measured from the box's left: the same in left to right, mirrored in right to left.
    pub fn x(self, x: f32, width: f32) -> f32 {
        match self {
            Direction::LeftToRight => x,
            Direction::RightToLeft => width - x,
        }
    }

    /// The left of a span that starts `start` from the start of a box `width` wide and is `span` wide.
    pub fn span_left(self, start: f32, span: f32, width: f32) -> f32 {
        match self {
            Direction::LeftToRight => start,
            Direction::RightToLeft => width - start - span,
        }
    }

    /// `x` in whole units (EMU): the same in left to right, turned over in right to left (exactly, without going through a float).
    pub fn x_i64(self, x: i64, width: i64) -> i64 {
        match self {
            Direction::LeftToRight => x,
            Direction::RightToLeft => width - x,
        }
    }

    /// `span_left` in whole units (EMU).
    pub fn span_left_i64(self, start: i64, span: i64, width: i64) -> i64 {
        match self {
            Direction::LeftToRight => start,
            Direction::RightToLeft => width - start - span,
        }
    }

    /// The distance from the start of the box of a point at `x` from its left (the inverse of `x`).
    pub fn from_x(self, x: f32, width: f32) -> f32 {
        self.x(x, width)
    }

    /// The side that the start of a line is on.
    pub fn start_side(self) -> Side {
        match self {
            Direction::LeftToRight => Side::Left,
            Direction::RightToLeft => Side::Right,
        }
    }

    /// The side that the end of a line is on.
    pub fn end_side(self) -> Side {
        self.start_side().opposite()
    }

    /// The side a thing that is on the `side` of a left to right sheet (a row header, a bar, a border) is on in this direction.
    pub fn side(self, side: Side) -> Side {
        match self {
            Direction::LeftToRight => side,
            Direction::RightToLeft => side.opposite(),
        }
    }

    /// How many columns (or characters) a right arrow moves forward: +1 in left to right, -1 in right to left, where it goes toward the column of a smaller number.
    pub fn right_arrow_step(self) -> i32 {
        match self {
            Direction::LeftToRight => 1,
            Direction::RightToLeft => -1,
        }
    }

    /// The step of an arrow key (`-1` left, `1` right) in the order of the columns: the column number goes up when the arrow points away from the start.
    pub fn arrow_step(self, arrow: i32) -> i32 {
        arrow * self.right_arrow_step()
    }
}

impl Side {
    pub fn opposite(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0129 T88 (3): the table of the sides is one table for every format.
    #[test]
    fn k0129_direction_helper_same_in_all_formats() {
        let (ltr, rtl) = (Direction::LeftToRight, Direction::RightToLeft);
        assert_eq!((ltr.start_side(), ltr.end_side()), (Side::Left, Side::Right));
        assert_eq!((rtl.start_side(), rtl.end_side()), (Side::Right, Side::Left));
        assert_eq!(ltr.side(Side::Left), Side::Left);
        assert_eq!(rtl.side(Side::Left), Side::Right);
        assert_eq!(ltr.x(30.0, 100.0), 30.0);
        assert_eq!(rtl.x(30.0, 100.0), 70.0);
        assert_eq!(rtl.span_left(10.0, 20.0, 100.0), 70.0);
        assert_eq!(rtl.from_x(rtl.x(30.0, 100.0), 100.0), 30.0);
        assert_eq!((ltr.arrow_step(1), ltr.arrow_step(-1)), (1, -1));
        assert_eq!((rtl.arrow_step(1), rtl.arrow_step(-1)), (-1, 1));
        assert!(Direction::from_right_to_left(true).is_right_to_left() && !Direction::default().is_right_to_left());
    }
}
