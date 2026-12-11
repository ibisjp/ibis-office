// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The rows, columns and borders of a table as the tools take them (K0157, K0158): `at`, `count` and `position`, and a border's `range`, `edges`, `style`, `width` and `color`, are
//! written in the schema, read and checked once here, for a document's table (`docx_insert_table_rows`, `docx_set_table_borders` and the like) and a slide's
//! (`pptx_insert_table_rows`, `pptx_set_table_borders` and the like) alike; only how the table is named differs (`table`, or `slide` and `shape`).

use serde_json::{Value, json};

use ibis_doc_model::range_edges::RangeEdges;

use crate::catalog::integer;
use crate::edit::{ColorArg, parse_color};
use crate::error::ToolError;
use crate::service::Args;

/// Rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Rows,
    Columns,
}

impl Axis {
    fn one(self) -> &'static str {
        match self {
            Axis::Rows => "row",
            Axis::Columns => "column",
        }
    }

    fn many(self) -> &'static str {
        match self {
            Axis::Rows => "rows",
            Axis::Columns => "columns",
        }
    }
}

/// The most rows or columns one call inserts or deletes.
const MOST: usize = 1000;

/// The schema of `at` and `count` (`at` described by `description`).
pub(crate) fn at_count(description: &str) -> [(&'static str, Value); 2] {
    [("at", integer(description)), ("count", json!({ "type": "integer", "minimum": 1, "maximum": MOST, "description": "How many (default 1)." }))]
}

/// The schema of `position`.
pub(crate) fn position() -> (&'static str, Value) {
    ("position", json!({ "enum": ["before", "after"], "description": "Before or after `at` (default after)." }))
}

/// The arguments of an insert into `len` rows or columns: the one the new ones are like and next to, how many, and whether they go after it.
pub(crate) fn insert(args: &Value, axis: Axis, len: usize) -> Result<(usize, usize, bool), ToolError> {
    let (at, count) = (args.usize_arg("at")?, count(args)?);
    let after = match args.opt_str("position")? {
        None | Some("after") => true,
        Some("before") => false,
        Some(other) => return Err(ToolError::invalid(format!("position {other} is not before or after"))),
    };
    if at >= len {
        return Err(ToolError::new("out_of_range", format!("{} {at}: the table has {len} {}", axis.one(), axis.many())));
    }
    Ok((at, count, after))
}

/// The arguments of a delete from `len` rows or columns: the first and how many. Deleting every one is refused: that is `delete_table` (the tool named with the screen's `prefix`).
pub(crate) fn delete(args: &Value, axis: Axis, len: usize, prefix: &str) -> Result<(usize, usize), ToolError> {
    let (at, count) = (args.usize_arg("at")?, count(args)?);
    if at >= len || at + count > len {
        return Err(ToolError::new("out_of_range", format!("{} {at} to {}: the table has {len} {}", axis.many(), at + count - 1, axis.many())));
    }
    if count == len {
        return Err(ToolError::invalid(format!("these are every {}: use {prefix}_delete_table", axis.one())));
    }
    Ok((at, count))
}

fn count(args: &Value) -> Result<usize, ToolError> {
    match args.opt_usize("count")? {
        None => Ok(1),
        Some(n) if (1..=MOST).contains(&n) => Ok(n),
        Some(n) => Err(ToolError::invalid(format!("count {n} is not 1 to {MOST}"))),
    }
}

/// The line of a table's border, by the names a document and a slide share (K0157 D2: those both Word and PowerPoint draw; `wave` is Word's only). Each screen writes it as its
/// Office does (O1, O2: `scripts/corpus/k0157_office_table_borders_win.ps1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineStyle {
    Single,
    Dotted,
    Dashed,
    DashDot,
    DashDotDot,
    Double,
    Triple,
    Wave,
}

impl LineStyle {
    pub(crate) const ALL: [(&'static str, LineStyle); 8] = [
        ("single", LineStyle::Single),
        ("dotted", LineStyle::Dotted),
        ("dashed", LineStyle::Dashed),
        ("dash_dot", LineStyle::DashDot),
        ("dash_dot_dot", LineStyle::DashDotDot),
        ("double", LineStyle::Double),
        ("triple", LineStyle::Triple),
        ("wave", LineStyle::Wave),
    ];
}

/// The thinnest and the thickest border, points (Word's widths, 1/4 to 6 pt; PowerPoint's are any).
const WIDTHS: (f64, f64) = (0.25, 6.0);

/// The schema of a border's arguments, after how the table is named.
pub(crate) fn borders_schema() -> [(&'static str, Value); 5] {
    let index = |d: &str| json!({ "type": "integer", "minimum": 0, "description": d });
    [
        (
            "range",
            json!({ "type": "object", "description": "The cells (0-based, the last ones included; each one not given: the table's first or last). Without it, the whole table.", "properties": { "first_row": index("The first row."), "last_row": index("The last row."), "first_column": index("The first (grid) column."), "last_column": index("The last (grid) column.") }, "additionalProperties": false }),
        ),
        ("edges", json!({ "type": "array", "minItems": 1, "items": { "enum": RangeEdges::NAMES }, "description": "Which edges of the range (default all): outline is the four sides, all the four and the inside lines." })),
        ("style", json!({ "enum": LineStyle::ALL.iter().map(|(n, _)| *n).chain(["none"]).collect::<Vec<_>>(), "description": "The line (default single); none takes the line away. wave is a document's only." })),
        ("width", json!({ "type": "number", "minimum": WIDTHS.0, "maximum": WIDTHS.1, "description": "The line's width in points (default 0.5); a document's is a whole number of eighths of a point." })),
        ("color", json!({ "description": "\"#RRGGBB\", or { \"theme\": text1|background1|text2|background2|accent1..accent6|hyperlink|followed_hyperlink, \"brightness\": -1..1 }, or null (default: automatic, black).", "oneOf": [{ "type": "string", "pattern": "^#[0-9A-Fa-f]{6}$" }, { "type": "object", "properties": { "theme": { "type": "string" }, "brightness": { "type": "number", "minimum": -1, "maximum": 1 } }, "required": ["theme"] }, { "type": "null" }] })),
    ]
}

/// A border's arguments, read and checked against a table of `rows` rows and `columns` (grid) columns.
pub(crate) struct Borders {
    /// First and last row, first and last column.
    pub rows: (usize, usize),
    pub columns: (usize, usize),
    pub edges: RangeEdges,
    /// `None`: no line.
    pub style: Option<LineStyle>,
    /// Points.
    pub width: f64,
    pub color: ColorArg,
}

pub(crate) const BORDER_ARGS: [&str; 5] = ["range", "edges", "style", "width", "color"];

pub(crate) fn borders(args: &Value, rows: usize, columns: usize) -> Result<Borders, ToolError> {
    let range = match args.get("range") {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Err(ToolError::invalid("range is { first_row, last_row, first_column, last_column }")),
    };
    if let Some(other) = range.keys().find(|k| !["first_row", "last_row", "first_column", "last_column"].contains(&k.as_str())) {
        return Err(ToolError::invalid(format!("range has no {other}: it is {{ first_row, last_row, first_column, last_column }}")));
    }
    let index = |name: &str, default: usize| match range.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_u64().map(|n| n as usize).ok_or_else(|| ToolError::invalid(format!("range.{name} is a non-negative integer"))),
    };
    let span = |first: &str, last: &str, len: usize, what: &str| -> Result<(usize, usize), ToolError> {
        let (a, b) = (index(first, 0)?, index(last, len.saturating_sub(1))?);
        if a > b {
            return Err(ToolError::invalid(format!("range.{first} {a} is after range.{last} {b}")));
        }
        if b >= len {
            return Err(ToolError::new("out_of_range", format!("{what} {b}: the table has {len} {what}s")));
        }
        Ok((a, b))
    };
    let (rows, columns) = (span("first_row", "last_row", rows, "row")?, span("first_column", "last_column", columns, "column")?);
    let edges = match args.get("edges") {
        None | Some(Value::Null) => RangeEdges::ALL,
        Some(Value::Array(list)) if !list.is_empty() => {
            let mut edges = RangeEdges::default();
            for e in list {
                edges = e.as_str().and_then(|n| edges.with_name(n)).ok_or_else(|| ToolError::invalid(format!("edges are {}", RangeEdges::NAMES.join(", "))))?;
            }
            edges
        }
        Some(_) => return Err(ToolError::invalid("edges is a list of edge names")),
    };
    let style = match args.opt_str("style")? {
        None => Some(LineStyle::Single),
        Some("none") => None,
        Some(name) => Some(LineStyle::ALL.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).ok_or_else(|| {
            ToolError::invalid(format!("style {name} is not {} or none", LineStyle::ALL.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")))
        })?),
    };
    let width = match args.get("width") {
        None | Some(Value::Null) => 0.5,
        Some(v) => v.as_f64().filter(|w| (WIDTHS.0..=WIDTHS.1).contains(w)).ok_or_else(|| ToolError::invalid(format!("width is {} to {} points", WIDTHS.0, WIDTHS.1)))?,
    };
    let color = match args.get("color") {
        None => ColorArg::Inherit,
        Some(v) => parse_color("color", v)?,
    };
    if style.is_none() && (args.get("width").is_some_and(|v| !v.is_null()) || args.get("color").is_some_and(|v| !v.is_null())) {
        return Err(ToolError::invalid("style none takes the line away: it has no width or color"));
    }
    Ok(Borders { rows, columns, edges, style, width, color })
}
