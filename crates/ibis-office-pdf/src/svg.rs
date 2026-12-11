// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/272)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A PDF page's scene as an SVG: the one writer, for the Markdown export and for a PDF pasted as a picture (the shell's `pdf_picture`, #362 T54).

use std::fmt::Write as _;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ibis_pdf::{
    DisplayCmd, Error, PdfRect, Result,
    scene::{FillRule, PageScene, PathCmd},
};
use image::ImageEncoder as _;

/// The first page of `pdf` as an SVG, drawn by the interpreter every PDF of the app goes through (`entry`: with the stand-in CJK fonts), the glyphs
/// as outlines; `None` for bytes that are not a PDF or a page that draws nothing. The shell's `pdf_picture` is given this when the app starts.
pub fn picture_svg(pdf: &[u8]) -> Option<String> {
    if !pdf.starts_with(b"%PDF") {
        return None;
    }
    let mut container = ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).ok()?;
    let scene = crate::entry::page_scene(&mut container, 0).ok()?;
    graphics(&scene).ok()?.0
}

fn rect_attrs(rect: PdfRect) -> String {
    format!(
        "x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
        rect.x0,
        rect.y0,
        rect.width(),
        rect.height()
    )
}

fn paint_attrs(kind: &str, color: Option<[u8; 4]>) -> String {
    let Some([r, g, b, alpha]) = color else {
        return format!("{kind}=\"none\"");
    };
    format!(
        "{kind}=\"#{r:02x}{g:02x}{b:02x}\" {kind}-opacity=\"{}\"",
        f32::from(alpha) / 255.0,
    )
}

fn intersect(a: PdfRect, b: PdfRect) -> PdfRect {
    let x = a.x0.max(b.x0);
    let y = a.y0.max(b.y0);
    PdfRect {
        x0: x,
        y0: y,
        x1: a.x1.min(b.x1).max(x),
        y1: a.y1.min(b.y1).max(y),
    }
}

pub(crate) fn page_extent(scene: &PageScene) -> (f32, f32) {
    let (width, height) = (scene.info.crop_box.width(), scene.info.crop_box.height());
    if matches!(scene.info.rotate, 90 | 270) {
        (height, width)
    } else {
        (width, height)
    }
}

/// A page's scene as an SVG (points, the page's top left at the origin): the Markdown export's layer of graphics (its scene has no glyph outlines:
/// the text is written as text), and a PDF pasted as a picture (`picture_svg`: its scene draws the glyphs as outlines); `None` for a page that draws
/// nothing, and the number of images that could not be decoded.
pub(crate) fn graphics(scene: &PageScene) -> Result<(Option<String>, usize)> {
    let mut svg = String::new();
    let (width, height) = page_extent(scene);
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(Error::new(format!(
            "Invalid size on page {}",
            scene.info.index + 1
        )));
    }
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}pt\" height=\"{height}pt\" viewBox=\"0 0 {width} {height}\">",
    );
    let mut has_graphics = false;
    let mut omitted_images = 0;
    let mut clip = None;
    let mut clips = Vec::new();
    let mut groups = 0;
    for (index, command) in scene.display_list.iter().enumerate() {
        match command {
            DisplayCmd::SetClipRect(rect) => {
                clip = *rect;
                continue;
            }
            DisplayCmd::PushClip(rect) => {
                clips.push(clip);
                clip = Some(clip.map_or(*rect, |previous| intersect(previous, *rect)));
                continue;
            }
            DisplayCmd::PopClip => {
                clip = clips.pop().flatten();
                continue;
            }
            DisplayCmd::PushTransparencyGroup { opacity } => {
                let _ = write!(svg, "<g opacity=\"{}\">", opacity.clamp(0.0, 1.0));
                groups += 1;
                continue;
            }
            DisplayCmd::PopTransparencyGroup => {
                if groups > 0 {
                    svg.push_str("</g>");
                    groups -= 1;
                }
                continue;
            }
            DisplayCmd::DrawGlyphRun { .. } | DisplayCmd::DrawStyledGlyphRun { .. } => continue,
            DisplayCmd::DrawImage { rgba, .. } if rgba.is_empty() => {
                omitted_images += 1;
                continue;
            }
            _ => {}
        }
        if let Some(rect) = clip {
            let attrs = rect_attrs(rect);
            let _ = write!(
                svg,
                "<defs><clipPath id=\"clip{index}\"><rect {attrs}/></clipPath></defs><g clip-path=\"url(#clip{index})\">"
            );
        }
        match command {
            DisplayCmd::DrawRect {
                rect,
                fill_rgba: Some(color),
            } => {
                let _ = write!(
                    svg,
                    "<rect {} {}/>",
                    rect_attrs(*rect),
                    paint_attrs("fill", Some(*color))
                );
                has_graphics = true;
            }
            DisplayCmd::DrawPath {
                commands,
                fill_rule,
                fill_rgba,
                stroke_rgba,
                stroke_width,
                ..
            } if !commands.is_empty() && (fill_rgba.is_some() || stroke_rgba.is_some()) => {
                let mut path = String::new();
                for command in commands {
                    let _ = match command {
                        PathCmd::MoveTo(x, y) => write!(path, "M{x} {y} "),
                        PathCmd::LineTo(x, y) => write!(path, "L{x} {y} "),
                        PathCmd::QuadTo(x1, y1, x, y) => write!(path, "Q{x1} {y1} {x} {y} "),
                        PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                            write!(path, "C{x1} {y1} {x2} {y2} {x} {y} ")
                        }
                        PathCmd::Close => write!(path, "Z "),
                    };
                }
                let rule = if *fill_rule == FillRule::EvenOdd {
                    "evenodd"
                } else {
                    "nonzero"
                };
                let _ = write!(
                    svg,
                    "<path d=\"{path}\" fill-rule=\"{rule}\" {} {} stroke-width=\"{stroke_width}\"/>",
                    paint_attrs("fill", *fill_rgba),
                    paint_attrs("stroke", *stroke_rgba)
                );
                has_graphics = true;
            }
            DisplayCmd::DrawImage {
                bounds,
                width,
                height,
                rgba,
            } => {
                let len = u64::from(*width) * u64::from(*height);
                if *width == 0 || *height == 0 || len.checked_mul(4) != Some(rgba.len() as u64) {
                    return Err(Error::new(format!(
                        "Invalid image on page {}",
                        scene.info.index + 1
                    )));
                }
                let mut png = Vec::new();
                image::codecs::png::PngEncoder::new(&mut png)
                    .write_image(rgba, *width, *height, image::ExtendedColorType::Rgba8)
                    .map_err(|error| Error::new(error.to_string()))?;
                let _ = write!(
                    svg,
                    "<image {} preserveAspectRatio=\"none\" xlink:href=\"data:image/png;base64,{}\"/>",
                    rect_attrs(*bounds),
                    STANDARD.encode(png)
                );
                has_graphics = true;
            }
            DisplayCmd::DrawPicture { bounds, width, height, matrix, bytes } => {
                use ibis_pixels::PictureTurn;
                // A writing out is at the picture's own size (the one parameter to change when the resolution of the output is decided: the `None` density below).
                let invalid = || Error::new(format!("Invalid image on page {}", scene.info.index + 1));
                // A turn by an angle is the SVG's own (about the middle of the frame, mirrored first in the file's own frame); a quarter turn and a skew are made as pixels.
                let (read, frame, rotate) = match ibis_pixels::picture_turn(*matrix) {
                    PictureTurn::Frame { centre, size, angle, mirrored } => {
                        let read = ibis_pixels::orient(ibis_pixels::read_at(bytes, None).map_err(|_| invalid())?, mirrored, false, 0);
                        let frame = PdfRect { x0: centre.0 - size.0 / 2.0, y0: centre.1 - size.1 / 2.0, x1: centre.0 + size.0 / 2.0, y1: centre.1 + size.1 / 2.0 };
                        (read, frame, format!(" transform=\"rotate({} {} {})\"", angle.to_degrees(), centre.0, centre.1))
                    }
                    _ => (ibis_pixels::read_placed(bytes, (*width, *height), *matrix, [bounds.x0, bounds.y0, bounds.x1, bounds.y1], None).map_err(|_| invalid())?, *bounds, String::new()),
                };
                let mut png = Vec::new();
                image::codecs::png::PngEncoder::new(&mut png)
                    .write_image(read.as_raw(), read.width(), read.height(), image::ExtendedColorType::Rgba8)
                    .map_err(|error| Error::new(error.to_string()))?;
                let _ = write!(
                    svg,
                    "<image {}{} preserveAspectRatio=\"none\" xlink:href=\"data:image/png;base64,{}\"/>",
                    rect_attrs(frame),
                    rotate,
                    STANDARD.encode(png)
                );
                has_graphics = true;
            }
            _ => {}
        }
        if clip.is_some() {
            svg.push_str("</g>");
        }
    }
    for _ in 0..groups {
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    Ok((has_graphics.then_some(svg), omitted_images))
}
