// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing shapes of a sheet as ODF shapes in the cell they start in (ODF 1.3 chapter 10): rectangles, ellipses,
//! rounded rectangles and the other presets (`draw:custom-shape`), text boxes (a frame with `draw:text-box`) and
//! straight lines (`draw:line`), with their fill, outline and text.

use ibis_doc_model::{AutoShape, Fill, Geometry, Shape, ShapeKind, Stroke, TextAlign, TextBody, VerticalAnchor};

use super::{cm, esc};

fn hex(rgb: ibis_doc_model::Rgb) -> String {
    format!("#{:06x}", rgb.0)
}

/// The style of a shape: its fill, outline and the text's look.
fn style_xml(name: &str, fill: &Fill, stroke: Option<&Stroke>, text: Option<&TextBody>) -> String {
    let mut g = String::new();
    match fill {
        Fill::Solid(c) => {
            g.push_str(&format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c.rgb)));
            if !c.alpha.is_opaque() {
                g.push_str(&format!(" draw:opacity=\"{}\"", crate::odp_style::opacity_percent(c.alpha.ooxml())));
            }
        }
        _ => g.push_str(" draw:fill=\"none\""),
    }
    match stroke {
        Some(s) => {
            g.push_str(&format!(" draw:stroke=\"{}\" svg:stroke-width=\"{}\" svg:stroke-color=\"{}\"", if s.dashed { "dash" } else { "solid" }, cm(s.width.max(1)), hex(s.color.rgb)));
            if !s.color.alpha.is_opaque() {
                g.push_str(&format!(" svg:stroke-opacity=\"{}\"", crate::odp_style::opacity_percent(s.color.alpha.ooxml())));
            }
        }
        None => g.push_str(" draw:stroke=\"none\""),
    }
    let (mut para, mut t) = (String::new(), String::new());
    if let Some(body) = text {
        g.push_str(match body.anchor {
            VerticalAnchor::Top => " draw:textarea-vertical-align=\"top\"",
            VerticalAnchor::Middle => " draw:textarea-vertical-align=\"middle\"",
            VerticalAnchor::Bottom => " draw:textarea-vertical-align=\"bottom\"",
        });
        let run = body.paragraphs.iter().flat_map(|p| p.runs.iter()).next().map(|r| &r.style);
        let size = run.and_then(|r| r.font_size).unwrap_or(body.style.font_size);
        let bold = run.and_then(|r| r.bold).unwrap_or(body.style.bold);
        let color = run.and_then(|r| r.color).unwrap_or(body.style.color);
        t.push_str(&format!(" fo:font-size=\"{}pt\" fo:color=\"{}\"", size as f64 / 100.0, hex(color)));
        if bold {
            t.push_str(" fo:font-weight=\"bold\"");
        }
        let align = body.paragraphs.first().and_then(|p| p.align).unwrap_or(body.style.align);
        para.push_str(match align {
            TextAlign::Center => " fo:text-align=\"center\"",
            TextAlign::Right => " fo:text-align=\"end\"",
            TextAlign::Justify | TextAlign::Distributed => " fo:text-align=\"justify\"",
            TextAlign::Left => " fo:text-align=\"start\"",
        });
    }
    format!("<style:style style:name=\"{name}\" style:family=\"graphic\" style:parent-style-name=\"standard\"><style:graphic-properties{g}/><style:paragraph-properties{para}/><style:text-properties{t}/></style:style>")
}

fn paragraphs(text: Option<&TextBody>) -> String {
    match text {
        Some(body) => body.paragraphs.iter().map(|p| format!("<text:p>{}</text:p>", esc(&p.runs.iter().map(|r| r.text.as_str()).collect::<String>()))).collect(),
        None => "<text:p/>".to_string(),
    }
}

fn custom_shape(a: &AutoShape) -> Option<String> {
    let ty = match &a.geometry {
        Geometry::Rect => "rectangle".to_string(),
        Geometry::RoundRect { .. } => "round-rectangle".to_string(),
        Geometry::Ellipse => "ellipse".to_string(),
        Geometry::Formula(f) => format!("ooxml-{}", f.preset.as_deref()?),
    };
    Some(ty)
}

fn enhanced_path_for(ty: &str) -> &'static str {
    match ty {
        "rectangle" | "ooxml-rect" => " M 0 0 L 21600 0 21600 21600 0 21600 Z N",
        "round-rectangle" | "ooxml-roundRect" => " M 3600 0 L 18000 0 Q 21600 0 21600 3600 L 21600 18000 Q 21600 21600 18000 21600 L 3600 21600 Q 0 21600 0 18000 L 0 3600 Q 0 0 3600 0 Z N",
        "ellipse" | "ooxml-ellipse" => " U 10800 10800 10800 10800 0 360 Z N",
        "ooxml-rightArrow" | "right-arrow" => " M 0 5400 L 13500 5400 13500 0 21600 10800 13500 21600 13500 16200 0 16200 Z N",
        _ => " M 0 0 L 21600 0 21600 21600 0 21600 Z N",
    }
}

/// The XML of `shape` placed with `(x, y)` its offset in its cell, `end` its end-cell anchor
/// (`(table:end-cell-address, end_x, end_y)` without leading `$` for Excel 365 compatibility, ODF-S6),
/// and the name of the style it needs (appended to `styles`); `None` for a shape that is not a drawing shape.
pub(super) fn shape_xml(
    shape: &Shape,
    style_prefix: &str,
    index: usize,
    x: i64,
    y: i64,
    end: (&str, i64, i64),
    styles: &mut String,
) -> Option<String> {
    let f = shape.frame;
    let style = format!("{style_prefix}{index}");
    let z = format!(
        "draw:z-index=\"{index}\" draw:name=\"Shape {index}\" draw:style-name=\"{style}\" table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\"",
        esc(end.0),
        cm(end.1),
        cm(end.2)
    );
    match &shape.kind {
        ShapeKind::Auto(a) => {
            let ty = custom_shape(a)?;
            let path = enhanced_path_for(&ty).trim();
            styles.push_str(&style_xml(&style, &a.fill, a.stroke.as_ref(), a.text.as_ref()));
            Some(format!(
                "<draw:custom-shape {z} svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\">{}<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:type=\"{ty}\" draw:enhanced-path=\"{path}\"/></draw:custom-shape>",
                cm(f.width),
                cm(f.height),
                cm(x),
                cm(y),
                paragraphs(a.text.as_ref())
            ))
        }
        ShapeKind::TextBox(body) => {
            styles.push_str(&style_xml(&style, &Fill::None, None, Some(body)));
            Some(format!("<draw:frame {z} svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\"><draw:text-box>{}</draw:text-box></draw:frame>", cm(f.width), cm(f.height), cm(x), cm(y), paragraphs(Some(body))))
        }
        ShapeKind::Line(stroke) => {
            styles.push_str(&style_xml(&style, &Fill::None, Some(stroke), None));
            let (y1, y2) = if shape.flip_v { (y + f.height, y) } else { (y, y + f.height) };
            let (x1, x2) = if shape.flip_h { (x + f.width, x) } else { (x, x + f.width) };
            Some(format!("<draw:line {z} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\"><text:p/></draw:line>", cm(x1), cm(y1), cm(x2), cm(y2)))
        }
        _ => None,
    }
}
