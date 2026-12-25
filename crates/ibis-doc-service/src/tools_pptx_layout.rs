// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! PPTX slide layout inspection (`pptx_get_slide_layout`) and explicit single-slide image
//! rendering (`pptx_get_slide_image`) for GitHub issue #390.
//!
//! All coordinates and overflow/overlap dimensions are in points (pt), rounded to 2 decimal places.
//! `pptx_get_slide_layout` has `returns_content: false` (numeric geometry and fit status only, no
//! document text strings) and never mutates the document or undo history.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[cfg(not(target_family = "wasm"))]
use std::process::{Command, Stdio};
use std::sync::Arc;

use ibis_doc_model::{Command as DocCommand, Document, Fill, Presentation, Shape, ShapeKind, Slide};
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, boolean, document_id, integer, object, string};
use crate::error::ToolError;
use crate::paths;
use crate::service::{Args, Fingerprint, Limits, Open, RevisionInfo, Service};
use crate::tools_pptx::{pptx_edit, presentation_of, slide_at};

const MAX_SLIDE_MARKDOWN_BYTES: usize = 1024 * 1024;

const EMU_PER_POINT: f64 = 12_700.0;
const DEFAULT_IMAGE_WIDTH_PX: u32 = 1280;
const MIN_IMAGE_WIDTH_PX: u32 = 16;
const MAX_IMAGE_WIDTH_PX: u32 = 4096;
const MAX_IMAGE_PNG_BYTES: usize = 16 * 1024 * 1024;
const OVERLAP_EPS_PT: f64 = 1e-4;
const BACKGROUND_AREA_RATIO: f64 = 0.85;

/// Measured text-fit result for one shape on a slide, produced by a renderer when available.
#[derive(Clone, Debug, PartialEq)]
pub enum TextFitStatus {
    /// Measured with the real text renderer (`ibis-office-render`).
    Checked {
        available_width: f64,
        available_height: f64,
        measured_width: f64,
        measured_height: f64,
        overflow_x: f64,
        overflow_y: f64,
        overflows: bool,
    },
    /// Shape has text in a layout mode not yet measured by the text-fit probe (honestly reported).
    Unsupported { reason: &'static str },
    /// Shape has no text box (e.g. picture, line, chart, or shape without a text body).
    NoText,
    /// No text renderer was available in this execution environment (headless service).
    Unavailable { reason: &'static str },
}

/// Per-shape text-fit measurements keyed by `ShapeId.0`.
pub type SlideTextMeasurements = BTreeMap<u64, TextFitStatus>;

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "pptx_get_slide_layout",
            description: "Inspect a slide's layout in points (including unsaved edits): slide dimensions, rotated bounding boxes and edge overflow for visible shapes, overlap candidates distinguished from visual occlusion, and rendered text-fit status when a renderer is available. Returns geometry and numeric fit status only (no text or image).",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[document_id(), ("slide", integer("The slide's number, from 1."))], &["document_id", "slide"]),
            run: get_slide_layout,
        },
        Tool {
            name: "pptx_get_slide_image",
            description: "Render a single slide (including unsaved edits) to a PNG image via the ibisOffice renderer and return it as base64 image content. Explicit call only; never writes files to the user workspace.",
            access: Access::Read,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("slide", integer("The slide's number, from 1.")),
                        ("width", integer("PNG width in pixels (16 to 4096, default 1280).")),
                    ],
                    &["document_id", "slide"],
                )
            },
            run: get_slide_image,
        },
        Tool {
            name: "pptx_replace_slide_markdown",
            description: "Replace a single slide with content built from a Marp Markdown fragment (supports headings, lists, tables, notes, and _layout such as cover/section/columns/comparison/grid/kpi/timeline). Preserves other slides byte-for-byte in Marp decks and records one undo step.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("slide", integer("The slide's number, from 1.")),
                        ("markdown", string("Marp Markdown content for a single slide (no --- slide separator).")),
                        ("layout", string("Optional layout override (cover, section, title-body, body, columns, comparison, grid, kpi, timeline).")),
                    ],
                    &["document_id", "slide", "markdown"],
                )
            },
            run: replace_slide_markdown,
        },
        Tool {
            name: "pptx_export_handout",
            description: "Export a presentation (Marp deck with or without :::handout blocks, or a standard .pptx) as a structured handout .docx document. Excludes presenter notes unless include_notes is true.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("path", string("Output .docx path inside an allowed folder.")),
                        ("include_slide_summary", boolean("Include slide bullet/text/table summaries before handout body (default true).")),
                        ("include_notes", boolean("Include presenter notes in the handout (default false).")),
                        ("include_thumbnails", boolean("Embed rendered slide thumbnails when a renderer is available (default false).")),
                        ("range", string("Optional 1-based slide range such as 1,3-4.")),
                        ("overwrite", boolean("Overwrite an existing output file (default false).")),
                    ],
                    &["document_id", "path"],
                )
            },
            run: export_handout,
        },
        Tool {
            name: "pptx_add_slides_from_folder",
            description: "Generate a deterministic Marp presentation deck from Markdown / OKF notes in an allowed Vault folder, open it as a presentation (returning document_id), and optionally write the generated Marp .md to output_path. Never modifies Vault files; excludes hidden files, symlinks, binaries, draft/private notes and sensitive filenames, and runs PII preflight inspection.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("folder", string("An allowed folder or subfolder under it (default: the only allowed folder).")),
                        ("output_path", string("Optional .md/.markdown path inside an allowed folder to save the generated Marp deck.")),
                        ("overwrite", boolean("Overwrite an existing file at output_path (default false).")),
                        ("query", string("Filter notes by path substring or OKF type:<kind> (same syntax as app_list_folder_files).")),
                        ("max_slides", json!({ "type": "integer", "minimum": 1, "maximum": crate::vault::MAX_SLIDES_LIMIT, "description": "Maximum number of slides in the generated deck (default 20, max 100)." })),
                        ("theme", json!({ "type": "string", "enum": ["default", "gaia", "uncover"], "description": "Built-in Marp theme (default: default, or inherited from index.md)." })),
                        ("sort", json!({ "type": "string", "enum": ["path", "title", "date"], "description": "Deterministic note sort order with path tiebreak (default path)." })),
                        ("title", string("Optional explicit cover title (overrides index.md title).")),
                    ],
                    &[],
                )
            },
            run: add_slides_from_folder,
        },
    ]
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn emu_to_pt(emu: i64) -> f64 {
    emu as f64 / EMU_PER_POINT
}

fn reject_unknown_args(args: &Value, allowed: &[&str]) -> Result<(), ToolError> {
    let Some(map) = args.as_object() else {
        return Err(ToolError::invalid("the arguments are not an object"));
    };
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ToolError::invalid(format!("unknown argument: {key}")));
        }
    }
    Ok(())
}

pub(crate) fn validate_layout_args(args: &Value) -> Result<usize, ToolError> {
    reject_unknown_args(args, &["document_id", "slide"])?;
    args.usize_arg("slide")
}

pub(crate) fn validate_image_args(args: &Value) -> Result<(usize, u32), ToolError> {
    reject_unknown_args(args, &["document_id", "slide", "width"])?;
    let slide = args.usize_arg("slide")?;
    let width = match args.get("width") {
        None | Some(Value::Null) => DEFAULT_IMAGE_WIDTH_PX,
        Some(v) => {
            let n = v.as_u64().ok_or_else(|| ToolError::invalid("width must be an integer between 16 and 4096"))?;
            if n < u64::from(MIN_IMAGE_WIDTH_PX) || n > u64::from(MAX_IMAGE_WIDTH_PX) {
                return Err(ToolError::invalid(format!("width {n} out of range ({MIN_IMAGE_WIDTH_PX}..={MAX_IMAGE_WIDTH_PX})")));
            }
            n as u32
        }
    };
    Ok((slide, width))
}

#[derive(Clone, Copy, Debug)]
struct Aabb {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Aabb {
    fn from_shape(shape: &Shape) -> Self {
        let x = emu_to_pt(shape.frame.x);
        let y = emu_to_pt(shape.frame.y);
        let w = emu_to_pt(shape.frame.width).abs();
        let h = emu_to_pt(shape.frame.height).abs();
        let cx = x + emu_to_pt(shape.frame.width) * 0.5;
        let cy = y + emu_to_pt(shape.frame.height) * 0.5;
        let angle = (f64::from(shape.rotation) / 60_000.0).to_radians();
        let cos = angle.cos().abs();
        let sin = angle.sin().abs();
        let half_w = (w * cos + h * sin) * 0.5;
        let half_h = (w * sin + h * cos) * 0.5;
        Self { left: cx - half_w, top: cy - half_h, right: cx + half_w, bottom: cy + half_h }
    }

    fn width(self) -> f64 {
        (self.right - self.left).max(0.0)
    }

    fn height(self) -> f64 {
        (self.bottom - self.top).max(0.0)
    }

    fn area(self) -> f64 {
        self.width() * self.height()
    }

    fn intersect(self, other: Self) -> Option<Self> {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        let right = self.right.min(other.right);
        let bottom = self.bottom.min(other.bottom);
        if right - left > OVERLAP_EPS_PT && bottom - top > OVERLAP_EPS_PT {
            Some(Self { left, top, right, bottom })
        } else {
            None
        }
    }
}

fn kind_label(shape: &Shape) -> &'static str {
    match &shape.kind {
        ShapeKind::TextBox(_) => "text_box",
        ShapeKind::Auto(_) => "shape",
        ShapeKind::Picture(_) => "picture",
        ShapeKind::Line(_) => "line",
        ShapeKind::Chart(_) => "chart",
        ShapeKind::Table(_) => "table",
        ShapeKind::Placeholder(_) => "placeholder",
        _ => "other",
    }
}

/// Whether `shape` paints an opaque/visible filled surface that can visually occlude shapes behind it.
/// Transparent frames (no fill, alpha=0 solid fill, plain text boxes, placeholders, lines) return `false`
/// so geometric overlap candidates are distinguished from visual occlusion (D2 / R3).
fn has_occluding_fill(shape: &Shape) -> bool {
    match &shape.kind {
        ShapeKind::Auto(a) => match &a.fill {
            Fill::None => false,
            Fill::Solid(c) => c.alpha != ibis_doc_model::Alpha::CLEAR,
            Fill::Linear { stops, .. } | Fill::TileLinear { stops, .. } => stops.iter().any(|s| s.color.alpha != ibis_doc_model::Alpha::CLEAR),
            _ => true,
        },
        ShapeKind::Picture(_) | ShapeKind::Table(_) | ShapeKind::Chart(_) => true,
        ShapeKind::TextBox(_) | ShapeKind::Placeholder(_) | ShapeKind::Line(_) => false,
        _ => false,
    }
}

fn headless_text_fit(shape: &Shape) -> TextFitStatus {
    if matches!(shape.kind, ShapeKind::Table(_)) {
        return TextFitStatus::Unsupported { reason: "table_cells" };
    }
    match shape.text_body() {
        None => TextFitStatus::NoText,
        Some(body) if body.vertical => TextFitStatus::Unsupported { reason: "vertical_text" },
        Some(body) if body.columns > 1 => TextFitStatus::Unsupported { reason: "multi_column" },
        Some(body) if body.warp.is_some() => TextFitStatus::Unsupported { reason: "text_warp" },
        Some(_) => TextFitStatus::Unavailable { reason: "no_renderer" },
    }
}

fn text_fit_json(status: &TextFitStatus) -> Value {
    match status {
        TextFitStatus::Checked {
            available_width,
            available_height,
            measured_width,
            measured_height,
            overflow_x,
            overflow_y,
            overflows,
        } => json!({
            "status": "checked",
            "available_width": round2(*available_width),
            "available_height": round2(*available_height),
            "measured_width": round2(*measured_width),
            "measured_height": round2(*measured_height),
            "overflow_x": round2(*overflow_x),
            "overflow_y": round2(*overflow_y),
            "overflows": overflows,
        }),
        TextFitStatus::Unsupported { reason } => json!({ "status": "unsupported", "reason": reason }),
        TextFitStatus::NoText => json!({ "status": "no_text" }),
        TextFitStatus::Unavailable { reason } => json!({ "status": "unavailable", "reason": reason }),
    }
}

/// Core layout inspection shared by both headless `Service::call` and GUI `LiveHost::call`.
// limit-ok: sized by the live slide's shapes already held in memory
pub(crate) fn slide_layout_json(
    presentation: &Presentation,
    number: usize,
    measured: Option<&SlideTextMeasurements>,
) -> Result<Value, ToolError> {
    let slide: &Slide = slide_at(presentation, number)?;
    let size = presentation.size_of(slide);
    let slide_w = emu_to_pt(size.width);
    let slide_h = emu_to_pt(size.height);
    let slide_area = (slide_w * slide_h).max(1.0);

    let mut hidden_shape_ids: Vec<u64> = Vec::new();
    let mut visible: Vec<(usize, &Shape, Aabb)> = Vec::new();

    for (z, shape) in slide.shapes.iter().enumerate() {
        if slide.hidden_shapes.contains(&shape.id) {
            hidden_shape_ids.push(shape.id.0);
            continue;
        }
        visible.push((z, shape, Aabb::from_shape(shape)));
    }

    let mut shapes_out: Vec<Value> = Vec::with_capacity(visible.len());
    let mut out_of_bounds_count = 0usize;
    let mut text_overflow_count = 0usize;

    for &(z, shape, aabb) in &visible {
        let ov_left = round2((-aabb.left).max(0.0));
        let ov_right = round2((aabb.right - slide_w).max(0.0));
        let ov_top = round2((-aabb.top).max(0.0));
        let ov_bottom = round2((aabb.bottom - slide_h).max(0.0));
        let out_of_bounds = ov_left > 0.0 || ov_right > 0.0 || ov_top > 0.0 || ov_bottom > 0.0;
        if out_of_bounds {
            out_of_bounds_count += 1;
        }
        let fit = match measured {
            Some(map) => map.get(&shape.id.0).cloned().unwrap_or_else(|| headless_text_fit(shape)),
            None => headless_text_fit(shape),
        };
        if matches!(fit, TextFitStatus::Checked { overflows: true, .. }) {
            text_overflow_count += 1;
        }
        shapes_out.push(json!({
            "shape_id": shape.id.0,
            "kind": kind_label(shape),
            "z_order": z,
            "frame": {
                "x": round2(emu_to_pt(shape.frame.x)),
                "y": round2(emu_to_pt(shape.frame.y)),
                "width": round2(emu_to_pt(shape.frame.width)),
                "height": round2(emu_to_pt(shape.frame.height)),
            },
            "rotation": round2(f64::from(shape.rotation) / 60_000.0),
            "bounds": {
                "left": round2(aabb.left),
                "top": round2(aabb.top),
                "right": round2(aabb.right),
                "bottom": round2(aabb.bottom),
                "width": round2(aabb.width()),
                "height": round2(aabb.height()),
            },
            "overflow": {
                "left": ov_left,
                "right": ov_right,
                "top": ov_top,
                "bottom": ov_bottom,
            },
            "out_of_bounds": out_of_bounds,
            "occludes_behind": has_occluding_fill(shape),
            "text_fit": text_fit_json(&fit),
        }));
    }

    let mut overlaps: Vec<Value> = Vec::new();
    for i in 0..visible.len() {
        let (z_back, s_back, a_back) = visible[i];
        let area_back = a_back.area();
        if area_back <= OVERLAP_EPS_PT {
            continue;
        }
        let back_is_background = area_back / slide_area >= BACKGROUND_AREA_RATIO;
        for j in (i + 1)..visible.len() {
            let (z_front, s_front, a_front) = visible[j];
            let area_front = a_front.area();
            if area_front <= OVERLAP_EPS_PT {
                continue;
            }
            let Some(inter) = a_back.intersect(a_front) else { continue };
            let inter_area = inter.area();
            if inter_area <= OVERLAP_EPS_PT {
                continue;
            }
            let occludes = has_occluding_fill(s_front);
            overlaps.push(json!({
                "back_shape_id": s_back.id.0,
                "front_shape_id": s_front.id.0,
                "back_z": z_back,
                "front_z": z_front,
                "intersection": {
                    "x": round2(inter.left),
                    "y": round2(inter.top),
                    "width": round2(inter.width()),
                    "height": round2(inter.height()),
                    "area": round2(inter_area),
                },
                "back_overlap_ratio": round2((inter_area / area_back).min(1.0)),
                "front_overlap_ratio": round2((inter_area / area_front).min(1.0)),
                "occludes": occludes,
                "back_is_background": back_is_background,
            }));
        }
    }

    let text_measurement = if measured.is_some() { "rendered" } else { "unavailable" };
    Ok(json!({
        "slide": number,
        "slide_id": slide.id.0,
        "hidden": slide.hidden,
        "unit": "pt",
        "width": round2(slide_w),
        "height": round2(slide_h),
        "text_measurement": text_measurement,
        "shapes": shapes_out,
        "hidden_shape_ids": hidden_shape_ids,
        "overlaps": overlaps,
        "summary": {
            "visible_shapes": visible.len(),
            "hidden_shapes": hidden_shape_ids.len(),
            "out_of_bounds_shapes": out_of_bounds_count,
            "overlap_candidates": overlaps.len(),
            "occluding_overlaps": overlaps.iter().filter(|o| o["occludes"].as_bool() == Some(true)).count(),
            "text_overflow_shapes": text_overflow_count,
        },
    }))
}

fn get_slide_layout(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let number = validate_layout_args(args)?;
    let open = service.open_document(args.str_arg("document_id")?)?;
    let presentation = presentation_of(open)?;
    slide_layout_json(presentation, number, None)
}

/// Standard RFC 4648 base64 encoding (no external crate dependency).
// limit-ok: input PNG bytes are capped at MAX_IMAGE_PNG_BYTES (16 MiB) before calling encode_base64
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 0x3f) as usize] as char } else { '=' });
    }
    out
}

fn png_dimensions(png: &[u8]) -> Result<(u32, u32), ToolError> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || &png[..8] != PNG_SIG || &png[12..16] != b"IHDR" {
        return Err(ToolError::new("internal", "rendered output is not a valid PNG image"));
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    Ok((w, h))
}

#[cfg(not(target_family = "wasm"))]
fn render_via_exporter(open: &Open, doc_id: &str, number: usize, width: u32, exporter: &Path) -> Result<Vec<u8>, ToolError> {
    // Save the live/unsaved draft into a private temporary directory, export only the requested slide to PNG,
    // read the bytes into memory, and unconditionally remove the temporary directory before returning (R10).
    let bytes = open
        .source
        .save(open.document.presentation(), ibis_formats::SaveOptions::default())
        .map_err(|e| ToolError::new("internal", e.to_string()))?;
    let work = crate::tools_app::make_work_dir(doc_id.trim_start_matches('d'))
        .map_err(|e| ToolError::new("internal", e.to_string()))?;
    let (input_dir, out_dir) = (work.join("in"), work.join("out"));
    let result = (|| -> Result<Vec<u8>, ToolError> {
        std::fs::create_dir(&input_dir).map_err(|e| ToolError::new("internal", e.to_string()))?;
        std::fs::create_dir(&out_dir).map_err(|e| ToolError::new("internal", e.to_string()))?;
        let input = input_dir.join("slide-draft.pptx");
        std::fs::write(&input, &bytes).map_err(|e| ToolError::new("internal", e.to_string()))?;
        let mut command = Command::new(exporter);
        command
            .arg("--export")
            .arg("png")
            .arg("--out-dir")
            .arg(&out_dir)
            .arg("--range")
            .arg(number.to_string())
            .arg("--width")
            .arg(width.to_string())
            .arg(&input)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| ToolError::new("internal", format!("{}: {e}", exporter.display())))?;
        let started = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > std::time::Duration::from_secs(120) => {
                    let _ = child.kill();
                    return Err(ToolError::new("internal", "slide image rendering timed out"));
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
                Err(e) => return Err(ToolError::new("internal", e.to_string())),
            }
        };
        if !status.success() {
            let mut message = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut stderr, &mut message);
            }
            return Err(ToolError::new("internal", format!("slide image export failed: {}", message.trim())));
        }
        let mut made: Vec<_> = std::fs::read_dir(&out_dir)
            .map_err(|e| ToolError::new("internal", e.to_string()))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
            .collect();
        made.sort();
        let png_path = made.into_iter().next().ok_or_else(|| ToolError::new("internal", "slide image export wrote no PNG"))?;
        std::fs::read(&png_path).map_err(|e| ToolError::new("internal", e.to_string()))
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(target_family = "wasm")]
fn render_via_exporter(_open: &Open, _doc_id: &str, _number: usize, _width: u32, _exporter: &Path) -> Result<Vec<u8>, ToolError> {
    Err(ToolError::new("unsupported_operation", "pptx_get_slide_image is not supported via external exporter in the browser"))
}

/// Core slide-image response builder shared by headless `Service::call` and GUI `LiveHost::call`.
pub(crate) fn slide_image_json(
    open: &Open,
    doc_id: &str,
    number: usize,
    width: u32,
    exporter: Option<&Path>,
    rendered_png: Option<Vec<u8>>,
    limits: &Limits,
) -> Result<Value, ToolError> {
    let presentation = presentation_of(open)?;
    let slide = slide_at(presentation, number)?;
    let png = match rendered_png {
        Some(bytes) => bytes,
        None => match exporter {
            Some(prog) => render_via_exporter(open, doc_id, number, width, prog)?,
            None => {
                return Err(ToolError::new(
                    "unsupported_operation",
                    "pptx_get_slide_image requires the ibisOffice renderer or exporter (unavailable in this environment)",
                ));
            }
        },
    };
    let max_bytes = (limits.max_file_size as usize).min(MAX_IMAGE_PNG_BYTES);
    if png.len() > max_bytes {
        return Err(ToolError::new("file_too_large", format!("rendered slide image ({} bytes) exceeds limit ({max_bytes} bytes)", png.len())));
    }
    let (px_w, px_h) = png_dimensions(&png)?;
    Ok(json!({
        "slide": number,
        "slide_id": slide.id.0,
        "mime_type": "image/png",
        "width": px_w,
        "height": px_h,
        "bytes": png.len(),
        "data_base64": encode_base64(&png),
    }))
}

fn get_slide_image(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let (number, width) = validate_image_args(args)?;
    let doc_id = args.str_arg("document_id")?.to_string();
    let exporter = service.exporter.clone();
    let limits = service.limits.clone();
    let open = service.open_document(&doc_id)?;
    slide_image_json(open, &doc_id, number, width, exporter.as_deref(), None, &limits)
}

/// Update `origin` in place after replacing slide `slide_id` with `replacement_markdown` (keeping every other slide's bytes untouched).
fn updated_marp_origin(
    origin: &ibis_doc_model::marp::MarpOrigin,
    slide_id: ibis_doc_model::SlideId,
    replacement_markdown: &str,
    built: &ibis_formats::marp::build::BuiltSlide,
) -> Option<Arc<ibis_doc_model::marp::MarpOrigin>> {
    let pos = origin.slides.iter().position(|s| s.id == slide_id)?;
    let old_range = origin.slides[pos].range.clone();
    if old_range.start > old_range.end
        || old_range.end > origin.text.len()
        || !origin.text.is_char_boundary(old_range.start)
        || !origin.text.is_char_boundary(old_range.end)
    {
        return None;
    }
    let has_separator_after = !origin.slides[pos].separator.is_empty();
    let normalized = if has_separator_after {
        format!("\n{}\n\n", replacement_markdown.trim())
    } else {
        format!("\n{}\n", replacement_markdown.trim())
    };
    // limit-ok: bounded by already-open Marp deck text plus MAX_SLIDE_MARKDOWN_BYTES validated by caller
    let mut new_text = String::with_capacity(origin.text.len().saturating_sub(old_range.len()) + normalized.len());
    new_text.push_str(&origin.text[..old_range.start]);
    new_text.push_str(&normalized);
    new_text.push_str(&origin.text[old_range.end..]);
    let delta = normalized.len() as isize - old_range.len() as isize;
    let shift = |offset: usize| -> usize {
        if offset >= old_range.end {
            (offset as isize + delta).max(0) as usize
        } else {
            offset
        }
    };
    let mut next = origin.clone();
    next.text = new_text;
    next.fitted = false;
    for (idx, slide_origin) in next.slides.iter_mut().enumerate() {
        if idx == pos {
            slide_origin.range = old_range.start..(old_range.start + normalized.len());
            slide_origin.separator = shift(slide_origin.separator.start)..shift(slide_origin.separator.end);
            slide_origin.built = built.slide.clone();
            slide_origin.roles = built.roles.clone();
            slide_origin.handouts = built.handouts.clone();
            slide_origin.diagrams = built.diagrams.clone();
        } else {
            slide_origin.range = shift(slide_origin.range.start)..shift(slide_origin.range.end);
            slide_origin.separator = shift(slide_origin.separator.start)..shift(slide_origin.separator.end);
        }
    }
    Some(Arc::new(next))
}

fn replace_slide_markdown(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    reject_unknown_args(args, &["document_id", "slide", "markdown", "layout"])?;
    let doc_id = args.str_arg("document_id")?.to_string();
    let number = args.usize_arg("slide")?;
    let markdown = args.str_arg("markdown")?;
    if markdown.len() > MAX_SLIDE_MARKDOWN_BYTES {
        return Err(ToolError::invalid(format!("markdown exceeds {MAX_SLIDE_MARKDOWN_BYTES} bytes")));
    }
    let layout_override = args.opt_str("layout")?.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let split = ibis_formats::marp::parse::split_slides(markdown, None, 0);
    if split.len() > 1 {
        return Err(ToolError::invalid("markdown must describe a single slide (found multiple slides separated by ---)"));
    }
    // If an explicit `layout` argument was passed without a `_layout` directive in `markdown`, prepend one so saving as Markdown preserves it.
    let effective_markdown = match &layout_override {
        Some(layout) if !ibis_formats::marp::parse::read_slide(markdown).directives.iter().any(|(k, _)| k.trim_start_matches('_') == "layout") => {
            format!("<!-- _layout: {layout} -->\n\n{}", markdown.trim())
        }
        _ => markdown.to_string(),
    };
    let (built, marp_command) = {
        let open = service.open_document(&doc_id)?;
        let slide = slide_at(presentation_of(open)?, number)?;
        let slide_id = slide.id;
        let existing_origin = open.document.presentation().marp.clone();
        let base_dir = open.path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf);
        let built = ibis_formats::marp::build::build_single_slide(
            open.document.ids(),
            slide_id,
            number - 1,
            &effective_markdown,
            layout_override.as_deref(),
            base_dir.as_deref(),
        );
        // The slide as opening the deck's Markdown makes it (read back through the deck's package, as `marp::open` makes every slide): else saving the deck as
        // its Markdown takes the built slide's own shapes for edits the Markdown cannot say (K0284).
        let mut built = built;
        let mut deck = open.document.presentation().clone();
        deck.slides[number - 1] = built.slide.clone();
        if let Some(read) = ibis_formats::marp::as_opened(&open.source, &deck, slide_id) {
            built.slide = read;
        }
        let marp_cmd = existing_origin
            .as_deref()
            .and_then(|o| updated_marp_origin(o, slide_id, &effective_markdown, &built))
            .map(|origin| DocCommand::SetMarpOrigin { origin: Some(origin) });
        (built, marp_cmd)
    };
    let shape_count = built.slide.shapes.len();
    let layout = built.layout;
    let slide_id = built.slide.id.0;
    let mut commands = vec![DocCommand::SetSlide { slide: built.slide }];
    if let Some(cmd) = marp_command {
        commands.push(cmd);
    }
    pptx_edit(
        service,
        &doc_id,
        commands,
        json!({
            "slide": number,
            "slide_id": slide_id,
            "layout": layout,
            "shape_count": shape_count,
        }),
    )
}

pub(crate) struct HandoutArgs {
    pub path: String,
    pub include_slide_summary: bool,
    pub include_notes: bool,
    pub include_thumbnails: bool,
    pub slides: Option<Vec<usize>>,
    pub overwrite: bool,
}

fn parse_slide_range(spec: &str, max: usize) -> Result<Vec<usize>, ToolError> {
    if spec.is_empty() || !spec.bytes().all(|b| b.is_ascii_digit() || b == b',' || b == b'-') {
        return Err(ToolError::invalid("range is slide numbers from 1, like 1,3-4"));
    }
    let mut out = Vec::new();
    for part in spec.split(',') {
        if part.is_empty() {
            return Err(ToolError::invalid("range has an empty item"));
        }
        if let Some((a, b)) = part.split_once('-') {
            let start: usize = a.parse().map_err(|_| ToolError::invalid(format!("invalid range start: {a}")))?;
            let end: usize = b.parse().map_err(|_| ToolError::invalid(format!("invalid range end: {b}")))?;
            if start == 0 || end < start || end > max {
                return Err(ToolError::invalid(format!("slide range {start}-{end} out of bounds (1..={max})")));
            }
            for n in start..=end {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        } else {
            let n: usize = part.parse().map_err(|_| ToolError::invalid(format!("invalid slide number: {part}")))?;
            if n == 0 || n > max {
                return Err(ToolError::invalid(format!("slide {n} out of bounds (1..={max})")));
            }
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    Ok(out)
}

pub(crate) fn validate_handout_args(args: &Value, slide_count: usize) -> Result<HandoutArgs, ToolError> {
    reject_unknown_args(
        args,
        &[
            "document_id",
            "path",
            "include_slide_summary",
            "include_notes",
            "include_thumbnails",
            "range",
            "overwrite",
            "expected_revision",
        ],
    )?;
    let path = args.str_arg("path")?.to_string();
    let include_slide_summary = args.opt_bool("include_slide_summary")?.unwrap_or(true);
    let include_notes = args.opt_bool("include_notes")?.unwrap_or(false);
    let include_thumbnails = args.opt_bool("include_thumbnails")?.unwrap_or(false);
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    let slides = match args.opt_str("range")? {
        Some(spec) => Some(parse_slide_range(spec.trim(), slide_count)?),
        None => None,
    };
    Ok(HandoutArgs {
        path,
        include_slide_summary,
        include_notes,
        include_thumbnails,
        slides,
        overwrite,
    })
}

pub(crate) fn export_handout_with_thumbnails(
    allow_dirs: &[std::path::PathBuf],
    exporter: Option<&Path>,
    open: &Open,
    doc_id: &str,
    parsed: &HandoutArgs,
    thumbnails: Vec<(usize, Vec<u8>)>,
) -> Result<Value, ToolError> {
    let presentation = presentation_of(open)?;
    let target = paths::resolve(
        allow_dirs,
        &parsed.path,
        &[ibis_doc_model::document_types::EXT_DOCX],
        false,
    )?;
    if target.exists() && !parsed.overwrite {
        return Err(ToolError::new(
            "already_exists",
            format!("{} already exists (pass overwrite: true)", target.display()),
        ));
    }
    let mut final_thumbs = thumbnails;
    if parsed.include_thumbnails && final_thumbs.is_empty() {
        if let Some(exporter) = exporter {
            let slide_numbers: Vec<usize> = match &parsed.slides {
                Some(list) => list.clone(),
                None => (1..=presentation.slides.len()).collect(),
            };
            for n in slide_numbers {
                let png = render_via_exporter(open, doc_id, n, 640, exporter)?;
                final_thumbs.push((n, png));
            }
        }
    }
    let base_dir = open.path.parent().filter(|p| !p.as_os_str().is_empty());
    let result = ibis_formats::marp::handout::export_handout_docx(
        presentation,
        &ibis_formats::marp::handout::HandoutOptions {
            base_dir,
            include_slide_summary: parsed.include_slide_summary,
            include_notes: parsed.include_notes,
            thumbnails: final_thumbs,
            slides: parsed.slides.clone(),
        },
    )
    .map_err(|e| ToolError::new("internal", e.to_string()))?;

    #[cfg(not(target_family = "wasm"))]
    {
        std::fs::write(&target, &result.docx_bytes)
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", target.display())))?;
        Ok(json!({
            "path": paths::shown(&target),
            "slide_count": result.slide_count,
            "handout_block_count": result.handout_block_count,
            "bytes": result.docx_bytes.len(),
        }))
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (&target, &result);
        Err(ToolError::new(
            "unsupported_operation",
            "pptx_export_handout cannot write local files in the browser; use the Export Handout menu command",
        ))
    }
}

fn export_handout(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let doc_id = args.str_arg("document_id")?.to_string();
    let slide_count = presentation_of(service.open_document(&doc_id)?)?.slides.len();
    let parsed = validate_handout_args(args, slide_count)?;
    let allow_dirs = service.allow_dirs.clone();
    let exporter = service.exporter.clone();
    let open = service.open_document(&doc_id)?;
    export_handout_with_thumbnails(&allow_dirs, exporter.as_deref(), open, &doc_id, &parsed, Vec::new())
}

fn add_slides_from_folder(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let options = crate::vault::parse_options(args).map_err(crate::tools_app::refused)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    let output_target = match args.opt_str("output_path")? {
        Some(raw) => {
            let md_exts = ibis_formats::document_types::subset_extensions(
                ibis_formats::document_types::PickerSubset::Markdown,
            );
            let target = paths::resolve(&service.allow_dirs, raw, md_exts, false)?;
            if target.exists() && !overwrite {
                return Err(ToolError::new(
                    "already_exists",
                    format!("{} already exists (pass overwrite: true)", target.display()),
                ));
            }
            Some(target)
        }
        None => None,
    };

    if service.documents.len() >= service.limits.max_documents {
        return Err(ToolError::new(
            "out_of_range",
            format!("{} documents are open already; close one first", service.documents.len()),
        ));
    }

    let root = crate::tools_app::folder_root(service, args)?;
    let result = crate::vault::generate_deck(&crate::folder::DiskFolder(&root), &options)
        .map_err(crate::tools_app::refused)?;

    let (doc_path, shown_output, fingerprint, revision) = match output_target {
        Some(target) => {
            #[cfg(not(target_family = "wasm"))]
            {
                std::fs::write(&target, result.markdown.as_bytes())
                    .map_err(|e| ToolError::new("internal", format!("{}: {e}", target.display())))?;
                let shown = paths::shown(&target);
                let fp = Fingerprint::of_file(&target, result.markdown.as_bytes());
                (
                    target,
                    Some(shown),
                    fp,
                    RevisionInfo { kind: "working_tree", commit: None, path: None },
                )
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = target;
                return Err(ToolError::new(
                    "unsupported_operation",
                    "pptx_add_slides_from_folder cannot write output_path in the browser; omit output_path",
                ));
            }
        }
        None => (
            PathBuf::new(),
            None::<String>,
            Fingerprint { size: result.markdown.len() as u64, modified: None, sha256: [0; 32] },
            RevisionInfo { kind: "new", commit: None, path: None },
        ),
    };

    let mut document = Document::new(result.opened.presentation.clone());
    if let Some(ref shown) = shown_output {
        document.set_file(Some(shown.clone()));
    }
    document.reset_history();
    let id = service.new_document_id();
    let states = vec![Open::first_state(&fingerprint)];
    let open = Open {
        kind: ibis_formats::Kind::Presentation,
        document,
        source: result.opened.source.clone(),
        path: doc_path,
        fingerprint,
        signed: false,
        has_macros: false,
        revision,
        states,
        redo_states: Vec::new(),
        states_first: 0,
        pinned: false,
        live: false,
        seen_serial: 0,
    };
    service.documents.insert(id.clone(), open);

    Ok(crate::vault::result_metadata_json(
        &result,
        Some(&id),
        shown_output.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encodes_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }
}
