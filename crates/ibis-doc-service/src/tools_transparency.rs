// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #365 T10: the transparency of a fill, an outline and a picture through MCP on the three screens. The tools of the worksheet's drawn shapes and pictures
//! (`xlsx_list_shapes`, `xlsx_set_fill`, `xlsx_set_line`, `xlsx_set_picture_properties`) and of the slide's pictures (`pptx_set_picture_properties`), and the one reading of a
//! `transparency` argument (0 opaque to 1 clear; out of range is refused, not rounded) that every tool takes. The arithmetic is `ibis_doc_model::transparency`, the same as the panes'.

use ibis_doc_model::transparency::{self, Target};
use ibis_doc_model::{Color, Command, Fill, Shape, ShapeKind, SlideId, Stroke};
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, document_id, object, string};
use crate::edit::{ColorArg, edited, execute, only_known, parse_color};
use crate::error::ToolError;
use crate::service::{Args, Open, Service};

/// The argument `name` (0 opaque to 1 clear) as a percentage; `None` when it is not given. A value that is not a number from 0 to 1 is refused (the decision of #365: the tools do not round
/// to the nearest end as the fields do).
pub(crate) fn transparency_arg(args: &Value, name: &str) -> Result<Option<f64>, ToolError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|t| (0.0..=1.0).contains(t)).map(|t| Some(t * 100.0)).ok_or_else(|| ToolError::invalid(format!("{name} is 0 (opaque) to 1 (clear)"))),
    }
}

/// The schema of a `transparency` argument.
pub(crate) fn transparency_schema() -> Value {
    json!({ "type": "number", "minimum": 0, "maximum": 1, "description": "0 opaque to 1 clear (the same arithmetic as the panes)." })
}

/// The transparencies a reading tool returns for a shape: `fill_transparency`, `line_transparency`, `picture_transparency` (0 to 1, null where it has nothing there).
pub(crate) fn transparency_fields(kind: &ShapeKind, out: &mut Value) {
    for (key, target) in [("fill_transparency", Target::Fill), ("line_transparency", Target::Line), ("picture_transparency", Target::Picture)] {
        out[key] = json!(transparency::shape_fraction(kind, target));
    }
}

fn shapes_arg() -> (&'static str, Value) {
    ("shapes", json!({ "type": "array", "minItems": 1, "items": { "type": "integer" }, "description": "shape_id of each." }))
}

fn sheet_arg() -> (&'static str, Value) {
    ("sheet", string("The sheet's name."))
}

fn shape_list(args: &Value) -> Result<Vec<u64>, ToolError> {
    args.get("shapes")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
        .and_then(|l| l.iter().map(Value::as_u64).collect::<Option<Vec<_>>>())
        .ok_or_else(|| ToolError::invalid("shapes is a list of shape_id"))
}

/// The drawn shapes and pictures of a sheet (not the sheet's grid itself).
fn sheet_shapes<'a>(open: &'a Open, slide: SlideId) -> impl Iterator<Item = &'a Shape> {
    open.document.presentation().slides.iter().filter(move |s| s.id == slide).flat_map(|s| s.shapes.iter()).filter(|s| !matches!(s.kind, ShapeKind::Sheet(_)))
}

/// The shapes `list` names on the slide `slide` (a sheet, or a slide), in that order.
fn named(open: &Open, slide: SlideId, list: &[u64], place: &str) -> Result<Vec<Shape>, ToolError> {
    list.iter()
        .map(|n| sheet_shapes(open, slide).find(|s| s.id.0 == *n).cloned().ok_or_else(|| ToolError::new("no_such_shape", format!("no shape {n} on {place}"))))
        .collect()
}

/// The commands that turn each shape into `next(shape)`, where it changes.
fn commands(slide: SlideId, shapes: &[Shape], next: impl Fn(&Shape) -> Result<ShapeKind, ToolError>) -> Result<Vec<Command>, ToolError> {
    let mut out = Vec::new();
    for shape in shapes {
        let kind = next(shape)?;
        if kind != shape.kind {
            out.push(Command::SetShapeKind { slide, shape: shape.id, kind: Box::new(kind) });
        }
    }
    Ok(out)
}

fn rgb_arg(args: &Value, name: &str) -> Result<Option<Option<ibis_doc_model::Rgb>>, ToolError> {
    match args.get(name) {
        None => Ok(None),
        Some(v) => match parse_color(name, v)? {
            ColorArg::Rgb(rgb) => Ok(Some(Some(rgb))),
            ColorArg::Inherit => Ok(Some(None)),
            ColorArg::Theme { .. } => Err(ToolError::new("unsupported_operation", format!("{name}: a theme colour is not supported on a sheet; give \"#RRGGBB\""))),
        },
    }
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "xlsx_list_shapes",
            description: "The drawn shapes and pictures of a sheet: shape_id, kind, name, frame (points) and the transparency of the fill, the outline and the picture (0 opaque to 1 clear, null where there is none).",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[document_id(), sheet_arg()], &["document_id", "sheet"]),
            run: xlsx_list_shapes,
        },
        Tool {
            name: "xlsx_set_fill",
            description: "Fill drawn shapes of a sheet: color (\"#RRGGBB\", null for no fill) and transparency (0 opaque to 1 clear). A colour alone keeps the transparency the shape has. What is not given is not changed.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| object(&[document_id(), sheet_arg(), shapes_arg(), ("color", json!({ "type": ["string", "null"], "description": "\"#RRGGBB\", or null for no fill." })), ("transparency", transparency_schema())], &["document_id", "sheet", "shapes"]),
            run: xlsx_set_fill,
        },
        Tool {
            name: "xlsx_set_line",
            description: "Set the outline of drawn shapes and lines of a sheet: color (\"#RRGGBB\", null for no line), width (points) and transparency (0 opaque to 1 clear). A colour alone keeps the transparency the outline has. What is not given is not changed.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                object(
                    &[document_id(), sheet_arg(), shapes_arg(), ("color", json!({ "type": ["string", "null"], "description": "\"#RRGGBB\", or null for no line." })), ("width", json!({ "type": "number", "description": "Points." })), ("transparency", transparency_schema())],
                    &["document_id", "sheet", "shapes"],
                )
            },
            run: xlsx_set_line,
        },
        Tool {
            name: "xlsx_set_picture_properties",
            description: "Set the properties of pictures of a sheet: transparency (0 opaque to 1 clear, the picture's opacity).",
            access: Access::Edit,
            returns_content: false,
            schema: &|| object(&[document_id(), sheet_arg(), shapes_arg(), ("transparency", transparency_schema())], &["document_id", "sheet", "shapes"]),
            run: xlsx_set_picture_properties,
        },
        Tool {
            name: "pptx_set_picture_properties",
            description: "Set the properties of pictures of a slide: transparency (0 opaque to 1 clear, the picture's opacity). Read it with pptx_get_slide (picture_transparency).",
            access: Access::Edit,
            returns_content: false,
            schema: &|| object(&[document_id(), crate::tools_pptx::slide_arg(), shapes_arg(), ("transparency", transparency_schema())], &["document_id", "slide", "shapes"]),
            run: pptx_set_picture_properties,
        },
    ]
}

fn xlsx_list_shapes(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "sheet"])?;
    let open = service.open_document(args.str_arg("document_id")?)?;
    let (slide, name) = crate::tools_xlsx::sheet_id(open, args.str_arg("sheet")?)?;
    let names = open.document.presentation().slides.iter().find(|s| s.id == slide).map(|s| s.shape_names.clone()).unwrap_or_default();
    let pt = |emu: i64| (emu as f64 / 12_700.0 * 100.0).round() / 100.0;
    let shapes: Vec<Value> = sheet_shapes(open, slide)
        .map(|s| {
            let kind = match &s.kind {
                ShapeKind::Auto(_) | ShapeKind::TextBox(_) => "shape",
                ShapeKind::Picture(_) => "picture",
                ShapeKind::Line(_) => "line",
                ShapeKind::Chart(_) => "chart",
                _ => "other",
            };
            let mut v = json!({ "shape_id": s.id.0, "kind": kind, "name": names.get(&s.id), "x": pt(s.frame.x), "y": pt(s.frame.y), "width": pt(s.frame.width), "height": pt(s.frame.height) });
            transparency_fields(&s.kind, &mut v);
            if let Some(text) = s.text_body().map(crate::tools_pptx::body_text).filter(|t| !t.is_empty()) {
                v["text"] = json!(text);
            }
            v
        })
        .collect();
    Ok(json!({ "sheet": name, "shapes": shapes }))
}

fn xlsx_set_fill(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "sheet", "shapes", "color", "transparency"])?;
    let id = args.str_arg("document_id")?;
    let list = shape_list(args)?;
    let color = rgb_arg(args, "color")?;
    let percent = transparency_arg(args, "transparency")?;
    if color.is_none() && percent.is_none() {
        return Err(ToolError::invalid("no fill is given (color or transparency)"));
    }
    let open = service.open_document(id)?;
    let (slide, name) = crate::tools_xlsx::sheet_id(open, args.str_arg("sheet")?)?;
    let shapes = named(open, slide, &list, &format!("sheet {name}"))?;
    let commands = commands(slide, &shapes, |shape| {
        let mut kind = shape.kind.clone();
        if let Some(rgb) = color {
            let ShapeKind::Auto(auto) = &mut kind else { return Err(ToolError::new("unsupported_operation", format!("shape {} has no fill", shape.id.0))) };
            let alpha = match &auto.fill {
                Fill::Solid(c) => c.alpha,
                _ => ibis_doc_model::Alpha::OPAQUE,
            };
            auto.fill = rgb.map_or(Fill::None, |rgb| Fill::Solid(Color::opaque(rgb).with_alpha(alpha)));
        }
        if let Some(p) = percent {
            if transparency::shape_percent(&kind, Target::Fill).is_none() && color.is_none() {
                return Err(ToolError::new("unsupported_operation", format!("shape {} has no fill to make transparent", shape.id.0)));
            }
            kind = transparency::shape_with_percent(&kind, Target::Fill, p).unwrap_or(kind);
        }
        Ok(kind)
    })?;
    execute(open, commands)?;
    Ok(edited(id, open, json!({}), Vec::new()))
}

fn xlsx_set_line(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "sheet", "shapes", "color", "width", "transparency"])?;
    let id = args.str_arg("document_id")?;
    let list = shape_list(args)?;
    let color = rgb_arg(args, "color")?;
    let width = match args.get("width") {
        None => None,
        Some(v) => Some(v.as_f64().filter(|w| w.is_finite() && (0.0..=1584.0).contains(w)).ok_or_else(|| ToolError::invalid("width is a number of points, 0 to 1584"))?),
    };
    let percent = transparency_arg(args, "transparency")?;
    if color.is_none() && width.is_none() && percent.is_none() {
        return Err(ToolError::invalid("no line format is given (color, width or transparency)"));
    }
    let open = service.open_document(id)?;
    let (slide, name) = crate::tools_xlsx::sheet_id(open, args.str_arg("sheet")?)?;
    let shapes = named(open, slide, &list, &format!("sheet {name}"))?;
    let commands = commands(slide, &shapes, |shape| {
        let mut kind = shape.kind.clone();
        let stroke: &mut Option<Stroke> = match &mut kind {
            ShapeKind::Auto(auto) => &mut auto.stroke,
            ShapeKind::Line(line) => {
                if color == Some(None) {
                    return Err(ToolError::new("unsupported_operation", format!("shape {} is a line: it keeps its outline", shape.id.0)));
                }
                if let Some(Some(rgb)) = color {
                    line.color = Color::opaque(rgb).with_alpha(line.color.alpha);
                }
                if let Some(w) = width {
                    line.width = (w * 12_700.0).round() as i64;
                }
                return Ok(match percent {
                    Some(p) => transparency::shape_with_percent(&kind, Target::Line, p).unwrap_or(kind),
                    None => kind,
                });
            }
            _ => return Err(ToolError::new("unsupported_operation", format!("shape {} has no outline", shape.id.0))),
        };
        match color {
            Some(None) => *stroke = None,
            Some(Some(rgb)) => match stroke {
                Some(s) => s.color = Color::opaque(rgb).with_alpha(s.color.alpha),
                None => *stroke = Some(Stroke::solid(Color::opaque(rgb), Stroke::DEFAULT_WIDTH)),
            },
            None => {}
        }
        if let Some(w) = width {
            stroke.get_or_insert_with(|| Stroke::solid(Color::BLACK, Stroke::DEFAULT_WIDTH)).width = (w * 12_700.0).round() as i64;
        }
        if let Some(p) = percent {
            if transparency::shape_percent(&kind, Target::Line).is_none() {
                return Err(ToolError::new("unsupported_operation", format!("shape {} has no outline to make transparent", shape.id.0)));
            }
            kind = transparency::shape_with_percent(&kind, Target::Line, p).unwrap_or(kind);
        }
        Ok(kind)
    })?;
    execute(open, commands)?;
    Ok(edited(id, open, json!({}), Vec::new()))
}

/// The pictures of `shapes` on `slide` take the transparency `percent` (the shared commands of the panes).
fn picture_commands(slide: SlideId, shapes: &[Shape], percent: f64) -> Result<Vec<Command>, ToolError> {
    if let Some(other) = shapes.iter().find(|s| !matches!(s.kind, ShapeKind::Picture(_))) {
        return Err(ToolError::new("unsupported_operation", format!("shape {} is not a picture", other.id.0)));
    }
    let refs: Vec<&Shape> = shapes.iter().collect();
    Ok(transparency::shape_commands(slide, &refs, Target::Picture, percent))
}

fn xlsx_set_picture_properties(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "sheet", "shapes", "transparency"])?;
    let id = args.str_arg("document_id")?;
    let list = shape_list(args)?;
    let percent = transparency_arg(args, "transparency")?.ok_or_else(|| ToolError::invalid("no picture property is given (transparency)"))?;
    let open = service.open_document(id)?;
    let (slide, name) = crate::tools_xlsx::sheet_id(open, args.str_arg("sheet")?)?;
    let shapes = named(open, slide, &list, &format!("sheet {name}"))?;
    let commands = picture_commands(slide, &shapes, percent)?;
    execute(open, commands)?;
    Ok(edited(id, open, json!({}), Vec::new()))
}

fn pptx_set_picture_properties(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    only_known(args, &["document_id", "slide", "shapes", "transparency"])?;
    let id = args.str_arg("document_id")?;
    let number = args.usize_arg("slide")?;
    let list = shape_list(args)?;
    let percent = transparency_arg(args, "transparency")?.ok_or_else(|| ToolError::invalid("no picture property is given (transparency)"))?;
    let open = service.open_document(id)?;
    let slide = crate::tools_pptx::slide_id(open, number)?;
    let shapes = named(open, slide, &list, &format!("slide {number}"))?;
    let commands = picture_commands(slide, &shapes, percent)?;
    execute(open, commands)?;
    Ok(edited(id, open, json!({}), Vec::new()))
}
