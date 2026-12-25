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
/// glyph has no outline in the typeface's file (the text is then drawn as text). `line_above`: how far Word's line of the run reaches above its baseline (points), the length its
/// reflection fades over.
#[allow(clippy::too_many_arguments)]
pub(crate) fn effect_item(res: &Resources, e: &TextEffects, x0: f32, y_base: f32, text: &str, offsets: &[f32], font: &Font, size: f32, line_above: f32, color: Hsla) -> Option<Vec<Item>> {
    let (ascent, descent, _) = res.line_metrics(font);
    let (top, height) = (y_base - ascent * size, (ascent + descent) * size);
    // The glyphs' outlines as commands with their points in the box (x from its left, y from its top, points), drawn as the shape's
    // path (`to_ops`) and, mirrored, as the reflection's.
    let mut outline: Vec<(GlyphCommand, Vec<(f32, f32)>)> = Vec::new();
    let mut right = 0.0f32;
    for (c, at) in text.chars().zip(offsets.iter()) {
        if c.is_whitespace() {
            continue;
        }
        let (commands, advance, file_italic) = res.glyph_outline(font, c)?;
        // An italic the typeface has no file for is slanted as Windows slants it (a synthesized oblique: the glyph sheared by a fifth of its height).
        let shear = if font.style == FontStyle::Italic && !file_italic { 0.2 } else { 0.0 };
        right = right.max(at + advance * size);
        // A glyph's point in the box (the outline's y is up from the baseline).
        let pt = |gx: f32, gy: f32| (at + (gx + shear * gy) * size, ascent * size - gy * size);
        for command in commands {
            let points = match command {
                GlyphCommand::Move(x, y) | GlyphCommand::Line(x, y) => vec![pt(x, y)],
                GlyphCommand::Quad(x1, y1, x, y) => vec![pt(x1, y1), pt(x, y)],
                GlyphCommand::Cubic(x1, y1, x2, y2, x, y) => vec![pt(x1, y1), pt(x2, y2), pt(x, y)],
                GlyphCommand::Close => Vec::new(),
            };
            outline.push((command, points));
        }
    }
    if outline.is_empty() {
        return None;
    }
    let n = |v: f32| ((v * EMU_PER_POINT).round() as i64).to_string();
    let to_ops = |map: &dyn Fn((f32, f32)) -> (f32, f32)| -> Vec<PathOp> {
        outline
            .iter()
            .map(|(command, points)| {
                let p: Vec<String> = points.iter().flat_map(|&q| {
                    let (x, y) = map(q);
                    [n(x), n(y)]
                }).collect();
                match command {
                    GlyphCommand::Move(..) => PathOp::MoveTo(p[0].clone(), p[1].clone()),
                    GlyphCommand::Line(..) => PathOp::LineTo(p[0].clone(), p[1].clone()),
                    GlyphCommand::Quad(..) => PathOp::QuadTo([p[0].clone(), p[1].clone(), p[2].clone(), p[3].clone()]),
                    GlyphCommand::Cubic(..) => PathOp::CubicTo([p[0].clone(), p[1].clone(), p[2].clone(), p[3].clone(), p[4].clone(), p[5].clone()]),
                    GlyphCommand::Close => PathOp::Close,
                }
            })
            .collect()
    };
    let ops = to_ops(&|q| q);    let width = offsets.last().map_or(0.0, |o| *o).max(right);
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
        Fill::Solid(Color { rgb, alpha: ibis_doc_model::Alpha::from_u8(alpha), theme: None })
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
        let mut shadow = ibis_doc_model::Shadow::simple(Color { rgb: sh.color, alpha: ibis_doc_model::Alpha::from_u8(sh.alpha), theme: None }, sh.blur, sh.distance, sh.direction);
        (shadow.sx, shadow.sy, shadow.kx, shadow.ky, shadow.align) = (sh.sx, sh.sy, sh.kx, sh.ky, sh.align);
        shadow
    });
    // The radius of a text's glow is scaled by the size of the text (`text_glow_scale`, fitted to Windows PowerPoint's glow of text; Word's glow of text is the same engine's).
    // A zero-radius glow (`<w14:glow w14:rad="0">`) emits nothing rather than triggering a degenerate `blur_shadow` raster every frame (#461 E).
    let glow_scale = crate::render::rich_text::text_glow_scale(size);
    auto.glow = e.glow.and_then(|(radius, rgb, alpha)| {
        let scaled = (radius as f32 * glow_scale).round() as i64;
        (scaled > 0).then_some((Color { rgb, alpha: ibis_doc_model::Alpha::from_u8(alpha), theme: None }, scaled))
    });
    // (The bevel is not drawn: Word's PDF of a bevelled text is the plain text.)
    let shape = Shape::new(ShapeId(0), EmuRect::new(0, 0, w_emu, h_emu), ShapeKind::Auto(auto));
    let mut items = vec![Item::Shape { shape: Box::new(shape), x: x0, y: top, w: width, h: height }];
    // A reflection: the glyphs mirrored and faded as a text box's are (`text_reflection`, the one rule of both).
    if let Some(r) = e.reflection {
        use crate::render::text_reflection::{reflected_box, reflected_point, reflection_fill};
        let (r_top, r_height) = reflected_box(&r, ascent * size, descent * size, y_base, 1.0);
        let mirrored_ops = to_ops(&|(x, y)| {
            let (mx, my) = reflected_point(&r, (x0 + x, top + y), x0, y_base, 1.0);
            (mx - x0, my - r_top)
        });
        let r_h_emu = (r_height * EMU_PER_POINT).round() as i64;
        let def = GeometryDef { paths: vec![GeometryPath { width: w_emu, height: r_h_emu, fill: PathFill::Normal, stroke: false, ops: mirrored_ops }], ..Default::default() };
        let geometry = Geometry::Formula(FormulaGeometry { preset: None, adjust: Vec::new(), def: Arc::new(def) });
        let faded = reflection_fill(&r, &fill, run_color, ascent * size, descent * size, line_above, width);
        let mut mirrored = AutoShape::new(geometry, faded, None);
        mirrored.text = None;
        let shape = Shape::new(ShapeId(0), EmuRect::new(0, 0, w_emu, r_h_emu), ShapeKind::Auto(mirrored));
        // Under the text.
        items.insert(0, Item::Shape { shape: Box::new(shape), x: x0, y: r_top, w: width, h: r_height });
    }
    Some(items)
}
