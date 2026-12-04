// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A run with Word's text effects (`w14:textFill`, `w14:textOutline`, `w14:shadow`, `w14:reflection`, `w14:glow`, `w14:props3d`) is drawn as a shape of its glyphs' outlines, which
//! the shape drawing already gives a gradient fill, an outline, a shadow, a reflection, a glow and a bevel (GitHub issue #309).

use std::sync::Arc;

use gpui_kit::*;
use ibis_doc_model::{AutoShape, Color, EmuRect, Fill, Geometry, GradientStop, Shape, ShapeId, ShapeKind, Stroke, TextEffects};
use ibis_doc_model::{FormulaGeometry, GeometryDef, GeometryPath, PathFill, PathOp};

use crate::flow_layout::Item;
use crate::render::shape_view::{GlyphCommand, Resources};

const EMU_PER_POINT: f32 = 12_700.0;

/// The shape of the glyphs of `text` (each at its `offsets` from `x0`, on the baseline `y_base`) with the effects `e`, over the run's line box (the gradient's frame). `None` when a
/// glyph has no outline in the typeface's file (the text is then drawn as text).
pub(crate) fn effect_item(res: &Resources, e: &TextEffects, x0: f32, y_base: f32, text: &str, offsets: &[f32], font: &Font, size: f32, color: Hsla) -> Option<Vec<Item>> {
    let (ascent, descent, _) = res.line_metrics(font);
    let (top, height) = (y_base - ascent * size, (ascent + descent) * size);
    let mut ops: Vec<PathOp> = Vec::new();
    let mut right = 0.0f32;
    let n = |v: f32| ((v * EMU_PER_POINT).round() as i64).to_string();
    for (c, at) in text.chars().zip(offsets.iter()) {
        if c.is_whitespace() {
            continue;
        }
        let (commands, advance, file_italic) = res.glyph_outline(font, c)?;
        // An italic the typeface has no file for is slanted as Windows slants it (a synthesized oblique: the glyph sheared by a fifth of its height).
        let shear = if font.style == FontStyle::Italic && !file_italic { 0.2 } else { 0.0 };
        right = right.max(at + advance * size);
        // A glyph's point in the box: x from the box's left, y from its top (the outline's y is up from the baseline).
        let pt = |gx: f32, gy: f32| (n(at + (gx + shear * gy) * size), n(ascent * size - gy * size));
        for command in commands {
            match command {
                GlyphCommand::Move(x, y) => {
                    let (x, y) = pt(x, y);
                    ops.push(PathOp::MoveTo(x, y));
                }
                GlyphCommand::Line(x, y) => {
                    let (x, y) = pt(x, y);
                    ops.push(PathOp::LineTo(x, y));
                }
                GlyphCommand::Quad(x1, y1, x, y) => {
                    let ((x1, y1), (x, y)) = (pt(x1, y1), pt(x, y));
                    ops.push(PathOp::QuadTo([x1, y1, x, y]));
                }
                GlyphCommand::Cubic(x1, y1, x2, y2, x, y) => {
                    let ((x1, y1), (x2, y2), (x, y)) = (pt(x1, y1), pt(x2, y2), pt(x, y));
                    ops.push(PathOp::CubicTo([x1, y1, x2, y2, x, y]));
                }
                GlyphCommand::Close => ops.push(PathOp::Close),
            }
        }
    }
    if ops.is_empty() {
        return None;
    }
    let width = offsets.last().map_or(0.0, |o| *o).max(right);
    let (w_emu, h_emu) = ((width * EMU_PER_POINT).round() as i64, (height * EMU_PER_POINT).round() as i64);
    let def = GeometryDef { paths: vec![GeometryPath { width: w_emu, height: h_emu, fill: PathFill::Normal, stroke: true, ops }], ..Default::default() };
    let geometry = Geometry::Formula(FormulaGeometry { preset: None, adjust: Vec::new(), def: Arc::new(def) });

    let rgba: Rgba = color.into();
    let run_color = Color::opaque(ibis_doc_model::Rgb::from_rgb((rgba.r * 255.0).round() as u8, (rgba.g * 255.0).round() as u8, (rgba.b * 255.0).round() as u8));
    let fill = if e.no_fill {
        Fill::None
    } else if let Some((stops, angle)) = &e.gradient {
        let stops = stops.iter().map(|(position, rgb)| GradientStop { position: *position, color: Color::opaque(*rgb) }).collect();
        if e.gradient_path {
            // A path gradient (`w14:path="circle"`) runs from the middle (`fillToRect` all 50 %) out.
            Fill::Path { path: ibis_doc_model::GradientPath::Circle, focus: [50_000; 4], stops }
        } else {
            Fill::Linear { angle: *angle, scaled: false, stops }
        }
    } else if let Some((rgb, alpha)) = e.solid_fill {
        Fill::Solid(Color { rgb, alpha, theme: None })
    } else {
        Fill::Solid(run_color)
    };
    let stroke = e.outline.map(|(w, rgb)| {
        let mut s = Stroke::solid(Color::opaque(rgb), w);
        s.join = ibis_doc_model::LineJoin::Round;
        if let Some((stops, angle)) = &e.outline_gradient {
            let stops = stops.iter().map(|(position, rgb)| GradientStop { position: *position, color: Color::opaque(*rgb) }).collect();
            s.fill = Some(Fill::Linear { angle: *angle, scaled: false, stops });
        }
        match e.outline_dash {
            Some(dash) => s.with_dash(dash),
            None => s,
        }
    });
    let mut auto = AutoShape::new(geometry.clone(), fill.clone(), stroke);
    auto.shadow = e.shadow.map(|sh| {
        let mut shadow = ibis_doc_model::Shadow::simple(Color { rgb: sh.color, alpha: sh.alpha, theme: None }, sh.blur, sh.distance, sh.direction);
        (shadow.sx, shadow.sy, shadow.kx, shadow.ky, shadow.align) = (sh.sx, sh.sy, sh.kx, sh.ky, sh.align);
        shadow
    });
    // The radius of a text's glow is scaled by the size of the text (`text_glow_scale`, fitted to Windows PowerPoint's glow of text; Word's glow of text is the same engine's).
    let glow_scale = crate::render::rich_text::text_glow_scale(size);
    auto.glow = e.glow.map(|(radius, rgb, alpha)| (Color { rgb, alpha, theme: None }, (radius as f32 * glow_scale).round() as i64));
    // (The bevel is not drawn: Word's PDF of a bevelled text is the plain text.)
    let shape = Shape::new(ShapeId(0), EmuRect::new(0, 0, w_emu, h_emu), ShapeKind::Auto(auto));
    let mut items = vec![Item::Shape { shape: Box::new(shape), x: x0, y: top, w: width, h: height }];
    // A reflection: the glyphs mirrored under the baseline (`dist` below it), their fill fading from `stA` at `stPos` to `endA` at `endPos` of the line's height going down.
    if let Some(r) = e.reflection {
        let base = match &fill {
            Fill::Solid(c) => *c,
            Fill::Linear { stops, .. } => stops.first().map_or(run_color, |s| s.color),
            _ => run_color,
        };
        let alpha = |a: i32| ((base.alpha as f32) * (a as f32 / 100_000.0).clamp(0.0, 1.0)).round() as u8;
        let (start, end) = (Color { alpha: alpha(r.start_alpha), ..base }, Color { alpha: alpha(r.end_alpha), ..base });
        // The shape is flipped, so its gradient runs the other way up: its top is the reflection's bottom.
        // The fade runs over the reflection's own height, from the baseline down (its top in the flipped box is the line's descent below the box's top).
        let below = descent / (ascent + descent);
        let at = |p: i32| ((1.0 - (below + (1.0 - below) * p as f32 / 100_000.0)) * 100_000.0).clamp(0.0, 100_000.0) as u32;
        let stops = vec![
            GradientStop { position: 0, color: end },
            GradientStop { position: at(r.end_pos), color: end },
            GradientStop { position: at(r.start_pos), color: start },
            GradientStop { position: 100_000, color: start },
        ];
        let mut mirrored = AutoShape::new(geometry, Fill::Linear { angle: 5_400_000, scaled: false, stops }, None);
        mirrored.text = None;
        let mut shape = Shape::new(ShapeId(0), EmuRect::new(0, 0, w_emu, h_emu), ShapeKind::Auto(mirrored));
        shape.flip_v = true;
        let gap = r.distance as f32 / EMU_PER_POINT;
        // Mirrored about the baseline (Word's PDF: the feet of a mirrored A touch the text's, `dist` apart).
        items.push(Item::Shape { shape: Box::new(shape), x: x0, y: y_base + gap - descent * size, w: width, h: height });
    }
    Some(items)
}
