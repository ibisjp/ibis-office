// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The rows, columns and borders of a slide's table (K0157, K0158): the `docx_*_table_rows` and `docx_*_table_columns` tools' twins, with their arguments (`table_args.rs`); a table is named by its
//! slide and shape. The table changes as PowerPoint's `Rows.Add`, `Columns.Add` and `Delete` change it (K0158 O3, `scripts/corpus/k0158_powerpoint_table_rows_win.ps1`): a new row or
//! column is like the one it is next to, merged cells grow and shrink, the table keeps its width when a column is added. Its borders are put as PowerPoint puts them (K0157 O2,
//! `scripts/corpus/k0157_office_table_borders_win.ps1`), with `docx_set_table_borders`' arguments. One call is one undo step.

use ibis_doc_model::{Command, ShapeId, ShapeKind, SlideId, Table};
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, document_id, integer, object};
use crate::edit::only_known;
use crate::error::ToolError;
use crate::service::{Args, Service};
use crate::table_args::{Axis, at_count, position};
use crate::tools_pptx::{pptx_edit, presentation_of, shape_id, slide_arg, slide_at};

fn table_arg() -> (&'static str, Value) {
    ("shape", integer("The table's shape_id."))
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "pptx_insert_table_rows",
            description: "Insert rows like row `at` (empty cells with its fill, borders and text format; in a cell spanning down over their place) before or after it (position, default after) in a table shape. The table grows.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                let [at, count] = at_count("The row (0-based) the new ones are like and next to.");
                object(&[document_id(), slide_arg(), table_arg(), at, count, position()], &["document_id", "slide", "shape", "at"])
            },
            run: insert_table_rows,
        },
        Tool {
            name: "pptx_delete_table_rows",
            description: "Delete `count` rows from row `at` of a table shape. To delete every row use pptx_delete_table.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                let [at, count] = at_count("The first row (0-based).");
                object(&[document_id(), slide_arg(), table_arg(), at, count], &["document_id", "slide", "shape", "at"])
            },
            run: delete_table_rows,
        },
        Tool {
            name: "pptx_insert_table_columns",
            description: "Insert columns like column `at` before or after it (position, default after); the columns are narrowed to keep the table's width, as PowerPoint does.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                let [at, count] = at_count("The grid column (0-based) the new ones are like and next to.");
                object(&[document_id(), slide_arg(), table_arg(), at, count, position()], &["document_id", "slide", "shape", "at"])
            },
            run: insert_table_columns,
        },
        Tool {
            name: "pptx_delete_table_columns",
            description: "Delete `count` columns from column `at` of a table shape (the table narrows). To delete every column use pptx_delete_table.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                let [at, count] = at_count("The first grid column (0-based).");
                object(&[document_id(), slide_arg(), table_arg(), at, count], &["document_id", "slide", "shape", "at"])
            },
            run: delete_table_columns,
        },
        Tool {
            name: "pptx_set_table_borders",
            description: "Put a line on the edges of a table shape's cells, or take it away (style none), as PowerPoint's 罫線 does (an outer edge on the cell across it too). range: the cells (default the whole table); edges: top, bottom, left, right, outline, inside_horizontal, inside_vertical, all, diagonal_up, diagonal_down (default all); style: single, dotted, dashed, dash_dot, dash_dot_dot, double, triple, none (wave is a document's only); width: points (default 0.5); color (default black). Read them back with pptx_get_table (borders).",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                let mut props = vec![document_id(), slide_arg(), table_arg()];
                props.extend(crate::table_args::borders_schema());
                object(&props, &["document_id", "slide", "shape"])
            },
            run: set_table_borders,
        },
        Tool {
            name: "pptx_delete_table",
            description: "Delete a table shape (the shape_id from pptx_get_slide); the other shapes keep their shape_id.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| object(&[document_id(), slide_arg(), table_arg()], &["document_id", "slide", "shape"]),
            run: delete_table,
        },
    ]
}

/// The table shape the arguments name.
fn table_of(service: &mut Service, args: &Value) -> Result<(SlideId, ShapeId, Table), ToolError> {
    let number = args.usize_arg("slide")?;
    let open = service.open_document(args.str_arg("document_id")?)?;
    let (slide, shape) = shape_id(open, number, args.usize_arg("shape")? as u64)?;
    match slide_at(presentation_of(open)?, number)?.shape(shape).map(|s| &s.kind) {
        Some(ShapeKind::Table(t)) => Ok((slide, shape, (**t).clone())),
        _ => Err(ToolError::new("unsupported_operation", format!("shape {} is not a table", shape.0))),
    }
}

/// Change the table to `table`, its frame grown by `grow` (width, height in EMU), as the window's 行・列の挿入と削除 changes it (`ibis_formats::table_change`).
fn change(service: &mut Service, args: &Value, (slide, shape, table): (SlideId, ShapeId, Table), grow: (i64, i64), extra: Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let open = service.open_document(id)?;
    let commands: Vec<Command> = ibis_formats::table_change(Some(&open.source), presentation_of(open)?, slide, shape, table, grow);
    pptx_edit(service, id, commands, extra)
}

fn refused() -> ToolError {
    ToolError::new("edit_rejected", "the table cannot be changed so")
}

fn insert_table_rows(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shape", "at", "count", "position"])?;
    let (slide, shape, mut table) = table_of(service, args)?;
    let (at, count, below) = crate::table_args::insert(args, Axis::Rows, table.rows.len())?;
    let height = table.rows[at].height;
    // Below, each new row goes right under row `at`; above, right over it (where it has moved down to).
    for k in 0..count {
        table = table.with_row_added(if below { at } else { at + k }, below).ok_or_else(refused)?;
    }
    change(service, args, (slide, shape, table), (0, height * count as i64), json!({ "inserted": count }))
}

fn delete_table_rows(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shape", "at", "count"])?;
    let (slide, shape, mut table) = table_of(service, args)?;
    let (at, count) = crate::table_args::delete(args, Axis::Rows, table.rows.len(), "pptx")?;
    let height: i64 = table.rows[at..at + count].iter().map(|r| r.height).sum();
    for _ in 0..count {
        table = table.with_row_removed(at).ok_or_else(refused)?;
    }
    change(service, args, (slide, shape, table), (0, -height), json!({ "deleted": count }))
}

fn insert_table_columns(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shape", "at", "count", "position"])?;
    let (slide, shape, mut table) = table_of(service, args)?;
    let (at, count, right) = crate::table_args::insert(args, Axis::Columns, table.columns.len())?;
    let width: i64 = table.columns.iter().sum();
    for k in 0..count {
        table = table.with_column_added(if right { at } else { at + k }, right).ok_or_else(refused)?;
    }
    change(service, args, (slide, shape, table.with_width(width)), (0, 0), json!({ "inserted": count }))
}

fn delete_table_columns(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shape", "at", "count"])?;
    let (slide, shape, mut table) = table_of(service, args)?;
    let (at, count) = crate::table_args::delete(args, Axis::Columns, table.columns.len(), "pptx")?;
    let width: i64 = table.columns[at..at + count].iter().sum();
    for _ in 0..count {
        table = table.with_column_removed(at).ok_or_else(refused)?;
    }
    change(service, args, (slide, shape, table), (-width, 0), json!({ "deleted": count }))
}

fn delete_table(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shape"])?;
    let (slide, shape, _) = table_of(service, args)?;
    let id = args.str_arg("document_id")?;
    pptx_edit(service, id, vec![Command::DeleteShape { slide, shapes: vec![shape], with_attached: true }], json!({}))
}

/// The line `pptx_set_table_borders` puts, as PowerPoint writes it (K0157 O2: `msoLineSysDot` is `sysDot`, `msoLineDash` `dash`, `msoLineDashDot` `dashDot`,
/// `msoLineDashDotDot` `sysDashDotDot`; a double line `cmpd="dbl"`, a triple `cmpd="tri"`); `None` for none.
fn pptx_line(open: &crate::service::Open, b: &crate::table_args::Borders) -> Result<Option<ibis_doc_model::Stroke>, ToolError> {
    use crate::edit::ColorArg;
    use crate::table_args::LineStyle as L;
    use ibis_doc_model::drawing::{LineCompound, LineDash};
    let Some(style) = b.style else { return Ok(None) };
    let (dash, compound) = match style {
        L::Single => (LineDash::Solid, LineCompound::Single),
        L::Dotted => (LineDash::SysDot, LineCompound::Single),
        L::Dashed => (LineDash::Dash, LineCompound::Single),
        L::DashDot => (LineDash::DashDot, LineCompound::Single),
        L::DashDotDot => (LineDash::SysDashDotDot, LineCompound::Single),
        L::Double => (LineDash::Solid, LineCompound::Double),
        L::Triple => (LineDash::Solid, LineCompound::Triple),
        L::Wave => return Err(ToolError::invalid("style wave is a document's only: a slide's table has no wavy line")),
    };
    let color = match &b.color {
        ColorArg::Inherit => ibis_doc_model::Color::BLACK,
        ColorArg::Rgb(rgb) => ibis_doc_model::Color::opaque(*rgb),
        ColorArg::Theme { name, brightness } => crate::tools_pptx::theme_colour(open, name, *brightness)?,
    };
    let mut line = ibis_doc_model::Stroke::solid(color, (b.width * 12_700.0).round() as i64);
    line.dash = dash;
    line.dashed = dash != LineDash::Solid;
    line.compound = compound;
    Ok(Some(line))
}

fn set_table_borders(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let mut known = vec!["document_id", "slide", "shape"];
    known.extend(crate::table_args::BORDER_ARGS);
    only_known(args, &known)?;
    let (slide, shape, table) = table_of(service, args)?;
    let b = crate::table_args::borders(args, table.rows.len(), table.columns.len())?;
    let id = args.str_arg("document_id")?;
    let line = pptx_line(service.open_document(id)?, &b)?;
    let table = table.with_borders(b.rows, b.columns, b.edges, line);
    pptx_edit(service, id, vec![Command::SetShapeKind { slide, shape, kind: Box::new(ShapeKind::Table(Box::new(table))) }], json!({}))
}
