// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A Marp deck made into slides (GitHub #404): each slide's blocks put in boxes by its kind (a cover, a section's title, a title and its body),
//! with the directives' size, page numbers, header, footer and colours, and the theme's colour scheme.
//!
//! The boxes are placed by the slide's margins and the theme's sizes only. How much room text takes is not guessed here: the drawing measures
//! it with the typefaces' own glyphs and fits the boxes (`ibis_office_render::marp_fit`), as it draws them.

use std::sync::Arc;

use ibis_doc_model::document_types::{is_csv, is_tsv};
use ibis_doc_model::marp::{MarpHandoutBlock, MarpOrigin, MarpRole, MarpSlideOrigin};
use ibis_doc_model::text::{AutoNumber, Bullet, FontSet, Paragraph, Run, RunStyle, TextAlign, TextAutofit, TextBody, TextField, TextStyle, ThemeFonts, VerticalAnchor};
use ibis_doc_model::theme_color::{ThemeRef, ThemeSlot};
use ibis_doc_model::{Color, EmuRect, EmuSize, Fill, Presentation, Rgb, Shape, ShapeId, ShapeKind, Slide, SlideId, SlideLink};

use super::parse::{self, Block, FrontMatter, Image, Inline, Side};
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
    /// `animate` (#394): `bullets`, `cards` or `fade`.
    pub animate: Option<String>,
    /// `transition` (#394): an effect and its time (`morph 650ms`).
    pub transition: Option<String>,
    /// `chart` (#394): the slide's data block (```` ```csv ````, ```` ```tsv ```` or a table) as a chart of a kind, with a title (`column "売上"`).
    pub chart: Option<String>,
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
            "animate" => self.animate = Some(parse::scalar(value)).filter(|s| !s.is_empty()),
            "transition" => self.transition = Some(parse::scalar(value)).filter(|s| !s.is_empty()),
            "chart" => self.chart = Some(value.trim().to_string()).filter(|s| !s.is_empty()),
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

/// Brand styling overrides loaded from inline front matter (`brand:`) or a relative `.yaml`/`.yml` file (#404 stage 2-C).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrandSpec {
    pub primary: Option<Rgb>,
    pub secondary: Option<Rgb>,
    pub accent: Option<Rgb>,
    pub background: Option<Rgb>,
    pub text: Option<Rgb>,
    pub heading: Option<Rgb>,
    pub muted: Option<Rgb>,
    pub heading_font: Option<String>,
    pub body_font: Option<String>,
    pub font_px: Option<f64>,
    pub padding_px: Option<f64>,
    pub logo: Option<String>,
}

impl BrandSpec {
    /// Parse `BrandSpec` from key/value pairs (external brand YAML and/or inline front matter `brand:`).
    pub fn from_entries(entries: &[(String, String)]) -> Option<Self> {
        let mut spec = Self::default();
        let mut any = false;
        for (raw_key, value) in entries {
            let key = raw_key.trim().to_ascii_lowercase().replace('-', "_");
            let val = value.trim();
            if val.is_empty() {
                continue;
            }
            match key.as_str() {
                "primary" | "accent1" => {
                    if let Some(c) = css_color(val) {
                        spec.primary = Some(c);
                        any = true;
                    }
                }
                "secondary" | "accent2" => {
                    if let Some(c) = css_color(val) {
                        spec.secondary = Some(c);
                        any = true;
                    }
                }
                "accent" | "accent3" => {
                    if let Some(c) = css_color(val) {
                        spec.accent = Some(c);
                        any = true;
                    }
                }
                "background" | "background_color" | "bg" => {
                    if let Some(c) = css_color(val) {
                        spec.background = Some(c);
                        any = true;
                    }
                }
                "text" | "color" | "foreground" => {
                    if let Some(c) = css_color(val) {
                        spec.text = Some(c);
                        any = true;
                    }
                }
                "heading" | "heading_color" => {
                    if let Some(c) = css_color(val) {
                        spec.heading = Some(c);
                        any = true;
                    }
                }
                "muted" | "surface" | "card" | "bg2" => {
                    if let Some(c) = css_color(val) {
                        spec.muted = Some(c);
                        any = true;
                    }
                }
                "heading_font" | "major_font" => {
                    spec.heading_font = Some(val.to_string());
                    any = true;
                }
                "body_font" | "minor_font" | "font" => {
                    spec.body_font = Some(val.to_string());
                    any = true;
                }
                "font_px" | "font_size" => {
                    if let Ok(n) = val.trim_end_matches("px").trim().parse::<f64>()
                        && n.is_finite()
                    {
                        spec.font_px = Some(n.clamp(10.0, 96.0));
                        any = true;
                    }
                }
                "padding_px" | "padding" => {
                    if let Ok(n) = val.trim_end_matches("px").trim().parse::<f64>()
                        && n.is_finite()
                    {
                        spec.padding_px = Some(n.clamp(12.0, 200.0));
                        any = true;
                    }
                }
                "logo" => {
                    spec.logo = Some(val.to_string());
                    any = true;
                }
                _ => {}
            }
        }
        any.then_some(spec)
    }

    /// Resolve brand overrides from front matter (`brand: path.yaml` and/or nested `brand:` block).
    pub fn from_front_matter(front: &FrontMatter, base_dir: Option<&std::path::Path>) -> Option<Self> {
        let mut merged = Vec::new();
        if let Some(raw_path) = front.get("brand") {
            let path = parse::scalar(raw_path);
            if !path.is_empty()
                && let Some(file_entries) = parse::load_brand_file(&path, base_dir)
            {
                merged.extend(file_entries);
            }
        }
        merged.extend(front.brand_entries.iter().cloned());
        Self::from_entries(&merged)
    }

    /// Apply brand colour and sizing overrides onto `theme`.
    pub fn apply_to_theme(&self, theme: &mut Theme) {
        let set_slot = |colors: &mut [(String, Rgb)], slot: &str, rgb: Rgb| {
            if let Some((_, c)) = colors.iter_mut().find(|(s, _)| s == slot) {
                *c = rgb;
            }
        };
        if let Some(c) = self.primary {
            set_slot(&mut theme.colors, "accent1", c);
            set_slot(&mut theme.colors, "hlink", c);
        }
        if let Some(c) = self.secondary {
            set_slot(&mut theme.colors, "accent2", c);
            set_slot(&mut theme.colors, "folHlink", c);
        }
        if let Some(c) = self.accent {
            set_slot(&mut theme.colors, "accent3", c);
        }
        if let Some(c) = self.background {
            set_slot(&mut theme.colors, "lt1", c);
        }
        if let Some(c) = self.text {
            set_slot(&mut theme.colors, "dk1", c);
        }
        if let Some(c) = self.heading {
            set_slot(&mut theme.colors, "dk2", c);
        }
        if let Some(c) = self.muted {
            set_slot(&mut theme.colors, "lt2", c);
        }
        if let Some(px) = self.font_px {
            theme.font_px = px;
        }
        if let Some(px) = self.padding_px {
            theme.padding_px = px;
        }
    }

    /// Apply brand heading/body font overrides onto `presentation.theme_fonts`.
    pub fn apply_to_presentation(&self, presentation: &mut Presentation) {
        if self.heading_font.is_none() && self.body_font.is_none() {
            return;
        }
        let mut fonts = presentation.theme_fonts.clone().unwrap_or_else(|| ThemeFonts { major: FontSet::default(), minor: FontSet::default() });
        if let Some(h) = &self.heading_font {
            fonts.major.latin = Some(h.clone());
            fonts.major.east_asian = Some(h.clone());
        }
        if let Some(b) = &self.body_font {
            fonts.minor.latin = Some(b.clone());
            fonts.minor.east_asian = Some(b.clone());
        }
        presentation.theme_fonts = Some(fonts);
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
    /// Multi-column split (`_layout: columns` / `two-column` / `2col`).
    Columns,
    /// Side-by-side comparison cards (`_layout: comparison` / `compare`).
    Comparison,
    /// 2x2 (or 3x2) card grid (`_layout: grid` / `2x2`).
    Grid,
    /// KPI metric cards (`_layout: kpi` / `metrics`).
    Kpi,
    /// Horizontal step timeline (`_layout: timeline` / `steps`).
    Timeline,
    /// Two by two (`_layout: matrix`, and a SWOT found by its headings; #394).
    Matrix,
    /// Bands one under another, as wide as each other (`_layout: layers`; #394).
    Layers,
    /// Bands one under another, each narrower than the one above (`_layout: funnel`; #394).
    Funnel,
    /// The picture on the left half, the text on the right (`_layout: visual-left`; #394).
    VisualLeft,
    /// The picture above across the slide, the text under it (`_layout: visual-top`; #394).
    VisualTop,
    /// East Asian vertical writing: the title the rightmost column, the body to its left (`_layout: vertical`; #394).
    Vertical,
    /// Before and After side by side with an arrow between (found by the headings `Before` and `After`; #394).
    BeforeAfter,
}

impl Kind {
    /// Canonical layout name exposed by MCP / diagnostics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Section => "section",
            Self::TitleBody => "title-body",
            Self::Body => "body",
            Self::Columns => "columns",
            Self::Comparison => "comparison",
            Self::Grid => "grid",
            Self::Kpi => "kpi",
            Self::Timeline => "timeline",
            Self::Matrix => "matrix",
            Self::Layers => "layers",
            Self::Funnel => "funnel",
            Self::VisualLeft => "visual-left",
            Self::VisualTop => "visual-top",
            Self::Vertical => "vertical",
            Self::BeforeAfter => "before-after",
        }
    }
}

/// Whether a deck's slide is a cover, a section's title, a title and body, a body, or an explicit structured layout (#404 stage 2-A).
pub fn kind_of(index: usize, settings: &Settings, blocks: &[Block]) -> Kind {
    let title = matches!(blocks.iter().find(|b| !matches!(b, Block::Images(i) if i.iter().all(|i| i.background))), Some(Block::Heading { .. }));
    let rest: Vec<&Block> = blocks.iter().filter(|b| !matches!(b, Block::Images(i) if i.iter().all(|i| i.background))).skip(usize::from(title)).collect();
    if let Some(explicit) = settings.layout.as_deref() {
        match explicit.trim().to_ascii_lowercase().as_str() {
            "cover" => return Kind::Cover,
            "section" if title => return Kind::Section,
            "title-body" => return if title { Kind::TitleBody } else { Kind::Body },
            "body" => return Kind::Body,
            "columns" | "two-column" | "two-columns" | "2col" | "multi-column" => return Kind::Columns,
            "comparison" | "compare" => return Kind::Comparison,
            "grid" | "2x2" | "cards" => return Kind::Grid,
            "kpi" | "metrics" => return Kind::Kpi,
            "timeline" | "steps" | "process" => return Kind::Timeline,
            "matrix" | "swot" => return Kind::Matrix,
            "layers" | "stack" => return Kind::Layers,
            "funnel" => return Kind::Funnel,
            "visual-left" => return Kind::VisualLeft,
            "visual-top" => return Kind::VisualTop,
            "vertical" => return Kind::Vertical,
            "center" => return Kind::Cover,
            _ => {}
        }
    }
    if settings.class.iter().any(|c| c == "lead") {
        return Kind::Cover;
    }
    if let Some(found) = kind_by_structure(&rest) {
        return found;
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

/// The layout the headings under the title say, with no `_layout` (#394): `Before` and `After` (an arrow between), `Step 1` … `Step N`
/// in order (a timeline), and the four of a SWOT (two by two). `None` for any other slide, which is laid out as before.
fn kind_by_structure(rest: &[&Block]) -> Option<Kind> {
    if !matches!(rest.first(), Some(Block::Heading { .. })) {
        return None;
    }
    let heads: Vec<String> = rest
        .iter()
        .filter_map(|b| if let Block::Heading { inlines, .. } = b { Some(inlines.iter().map(|i| i.text.as_str()).collect::<String>().trim().to_lowercase()) } else { None })
        .collect();
    let is = |text: &str, names: &[&str]| names.iter().any(|n| text == *n);
    if heads.len() == 2 && is(&heads[0], &["before", "as-is", "現状", "変更前"]) && is(&heads[1], &["after", "to-be", "理想", "変更後"]) {
        return Some(Kind::BeforeAfter);
    }
    let step_number = |text: &str| -> Option<u32> {
        let rest = text.strip_prefix("step").or_else(|| text.strip_prefix("ステップ"))?;
        rest.trim().trim_end_matches([':', '：', '.']).trim().parse().ok()
    };
    if heads.len() >= 2 && heads.iter().enumerate().all(|(i, h)| step_number(h) == Some(i as u32 + 1)) {
        return Some(Kind::Timeline);
    }
    let swot: [&[&str]; 4] = [&["strengths", "strength", "強み"], &["weaknesses", "weakness", "弱み"], &["opportunities", "opportunity", "機会"], &["threats", "threat", "脅威"]];
    if heads.len() == 4 && heads.iter().zip(swot).all(|(h, names)| is(h, names)) {
        return Some(Kind::Matrix);
    }
    None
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
    fn diagram_theme(&self) -> crate::mermaid::DiagramTheme {
        let hex = |c: Color| format!("#{:06x}", c.rgb.0);
        let slots = [
            ThemeSlot::Accent1,
            ThemeSlot::Accent2,
            ThemeSlot::Accent3,
            ThemeSlot::Accent4,
            ThemeSlot::Accent5,
            ThemeSlot::Accent6,
        ];
        crate::mermaid::DiagramTheme {
            background: hex(self.background()),
            surface: hex(self.themed(ThemeSlot::Bg2)),
            primary: hex(self.themed(ThemeSlot::Accent1)),
            text: hex(self.text()),
            group_bg: hex(self.themed(ThemeSlot::Bg2)),
            group_border: hex(self.themed(ThemeSlot::Accent2)),
            palette: slots.into_iter().map(|s| hex(self.themed(s))).collect(),
        }
    }
}

/// The face of an equation's runs, as PowerPoint's equation editor sets it.
const MATH_FONT: &str = "Cambria Math";

/// The colours of the lines a ```` ```diff ```` adds and takes away (#394): a dark green and a dark red, whatever the deck's theme (they
/// say added and removed, not the theme's accents), each above WCAG's 4.5:1 on white (7.4:1 and 7.9:1).
const DIFF_ADDED: Rgb = Rgb(0x116329);
const DIFF_REMOVED: Rgb = Rgb(0xA40E26);

/// The marks a list item starts with to be a box of a checklist (GFM's task list items): ticked or not.
fn checkbox_of(inlines: &[Inline]) -> Option<(bool, Vec<Inline>)> {
    let first = inlines.first()?;
    if first.code || first.math {
        return None;
    }
    let (ticked, rest) = if let Some(rest) = first.text.strip_prefix("[x]").or_else(|| first.text.strip_prefix("[X]")) {
        (true, rest)
    } else {
        (false, first.text.strip_prefix("[ ]")?)
    };
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let mut out = inlines.to_vec();
    out[0].text = format!("{} {}", if ticked { '☑' } else { '☐' }, rest.trim_start());
    Some((ticked, out))
}

/// Whether a quote's line names where it is from (`— 出典`, `-- source`): such a line is put at the right, as a pull quote's source.
fn is_attribution(inlines: &[Inline]) -> bool {
    let text: String = inlines.iter().map(|i| i.text.as_str()).collect();
    let t = text.trim_start();
    t.starts_with(['—', '―', '–']) || t.starts_with("-- ")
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
            if inline.math {
                // `$…$` (#394): a formula in the line, kept as the equation PowerPoint edits (`a14:m`), its text the formula in one line.
                let math = ibis_doc_model::latex::parse_latex(&inline.text);
                style.font = Some(MATH_FONT.to_string());
                style.math_inline = true;
                let text = math.linear();
                style.math = Some(Box::new(math));
                return Run { text, style };
            }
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
                    // `- [x]` / `- [ ]` (#394): a box, ticked or not, in place of the bullet.
                    let checkbox = checkbox_of(inlines);
                    let shown = checkbox.as_ref().map_or(inlines.as_slice(), |(_, i)| i.as_slice());
                    let mut paragraph = Paragraph { runs: runs(shown, &base, palette), end_style: base.clone(), level: *depth, ..Default::default() };
                    // Each depth one em further in, the bullet hanging an em to the left of the text.
                    paragraph.margin_left = em * (i64::from(*depth) + 1);
                    if checkbox.is_some() {
                        paragraph.bullet = None;
                    } else {
                        paragraph.indent = -em;
                        paragraph.bullet = Some(bullet);
                    }
                    for run in &mut paragraph.runs {
                        run.text = run.text.replace('\n', " ");
                    }
                    out.push(paragraph);
                }
            }
            Block::Code { language, text } => {
                let mut style = base.clone();
                style.font = Some(crate::markdown::CODE_FONT.to_string());
                let diff = language.eq_ignore_ascii_case("diff");
                for line in text.split('\n') {
                    let mut line_style = style.clone();
                    // ```` ```diff ```` (#394): the lines it adds green, those it takes away red (not the `+++`/`---` of the files' names).
                    if diff && !line.starts_with("+++") && !line.starts_with("---") {
                        let colour = if line.starts_with('+') {
                            Some(DIFF_ADDED)
                        } else if line.starts_with('-') {
                            Some(DIFF_REMOVED)
                        } else {
                            None
                        };
                        if let Some(colour) = colour {
                            line_style.color = Some(colour);
                            line_style.color_theme = None;
                        }
                    }
                    out.push(Paragraph { runs: vec![Run { text: line.to_string(), style: line_style.clone() }], end_style: line_style, ..Default::default() });
                }
            }
            Block::Quote(lines) => {
                let mut style = base.clone();
                style.italic = Some(true);
                for inlines in lines {
                    let mut paragraph = Paragraph { runs: runs(inlines, &style, palette), end_style: style.clone(), ..Default::default() };
                    paragraph.margin_left = em;
                    // A pull quote's `— 出典` (#394) at the right.
                    if is_attribution(inlines) {
                        paragraph.align = Some(TextAlign::Right);
                    }
                    out.push(paragraph);
                }
            }
            Block::Math(tex) => {
                // `$$ … $$` (#394): a display equation (`a14:m` holding `m:oMathPara`), a paragraph of its own, in the middle.
                let math = ibis_doc_model::latex::parse_latex(tex);
                let mut style = base.clone();
                style.font = Some(MATH_FONT.to_string());
                let text = math.linear();
                style.math = Some(Box::new(math));
                let end_style = base.clone();
                out.push(Paragraph { runs: vec![Run { text, style }], end_style, align: Some(TextAlign::Center), ..Default::default() });
            }
            Block::Table { .. } | Block::Images(_) | Block::ColumnBreak => {}
        }
    }
    out
}

/// What a slide's body holds besides its text: tables, pictures, and technical diagrams/charts (#404 stage 3a).
enum Item<'a> {
    Text(Vec<&'a Block>),
    Table(&'a Block),
    Images(&'a [Image]),
    Diagram {
        language: String,
        text: String,
        output: crate::mermaid::MermaidOutput,
    },
}

/// Deferred native Office chart created once its slide is inserted into `presentation.slides`.
struct PendingChart {
    slide_index: usize,
    shape_id: ShapeId,
    frame: EmuRect,
    language: String,
    source_text: String,
    spec: crate::mermaid::MermaidChartSpec,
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

/// How dark the veil over a light background picture is (#394): black at 0.55 turns even a white picture into sRGB 115 (relative luminance
/// 0.17), on which white text has WCAG's contrast of 4.5:1 for body text ((1.05) / (0.17 + 0.05) = 4.7); at 0.5 it would be 4.0.
const BACKGROUND_VEIL: f64 = 0.55;

/// Whether a picture is dark: the mean relative luminance (sRGB weights of ITU-R BT.709) of its pixels under a half. A picture that cannot
/// be decoded (SVG), or one refused by the app's one gate (`image_limit::readable_size`), is taken as light. It is read at 32 x 32 at most, shrunk while it is read (K0298: one over the
/// limit too, `ibis_pixels::read_at`).
fn is_dark_picture(data: &[u8]) -> bool {
    // K0298: the one gate (`bytes_readable`), then the one reader, shrunk to the thumbnail.
    let target = crate::image_limit::readable_size(data).map(|(w, h)| {
        let scale = (32.0 / f64::from(w.max(h))).min(1.0);
        (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1))
    });
    if !crate::image_limit::bytes_readable(data) {
        return false;
    }
    let Ok(small) = ibis_pixels::read_at(data, target) else { return false };
    let small = image::DynamicImage::ImageRgba8(small).thumbnail(32, 32).to_rgb8();
    let count = small.pixels().len().max(1) as f64;
    let sum: f64 = small.pixels().map(|p| (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])) / 255.0).sum();
    sum / count < 0.5
}

/// The slides made of a deck: the presentation `presentation` (an empty one, its theme and layouts) gets them.
pub struct Deck {
    pub theme: Theme,
    pub size_px: (f64, f64),
}

/// Result of building a single Marp slide (used by single-slide MCP replacement #404 stage 2-B).
pub struct BuiltSlide {
    pub slide: Slide,
    pub roles: Vec<(ShapeId, MarpRole)>,
    pub handouts: Vec<MarpHandoutBlock>,
    pub diagrams: Vec<(ShapeId, String, String)>,
    pub layout: &'static str,
}

/// Build a single slide from a Marp Markdown fragment using `presentation`'s current canvas, theme colours, and layouts.
pub fn build_single_slide(
    presentation: &mut Presentation,
    slide_id: SlideId,
    index: usize,
    markdown: &str,
    layout_override: Option<&str>,
    base_dir: Option<&std::path::Path>,
) -> BuiltSlide {
    let named_theme = presentation.marp.as_deref().map(|o| o.theme.as_str());
    let mut theme = named_theme.and_then(themes::theme).unwrap_or_else(themes::default_theme);
    if !presentation.theme_colors.is_empty() {
        theme.colors = presentation.theme_colors.clone();
    }
    let w_px = (presentation.slide_size.width as f64 / EMU_PER_PX as f64).max(320.0);
    let h_px = (presentation.slide_size.height as f64 / EMU_PER_PX as f64).max(240.0);
    let blank_layout = presentation.layouts.iter().find(|l| l.placeholders.is_empty()).or_else(|| presentation.layouts.last()).cloned();
    let content = parse::read_slide(markdown);
    let mut settings = Settings::default();
    // Inherit deck-level front matter directives and brand overrides once when replacing inside an existing Marp deck.
    let mut brand_logo: Option<String> = None;
    if let Some(origin) = presentation.marp.as_deref() {
        let front = parse::front_matter(&origin.text);
        if let Some(brand) = BrandSpec::from_front_matter(&front, base_dir) {
            brand.apply_to_theme(&mut theme);
            brand_logo = brand.logo;
        }
        for (key, value) in &front.entries {
            if !key.starts_with('_') {
                settings.set(key, value);
            }
        }
    }
    for (key, value) in &content.directives {
        settings.set(key.trim_start_matches('_'), value);
    }
    if let Some(layout) = layout_override.filter(|s| !s.trim().is_empty()) {
        settings.layout = Some(layout.trim().to_string());
    }
    let mut slide = match &blank_layout {
        Some(layout) => Slide::from_layout(slide_id, layout),
        None => Slide::new(slide_id),
    };
    let kind = kind_of(index, &settings, &content.blocks);
    let mut pending_charts = Vec::new();
    let (roles, diagrams) = lay_out(presentation, &mut slide, index, &settings, &content.blocks, &theme, (w_px, h_px), base_dir, brand_logo.as_deref(), &mut pending_charts);
    // Without a `Source` for native chart creation, convert any pending chart specs to self-contained SVG.
    for pending in pending_charts {
        replace_pending_chart_with_svg(presentation, &mut slide, pending.shape_id, pending.frame, &pending.spec, &pending.language, &pending.source_text);
    }
    slide.notes = content.notes.join("\n");
    BuiltSlide { slide, roles, handouts: content.handouts, diagrams, layout: kind.as_str() }
}

/// Make `text`'s slides into `presentation` (whose slides are replaced) and return where they came from.
pub fn build(text: &str, base_dir: Option<&std::path::Path>, presentation: &mut Presentation) -> MarpOrigin {
    build_with_source(text, base_dir, presentation, None)
}

/// Like [`build`], additionally materializing native Office charts (`bench`, Mermaid `pie`/`xychart`)
/// through `source` so exported `.pptx` files hold PowerPoint-editable `ppt/charts/chartN.xml` parts (#404 stage 3a).
pub fn build_with_source(
    text: &str,
    base_dir: Option<&std::path::Path>,
    presentation: &mut Presentation,
    source: Option<&crate::Source>,
) -> MarpOrigin {
    let front = parse::front_matter(text);
    let named_theme = front.get("theme").map(parse::scalar);
    let mut theme = named_theme.as_deref().and_then(themes::theme).unwrap_or_else(themes::default_theme);
    let brand = BrandSpec::from_front_matter(&front, base_dir);
    if let Some(brand) = &brand {
        brand.apply_to_theme(&mut theme);
        brand.apply_to_presentation(presentation);
    }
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
    let brand_logo = brand.as_ref().and_then(|b| b.logo.as_deref());
    let mut slides = Vec::new();
    let mut origins = Vec::new();
    let mut pending_charts = Vec::new();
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
        let (roles, diagrams) = lay_out(presentation, &mut slide, index, &settings, &content.blocks, &theme, (width_px, height_px), base_dir, brand_logo, &mut pending_charts);
        slide.notes = content.notes.join("\n");
        origins.push(MarpSlideOrigin { id, range: piece.range.clone(), separator: piece.separator.clone(), built: Slide::new(id), roles, handouts: content.handouts, diagrams });
        slides.push(slide);
    }
    name_morph_pairs(&mut slides);
    presentation.slides = slides;
    // Materialize native Office charts now that all slides exist in `presentation.slides`.
    for pending in pending_charts {
        let Some(slide_id) = presentation.slides.get(pending.slide_index).map(|s| s.id) else {
            continue;
        };
        let native = source.and_then(|src| {
            materialize_native_chart(src, presentation, slide_id, pending.shape_id, pending.frame, &pending.spec)
        });
        if let Some(chart_shape) = native {
            if let Some(slide) = presentation.slides.get_mut(pending.slide_index)
                && let Some(slot) = slide.shapes.iter_mut().find(|s| s.id == pending.shape_id)
            {
                *slot = chart_shape;
            }
        } else if let Some(mut slide) = presentation.slides.get_mut(pending.slide_index).cloned() {
            replace_pending_chart_with_svg(presentation, &mut slide, pending.shape_id, pending.frame, &pending.spec, &pending.language, &pending.source_text);
            if let Some(dst) = presentation.slides.get_mut(pending.slide_index) {
                *dst = slide;
            }
        }
    }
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

fn materialize_native_chart(
    source: &crate::Source,
    presentation: &Presentation,
    slide_id: SlideId,
    shape_id: ShapeId,
    frame: EmuRect,
    spec: &crate::mermaid::MermaidChartSpec,
) -> Option<Shape> {
    use ibis_doc_model::{Chart, ChartGroup, ChartText, ChartTitle, ChartType, Grouping, Series};
    let mut shape = source.new_chart_kind(presentation, slide_id, shape_id, frame, spec.kind).ok()?;
    if let ShapeKind::Chart(chart_box) = &mut shape.kind {
        let mut chart = (**chart_box).clone();
        if !spec.series.is_empty() {
            let temp_series: Vec<Series> = spec
                .series
                .iter()
                .enumerate()
                .map(|(idx, (name, values))| {
                    let fill = spec
                        .style
                        .palette
                        .get(idx % spec.style.palette.len().max(1))
                        .and_then(|hex| css_color(hex))
                        .map(|rgb| Fill::Solid(Color::opaque(rgb)))
                        .unwrap_or(Fill::None);
                    Series {
                        name: name.clone(),
                        categories: spec.categories.clone(),
                        values: values.clone(),
                        x_values: Vec::new(),
                        bubble_sizes: Vec::new(),
                        format: "General".to_string(),
                        fill,
                        stroke: None,
                        marker: None,
                        explosion: 0,
                        inner_shadow: None,
                        point_fills: Vec::new(),
                        point_strokes: Vec::new(),
                        point_explosions: Vec::new(),
                        labels: None,
                        trendline: None,
                        error_bars: None,
                        bubble_3d: false,
                        has_format: false,
                        has_outline: false,
                    }
                })
                .collect();
            let temp_chart = Chart {
                groups: vec![ChartGroup {
                    kind: ChartType::Bar {
                        horizontal: spec.horizontal,
                        gap_width: 150,
                        overlap: 0,
                    },
                    of_pie: None,
                    grouping: Grouping::Standard,
                    series: temp_series,
                    axes: Vec::new(),
                    three_d: None,
                }],
                ..Chart::empty()
            };
            let chart_data = crate::save::pptx_chart_data::workbook_from_chart(&temp_chart).ok()?;
            let wb_pres = crate::read(&chart_data.workbook).ok()?;
            chart = crate::save::pptx_chart_data::chart_from_data(&chart, &wb_pres, &chart_data.series);
            // Apply theme/brand palette colours onto the built series fills.
            if let Some(group) = chart.groups.first_mut() {
                for (idx, s) in group.series.iter_mut().enumerate() {
                    if let Some(hex) = spec.style.palette.get(idx % spec.style.palette.len().max(1))
                        && let Some(rgb) = css_color(hex)
                    {
                        s.fill = Fill::Solid(Color::opaque(rgb));
                    }
                }
            }
            if let Some(t) = &spec.title {
                let style = chart.default_text_style(ChartText::default().size, None);
                chart.title = Some(ChartTitle {
                    text: t.clone(),
                    style,
                    at: None,
                });
            }
            source.set_chart_data(shape_id, chart.clone(), chart_data);
        } else if let Some(t) = &spec.title {
            let style = chart.default_text_style(ChartText::default().size, None);
            chart.title = Some(ChartTitle {
                text: t.clone(),
                style,
                at: None,
            });
        }
        *chart_box = Box::new(chart);
    }
    Some(shape)
}

fn replace_pending_chart_with_svg(
    presentation: &mut Presentation,
    slide: &mut Slide,
    shape_id: ShapeId,
    room: EmuRect,
    spec: &crate::mermaid::MermaidChartSpec,
    language: &str,
    source_text: &str,
) {
    let Some((bytes, w_px, h_px)) = crate::mermaid::render_chart_spec_svg(spec) else {
        return;
    };
    let media = presentation.add_media(ibis_doc_model::MediaFormat::Svg, bytes);
    let frame = contain(room, f64::from(w_px), f64::from(h_px));
    let mut picture = ibis_doc_model::Picture::new(media);
    picture.name = format!("Chart ({language})");
    picture.alt_text = ibis_doc_model::AltText {
        title: format!("__diagram__:{language}"),
        description: source_text.to_string(),
    };
    if let Some(slot) = slide.shapes.iter_mut().find(|s| s.id == shape_id) {
        slot.frame = frame;
        slot.kind = ShapeKind::Picture(picture);
        slide.aspect_locked.insert(shape_id);
    }
}

/// Split body blocks into structured groups for `columns`, `comparison`, `grid`, `kpi`, and `timeline` layouts.
fn split_groups(rest: &[&Block], prefer_two: bool) -> Vec<Vec<Block>> {
    // 1. Explicit `<!-- split -->` / `<!-- column -->` markers.
    if rest.iter().any(|b| matches!(b, Block::ColumnBreak)) {
        let mut groups: Vec<Vec<Block>> = Vec::new();
        let mut cur: Vec<Block> = Vec::new();
        for b in rest {
            if matches!(b, Block::ColumnBreak) {
                if !cur.is_empty() {
                    groups.push(std::mem::take(&mut cur));
                }
            } else {
                cur.push((*b).clone());
            }
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
        return groups;
    }
    // 2. Sub-headings start a new group.
    if rest.iter().any(|b| matches!(b, Block::Heading { .. })) {
        let mut groups: Vec<Vec<Block>> = Vec::new();
        let mut cur: Vec<Block> = Vec::new();
        for b in rest {
            if matches!(b, Block::Heading { .. }) && !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
            }
            cur.push((*b).clone());
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
        return groups;
    }
    // 3. A single list of 2+ top-level items expands each top-level item (+ nested children) into one group.
    if rest.len() == 1
        && let Block::List(items) = rest[0]
        && items.len() >= 2
    {
        let min_depth = items.iter().map(|(d, _, _)| *d).min().unwrap_or(0);
        let top_count = items.iter().filter(|(d, _, _)| *d == min_depth).count();
        if top_count >= 2 {
            let mut groups: Vec<Vec<Block>> = Vec::new();
            let mut cur_head: Option<Vec<Inline>> = None;
            let mut cur_sub: Vec<(u8, Option<u32>, Vec<Inline>)> = Vec::new();
            let flush = |groups: &mut Vec<Vec<Block>>, head: &mut Option<Vec<Inline>>, sub: &mut Vec<(u8, Option<u32>, Vec<Inline>)>| {
                if let Some(h) = head.take() {
                    let mut g = vec![Block::Paragraph(h)];
                    if !sub.is_empty() {
                        g.push(Block::List(std::mem::take(sub)));
                    }
                    groups.push(g);
                }
            };
            for (d, num, inlines) in items {
                if *d == min_depth {
                    flush(&mut groups, &mut cur_head, &mut cur_sub);
                    cur_head = Some(inlines.clone());
                } else {
                    cur_sub.push((d.saturating_sub(min_depth + 1), *num, inlines.clone()));
                }
            }
            flush(&mut groups, &mut cur_head, &mut cur_sub);
            return groups;
        }
    }
    // 4. Fallback: split evenly into 2 columns or 1 block per card.
    if prefer_two && rest.len() >= 2 {
        let mid = rest.len().div_ceil(2);
        return vec![rest[..mid].iter().map(|b| (*b).clone()).collect(), rest[mid..].iter().map(|b| (*b).clone()).collect()];
    }
    rest.iter().map(|b| vec![(*b).clone()]).collect()
}

/// Extract `(headline, detail_blocks)` for KPI / Timeline cards from a group of blocks.
fn extract_card_metric(group: &[Block]) -> (Vec<Inline>, Vec<Block>) {
    match group.first() {
        Some(Block::Heading { inlines, .. }) => (inlines.clone(), group[1..].to_vec()),
        Some(Block::Paragraph(inlines)) => {
            if let Some(first_bold) = inlines.first().filter(|i| i.bold) {
                let mut rest_inlines: Vec<Inline> = inlines[1..].to_vec();
                if let Some(first) = rest_inlines.first_mut() {
                    first.text = first.text.trim_start_matches([' ', '\t', ':', '：', '-', '–', '—']).to_string();
                }
                rest_inlines.retain(|i| !i.text.is_empty());
                let mut detail = Vec::new();
                if !rest_inlines.is_empty() {
                    detail.push(Block::Paragraph(rest_inlines));
                }
                detail.extend(group[1..].iter().cloned());
                (vec![first_bold.clone()], detail)
            } else {
                (inlines.clone(), group[1..].to_vec())
            }
        }
        _ => (Vec::new(), group.to_vec()),
    }
}

/// The chart `_chart:` (#394) asks of `block`: its kind (`column`, `bar`, `line`, `pie`, `area`, `doughnut`) and title (`column "売上"`)
/// from `directive`, its data from a ```` ```csv ````, a ```` ```tsv ```` or a table: the first row the series' names, the first column the
/// categories, each other column of numbers a series. With the language the source is written back as (`table`: the table's lines) and
/// that source. `None` when the block is no data or holds no number.
fn chart_of(directive: &str, block: &Block, palette: &Palette) -> Option<(String, String, crate::mermaid::MermaidChartSpec)> {
    use crate::save::pptx_new_chart::NewChartKind;
    let directive = directive.trim();
    let (word, rest) = directive.split_once(char::is_whitespace).unwrap_or((directive, ""));
    let (kind, horizontal) = match word.to_ascii_lowercase().as_str() {
        "column" | "col" | "columns" => (NewChartKind::ClusteredColumn, false),
        "bar" | "bars" => (NewChartKind::ClusteredBar, true),
        "line" => (NewChartKind::Line, false),
        "pie" => (NewChartKind::Pie, false),
        "doughnut" | "donut" => (NewChartKind::Doughnut, false),
        "area" => (NewChartKind::Area, false),
        _ => return None,
    };
    let title = Some(parse::scalar(rest)).filter(|t| !t.is_empty());
    let (language, text, rows): (&str, String, Vec<Vec<String>>) = match block {
        Block::Code { language, text } if is_csv(language) => ("csv", text.clone(), text.lines().filter(|l| !l.trim().is_empty()).map(csv_cells).collect()),
        Block::Code { language, text } if is_tsv(language) => {
            ("tsv", text.clone(), text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').map(|c| c.trim().to_string()).collect()).collect())
        }
        Block::Table { rows, .. } => {
            let cells: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| c.iter().map(|i| i.text.as_str()).collect::<String>().trim().to_string()).collect()).collect();
            let mut source = String::new();
            for (n, row) in cells.iter().enumerate() {
                source.push_str(&format!("| {} |\n", row.iter().map(|c| c.replace('|', "\\|")).collect::<Vec<_>>().join(" | ")));
                if n == 0 {
                    source.push_str(&format!("|{}\n", " --- |".repeat(row.len().max(1))));
                }
            }
            ("table", source.trim_end().to_string(), cells)
        }
        _ => return None,
    };
    let (header, data) = rows.split_first()?;
    // Data past a chart one can read (and the workbook behind it) stays a table or code, as it is written.
    if data.is_empty() || header.len() < 2 || data.len() > MAX_CHART_POINTS || header.len() > MAX_CHART_SERIES + 1 {
        return None;
    }
    let categories: Vec<String> = data.iter().map(|r| r.first().cloned().unwrap_or_default()).collect();
    let mut series = Vec::new();
    for (c, name) in header.iter().enumerate().skip(1) {
        let values: Vec<Option<ibis_doc_model::Number>> = data.iter().map(|r| r.get(c).and_then(|v| number_of(v)).map(ibis_doc_model::Number)).collect();
        if values.iter().any(Option::is_some) {
            series.push((name.clone(), values));
        }
    }
    if series.is_empty() {
        return None;
    }
    let style = crate::mermaid::MermaidChartStyle { palette: palette.diagram_theme().palette, ..Default::default() };
    let spec = crate::mermaid::MermaidChartSpec {
        kind,
        horizontal,
        title,
        categories,
        series,
        series_kinds: Vec::new(),
        show_data: false,
        x_axis_title: None,
        x_range: None,
        y_axis_title: None,
        y_range: None,
        point_labels: Vec::new(),
        style,
    };
    Some((language.to_string(), text, spec))
}

/// The most categories (rows of data) and series (columns of numbers) a `_chart:` makes a chart of (#394). Bounds, not measures: a slide
/// cannot show a thousand categories, and they keep a pasted export from making a chart and its workbook of every row.
const MAX_CHART_POINTS: usize = 1000;
const MAX_CHART_SERIES: usize = 64;

/// The cells of a CSV line (RFC 4180: a cell in double quotes may hold commas, `""` a quote).
fn csv_cells(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            (',', false) => out.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(c),
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// The number a cell of data says: digits with a sign, a decimal point, thousands' commas, a currency mark or a percent sign round them.
fn number_of(text: &str) -> Option<f64> {
    let t: String = text.trim().chars().filter(|c| !matches!(c, ',' | ' ' | '%' | '¥' | '￥' | '$' | '€' | '£')).collect();
    if t.is_empty() || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A box from its edges (px). A pixel is 9 525 EMU, so an edge at half a pixel (the default theme's margins are 78.5 px) is at half an EMU: the left and
/// the top edge are rounded up there and the right and the bottom one down, so that the box is not past the margin on either side (rounded alike, the
/// right margin was 1 EMU less than the left one, #404 C8).
fn edges_emu(x0: f64, y0: f64, x1: f64, y1: f64) -> EmuRect {
    let first = |v: f64| (v * EMU_PER_PX as f64).round() as i64;
    let last = |v: f64| (v * EMU_PER_PX as f64 - 0.5).ceil() as i64;
    EmuRect::new(first(x0), first(y0), (last(x1) - first(x0)).max(1), (last(y1) - first(y0)).max(1))
}

/// Place a sequence of body blocks (text, tables, pictures, diagrams/charts) inside `(x0, y0, x1, y1)` px without overlap.
#[allow(clippy::too_many_arguments)]
fn place_items_in_rect(
    presentation: &mut Presentation,
    slide: &mut Slide,
    slide_index: usize,
    roles: &mut Vec<(ShapeId, MarpRole)>,
    diagrams: &mut Vec<(ShapeId, String, String)>,
    pending_charts: &mut Vec<PendingChart>,
    blocks: &[&Block],
    (x0, y0, x1, y1): (f64, f64, f64, f64),
    theme: &Theme,
    palette: &Palette,
    size: f64,
    base_dir: Option<&std::path::Path>,
) {
    // `_chart:` (#394): the first block of data is the chart's.
    let mut chart_left = palette.settings.chart.as_deref();
    let edges = |ax0: f64, ay0: f64, ax1: f64, ay1: f64| edges_emu(ax0, ay0, ax1, ay1);
    let diagram_theme = palette.diagram_theme();
    let mut items: Vec<Item> = Vec::new();
    for block in blocks {
        if let Some(directive) = chart_left
            && let Some((language, text, spec)) = chart_of(directive, block, palette)
        {
            chart_left = None;
            items.push(Item::Diagram { language, text, output: crate::mermaid::MermaidOutput::Chart(spec) });
            continue;
        }
        match block {
            Block::ColumnBreak => {}
            Block::Table { .. } => items.push(Item::Table(block)),
            Block::Images(images) => {
                if images.iter().any(|i| !i.background) {
                    items.push(Item::Images(images));
                }
            }
            Block::Code { language, text } if crate::mermaid::is_diagram_language(language) => {
                if let Some(output) = crate::mermaid::render_diagram(language, text, Some(&diagram_theme)) {
                    items.push(Item::Diagram { language: language.clone(), text: text.clone(), output });
                } else {
                    // Syntax error or limit exceeded -> safe fallback to regular monospace code block (E5 / E6).
                    match items.last_mut() {
                        Some(Item::Text(list)) => list.push(block),
                        _ => items.push(Item::Text(vec![block])),
                    }
                }
            }
            _ => match items.last_mut() {
                Some(Item::Text(list)) => list.push(block),
                _ => items.push(Item::Text(vec![block])),
            },
        }
    }
    if items.is_empty() {
        return;
    }
    let share = (y1 - y0).max(1.0) / items.len() as f64;
    for (n, item) in items.iter().enumerate() {
        let room = edges(x0, y0 + share * n as f64, x1, y0 + share * (n + 1) as f64);
        match item {
            Item::Text(list) => {
                let id = presentation.new_shape_id();
                let body = body_of(body_paragraphs(list, theme, palette), size, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                roles.push((id, MarpRole::Body));
                slide.shape_names.insert(id, "Body".to_string());
                slide.shapes.push(text_shape(id, room, body));
            }
            Item::Table(Block::Table { align, rows }) => {
                let id = presentation.new_shape_id();
                let table = table_of(align, rows, room, size, palette);
                roles.push((id, MarpRole::Table));
                slide.shape_names.insert(id, "Table".to_string());
                slide.shapes.push(Shape::new(id, room, ShapeKind::Table(Box::new(table))));
            }
            Item::Diagram { language, text, output } => match output {
                crate::mermaid::MermaidOutput::Svg { bytes, width_px, height_px } => {
                    let frame = contain(room, f64::from(*width_px), f64::from(*height_px));
                    let media = presentation.add_media(ibis_doc_model::MediaFormat::Svg, bytes.clone());
                    let mut picture = ibis_doc_model::Picture::new(media);
                    picture.name = format!("Diagram ({language})");
                    picture.alt_text = ibis_doc_model::AltText {
                        title: format!("__diagram__:{language}"),
                        description: text.clone(),
                    };
                    let id = presentation.new_shape_id();
                    roles.push((id, MarpRole::Diagram));
                    diagrams.push((id, language.clone(), text.clone()));
                    slide.shape_names.insert(id, picture.name.clone());
                    slide.shapes.push(Shape::new(id, frame, ShapeKind::Picture(picture)));
                    slide.aspect_locked.insert(id);
                }
                crate::mermaid::MermaidOutput::Chart(spec) => {
                    let id = presentation.new_shape_id();
                    roles.push((id, MarpRole::Diagram));
                    diagrams.push((id, language.clone(), text.clone()));
                    slide.shape_names.insert(id, format!("Chart ({language})"));
                    // Placeholder shape replaced by native `ShapeKind::Chart` once `presentation.slides` is populated.
                    let placeholder = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::None, None);
                    slide.shapes.push(Shape::new(id, room, ShapeKind::Auto(placeholder)));
                    pending_charts.push(PendingChart {
                        slide_index,
                        shape_id: id,
                        frame: room,
                        language: language.clone(),
                        source_text: text.clone(),
                        spec: spec.clone(),
                    });
                }
            },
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
                                    let fit = contain(cell, fw * EMU_PER_PX as f64, fh * EMU_PER_PX as f64);
                                    let (gw, gh) = ((fw * EMU_PER_PX as f64) as i64, (fh * EMU_PER_PX as f64) as i64);
                                    if gw <= cell.width && gh <= cell.height { EmuRect::new(cell.x, cell.y, gw, gh) } else { fit }
                                }
                            };
                            let media = presentation.add_media(format, data);
                            let mut picture = ibis_doc_model::Picture::new(media);
                            picture.name = image.alt.clone();
                            let id = presentation.new_shape_id();
                            roles.push((id, MarpRole::Picture));
                            slide.shape_names.insert(id, "Picture".to_string());
                            slide.shapes.push(Shape::new(id, frame, ShapeKind::Picture(picture)));
                            slide.aspect_locked.insert(id);
                        }
                        None => {
                            let label = if image.alt.is_empty() { image.src.clone() } else { format!("{} ({})", image.alt, image.src) };
                            let mut auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::None, Some(ibis_doc_model::Stroke::solid(palette.text(), 12_700)));
                            auto.text = Some(body_of(vec![Paragraph { runs: vec![Run { text: label, style: run_style(palette.text(), size) }], ..Default::default() }], size, palette.text(), TextAlign::Center, VerticalAnchor::Middle, TextAutofit::Shrink));
                            let id = presentation.new_shape_id();
                            roles.push((id, MarpRole::Missing));
                            slide.shape_names.insert(id, "Missing Picture".to_string());
                            slide.shapes.push(Shape::new(id, cell, ShapeKind::Auto(auto)));
                        }
                    }
                }
            }
            Item::Table(_) => {}
        }
    }
}

/// Put the slide's blocks in boxes; the shapes' roles and diagram sources.
#[allow(clippy::too_many_arguments)]
fn lay_out(presentation: &mut Presentation, slide: &mut Slide, index: usize, settings: &Settings, blocks: &[Block], theme: &Theme, (w_px, h_px): (f64, f64), base_dir: Option<&std::path::Path>, brand_logo: Option<&str>, pending_charts: &mut Vec<PendingChart>) -> (Vec<(ShapeId, MarpRole)>, Vec<(ShapeId, String, String)>) {
    // A picture behind the whole slide (`![bg](…)`, #394): the text over it white, unless the deck chose its colour; over a light picture
    // a dark veil between them (`light_background`), so that the white reads.
    let full_background = blocks
        .iter()
        .filter_map(|b| if let Block::Images(i) = b { Some(i) } else { None })
        .flatten()
        .filter(|i| i.background && i.split.is_none())
        .find_map(|i| load_image(&i.src, base_dir));
    let light_background = full_background.as_ref().is_some_and(|(_, data)| !is_dark_picture(data));
    let over_picture;
    let settings = if full_background.is_some() && settings.color.is_none() {
        over_picture = Settings { color: Some(Rgb::WHITE), ..settings.clone() };
        &over_picture
    } else {
        settings
    };
    let colors = presentation.theme_colors.clone();
    let palette = Palette { colors: &colors, settings };
    let px = |v: f64| (v * EMU_PER_PX as f64).round() as i64;
    // A box from its edges (px): boxes that meet share an edge, none is past the slide by a rounding, and sizes stay positive.
    let edges = |x0: f64, y0: f64, x1: f64, y1: f64| edges_emu(x0, y0, x1, y1);
    let mut roles = Vec::new();
    let mut diagrams = Vec::new();
    let push_shape = |slide: &mut Slide, roles: &mut Vec<(ShapeId, MarpRole)>, shape: Shape, role: MarpRole, name: &str| {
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
        picture.crop = cover_crop(iw, ih, frame);
        let id = presentation.new_shape_id();
        push_shape(slide, &mut roles, Shape::new(id, frame, ShapeKind::Picture(picture)), MarpRole::Background, "Background Picture");
        if image.split.is_none() && light_background && settings.color == Some(Rgb::WHITE) {
            let veil = Color { rgb: Rgb::BLACK, alpha: ibis_doc_model::Alpha::from_fraction(BACKGROUND_VEIL), theme: None };
            let id = presentation.new_shape_id();
            let auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(veil), None);
            push_shape(slide, &mut roles, Shape::new(id, frame, ShapeKind::Auto(auto)), MarpRole::Decoration, "Background Veil");
        }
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
    // The title in a row across `x0..x1` at the top of the room: where what is under it starts (`gap` below the title; the top with none).
    let put_title = |presentation: &mut Presentation, slide: &mut Slide, roles: &mut Vec<(ShapeId, MarpRole)>, (x0, x1): (f64, f64), gap: f64| -> f64 {
        let Some((level, inlines)) = title else { return top };
        let h = line_px(title_size(level)) + insets_h;
        let id = presentation.new_shape_id();
        push_shape(slide, roles, text_shape(id, edges(x0, top, x1, top + h), title_body(level, inlines, TextAlign::Left, VerticalAnchor::Top)), MarpRole::Title, "Title");
        top + h + gap
    };
    let accent_slot = |idx: usize| match idx % 6 {
        0 => ThemeSlot::Accent1,
        1 => ThemeSlot::Accent2,
        2 => ThemeSlot::Accent3,
        3 => ThemeSlot::Accent4,
        4 => ThemeSlot::Accent5,
        _ => ThemeSlot::Accent6,
    };
    let card_insets = ibis_doc_model::Insets { left: px(14.0), right: px(14.0), top: px(12.0), bottom: px(12.0) };
    let make_card = |id: ShapeId, frame: EmuRect, mut body: TextBody| -> Shape {
        body.insets = card_insets;
        let mut auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(ThemeSlot::Bg2)), None);
        auto.text = Some(body);
        Shape::new(id, frame, ShapeKind::Auto(auto))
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
                push_shape(slide, &mut roles, text_shape(id, edges(left, y0, right, y0 + title_h), body), MarpRole::Title, "Title");
            }
            if has_sub {
                let id = presentation.new_shape_id();
                let body = body_of(paragraphs, size, palette.text(), align, VerticalAnchor::Top, TextAutofit::Shrink);
                let h = (bottom - (y0 + title_h)).min(sub_h.max(line_px(size) + insets_h));
                push_shape(slide, &mut roles, text_shape(id, edges(left, y0 + title_h, right, y0 + title_h + h), body), MarpRole::Body, "Subtitle");
            }
        }
        Kind::TitleBody | Kind::Body => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 0.0);
            place_items_in_rect(presentation, slide, index, &mut roles, &mut diagrams, pending_charts, &rest, (left, y, right, bottom), theme, &palette, size, base_dir);
        }
        Kind::Columns => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 14.0);
            let groups = split_groups(&rest, true);
            let cols = groups.len().clamp(2, 3);
            let gap = 28.0;
            let col_w = ((right - left) - gap * (cols - 1) as f64).max(40.0) / cols as f64;
            for (c, group) in groups.iter().take(cols).enumerate() {
                let x0 = left + (col_w + gap) * c as f64;
                let refs: Vec<&Block> = group.iter().collect();
                place_items_in_rect(presentation, slide, index, &mut roles, &mut diagrams, pending_charts, &refs, (x0, y, x0 + col_w, bottom), theme, &palette, size, base_dir);
            }
        }
        Kind::Comparison => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 16.0);
            let groups = split_groups(&rest, true);
            let cols = groups.len().clamp(2, 3);
            let gap = 24.0;
            let bar_h = 8.0;
            let card_w = ((right - left) - gap * (cols - 1) as f64).max(60.0) / cols as f64;
            for (c, group) in groups.iter().take(cols).enumerate() {
                let x0 = left + (card_w + gap) * c as f64;
                let x1 = x0 + card_w;
                let bar_id = presentation.new_shape_id();
                let bar = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(accent_slot(c))), None);
                push_shape(slide, &mut roles, Shape::new(bar_id, edges(x0, y, x1, y + bar_h), ShapeKind::Auto(bar)), MarpRole::Decoration, "Card Accent");
                let refs: Vec<&Block> = group.iter().collect();
                let body = body_of(body_paragraphs(&refs, theme, &palette), size, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                let id = presentation.new_shape_id();
                push_shape(slide, &mut roles, make_card(id, edges(x0, y + bar_h, x1, bottom), body), MarpRole::Body, "Comparison Card");
            }
        }
        Kind::Grid | Kind::Matrix => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 16.0);
            let groups = split_groups(&rest, false);
            // A matrix (#394) is always two by two: its four quarters, in reading order.
            let count = groups.len().min(if kind == Kind::Matrix { 4 } else { 6 });
            if count > 0 {
                let (cols, rows) = match count {
                    _ if kind == Kind::Matrix => (2, 2),
                    1..=2 => (count.max(1), 1),
                    3..=4 => (2, 2),
                    _ => (3, 2),
                };
                let gap = 20.0;
                let bar_w = 6.0;
                let cell_w = ((right - left) - gap * (cols - 1) as f64).max(60.0) / cols as f64;
                let cell_h = ((bottom - y) - gap * (rows - 1) as f64).max(40.0) / rows as f64;
                for (i, group) in groups.iter().take(count).enumerate() {
                    let (r, c) = (i / cols, i % cols);
                    let x0 = left + (cell_w + gap) * c as f64;
                    let y0 = y + (cell_h + gap) * r as f64;
                    let bar_id = presentation.new_shape_id();
                    let bar = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(accent_slot(i))), None);
                    push_shape(slide, &mut roles, Shape::new(bar_id, edges(x0, y0, x0 + bar_w, y0 + cell_h), ShapeKind::Auto(bar)), MarpRole::Decoration, "Grid Accent");
                    let refs: Vec<&Block> = group.iter().collect();
                    let body = body_of(body_paragraphs(&refs, theme, &palette), size * 0.9, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                    let id = presentation.new_shape_id();
                    push_shape(slide, &mut roles, make_card(id, edges(x0 + bar_w, y0, x0 + cell_w, y0 + cell_h), body), MarpRole::Body, "Grid Card");
                }
            }
        }
        Kind::Kpi => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 20.0);
            let groups = split_groups(&rest, false);
            let count = groups.len().clamp(1, 4);
            let gap = 22.0;
            let bar_h = 8.0;
            let card_w = ((right - left) - gap * (count - 1) as f64).max(80.0) / count as f64;
            let metric_pt = size * theme.h1_em * 1.1;
            for (i, group) in groups.iter().take(count).enumerate() {
                let x0 = left + (card_w + gap) * i as f64;
                let x1 = x0 + card_w;
                let accent_color = palette.themed(accent_slot(i));
                let bar_id = presentation.new_shape_id();
                let bar = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(accent_color.clone()), None);
                push_shape(slide, &mut roles, Shape::new(bar_id, edges(x0, y, x1, y + bar_h), ShapeKind::Auto(bar)), MarpRole::Decoration, "KPI Accent");
                let (metric_inlines, detail_blocks) = extract_card_metric(group);
                let mut paragraphs = Vec::new();
                if !metric_inlines.is_empty() {
                    let mut m_style = run_style(accent_color, metric_pt);
                    m_style.bold = Some(true);
                    paragraphs.extend(paragraphs_of(runs(&metric_inlines, &m_style, &palette), |runs, line_break| Paragraph { runs, line_break, align: Some(TextAlign::Center), end_style: m_style.clone(), ..Default::default() }));
                }
                let detail_refs: Vec<&Block> = detail_blocks.iter().collect();
                for mut p in body_paragraphs(&detail_refs, theme, &palette) {
                    p.align = Some(TextAlign::Center);
                    paragraphs.push(p);
                }
                let body = body_of(paragraphs, size, palette.text(), TextAlign::Center, VerticalAnchor::Middle, TextAutofit::Shrink);
                let id = presentation.new_shape_id();
                push_shape(slide, &mut roles, make_card(id, edges(x0, y + bar_h, x1, bottom), body), MarpRole::Body, "KPI Card");
            }
        }
        Kind::Timeline => {
            let y = put_title(presentation, slide, &mut roles, (left, right), 18.0);
            let groups = split_groups(&rest, false);
            let count = groups.len().clamp(1, 6);
            let gap = 18.0;
            let step_w = ((right - left) - gap * (count - 1) as f64).max(60.0) / count as f64;
            let badge_d = 44.0_f64.min(step_w * 0.6).max(24.0);
            let badge_y = y;
            let card_y = (badge_y + badge_d + 14.0).min((bottom - 20.0).max(badge_y + badge_d));
            let line_h = 4.0;
            let line_y = badge_y + (badge_d - line_h) / 2.0;
            let accent_primary = palette.themed(ThemeSlot::Accent1);
            let on_accent = palette.themed(ThemeSlot::Bg1);
            for (i, group) in groups.iter().take(count).enumerate() {
                let x0 = left + (step_w + gap) * i as f64;
                let x1 = x0 + step_w;
                let bx0 = x0 + (step_w - badge_d) / 2.0;
                let bx1 = bx0 + badge_d;
                // Connector bar strictly between adjacent badges (4 px clearance on each side -> zero overlap).
                if i + 1 < count {
                    let next_x0 = left + (step_w + gap) * (i + 1) as f64;
                    let next_bx0 = next_x0 + (step_w - badge_d) / 2.0;
                    let cx0 = bx1 + 4.0;
                    let cx1 = next_bx0 - 4.0;
                    if cx1 > cx0 + 2.0 {
                        let conn_id = presentation.new_shape_id();
                        let conn = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(accent_primary.clone()), None);
                        push_shape(slide, &mut roles, Shape::new(conn_id, edges(cx0, line_y, cx1, line_y + line_h), ShapeKind::Auto(conn)), MarpRole::Decoration, "Timeline Connector");
                    }
                }
                let badge_id = presentation.new_shape_id();
                let mut badge = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Ellipse, Fill::Solid(accent_primary.clone()), None);
                let mut num_style = run_style(on_accent.clone(), size * 0.9);
                num_style.bold = Some(true);
                badge.text = Some(body_of(vec![Paragraph { runs: vec![Run { text: (i + 1).to_string(), style: num_style.clone() }], align: Some(TextAlign::Center), end_style: num_style, ..Default::default() }], size * 0.9, on_accent.clone(), TextAlign::Center, VerticalAnchor::Middle, TextAutofit::Shrink));
                push_shape(slide, &mut roles, Shape::new(badge_id, edges(bx0, badge_y, bx1, badge_y + badge_d), ShapeKind::Auto(badge)), MarpRole::Decoration, "Timeline Step");
                let refs: Vec<&Block> = group.iter().collect();
                let body = body_of(body_paragraphs(&refs, theme, &palette), size * 0.85, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                let id = presentation.new_shape_id();
                push_shape(slide, &mut roles, make_card(id, edges(x0, card_y, x1, bottom), body), MarpRole::Body, "Timeline Card");
            }
        }
        Kind::Layers | Kind::Funnel => {
            // Bands one under another (#394): as wide as each other (layers), or each narrower than the one above, in the middle (a funnel).
            let y = put_title(presentation, slide, &mut roles, (left, right), 16.0);
            let groups = split_groups(&rest, false);
            let count = groups.len().min(6);
            let gap = 10.0;
            let band_h = ((bottom - y) - gap * count.saturating_sub(1) as f64).max(24.0) / count.max(1) as f64;
            let full_w = right - left;
            let middle = (left + right) / 2.0;
            for (i, group) in groups.iter().take(count).enumerate() {
                let y0 = y + (band_h + gap) * i as f64;
                // A funnel's bands narrow evenly from the whole width to two fifths of it at the last.
                let w = if kind == Kind::Funnel && count > 1 { full_w * (1.0 - 0.6 * i as f64 / (count - 1) as f64) } else { full_w };
                let (x0, x1) = (middle - w / 2.0, middle + w / 2.0);
                let refs: Vec<&Block> = group.iter().collect();
                let id = presentation.new_shape_id();
                if kind == Kind::Funnel {
                    // The band in an accent, its text in the slide's background colour on it.
                    let on_accent = palette.themed(ThemeSlot::Bg1);
                    let paragraphs: Vec<Paragraph> = body_paragraphs(&refs, theme, &palette).into_iter().map(|p| centred_in(recoloured(p, &on_accent))).collect();
                    let mut body = body_of(paragraphs, size * 0.9, on_accent, TextAlign::Center, VerticalAnchor::Middle, TextAutofit::Shrink);
                    body.insets = card_insets;
                    let mut auto = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(accent_slot(i))), None);
                    auto.text = Some(body);
                    push_shape(slide, &mut roles, Shape::new(id, edges(x0, y0, x1, y0 + band_h), ShapeKind::Auto(auto)), MarpRole::Body, "Funnel Band");
                } else {
                    let bar_w = 6.0;
                    let bar_id = id;
                    let bar = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(accent_slot(i))), None);
                    push_shape(slide, &mut roles, Shape::new(bar_id, edges(x0, y0, x0 + bar_w, y0 + band_h), ShapeKind::Auto(bar)), MarpRole::Decoration, "Layer Accent");
                    let body = body_of(body_paragraphs(&refs, theme, &palette), size * 0.9, palette.text(), TextAlign::Left, VerticalAnchor::Middle, TextAutofit::Shrink);
                    let id = presentation.new_shape_id();
                    push_shape(slide, &mut roles, make_card(id, edges(x0 + bar_w, y0, x1, y0 + band_h), body), MarpRole::Body, "Layer Band");
                }
            }
        }
        Kind::VisualLeft | Kind::VisualTop => {
            // A picture and the text beside it (#394): the picture on the left half and the title and text on the right, or the picture
            // across the slide under the title and the text under it.
            let (shown, text_blocks): (Vec<&Block>, Vec<&Block>) = rest.iter().partition(|b| matches!(b, Block::Images(i) if i.iter().any(|i| !i.background)));
            let gap = 28.0;
            // The first picture covers its room (cut to the room's shape, `cover`); one that is not there is drawn as `place_items_in_rect` does.
            let first = shown.iter().find_map(|b| if let Block::Images(i) = b { i.iter().find(|i| !i.background) } else { None });
            let cover = |presentation: &mut Presentation, slide: &mut Slide, roles: &mut Vec<(ShapeId, MarpRole)>, diagrams: &mut Vec<(ShapeId, String, String)>, pending_charts: &mut Vec<PendingChart>, frame: EmuRect| {
                match first.and_then(|image| load_image(&image.src, base_dir).map(|loaded| (image, loaded))) {
                    Some((image, (format, data))) => {
                        let (iw, ih) = image_px(&data, format);
                        let media = presentation.add_media(format, data);
                        let mut picture = ibis_doc_model::Picture::new(media);
                        picture.name = image.alt.clone();
                        picture.crop = cover_crop(iw, ih, frame);
                        let id = presentation.new_shape_id();
                        push_shape(slide, roles, Shape::new(id, frame, ShapeKind::Picture(picture)), MarpRole::Picture, "Picture");
                        slide.aspect_locked.insert(id);
                    }
                    None => {
                        let to = |v: i64| v as f64 / EMU_PER_PX as f64;
                        let room = (to(frame.x), to(frame.y), to(frame.x + frame.width), to(frame.y + frame.height));
                        place_items_in_rect(presentation, slide, index, roles, diagrams, pending_charts, &shown, room, theme, &palette, size, base_dir);
                    }
                }
            };
            if kind == Kind::VisualLeft {
                let middle = (left + right) / 2.0;
                cover(presentation, slide, &mut roles, &mut diagrams, pending_charts, edges(left, top, middle - gap / 2.0, bottom));
                let y = put_title(presentation, slide, &mut roles, (middle + gap / 2.0, right), 12.0);
                place_items_in_rect(presentation, slide, index, &mut roles, &mut diagrams, pending_charts, &text_blocks, (middle + gap / 2.0, y, right, bottom), theme, &palette, size, base_dir);
            } else {
                let y = put_title(presentation, slide, &mut roles, (left, right), 12.0);
                // The picture takes the room's upper part across its width, the text the rest.
                let band_bottom = y + (bottom - y) * if text_blocks.is_empty() { 1.0 } else { 0.6 };
                cover(presentation, slide, &mut roles, &mut diagrams, pending_charts, edges(left, y, right, band_bottom));
                place_items_in_rect(presentation, slide, index, &mut roles, &mut diagrams, pending_charts, &text_blocks, (left, band_bottom + 14.0, right, bottom), theme, &palette, size, base_dir);
            }
        }
        Kind::Vertical => {
            // East Asian vertical writing (#394): the title the rightmost column, the body's columns to its left, read right to left.
            let mut x = right;
            if let Some((level, inlines)) = title {
                let w = line_px(title_size(level)) + insets_h;
                let id = presentation.new_shape_id();
                let mut body = title_body(level, inlines, TextAlign::Left, VerticalAnchor::Top);
                body.vertical = true;
                body.vertical_kind = ibis_doc_model::VerticalKind::EastAsian;
                push_shape(slide, &mut roles, text_shape(id, edges(x - w, top, x, bottom), body), MarpRole::Title, "Title");
                x -= w + 16.0;
            }
            if !rest.is_empty() {
                let mut body = body_of(body_paragraphs(&rest, theme, &palette), size, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                body.vertical = true;
                body.vertical_kind = ibis_doc_model::VerticalKind::EastAsian;
                let id = presentation.new_shape_id();
                push_shape(slide, &mut roles, text_shape(id, edges(left, top, x.max(left + 40.0), bottom), body), MarpRole::Body, "Body");
            }
        }
        Kind::BeforeAfter => {
            // Before and After side by side with an arrow from the one to the other (#394).
            let y = put_title(presentation, slide, &mut roles, (left, right), 16.0);
            let groups = split_groups(&rest, true);
            let arrow_w = 64.0;
            let gap = 16.0;
            let card_w = ((right - left) - arrow_w - gap * 2.0).max(60.0) / 2.0;
            let bar_h = 8.0;
            for (c, group) in groups.iter().take(2).enumerate() {
                let x0 = left + (card_w + arrow_w + gap * 2.0) * c as f64;
                let x1 = x0 + card_w;
                let bar_id = presentation.new_shape_id();
                let bar = ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Solid(palette.themed(accent_slot(c))), None);
                push_shape(slide, &mut roles, Shape::new(bar_id, edges(x0, y, x1, y + bar_h), ShapeKind::Auto(bar)), MarpRole::Decoration, "Card Accent");
                let refs: Vec<&Block> = group.iter().collect();
                let body = body_of(body_paragraphs(&refs, theme, &palette), size, palette.text(), TextAlign::Left, VerticalAnchor::Top, TextAutofit::Shrink);
                let id = presentation.new_shape_id();
                push_shape(slide, &mut roles, make_card(id, edges(x0, y + bar_h, x1, bottom), body), MarpRole::Body, "Comparison Card");
            }
            let ax0 = left + card_w + gap;
            let middle_y = (y + bottom) / 2.0;
            // (`rightArrow` is in ECMA-376's preset table that is built in; a rectangle only if that table were not.)
            let arrow = ibis_doc_model::AutoShape::new(crate::geometry::preset("rightArrow").unwrap_or(ibis_doc_model::Geometry::Rect), Fill::Solid(palette.themed(ThemeSlot::Accent1)), None);
            let id = presentation.new_shape_id();
            push_shape(slide, &mut roles, Shape::new(id, edges(ax0, middle_y - arrow_w * 0.4, ax0 + arrow_w, middle_y + arrow_w * 0.4), ShapeKind::Auto(arrow)), MarpRole::Decoration, "Before After Arrow");
        }
    }
    // Optional brand logo in the top-right margin band (non-overlapping with header and body).
    let mut logo_left_px = w_px - pad;
    if let Some(logo_path) = brand_logo
        && let Some((format, data)) = load_image(logo_path, base_dir)
    {
        let logo_h = (pad - 12.0).max(20.0);
        let logo_max_w = (w_px * 0.16).min(180.0);
        let box_x0 = w_px - pad - logo_max_w;
        let box_y0 = ((pad - logo_h) / 2.0).max(2.0);
        let room = edges(box_x0, box_y0, w_px - pad, (box_y0 + logo_h).min(pad - 2.0));
        let (iw, ih) = image_px(&data, format);
        let mut frame = contain(room, iw, ih);
        // Right-align the fitted logo inside the top-right margin slot.
        frame.x = room.x + room.width - frame.width;
        let media = presentation.add_media(format, data);
        let mut picture = ibis_doc_model::Picture::new(media);
        picture.name = "Brand Logo".to_string();
        let id = presentation.new_shape_id();
        push_shape(slide, &mut roles, Shape::new(id, frame, ShapeKind::Picture(picture)), MarpRole::Logo, "Brand Logo");
        slide.aspect_locked.insert(id);
        logo_left_px = (frame.x as f64 / EMU_PER_PX as f64) - 12.0;
    }
    // The header and the footer in the top and bottom margins; the page number at the bottom right.
    let small = theme.small_px * 0.75;
    let mark = |text: Vec<Run>, align: TextAlign| body_of(vec![Paragraph { runs: text, ..Default::default() }], small, palette.text(), align, VerticalAnchor::Middle, TextAutofit::Shrink);
    if let Some(header) = &settings.header {
        let id = presentation.new_shape_id();
        let header_right = logo_left_px.max(pad + 40.0);
        push_shape(slide, &mut roles, text_shape(id, edges(pad, 0.0, header_right, pad), mark(runs(&parse::inlines(header), &run_style(palette.text(), small), &palette), TextAlign::Left)), MarpRole::Header, "Header");
    }
    if let Some(footer) = &settings.footer {
        let id = presentation.new_shape_id();
        let frame = edges(pad, h_px - pad, pad + (w_px - 2.0 * pad) * 0.75, h_px);
        push_shape(slide, &mut roles, text_shape(id, frame, mark(runs(&parse::inlines(footer), &run_style(palette.text(), small), &palette), TextAlign::Left)), MarpRole::Footer, "Footer");
    }
    if settings.paginate {
        let id = presentation.new_shape_id();
        let mut style = run_style(palette.text(), small);
        style.field = Some(TextField::SlideNumber);
        let frame = edges(w_px - pad - (w_px - 2.0 * pad) * 0.25, h_px - pad, w_px - pad, h_px);
        push_shape(slide, &mut roles, text_shape(id, frame, mark(vec![Run { text: (index + 1).to_string(), style }], TextAlign::Right)), MarpRole::Number, "Slide Number");
    }
    if let Some(animate) = settings.animate.as_deref() {
        animate_slide(slide, &roles, animate);
    }
    if let Some(transition) = settings.transition.as_deref().and_then(transition_of) {
        slide.transition = Some(transition);
    }
    (roles, diagrams)
}

/// `paragraph` with its runs (and the end of it) in `color`.
fn recoloured(mut paragraph: Paragraph, color: &Color) -> Paragraph {
    for run in &mut paragraph.runs {
        run.style.color = Some(color.rgb);
        run.style.color_theme = color.theme;
    }
    paragraph.end_style.color = Some(color.rgb);
    paragraph.end_style.color_theme = color.theme;
    paragraph
}

/// `paragraph` put in the middle (a list's bullet and indent taken off, which would push it aside).
fn centred_in(mut paragraph: Paragraph) -> Paragraph {
    paragraph.align = Some(TextAlign::Center);
    paragraph.margin_left = 0;
    paragraph.indent = 0;
    paragraph
}

/// The crop that makes a picture `iw` × `ih` cover `frame` (CSS's `background-size: cover`): cut equally off the sides that stick out.
fn cover_crop(iw: f64, ih: f64, frame: EmuRect) -> ibis_doc_model::Crop {
    if iw <= 0.0 || ih <= 0.0 {
        return ibis_doc_model::Crop::default();
    }
    let (rw, rh) = (frame.width as f64, frame.height as f64);
    let scale = (rw / iw).max(rh / ih);
    let (cw, ch) = (iw * scale, ih * scale);
    let cut_x = ((cw - rw) / 2.0 / cw * 100_000.0).round() as i32;
    let cut_y = ((ch - rh) / 2.0 / ch * 100_000.0).round() as i32;
    ibis_doc_model::Crop { left: cut_x, right: cut_x, top: cut_y, bottom: cut_y }
}

/// `_animate:` (#394): `bullets` brings the body's points in one by one, `cards` each card (the body's boxes) one by one, `fade` the whole
/// body at once; each on a click, by a fade, in the order they are read.
fn animate_slide(slide: &mut Slide, roles: &[(ShapeId, MarpRole)], animate: &str) {
    use ibis_doc_model::{Animation, AnimationClass, AnimationLook, AnimationStart};
    let mode = animate.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let content: Vec<ShapeId> = roles.iter().filter(|(_, r)| matches!(r, MarpRole::Body | MarpRole::Table | MarpRole::Diagram | MarpRole::Picture)).map(|(id, _)| *id).collect();
    let fade = |shape: ShapeId, start: AnimationStart| {
        let mut effect = Animation::effect(shape, AnimationClass::Entrance, AnimationLook::Fade);
        effect.start = start;
        effect
    };
    match mode.as_str() {
        "bullets" | "bullet" | "points" => {
            for id in content {
                let Some(shape) = slide.shapes.iter().find(|s| s.id == id) else { continue };
                let Some(body) = shape.text_body() else { continue };
                let points: Vec<u32> = body.paragraphs.iter().enumerate().filter(|(_, p)| p.runs.iter().any(|r| !r.text.trim().is_empty())).map(|(i, _)| i as u32).collect();
                for n in points {
                    let mut effect = fade(id, AnimationStart::OnClick);
                    effect.paragraph = Some((n, n));
                    slide.animations.push(effect);
                }
            }
        }
        "cards" | "card" => {
            for id in content {
                slide.animations.push(fade(id, AnimationStart::OnClick));
            }
        }
        "fade" => {
            for (n, id) in content.into_iter().enumerate() {
                slide.animations.push(fade(id, if n == 0 { AnimationStart::OnClick } else { AnimationStart::WithPrevious }));
            }
        }
        _ => {}
    }
}

/// `_transition:` (#394): an effect of PowerPoint's gallery (`morph`, `fade`, `push`…) and how long it takes (`650ms`, `1.5s`); one second
/// when it does not say (PowerPoint's `spd="slow"`). `None` for an effect it does not have.
fn transition_of(value: &str) -> Option<ibis_doc_model::Transition> {
    let mut effect = None;
    let mut duration = 1000;
    for word in value.split_whitespace() {
        let w = word.to_ascii_lowercase();
        if let Some(ms) = w.strip_suffix("ms").and_then(|n| n.parse::<f64>().ok()) {
            duration = ms.round().clamp(0.0, 60_000.0) as u32;
        } else if let Some(s) = w.strip_suffix('s').and_then(|n| n.parse::<f64>().ok()) {
            duration = (s * 1000.0).round().clamp(0.0, 60_000.0) as u32;
        } else if effect.is_none() {
            let known = ibis_doc_model::transition_catalog::effect_of(&w).map(|e| e.id.to_string()).or_else(|| ibis_doc_model::Transition::BASE_EFFECTS.iter().find(|e| e.eq_ignore_ascii_case(&w)).map(|e| (*e).to_string()));
            effect = Some(known?);
        }
    }
    Some(ibis_doc_model::Transition { effect: effect?, direction: None, duration, on_click: true, after: None, sound: None })
}

/// Morph (#394): a shape on a slide that comes in by Morph and one on the slide before it with the same text get the same name starting
/// with `!!`, which is how PowerPoint is told they are one shape to move.
fn name_morph_pairs(slides: &mut [Slide]) {
    let text_of = |shape: &Shape| shape.text_body().map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")).filter(|t| !t.trim().is_empty());
    for i in 1..slides.len() {
        if !slides[i].transition.as_ref().is_some_and(|t| t.effect == "morph") {
            continue;
        }
        let (before, after) = slides.split_at_mut(i);
        let (prev, slide) = (&mut before[i - 1], &mut after[0]);
        let mut taken: Vec<ShapeId> = Vec::new();
        for shape in &slide.shapes {
            let Some(text) = text_of(shape) else { continue };
            let Some(pair) = prev.shapes.iter().find(|p| !taken.contains(&p.id) && text_of(p).as_deref() == Some(text.as_str())) else { continue };
            taken.push(pair.id);
            let base = prev.shape_names.get(&pair.id).cloned().unwrap_or_else(|| "Shape".to_string());
            let mut name = if base.starts_with("!!") { base } else { format!("!!{base}") };
            // One name a shape on either slide (a second title is `!!Title 2`).
            let used = |n: &str| prev.shape_names.iter().any(|(id, x)| *id != pair.id && x == n) || slide.shape_names.iter().any(|(id, x)| *id != shape.id && x == n);
            let stem = name.clone();
            let mut k = 2;
            while used(&name) {
                name = format!("{stem} {k}");
                k += 1;
            }
            prev.shape_names.insert(pair.id, name.clone());
            slide.shape_names.insert(shape.id, name);
        }
    }
}

/// The fills of a table's cells that say a state (#394): done green, under way amber, at risk red, not started grey (light tints, so the
/// text on them keeps its colour). `None` for any other text.
fn status_fill(text: &str) -> Option<Rgb> {
    match text.trim().to_lowercase().as_str() {
        "完了" | "済" | "済み" | "done" | "complete" | "completed" => Some(Rgb(0xDAFBE1)),
        "進行中" | "対応中" | "作業中" | "in progress" | "wip" | "ongoing" => Some(Rgb(0xFFF1C2)),
        "リスク" | "遅延" | "要注意" | "risk" | "at risk" | "blocked" | "delayed" => Some(Rgb(0xFFDCE0)),
        "未着手" | "todo" | "to do" | "not started" => Some(Rgb(0xEAEEF2)),
        _ => None,
    }
}

/// How wide a cell's text is, in half-width characters (a full-width character two), for sharing a table's width between its columns.
fn text_columns(text: &str) -> usize {
    text.chars().map(|c| if c.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&c) { 1 } else { 2 }).sum()
}

/// A table of `rows` (the first the header) in `room`: its columns share the room's width as their longest texts do (#394: a longer text a
/// wider column, none narrower than the header's word needs), its rows its height. A column of numbers is put at the right when the table
/// does not say, and a cell saying a state (`完了`, `進行中`, `リスク`…) gets that state's fill.
fn table_of(align: &[Option<char>], rows: &[Vec<Vec<Inline>>], room: EmuRect, size: f64, palette: &Palette) -> ibis_doc_model::table::Table {
    use ibis_doc_model::table::{CellBorders, Table, TableCell, TableRow};
    let columns = align.len().max(1);
    let cell_text = |r: usize, c: usize| rows.get(r).and_then(|row| row.get(c)).map(|cell| cell.iter().map(|i| i.text.as_str()).collect::<String>()).unwrap_or_default();
    let numeric: Vec<bool> = (0..columns).map(|c| rows.len() > 1 && (1..rows.len()).all(|r| number_of(&cell_text(r, c)).is_some())).collect();
    // Each column's share: its longest text, at least four half-width characters (a number of a few digits, a short word).
    let weights: Vec<i64> = (0..columns).map(|c| (0..rows.len()).map(|r| text_columns(&cell_text(r, c))).max().unwrap_or(0).max(4) as i64).collect();
    let total: i64 = weights.iter().sum::<i64>().max(1);
    let mut widths: Vec<i64> = weights.iter().map(|w| room.width * w / total).collect();
    let short = room.width - widths.iter().sum::<i64>();
    if let Some(last) = widths.last_mut() {
        *last += short;
    }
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
                        Some(_) => TextAlign::Left,
                        None if numeric.get(c).copied().unwrap_or(false) => TextAlign::Right,
                        None => TextAlign::Left,
                    };
                    let paragraph = Paragraph { runs: runs(inlines, &base, palette), end_style: base.clone(), align: Some(a), ..Default::default() };
                    let body = body_of(vec![paragraph], size, color, a, VerticalAnchor::Top, TextAutofit::None);
                    let fill = if header { fill.clone() } else { status_fill(&cell_text(r, c)).map_or_else(|| fill.clone(), Color::opaque) };
                    TableCell { text: body, fill: Fill::Solid(fill), borders: CellBorders { left: line.clone(), right: line.clone(), top: line.clone(), bottom: line.clone(), tl_to_br: None, bl_to_tr: None }, column_span: 1, row_span: 1, merged: false }
                })
                .collect();
            TableRow { height: row_h, cells, source: None }
        })
        .collect();
    let mut table = Table::new_grid(1, 1, room.width, room.height);
    table.columns = widths;
    table.rows = table_rows;
    table.column_sources = Vec::new();
    table
}

/// The presentation's Marp origin, as `build` made it.
pub fn origin(presentation: &Presentation) -> Option<&Arc<MarpOrigin>> {
    presentation.marp.as_ref()
}
