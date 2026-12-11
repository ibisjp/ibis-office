// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A Marp deck made into slides (GitHub #404): each slide's blocks put in boxes by its kind (a cover, a section's title, a title and its body),
//! with the directives' size, page numbers, header, footer and colours, and the theme's colour scheme.
//!
//! The boxes are placed by the slide's margins and the theme's sizes only. How much room text takes is not guessed here: the drawing measures
//! it with the typefaces' own glyphs and fits the boxes (`ibis_office_render::marp_fit`), as it draws them.

use std::sync::Arc;

use ibis_doc_model::marp::{MarpOrigin, MarpRole, MarpSlideOrigin};
use ibis_doc_model::text::{AutoNumber, Bullet, Paragraph, Run, RunStyle, TextAlign, TextAutofit, TextBody, TextField, TextStyle, VerticalAnchor};
use ibis_doc_model::theme_color::{ThemeRef, ThemeSlot};
use ibis_doc_model::{Color, EmuRect, EmuSize, Fill, Presentation, Rgb, Shape, ShapeId, ShapeKind, Slide, SlideLink};

use super::parse::{self, Block, Image, Inline, Side};
use super::themes::{self, Theme};

/// EMU in a px of Marp's slide (96 px to the inch: 1280 px is 12 192 000 EMU, the width of a 16:9 slide).
pub const EMU_PER_PX: i64 = 9_525;
const EMU_PER_PT: f64 = 12_700.0;
/// PowerPoint's single line spacing, times the size (an Office rule, as the drawing's `font_metrics::POWERPOINT_SINGLE`): only for the first
/// place of a box, which the fitting measures again.
const POWERPOINT_SINGLE: f64 = 1.2;

/// The directives of one slide after the deck's and the slide's own are applied.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub paginate: bool,
    pub header: Option<String>,
    pub footer: Option<String>,
    pub class: Vec<String>,
    pub background_color: Option<Rgb>,
    pub color: Option<Rgb>,
    pub layout: Option<String>,
}

impl Settings {
    fn set(&mut self, key: &str, value: &str) {
        match key {
            "paginate" => self.paginate = parse::is_yaml_true(value),
            "header" => self.header = Some(parse::scalar(value)).filter(|s| !s.is_empty()),
            "footer" => self.footer = Some(parse::scalar(value)).filter(|s| !s.is_empty()),
            "class" => self.class = parse::scalar(value).split_whitespace().map(str::to_string).collect(),
            "backgroundColor" => self.background_color = css_color(&parse::scalar(value)),
            "color" => self.color = css_color(&parse::scalar(value)),
            "layout" => self.layout = Some(parse::scalar(value)),
            _ => {}
        }
    }
}

/// A colour of CSS: `#rgb`, `#rrggbb`, `rgb(r, g, b)`, or a few names.
pub fn css_color(value: &str) -> Option<Rgb> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let n = u32::from_str_radix(hex, 16).ok()?;
                let (r, g, b) = ((n >> 8) & 0xf, (n >> 4) & 0xf, n & 0xf);
                Some(Rgb((r * 17) << 16 | (g * 17) << 8 | b * 17))
            }
            6 => u32::from_str_radix(hex, 16).ok().map(Rgb),
            _ => None,
        };
    }
    if let Some(inner) = v.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<u32> = inner.split(',').filter_map(|p| p.trim().parse::<u32>().ok()).collect();
        return (parts.len() == 3).then(|| Rgb(parts[0].min(255) << 16 | parts[1].min(255) << 8 | parts[2].min(255)));
    }
    match v.as_str() {
        "white" => Some(Rgb::WHITE),
        "black" => Some(Rgb::BLACK),
        _ => None,
    }
}

/// What the slide is laid out as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Its title (and what follows it) in the middle (the first slide when it is short, `_class: lead`, `_layout: cover`).
    Cover,
    /// A heading alone: a section's title.
    Section,
    /// A title at the top and its body below.
    TitleBody,
    /// No heading: the body alone.
    Body,
}

/// Whether a deck's slide is a cover, a section's title, a title and body, or a body.
pub fn kind_of(index: usize, settings: &Settings, blocks: &[Block]) -> Kind {
    let title = matches!(blocks.iter().find(|b| !matches!(b, Block::Images(i) if i.iter().all(|i| i.background))), Some(Block::Heading { .. }));
    let rest: Vec<&Block> = blocks.iter().filter(|b| !matches!(b, Block::Images(i) if i.iter().all(|i| i.background))).skip(usize::from(title)).collect();
    let explicit = settings.layout.as_deref();
    if explicit == Some("cover") || settings.class.iter().any(|c| c == "lead") {
        return Kind::Cover;
    }
    if explicit == Some("section") && title {
        return Kind::Section;
    }
    if title && rest.is_empty() {
        return if index == 0 { Kind::Cover } else { Kind::Section };
    }
    // The first slide: a title with a line or two of text (no list, table, code or picture) is the deck's cover.
    if index == 0 && title && rest.len() <= 2 && rest.iter().all(|b| matches!(b, Block::Paragraph(_))) {
        return Kind::Cover;
    }
    if title { Kind::TitleBody } else { Kind::Body }
}

/// The slide size `size:` names (Marp Core: `16:9` 1280 × 720 px, `4:3` 960 × 720 px), in px.
pub fn size_px(size: Option<&str>) -> (f64, f64) {
    match size.map(str::trim) {
        Some("4:3") => (960.0, 720.0),
        _ => (1280.0, 720.0),
    }
}

/// The colours a slide's text and background follow: the theme's slots, or the directives' own colours.
struct Palette<'a> {
    colors: &'a [(String, Rgb)],
    settings: &'a Settings,
}

impl Palette<'_> {
    fn themed(&self, slot: ThemeSlot) -> Color {
        let reference = ThemeRef::new(slot, slot, &[]).expect("no transforms");
        Color::themed(reference, self.colors, Rgb::BLACK)
    }
    fn text(&self) -> Color {
        self.settings.color.map_or_else(|| self.themed(ThemeSlot::Tx1), Color::opaque)
    }
    fn heading(&self) -> Color {
        self.settings.color.map_or_else(|| self.themed(ThemeSlot::Tx2), Color::opaque)
    }
    fn background(&self) -> Color {
        self.settings.background_color.map_or_else(|| self.themed(ThemeSlot::Bg1), Color::opaque)
    }
}

fn run_style(color: Color, size_pt: f64) -> RunStyle {
    RunStyle { font_size: Some(hundredths(size_pt)), color: Some(color.rgb), color_theme: color.theme, ..Default::default() }
}

fn hundredths(pt: f64) -> u32 {
    (pt * 100.0).round().max(100.0) as u32
}

/// The runs of `inlines` in `base`'s format.
fn runs(inlines: &[Inline], base: &RunStyle, palette: &Palette) -> Vec<Run> {
    inlines
        .iter()
        .map(|inline| {
            let mut style = base.clone();
            if inline.bold {
                style.bold = Some(true);
            }
            if inline.italic {
                style.italic = Some(true);
            }
            if inline.strike {
                style.strike = ibis_doc_model::text::Strike::Single;
            }
            if inline.code {
                style.font = Some(crate::markdown::CODE_FONT.to_string());
            }
            if let Some(url) = &inline.link {
                style.link = Some(SlideLink::Url(url.clone()));
                if palette.settings.color.is_none() {
                    let link = palette.themed(ThemeSlot::Hlink);
                    style.color = Some(link.rgb);
                    style.color_theme = link.theme;
                }
                style.underline = true;
            }
            Run { text: inline.text.clone(), style }
        })
        .collect()
}

/// A paragraph of `runs` (lines broken at `\n` are paragraphs of their own, as PowerPoint's line breaks are).
fn paragraphs_of(runs: Vec<Run>, make: impl Fn(Vec<Run>, bool) -> Paragraph) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut line: Vec<Run> = Vec::new();
    for run in runs {
        let mut pieces = run.text.split('\n').peekable();
        while let Some(piece) = pieces.next() {
            if !piece.is_empty() {
                line.push(Run { text: piece.to_string(), style: run.style.clone() });
            }
            if pieces.peek().is_some() {
                let first = out.is_empty();
                out.push(make(std::mem::take(&mut line), !first));
            }
        }
    }
    let first = out.is_empty();
    out.push(make(line, !first));
    out
}

/// A text box shape with `body`.
fn text_shape(id: ShapeId, frame: EmuRect, body: TextBody) -> Shape {
    Shape::new(id, frame, ShapeKind::TextBox(body))
}

fn body_of(paragraphs: Vec<Paragraph>, size_pt: f64, color: Color, align: TextAlign, anchor: VerticalAnchor, autofit: TextAutofit) -> TextBody {
    let style = TextStyle { font_size: hundredths(size_pt), color: color.rgb, color_theme: color.theme, align, ..TextStyle::default() };
    TextBody { paragraphs: if paragraphs.is_empty() { vec![Paragraph::default()] } else { paragraphs }, style, anchor, autofit, wrap: true, ..TextBody::default() }
}

/// The lines of the slide's body (its paragraphs, lists, code, quotes and headings below the title), for one text box.
fn body_paragraphs(blocks: &[&Block], theme: &Theme, palette: &Palette) -> Vec<Paragraph> {
    let size = theme.font_px * 0.75;
    let em = (size * EMU_PER_PT) as i64;
    let base = run_style(palette.text(), size);
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(inlines) => out.extend(paragraphs_of(runs(inlines, &base, palette), |runs, line_break| Paragraph { runs, line_break, end_style: base.clone(), ..Default::default() })),
            Block::Heading { level, inlines } => {
                let factor = match level {
                    1 => theme.h1_em,
                    2 => theme.h2_em,
                    _ => 1.0,
                };
                let mut style = run_style(palette.heading(), size * factor);
                style.bold = Some(true);
                out.extend(paragraphs_of(runs(inlines, &style, palette), |runs, line_break| Paragraph { runs, line_break, end_style: style.clone(), ..Default::default() }));
            }
            Block::List(items) => {
                // The count of each ordered list's items, by depth.
                let mut counters = [0u32; 9];
                for (depth, number, inlines) in items {
                    let d = usize::from(*depth).min(8);
                    counters[d + 1..].iter_mut().for_each(|c| *c = 0);
                    let bullet = match number {
                        Some(n) => {
                            if counters[d] == 0 {
                                counters[d] = *n;
                            }
                            let label = counters[d];
                            counters[d] += 1;
                            Bullet { text: format!("{label}."), picture: None, size: 100_000, color: None, color_theme: None, auto: Some(AutoNumber { scheme: "arabicPeriod".into(), start_at: label }), symbol: None, font: None }
                        }
                        None => Bullet { text: ["•", "–", "◦"][d % 3].to_string(), picture: None, size: 100_000, color: None, color_theme: None, auto: None, symbol: None, font: None },
                    };
                    let mut paragraph = Paragraph { runs: runs(inlines, &base, palette), end_style: base.clone(), level: *depth, ..Default::default() };
                    // Each depth one em further in, the bullet hanging an em to the left of the text.
                    paragraph.margin_left = em * (i64::from(*depth) + 1);
                    paragraph.indent = -em;
                    paragraph.bullet = Some(bullet);
                    for run in &mut paragraph.runs {
                        run.text = run.text.replace('\n', " ");
                    }
                    out.push(paragraph);
                }
            }
            Block::Code { text, .. } => {
                let mut style = base.clone();
                style.font = Some(crate::markdown::CODE_FONT.to_string());
                for line in text.split('\n') {
                    out.push(Paragraph { runs: vec![Run { text: line.to_string(), style: style.clone() }], end_style: style.clone(), ..Default::default() });
                }
            }
            Block::Quote(lines) => {
                let mut style = base.clone();
                style.italic = Some(true);
                for inlines in lines {
                    let mut paragraph = Paragraph { runs: runs(inlines, &style, palette), end_style: style.clone(), ..Default::default() };
                    paragraph.margin_left = em;
                    out.push(paragraph);
                }
            }
            Block::Table { .. } | Block::Images(_) => {}
        }
    }
    out
}

/// What a slide's body holds besides its text: tables and pictures, each a part of the body's room.
enum Item<'a> {
    Text(Vec<&'a Block>),
    Table(&'a Block),
    Images(&'a [Image]),
}

/// The deck's pictures: read from the file's folder (`base_dir`); `None` when there is none to read (a missing file, the browser).
fn load_image(src: &str, base_dir: Option<&std::path::Path>) -> Option<(ibis_doc_model::MediaFormat, Vec<u8>)> {
    if src.starts_with("http://") || src.starts_with("https://") {
        return None;
    }
    crate::markdown::load_image_file(src, base_dir)
}

/// The size of a picture in px (96 to the inch), as the file says it.
fn image_px(data: &[u8], format: ibis_doc_model::MediaFormat) -> (f64, f64) {
    crate::markdown::infer_image_dimensions_px(data, format).map_or((0.0, 0.0), |(w, h)| (f64::from(w), f64::from(h)))
}

/// `frame` shrunk (never grown) to keep the picture's `w × h`, put at the middle of the room.
fn contain(room: EmuRect, w: f64, h: f64) -> EmuRect {
    if w <= 0.0 || h <= 0.0 {
        return room;
    }
    let scale = (room.width as f64 / w).min(room.height as f64 / h);
    let (fw, fh) = ((w * scale) as i64, (h * scale) as i64);
    EmuRect::new(room.x + (room.width - fw) / 2, room.y + (room.height - fh) / 2, fw, fh)
}

/// The slides made of a deck: the presentation `presentation` (an empty one, its theme and layouts) gets them.
pub struct Deck {
    pub theme: Theme,
    pub size_px: (f64, f64),
}

/// Make `text`'s slides into `presentation` (whose slides are replaced) and return where they came from.
pub fn build(text: &str, base_dir: Option<&std::path::Path>, presentation: &mut Presentation) -> MarpOrigin {
    let front = parse::front_matter(text);
    let named_theme = front.get("theme").map(parse::scalar);
    let theme = named_theme.as_deref().and_then(themes::theme).unwrap_or_else(themes::default_theme);
    let (width_px, height_px) = size_px(front.get("size").map(parse::scalar).as_deref());
    let heading_divider = front.get("headingDivider").and_then(|v| parse::scalar(v).trim().parse::<u8>().ok()).unwrap_or(0).min(6);
    presentation.slide_size = EmuSize::new((width_px * EMU_PER_PX as f64) as i64, (height_px * EMU_PER_PX as f64) as i64);
    presentation.theme_colors = theme.colors.clone();
    presentation.resolve_theme_colors();

    let blank_layout = presentation.layouts.iter().find(|l| l.placeholders.is_empty()).or_else(|| presentation.layouts.last()).cloned();
    let pieces = parse::split_slides(text, front.range.as_ref(), heading_divider);
    // The deck's local directives from the front matter, then each slide's own (`_x` for that slide only).
    let mut inherited = Settings::default();
    let mut first_only: Vec<(String, String)> = Vec::new();
    for (key, value) in &front.entries {
        match key.strip_prefix('_') {
            Some(local) => first_only.push((local.to_string(), value.clone())),
            None => inherited.set(key, value),
        }
    }
    let mut slides = Vec::new();
    let mut origins = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        let content = parse::read_slide(&text[piece.range.clone()]);
        for (key, value) in content.directives.iter().filter(|(k, _)| !k.starts_with('_')) {
            inherited.set(key, value);
        }
        let mut settings = inherited.clone();
        if index == 0 {
            for (key, value) in &first_only {
                settings.set(key, value);
            }
        }
        for (key, value) in content.directives.iter().filter_map(|(k, v)| k.strip_prefix('_').map(|k| (k, v))) {
            settings.set(key, value);
        }
        let id = presentation.new_slide_id();
        let mut slide = match &blank_layout {
            Some(layout) => Slide::from_layout(id, layout),
            None => Slide::new(id),
        };
        let roles = lay_out(presentation, &mut slide, index, &settings, &content.blocks, &theme, (width_px, height_px), base_dir);
        slide.notes = content.notes.join("\n");
        origins.push(MarpSlideOrigin { id, range: piece.range.clone(), separator: piece.separator.clone(), built: Slide::new(id), roles });
        slides.push(slide);
    }
    presentation.slides = slides;
    presentation.renumber_slides();
    for (origin, slide) in origins.iter_mut().zip(&presentation.slides) {
        origin.built = slide.clone();
    }
    MarpOrigin {
        text: text.to_string(),
        front_matter: front.range.clone(),
        slides: origins,
        theme: named_theme.filter(|n| themes::theme(n).is_some()).unwrap_or_else(|| theme.name.clone()),
        fitted: false,
    }
}

/// Put the slide's blocks in boxes; the shapes' roles.
#[allow(clippy::too_many_arguments)]
fn lay_out(presentation: &mut Presentation, slide: &mut Slide, index: usize, settings: &Settings, blocks: &[Block], theme: &Theme, (w_px, h_px): (f64, f64), base_dir: Option<&std::path::Path>) -> Vec<(ShapeId, MarpRole)> {
    let colors = presentation.theme_colors.clone();
    let palette = Palette { colors: &colors, settings };
    let px = |v: f64| (v * EMU_PER_PX as f64).round() as i64;
    // A box from its edges (px): boxes that meet share an edge, none is past the slide by a rounding.
    let edges = |x0: f64, y0: f64, x1: f64, y1: f64| EmuRect::new(px(x0), px(y0), px(x1) - px(x0), px(y1) - px(y0));
    let mut roles = Vec::new();
    let mut add = |slide: &mut Slide, shape: Shape, role: MarpRole, name: &str| {
        roles.push((shape.id, role));
        slide.shape_names.insert(shape.id, name.to_string());
        slide.shapes.push(shape);
    };
    slide.background = Fill::Solid(palette.background());
    let pad = theme.padding_px;
    // The room the slide's own content has: the slide less its margins, less the side a background picture takes.
    let (mut left, mut right) = (pad, w_px - pad);
    for image in blocks.iter().filter_map(|b| if let Block::Images(i) = b { Some(i) } else { None }).flatten().filter(|i| i.background) {
        let Some((format, data)) = load_image(&image.src, base_dir) else { continue };
        let media = presentation.add_media(format, data.clone());
        let frame = match image.split {
            Some((Side::Left, share)) => {
                left = w_px * share + pad;
                edges(0.0, 0.0, w_px * share, h_px)
            }
            Some((Side::Right, share)) => {
                right = w_px * (1.0 - share) - pad;
                edges(w_px * (1.0 - share), 0.0, w_px, h_px)
            }
            None => edges(0.0, 0.0, w_px, h_px),
        };
        let mut picture = ibis_doc_model::Picture::new(media);
        // The picture covers its room (CSS's `background-size: cover`): cut to the room's shape.
        let (iw, ih) = image_px(&data, format);
        if iw > 0.0 && ih > 0.0 {
            let (rw, rh) = (frame.width as f64, frame.height as f64);
            let (sx, sy) = (rw / iw, rh / ih);
            let scale = sx.max(sy);
            let (cw, ch) = (iw * scale, ih * scale);
            let cut_x = ((cw - rw) / 2.0 / cw * 100_000.0).round() as i32;
            let cut_y = ((ch - rh) / 2.0 / ch * 100_000.0).round() as i32;
            picture.crop = ibis_doc_model::Crop { left: cut_x, right: cut_x, top: cut_y, bottom: cut_y };
        }
        let id = presentation.new_shape_id();
        add(slide, Shape::new(id, frame, ShapeKind::Picture(picture)), MarpRole::Background, "Background Picture");
    }
    let (top, bottom) = (pad, h_px - pad);
    let content: Vec<&Block> = blocks.iter().filter(|b| !matches!(b, Block::Images(i) if i.iter().all(|i| i.background))).collect();
    let kind = kind_of(index, settings, blocks);
    let size = theme.font_px * 0.75;
    let title_size = |level: u8| size * if level <= 1 { theme.h1_em } else { theme.h2_em };
    let insets = ibis_doc_model::Insets::default();
    let insets_h = (insets.top + insets.bottom) as f64 / EMU_PER_PX as f64;
    let line_px = |pt: f64| pt * POWERPOINT_SINGLE / 0.75;
    let (title, rest): (Option<(u8, &Vec<Inline>)>, Vec<&Block>) = match content.first() {
        Some(Block::Heading { level, inlines }) => (Some((*level, inlines)), content[1..].to_vec()),
        _ => (None, content.clone()),
    };
    let title_body = |level: u8, inlines: &[Inline], align: TextAlign, anchor: VerticalAnchor| {
        let mut style = run_style(palette.heading(), title_size(level));
        style.bold = Some(true);
        let paragraphs = paragraphs_of(runs(inlines, &style, &palette), |runs, line_break| Paragraph { runs, line_break, end_style: style.clone(), ..Default::default() });
        body_of(paragraphs, title_size(level), palette.heading(), align, anchor, TextAutofit::Shrink)
    };
    match kind {
        Kind::Cover | Kind::Section => {
            let align = if kind == Kind::Cover { TextAlign::Center } else { TextAlign::Left };
            let level = title.map_or(1, |(l, _)| l);
            let title_h = line_px(title_size(level)) + insets_h;
            let paragraphs = body_paragraphs(&rest, theme, &palette);
            let has_sub = !rest.is_empty();
            let sub_h = if has_sub { line_px(size) * paragraphs.len() as f64 + insets_h } else { 0.0 };
            let group = (title_h + sub_h).min(bottom - top);
            let y0 = top + ((bottom - top) - group) / 2.0;
            if let Some((level, inlines)) = title {
                let id = presentation.new_shape_id();
                let body = title_body(level, inlines, align, VerticalAnchor::Bottom);
                add(slide, text_shape(id, edges(left, y0, right, y0 + title_h), body), MarpRole::Title, "Title");
            }
            if has_sub {
                let id = presentation.new_shape_id();
                let body = body_of(paragraphs, size, palette.text(), align, VerticalAnchor::Top, TextAutofit::Shrink);
                let h = (bottom - (y0 + title_h)).min(sub_h.max(line_px(size) + insets_h));
                add(slide, text_shape(id, edges(left, y0 + title_h, right, y0 + title_h + h), body), MarpRole::Body, "Subtitle");
            }
        }
        Kind::TitleBody | Kind::Body => {
            let mut y = top;
            if let Some((level, inlines)) = title {
                let h = line_px(title_size(level)) + insets_h;
                let id = presentation.new_shape_id();
                add(slide, text_shape(id, edges(left, y, right, y + h), title_body(level, inlines, TextAlign::Left, VerticalAnchor::Top)), MarpRole::Title, "Title");
                y += h;
            }
            // The body's parts, in their order: runs of text blocks, tables, rows of pictures.
            let mut items: Vec<Item> = Vec::new();
            for block in &rest {
                match block {
                    Block::Table { .. } => items.push(Item::Table(block)),
                    Block::Images(images) => {
                        if images.iter().any(|i| !i.background) {
                            items.push(Item::Images(images));
                        }
                    }
                    _ => match items.last_mut() {
                        Some(Item::Text(list)) => list.push(block),
                        _ => items.push(Item::Text(vec![block])),
                    },
                }
            }
            if !items.is_empty() {
                let share = (bottom - y) / items.len() as f64;
                for (n, item) in items.iter().enumerate() {
                    let room = edges(left, y + share * n as f64, right, y + share * (n + 1) as f64);
                    match item {
                        Item::Text(list) => {
                            let id = presentation.new_shape_id();
                            let body = body_of(body_paragraphs(list, theme, &palette), size, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                            add(slide, text_shape(id, room, body), MarpRole::Body, "Body");
                        }
                        Item::Table(Block::Table { align, rows }) => {
                            let id = presentation.new_shape_id();
                            let table = table_of(align, rows, room, size, &palette);
                            add(slide, Shape::new(id, room, ShapeKind::Table(Box::new(table))), MarpRole::Table, "Table");
                        }
                        Item::Images(images) => {
                            let shown: Vec<&Image> = images.iter().filter(|i| !i.background).collect();
                            let cell_w = room.width / shown.len().max(1) as i64;
                            for (k, image) in shown.iter().enumerate() {
                                let cell = EmuRect::new(room.x + cell_w * k as i64, room.y, cell_w, room.height);
                                match load_image(&image.src, base_dir) {
                                    Some((format, data)) => {
                                        let (iw, ih) = image_px(&data, format);
                                        let frame = match (image.width, image.height) {
                                            (None, None) => contain(cell, iw, ih),
                                            (w, h) => {
                                                let (fw, fh) = match (w, h) {
                                                    (Some(w), Some(h)) => (w, h),
                                                    (Some(w), None) => (w, if iw > 0.0 { w * ih / iw } else { w }),
                                                    (None, Some(h)) => (if ih > 0.0 { h * iw / ih } else { h }, h),
                                                    (None, None) => (iw, ih),
                                                };
                                                // A size of its own, kept within the room (shrunk with its shape kept when it is larger).
                                                let fit = contain(cell, fw * EMU_PER_PX as f64, fh * EMU_PER_PX as f64);
                                                let (gw, gh) = ((fw * EMU_PER_PX as f64) as i64, (fh * EMU_PER_PX as f64) as i64);
                                                if gw <= cell.width && gh <= cell.height { EmuRect::new(cell.x, cell.y, gw, gh) } else { fit }
                                            }
                                        };
                                        let media = presentation.add_media(format, data);
                                        let mut picture = ibis_doc_model::Picture::new(media);
                                        picture.name = image.alt.clone();
                                        let id = presentation.new_shape_id();
                                        add(slide, Shape::new(id, frame, ShapeKind::Picture(picture)), MarpRole::Picture, "Picture");
                                        slide.aspect_locked.insert(id);
                                    }
                                    None => {
                                        // A picture that cannot be read: a box with its name in it, where the picture would be.
                                        let label = if image.alt.is_empty() { image.src.clone() } else { format!("{} ({})", image.alt, image.src) };
                                        let mut auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::None, Some(ibis_doc_model::Stroke::solid(palette.text(), 12_700)));
                                        auto.text = Some(body_of(vec![Paragraph { runs: vec![Run { text: label, style: run_style(palette.text(), size) }], ..Default::default() }], size, palette.text(), TextAlign::Center, VerticalAnchor::Middle, TextAutofit::Shrink));
                                        let id = presentation.new_shape_id();
                                        add(slide, Shape::new(id, cell, ShapeKind::Auto(auto)), MarpRole::Missing, "Missing Picture");
                                    }
                                }
                            }
                        }
                        Item::Table(_) => {}
                    }
                }
            }
        }
    }
    // The header and the footer in the top and bottom margins; the page number at the bottom right.
    let small = theme.small_px * 0.75;
    let band = |y: f64| edges(pad, y, w_px - pad, y + pad);
    let mark = |text: Vec<Run>, align: TextAlign| body_of(vec![Paragraph { runs: text, ..Default::default() }], small, palette.text(), align, VerticalAnchor::Middle, TextAutofit::Shrink);
    if let Some(header) = &settings.header {
        let id = presentation.new_shape_id();
        add(slide, text_shape(id, band(0.0), mark(runs(&parse::inlines(header), &run_style(palette.text(), small), &palette), TextAlign::Left)), MarpRole::Header, "Header");
    }
    if let Some(footer) = &settings.footer {
        let id = presentation.new_shape_id();
        let frame = edges(pad, h_px - pad, pad + (w_px - 2.0 * pad) * 0.75, h_px);
        add(slide, text_shape(id, frame, mark(runs(&parse::inlines(footer), &run_style(palette.text(), small), &palette), TextAlign::Left)), MarpRole::Footer, "Footer");
    }
    if settings.paginate {
        let id = presentation.new_shape_id();
        let mut style = run_style(palette.text(), small);
        style.field = Some(TextField::SlideNumber);
        let frame = edges(w_px - pad - (w_px - 2.0 * pad) * 0.25, h_px - pad, w_px - pad, h_px);
        add(slide, text_shape(id, frame, mark(vec![Run { text: (index + 1).to_string(), style }], TextAlign::Right)), MarpRole::Number, "Slide Number");
    }
    roles
}

/// A table of `rows` (the first the header) in `room`: its columns share the room's width, its rows its height.
fn table_of(align: &[Option<char>], rows: &[Vec<Vec<Inline>>], room: EmuRect, size: f64, palette: &Palette) -> ibis_doc_model::table::Table {
    use ibis_doc_model::table::{CellBorders, Table, TableCell, TableRow};
    let columns = align.len().max(1);
    let column_w = room.width / columns as i64;
    let row_h = room.height / rows.len().max(1) as i64;
    let line = Some(ibis_doc_model::Stroke::solid(palette.themed(ThemeSlot::Bg1), 12_700));
    let table_rows = rows
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            let header = r == 0;
            let (fill, color) = if header {
                (palette.themed(ThemeSlot::Accent1), palette.themed(ThemeSlot::Bg1))
            } else {
                (palette.themed(if r % 2 == 1 { ThemeSlot::Bg2 } else { ThemeSlot::Bg1 }), palette.text())
            };
            let mut base = run_style(color, size);
            if header {
                base.bold = Some(true);
            }
            let cells = cells
                .iter()
                .enumerate()
                .map(|(c, inlines)| {
                    let a = match align.get(c).copied().flatten() {
                        Some('c') => TextAlign::Center,
                        Some('r') => TextAlign::Right,
                        _ => TextAlign::Left,
                    };
                    let paragraph = Paragraph { runs: runs(inlines, &base, palette), end_style: base.clone(), align: Some(a), ..Default::default() };
                    let body = body_of(vec![paragraph], size, color, a, VerticalAnchor::Top, TextAutofit::None);
                    TableCell { text: body, fill: Fill::Solid(fill), borders: CellBorders { left: line.clone(), right: line.clone(), top: line.clone(), bottom: line.clone(), tl_to_br: None, bl_to_tr: None }, column_span: 1, row_span: 1, merged: false }
                })
                .collect();
            TableRow { height: row_h, cells, source: None }
        })
        .collect();
    let mut table = Table::new_grid(1, 1, room.width, room.height);
    table.columns = vec![column_w; columns];
    table.rows = table_rows;
    table.column_sources = Vec::new();
    table
}

/// The presentation's Marp origin, as `build` made it.
pub fn origin(presentation: &Presentation) -> Option<&Arc<MarpOrigin>> {
    presentation.marp.as_ref()
}
