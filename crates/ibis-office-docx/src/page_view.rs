// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing a page of a flowing document, as `flow_layout` laid it out.

use std::sync::Arc;

use gpui_kit::*;
use ibis_office_base::body_picture;
use ibis_doc_model::{EMU_PER_POINT, EmuRect, FlowDocument};

use crate::flow_layout::{Item, pages};
use crate::render::shape_view::Resources;

/// Page `index` of `document`, filling `frame` (frame-relative).
pub fn page_element(document: &Arc<FlowDocument>, index: usize, frame: EmuRect, scale: f32, res: &Resources) -> Div {
    let (w, h) = (frame.width as f32 * scale, frame.height as f32 * scale);
    let pagination = pages(document, res);
    // Printed with its markup pane (#400): the page and the pane are drawn smaller, down from the paper's top by `fit_dy` (pixels).
    let fit = pagination.pages.get(index).and_then(crate::flow_layout::markup_fit);
    let fit_dy = fit.map_or(0.0, |f| f.dy * EMU_PER_POINT as f32 * scale);
    let scale = fit.map_or(scale, |f| scale * f.scale);
    let k = scale * EMU_PER_POINT as f32;
    let mut behind_pictures = Vec::new();
    let mut front_pictures = Vec::new();
    let hide_body = res.hide_document_text;
    // While the header or footer is edited the body is faint (Word's).
    let dim_body = res.dim_document_text;
    // The header or footer mode (the body hidden or faint): the lines of the two areas are drawn.
    let hf_mode = (hide_body || dim_body) && !res.print;
    let page_ref = pagination.pages.get(index);
    let (hf_behind_count, body_items_count) = page_ref.map_or((0, 0), |p| (p.hf_behind_count, p.body_items_count));
    let layer = Layer { hide_range: if hide_body { (hf_behind_count, body_items_count) } else { (0, 0) }, faint_range: if dim_body { (hf_behind_count, body_items_count) } else { (0, 0) }, dark: res.dark_page && !res.print };
    item_elements(page_ref.map_or(&[][..], |p| &p.items), &layer, scale, res, page_ref.map(|p| &p.shape_texts), &mut behind_pictures, &mut front_pictures);
    let print = res.print;
    let table_gridlines = res.table_gridlines;
    // ページの色: on the screen only (Word for Mac prints none) unless print_backgrounds is enabled.
    let dark = res.dark_page && !print;
    let paper = crate::caret_backdrop::effective_paper(document.page_color, res.dark_page, print, res.print_backgrounds).0;
    let drawn = div().absolute().left_0().top_0().w(px(w)).h(px(h)).bg(rgb(paper)).children(behind_pictures).child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let o = bounds.origin;
                // The art borders' pictures are made for the window's scale
                // (an export sets its own, its pictures made ahead for it).
                if !print && crate::art_border::set_device_scale(window.scale_factor()) {
                    window.refresh();
                }
                // Art borders' pictures on their way (the web version): draw
                // again when they may have come.
                #[cfg(target_family = "wasm")]
                if crate::render::browser_raster::pending() {
                    window.request_animation_frame();
                }
                if crate::art_border::pending() {
                    window.request_animation_frame();
                }
                let Some(page) = pagination.pages.get(index) else { return };
                let layer = Layer { hide_range: if hide_body { (page.hf_behind_count, page.body_items_count) } else { (0, 0) }, faint_range: if dim_body { (page.hf_behind_count, page.body_items_count) } else { (0, 0) }, dark };
                paint_items(window, cx, o, k, &page.items, &layer, print, table_gridlines);
                if !print {
                    paint_text_boundaries(window, o, k, page.text_area, page.width, dark, hf_mode);
                }
            },
        )
        .absolute()
        .size_full(),
    )
    .children(front_pictures);
    match fit {
        // The page drawn smaller from the paper's left, centred from top to bottom, on the paper.
        Some(f) => div().absolute().left_0().top_0().w(px(w)).h(px(h)).bg(rgb(paper)).child(drawn.top(px(fit_dy)).w(px(w)).h(px(h * f.scale))),
        None => drawn,
    }
}

/// What a page (or a text box laid out as the body) shows of its items beyond what is painted: items in `hide_range` are not drawn (the body while
/// the header is edited), those in `faint_range` are faint; `dark`: the page is dark (the text turns light, `dark_color`).
#[derive(Clone, Copy)]
struct Layer {
    hide_range: (usize, usize),
    faint_range: (usize, usize),
    dark: bool,
}

impl Layer {
    fn hides(self, i: usize) -> bool {
        i >= self.hide_range.0 && i < self.hide_range.1
    }

    fn faints(self, i: usize) -> bool {
        i >= self.faint_range.0 && i < self.faint_range.1
    }
}

/// The items that are elements of their own (pictures, art borders, shapes, comment bubbles), `scale` pixels to the EMU, behind the text or in front of it.
/// `shape_texts`: the text of the text boxes laid out as the body (#402), drawn in their shapes.
fn item_elements(
    items: &[Item],
    layer: &Layer,
    scale: f32,
    res: &Resources,
    shape_texts: Option<&std::collections::HashMap<usize, Arc<[Item]>>>,
    behind_pictures: &mut Vec<AnyElement>,
    front_pictures: &mut Vec<AnyElement>,
) {
    let k = scale * EMU_PER_POINT as f32;
    let mut shapes = 0;
    for (i, item) in items.iter().enumerate() {
        // Its place among the shapes (`Page::shape_texts`).
        let shape_at = shapes;
        shapes += usize::from(matches!(item, Item::Shape { .. }));
        if layer.hides(i) {
            continue;
        }
        let faint = layer.faints(i);
        let fade_element = |element: AnyElement| if faint { div().absolute().left_0().top_0().size_full().opacity(0.35).child(element).into_any_element() } else { element };
        match item {
            Item::Picture { media, x, y, w, h } => {
                if let Some(image) = res.picture_at_size(*media, w * k, h * k) {
                    front_pictures.push(
                        fade_element(body_picture::img(image).absolute().left(px(x * k)).top(px(y * k)).w(px(w * k)).h(px(h * k)).object_fit(ObjectFit::Fill).into_any_element()),
                    );
                }
            }
            Item::Art { art, part, x, y, w, h, image_w, image_h, tint } => {
                let device = crate::art_border::device_px(image_w.min(*image_h), k * crate::art_border::device_scale());
                if let Some(image) = crate::art_border::image(*art, *part, *tint, device) {
                    behind_pictures.push(
                        div()
                            .absolute()
                            .left(px(x * k))
                            .top(px(y * k))
                            .w(px(w * k))
                            .h(px(h * k))
                            .overflow_hidden()
                            .child(body_picture::img(res.svg_picture(image)).absolute().left_0().top_0().w(px(image_w * k)).h(px(image_h * k)).object_fit(ObjectFit::Fill))
                            .into_any_element(),
                    );
                }
            }
            Item::Shape { shape, x, y, w, h } => {
                let s_frame = EmuRect::new(
                    (x * EMU_PER_POINT as f32).round() as i64,
                    (y * EMU_PER_POINT as f32).round() as i64,
                    (w * EMU_PER_POINT as f32).round() as i64,
                    (h * EMU_PER_POINT as f32).round() as i64,
                );
                let positions = res
                    .edited_box
                    .as_ref()
                    .and_then(|(id, pos, _)| (*id == shape.id).then(|| pos.clone()));
                // The dark page: the text of a shape with no light fill of its own turns light as the body's does (K0099).
                let dark_shape = layer.dark.then(|| dark_text_of_shape(shape)).flatten();
                // A text box laid out as the body (#402, `Page::shape_texts`): its items drawn in the shape's text rectangle as the page's are.
                let flow_text = positions.is_none().then(|| shape_texts.and_then(|t| t.get(&shape_at))).flatten().map(|items| {
                    let inner = Layer { hide_range: (0, 0), faint_range: (0, 0), dark: dark_shape.is_some() };
                    items_element(items.clone(), inner, scale, res)
                });
                // A text box with a link whose text the shape sets: where it is painted is kept, for the link's place in a PDF. (The links of one laid out as the body are in the
                // layout's lines: `flow_layout::page_links`.)
                let for_links = (positions.is_none() && flow_text.is_none() && crate::render::shape_view::recording_links())
                    .then(|| shape.text_body().filter(|b| b.paragraphs.iter().any(|p| p.runs.iter().any(|r| r.style.link.is_some()))))
                    .flatten()
                    .map(|body| (body.clone(), crate::render::rich_text::TextPositions::default()));
                let shape = dark_shape.as_ref().unwrap_or(shape);
                // Where its letters are painted on the screen, for a click on it (GitHub issue #366, `shape_click`).
                let drawn_slot = (positions.is_none() && for_links.is_none() && flow_text.is_none() && !res.print && crate::shell::shape_click::has_letters(shape.text_body())).then(|| res.drawn_texts.slot(shape.id));
                let elem = crate::render::shape_view::shape_element_with_positions(shape, s_frame, scale, res, flow_text, positions.as_ref().or(for_links.as_ref().map(|(_, p)| p)).or(drawn_slot.as_ref()));
                if let Some((body, pos)) = for_links {
                    crate::render::shape_view::record_text_box(body, pos);
                }
                let is_behind = shape.floating.as_ref().map_or(false, |f| f.behind_doc);
                if is_behind {
                    behind_pictures.push(fade_element(elem.into_any_element()));
                } else {
                    front_pictures.push(fade_element(elem.into_any_element()));
                }
            }
            Item::CommentBubble { x, y, size } if !res.print => {
                front_pictures.push(
                    div()
                        .absolute()
                        .left(px(x * k))
                        .top(px(y * k))
                        .w(px(size * k))
                        .h(px(size * k))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui_kit::component::Icon::new(crate::shell::icons::Material("comment"))
                                .size(px(size * k))
                                .text_color(rgb(crate::flow_layout::COMMENT_BUBBLE_ICON.0)),
                        )
                        .into_any_element(),
                );
            }
            _ => {}
        }
    }
}

/// Items laid out as the body's (a Word text box's text, #402) as one element: its pictures and shapes and the painted text, as a page draws its own
/// (`item_elements`, `paint_items`), `scale` pixels to the EMU, from the element's top left.
fn items_element(items: Arc<[Item]>, layer: Layer, scale: f32, res: &Resources) -> AnyElement {
    let k = scale * EMU_PER_POINT as f32;
    let mut behind = Vec::new();
    let mut front = Vec::new();
    item_elements(&items, &layer, scale, res, None, &mut behind, &mut front);
    let print = res.print;
    div()
        .absolute()
        .left_0()
        .top_0()
        .size_full()
        .children(behind)
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    paint_items(window, cx, bounds.origin, k, &items, &layer, print, false);
                },
            )
            .absolute()
            .size_full(),
        )
        .children(front)
        .into_any_element()
}

/// Paints the items that are not elements of their own (text, rules, fills, strokes) from `o`, `k` pixels to the point: a page's, and a text box's laid out
/// as the body (#402). `table_gridlines`: the screen's dashed lines of the cell sides with no border.
#[allow(clippy::too_many_arguments)]
fn paint_items(window: &mut Window, cx: &mut App, o: Point<Pixels>, k: f32, items: &[Item], layer: &Layer, print: bool, table_gridlines: bool) {
    let dark = layer.dark;
    let visible = window.content_mask().bounds;
    // The light fills drawn so far (a highlight, a light shading): the text drawn on one keeps its own colour on the dark page (K0099).
    let mut light_fills: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if layer.hides(i) {
            continue;
        }
        let faint = layer.faints(i);
        match item {
            // A table's cell sides with no border: the screen's dashed grid line (Word's View Gridlines; not in print, PDF or an image).
            Item::Cell { x, y, w, h, bare, .. } if !print && table_gridlines && *bare != 0 => {
                // Word 365's grid line (measured on its window at 100, 150 and 200% zoom, `scripts/corpus/k0355_word_gridline_shots_win.ps1`): one device pixel thick, colour #939393,
                // 3 device pixels on and 1 off, whatever the zoom. (On a dark page the colour is not measured: the same.)
                let color = hsla(0.0, 0.0, 147.0 / 255.0, 1.0);
                let device = 1.0 / window.scale_factor();
                let (x0, y0, x1, y1) = (o.x + px(x * k), o.y + px(y * k), o.x + px((x + w) * k), o.y + px((y + h) * k));
                let (on, period) = (px(GRIDLINE_ON_PX * device), px(GRIDLINE_PERIOD_PX * device));
                let mut dashes = |horizontal: bool, from: Pixels, to: Pixels, at: Pixels| {
                    let mut a = from;
                    while a < to {
                        let b = (a + on).min(to);
                        let r = if horizontal { Bounds::new(point(a, at), size(b - a, px(device))) } else { Bounds::new(point(at, a), size(px(device), b - a)) };
                        if r.intersects(&visible) {
                            window.paint_quad(fill(r, color));
                        }
                        a += period;
                    }
                };
                if bare & 1 != 0 { dashes(true, x0, x1, y0); }
                if bare & 2 != 0 { dashes(false, y0, y1, x1); }
                if bare & 4 != 0 { dashes(true, x0, x1, y1); }
                if bare & 8 != 0 { dashes(false, y0, y1, x0); }
            }
            Item::Rect { x, y, w, h, color } => {
                let is_fill = is_fill_rect(*w, *h);
                if dark && is_fill && is_light_fill(*color) && color.a > 0.99 {
                    light_fills.push((*x, *y, *w, *h));
                }
                // A rule (thin) is lightened as the text is; a fill (a shading) keeps its colour, so a dark shading stays dark and
                // the text over it (lightened) reads (K0075).
                let color = &if is_fill { *color } else { dark_color(*color, dark) };
                let color = &fade(*color, faint);
                // At least a device pixel, so thin rules show.
                let min = 1.0 / window.scale_factor();
                let r = Bounds::new(point(o.x + px(x * k), o.y + px(y * k)), size(px((w * k).max(min)), px((h * k).max(min))));
                if r.intersects(&visible) {
                    window.paint_quad(fill(r, *color));
                }
            }
            Item::Text { x, y, text, offsets, font, size: font_size, color } => {
                let color = &if on_light_fill(&light_fills, *x, *y, *font_size) { *color } else { dark_color(*color, dark) };
                let color = &fade(*color, faint);
                let size_px = font_size * k;
                let top = o.y + px(y * k - size_px);
                if top > visible.origin.y + visible.size.height || top + px(size_px * 2.0) < visible.origin.y {
                    continue;
                }
                let is_vert = font.features.tag_value_list().iter().any(|(tag, value)| tag == "vert" && *value == 1);
                let ts_gen = (std::sync::Arc::as_ptr(window.text_system()) as usize as u64)
                    ^ crate::render::shape_view::fonts_generation().wrapping_mul(0xA24B_AED4_963E_E407);
                let mut prev_char = None;
                for ((i, c), dx) in text.char_indices().zip(offsets.iter()) {
                    // The selectors and joined characters of a cluster are drawn with its first character (as one glyph: an
                    // IVS's variant form, an emoji sequence).
                    let joined = crate::render::rich_text::drawn_with_previous(prev_char, c);
                    prev_char = Some(c);
                    if joined {
                        continue;
                    }
                    let s = &text[i..crate::render::rich_text::cluster_end(text, i)];
                    // A blank cluster has no ink: the screen skips it, a PDF being written draws it as the character it is (Word's PDF has every
                    // space, U+3000 too, as a glyph: it is what a search and a copy of the text find), unless it is a control character.
                    if s.trim().is_empty() && (!crate::render::glyph_text::recording() || s.chars().all(char::is_control)) {
                        continue;
                    }
                    let run = TextRun { len: s.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                    let shaped = shape_cluster_cached(window, ts_gen, s, font, size_px, &run);
                    if is_vert
                        && let Some(run)=shaped.runs.first()
                        && crate::render::vertical_text::paint_glyph(window,point(o.x+px((x+dx)*k),o.y+px(y*k)),run.font_id,c,size_px,*color)
                    {
                        continue;
                    }
                    // The browser draws the text the bundled fonts lack, and its `vert` glyphs cannot be asked for: the browser sets the
                    // character in vertical text itself and the picture is drawn (#130; `browser_raster`). The orientation is this
                    // module's table (`vertical_text`): the vertical glyph or upright for UAX #50 Tu and Tr, turned for the others
                    // that `upright` says are turned; Word's one difference, ； (U+FF1B), keeps its horizontal glyph upright.
                    #[cfg(target_family = "wasm")]
                    if is_vert
                        && c != '\u{FF1B}'
                        && let sideways = (!crate::render::vertical_text::vertical_glyph(c) && !crate::render::vertical_text::upright(c))
                        && (sideways || crate::render::vertical_text::vertical_glyph(c))
                        && !s.chars().all(|c| c.is_ascii())
                    {
                        let rgba = color.to_rgb();
                        let css_color = format!("rgba({},{},{},{})", (rgba.r * 255.0).round(), (rgba.g * 255.0).round(), (rgba.b * 255.0).round(), rgba.a);
                        let css = crate::render::browser_raster::css_font(font, size_px);
                        if let Some((picture, ascent)) = crate::render::browser_raster::vertical_glyph(&css, s, size_px, &css_color, sideways, window.scale_factor()) {
                            let cell = point(o.x + px((x + dx) * k), o.y + px(y * k - ascent));
                            let area = Bounds::new(cell - point(px(size_px / 2.0), px(size_px / 2.0)), size(px(size_px * 2.0), px(size_px * 2.0)));
                            // body-picture-ok: a character of the browser's vertical text drawn as a picture, not a picture of the body.
                            let _ = window.paint_image(area, area, Corners::default(), picture, 0, false);
                            continue;
                        }
                    }
                    if matches!(c, '☐' | '☑' | '☒') && f32::from(shaped.width) < size_px * 0.85 {
                        let box_run = TextRun { len: "□".len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                        let box_shaped = window.text_system().shape_line(SharedString::from("□"), px(size_px), &[box_run], None);
                        if f32::from(box_shaped.width) >= size_px * 0.9 {
                            let ascent = f32::from(box_shaped.ascent);
                            let origin = point(o.x + px((x + dx) * k), o.y + px(y * k - ascent));
                            box_shaped.paint(origin, box_shaped.ascent + box_shaped.descent, TextAlign::Left, None, window, cx).ok();
                            if c != '☐' {
                                let mark_str = if c == '☑' { "✓" } else { "×" };
                                let mark_run = TextRun { len: mark_str.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                                let mark_size = size_px * 0.75;
                                let mark_shaped = window.text_system().shape_line(SharedString::from(mark_str), px(mark_size), &[mark_run], None);
                                let mx = o.x + px((x + dx) * k + (size_px - f32::from(mark_shaped.width)) * 0.5);
                                let my = o.y + px(y * k - f32::from(mark_shaped.ascent) - size_px * 0.08);
                                mark_shaped.paint(point(mx, my), mark_shaped.ascent + mark_shaped.descent, TextAlign::Left, None, window, cx).ok();
                            }
                            continue;
                        }
                    }
                    // The line box's top: the baseline less the ascent.
                    let ascent = f32::from(shaped.ascent);
                    let mut origin = point(o.x + px((x + dx) * k), o.y + px(y * k - ascent));
                    // A combining mark alone in its cell, in a font whose mark has no advance (an OpenType font's, which hangs it left of its base): its ink is
                    // centred in the half em the cell is, where Word's ＭＳ 明朝 has it (its own spacing glyph).
                    if crate::render::rich_text::mark_stands_alone(None, c)
                        && f32::from(shaped.width) < size_px * 0.1
                        && let Some(face) = shaped.runs.first().map(|r| r.font_id)
                        && let Ok(ink) = window.text_system().typographic_bounds(face, px(size_px), c)
                    {
                        origin.x += px(size_px / 4.0) - (ink.origin.x + ink.size.width / 2.0);
                    }
                    // A PDF being written copies this glyph as the character it was asked for, not as the character the font's cmap gives its glyph id
                    // (a stand-in for a proportional typeface draws オ, （ and １ with the glyphs of ｵ, ( and 1, `palt` and `pwid`): the glyph is
                    // painted where `paint` puts it and the character noted for it (`glyph_text`).
                    if crate::render::glyph_text::recording()
                        && s.chars().count() == 1
                        && font.features.tag_value_list().iter().any(|(tag, value)| tag == "palt" && *value == 1)
                        && shaped.runs.iter().all(|r| r.glyphs.iter().all(|g| !g.is_emoji))
                    {
                        for r in &shaped.runs {
                            for g in &r.glyphs {
                                let at = point(origin.x + g.position.x, origin.y + shaped.ascent + g.position.y);
                                crate::render::glyph_text::note(r.font_id, g.id, at, c);
                                let _ = window.paint_glyph(at, r.font_id, g.id, px(size_px), *color);
                            }
                        }
                    } else {
                        shaped.paint(origin, shaped.ascent + shaped.descent, TextAlign::Left, None, window, cx).ok();
                    }
                }
            }
            Item::Turned { x, y, text, font, size: font_size, color, turns, xscale } => {
                // Each glyph moved where turning the line about its
                // start takes it, and turned about itself there.
                let run = TextRun { len: text.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                let shaped = window.text_system().shape_line(text.clone(), px(font_size * k), &[run], None);
                let angle = f32::from(*turns) * std::f32::consts::FRAC_PI_2;
                let (sin, cos) = angle.sin_cos();
                let start = point(o.x + px(x * k), o.y + px(y * k));
                let scale = window.scale_factor();
                for r in &shaped.runs {
                    for glyph in &r.glyphs {
                        let (dx, dy) = (f32::from(glyph.position.x), f32::from(glyph.position.y));
                        let turned = point(start.x + px(dx * cos - dy * sin), start.y + px(dx * sin + dy * cos));
                        let pivot = point(ScaledPixels(f32::from(turned.x) * scale), ScaledPixels(f32::from(turned.y) * scale));
                        let transformation = TransformationMatrix::unit()
                            .translate(pivot)
                            .rotate(Radians(angle))
                            .scale(size(*xscale, 1.0))
                            .translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
                        if let Some(c) = text.get(glyph.index..).and_then(|t| t.chars().next()) {
                            crate::render::glyph_text::note(r.font_id, glyph.id, turned, c);
                        }
                        let _ = window.paint_glyph_transformed(turned, r.font_id, glyph.id, px(font_size * k), *color, transformation);
                    }
                }
            }
            Item::Scaled { x, y, text, font, size: font_size, color, xscale } => {
                // The glyph squeezed about where it starts.
                let color = &if on_light_fill(&light_fills, *x, *y, *font_size) { *color } else { dark_color(*color, dark) };
                let color = &fade(*color, faint);
                let run = TextRun { len: text.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                let shaped = window.text_system().shape_line(text.clone(), px(font_size * k), &[run], None);
                let start = point(o.x + px(x * k), o.y + px(y * k));
                let scale = window.scale_factor();
                let pivot = point(ScaledPixels(f32::from(start.x) * scale), ScaledPixels(f32::from(start.y) * scale));
                for r in &shaped.runs {
                    for glyph in &r.glyphs {
                        let at = point(start.x + glyph.position.x, start.y + glyph.position.y);
                        let transformation = TransformationMatrix::unit()
                            .translate(pivot)
                            .scale(size(*xscale, 1.0))
                            .translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
                        if let Some(c) = text.get(glyph.index..).and_then(|t| t.chars().next()) {
                            crate::render::glyph_text::note(r.font_id, glyph.id, at, c);
                        }
                        let _ = window.paint_glyph_transformed(at, r.font_id, glyph.id, px(font_size * k), *color, transformation);
                    }
                }
            }
            Item::Glyph { x, y, glyph, family, count, fallback, font, size: font_size, color } => {
                // A grown accent's glyph by its number, in the face it is a glyph of (#398); its character where the face is another.
                let color = &if on_light_fill(&light_fills, *x, *y, *font_size) { *color } else { dark_color(*color, dark) };
                let color = &fade(*color, faint);
                let at = point(o.x + px(x * k), o.y + px(y * k));
                match crate::render::math_view::glyph_face(family, *count, window) {
                    Some(id) => {
                        if let Some(c) = fallback.chars().next() {
                            crate::render::glyph_text::note(id, GlyphId(u32::from(*glyph)), at, c);
                        }
                        let _ = window.paint_glyph(at, id, GlyphId(u32::from(*glyph)), px(font_size * k), *color);
                    }
                    None => {
                        let run = TextRun { len: fallback.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                        let shaped = window.text_system().shape_line(fallback.clone(), px(font_size * k), &[run], None);
                        let _ = shaped.paint(point(at.x, at.y - shaped.ascent), px(font_size * k * 1.2), TextAlign::Left, None, window, cx);
                    }
                }
            }
            Item::Stroke { x, y, x2, y2, w, color } => {
                let color = &dark_color(*color, dark);
                let color = &fade(*color, faint);
                // Vector PDF/print preserves exact hairline stroke widths (e.g. 0.14 pt comment brackets, K0192 Phase F2);
                // screen rendering keeps a 1-device-pixel floor so thin rules stay visible.
                let width = if print { (w * k).max(0.05) } else { (w * k).max(1.0 / window.scale_factor()) };
                let mut path = PathBuilder::stroke(px(width));
                path.move_to(point(o.x + px(x * k), o.y + px(y * k)));
                path.line_to(point(o.x + px(x2 * k), o.y + px(y2 * k)));
                if let Ok(path) = path.build() {
                    window.paint_path(path, *color);
                }
            }
            Item::DashedStroke { x, y, x2, y2, w, dash, gap, color } => {
                let color = &dark_color(*color, dark);
                let color = &fade(*color, faint);
                let width = if print { (w * k).max(0.05) } else { (w * k).max(1.0 / window.scale_factor()) };
                let pts = [point(o.x + px(x * k), o.y + px(y * k)), point(o.x + px(x2 * k), o.y + px(y2 * k))];
                if let Some(path) = crate::render::shape_view::dashed_line_path(&pts, px(width), &[dash * k, gap * k], 0.0) {
                    window.paint_path(path, *color);
                }
            }
            Item::RoundBox { x, y, w, h, radius, fill, line, line_w } => {
                let r = Bounds::new(point(o.x + px(x * k), o.y + px(y * k)), size(px(w * k), px(h * k)));
                if r.intersects(&visible) {
                    window.paint_quad(quad(r, px(radius * k), *fill, px(line_w * k), *line, BorderStyle::Solid));
                }
            }
            Item::Picture { .. } | Item::Art { .. } | Item::Shape { .. } | Item::Line { .. } | Item::Shading { .. } | Item::CommentBubble { .. } | Item::Cell { .. } => {}
        }
    }
}

/// How long the arms of a text boundary mark are (points).
const BOUNDARY_ARM: f32 = 9.0;

/// The marks of the text boundaries (Word's 文字列の範囲: thin grey corners just outside the body's four corners, the arms
/// away from the text: ┘ top left, └ top right, ┐ bottom left, ┌ bottom right), and in the header or footer mode the blue
/// lines under the header area and over the footer area, the paper's width. `area` is left, top, right, bottom (points).
fn paint_text_boundaries(window: &mut Window, o: Point<Pixels>, k: f32, area: [f32; 4], paper_width: f32, dark: bool, hf_mode: bool) {
    let [left, top, right, bottom] = area;
    let thin = px(1.0 / window.scale_factor());
    let stroke = |window: &mut Window, (x1, y1): (f32, f32), (x2, y2): (f32, f32), color: Hsla| {
        let mut path = PathBuilder::stroke(thin);
        path.move_to(point(o.x + px(x1 * k), o.y + px(y1 * k)));
        path.line_to(point(o.x + px(x2 * k), o.y + px(y2 * k)));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    let grey: Hsla = if dark { rgb(0x8c8c8c).into() } else { rgb(0xa6a6a6).into() };
    for (x, y, dx, dy) in [(left, top, -1.0, -1.0), (right, top, 1.0, -1.0), (left, bottom, -1.0, 1.0), (right, bottom, 1.0, 1.0)] {
        stroke(window, (x, y), (x + dx * BOUNDARY_ARM, y), grey);
        stroke(window, (x, y), (x, y + dy * BOUNDARY_ARM), grey);
    }
    if hf_mode {
        let blue: Hsla = rgb(if dark { 0x6fa8ff } else { 0x2b579a }).into();
        stroke(window, (0.0, top), (paper_width, top), blue);
        stroke(window, (0.0, bottom), (paper_width, bottom), blue);
    }
}

thread_local! {
    static CLUSTER_SHAPES: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<ShapedLine>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Forget the shaped clusters. Their keys hold the text system they were shaped by: a Quick Look request draws with a text system of its own, so what it shaped
/// is never found again by the next one and would stay (K0276: about 10 MB more after each drawing of a Markdown file on one tall page).
pub fn clear_cluster_shapes() {
    CLUSTER_SHAPES.with(|c| *c.borrow_mut() = std::collections::HashMap::new());
}

/// Cache shaped single-cluster lines across frames so scrolling, mouse moves, and caret
/// blinks do not re-shape every visible character cluster on every paint.
fn shape_cluster_cached(
    window: &Window,
    ts_gen: u64,
    text: &str,
    font: &Font,
    size_px: f32,
    run: &TextRun,
) -> ShapedLine {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ts_gen.hash(&mut hasher);
    text.hash(&mut hasher);
    font.hash(&mut hasher);
    size_px.to_bits().hash(&mut hasher);
    let key = hasher.finish();
    if let Some(cached) = CLUSTER_SHAPES.with(|c| {
        c.borrow()
            .get(&key)
            .filter(|l| l.text.as_ref() == text)
            .cloned()
    }) {
        return cached.restyled(std::slice::from_ref(run));
    }
    let shaped = window
        .text_system()
        .shape_line(SharedString::from(text.to_string()), px(size_px), std::slice::from_ref(run), None);
    let rc = std::rc::Rc::new(shaped);
    CLUSTER_SHAPES.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= 32_768 {
            map.clear();
        }
        map.insert(key, rc.clone());
    });
    rc.restyled(std::slice::from_ref(run))
}

/// The colour of a body item while the header or footer is edited: faint.
fn fade(color: Hsla, faint: bool) -> Hsla {
    if faint { Hsla { a: color.a * 0.35, ..color } } else { color }
}

/// The paper of a page shown dark.

/// A colour as it is on a dark page: black (what the text and the lines are by default) is a light grey, a lighter colour stays.
fn dark_color(color: Hsla, dark: bool) -> Hsla {
    if dark && color.l < 0.15 && color.a > 0.0 {
        Hsla { h: color.h, s: 0.0, l: 0.95, a: color.a }
    } else {
        color
    }
}

/// A rectangle that is a fill (a shading, a highlight), not a rule: both its sides are at least 4 pt.
fn is_fill_rect(w: f32, h: f32) -> bool {
    w >= 4.0 && h >= 4.0
}

/// A fill light enough for black text on it: by its luminance, not HSL lightness (pure yellow, a highlight, has l = 0.5 but is bright).
fn is_light_fill(c: Hsla) -> bool {
    let r: Rgba = c.into();
    0.299 * r.r + 0.587 * r.g + 0.114 * r.b > 0.5
}

/// The grid line's dash (device pixels): on for 3 of every 4 (Word 365, measured).
const GRIDLINE_ON_PX: f32 = 3.0;
const GRIDLINE_PERIOD_PX: f32 = 4.0;

/// Whether the text at (`x`, `y` baseline) of `size` stands on one of the `fills` (rectangles x, y, w, h): its own colour is kept there, black on a highlight.
fn on_light_fill(fills: &[(f32, f32, f32, f32)], x: f32, y: f32, size: f32) -> bool {
    let (px, py) = (x + size * 0.25, y - size * 0.3);
    fills.iter().any(|(fx, fy, fw, fh)| px >= *fx && px <= fx + fw && py >= *fy && py <= fy + fh)
}

/// A colour is black enough for `dark_color` to lighten it.
fn is_dark_text(c: ibis_doc_model::Rgb) -> bool {
    let h: Hsla = rgb(c.0).into();
    h.l < 0.15
}

/// The shape `shape` with the black of its text made light, for the dark page (the text box whose fill is none or dark; a run with a highlight keeps its colour), `None` if there is nothing to change.
fn dark_text_of_shape(shape: &ibis_doc_model::Shape) -> Option<ibis_doc_model::Shape> {
    use ibis_doc_model::{Fill, ShapeKind};
    let on_dark = match &shape.kind {
        ShapeKind::TextBox(_) => true,
        ShapeKind::Auto(a) => match &a.fill {
            Fill::None => true,
            fill => fill.backdrop_rgb().is_some_and(|c| Hsla::from(rgb(c.0)).l < 0.5),
        },
        _ => false,
    };
    if !on_dark {
        return None;
    }
    let light = ibis_doc_model::Rgb(0xf2f2f2);
    let mut out = shape.clone();
    let body = out.text_body_mut()?;
    let body_color = body.style.color;
    let mut changed = false;
    for run in body.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
        let own = run.style.color.unwrap_or(body_color);
        if is_dark_text(own) && run.style.highlight.is_none() {
            run.style.color = Some(light);
            run.style.color_theme = None;
            changed = true;
        } else if run.style.color.is_none() && run.style.highlight.is_some() && is_dark_text(body_color) {
            run.style.color = Some(body_color);
            changed = true;
        }
    }
    if is_dark_text(body_color) {
        body.style.color = light;
        changed = true;
    }
    changed.then_some(out)
}

/// A fill (a shading) as it is drawn on a dark page: its own colour (a very dark fill stays dark: K0075; the caret over it follows what is drawn: GitHub #245).
pub(crate) fn fill_as_drawn(fill: ibis_doc_model::Rgb, _dark: bool) -> ibis_doc_model::Rgb {
    fill
}

#[cfg(test)]
mod dark_tests {
    use super::dark_color;
    use gpui_kit::hsla;

    #[test]
    fn a_dark_page_lightens_black_and_leaves_the_rest() {
        let black = hsla(0.0, 0.0, 0.0, 1.0);
        assert!(dark_color(black, true).l > 0.9, "black text is light on a dark page");
        assert_eq!(dark_color(black, false), black, "the light page is as it was");
        let red = hsla(0.0, 1.0, 0.4, 1.0);
        assert_eq!(dark_color(red, true), red, "a colour stays");
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        assert_eq!(dark_color(white, true), white);
    }

    fn text_box(fill: ibis_doc_model::Fill, highlight: Option<ibis_doc_model::Rgb>) -> ibis_doc_model::Shape {
        use ibis_doc_model::*;
        let mut body = TextBody::plain("ab", TextStyle::default());
        body.paragraphs[0].runs[0].style.highlight = highlight;
        Shape::new(ShapeId(1), EmuRect::new(0, 0, 100, 100), ShapeKind::Auto(AutoShape::text_box(fill, body)))
    }

    fn color_of(shape: &ibis_doc_model::Shape) -> Option<ibis_doc_model::Rgb> {
        let body = shape.text_body()?;
        Some(body.paragraphs[0].runs[0].style.color.unwrap_or(body.style.color))
    }

    // K0099: on the dark page the black text of a text box with no fill turns light, as the body's does; over a light fill or a highlight it stays black.
    #[test]
    fn the_text_of_a_text_box_turns_light_unless_it_stands_on_a_light_fill() {
        use ibis_doc_model::{Color, Fill, Rgb};
        let none = super::dark_text_of_shape(&text_box(Fill::None, None)).expect("changed");
        assert_eq!(color_of(&none), Some(Rgb(0xf2f2f2)), "no fill: the page's dark shows");
        let dark = super::dark_text_of_shape(&text_box(Fill::Solid(Color::opaque(Rgb(0x000040))), None)).expect("changed");
        assert_eq!(color_of(&dark), Some(Rgb(0xf2f2f2)), "a dark fill");
        assert!(super::dark_text_of_shape(&text_box(Fill::Solid(Color::opaque(Rgb(0xffff99))), None)).is_none(), "a light fill keeps the black");
        let marked = super::dark_text_of_shape(&text_box(Fill::None, Some(Rgb(0xffff00)))).expect("the body's colour changes");
        assert_eq!(color_of(&marked), Some(Rgb(0x000000)), "a highlighted run keeps its black");
    }

    // K0075: a shading is a fill (kept), a rule is not (lightened).
    #[test]
    fn a_shading_is_a_fill_and_a_rule_is_not() {
        assert!(super::is_fill_rect(300.0, 14.0), "a paragraph's shading");
        assert!(!super::is_fill_rect(300.0, 0.5), "a rule");
        assert!(!super::is_fill_rect(0.5, 200.0), "a vertical rule");
    }

    #[test]
    fn a_yellow_highlight_is_a_light_fill() {
        assert!(super::is_light_fill(super::rgb(0xffff00).into()), "pure yellow has HSL l = 0.5 but is light");
        assert!(super::is_light_fill(super::rgb(0xffff99).into()));
        assert!(!super::is_light_fill(super::rgb(0x000040).into()));
        assert!(!super::is_light_fill(super::rgb(0x0000ff).into()));
    }

    #[test]
    fn text_on_a_light_fill_keeps_its_colour() {
        assert!(super::on_light_fill(&[(10.0, 10.0, 50.0, 12.0)], 12.0, 20.0, 10.0));
        assert!(!super::on_light_fill(&[(10.0, 10.0, 50.0, 12.0)], 12.0, 60.0, 10.0));
        assert!(!super::on_light_fill(&[], 12.0, 20.0, 10.0));
    }
}
