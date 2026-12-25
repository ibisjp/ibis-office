// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 変形 (Morph, 画面切り替え): the shapes the two slides have in common move,
//! resize and turn from where they were to where they are, the others fade out
//! and in. Shapes are paired by name (`!!name`, PowerPoint's way to say which
//! is which), else by what they hold: their text, their picture, their
//! geometry. 単語・文字 (`morph_text`): the words or characters the texts of a pair have in common move, the others fade.
use std::collections::HashMap;

use gpui_kit::*;
use ibis_doc_model::{Color, EmuRect, Fill, Geometry, Rgb, Shape, ShapeKind, Slide};

use crate::render::shape_view::{shape_element, slide_backdrop};
use crate::shell::editor::BaseEditor;

/// Which shapes of the new slide are which of the old one.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Pairing {
    /// (index in the old slide's shown shapes, index in the new one's).
    pub(crate) pairs: Vec<(usize, usize)>,
    pub(crate) old_only: Vec<usize>,
    pub(crate) new_only: Vec<usize>,
}

fn preset(geometry: &Geometry) -> String {
    match geometry {
        Geometry::Rect => "rect".into(),
        Geometry::RoundRect { .. } => "roundRect".into(),
        Geometry::Ellipse => "ellipse".into(),
        Geometry::Formula(f) => f.preset.clone().unwrap_or_else(|| "custom".into()),
    }
}

/// What makes a shape the same as another one: `None` for what is not paired.
fn key(slide: &Slide, shape: &Shape) -> Option<String> {
    if let Some(name) = slide.shape_names.get(&shape.id).filter(|n| n.starts_with("!!")) {
        return Some(format!("name:{name}"));
    }
    match &shape.kind {
        ShapeKind::Auto(auto) => {
            let text = auto.text.as_ref().map(|t| t.text()).unwrap_or_default();
            Some(if text.trim().is_empty() { format!("auto:{}", preset(&auto.geometry)) } else { format!("auto:{}:{text}", preset(&auto.geometry)) })
        }
        ShapeKind::TextBox(body) => Some(format!("text:{}", body.text())),
        ShapeKind::Picture(p) => Some(format!("pic:{:?}", p.media)),
        _ => None,
    }
}

fn text_of(shape: &Shape) -> Option<String> {
    match &shape.kind {
        ShapeKind::Auto(auto) => auto.text.as_ref().map(|t| t.text()),
        ShapeKind::TextBox(body) => Some(body.text()),
        _ => None,
    }
}

fn word_overlap_score(s1: &str, s2: &str) -> usize {
    let w1: std::collections::HashSet<&str> = s1.split_whitespace().filter(|w| !w.is_empty()).collect();
    let w2: std::collections::HashSet<&str> = s2.split_whitespace().filter(|w| !w.is_empty()).collect();
    w1.intersection(&w2).count()
}

fn char_overlap_score(s1: &str, s2: &str) -> usize {
    let c1: std::collections::HashSet<char> = s1.chars().filter(|c| !c.is_whitespace()).collect();
    let c2: std::collections::HashSet<char> = s2.chars().filter(|c| !c.is_whitespace()).collect();
    c1.intersection(&c2).count()
}

/// The shapes of `new` that are those of `old`, in order: each of the old
/// ones taken once.
// limit-ok: sized by data already in memory (the presentation's own lengths), not by a number read from a file
pub(crate) fn pair_shapes(old: &Slide, new: &Slide) -> Pairing {
    let olds: Vec<&Shape> = old.shown_shapes().collect();
    let news: Vec<&Shape> = new.shown_shapes().collect();
    let old_keys: Vec<Option<String>> = olds.iter().map(|s| key(old, s)).collect();
    let mut taken = vec![false; olds.len()];
    let mut pairs = Vec::new();
    let mut new_only = Vec::new();
    // Named ones first (they say which is which), then by what they hold.
    let mut matched: HashMap<usize, usize> = HashMap::new();
    for pass in 0..2 {
        for (j, shape) in news.iter().enumerate() {
            if matched.contains_key(&j) {
                continue;
            }
            let Some(k) = key(new, shape) else { continue };
            if (pass == 0) != k.starts_with("name:") {
                continue;
            }
            if let Some(i) = (0..olds.len()).find(|&i| !taken[i] && old_keys[i].as_deref() == Some(k.as_str())) {
                taken[i] = true;
                matched.insert(j, i);
            }
        }
    }
    // For byWord or byChar morph transitions, pair remaining text shapes by overlapping words or characters.
    let option = new.transition.as_ref().and_then(|t| t.direction.as_deref()).unwrap_or("byObject");
    if option == "byWord" || option == "byChar" {
        for (j, shape) in news.iter().enumerate() {
            if matched.contains_key(&j) {
                continue;
            }
            let Some(new_text) = text_of(shape) else { continue };
            let mut best_i = None;
            let mut best_score = 0;
            for (i, old_shape) in olds.iter().enumerate() {
                if taken[i] {
                    continue;
                }
                let Some(old_text) = text_of(old_shape) else { continue };
                let score = if option == "byWord" {
                    word_overlap_score(&old_text, &new_text)
                } else {
                    char_overlap_score(&old_text, &new_text)
                };
                if score > best_score {
                    best_score = score;
                    best_i = Some(i);
                }
            }
            if let Some(i) = best_i {
                taken[i] = true;
                matched.insert(j, i);
            }
        }
    }
    for j in 0..news.len() {
        match matched.get(&j) {
            Some(&i) => pairs.push((i, j)),
            None => new_only.push(j),
        }
    }
    let old_only = (0..olds.len()).filter(|&i| !taken[i]).collect();
    Pairing { pairs, old_only, new_only }
}

/// The frame and turn of a shape part of the way (`t`, 0 to 1) from `a` to `b`.
pub(crate) fn between(a: &Shape, b: &Shape, t: f64) -> (EmuRect, i32) {
    let lerp = |x: i64, y: i64| (x as f64 + (y - x) as f64 * t).round() as i64;
    let frame = EmuRect::new(lerp(a.frame.x, b.frame.x), lerp(a.frame.y, b.frame.y), lerp(a.frame.width, b.frame.width), lerp(a.frame.height, b.frame.height));
    // The short way round.
    const FULL: i64 = 21_600_000;
    let mut delta = (b.rotation as i64 - a.rotation as i64).rem_euclid(FULL);
    if delta > FULL / 2 {
        delta -= FULL;
    }
    (frame, (a.rotation as f64 + delta as f64 * t).round().rem_euclid(FULL as f64) as i32)
}

/// A colour part of the way (`t`, 0 to 1) from `a` to `b`, each channel (and the opacity) on its own.
fn lerp_color(a: Color, b: Color, t: f64) -> Color {
    let channel = |x: u32, y: u32| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round().clamp(0.0, 255.0) as u32;
    let (Rgb(x), Rgb(y)) = (a.rgb, b.rgb);
    let rgb = channel((x >> 16) & 0xff, (y >> 16) & 0xff) << 16 | channel((x >> 8) & 0xff, (y >> 8) & 0xff) << 8 | channel(x & 0xff, y & 0xff);
    Color { rgb: Rgb(rgb), alpha: ibis_doc_model::Alpha::from_ooxml((a.alpha.ooxml() as f64 + (b.alpha.ooxml() as f64 - a.alpha.ooxml() as f64) * t).round() as i64), theme: None }
}

/// The shape `b` with the colours (fill, outline and its width, text) part of the way from those of `a`, when the two are
/// the same figure with the same words and only their looks differ (what PowerPoint's morph shows as a colour that changes
/// smoothly); `None` when they differ in more than that (they are then faded one into the other).
pub(crate) fn blend(a: &Shape, b: &Shape, t: f64) -> Option<Shape> {
    let (ShapeKind::Auto(x), ShapeKind::Auto(y)) = (&a.kind, &b.kind) else { return None };
    if x.geometry != y.geometry || x.stroke.is_some() != y.stroke.is_some() {
        return None;
    }
    let fill = match (&x.fill, &y.fill) {
        (Fill::None, Fill::None) => Fill::None,
        (Fill::Solid(p), Fill::Solid(q)) => Fill::Solid(lerp_color(*p, *q, t)),
        _ => return None,
    };
    let (xt, yt) = (x.text.as_ref(), y.text.as_ref());
    let same_words = match (xt, yt) {
        (None, None) => true,
        (Some(p), Some(q)) => p.paragraphs.len() == q.paragraphs.len() && p.paragraphs.iter().zip(&q.paragraphs).all(|(m, n)| m.runs.len() == n.runs.len() && m.runs.iter().zip(&n.runs).all(|(r, s)| r.text == s.text)),
        _ => false,
    };
    if !same_words {
        return None;
    }
    let mut out = b.clone();
    let ShapeKind::Auto(blended) = &mut out.kind else { return None };
    blended.fill = fill;
    if let (Some(p), Some(q), Some(line)) = (&x.stroke, &y.stroke, blended.stroke.as_mut()) {
        line.color = lerp_color(p.color, q.color, t);
        line.width = (p.width as f64 + (q.width - p.width) as f64 * t).round() as _;
    }
    if let (Some(p), Some(body)) = (xt, blended.text.as_mut()) {
        for (para, from) in body.paragraphs.iter_mut().zip(&p.paragraphs) {
            for (run, was) in para.runs.iter_mut().zip(&from.runs) {
                if let (Some(now), Some(before)) = (run.style.color, was.style.color) {
                    run.style.color = Some(lerp_color(Color::opaque(before), Color::opaque(now), t).rgb);
                }
            }
        }
    }
    Some(out)
}

#[ibis_office_macros::editor_ext(Morph)]
impl BaseEditor {
    /// The slide `slide` coming in from `before` as a morph, `t` (0 to 1, eased) of the way; `progress` is the same moment not eased (the words move on their own curve).
    pub(crate) fn morph_page(&self, before: &Slide, slide: &Slide, t: f32, progress: f32, scale: f32) -> AnyElement {
        let pairing = pair_shapes(before, slide);
        let olds: Vec<&Shape> = before.shown_shapes().collect();
        let news: Vec<&Shape> = slide.shown_shapes().collect();
        // The slide's shapes that its animations bring in are not there yet while it comes in (PowerPoint plays the effects after).
        let waiting = crate::slideshow::hidden_before_animation(slide);
        let layer = |opacity: f32, element: AnyElement| div().absolute().top_0().left_0().size_full().opacity(opacity).child(element).into_any_element();
        let mut page = div().absolute().top_0().left_0().size_full().overflow_hidden().bg(crate::shell::palette::white());
        page = page.child(slide_backdrop(before, scale, &self.resources)).child(layer(t, slide_backdrop(slide, scale, &self.resources).into_any_element()));
        for &i in &pairing.old_only {
            page = page.child(layer(1.0 - t, shape_element(olds[i], olds[i].frame, scale, &self.resources, None)));
        }
        let unit = crate::morph_text::Unit::of_option(slide.transition.as_ref().and_then(|t| t.direction.as_deref()));
        let mut moving_text = Vec::new();
        for &(i, j) in &pairing.pairs {
            if waiting.contains(&news[j].id) {
                page = page.child(layer(1.0 - t, shape_element(olds[i], olds[i].frame, scale, &self.resources, None)));
                continue;
            }
            // The words or characters move by themselves; the shape without its text is faded or blended as it is.
            let moves = unit.and_then(|u| self.text_moves(olds[i], news[j], u, scale));
            // The shape moves on the same curve as its words (else the words leave the shape they belong to on the way).
            let (frame, rotation) = between(olds[i], news[j], if moves.is_some() { crate::morph_text::move_curve(progress) as f64 } else { t as f64 });
            let (old_shape, new_shape);
            let (a, b) = match &moves {
                Some(moves) => {
                    moving_text.push(moves.clone());
                    (old_shape, new_shape) = (without_text(olds[i]), without_text(news[j]));
                    (&old_shape, &new_shape)
                }
                None => (olds[i], news[j]),
            };
            if moves.is_some() && matches!(a.kind, ShapeKind::TextBox(_)) {
                continue;
            }
            let (olds_i, news_j) = (a, b);
            let _ = (olds_i, news_j);
            if let Some(mut mixed) = blend(a, b, t as f64) {
                mixed.rotation = rotation;
                page = page.child(layer(1.0, shape_element(&mixed, frame, scale, &self.resources, None)));
                continue;
            }
            let mut old = a.clone();
            old.rotation = rotation;
            let mut new = b.clone();
            new.rotation = rotation;
            page = page.child(layer(1.0 - t, shape_element(&old, frame, scale, &self.resources, None))).child(layer(t, shape_element(&new, frame, scale, &self.resources, None)));
        }
        for &j in pairing.new_only.iter().filter(|&&j| !waiting.contains(&news[j].id)) {
            page = page.child(layer(t, shape_element(news[j], news[j].frame, scale, &self.resources, None)));
        }
        for moves in &moving_text {
            for m in moves.iter() {
                let (token, opacity) = crate::morph_text::at(m, progress);
                page = page.child(layer(opacity, shape_element(&token_shape(&token, scale), token_frame(&token, scale), scale, &self.resources, None)));
            }
        }
        page.into_any_element()
    }

    /// Where the words or characters of the pair's texts go, in pixels of the slide at `scale` (pixels to an EMU); `None` when the pair
    /// is not two plain horizontal texts (they are then faded as by object).
    pub(crate) fn text_moves(&self, old: &Shape, new: &Shape, unit: crate::morph_text::Unit, scale: f32) -> Option<std::rc::Rc<Vec<crate::morph_text::Move>>> {
        let (a, b) = (plain_body(old)?, plain_body(new)?);
        // (The texts themselves, not their characters: the same words in another typeface or size are elsewhere, and so they are when another typeface is drawn for theirs, K0435.)
        let key = MovesKey {
            texts: [a.clone(), b.clone()],
            frames: [old.frame, new.frame],
            unit,
            scale: scale.to_bits(),
            fonts: (crate::render::shape_view::fonts_generation(), self.resources.layout_generation),
        };
        ibis_tls::thread_local!(static CACHE: std::cell::RefCell<Option<(MovesKey, std::rc::Rc<Vec<crate::morph_text::Move>>)>> = const { std::cell::RefCell::new(None) });
        if let Some(found) = CACHE.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
            return Some(found);
        }
        let tokens = |shape: &Shape, body: &ibis_doc_model::TextBody| crate::morph_text::tokens(body, &slide_char_boxes(&self.resources, shape, body, scale), unit);
        let moves = std::rc::Rc::new(crate::morph_text::plan(tokens(old, a)?, tokens(new, b)?));
        CACHE.with(|c| *c.borrow_mut() = Some((key, moves.clone())));
        Some(moves)
    }
}

/// What `BaseEditor::text_moves` places the words of a pair from. The place kept is one for the application, so all that decides it is here, whichever document it is of.
#[derive(PartialEq)]
struct MovesKey {
    texts: [ibis_doc_model::TextBody; 2],
    frames: [EmuRect; 2],
    unit: crate::morph_text::Unit,
    scale: u32,
    /// `fonts_generation`, and the `Resources::layout_generation` of the document.
    fonts: (u64, usize),
}

/// Where each character of `body` (the text of `shape`, plain: see `plain_body`) is drawn on the slide: its box in pixels at `scale` (pixels
/// to an EMU), inside the shape's insets and anchored as the shape says. What the morph moves a word or letter from and to, and the frame a
/// letter's own effect (an effect by letters, #89) plays in.
pub(crate) fn slide_char_boxes(resources: &crate::render::shape_view::Resources, shape: &Shape, body: &ibis_doc_model::TextBody, scale: f32) -> Vec<crate::render::rich_text::CharBox> {
    let text = resources.window_text_system();
    let area = shape.frame.width - body.insets.left - body.insets.right;
    let mut boxes = resources.char_boxes(body, area as f64, scale * 12_700.0, &text);
    if !body.wrap {
        // A text that does not wrap is laid out as one long line from the left; PowerPoint aligns each line on the text area (it may
        // stick out of it on both sides when centred), so each line is moved by how its alignment leaves room in the area.
        let area_px = area as f32 * scale;
        let mut lines: Vec<(usize, f32, f32, f32)> = Vec::new();
        for b in &boxes {
            match lines.iter_mut().find(|l| l.0 == b.paragraph && (l.1 - b.y).abs() < 0.5) {
                Some(l) => {
                    l.2 = l.2.min(b.x);
                    l.3 = l.3.max(b.x + b.width);
                }
                None => lines.push((b.paragraph, b.y, b.x, b.x + b.width)),
            }
        }
        for b in &mut boxes {
            let Some(&(_, _, left, right)) = lines.iter().find(|l| l.0 == b.paragraph && (l.1 - b.y).abs() < 0.5) else { continue };
            let room = area_px - (right - left);
            b.x += match body.paragraphs.get(b.paragraph).and_then(|p| p.align) {
                Some(ibis_doc_model::text::TextAlign::Center) => room / 2.0,
                Some(ibis_doc_model::text::TextAlign::Right) => room,
                _ => 0.0,
            };
        }
    }
    // The text's place on the slide: the shape's, inside its insets, anchored as the shape says.
    let height = boxes.iter().map(|b| b.y + b.height).fold(0.0f32, f32::max);
    let room = (shape.frame.height - body.insets.top - body.insets.bottom) as f32 * scale - height;
    let down = match body.anchor {
        ibis_doc_model::VerticalAnchor::Top => 0.0,
        ibis_doc_model::VerticalAnchor::Middle => room / 2.0,
        ibis_doc_model::VerticalAnchor::Bottom => room,
    };
    for b in &mut boxes {
        b.x += (shape.frame.x + body.insets.left) as f32 * scale;
        let dy = (shape.frame.y + body.insets.top) as f32 * scale + down;
        b.y += dy;
        b.baseline += dy;
    }
    boxes
}

/// The text of a shape when it is plain enough to be moved word by word: horizontal, in one column, not turned, not warped (wrapping or not).
pub(crate) fn plain_body(shape: &Shape) -> Option<&ibis_doc_model::TextBody> {
    let body = match &shape.kind {
        ShapeKind::TextBox(body) => body,
        ShapeKind::Auto(auto) => auto.text.as_ref()?,
        _ => return None,
    };
    let plain = shape.rotation == 0 && !body.vertical && body.sideways == 0 && body.rotation == 0 && body.columns <= 1 && body.warp.is_none() && body.autofit != ibis_doc_model::TextAutofit::ResizeShape;
    (plain && !body.text().trim().is_empty()).then_some(body)
}

/// The shape without its text (what is left to fade or blend while the text moves).
fn without_text(shape: &Shape) -> Shape {
    let mut out = shape.clone();
    match &mut out.kind {
        ShapeKind::Auto(auto) => auto.text = None,
        ShapeKind::TextBox(body) => body.paragraphs.clear(),
        _ => {}
    }
    out
}

/// One word or character drawn alone: a text box that does not wrap, with no insets, holding its runs.
fn token_shape(token: &crate::morph_text::Token, _scale: f32) -> Shape {
    let mut body = ibis_doc_model::TextBody::default();
    body.insets = ibis_doc_model::text::Insets { left: 0, top: 0, right: 0, bottom: 0 };
    body.wrap = false;
    let mut paragraph = ibis_doc_model::text::Paragraph::default();
    paragraph.runs = token.runs.clone();
    paragraph.space_before = 0;
    paragraph.space_after = 0;
    body.paragraphs = vec![paragraph];
    Shape::new(ibis_doc_model::ShapeId(0), EmuRect::new(0, 0, 0, 0), ShapeKind::TextBox(body))
}

fn token_frame(token: &crate::morph_text::Token, scale: f32) -> EmuRect {
    let emu = |px: f32| (px / scale).round() as i64;
    EmuRect::new(emu(token.x), emu(token.y), emu(token.width), emu(token.height))
}

#[cfg(test)]
mod tests {
    use super::{between, blend, pair_shapes, Pairing};
    use ibis_doc_model::{AutoShape, EmuRect, Fill, Geometry, Shape, ShapeId, ShapeKind, Slide, SlideId, TextBody};

    fn shape(id: u64, frame: EmuRect, geometry: Geometry, text: &str) -> Shape {
        let mut auto = AutoShape::new(geometry, Fill::None, None);
        if !text.is_empty() {
            auto.text = Some(TextBody::plain(text, Default::default()));
        }
        Shape::new(ShapeId(id), frame, ShapeKind::Auto(auto))
    }

    fn slide(shapes: Vec<Shape>) -> Slide {
        let mut s = Slide::new(SlideId(1));
        s.shapes = shapes;
        s
    }

    #[test]
    fn shapes_are_paired_by_what_they_hold() {
        let f = EmuRect::new(0, 0, 100, 100);
        let old = slide(vec![shape(1, f, Geometry::Rect, "A"), shape(2, f, Geometry::Ellipse, ""), shape(3, f, Geometry::Rect, "gone")]);
        let new = slide(vec![shape(4, f, Geometry::Ellipse, ""), shape(5, f, Geometry::Rect, "A"), shape(6, f, Geometry::Rect, "new")]);
        assert_eq!(pair_shapes(&old, &new), Pairing { pairs: vec![(1, 0), (0, 1)], old_only: vec![2], new_only: vec![2] });
        // Named shapes pair by name, whatever they hold.
        let mut old = slide(vec![shape(1, f, Geometry::Rect, "one"), shape(2, f, Geometry::Rect, "two")]);
        let mut new = slide(vec![shape(3, f, Geometry::Ellipse, "x"), shape(4, f, Geometry::Rect, "two")]);
        old.shape_names.insert(ShapeId(1), "!!title".into());
        new.shape_names.insert(ShapeId(3), "!!title".into());
        assert_eq!(pair_shapes(&old, &new), Pairing { pairs: vec![(0, 0), (1, 1)], old_only: vec![], new_only: vec![] });
        // Each old shape once.
        let old = slide(vec![shape(1, f, Geometry::Rect, "A")]);
        let new = slide(vec![shape(2, f, Geometry::Rect, "A"), shape(3, f, Geometry::Rect, "A")]);
        assert_eq!(pair_shapes(&old, &new).pairs, vec![(0, 0)]);
    }

    #[test]
    fn colours_change_smoothly_between_the_same_figure() {
        use ibis_doc_model::{Color, Rgb, Stroke};
        let f = EmuRect::new(0, 0, 100, 100);
        let paint = |shape: &mut Shape, fill: u32, line: u32, width: i64| {
            if let ShapeKind::Auto(a) = &mut shape.kind {
                a.fill = Fill::Solid(Color::opaque(Rgb(fill)));
                a.stroke = Some(Stroke::solid(Color::opaque(Rgb(line)), width));
            }
        };
        let mut a = shape(1, f, Geometry::Rect, "A");
        let mut b = shape(2, f, Geometry::Rect, "A");
        paint(&mut a, 0x000000, 0xff0000, 100);
        paint(&mut b, 0xff8040, 0x0000ff, 300);
        let mixed = blend(&a, &b, 0.5).expect("the same figure and words");
        let ShapeKind::Auto(m) = &mixed.kind else { panic!() };
        assert_eq!(m.fill, Fill::Solid(Color::opaque(Rgb(0x804020))));
        let line = m.stroke.as_ref().unwrap();
        assert_eq!((line.color, line.width), (Color::opaque(Rgb(0x800080)), 200));
        // At the ends it is the one or the other.
        assert_eq!(blend(&a, &b, 0.0).map(|s| s.kind), Some({ let mut s = b.clone(); if let ShapeKind::Auto(x) = &mut s.kind { x.fill = Fill::Solid(Color::opaque(Rgb(0))); x.stroke.as_mut().unwrap().color = Color::opaque(Rgb(0xff0000)); x.stroke.as_mut().unwrap().width = 100; } s.kind }));
        // Other words or another figure are faded, not blended.
        assert!(blend(&a, &shape(3, f, Geometry::Rect, "B"), 0.5).is_none());
        assert!(blend(&a, &shape(4, f, Geometry::Ellipse, "A"), 0.5).is_none());
    }

    #[test]
    fn halfway() {
        let mut a = shape(1, EmuRect::new(0, 0, 100, 100), Geometry::Rect, "");
        let mut b = shape(2, EmuRect::new(200, 100, 300, 100), Geometry::Rect, "");
        a.rotation = 21_600_000 - 600_000;
        b.rotation = 600_000;
        let (frame, rotation) = between(&a, &b, 0.5);
        assert_eq!(frame, EmuRect::new(100, 50, 200, 100));
        // The short way round: through 0, not the long way.
        assert_eq!(rotation, 0);
        assert_eq!(between(&a, &b, 0.0).0, a.frame);
        assert_eq!(between(&a, &b, 1.0).0, b.frame);
    }

    #[test]
    fn shapes_are_paired_by_word_and_char_options() {
        use ibis_doc_model::Transition;
        let f = EmuRect::new(0, 0, 100, 100);

        // Under byObject: different text does not pair
        let old = slide(vec![shape(1, f, Geometry::Rect, "Annual Report 2025")]);
        let mut new = slide(vec![shape(2, f, Geometry::Rect, "Annual Report 2026")]);
        assert_eq!(pair_shapes(&old, &new), Pairing { pairs: vec![], old_only: vec![0], new_only: vec![0] });

        // Under byWord: common words ("Annual", "Report") cause them to pair
        new.transition = Some(Transition { direction: Some("byWord".into()), ..Transition::new("morph") });
        assert_eq!(pair_shapes(&old, &new), Pairing { pairs: vec![(0, 0)], old_only: vec![], new_only: vec![] });

        // Under byWord: no common words -> no match
        let old_chars = slide(vec![shape(1, f, Geometry::Rect, "AlphaBeta")]);
        let mut new_chars = slide(vec![shape(2, f, Geometry::Rect, "BetaGamma")]);
        new_chars.transition = Some(Transition { direction: Some("byWord".into()), ..Transition::new("morph") });
        assert_eq!(pair_shapes(&old_chars, &new_chars), Pairing { pairs: vec![], old_only: vec![0], new_only: vec![0] });

        // Under byChar: common characters ("Beta") cause them to pair
        new_chars.transition = Some(Transition { direction: Some("byChar".into()), ..Transition::new("morph") });
        assert_eq!(pair_shapes(&old_chars, &new_chars), Pairing { pairs: vec![(0, 0)], old_only: vec![], new_only: vec![] });
    }
}
