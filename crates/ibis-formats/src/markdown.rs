// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Rich Markdown (`.md`) native reader, writer, and `.docx` converter for `ibisOffice`.
//!
//! Supports:
//! - YAML Frontmatter (`--- ... ---`): document properties (`title`, `subtitle`, `author`, `keywords`, `description`, `company`),
//!   page setup (`size`/`paper`, `orientation`, `margins`, `columns`, `column_separator`, `direction`),
//!   typography (`font`, `east_asian_font`, `font_size`, `style_set`, `paragraph_spacing`),
//!   header & footer (`header`, `footer` with `{page}` and `{filename}` fields),
//!   `watermark`, `page_color`, `line_numbers`, and `track_changes`.
//! - Block elements:
//!   - ATX headings (`#` .. `######`) with optional attribute blocks `{#anchor align=center}`
//!   - Paragraphs with optional `{align=left|center|right|justify|distribute}`
//!   - Blockquotes (`> ...`) and GitHub Alerts (`> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`)
//!   - Bullet lists (`- `, `* `, `+ `) and ordered lists (`1. `) with nested levels (`0..8`)
//!   - Task lists (`- [ ] `, `- [x] `) mapped to `FlowRunKind::CheckBox`
//!   - Fenced code blocks (` ```lang ... ``` `) with monospace styling, shading, and border
//!   - Display math (`$$ ... $$` and ` ```math ` / ` ```latex `) via `ibis_doc_model::latex::parse_latex`
//!   - Native Office charts (` ```chart `) with `type`, `title`, `width`, `height`, and CSV or YAML series data
//!   - GFM Pipe tables (`| ... |`) with column alignment (`:---`, `:---:`, `---:`), header shading, and inline formatting
//!   - Page breaks (`\newpage`, `::: pagebreak`, `<!-- pagebreak -->`), column breaks (`\columnbreak`, `::: columnbreak`),
//!     horizontal rules (`---`, `***`), Table of Contents (`[[toc]]`, `::: toc`), and Footnote definitions (`[^id]: ...`)
//! - Inline elements:
//!   - `**bold**`, `*italic*`, `***bold italic***`, `~~strikethrough~~`, `++underline++`, `==highlight==`, `^superscript^`, `~subscript~`, `` `code` ``
//!   - Inline math `$...$`
//!   - Links `[text](url)` and `[text](#bookmark)`
//!   - Footnote references `[^id]`
//!   - Japanese Ruby `{漢字|かんじ}` and `｜漢字《かんじ》`
//!   - Tate-chu-yoko `[25]{.tcy}` and Emphasis marks `《《強調》》` / `[強調]{.em}`
//!   - CriticMarkup Tracked Changes & Comments: `{++insert++}`, `{--delete--}`, `{~~old~>new~~}`, `{>>author: comment<<}`
//!   - Inline Data URI images `![alt](data:image/png;base64,...){width=... height=...}`

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ibis_doc_model::latex::parse_latex;
use ibis_doc_model::{
    Block, BorderStyle, CellDirection, Chart, ChartGroup, ChartText, ChartTitle, ChartType,
    Comment, DocProperties, EmphasisMark, Emu, EmuRect, EmuSize, ExternalResourceRef, Fill, FlowAlign, FlowBorder,
    FlowCell, FlowDocument, FlowParagraph, FlowPos, FlowRow, FlowRun, FlowRunKind, FlowRunStyle,
    FlowStyle, FlowStyles, FlowTable, Grouping, LineHeight, LineNumberRestart, LineNumbers, Link,
    ListRef, Media, MediaFormat, MediaId, Note, Number, PageSetup, ParaFormat, ParagraphSpacingPreset,
    PictureLook, Presentation, Revision, RevisionKind, Rgb, RowHeight, RunFormat,
    Series, ShapeId, ShapeKind, StyleKind, StyleSetPreset, TableLook, TableStyleRef,
    VerticalMerge, VerticalPosition, Watermark,
};

use crate::save::pptx_new_chart::NewChartKind;
use crate::{Error, Opened, SaveOptions};

const EMU_PER_PT: i64 = 12_700;
const EMU_PER_INCH: i64 = 914_400;
const EMU_PER_MM: f64 = 36_000.0;
const DEFAULT_CHART_SIZE: EmuSize = EmuSize::new(5_486_400, 3_200_400);

/// Returns `true` when `data` looks like a UTF-8 Markdown document rather than a binary archive or plain CSV.
pub fn is_markdown(data: &[u8]) -> bool {
    if data.starts_with(b"PK\x03\x04") || data.starts_with(b"\xD0\xCF\x11\xE0") || data.starts_with(b"%PDF-") {
        return false;
    }
    if data.contains(&0) {
        return false;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return false;
    }

    // Check YAML frontmatter at top of file.
    if let Some(after_open) = trimmed.strip_prefix("---\n").or_else(|| trimmed.strip_prefix("---\r\n")) {
        if let Some((fm, _rest)) = split_frontmatter_body(after_open) {
            if fm.lines().any(|l| {
                let l = l.trim();
                !l.is_empty()
                    && !l.starts_with('#')
                    && l.split_once(':').is_some_and(|(k, _)| {
                        !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    })
            }) {
                return true;
            }
        }
    }

    // Text of a table (a CSV or a TSV: the same number of commas, or of tabs, in each of its lines) is no Markdown for the markers a cell may start with: a bullet (`- note`, `+81-90-...`, `* x`), a
    // quotation or a number and a point. Only what a table does not have (headings, fences, pipes, emphasis, links) says Markdown then.
    let tabular = looks_tabular(trimmed);
    for line in trimmed.lines().take(200) {
        let l = line.trim_start();
        let weak = l.starts_with("- ") || l.starts_with("* ") || l.starts_with("+ ") || l.starts_with("> ") || l == ">" || is_ordered_list_line(l);
        if tabular && weak {
            continue;
        }
        if let Some(rest) = l.strip_prefix('#') {
            let hashes = 1 + rest.chars().take_while(|&c| c == '#').count();
            if hashes <= 6 && rest[hashes - 1..].starts_with(' ') {
                return true;
            }
        }
        if l.starts_with("```")
            || l.starts_with("> ")
            || l == ">"
            || l.starts_with("- [ ] ")
            || l.starts_with("- [x] ")
            || l.starts_with("- [X] ")
            || l.starts_with("- ")
            || l.starts_with("* ")
            || l.starts_with("+ ")
            || l.starts_with(":::")
            || l.starts_with("[^")
            || l == "\\newpage"
            || l == "\\columnbreak"
            || l == "[[toc]]"
            || l.starts_with("$$")
            || is_horizontal_rule(l)
            || is_ordered_list_line(l)
        {
            return true;
        }
        if l.starts_with('|') && l.ends_with('|') && l.len() >= 3 {
            return true;
        }
        if l.contains("**")
            || l.contains("](")
            || l.contains("~~")
            || l.contains("==")
            || l.contains("{++")
            || l.contains("{--")
            || l.contains("{~~")
            || l.contains("{>>")
            || l.contains("[^")
            || has_inline_code_pair(l)
        {
            return true;
        }
    }

    false
}

/// Whether the first lines have the same number (one or more) of commas, or of tabs: the lines of a CSV or a TSV.
fn looks_tabular(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    if lines.len() < 2 {
        return false;
    }
    [',', '\t'].iter().any(|d| {
        let n = lines[0].matches(*d).count();
        n >= 1 && lines.iter().all(|l| l.matches(*d).count() == n)
    })
}

fn is_ordered_list_line(l: &str) -> bool {
    let digits = l.bytes().take_while(|b| b.is_ascii_digit()).count();
    (1..=4).contains(&digits) && l.as_bytes().get(digits) == Some(&b'.') && l.as_bytes().get(digits + 1) == Some(&b' ')
}

fn has_inline_code_pair(l: &str) -> bool {
    if let Some(first) = l.find('`') {
        let rest = &l[first + 1..];
        rest.contains('`')
    } else {
        false
    }
}

/// Whether the text between the two lines of dashes of a front matter is YAML (at least one line, and each a comment, an indented line, a list item or `key:`).
fn looks_like_yaml(text: &str) -> bool {
    let mut any = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        any = true;
        let first = line.chars().next().unwrap_or(' ');
        let key_value = line.find(':').is_some_and(|colon| colon > 0 && line[colon + 1..].chars().next().is_none_or(|c| c == ' ' || c == '\t'));
        if !(first == '#' || first == ' ' || first == '\t' || line.starts_with("- ") || key_value) {
            return false;
        }
    }
    any
}

fn split_frontmatter_body(after_open: &str) -> Option<(&str, &str)> {
    let mut offset = 0;
    for line in after_open.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" || trimmed == "..." {
            let fm = &after_open[..offset];
            let rest = &after_open[offset + line.len()..];
            // Front matter is YAML: a key and a colon, a list item, a comment or an indented line. Other text between two lines of dashes
            // is a thematic break, a heading and a rule (CommonMark), and an empty pair of rules is two rules.
            return looks_like_yaml(fm).then_some((fm, rest));
        }
        offset += line.len();
    }
    None
}

/// Read a Markdown document into a [`Presentation`] whose `flow` is the rich [`FlowDocument`].
pub fn read_markdown(data: &[u8]) -> Result<Presentation, Error> {
    Ok(open_markdown(data.to_vec())?.presentation)
}

/// Open a Markdown file as every way of opening one does: a Marp deck (`marp::is_marp`, GitHub #404) as a presentation, any other as a document
/// ([`open_markdown_with_base_dir`]). Its pictures are read from `base_dir`.
pub fn open_markdown_file(data: Vec<u8>, base_dir: Option<&std::path::Path>) -> Result<Opened, Error> {
    open_markdown_file_for_locale(data, base_dir, "ja")
}

/// As [`open_markdown_file`], with the non-Marp document base tailored to UI `locale` (#434).
pub fn open_markdown_file_for_locale(data: Vec<u8>, base_dir: Option<&std::path::Path>, locale: &str) -> Result<Opened, Error> {
    if crate::marp::is_marp(&data) {
        return crate::marp::open(&data, base_dir);
    }
    // The file as it is, for the source pane and a save that writes it back unchanged (K0282). Only a Markdown file keeps it: what other
    // formats make into Markdown to open (DICOM, FHIR, EPUB, Lawtext...) goes through `open_markdown` and has no Markdown file behind it.
    let raw = std::str::from_utf8(&data).ok().map(str::to_owned);
    let mut opened = open_markdown_with_base_dir_for_locale(data, base_dir, locale)?;
    if let Some(raw) = raw {
        opened.source.set_raw_markdown(raw);
    }
    crate::apply_pageless_default_view(&mut opened);
    Ok(opened)
}

/// Open a Markdown document with a `.docx`-backed [`crate::Source`] so it can be edited and saved
/// either back to `.md` or directly to `.docx` (preserving native charts, math, tables, footnotes, comments, and page setup).
pub fn open_markdown(data: Vec<u8>) -> Result<Opened, Error> {
    open_markdown_with_base_dir_for_locale(data, None, "ja")
}

/// As [`open_markdown`], with the blank document base tailored to UI `locale` (#434).
pub fn open_markdown_for_locale(data: Vec<u8>, locale: &str) -> Result<Opened, Error> {
    open_markdown_with_base_dir_for_locale(data, None, locale)
}

/// Open a Markdown document resolving relative image paths against `base_dir` (when provided).
pub fn open_markdown_with_base_dir(data: Vec<u8>, base_dir: Option<&std::path::Path>) -> Result<Opened, Error> {
    open_markdown_with_base_dir_for_locale(data, base_dir, "ja")
}

/// Open a Markdown document resolving relative image paths against `base_dir`, using the blank
/// document base for UI `locale` (#434).
pub fn open_markdown_with_base_dir_for_locale(data: Vec<u8>, base_dir: Option<&std::path::Path>, locale: &str) -> Result<Opened, Error> {
    let text = std::str::from_utf8(&data).map_err(|_| Error::new("Markdown ファイルが UTF-8 ではありません"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut opened = crate::save::open_blank_for_import(crate::blank::blank_markdown_file_for_locale(locale)?)?;
    let baseline_pres = opened.presentation.clone();
    let mut doc = (**opened
        .presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("白紙文書を開けません"))?)
    .clone();

    let mut media_list: Vec<Media> = opened.presentation.media.clone();
    let mut external_resources: Vec<ExternalResourceRef> = Vec::new();
    parse_markdown_into(
        text,
        &mut doc,
        &mut media_list,
        &mut external_resources,
        Some(&opened.source),
        Some(&baseline_pres),
        base_dir,
    )?;

    let page_size = doc.page.size;
    let document = Arc::new(doc);
    opened.presentation.media = media_list;
    opened.presentation.external_resources = external_resources;
    opened.presentation.slide_size = page_size;
    if let Some(slide) = opened.presentation.slides.first_mut() {
        if let Some(shape) = slide.shapes.first_mut() {
            shape.frame = EmuRect::new(0, 0, page_size.width, page_size.height);
            shape.kind = ShapeKind::Page {
                document: document.clone(),
                index: 0,
            };
        }
    }
    opened.presentation.flow = Some(document);
    Ok(opened)
}

/// Parse a Markdown text fragment into [`Block`]s using `doc`'s styles/numbering (e.g. for clipboard paste).
pub fn parse_markdown_fragment_blocks(
    text: &str,
    doc: &mut FlowDocument,
    media: &mut Vec<Media>,
) -> Result<Vec<Block>, Error> {
    let existing_callouts = callout::decode_callout_metas(doc);
    let next_callout_id = existing_callouts.keys().copied().max().unwrap_or(0) + 1;
    let callout_defs = callout::get_custom_text_prop(doc, callout::FRONTMATTER_CUSTOM_PROP)
        .map(callout::parse_x_ibis_blocks)
        .unwrap_or_default();
    let mut ctx = ParseContext {
        next_id: doc.new_id().max(10),
        next_shape_id: doc.new_shape_id().max(10),
        next_media_id: media.iter().map(|m| m.id.0).max().unwrap_or(0) + 1,
        next_comment_id: doc.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1,
        next_callout_id,
        styles: (*doc.styles).clone(),
        bullet_num_id: None,
        ordered_num_id: None,
        footnote_ids: HashMap::new(),
        footnote_order: Vec::new(),
        comments: Vec::new(),
        callout_defs,
        callouts: Vec::new(),
        media,
        external_resources: None,
        source: None,
        baseline_pres: None,
        base_dir: None,
    };
    let mut footnote_defs: HashMap<String, String> = HashMap::new();
    let mut blocks = parse_blocks(text, &mut ctx, &mut footnote_defs)?;
    if !ctx.callouts.is_empty() {
        let mut all_callouts: Vec<callout::CalloutMeta> = existing_callouts.into_values().collect();
        all_callouts.extend(ctx.callouts);
        all_callouts.sort_by_key(|m| m.id);
        callout::set_custom_text_prop(
            doc,
            callout::CALLOUTS_CUSTOM_PROP,
            callout::encode_callout_metas(&all_callouts),
        );
    }
    doc.styles = Arc::new(ctx.styles);
    resolve_all_blocks(&mut blocks, &doc.styles);
    Ok(blocks)
}

/// Export a slice of [`Block`]s (such as a selection) to Markdown without YAML frontmatter.
pub fn export_blocks_to_markdown(
    blocks: &[Block],
    doc: &FlowDocument,
    media: &[Media],
) -> String {
    let mut out = String::new();
    let comments_by_id: HashMap<u32, &Comment> = doc.comments.iter().map(|c| (c.id, c)).collect();
    let callout_map = callout::decode_callout_metas(doc);
    reset_list_state();
    serialize_body_blocks(blocks, doc, media, &comments_by_id, &callout_map, &mut out, false, None, 0);
    out.trim_end().to_string()
}

/// Convert Markdown bytes directly into a `.docx` file's bytes.
pub fn import_markdown_to_docx_bytes(data: &[u8]) -> Result<Vec<u8>, Error> {
    let opened = open_markdown(data.to_vec())?;
    opened
        .source
        .save(&opened.presentation, SaveOptions::default())
}

/// Export a `.docx` file's bytes to deterministic Rich Markdown.
pub fn export_docx_to_markdown(docx_bytes: &[u8]) -> Result<String, Error> {
    let pres = crate::read_docx(docx_bytes)?;
    export_presentation_to_markdown(&pres)
}

/// Export a [`Presentation`] (with `flow`) to deterministic Rich Markdown.
pub fn export_presentation_to_markdown(presentation: &Presentation) -> Result<String, Error> {
    let flow = presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("ワード文書ではありません"))?;
    Ok(export_markdown(flow, &presentation.media))
}

// ============================================================================
// Parser implementation
// ============================================================================

mod anchors;
mod callout;
mod ext;
mod frontmatter;
mod guard;
mod hidden;
mod html;
pub use html::IMG_FALLBACK_COLOR;
mod migrate;

/// Fetch an external HTTP(S) image referenced by a Markdown `<img src="https://...">` using the shared
/// `eml_fetch` safety pipeline (SSRF protection, per-hop redirect validation, size/MIME/pixel-limit guards; K0188 R5-6 / T12).
pub fn fetch_markdown_external_image_with_transport(
    url: &str,
    limits: crate::eml_fetch::FetchLimits,
    transport: &dyn crate::eml_fetch::HttpHopTransport,
) -> Result<crate::eml_fetch::FetchedImage, String> {
    let normalized = html::normalize_external_img_url(url)
        .ok_or_else(|| format!("unsupported external image URL scheme: {url}"))?;
    crate::eml_fetch::fetch_external_image_with_transport(&normalized, limits, transport)
}

pub use migrate::{
    ExportedAsset, MarkdownCompareOptions, StructuredMarkdownOptions, StructuredMarkdownOutput,
    TrackChangesMode, compare_markdown_to_docx, export_structured_markdown,
};

/// The HTML of a Markdown text with whitespace outside `<pre>` made one space: what the CommonMark guard and the CommonMark test compare.
#[doc(hidden)]
pub fn normalised_html(markdown: &str) -> String {
    guard::normalised_html(markdown)
}

struct ParseContext<'a> {
    next_id: u32,
    next_shape_id: u64,
    next_media_id: u64,
    next_comment_id: u32,
    next_callout_id: u32,
    styles: FlowStyles,
    bullet_num_id: Option<u32>,
    ordered_num_id: Option<u32>,
    footnote_ids: HashMap<String, u32>,
    footnote_order: Vec<(String, u32)>,
    comments: Vec<Comment>,
    callout_defs: HashMap<String, callout::CalloutDef>,
    callouts: Vec<callout::CalloutMeta>,
    media: &'a mut Vec<Media>,
    external_resources: Option<&'a mut Vec<ExternalResourceRef>>,
    source: Option<&'a crate::Source>,
    baseline_pres: Option<&'a Presentation>,
    base_dir: Option<&'a std::path::Path>,
}

impl<'a> ParseContext<'a> {
    fn fresh_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn fresh_shape_id(&mut self) -> ShapeId {
        let id = self.next_shape_id;
        self.next_shape_id += 1;
        ShapeId(id)
    }

    fn fresh_media_id(&mut self) -> MediaId {
        let id = self.next_media_id;
        self.next_media_id += 1;
        MediaId(id)
    }

    fn fresh_comment_id(&mut self) -> u32 {
        let id = self.next_comment_id;
        self.next_comment_id += 1;
        id
    }

    fn fresh_callout_id(&mut self) -> u32 {
        let id = self.next_callout_id;
        self.next_callout_id += 1;
        id
    }

    fn ensure_callout_body_style(&mut self, tone: callout::CalloutTone, depth: u8, list_level: Option<u8>) -> String {
        let id = callout::body_style_id(tone, depth, list_level);
        if !self.styles.styles.contains_key(&id) {
            let list_indent = list_level.map_or(0, |lvl| (lvl as i64 + 1) * 18 * EMU_PER_PT);
            let para = ParaFormat {
                left: Some(14 * EMU_PER_PT * depth as i64 + list_indent),
                before: Some(4 * EMU_PER_PT),
                after: Some(4 * EMU_PER_PT),
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            };
            let style = callout::make_callout_style(
                format!("Markdown Callout Body {} D{}", tone.slug(), depth),
                self.styles.default_paragraph.clone(),
                None,
                para,
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_title_style(&mut self, tone: callout::CalloutTone, depth: u8, list_level: Option<u8>) -> String {
        let body_id = self.ensure_callout_body_style(tone, depth, list_level);
        let id = callout::title_style_id(tone, depth, list_level);
        if !self.styles.styles.contains_key(&id) {
            let list_indent = list_level.map_or(0, |lvl| (lvl as i64 + 1) * 18 * EMU_PER_PT);
            let para = ParaFormat {
                left: Some(14 * EMU_PER_PT * depth as i64 + list_indent),
                before: Some(4 * EMU_PER_PT),
                after: Some(4 * EMU_PER_PT),
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            };
            let run = RunFormat {
                bold: Some(true),
                color: Some(tone.accent()),
                ..RunFormat::default()
            };
            let style = callout::make_callout_style(
                format!("Markdown Callout Title {} D{}", tone.slug(), depth),
                self.styles.default_paragraph.clone(),
                Some(body_id),
                para,
                run,
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_list_style(&mut self, tone: callout::CalloutTone, depth: u8, loose: bool, list_level: Option<u8>) -> String {
        let id = callout::list_style_id(tone, depth, loose, list_level);
        if !self.styles.styles.contains_key(&id) {
            let list_indent = list_level.map_or(0, |lvl| (lvl as i64 + 1) * 18 * EMU_PER_PT);
            let para = ParaFormat {
                left: Some(14 * EMU_PER_PT * depth as i64 + list_indent),
                contextual_spacing: (!loose).then_some(true),
                after: loose.then_some(LOOSE_SPACE_AFTER),
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            };
            let style = callout::make_callout_style(
                format!("Markdown Callout List {}{} D{}", tone.slug(), if loose { " Loose" } else { "" }, depth),
                self.styles.default_paragraph.clone(),
                None,
                para,
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_heading_style(&mut self, heading_level: u8, tone: callout::CalloutTone, depth: u8, list_level: Option<u8>) -> String {
        let base_heading = self.ensure_heading_style(heading_level);
        let id = callout::heading_style_id(heading_level, tone, depth, list_level);
        if !self.styles.styles.contains_key(&id) {
            let list_indent = list_level.map_or(0, |lvl| (lvl as i64 + 1) * 18 * EMU_PER_PT);
            let para = ParaFormat {
                left: Some(14 * EMU_PER_PT * depth as i64 + list_indent),
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            };
            let style = callout::make_callout_style(
                format!("Markdown Callout H{} {} D{}", heading_level, tone.slug(), depth),
                Some(base_heading),
                Some(self.ensure_callout_body_style(tone, depth, list_level)),
                para,
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_code_style(&mut self, depth: u8) -> String {
        let id = callout::code_style_id(depth);
        if !self.styles.styles.contains_key(&id) {
            let style = callout::make_callout_style(
                format!("Markdown Callout Code D{depth}"),
                self.styles.default_paragraph.clone(),
                None,
                ParaFormat::default(),
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_quote_style(&mut self, depth: u8) -> String {
        let id = callout::quote_style_id(depth);
        if !self.styles.styles.contains_key(&id) {
            let style = callout::make_callout_style(
                format!("Markdown Callout Quote D{depth}"),
                self.styles.default_paragraph.clone(),
                None,
                ParaFormat::default(),
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_table_cell_style(&mut self, depth: u8) -> String {
        let base = self.ensure_table_cell_style();
        let id = callout::table_cell_style_id(depth);
        if !self.styles.styles.contains_key(&id) {
            let style = callout::make_callout_style(
                format!("Markdown Callout Table Cell D{depth}"),
                Some(base),
                None,
                ParaFormat { before: Some(0), after: Some(0), ..ParaFormat::default() },
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_table_header_cell_style(&mut self, depth: u8) -> String {
        let base = self.ensure_callout_table_cell_style(depth);
        let id = callout::table_header_cell_style_id(depth);
        if !self.styles.styles.contains_key(&id) {
            let style = callout::make_callout_style(
                format!("Markdown Callout Table Header Cell D{depth}"),
                Some(base),
                None,
                ParaFormat { before: Some(0), after: Some(0), ..ParaFormat::default() },
                RunFormat { bold: Some(true), ..RunFormat::default() },
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_callout_list_continue_style(&mut self, tone: callout::CalloutTone, depth: u8, inner_level: u8, loose: bool, list_level: Option<u8>) -> String {
        let id = callout::list_continue_style_id(tone, depth, inner_level, loose);
        if !self.styles.styles.contains_key(&id) {
            let list_indent = list_level.map_or(0, |lvl| (lvl as i64 + 1) * 18 * EMU_PER_PT);
            let para = ParaFormat {
                left: Some(14 * EMU_PER_PT * depth as i64 + list_indent + (inner_level as i64 + 1) * 18 * EMU_PER_PT),
                after: loose.then_some(LOOSE_SPACE_AFTER),
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            };
            let style = callout::make_callout_style(
                format!("Markdown Callout Cont {} {}{} D{}", inner_level, tone.slug(), if loose { " Loose" } else { "" }, depth),
                self.styles.default_paragraph.clone(),
                None,
                para,
                RunFormat::default(),
            );
            self.styles.styles.insert(id.clone(), style);
        }
        id
    }

    fn ensure_heading_style(&mut self, level: u8) -> String {
        let level = level.clamp(1, 6);
        let id = format!("Heading{level}");
        let name = format!("heading {level}");
        if let Some(existing) = self.styles.paragraph_style_named(&name) {
            return existing.to_string();
        }
        if self.styles.styles.contains_key(&id) {
            return id;
        }
        let size_pt = match level {
            1 => 20.0,
            2 => 16.0,
            3 => 13.5,
            4 => 12.0,
            5 => 11.0,
            _ => 10.5,
        };
        let before_pt = match level {
            1 => 14.0,
            2 => 12.0,
            3 => 10.0,
            _ => 6.0,
        };
        let after_pt = match level {
            1 | 2 => 6.0,
            _ => 4.0,
        };
        let size_hp = (size_pt * 100.0) as u32;
        let style = FlowStyle {
            name,
            kind: StyleKind::Paragraph,
            based_on: self.styles.default_paragraph.clone(),
            next: self.styles.default_paragraph.clone(),
            quick: true,
            ui_priority: Some(9),
            auto_update: false,
            conditional: Vec::new(),
            num_id: None,
            para: ParaFormat {
                before: Some((before_pt * EMU_PER_PT as f64) as Emu),
                after: Some((after_pt * EMU_PER_PT as f64) as Emu),
                keep_next: Some(true),
                keep_lines: Some(true),
                ..ParaFormat::default()
            },
            run: RunFormat {
                bold: Some(true),
                size: Some(size_hp),
                cs_size: Some(size_hp),
                ..RunFormat::default()
            },
        };
        self.styles.styles.insert(id.clone(), style);
        id
    }

    /// Table style tagging HTML `<table>` elements so they survive `.docx` reload cleanly (K0188 R5-8 / T38).
    fn ensure_html_table_style(&mut self) -> String {
        const ID: &str = html::HTML_TABLE_STYLE_ID;
        if !self.styles.styles.contains_key(ID) {
            let style = FlowStyle {
                name: "Markdown HTML Table".to_string(),
                kind: StyleKind::Table,
                based_on: Some("TableNormal".to_string()),
                next: None,
                quick: false,
                ui_priority: None,
                auto_update: false,
                conditional: Vec::new(),
                num_id: None,
                para: ParaFormat::default(),
                run: RunFormat::default(),
            };
            self.styles.styles.insert(ID.to_string(), style);
        }
        ID.to_string()
    }

    /// The paragraph style of a block kept as Markdown source (see `guard`): the id of the style, made when it is first needed.
    fn ensure_source_style(&mut self) -> String {
        const ID: &str = SOURCE_STYLE_ID;
        if !self.styles.styles.contains_key(ID) {
            let style = FlowStyle {
                name: SOURCE_STYLE_NAME.to_string(),
                kind: StyleKind::Paragraph,
                based_on: self.styles.default_paragraph.clone(),
                next: self.styles.default_paragraph.clone(),
                quick: false,
                ui_priority: None,
                auto_update: false,
                conditional: Vec::new(),
                num_id: None,
                para: ParaFormat { shading: Some(Some(Rgb(0xF3F4F8))), before: Some(3 * EMU_PER_PT), after: Some(3 * EMU_PER_PT), ..ParaFormat::default() },
                run: RunFormat {
                    font: Some(CODE_FONT.to_string()),
                    h_ansi_font: Some(CODE_FONT.to_string()),
                    east_asian_font: Some("ＭＳ ゴシック".to_string()),
                    size: Some(950),
                    cs_size: Some(950),
                    no_proof: Some(true),
                    ..RunFormat::default()
                },
            };
            self.styles.styles.insert(ID.to_string(), style);
        }
        ID.to_string()
    }

    /// A paragraph style of this reader's own, based on Normal with `para` over it: made when first needed. Not among the quick styles.
    fn ensure_own_paragraph_style(&mut self, id: &str, name: &str, para: ParaFormat) -> String {
        if !self.styles.styles.contains_key(id) {
            let style = FlowStyle {
                name: name.to_string(),
                kind: StyleKind::Paragraph,
                based_on: self.styles.default_paragraph.clone(),
                next: None,
                quick: false,
                ui_priority: Some(99),
                auto_update: false,
                conditional: Vec::new(),
                num_id: None,
                para,
                run: RunFormat::default(),
            };
            self.styles.styles.insert(id.to_string(), style);
        }
        id.to_string()
    }

    /// The style of an item of a tight list (no blank lines between its items), `Markdown List Item` (K0272 D3): Normal's space before and after around the
    /// list, none between its items (`w:contextualSpacing`).
    fn ensure_tight_list_item_style(&mut self) -> String {
        self.ensure_own_paragraph_style(ibis_doc_model::flow::MARKDOWN_LIST_ITEM_STYLE, "Markdown List Item", ParaFormat { contextual_spacing: Some(true), ..ParaFormat::default() })
    }

    /// The style of the paragraphs in the cells of a table (`Markdown Table Cell`, K0272 D2): Normal without its space before and after, so that a row is no
    /// taller for it. A form template's own spacing (`<!-- docx-p:... -->`) is a value of the paragraph and stands over the style.
    pub(crate) fn ensure_table_cell_style(&mut self) -> String {
        self.ensure_own_paragraph_style(ibis_doc_model::flow::MARKDOWN_TABLE_CELL_STYLE, "Markdown Table Cell", ParaFormat { before: Some(0), after: Some(0), ..ParaFormat::default() })
    }

    /// The style of a list item of a loose list (blank lines between its items), `Markdown Loose Item`: made when first needed. The style (not a
    /// value of the paragraph) says where a paragraph comes from, so that a Word document with the same space after its paragraphs is read as it was.
    fn ensure_loose_item_style(&mut self) -> String {
        self.ensure_own_paragraph_style("MarkdownLooseItem", LOOSE_ITEM_STYLE_NAME, ParaFormat { after: Some(LOOSE_SPACE_AFTER), ..ParaFormat::default() })
    }

    /// The paragraph style of what goes on under a list item of `level` (Word's `List Continue`, `List Continue 2`...): made when first needed.
    /// `loose`: the style of what is under an item of a loose list (`List Continue Loose`, `List Continue 2 Loose`...).
    fn ensure_list_continue_style(&mut self, level: u8, loose: bool) -> String {
        let level = level.min(4);
        let mut id = if level == 0 { "ListContinue".to_string() } else { format!("ListContinue{}", level + 1) };
        let mut name = if level == 0 { LIST_CONTINUE_NAME.to_string() } else { format!("{LIST_CONTINUE_NAME} {}", level + 1) };
        if loose {
            id.push_str("Loose");
            name.push_str(LOOSE_SUFFIX);
        }
        let para = ParaFormat { left: Some((level as i64 + 1) * 18 * EMU_PER_PT), after: loose.then_some(LOOSE_SPACE_AFTER), ..ParaFormat::default() };
        self.ensure_own_paragraph_style(&id, &name, para)
    }

    fn ensure_bullet_list(&mut self) -> u32 {
        if let Some(id) = self.bullet_num_id {
            return id;
        }
        let (numbering, num_id) = self.styles.numbering.with_new_list(true);
        self.styles.numbering = numbering;
        self.bullet_num_id = Some(num_id);
        num_id
    }

    /// A new numbered list that begins at `start` on `level` (a `w:num` with a `w:startOverride`): each list of a Markdown text counts from its own number.
    fn new_ordered_list(&mut self, level: u32, start: u32) -> u32 {
        let base = self.ensure_ordered_list();
        let mut numbering = self.styles.numbering.clone();
        let abstract_id = numbering.nums.get(&base).map_or(0, |n| n.abstract_id);
        let num_id = numbering.nums.keys().max().map_or(1, |m| m + 1);
        let mut start_overrides = std::collections::BTreeMap::new();
        start_overrides.insert(level, start);
        numbering.nums.insert(num_id, ibis_doc_model::flow::ListInstance { abstract_id, start_overrides, level_overrides: Default::default() });
        self.styles.numbering = numbering;
        num_id
    }

    fn ensure_ordered_list(&mut self) -> u32 {
        if let Some(id) = self.ordered_num_id {
            return id;
        }
        let (numbering, num_id) = self.styles.numbering.with_new_list(false);
        self.styles.numbering = numbering;
        self.ordered_num_id = Some(num_id);
        num_id
    }

    fn footnote_id_for(&mut self, label: &str) -> u32 {
        if let Some(&id) = self.footnote_ids.get(label) {
            return id;
        }
        let id = self.footnote_ids.len() as u32 + 1;
        self.footnote_ids.insert(label.to_string(), id);
        self.footnote_order.push((label.to_string(), id));
        id
    }
}

fn parse_markdown_into(
    text: &str,
    doc: &mut FlowDocument,
    media: &mut Vec<Media>,
    external_resources: &mut Vec<ExternalResourceRef>,
    source: Option<&crate::Source>,
    baseline_pres: Option<&Presentation>,
    base_dir: Option<&std::path::Path>,
) -> Result<(), Error> {
    let mut body_text = text;
    let mut frontmatter_text = None;

    let trimmed_start = text.trim_start_matches(['\n', '\r']);
    if let Some(after_open) = trimmed_start
        .strip_prefix("---\n")
        .or_else(|| trimmed_start.strip_prefix("---\r\n"))
    {
        if let Some((fm, rest)) = split_frontmatter_body(after_open) {
            frontmatter_text = Some(fm);
            body_text = rest;
        }
    }

    let mut ctx = ParseContext {
        next_id: doc.new_id().max(10),
        next_shape_id: doc.new_shape_id().max(10),
        next_media_id: media.iter().map(|m| m.id.0).max().unwrap_or(0) + 1,
        next_comment_id: 0,
        next_callout_id: 1,
        styles: (*doc.styles).clone(),
        bullet_num_id: None,
        ordered_num_id: None,
        footnote_ids: HashMap::new(),
        footnote_order: Vec::new(),
        comments: Vec::new(),
        callout_defs: HashMap::new(),
        callouts: Vec::new(),
        media,
        external_resources: Some(external_resources),
        source,
        baseline_pres,
        base_dir,
    };

    if let Some(fm) = frontmatter_text {
        apply_frontmatter(fm, doc, &mut ctx);
    }

    // Preprocess #421 extended Markdown conventions (fast guard returns Cow::Borrowed on plain CommonMark).
    let preprocessed = ext::preprocess_markdown(body_text, frontmatter_text, base_dir);
    let body_text = preprocessed.as_ref();

    let mut footnote_defs: HashMap<String, String> = HashMap::new();
    // A top-level block the reader cannot write back as it was read is kept as source (see `guard`).
    let guarded = {
        let styles = &ctx.styles;
        let callout_defs = &ctx.callout_defs;
        guard::guard(body_text, base_dir.is_some(), &mut |unit, definitions| {
            // A block the reader cannot read (it panics) is a block it does not keep.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unit_round_trips(unit, definitions, styles, callout_defs))).unwrap_or_else(|_| {
                if std::env::var_os("IBIS_MD_GUARD_TRACE").is_some() {
                    eprintln!("markdown guard: kept as source {:?}, the reader panicked", unit.chars().take(120).collect::<String>());
                }
                false
            })
        })
    };
    let mut blocks = parse_blocks(&guarded.text, &mut ctx, &mut footnote_defs)?;
    if !ctx.callouts.is_empty() {
        callout::set_custom_text_prop(
            doc,
            callout::CALLOUTS_CUSTOM_PROP,
            callout::encode_callout_metas(&ctx.callouts),
        );
    }
    if !guarded.sources.is_empty() {
        let style = ctx.ensure_source_style();
        for block in &mut blocks {
            let Block::Paragraph(p) = block else { continue };
            if let Some(index) = guard::marker_index(&p.text()) {
                if let Some(source) = guarded.sources.get(index) {
                    *p = source_paragraph(source, &style, p.id);
                    if hidden::is_hidden_block(source) {
                        hide_paragraph(p);
                    }
                }
            }
        }
    }

    anchors::assign(&mut blocks);

    let first_existing_para_id = doc.body.iter().find_map(|b| match b {
        Block::Paragraph(p) => Some(p.id),
        _ => None,
    });

    // Also in a text with no table or list, for those made later (`FlowCommand::InsertTable`, `ParaChange::List`).
    ctx.ensure_table_cell_style();
    ctx.ensure_tight_list_item_style();
    doc.styles = Arc::new(ctx.styles.clone());
    doc.body = if blocks.is_empty() {
        let mut p = FlowParagraph {
            id: ctx.fresh_id(),
            style: doc.styles.default_paragraph.clone(),
            ..FlowParagraph::default()
        };
        p.resolve(&doc.styles);
        vec![Block::Paragraph(p)]
    } else {
        blocks
    };
    if let Some(existing_id) = first_existing_para_id {
        if let Some(first_para) = doc.body.iter_mut().find_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        }) {
            first_para.id = existing_id;
        } else {
            let mut p = FlowParagraph {
                id: existing_id,
                style: doc.styles.default_paragraph.clone(),
                ..FlowParagraph::default()
            };
            p.resolve(&doc.styles);
            doc.body.push(Block::Paragraph(p));
        }
    }

    // Build footnotes in order of reference or definition.
    for (label, _def_text) in &footnote_defs {
        let _ = ctx.footnote_id_for(label);
    }
    let order = ctx.footnote_order.clone();
    let mut notes = Vec::new();
    for (label, note_id) in order {
        let content = footnote_defs
            .get(&label)
            .map(String::as_str)
            .unwrap_or(&label);
        let pid = ctx.fresh_id();
        let text_style = ctx
            .styles
            .paragraph_style_named("footnote text")
            .map(str::to_string)
            .or_else(|| ctx.styles.default_paragraph.clone());
        let mark_style = ctx
            .styles
            .styles
            .iter()
            .find(|(_, s)| s.kind == StyleKind::Character && s.name.eq_ignore_ascii_case("footnote reference"))
            .map(|(id, _)| id.clone());
        let superscript = RunFormat {
            position: Some(VerticalPosition::Superscript),
            ..RunFormat::default()
        };
        let mark_format = if mark_style.is_some() {
            RunFormat::default()
        } else {
            superscript
        };
        let mut p = FlowParagraph {
            id: pid,
            style: text_style,
            ..FlowParagraph::default()
        };
        p.runs.push(FlowRun {
            kind: FlowRunKind::NoteMark,
            style: FlowRunStyle::default(),
            format: mark_format,
            char_style: mark_style,
            link: None,
            revision: None,
            show_field_code: false,
            field_locked: false,
            control: None,
        });
        p.runs.push(FlowRun::new(
            FlowRunKind::Text(" ".into()),
            FlowRunStyle::default(),
        ));
        let inline_runs = parse_inlines(content, &mut ctx, &RunFormat::default());
        p.runs.extend(inline_runs);
        p.resolve(&doc.styles);
        rubies_over_their_base(&mut p);
        p.normalize();
        notes.push(Note {
            id: note_id,
            blocks: vec![Block::Paragraph(p)],
            ..Default::default()
        });
    }
    doc.footnotes = notes;

    // Ensure watermark has a header part so saving to .docx succeeds.
    if doc.watermark.is_some() && doc.linked[0] {
        doc.linked[0] = false;
        if doc.header.is_empty() {
            let mut hp = FlowParagraph {
                id: ctx.fresh_id(),
                style: doc
                    .styles
                    .paragraph_style_named("header")
                    .map(str::to_string)
                    .or_else(|| doc.styles.default_paragraph.clone()),
                ..FlowParagraph::default()
            };
            hp.resolve(&doc.styles);
            doc.header.push(Block::Paragraph(hp));
        }
    }

    doc.comments = ctx.comments;

    // Resolve all paragraphs against final styles.
    doc.styles = Arc::new(ctx.styles);
    resolve_all_blocks(&mut doc.body, &doc.styles);
    resolve_all_blocks(&mut doc.header, &doc.styles);
    resolve_all_blocks(&mut doc.footer, &doc.styles);

    // If a `[[toc]]` placeholder was inserted, populate its entries from the document headings.
    populate_toc_blocks(doc);

    Ok(())
}

/// The name (and the start of the names) of the paragraph styles of what goes on under a list item (Word's `List Continue`, `List Continue 2`...).
const LIST_CONTINUE_NAME: &str = "List Continue";

/// The space after a paragraph of a loose list (blank lines between its items), the look of the styles `Markdown Loose Item` and `List Continue ... Loose`.
/// What makes a paragraph one of a loose list is its style, not this value: the writer puts a blank line after the paragraphs of those styles.
const LOOSE_SPACE_AFTER: Emu = 9 * EMU_PER_PT;

/// The name of the style of an item of a loose list, and the end of the names of the styles of what is under such an item.
const LOOSE_ITEM_STYLE_NAME: &str = "Markdown Loose Item";
const LOOSE_SUFFIX: &str = " Loose";

/// Whether a paragraph is an item of a loose list, or goes on under one (by its style).
fn is_loose_paragraph(styles: &FlowStyles, p: &FlowParagraph) -> bool {
    if p.style.as_deref().is_some_and(callout::is_callout_loose_style_id) {
        return true;
    }
    p.style.as_deref().and_then(|id| styles.styles.get(id)).is_some_and(|s| s.name == LOOSE_ITEM_STYLE_NAME || (s.name.starts_with(LIST_CONTINUE_NAME) && s.name.ends_with(LOOSE_SUFFIX)))
}

/// The name of the paragraph style of a block kept as source.
const SOURCE_STYLE_NAME: &str = "Markdown Source";
const SOURCE_STYLE_ID: &str = "MarkdownSource";

/// A paragraph that holds Markdown source as it was written (lines as line breaks), shown in the source style and written back verbatim.
fn source_paragraph(source: &str, style: &str, id: u32) -> FlowParagraph {
    let mut p = FlowParagraph { id, style: Some(style.to_string()), ..FlowParagraph::default() };
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            p.runs.push(FlowRun::new(FlowRunKind::LineBreak, FlowRunStyle::default()));
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !line.is_empty() {
            p.runs.push(FlowRun::new(FlowRunKind::Text(line.to_string()), FlowRunStyle::default()));
        }
    }
    p
}

/// Make the paragraph not drawn (`w:vanish` on its text and its mark; Word's hidden text): a comment or a style element kept as written (K0188).
fn hide_paragraph(p: &mut FlowParagraph) {
    for run in &mut p.runs {
        run.format.hidden = Some(true);
    }
    p.mark_format.hidden = Some(true);
}

/// Whether a top-level block of a CommonMark text comes out of the reader and the writer as the same HTML (the guard's test).
fn unit_round_trips(
    unit: &str,
    definitions: &str,
    styles: &FlowStyles,
    callout_defs: &HashMap<String, callout::CalloutDef>,
) -> bool {
    let mut media = Vec::new();
    let mut ctx = ParseContext {
        next_id: 10,
        next_shape_id: 10,
        next_media_id: 1,
        next_comment_id: 0,
        next_callout_id: 1,
        styles: styles.clone(),
        bullet_num_id: None,
        ordered_num_id: None,
        footnote_ids: HashMap::new(),
        footnote_order: Vec::new(),
        comments: Vec::new(),
        callout_defs: callout_defs.clone(),
        callouts: Vec::new(),
        media: &mut media,
        external_resources: None,
        source: None,
        baseline_pres: None,
        base_dir: None,
    };
    let mut footnote_defs: HashMap<String, String> = HashMap::new();
    let Ok(mut blocks) = parse_blocks(unit, &mut ctx, &mut footnote_defs) else { return false };
    resolve_all_blocks(&mut blocks, &ctx.styles);
    let resolved = Arc::new(ctx.styles.clone());
    let mut doc = FlowDocument::default();
    doc.styles = resolved;
    if !ctx.callouts.is_empty() {
        callout::set_custom_text_prop(
            &mut doc,
            callout::CALLOUTS_CUSTOM_PROP,
            callout::encode_callout_metas(&ctx.callouts),
        );
    }
    let written = export_blocks_to_markdown(&blocks, &doc, &media);
    let same = guard::normalised_html(&format!("{unit}\n\n{definitions}")) == guard::normalised_html(&format!("{written}\n\n{definitions}"));
    if !same && std::env::var_os("IBIS_MD_GUARD_TRACE").is_some() {
        eprintln!("markdown guard: kept as source {unit:?}, the reader wrote {written:?}");
    }
    same
}

// limit-ok: the text nests at most as the tests of limits_nesting.rs show (quotes, lists, emphasis nested 20,000 deep are read in 2 MiB)
fn resolve_all_blocks(blocks: &mut [Block], styles: &FlowStyles) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                p.resolve(styles);
                rubies_over_their_base(p);
                p.normalize();
            }
            Block::Table(t) => {
                t.apply_style(styles);
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        resolve_all_blocks(&mut cell.blocks, styles);
                    }
                }
            }
        }
    }
}

fn populate_toc_blocks(doc: &mut FlowDocument) {
    // Collect headings in body.
    let mut headings: Vec<(u8, String, String)> = Vec::new();
    let mut bm_counter = 1usize;
    for block in &mut doc.body {
        if let Block::Paragraph(p) = block {
            let level = p
                .style
                .as_deref()
                .and_then(|s| s.strip_prefix("Heading").or_else(|| s.strip_prefix("heading ")))
                .and_then(|n| n.trim().parse::<u8>().ok());
            if let Some(lvl) = level.filter(|&l| (1..=3).contains(&l)) {
                let text = anchors::visible_text(p).trim().to_string();
                if !text.is_empty() {
                    let bm = if let Some(existing) = p.bookmarks.first() {
                        existing.clone()
                    } else {
                        let name = format!("_TocMd{bm_counter}");
                        bm_counter += 1;
                        p.bookmarks.push(name.clone());
                        name
                    };
                    headings.push((lvl, text, bm));
                }
            }
        }
    }
    if headings.is_empty() {
        return;
    }

    let mut idx = 0;
    while idx < doc.body.len() {
        let is_toc = matches!(
            &doc.body[idx],
            Block::Paragraph(p) if p.field_start.as_deref().is_some_and(|f| f.trim_start().starts_with("TOC")) && p.runs.is_empty()
        );
        if is_toc {
            let mut entries = Vec::new();
            let mut next_id = doc.new_id();
            for (i, (lvl, title, bm)) in headings.iter().enumerate() {
                let mut p = FlowParagraph {
                    id: next_id,
                    style: doc.styles.default_paragraph.clone(),
                    direct: ParaFormat {
                        left: Some(((lvl.saturating_sub(1) as i64) * 12) * EMU_PER_PT),
                        ..ParaFormat::default()
                    },
                    field_start: (i == 0).then(|| "TOC \\o \"1-3\" \\h \\z \\u".to_string()),
                    field_end: i + 1 == headings.len(),
                    ..FlowParagraph::default()
                };
                next_id += 1;
                let mut run = FlowRun::new(FlowRunKind::Text(title.clone()), FlowRunStyle::default());
                run.link = Some(Link::Anchor(bm.clone()));
                p.runs.push(run);
                p.resolve(&doc.styles);
                entries.push(Block::Paragraph(p));
            }
            let count = entries.len();
            doc.body.splice(idx..idx + 1, entries);
            idx += count;
        } else {
            idx += 1;
        }
    }
}

// ============================================================================
// Frontmatter parsing
// ============================================================================

/// Normalize a short language tag (e.g. `ja`, `en`, `zh`, `ko`, `ar`, `he`) to a BCP 47
/// language-region tag suitable for OOXML `w:lang` and `w:themeFontLang`. Tags that already
/// include a subtag (e.g. `ja-JP`, `en-US`, `zh-TW`) are preserved as written.
fn normalize_bcp47_lang(raw: &str) -> String {
    let trimmed = raw.trim().replace('_', "-");
    if trimmed.contains('-') {
        return trimmed;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "ja" => "ja-JP".to_string(),
        "en" => "en-US".to_string(),
        "zh" => "zh-CN".to_string(),
        "ko" => "ko-KR".to_string(),
        "de" => "de-DE".to_string(),
        "fr" => "fr-FR".to_string(),
        "es" => "es-ES".to_string(),
        "it" => "it-IT".to_string(),
        "pt" => "pt-BR".to_string(),
        "ru" => "ru-RU".to_string(),
        "nl" => "nl-NL".to_string(),
        "tr" => "tr-TR".to_string(),
        "vi" => "vi-VN".to_string(),
        "th" => "th-TH".to_string(),
        "id" => "id-ID".to_string(),
        "hi" => "hi-IN".to_string(),
        "ar" => "ar-SA".to_string(),
        "he" => "he-IL".to_string(),
        _ => trimmed,
    }
}

fn apply_frontmatter(fm: &str, doc: &mut FlowDocument, ctx: &mut ParseContext<'_>) {
    // The text itself is kept: a save writes it back with what was changed (`frontmatter::updated`; #286 R10/R13/R15, K0381).
    let raw_fm = fm.replace("\r\n", "\n");
    let raw_fm = raw_fm.trim_end_matches('\n');
    if !raw_fm.is_empty() {
        callout::set_custom_text_prop(doc, callout::FRONTMATTER_CUSTOM_PROP, raw_fm.to_string());
    }
    ctx.callout_defs = callout::parse_x_ibis_blocks(fm);

    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut current_section: Option<String> = None;

    for raw_line in fm.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw_line.chars().take_while(|&c| c == ' ' || c == '\t').count();
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase().replace('-', "_");
            let val = unquote_yaml(v.trim());
            if indent == 0 {
                if val.is_empty() {
                    current_section = Some(key);
                } else {
                    current_section = None;
                    if let Some(inner) = val.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                        for part in inner.split(',') {
                            if let Some((ik, iv)) = part.split_once(':') {
                                map.insert(
                                    format!("{key}.{}", ik.trim().to_ascii_lowercase().replace('-', "_")),
                                    unquote_yaml(iv.trim()),
                                );
                            }
                        }
                    }
                    map.insert(key, val);
                }
            } else if let Some(sec) = &current_section {
                map.insert(format!("{sec}.{key}"), val);
            }
        }
    }

    // Document properties
    if let Some(v) = map.get("title") {
        doc.properties.title = Some(v.clone());
    }
    if let Some(v) = map.get("subtitle").or_else(|| map.get("subject")) {
        doc.properties.subject = Some(v.clone());
    }
    if let Some(v) = map.get("author").or_else(|| map.get("creator")) {
        doc.properties.creator = Some(v.clone());
    }
    if let Some(v) = map.get("keywords").or_else(|| map.get("tags")) {
        let cleaned = v.trim_start_matches('[').trim_end_matches(']');
        let joined = cleaned
            .split(',')
            .map(|s| unquote_yaml(s.trim()))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        doc.properties.keywords = (!joined.is_empty()).then_some(joined);
    }
    if let Some(v) = map.get("description").or_else(|| map.get("summary")) {
        doc.properties.description = Some(v.clone());
    }
    if let Some(v) = map.get("category") {
        doc.properties.category = Some(v.clone());
    }
    if let Some(v) = map.get("company") {
        doc.properties.company = Some(v.clone());
    }
    if let Some(v) = map.get("lang").or_else(|| map.get("language")).filter(|s| !s.trim().is_empty()) {
        let lang_val = v.trim().to_string();
        doc.properties.language = Some(lang_val.clone());
        let norm = normalize_bcp47_lang(&lang_val);
        let primary = norm.split('-').next().unwrap_or("").to_ascii_lowercase();
        let tfl = doc.theme_font_lang.get_or_insert_with(ibis_doc_model::ThemeFontLang::default);
        if matches!(primary.as_str(), "ja" | "zh" | "ko") {
            tfl.east_asia = Some(norm.clone());
            ctx.styles.defaults_run.lang_east_asia = Some(norm);
        } else if matches!(primary.as_str(), "ar" | "he" | "fa" | "ur") {
            tfl.bidi = Some(norm.clone());
            ctx.styles.defaults_run.lang_bidi = Some(norm);
        } else {
            tfl.val = Some(norm.clone());
            tfl.east_asia = None;
            ctx.styles.defaults_run.lang = Some(norm);
            ctx.styles.defaults_run.lang_east_asia = None;
        }
    }

    // Page size & orientation
    if let Some(size_name) = map
        .get("size")
        .or_else(|| map.get("paper"))
        .or_else(|| map.get("page.size"))
        .or_else(|| map.get("page.paper"))
    {
        if let Some((w, h)) = parse_paper_size(size_name) {
            doc.page.size = EmuSize::new(w, h);
        }
    }
    if let Some(orient) = map
        .get("orientation")
        .or_else(|| map.get("page.orientation"))
    {
        let (w, h) = (
            doc.page.size.width.min(doc.page.size.height),
            doc.page.size.width.max(doc.page.size.height),
        );
        match orient.to_ascii_lowercase().as_str() {
            "landscape" | "横" => doc.page.size = EmuSize::new(h, w),
            "portrait" | "縦" => doc.page.size = EmuSize::new(w, h),
            _ => {}
        }
    }

    // Margins
    if let Some(margin_preset) = map.get("margins").or_else(|| map.get("page.margins")) {
        match margin_preset.to_ascii_lowercase().as_str() {
            "narrow" | "狭い" => {
                let m = (12.7 * EMU_PER_MM).round() as Emu;
                doc.page.top = m;
                doc.page.bottom = m;
                doc.page.left = m;
                doc.page.right = m;
            }
            "wide" | "広い" => {
                doc.page.top = (25.4 * EMU_PER_MM).round() as Emu;
                doc.page.bottom = (25.4 * EMU_PER_MM).round() as Emu;
                doc.page.left = (50.8 * EMU_PER_MM).round() as Emu;
                doc.page.right = (50.8 * EMU_PER_MM).round() as Emu;
            }
            "normal" | "標準" => {
                doc.page.top = (35.0 * EMU_PER_MM).round() as Emu;
                doc.page.bottom = (30.0 * EMU_PER_MM).round() as Emu;
                doc.page.left = (30.0 * EMU_PER_MM).round() as Emu;
                doc.page.right = (30.0 * EMU_PER_MM).round() as Emu;
            }
            other => {
                if let Some(emu) = parse_length_emu(other) {
                    doc.page.top = emu;
                    doc.page.bottom = emu;
                    doc.page.left = emu;
                    doc.page.right = emu;
                }
            }
        }
    }
    for (keys, field) in [
        (["margins.top", "page.margins.top", "margin_top"], &mut doc.page.top),
        (["margins.bottom", "page.margins.bottom", "margin_bottom"], &mut doc.page.bottom),
        (["margins.left", "page.margins.left", "margin_left"], &mut doc.page.left),
        (["margins.right", "page.margins.right", "margin_right"], &mut doc.page.right),
    ] {
        for k in keys {
            if let Some(v) = map.get(k).and_then(|s| parse_length_emu(s)) {
                *field = v;
            }
        }
    }

    if let Some(grid) = map.get("page_grid").and_then(|value| match value.as_str() {
        "default" => Some(ibis_doc_model::DocGridType::Default),
        "lines" => Some(ibis_doc_model::DocGridType::Lines),
        "linesAndChars" => Some(ibis_doc_model::DocGridType::LinesAndChars),
        "snapToChars" => Some(ibis_doc_model::DocGridType::SnapToChars),
        _ => None,
    }) {
        doc.page.doc_grid_type = grid;
        doc.page.line_pitch = map.get("page_line_pitch").and_then(|value| parse_length_emu(value));
        doc.page.char_space = map.get("page_char_space_4096pt").and_then(|value| value.parse::<i32>().ok()).map(|units| i64::from(units) * 12700 / 4096);
    }

    // Columns
    if let Some(cols) = map
        .get("columns")
        .or_else(|| map.get("page.columns"))
        .and_then(|v| v.parse::<u32>().ok())
    {
        doc.page.columns.count = cols.clamp(1, 12) as u8;
    }
    if let Some(sep) = map
        .get("column_separator")
        .or_else(|| map.get("page.column_separator"))
    {
        doc.page.columns.separator = parse_bool(sep);
    }

    // Text direction (horizontal / vertical)
    if let Some(dir) = map
        .get("direction")
        .or_else(|| map.get("text_direction"))
        .or_else(|| map.get("page.direction"))
    {
        match dir.to_ascii_lowercase().as_str() {
            "vertical" | "tbrl" | "縦書き" => doc.page.direction = CellDirection::TbRl,
            "horizontal" | "lrtb" | "横書き" => doc.page.direction = CellDirection::LrTb,
            _ => {}
        }
    }

    // Line numbers
    if let Some(ln) = map.get("line_numbers").or_else(|| map.get("page.line_numbers")) {
        if parse_bool(ln) || ln.eq_ignore_ascii_case("continuous") || ln.eq_ignore_ascii_case("page") {
            let restart = if ln.eq_ignore_ascii_case("continuous") {
                LineNumberRestart::Continuous
            } else {
                LineNumberRestart::NewPage
            };
            doc.page.line_numbers = Some(LineNumbers {
                start: 1,
                count_by: 1,
                distance: 0,
                restart,
            });
        }
    }

    // Typography & Presets
    if let Some(font) = map.get("font").or_else(|| map.get("font_family")) {
        ctx.styles.defaults_run.font = Some(font.clone());
        ctx.styles.defaults_run.h_ansi_font = Some(font.clone());
        ctx.styles.defaults_run.east_asian_font = Some(font.clone());
        if let Some(normal_id) = ctx.styles.default_paragraph.clone() {
            if let Some(st) = ctx.styles.styles.get_mut(&normal_id) {
                st.run.font = Some(font.clone());
                st.run.h_ansi_font = Some(font.clone());
                st.run.east_asian_font = Some(font.clone());
            }
        }
    }
    if let Some(ea_font) = map.get("east_asian_font") {
        ctx.styles.defaults_run.east_asian_font = Some(ea_font.clone());
        if let Some(normal_id) = ctx.styles.default_paragraph.clone() {
            if let Some(st) = ctx.styles.styles.get_mut(&normal_id) {
                st.run.east_asian_font = Some(ea_font.clone());
            }
        }
    }
    if let Some(fs) = map.get("font_size") {
        let pt = fs.trim_end_matches("pt").trim().parse::<f64>().ok();
        if let Some(pt) = pt.filter(|&p| p >= 4.0 && p <= 144.0) {
            let hp = (pt * 100.0).round() as u32;
            ctx.styles.defaults_run.size = Some(hp);
            ctx.styles.defaults_run.cs_size = Some(hp);
            if let Some(normal_id) = ctx.styles.default_paragraph.clone() {
                if let Some(st) = ctx.styles.styles.get_mut(&normal_id) {
                    st.run.size = Some(hp);
                    st.run.cs_size = Some(hp);
                }
            }
        }
    }
    if let Some(preset_name) = map.get("style_set") {
        let preset = match preset_name.to_ascii_lowercase().replace('-', "_").as_str() {
            "default" | "既定" => Some(StyleSetPreset::Default),
            "casual" | "カジュアル" => Some(StyleSetPreset::Casual),
            "centered" | "中央揃え" => Some(StyleSetPreset::Centered),
            "formal" | "フォーマル" => Some(StyleSetPreset::Formal),
            "elegant" | "エレガント" => Some(StyleSetPreset::Elegant),
            "modern" | "モダン" => Some(StyleSetPreset::Modern),
            "simple" | "シンプル" => Some(StyleSetPreset::Simple),
            "minimalist" | "ミニマリスト" => Some(StyleSetPreset::Minimalist),
            _ => None,
        };
        if let Some(p) = preset {
            p.apply(&mut ctx.styles);
            doc.style_set_preset = Some(p);
        }
    }
    if let Some(spacing_name) = map.get("paragraph_spacing") {
        let preset = match spacing_name.to_ascii_lowercase().replace('-', "_").as_str() {
            "default" | "既定" => Some(ParagraphSpacingPreset::Default),
            "no_space" | "no_paragraph_space" | "none" | "段落間にスペースを入れない" => {
                Some(ParagraphSpacingPreset::NoSpace)
            }
            "compact" | "コンパクト" => Some(ParagraphSpacingPreset::Compact),
            "tight" | "狭い" => Some(ParagraphSpacingPreset::Tight),
            "open" | "開放的" => Some(ParagraphSpacingPreset::Open),
            "relaxed" | "やや広い" => Some(ParagraphSpacingPreset::Relaxed),
            "double" | "2倍" | "広い" => Some(ParagraphSpacingPreset::Double),
            _ => None,
        };
        if let Some(p) = preset {
            let (before, after, line) = p.spacing();
            if let Some(normal_id) = ctx.styles.default_paragraph.clone() {
                if let Some(st) = ctx.styles.styles.get_mut(&normal_id) {
                    st.para.before = Some(before);
                    st.para.after = Some(after);
                    st.para.line = Some(line);
                }
            }
            doc.paragraph_spacing_preset = Some(p);
        }
    }

    // Header & Footer
    if let Some(h) = map.get("header") {
        if !h.is_empty() {
            let p = build_header_footer_paragraph(h, false, ctx);
            doc.header = vec![Block::Paragraph(p)];
            doc.linked[0] = false;
        }
    }
    if let Some(f) = map.get("footer") {
        if !f.is_empty() {
            let p = build_header_footer_paragraph(f, true, ctx);
            doc.footer = vec![Block::Paragraph(p)];
            doc.linked[1] = false;
        }
    }

    // Watermark
    if let Some(wm) = map.get("watermark") {
        if !wm.is_empty() {
            doc.watermark = Some(Watermark {
                text: wm.clone(),
                font: ctx
                    .styles
                    .defaults_run
                    .east_asian_font
                    .clone()
                    .unwrap_or_else(|| crate::blank::markdown_default_fonts("ja", crate::blank::TargetOs::current()).east_asia.to_string()),
                color: Rgb(0xC0C0C0),
                semitransparent: true,
                rotation: -45,
                size: None,
            });
        }
    }

    // Page color
    if let Some(pc) = map.get("page_color").and_then(|s| parse_hex_rgb(s)) {
        doc.page_color = Some(pc);
    }

    // Track changes
    if let Some(tc) = map.get("track_changes") {
        doc.track_changes = parse_bool(tc);
    }
}

fn build_header_footer_paragraph(
    template: &str,
    footer: bool,
    ctx: &mut ParseContext<'_>,
) -> FlowParagraph {
    let style_name = if footer { "footer" } else { "header" };
    let style = ctx
        .styles
        .paragraph_style_named(style_name)
        .map(str::to_string)
        .or_else(|| ctx.styles.default_paragraph.clone());
    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style,
        direct: ParaFormat {
            align: if footer && template.trim() == "{page}" {
                Some(FlowAlign::Center)
            } else {
                None
            },
            ..ParaFormat::default()
        },
        ..FlowParagraph::default()
    };

    let mut rest = template;
    while !rest.is_empty() {
        let next_page = rest.find("{page}");
        let next_file = rest.find("{filename}");
        match (next_page, next_file) {
            (Some(pi), Some(fi)) if fi < pi => {
                if fi > 0 {
                    p.runs.extend(parse_inlines(&rest[..fi], ctx, &RunFormat::default()));
                }
                p.runs.push(FlowRun::new(
                    FlowRunKind::FileName("document.md".into()),
                    FlowRunStyle::default(),
                ));
                rest = &rest[fi + "{filename}".len()..];
            }
            (Some(pi), _) => {
                if pi > 0 {
                    p.runs.extend(parse_inlines(&rest[..pi], ctx, &RunFormat::default()));
                }
                p.runs.push(FlowRun::new(FlowRunKind::PageNumber, FlowRunStyle::default()));
                rest = &rest[pi + "{page}".len()..];
            }
            (None, Some(fi)) => {
                if fi > 0 {
                    p.runs.extend(parse_inlines(&rest[..fi], ctx, &RunFormat::default()));
                }
                p.runs.push(FlowRun::new(
                    FlowRunKind::FileName("document.md".into()),
                    FlowRunStyle::default(),
                ));
                rest = &rest[fi + "{filename}".len()..];
            }
            (None, None) => {
                p.runs.extend(parse_inlines(rest, ctx, &RunFormat::default()));
                break;
            }
        }
    }
    p
}

fn unquote_yaml(s: &str) -> String {
    let s = s.trim();
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        s.to_string()
    }
}

fn parse_bool(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1"
    )
}

fn parse_paper_size(name: &str) -> Option<(Emu, Emu)> {
    let mm = |w: f64, h: f64| ((w * EMU_PER_MM).round() as Emu, (h * EMU_PER_MM).round() as Emu);
    match name.trim().to_ascii_lowercase().as_str() {
        "a3" => Some(mm(297.0, 420.0)),
        "a4" => Some((11_906 * 635, 16_838 * 635)),
        "a5" => Some(mm(148.0, 210.0)),
        "b4" => Some(mm(257.0, 364.0)),
        "b5" => Some(mm(182.0, 257.0)),
        "letter" => Some((8 * EMU_PER_INCH + EMU_PER_INCH / 2, 11 * EMU_PER_INCH)),
        "legal" => Some((8 * EMU_PER_INCH + EMU_PER_INCH / 2, 14 * EMU_PER_INCH)),
        _ => None,
    }
}

fn parse_length_emu(s: &str) -> Option<Emu> {
    let s = s.trim();
    if let Some(v) = s.strip_suffix("mm") {
        v.trim()
            .parse::<f64>()
            .ok()
            .map(|n| (n * EMU_PER_MM).round() as Emu)
    } else if let Some(v) = s.strip_suffix("cm") {
        v.trim()
            .parse::<f64>()
            .ok()
            .map(|n| (n * 10.0 * EMU_PER_MM).round() as Emu)
    } else if let Some(v) = s.strip_suffix("in") {
        v.trim()
            .parse::<f64>()
            .ok()
            .map(|n| (n * EMU_PER_INCH as f64).round() as Emu)
    } else if let Some(v) = s.strip_suffix("pt") {
        v.trim()
            .parse::<f64>()
            .ok()
            .map(|n| (n * EMU_PER_PT as f64).round() as Emu)
    } else if let Some(v) = s.strip_suffix("px") {
        v.trim()
            .parse::<f64>()
            .ok()
            .map(|n| (n * 9_525.0).round() as Emu)
    } else {
        s.parse::<f64>()
            .ok()
            .map(|n| (n * EMU_PER_MM).round() as Emu)
    }
}

fn parse_hex_rgb(s: &str) -> Option<Rgb> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(hex, 16).ok().map(Rgb)
    } else {
        None
    }
}

// ============================================================================
// Block parsing
// ============================================================================

fn parse_blocks(
    body_text: &str,
    ctx: &mut ParseContext<'_>,
    footnote_defs: &mut HashMap<String, String>,
) -> Result<Vec<Block>, Error> {
    parse_blocks_at_depth(body_text, ctx, footnote_defs, 0)
}

fn parse_blocks_at_depth(
    body_text: &str,
    ctx: &mut ParseContext<'_>,
    footnote_defs: &mut HashMap<String, String>,
    callout_depth: u8,
) -> Result<Vec<Block>, Error> {
    let lines: Vec<&str> = body_text.lines().collect();
    let mut blocks: Vec<Block> = Vec::new();
    // The list items being read: where the text of each starts (its column) and its level, for what is indented under an item.
    let mut list_items: Vec<(usize, u8)> = Vec::new();
    // The numbered list the last numbered item was in.
    let mut current_ordered: Option<u32> = None;
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();

        // Skip empty lines
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Footnote definition: `[^id]: text...`
        if let Some(after_bracket) = trimmed.strip_prefix("[^") {
            if let Some((label, rest)) = after_bracket.split_once("]:") {
                if !label.is_empty() && !label.contains(' ') {
                    let mut def = rest.trim().to_string();
                    i += 1;
                    while i < lines.len() {
                        let next_raw = lines[i];
                        if next_raw.starts_with("  ") || next_raw.starts_with('\t') {
                            if !def.is_empty() {
                                def.push(' ');
                            }
                            def.push_str(next_raw.trim());
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    footnote_defs.insert(label.to_string(), def);
                    let _ = ctx.footnote_id_for(label);
                    continue;
                }
            }
        }

        if trimmed.ends_with(" -->")
            && (trimmed.starts_with("<!-- fixed-layout-page: ")
                || trimmed.starts_with("<!-- fixed-layout-diagnostic: "))
        {
            i += 1;
            continue;
        }

        // Page break & Column break & TOC directives
        if matches!(
            trimmed,
            "\\newpage" | "\\pagebreak" | "::: pagebreak" | "<!-- pagebreak -->"
        ) {
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: ctx.styles.default_paragraph.clone(),
                runs: vec![FlowRun::new(FlowRunKind::PageBreak, FlowRunStyle::default())],
                ..FlowParagraph::default()
            };
            p.resolve(&ctx.styles);
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }
        if matches!(
            trimmed,
            "\\columnbreak" | "::: columnbreak" | "<!-- columnbreak -->"
        ) {
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: ctx.styles.default_paragraph.clone(),
                runs: vec![FlowRun::new(
                    FlowRunKind::ColumnBreak,
                    FlowRunStyle::default(),
                )],
                ..FlowParagraph::default()
            };
            p.resolve(&ctx.styles);
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }
        if matches!(trimmed, "[[toc]]" | "[TOC]" | "::: toc") {
            let p = FlowParagraph {
                id: ctx.fresh_id(),
                style: ctx.styles.default_paragraph.clone(),
                field_start: Some("TOC \\o \"1-3\" \\h \\z \\u".to_string()),
                field_end: true,
                ..FlowParagraph::default()
            };
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }

        // Horizontal rule: `---`, `***`, `___`
        if is_horizontal_rule(trimmed) {
            let border = FlowBorder {
                width: 635 * 6,
                color: Rgb(0xBFBFBF),
                style: BorderStyle::Single,
                space: 12_700,
                art: None, auto: false, theme: None
            };
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: ctx.styles.default_paragraph.clone(),
                direct: ParaFormat {
                    borders: [None, None, Some(Some(border)), None],
                    after: Some(6 * EMU_PER_PT),
                    ..ParaFormat::default()
                },
                ..FlowParagraph::default()
            };
            p.resolve(&ctx.styles);
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }

        // A fenced code block indented under a list item (and right after it, or after what is under it) is more of the item.
        let loose_before = matches!(blocks.last(), Some(Block::Paragraph(last)) if is_loose_paragraph(&ctx.styles, last));
        let list_continuation = (|| {
            let last = blocks.last()?;
            let Block::Paragraph(last) = last else { return None };
            let continues = last.list.is_some() || last.style.as_deref().and_then(|id| ctx.styles.styles.get(id)).is_some_and(|s| s.name.starts_with(LIST_CONTINUE_NAME));
            if !continues {
                return None;
            }
            let indent = raw.len() - raw.trim_start().len();
            list_items.iter().rev().find(|(content, _)| *content <= indent).map(|&(_, level)| level)
        })();
        // Fenced code / math / chart block: ```lang ... ```
        if let Some(fence_info) = trimmed.strip_prefix("```").or_else(|| trimmed.strip_prefix("~~~")) {
            let fence_marker = if trimmed.starts_with("```") { "```" } else { "~~~" };
            let lang = fence_info.trim().to_ascii_lowercase();
            let fence_indent = raw.len() - raw.trim_start_matches(' ').len();
            i += 1;
            let mut content_lines = Vec::new();
            while i < lines.len() {
                if lines[i].trim().starts_with(fence_marker) {
                    i += 1;
                    break;
                }
                // The lines of the code lose the indent of the fence (up to as much), as a CommonMark reader takes it away.
                let line = lines[i];
                let blanks = line.len() - line.trim_start_matches(' ').len();
                content_lines.push(&line[blanks.min(fence_indent)..]);
                i += 1;
            }
            let content = content_lines.join("\n");
            match lang.split_whitespace().next().unwrap_or("") {
                "math" | "latex" | "tex" => {
                    blocks.push(build_display_math_block(&content, ctx));
                }
                "chart" => {
                    blocks.push(build_chart_block(&content, ctx)?);
                }
                "mermaid" => {
                    blocks.push(build_mermaid_block(&content, ctx)?);
                }
                "plantuml" | "puml" => {
                    let fence_lang = lang.split_whitespace().next().unwrap_or("plantuml");
                    blocks.push(build_plantuml_block(fence_lang, &content, ctx));
                }
                // The other diagrams a deck draws (#394): ```svg, ```dot / ```graphviz, ```d2, ```arch, ```bench.
                other if crate::mermaid::is_diagram_language(other) => {
                    blocks.push(build_other_diagram_block(other, &content, ctx));
                }
                _ => {
                    let mut block = build_code_block(&content, ctx);
                    if let (Some(level), Block::Paragraph(p)) = (list_continuation, &mut block) {
                        let style = ctx.ensure_list_continue_style(level, loose_before);
                        p.style = Some(style);
                        p.direct.left = Some((level as i64 + 1) * 18 * EMU_PER_PT + 8 * EMU_PER_PT);
                    }
                    // The info string (`sh`, `rust`, `c++`...) is kept in the language of the runs, so that saving writes it back.
                    let info = fence_info.trim();
                    if !info.is_empty() {
                        if let Block::Paragraph(p) = &mut block {
                            for run in &mut p.runs {
                                run.format.lang = Some(fence_language(info));
                            }
                        }
                    }
                    blocks.push(block);
                }
            }
            continue;
        }

        // Display math block: $$ ... $$
        if trimmed.starts_with("$$") {
            if trimmed.len() > 4 && trimmed.ends_with("$$") {
                let inner = trimmed[2..trimmed.len() - 2].trim();
                blocks.push(build_display_math_block(inner, ctx));
                i += 1;
                continue;
            }
            let mut math_lines = Vec::new();
            let first_after = trimmed.strip_prefix("$$").unwrap_or("").trim();
            if !first_after.is_empty() {
                math_lines.push(first_after.to_string());
            }
            i += 1;
            while i < lines.len() {
                let l = lines[i].trim();
                if let Some(before_close) = l.strip_suffix("$$") {
                    if !before_close.trim().is_empty() {
                        math_lines.push(before_close.trim().to_string());
                    }
                    i += 1;
                    break;
                }
                math_lines.push(lines[i].to_string());
                i += 1;
            }
            blocks.push(build_display_math_block(&math_lines.join("\n"), ctx));
            continue;
        }

        // ATX Heading: `#` .. `######`
        if let Some((level, heading_text)) = parse_atx_heading(trimmed) {
            let (clean_text, attrs) = strip_trailing_block_attrs(heading_text);
            let style_id = ctx.ensure_heading_style(level);
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: Some(style_id),
                direct: attrs.paragraph_format(),
                bookmarks: attrs.id.into_iter().collect(),
                runs: parse_inlines(clean_text, ctx, &RunFormat::default()),
                ..FlowParagraph::default()
            };
            p.resolve(&ctx.styles);
            p.normalize();
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }

        // HTML `<table>...</table>` block with `colspan` / `rowspan` support (K0188 R5-8; GFM pipe tables untouched).
        if html::starts_html_table(raw)
            && let Some((next_i, tbl)) = html::parse_html_table_block(&lines, i, ctx)
        {
            blocks.push(tbl);
            i = next_i;
            continue;
        }

        // Pipe table: row followed by separator row `| --- | --- |`
        if is_table_row(trimmed) && i + 1 < lines.len() && is_table_separator(lines[i + 1].trim()) {
            let header_cells = split_table_row(trimmed);
            let alignments = parse_table_alignments(lines[i + 1].trim());
            i += 2;
            let mut body_rows = Vec::new();
            while i < lines.len() && is_table_row(lines[i].trim()) {
                body_rows.push(split_table_row(lines[i].trim()));
                i += 1;
            }
            blocks.push(build_table_block(header_cells, alignments, body_rows, callout_depth, ctx));
            continue;
        }

        // Blockquote, GitHub Alert, or Obsidian Callout: `> ...`
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let l = lines[i].trim_start();
                let stripped = l.strip_prefix("> ").or_else(|| l.strip_prefix('>')).unwrap_or("");
                quote_lines.push(stripped);
                i += 1;
            }
            let list_cont = list_continuation.map(|level| (level, loose_before));
            let quote_blocks = build_blockquote_blocks(
                &quote_lines,
                ctx,
                footnote_defs,
                callout_depth,
                list_cont,
            )?;
            blocks.extend(quote_blocks);
            continue;
        }

        // Bullet / Ordered / Task List item
        if let Some(item) = parse_list_marker(raw) {
            let num_id = if item.ordered {
                // An item right after a numbered item goes on with its list; any other starts a list, numbered from the item's own number.
                let numbered = |ctx: &ParseContext<'_>, num_id: u32| ctx.styles.numbering.level(num_id, 0).is_some_and(|l| l.format != "bullet");
                let goes_on = match blocks.last() {
                    Some(Block::Paragraph(last)) => match (last.list, current_ordered) {
                        (Some(l), _) => numbered(ctx, l.num_id) && current_ordered == Some(l.num_id),
                        (None, Some(_)) => last.style.as_deref().and_then(|id| ctx.styles.styles.get(id)).is_some_and(|s| s.name.starts_with(LIST_CONTINUE_NAME)),
                        _ => false,
                    },
                    _ => false,
                };
                let id = match current_ordered.filter(|_| goes_on) {
                    Some(id) => id,
                    None => ctx.new_ordered_list(item.level as u32, item.number),
                };
                current_ordered = Some(id);
                id
            } else {
                ctx.ensure_bullet_list()
            };
            // The lines that go on with the item (a wrapped item: indented, or lazy) are more of its text.
            let mut item_text = item.text.to_string();
            while i + 1 < lines.len() {
                let next = lines[i + 1];
                let next_trim = next.trim();
                if next_trim.is_empty()
                    || next_trim.starts_with("```")
                    || next_trim.starts_with("~~~")
                    || next_trim.starts_with("$$")
                    || next_trim.starts_with('>')
                    || next_trim.starts_with(":::")
                    || next_trim.starts_with('|')
                    || next_trim.starts_with('<')
                    || next_trim.starts_with('#')
                    || next_trim == "[[toc]]"
                    || next_trim == "[TOC]"
                    || next_trim.starts_with("\\")
                    || (next_trim.starts_with("[^") && next_trim.contains("]:"))
                    || is_horizontal_rule(next_trim)
                    || parse_list_marker(next).is_some()
                    || item_text.ends_with("  ")
                    || item_text.ends_with('\\')
                {
                    break;
                }
                item_text.push(' ');
                item_text.push_str(next_trim);
                i += 1;
            }
            {
                let trimmed_start = raw.trim_start();
                let lead = raw.len() - trimmed_start.len();
                let digits = trimmed_start.chars().take_while(|c| c.is_ascii_digit()).count();
                let width = if item.ordered { digits + 2 } else { 2 };
                list_items.retain(|&(_, level)| level < item.level);
                list_items.push((lead + width, item.level));
            }
            let (clean_text, attrs) = strip_trailing_block_attrs(&item_text);
            let mut runs = Vec::new();
            if let Some(checked) = item.task_checked {
                runs.push(FlowRun::new(
                    FlowRunKind::CheckBox {
                        checked,
                        checked_char: '☑',
                        unchecked_char: '☐',
                    },
                    FlowRunStyle::default(),
                ));
                runs.push(FlowRun::new(
                    FlowRunKind::Text(" ".into()),
                    FlowRunStyle::default(),
                ));
            }
            runs.extend(parse_inlines(clean_text, ctx, &RunFormat::default()));
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: Some(ctx.ensure_tight_list_item_style()),
                direct: ParaFormat {
                    align: attrs.align,
                    num_id: if item.task_checked.is_some() { None } else { Some(num_id) },
                    level: if item.task_checked.is_some() { None } else { Some(item.level as u32) },
                    ..ParaFormat::default()
                },
                bookmarks: attrs.id.into_iter().collect(),
                list: if item.task_checked.is_some() {
                    None
                } else {
                    Some(ListRef {
                        num_id,
                        level: item.level as u32,
                    })
                },
                runs,
                ..FlowParagraph::default()
            };
            if item.task_checked.is_some() && item.level > 0 {
                p.direct.left = Some((item.level as i64) * 18 * EMU_PER_PT);
            }
            // Blank lines after the item, and then another item or what goes on under this one: the list is loose.
            {
                let mut next = i + 1;
                while next < lines.len() && lines[next].trim().is_empty() {
                    next += 1;
                }
                if next > i + 1 && next < lines.len() {
                    let content = list_items.last().map_or(2, |&(content, _)| content);
                    let next_indent = lines[next].len() - lines[next].trim_start().len();
                    if parse_list_marker(lines[next]).is_some() || next_indent >= content {
                        p.style = Some(ctx.ensure_loose_item_style());
                    }
                }
            }
            p.resolve(&ctx.styles);
            p.normalize();
            blocks.push(Block::Paragraph(p));
            i += 1;
            continue;
        }

        // Normal paragraph (accumulate consecutive non-blank, non-special lines)
        let mut para_lines: Vec<&str> = Vec::new();
        while i < lines.len() {
            let l_raw = lines[i];
            let l_trim = l_raw.trim();
            if l_trim.is_empty()
                || l_trim.starts_with("```")
                || l_trim.starts_with("~~~")
                || l_trim.starts_with("$$")
                || l_trim.starts_with('>')
                || l_trim.starts_with(":::")
                || l_trim == "\\newpage"
                || l_trim == "\\pagebreak"
                || l_trim == "\\columnbreak"
                || l_trim == "[[toc]]"
                || l_trim == "[TOC]"
                || is_horizontal_rule(l_trim)
                || parse_atx_heading(l_trim).is_some()
                || parse_list_marker(l_raw).is_some()
                || html::starts_html_table(l_raw)
                || (is_table_row(l_trim)
                    && i + 1 < lines.len()
                    && is_table_separator(lines[i + 1].trim()))
                || (l_trim.starts_with("[^") && l_trim.contains("]:"))
            {
                break;
            }
            para_lines.push(l_raw);
            i += 1;
        }
        // A line that starts with a marker no branch above handles (e.g. an unknown `::: name` line) made no progress here and the loop never ended;
        // it is a paragraph line.
        if para_lines.is_empty() && i < lines.len() {
            para_lines.push(lines[i]);
            i += 1;
        }

        if !para_lines.is_empty() {
            let mut runs = Vec::new();
            let mut para_attrs = BlockAttrs::default();
            let has_html_wrapper_line = para_lines.len() >= 2
                && para_lines.iter().any(|l| html::is_line_only_html_wrapper(l));
            let has_multiline_open_tag = para_lines.len() >= 2 && {
                let joined = para_lines.join("\n");
                let mut found = false;
                for (pos, ch) in joined.char_indices() {
                    if ch == '<'
                        && let Some(tag) = html::parse_html_tag(&joined[pos..])
                        && tag.raw.contains('\n')
                    {
                        found = true;
                        break;
                    }
                }
                found
            };

            if has_html_wrapper_line {
                for (li, pline) in para_lines.iter().enumerate() {
                    let content = pline.trim();
                    let content = if li + 1 == para_lines.len() {
                        let (c, a) = strip_trailing_block_attrs(content);
                        para_attrs = a;
                        c
                    } else {
                        content
                    };
                    if li > 0 && !runs.is_empty() {
                        let prev_wrapper = html::is_line_only_html_wrapper(para_lines[li - 1]);
                        let cur_wrapper = html::is_line_only_html_wrapper(pline);
                        if prev_wrapper || cur_wrapper {
                            runs.push(html::hidden_line_break());
                        } else {
                            runs.push(FlowRun::new(
                                FlowRunKind::LineBreak,
                                FlowRunStyle::default(),
                            ));
                        }
                    }
                    runs.extend(parse_inlines(content, ctx, &RunFormat::default()));
                }
            } else if has_multiline_open_tag {
                let joined = para_lines.join("\n");
                let (c, a) = strip_trailing_block_attrs(&joined);
                para_attrs = a;
                runs.extend(parse_inlines(c, ctx, &RunFormat::default()));
            } else {
                for (li, pline) in para_lines.iter().enumerate() {
                    let hard_break = pline.ends_with("  ") || pline.ends_with('\\');
                    let mut content = pline.trim_end();
                    if content.ends_with('\\') {
                        content = &content[..content.len() - 1];
                    }
                    let content = content.trim();
                    let content = if li + 1 == para_lines.len() {
                        let (c, a) = strip_trailing_block_attrs(content);
                        para_attrs = a;
                        c
                    } else {
                        content
                    };
                    if li > 0 && !runs.is_empty() {
                        let prev_hard = para_lines[li - 1].ends_with("  ")
                            || para_lines[li - 1].trim_end().ends_with('\\');
                        if prev_hard {
                            runs.push(FlowRun::new(
                                FlowRunKind::LineBreak,
                                FlowRunStyle::default(),
                            ));
                        } else {
                            runs.push(FlowRun::new(
                                FlowRunKind::Text(" ".into()),
                                FlowRunStyle::default(),
                            ));
                        }
                    }
                    let _ = hard_break;
                    runs.extend(parse_inlines(content, ctx, &RunFormat::default()));
                }
            }
            let all_hidden = !runs.is_empty() && runs.iter().all(|r| r.format.hidden == Some(true));
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: ctx.styles.default_paragraph.clone(),
                direct: para_attrs.paragraph_format(),
                mark_format: if all_hidden {
                    RunFormat { hidden: Some(true), ..RunFormat::default() }
                } else {
                    RunFormat::default()
                },
                bookmarks: para_attrs.id.into_iter().collect(),
                runs,
                ..FlowParagraph::default()
            };
            // A paragraph indented under a list item (after a blank line) is more of the item.
            if let Some(level) = list_continuation {
                p.style = Some(ctx.ensure_list_continue_style(level, loose_before));
                p.direct.left = Some((level as i64 + 1) * 18 * EMU_PER_PT);
            }
            p.resolve(&ctx.styles);
            p.normalize();
            blocks.push(Block::Paragraph(p));
        }
    }

    Ok(blocks)
}

#[derive(Default)]
struct BlockAttrs {
    id: Option<String>,
    align: Option<FlowAlign>,
    /// `docx-spacing=<before twips>;<after twips>;<auto|min|exact>=<n>` (the form layout of a DOCX template, #270).
    spacing: Option<(Emu, Emu, LineHeight)>,
}

impl BlockAttrs {
    fn paragraph_format(&self) -> ParaFormat {
        let mut format = ParaFormat { align: self.align, ..Default::default() };
        if let Some((before, after, line)) = self.spacing {
            format.before = Some(before);
            format.after = Some(after);
            format.line = Some(line);
        }
        format
    }
}

/// `line` without the attributes a block ends with (`{#anchor align=center}`), for a reader that wants its text alone.
pub(crate) fn without_block_attrs(line: &str) -> &str {
    strip_trailing_block_attrs(line).0
}

fn strip_trailing_block_attrs(text: &str) -> (&str, BlockAttrs) {
    let trimmed = text.trim_end();
    if let Some(open) = trimmed.rfind('{') {
        if trimmed.ends_with('}') && open > 0 {
            // Do not mistake CriticMarkup `{++...++}` or ruby `{漢字|かな}` for block attributes.
            let inner = &trimmed[open + 1..trimmed.len() - 1];
            if !inner.contains('|')
                && !inner.starts_with('+')
                && !inner.starts_with('-')
                && !inner.starts_with('~')
                && !inner.starts_with('>')
                && !inner.starts_with('=')
            {
                let mut attrs = BlockAttrs::default();
                let mut recognized = false;
                for token in inner.split_whitespace() {
                    if let Some(id) = token.strip_prefix('#') {
                        if !id.is_empty() {
                            attrs.id = Some(id.to_string());
                            recognized = true;
                        }
                    } else if let Some(al) = token.strip_prefix("align=").or_else(|| token.strip_prefix("text-align=")) {
                        attrs.align = match al.trim_matches('"').to_ascii_lowercase().as_str() {
                            "center" => Some(FlowAlign::Center),
                            "right" => Some(FlowAlign::Right),
                            "justify" | "both" => Some(FlowAlign::Justify),
                            "distribute" => Some(FlowAlign::Distribute),
                            "left" => Some(FlowAlign::Left),
                            _ => None,
                        };
                        if attrs.align.is_some() {
                            recognized = true;
                        }
                    } else if let Some(value) = token.strip_prefix("docx-spacing=") {
                        let parts: Vec<_> = value.split(';').collect();
                        if let [before, after, line] = parts.as_slice() {
                            attrs.spacing = form_spacing(before, after, line);
                            recognized |= attrs.spacing.is_some();
                        }
                    } else if matches!(token, ".center" | ".right" | ".justify" | ".distribute") {
                        attrs.align = match token {
                            ".center" => Some(FlowAlign::Center),
                            ".right" => Some(FlowAlign::Right),
                            ".justify" => Some(FlowAlign::Justify),
                            ".distribute" => Some(FlowAlign::Distribute),
                            _ => None,
                        };
                        recognized = true;
                    }
                }
                if recognized {
                    return (trimmed[..open].trim_end(), attrs);
                }
            }
        }
    }
    (trimmed, BlockAttrs::default())
}

fn is_horizontal_rule(s: &str) -> bool {
    if s.len() < 3 {
        return false;
    }
    let chars: Vec<char> = s.chars().filter(|&c| c != ' ').collect();
    if chars.len() < 3 {
        return false;
    }
    let first = chars[0];
    matches!(first, '-' | '*' | '_') && chars.iter().all(|&c| c == first)
}

fn parse_atx_heading(s: &str) -> Option<(u8, &str)> {
    let hashes = s.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) {
        let rest = &s[hashes..];
        if rest.is_empty() {
            return Some((hashes as u8, ""));
        }
        if let Some(stripped) = rest.strip_prefix(' ') {
            let trimmed = stripped.trim().trim_end_matches('#').trim();
            return Some((hashes as u8, trimmed));
        }
    }
    None
}

struct ListMarker<'a> {
    ordered: bool,
    /// The number an ordered item is written with (`2.` is 2); 0 for a bullet.
    number: u32,
    level: u8,
    task_checked: Option<bool>,
    text: &'a str,
}

fn parse_list_marker(raw_line: &str) -> Option<ListMarker<'_>> {
    let mut indent_spaces = 0usize;
    let mut byte_idx = 0usize;
    for ch in raw_line.chars() {
        match ch {
            ' ' => {
                indent_spaces += 1;
                byte_idx += 1;
            }
            '\t' => {
                indent_spaces += 2;
                byte_idx += 1;
            }
            _ => break,
        }
    }
    let level = ((indent_spaces / 2) as u8).min(8);
    let rest = &raw_line[byte_idx..];

    // Unordered: `- `, `* `, `+ `
    if let Some(after_bullet) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        if let Some(task_rest) = after_bullet.strip_prefix("[ ] ") {
            return Some(ListMarker {
                ordered: false,
                number: 0,
                level,
                task_checked: Some(false),
                text: task_rest,
            });
        }
        if let Some(task_rest) = after_bullet
            .strip_prefix("[x] ")
            .or_else(|| after_bullet.strip_prefix("[X] "))
        {
            return Some(ListMarker {
                ordered: false,
                number: 0,
                level,
                task_checked: Some(true),
                text: task_rest,
            });
        }
        return Some(ListMarker {
            ordered: false,
            number: 0,
            level,
            task_checked: None,
            text: after_bullet,
        });
    }

    // Ordered: `1. `, `2. `, etc.
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let after_digits = &rest[digits..];
        if let Some(after_dot) = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))
        {
            return Some(ListMarker {
                ordered: true,
                number: rest[..digits].parse().unwrap_or(1),
                level,
                task_checked: None,
                text: after_dot,
            });
        }
    }

    None
}

/// The language tag a code block's runs carry for the info string of its fence (`x-md-fence-` and the string in hex: a tag is made of letters, digits and hyphens).
fn fence_language(info: &str) -> String {
    let mut tag = String::from("x-md-fence-");
    for byte in info.bytes() {
        tag.push_str(&format!("{byte:02x}"));
    }
    tag
}

/// The info string of a fence, from the language of a code block's runs.
fn fence_info_of(runs: &[FlowRun]) -> Option<String> {
    let tag = runs.iter().find_map(|r| r.format.lang.as_deref())?.strip_prefix("x-md-fence-")?;
    let bytes: Option<Vec<u8>> = (0..tag.len() / 2).map(|i| u8::from_str_radix(tag.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    String::from_utf8(bytes?).ok().filter(|s| !s.is_empty())
}

fn build_code_block(code: &str, ctx: &mut ParseContext<'_>) -> Block {
    let border = FlowBorder {
        width: 635 * 4,
        color: Rgb(0xD9D9D9),
        style: BorderStyle::Single,
        space: 4 * EMU_PER_PT,
        art: None, auto: false, theme: None
    };
    let mono_format = RunFormat {
        font: Some(CODE_FONT.to_string()),
        h_ansi_font: Some(CODE_FONT.to_string()),
        east_asian_font: Some("ＭＳ ゴシック".to_string()),
        size: Some(950),
        cs_size: Some(950),
        no_proof: Some(true),
        ..RunFormat::default()
    };
    let mut runs = Vec::new();
    for (idx, line) in code.split('\n').enumerate() {
        if idx > 0 {
            runs.push(FlowRun {
                kind: FlowRunKind::LineBreak,
                style: FlowRunStyle::default(),
                format: mono_format.clone(),
                char_style: None,
                link: None,
                revision: None,
                show_field_code: false,
                field_locked: false,
                control: None,
            });
        }
        let line_clean = line.strip_suffix('\r').unwrap_or(line);
        if !line_clean.is_empty() {
            runs.push(FlowRun {
                kind: FlowRunKind::Text(line_clean.to_string()),
                style: FlowRunStyle::default(),
                format: mono_format.clone(),
                char_style: None,
                link: None,
                revision: None,
                show_field_code: false,
                field_locked: false,
                control: None,
            });
        }
    }
    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style: ctx.styles.default_paragraph.clone(),
        direct: ParaFormat {
            shading: Some(Some(Rgb(0xF6F8FA))),
            borders: [
                Some(Some(border)),
                Some(Some(border)),
                Some(Some(border)),
                Some(Some(border)),
            ],
            left: Some(8 * EMU_PER_PT),
            right: Some(8 * EMU_PER_PT),
            before: Some(6 * EMU_PER_PT),
            after: Some(6 * EMU_PER_PT),
            line: Some(LineHeight::Auto(276)),
            ..ParaFormat::default()
        },
        runs,
        ..FlowParagraph::default()
    };
    p.resolve(&ctx.styles);
    Block::Paragraph(p)
}

fn build_display_math_block(latex: &str, ctx: &mut ParseContext<'_>) -> Block {
    let math = parse_latex(latex.trim());
    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style: ctx.styles.default_paragraph.clone(),
        direct: ParaFormat {
            align: Some(FlowAlign::Center),
            before: Some(6 * EMU_PER_PT),
            after: Some(6 * EMU_PER_PT),
            ..ParaFormat::default()
        },
        runs: vec![FlowRun::new(
            FlowRunKind::math(math, true),
            FlowRunStyle::default(),
        )],
        ..FlowParagraph::default()
    };
    p.resolve(&ctx.styles);
    Block::Paragraph(p)
}

fn heading_level_of_style(style_id: Option<&str>, styles: &FlowStyles) -> Option<u8> {
    let s = style_id?;
    if let Some(lvl) = callout::callout_heading_level_of_style_id(s) {
        return Some(lvl);
    }
    s.strip_prefix("Heading")
        .or_else(|| s.strip_prefix("heading "))
        .and_then(|n| n.trim().parse::<u8>().ok())
        .or_else(|| {
            styles
                .styles
                .get(s)
                .and_then(|st| st.name.strip_prefix("heading "))
                .and_then(|n| n.trim().parse::<u8>().ok())
        })
        .filter(|&l| (1..=6).contains(&l))
}

fn decorate_callout_body_block(
    block: &mut Block,
    tone: callout::CalloutTone,
    depth: u8,
    list_indent_level: Option<u8>,
    list_indent_emu: i64,
    ctx: &mut ParseContext<'_>,
) {
    // Nested callout blocks already carry a strictly deeper callout depth: only add outer list indent if needed.
    if callout::callout_depth_of_block(block) > depth {
        if list_indent_emu > 0 {
            match block {
                Block::Paragraph(p) => {
                    let base = p.direct.left.unwrap_or(p.left);
                    p.direct.left = Some(base + list_indent_emu);
                    p.resolve(&ctx.styles);
                }
                Block::Table(t) => {
                    t.indent += list_indent_emu;
                }
            }
        }
        return;
    }

    match block {
        Block::Paragraph(p) => {
            let is_code_block = p.direct.shading.is_some_and(|s| s.is_some())
                && p.direct.borders[0].is_some_and(|b| b.is_some())
                && p.direct.borders[2].is_some_and(|b| b.is_some());
            let is_plain_quote =
                p.direct.borders[3].is_some_and(|b| b.is_some()) && p.direct.borders[0].is_none();
            let heading_lvl = heading_level_of_style(p.style.as_deref(), &ctx.styles);
            let is_list_item = p.list.is_some()
                || p.runs
                    .first()
                    .is_some_and(|r| matches!(r.kind, FlowRunKind::CheckBox { .. }));
            let list_cont_lvl = p
                .style
                .as_deref()
                .and_then(|id| ctx.styles.styles.get(id))
                .and_then(|st| {
                    st.name.strip_prefix(LIST_CONTINUE_NAME).map(|rest| {
                        let clean = rest.strip_suffix(LOOSE_SUFFIX).unwrap_or(rest).trim();
                        let lvl = clean
                            .parse::<u8>()
                            .ok()
                            .map(|n| n.saturating_sub(1))
                            .unwrap_or(0);
                        (lvl, st.name.ends_with(LOOSE_SUFFIX))
                    })
                });

            if is_code_block {
                p.style = Some(ctx.ensure_callout_code_style(depth));
                p.direct.left = Some(14 * EMU_PER_PT * depth as i64 + 8 * EMU_PER_PT + list_indent_emu);
            } else if is_plain_quote {
                p.style = Some(ctx.ensure_callout_quote_style(depth));
                p.direct.left = Some(14 * EMU_PER_PT * (depth as i64 + 1) + list_indent_emu);
            } else if let Some(lvl) = heading_lvl {
                p.style = Some(ctx.ensure_callout_heading_style(lvl, tone, depth, list_indent_level));
            } else if is_list_item {
                let loose = is_loose_paragraph(&ctx.styles, p);
                p.style = Some(ctx.ensure_callout_list_style(tone, depth, loose, list_indent_level));
            } else if let Some((inner_lvl, loose)) = list_cont_lvl {
                p.style = Some(ctx.ensure_callout_list_continue_style(
                    tone,
                    depth,
                    inner_lvl,
                    loose,
                    list_indent_level,
                ));
            } else {
                p.style = Some(ctx.ensure_callout_body_style(tone, depth, list_indent_level));
            }
            p.resolve(&ctx.styles);
        }
        Block::Table(t) => {
            t.indent += 14 * EMU_PER_PT * depth as i64 + list_indent_emu;
            let cell_style = ctx.ensure_callout_table_cell_style(depth);
            for row in &mut t.rows {
                for cell in &mut row.cells {
                    for cb in &mut cell.blocks {
                        if let Block::Paragraph(p) = cb {
                            let is_default_cell = p.style.is_none()
                                || p.style.as_deref() == ctx.styles.default_paragraph.as_deref()
                                || p.style.as_deref()
                                    == Some(ibis_doc_model::flow::MARKDOWN_TABLE_CELL_STYLE);
                            if is_default_cell {
                                p.style = Some(cell_style.clone());
                                p.resolve(&ctx.styles);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn build_blockquote_blocks(
    lines: &[&str],
    ctx: &mut ParseContext<'_>,
    footnote_defs: &mut HashMap<String, String>,
    callout_depth: u8,
    list_continuation: Option<(u8, bool)>,
) -> Result<Vec<Block>, Error> {
    let first = lines.first().copied().unwrap_or("");
    if callout_depth < callout::MAX_CALLOUT_DEPTH
        && let Some(header) = callout::parse_callout_header(first)
    {
        let depth = callout_depth + 1;
        let (tone, default_title) = callout::resolve_kind_look(header.kind, &ctx.callout_defs);
        let default_title = default_title.to_string();
        let list_indent_level = (depth == 1).then_some(list_continuation).flatten().map(|(l, _)| l);
        let list_indent_emu = list_indent_level.map_or(0, |l| (l as i64 + 1) * 18 * EMU_PER_PT);

        let body_slice = &lines[1..];
        let has_body_content = body_slice.iter().any(|l| !l.trim().is_empty());
        let blank_after_title =
            has_body_content && body_slice.first().is_some_and(|l| l.trim().is_empty());

        let (title_runs, implicit_title) = match header.explicit_title {
            Some(t) => (parse_inlines(t, ctx, &RunFormat::default()), None),
            None => (
                vec![FlowRun::new(
                    FlowRunKind::Text(default_title.clone()),
                    FlowRunStyle::default(),
                )],
                Some(default_title),
            ),
        };

        let callout_id = ctx.fresh_callout_id();
        ctx.callouts.push(callout::CalloutMeta {
            id: callout_id,
            depth,
            kind: header.kind.to_string(),
            fold: header.fold,
            blank_after_title,
            list_continue: (depth == 1).then_some(list_continuation).flatten(),
            implicit_title,
        });

        let title_style = ctx.ensure_callout_title_style(tone, depth, list_indent_level);
        let mut title_p = FlowParagraph {
            id: ctx.fresh_id(),
            style: Some(title_style),
            direct: ParaFormat {
                shading: Some(Some(tone.bg())),
                borders: [None, None, None, Some(Some(tone.left_border()))],
                ..ParaFormat::default()
            },
            bookmarks: vec![format!("{}{callout_id}", callout::CALLOUT_BOOKMARK_PREFIX)],
            runs: title_runs,
            ..FlowParagraph::default()
        };
        title_p.resolve(&ctx.styles);
        title_p.normalize();

        let mut out = vec![Block::Paragraph(title_p)];
        if has_body_content {
            let body_md = body_slice.join("\n");
            let mut body_blocks = parse_blocks_at_depth(&body_md, ctx, footnote_defs, depth)?;
            for block in &mut body_blocks {
                decorate_callout_body_block(
                    block,
                    tone,
                    depth,
                    list_indent_level,
                    list_indent_emu,
                    ctx,
                );
            }
            out.extend(body_blocks);
        }
        return Ok(out);
    }

    let left_border = FlowBorder {
        width: 635 * 18,
        color: Rgb(0xD0D7DE),
        style: BorderStyle::Single,
        space: 8 * EMU_PER_PT,
        art: None,
        auto: false,
        theme: None,
    };
    let mut para_direct = ParaFormat {
        left: Some(14 * EMU_PER_PT),
        before: Some(4 * EMU_PER_PT),
        after: Some(4 * EMU_PER_PT),
        shading: None,
        borders: [None, None, None, Some(Some(left_border))],
        ..ParaFormat::default()
    };
    let style = match list_continuation {
        Some((level, loose)) => {
            para_direct.left = Some(14 * EMU_PER_PT + (level as i64 + 1) * 18 * EMU_PER_PT);
            Some(ctx.ensure_list_continue_style(level, loose))
        }
        None => ctx.styles.default_paragraph.clone(),
    };

    let joined = lines
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style,
        direct: para_direct,
        runs: parse_inlines(&joined, ctx, &RunFormat::default()),
        ..FlowParagraph::default()
    };
    p.resolve(&ctx.styles);
    p.normalize();
    Ok(vec![Block::Paragraph(p)])
}

// ============================================================================
// Pipe Table parsing
// ============================================================================

fn is_table_row(s: &str) -> bool {
    let s = s.trim();
    s.starts_with('|') && s.ends_with('|') && s.len() >= 3
}

fn is_table_separator(s: &str) -> bool {
    if !is_table_row(s) {
        return false;
    }
    let cells = split_table_row(s);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let t = c.trim().trim_start_matches(':').trim_end_matches(':');
            t.len() >= 3 && t.chars().all(|ch| ch == '-')
        })
}

fn split_table_row(s: &str) -> Vec<String> {
    let inner = s
        .trim()
        .strip_prefix('|')
        .unwrap_or(s)
        .strip_suffix('|')
        .unwrap_or(s);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            cur.push('|');
            chars.next();
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_table_alignments(sep: &str) -> Vec<Option<FlowAlign>> {
    split_table_row(sep)
        .into_iter()
        .map(|c| {
            let t = c.trim();
            match (t.starts_with(':'), t.ends_with(':')) {
                (true, true) => Some(FlowAlign::Center),
                (false, true) => Some(FlowAlign::Right),
                (true, false) => Some(FlowAlign::Left),
                (false, false) => None,
            }
        })
        .collect()
}

/// The layout a DOCX form template keeps in Markdown comments (#270, masanork's design, ibis-office commit d673334b): a table's column widths, alignment, cell anchor and header
/// row on its first cell (`<!-- docx-table:w1,w2;left;top;true -->`), a row's height (`<!-- docx-row:min=N -->`), a cell's anchor, each paragraph of a cell
/// (`<!-- docx-p:align;before;after;line;size -->`) and the size of a run (`<!-- docx-size:N -->..<!-- /docx-size -->`). Written only for a document that has form fields.
struct FormTableLayout {
    columns: Vec<Emu>,
    align: FlowAlign,
    anchor: ibis_doc_model::CellAnchor,
}

fn take_table_comment(cell: &mut String, prefix: &str) -> Option<String> {
    let (value, rest) = cell.strip_prefix(prefix)?.split_once(" -->")?;
    let value = value.to_owned();
    *cell = rest.trim_start().to_owned();
    Some(value)
}

fn form_table_layout(cell: &mut String, column_count: usize) -> Option<FormTableLayout> {
    let comment = take_table_comment(cell, "<!-- docx-table:")?;
    let [widths, align, anchor, header] = comment.split(';').collect::<Vec<_>>().try_into().ok()?;
    let columns = widths
        .split(',')
        .map(|value: &str| value.parse::<i64>().ok().filter(|twips| (1..=31680).contains(twips)).map(|twips| twips * 635))
        .collect::<Option<Vec<_>>>()?;
    if columns.len() != column_count {
        return None;
    }
    // The header flag is written by the exporter; a comment that does not have it is not this table's.
    header.parse::<bool>().ok()?;
    Some(FormTableLayout {
        columns,
        align: match align {
            "left" => FlowAlign::Left,
            "center" => FlowAlign::Center,
            "right" => FlowAlign::Right,
            _ => return None,
        },
        anchor: match anchor {
            "top" => ibis_doc_model::CellAnchor::Top,
            "center" => ibis_doc_model::CellAnchor::Center,
            "bottom" => ibis_doc_model::CellAnchor::Bottom,
            _ => return None,
        },
    })
}

fn form_row_height(cell: &mut String) -> RowHeight {
    let Some(comment) = take_table_comment(cell, "<!-- docx-row:") else { return RowHeight::Auto };
    let Some((rule, height)) = comment.split_once('=') else { return RowHeight::Auto };
    let Ok(height) = height.parse::<i64>() else { return RowHeight::Auto };
    if !(1..=31680).contains(&height) {
        return RowHeight::Auto;
    }
    match rule {
        "min" => RowHeight::AtLeast(height * 635),
        "exact" => RowHeight::Exact(height * 635),
        _ => RowHeight::Auto,
    }
}

const FORM_PARAGRAPH: &str = "<!-- docx-p:";
const FORM_RUN_SIZE: &str = "<!-- docx-size:";
const FORM_RUN_END: &str = "<!-- /docx-size -->";

fn form_paragraph_format(body: &str, fallback: Option<FlowAlign>) -> (&str, ParaFormat, RunFormat) {
    let mut paragraph = ParaFormat { align: fallback, ..Default::default() };
    let mut mark = RunFormat::default();
    let Some((properties, text)) = body.strip_prefix(FORM_PARAGRAPH).and_then(|s| s.split_once(" -->")) else {
        return (body, paragraph, mark);
    };
    let parts: Vec<_> = properties.split(';').collect();
    if let [align, before, after, line_spacing, size] = parts.as_slice() {
        paragraph.align = match *align {
            "left" => Some(FlowAlign::Left),
            "center" => Some(FlowAlign::Center),
            "right" => Some(FlowAlign::Right),
            "justify" => Some(FlowAlign::Justify),
            "distribute" => Some(FlowAlign::Distribute),
            _ => fallback,
        };
        if let Some((before, after, line)) = form_spacing(before, after, line_spacing) {
            paragraph.before = Some(before);
            paragraph.after = Some(after);
            paragraph.line = Some(line);
        }
        mark.size = size.parse().ok().filter(|n| (1..=14400).contains(n));
    }
    (text, paragraph, mark)
}

fn form_spacing(before: &str, after: &str, line_spacing: &str) -> Option<(Emu, Emu, LineHeight)> {
    let twips = |value: &str| value.parse::<i64>().ok().filter(|n| (0..=31680).contains(n)).map(|n| n * 635);
    let (rule, value) = line_spacing.split_once('=')?;
    let line = match rule {
        "auto" => value.parse().ok().filter(|n| (1..=31680).contains(n)).map(LineHeight::Auto),
        "min" => twips(value).map(LineHeight::AtLeast),
        "exact" => twips(value).map(LineHeight::Exact),
        _ => None,
    }?;
    Some((twips(before)?, twips(after)?, line))
}

fn form_spacing_value(paragraph: &FlowParagraph) -> String {
    let line = match paragraph.line {
        LineHeight::Auto(value) => format!("auto={value}"),
        LineHeight::AtLeast(value) => format!("min={}", value / 635),
        LineHeight::Exact(value) => format!("exact={}", value / 635),
    };
    format!("{};{};{line}", paragraph.space_before / 635, paragraph.space_after / 635)
}

fn form_paragraph_comment(paragraph: &FlowParagraph) -> String {
    let align = match paragraph.align {
        FlowAlign::Left => "left",
        FlowAlign::Center => "center",
        FlowAlign::Right => "right",
        FlowAlign::Justify => "justify",
        FlowAlign::Distribute => "distribute",
    };
    format!("{FORM_PARAGRAPH}{align};{};{} -->", form_spacing_value(paragraph), paragraph.mark_format.size.unwrap_or(0))
}

fn table_colspan<'a>(cell: &'a str, row: &[String], column: usize) -> (&'a str, usize) {
    if let Some((text, marker)) = cell.strip_suffix(" -->").and_then(|cell| cell.rsplit_once("<!-- colspan:"))
        && let Ok(span) = marker.parse::<u32>()
        && span > 1
        && let Some(end) = column.checked_add(span as usize)
        && row.get(column + 1..end).is_some_and(|covered| covered.iter().all(String::is_empty))
    {
        return (text.trim_end(), span as usize);
    }
    (cell, 1)
}

fn build_table_block(
    mut header_cells: Vec<String>,
    alignments: Vec<Option<FlowAlign>>,
    body_rows: Vec<Vec<String>>,
    callout_depth: u8,
    ctx: &mut ParseContext<'_>,
) -> Block {
    let col_count = header_cells
        .len()
        .max(alignments.len())
        .max(body_rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);

    let layout = header_cells.first_mut().and_then(|cell| form_table_layout(cell, col_count));

    let total_width: Emu = 6 * EMU_PER_INCH;
    let col_w = (total_width / col_count as Emu) / 635 * 635;
    // limit-ok: the columns of a table of the text in memory
    let columns = layout.as_ref().map_or_else(|| vec![col_w; col_count], |layout| layout.columns.clone());

    let line = FlowBorder {
        width: 12_700 / 2,
        // #417 WCAG 1.4.11: default Markdown table border achieves >= 3.0:1 contrast on white and header shading.
        color: if layout.is_some() { Rgb::BLACK } else { Rgb(0x8A8A8A) },
        style: BorderStyle::Single,
        space: 0,
        art: None, auto: false, theme: None
    };

    // A cell that spans columns (`<!-- colspan:N -->` and N - 1 empty cells after it) and one that continues the cell above (`<!-- vmerge:start -->` /
    // `<!-- vmerge:continue -->`, kept only when the cell above has the same span and the continuing cell is empty), as a form template needs them.
    let mut previous_merges: HashMap<usize, usize> = HashMap::new();
    let mut build_row = |mut cells_text: Vec<String>, is_header: bool, ctx: &mut ParseContext<'_>| -> FlowRow {
        let height = cells_text.first_mut().map_or(RowHeight::Auto, form_row_height);
        let styled_header = is_header && layout.is_none();
        // limit-ok: the columns of a table of the text in memory
        let mut cells = Vec::with_capacity(col_count);
        let mut active_merges: HashMap<usize, usize> = HashMap::new();
        let mut c_idx = 0;
        while c_idx < col_count {
            let raw_cell = cells_text.get(c_idx).map(String::as_str).unwrap_or("");
            let (raw_cell, requested_merge) = if let Some(cell) = raw_cell.strip_suffix("<!-- vmerge:start -->") {
                (cell.trim_end(), VerticalMerge::Start)
            } else if let Some(cell) = raw_cell.strip_suffix("<!-- vmerge:continue -->") {
                (cell.trim_end(), VerticalMerge::Continue)
            } else {
                (raw_cell, VerticalMerge::None)
            };
            let (raw_cell, span) = table_colspan(raw_cell, &cells_text, c_idx);
            let (raw_cell, anchor) = raw_cell
                .strip_prefix("<!-- docx-anchor:")
                .and_then(|rest| rest.split_once(" -->"))
                .and_then(|(anchor, body)| {
                    Some((
                        body.trim_start(),
                        match anchor {
                            "top" => ibis_doc_model::CellAnchor::Top,
                            "center" => ibis_doc_model::CellAnchor::Center,
                            "bottom" => ibis_doc_model::CellAnchor::Bottom,
                            _ => return None,
                        },
                    ))
                })
                .unwrap_or_else(|| (raw_cell, layout.as_ref().map_or(ibis_doc_model::CellAnchor::Top, |layout| layout.anchor)));
            let merge = match requested_merge {
                VerticalMerge::Continue if !form_paragraph_format(raw_cell, None).0.trim().is_empty() || previous_merges.get(&c_idx) != Some(&span) => VerticalMerge::None,
                merge => merge,
            };
            if merge != VerticalMerge::None {
                active_merges.insert(c_idx, span);
            }
            let align = alignments.get(c_idx).copied().flatten();
            // Inside a callout, apply header boldness via paragraph style so plain `| Col |`
            // round-trips without synthetic `**Col**` markers while preserving visual bold.
            let use_callout_header_style = styled_header && callout_depth > 0;
            let base_fmt = if styled_header && !use_callout_header_style {
                RunFormat {
                    bold: Some(true),
                    ..RunFormat::default()
                }
            } else {
                RunFormat::default()
            };
            let cell_style = if use_callout_header_style {
                ctx.ensure_callout_table_header_cell_style(callout_depth)
            } else {
                ctx.ensure_table_cell_style()
            };
            // A paragraph of the cell: its own comment (the form layout), with `<br>`/`<br/>`/`<br />`/`<BR>` handled by `parse_inlines` (K0188 R5-3 / T04).
            let paragraph = |text: &str, ctx: &mut ParseContext<'_>| {
                let (text, direct, mark_format) = form_paragraph_format(text, align);
                let runs = parse_inlines(text.trim(), ctx, &base_fmt);
                let mut p = FlowParagraph {
                    id: ctx.fresh_id(),
                    style: Some(cell_style.clone()),
                    table_style: Some("TableGrid".to_string()),
                    direct,
                    mark_format,
                    runs,
                    ..FlowParagraph::default()
                };
                p.resolve(&ctx.styles);
                p.normalize();
                Block::Paragraph(p)
            };
            let separator = format!("<br>{FORM_PARAGRAPH}");
            let mut blocks = Vec::new();
            let mut tail = raw_cell;
            while let Some(position) = tail.find(&separator) {
                blocks.push(paragraph(&tail[..position], ctx));
                tail = &tail[position + "<br>".len()..];
            }
            blocks.push(paragraph(tail, ctx));
            cells.push(FlowCell {
                id: ctx.fresh_id(),
                blocks,
                span: span as u32,
                merge,
                shading: styled_header.then_some(Rgb(0xF2F4F8)),
                borders: [Some(line), Some(line), Some(line), Some(line)],
                own_borders: [None; 4],
                diagonals: [None; 2],
                anchor,
                direction: ibis_doc_model::CellDirection::LrTb,
                margins: [0, 108 * 635, 0, 108 * 635],
                no_wrap: false,
                ..FlowCell::default()
            });
            c_idx += span;
        }
        previous_merges = active_merges;
        FlowRow {
            id: ctx.fresh_id(),
            height,
            header: is_header,
            cant_split: false,
            cells,
            ..FlowRow::default()
        }
    };

    // limit-ok: the columns of a table of the text in memory
    let mut rows = Vec::with_capacity(1 + body_rows.len());
    rows.push(build_row(header_cells, true, ctx));
    for r in body_rows {
        rows.push(build_row(r, false, ctx));
    }

    let mut table = FlowTable {
        id: ctx.fresh_id(),
        columns,
        rows,
        indent: 0,
        align: layout.as_ref().map_or(FlowAlign::Left, |layout| layout.align),
        cell_spacing: None,
        borders: [Some(Some(line)); 6],
        style: Some(TableStyleRef { id: "TableGrid".to_string(), row_band: 1, col_band: 1 }),
        look: TableLook { first_row: true, last_row: false, first_column: false, last_column: false, no_hband: false, no_vband: true },
        autofit: None,
        floating: None,
        ..FlowTable::default()
    };
    table.apply_style(&ctx.styles);
    Block::Table(table)
}

// ============================================================================
// Native Office Chart block (` ```chart `)
// ============================================================================

fn build_chart_block(content: &str, ctx: &mut ParseContext<'_>) -> Result<Block, Error> {
    let mut kind = NewChartKind::ClusteredColumn;
    let mut title: Option<String> = None;
    let mut size = DEFAULT_CHART_SIZE;
    let mut categories: Vec<String> = Vec::new();
    let mut series_list: Vec<(String, Vec<Option<Number>>)> = Vec::new();
    let mut csv_lines: Vec<&str> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            // YAML series item: `- name: 2025, values: [10, 20, 30]` or `- 2025: [10, 20, 30]`
            if let Some((sname, svals)) = parse_yaml_series_item(rest) {
                series_list.push((sname, svals));
                continue;
            }
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "type" | "kind" | "chart" => {
                    kind = parse_chart_kind(val);
                    continue;
                }
                "title" => {
                    let t = unquote_yaml(val);
                    if !t.is_empty() {
                        title = Some(t);
                    }
                    continue;
                }
                "width" => {
                    if let Some(w) = parse_length_emu(val) {
                        size.width = w.max(EMU_PER_INCH);
                    }
                    continue;
                }
                "height" => {
                    if let Some(h) = parse_length_emu(val) {
                        size.height = h.max(EMU_PER_INCH);
                    }
                    continue;
                }
                "categories" | "labels" | "x" => {
                    categories = parse_yaml_string_list(val);
                    continue;
                }
                "series" | "data" => {
                    continue;
                }
                _ => {}
            }
        }
        if trimmed.contains(',') {
            csv_lines.push(trimmed);
        }
    }

    // If CSV lines were provided instead of YAML `series:`, parse them.
    if series_list.is_empty() && !csv_lines.is_empty() {
        let rows: Vec<Vec<String>> = csv_lines
            .iter()
            .map(|l| l.split(',').map(|c| unquote_yaml(c.trim())).collect())
            .collect();
        if rows.len() >= 2 && rows[0].len() >= 2 {
            let header = &rows[0];
            categories = rows[1..]
                .iter()
                .map(|r| r.first().cloned().unwrap_or_default())
                .collect();
            for col in 1..header.len() {
                let name = header[col].clone();
                let values = rows[1..]
                    .iter()
                    .map(|r| {
                        r.get(col)
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .map(Number)
                    })
                    .collect();
                series_list.push((name, values));
            }
        }
    }

    build_chart_block_from_spec(kind, title, size, categories, series_list, content, ctx)
}

fn build_mermaid_block(content: &str, ctx: &mut ParseContext<'_>) -> Result<Block, Error> {
    match crate::mermaid::render_mermaid(content) {
        Some(crate::mermaid::MermaidOutput::Chart(spec)) => {
            if ctx.source.is_some() && ctx.baseline_pres.is_some() {
                build_chart_block_from_spec(
                    spec.kind,
                    spec.title,
                    DEFAULT_CHART_SIZE,
                    spec.categories,
                    spec.series,
                    content,
                    ctx,
                )
            } else if let Some((bytes, width_px, height_px)) =
                crate::mermaid::render_chart_spec_svg(&spec)
            {
                Ok(build_mermaid_svg_paragraph(bytes, width_px, height_px, content, ctx))
            } else {
                Ok(build_code_block(content, ctx))
            }
        }
        Some(crate::mermaid::MermaidOutput::Svg {
            bytes,
            width_px,
            height_px,
        }) => Ok(build_mermaid_svg_paragraph(
            bytes,
            width_px,
            height_px,
            content,
            ctx,
        )),
        None => Ok(build_code_block(content, ctx)),
    }
}

/// A `plantuml` / `puml` fence: drawn offline as SVG (the Mermaid renderers are shared), its source kept in the picture's
/// description and its fence word in the title (`__plantuml__:<word>`), so a save writes the same fence back. A source with
/// a macro, a timing diagram it cannot draw or an unknown diagram type stays a code block.
fn build_plantuml_block(fence_lang: &str, content: &str, ctx: &mut ParseContext<'_>) -> Block {
    let rendered = crate::mermaid::render_plantuml(content);
    let has_blocking = rendered.unsupported.iter().any(|u| matches!(u.kind, "macro" | "timing" | "diagram-type"));
    if !has_blocking
        && let Some(crate::mermaid::MermaidOutput::Svg { bytes, width_px, height_px }) = rendered.output
    {
        let marker = format!("__plantuml__:{fence_lang}");
        return build_diagram_svg_paragraph(bytes, width_px, height_px, &marker, content, ctx);
    }
    build_code_block(content, ctx)
}

/// A diagram fence that is neither Mermaid nor PlantUML (#394): drawn as a deck draws it, as SVG, its source kept in the picture's
/// description and its fence word in the title (`__diagram__:<word>`), so a save writes the same fence back. One it cannot draw stays a
/// code block.
fn build_other_diagram_block(fence_lang: &str, content: &str, ctx: &mut ParseContext<'_>) -> Block {
    let svg = match crate::mermaid::render_diagram(fence_lang, content, None) {
        Some(crate::mermaid::MermaidOutput::Svg { bytes, width_px, height_px }) => Some((bytes, width_px, height_px)),
        Some(crate::mermaid::MermaidOutput::Chart(spec)) => crate::mermaid::render_chart_spec_svg(&spec),
        None => None,
    };
    match svg {
        Some((bytes, width_px, height_px)) => {
            let marker = format!("__diagram__:{fence_lang}");
            build_diagram_svg_paragraph(bytes, width_px, height_px, &marker, content, ctx)
        }
        None => build_code_block(content, ctx),
    }
}

fn build_mermaid_svg_paragraph(
    bytes: Vec<u8>,
    width_px: u32,
    height_px: u32,
    content: &str,
    ctx: &mut ParseContext<'_>,
) -> Block {
    build_diagram_svg_paragraph(bytes, width_px, height_px, "__mermaid__", content, ctx)
}

fn build_diagram_svg_paragraph(
    bytes: Vec<u8>,
    width_px: u32,
    height_px: u32,
    marker_title: &str,
    content: &str,
    ctx: &mut ParseContext<'_>,
) -> Block {
    const EMU_PER_PX: i64 = 9_525;
    let raw_w = (width_px.max(1) as i64) * EMU_PER_PX;
    let raw_h = (height_px.max(1) as i64) * EMU_PER_PX;
    let max_w = 6 * EMU_PER_INCH;
    let (width, height) = if raw_w > max_w {
        let scaled_h = (raw_h * max_w / raw_w).max(EMU_PER_PT * 10);
        (max_w, scaled_h)
    } else {
        (raw_w, raw_h)
    };
    let media_id = ctx.fresh_media_id();
    ctx.media.push(Media {
        id: media_id,
        format: MediaFormat::Svg,
        data: bytes.into(),
    });
    let mut look = PictureLook::default();
    look.alt_text.title = marker_title.to_string();
    look.alt_text.description = content.to_string();
    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style: ctx.styles.default_paragraph.clone(),
        direct: ParaFormat {
            align: Some(FlowAlign::Center),
            before: Some(6 * EMU_PER_PT),
            after: Some(6 * EMU_PER_PT),
            ..ParaFormat::default()
        },
        runs: vec![FlowRun::new(
            FlowRunKind::Picture {
                media: media_id,
                size: EmuSize::new(width, height),
                look,
            },
            FlowRunStyle::default(),
        )],
        ..FlowParagraph::default()
    };
    p.resolve(&ctx.styles);
    Block::Paragraph(p)
}

fn build_chart_block_from_spec(
    kind: NewChartKind,
    title: Option<String>,
    size: EmuSize,
    categories: Vec<String>,
    series_list: Vec<(String, Vec<Option<Number>>)>,
    raw_fallback: &str,
    ctx: &mut ParseContext<'_>,
) -> Result<Block, Error> {
    let shape_id = ctx.fresh_shape_id();
    let (Some(source), Some(baseline_pres)) = (ctx.source, ctx.baseline_pres) else {
        // Without a DOCX source (e.g. clipboard fragment paste), render as a fenced code fallback.
        return Ok(build_code_block(raw_fallback, ctx));
    };
    let base_para_id = baseline_pres
        .flow
        .as_ref()
        .and_then(|f| {
            f.body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            })
        })
        .unwrap_or(1);

    let mut shape = source.new_doc_chart(
        baseline_pres,
        FlowPos::new(base_para_id, 0),
        shape_id,
        size,
        kind,
    )?;

    if let ShapeKind::Chart(chart_box) = &mut shape.kind {
        let mut chart = (**chart_box).clone();
        let has_custom_data = !series_list.is_empty();
        if has_custom_data {
            let temp_series: Vec<Series> = series_list
                .iter()
                .map(|(name, values)| Series {
                    name: name.clone(),
                    categories: categories.clone(),
                    values: values.clone(),
                    x_values: Vec::new(),
                    bubble_sizes: Vec::new(),
                    format: "General".to_string(),
                    fill: Fill::None,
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
                })
                .collect();
            let temp_chart = Chart {
                groups: vec![ChartGroup {
                    kind: ChartType::Bar {
                        horizontal: false,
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
            let chart_data = crate::save::pptx_chart_data::workbook_from_chart(&temp_chart)?;
            let wb_pres = crate::read(&chart_data.workbook)?;
            chart = crate::save::pptx_chart_data::chart_from_data(
                &chart,
                &wb_pres,
                &chart_data.series,
            );
            if let Some(t) = &title {
                let style = chart.default_text_style(ChartText::default().size, None);
                chart.title = Some(ChartTitle {
                    text: t.clone(),
                    style,
                    at: None,
                });
            }
            source.set_chart_data(shape_id, chart.clone(), chart_data);
        } else if let Some(t) = &title {
            let style = chart.default_text_style(ChartText::default().size, None);
            chart.title = Some(ChartTitle {
                text: t.clone(),
                style,
                at: None,
            });
        }
        *chart_box = Box::new(chart);
    }

    let mut p = FlowParagraph {
        id: ctx.fresh_id(),
        style: ctx.styles.default_paragraph.clone(),
        direct: ParaFormat {
            align: Some(FlowAlign::Center),
            before: Some(6 * EMU_PER_PT),
            after: Some(6 * EMU_PER_PT),
            ..ParaFormat::default()
        },
        runs: vec![FlowRun::new(
            FlowRunKind::Shape(Box::new(shape)),
            FlowRunStyle::default(),
        )],
        ..FlowParagraph::default()
    };
    p.resolve(&ctx.styles);
    Ok(Block::Paragraph(p))
}

fn parse_chart_kind(s: &str) -> NewChartKind {
    match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "column" | "clustered-column" | "縦棒" => NewChartKind::ClusteredColumn,
        "stacked-column" | "積み上げ縦棒" => NewChartKind::StackedColumn,
        "percent-stacked-column" | "100%-stacked-column" => NewChartKind::PercentStackedColumn,
        "bar" | "clustered-bar" | "横棒" => NewChartKind::ClusteredBar,
        "stacked-bar" | "積み上げ横棒" => NewChartKind::StackedBar,
        "percent-stacked-bar" | "100%-stacked-bar" => NewChartKind::PercentStackedBar,
        "line" | "折れ線" => NewChartKind::Line,
        "stacked-line" => NewChartKind::StackedLine,
        "area" | "面" => NewChartKind::Area,
        "stacked-area" => NewChartKind::StackedArea,
        "pie" | "円" => NewChartKind::Pie,
        "doughnut" | "donut" | "ドーナツ" => NewChartKind::Doughnut,
        "radar" | "レーダー" => NewChartKind::Radar,
        "scatter" | "散布図" => NewChartKind::Scatter,
        _ => NewChartKind::ClusteredColumn,
    }
}

fn parse_yaml_string_list(s: &str) -> Vec<String> {
    let inner = s.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|item| unquote_yaml(item.trim()))
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_yaml_number_list(s: &str) -> Vec<Option<Number>> {
    let inner = s.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|item| item.trim().parse::<f64>().ok().map(Number))
        .collect()
}

fn parse_yaml_series_item(s: &str) -> Option<(String, Vec<Option<Number>>)> {
    let s = s.trim().trim_start_matches('{').trim_end_matches('}');
    if let Some(vals_idx) = s.find("values:") {
        let before = s[..vals_idx].trim().trim_end_matches(',');
        let name = before
            .strip_prefix("name:")
            .map(|n| unquote_yaml(n.trim()))
            .unwrap_or_else(|| unquote_yaml(before));
        let vals_str = s[vals_idx + "values:".len()..].trim();
        return Some((name, parse_yaml_number_list(vals_str)));
    }
    if let Some((k, v)) = s.split_once(':') {
        let name = unquote_yaml(k.trim());
        let vals = parse_yaml_number_list(v.trim());
        if !vals.is_empty() {
            return Some((name, vals));
        }
    }
    None
}

// ============================================================================
// Inline parsing
// ============================================================================

/// A run that is not drawn (`w:vanish`) and holds a piece of the text as it was written: a comment, a style element, an anchor tag, or an HTML tag (K0188). A save writes it back as it was.
fn hidden_raw_run(raw: &str, _base: &RunFormat) -> FlowRun {
    FlowRun {
        kind: FlowRunKind::Text(raw.to_string()),
        style: FlowRunStyle::default(),
        format: RunFormat { hidden: Some(true), ..RunFormat::default() },
        char_style: None,
        link: None,
        revision: None,
        show_field_code: false,
        field_locked: false,
        control: None,
    }
}

/// Push raw text as one or more hidden runs, splitting embedded newlines into hidden `LineBreak` runs
/// so multi-line HTML tags (`<a\nhref="...">`) and comments survive `.docx` XML roundtrips cleanly.
fn push_hidden_raw(out: &mut Vec<FlowRun>, raw: &str) {
    if !raw.contains('\n') {
        if !raw.is_empty() {
            out.push(hidden_raw_run(raw, &RunFormat::default()));
        }
        return;
    }
    for (idx, line) in raw.split('\n').enumerate() {
        if idx > 0 {
            out.push(html::hidden_line_break());
        }
        let clean = line.strip_suffix('\r').unwrap_or(line);
        if !clean.is_empty() {
            out.push(hidden_raw_run(clean, &RunFormat::default()));
        }
    }
}

/// Where the inline math that opens just before `after` (the text after its `$`) closes: the byte index of the closing `$` in `after`. The one place that reads inline math (.md files,
/// pasted Markdown and the Markdown view all go through `parse_inlines`), #397:
/// - `$$` is not inline math, and a body of nothing but spaces or tabs is not a formula (`$ $`);
/// - spaces and tabs just inside either `$` are allowed (`$ \alpha $`), as MathJax reads it;
/// - a `\$` inside is the character, not the closing `$` (LaTeX's `\$`);
/// - a `$` followed by a digit does not close (`$20,000 and $30,000` and `$x$1` stay text, as in Pandoc and GitHub).
fn inline_math_end(after: &str) -> Option<usize> {
    if after.starts_with('$') {
        return None;
    }
    let mut chars = after.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '$' => {
                if after[at + 1..].starts_with(|d: char| d.is_ascii_digit()) {
                    continue;
                }
                return if after[..at].trim_matches([' ', '\t']).is_empty() { None } else { Some(at) };
            }
            _ => {}
        }
    }
    None
}

/// A ruby read from text (`{親文字|ルビ}`, `｜親文字《ルビ》`, and EPUB's `<ruby>` through them) over a base of `base_size`: the size, raise and
/// alignment Word gives a new ruby, as the ルビ panel does (`ibis_doc_model::new_ruby_defaults`; K0279: with no raise the ruby was drawn on its
/// base's own line, over the base in vertical text). Made over the run's own size as read (Word's 10.5 pt where it says none), and again over the
/// base's size as drawn once the paragraph's style applies (`rubies_over_their_base`: a heading's ruby is half the heading, not the body's 5 pt).
fn imported_ruby(base: &str, ruby: &str, base_size: u32) -> FlowRunKind {
    let (size, raise, align) = ibis_doc_model::new_ruby_defaults(base_size);
    FlowRunKind::Ruby { base: base.to_string(), text: ruby.to_string(), align, size, raise, font: None }
}

/// `p`'s rubies, every one read from text (`imported_ruby`), made over their base's size as drawn: `p` resolved, its style's size applied (K0279).
fn rubies_over_their_base(p: &mut FlowParagraph) {
    for run in &mut p.runs {
        if let FlowRunKind::Ruby { base, text, .. } = &run.kind {
            run.kind = imported_ruby(base, text, run.style.size);
        }
    }
}

// limit-ok: the text nests at most as the tests of limits_nesting.rs show (quotes, lists, emphasis nested 20,000 deep are read in 2 MiB)
fn parse_inlines(text: &str, ctx: &mut ParseContext<'_>, outer_fmt: &RunFormat) -> Vec<FlowRun> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut html_stack: Vec<html::HtmlInlineFrame> = Vec::new();
    let mut i = 0;
    let bytes = text.as_bytes();

    let flush_plain = |plain: &mut String, out: &mut Vec<FlowRun>, fmt: &RunFormat, link: &Option<Link>| {
        if !plain.is_empty() {
            out.push(FlowRun {
                kind: FlowRunKind::Text(std::mem::take(plain)),
                style: FlowRunStyle::default(),
                format: fmt.clone(),
                char_style: None,
                link: link.clone(),
                revision: None,
                show_field_code: false,
                field_locked: false,
                control: None,
            });
        }
    };

    let extend_with_link = |out: &mut Vec<FlowRun>, mut runs: Vec<FlowRun>, link: &Option<Link>| {
        if let Some(l) = link {
            for r in &mut runs {
                if r.format.hidden != Some(true) && r.link.is_none() {
                    r.link = Some(l.clone());
                }
            }
        }
        out.extend(runs);
    };

    while i < text.len() {
        let rest = &text[i..];
        let (cur_fmt, cur_link) = html::effective_html_inline(outer_fmt, &html_stack);
        let base_fmt = &cur_fmt;

        // A comment or a style element inside a line: kept as written in a hidden run, not drawn (K0188). A space that follows one that comes after a space goes with it.
        if bytes[i] == b'<' {
            let mut len = hidden::span_len(rest);
            if len > 0 {
                if plain.ends_with(' ') && rest[len..].starts_with(' ') {
                    len += 1;
                }
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                push_hidden_raw(&mut out, &rest[..len]);
                i += len;
                continue;
            }
        }

        // Inline keytop: `<kbd>Ctrl</kbd>` (#421 R3). Inside code spans or fenced code blocks this branch is never reached.
        if bytes[i] == b'<'
            && rest.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("<kbd>"))
        {
            let after_open = &rest[5..];
            if let Some(close_pos) = ext::find_ascii_ci(after_open, "</kbd>") {
                let raw_inner = &after_open[..close_pos];
                // Strip any nested `<kbd>` tokens safely so malformed nested tags never leak raw `<kbd>`.
                let cleaned = strip_nested_kbd_tags(raw_inner);
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                if !cleaned.is_empty() {
                    let mut fmt = base_fmt.clone();
                    fmt.font = Some(CODE_FONT.to_string());
                    fmt.h_ansi_font = Some(CODE_FONT.to_string());
                    fmt.east_asian_font = Some("ＭＳ ゴシック".to_string());
                    fmt.highlight = Some(Some(KBD_BG));
                    fmt.border = Some(Some(FlowBorder {
                        width: 635 * 4,
                        color: KBD_BORDER,
                        style: BorderStyle::Single,
                        space: EMU_PER_PT,
                        art: None,
                        auto: false,
                        theme: None,
                    }));
                    out.push(FlowRun {
                        kind: FlowRunKind::Text(cleaned),
                        style: FlowRunStyle::default(),
                        format: fmt,
                        char_style: None,
                        link: cur_link.clone(),
                        revision: None,
                        show_field_code: false,
                        field_locked: false,
                        control: None,
                    });
                }
                i += 5 + close_pos + 6;
                continue;
            }
        }

        // K0188 R5 / R6 HTML inline tags (`<a>`, `<br>`, `<nobr>`, `<img>`, `<b>`/`<strong>`, `<i>`/`<em>`, `<u>`, and unknown/structural tags).
        if bytes[i] == b'<'
            && let Some(tag) = html::parse_html_tag(rest)
            && !html::is_raw_passthrough_tag(&tag.name)
        {
            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
            push_hidden_raw(&mut out, tag.raw);

            if !tag.is_closing {
                match tag.name.as_str() {
                    "br" => {
                        out.push(FlowRun {
                            kind: FlowRunKind::LineBreak,
                            style: FlowRunStyle::default(),
                            format: base_fmt.clone(),
                            char_style: None,
                            link: cur_link.clone(),
                            revision: None,
                            show_field_code: false,
                            field_locked: false,
                            control: None,
                        });
                    }
                    "img" => {
                        let alt = tag.attr("alt").unwrap_or("");
                        let explicit_w = tag.attr("width").and_then(html::parse_html_img_length);
                        let explicit_h = tag.attr("height").and_then(html::parse_html_img_length);
                        let src = tag.attr("src").map(str::trim).unwrap_or("");
                        let mut emitted_picture = false;
                        if !src.is_empty() {
                            if src.len() >= 5 && src[..5].eq_ignore_ascii_case("data:") {
                                if let Some((format, data)) = decode_data_uri_image(src) {
                                    let img_size = resolve_image_size(&data, format, explicit_w, explicit_h);
                                    let media_id = ctx.fresh_media_id();
                                    ctx.media.push(Media { id: media_id, format, data: data.into() });
                                    let mut look = PictureLook::default();
                                    if !alt.is_empty() {
                                        look.alt_text.description = alt.to_string();
                                    }
                                    out.push(FlowRun {
                                        kind: FlowRunKind::Picture { media: media_id, size: img_size, look },
                                        style: FlowRunStyle::default(),
                                        format: base_fmt.clone(),
                                        char_style: None,
                                        link: cur_link.clone(),
                                        revision: None,
                                        show_field_code: false,
                                        field_locked: false,
                                        control: None,
                                    });
                                    emitted_picture = true;
                                }
                            } else if let Some(ext_url) = html::normalize_external_img_url(src) {
                                // K0188 R5-6 / R5-7: validate SSRF via shared `eml_fetch` BEFORE registering.
                                if crate::eml_fetch::validate_external_url(&ext_url).is_ok()
                                    && let Some(idx) = ctx
                                        .external_resources
                                        .as_deref()
                                        .and_then(|v| (v.len() < html::MAX_MD_EXTERNAL_RESOURCES).then_some(v.len()))
                                {
                                    let placeholder_png = crate::eml::build_placeholder_png(idx);
                                    let media_id = ctx.fresh_media_id();
                                    ctx.media.push(Media { id: media_id, format: MediaFormat::Png, data: placeholder_png.into() });
                                    let init_w = explicit_w.unwrap_or(96 * 9_525);
                                    let init_h = explicit_h.unwrap_or_else(|| {
                                        explicit_w.map_or(48 * 9_525, |w| (w / 2).max(10 * EMU_PER_PT))
                                    });
                                    let mut look = PictureLook::default();
                                    if !alt.is_empty() {
                                        look.alt_text.description = alt.to_string();
                                    }
                                    out.push(FlowRun {
                                        kind: FlowRunKind::Picture {
                                            media: media_id,
                                            size: EmuSize::new(init_w, init_h),
                                            look,
                                        },
                                        style: FlowRunStyle::default(),
                                        format: base_fmt.clone(),
                                        char_style: None,
                                        link: cur_link.clone(),
                                        revision: None,
                                        show_field_code: false,
                                        field_locked: false,
                                        control: None,
                                    });
                                    if let Some(ext_refs) = ctx.external_resources.as_deref_mut() {
                                        ext_refs.push(ExternalResourceRef {
                                            url: ext_url,
                                            placeholder_media: Some(media_id),
                                            alt: alt.to_string(),
                                            loaded: false,
                                            auto_load: true,
                                            explicit_width: explicit_w,
                                            explicit_height: explicit_h,
                                        });
                                    }
                                    emitted_picture = true;
                                }
                            } else if !html::has_disallowed_img_scheme(src)
                                && let Some((format, data)) = load_local_image(src, ctx.base_dir)
                            {
                                let img_size = resolve_image_size(&data, format, explicit_w, explicit_h);
                                let media_id = ctx.fresh_media_id();
                                ctx.media.push(Media { id: media_id, format, data: data.into() });
                                let mut look = PictureLook::default();
                                if !alt.is_empty() {
                                    look.alt_text.description = alt.to_string();
                                }
                                out.push(FlowRun {
                                    kind: FlowRunKind::Picture { media: media_id, size: img_size, look },
                                    style: FlowRunStyle::default(),
                                    format: base_fmt.clone(),
                                    char_style: None,
                                    link: cur_link.clone(),
                                    revision: None,
                                    show_field_code: false,
                                    field_locked: false,
                                    control: None,
                                });
                                emitted_picture = true;
                            }
                        }
                        if !emitted_picture
                            && let Some(fallback) = html::img_fallback_run(alt, base_fmt, cur_link.clone())
                        {
                            out.push(fallback);
                        }
                    }
                    "a" if !tag.is_self_closing => {
                        let link = tag.attr("href").and_then(html::parse_safe_href);
                        html_stack.push(html::HtmlInlineFrame::Link(link));
                    }
                    "b" | "strong" if !tag.is_self_closing => {
                        html_stack.push(html::HtmlInlineFrame::Bold);
                    }
                    "i" | "em" if !tag.is_self_closing => {
                        html_stack.push(html::HtmlInlineFrame::Italic);
                    }
                    "u" if !tag.is_self_closing => {
                        html_stack.push(html::HtmlInlineFrame::Underline);
                    }
                    "nobr" if !tag.is_self_closing => {
                        html_stack.push(html::HtmlInlineFrame::NoBreak);
                    }
                    _ => {}
                }
            } else if let Some(pos) = html_stack.iter().rposition(|f| f.matches_close(&tag.name)) {
                html_stack.remove(pos);
            }

            i += tag.len;
            continue;
        }

        // Decode `&lt;` and `&gt;` entities into visible `<` and `>` characters so `&lt;div&gt;` renders as literal `<div>` (K0188 R6-2 / T29).
        if bytes[i] == b'&' {
            if rest.starts_with("&lt;") {
                plain.push('<');
                i += 4;
                continue;
            }
            if rest.starts_with("&gt;") {
                plain.push('>');
                i += 4;
                continue;
            }
        }

        // Escape sequence `\*`, `\[`, etc.
        if bytes[i] == b'\\' && i + 1 < text.len() {
            let next_ch = text[i + 1..].chars().next().unwrap();
            if next_ch.is_ascii_punctuation() {
                plain.push(next_ch);
                i += 1 + next_ch.len_utf8();
                continue;
            }
        }

        if let Some((size, body)) = rest.strip_prefix(FORM_RUN_SIZE).and_then(|s| s.split_once(" -->"))
            && let Ok(size) = size.parse::<u32>()
            && (1..=14400).contains(&size)
            && let Some((quoted, _)) = body.split_once(FORM_RUN_END)
            && !quoted.contains(FORM_RUN_SIZE)
        {
            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
            let format = RunFormat { size: Some(size), ..base_fmt.clone() };
            out.extend(parse_inlines(quoted, ctx, &format));
            i += rest.len() - body.len() + quoted.len() + FORM_RUN_END.len();
            continue;
        }

        // A form field of a DOCX template: `{{form:ID}}` is a plain-text content control tagged `ibis.form.ID` (#270; masanork's design, ibis-office commit d673334b).
        if let Some((id, _)) = rest.strip_prefix("{{form:").and_then(|body| body.split_once("}}"))
            && crate::form_template::valid_field_id(id)
        {
            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
            let mut run = FlowRun::new(FlowRunKind::PlainText { text: "…".into(), placeholder: false }, FlowRunStyle::default());
            run.format = base_fmt.clone();
            run.control = Some(Box::new(ibis_doc_model::ControlInfo { tag: format!("{}{id}", crate::form_template::PREFIX), ..Default::default() }));
            out.push(run);
            i += "{{form:".len() + id.len() + "}}".len();
            continue;
        }

        // CriticMarkup Insertion: `{++text++}`
        if let Some(after) = rest.strip_prefix("{++") {
            if let Some(end) = after.find("++}") {
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                let inner = &after[..end];
                let (author, body) = split_critic_author(inner);
                let mut runs = parse_inlines(body, ctx, base_fmt);
                for r in &mut runs {
                    r.revision = Some(Revision {
                        kind: RevisionKind::Insert,
                        author: author.clone(),
                        date: "2026-01-01T00:00:00Z".to_string(),
                        also: None,
                    });
                }
                out.extend(runs);
                i += 3 + end + 3;
                continue;
            }
        }

        // CriticMarkup Deletion: `{--text--}`
        if let Some(after) = rest.strip_prefix("{--") {
            if let Some(end) = after.find("--}") {
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                let inner = &after[..end];
                let (author, body) = split_critic_author(inner);
                let mut runs = parse_inlines(body, ctx, base_fmt);
                for r in &mut runs {
                    r.revision = Some(Revision {
                        kind: RevisionKind::Delete,
                        author: author.clone(),
                        date: "2026-01-01T00:00:00Z".to_string(),
                        also: None,
                    });
                }
                out.extend(runs);
                i += 3 + end + 3;
                continue;
            }
        }

        // CriticMarkup Substitution: `{~~old~>new~~}`
        if let Some(after) = rest.strip_prefix("{~~") {
            if let Some(end) = after.find("~~}") {
                let inner = &after[..end];
                if let Some((old_part, new_part)) = inner.split_once("~>") {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut del_runs = parse_inlines(old_part, ctx, base_fmt);
                    for r in &mut del_runs {
                        r.revision = Some(Revision {
                            kind: RevisionKind::Delete,
                            author: "Author".to_string(),
                            date: "2026-01-01T00:00:00Z".to_string(),
                            also: None,
                        });
                    }
                    let mut ins_runs = parse_inlines(new_part, ctx, base_fmt);
                    for r in &mut ins_runs {
                        r.revision = Some(Revision {
                            kind: RevisionKind::Insert,
                            author: "Author".to_string(),
                            date: "2026-01-01T00:00:00Z".to_string(),
                            also: None,
                        });
                    }
                    out.extend(del_runs);
                    out.extend(ins_runs);
                    i += 3 + end + 3;
                    continue;
                }
            }
        }

        // CriticMarkup Comment: `{>>author: comment<<}`
        if let Some(after) = rest.strip_prefix("{>>") {
            if let Some(end) = after.find("<<}") {
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                let inner = after[..end].trim();
                let (author, comment_text) = split_critic_author(inner);
                let cid = ctx.fresh_comment_id();
                let mut cp = FlowParagraph {
                    id: ctx.fresh_id(),
                    style: ctx
                        .styles
                        .paragraph_style_named("annotation text")
                        .map(str::to_string)
                        .or_else(|| ctx.styles.default_paragraph.clone()),
                    runs: vec![FlowRun::new(
                        FlowRunKind::Text(comment_text.to_string()),
                        FlowRunStyle::default(),
                    )],
                    ..FlowParagraph::default()
                };
                cp.resolve(&ctx.styles);
                let initials: String = author.chars().take(2).collect();
                ctx.comments.push(Comment {
                    id: cid,
                    author,
                    initials,
                    date: "2026-01-01T00:00:00Z".to_string(),
                    blocks: vec![Block::Paragraph(cp)],
                    parent: None,
                    done: false,
                    para_id: Some(format!(
                        "{:08X}",
                        0x1C00_0000u32.wrapping_add(cid.wrapping_mul(0x0001_0101)) & 0x7FFF_FFFF
                    )),
                });
                // Wrap the preceding run in CommentStart..CommentEnd if available.
                let start_run = FlowRun {
                    kind: FlowRunKind::CommentStart(cid),
                    style: FlowRunStyle::default(),
                    format: RunFormat::default(),
                    char_style: None,
                    link: None,
                    revision: None,
                    show_field_code: false,
                    field_locked: false,
                    control: None,
                };
                let end_run = FlowRun {
                    kind: FlowRunKind::CommentEnd(cid),
                    style: FlowRunStyle::default(),
                    format: RunFormat::default(),
                    char_style: None,
                    link: None,
                    revision: None,
                    show_field_code: false,
                    field_locked: false,
                    control: None,
                };
                let ref_run = FlowRun::new(FlowRunKind::CommentRef(cid), FlowRunStyle::default());
                if let Some(last) = out.pop() {
                    out.push(start_run);
                    out.push(last);
                    out.push(end_run);
                    out.push(ref_run);
                } else {
                    out.push(start_run);
                    out.push(end_run);
                    out.push(ref_run);
                }
                i += 3 + end + 3;
                continue;
            }
        }

        // Japanese Ruby: `{漢字|かんじ}`
        if let Some(after) = rest.strip_prefix('{') {
            if let Some(close) = after.find('}') {
                let inner = &after[..close];
                if !inner.contains('\n')
                    && let Some((base, ruby)) = inner.split_once('|')
                    && !base.is_empty()
                    && !ruby.is_empty()
                {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    out.push(FlowRun {
                        kind: imported_ruby(base, ruby, base_fmt.size.unwrap_or(FlowRunStyle::default().size)),
                        style: FlowRunStyle::default(),
                        format: base_fmt.clone(),
                        char_style: None,
                        link: None,
                        revision: None,
                        show_field_code: false,
                        field_locked: false,
                        control: None,
                    });
                    i += 1 + close + 1;
                    continue;
                }
            }
        }

        // Narou / Aozora Ruby: `｜漢字《かんじ》`
        if let Some(after) = rest.strip_prefix('｜') {
            if let Some(open_rt) = after.find('《') {
                if !after[open_rt + '《'.len_utf8()..].starts_with('《') {
                    if let Some(close_rt) = after[open_rt + '《'.len_utf8()..].find('》') {
                        let base = &after[..open_rt];
                        let ruby = &after[open_rt + '《'.len_utf8()..open_rt + '《'.len_utf8() + close_rt];
                        if !base.is_empty() && !ruby.is_empty() {
                            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                            out.push(FlowRun {
                                kind: imported_ruby(base, ruby, base_fmt.size.unwrap_or(FlowRunStyle::default().size)),
                                style: FlowRunStyle::default(),
                                format: base_fmt.clone(),
                                char_style: None,
                                link: None,
                                revision: None,
                                show_field_code: false,
                                field_locked: false,
                                control: None,
                            });
                            i += '｜'.len_utf8() + open_rt + '《'.len_utf8() + close_rt + '》'.len_utf8();
                            continue;
                        }
                    }
                }
            }
        }

        // Emphasis dots: `《《強調》》`
        if let Some(after) = rest.strip_prefix("《《") {
            if let Some(end) = after.find("》》") {
                let inner = &after[..end];
                if !inner.is_empty() {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.emphasis = Some(EmphasisMark::Dot);
                    out.extend(parse_inlines(inner, ctx, &fmt));
                    i += "《《".len() + end + "》》".len();
                    continue;
                }
            }
        }

        // Inline image: `![alt](data:image/...;base64,...){width=... height=...}`
        if let Some(after_bang) = rest.strip_prefix("![") {
            if let Some(alt_end) = after_bang.find("](") {
                let alt = &after_bang[..alt_end];
                let after_open_paren = &after_bang[alt_end + 2..];
                if let Some(url_end) = after_open_paren.find(')') {
                    let raw_target = after_open_paren[..url_end].trim();
                    let url = strip_markdown_link_title(raw_target);
                    let mut total_consumed = 2 + alt_end + 2 + url_end + 1;
                    let mut explicit_w: Option<Emu> = None;
                    let mut explicit_h: Option<Emu> = None;
                    let after_paren = &after_open_paren[url_end + 1..];
                    if let Some(attr_open) = after_paren.strip_prefix('{') {
                        if let Some(attr_close) = attr_open.find('}') {
                            let attr_str = &attr_open[..attr_close];
                            for part in attr_str.split_whitespace() {
                                if let Some(w) = part.strip_prefix("width=").and_then(parse_length_emu) {
                                    explicit_w = Some(w.max(EMU_PER_PT * 10));
                                } else if let Some(h) = part.strip_prefix("height=").and_then(parse_length_emu) {
                                    explicit_h = Some(h.max(EMU_PER_PT * 10));
                                }
                            }
                            total_consumed += 1 + attr_close + 1;
                        }
                    }
                    if let Some((format, data)) = decode_data_uri_image(url).or_else(|| load_local_image(url, ctx.base_dir)) {
                        let img_size = resolve_image_size(&data, format, explicit_w, explicit_h);
                        flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                        let media_id = ctx.fresh_media_id();
                        ctx.media.push(Media {
                            id: media_id,
                            format,
                            data: data.into(),
                        });
                        let mut look = PictureLook::default();
                        if !alt.is_empty() {
                            look.alt_text.description = alt.to_string();
                        } else {
                            // #417 D6: empty alt text `![](...)` marks the image as decorative (`a1611:decorative`).
                            look.decorative = true;
                        }
                        out.push(FlowRun {
                            kind: FlowRunKind::Picture {
                                media: media_id,
                                size: img_size,
                                look,
                            },
                            style: FlowRunStyle::default(),
                            format: base_fmt.clone(),
                            char_style: None,
                            link: None,
                            revision: None,
                            show_field_code: false,
                            field_locked: false,
                            control: None,
                        });
                        i += total_consumed;
                        continue;
                    }
                }
            }
        }

        // Footnote reference: `[^id]`
        if let Some(after) = rest.strip_prefix("[^") {
            if let Some(close) = after.find(']') {
                let label = &after[..close];
                if !label.is_empty() && !label.contains(' ') && !after[close + 1..].starts_with(':') {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let id = ctx.footnote_id_for(label);
                    let mut fmt = base_fmt.clone();
                    fmt.position = Some(VerticalPosition::Superscript);
                    out.push(FlowRun {
                        kind: FlowRunKind::NoteRef {
                            endnote: false,
                            id,
                        },
                        style: FlowRunStyle::default(),
                        format: fmt,
                        char_style: None,
                        link: None,
                        revision: None,
                        show_field_code: false,
                        field_locked: false,
                        control: None,
                    });
                    i += 2 + close + 1;
                    continue;
                }
            }
        }

        // Span attributes or Link: `[text]{.tcy}` / `[text]{.em}` / `[text](url)`
        if let Some(after_open) = rest.strip_prefix('[') {
            if let Some(close_bracket) = find_matching_bracket(after_open) {
                let inner_text = &after_open[..close_bracket];
                let after_bracket = &after_open[close_bracket + 1..];

                // `[text]{.tcy}` or `[text]{.em}`
                if let Some(attr_after) = after_bracket.strip_prefix('{') {
                    if let Some(attr_close) = attr_after.find('}') {
                        let attr_body = attr_after[..attr_close].trim();
                        if matches!(attr_body, ".tcy" | "tcy") {
                            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                            let mut fmt = base_fmt.clone();
                            fmt.tate_chu_yoko = Some(true);
                            out.extend(parse_inlines(inner_text, ctx, &fmt));
                            i += 1 + close_bracket + 1 + 1 + attr_close + 1;
                            continue;
                        } else if matches!(attr_body, ".em" | ".emphasis" | "em") {
                            flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                            let mut fmt = base_fmt.clone();
                            fmt.emphasis = Some(EmphasisMark::Dot);
                            out.extend(parse_inlines(inner_text, ctx, &fmt));
                            i += 1 + close_bracket + 1 + 1 + attr_close + 1;
                            continue;
                        }
                    }
                }

                // `[text](url)`
                if let Some(paren_after) = after_bracket.strip_prefix('(') {
                    if let Some(close_paren) = paren_after.find(')') {
                        let target = paren_after[..close_paren].trim();
                        flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                        let link = if let Some(anchor) = target.strip_prefix('#') {
                            Link::Anchor(anchors::link_target(anchor))
                        } else {
                            Link::Url(target.to_string())
                        };
                        let mut link_fmt = base_fmt.clone();
                        if link_fmt.color.is_none() {
                            link_fmt.color = Some(Rgb(0x0563C1));
                        }
                        if link_fmt.underline.is_none() {
                            link_fmt.underline = Some(true);
                        }
                        let mut runs = parse_inlines(inner_text, ctx, &link_fmt);
                        for r in &mut runs {
                            r.link = Some(link.clone());
                        }
                        out.extend(runs);
                        i += 1 + close_bracket + 1 + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // Inline code: `` `code` ``
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.font = Some(CODE_FONT.to_string());
                    fmt.h_ansi_font = Some(CODE_FONT.to_string());
                    fmt.east_asian_font = Some("ＭＳ ゴシック".to_string());
                    fmt.highlight = Some(Some(Rgb(0xF2F4F8)));
                    out.push(FlowRun {
                        kind: FlowRunKind::Text(after[..end].to_string()),
                        style: FlowRunStyle::default(),
                        format: fmt,
                        char_style: None,
                        link: None,
                        revision: None,
                        show_field_code: false,
                        field_locked: false,
                        control: None,
                    });
                    i += 1 + end + 1;
                    continue;
                }
            }
        }

        // Inline math: `$math$` (#397: spaces just inside the dollars are allowed, as in MathJax; see `inline_math_end`).
        if let Some(after) = rest.strip_prefix('$') {
            if let Some(end) = inline_math_end(after) {
                flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                let math = parse_latex(after[..end].trim_matches([' ', '\t']));
                out.push(FlowRun {
                    kind: FlowRunKind::math(math, false),
                    style: FlowRunStyle::default(),
                    format: base_fmt.clone(),
                    char_style: None,
                    link: None,
                    revision: None,
                    show_field_code: false,
                    field_locked: false,
                    control: None,
                });
                i += 1 + end + 1;
                continue;
            }
        }

        // Bold + Italic: `***text***`
        if let Some(after) = rest.strip_prefix("***") {
            if let Some(end) = after.find("***") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.bold = Some(true);
                    fmt.italic = Some(true);
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 3 + end + 3;
                    continue;
                }
            }
        }

        // Bold: `**text**`
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.bold = Some(true);
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Strikethrough: `~~text~~`
        if let Some(after) = rest.strip_prefix("~~") {
            if let Some(end) = after.find("~~") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.strike = Some(true);
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Underline: `++text++`
        if let Some(after) = rest.strip_prefix("++") {
            if let Some(end) = after.find("++") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.underline = Some(true);
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Highlight: `==text==`
        if let Some(after) = rest.strip_prefix("==") {
            if let Some(end) = after.find("==") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.highlight = Some(Some(Rgb(0xFFFF00)));
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // Italic: `*text*`
        if let Some(after) = rest.strip_prefix('*') {
            if !after.starts_with('*') && !after.starts_with(' ') {
                if let Some(end) = after.find('*') {
                    if end > 0 {
                        flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                        let mut fmt = base_fmt.clone();
                        fmt.italic = Some(true);
                        extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }

        // Superscript: `^text^`
        if let Some(after) = rest.strip_prefix('^') {
            if let Some(end) = after.find('^') {
                if end > 0 && !after[..end].contains(' ') {
                    flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                    let mut fmt = base_fmt.clone();
                    fmt.position = Some(VerticalPosition::Superscript);
                    extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                    i += 1 + end + 1;
                    continue;
                }
            }
        }

        // Subscript: `~text~`
        if let Some(after) = rest.strip_prefix('~') {
            if !after.starts_with('~') {
                if let Some(end) = after.find('~') {
                    if end > 0 && !after[..end].contains(' ') {
                        flush_plain(&mut plain, &mut out, base_fmt, &cur_link);
                        let mut fmt = base_fmt.clone();
                        fmt.position = Some(VerticalPosition::Subscript);
                        extend_with_link(&mut out, parse_inlines(&after[..end], ctx, &fmt), &cur_link);
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }

    let (end_fmt, end_link) = html::effective_html_inline(outer_fmt, &html_stack);
    flush_plain(&mut plain, &mut out, &end_fmt, &end_link);
    out
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_critic_author(s: &str) -> (String, &str) {
    if let Some((author, rest)) = s.split_once(':') {
        let a = author.trim();
        if !a.is_empty() && a.len() <= 32 && !a.contains('\n') {
            return (a.to_string(), rest.trim());
        }
    }
    ("Author".to_string(), s)
}

fn strip_markdown_link_title(target: &str) -> &str {
    let trimmed = target.trim();
    let trimmed = trimmed.strip_prefix('<').and_then(|s| s.strip_suffix('>')).unwrap_or(trimmed);
    if let Some((path, _)) = trimmed.split_once(" \"") {
        path.trim()
    } else if let Some((path, _)) = trimmed.split_once(" '") {
        path.trim()
    } else {
        trimmed
    }
}

fn decode_data_uri_image(uri: &str) -> Option<(MediaFormat, Vec<u8>)> {
    let trimmed = uri.trim();
    if trimmed.len() < 11 || !trimmed[..11].eq_ignore_ascii_case("data:image/") {
        return None;
    }
    let after_data = &trimmed[11..];
    let semi = after_data.find(';')?;
    let mime_sub = &after_data[..semi];
    let rest = &after_data[semi..];
    if rest.len() < 8 || !rest[..8].eq_ignore_ascii_case(";base64,") {
        return None;
    }
    let b64 = &rest[8..];
    let format = match mime_sub.to_ascii_lowercase().as_str() {
        "png" => MediaFormat::Png,
        "jpeg" | "jpg" => MediaFormat::Jpeg,
        "gif" => MediaFormat::Gif,
        "bmp" => MediaFormat::Bmp,
        "webp" => MediaFormat::Webp,
        "svg+xml" | "svg" => MediaFormat::Svg,
        "x-emf" | "emf" => MediaFormat::Emf,
        "x-wmf" | "wmf" => MediaFormat::Wmf,
        _ => return None,
    };
    let bytes = decode_base64(b64.trim())?;
    if bytes.is_empty() {
        return None;
    }
    let format = embedded_image_format(&bytes, format)?;
    Some((format, bytes))
}

/// What a picture held in the text itself (a `data:` URI; a picture of a book, which the EPUB reader writes as one) is taken as, or `None` when it is refused (K0188 T10): a raster's
/// bytes have to start as one, and the size they declare has to be inside `image_limit`. The size is the one the decoders would read, or the one in the header when they cannot read it.
/// One that declares no size at all is kept, as a picture in a .docx is (`image_limit::bytes_within`): no decoder here makes pixels of it, and the saved document still has the picture
/// for a program that can.
pub(crate) fn embedded_image_format(bytes: &[u8], format: MediaFormat) -> Option<MediaFormat> {
    if !matches!(format, MediaFormat::Png | MediaFormat::Jpeg | MediaFormat::Gif | MediaFormat::Bmp | MediaFormat::Webp) {
        return Some(format);
    }
    let sniffed = crate::eml_fetch::sniff_raster_media_format(bytes)?;
    let size = crate::image_limit::declared_size(bytes).or_else(|| infer_image_dimensions_px(bytes, sniffed));
    // K0298: the one gate: over the limit is kept when the data can fill its size (it is read shrunk when it is shown).
    size.is_none_or(|(w, h)| crate::image_limit::within(w, h) || crate::image_limit::readable_size(bytes).is_some()).then_some(sniffed)
}

/// A picture the Markdown names (`load_local_image`): the Marp deck reads its pictures as the document does (GitHub #404).
pub(crate) fn load_image_file(url: &str, base_dir: Option<&std::path::Path>) -> Option<(MediaFormat, Vec<u8>)> {
    load_local_image(url, base_dir)
}

/// Single-file byte caps for local Markdown image loads (K0271 D4: OOM & TOCTOU prevention).
#[cfg(not(target_family = "wasm"))]
const MAX_LOCAL_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
#[cfg(not(target_family = "wasm"))]
const MAX_LOCAL_SVG_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum `..` parent-directory segments allowed in a relative local Markdown image path (K0271 D1).
#[cfg(not(target_family = "wasm"))]
const MAX_LOCAL_PARENT_DEPTH: usize = 16;
/// Maximum byte length of a relative local Markdown image path (POSIX `PATH_MAX` = 4096; K0271 D1).
#[cfg(not(target_family = "wasm"))]
const MAX_LOCAL_PATH_BYTES: usize = 4096;

#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalImageFamily {
    Raster,
    Svg,
    Emf,
    Wmf,
}

#[cfg(not(target_family = "wasm"))]
fn local_image_family(format: MediaFormat) -> Option<LocalImageFamily> {
    match format {
        MediaFormat::Png
        | MediaFormat::Jpeg
        | MediaFormat::Gif
        | MediaFormat::Webp
        | MediaFormat::Bmp
        | MediaFormat::Tiff => Some(LocalImageFamily::Raster),
        MediaFormat::Svg => Some(LocalImageFamily::Svg),
        MediaFormat::Emf => Some(LocalImageFamily::Emf),
        MediaFormat::Wmf => Some(LocalImageFamily::Wmf),
        _ => None,
    }
}

/// Single allowlist of local image extensions matching `MediaFormat` & `preload.rs` (K0271 D2).
#[cfg(not(target_family = "wasm"))]
fn allowed_local_image_ext(path: &std::path::Path) -> Option<MediaFormat> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("png") {
        Some(MediaFormat::Png)
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") || ext.eq_ignore_ascii_case("jpe") {
        Some(MediaFormat::Jpeg)
    } else if ext.eq_ignore_ascii_case("gif") {
        Some(MediaFormat::Gif)
    } else if ext.eq_ignore_ascii_case("webp") {
        Some(MediaFormat::Webp)
    } else if ext.eq_ignore_ascii_case("bmp") {
        Some(MediaFormat::Bmp)
    } else if ext.eq_ignore_ascii_case("tif") || ext.eq_ignore_ascii_case("tiff") {
        Some(MediaFormat::Tiff)
    } else if ext.eq_ignore_ascii_case("svg") {
        Some(MediaFormat::Svg)
    } else if ext.eq_ignore_ascii_case("emf") {
        Some(MediaFormat::Emf)
    } else if ext.eq_ignore_ascii_case("wmf") {
        Some(MediaFormat::Wmf)
    } else {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Percent-decode a relative path while rejecting encoded NUL/control bytes and encoded separators (`%2f`, `%5c`).
#[cfg(not(target_family = "wasm"))]
fn percent_decode_local_relative_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() > MAX_LOCAL_PATH_BYTES {
        return None;
    }
    // limit-ok: `bytes.len()` is capped at `MAX_LOCAL_PATH_BYTES` (4096, POSIX PATH_MAX) above.
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            let decoded = (hi << 4) | lo;
            if decoded <= 0x1F || decoded == 0x7F || decoded == b'/' || decoded == b'\\' {
                return None;
            }
            out.push(decoded);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Reject URI schemes (case-insensitive), POSIX/Windows absolute paths, drive-relative paths (`C:foo`),
/// UNC/device paths (`\\...`, `//...`, `\\?\...`, `\\.\...`), NUL bytes, and ASCII control characters (K0271 D1).
#[cfg(not(target_family = "wasm"))]
fn is_disallowed_local_path_syntax(s: &str) -> bool {
    if s.is_empty() || s.bytes().any(|b| b <= 0x1F || b == 0x7F) {
        return true;
    }
    if s.starts_with('/') || s.starts_with('\\') {
        return true;
    }
    let bytes = s.as_bytes();
    // Windows drive prefix (`C:\...`, `C:/...`, `C:a.png`, `c:../a.png`).
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    // Any URI scheme (`^[A-Za-z][A-Za-z0-9+.-]+:`) before the first path separator.
    let first_sep = s.find(['/', '\\']).unwrap_or(s.len());
    if let Some(colon) = s[..first_sep].find(':')
        && colon >= 1
    {
        let scheme = &bytes[..colon];
        if scheme[0].is_ascii_alphabetic()
            && scheme[1..].iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return true;
        }
    }
    false
}

/// Sniff raster image format strictly from magic bytes (no extension fallback, K0271 D2).
#[cfg(not(target_family = "wasm"))]
fn sniff_local_raster_format(bytes: &[u8]) -> Option<MediaFormat> {
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        Some(MediaFormat::Png)
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some(MediaFormat::Jpeg)
    } else if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        Some(MediaFormat::Gif)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(MediaFormat::Webp)
    } else if bytes.len() >= 26 && &bytes[..2] == b"BM" {
        let dib_size = u32::from_le_bytes(bytes[14..18].try_into().ok()?);
        matches!(dib_size, 12 | 40 | 52 | 56 | 108 | 124).then_some(MediaFormat::Bmp)
    } else if bytes.len() >= 8 && (&bytes[..4] == b"II*\0" || &bytes[..4] == b"MM\0*") {
        Some(MediaFormat::Tiff)
    } else {
        None
    }
}

#[cfg(not(target_family = "wasm"))]
fn is_valid_emf_header(bytes: &[u8]) -> bool {
    bytes.len() >= 44 && &bytes[0..4] == b"\x01\x00\x00\x00" && &bytes[40..44] == b" EMF"
}

#[cfg(not(target_family = "wasm"))]
fn is_valid_wmf_header(bytes: &[u8]) -> bool {
    (bytes.len() >= 22 && &bytes[0..4] == b"\xD7\xCD\xC6\x9A")
        || (bytes.len() >= 18 && (&bytes[0..4] == b"\x01\x00\x09\x00" || &bytes[0..4] == b"\x02\x00\x09\x00"))
}

/// ASCII case-insensitive substring check without allocating a lowercase copy.
fn contains_ascii_case_insensitive(haystack: &str, needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle_lower.len())
        .any(|w| w.iter().zip(needle_lower).all(|(&a, &b)| a.to_ascii_lowercase() == b))
}

/// Parse an SVG XML document safely (rejecting NUL bytes and `<!ENTITY` declarations, allowing benign
/// `<!DOCTYPE svg PUBLIC ...>` headers found in standard vector editors without network fetches).
pub(crate) fn parse_safe_svg_xml(bytes: &[u8]) -> Option<roxmltree::Document<'_>> {
    if bytes.is_empty() || bytes.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let trimmed = text.strip_prefix('\u{FEFF}').unwrap_or(text).trim_start();
    if !trimmed.starts_with('<') {
        return None;
    }
    if contains_ascii_case_insensitive(trimmed, b"<!entity") {
        return None;
    }
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(trimmed, opts).ok()?;
    if doc.root_element().tag_name().name() != "svg" {
        return None;
    }
    Some(doc)
}

/// Strict local SVG safety validation (K0271 D3): size cap, UTF-8/no-NUL, no `<!ENTITY`,
/// valid XML with root `<svg>`, no `<script>` elements, and no `javascript:`/`vbscript:`/`file:` attribute URIs.
#[cfg(not(target_family = "wasm"))]
fn is_valid_safe_local_svg(bytes: &[u8]) -> bool {
    if (bytes.len() as u64) > MAX_LOCAL_SVG_BYTES {
        return false;
    }
    let Some(doc) = parse_safe_svg_xml(bytes) else {
        return false;
    };
    for node in doc.descendants() {
        if !node.is_element() {
            continue;
        }
        if node.tag_name().name().eq_ignore_ascii_case("script") {
            return false;
        }
        for attr in node.attributes() {
            // Stack-only prefix scan (zero heap allocation on large `<path d="...">` attributes).
            let mut prefix = [0u8; 16];
            let mut n = 0usize;
            for &b in attr.value().as_bytes() {
                if b.is_ascii_control() || b.is_ascii_whitespace() {
                    continue;
                }
                prefix[n] = b.to_ascii_lowercase();
                n += 1;
                if n == prefix.len() {
                    break;
                }
            }
            let head = &prefix[..n];
            // host-lint-allow: rejecting dangerous javascript: scheme in local SVG attribute scan (K0271 D2/D4)
            if head.starts_with(b"javascript:") || head.starts_with(b"vbscript:") || head.starts_with(b"file:") {
                return false;
            }
        }
    }
    true
}

/// Double-validate local image bytes against the allowlisted link/target extensions (AND condition, K0271 D2/D4).
/// Raster images allow raster-to-raster format sniff (returning the real sniffed format) and require `image_limit::within`.
/// SVG/raster cross-spoofing and all non-matching headers are strictly rejected.
#[cfg(not(target_family = "wasm"))]
fn validate_local_image_bytes(bytes: &[u8], ext_fmt: MediaFormat, target_ext_fmt: MediaFormat) -> Option<MediaFormat> {
    let family = local_image_family(ext_fmt)?;
    if local_image_family(target_ext_fmt)? != family {
        return None;
    }
    match family {
        LocalImageFamily::Raster => {
            let sniffed = sniff_local_raster_format(bytes)?;
            // The one gate (K0298: a picture over the limit that its data can fill is kept, and read shrunk when it is shown).
            crate::image_limit::readable_size(bytes)?;
            Some(sniffed)
        }
        LocalImageFamily::Svg => is_valid_safe_local_svg(bytes).then_some(MediaFormat::Svg),
        LocalImageFamily::Emf => is_valid_emf_header(bytes).then_some(MediaFormat::Emf),
        LocalImageFamily::Wmf => is_valid_wmf_header(bytes).then_some(MediaFormat::Wmf),
    }
}

/// Load a relative local image path against `base_dir` (non-WASM only, K0271).
/// Parent-directory relative paths (`../asset/...`) are permitted under a 5-stage defense-in-depth pipeline:
/// 1) relative-path syntax check (no URI schemes, absolute/drive/UNC/control/NUL/encoded-separator paths),
/// 2) link + canonicalized-target extension allowlist check,
/// 3) regular-file & byte-size cap check (pre-open + opened-fd + `Read::take` TOCTOU guard),
/// 4) extension AND magic-byte / safe-SVG structure double validation,
/// 5) raster pixel-bomb limit (`image_limit::within`).
#[cfg(not(target_family = "wasm"))]
fn load_local_image(url: &str, base_dir: Option<&std::path::Path>) -> Option<(MediaFormat, Vec<u8>)> {
    use std::io::Read as _;

    let base_dir = base_dir?;
    let clean = url.split(['?', '#']).next().unwrap_or(url).trim();
    if is_disallowed_local_path_syntax(clean) {
        return None;
    }
    let decoded = percent_decode_local_relative_path(clean)?;
    if is_disallowed_local_path_syntax(&decoded) {
        return None;
    }
    let normalized = decoded.replace('\\', "/");
    if is_disallowed_local_path_syntax(&normalized) || normalized.ends_with('/') {
        return None;
    }
    let rel = std::path::Path::new(&normalized);
    if rel.is_absolute() || rel.has_root() {
        return None;
    }
    let mut parent_depth = 0usize;
    for comp in rel.components() {
        match comp {
            std::path::Component::Prefix(_) | std::path::Component::RootDir => return None,
            std::path::Component::ParentDir => {
                parent_depth += 1;
                if parent_depth > MAX_LOCAL_PARENT_DEPTH {
                    return None;
                }
            }
            std::path::Component::CurDir | std::path::Component::Normal(_) => {}
        }
    }
    let ext_fmt = allowed_local_image_ext(rel)?;
    let candidate = base_dir.join(rel);
    let canon_file = std::fs::canonicalize(&candidate).ok()?;
    let target_ext_fmt = allowed_local_image_ext(&canon_file)?;
    if local_image_family(ext_fmt)? != local_image_family(target_ext_fmt)? {
        return None;
    }
    let max_bytes = if target_ext_fmt == MediaFormat::Svg { MAX_LOCAL_SVG_BYTES } else { MAX_LOCAL_IMAGE_BYTES };
    // Inspect metadata BEFORE `File::open` so FIFOs/devices/directories/oversized files are never opened.
    let pre_meta = std::fs::metadata(&canon_file).ok()?;
    if !pre_meta.is_file() || pre_meta.len() == 0 || pre_meta.len() > max_bytes {
        return None;
    }
    let file = std::fs::File::open(&canon_file).ok()?;
    let fd_meta = file.metadata().ok()?;
    if !fd_meta.is_file() || fd_meta.len() == 0 || fd_meta.len() > max_bytes {
        return None;
    }
    let mut bytes = Vec::with_capacity((fd_meta.len().min(1024 * 1024)) as usize);
    file.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() || (bytes.len() as u64) > max_bytes {
        return None;
    }
    let format = validate_local_image_bytes(&bytes, ext_fmt, target_ext_fmt)?;
    Some((format, bytes))
}

#[cfg(target_family = "wasm")]
fn load_local_image(_url: &str, _base_dir: Option<&std::path::Path>) -> Option<(MediaFormat, Vec<u8>)> {
    None
}

fn parse_svg_length_px(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s == "auto" || s.ends_with('%') {
        return None;
    }
    let px = if let Some(v) = s.strip_suffix("px") {
        v.trim().parse::<f64>().ok()?
    } else if let Some(v) = s.strip_suffix("pt") {
        v.trim().parse::<f64>().ok()? * (96.0 / 72.0)
    } else if let Some(v) = s.strip_suffix("in") {
        v.trim().parse::<f64>().ok()? * 96.0
    } else if let Some(v) = s.strip_suffix("cm") {
        v.trim().parse::<f64>().ok()? * (96.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm") {
        v.trim().parse::<f64>().ok()? * (96.0 / 25.4)
    } else {
        s.parse::<f64>().ok()?
    };
    (px.is_finite() && px > 0.0).then_some(px)
}

fn infer_svg_dimensions_px(data: &[u8]) -> Option<(u32, u32)> {
    let doc = parse_safe_svg_xml(data)?;
    let root = doc.root_element();
    if let (Some(w), Some(h)) = (
        root.attribute("width").and_then(parse_svg_length_px),
        root.attribute("height").and_then(parse_svg_length_px),
    ) {
        return Some((w.round().clamp(1.0, u32::MAX as f64) as u32, h.round().clamp(1.0, u32::MAX as f64) as u32));
    }
    let vb = root.attribute("viewBox")?;
    let mut nums = vb.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|s| !s.is_empty());
    let _min_x: f64 = nums.next()?.parse().ok()?;
    let _min_y: f64 = nums.next()?.parse().ok()?;
    let w: f64 = nums.next()?.parse().ok()?;
    let h: f64 = nums.next()?.parse().ok()?;
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        Some((w.round().clamp(1.0, u32::MAX as f64) as u32, h.round().clamp(1.0, u32::MAX as f64) as u32))
    } else {
        None
    }
}

pub(crate) fn infer_image_dimensions_px(data: &[u8], format: MediaFormat) -> Option<(u32, u32)> {
    match format {
        MediaFormat::Png if data.len() >= 24 && data.starts_with(b"\x89PNG\r\n\x1a\n") => {
            let w = u32::from_be_bytes(data[16..20].try_into().ok()?);
            let h = u32::from_be_bytes(data[20..24].try_into().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        }
        MediaFormat::Gif if data.len() >= 10 && (data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")) => {
            let w = u16::from_le_bytes(data[6..8].try_into().ok()?) as u32;
            let h = u16::from_le_bytes(data[8..10].try_into().ok()?) as u32;
            (w > 0 && h > 0).then_some((w, h))
        }
        MediaFormat::Bmp if data.len() >= 26 && data.starts_with(b"BM") => {
            let w = i32::from_le_bytes(data[18..22].try_into().ok()?).unsigned_abs();
            let h = i32::from_le_bytes(data[22..26].try_into().ok()?).unsigned_abs();
            (w > 0 && h > 0).then_some((w, h))
        }
        MediaFormat::Jpeg | MediaFormat::Webp | MediaFormat::Tiff => {
            crate::image_limit::declared_size(data).filter(|&(w, h)| w > 0 && h > 0)
        }
        MediaFormat::Svg => infer_svg_dimensions_px(data),
        _ => None,
    }
}

fn resolve_image_size(data: &[u8], format: MediaFormat, explicit_w: Option<Emu>, explicit_h: Option<Emu>) -> EmuSize {
    match (explicit_w, explicit_h) {
        (Some(w), Some(h)) => EmuSize::new(w, h),
        (Some(w), None) => {
            let h = infer_image_dimensions_px(data, format)
                .map(|(pw, ph)| ((w as f64) * (ph as f64) / (pw as f64)).round() as Emu)
                .unwrap_or(w * 2 / 3);
            EmuSize::new(w, h.max(EMU_PER_PT * 10))
        }
        (None, Some(h)) => {
            let w = infer_image_dimensions_px(data, format)
                .map(|(pw, ph)| ((h as f64) * (pw as f64) / (ph as f64)).round() as Emu)
                .unwrap_or(h * 3 / 2);
            EmuSize::new(w.max(EMU_PER_PT * 10), h)
        }
        (None, None) => {
            if let Some((pw, ph)) = infer_image_dimensions_px(data, format) {
                // Assume 96 DPI (9525 EMU per px), capped to 5 inches wide.
                let max_w = 5 * EMU_PER_INCH;
                let mut w = pw as Emu * 9_525;
                let mut h = ph as Emu * 9_525;
                if w > max_w {
                    h = ((h as f64) * (max_w as f64) / (w as f64)).round() as Emu;
                    w = max_w;
                }
                EmuSize::new(w.max(EMU_PER_PT * 10), h.max(EMU_PER_PT * 10))
            } else {
                EmuSize::new(3 * EMU_PER_INCH, 2 * EMU_PER_INCH)
            }
        }
    }
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    // limit-ok: the columns of a table of the text in memory
    let mut out = Vec::with_capacity(cleaned.len() * 3 / 4);
    let mut chunks = cleaned.chunks(4);
    for chunk in &mut chunks {
        match chunk.len() {
            4 => {
                let (a, b, c, d) = (val(chunk[0])?, val(chunk[1])?, val(chunk[2])?, val(chunk[3])?);
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
                out.push((c << 6) | d);
            }
            3 => {
                let (a, b, c) = (val(chunk[0])?, val(chunk[1])?, val(chunk[2])?);
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
            }
            2 => {
                let (a, b) = (val(chunk[0])?, val(chunk[1])?);
                out.push((a << 2) | (b >> 4));
            }
            _ => return None,
        }
    }
    Some(out)
}

fn encode_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    // limit-ok: the columns of a table of the text in memory
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

// ============================================================================
// Serializer (FlowDocument -> Deterministic Rich Markdown)
// ============================================================================

/// Export a [`FlowDocument`] and its media to deterministic Rich Markdown.
pub fn export_markdown(doc: &FlowDocument, media: &[Media]) -> String {
    export_markdown_with_sink(doc, media, None)
}

fn export_markdown_with_sink(
    doc: &FlowDocument,
    media: &[Media],
    mut sink: Option<&mut migrate::StructuredExportSink>,
) -> String {
    reset_list_state();
    let mut out = String::new();

    // 1. YAML Frontmatter (written when metadata, non-default page setup, headers/footers, or watermark exist)
    let fm = serialize_frontmatter(doc);
    if !fm.is_empty() {
        out.push_str("---\n");
        out.push_str(&fm);
        out.push_str("---\n\n");
    }

    let comments_by_id: HashMap<u32, &Comment> = doc.comments.iter().map(|c| (c.id, c)).collect();
    let callout_map = callout::decode_callout_metas(doc);

    // 2. Body blocks
    let form_layout = document_has_form_fields(doc);
    serialize_body_blocks(
        &doc.body,
        doc,
        media,
        &comments_by_id,
        &callout_map,
        &mut out,
        form_layout,
        sink.as_deref_mut(),
        0,
    );

    // 3. Footnotes
    if !doc.footnotes.is_empty() {
        if !out.ends_with("\n\n") && !out.is_empty() {
            out.push('\n');
        }
        for note in &doc.footnotes {
            let mut note_md = String::new();
            for b in &note.blocks {
                if let Block::Paragraph(p) = b {
                    let runs: Vec<FlowRun> = p
                        .runs
                        .iter()
                        .skip_while(|r| {
                            matches!(r.kind, FlowRunKind::NoteMark)
                                || matches!(&r.kind, FlowRunKind::Text(t) if t == " ")
                        })
                        .cloned()
                        .collect();
                    note_md.push_str(&serialize_runs_with_sink(&runs, media, &comments_by_id, sink.as_deref_mut()));
                }
            }
            out.push_str(&format!("[^{}]: {}\n", note.id, note_md.trim()));
        }
    }

    // (Only the line ends: the last line may be a block kept as source, whose trailing spaces are its own.)
    let trimmed = out.trim_end_matches(['\n', '\r']);
    if trimmed.trim().is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

fn serialize_frontmatter(doc: &FlowDocument) -> String {
    if let Some(raw) = callout::get_custom_text_prop(doc, callout::FRONTMATTER_CUSTOM_PROP).filter(|s| !s.is_empty())
        && let Ok(read) = open_markdown(format!("---\n{raw}\n---\n").into_bytes())
        && let Some(read) = read.presentation.flow.as_deref()
    {
        return frontmatter::updated(raw, read, doc, document_has_form_fields(doc));
    }
    serialize_frontmatter_generated(doc)
}

fn style_set_name(preset: StyleSetPreset) -> &'static str {
    match preset {
        StyleSetPreset::Default => "default",
        StyleSetPreset::Casual => "casual",
        StyleSetPreset::Centered => "centered",
        StyleSetPreset::Formal => "formal",
        StyleSetPreset::Elegant => "elegant",
        StyleSetPreset::Modern => "modern",
        StyleSetPreset::Simple => "simple",
        StyleSetPreset::Minimalist => "minimalist",
    }
}

fn paragraph_spacing_name(preset: ParagraphSpacingPreset) -> &'static str {
    match preset {
        ParagraphSpacingPreset::Default => "default",
        ParagraphSpacingPreset::NoSpace => "no_space",
        ParagraphSpacingPreset::Compact => "compact",
        ParagraphSpacingPreset::Tight => "tight",
        ParagraphSpacingPreset::Open => "open",
        ParagraphSpacingPreset::Relaxed => "relaxed",
        ParagraphSpacingPreset::Double => "double",
    }
}

fn serialize_frontmatter_generated(doc: &FlowDocument) -> String {
    let mut lines = Vec::new();
    let props: &DocProperties = &doc.properties;
    if let Some(title) = props.title.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("title: {}", quote_yaml_if_needed(title)));
    }
    if let Some(subject) = props.subject.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("subtitle: {}", quote_yaml_if_needed(subject)));
    }
    if let Some(creator) = props.creator.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("author: {}", quote_yaml_if_needed(creator)));
    }
    if let Some(keywords) = props.keywords.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("keywords: {}", quote_yaml_if_needed(keywords)));
    }
    if let Some(description) = props.description.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!(
            "description: {}",
            quote_yaml_if_needed(description)
        ));
    }
    if let Some(category) = props.category.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("category: {}", quote_yaml_if_needed(category)));
    }
    if let Some(company) = props.company.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("company: {}", quote_yaml_if_needed(company)));
    }
    if let Some(lang) = props.language.as_deref().filter(|s| !s.is_empty()) {
        lines.push(format!("lang: {}", quote_yaml_if_needed(lang)));
    }

    if document_has_form_fields(doc) {
        lines.push(format!("page_grid: {}", doc.page.doc_grid_type.ooxml()));
        if let Some(pitch) = doc.page.line_pitch {
            lines.push(format!("page_line_pitch: {:.2}pt", pitch as f64 / 12700.0));
        }
        if let Some(space) = doc.page.char_space {
            lines.push(format!("page_char_space_4096pt: {}", (space as f64 * 4096.0 / 12700.0).round() as i64));
        }
        for (side, length) in [("top", doc.page.top), ("right", doc.page.right), ("bottom", doc.page.bottom), ("left", doc.page.left)] {
            lines.push(format!("margin_{side}: {:.2}pt", length as f64 / 12700.0));
        }
        if let Some(normal) = doc.styles.default_paragraph.as_ref().and_then(|id| doc.styles.styles.get(id)) {
            if let Some(font) = &normal.run.font {
                lines.push(format!("font: {}", quote_yaml_if_needed(font)));
            }
            if let Some(font) = &normal.run.east_asian_font {
                lines.push(format!("east_asian_font: {}", quote_yaml_if_needed(font)));
            }
            if let Some(size) = normal.run.size {
                lines.push(format!("font_size: {:.2}pt", f64::from(size) / 100.0));
            }
        }
    }

    let default_page = PageSetup::default();
    let is_landscape = doc.page.size.width > doc.page.size.height;
    let (short_side, long_side) = (
        doc.page.size.width.min(doc.page.size.height),
        doc.page.size.width.max(doc.page.size.height),
    );
    if (short_side, long_side) != (default_page.size.width, default_page.size.height) {
        if let Some(name) = paper_size_name(short_side, long_side) {
            lines.push(format!("size: {name}"));
        }
    }
    if is_landscape {
        lines.push("orientation: landscape".to_string());
    }
    if doc.page.columns.count > 1 {
        lines.push(format!("columns: {}", doc.page.columns.count));
        if doc.page.columns.separator {
            lines.push("column_separator: true".to_string());
        }
    }
    if doc.page.direction == CellDirection::TbRl {
        lines.push("direction: vertical".to_string());
    }
    if let Some(ln) = &doc.page.line_numbers {
        let mode = if ln.restart == LineNumberRestart::Continuous {
            "continuous"
        } else {
            "true"
        };
        lines.push(format!("line_numbers: {mode}"));
    }
    if let Some(preset) = doc.style_set_preset {
        let name = style_set_name(preset);
        lines.push(format!("style_set: {name}"));
    }
    if let Some(preset) = doc.paragraph_spacing_preset {
        let name = paragraph_spacing_name(preset);
        lines.push(format!("paragraph_spacing: {name}"));
    }
    if !doc.linked[0] && !doc.header.is_empty() {
        let h_text = serialize_header_footer(&doc.header);
        if !h_text.is_empty() {
            lines.push(format!("header: {}", quote_yaml_if_needed(&h_text)));
        }
    }
    if !doc.linked[1] && !doc.footer.is_empty() {
        let f_text = serialize_header_footer(&doc.footer);
        if !f_text.is_empty() {
            lines.push(format!("footer: {}", quote_yaml_if_needed(&f_text)));
        }
    }
    if let Some(wm) = &doc.watermark {
        lines.push(format!("watermark: {}", quote_yaml_if_needed(&wm.text)));
    }
    if let Some(pc) = doc.page_color {
        lines.push(format!("page_color: \"#{:06X}\"", pc.0));
    }
    if doc.track_changes {
        lines.push("track_changes: true".to_string());
    }

    if lines.is_empty() {
        String::new()
    } else {
        let mut s = lines.join("\n");
        s.push('\n');
        s
    }
}

fn serialize_header_footer(blocks: &[Block]) -> String {
    let mut s = String::new();
    for b in blocks {
        if let Block::Paragraph(p) = b {
            for r in &p.runs {
                match &r.kind {
                    FlowRunKind::Text(t) => s.push_str(t),
                    FlowRunKind::PageNumber => s.push_str("{page}"),
                    FlowRunKind::FileName(_) => s.push_str("{filename}"),
                    _ => {}
                }
            }
        }
    }
    s
}

fn quote_yaml_if_needed(s: &str) -> String {
    if s.contains(':')
        || s.contains('#')
        || s.contains('{')
        || s.contains('}')
        || s.contains('[')
        || s.contains(']')
        || s.starts_with(' ')
        || s.ends_with(' ')
    {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

fn paper_size_name(short: Emu, long: Emu) -> Option<&'static str> {
    let near = |a: Emu, b: Emu| (a - b).abs() < 50_000;
    let mm = |v: f64| (v * EMU_PER_MM).round() as Emu;
    if near(short, mm(297.0)) && near(long, mm(420.0)) {
        Some("A3")
    } else if near(short, 11_906 * 635) && near(long, 16_838 * 635) {
        Some("A4")
    } else if near(short, mm(148.0)) && near(long, mm(210.0)) {
        Some("A5")
    } else if near(short, mm(182.0)) && near(long, mm(257.0)) {
        Some("B5")
    } else if near(short, mm(257.0)) && near(long, mm(364.0)) {
        Some("B4")
    } else if near(short, 8 * EMU_PER_INCH + EMU_PER_INCH / 2) && near(long, 11 * EMU_PER_INCH) {
        Some("Letter")
    } else if near(short, 8 * EMU_PER_INCH + EMU_PER_INCH / 2) && near(long, 14 * EMU_PER_INCH) {
        Some("Legal")
    } else {
        None
    }
}

fn document_has_form_fields(doc: &FlowDocument) -> bool {
    ibis_doc_model::flow_command::all_paragraphs(doc).iter().any(|paragraph| paragraph.runs.iter().any(|run| form_field_id(run).is_some()))
}

/// Whether a paragraph is a callout title whose visible text was not modified from its implicit default.
fn is_unchanged_implicit_callout_title(p: &FlowParagraph, implicit: &str) -> bool {
    if p.text() != implicit {
        return false;
    }
    p.runs.iter().all(|r| {
        matches!(r.kind, FlowRunKind::Text(_))
            && r.link.is_none()
            && r.format.bold.is_none()
            && r.format.italic.is_none()
            && r.format.strike.is_none()
            && r.format.underline.is_none()
            && !is_code_run(r)
            && !is_kbd_run(&r.format)
    })
}

fn serialize_body_blocks(
    blocks: &[Block],
    doc: &FlowDocument,
    media: &[Media],
    comments_by_id: &HashMap<u32, &Comment>,
    callout_map: &HashMap<u32, callout::CalloutMeta>,
    out: &mut String,
    form_layout: bool,
    mut sink: Option<&mut migrate::StructuredExportSink>,
    min_callout_depth: u8,
) {
    let mut prev_was_list = false;
    let mut i = 0;
    while i < blocks.len() {
        let block = &blocks[i];

        // Collapse TOC field blocks back to `[[toc]]`
        if let Block::Paragraph(p) = block {
            if p.field_start
                .as_deref()
                .is_some_and(|f| f.trim_start().starts_with("TOC"))
            {
                if prev_was_list {
                    out.push('\n');
                    prev_was_list = false;
                }
                out.push_str("[[toc]]\n\n");
                while i < blocks.len() {
                    let is_end = matches!(&blocks[i], Block::Paragraph(ep) if ep.field_end);
                    i += 1;
                    if is_end {
                        break;
                    }
                }
                continue;
            }
        }

        // Obsidian Callout / multi-block Alert (`> [!kind][+|-][ title]`)
        if let Block::Paragraph(p) = block
            && let Some(cid) = callout::callout_bookmark_id(p)
            && let Some(meta) = callout_map.get(&cid)
            && meta.depth >= min_callout_depth.max(1)
        {
            let is_list_cont = min_callout_depth == 0 && meta.list_continue.is_some();
            if prev_was_list && !is_list_cont && !out.ends_with("\n\n") {
                out.push('\n');
            }
            let under = if is_list_cont {
                list_column(true)
            } else {
                if min_callout_depth == 0 {
                    reset_list_state();
                }
                String::new()
            };

            let fold = match meta.fold {
                Some('+') => "+",
                Some('-') => "-",
                _ => "",
            };
            let mut callout_md = String::new();
            let header_line = match &meta.implicit_title {
                Some(imp) if is_unchanged_implicit_callout_title(p, imp) => {
                    format!("> [!{}]{fold}\n", meta.kind)
                }
                _ => {
                    let title_md =
                        serialize_runs_with_sink(&p.runs, media, comments_by_id, sink.as_deref_mut());
                    if title_md.is_empty() {
                        format!("> [!{}]{fold}\n", meta.kind)
                    } else {
                        format!("> [!{}]{fold} {title_md}\n", meta.kind)
                    }
                }
            };
            callout_md.push_str(&header_line);

            let body_start = i + 1;
            let mut end = body_start;
            while end < blocks.len() {
                let d = callout::callout_depth_of_block(&blocks[end]);
                if d < meta.depth {
                    break;
                }
                if d == meta.depth
                    && let Block::Paragraph(bp) = &blocks[end]
                    && let Some(next_cid) = callout::callout_bookmark_id(bp)
                    && callout_map
                        .get(&next_cid)
                        .is_some_and(|nm| nm.depth == meta.depth)
                {
                    break;
                }
                end += 1;
            }

            if end > body_start {
                let saved_widths = LIST_MARKER_WIDTHS.with(|w| w.borrow().clone());
                let saved_numbers = LIST_NUMBERS.with(|n| n.borrow().clone());
                reset_list_state();
                let mut inner = String::new();
                serialize_body_blocks(
                    &blocks[body_start..end],
                    doc,
                    media,
                    comments_by_id,
                    callout_map,
                    &mut inner,
                    form_layout,
                    sink.as_deref_mut(),
                    meta.depth + 1,
                );
                LIST_MARKER_WIDTHS.with(|w| *w.borrow_mut() = saved_widths);
                LIST_NUMBERS.with(|n| *n.borrow_mut() = saved_numbers);

                let inner_trimmed = inner.trim_end_matches(['\n', '\r']);
                if !inner_trimmed.is_empty() {
                    if meta.blank_after_title {
                        callout_md.push_str(">\n");
                    }
                    for line in inner_trimmed.split('\n') {
                        if line.is_empty() {
                            callout_md.push_str(">\n");
                        } else {
                            callout_md.push_str("> ");
                            callout_md.push_str(line);
                            callout_md.push('\n');
                        }
                    }
                }
            }

            for line in callout_md.lines() {
                if !under.is_empty() {
                    out.push_str(&under);
                }
                out.push_str(line);
                out.push('\n');
            }
            let loose_cont = meta.list_continue.is_none_or(|(_, loose)| loose);
            if !is_list_cont || loose_cont {
                out.push('\n');
            }
            prev_was_list = is_list_cont;
            i = end;
            continue;
        }

        let is_list = matches!(block, Block::Paragraph(p) if p.list.is_some() || p.runs.first().is_some_and(|r| matches!(r.kind, FlowRunKind::CheckBox { .. })) || is_list_continuation(p, doc));
        if prev_was_list && !is_list && !out.ends_with("\n\n") {
            out.push('\n');
        }

        serialize_block(block, doc, media, comments_by_id, out, form_layout, sink.as_deref_mut());
        prev_was_list = is_list;
        i += 1;
    }
}

fn serialize_block(
    block: &Block,
    doc: &FlowDocument,
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
    out: &mut String,
    form_layout: bool,
    sink: Option<&mut migrate::StructuredExportSink>,
) {
    match block {
        Block::Paragraph(p) => serialize_paragraph(p, doc, media, comments, out, form_layout, sink),
        Block::Table(t) => serialize_table(t, media, comments, out, form_layout, sink),
    }
}

/// Forget the lists of the text written before (the numbers and the marker widths are kept between the paragraphs of one text).
fn reset_list_state() {
    LIST_MARKER_WIDTHS.with(|widths| widths.borrow_mut().clear());
    LIST_NUMBERS.with(|numbers| numbers.borrow_mut().clear());
}

/// The spaces that put a line at the column of the text of the list item being written (none unless `under` a list item).
fn list_column(under: bool) -> String {
    if under { LIST_MARKER_WIDTHS.with(|widths| " ".repeat(widths.borrow().iter().sum::<usize>())) } else { String::new() }
}

/// Whether a paragraph goes on under a list item (a `List Continue` style).
fn is_list_continuation(p: &FlowParagraph, doc: &FlowDocument) -> bool {
    if p.style.as_deref().is_some_and(callout::is_callout_list_continue_style_id) {
        return true;
    }
    p.style.as_deref().and_then(|id| doc.styles.styles.get(id)).is_some_and(|s| s.name.starts_with(LIST_CONTINUE_NAME))
}

ibis_tls::thread_local! {
    /// The number the next item of a numbered list is written with, by level: (the list, the number); `None` for a bullet list.
    static LIST_NUMBERS: std::cell::RefCell<Vec<Option<(u32, u32)>>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The widths of the markers of the list items being written, by level (see the list branch of `serialize_paragraph`).
    static LIST_MARKER_WIDTHS: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The runs of a paragraph of a form document with the size of each run in a comment (`FORM_RUN_SIZE`), so that the sizes of a form's text come back.
fn serialize_form_runs(paragraph: &FlowParagraph, media: &[Media], comments: &HashMap<u32, &Comment>, resolved: bool) -> String {
    let mut text = String::new();
    for run in &paragraph.runs {
        let mut run = run.clone();
        if resolved {
            run.format.size = Some(run.style.size);
            run.format.bold = Some(run.style.bold);
            run.format.italic = Some(run.style.italic);
        }
        let piece = serialize_runs(std::slice::from_ref(&run), media, comments);
        if let Some(size) = run.format.size.filter(|_| !piece.is_empty() && !piece.contains('\n')) {
            use std::fmt::Write;
            let _ = write!(text, "{FORM_RUN_SIZE}{size} -->{piece}{FORM_RUN_END}");
        } else {
            text.push_str(&piece);
        }
    }
    text
}

fn serialize_paragraph(
    p: &FlowParagraph,
    doc: &FlowDocument,
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
    out: &mut String,
    form_layout: bool,
    mut sink: Option<&mut migrate::StructuredExportSink>,
) {
    // What is under a list item (`List Continue` styles) is written at the column of the text of the item.
    let continuation = is_list_continuation(p, doc);
    if p.list.is_none() && !continuation {
        LIST_MARKER_WIDTHS.with(|widths| widths.borrow_mut().clear());
        LIST_NUMBERS.with(|numbers| numbers.borrow_mut().clear());
    }

    // 0. A block kept as source (see `guard`): written back as it was.
    if p.style.as_deref().and_then(|id| doc.styles.styles.get(id)).is_some_and(|style| style.name == SOURCE_STYLE_NAME) {
        let mut text = String::new();
        for r in &p.runs {
            match &r.kind {
                FlowRunKind::Text(t) => text.push_str(t),
                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => text.push('\n'),
                FlowRunKind::Tab => text.push('\t'),
                _ => {}
            }
        }
        out.push_str(&text);
        out.push_str("\n\n");
        return;
    }

    // 1. Standalone PageBreak / ColumnBreak
    if p.runs.len() == 1 {
        match &p.runs[0].kind {
            FlowRunKind::PageBreak => {
                out.push_str("\\newpage\n\n");
                return;
            }
            FlowRunKind::ColumnBreak => {
                out.push_str("\\columnbreak\n\n");
                return;
            }
            FlowRunKind::Math { math, display: true, .. } => {
                out.push_str("$$\n");
                out.push_str(&math.to_latex());
                out.push_str("\n$$\n\n");
                return;
            }
            FlowRunKind::Shape(shape) => {
                if let ShapeKind::Chart(chart) = &shape.kind {
                    serialize_chart(chart, out);
                    return;
                }
            }
            FlowRunKind::Picture { look, .. } if look.alt_text.title == "__mermaid__" => {
                out.push_str("```mermaid\n");
                out.push_str(&look.alt_text.description);
                if !look.alt_text.description.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("```\n\n");
                return;
            }
            FlowRunKind::Picture { look, .. }
                if look.alt_text.title == "__plantuml__"
                    || look.alt_text.title.starts_with("__plantuml__:")
                    || look.alt_text.title.strip_prefix("__diagram__:").is_some_and(crate::mermaid::is_diagram_language) =>
            {
                let fence = look
                    .alt_text
                    .title
                    .strip_prefix("__plantuml__:")
                    .or_else(|| look.alt_text.title.strip_prefix("__diagram__:"))
                    .filter(|lang| !lang.is_empty())
                    .unwrap_or("plantuml");
                out.push_str("```");
                out.push_str(fence);
                out.push('\n');
                out.push_str(&look.alt_text.description);
                if !look.alt_text.description.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("```\n\n");
                return;
            }
            _ => {}
        }
    }

    // 2. Horizontal rule (empty paragraph with bottom border only)
    if p.runs.is_empty()
        && p.direct.borders[2].is_some_and(|b| b.is_some())
        && p.direct.borders[0].is_none()
        && p.direct.borders[3].is_none()
    {
        out.push_str("---\n\n");
        return;
    }

    // 3. Fenced code block (shaded + 4 borders + Consolas font)
    if p.direct.shading.is_some_and(|s| s.is_some())
        && p.direct.borders[0].is_some_and(|b| b.is_some())
        && p.direct.borders[2].is_some_and(|b| b.is_some())
    {
        let mut body = String::new();
        for r in &p.runs {
            match &r.kind {
                FlowRunKind::Text(t) => body.push_str(t),
                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => body.push('\n'),
                FlowRunKind::Tab => body.push('\t'),
                _ => {}
            }
        }
        // The fence is longer than any run of backticks that starts a line of the code.
        let mut fence = "```".to_string();
        while body.lines().any(|line| line.trim_start().starts_with(fence.as_str())) {
            fence.push('`');
        }
        // Under a list item every line, the fences included, is at the column of the item's text.
        let indent = if continuation { LIST_MARKER_WIDTHS.with(|widths| " ".repeat(widths.borrow().iter().sum::<usize>())) } else { String::new() };
        let mut written = String::new();
        written.push_str(&fence);
        written.push_str(&fence_info_of(&p.runs).unwrap_or_default());
        written.push('\n');
        if !body.is_empty() {
            written.push_str(&body);
            written.push('\n');
        }
        written.push_str(&fence);
        written.push('\n');
        for line in written.lines() {
            if !line.is_empty() {
                out.push_str(&indent);
            }
            out.push_str(line);
            out.push('\n');
        }
        if !continuation || is_loose_paragraph(&doc.styles, p) {
            out.push('\n');
        }
        return;
    }

    // 4. Blockquote / Alert (left border only)
    if p.direct.borders[3].is_some_and(|b| b.is_some()) && p.direct.borders[0].is_none() {
        if let Some(first_run) = p.runs.first()
            && let FlowRunKind::Text(label) = &first_run.kind
            && let Some((kind, title)) = split_alert_label(label)
            && first_run.format.bold == Some(true)
        {
            match title {
                Some(t) => out.push_str(&format!("> [!{kind}] {t}\n")),
                None => out.push_str(&format!("> [!{kind}]\n")),
            }
            let rest_runs: Vec<FlowRun> = p
                .runs
                .iter()
                .skip(1)
                .skip_while(|r| matches!(r.kind, FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_)))
                .cloned()
                .collect();
            let body = serialize_runs_with_sink(&rest_runs, media, comments, sink.as_deref_mut());
            let under = list_column(continuation);
            for line in body.lines() {
                out.push_str(&under);
                out.push_str("> ");
                out.push_str(line);
                out.push('\n');
            }
            if !continuation || is_loose_paragraph(&doc.styles, p) {
                out.push('\n');
            }
            return;
        }
        let body = serialize_runs_with_sink(&p.runs, media, comments, sink.as_deref_mut());
        let under = list_column(continuation);
        for line in body.lines() {
            out.push_str(&under);
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
        if !continuation || is_loose_paragraph(&doc.styles, p) {
            out.push('\n');
        }
        return;
    }

    let attr_suffix = format_block_attrs(p, form_layout && !p.runs.is_empty() && p.list.is_none());
    let mut serialize_text = |runs: &[FlowRun]| {
        if form_layout {
            let _ = runs;
            serialize_form_runs(p, media, comments, true)
        } else {
            serialize_runs_with_sink(runs, media, comments, sink.as_deref_mut())
        }
    };

    // 5. Heading
    let heading_level = heading_level_of_style(p.style.as_deref(), &doc.styles);

    if let Some(lvl) = heading_level {
        let hashes = "#".repeat(lvl as usize);
        let text = serialize_text(&p.runs);
        out.push_str(&format!("{hashes} {text}{attr_suffix}\n\n"));
        return;
    }

    // 6. Task list item (`FlowRunKind::CheckBox` at start of paragraph)
    if let Some(FlowRun {
        kind: FlowRunKind::CheckBox { checked, .. },
        ..
    }) = p.runs.first()
    {
        let rest_runs: Vec<FlowRun> = p.runs[1..].to_vec();
        let text = serialize_runs_with_sink(&rest_runs, media, comments, sink.as_deref_mut());
        let text = text.strip_prefix(' ').unwrap_or(&text);
        let mark = if *checked { "[x]" } else { "[ ]" };
        out.push_str(&format!("- {mark} {text}{attr_suffix}\n"));
        return;
    }

    // 7. Bullet or Ordered list item
    if let Some(ListRef { num_id, level }) = p.list {
        let is_ordered = doc
            .styles
            .numbering
            .level(num_id, level)
            .is_some_and(|lvl| lvl.format != "bullet");
        // A numbered item is written with its number: the first of a list with the number the list starts at, the next ones one more each.
        let number = is_ordered.then(|| {
            LIST_NUMBERS.with(|numbers| {
                let mut numbers = numbers.borrow_mut();
                numbers.truncate(level as usize + 1);
                while numbers.len() < level as usize + 1 {
                    numbers.push(None);
                }
                let n = match numbers[level as usize] {
                    Some((list, next)) if list == num_id => next,
                    _ => {
                        let numbering = &doc.styles.numbering;
                        let from_override = numbering.nums.get(&num_id).and_then(|n| n.start_overrides.get(&level).copied());
                        from_override.unwrap_or_else(|| numbering.level(num_id, level).map_or(1, |l| l.start))
                    }
                };
                numbers[level as usize] = Some((num_id, n + 1));
                n
            })
        });
        if number.is_none() {
            LIST_NUMBERS.with(|numbers| {
                let mut numbers = numbers.borrow_mut();
                numbers.truncate(level as usize + 1);
                if let Some(slot) = numbers.get_mut(level as usize) {
                    *slot = None;
                }
            });
        }
        let marker = match number {
            Some(n) => format!("{n}."),
            None => "-".to_string(),
        };
        // A nested item is indented by the width of the markers of the items it is in (`- ` is two columns, `1. ` three): less would end the list.
        let indent = LIST_MARKER_WIDTHS.with(|widths| {
            let mut widths = widths.borrow_mut();
            widths.truncate(level as usize);
            while widths.len() < level as usize {
                widths.push(2);
            }
            let indent = widths.iter().sum::<usize>();
            widths.push(marker.chars().count() + 1);
            " ".repeat(indent)
        });
        let text = serialize_text(&p.runs);
        out.push_str(&format!("{indent}{marker} {text}{attr_suffix}\n"));
        if is_loose_paragraph(&doc.styles, p) {
            out.push('\n');
        }
        return;
    }

    // 7b. Optional heading promotion for standalone numbered/article bold paragraphs (#420)
    let in_callout = p.style.as_deref().is_some_and(|id| callout::callout_depth_of_style_id(id) > 0);
    if !continuation
        && !in_callout
        && let Some(level) = (!form_layout)
            .then(|| migrate::promoted_heading_level(p, doc))
            .flatten()
    {
        // Only promote when structured migration enabled `promote_headings`.
        // (Checked via `serialize_runs_with_sink` sink flag; note closure borrows `sink`, so inspect after dropping closure.)
        drop(serialize_text);
        if sink.as_deref().is_some_and(|s| s.promote_headings) {
            let promoted_runs = migrate::runs_without_heading_bold(&p.runs);
            let text = serialize_runs_with_sink(&promoted_runs, media, comments, sink.as_deref_mut());
            let hashes = "#".repeat(level as usize);
            out.push_str(&format!("{hashes} {}{attr_suffix}\n\n", text.trim()));
            return;
        }
        let text = serialize_runs_with_sink(&p.runs, media, comments, sink.as_deref_mut());
        if !text.is_empty() || !attr_suffix.is_empty() {
            out.push_str(&format!("{}{attr_suffix}\n\n", escape_block_starts(&text)));
        }
        return;
    }

    // 8. Normal paragraph
    let text = serialize_text(&p.runs);
    if !text.is_empty() || !attr_suffix.is_empty() {
        if continuation {
            // Under a list item: every line at the column of the item's text; a blank line after it only in a loose list.
            let under = list_column(true);
            let written = format!("{text}{attr_suffix}");
            for line in written.lines() {
                out.push_str(&under);
                out.push_str(line);
                out.push('\n');
            }
            if is_loose_paragraph(&doc.styles, p) {
                out.push('\n');
            }
        } else {
            out.push_str(&format!("{}{attr_suffix}\n\n", escape_block_starts(&text)));
        }
    }
}

fn format_block_attrs(p: &FlowParagraph, form_layout: bool) -> String {
    let mut parts = Vec::new();
    let by_tag = anchors::tag_names(p);
    if let Some(bm) = p.bookmarks.iter().find(|b| {
        !b.starts_with("_Toc")
            && !b.starts_with(callout::CALLOUT_BOOKMARK_PREFIX)
            && !by_tag.contains(b)
            && !(anchors::is_heading(p) && anchors::is_automatic(b, anchors::visible_text(p).trim()))
    }) {
        parts.push(format!("#{bm}"));
    }
    if let Some(align) = p.direct.align {
        match align {
            FlowAlign::Center => parts.push("align=center".to_string()),
            FlowAlign::Right => parts.push("align=right".to_string()),
            FlowAlign::Justify => parts.push("align=justify".to_string()),
            FlowAlign::Distribute => parts.push("align=distribute".to_string()),
            FlowAlign::Left => {}
        }
    }
    if form_layout {
        parts.push(format!("docx-spacing={}", form_spacing_value(p)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {{{}}}", parts.join(" "))
    }
}

fn serialize_table(
    t: &FlowTable,
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
    out: &mut String,
    form_layout: bool,
    mut sink: Option<&mut migrate::StructuredExportSink>,
) {
    if !form_layout && html::serialize_html_table(t, media, comments, out, sink.as_deref_mut()) {
        return;
    }
    if t.rows.is_empty() {
        return;
    }
    let col_count = t.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if col_count == 0 {
        return;
    }

    // The form layout (column widths, row heights, anchors, paragraphs) is kept in comments only in a table of a document that has form fields.
    let form_layout = form_layout
        && t.columns.len() == col_count
        && t.columns.iter().all(|width| (635..=31680 * 635).contains(width))
        && t.rows.iter().flat_map(|row| &row.cells).flat_map(|cell| &cell.blocks).any(|block| {
            matches!(block, Block::Paragraph(paragraph) if paragraph.runs.iter().any(|run| form_field_id(run).is_some()))
        });
    let anchor = t.rows.iter().flat_map(|row| &row.cells).next().map_or(ibis_doc_model::CellAnchor::Top, |cell| cell.anchor);
    let anchor_name = |anchor: ibis_doc_model::CellAnchor| match anchor {
        ibis_doc_model::CellAnchor::Top => "top",
        ibis_doc_model::CellAnchor::Center => "center",
        ibis_doc_model::CellAnchor::Bottom => "bottom",
    };

    let mut format_row = |row_index: usize, row: &FlowRow| -> String {
        let mut head = String::new();
        if form_layout {
            use std::fmt::Write;
            if row_index == 0 {
                let widths = t.columns.iter().map(|width| (width / 635).to_string()).collect::<Vec<_>>().join(",");
                let align = match t.align {
                    FlowAlign::Center => "center",
                    FlowAlign::Right => "right",
                    _ => "left",
                };
                let _ = write!(head, "<!-- docx-table:{widths};{align};{};{} --> ", anchor_name(anchor), row.header);
            }
            match row.height {
                RowHeight::Auto => {}
                RowHeight::AtLeast(height) => {
                    let _ = write!(head, "<!-- docx-row:min={} --> ", height / 635);
                }
                RowHeight::Exact(height) => {
                    let _ = write!(head, "<!-- docx-row:exact={} --> ", height / 635);
                }
            }
        }
        // limit-ok: the columns of a table of the text in memory
        let mut cells: Vec<String> = Vec::with_capacity(col_count);
        let mut column = 0;
        for (index, cell) in row.cells.iter().enumerate() {
            // A cell that spans columns is followed by empty cells (never past the last column, keeping a column for each cell after it).
            let span = (cell.span.max(1) as usize).min(col_count.saturating_sub(column + (row.cells.len() - index - 1)).max(1));
            {
                let mut cell_parts = Vec::new();
                for b in &cell.blocks {
                    if let Block::Paragraph(p) = b {
                        let text = if form_layout {
                            format!("{}{}", form_paragraph_comment(p), serialize_form_runs(p, media, comments, false))
                        } else {
                            serialize_runs_with_sink(&p.runs, media, comments, sink.as_deref_mut())
                        };
                        cell_parts.push(text.replace('\n', "<br>").replace('|', "\\|"));
                    }
                }
                let mut text = cell_parts.join("<br>");
                if form_layout && cell.anchor != anchor {
                    text = format!("<!-- docx-anchor:{} --> {text}", anchor_name(cell.anchor));
                }
                if span > 1 {
                    text.push_str(&format!(" <!-- colspan:{span} -->"));
                }
                match cell.merge {
                    VerticalMerge::Start => text.push_str(" <!-- vmerge:start -->"),
                    VerticalMerge::Continue => text.push_str(" <!-- vmerge:continue -->"),
                    VerticalMerge::None => {}
                }
                cells.push(text);
                for _ in 1..span {
                    cells.push(String::new());
                }
                column += span;
            }
        }
        while column < col_count {
            cells.push(String::new());
            column += 1;
        }
        format!("| {head}{} |\n", cells.join(" | "))
    };

    out.push_str(&format_row(0, &t.rows[0]));

    // Alignment separator row
    // limit-ok: the columns of a table of the text in memory
    let mut sep_cells = Vec::with_capacity(col_count);
    for c_idx in 0..col_count {
        let align = t
            .rows
            .first()
            .and_then(|r| r.cells.get(c_idx))
            .and_then(|c| c.blocks.first())
            .and_then(|b| match b {
                Block::Paragraph(p) => p.direct.align,
                _ => None,
            });
        let marker = match align {
            Some(FlowAlign::Center) => ":---:",
            Some(FlowAlign::Right) => "---:",
            Some(FlowAlign::Left) => ":---",
            _ => "---",
        };
        sep_cells.push(marker);
    }
    out.push_str(&format!("| {} |\n", sep_cells.join(" | ")));

    for (row_index, row) in t.rows.iter().enumerate().skip(1) {
        out.push_str(&format_row(row_index, row));
    }
    out.push('\n');
}

fn serialize_chart(chart: &Chart, out: &mut String) {
    out.push_str("```chart\n");
    let kind_name = match chart.groups.first().map(|g| (&g.kind, g.grouping)) {
        Some((ChartType::Bar { horizontal: false, .. }, Grouping::Standard)) => "column",
        Some((ChartType::Bar { horizontal: false, .. }, Grouping::Stacked)) => "stacked-column",
        Some((ChartType::Bar { horizontal: false, .. }, Grouping::PercentStacked)) => {
            "percent-stacked-column"
        }
        Some((ChartType::Bar { horizontal: true, .. }, Grouping::Standard)) => "bar",
        Some((ChartType::Bar { horizontal: true, .. }, Grouping::Stacked)) => "stacked-bar",
        Some((ChartType::Bar { horizontal: true, .. }, Grouping::PercentStacked)) => {
            "percent-stacked-bar"
        }
        Some((ChartType::Line, _)) => "line",
        Some((ChartType::Area, Grouping::Stacked | Grouping::PercentStacked)) => "stacked-area",
        Some((ChartType::Area, Grouping::Standard)) => "area",
        Some((ChartType::Pie { .. }, _)) => "pie",
        Some((ChartType::Doughnut { .. }, _)) => "doughnut",
        Some((ChartType::Radar { .. }, _)) => "radar",
        Some((ChartType::Scatter { .. }, _)) => "scatter",
        _ => "column",
    };
    out.push_str(&format!("type: {kind_name}\n"));
    if let Some(title) = &chart.title
        && !title.text.is_empty()
    {
        out.push_str(&format!("title: {}\n", quote_yaml_if_needed(&title.text)));
    }
    let all_series: Vec<&Series> = chart.groups.iter().flat_map(|g| &g.series).collect();
    if let Some(first) = all_series.first()
        && !first.categories.is_empty()
    {
        let cats: Vec<String> = first
            .categories
            .iter()
            .map(|c| quote_yaml_if_needed(c))
            .collect();
        out.push_str(&format!("categories: [{}]\n", cats.join(", ")));
    }
    if !all_series.is_empty() {
        out.push_str("series:\n");
        for s in all_series {
            let vals: Vec<String> = s
                .values
                .iter()
                .map(|v| match v {
                    Some(Number(n)) => {
                        if (*n - n.round()).abs() < 1e-9 {
                            format!("{}", *n as i64)
                        } else {
                            format!("{n}")
                        }
                    }
                    None => "0".to_string(),
                })
                .collect();
            out.push_str(&format!(
                "  - name: {}, values: [{}]\n",
                quote_yaml_if_needed(&s.name),
                vals.join(", ")
            ));
        }
    }
    out.push_str("```\n\n");
}

/// The ID of the form field a run is (a plain-text content control tagged `ibis.form.<ID>`).
fn form_field_id(run: &FlowRun) -> Option<&str> {
    if !matches!(run.kind, FlowRunKind::PlainText { .. }) {
        return None;
    }
    let id = run.control.as_ref()?.tag.strip_prefix(crate::form_template::PREFIX)?;
    crate::form_template::valid_field_id(id).then_some(id)
}

/// The text of a paragraph with a backslash before what would start a block at the start of a line (`* `, `+ `, `- `, `> `, `#`, `1. `), so that it reads back as text.
fn escape_block_starts(text: &str) -> String {
    let mut out = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let first = line.chars().next();
        let rest = line.get(1..).unwrap_or("");
        let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
        if matches!(first, Some('*' | '+' | '-')) && (rest.starts_with(' ') || rest.is_empty()) || first == Some('>') {
            out.push('\\');
            out.push_str(line);
        } else if first == Some('#') && line.trim_start_matches('#').starts_with(' ') && line.len() - line.trim_start_matches('#').len() <= 6 {
            out.push('\\');
            out.push_str(line);
        } else if (1..=9).contains(&digits) && matches!(line[digits..].chars().next(), Some('.' | ')')) && line[digits + 1..].starts_with(' ') {
            out.push_str(&line[..digits]);
            out.push('\\');
            out.push_str(&line[digits..]);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The typeface of code (an inline span, a block): the one Word's own code styles have (HTML コード, HTML 書式付き, HTML タイプライター: Courier New, Word 365 COM `Style.Font.NameAscii`;
/// GitHub issue #329: Consolas, which a Mac does not have, was drawn as a serif). Documents written with Consolas before are still read as code.
pub const CODE_FONT: &str = "Courier New";
const KBD_BG: Rgb = Rgb(0xEBEDF0);
const KBD_BORDER: Rgb = Rgb(0xB8C0CC);

fn strip_nested_kbd_tags(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(pos) = ext::find_ascii_ci(rest, "<kbd>") {
        out.push_str(&rest[..pos]);
        rest = &rest[pos + 5..];
    }
    out.push_str(rest);
    out
}

fn split_alert_label(label: &str) -> Option<(&str, Option<&str>)> {
    for kind in ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"] {
        if label == kind {
            return Some((kind, None));
        }
        if let Some(title) = label.strip_prefix(kind).and_then(|r| r.strip_prefix(": ")) {
            return Some((kind, Some(title)));
        }
    }
    None
}

/// Whether `font` is a typeface code is set in (`CODE_FONT`, or the Consolas earlier versions wrote).
pub fn is_code_font(font: Option<&str>) -> bool {
    matches!(font, Some(CODE_FONT | "Consolas"))
}

/// Whether a run is an inline keytop (`<kbd>...</kbd>`, #421).
fn is_kbd_run(fmt: &RunFormat) -> bool {
    is_code_font(fmt.font.as_deref())
        && fmt.highlight == Some(Some(KBD_BG))
        && fmt.border.is_some_and(|b| b.is_some())
}

/// Whether a run is an inline code span (see `format_text_run`).
fn is_code_run(run: &FlowRun) -> bool {
    matches!(run.kind, FlowRunKind::Text(_))
        && !is_kbd_run(&run.format)
        && is_code_font(run.format.font.as_deref())
        && run.format.highlight.is_some_and(|h| h.is_some())
}

/// A stretch of runs from `start` that is bold or italic as a whole, with inline code, links, or balanced inline
/// HTML tags (`<i>`, `<u>`, `<span>`, `<a href>`, etc.) inside it: how far it goes, and the Markdown of it written
/// as one span. `None` when the runs at `start` are not such a stretch (the pieces then each carry their own marks).
fn emphasised_group(runs: &[FlowRun], start: usize) -> Option<(usize, String)> {
    let plain = |run: &FlowRun, inner_html: &html::HtmlSerializeState| {
        let f = &run.format;
        run.revision.is_none()
            && (f.underline != Some(true) || inner_html.suppress_underline > 0)
            && f.strike != Some(true)
            && f.double_strike != Some(true)
            && f.tate_chu_yoko != Some(true)
            && f.emphasis.is_none()
            && f.position.is_none()
            && !f.highlight.is_some_and(|h| h.is_some())
    };
    let mut state: Option<(bool, bool)> = None;
    let mut code_state: Option<(bool, bool)> = None;
    let mut inner_html = html::HtmlSerializeState::default();
    let mut end = start;
    let mut last_balanced_end = start;
    let mut codes = 0usize;
    let mut html_tags = 0usize;
    while let Some(run) = runs.get(end) {
        let FlowRunKind::Text(t) = &run.kind else { break };
        if run.revision.is_some() || t.contains("{{form:") {
            break;
        }
        if run.format.hidden == Some(true) {
            if state.is_none() {
                break;
            }
            let (outer_bold, outer_italic) = state.unwrap();
            let before = (
                inner_html.suppress_bold,
                inner_html.suppress_italic,
                inner_html.suppress_underline,
                inner_html.suppress_link,
            );
            let _ = inner_html.process_hidden_text(runs, end, t);
            // Do not absorb `<br>`, `<img>`, HTML block wrappers, or an HTML tag that duplicates the outer mark.
            if inner_html.pending_br
                || inner_html.pending_img_alt.is_some()
                || inner_html.html_block_depth > 0
                || (outer_bold && inner_html.suppress_bold > 0)
                || (outer_italic && inner_html.suppress_italic > 0)
            {
                break;
            }
            if (
                inner_html.suppress_bold,
                inner_html.suppress_italic,
                inner_html.suppress_underline,
                inner_html.suppress_link,
            ) != before
                || html::parse_html_tag(t).is_some()
            {
                html_tags += 1;
            }
            end += 1;
            if inner_html.suppress_bold == 0
                && inner_html.suppress_italic == 0
                && inner_html.suppress_underline == 0
                && inner_html.suppress_link == 0
            {
                last_balanced_end = end;
            }
            continue;
        }
        if is_code_run(run) && run.link.is_none() {
            codes += 1;
            code_state.get_or_insert((run.format.bold == Some(true), run.format.italic == Some(true)));
        } else {
            let eff_bold = run.format.bold == Some(true) && inner_html.suppress_bold == 0;
            let eff_italic = run.format.italic == Some(true) && inner_html.suppress_italic == 0;
            let this = (eff_bold, eff_italic);
            if !plain(run, &inner_html) || state.is_some_and(|s| s != this) {
                break;
            }
            state = Some(this);
        }
        end += 1;
        if inner_html.suppress_bold == 0
            && inner_html.suppress_italic == 0
            && inner_html.suppress_underline == 0
            && inner_html.suppress_link == 0
        {
            last_balanced_end = end;
        }
    }
    let end = last_balanced_end;
    if end <= start {
        return None;
    }
    let (bold, italic) = state.or(code_state)?;
    // It is bold or italic as a whole and has code, a link, or balanced inline HTML tags in it (alone, a run carries its marks itself).
    let links = runs[start..end].iter().filter(|r| r.format.hidden != Some(true) && r.link.is_some()).count();
    if (!bold && !italic) || (codes == 0 && links == 0 && html_tags == 0) {
        return None;
    }
    let mut emit_html = html::HtmlSerializeState::default();
    let mut inner = String::new();
    for (rel, run) in runs[start..end].iter().enumerate() {
        let FlowRunKind::Text(t) = &run.kind else { return None };
        if run.format.hidden == Some(true) {
            inner.push_str(&emit_html.process_hidden_text(runs, start + rel, t));
            continue;
        }
        let mut piece = if is_code_run(run) && run.link.is_none() {
            format!("`{t}`")
        } else {
            let mut format = run.format.clone();
            if bold {
                format.bold = None;
            }
            if italic {
                format.italic = None;
            }
            format_text_run_with_html(t, &format, run.link.is_some(), &emit_html)
        };
        if let Some(link) = &run.link
            && emit_html.suppress_link == 0
        {
            let target = match link {
                Link::Url(u) => u.clone(),
                Link::Anchor(b) => format!("#{b}"),
            };
            piece = format!("[{piece}]({target})");
        }
        inner.push_str(&piece);
    }
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lead = &inner[..inner.len() - inner.trim_start().len()];
    let trail = &inner[inner.trim_end().len()..];
    let mark = match (bold, italic) {
        (true, true) => "***",
        (true, false) => "**",
        _ => "*",
    };
    Some((end, format!("{lead}{mark}{trimmed}{mark}{trail}")))
}

fn serialize_runs(
    runs: &[FlowRun],
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
) -> String {
    serialize_runs_with_sink(runs, media, comments, None)
}

fn serialize_runs_with_sink(
    runs: &[FlowRun],
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
    mut sink: Option<&mut migrate::StructuredExportSink>,
) -> String {
    let normalize_critic = sink.as_deref().is_some_and(|s| s.normalize_critic);
    let cleaned_runs = html::strip_empty_anchor_in_runs(runs);
    let runs = cleaned_runs.as_slice();
    let mut html_state = html::HtmlSerializeState::default();
    let mut out = String::new();
    let mut critic_pieces: Vec<(Option<RevisionKind>, String)> = Vec::new();
    let mut skip_until = 0usize;
    for (index, run) in runs.iter().enumerate() {
        if index < skip_until {
            continue;
        }
        // Hidden raw runs (`w:vanish`) preserve comments, `<style>`, anchors, and HTML tags verbatim (K0188 R5–R7).
        if run.format.hidden == Some(true) {
            let piece = match &run.kind {
                FlowRunKind::Text(t) => html_state.process_hidden_text(runs, index, t),
                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => "\n".to_string(),
                _ => String::new(),
            };
            if !piece.is_empty() {
                if normalize_critic {
                    critic_pieces.push((None, piece));
                } else {
                    out.push_str(&piece);
                }
            }
            continue;
        }
        // Skip the synthetic `LineBreak` immediately after a hidden `<br>`/`<br/>`/`<br />`/`<BR>` tag.
        if html_state.pending_br {
            html_state.pending_br = false;
            if matches!(run.kind, FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_)) {
                continue;
            }
        }
        // Skip the `Picture` (or fallback gray `alt` text) immediately after a hidden `<img ...>` tag.
        if let Some(expected_alt) = html_state.pending_img_alt.take() {
            if matches!(run.kind, FlowRunKind::Picture { .. }) {
                continue;
            }
            if matches!(
                &run.kind,
                FlowRunKind::Text(t)
                    if run.format.color == Some(html::IMG_FALLBACK_COLOR)
                        && expected_alt.as_deref() == Some(t.as_str())
            ) {
                continue;
            }
        }
        // Bold or italic text that has code in it is one span (`**a `b` c**`), not a span a piece.
        if html_state.suppress_bold == 0
            && html_state.suppress_italic == 0
            && html_state.suppress_underline == 0
            && html_state.suppress_link == 0
            && let Some((end, piece)) = emphasised_group(runs, index)
        {
            if normalize_critic {
                critic_pieces.push((None, piece));
            } else {
                out.push_str(&piece);
            }
            skip_until = end;
            continue;
        }
        let mut piece = match &run.kind {
            // A literal `{{form:` is escaped so that it does not read back as a field.
            FlowRunKind::Text(t) if t.contains("{{form:") => format_text_run_with_html(
                &t.replace("{{form:", r"\{{form:"),
                &run.format,
                run.link.is_some(),
                &html_state,
            ),
            FlowRunKind::Text(t) => format_text_run_with_html(t, &run.format, run.link.is_some(), &html_state),
            // A field is what it shows: Markdown has none of its own (K0278: the number of a reference was lost).
            FlowRunKind::Field { shown, .. } | FlowRunKind::PageRef { shown, .. } => format_text_run_with_html(shown, &run.format, run.link.is_some(), &html_state),
            FlowRunKind::PlainText { .. } if form_field_id(run).is_some() => {
                let id = form_field_id(run).unwrap_or_default();
                format_text_run_with_html(&format!("{{{{form:{id}}}}}"), &run.format, run.link.is_some(), &html_state)
            }
            FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => {
                if html_state.html_block_depth > 0 {
                    "\n".to_string()
                } else {
                    "  \n".to_string()
                }
            }
            FlowRunKind::Tab => "\t".to_string(),
            FlowRunKind::PageBreak => "\\newpage".to_string(),
            FlowRunKind::ColumnBreak => "\\columnbreak".to_string(),
            FlowRunKind::PageNumber => "{page}".to_string(),
            FlowRunKind::FileName(_) => "{filename}".to_string(),
            FlowRunKind::Math { math, display, .. } => {
                let l = math.to_latex();
                if *display {
                    format!("$${l}$$")
                } else {
                    format!("${l}$")
                }
            }
            FlowRunKind::Ruby { base, text, .. } => format!("{{{base}|{text}}}"),
            FlowRunKind::NoteRef { id, .. } => format!("[^{id}]"),
            FlowRunKind::CommentRef(cid) => {
                if let Some(c) = comments.get(cid) {
                    let body: String = c
                        .blocks
                        .iter()
                        .filter_map(|b| match b {
                            Block::Paragraph(p) => Some(p.text()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    if c.author.is_empty() || c.author == "Author" {
                        format!("{{>>{body}<<}}")
                    } else {
                        format!("{{>>{}: {body}<<}}", c.author)
                    }
                } else {
                    String::new()
                }
            }
            FlowRunKind::Picture {
                media: mid,
                size,
                look,
            } => {
                if let Some(m) = media.iter().find(|m| m.id == *mid) {
                    if let Some(sink) = sink.as_deref_mut() {
                        sink.format_picture(m, *size, look)
                    } else {
                        let mime = match m.format {
                            MediaFormat::Png => "png",
                            MediaFormat::Jpeg => "jpeg",
                            MediaFormat::Gif => "gif",
                            MediaFormat::Bmp => "bmp",
                            MediaFormat::Webp => "webp",
                            MediaFormat::Svg => "svg+xml",
                            MediaFormat::Emf => "x-emf",
                            MediaFormat::Wmf => "x-wmf",
                            _ => "png",
                        };
                        let b64 = encode_base64(&m.data);
                        let alt = if look.decorative {
                            ""
                        } else if !look.alt_text.description.is_empty() {
                            look.alt_text.description.as_str()
                        } else {
                            look.alt_text.title.as_str()
                        };
                        let w_mm = (size.width as f64 / EMU_PER_MM).round() as i64;
                        let h_mm = (size.height as f64 / EMU_PER_MM).round() as i64;
                        format!("![{alt}](data:image/{mime};base64,{b64}){{width={w_mm}mm height={h_mm}mm}}")
                    }
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };

        if let Some(link) = &run.link
            && html_state.suppress_link == 0
            && !piece.is_empty()
        {
            let target = match link {
                Link::Url(u) => u.clone(),
                Link::Anchor(b) => format!("#{b}"),
            };
            piece = format!("[{piece}]({target})");
        }

        if normalize_critic {
            if !piece.is_empty() {
                let rev_kind = run.revision.as_ref().map(|r| r.kind.clone());
                critic_pieces.push((rev_kind, piece));
            }
        } else {
            if let Some(rev) = &run.revision
                && !piece.is_empty()
            {
                match rev.kind {
                    RevisionKind::Insert | RevisionKind::MoveTo => {
                        piece = format!("{{++{piece}++}}");
                    }
                    RevisionKind::Delete | RevisionKind::MoveFrom => {
                        piece = format!("{{--{piece}--}}");
                    }
                    _ => {}
                }
            }

            out.push_str(&piece);
        }
    }
    if normalize_critic {
        migrate::emit_critic_pieces(critic_pieces)
    } else {
        out
    }
}

fn format_text_run_with_html(
    text: &str,
    fmt: &RunFormat,
    is_link: bool,
    html_state: &html::HtmlSerializeState,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    // Inline keytop (`<kbd>...</kbd>`, #421)
    if is_kbd_run(fmt) {
        return format!("<kbd>{text}</kbd>");
    }
    // Inline code detection
    if is_code_font(fmt.font.as_deref()) && fmt.highlight.is_some_and(|h| h.is_some()) {
        return format!("`{text}`");
    }

    let mut s = html::escape_literal_html_tags(text);
    if fmt.tate_chu_yoko == Some(true) {
        s = format!("[{s}]{{.tcy}}");
    }
    if fmt.emphasis.is_some() {
        s = format!("《《{s}》》");
    }
    match fmt.position {
        Some(VerticalPosition::Superscript) => s = format!("^{s}^"),
        Some(VerticalPosition::Subscript) => s = format!("~{s}~"),
        _ => {}
    }
    if fmt.highlight.is_some_and(|h| h.is_some()) {
        s = format!("=={s}==");
    }
    if fmt.underline == Some(true) && !is_link && html_state.suppress_underline == 0 {
        s = format!("++{s}++");
    }
    if fmt.strike == Some(true) || fmt.double_strike == Some(true) {
        s = format!("~~{s}~~");
    }
    let emit_bold = fmt.bold == Some(true) && html_state.suppress_bold == 0;
    let emit_italic = fmt.italic == Some(true) && html_state.suppress_italic == 0;
    match (emit_bold, emit_italic) {
        (true, true) => s = format!("***{s}***"),
        (true, false) => s = format!("**{s}**"),
        (false, true) => s = format!("*{s}*"),
        (false, false) => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_markdown_round_trip_preserves_metafile_bytes() {
        for (format, mime, original) in [
            (MediaFormat::Emf, "x-emf", include_bytes!("../../ibis-emf/tests/fixtures/shapes.emf").as_slice()),
            (MediaFormat::Wmf, "x-wmf", include_bytes!("../../ibis-emf/tests/fixtures/shapes.wmf").as_slice()),
        ] {
            let snippet = format!(
                "![drawing](data:image/{mime};base64,{}){{width=40mm height=30mm}}\n",
                encode_base64(original)
            );
            let package = import_markdown_to_docx_bytes(snippet.as_bytes()).unwrap();
            let opened = crate::open(package).unwrap();
            let markdown = export_presentation_to_markdown(&opened.presentation).unwrap();
            assert!(markdown.contains(&format!("data:image/{mime};base64,")));
            let rebuilt = crate::open(import_markdown_to_docx_bytes(markdown.as_bytes()).unwrap()).unwrap();
            assert!(rebuilt.presentation.media.iter().any(|media| {
                media.format == format && media.data.as_ref() == original
            }));
        }
    }

    #[test]
    fn fixed_layout_markdown_comments_do_not_become_document_text() {
        let markdown = b"<!-- fixed-layout-page: 1 -->\n\nShared document\n\n<!-- fixed-layout-diagnostic: Page 1: no extractable text -->\n";
        let opened = crate::open(import_markdown_to_docx_bytes(markdown).unwrap()).unwrap();
        let flow = opened.presentation.flow.unwrap();
        let text = ibis_doc_model::flow_command::all_paragraphs(&flow).iter().map(|p| p.text()).collect::<Vec<_>>();
        assert_eq!(text, ["Shared document"]);
    }

    /// The blocks of a Markdown text as the guard left them: how many are held as Markdown source, and the text written back after a .docx round trip.
    fn guarded_round_trip(markdown: &str) -> (usize, String) {
        let package = import_markdown_to_docx_bytes(markdown.as_bytes()).unwrap();
        let opened = crate::open(package).unwrap();
        let flow = opened.presentation.flow.as_ref().unwrap();
        let held = flow
            .body
            .iter()
            .filter(|b| matches!(b, Block::Paragraph(p) if p.style.as_deref().and_then(|id| flow.styles.styles.get(id)).is_some_and(|s| s.name == SOURCE_STYLE_NAME)))
            .count();
        (held, export_presentation_to_markdown(&opened.presentation).unwrap())
    }

    #[test]
    fn what_the_model_carries_stays_structured_and_the_rest_is_kept_as_written() {
        // A simple document is read into paragraphs, runs and lists.
        let (held, written) = guarded_round_trip("# Title\n\nSome *text* and `code`.\n\n- one\n  wrapped\n- two\n  - nested\n");
        assert_eq!(held, 0);
        assert!(written.contains("- one wrapped"), "{written}");
        assert!(written.contains("  - nested"), "{written}");
        // What it cannot carry exactly (a Setext heading, an indented code block, a reference link) is kept as it was written.
        for source in ["Foo\n---\n", "    indented\n    code\n", "[foo]: /url\n\n[foo]\n"] {
            let (held, written) = guarded_round_trip(source);
            assert_eq!(held, 1, "{source:?}");
            assert_eq!(written, source, "{source:?}");
        }
    }

    #[test]
    fn code_under_a_list_item_and_bold_text_with_code_stay_structured_and_save_as_word_styles() {
        let source = "1. step **`a` and `b` together**\n   ```sh\n   cmd\n   ```\n2. next\n   - child\n";
        let (held, written) = guarded_round_trip(source);
        assert_eq!(held, 0, "{written}");
        assert_eq!(guard::normalised_html(&written), guard::normalised_html(source), "{written}");
        // In the .docx the code is a paragraph of Word's own `List Continue` style (indented under the item), so Word shows it under the item.
        let package = import_markdown_to_docx_bytes(source.as_bytes()).unwrap();
        let archive = crate::zip::Archive::new(&package).unwrap();
        let document = String::from_utf8(archive.read("word/document.xml").unwrap().unwrap()).unwrap();
        let styles = String::from_utf8(archive.read("word/styles.xml").unwrap().unwrap()).unwrap();
        assert!(document.contains(r#"<w:pStyle w:val="ListContinue"/>"#), "the code paragraph has the style");
        assert!(styles.contains(r#"w:styleId="ListContinue""#) && styles.contains(r#"<w:name w:val="List Continue"/>"#), "the style is in the file");
        // A block held as source has a style of its own too.
        let held_source = import_markdown_to_docx_bytes("Foo\n---\n".as_bytes()).unwrap();
        let archive = crate::zip::Archive::new(&held_source).unwrap();
        let styles = String::from_utf8(archive.read("word/styles.xml").unwrap().unwrap()).unwrap();
        assert!(styles.contains(r#"w:styleId="MarkdownSource""#) && styles.contains(r#"<w:name w:val="Markdown Source"/>"#));
    }

    #[test]
    fn a_loose_list_with_paragraphs_and_a_quote_under_its_items_stays_structured() {
        for source in ["- a\n\n  more\n- b\n", "1. one\n\n   para\n\n   > quoted\n\n2. two\n", "- a\n\n- b\n"] {
            let source = source.replace("\n", "\n");
            let (held, written) = guarded_round_trip(&source);
            assert_eq!(held, 0, "{source:?} -> {written:?}");
            assert_eq!(guard::normalised_html(&written), guard::normalised_html(&source), "{source:?} -> {written:?}");
        }
    }

    #[test]
    fn only_the_style_not_the_space_after_makes_a_paragraph_one_of_a_loose_list() {
        // A paragraph of a Word document with 9 pt after it is no item of a loose list: the writer puts no blank line after it.
        let doc = FlowDocument::default();
        let p = FlowParagraph { direct: ParaFormat { after: Some(LOOSE_SPACE_AFTER), ..ParaFormat::default() }, ..FlowParagraph::default() };
        assert!(!is_loose_paragraph(&doc.styles, &p));
        let package = import_markdown_to_docx_bytes("- a

- b
".as_bytes()).unwrap();
        let opened = crate::open(package).unwrap();
        let flow = opened.presentation.flow.as_ref().unwrap();
        assert!(matches!(&flow.body[0], Block::Paragraph(p) if is_loose_paragraph(&flow.styles, p)), "the item of a loose list has the style");
    }

    #[test]
    fn a_numbered_list_keeps_the_number_it_starts_at_in_the_file_on_the_screen_and_in_the_markdown() {
        let source = "2. two@@3. three@@@@Between.@@@@7. seven@@8. eight@@   - child@@".replace("@@", "\n");
        let (held, written) = guarded_round_trip(&source);
        assert_eq!(held, 0, "{written}");
        assert_eq!(written, source, "a list starts at its own number, and goes on from it");
        let package = import_markdown_to_docx_bytes(source.as_bytes()).unwrap();
        // In the file: a `w:num` of its own with a `w:startOverride` for each list.
        let archive = crate::zip::Archive::new(&package).unwrap();
        let numbering = String::from_utf8(archive.read("word/numbering.xml").unwrap().unwrap()).unwrap();
        assert!(numbering.contains(r#"<w:startOverride w:val="2"/>"#) && numbering.contains(r#"<w:startOverride w:val="7"/>"#), "{numbering}");
        // On the screen (the labels the page draws) and read back from the file.
        let opened = crate::open(package).unwrap();
        let flow = opened.presentation.flow.as_ref().unwrap();
        let labels = ibis_doc_model::flow::list_labels(flow);
        let shown: Vec<&str> = flow.body.iter().filter_map(|b| match b { Block::Paragraph(p) if p.list.is_some() => labels.get(&p.id).map(String::as_str), _ => None }).collect();
        assert_eq!(&shown[..4], ["2.", "3.", "7.", "8."], "{shown:?}");
        // Another kind of file (a Word document with the default numbering) is read as before: its list starts at 1.
        let (_, plain) = guarded_round_trip("1. a@@2. b@@".replace("@@", "\n").as_str());
        assert_eq!(plain, "1. a@@2. b@@".replace("@@", "\n"));
    }

    #[test]
    fn a_code_fence_keeps_its_info_string_and_is_longer_than_the_code_inside() {
        let (held, written) = guarded_round_trip("```c++\nint x;\n```\n");
        assert_eq!((held, written.as_str()), (0, "```c++\nint x;\n```\n"));
        let nested = "````\n```\ninner\n```\n````\n";
        let (_, written) = guarded_round_trip(nested);
        assert_eq!(guard::normalised_html(&written), guard::normalised_html(nested));
    }

    #[test]
    fn dashes_around_text_that_is_not_yaml_are_no_front_matter() {
        assert!(looks_like_yaml("title: A\ntags:\n  - x\n"));
        assert!(!looks_like_yaml("Foo\n"));
        assert!(!looks_like_yaml(""));
        let source = "---\nFoo\n---\nBar\n";
        let (_, written) = guarded_round_trip(source);
        assert_eq!(guard::normalised_html(&written), guard::normalised_html(source));
    }

    #[test]
    fn dialect_blocks_are_not_held_as_source() {
        // Tables, task lists, directives, attributes and highlighted text belong to the reader.
        let (held, _) = guarded_round_trip("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [ ] todo\n\n==marked== and ++underlined++\n");
        assert_eq!(held, 0);
    }

    #[test]
    fn detects_markdown_vs_csv() {
        assert!(is_markdown(b"# Heading 1\n\nSome paragraph."));
        assert!(is_markdown(b"---\ntitle: Test\n---\nHello"));
        assert!(is_markdown(b"| A | B |\n| --- | --- |\n| 1 | 2 |\n"));
        assert!(!is_markdown(b"name,age,city\nAlice,30,Tokyo\nBob,25,Osaka\n"));
        assert!(!is_markdown(b"PK\x03\x04\x14\x00"));
    }

    #[test]
    fn rich_markdown_roundtrips_and_saves_to_valid_docx() {
        let md = r#"---
title: "2026年度 技術戦略レポート"
subtitle: "Cloudflare Artifacts × ibisOffice"
author: "masanork"
keywords: "markdown, ooxml, gitops"
size: A4
columns: 2
column_separator: true
style_set: modern
paragraph_spacing: relaxed
header: "機密文書 - {filename}"
footer: "{page}"
watermark: "社外秘"
track_changes: true
---

# 第1章 はじめに {#intro align=center}

本書は **太字**、*斜体*、***太字斜体***、~~取消線~~、++下線++、==蛍光ペン==、上付き x^2^、下付き H~2~O、および `inline_code()` を備えたリッチ Markdown 文書です[^1]。
また日本語組版として {漢字|かんじ} や ｜青空文庫《あおぞらぶんこ》、傍点《《強調表現》》、縦中横 [26]{.tcy}、リンク [sorane](https://docs.sorane.dev) にも対応しています。

変更履歴として {++追加されたテキスト++} と {--削除されたテキスト--}、およびレビューコメント対象語句{>>masanork: ここを要確認<<}を含みます。

> [!IMPORTANT]
> Git リポジトリ上の Markdown を直接 ibisOffice のページレイアウトで編集・保存できます。

- 箇条書きアイテム 1
  - ネストされたアイテム 1.1
- [ ] 未完了タスク
- [x] 完了済みタスク

1. 番号付きリスト 1
2. 番号付きリスト 2

$$
\frac{-b \pm \sqrt{b^2 - 4ac}}{2a}
$$

```rust
fn main() {
    println!("Hello, ibisOffice Markdown!");
}
```

| 項目 | 2025年度 | 2026年度 |
| :--- | :---: | ---: |
| 売上高 | 120 | 180 |
| 営業利益 | 30 | 55 |

```chart
type: column
title: 年度別業績推移
categories: [Q1, Q2, Q3, Q4]
series:
  - name: 2025年度, values: [25, 30, 28, 37]
  - name: 2026年度, values: [40, 45, 42, 53]
```

\newpage

## 第2章 まとめ

インライン数式 $E = mc^2$ のテストです。

[^1]: 脚注の本文です。**書式**も使えます。
"#;

        // 1. Open as rich Markdown
        let opened = open_markdown(md.as_bytes().to_vec()).expect("open_markdown succeeds");
        let flow = opened.presentation.flow.as_ref().expect("flow document present");

        assert_eq!(flow.properties.title.as_deref(), Some("2026年度 技術戦略レポート"));
        assert_eq!(flow.properties.creator.as_deref(), Some("masanork"));
        assert_eq!(flow.page.columns.count, 2);
        assert!(flow.page.columns.separator);
        assert_eq!(flow.watermark.as_ref().map(|w| w.text.as_str()), Some("社外秘"));
        assert!(flow.track_changes);
        assert_eq!(flow.footnotes.len(), 1);
        assert_eq!(flow.comments.len(), 1);

        // 2. Save to .docx and re-read via read_docx to verify 100% OOXML compatibility!
        let docx_bytes = opened
            .source
            .save(&opened.presentation, SaveOptions::default())
            .expect("saving Markdown-opened document to .docx succeeds");
        let reread = crate::read_docx(&docx_bytes).expect("re-reading saved .docx succeeds");
        let reread_flow = reread.flow.as_ref().expect("reread flow");

        assert_eq!(reread_flow.properties.title.as_deref(), Some("2026年度 技術戦略レポート"));
        assert_eq!(reread_flow.page.columns.count, 2);
        assert_eq!(reread_flow.footnotes.len(), 1);
        assert_eq!(reread_flow.comments.len(), 1);
        assert_eq!(
            reread_flow.watermark.as_ref().map(|w| w.text.as_str()),
            Some("社外秘")
        );

        // Verify chart survived .docx save & reread with custom title and 2 series!
        let mut found_chart = None;
        for b in &reread_flow.body {
            if let Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Shape(s) = &r.kind
                        && let ShapeKind::Chart(c) = &s.kind
                    {
                        found_chart = Some((**c).clone());
                    }
                }
            }
        }
        let chart = found_chart.expect("chart saved and reread from .docx");
        assert_eq!(chart.title.as_ref().map(|t| t.text.as_str()), Some("年度別業績推移"));
        let series: Vec<&Series> = chart.groups.iter().flat_map(|g| &g.series).collect();
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].name, "2025年度");
        assert_eq!(series[1].name, "2026年度");
        assert_eq!(series[0].categories, vec!["Q1", "Q2", "Q3", "Q4"]);

        // 3. Export back to Markdown and verify key constructs roundtrip (including after .docx save/reread, #419)
        let exported_md = export_markdown(flow, &opened.presentation.media);
        assert!(exported_md.contains("title: \"2026年度 技術戦略レポート\""));
        assert!(exported_md.contains("columns: 2"));
        assert!(exported_md.contains("# 第1章 はじめに {#intro align=center}"));
        assert!(exported_md.contains("{漢字|かんじ}"));
        assert!(exported_md.contains("《《強調表現》》"));
        assert!(exported_md.contains("[26]{.tcy}"));
        assert!(exported_md.contains("{++追加されたテキスト++}"));
        assert!(exported_md.contains("{--削除されたテキスト--}"));
        assert!(exported_md.contains("{>>masanork: ここを要確認<<}"));
        let reread_exported_md = export_markdown(reread_flow, &reread.media);
        assert!(reread_exported_md.contains("{>>masanork: ここを要確認<<}"), "comment must survive .md -> .docx -> .md:\n{reread_exported_md}");
        assert!(exported_md.contains("> [!IMPORTANT]"));
        assert!(exported_md.contains("- [ ] 未完了タスク"));
        assert!(exported_md.contains("- [x] 完了済みタスク"));
        assert!(exported_md.contains("```chart"));
        assert!(exported_md.contains("[^1]: 脚注の本文です。**書式**も使えます。"));
    }

    #[test]
    fn detects_markdown_edge_cases() {
        assert!(is_markdown(b"1. First item\n2. Second item\n"));
        assert!(is_markdown(b"Hello\n\n---\n\nWorld\n"));
        assert!(is_markdown(b"Use `cargo test` to verify.\n"));
        assert!(is_markdown(b"This is ~~deprecated~~ and ==important==.\n"));
        assert!(!is_markdown(b""));
        assert!(!is_markdown(b"   \n\t\n"));
        assert!(!is_markdown(b"col1,col2,col3\n1,2,3\n4,5,6\n"));
        assert!(!is_markdown(b"plain text without any markdown markers\njust two lines\n"));
        assert!(!is_markdown(b"hello\x00world"));
    }

    #[test]
    fn loads_local_relative_images_and_rejects_traversal() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-out")
            .join(format!("ibis_md_img_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("docs");
        let img_dir = dir.join("images");
        std::fs::create_dir_all(&img_dir).unwrap();

        // Valid 400x200 PNG so magic-byte + `image_limit::declared_size` + `infer_image_dimensions_px` succeed.
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(400, 200, image::Rgba([0x20, 0x60, 0xA0, 0xFF]));
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let img_path = img_dir.join("chart.png");
        std::fs::write(&img_path, &png).unwrap();

        // K0271 D6: legitimate parent-directory image MUST load, while spoofed/non-image/absolute/file:// MUST fail.
        let outside_valid = root.join("ibis_md_outside_test.png");
        std::fs::write(&outside_valid, &png).unwrap();
        let outside_spoofed = root.join("ibis_md_spoofed.png");
        std::fs::write(&outside_spoofed, b"root:x:0:0:root:/root:/bin/sh\n").unwrap();
        let outside_txt = root.join("ibis_md_secret.txt");
        std::fs::write(&outside_txt, &png).unwrap();

        let md = format!(
            "# Image Test\n\n\
             ![sample](images/chart.png)\n\n\
             ![parent](../ibis_md_outside_test.png)\n\n\
             ![spoof](../ibis_md_spoofed.png)\n\n\
             ![non_img](../ibis_md_secret.txt)\n\n\
             ![abs]({})\n\n\
             ![file_url](file://{})\n",
            outside_valid.display(),
            outside_valid.display(),
        );
        let opened = open_markdown_with_base_dir(md.into_bytes(), Some(&dir)).expect("open_markdown_with_base_dir");
        let flow = opened.presentation.flow.as_ref().unwrap();

        let mut pictures = Vec::new();
        for b in &flow.body {
            if let Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Picture { media, size, look } = &r.kind {
                        pictures.push((*media, *size, look.alt_text.description.clone()));
                    }
                }
            }
        }
        assert_eq!(pictures.len(), 2, "child and valid parent relative images should load; spoofed/txt/abs/file:// must be rejected");
        assert_eq!(pictures[0].2, "sample");
        assert_eq!(pictures[1].2, "parent");
        // 400x200 => 2:1 aspect ratio at 96 DPI (9525 EMU/px)
        assert_eq!(pictures[0].1.width, 400 * 9_525);
        assert_eq!(pictures[0].1.height, 200 * 9_525);
        assert_eq!(pictures[1].1.width, 400 * 9_525);
        assert_eq!(pictures[1].1.height, 200 * 9_525);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fragment_blocks_roundtrip_for_clipboard() {
        let opened = crate::save::open(crate::blank::blank_file(crate::Kind::Document).unwrap()).unwrap();
        let mut doc = (**opened.presentation.flow.as_ref().unwrap()).clone();
        let mut media = opened.presentation.media.clone();

        let fragment = "## Subheading\n\nText with **bold**, ~~strike~~, and `code`.\n\n- item A\n- item B\n\n| K | V |\n| :--- | ---: |\n| x | 42 |\n\n```mermaid\npie\n  \"A\" : 70\n  \"B\" : 30\n```\n";
        let blocks = parse_markdown_fragment_blocks(fragment, &mut doc, &mut media).expect("parse fragment");
        assert!(blocks.len() >= 5);
        assert!(media.iter().any(|m| m.format == MediaFormat::Svg), "pie fragment should fall back to SVG");

        let exported = export_blocks_to_markdown(&blocks, &doc, &media);
        assert!(exported.contains("## Subheading"));
        assert!(exported.contains("**bold**"));
        assert!(exported.contains("~~strike~~"));
        assert!(exported.contains("`code`"));
        assert!(exported.contains("- item A"));
        assert!(exported.contains("| x | 42 |"));
        assert!(exported.contains("```mermaid\npie"));
    }

    #[test]
    fn parses_and_exports_alerts_nested_lists_and_tables() {
        let md = "\
> [!NOTE]
> Note body

> [!WARNING]
> Warning body

- level 0
  - level 1
    - level 2

| Left | Center | Right |
| :--- | :---: | ---: |
| a | b | c |
";
        let pres = read_markdown(md.as_bytes()).expect("read_markdown");
        let flow = pres.flow.as_ref().unwrap();
        let out = export_markdown(flow, &pres.media);
        assert!(out.contains("> [!NOTE]"));
        assert!(out.contains("> [!WARNING]"));
        assert!(out.contains("- level 0"));
        assert!(out.contains("  - level 1"));
        assert!(out.contains("    - level 2"));
        assert!(out.contains("| **Left** | **Center** | **Right** |"));
        assert!(out.contains("| :--- | :---: | ---: |"));
        assert!(out.contains("| a | b | c |"));
    }

    #[test]
    fn mermaid_diagrams_roundtrip_svg_and_native_charts() {
        let md = "\
# Mermaid

```mermaid
sequenceDiagram
  User->>API: Request
  API-->>User: Response
```

```mermaid
flowchart LR
  A[Start] --> B{Check}
  B -->|OK| C((Done))
```

```mermaid
pie showData
  title Share
  \"Chrome\" : 65
  \"Other\" : 35
```
";
        let opened = open_markdown(md.as_bytes().to_vec()).expect("open_markdown");
        let pres = &opened.presentation;
        let flow = pres.flow.as_ref().unwrap();

        let svg_count = pres
            .media
            .iter()
            .filter(|m| m.format == MediaFormat::Svg)
            .count();
        assert_eq!(svg_count, 2, "sequenceDiagram and flowchart should produce 2 SVG media items");

        let has_native_chart = flow.body.iter().any(|b| {
            matches!(
                b,
                Block::Paragraph(p)
                    if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Shape(s) if matches!(s.kind, ShapeKind::Chart(_))))
            )
        });
        assert!(has_native_chart, "pie diagram should produce a native Office chart");

        // Verify .docx save + reread works cleanly
        let saved = opened.source.save(pres, Default::default()).expect("save docx");
        let reread = crate::read(&saved).expect("reread docx");
        assert!(reread.media.iter().any(|m| m.format == MediaFormat::Svg));

        // Verify Markdown export preserves mermaid source for SVG diagrams and chart YAML for native charts
        let exported = export_markdown(flow, &pres.media);
        assert!(exported.contains("```mermaid\nsequenceDiagram"));
        assert!(exported.contains("```mermaid\nflowchart LR"));
        assert!(exported.contains("```chart\ntype: pie"));
    }

    #[test]
    fn plantuml_fences_are_drawn_as_svg_and_written_back() {
        let md = "# PlantUML\n\n```plantuml\n@startuml\nAlice -> Bob: Hello\nBob --> Alice: Hi\n@enduml\n```\n\n```puml\n@startmindmap\n* Root\n** Child\n@endmindmap\n```\n";
        let opened = open_markdown(md.as_bytes().to_vec()).expect("open_markdown");
        let pres = &opened.presentation;
        let flow = pres.flow.as_ref().unwrap();
        let svg_count = pres.media.iter().filter(|m| m.format == MediaFormat::Svg).count();
        assert_eq!(svg_count, 2, "both PlantUML blocks should be drawn as SVG");
        let exported = export_markdown(flow, &pres.media);
        assert!(exported.contains("```plantuml\n@startuml\nAlice -> Bob: Hello"), "{exported}");
        assert!(exported.contains("```puml\n@startmindmap"), "{exported}");
    }

    /// #434 T10 (R5) + K0273: Markdown base document follows UI language (OS-standard sans-serif /
    /// gothic fonts via `markdown_default_fonts`, plus locale size/margins/direction), and unmodified
    /// `.docx` save preserves body text (`open_blank_for_import` contract).
    #[test]
    fn issue434_t10_markdown_base_follows_ui_language() {
        let md = "# Heading\n\nTiếng Việt markdown body.\n";
        let os = crate::blank::TargetOs::current();
        for (locale, want_size, want_bidi) in [
            ("vi", 1100, false),
            ("en", 1100, false),
            ("ar", 1100, true),
            ("ja", 1050, false),
            ("zh-Hans", 1050, false),
        ] {
            let want_fonts = crate::blank::markdown_default_fonts(locale, os);
            let opened = open_markdown_file_for_locale(md.as_bytes().to_vec(), None, locale).expect("open md");
            assert!(opened.source.preserves_blank_baseline(), "{locale}: open_blank_for_import baseline protected");
            let flow = opened.presentation.flow.as_deref().unwrap();
            assert_eq!(flow.styles.defaults_run.font.as_deref(), Some(want_fonts.latin), "{locale}: latin font");
            assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some(want_fonts.east_asia), "{locale}: ea font");
            assert_eq!(flow.styles.defaults_run.cs_font.as_deref(), Some(want_fonts.cs), "{locale}: cs font");
            assert_eq!(flow.styles.defaults_run.size, Some(want_size), "{locale}: size");
            assert_eq!(flow.styles.defaults_para.bidi.unwrap_or(false), want_bidi, "{locale}: bidi");
            // Unmodified rebased save must NOT wipe body text (K0188 A7/C5 + R5).
            let rebased = std::sync::Arc::new(opened.source).rebased(&opened.presentation);
            let saved = rebased.save(&opened.presentation, crate::SaveOptions::default()).expect("save docx");
            let reread = crate::read(&saved).expect("reread docx");
            let text: String = reread
                .flow
                .as_deref()
                .unwrap()
                .body
                .iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(text.contains("Tiếng Việt markdown body."), "{locale}: body lost after save: {text:?}");
        }
    }
}

#[cfg(test)]
mod k0282_raw_source_tests {
    /// K0282: a Markdown file keeps its bytes as they are (the BOM and the line ends included) for the source pane; what another format makes
    /// into Markdown to open (`open_markdown`: DICOM, FHIR, EPUB, Lawtext) has no Markdown file behind it and keeps none.
    #[test]
    fn only_a_markdown_file_keeps_its_text() {
        let file = "\u{feff}# 見出し\r\n\r\n本文 **太字**\r\n";
        let opened = super::open_markdown_file(file.as_bytes().to_vec(), None).unwrap();
        assert_eq!(opened.source.raw_markdown(), Some(file));
        let made = super::open_markdown(file.as_bytes().to_vec()).unwrap();
        assert_eq!(made.source.raw_markdown(), None);
    }
}
