// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #420:
//! 1. Compare two Markdown versions (`compare_markdown_to_docx`) using `ibis_doc_model::compare::compare_documents_with`
//!    and write a native OOXML tracked-changes (`w:ins` / `w:del`) `.docx`.
//! 2. Migrate an existing `.docx` (`Presentation`) to structured Markdown (`export_structured_markdown`):
//!    external image asset extraction (`assets/img-NNN.<ext>`), tracked-changes modes (`critic` / `accept` / `reject`),
//!    and optional numbered/article bold-paragraph heading promotion.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::compare::{CompareOptions, compare_documents_with};
use ibis_doc_model::flow::{
    Block, FlowDocument, FlowParagraph, FlowRun, FlowRunKind, FlowTable, PictureLook, Revision,
    RevisionKind,
};
use ibis_doc_model::{
    Command, Document, EmuSize, MAX_TABLE_NESTING, Media, MediaFormat, MediaId, Presentation,
};

use crate::{Error, SaveOptions};

const EMU_PER_MM: f64 = 36_000.0;

/// Options for [`compare_markdown_to_docx`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownCompareOptions {
    pub author: String,
    pub date: String,
    pub compare: CompareOptions,
}

impl Default for MarkdownCompareOptions {
    fn default() -> Self {
        Self {
            author: "Reviewer".into(),
            date: "2026-01-01T00:00:00Z".into(),
            compare: CompareOptions::default(),
        }
    }
}

/// How tracked changes in a `.docx` are emitted during [`export_structured_markdown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TrackChangesMode {
    /// Emit CriticMarkup and normalize adjacent `{--old--}{++new++}` into `{~~old~>new~~}`.
    #[default]
    Critic,
    /// Accept all tracked changes (keep insertions, drop deletions).
    Accept,
    /// Reject all tracked changes (keep deletions, drop insertions).
    Reject,
}

/// Options for [`export_structured_markdown`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructuredMarkdownOptions {
    pub track_changes: TrackChangesMode,
    /// Promote standalone numbered/article bold paragraphs (e.g. `**1. 概要**`, `**第1条 総則**`) to Markdown headings.
    pub promote_headings: bool,
    /// Relative asset directory prefix inside Markdown links (default `"assets"`).
    pub assets_dir: String,
}

impl Default for StructuredMarkdownOptions {
    fn default() -> Self {
        Self {
            track_changes: TrackChangesMode::Critic,
            promote_headings: false,
            assets_dir: "assets".into(),
        }
    }
}

/// One extracted binary asset referenced by the migrated Markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedAsset {
    /// Relative POSIX path as written in Markdown (e.g. `"assets/img-001.png"`).
    pub relative_path: String,
    pub data: Vec<u8>,
}

/// Result of [`export_structured_markdown`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructuredMarkdownOutput {
    pub markdown: String,
    pub assets: Vec<ExportedAsset>,
}

/// Internal collector passed into the shared Markdown exporter when performing structured migration.
pub(super) struct StructuredExportSink {
    pub assets_dir: String,
    pub normalize_critic: bool,
    pub promote_headings: bool,
    media_to_path: HashMap<MediaId, String>,
    pub assets: Vec<ExportedAsset>,
}

impl StructuredExportSink {
    pub(super) fn new(options: &StructuredMarkdownOptions) -> Self {
        let dir = options.assets_dir.trim().trim_matches('/').to_string();
        Self {
            assets_dir: if dir.is_empty() { "assets".into() } else { dir },
            normalize_critic: options.track_changes == TrackChangesMode::Critic,
            promote_headings: options.promote_headings,
            media_to_path: HashMap::new(),
            assets: Vec::new(),
        }
    }

    /// Record `media` as an external asset and return its Markdown image reference string.
    pub(super) fn format_picture(&mut self, media: &Media, size: EmuSize, look: &PictureLook) -> String {
        let rel = if let Some(existing) = self.media_to_path.get(&media.id) {
            existing.clone()
        } else {
            let ext = asset_extension(media.format);
            let idx = self.assets.len() + 1;
            let rel = format!("{}/img-{idx:03}.{ext}", self.assets_dir);
            self.assets.push(ExportedAsset {
                relative_path: rel.clone(),
                data: media.data.to_vec(),
            });
            self.media_to_path.insert(media.id, rel.clone());
            rel
        };
        let alt = if look.decorative {
            ""
        } else if !look.alt_text.description.is_empty() {
            look.alt_text.description.as_str()
        } else {
            look.alt_text.title.as_str()
        };
        let w_mm = (size.width as f64 / EMU_PER_MM).round() as i64;
        let h_mm = (size.height as f64 / EMU_PER_MM).round() as i64;
        format!("![{alt}]({rel}){{width={w_mm}mm height={h_mm}mm}}")
    }
}

fn asset_extension(format: MediaFormat) -> &'static str {
    match format {
        MediaFormat::Png => "png",
        MediaFormat::Jpeg => "jpg",
        MediaFormat::Gif => "gif",
        MediaFormat::Bmp => "bmp",
        MediaFormat::Svg => "svg",
        MediaFormat::Webp => "webp",
        MediaFormat::Tiff => "tif",
        MediaFormat::Emf => "emf",
        MediaFormat::Wmf => "wmf",
        _ => "bin",
    }
}

/// Compare two Markdown documents and produce a `.docx` containing native OOXML tracked changes (`w:ins` / `w:del`).
pub fn compare_markdown_to_docx(
    before_md: &str,
    after_md: &str,
    before_base_dir: Option<&Path>,
    after_base_dir: Option<&Path>,
    options: &MarkdownCompareOptions,
) -> Result<Vec<u8>, Error> {
    let before_opened = super::open_markdown_with_base_dir(before_md.as_bytes().to_vec(), before_base_dir)?;
    let after_opened = super::open_markdown_with_base_dir(after_md.as_bytes().to_vec(), after_base_dir)?;

    let mut before_flow = (**before_opened
        .presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("改定前 Markdown の文書モデルを生成できませんでした"))?)
    .clone();
    let mut after_flow = (**after_opened
        .presentation
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("改定後 Markdown の文書モデルを生成できませんでした"))?)
    .clone();

    // Merge media from `before` into `after` with non-colliding IDs.
    let mut combined_media = after_opened.presentation.media.clone();
    if !before_opened.presentation.media.is_empty() {
        let mut next_mid = combined_media.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;
        let mut id_map = HashMap::new();
        for m in &before_opened.presentation.media {
            let new_id = MediaId(next_mid);
            next_mid += 1;
            id_map.insert(m.id, new_id);
            let mut cloned = m.clone();
            cloned.id = new_id;
            combined_media.push(cloned);
        }
        remap_media_in_blocks(&mut before_flow.body, &id_map, 0);
    }

    // Merge styles/numbering that exist only in `before_flow` into `after_flow`.
    {
        let after_styles = Arc::make_mut(&mut after_flow.styles);
        for (id, style) in &before_flow.styles.styles {
            after_styles.styles.entry(id.clone()).or_insert_with(|| style.clone());
        }
        for (id, abs) in &before_flow.styles.numbering.abstracts {
            after_styles.numbering.abstracts.entry(*id).or_insert_with(|| abs.clone());
        }
        for (id, num) in &before_flow.styles.numbering.nums {
            after_styles.numbering.nums.entry(*id).or_insert_with(|| num.clone());
        }
    }

    let mut compared = compare_documents_with(&before_flow, &after_flow, &options.author, &options.date, &options.compare);
    annotate_whole_block_revisions(&mut compared.body, &options.author, &options.date);
    if !document_has_any_revision(&compared) {
        compared.track_changes = false;
    }

    // Build on the blank markdown package so all blocks serialize cleanly.
    let mut blank = crate::save::open_blank_for_import(crate::blank::blank_markdown_file()?)?;
    blank.presentation.media = combined_media;
    let page_size = compared.page.size;
    let doc_arc = Arc::new(compared);
    blank.presentation.slide_size = page_size;
    if let Some(slide) = blank.presentation.slides.first_mut()
        && let Some(shape) = slide.shapes.first_mut()
    {
        shape.frame = ibis_doc_model::EmuRect::new(0, 0, page_size.width, page_size.height);
        shape.kind = ibis_doc_model::ShapeKind::Page {
            document: doc_arc.clone(),
            index: 0,
        };
    }
    blank.presentation.flow = Some(doc_arc);
    blank.source.save(&blank.presentation, SaveOptions::default())
}

fn remap_media_in_blocks(blocks: &mut [Block], map: &HashMap<MediaId, MediaId>, depth: usize) {
    if depth >= MAX_TABLE_NESTING {
        return;
    }
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &mut p.runs {
                    if let FlowRunKind::Picture { media, .. } = &mut r.kind
                        && let Some(&mapped) = map.get(media)
                    {
                        *media = mapped;
                    }
                }
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        remap_media_in_blocks(&mut cell.blocks, map, depth + 1);
                    }
                }
            }
        }
    }
}

/// For whole-paragraph or whole-table insertions/deletions produced by `compare_documents_with`,
/// mark `p.mark_revision` / `row.revision` so accepting/rejecting changes cleanly drops or restores
/// the entire block in both Word and `resolve_revisions`.
fn annotate_whole_block_revisions(blocks: &mut [Block], author: &str, date: &str) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                if p.mark_revision.is_some() {
                    continue;
                }
                if let Some(kind) = uniform_block_revision_of_runs(&p.runs) {
                    p.mark_revision = Some(Revision {
                        kind,
                        author: author.to_string(),
                        date: date.to_string(),
                    });
                }
            }
            Block::Table(t) => {
                if let Some(kind) = uniform_table_revision(t) {
                    for row in &mut t.rows {
                        if row.revision.is_none() {
                            row.revision = Some(Revision {
                                kind: kind.clone(),
                                author: author.to_string(),
                                date: date.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
}

fn uniform_block_revision_of_runs(runs: &[FlowRun]) -> Option<RevisionKind> {
    let mut found: Option<RevisionKind> = None;
    for r in runs {
        let is_visible = match &r.kind {
            FlowRunKind::Text(t) => !t.is_empty(),
            FlowRunKind::CommentStart(_) | FlowRunKind::CommentEnd(_) | FlowRunKind::CommentRef(_) => false,
            _ => true,
        };
        if !is_visible {
            continue;
        }
        let rev = r.revision.as_ref()?;
        let kind = match rev.kind {
            RevisionKind::Insert | RevisionKind::MoveTo => RevisionKind::Insert,
            RevisionKind::Delete | RevisionKind::MoveFrom => RevisionKind::Delete,
            _ => return None,
        };
        match &found {
            None => found = Some(kind),
            Some(prev) if *prev == kind => {}
            Some(_) => return None,
        }
    }
    found
}

fn uniform_table_revision(t: &FlowTable) -> Option<RevisionKind> {
    let mut found: Option<RevisionKind> = None;
    for row in &t.rows {
        for cell in &row.cells {
            for b in &cell.blocks {
                if let Block::Paragraph(p) = b {
                    let Some(k) = uniform_block_revision_of_runs(&p.runs) else {
                        if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if !t.is_empty())) {
                            return None;
                        }
                        continue;
                    };
                    match &found {
                        None => found = Some(k),
                        Some(prev) if *prev == k => {}
                        Some(_) => return None,
                    }
                }
            }
        }
    }
    found
}

fn blocks_have_revision(blocks: &[Block], depth: usize) -> bool {
    if depth >= MAX_TABLE_NESTING {
        return false;
    }
    blocks.iter().any(|b| match b {
        Block::Paragraph(p) => p.mark_revision.is_some() || p.runs.iter().any(|r| r.revision.is_some()),
        Block::Table(t) => t.rows.iter().any(|row| {
            row.revision.is_some()
                || row.cells.iter().any(|cell| blocks_have_revision(&cell.blocks, depth + 1))
        }),
    })
}

fn document_has_any_revision(doc: &FlowDocument) -> bool {
    blocks_have_revision(&doc.body, 0)
        || blocks_have_revision(&doc.header, 0)
        || blocks_have_revision(&doc.footer, 0)
        || doc.footnotes.iter().any(|n| blocks_have_revision(&n.blocks, 0))
        || doc.endnotes.iter().any(|n| blocks_have_revision(&n.blocks, 0))
}

/// Export a `.docx` `Presentation` to structured Markdown with external image assets,
/// tracked-changes resolution (`critic` / `accept` / `reject`), and optional heading promotion.
pub fn export_structured_markdown(
    presentation: &Presentation,
    options: &StructuredMarkdownOptions,
) -> Result<StructuredMarkdownOutput, Error> {
    let mut working = presentation.clone();
    if working.flow.is_none() {
        return Err(Error::new("文書（DOCX）ではありません"));
    }

    match options.track_changes {
        TrackChangesMode::Critic => {}
        TrackChangesMode::Accept | TrackChangesMode::Reject => {
            let accept = options.track_changes == TrackChangesMode::Accept;
            let cmds = {
                let flow = working
                    .flow
                    .as_ref()
                    .ok_or_else(|| Error::new("文書（DOCX）ではありません"))?;
                ibis_doc_model::flow_command::resolve_revisions(flow, None, accept)
            };
            if !cmds.is_empty() {
                let mut doc = Document::new(working);
                doc.execute(cmds.into_iter().map(Command::Flow).collect())
                    .map_err(|e| Error::new(format!("変更履歴の反映に失敗しました: {e:?}")))?;
                working = doc.presentation().clone();
            }
            if let Some(flow_arc) = working.flow.as_mut() {
                let flow = Arc::make_mut(flow_arc);
                flow.track_changes = false;
                strip_remaining_revisions(&mut flow.body, accept, 0);
            }
        }
    }

    let flow = working
        .flow
        .as_ref()
        .ok_or_else(|| Error::new("文書（DOCX）ではありません"))?;
    let mut sink = StructuredExportSink::new(options);
    let markdown = super::export_markdown_with_sink(flow, &working.media, Some(&mut sink));
    Ok(StructuredMarkdownOutput {
        markdown,
        assets: sink.assets,
    })
}

/// Clean up any residual per-run revisions (e.g. inside nested blocks) and empty paragraphs left behind
/// by wholly-deleted / wholly-inserted blocks when resolving revisions for Accept/Reject export.
fn strip_remaining_revisions(blocks: &mut Vec<Block>, accept: bool, depth: usize) {
    if depth >= MAX_TABLE_NESTING {
        return;
    }
    blocks.retain_mut(|block| match block {
        Block::Paragraph(p) => {
            let had_text = p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if !t.is_empty()));
            p.runs.retain(|r| match r.revision.as_ref().map(|v| &v.kind) {
                Some(RevisionKind::Delete | RevisionKind::MoveFrom) => !accept,
                Some(RevisionKind::Insert | RevisionKind::MoveTo) => accept,
                _ => true,
            });
            for r in &mut p.runs {
                r.revision = None;
            }
            p.mark_revision = None;
            let has_content = p.runs.iter().any(|r| !matches!(&r.kind, FlowRunKind::Text(t) if t.is_empty()));
            !(had_text && !has_content)
        }
        Block::Table(t) => {
            t.rows.retain(|row| match row.revision.as_ref().map(|v| &v.kind) {
                Some(RevisionKind::Delete | RevisionKind::MoveFrom) => !accept,
                Some(RevisionKind::Insert | RevisionKind::MoveTo) => accept,
                _ => true,
            });
            for row in &mut t.rows {
                row.revision = None;
                for cell in &mut row.cells {
                    strip_remaining_revisions(&mut cell.blocks, accept, depth + 1);
                    if cell.blocks.is_empty() {
                        cell.blocks.push(Block::Paragraph(FlowParagraph::default()));
                    }
                }
            }
            !t.rows.is_empty()
        }
    });
}

/// Detect whether `p` is a standalone numbered or article bold paragraph suitable for heading promotion (R5).
/// Returns the target Markdown heading level (`1..=4`) if eligible, else `None`.
pub(super) fn promoted_heading_level(p: &FlowParagraph, _doc: &FlowDocument) -> Option<u8> {
    if p.list.is_some() || p.style.as_deref().is_some_and(|s| s.to_ascii_lowercase().starts_with("heading")) {
        return None;
    }
    let mut text = String::new();
    let mut saw_text = false;
    for r in &p.runs {
        match &r.kind {
            FlowRunKind::Text(t) => {
                if !t.trim().is_empty() {
                    let is_bold = r.format.bold == Some(true) || (r.format.bold.is_none() && r.style.bold);
                    if !is_bold {
                        return None;
                    }
                    saw_text = true;
                }
                text.push_str(t);
            }
            FlowRunKind::CommentStart(_) | FlowRunKind::CommentEnd(_) | FlowRunKind::CommentRef(_) => {}
            _ => return None,
        }
    }
    if !saw_text {
        return None;
    }
    let trimmed = text.trim();
    let char_len = trimmed.chars().count();
    if char_len == 0 || char_len > 80 {
        return None;
    }
    if trimmed.ends_with('。') || trimmed.ends_with('.') {
        return None;
    }
    classify_heading_pattern(trimmed)
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

fn is_kanji_numeral(c: char) -> bool {
    matches!(c, '〇' | '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '百' | '千')
}

fn classify_heading_pattern(s: &str) -> Option<u8> {
    // Japanese article / chapter / section patterns: 第1章, 第1節, 第1条, 第1項
    if let Some(after_dai) = s.strip_prefix('第') {
        let num_end = after_dai
            .char_indices()
            .take_while(|&(_, c)| is_digit(c) || is_kanji_numeral(c))
            .last()
            .map(|(i, c)| i + c.len_utf8())?;
        let rest = &after_dai[num_end..];
        if let Some(r) = rest.strip_prefix('章') {
            return (!r.trim().is_empty()).then_some(1);
        }
        if let Some(r) = rest.strip_prefix('節').or_else(|| rest.strip_prefix('条')) {
            return (!r.trim().is_empty()).then_some(2);
        }
        if let Some(r) = rest.strip_prefix('項') {
            return (!r.trim().is_empty()).then_some(3);
        }
    }

    // English Chapter / Section / Article patterns
    for (prefix, level) in [("Chapter ", 1u8), ("Section ", 2), ("Article ", 2)] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let digits = rest.chars().take_while(|c| is_digit(*c)).count();
            if digits > 0 {
                return Some(level);
            }
        }
    }

    // Numeric hierarchical prefix: `1. 概要` (H2), `2.1 詳細` / `2.1. 詳細` (H3), `2.1.1 補足` (H4)
    let mut rest = s;
    let mut parts = 0u8;
    loop {
        let d_bytes = rest
            .char_indices()
            .take_while(|&(_, c)| is_digit(c))
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        if d_bytes == 0 {
            break;
        }
        parts += 1;
        rest = &rest[d_bytes..];
        if let Some(next) = rest.strip_prefix('.').or_else(|| rest.strip_prefix('．')) {
            // Stop after trailing dot if followed by whitespace (e.g. `1. 概要` or `2.1. 詳細`)
            if next.starts_with(char::is_whitespace) {
                let title = next.trim();
                if title.is_empty() {
                    return None;
                }
                return Some((parts + 1).min(4));
            }
            rest = next;
        } else {
            // `2.1 詳細` (2+ numeric parts followed directly by whitespace)
            if parts >= 2 && rest.starts_with(char::is_whitespace) && !rest.trim().is_empty() {
                return Some((parts + 1).min(4));
            }
            return None;
        }
    }
    None
}

/// Clone `runs` with bold cleared on text runs so a promoted heading is emitted as `## Title` rather than `## **Title**`.
pub(super) fn runs_without_heading_bold(runs: &[FlowRun]) -> Vec<FlowRun> {
    runs.iter()
        .map(|r| {
            let mut c = r.clone();
            if matches!(c.kind, FlowRunKind::Text(_)) {
                c.format.bold = None;
                c.style.bold = false;
            }
            c
        })
        .collect()
}

/// Normalize CriticMarkup runs emitted as `(Option<RevisionKind>, String)` pieces:
/// merge consecutive same-kind Insert/Delete pieces and combine adjacent Delete+Insert into `{~~old~>new~~}`.
pub(super) fn emit_critic_pieces(pieces: Vec<(Option<RevisionKind>, String)>) -> String {
    #[derive(PartialEq, Eq)]
    enum Kind {
        Plain,
        Ins,
        Del,
    }
    let mut grouped: Vec<(Kind, String)> = Vec::new();
    for (rev, text) in pieces {
        if text.is_empty() {
            continue;
        }
        let kind = match rev {
            Some(RevisionKind::Insert | RevisionKind::MoveTo) => Kind::Ins,
            Some(RevisionKind::Delete | RevisionKind::MoveFrom) => Kind::Del,
            _ => Kind::Plain,
        };
        if let Some((prev, buf)) = grouped.last_mut()
            && *prev == kind
        {
            buf.push_str(&text);
        } else {
            grouped.push((kind, text));
        }
    }
    let mut out = String::new();
    let mut i = 0;
    while i < grouped.len() {
        if grouped[i].0 == Kind::Del && i + 1 < grouped.len() && grouped[i + 1].0 == Kind::Ins {
            out.push_str("{~~");
            out.push_str(&grouped[i].1);
            out.push_str("~>");
            out.push_str(&grouped[i + 1].1);
            out.push_str("~~}");
            i += 2;
            continue;
        }
        match grouped[i].0 {
            Kind::Plain => out.push_str(&grouped[i].1),
            Kind::Ins => {
                out.push_str("{++");
                out.push_str(&grouped[i].1);
                out.push_str("++}");
            }
            Kind::Del => {
                out.push_str("{--");
                out.push_str(&grouped[i].1);
                out.push_str("--}");
            }
        }
        i += 1;
    }
    out
}
