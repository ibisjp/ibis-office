// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The cursor of the document area, for the three screens (K0142, `tasks/doc/test-design/K0142-cursor.md` C5, T33, T34): a screen says
//! *where* the mouse is (a `CursorPlace`), and this one table says which cursor that place shows. No screen names a `CursorStyle` of its
//! own for the page, the cells or the slide; the rule test `shell::k0142_t33_the_cursor_is_chosen_in_one_place` keeps it so.
//!
//! The answers are those of Microsoft 365 on Windows, measured place by place (`scripts/office-check/k0142_office_cursor_places_win.ps1`,
//! the table in `test/fixtures/office-truth/2026-12-07-K0142-windows-cursor-places.tsv` and `K0142-office.md`). Where Office shows a
//! system cursor (the I beam, the arrow, the four-way arrows, the sizing arrows, the hand), the same system cursor is used. Where Office
//! draws a cursor of its own (the sheet's white cross, the black arrows of the headings and of a table's cells, the selection bar's arrow
//! pointing right, the split arrows with bars), the place keeps the cursor it had until the user decides whether ibisOffice draws one of
//! its own (pictures of Office are not copied): those places are marked "Office: own picture" below.

use gpui_kit::CursorStyle;
use ibis_doc_model::ResizeHandle;

/// The four directions a sizing arrow points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sizing {
    /// Left and right.
    LeftRight,
    /// Up and down.
    UpDown,
    /// Up-left and down-right.
    UpLeftDownRight,
    /// Up-right and down-left.
    UpRightDownLeft,
}

impl Sizing {
    /// The arrow of a handle of an unturned box.
    pub const fn of_handle(handle: ResizeHandle) -> Sizing {
        match handle {
            ResizeHandle::TopLeft | ResizeHandle::BottomRight => Sizing::UpLeftDownRight,
            ResizeHandle::TopRight | ResizeHandle::BottomLeft => Sizing::UpRightDownLeft,
            ResizeHandle::Top | ResizeHandle::Bottom => Sizing::UpDown,
            _ => Sizing::LeftRight,
        }
    }
    /// The arrow of a handle of a box turned by `angle` (60000ths of a degree): the axes repeat every 180 degrees, so the nearest of the four.
    pub fn of_turned_handle(handle: ResizeHandle, angle: i32) -> Sizing {
        let base = match handle {
            ResizeHandle::Left | ResizeHandle::Right => 0.,
            ResizeHandle::Top | ResizeHandle::Bottom => 90.,
            ResizeHandle::TopLeft | ResizeHandle::BottomRight => 45.,
            _ => 135.,
        };
        match ((base + angle as f64 / 60000.) / 45.).round() as i32 % 4 {
            0 => Sizing::LeftRight,
            1 | -3 => Sizing::UpLeftDownRight,
            2 | -2 => Sizing::UpDown,
            _ => Sizing::UpRightDownLeft,
        }
    }
}

/// Where the mouse is in the document area, as the three screens name it. The same place on two screens is the same variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CursorPlace {
    /// Text that a click puts the caret in: the body of a document, a text box, a table's cell, a cell being edited, the formula bar,
    /// a note (W01 W02 W09 X02 X04 P01 P06 P13).
    Text,
    /// Text set vertically (W17 P05). Office: the I beam turned (its own picture); Windows has no system one, and GPUI gives the I beam.
    VerticalText,
    /// Nothing to act on: outside the page or the slide, the slide where there is no text (W07 P03 P04).
    Plain,
    /// The document's left margin, where a press selects whole lines (W03 W12). Office: an arrow pointing up and right (own picture).
    SelectionBar,
    /// The text of a link when a click opens it.
    Link,
    /// A cell of the sheet (X01). Office: the white thick cross (own picture).
    Cell,
    /// A heading of the sheet: a column's (X07), a row's (X08), the corner (X12). Office: black arrows (own picture) for the columns and rows.
    ColumnHeading,
    RowHeading,
    /// A border between two columns (a vertical line dragged left and right: X09, W13, P07) and between two rows (X10, W14, P07).
    ColumnBorder,
    RowBorder,
    /// A divider between two panes: one dragged left and right, one dragged up and down (X05, P12, P13, the split bars), the corner of both.
    DividerLeftRight,
    DividerUpDown,
    DividerBoth,
    /// The frame of the selected cells (X13): a press moves them; with the copy key held; while they are being moved and copied.
    CellsFrame,
    CellsFrameCopy,
    CellsMoving,
    CellsCopying,
    /// The fill handle (X14) and the fill with the copy key.
    FillHandle,
    FillCopy,
    /// What a press moves: a shape's frame, a selected shape (T10 T11, Office's four-way arrow, T26).
    Move,
    /// Shapes dragged with the copy key: the arrow with a + (#478, as Word, Excel and PowerPoint show it).
    ShapeCopying,
    /// A sizing handle of a shape, a box.
    Size(Sizing),
    /// An edge or a corner handle of a picture's crop: the cursor of the OS for resizing a window (the user, 12-07: "トリミングはウィンドウの
    /// リサイズのときのマウスがよい"; Windows IDC_SIZEWE, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZENESW, macOS resizeLeftRight, resizeUpDown and
    /// the window's diagonal ones, the Web ew-, ns-, nwse- and nesw-resize, through the forks' mapping of the `Resize*` cursors).
    CropSize(Sizing),
    /// The rotation handle (T26: Office's turning arrow is its own picture; the hand stays).
    Rotate,
    /// The insert mode of a shape, a text box, a table (W22 X22 P14).
    Insert,
    /// A picture being cropped: the picture dragged inside its crop.
    CropPan,
    /// The handle at the bottom right of a sheet's table (#303).
    TableSize,
}

impl CursorPlace {
    /// The cursor this place shows: the one table of the three screens.
    pub const fn cursor(self) -> CursorStyle {
        use CursorPlace::*;
        match self {
            Text => CursorStyle::IBeam,
            VerticalText => CursorStyle::IBeamCursorForVerticalLayout,
            Plain | SelectionBar => CursorStyle::Arrow,
            Link => CursorStyle::PointingHand,
            Cell => CursorStyle::Arrow,
            ColumnHeading | RowHeading => CursorStyle::Arrow,
            ColumnBorder => CursorStyle::ResizeLeftRight,
            RowBorder => CursorStyle::ResizeUpDown,
            DividerLeftRight => CursorStyle::ResizeLeftRight,
            DividerUpDown => CursorStyle::ResizeUpDown,
            DividerBoth => CursorStyle::Crosshair,
            CellsFrame => CursorStyle::OpenHand,
            CellsFrameCopy | CellsCopying | FillCopy => CursorStyle::DragCopy,
            CellsMoving => CursorStyle::ClosedHand,
            FillHandle => CursorStyle::Crosshair,
            Move => CursorStyle::Move,
            ShapeCopying => CursorStyle::DragCopy,
            Size(Sizing::LeftRight) => CursorStyle::ResizeLeftRight,
            Size(Sizing::UpDown) => CursorStyle::ResizeUpDown,
            Size(Sizing::UpLeftDownRight) => CursorStyle::ResizeUpLeftDownRight,
            Size(Sizing::UpRightDownLeft) => CursorStyle::ResizeUpRightDownLeft,
            CropSize(Sizing::LeftRight) => CursorStyle::ResizeLeftRight,
            CropSize(Sizing::UpDown) => CursorStyle::ResizeUpDown,
            CropSize(Sizing::UpLeftDownRight) => CursorStyle::ResizeUpLeftDownRight,
            CropSize(Sizing::UpRightDownLeft) => CursorStyle::ResizeUpRightDownLeft,
            Rotate => CursorStyle::OpenHand,
            Insert => CursorStyle::Crosshair,
            CropPan => CursorStyle::OpenHand,
            TableSize => CursorStyle::ResizeLeftRight,
        }
    }

    /// Every place, for the tests that go over the whole table.
    pub const ALL: [CursorPlace; 32] = {
        use CursorPlace::*;
        [
            Text, VerticalText, Plain, SelectionBar, Link, Cell, ColumnHeading, RowHeading, ColumnBorder, RowBorder, DividerLeftRight, DividerUpDown, DividerBoth, CellsFrame, CellsFrameCopy, CellsMoving,
            CellsCopying, FillHandle, FillCopy, Move, Size(Sizing::LeftRight), Size(Sizing::UpDown), Size(Sizing::UpLeftDownRight), Size(Sizing::UpRightDownLeft),
            CropSize(Sizing::LeftRight), CropSize(Sizing::UpDown), CropSize(Sizing::UpLeftDownRight), CropSize(Sizing::UpRightDownLeft), Rotate, Insert, CropPan,
            TableSize,
        ]
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_border_and_a_divider_show_the_arrows_of_their_drag() {
        assert_eq!(CursorPlace::ColumnBorder.cursor(), CursorStyle::ResizeLeftRight);
        assert_eq!(CursorPlace::RowBorder.cursor(), CursorStyle::ResizeUpDown);
        assert_eq!(CursorPlace::Insert.cursor(), CursorStyle::Crosshair);
        assert_eq!(CursorPlace::Text.cursor(), CursorStyle::IBeam);
    }

    #[test]
    fn a_crop_handle_shows_the_window_resize_cursor() {
        assert_eq!(CursorPlace::CropSize(Sizing::LeftRight).cursor(), CursorStyle::ResizeLeftRight);
        assert_eq!(CursorPlace::CropSize(Sizing::UpDown).cursor(), CursorStyle::ResizeUpDown);
        assert_eq!(CursorPlace::CropSize(Sizing::UpLeftDownRight).cursor(), CursorStyle::ResizeUpLeftDownRight);
        assert_eq!(CursorPlace::CropSize(Sizing::UpRightDownLeft).cursor(), CursorStyle::ResizeUpRightDownLeft);
    }
}
