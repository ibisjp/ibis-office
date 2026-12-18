// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! An SVG written as a one-page vector PDF: its paths as paths, its text as the outlines of the glyphs (usvg lays the text out
//! with the fonts of the computer, as the screen does). The picture of a copy as a picture goes on the clipboard in this form,
//! beside its SVG and its bitmap: Office on the Mac takes a PDF from the pasteboard as a vector picture.

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use usvg::tiny_skia_path;

/// Points in a CSS pixel (72 per inch over 96 per inch).
const POINT_PER_PIXEL: f32 = 72.0 / 96.0;

/// Shared `usvg::Options` for SVG->PDF and SVG->EMF conversion: loads system fonts (when present)
/// plus any runtime fonts registered with `gpui_kit::register_svg_fonts`, and sets generic family
/// fallbacks so `<text>` does not disappear in minimal/sandboxed font environments.
pub(crate) fn svg_usvg_options(load_system_fonts: bool, extra_fonts: &[std::sync::Arc<Vec<u8>>]) -> usvg::Options<'static> {
    let mut options = usvg::Options::default();
    let db = options.fontdb_mut();
    if load_system_fonts {
        db.load_system_fonts();
    }
    for bytes in extra_fonts {
        db.load_font_source(usvg::fontdb::Source::Binary(bytes.clone()));
    }
    let fallback = db.faces().find_map(|f| f.families.first().map(|(name, _)| name.clone()));
    if let Some(fallback) = fallback {
        for family in [usvg::fontdb::Family::SansSerif, usvg::fontdb::Family::Serif, usvg::fontdb::Family::Monospace, usvg::fontdb::Family::Cursive, usvg::fontdb::Family::Fantasy] {
            let query = usvg::fontdb::Query { families: &[family], ..Default::default() };
            if db.query(&query).is_none() {
                match family {
                    usvg::fontdb::Family::SansSerif => db.set_sans_serif_family(&fallback),
                    usvg::fontdb::Family::Serif => db.set_serif_family(&fallback),
                    usvg::fontdb::Family::Monospace => db.set_monospace_family(&fallback),
                    usvg::fontdb::Family::Cursive => db.set_cursive_family(&fallback),
                    usvg::fontdb::Family::Fantasy => db.set_fantasy_family(&fallback),
                    _ => {}
                }
            }
        }
    }
    options
}

/// The PDF of `svg`, a page as large as the SVG is (an SVG unit is a CSS pixel, 1/96 inch; a PDF's is a point, 1/72 inch), or
/// `None` for an SVG that cannot be read or has no size.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn svg_to_pdf(svg: &str) -> Option<Vec<u8>> {
    let extra = gpui_kit::registered_svg_fonts();
    let options = svg_usvg_options(true, &extra);
    svg_to_pdf_with_options(svg, &options)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn svg_to_pdf_with_options(svg: &str, options: &usvg::Options<'_>) -> Option<Vec<u8>> {
    let tree = usvg::Tree::from_str(svg, options).ok()?;
    let size = tree.size();
    let mut document = Document::new();
    {
        let mut page = document.start_page_with(PageSettings::from_wh(size.width() * POINT_PER_PIXEL, size.height() * POINT_PER_PIXEL)?);
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(POINT_PER_PIXEL, POINT_PER_PIXEL));
        draw_group(&mut surface, tree.root());
        surface.pop();
        surface.finish();
        page.finish();
    }
    document.finish().ok()
}

fn transform(t: tiny_skia_path::Transform) -> Transform {
    Transform::from_row(t.sx, t.ky, t.kx, t.sy, t.tx, t.ty)
}

/// `path` with `by` applied to its points, added to `out`.
fn add_path(out: &mut PathBuilder, path: &tiny_skia_path::Path, by: tiny_skia_path::Transform) {
    use tiny_skia_path::PathSegment;
    let map = |p: tiny_skia_path::Point| {
        let mut p = p;
        by.map_point(&mut p);
        (p.x, p.y)
    };
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => out.move_to(map(p).0, map(p).1),
            PathSegment::LineTo(p) => out.line_to(map(p).0, map(p).1),
            PathSegment::QuadTo(c, p) => out.quad_to(map(c).0, map(c).1, map(p).0, map(p).1),
            PathSegment::CubicTo(c1, c2, p) => out.cubic_to(map(c1).0, map(c1).1, map(c2).0, map(c2).1, map(p).0, map(p).1),
            PathSegment::Close => out.close(),
        }
    }
}

/// The outline of a clip path (its paths, in its own space) as one path.
fn clip_outline(group: &usvg::Group, by: tiny_skia_path::Transform, out: &mut PathBuilder, depth: usize) {
    // See `MAX_GROUP_NESTING`: a clip path nested deeper is left out rather than followed to the end of the stack (GitHub issues #350, #351).
    if depth > crate::svg_emf::MAX_GROUP_NESTING {
        return;
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => clip_outline(g, by.pre_concat(g.transform()), out, depth + 1),
            usvg::Node::Path(p) => add_path(out, p.data(), by),
            _ => {}
        }
    }
}

fn opacity(o: usvg::Opacity) -> NormalizedF32 {
    NormalizedF32::new(o.get()).unwrap_or(NormalizedF32::ONE)
}

fn color(paint: &usvg::Paint) -> Option<rgb::Color> {
    match paint {
        usvg::Paint::Color(c) => Some(rgb::Color::new(c.red, c.green, c.blue)),
        // Gradients and patterns are not in what the sheet's SVG draws.
        _ => None,
    }
}

fn draw_group(surface: &mut Surface, group: &usvg::Group) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => draw_nested(surface, g),
            usvg::Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let mut builder = PathBuilder::new();
                add_path(&mut builder, p.data(), tiny_skia_path::Transform::identity());
                let Some(path) = builder.finish() else { continue };
                match p.fill().and_then(|f| color(f.paint()).map(|c| (c, f))) {
                    Some((paint, fill)) => surface.set_fill(Some(Fill {
                        paint: paint.into(),
                        opacity: opacity(fill.opacity()),
                        rule: if fill.rule() == usvg::FillRule::EvenOdd { FillRule::EvenOdd } else { FillRule::NonZero },
                    })),
                    None => surface.set_fill(None),
                }
                match p.stroke().and_then(|s| color(s.paint()).map(|c| (c, s))) {
                    Some((paint, stroke)) => surface.set_stroke(Some(Stroke {
                        paint: paint.into(),
                        width: stroke.width().get(),
                        opacity: opacity(stroke.opacity()),
                        line_cap: match stroke.linecap() {
                            usvg::LineCap::Butt => LineCap::Butt,
                            usvg::LineCap::Round => LineCap::Round,
                            usvg::LineCap::Square => LineCap::Square,
                        },
                        line_join: match stroke.linejoin() {
                            usvg::LineJoin::Round => LineJoin::Round,
                            usvg::LineJoin::Bevel => LineJoin::Bevel,
                            _ => LineJoin::Miter,
                        },
                        miter_limit: stroke.miterlimit().get(),
                        dash: stroke.dasharray().map(|d| StrokeDash { array: d.to_vec(), offset: stroke.dashoffset() }),
                    })),
                    None => surface.set_stroke(None),
                }
                surface.draw_path(&path);
            }
            usvg::Node::Text(t) => draw_nested(surface, t.flattened()),
            // A bitmap in the SVG is not drawn in the PDF (the sheet's SVG has none).
            usvg::Node::Image(_) => {}
        }
    }
}

/// A group inside another: its transform, clip and opacity, then what it holds.
fn draw_nested(surface: &mut Surface, g: &usvg::Group) {
    let mut pushed = 0;
    surface.push_transform(&transform(g.transform()));
    pushed += 1;
    if let Some(clip) = g.clip_path() {
        let mut outline = PathBuilder::new();
        clip_outline(clip.root(), clip.transform(), &mut outline, 0);
        if let Some(path) = outline.finish() {
            surface.push_clip_path(&path, &FillRule::NonZero);
            pushed += 1;
        }
    }
    if g.opacity().get() < 1.0 {
        surface.push_opacity(opacity(g.opacity()));
        pushed += 1;
    }
    draw_group(surface, g);
    for _ in 0..pushed {
        surface.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const BUNDLED_SANS: &[u8] = include_bytes!("../../ibis-office-app/fonts/IBMPlexSans-Regular.ttf");

    #[test]
    fn wst08_svg_to_pdf_renders_text_outlines_without_system_fonts() {
        let with_text = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><rect x="2" y="2" width="196" height="56" fill="#ffffff" stroke="#2563eb"/><text x="20" y="38" font-size="24" fill="#111111">API Gateway</text></svg>"##;
        let without_text = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="60"><rect x="2" y="2" width="196" height="56" fill="#ffffff" stroke="#2563eb"/></svg>"##;

        let empty_opts = svg_usvg_options(false, &[]);
        let pdf_no_font = svg_to_pdf_with_options(with_text, &empty_opts).expect("PDF builds even with empty fontdb");
        let pdf_rect_only = svg_to_pdf_with_options(without_text, &empty_opts).expect("rect-only PDF");

        let bundled_opts = svg_usvg_options(false, &[Arc::new(BUNDLED_SANS.to_vec())]);
        let pdf_with_font = svg_to_pdf_with_options(with_text, &bundled_opts).expect("PDF with registered font");

        assert!(pdf_with_font.starts_with(b"%PDF-"), "output must be valid PDF");
        assert!(
            pdf_with_font.len() > pdf_rect_only.len() + 200 && pdf_with_font.len() > pdf_no_font.len() + 200,
            "WST08: registered base font must emit glyph outline paths into PDF (with_font={}, no_font={}, rect_only={})",
            pdf_with_font.len(),
            pdf_no_font.len(),
            pdf_rect_only.len()
        );
    }
}
