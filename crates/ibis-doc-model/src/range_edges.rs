// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The edges of a range of cells a line is put on, for a document's table, a slide's table and a sheet alike (K0157): the range's outline (top, bottom, left, right), the lines
//! inside it, and each cell's diagonals. The names are the tools' (`xlsx_set_borders`, `docx_set_table_borders`, `pptx_set_table_borders`) and are read here only.

/// Which edges of a range of cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangeEdges {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
    pub inside_horizontal: bool,
    pub inside_vertical: bool,
    /// From the top left corner to the bottom right one.
    pub diagonal_down: bool,
    /// From the bottom left corner to the top right one.
    pub diagonal_up: bool,
}

impl RangeEdges {
    /// The names, as the tools take them.
    pub const NAMES: [&'static str; 10] = ["top", "bottom", "left", "right", "outline", "inside_horizontal", "inside_vertical", "all", "diagonal_up", "diagonal_down"];

    /// Every edge but the diagonals (`all`).
    pub const ALL: RangeEdges = RangeEdges { top: true, bottom: true, left: true, right: true, inside_horizontal: true, inside_vertical: true, diagonal_down: false, diagonal_up: false };

    /// These edges and the ones `name` names (`outline`: the four sides; `all`: the four and the inside ones); `None` for a name that is not one.
    pub fn with_name(mut self, name: &str) -> Option<RangeEdges> {
        match name {
            "top" => self.top = true,
            "bottom" => self.bottom = true,
            "left" => self.left = true,
            "right" => self.right = true,
            "outline" => (self.top, self.bottom, self.left, self.right) = (true, true, true, true),
            "inside_horizontal" => self.inside_horizontal = true,
            "inside_vertical" => self.inside_vertical = true,
            "all" => {
                let diagonals = (self.diagonal_down, self.diagonal_up);
                self = RangeEdges { diagonal_down: diagonals.0, diagonal_up: diagonals.1, ..RangeEdges::ALL };
            }
            "diagonal_up" => self.diagonal_up = true,
            "diagonal_down" => self.diagonal_down = true,
            _ => return None,
        }
        Some(self)
    }

    /// The sides of cell (`row`, `column`) of the range of rows `rows` and columns `columns` these edges are on: top, right, bottom, left (each `true` when the line goes there).
    pub fn sides_of(self, (row, column): (usize, usize), rows: (usize, usize), columns: (usize, usize)) -> [bool; 4] {
        let top = if row == rows.0 { self.top } else { self.inside_horizontal };
        let bottom = if row == rows.1 { self.bottom } else { self.inside_horizontal };
        let left = if column == columns.0 { self.left } else { self.inside_vertical };
        let right = if column == columns.1 { self.right } else { self.inside_vertical };
        [top, right, bottom, left]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_make_the_edges() {
        let outline = RangeEdges::default().with_name("outline").unwrap();
        assert_eq!(outline.sides_of((0, 0), (0, 1), (0, 1)), [true, false, false, true]);
        assert_eq!(outline.sides_of((1, 1), (0, 1), (0, 1)), [false, true, true, false]);
        let inside = RangeEdges::default().with_name("inside_horizontal").unwrap().with_name("inside_vertical").unwrap();
        assert_eq!(inside.sides_of((0, 0), (0, 1), (0, 1)), [false, true, true, false]);
        assert_eq!(RangeEdges::default().with_name("all").unwrap().with_name("diagonal_up").unwrap(), RangeEdges { diagonal_up: true, ..RangeEdges::ALL });
        assert_eq!(RangeEdges::default().with_name("diagonal_down").unwrap().with_name("all").unwrap(), RangeEdges { diagonal_down: true, ..RangeEdges::ALL });
        assert!(RangeEdges::default().with_name("middle").is_none());
        for name in RangeEdges::NAMES {
            assert!(RangeEdges::default().with_name(name).is_some(), "{name}");
        }
    }
}
