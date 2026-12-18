// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Handout DOCX export from a presentation or Marp deck (GitHub #404 stage 2-D).
//!
//! Single authoritative entry point used by CLI (`--export docx`), MCP (`pptx_export_handout`),
//! GUI menu (`pptx.export-handout-docx`), and Web export. Reuses [`crate::markdown::open_markdown_with_base_dir`]
//! for all Markdown-to-DOCX conversion so formatting, tables, lists, code blocks, quotes, and
//! `base_dir`-confined relative images share one implementation without duplication.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::{
    Block, EmuSize, FlowAlign, FlowDocument, FlowParagraph, FlowRun, FlowRunKind, FlowRunStyle,
    FlowStyle, FlowStyles, Media, MediaFormat, MediaId, ParaFormat, PictureLook, Presentation,
    Rgb, RunFormat, ShapeKind, StyleKind,
};

use super::build::BrandSpec;
use super::parse::{self, FrontMatter};
use super::themes;
use super::write;
use crate::{Error, SaveOptions};

/// Upper bound on nested block traversal depth when resolving styles (tables in Markdown are flat; cap protects against hostile nesting).
const MAX_DOC_BLOCK_DEPTH: usize = 16;

/// Upper bound on slides included in a single handout export (safety limit).
pub const MAX_HANDOUT_SLIDES: usize = 1_000;

/// Upper bound on composed handout Markdown size in bytes (safety limit: 8 MiB).
pub const MAX_HANDOUT_MARKDOWN_BYTES: usize = 8 * 1024 * 1024;

/// EMU per point (`1 pt = 12 700 EMU`).
const EMU_PER_PT: i64 = 12_700;

/// Thumbnail display width in EMU (~110 mm = ~312 pt, fitting comfortably inside A4 text width).
const THUMBNAIL_WIDTH_EMU: i64 = 3_960_000;

/// Options controlling handout DOCX generation.
#[derive(Clone, Debug)]
pub struct HandoutOptions<'a> {
    /// Directory of the source `.md` / `.pptx` file for resolving relative images in `:::handout` blocks.
    pub base_dir: Option<&'a Path>,
    /// Include a concise summary of each slide's bullets, text, and tables (default: `true`).
    pub include_slide_summary: bool,
    /// Include presenter notes (`<!-- ... -->` / `slide.notes`) (default: `false`).
    pub include_notes: bool,
    /// Optional pre-rendered slide thumbnail PNGs: `(1-based slide number, png_bytes)`.
    pub thumbnails: Vec<(usize, Vec<u8>)>,
    /// Optional 1-based slide numbers to export (in order). `None` exports every slide in order.
    pub slides: Option<Vec<usize>>,
}

impl Default for HandoutOptions<'_> {
    fn default() -> Self {
        Self {
            base_dir: None,
            include_slide_summary: true,
            include_notes: false,
            thumbnails: Vec::new(),
            slides: None,
        }
    }
}

/// Output of [`export_handout_docx`].
#[derive(Clone, Debug)]
pub struct HandoutResult {
    /// Serialized OOXML `.docx` package bytes.
    pub docx_bytes: Vec<u8>,
    /// Number of slides included in the handout.
    pub slide_count: usize,
    /// Number of non-empty `:::handout` blocks rendered into the handout.
    pub handout_block_count: usize,
}

/// Intermediate handout Markdown and metadata before DOCX conversion (exposed for tests and diagnostics).
#[derive(Clone, Debug)]
pub struct ComposedHandout {
    pub title: String,
    pub author: Option<String>,
    pub markdown: String,
    pub slide_count: usize,
    pub handout_block_count: usize,
    pub heading_color: Option<Rgb>,
    pub heading_font: Option<String>,
    pub body_font: Option<String>,
}

const THUMB_MARKER_PREFIX: &str = "IBIS_HANDOUT_THUMBNAIL_SLOT_";

/// Export `presentation` (a Marp deck with or without `:::handout` blocks, or a standard `.pptx`)
/// into a structured handout `.docx` via [`crate::markdown::open_markdown_with_base_dir`].
pub fn export_handout_docx(presentation: &Presentation, options: &HandoutOptions<'_>) -> Result<HandoutResult, Error> {
    let composed = compose_handout_markdown(presentation, options)?;
    if composed.markdown.len() > MAX_HANDOUT_MARKDOWN_BYTES {
        return Err(Error::new(format!(
            "配布資料の Markdown サイズ ({} bytes) が上限 ({MAX_HANDOUT_MARKDOWN_BYTES} bytes) を超えています",
            composed.markdown.len()
        )));
    }

    // Reuse the existing Markdown -> FlowDocument/DOCX pipeline (single implementation).
    let mut opened = crate::markdown::open_markdown_with_base_dir(composed.markdown.as_bytes().to_vec(), options.base_dir)?;

    let mut doc = (**opened
        .presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("配布資料の FlowDocument を作成できませんでした"))?)
    .clone();
    let mut media = opened.presentation.media.clone();

    apply_handout_styles(&mut doc, &composed);
    prepend_document_header(&mut doc, &composed);
    if !options.thumbnails.is_empty() {
        inject_thumbnails(&mut doc, &mut media, &options.thumbnails);
    }

    // Re-resolve styles after updating heading colours/fonts and injecting blocks.
    resolve_doc_blocks(&mut doc.body, &doc.styles, 0);

    let page_size = doc.page.size;
    let document = Arc::new(doc);
    opened.presentation.media = media;
    opened.presentation.slide_size = page_size;
    if let Some(slide) = opened.presentation.slides.first_mut()
        && let Some(shape) = slide.shapes.first_mut()
    {
        shape.kind = ShapeKind::Page {
            document: document.clone(),
            index: 0,
        };
    }
    opened.presentation.flow = Some(document);

    let docx_bytes = opened.source.save(&opened.presentation, SaveOptions::default())?;
    Ok(HandoutResult {
        docx_bytes,
        slide_count: composed.slide_count,
        handout_block_count: composed.handout_block_count,
    })
}

/// Compose the handout Markdown from `presentation` according to `options`.
pub fn compose_handout_markdown(presentation: &Presentation, options: &HandoutOptions<'_>) -> Result<ComposedHandout, Error> {
    let total_slides = presentation.slides.len();
    let indices: Vec<usize> = match &options.slides {
        Some(list) => {
            let mut out = Vec::with_capacity(list.len());
            for &one_based in list {
                if one_based >= 1 && one_based <= total_slides {
                    out.push(one_based - 1);
                }
            }
            out
        }
        None => (0..total_slides).collect(),
    };
    if indices.len() > MAX_HANDOUT_SLIDES {
        return Err(Error::new(format!(
            "配布資料のスライド数 ({}) が上限 ({MAX_HANDOUT_SLIDES}) を超えています",
            indices.len()
        )));
    }

    let origin = presentation.marp.as_deref();
    let front: Option<FrontMatter> = origin.map(|o| parse::front_matter(&o.text));
    let brand: Option<BrandSpec> = front.as_ref().and_then(|f| BrandSpec::from_front_matter(f, options.base_dir));

    let heading_color = resolve_heading_color(presentation, origin, brand.as_ref());
    let heading_font = brand
        .as_ref()
        .and_then(|b| b.heading_font.clone())
        .or_else(|| presentation.theme_fonts.as_ref().and_then(|f| f.major.east_asian.clone().or_else(|| f.major.latin.clone())));
    let body_font = brand
        .as_ref()
        .and_then(|b| b.body_font.clone())
        .or_else(|| presentation.theme_fonts.as_ref().and_then(|f| f.minor.east_asian.clone().or_else(|| f.minor.latin.clone())));

    let fm_title = front
        .as_ref()
        .and_then(|f| f.get("title"))
        .map(parse::scalar)
        .filter(|s| !s.trim().is_empty());
    let fm_author = front
        .as_ref()
        .and_then(|f| f.get("author"))
        .map(parse::scalar)
        .filter(|s| !s.trim().is_empty());

    let first_slide_title = presentation.slides.first().and_then(|s| {
        let roles = origin.and_then(|o| o.slides.iter().find(|so| so.id == s.id)).map(|so| so.roles.as_slice());
        write::slide_summary_markdown(s, roles).0
    });
    let doc_title = fm_title
        .or(first_slide_title)
        .unwrap_or_else(|| "Handout".to_string());

    let thumb_set: HashMap<usize, bool> = options.thumbnails.iter().map(|(n, _)| (*n, true)).collect();

    let mut md = String::new();
    // YAML front matter for DOCX properties and default typography.
    md.push_str("---\n");
    md.push_str(&format!("title: {}\n", yaml_quote(&doc_title)));
    if let Some(author) = &fm_author {
        md.push_str(&format!("author: {}\n", yaml_quote(author)));
    }
    if let Some(font) = &body_font {
        md.push_str(&format!("font: {}\n", yaml_quote(font)));
        md.push_str(&format!("east_asian_font: {}\n", yaml_quote(font)));
    }
    md.push_str("---\n\n");

    let mut handout_block_count = 0usize;
    for &idx in &indices {
        let slide = &presentation.slides[idx];
        let slide_no = idx + 1;
        let own = origin.and_then(|o| o.slides.iter().find(|so| so.id == slide.id));
        let roles = own.map(|so| so.roles.as_slice());
        let (slide_title, summary_md) = write::slide_summary_markdown(slide, roles);

        let chapter_title = match slide_title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => format!("{slide_no}. {t}"),
            None => format!("Slide {slide_no}"),
        };
        md.push_str(&format!("# {chapter_title}\n\n"));

        if thumb_set.contains_key(&slide_no) {
            md.push_str(&format!("{THUMB_MARKER_PREFIX}{slide_no}\n\n"));
        }

        if options.include_slide_summary && !summary_md.trim().is_empty() {
            let shifted = shift_markdown_headings(summary_md.trim(), 1);
            md.push_str(&shifted);
            md.push_str("\n\n");
        }

        if let Some(own) = own {
            for block in &own.handouts {
                let body = block.body.trim();
                if body.is_empty() {
                    continue;
                }
                handout_block_count += 1;
                let shifted = shift_markdown_headings(body, 1);
                md.push_str(&shifted);
                md.push_str("\n\n");
            }
        }

        if options.include_notes && !slide.notes.trim().is_empty() {
            md.push_str("## Speaker Notes\n\n");
            for line in slide.notes.trim().lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    md.push_str(">\n");
                } else {
                    md.push_str(&format!("> {trimmed}\n"));
                }
            }
            md.push('\n');
        }

        if md.len() > MAX_HANDOUT_MARKDOWN_BYTES {
            return Err(Error::new(format!(
                "配布資料の Markdown サイズが上限 ({MAX_HANDOUT_MARKDOWN_BYTES} bytes) を超えています"
            )));
        }
    }

    Ok(ComposedHandout {
        title: doc_title,
        author: fm_author,
        markdown: md,
        slide_count: indices.len(),
        handout_block_count,
        heading_color,
        heading_font,
        body_font,
    })
}

/// Shift ATX heading levels (`#`..`######`) in `markdown` down by `delta` levels (clamped at 6),
/// leaving lines inside fenced code blocks untouched.
pub(crate) fn shift_markdown_headings(markdown: &str, delta: u8) -> String {
    if delta == 0 {
        return markdown.to_string();
    }
    let mut out = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for raw_line in markdown.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if let Some((c, n)) = fence {
            if parse::fence_close(line, c, n) {
                fence = None;
            }
            out.push(line.to_string());
            continue;
        }
        if let Some(f) = parse::fence_open(line) {
            fence = Some(f);
            out.push(line.to_string());
            continue;
        }
        if let Some(level) = parse::atx_level(line) {
            let trimmed = line.trim_start();
            let rest = &trimmed[usize::from(level)..];
            let new_level = (level.saturating_add(delta)).min(6);
            out.push(format!("{}{}", "#".repeat(usize::from(new_level)), rest));
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

fn yaml_quote(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ");
    format!("\"{escaped}\"")
}

fn resolve_heading_color(
    presentation: &Presentation,
    origin: Option<&ibis_doc_model::marp::MarpOrigin>,
    brand: Option<&BrandSpec>,
) -> Option<Rgb> {
    if let Some(c) = brand.and_then(|b| b.heading.or(b.primary)) {
        return Some(c);
    }
    let find_slot = |colors: &[(String, Rgb)], slot: &str| -> Option<Rgb> {
        colors.iter().find(|(k, _)| k == slot).map(|(_, c)| *c)
    };
    if !presentation.theme_colors.is_empty()
        && let Some(c) = find_slot(&presentation.theme_colors, "dk2")
            .or_else(|| find_slot(&presentation.theme_colors, "accent1"))
    {
        return Some(c);
    }
    if let Some(theme) = origin.and_then(|o| themes::theme(&o.theme)) {
        return find_slot(&theme.colors, "dk2").or_else(|| find_slot(&theme.colors, "accent1"));
    }
    None
}

fn apply_handout_styles(doc: &mut FlowDocument, composed: &ComposedHandout) {
    let mut styles = (*doc.styles).clone();
    // Apply theme/brand colour & heading font onto Title and Heading1..Heading6.
    for (id, style) in &mut styles.styles {
        let is_heading = matches!(
            id.as_str(),
            "Title" | "Heading1" | "Heading2" | "Heading3" | "Heading4" | "Heading5" | "Heading6"
        );
        if is_heading {
            if let Some(color) = composed.heading_color {
                style.run.color = Some(color);
            }
            if let Some(font) = &composed.heading_font {
                style.run.font = Some(font.clone());
                style.run.east_asian_font = Some(font.clone());
            }
        }
    }
    // Ensure a dedicated `Title` paragraph style exists for the cover header (distinct from Heading1).
    if !styles.styles.contains_key("Title") {
        let default_p = styles.default_paragraph.clone();
        styles.styles.insert(
            "Title".to_string(),
            FlowStyle {
                name: "Title".to_string(),
                kind: StyleKind::Paragraph,
                based_on: default_p.clone(),
                next: default_p,
                quick: true,
                ui_priority: Some(10),
                auto_update: false,
                conditional: Vec::new(),
                num_id: None,
                para: ParaFormat {
                    after: Some(6 * EMU_PER_PT),
                    keep_next: Some(true),
                    ..ParaFormat::default()
                },
                run: RunFormat {
                    size: Some(2200),
                    cs_size: Some(2200),
                    bold: Some(true),
                    color: composed.heading_color,
                    font: composed.heading_font.clone(),
                    east_asian_font: composed.heading_font.clone(),
                    ..RunFormat::default()
                },
            },
        );
    }
    doc.styles = Arc::new(styles);
}

fn prepend_document_header(doc: &mut FlowDocument, composed: &ComposedHandout) {
    let mut header_blocks = Vec::new();
    let mut next_id = doc.new_id().max(1);

    let mut title_p = FlowParagraph {
        id: next_id,
        style: Some("Title".to_string()),
        runs: vec![FlowRun::new(FlowRunKind::Text(composed.title.clone()), FlowRunStyle::default())],
        ..FlowParagraph::default()
    };
    title_p.resolve(&doc.styles);
    title_p.normalize();
    header_blocks.push(Block::Paragraph(title_p));
    next_id += 1;

    if let Some(author) = &composed.author {
        let mut author_fmt = RunFormat {
            size: Some(1050),
            cs_size: Some(1050),
            color: Some(Rgb(0x555555)),
            ..RunFormat::default()
        };
        if let Some(font) = &composed.body_font {
            author_fmt.font = Some(font.clone());
            author_fmt.east_asian_font = Some(font.clone());
        }
        let mut author_p = FlowParagraph {
            id: next_id,
            style: Some("Normal".to_string()),
            direct: ParaFormat {
                after: Some(12 * EMU_PER_PT),
                ..ParaFormat::default()
            },
            runs: vec![FlowRun {
                kind: FlowRunKind::Text(author.clone()),
                style: FlowRunStyle::default(),
                format: author_fmt,
                char_style: None,
                link: None,
                revision: None,
                show_field_code: false,
                field_locked: false,
                control: None,
            }],
            ..FlowParagraph::default()
        };
        author_p.resolve(&doc.styles);
        author_p.normalize();
        header_blocks.push(Block::Paragraph(author_p));
    }

    header_blocks.append(&mut doc.body);
    doc.body = header_blocks;
}

fn inject_thumbnails(doc: &mut FlowDocument, media: &mut Vec<Media>, thumbnails: &[(usize, Vec<u8>)]) {
    let thumb_map: HashMap<usize, &[u8]> = thumbnails.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let mut next_media_id = media.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;
    for block in &mut doc.body {
        let Block::Paragraph(p) = block else { continue };
        let text: String = p
            .runs
            .iter()
            .filter_map(|r| match &r.kind {
                FlowRunKind::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        let Some(rest) = text.trim().strip_prefix(THUMB_MARKER_PREFIX) else { continue };
        let Ok(slide_no) = rest.parse::<usize>() else { continue };
        let Some(png) = thumb_map.get(&slide_no) else { continue };
        let (w_px, h_px) = crate::markdown::infer_image_dimensions_px(png, MediaFormat::Png).unwrap_or((1280, 720));
        let width_emu = THUMBNAIL_WIDTH_EMU;
        let height_emu = ((width_emu as f64) * (f64::from(h_px) / f64::from(w_px.max(1)))).round() as i64;
        let media_id = MediaId(next_media_id);
        next_media_id += 1;
        media.push(Media {
            id: media_id,
            format: MediaFormat::Png,
            data: (*png).to_vec().into(),
        });
        let mut look = PictureLook::default();
        look.alt_text.description = format!("Slide {slide_no}");
        p.direct.align = Some(FlowAlign::Center);
        p.direct.before = Some(4 * EMU_PER_PT);
        p.direct.after = Some(8 * EMU_PER_PT);
        p.runs = vec![FlowRun {
            kind: FlowRunKind::Picture {
                media: media_id,
                size: EmuSize::new(width_emu, height_emu.max(EMU_PER_PT * 20)),
                look,
            },
            style: FlowRunStyle::default(),
            format: RunFormat::default(),
            char_style: None,
            link: None,
            revision: None,
            show_field_code: false,
            field_locked: false,
            control: None,
        }];
    }
}

fn resolve_doc_blocks(blocks: &mut [Block], styles: &FlowStyles, depth: usize) {
    if depth >= MAX_DOC_BLOCK_DEPTH {
        return;
    }
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                p.resolve(styles);
                p.normalize();
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        resolve_doc_blocks(&mut cell.blocks, styles, depth + 1);
                    }
                }
            }
        }
    }
}
