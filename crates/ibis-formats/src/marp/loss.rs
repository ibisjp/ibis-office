// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What saving a Marp deck as Markdown would lose (K0284): the deck's Markdown (`write::write`) read again (`super::open`, the same way the deck was
//! opened) and compared with the deck as it is, slide by slide. An edit the Markdown can say (a text typed, a theme chosen) reads back as it is; one it
//! cannot (a title moved, a paragraph centred, a shape added or coloured, a slide's transition) reads back as the slide was made, and is listed here so
//! that the saving can ask before it is thrown away.
//!
//! The deck in the window was fitted as it was opened (`ibis_office_render::marp_fit`: the shrink of an overflowing body and the rows of a table) and the
//! deck read again here is not: what the fitting sets is left out of the comparison (`unfit`), so a text typed into a box is not a loss.

use ibis_doc_model::text::TextBody;
use ibis_doc_model::{Presentation, ShapeId, ShapeKind, Slide};

/// What of a slide the Markdown cannot keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LossKind {
    /// A shape added, removed, or made another kind (a picture replaced, a shape grouped).
    Shapes,
    /// A shape moved, resized, turned or flipped.
    Position,
    /// The format of a text: a paragraph's alignment or spacing, a run's font, size or colour, a box's insets.
    TextFormat,
    /// The look of a shape other than its text: its fill, line, picture's crop, a table's cells.
    ShapeFormat,
    /// The slide's own settings: background, transition, animations, comments, hidden, links.
    Slide,
    /// Slides added, removed or put in another order that the Markdown makes otherwise.
    Slides,
}

/// A loss on one slide (`slide`: 1-based, of the deck as it is).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loss {
    pub slide: usize,
    pub kind: LossKind,
}

/// What saving `presentation` (a Marp deck) as its Markdown would lose; empty when the Markdown reads back as the deck is (no edit, or only edits the
/// Markdown can say). `base_dir` is the folder of the deck's file (its pictures are read from it, as when it was opened). A deck that is not a Marp
/// deck (no `Presentation::marp`) is written fresh: every slide's look but its text is lost, and that is what is listed.
pub fn losses(presentation: &Presentation, base_dir: Option<&std::path::Path>) -> Vec<Loss> {
    // A theme chosen is said by the front matter's `theme:`, but a deck read in another theme is laid out by that theme (its margins and sizes): the
    // deck is compared in the theme it was opened in, so that the theme is not taken for an edit of every slide.
    let mut deck = presentation.clone();
    if let Some(origin) = presentation.marp.as_deref() {
        let now = super::themes::theme_of_colors(&presentation.theme_colors).map(|t| t.name);
        if let (Some(_), Some(opened)) = (now.filter(|n| *n != origin.theme), super::themes::theme(&origin.theme)) {
            let fonts = deck.theme_fonts.clone();
            // (A theme of the themes' table is always one the command takes.)
            let _ = deck.apply(ibis_doc_model::Command::SetTheme { colors: opened.colors, fonts });
        }
    }
    let markdown = super::write::write(&deck);
    match super::open(markdown.as_bytes(), base_dir) {
        Ok(read) => compare(&deck, &read.presentation),
        // A Markdown that cannot be read again keeps nothing: every slide is lost.
        Err(_) => (1..=presentation.slides.len()).map(|slide| Loss { slide, kind: LossKind::Slides }).collect(),
    }
}

/// The losses of `now` (the deck as it is) against `read` (its Markdown read again).
pub fn compare(now: &Presentation, read: &Presentation) -> Vec<Loss> {
    let mut out = Vec::new();
    let mut push = |slide: usize, kind: LossKind| {
        let loss = Loss { slide, kind };
        if !out.contains(&loss) {
            out.push(loss);
        }
    };
    for (n, slide) in now.slides.iter().enumerate() {
        let number = n + 1;
        let Some(other) = read.slides.get(n) else {
            push(number, LossKind::Slides);
            continue;
        };
        for kind in slide_losses(slide, other) {
            push(number, kind);
        }
    }
    // A slide the Markdown makes that the deck does not have (a slide's text split in two, a separator typed in a text).
    if read.slides.len() > now.slides.len() {
        push(now.slides.len().max(1), LossKind::Slides);
    }
    out
}

/// What of `now` is not as in `read`, the same slide read again.
fn slide_losses(now: &Slide, read: &Slide) -> Vec<LossKind> {
    let mut out = Vec::new();
    if now.shapes.len() != read.shapes.len() || now.groups.len() != read.groups.len() {
        out.push(LossKind::Shapes);
    } else {
        for (a, b) in now.shapes.iter().zip(&read.shapes) {
            if std::mem::discriminant(&a.kind) != std::mem::discriminant(&b.kind) {
                out.push(LossKind::Shapes);
                continue;
            }
            let table = matches!(a.kind, ShapeKind::Table(_));
            // (A table's height is its rows', which the fitting sets.)
            let frame = |s: &ibis_doc_model::Shape| (s.frame.x, s.frame.y, s.frame.width, if table { 0 } else { s.frame.height }, s.rotation, s.flip_h, s.flip_v);
            if frame(a) != frame(b) {
                out.push(LossKind::Position);
            }
            let (ka, kb) = (unfit(&a.kind), unfit(&b.kind));
            if ka != kb {
                let texts = (text_of(&ka), text_of(&kb));
                match texts {
                    (Some(ta), Some(tb)) if ta != tb => out.push(LossKind::TextFormat),
                    _ => out.push(LossKind::ShapeFormat),
                }
            }
        }
        // The shapes' own settings kept by id: compared by their places in the slide.
        let place = |slide: &Slide, id: &ShapeId| slide.shapes.iter().position(|s| s.id == *id);
        let hidden = |slide: &Slide| {
            let mut v: Vec<usize> = slide.hidden_shapes.iter().filter_map(|id| place(slide, id)).collect();
            v.sort_unstable();
            v
        };
        let links = |slide: &Slide| {
            let mut v: Vec<usize> = slide.shape_links.keys().filter_map(|id| place(slide, id)).collect();
            v.sort_unstable();
            v
        };
        if hidden(now) != hidden(read) || links(now) != links(read) {
            out.push(LossKind::Slide);
        }
    }
    if now.background != read.background
        || now.transition != read.transition
        || now.animations.len() != read.animations.len()
        || now.comments.len() != read.comments.len()
        || now.hidden != read.hidden
        || now.hide_backdrop != read.hide_backdrop
    {
        out.push(LossKind::Slide);
    }
    out
}

/// `kind` without what the fitting of a Marp deck sets: a shrinking body's scale, a table's rows' heights and its cells' sizes (a table has no scale of its
/// own: the fitting sets its runs' sizes), and with each paragraph's runs of one format as one run (a text typed in the middle of a run may split it).
fn unfit(kind: &ShapeKind) -> ShapeKind {
    let mut kind = kind.clone();
    match &mut kind {
        ShapeKind::TextBox(body) => unfit_body(body),
        ShapeKind::Auto(auto) => {
            if let Some(body) = auto.text.as_mut() {
                unfit_body(body);
            }
        }
        ShapeKind::Table(table) => {
            for row in &mut table.rows {
                row.height = 0;
                for cell in &mut row.cells {
                    unfit_body(&mut cell.text);
                    cell.text.style.font_size = 0;
                    for paragraph in &mut cell.text.paragraphs {
                        for run in &mut paragraph.runs {
                            run.style.font_size = None;
                        }
                        paragraph.end_style.font_size = None;
                    }
                    merge_runs(&mut cell.text);
                }
            }
        }
        _ => {}
    }
    kind
}

fn unfit_body(body: &mut TextBody) {
    body.font_scale = 100_000;
    merge_runs(body);
}

/// Each paragraph's neighbouring runs of one format joined, and its empty runs dropped.
fn merge_runs(body: &mut TextBody) {
    for paragraph in &mut body.paragraphs {
        let mut runs: Vec<ibis_doc_model::text::Run> = Vec::with_capacity(paragraph.runs.len()); // limit-ok: no more runs than the paragraph already holds in memory
        for mut run in paragraph.runs.drain(..) {
            if run.text.is_empty() {
                continue;
            }
            one_order(&mut run.style);
            match runs.last_mut() {
                Some(last) if last.style == run.style => last.text.push_str(&run.text),
                _ => runs.push(run),
            }
        }
        paragraph.runs = runs;
        one_order(&mut paragraph.end_style);
    }
}

/// The deck's two typefaces (its Latin and its East Asian one) are put on a run as `font` and `fallback_font` by the script of its first character:
/// a text typed after a Latin character keeps the Latin one first, the Markdown read back starts a run at the script (and a paragraph's end takes its
/// last run's). Either way round they are the one pair, so it is put in one order.
fn one_order(style: &mut ibis_doc_model::text::RunStyle) {
    if let (Some(a), Some(b)) = (&style.font, &style.fallback_font)
        && a > b
    {
        std::mem::swap(&mut style.font, &mut style.fallback_font);
    }
}

fn text_of(kind: &ShapeKind) -> Option<&TextBody> {
    match kind {
        ShapeKind::TextBox(body) => Some(body),
        ShapeKind::Auto(auto) => auto.text.as_ref(),
        _ => None,
    }
}

/// Whether a loss of `kinds` would be worth asking about (every kind is: a deck with no loss saves without a question).
pub fn any(losses: &[Loss]) -> bool {
    !losses.is_empty()
}

/// The losses in words for a program (the MCP server's refusal and warning): `slide 3: position, text format; slide 5: shapes`.
pub fn describe(losses: &[Loss]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut slides: Vec<usize> = losses.iter().map(|l| l.slide).collect();
    slides.dedup();
    for slide in slides {
        let kinds: Vec<&str> = losses.iter().filter(|l| l.slide == slide).map(|l| l.kind.name()).collect();
        parts.push(format!("slide {slide}: {}", kinds.join(", ")));
    }
    parts.join("; ")
}

impl LossKind {
    /// The kind's name in a program's words (`describe`).
    pub fn name(self) -> &'static str {
        match self {
            LossKind::Shapes => "shapes added or removed",
            LossKind::Position => "position or size",
            LossKind::TextFormat => "text format (alignment, size, colour)",
            LossKind::ShapeFormat => "shape format (fill, line)",
            LossKind::Slide => "slide settings (background, transition, animation)",
            LossKind::Slides => "slides",
        }
    }
}
