// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a presentation opened from a Marp Markdown file came from (GitHub #404): the file's text, where each slide's lines are, and the
//! slides as they were made from them. Saving the presentation as Markdown writes a slide that is still what it was made as with its own
//! lines, byte for byte, and only a changed slide anew (`ibis_formats::marp::write`).

use crate::model::{ShapeId, Slide, SlideId};

/// The Markdown a Marp deck was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarpOrigin {
    /// The file's text (without a byte order mark; its line ends as they were).
    pub text: String,
    /// The front matter, its `---` lines included (`None`: the file has none).
    pub front_matter: Option<std::ops::Range<usize>>,
    /// The slides in the file's order.
    pub slides: Vec<MarpSlideOrigin>,
    /// The theme the file names (`theme:`; `default` when it names none or one that is not known).
    pub theme: String,
    /// The text of the slides has been fitted to their boxes (the shrink of an overflowing body: `fit` of the drawing), and `built` is as fitted.
    pub fitted: bool,
}

/// A `:::handout ... :::` block preserved for handout DOCX export (#404 stage 2-D).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarpHandoutBlock {
    /// Original fenced block text (including opening/closing `:::...` lines) for lossless `.md` round-trip.
    pub raw: String,
    /// Inner Markdown body (without the opening/closing fence lines) for handout DOCX export.
    pub body: String,
}

/// One slide of a Marp deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarpSlideOrigin {
    /// The slide made of it.
    pub id: SlideId,
    /// Its lines in `MarpOrigin::text` (from after the separator before it to the separator after it).
    pub range: std::ops::Range<usize>,
    /// The separator after it (`---` and its line end, the blank lines round it as they were), empty for the last slide or a slide ended by a heading (`headingDivider`).
    pub separator: std::ops::Range<usize>,
    /// The slide as it was made (and fitted): a slide that is still equal to it is written as its own lines.
    pub built: Slide,
    /// What each shape made for the slide is (a shape added later has none: it is written as body text).
    pub roles: Vec<(ShapeId, MarpRole)>,
    /// `:::handout` blocks belonging to this slide (excluded from slide shapes and presenter notes).
    pub handouts: Vec<MarpHandoutBlock>,
    /// Original fenced code blocks (`(shape_id, language, source)`) rendered as technical diagrams or native charts (#404 stage 3a).
    pub diagrams: Vec<(ShapeId, String, String)>,
}

/// What a shape made from a Marp slide stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarpRole {
    /// The slide's heading.
    Title,
    /// The text below it (paragraphs, lists, code).
    Body,
    /// The `header` directive's text.
    Header,
    /// The `footer` directive's text.
    Footer,
    /// The page number (`paginate`).
    Number,
    /// A background picture (`![bg]`).
    Background,
    /// A picture of the slide's text (`![](…)`).
    Picture,
    /// A table.
    Table,
    /// The box shown for a picture that could not be read.
    Missing,
    /// A brand logo placed in the corner margin (brand YAML).
    Logo,
    /// A decorative card frame, accent bar, or timeline connector added by a structured layout (`_layout`).
    Decoration,
    /// A technical diagram (`arch`, `dot`/`graphviz`, `d2`, `mermaid`, `plantuml`) or native `bench` chart (#404 stage 3a).
    Diagram,
}
